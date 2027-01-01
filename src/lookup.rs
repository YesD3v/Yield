// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What's tried to get at a song's files, and in which order, when YouTube refuses.
//!
//! Files are asked for as YouTube's app for the Vision Pro, which needs a visitor. About half of the visitors are refused:
//! another one is taken then. Some networks (a VPN's, say) get no visitor that works, or none at all. YouTube's Producer app
//! gets the very same files without one, only no Opus. If it's refused too, it's tried again a moment later, over IPv4:
//! an address only works for whoever asked for it, and with IPv6 and IPv4 side by side that can look like two.
//!
//! When YouTube asks for a sign-in it's about the connection, not about who asks. No other visitor is tried then: only the
//! other app, and once over IPv4. (How long nobody asks after that is up to `manners`.)

use crate::net::{Error, Result, other};
use crate::yt::Stream;
use serde_json::{Value, json};

/// One of YouTube's own apps.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Client {
    Vision,
    Producer,
}

impl Client {
    pub fn agent(self) -> &'static str {
        match self {
            Client::Vision => "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
            Client::Producer => "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
        }
    }

    /// What it asks about a video.
    pub fn question(self, id: &str, visitor: Option<&str>) -> Value {
        let mut client = match self {
            Client::Vision => json!({"clientName": "VISIONOS", "clientVersion": "1.02", "deviceMake": "Apple", "deviceModel": "RealityDevice17,1",
                "osName": "visionOS", "osVersion": "26.5.23O471", "hl": "en", "gl": "US", "utcOffsetMinutes": 0}),
            Client::Producer => json!({"clientName": "IOS_PRODUCER", "clientVersion": "0.147.945", "deviceMake": "Apple", "deviceModel": "iPhone16,2",
                "osName": "iPhone", "osVersion": "18.3.2.22D82", "hl": "en", "gl": "US"}),
        };
        if let Some(v) = visitor {
            client["visitorData"] = v.into();
        }
        json!({"videoId": id, "contentCheckOk": true, "racyCheckOk": true, "context": {"client": client}})
    }
}

/// One try: as whom, and how long it waits first (in ms). After a wait it goes over IPv4.
pub type Way = (Client, u64);

const V: Way = (Client::Vision, 0);
const P: Way = (Client::Producer, 0);

pub const USUAL: &[Way] = &[V, V, P, V, V, (Client::Producer, 1500), V, (Client::Producer, 4000), V];
/// For Opus, which only the first one has.
pub const OPUS: &[Way] = &[V, V, V, V, P, (Client::Vision, 1500), P, (Client::Vision, 4000), P];
/// The first one was refused not long ago.
pub const SECOND: &[Way] = &[P, V, V, (Client::Producer, 1500), V, (Client::Producer, 4000), V];
pub const SECOND_OPUS: &[Way] = &[V, P, V, (Client::Producer, 1500), V, (Client::Producer, 4000), V];
/// All of it was refused a moment ago: asking a lot more only makes it worse.
pub const SHORT: &[Way] = &[P, V];

/// What the log says when YouTube wants to know who's asking.
pub const SIGN_IN: &str = "asks for a sign-in";

/// Whoever does the asking. (In the tests nobody asks YouTube.)
pub trait Asks {
    fn visitor(&self) -> Result<String>;
    /// This one was refused.
    fn drop_visitor(&self, visitor: &str);
    fn ask(&self, who: Client, id: &str, visitor: Option<&str>) -> Result<Value>;
    /// What the end of a file is answered with. Refused ones do give the start.
    fn end_of(&self, s: &Stream) -> Result<u16>;
    fn wait(&self, ms: u64);
    /// Only IPv4 from now on, or whatever there is again.
    fn only_four(&self, on: bool);
}

pub struct Found {
    pub answer: Value,
    pub audio: Vec<Stream>,
    pub who: Client,
}

/// A video's files, at addresses that were just tried. What was refused on the way is in `refused`, for the log: only which
/// step it was and how it was answered.
pub fn run(line: &impl Asks, id: &str, ways: &[Way], pick: impl Fn(&[Stream]) -> Option<Stream>, refused: &mut Vec<String>) -> Result<Found> {
    let (mut four, mut no_visitors, mut only_empty) = (false, false, true);
    // Somebody says there's something with the video itself.
    let mut odd: Option<(Client, String)> = None;
    // Who was asked to sign in.
    let mut signs: Vec<Client> = vec![];
    for &(who, wait) in ways {
        if wait > 0 {
            if !signs.is_empty() {
                if four {
                    break;
                }
                signs.clear();
            } else {
                line.wait(wait);
            }
            line.only_four(true);
            (four, no_visitors) = (true, false);
        }
        if signs.contains(&who) || four && !signs.is_empty() {
            continue;
        }
        if odd.as_ref().is_some_and(|o| o.0 == who) || who == Client::Vision && no_visitors {
            continue;
        }
        let mut note = |what: String| refused.push(format!("{who:?}{} {what}", if four { " over IPv4" } else { "" }));
        // (Not everybody has IPv4.)
        let gone = |e: Error| {
            if !four {
                return Err(e);
            }
            line.only_four(false);
            Ok(())
        };
        let visitor = match who {
            Client::Producer => None,
            Client::Vision => match line.visitor() {
                Ok(v) => Some(v),
                Err(e @ Error::Down(_)) => {
                    gone(e)?;
                    note("visitor: no answer".into());
                    four = false;
                    continue;
                }
                Err(e) => {
                    note(format!("visitor: {e}"));
                    (no_visitors, only_empty) = (true, false);
                    continue;
                }
            },
        };
        let drop_it = || visitor.iter().for_each(|v| line.drop_visitor(v));
        let answer = match line.ask(who, id, visitor.as_deref()) {
            Ok(a) => a,
            Err(Error::Status(n)) => {
                note(format!("lookup: HTTP {n}"));
                drop_it();
                only_empty = false;
                continue;
            }
            Err(e @ Error::Down(_)) => {
                gone(e)?;
                note("lookup: no answer".into());
                four = false;
                continue;
            }
            Err(e) => return Err(e),
        };
        let said = |path| answer.pointer(path).and_then(Value::as_str).unwrap_or("");
        let (status, reason) = (said("/playabilityStatus/status"), said("/playabilityStatus/reason"));
        match status {
            "OK" => {
                let audio = Stream::all(&answer, who.agent());
                let Some(wanted) = pick(&audio) else {
                    note("lookup: no files".into());
                    drop_it();
                    continue;
                };
                only_empty = false;
                match line.end_of(&wanted) {
                    Ok(206) => return Ok(Found { answer, audio, who }),
                    Ok(n) => note(format!("file: HTTP {n}")),
                    Err(_) => note("file: no answer".into()),
                }
            }
            "LOGIN_REQUIRED" if reason.to_lowercase().contains("age") => return other("YouTube only plays this for people who are signed in"),
            "LOGIN_REQUIRED" => {
                note(format!("lookup: {SIGN_IN}"));
                only_empty = false;
                signs.push(who);
                continue;
            }
            _ => {
                let why = if !reason.is_empty() { reason } else if !status.is_empty() { status } else { "EMPTY" }.to_string();
                // The same from both: it's the video.
                if let Some((_, first)) = odd {
                    return other(first);
                }
                note(format!("lookup: {}", if status.is_empty() { "EMPTY" } else { status }));
                (odd, only_empty) = (Some((who, why)), false);
            }
        }
        drop_it();
    }
    line.only_four(false);
    if only_empty && !refused.is_empty() { other("no audio for this video") } else { Err(Error::Refused(refused.join(", "))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A YouTube that answers as it's told to.
    #[derive(Default)]
    struct Pretend {
        /// What each app's lookups are answered with, and the ends of its files. The last one goes on.
        lookups: Vec<(Client, Vec<Result<Value>>)>,
        files: Vec<(Client, Vec<Result<u16>>)>,
        visitors: Vec<Result<()>>,
        did: RefCell<Vec<String>>,
        kept: RefCell<Option<String>>,
    }

    impl Pretend {
        fn count(&self, what: &str) -> usize {
            self.did.borrow().iter().filter(|d| d.starts_with(what)).count()
        }

        fn next<T: Clone>(&self, all: &[(Client, Vec<Result<T>>)], who: Client, before: usize) -> Result<T> {
            let list = &all.iter().find(|l| l.0 == who).expect("nothing was asked of this one").1;
            list[before.min(list.len() - 1)].clone()
        }
    }

    impl Asks for Pretend {
        fn visitor(&self) -> Result<String> {
            if let Some(v) = &*self.kept.borrow() {
                return Ok(v.clone());
            }
            let n = self.count("visitor");
            self.did.borrow_mut().push("visitor".into());
            self.visitors.get(n).cloned().unwrap_or(Ok(()))?;
            *self.kept.borrow_mut() = Some(format!("secret-{n}"));
            Ok(format!("secret-{n}"))
        }

        fn drop_visitor(&self, v: &str) {
            assert_eq!(self.kept.borrow().as_deref(), Some(v));
            *self.kept.borrow_mut() = None;
        }

        fn ask(&self, who: Client, _: &str, visitor: Option<&str>) -> Result<Value> {
            assert_eq!(visitor.is_some(), who == Client::Vision);
            let what = format!("ask {who:?}");
            let n = self.count(&what);
            self.did.borrow_mut().push(what);
            self.next(&self.lookups, who, n)
        }

        fn end_of(&self, s: &Stream) -> Result<u16> {
            let who = if format!("{s:?}").contains("youtubeproducer") { Client::Producer } else { Client::Vision };
            let what = format!("end {who:?}");
            let n = self.count(&what);
            self.did.borrow_mut().push(what);
            self.next(&self.files, who, n)
        }

        fn wait(&self, ms: u64) {
            self.did.borrow_mut().push(format!("wait {ms}"));
        }

        fn only_four(&self, on: bool) {
            self.did.borrow_mut().push(format!("four {on}"));
        }
    }

    use Client::{Producer, Vision};

    fn plays() -> Result<Value> {
        Ok(json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": [
            {"itag": 140, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "url": "https://an.address/secret-ip", "contentLength": "1000", "bitrate": 130000, "approxDurationMs": "60000"}]}}))
    }

    fn says(status: &str, reason: &str) -> Result<Value> {
        Ok(json!({"playabilityStatus": {"status": status, "reason": reason}}))
    }

    const BOT: (&str, &str) = ("LOGIN_REQUIRED", "Sign in to confirm you’re not a bot");

    fn go(y: &Pretend, ways: &[Way]) -> (Result<Found>, Vec<String>) {
        let mut refused = vec![];
        let found = run(y, "id", ways, |all| all.first().cloned(), &mut refused);
        (found, refused)
    }

    #[test]
    fn nothing_is_different_when_nothing_is_refused() {
        let y = Pretend { lookups: vec![(Vision, vec![plays()])], files: vec![(Vision, vec![Ok(206)])], ..Default::default() };
        for ways in [USUAL, OPUS] {
            y.did.borrow_mut().clear();
            *y.kept.borrow_mut() = None;
            let (found, refused) = go(&y, ways);
            assert_eq!((found.unwrap().who, refused.len()), (Vision, 0));
            assert_eq!(*y.did.borrow(), ["visitor", "ask Vision", "end Vision"]);
        }
    }

    /// 403 at the end of the file, with every visitor.
    #[test]
    fn refused_visitors_dont_stop_a_song() {
        let y = Pretend { lookups: vec![(Vision, vec![plays()]), (Producer, vec![plays()])], files: vec![(Vision, vec![Ok(403)]), (Producer, vec![Ok(206)])], ..Default::default() };
        let (found, refused) = go(&y, USUAL);
        assert_eq!(found.unwrap().who, Producer);
        assert_eq!(refused, ["Vision file: HTTP 403", "Vision file: HTTP 403"]);
        assert_eq!((y.count("visitor"), y.count("wait"), y.count("four")), (2, 0, 0));
        // Opus is only there with a visitor: a few more are tried for it.
        y.did.borrow_mut().clear();
        assert_eq!(go(&y, OPUS).0.unwrap().who, Producer);
        assert_eq!((y.count("visitor"), y.count("wait")), (4, 0));
        // And where it's known to be refused, it isn't tried first.
        y.did.borrow_mut().clear();
        assert_eq!(go(&y, SECOND).0.unwrap().who, Producer);
        assert_eq!(*y.did.borrow(), ["ask Producer", "end Producer"]);
        y.did.borrow_mut().clear();
        assert_eq!(go(&y, SECOND_OPUS).0.unwrap().who, Producer);
        assert_eq!((y.count("visitor"), y.count("ask")), (1, 2));
    }

    /// 403 where visitors come from: it used to be the end of the song.
    #[test]
    fn no_visitors_dont_stop_a_song() {
        for n in [403, 429] {
            let y = Pretend { lookups: vec![(Producer, vec![plays()])], files: vec![(Producer, vec![Ok(206)])], visitors: vec![Err(Error::Status(n)); 9], ..Default::default() };
            let (found, refused) = go(&y, USUAL);
            assert_eq!(found.unwrap().who, Producer);
            assert_eq!(refused, [format!("Vision visitor: HTTP {n}")]);
            assert_eq!(*y.did.borrow(), ["visitor", "ask Producer", "end Producer"], "who has no visitors isn't asked again at once");
        }
    }

    /// 429 for both: a moment later, over IPv4, it works, and it stays there.
    #[test]
    fn a_moment_later_it_works() {
        let busy = || Err(Error::Status(429));
        let y = Pretend { lookups: vec![(Vision, vec![busy()]), (Producer, vec![busy(), plays()])], files: vec![(Producer, vec![Ok(206)])], ..Default::default() };
        let (found, refused) = go(&y, USUAL);
        assert_eq!(found.unwrap().who, Producer);
        assert_eq!(refused, ["Vision lookup: HTTP 429", "Vision lookup: HTTP 429", "Producer lookup: HTTP 429", "Vision lookup: HTTP 429", "Vision lookup: HTTP 429"]);
        assert_eq!(y.did.borrow()[y.did.borrow().len() - 4..], ["wait 1500", "four true", "ask Producer", "end Producer"]);
    }

    /// LOGIN_REQUIRED for everybody, whatever's tried.
    #[test]
    fn it_ends_when_all_is_refused() {
        for ways in [USUAL, OPUS, SECOND, SECOND_OPUS, SHORT] {
            let y = Pretend { lookups: vec![(Vision, vec![says(BOT.0, BOT.1)]), (Producer, vec![says(BOT.0, BOT.1)])], ..Default::default() };
            let (found, refused) = go(&y, ways);
            let Err(e @ Error::Refused(_)) = found else { panic!("not that it was refused") };
            let most = if ways == SHORT { 2 } else { 3 };
            assert_eq!((refused.len(), y.count("ask")), (most, most), "both, and once over IPv4: YouTube isn't asked endlessly");
            assert!(y.count("wait") == 0 && y.count("visitor") <= 1, "another visitor wouldn't change it");
            assert_eq!(y.did.borrow().last().unwrap(), "four false");
            // The log says what it was, and nothing about who it was.
            let (log, shown) = (e.to_string(), e.plain().unwrap());
            assert!(log.contains("Vision lookup: asks for a sign-in") && !log.contains("secret") && !log.contains("http"), "{log}");
            assert!(shown.contains("sign-in") && e.wants_sign_in());
        }
    }

    /// 429 for everybody, whatever's tried.
    #[test]
    fn too_many_requests_end_too() {
        for ways in [USUAL, OPUS, SECOND, SECOND_OPUS, SHORT] {
            let busy = || Err(Error::Status(429));
            let y = Pretend { lookups: vec![(Vision, vec![busy()]), (Producer, vec![busy()])], ..Default::default() };
            let (found, refused) = go(&y, ways);
            let Err(e @ Error::Refused(_)) = found else { panic!("not that it was refused") };
            assert!(refused.len() <= 9 && y.count("wait") <= 2 && !e.wants_sign_in());
            assert!(e.plain().unwrap().contains("YouTube is refusing"));
        }
    }

    /// Only IPv6 is asked to sign in: over IPv4 it goes on.
    #[test]
    fn the_other_way_in_may_be_open() {
        let bot = || says(BOT.0, BOT.1);
        let y = Pretend { lookups: vec![(Vision, vec![bot()]), (Producer, vec![bot(), plays()])], files: vec![(Producer, vec![Ok(206)])], ..Default::default() };
        let (found, refused) = go(&y, USUAL);
        assert_eq!((found.unwrap().who, refused.len()), (Producer, 2));
        // One app is asked to, the other isn't.
        let y = Pretend { lookups: vec![(Vision, vec![bot()]), (Producer, vec![plays()])], files: vec![(Producer, vec![Ok(206)])], ..Default::default() };
        assert_eq!((go(&y, OPUS).0.unwrap().who, y.count("ask"), y.count("visitor")), (Producer, 2, 1));
    }

    #[test]
    fn some_videos_cant_be_played() {
        // Only for adults: nobody else is asked.
        let y = Pretend { lookups: vec![(Vision, vec![says("LOGIN_REQUIRED", "Sign in to confirm your age")])], ..Default::default() };
        assert!(matches!(go(&y, USUAL).0, Err(Error::Other(_))) && y.count("ask") == 1);
        // For children: only the other app has those.
        let not = || says("UNPLAYABLE", "This video is not available");
        let y = Pretend { lookups: vec![(Vision, vec![not()]), (Producer, vec![plays()])], files: vec![(Producer, vec![Ok(206)])], ..Default::default() };
        assert_eq!(go(&y, USUAL).0.unwrap().who, Producer);
        assert_eq!(y.count("ask"), 2);
        // For nobody: both say so.
        let y = Pretend { lookups: vec![(Vision, vec![not()]), (Producer, vec![not()])], ..Default::default() };
        let Err(Error::Other(why)) = go(&y, USUAL).0 else { panic!() };
        assert_eq!((why.as_str(), y.count("ask"), y.count("wait")), ("This video is not available", 2, 0));
        // An answer without files.
        let y = Pretend { lookups: vec![(Vision, vec![says("OK", "")]), (Producer, vec![says("OK", "")])], ..Default::default() };
        assert!(matches!(go(&y, USUAL).0, Err(Error::Other(w)) if w == "no audio for this video"));
    }

    #[test]
    fn without_internet_it_says_so_at_once() {
        let down = || Err(Error::Down("nothing".into()));
        let y = Pretend { visitors: vec![Err(Error::Down("nothing".into()))], ..Default::default() };
        assert!(matches!(go(&y, USUAL).0, Err(Error::Down(_))) && y.did.borrow().len() == 1);
        // No IPv4 here: it's back to what there was.
        let busy = || Err(Error::Status(403));
        let y = Pretend { lookups: vec![(Vision, vec![busy(), busy(), busy(), busy(), plays()]), (Producer, vec![busy(), down()])], files: vec![(Vision, vec![Ok(206)])], ..Default::default() };
        let (found, refused) = go(&y, USUAL);
        assert_eq!(found.unwrap().who, Vision);
        assert_eq!(refused.last().unwrap(), "Producer over IPv4 lookup: no answer");
        assert_eq!(y.did.borrow().iter().filter(|d| d.starts_with("four")).last().unwrap(), "four false");
    }

    #[test]
    fn it_asks_as_who_it_says() {
        let q = Vision.question("abc", Some("me"));
        assert_eq!((&q["videoId"], &q["context"]["client"]["clientName"], &q["context"]["client"]["visitorData"]), (&json!("abc"), &json!("VISIONOS"), &json!("me")));
        assert!(Producer.question("abc", None)["context"]["client"].get("visitorData").is_none());
        assert_eq!(Stream::all(&plays().unwrap(), Producer.agent()).len(), 1);
    }
}
