//! Preferences kept between runs, stored as `key=value` lines.

use crate::app::App;
use crate::surface::Rect;
use std::path::PathBuf;

/// Window placement; everything else lives in [`App`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub rect: Rect,
    pub maximized: bool,
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n")
}
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => out.push(if it.next() == Some('n') { '\n' } else { '\\' }),
            c => out.push(c),
        }
    }
    out
}

pub fn save(app: &App, at: Placement) -> String {
    let r = at.rect;
    let on = |b: bool| b as u8;
    let mut s = format!(
        "window={},{},{},{}\nmaximized={}\ntools={}\ncolors={}\nstatus={}\nfonts={}\ngrid={}\ntools_float={}\ncolors_float={}\n\
         tools_right={}\ncolors_top={}\nunits={}\npicture={},{}\n",
        r.x,
        r.y,
        r.w,
        r.h,
        on(at.maximized),
        on(app.show_tools),
        on(app.show_colors),
        on(app.show_status),
        on(app.show_fonts),
        on(app.show_grid),
        on(app.tools_float),
        on(app.colors_float),
        on(app.tools_right),
        on(app.colors_top),
        app.units,
        app.new_size.0,
        app.new_size.1,
    );
    let f = &app.font_spec;
    s += &format!("font={},{},{},{},{}\n", f.size, on(f.bold), on(f.italic), on(f.underline), escape(&f.name));
    s += &format!("smooth={}\n", on(f.smooth));
    let custom: Vec<String> = app.custom_colors.iter().map(|c| format!("{c:06X}")).collect();
    s += &format!("custom={}\n", custom.join(","));
    for p in &app.recent {
        s += &format!("recent={}\n", escape(&p.to_string_lossy()));
    }
    s
}

/// Applies saved preferences, ignoring anything malformed.
pub fn load(text: &str, app: &mut App) -> Option<Placement> {
    let mut at = None;
    let mut maximized = false;
    app.recent.clear();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let on = v == "1";
        let nums = || v.split(',').map(|n| n.trim().parse::<i32>().ok()).collect::<Option<Vec<_>>>();
        match k {
            "window" => {
                if let Some([x, y, w, h]) = nums().as_deref() {
                    if (100..20000).contains(w) && (100..20000).contains(h) {
                        at = Some(Rect::new(*x, *y, *w, *h));
                    }
                }
            }
            "maximized" => maximized = on,
            "tools" => app.show_tools = on,
            "colors" => app.show_colors = on,
            "status" => app.show_status = on,
            "fonts" => app.show_fonts = on,
            "grid" => app.show_grid = on,
            "tools_float" => app.tools_float = on,
            "colors_float" => app.colors_float = on,
            "tools_right" => app.tools_right = on,
            "colors_top" => app.colors_top = on,
            "units" => app.units = v.parse().unwrap_or(2).min(2),
            "picture" => {
                if let Some([w, h]) = nums().as_deref() {
                    if (1..=8192).contains(w) && (1..=8192).contains(h) {
                        app.new_size = (*w, *h);
                    }
                }
            }
            "font" => {
                let p: Vec<&str> = v.splitn(5, ',').collect();
                if let [size, b, i, u, name] = p[..] {
                    if let Some(size) = size.parse().ok().filter(|s| (1..=500).contains(s)) {
                        let f = &mut app.font_spec;
                        (f.size, f.bold, f.italic, f.underline) = (size, b == "1", i == "1", u == "1");
                        f.name = unescape(name);
                    }
                }
            }
            "smooth" => app.font_spec.smooth = on,
            "custom" => {
                for (slot, c) in app.custom_colors.iter_mut().zip(v.split(',')) {
                    if let Ok(c) = u32::from_str_radix(c, 16) {
                        *slot = c & 0xFFFFFF;
                    }
                }
            }
            "recent" if app.recent.len() < 4 => app.recent.push(PathBuf::from(unescape(v))),
            _ => {}
        }
    }
    at.map(|rect| Placement { rect, maximized })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut a = App::new(crate::art::builtin());
        a.show_status = false;
        a.tools_right = true;
        a.units = 1;
        a.new_size = (123, 456);
        a.custom_colors[3] = 0x12AB34;
        a.font_spec.name = "Odd\\name, with\nbreaks".into();
        a.font_spec.italic = true;
        a.font_spec.smooth = false;
        a.recent = vec!["/tmp/a=b,c.bmp".into(), "/tmp/new\nline.bmp".into()];
        let at = Placement { rect: Rect::new(-20, 40, 700, 500), maximized: true };
        let text = save(&a, at);
        let mut b = App::new(crate::art::builtin());
        assert_eq!(load(&text, &mut b), Some(at));
        assert_eq!(save(&b, at), text);
        assert_eq!(b.recent, a.recent);
        assert_eq!(b.font_spec, a.font_spec);
    }

    #[test]
    fn rubbish_is_ignored() {
        let mut a = App::new(crate::art::builtin());
        let before = save(&a, Placement { rect: Rect::new(0, 0, 200, 200), maximized: false });
        assert_eq!(load("window=1,2\nunits=x\npicture=0,-4\nfont=\ncustom=zz\n=\n\u{0}", &mut a), None);
        assert_eq!(save(&a, Placement { rect: Rect::new(0, 0, 200, 200), maximized: false }), before);
    }
}
