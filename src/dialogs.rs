//! Every dialog box in Paint, laid out from the original templates.

use crate::app::App;
use crate::dialog::*;
use crate::font::Font;
use crate::image::Bitmap;
use crate::surface::*;

/// A dialog on screen together with the code behind it.
pub struct Modal {
    pub dlg: Dialog,
    body: Body,
    /// Command that closed the dialog.
    pub result: u32,
}

enum Body {
    Message,
    Attributes { w: f64, h: f64, units: usize, writing: bool },
    Zoom,
    Flip,
    Stretch,
    Picker(Box<Picker>),
    Help,
}

/// Screen resolution assumed for inches and centimetres.
const DPI: f64 = 96.0;

mod ctl {
    pub const WIDTH: u32 = 100;
    pub const HEIGHT: u32 = 101;
    pub const INCHES: u32 = 102;
    pub const CM: u32 = 103;
    pub const PIXELS: u32 = 104;
    pub const MONO: u32 = 105;
    pub const COLORS: u32 = 106;
    pub const TRANSPARENT: u32 = 107;
    pub const SELECT_COLOR: u32 = 108;
    pub const SWATCH: u32 = 109;
    pub const DEFAULTS: u32 = 110;
    pub const CONVERT: u32 = 111;
    pub const ZOOM: u32 = 200;
    pub const FLIP_H: u32 = 300;
    pub const FLIP_V: u32 = 301;
    pub const ROTATE: u32 = 302;
    pub const R90: u32 = 303;
    pub const R180: u32 = 304;
    pub const R270: u32 = 305;
    pub const STRETCH_H: u32 = 400;
    pub const STRETCH_V: u32 = 401;
    pub const SKEW_H: u32 = 402;
    pub const SKEW_V: u32 = 403;
    pub const BASIC: u32 = 500;
    pub const CUSTOM: u32 = 501;
    pub const RAINBOW: u32 = 502;
    pub const LUMBAR: u32 = 503;
    pub const DEFINE: u32 = 504;
    pub const ADD: u32 = 505;
    pub const SAMPLE: u32 = 506;
    /// Hue, Sat, Lum, Red, Green, Blue.
    pub const NUM: u32 = 510;
    pub const TOPICS: u32 = 600;
    pub const PAGE: u32 = 601;
}
use ctl::*;

fn ok_cancel(d: &mut Dialog, x: i32) {
    d.add(OK, Kind::Button, [x, 7, 50, 14], "OK");
    d.add(CANCEL, Kind::Button, [x, 24, 50, 14], "Cancel");
}

fn units_text(px: f64, units: usize) -> String {
    match units {
        0 => format!("{:.2}", px / DPI),
        1 => format!("{:.2}", px / DPI * 2.54),
        _ => format!("{}", px.round() as i64),
    }
}

/// Message box buttons, left to right.
#[derive(Clone, Copy, PartialEq)]
pub enum Buttons {
    Ok,
    YesNo,
    YesNoCancel,
}

impl Modal {
    fn wrap(dlg: Dialog, body: Body) -> Modal {
        Modal { dlg: dlg.ready(), body, result: CANCEL }
    }

    pub fn message(text: &str, buttons: Buttons, f: &Font) -> Modal {
        let lines: Vec<String> = text.split('\n').flat_map(|p| f.wrap(p, 400)).collect();
        let tw = lines.iter().map(|l| f.width(l, false)).max().unwrap_or(0);
        let th = 13 * lines.len() as i32;
        let b: &[(u32, &str)] = match buttons {
            Buttons::Ok => &[(OK, "OK")],
            Buttons::YesNo => &[(YES, "&Yes"), (NO, "&No")],
            Buttons::YesNoCancel => &[(YES, "&Yes"), (NO, "&No"), (CANCEL, "Cancel")],
        };
        let bw = 75 * b.len() as i32 + 6 * (b.len() as i32 - 1);
        let mut d = Dialog::new("Paint", 0, 0);
        d.w = (57 + tw + 12).max(bw + 22);
        let body = th.max(32);
        d.h = 11 + body + 17 + 23 + 11;
        d.help_button = false;
        d.default = b[0].0;
        for (i, (id, t)) in b.iter().enumerate() {
            d.add_px(*id, Kind::Button, Rect::new((d.w - bw) / 2 - 1 + 81 * i as i32, d.h - 34, 75, 23), t);
        }
        d.add_px(0, Kind::Icon(Box::new(warning_icon())), Rect::new(10, 11, 32, 32), "");
        for (i, l) in lines.iter().enumerate() {
            // Labels treat & as a mnemonic mark, so file names need it doubled.
            let r = Rect::new(57, 11 + (body - th) / 2 + 13 * i as i32, tw + 2, 13);
            d.add_px(0, Kind::Label, r, &l.replace('&', "&&"));
        }
        Modal::wrap(d, Body::Message)
    }

    pub fn attributes(app: &App, saved: Option<(String, u64)>) -> Modal {
        let mut d = Dialog::new("Attributes", 234, 166);
        let (when, size) = match saved {
            Some((t, n)) => (t, format!("{} bytes", thousands(n))),
            None => ("Not Available".into(), "Not Available".into()),
        };
        d.add(0, Kind::Label, [13, 7, 144, 8], &format!("File last saved:\t{when}"));
        d.add(0, Kind::Label, [13, 17, 144, 8], &format!("Size on disk:\t{size}"));
        d.add(0, Kind::Label, [13, 34, 22, 10], "&Width:");
        d.add(WIDTH, Kind::Edit, [42, 32, 32, 12], "");
        d.add(0, Kind::Label, [92, 34, 22, 10], "&Height:");
        d.add(HEIGHT, Kind::Edit, [123, 32, 32, 12], "");
        d.add(0, Kind::Group, [7, 48, 154, 28], "Units");
        d.add(INCHES, Kind::Radio, [13, 60, 34, 10], "&Inches");
        d.add(CM, Kind::Radio, [63, 60, 27, 10], "C&m");
        d.add(PIXELS, Kind::Radio, [105, 60, 40, 10], "&Pixels");
        d.add(0, Kind::Group, [7, 80, 154, 28], "Colors");
        d.add(MONO, Kind::Radio, [13, 92, 70, 10], "&Black and white").on = app.doc.mono;
        d.add(COLORS, Kind::Radio, [105, 92, 34, 10], "Co&lors").on = !app.doc.mono;
        d.add(0, Kind::Group, [7, 112, 154, 48], "Transparency");
        let gif = app.path.as_ref().and_then(|p| p.extension()).is_some_and(|e| e.eq_ignore_ascii_case("gif"));
        let on = gif && app.transparent.is_some();
        let t = d.add(TRANSPARENT, Kind::Check, [13, 124, 130, 10], "Use &Transparent background color");
        (t.on, t.enabled) = (on, gif);
        d.add(SELECT_COLOR, Kind::Button, [33, 138, 73, 14], "Select &Color...").enabled = on;
        d.picked = app.transparent.unwrap_or(app.bg);
        d.add(SWATCH, Kind::Swatch(if on { d.picked } else { FACE }), [119, 138, 16, 14], "");
        ok_cancel(&mut d, 176);
        d.add(DEFAULTS, Kind::Button, [176, 41, 50, 14], "&Default");
        d.radio(&[INCHES, CM, PIXELS], INCHES + app.units as u32);
        let (w, h) = (app.doc.w as f64, app.doc.h as f64);
        d.set_text(WIDTH, &units_text(w, app.units));
        d.set_text(HEIGHT, &units_text(h, app.units));
        Modal::wrap(d, Body::Attributes { w, h, units: app.units, writing: false })
    }

    pub fn zoom(app: &App) -> Modal {
        let mut d = Dialog::new("Custom Zoom", 200, 83);
        d.add(0, Kind::Label, [13, 7, 47, 7], "Current zoom:");
        d.add(0, Kind::LabelRight, [61, 7, 49, 9], &format!("{}%", app.zoom * 100));
        d.add(0, Kind::Group, [7, 20, 127, 57], "Zoom to");
        for (z, t, x, y) in
            [(1, "&100%", 13, 38), (2, "&200%", 13, 57), (4, "&400%", 56, 38), (6, "&600%", 56, 57), (8, "&800%", 94, 38)]
        {
            d.add(ZOOM + z, Kind::Radio, [x, y, 33, 10], t).on = z as i32 == app.zoom;
        }
        ok_cancel(&mut d, 142);
        Modal::wrap(d, Body::Zoom)
    }

    pub fn flip() -> Modal {
        let mut d = Dialog::new("Flip and Rotate", 200, 107);
        d.add(0, Kind::Group, [7, 7, 127, 94], "Flip or rotate");
        d.add(FLIP_H, Kind::Radio, [13, 20, 77, 9], "&Flip horizontal").on = true;
        d.add(FLIP_V, Kind::Radio, [13, 33, 72, 9], "Flip &vertical");
        d.add(ROTATE, Kind::Radio, [13, 46, 72, 9], "&Rotate by angle");
        // Keeps the angles a separate set of radio buttons.
        d.add(0, Kind::Label, [0, 0, 0, 0], "").visible = false;
        for (id, t, y) in [(R90, "&90°", 60), (R180, "&180°", 73), (R270, "&270°", 86)] {
            let c = d.add(id, Kind::Radio, [49, y, 33, 10], t);
            (c.enabled, c.on) = (false, id == R90);
        }
        ok_cancel(&mut d, 142);
        Modal::wrap(d, Body::Flip)
    }

    pub fn stretch(app: &App) -> Modal {
        let mut d = Dialog::new("Stretch and Skew", 232, 150);
        for (top, title, labels, unit, id, val) in [
            (7, "Stretch", ["&Horizontal:", "&Vertical:"], "%", STRETCH_H, "100"),
            (77, "Skew", ["H&orizontal:", "V&ertical:"], "Degrees", SKEW_H, "0"),
        ] {
            d.add(0, Kind::Group, [7, top, 160, 67], title);
            for (i, label) in labels.into_iter().enumerate() {
                let y = [top + 20, top + 44][i];
                let icon = [top + 13, top + 38][i];
                let k = i + if top == 7 { 0 } else { 2 };
                d.add(0, Kind::Icon(Box::new(app.assets.stretch[k].clone())), [15, icon, 18, 20], "");
                d.add(0, Kind::Label, [53, y, 40, 8], label);
                d.add(id + i as u32, Kind::Edit, [95, y - 1, 32, 12], "");
                d.set_text(id + i as u32, val);
                d.add(0, Kind::Label, [130, y + 1, 28, 8], unit);
            }
        }
        ok_cancel(&mut d, 175);
        Modal::wrap(d, Body::Stretch)
    }

    pub fn about(_app: &App) -> Modal {
        let mut d = Dialog::new("About OxidePaint", 216, 98);
        d.help_button = false;
        d.add_px(OK, Kind::Button, Rect::new(236, 126, 75, 23), "OK");
        d.add_px(0, Kind::Icon(Box::new(logo())), Rect::new(12, 12, 64, 64), "");
        let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
        for (y, t) in [
            (12, "OxidePaint"),
            (28, version.as_str()),
            (52, "A replica of the classic late-90s Paint,"),
            (65, "written in Rust with AppKit."),
            (89, "Free software under the MIT license."),
        ] {
            d.add_px(0, Kind::Label, Rect::new(90, y, 225, 13), t);
        }
        d.add_px(0, Kind::Group, Rect::new(12, 110, 299, 8), "");
        Modal::wrap(d, Body::Message)
    }

    pub fn help() -> Modal {
        let mut d = Dialog::new("Paint Help", 0, 0);
        (d.w, d.h) = (486, 300);
        d.help_button = false;
        d.default = CANCEL;
        let items = HELP.iter().map(|h| h.0.to_string()).collect();
        d.add_px(TOPICS, Kind::List { items, sel: 0, top: 0 }, Rect::new(8, 8, 150, 251), "");
        d.add_px(PAGE, Kind::Paper, Rect::new(164, 8, 314, 251), &help_page(0));
        d.add_px(CANCEL, Kind::Button, Rect::new(403, 268, 75, 23), "Close");
        Modal::wrap(d, Body::Help)
    }

    /// The color picker. `title` differs between Edit Colors and Select Color.
    pub fn colors(app: &App, title: &str, start: u32, edits_palette: bool) -> Modal {
        let mut d = Dialog::new(title, 298, 184);
        d.limit = 3;
        let blank = || Kind::Image(Box::new(Surface::new(1, 1, FACE)));
        d.add(0, Kind::Label, [4, 4, 140, 9], "&Basic colors:");
        d.add_px(BASIC, blank(), Rect::new(5, 22, 203, 135), "").on = true;
        d.add(0, Kind::Label, [4, 106, 140, 9], "&Custom colors:");
        d.add_px(CUSTOM, blank(), Rect::new(5, 188, 203, 47), "").on = true;
        d.add(DEFINE, Kind::Button, [4, 150, 140, 14], "&Define Custom Colors >>");
        d.add(OK, Kind::Button, [4, 166, 44, 14], "OK");
        d.add(CANCEL, Kind::Button, [52, 166, 44, 14], "Cancel");
        d.add(RAINBOW, blank(), [152, 4, 118, 116], "");
        let mut bar = units([280, 4, 8, 116]);
        bar.w = 18;
        // Room for the arrow above and below the strip.
        (bar.y, bar.h) = (bar.y - 5, bar.h + 10);
        d.add_px(LUMBAR, blank(), bar, "");
        d.add(SAMPLE, Kind::Swatch(0), [152, 124, 40, 26], "");
        d.add(0, Kind::LabelCenter, [152, 151, 41, 9], "Color|S&olid");
        for (i, t) in ["Hu&e:", "&Sat:", "&Lum:", "&Red:", "&Green:", "Bl&ue:"].into_iter().enumerate() {
            let (col, row) = (i as i32 / 3, i as i32 % 3);
            let l = if col == 0 { [194, 126 + 14 * row, 20, 9] } else { [243, 126 + 14 * row, 24, 9] };
            d.add(0, Kind::LabelRight, l, t);
            d.add(NUM + i as u32, Kind::Edit, [[216, 269][col as usize], 124 + 14 * row, 18, 12], "");
        }
        d.add(ADD, Kind::Button, [152, 166, 142, 14], "&Add to Custom Colors");
        let mut p = Picker {
            rgb: start,
            hls: rgb_to_hls(start),
            custom: app.custom_colors,
            basic: BASIC_COLORS.iter().position(|&c| c == start),
            slot: 0,
            on_custom: false,
            open: true,
            edits_palette,
            rainbow: rainbow(),
        };
        p.refresh(&mut d, None);
        let full = d.w;
        p.show_right(&mut d, false);
        debug_assert!(d.w < full);
        Modal::wrap(d, Body::Picker(Box::new(p)))
    }

    /// Color chosen in the picker.
    pub fn color(&self) -> u32 {
        if let Body::Picker(p) = &self.body { p.rgb } else { self.dlg.picked }
    }

    /// Handles a control's command.
    pub fn command(&mut self, app: &mut App, id: u32) -> Act {
        let act = self.dispatch(app, id);
        if let Act::End(_) = act {
            self.result = id;
        }
        act
    }

    fn dispatch(&mut self, app: &mut App, id: u32) -> Act {
        let d = &mut self.dlg;
        if id == CANCEL {
            return Act::End(false);
        }
        match &mut self.body {
            Body::Message => return Act::End(true),
            Body::Attributes { w, h, units, writing } => match id {
                WIDTH | HEIGHT if !*writing => {
                    if let Ok(v) = d.text(id).trim().parse::<f64>() {
                        let px = v * [DPI, DPI / 2.54, 1.0][*units];
                        *if id == WIDTH { w } else { h } = px;
                    }
                }
                INCHES | CM | PIXELS => {
                    *units = (id - INCHES) as usize;
                    *writing = true;
                    let (a, b) = (units_text(*w, *units), units_text(*h, *units));
                    d.set_text(WIDTH, &a);
                    d.set_text(HEIGHT, &b);
                    *writing = false;
                }
                DEFAULTS => {
                    (*w, *h) = (512.0, 384.0);
                    let (a, b) = (units_text(*w, *units), units_text(*h, *units));
                    d.set_text(WIDTH, &a);
                    d.set_text(HEIGHT, &b);
                }
                TRANSPARENT => {
                    let on = d.is_on(TRANSPARENT);
                    d.ctl(SELECT_COLOR).enabled = on;
                    let c = d.picked;
                    d.ctl(SWATCH).kind = Kind::Swatch(if on { c } else { FACE });
                }
                SELECT_COLOR => return Act::PickColor(d.picked),
                COLOR_PICKED => {
                    let c = d.picked;
                    d.ctl(SWATCH).kind = Kind::Swatch(c);
                }
                OK | CONVERT => {
                    for f in [WIDTH, HEIGHT] {
                        let t = d.text(f).trim().to_string();
                        let bad = if *units == 2 { t.parse::<u32>().is_err() } else { t.parse::<f64>().is_err() };
                        if bad {
                            d.focus_id(f);
                            return Act::Alert("Please enter a positive integer.".into());
                        }
                    }
                    let (pw, ph) = (w.round() as i64, h.round() as i64);
                    for (f, v) in [(WIDTH, pw), (HEIGHT, ph)] {
                        if v < 1 {
                            d.focus_id(f);
                            return Act::Alert("Bitmaps must be greater than one pixel on a side.".into());
                        }
                        if v > MAX_SIDE {
                            d.focus_id(f);
                            return Act::Alert(format!("Please enter an integer between 1 and {MAX_SIDE}."));
                        }
                    }
                    let mono = d.is_on(MONO);
                    if mono && !app.doc.mono && id == OK {
                        return Act::Confirm(
                            "Converting to black and white cannot be undone.  This action affects the current file and may cause some loss of color information.\nDo you want to continue?".into(),
                            CONVERT,
                        );
                    }
                    app.units = *units;
                    app.transparent = d.is_on(TRANSPARENT).then_some(d.picked);
                    app.change_attributes(pw as i32, ph as i32, mono);
                    return Act::End(true);
                }
                _ => {}
            },
            Body::Zoom => {
                if id == OK {
                    if let Some(z) = [1, 2, 4, 6, 8].into_iter().find(|z| d.is_on(ZOOM + z)) {
                        app.set_zoom(z as i32, None);
                    }
                    return Act::End(true);
                }
            }
            Body::Flip => match id {
                FLIP_H | FLIP_V | ROTATE => {
                    let on = id == ROTATE;
                    [R90, R180, R270].into_iter().for_each(|r| d.ctl(r).enabled = on);
                }
                OK => {
                    if d.is_on(ROTATE) {
                        let deg = if d.is_on(R90) {
                            90
                        } else if d.is_on(R180) {
                            180
                        } else {
                            270
                        };
                        app.transform(|b, _| b.rotated(deg));
                    } else {
                        let horizontal = d.is_on(FLIP_H);
                        app.transform(|b, _| {
                            let mut b = b.clone();
                            if horizontal {
                                b.flip_h()
                            } else {
                                b.flip_v()
                            }
                            b
                        });
                    }
                    return Act::End(true);
                }
                _ => {}
            },
            Body::Stretch => {
                if id == OK {
                    let mut v = [0; 4];
                    for (i, (lo, hi)) in [(1, 500), (1, 500), (-89, 89), (-89, 89)].into_iter().enumerate() {
                        let id = STRETCH_H + i as u32;
                        match d.text(id).trim().parse::<i32>() {
                            Ok(n) if (lo..=hi).contains(&n) => v[i] = n,
                            _ => {
                                d.focus_id(id);
                                return Act::Alert(format!("Please enter an integer between {lo} and {hi}."));
                            }
                        }
                    }
                    let (w, h) = app.sel.as_ref().map_or((app.doc.w, app.doc.h), |s| (s.rect.w, s.rect.h));
                    let size = |n: i32, p: i32| (n as i64 * p as i64 / 100).max(1);
                    let (sw, sh) = (size(w, v[0]), size(h, v[1]));
                    if sw > MAX_SIDE || sh > MAX_SIDE {
                        return Act::Alert("There is not enough memory or resources to complete operation.\nClose some programs, and then try again.".into());
                    }
                    if v != [100, 100, 0, 0] {
                        app.transform(|b, bg| {
                            let b = if (v[0], v[1]) != (100, 100) { b.stretched(sw as i32, sh as i32) } else { b.clone() };
                            if (v[2], v[3]) != (0, 0) { b.skewed(v[2], v[3], bg) } else { b }
                        });
                    }
                    return Act::End(true);
                }
            }
            Body::Picker(p) => {
                if id == OK {
                    app.custom_colors = p.custom;
                    if p.edits_palette {
                        app.replace_color(p.rgb);
                    }
                    return Act::End(true);
                }
                p.command(d, id);
            }
            Body::Help => {
                if let (TOPICS, Kind::List { sel, .. }) = (id, &d.ctl(TOPICS).kind) {
                    let t = help_page(*sel);
                    d.ctl(PAGE).text = t;
                }
            }
        }
        Act::None
    }
}

const MAX_SIDE: i64 = 16384;

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            o.push(',');
        }
        o.push(c);
    }
    o
}

/// The OxidePaint logo; magenta marks its see-through parts.
fn logo() -> Sprite {
    let b = crate::bmp::decode(include_bytes!("../assets/logo64.bmp")).expect("built-in logo");
    let px = b.px.iter().map(|&p| (p != 0xFF00FF).then_some(p)).collect();
    Sprite { w: b.w, h: b.h, px, hot: (0, 0) }
}

/// The yellow warning triangle with its drop shadow.
fn warning_icon() -> Sprite {
    const DARK: u32 = 0x808000;
    let mut s = Sprite { w: 32, h: 32, px: vec![None; 32 * 32], hot: (0, 0) };
    let mut set = |x: i32, y: i32, c: u32| {
        if (0..32).contains(&x) {
            s.px[(y * 32 + x) as usize] = Some(c);
        }
    };
    for y in 0..29 {
        // Straight sides with rounded corners.
        let (l, r) = match y {
            0 => (11, 14),
            28 => (1, 27),
            _ => (((24 - y) as f32 / 2.0).floor().max(0.0) as i32, (15 + (y - 1) / 2).min(28)),
        };
        for x in l..=r {
            set(x, y, 0xFFFF00);
        }
        set(l, y, DARK);
        set(r, y, if y == 0 { DARK } else { 0 });
        for x in r + 1..=(r + 2 + y / 26).min(31) {
            set(x, y, SHADOW);
        }
    }
    for x in 0..31 {
        let c = if (3..=26).contains(&x) { 0 } else { SHADOW };
        if x >= 3 {
            set(x, 29, c);
        }
        if x >= 4 {
            set(x, 30, SHADOW);
        }
        if (5..30).contains(&x) {
            set(x, 31, SHADOW);
        }
    }
    for (y, x0, x1) in [
        (9, 12, 14),
        (10, 11, 15),
        (11, 11, 15),
        (12, 11, 15),
        (13, 11, 15),
        (14, 11, 15),
        (15, 12, 14),
        (16, 12, 14),
        (17, 12, 14),
        (18, 13, 13),
        (19, 13, 13),
        (22, 13, 14),
        (23, 12, 15),
        (24, 12, 15),
        (25, 13, 14),
    ] {
        for x in x0..=x1 {
            set(x, y, 0);
        }
    }
    s
}

// ------------------------------------------------------------ color picker

/// The common color dialog's 48 basic colors, row by row.
const BASIC_COLORS: [u32; 48] = [
    0xFF8080, 0xFFFF80, 0x80FF80, 0x00FF80, 0x80FFFF, 0x0080FF, 0xFF80C0, 0xFF80FF, //
    0xFF0000, 0xFFFF00, 0x80FF00, 0x00FF40, 0x00FFFF, 0x0080C0, 0x8080C0, 0xFF00FF, //
    0x804040, 0xFF8040, 0x00FF00, 0x008080, 0x004080, 0x8080FF, 0x800040, 0xFF0080, //
    0x800000, 0xFF8000, 0x008000, 0x008040, 0x0000FF, 0x0000A0, 0x800080, 0x8000FF, //
    0x400000, 0x804000, 0x004000, 0x004040, 0x000080, 0x000040, 0x400040, 0x400080, //
    0x000000, 0x808000, 0x808040, 0x808080, 0x408080, 0xC0C0C0, 0x400040, 0xFFFFFF,
];

struct Picker {
    rgb: u32,
    /// Hue 0..=239, lum and sat 0..=240.
    hls: [i32; 3],
    custom: [u32; 16],
    basic: Option<usize>,
    slot: usize,
    on_custom: bool,
    open: bool,
    edits_palette: bool,
    rainbow: Surface,
}

pub fn rgb_to_hls(c: u32) -> [i32; 3] {
    let (r, g, b) = ((c >> 16 & 255) as i32, (c >> 8 & 255) as i32, (c & 255) as i32);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = ((max + min) * 240 + 255) / 510;
    if max == min {
        return [160, l, 0];
    }
    let d = max - min;
    let sum = max + min;
    let s = if l <= 120 { (d * 240 + sum / 2) / sum } else { (d * 240 + (510 - sum) / 2) / (510 - sum) };
    let part = |v: i32| ((max - v) * 40 + d / 2) / d;
    let (rd, gd, bd) = (part(r), part(g), part(b));
    let h = if r == max {
        bd - gd
    } else if g == max {
        80 + rd - bd
    } else {
        160 + gd - rd
    };
    [h.rem_euclid(240), l, s]
}

pub fn hls_to_rgb([h, l, s]: [i32; 3]) -> u32 {
    if s == 0 {
        let v = (l * 255 / 240) as u32;
        return v << 16 | v << 8 | v;
    }
    let m2 = if l <= 120 { (l * (240 + s) + 120) / 240 } else { l + s - (l * s + 120) / 240 };
    let m1 = 2 * l - m2;
    let f = |h: i32| {
        let h = h.rem_euclid(240);
        let v = if h < 40 {
            m1 + ((m2 - m1) * h + 20) / 40
        } else if h < 120 {
            m2
        } else if h < 160 {
            m1 + ((m2 - m1) * (160 - h) + 20) / 40
        } else {
            m1
        };
        ((v * 255 + 120) / 240).clamp(0, 255) as u32
    };
    f(h + 80) << 16 | f(h) << 8 | f(h - 80)
}

/// Hue across, saturation up, at half luminosity.
fn rainbow() -> Surface {
    let r = units([152, 4, 118, 116]);
    let mut s = Surface::new(r.w, r.h, FACE);
    s.thin_sunken(s.bounds());
    let (w, h) = (r.w - 2, r.h - 2);
    for y in 0..h {
        for x in 0..w {
            s.put(x + 1, y + 1, hls_to_rgb([x * 239 / (w - 1), 120, 240 - y * 240 / (h - 1)]));
        }
    }
    s
}

impl Picker {
    fn show_right(&mut self, d: &mut Dialog, open: bool) {
        self.open = open;
        let edge = units([148, 0, 0, 0]).x;
        for c in &mut d.ctls {
            if c.r.x >= edge {
                c.visible = open;
            }
        }
        d.ctl(DEFINE).enabled = !open;
        for id in [RAINBOW, LUMBAR] {
            d.ctl(id).on = false;
        }
        d.w = units([0, 0, if open { 298 } else { 148 }, 0]).w;
    }

    fn set_rgb(&mut self, c: u32) {
        self.rgb = c;
        self.hls = rgb_to_hls(c);
    }

    fn command(&mut self, d: &mut Dialog, id: u32) {
        let (mx, my) = d.mouse;
        let nav = d.nav.take();
        let mut skip = None;
        match id {
            BASIC | CUSTOM => {
                let rows = if id == BASIC { 6 } else { 2 };
                let (mut col, mut row) = ((mx - 1).div_euclid(25), (my - 1).div_euclid(22));
                if let Some((dx, dy)) = nav {
                    let i = if id == BASIC { self.basic.unwrap_or(0) } else { self.slot } as i32;
                    (col, row) = ((i % 8 + dx).clamp(0, 7), (i / 8 + dy).clamp(0, rows - 1));
                }
                if !(0..8).contains(&col) || !(0..rows).contains(&row) {
                    return;
                }
                let i = (row * 8 + col) as usize;
                self.on_custom = id == CUSTOM;
                if id == BASIC {
                    self.basic = Some(i);
                    self.set_rgb(BASIC_COLORS[i]);
                } else {
                    self.slot = i;
                    self.set_rgb(self.custom[i]);
                }
            }
            DEFINE => {
                self.show_right(d, true);
                d.focus_id(NUM);
            }
            ADD => {
                self.custom[self.slot] = self.rgb;
                self.slot = (self.slot + 1) % 16;
            }
            RAINBOW => {
                let (w, h) = (self.rainbow.w - 2, self.rainbow.h - 2);
                let (x, y) = ((mx - 1).clamp(0, w - 1), (my - 1).clamp(0, h - 1));
                self.hls[0] = x * 239 / (w - 1);
                self.hls[2] = 240 - y * 240 / (h - 1);
                // On black or white the pointer would seem dead, so start from the middle.
                if self.hls[1] == 0 || self.hls[1] == 240 {
                    self.hls[1] = 120;
                }
                self.rgb = hls_to_rgb(self.hls);
            }
            LUMBAR => {
                let h = self.rainbow.h - 2;
                self.hls[1] = 240 - (my - 6).clamp(0, h - 1) * 240 / (h - 1);
                self.rgb = hls_to_rgb(self.hls);
            }
            _ if (NUM..NUM + 6).contains(&id) => {
                let i = (id - NUM) as usize;
                let max = [239, 240, 240, 255, 255, 255][i];
                let t: i32 = d.text(id).parse().unwrap_or(0);
                let v = t.clamp(0, max);
                if v == t && !d.text(id).is_empty() || d.text(id).is_empty() {
                    skip = Some(id);
                }
                match i {
                    0 => self.hls[0] = v,
                    1 => self.hls[2] = v,
                    2 => self.hls[1] = v,
                    _ => {
                        let sh = 16 - 8 * (i - 3) as u32;
                        self.set_rgb(self.rgb & !(255 << sh) | (v as u32) << sh);
                    }
                }
                if i < 3 {
                    self.rgb = hls_to_rgb(self.hls);
                }
            }
            _ => return,
        }
        self.refresh(d, skip);
    }

    /// Redraws the pictures and rewrites the numbers, except the field being typed in.
    fn refresh(&mut self, d: &mut Dialog, skip: Option<u32>) {
        let [h, l, s] = self.hls;
        let c = self.rgb;
        let nums = [h, s, l, (c >> 16 & 255) as i32, (c >> 8 & 255) as i32, (c & 255) as i32];
        for (i, v) in nums.into_iter().enumerate() {
            let id = NUM + i as u32;
            if skip != Some(id) {
                let end = d.ctl(id).text.len();
                let t = v.to_string();
                if d.ctl(id).text != t || end == 0 {
                    d.set_text(id, &t);
                }
            }
        }
        d.ctl(SAMPLE).kind = Kind::Swatch(c);
        let mut grid = |id: u32, colors: &[u32], sel: Option<usize>, current: bool| {
            let r = d.ctl(id).r;
            let mut s = Surface::new(r.w, r.h, FACE);
            for (i, &c) in colors.iter().enumerate() {
                let q = Rect::new(4 + 25 * (i as i32 % 8), 4 + 22 * (i as i32 / 8), 20, 17);
                s.sunken(q);
                s.fill(q.inset(2, 2), c);
                if sel == Some(i) {
                    s.frame(q.inset(-1, -1), if current { 0 } else { FACE });
                    if current {
                        s.focus_rect(q.inset(-3, -3));
                    }
                }
            }
            d.ctl(id).kind = Kind::Image(Box::new(s));
        };
        grid(BASIC, &BASIC_COLORS, self.basic, !self.on_custom);
        grid(CUSTOM, &self.custom, Some(self.slot), self.on_custom);

        let mut img = self.rainbow.clone();
        let (w, ht) = (img.w - 2, img.h - 2);
        let (x, y) = (1 + h * (w - 1) / 239, 1 + (240 - s) * (ht - 1) / 240);
        let old = img.push_clip(img.bounds().inset(1, 1));
        for k in 5..10 {
            for t in -1..=1 {
                for (px, py) in [(x - k, y + t), (x + k, y + t), (x + t, y - k), (x + t, y + k)] {
                    img.put(px, py, 0);
                }
            }
        }
        img.set_clip(old);
        d.ctl(RAINBOW).kind = Kind::Image(Box::new(img));

        let r = d.ctl(LUMBAR).r;
        let mut img = Surface::new(r.w, r.h, FACE);
        let bar = Rect::new(0, 5, 12, r.h - 10);
        img.thin_sunken(bar);
        for i in 0..ht {
            img.hline(1, 6 + i, 10, hls_to_rgb([h, 240 - i * 240 / (ht - 1), s]));
        }
        let ay = 5 + (240 - l) * ht / 240;
        for k in 0..5 {
            img.vline(13 + k, ay - k, 2 * k + 1, 0);
        }
        d.ctl(LUMBAR).kind = Kind::Image(Box::new(img));
    }
}

// --------------------------------------------------------------------- help

fn help_page(i: usize) -> String {
    format!("{}\n{}", HELP[i].0, HELP[i].1)
}

const HELP: [(&str, &str); 14] = [
    (
        "Overview",
        "Paint creates and edits pictures. Pick a tool from the tool box on the left, a color from the color box below, and drag on the white picture area.\nThe left mouse button draws with the foreground color and the right button with the background color.",
    ),
    (
        "Draw a line",
        "Click Line or Curve, then choose a width under the tool box and drag.\nHold SHIFT while dragging for a perfectly horizontal, vertical or diagonal line.\nTo bend a curve, click where the arc should be and drag. Each curve can bend twice.",
    ),
    (
        "Draw freehand",
        "Pencil draws one pixel wide. Brush and Airbrush offer shapes and sizes below the tool box.\nPress + or - on the numeric keypad to change the size further.",
    ),
    (
        "Draw shapes",
        "Choose Rectangle, Rounded Rectangle, Ellipse or Polygon and then outline, filled with outline, or solid.\nHold SHIFT for a square or a circle.\nFor a polygon, drag the first side, click each corner and double-click to close it.\nOutlines use the width last chosen for Line.",
    ),
    (
        "Fill an area",
        "Click Fill With Color, then click inside a closed area. If the outline has a gap, the color leaks through it.",
    ),
    (
        "Type text",
        "Click Text and drag a frame. Choose the font on the Fonts toolbar and type.\nIts last button turns smooth text off, for the old pixel look.\nClick outside the frame to place the text. It cannot be edited afterwards.\nText can only be typed at normal size.",
    ),
    (
        "Set colors",
        "Click a color for the foreground, right-click for the background.\nHold CTRL and click to set a third color, then hold CTRL while you draw with it.\nDouble-click a color, or use Edit Colors on the Colors menu, to mix your own.",
    ),
    ("Pick up a color", "Click Pick Color, then click a spot in the picture. Paint goes back to the tool you used before."),
    (
        "Erase",
        "Eraser paints with the background color.\nDrag with the right button to replace only the foreground color with the background color.",
    ),
    (
        "Select and move",
        "Use Select or Free-Form Select, then drag the selection to move it.\nHold CTRL while dragging to leave a copy, or SHIFT to leave a trail.\nDrag the handles to stretch it.",
    ),
    (
        "Flip, stretch and skew",
        "Flip/Rotate and Stretch/Skew on the Image menu change the selection, or the whole picture if nothing is selected.",
    ),
    (
        "Zoom",
        "Click Magnifier and then the area to enlarge, or choose a size below the tool box.\nAt 400% and above, Show Grid outlines each pixel. Show Thumbnail opens a normal-size view.",
    ),
    ("Picture size", "Use Attributes on the Image menu, or drag the handles at the edge of the picture."),
    (
        "Shortcuts on the Mac",
        "Both CTRL and COMMAND work for the shortcuts shown in the menus.\nOPTION opens the menus, just as ALT did in the original. F10 works too.",
    ),
];

/// Text for the "?" button in dialog captions.
pub fn context_help(title: &str, id: u32) -> &'static str {
    match id {
        OK => "Closes the dialog box and saves any changes you have made.",
        CANCEL => "Closes the dialog box without saving any changes you have made.",
        WIDTH => "Sets the width of the picture, in the units selected below.",
        HEIGHT => "Sets the height of the picture, in the units selected below.",
        INCHES | CM | PIXELS => "Sets the unit of measurement for width and height.",
        MONO => "Changes the picture to black and white. The colors cannot be brought back.",
        COLORS => "Lets the picture use colors.",
        TRANSPARENT | SELECT_COLOR | SWATCH => "Makes one color of the picture transparent. Available for GIF files.",
        DEFAULTS => "Resets the width and height to their usual values.",
        FLIP_H => "Flips the picture or selection from left to right.",
        FLIP_V => "Flips the picture or selection from top to bottom.",
        ROTATE | R90 | R180 | R270 => "Turns the picture or selection clockwise by the angle you choose.",
        STRETCH_H | STRETCH_V => "Changes the size by this percentage. 100 leaves it unchanged.",
        SKEW_H | SKEW_V => "Slants the picture or selection by this many degrees.",
        BASIC => "Click a color to use it.",
        CUSTOM => "Lists the colors you have mixed. Click one to use it or replace it.",
        DEFINE => "Expands the dialog box so you can mix your own colors.",
        RAINBOW | LUMBAR => "Drag to choose the hue and strength of the color. The bar at the right sets its brightness.",
        SAMPLE => "Shows the color you have mixed.",
        ADD => "Adds the color to the Custom colors list.",
        510..=515 => "Sets one component of the color.",
        201..=208 => "Sets how much the picture is magnified.",
        _ if title == "Custom Zoom" => "Shows how much the picture is magnified.",
        _ => "No Help topic is associated with this item.",
    }
}

/// Fills an area the size of the desktop with the picture, for use as wallpaper.
pub fn wallpaper(b: &Bitmap, w: i32, h: i32, tiled: bool) -> Bitmap {
    let mut o = Bitmap::new(w, h, DESKTOP);
    let (dx, dy) = ((w - b.w) / 2, (h - b.h) / 2);
    for y in 0..h {
        for x in 0..w {
            if tiled {
                o.put(x, y, b.get(x % b.w, y % b.h));
            } else if b.inside(x - dx, y - dy) {
                o.put(x, y, b.get(x - dx, y - dy));
            }
        }
    }
    o
}
