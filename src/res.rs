//! Types for the icons, cursors and tool-option pictures drawn in [`crate::art`].

use crate::surface::Sprite;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cursor {
    Arrow,
    Cross,
    Precise,
    Pick,
    Fill,
    Pencil,
    Zoom,
    Airbrush,
    Move,
    SizeNwse,
    SizeNesw,
    SizeWe,
    SizeNs,
    IBeam,
    Help,
    /// The eraser draws its own square instead of a cursor.
    Hidden,
}

pub struct Assets {
    /// 16 tool icons, 16x16 each, in toolbox order.
    pub tools: Sprite,
    /// Opaque / transparent selection pictures, 36x23 each.
    pub modes: Sprite,
    /// Magnifier labels, 23x9 each.
    pub zooms: Sprite,
    /// Airbrush splatters, 24x24 each.
    pub sprays: Sprite,
    pub app16: Sprite,
    pub app32: Sprite,
    /// Stretch H/V and skew H/V pictures, 32x32 each.
    pub stretch: [Sprite; 4],
    /// Text toolbar strip, 16x15 cells.
    pub textbar: Sprite,
    pub cursors: HashMap<Cursor, Sprite>,
}

pub fn support_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    home.join("Library/Application Support/OxidePaint")
}

#[cfg(test)]
mod tests {
    use crate::art;

    #[test]
    fn builtin_art_has_the_original_dimensions() {
        let a = art::builtin();
        assert_eq!((a.tools.w, a.tools.h), (256, 16));
        assert_eq!((a.modes.w, a.modes.h), (72, 23));
        assert_eq!((a.zooms.w, a.zooms.h), (92, 9));
        assert_eq!((a.sprays.w, a.sprays.h), (72, 24));
        for t in 0..16 {
            let ink = (0..256).filter(|i| a.tools.get(t * 16 + i % 16, i / 16).is_some()).count();
            assert!(ink > 12, "tool {t} is blank");
        }
    }
}
