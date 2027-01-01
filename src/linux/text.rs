// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Words without DirectWrite: which font has each letter, how letters join, where lines break, and which way they run.
//! Yield brings its own font, and people can bring theirs; what those don't have (Arabic, Japanese, emoji...) comes from
//! the fonts on the system.

use crate::basics::{BASE, Family, Font, LINE, Worn, rtl};
use rustybuzz::{Direction, UnicodeBuffer, Variation, ttf_parser::Tag};
use skia_safe::font_arguments::{VariationPosition, variation_position::Coordinate};
use skia_safe::{self as sk, FontArguments, FontMgr, FontStyle, TextBlob, TextBlobBuilder, Typeface};
use std::collections::HashMap;
use unicode_bidi::{BidiInfo, Level};
use unicode_linebreak::{BreakOpportunity, linebreaks};

static OWN: &[u8] = include_bytes!("../../assets/linux/Inter.ttf");

/// Its letters are a little larger than Windows' for the same size, and Yield's sizes are Windows'.
const SIZE: f32 = 0.945;

pub struct Laid {
    words: Option<TextBlob>,
    pub w: f32,
    pub h: f32,
    pub line_count: u32,
}

impl Laid {
    pub fn words(&self) -> Option<&TextBlob> {
        self.words.as_ref()
    }
}

/// Yield's own font, in one weight and for one range of sizes, or one that somebody brought.
struct Own {
    face: Typeface,
    letters: rustybuzz::Face<'static>,
    /// It has no bold letters, so they're made a little thicker.
    thicker: bool,
}

/// What a text is written in: Yield's font and how large, and somebody's with its weight if it's in that.
struct Cut {
    own: (u16, u16),
    size: f32,
    brought: Option<(u64, u16)>,
    fit: f32,
    bold: bool,
}

/// A font from the system.
struct Other {
    face: Typeface,
    /// The whole file, for writing whose letters join or stack.
    file: Option<Option<(Vec<u8>, u32)>>,
}

pub struct Fonts {
    system: FontMgr,
    own: HashMap<(u16, u16), Own>,
    /// The ones people brought, by their files and weight. None: that file is no font.
    brought: HashMap<(u64, u16), Option<Own>>,
    others: Vec<Other>,
    /// Which of them has a letter (in bold or not); None: nobody does.
    found: HashMap<(char, bool), Option<usize>>,
}

#[derive(Clone, Copy, PartialEq)]
enum From {
    Own,
    Brought,
    Other(usize),
}

struct Glyph {
    id: u16,
    /// Which letter it belongs to, by its place in the text.
    at: usize,
    wide: f32,
    dx: f32,
    dy: f32,
}

/// Letters in one font, one way.
struct Run {
    font: From,
    level: u8,
    start: usize,
    end: usize,
    /// From left to right.
    glyphs: Vec<Glyph>,
}

/// Writing where it matters what stands next to a letter.
fn joins(c: char) -> bool {
    matches!(c as u32, 0x0590..=0x109F | 0x1780..=0x18AF | 0x1A00..=0x1CFF | 0xA800..=0xABFF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10A00..=0x11FFF | 0x1E900..=0x1E95F)
}

/// Goes with the letter before it, whatever font that's in.
fn follows(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x200B..=0x200F | 0x2060 | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F)
}

fn is_emoji(c: char) -> bool {
    matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x231A..=0x23FF)
}

impl Fonts {
    pub fn new() -> Fonts {
        Fonts { system: FontMgr::new(), own: HashMap::new(), brought: HashMap::new(), others: vec![], found: HashMap::new() }
    }

    /// The weight and the drawing for its size (small letters are wider set than large ones).
    fn cut(&mut self, f: &Font, worn: Option<&Worn>) -> Cut {
        let weight = match f.weight {
            500 | 600 => 560,
            w => w,
        };
        let part = worn.map_or(1.0, |w| w.weight);
        let heavy = |w: u16| if part == 1.0 { w } else { ((w as f32 * part / 10.0).round() as u16 * 10).clamp(100, 900) };
        let font = worn.and_then(|w| w.font.clone()).filter(|font| self.bring(font, heavy(f.weight)));
        Cut {
            own: (heavy(weight), if f.display { 32 } else { ((f.size.clamp(14.0, 32.0) / 3.0).round() * 3.0).clamp(14.0, 32.0) as u16 }),
            size: f.size * worn.map_or(1.0, |w| w.size),
            fit: font.as_ref().map_or(1.0, |font| font.fit),
            brought: font.map(|font| (font.key, heavy(f.weight))),
            bold: f.weight >= 600,
        }
    }

    /// Reads somebody's font in for a weight, if it isn't yet. False if it can't be used.
    fn bring(&mut self, font: &Family, weight: u16) -> bool {
        let system = &self.system;
        self.brought.entry((font.key, weight)).or_insert_with(|| {
            // The file whose weight is the nearest, or the one that has them all.
            let (path, has, all) = font.files.iter().min_by_key(|(_, w, all)| if *all { 0 } else { w.abs_diff(weight) + 1 })?;
            // (Kept for good: a handful of these are ever loaded.)
            let bytes: &'static [u8] = Box::leak(std::fs::read(path).ok()?.into_boxed_slice());
            let mut letters = rustybuzz::Face::from_slice(bytes, 0)?;
            let plain = system.new_from_bytes(bytes, None)?;
            let mut face = plain.clone();
            if *all {
                let axis = sk::FourByteTag::from_chars('w', 'g', 'h', 't');
                let place = [Coordinate { axis, value: weight as f32 }];
                face = plain.clone_with_arguments(&FontArguments::new().set_variation_design_position(VariationPosition { coordinates: &place })).unwrap_or(plain);
                letters.set_variations(&[Variation { tag: Tag::from_bytes(b"wght"), value: weight as f32 }]);
            }
            Some(Own { face, letters, thicker: !*all && weight >= 600 && *has < 550 })
        }).is_some()
    }

    fn brought(&self, cut: &Cut) -> Option<&Own> {
        self.brought.get(cut.brought.as_ref()?)?.as_ref()
    }

    fn own(&mut self, cut: (u16, u16)) -> &Own {
        let system = &self.system;
        self.own.entry(cut).or_insert_with(|| {
            let four = |t: &[u8; 4]| sk::FourByteTag::from_chars(t[0] as char, t[1] as char, t[2] as char, t[3] as char);
            let place = [Coordinate { axis: four(b"wght"), value: cut.0 as f32 }, Coordinate { axis: four(b"opsz"), value: cut.1 as f32 }];
            let plain = system.new_from_bytes(OWN, None).expect("Yield's font");
            let how = FontArguments::new().set_variation_design_position(VariationPosition { coordinates: &place });
            let face = plain.clone_with_arguments(&how).unwrap_or(plain);
            let mut letters = rustybuzz::Face::from_slice(OWN, 0).expect("Yield's font");
            letters.set_variations(&[Variation { tag: Tag::from_bytes(b"wght"), value: cut.0 as f32 }, Variation { tag: Tag::from_bytes(b"opsz"), value: cut.1 as f32 }]);
            Own { face, letters, thicker: false }
        })
    }

    /// The system's font for a letter Yield's own doesn't have.
    fn other(&mut self, c: char, bold: bool) -> Option<usize> {
        if let Some(i) = self.found.get(&(c, bold)) {
            return *i;
        }
        let style = if bold { FontStyle::bold() } else { FontStyle::normal() };
        // (The last language counts most: these share letters that each writes in its own way.)
        let code = crate::win::language();
        let languages: &[&str] = if is_emoji(c) { &["und-Zsye"] } else { &[code.as_str()] };
        let face = self.system.match_family_style_character("", style, languages, c as i32);
        let i = face.filter(|f| f.unichar_to_glyph(c as i32) != 0).map(|face| match self.others.iter().position(|o| o.face.unique_id() == face.unique_id()) {
            Some(i) => i,
            None => {
                self.others.push(Other { face, file: None });
                self.others.len() - 1
            }
        });
        self.found.insert((c, bold), i);
        i
    }

    fn font(&mut self, from: From, cut: &Cut) -> sk::Font {
        let (face, size, thicker) = match (from, self.brought(cut)) {
            (From::Brought, Some(own)) => (own.face.clone(), cut.size * cut.fit, own.thicker),
            (From::Other(i), _) => (self.others[i].face.clone(), cut.size, false),
            _ => (self.own(cut.own).face.clone(), cut.size * SIZE, false),
        };
        let mut font = sk::Font::new(face, size);
        font.set_embolden(thicker);
        // Letters as they are, at any place: not bent onto the pixels.
        font.set_subpixel(true).set_linear_metrics(true).set_hinting(sk::FontHinting::None).set_edging(sk::font::Edging::AntiAlias).set_embedded_bitmaps(matches!(from, From::Other(_)));
        font
    }

    /// Which font each stretch of the text is in.
    fn split(&mut self, text: &str, levels: &[Level], cut: &Cut) -> Vec<Run> {
        let mut runs: Vec<Run> = vec![];
        for (at, c) in text.char_indices() {
            let level = levels.get(at).map_or(0, |l| l.number());
            let before = runs.last().map(|r| r.font);
            let has = |me: &mut Self| me.own(cut.own).letters.glyph_index(c).is_some();
            let first = |me: &Self| me.brought(cut).is_some_and(|b| b.letters.glyph_index(c).is_some());
            let font = match before {
                Some(b) if follows(c) => b,
                // A space between two words of another script stays with them.
                Some(From::Other(i)) if c == ' ' && self.others[i].face.unichar_to_glyph(' ' as i32) != 0 => From::Other(i),
                _ if first(self) => From::Brought,
                _ if c.is_control() || has(self) => From::Own,
                _ => self.other(c, cut.bold).map_or(From::Own, From::Other),
            };
            match runs.last_mut() {
                Some(r) if r.font == font && r.level == level => r.end = at + c.len_utf8(),
                _ => runs.push(Run { font, level, start: at, end: at + c.len_utf8(), glyphs: vec![] }),
            }
        }
        runs
    }

    fn shape(&mut self, text: &str, run: &mut Run, cut: &Cut) {
        let part = &text[run.start..run.end];
        let shaped = |face: &rustybuzz::Face, size: f32| {
            let mut b = UnicodeBuffer::new();
            b.push_str(part);
            b.guess_segment_properties();
            b.set_direction(if run.level % 2 == 1 { Direction::RightToLeft } else { Direction::LeftToRight });
            let out = rustybuzz::shape(face, &[], b);
            let k = size / face.units_per_em() as f32;
            out.glyph_infos().iter().zip(out.glyph_positions()).map(|(g, p)| Glyph { id: g.glyph_id as u16, at: run.start + g.cluster as usize, wide: p.x_advance as f32 * k, dx: p.x_offset as f32 * k, dy: -p.y_offset as f32 * k }).collect::<Vec<_>>()
        };
        run.glyphs = match run.font {
            From::Brought => self.brought(cut).map_or(vec![], |b| shaped(&b.letters, cut.size * cut.fit)),
            From::Own => shaped(&self.own(cut.own).letters, cut.size * SIZE),
            From::Other(i) => {
                if part.chars().any(joins) {
                    let o = &mut self.others[i];
                    let file = o.file.get_or_insert_with(|| o.face.to_font_bytes());
                    if let Some(face) = file.as_ref().and_then(|(bytes, n)| rustybuzz::Face::from_slice(bytes, *n)) {
                        run.glyphs = shaped(&face, cut.size);
                        return;
                    }
                }
                // Each letter by itself: Chinese, Japanese, Korean, emoji.
                let font = self.font(run.font, cut);
                let all: Vec<(usize, char)> = part.char_indices().filter(|(_, c)| !matches!(*c as u32, 0x200B..=0x200F | 0xFE00..=0xFE0F)).collect();
                let ids: Vec<u16> = all.iter().map(|(_, c)| font.unichar_to_glyph(*c as i32)).collect();
                let mut wide = vec![0.0; ids.len()];
                font.get_widths(&ids, &mut wide);
                all.iter().zip(ids).zip(wide).map(|(((at, _), id), wide)| Glyph { id, at: run.start + at, wide, dx: 0.0, dy: 0.0 }).collect()
            }
        };
        if !matches!(run.font, From::Other(_)) && run.level % 2 == 0 {
            // (A line end or a tab has no letter.)
            run.glyphs.retain(|g| !text[g.at..].starts_with(['\n', '\r']));
        }
    }

    /// Lays words out: `width` is where lines end, if they do.
    pub fn lay(&mut self, text: &str, f: &Font, width: f32, worn: Option<&Worn>) -> Laid {
        let cut = self.cut(f, worn);
        let (high, base) = if f.line > 0.0 { (f.line, f.line * 0.8) } else { (f.size * LINE, f.size * BASE) };
        // (Arabic and Hebrew: dots, brackets and foreign words get the places they have in a line that's read from the right.)
        let back = rtl(text) == Some(true);
        let levels = if text.chars().any(|c| matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF)) { BidiInfo::new(text, Some(if back { Level::rtl() } else { Level::ltr() })).levels } else { vec![] };
        let mut runs = self.split(text, &levels, &cut);
        for r in &mut runs {
            self.shape(text, r, &cut);
        }
        // How wide each letter is, in the order they're read.
        let mut wide: Vec<(usize, f32)> = runs.iter().flat_map(|r| r.glyphs.iter().map(|g| (g.at, g.wide))).collect();
        wide.sort_by_key(|w| w.0);
        wide.dedup_by(|b, a| a.0 == b.0 && { a.1 += b.1; true });
        let long = |from: usize, to: usize| wide.iter().filter(|w| w.0 >= from && w.0 < to).map(|w| w.1).sum::<f32>();
        let mut lines = if f.wrap { break_up(text, &wide, width) } else { text.split_inclusive('\n').scan(0, |at, l| { let from = *at; *at += l.len(); Some((from, *at)) }).collect() };
        if lines.is_empty() {
            lines.push((0, 0));
        }
        // Too many lines: the last one that fits ends in dots, after a whole word.
        let mut dots = None;
        if f.lines > 0 && lines.len() > f.lines as usize {
            lines.truncate(f.lines as usize);
            let mark = "…";
            let mut r = self.split(mark, &[], &cut).remove(0);
            self.shape(mark, &mut r, &cut);
            let room = width - r.glyphs.iter().map(|g| g.wide).sum::<f32>();
            let last = lines.last_mut().unwrap();
            loop {
                last.1 = last.0 + text[last.0..last.1].trim_end().len();
                if long(last.0, last.1) <= room || last.1 == last.0 {
                    break;
                }
                last.1 = last.0 + text[last.0..last.1].rfind(' ').unwrap_or_else(|| text[last.0..last.1].char_indices().next_back().map_or(0, |c| c.0));
            }
            dots = Some(r);
        }
        let count = lines.len();
        let mut out = TextBlobBuilder::new();
        let (mut widest, mut any) = (0f32, false);
        for (n, (from, to)) in lines.into_iter().enumerate() {
            let y = base + n as f32 * high;
            let all = long(from, to);
            let seen = long(from, from + text[from..to].trim_end().len()) + dots.as_ref().filter(|_| n + 1 == count).map_or(0.0, |d| d.glyphs.iter().map(|g| g.wide).sum());
            let mut x = match f.align {
                1 => (width - seen) / 2.0,
                2 => width - seen,
                _ => 0.0,
            };
            widest = widest.max(all.max(seen));
            if back {
                // The space the line ends with stands before it, outside.
                x -= long(from + text[from..to].trim_end().len(), to);
            }
            let here: Vec<&Run> = runs.iter().filter(|r| r.start < to && r.end > from).collect();
            let order = BidiInfo::reorder_visual(&here.iter().map(|r| Level::new(r.level).unwrap_or(Level::ltr())).collect::<Vec<_>>());
            let end = dots.as_ref().filter(|_| n + 1 == count);
            let (first, last) = if back { (end, None) } else { (None, end) };
            for r in first.into_iter().chain(order.into_iter().map(|i| here[i])).chain(last) {
                let own = end.is_some_and(|e| std::ptr::eq(e, r));
                let glyphs: Vec<&Glyph> = r.glyphs.iter().filter(|g| own || g.at >= from && g.at < to).collect();
                if glyphs.is_empty() {
                    continue;
                }
                let font = self.font(r.font, &cut);
                let (ids, places) = out.alloc_run_pos(&font, glyphs.len(), None);
                for ((id, place), g) in ids.iter_mut().zip(places).zip(glyphs) {
                    *id = g.id;
                    *place = sk::Point::new(x + g.dx, y + g.dy);
                    x += g.wide;
                }
                any = true;
            }
        }
        Laid { words: any.then(|| out.make()).flatten(), w: widest, h: count as f32 * high, line_count: count as u32 }
    }
}

/// Where lines end: between words, or inside one that's wider than all there is.
fn break_up(text: &str, wide: &[(usize, f32)], width: f32) -> Vec<(usize, usize)> {
    let spots: HashMap<usize, BreakOpportunity> = linebreaks(text).collect();
    let mut lines = vec![];
    // Where the line starts, the last place it could end, and how much of it is before that.
    let (mut start, mut could, mut run, mut before) = (0, None, 0f32, 0f32);
    for (at, w) in wide.iter().copied() {
        if at > start {
            match spots.get(&at) {
                Some(BreakOpportunity::Mandatory) => {
                    lines.push((start, at));
                    (start, could, run) = (at, None, 0.0);
                }
                Some(BreakOpportunity::Allowed) => (could, before) = (Some(at), run),
                None => {}
            }
        }
        let space = text[at..].starts_with(char::is_whitespace);
        if run + w > width + 0.01 && !space && at > start {
            match could.take() {
                Some(c) => {
                    lines.push((start, c));
                    (start, run) = (c, run - before);
                }
                None => {
                    lines.push((start, at));
                    (start, run) = (at, 0.0);
                }
            }
        }
        run += w;
    }
    // (A line end that's the last letter of all doesn't start another line.)
    if start < text.len() || lines.is_empty() {
        lines.push((start, text.len()));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_break_between_words() {
        let mut fonts = Fonts::new();
        let f = Font::new(14.0, 400).wrap(0);
        let one = fonts.lay("All your music", &f, 10_000.0, None);
        assert_eq!(one.line_count, 1);
        let two = fonts.lay("All your music", &f, one.w * 0.8, None);
        assert_eq!(two.line_count, 2);
        assert!(two.w < one.w && (two.h - 2.0 * one.h).abs() < 0.01);
        // A word that's too wide breaks inside, and dots come after the last line there's room for.
        assert!(fonts.lay("Supercalifragilistic", &f, 40.0, None).line_count > 2);
        let cut = fonts.lay("one two three four five six seven", &Font::new(14.0, 400).wrap(2), 60.0, None);
        assert!(cut.line_count == 2 && cut.w <= 60.5, "{} lines, {} wide", cut.line_count, cut.w);
    }

    #[test]
    fn nothing_is_nothing() {
        let l = Fonts::new().lay("", &Font::new(14.0, 400), 100.0, None);
        assert!(l.words().is_none() && l.w == 0.0 && l.line_count == 1);
    }
}
