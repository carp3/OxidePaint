//! Software pixel surface plus the classic 3D-edge drawing primitives.
//! Colours are `0xRRGGBB`.

pub const FACE: u32 = 0xC0C0C0;
pub const SHADOW: u32 = 0x808080;
pub const HILIGHT: u32 = 0xFFFFFF;
pub const LIGHT: u32 = 0xC0C0C0;
pub const DKSHADOW: u32 = 0x000000;
pub const TEXT: u32 = 0x000000;
pub const SEL: u32 = 0x000080;
pub const SELTEXT: u32 = 0xFFFFFF;
pub const WINDOW: u32 = 0xFFFFFF;
pub const APPWORK: u32 = 0x808080;
pub const DESKTOP: u32 = 0x008080;
pub const INFOBK: u32 = 0xFFFFE1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }
    /// Rectangle spanning two corner points, both inclusive.
    pub fn span(a: (i32, i32), b: (i32, i32)) -> Self {
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        Rect::new(x0, y0, x1 - x0 + 1, y1 - y0 + 1)
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    pub fn inset(&self, dx: i32, dy: i32) -> Self {
        Rect::new(self.x + dx, self.y + dy, self.w - 2 * dx, self.h - 2 * dy)
    }
    pub fn offset(&self, dx: i32, dy: i32) -> Self {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn intersect(&self, o: &Rect) -> Self {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let w = (self.right().min(o.right()) - x).max(0);
        let h = (self.bottom().min(o.bottom()) - y).max(0);
        Rect::new(x, y, w, h)
    }
    pub fn union(&self, o: &Rect) -> Self {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
}

#[derive(Clone, Debug)]
pub struct Surface {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    clip: Rect,
}

impl Surface {
    pub fn new(w: i32, h: i32, c: u32) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        Surface { w, h, px: vec![c; (w * h) as usize], clip: Rect::new(0, 0, w, h) }
    }
    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }
    pub fn clip(&self) -> Rect {
        self.clip
    }
    /// Intersects the clip with `r`; returns the previous clip for `set_clip`.
    pub fn push_clip(&mut self, r: Rect) -> Rect {
        let old = self.clip;
        self.clip = old.intersect(&r);
        old
    }
    pub fn set_clip(&mut self, r: Rect) {
        self.clip = r.intersect(&self.bounds());
    }
    #[inline]
    pub fn get(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x >= self.w || y >= self.h { 0 } else { self.px[(y * self.w + x) as usize] }
    }
    #[inline]
    pub fn put(&mut self, x: i32, y: i32, c: u32) {
        if self.clip.contains(x, y) {
            self.px[(y * self.w + x) as usize] = c;
        }
    }
    #[inline]
    pub fn xor(&mut self, x: i32, y: i32) {
        if self.clip.contains(x, y) {
            self.px[(y * self.w + x) as usize] ^= 0xFFFFFF;
        }
    }
    pub fn fill(&mut self, r: Rect, c: u32) {
        let r = r.intersect(&self.clip);
        for y in r.y..r.bottom() {
            let a = (y * self.w + r.x) as usize;
            self.px[a..a + r.w.max(0) as usize].fill(c);
        }
    }
    pub fn hline(&mut self, x: i32, y: i32, w: i32, c: u32) {
        self.fill(Rect::new(x, y, w, 1), c);
    }
    pub fn vline(&mut self, x: i32, y: i32, h: i32, c: u32) {
        self.fill(Rect::new(x, y, 1, h), c);
    }
    pub fn frame(&mut self, r: Rect, c: u32) {
        self.edge(r, c, c);
    }
    /// One-pixel edge: `tl` on top/left, `br` on bottom/right (which owns the corners).
    pub fn edge(&mut self, r: Rect, tl: u32, br: u32) {
        self.hline(r.x, r.y, r.w - 1, tl);
        self.vline(r.x, r.y, r.h - 1, tl);
        self.hline(r.x, r.bottom() - 1, r.w, br);
        self.vline(r.right() - 1, r.y, r.h, br);
    }
    pub fn xor_frame(&mut self, r: Rect) {
        for x in r.x..r.right() {
            self.xor(x, r.y);
            if r.h > 1 {
                self.xor(x, r.bottom() - 1);
            }
        }
        for y in r.y + 1..r.bottom() - 1 {
            self.xor(r.x, y);
            if r.w > 1 {
                self.xor(r.right() - 1, y);
            }
        }
    }
    /// DrawFocusRect: XOR checkerboard outline.
    pub fn focus_rect(&mut self, r: Rect) {
        self.dotted(r, |s, x, y| s.xor(x, y));
    }
    fn dotted(&mut self, r: Rect, mut f: impl FnMut(&mut Self, i32, i32)) {
        for x in r.x..r.right() {
            for y in [r.y, r.bottom() - 1] {
                if (x + y) & 1 == 0 {
                    f(self, x, y);
                }
            }
        }
        for y in r.y + 1..r.bottom() - 1 {
            for x in [r.x, r.right() - 1] {
                if (x + y) & 1 == 0 {
                    f(self, x, y);
                }
            }
        }
    }
    /// 50% checkerboard used behind pushed-in buttons and scrollbar tracks.
    pub fn dither(&mut self, r: Rect, a: u32, b: u32) {
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                self.put(x, y, if (x + y) & 1 == 0 { a } else { b });
            }
        }
    }
    /// Raised window frame (EDGE_RAISED).
    pub fn raised_window(&mut self, r: Rect) {
        self.edge(r, LIGHT, DKSHADOW);
        self.edge(r.inset(1, 1), HILIGHT, SHADOW);
    }
    /// Push button.
    pub fn button(&mut self, r: Rect, pushed: bool) {
        self.fill(r, FACE);
        if pushed {
            self.edge(r, DKSHADOW, HILIGHT);
            self.edge(r.inset(1, 1), SHADOW, LIGHT);
        } else {
            self.edge(r, HILIGHT, DKSHADOW);
            self.edge(r.inset(1, 1), LIGHT, SHADOW);
        }
    }
    /// WS_EX_CLIENTEDGE.
    pub fn sunken(&mut self, r: Rect) {
        self.edge(r, SHADOW, HILIGHT);
        self.edge(r.inset(1, 1), DKSHADOW, LIGHT);
    }
    pub fn thin_sunken(&mut self, r: Rect) {
        self.edge(r, SHADOW, HILIGHT);
    }
    pub fn etched(&mut self, r: Rect) {
        self.edge(r, SHADOW, HILIGHT);
        self.edge(r.inset(1, 1), HILIGHT, SHADOW);
    }
    pub fn blit(&mut self, src: &Surface, dx: i32, dy: i32) {
        self.blit_part(src, src.bounds(), dx, dy);
    }
    pub fn blit_part(&mut self, src: &Surface, sr: Rect, dx: i32, dy: i32) {
        let d = Rect::new(dx, dy, sr.w, sr.h).intersect(&self.clip);
        for y in d.y..d.bottom() {
            for x in d.x..d.right() {
                let (sx, sy) = (sr.x + x - dx, sr.y + y - dy);
                if sx >= 0 && sy >= 0 && sx < src.w && sy < src.h {
                    self.px[(y * self.w + x) as usize] = src.px[(sy * src.w + sx) as usize];
                }
            }
        }
    }
    pub fn gradient(&mut self, r: Rect, a: u32, b: u32) {
        let ch = |c: u32, s: u32| (c >> s & 255) as i32;
        for x in 0..r.w {
            let mix = |s| ((ch(a, s) + (ch(b, s) - ch(a, s)) * x / r.w.max(1)) as u32) << s;
            self.vline(r.x + x, r.y, r.h, mix(16) | mix(8) | mix(0));
        }
    }
    /// Small monochrome glyph given as rows of `#`/`.` characters.
    pub fn glyph(&mut self, x: i32, y: i32, rows: &[&str], c: u32) {
        for (j, row) in rows.iter().enumerate() {
            for (i, ch) in row.bytes().enumerate() {
                if ch == b'#' {
                    self.put(x + i as i32, y + j as i32, c);
                }
            }
        }
    }
}

/// Palette-free image with optional transparency, used for icons and cursors.
#[derive(Clone, Debug, Default)]
pub struct Sprite {
    pub w: i32,
    pub h: i32,
    pub px: Vec<Option<u32>>,
    pub hot: (i32, i32),
}

impl Sprite {
    pub fn get(&self, x: i32, y: i32) -> Option<u32> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h { None } else { self.px[(y * self.w + x) as usize] }
    }
    pub fn draw(&self, s: &mut Surface, x: i32, y: i32) {
        self.draw_part(s, Rect::new(0, 0, self.w, self.h), x, y);
    }
    pub fn draw_part(&self, s: &mut Surface, r: Rect, x: i32, y: i32) {
        for j in 0..r.h {
            for i in 0..r.w {
                if let Some(c) = self.get(r.x + i, r.y + j) {
                    s.put(x + i, y + j, c);
                }
            }
        }
    }
    /// Draws with black/white remapped, the way GDI recolours monochrome bitmaps.
    pub fn draw_mono(&self, s: &mut Surface, r: Rect, x: i32, y: i32, ink: u32) {
        for j in 0..r.h {
            for i in 0..r.w {
                if self.get(r.x + i, r.y + j) == Some(0) {
                    s.put(x + i, y + j, ink);
                }
            }
        }
    }
}
