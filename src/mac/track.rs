//! Modal loops: menus, dialogs, drop-down lists and window dragging.

use super::event::{Ev, What};
use super::window::{Win, screen_area, work_area};
use super::{Host, MIN_SIZE};
use objc2_app_kit::{NSBeep, NSPopUpMenuWindowLevel, NSScreenSaverWindowLevel};
use oxidepaint::accel::{Press, code};
use oxidepaint::app::*;
use oxidepaint::dialog::*;
use oxidepaint::dialogs::{Buttons, Modal};
use oxidepaint::font::mnemonic;
use oxidepaint::menu::{self, Item, Popup};
use oxidepaint::res::Cursor;
use oxidepaint::surface::*;

/// Ticks the pointer rests on a submenu before it opens (400 ms).
const SUBMENU_DELAY: u32 = 7;

struct Level {
    popup: Popup,
    win: Win,
}

struct Tracker {
    /// The menu bar's menus and which one is open.
    bar: Option<(Vec<Vec<Item>>, usize)>,
    levels: Vec<Level>,
    /// The button that opened the menu is still down.
    held: bool,
    /// The highlight follows the pointer, not the keyboard.
    hover: bool,
    rest: u32,
}

enum Step {
    Go,
    Done(Option<u32>),
    /// Close, and let the event act on whatever is underneath.
    PassOn,
}

impl Host {
    // ----------------------------------------------------------------- menus

    /// Runs the menu bar. Without a menu number only the first title is highlighted.
    pub fn menu_bar(&mut self, open: Option<usize>, mouse: bool) {
        if self.preview.is_some() {
            return;
        }
        let menus = self.app.menus();
        let mut t = Tracker { bar: Some((menus, open.unwrap_or(0))), levels: vec![], held: mouse, hover: mouse, rest: 0 };
        self.app.menu_hot = Some((open.unwrap_or(0), open.is_some()));
        if let Some(i) = open {
            self.open_title(&mut t, i, !mouse);
        }
        self.run_menu(t);
    }

    pub fn system_menu(&mut self, at: (i32, i32), mouse: bool) {
        let mut items = menu::system_menu();
        self.app.apply_state(&mut items);
        if let Some(c) = self.track_menu(items, at, mouse) {
            self.command(c);
        }
    }

    pub fn track_menu(&mut self, items: Vec<Item>, at: (i32, i32), mouse: bool) -> Option<u32> {
        let mut t = Tracker { bar: None, levels: vec![], held: mouse, hover: mouse, rest: 0 };
        self.push_level(&mut t, items, at, !mouse);
        self.track(t)
    }

    fn run_menu(&mut self, t: Tracker) {
        if let Some(c) = self.track(t) {
            self.command(c);
        }
    }

    fn push_level(&mut self, t: &mut Tracker, items: Vec<Item>, at: (i32, i32), first: bool) {
        let mut popup = Popup::new(items, &self.app.font);
        if first {
            popup.hot = popup.step(1);
        }
        let area = work_area(self.mtm, at);
        let mut r = Rect::new(at.0, at.1, popup.w, popup.h);
        if r.bottom() > area.bottom() {
            // Menus open upwards when there is no room below.
            r.y = (at.1 - popup.h).max(area.y).min(area.bottom() - popup.h);
        }
        r.x = r.x.min(area.right() - r.w).max(area.x);
        let win = Win::popup(self.mtm, r);
        win.ns.setLevel(NSPopUpMenuWindowLevel);
        win.show(&popup.render(&self.app.font));
        win.ns.orderFrontRegardless();
        t.levels.push(Level { popup, win });
        t.rest = 0;
    }

    fn open_title(&mut self, t: &mut Tracker, i: usize, first: bool) {
        t.levels.drain(..).for_each(|l| l.win.close());
        let r = self.app.menu_rects()[i];
        let m = self.main.rect();
        let Some((menus, cur)) = &mut t.bar else { return };
        *cur = i;
        let items = menus[i].clone();
        self.app.menu_hot = Some((i, true));
        self.push_level(t, items, (m.x + r.x, m.y + r.bottom()), first);
    }

    fn open_sub(&mut self, t: &mut Tracker, first: bool) {
        let Some(l) = t.levels.last() else { return };
        let Some(i) = l.popup.hot else { return };
        if let Item::Sub { items, .. } = &l.popup.items[i] {
            let (items, r) = (items.clone(), l.win.rect());
            let at = (r.right() - 6, r.y + l.popup.rects[i].y - 3);
            self.push_level(t, items, at, first);
        }
    }

    /// Highlights an item and closes submenus that no longer belong.
    fn set_hot(&mut self, t: &mut Tracker, level: usize, hot: Option<usize>) {
        if t.levels[level].popup.hot == hot {
            return;
        }
        t.levels.drain(level + 1..).for_each(|l| l.win.close());
        let l = &mut t.levels[level];
        l.popup.hot = hot;
        l.win.show(&l.popup.render(&self.app.font));
        t.rest = 0;
    }

    fn menu_hint(&self, t: &Tracker) -> String {
        for l in t.levels.iter().rev() {
            match l.popup.hot.map(|i| &l.popup.items[i]) {
                Some(Item::Cmd { id, .. }) => return menu::help_text(*id).into(),
                Some(_) => return String::new(),
                None => {}
            }
        }
        t.bar.as_ref().map_or(String::new(), |b| menu::TITLE_HELP[b.1].into())
    }

    fn track(&mut self, mut t: Tracker) -> Option<u32> {
        self.set_cursor(Cursor::Arrow);
        let result = loop {
            self.app.hint = Some(self.menu_hint(&t));
            self.dirty = true;
            let e = self.pump();
            match self.menu_step(&mut t, &e) {
                Step::Go => {}
                Step::Done(c) => break c,
                Step::PassOn => {
                    self.queue.push_front(e);
                    break None;
                }
            }
        };
        t.levels.into_iter().for_each(|l| l.win.close());
        self.app.menu_hot = None;
        self.app.hint = None;
        self.app.tool_hint = None;
        self.dirty = true;
        self.paint();
        result
    }

    fn menu_step(&mut self, t: &mut Tracker, e: &Ev) -> Step {
        let over = t.levels.iter().rposition(|l| l.win.rect().contains(e.x, e.y));
        let (x, y) = self.local(e);
        let title = t.bar.as_ref().and_then(|_| self.app.menu_rects().iter().position(|r| r.contains(x, y)));
        let hit = over.map(|k| {
            let r = t.levels[k].win.rect();
            (k, t.levels[k].popup.hit(e.x - r.x, e.y - r.y))
        });
        match &e.what {
            What::Move => {
                t.hover = true;
                self.set_cursor(Cursor::Arrow);
                if let Some((k, i)) = hit {
                    let real = i.filter(|&i| !matches!(t.levels[k].popup.items[i], Item::Sep));
                    self.set_hot(t, k, real);
                } else if let Some(i) = title {
                    if t.levels.is_empty() {
                        if let Some(b) = &mut t.bar {
                            b.1 = i;
                        }
                        self.app.menu_hot = Some((i, false));
                    } else if t.bar.as_ref().is_some_and(|b| b.1 != i) {
                        self.open_title(t, i, false);
                    }
                } else if let Some(k) = t.levels.len().checked_sub(1) {
                    // Leaving the menu clears the highlight, except on an open submenu's parent.
                    self.set_hot(t, k, None);
                }
            }
            What::Tick => {
                t.rest += 1;
                let open = t.levels.last().and_then(|l| l.popup.hot.map(|i| matches!(l.popup.items[i], Item::Sub { .. })));
                if t.rest == SUBMENU_DELAY && open == Some(true) && t.hover {
                    self.open_sub(t, false);
                }
            }
            What::Down(..) => {
                t.held = true;
                if hit.is_some() {
                    self.open_sub(t, false);
                } else if let Some(i) = title {
                    if !t.levels.is_empty() && t.bar.as_ref().is_some_and(|b| b.1 == i) {
                        return Step::Done(None);
                    }
                    self.open_title(t, i, false);
                } else {
                    return Step::PassOn;
                }
            }
            What::Up(_) => {
                let was = std::mem::take(&mut t.held);
                if let Some((k, Some(i))) = hit {
                    return self.choose(t, k, i);
                }
                if was && hit.is_none() && title.is_none() && t.bar.is_some() {
                    return Step::Done(None);
                }
            }
            What::Key(p, k) => return self.menu_key(t, *p, *k, e),
            What::AltTap | What::Focus(_) => {
                if let What::Focus(on) = e.what {
                    self.set_active(on);
                }
                return Step::Done(None);
            }
            What::Input(_) => {}
            What::Note(_) => return Step::PassOn,
            What::Wheel(..) => {}
        }
        Step::Go
    }

    fn choose(&mut self, t: &mut Tracker, level: usize, i: usize) -> Step {
        match &t.levels[level].popup.items[i] {
            Item::Cmd { id, enabled: true, .. } => Step::Done(Some(*id)),
            Item::Sub { .. } if level + 1 == t.levels.len() => {
                self.open_sub(t, true);
                Step::Go
            }
            _ => Step::Go,
        }
    }

    fn menu_key(&mut self, t: &mut Tracker, p: Press, k: Option<Key>, e: &Ev) -> Step {
        t.hover = false;
        let last = t.levels.len().checked_sub(1);
        let turn = |t: &Tracker, d: i32| t.bar.as_ref().map(|b| (b.1 as i32 + d).rem_euclid(menu::TITLES.len() as i32) as usize);
        match (k, last) {
            _ if p.code == code::F10 || (p.code == code::F4 && p.alt) => return Step::Done(None),
            _ if e.cmd => return Step::PassOn,
            (Some(Key::Escape), None) => return Step::Done(None),
            (Some(Key::Escape), Some(0)) => {
                if t.bar.is_none() {
                    return Step::Done(None);
                }
                t.levels.drain(..).for_each(|l| l.win.close());
                self.app.menu_hot = t.bar.as_ref().map(|b| (b.1, false));
            }
            (Some(Key::Escape), Some(_)) => {
                if let Some(l) = t.levels.pop() {
                    l.win.close();
                }
            }
            (Some(d @ (Key::Up | Key::Down)), Some(n)) => {
                let to = t.levels[n].popup.step(if d == Key::Down { 1 } else { -1 });
                self.set_hot(t, n, to);
            }
            (Some(Key::Down | Key::Up | Key::Enter), None) => {
                if let Some(i) = turn(t, 0) {
                    self.open_title(t, i, true);
                }
            }
            (Some(Key::Right), Some(n))
                if matches!(t.levels[n].popup.hot.map(|i| &t.levels[n].popup.items[i]), Some(Item::Sub { .. })) =>
            {
                self.open_sub(t, true);
            }
            (Some(Key::Left), Some(n)) if n > 0 => {
                if let Some(l) = t.levels.pop() {
                    l.win.close();
                }
            }
            (Some(d @ (Key::Left | Key::Right)), n) => {
                if let Some(i) = turn(t, if d == Key::Right { 1 } else { -1 }) {
                    if n.is_some() {
                        self.open_title(t, i, true);
                    } else {
                        if let Some(b) = &mut t.bar {
                            b.1 = i;
                        }
                        self.app.menu_hot = Some((i, false));
                    }
                }
            }
            (Some(Key::Enter), Some(n)) => {
                return match t.levels[n].popup.hot {
                    Some(i) => self.choose(t, n, i),
                    None => Step::Done(None),
                };
            }
            (_, None) => {
                if let Some(i) = menu::TITLES.iter().position(|l| p.ch != '\0' && mnemonic(l) == Some(p.ch.to_ascii_lowercase()))
                {
                    self.open_title(t, i, true);
                }
            }
            (_, Some(n)) => {
                let ch = p.ch.to_ascii_lowercase();
                if let Some(i) = t.levels[n].popup.items.iter().position(|i| ch != '\0' && i.mnemonic() == Some(ch)) {
                    self.set_hot(t, n, Some(i));
                    return self.choose(t, n, i);
                }
                if ch != '\0' {
                    NSBeep();
                }
            }
        }
        Step::Go
    }

    // --------------------------------------------------------------- dialogs

    pub fn dialog(&mut self, m: Modal) {
        self.run_modal(m);
    }

    pub fn alert(&mut self, text: &str) {
        self.ask(text, Buttons::Ok);
    }

    /// Shows a message box and returns the button chosen.
    pub fn ask(&mut self, text: &str, b: Buttons) -> u32 {
        let m = Modal::message(text, b, &self.app.font);
        self.run_modal(m).result
    }

    pub fn run_modal(&mut self, mut m: Modal) -> Modal {
        let (w, h) = m.dlg.window_size();
        let p = self.main.rect();
        let area = work_area(self.mtm, (p.x + p.w / 2, p.y + p.h / 2));
        let x = (p.x + (p.w - w) / 2).min(area.right() - w).max(area.x);
        let y = (p.y + (p.h - h) / 2).min(area.bottom() - h).max(area.y);
        let win = Win::popup(self.mtm, Rect::new(x, y, w, h));
        self.modals += 1;
        self.set_active(self.focus);
        self.paint();
        m.dlg.active = self.focus;
        win.show(&m.dlg.render(&self.app.font));
        win.title(&m.dlg.title);
        win.attach_to(&self.main);
        self.dirty = true;
        let mut redraw = false;
        loop {
            if std::mem::take(&mut redraw) {
                win.show(&m.dlg.render(&self.app.font));
            }
            let e = self.pump();
            let r = win.rect();
            let (x, y) = (e.x - r.x, e.y - r.y);
            redraw = true;
            let hit = match &e.what {
                What::Down(Btn::Left, _) if e.win == win.id() => m.dlg.mouse_down(x, y, &self.app.font),
                What::Down(..) => {
                    if e.win != win.id() && self.ours(&e) {
                        NSBeep();
                    }
                    Hit::None
                }
                What::Move => {
                    let over = m.dlg.over_edit(x, y) && r.contains(e.x, e.y);
                    let c = if m.dlg.helping() {
                        Cursor::Help
                    } else if over {
                        Cursor::IBeam
                    } else {
                        Cursor::Arrow
                    };
                    self.set_cursor(c);
                    m.dlg.mouse_move(x, y, &self.app.font)
                }
                What::Up(Btn::Left) => m.dlg.mouse_up(x, y),
                What::Key(p, k) => self.dialog_key(&mut m, *p, *k, &e),
                What::Tick => {
                    redraw = m.dlg.tick();
                    self.ticks = self.ticks.wrapping_add(1);
                    Hit::None
                }
                What::Focus(on) => {
                    m.dlg.active = *on;
                    self.dirty = true;
                    Hit::None
                }
                // Quitting or opening a file has to wait until the dialog is closed.
                What::Note(_) => {
                    win.ns.orderFront(None);
                    NSBeep();
                    redraw = false;
                    Hit::None
                }
                _ => {
                    redraw = false;
                    Hit::None
                }
            };
            let mut cmd = match hit {
                Hit::None => continue,
                Hit::Move => {
                    self.drag_window(&win, &e);
                    continue;
                }
                Hit::Cmd(c) => Some(c),
            };
            let mut over = false;
            while let Some(c) = cmd.take() {
                match m.command(&mut self.app, c) {
                    Act::None => {}
                    Act::End(_) => over = true,
                    Act::Alert(t) => {
                        self.show_inactive(&mut m, &win);
                        self.alert(&t);
                    }
                    Act::PickColor(start) => {
                        self.show_inactive(&mut m, &win);
                        let picker = self.run_modal(Modal::colors(&self.app, "Select Color", start, false));
                        if picker.result == OK {
                            m.dlg.picked = picker.color();
                            cmd = Some(COLOR_PICKED);
                        }
                    }
                    Act::Confirm(t, then) => {
                        self.show_inactive(&mut m, &win);
                        if self.ask(&t, Buttons::YesNo) == YES {
                            cmd = Some(then);
                        }
                    }
                }
                m.dlg.active = self.focus;
            }
            if over {
                break;
            }
        }
        win.close();
        self.modals -= 1;
        self.set_active(self.focus);
        self.paint();
        m
    }

    /// Greys a dialog's caption while another one is on top of it.
    fn show_inactive(&mut self, m: &mut Modal, win: &Win) {
        m.dlg.active = false;
        win.show(&m.dlg.render(&self.app.font));
    }

    fn dialog_key(&mut self, m: &mut Modal, p: Press, k: Option<Key>, e: &Ev) -> Hit {
        let ch = p.ch.to_ascii_lowercase();
        if p.ctrl {
            match ch {
                'c' | 'x' => {
                    if let Some(s) = m.dlg.selected_text() {
                        super::pictures::set_clip_text(&s);
                        if ch == 'x' {
                            return m.dlg.insert("");
                        }
                    }
                }
                'v' => {
                    if let Some(s) = super::pictures::clip_text() {
                        return m.dlg.insert(s.trim());
                    }
                }
                'w' | '.' if e.cmd => return Hit::Cmd(CANCEL),
                _ => {}
            }
            return Hit::None;
        }
        if p.alt && p.code == code::F4 {
            return Hit::Cmd(CANCEL);
        }
        match k {
            // Option changes the typed character, so mnemonics use the bare key.
            Some(Key::Char(c)) if p.alt && c != '\t' => m.dlg.key(Key::Char(ch), p.shift, true),
            Some(k) => m.dlg.key(k, p.shift, p.alt),
            None => Hit::None,
        }
    }

    // -------------------------------------------------------- drop-down lists

    /// Opens a list below a combo box of the Fonts window.
    pub fn drop_list(&mut self, which: usize, combo: Rect) {
        let (items, at) = self.app.combo_items(which);
        let mut l = DropList::new(items, at, combo.w);
        let area = work_area(self.mtm, (combo.x, combo.y));
        let below = combo.bottom() + l.h() <= area.bottom();
        let win = Win::popup(self.mtm, Rect::new(combo.x, if below { combo.bottom() } else { combo.y - l.h() }, l.w, l.h()));
        win.ns.setLevel(NSPopUpMenuWindowLevel);
        win.show(&l.render(&self.app.font));
        win.ns.orderFrontRegardless();
        let (mut in_bar, mut in_list) = (false, false);
        let choice = loop {
            let e = self.pump();
            let r = win.rect();
            let (x, y) = (e.x - r.x, e.y - r.y);
            match &e.what {
                What::Move if in_bar => l.scroll_to(y),
                What::Move => {
                    self.set_cursor(Cursor::Arrow);
                    match l.hit(x, y) {
                        Some(i) => {
                            in_list = true;
                            l.hot = i;
                        }
                        None => continue,
                    }
                }
                What::Down(..) if !r.contains(e.x, e.y) => {
                    // A click on the combo box itself only closes the list.
                    if !combo.contains(e.x, e.y) {
                        self.queue.push_front(e);
                    }
                    break None;
                }
                What::Down(..) if l.in_bar(x, y) => {
                    in_bar = true;
                    l.scroll_to(y);
                }
                What::Down(..) => in_list = true,
                What::Up(_) => {
                    if !std::mem::take(&mut in_bar)
                        && in_list
                        && let Some(i) = l.hit(x, y)
                    {
                        break Some(i);
                    }
                }
                What::Wheel(_, dy) => l.scroll(if *dy > 0.0 {
                    -1
                } else if *dy < 0.0 {
                    1
                } else {
                    0
                }),
                What::Key(p, k) => match k {
                    Some(Key::Up) => l.step(-1),
                    Some(Key::Down) => l.step(1),
                    Some(Key::PageUp) => l.step(-9),
                    Some(Key::PageDown) => l.step(9),
                    Some(Key::Enter) => break Some(l.hot),
                    Some(Key::Escape) => break None,
                    _ => {
                        let ch = p.ch.to_ascii_lowercase();
                        let starts = |s: &String| s.to_lowercase().starts_with(ch);
                        let n = l.items.len();
                        if let Some(i) = (1..=n).map(|d| (l.hot + d) % n).find(|&i| ch != '\0' && starts(&l.items[i])) {
                            l.step(i as i32 - l.hot as i32);
                        }
                    }
                },
                What::Focus(_) | What::Note(_) => {
                    self.queue.push_front(e);
                    break None;
                }
                _ => continue,
            }
            win.show(&l.render(&self.app.font));
        };
        win.close();
        if let Some(i) = choice {
            self.app.combo_choose(which, &l.items[i]);
        }
        self.dirty = true;
    }

    // -------------------------------------------------------- moving windows

    /// Calls `f` with the pointer's travel until the button is released.
    fn drag(&mut self, from: &Ev, mut f: impl FnMut(&mut Host, i32, i32, &Ev)) -> Ev {
        loop {
            let e = self.pump();
            match e.what {
                What::Move => {
                    f(self, e.x - from.x, e.y - from.y, &e);
                    self.dirty = true;
                }
                What::Up(_) => return e,
                What::Focus(on) => {
                    self.set_active(on);
                    if !on {
                        return e;
                    }
                }
                What::Note(_) => {
                    self.queue.push_back(e.clone());
                    return e;
                }
                _ => {}
            }
        }
    }

    fn drag_window(&mut self, w: &Win, from: &Ev) {
        let r = w.rect();
        self.drag(from, |h, dx, dy, _| w.place(h.keep_reachable(r.offset(dx, dy))));
    }

    /// Captions must not slide under the macOS menu bar.
    fn keep_reachable(&self, r: Rect) -> Rect {
        let area = work_area(self.mtm, (r.x + r.w / 2, r.y + 9));
        Rect { y: r.y.max(area.y).min(area.bottom() - 18), x: r.x.max(area.x - r.w + 60).min(area.right() - 60), ..r }
    }

    /// Floating panels stay where they are while the main window moves.
    fn without_panels(&mut self, f: impl FnOnce(&mut Host)) {
        for p in &self.panels {
            self.main.ns.removeChildWindow(&p.1.ns);
        }
        f(self);
        for p in &self.panels {
            p.1.attach_to(&self.main);
        }
    }

    pub fn drag_main(&mut self, from: &Ev) {
        let r = self.main.rect();
        self.without_panels(|h| {
            h.drag(from, |h, dx, dy, _| h.main.place(h.keep_reachable(r.offset(dx, dy))));
        });
    }

    fn sized(&self, r: Rect, ex: i32, ey: i32, dx: i32, dy: i32) -> Rect {
        let (mut x0, mut y0, mut x1, mut y1) = (r.x, r.y, r.right(), r.bottom());
        match ex {
            -1 => x0 = (x0 + dx).min(x1 - MIN_SIZE.0),
            1 => x1 = (x1 + dx).max(x0 + MIN_SIZE.0),
            _ => {}
        }
        match ey {
            -1 => y0 = (y0 + dy).min(y1 - MIN_SIZE.1).max(work_area(self.mtm, (r.x + r.w / 2, r.y + 9)).y),
            1 => y1 = (y1 + dy).max(y0 + MIN_SIZE.1),
            _ => {}
        }
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn size_main(&mut self, from: &Ev, ex: i32, ey: i32) {
        let r = self.main.rect();
        self.without_panels(|h| {
            h.drag(from, |h, dx, dy, _| {
                let to = h.sized(r, ex, ey, dx, dy);
                h.place_main(to);
            });
        });
    }

    /// Move and Size from the system menu: arrow keys or the mouse, then Enter or a click.
    pub fn keyboard_move(&mut self, size: bool) {
        if self.app.maximized {
            return;
        }
        let r = self.main.rect();
        let from = Ev::plain(self.mtm, What::Move);
        let (mut kx, mut ky) = (0, 0);
        self.set_cursor(Cursor::Move);
        self.without_panels(|h| {
            loop {
                let e = h.pump();
                match e.what {
                    What::Key(_, Some(Key::Left)) => kx -= 8,
                    What::Key(_, Some(Key::Right)) => kx += 8,
                    What::Key(_, Some(Key::Up)) => ky -= 8,
                    What::Key(_, Some(Key::Down)) => ky += 8,
                    What::Key(_, Some(Key::Escape)) => {
                        h.place_main(r);
                        break;
                    }
                    What::Key(_, Some(Key::Enter)) | What::Up(_) => break,
                    What::Focus(_) | What::Note(_) => {
                        h.queue.push_back(e);
                        break;
                    }
                    What::Move => {}
                    _ => continue,
                }
                let (dx, dy) = (e.x - from.x + kx, e.y - from.y + ky);
                let to = if size { h.sized(r, 1, 1, dx, dy) } else { h.keep_reachable(r.offset(dx, dy)) };
                h.place_main(to);
            }
        });
    }

    /// Drags a floating panel by its caption, or tears a docked one off.
    pub fn drag_panel(&mut self, p: Panel, from: &Ev) {
        let docked = !self.app.panel_visible(p);
        let start = if docked {
            // Hold the new window by the middle of its caption.
            let (w, _) = App::panel_size(p);
            (from.x - w / 2, from.y - 9)
        } else {
            self.panels.iter().find(|q| q.0 == p).map_or((from.x, from.y), |q| (q.1.rect().x, q.1.rect().y))
        };
        let mut moved = false;
        let end = self.drag(from, |h, dx, dy, _| {
            if !moved && dx.abs().max(dy.abs()) < 5 {
                return;
            }
            if !std::mem::replace(&mut moved, true) && docked {
                h.app.toggle_dock(p);
            }
            let at = (start.0 + dx, start.1 + dy);
            h.panel_at.insert(p as u8, at);
            if let Some(q) = h.panels.iter().find(|q| q.0 == p) {
                let r = q.1.rect();
                q.1.place(Rect::new(at.0, at.1, r.w, r.h));
            }
        });
        if !moved || !matches!(p, Panel::Tools | Panel::Colors) {
            return;
        }
        // Dropping a bar near an edge of the window docks it there.
        let (m, (x, y)) = (self.main.rect(), self.local(&end));
        let c = self.app.client();
        let near = 40;
        let (left, right) = (x < c.x + near, x > c.right() - near);
        let (top, bottom) = (y < c.y + near, y > c.bottom() - near - 26);
        if !m.contains(end.x, end.y) {
            return;
        }
        match p {
            Panel::Tools if left || right => {
                self.app.tools_right = right;
                self.app.toggle_dock(p);
            }
            Panel::Colors if top || bottom => {
                self.app.colors_top = top;
                self.app.toggle_dock(p);
            }
            _ => {}
        }
    }

    // ----------------------------------------------------------- view bitmap

    /// Shows the picture alone on the screen until a key or button is pressed.
    pub fn view_bitmap(&mut self) {
        let m = self.main.rect();
        let r = screen_area(self.mtm, (m.x + m.w / 2, m.y + m.h / 2));
        let mut s = Surface::new(r.w, r.h, DESKTOP);
        s.sunken(s.bounds());
        let b = self.app.composite();
        let (ox, oy) = (((r.w - b.w) / 2).max(0), ((r.h - b.h) / 2).max(0));
        for y in 0..b.h.min(r.h) {
            for x in 0..b.w.min(r.w) {
                s.put(ox + x, oy + y, b.get(x, y));
            }
        }
        let win = Win::popup(self.mtm, r);
        win.ns.setLevel(NSScreenSaverWindowLevel);
        win.show(&s);
        win.ns.orderFrontRegardless();
        loop {
            let e = self.pump();
            match e.what {
                What::Key(..) | What::Up(_) => break,
                What::Focus(_) | What::Note(_) => {
                    self.queue.push_back(e);
                    break;
                }
                _ => {}
            }
        }
        win.close();
        self.set_active(self.focus);
    }
}
