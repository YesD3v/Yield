// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What two devices of yours say to each other, so nobody else in the same Wi-Fi understands it.
//!
//! Each makes a key that's only good for this once and gives the other one its public half (ECDH on P-256); out of both comes
//! a secret nobody who listened has. What's sent is sealed with that (AES-256-GCM), so it can't be read or changed on the way.
//! Somebody who sits right between the two could still play each one's partner. That's what the number is for that both show:
//! it's made from everything that was exchanged. (Whoever begins says first what its key's fingerprint is, and only then shows
//! the key: else the one in between could try keys until the numbers are alike.)
//!
//! The mathematics are the system's own: Windows' library for it, and `ring` on Linux.

use crate::hash::sha256;

pub const PUBLIC: usize = 65;
const TAG: usize = 16;

pub type Result<T> = std::result::Result<T, String>;

fn hmac(key: &[u8], data: &[&[u8]]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 { k[..32].copy_from_slice(&sha256(key)) } else { k[..key.len()].copy_from_slice(key) }
    let with = |pad: u8, rest: &[&[u8]]| sha256(&[&k.map(|b| b ^ pad)[..]].iter().chain(rest).flat_map(|r| r.iter().copied()).collect::<Vec<u8>>());
    let inner = with(0x36, data);
    with(0x5C, &[&inner])
}

/// One of the keys that come out of a secret (HKDF, RFC 5869): `what` says which.
fn derive(salt: &[u8], secret: &[u8], what: &str) -> [u8; 32] {
    hmac(&hmac(salt, &[secret]), &[what.as_bytes(), &[1]])
}

/// What says which key it will be, without showing it.
pub fn promise(public: &[u8], nonce: &[u8]) -> [u8; 32] {
    sha256(&[b"yield promise", public, nonce].concat())
}

/// Whether two are alike. (It takes as long whether they are or not.)
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

/// Everything both agreed on.
pub struct Agreed {
    /// What the one that began seals with, and what the other one does.
    pub first: Seal,
    pub second: Seal,
    /// The number both show: "482 913".
    pub number: String,
}

/// `first` and `second` are the public halves and nonces of the one that began and of the other one, and `mine` is this one's
/// private half.
pub fn agree(mine: Key, theirs: &[u8], first: (&[u8], &[u8]), second: (&[u8], &[u8])) -> Result<Agreed> {
    let secret = mine.with(theirs)?;
    let all = sha256(&[b"yield data 1", first.0, first.1, second.0, second.1].concat());
    let n = derive(&all, &secret, "number");
    let n = u32::from_be_bytes([n[0], n[1], n[2], n[3]]) % 1_000_000;
    Ok(Agreed { first: Seal::new(derive(&all, &secret, "first"))?, second: Seal::new(derive(&all, &secret, "second"))?, number: format!("{:03} {:03}", n / 1000, n % 1000) })
}

/// Shows that somebody has this key, without showing it: only who has it, too, can make the same out of these.
pub fn tag(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    hmac(key, parts)
}

/// Two that know each other (they have the key `pair`) agree on new ones for this once. What was said stays secret even if
/// somebody gets hold of `pair` later. The first seal is for the one that began.
pub fn agree_again(mine: Key, theirs: &[u8], pair: &[u8], first: (&[u8], &[u8]), second: (&[u8], &[u8])) -> Result<(Seal, Seal)> {
    let secret = [&mine.with(theirs)?[..], pair].concat();
    let all = sha256(&[b"yield sync 1", first.0, first.1, second.0, second.1].concat());
    Ok((Seal::new(derive(&all, &secret, "first"))?, Seal::new(derive(&all, &secret, "second"))?))
}

/// Seals what goes one way, or opens it at the other end. Every piece has its number: none can be left out, said twice, or put
/// in another place.
pub struct Seal {
    key: os::Cipher,
    count: u64,
}

impl Seal {
    fn new(key: [u8; 32]) -> Result<Seal> {
        Ok(Seal { key: os::Cipher::new(&key)?, count: 0 })
    }

    fn nonce(&mut self) -> [u8; 12] {
        let mut n = [0; 12];
        n[4..].copy_from_slice(&self.count.to_be_bytes());
        self.count += 1;
        n
    }

    pub fn close(&mut self, plain: &[u8]) -> Result<Vec<u8>> {
        let n = self.nonce();
        self.key.close(&n, plain)
    }

    pub fn open(&mut self, sealed: &[u8]) -> Result<Vec<u8>> {
        let n = self.nonce();
        if sealed.len() < TAG { Err("too short to be sealed".into()) } else { self.key.open(&n, sealed) }
    }
}

pub use os::{Key, random};

#[cfg(windows)]
mod os {
    use super::*;
    use windows::Win32::Foundation::NTSTATUS;
    use windows::Win32::Security::Cryptography::*;

    fn ok(what: &str, s: NTSTATUS) -> Result<()> {
        if s.is_ok() { Ok(()) } else { Err(format!("{what}: {:08X}", s.0)) }
    }

    pub fn random<const N: usize>() -> Result<[u8; N]> {
        let mut out = [0; N];
        ok("random", unsafe { BCryptGenRandom(None, &mut out, BCRYPT_USE_SYSTEM_PREFERRED_RNG) })?;
        Ok(out)
    }

    struct Handle(BCRYPT_KEY_HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            let _ = unsafe { BCryptDestroyKey(self.0) };
        }
    }

    // (Only one thread at a time has it.)
    unsafe impl Send for Handle {}

    /// How Windows writes a public key: what it is, how long, and the point's two halves.
    const HEAD: [u8; 8] = {
        let m = BCRYPT_ECDH_PUBLIC_P256_MAGIC.to_le_bytes();
        [m[0], m[1], m[2], m[3], 32, 0, 0, 0]
    };

    pub struct Key(Handle);

    impl Key {
        pub fn new() -> Result<Key> {
            let mut k = BCRYPT_KEY_HANDLE::default();
            unsafe {
                ok("a new key", BCryptGenerateKeyPair(BCRYPT_ECDH_P256_ALG_HANDLE, &mut k, 256, 0))?;
                let k = Handle(k);
                ok("a new key", BCryptFinalizeKeyPair(k.0, 0))?;
                Ok(Key(k))
            }
        }

        pub fn public(&self) -> Result<[u8; PUBLIC]> {
            let (mut blob, mut n) = ([0u8; 72], 0);
            ok("its public half", unsafe { BCryptExportKey(self.0.0, None, BCRYPT_ECCPUBLIC_BLOB, Some(&mut blob), &mut n, 0) })?;
            if n != 72 || blob[..8] != HEAD {
                return Err("another kind of key".into());
            }
            let mut out = [4; PUBLIC];
            out[1..].copy_from_slice(&blob[8..]);
            Ok(out)
        }

        /// The secret that only the two have. (Windows looks whether theirs is a point of the curve.)
        pub fn with(self, theirs: &[u8]) -> Result<[u8; 32]> {
            if theirs.len() != PUBLIC || theirs[0] != 4 {
                return Err("that's no key".into());
            }
            let blob = [&HEAD, &theirs[1..]].concat();
            let mut k = BCRYPT_KEY_HANDLE::default();
            unsafe {
                ok("their key", BCryptImportKeyPair(BCRYPT_ECDH_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut k, &blob, 0))?;
                let k = Handle(k);
                let mut s = BCRYPT_SECRET_HANDLE::default();
                ok("the secret", BCryptSecretAgreement(self.0.0, k.0, &mut s, 0))?;
                let (mut out, mut n) = ([0u8; 32], 0);
                let got = ok("the secret", BCryptDeriveKey(s, BCRYPT_KDF_RAW_SECRET, None, Some(&mut out), &mut n, 0));
                let _ = BCryptDestroySecret(s);
                got?;
                if n != 32 {
                    return Err("a secret of another length".into());
                }
                out.reverse(); // (it comes with its smallest byte first)
                Ok(out)
            }
        }
    }

    pub struct Cipher(Handle);

    impl Cipher {
        pub fn new(key: &[u8; 32]) -> Result<Cipher> {
            let mut k = BCRYPT_KEY_HANDLE::default();
            ok("the cipher", unsafe { BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut k, None, key, 0) })?;
            Ok(Cipher(Handle(k)))
        }

        fn how(nonce: &[u8; 12], tag: &mut [u8]) -> BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
                cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
                dwInfoVersion: 1,
                pbNonce: nonce.as_ptr() as *mut u8,
                cbNonce: 12,
                pbTag: tag.as_mut_ptr(),
                cbTag: TAG as u32,
                ..Default::default()
            }
        }

        pub fn close(&self, nonce: &[u8; 12], plain: &[u8]) -> Result<Vec<u8>> {
            let mut out = vec![0; plain.len() + TAG];
            let (text, tag) = out.split_at_mut(plain.len());
            let (how, mut n) = (Self::how(nonce, tag), 0);
            ok("sealing", unsafe { BCryptEncrypt(self.0.0, Some(plain), Some(&how as *const _ as _), None, Some(text), &mut n, BCRYPT_FLAGS(0)) })?;
            Ok(out)
        }

        pub fn open(&self, nonce: &[u8; 12], sealed: &[u8]) -> Result<Vec<u8>> {
            let (text, tag) = sealed.split_at(sealed.len() - TAG);
            let (mut out, mut tag) = (vec![0; text.len()], tag.to_vec());
            let (how, mut n) = (Self::how(nonce, &mut tag), 0);
            ok("opening", unsafe { BCryptDecrypt(self.0.0, Some(text), Some(&how as *const _ as _), None, Some(&mut out), &mut n, BCRYPT_FLAGS(0)) })?;
            Ok(out)
        }
    }
}

#[cfg(not(windows))]
mod os {
    use super::*;
    use ring::rand::{SecureRandom, SystemRandom};
    use ring::{aead, agreement};

    pub fn random<const N: usize>() -> Result<[u8; N]> {
        let mut out = [0; N];
        SystemRandom::new().fill(&mut out).map_err(|_| "random")?;
        Ok(out)
    }

    pub struct Key(agreement::EphemeralPrivateKey);

    impl Key {
        pub fn new() -> Result<Key> {
            agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &SystemRandom::new()).map(Key).map_err(|_| "a new key".into())
        }

        pub fn public(&self) -> Result<[u8; PUBLIC]> {
            let k = self.0.compute_public_key().map_err(|_| "its public half")?;
            k.as_ref().try_into().map_err(|_| "another kind of key".into())
        }

        /// The secret that only the two have. (`ring` looks whether theirs is a point of the curve.)
        pub fn with(self, theirs: &[u8]) -> Result<[u8; 32]> {
            if theirs.len() != PUBLIC || theirs[0] != 4 {
                return Err("that's no key".into());
            }
            let got = agreement::agree_ephemeral(self.0, &agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, theirs), |s| <[u8; 32]>::try_from(s));
            got.map_err(|_| "their key")?.map_err(|_| "a secret of another length".into())
        }
    }

    pub struct Cipher(aead::LessSafeKey);

    impl Cipher {
        pub fn new(key: &[u8; 32]) -> Result<Cipher> {
            aead::UnboundKey::new(&aead::AES_256_GCM, key).map(|k| Cipher(aead::LessSafeKey::new(k))).map_err(|_| "the cipher".into())
        }

        pub fn close(&self, nonce: &[u8; 12], plain: &[u8]) -> Result<Vec<u8>> {
            let mut out = plain.to_vec();
            self.0.seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(*nonce), aead::Aad::empty(), &mut out).map_err(|_| "sealing")?;
            Ok(out)
        }

        pub fn open(&self, nonce: &[u8; 12], sealed: &[u8]) -> Result<Vec<u8>> {
            let mut out = sealed.to_vec();
            let n = self.0.open_in_place(aead::Nonce::assume_unique_for_key(*nonce), aead::Aad::empty(), &mut out).map_err(|_| "opening")?.len();
            out.truncate(n);
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    /// From RFC 4231 and RFC 5869.
    #[test]
    fn as_the_standards_say() {
        assert_eq!(hmac(&[0x0B; 20], &[b"Hi There"]).to_vec(), hex("b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"));
        assert_eq!(hmac(b"Jefe", &[b"what do ya want ", b"for nothing?"]).to_vec(), hex("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"));
        assert_eq!(hmac(&[0xAA; 131], &[b"Test Using Larger Than Block-Size Key - Hash Key First"]).to_vec(), hex("60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"));
        let first = hmac(&hex("000102030405060708090a0b0c"), &[&[0x0B; 22]]);
        assert_eq!(first.to_vec(), hex("077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5"));
        assert_eq!(hmac(&first, &[&hex("f0f1f2f3f4f5f6f7f8f9"), &[1]]).to_vec(), hex("3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf"));
    }

    /// From NIST's examples for AES-256-GCM.
    #[test]
    fn the_cipher_is_the_usual_one() {
        let c = os::Cipher::new(&[0; 32]).unwrap();
        assert_eq!(c.close(&[0; 12], &[]).unwrap(), hex("530f8afbc74536b9a963b4f1c4cb738b"));
        assert_eq!(c.close(&[0; 12], &[0; 16]).unwrap(), hex("cea7403d4d606b6e074ec5d3baf39d18d0d1c8a799996bf0265b98b5d48ab919"));
    }

    #[test]
    fn two_agree_and_nobody_else_does() {
        let (a, b, c) = (Key::new().unwrap(), Key::new().unwrap(), Key::new().unwrap());
        let (pa, pb, pc) = (a.public().unwrap(), b.public().unwrap(), c.public().unwrap());
        assert!(pa[0] == 4 && pa != pb);
        let (na, nb) = (random::<16>().unwrap(), random::<16>().unwrap());
        assert_ne!(na, nb);
        let mut one = agree(a, &pb, (&pa, &na), (&pb, &nb)).unwrap();
        let mut two = agree(b, &pa, (&pa, &na), (&pb, &nb)).unwrap();
        assert_eq!(one.number, two.number);
        assert!(one.number.len() == 7 && one.number.as_bytes()[3] == b' ');
        for text in [&b""[..], b"hello", &vec![7; 100_000]] {
            let sealed = one.first.close(text).unwrap();
            assert!(sealed.len() == text.len() + TAG && (text.is_empty() || !sealed.starts_with(text)));
            assert_eq!(two.first.open(&sealed).unwrap(), text);
            assert_eq!(one.second.open(&two.second.close(text).unwrap()).unwrap(), text);
        }
        // Somebody with another key sees another number, and can't open anything.
        let mut three = agree(c, &pa, (&pa, &na), (&pc, &nb)).unwrap();
        assert_ne!(three.number, one.number);
        assert!(three.first.open(&one.first.close(b"secret").unwrap()).is_err());
    }

    #[test]
    fn nothing_can_be_changed_or_said_twice() {
        let pair = || {
            let (a, b) = (Key::new().unwrap(), Key::new().unwrap());
            let (pa, pb) = (a.public().unwrap(), b.public().unwrap());
            (agree(a, &pb, (&pa, &[1]), (&pb, &[2])).unwrap().first, agree(b, &pa, (&pa, &[1]), (&pb, &[2])).unwrap().first)
        };
        let (mut a, mut b) = pair();
        let mut sealed = a.close(b"play this").unwrap();
        sealed[2] ^= 1;
        assert!(b.open(&sealed).is_err());
        let (mut a, mut b) = pair();
        let one = a.close(b"one").unwrap();
        assert!(b.open(&one).is_ok() && b.open(&one).is_err());
        assert!(b.open(&[1, 2, 3]).is_err());
    }

    #[test]
    fn a_point_beside_the_curve_is_no_key() {
        let mut p = Key::new().unwrap().public().unwrap();
        p[40] ^= 1;
        assert!(Key::new().unwrap().with(&p).is_err());
        assert!(Key::new().unwrap().with(&[4; 65]).is_err() && Key::new().unwrap().with(&[]).is_err());
        assert!(same(&promise(&p, b"a"), &promise(&p, b"a")) && !same(&promise(&p, b"a"), &promise(&p, b"b")));
    }
}
