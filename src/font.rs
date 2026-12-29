//! Monochrome text rendering.
//!
//! The original drew its UI with hinted, non-antialiased glyphs. We run each
//! font's own TrueType instructions in monochrome mode and rasterise the
//! result with dropout control, which reproduces that look pixel for pixel.

use crate::surface::Surface;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, Engine, HintingInstance, HintingOptions, OutlinePen, Target};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub struct Glyph {
    pub adv: i32,
    pub left: i32,
    /// Distance from the baseline up to the first row.
    pub top: i32,
    pub w: i32,
    pub h: i32,
    pub bits: Vec<bool>,
}

impl Glyph {
    /// Calls `put` for every set pixel, relative to the origin on the baseline.
    pub fn pixels(&self, mut put: impl FnMut(i32, i32)) {
        for (k, _) in self.bits.iter().enumerate().filter(|b| *b.1) {
            put(self.left + k as i32 % self.w, k as i32 / self.w - self.top);
        }
    }
}

pub struct Font {
    data: Vec<u8>,
    index: u32,
    ppem: f32,
    pub ascent: i32,
    pub descent: i32,
    synth_italic: bool,
    hint: Option<HintingInstance>,
    cache: RefCell<HashMap<char, Rc<Glyph>>>,
}

#[derive(Default)]
struct Flat {
    contours: Vec<Vec<(f32, f32)>>,
    last: (f32, f32),
}

impl OutlinePen for Flat {
    fn move_to(&mut self, x: f32, y: f32) {
        self.contours.push(vec![(x, y)]);
        self.last = (x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        if let Some(c) = self.contours.last_mut() {
            c.push((x, y));
        }
        self.last = (x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (x0, y0) = self.last;
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            let u = 1.0 - t;
            self.line_to(u * u * x0 + 2.0 * u * t * cx + t * t * x, u * u * y0 + 2.0 * u * t * cy + t * t * y);
        }
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let (x0, y0) = self.last;
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            let u = 1.0 - t;
            let f = |p0: f32, p1: f32, p2: f32, p3: f32| {
                u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3
            };
            self.line_to(f(x0, ax, bx, x), f(y0, ay, by, y));
        }
    }
    fn close(&mut self) {}
}

/// Pixels whose centres are inside, plus dropout control for thin features.
fn rasterize(contours: &[Vec<(f32, f32)>]) -> (i32, i32, i32, i32, Vec<bool>) {
    let pts = contours.iter().flatten();
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in pts {
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    if x0 > x1 {
        return (0, 0, 0, 0, vec![]);
    }
    let (l, r) = (x0.floor() as i32, x1.ceil() as i32 + 1);
    let (b, t) = (y0.floor() as i32, y1.ceil() as i32 + 1);
    let (w, h) = (r - l, t - b);
    let mut bits = vec![false; (w * h) as usize];
    for vertical in [false, true] {
        let (n, m) = if vertical { (w, h) } else { (h, w) };
        for i in 0..n {
            let c = i as f32 + 0.5 + if vertical { l } else { b } as f32 + 1.0 / 512.0;
            let mut xs: Vec<(f32, i32)> = vec![];
            for k in contours {
                for j in 0..k.len() {
                    let (p, q) = (k[j], k[(j + 1) % k.len()]);
                    let (pa, pb, qa, qb) = if vertical { (p.1, p.0, q.1, q.0) } else { (p.0, p.1, q.0, q.1) };
                    if (pb <= c) != (qb <= c) {
                        xs.push((pa + (c - pb) / (qb - pb) * (qa - pa), if qb > pb { 1 } else { -1 }));
                    }
                }
            }
            xs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut wind = 0;
            let mut start = 0.0;
            for (x, d) in xs {
                if wind == 0 {
                    start = x;
                }
                wind += d;
                if wind == 0 {
                    let o = if vertical { b } else { l } as f32;
                    let a = (start - o - 0.5).ceil() as i32;
                    let z = (x - o - 0.5).floor() as i32;
                    let mut set = |v: i32| {
                        if v >= 0 && v < m {
                            let (px, py) = if vertical { (i, v) } else { (v, i) };
                            bits[((h - 1 - py) * w + px) as usize] = true;
                        }
                    };
                    if a <= z {
                        if !vertical {
                            (a..=z).for_each(&mut set);
                        }
                    } else if x - start > 0.02 {
                        set(((start + x) / 2.0 - o).floor() as i32);
                    }
                }
            }
        }
    }
    (l, t, w, h, bits)
}

impl Font {
    pub fn from_data(data: Vec<u8>, index: u32, ppem: f32, synth_italic: bool) -> Option<Font> {
        let (ascent, descent, hint);
        {
            let f = FontRef::from_index(&data, index).ok()?;
            let m = f.metrics(Size::new(ppem), LocationRef::default());
            ascent = m.ascent.round() as i32;
            descent = (-m.descent).round() as i32;
            let opts = HintingOptions { engine: Engine::AutoFallback, target: Target::Mono };
            hint = HintingInstance::new(&f.outline_glyphs(), Size::new(ppem), LocationRef::default(), opts).ok();
        }
        Some(Font { data, index, ppem, ascent, descent, synth_italic, hint, cache: Default::default() })
    }

    /// A font every Mac has, at any size.
    pub fn fallback(ppem: f32, synth_italic: bool) -> Font {
        const DIR: &str = "/System/Library/Fonts";
        ["Supplemental/Microsoft Sans Serif.ttf", "Supplemental/Arial.ttf", "Geneva.ttf"]
            .iter()
            .filter_map(|p| std::fs::read(format!("{DIR}/{p}")).ok())
            .find_map(|d| Font::from_data(d, 0, ppem, synth_italic))
            .unwrap_or_else(|| panic!("no usable font found in {DIR}"))
    }

    /// The dialog and menu font, 8pt at 96 dpi.
    pub fn ui() -> Font {
        Font { ascent: 11, descent: 2, ..Font::fallback(11.0, false) }
    }

    pub fn height(&self) -> i32 {
        self.ascent + self.descent
    }

    pub fn glyph(&self, ch: char) -> Rc<Glyph> {
        if let Some(g) = self.cache.borrow().get(&ch) {
            return g.clone();
        }
        let g = Rc::new(self.render(ch));
        self.cache.borrow_mut().insert(ch, g.clone());
        g
    }

    fn gid(&self, ch: char) -> Option<GlyphId> {
        FontRef::from_index(&self.data, self.index).ok()?.charmap().map(ch)
    }

    /// Whether the font itself can show this character.
    pub fn has(&self, ch: char) -> bool {
        self.gid(ch).is_some_and(|g| g != GlyphId::NOTDEF) && (ch.is_whitespace() || !self.glyph(ch).bits.is_empty())
    }

    fn render(&self, ch: char) -> Glyph {
        self.glyph_by_id(self.gid(ch).unwrap_or_default().to_u32())
    }

    pub fn glyph_by_id(&self, id: u32) -> Glyph {
        let empty = Glyph { adv: (self.ppem / 3.0).round() as i32, left: 0, top: 0, w: 0, h: 0, bits: vec![] };
        let Ok(f) = FontRef::from_index(&self.data, self.index) else { return empty };
        let size = Size::new(self.ppem);
        let gid = GlyphId::new(id);
        let nominal = f.glyph_metrics(size, LocationRef::default()).advance_width(gid).unwrap_or(empty.adv as f32);
        let Some(o) = f.outline_glyphs().get(gid) else { return Glyph { adv: nominal.round() as i32, ..empty } };
        let mut pen = Flat::default();
        let mut adv = nominal;
        let ok = match &self.hint {
            Some(h) => match o.draw(DrawSettings::hinted(h, false), &mut pen) {
                Ok(m) => {
                    adv = m.advance_width.unwrap_or(nominal);
                    true
                }
                Err(_) => false,
            },
            None => false,
        };
        if !ok {
            pen = Flat::default();
            let _ = o.draw(DrawSettings::unhinted(size, LocationRef::default()), &mut pen);
        }
        if self.synth_italic {
            for p in pen.contours.iter_mut().flatten() {
                p.0 += p.1 * 0.33;
            }
        }
        let (left, top, w, h, bits) = rasterize(&pen.contours);
        Glyph { adv: adv.round() as i32, left, top, w, h, bits }
    }

    pub fn width(&self, s: &str, bold: bool) -> i32 {
        s.chars().map(|c| self.glyph(c).adv + bold as i32).sum()
    }

    /// Calls `put` for every set pixel; (x, y) is the top-left of the text cell.
    pub fn plot(&self, x: i32, y: i32, s: &str, bold: bool, mut put: impl FnMut(i32, i32)) -> i32 {
        let mut cx = x;
        for ch in s.chars() {
            let g = self.glyph(ch);
            g.pixels(|i, j| {
                let (px, py) = (cx + i, y + self.ascent + j);
                put(px, py);
                if bold {
                    put(px + 1, py);
                }
            });
            cx += g.adv + bold as i32;
        }
        cx - x
    }

    pub fn draw(&self, sf: &mut Surface, x: i32, y: i32, s: &str, c: u32, bold: bool) -> i32 {
        self.plot(x, y, s, bold, |px, py| sf.put(px, py, c))
    }

    /// Text with `&` mnemonics: the marked letter is underlined.
    pub fn draw_label(&self, sf: &mut Surface, x: i32, y: i32, s: &str, c: u32) -> i32 {
        let (text, pos) = split_mnemonic(s);
        if let Some(p) = pos {
            let before: String = text.chars().take(p).collect();
            if let Some(ch) = text.chars().nth(p) {
                let w = self.glyph(ch).adv;
                sf.hline(x + self.width(&before, false), y + self.ascent + 1, w, c);
            }
        }
        self.draw(sf, x, y, &text, c, false)
    }

    pub fn label_width(&self, s: &str) -> i32 {
        self.width(&split_mnemonic(s).0, false)
    }

    /// Shortens `s` with "..." to fit in `w` pixels.
    pub fn ellipsize(&self, s: &str, w: i32, bold: bool) -> String {
        if self.width(s, bold) <= w {
            return s.to_string();
        }
        let mut t: Vec<char> = s.chars().collect();
        while !t.is_empty() {
            t.pop();
            let c: String = t.iter().collect::<String>() + "...";
            if self.width(&c, bold) <= w {
                return c;
            }
        }
        String::new()
    }

    /// Greedy word wrap; explicit newlines are kept.
    pub fn wrap(&self, s: &str, w: i32) -> Vec<String> {
        let mut out = vec![];
        for para in s.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let t = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if self.width(&t, false) > w && !line.is_empty() {
                    out.push(std::mem::replace(&mut line, word.to_string()));
                } else {
                    line = t;
                }
            }
            out.push(line);
        }
        out
    }
}

/// Which face of a font collection has this PostScript name.
pub fn face_index(data: &[u8], name: &str) -> u32 {
    use skrifa::string::StringId;
    let has = |f: &FontRef| f.localized_strings(StringId::POSTSCRIPT_NAME).any(|s| s.chars().eq(name.chars()));
    (0..256).map_while(|i| FontRef::from_index(data, i).ok().map(|f| (i, f))).find(|(_, f)| has(f)).map_or(0, |(i, _)| i)
}

/// Splits "&File" into ("File", Some(0)); "&&" is a literal ampersand.
pub fn split_mnemonic(s: &str) -> (String, Option<usize>) {
    let mut out = String::new();
    let mut pos = None;
    let mut it = s.chars().peekable();
    let mut n = 0;
    while let Some(c) = it.next() {
        if c == '&' {
            match it.next() {
                Some('&') => out.push('&'),
                Some(d) => {
                    pos.get_or_insert(n);
                    out.push(d);
                }
                None => break,
            }
        } else {
            out.push(c);
        }
        n += 1;
    }
    (out, pos)
}

pub fn mnemonic(s: &str) -> Option<char> {
    let (t, p) = split_mnemonic(s);
    t.chars().nth(p?).map(|c| c.to_ascii_lowercase())
}
