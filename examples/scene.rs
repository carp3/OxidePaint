//! Replays the mouse strokes used on the real Paint, for pixel
//! comparison: `cargo run --example scene -- DIR`.
use oxidepaint::app::{App, Btn, Mods, Panel};
use oxidepaint::image::Bitmap;
use oxidepaint::{bmp, surface::Surface};

struct Rig {
    app: App,
    at: (i32, i32),
}
impl Rig {
    /// Moves in steps of at most two pixels, like the emulated mouse.
    fn go(&mut self, x: i32, y: i32) {
        while self.at != (x, y) {
            self.at.0 += (x - self.at.0).clamp(-2, 2);
            self.at.1 += (y - self.at.1).clamp(-2, 2);
            self.app.mouse_move(self.at.0, self.at.1, Mods::default());
        }
    }
    fn drag(&mut self, a: (i32, i32), b: (i32, i32)) {
        self.go(a.0, a.1);
        self.app.mouse_down(a.0, a.1, Btn::Left, Mods::default(), 1);
        self.go(b.0, b.1);
        self.app.mouse_up(b.0, b.1, Mods::default());
    }
    fn click(&mut self, x: i32, y: i32) {
        self.drag((x, y), (x, y));
    }
    fn tool(&mut self, i: i32) {
        self.click(16 + 25 * (i % 2), 50 + 25 * (i / 2));
    }
    fn draw(&mut self, a: i32, b: i32, c: i32, d: i32) {
        self.drag((61 + a, 43 + b), (61 + c, 43 + d));
    }
}

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("output directory"));
    let save = |name: &str, s: Surface| {
        let b = Bitmap { w: s.w, h: s.h, px: s.px, mono: false };
        std::fs::write(dir.join(format!("{name}.bmp")), bmp::encode(&b, bmp::Depth::Color24)).unwrap();
    };
    let mut app = App::new(oxidepaint::art::builtin());
    app.doc = Bitmap::new(320, 240, 0xFFFFFF);
    (app.w, app.h) = (275, 400);
    save("main", app.render());
    (app.w, app.h, app.maximized) = (640, 453, true);
    let mut r = Rig { app, at: (0, 0) };
    for t in [0, 2, 5, 7, 8, 10, 12] {
        r.tool(t);
        r.go(400, 440);
        save(&format!("t{t}"), r.app.render());
    }
    r.tool(10);
    for (w, y) in [250, 261, 272, 283, 296].into_iter().enumerate() {
        r.click(28, y);
        r.draw(10 + w as i32 * 60, 10, 50 + w as i32 * 60, 40);
    }
    save("lines", r.app.render());
    r.click(28, 250);
    r.tool(12);
    r.click(28, 254);
    r.draw(150, 60, 210, 100);
    r.tool(14);
    r.draw(10, 60, 70, 100);
    r.tool(15);
    r.draw(80, 60, 140, 100);
    r.tool(10);
    r.click(28, 272);
    r.tool(12);
    r.draw(150, 110, 210, 150);
    r.tool(14);
    r.draw(10, 110, 70, 150);
    r.tool(15);
    r.draw(80, 110, 140, 150);
    r.tool(14);
    r.click(28, 274);
    r.draw(220, 60, 250, 90);
    r.click(28, 294);
    r.draw(260, 60, 291, 91);
    r.tool(7);
    for i in 0..12 {
        r.click(16 + 13 * (i % 3), 249 + 16 * (i / 3));
        r.draw(10 + 25 * i, 165, 25 + 25 * i, 185);
    }
    r.tool(10);
    r.click(28, 250);
    r.tool(11);
    r.draw(10, 200, 80, 230);
    r.draw(30, 230, 30, 235);
    r.draw(60, 195, 60, 190);
    r.click(28, 272);
    r.draw(100, 200, 180, 230);
    r.draw(130, 235, 130, 236);
    r.draw(150, 195, 150, 194);
    r.tool(6);
    r.draw(200, 200, 230, 235);
    r.go(600, 400);
    save("scene", r.app.render());
    r.tool(1);
    r.draw(65, 55, 146, 105);
    r.go(600, 400);
    save("select", r.app.render());
    r.tool(9);
    r.draw(20, 120, 180, 180);
    r.app.key(oxidepaint::app::Key::Char('a'), Mods::default());
    r.app.key(oxidepaint::app::Key::Char('b'), Mods::default());
    r.go(600, 400);
    save("text", r.app.render());
    save("fonts", r.app.render_panel(Panel::Fonts));
    r.app.finish();
    r.tool(5);
    r.click(28, 282);
    r.app.show_grid = true;
    r.go(600, 400);
    save("grid", r.app.render());
    save("thumb", r.app.render_panel(Panel::Thumb));
}
