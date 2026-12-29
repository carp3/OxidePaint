//! Print Preview, which takes over the main window like the original's.

use crate::app::{App, Glyph, caption_button};
use crate::image::Bitmap;
use crate::surface::*;

pub const PRINT: usize = 0;
pub const NEXT: usize = 1;
pub const PREV: usize = 2;
pub const TWO: usize = 3;
pub const ZOOM_IN: usize = 4;
pub const ZOOM_OUT: usize = 5;
pub const CLOSE: usize = 6;
const LABELS: [&str; 7] = ["&Print...", "&Next Page", "Pre&v Page", "&Two Page", "Zoom &In", "Zoom &Out", "&Close"];

/// Paper geometry in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub w: f64,
    pub h: f64,
    /// Left, top, right, bottom.
    pub margins: [f64; 4],
}

impl Page {
    /// Printable size of one page in picture pixels.
    pub fn cells(&self) -> (i32, i32) {
        let px = |v: f64| ((v / 72.0 * 96.0) as i32).max(1);
        (px(self.w - self.margins[0] - self.margins[2]), px(self.h - self.margins[1] - self.margins[3]))
    }
    /// Pages across and down needed for a picture.
    pub fn count(&self, b: &Bitmap) -> (i32, i32) {
        let (w, h) = self.cells();
        ((b.w + w - 1) / w, (b.h + h - 1) / h)
    }
}

pub struct Preview {
    pub page: Page,
    pub at: i32,
    pub two: bool,
    /// 0 fits the page in the window, 1 and 2 are closer.
    pub zoom: i32,
    pub scroll: (i32, i32),
    pub pressed: Option<usize>,
    pub inside: bool,
}

impl Preview {
    pub fn new(page: Page) -> Preview {
        Preview { page, at: 0, two: false, zoom: 0, scroll: (0, 0), pressed: None, inside: false }
    }

    fn total(&self, app: &App) -> i32 {
        let (a, b) = self.page.count(&app.doc);
        a * b
    }

    pub fn enabled(&self, b: usize, app: &App) -> bool {
        let shown = if self.two && self.zoom == 0 { 2 } else { 1 };
        match b {
            NEXT => self.at + shown < self.total(app),
            PREV => self.at > 0,
            TWO => self.zoom == 0,
            ZOOM_IN => self.zoom < 2,
            ZOOM_OUT => self.zoom > 0,
            _ => true,
        }
    }

    fn button(i: usize) -> Rect {
        crate::dialog::units([2 + 46 * i as i32, 2, 44, 12])
    }

    pub fn hit(&self, app: &App, x: i32, y: i32) -> Option<usize> {
        let c = Self::area(app);
        (0..7).find(|&i| Self::button(i).offset(c.x, c.y).contains(x, y) && self.enabled(i, app))
    }

    /// Everything below the caption; the menu bar is hidden during preview.
    fn area(app: &App) -> Rect {
        let c = app.client();
        Rect::new(c.x, c.y - 19, c.w, c.h + 19)
    }

    /// Carries out the bar's own buttons. Print and Close are the caller's.
    pub fn press(&mut self, i: usize, app: &App) {
        if !self.enabled(i, app) {
            return;
        }
        match i {
            NEXT => self.at += 1,
            PREV => self.at -= 1,
            TWO => self.two = !self.two,
            ZOOM_IN => self.zoom += 1,
            ZOOM_OUT => self.zoom -= 1,
            _ => {}
        }
        self.at = self.at.clamp(0, (self.total(app) - 1).max(0));
        self.scroll = (0, 0);
    }

    /// Mnemonic letter to button.
    pub fn key(ch: char) -> Option<usize> {
        LABELS.iter().position(|l| crate::font::mnemonic(l) == Some(ch.to_ascii_lowercase()))
    }

    pub fn render(&self, app: &App) -> Surface {
        let mut s = Surface::new(app.w, app.h, FACE);
        if !app.maximized {
            s.raised_window(s.bounds());
        }
        let c = app.caption();
        s.fill(c, if app.active { SEL } else { SHADOW });
        app.assets.app16.draw(&mut s, c.x + 2, c.y + 1);
        let title = app.font.ellipsize(&app.title(), c.w - 80, true);
        app.font.draw(&mut s, c.x + 20, c.y + 2, &title, if app.active { SELTEXT } else { FACE }, true);
        caption_button(&mut s, Rect::new(c.right() - 18, c.y + 2, 16, 14), Glyph::Close, false);

        let a = Self::area(app);
        for (i, l) in LABELS.iter().enumerate() {
            let l = if i == TWO && self.two { "&One Page" } else { l };
            let r = Self::button(i).offset(a.x, a.y);
            let down = self.pressed == Some(i) && self.inside;
            s.button(r, down);
            let (x, y) = (r.x + (r.w - app.font.label_width(l)) / 2 + down as i32, r.y + (r.h - 13) / 2 + down as i32);
            if self.enabled(i, app) {
                app.font.draw_label(&mut s, x, y, l, TEXT);
            } else {
                app.font.draw_label(&mut s, x + 1, y + 1, l, HILIGHT);
                app.font.draw_label(&mut s, x, y, l, SHADOW);
            }
        }
        let status = 22;
        let view = Rect::new(a.x, a.y + 26, a.w, a.h - 26 - status);
        s.sunken(view);
        let v = view.inset(2, 2);
        s.fill(v, SHADOW);
        let old = s.push_clip(v);
        let shown = if self.two && self.zoom == 0 { 2 } else { 1 };
        let (pw, ph) = (self.page.w, self.page.h);
        let fit = ((v.h - 20) as f64 / ph).min((v.w - 20 - 10 * (shown - 1)) as f64 / (pw * shown as f64));
        let k = fit.max(0.02) * [1.0, 2.0, 4.0][self.zoom as usize];
        let (w, h) = ((pw * k) as i32, (ph * k) as i32);
        let total = w * shown + 10 * (shown - 1);
        for i in 0..shown {
            let x = if total > v.w { v.x + 10 - self.scroll.0 } else { v.x + (v.w - total) / 2 } + i * (w + 10);
            let y = if h > v.h { v.y + 10 - self.scroll.1 } else { v.y + (v.h - h) / 2 };
            if self.at + i < self.total(app) {
                self.draw_page(&mut s, app, self.at + i, Rect::new(x, y, w, h), k);
            }
        }
        s.set_clip(old);
        let t = if shown == 2 && self.at + 2 <= self.total(app) {
            format!("Pages {}-{}", self.at + 1, self.at + 2)
        } else {
            format!("Page {}", self.at + 1)
        };
        s.thin_sunken(Rect::new(a.x, a.bottom() - 20, a.w, 19));
        app.font.draw(&mut s, a.x + 4, a.bottom() - 17, &t, TEXT, false);
        s
    }

    pub fn wheel(&mut self, dx: i32, dy: i32) {
        self.scroll = ((self.scroll.0 - dx).max(0), (self.scroll.1 - dy).max(0));
    }

    fn draw_page(&self, s: &mut Surface, app: &App, n: i32, r: Rect, k: f64) {
        s.fill(r.offset(3, 3), 0);
        s.fill(r, WINDOW);
        s.frame(r, 0);
        let (cw, ch) = self.page.cells();
        let (across, _) = self.page.count(&app.doc);
        let (sx, sy) = (n % across * cw, n / across * ch);
        // Picture pixels per preview pixel.
        let step = 96.0 / 72.0 / k;
        let (x0, y0) = (r.x + (self.page.margins[0] * k) as i32, r.y + (self.page.margins[1] * k) as i32);
        let part = |p: i32, whole: i32, off: i32| ((whole - off).min(p) as f64 / step).ceil() as i32;
        let clip = s.clip();
        for y in 0..part(ch, app.doc.h, sy) {
            for x in 0..part(cw, app.doc.w, sx) {
                if clip.contains(x0 + x, y0 + y) {
                    s.put(x0 + x, y0 + y, average(&app.doc, sx, sy, x, y, step));
                }
            }
        }
    }
}

/// Mean colour of the picture area behind one preview pixel.
fn average(b: &Bitmap, sx: i32, sy: i32, x: i32, y: i32, step: f64) -> u32 {
    let lo = |v: i32| (v as f64 * step) as i32;
    let (x0, y0) = (sx + lo(x), sy + lo(y));
    let (x1, y1) = ((sx + lo(x + 1)).max(x0 + 1).min(b.w), (sy + lo(y + 1)).max(y0 + 1).min(b.h));
    let (mut r, mut g, mut bl, mut n) = (0, 0, 0, 0);
    for j in y0..y1 {
        for i in x0..x1 {
            let c = b.get(i, j);
            r += c >> 16 & 255;
            g += c >> 8 & 255;
            bl += c & 255;
            n += 1;
        }
    }
    let mean = |sum: u32| sum.checked_div(n);
    match (mean(r), mean(g), mean(bl)) {
        (Some(r), Some(g), Some(b)) => r << 16 | g << 8 | b,
        _ => WINDOW,
    }
}
