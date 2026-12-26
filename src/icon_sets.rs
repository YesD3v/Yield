// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The icons of the sidebar's buttons: sets that come with Yield, and people's own, put together from those, from Yield's
//! other icons, and from files of theirs.

use crate::app::{App, spawn};
use crate::gfx::*;
use crate::icons::{self, Icon, Part};
use crate::lang::t;
use crate::look::{self, Palette};
use crate::store::DATA;
use crate::ui::Ui;
use crate::{gfx, svg};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

/// The buttons with icons that can be changed, and what they're called: the sidebar's, then the ones next to the player.
pub const BUTTONS: [(&str, &str); 11] = [
    ("Fold", "Open and close"), ("Home", "Home"), ("Library", "Library"), ("Explore", "Explore"), ("Search", "Search"), ("Settings", "Settings"),
    ("Lyrics", "Lyrics"), ("Queue", "Queue"), ("Cinema", "Cinema"), ("Mini", "Miniplayer"), ("Sound", "Sound"),
];
/// How many of them are the sidebar's.
pub const SIDE: usize = 6;

/// How the icons in one place look: the sidebar's, or the ones next to the player.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct IconLook {
    /// How big and how thick they are, in percent.
    pub size: f64,
    pub weight: f64,
    /// "flat", or a "fade" from the first to the last.
    pub fill: String,
    /// "" is what the look has, "dynamic1" and "dynamic2" are the cover's (see `look::picked`).
    pub color: String,
    pub fade_to: String,
    /// The one that's open, and what's behind it.
    pub on: String,
    pub back: String,
}

impl Default for IconLook {
    fn default() -> Self {
        IconLook { size: 100.0, weight: 100.0, fill: "flat".into(), color: String::new(), fade_to: String::new(), on: String::new(), back: String::new() }
    }
}

/// The colors of a place's icons, from the first to the last.
pub struct Inks {
    from: Color,
    to: Color,
    /// What's brighter than those, for under the pointer.
    over: Option<Color>,
    text: Color,
    on: Color,
    back: Color,
}

/// The colors of one: as it is, under the pointer, when it's open, and what's behind it then.
#[derive(Clone, Copy)]
pub struct Tone {
    pub rest: Color,
    pub over: Color,
    pub on: Color,
    pub back: Color,
}

impl Inks {
    /// `cover` is the cover's colors (see `Ui::cover`).
    pub fn of(look: &IconLook, p: &Palette, cover: &[Color; 2]) -> Inks {
        let from = look::picked(&look.color, p.subtle, cover);
        let to = if look.fill == "fade" { look::picked(&look.fade_to, from.fade(FAINT), cover) } else { from };
        Inks {
            from,
            to,
            over: (look::untouched(&look.color) && look.fill != "fade").then_some(p.text),
            text: p.text.alpha(1.0),
            on: look::picked(&look.on, p.accent, cover),
            back: look::picked(&look.back, p.selected, &behind(cover)),
        }
    }

    /// `n` is which one of `all` it is.
    pub fn at(&self, n: usize, all: usize) -> Tone {
        let rest = self.from.mix(self.to, (n as f32 / all.saturating_sub(1).max(1) as f32).min(1.0));
        Tone { rest, over: self.over.unwrap_or(rest.mix(self.text, 0.35)), on: self.on, back: self.back }
    }
}

/// The cover's colors for what's behind an icon.
pub fn behind(cover: &[Color; 2]) -> [Color; 2] {
    cover.map(|c| c.alpha(0.2))
}

/// What's left of a color at the end of a fade into nothing: the last button still has to be found.
pub const FAINT: f32 = 0.35;

/// How an icon is drawn.
#[derive(Clone, Copy)]
pub enum Look {
    /// Like all of Yield's icons.
    Icon(&'static Icon),
    Parts(&'static [Part]),
    /// Squares, always whole points of the screen: rows of "#" and ".".
    Squares(&'static [&'static str]),
    /// A picture of somebody's: which one of theirs, and whether it keeps its colors.
    Own(&'static str, bool),
}

/// A set somebody made. Each button's icon is written as "pixels/Home", "yield/heart" or "own/1f3a.svg".
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct IconSet {
    pub id: String,
    pub name: String,
    pub icons: HashMap<String, String>,
    /// Icons of theirs that have colors are shown in one like the others.
    pub plain: bool,
}

/// An icon somebody brought, kept in the folder "icons" with the rest of the data.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct OwnIcon {
    pub file: String,
    pub name: String,
    pub colorful: bool,
    /// A picture without anything clear in it: shown as a small tile.
    pub full: bool,
}

/// The set that's being changed, and which button's icon.
pub struct IconEdit {
    pub set: String,
    pub button: &'static str,
    pub name: crate::ui::Edit,
    /// It has just been opened: the page goes there.
    pub fresh: bool,
}

// ---------------------------------------------------------------- the ones that come with Yield

pub struct Set {
    pub id: &'static str,
    pub name: &'static str,
    looks: [Look; 11],
}

const fn fill(path: &'static str) -> Part {
    Part { path, pen: 0.0, round: true, winding: false, color: None, solid: 1.0, cut: false }
}
const fn tint(path: &'static str) -> Part {
    Part { solid: 0.3, ..fill(path) }
}
const fn line(path: &'static str, pen: f32) -> Part {
    Part { pen, ..fill(path) }
}
const fn faint(path: &'static str, pen: f32) -> Part {
    Part { solid: 0.4, ..line(path, pen) }
}
const fn sharp(path: &'static str, pen: f32) -> Part {
    Part { pen, round: false, ..fill(path) }
}

const GEAR: &str = "M10.21,5.54 L10.48,3.13 L13.52,3.13 L13.79,5.54 L15.30,6.17 L17.20,4.65 L19.35,6.80 L17.83,8.70 L18.46,10.21 L20.87,10.48 L20.87,13.52 L18.46,13.79 L17.83,15.30 L19.35,17.20 L17.20,19.35 L15.30,17.83 L13.79,18.46 L13.52,20.87 L10.48,20.87 L10.21,18.46 L8.70,17.83 L6.80,19.35 L4.65,17.20 L6.17,15.30 L5.54,13.79 L3.13,13.52 L3.13,10.48 L5.54,10.21 L6.17,8.70 L4.65,6.80 L6.80,4.65 L8.70,6.17 Z";
/// The same, a little larger as it has no line around it, and with its hole.
const GEAR_FULL: &str = "M10.08,5.06 L10.37,2.46 L13.63,2.46 L13.92,5.06 L15.55,5.73 L17.59,4.10 L19.90,6.41 L18.27,8.45 L18.94,10.08 L21.54,10.37 L21.54,13.63 L18.94,13.92 L18.27,15.55 L19.90,17.59 L17.59,19.90 L15.55,18.27 L13.92,18.94 L13.63,21.54 L10.37,21.54 L10.08,18.94 L8.45,18.27 L6.41,19.90 L4.10,17.59 L5.73,15.55 L5.06,13.92 L2.46,13.63 L2.46,10.37 L5.06,10.08 L5.73,8.45 L4.10,6.41 L6.41,4.10 L8.45,5.73 Z M8.6,12 A3.4,3.4 0 1 0 15.4,12 A3.4,3.4 0 1 0 8.6,12 Z";
const DISC: &str = "M3.5,12 A8.5,8.5 0 1 0 20.5,12 A8.5,8.5 0 1 0 3.5,12 Z";
const THIN: f32 = 1.45;

pub static SETS: [Set; 7] = [
    Set { id: "yield", name: "Yield", looks: [Look::Icon(&icons::SIDEBAR), Look::Icon(&icons::HOME), Look::Icon(&icons::LIBRARY), Look::Icon(&icons::GLOBE), Look::Icon(&icons::SEARCH), Look::Icon(&icons::SETTINGS), Look::Icon(&icons::LYRICS), Look::Icon(&icons::QUEUE), Look::Icon(&icons::CINEMA), Look::Icon(&icons::MINI), Look::Icon(&icons::EQUALIZER)] },
    Set { id: "solid", name: "Solid", looks: [
        Look::Parts(&[fill("M6,4.2 H18 A3.5,3.5 0 0 1 21.5,7.7 V16.3 A3.5,3.5 0 0 1 18,19.8 H6 A3.5,3.5 0 0 1 2.5,16.3 V7.7 A3.5,3.5 0 0 1 6,4.2 Z M11,6.6 V17.4 H18 A1.1,1.1 0 0 0 19.1,16.3 V7.7 A1.1,1.1 0 0 0 18,6.6 Z")]),
        Look::Parts(&[fill("M10.6,3.2 A2.2,2.2 0 0 1 13.4,3.2 L20.3,8.9 A2.6,2.6 0 0 1 21.2,10.9 V18.5 A2.5,2.5 0 0 1 18.7,21 H15.1 V15.9 A1.6,1.6 0 0 0 13.5,14.3 H10.5 A1.6,1.6 0 0 0 8.9,15.9 V21 H5.3 A2.5,2.5 0 0 1 2.8,18.5 V10.9 A2.6,2.6 0 0 1 3.7,8.9 Z")]),
        Look::Parts(&[
            fill("M4,3.8 H5.8 A1.3,1.3 0 0 1 7.1,5.1 V18.9 A1.3,1.3 0 0 1 5.8,20.2 H4 A1.3,1.3 0 0 1 2.7,18.9 V5.1 A1.3,1.3 0 0 1 4,3.8 Z M10,3.8 H11.8 A1.3,1.3 0 0 1 13.1,5.1 V18.9 A1.3,1.3 0 0 1 11.8,20.2 H10 A1.3,1.3 0 0 1 8.7,18.9 V5.1 A1.3,1.3 0 0 1 10,3.8 Z"),
            fill("M14.92,4.57 L16.65,4.07 A1.3,1.3 0 0 1 18.26,4.96 L22.07,18.23 A1.3,1.3 0 0 1 21.18,19.83 L19.45,20.33 A1.3,1.3 0 0 1 17.84,19.44 L14.03,6.17 A1.3,1.3 0 0 1 14.92,4.57 Z"),
        ]),
        Look::Parts(&[fill("M2.6,12 A9.4,9.4 0 1 0 21.4,12 A9.4,9.4 0 1 0 2.6,12 Z M16.9,7.1 L14,14 L7.1,16.9 L10,10 Z")]),
        Look::Parts(&[fill("M2.8,10.3 A7.5,7.5 0 1 0 17.8,10.3 A7.5,7.5 0 1 0 2.8,10.3 Z M6.9,10.3 A3.4,3.4 0 1 0 13.7,10.3 A3.4,3.4 0 1 0 6.9,10.3 Z"), line("M16,16 L19.7,19.7", 3.6)]),
        Look::Parts(&[fill(GEAR_FULL)]),
        Look::Parts(&[fill("M6,3.8 H18 A3.2,3.2 0 0 1 21.2,7 V14.3 A3.2,3.2 0 0 1 18,17.5 H12.8 L8.6,20.9 A0.95,0.95 0 0 1 7,20.2 V17.5 H6 A3.2,3.2 0 0 1 2.8,14.3 V7 A3.2,3.2 0 0 1 6,3.8 Z M8,7.3 H16 A1.15,1.15 0 0 1 16,9.6 H8 A1.15,1.15 0 0 1 8,7.3 Z M8,11.5 H13 A1.15,1.15 0 0 1 13,13.8 H8 A1.15,1.15 0 0 1 8,11.5 Z")]),
        Look::Parts(&[line("M4.6,5.4 H19.4 M4.6,11 H19.4 M4.6,16.8 H10.2", 3.0), fill("M14,14.6 C14,13.6 15,13 15.9,13.5 L21,16.6 C21.8,17.1 21.8,18.2 21,18.7 L15.9,21.8 C15,22.3 14,21.7 14,20.7 Z")]),
        Look::Parts(&[fill("M5,4 H19 A3.2,3.2 0 0 1 22.2,7.2 V14.8 A3.2,3.2 0 0 1 19,18 H5 A3.2,3.2 0 0 1 1.8,14.8 V7.2 A3.2,3.2 0 0 1 5,4 Z M9.8,8.3 C9.8,7.5 10.6,7.1 11.3,7.5 L15.4,10.1 C16,10.5 16,11.5 15.4,11.9 L11.3,14.5 C10.6,14.9 9.8,14.5 9.8,13.7 Z"), line("M8.4,21 H15.6", 2.5)]),
        Look::Parts(&[fill("M5,4.2 H19 A3.2,3.2 0 0 1 22.2,7.4 V16.6 A3.2,3.2 0 0 1 19,19.8 H5 A3.2,3.2 0 0 1 1.8,16.6 V7.4 A3.2,3.2 0 0 1 5,4.2 Z M12.6,11 H17.6 A1.4,1.4 0 0 1 19,12.4 V15.2 A1.4,1.4 0 0 1 17.6,16.6 H12.6 A1.4,1.4 0 0 1 11.2,15.2 V12.4 A1.4,1.4 0 0 1 12.6,11 Z")]),
        Look::Parts(&[line("M6,4.2 V19.8 M12,4.2 V19.8 M18,4.2 V19.8", 2.6), fill("M2.8,9 A3.2,3.2 0 1 0 9.2,9 A3.2,3.2 0 1 0 2.8,9 Z M8.8,15 A3.2,3.2 0 1 0 15.2,15 A3.2,3.2 0 1 0 8.8,15 Z M14.8,8 A3.2,3.2 0 1 0 21.2,8 A3.2,3.2 0 1 0 14.8,8 Z")]),
    ] },
    Set { id: "thin", name: "Thin", looks: [
        Look::Parts(&[line(icons::SIDEBAR.stroke, THIN)]),
        Look::Parts(&[line("M4,10.4 L12,4 L20,10.4 V18.5 A2,2 0 0 1 18,20.5 H6 A2,2 0 0 1 4,18.5 Z M9.2,16.6 H14.8", THIN)]),
        Look::Parts(&[line("M5,4.5 V19.5 M9.5,4.5 V19.5 M14,5.5 L18.5,19", THIN)]),
        Look::Parts(&[line(icons::GLOBE.stroke, THIN)]),
        Look::Parts(&[line("M3.8,10.5 A6.7,6.7 0 1 0 17.2,10.5 A6.7,6.7 0 1 0 3.8,10.5 Z M15.4,15.4 L20.4,20.4", THIN)]),
        Look::Parts(&[line(icons::SETTINGS.stroke, THIN)]),
        Look::Parts(&[line(icons::LYRICS.stroke, THIN)]),
        Look::Parts(&[line(icons::QUEUE.stroke, THIN), line(icons::QUEUE.fill, THIN)]),
        Look::Parts(&[line(icons::CINEMA.stroke, THIN), line(icons::CINEMA.fill, 1.2)]),
        Look::Parts(&[line(icons::MINI.stroke, THIN), line(icons::MINI.fill, 1.2)]),
        Look::Parts(&[line("M6,4 V6.7 M6,11.3 V20 M12,4 V12.7 M12,17.3 V20 M18,4 V5.7 M18,10.3 V20 M3.7,9 A2.3,2.3 0 1 0 8.3,9 A2.3,2.3 0 1 0 3.7,9 Z M9.7,15 A2.3,2.3 0 1 0 14.3,15 A2.3,2.3 0 1 0 9.7,15 Z M15.7,8 A2.3,2.3 0 1 0 20.3,8 A2.3,2.3 0 1 0 15.7,8 Z", THIN)]),
    ] },
    Set { id: "twotone", name: "Two-tone", looks: [
        Look::Parts(&[tint("M9.2,4.5 H18.3 A3.2,3.2 0 0 1 21.5,7.7 V16.3 A3.2,3.2 0 0 1 18.3,19.5 H9.2 Z"), line(icons::SIDEBAR.stroke, 2.1)]),
        Look::Parts(&[tint("M4,10.4 L12,4 L20,10.4 V18.5 A2,2 0 0 1 18,20.5 H6 A2,2 0 0 1 4,18.5 Z"), line(icons::HOME.stroke, 2.1)]),
        Look::Parts(&[tint("M4,4 H10.5 V20 H4 Z M13.6,5.6 L18.2,4.2 L22.4,18 L18.5,19.4 Z"), line(icons::LIBRARY.stroke, 2.3)]),
        Look::Parts(&[tint(DISC), line(DISC, 2.1), fill("M16.4,7.6 L13.7,13.7 L7.6,16.4 L10.3,10.3 Z")]),
        Look::Parts(&[tint("M4,10.5 A6.5,6.5 0 1 0 17,10.5 A6.5,6.5 0 1 0 4,10.5 Z"), line(icons::SEARCH.stroke, 2.2)]),
        Look::Parts(&[tint(GEAR), line(icons::SETTINGS.stroke, 1.9)]),
        Look::Parts(&[tint("M6,4.5 H18 A2.5,2.5 0 0 1 20.5,7 V14.5 A2.5,2.5 0 0 1 18,17 H12.5 L8,20.5 V17 H6 A2.5,2.5 0 0 1 3.5,14.5 V7 A2.5,2.5 0 0 1 6,4.5 Z"), line(icons::LYRICS.stroke, 2.1)]),
        Look::Parts(&[faint("M4,11.5 H17 M4,17 H11", 2.4), line("M4,6 H17", 2.4), fill(icons::QUEUE.fill)]),
        Look::Parts(&[tint("M5,5 H19 A2.5,2.5 0 0 1 21.5,7.5 V15.5 A2.5,2.5 0 0 1 19,18 H5 A2.5,2.5 0 0 1 2.5,15.5 V7.5 A2.5,2.5 0 0 1 5,5 Z"), line(icons::CINEMA.stroke, 2.1), fill(icons::CINEMA.fill)]),
        Look::Parts(&[tint("M5,5 H19 A2.5,2.5 0 0 1 21.5,7.5 V16.5 A2.5,2.5 0 0 1 19,19 H5 A2.5,2.5 0 0 1 2.5,16.5 V7.5 A2.5,2.5 0 0 1 5,5 Z"), line(icons::MINI.stroke, 2.1), fill(icons::MINI.fill)]),
        Look::Parts(&[faint("M6,4 V20 M12,4 V20 M18,4 V20", 2.4), fill(icons::EQUALIZER.fill)]),
    ] },
    Set { id: "sharp", name: "Sharp", looks: [
        Look::Parts(&[sharp("M3.2,5 H20.8 V19 H3.2 Z M9.4,5 V19", 2.3)]),
        Look::Parts(&[sharp("M4,10.3 L12,4.2 L20,10.3 V20 H14.8 V13.8 H9.2 V20 H4 Z", 2.3)]),
        Look::Parts(&[sharp("M4.6,3.8 V20.2 M9.4,3.8 V20.2 M13.6,4.6 L18.9,19.8", 2.6)]),
        Look::Parts(&[sharp("M8.4,3.4 H15.6 L20.6,8.4 V15.6 L15.6,20.6 H8.4 L3.4,15.6 V8.4 Z M3.4,12 H20.6", 2.1), sharp("M12,3.4 L8.2,12 L12,20.6 L15.8,12 Z", 1.7)]),
        Look::Parts(&[sharp("M7.6,3.8 H13.2 L17.2,7.8 V13.4 L13.2,17.4 H7.6 L3.6,13.4 V7.8 Z", 2.3), sharp("M15.2,15.4 L20.6,20.8", 2.8)]),
        Look::Parts(&[sharp(GEAR, 2.1), fill("M12,8.8 L15.2,12 L12,15.2 L8.8,12 Z")]),
        Look::Parts(&[sharp("M3.4,4.6 H20.6 V16.8 H12.6 L8,20.8 V16.8 H3.4 Z M7.6,8.9 H16.4 M7.6,12.5 H13", 2.2)]),
        Look::Parts(&[sharp("M3.6,6 H18 M3.6,11.4 H18 M3.6,16.8 H11", 2.5), fill("M14.2,13.6 L21.2,17.4 L14.2,21.2 Z")]),
        Look::Parts(&[sharp("M2.8,4.8 H21.2 V17.6 H2.8 Z M8,21 H16", 2.3), fill("M9.8,7.8 L15.6,11.2 L9.8,14.6 Z")]),
        Look::Parts(&[sharp("M2.8,5 H21.2 V19 H2.8 Z", 2.3), fill("M11.4,11.2 H18.6 V16.4 H11.4 Z")]),
        Look::Parts(&[sharp("M6,3.6 V20.4 M12,3.6 V20.4 M18,3.6 V20.4", 2.2), fill("M3.4,6.6 H8.6 V11.4 H3.4 Z M9.4,12.6 H14.6 V17.4 H9.4 Z M15.4,5.6 H20.6 V10.4 H15.4 Z")]),
    ] },
    Set { id: "pixels", name: "Pixels", looks: [
        Look::Squares(&[".........", "#########", "#..#....#", "#..#....#", "#..#....#", "#..#....#", "#..#....#", "#########", "........."]),
        Look::Squares(&["....#....", "...###...", "..##.##..", ".##...##.", "##.....##", ".#.....#.", ".#.###.#.", ".#.#.#.#.", ".###.###."]),
        Look::Squares(&["##.##....", "##.##.##.", "##.##.##.", "##.##.##.", "##.##.##.", "##.##..##", "##.##..##", "##.##..##", "##.##..##"]),
        Look::Squares(&["..#####..", ".#..#..#.", "#..#.#..#", "#..#.#..#", "#########", "#..#.#..#", "#..#.#..#", ".#..#..#.", "..#####.."]),
        Look::Squares(&["..###....", ".#...#...", "#.....#..", "#.....#..", "#.....#..", ".#...#...", "..#####..", "......##.", ".......##"]),
        Look::Squares(&["...###...", ".#.###.#.", "..#####..", "###...###", "###...###", "###...###", "..#####..", ".#.###.#.", "...###..."]),
        Look::Squares(&["#########", "#.......#", "#.#####.#", "#.......#", "#.###...#", "#.......#", "#########", ".##......", ".#......."]),
        Look::Squares(&["#######..", ".........", "#######..", ".........", "####.##..", ".....###.", ".....####", ".....###.", ".....##.."]),
        Look::Squares(&["#########", "#..#....#", "#..##...#", "#..###..#", "#..##...#", "#..#....#", "#########", ".........", "..#####.."]),
        Look::Squares(&[".........", "#########", "#.......#", "#.......#", "#...###.#", "#...###.#", "#.......#", "#########", "........."]),
        Look::Squares(&[".#..#..#.", ".#..#.###", "###.#.###", "###.#..#.", ".#..#..#.", ".#.###.#.", ".#.###.#.", ".#..#..#.", ".#..#..#."]),
    ] },
    Set { id: "studio", name: "Studio", looks: [
        Look::Parts(&[line("M5.7,4.5 H18.3 A3.2,3.2 0 0 1 21.5,7.7 V16.3 A3.2,3.2 0 0 1 18.3,19.5 H5.7 A3.2,3.2 0 0 1 2.5,16.3 V7.7 A3.2,3.2 0 0 1 5.7,4.5 Z M7.6,9 V15 M12.8,9 L15.8,12 L12.8,15", 2.2)]),
        Look::Icon(&icons::HEADPHONES),
        // A record, half out of its sleeve.
        Look::Parts(&[line("M5.4,4.4 H12.2 A2.2,2.2 0 0 1 14.4,6.6 V17.4 A2.2,2.2 0 0 1 12.2,19.6 H5.4 A2.2,2.2 0 0 1 3.2,17.4 V6.6 A2.2,2.2 0 0 1 5.4,4.4 Z M16.8,6 A7.4,7.4 0 0 1 16.8,18", 2.4), fill("M16.4,9.4 A3.1,3.1 0 0 1 16.4,14.6 Z")]),
        Look::Parts(&[line(DISC, 2.4), fill("M16.6,7.4 L13.8,13.8 L7.4,16.6 L10.2,10.2 Z")]),
        // A sound under the glass.
        Look::Parts(&[line("M3.4,10.5 A7.1,7.1 0 1 0 17.6,10.5 A7.1,7.1 0 1 0 3.4,10.5 Z M16,16 L20.4,20.4", 2.4), line("M7.9,9.7 V11.3 M10.5,7.9 V13.1 M13.1,9.7 V11.3", 1.9)]),
        Look::Icon(&icons::EQUALIZER),
        // A microphone, a list, a clapperboard, a cassette and a dial.
        Look::Parts(&[line("M12,3.4 A3.3,3.3 0 0 1 15.3,6.7 V11 A3.3,3.3 0 0 1 8.7,11 V6.7 A3.3,3.3 0 0 1 12,3.4 Z M5.4,11 A6.6,6.6 0 0 0 18.6,11 M12,17.8 V20.8", 2.3)]),
        Look::Icon(&icons::PLAYLIST),
        Look::Parts(&[line("M3.8,10.4 H20.2 V17.8 A2.2,2.2 0 0 1 18,20 H6 A2.2,2.2 0 0 1 3.8,17.8 Z M3.9,10.2 L3.2,6.6 L18.9,3.9 L19.6,7.4 L3.9,10.2 M8.4,5.8 L10.2,8.9 M13.6,4.9 L15.4,8", 2.1)]),
        Look::Parts(&[line("M5,5.4 H19 A2.4,2.4 0 0 1 21.4,7.8 V16.2 A2.4,2.4 0 0 1 19,18.6 H5 A2.4,2.4 0 0 1 2.6,16.2 V7.8 A2.4,2.4 0 0 1 5,5.4 Z M8.4,18.4 L9.8,15.6 H14.2 L15.6,18.4", 2.1), fill("M6.4,10.9 A1.9,1.9 0 1 0 10.2,10.9 A1.9,1.9 0 1 0 6.4,10.9 Z M13.8,10.9 A1.9,1.9 0 1 0 17.6,10.9 A1.9,1.9 0 1 0 13.8,10.9 Z")]),
        Look::Icon(&icons::SPEED),
    ] },
];

/// Yield's other icons that make sense there: their names as they're saved.
pub static MORE: [(&str, &Icon); 28] = [
    ("heart", &icons::HEART), ("heart full", &icons::HEART_FULL), ("sparkle", &icons::SPARKLE), ("spark", &icons::SPARK), ("note", &icons::NOTE), ("tunes", &icons::TUNES), ("album", &icons::ALBUM),
    ("artist", &icons::ARTIST), ("playlist", &icons::PLAYLIST), ("list", &icons::LIST), ("grid", &icons::GRID), ("queue", &icons::QUEUE), ("play", &icons::PLAY), ("speaker", &icons::SPEAKER),
    ("volume", &icons::VOLUME), ("lyrics", &icons::LYRICS), ("clock", &icons::CLOCK), ("history", &icons::HISTORY), ("folder", &icons::FOLDER), ("storage", &icons::STORAGE), ("pin", &icons::PIN),
    ("bell", &icons::BELL), ("moon", &icons::MOON), ("sun", &icons::SUN), ("palette", &icons::PALETTE), ("cinema", &icons::CINEMA), ("numbers", &icons::NUMBERS), ("more", &icons::MORE),
];

fn number(button: &str) -> usize {
    BUTTONS.iter().position(|b| b.0 == button).unwrap_or(0)
}

/// Whether "pixels/Home" and the like is one of Yield's.
pub fn known(what: &str) -> bool {
    what.split_once('/').is_some_and(|(from, name)| SETS.iter().any(|s| s.id == from) && BUTTONS.iter().any(|b| b.0 == name) || from == "yield" && MORE.iter().any(|m| m.0 == name))
}

/// What's meant by "pixels/Home" and the like.
pub fn find(app: &App, what: &str, plain: bool) -> Option<Look> {
    let (from, name) = what.split_once('/')?;
    if from == "own" {
        let i = app.set.own_icons.iter().find(|i| i.file == name)?;
        let file = kept(name);
        return is_there(file).then_some(Look::Own(file, i.full || i.colorful && !plain));
    }
    let set = SETS.iter().find(|s| s.id == from)?;
    BUTTONS.iter().position(|b| b.0 == name).map(|n| set.looks[n]).or_else(|| MORE.iter().find(|m| m.0 == name && from == "yield").map(|m| Look::Icon(m.1)))
}

/// A button's icon in a set, one of Yield's or somebody's. What isn't there any more is Yield's own.
pub fn of(app: &App, set: &str, button: &str) -> Look {
    if let Some(s) = SETS.iter().find(|s| s.id == set) {
        return s.looks[number(button)];
    }
    let own = app.set.own_icon_sets.iter().find(|s| s.id == set);
    own.and_then(|s| find(app, s.icons.get(button)?, s.plain)).unwrap_or(SETS[0].looks[number(button)])
}

/// A button's icon as it is now.
pub fn now(app: &App, button: &str) -> Look {
    of(app, &app.set.icon_set, button)
}

impl IconLook {
    /// How thick they were made, next to how they come.
    pub fn thick(&self) -> f32 {
        (self.weight.clamp(THICK.0, THICK.1) / 100.0) as f32
    }

    pub fn large(&self) -> f32 {
        (self.size.clamp(SIZES.0, SIZES.1) / 100.0) as f32
    }
}

/// The smallest and the largest, in percent.
pub const SIZES: (f64, f64, f64) = (80.0, 150.0, 5.0);
/// The thinnest and the thickest.
pub const THICK: (f64, f64, f64) = (40.0, 150.0, 5.0);

/// A button with one: its colors, and whether it's open. `faint` is one that has nothing to show now.
#[allow(clippy::too_many_arguments)]
pub fn button(app: &mut App, ui: &mut Ui, i: crate::ui::Id, look: Look, r: Rect, (size, thick): (f32, f32), tip: &str, ink: Tone, on: bool, faint: bool) -> bool {
    let c = if faint { ink.rest.fade(0.4) } else if on { ink.on } else { ink.rest };
    let radius = if r.h > 33.0 { 12.0 } else { 9.0 };
    // (As they come they turn into each other when one changes.)
    if let Look::Icon(icon) = look && thick == 1.0 && (ink.rest == ui.p.subtle || on) {
        return ui.icon_button_in(i, icon, r, size, tip, c, radius);
    }
    let c = if on || faint { c } else { ink.rest.mix(ink.over, ui.lit(i)) };
    let hit = ui.icon_button_in(i, &icons::NOTHING, r, size, tip, c, radius);
    draw_now(app, ui, look, r, size, c, 0.0, thick);
    hit
}

/// One of Yield's own icons.
fn yields(ui: &mut Ui, i: &Icon, r: Rect, size: f32, c: Color, bold: f32, thick: f32) {
    // (With a filled shape and a line, a see-through color would be twice as strong where they meet.)
    if thick == 1.0 && i.fill.is_empty() {
        return ui.g.icon_bold(i, r, size, c, bold);
    }
    let pen = i.weight.max(1.45 / (size * 1.25 / 24.0)) + bold;
    let all = [fill(i.fill), line(i.stroke, pen)];
    let from = usize::from(i.fill.is_empty());
    if i.mirror {
        ui.g.push_move(Matrix3x2 { m11: -1.0, m31: r.mid().0 * 2.0, ..IDENTITY });
    }
    ui.g.parts(&all[from..if i.stroke.is_empty() { 1 } else { 2 }], r, size, c, false, thick, bold);
    if i.mirror {
        ui.g.pop_move();
    }
}

/// A round button with one of Yield's own icons, lit up when it's `on`: how big it is, and how thick its lines are.
pub fn round_button(ui: &mut Ui, i: crate::ui::Id, icon: &Icon, r: Rect, (size, thick): (f32, f32), tip: &str, on: bool) -> bool {
    if thick == 1.0 {
        return ui.icon_button(i, icon, r, size, tip, on);
    }
    let hit = ui.icon_button(i, &icons::NOTHING, r, size, tip, on);
    let c = if on { ui.p.accent } else { ui.p.subtle.mix(ui.p.text, ui.lit(i)) };
    yields(ui, icon, r, size, c, 0.0, thick);
    hit
}

/// Draws one in the middle of `r`, as big as an icon of this size, the way it comes. `bold` makes Yield's own a little
/// stronger.
pub fn draw(app: &mut App, ui: &mut Ui, look: Look, r: Rect, size: f32, c: Color, bold: f32) {
    draw_now(app, ui, look, r, size, c, bold, 1.0);
}

/// The same with lines `thick` times as thick.
#[allow(clippy::too_many_arguments)]
pub fn draw_now(app: &mut App, ui: &mut Ui, look: Look, r: Rect, size: f32, c: Color, bold: f32, thick: f32) {
    match look {
        Look::Icon(i) => yields(ui, i, r, size, c, bold, thick),
        Look::Parts(p) => ui.g.parts(p, r, size, c, false, thick, 0.0),
        Look::Squares(rows) => {
            // Whole points of the screen, or they'd be blurred.
            let s = ui.g.scale;
            let cell = (size * 1.12 / rows.len() as f32 * s).round().max(1.0) / s;
            let side = cell * rows.len() as f32;
            let snap = |v: f32| (v * s).round() / s;
            let (x, y) = (snap(r.mid().0 - side / 2.0), snap(r.mid().1 - side / 2.0));
            for (n, row) in rows.iter().enumerate() {
                let mut at = 0;
                for run in row.split_inclusive('.') {
                    let long = run.trim_end_matches('.').len();
                    if long > 0 {
                        ui.g.fill(rect(x + at as f32 * cell, y + n as f32 * cell, long as f32 * cell, cell), 0.0, c);
                    }
                    at += run.len();
                }
            }
        }
        Look::Own(file, colors) => {
            if file.ends_with(".svg") {
                if let Some(p) = shapes(file) {
                    ui.g.parts(p, r, size, c, colors, thick, 0.0);
                }
                return;
            }
            let full = app.set.own_icons.iter().any(|i| i.file == file && i.full);
            let path = folder().join(file).to_string_lossy().into_owned();
            // (Asked for a little larger than it's drawn, so it stays sharp.)
            let Some((img, shown)) = app.images.get(&ui.g, &path, size * 2.0, ui.now) else { return };
            ui.busy |= shown < 1.0;
            let side = size * 1.25;
            if full {
                let b = r.center(side * 0.86, side * 0.86);
                ui.g.image(&img, b, b.w * 0.24, shown * c.a.max(0.75));
            } else if colors {
                ui.g.image(&img, r.center(side, side), 0.0, shown);
            } else {
                ui.g.stencil(&img, r.center(side, side), c.fade(shown));
            }
        }
    }
}

// ---------------------------------------------------------------- people's own

pub fn folder() -> PathBuf {
    DATA.join("icons")
}

/// The same words, for as long as Yield runs: shapes are known by where their path is. There are only ever a few.
fn kept(s: &str) -> &'static str {
    static ALL: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut all = ALL.lock().unwrap();
    if let Some(k) = all.iter().find(|k| **k == s) {
        return k;
    }
    all.push(Box::leak(s.to_string().into_boxed_str()));
    all[all.len() - 1]
}

/// What's in an SVG of theirs, read once.
fn shapes(file: &'static str) -> Option<&'static [Part]> {
    static ALL: LazyLock<Mutex<HashMap<&'static str, Option<&'static [Part]>>>> = LazyLock::new(Default::default);
    *ALL.lock().unwrap().entry(file).or_insert_with(|| {
        let text = std::fs::read(folder().join(file)).ok()?;
        let found = svg::read(&String::from_utf8_lossy(&text))?;
        let cuts = svg::cuts(&found);
        let parts: Vec<Part> = found.into_iter().zip(cuts).map(|(f, cut)| Part { path: Box::leak(f.path.into_boxed_str()), pen: f.pen, round: f.round, winding: f.winding, color: f.color, solid: f.solid, cut }).collect();
        Some(Box::leak(parts.into_boxed_slice()))
    })
}

/// Whether an icon of theirs can still be drawn (somebody may have cleared the folder). Looked up once.
fn is_there(file: &'static str) -> bool {
    static ALL: LazyLock<Mutex<HashMap<&'static str, bool>>> = LazyLock::new(Default::default);
    if file.ends_with(".svg") {
        return shapes(file).is_some();
    }
    *ALL.lock().unwrap().entry(file).or_insert_with(|| folder().join(file).is_file())
}

/// Reads a file somebody picked and keeps it as an icon. None if there's nothing in it that can be one.
fn bring(path: &str) -> Option<OwnIcon> {
    let from = std::path::Path::new(path);
    if std::fs::metadata(from).ok()?.len() > 24 << 20 {
        return None;
    }
    let bytes = std::fs::read(from).ok()?;
    let name = from.file_stem().map(|n| n.to_string_lossy().chars().take(40).collect()).unwrap_or_default();
    let svg = from.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    keep(&bytes, svg, name, &format!("{:016x}.{}", crate::app::dice(), if svg { "svg" } else { "png" }), false)
}

/// Keeps a drawing or a picture in the folder as `file`, if an icon can be made out of it. `ready`: it may be one that
/// Yield made already, somewhere else; that stays as it is.
pub fn keep(bytes: &[u8], drawing: bool, name: String, file: &str, ready: bool) -> Option<OwnIcon> {
    std::fs::create_dir_all(folder()).ok()?;
    let (path, file) = (folder().join(file), file.to_string());
    if drawing {
        if bytes.len() > 1 << 20 {
            return None;
        }
        let found = svg::read(&String::from_utf8_lossy(bytes))?;
        std::fs::write(path, bytes).ok()?;
        return Some(OwnIcon { file, name, colorful: svg::colorful(&found), full: false });
    }
    let seen = gfx::decode(bytes, 256);
    gfx::done_decoding();
    let seen = seen?;
    let (picture, colorful, full) = trimmed(&seen)?;
    if ready && (seen.w as usize, seen.h as usize) == (KEPT, KEPT) && bytes.starts_with(b"\x89PNG") {
        std::fs::write(path, bytes).ok()?;
    } else {
        gfx::save_png(&picture, &path.to_string_lossy()).ok()?;
    }
    Some(OwnIcon { file, name, colorful, full })
}

/// How big own pictures are kept.
const KEPT: usize = 128;

/// A picture as an icon: what's clear around it cut off, and in the middle of a square. Returns whether it has colors, and
/// whether nothing in it is clear. (Its colors come out as they are, not multiplied with how solid they are.)
fn trimmed(p: &Pixels) -> Option<(Pixels, bool, bool)> {
    let (w, h) = (p.w as usize, p.h as usize);
    if w == 0 || h == 0 || p.data.len() < w * h * 4 {
        return None;
    }
    let mut data = p.data.clone();
    let mut colored = 0;
    let (mut seen, mut clear) = (0, 0);
    let mut tones = [0usize; 256];
    for px in data.chunks_exact(4) {
        let a = px[3] as u32;
        clear += usize::from(a < 250);
        if a < 100 {
            continue;
        }
        let [b, g, r] = [px[0], px[1], px[2]].map(|v| (v as u32 * 255 / a).min(255));
        seen += 1;
        colored += usize::from(r.max(g).max(b) - r.min(g).min(b) > 30);
        tones[((r * 30 + g * 59 + b * 11) / 100) as usize] += 1;
    }
    if seen == 0 {
        return None;
    }
    let tone = |part: usize| {
        let mut sum = 0;
        tones.iter().position(|n| { sum += n; sum * 100 > seen * part }).unwrap_or(255)
    };
    let (mut colorful, mut full) = (colored * 50 > seen || tone(97) - tone(3) > 90, clear * 200 < w * h);
    if full && colored * 50 <= seen {
        // Black on white, or white on black: the page around it is what isn't the icon.
        let at = |x: usize, y: usize| data[(y * w + x) * 4 + 1] as i32;
        let corners = [at(0, 0), at(w - 1, 0), at(0, h - 1), at(w - 1, h - 1)];
        let ground = corners[0];
        let most = (0..w * h).map(|i| (data[i * 4 + 1] as i32 - ground).abs()).max().unwrap_or(0);
        if corners.iter().all(|c| (c - ground).abs() < 24) && most > 90 {
            for px in data.chunks_exact_mut(4) {
                let a = ((px[1] as i32 - ground).abs() * 255 / most) as u8;
                px.copy_from_slice(&[a; 4]);
            }
            (colorful, full) = (false, false);
        }
    }
    // The part that's kept: all that isn't clear, or the middle of a photo.
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    if full {
        let side = w.min(h);
        (x0, y0) = ((w - side) / 2, (h - side) / 2);
        (x1, y1) = (x0 + side, y0 + side);
        colorful = true;
    } else {
        for (i, _) in data.chunks_exact(4).enumerate().filter(|(_, px)| px[3] > 12) {
            (x0, y0, x1, y1) = (x0.min(i % w), y0.min(i / w), x1.max(i % w + 1), y1.max(i / w + 1));
        }
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
    }
    let (iw, ih) = ((x1 - x0) as f32, (y1 - y0) as f32);
    let room = if full { KEPT as f32 } else { KEPT as f32 * 19.0 / 24.0 };
    let k = iw.max(ih) / room; // points of the picture to one of the icon
    let (ox, oy) = (x0 as f32 + iw / 2.0 - k * KEPT as f32 / 2.0, y0 as f32 + ih / 2.0 - k * KEPT as f32 / 2.0);
    let mut out = vec![0u8; KEPT * KEPT * 4];
    for (i, to) in out.chunks_exact_mut(4).enumerate() {
        // Everything under this point, each by how much of it is.
        let (ax, ay) = (ox + (i % KEPT) as f32 * k, oy + (i / KEPT) as f32 * k);
        let (bx, by) = (ax + k, ay + k);
        let mut sum = [0f32; 4];
        for y in ay.floor().max(y0 as f32) as usize..(by.ceil().clamp(0.0, y1 as f32) as usize) {
            let v = (by.min(y as f32 + 1.0) - ay.max(y as f32)).max(0.0);
            for x in ax.floor().max(x0 as f32) as usize..(bx.ceil().clamp(0.0, x1 as f32) as usize) {
                let o = v * (bx.min(x as f32 + 1.0) - ax.max(x as f32)).max(0.0);
                let from = &data[(y * w + x) * 4..];
                (0..4).for_each(|c| sum[c] += from[c] as f32 * o);
            }
        }
        let a = sum[3] / (k * k);
        if a >= 0.5 {
            let plain = |v: f32| if colorful { (v / sum[3] * 255.0).round().min(255.0) as u8 } else { 255 };
            to.copy_from_slice(&[plain(sum[0]), plain(sum[1]), plain(sum[2]), a.round().min(255.0) as u8]);
        }
    }
    Some((Pixels { data: out, w: KEPT as u32, h: KEPT as u32 }, colorful, full))
}

impl App {
    /// A set of their own, starting as the one in use looks now.
    pub fn new_icon_set(&mut self) {
        let from = self.set.icon_set.clone();
        let own = self.set.own_icon_sets.iter().find(|s| s.id == from);
        let icons = own.map(|s| s.icons.clone()).unwrap_or_else(|| BUTTONS.iter().map(|b| (b.0.to_string(), format!("{from}/{}", b.0))).collect());
        let plain = own.is_some_and(|s| s.plain);
        let names: Vec<&str> = self.set.own_icon_sets.iter().map(|s| s.name.as_str()).collect();
        let name = (1..).map(|n| if n == 1 { t("My icons").to_string() } else { format!("{} {n}", t("My icons")) }).find(|n| !names.contains(&n.as_str())).unwrap_or_default();
        let id = format!("{:016x}", crate::app::dice());
        self.set.own_icon_sets.push(IconSet { id: id.clone(), name, icons, plain });
        self.set.icon_set = id.clone();
        self.edit_icon_set(&id);
        self.save_settings();
    }

    pub fn edit_icon_set(&mut self, id: &str) {
        let Some(s) = self.set.own_icon_sets.iter().find(|s| s.id == id) else { return };
        let mut name = crate::ui::Edit::default();
        name.set(&s.name);
        self.icon_edit = Some(IconEdit { set: id.into(), button: "Home", name, fresh: true });
    }

    /// A file was picked to be an icon: for the button that's being changed.
    pub fn take_icon(&mut self, path: String) {
        let Some((set, button)) = self.icon_edit.as_ref().map(|e| (e.set.clone(), e.button)) else { return };
        spawn(move || bring(&path), move |app, found| {
            let Some(icon) = found else { return app.tell(t("Yield can't make an icon out of that file")) };
            if let Some(s) = app.set.own_icon_sets.iter_mut().find(|s| s.id == set) {
                s.icons.insert(button.into(), format!("own/{}", icon.file));
            }
            app.set.own_icons.push(icon);
            app.save_settings();
        });
    }

    /// Takes one of their icons away. Buttons that had it get Yield's.
    pub fn drop_icon(&mut self, file: &str) {
        self.set.own_icons.retain(|i| i.file != file);
        let gone = format!("own/{file}");
        for s in &mut self.set.own_icon_sets {
            s.icons.iter_mut().filter(|i| *i.1 == gone).for_each(|(button, icon)| *icon = format!("yield/{button}"));
        }
        let _ = std::fs::remove_file(folder().join(file));
        self.save_settings();
    }

    pub fn drop_icon_set(&mut self, id: &str) {
        self.set.own_icon_sets.retain(|s| s.id != id);
        if self.set.icon_set == id {
            self.set.icon_set = "yield".into();
        }
        self.icon_edit = None;
        self.save_settings();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_set_has_every_button() {
        for s in &SETS {
            for l in s.looks {
                match l {
                    Look::Squares(rows) => assert!(rows.len() == 9 && rows.iter().all(|r| r.len() == 9), "{}", s.id),
                    Look::Parts(p) => assert!(!p.is_empty() && p.iter().all(|p| p.path.starts_with('M'))),
                    _ => {}
                }
            }
        }
    }

    fn picture(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Pixels {
        Pixels { w, h, data: (0..w * h).flat_map(|i| f(i % w, i / w)).collect() }
    }

    /// The box of what isn't clear.
    fn ink(p: &Pixels) -> (usize, usize, usize, usize) {
        p.data.chunks_exact(4).enumerate().filter(|(_, c)| c[3] > 128).fold((KEPT, KEPT, 0, 0), |b, (i, _)| (b.0.min(i % KEPT), b.1.min(i / KEPT), b.2.max(i % KEPT), b.3.max(i / KEPT)))
    }

    #[test]
    fn pictures_become_icons() {
        // A small black square in a corner of nothing: cut out, as large as the others, in one color.
        let (p, colorful, full) = trimmed(&picture(200, 200, |x, y| if x < 40 && y < 40 { [0, 0, 0, 255] } else { [0; 4] })).unwrap();
        assert!(!colorful && !full);
        let b = ink(&p);
        assert!(b.0.abs_diff(13) <= 1 && b.2.abs_diff(114) <= 1 && b.1 == b.0 && b.3 == b.2, "{b:?}");
        // Black on a white page is the black.
        let (p, colorful, full) = trimmed(&picture(100, 100, |x, _| if (45..55).contains(&x) { [0, 0, 0, 255] } else { [255; 4] })).unwrap();
        assert!(!colorful && !full);
        let b = ink(&p);
        assert!(b.2 - b.0 < 14 && b.3 - b.1 > 95, "{b:?}");
        // Red stays red.
        let (p, colorful, full) = trimmed(&picture(64, 64, |x, y| if x > 9 && y > 9 { [0, 0, 255, 255] } else { [0; 4] })).unwrap();
        assert!(colorful && !full);
        assert_eq!(&p.data[(64 * KEPT + 64) * 4..][..4], &[0, 0, 255, 255]);
        // Half see-through red too, and its color isn't darker for it.
        let (p, ..) = trimmed(&picture(64, 64, |_, _| [0, 0, 128, 128])).unwrap();
        assert_eq!(&p.data[(64 * KEPT + 64) * 4..][..4], &[0, 0, 255, 128]);
        // A photo is a tile of its middle.
        let (p, colorful, full) = trimmed(&picture(300, 100, |x, y| [(x % 256) as u8, (y * 2) as u8, 90, 255])).unwrap();
        assert!(colorful && full && ink(&p) == (0, 0, KEPT - 1, KEPT - 1));
        // Nothing is nothing.
        assert!(trimmed(&picture(20, 20, |_, _| [0; 4])).is_none());
    }
}
