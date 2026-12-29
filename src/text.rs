//! The Text tool's in-place editor.

use crate::app::Key;
use crate::font::{Font, Glyph};
use crate::image::Bitmap;
use crate::surface::Rect;
use std::rc::Rc;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug, PartialEq)]
pub struct FontSpec {
    pub name: String,
    pub size: i32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// Soft edges, as everywhere else on the Mac. Otherwise plain pixels, as in the old days.
    pub smooth: bool,
}

impl Default for FontSpec {
    fn default() -> Self {
        FontSpec { name: "Arial".into(), size: 8, bold: false, italic: false, underline: false, smooth: true }
    }
}

/// One line of text, arranged for display. Positions count from its left end.
#[derive(Default)]
pub struct Line {
    /// Left end, height above the baseline, and picture of every glyph.
    pub glyphs: Vec<(i32, i32, Rc<Glyph>)>,
    /// Left and right edge of every character, and whether it reads right to left.
    pub cells: Vec<(i32, i32, bool)>,
    pub width: i32,
}

/// A smoothly drawn line. Colours are RGBA, already multiplied by their opacity.
pub struct Picture {
    /// Position from the left end of the line and down from the baseline.
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub px: Vec<[u8; 4]>,
}

/// Arranges text that takes more than putting one letter after the other:
/// joined letters, right-to-left scripts, and characters the font lacks.
pub trait Shaper {
    fn line(&self, s: &str, rtl: bool) -> Line;
    /// How many characters of `s` go on a line of this width.
    fn fit(&self, s: &str, rtl: bool, width: i32) -> usize;
    /// Draws a line smoothly in this colour.
    fn paint(&self, s: &str, rtl: bool, ink: u32) -> Option<Picture>;
}

/// A font ready to be typed with.
#[derive(Clone)]
pub struct Face {
    pub font: Rc<Font>,
    /// The font has no bold version, so every pixel is doubled.
    pub bold: bool,
    pub smooth: bool,
    pub shaper: Option<Rc<dyn Shaper>>,
}

fn right_to_left(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}' | '\u{10800}'..='\u{10FFF}' | '\u{1E800}'..='\u{1EFFF}')
        && !matches!(c, '\u{660}'..='\u{669}' | '\u{6F0}'..='\u{6F9}')
}

/// Puts a colour that is multiplied by its opacity over another one.
fn over(c: [u8; 4], under: u32) -> u32 {
    let mix = |k: usize| {
        let u = under >> (16 - 8 * k) & 0xFF;
        (c[k] as u32 + (u * (255 - c[3] as u32) + 127) / 255).min(255)
    };
    mix(0) << 16 | mix(1) << 8 | mix(2)
}

/// Scripts whose letters simply stand side by side.
fn plain(c: char) -> bool {
    matches!(c, '\0'..='\u{2FF}' | '\u{370}'..='\u{482}' | '\u{48A}'..='\u{58F}' | '\u{1E00}'..='\u{1FFF}' | '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{205E}' | '\u{2070}'..='\u{20CF}' | '\u{2100}'..='\u{2BFF}' | '\u{E000}'..='\u{F8FF}')
}

/// Characters from `a` to `b`, in a paragraph with these properties.
#[derive(Clone, Copy)]
struct Row {
    a: usize,
    b: usize,
    rtl: bool,
    shaped: bool,
}

pub struct TextBox {
    pub rect: Rect,
    pub text: Vec<char>,
    caret: usize,
    anchor: usize,
    /// Text an input method is still composing.
    marked: Option<(usize, usize)>,
    face: Face,
    underline: bool,
    pub blink: bool,
}

impl TextBox {
    pub fn new(rect: Rect, face: Face, underline: bool) -> TextBox {
        TextBox { rect, text: vec![], caret: 0, anchor: 0, marked: None, face, underline, blink: true }
    }
    pub fn set_font(&mut self, face: Face, underline: bool) {
        (self.face, self.underline) = (face, underline);
        self.grow(i32::MAX);
    }
    pub fn line_height(&self) -> i32 {
        self.face.font.height()
    }
    fn adv(&self, c: char) -> i32 {
        if c == '\n' { 0 } else { self.face.font.glyph(c).adv + self.face.bold as i32 }
    }

    fn rows(&self) -> Vec<Row> {
        let (mut out, mut start) = (vec![], 0);
        for para in self.text.split(|&c| c == '\n') {
            let end = start + para.len();
            let rtl = para.iter().find(|&&c| right_to_left(c) || c.is_alphabetic()).is_some_and(|&c| right_to_left(c));
            let shaped = !para.is_empty()
                && self.face.shaper.is_some()
                && (self.face.smooth || !para.iter().all(|&c| plain(c) && self.face.font.has(c)));
            let mut row = |a, b| out.push(Row { a, b, rtl: rtl && shaped, shaped });
            if let (true, Some(sh)) = (shaped, &self.face.shaper) {
                let mut a = start;
                loop {
                    let rest: String = self.text[a..end].iter().collect();
                    let n = sh.fit(&rest, rtl, self.rect.w).clamp(1, end - a);
                    row(a, a + n);
                    a += n;
                    if a == end {
                        break;
                    }
                }
            } else {
                self.wrap_plain(start, end, &mut row);
            }
            start = end + 1;
        }
        out
    }

    fn wrap_plain(&self, mut start: usize, end: usize, row: &mut impl FnMut(usize, usize)) {
        let (mut w, mut brk, mut i) = (0, None, start);
        while i < end {
            let c = self.text[i];
            w += self.adv(c);
            if w > self.rect.w && i > start && c != ' ' {
                let at = brk.unwrap_or(i);
                row(start, at);
                (start, w, brk, i) = (at, 0, None, at);
                continue;
            }
            i += 1;
            if c == ' ' {
                brk = Some(i);
            }
        }
        row(start, end);
    }

    /// Word-wrapped lines as [start, end) ranges; a trailing newline is excluded.
    pub fn lines(&self) -> Vec<(usize, usize)> {
        self.rows().iter().map(|r| (r.a, r.b)).collect()
    }

    /// The arranged line and its left end in the box.
    fn arrange(&self, r: Row) -> (Line, i32) {
        let t = &self.text[r.a..r.b];
        let l = match (&self.face.shaper, r.shaped) {
            (Some(sh), true) => sh.line(&t.iter().collect::<String>(), r.rtl),
            _ => {
                let mut l = Line::default();
                for &c in t {
                    let w = self.adv(c);
                    l.glyphs.push((l.width, 0, self.face.font.glyph(c)));
                    l.cells.push((l.width, l.width + w, false));
                    l.width += w;
                }
                l
            }
        };
        let x = if r.rtl { self.rect.w - l.width } else { 0 };
        (l, x)
    }

    fn line_of(&self, i: usize) -> usize {
        self.rows().iter().rposition(|r| i >= r.a).unwrap_or(0)
    }

    /// Where the caret stands before character `i` of a line.
    fn caret_x(&self, r: Row, l: &Line, i: usize) -> i32 {
        match (l.cells.get(i), l.cells.last()) {
            (Some(&(x0, x1, rtl)), _) => {
                if rtl {
                    x1
                } else {
                    x0
                }
            }
            (None, Some(&(x0, x1, rtl))) => {
                if rtl {
                    x0
                } else {
                    x1
                }
            }
            // Leaves room for the caret itself at the right edge.
            _ => -(r.rtl as i32),
        }
    }
    pub fn caret_pos(&self) -> (i32, i32) {
        let n = self.line_of(self.caret);
        let r = self.rows()[n];
        let (l, x) = self.arrange(r);
        (self.rect.x + x + self.caret_x(r, &l, self.caret - r.a), self.rect.y + n as i32 * self.line_height())
    }
    fn index_at(&self, x: i32, line: i32) -> usize {
        let rows = self.rows();
        let n = line.clamp(0, rows.len() as i32 - 1) as usize;
        let r = rows[n];
        let (l, x0) = self.arrange(r);
        // Stay on this line when it ends in a soft wrap.
        let soft = n + 1 < rows.len() && rows[n + 1].a == r.b && r.b > r.a;
        let far = |i: &usize| (x as i64 - (x0 + self.caret_x(r, &l, i - r.a)) as i64).abs();
        let stops = self.stops();
        let near = stops.into_iter().filter(|i| (r.a..=r.b).contains(i) && !(soft && *i == r.b)).min_by_key(far);
        near.unwrap_or(r.a)
    }
    /// Places between whole characters, as people count them.
    fn stops(&self) -> Vec<usize> {
        let s: String = self.text.iter().collect();
        let mut n = 0;
        let ends = s.graphemes(true).map(|g| {
            n += g.chars().count();
            n
        });
        std::iter::once(0).chain(ends.collect::<Vec<_>>()).collect()
    }
    fn step(&self, forward: bool) -> usize {
        let s = self.stops();
        let to = if forward { s.iter().find(|&&i| i > self.caret) } else { s.iter().rfind(|&&i| i < self.caret) };
        to.copied().unwrap_or(self.caret)
    }
    pub fn click(&mut self, p: (i32, i32), extend: bool) {
        self.marked = None;
        self.caret = self.index_at(p.0 - self.rect.x, (p.1 - self.rect.y).div_euclid(self.line_height()));
        if !extend {
            self.anchor = self.caret;
        }
        self.blink = true;
    }
    fn range(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }
    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }
    pub fn select_all(&mut self) {
        (self.anchor, self.caret) = (0, self.text.len());
    }
    pub fn selected(&self) -> String {
        let (a, b) = self.range();
        self.text[a..b].iter().collect()
    }
    pub fn delete_selection(&mut self) {
        let (a, b) = self.range();
        self.text.drain(a..b);
        (self.caret, self.anchor) = (a, a);
    }
    /// The selection's ends, the lower one first.
    pub fn selection(&self) -> (usize, usize) {
        self.range()
    }
    /// Highlighted spans as (top-left, width) in picture coordinates.
    pub fn selection_rects(&self) -> Vec<((i32, i32), i32)> {
        let (a, b) = self.range();
        self.spans(a, b)
    }
    /// Where characters `a` to `b` are. Mixed directions can split them up.
    fn spans(&self, a: usize, b: usize) -> Vec<((i32, i32), i32)> {
        let mut v: Vec<((i32, i32), i32)> = vec![];
        for (n, r) in self.rows().into_iter().enumerate() {
            let (i, j) = (a.max(r.a), b.min(r.b));
            if i >= j {
                continue;
            }
            let (l, x) = self.arrange(r);
            let mut cells: Vec<_> = l.cells[i - r.a..j - r.a].iter().map(|c| (c.0, c.1)).collect();
            cells.sort_unstable();
            let y = self.rect.y + n as i32 * self.line_height();
            let mut end = None;
            for (x0, x1) in cells {
                match v.last_mut() {
                    Some(s) if end == Some(x0) => s.1 += x1 - x0,
                    _ => v.push(((self.rect.x + x + x0, y), x1 - x0)),
                }
                end = Some(x1);
            }
        }
        v
    }

    /// The range an input method is still composing.
    pub fn marked(&self) -> Option<(usize, usize)> {
        self.marked
    }
    pub fn unmark(&mut self) {
        self.marked = None;
    }
    pub fn select(&mut self, a: usize, b: usize) {
        (self.anchor, self.caret) = (a.min(self.text.len()), b.min(self.text.len()));
    }
    /// Shows what an input method is composing, with the caret at `at` in it.
    pub fn compose(&mut self, s: &str, at: usize, limit: i32) {
        if let Some((a, b)) = self.marked.take() {
            self.select(a, b);
        }
        let start = self.range().0;
        if self.insert(s, limit) && self.caret > start {
            self.marked = Some((start, self.caret));
            self.caret = (start + at).min(self.caret);
            self.anchor = self.caret;
        }
    }
    /// Lets the box extend downwards to hold its text. False if that would pass `limit`.
    fn grow(&mut self, limit: i32) -> bool {
        let need = self.rows().len() as i32 * self.line_height();
        if need > self.rect.h {
            if self.rect.y + need > limit {
                return false;
            }
            self.rect.h = need;
        }
        true
    }
    /// Inserts text; undone and reported as `false` if it cannot fit in the picture.
    pub fn insert(&mut self, s: &str, limit: i32) -> bool {
        let old = (self.text.clone(), self.caret, self.anchor);
        if let Some((a, b)) = self.marked.take() {
            self.select(a, b);
        }
        self.delete_selection();
        let new: Vec<char> =
            s.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|c| *c == '\n' || !c.is_control()).collect();
        let n = new.len();
        self.text.splice(self.caret..self.caret, new);
        self.caret += n;
        self.anchor = self.caret;
        self.blink = true;
        if !self.grow(limit.max(self.rect.bottom())) {
            (self.text, self.caret, self.anchor) = old;
            return false;
        }
        true
    }
    pub fn resize(&mut self, r: Rect) {
        self.rect = Rect { w: r.w.max(self.adv('W')), h: r.h.max(self.line_height()), ..r };
        self.grow(i32::MAX);
    }
    pub fn key(&mut self, k: Key, shift: bool, ctrl: bool, limit: i32) {
        let n = self.text.len();
        let word = |t: &[char], mut i: usize, fwd: bool| {
            let sp = |i: usize| t[i].is_whitespace();
            if fwd {
                while i < t.len() && !sp(i) {
                    i += 1;
                }
                while i < t.len() && sp(i) {
                    i += 1;
                }
            } else {
                while i > 0 && sp(i - 1) {
                    i -= 1;
                }
                while i > 0 && !sp(i - 1) {
                    i -= 1;
                }
            }
            i
        };
        let line = self.line_of(self.caret);
        let to = match k {
            Key::Left if ctrl => word(&self.text, self.caret, false),
            Key::Right if ctrl => word(&self.text, self.caret, true),
            Key::Left | Key::Right if self.has_selection() && !shift => {
                let (a, b) = self.range();
                if (k == Key::Right) != self.rows()[line].rtl { b } else { a }
            }
            // The arrows move the way they point, also in right-to-left text.
            Key::Left | Key::Right => self.step((k == Key::Right) != self.rows()[line].rtl),
            Key::Home if ctrl => 0,
            Key::End if ctrl => n,
            Key::Home => self.lines()[line].0,
            Key::End => {
                let rows = self.rows();
                let r = rows[line];
                let soft = rows.get(line + 1).is_some_and(|q| q.a == r.b) && r.b > r.a;
                self.stops().into_iter().rfind(|&i| i < r.b || i == r.b && !soft).unwrap_or(r.a)
            }
            Key::Up | Key::Down => {
                let to = line as i32 + if k == Key::Up { -1 } else { 1 };
                if to < 0 || to >= self.lines().len() as i32 {
                    self.caret
                } else {
                    self.index_at(self.caret_pos().0 - self.rect.x, to)
                }
            }
            Key::Char(c) if !ctrl => {
                self.insert(&c.to_string(), limit);
                return;
            }
            Key::Enter => {
                self.insert("\n", limit);
                return;
            }
            Key::Backspace | Key::Delete => {
                if !self.has_selection() {
                    // Backspace takes back one accent at a time, but never half an emoji.
                    let last = self.caret.saturating_sub(1);
                    let accent = self.text[..self.caret].last().is_some_and(|c| *c != '\u{FE0F}' && (*c as u32) < 0x1F000);
                    self.anchor = match k {
                        Key::Backspace if accent => last,
                        _ => self.step(k == Key::Delete),
                    };
                }
                self.delete_selection();
                return;
            }
            _ => return,
        };
        self.caret = to;
        if !shift {
            self.anchor = to;
        }
        self.blink = true;
    }

    pub fn draw(&self, d: &mut Bitmap, ink: u32, paper: Option<u32>) {
        if let Some(c) = paper {
            d.fill(self.rect, c);
        }
        // Black and white pictures have no shades to be smooth with.
        let smooth = self.face.smooth && !d.mono;
        for (n, r) in self.rows().into_iter().enumerate() {
            let y = self.rect.y + n as i32 * self.line_height();
            let base = y + self.face.font.ascent;
            let (l, x) = self.arrange(r);
            let x = self.rect.x + x;
            let soft = self.face.shaper.as_ref().filter(|_| smooth && r.shaped);
            let soft = soft.and_then(|sh| sh.paint(&self.text[r.a..r.b].iter().collect::<String>(), r.rtl, ink));
            if let Some(p) = &soft {
                for (k, c) in p.px.iter().enumerate().filter(|c| c.1[3] > 0) {
                    let (px, py) = (x + p.left + k as i32 % p.w, base + p.top + k as i32 / p.w);
                    if self.rect.contains(px, py) {
                        d.put(px, py, over(*c, d.get(px, py)));
                    }
                }
            }
            let mut put = |x: i32, y: i32| {
                if self.rect.contains(x, y) {
                    d.put(x, y, ink);
                }
            };
            for (gx, up, g) in l.glyphs.iter().filter(|_| soft.is_none()) {
                g.pixels(|i, j| {
                    put(x + gx + i, base - up + j);
                    if self.face.bold {
                        put(x + gx + i + 1, base - up + j);
                    }
                });
            }
            if self.underline {
                let thick = (self.line_height() / 16).max(1);
                for j in 0..thick {
                    (0..l.width).for_each(|i| put(x + i, base + 1 + j));
                }
            }
        }
        if let Some((a, b)) = self.marked {
            for ((x, y), w) in self.spans(a, b) {
                (0..w)
                    .map(|i| (x + i, y + self.line_height() - 1))
                    .filter(|p| self.rect.contains(p.0, p.1))
                    .for_each(|p| d.put(p.0, p.1, ink));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tb(w: i32) -> TextBox {
        TextBox::new(
            Rect::new(10, 10, w, 13),
            Face { font: Rc::new(Font::ui()), bold: false, smooth: false, shaper: None },
            false,
        )
    }

    #[test]
    fn wraps_on_words_and_grows() {
        let mut t = tb(60);
        assert!(t.insert("hello wide world of paint", 500));
        let l = t.lines();
        assert!(l.len() > 1);
        assert!(l.windows(2).all(|w| w[0].1 == w[1].0));
        assert_eq!(t.rect.h, l.len() as i32 * t.line_height());
        assert!(l.iter().all(|&(a, _)| a == 0 || t.text[a - 1] == ' '));
    }

    #[test]
    fn refuses_text_that_cannot_fit() {
        let mut t = tb(60);
        assert!(!t.insert(&"word ".repeat(100), 100));
        assert!(t.text.is_empty());
    }

    #[test]
    fn editing_keys() {
        let mut t = tb(300);
        "abc".chars().for_each(|c| t.key(Key::Char(c), false, false, 500));
        t.key(Key::Left, false, false, 500);
        t.key(Key::Backspace, false, false, 500);
        assert_eq!(t.text.iter().collect::<String>(), "ac");
        t.key(Key::End, true, false, 500);
        assert_eq!(t.selected(), "c");
        t.key(Key::Char('z'), false, false, 500);
        assert_eq!(t.text.iter().collect::<String>(), "az");
        t.key(Key::Enter, false, false, 500);
        t.key(Key::Up, false, false, 500);
        assert_eq!(t.caret_pos(), (10, 10));
    }

    /// Ten pixels per character, Hebrew from right to left.
    struct Blocks;
    impl Shaper for Blocks {
        fn line(&self, s: &str, rtl: bool) -> Line {
            let n = s.chars().count() as i32;
            let cell = |i: i32| if rtl { ((n - 1 - i) * 10, (n - i) * 10, true) } else { (i * 10, i * 10 + 10, false) };
            Line { glyphs: vec![], cells: (0..n).map(cell).collect(), width: n * 10 }
        }
        fn fit(&self, _s: &str, _rtl: bool, width: i32) -> usize {
            width as usize / 10
        }
        fn paint(&self, s: &str, _rtl: bool, _ink: u32) -> Option<Picture> {
            Some(Picture {
                left: 0,
                top: -1,
                w: s.chars().count() as i32 * 10,
                px: vec![[64, 0, 0, 128]; s.chars().count() * 10],
            })
        }
    }

    fn shaped(w: i32) -> TextBox {
        let face = Face { font: Rc::new(Font::ui()), bold: false, smooth: false, shaper: Some(Rc::new(Blocks)) };
        TextBox::new(Rect::new(10, 10, w, 13), face, false)
    }

    #[test]
    fn arrows_point_the_right_way_in_right_to_left_text() {
        let mut t = shaped(100);
        t.insert("אבגד", 500);
        assert_eq!(t.caret_pos().0, 10 + 60);
        t.key(Key::Right, false, false, 500);
        assert_eq!(t.caret_pos().0, 10 + 70);
        t.key(Key::Left, true, false, 500);
        assert_eq!((t.selected().as_str(), t.selection_rects()), ("ד", vec![((70, 10), 10)]));
        t.click((10 + 99, 12), false);
        assert_eq!(t.selection(), (0, 0));
        t.key(Key::End, false, false, 500);
        t.key(Key::Backspace, false, false, 500);
        assert_eq!(t.text.len(), 3);
    }

    #[test]
    fn long_shaped_lines_wrap() {
        let mut t = shaped(30);
        t.insert("אבגדה\nx", 500);
        assert_eq!(t.lines(), [(0, 3), (3, 5), (6, 7)]);
    }

    #[test]
    fn composing_replaces_itself_until_done() {
        let mut t = tb(300);
        t.insert("ab", 500);
        t.key(Key::Left, false, false, 500);
        t.compose("n", 1, 500);
        t.compose("ni", 1, 500);
        assert_eq!((t.text.iter().collect::<String>().as_str(), t.marked(), t.selection()), ("anib", Some((1, 3)), (2, 2)));
        t.insert("N", 500);
        assert_eq!((t.text.iter().collect::<String>().as_str(), t.marked(), t.selection()), ("aNb", None, (2, 2)));
        t.compose("x", 1, 500);
        t.compose("", 0, 500);
        assert_eq!((t.text.iter().collect::<String>().as_str(), t.marked()), ("aNb", None));
    }

    #[test]
    fn emoji_are_never_split() {
        let mut t = tb(300);
        t.insert("a👍🏽e\u{301}", 500);
        t.key(Key::Backspace, false, false, 500);
        assert_eq!(t.text.last(), Some(&'e'));
        t.key(Key::Backspace, false, false, 500);
        t.key(Key::Left, false, false, 500);
        assert_eq!(t.selection(), (1, 1));
        t.key(Key::Delete, false, false, 500);
        assert_eq!(t.text, ['a']);
    }

    #[test]
    fn smooth_text_blends_with_the_picture() {
        let mut t = shaped(100);
        t.face.smooth = true;
        assert_eq!((t.lines(), t.caret_pos()), (vec![(0, 0)], (10, 10)), "empty at first");
        t.insert("\n", 500);
        assert_eq!(t.lines().len(), 2);
        t.key(Key::Backspace, false, false, 500);
        t.insert("ab", 500);
        let y = 10 + t.face.font.ascent - 1;
        let mut d = Bitmap::new(200, 60, 0xFFFFFF);
        t.draw(&mut d, 0, None);
        assert_eq!((d.get(9, y), d.get(10, y), d.get(29, y), d.get(30, y)), (0xFFFFFF, 0xBF7F7F, 0xBF7F7F, 0xFFFFFF));
        // Black and white pictures only get plain pixels.
        let mut d = Bitmap::new(200, 60, 0xFFFFFF);
        d.mono = true;
        t.draw(&mut d, 0, None);
        assert!(d.px.iter().all(|&c| c == 0xFFFFFF || c == 0));
    }
}
