//! Typing through the Mac's text input system: every keyboard layout, accents
//! made with two keys or by holding one, and input methods such as Pinyin.

use super::window::{Win, ns_rect};
use super::{Host, event::Ev, event::What};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, Sel};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::*;
use oxidepaint::surface::Rect;
use std::cell::RefCell;

#[derive(Clone, Debug)]
pub enum Input {
    /// Text, and the characters it takes the place of if not the selected ones.
    Insert(String, Option<(usize, usize)>),
    /// Unfinished text and the caret in it.
    Compose(String, usize),
    Unmark,
    /// The key means something other than text.
    Command,
}

/// What the system may ask about the text box. Positions are in UTF-16 units.
#[derive(Default)]
struct State {
    text: Vec<u16>,
    selected: (usize, usize),
    marked: Option<(usize, usize)>,
    caret: NSRect,
}

thread_local! {
    static INPUT: RefCell<Vec<Input>> = const { RefCell::new(vec![]) };
    static STATE: RefCell<State> = RefCell::default();
}

const NOWHERE: NSRange = NSRange { location: NSNotFound as usize, length: 0 };

fn range(r: (usize, usize)) -> NSRange {
    NSRange { location: r.0, length: r.1 - r.0 }
}

fn plain(s: &AnyObject) -> String {
    let attributed = s.downcast_ref::<NSAttributedString>().map(|a| a.string().to_string());
    attributed.or_else(|| s.downcast_ref::<NSString>().map(|s| s.to_string())).unwrap_or_default()
}

/// Puts text into the copy that the system sees; the text box follows later.
fn edit(s: &str, over: Option<(usize, usize)>, caret: Option<usize>) {
    STATE.with_borrow_mut(|t| {
        let (a, b) = over.or(t.marked).unwrap_or(t.selected);
        let (a, b) = (a.min(t.text.len()), b.min(t.text.len()));
        let new: Vec<u16> = s.encode_utf16().collect();
        let end = a + new.len();
        t.text.splice(a..b.max(a), new);
        t.marked = caret.filter(|_| end > a).map(|_| (a, end));
        let at = caret.map_or(end, |c| (a + c).min(end));
        t.selected = (at, at);
    });
}

fn chosen(r: NSRange) -> Option<(usize, usize)> {
    (r.location != NOWHERE.location).then(|| (r.location, r.location + r.length))
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OxidePaintView"]
    pub struct InputView;

    unsafe impl NSObjectProtocol for InputView {}

    impl InputView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }
    }

    unsafe impl NSTextInputClient for InputView {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, s: &AnyObject, over: NSRange) {
            let (s, over) = (plain(s), chosen(over));
            edit(&s, over, None);
            INPUT.with_borrow_mut(|v| v.push(Input::Insert(s, over)));
        }
        #[unsafe(method(doCommandBySelector:))]
        fn do_command(&self, _command: Sel) {
            INPUT.with_borrow_mut(|v| v.push(Input::Command));
        }
        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked(&self, s: &AnyObject, sel: NSRange, _over: NSRange) {
            let s = plain(s);
            edit(&s, None, Some(sel.location));
            INPUT.with_borrow_mut(|v| v.push(Input::Compose(s, sel.location)));
        }
        #[unsafe(method(unmarkText))]
        fn unmark(&self) {
            STATE.with_borrow_mut(|t| t.marked = None);
            INPUT.with_borrow_mut(|v| v.push(Input::Unmark));
        }
        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            STATE.with_borrow(|t| range(t.selected))
        }
        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            STATE.with_borrow(|t| t.marked.map_or(NOWHERE, range))
        }
        #[unsafe(method(hasMarkedText))]
        fn has_marked(&self) -> bool {
            STATE.with_borrow(|t| t.marked.is_some())
        }
        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn substring(&self, r: NSRange, actual: NSRangePointer) -> Option<Retained<NSAttributedString>> {
            STATE.with_borrow(|t| {
                let (a, b) = chosen(r)?;
                let (a, b) = (a.min(t.text.len()), b.min(t.text.len()));
                if a == b {
                    return None;
                }
                if !actual.is_null() {
                    unsafe { *actual = range((a, b)) };
                }
                let s = NSString::from_str(&String::from_utf16_lossy(&t.text[a..b]));
                Some(NSAttributedString::initWithString(NSAttributedString::alloc(), &s))
            })
        }
        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::new()
        }
        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect(&self, _r: NSRange, _actual: NSRangePointer) -> NSRect {
            STATE.with_borrow(|t| t.caret)
        }
        #[unsafe(method(characterIndexForPoint:))]
        fn index_for_point(&self, _p: NSPoint) -> usize {
            NOWHERE.location
        }
    }
);

impl InputView {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

/// Something typed without a key event of its own, such as an accent clicked in its popup.
pub fn waiting() -> Vec<Input> {
    INPUT.take()
}

#[cfg(debug_assertions)]
pub fn pretend(i: Input) {
    INPUT.with_borrow_mut(|v| v.push(i));
}

fn context(w: &Win) -> Option<Retained<NSTextInputContext>> {
    w.ns.contentView()?.inputContext()
}

impl Host {
    /// Tells the system about the text box, or that there is none any more.
    pub fn sync_input(&mut self) {
        let Some(t) = &self.app.text else {
            if std::mem::take(&mut self.typing) {
                STATE.take();
                if let Some(c) = context(&self.main) {
                    c.discardMarkedText();
                }
                self.main.ns.makeFirstResponder(None);
                INPUT.take();
            }
            return;
        };
        if !std::mem::replace(&mut self.typing, true) {
            self.main.ns.makeFirstResponder(self.main.ns.contentView().as_deref().map(|v| &**v));
        }
        let unit = |i: usize| t.text[..i].iter().map(|c| c.len_utf16()).sum::<usize>();
        let (a, b) = t.selection();
        let at = t.caret_pos();
        let r = self.app.view_rect(Rect::new(at.0, at.1, 1, t.line_height()));
        let m = self.main.rect();
        let new = State {
            text: t.text.iter().collect::<String>().encode_utf16().collect(),
            selected: (unit(a), unit(b)),
            marked: t.marked().map(|(a, b)| (unit(a), unit(b))),
            caret: ns_rect(self.mtm, r.offset(m.x, m.y)),
        };
        let stopped = new.marked.is_none() && STATE.with_borrow(|s| s.marked.is_some());
        STATE.set(new);
        if stopped {
            if let Some(c) = context(&self.main) {
                c.discardMarkedText();
            }
            INPUT.take();
        }
    }

    /// Offers a key to the system's text input. None if it is not text.
    pub fn type_key(&mut self, e: &NSEvent) -> Option<Ev> {
        let shortcut = NSEventModifierFlags::Control | NSEventModifierFlags::Command;
        if !self.idle || self.app.text.is_none() || self.preview.is_some() || e.modifierFlags().intersects(shortcut) {
            return None;
        }
        self.sync_input();
        INPUT.take();
        let used = context(&self.main)?.handleEvent(e);
        let mut got = INPUT.take();
        let n = got.len();
        got.retain(|i| !matches!(i, Input::Command));
        if !used || got.len() < n {
            // The key still has to do its usual work, after any text it finished.
            if !got.is_empty() {
                self.input(got);
            }
            return None;
        }
        self.alt_armed = false;
        Some(Ev::plain(self.mtm, What::Input(got)))
    }

    pub fn input(&mut self, list: Vec<Input>) {
        let limit = self.app.doc.h;
        let Some(t) = &mut self.app.text else { return };
        for i in list {
            match i {
                Input::Insert(s, over) => {
                    if let Some((a, b)) = over {
                        let index = |unit: usize| {
                            let mut n = 0;
                            t.text
                                .iter()
                                .take_while(|c| {
                                    n += c.len_utf16();
                                    n <= unit
                                })
                                .count()
                        };
                        let (a, b) = (index(a), index(b));
                        t.unmark();
                        t.select(a, b);
                    }
                    t.insert(&s, limit);
                }
                Input::Compose(s, at) => {
                    let mut n = 0;
                    let caret = s.chars().take_while(|c| {
                        n += c.len_utf16();
                        n <= at
                    });
                    t.compose(&s, caret.count(), limit);
                }
                Input::Unmark => t.unmark(),
                Input::Command => {}
            }
        }
        self.dirty = true;
        self.sync_input();
    }
}
