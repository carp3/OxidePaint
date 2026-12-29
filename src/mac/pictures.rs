//! Image files, the clipboard, wallpaper and mail.

use super::window::{cg_image, cg_image_alpha};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::*;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::*;
use oxidepaint::bmp::{self, Depth};
use oxidepaint::image::Bitmap;
use std::path::{Path, PathBuf};

/// "Save as type" choices, in menu order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Bmp(Depth),
    Jpeg,
    Gif,
    Png,
}

pub const FORMATS: [(Format, &str); 7] = [
    (Format::Bmp(Depth::Mono), "Monochrome Bitmap (*.bmp;*.dib)"),
    (Format::Bmp(Depth::Color16), "16 Color Bitmap (*.bmp;*.dib)"),
    (Format::Bmp(Depth::Color256), "256 Color Bitmap (*.bmp;*.dib)"),
    (Format::Bmp(Depth::Color24), "24-bit Bitmap (*.bmp;*.dib)"),
    (Format::Jpeg, "JPEG (*.jpg;*.jpeg)"),
    (Format::Gif, "GIF (*.gif)"),
    (Format::Png, "PNG (*.png)"),
];

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Bmp(_) => "bmp",
            Format::Jpeg => "jpg",
            Format::Gif => "gif",
            Format::Png => "png",
        }
    }
    /// The kind of file a name asks for; bitmaps keep the depth in `self`.
    pub fn for_name(self, p: &Path) -> Option<Format> {
        let e = p.extension()?.to_str()?.to_ascii_lowercase();
        Some(match e.as_str() {
            "bmp" | "dib" => match self {
                Format::Bmp(_) => self,
                _ => Format::Bmp(Depth::Color24),
            },
            "jpg" | "jpeg" | "jpe" | "jfif" => Format::Jpeg,
            "gif" => Format::Gif,
            "png" => Format::Png,
            _ => return None,
        })
    }
}

/// Reads any picture macOS understands. The format is what Save will write again.
pub fn read(path: &Path) -> Result<(Bitmap, Format), String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let bm = decode(&data)
        .ok_or("Paint cannot read this file.\nThis is not a valid bitmap file, or its format is not currently supported.")?;
    let depth = match data.get(28) {
        Some(1) => Depth::Mono,
        Some(4) => Depth::Color16,
        Some(8) => Depth::Color256,
        _ => Depth::Color24,
    };
    let f = if data.starts_with(b"BM") {
        Format::Bmp(depth)
    } else if data.starts_with(b"\xFF\xD8") {
        Format::Jpeg
    } else if data.starts_with(b"GIF8") {
        Format::Gif
    } else {
        Format::Png
    };
    Ok((bm, f))
}

const MAX_SIDE: usize = 16384;

pub fn decode(data: &[u8]) -> Option<Bitmap> {
    if let Some(b) = bmp::decode(data) {
        return Some(b);
    }
    let rep = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &NSData::with_bytes(data))?;
    let img = rep.CGImage()?;
    let (w, h) = (CGImage::width(Some(&img)), CGImage::height(Some(&img)));
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    // Transparent parts show the paper.
    let mut px = vec![0xFFFFFFFFu32; w * h];
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
    let info = CGImageByteOrderInfo::Order32Little.0 | CGImageAlphaInfo::NoneSkipFirst.0;
    let ctx = unsafe { CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, space.as_deref(), info) }?;
    CGContext::draw_image(Some(&ctx), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)), Some(&img));
    drop(ctx);
    px.iter_mut().for_each(|p| *p &= 0xFFFFFF);
    Some(Bitmap { w: w as i32, h: h as i32, px, mono: false })
}

pub fn encode(b: &Bitmap, f: Format, transparent: Option<u32>) -> Option<Vec<u8>> {
    let kind = match f {
        Format::Bmp(d) => return Some(bmp::encode(b, d)),
        Format::Jpeg => NSBitmapImageFileType::JPEG,
        Format::Gif => NSBitmapImageFileType::GIF,
        Format::Png => NSBitmapImageFileType::PNG,
    };
    let img = match transparent.filter(|_| f == Format::Gif) {
        Some(t) => {
            let px: Vec<u32> = b.px.iter().map(|&p| if p == t { 0 } else { p | 0xFF000000 }).collect();
            cg_image_alpha(b.w, b.h, &px)
        }
        None => cg_image(b.w, b.h, &b.px),
    };
    let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &img);
    let quality = NSNumber::new_f64(0.9);
    let props = NSDictionary::from_slices(&[unsafe { NSImageCompressionFactor }], &[&*quality as &AnyObject]);
    unsafe { rep.representationUsingType_properties(kind, &props) }.map(|d| d.to_vec())
}

/// Saving would change some pixels.
pub fn loses_color(b: &Bitmap, f: Format) -> bool {
    match f {
        Format::Bmp(Depth::Color24) | Format::Png | Format::Jpeg => false,
        Format::Bmp(d) => quantized(b, d).px != b.px,
        Format::Gif => {
            let mut seen = std::collections::HashSet::new();
            b.px.iter().any(|p| seen.insert(*p) && seen.len() > 256)
        }
    }
}

/// The picture as it looks once stored at `d`.
pub fn quantized(b: &Bitmap, d: Depth) -> Bitmap {
    let mut out = bmp::decode(&bmp::encode(b, d)).unwrap_or_else(|| b.clone());
    out.mono = d == Depth::Mono;
    out
}

// --------------------------------------------------------------- clipboard

pub fn clip_count() -> isize {
    NSPasteboard::generalPasteboard().changeCount()
}

pub fn clip_has_picture() -> bool {
    let types = unsafe { [NSPasteboardTypePNG, NSPasteboardTypeTIFF] };
    NSPasteboard::generalPasteboard().availableTypeFromArray(&NSArray::from_slice(&types)).is_some()
}
pub fn clip_has_text() -> bool {
    let types = unsafe { [NSPasteboardTypeString] };
    NSPasteboard::generalPasteboard().availableTypeFromArray(&NSArray::from_slice(&types)).is_some()
}

pub fn clip_picture() -> Option<Bitmap> {
    let p = NSPasteboard::generalPasteboard();
    unsafe { [NSPasteboardTypePNG, NSPasteboardTypeTIFF] }
        .into_iter()
        .find_map(|t| p.dataForType(t).and_then(|d| decode(&d.to_vec())))
}
pub fn clip_text() -> Option<String> {
    NSPasteboard::generalPasteboard().stringForType(unsafe { NSPasteboardTypeString }).map(|s| s.to_string())
}
pub fn set_clip_picture(b: &Bitmap) {
    let p = NSPasteboard::generalPasteboard();
    p.clearContents();
    if let Some(d) = encode(b, Format::Png, None) {
        p.setData_forType(Some(&NSData::with_bytes(&d)), unsafe { NSPasteboardTypePNG });
    }
    let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg_image(b.w, b.h, &b.px));
    if let Some(t) = rep.TIFFRepresentation() {
        p.setData_forType(Some(&t), unsafe { NSPasteboardTypeTIFF });
    }
}
pub fn set_clip_text(s: &str) {
    let p = NSPasteboard::generalPasteboard();
    p.clearContents();
    p.setString_forType(&NSString::from_str(s), unsafe { NSPasteboardTypeString });
}

// ------------------------------------------------------- wallpaper and mail

pub fn set_wallpaper(mtm: MainThreadMarker, b: &Bitmap, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // macOS only notices a change when the file name is new, so earlier ones are cleared away.
    let ours =
        |p: &Path| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("Wallpaper-") && n.ends_with(".png"));
    let old: Vec<PathBuf> =
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| ours(p)).collect();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let path = dir.join(format!("Wallpaper-{stamp}.png"));
    let data = encode(b, Format::Png, None).ok_or("The picture could not be converted.")?;
    std::fs::write(&path, data).map_err(|e| e.to_string())?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let ws = NSWorkspace::sharedWorkspace();
    for s in NSScreen::screens(mtm).iter() {
        unsafe { ws.setDesktopImageURL_forScreen_options_error(&url, &s, &NSDictionary::new()) }
            .map_err(|e| e.localizedDescription().to_string())?;
    }
    old.iter().filter(|p| **p != path).for_each(|p| {
        let _ = std::fs::remove_file(p);
    });
    Ok(())
}

/// Opens a new mail message with the file attached.
pub fn mail(path: &Path) -> bool {
    let Some(s) = NSSharingService::sharingServiceNamed(unsafe { NSSharingServiceNameComposeEmail }) else { return false };
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let items: Retained<NSArray> = NSArray::from_slice(&[&*url as &AnyObject]);
    if !unsafe { s.canPerformWithItems(Some(&items)) } {
        return false;
    }
    unsafe { s.performWithItems(&items) };
    true
}

/// Date and size shown in Attributes.
pub fn file_facts(path: &Path) -> Option<(String, u64)> {
    let m = std::fs::metadata(path).ok()?;
    let secs = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64();
    let f = NSDateFormatter::new();
    f.setDateFormat(Some(&NSString::from_str("M/d/yy h:mm a")));
    let when = f.stringFromDate(&NSDate::dateWithTimeIntervalSince1970(secs));
    Some((when.to_string(), m.len()))
}
