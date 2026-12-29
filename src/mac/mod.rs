//! The macOS side: windows, input, files and everything else the core asks for.
//!
//! The app runs its own event loop and pulls events from AppKit, so all state
//! lives in one `Host` that menus, dialogs and drags borrow in turn.

#[cfg(debug_assertions)]
mod drive;
mod event;
mod files;
mod fonts;
mod input;
mod pictures;
mod track;
mod window;

use event::{Ev, What};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use oxidepaint::accel::{self, Press, code};
use oxidepaint::app::*;
use oxidepaint::bmp::Depth;
use oxidepaint::dialogs::Modal;
use oxidepaint::image::Bitmap;
use oxidepaint::menu::{self, id};
use oxidepaint::preview::{self, Preview};
use oxidepaint::res::{Cursor, support_dir};
use oxidepaint::settings::{self, Placement};
use oxidepaint::surface::*;
use oxidepaint::text::FontSpec;
use pictures::Format;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use window::{Delegate, NOTES, Note, UNSAVED, Win, work_area};

const PANELS: [Panel; 4] = [Panel::Tools, Panel::Colors, Panel::Fonts, Panel::Thumb];
const MIN_SIZE: (i32, i32) = (200, 150);

/// What the mouse is captured by, or would act on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Main,
    Panel(Panel),
}

pub struct Host {
    mtm: MainThreadMarker,
    ns: Retained<NSApplication>,
    app: App,
    main: Win,
    panels: Vec<(Panel, Win)>,
    /// Where each floating panel was last, relative to nothing: global coordinates.
    panel_at: HashMap<u8, (i32, i32)>,
    /// Size and place to return to from maximized.
    restore: Rect,
    queue: VecDeque<Ev>,
    next_tick: Instant,
    ticks: u32,
    dirty: bool,
    focus: bool,
    alt_armed: bool,
    capture: Option<Target>,
    cursors: HashMap<Cursor, Retained<NSCursor>>,
    /// Format the current file was read or written in.
    format: Format,
    clip: isize,
    clip_text: bool,
    wheel: (f64, f64),
    preview: Option<Preview>,
    /// Dialogs on screen; the main window looks inactive meanwhile.
    modals: u32,
    /// Waiting for input in the main window, not in a menu or dialog.
    idle: bool,
    /// The keyboard belongs to a text box.
    typing: bool,
    saved_settings: String,
    #[cfg(debug_assertions)]
    script: Option<drive::Script>,
}

fn settings_path() -> PathBuf {
    support_dir().join("settings.txt")
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("main thread");
    let ns = NSApplication::sharedApplication(mtm);
    ns.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let delegate = Delegate::new(mtm);
    ns.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app_menu(mtm, &ns);
    // Outside a bundle there is no Info.plist to supply the icon.
    if !std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains(".app/")) {
        let png = NSData::with_bytes(include_bytes!("../../assets/icon.png"));
        if let Some(img) = NSImage::initWithData(NSImage::alloc(), &png) {
            unsafe { ns.setApplicationIconImage(Some(&img)) };
        }
    }
    NSEvent::setMouseCoalescingEnabled(false);
    ns.finishLaunching();

    let mut app = App::new(oxidepaint::art::builtin());
    app.font_names = fonts::names(mtm);
    app.font_loader = Box::new(move |f| fonts::load(mtm, f));
    let text = std::fs::read_to_string(settings_path()).unwrap_or_default();
    let placed = settings::load(&text, &mut app);
    if !app.font_names.contains(&app.font_spec.name) {
        app.font_spec.name = FontSpec::default().name;
    }
    app.doc = Bitmap::new(app.new_size.0, app.new_size.1, 0xFFFFFF);

    let screen = work_area(mtm, (0, 0));
    let default = Rect::new(screen.x + 60, screen.y + 40, 640.min(screen.w), 480.min(screen.h));
    let mut rect = placed.map_or(default, |p| p.rect);
    // A window left on a screen that is gone comes back onto this one.
    let area = work_area(mtm, (rect.x + rect.w / 2, rect.y + 9));
    if !area.contains(rect.x + rect.w / 2, rect.y + 9) {
        (rect.x, rect.y) = (area.x + 60, area.y + 40);
    }
    let mut h = Host {
        mtm,
        main: Win::main(mtm, rect),
        app,
        panels: vec![],
        panel_at: HashMap::new(),
        restore: rect,
        queue: VecDeque::new(),
        next_tick: Instant::now(),
        ticks: 0,
        dirty: true,
        focus: false,
        alt_armed: false,
        capture: None,
        cursors: HashMap::new(),
        format: Format::Bmp(Depth::Color24),
        clip: -1,
        clip_text: false,
        wheel: (0.0, 0.0),
        preview: None,
        modals: 0,
        idle: false,
        typing: false,
        saved_settings: text,
        #[cfg(debug_assertions)]
        script: drive::Script::load(),
        ns: ns.clone(),
    };
    h.resize_app(rect);
    if placed.is_some_and(|p| p.maximized) {
        h.toggle_zoom();
    }
    h.paint();
    let scripted = cfg!(debug_assertions) && std::env::var_os("OXIDEPAINT_DRIVE").is_some();
    if scripted {
        // Test runs stay out of the way.
        h.main.ns.orderBack(None);
    } else {
        h.main.ns.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        ns.activateIgnoringOtherApps(true);
    }
    if let Some(p) = std::env::args_os().nth(1).map(PathBuf::from).filter(|p| p.is_file()) {
        h.open_path(&p);
    }
    loop {
        h.idle = true;
        let ev = h.pump();
        h.idle = false;
        h.handle(ev);
    }
}

/// The app's real menus are in its window; macOS still expects Hide and Quit.
fn app_menu(mtm: MainThreadMarker, ns: &NSApplication) {
    let bar = NSMenu::new(mtm);
    let top = NSMenuItem::new(mtm);
    let menu = NSMenu::new(mtm);
    for (title, action, key) in [("Hide OxidePaint", sel!(hide:), "h"), ("Quit OxidePaint", sel!(terminate:), "q")] {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            )
        };
        menu.addItem(&item);
    }
    top.setSubmenu(Some(&menu));
    bar.addItem(&top);
    ns.setMainMenu(Some(&bar));
}

impl Host {
    // ---------------------------------------------------------------- events

    /// Next event from AppKit: whatever is waiting, or up to the next tick.
    fn next(&self, wait: bool) -> Option<Retained<NSEvent>> {
        let until = if wait {
            NSDate::dateWithTimeIntervalSinceNow(self.next_tick.saturating_duration_since(Instant::now()).as_secs_f64())
        } else {
            NSDate::distantPast()
        };
        let mode = unsafe { NSDefaultRunLoopMode };
        self.ns.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), mode, true)
    }

    /// Waits for something to happen, repainting first if nothing is pending.
    fn pump(&mut self) -> Ev {
        loop {
            if let Some(e) = self.queue.pop_front() {
                return e;
            }
            let note = NOTES.with_borrow_mut(|v| if v.is_empty() { None } else { Some(v.remove(0)) });
            if let Some(n) = note {
                return Ev::plain(self.mtm, What::Note(n));
            }
            if self.idle {
                let typed = input::waiting();
                if !typed.is_empty() {
                    return Ev::plain(self.mtm, What::Input(typed));
                }
            }
            let active = self.ns.isActive();
            #[cfg(debug_assertions)]
            let active = active || self.script.is_some();
            if active != self.focus {
                self.focus = active;
                return Ev::plain(self.mtm, What::Focus(active));
            }
            let now = Instant::now();
            if now >= self.next_tick {
                #[cfg(debug_assertions)]
                self.drive_tick();
                self.next_tick = now + Duration::from_millis(if active { 55 } else { 500 });
                return Ev::plain(self.mtm, What::Tick);
            }
            let got = autoreleasepool(|_| {
                let e = match self.next(false) {
                    Some(e) => e,
                    None => {
                        self.paint();
                        #[cfg(debug_assertions)]
                        self.drive();
                        self.next(true)?
                    }
                };
                if e.r#type() == NSEventType::KeyDown {
                    if let Some(ev) = self.type_key(&e) {
                        return Some(ev);
                    }
                }
                let ev = event::translate(self.mtm, &e, &mut self.alt_armed);
                // AppKit still activates the app and focuses the window on a click.
                let click = matches!(ev, Some(Ev { what: What::Down(Btn::Left, _), .. }));
                if ev.is_none() && e.r#type() != NSEventType::KeyDown || click {
                    self.ns.sendEvent(&e);
                }
                ev
            });
            if let Some(e) = got {
                return e;
            }
        }
    }

    /// Repaints the main window and floating panels if anything changed.
    fn paint(&mut self) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        self.sync_input();
        UNSAVED.set(self.app.modified || self.app.text.as_ref().is_some_and(|t| !t.text.is_empty()));
        let s = match &self.preview {
            Some(p) => p.render(&self.app),
            None => self.app.render(),
        };
        self.main.show(&s);
        self.main.title(&self.app.title());
        for p in PANELS {
            let at = self.panels.iter().position(|q| q.0 == p);
            match (self.app.panel_visible(p) && self.preview.is_none(), at) {
                (true, None) => {
                    let (w, h) = App::panel_size(p);
                    let at = self.panel_origin(p);
                    let win = Win::popup(self.mtm, Rect::new(at.0, at.1, w, h));
                    win.show(&self.app.render_panel(p));
                    win.title(App::panel_title(p));
                    win.attach_to(&self.main);
                    self.panels.push((p, win));
                }
                (true, Some(i)) => self.panels[i].1.show(&self.app.render_panel(p)),
                (false, Some(i)) => self.panels.remove(i).1.close(),
                (false, None) => {}
            }
        }
    }

    /// Remembered or usual place of a floating panel.
    fn panel_origin(&self, p: Panel) -> (i32, i32) {
        let (m, v) = (self.main.rect(), self.app.view());
        *self.panel_at.get(&(p as u8)).unwrap_or(&match p {
            Panel::Fonts => (m.x + 12, m.y + 11),
            Panel::Thumb => (m.x + v.x + 11, m.y + v.y + 10),
            Panel::Tools => (m.x + 20, m.y + 60),
            Panel::Colors => (m.x + 90, m.y + m.h - 120),
        })
    }

    /// Main-window coordinates of an event.
    fn local(&self, e: &Ev) -> (i32, i32) {
        let r = self.main.rect();
        (e.x - r.x, e.y - r.y)
    }

    fn target(&self, e: &Ev) -> Option<Target> {
        let over = |p: &&(Panel, Win)| p.1.rect().contains(e.x, e.y);
        if let Some(p) = self.panels.iter().rev().find(over) {
            return Some(Target::Panel(p.0));
        }
        self.main.rect().contains(e.x, e.y).then_some(Target::Main)
    }

    /// The event happened in one of this app's windows.
    fn ours(&self, e: &Ev) -> bool {
        e.win == self.main.id() || self.panels.iter().any(|p| p.1.id() == e.win)
    }

    fn handle(&mut self, e: Ev) {
        match e.what.clone() {
            What::Tick => self.tick(&e),
            What::Focus(on) => {
                self.set_active(on);
                self.look_at_clipboard();
            }
            What::Note(n) => self.note(n),
            What::Down(..) | What::Up(_) | What::Move => self.mouse(e),
            What::Wheel(dx, dy) => {
                self.wheel = (self.wheel.0 + dx, self.wheel.1 + dy);
                let (x, y) = (self.wheel.0.trunc(), self.wheel.1.trunc());
                self.wheel = (self.wheel.0 - x, self.wheel.1 - y);
                match &mut self.preview {
                    Some(p) => p.wheel(x as i32, y as i32),
                    None => self.app.wheel(x as i32, y as i32),
                }
                self.dirty = true;
            }
            What::Key(p, k) => self.key(p, k, &e),
            What::AltTap => self.menu_bar(None, false),
            What::Input(list) => self.input(list),
        }
    }

    fn note(&mut self, n: Note) {
        match n {
            Note::Quit => self.exit(),
            Note::Reopen => {
                self.main.ns.deminiaturize(None);
                self.main.ns.makeKeyAndOrderFront(None);
            }
            Note::Open(v) => {
                if let Some(p) = v.first() {
                    if self.confirm_discard() {
                        self.open_path(p);
                    }
                }
            }
        }
    }

    fn set_active(&mut self, on: bool) {
        self.app.active = on && self.modals == 0;
        self.dirty = true;
    }

    fn look_at_clipboard(&mut self) {
        let n = pictures::clip_count();
        if n != self.clip {
            self.clip = n;
            self.app.can_paste = pictures::clip_has_picture();
            self.clip_text = pictures::clip_has_text();
        }
    }

    fn tick(&mut self, e: &Ev) {
        self.ticks += 1;
        if self.app.tick() {
            self.dirty = true;
        }
        if self.focus && self.modals == 0 {
            self.update_cursor(e);
        }
        if self.ticks % 20 == 0 {
            self.look_at_clipboard();
            self.save_settings();
        }
    }

    fn save_settings(&mut self) {
        let at =
            Placement { rect: if self.app.maximized { self.restore } else { self.main.rect() }, maximized: self.app.maximized };
        let text = settings::save(&self.app, at);
        if text != self.saved_settings {
            // Losing preferences is not worth interrupting anyone for.
            let _ = std::fs::create_dir_all(support_dir());
            let _ = std::fs::write(settings_path(), &text);
            self.saved_settings = text;
        }
    }

    // ----------------------------------------------------------------- mouse

    fn mouse(&mut self, e: Ev) {
        if self.preview.is_some() {
            return self.preview_mouse(e);
        }
        let target = match e.what {
            What::Down(..) if self.capture.is_none() => {
                if !self.ours(&e) {
                    return;
                }
                let t = self.target(&e);
                self.capture = t;
                t
            }
            _ => self.capture.or_else(|| self.target(&e)),
        };
        let (x, y) = self.local(&e);
        let mut req = None;
        match target {
            Some(Target::Panel(p)) => {
                let Some(r) = self.panels.iter().find(|q| q.0 == p).map(|q| q.1.rect()) else {
                    self.capture = None;
                    return;
                };
                let (px, py) = (e.x - r.x, e.y - r.y);
                let o = App::panel_origin(p);
                match e.what {
                    What::Down(btn, clicks) => {
                        if App::panel_close(p).contains(px, py) {
                            self.app.close_panel(p);
                            self.capture = None;
                        } else if py < o.1 {
                            self.capture = None;
                            if clicks >= 2 {
                                self.app.toggle_dock(p);
                            } else {
                                self.drag_panel(p, &e);
                            }
                        } else {
                            req = self.app.panel_down(p, px - o.0, py - o.1, btn, e.mods, clicks);
                        }
                    }
                    What::Up(_) => self.app.panel_up(p, px - o.0, py - o.1),
                    _ => self.app.panel_move(p, px - o.0, py - o.1),
                }
            }
            Some(Target::Main) | None => match e.what {
                What::Down(btn, clicks) => req = self.app.mouse_down(x, y, btn, e.mods, clicks),
                What::Up(_) => req = self.app.mouse_up(x, y, e.mods),
                _ => self.app.mouse_move(x, y, e.mods),
            },
        }
        if let What::Up(_) = e.what {
            self.capture = None;
        }
        self.dirty = true;
        if let Some(r) = req {
            self.request(r, &e, target);
        }
        self.update_cursor(&e);
    }

    fn preview_mouse(&mut self, e: Ev) {
        let (x, y) = self.local(&e);
        let hit = self.preview.as_ref().and_then(|p| p.hit(&self.app, x, y));
        let cap = self.app.caption();
        match e.what {
            What::Down(Btn::Left, _) if self.main.id() == e.win => {
                if Rect::new(cap.right() - 18, cap.y + 2, 16, 14).contains(x, y) {
                    return self.exit();
                }
                if cap.contains(x, y) && !self.app.maximized {
                    return self.drag_main(&e);
                }
                if let Some(p) = &mut self.preview {
                    (p.pressed, p.inside) = (hit, hit.is_some());
                }
            }
            What::Move => {
                if let Some(p) = &mut self.preview {
                    p.inside = p.pressed.is_some() && p.pressed == hit;
                }
            }
            What::Up(_) => {
                let was = self.preview.as_mut().and_then(|p| p.pressed.take());
                if let Some(i) = was.filter(|_| was == hit) {
                    self.preview_press(i);
                }
            }
            _ => {}
        }
        self.dirty = true;
        self.set_cursor(Cursor::Arrow);
    }

    fn preview_press(&mut self, i: usize) {
        match i {
            preview::PRINT => {
                self.preview = None;
                self.command(id::PRINT);
            }
            preview::CLOSE => self.preview = None,
            _ => {
                if let Some(p) = &mut self.preview {
                    p.press(i, &self.app);
                }
            }
        }
        self.dirty = true;
    }

    fn update_cursor(&mut self, e: &Ev) {
        let c = match self.capture.or_else(|| self.target(e)) {
            Some(Target::Main) if self.preview.is_none() => self.app.cursor(),
            Some(_) => Cursor::Arrow,
            None => return,
        };
        self.set_cursor(c);
    }

    fn set_cursor(&mut self, c: Cursor) {
        if !self.cursors.contains_key(&c) {
            let made = cursor_image(&self.app.assets, c);
            self.cursors.insert(c, made);
        }
        self.cursors[&c].set();
    }

    fn request(&mut self, r: Req, e: &Ev, from: Option<Target>) {
        let main = self.main.rect();
        self.capture = None;
        match r {
            Req::Cmd(c) => self.command(c),
            Req::MenuBar(i) => self.menu_bar(Some(i), true),
            Req::SystemMenu => {
                let c = self.app.caption();
                let icon = e.x - main.x < c.x + 18;
                self.system_menu(if icon { (main.x + c.x, main.y + c.bottom()) } else { e.at() }, true);
            }
            Req::ContextMenu(text) => {
                let mut items = if text { menu::text_menu() } else { menu::selection_menu() };
                self.app.apply_state(&mut items);
                if let Some(c) = self.track_menu(items, e.at(), true) {
                    self.command(c);
                }
            }
            Req::MoveWindow if self.app.maximized => {}
            Req::MoveWindow => self.drag_main(e),
            Req::SizeWindow(ex, ey) => self.size_main(e, ex, ey),
            Req::Minimize => self.main.ns.miniaturize(None),
            Req::ToggleZoom => self.toggle_zoom(),
            Req::TearOff(p) => self.drag_panel(p, e),
            Req::Combo(which, r) => {
                if let Some(Target::Panel(p)) = from {
                    if let Some(w) = self.panels.iter().find(|q| q.0 == p).map(|q| q.1.rect()) {
                        let o = App::panel_origin(p);
                        self.drop_list(which, r.offset(w.x + o.0, w.y + o.1));
                    }
                }
            }
        }
        self.dirty = true;
    }

    // -------------------------------------------------------------- keyboard

    fn key(&mut self, p: Press, typed: Option<Key>, e: &Ev) {
        self.dirty = true;
        let ch = p.ch.to_ascii_lowercase();
        if e.cmd {
            // The few macOS shortcuts that the original has no equivalent for.
            match ch {
                'q' | 'w' => return self.exit(),
                'h' => return self.ns.hide(None),
                'm' => return self.main.ns.miniaturize(None),
                _ => {}
            }
        }
        if let Some(v) = &self.preview {
            let button = match typed {
                Some(Key::Escape) => Some(preview::CLOSE),
                Some(Key::PageDown) => Some(preview::NEXT),
                Some(Key::PageUp) => Some(preview::PREV),
                _ => Preview::key(ch),
            };
            if let Some(i) = button.filter(|&i| v.enabled(i, &self.app)) {
                self.preview_press(i);
            }
            return;
        }
        let typing = self.app.text.is_some();
        if let Some(c) = accel::command(p, typing) {
            return self.command(c);
        }
        if p.code == code::F10 {
            return self.menu_bar(None, false);
        }
        if p.alt && !typing {
            if ch == ' ' {
                let (r, c) = (self.main.rect(), self.app.caption());
                return self.system_menu((r.x + c.x, r.y + c.bottom()), false);
            }
            if let Some(i) = menu::TITLES.iter().position(|t| oxidepaint::font::mnemonic(t) == Some(ch)) {
                return self.menu_bar(Some(i), false);
            }
            return;
        }
        if p.ctrl && matches!(typed, Some(Key::Char(_))) {
            return;
        }
        if let Some(k) = typed {
            self.app.key(k, e.mods);
        }
    }

    // -------------------------------------------------------------- commands

    fn command(&mut self, c: u32) {
        self.look_at_clipboard();
        self.app.hint = None;
        self.dirty = true;
        if c == id::PASTE && self.app.text.is_some() {
            if let (Some(s), limit) = (pictures::clip_text(), self.app.doc.h) {
                if let Some(t) = &mut self.app.text {
                    t.insert(&s.replace("\r\n", "\n").replace('\r', "\n"), limit);
                }
            }
            return;
        }
        if self.app.run(c) {
            return;
        }
        match c {
            id::NEW => {
                if self.confirm_discard() {
                    let (w, h) = self.app.new_size;
                    self.app.load(Bitmap::new(w, h, 0xFFFFFF), None);
                    self.format = Format::Bmp(Depth::Color24);
                }
            }
            id::OPEN => {
                if self.confirm_discard() {
                    if let Some(p) = self.ask_open("Open") {
                        self.open_path(&p);
                    }
                }
            }
            id::SAVE => {
                self.save(false);
            }
            id::SAVE_AS => {
                self.save(true);
            }
            57616..=57619 => {
                if let Some(p) = self.app.recent.get((c - id::RECENT) as usize).cloned() {
                    if self.confirm_discard() {
                        self.open_path(&p);
                    }
                }
            }
            id::PRINT => self.print(),
            id::PAGE_SETUP => {
                NSPageLayout::pageLayout(self.mtm).runModalWithPrintInfo(&NSPrintInfo::sharedPrintInfo());
            }
            id::PRINT_PREVIEW => {
                self.app.finish();
                self.preview = Some(Preview::new(files::page()));
            }
            id::SEND => self.send(),
            id::WALL_TILED | id::WALL_CENTERED => self.wallpaper(c == id::WALL_TILED),
            id::EXIT | id::SYS_CLOSE => self.exit(),
            id::CUT | id::COPY => self.copy(c == id::CUT),
            id::PASTE => {
                if let Some(b) = pictures::clip_picture() {
                    self.paste(b);
                }
            }
            id::COPY_TO => self.copy_to(),
            id::PASTE_FROM => {
                if let Some(p) = self.ask_open("Paste From") {
                    match pictures::read(&p) {
                        Ok((b, _)) => self.paste(b),
                        Err(m) => self.alert(&format!("{}\n{m}", p.display())),
                    }
                }
            }
            id::VIEW_BITMAP => self.view_bitmap(),
            id::ZOOM_CUSTOM => self.dialog(Modal::zoom(&self.app)),
            id::FLIP_ROTATE => self.dialog(Modal::flip()),
            id::STRETCH_SKEW => self.dialog(Modal::stretch(&self.app)),
            id::ATTRIBUTES => {
                let facts = self.app.path.as_ref().and_then(|p| pictures::file_facts(p));
                self.dialog(Modal::attributes(&self.app, facts));
            }
            id::EDIT_COLORS => self.dialog(Modal::colors(&self.app, "Edit Colors", self.app.fg, true)),
            id::HELP_TOPICS => self.dialog(Modal::help()),
            id::ABOUT => self.dialog(Modal::about(&self.app)),
            id::SYS_RESTORE | id::SYS_MAXIMIZE => self.toggle_zoom(),
            id::SYS_MINIMIZE => self.main.ns.miniaturize(None),
            id::SYS_MOVE => self.keyboard_move(false),
            id::SYS_SIZE => self.keyboard_move(true),
            _ => {}
        }
        self.dirty = true;
    }

    fn copy(&mut self, cut: bool) {
        if let Some(t) = &self.app.text {
            pictures::set_clip_text(&t.selected());
        } else if let Some(b) = self.app.selected_image() {
            pictures::set_clip_picture(&b);
        }
        if cut {
            self.app.clear_selection();
        }
        self.look_at_clipboard();
    }

    fn paste(&mut self, b: Bitmap) {
        use oxidepaint::dialog::{CANCEL, YES};
        use oxidepaint::dialogs::Buttons;
        let mut enlarge = false;
        if b.w > self.app.doc.w || b.h > self.app.doc.h {
            let q = "The image in the clipboard is larger than the bitmap.\nWould you like the bitmap enlarged?";
            match self.ask(q, Buttons::YesNoCancel) {
                YES => enlarge = true,
                CANCEL => return,
                _ => {}
            }
        }
        self.app.paste(b, enlarge);
    }

    fn exit(&mut self) {
        if !self.confirm_discard() {
            return;
        }
        self.save_settings();
        UNSAVED.set(false);
        self.ns.terminate(None);
    }

    // --------------------------------------------------------------- windows

    fn resize_app(&mut self, r: Rect) {
        (self.app.w, self.app.h) = (r.w, r.h);
        self.app.clamp_scroll();
        self.dirty = true;
    }

    fn place_main(&mut self, r: Rect) {
        self.main.place(r);
        self.resize_app(r);
        self.paint();
    }

    fn toggle_zoom(&mut self) {
        let now = self.main.rect();
        self.app.maximized = !self.app.maximized;
        let r = if self.app.maximized {
            self.restore = now;
            work_area(self.mtm, (now.x + now.w / 2, now.y + now.h / 2))
        } else {
            self.restore
        };
        self.place_main(r);
    }
}

/// A cursor from the program's resources, or the system's idea of it.
fn cursor_image(a: &oxidepaint::res::Assets, c: Cursor) -> Retained<NSCursor> {
    if c == Cursor::Hidden {
        return window::cursor(1, 1, &[0], (0, 0));
    }
    if let Some(s) = a.cursors.get(&c) {
        let px: Vec<u32> = s.px.iter().map(|p| p.map_or(0, |v| v | 0xFF000000)).collect();
        return window::cursor(s.w, s.h, &px, s.hot);
    }
    match c {
        Cursor::Arrow => drawn(&ARROW, (0, 0)),
        Cursor::IBeam => drawn(&IBEAM, (3, 8)),
        Cursor::SizeWe => drawn(&SIZE_WE, (10, 4)),
        Cursor::SizeNs => {
            let t = turned(&SIZE_WE);
            drawn(&t.iter().map(|s| s.as_str()).collect::<Vec<_>>(), (4, 10))
        }
        Cursor::SizeNwse | Cursor::SizeNesw => {
            let back = |r: &str| r.chars().rev().collect::<String>();
            let mut rows: Vec<String> = SIZE_NWSE.iter().map(|r| r.to_string()).collect();
            rows.extend(SIZE_NWSE[..7].iter().rev().map(|r| back(r)));
            if c == Cursor::SizeNesw {
                rows = rows.iter().map(|r| back(r)).collect();
            }
            drawn(&rows.iter().map(|s| s.as_str()).collect::<Vec<_>>(), (7, 7))
        }
        _ => NSCursor::crosshairCursor(),
    }
}

fn turned(rows: &[&str]) -> Vec<String> {
    (0..rows[0].len()).map(|x| rows.iter().map(|r| r.as_bytes()[x] as char).collect()).collect()
}

/// `#` is black, `o` white, anything else see-through.
fn drawn(rows: &[&str], hot: (i32, i32)) -> Retained<NSCursor> {
    let w = rows.iter().map(|r| r.len()).max().unwrap_or(1);
    let mut px = vec![0; w * rows.len()];
    for (y, r) in rows.iter().enumerate() {
        for (x, c) in r.bytes().enumerate() {
            px[y * w + x] = match c {
                b'#' => 0xFF000000,
                b'o' => 0xFFFFFFFF,
                _ => 0,
            };
        }
    }
    window::cursor(w as i32, rows.len() as i32, &px, hot)
}

const ARROW: [&str; 19] = [
    "#",
    "##",
    "#o#",
    "#oo#",
    "#ooo#",
    "#oooo#",
    "#ooooo#",
    "#oooooo#",
    "#ooooooo#",
    "#oooooooo#",
    "#ooooo#####",
    "#oo#oo#",
    "#o# #oo#",
    "##  #oo#",
    "#    #oo#",
    "     #oo#",
    "      #oo#",
    "      #oo#",
    "       ##",
];
const IBEAM: [&str; 16] = [
    "### ###", "   #", "   #", "   #", "   #", "   #", "   #", "   #", "   #", "   #", "   #", "   #", "   #", "   #", "   #",
    "### ###",
];
const SIZE_WE: [&str; 9] = [
    "    #           #    ",
    "   ##           ##   ",
    "  #o#           #o#  ",
    " #oo#############oo# ",
    "#ooooooooooooooooooo#",
    " #oo#############oo# ",
    "  #o#           #o#  ",
    "   ##           ##   ",
    "    #           #    ",
];
/// Upper half of the diagonal arrow; the lower half is the same turned around.
const SIZE_NWSE: [&str; 8] = [
    "########       ",
    "#ooooo#        ",
    "#oooo#         ",
    "#ooo#          ",
    "#oooo#         ",
    "#oo#oo#        ",
    "#o# #oo#       ",
    "##   #ooo#   ##",
];
