// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! H.264, for the videos behind Cinema: decoded by Cisco's OpenH264, as not every desktop has something for that.

use crate::gfx::Pixels;
use crate::video::to_bgra;
use openh264::OpenH264API;
use openh264::decoder::{Decoder, DecoderConfig, Flush};
use openh264::formats::YUVSource;
use std::collections::VecDeque;

type Result<T> = std::result::Result<T, openh264::Error>;

pub struct H264 {
    decoder: Decoder,
    /// When the pictures that went in are shown, the soonest first: they come out in that order.
    times: Vec<f64>,
    /// What came out and wasn't asked for yet.
    out: VecDeque<(f64, Pixels)>,
}

impl H264 {
    pub fn new() -> Result<H264> {
        Ok(H264 { decoder: Self::fresh()?, times: vec![], out: VecDeque::new() })
    }

    fn fresh() -> Result<Decoder> {
        Decoder::with_api_config(OpenH264API::from_source(), DecoderConfig::new().flush_after_decode(Flush::NoFlush))
    }

    /// One picture as it's in the stream, and when it's shown.
    pub fn send(&mut self, data: &[u8], at: f64) -> Result<()> {
        let n = self.times.partition_point(|t| *t < at);
        self.times.insert(n, at);
        if let Some(p) = self.decoder.decode(data)? {
            let at = self.times.remove(0);
            let ((w, h), (ys, us, _)) = (p.dimensions(), p.strides());
            self.out.push_back((at, to_bgra((w as u32, h as u32), (p.y(), ys), (p.u(), p.v(), us, 1))));
        }
        Ok(())
    }

    /// The next picture that's ready, in the order they're shown: None if it needs more first. Of the ones `wanted` says no
    /// to there's just when they'd be.
    pub fn next(&mut self, wanted: impl Fn(f64) -> bool) -> Result<Option<(f64, Option<Pixels>)>> {
        Ok(self.out.pop_front().map(|(at, p)| (at, Some(p).filter(|_| wanted(at)))))
    }

    /// What comes next isn't from right after what came before.
    pub fn reset(&mut self) {
        if let Ok(d) = Self::fresh() {
            self.decoder = d;
        }
        self.times.clear();
        self.out.clear();
    }
}
