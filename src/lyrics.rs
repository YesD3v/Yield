// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Synced lyrics, matched to the exact length of the audio playing: NetEase times every word, LRCLIB and YouTube
//! Music every line. The best come first; all that was found is kept, so switching is instant.

use crate::model::{Track, clean_title, squash};
use crate::net::{self, Result};
use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::LazyLock;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
    /// It begins a row of its own: the next parenthesis of a second voice.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub row: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Line {
    /// None when the lyrics aren't timed.
    pub time: Option<f64>,
    pub end: f64,
    pub text: String,
    pub words: Vec<Word>,
    /// A second voice, sung in parentheses: smaller, above or under the line.
    pub back: Vec<Word>,
    pub back_first: bool,
    /// An instrumental break: three dots that fill up.
    pub is_break: bool,
    /// The source timed every word (not worked out from the line).
    pub word_timed: bool,
    #[serde(skip)]
    pub translation: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lyrics {
    pub from: String,
    /// 0 every word timed, 1 every line, 2 not timed.
    pub kind: u8,
    pub lines: Vec<Line>,
}

impl Line {
    fn pause(time: f64, end: f64) -> Line {
        Line { time: Some(time), end, is_break: true, ..Default::default() }
    }

    fn voices(&self) -> impl Iterator<Item = &Word> {
        self.words.iter().chain(&self.back)
    }

    /// When it lights up: a word-timed line at its first word (its own start can sit in the silence before it).
    pub fn starts(&self) -> Option<f64> {
        let t = self.time?;
        if !self.word_timed || self.words.is_empty() {
            return Some(t);
        }
        Some(t.max(self.voices().map(|w| w.start).fold(f64::MAX, f64::min) - 0.25))
    }

    /// When it's done being sung.
    pub fn ends(&self) -> Option<f64> {
        if self.is_break {
            return None;
        }
        if self.word_timed && !self.words.is_empty() {
            return Some(self.voices().map(|w| w.start + w.length()).fold(0.0, f64::max));
        }
        Some(self.end)
    }
}

impl Word {
    /// Some sources stretch a line's last word over the music that follows.
    pub fn length(&self) -> f64 {
        (self.end - self.start).min(2.5)
    }
}

fn re(s: &str) -> Regex {
    Regex::new(s).expect("a pattern")
}

// ---------------------------------------------------------------- timing

static LRC: LazyLock<Regex> = LazyLock::new(|| re(r"^\[(\d+):(\d+(?:\.\d+)?)\](.*)$"));
static STAMP: LazyLock<Regex> = LazyLock::new(|| re(r"<(\d+):(\d+(?:\.\d+)?)>"));
static YRC: LazyLock<Regex> = LazyLock::new(|| re(r"^\[(\d+),(\d+)\](.*)$"));
static YRC_WORD: LazyLock<Regex> = LazyLock::new(|| re(r"\((\d+),(\d+),-?\d+\)"));
static CREDIT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\s*(作词|作曲|编曲|制作人|制作|混音|母带|和声|吉他|贝斯|鼓|弦乐|录音|监制|出品|Lyricist|Composer|Producer|Arranger|Written by|Lyrics by|Music by)\s*[:：]"));

fn stamp(min: &str, sec: &str) -> f64 {
    min.parse::<f64>().unwrap_or(0.0) * 60.0 + sec.parse::<f64>().unwrap_or(0.0)
}

fn is_music(s: &str) -> bool {
    s.chars().all(|c| c.is_whitespace() || "♪♫♬♩🎵🎶".contains(c))
}

/// Without a time for each word: a line is sung over roughly its length, each word by its share.
fn spread(text: &str, start: f64, next: f64) -> Vec<Word> {
    let parts: Vec<&str> = text.split_whitespace().collect();
    let len = |p: &str| p.chars().count() as f64 + 1.0;
    let chars: f64 = parts.iter().map(|p| len(p)).sum();
    let sung = ((next - start) * 0.95).min((chars * 0.075 + 0.4).max(1.2));
    let mut t = start;
    parts.iter().map(|p| {
        let d = sung * len(p) / chars;
        t += d;
        Word { text: format!("{p} "), start: t - d, end: t, row: false }
    }).collect()
}

fn plain(text: &str) -> Vec<Line> {
    text.lines().map(|l| Line { text: l.trim_end().into(), words: l.split_whitespace().map(|w| Word { text: format!("{w} "), ..Default::default() }).collect(), ..Default::default() }).collect()
}

fn parse_lrc(lrc: &str) -> Vec<Line> {
    let raw: Vec<(f64, String, Vec<(f64, String)>)> = lrc.lines().filter_map(|l| {
        let m = LRC.captures(l.trim())?;
        let body = &m[3];
        let marks: Vec<_> = STAMP.captures_iter(body).map(|c| (c.get(0).unwrap().range(), stamp(&c[1], &c[2]))).collect();
        let words = marks.iter().enumerate().map(|(i, (r, at))| (*at, body[r.end..marks.get(i + 1).map_or(body.len(), |n| n.0.start)].to_string())).filter(|w| !w.1.trim().is_empty()).collect();
        Some((stamp(&m[1], &m[2]), STAMP.replace_all(body, "").trim().to_string(), words))
    }).collect();
    let mut out = Vec::new();
    if raw.first().is_some_and(|l| l.0 > 4.0) {
        out.push(Line::pause(0.0, raw[0].0));
    }
    for (i, (time, text, timed)) in raw.iter().enumerate() {
        let next = raw.get(i + 1).map_or(time + 6.0, |n| n.0);
        if is_music(text) {
            out.push(Line::pause(*time, next));
            continue;
        }
        let words = if timed.is_empty() {
            spread(text, *time, next)
        } else {
            timed.iter().enumerate().map(|(k, (at, w))| Word { text: format!("{} ", w.trim()), start: *at, end: timed.get(k + 1).map_or(next, |n| n.0), row: false }).collect()
        };
        out.push(Line { time: Some(*time), end: next, text: text.clone(), words, word_timed: !timed.is_empty(), ..Default::default() });
    }
    out
}

/// The word data sometimes glues words together ("howto"): its spacing is taken from the line's own text.
fn restore_spaces(words: Vec<Word>, text: &str) -> Vec<Word> {
    let t: Vec<char> = text.chars().collect();
    let (mut p, mut out) = (0, Vec::with_capacity(words.len()));
    for w in &words {
        let core = w.text.trim();
        while p < t.len() && t[p].is_whitespace() {
            p += 1;
        }
        let n = core.chars().count();
        if p + n > t.len() || !core.chars().zip(&t[p..]).all(|(a, b)| a.to_lowercase().eq(b.to_lowercase())) {
            return words;
        }
        p += n;
        out.push(Word { text: if t.get(p).is_some_and(|c| c.is_whitespace()) { format!("{core} ") } else { core.into() }, ..w.clone() });
    }
    out
}

fn parse_yrc(yrc: &str, lrc: &str) -> Vec<Line> {
    let reference = parse_lrc(lrc);
    let mut timed: Vec<Line> = yrc.lines().filter_map(|raw| {
        let m = YRC.captures(raw.trim())?;
        let ms = |s: &str| s.parse::<f64>().unwrap_or(0.0) / 1000.0;
        let (start, body) = (ms(&m[1]), m.get(3).unwrap().as_str());
        let marks: Vec<_> = YRC_WORD.captures_iter(body).map(|c| (c.get(0).unwrap().range(), ms(&c[1]), ms(&c[2]))).collect();
        let mut words: Vec<Word> = marks.iter().enumerate().map(|(i, (r, at, d))| Word {
            text: body[r.end..marks.get(i + 1).map_or(body.len(), |n| n.0.start)].into(),
            start: *at,
            end: at + d, row: false,
        }).filter(|w| !w.text.is_empty()).collect();
        if let Some(same) = reference.iter().find(|l| !l.is_break && l.time.is_some_and(|t| (t - start).abs() < 1.5)) {
            words = restore_spaces(words, &same.text);
        }
        // A comma can be held for seconds, which pushes the rest of the line late: it gets no time.
        let mut shift = 0.0;
        for w in &mut words {
            (w.start, w.end) = (w.start - shift, w.end - shift);
            if !w.text.chars().any(char::is_alphanumeric) && w.end - w.start > 0.3 {
                shift += w.end - w.start;
                w.end = w.start;
            }
        }
        let text = words.iter().map(|w| w.text.as_str()).collect::<String>().trim().to_string();
        (!text.is_empty() && !CREDIT.is_match(&text)).then(|| Line { time: Some(start), end: start + ms(&m[2]), text, words, word_timed: true, ..Default::default() })
    }).collect();
    timed.sort_by(|a, b| a.time.unwrap().total_cmp(&b.time.unwrap()));
    with_breaks(timed)
}

fn with_breaks(timed: Vec<Line>) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut before = 0.0;
    for l in timed {
        let t = l.time.unwrap_or(0.0);
        if out.is_empty() && t > 4.0 {
            out.push(Line::pause(0.0, t));
        } else if !out.is_empty() && t - before > 5.0 {
            out.push(Line::pause(before + 0.5, t));
        }
        before = l.end;
        out.push(l);
    }
    out
}

// ---------------------------------------------------------------- tidying up: lyric sites leave notes in the text

const PARTS: &str = "intro|outro|verse|chorus|pre-?chorus|post-?chorus|hook|bridge|refrain|interlude";
static NOTES: LazyLock<Vec<Regex>> = LazyLock::new(|| vec![
    re(r"^\s*[\[<{\x{3010}].*[\]>}\x{3011}]\s*$"), // "[Verse 1: Common]"
    re(&format!(r"(?i)^\s*\(?\s*({PARTS}|skit|break|instrumental|samples?|interpolations?|spoken|producers?|writers?|composers?|lyricists?|arrangers?|engineers?|vocals?|produced by|written by|composed by|arranged by|mixed by|mastered by|recorded by|lyrics by|music by|published by)\b[^:\x{{FF1A}}]{{0,40}}[:\x{{FF1A}}].*$")),
    re(&format!(r"(?i)^\s*([(\x{{FF08}}].*[)\x{{FF09}}]\s*)?({PARTS})\s*\d*\s*(repeats?\s*\d*\s*x?\d*)?\s*([(\x{{FF08}}].*[)\x{{FF09}}])?\s*$")),
    re(r"^.{1,80}[(（]\d{4}[)）]\s*[—–-]\s*.{1,60}$"), // a sampled song, credited on its own line
    re(r"^\s*\(.*[:\x{FF1A}]\s*\)\s*$"),             // "(Kanye West (John Legend):)"
    // What NetEase says when a song has no words: "Instrumental, please enjoy", "No lyrics yet".
    re(r"^\s*(此歌曲|本歌曲|该歌曲|这首歌|本曲)?(是|为)?(一首)?(没有填词的)?纯音乐[\s,，、.。!！]*(请您?(欣赏|聆听|享受))?[\s,，.。!！~～]*$"),
    re(r"^\s*(暂无歌词|暂时没有歌词|没有歌词|无歌词)([\s,，].{0,20})?[\s.。!！]*$"),
]);
static NOTE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)\b(samples?|adlibs?|ad-libs?|repeats?|\d+x|x\d+|instrumental|interpolations?|skit|spoken|{PARTS})\b")));
static WHOLE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*[(\x{FF08}][^)\x{FF09}]*[)\x{FF09}]\s*$"));
static SPEAKER: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*[A-Z]{1,2}(/[A-Z]{1,2})*[:\x{FF1A}]\s*"));
static INLINE: LazyLock<Regex> = LazyLock::new(|| re(r"\s*[\[\x{3010}][^\]\x{3011}]*[\]\x{3011}]"));

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.into();
    }
    s.replace("&#39;", "'").replace("&apos;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// Letters that lines are broken between, without spaces: Chinese, Japanese, and the like.
fn stands_alone(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// Every source has its own idea of a word: spaces in front of it, spaces that don't look like one, a whole line as one,
/// or no spaces at all. Afterwards a space is always a plain one at the end of a word, so a line can be broken there.
fn even(words: Vec<Word>) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::with_capacity(words.len());
    for w in words {
        let text: Vec<char> = w.text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
        // What belongs together, each with the space after it.
        let mut parts: Vec<String> = vec![];
        let mut fresh = true;
        for c in &text {
            if *c == ' ' {
                match parts.last_mut().or_else(|| out.last_mut().map(|o| &mut o.text)) {
                    Some(p) if !p.ends_with(' ') => p.push(' '),
                    _ => {}
                }
                fresh = true;
                continue;
            }
            // (A word nobody can fit in a line comes apart too.)
            let long = parts.last().is_some_and(|p| p.chars().count() >= 14) && text.len() > 24;
            if fresh || stands_alone(*c) || parts.last().is_some_and(|p| p.chars().last().is_some_and(stands_alone)) && c.is_alphanumeric() || long {
                parts.push(String::new());
            }
            fresh = false;
            parts.last_mut().unwrap().push(*c);
        }
        let letters = |p: &str| p.trim_end().chars().count().max(1) as f64;
        let all: f64 = parts.iter().map(|p| letters(p)).sum();
        let (mut at, mut row) = (w.start, w.row);
        for p in parts {
            let long = (w.end - w.start) * letters(&p) / all;
            out.push(Word { text: p, start: at, end: at + long, row: std::mem::take(&mut row) });
            at += long;
        }
    }
    out
}

/// Lines as they're shown, from lines as they came.
pub fn ready(lines: Vec<Line>) -> Vec<Line> {
    clean(lines)
}

fn is_note(text: &str) -> bool {
    NOTES.iter().any(|r| r.is_match(text)) || WHOLE.is_match(text) && NOTE.is_match(text)
}

/// Lines without the notes; none at all if only pauses are left.
fn clean(lines: Vec<Line>) -> Vec<Line> {
    let lines = tidied(lines);
    if lines.iter().all(|l| l.is_break) { vec![] } else { lines }
}

fn tidied(lines: Vec<Line>) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::with_capacity(lines.len());
    for mut l in lines {
        if l.is_break {
            out.push(l);
            continue;
        }
        let text = unescape(&l.text);
        if !text.is_empty() && is_note(&text) {
            continue;
        }
        let tidy = INLINE.replace_all(&SPEAKER.replace(&text, ""), "").replace("()", "").split_whitespace().collect::<Vec<_>>().join(" ");
        if tidy.is_empty() && !l.text.trim().is_empty() {
            continue;
        }
        if tidy != l.text {
            let (mut depth, mut first) = (0, true);
            l.words.retain_mut(|w| {
                let mut kept: String = unescape(&w.text).chars().filter(|c| match c {
                    '[' | '【' => { depth += 1; false }
                    ']' | '】' => { depth = (depth - 1).max(0); false }
                    _ => depth == 0,
                }).collect();
                if first {
                    kept = SPEAKER.replace(&kept, "").into_owned();
                }
                let keep = !kept.trim().is_empty() && kept.trim() != "()";
                first &= !keep;
                w.text = kept;
                keep
            });
            l.text = tidy;
        }
        l.words = even(l.words);
        out.push(split_voices(l));
    }
    attach_voices(&mut out);
    // Verses are kept apart by one blank line, not two, and none at the ends.
    let blank = |l: &Line| !l.is_break && l.time.is_none() && l.text.is_empty();
    out.dedup_by(|b, a| blank(a) && blank(b));
    while out.last().is_some_and(blank) {
        out.pop();
    }
    if out.first().is_some_and(blank) {
        out.remove(0);
    }
    out
}

/// "(oh)(yeah)" without a space is one word for some sources: it comes apart between the two, and its time is shared out.
fn apart(words: Vec<Word>) -> Vec<Word> {
    let mut out = Vec::with_capacity(words.len());
    for w in words {
        let mut parts = vec![String::new()];
        for c in w.text.chars() {
            if matches!(c, '(' | '（') && parts.last().is_some_and(|p| p.ends_with([')', '）'])) {
                parts.push(String::new());
            }
            parts.last_mut().unwrap().push(c);
        }
        let (n, long) = (w.text.chars().count().max(1) as f64, w.end - w.start);
        let mut done = 0;
        for text in parts {
            let from = done;
            done += text.chars().count();
            out.push(Word { text, start: w.start + long * from as f64 / n, end: w.start + long * done as f64 / n, row: w.row && from == 0 });
        }
    }
    out
}

/// Lyrics kept by an older version have their second voices, but not where each parenthesis began. Their line still says it.
fn find_rows(l: &mut Line) {
    let mut starts = vec![];
    let (mut depth, mut letters) = (0, 0);
    for c in l.text.chars() {
        match c {
            '(' | '（' => {
                if depth == 0 && letters > 0 {
                    starts.push(letters);
                }
                depth += 1;
            }
            ')' | '）' => depth = (depth - 1).max(0),
            _ if depth > 0 && !c.is_whitespace() => letters += 1,
            _ => {}
        }
    }
    let count = |w: &Word| w.text.chars().filter(|c| !c.is_whitespace()).count();
    if starts.is_empty() || l.back.iter().any(|w| w.row) || l.back.iter().map(count).sum::<usize>() != letters {
        return;
    }
    let mut at = 0;
    for w in &mut l.back {
        w.row = starts.contains(&at);
        at += count(w);
    }
}

/// Words in parentheses are a second voice: they move to a smaller line of their own, keeping their times. Each
/// parenthesis gets a row.
fn split_voices(mut l: Line) -> Line {
    let (open, close) = (['(', '（'], [')', '）']);
    if !l.words.iter().any(|w| w.text.contains(open)) {
        return l;
    }
    let (mut main, mut back, mut depth, mut starts_inside) = (vec![], vec![], 0i32, None);
    let mut fresh = false;
    for mut w in apart(std::mem::take(&mut l.words)) {
        let opens = w.text.matches(open).count() as i32;
        let inside = depth > 0 || opens > 0;
        fresh |= depth == 0 && opens > 0;
        depth = (depth + opens - w.text.matches(close).count() as i32).max(0);
        w.text = w.text.replace(open, "").replace(close, "");
        if w.text.trim().is_empty() {
            continue;
        }
        starts_inside.get_or_insert(inside);
        if inside {
            w.row = std::mem::take(&mut fresh) && !back.is_empty();
            back.push(w);
        } else {
            main.push(w);
        }
    }
    l.back_first = !main.is_empty() && starts_inside == Some(true);
    (l.words, l.back) = (main, back);
    l
}

/// A line that's all second voice goes with the line before it; at the start of a verse, with the one after.
fn attach_voices(lines: &mut Vec<Line>) {
    let takes = |l: Option<&Line>| l.is_some_and(|l| !l.is_break && !l.words.is_empty() && l.back.is_empty());
    let mut i = 0;
    while i < lines.len() {
        if lines[i].is_break || !lines[i].words.is_empty() || lines[i].back.is_empty() {
            i += 1;
            continue;
        }
        if i > 0 && takes(lines.get(i - 1)) {
            let l = lines.remove(i);
            let p = &mut lines[i - 1];
            (p.back, p.back_first, p.end) = (l.back, false, p.end.max(l.end));
        } else if takes(lines.get(i + 1)) {
            let l = lines.remove(i);
            let n = &mut lines[i];
            (n.back, n.back_first, n.time) = (l.back, true, l.time);
        } else {
            lines[i].words = std::mem::take(&mut lines[i].back);
            i += 1;
        }
    }
}

// ---------------------------------------------------------------- where they come from

const AGENT: (&str, &str) = ("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Yield/0.1");

fn lrclib(t: &Track, length: f64) -> Result<Vec<Line>> {
    let mut url = format!("https://lrclib.net/api/get?track_name={}&artist_name={}", net::escape(&t.title), net::escape(t.primary_artist()));
    if !t.album.is_empty() && t.album != "YouTube" {
        url += &format!("&album_name={}", net::escape(&t.album));
    }
    if length > 0.0 {
        url += &format!("&duration={}", length.round());
    }
    let hit = match net::get_json(&url, &[AGENT]) {
        Err(net::Error::Status(404)) => Value::Null,
        a => a?,
    };
    let read = |v: &Value, sure: bool| {
        if let Some(s) = v["syncedLyrics"].as_str().filter(|s| sure && !s.is_empty()) {
            return Some(parse_lrc(s));
        }
        v["plainLyrics"].as_str().filter(|s| !s.is_empty()).map(plain)
    };
    if let Some(l) = read(&hit, true) {
        return Ok(l);
    }
    // Only versions as long as the audio: others would drift.
    let found = net::get_json(&format!("https://lrclib.net/api/search?q={}", net::escape(&format!("{} {}", t.primary_artist(), clean_title(&t.title)))), &[AGENT])?;
    let all: Vec<&Value> = found.as_array().into_iter().flatten().collect();
    let fits = |v: &Value| length <= 0.0 || v["duration"].as_f64().is_some_and(|d| (d - length).abs() <= 3.0);
    let best = all.iter().find(|v| v["syncedLyrics"].is_string() && fits(v)).or_else(|| all.iter().find(|v| v["plainLyrics"].is_string()));
    Ok(best.and_then(|v| read(v, fits(v))).unwrap_or_default())
}

/// Every word timed, and every line; and how far its length is from the audio's.
fn netease(t: &Track, length: f64) -> Result<(Vec<Line>, Vec<Line>, f64)> {
    const FROM: (&str, &str) = ("Referer", "https://music.163.com");
    let title = clean_title(&t.title);
    let query = format!("{} {title}", t.primary_artist());
    let found = net::post_form("https://music.163.com/api/cloudsearch/pc", &[("s", &query), ("type", "1"), ("limit", "10"), ("offset", "0")], &[FROM])?;
    let artists: Vec<String> = t.artist.split(',').map(squash).filter(|a| !a.is_empty()).collect();
    let by = |s: &Value| s["ar"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str()).map(squash).any(|a| !a.is_empty() && artists.iter().any(|w| a.contains(w) || w.contains(&a)));
    let off = |s: &Value| if length > 0.0 { (s["dt"].as_f64().unwrap_or(0.0) / 1000.0 - length).abs() } else { 0.0 };
    let songs = found.pointer("/result/songs").and_then(Value::as_array);
    let best = songs.into_iter().flatten().filter(|s| squash(&clean_title(s["name"].as_str().unwrap_or(""))) == squash(&title) && by(s) && off(s) <= 3.0).min_by(|a, b| off(a).total_cmp(&off(b)));
    let Some(song) = best else { return Ok((vec![], vec![], f64::MAX)) };
    let v = net::get_json(&format!("https://music.163.com/api/song/lyric/v1?id={}&cp=false&tv=0&lv=0&rv=0&kv=0&yv=0&ytv=0&yrv=0", song["id"]), &[FROM])?;
    let lrc = v.pointer("/lrc/lyric").and_then(Value::as_str).unwrap_or("");
    let words = v.pointer("/yrc/lyric").and_then(Value::as_str).map(|y| parse_yrc(y, lrc)).unwrap_or_default();
    let lines: Vec<&str> = lrc.lines().filter(|l| !LRC.captures(l.trim()).is_some_and(|m| CREDIT.is_match(&m[3]))).collect();
    Ok((words, parse_lrc(&lines.join("\n")), off(song)))
}

fn youtube(video: &str) -> Result<Option<Lyrics>> {
    let ask = |endpoint: &str, mut body: Value, phone: bool| {
        if !phone {
            return crate::ytm::post(endpoint, body);
        }
        body["context"] = json!({"client": {"clientName": "ANDROID_MUSIC", "clientVersion": "7.21.50", "androidSdkVersion": 34, "osName": "Android", "osVersion": "14", "hl": "en", "gl": "US"}});
        net::youtube("music.youtube.com", endpoint, &body, &[("User-Agent", "com.google.android.apps.youtube.music/7.21.50 (Linux; U; Android 14) gzip")])
    };
    let page = ask("next", json!({"videoId": video, "isAudioOnly": true}), false)?;
    let Some(id) = net::find_all(&page, "browseId").into_iter().filter_map(Value::as_str).find(|b| b.starts_with("MPLY")) else { return Ok(None) };
    let v = ask("browse", json!({"browseId": id}), true)?;
    if let Some(timed) = net::find(&v, "timedLyricsData").and_then(Value::as_array).filter(|a| !a.is_empty()) {
        let at = |l: &Value, k: &str| l["cueRange"][k].as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0) / 1000.0;
        let lines = timed.iter().map(|l| {
            let (start, end, text) = (at(l, "startTimeMilliseconds"), at(l, "endTimeMilliseconds"), l["lyricLine"].as_str().unwrap_or("").trim().to_string());
            if is_music(&text) { Line::pause(start, end) } else { Line { time: Some(start), end, words: spread(&text, start, end), text, ..Default::default() } }
        }).collect();
        return Ok(Some(Lyrics { from: "YouTube Music".into(), kind: 1, lines: with_breaks(lines) }));
    }
    let text = net::find(&v, "musicDescriptionShelfRenderer").map(|s| crate::ytm::text(&s["description"])).unwrap_or_default();
    Ok((!text.trim().is_empty()).then(|| Lyrics { from: "YouTube Music".into(), kind: 2, lines: plain(&text) }))
}

/// Where a downloaded song's lyrics are kept, to have them without the internet.
fn kept_file(t: &Track) -> std::path::PathBuf {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    t.key().hash(&mut h);
    crate::store::LOCAL.join("lyrics").join(format!("{:016x}.json", h.finish()))
}

pub fn kept(t: &Track) -> Option<Vec<Lyrics>> {
    let mut all: Vec<Lyrics> = serde_json::from_slice(&std::fs::read(kept_file(t)).ok()?).ok()?;
    for l in all.iter_mut().flat_map(|l| &mut l.lines) {
        (l.words, l.back) = (even(std::mem::take(&mut l.words)), even(std::mem::take(&mut l.back)));
        find_rows(l);
    }
    // (Earlier versions also kept what's only a note that there are none.)
    all.retain(|l| l.lines.iter().any(|x| !x.is_break && !is_note(&x.text)));
    (!all.is_empty()).then_some(all)
}

pub fn keep(t: &Track, all: &[Lyrics]) {
    if let (false, Ok(b)) = (all.is_empty(), serde_json::to_vec(all)) {
        let file = kept_file(t);
        let _ = std::fs::create_dir_all(file.parent().unwrap());
        let _ = std::fs::write(file, b);
    }
}

/// Gets a song's lyrics and keeps them, if they aren't yet. Whether there are any now.
pub fn fetch_to_keep(t: &Track) -> bool {
    if kept(t).is_none() && t.duration > 1.0 {
        if let Ok(all) = fetch(t, t.duration, crate::yt::YT.known(t).as_deref()) {
            keep(t, &all);
        }
    }
    kept(t).is_some()
}

pub fn drop_kept(t: &Track) {
    let _ = std::fs::remove_file(kept_file(t));
}

/// Everything there is for a song of this length, the best first.
pub fn fetch(t: &Track, length: f64, video: Option<&str>) -> Result<Vec<Lyrics>> {
    let (a, b) = std::thread::scope(|s| {
        let a = s.spawn(|| netease(t, length));
        let b = lrclib(t, length);
        (a.join().unwrap_or_else(|_| net::other("lyrics")), b)
    });
    let trouble = a.as_ref().err().or(b.as_ref().err()).cloned();
    let mut out = Vec::new();
    let mut add = |from: &str, kind: u8, lines: Vec<Line>| {
        let lines = clean(lines);
        if !lines.is_empty() {
            out.push(Lyrics { from: from.into(), kind, lines });
        }
    };
    let (words, lines, off) = a.unwrap_or_default();
    if off <= 1.0 {
        add("NetEase", 0, words); // unforgiving: only when the length is the same
    }
    let found = b.unwrap_or_default();
    let timed = found.iter().any(|l| l.time.is_some());
    add("LRCLIB", if timed { 1 } else { 2 }, found);
    // Nothing that's sure to fit: YouTube Music's are for the very recording that plays.
    if out.first().is_none_or(|l| l.kind == 2) {
        if let Some(Ok(Some(l))) = video.map(youtube) {
            let lines = clean(l.lines);
            if !lines.is_empty() {
                out.push(Lyrics { lines, ..l });
            }
        }
    }
    let lines = clean(lines);
    if !lines.is_empty() {
        out.push(Lyrics { from: "NetEase (lines)".into(), kind: 1, lines });
    }
    out.sort_by_key(|l| l.kind);
    match trouble {
        Some(e) if out.is_empty() => Err(e),
        _ => Ok(out),
    }
}

/// Lines in another language, through Google Translate. Only when that's switched on.
pub fn translate(lines: &[String], to: &str) -> Result<Vec<String>> {
    in_place(lines, &|text| {
        let v = net::post_form(&format!("https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={to}&dt=t"), &[("q", text)], &[])?;
        Ok(v[0].as_array().into_iter().flatten().filter_map(|s| s[0].as_str()).collect())
    })
}

/// Asks for these lines, many at a time, and puts each answer where its line is. Empty ones aren't sent: at the start of a text they get lost, and
/// every line after them had the next one's words. If as many lines don't come back, it's asked in halves.
fn in_place(lines: &[String], ask: &dyn Fn(&str) -> Result<String>) -> Result<Vec<String>> {
    fn some(lines: &[String], which: &[usize], ask: &dyn Fn(&str) -> Result<String>, out: &mut [String]) -> Result<()> {
        let text = ask(&which.iter().map(|&i| lines[i].trim()).collect::<Vec<_>>().join("\n"))?;
        let got: Vec<&str> = text.trim_matches('\n').split('\n').map(str::trim).collect();
        if which.len() == 1 {
            out[which[0]] = got.join(" ");
        } else if got.len() == which.len() {
            which.iter().zip(got).for_each(|(&i, t)| out[i] = t.into());
        } else {
            let (a, b) = which.split_at(which.len() / 2);
            some(lines, a, ask, out)?;
            some(lines, b, ask, out)?;
        }
        Ok(())
    }
    let mut out = vec![String::new(); lines.len()];
    let sung: Vec<usize> = (0..lines.len()).filter(|&i| !lines[i].trim().is_empty()).collect();
    for part in sung.chunks(40) {
        some(lines, part, ask, &mut out)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_times_and_breaks() {
        let l = parse_lrc("[00:10.00]Hello there\n[00:14.50]♪\n[00:20.00]Again");
        assert!(l[0].is_break && l[0].end == 10.0);
        assert_eq!((l[1].text.as_str(), l[1].time, l[1].words.len()), ("Hello there", Some(10.0), 2));
        assert!(l[2].is_break && l[3].text == "Again");
    }

    #[test]
    fn translations_stay_with_their_lines() {
        // A song that starts with a break and has another one: what came back was one line too early.
        let lines: Vec<String> = ["", "eins", "zwei", " ", "drei"].map(String::from).to_vec();
        let asked = std::cell::RefCell::new(vec![]);
        let loud = |t: &str| {
            asked.borrow_mut().push(t.to_string());
            Ok(t.to_uppercase())
        };
        assert_eq!(in_place(&lines, &loud).unwrap(), ["", "EINS", "ZWEI", "", "DREI"]);
        assert_eq!(*asked.borrow(), ["eins\nzwei\ndrei"]);
        // One line got lost on the way: then it's asked in halves, until each has its own.
        let loses = |t: &str| Ok(t.to_uppercase().replace("ZWEI\nDREI", "ZWEI DREI"));
        assert_eq!(in_place(&lines, &loses).unwrap(), ["", "EINS", "ZWEI", "", "DREI"]);
        assert_eq!(in_place(&[String::new()], &loud).unwrap(), [""]);
    }

    #[test]
    fn lines_can_always_be_broken() {
        let w = |t: &str, start: f64, end: f64| Word { text: t.into(), start, end, row: false };
        let texts = |v: Vec<Word>| even(v).into_iter().map(|w| w.text).collect::<Vec<_>>();
        // Spaces in front of the words, and ones that aren't plain spaces.
        assert_eq!(texts(vec![w("One", 0.0, 1.0), w(" two", 1.0, 2.0), w("\u{a0}three", 2.0, 3.0)]), ["One ", "two ", "three"]);
        // The whole line as one word: its time is shared out.
        let all = even(vec![w("One two four", 0.0, 10.0)]);
        assert_eq!(all.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["One ", "two ", "four"]);
        assert!((all[2].start - 6.0).abs() < 1e-9 && (all[2].end - 10.0).abs() < 1e-9);
        // Syllables stay without a space, and nothing changes when it's done twice.
        assert_eq!(texts(vec![w("hel", 0.0, 1.0), w("lo ", 1.0, 2.0), w(" ", 2.0, 2.0), w("you", 2.0, 3.0)]), ["hel", "lo ", "you"]);
        assert_eq!(texts(even(vec![w("One two", 0.0, 1.0)])), ["One ", "two"]);
        // No spaces at all.
        assert_eq!(texts(vec![w("\u{541b}\u{306e}\u{540d}", 0.0, 3.0)]).len(), 3);
        assert!(texts(vec![w(&"a".repeat(60), 0.0, 3.0)]).len() > 3);
    }

    #[test]
    fn word_times_get_their_spaces_back() {
        let l = parse_yrc("[1000,2000](1000,300,0)how(1300,200,0)to (1500,400,0)fly", "[00:01.00]how to fly");
        let words: Vec<_> = l[0].words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(words, ["how ", "to ", "fly"]);
        assert!(l[0].word_timed && (l[0].words[1].start - 1.3).abs() < 1e-9);
    }

    #[test]
    fn each_parenthesis_has_a_row() {
        // The rows of a second voice, as they're read.
        let rows = |l: &Line| l.back.iter().fold(Vec::<String>::new(), |mut out, w| {
            if w.row || out.is_empty() { out.push(String::new()) }
            out.last_mut().unwrap().push_str(&w.text);
            out
        }).into_iter().map(|r| r.trim().to_string()).collect::<Vec<_>>();
        let one = |text: &str| clean(parse_lrc(&format!("[00:01.00]{text}\n[00:09.00]The end"))).remove(0);
        assert_eq!(rows(&one("Main line (first echo) (second echo)")), ["first echo", "second echo"]);
        assert_eq!(rows(&one("Main line (first)(second)(third)")), ["first", "second", "third"]);
        assert_eq!(rows(&one("(first) Main line (second one)")), ["first", "second one"]);
        assert_eq!(rows(&one("Main line (one voice only)")), ["one voice only"]);
        assert_eq!(rows(&one("Main line (one (inside) another)")), ["one inside another"]);
        // One word for the source: both get a part of its time.
        let l = one("Main (oh)(yeah)");
        assert!(l.back[0].end <= l.back[1].start + 1e-9 && l.back[1].end > l.back[1].start);
        // Nobody else sings around it: it's the line itself, and still has two rows.
        let l = clean(parse_lrc("[00:01.00](first echo) (second echo)"));
        assert_eq!(l[0].words.iter().map(|w| w.row).collect::<Vec<_>>(), [false, false, true, false]);
        // Kept on disk and read again, also by a version that didn't know about rows.
        let mut l = one("Main line (first echo) (second echo)");
        let kept: Line = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(rows(&Line { back: even(kept.back.clone()), ..kept }), ["first echo", "second echo"]);
        l.back.iter_mut().for_each(|w| w.row = false);
        find_rows(&mut l);
        assert_eq!(rows(&l), ["first echo", "second echo"]);
    }

    #[test]
    fn songs_without_words_have_no_lyrics() {
        for note in ["纯音乐，请欣赏", "纯音乐,请欣赏", "此歌曲为没有填词的纯音乐，请您欣赏", "暂无歌词"] {
            assert!(clean(parse_lrc(&format!("[00:05.00]{note}"))).is_empty(), "{note}");
            assert!(clean(parse_lrc(&format!("[99:00.00]{note}"))).is_empty(), "{note}");
        }
        // A song that sings about music keeps its lines.
        assert_eq!(clean(parse_lrc("[00:01.00]我喜欢纯音乐的声音\n[00:04.00]没有歌词也能听懂")).iter().filter(|l| !l.is_break).count(), 2);
    }

    /// The one it was seen with. Needs the internet.
    #[test]
    #[ignore]
    fn a_real_song_without_words() {
        let t = Track { title: "Welcome To Los Santos".into(), artist: "Oh No".into(), ..Default::default() };
        let raw = netease(&t, 154.0).unwrap();
        println!("NetEase sends: {:?}", raw.1.iter().map(|l| &l.text).collect::<Vec<_>>());
        for l in fetch(&t, 154.0, None).unwrap() {
            println!("shown: {} {:?}", l.from, l.lines.iter().map(|l| &l.text).take(3).collect::<Vec<_>>());
            assert!(!l.lines.iter().any(|l| l.text.contains("纯音乐")));
        }
    }

    #[test]
    fn notes_go_and_second_voices_move() {
        let l = clean(parse_lrc("[00:01.00][Verse 1: Common]\n[00:02.00]I'm on one (yeah)\n[00:04.00](Something like that)\n[00:06.00]Chorus\n[00:07.00]K/S: Throw your hands\n[00:09.00](Repeat 2x)"));
        assert_eq!(l.len(), 2, "{:?}", l.iter().map(|x| &x.text).collect::<Vec<_>>());
        assert_eq!(l[0].back[0].text.trim(), "yeah");
        // The line before has a second voice already, so it goes above the one after.
        assert!(l[1].text == "Throw your hands" && l[1].back_first && l[1].back.len() == 3);
    }
}
