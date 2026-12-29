//! AppKit events reduced to what the app needs.

use super::input::Input;
use super::window::{Note, to_global};
use objc2::MainThreadMarker;
use objc2_app_kit::*;
use oxidepaint::accel::{Press, code};
use oxidepaint::app::{Btn, Key, Mods};

#[derive(Clone, Debug)]
pub enum What {
    Down(Btn, i32),
    Up(Btn),
    Move,
    Key(Press, Option<Key>),
    /// Option was pressed and released on its own.
    AltTap,
    Wheel(f64, f64),
    /// 55 ms heartbeat.
    Tick,
    Focus(bool),
    Note(Note),
    /// Text from the system's input methods.
    Input(Vec<Input>),
}

/// An event with the pointer in global, top-left based coordinates.
#[derive(Clone, Debug)]
pub struct Ev {
    pub what: What,
    pub x: i32,
    pub y: i32,
    /// Window number the event was sent to.
    pub win: isize,
    pub mods: Mods,
    pub cmd: bool,
}

impl Ev {
    pub fn plain(mtm: MainThreadMarker, what: What) -> Ev {
        let (x, y) = to_global(mtm, NSEvent::mouseLocation());
        Ev { what, x, y, win: 0, mods: mods(NSEvent::modifierFlags_class()), cmd: false }
    }
    pub fn at(&self) -> (i32, i32) {
        (self.x, self.y)
    }
}

fn mods(f: NSEventModifierFlags) -> Mods {
    let ctrl = f.intersects(NSEventModifierFlags::Control | NSEventModifierFlags::Command);
    Mods { shift: f.contains(NSEventModifierFlags::Shift), ctrl }
}

fn special(c: u16) -> Option<Key> {
    Some(match c {
        code::LEFT => Key::Left,
        code::RIGHT => Key::Right,
        code::UP => Key::Up,
        code::DOWN => Key::Down,
        code::HOME => Key::Home,
        code::END => Key::End,
        code::PAGE_UP => Key::PageUp,
        code::PAGE_DOWN => Key::PageDown,
        code::DELETE => Key::Delete,
        code::BACKSPACE => Key::Backspace,
        code::RETURN | code::PAD_ENTER => Key::Enter,
        code::ESCAPE => Key::Escape,
        code::TAB => Key::Char('\t'),
        _ => return None,
    })
}

/// None for events that AppKit should deal with alone.
pub fn translate(mtm: MainThreadMarker, e: &NSEvent, alt_armed: &mut bool) -> Option<Ev> {
    use NSEventType as T;
    let flags = e.modifierFlags();
    let kind = e.r#type();
    let was_armed = *alt_armed;
    if !matches!(kind, T::MouseMoved | T::FlagsChanged | T::KeyUp) {
        *alt_armed = false;
    }
    let clicks = || e.clickCount() as i32;
    let what = match kind {
        T::LeftMouseDown => What::Down(Btn::Left, clicks()),
        T::RightMouseDown => What::Down(Btn::Right, clicks()),
        T::LeftMouseUp => What::Up(Btn::Left),
        T::RightMouseUp => What::Up(Btn::Right),
        T::MouseMoved | T::LeftMouseDragged | T::RightMouseDragged => What::Move,
        T::ScrollWheel => {
            let k = if e.hasPreciseScrollingDeltas() { 1.0 } else { 16.0 };
            What::Wheel(e.scrollingDeltaX() * k, e.scrollingDeltaY() * k)
        }
        T::KeyDown => {
            let code = e.keyCode();
            let text = |s: Option<objc2::rc::Retained<objc2_foundation::NSString>>| s.and_then(|s| s.to_string().chars().next());
            // AppKit reports function keys as private-use characters.
            let printable = |c: &char| !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(c);
            let ch = text(e.charactersIgnoringModifiers()).filter(printable).unwrap_or('\0');
            let typed = special(code).or_else(|| text(e.characters()).filter(printable).map(Key::Char));
            let m = mods(flags);
            let alt = flags.contains(NSEventModifierFlags::Option);
            What::Key(Press { code, ch, ctrl: m.ctrl, shift: m.shift, alt }, typed)
        }
        T::FlagsChanged => {
            let only = NSEventModifierFlags::Option;
            let held =
                flags & (only | NSEventModifierFlags::Shift | NSEventModifierFlags::Control | NSEventModifierFlags::Command);
            *alt_armed = held == only;
            if !(was_armed && held.is_empty()) {
                return None;
            }
            What::AltTap
        }
        _ => return None,
    };
    let p = e.locationInWindow();
    let p = match e.window(mtm) {
        Some(w) => w.convertPointToScreen(p),
        None => p,
    };
    let (x, y) = to_global(mtm, p);
    Some(Ev { what, x, y, win: e.windowNumber(), mods: mods(flags), cmd: flags.contains(NSEventModifierFlags::Command) })
}
