// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Pictures of the screens, without a window: for tests.

use crate::app::{self, App, Overlay, View};
use crate::gfx::{self, Gfx};
use crate::mini::{self, Mini};
use crate::screens::{self, Stage};
use crate::ui::Ui;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// Draws a screen without a window and saves it. `steps` is what to do first, one after the other.
pub fn shot(path: &str, w: u32, h: u32, scale: f32, steps: &[String]) {
    let mut app = App::new();
    let mut ui = Ui::new(Gfx::new().expect("graphics"));
    let mut stage = Stage::default();
    let mut frames = |app: &mut App, ui: &mut Ui, stage: &mut Stage, most: Duration| {
        let since = Instant::now();
        let mut quiet = 0;
        let mut last = None;
        while since.elapsed() < most && quiet < 45 {
            app.run_tasks();
            app.tick();
            ui.begin(w as f32 / scale, h as f32 / scale);
            last = Some(render(app, ui, stage, w, h, scale));
            let waits = app::RUNNING.load(Ordering::SeqCst) > 0 || app.images.pending > 0;
            quiet = if waits { 0 } else { quiet + 1 };
            std::thread::sleep(Duration::from_millis(12));
        }
        last
    };
    let mut last = frames(&mut app, &mut ui, &mut stage, Duration::from_secs(25));
    for s in steps {
        let (what, with) = s.split_once('=').unwrap_or((s, ""));
        match what {
            // In the middle of a movement, this many milliseconds after the step before.
            "soon" => {
                last = frames(&mut app, &mut ui, &mut stage, Duration::from_millis(with.parse().unwrap_or(60))).or(last);
                break;
            }
            "library" => app.go(View::Library),
            "explore" => app.go(View::Explore),
            "liked" => app.go(View::Liked),
            "artist" => app.go(View::NamedArtist(with.into())),
            "album" => {
                let (a, b) = with.split_once('|').unwrap_or((with, ""));
                app.go(View::Named(a.into(), b.into()));
            }
            "link" => {
                app.import.set(with);
                app.import();
            }
            "paste" => app.import.set(with),
            "alone" => app.pretend_alone(),
            "offline" => app.go(View::Downloads),
            "bare" => app.bare = true,
            "silent" => app.current = None,
            // Another song, without playing it.
            "song" => app.current = app.every_song().into_iter().find(|s| s.title.contains(with)),
            "find" => app.current = crate::ytm::search_songs(with).ok().and_then(|s| s.into_iter().next()),
            "new" => app.edit_playlist(None, vec![]),
            "edit" => {
                let id = app.playlists.iter().find(|p| p.name.contains(with)).map(|p| p.id.clone());
                app.edit_playlist(id, vec![]);
            }
            "account" => app.discord_account = Some(crate::discord::Account { name: "nelly".into(), picture: "https://cdn.discordapp.com/embed/avatars/5.png".into() }),
            "playlist" => {
                if let Some(p) = app.playlists.iter().find(|p| p.name.contains(with)).map(|p| p.id.clone()) {
                    app.go(View::Mine(p));
                }
            }
            "search" => {
                app.open_search();
                app.search.edit.set(with);
                app.search_changed();
            }
            // Somebody types "a|ab|abc" and stops for 0.45 s after each.
            "typing" => {
                app.open_search();
                for words in with.split('|') {
                    app.search.edit.set(words);
                    app.search_changed();
                    let since = Instant::now();
                    while since.elapsed() < Duration::from_millis(450) {
                        last = frames(&mut app, &mut ui, &mut stage, Duration::from_millis(30)).or(last);
                    }
                }
            }
            // A tab of the search: 0 is all, 2 artists, 3 albums, 4 playlists.
            "tab" => {
                app.search.filter = with.parse().unwrap_or(0);
                app.search_tab();
            }
            // Everything on its way to another device: "carry=asked", or any other of its steps.
            "carry" => app.carry_pretend(with),
            // Or for real: "data=send", "data=until,found", "data=save,C:/all.json"...
            "data" => match with.strip_prefix("until,") {
                Some(at) => {
                    let since = Instant::now();
                    while app.carry_at() != at && since.elapsed().as_secs() < 25 {
                        last = frames(&mut app, &mut ui, &mut stage, Duration::from_millis(60)).or(last);
                    }
                    println!("at {}", app.carry_at());
                }
                None => app.carry_press(with),
            },
            // Nobody answered for a part of it: "unanswered=3" is playlists.
            "unanswered" => app.search.silent[with.parse::<usize>().unwrap_or(3).min(3)] = Some(crate::net::Silent::Limited),
            "settings" => {
                app.overlay = Overlay::Settings;
                app.settings_page = if with.is_empty() { "you".into() } else { with.into() };
            }
            "cinema" => app.cinema = true,
            "tour" => (app.overlay, app.tour) = (Overlay::Welcome, {
                let (page, ahead) = with.split_once(',').unwrap_or((with, "0"));
                Some(crate::welcome::Tour::at(page.parse().unwrap_or(0), ahead.parse().unwrap_or(0.0)))
            }),
            "queue" => (app.set.show_queue, app.set.show_lyrics) = (true, false),
            "lyrics" => (app.set.show_queue, app.set.show_lyrics) = (false, true),
            "at" => app.seek(with.parse().unwrap_or(0.0)),
            "look" => {
                app.set.look = with.into();
                app.reload_look();
            }
            "light" => app.set.light_mode = "light".into(),
            // What's new, for somebody who had this version before.
            "news" => app.show_news(with),
            // What the window does once it's up.
            "started" => app.look_for_news(),
            "releases" => app.go(View::Releases),
            "scroll" => {
                // How far down the topmost thing under the mouse goes, at once.
                ui.turn_wheel(0.0, with.parse().unwrap_or(0.0));
            }
            "not" => {
                if let Some(i) = app.home.sections.iter().flat_map(|s| &s.items).find(|i| i.title == with).cloned() {
                    if let Some(app::Item::More(_, _, f)) = app.not_tile(&i) {
                        if let Some(app::Item::Do(_, _, act)) = f(&mut app).into_iter().next() {
                            act(&mut app);
                        }
                    }
                }
            }
            "review" => {
                let name = with.to_string();
                let songs = app.every_song().into_iter().filter(|s| s.spotify_id.is_some()).take(6).collect();
                app.check_songs(name, songs, false);
            }
            // Three songs of an import to go through; "yes" and "no" are its buttons.
            "doubts" => {
                let songs: Vec<_> = app.every_song().into_iter().filter(|s| s.duration > 0.0 && s.artist.contains(with)).take(3).collect();
                app.doubtful = songs.into_iter().enumerate().map(|(n, s)| {
                    let one = |i: usize, by: f64, end: &str, music| crate::yt::Candidate { id: format!("{n}{i}"), title: format!("{}{end}", s.title), artists: s.artist.clone(), duration: s.duration + by, explicit: s.is_explicit, music, image: crate::links::cover(&s) };
                    let choices = vec![one(0, 0.4, "", true), one(1, 23.0, " (Live)", false), one(2, -31.0, " (Radio Edit)", true), one(3, 2.6, " (Official Video)", false)];
                    app::Doubtful { why: format!("{} s longer", 23), pick: Some(format!("{n}{}", n % 2)), choices: choices.into_iter().take(4 - n).collect(), song: s, settled: false }
                }).collect();
                app.review_note = "3 of the 48 songs in “Late trains” may not be the right ones.".into();
                app.overlay = Overlay::Review;
            }
            // Listens to the first one found, without a sound, and says what the music and the sample do.
            "try" => {
                app.set_volume(0.0);
                let say = |app: &App, what: &str| println!("{what}: music {} at {:.1}, sample {:?} at {:.3}", app.player_on(), app.position(), app.sample.id, app.sample_at());
                if with == "on" {
                    app.toggle_play();
                    let since = Instant::now();
                    while (!app.player_on() || app.position() < 0.5) && since.elapsed().as_secs() < 20 {
                        app.run_tasks();
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    say(&app, "before");
                }
                if let Some(c) = app.wrong.choices.get(1).cloned() {
                    app.try_song(&c);
                    say(&app, "asked");
                    for _ in 0..400 {
                        app.run_tasks();
                        app.tick();
                        std::thread::sleep(Duration::from_millis(20));
                        if app.sample_at() > 0.0 && !app.sample.busy { break }
                    }
                    let at = app.sample_at();
                    std::thread::sleep(Duration::from_millis(1500));
                    say(&app, if app.sample_at() > at { "plays on" } else { "STUCK" });
                }
                last = frames(&mut app, &mut ui, &mut stage, Duration::from_millis(500)).or(last);
                if with == "on" {
                    app.overlay = Overlay::None;
                    app.tick();
                    std::thread::sleep(Duration::from_millis(400));
                    say(&app, "closed");
                }
            }
            // Made-up lines, with the words as sources may send them.
            "longlines" => {
                let word = |t: &str, a: f64, b: f64| crate::lyrics::Word { text: t.into(), start: a, end: b, row: false };
                let at = app.position();
                let line = |t: f64, words: Vec<crate::lyrics::Word>| crate::lyrics::Line { time: Some(t), end: t + 4.0, text: words.iter().map(|w| w.text.as_str()).collect::<String>(), words, word_timed: true, ..Default::default() };
                let front = "Paper boats are sailing over quiet rooftops tonight".split(' ').enumerate().map(|(i, w)| word(&if i > 0 { format!(" {w}") } else { w.into() }, at - 2.0 + i as f64 * 0.5, at - 1.5 + i as f64 * 0.5)).collect();
                let one = vec![word("Every lamp along the harbor hums a slow and silver tune", at + 4.0, at + 8.0)];
                let none = vec![word("\u{591c}\u{306e}\u{6d77}\u{306b}\u{6d6e}\u{304b}\u{3076}\u{7d19}\u{306e}\u{8239}\u{306f}\u{9759}\u{304b}\u{306a}\u{5c4b}\u{6839}\u{306e}\u{4e0a}\u{3092}\u{884c}\u{304f}", at + 8.0, at + 12.0)];
                app.lyrics = vec![crate::lyrics::Lyrics { from: "a test".into(), kind: 0, lines: crate::lyrics::ready(vec![line(at - 2.0, front), line(at + 4.0, one), line(at + 8.0, none)]) }];
                app.lyrics_pick = 0;
            }
            // Second voices, two in one line.
            // Read from right to left, some with foreign words in them; "ltr": none of that.
            "arabic" => {
                let all = ["يا قمر الليل، غني لي (مرة أخرى)", "نمشي معا على شاطئ البحر حتى يطلع الصباح", "say it again يا صديقي", "Good morning my friend", "في 2026 نرقص مع Yield طول الليل!"];
                app.lyrics = vec![crate::lyrics::Lyrics { from: "a test".into(), kind: 0, lines: crate::lyrics::ready(all.iter().enumerate().map(|(i, l)| {
                    let from = app.position() - 1.1 + 4.0 * i as f64;
                    let words: Vec<_> = l.split(' ').enumerate().map(|(k, w)| crate::lyrics::Word { text: format!("{w} "), start: from + 0.45 * k as f64, end: from + 0.45 * (k + 1) as f64, row: false }).collect();
                    crate::lyrics::Line { time: Some(from), text: l.to_string(), word_timed: true, end: from + 0.45 * words.len() as f64, words, translation: if with == "notes" { "What it means, in English".into() } else { String::new() }, ..Default::default() }
                }).collect()) }];
                (app.lyrics_busy, app.lyrics_sure, app.lyrics_pick) = (false, true, 0);
                app.lyrics_number += 1;
            }
            "voices" => {
                let at = app.position();
                let line = |t: f64, words: &str| crate::lyrics::Line { time: Some(t), end: t + 4.0, text: words.into(), words: vec![crate::lyrics::Word { text: words.into(), start: t, end: t + 4.0, row: false }], ..Default::default() };
                app.lyrics = vec![crate::lyrics::Lyrics { from: "a test".into(), kind: 1, lines: crate::lyrics::ready(vec![line(at - 2.0, "Leave a light on (leave it) (all night)"), line(at + 2.0, "(softly)(slowly) Row me over"), line(at + 6.0, "Home again (home)")]) }];
                app.lyrics_pick = 0;
            }
            // A break in the middle of made-up lines, `with` seconds into it.
            "break" => {
                let (at, into) = (app.position(), with.parse().unwrap_or(4.0));
                let line = |t: f64, end: f64, words: &str| crate::lyrics::Line { time: Some(t), end, text: words.into(), is_break: words.is_empty(), ..Default::default() };
                let (a, b) = (at - into, at - into + 8.0);
                app.lyrics = vec![crate::lyrics::Lyrics { from: "a test".into(), kind: 1, lines: crate::lyrics::ready(vec![line(a - 6.0, a - 3.0, "Lanterns over quiet water"), line(a, b, ""), line(b, b + 4.0, "Row until the morning finds us"), line(b + 4.0, b + 12.0, ""), line(b + 12.0, b + 16.0, "Hum it back to me")]) }];
                app.lyrics_pick = 0;
            }
            "yes" => app.review_out = Some(true),
            "no" => app.review_out = Some(false),
            // As many songs an import couldn't find as `with` says, and the window that goes through them.
            "missing" => app.missing = app.every_song().into_iter().filter(|s| s.duration > 0.0).take(with.parse().unwrap_or(3)).map(|track| app::Missing { track, from: "Late trains".into(), when: String::new() }).collect(),
            "fix" => app.fix_missing(with.parse().unwrap_or(0)),
            "others" => if let Some(s) = app.current.clone() { app.find_others(&s) },
            "coversize" => app.set.cinema_cover = with.parse().unwrap_or(75.0),
            "overlay" => app.overlay = if with == "review" { Overlay::Review } else { Overlay::Wrong },
            "move" => app.move_storage((with != "back").then(|| with.into())),
            "theme" => app.theme_edit = Some(app::ThemeEdit { main: [210.0, 0.7, 0.9], second: [280.0, 0.5, 0.3], ..Default::default() }),
            "sort" => app.library_filter = with.parse().unwrap_or(0),
            "pretend" => app.pretend = true,
            "busy" => { app.working(with); }
            "done" => app.done(with),
            "bad" => app.fail(with, "a test"),
            "update" => app.pretend_update(with),
            "panel" => (app.cinema_look, app.cinema_sound) = (true, with == "sound"),
            "sound" => app.sound_open = with != "off",
            "style" => {
                crate::sound::set_style(&mut app.set, with);
                app.apply_sound();
            }
            "orbit" => app.set.orbit = true,
            "closed" => (app.set.show_queue, app.set.show_lyrics) = (false, false),
            "words" => (app.lyrics, app.lyrics_busy, app.lyrics_sure) = (vec![], with == "late", with != "late"),
            "mix" => app.go(View::Mix(with.into())),
            "stats" => app.set.show_stats = true,
            "menu" => {
                if let Some(s) = app.current.clone() {
                    let items = app.song_menu(&s, None);
                    app.show_menu((300.0, 300.0), items);
                }
            }
            "wide" => app.set.sidebar_collapsed = false,
            // Any setting: "set=SidebarWidth:90".
            "set" => {
                let (name, value) = with.split_once(':').unwrap_or((with, "null"));
                let mut all = serde_json::to_value(&app.set).expect("settings");
                all[name] = serde_json::from_str(value).expect("json");
                app.set = serde_json::from_value(all).expect("settings");
            }
            // A set of icons of one's own, and files for its buttons: "icon=Home,C:/home.svg".
            "icons" => app.new_icon_set(),
            // Fonts: files to bring, one of the quick ones to be asked about, and to download.
            "font" => app.take_fonts(with.split(';').map(Into::into).collect()),
            "fontask" => app.font_ask = with.parse().ok(),
            // ai=1;3: these songs of the page (or of what was found) are made with AI.
            "ai" => {
                let from = if app.search.songs.is_empty() { if app.open.page.songs.is_empty() { app.every_song() } else { app.open.page.songs.clone() } } else { app.search.songs.clone() };
                with.split(';').filter_map(|n| from.get(n.parse::<usize>().ok()?)).for_each(|s| crate::ai::pretend(s));
                app.ai_found();
            }
            // aialbum=Name: all saved songs from it.
            "aialbum" => {
                app.every_song().iter().filter(|s| s.album == with).for_each(|s| crate::ai::pretend(s));
                app.ai_found();
            }
            // gone=Name: what the menu of this album or playlist in the Library does with it; gone=undo: what the notice offers.
            "gone" => {
                let all = crate::screens::library_items(&mut app, &mut stage);
                match all.iter().find(|i| i.title == with) {
                    Some(i) => app.leave_library(i),
                    None => app.notice.take().and_then(|n| n.click).into_iter().for_each(|c| c(&mut app)),
                }
                let albums: Vec<String> = crate::screens::library_items(&mut app, &mut stage).iter().filter(|i| i.group == 1).map(|i| format!("{} ({})", i.title, i.key.split(':').next().unwrap_or(""))).collect();
                println!("gone {with}: {albums:?}; hidden {:?}; {:?}", app.set.hidden_albums, app.notice.as_ref().map(|n| &n.text));
            }
            // verify=5: "Check for wrong songs" with that many of your songs.
            "verify" => {
                let songs = app.every_song().into_iter().filter(|s| s.spotify_id.is_some()).take(with.parse().unwrap_or(5)).collect();
                app.check_songs("Test".into(), songs, false);
            }
            "asked" => println!("asked {with}: {}", crate::net::asked().1),
            "said" => println!("said: {:?}", app.notice.as_ref().map(|n| &n.text)),
            // What plays of the open page: play=all, play=shuffle, or a double-click on this one. And what's on and coming then.
            "play" => {
                let songs = app.open.page.songs.clone();
                match with.parse::<usize>() {
                    Ok(n) => app.double_click(songs, n),
                    Err(_) => app.play_all(songs, with == "shuffle"),
                }
            }
            "shape" => app.pretend_shape(),
            // What's heard right now, and whether the song before still is.
            "heard" => {
                let loud = |p: &crate::audio::Player| p.heard().map_or(0.0, |(s, _)| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt());
                let now = app.current.as_ref().map_or(String::new(), |s| s.title.clone());
                let shape = app.current.as_ref().and_then(|s| app.shape(s)).map(|s| (s.from, s.to));
                println!("heard: {now} at {:.1}, {:.3}; before {:?}; shape {shape:?}; plays on {:?}, bass {}", app.position(), loud(&app.player), app.before.as_ref().filter(|b| b.loaded()).map(|b| (b.position(), loud(b))), app.output_called.as_ref().map(|o| &o.1), app.set.bass);
            }
            "month" => {
                let (part, secs) = with.split_once(',').unwrap_or((with, "9"));
                app.pretend_month(part.parse().unwrap_or(5), secs.parse().unwrap_or(9.0));
            }
            "poster" => app.save_month(&mut ui, with),
            "sync" => {
                app.pretend_sync(with);
                if with != "drive" {
                    (app.overlay, app.settings_page) = (Overlay::Settings, "sync".into());
                }
            }
            "try-sync" => app.sync_try(with),
            "check" => app.pretend_check(with == "bad"),
            "enqueue" => {
                let songs = app.open.page.songs.clone();
                app.queue(with.split(';').filter_map(|n| songs.get(n.parse::<usize>().ok()?).cloned()).collect(), true);
                if steps.iter().any(|s| s.starts_with("film=")) {
                    continue; // (they're seen on their way)
                }
            }
            "skip" => app.skip(true),
            "back" => app.previous(),
            "press" => app.toggle_play(),
            "tell" => {
                let made = |s: &crate::model::Song| format!("{}{}", s.title.chars().take(14).collect::<String>(), if crate::ai::says(s).is_some() { " [AI]" } else { "" });
                let coming = app.coming(usize::MAX);
                let ai = coming.iter().filter(|c| crate::ai::says(&c.0).is_some()).count();
                eprintln!("{with}: on: {} | next: {:?} | {} coming, {ai} of them AI | says: {}", app.current.as_ref().map_or("-".into(), made), coming.iter().take(4).map(|c| made(&c.0)).collect::<Vec<_>>(), coming.len(), app.notice.as_ref().map_or("", |n| &n.text));
            }
            "fontdrop" => app.drop_font(with),
            "fontget" => app.download_font(with.parse().unwrap_or(0)),
            "icon" => {
                let (button, path) = with.split_once(',').unwrap_or((with, ""));
                if let (Some(e), Some(b)) = (&mut app.icon_edit, crate::icon_sets::BUTTONS.iter().find(|b| b.0 == button)) {
                    e.button = b.0;
                }
                if !path.is_empty() {
                    app.take_icon(path.into());
                }
            }
            // A config from a file, and the one that would be exported now into one: "export=C:/night.json,Night".
            "import" => app.import_config(with.into()),
            "export" => {
                let (path, name) = with.split_once(',').unwrap_or((with, "Test"));
                app.export_config_as(name);
                app.actions.clear();
                app.write_config(path);
            }
            "key" => {
                if let Some(c) = crate::keys::Chord::parse(with) {
                    crate::keys::shortcut(&mut app, &mut ui, c);
                }
            }
            "escape" => { crate::keys::shortcut(&mut app, &mut ui, crate::keys::Chord { vk: 0x1B, ..Default::default() }); }
            "type" => ui.keys.extend(with.chars().map(|c| crate::ui::Press { key: crate::ui::Key::Char(c), ctrl: false, shift: false, alt: false })),
            "down" => ui.mouse_down(false),
            "up" => ui.mouse_up(),
            "mouse" => {
                let (x, y) = with.split_once(',').unwrap_or(("0", "0"));
                ui.mouse_move(x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0));
            }
            "click" => {
                ui.mouse_down(false);
                ui.mouse_up();
            }
            // This many seconds, whether anything moves or not.
            "watch" => {
                let since = Instant::now();
                while since.elapsed().as_secs_f64() < with.parse().unwrap_or(3.0) {
                    last = frames(&mut app, &mut ui, &mut stage, Duration::from_millis(60)).or(last);
                }
            }
            // Pictures of one place, one after the other, side by side: "film=x,y,w,h,count,ms,file.png".
            "film" => {
                let v: Vec<&str> = with.splitn(7, ',').collect();
                let n: Vec<f32> = v[..6].iter().map(|n| n.parse().unwrap_or(0.0)).collect();
                let (x, y, fw, fh) = ((n[0] * scale) as usize, (n[1] * scale) as usize, (n[2] * scale) as usize, (n[3] * scale) as usize);
                let count = n[4] as usize;
                let mut sheet = gfx::Pixels { data: vec![0; fw * count * fh * 4], w: (fw * count) as u32, h: fh as u32 };
                let since = Instant::now();
                for i in 0..count {
                    while since.elapsed().as_secs_f32() * 1000.0 < i as f32 * n[5] {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    app.run_tasks();
                    app.tick();
                    ui.begin(w as f32 / scale, h as f32 / scale);
                    let p = render(&mut app, &mut ui, &mut stage, w, h, scale);
                    for row in 0..fh {
                        let from = ((y + row) * w as usize + x) * 4;
                        let to = (row * fw * count + i * fw) * 4;
                        sheet.data[to..to + fw * 4].copy_from_slice(&p.data[from..from + fw * 4]);
                    }
                }
                gfx::save_png(&sheet, v[6]).expect("a film");
                continue;
            }
            "shuffle" => { app.toggle_shuffle(); continue; }
            "repeat" => { app.cycle_repeat(); continue; }
            "fetching" => { app.home_busy = with == "on"; continue; }
            // How long a picture takes to draw, over this many seconds (reading it back is in there too).
            "cost" => {
                let (since, mut n) = (Instant::now(), 0);
                while since.elapsed().as_secs_f64() < with.parse().unwrap_or(3.0) {
                    app.run_tasks();
                    app.tick();
                    ui.begin(w as f32 / scale, h as f32 / scale);
                    render(&mut app, &mut ui, &mut stage, w, h, scale);
                    n += 1;
                }
                println!("{:.2} ms a picture, {:.0} MB", since.elapsed().as_secs_f64() * 1000.0 / n as f64, crate::memory::private() as f64 / 1_048_576.0);
            }
            // The second click of a double one, held until "up".
            "twice" => ui.mouse_down(true),
            "right" => ui.right_click(),
            "wheel" => ui.turn_wheel(0.0, with.parse().unwrap_or(0.0)),
            _ => eprintln!("what's {what}?"),
        }
        if steps.last().is_some_and(|l| l.starts_with("soon=")) && std::ptr::eq(s, &steps[steps.len() - 2]) {
            continue;
        }
        last = frames(&mut app, &mut ui, &mut stage, Duration::from_secs(25)).or(last);
    }
    if let Some(p) = last {
        gfx::save_png(&p, path).expect("a picture");
    }
}

/// The miniplayer, as a picture: "basic", "lyrics" and "legacy" are its presets, "Name=json" is a setting, "over" and
/// "ghost" is the pointer on it. What's behind it is seen where it's clear.
pub fn shot_mini(path: &str, w: u32, h: u32, steps: &[String]) {
    let mut app = App::new();
    app.mini = true;
    app.pretend = steps.iter().any(|s| s == "pretend");
    for s in steps {
        match s.split_once('=') {
            Some((name, value)) => {
                let mut all = serde_json::to_value(&app.set).expect("settings");
                all[name] = serde_json::from_str(value).expect("json");
                app.set = serde_json::from_value(all).expect("settings");
            }
            None if s == "bare" => app.bare = true,
            None if ["basic", "lyrics", "legacy"].contains(&s.as_str()) => mini::preset(&mut app.set, s),
            None => {}
        }
    }
    let mut ui = Ui::new(Gfx::new().expect("graphics"));
    let has = |what: &str| steps.iter().any(|s| s == what);
    // Once on black and once on white: together they say how clear each point is.
    let plain = if has("black") { Some(0xFF000000) } else if has("white") { Some(0xFFFFFFFF) } else { None };
    let k = if plain.is_some() { 2.0 } else { 1.5 };
    let mut m = Mini::default();
    (m.over, m.ghost) = (has("over"), has("ghost"));
    let since = Instant::now();
    let mut quiet = 0;
    let mut last = None;
    while since.elapsed() < Duration::from_secs(20) && quiet < 60 {
        app.run_tasks();
        let (fw, fh) = (app.set.mini_width as f32, app.set.mini_height as f32 + m.want);
        m.room = m.want;
        ui.begin(fw, fh);
        let target = ui.g.shot_begin(w, h, k);
        let (tw, th) = (w as f32 / k, h as f32 / k);
        ui.g.fill_fade(gfx::rect(0.0, 0.0, tw, th), 0.0, (0.0, 0.0), (tw, th), &[(0.0, gfx::Color::hex(plain.unwrap_or(0xFF5B7FA6))), (0.5, gfx::Color::hex(plain.unwrap_or(0xFFD9C7B0))), (1.0, gfx::Color::hex(plain.unwrap_or(0xFF3C5A44)))]);
        ui.g.push_move(gfx::moved(((tw - fw) / 2.0).round(), ((th - fh) / 2.0).round()));
        mini::draw(&mut app, &mut ui, &mut m);
        ui.g.pop_move();
        ui.end();
        last = Some(ui.g.shot_end(target, w, h));
        quiet = if app::RUNNING.load(Ordering::SeqCst) > 0 || app.images.pending > 0 { 0 } else { quiet + 1 };
        std::thread::sleep(Duration::from_millis(12));
    }
    if let Some(p) = last {
        gfx::save_png(&p, path).expect("a picture");
    }
}

fn render(app: &mut App, ui: &mut Ui, stage: &mut Stage, w: u32, h: u32, scale: f32) -> gfx::Pixels {
    let target = ui.g.shot_begin(w, h, scale);
    screens::draw(app, ui, stage);
    ui.end();
    ui.g.shot_end(target, w, h)
}
