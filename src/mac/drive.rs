//! Debug builds only: scripted input for testing the real event loop without
//! touching the user's mouse. `OXIDEPAINT_DRIVE=script` runs one command per
//! idle moment:
//!
//! ```text
//! down|up|move|rdown|rup|double X Y   coordinates in the main window
//! key CODE CHARS [shift,ctrl,alt,cmd]
//! insert TEXT                         as if typed
//! compose TEXT                        as if typed with an input method
//! press CODE [mods]                   like key, but the keyboard layout decides the text
//! wait TICKS
//! shot FILE                           all windows, composed, as a BMP
//! ```

use super::Host;
use super::input::{Input, pretend};
use super::window::{Win, screen_area};
use objc2_app_kit::*;
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{CGEvent, CGEventFlags};
use objc2_foundation::NSString;
use oxidepaint::bmp::{Depth, encode};
use oxidepaint::image::Bitmap;
use oxidepaint::surface::{DESKTOP, Rect, Surface};
use std::cell::RefCell;
use std::collections::VecDeque;

thread_local! {
    /// Latest contents of every open window, bottom to top.
    static SHOWN: RefCell<Vec<(isize, Rect, Surface)>> = const { RefCell::new(vec![]) };
}

pub fn shown(w: &Win, s: &Surface) {
    SHOWN.with_borrow_mut(|v| match v.iter_mut().find(|q| q.0 == w.id()) {
        Some(q) => (q.1, q.2) = (w.rect(), s.clone()),
        None => v.push((w.id(), w.rect(), s.clone())),
    });
}
pub fn moved(w: &Win) {
    SHOWN.with_borrow_mut(|v| v.iter_mut().filter(|q| q.0 == w.id()).for_each(|q| q.1 = w.rect()));
}
pub fn closed(id: isize) {
    SHOWN.with_borrow_mut(|v| v.retain(|q| q.0 != id));
}

pub struct Script {
    lines: VecDeque<String>,
    wait: u32,
}

impl Script {
    pub fn load() -> Option<Script> {
        let text = std::fs::read_to_string(std::env::var_os("OXIDEPAINT_DRIVE")?).ok()?;
        let lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect();
        Some(Script { lines, wait: 0 })
    }
}

impl Host {
    /// Runs the next command. Called when no input is waiting.
    pub fn drive(&mut self) {
        let Some(s) = &mut self.script else { return };
        if s.wait > 0 {
            return;
        }
        let Some(line) = s.lines.pop_front() else { return };
        let p: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| p.get(i).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
        match p[0] {
            "wait" => s.wait = num(1) as u32,
            "shot" => self.shot(p[1]),
            "insert" => pretend(Input::Insert(line[7..].into(), None)),
            "compose" => pretend(Input::Compose(line[8..].into(), line[8..].encode_utf16().count())),
            "key" => self.post_key(num(1) as u16, p.get(2).copied().unwrap_or(""), p.get(3).copied().unwrap_or("")),
            "press" => {
                let e = CGEvent::new_keyboard_event(None, num(1) as u16, true).expect("key event");
                let alt = p.get(2) == Some(&"alt");
                CGEvent::set_flags(Some(&e), if alt { CGEventFlags::MaskAlternate } else { CGEventFlags::empty() });
                self.ns.postEvent_atStart(&NSEvent::eventWithCGEvent(&e).expect("key event"), false);
            }
            "double" => {
                for n in [1, 2] {
                    self.post_mouse(NSEventType::LeftMouseDown, num(1), num(2), n);
                    self.post_mouse(NSEventType::LeftMouseUp, num(1), num(2), n);
                }
            }
            c => {
                let t = match c {
                    "down" => NSEventType::LeftMouseDown,
                    "up" => NSEventType::LeftMouseUp,
                    "rdown" => NSEventType::RightMouseDown,
                    "rup" => NSEventType::RightMouseUp,
                    "move" => NSEventType::MouseMoved,
                    _ => panic!("unknown command: {line}"),
                };
                self.post_mouse(t, num(1), num(2), 1);
            }
        }
    }

    pub fn drive_tick(&mut self) {
        if let Some(s) = &mut self.script {
            s.wait = s.wait.saturating_sub(1);
        }
    }

    fn post_mouse(&self, t: NSEventType, x: i32, y: i32, clicks: isize) {
        let m = self.main.rect();
        let (gx, gy) = (m.x + x, m.y + y);
        let under = SHOWN.with_borrow(|v| v.iter().rev().find(|q| q.1.contains(gx, gy)).map(|q| (q.0, q.1)));
        let (id, r) = under.unwrap_or((self.main.id(), m));
        let at = CGPoint::new((gx - r.x) as f64 + 0.5, (r.bottom() - gy) as f64 - 0.5);
        let e = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            t,
            at,
            NSEventModifierFlags::empty(),
            0.0,
            id,
            None,
            0,
            clicks,
            1.0,
        );
        self.ns.postEvent_atStart(&e.expect("mouse event"), false);
    }

    fn post_key(&self, code: u16, chars: &str, mods: &str) {
        let mut f = NSEventModifierFlags::empty();
        for (n, b) in [
            ("shift", NSEventModifierFlags::Shift),
            ("ctrl", NSEventModifierFlags::Control),
            ("alt", NSEventModifierFlags::Option),
            ("cmd", NSEventModifierFlags::Command),
        ] {
            if mods.split(',').any(|m| m == n) {
                f |= b;
            }
        }
        let c = NSString::from_str(if chars == "-" { "" } else { chars });
        let e = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown,
            CGPoint::new(0.0, 0.0),
            f,
            0.0,
            self.main.id(),
            None,
            &c,
            &c,
            false,
            code,
        );
        self.ns.postEvent_atStart(&e.expect("key event"), false);
    }

    fn shot(&mut self, file: &str) {
        self.dirty = true;
        self.paint();
        SHOWN.with_borrow(|v| {
            let m = self.main.rect();
            let area = v.iter().fold(m, |a, q| a.union(&q.1)).intersect(&screen_area(self.mtm, (m.x, m.y)));
            let mut s = Surface::new(area.w, area.h, DESKTOP);
            v.iter().for_each(|q| s.blit(&q.2, q.1.x - area.x, q.1.y - area.y));
            let b = Bitmap { w: s.w, h: s.h, px: s.px, mono: false };
            std::fs::write(file, encode(&b, Depth::Color24)).expect("screenshot");
        });
    }
}
