// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Turns a song's file into samples. Seeking lands on the exact one, so lyrics stay in time.

use crate::opus::{self, Opus};
use crate::yt::{Reader, Source};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SErr;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::units::Time;

impl MediaSource for Reader {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.length())
    }
}

enum Codec {
    Own(Box<dyn AudioDecoder>),
    /// Windows' own, for High quality.
    Opus(Opus),
}

pub struct Decoder {
    format: Box<dyn FormatReader>,
    codec: Codec,
    track: u32,
    pub rate: u32,
    /// Seconds per tick of the file's clock.
    tick: f64,
    /// Decoded and not handed out yet, always stereo.
    ready: Vec<f32>,
    taken: usize,
    scratch: Vec<f32>,
    /// Where the next sample handed out is, in seconds.
    pub at: f64,
    pub seconds: f64,
    source: Source,
    closed: Arc<AtomicBool>,
}

impl Decoder {
    pub fn open(source: &Source, closed: Arc<AtomicBool>) -> Result<Decoder, String> {
        let (media, ext, known): (Box<dyn MediaSource>, String, f64) = match source {
            Source::Memory(b) => (Box::new(b.reader(closed.clone())), b.extension.into(), b.seconds),
            Source::File(p) => {
                let ext = std::path::Path::new(p).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                (Box::new(std::fs::File::open(p).map_err(|e| e.to_string())?), ext, 0.0)
            }
        };
        let mut hint = Hint::new();
        hint.with_extension(&ext);
        let stream = MediaSourceStream::new(media, Default::default());
        let format = symphonia::default::get_probe().probe(&hint, stream, Default::default(), Default::default()).map_err(|e| e.to_string())?;
        let track = format.default_track(TrackType::Audio).ok_or("no sound in this file")?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("no sound in this file")?;
        let rate = params.sample_rate.unwrap_or(44100);
        let tick = track.time_base.map_or(1.0 / rate as f64, |b| b.numer.get() as f64 / b.denom.get() as f64);
        // Some files (WebM) only say how long they are as a whole, not for the track.
        let info = format.media_info();
        let whole = info.duration.zip(info.time_base).map(|(d, b)| d.get() as f64 * b.numer.get() as f64 / b.denom.get() as f64);
        let seconds = [track.duration.map(|d| d.get() as f64 * tick), whole, Some(known)].into_iter().flatten().find(|s| *s > 1.0).unwrap_or(0.0);
        let (codec, rate) = if params.codec == CODEC_ID_OPUS {
            let channels = params.channels.as_ref().map_or(2, |c| c.count());
            (Codec::Opus(Opus::new(channels, params.extra_data.as_deref().unwrap_or(&[])).map_err(|e| format!("Windows can't play Opus: {e}"))?), opus::RATE)
        } else {
            (Codec::Own(symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(|e| e.to_string())?), rate)
        };
        let id = track.id;
        let mut me = Decoder { format, codec, track: id, rate, tick, ready: Vec::new(), taken: 0, scratch: Vec::new(), at: 0.0, seconds, source: source.clone(), closed };
        me.more()?; // the real sample rate is only known once something is decoded
        Ok(me)
    }

    /// Decodes the next piece and returns where it starts; None at the end.
    fn more(&mut self) -> Result<Option<f64>, String> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => return Ok(None),
                Err(SErr::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id != self.track {
                continue;
            }
            let start = packet.pts.get() as f64 * self.tick;
            let own = match &mut self.codec {
                Codec::Own(d) => d,
                Codec::Opus(o) => {
                    self.taken = 0;
                    // (A packet it can't make sense of is left out, like below.)
                    if o.decode(&packet.data, &mut self.ready).is_ok() && !self.ready.is_empty() {
                        self.rate = opus::RATE;
                        return Ok(Some(start));
                    }
                    self.ready.clear();
                    continue;
                }
            };
            match own.decode(&packet) {
                Ok(buf) => {
                    let ch = buf.spec().channels().count().max(1);
                    self.rate = buf.spec().rate();
                    self.scratch.resize(buf.samples_interleaved(), 0.0);
                    buf.copy_to_slice_interleaved(&mut self.scratch);
                    self.ready.clear();
                    self.taken = 0;
                    for f in self.scratch.chunks_exact(ch) {
                        self.ready.push(f[0]);
                        self.ready.push(if ch > 1 { f[1] } else { f[0] });
                    }
                    if !self.ready.is_empty() {
                        return Ok(Some(start));
                    }
                }
                Err(SErr::DecodeError(_)) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    /// Fills `out` with stereo samples; fewer than asked only at the end.
    pub fn read(&mut self, out: &mut [f32]) -> Result<usize, String> {
        let mut done = 0;
        while done < out.len() {
            if self.taken >= self.ready.len() && self.more()?.is_none() {
                break;
            }
            let n = (out.len() - done).min(self.ready.len() - self.taken);
            out[done..done + n].copy_from_slice(&self.ready[self.taken..self.taken + n]);
            self.taken += n;
            done += n;
        }
        self.at += (done / 2) as f64 / self.rate as f64;
        Ok(done)
    }

    pub fn seek(&mut self, to: f64) -> Result<(), String> {
        self.jump(to).or_else(|_| {
            // A reader that has been to the end of the file can't go back: a fresh one can.
            *self = Decoder::open(&self.source, self.closed.clone())?;
            self.jump(to)
        })
    }

    fn jump(&mut self, to: f64) -> Result<(), String> {
        let to = to.clamp(0.0, (self.seconds - 0.05).max(0.0));
        self.ready.clear();
        self.taken = 0;
        // Opus needs a moment before the place to sound right there.
        let lead = if matches!(self.codec, Codec::Opus(_)) { 0.1 } else { 0.0 };
        let time = Time::try_from_secs_f64((to - lead).max(0.0)).ok_or("no such time")?;
        self.format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track) }).map_err(|e| e.to_string())?;
        match &mut self.codec {
            Codec::Own(d) => d.reset(),
            Codec::Opus(o) => o.reset(),
        }
        // Decode up to the very sample.
        while let Some(start) = self.more()? {
            let end = start + (self.ready.len() / 2) as f64 / self.rate as f64;
            if end > to {
                self.taken = (((to - start).max(0.0) * self.rate as f64).round() as usize * 2).min(self.ready.len());
                break;
            }
        }
        self.at = to;
        Ok(())
    }
}
