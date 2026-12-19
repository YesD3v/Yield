// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Opus, for High quality: decoded by Windows' own decoder, which every Windows 10 and 11 has.

use std::mem::ManuallyDrop;
use std::sync::LazyLock;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::core::Result;

/// Opus always counts in this.
pub const RATE: u32 = 48_000;

pub struct Opus {
    mft: IMFTransform,
    input: IMFMediaBuffer,
    output: IMFMediaBuffer,
    channels: usize,
    head: Vec<u8>,
}

// The decoder is free-threaded, and only one thread at a time uses it.
unsafe impl Send for Opus {}

/// Whether this Windows can decode it.
pub static AVAILABLE: LazyLock<bool> = LazyLock::new(|| Opus::new(2, &[]).inspect_err(|e| crate::store::log(&format!("opus: {e}"))).is_ok());

impl Opus {
    /// `head` is the file's own description ("OpusHead…"), if it has one.
    pub fn new(channels: usize, head: &[u8]) -> Result<Opus> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
            let mft: IMFTransform = CoCreateInstance(&CMSOpusDecMFT, None, CLSCTX_INPROC_SERVER)?;
            let channels = channels.clamp(1, 2);
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Opus)?;
            kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
            kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels as u32)?;
            if !head.is_empty() {
                kind.SetBlob(&MF_MT_USER_DATA, head)?;
            }
            mft.SetInputType(0, &kind, 0)?;
            // Samples as they are from here on: floats.
            let mut n = 0;
            loop {
                let out = mft.GetOutputAvailableType(0, n)?;
                if out.GetGUID(&MF_MT_SUBTYPE)? == MFAudioFormat_Float {
                    mft.SetOutputType(0, &out, 0)?;
                    break;
                }
                n += 1;
            }
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            let most = (mft.GetOutputStreamInfo(0)?.cbSize as usize).max(5760 * channels * 4); // 120 ms, the longest packet
            Ok(Opus { mft, input: MFCreateMemoryBuffer(8192)?, output: MFCreateMemoryBuffer(most as u32)?, channels, head: head.into() })
        }
    }

    /// Decodes one packet into stereo samples.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<()> {
        unsafe {
            if packet.len() as u32 > self.input.GetMaxLength()? {
                self.input = MFCreateMemoryBuffer(packet.len() as u32)?;
            }
            let mut to = std::ptr::null_mut();
            self.input.Lock(&mut to, None, None)?;
            std::ptr::copy_nonoverlapping(packet.as_ptr(), to, packet.len());
            self.input.Unlock()?;
            self.input.SetCurrentLength(packet.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&self.input)?;
            self.mft.ProcessInput(0, &sample, 0)?;
            out.clear();
            loop {
                self.output.SetCurrentLength(0)?;
                let sample = MFCreateSample()?;
                sample.AddBuffer(&self.output)?;
                let mut data = [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(Some(sample)), ..Default::default() }];
                let mut status = 0;
                let done = self.mft.ProcessOutput(0, &mut data, &mut status);
                let [d] = data;
                drop(ManuallyDrop::into_inner(d.pSample));
                drop(ManuallyDrop::into_inner(d.pEvents));
                match done {
                    Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                    other => other?,
                }
                let (mut from, mut n) = (std::ptr::null_mut(), 0);
                self.output.Lock(&mut from, None, Some(&mut n))?;
                let all = std::slice::from_raw_parts(from as *const f32, n as usize / 4);
                for f in all.chunks_exact(self.channels) {
                    out.extend([f[0], f[self.channels - 1]]);
                }
                self.output.Unlock()?;
            }
        }
    }

    /// Forgets what came before, for playing on from somewhere else.
    pub fn reset(&mut self) {
        // (A new one: after a flush it would hold back the start, as if a file began there.)
        if let Ok(fresh) = Opus::new(self.channels, &self.head) {
            *self = fresh;
        }
    }
}
