// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What changed when, for devices that keep each other up to date. Everything there is has a name ("like/…", "look/Look"), and
//! the last change of each is remembered: when it was, and on which device. Whoever was away gets what came since. Of two
//! changes to the same thing the later one counts, no matter which of them arrives first.
//! The Android and the iPhone app have the same.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

/// The things of before there was a ledger have times from here on: older than any real one. (Liked songs keep their order.)
pub const LONG_AGO: u64 = 1_000_000;
/// After this long, what's gone is forgotten. Nobody is away for that long.
const FORGET: u64 = 180 * 86_400_000;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
struct Stamp {
    /// When, in thousandths of a second since 1970.
    t: u64,
    /// On which device (its place in `who`).
    d: u8,
    /// The how manieth change that was for this ledger.
    s: u64,
    /// What it looked like here, to notice when it changes. 0: it's gone.
    h: u64,
    /// This device can't use it, but the others can: it's passed on the way it came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    v: Option<Value>,
}

/// One change, the way it's sent. Without a value the thing is gone.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Change {
    pub k: String,
    pub t: u64,
    pub d: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v: Option<Value>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Library,
    Look,
}

pub const GROUPS: [Group; 2] = [Group::Library, Group::Look];

impl Group {
    pub fn of(key: &str) -> Group {
        if key.starts_with("look/") { Group::Look } else { Group::Library }
    }
    pub fn name(self) -> &'static str {
        if self == Group::Look { "look" } else { "library" }
    }
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Ledger {
    /// Another one as soon as this ledger began anew: then everybody gets all of it again.
    pub epoch: String,
    pub seq: u64,
    clock: u64,
    /// The devices in it. The first one is this one.
    who: Vec<String>,
    all: BTreeMap<String, Stamp>,
}

impl Ledger {
    pub fn new(me: &str, epoch: String) -> Ledger {
        Ledger { epoch, who: vec![me.into()], ..Default::default() }
    }

    fn tick(&mut self, now: u64) -> u64 {
        // (Never earlier than what's known already, even if this clock is behind.)
        self.clock = now.max(self.clock + 1);
        self.clock
    }

    /// Settings are never gone, only different.
    fn stays(key: &str) -> bool {
        key.starts_with("look/") || key.starts_with("taste/")
    }

    /// Compares with how everything is now (names, and a number for what each looks like; not 0). `first`: it's all from
    /// before there was a ledger, and weighs this much against the other device's. Returns whether anything is different.
    pub fn notice(&mut self, now: &[(String, u64)], at: u64, first: Option<u64>) -> bool {
        let before = self.seq;
        let time = if first.is_none() && now.iter().any(|(k, h)| self.all.get(k).is_none_or(|s| s.h != *h)) { self.tick(at) } else { self.clock };
        for (n, (k, h)) in now.iter().enumerate() {
            match self.all.get_mut(k) {
                Some(s) if s.h == *h => {}
                // (It wasn't usable here, and now it is: nobody changed it.)
                Some(s) if s.v.is_some() => (s.h, s.v) = (*h, None),
                _ => {
                    self.seq += 1;
                    let t = match first {
                        Some(_) if k.starts_with("like/") => LONG_AGO + (now.len() - n) as u64,
                        Some(weight) => weight,
                        None => time,
                    };
                    self.all.insert(k.clone(), Stamp { t, d: 0, s: self.seq, h: *h, v: None });
                }
            }
        }
        let here: HashSet<&str> = now.iter().map(|n| n.0.as_str()).collect();
        let gone: Vec<String> = self.all.iter().filter(|(k, s)| s.h != 0 && s.v.is_none() && !Ledger::stays(k) && !here.contains(k.as_str())).map(|x| x.0.clone()).collect();
        if !gone.is_empty() {
            let time = self.tick(at);
            for k in gone {
                self.seq += 1;
                self.all.insert(k, Stamp { t: time, d: 0, s: self.seq, h: 0, v: None });
            }
        }
        self.seq != before
    }

    /// Everything of these is from this moment, the way it is here.
    pub fn touch(&mut self, keys: impl Fn(&str) -> bool, at: u64) {
        let time = self.tick(at);
        for (_, s) in self.all.iter_mut().filter(|(k, _)| keys(k)) {
            self.seq += 1;
            (s.t, s.d, s.s) = (time, 0, self.seq);
        }
    }

    /// The same for what has no time of its own yet: this device's look goes first when that's turned on here.
    pub fn weigh(&mut self, keys: impl Fn(&str) -> bool, weight: u64) {
        for (_, s) in self.all.iter_mut().filter(|(k, s)| s.t < LONG_AGO && s.t < weight && keys(k)) {
            self.seq += 1;
            (s.t, s.d, s.s) = (weight, 0, self.seq);
        }
    }

    pub fn is_news(&self, c: &Change) -> bool {
        self.all.get(&c.k).is_none_or(|s| (c.t, c.d.as_str()) > (s.t, self.who[s.d as usize].as_str()))
    }

    /// It was taken over, and this is what it looks like here now (0: it's gone; None: it can't be used here).
    pub fn take(&mut self, c: &Change, h: Option<u64>) {
        let d = self.who.iter().position(|w| *w == c.d).unwrap_or_else(|| {
            self.who.push(c.d.clone());
            self.who.len() - 1
        });
        self.clock = self.clock.max(c.t);
        self.seq += 1;
        let v = if h.is_none() { c.v.clone() } else { None };
        self.all.insert(c.k.clone(), Stamp { t: c.t, d: d.min(255) as u8, s: self.seq, h: h.unwrap_or(u64::from(c.v.is_some())), v });
    }

    /// What came after the change with this number, oldest first: its number, the change without its value, and the value if it's
    /// only passed on.
    pub fn since(&self, seq: u64, group: Group) -> Vec<(u64, Change, bool)> {
        let mut out: Vec<(u64, Change, bool)> = self.all.iter().filter(|(k, s)| s.s > seq && Group::of(k) == group)
            .map(|(k, s)| (s.s, Change { k: k.clone(), t: s.t, d: self.who[s.d as usize].clone(), v: s.v.clone() }, s.h == 0)).collect();
        out.sort_by_key(|c| c.0);
        out
    }

    /// What came from others while this device couldn't use it yet: an older Yield passed it on, and now it knows what it is.
    pub fn unused(&self, kind: &str) -> Vec<String> {
        self.all.iter().filter(|(_, s)| s.v.is_some()).filter_map(|(k, _)| k.strip_prefix(kind)).map(Into::into).collect()
    }

    pub fn time(&self, key: &str) -> u64 {
        self.all.get(key).map_or(0, |s| s.t)
    }

    pub fn forget(&mut self, now: u64) {
        self.all.retain(|_, s| s.h != 0 || s.t + FORGET > now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    /// A device that only has things with a word each.
    struct One {
        ledger: Ledger,
        has: BTreeMap<String, String>,
    }

    impl One {
        fn new(name: &str, has: &[(&str, &str)], weight: u64) -> One {
            let mut o = One { ledger: Ledger::new(name, name.into()), has: has.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() };
            o.look(0, Some(weight));
            o
        }
        fn look(&mut self, at: u64, first: Option<u64>) {
            let now: Vec<(String, u64)> = self.has.iter().map(|(k, v)| (k.clone(), v.bytes().fold(7, |h, b| h * 31 + b as u64))).collect();
            self.ledger.notice(&now, at, first);
        }
        fn set(&mut self, k: &str, v: &str, at: u64) {
            self.has.insert(k.into(), v.into());
            self.look(at, None);
        }
        fn drop(&mut self, k: &str, at: u64) {
            self.has.remove(k);
            self.look(at, None);
        }
        /// Gets what the other one has had since then. Returns up to where that went.
        fn get(&mut self, from: &One, since: u64) -> u64 {
            for g in GROUPS {
                for (_, mut c, gone) in from.ledger.since(since, g) {
                    c.v = if gone { None } else { c.v.or_else(|| from.has.get(&c.k).map(|v| json!(v))) };
                    if self.ledger.is_news(&c) {
                        match &c.v {
                            Some(v) => drop(self.has.insert(c.k.clone(), v.as_str().unwrap().into())),
                            None => drop(self.has.remove(&c.k)),
                        }
                        let h = self.has.get(&c.k).map_or(0, |v| v.bytes().fold(7, |h, b| h * 31 + b as u64));
                        self.ledger.take(&c, Some(h));
                    }
                }
            }
            from.ledger.seq
        }
    }

    #[test]
    fn the_first_time_only_adds() {
        let mut a = One::new("a", &[("like/1", "x"), ("like/2", "x"), ("look/Look", "glass")], 2);
        let mut b = One::new("b", &[("like/2", "x"), ("like/3", "x"), ("look/Look", "halftone")], 1);
        b.get(&a, 0);
        a.get(&b, 0);
        assert_eq!(a.has, b.has);
        assert_eq!((a.has.len(), a.has["look/Look"].as_str()), (4, "glass")); // (the one that asked has its look on both)
    }

    #[test]
    fn the_later_change_counts_whoever_was_away() {
        let (mut a, mut b) = (One::new("a", &[("look/Look", "x"), ("like/1", "x")], 2), One::new("b", &[], 1));
        b.get(&a, 0);
        let (from_a, from_b) = (a.ledger.seq, b.ledger.seq);
        // At 12:03 Halftone on one, at 19:04 Liquid Glass on the other, and only then do they meet.
        let noon = 1_798_632_180_000;
        a.set("look/Look", "halftone", noon);
        b.set("look/Look", "glass", noon + 7 * 3_600_000);
        // Unliked here, and something else liked there.
        a.drop("like/1", noon);
        b.set("like/9", "x", noon);
        let (x, y) = (b.ledger.seq, a.ledger.seq);
        b.get(&a, from_a);
        a.get(&b, from_b);
        assert_eq!(a.has, b.has);
        assert_eq!((a.has["look/Look"].as_str(), a.has.contains_key("like/1"), a.has.contains_key("like/9")), ("glass", false, true));
        // Once more: nothing is different, nothing is sent back and forth.
        let n = (a.ledger.seq, b.ledger.seq);
        a.get(&b, x);
        b.get(&a, y);
        a.look(noon + 9 * 3_600_000, None);
        assert_eq!(a.has, b.has);
        assert_eq!(n, (a.ledger.seq, b.ledger.seq));
    }

    #[test]
    fn a_third_device_hears_it_from_the_second() {
        let (mut a, mut b, mut c) = (One::new("a", &[("like/1", "x")], 2), One::new("b", &[], 1), One::new("c", &[("like/2", "x")], 1));
        b.get(&a, 0);
        c.get(&b, 0);
        b.get(&c, 0);
        a.get(&b, 0);
        assert!(a.has == b.has && b.has == c.has && a.has.len() == 2);
        let (sb, sc) = (b.ledger.seq, c.ledger.seq);
        c.drop("like/1", 5_000_000_000);
        b.get(&c, sc);
        a.get(&b, sb);
        assert!(a.has == b.has && b.has == c.has && a.has.len() == 1);
    }

    #[test]
    fn a_clock_thats_behind_still_wins_with_what_was_done_later() {
        let (mut a, mut b) = (One::new("a", &[("look/Look", "x")], 2), One::new("b", &[], 1));
        a.set("look/Look", "first", 9_000_000_000);
        b.get(&a, 0);
        b.set("look/Look", "second", 1_000); // (its clock stands still)
        a.get(&b, 0);
        assert_eq!(a.has["look/Look"], "second");
    }

    #[test]
    fn what_cant_be_used_is_passed_on_and_never_taken_for_gone() {
        let mut l = Ledger::new("phone", "p".into());
        let c = Change { k: "look/BarSize".into(), t: 9_000_000, d: "pc".into(), v: Some(json!(120)) };
        l.take(&c, None);
        l.take(&Change { k: "pick/x".into(), ..c.clone() }, None);
        assert!(!l.notice(&[], 99_000_000, None));
        assert_eq!(l.since(0, Group::Look)[0].1.v, Some(json!(120)));
        assert_eq!(l.since(0, Group::Library).len(), 1);
        let back: Ledger = serde_json::from_value(serde_json::to_value(&l).unwrap()).unwrap();
        assert!(!back.is_news(&c) && back.is_news(&Change { t: 9_000_001, ..c }));
    }
}
