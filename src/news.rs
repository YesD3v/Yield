// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! What's new: a small window that opens by itself, once, when Yield starts for the first time after an update. What it
//! says is in here, so it's there however the new version came (its own updater, a package, a file somebody downloaded).

use crate::app::{App, Overlay};
use crate::gfx::*;
use crate::lang::{t, tf};
use crate::ui::{Ui, id};
use crate::update::{VERSION, newer};

/// What a version brought, in a few words each. Every release gets one, on top.
struct News {
    version: &'static str,
    added: &'static [&'static str],
    changes: &'static [&'static str],
    fixed: &'static [&'static str],
}

const ALL: [News; 14] = [
    News {
        version: "2027.1.2.3",
        added: &[],
        changes: &["When YouTube refuses, Yield asks it far less, and tries again by itself", "A playlist goes on by itself with songs Yield knows already"],
        fixed: &[],
    },
    News {
        version: "2027.1.2.2",
        added: &[],
        changes: &["If you like Yield, you can support me on Patreon now, in Settings under About. Yield stays free for everybody"],
        fixed: &[],
    },
    News {
        version: "2027.1.2",
        added: &[],
        changes: &["Yield asks YouTube far less, while you type and after an import, so it keeps answering"],
        fixed: &["Albums can be removed from your library, also the ones that are only there because of your songs", "An album you removed no longer comes back after a restart"],
    },
    News {
        version: "2027.1.1",
        added: &[
            "Device Sync: your library, your look and a remote control, straight between your devices", "Recommendations learn from what you skip, and only on your device",
            "Crossfade: the next song fades in while the last one fades out", "A waveform progress bar that shows where a song is loud",
            "A separate equalizer for each pair of headphones and speakers", "Your month as a short show, with a picture to share, in Settings under You",
            "Check for problems in Settings tries everything Yield needs, and says what helps", "Songs fly into the queue when you add them",
            "Choose which buttons are at the bottom right, and in which order",
            "Liquid Glass Slop, a second config from me, in Settings and in the welcome tour",
        ],
        changes: &["The play button without its circle on Liquid Glass, or with it, as you like", "YesDev's config is up to date"],
        fixed: &["Translated lyrics are at the right line in songs that start with a break"],
    },
    News {
        version: "2026.12.31",
        added: &[
            "An equalizer with ten bands, up to 20 dB, and the music moving behind them", "A bass booster, and ten effects like Underwater and Next door",
            "Liquid Glass with thick, lit rims, and settings for frost, depth and light", "Choose which colors come from the cover", "The cover can turn in 3D behind Liquid Glass and behind Cinema", "Your own proxy, for YouTube or for everything, in Settings and in the tour", "Lossless: your own FLAC, ALAC or WAV plays instead of the stream", "Take everything to another device over the Wi-Fi, or keep it in a file", "Yield speaks Russian now",
        ],
        changes: &["Previews next to the settings, and a list to jump between a page's sections", "Settings have clearer names, in a smaller window", "Shuffle, repeat and refresh move along their own lines", "Yield rests while other windows cover it", "Alt+Tab works in full screen: Yield stays behind the other window"],
        fixed: &["Far fewer questions to YouTube, and songs go on by themselves after it refused", "Songs no longer stand still at 0:00 on some speakers and headphones", "Home fills up without songs from Spotify, too", "Arabic and Hebrew lyrics are in the right order", "Covers show up right away in the miniplayer and in the tray's menu", "Lyrics over a video are white in Halftone, too", "Playlists shared from Deezer's app open again", "Search says when YouTube limits you, instead of “Nothing found”", "In Cinema the song only moves once it's certain that it has no lyrics"],
    },
    News { version: "2026.12.28.2", added: &[], changes: &["With “Hide AI music” on, AI songs in your library are gray and don't play"], fixed: &["AI songs are found much sooner in what you search for or open"] },
    News {
        version: "2026.12.28",
        added: &["AI music stays out of Search, Explore, Home, mixes and radio, if you want", "An AI tag for songs in your playlists, albums and library"],
        changes: &[],
        fixed: &[],
    },
    News {
        version: "2026.12.27.3",
        added: &[],
        changes: &["Needs much less memory, with your own fonts too", "Less work for your processor while music plays"],
        fixed: &["Songs play again where YouTube refused them (error 403)"],
    },
    News {
        version: "2026.12.27.2",
        added: &["Fonts: bring your own, or download one with a click", "A font, size and thickness for every kind of text"],
        changes: &["YesDev's config is up to date"],
        fixed: &[],
    },
    News {
        version: "2026.12.27",
        added: &["Live previews for covers, icons, lyrics and more", "Automatic colors that go with your theme", "Go through songs an import couldn't find in one go"],
        changes: &["Settings unfold smoothly", "Accounts of other services can't be linked anymore"],
        fixed: &["“Now playing” in the queue isn't faded anymore", "Your Discord picture is round", "Artists whose picture was only black have a real one"],
    },
    News {
        version: "2026.12.26",
        added: &["YesDev's config in the welcome tour, with a preview", "Icons, logo, sidebar and player in the tour"],
        changes: &["Feedback has its own page in the tour"],
        fixed: &[],
    },
    News {
        version: "2026.12.25.5",
        added: &["Feedback page for your ideas and bugs", "This window, after every update"],
        changes: &["The website is now yesdev.net/yield"],
        fixed: &[],
    },
    News { version: "2026.12.25.4", added: &[], changes: &[], fixed: &["Player buttons move again when you press them"] },
    News {
        version: "2026.12.25.3",
        added: &["Player bar customization", "Configs: save your settings and share them", "Music videos behind Cinema"],
        changes: &["Search bars and badges match your theme"],
        fixed: &["The note on songs without a cover is smooth"],
    },
];

/// Everything that came after `was`, up to this version: added, changes, fixed. (Who had one from before there was this
/// window has no `was`, and gets all of it.)
fn since(was: &str, now: &str) -> [Vec<&'static str>; 3] {
    let mut all = [vec![], vec![], vec![]];
    for n in ALL.iter().filter(|n| newer(n.version, was) && !newer(n.version, now)) {
        for (to, from) in all.iter_mut().zip([n.added, n.changes, n.fixed]) {
            to.extend(from);
        }
    }
    all
}

impl App {
    /// Called once the window is up: is this another version than last time?
    pub fn look_for_news(&mut self) {
        if self.set.last_version == VERSION {
            return;
        }
        let was = std::mem::replace(&mut self.set.last_version, VERSION.into());
        self.save_settings();
        // (On a first start nothing is new, everything is. And nothing else that's open is interrupted.)
        if self.tour.is_none() && self.overlay == Overlay::None {
            self.show_news(&was);
        }
    }

    pub fn show_news(&mut self, was: &str) {
        self.news = since(was, VERSION);
        if self.news.iter().any(|n| !n.is_empty()) {
            (self.menu, self.cinema, self.overlay) = (None, false, Overlay::News);
        }
    }
}

const TITLE: f32 = 23.0;
const LINE: f32 = 14.0;

/// Like Settings, it opens over the blurred app. The banner, then what's new, as high as that is.
pub fn draw(app: &mut App, ui: &mut Ui) {
    let p = ui.p;
    let colors = if p.light { [0xFF12833B, 0xFFA66A00, 0xFFD12F2F] } else { [0xFF4ADE80, 0xFFFACC15, 0xFFFF6B6B] };
    let parts: Vec<(&str, Color, Vec<&str>)> = ["Added", "Changes", "Fixed"].iter().zip(colors).zip(&app.news).filter(|(_, n)| !n.is_empty()).map(|((name, c), n)| (t(name), Color::hex(c), n.iter().map(|s| t(s)).collect())).collect();
    let (face, words) = (Font { stretch: 1.3, ..Font::heading(TITLE) }, Font::new(LINE, 500).wrap(0));
    let wide = 460f32.min(ui.w - 48.0);
    let (edge, banner, foot) = (10.0, 158.0, 36.0 + 2.0 * 18.0);
    let (inner, text) = (wide - 2.0 * 28.0, wide - 2.0 * 28.0 - 19.0);
    let mut tall = 22.0;
    for (_, _, lines) in &parts {
        tall += 34.0 + lines.iter().map(|l| ui.g.measure(l, &words, text).1.max(18.0) + 7.0).sum::<f32>() + 13.0;
    }
    tall -= 9.0;
    let high = (edge + banner + tall + foot).min(ui.h - 92.0);
    let r = rect(0.0, 6.0, ui.w, ui.h).center(wide, high);
    crate::overlays::card(ui, r);

    let b = rect(r.x + edge, r.y + edge, wide - 2.0 * edge, banner);
    crate::settings::all_over(ui, b, 12.0, 0.27);
    let white = |a: f32| Color::rgb(1.0, 1.0, 1.0).alpha(a);
    ui.g.text("Yield", rect(b.x + 20.0, b.bottom() - 82.0, b.w - 40.0, 50.0), &Font { stretch: 1.3, ..Font::heading(36.0) }.of(Text::Fixed), white(1.0));
    ui.g.text(&tf("What's new in {0}", &[&VERSION]), rect(b.x + 21.0, b.bottom() - 35.0, b.w - 42.0, 20.0), &Font::new(13.5, 600), white(0.72));

    let view = rect(r.x, b.bottom(), wide, r.bottom() - foot - b.bottom());
    let sid = Ui::scroll_id("news", false);
    let off = ui.scroll(sid, view, tall);
    ui.fade(sid, view);
    ui.clip(view);
    let x = r.x + 28.0;
    let mut y = view.y + 22.0 - off;
    for (name, c, lines) in &parts {
        ui.g.text(name, rect(x - 1.0, y - 4.0, inner, 32.0), &face, *c);
        y += 34.0;
        for l in lines {
            ui.g.circle(x + 4.0, y + 9.5, 2.6, *c);
            y += ui.g.text(l, rect(x + 19.0, y, text, 200.0), &words, p.text).1.max(18.0) + 7.0;
        }
        y += 13.0;
    }
    ui.unclip();
    ui.unfade();
    ui.scrollbar(sid, view);

    let y = r.bottom() - 18.0 - 36.0;
    let (say, on) = (t("Give feedback"), t("Got it"));
    let (sw, ow) = (ui.pill_width(say, false).max(112.0), ui.pill_width(on, false).max(112.0));
    if ui.pill(id("news feedback"), say, None, rect(r.right() - 24.0 - ow - 8.0 - sw, y, sw, 36.0), false) {
        crate::win::open(crate::welcome::FEEDBACK);
    }
    if ui.pill(id("news on"), on, None, rect(r.right() - 24.0 - ow, y, ow, 36.0), true) {
        app.overlay = Overlay::None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_is_on_top() {
        assert!(ALL.windows(2).all(|w| newer(w[0].version, w[1].version)));
        assert!(ALL.iter().all(|n| n.added.len() + n.changes.len() + n.fixed.len() > 0));
    }

    /// (Only a build that's stamped with its version, for a release, has to have some.)
    #[test]
    fn a_release_says_what_is_new() {
        if let Some(v) = option_env!("YIELD_VERSION") {
            assert_eq!(ALL[0].version, v, "src/news.rs has nothing about this version");
        }
    }

    #[test]
    fn only_what_came_since() {
        let count = |was: &str, now: &str| since(was, now).map(|n| n.len());
        assert_eq!(count("2026.12.25.4", "2026.12.25.5"), [2, 1, 0]);
        assert_eq!(count("", "2026.12.25.5"), [5, 2, 2]);
        assert_eq!(count("2026.12.25.5", "2026.12.25.5"), [0, 0, 0]);
        assert_eq!(count("2026.12.25.5", "2026.12.25.4"), [0, 0, 0]); // back to an older one
        assert_eq!(count("2026.12.24", "2026.12.25.3"), [3, 1, 1]);
    }
}
