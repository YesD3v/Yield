// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What Yield says in other languages. The English text is the key; texts a language doesn't have stay English.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::Mutex;

/// Code, name, texts.
pub const LANGUAGES: [(&str, &str, &str); 6] = [
    ("en", "English", "{}"),
    ("de", "Deutsch", include_str!("../languages/de.json")),
    ("es", "Español", include_str!("../languages/es.json")),
    ("fr", "Français", include_str!("../languages/fr.json")),
    ("it", "Italiano", include_str!("../languages/it.json")),
    ("pt", "Português (Brasil)", include_str!("../languages/pt.json")),
];

static WORDS: Mutex<Option<HashMap<&'static str, &'static str>>> = Mutex::new(None);

/// "windows" for whatever Windows speaks.
pub fn set(code: &str) {
    let code = if code == "windows" { crate::win::language() } else { code.to_string() };
    let file = LANGUAGES.iter().find(|l| l.0 == code).map_or("{}", |l| l.2).trim_start_matches('\u{feff}');
    let words: HashMap<String, String> = serde_json::from_str(file).unwrap_or_default();
    // Kept for good: a handful of these are ever loaded.
    let keep = |s: String| -> &'static str { Box::leak(s.replace("Yesify", "Yield").into_boxed_str()) };
    *WORDS.lock().unwrap() = Some(words.into_iter().map(|(k, v)| (keep(k), keep(v))).collect());
}

pub fn t(text: &str) -> &'static str {
    let mut words = WORDS.lock().unwrap();
    let words = words.get_or_insert_with(HashMap::new);
    if let Some(w) = words.get(text) {
        return w;
    }
    // The texts are Yesify's: in here they're about Yield. (Its name alone is meant, where that's all there is.)
    let name = if text == "Yesify" { text.to_string() } else { text.replace("Yesify", "Yield") };
    let found = words.get(name.as_str()).copied();
    let key: &'static str = Box::leak(text.to_string().into_boxed_str());
    let own = found.unwrap_or_else(|| if name == text { key } else { Box::leak(name.into_boxed_str()) });
    words.insert(key, own);
    own
}

/// With the things in their places: "{0}", "{1}"...
pub fn tf(text: &str, things: &[&dyn Display]) -> String {
    things.iter().enumerate().fold(t(text).to_string(), |s, (i, v)| s.replace(&format!("{{{i}}}"), &v.to_string()))
}
