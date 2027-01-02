// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The song's video behind Cinema, in time with the song. While Cinema is open, one thread gets the pieces around the
//! moment that plays, and another makes pictures of them, a few ahead. When it closes, all of it is let go of.

use crate::clip;
use crate::gfx::*;
use crate::h264::H264;
use crate::model::Song;
use crate::net::{self, Error, Result};
use crate::store::log;
use crate::ui::{Ui, id};
use crate::yt::YT;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// With less blur than this (in percent) it's fetched larger.
const CLEAR: f64 = 9.0;
/// How many pictures are ready ahead of time, small ones and large ones.
const AHEAD: (usize, usize) = (8, 5);

// ---------------------------------------------------------------- the file

/// A number of `n` bytes, the largest first.
fn number(d: &[u8], at: usize, n: usize) -> Option<u64> {
    d.get(at..at.checked_add(n)?).map(|b| b.iter().fold(0, |v, b| v << 8 | *b as u64))
}

/// The boxes an MP4 is made of: what they're called, and what's in them.
fn boxes(d: &[u8]) -> Vec<(&[u8], &[u8])> {
    let (mut out, mut at) = (vec![], 0);
    while let (Some(size), Some(name)) = (number(d, at, 4), d.get(at + 4..at + 8)) {
        let (head, size) = match size {
            1 => (16, number(d, at + 8, 8).unwrap_or(0) as usize),
            0 => (8, d.len() - at),
            n => (8, n as usize),
        };
        let Some(end) = at.checked_add(size).filter(|e| size >= head && *e <= d.len()) else { break };
        out.push((name, &d[at + head..end]));
        at = end;
    }
    out
}

/// What's in a box inside of others.
fn inside<'a>(d: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(d, |d, name| boxes(d).into_iter().find(|b| b.0 == name.as_slice()).map(|b| b.1))
}

/// The start of a file: how to read the pictures, and where its pieces are.
#[derive(Debug, PartialEq)]
struct Head {
    /// What the decoder has to know first, ready to be sent.
    sets: Vec<u8>,
    /// How many bytes a part's length has.
    prefix: usize,
    ticks: f64,
    /// When each piece starts, and the bytes it is.
    pieces: Vec<(f64, u64, u64)>,
    seconds: f64,
}

const START: [u8; 4] = [0, 0, 0, 1];

impl Head {
    fn read(d: &[u8]) -> Option<Head> {
        let media = inside(d, &[b"moov", b"trak", b"mdia"])?;
        let mdhd = inside(media, &[b"mdhd"])?;
        let ticks = number(mdhd, if mdhd.first()? == &1 { 20 } else { 12 }, 4).filter(|t| *t > 0)? as f64;
        // (Before the first one there's a count, and before what's in that one there's its size.)
        let entry = boxes(inside(media, &[b"minf", b"stbl", b"stsd"])?.get(8..)?).into_iter().find(|b| b.0 == b"avc1")?.1;
        let avcc = inside(entry.get(78..)?, &[b"avcC"])?;
        let (mut sets, mut at) = (vec![], 5);
        for mask in [0x1F, 0xFF] {
            let n = avcc.get(at)? & mask;
            at += 1;
            for _ in 0..n {
                let long = number(avcc, at, 2)? as usize;
                sets.extend(START);
                sets.extend(avcc.get(at + 2..at + 2 + long)?);
                at += 2 + long;
            }
        }
        // The list of pieces; the first one starts right after it (and after what it says is in between).
        let mut place = 0;
        let mut pieces = vec![];
        let mut time = 0.0;
        for (name, body) in boxes(d) {
            place = (body.as_ptr() as usize - d.as_ptr() as usize) + body.len();
            if name != b"sidx" {
                continue;
            }
            let long = body.first()? == &1;
            let scale = number(body, 8, 4).filter(|s| *s > 0)? as f64;
            let first = if long { number(body, 20, 8)? } else { number(body, 16, 4)? };
            time = if long { number(body, 12, 8)? } else { number(body, 12, 4)? } as f64 / scale;
            let list = if long { 28 } else { 20 };
            let mut from = place as u64 + first;
            for i in 0..number(body, list + 2, 2)? as usize {
                let at = list + 4 + i * 12;
                let size = number(body, at, 4)? & 0x7FFF_FFFF;
                pieces.push((time, from, from + size.max(1) - 1));
                from += size;
                time += number(body, at + 4, 4)? as f64 / scale;
            }
        }
        let _ = place;
        Some(Head { sets, prefix: (avcc.get(4)? & 3) as usize + 1, ticks, pieces, seconds: time }).filter(|h| !h.pieces.is_empty())
    }
}

/// The pictures in a piece: when each is shown, and its bytes. In the order they're decoded in.
fn pictures(piece: &[u8], ticks: f64) -> Vec<(f64, &[u8])> {
    let mut out = vec![];
    let mut start = 0;
    let mut sizes: Vec<(f64, usize, usize)> = vec![];
    let mut read = || -> Option<()> {
        for (name, body) in boxes(piece) {
            let from = body.as_ptr() as usize - piece.as_ptr() as usize;
            if name == b"moof" {
                start = from - 8;
                for (_, traf) in boxes(body).into_iter().filter(|b| b.0 == b"traf") {
                    let tfhd = inside(traf, &[b"tfhd"])?;
                    let flags = number(tfhd, 1, 3)?;
                    let mut at = 8;
                    let mut field = |bit: u64, n: usize| if flags & bit != 0 { at += n; number(tfhd, at - n, n) } else { None };
                    let base = field(1, 8);
                    let _ = field(2, 4);
                    let (long, size) = (field(8, 4).unwrap_or(0), field(16, 4).unwrap_or(0));
                    let tfdt = inside(traf, &[b"tfdt"])?;
                    let mut time = number(tfdt, 4, if tfdt.first()? == &1 { 8 } else { 4 })?;
                    let mut place = base.map_or(start, |b| b as usize);
                    for (_, trun) in boxes(traf).into_iter().filter(|b| b.0 == b"trun") {
                        let flags = number(trun, 1, 3)?;
                        let count = number(trun, 4, 4)?;
                        let mut at = 8;
                        let mut next = |on: bool| if on { at += 4; number(trun, at - 4, 4).map(Some) } else { Some(None) };
                        if let Some(ahead) = next(flags & 1 != 0)? {
                            place = (start as i64 + ahead as u32 as i32 as i64).try_into().ok()?;
                        }
                        next(flags & 4 != 0)?;
                        for _ in 0..count.min(5000) {
                            let long = next(flags & 0x100 != 0)?.unwrap_or(long);
                            let size = next(flags & 0x200 != 0)?.unwrap_or(size) as usize;
                            next(flags & 0x400 != 0)?;
                            let later = next(flags & 0x800 != 0)?.unwrap_or(0) as u32 as i32;
                            sizes.push(((time as f64 + later as f64) / ticks, place, size));
                            time += long;
                            place = place.checked_add(size)?;
                        }
                    }
                }
            }
        }
        Some(())
    };
    read();
    for (at, place, size) in sizes {
        let Some(d) = place.checked_add(size).and_then(|e| piece.get(place..e)) else { break };
        out.push((at, d));
    }
    out
}

/// A picture's parts with a mark in front of each, where the file has their lengths.
fn marked(d: &[u8], prefix: usize, out: &mut Vec<u8>) {
    let mut at = 0;
    while let Some(long) = number(d, at, prefix) {
        let Some(part) = d.get(at + prefix..at + prefix + long as usize) else { break };
        out.extend(START);
        out.extend(part);
        at += prefix + long as usize;
    }
}

/// The memory of pictures that were shown, for the next ones.
static SPARE: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

/// A picture as videos have it: how bright each point is, and after that the two colors, one point of each for four of those.
/// That's less than half of what it takes to show it, so they wait like this.
pub struct Raw {
    data: Vec<u8>,
    w: usize,
    h: usize,
}

impl Raw {
    /// `light` comes with how far apart its rows are; the two colors with the same for them, and how far apart two of their
    /// points are.
    pub fn new((w, h): (u32, u32), light: (&[u8], usize), (blue, red, row, step): (&[u8], &[u8], usize, usize)) -> Raw {
        let (w, h) = (w as usize, h as usize);
        let (half, rows) = (w.div_ceil(2), h.div_ceil(2));
        let long = w * h + 2 * half * rows;
        let mut data = SPARE.lock().unwrap().pop().filter(|d| d.len() == long).unwrap_or_else(|| vec![128u8; long]);
        let (bright, colors) = data.split_at_mut(w * h);
        for (y, to) in bright.chunks_exact_mut(w).enumerate() {
            if let Some(from) = light.0.get(y * light.1..y * light.1 + w) {
                to.copy_from_slice(from);
            }
        }
        let (us, vs) = colors.split_at_mut(half * rows);
        for (all, from) in [(us, blue), (vs, red)] {
            for (y, to) in all.chunks_exact_mut(half).enumerate() {
                to.iter_mut().zip(from.get(y * row..).unwrap_or(&[]).iter().step_by(step)).for_each(|(to, from)| *to = *from);
            }
        }
        Raw { data, w, h }
    }

    /// One row of it, as it's shown.
    fn row(&self, y: usize, out: &mut [u8]) {
        let (w, half) = (self.w, self.w.div_ceil(2));
        let l = &self.data[y * w..(y + 1) * w];
        let at = w * self.h + y / 2 * half;
        let far = half * self.h.div_ceil(2);
        let (us, vs) = (&self.data[at..at + half], &self.data[at + far..at + far + half]);
        for x in quick(l, us, vs, out)..w {
            let (u, v) = (us[x / 2] as i32 - 128, vs[x / 2] as i32 - 128);
            let l = (l[x] as i32 - 16) * 298 + 128;
            let px = &mut out[x * 4..x * 4 + 4];
            px[0] = ((l + 541 * u) >> 8).clamp(0, 255) as u8;
            px[1] = ((l - 55 * u - 136 * v) >> 8).clamp(0, 255) as u8;
            px[2] = ((l + 459 * v) >> 8).clamp(0, 255) as u8;
            px[3] = 255;
        }
    }

    /// All of it, as it's shown. (`to` is where the last one was.)
    fn show(&self, to: &mut Pixels) {
        (to.w, to.h) = (self.w as u32, self.h as u32);
        to.data.resize(self.w * self.h * 4, 255);
        to.data.chunks_exact_mut(self.w * 4).enumerate().for_each(|(y, out)| self.row(y, out));
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let mut all = SPARE.lock().unwrap();
        if all.first().is_some_and(|a| a.len() != self.data.len()) {
            all.clear();
        }
        if all.len() < 2 {
            all.push(std::mem::take(&mut self.data));
        }
    }
}

/// Sixteen points at a time, as far as that goes. Returns how many were done.
#[cfg(target_arch = "x86_64")]
fn quick(light: &[u8], us: &[u8], vs: &[u8], out: &mut [u8]) -> usize {
    use std::arch::x86_64::*;
    let n = light.len() / 16 * 16;
    assert!(us.len() >= n / 2 && vs.len() >= n / 2 && out.len() >= n * 4);
    // (Every x86-64 processor has these.) In 64ths: what gets too large for that is white anyway.
    unsafe {
        let zero = _mm_setzero_si128();
        let of = |v: i16| _mm_set1_epi16(v);
        for x in (0..n).step_by(16) {
            let l = _mm_loadu_si128(light.as_ptr().add(x) as _);
            let load = |p: &[u8]| _mm_sub_epi16(_mm_unpacklo_epi8(_mm_loadl_epi64(p.as_ptr().add(x / 2) as _), zero), of(128));
            let (u, v) = (load(us), load(vs));
            let add_b = _mm_mullo_epi16(u, of(135));
            let add_g = _mm_sub_epi16(zero, _mm_add_epi16(_mm_mullo_epi16(u, of(14)), _mm_mullo_epi16(v, of(34))));
            let add_r = _mm_mullo_epi16(v, of(115));
            let bright = |half: __m128i| _mm_add_epi16(_mm_mullo_epi16(_mm_sub_epi16(half, of(16)), of(75)), of(32));
            let (l0, l1) = (bright(_mm_unpacklo_epi8(l, zero)), bright(_mm_unpackhi_epi8(l, zero)));
            let made = |add: __m128i| {
                let a = _mm_srai_epi16(_mm_adds_epi16(l0, _mm_unpacklo_epi16(add, add)), 6);
                let b = _mm_srai_epi16(_mm_adds_epi16(l1, _mm_unpackhi_epi16(add, add)), 6);
                _mm_packus_epi16(a, b)
            };
            let (b, g, r) = (made(add_b), made(add_g), made(add_r));
            let full = _mm_set1_epi8(-1);
            let (bg0, bg1) = (_mm_unpacklo_epi8(b, g), _mm_unpackhi_epi8(b, g));
            let (ra0, ra1) = (_mm_unpacklo_epi8(r, full), _mm_unpackhi_epi8(r, full));
            let to = out.as_mut_ptr().add(x * 4) as *mut __m128i;
            _mm_storeu_si128(to, _mm_unpacklo_epi16(bg0, ra0));
            _mm_storeu_si128(to.add(1), _mm_unpackhi_epi16(bg0, ra0));
            _mm_storeu_si128(to.add(2), _mm_unpacklo_epi16(bg1, ra1));
            _mm_storeu_si128(to.add(3), _mm_unpackhi_epi16(bg1, ra1));
        }
    }
    n
}

#[cfg(not(target_arch = "x86_64"))]
fn quick(_: &[u8], _: &[u8], _: &[u8], _: &mut [u8]) -> usize {
    0
}

/// How much of a picture's height is a black bar at the top, and as much at the bottom. None if it's too dark to tell.
fn bars(p: &Raw) -> Option<f32> {
    let (w, h) = (p.w, p.h);
    let row = |y: usize| {
        let mut out = vec![0; w * 4];
        p.row(y, &mut out);
        out.chunks_exact(4).step_by(3).map(|c| c[0].max(c[1]).max(c[2]) as u32).collect::<Vec<_>>()
    };
    let middle = (h * 2 / 5..h * 3 / 5).step_by(4).map(|y| row(y)).map(|r| r.iter().sum::<u32>() / r.len() as u32).max()?;
    let black = |y: usize| row(y).into_iter().filter(|v| *v > 26).count() * 100 < w / 3;
    let bar = (0..h / 4).find(|y| !black(*y) || !black(h - 1 - *y))?;
    (middle > 40).then(|| if bar < 4 { 0.0 } else { (bar + 1) as f32 / h as f32 })
}

/// How bright a picture is as a whole, 0 to 1.
fn light(p: &Pixels) -> f32 {
    let some = p.data.chunks_exact(4).step_by(97);
    let n = some.len().max(1) as f32;
    some.map(|c| 0.114 * c[0] as f32 + 0.587 * c[1] as f32 + 0.299 * c[2] as f32).sum::<f32>() / n / 255.0
}

// ---------------------------------------------------------------- the threads

struct Want {
    at: f64,
    asked: Instant,
}

/// What the window and the threads tell each other.
struct Shared {
    want: Mutex<Want>,
    /// The next pictures, each with the moment of the song it's for.
    ready: Mutex<VecDeque<(f64, Raw)>>,
    /// The narrowest black bars seen so far.
    bars: Mutex<Option<f32>>,
    bell: Condvar,
    closed: Arc<AtomicBool>,
    clear: bool,
}

impl Shared {
    fn done(&self) -> bool {
        self.closed.load(Ordering::Relaxed) || self.unseen()
    }

    /// Nobody has looked in a while: the song is paused, or the window is away. Then all of it goes, until somebody does.
    fn unseen(&self) -> bool {
        self.want.lock().unwrap().asked.elapsed() > Duration::from_secs(20)
    }

    fn at(&self) -> f64 {
        self.want.lock().unwrap().at
    }

    /// Waits until the window has taken something, or a moment.
    fn rest(&self, ms: u64) {
        let q = self.ready.lock().unwrap();
        drop(self.bell.wait_timeout(q, Duration::from_millis(ms)).unwrap());
    }
}

/// The pieces that are here, and the first one that's needed now. One thread fetches them in order.
struct Pieces {
    id: String,
    url: Mutex<String>,
    list: Vec<(f64, u64, u64)>,
    here: Mutex<(usize, HashMap<usize, Arc<Vec<u8>>>)>,
    came: Condvar,
    shared: Arc<Shared>,
}

/// How many pieces are fetched ahead (each is about five seconds).
const NEXT: usize = 4;

impl Pieces {
    fn fetch(&self) {
        let mut tries = 0;
        while !self.shared.done() {
            let missing = {
                let mut h = self.here.lock().unwrap();
                let first = h.0;
                h.1.retain(|n, _| (first..first + NEXT).contains(n));
                (first..(first + NEXT).min(self.list.len())).find(|n| !h.1.contains_key(n))
            };
            let Some(n) = missing else {
                let h = self.here.lock().unwrap();
                drop(self.came.wait_timeout(h, Duration::from_millis(200)).unwrap());
                continue;
            };
            let url = self.url.lock().unwrap().clone();
            match YT.piece(&url, self.list[n].1, self.list[n].2) {
                Ok(d) => {
                    tries = 0;
                    self.here.lock().unwrap().1.insert(n, Arc::new(d));
                    self.came.notify_all();
                }
                Err(e) => {
                    tries += 1;
                    if tries > 4 {
                        log(&format!("video: {}: gave up: {e}", self.id));
                        return self.shared.closed.store(true, Ordering::Relaxed);
                    }
                    if matches!(e, Error::Status(_)) {
                        // Its address is too old: the same file at another one.
                        YT.forget(&self.id);
                        let whole = self.list.last().map_or(0, |l| l.2 + 1);
                        if let Some(m) = YT.moving(&self.id).ok().and_then(|m| m.into_iter().find(|m| m.length == whole)) {
                            *self.url.lock().unwrap() = m.url;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(400 * tries));
                }
            }
        }
    }

    /// A piece, once it's here. None if something else is wanted by now.
    fn get(&self, n: usize, still: impl Fn() -> bool) -> Option<Arc<Vec<u8>>> {
        let mut h = self.here.lock().unwrap();
        h.0 = n;
        self.came.notify_all();
        loop {
            if let Some(d) = h.1.get(&n) {
                return Some(d.clone());
            }
            if self.shared.done() || !still() {
                return None;
            }
            h = self.came.wait_timeout(h, Duration::from_millis(60)).unwrap().0;
        }
    }
}

fn run(s: &Arc<Shared>, song: &Song) -> Result<()> {
    let Some(clip) = clip::find(song, &s.closed)? else { return Ok(()) };
    let all = YT.moving(&clip.id)?;
    let most = if YT.saves() { 240 } else if s.clear { 720 } else { 360 };
    let Some(file) = all.iter().filter(|m| m.height <= most).max_by_key(|m| m.height).or(all.iter().min_by_key(|m| m.height)) else { return Ok(()) };
    let start = YT.piece(&file.url, 0, file.index)?;
    let Some(head) = Head::read(&start) else { return net::other("this video's file looks different") };
    let mut decoder = H264::new().map_err(|e| Error::Other(e.to_string()))?;
    let pieces = Arc::new(Pieces { id: clip.id.clone(), url: Mutex::new(file.url.clone()), list: head.pieces.clone(), here: Default::default(), came: Condvar::new(), shared: s.clone() });
    std::thread::spawn({
        let p = pieces.clone();
        move || p.fetch()
    });
    let ahead = if s.clear { AHEAD.1 } else { AHEAD.0 };
    // The moment of the song to go on from. None: where it is now.
    let mut next: Option<f64> = None;
    // The last moment there's a picture for (in the song's), so it's known when the song has jumped.
    let mut last = f64::NAN;
    let mut bytes = vec![];
    let place = |v: f64| head.pieces.iter().rposition(|p| p.0 <= v).unwrap_or(0);
    'jump: while !s.done() {
        let at = next.take().unwrap_or_else(|| s.at());
        let (mut off, mut end) = clip.part(at);
        let v = at + off;
        if v < -0.5 || v > head.seconds {
            s.ready.lock().unwrap().clear();
            s.rest(100); // the song goes on without it here
            continue;
        }
        let (mut n, from) = (place(v), v - 0.05);
        decoder.reset();
        let mut first = true;
        // The song went somewhere else.
        let jumped = |last: f64| {
            let now = s.at();
            let queue = s.ready.lock().unwrap().front().map(|f| f.0);
            queue.is_some_and(|f| f > now + 1.0) || !last.is_nan() && now > last + 1.0 || !last.is_nan() && now < last - 3.0
        };
        last = f64::NAN;
        while let Some(piece) = pieces.get(n, || !jumped(last)) {
            for (when, d) in pictures(&piece, head.ticks) {
                bytes.clear();
                if first {
                    bytes.extend(&head.sets);
                }
                first = false;
                marked(d, head.prefix, &mut bytes);
                if decoder.send(&bytes, when).is_err() {
                    continue;
                }
                loop {
                    let now = s.at();
                    let made = decoder.next(|v| v >= from && v - off >= now - 0.08).map_err(|e| Error::Other(e.to_string()))?;
                    let Some((v, p)) = made else { break };
                    let mut t = v - off;
                    if v < from {
                        continue;
                    }
                    if t >= end - 0.001 {
                        // The next part of the song goes with another place in the video. (Or hardly: then it's only a
                        // little sooner or later from here on.)
                        let part = clip.part(end);
                        if (part.0 - off).abs() > 0.5 {
                            next = Some(end);
                            continue 'jump;
                        }
                        (off, end) = part;
                        t = v - off;
                    }
                    last = t;
                    let Some(p) = p else { continue };
                    if let Some(b) = bars(&p) {
                        let mut least = s.bars.lock().unwrap();
                        *least = Some(least.map_or(b, |l| l.min(b)));
                    }
                    let mut q = s.ready.lock().unwrap();
                    q.push_back((t, p));
                    while q.len() >= ahead && !s.done() {
                        q = s.bell.wait_timeout(q, Duration::from_millis(100)).unwrap().0;
                        let now = s.want.lock().unwrap().at;
                        if q.front().is_some_and(|f| f.0 > now + 1.0) || q.back().is_some_and(|b| b.0 < now - 1.0) {
                            break;
                        }
                    }
                }
                if s.done() {
                    return Ok(());
                }
                if jumped(last) {
                    s.ready.lock().unwrap().clear();
                    last = f64::NAN;
                    continue 'jump;
                }
            }
            n += 1;
            if n >= head.pieces.len() {
                // The end: nothing more until the song goes back.
                while !s.done() && !jumped(last) {
                    s.rest(100);
                }
                break;
            }
        }
        s.ready.lock().unwrap().clear();
    }
    Ok(())
}

// ---------------------------------------------------------------- behind Cinema

/// The one that's on.
struct On {
    song: String,
    shared: Arc<Shared>,
}

#[derive(Default)]
pub struct Video {
    on: Option<On>,
    /// The picture that shows, and which moment of the song it's for.
    image: Option<(Image, f64)>,
    /// How bright it is, and that gliding along.
    light: (f32, f32),
    /// Where they're made into what's shown.
    shown: Pixels,
    /// How much of a picture is seen, as of the last frame.
    pub seen: f32,
}

impl Drop for On {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Relaxed);
        self.shared.bell.notify_all();
    }
}

impl Video {
    /// Cinema was closed: nothing of it stays.
    pub fn close(&mut self) {
        if self.on.is_some() || self.image.is_some() {
            *self = Default::default();
            SPARE.lock().unwrap().clear();
        }
    }

    /// Draws the song's video over everything, as far as it's there.
    pub fn draw(&mut self, ui: &mut Ui, song: &Song, at: f64, playing: bool, blur: f64, opacity: f32) {
        let (key, clear) = (song.key(), blur < CLEAR);
        let same = self.on.as_ref().is_some_and(|o| o.song == key);
        if !same || self.on.as_ref().is_some_and(|o| o.shared.unseen() || o.shared.clear != clear && !ui.is_down) {
            let shared = Arc::new(Shared { want: Mutex::new(Want { at, asked: Instant::now() }), ready: Default::default(), bars: Default::default(), bell: Condvar::new(), closed: Default::default(), clear });
            self.on = Some(On { song: key, shared: shared.clone() });
            if !same {
                ui.launch(id("video in"), 0.0, 0.0, 1.0);
                self.image = self.image.take().map(|i| (i.0, f64::NAN)); // the last one's fades away
            }
            let song = song.clone();
            let _ = std::thread::Builder::new().name("video".into()).spawn(move || {
                if let Err(e) = run(&shared, &song)
                    && !crate::net::search_rests().is_some_and(|_| matches!(e, crate::net::Error::Refused(_)))
                {
                    log(&format!("video: {}: {e}", song.title));
                }
                // Nothing of it stays, not even the memory of its pictures.
                shared.ready.lock().unwrap().clear();
                SPARE.lock().unwrap().clear();
            });
        }
        let Some(on) = &self.on else { return };
        *on.shared.want.lock().unwrap() = Want { at, asked: Instant::now() };
        // The newest one whose moment has come.
        let (mut now, soon);
        {
            let mut q = on.shared.ready.lock().unwrap();
            now = None;
            while q.front().is_some_and(|f| f.0 <= at + 0.004) {
                now = q.pop_front(); // (the moment of one before it has passed already)
            }
            soon = q.front().map(|f| f.0 - at);
        }
        if let Some((t, p)) = now {
            on.shared.bell.notify_all();
            p.show(&mut self.shown);
            self.light.0 = light(&self.shown);
            if let Some(i) = ui.g.upload(&self.shown) {
                self.image = Some((i, t));
            }
        }
        if playing {
            // (Without one that's ready, soon enough to see when there is.)
            ui.later(soon.unwrap_or(0.05).clamp(0.004, 0.25));
        }
        let there = self.image.as_ref().is_some_and(|i| (i.1 - at).abs() < 1.5);
        let v = ui.glide(id("video in"), if there { 1.0 } else { 0.0 }, if there { 900.0 } else { 500.0 });
        self.seen = if self.image.is_some() { v * opacity } else { 0.0 };
        if v <= 0.001 {
            if !there {
                self.image = None;
            }
            self.light.1 = self.light.0;
            return;
        }
        self.light.1 += (self.light.0 - self.light.1) * (1.0 - (-ui.dt * 3.5).exp());
        if let Some((i, _)) = &self.image {
            let all = rect(0.0, 0.0, ui.w, ui.h);
            // Black bars are outside of the window.
            let bars = on.shared.bars.lock().unwrap().unwrap_or(0.0);
            let bars = ui.glide(id("video bars"), bars, 900.0);
            ui.g.image_blurred(i, all, bars, (blur / 100.0) as f32 * 0.055 * ui.w, v * opacity);
            // Dark enough for the words on it: a bright scene more than one at night.
            let dark = (0.1 + 0.62 * self.light.1).min(0.52);
            ui.g.fill(all, 0.0, Color::rgb(0.0, 0.0, 0.0).alpha(dark * v * opacity));
        }
    }
}

/// Finds the next song's video ahead of time, once this one's is there.
pub fn look_ahead(song: &Song) {
    static LAST: Mutex<String> = Mutex::new(String::new());
    let key = song.key();
    if std::mem::replace(&mut *LAST.lock().unwrap(), key.clone()) == key {
        return;
    }
    let song = song.clone();
    std::thread::spawn(move || { let _ = clip::find(&song, &Default::default()); });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(r: Raw) -> Pixels {
        let mut p = Pixels::default();
        r.show(&mut p);
        p
    }

    #[test]
    fn colors_come_out_right() {
        // White, black, red, green and blue as they are in videos, both ways, and all sizes.
        for (y, u, v, want) in [(235u8, 128u8, 128u8, [255, 255, 255]), (16, 128, 128, [0, 0, 0]), (63, 102, 240, [0, 0, 255]), (173, 42, 26, [0, 255, 0]), (32, 240, 118, [255, 0, 0]), (126, 128, 128, [128, 128, 128])] {
            for w in [16usize, 17, 34, 40] {
                let (l, both) = (vec![y; 64 * 4], [u, v].repeat(64 * 2));
                let p = shown(Raw::new((w as u32, 4), (&l, 64), (&both, &both[1..], 64, 2)));
                assert_eq!(p.data.len(), w * 16);
                for px in p.data.chunks_exact(4) {
                    assert!((0..3).all(|i| (px[i] as i32 - want[i] as i32).abs() <= 3) && px[3] == 255, "{y} {u} {v}, {w} wide: {px:?}");
                }
            }
        }
        // Sixteen at a time is the same as one at a time.
        let any = |n: usize, by: usize| (0..n).map(|i| (i * by % 256) as u8).collect::<Vec<_>>();
        let (l, u, v) = (any(4096, 37), any(2048, 91), any(2048, 53));
        let whole = shown(Raw::new((64, 8), (&l, 64), (&u, &v, 32, 1)));
        for x in 0..64u32 {
            let one = shown(Raw::new((1, 8), (&l[x as usize..], 64), (&u[x as usize / 2..], &v[x as usize / 2..], 32, 1)));
            for y in 0..8 {
                let at = (y * 64 + x as usize) * 4;
                assert!((0..4).all(|i| (whole.data[at + i] as i32 - one.data[y * 4 + i] as i32).abs() <= 3), "{x} {y}");
            }
        }
    }

    #[test]
    fn black_bars() {
        let p = |bar: usize, side: u8| {
            // (16 is black in videos.)
            let mut d = vec![16u8; 160 * 90];
            for y in bar..90 - bar { d[y * 160..(y + 1) * 160].fill(16 + (side as u32 * 219 / 255) as u8) }
            Raw::new((160, 90), (&d, 160), (&[128; 80 * 45], &[128; 80 * 45], 80, 1))
        };
        assert_eq!(bars(&p(0, 200)), Some(0.0));
        assert!((bars(&p(12, 200)).unwrap() - 13.0 / 90.0).abs() < 0.001);
        assert_eq!((bars(&p(12, 10)), bars(&p(40, 200))), (None, None));
    }

    #[test]
    fn broken_files_do_no_harm() {
        let boxed = |name: &[u8], body: Vec<u8>| [&(body.len() as u32 + 8).to_be_bytes()[..], name, &body].concat();
        let n = |v: u32| v.to_be_bytes().to_vec();
        // The start of a file with two pieces, and one of them with three pictures.
        let avcc = boxed(b"avcC", [vec![1, 77, 64, 30, 0xFF, 0xE1, 0, 3, 7, 8, 9, 1, 0, 2, 5, 6]].concat());
        let stsd = boxed(b"stsd", [n(0), n(1), boxed(b"avc1", [vec![0; 78], avcc].concat())].concat());
        let mdhd = boxed(b"mdhd", [n(0), n(0), n(0), n(24000), n(0), n(0)].concat());
        let moov = boxed(b"moov", boxed(b"trak", boxed(b"mdia", [mdhd, boxed(b"minf", boxed(b"stbl", stsd))].concat())));
        let sidx = boxed(b"sidx", [n(0), n(1), n(24000), n(0), n(0), n(2), n(1000), n(48000), n(0), n(500), n(24000), n(0)].concat());
        let start = [moov, sidx].concat();
        let h = Head::read(&start).unwrap();
        let from = start.len() as u64;
        assert_eq!((h.sets.clone(), h.prefix, h.ticks, h.seconds), (vec![0, 0, 0, 1, 7, 8, 9, 0, 0, 0, 1, 5, 6], 4, 24000.0, 3.0));
        assert_eq!(h.pieces, [(0.0, from, from + 999), (2.0, from + 1000, from + 1499)]);
        let trun = boxed(b"trun", [n(0xA01), n(3), n(0), n(4), n(2000), n(5), n(0), n(6), n(1000)].concat());
        let moof = |trun: Vec<u8>| boxed(b"moof", boxed(b"traf", [boxed(b"tfhd", [n(0x020008), n(1), n(1000)].concat()), boxed(b"tfdt", [n(0), n(48000)].concat()), trun].concat()));
        let long = moof(trun.clone()).len() as u32 + 8;
        let mut trun = trun;
        trun[16..20].copy_from_slice(&long.to_be_bytes());
        let piece = [moof(trun), boxed(b"mdat", (0..15).collect())].concat();
        let all = pictures(&piece, 24000.0);
        assert_eq!(all.iter().map(|p| (p.0 * 24.0).round() as i32).collect::<Vec<_>>(), [50, 49, 51]);
        assert_eq!(all.iter().map(|p| p.1.to_vec()).collect::<Vec<_>>(), [vec![0, 1, 2, 3], vec![4, 5, 6, 7, 8], vec![9, 10, 11, 12, 13, 14]]);
        let mut out = vec![];
        marked(&[0, 0, 0, 2, 9, 9, 0, 0, 0, 1, 8, 0, 0, 0, 99, 1], 4, &mut out);
        assert_eq!(out, [0, 0, 0, 1, 9, 9, 0, 0, 0, 1, 8]);
        // Damaged on the way.
        let mut seed = 5u64;
        let mut dice = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
        for _ in 0..40_000 {
            for whole in [&start, &piece] {
                let mut d = whole.clone();
                for _ in 0..1 + dice(4) { let at = dice(d.len()); d[at] = dice(256) as u8; }
                d.truncate(1 + dice(d.len()));
                let _ = Head::read(&d);
                pictures(&d, 24000.0).iter().for_each(|p| { out.clear(); marked(p.1, 4, &mut out) });
            }
        }
    }
}

// ---------------------------------------------------------------- trying it out

/// What's found for a song, and how fast its pictures are made; with a folder, a few of them go there.
pub fn probe(words: &str, folder: Option<&str>) {
    let Some(song) = crate::ytm::search_songs(words).ok().and_then(|s| s.into_iter().next()) else { return println!("no such song") };
    println!("{} by {}, {:.0} s, {:?}", song.title, song.artist, song.duration, song.youtube_id);
    let since = Instant::now();
    let closed = Arc::new(AtomicBool::new(false));
    let clip = match clip::find(&song, &closed) {
        Ok(Some(c)) => c,
        other => return println!("no video: {other:?} after {:.1} s", since.elapsed().as_secs_f64()),
    };
    println!("{clip:?} after {:.1} s", since.elapsed().as_secs_f64());
    let s = Arc::new(Shared { want: Mutex::new(Want { at: 0.0, asked: Instant::now() }), ready: Default::default(), bars: Default::default(), bell: Condvar::new(), closed: closed.clone(), clear: std::env::var_os("YIELD_CLEAR").is_some() });
    let t = std::thread::spawn({
        let (s, song) = (s.clone(), song.clone());
        move || run(&s, &song)
    });
    let long = song.duration.max(60.0);
    let next = |limit: u64| {
        let since = Instant::now();
        while since.elapsed() < Duration::from_secs(limit) {
            if let Some(f) = s.ready.lock().unwrap().pop_front() {
                s.bell.notify_all();
                return Some(f);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        None
    };
    for at in [0.0, long * 0.25, long * 0.5, long * 0.75, long * 0.3] {
        s.want.lock().unwrap().at = at;
        let since = Instant::now();
        let mut got = None;
        while since.elapsed() < Duration::from_secs(12) {
            got = next(12);
            if got.as_ref().is_none_or(|g| (g.0 - at).abs() < 0.5) {
                break;
            }
        }
        let Some((t, p)) = got else { println!("{at:.1}: nothing"); continue };
        println!("{at:.1}: a picture for {t:.2} ({}x{}) after {:.2} s", p.w, p.h, since.elapsed().as_secs_f64());
        if let Some(f) = folder {
            let mut shown = Pixels::default();
            p.show(&mut shown);
            let _ = save_png(&shown, &format!("{f}/{at:.0}.png"));
        }
    }
    // As fast as they can be made.
    let (since, mut n, mut last) = (Instant::now(), 0, 0.0);
    while since.elapsed() < Duration::from_secs(3) {
        let Some((t, _)) = next(3) else { break };
        s.want.lock().unwrap().at = t;
        (n, last) = (n + 1, t);
    }
    println!("{n} pictures in {:.1} s, up to {last:.1}", since.elapsed().as_secs_f64());
    // In real time, for measuring what that takes.
    let from = last + 1.0;
    let (since, mut n) = (Instant::now(), 0);
    while std::env::var_os("YIELD_STEADY").is_some() && since.elapsed() < Duration::from_secs(8) {
        let at = from + since.elapsed().as_secs_f64();
        s.want.lock().unwrap().at = at;
        while let Some(_) = { let mut q = s.ready.lock().unwrap(); if q.front().is_some_and(|f| f.0 <= at) { q.pop_front() } else { None } } {
            s.bell.notify_all();
            n += 1;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    println!("{n} pictures at their own pace");
    closed.store(true, Ordering::Relaxed);
    println!("{:?}", t.join().map_err(|_| "it broke"));
}
