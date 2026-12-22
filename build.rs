// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Puts the icon, the version and the manifest in the program. The version is YIELD_VERSION's if that's set (for a second
//! release in a day: 2026.12.19.2), else Cargo.toml's.

/// A block of a version resource: how long it is, its name, its value, and what's in it.
fn block(name: &str, value: &[u8], words: Option<u16>, inside: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0u8; 2];
    b.extend(words.unwrap_or(value.len() as u16).to_le_bytes());
    b.extend(u16::from(words.is_some()).to_le_bytes());
    name.encode_utf16().chain([0]).for_each(|c| b.extend(c.to_le_bytes()));
    let even = |b: &mut Vec<u8>| while b.len() % 4 != 0 { b.push(0) };
    even(&mut b);
    b.extend(value);
    for i in inside {
        even(&mut b);
        b.extend(i);
    }
    let n = b.len() as u16;
    b[..2].copy_from_slice(&n.to_le_bytes());
    b
}

fn version(v: &str) -> Vec<u8> {
    let mut n: Vec<u16> = v.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    n.resize(4, 0);
    let (high, low) = ((n[0] as u32) << 16 | n[1] as u32, (n[2] as u32) << 16 | n[3] as u32);
    let fixed: Vec<u8> = [0xFEEF04BD, 0x10000, high, low, high, low, 0x3F, 0, 0x40004, 1, 0, 0, 0].iter().flat_map(|x: &u32| x.to_le_bytes()).collect();
    let text = |name: &str, s: &str| {
        let value: Vec<u8> = s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        block(name, &value, Some(value.len() as u16 / 2), &[])
    };
    let all = [("CompanyName", "YesD3v"), ("FileDescription", "Yield"), ("FileVersion", v), ("InternalName", "Yield"), ("LegalCopyright", "\u{a9} 2026 YesD3v, Yield License 3.0"), ("OriginalFilename", "Yield.exe"), ("ProductName", "Yield"), ("ProductVersion", v)];
    let table = block("040904B0", &[], Some(0), &all.map(|(k, s)| text(k, s)));
    block("VS_VERSION_INFO", &fixed, None, &[block("StringFileInfo", &[], Some(0), &[table]), block("VarFileInfo", &[], Some(0), &[block("Translation", &[0x09, 0x04, 0xB0, 0x04], None, &[])])])
}

fn main() {
    println!("cargo:rerun-if-changed=assets/yield.res");
    println!("cargo:rerun-if-env-changed=YIELD_VERSION");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        // Elsewhere the icon and the version are in the package. (An AppImage brings a few libraries, next to the program.)
        println!("cargo:rustc-link-arg-bins=-Wl,-rpath,$ORIGIN/../lib");
        return;
    }
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let v = std::env::var("YIELD_VERSION").unwrap_or_else(|_| std::env::var("CARGO_PKG_VERSION").unwrap());
    let res = std::fs::read(std::path::Path::new(&root).join("assets/yield.res")).unwrap();
    let word = |at: usize| u32::from_le_bytes(res[at..at + 4].try_into().unwrap()) as usize;
    let (mut out, mut at) = (vec![], 0);
    while at < res.len() {
        let (data, head) = (word(at), word(at + 4));
        let next = (at + head + data).next_multiple_of(4).min(res.len());
        if res[at + 8..at + 12] == [0xFF, 0xFF, 16, 0] {
            let new = version(&v);
            out.extend((new.len() as u32).to_le_bytes());
            out.extend(&res[at + 4..at + head]);
            out.extend(new);
        } else {
            out.extend(&res[at..next]);
        }
        while out.len() % 4 != 0 {
            out.push(0);
        }
        at = next;
    }
    let file = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("yield.res");
    std::fs::write(&file, out).unwrap();
    println!("cargo:rustc-link-arg-bins={}", file.display());
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
}
