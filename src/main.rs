//! OxidePaint: the classic late-90s Paint, rebuilt for macOS.

#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
fn main() {
    mac::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("OxidePaint needs macOS.");
}
