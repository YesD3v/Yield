// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! When it's time to clean up: once things have calmed down, and as often as it brings something. What the cleaning is,
//! each system says for itself (memory.rs).

use crate::memory;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const MB: usize = 1 << 20;
/// Less than this isn't worth looking after.
const LITTLE: usize = 5 * MB;
/// How soon the broom comes back at most, and at least.
const SOON: Duration = Duration::from_secs(12);
const LATE: Duration = Duration::from_secs(600);

pub struct Care {
    next: Instant,
    was: usize,
    /// When the broom last went through or something else began, and how much there was then.
    at: Instant,
    before: usize,
    /// What the broom left. (None: not looked yet since.)
    after: Option<usize>,
    /// When it comes back by itself.
    pause: Duration,
    /// What goes on: which page, whether music plays...
    doing: u64,
}

impl Default for Care {
    fn default() -> Self {
        Care { next: Instant::now() + Duration::from_secs(2), was: 0, at: Instant::now(), before: 0, after: Some(0), pause: SOON, doing: 0 }
    }
}

/// A broom goes through.
static SWEEPING: AtomicBool = AtomicBool::new(false);

impl Care {
    /// To be asked a few times a second, with everything that says what goes on. True when the broom is about to start,
    /// which is a good moment to let go of what's only kept in case it's needed again.
    pub fn look(&mut self, playing: bool, doing: impl Hash) -> bool {
        if Instant::now() < self.next {
            return false;
        }
        self.next = Instant::now() + Duration::from_secs(2);
        let mut h = DefaultHasher::new();
        (playing, doing).hash(&mut h);
        self.goes_on(h.finish());
        if SWEEPING.load(Ordering::SeqCst) || !self.wants(memory::private(), self.at.elapsed()) || playing && memory::short() {
            return false;
        }
        SWEEPING.store(true, Ordering::SeqCst);
        (self.at, self.before, self.after) = (Instant::now(), self.was, None);
        let begun = std::thread::Builder::new().name("broom".into()).stack_size(128 << 10).spawn(|| {
            // (After the window's thread has let go of its things.)
            std::thread::sleep(Duration::from_millis(300));
            memory::broom();
            SWEEPING.store(false, Ordering::SeqCst);
        });
        if begun.is_err() {
            SWEEPING.store(false, Ordering::SeqCst);
        }
        begun.is_ok()
    }

    /// Everything is different now (the window went out of sight, say): the next look decides anew.
    pub fn again(&mut self) {
        (self.was, self.after, self.pause) = (0, Some(0), SOON);
    }

    /// Something else than the last time (the music stopped, another page): other things are needed now.
    fn goes_on(&mut self, doing: u64) {
        if self.doing != doing {
            (self.doing, self.at, self.pause) = (doing, Instant::now(), SOON);
        }
    }

    /// Whether so much in use is worth the broom, this long after the last time.
    fn wants(&mut self, now: usize, since: Duration) -> bool {
        let calm = now < self.was + MB;
        self.was = now;
        let Some(after) = self.after else {
            // What's needed is back by now. The less the broom brought, the longer it stays away.
            let brought = self.before.saturating_sub(now);
            self.pause = if brought > self.before / 8 { SOON } else { (self.pause * 2).min(LATE) };
            self.after = Some(now);
            return false;
        };
        calm && (now > after + (after / 5).max(3 * MB) || now > LITTLE && since > self.pause)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The broom goes through, and this is left.
    fn sweep(c: &mut Care, left: usize) {
        (c.before, c.after) = (c.was, None);
        assert!(!c.wants(left, Duration::ZERO), "what's needed came back: that's looked at first");
    }

    #[test]
    fn once_things_are_calm() {
        let mut c = Care::default();
        let now = Duration::from_secs(4);
        assert!(!c.wants(30 * MB, now), "just started: it's still growing");
        assert!(!c.wants(38 * MB, now));
        assert!(c.wants(38 * MB, now), "calm");
        sweep(&mut c, 14 * MB);
        assert!(!c.wants(15 * MB, now) && !c.wants(16 * MB, now) && !c.wants(16 * MB, now), "not worth it yet");
        assert!(!c.wants(25 * MB, now), "a page opens");
        assert!(c.wants(25 * MB, now));
        c.again();
        assert!(!c.wants(9 * MB, now) && c.wants(9 * MB, now), "out of sight: once in any case");
    }

    #[test]
    fn as_often_as_it_brings_something() {
        let mut c = Care { after: Some(20 * MB), was: 24 * MB, ..Default::default() };
        let (soon, minute, hour) = (Duration::from_secs(5), Duration::from_secs(60), Duration::from_secs(3600));
        // Taken in the middle of something, 20 MB isn't the measure for good.
        assert!(!c.wants(24 * MB, soon) && c.wants(24 * MB, minute));
        sweep(&mut c, 15 * MB);
        assert_eq!(c.pause, SOON, "it brought a lot");
        for _ in 0..9 {
            assert!(c.wants(15 * MB, hour));
            sweep(&mut c, 15 * MB);
        }
        assert_eq!(c.pause, LATE, "nothing left to bring: it stays away");
        assert!(!c.wants(16 * MB, minute));
        // The music stops: much less is needed from then on.
        c.goes_on(7);
        assert!(!c.wants(16 * MB, soon) && c.wants(16 * MB, minute));
        sweep(&mut c, 3 * MB);
        assert!(!c.wants(4 * MB, hour), "so little is left alone");
    }
}
