//! Application state, window layout, input handling and rendering.
//!
//! Nothing here touches AppKit: the platform layer feeds events in and
//! carries out the [`Req`]s that come back.

use crate::font::Font;
use crate::image::*;
use crate::menu::{self, Item, id};
use crate::res::{Assets, Cursor};
use crate::surface::*;
use crate::text::{Face, FontSpec, TextBox};
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Tool {
    FreeSelect,
    Select,
    Eraser,
    Fill,
    Pick,
    Zoom,
    Pencil,
    Brush,
    Airbrush,
    Text,
    Line,
    Curve,
    Rect,
    Polygon,
    Ellipse,
    RoundRect,
}

pub const TOOLS: [(Tool, &str, &str); 16] = [
    (Tool::FreeSelect, "Free-Form Select", "Selects a free-form part of the picture to move, copy, or edit."),
    (Tool::Select, "Select", "Selects a rectangular part of the picture to move, copy, or edit."),
    (Tool::Eraser, "Eraser/Color Eraser", "Erases a portion of the picture, using the selected eraser shape."),
    (Tool::Fill, "Fill With Color", "Fills an area with the current drawing color."),
    (Tool::Pick, "Pick Color", "Picks up a color from the picture for drawing."),
    (Tool::Zoom, "Magnifier", "Changes the magnification."),
    (Tool::Pencil, "Pencil", "Draws a free-form line one pixel wide."),
    (Tool::Brush, "Brush", "Draws using a brush with the selected shape and size."),
    (Tool::Airbrush, "Airbrush", "Draws using an airbrush of the selected size."),
    (Tool::Text, "Text", "Inserts text into the picture."),
    (Tool::Line, "Line", "Draws a straight line with the selected line width."),
    (Tool::Curve, "Curve", "Draws a curved line with the selected line width."),
    (Tool::Rect, "Rectangle", "Draws a rectangle with the selected fill style."),
    (Tool::Polygon, "Polygon", "Draws a polygon with the selected fill style."),
    (Tool::Ellipse, "Ellipse", "Draws an ellipse with the selected fill style."),
    (Tool::RoundRect, "Rounded Rectangle", "Draws a rounded rectangle with the selected fill style."),
];

/// The default 28 colours, top row then bottom row.
pub const PALETTE: [u32; 28] = [
    0x000000, 0x808080, 0x800000, 0x808000, 0x008000, 0x008080, 0x000080, 0x800080, 0x808040, 0x004040, 0x0080FF, 0x004080,
    0x4000FF, 0x804000, 0xFFFFFF, 0xC0C0C0, 0xFF0000, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF, 0xFF00FF, 0xFFFF80, 0x00FF80,
    0x80FFFF, 0x8080FF, 0xFF0080, 0xFF8040,
];
/// Greys offered for black-and-white pictures (drawn as dither patterns).
pub const MONO_PALETTE: [u32; 28] = [
    0x000000, 0x090909, 0x121212, 0x1B1B1B, 0x252525, 0x2E2E2E, 0x373737, 0x3F3F3F, 0x494949, 0x525252, 0x5C5C5C, 0x656565,
    0x6E6E6E, 0x777777, 0xFFFFFF, 0xFAFAFA, 0xF2F2F2, 0xD4D4D4, 0xC9C9C9, 0xBFBFBF, 0xB6B6B6, 0x9F9F9F, 0x808080, 0xADADAD,
    0xA4A4A4, 0x9B9B9B, 0x929292, 0x898989,
];

const BRUSHES: [(Nib, i32); 12] = [
    (Nib::Round, 7),
    (Nib::Round, 4),
    (Nib::Round, 1),
    (Nib::Square, 8),
    (Nib::Square, 5),
    (Nib::Square, 2),
    (Nib::Slash, 8),
    (Nib::Slash, 5),
    (Nib::Slash, 2),
    (Nib::Backslash, 8),
    (Nib::Backslash, 5),
    (Nib::Backslash, 2),
];

const UNDO_LEVELS: usize = 3;
pub const ZOOMS: [i32; 4] = [1, 2, 6, 8];
pub const DEFAULT_HINT: &str = "For Help, click Help Topics on the Help Menu.";
const CAPTION_H: i32 = 18;
const TOOLS_W: i32 = 57;
const COLORS_H: i32 = 49;
const STATUS_H: i32 = 26;
const SB: i32 = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Btn {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Tools,
    Colors,
    Fonts,
    Thumb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapBtn {
    Min,
    Max,
    Close,
}

/// Work the platform layer has to do on the app's behalf.
#[derive(Clone, Debug, PartialEq)]
pub enum Req {
    Cmd(u32),
    /// Track the menu bar, starting with this menu open.
    MenuBar(usize),
    SystemMenu,
    ContextMenu(bool),
    MoveWindow,
    /// Sizing directions: (-1, 0 or 1 horizontally, same vertically).
    SizeWindow(i32, i32),
    Minimize,
    ToggleZoom,
    /// Start dragging a docked bar off the window.
    TearOff(Panel),
    /// Open a drop-down list (0 = font name, 1 = size) under this rect of the Fonts window.
    Combo(usize, Rect),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Delete,
    Backspace,
    Enter,
    Escape,
    Char(char),
}

/// A selected area. `img` is present once it floats above the picture.
#[derive(Clone, Debug)]
pub struct Selection {
    pub rect: Rect,
    pub img: Option<Bitmap>,
    /// Free-form mask: non-zero pixels belong to the selection.
    pub mask: Option<Bitmap>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Dec,
    PageDec,
    Thumb,
    PageInc,
    Inc,
}

#[derive(Clone, Debug, PartialEq)]
enum Drag {
    None,
    /// Freehand tools.
    Stroke,
    /// Rubber-band shapes, lines and selections.
    Band,
    Lasso(Vec<Pt>),
    MoveSel(Pt),
    SizeSel(u8, Rect),
    MoveText(Pt),
    SizeText(u8, Rect),
    SelectText,
    SizeCanvas(u8, i32, i32),
    PickColor,
    ToolButton(usize),
    Caption(CapBtn),
    Scroll {
        vert: bool,
        part: Part,
        grab: i32,
    },
}

/// Curve and polygon tools span several clicks.
#[derive(Clone, Debug, PartialEq)]
enum Pending {
    None,
    Curve { p: [Pt; 4], bends: u8 },
    Polygon(Vec<Pt>),
}

pub struct App {
    pub font: Font,
    pub assets: Assets,
    pub w: i32,
    pub h: i32,
    pub active: bool,
    pub maximized: bool,

    pub doc: Bitmap,
    pub path: Option<PathBuf>,
    pub modified: bool,
    undo: Vec<Bitmap>,
    redo: Vec<Bitmap>,

    pub tool: Tool,
    prev_tool: Tool,
    pub fg: u32,
    pub bg: u32,
    /// Third colour, chosen and drawn with Ctrl held.
    pub third: Option<u32>,
    pub palette: Vec<u32>,
    pub custom_colors: [u32; 16],
    brush: (Nib, i32),
    pub eraser: i32,
    pub spray: i32,
    pub line_width: i32,
    outline: bool,
    filled: bool,
    pub opaque: bool,

    pub zoom: i32,
    last_zoom: i32,
    pub scroll: (i32, i32),
    pub show_grid: bool,
    pub show_tools: bool,
    pub show_colors: bool,
    pub show_status: bool,
    pub show_fonts: bool,
    pub show_thumb: bool,
    pub tools_float: bool,
    pub colors_float: bool,
    pub tools_right: bool,
    pub colors_top: bool,

    pub sel: Option<Selection>,
    pub text: Option<TextBox>,
    pub font_spec: FontSpec,
    pub font_names: Vec<String>,
    pub font_loader: Box<dyn Fn(&FontSpec) -> Face>,

    drag: Drag,
    btn: Btn,
    mods: Mods,
    start: Pt,
    cur: Pt,
    pending: Pending,
    pub mouse: (i32, i32),
    pub hint: Option<String>,
    /// Tool last pointed at; its description stays in the status bar until a menu is used.
    pub tool_hint: Option<usize>,
    /// Button of the Fonts window under the pointer.
    font_hint: Option<usize>,
    pub menu_hot: Option<(usize, bool)>,
    pub recent: Vec<PathBuf>,
    pub can_paste: bool,
    /// Size given to new pictures: whatever was last set in Attributes.
    pub new_size: (i32, i32),
    /// Last coordinates and size shown in the status bar.
    seen: (String, String),
    hover: (Option<usize>, u32),
    seed: u32,
    /// Units shown in Attributes: 0 inches, 1 cm, 2 pixels.
    pub units: usize,
    /// Colour saved as transparent in GIF files.
    pub transparent: Option<u32>,
}

impl App {
    pub fn new(assets: Assets) -> App {
        App {
            font: Font::ui(),
            assets,
            w: 640,
            h: 480,
            active: true,
            maximized: false,
            doc: Bitmap::new(512, 384, 0xFFFFFF),
            path: None,
            modified: false,
            undo: vec![],
            redo: vec![],
            tool: Tool::Pencil,
            prev_tool: Tool::Pencil,
            fg: 0,
            bg: 0xFFFFFF,
            third: None,
            palette: PALETTE.to_vec(),
            custom_colors: [0xFFFFFF; 16],
            brush: (Nib::Round, 4),
            eraser: 8,
            spray: 8,
            line_width: 1,
            outline: true,
            filled: false,
            opaque: true,
            zoom: 1,
            last_zoom: 4,
            scroll: (0, 0),
            show_grid: false,
            show_tools: true,
            show_colors: true,
            show_status: true,
            show_fonts: true,
            show_thumb: false,
            tools_float: false,
            colors_float: false,
            tools_right: false,
            colors_top: false,
            sel: None,
            text: None,
            font_spec: FontSpec::default(),
            font_names: vec!["Arial".into()],
            font_loader: Box::new(|_| Face { font: Rc::new(Font::ui()), bold: false, smooth: false, shaper: None }),
            drag: Drag::None,
            btn: Btn::Left,
            mods: Mods::default(),
            start: (0, 0),
            cur: (0, 0),
            pending: Pending::None,
            mouse: (-1, -1),
            hint: None,
            tool_hint: None,
            font_hint: None,
            menu_hot: None,
            recent: vec![],
            can_paste: false,
            new_size: (512, 384),
            seen: Default::default(),
            hover: (None, 0),
            seed: 0x1D2C3B4A,
            units: 2,
            transparent: None,
        }
    }

    // ---------------------------------------------------------------- layout

    fn border(&self) -> i32 {
        if self.maximized { 0 } else { 4 }
    }
    pub fn caption(&self) -> Rect {
        let b = self.border();
        Rect::new(b, b, self.w - 2 * b, CAPTION_H)
    }
    fn cap_button(&self, b: CapBtn) -> Rect {
        let c = self.caption();
        let off = match b {
            CapBtn::Close => 18,
            CapBtn::Max => 36,
            CapBtn::Min => 52,
        };
        Rect::new(c.right() - off, c.y + 2, 16, 14)
    }
    fn menubar(&self) -> Rect {
        let c = self.caption();
        Rect::new(c.x, c.bottom() + 1, c.w, 18)
    }
    pub fn client(&self) -> Rect {
        let b = self.border();
        let y = b + 38;
        Rect::new(b, y, self.w - 2 * b, self.h - b - y)
    }
    /// Menu title cells, left to right.
    pub fn menu_rects(&self) -> Vec<Rect> {
        let m = self.menubar();
        let mut x = m.x;
        menu::TITLES
            .iter()
            .map(|t| {
                let w = self.font.label_width(t) + 12;
                x += w;
                Rect::new(x - w, m.y, w, m.h)
            })
            .collect()
    }
    fn tools_docked(&self) -> bool {
        self.show_tools && !self.tools_float
    }
    fn colors_docked(&self) -> bool {
        self.show_colors && !self.colors_float
    }
    fn status_rect(&self) -> Rect {
        let c = self.client();
        let h = if self.show_status { STATUS_H } else { 0 };
        Rect::new(c.x, c.bottom() - h, c.w, h)
    }
    fn colors_rect(&self) -> Rect {
        let c = self.client();
        let h = if self.colors_docked() { COLORS_H } else { 0 };
        let y = if self.colors_top { c.y } else { self.status_rect().y - h };
        Rect::new(c.x, y, c.w, h)
    }
    /// Space between the bars: tool box plus picture area.
    fn middle(&self) -> Rect {
        let (c, k) = (self.client(), self.colors_rect());
        let y = if self.colors_top { k.bottom() } else { c.y };
        let bottom = if self.colors_top { self.status_rect().y } else { k.y };
        Rect::new(c.x, y, c.w, bottom - y)
    }
    fn tools_rect(&self) -> Rect {
        let m = self.middle();
        let w = if self.tools_docked() { TOOLS_W } else { 0 };
        Rect::new(if self.tools_right { m.right() - w } else { m.x }, m.y, w, m.h)
    }
    fn canvas_frame(&self) -> Rect {
        let (m, t) = (self.middle(), self.tools_rect());
        // The picture area overlaps the colour box's top edge by two pixels.
        let over = if self.colors_docked() && !self.colors_top { 2 } else { 0 };
        Rect::new(if self.tools_right { m.x } else { t.right() }, m.y, m.w - t.w, m.h + over)
    }
    fn content(&self) -> (i32, i32) {
        (self.doc.w * self.zoom + 6, self.doc.h * self.zoom + 6)
    }
    fn bars(&self) -> (bool, bool) {
        let a = self.canvas_frame().inset(2, 2);
        let (cw, ch) = self.content();
        let mut v = ch > a.h;
        let h = cw > a.w - if v { SB } else { 0 };
        if h {
            v = ch > a.h - SB;
        }
        (h, v)
    }
    /// Visible picture area, excluding scroll bars.
    pub fn view(&self) -> Rect {
        let a = self.canvas_frame().inset(2, 2);
        let (h, v) = self.bars();
        Rect::new(a.x, a.y, a.w - if v { SB } else { 0 }, a.h - if h { SB } else { 0 })
    }
    fn max_scroll(&self) -> (i32, i32) {
        let (v, (cw, ch)) = (self.view(), self.content());
        ((cw - v.w).max(0), (ch - v.h).max(0))
    }
    pub fn clamp_scroll(&mut self) {
        let m = self.max_scroll();
        self.scroll = (self.scroll.0.clamp(0, m.0), self.scroll.1.clamp(0, m.1));
    }
    fn origin(&self) -> Pt {
        let v = self.view();
        (v.x + 3 - self.scroll.0, v.y + 3 - self.scroll.1)
    }
    pub fn to_doc(&self, x: i32, y: i32) -> Pt {
        let o = self.origin();
        ((x - o.0).div_euclid(self.zoom), (y - o.1).div_euclid(self.zoom))
    }
    pub fn to_view(&self, p: Pt) -> Pt {
        let o = self.origin();
        (o.0 + p.0 * self.zoom, o.1 + p.1 * self.zoom)
    }
    pub fn view_rect(&self, r: Rect) -> Rect {
        let p = self.to_view((r.x, r.y));
        Rect::new(p.0, p.1, r.w * self.zoom, r.h * self.zoom)
    }

    pub fn title(&self) -> String {
        format!("{} - Paint", self.doc_name())
    }
    pub fn doc_name(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).map_or("untitled".into(), |n| n.to_string_lossy().into_owned())
    }

    // -------------------------------------------------------------- document

    fn push_undo(&mut self) {
        self.undo.push(self.doc.clone());
        if self.undo.len() > UNDO_LEVELS {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.modified = true;
    }

    pub fn undo(&mut self) {
        if self.pending != Pending::None {
            self.pending = Pending::None;
            return;
        }
        if self.text.take().is_some() {
            return;
        }
        if let Some(b) = self.undo.pop() {
            self.sel = None;
            self.redo.push(std::mem::replace(&mut self.doc, b));
            self.modified = true;
            self.clamp_scroll();
        }
    }
    pub fn redo(&mut self) {
        self.finish();
        if let Some(b) = self.redo.pop() {
            self.sel = None;
            self.undo.push(std::mem::replace(&mut self.doc, b));
            self.modified = true;
            self.clamp_scroll();
        }
    }

    /// Replaces the document, e.g. after New or Open.
    pub fn load(&mut self, bm: Bitmap, path: Option<PathBuf>) {
        self.sel = None;
        self.text = None;
        self.pending = Pending::None;
        self.drag = Drag::None;
        self.undo.clear();
        self.redo.clear();
        self.seen = Default::default();
        self.set_mono_palette(bm.mono);
        self.doc = bm;
        self.path = path;
        self.transparent = None;
        self.modified = false;
        self.zoom = 1;
        self.scroll = (0, 0);
    }

    fn set_mono_palette(&mut self, mono: bool) {
        if mono != self.doc.mono {
            self.palette = if mono { MONO_PALETTE.to_vec() } else { PALETTE.to_vec() };
            (self.fg, self.bg, self.third) = (0, 0xFFFFFF, None);
        }
    }

    /// Settles any floating selection, text box or unfinished shape into the picture.
    pub fn finish(&mut self) {
        self.commit_text();
        self.drop_sel();
        match std::mem::replace(&mut self.pending, Pending::None) {
            Pending::Curve { p, .. } => {
                self.push_undo();
                let mut d = std::mem::replace(&mut self.doc, Bitmap::new(1, 1, 0));
                self.draw_curve(&mut d, p);
                self.doc = d;
            }
            Pending::Polygon(v) if v.len() > 1 => {
                self.push_undo();
                let mut d = std::mem::replace(&mut self.doc, Bitmap::new(1, 1, 0));
                self.draw_polygon(&mut d, &v, true);
                self.doc = d;
            }
            _ => {}
        }
    }

    pub fn set_tool(&mut self, t: Tool) {
        // The Fonts window may have been closed, but it comes back with the Text tool.
        self.show_fonts |= t == Tool::Text;
        self.finish();
        if !matches!(self.tool, Tool::Pick | Tool::Zoom) {
            self.prev_tool = self.tool;
        }
        self.tool = t;
    }

    pub fn change_attributes(&mut self, w: i32, h: i32, mono: bool) {
        self.finish();
        if (w, h, mono) == (self.doc.w, self.doc.h, self.doc.mono) {
            return;
        }
        self.push_undo();
        let bg = self.bg;
        self.new_size = (w, h);
        self.doc = self.doc.resized(w, h, bg);
        self.set_mono_palette(mono);
        if mono && !self.doc.mono {
            // The original warns that this cannot be undone.
            self.undo.clear();
            self.doc.to_mono();
        }
        self.doc.mono = mono;
        self.clamp_scroll();
    }

    pub fn clear_image(&mut self) {
        self.finish();
        self.push_undo();
        let (r, bg) = (self.doc.bounds(), self.bg);
        self.doc.fill(r, bg);
    }

    /// Applies a geometric change to the selection if there is one, else to the picture.
    pub fn transform(&mut self, f: impl Fn(&Bitmap, u32) -> Bitmap) {
        self.commit_text();
        if self.sel.is_some() {
            self.lift(false);
            let bg = self.bg;
            if let Some(s) = &mut self.sel {
                let img = f(s.img.as_ref().unwrap(), bg);
                let (w, h) = (s.rect.w, s.rect.h);
                let mask = s.mask.take().unwrap_or_else(|| Bitmap::new(w, h, 1));
                let mask = f(&mask, 0);
                s.rect.w = img.w;
                s.rect.h = img.h;
                s.mask = mask.px.contains(&0).then_some(mask);
                s.img = Some(img);
            }
        } else {
            self.finish();
            self.push_undo();
            self.doc = f(&self.doc, self.bg);
            self.clamp_scroll();
        }
    }

    pub fn invert(&mut self) {
        self.commit_text();
        if self.sel.is_some() {
            self.lift(false);
            if let Some(i) = self.sel.as_mut().and_then(|s| s.img.as_mut()) {
                i.invert();
            }
        } else {
            self.finish();
            self.push_undo();
            self.doc.invert();
        }
    }

    // ------------------------------------------------------------- selection

    /// Makes the selection float. `leave` keeps the picture underneath intact.
    fn lift(&mut self, leave: bool) {
        let Some(mut s) = self.sel.take() else { return };
        if s.img.is_none() {
            self.push_undo();
            s.img = Some(self.doc.crop(s.rect));
            if !leave {
                for y in 0..s.rect.h {
                    for x in 0..s.rect.w {
                        if s.mask.as_ref().is_none_or(|m| m.get(x, y) != 0) {
                            self.doc.put(s.rect.x + x, s.rect.y + y, self.bg);
                        }
                    }
                }
            }
        } else if leave {
            Self::stamp(&mut self.doc, &s, self.opaque, self.bg);
        }
        self.sel = Some(s);
    }

    fn stamp(d: &mut Bitmap, s: &Selection, opaque: bool, bg: u32) {
        let Some(img) = &s.img else { return };
        for y in 0..img.h {
            for x in 0..img.w {
                let c = img.get(x, y);
                if s.mask.as_ref().is_none_or(|m| m.get(x, y) != 0) && (opaque || c != bg) {
                    d.put(s.rect.x + x, s.rect.y + y, c);
                }
            }
        }
    }

    pub fn drop_sel(&mut self) {
        if let Some(s) = self.sel.take() {
            Self::stamp(&mut self.doc, &s, self.opaque, self.bg);
        }
    }

    /// Pixels of the current selection, for the clipboard and Copy To.
    pub fn selected_image(&self) -> Option<Bitmap> {
        let s = self.sel.as_ref()?;
        let mut b = s.img.clone().unwrap_or_else(|| self.doc.crop(s.rect));
        if let Some(m) = &s.mask {
            for i in 0..b.px.len() {
                if m.px[i] == 0 {
                    b.px[i] = self.bg;
                }
            }
        }
        Some(b)
    }

    pub fn clear_selection(&mut self) {
        if let Some(t) = &mut self.text {
            t.delete_selection();
        } else if self.sel.is_some() {
            self.lift(false);
            self.sel = None;
        }
    }

    pub fn select_all(&mut self) {
        if let Some(t) = &mut self.text {
            t.select_all();
            return;
        }
        self.set_tool(Tool::Select);
        self.sel = Some(Selection { rect: self.doc.bounds(), img: None, mask: None });
    }

    pub fn paste(&mut self, img: Bitmap, enlarge: bool) {
        self.set_tool(Tool::Select);
        self.push_undo();
        if enlarge {
            let (w, h, bg) = (self.doc.w.max(img.w), self.doc.h.max(img.h), self.bg);
            self.doc = self.doc.resized(w, h, bg);
        }
        let v = self.view();
        let p = self.to_doc(v.x, v.y);
        let rect = Rect::new(p.0.max(0), p.1.max(0), img.w, img.h);
        self.sel = Some(Selection { rect, img: Some(img), mask: None });
        self.clamp_scroll();
    }

    /// The picture with any floating selection applied, as it should be saved.
    pub fn flattened(&mut self) -> &Bitmap {
        self.finish();
        &self.doc
    }

    // ------------------------------------------------------------------ text

    pub fn commit_text(&mut self) {
        let Some(t) = self.text.take() else { return };
        if t.text.is_empty() {
            return;
        }
        self.push_undo();
        let mut d = std::mem::replace(&mut self.doc, Bitmap::new(1, 1, 0));
        t.draw(&mut d, self.fg, (self.opaque).then_some(self.bg));
        self.doc = d;
    }

    pub fn set_font(&mut self, f: FontSpec) {
        self.font_spec = f;
        if let Some(t) = &mut self.text {
            t.set_font((self.font_loader)(&self.font_spec), self.font_spec.underline);
        }
    }

    // --------------------------------------------------------------- drawing

    /// (stroke colour, opposite colour) for the button in use.
    fn inks(&self) -> (u32, u32) {
        let (a, b) = if self.btn == Btn::Left { (self.fg, self.bg) } else { (self.bg, self.fg) };
        match self.third {
            Some(t) if self.mods.ctrl => (t, b),
            _ => (a, b),
        }
    }
    fn shape_inks(&self) -> (Option<(i32, u32)>, Option<u32>) {
        let (a, b) = self.inks();
        if self.outline { (Some((self.line_width, a)), self.filled.then_some(b)) } else { (None, Some(a)) }
    }

    fn draw_curve(&self, d: &mut Bitmap, p: [Pt; 4]) {
        let c = self.inks().0;
        bezier_points(p).windows(2).for_each(|w| pen_line(d, w[0], w[1], self.line_width, c));
    }

    fn draw_polygon(&self, d: &mut Bitmap, v: &[Pt], close: bool) {
        let (pen, fill) = self.shape_inks();
        if close {
            if let Some(c) = fill {
                fill_polygon(v, |x, y| d.put(x, y, c));
            }
        }
        // While it is being laid out an unoutlined polygon still shows its edges.
        let (w, c) = pen.unwrap_or((1, self.inks().0));
        v.windows(2).for_each(|s| pen_line(d, s[0], s[1], w, c));
        if close && v.len() > 2 {
            pen_line(d, v[v.len() - 1], v[0], w, c);
        }
    }

    /// Shift constrains lines to 45-degree steps and boxes to squares.
    fn constrain(&self, a: Pt, b: Pt, line: bool) -> Pt {
        if !self.mods.shift {
            return b;
        }
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let (ax, ay) = (dx.abs(), dy.abs());
        if line && ax > 2 * ay {
            return (b.0, a.1);
        }
        if line && ay > 2 * ax {
            return (a.0, b.1);
        }
        let m = if line { ax.max(ay) } else { ax.min(ay) };
        (a.0 + m * if dx < 0 { -1 } else { 1 }, a.1 + m * if dy < 0 { -1 } else { 1 })
    }

    fn band_end(&self) -> Pt {
        let line = matches!(self.tool, Tool::Line | Tool::Curve | Tool::Polygon);
        if matches!(self.tool, Tool::Select | Tool::Text | Tool::Zoom) {
            self.cur
        } else {
            self.constrain(self.start, self.cur, line)
        }
    }

    fn draw_band(&self, d: &mut Bitmap) {
        let (a, b) = (self.start, self.band_end());
        let shape = match self.tool {
            Tool::Line | Tool::Curve => {
                return pen_line(d, a, b, self.line_width, self.inks().0);
            }
            Tool::Rect => Shape::Rect,
            Tool::Ellipse => Shape::Ellipse,
            Tool::RoundRect => Shape::RoundRect,
            _ => return,
        };
        let (pen, fill) = self.shape_inks();
        // GDI shapes stop one pixel short of their right and bottom edges.
        let r = Rect::span(a, b);
        draw_shape(d, shape, Rect::new(r.x, r.y, r.w - 1, r.h - 1), pen, fill);
    }

    /// Picture plus floating selection and unfinished shapes.
    pub fn composite(&self) -> std::borrow::Cow<'_, Bitmap> {
        use std::borrow::Cow;
        let mut d = Cow::Borrowed(&self.doc);
        if let Some(s) = self.sel.as_ref().filter(|s| s.img.is_some()) {
            Self::stamp(d.to_mut(), s, self.opaque, self.bg);
        }
        if let Some(t) = &self.text {
            t.draw(d.to_mut(), self.fg, self.opaque.then_some(self.bg));
        }
        match &self.pending {
            Pending::Curve { p, .. } => self.draw_curve(d.to_mut(), *p),
            Pending::Polygon(v) => self.draw_polygon(d.to_mut(), v, false),
            Pending::None if self.drag == Drag::Band => self.draw_band(d.to_mut()),
            _ => {}
        }
        d
    }

    fn rand(&mut self, n: i32) -> i32 {
        self.seed = self.seed.wrapping_mul(214013).wrapping_add(2531011);
        ((self.seed >> 16 & 0x7FFF) as i32) % n
    }

    fn spray_at(&mut self, p: Pt) {
        let size = ((self.spray + 1) & !1).max(4);
        let r = size / 2;
        let c = self.inks().0;
        let mut n = 0;
        while n < 10 {
            let (x, y) = (self.rand(size + 1) - r, self.rand(size + 1) - r);
            if x * x + y * y <= r * r {
                self.doc.put(p.0 + x, p.1 + y, c);
                n += 1;
            }
        }
    }

    fn stroke_to(&mut self, a: Pt, b: Pt) {
        let (ink, _) = self.inks();
        match self.tool {
            Tool::Pencil => stroke(&mut self.doc, a, b, &[(0, 0)], ink),
            Tool::Brush => {
                let nib = nib_offsets(self.brush.0, self.brush.1);
                stroke(&mut self.doc, a, b, &nib, ink);
            }
            Tool::Eraser => {
                let nib = nib_offsets(Nib::Square, self.eraser);
                if self.btn == Btn::Left {
                    stroke(&mut self.doc, a, b, &nib, self.bg);
                } else {
                    // Colour eraser: only the foreground colour is replaced.
                    let (fg, bg) = (self.fg, self.bg);
                    let d = &mut self.doc;
                    line_points(a, b, |x, y| {
                        for &(i, j) in &nib {
                            if d.get(x + i, y + j) == fg {
                                d.put(x + i, y + j, bg);
                            }
                        }
                    });
                }
            }
            Tool::Airbrush => self.spray_at(b),
            _ => {}
        }
    }

    /// The tool to go back to after using the magnifier; text needs normal size.
    fn after_zoom(&self) -> Tool {
        if self.prev_tool == Tool::Text && self.zoom != 1 { Tool::Pencil } else { self.prev_tool }
    }

    /// Changes the magnification around `center`, or keeping the top-left corner in place.
    pub fn set_zoom(&mut self, z: i32, center: Option<Pt>) {
        let corner = (self.scroll.0 / self.zoom, self.scroll.1 / self.zoom);
        if z != 1 {
            self.last_zoom = z;
        }
        self.zoom = z;
        let v = self.view();
        self.scroll = match center {
            Some(c) => (c.0 * z - v.w / 2, c.1 * z - v.h / 2),
            None => (corner.0 * z, corner.1 * z),
        };
        // Keep whole pixels at the left and top edges.
        self.scroll = (self.scroll.0 / z * z, self.scroll.1 / z * z);
        self.clamp_scroll();
    }

    // ----------------------------------------------------------------- mouse

    /// Handle grabbed at (x, y) around view rect `r`: 3..=10 as numbered by the original.
    fn handle_at(r: Rect, x: i32, y: i32) -> Option<u8> {
        let o = Rect::new(r.x - 3, r.y - 3, r.w + 6, r.h + 6);
        handles(o).iter().position(|h| h.contains(x, y)).map(|i| HANDLE_IDS[i])
    }

    fn canvas_view(&self) -> Rect {
        self.view_rect(self.doc.bounds())
    }

    /// Resize edge under the pointer, for the window frame.
    fn frame_edge(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        if self.maximized || !Rect::new(0, 0, self.w, self.h).contains(x, y) {
            return None;
        }
        let near = |v: i32, max: i32, d: i32| {
            if v < d {
                -1
            } else if v >= max - d {
                1
            } else {
                0
            }
        };
        let (ex, ey) = (near(x, self.w, 4), near(y, self.h, 4));
        if (ex, ey) == (0, 0) {
            // The status bar's size grip.
            let g = Rect::new(self.w - 4 - 13, self.h - 4 - 13, 13, 13);
            return (self.show_status && g.contains(x, y)).then_some((1, 1));
        }
        let (cx, cy) = (near(x, self.w, 20), near(y, self.h, 20));
        Some(if cx != 0 && cy != 0 { (cx, cy) } else { (ex, ey) })
    }

    pub fn cursor(&self) -> Cursor {
        let (x, y) = self.mouse;
        if let Some((ex, ey)) = self.frame_edge(x, y).filter(|_| self.drag == Drag::None) {
            return match (ex, ey) {
                (_, 0) => Cursor::SizeWe,
                (0, _) => Cursor::SizeNs,
                (a, b) if a == b => Cursor::SizeNwse,
                _ => Cursor::SizeNesw,
            };
        }
        let sizing = |h: u8| match h {
            3 | 6 => Cursor::SizeNs,
            4 | 5 => Cursor::SizeWe,
            7 | 10 => Cursor::SizeNwse,
            _ => Cursor::SizeNesw,
        };
        match &self.drag {
            Drag::SizeSel(h, _) | Drag::SizeText(h, _) | Drag::SizeCanvas(h, ..) => return sizing(*h),
            Drag::MoveSel(_) | Drag::MoveText(_) => return Cursor::Move,
            Drag::Band | Drag::Stroke | Drag::Lasso(_) | Drag::PickColor => return self.tool_cursor(),
            Drag::None => {}
            _ => return Cursor::Arrow,
        }
        if !self.view().contains(x, y) {
            return Cursor::Arrow;
        }
        let float = self.text.as_ref().map(|t| t.rect).or(self.sel.as_ref().map(|s| s.rect));
        if let Some(r) = float {
            let r = self.view_rect(r);
            if let Some(h) = Self::handle_at(r, x, y) {
                return sizing(h);
            }
            if self.text.is_some() {
                if r.contains(x, y) {
                    return Cursor::IBeam;
                }
                if r.inset(-3, -3).contains(x, y) {
                    return Cursor::Move;
                }
            } else if r.contains(x, y) {
                return Cursor::Move;
            }
        } else if let Some(h @ (5 | 6 | 10)) = Self::handle_at(self.canvas_view(), x, y) {
            return sizing(h);
        }
        if self.canvas_view().contains(x, y) { self.tool_cursor() } else { Cursor::Arrow }
    }

    fn tool_cursor(&self) -> Cursor {
        match self.tool {
            Tool::Eraser => Cursor::Hidden,
            Tool::Fill => Cursor::Fill,
            Tool::Pick => Cursor::Pick,
            Tool::Zoom => Cursor::Zoom,
            Tool::Pencil => Cursor::Pencil,
            Tool::Airbrush => Cursor::Airbrush,
            Tool::Brush => Cursor::Precise,
            _ => Cursor::Cross,
        }
    }

    pub fn mouse_down(&mut self, x: i32, y: i32, btn: Btn, mods: Mods, clicks: i32) -> Option<Req> {
        self.mouse = (x, y);
        self.mods = mods;
        self.hover = (None, 0);
        // The other button cancels an operation in progress.
        if self.drag != Drag::None {
            self.cancel_drag();
            return None;
        }
        self.btn = btn;
        let left = btn == Btn::Left;
        if left {
            for b in [CapBtn::Close, CapBtn::Max, CapBtn::Min] {
                if self.cap_button(b).contains(x, y) {
                    self.drag = Drag::Caption(b);
                    return None;
                }
            }
        }
        if let Some((ex, ey)) = self.frame_edge(x, y) {
            return left.then_some(Req::SizeWindow(ex, ey));
        }
        let c = self.caption();
        if c.contains(x, y) {
            if x < c.x + 18 {
                return Some(if clicks >= 2 { Req::Cmd(id::EXIT) } else { Req::SystemMenu });
            }
            return Some(if !left {
                Req::SystemMenu
            } else if clicks >= 2 {
                Req::ToggleZoom
            } else {
                Req::MoveWindow
            });
        }
        if let Some(i) = self.menu_rects().iter().position(|r| r.contains(x, y)) {
            return left.then_some(Req::MenuBar(i));
        }
        let t = self.tools_rect();
        if t.contains(x, y) {
            return self.tools_down(x - t.x, y - t.y, clicks);
        }
        let k = self.colors_rect();
        if k.contains(x, y) {
            return self.colors_down(x - k.x, y - k.y, clicks);
        }
        if let Some((vert, part, grab)) = self.scroll_hit(x, y) {
            self.drag = Drag::Scroll { vert, part, grab };
            self.scroll_step(vert, part);
            return None;
        }
        if self.view().contains(x, y) {
            self.seen.1.clear();
            return self.canvas_down(x, y, clicks);
        }
        None
    }

    fn cancel_drag(&mut self) {
        let d = std::mem::replace(&mut self.drag, Drag::None);
        match d {
            Drag::Stroke => {
                if let Some(b) = self.undo.pop() {
                    self.doc = b;
                }
            }
            Drag::MoveSel(_) => {}
            Drag::Band if self.tool == Tool::Polygon => self.pending = Pending::None,
            _ => {}
        }
    }

    /// Tool box, in its own coordinates (shared by the docked and floating forms).
    pub fn tools_down(&mut self, x: i32, y: i32, clicks: i32) -> Option<Req> {
        if let Some(i) = tool_at(x, y) {
            self.tool_hint = Some(i);
            self.drag = Drag::ToolButton(i);
            return None;
        }
        let o = OPTIONS.inset(1, 1);
        if o.contains(x, y) {
            self.option_click(x - o.x, y - o.y, o.w, o.h);
            return None;
        }
        if OPTIONS.contains(x, y) {
            return None;
        }
        self.dock_drag(Panel::Tools, clicks)
    }

    fn dock_drag(&mut self, p: Panel, clicks: i32) -> Option<Req> {
        if clicks >= 2 {
            self.toggle_dock(p);
            return None;
        }
        Some(Req::TearOff(p))
    }

    pub fn toggle_dock(&mut self, p: Panel) {
        match p {
            Panel::Tools => self.tools_float = !self.tools_float,
            Panel::Colors => self.colors_float = !self.colors_float,
            _ => {}
        }
        self.clamp_scroll();
    }

    pub fn tools_up(&mut self, x: i32, y: i32) {
        if let Drag::ToolButton(i) = std::mem::replace(&mut self.drag, Drag::None) {
            if tool_at(x, y) == Some(i) {
                self.set_tool(TOOLS[i].0);
            }
        }
    }

    fn option_click(&mut self, x: i32, y: i32, w: i32, h: i32) {
        match self.tool {
            Tool::FreeSelect | Tool::Select | Tool::Text => self.opaque = y < h / 2,
            Tool::Eraser => self.eraser = (y / ((h + 1) / 4)).min(3) * 2 + 4,
            Tool::Zoom => {
                self.set_zoom(ZOOMS[(y / (h / 4)).min(3) as usize], None);
                self.tool = self.after_zoom();
            }
            Tool::Brush => self.brush = BRUSHES[((y * 4 / h).min(3) * 3 + (x * 3 / w).min(2)) as usize],
            Tool::Airbrush => {
                self.spray = if y > h / 2 {
                    24
                } else if x < w / 2 {
                    8
                } else {
                    16
                }
            }
            Tool::Line | Tool::Curve => self.line_width = ((y - 2).max(0) / ((h - 4) / 5)).min(4) + 1,
            Tool::Rect | Tool::Polygon | Tool::Ellipse | Tool::RoundRect => {
                (self.outline, self.filled) = match ((y - 2).max(0) / ((h - 4) / 3)).min(2) {
                    0 => (true, false),
                    1 => (true, true),
                    _ => (false, true),
                }
            }
            _ => {}
        }
    }

    /// Colour box, in its own coordinates.
    pub fn colors_down(&mut self, x: i32, y: i32, clicks: i32) -> Option<Req> {
        let i = swatch_at(x, y);
        let Some(i) = i else {
            if Rect::new(0, 9, 31, 32).contains(x, y) {
                return None;
            }
            return self.dock_drag(Panel::Colors, clicks);
        };
        let c = self.palette[i];
        if self.mods.ctrl {
            self.third = Some(c);
        } else if self.btn == Btn::Left {
            self.fg = c;
        } else {
            self.bg = c;
        }
        // Double-clicking a colour edits it, as in the original.
        (clicks >= 2 && self.btn == Btn::Left).then_some(Req::Cmd(id::EDIT_COLORS))
    }

    /// Stores an edited colour in the palette slot of the current foreground.
    pub fn replace_color(&mut self, c: u32) {
        if let Some(p) = self.palette.iter_mut().find(|p| **p == self.fg) {
            *p = c;
        }
        self.fg = c;
    }

    fn canvas_down(&mut self, x: i32, y: i32, clicks: i32) -> Option<Req> {
        let p = self.to_doc(x, y);
        let left = self.btn == Btn::Left;
        if let Some(t) = &self.text {
            let r = self.view_rect(t.rect);
            if left {
                if let Some(h) = Self::handle_at(r, x, y) {
                    self.drag = Drag::SizeText(h, t.rect);
                    return None;
                }
            }
            if r.contains(x, y) {
                if !left {
                    return Some(Req::ContextMenu(true));
                }
                let shift = self.mods.shift;
                self.text.as_mut().unwrap().click(p, shift);
                self.drag = Drag::SelectText;
                return None;
            }
            if r.inset(-3, -3).contains(x, y) {
                self.drag = Drag::MoveText((p.0 - t.rect.x, p.1 - t.rect.y));
                return None;
            }
            self.commit_text();
        }
        if let Some(s) = &self.sel {
            let r = self.view_rect(s.rect);
            if left {
                if let Some(h) = Self::handle_at(r, x, y) {
                    self.drag = Drag::SizeSel(h, s.rect);
                    return None;
                }
            }
            if r.contains(x, y) {
                if !left {
                    return Some(Req::ContextMenu(false));
                }
                let grab = (p.0 - s.rect.x, p.1 - s.rect.y);
                self.lift(self.mods.ctrl || self.mods.shift);
                self.drag = Drag::MoveSel(grab);
                return None;
            }
            self.drop_sel();
        } else if left && self.pending == Pending::None {
            if let Some(h @ (5 | 6 | 10)) = Self::handle_at(self.canvas_view(), x, y) {
                self.drag = Drag::SizeCanvas(h, self.doc.w, self.doc.h);
                return None;
            }
        }
        if !self.canvas_view().contains(x, y) && self.pending == Pending::None {
            return None;
        }
        (self.start, self.cur) = (p, p);
        match self.tool {
            Tool::Pencil | Tool::Brush | Tool::Eraser | Tool::Airbrush => {
                self.push_undo();
                self.drag = Drag::Stroke;
                self.stroke_to(p, p);
            }
            Tool::Fill => {
                self.push_undo();
                let c = self.inks().0;
                self.doc.flood(p.0, p.1, c);
            }
            Tool::Pick => self.drag = Drag::PickColor,
            Tool::Zoom => {
                let z = if self.zoom == 1 { self.last_zoom } else { 1 };
                self.set_zoom(z, Some(p));
                self.tool = self.after_zoom();
            }
            Tool::FreeSelect if left => self.drag = Drag::Lasso(vec![p]),
            Tool::Select | Tool::Text if left => self.drag = Drag::Band,
            Tool::Select | Tool::FreeSelect | Tool::Text => {}
            Tool::Curve => {
                if let Pending::Curve { p: c, bends } = &mut self.pending {
                    bend(c, p, *bends);
                }
                self.drag = Drag::Band;
            }
            Tool::Polygon => {
                if let Pending::Polygon(v) = &mut self.pending {
                    if clicks >= 2 {
                        self.finish();
                        return None;
                    }
                    let last = *v.last().unwrap();
                    v.push(p);
                    self.start = last;
                }
                self.drag = Drag::Band;
            }
            _ => self.drag = Drag::Band,
        }
        None
    }

    pub fn mouse_move(&mut self, x: i32, y: i32, mods: Mods) {
        self.font_hint = None;
        let moved = self.mouse != (x, y);
        self.mouse = (x, y);
        self.mods = mods;
        if moved {
            self.hover = (None, 0);
        }
        let p = self.to_doc(x, y);
        match self.drag.clone() {
            Drag::Stroke => {
                let q = if mods.shift && self.tool != Tool::Airbrush {
                    if (p.0 - self.start.0).abs() >= (p.1 - self.start.1).abs() {
                        (p.0, self.start.1)
                    } else {
                        (self.start.0, p.1)
                    }
                } else {
                    p
                };
                if q != self.cur || self.tool == Tool::Airbrush {
                    self.stroke_to(self.cur, q);
                    self.cur = q;
                }
            }
            Drag::Band => {
                self.cur = p;
                if matches!(self.tool, Tool::Select | Tool::Text) {
                    self.cur = (p.0.clamp(0, self.doc.w - 1), p.1.clamp(0, self.doc.h - 1));
                }
                match &mut self.pending {
                    Pending::Curve { p: c, bends } => bend(c, p, *bends),
                    Pending::Polygon(v) => {
                        let n = v.len();
                        let (a, line) = (v[n - 2], true);
                        let q = self.constrain(a, p, line);
                        if let Pending::Polygon(v) = &mut self.pending {
                            v[n - 1] = q;
                        }
                    }
                    Pending::None => {}
                }
            }
            Drag::Lasso(mut v) => {
                let q = (p.0.clamp(0, self.doc.w - 1), p.1.clamp(0, self.doc.h - 1));
                if v.last() != Some(&q) {
                    v.push(q);
                }
                self.cur = q;
                self.drag = Drag::Lasso(v);
            }
            Drag::MoveSel(g) => {
                if let Some(s) = &mut self.sel {
                    let to = (p.0 - g.0, p.1 - g.1);
                    if (s.rect.x, s.rect.y) != to {
                        (s.rect.x, s.rect.y) = to;
                        if mods.shift {
                            let s = s.clone();
                            Self::stamp(&mut self.doc, &s, self.opaque, self.bg);
                        }
                    }
                }
            }
            Drag::SizeSel(h, r0) => {
                self.cur = p;
                if let Some(s) = &mut self.sel {
                    if s.img.is_none() {
                        s.rect = size_rect(r0, h, p);
                    }
                }
            }
            Drag::MoveText(g) => {
                if let Some(t) = &mut self.text {
                    (t.rect.x, t.rect.y) = (p.0 - g.0, p.1 - g.1);
                }
            }
            Drag::SizeText(h, r0) => {
                if let Some(t) = &mut self.text {
                    t.resize(size_rect(r0, h, p));
                }
            }
            Drag::SelectText => {
                if let Some(t) = &mut self.text {
                    t.click(p, true);
                }
            }
            Drag::SizeCanvas(h, _, _) => {
                let w = if h != 6 { p.0.max(1) } else { self.doc.w };
                let hh = if h != 5 { p.1.max(1) } else { self.doc.h };
                self.drag = Drag::SizeCanvas(h, w, hh);
            }
            Drag::Scroll { vert, part: Part::Thumb, grab } => {
                let (track, thumb, max) = self.scroll_geometry(vert);
                let room = (track.1 - thumb.1).max(1);
                let pos = if vert { y } else { x } - grab - track.0;
                let v = (pos.clamp(0, room) as i64 * max as i64 / room as i64) as i32 / self.zoom * self.zoom;
                if vert {
                    self.scroll.1 = v
                } else {
                    self.scroll.0 = v
                }
                self.clamp_scroll();
            }
            _ => {}
        }
        self.note_status();
    }

    pub fn mouse_up(&mut self, x: i32, y: i32, mods: Mods) -> Option<Req> {
        self.mouse_move(x, y, mods);
        let t = self.tools_rect();
        let p = self.to_doc(x, y);
        match std::mem::replace(&mut self.drag, Drag::None) {
            d @ Drag::ToolButton(_) => {
                self.drag = d;
                self.tools_up(x - t.x, y - t.y);
            }
            Drag::Caption(b) if self.cap_button(b).contains(x, y) => {
                return Some(match b {
                    CapBtn::Min => Req::Minimize,
                    CapBtn::Max => Req::ToggleZoom,
                    CapBtn::Close => Req::Cmd(id::EXIT),
                });
            }
            Drag::PickColor => {
                if self.doc.inside(p.0, p.1) {
                    let c = self.doc.get(p.0, p.1);
                    if mods.ctrl {
                        self.third = Some(c);
                    } else if self.btn == Btn::Left {
                        self.fg = c;
                    } else {
                        self.bg = c;
                    }
                }
                self.tool = self.prev_tool;
            }
            Drag::Lasso(v) => self.end_lasso(v),
            Drag::Band => self.end_band(),
            Drag::SizeSel(h, r0) => {
                let r = size_rect(r0, h, p);
                if let Some(s) = &mut self.sel {
                    s.rect = r0;
                }
                if (r.w, r.h) != (r0.w, r0.h) {
                    self.transform(|b, _| b.stretched(r.w, r.h));
                    if let Some(s) = &mut self.sel {
                        s.rect = r;
                    }
                }
            }
            Drag::SizeCanvas(_, w, h) if (w, h) != (self.doc.w, self.doc.h) => {
                let mono = self.doc.mono;
                self.change_attributes(w, h, mono);
            }
            _ => {}
        }
        None
    }

    fn end_lasso(&mut self, v: Vec<Pt>) {
        let r = v.iter().fold(Rect::span(v[0], v[0]), |r, &p| r.union(&Rect::span(p, p)));
        if r.w < 2 || r.h < 2 {
            return;
        }
        let mut m = Bitmap::new(r.w, r.h, 0);
        fill_polygon(&v, |x, y| m.put(x - r.x, y - r.y, 1));
        for i in 0..v.len() {
            line_points(v[i], v[(i + 1) % v.len()], |x, y| m.put(x - r.x, y - r.y, 1));
        }
        self.sel = Some(Selection { rect: r, img: None, mask: Some(m) });
    }

    fn end_band(&mut self) {
        let (a, b) = (self.start, self.band_end());
        match self.tool {
            Tool::Select => {
                if a != b {
                    self.sel = Some(Selection { rect: Rect::span(a, b), img: None, mask: None });
                }
            }
            Tool::Text => {
                let face = (self.font_loader)(&self.font_spec);
                let mut r = Rect::span(a, b);
                if a == b {
                    r.w = 100.min(self.doc.w - r.x);
                }
                r.h = r.h.max(face.font.height());
                r.w = r.w.max(face.font.glyph('W').adv);
                self.text = Some(TextBox::new(r, face, self.font_spec.underline));
            }
            Tool::Curve => match &mut self.pending {
                Pending::None if a == b => {}
                Pending::None => {
                    // Straight until bent: control points sit on the ends.
                    self.pending = Pending::Curve { p: [a, a, b, b], bends: 0 };
                }
                Pending::Curve { bends: n @ 0, .. } => *n = 1,
                _ => self.finish(),
            },
            Tool::Polygon => match &mut self.pending {
                Pending::Polygon(v) => {
                    let (f, l) = (v[0], *v.last().unwrap());
                    if v.len() > 3 && (f.0 - l.0).abs() <= 2 && (f.1 - l.1).abs() <= 2 {
                        v.pop();
                        self.finish();
                    }
                }
                _ if a == b => {}
                _ => self.pending = Pending::Polygon(vec![a, b]),
            },
            Tool::Line | Tool::Rect | Tool::Ellipse | Tool::RoundRect => {
                self.push_undo();
                let mut d = std::mem::replace(&mut self.doc, Bitmap::new(1, 1, 0));
                self.draw_band(&mut d);
                self.doc = d;
            }
            _ => {}
        }
    }

    pub fn wheel(&mut self, dx: i32, dy: i32) {
        self.scroll = (self.scroll.0 - dx, self.scroll.1 - dy);
        self.clamp_scroll();
    }

    /// Called about 18 times a second, like the original's timer. True if a repaint is due.
    pub fn tick(&mut self) -> bool {
        self.hover.1 += 1;
        if let Some(t) = &mut self.text {
            if self.hover.1 % 10 == 0 {
                t.blink = !t.blink;
                return true;
            }
        }
        match self.drag {
            Drag::Stroke if self.tool == Tool::Airbrush => {
                self.spray_at(self.cur);
                true
            }
            Drag::Scroll { vert, part, .. } if part != Part::Thumb && self.hover.1 > 5 => {
                self.scroll_step(vert, part);
                true
            }
            Drag::None if self.hover.1 == 9 => {
                let t = self.tools_rect();
                self.hover.0 = tool_at(self.mouse.0 - t.x, self.mouse.1 - t.y).filter(|_| t.contains(self.mouse.0, self.mouse.1));
                if self.hover.0.is_some() {
                    self.tool_hint = self.hover.0;
                }
                self.hover.0.is_some()
            }
            _ => false,
        }
    }

    // ------------------------------------------------------------ scroll bars

    fn scroll_rect(&self, vert: bool) -> Option<Rect> {
        let (h, v) = self.bars();
        let w = self.view();
        match vert {
            true if v => Some(Rect::new(w.right(), w.y, SB, w.h)),
            false if h => Some(Rect::new(w.x, w.bottom(), w.w, SB)),
            _ => None,
        }
    }
    /// ((track start, length), (thumb start, length), max scroll).
    fn scroll_geometry(&self, vert: bool) -> ((i32, i32), (i32, i32), i32) {
        let r = self.scroll_rect(vert).unwrap_or_default();
        let (start, len) = if vert { (r.y + SB, r.h - 2 * SB) } else { (r.x + SB, r.w - 2 * SB) };
        let (max, page, pos) = if vert {
            (self.max_scroll().1, self.view().h, self.scroll.1)
        } else {
            (self.max_scroll().0, self.view().w, self.scroll.0)
        };
        let len = len.max(0);
        let thumb = (len as i64 * page as i64 / (max + page).max(1) as i64).max(8).min(len as i64) as i32;
        let at = start + ((len - thumb) as i64 * pos as i64 / max.max(1) as i64) as i32;
        ((start, len), (at, thumb), max)
    }
    fn scroll_hit(&self, x: i32, y: i32) -> Option<(bool, Part, i32)> {
        for vert in [false, true] {
            let Some(r) = self.scroll_rect(vert).filter(|r| r.contains(x, y)) else { continue };
            let (p, end) = if vert { (y, r.bottom()) } else { (x, r.right()) };
            let (track, thumb, _) = self.scroll_geometry(vert);
            let part = if p < track.0 {
                Part::Dec
            } else if p >= end - SB {
                Part::Inc
            } else if p < thumb.0 {
                Part::PageDec
            } else if p < thumb.0 + thumb.1 {
                Part::Thumb
            } else {
                Part::PageInc
            };
            return Some((vert, part, p - thumb.0));
        }
        None
    }
    fn scroll_step(&mut self, vert: bool, part: Part) {
        let v = self.view();
        let page = (if vert { v.h } else { v.w } * 7 / 8).max(self.zoom);
        let line = (8 * self.zoom).min(page);
        let d = match part {
            Part::Dec => -line,
            Part::Inc => line,
            Part::PageDec => -page,
            Part::PageInc => page,
            Part::Thumb => 0,
        } / self.zoom
            * self.zoom;
        if vert {
            self.scroll.1 += d
        } else {
            self.scroll.0 += d
        }
        self.clamp_scroll();
    }

    // -------------------------------------------------------------- keyboard

    /// Keys that are not menu shortcuts. Returns true if used.
    pub fn key(&mut self, k: Key, mods: Mods) -> bool {
        if let Some(t) = &mut self.text {
            if k == Key::Escape {
                self.commit_text();
                return true;
            }
            t.key(k, mods.shift, mods.ctrl, self.doc.h);
            return true;
        }
        match k {
            Key::Escape => {
                if self.drag != Drag::None {
                    self.cancel_drag();
                } else {
                    self.pending = Pending::None;
                    self.drop_sel();
                }
            }
            Key::Delete => self.clear_selection(),
            Key::Up => self.scroll_step(true, Part::Dec),
            Key::Down => self.scroll_step(true, Part::Inc),
            Key::Left => self.scroll_step(false, Part::Dec),
            Key::Right => self.scroll_step(false, Part::Inc),
            Key::PageUp => self.scroll_step(true, Part::PageDec),
            Key::PageDown => self.scroll_step(true, Part::PageInc),
            _ => return false,
        }
        true
    }

    /// Numeric keypad + and -: grow or shrink the nib, or a selection by a factor of two.
    pub fn resize_tool(&mut self, up: bool) {
        let d = if up { 1 } else { -1 };
        if let Some(s) = &self.sel {
            let (w, h) = if up { (s.rect.w * 2, s.rect.h * 2) } else { (s.rect.w / 2, s.rect.h / 2) };
            if w >= 1 && h >= 1 && w <= 4 * self.doc.w.max(64) && h <= 4 * self.doc.h.max(64) {
                self.transform(|b, _| b.stretched(w, h));
            }
            return;
        }
        match self.tool {
            Tool::Brush => self.brush.1 = (self.brush.1 + d).clamp(1, 50),
            Tool::Eraser => self.eraser = (self.eraser + d).clamp(1, 50),
            Tool::Airbrush => self.spray = (self.spray + 2 * d).clamp(4, 100),
            Tool::FreeSelect | Tool::Select | Tool::Fill | Tool::Pick | Tool::Zoom | Tool::Text | Tool::Pencil => {}
            _ => self.line_width = (self.line_width + d).clamp(1, 50),
        }
    }

    // --------------------------------------------------------- command state

    /// (enabled, checked) for a menu command.
    pub fn state(&self, cmd: u32) -> (bool, bool) {
        let has_sel = self.sel.is_some() || self.text.as_ref().is_some_and(|t| t.has_selection());
        let on = |c: bool| (true, c);
        match cmd {
            id::UNDO => (!self.undo.is_empty() || self.text.is_some() || self.pending != Pending::None, false),
            id::REPEAT => (!self.redo.is_empty(), false),
            id::CUT | id::COPY | id::CLEAR_SEL => (has_sel, false),
            id::COPY_TO => (self.sel.is_some(), false),
            id::PASTE => (self.can_paste, false),
            id::TOOL_BOX => on(self.show_tools),
            id::COLOR_BOX => on(self.show_colors),
            id::STATUS_BAR => on(self.show_status),
            id::TEXT_TOOLBAR => (self.text.is_some(), self.show_fonts),
            id::WALL_TILED | id::WALL_CENTERED => (self.path.is_some(), false),
            id::ZOOM_NORMAL => (self.zoom != 1, false),
            id::ZOOM_LARGE => (self.zoom != 4, false),
            id::SHOW_GRID => (self.zoom >= 4, self.show_grid),
            id::SHOW_THUMB => (self.zoom > 1, self.show_thumb && self.zoom > 1),
            id::CLEAR_IMAGE => (self.sel.is_none() && self.text.is_none(), false),
            id::DRAW_OPAQUE => on(self.opaque),
            id::SYS_RESTORE => (self.maximized, false),
            id::SYS_MAXIMIZE | id::SYS_MOVE | id::SYS_SIZE => (!self.maximized, false),
            57616..=57619 => (!self.recent.is_empty(), false),
            _ => (true, false),
        }
    }

    pub fn apply_state(&self, items: &mut [Item]) {
        for i in items {
            match i {
                Item::Cmd { id, enabled, checked, .. } => (*enabled, *checked) = self.state(*id),
                Item::Sub { items, .. } => self.apply_state(items),
                Item::Sep => {}
            }
        }
    }

    pub fn menus(&self) -> Vec<Vec<Item>> {
        let names: Vec<String> =
            self.recent.iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
        let mut m = menu::menu_bar(&names);
        m.iter_mut().for_each(|v| self.apply_state(v));
        m
    }

    /// Commands that need nothing from the platform. False if not handled here.
    pub fn run(&mut self, cmd: u32) -> bool {
        self.tool_hint = None;
        if !self.state(cmd).0 {
            return true;
        }
        match cmd {
            id::UNDO => self.undo(),
            id::REPEAT => self.redo(),
            id::CLEAR_SEL => self.clear_selection(),
            id::SELECT_ALL => self.select_all(),
            id::TOOL_BOX => self.show_tools = !self.show_tools,
            id::COLOR_BOX => self.show_colors = !self.show_colors,
            id::STATUS_BAR => self.show_status = !self.show_status,
            id::TEXT_TOOLBAR => self.show_fonts = !self.show_fonts,
            id::ZOOM_NORMAL => self.set_zoom(1, None),
            id::ZOOM_LARGE => self.set_zoom(4, None),
            id::SHOW_GRID => self.show_grid = !self.show_grid,
            id::SHOW_THUMB => self.show_thumb = !self.show_thumb,
            id::INVERT => self.invert(),
            id::CLEAR_IMAGE => self.clear_image(),
            id::DRAW_OPAQUE => self.opaque = !self.opaque,
            id::ESCAPE => {
                self.key(Key::Escape, Mods::default());
            }
            id::BIGGER => self.resize_tool(true),
            id::SMALLER => self.resize_tool(false),
            _ => return false,
        }
        self.clamp_scroll();
        true
    }

    // ------------------------------------------------------------- rendering

    pub fn render(&self) -> Surface {
        let mut s = Surface::new(self.w, self.h, FACE);
        if !self.maximized {
            s.raised_window(s.bounds());
        }
        self.draw_caption(&mut s);
        self.draw_menubar(&mut s);
        if self.tools_docked() {
            let r = self.tools_rect();
            let old = s.push_clip(r);
            self.draw_tools(&mut s, r.x, r.y);
            dock_line(&mut s, Rect::new(r.x, r.y, r.w, 2));
            s.set_clip(old);
        }
        if self.colors_docked() {
            let r = self.colors_rect();
            let old = s.push_clip(r);
            self.draw_colors(&mut s, r.x, r.y);
            dock_line(&mut s, Rect::new(r.x, r.y, r.w, 2));
            s.set_clip(old);
        }
        self.draw_canvas(&mut s);
        if self.show_status {
            self.draw_status(&mut s);
        }
        self.draw_tooltip(&mut s);
        s
    }

    fn draw_caption(&self, s: &mut Surface) {
        let c = self.caption();
        s.fill(c, if self.active { SEL } else { SHADOW });
        let ink = if self.active { SELTEXT } else { FACE };
        self.assets.app16.draw(s, c.x + 2, c.y + 1);
        let t = self.font.ellipsize(&self.title(), self.cap_button(CapBtn::Min).x - c.x - 24, true);
        self.font.draw(s, c.x + 20, c.y + 2, &t, ink, true);
        for b in [CapBtn::Min, CapBtn::Max, CapBtn::Close] {
            let r = self.cap_button(b);
            let down = self.drag == Drag::Caption(b) && r.contains(self.mouse.0, self.mouse.1);
            let g = match b {
                CapBtn::Min => Glyph::Min,
                CapBtn::Max if self.maximized => Glyph::Restore,
                CapBtn::Max => Glyph::Max,
                CapBtn::Close => Glyph::Close,
            };
            caption_button(s, r, g, down);
        }
    }

    fn draw_menubar(&self, s: &mut Surface) {
        for (i, (r, t)) in self.menu_rects().iter().zip(menu::TITLES).enumerate() {
            if r.right() > self.caption().right() {
                break;
            }
            let mut d = 0;
            match self.menu_hot {
                Some((h, true)) if h == i => {
                    s.edge(*r, SHADOW, HILIGHT);
                    d = 1;
                }
                Some((h, false)) if h == i => s.edge(*r, HILIGHT, SHADOW),
                _ => {}
            }
            self.font.draw_label(s, r.x + 6 + d, r.y + 2 + d, t, if self.active { TEXT } else { SHADOW });
        }
    }

    /// Tool buttons and the options box, with their top-left corner at (ox, oy).
    pub fn draw_tools(&self, s: &mut Surface, ox: i32, oy: i32) {
        let m = (self.mouse.0 - self.tools_rect().x, self.mouse.1 - self.tools_rect().y);
        for (i, tool) in TOOLS.iter().enumerate() {
            let r = tool_rect(i).offset(ox, oy);
            let pushed = matches!(self.drag, Drag::ToolButton(k) if k == i && (self.tools_float || tool_at(m.0, m.1) == Some(i)));
            let on = self.tool == tool.0;
            let mut d = 0;
            if pushed || on {
                if on && !pushed {
                    s.dither(r, HILIGHT, FACE);
                } else {
                    s.fill(r, FACE);
                }
                s.edge(r, DKSHADOW, HILIGHT);
                s.hline(r.x + 1, r.y + 1, r.w - 3, SHADOW);
                s.vline(r.x + 1, r.y + 1, r.h - 3, SHADOW);
                s.hline(r.x + 1, r.bottom() - 2, r.w - 2, FACE);
                s.vline(r.right() - 2, r.y + 1, r.h - 2, FACE);
                d = 1;
            } else {
                s.button(r, false);
            }
            self.assets.tools.draw_part(s, Rect::new(i as i32 * 16, 0, 16, 16), r.x + 4 + d, r.y + 4 + d);
        }
        let o = OPTIONS.offset(ox, oy);
        s.thin_sunken(o);
        let old = s.push_clip(o.inset(1, 1));
        self.draw_options(s, o.inset(1, 1));
        s.set_clip(old);
    }

    fn draw_options(&self, s: &mut Surface, r: Rect) {
        let sel_ink = |on: bool| if on { SELTEXT } else { TEXT };
        match self.tool {
            Tool::FreeSelect | Tool::Select | Tool::Text => {
                let x = r.x + (r.w - 37) / 2;
                let y = r.y + (r.h / 2 - 23) / 2;
                for i in 0..2 {
                    let yy = y + i * (r.h / 2);
                    if self.opaque == (i == 0) {
                        s.fill(Rect::new(x - 3, yy - 3, 43, 29), SEL);
                    }
                    self.assets.modes.draw_part(s, Rect::new(i * 36, 0, 36, 23), x, yy);
                }
            }
            Tool::Eraser => {
                let cell = (r.h + 1) / 4;
                for i in 0..4 {
                    let n = 4 + 2 * i;
                    let y = r.y + i * cell;
                    let on = self.eraser == n;
                    if on {
                        s.fill(Rect::new(r.x + (r.w - 13) / 2, y + (cell - 14) / 2, 14, 14), SEL);
                    }
                    s.fill(Rect::new(r.x + (r.w + 1 - n) / 2, y + (cell - n) / 2, n, n), sel_ink(on));
                }
            }
            Tool::Pick => {
                if self.drag == Drag::PickColor {
                    let p = self.to_doc(self.mouse.0, self.mouse.1);
                    if self.doc.inside(p.0, p.1) {
                        s.fill(r, self.doc.get(p.0, p.1));
                    }
                }
            }
            Tool::Zoom => {
                let cell = r.h / 4;
                let x = r.x + (r.w - 23) / 2;
                for i in 0..4 {
                    let y = r.y + i * cell + 4;
                    let on = self.zoom == ZOOMS[i as usize];
                    if on {
                        s.fill(Rect::new(x - 8, y - 2, 39, 13), SEL);
                    }
                    self.assets.zooms.draw_mono(s, Rect::new(i * 23, 0, 23, 9), x, y, sel_ink(on));
                }
            }
            Tool::Brush => {
                for (i, b) in BRUSHES.iter().enumerate() {
                    let (cx, cy) = (r.x + 6 + 13 * (i as i32 % 3), r.y + 8 + 16 * (i as i32 / 3));
                    let on = self.brush == *b;
                    if on {
                        s.fill(Rect::new(cx - 2, cy - 6, 5, 12), SEL);
                    }
                    for p in nib_offsets(b.0, b.1) {
                        s.put(cx + p.0, cy + p.1 - (b.1 & 1), sel_ink(on));
                    }
                }
            }
            Tool::Airbrush => {
                let (cx, cy) = (r.x + (r.w / 2 - 24) / 2, r.y + (r.h / 2 - 24) / 2);
                // Each picture's cell: the small splatter gets the narrowest one.
                for (i, size, x, y, left, w) in [
                    (0, 8, cx, cy, r.x, 17),
                    (1, 16, cx + r.w / 2, cy, r.x + 17, 22),
                    (2, 24, r.x + (r.w - 24) / 2, cy + r.h / 2, r.x + (r.w - 24) / 2, 24),
                ] {
                    let on = self.spray == size;
                    let cell = Rect::new(i * 24, 0, 24, 24);
                    if on {
                        s.fill(Rect::new(left, y, w, 24), SEL);
                    }
                    self.assets.sprays.draw_mono(s, cell, x, y, sel_ink(on));
                }
            }
            Tool::Line | Tool::Curve => {
                let cell = (r.h - 4) / 5;
                for i in 0..5 {
                    let on = self.line_width == i + 1;
                    let y = r.y + i * cell;
                    if on {
                        s.fill(Rect::new(r.x + 2, y + 3, r.w - 4, cell - 2), SEL);
                    }
                    s.fill(Rect::new(r.x + 6, y + 2 + (cell - i - 1) / 2, r.w - 12, i + 1), sel_ink(on));
                }
            }
            Tool::Rect | Tool::Polygon | Tool::Ellipse | Tool::RoundRect => {
                let cell = (r.h - 4) / 3;
                let ih = cell - cell / 2;
                let pad = (cell - ih) / 2;
                for i in 0..3 {
                    let y = r.y + i * cell;
                    let on = [self.outline && !self.filled, self.outline && self.filled, !self.outline][i as usize];
                    if on {
                        s.fill(Rect::new(r.x + 2, y + 3, r.w - 4, cell - 2), SEL);
                    }
                    let b = Rect::new(r.x + 6, y + pad + 2, r.w - 12, ih);
                    if i > 0 {
                        s.fill(b, SHADOW);
                    }
                    if i < 2 {
                        s.frame(b, sel_ink(on));
                    }
                }
            }
            _ => {}
        }
    }

    /// Current-colour box and palette with the bar's top-left corner at (ox, oy).
    pub fn draw_colors(&self, s: &mut Surface, ox: i32, oy: i32) {
        let mono = self.doc.mono;
        let paint = |s: &mut Surface, r: Rect, c: u32| {
            if mono {
                for y in r.y..r.bottom() {
                    for x in r.x..r.right() {
                        s.put(x, y, dither_mono(c, x, y));
                    }
                }
            } else {
                s.fill(r, c);
            }
        };
        let b = Rect::new(ox, oy + 9, 31, 32);
        s.sunken(b);
        match self.third {
            Some(c) => paint(s, b.inset(2, 2), c),
            None => s.dither(b.inset(2, 2), HILIGHT, FACE),
        }
        for (d, c) in [(12, self.bg), (5, self.fg)] {
            let r = Rect::new(ox - 1 + d, oy + 9 + d, 15, 15);
            s.fill(r, FACE);
            s.edge(r, HILIGHT, SHADOW);
            paint(s, r.inset(2, 2), c);
        }
        for (i, &c) in self.palette.iter().enumerate() {
            let r = swatch_rect(i).offset(ox, oy);
            s.sunken(r);
            paint(s, r.inset(2, 2), c);
        }
    }

    fn draw_canvas(&self, s: &mut Surface) {
        let f = self.canvas_frame();
        if f.w < 5 || f.h < 5 {
            return;
        }
        s.sunken(f);
        s.fill(f.inset(2, 2), APPWORK);
        let v = self.view();
        let old = s.push_clip(v);
        let bm = self.composite();
        let (o, z) = (self.origin(), self.zoom);
        let r = self.canvas_view().intersect(&v);
        for y in r.y..r.bottom() {
            let row = ((y - o.1) / z * bm.w) as usize;
            for x in r.x..r.right() {
                s.px[(y * s.w + x) as usize] = bm.px[row + ((x - o.0) / z) as usize];
            }
        }
        if self.show_grid && z >= 4 {
            for y in r.y..=r.bottom() {
                for x in r.x..=r.right() {
                    if ((x - o.0) % z == 0 || (y - o.1) % z == 0) && x <= o.0 + bm.w * z && y <= o.1 + bm.h * z {
                        s.put(x, y, if (x - o.0 + y - o.1) & 1 == 0 { FACE } else { SHADOW });
                    }
                }
            }
        }
        self.draw_overlays(s);
        s.set_clip(old);
        for vert in [false, true] {
            if let Some(r) = self.scroll_rect(vert) {
                self.draw_scrollbar(s, r, vert);
            }
        }
        if let (true, true) = self.bars() {
            s.fill(Rect::new(v.right(), v.bottom(), SB, SB), FACE);
        }
    }

    fn draw_overlays(&self, s: &mut Surface) {
        if let Some(t) = &self.text {
            let r = self.view_rect(t.rect).inset(-3, -3);
            tracker(s, r, true);
            for (p, n) in t.selection_rects() {
                let q = self.view_rect(Rect::new(p.0, p.1, n, t.line_height()));
                for y in q.y..q.bottom() {
                    for x in q.x..q.right() {
                        s.xor(x, y);
                    }
                }
            }
            if t.blink && !t.has_selection() {
                let c = t.caret_pos();
                let q = self.view_rect(Rect::new(c.0, c.1, 1, t.line_height()));
                for y in q.y..q.bottom() {
                    s.xor(q.x, y);
                }
            }
        }
        if let Some(sel) = &self.sel {
            let rect = match self.drag {
                Drag::SizeSel(h, r0) if sel.img.is_some() => size_rect(r0, h, self.cur),
                _ => sel.rect,
            };
            tracker(s, self.view_rect(rect).inset(-3, -3), !matches!(self.drag, Drag::MoveSel(_)));
            return;
        }
        match &self.drag {
            Drag::Band if matches!(self.tool, Tool::Select | Tool::Text) => {
                tracker(s, self.view_rect(Rect::span(self.start, self.cur)).inset(-3, -3), false);
            }
            Drag::Lasso(v) => {
                let half = self.zoom / 2;
                let q: Vec<Pt> = v.iter().map(|&p| self.to_view(p)).collect();
                for w in q.windows(2) {
                    let mut first = true;
                    line_points(w[0], w[1], |x, y| {
                        if !std::mem::take(&mut first) || w[0] == q[0] {
                            s.xor(x + half, y + half);
                        }
                    });
                }
            }
            Drag::SizeCanvas(_, w, h) => {
                let r = self.view_rect(Rect::new(0, 0, *w, *h));
                s.set_clip(self.view());
                s.focus_rect(r.inset(-1, -1));
            }
            _ => {}
        }
        // Resize handles: only right, bottom and corner are live.
        let o = self.canvas_view().inset(-3, -3);
        for (i, h) in handles(o).into_iter().enumerate() {
            handle(s, h, matches!(HANDLE_IDS[i], 5 | 6 | 10));
        }
        let (mx, my) = self.mouse;
        if self.tool == Tool::Eraser && self.canvas_view().intersect(&self.view()).contains(mx, my) && self.menu_hot.is_none() {
            let p = self.to_doc(mx, my);
            let e = self.eraser;
            let r = self.view_rect(Rect::new(p.0 - e / 2, p.1 - e / 2, e, e));
            s.fill(r, self.bg);
            s.frame(r, if luma(self.bg) < 64 { 0xFFFFFF } else { 0 });
        }
    }

    fn draw_scrollbar(&self, s: &mut Surface, r: Rect, vert: bool) {
        let held = match self.drag {
            Drag::Scroll { vert: v, part, .. } if v == vert => Some(part),
            _ => None,
        };
        let (_, thumb, _) = self.scroll_geometry(vert);
        draw_scrollbar(s, r, vert, thumb, held == Some(Part::Dec), held == Some(Part::Inc));
    }

    /// The status bar keeps showing the last position and size.
    fn note_status(&mut self) {
        let (_, pos, size) = self.status_texts();
        self.seen = (pos, size);
    }
    fn status_texts(&self) -> (String, String, String) {
        let font = self.font_hint.map(|i| FONT_HINTS[i]);
        let tool = self.tool_hint.map_or(DEFAULT_HINT, |i| TOOLS[i].2);
        let hint = self.hint.as_deref().or(font).unwrap_or(tool).to_string();
        let (x, y) = self.mouse;
        let p = self.to_doc(x, y);
        let dragging = !matches!(self.drag, Drag::None | Drag::ToolButton(_) | Drag::Caption(_) | Drag::Scroll { .. });
        let over = self.view().contains(x, y) && self.doc.inside(p.0, p.1);
        let pos = if (over || dragging) && self.menu_hot.is_none() { format!("{},{}", p.0, p.1) } else { self.seen.0.clone() };
        let by = |r: Rect| format!("{}x{}", r.w, r.h);
        let size = match &self.drag {
            Drag::Band if !matches!(self.tool, Tool::Select | Tool::Text) => {
                let e = self.band_end();
                format!("{}x{}", e.0 - self.start.0, e.1 - self.start.1)
            }
            Drag::Band => by(Rect::span(self.start, self.cur)),
            Drag::Lasso(v) => by(v.iter().fold(Rect::default(), |r, &p| r.union(&Rect::span(p, p)))),
            Drag::SizeSel(h, r) => by(size_rect(*r, *h, self.cur)),
            Drag::SizeCanvas(_, w, h) => format!("{w}x{h}"),
            Drag::SizeText(..) => self.text.as_ref().map_or(String::new(), |t| by(t.rect)),
            _ => self.seen.1.clone(),
        };
        (hint, pos, size)
    }

    fn draw_status(&self, s: &mut Surface) {
        let r = self.status_rect();
        s.fill(r, FACE);
        dock_line(s, Rect::new(r.x, r.y, r.w, 2));
        let right = if self.maximized { r.right() } else { r.right() - 18 };
        let y = r.bottom() - 22;
        let size = Rect::new(right - 117, y, 117, 21);
        let pos = Rect::new(size.x - 119, y, 117, 21);
        // The message pane never gets narrower than this; the others slide out of view.
        let main = Rect::new(r.x, y, (pos.x - 2 - r.x).max(166), 21);
        let pos = Rect::new(main.right() + 2, y, 117, 21);
        let size = Rect::new(pos.right() + 2, y, 117, 21);
        let whole = s.push_clip(Rect::new(r.x, r.y, r.w, r.h));
        let (a, b, c) = self.status_texts();
        for (p, t) in [(main, a), (pos, b), (size, c)] {
            // Panes running off the edge are cut there.
            let p = Rect::new(p.x, p.y, p.w.min(r.right() - p.x), p.h);
            if p.w <= 4 {
                continue;
            }
            s.thin_sunken(p);
            let old = s.push_clip(p.inset(1, 1));
            self.font.draw(s, p.x + 2, p.y + 4, &t, TEXT, false);
            s.set_clip(old);
        }
        s.set_clip(whole);
        if !self.maximized {
            for k in 0..3 {
                for j in 0..=(12 - 4 * k) {
                    let (gx, gy) = (r.right() - 1 - j, r.bottom() - 1 - (12 - 4 * k - j));
                    s.put(gx, gy, HILIGHT);
                    if j > 0 {
                        s.put(gx + 1, gy, SHADOW);
                    }
                    if j > 1 {
                        s.put(gx + 2, gy, SHADOW);
                    }
                }
            }
        }
    }

    fn draw_tooltip(&self, s: &mut Surface) {
        let Some(i) = self.hover.0 else { return };
        let t = TOOLS[i].1;
        let r = Rect::new(self.mouse.0, self.mouse.1 + 20, self.font.width(t, false) + 7, 18);
        let r = Rect { x: r.x.min(self.w - r.w), y: r.y.min(self.h - r.h), ..r };
        s.fill(r, INFOBK);
        s.frame(r, 0);
        self.font.draw(s, r.x + 4, r.y + 2, t, TEXT, false);
    }

    // ------------------------------------------------------- floating panels

    pub fn panel_visible(&self, p: Panel) -> bool {
        match p {
            Panel::Tools => self.show_tools && self.tools_float,
            Panel::Colors => self.show_colors && self.colors_float,
            Panel::Fonts => self.text.is_some() && self.show_fonts,
            Panel::Thumb => self.show_thumb && self.zoom > 1,
        }
    }
    pub fn panel_title(p: Panel) -> &'static str {
        match p {
            Panel::Tools => "Tools",
            Panel::Colors => "Colors",
            Panel::Fonts => "Fonts",
            Panel::Thumb => "Thumbnail",
        }
    }
    /// Whole window size, including the thin caption.
    pub fn panel_size(p: Panel) -> (i32, i32) {
        match p {
            Panel::Tools => (TOOLS_W + 6, 274 + 22),
            Panel::Colors => (259 + 6, 50 + 22),
            Panel::Fonts => (366, 51),
            Panel::Thumb => (120, 120),
        }
    }
    /// Frame thickness: the thumbnail has a sizing border.
    fn panel_frame(p: Panel) -> i32 {
        if p == Panel::Thumb { 4 } else { 3 }
    }
    pub fn panel_close(p: Panel) -> Rect {
        let b = Self::panel_frame(p);
        Rect::new(Self::panel_size(p).0 - b - 13, b + 2, 11, 11)
    }
    /// Top-left corner of a panel's contents.
    pub fn panel_origin(p: Panel) -> Pt {
        let b = Self::panel_frame(p);
        (b, b + 16)
    }

    pub fn render_panel(&self, p: Panel) -> Surface {
        let (w, h) = Self::panel_size(p);
        let mut s = Surface::new(w, h, FACE);
        s.raised_window(s.bounds());
        // Tool windows never take the focus, so their captions stay grey.
        let b = Self::panel_frame(p);
        s.fill(Rect::new(b, b, w - 2 * b, 15), SHADOW);
        self.font.draw(&mut s, b + 2, b + 1, Self::panel_title(p), FACE, false);
        caption_button(&mut s, Self::panel_close(p), Glyph::SmallClose, false);
        let (ox, oy) = Self::panel_origin(p);
        let body = Rect::new(ox, oy, w - 2 * b, h - oy - b);
        let old = s.push_clip(body);
        match p {
            Panel::Tools => self.draw_tools(&mut s, ox, oy),
            Panel::Colors => self.draw_colors(&mut s, ox + 2, oy),
            Panel::Fonts => self.draw_fonts(&mut s, ox, oy),
            Panel::Thumb => {
                // A small picture view of its own, starting where the main one does.
                let bm = self.composite();
                let (gap, inner) = (3, body.inset(2, 2));
                s.sunken(body);
                s.fill(inner, FACE);
                s.set_clip(inner);
                let (sx, sy) = (self.scroll.0 / self.zoom, self.scroll.1 / self.zoom);
                let (sx, sy) = (sx.min((bm.w + 2 * gap - inner.w).max(0)), sy.min((bm.h + 2 * gap - inner.h).max(0)));
                for y in 0..bm.h.min(inner.h + sy) {
                    for x in 0..bm.w.min(inner.w + sx) {
                        s.put(inner.x + gap + x - sx, inner.y + gap + y - sy, bm.get(x, y));
                    }
                }
            }
        }
        s.set_clip(old);
        s
    }

    fn draw_fonts(&self, s: &mut Surface, ox: i32, oy: i32) {
        let size = self.font_spec.size.to_string();
        for (i, t) in [self.font_spec.name.as_str(), &size].into_iter().enumerate() {
            let r = COMBOS[i].offset(ox, oy);
            s.sunken(r);
            s.fill(r.inset(2, 2), WINDOW);
            let b = Rect::new(r.right() - 18, r.y + 2, 16, r.h - 4);
            s.button(b, false);
            s.glyph(b.x + 4, b.y + 6, &DOWN, 0);
            // The name field leaves room for the TrueType symbol.
            let tx = if i == 0 { 24 } else { 6 };
            let old = s.push_clip(Rect::new(r.x + 2, r.y, r.w - 20, r.h));
            self.font.draw(s, r.x + tx, r.y + 3, t, TEXT, false);
            s.set_clip(old);
        }
        let on = [self.font_spec.bold, self.font_spec.italic, self.font_spec.underline, self.font_spec.smooth];
        for (i, on) in on.into_iter().enumerate() {
            let r = font_button(i).offset(ox, oy);
            let d = on as i32;
            if on {
                s.dither(r, HILIGHT, FACE);
                s.edge(r, SHADOW, HILIGHT);
            } else {
                s.fill(r, FACE);
                s.edge(r, HILIGHT, DKSHADOW);
                s.edge(r.inset(1, 1), FACE, SHADOW);
            }
            for y in 0..15 {
                for x in 0..16 {
                    let Some(c) = self.assets.textbar.get(i as i32 * 16 + x, y).filter(|&c| c != 0xC0C0C0) else { continue };
                    let (px, py) = (r.x + 3 + d + x, r.y + 3 + d + y);
                    s.put(px, py, c);
                }
            }
        }
    }

    /// Pointer movement over a floating panel, so pressed buttons follow it.
    pub fn panel_move(&mut self, p: Panel, x: i32, y: i32) {
        if p == Panel::Tools {
            let t = self.tools_rect();
            self.mouse = (t.x + x, t.y + y);
        }
        self.font_hint = (0..4).find(|&i| p == Panel::Fonts && font_button(i).contains(x, y));
    }

    /// Click in a floating panel, in panel body coordinates.
    pub fn panel_down(&mut self, p: Panel, x: i32, y: i32, btn: Btn, mods: Mods, clicks: i32) -> Option<Req> {
        self.btn = btn;
        self.mods = mods;
        match p {
            Panel::Tools => {
                if let Some(Req::TearOff(_)) = self.tools_down(x, y, clicks) {
                    return None;
                }
            }
            Panel::Colors => {
                let r = self.colors_down(x - 2, y, clicks);
                return r.filter(|r| matches!(r, Req::Cmd(_)));
            }
            Panel::Fonts => {
                if let Some(i) = COMBOS.iter().position(|r| r.contains(x, y)) {
                    return Some(Req::Combo(i, COMBOS[i]));
                }
                let mut f = self.font_spec.clone();
                match (0..4).find(|&i| font_button(i).contains(x, y)) {
                    Some(0) => f.bold = !f.bold,
                    Some(1) => f.italic = !f.italic,
                    Some(2) => f.underline = !f.underline,
                    Some(3) => f.smooth = !f.smooth,
                    _ => return None,
                }
                self.set_font(f);
            }
            Panel::Thumb => {}
        }
        None
    }

    pub fn panel_up(&mut self, p: Panel, x: i32, y: i32) {
        if p == Panel::Tools {
            self.tools_up(x, y);
        }
    }

    pub fn close_panel(&mut self, p: Panel) {
        match p {
            Panel::Tools => self.show_tools = false,
            Panel::Colors => self.show_colors = false,
            Panel::Fonts => self.show_fonts = false,
            Panel::Thumb => self.show_thumb = false,
        }
    }
    pub fn combo_items(&self, which: usize) -> (Vec<String>, usize) {
        if which == 0 {
            let i = self.font_names.iter().position(|n| *n == self.font_spec.name).unwrap_or(0);
            (self.font_names.clone(), i)
        } else {
            let sizes = [8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 26, 28, 36, 48, 72];
            let i = sizes.iter().position(|n| *n == self.font_spec.size).unwrap_or(4);
            (sizes.iter().map(|s| s.to_string()).collect(), i)
        }
    }
    pub fn combo_choose(&mut self, which: usize, item: &str) {
        let mut f = self.font_spec.clone();
        if which == 0 {
            f.name = item.to_string();
        } else if let Ok(n) = item.parse() {
            f.size = n;
        }
        self.set_font(f);
    }
}

fn bend(c: &mut [Pt; 4], p: Pt, bends: u8) {
    // First pull moves both control points, the second only the far one.
    if bends == 0 {
        c[1] = p;
        c[2] = p;
    } else {
        c[2] = p;
    }
}

fn size_rect(r: Rect, h: u8, p: Pt) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (r.x, r.y, r.right() - 1, r.bottom() - 1);
    if matches!(h, 4 | 7 | 9) {
        x0 = p.0.min(x1);
    }
    if matches!(h, 5 | 8 | 10) {
        x1 = p.0.max(x0);
    }
    if matches!(h, 3 | 7 | 8) {
        y0 = p.1.min(y1);
    }
    if matches!(h, 6 | 9 | 10) {
        y1 = p.1.max(y0);
    }
    Rect::span((x0, y0), (x1, y1))
}

/// 3 top, 4 left, 5 right, 6 bottom, 7 top-left, 8 top-right, 9 bottom-left, 10 bottom-right.
const HANDLE_IDS: [u8; 8] = [7, 3, 8, 5, 10, 6, 9, 4];

/// The eight 3x3 grab handles of an outer rectangle, clockwise from top-left.
fn handles(o: Rect) -> [Rect; 8] {
    let (mx, my) = (o.x + (o.w + 1) / 2 - 1, o.y + (o.h + 1) / 2 - 1);
    let (rx, by) = (o.right() - 3, o.bottom() - 3);
    [(o.x, o.y), (mx, o.y), (rx, o.y), (rx, my), (rx, by), (mx, by), (o.x, by), (o.x, my)].map(|p| Rect::new(p.0, p.1, 3, 3))
}

fn handle(s: &mut Surface, r: Rect, live: bool) {
    s.fill(r, if live { SEL } else { WINDOW });
    s.hline(r.x, r.y, 3, SEL);
    s.vline(r.x, r.y, 3, SEL);
}

/// Dashed border (4 on, 4 off) with optional grab handles.
fn tracker(s: &mut Surface, o: Rect, grips: bool) {
    let m = o.inset(1, 1);
    let mut dash = |x: i32, y: i32| s.put(x, y, if (x >> 2 ^ y >> 2) & 1 == 0 { SEL } else { WINDOW });
    for x in m.x..m.right() {
        dash(x, m.y);
        dash(x, m.bottom() - 1);
    }
    for y in m.y..m.bottom() {
        dash(m.x, y);
        dash(m.right() - 1, y);
    }
    if grips {
        for h in handles(o) {
            handle(s, h, true);
        }
    }
}

fn dock_line(s: &mut Surface, r: Rect) {
    s.hline(r.x, r.y, r.w, SHADOW);
    s.hline(r.x, r.y + 1, r.w, HILIGHT);
}

/// Options box under the tool buttons, in tool box coordinates.
const OPTIONS: Rect = Rect::new(8, 203, 41, 66);

fn tool_rect(i: usize) -> Rect {
    Rect::new(4 + (i as i32 % 2) * 25, (i as i32 / 2) * 25, 25, 25)
}
fn tool_at(x: i32, y: i32) -> Option<usize> {
    (0..16).find(|&i| tool_rect(i).contains(x, y))
}
fn swatch_rect(i: usize) -> Rect {
    Rect::new(31 + (i as i32 % 14) * 16, 9 + (i as i32 / 14) * 16, 16, 16)
}
fn swatch_at(x: i32, y: i32) -> Option<usize> {
    (0..28).find(|&i| swatch_rect(i).contains(x, y))
}

const FONT_HINTS: [&str; 4] = [
    "Makes the text bold.",
    "Makes the text italic.",
    "Underlines the text.",
    "Smooth text. Turn it off for the old pixel look.",
];
const COMBOS: [Rect; 2] = [Rect::new(5, 5, 164, 20), Rect::new(178, 5, 72, 21)];
fn font_button(i: usize) -> Rect {
    Rect::new(261 + i as i32 * 23, 3, 23, 22)
}

pub const DOWN: [&str; 4] = ["#######", ".#####.", "..###..", "...#..."];
const UP: [&str; 4] = ["...#...", "..###..", ".#####.", "#######"];
const LEFT: [&str; 7] = ["...#", "..##", ".###", "####", ".###", "..##", "...#"];
const RIGHT: [&str; 7] = ["#...", "##..", "###.", "####", "###.", "##..", "#..."];

pub fn draw_scrollbar(s: &mut Surface, r: Rect, vert: bool, thumb: (i32, i32), dec: bool, inc: bool) {
    s.dither(r, HILIGHT, FACE);
    let (a, b, t) = if vert {
        (Rect::new(r.x, r.y, r.w, SB), Rect::new(r.x, r.bottom() - SB, r.w, SB), Rect::new(r.x, thumb.0, r.w, thumb.1))
    } else {
        (Rect::new(r.x, r.y, SB, r.h), Rect::new(r.right() - SB, r.y, SB, r.h), Rect::new(thumb.0, r.y, thumb.1, r.h))
    };
    for (q, down, first) in [(a, dec, true), (b, inc, false)] {
        scroll_button(s, q, down);
        let d = down as i32;
        match (vert, first) {
            (true, true) => s.glyph(q.x + 4 + d, q.y + 6 + d, &UP, 0),
            (true, false) => s.glyph(q.x + 4 + d, q.y + 6 + d, &DOWN, 0),
            (false, true) => s.glyph(q.x + 5 + d, q.y + 4 + d, &LEFT, 0),
            (false, false) => s.glyph(q.x + 6 + d, q.y + 4 + d, &RIGHT, 0),
        }
    }
    if t.w > 0 && t.h > 0 {
        scroll_button(s, t, false);
    }
}

fn scroll_button(s: &mut Surface, r: Rect, down: bool) {
    s.fill(r, FACE);
    if down {
        s.frame(r, SHADOW);
    } else {
        s.edge(r, LIGHT, DKSHADOW);
        s.edge(r.inset(1, 1), HILIGHT, SHADOW);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Glyph {
    Min,
    Max,
    Restore,
    Close,
    Help,
    SmallClose,
}

pub fn caption_button(s: &mut Surface, r: Rect, g: Glyph, down: bool) {
    s.button(r, down);
    let d = down as i32;
    let (x, y) = (r.x + d, r.y + d);
    match g {
        Glyph::Min => s.fill(Rect::new(x + 4, y + 9, 6, 2), 0),
        Glyph::Max => {
            s.frame(Rect::new(x + 3, y + 2, 9, 9), 0);
            s.hline(x + 3, y + 3, 9, 0);
        }
        Glyph::Restore => {
            s.frame(Rect::new(x + 5, y + 2, 6, 6), 0);
            s.hline(x + 5, y + 3, 6, 0);
            s.fill(Rect::new(x + 3, y + 5, 6, 6), FACE);
            s.frame(Rect::new(x + 3, y + 5, 6, 6), 0);
            s.hline(x + 3, y + 6, 6, 0);
        }
        Glyph::Close => {
            s.glyph(x + 4, y + 3, &["##....##", ".##..##.", "..####..", "...##...", "..####..", ".##..##.", "##....##"], 0)
        }
        Glyph::Help => {
            s.glyph(x + 5, y + 2, &[".####.", "##..##", "##..##", "...##.", "..##..", "..##..", "......", "..##..", "..##.."], 0)
        }
        Glyph::SmallClose => s.glyph(x + 2, y + 3, &["##..##", ".####.", "..##..", ".####.", "##..##"], 0),
    }
}
