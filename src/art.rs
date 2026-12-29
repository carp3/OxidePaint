//! The icons, cursors and other pictures, drawn for this project. `.` is transparent, letters index `ink`.

use crate::image::{Shape, line_points};
use crate::res::{Assets, Cursor};
use crate::surface::{Rect, Sprite};
use std::collections::HashMap;

fn ink(c: u8) -> Option<u32> {
    Some(match c {
        b'#' => 0x000000,
        b'W' => 0xFFFFFF,
        b'g' => 0x808080,
        b'l' => 0xC0C0C0,
        b'm' => 0xA0A0A0,
        b'd' => 0x505050,
        b'Y' => 0xFFFF00,
        b'y' => 0x808000,
        b'R' => 0xFF0000,
        b'r' => 0x800000,
        b'B' => 0x0000FF,
        b'b' => 0x000080,
        b'C' => 0x00FFFF,
        b'c' => 0x008080,
        _ => return None,
    })
}

const TOOLS: [[&str; 16]; 16] = [
    // Free-form select
    [
        "",
        "......#.#.......",
        "................",
        ".....#...#......",
        "..........#.....",
        "..#.#......#.#..",
        "...............#",
        ".#..............",
        "..............#.",
        "..#.........#...",
        "...#............",
        "............#...",
        "..#.............",
        "......#.#....#..",
        "...#......#.....",
        "............#...",
    ],
    // Select
    [
        "",
        "",
        "",
        ".##.##.##.##.##.",
        ".#............#.",
        "",
        ".#............#.",
        ".#............#.",
        "",
        ".#............#.",
        ".#............#.",
        "",
        ".#............#.",
        ".##.##.##.##.##.",
        "",
        "",
    ],
    // Eraser
    [
        "",
        "",
        "",
        ".......#######..",
        "......#YYYYYY##.",
        ".....#YYYYYY#y#.",
        "....#YYYYYY#yy#.",
        "...#YYYYYY#yy#..",
        "..#######yyy#...",
        "..#WWWWW#yy#....",
        "..#WWWWW#y#.....",
        "..#WWWWW##......",
        "..#######.......",
        "",
        "",
        "",
    ],
    // Fill
    [
        "",
        "......##........",
        ".....#..#.......",
        "..###...##......",
        ".##W#..#W##.....",
        ".#W##.#WWWc#....",
        ".#.#.##WWccc#...",
        ".#.#.#WWccccc#..",
        ".#...#Wcccccc#..",
        ".#....#ccccc#...",
        ".#.....#ccc#....",
        ".#......#c#.....",
        "..#......#......",
        "",
        "",
        "",
    ],
    // Pick colour
    [
        "",
        "...........###..",
        "..........#####.",
        ".......#.######.",
        "........#####...",
        ".......#####....",
        "......#W###.....",
        ".....#WWl#.#....",
        "....#WWl#.......",
        "...#WWl#........",
        "..#cCl#.........",
        "..#Cc#..........",
        ".#c##...........",
        ".##.............",
        "",
        "",
    ],
    // Magnifier
    [
        "",
        "....#####.......",
        "...#lCCCl#......",
        "..#lCWWCCl#.....",
        "..#CWWCCCC#.....",
        "..#CWCCCCC#.....",
        "..#CCCCCCC#.....",
        "..#lCCCCCl#.....",
        "...#lCCCl#......",
        "....######......",
        ".........#bb....",
        "..........bBb...",
        "...........bBb..",
        "............bb..",
        "",
        "",
    ],
    // Pencil
    [
        "",
        ".........##.....",
        "........#RR#....",
        "........#RRr#...",
        ".......#lllr#...",
        ".......#YYl#....",
        "......#YYyy#....",
        "......#YYy#.....",
        ".....#YYyy#.....",
        ".....#YYy#......",
        "....#YYyy#......",
        "....#WYy#.......",
        "....#WW#........",
        "....###.........",
        "....#...........",
        "",
    ],
    // Brush
    [
        ".......##.......",
        "......#YY#......",
        "......#Yy#......",
        "......#Yy#......",
        "......#Yy#......",
        "......#Yy#......",
        ".....######.....",
        ".....#YYyy#.....",
        ".....#YYyy#.....",
        ".....######.....",
        ".....#l#lg#.....",
        ".....#l#lg#.....",
        ".....#l#lg#.....",
        ".....#l#lg#.....",
        ".....######.....",
        "",
    ],
    // Airbrush
    [
        "",
        "..b.b.##........",
        ".b.b.#ll#.......",
        "b.b.b####.......",
        ".b.b.#bB##......",
        "b.b..#bBBB#.....",
        ".b....#bBBB#....",
        "b.b...#bbBBB#...",
        ".......#bbBBB#..",
        "b.......#bbBBB#.",
        ".........#bbBb#.",
        "..........#bb#..",
        "...........##...",
        "",
        "",
        "",
    ],
    // Text
    [
        "",
        "",
        ".......#........",
        "......###.......",
        "......###.......",
        ".....#.###......",
        ".....#.###......",
        "....#...###.....",
        "....#######.....",
        "...#.....###....",
        "...#.....###....",
        "..###...#####...",
        "",
        "",
        "",
        "",
    ],
    // Line
    [
        "",
        "",
        "..##............",
        "...##...........",
        "....##..........",
        ".....##.........",
        "......##........",
        ".......##.......",
        "........##......",
        ".........##.....",
        "..........##....",
        "...........##...",
        "............##..",
        ".............#..",
        "",
        "",
    ],
    // Curve
    [
        "",
        ".......###......",
        "......#...#.....",
        "..........#.....",
        "..........#.....",
        ".........#......",
        "........#.......",
        ".......#........",
        "......#.........",
        ".....#..........",
        ".....#..........",
        ".....#...#......",
        "......###.......",
        "",
        "",
        "",
    ],
    // Rectangle
    [
        "",
        "",
        "",
        ".##############.",
        ".#............#.",
        ".#............#.",
        ".#............#.",
        ".#............#.",
        ".#............#.",
        ".#............#.",
        ".#............#.",
        ".#............#.",
        ".##############.",
        "",
        "",
        "",
    ],
    // Polygon
    [
        "",
        "",
        "...##########...",
        "...#........#...",
        "...#.......#....",
        "...#......#.....",
        "...#.....#......",
        "...#....#.......",
        "..#.....#####...",
        "..#.........#...",
        ".#...........#..",
        ".#...........#..",
        ".##############.",
        "",
        "",
        "",
    ],
    // Ellipse
    [
        "",
        "",
        "",
        ".....######.....",
        "...##......##...",
        "..#..........#..",
        ".#............#.",
        ".#............#.",
        ".#............#.",
        "..#..........#..",
        "...##......##...",
        ".....######.....",
        "",
        "",
        "",
        "",
    ],
    // Rounded rectangle
    [
        "",
        "",
        "",
        "...##########...",
        "..#..........#..",
        ".#............#.",
        ".#............#.",
        ".#............#.",
        ".#............#.",
        ".#............#.",
        ".#............#.",
        "..#..........#..",
        "...##########...",
        "",
        "",
        "",
    ],
];

fn blank(w: i32, h: i32, c: Option<u32>) -> Sprite {
    Sprite { w, h, px: vec![c; (w * h) as usize], hot: (0, 0) }
}

fn set(s: &mut Sprite, x: i32, y: i32, c: Option<u32>) {
    if x >= 0 && y >= 0 && x < s.w && y < s.h {
        s.px[(y * s.w + x) as usize] = c;
    }
}

fn rows(s: &mut Sprite, x: i32, y: i32, r: &[&str]) {
    for (j, row) in r.iter().enumerate() {
        for (i, c) in row.bytes().enumerate() {
            if let Some(c) = ink(c) {
                set(s, x + i as i32, y + j as i32, Some(c));
            }
        }
    }
}

fn boxed(s: &mut Sprite, r: Rect, fill: u32, edge: u32) {
    for y in r.y..r.bottom() {
        for x in r.x..r.right() {
            let e = x == r.x || y == r.y || x == r.right() - 1 || y == r.bottom() - 1;
            set(s, x, y, Some(if e { edge } else { fill }));
        }
    }
}

fn shape(s: &mut Sprite, k: Shape, r: Rect, edge: u32, fill: u32) {
    let mut b = crate::image::Bitmap::new(s.w, s.h, 0x010203);
    crate::image::draw_shape(&mut b, k, r, Some((1, edge)), Some(fill));
    for y in 0..s.h {
        for x in 0..s.w {
            if b.get(x, y) != 0x010203 {
                set(s, x, y, Some(b.get(x, y)));
            }
        }
    }
}

/// Black glyph with a one-pixel white halo, so it shows on any background.
fn cursor(r: &[&str], hot: (i32, i32)) -> Sprite {
    let mut s = blank(32, 32, None);
    rows(&mut s, 1, 1, r);
    let src = s.clone();
    for y in 0..32 {
        for x in 0..32 {
            if src.get(x, y).is_none() && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| src.get(x + d.0, y + d.1).is_some()) {
                set(&mut s, x, y, Some(0xFFFFFF));
            }
        }
    }
    s.hot = (hot.0 + 1, hot.1 + 1);
    s
}

fn arrows(dirs: &[(i32, i32)]) -> Sprite {
    let mut g = vec![vec![b'.'; 17]; 17];
    for &(dx, dy) in dirs {
        let len = if dx != 0 && dy != 0 { 6 } else { 8 };
        line_points((8, 8), (8 + dx * len, 8 + dy * len), |x, y| g[y as usize][x as usize] = b'#');
        for k in 1..=3i32 {
            for j in -k..=k {
                let (bx, by) = (8 + dx * (len - k), 8 + dy * (len - k));
                let (x, y) = if dx != 0 && dy != 0 {
                    if j < 0 { (8 + dx * len + dx * j, 8 + dy * len) } else { (8 + dx * len, 8 + dy * len - dy * j) }
                } else {
                    (bx + dy.abs() * j, by + dx.abs() * j)
                };
                g[y.clamp(0, 16) as usize][x.clamp(0, 16) as usize] = b'#';
            }
        }
    }
    let v: Vec<String> = g.into_iter().map(|r| String::from_utf8(r).unwrap()).collect();
    cursor(&v.iter().map(|s| s.as_str()).collect::<Vec<_>>(), (8, 8))
}

pub fn builtin() -> Assets {
    let mut tools = blank(256, 16, None);
    for (i, t) in TOOLS.iter().enumerate() {
        rows(&mut tools, i as i32 * 16, 0, t);
    }

    // A disc over a card: pasted with its white background, then without.
    let mut modes = blank(72, 23, Some(0xC0C0C0));
    for i in 0..2 {
        let x = i * 36;
        boxed(&mut modes, Rect::new(x + 2, 2, 24, 19), 0x00FFFF, 0);
        if i == 0 {
            boxed(&mut modes, Rect::new(x + 14, 6, 19, 13), 0xFFFFFF, 0xFFFFFF);
        }
        shape(&mut modes, Shape::Ellipse, Rect::new(x + 18, 7, 11, 11), 0, 0xFF0000);
        for k in (0..19).step_by(3) {
            for y in [6, 18] {
                set(&mut modes, x + 14 + k, y, Some(0));
            }
        }
        for k in (0..13).step_by(3) {
            for xx in [14, 32] {
                set(&mut modes, x + xx, 6 + k, Some(0));
            }
        }
    }

    let mut zooms = blank(92, 9, Some(0xFFFFFF));
    const DIGITS: [[&str; 9]; 4] = [
        [".#", "##", ".#", ".#", ".#", ".#", ".#", ".#", ".#"],
        [".###", "#...#", "....#", "....#", "...#", "..#", ".#", "#", "#####"],
        [".###", "#...#", "#", "#", "####", "#...#", "#...#", "#...#", ".###"],
        [".###", "#...#", "#...#", "#...#", ".###", "#...#", "#...#", "#...#", ".###"],
    ];
    for (i, z) in [1, 2, 6, 8].iter().enumerate() {
        let x = i as i32 * 23;
        rows(&mut zooms, x + 1, 0, &DIGITS[i]);
        rows(&mut zooms, x + 7, 3, &["#...#", ".#.#", "..#", "..#", ".#.#", "#...#"]);
        boxed(&mut zooms, Rect::new(x + 18 - z / 2, 5 - z / 2, *z, *z), 0, 0);
    }

    let mut sprays = blank(72, 24, Some(0xFFFFFF));
    let mut seed = 0x2545F491u32;
    let mut rnd = |n: i32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed % n as u32) as i32
    };
    for (i, (r, n)) in [(4, 26), (8, 80), (11, 160)].into_iter().enumerate() {
        let mut k = 0;
        while k < n {
            let (x, y) = (rnd(2 * r + 1) - r, rnd(2 * r + 1) - r);
            if x * x + y * y <= r * r {
                set(&mut sprays, i as i32 * 24 + 12 + x, 12 + y, Some(0));
                k += 1;
            }
        }
    }

    let app = |n: i32| {
        let mut s = blank(n, n, None);
        let u = |v: i32| v * n / 32;
        for (k, (x0, x1, c)) in [(4, 11, 0xFF0000), (16, 16, 0x0000FF), (28, 21, 0xFFFF00)].into_iter().enumerate() {
            for d in 0..u(4).max(2) {
                line_points((u(x0) + d - 1, u(2 + 2 * (k as i32 % 2))), (u(x1) + d - 1, u(16)), |x, y| {
                    set(&mut s, x, y, Some(if y < u(7) { 0 } else { c }))
                });
            }
        }
        boxed(&mut s, Rect::new(u(5), u(15), u(22), u(5).max(2)), 0xFFFFFF, 0x808080);
        boxed(&mut s, Rect::new(u(7), u(19), u(18), u(12)), 0xE0E0E0, 0);
        s
    };

    let arrow_pic = |k: usize| {
        let mut s = blank(32, 32, None);
        let horizontal = k.is_multiple_of(2);
        for i in 0..20 {
            let (x, y) = if horizontal { (6 + i, 4) } else { (27, 6 + i) };
            set(&mut s, x, y, Some(0xFF0000));
            let e = i.min(19 - i);
            for j in -e.min(3)..=e.min(3) {
                if e < 4 {
                    set(&mut s, if horizontal { x } else { x + j }, if horizontal { y + j } else { y }, Some(0xFF0000));
                }
            }
        }
        match k {
            0 => boxed(&mut s, Rect::new(1, 11, 30, 18), 0xFFFFFF, 0),
            1 => boxed(&mut s, Rect::new(2, 1, 19, 30), 0xFFFFFF, 0),
            _ => {
                // A slanted card, one row (or column) at a time.
                let (rows, len) = if k == 2 { (16, 16) } else { (14, 17) };
                for j in 0..rows {
                    for i in 0..len {
                        let edge = j == 0 || j == rows - 1 || i == 0 || i == len - 1;
                        let (x, y) = if k == 2 { (16 - j + i, 13 + j) } else { (6 + j, 14 - j + i) };
                        set(&mut s, x, y, Some(if edge { 0 } else { 0xFFFFFF }));
                    }
                }
            }
        }
        s
    };

    let mut textbar = blank(186, 15, Some(0xC0C0C0));
    rows(&mut textbar, 3, 3, &["#####", ".##.##", ".##.##", ".####", ".##.##", ".##.##", ".##.##", "#####"]);
    rows(&mut textbar, 20, 3, &["..####", "...##", "...##", "..##", "..##", "..##", ".##", "####"]);
    rows(&mut textbar, 35, 3, &["###.##", ".#...#", ".#...#", ".#...#", ".#...#", ".#...#", "..###", "", "#######"]);
    // A letter with soft edges.
    let soft = ["...mddm", "...d##d", "..m####m", "..d#mm#d", ".m#d..d#m", ".d######d", "m##mmmm##m", "d#d....d#d"];
    rows(&mut textbar, 51, 3, &soft);

    let crop = |i: i32, hot: (i32, i32)| {
        let mut s = blank(32, 32, None);
        for y in 0..16 {
            for x in 0..16 {
                set(&mut s, x + 1, y + 1, tools.get(i * 16 + x, y));
            }
        }
        s.hot = (hot.0 + 1, hot.1 + 1);
        s
    };
    let mut plus = vec![".".repeat(21); 21];
    for (i, row) in plus.iter_mut().enumerate() {
        *row = (0..21)
            .map(|x| if (x == 10) != (i == 10) && (x - 10i32).abs().max((i as i32 - 10).abs()) > 1 { '#' } else { '.' })
            .collect();
    }
    let plus: Vec<&str> = plus.iter().map(|s| s.as_str()).collect();
    let cursors = HashMap::from([
        (Cursor::Precise, cursor(&plus, (10, 10))),
        (Cursor::Cross, cursor(&plus, (10, 10))),
        (Cursor::Pick, crop(4, (1, 13))),
        (Cursor::Fill, crop(3, (1, 12))),
        (Cursor::Pencil, crop(6, (4, 14))),
        (Cursor::Zoom, crop(5, (6, 5))),
        (Cursor::Airbrush, crop(8, (1, 5))),
        (Cursor::Move, arrows(&[(1, 0), (-1, 0), (0, 1), (0, -1)])),
        (Cursor::SizeNwse, arrows(&[(1, 1), (-1, -1)])),
        (Cursor::SizeNesw, arrows(&[(1, -1), (-1, 1)])),
        (Cursor::SizeWe, arrows(&[(1, 0), (-1, 0)])),
        (Cursor::SizeNs, arrows(&[(0, 1), (0, -1)])),
        (
            Cursor::Help,
            cursor(
                &[
                    "#...........",
                    "##.....####.",
                    "###...##..##",
                    "####......##",
                    "#####....##.",
                    "######..##..",
                    "####....##..",
                    "#..##.......",
                    "...##...##..",
                    "....##..##..",
                ],
                (0, 0),
            ),
        ),
    ]);

    Assets {
        modes,
        zooms,
        sprays,
        app16: app(16),
        app32: app(32),
        stretch: [arrow_pic(0), arrow_pic(1), arrow_pic(2), arrow_pic(3)],
        textbar,
        cursors,
        tools,
    }
}
