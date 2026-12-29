//! Menu definitions (labels, order and shortcuts as in the original Paint) and popup rendering.

use crate::font::{Font, mnemonic};
use crate::surface::*;

pub mod id {
    pub const NEW: u32 = 57600;
    pub const OPEN: u32 = 57601;
    pub const SAVE: u32 = 57603;
    pub const SAVE_AS: u32 = 57604;
    pub const PAGE_SETUP: u32 = 57605;
    pub const PRINT: u32 = 57607;
    pub const PRINT_PREVIEW: u32 = 57609;
    pub const RECENT: u32 = 57616;
    pub const SEND: u32 = 37662;
    pub const WALL_TILED: u32 = 57677;
    pub const WALL_CENTERED: u32 = 57675;
    pub const EXIT: u32 = 57665;
    pub const UNDO: u32 = 57643;
    pub const REPEAT: u32 = 57644;
    pub const CUT: u32 = 57635;
    pub const COPY: u32 = 57634;
    pub const PASTE: u32 = 57637;
    pub const CLEAR_SEL: u32 = 57632;
    pub const SELECT_ALL: u32 = 57642;
    pub const COPY_TO: u32 = 37663;
    pub const PASTE_FROM: u32 = 37664;
    pub const TOOL_BOX: u32 = 59415;
    pub const COLOR_BOX: u32 = 59416;
    pub const STATUS_BAR: u32 = 59393;
    pub const TEXT_TOOLBAR: u32 = 37678;
    pub const ZOOM_NORMAL: u32 = 37670;
    pub const ZOOM_LARGE: u32 = 37671;
    pub const ZOOM_CUSTOM: u32 = 37672;
    pub const SHOW_GRID: u32 = 37677;
    pub const SHOW_THUMB: u32 = 37676;
    pub const VIEW_BITMAP: u32 = 37673;
    pub const FLIP_ROTATE: u32 = 37680;
    pub const STRETCH_SKEW: u32 = 37681;
    pub const INVERT: u32 = 37682;
    pub const ATTRIBUTES: u32 = 37683;
    pub const CLEAR_IMAGE: u32 = 37684;
    pub const DRAW_OPAQUE: u32 = 6868;
    pub const EDIT_COLORS: u32 = 6869;
    pub const HELP_TOPICS: u32 = 57670;
    pub const ABOUT: u32 = 57664;
    pub const ESCAPE: u32 = 57692;
    pub const BIGGER: u32 = 6811;
    pub const SMALLER: u32 = 6810;
    /// Window menu (caption icon).
    pub const SYS_RESTORE: u32 = 61202;
    pub const SYS_MOVE: u32 = 61185;
    pub const SYS_SIZE: u32 = 61184;
    pub const SYS_MINIMIZE: u32 = 61186;
    pub const SYS_MAXIMIZE: u32 = 61187;
    pub const SYS_CLOSE: u32 = 61190;
}

#[derive(Clone, Debug)]
pub enum Item {
    Sep,
    Cmd { label: String, id: u32, enabled: bool, checked: bool },
    Sub { label: String, items: Vec<Item> },
}

impl Item {
    pub fn label(&self) -> &str {
        match self {
            Item::Sep => "",
            Item::Cmd { label, .. } | Item::Sub { label, .. } => label,
        }
    }
    pub fn mnemonic(&self) -> Option<char> {
        mnemonic(self.label())
    }
}

fn c(label: &str, id: u32) -> Item {
    Item::Cmd { label: label.into(), id, enabled: true, checked: false }
}

pub const TITLES: [&str; 6] = ["&File", "&Edit", "&View", "&Image", "&Colors", "&Help"];
pub const TITLE_HELP: [&str; 6] = [
    "Contains commands for working with the selected item(s).",
    "Contains commands for selecting and transferring items.",
    "Contains commands for customizing this window.",
    "Contains commands for manipulating pictures and setting attributes.",
    "Contains commands for using custom colors and drawing options.",
    "Contains commands for displaying Help for and information about Paint.",
];

/// The six menu-bar menus with everything enabled; the app fills in state.
pub fn menu_bar(recent: &[String]) -> Vec<Vec<Item>> {
    use Item::Sep;
    let mut file = vec![
        c("&New\tCtrl+N", id::NEW),
        c("&Open...\tCtrl+O", id::OPEN),
        c("&Save\tCtrl+S", id::SAVE),
        c("Save &As...", id::SAVE_AS),
        Sep,
        c("Print Pre&view", id::PRINT_PREVIEW),
        c("Page Se&tup...", id::PAGE_SETUP),
        c("&Print...\tCtrl+P", id::PRINT),
        Sep,
        c("S&end...", id::SEND),
        Sep,
        c("Set As &Wallpaper (Tiled)", id::WALL_TILED),
        c("Set As Wa&llpaper (Centered)", id::WALL_CENTERED),
        Sep,
    ];
    if recent.is_empty() {
        file.push(Item::Cmd { label: "Recent File".into(), id: id::RECENT, enabled: false, checked: false });
    }
    for (i, r) in recent.iter().take(4).enumerate() {
        file.push(c(&format!("&{} {}", i + 1, r.replace('&', "&&")), id::RECENT + i as u32));
    }
    file.extend([Sep, c("E&xit\tAlt+F4", id::EXIT)]);
    vec![
        file,
        vec![
            c("&Undo\tCtrl+Z", id::UNDO),
            c("&Repeat\tF4", id::REPEAT),
            Sep,
            c("Cu&t\tCtrl+X", id::CUT),
            c("&Copy\tCtrl+C", id::COPY),
            c("&Paste\tCtrl+V", id::PASTE),
            c("C&lear Selection\tDel", id::CLEAR_SEL),
            c("Select &All\tCtrl+A", id::SELECT_ALL),
            Sep,
            c("C&opy To...", id::COPY_TO),
            c("Paste &From...", id::PASTE_FROM),
        ],
        vec![
            c("&Tool Box\tCtrl+T", id::TOOL_BOX),
            c("&Color Box\tCtrl+L", id::COLOR_BOX),
            c("&Status Bar", id::STATUS_BAR),
            c("T&ext Toolbar", id::TEXT_TOOLBAR),
            Sep,
            Item::Sub {
                label: "&Zoom".into(),
                items: vec![
                    c("&Normal Size\tCtrl+PgUp", id::ZOOM_NORMAL),
                    c("&Large Size\tCtrl+PgDn", id::ZOOM_LARGE),
                    c("C&ustom...", id::ZOOM_CUSTOM),
                    Sep,
                    c("Show &Grid\tCtrl+G", id::SHOW_GRID),
                    c("Show T&humbnail", id::SHOW_THUMB),
                ],
            },
            c("&View Bitmap\tCtrl+F", id::VIEW_BITMAP),
        ],
        vec![
            c("&Flip/Rotate...\tCtrl+R", id::FLIP_ROTATE),
            c("&Stretch/Skew...\tCtrl+W", id::STRETCH_SKEW),
            c("&Invert Colors\tCtrl+I", id::INVERT),
            c("&Attributes...\tCtrl+E", id::ATTRIBUTES),
            c("&Clear Image\tCtrl+Shft+N", id::CLEAR_IMAGE),
            c("&Draw Opaque", id::DRAW_OPAQUE),
        ],
        vec![c("&Edit Colors...", id::EDIT_COLORS)],
        vec![c("&Help Topics", id::HELP_TOPICS), Sep, c("&About Paint", id::ABOUT)],
    ]
}

/// Right-click menu on a selection.
pub fn selection_menu() -> Vec<Item> {
    use Item::Sep;
    vec![
        c("Cu&t", id::CUT),
        c("&Copy", id::COPY),
        c("&Paste", id::PASTE),
        c("C&lear Selection", id::CLEAR_SEL),
        c("Select &All", id::SELECT_ALL),
        Sep,
        c("C&opy To...", id::COPY_TO),
        c("Paste &From...", id::PASTE_FROM),
        Sep,
        c("Flip/&Rotate...", id::FLIP_ROTATE),
        c("&Stretch/Skew...", id::STRETCH_SKEW),
        c("&Invert Colors", id::INVERT),
    ]
}

/// Right-click menu inside a text box.
pub fn text_menu() -> Vec<Item> {
    use Item::Sep;
    vec![
        c("Undo", id::UNDO),
        Sep,
        c("Cut", id::CUT),
        c("Copy", id::COPY),
        c("Paste", id::PASTE),
        c("Clear Selection", id::CLEAR_SEL),
        c("Select All", id::SELECT_ALL),
        Sep,
        c("Text Toolbar", id::TEXT_TOOLBAR),
    ]
}

pub fn system_menu() -> Vec<Item> {
    vec![
        c("&Restore", id::SYS_RESTORE),
        c("&Move", id::SYS_MOVE),
        c("&Size", id::SYS_SIZE),
        c("Mi&nimize", id::SYS_MINIMIZE),
        c("Ma&ximize", id::SYS_MAXIMIZE),
        Item::Sep,
        c("&Close\tAlt+F4", id::SYS_CLOSE),
    ]
}

/// Status bar text shown while a menu item is highlighted.
pub fn help_text(cmd: u32) -> &'static str {
    match cmd {
        id::NEW => "Creates a new document.",
        id::OPEN => "Opens an existing document.",
        id::SAVE => "Saves the active document.",
        id::SAVE_AS => "Saves the active document with a new name.",
        id::PAGE_SETUP => "Changes the page layout.",
        id::PRINT => "Prints the active document and sets printing options.",
        id::PRINT_PREVIEW => "Displays full pages.",
        57616..=57619 => "Opens this document.",
        id::SEND => "Sends a picture by using mail or fax.",
        id::WALL_TILED => "Tiles this bitmap as the desktop wallpaper.",
        id::WALL_CENTERED => "Centers this bitmap as the desktop wallpaper.",
        id::EXIT => "Quits Paint.",
        id::UNDO => "Undoes the last action.",
        id::REPEAT => "Redoes the previously undone action.",
        id::CUT => "Cuts the selection and puts it on the Clipboard.",
        id::COPY => "Copies the selection and puts it on the Clipboard.",
        id::PASTE => "Inserts the contents of the Clipboard.",
        id::CLEAR_SEL => "Deletes the selection.",
        id::SELECT_ALL => "Selects everything.",
        id::COPY_TO => "Copies the selection to a file.",
        id::PASTE_FROM => "Pastes a file into the selection.",
        id::TOOL_BOX => "Shows or hides the tool box.",
        id::COLOR_BOX => "Shows or hides the color box.",
        id::STATUS_BAR => "Shows or hides the status bar.",
        id::TEXT_TOOLBAR => "Shows or hides the text toolbar.",
        id::ZOOM_NORMAL => "Zooms the picture to 100%.",
        id::ZOOM_LARGE => "Zooms the picture to 400%.",
        id::ZOOM_CUSTOM => "Zooms the picture.",
        id::SHOW_GRID => "Shows or hides the grid.",
        id::SHOW_THUMB => "Shows or hides the thumbnail view of the picture.",
        id::VIEW_BITMAP => "Displays the entire picture.",
        id::FLIP_ROTATE => "Flips or rotates the picture or a selection.",
        id::STRETCH_SKEW => "Stretches or skews the picture or a selection.",
        id::INVERT => "Inverts the colors of the picture or a selection.",
        id::ATTRIBUTES => "Changes the attributes of the picture.",
        id::CLEAR_IMAGE => "Clears the picture or selection.",
        id::DRAW_OPAQUE => "Makes the current selection either opaque or transparent.",
        id::EDIT_COLORS => "Creates a new color.",
        id::HELP_TOPICS => "Displays Help for the current task or command.",
        id::ABOUT => "Displays program information, version number, and copyright.",
        id::SYS_SIZE => "Changes the window size.",
        id::SYS_MOVE => "Changes the window position.",
        id::SYS_MINIMIZE => "Reduces the window to an icon.",
        id::SYS_MAXIMIZE => "Enlarges the window to full size.",
        id::SYS_CLOSE => "Closes the active window and asks if you want to save changes.",
        id::SYS_RESTORE => "Restores the window to normal size.",
        _ => "",
    }
}

const ITEM_H: i32 = 17;
const SEP_H: i32 = 9;
const TEXT_X: i32 = 24;
const CHECK: [&str; 7] = ["......#", ".....##", "#...###", "##.###.", "#####..", ".###...", "..#...."];
const ARROW: [&str; 7] = ["#...", "##..", "###.", "####", "###.", "##..", "#..."];

/// A laid-out popup menu.
pub struct Popup {
    pub items: Vec<Item>,
    pub rects: Vec<Rect>,
    pub w: i32,
    pub h: i32,
    pub hot: Option<usize>,
    /// Width of the shortcut column.
    keys: i32,
}

/// Picture and weight of a system menu item.
struct SysGlyph {
    x: i32,
    y: i32,
    rows: &'static [&'static str],
    bold: bool,
}

fn system_glyph(i: &Item) -> Option<SysGlyph> {
    let Item::Cmd { id, .. } = i else { return None };
    let (x, y, rows, bold): (_, _, &'static [&'static str], _) = match *id {
        id::SYS_RESTORE => (
            3,
            4,
            &[
                "..########",
                "..########",
                "..#......#",
                "########.#",
                "########.#",
                "#......###",
                "#......#..",
                "#......#..",
                "########..",
            ],
            false,
        ),
        id::SYS_MINIMIZE => (5, 11, &["#######", "#######"], false),
        id::SYS_MAXIMIZE => (
            4,
            3,
            &[
                "##########",
                "##########",
                "#........#",
                "#........#",
                "#........#",
                "#........#",
                "#........#",
                "#........#",
                "#........#",
                "##########",
            ],
            false,
        ),
        id::SYS_CLOSE => (
            5,
            4,
            &[
                "##.....##",
                "###...###",
                ".###.###.",
                "..#####..",
                "...###...",
                "..#####..",
                ".###.###.",
                "###...###",
                "##.....##",
            ],
            true,
        ),
        _ => return None,
    };
    Some(SysGlyph { x, y, rows, bold })
}

impl Popup {
    pub fn new(items: Vec<Item>, f: &Font) -> Popup {
        let (mut left, mut right) = (0, 0);
        for i in &items {
            let mut p = i.label().split('\t');
            let bold = system_glyph(i).is_some_and(|g| g.bold) as i32;
            let widen = |s: &str| bold * s.chars().filter(|&c| c != '&').count() as i32;
            left = left.max(p.next().map_or(0, |s| f.label_width(s) + widen(s)));
            right = right.max(p.next().map_or(0, |s| f.width(s, false) + widen(s)));
        }
        let w = TEXT_X + left + if right > 0 { right + 12 } else { 0 } + 18;
        let mut y = 3;
        let mut rects = vec![];
        for i in &items {
            let h = if matches!(i, Item::Sep) { SEP_H } else { ITEM_H };
            rects.push(Rect::new(3, y, w - 6, h));
            y += h;
        }
        Popup { items, rects, w, h: y + 3, hot: None, keys: right }
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        self.rects.iter().position(|r| r.contains(x, y))
    }

    /// Next selectable item in direction `d`, wrapping and skipping separators.
    pub fn step(&self, d: i32) -> Option<usize> {
        let n = self.items.len() as i32;
        let mut i = self.hot.map_or(if d > 0 { -1 } else { n }, |h| h as i32);
        for _ in 0..n {
            i = (i + d).rem_euclid(n);
            if !matches!(self.items[i as usize], Item::Sep) {
                return Some(i as usize);
            }
        }
        None
    }

    pub fn render(&self, f: &Font) -> Surface {
        let mut s = Surface::new(self.w, self.h, FACE);
        s.raised_window(s.bounds());
        for (k, (i, r)) in self.items.iter().zip(&self.rects).enumerate() {
            if let Item::Sep = i {
                s.hline(r.x + 1, r.y + 3, r.w - 2, SHADOW);
                s.hline(r.x + 1, r.y + 4, r.w - 2, HILIGHT);
                continue;
            }
            let hot = self.hot == Some(k);
            let (enabled, checked) = match i {
                Item::Cmd { enabled, checked, .. } => (*enabled, *checked),
                _ => (true, false),
            };
            if hot {
                s.fill(*r, SEL);
            }
            let ink = match (enabled, hot) {
                (false, _) => SHADOW,
                (true, true) => SELTEXT,
                _ => TEXT,
            };
            let y = r.y + 1;
            let sys = system_glyph(i);
            let bold = sys.as_ref().is_some_and(|g| g.bold);
            let mut parts = i.label().split('\t');
            let (label, key) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            f.draw_label(&mut s, TEXT_X, y, label, ink);
            let kx = self.w - 22 - self.keys;
            f.draw(&mut s, kx, y, key, ink, false);
            if bold {
                // Bold is the regular weight drawn twice, one pixel apart.
                let plain = label.replace('&', "");
                s.fill(Rect::new(TEXT_X, r.y, self.w - TEXT_X - 3, r.h), if hot { SEL } else { FACE });
                f.draw(&mut s, TEXT_X, y, &plain, ink, true);
                let u = f.width(&plain[..1], true);
                s.hline(TEXT_X, y + f.ascent + 1, u, ink);
                f.draw(&mut s, kx, y, key, ink, true);
            }
            if checked {
                s.glyph(r.x + 6, y + 4, &CHECK, ink);
            }
            if let Some(g) = sys {
                s.glyph(r.x + g.x, r.y + g.y, g.rows, ink);
            }
            if matches!(i, Item::Sub { .. }) {
                s.glyph(self.w - 13, y + 3, &ARROW, ink);
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_help_and_unique_mnemonic() {
        fn walk(items: &[Item]) {
            let mut seen = std::collections::HashSet::new();
            for i in items {
                match i {
                    Item::Cmd { id, label, .. } => {
                        assert!(!help_text(*id).is_empty(), "no help for {label}");
                        assert!(i.mnemonic().is_none_or(|m| seen.insert(m)), "duplicate mnemonic in {label}");
                    }
                    Item::Sub { items, .. } => {
                        assert!(i.mnemonic().is_none_or(|m| seen.insert(m)));
                        walk(items)
                    }
                    Item::Sep => {}
                }
            }
        }
        menu_bar(&["a.bmp".into()]).iter().for_each(|m| walk(m));
        walk(&selection_menu());
    }

    #[test]
    fn keyboard_navigation_skips_separators() {
        let f = Font::ui();
        let mut p = Popup::new(menu_bar(&[]).remove(5), &f);
        p.hot = p.step(1);
        assert_eq!(p.hot, Some(0));
        p.hot = p.step(1);
        assert_eq!(p.hot, Some(2));
        p.hot = p.step(1);
        assert_eq!(p.hot, Some(0));
        p.hot = p.step(-1);
        assert_eq!(p.hot, Some(2));
    }
}
