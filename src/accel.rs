//! Keyboard shortcuts, as in the original's accelerator table.

use crate::menu::id;

/// macOS virtual key codes for keys that have no character.
pub mod code {
    pub const RETURN: u16 = 36;
    pub const TAB: u16 = 48;
    pub const BACKSPACE: u16 = 51;
    pub const ESCAPE: u16 = 53;
    pub const PAD_PLUS: u16 = 69;
    pub const PAD_ENTER: u16 = 76;
    pub const PAD_MINUS: u16 = 78;
    pub const F5: u16 = 96;
    pub const F10: u16 = 109;
    pub const F12: u16 = 111;
    pub const HELP: u16 = 114;
    pub const HOME: u16 = 115;
    pub const PAGE_UP: u16 = 116;
    pub const DELETE: u16 = 117;
    pub const F4: u16 = 118;
    pub const END: u16 = 119;
    pub const PAGE_DOWN: u16 = 121;
    pub const F1: u16 = 122;
    pub const LEFT: u16 = 123;
    pub const RIGHT: u16 = 124;
    pub const DOWN: u16 = 125;
    pub const UP: u16 = 126;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Press {
    pub code: u16,
    /// Character on the key, ignoring modifiers.
    pub ch: char,
    /// Control or Command.
    pub ctrl: bool,
    pub shift: bool,
    /// Option.
    pub alt: bool,
}

/// Command for a key press. `typing` is set while a text box is open, when
/// plain keys belong to the text.
pub fn command(p: Press, typing: bool) -> Option<u32> {
    match (p.code, p.ctrl, p.alt) {
        (code::F4, false, true) => return Some(id::EXIT),
        (code::F4, false, false) => return Some(id::REPEAT),
        (code::F12, false, false) => return Some(id::SAVE_AS),
        (code::F1 | code::HELP, _, false) => return Some(id::HELP_TOPICS),
        (code::PAGE_UP, true, _) => return Some(id::ZOOM_NORMAL),
        (code::PAGE_DOWN, true, _) => return Some(id::ZOOM_LARGE),
        (code::PAD_PLUS, _, false) if !typing => return Some(id::BIGGER),
        (code::PAD_MINUS, _, false) if !typing => return Some(id::SMALLER),
        (code::DELETE | code::BACKSPACE, false, false) if !typing => return Some(id::CLEAR_SEL),
        _ => {}
    }
    if !p.ctrl || p.alt {
        return None;
    }
    Some(match (p.ch.to_ascii_lowercase(), p.shift) {
        ('n', true) => id::CLEAR_IMAGE,
        ('z', true) => id::REPEAT,
        ('s', true) => id::SAVE_AS,
        ('n', _) => id::NEW,
        ('o', _) => id::OPEN,
        ('s', _) => id::SAVE,
        ('p', _) => id::PRINT,
        ('z', _) => id::UNDO,
        ('x', _) => id::CUT,
        ('c', _) => id::COPY,
        ('v', _) => id::PASTE,
        ('a', _) => id::SELECT_ALL,
        ('t', _) => id::TOOL_BOX,
        ('l', _) => id::COLOR_BOX,
        ('g', _) => id::SHOW_GRID,
        ('f', _) => id::VIEW_BITMAP,
        ('r', _) => id::FLIP_ROTATE,
        ('w', _) => id::STRETCH_SKEW,
        ('i', _) => id::INVERT,
        ('e', _) => id::ATTRIBUTES,
        ('+' | '=', _) if !typing => id::BIGGER,
        ('-', _) if !typing => id::SMALLER,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::{Item, menu_bar};

    fn key(ch: char, shift: bool) -> Press {
        Press { ch, shift, ctrl: true, ..Default::default() }
    }

    #[test]
    fn every_shortcut_shown_in_a_menu_works() {
        fn walk(items: &[Item], seen: &mut usize) {
            for i in items {
                match i {
                    Item::Sub { items, .. } => walk(items, seen),
                    Item::Cmd { label, id, .. } => {
                        let Some((_, keys)) = label.split_once('\t') else { continue };
                        let mut p = Press::default();
                        for part in keys.split('+') {
                            match part {
                                "Ctrl" => p.ctrl = true,
                                "Shft" => p.shift = true,
                                "Alt" => p.alt = true,
                                "PgUp" => p.code = code::PAGE_UP,
                                "PgDn" => p.code = code::PAGE_DOWN,
                                "F4" => p.code = code::F4,
                                "Del" => p.code = code::DELETE,
                                c => p.ch = c.chars().next().unwrap(),
                            }
                        }
                        assert_eq!(command(p, false), Some(*id), "{label}");
                        *seen += 1;
                    }
                    Item::Sep => {}
                }
            }
        }
        let mut seen = 0;
        menu_bar(&[]).iter().for_each(|m| walk(m, &mut seen));
        assert!(seen > 20);
    }

    #[test]
    fn typing_keeps_plain_keys() {
        for code in [code::DELETE, code::BACKSPACE, code::PAD_PLUS] {
            assert_eq!(command(Press { code, ..Default::default() }, true), None);
            assert!(command(Press { code, ..Default::default() }, false).is_some());
        }
        assert_eq!(command(key('v', false), true), Some(id::PASTE));
        assert_eq!(command(Press { ch: 'n', ..Default::default() }, false), None);
        assert_eq!(command(key('n', true), false), Some(id::CLEAR_IMAGE));
    }
}
