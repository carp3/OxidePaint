//! The document bitmap and GDI-style raster operations.

use crate::surface::Rect;

#[derive(Clone, Debug, PartialEq)]
pub struct Bitmap {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    /// 1-bpp "black and white" document: grey drawing colours become dither patterns.
    pub mono: bool,
}

const BAYER: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

pub fn luma(c: u32) -> u32 {
    ((c >> 16 & 255) * 77 + (c >> 8 & 255) * 151 + (c & 255) * 28) >> 8
}

/// Colour `c` as it appears at (x, y) on a black-and-white device.
pub fn dither_mono(c: u32, x: i32, y: i32) -> u32 {
    if luma(c) > BAYER[(y & 3) as usize][(x & 3) as usize] * 16 + 7 { 0xFFFFFF } else { 0 }
}

impl Bitmap {
    pub fn new(w: i32, h: i32, c: u32) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        Bitmap { w, h, px: vec![c; (w * h) as usize], mono: false }
    }
    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }
    #[inline]
    pub fn inside(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h
    }
    #[inline]
    pub fn get(&self, x: i32, y: i32) -> u32 {
        if self.inside(x, y) { self.px[(y * self.w + x) as usize] } else { 0xFFFFFF }
    }
    #[inline]
    pub fn put(&mut self, x: i32, y: i32, c: u32) {
        if self.inside(x, y) {
            self.px[(y * self.w + x) as usize] = if self.mono { dither_mono(c, x, y) } else { c };
        }
    }
    pub fn fill(&mut self, r: Rect, c: u32) {
        let r = r.intersect(&self.bounds());
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                self.put(x, y, c);
            }
        }
    }
    pub fn crop(&self, r: Rect) -> Bitmap {
        let mut o = Bitmap::new(r.w, r.h, 0xFFFFFF);
        for y in 0..o.h {
            for x in 0..o.w {
                o.px[(y * o.w + x) as usize] = self.get(r.x + x, r.y + y);
            }
        }
        o.mono = self.mono;
        o
    }
    /// Same picture on a canvas of another size; new area takes colour `bg`.
    pub fn resized(&self, w: i32, h: i32, bg: u32) -> Bitmap {
        let mut o = Bitmap::new(w, h, 0xFFFFFF);
        o.mono = self.mono;
        o.fill(o.bounds(), bg);
        let n = self.w.min(o.w) as usize;
        for y in 0..self.h.min(o.h) {
            let (a, b) = ((y * o.w) as usize, (y * self.w) as usize);
            o.px[a..a + n].copy_from_slice(&self.px[b..b + n]);
        }
        o
    }

    pub fn flip_h(&mut self) {
        let w = self.w as usize;
        self.px.chunks_mut(w).for_each(|r| r.reverse());
    }
    pub fn flip_v(&mut self) {
        self.flip_h();
        self.px.reverse();
    }
    /// Clockwise rotation by a multiple of 90 degrees.
    pub fn rotated(&self, deg: i32) -> Bitmap {
        let turns = (deg / 90).rem_euclid(4);
        let (w, h) = if turns % 2 == 1 { (self.h, self.w) } else { (self.w, self.h) };
        let mut o = Bitmap::new(w, h, 0xFFFFFF);
        o.mono = self.mono;
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = match turns {
                    1 => (y, self.h - 1 - x),
                    2 => (self.w - 1 - x, self.h - 1 - y),
                    3 => (self.w - 1 - y, x),
                    _ => (x, y),
                };
                o.px[(y * w + x) as usize] = self.get(sx, sy);
            }
        }
        o
    }
    pub fn invert(&mut self) {
        self.px.iter_mut().for_each(|p| *p ^= 0xFFFFFF);
    }
    /// StretchBlt with COLORONCOLOR (nearest neighbour).
    pub fn stretched(&self, w: i32, h: i32) -> Bitmap {
        let mut o = Bitmap::new(w, h, 0xFFFFFF);
        o.mono = self.mono;
        for y in 0..o.h {
            let sy = (y as i64 * self.h as i64 / o.h as i64) as i32;
            for x in 0..o.w {
                let sx = (x as i64 * self.w as i64 / o.w as i64) as i32;
                o.px[(y * o.w + x) as usize] = self.get(sx, sy);
            }
        }
        o
    }
    /// Shears by whole-degree angles, horizontal first, growing the canvas.
    pub fn skewed(&self, hdeg: i32, vdeg: i32, bg: u32) -> Bitmap {
        let mut cur = self.clone();
        if hdeg != 0 {
            let t = (hdeg as f64).to_radians().tan();
            let extra = (cur.h as f64 * t.abs()) as i32;
            let mut o = Bitmap::new(cur.w + extra, cur.h, bg);
            for y in 0..cur.h {
                let d = if t > 0.0 { ((cur.h - 1 - y) as f64 * t) as i32 } else { (y as f64 * -t) as i32 };
                for x in 0..cur.w {
                    o.px[(y * o.w + x + d.min(extra)) as usize] = cur.get(x, y);
                }
            }
            cur = o;
        }
        if vdeg != 0 {
            let t = (vdeg as f64).to_radians().tan();
            let extra = (cur.w as f64 * t.abs()) as i32;
            let mut o = Bitmap::new(cur.w, cur.h + extra, bg);
            for x in 0..cur.w {
                let d = if t > 0.0 { ((cur.w - 1 - x) as f64 * t) as i32 } else { (x as f64 * -t) as i32 };
                for y in 0..cur.h {
                    o.px[((y + d.min(extra)) * o.w + x) as usize] = cur.get(x, y);
                }
            }
            cur = o;
        }
        cur.mono = self.mono;
        cur
    }
    pub fn to_mono(&mut self) {
        for y in 0..self.h {
            for x in 0..self.w {
                let i = (y * self.w + x) as usize;
                self.px[i] = if luma(self.px[i]) >= 128 { 0xFFFFFF } else { 0 };
            }
        }
        self.mono = true;
    }

    /// ExtFloodFill(FLOODFILLSURFACE): replaces the 4-connected area under (x, y).
    pub fn flood(&mut self, x: i32, y: i32, c: u32) {
        if !self.inside(x, y) {
            return;
        }
        let old = self.get(x, y);
        if !self.mono && old == c {
            return;
        }
        let mut seen = vec![false; self.px.len()];
        let mut stack = vec![(x, y)];
        while let Some((x, y)) = stack.pop() {
            let row = y * self.w;
            let open = |s: &Self, seen: &[bool], x: i32| {
                x >= 0 && x < s.w && !seen[(row + x) as usize] && s.px[(row + x) as usize] == old
            };
            if !open(self, &seen, x) {
                continue;
            }
            let (mut a, mut b) = (x, x);
            while open(self, &seen, a - 1) {
                a -= 1;
            }
            while open(self, &seen, b + 1) {
                b += 1;
            }
            for i in a..=b {
                seen[(row + i) as usize] = true;
            }
            for ny in [y - 1, y + 1] {
                if ny < 0 || ny >= self.h {
                    continue;
                }
                let mut run = false;
                for i in a..=b {
                    let k = (ny * self.w + i) as usize;
                    let ok = !seen[k] && self.px[k] == old;
                    if ok && !run {
                        stack.push((i, ny));
                    }
                    run = ok;
                }
            }
        }
        for (i, _) in seen.iter().enumerate().filter(|s| *s.1) {
            self.put(i as i32 % self.w, i as i32 / self.w, c);
        }
    }
}

pub type Pt = (i32, i32);

/// Bresenham from `a` to `b`, both ends included.
pub fn line_points(a: Pt, b: Pt, mut f: impl FnMut(i32, i32)) {
    let (dx, dy) = ((b.0 - a.0).abs(), -(b.1 - a.1).abs());
    let (sx, sy) = (if a.0 < b.0 { 1 } else { -1 }, if a.1 < b.1 { 1 } else { -1 });
    let (mut x, mut y, mut e) = (a.0, a.1, dx + dy);
    loop {
        f(x, y);
        if (x, y) == b {
            return;
        }
        let e2 = 2 * e;
        if e2 >= dy {
            e += dy;
            x += sx;
        }
        if e2 <= dx {
            e += dx;
            y += sy;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nib {
    Round,
    Square,
    /// Leans like "/".
    Slash,
    /// Leans like "\".
    Backslash,
}

/// Pixel offsets covered by a nib of the given size, centred on the pointer.
pub fn nib_offsets(shape: Nib, size: i32) -> Vec<Pt> {
    let h = size / 2;
    let mut v = vec![];
    for y in 0..size {
        for x in 0..size {
            let on = match shape {
                Nib::Square => true,
                Nib::Slash => x == size - 1 - y,
                Nib::Backslash => x == y,
                Nib::Round if size == 3 => x == 1 || y == 1,
                Nib::Round => {
                    let (dx, dy) = (2 * x + 1 - size, 2 * y + 1 - size);
                    size <= 2 || dx * dx + dy * dy <= size * size
                }
            };
            if on {
                v.push((x - h, y - h));
            }
        }
    }
    v
}

pub fn stroke(bm: &mut Bitmap, a: Pt, b: Pt, nib: &[Pt], c: u32) {
    let diagonal = nib.len() > 1 && {
        let ys: Vec<i32> = nib.iter().map(|p| p.1).collect();
        ys.windows(2).all(|w| w[0] != w[1])
    };
    let mut prev: Option<Pt> = None;
    line_points(a, b, |x, y| {
        for &(i, j) in nib {
            bm.put(x + i, y + j, c);
            // Calligraphic nibs sweep a solid parallelogram: close diagonal gaps.
            if diagonal && prev.is_some_and(|p| p.0 != x && p.1 != y) {
                bm.put(prev.unwrap().0 + i, y + j, c);
            }
        }
        prev = Some((x, y));
    });
}

/// A straight line as GDI draws it with a round pen: thin lines exactly,
/// wide ones as a slanted bar with the pen's shape at both ends. The offsets
/// and radii were fitted to lines drawn by the original program.
pub fn pen_line(bm: &mut Bitmap, a: Pt, b: Pt, width: i32, c: u32) {
    if width <= 1 {
        return line_points(a, b, |x, y| bm.put(x, y, c));
    }
    for &(i, j) in &nib_offsets(Nib::Round, width) {
        bm.put(a.0 + i, a.1 + j, c);
        bm.put(b.0 + i, b.1 + j, c);
    }
    let (dx, dy) = ((b.0 - a.0) as f64, (b.1 - a.1) as f64);
    let len = dx.hypot(dy);
    if len == 0.0 {
        return;
    }
    let falling = dx * dy > 0.0;
    let (ox, oy, r) = match (width, falling) {
        (2, true) => (0.5, 0.13, 0.8),
        (2, false) => (0.25, 0.25, 0.8),
        (3, true) => (0.375, 0.0, 1.5),
        (3, false) => (-0.25, -0.25, 1.45),
        (4, true) => (0.625, 0.375, 2.2),
        (4, false) => (0.25, 0.25, 2.15),
        (5, true) => (0.0, -0.125, 2.5),
        (5, false) => (-0.25, -0.25, 2.3),
        (w, _) if w % 2 == 0 => (0.375, 0.375, w as f64 / 2.0),
        (w, _) => (0.0, 0.0, w as f64 / 2.0 - 0.05),
    };
    let m = width / 2 + 2;
    let area = Rect::span(a, b).inset(-m, -m).intersect(&bm.bounds());
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            let (px, py) = (x as f64 + ox - a.0 as f64, y as f64 + oy - a.1 as f64);
            let along = (px * dx + py * dy) / len;
            let across = (px * dy - py * dx) / len;
            if (0.0..=len).contains(&along) && across.abs() <= r + 1e-9 {
                bm.put(x, y, c);
            }
        }
    }
}

/// Shape membership test for rectangle / rounded rectangle / ellipse interiors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Rect,
    RoundRect,
    Ellipse,
}

/// Horizontal inset of a shape's edge on row `y` of a `w`x`h` box.
fn row_inset(shape: Shape, w: i32, h: i32, y: i32, corner: i32) -> i32 {
    let (ew, eh) = match shape {
        Shape::Rect => return 0,
        Shape::Ellipse => (w, h),
        Shape::RoundRect => ((corner + 1).min(w), (corner + 1).min(h)),
    };
    let ey = if y < eh / 2 {
        y
    } else if y >= h - (eh - eh / 2) {
        eh - (h - y)
    } else {
        return 0;
    };
    let t = (2 * ey + 1 - eh) as f64 / eh as f64;
    let half = (1.0 - t * t).max(0.0).sqrt() * ew as f64 / 2.0;
    ((ew as f64 / 2.0 - half + 0.5).floor() as i32).clamp(0, (ew - 1) / 2)
}

/// Draws a bounded shape the way GDI does with a PS_INSIDEFRAME pen.
pub fn draw_shape(bm: &mut Bitmap, shape: Shape, r: Rect, pen: Option<(i32, u32)>, fill: Option<u32>) {
    if r.is_empty() {
        return;
    }
    let inset = |y: i32| if y < 0 || y >= r.h { i32::MAX } else { row_inset(shape, r.w, r.h, y, 16) };
    let pw = pen.map_or(0, |p| p.0);
    let inner = r.inset(pw, pw);
    for y in 0..r.h {
        let a = inset(y);
        for x in a..r.w - a {
            let edge = pw > 0
                && if pw == 1 {
                    let up = inset(y - 1);
                    let dn = inset(y + 1);
                    x == a || x == r.w - 1 - a || x < up || x < dn || x >= r.w - up.min(r.w) || x >= r.w - dn.min(r.w)
                } else {
                    let (ix, iy) = (x - pw, y - pw);
                    if inner.is_empty() || iy < 0 || iy >= inner.h {
                        true
                    } else {
                        let k = row_inset(shape, inner.w, inner.h, iy, (16 - 2 * pw).max(1));
                        ix < k || ix >= inner.w - k
                    }
                };
            if edge {
                bm.put(r.x + x, r.y + y, pen.unwrap().1);
            } else if let Some(c) = fill {
                bm.put(r.x + x, r.y + y, c);
            }
        }
    }
}

/// Even-odd polygon scan conversion; `f` receives each interior pixel.
pub fn fill_polygon(pts: &[Pt], mut f: impl FnMut(i32, i32)) {
    if pts.len() < 3 {
        return;
    }
    let y0 = pts.iter().map(|p| p.1).min().unwrap();
    let y1 = pts.iter().map(|p| p.1).max().unwrap();
    for y in y0..=y1 {
        let mut xs: Vec<f64> = vec![];
        for i in 0..pts.len() {
            let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
            if (p.1 <= y) != (q.1 <= y) {
                xs.push(p.0 as f64 + (y - p.1) as f64 * (q.0 - p.0) as f64 / (q.1 - p.1) as f64);
            }
        }
        xs.sort_by(f64::total_cmp);
        for s in xs.as_chunks::<2>().0 {
            for x in s[0].ceil() as i32..=s[1].floor() as i32 {
                f(x, y);
            }
        }
    }
}

/// Flattened cubic Bezier through GDI's PolyBezier control points.
pub fn bezier_points(p: [Pt; 4]) -> Vec<Pt> {
    let len: f64 = p.windows(2).map(|w| ((w[1].0 - w[0].0) as f64).hypot((w[1].1 - w[0].1) as f64)).sum();
    let n = (len / 4.0).clamp(8.0, 200.0) as i32;
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            let f = |a: i32, b: i32, c: i32, d: i32| {
                (u * u * u * a as f64 + 3.0 * u * u * t * b as f64 + 3.0 * u * t * t * c as f64 + t * t * t * d as f64).round()
                    as i32
            };
            (f(p[0].0, p[1].0, p[2].0, p[3].0), f(p[0].1, p[1].1, p[2].1, p[3].1))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn art(b: &Bitmap) -> Vec<String> {
        (0..b.h).map(|y| (0..b.w).map(|x| if b.get(x, y) == 0 { '#' } else { '.' }).collect()).collect()
    }

    #[test]
    fn nibs_match_the_original_shapes() {
        let show = |n: Nib, s: i32| {
            let mut b = Bitmap::new(s, s, 0xFFFFFF);
            nib_offsets(n, s).iter().for_each(|p| b.put(p.0 + s / 2, p.1 + s / 2, 0));
            art(&b)
        };
        assert_eq!(show(Nib::Round, 4), [".##.", "####", "####", ".##."]);
        assert_eq!(show(Nib::Round, 7)[0], "..###..");
        assert_eq!(show(Nib::Round, 7)[1], ".#####.");
        assert_eq!(show(Nib::Slash, 3), ["..#", ".#.", "#.."]);
        assert_eq!(show(Nib::Square, 2), ["##", "##"]);
    }

    #[test]
    fn rect_and_ellipse_stay_inside_their_box() {
        for shape in [Shape::Rect, Shape::RoundRect, Shape::Ellipse] {
            for (w, h) in [(1, 1), (2, 7), (9, 9), (40, 23), (5, 60)] {
                for pw in 1..=5 {
                    let mut b = Bitmap::new(w + 4, h + 4, 0xFFFFFF);
                    draw_shape(&mut b, shape, Rect::new(2, 2, w, h), Some((pw, 0)), None);
                    let a = art(&b);
                    assert!(a[0].bytes().chain(a[1].bytes()).all(|c| c == b'.'));
                    assert!(a[2].contains('#') && a[(h + 1) as usize].contains('#'), "{shape:?} {w}x{h} pen {pw}");
                    assert!(a.iter().any(|r| r.as_bytes()[2] == b'#'));
                    assert!(a.iter().any(|r| r.as_bytes()[(w + 1) as usize] == b'#'));
                }
            }
        }
    }

    #[test]
    fn outline_holds_a_flood_fill() {
        for shape in [Shape::RoundRect, Shape::Ellipse] {
            for (w, h) in [(9, 9), (31, 18), (60, 12), (100, 77)] {
                let mut b = Bitmap::new(w + 2, h + 2, 0xFFFFFF);
                draw_shape(&mut b, shape, Rect::new(1, 1, w, h), Some((1, 0)), None);
                b.flood(0, 0, 0xFF0000);
                assert_eq!(b.get(w / 2, h / 2), 0xFFFFFF, "{shape:?} {w}x{h} leaked");
            }
        }
    }

    #[test]
    fn flood_is_four_connected() {
        let mut b = Bitmap::new(3, 3, 0xFFFFFF);
        for p in [(0, 1), (1, 0), (2, 1), (1, 2)] {
            b.put(p.0, p.1, 0);
        }
        b.flood(1, 1, 0xFF);
        assert_eq!((b.get(1, 1), b.get(0, 0), b.get(2, 2)), (0xFF, 0xFFFFFF, 0xFFFFFF));
    }

    #[test]
    fn rotate_flip_stretch() {
        let mut b = Bitmap::new(3, 2, 0);
        (0..6).for_each(|i| b.px[i] = i as u32);
        assert_eq!(b.rotated(90).px, [3, 0, 4, 1, 5, 2]);
        assert_eq!(b.rotated(180).px, [5, 4, 3, 2, 1, 0]);
        assert_eq!(b.rotated(90).rotated(270), b);
        let mut v = b.clone();
        v.flip_v();
        assert_eq!(v.px, [3, 4, 5, 0, 1, 2]);
        assert_eq!(b.stretched(6, 2).px[..6], [0, 0, 1, 1, 2, 2]);
    }

    #[test]
    fn skew_grows_and_leans() {
        let b = Bitmap::new(10, 20, 0);
        let s = b.skewed(45, 0, 0xFFFFFF);
        assert!(s.w >= 29 && s.h == 20);
        assert_eq!((s.get(0, 0), s.get(0, 19)), (0xFFFFFF, 0));
        assert_eq!(b.skewed(0, 0, 0), b);
    }

    #[test]
    fn mono_dithers_grey() {
        let mut b = Bitmap::new(8, 8, 0xFFFFFF);
        b.mono = true;
        b.fill(b.bounds(), 0x808080);
        let n = b.px.iter().filter(|&&p| p == 0).count();
        assert!((24..=40).contains(&n), "{n}");
    }
}
