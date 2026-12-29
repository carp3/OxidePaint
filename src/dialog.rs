//! Classic dialog boxes: templates in dialog units, control drawing and input.

use crate::app::{Glyph, Key, caption_button, draw_scrollbar};
use crate::font::{Font, mnemonic};
use crate::surface::*;

pub const OK: u32 = 1;
pub const CANCEL: u32 = 2;
pub const YES: u32 = 6;
pub const NO: u32 = 7;
/// Sent to a dialog after the colour picker it asked for closes with OK.
pub const COLOR_PICKED: u32 = 0xC0C0;

#[derive(Clone, Debug)]
pub enum Kind {
    Label,
    LabelRight,
    LabelCenter,
    Group,
    Button,
    Radio,
    Check,
    Edit,
    Icon(Box<Sprite>),
    /// Sunken colour sample.
    Swatch(u32),
    /// Owner-drawn picture that reports mouse drags as commands.
    Image(Box<Surface>),
    List {
        items: Vec<String>,
        sel: usize,
        top: usize,
    },
    /// Sunken white page of wrapped text.
    Paper,
}

#[derive(Clone, Debug)]
pub struct Ctl {
    pub id: u32,
    pub kind: Kind,
    pub r: Rect,
    pub text: String,
    pub on: bool,
    pub enabled: bool,
    pub visible: bool,
    caret: usize,
    anchor: usize,
}

/// What a dialog procedure wants done after a command.
pub enum Act {
    None,
    End(bool),
    Alert(String),
    PickColor(u32),
    /// Ask a yes/no question; the command is sent back on Yes.
    Confirm(String, u32),
}

pub struct Dialog {
    pub title: String,
    pub w: i32,
    pub h: i32,
    pub ctls: Vec<Ctl>,
    pub default: u32,
    pub help_button: bool,
    focus: usize,
    pressed: Option<usize>,
    cap_press: Option<Glyph>,
    /// Pointer relative to the control being operated.
    pub mouse: (i32, i32),
    inside: bool,
    blink: bool,
    /// Arrow key pressed on a focused `Image`, as a direction.
    pub nav: Option<(i32, i32)>,
    /// Character limit of edit fields.
    pub limit: usize,
    pub picked: u32,
    pub active: bool,
    ticks: u32,
    helping: bool,
    tip: Option<(i32, i32, String)>,
}

pub enum Hit {
    None,
    Move,
    Cmd(u32),
}

/// Horizontal and vertical dialog units to pixels, for the 8pt dialog font.
fn du(x: i32, y: i32) -> (i32, i32) {
    ((x * 6 + 2).div_euclid(4), (y * 13 + 4).div_euclid(8))
}
pub fn units(r: [i32; 4]) -> Rect {
    let ((x, y), (w, h)) = (du(r[0], r[1]), du(r[2], r[3]));
    Rect::new(x, y, w, h)
}

pub const FRAME: i32 = 3;
pub const CAPTION: i32 = 19;

const RADIO: [&str; 12] = [
    "....ssss....",
    "..ssddddss..",
    ".sddwwwwddH.",
    ".sdwwwwwwlH.",
    "sdwwwwwwwwlH",
    "sdwwwwwwwwlH",
    "sdwwwwwwwwlH",
    "sdwwwwwwwwlH",
    ".sdwwwwwwlH.",
    ".sllwwwwllH.",
    "..HHllllHH..",
    "....HHHH....",
];
const TICK: [&str; 7] = ["......#", ".....##", "#...###", "##.###.", "#####..", ".###...", "..#...."];

impl Dialog {
    pub fn new(title: &str, wu: i32, hu: i32) -> Dialog {
        let (w, h) = du(wu, hu);
        Dialog {
            title: title.into(),
            w,
            h,
            ctls: vec![],
            default: OK,
            help_button: true,
            focus: 0,
            pressed: None,
            cap_press: None,
            mouse: (0, 0),
            inside: false,
            blink: true,
            nav: None,
            limit: 8,
            picked: 0,
            active: true,
            ticks: 0,
            helping: false,
            tip: None,
        }
    }
    pub fn add(&mut self, id: u32, kind: Kind, r: [i32; 4], text: &str) -> &mut Ctl {
        self.add_px(id, kind, units(r), text)
    }
    pub fn add_px(&mut self, id: u32, kind: Kind, r: Rect, text: &str) -> &mut Ctl {
        self.ctls.push(Ctl { id, kind, r, text: text.into(), on: false, enabled: true, visible: true, caret: 0, anchor: 0 });
        self.ctls.last_mut().unwrap()
    }
    pub fn ctl(&mut self, id: u32) -> &mut Ctl {
        self.ctls.iter_mut().find(|c| c.id == id).expect("unknown control")
    }
    pub fn text(&self, id: u32) -> &str {
        self.ctls.iter().find(|c| c.id == id).map_or("", |c| &c.text)
    }
    pub fn is_on(&self, id: u32) -> bool {
        self.ctls.iter().any(|c| c.id == id && c.on)
    }
    /// Turns on one radio button among `group`.
    pub fn radio(&mut self, group: &[u32], id: u32) {
        for c in &mut self.ctls {
            if group.contains(&c.id) {
                c.on = c.id == id;
            }
        }
    }
    pub fn set_text(&mut self, id: u32, t: &str) {
        let c = self.ctl(id);
        c.text = t.into();
        c.caret = t.chars().count();
        c.anchor = 0;
    }
    pub fn focus_id(&mut self, id: u32) {
        if let Some(i) = self.ctls.iter().position(|c| c.id == id) {
            self.set_focus(i);
        }
    }
    /// Focuses the first usable control; call once the dialog is built.
    pub fn ready(mut self) -> Dialog {
        if !self.can_focus(self.focus) {
            self.tab(1);
        } else {
            self.set_focus(self.focus);
        }
        self
    }

    pub fn focused(&self) -> u32 {
        self.ctls.get(self.focus).map_or(0, |c| c.id)
    }

    pub fn window_size(&self) -> (i32, i32) {
        (self.w + 2 * FRAME, self.h + 2 * FRAME + CAPTION)
    }

    fn can_focus(&self, i: usize) -> bool {
        self.ctls.get(i).is_some_and(|c| {
            c.enabled
                && c.visible
                && match c.kind {
                    Kind::Button | Kind::Edit | Kind::Check | Kind::List { .. } => true,
                    Kind::Image(_) => c.on,
                    // Only the chosen radio button of a set is a tab stop.
                    Kind::Radio => c.on || !self.siblings(i).iter().any(|&k| self.ctls[k].on),
                    _ => false,
                }
        })
    }
    /// Consecutive radio buttons around `i`.
    fn siblings(&self, i: usize) -> Vec<usize> {
        let radio = |k: usize| matches!(self.ctls[k].kind, Kind::Radio);
        let mut a = i;
        while a > 0 && radio(a - 1) {
            a -= 1;
        }
        (a..self.ctls.len()).take_while(|&k| radio(k)).collect()
    }
    fn set_focus(&mut self, i: usize) {
        self.focus = i;
        self.blink = true;
        let c = &mut self.ctls[i];
        if matches!(c.kind, Kind::Edit) {
            (c.anchor, c.caret) = (0, c.text.chars().count());
        }
    }
    fn tab(&mut self, d: i32) {
        let n = self.ctls.len() as i32;
        let mut i = self.focus as i32;
        for _ in 0..n {
            i = (i + d).rem_euclid(n);
            if self.can_focus(i as usize) {
                self.set_focus(i as usize);
                return;
            }
        }
    }

    fn close_rect(&self) -> Rect {
        Rect::new(self.window_size().0 - 21, 5, 16, 14)
    }
    fn help_rect(&self) -> Rect {
        self.close_rect().offset(-18, 0)
    }

    // -------------------------------------------------------------- drawing

    pub fn render(&self, f: &Font) -> Surface {
        let (w, h) = self.window_size();
        let mut s = Surface::new(w, h, FACE);
        s.raised_window(s.bounds());
        s.fill(Rect::new(3, 3, w - 6, 18), if self.active { SEL } else { SHADOW });
        f.draw(&mut s, 5, 5, &self.title, if self.active { SELTEXT } else { FACE }, true);
        let down = |g| self.cap_press == Some(g) && self.inside;
        caption_button(&mut s, self.close_rect(), Glyph::Close, down(Glyph::Close));
        if self.help_button {
            caption_button(&mut s, self.help_rect(), Glyph::Help, down(Glyph::Help));
        }
        for (i, c) in self.ctls.iter().enumerate().filter(|c| c.1.visible) {
            self.draw_ctl(&mut s, f, i, c);
        }
        if let Some((x, y, t)) = &self.tip {
            let lines = f.wrap(t, 200);
            let tw = lines.iter().map(|l| f.width(l, false)).max().unwrap_or(0);
            let r = Rect::new(
                (*x).min(w - tw - 14).max(0),
                (*y).min(h - 13 * lines.len() as i32 - 8),
                tw + 12,
                13 * lines.len() as i32 + 6,
            );
            s.fill(r, INFOBK);
            s.frame(r, 0);
            for (k, l) in lines.iter().enumerate() {
                f.draw(&mut s, r.x + 6, r.y + 3 + 13 * k as i32, l, TEXT, false);
            }
        }
        s
    }

    fn label(s: &mut Surface, f: &Font, x: i32, y: i32, t: &str, enabled: bool) {
        if !enabled {
            f.draw_label(s, x + 1, y + 1, t, HILIGHT);
        }
        f.draw_label(s, x, y, t, if enabled { TEXT } else { SHADOW });
    }

    fn draw_ctl(&self, s: &mut Surface, f: &Font, i: usize, c: &Ctl) {
        let r = c.r.offset(FRAME, FRAME + CAPTION);
        let focus = self.focus == i && self.active;
        let down = self.pressed == Some(i) && self.inside;
        match &c.kind {
            Kind::Label | Kind::LabelRight | Kind::LabelCenter => {
                let mut y = r.y;
                for line in c
                    .text
                    .split('\n')
                    .flat_map(|l| if f.label_width(l) > r.w && r.h > 20 { f.wrap(l, r.w) } else { vec![l.into()] })
                {
                    let w = f.label_width(&line);
                    let x = match c.kind {
                        Kind::LabelRight => r.right() - w,
                        Kind::LabelCenter => r.x + (r.w - w) / 2,
                        _ => r.x,
                    };
                    // Tabs move to the next multiple of eight average characters.
                    let mut tx = x;
                    for (k, part) in line.split('\t').enumerate() {
                        if k > 0 {
                            tx = r.x + ((tx - r.x) / 48 + 1) * 48;
                        }
                        Self::label(s, f, tx, y, part, c.enabled);
                        tx += f.label_width(part);
                    }
                    y += 13;
                }
            }
            Kind::Group => {
                s.etched(Rect::new(r.x, r.y + 6, r.w, r.h - 6));
                if !c.text.is_empty() {
                    s.fill(Rect::new(r.x + 7, r.y, f.label_width(&c.text) + 4, 13), FACE);
                    Self::label(s, f, r.x + 9, r.y, &c.text, true);
                }
            }
            Kind::Button => {
                let mut b = r;
                let default = c.enabled && if self.focused_button() { focus } else { c.id == self.default };
                s.fill(b, FACE);
                if default || down {
                    s.frame(b, 0);
                    b = b.inset(1, 1);
                }
                if down {
                    s.frame(b, SHADOW);
                } else {
                    s.button(b, false);
                }
                let d = down as i32;
                let w = f.label_width(&c.text);
                Self::label(s, f, r.x + (r.w - w) / 2 + d, r.y + (r.h - 14) / 2 + d, &c.text, c.enabled);
                if focus {
                    s.focus_rect(r.inset(4, 4));
                }
            }
            Kind::Radio | Kind::Check => {
                let ty = r.y + (r.h - 13) / 2;
                let ly = r.y + (r.h - 14) / 2;
                if matches!(c.kind, Kind::Radio) {
                    for (j, row) in RADIO.iter().enumerate() {
                        for (k, ch) in row.bytes().enumerate() {
                            let col = match ch {
                                b's' => SHADOW,
                                b'd' => DKSHADOW,
                                b'w' if down || !c.enabled => FACE,
                                b'w' => WINDOW,
                                b'l' => LIGHT,
                                b'H' => HILIGHT,
                                _ => continue,
                            };
                            s.put(r.x + 1 + k as i32, ty + j as i32, col);
                        }
                    }
                    if c.on {
                        s.glyph(r.x + 5, ty + 4, &[".##.", "####", "####", ".##."], if c.enabled { 0 } else { SHADOW });
                    }
                } else {
                    let b = Rect::new(r.x, ty, 13, 13);
                    s.sunken(b);
                    s.fill(b.inset(2, 2), if down || !c.enabled { FACE } else { WINDOW });
                    if c.on {
                        s.glyph(b.x + 3, b.y + 3, &TICK, if c.enabled { 0 } else { SHADOW });
                    }
                }
                Self::label(s, f, r.x + 18, ly, &c.text, c.enabled);
                if focus {
                    s.focus_rect(Rect::new(r.x + 17, r.y, f.label_width(&c.text) + 2, r.h));
                }
            }
            Kind::Edit => {
                s.sunken(r);
                let q = r.inset(2, 2);
                s.fill(q, if c.enabled { WINDOW } else { FACE });
                let old = s.push_clip(q);
                let chars: Vec<char> = c.text.chars().collect();
                let w = |n: usize| chars[..n].iter().map(|&ch| f.glyph(ch).adv).sum::<i32>();
                let shift = (w(c.caret) - (q.w - 4)).max(0);
                let (x, y) = (r.x + 3 - shift, r.y + 3);
                f.draw(s, x, y, &c.text, if c.enabled { TEXT } else { SHADOW }, false);
                if focus {
                    let (a, b) = (c.caret.min(c.anchor), c.caret.max(c.anchor));
                    if a != b {
                        let sr = Rect::new(x + w(a), y, w(b) - w(a), 13);
                        s.fill(sr, SEL);
                        let inner = s.push_clip(sr);
                        f.draw(s, x, y, &c.text, SELTEXT, false);
                        s.set_clip(inner);
                    } else if self.blink {
                        s.vline(x + w(c.caret), y, 13, 0);
                    }
                }
                s.set_clip(old);
            }
            Kind::Icon(p) => p.draw(s, r.x, r.y),
            Kind::Swatch(col) => {
                s.thin_sunken(r);
                s.fill(r.inset(1, 1), *col);
            }
            Kind::Image(p) => s.blit(p, r.x, r.y),
            Kind::Paper => {
                s.sunken(r);
                s.fill(r.inset(2, 2), WINDOW);
                let mut y = r.y + 7;
                for (k, para) in c.text.split('\n').enumerate() {
                    for l in f.wrap(para, r.w - 16) {
                        f.draw(s, r.x + 8, y, &l, TEXT, k == 0);
                        y += 13;
                    }
                    y += 6;
                }
            }
            Kind::List { items, sel, top } => {
                s.sunken(r);
                let q = r.inset(2, 2);
                s.fill(q, WINDOW);
                let rows = (q.h / 13) as usize;
                let bar = items.len() > rows;
                let old = s.push_clip(Rect::new(q.x, q.y, q.w - if bar { 16 } else { 0 }, q.h));
                for (k, t) in items.iter().enumerate().skip(*top).take(rows + 1) {
                    let y = q.y + 13 * (k - top) as i32;
                    let row = Rect::new(q.x, y, q.w - if bar { 16 } else { 0 }, 13);
                    if k == *sel {
                        s.fill(row, SEL);
                    }
                    f.draw(s, q.x + 2, y, t, if k == *sel { SELTEXT } else { TEXT }, false);
                    if k == *sel && focus {
                        s.focus_rect(row);
                    }
                }
                s.set_clip(old);
                if bar {
                    let b = Rect::new(q.right() - 16, q.y, 16, q.h);
                    draw_scrollbar(s, b, true, list_thumb(b, items.len(), rows, *top), false, false);
                }
            }
        }
    }

    fn focused_button(&self) -> bool {
        self.ctls.get(self.focus).is_some_and(|c| matches!(c.kind, Kind::Button))
    }

    // ---------------------------------------------------------------- input

    fn local(&self, i: usize, x: i32, y: i32) -> (i32, i32) {
        let r = self.ctls[i].r;
        (x - FRAME - r.x, y - FRAME - CAPTION - r.y)
    }
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        let hit = |c: &Ctl| c.visible && c.r.offset(FRAME, FRAME + CAPTION).contains(x, y);
        (0..self.ctls.len()).rev().find(|&i| hit(&self.ctls[i]) && !matches!(self.ctls[i].kind, Kind::Group))
    }

    pub fn mouse_down(&mut self, x: i32, y: i32, f: &Font) -> Hit {
        self.inside = true;
        if self.tip.take().is_some() {
            return Hit::None;
        }
        if self.helping {
            self.helping = false;
            if let Some(i) = self.at(x, y) {
                let t = crate::dialogs::context_help(&self.title, self.ctls[i].id);
                self.tip = Some((x, y, t.into()));
            }
            return Hit::None;
        }
        for (g, r) in [(Glyph::Close, self.close_rect()), (Glyph::Help, self.help_rect())] {
            if r.contains(x, y) && (g == Glyph::Close || self.help_button) {
                self.cap_press = Some(g);
                return Hit::None;
            }
        }
        if y < FRAME + CAPTION {
            return Hit::Move;
        }
        let Some(i) = self.at(x, y).filter(|&i| self.ctls[i].enabled) else { return Hit::None };
        self.mouse = self.local(i, x, y);
        let (m, r, id) = (self.mouse, self.ctls[i].r, self.ctls[i].id);
        match &mut self.ctls[i].kind {
            Kind::Button | Kind::Check => {
                self.pressed = Some(i);
                self.focus = i;
            }
            Kind::Radio => {
                self.pressed = Some(i);
                // Selecting on press keeps it focusable straight away.
                self.focus = i;
            }
            Kind::Edit => {
                self.focus = i;
                self.pressed = Some(i);
                let k = self.edit_index(i, m.0, f);
                let c = &mut self.ctls[i];
                (c.caret, c.anchor) = (k, k);
                self.blink = true;
            }
            Kind::Image(_) => {
                self.pressed = Some(i);
                if self.ctls[i].on {
                    self.focus = i;
                }
                return Hit::Cmd(self.ctls[i].id);
            }
            Kind::List { items, sel, top } => {
                self.focus = i;
                self.pressed = Some(i);
                let rows = ((r.h - 4) / 13) as usize;
                let max = items.len().saturating_sub(rows);
                if max > 0 && m.0 >= r.w - 18 {
                    self.pressed = None;
                    *top = if m.1 < 18 {
                        top.saturating_sub(1)
                    } else if m.1 > r.h - 18 {
                        (*top + 1).min(max)
                    } else {
                        ((m.1 - 18) as usize * max / (r.h - 36).max(1) as usize).min(max)
                    };
                    return Hit::None;
                }
                *sel = (*top + ((m.1 - 2).max(0) / 13) as usize).min(items.len().saturating_sub(1));
                return Hit::Cmd(id);
            }
            _ => {}
        }
        Hit::None
    }

    fn edit_index(&self, i: usize, x: i32, f: &Font) -> usize {
        let mut w = 3;
        let c = &self.ctls[i];
        for (k, ch) in c.text.chars().enumerate() {
            let a = f.glyph(ch).adv;
            if x < w + a / 2 {
                return k;
            }
            w += a;
        }
        c.text.chars().count()
    }

    pub fn mouse_move(&mut self, x: i32, y: i32, f: &Font) -> Hit {
        if let Some(g) = self.cap_press {
            self.inside = if g == Glyph::Close { self.close_rect() } else { self.help_rect() }.contains(x, y);
        }
        let Some(i) = self.pressed else { return Hit::None };
        self.mouse = self.local(i, x, y);
        self.inside = self.at(x, y) == Some(i);
        match self.ctls[i].kind {
            Kind::Edit => {
                self.ctls[i].caret = self.edit_index(i, self.mouse.0, f);
                Hit::None
            }
            Kind::Image(_) => Hit::Cmd(self.ctls[i].id),
            _ => Hit::None,
        }
    }

    pub fn mouse_up(&mut self, x: i32, y: i32) -> Hit {
        if let Some(g) = self.cap_press.take() {
            let r = if g == Glyph::Close { self.close_rect() } else { self.help_rect() };
            if r.contains(x, y) {
                if g == Glyph::Close {
                    return Hit::Cmd(CANCEL);
                }
                self.helping = true;
            }
            return Hit::None;
        }
        let Some(i) = self.pressed.take() else { return Hit::None };
        if self.at(x, y) == Some(i) && !matches!(self.ctls[i].kind, Kind::Edit | Kind::Image(_) | Kind::List { .. }) {
            return self.click(i);
        }
        Hit::None
    }

    fn click(&mut self, i: usize) -> Hit {
        match self.ctls[i].kind {
            Kind::Check => self.ctls[i].on ^= true,
            Kind::Radio => {
                for k in self.siblings(i) {
                    self.ctls[k].on = k == i;
                }
            }
            _ => {}
        }
        Hit::Cmd(self.ctls[i].id)
    }

    pub fn helping(&self) -> bool {
        self.helping
    }
    /// The pointer is over an editable field.
    pub fn over_edit(&self, x: i32, y: i32) -> bool {
        self.at(x, y).is_some_and(|i| matches!(self.ctls[i].kind, Kind::Edit))
    }
    /// Text selected in the focused edit field, if any.
    pub fn selected_text(&self) -> Option<String> {
        let c = &self.ctls[self.focus];
        let (a, b) = (c.caret.min(c.anchor), c.caret.max(c.anchor));
        (matches!(c.kind, Kind::Edit) && a != b).then(|| c.text.chars().skip(a).take(b - a).collect())
    }
    pub fn insert(&mut self, s: &str) -> Hit {
        let c = &mut self.ctls[self.focus];
        if !matches!(c.kind, Kind::Edit) {
            return Hit::None;
        }
        let (a, b) = (c.caret.min(c.anchor), c.caret.max(c.anchor));
        let mut v: Vec<char> = c.text.chars().collect();
        let add: Vec<char> = s.chars().filter(|c| !c.is_control()).take(self.limit.saturating_sub(v.len() - (b - a))).collect();
        let n = add.len();
        v.splice(a..b, add);
        c.text = v.into_iter().collect();
        (c.caret, c.anchor) = (a + n, a + n);
        self.blink = true;
        Hit::Cmd(c.id)
    }

    pub fn key(&mut self, k: Key, shift: bool, alt: bool) -> Hit {
        if self.tip.take().is_some() {
            return Hit::None;
        }
        let editing = matches!(self.ctls[self.focus].kind, Kind::Edit);
        if let Key::Char(ch) = k {
            if ch == '\t' {
                self.tab(if shift { -1 } else { 1 });
                return Hit::None;
            }
            if alt || !editing {
                if ch == ' ' && !alt {
                    return if self.can_focus(self.focus) { self.click(self.focus) } else { Hit::None };
                }
                return self.mnemonic(ch);
            }
            return self.insert(&ch.to_string());
        }
        match k {
            Key::Enter => {
                return if self.focused_button() { self.click(self.focus) } else { Hit::Cmd(self.default) };
            }
            Key::Escape => return Hit::Cmd(CANCEL),
            _ => {}
        }
        let i = self.focus;
        if matches!(self.ctls[i].kind, Kind::Image(_)) {
            self.nav = match k {
                Key::Left => Some((-1, 0)),
                Key::Right => Some((1, 0)),
                Key::Up => Some((0, -1)),
                Key::Down => Some((0, 1)),
                _ => return Hit::None,
            };
            return Hit::Cmd(self.ctls[i].id);
        }
        if editing {
            let c = &mut self.ctls[i];
            let n = c.text.chars().count();
            let to = match k {
                Key::Left => c.caret.saturating_sub(1),
                Key::Right => (c.caret + 1).min(n),
                Key::Home | Key::Up => 0,
                Key::End | Key::Down => n,
                Key::Backspace | Key::Delete => {
                    if c.caret == c.anchor {
                        c.anchor = if k == Key::Backspace { c.caret.saturating_sub(1) } else { (c.caret + 1).min(n) };
                    }
                    return self.insert("");
                }
                _ => return Hit::None,
            };
            c.caret = to;
            if !shift {
                c.anchor = to;
            }
            self.blink = true;
            return Hit::None;
        }
        let d = match k {
            Key::Up | Key::Left => -1,
            Key::Down | Key::Right => 1,
            _ => return Hit::None,
        };
        let rows = ((self.ctls[i].r.h - 4) / 13) as usize;
        if let Kind::List { items, sel, top } = &mut self.ctls[i].kind {
            *sel = (*sel as i32 + d).clamp(0, items.len() as i32 - 1) as usize;
            *top = (*top).clamp((*sel + 1).saturating_sub(rows), *sel);
            return Hit::Cmd(self.ctls[i].id);
        }
        if matches!(self.ctls[i].kind, Kind::Radio) {
            let g = self.siblings(i);
            let at = g.iter().position(|&x| x == i).unwrap_or(0) as i32;
            for step in 1..=g.len() as i32 {
                let j = g[(at + d * step).rem_euclid(g.len() as i32) as usize];
                if self.ctls[j].enabled {
                    self.focus = j;
                    return self.click(j);
                }
            }
        }
        if self.focused_button() {
            self.tab(d);
        }
        Hit::None
    }

    fn mnemonic(&mut self, ch: char) -> Hit {
        let ch = ch.to_ascii_lowercase();
        let Some(i) = self
            .ctls
            .iter()
            .position(|c| c.visible && c.enabled && !matches!(c.kind, Kind::Edit) && mnemonic(&c.text) == Some(ch))
        else {
            return Hit::None;
        };
        match self.ctls[i].kind {
            // A label passes its mnemonic on to the control after it.
            Kind::Label | Kind::LabelRight | Kind::Group => {
                if let Some(j) = (i + 1..self.ctls.len()).find(|&j| self.can_focus(j)) {
                    self.set_focus(j);
                }
                Hit::None
            }
            _ => {
                self.focus = i;
                self.click(i)
            }
        }
    }

    /// 50 ms heartbeat; true when the caret blinked.
    pub fn tick(&mut self) -> bool {
        self.ticks += 1;
        if self.ticks.is_multiple_of(10) {
            self.blink = !self.blink;
            return true;
        }
        false
    }
}

pub fn list_thumb(b: Rect, n: usize, rows: usize, top: usize) -> (i32, i32) {
    let track = b.h - 32;
    let t = (track * rows as i32 / n.max(1) as i32).max(8);
    (b.y + 16 + (track - t) * top as i32 / (n - rows).max(1) as i32, t)
}

/// Drop-down list used by the Fonts toolbar.
pub struct DropList {
    pub items: Vec<String>,
    pub hot: usize,
    pub top: usize,
    pub w: i32,
    rows: usize,
}

impl DropList {
    pub fn new(items: Vec<String>, hot: usize, w: i32) -> DropList {
        let rows = items.len().clamp(1, 10);
        let top = hot.saturating_sub(rows / 2).min(items.len() - rows.min(items.len()));
        DropList { items, hot, top, w, rows }
    }
    pub fn h(&self) -> i32 {
        self.rows as i32 * 13 + 2
    }
    fn bar(&self) -> Option<Rect> {
        (self.items.len() > self.rows).then(|| Rect::new(self.w - 17, 1, 16, self.h() - 2))
    }
    pub fn scroll(&mut self, d: i32) {
        self.top = (self.top as i32 + d).clamp(0, (self.items.len() - self.rows) as i32) as usize;
    }
    pub fn scroll_to(&mut self, y: i32) {
        let max = self.items.len() - self.rows;
        if y < 17 {
            self.scroll(-1);
        } else if y > self.h() - 17 {
            self.scroll(1);
        } else {
            self.top = ((y - 17) as usize * max / (self.h() - 34).max(1) as usize).min(max);
        }
    }
    pub fn in_bar(&self, x: i32, y: i32) -> bool {
        self.bar().is_some_and(|b| b.contains(x, y))
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        let inside = x > 0 && x < self.w - 1 && y > 0 && y < self.h() - 1 && !self.in_bar(x, y);
        inside.then(|| self.top + ((y - 1) / 13) as usize).filter(|&i| i < self.items.len())
    }
    pub fn step(&mut self, d: i32) {
        self.hot = (self.hot as i32 + d).clamp(0, self.items.len() as i32 - 1) as usize;
        self.top = self.top.clamp((self.hot + 1).saturating_sub(self.rows), self.hot);
    }
    pub fn render(&self, f: &Font) -> Surface {
        let mut s = Surface::new(self.w, self.h(), WINDOW);
        s.frame(s.bounds(), 0);
        for k in 0..self.rows {
            let i = self.top + k;
            let row = Rect::new(1, 1 + 13 * k as i32, self.w - 2, 13);
            if i == self.hot {
                s.fill(row, SEL);
            }
            f.draw(&mut s, 3, row.y, &self.items[i], if i == self.hot { SELTEXT } else { TEXT }, false);
        }
        if let Some(b) = self.bar() {
            draw_scrollbar(&mut s, b, true, list_thumb(b, self.items.len(), self.rows, self.top), false, false);
        }
        s
    }
}
