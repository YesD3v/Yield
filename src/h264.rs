// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! H.264, for the videos behind Cinema: decoded by Windows' own decoder.

use crate::gfx::Pixels;
use crate::video::to_bgra;
use std::mem::ManuallyDrop;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::core::Result;

pub struct H264 {
    mft: IMFTransform,
    output: IMFMediaBuffer,
    /// How far apart its rows are, how many there are with what's cut off, and what's seen.
    stride: usize,
    rows: usize,
    seen: (u32, u32),
}

/// Its times are in these: ten million to a second.
const TICKS: f64 = 1e7;

impl H264 {
    pub fn new() -> Result<H264> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
            let mft: IMFTransform = CoCreateInstance(&CMSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
            if let Ok(a) = mft.GetAttributes() {
                // (Two threads are plenty for a video this small, and each has memory of its own.)
                let _ = a.SetUINT32(&CODECAPI_AVDecNumWorkerThreads, 2);
            }
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            mft.SetInputType(0, &kind, 0)?;
            let mut me = H264 { mft, output: MFCreateMemoryBuffer(16)?, stride: 0, rows: 0, seen: (0, 0) };
            me.choose()?;
            me.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            Ok(me)
        }
    }

    /// How its pictures come out: brightness first, then the colors at half the size.
    fn choose(&mut self) -> Result<()> {
        unsafe {
            let mut n = 0;
            let out = loop {
                let out = self.mft.GetOutputAvailableType(0, n)?;
                if out.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_NV12 {
                    break out;
                }
                n += 1;
            };
            self.mft.SetOutputType(0, &out, 0)?;
            let size = out.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (w, h) = ((size >> 32) as u32, size as u32);
            self.stride = out.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(w, |s| (s as i32).unsigned_abs()) as usize;
            self.rows = h as usize;
            let mut cut = MFVideoArea::default();
            let to = std::slice::from_raw_parts_mut(&mut cut as *mut _ as *mut u8, size_of::<MFVideoArea>());
            let found = out.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, to, None).is_ok() && cut.Area.cx > 0 && cut.Area.cy > 0;
            self.seen = if found { ((cut.Area.cx as u32).min(w), (cut.Area.cy as u32).min(h)) } else { (w, h) };
            let most = self.mft.GetOutputStreamInfo(0)?.cbSize.max((self.stride * self.rows * 3 / 2) as u32);
            self.output = MFCreateMemoryBuffer(most)?;
            Ok(())
        }
    }

    /// One picture as it's in the stream, and when it's shown.
    pub fn send(&mut self, data: &[u8], at: f64) -> Result<()> {
        unsafe {
            let input = MFCreateMemoryBuffer(data.len() as u32)?;
            let mut to = std::ptr::null_mut();
            input.Lock(&mut to, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
            input.Unlock()?;
            input.SetCurrentLength(data.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&input)?;
            sample.SetSampleTime((at * TICKS) as i64)?;
            self.mft.ProcessInput(0, &sample, 0)
        }
    }

    /// The next picture that's ready, in the order they're shown: None if it needs more first. Only the ones `wanted` says
    /// yes to are made; of the others there's just when they'd be.
    pub fn next(&mut self, wanted: impl Fn(f64) -> bool) -> Result<Option<(f64, Option<Pixels>)>> {
        unsafe {
            loop {
                self.output.SetCurrentLength(0)?;
                let sample = MFCreateSample()?;
                sample.AddBuffer(&self.output)?;
                let mut data = [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(Some(sample.clone())), ..Default::default() }];
                let mut status = 0;
                let done = self.mft.ProcessOutput(0, &mut data, &mut status);
                let [d] = data;
                drop(ManuallyDrop::into_inner(d.pSample));
                drop(ManuallyDrop::into_inner(d.pEvents));
                match done {
                    Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(None),
                    Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                        self.choose()?; // now it knows how large they are
                        continue;
                    }
                    other => other?,
                }
                let at = sample.GetSampleTime().unwrap_or(0) as f64 / TICKS;
                if !wanted(at) {
                    return Ok(Some((at, None)));
                }
                let (mut from, mut n) = (std::ptr::null_mut(), 0);
                self.output.Lock(&mut from, None, Some(&mut n))?;
                let all = std::slice::from_raw_parts(from as *const u8, n as usize);
                let light = self.stride * self.rows;
                let p = (all.len() >= light * 3 / 2).then(|| to_bgra(self.seen, (&all[..light], self.stride), (&all[light..], &all[light + 1..], self.stride, 2)));
                self.output.Unlock()?;
                return Ok(Some((at, p)));
            }
        }
    }

    /// What comes next isn't from right after what came before.
    pub fn reset(&mut self) {
        unsafe { let _ = self.mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0); }
    }
}
