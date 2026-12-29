//! Borderless windows showing a pixel surface, and the queue that AppKit
//! callbacks report into.

use super::input::InputView;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, ClassType, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::*;
use objc2_quartz_core::{CATransaction, kCAFilterNearest};
use oxidepaint::surface::{Rect, Surface};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;

/// Things AppKit tells us from inside its own callbacks.
#[derive(Clone, Debug)]
pub enum Note {
    Quit,
    Open(Vec<PathBuf>),
    Reopen,
}

thread_local! {
    pub static NOTES: RefCell<Vec<Note>> = const { RefCell::new(vec![]) };
    /// The picture has unsaved changes, so quitting has to ask first.
    pub static UNSAVED: Cell<bool> = const { Cell::new(false) };
}

fn note(n: Note) {
    NOTES.with_borrow_mut(|v| v.push(n));
}

fn paths(urls: &NSArray<NSURL>) -> Vec<PathBuf> {
    urls.iter().filter_map(|u| u.path()).map(|p| PathBuf::from(p.to_string())).collect()
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OxidePaintDelegate"]
    pub struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _app: &NSApplication) -> NSApplicationTerminateReply {
            if !UNSAVED.get() {
                return NSApplicationTerminateReply::TerminateNow;
            }
            note(Note::Quit);
            NSApplicationTerminateReply::TerminateCancel
        }
        #[unsafe(method(application:openURLs:))]
        fn open_urls(&self, _app: &NSApplication, urls: &NSArray<NSURL>) {
            note(Note::Open(paths(urls)));
        }
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopen(&self, _app: &NSApplication, _visible: bool) -> bool {
            note(Note::Reopen);
            false
        }
    }
);

impl Delegate {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

define_class!(
    /// The main window: borderless windows refuse the keyboard unless told otherwise.
    #[unsafe(super(NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OxidePaintWindow"]
    pub struct PaintWindow;

    impl PaintWindow {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }
        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            true
        }
        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, _info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            NSDragOperation::Copy
        }
        #[unsafe(method(performDragOperation:))]
        fn perform_drag(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let classes = NSArray::from_slice(&[NSURL::class()]);
            let found = unsafe { info.draggingPasteboard().readObjectsForClasses_options(&classes, None) };
            let list: Vec<PathBuf> = found
                .iter()
                .flat_map(|a| a.iter())
                .filter_map(|o| o.downcast::<NSURL>().ok())
                .filter_map(|u| u.path())
                .map(|p| PathBuf::from(p.to_string()))
                .collect();
            let any = !list.is_empty();
            if any {
                note(Note::Open(list));
            }
            any
        }
    }
);

/// Height of the primary screen, the origin of AppKit's flipped coordinates.
fn flip(mtm: MainThreadMarker) -> f64 {
    NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height)
}

/// AppKit screen point to the top-left based pixel grid used everywhere here.
pub fn to_global(mtm: MainThreadMarker, p: NSPoint) -> (i32, i32) {
    (p.x.floor() as i32, (flip(mtm) - p.y).floor() as i32)
}

pub fn to_rect(mtm: MainThreadMarker, r: NSRect) -> Rect {
    let top = flip(mtm) - r.origin.y - r.size.height;
    Rect::new(r.origin.x.round() as i32, top.round() as i32, r.size.width.round() as i32, r.size.height.round() as i32)
}

/// Usable area (without menu bar and Dock) of the screen holding `p`.
pub fn work_area(mtm: MainThreadMarker, p: (i32, i32)) -> Rect {
    let screens = NSScreen::screens(mtm);
    let at = screens.iter().find(|s| to_rect(mtm, s.frame()).contains(p.0, p.1));
    at.or_else(|| screens.firstObject()).map_or(Rect::new(0, 0, 1024, 768), |s| to_rect(mtm, s.visibleFrame()))
}

/// Whole screen holding `p`.
pub fn screen_area(mtm: MainThreadMarker, p: (i32, i32)) -> Rect {
    let screens = NSScreen::screens(mtm);
    let at = screens.iter().map(|s| to_rect(mtm, s.frame())).find(|r| r.contains(p.0, p.1));
    at.unwrap_or_else(|| screens.firstObject().map_or(Rect::new(0, 0, 1024, 768), |s| to_rect(mtm, s.frame())))
}

/// 0xRRGGBB pixels as an sRGB image.
pub fn cg_image(w: i32, h: i32, px: &[u32]) -> CFRetained<CGImage> {
    let bytes: Vec<u8> = px.iter().flat_map(|p| p.to_le_bytes()).collect();
    let info = CGBitmapInfo(CGImageByteOrderInfo::Order32Little.0 | CGImageAlphaInfo::NoneSkipFirst.0);
    image(w, h, &bytes, info)
}

/// Pixels with premultiplied alpha in the top byte.
pub fn cg_image_alpha(w: i32, h: i32, px: &[u32]) -> CFRetained<CGImage> {
    let bytes: Vec<u8> = px.iter().flat_map(|p| p.to_le_bytes()).collect();
    let info = CGBitmapInfo(CGImageByteOrderInfo::Order32Little.0 | CGImageAlphaInfo::PremultipliedFirst.0);
    image(w, h, &bytes, info)
}

fn image(w: i32, h: i32, bytes: &[u8], info: CGBitmapInfo) -> CFRetained<CGImage> {
    let data = CFData::from_bytes(bytes);
    let provider = CGDataProvider::with_cf_data(Some(&data)).expect("image data");
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
    unsafe {
        CGImage::new(
            w as usize,
            h as usize,
            8,
            32,
            w as usize * 4,
            space.as_deref(),
            info,
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
        .expect("image")
    }
}

pub struct Win {
    pub ns: Retained<NSWindow>,
    mtm: MainThreadMarker,
}

impl Win {
    fn setup(ns: Retained<NSWindow>, mtm: MainThreadMarker) -> Win {
        unsafe { ns.setReleasedWhenClosed(false) };
        ns.setHasShadow(false);
        ns.setAcceptsMouseMovedEvents(true);
        ns.setAnimationBehavior(NSWindowAnimationBehavior::None);
        ns.disableCursorRects();
        // Borderless windows are invisible to VoiceOver and window managers by default.
        unsafe {
            ns.setAccessibilityElement(true);
            ns.setAccessibilityRole(Some(NSAccessibilityWindowRole));
            ns.setAccessibilitySubrole(Some(NSAccessibilityStandardWindowSubrole));
        }
        if let Some(v) = ns.contentView() {
            v.setWantsLayer(true);
            v.setLayerContentsRedrawPolicy(NSViewLayerContentsRedrawPolicy::Never);
            if let Some(l) = v.layer() {
                l.setMagnificationFilter(unsafe { kCAFilterNearest });
            }
        }
        Win { ns, mtm }
    }

    /// The document window.
    pub fn main(mtm: MainThreadMarker, r: Rect) -> Win {
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::Miniaturizable;
        let ns: Retained<PaintWindow> = unsafe {
            msg_send![
                PaintWindow::alloc(mtm),
                initWithContentRect: ns_rect(mtm, r),
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        ns.setContentView(Some(&InputView::new(mtm)));
        ns.setCollectionBehavior(NSWindowCollectionBehavior::Managed);
        ns.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
        Win::setup(Retained::into_super(ns), mtm)
    }

    /// Menus, dialogs and tool windows. They never take the keyboard from the main window.
    pub fn popup(mtm: MainThreadMarker, r: Rect) -> Win {
        let ns = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                ns_rect(mtm, r),
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        Win::setup(ns, mtm)
    }

    /// Name used by the Dock, Mission Control and VoiceOver.
    pub fn title(&self, t: &str) {
        let t = NSString::from_str(t);
        if !self.ns.title().isEqualToString(&t) {
            self.ns.setTitle(&t);
        }
    }

    pub fn rect(&self) -> Rect {
        to_rect(self.mtm, self.ns.frame())
    }
    pub fn id(&self) -> isize {
        self.ns.windowNumber()
    }
    pub fn place(&self, r: Rect) {
        self.ns.setFrame_display(ns_rect(self.mtm, r), false);
        #[cfg(debug_assertions)]
        super::drive::moved(self);
    }
    /// Shows new contents, resizing the window to fit them.
    pub fn show(&self, s: &Surface) {
        let r = self.rect();
        if (r.w, r.h) != (s.w, s.h) {
            self.place(Rect::new(r.x, r.y, s.w, s.h));
        }
        #[cfg(debug_assertions)]
        super::drive::shown(self, s);
        let img = cg_image(s.w, s.h, &s.px);
        if let Some(l) = self.ns.contentView().and_then(|v| v.layer()) {
            let any: &AnyObject = unsafe { &*(CFRetained::as_ptr(&img).as_ptr() as *const AnyObject) };
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            unsafe { l.setContents(Some(any)) };
            CATransaction::commit();
            CATransaction::flush();
        }
    }
    /// Keeps this window above `parent` without floating over other applications.
    pub fn attach_to(&self, parent: &Win) {
        unsafe { parent.ns.addChildWindow_ordered(&self.ns, NSWindowOrderingMode::Above) };
    }
    pub fn close(&self) {
        #[cfg(debug_assertions)]
        super::drive::closed(self.id());
        if let Some(p) = self.ns.parentWindow() {
            p.removeChildWindow(&self.ns);
        }
        self.ns.orderOut(None);
        self.ns.close();
    }
}

pub fn ns_rect(mtm: MainThreadMarker, r: Rect) -> NSRect {
    CGRect::new(CGPoint::new(r.x as f64, flip(mtm) - (r.y + r.h) as f64), CGSize::new(r.w as f64, r.h as f64))
}

/// A cursor whose image is already at twice the size of the original's cursors.
pub fn cursor(w: i32, h: i32, px: &[u32], hot: (i32, i32)) -> Retained<NSCursor> {
    // Doubling the pixels keeps them square on high-density screens.
    let mut big = vec![0; (w * h * 4) as usize];
    for y in 0..h * 2 {
        for x in 0..w * 2 {
            big[(y * w * 2 + x) as usize] = px[(y / 2 * w + x / 2) as usize];
        }
    }
    let img = cg_image_alpha(w * 2, h * 2, &big);
    let img = NSImage::initWithCGImage_size(NSImage::alloc(), &img, CGSize::new(w as f64, h as f64));
    NSCursor::initWithImage_hotSpot(NSCursor::alloc(), &img, CGPoint::new(hot.0 as f64, hot.1 as f64))
}
