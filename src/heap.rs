// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Where everything Yield makes is kept. Windows' own heap puts a new thing anywhere there's room, on purpose, so the few
//! hundred small things that come and go with every frame wander over all of it, and all of it has to stay in memory. Here
//! they always go to the lowest place that's free: the same few pages again and again, and the broom (memory.rs) can take
//! the rest away.

use std::alloc::{GlobalAlloc, Layout};
use std::cell::UnsafeCell;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::{AcquireSRWLockExclusive, ReleaseSRWLockExclusive, SRWLOCK};

const PAGE: usize = 4096;
/// How many pages there are at most: 256 MB. (Only addresses. What's beyond comes straight from Windows.)
const PAGES: usize = 1 << 16;
/// From here on straight from Windows, and straight back.
const LARGE: usize = 1 << 20;
/// Empty pages in a row that aren't kept for the next time.
const LONG: usize = 64;

/// Small things share pages with others of about their size.
const SIZES: [u16; 21] = [16, 32, 48, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 640, 768, 1024, 1360, 2048];
const MOST: usize = 2048;
/// Which of those, for each 16 bytes.
const KIND: [u8; MOST / 16 + 1] = {
    let (mut all, mut i, mut k) = ([0; MOST / 16 + 1], 0, 0);
    while i < all.len() {
        if i * 16 > SIZES[k] as usize {
            k += 1;
        }
        all[i] = k as u8;
        i += 1;
    }
    all
};

/// 64 pages: which are taken, which have memory behind them, and which have room for one more of each size.
#[derive(Clone, Copy)]
struct Row {
    taken: u64,
    ready: u64,
    room: [u64; SIZES.len()],
}

/// A page of small things: the first free place (each says where the next one is), how many are in use, and how many
/// places were ever used. The ones after that weren't touched yet.
#[derive(Clone, Copy)]
struct Page {
    free: u16,
    used: u16,
    made: u16,
}

const NONE: u16 = u16::MAX;

struct State {
    base: usize,
    /// The row to begin looking in, for free pages and for room for each size.
    low: usize,
    lows: [usize; SIZES.len()],
    /// Rows that were ever used.
    rows: usize,
    row: [Row; PAGES / 64],
    page: [Page; PAGES],
}

pub struct Heap {
    /// Where the first page is, once there is one.
    base: AtomicUsize,
    lock: UnsafeCell<SRWLOCK>,
    state: UnsafeCell<State>,
}

// Only one thread at a time gets to the state.
unsafe impl Sync for Heap {}

enum Place {
    Small(usize),
    Pages(usize),
    Large,
}

fn place(l: Layout) -> Place {
    let (size, align) = (l.size(), l.align());
    if size <= MOST && align <= 16 {
        return Place::Small(KIND[size.div_ceil(16)] as usize);
    }
    if size >= LARGE || align > PAGE {
        return Place::Large;
    }
    // (Its size is a multiple of what it has to stand on: then every place in a page is right.)
    match (0..SIZES.len()).find(|k| SIZES[*k] as usize >= size && SIZES[*k] as usize % align == 0) {
        Some(k) if size <= MOST => Place::Small(k),
        _ => Place::Pages(size.div_ceil(PAGE)),
    }
}

impl State {
    fn free(&mut self, at: usize, n: usize) {
        for p in at..at + n {
            self.row[p / 64].taken &= !(1 << (p % 64));
        }
        self.low = self.low.min(at / 64);
        if n >= LONG {
            self.put_back(at, n);
        }
    }

    /// Takes these pages, with memory behind them. False if Windows has none.
    unsafe fn hold(&mut self, at: usize, n: usize) -> bool {
        let mut p = at;
        while p < at + n {
            if self.row[p / 64].ready >> (p % 64) & 1 == 1 {
                p += 1;
                continue;
            }
            let from = p;
            // (A few more than needed: it's asked less often then.)
            let end = (at + n).max((p + 16).min(PAGES));
            while p < end && self.row[p / 64].ready >> (p % 64) & 1 == 0 {
                p += 1;
            }
            if unsafe { VirtualAlloc(Some((self.base + from * PAGE) as _), (p - from) * PAGE, MEM_COMMIT, PAGE_READWRITE) }.is_null() {
                return false;
            }
            (from..p).for_each(|p| self.row[p / 64].ready |= 1 << (p % 64));
        }
        for p in at..at + n {
            self.row[p / 64].taken |= 1 << (p % 64);
        }
        self.rows = self.rows.max((at + n).div_ceil(64));
        true
    }

    /// The lowest `n` free pages in a row.
    unsafe fn pages(&mut self, n: usize) -> Option<usize> {
        while self.low < PAGES / 64 && self.row[self.low].taken == u64::MAX {
            self.low += 1;
        }
        let (mut p, mut run) = (self.low * 64, 0);
        while p < PAGES {
            let left = self.row[p / 64].taken >> (p % 64);
            if left & 1 == 1 {
                (p, run) = (p + (!left).trailing_zeros().min(64 - p as u32 % 64) as usize, 0);
                continue;
            }
            let free = (left.trailing_zeros().min(64 - p as u32 % 64) as usize).min(n - run);
            (p, run) = (p + free, run + free);
            if run == n {
                return unsafe { self.hold(p - n, n) }.then_some(p - n);
            }
        }
        None
    }

    unsafe fn small(&mut self, k: usize) -> *mut u8 {
        let mut w = self.lows[k];
        while w < self.rows && self.row[w].room[k] == 0 {
            w += 1;
        }
        self.lows[k] = w;
        let p = if w < self.rows {
            w * 64 + self.row[w].room[k].trailing_zeros() as usize
        } else {
            let Some(p) = (unsafe { self.pages(1) }) else { return null_mut() };
            self.page[p] = Page { free: NONE, used: 0, made: 0 };
            self.row[p / 64].room[k] |= 1 << (p % 64);
            self.lows[k] = p / 64;
            p
        };
        let (size, page) = (SIZES[k] as usize, &mut self.page[p]);
        let start = self.base + p * PAGE;
        let i = if page.free != NONE {
            let i = page.free;
            page.free = unsafe { *((start + i as usize * size) as *const u16) };
            i
        } else {
            page.made += 1;
            page.made - 1
        };
        page.used += 1;
        if page.free == NONE && page.made as usize == PAGE / size {
            self.row[p / 64].room[k] &= !(1 << (p % 64));
        }
        (start + i as usize * size) as _
    }

    unsafe fn drop_small(&mut self, at: usize, k: usize) {
        let (p, size) = ((at - self.base) / PAGE, SIZES[k] as usize);
        let page = &mut self.page[p];
        unsafe { *(at as *mut u16) = page.free };
        page.free = (at % PAGE / size) as u16;
        page.used -= 1;
        if page.used == 0 {
            self.row[p / 64].room[k] &= !(1 << (p % 64));
            return self.free(p, 1);
        }
        self.row[p / 64].room[k] |= 1 << (p % 64);
        self.lows[k] = self.lows[k].min(p / 64);
    }

    fn put_back(&mut self, at: usize, n: usize) {
        let mut p = at;
        while p < at + n {
            let here = |s: &State, p: usize| (s.row[p / 64].ready & !s.row[p / 64].taken) >> (p % 64) & 1 == 1;
            let from = p;
            while p < at + n && here(self, p) {
                self.row[p / 64].ready &= !(1 << (p % 64));
                p += 1;
            }
            if p > from {
                let _ = unsafe { VirtualFree((self.base + from * PAGE) as _, (p - from) * PAGE, MEM_DECOMMIT) };
            }
            p += 1;
        }
    }
}

impl Heap {
    pub const fn new() -> Heap {
        let row = Row { taken: 0, ready: 0, room: [0; SIZES.len()] };
        let state = State { base: 0, low: 0, lows: [0; SIZES.len()], rows: 0, row: [row; PAGES / 64], page: [Page { free: 0, used: 0, made: 0 }; PAGES] };
        Heap { base: AtomicUsize::new(0), lock: UnsafeCell::new(SRWLOCK { Ptr: null_mut() }), state: UnsafeCell::new(state) }
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        unsafe {
            AcquireSRWLockExclusive(self.lock.get());
            let t = f(&mut *self.state.get());
            ReleaseSRWLockExclusive(self.lock.get());
            t
        }
    }

    /// Sees to it that there are addresses to give away.
    fn begin(&self, s: &mut State) -> bool {
        if s.base == 0 {
            s.base = unsafe { VirtualAlloc(None, PAGES * PAGE, MEM_RESERVE, PAGE_READWRITE) } as usize;
            self.base.store(s.base, Ordering::Release);
        }
        s.base != 0
    }

    /// Empty pages go back to Windows.
    pub fn tidy(&self) {
        let rows = self.with(|s| s.rows);
        // (A little at a time: others are waiting for the next frame.)
        (0..rows).for_each(|w| self.with(|s| if s.row[w].ready & !s.row[w].taken != 0 { s.put_back(w * 64, 64) }));
    }

    fn inside(&self, p: *mut u8) -> bool {
        let base = self.base.load(Ordering::Acquire);
        base != 0 && (base..base + PAGES * PAGE).contains(&(p as usize))
    }
}

unsafe fn large(l: Layout) -> *mut u8 {
    // (Windows gives addresses in steps of 64 KB. Nothing here has to stand on more than that.)
    if l.align() > 1 << 16 { null_mut() } else { unsafe { VirtualAlloc(None, l.size().max(1), MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as _ } }
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = match place(l) {
            Place::Small(k) => self.with(|s| if self.begin(s) { unsafe { s.small(k) } } else { null_mut() }),
            Place::Pages(n) => self.with(|s| if self.begin(s) { unsafe { s.pages(n) }.map_or(null_mut(), |p| (s.base + p * PAGE) as _) } else { null_mut() }),
            Place::Large => null_mut(),
        };
        if p.is_null() { unsafe { large(l) } } else { p }
    }

    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { self.alloc(l) };
        // (What comes straight from Windows is all zeros.)
        if !p.is_null() && self.inside(p) {
            unsafe { p.write_bytes(0, l.size()) };
        }
        p
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if !self.inside(p) {
            let _ = unsafe { VirtualFree(p as _, 0, MEM_RELEASE) };
            return;
        }
        match place(l) {
            Place::Small(k) => self.with(|s| unsafe { s.drop_small(p as usize, k) }),
            Place::Pages(n) => self.with(|s| s.free((p as usize - s.base) / PAGE, n)),
            Place::Large => unreachable!(),
        }
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        let new = unsafe { Layout::from_size_align_unchecked(size, l.align()) };
        if self.inside(p) {
            let stays = match (place(l), place(new)) {
                (Place::Small(a), Place::Small(b)) => a == b,
                (Place::Pages(a), Place::Pages(b)) => self.with(|s| {
                    let at = (p as usize - s.base) / PAGE;
                    if b <= a {
                        s.free(at + b, a - b);
                        return true;
                    }
                    let next = at + a..at + b;
                    next.end <= PAGES && next.clone().all(|p| s.row[p / 64].taken >> (p % 64) & 1 == 0) && unsafe { s.hold(next.start, b - a) }
                }),
                _ => false,
            };
            if stays {
                return p;
            }
        }
        unsafe {
            let q = self.alloc(new);
            if !q.is_null() {
                std::ptr::copy_nonoverlapping(p, q, l.size().min(size));
                self.dealloc(p, l);
            }
            q
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Things of all sizes come, grow, shrink and go in any order, and each keeps what's written in it to itself.
    fn use_it(heap: &Heap, seed: u64, rounds: usize) {
        let mut n = seed;
        let mut next = move |most: usize| {
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (n >> 33) as usize % most
        };
        let mut all: Vec<(*mut u8, Layout, u8)> = vec![];
        let good = |(p, l, b): &(*mut u8, Layout, u8), size: usize| unsafe { (0..size.min(l.size())).step_by((size / 97).max(1)).all(|i| *p.add(i) == *b) && *p.add(size - 1) == *b };
        for i in 0..rounds {
            let size = 1 + match next(40) { 0 => next(3 << 20), 1..=4 => next(200_000), 5..=12 => next(9000), _ => next(700) };
            let align = 1 << match next(12) { 0 => next(13), _ => next(5) };
            let l = Layout::from_size_align(size, align).unwrap();
            if all.len() > 600 || !all.is_empty() && next(5) < 2 {
                let one = all.swap_remove(next(all.len()));
                assert!(good(&one, one.1.size()));
                unsafe { heap.dealloc(one.0, one.1) };
            } else if !all.is_empty() && next(4) == 0 {
                let k = next(all.len());
                let (p, l, b) = all[k];
                let q = unsafe { heap.realloc(p, l, size) };
                assert!(q as usize % l.align() == 0 && good(&(q, l, b), size.min(l.size())));
                unsafe { q.write_bytes(b, size) };
                all[k] = (q, Layout::from_size_align(size, l.align()).unwrap(), b);
            } else {
                let zero = next(3) == 0;
                let p = unsafe { if zero { heap.alloc_zeroed(l) } else { heap.alloc(l) } };
                assert!(!p.is_null() && p as usize % align == 0);
                assert!(!zero || good(&(p, l, 0), size));
                let b = 1 + next(250) as u8;
                unsafe { p.write_bytes(b, size) };
                all.push((p, l, b));
            }
            if i % 5000 == 0 {
                heap.tidy();
            }
        }
        for one in all {
            assert!(good(&one, one.1.size()));
            unsafe { heap.dealloc(one.0, one.1) };
        }
    }

    #[test]
    fn everything_keeps_to_itself() {
        static HEAP: Heap = Heap::new();
        std::thread::scope(|s| (0..4).for_each(|i| { s.spawn(move || use_it(&HEAP, 77 + i, 40_000)); }));
        HEAP.with(|s| assert!(s.row.iter().all(|r| r.taken == 0 && r.room == [0; SIZES.len()]), "all of it is free again"));
        HEAP.tidy();
        HEAP.with(|s| assert!(s.row.iter().all(|r| r.ready == 0), "and Windows has it back"));
    }

    /// What comes and goes with every frame stays on the same few pages, however much lies around.
    #[test]
    fn small_things_stay_together() {
        static HEAP: Heap = Heap::new();
        let l = |n| Layout::from_size_align(n, 8).unwrap();
        // A library that's read in: half of it was only needed for a moment.
        let old: Vec<_> = (0..40_000).map(|i| (unsafe { HEAP.alloc(l(20 + i % 90)) }, l(20 + i % 90))).collect();
        old.iter().step_by(2).for_each(|(p, l)| unsafe { HEAP.dealloc(*p, *l) });
        let mut pages = std::collections::HashSet::new();
        for frame in 0..50 {
            let now: Vec<_> = (0..300).map(|i| l(20 + (i * 7 + frame) % 90)).map(|l| (unsafe { HEAP.alloc(l) }, l)).collect();
            now.iter().for_each(|(p, _)| { pages.insert(*p as usize / PAGE); });
            now.iter().for_each(|(p, l)| unsafe { HEAP.dealloc(*p, *l) });
        }
        assert!(pages.len() < 25, "{} pages", pages.len());
        old.iter().skip(1).step_by(2).for_each(|(p, l)| unsafe { HEAP.dealloc(*p, *l) });
    }
}
