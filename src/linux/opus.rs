// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Opus, for High quality: libopus itself, as Rust. (Windows brings its own decoder.)

use std::sync::LazyLock;
use unsafe_libopus as raw;

/// Opus always counts in this.
pub const RATE: u32 = 48_000;
/// 120 ms, the longest packet.
const MOST: usize = 5760;

pub struct Opus {
    decoder: *mut raw::OpusDecoder,
    channels: usize,
    /// Samples at the start of a file that only warm it up.
    skip: usize,
    left: usize,
    block: Vec<f32>,
}

// Only one thread at a time uses it.
unsafe impl Send for Opus {}

pub static AVAILABLE: LazyLock<bool> = LazyLock::new(|| true);

impl Opus {
    /// `head` is the file's own description ("OpusHead…"), if it has one.
    pub fn new(channels: usize, head: &[u8]) -> Result<Opus, String> {
        let channels = channels.clamp(1, 2);
        let mut error = 0;
        let decoder = unsafe { raw::opus_decoder_create(RATE as i32, channels as i32, &mut error) };
        if decoder.is_null() || error != 0 {
            return Err(format!("libopus: {error}"));
        }
        let skip = if head.starts_with(b"OpusHead") && head.len() >= 12 { u16::from_le_bytes([head[10], head[11]]) as usize } else { 0 };
        Ok(Opus { decoder, channels, skip, left: skip, block: vec![0.0; MOST * channels] })
    }

    /// Decodes one packet into stereo samples.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<(), String> {
        out.clear();
        let n = unsafe { raw::opus_decode_float(&mut *self.decoder, packet.as_ptr(), packet.len() as i32, self.block.as_mut_ptr(), MOST as i32, 0) };
        if n < 0 {
            return Err(format!("libopus: {n}"));
        }
        let from = self.left.min(n as usize);
        self.left -= from;
        for f in self.block[from * self.channels..n as usize * self.channels].chunks_exact(self.channels) {
            out.extend([f[0], f[self.channels - 1]]);
        }
        Ok(())
    }

    /// Forgets what came before, for playing on from somewhere else.
    pub fn reset(&mut self) {
        let mut error = 0;
        let fresh = unsafe { raw::opus_decoder_create(RATE as i32, self.channels as i32, &mut error) };
        if !fresh.is_null() {
            unsafe { raw::opus_decoder_destroy(self.decoder) };
            (self.decoder, self.left) = (fresh, self.skip);
        }
    }
}

impl Drop for Opus {
    fn drop(&mut self) {
        unsafe { raw::opus_decoder_destroy(self.decoder) };
    }
}
