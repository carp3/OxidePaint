//! Renders windows headlessly, for comparing with the original:
//! `cargo run --example shot -- DIR` writes one BMP per window and dialog.
use oxidepaint::app::{App, Btn, Mods, Panel, Tool};
use oxidepaint::dialog::Hit;
use oxidepaint::dialogs::{Buttons, Modal};
use oxidepaint::image::Bitmap;
use oxidepaint::menu::Popup;
use oxidepaint::preview::{Page, Preview};
use oxidepaint::{bmp, surface::Surface};

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("output directory"));
    let save = |name: &str, s: Surface| {
        let b = Bitmap { w: s.w, h: s.h, px: s.px, mono: false };
        std::fs::write(dir.join(format!("{name}.bmp")), bmp::encode(&b, bmp::Depth::Color24)).unwrap();
    };
    let mut app = App::new(oxidepaint::art::builtin());
    save("main", app.render());
    (app.w, app.h, app.maximized) = (640, 453, true);
    app.doc = Bitmap::new(570, 325, 0xFFFFFF);
    save("max", app.render());
    (app.w, app.h, app.maximized) = (640, 480, false);
    app.doc = Bitmap::new(400, 300, 0xFFFFFF);

    for (i, m) in app.menus().into_iter().enumerate() {
        let mut p = Popup::new(m, &app.font);
        p.hot = Some(0);
        save(&format!("menu{i}"), p.render(&app.font));
    }
    let f = oxidepaint::font::Font::ui();
    let mut picker = Modal::colors(&app, "Color", 0x008080, true);
    save("picker0", picker.dlg.render(&f));
    picker.dlg.focus_id(504);
    picker.command(&mut app, 504);
    save("picker1", picker.dlg.render(&f));
    for (n, mut m) in [
        ("attributes", Modal::attributes(&app, Some(("12/29/98 10:15 AM".into(), 360054)))),
        ("zoom", Modal::zoom(&app)),
        ("flip", Modal::flip()),
        ("stretch", Modal::stretch(&app)),
        ("about", Modal::about(&app)),
        ("help", Modal::help()),
        ("ask", Modal::message("Save changes to untitled?", Buttons::YesNoCancel, &f)),
        (
            "mono",
            Modal::message(
                "Converting to black and white cannot be undone.  This action affects the current file and may cause some loss of color information.\nDo you want to continue?",
                Buttons::YesNo,
                &f,
            ),
        ),
    ] {
        if n == "flip" {
            let h = m.dlg.mouse_down(30, 105, &f);
            assert!(matches!(h, Hit::None));
            if let Hit::Cmd(c) = m.dlg.mouse_up(30, 105) {
                m.command(&mut app, c);
            }
        }
        save(n, m.dlg.render(&f));
    }
    // A bit of every kind of drawing.
    let v = app.view();
    let drag = |app: &mut App, t: Tool, btn: Btn, a: (i32, i32), b: (i32, i32)| {
        app.set_tool(t);
        app.mouse_down(v.x + 3 + a.0, v.y + 3 + a.1, btn, Mods::default(), 1);
        app.mouse_move(v.x + 3 + b.0, v.y + 3 + b.1, Mods::default());
        app.mouse_up(v.x + 3 + b.0, v.y + 3 + b.1, Mods::default());
    };
    app.fg = 0x800000;
    app.line_width = 3;
    drag(&mut app, Tool::Ellipse, Btn::Left, (20, 20), (120, 90));
    drag(&mut app, Tool::RoundRect, Btn::Left, (140, 20), (260, 90));
    drag(&mut app, Tool::Line, Btn::Left, (20, 110), (120, 150));
    drag(&mut app, Tool::Brush, Btn::Left, (140, 110), (260, 150));
    app.fg = 0x0000FF;
    drag(&mut app, Tool::Fill, Btn::Left, (70, 50), (70, 50));
    drag(&mut app, Tool::Select, Btn::Left, (10, 10), (130, 100));
    save("drawn", app.render());
    app.set_zoom(6, None);
    app.show_grid = true;
    app.show_thumb = true;
    save("zoomed", app.render());
    app.set_zoom(1, None);
    drag(&mut app, Tool::Text, Btn::Left, (20, 180), (220, 240));
    for (n, p) in [("ptools", Panel::Tools), ("pcolors", Panel::Colors), ("pfonts", Panel::Fonts), ("pthumb", Panel::Thumb)] {
        save(n, app.render_panel(p));
    }
    save("text", app.render());
    app.finish();
    let page = Page { w: 612.0, h: 792.0, margins: [72.0; 4] };
    save("preview", Preview::new(page).render(&app));
}
