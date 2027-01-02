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
/// Searches for songs of a list that's checked, where nobody waits for one of them: so many an hour go out at once, and from
/// then on one every so often. (A long playlist used to be searched for in a minute or two, and then YouTube refused.)
/// It's the searches YouTube counts: about 130 in 40 minutes were too many (measured on 1 January 2027), and then there are none
/// for anybody in that network, while pages and songs still come.
pub const SEARCHES: usize = 30;
const SEARCH_APART: Duration = Duration::from_secs(90);
/// Once a search was refused, lists aren't checked for this long.
const NO_SEARCH: Duration = Duration::from_secs(60 * 60);
/// How long nobody asks: longer every time it's still refused.
const RESTS: [u64; 6] = [45, 120, 300, 600, 900, 1200];
/// Somebody who clicks doesn't have to wait that long, but not every click is a question either.
const KNOCK: Duration = Duration::from_secs(12);
/// Searches are blocked for the whole connection, and asking again can make that last longer. So a click on a song lets one
/// through only after this long, and "Try again" after a minute.
pub const SEARCH_CLICK: Duration = Duration::from_secs(300);
pub const SEARCH_AGAIN: Duration = Duration::from_secs(60);
/// One song that's refused while others aren't: it's left alone for this long.
const ALONE: Duration = Duration::from_secs(600);

#[derive(Default)]
pub struct Manners {
    /// When songs were looked up, in the last hour.
    asked: VecDeque<Instant>,
    /// The same for the ones in advance.
    ahead: VecDeque<Instant>,
    /// When songs were searched for, in the last hour, and when that was last refused.
    searched: VecDeque<Instant>,
    no_search: Option<Instant>,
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

    /// A song was searched for, and whether that was refused.
    pub fn searched(&mut self, refused: bool, now: Instant) {
        self.searched.push_back(now);
        self.no_search = refused.then_some(now).or(self.no_search);
    }

    /// How long the next song of a list waits until it's searched for. None: YouTube refuses, so it's for another time.
    pub fn search_pace(&mut self, now: Instant) -> Option<Duration> {
        if self.until.is_some_and(|u| now < u) || self.no_search.is_some_and(|n| now.duration_since(n) < NO_SEARCH) {
            return None;
        }
        if lately(&mut self.searched, now, HOUR) < SEARCHES {
            return Some(Duration::ZERO);
        }
        let left = self.searched.back().map_or(Duration::ZERO, |l| SEARCH_APART.saturating_sub(now.duration_since(*l)));
        if left.is_zero() {
            self.searched.push_back(now); // (somebody else who waited as long doesn't go at the same moment)
        }
        Some(left)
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

/// Whether searches are answered. Once one is refused none goes out for a while, longer every time: each of them would only make
/// it last. Somebody who clicks gets one all the same, now and then.
#[derive(Default)]
pub struct Searches {
    until: Option<Instant>,
    times: usize,
    last: Option<Instant>,
}

impl Searches {
    const RESTS: [u64; 5] = [60, 180, 600, 1200, 1800];

    pub fn is_open(&self, now: Instant) -> bool {
        self.until.is_none_or(|u| now >= u)
    }

    /// Whether a search may go out now, which counts as one.
    pub fn may(&mut self, now: Instant) -> bool {
        let ok = self.is_open(now);
        if ok {
            self.last = Some(now);
        }
        ok
    }

    pub fn said(&mut self, refused: bool, now: Instant) {
        if !refused {
            *self = Searches { last: self.last, ..Default::default() };
        } else if self.is_open(now) {
            // (Several that were on their way together are one answer.)
            self.until = Some(now + Duration::from_secs(Self::RESTS[self.times.min(Self::RESTS.len() - 1)]));
            self.times += 1;
        }
    }

    /// Somebody wants one now: it may go out if the last one is `apart` ago.
    pub fn knock(&mut self, apart: Duration, now: Instant) {
        if self.last.is_none_or(|l| now.duration_since(l) >= apart) {
            self.until = None;
        }
    }

    /// How long none goes out yet.
    pub fn rests(&self, now: Instant) -> Option<Duration> {
        self.until.filter(|u| *u > now).map(|u| u - now)
    }
}

/// What was asked of YouTube in the last hour, by kind. Only for the log and for "Check for problems", on this device: when it
/// refuses, that says what it was too much of.
#[derive(Default)]
pub struct Count(VecDeque<(Instant, &'static str)>);

impl Count {
    pub fn add(&mut self, endpoint: &str, now: Instant) {
        const KINDS: [&str; 5] = ["search", "browse", "next", "player", "visitor_id"];
        self.0.push_back((now, KINDS.into_iter().find(|k| *k == endpoint).unwrap_or("other")));
        // (More than this nobody asks in an hour, and if somebody did, it's enough to see that.)
        if self.0.len() > 2000 {
            self.0.pop_front();
        }
    }

    /// How many of one kind.
    pub fn of(&mut self, kind: &str, now: Instant) -> usize {
        self.many(now);
        self.0.iter().filter(|a| a.1 == kind).count()
    }

    pub fn many(&mut self, now: Instant) -> usize {
        while self.0.front().is_some_and(|a| now.duration_since(a.0) > HOUR) {
            self.0.pop_front();
        }
        self.0.len()
    }

    /// How many, and "64: 30 search, 20 next, 14 player".
    pub fn say(&mut self, now: Instant) -> (usize, String) {
        self.many(now);
        let mut kinds: Vec<(usize, &str)> = Vec::new();
        for (_, k) in &self.0 {
            match kinds.iter_mut().find(|x| x.1 == *k) {
                Some(x) => x.0 += 1,
                None => kinds.push((1, k)),
            }
        }
        kinds.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        let words: Vec<String> = kinds.iter().map(|(n, k)| format!("{n} {k}")).collect();
        (self.0.len(), format!("{}: {}", self.0.len(), words.join(", ")))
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

    /// A playlist with 400 songs, the most that's checked by itself after an import.
    #[test]
    fn a_long_list_is_checked_slowly() {
        let (mut m, t) = (Manners::default(), Instant::now());
        let mut at = Vec::new();
        for n in 0..3 * 3600 {
            let now = t + s(n);
            while at.len() < 400 && m.search_pace(now) == Some(Duration::ZERO) {
                m.searched(false, now);
                at.push(n);
            }
        }
        assert_eq!(at.iter().filter(|n| **n == 0).count(), SEARCHES, "the first ones right away");
        let first = at.iter().filter(|n| **n < 3600).count();
        assert!(first <= SEARCHES + 40, "{first} in an hour");
        assert!(at.len() > 100, "it goes on");
        // Two that waited for the same moment don't both go.
        let later = t + s(3 * 3600 + 91);
        assert!(m.search_pace(later) == Some(Duration::ZERO) && m.search_pace(later) == Some(SEARCH_APART));
        // Refused: that's it for now, whatever there is still to check.
        m.searched(true, later);
        assert_eq!(m.search_pace(later + s(1)), None);
        assert!(m.search_pace(later + NO_SEARCH + s(1)).is_some());
    }

    #[test]
    fn refused_searches_rest() {
        let (mut q, t) = (Searches::default(), Instant::now());
        assert!(q.may(t) && q.may(t));
        q.said(true, t + s(1));
        q.said(true, t + s(1)); // (both were on their way)
        assert!(!q.may(t + s(60)) && q.may(t + s(62)));
        q.said(true, t + s(62));
        assert!(!q.may(t + s(200)), "longer every time");
        assert_eq!(q.rests(t + s(200)), Some(s(42)));
        q.said(true, t + s(243));
        // Somebody clicks on one song after the other for six minutes: only one search goes out.
        let out = (244..=600).step_by(4).filter(|n| {
            q.knock(SEARCH_CLICK, t + s(*n));
            q.may(t + s(*n)) && { q.said(true, t + s(*n)); true }
        });
        assert_eq!(out.collect::<Vec<_>>(), [364]);
        // "Try again" is a wish of its own.
        q.knock(SEARCH_AGAIN, t + s(400));
        assert!(!q.may(t + s(400)));
        q.knock(SEARCH_AGAIN, t + s(430));
        assert!(q.may(t + s(430)));
        q.said(false, t + s(431));
        assert!(q.may(t + s(432)) && q.times == 0 && q.rests(t + s(432)).is_none());
    }

    #[test]
    fn what_was_asked_is_counted() {
        let (mut c, t) = (Count::default(), Instant::now());
        for (k, n, at) in [("search", 3, 0), ("next", 5, 1000), ("get_transcript", 1, 2000)] {
            (0..n).for_each(|_| c.add(k, t + s(at)));
        }
        assert_eq!(c.say(t + s(3000)), (9, "9: 5 next, 3 search, 1 other".into()));
        assert_eq!(c.many(t + s(3700)), 6, "what's older than an hour doesn't count");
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
