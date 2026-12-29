//! BMP/DIB reading and writing (1, 4, 8 and 24 bits per pixel).

use crate::image::{Bitmap, luma};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Mono,
    Color16,
    Color256,
    Color24,
}

impl Depth {
    pub fn bits(self) -> u16 {
        match self {
            Depth::Mono => 1,
            Depth::Color16 => 4,
            Depth::Color256 => 8,
            Depth::Color24 => 24,
        }
    }
}

const VGA16: [u32; 16] = [
    0x000000, 0x800000, 0x008000, 0x808000, 0x000080, 0x800080, 0x008080, 0x808080, 0xC0C0C0, 0xFF0000, 0x00FF00, 0xFFFF00,
    0x0000FF, 0xFF00FF, 0x00FFFF, 0xFFFFFF,
];

/// VGA colours, a 6x6x6 cube and a grey ramp: the shape of the original's halftone palette.
fn halftone256() -> Vec<u32> {
    let mut p = VGA16.to_vec();
    for r in 0..6u32 {
        for g in 0..6 {
            for b in 0..6 {
                p.push(r * 0x330000 + g * 0x3300 + b * 0x33);
            }
        }
    }
    let n = 256 - p.len() as u32;
    p.extend((0..n).map(|i| (i + 1) * 255 / (n + 1) * 0x010101));
    p
}

fn nearest(pal: &[u32], c: u32) -> u8 {
    let d = |a: u32, s: u32| (a >> s & 255) as i32 - (c >> s & 255) as i32;
    let dist = |p: u32| d(p, 16) * d(p, 16) + d(p, 8) * d(p, 8) + d(p, 0) * d(p, 0);
    (0..pal.len()).min_by_key(|&i| dist(pal[i])).unwrap_or(0) as u8
}

/// The colours an image will have once stored at `depth`.
pub fn quantize(bm: &Bitmap, depth: Depth) -> (Vec<u32>, Vec<u8>) {
    let pal = match depth {
        Depth::Mono => {
            return (vec![0, 0xFFFFFF], bm.px.iter().map(|&c| (luma(c) >= 128) as u8).collect());
        }
        Depth::Color16 => VGA16.to_vec(),
        Depth::Color256 => {
            // Keep exact colours whenever the picture has few enough of them.
            let mut u: Vec<u32> = vec![];
            let mut set = std::collections::HashSet::new();
            for &c in &bm.px {
                if set.insert(c) {
                    u.push(c);
                    if u.len() > 256 {
                        break;
                    }
                }
            }
            if u.len() <= 256 { u } else { halftone256() }
        }
        Depth::Color24 => vec![],
    };
    let mut memo = std::collections::HashMap::new();
    let idx = bm.px.iter().map(|&c| *memo.entry(c).or_insert_with(|| nearest(&pal, c))).collect();
    (pal, idx)
}

/// BITMAPINFOHEADER + palette + bits, i.e. the CF_DIB layout.
pub fn encode_dib(bm: &Bitmap, depth: Depth) -> Vec<u8> {
    let bits = depth.bits() as usize;
    let stride = (bm.w as usize * bits).div_ceil(32) * 4;
    let (pal, idx) = if bits == 24 { (vec![], vec![]) } else { quantize(bm, depth) };
    let full = if bits == 24 { 0 } else { 1usize << bits };
    let mut o = vec![];
    o.extend(40u32.to_le_bytes());
    o.extend(bm.w.to_le_bytes());
    o.extend(bm.h.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend((bits as u16).to_le_bytes());
    o.extend(0u32.to_le_bytes());
    o.extend(((stride * bm.h as usize) as u32).to_le_bytes());
    o.extend(3780i32.to_le_bytes());
    o.extend(3780i32.to_le_bytes());
    o.extend([0; 8]);
    for i in 0..full {
        let c = pal.get(i).copied().unwrap_or(0);
        o.extend([c as u8, (c >> 8) as u8, (c >> 16) as u8, 0]);
    }
    for y in (0..bm.h as usize).rev() {
        let mut row = vec![0u8; stride];
        for x in 0..bm.w as usize {
            let i = y * bm.w as usize + x;
            if bits == 24 {
                let c = bm.px[i];
                row[x * 3..x * 3 + 3].copy_from_slice(&[c as u8, (c >> 8) as u8, (c >> 16) as u8]);
            } else {
                row[x * bits / 8] |= idx[i] << (8 - bits - (x * bits) % 8);
            }
        }
        o.extend(row);
    }
    o
}

pub fn encode(bm: &Bitmap, depth: Depth) -> Vec<u8> {
    let dib = encode_dib(bm, depth);
    let pal = if depth == Depth::Color24 { 0 } else { 4 << depth.bits() };
    let mut o = b"BM".to_vec();
    o.extend((14 + dib.len() as u32).to_le_bytes());
    o.extend([0; 4]);
    o.extend((14 + 40 + pal as u32).to_le_bytes());
    o.extend(dib);
    o
}

fn u16at(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?))
}
fn u32at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

pub fn decode(d: &[u8]) -> Option<Bitmap> {
    if d.len() < 14 || &d[..2] != b"BM" {
        return None;
    }
    decode_dib(&d[14..], Some((u32at(d, 10)? as usize).checked_sub(14)?))
}

/// Decodes a packed DIB. `bits_at` overrides where pixel data starts.
pub fn decode_dib(d: &[u8], bits_at: Option<usize>) -> Option<Bitmap> {
    let hs = u32at(d, 0)? as usize;
    let (w, h, bpp, comp, used, entry);
    if hs == 12 {
        (w, h) = (u16at(d, 4)? as i32, u16at(d, 6)? as i32);
        (bpp, comp, used, entry) = (u16at(d, 10)?, 0, 0, 3);
    } else if hs >= 40 {
        (w, h) = (u32at(d, 4)? as i32, u32at(d, 8)? as i32);
        (bpp, comp, used, entry) = (u16at(d, 14)?, u32at(d, 16)?, u32at(d, 32)? as usize, 4);
    } else {
        return None;
    }
    let (top_down, h) = (h < 0, h.checked_abs()?);
    if w <= 0 || h == 0 || w > 30000 || h > 30000 || (w as i64 * h as i64) > 1 << 28 {
        return None;
    }
    if !matches!(bpp, 1 | 4 | 8 | 16 | 24 | 32) {
        return None;
    }
    let mut pal = vec![];
    if bpp <= 8 {
        let n = if used == 0 { 1 << bpp } else { used.min(256) };
        for i in 0..n {
            let e = d.get(hs + i * entry..hs + i * entry + 3)?;
            pal.push((e[2] as u32) << 16 | (e[1] as u32) << 8 | e[0] as u32);
        }
    }
    let masks = if comp == 3 && matches!(bpp, 16 | 32) {
        [u32at(d, 40)?, u32at(d, 44)?, u32at(d, 48)?]
    } else if bpp == 16 {
        [0x7C00, 0x3E0, 0x1F]
    } else {
        [0xFF0000, 0xFF00, 0xFF]
    };
    let start = bits_at.unwrap_or(hs + pal.len() * entry + if comp == 3 && hs == 40 { 12 } else { 0 });
    let data = d.get(start..)?;
    let mut bm = Bitmap::new(w, h, 0xFFFFFF);
    let color = |i: usize| pal.get(i).copied().unwrap_or(0);
    match comp {
        0 | 3 => {
            let stride = (w as usize * bpp as usize).div_ceil(32) * 4;
            for y in 0..h as usize {
                let row = data.get(y * stride..)?;
                let dy = if top_down { y } else { h as usize - 1 - y };
                for x in 0..w as usize {
                    let c = match bpp {
                        24 => {
                            let p = row.get(x * 3..x * 3 + 3)?;
                            (p[2] as u32) << 16 | (p[1] as u32) << 8 | p[0] as u32
                        }
                        16 | 32 => {
                            let v = if bpp == 16 { u16at(row, x * 2)? as u32 } else { u32at(row, x * 4)? };
                            masks.iter().fold(0, |a, &m| {
                                let max = if m == 0 { 1 } else { m >> m.trailing_zeros() };
                                let c = if m == 0 { 0 } else { (v & m) >> m.trailing_zeros() };
                                a << 8 | (c as u64 * 255 / max as u64) as u32
                            })
                        }
                        _ => {
                            let b = *row.get(x * bpp as usize / 8)? as usize;
                            color(b >> (8 - bpp as usize - (x * bpp as usize) % 8) & ((1 << bpp) - 1))
                        }
                    };
                    bm.px[dy * w as usize + x] = c;
                }
            }
        }
        1 | 2 if (comp == 1 && bpp == 8) || (comp == 2 && bpp == 4) => {
            bm.px.fill(color(0));
            let (mut x, mut y, mut p) = (0i32, 0i32, 0usize);
            let mut put = |x: i32, y: i32, i: usize| {
                if x < w && y < h {
                    bm.px[((h - 1 - y) * w + x) as usize] = color(i);
                }
            };
            while let Some(&[n, v]) = data.get(p..p + 2).and_then(|s| <&[u8; 2]>::try_from(s).ok()) {
                p += 2;
                let nib = |b: u8, i: usize| if comp == 1 { b } else if i.is_multiple_of(2) { b >> 4 } else { b & 15 } as usize;
                match (n, v) {
                    (0, 0) => (x, y) = (0, y + 1),
                    (0, 1) => break,
                    (0, 2) => {
                        let s = data.get(p..p + 2)?;
                        x += s[0] as i32;
                        y += s[1] as i32;
                        p += 2;
                    }
                    (0, _) => {
                        let bytes = if comp == 1 { v as usize } else { (v as usize).div_ceil(2) };
                        let s = data.get(p..p + bytes)?;
                        for i in 0..v as usize {
                            put(x, y, nib(s[if comp == 1 { i } else { i / 2 }], i));
                            x += 1;
                        }
                        p += bytes.next_multiple_of(2);
                    }
                    _ => {
                        for i in 0..n as usize {
                            put(x, y, nib(v, i));
                            x += 1;
                        }
                    }
                }
            }
        }
        _ => return None,
    }
    bm.mono = bpp == 1 && pal.iter().all(|&c| c == 0 || c == 0xFFFFFF);
    Some(bm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_depth() {
        for w in 1..=9 {
            let mut b = Bitmap::new(w, 5, 0xFFFFFF);
            b.put(0, 0, 0);
            b.put(w - 1, 4, 0);
            for d in [Depth::Mono, Depth::Color16, Depth::Color256, Depth::Color24] {
                assert_eq!(decode(&encode(&b, d)).unwrap().px, b.px, "{d:?} width {w}");
            }
        }
        let mut b = Bitmap::new(7, 3, 0x123456);
        b.put(3, 1, 0xFEDCBA);
        assert_eq!(decode(&encode(&b, Depth::Color24)).unwrap().px, b.px);
        assert_eq!(decode(&encode(&b, Depth::Color256)).unwrap().px, b.px);
    }

    #[test]
    fn malformed_input_is_rejected_not_panicking() {
        let good = encode(&Bitmap::new(20, 20, 0x336699), Depth::Color256);
        for n in 0..good.len().min(1200) {
            let _ = decode(&good[..n]);
        }
        for i in 0..60 {
            for v in [0, 1, 0x7F, 0x80, 0xFF] {
                let mut bad = good.clone();
                bad[i] = v;
                let _ = decode(&bad);
            }
        }
        assert!(decode(b"").is_none() && decode(b"BM").is_none());
    }
}
