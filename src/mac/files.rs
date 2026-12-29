//! Opening, saving, printing and sending, with the standard macOS panels.

use super::Host;
use super::pictures::{self, FORMATS, Format};
use super::window::cg_image;
use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::*;
use oxidepaint::bmp::Depth;
use oxidepaint::dialog::{NO, YES};
use oxidepaint::dialogs::{Buttons, wallpaper};
use oxidepaint::image::Bitmap;
use oxidepaint::preview::Page;
use oxidepaint::res::support_dir;
use std::path::{Path, PathBuf};

pub struct TypeIvars {
    panel: Retained<NSSavePanel>,
}

define_class!(
    /// Keeps the file name's extension in step with "Save as type".
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OxidePaintSaveType"]
    #[ivars = TypeIvars]
    struct SaveType;

    unsafe impl NSObjectProtocol for SaveType {}

    impl SaveType {
        #[unsafe(method(changed:))]
        fn changed(&self, sender: &NSPopUpButton) {
            let f = FORMATS[sender.indexOfSelectedItem().clamp(0, 6) as usize].0;
            let panel = &self.ivars().panel;
            let name = PathBuf::from(panel.nameFieldStringValue().to_string());
            // Only a picture extension is replaced; "my.file" keeps its dot.
            let known = f.for_name(&name).is_some();
            let stem = if known { name.with_extension("") } else { name };
            panel.setNameFieldStringValue(&NSString::from_str(&format!("{}.{}", stem.display(), f.extension())));
        }
    }
);

impl SaveType {
    fn new(mtm: MainThreadMarker, panel: Retained<NSSavePanel>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TypeIvars { panel });
        unsafe { msg_send![super(this), init] }
    }
}

const IMAGE_TYPES: [&str; 13] = ["bmp", "dib", "jpg", "jpeg", "jpe", "jfif", "gif", "png", "tif", "tiff", "webp", "heic", "ico"];

/// Paper and margins from Page Setup.
pub fn page() -> Page {
    let p = NSPrintInfo::sharedPrintInfo();
    let s = p.paperSize();
    Page { w: s.width, h: s.height, margins: [p.leftMargin(), p.topMargin(), p.rightMargin(), p.bottomMargin()] }
}

impl Host {
    pub fn ask_open(&mut self, title: &str) -> Option<PathBuf> {
        let p = NSOpenPanel::openPanel(self.mtm);
        p.setCanChooseDirectories(false);
        p.setAllowsMultipleSelection(false);
        p.setTitle(Some(&NSString::from_str(title)));
        let types: Vec<Retained<NSString>> = IMAGE_TYPES.iter().map(|t| NSString::from_str(t)).collect();
        #[allow(deprecated)]
        p.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&types)));
        let ok = self.with_panel(|| p.runModal());
        if ok != NSModalResponseOK {
            return None;
        }
        p.URL().and_then(|u| u.path()).map(|s| PathBuf::from(s.to_string()))
    }

    /// Runs a system panel with the main window drawn inactive behind it.
    fn with_panel<T>(&mut self, f: impl FnOnce() -> T) -> T {
        self.modals += 1;
        self.set_active(self.focus);
        self.paint();
        let r = f();
        self.modals -= 1;
        self.set_active(self.focus);
        self.main.ns.makeKeyAndOrderFront(None);
        r
    }

    pub fn open_path(&mut self, p: &Path) {
        match pictures::read(p) {
            Ok((b, f)) => {
                self.app.load(b, Some(p.to_path_buf()));
                self.format = f;
                self.remember(p);
            }
            Err(m) => self.alert(&format!("{}\n{m}", p.display())),
        }
        self.dirty = true;
    }

    fn remember(&mut self, p: &Path) {
        self.app.recent.retain(|q| q != p);
        self.app.recent.insert(0, p.to_path_buf());
        self.app.recent.truncate(4);
    }

    /// Offers to save changes. False means the user backed out.
    pub fn confirm_discard(&mut self) -> bool {
        self.app.finish();
        if !self.app.modified {
            return true;
        }
        let q = format!("Save changes to {}?", self.app.doc_name());
        match self.ask(&q, Buttons::YesNoCancel) {
            YES => self.save(false),
            NO => true,
            _ => false,
        }
    }

    fn ask_save(&mut self, name: &str, dir: Option<&Path>, start: Format) -> Option<(PathBuf, Format)> {
        let p = NSSavePanel::savePanel(self.mtm);
        p.setExtensionHidden(false);
        p.setNameFieldStringValue(&NSString::from_str(name));
        if let Some(d) = dir {
            p.setDirectoryURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(&d.to_string_lossy()))));
        }
        let rect = |x, y, w, h| CGRect::new(CGPoint::new(x, y), CGSize::new(w, h));
        let label = NSTextField::labelWithString(&NSString::from_str("Save as type:"), self.mtm);
        label.setFrame(rect(20.0, 14.0, 90.0, 18.0));
        let pop = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(self.mtm), rect(110.0, 9.0, 270.0, 26.0), false);
        for (_, t) in FORMATS {
            pop.addItemWithTitle(&NSString::from_str(t));
        }
        pop.selectItemAtIndex(FORMATS.iter().position(|f| f.0 == start).unwrap_or(3) as isize);
        let target = SaveType::new(self.mtm, p.clone());
        unsafe {
            pop.setTarget(Some(&target));
            pop.setAction(Some(sel!(changed:)));
        }
        let view = NSView::initWithFrame(NSView::alloc(self.mtm), rect(0.0, 0.0, 400.0, 44.0));
        view.addSubview(&label);
        view.addSubview(&pop);
        p.setAccessoryView(Some(&view));
        let ok = self.with_panel(|| p.runModal());
        if ok != NSModalResponseOK {
            return None;
        }
        let mut path = PathBuf::from(p.URL()?.path()?.to_string());
        let picked = FORMATS[pop.indexOfSelectedItem().clamp(0, 6) as usize].0;
        let format = picked.for_name(&path).unwrap_or_else(|| {
            path.as_mut_os_string().push(format!(".{}", picked.extension()));
            picked
        });
        // The panel only checked the name as typed.
        let typed = PathBuf::from(p.URL()?.path()?.to_string());
        if typed != path && path.exists() {
            let q = format!("{} already exists.\nDo you want to replace it?", path.display());
            if self.ask(&q, Buttons::YesNo) != YES {
                return None;
            }
        }
        Some((path, format))
    }

    /// Saves the picture; false if it was not saved.
    pub fn save(&mut self, choose: bool) -> bool {
        self.app.finish();
        let mono = self.app.doc.mono;
        let start = match self.format {
            Format::Bmp(Depth::Mono) if !mono => Format::Bmp(Depth::Color24),
            Format::Bmp(_) if mono => Format::Bmp(Depth::Mono),
            f => f,
        };
        let known = self.app.path.clone().filter(|p| start.for_name(p).is_some());
        let (path, format) = match known {
            Some(p) if !choose => {
                let f = start.for_name(&p).unwrap_or(start);
                (p, f)
            }
            _ => {
                let name = self
                    .app
                    .path
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .map_or("untitled".into(), |s| s.to_string_lossy().into_owned());
                let dir = self.app.path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf);
                match self.ask_save(&format!("{name}.{}", start.extension()), dir.as_deref(), start) {
                    Some(x) => x,
                    None => return false,
                }
            }
        };
        let doc = self.app.doc.clone();
        if !self.write(&doc, &path, format) {
            return false;
        }
        if let Format::Bmp(d) = format {
            // From here on the picture is what the file holds.
            let q = pictures::quantized(&self.app.doc, d);
            if q.px != self.app.doc.px || q.mono != mono {
                self.app.load(q, None);
            }
        }
        self.app.path = Some(path.clone());
        self.app.modified = false;
        self.format = format;
        self.remember(&path);
        self.dirty = true;
        true
    }

    /// Writes a picture after warning about lost colours.
    fn write(&mut self, b: &Bitmap, path: &Path, f: Format) -> bool {
        if pictures::loses_color(b, f) {
            let q = "Saving into this format may cause some loss of color information.\nDo you want to continue?";
            if self.ask(q, Buttons::YesNo) != YES {
                return false;
            }
        }
        let data = pictures::encode(b, f, self.app.transparent);
        let result = match data {
            Some(d) => write_whole(path, &d).map_err(|e| e.to_string()),
            None => Err("The picture could not be converted to this format.".into()),
        };
        if let Err(e) = &result {
            self.alert(&format!("{}\n{e}", path.display()));
        }
        result.is_ok()
    }

    pub fn copy_to(&mut self) {
        let Some(b) = self.app.selected_image() else { return };
        let start = Format::Bmp(if b.mono { Depth::Mono } else { Depth::Color24 });
        if let Some((p, f)) = self.ask_save("untitled.bmp", None, start) {
            self.write(&b, &p, f);
        }
    }

    pub fn print(&mut self) {
        self.app.finish();
        let b = &self.app.doc;
        // Paint prints at 96 dots per inch.
        let size = CGSize::new(b.w as f64 * 0.75, b.h as f64 * 0.75);
        let img = NSImage::initWithCGImage_size(NSImage::alloc(), &cg_image(b.w, b.h, &b.px), size);
        let view = NSImageView::initWithFrame(NSImageView::alloc(self.mtm), CGRect::new(CGPoint::new(0.0, 0.0), size));
        view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
        view.setImage(Some(&img));
        let info = NSPrintInfo::sharedPrintInfo();
        info.setHorizontallyCentered(false);
        info.setVerticallyCentered(false);
        info.setHorizontalPagination(NSPrintingPaginationMode::Automatic);
        info.setVerticalPagination(NSPrintingPaginationMode::Automatic);
        let op = NSPrintOperation::printOperationWithView_printInfo(&view, &info);
        op.setJobTitle(Some(&NSString::from_str(&self.app.doc_name())));
        self.with_panel(|| op.runOperation());
    }

    pub fn send(&mut self) {
        self.app.finish();
        let path = match &self.app.path {
            Some(p) if !self.app.modified => p.clone(),
            _ => {
                // Unsaved work travels as a temporary copy.
                let p = std::env::temp_dir().join(Path::new(&self.app.doc_name()).with_extension("bmp"));
                let doc = self.app.doc.clone();
                if !self.write(&doc, &p, Format::Bmp(Depth::Color24)) {
                    return;
                }
                p
            }
        };
        if !pictures::mail(&path) {
            self.alert("Paint could not start a new mail message.\nMake sure that a mail program is set up.");
        }
    }

    pub fn wallpaper(&mut self, tiled: bool) {
        self.app.finish();
        if self.app.modified && !self.save(false) {
            return;
        }
        let r = super::window::screen_area(self.mtm, (0, 0));
        let b = wallpaper(&self.app.doc, r.w, r.h, tiled);
        if let Err(e) = pictures::set_wallpaper(self.mtm, &b, &support_dir()) {
            self.alert(&format!("The wallpaper could not be changed.\n{e}"));
        }
    }
}

/// Replaces a file only once the new contents are safely on disk.
fn write_whole(path: &Path, data: &[u8]) -> std::io::Result<()> {
    // Follow links, so that the file they point to is the one replaced.
    let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let path = real.as_path();
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".oxidepaint-tmp");
    let tmp = PathBuf::from(tmp);
    let done = std::fs::write(&tmp, data).and_then(|_| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
        // The folder may refuse new files while the file itself is writable.
        return std::fs::write(path, data);
    }
    done
}
