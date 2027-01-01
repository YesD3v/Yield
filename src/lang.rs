// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What Yield says in other languages. The English text is the key; texts a language doesn't have stay English.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::Mutex;

/// Code, name, texts. (Static, not const: that would put all of them in the program once for each place they're used.)
pub static LANGUAGES: [(&str, &str, &str); 7] = [
    ("en", "English", "{}"),
    ("de", "Deutsch", include_str!("../languages/de.json")),
    ("es", "Español", include_str!("../languages/es.json")),
    ("fr", "Français", include_str!("../languages/fr.json")),
    ("it", "Italiano", include_str!("../languages/it.json")),
    ("pt", "Português (Brasil)", include_str!("../languages/pt.json")),
    ("ru", "Русский", include_str!("../languages/ru.json")),
];

static WORDS: Mutex<Option<HashMap<&'static str, &'static str>>> = Mutex::new(None);

static NOW: Mutex<String> = Mutex::new(String::new());

/// The language that's spoken: "de".
pub fn now() -> String {
    NOW.lock().unwrap().clone()
}

/// "windows" for whatever the system speaks.
pub fn set(code: &str) {
    let code = if code == "windows" { crate::win::language() } else { code.to_string() };
    *NOW.lock().unwrap() = code.clone();
    let file = LANGUAGES.iter().find(|l| l.0 == code).map_or("{}", |l| l.2).trim_start_matches('\u{feff}');
    let words: HashMap<String, String> = serde_json::from_str(file).unwrap_or_default();
    // Kept for good: a handful of these are ever loaded.
    let keep = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    *WORDS.lock().unwrap() = Some(words.into_iter().map(|(k, v)| (keep(k), keep(v))).collect());
}

/// Whatever the system has: its language, dark or light, its speakers.
pub const SAME: &str = here("Same as Windows", "Same as the system");

/// A text that names Windows, and what's said on Linux instead.
pub const fn here(windows: &'static str, linux: &'static str) -> &'static str {
    if cfg!(windows) { windows } else { linux }
}

pub fn t(text: &str) -> &'static str {
    let mut words = WORDS.lock().unwrap();
    let words = words.get_or_insert_with(HashMap::new);
    if let Some(w) = words.get(text) {
        return w;
    }
    let own: &'static str = Box::leak(text.to_string().into_boxed_str());
    words.insert(own, own);
    own
}

/// With the things in their places: "{0}", "{1}"... A language in which a word changes with the number before it says so:
/// "{0} {0:песня|песни|песен}" is for 1, for 2 and for 5 of them.
pub fn tf(text: &str, things: &[&dyn Display]) -> String {
    things.iter().enumerate().fold(t(text).to_string(), |s, (i, v)| fill(s, i, &v.to_string()))
}

fn fill(mut s: String, i: usize, v: &str) -> String {
    let forms = format!("{{{i}:");
    while let Some(at) = s.find(&forms) {
        let Some(end) = s[at..].find('}').map(|e| at + e) else { break };
        let word = s[at + forms.len()..end].split('|').nth(form(v)).unwrap_or("").to_string();
        s.replace_range(at..=end, &word);
    }
    s.replace(&format!("{{{i}}}"), v)
}

/// Which of the three forms goes with a number: 1 and 21 песня, 2 to 4 (and 1.5) песни, all others песен, "1.2M" too.
fn form(v: &str) -> usize {
    let v: String = v.trim_start_matches(['-', '−', '+']).chars().filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}')).collect();
    let Ok(n) = v.parse::<u64>() else { return if v.parse::<f64>().is_ok() { 1 } else { 2 } };
    match (n % 10, n % 100) {
        (_, 11..=14) => 2,
        (1, _) => 0,
        (2..=4, _) => 1,
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_change_with_the_number() {
        let say = |n: &str| fill("{0} {0:песня|песни|песен}".into(), 0, n);
        for (n, word) in [("1", "песня"), ("2", "песни"), ("4", "песни"), ("5", "песен"), ("0", "песен"), ("11", "песен"), ("12", "песен"), ("21", "песня"), ("22", "песни"), ("111", "песен"), ("1\u{202f}001", "песня"), ("1.5", "песни"), ("1.2M", "песен"), ("−3", "песни"), ("+1", "песня")] {
            assert_eq!(say(n), format!("{n} {word}"));
        }
        // A name with braces in it is left as it is, and a text without forms too.
        assert_eq!(fill("«{0}»: {1} {1:трек|трека|треков}".into(), 0, "{x: |"), "«{x: |»: {1} {1:трек|трека|треков}");
        assert_eq!(fill("{0} songs".into(), 0, "2"), "2 songs");
    }

    /// Whatever is put in, nothing of the forms is left to be seen.
    #[test]
    fn every_form_is_filled_in() {
        for (code, _, file) in LANGUAGES {
            let words: HashMap<String, String> = serde_json::from_str(file.trim_start_matches('\u{feff}')).unwrap();
            for (text, said) in words {
                let done = (0..4).fold(said, |s, i| fill(s, i, "7"));
                assert!(!done.contains(['{', '}', '|']), "{code}: {text}: {done}");
            }
        }
    }
}
