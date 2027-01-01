// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! When it's time to clean up: once things have calmed down, and as often as it brings something. What the cleaning is,
//! each system says for itself (memory.rs).

use crate::memory;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const MB: usize = 1 << 20;
/// Less than this isn't worth looking after.
const LITTLE: usize = 2 * MB;
/// While nothing plays, it's this little: 0.2 MB is all that's needed then, but whatever stirs Yield (another program with a
/// sound, the network) leaves about 1 MB behind, and that would lie there until somebody comes back.
const CRUMBS: usize = MB / 2;
/// How soon it comes after something else began; and how soon it comes back at most, and at least.
const FIRST: Duration = Duration::from_secs(5);
const SOON: Duration = Duration::from_secs(3);
const LATE: Duration = Duration::from_secs(600);
/// For so little it goes at most this often, but for the first few times.
const SELDOM: Duration = Duration::from_secs(60);

pub struct Care {
    next: Instant,
    was: usize,
    /// When the broom last went through or something else began, and how much there was then.
    at: Instant,
    before: usize,
    /// What the broom left. (None: not looked yet since.)
    after: Option<usize>,
    /// When it comes back by itself, and how often it went through since something else began.
    pause: Duration,
    times: u32,
    /// What goes on: which page, whether music plays...
    doing: u64,
}

impl Default for Care {
    fn default() -> Self {
        Care { next: Instant::now() + Duration::from_secs(2), was: 0, at: Instant::now(), before: 0, after: Some(0), pause: FIRST, times: 0, doing: 0 }
    }
}

/// A broom goes through.
static SWEEPING: AtomicBool = AtomicBool::new(false);

/// Does something after a while, on a thread that's only there for cleaning up. It stays: whenever a thread comes or goes,
/// each of the ninety libraries in here wakes up to see whether that's of interest, and what they look at is back in memory.
pub fn later(after: Duration, what: fn()) {
    static THREAD: LazyLock<Mutex<Option<Sender<(Duration, fn())>>>> = LazyLock::new(|| {
        let (send, get) = channel::<(Duration, fn())>();
        let run = move || get.into_iter().for_each(|(after, what)| {
            std::thread::sleep(after);
            what();
        });
        let begun = std::thread::Builder::new().name("broom".into()).stack_size(1 << 20).spawn(run);
        Mutex::new(begun.is_ok().then_some(send))
    });
    if let Some(s) = &*THREAD.lock().unwrap() {
        let _ = s.send((after, what));
    }
}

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
        if SWEEPING.load(Ordering::SeqCst) || !self.wants(memory::private(), self.at.elapsed(), playing) || playing && memory::short() {
            return false;
        }
        SWEEPING.store(true, Ordering::SeqCst);
        (self.at, self.before, self.after, self.times) = (Instant::now(), self.was, None, self.times + 1);
        // (After the window's thread has let go of its things.)
        later(Duration::from_millis(300), || {
            memory::broom();
            SWEEPING.store(false, Ordering::SeqCst);
        });
        true
    }

    /// Everything is different now (the window went out of sight, say): the next look decides anew.
    pub fn again(&mut self) {
        (self.was, self.after, self.pause, self.times) = (0, Some(0), FIRST, 0);
    }

    /// Something else than the last time (the music stopped, another page): other things are needed now, and what was only
    /// for getting there can go as soon as it's calm.
    fn goes_on(&mut self, doing: u64) {
        if self.doing != doing {
            (self.doing, self.at, self.after, self.pause, self.times) = (doing, Instant::now(), Some(0), FIRST, 0);
        }
    }

    /// Whether so much in use is worth the broom, this long after the last time.
    fn wants(&mut self, now: usize, since: Duration, playing: bool) -> bool {
        let calm = now < self.was + MB;
        self.was = now;
        let Some(after) = self.after else {
            // What's needed is back by now. The less the broom brought, the longer it stays away. (The first times something
            // was still on its way, perhaps: a page's covers, a video that's let go of.)
            let brought = self.before.saturating_sub(now);
            self.pause = if self.times < 3 { FIRST } else if brought > self.before / 8 { SOON } else { (self.pause.max(SOON) * 2).min(LATE) };
            self.after = Some(now);
            return false;
        };
        let crumbs = !playing && now > CRUMBS && since > if self.times < 6 { FIRST } else { self.pause.max(SELDOM) };
        calm && (now > after + (after / 8).max(MB) || now > LITTLE && since > self.pause || crumbs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The broom goes through, and this is left.
    fn sweep(c: &mut Care, left: usize) {
        (c.before, c.after, c.times) = (c.was, None, c.times + 1);
        assert!(!c.wants(left, Duration::ZERO, true), "what's needed came back: that's looked at first");
    }

    #[test]
    fn once_things_are_calm() {
        let mut c = Care::default();
        let now = Duration::from_secs(4);
        assert!(!c.wants(30 * MB, now, true), "just started: it's still growing");
        assert!(!c.wants(38 * MB, now, true));
        assert!(c.wants(38 * MB, now, true), "calm");
        sweep(&mut c, 14 * MB);
        assert!(!c.wants(15 * MB, now, true) && !c.wants(15 * MB, now, true), "not worth it yet");
        assert!(!c.wants(25 * MB, now, true), "a page opens");
        assert!(c.wants(25 * MB, now, true));
        c.again();
        assert!(!c.wants(9 * MB, now, true) && c.wants(9 * MB, now, true), "out of sight: once in any case");
    }

    #[test]
    fn as_often_as_it_brings_something() {
        let mut c = Care { after: Some(20 * MB), was: 22 * MB, ..Default::default() };
        let (soon, minute, hour) = (Duration::from_secs(5), Duration::from_secs(60), Duration::from_secs(3600));
        // Taken in the middle of something, 20 MB isn't the measure for good.
        assert!(!c.wants(22 * MB, soon, true) && c.wants(22 * MB, minute, true));
        sweep(&mut c, 15 * MB);
        assert_eq!(c.pause, FIRST, "something may still be on its way");
        for _ in 0..2 {
            assert!(!c.wants(22 * MB, soon, true) && c.wants(22 * MB, soon, true));
            sweep(&mut c, 15 * MB);
        }
        assert_eq!(c.pause, SOON, "it brought a lot");
        for _ in 0..9 {
            assert!(c.wants(15 * MB, hour, true));
            sweep(&mut c, 15 * MB);
        }
        assert_eq!(c.pause, LATE, "nothing left to bring: it stays away");
        assert!(!c.wants(16 * MB, minute, true));
        // The music stops: much less is needed from then on.
        c.goes_on(7);
        assert!(c.wants(16 * MB, soon, true));
        sweep(&mut c, MB);
        assert!(!c.wants(2 * MB, hour, true), "so little is left alone");
    }

    #[test]
    fn crumbs_are_swept_up_while_nothing_plays() {
        let (long, short, k) = (Duration::from_secs(70), Duration::from_secs(20), MB / 10);
        let mut c = Care { after: Some(2 * k), was: 2 * k, times: 9, pause: SOON, ..Default::default() };
        assert!(!c.wants(3 * k, long, false), "that's what's needed");
        // Something stirred: once it's calm again.
        assert!(!c.wants(16 * k, long, false) && c.wants(16 * k, long, false));
        sweep(&mut c, 2 * k);
        assert!(!c.wants(8 * k, short, false) && c.wants(8 * k, long, false), "once a minute at most");
        // While music plays so little is left alone: it would only come back.
        let still = |playing| Care { after: Some(2 * k), was: 11 * k, times: 9, pause: SOON, ..Default::default() }.wants(11 * k, long, playing);
        assert!(still(false) && !still(true));
        // What comes back every time is needed: it's asked for less and less often.
        for _ in 0..9 {
            sweep(&mut c, 8 * k);
            c.was = 8 * k;
        }
        assert!(!c.wants(8 * k, long, false) && c.wants(8 * k, LATE + long, false));
        // Another page, or the window went away: the first few times it comes sooner.
        c.goes_on(7);
        assert!(c.wants(8 * k, short, false));
    }
}
