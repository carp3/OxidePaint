//! Installed fonts for the Text tool, and text arranged by Core Text.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::*;
use objc2_core_foundation::{CFAttributedString, CFIndex, CFRange, CFRetained, CFString, CFURL, CGAffineTransform, CGPoint};
use objc2_core_graphics::*;
use objc2_core_text::*;
use objc2_foundation::*;
use oxidepaint::font::{Font, Glyph};
use oxidepaint::text::{Face, FontSpec, Line, Picture, Shaper};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::NonNull;
use std::rc::Rc;

/// The font families macOS has, as it names them.
pub fn names(mtm: MainThreadMarker) -> Vec<String> {
    let all = NSFontManager::sharedFontManager(mtm).availableFontFamilies();
    let mut v: Vec<String> = all.iter().map(|s| s.to_string()).filter(|s| !s.starts_with('.')).collect();
    v.sort_by_key(|s| s.to_lowercase());
    v.dedup();
    v
}

pub fn load(mtm: MainThreadMarker, f: &FontSpec) -> Face {
    let ppem = f.size as f32 * 96.0 / 72.0;
    installed(mtm, f, ppem).unwrap_or_else(|| {
        let font = Rc::new(Font::fallback(ppem.round(), f.italic));
        let ns = NSFont::systemFontOfSize(ppem as f64);
        Face { font, bold: f.bold, smooth: f.smooth, shaper: Some(Rc::new(CoreText::new(ns, None, f.bold))) }
    })
}

/// NSFont and CTFont are toll-free bridged.
fn ct(ns: &NSFont) -> &CTFont {
    unsafe { &*(ns as *const NSFont as *const CTFont) }
}

fn installed(mtm: MainThreadMarker, f: &FontSpec, ppem: f32) -> Option<Face> {
    let m = NSFontManager::sharedFontManager(mtm);
    let family = NSString::from_str(&f.name);
    let mut want = NSFontTraitMask::empty();
    if f.bold {
        want |= NSFontTraitMask::BoldFontMask;
    }
    if f.italic {
        want |= NSFontTraitMask::ItalicFontMask;
    }
    let get = |t| m.fontWithFamily_traits_weight_size(&family, t, if f.bold { 9 } else { 5 }, ppem as f64);
    let ns = get(want).or_else(|| get(NSFontTraitMask::empty()))?;
    let has = m.traitsOfFont(&ns);
    let url: CFRetained<CFURL> = unsafe { ct(&ns).attribute(kCTFontURLAttribute) }?.downcast().ok()?;
    let path = url.to_file_path()?;
    let name = unsafe { ct(&ns).post_script_name() }.to_string();
    let data = std::fs::read(path).ok()?;
    let index = oxidepaint::font::face_index(&data, &name);
    let slant = f.italic && !has.contains(NSFontTraitMask::ItalicFontMask);
    let font = Rc::new(Font::from_data(data, index, ppem, slant)?);
    let bold = f.bold && !has.contains(NSFontTraitMask::BoldFontMask);
    let ns = if slant { lean(&ns) } else { ns };
    let shaper = Rc::new(CoreText::new(ns, Some((name, font.clone())), bold));
    Some(Face { font, bold, smooth: f.smooth, shaper: Some(shaper) })
}

/// An italic version of a font that has none.
fn lean(ns: &NSFont) -> Retained<NSFont> {
    let m = CGAffineTransform { a: 1.0, b: 0.0, c: 0.33, d: 1.0, tx: 0.0, ty: 0.0 };
    let f = unsafe { ct(ns).copy_with_attributes(0.0, &m, None) };
    unsafe { Retained::from_raw(CFRetained::into_raw(f).as_ptr().cast()) }.expect("font")
}

struct CoreText {
    ns: Retained<NSFont>,
    /// The chosen font, whose glyphs we draw ourselves, by PostScript name.
    own: Option<(String, Rc<Font>)>,
    /// There is no bold version, so everything is drawn twice.
    bold: bool,
    glyphs: RefCell<HashMap<(String, CGGlyph), Rc<Glyph>>>,
}

impl CoreText {
    fn new(ns: Retained<NSFont>, own: Option<(String, Rc<Font>)>, bold: bool) -> CoreText {
        CoreText { ns, own, bold, glyphs: Default::default() }
    }

    fn string(&self, s: &str, rtl: bool) -> Retained<NSAttributedString> {
        let style = NSMutableParagraphStyle::new();
        style.setBaseWritingDirection(if rtl { NSWritingDirection::RightToLeft } else { NSWritingDirection::LeftToRight });
        let (font, style): (&AnyObject, &AnyObject) = (&self.ns, &style);
        let yes = NSNumber::new_bool(true);
        // Core Text then uses the colour of the canvas.
        let canvas = unsafe { &*(kCTForegroundColorFromContextAttributeName as *const CFString as *const NSString) };
        let attrs = unsafe {
            NSDictionary::from_slices(&[NSFontAttributeName, NSParagraphStyleAttributeName, canvas], &[font, style, &yes])
        };
        unsafe {
            NSAttributedString::initWithString_attributes(NSAttributedString::alloc(), &NSString::from_str(s), Some(&attrs))
        }
    }

    fn glyph(&self, font: &CTFont, name: &str, id: CGGlyph) -> Rc<Glyph> {
        let key = (name.to_string(), id);
        if let Some(g) = self.glyphs.borrow().get(&key) {
            return g.clone();
        }
        let own = self.own.as_ref().filter(|o| o.0 == name).map(|o| o.1.glyph_by_id(id as u32));
        let g = Rc::new(own.filter(|g| !g.bits.is_empty()).unwrap_or_else(|| draw(font, id)));
        self.glyphs.borrow_mut().insert(key, g.clone());
        g
    }
}

/// NSAttributedString and CFAttributedString are toll-free bridged.
fn cf(s: &NSAttributedString) -> &CFAttributedString {
    unsafe { &*(s as *const NSAttributedString as *const CFAttributedString) }
}

/// Lets macOS draw a glyph from a font that only it can read, reduced to plain pixels.
fn draw(font: &CTFont, id: CGGlyph) -> Glyph {
    let empty = Glyph { adv: 0, left: 0, top: 0, w: 0, h: 0, bits: vec![] };
    let r = unsafe { font.bounding_rects_for_glyphs(CTFontOrientation::Default, NonNull::from(&id), std::ptr::null_mut(), 1) };
    if !(r.size.width > 0.0 && r.size.height > 0.0) || r.size.width > 4096.0 || r.size.height > 4096.0 {
        return empty;
    }
    let (x0, y0) = (r.origin.x.floor() as i32 - 1, r.origin.y.floor() as i32 - 1);
    let w = (r.origin.x + r.size.width).ceil() as i32 + 1 - x0;
    let h = (r.origin.y + r.size.height).ceil() as i32 + 1 - y0;
    let mut px = vec![0u8; (w * h * 4) as usize];
    let space = CGColorSpace::new_device_rgb();
    let info = CGImageAlphaInfo::PremultipliedLast.0;
    let (cw, ch) = (w as usize, h as usize);
    let Some(c) = (unsafe { CGBitmapContextCreate(px.as_mut_ptr().cast(), cw, ch, 8, cw * 4, space.as_deref(), info) }) else {
        return empty;
    };
    CGContext::set_should_smooth_fonts(Some(&c), false);
    let at = CGPoint::new(-x0 as f64, -y0 as f64);
    unsafe { font.draw_glyphs(NonNull::from(&id), NonNull::from(&at), 1, &c) };
    CGContext::flush(Some(&c));
    drop(c);
    let color = unsafe { font.symbolic_traits() }.contains(CTFontSymbolicTraits::TraitColorGlyphs);
    let solid = |x: i32, y: i32| (0..w).contains(&x) && (0..h).contains(&y) && px[((y * w + x) * 4 + 3) as usize] >= 110;
    // Emoji come out as line drawings: their outline and everything dark.
    let ink = |x: i32, y: i32| {
        let p = &px[((y * w + x) * 4) as usize..][..4];
        let light = p[0] as u32 * 3 + p[1] as u32 * 6 + p[2] as u32;
        let inside = solid(x - 1, y) && solid(x + 1, y) && solid(x, y - 1) && solid(x, y + 1);
        solid(x, y) && (!color || !inside || light < 1100)
    };
    let bits = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| ink(x, y)).collect();
    Glyph { adv: 0, left: x0, top: y0 + h, w, h, bits }
}

/// For every UTF-16 unit, the number of the character it belongs to.
fn units(s: &str) -> Vec<usize> {
    s.chars().enumerate().flat_map(|(i, c)| std::iter::repeat_n(i, c.len_utf16())).collect()
}

impl Shaper for CoreText {
    fn line(&self, s: &str, rtl: bool) -> Line {
        let text = self.string(s, rtl);
        let line = unsafe { CTLine::with_attributed_string(cf(&text)) };
        let units = units(s);
        let mut out = Line { cells: vec![(0, 0, rtl); s.chars().count()], ..Line::default() };
        let runs = unsafe { line.glyph_runs() };
        let runs = unsafe { runs.cast_unchecked::<CTRun>() }.to_vec();
        for run in runs {
            let n = unsafe { run.glyph_count() } as usize;
            if n == 0 {
                continue;
            }
            let all = CFRange { location: 0, length: 0 };
            let mut ids: Vec<CGGlyph> = vec![0; n];
            let mut at = vec![CGPoint::ZERO; n];
            let mut idx: Vec<CFIndex> = vec![0; n];
            let width = unsafe {
                run.glyphs(all, NonNull::new_unchecked(ids.as_mut_ptr()));
                run.positions(all, NonNull::new_unchecked(at.as_mut_ptr()));
                run.string_indices(all, NonNull::new_unchecked(idx.as_mut_ptr()));
                run.typographic_bounds(all, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
            };
            let left = at.iter().map(|p| p.x).fold(f64::MAX, f64::min);
            let right = left + width;
            let attrs = unsafe { run.attributes() };
            let key: &CFString = unsafe { kCTFontAttributeName };
            let font = unsafe { attrs.value((key as *const CFString).cast()) } as *const CTFont;
            let Some(font) = (unsafe { font.as_ref() }) else { continue };
            let name = unsafe { font.post_script_name() }.to_string();
            for (id, p) in ids.iter().zip(&at) {
                out.glyphs.push((p.x.round() as i32, p.y.round() as i32, self.glyph(font, &name, *id)));
            }

            // Glyphs that belong to the same characters share their cells.
            let back = unsafe { run.status() }.contains(CTRunStatus::RightToLeft);
            let range = unsafe { run.string_range() };
            let (lo, hi) = (range.location as usize, (range.location + range.length) as usize);
            let mut starts: Vec<(usize, f64)> = vec![];
            for (i, p) in idx.iter().zip(&at) {
                match starts.iter_mut().find(|q| q.0 == *i as usize) {
                    Some(q) => q.1 = q.1.min(p.x),
                    None => starts.push((*i as usize, p.x)),
                }
            }
            starts.sort_unstable_by_key(|q| q.0);
            for (k, &(i, x)) in starts.iter().enumerate() {
                let next = starts.get(k + 1);
                let to = next.map_or(hi, |q| q.0);
                let (x0, x1) =
                    if back { (x, if k == 0 { right } else { starts[k - 1].1 }) } else { (x, next.map_or(right, |q| q.1)) };
                let from = if k == 0 { lo.min(i) } else { i };
                let (Some(&a), Some(&b)) = (units.get(from), units.get(to - 1)) else { continue };
                let step = (x1.max(x0) - x0) / (b + 1 - a) as f64;
                for (k, cell) in out.cells[a..=b].iter_mut().enumerate() {
                    let j = if back { b - a - k } else { k } as f64;
                    *cell = ((x0 + step * j).round() as i32, (x0 + step * (j + 1.0)).round() as i32, back);
                }
            }
            out.width = out.width.max(right.round() as i32);
        }
        out
    }

    fn paint(&self, s: &str, rtl: bool, ink: u32) -> Option<Picture> {
        let text = self.string(s, rtl);
        let line = unsafe { CTLine::with_attributed_string(cf(&text)) };
        let (mut up, mut down) = (0.0, 0.0);
        let width = unsafe { line.typographic_bounds(&mut up, &mut down, std::ptr::null_mut()) };
        // Swashes and accents may reach beyond the line's own space.
        let pad = ((up + down) / 2.0).ceil() as i32 + 1;
        let (up, down) = (up.ceil() as i32 + pad, down.ceil() as i32 + pad);
        let (w, h) = (width.ceil() as i32 + 2 * pad, up + down);
        if w > 20000 || h > 20000 {
            return None;
        }
        let mut px = vec![[0u8; 4]; (w * h) as usize];
        let space = CGColorSpace::new_device_rgb();
        let info = CGImageAlphaInfo::PremultipliedLast.0;
        let (cw, ch) = (w as usize, h as usize);
        let c = unsafe { CGBitmapContextCreate(px.as_mut_ptr().cast(), cw, ch, 8, cw * 4, space.as_deref(), info) }?;
        CGContext::set_should_smooth_fonts(Some(&c), false);
        CGContext::set_should_subpixel_position_fonts(Some(&c), true);
        CGContext::set_should_subpixel_quantize_fonts(Some(&c), false);
        let part = |n: u32| (ink >> n & 0xFF) as f64 / 255.0;
        CGContext::set_rgb_fill_color(Some(&c), part(16), part(8), part(0), 1.0);
        for i in 0..=self.bold as i32 {
            CGContext::set_text_position(Some(&c), (pad + i) as f64, down as f64);
            unsafe { line.draw(&c) };
        }
        CGContext::flush(Some(&c));
        drop(c);
        Some(Picture { left: -pad, top: -up, w, px })
    }

    fn fit(&self, s: &str, rtl: bool, width: i32) -> usize {
        let text = self.string(s, rtl);
        let setter = unsafe { CTTypesetter::with_attributed_string(cf(&text)) };
        let n = unsafe { setter.suggest_line_break(0, width as f64) } as usize;
        units(s).get(n).copied().unwrap_or_else(|| s.chars().count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arial(size: f64) -> CoreText {
        CoreText::new(NSFont::fontWithName_size(&NSString::from_str("Arial"), size).unwrap(), None, false)
    }

    #[test]
    fn persian_joins_and_runs_right_to_left() {
        let f = arial(32.0);
        let l = f.line("سلام", true);
        assert_eq!(l.cells.len(), 4);
        assert!(l.cells.iter().all(|c| c.2 && c.0 < c.1));
        assert!(l.cells.windows(2).all(|w| w[1].1 <= w[0].0 + 1), "first letter on the right");
        let apart: i32 = "سلام".chars().map(|c| f.line(&c.to_string(), true).width).sum();
        assert!(l.width < apart);
    }

    #[test]
    fn every_character_gets_a_place_and_a_picture() {
        let f = arial(20.0);
        for s in ["ab سلام 12 cd", "你好 abc", "👍🏽 é e\u{301}", "नमस्ते", "می\u{200C}شود", "abc   "]
        {
            let l = f.line(s, false);
            assert_eq!(l.cells.len(), s.chars().count(), "{s}");
            assert!(l.cells.iter().all(|c| c.0 >= 0 && c.1 <= l.width + 1), "{s} {:?}", l.cells);
            assert!(l.glyphs.iter().any(|g| !g.2.bits.is_empty()), "{s}");
        }
        assert_eq!(f.line("", false).width, 0);
    }

    #[test]
    fn long_text_is_broken_at_spaces() {
        let f = arial(20.0);
        let s = "این یک نوشته آزمایشی است";
        let n = f.fit(s, true, 100);
        assert!(n > 0 && n < s.chars().count());
        assert_eq!(s.chars().nth(n - 1), Some(' '));
        assert_eq!(f.fit(s, true, 5000), s.chars().count());
    }

    #[test]
    fn smooth_text_has_the_chosen_colour_and_soft_edges() {
        let f = arial(32.0);
        let p = f.paint("سلام A", true, 0x0000FF).unwrap();
        assert!(p.px.contains(&[0, 0, 255, 255]));
        assert!(p.px.iter().any(|c| c[3] > 20 && c[3] < 235));
        assert!(p.px.iter().all(|c| c[0] == 0 && c[2] <= c[3]));
        let emoji = f.paint("😀", false, 0).unwrap();
        assert!(emoji.px.iter().any(|c| c[0] > 200 && c[2] < 120), "emoji are in colour");
    }
}
