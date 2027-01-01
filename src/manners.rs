// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! How much is asked of YouTube, and when not at all.
//!
//! Whoever asks a lot is asked to sign in, and from then on every song is refused, whoever asks for it: that's about the
//! connection. Asking on only makes it last longer. So what isn't needed isn't asked for (the song under the pointer, say,
//! only when it's looked at for a moment, and only so many of them), and once songs are refused nobody asks for a while. One
//! question then says whether it's over.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);
/// How many songs are looked up in advance, for somebody who may click on them.
const AHEAD: (usize, usize) = (6, 50);
/// From so many lookups an hour on, downloads take their time: one every so often.
const MANY: usize = 200;
const APART: Duration = Duration::from_secs(15);
/// How long nobody asks: longer every time it's still refused.
const RESTS: [u64; 6] = [45, 120, 300, 600, 900, 1200];
/// Somebody who clicks doesn't have to wait that long, but not every click is a question either.
const KNOCK: Duration = Duration::from_secs(12);
/// One song that's refused while others aren't: it's left alone for this long.
const ALONE: Duration = Duration::from_secs(600);

#[derive(Default)]
pub struct Manners {
    /// When songs were looked up, in the last hour.
    asked: VecDeque<Instant>,
    /// The same for the ones in advance.
    ahead: VecDeque<Instant>,
    /// What was refused since something last worked, how often, and when.
    refused: HashMap<String, (u32, Instant)>,
    /// Nobody asks before then, and how often that was said in a row.
    until: Option<Instant>,
    times: usize,
    last: Option<Instant>,
    /// The one question after a rest is on its way.
    trying: bool,
}

fn lately(all: &mut VecDeque<Instant>, now: Instant, within: Duration) -> usize {
    while all.front().is_some_and(|t| now.duration_since(*t) > HOUR) {
        all.pop_front();
    }
    all.iter().rev().take_while(|t| now.duration_since(**t) <= within).count()
}

impl Manners {
    /// Whether a song may be looked up now. If not: how long it's better to wait.
    pub fn may_ask(&mut self, id: &str, now: Instant) -> Result<(), Duration> {
        if let Some(u) = self.until {
            if now < u {
                return Err(u - now);
            }
            if self.trying && self.last.is_some_and(|l| now.duration_since(l) < MINUTE) {
                return Err(Duration::from_secs(5)); // (somebody is finding out)
            }
            self.trying = true;
        } else if let Some((_, at)) = self.refused.get(id).filter(|r| r.0 >= 2) {
            let since = now.duration_since(*at);
            if since < ALONE {
                return Err(ALONE - since);
            }
        }
        self.last = Some(now);
        self.asked.push_back(now);
        Ok(())
    }

    /// Every way to this song was refused. One song can be odd; two of them, or one after a rest, and it's the connection.
    pub fn said_no(&mut self, id: &str, now: Instant) {
        let n = self.refused.entry(id.into()).or_insert((0, now));
        *n = (n.0 + 1, now);
        let all = self.refused.values().filter(|r| now.duration_since(r.1) < HOUR).count();
        if all >= 2 || self.until.is_some() {
            // (Two that were asked at the same time are one answer.)
            if self.until.is_none_or(|u| now >= u) {
                let secs = RESTS[self.times.min(RESTS.len() - 1)];
                self.until = Some(now + Duration::from_secs(secs));
                self.times += 1;
            }
        }
        self.trying = false;
    }

    /// Songs come in: all is well.
    pub fn said_yes(&mut self) {
        self.refused.clear();
        (self.until, self.times, self.trying) = (None, 0, false);
    }

    /// It ended in something that says nothing about being refused.
    pub fn said_nothing(&mut self) {
        self.trying = false;
    }

    /// Somebody clicked on a song: one question may go out before the rest is over.
    pub fn knock(&mut self, id: Option<&str>, now: Instant) {
        if self.last.is_none_or(|l| now.duration_since(l) >= KNOCK) {
            if let Some(u) = &mut self.until {
                *u = (*u).min(now);
            }
            if let Some(r) = id.and_then(|i| self.refused.get_mut(i)) {
                r.0 = r.0.min(1);
            }
        }
    }

    /// How long nobody asks yet. None: songs come in, as far as anybody knows.
    pub fn rests(&self, now: Instant) -> Option<Duration> {
        self.until.map(|u| u.saturating_duration_since(now))
    }

    /// Whether another song may be looked up in advance, which counts as one.
    pub fn ahead(&mut self, now: Instant) -> bool {
        let ok = self.until.is_none() && lately(&mut self.ahead, now, HOUR) < AHEAD.1 && lately(&mut self.ahead, now, MINUTE) < AHEAD.0 && lately(&mut self.asked, now, HOUR) < MANY;
        if ok {
            self.ahead.push_back(now);
        }
        ok
    }

    /// How long a download waits before it asks. (Whoever listens never waits.)
    pub fn pace(&mut self, now: Instant) -> Duration {
        if let Some(left) = self.rests(now) {
            return left.max(Duration::from_secs(1));
        }
        if lately(&mut self.asked, now, HOUR) < MANY {
            return Duration::ZERO;
        }
        self.asked.back().map_or(Duration::ZERO, |l| APART.saturating_sub(now.duration_since(*l)))
    }
}

/// The song the pointer rests on, and since when: it's only looked up when it stays there.
#[derive(Default)]
pub struct Looked {
    at: Option<(String, Instant, Instant)>,
}

impl Looked {
    /// Said in every frame. True once, when it was looked at for long enough.
    pub fn stays(&mut self, key: &str, now: Instant) -> bool {
        const LONG: Duration = Duration::from_millis(350);
        match &mut self.at {
            Some((k, since, seen)) if k == key && now.duration_since(*seen) < Duration::from_secs(2) => {
                let before = seen.duration_since(*since) >= LONG;
                *seen = now;
                !before && now.duration_since(*since) >= LONG
            }
            at => {
                *at = Some((key.into(), now, now));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn one_odd_song_stops_nothing() {
        let (mut m, t) = (Manners::default(), Instant::now());
        assert!(m.may_ask("a", t).is_ok());
        m.said_no("a", t);
        assert!(m.rests(t).is_none() && m.may_ask("b", t).is_ok(), "the next one is tried");
        m.said_yes();
        // The same one twice: it's left alone, and only that one.
        m.said_no("a", t);
        m.said_no("a", t + s(1));
        assert!(m.may_ask("a", t + s(2)).is_err() && m.may_ask("b", t + s(2)).is_ok());
        m.knock(Some("a"), t + s(30));
        assert!(m.may_ask("a", t + s(30)).is_ok(), "somebody wants it");
        m.said_no("a", t + s(30));
        assert!(m.may_ask("a", t + s(700)).is_ok());
    }

    #[test]
    fn refused_twice_everybody_rests() {
        let (mut m, t) = (Manners::default(), Instant::now());
        for id in ["a", "b"] {
            assert!(m.may_ask(id, t).is_ok());
        }
        // Both were asked at the same time: it's one rest.
        m.said_no("a", t + s(1));
        m.said_no("b", t + s(1));
        m.said_no("c", t + s(2));
        assert_eq!(m.rests(t + s(1)), Some(s(45)));
        assert!(m.may_ask("d", t + s(20)).is_err() && !m.ahead(t + s(20)) && m.pace(t + s(20)) == s(26));
        // Then one question goes out, and the others wait for its answer.
        assert!(m.may_ask("d", t + s(47)).is_ok() && m.may_ask("e", t + s(47)).is_err());
        m.said_no("d", t + s(48));
        assert_eq!(m.rests(t + s(48)), Some(s(120)), "longer every time");
        // Somebody clicks: that's a question, but the next click isn't another one.
        m.knock(None, t + s(61));
        assert!(m.may_ask("f", t + s(61)).is_ok());
        m.said_no("f", t + s(62));
        m.knock(None, t + s(63));
        assert!(m.may_ask("g", t + s(63)).is_err());
        let mut at = t + s(63);
        for _ in 0..9 {
            at += m.rests(at).unwrap();
            assert!(m.may_ask("h", at).is_ok());
            m.said_no("h", at);
        }
        assert_eq!(m.rests(at), Some(s(1200)), "but not forever");
        m.said_yes();
        assert!(m.rests(at).is_none() && m.may_ask("a", at).is_ok() && m.may_ask("h", at).is_ok());
    }

    /// What one of the affected people's logs had: 45 minutes of clicking through songs that are all refused.
    #[test]
    fn far_fewer_questions_than_before() {
        let (mut m, t) = (Manners::default(), Instant::now());
        let mut asked = 0;
        for n in 0..(45 * 60 / 5) {
            let (id, now) = (format!("song {n}"), t + s(n * 5));
            m.knock(Some(&id), now);
            if m.may_ask(&id, now).is_ok() {
                asked += 1;
                m.said_no(&id, now);
            }
        }
        assert!(asked <= 45 * 60 / 12 + 2, "{asked}");
        // Nobody clicks: only what Yield tries by itself.
        let (mut m, mut asked) = (Manners::default(), 0);
        for n in 0..45 * 60 {
            if m.may_ask("the same", t + s(n)).is_ok() {
                asked += 1;
                m.said_no("the same", t + s(n));
                m.said_no("the next", t + s(n));
            }
        }
        assert!(asked <= 7, "{asked}");
    }

    #[test]
    fn not_everything_is_looked_up_in_advance() {
        let (mut m, t) = (Manners::default(), Instant::now());
        assert_eq!((0..30).filter(|_| m.ahead(t)).count(), AHEAD.0);
        assert!(m.ahead(t + s(61)));
        let all = (0..3600).filter(|n| m.ahead(t + s(3700 + n))).count();
        assert_eq!(all, AHEAD.1);
        // Whoever downloads a lot does it slowly after a while.
        let mut m = Manners::default();
        for n in 0..MANY as u64 {
            assert_eq!(m.pace(t + s(n)), Duration::ZERO);
            m.may_ask("x", t + s(n)).unwrap();
        }
        assert_eq!(m.pace(t + s(MANY as u64)), APART - s(1));
    }

    #[test]
    fn a_glance_is_not_a_look() {
        let (mut l, t) = (Looked::default(), Instant::now());
        let ms = Duration::from_millis;
        assert!((0..10).all(|n| !l.stays(&format!("{n}"), t + ms(n * 16))), "the pointer goes over a list");
        assert!(!l.stays("a", t + ms(1000)) && !l.stays("a", t + ms(1200)));
        assert!(l.stays("a", t + ms(1400)) && !l.stays("a", t + ms(1500)), "once");
        assert!(!l.stays("b", t + ms(1600)));
    }
}
