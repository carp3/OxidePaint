//! Drives the program the way the window layer does: with mouse events,
//! keys and commands, checking pixels and state.

use oxidepaint::app::*;
use oxidepaint::dialog::{Act, CANCEL, NO, OK};
use oxidepaint::dialogs::{Buttons, Modal};
use oxidepaint::image::Bitmap;
use oxidepaint::menu::{Item, id};
use oxidepaint::surface::Rect;

const M: Mods = Mods { shift: false, ctrl: false };

fn app() -> App {
    let mut a = App::new(oxidepaint::art::builtin());
    a.doc = Bitmap::new(200, 150, 0xFFFFFF);
    a
}

/// Drags through picture coordinates.
fn drag(a: &mut App, btn: Btn, pts: &[(i32, i32)]) -> Option<Req> {
    let at = |a: &App, p| {
        let v = a.to_view(p);
        (v.0 + a.zoom / 2, v.1 + a.zoom / 2)
    };
    let p = at(a, pts[0]);
    let mut req = a.mouse_down(p.0, p.1, btn, M, 1);
    for &q in pts {
        let p = at(a, q);
        a.mouse_move(p.0, p.1, M);
    }
    let p = at(a, pts[pts.len() - 1]);
    req = a.mouse_up(p.0, p.1, M).or(req);
    req
}

fn ink(a: &App) -> usize {
    a.doc.px.iter().filter(|&&p| p != 0xFFFFFF).count()
}

#[test]
fn pencil_draws_and_undo_keeps_three_steps() {
    let mut a = app();
    for y in 0..5 {
        drag(&mut a, Btn::Left, &[(10, 10 + y * 10), (30, 10 + y * 10)]);
    }
    assert_eq!(ink(&a), 5 * 21);
    assert!(a.modified);
    for _ in 0..5 {
        a.run(id::UNDO);
    }
    assert_eq!(ink(&a), 2 * 21);
    a.run(id::REPEAT);
    assert_eq!(ink(&a), 3 * 21);
}

#[test]
fn right_button_draws_in_the_background_color() {
    let mut a = app();
    a.bg = 0xFF0000;
    drag(&mut a, Btn::Right, &[(5, 5), (5, 9)]);
    assert_eq!(a.doc.get(5, 7), 0xFF0000);
}

#[test]
fn rectangles_stop_short_of_the_last_pixel() {
    let mut a = app();
    a.set_tool(Tool::Rect);
    drag(&mut a, Btn::Left, &[(20, 20), (40, 30)]);
    assert_eq!((a.doc.get(20, 20), a.doc.get(39, 29)), (0, 0));
    assert_eq!((a.doc.get(40, 25), a.doc.get(30, 30)), (0xFFFFFF, 0xFFFFFF));
    assert_eq!(ink(&a), 2 * 20 + 2 * 8);
}

#[test]
fn a_curve_takes_two_bends() {
    let mut a = app();
    a.set_tool(Tool::Curve);
    drag(&mut a, Btn::Left, &[(10, 50), (100, 50)]);
    assert_eq!(ink(&a), 0, "not final yet");
    drag(&mut a, Btn::Left, &[(30, 10), (30, 10)]);
    drag(&mut a, Btn::Left, &[(80, 90), (80, 90)]);
    assert!(ink(&a) > 90);
    assert!((0..200).any(|x| a.doc.get(x, 40) == 0) && (0..200).any(|x| a.doc.get(x, 60) == 0), "an S shape");
}

#[test]
fn a_selection_moves_pixels_and_leaves_background() {
    let mut a = app();
    a.doc.fill(Rect::new(10, 10, 10, 10), 0x0000FF);
    a.bg = 0x00FF00;
    a.set_tool(Tool::Select);
    drag(&mut a, Btn::Left, &[(10, 10), (19, 19)]);
    assert_eq!(a.sel.as_ref().map(|s| s.rect), Some(Rect::new(10, 10, 10, 10)));
    drag(&mut a, Btn::Left, &[(12, 12), (62, 42)]);
    a.finish();
    assert_eq!(a.doc.get(60, 40), 0x0000FF);
    assert_eq!(a.doc.get(12, 12), 0x00FF00);
}

#[test]
fn cut_copy_and_clear_need_a_selection() {
    let mut a = app();
    for c in [id::CUT, id::COPY, id::CLEAR_SEL, id::COPY_TO, id::UNDO, id::WALL_TILED] {
        assert!(!a.state(c).0, "{c}");
    }
    a.run(id::SELECT_ALL);
    assert!(a.state(id::COPY).0);
    assert_eq!(a.selected_image().map(|b| (b.w, b.h)), Some((200, 150)));
}

#[test]
fn pasting_something_large_can_grow_the_picture() {
    let mut a = app();
    a.paste(Bitmap::new(300, 40, 0x123456), true);
    assert_eq!((a.doc.w, a.doc.h), (300, 150));
    a.finish();
    assert_eq!(a.doc.get(299, 39), 0x123456);
}

#[test]
fn text_is_placed_when_clicking_elsewhere() {
    let mut a = app();
    a.set_tool(Tool::Text);
    drag(&mut a, Btn::Left, &[(10, 10), (120, 60)]);
    assert!(a.text.is_some());
    for c in "Paint".chars() {
        a.key(Key::Char(c), M);
    }
    assert_eq!(ink(&a), 0);
    a.key(Key::Escape, M);
    assert!(a.text.is_none() && ink(&a) > 20);
    a.run(id::UNDO);
    assert_eq!(ink(&a), 0);
}

#[test]
fn zooming_keeps_the_corner_and_offers_the_grid() {
    let mut a = app();
    assert!(!a.state(id::SHOW_GRID).0);
    a.run(id::ZOOM_LARGE);
    assert_eq!((a.zoom, a.scroll), (4, (0, 0)));
    assert!(a.state(id::SHOW_GRID).0);
    drag(&mut a, Btn::Left, &[(3, 3), (3, 3)]);
    assert_eq!(ink(&a), 1);
}

#[test]
fn picking_a_color_returns_to_the_last_tool() {
    let mut a = app();
    a.doc.put(50, 50, 0xABCDEF);
    a.set_tool(Tool::Brush);
    a.set_tool(Tool::Pick);
    drag(&mut a, Btn::Left, &[(50, 50), (50, 50)]);
    assert_eq!((a.fg, a.tool == Tool::Brush), (0xABCDEF, true));
}

#[test]
fn the_title_bar_asks_for_window_work() {
    let mut a = app();
    let c = a.caption();
    assert_eq!(a.mouse_down(c.x + 100, c.y + 5, Btn::Left, M, 1), Some(Req::MoveWindow));
    assert_eq!(a.mouse_down(c.x + 100, c.y + 5, Btn::Left, M, 2), Some(Req::ToggleZoom));
    assert_eq!(a.mouse_down(c.x + 5, c.y + 5, Btn::Left, M, 1), Some(Req::SystemMenu));
    assert_eq!(a.mouse_down(a.w - 1, a.h - 1, Btn::Left, M, 1), Some(Req::SizeWindow(1, 1)));
    let r = a.menu_rects()[2];
    assert_eq!(a.mouse_down(r.x + 3, r.y + 3, Btn::Left, M, 1), Some(Req::MenuBar(2)));
    // The close button acts on release, and only when still on it.
    a.mouse_down(c.right() - 10, c.y + 8, Btn::Left, M, 1);
    assert_eq!(a.mouse_up(c.x + 50, c.y + 8, M), None);
    a.mouse_down(c.right() - 10, c.y + 8, Btn::Left, M, 1);
    assert_eq!(a.mouse_up(c.right() - 10, c.y + 8, M), Some(Req::Cmd(id::EXIT)));
}

#[test]
fn flip_dialog_flips() {
    let mut a = app();
    a.doc.put(0, 0, 0);
    let mut m = Modal::flip();
    assert!(matches!(m.command(&mut a, OK), Act::End(true)));
    assert_eq!((a.doc.get(0, 0), a.doc.get(199, 0)), (0xFFFFFF, 0));
}

#[test]
fn attributes_resize_and_reject_nonsense() {
    let mut a = app();
    let mut m = Modal::attributes(&a, None);
    m.dlg.set_text(100, "0");
    m.command(&mut a, 100);
    assert!(matches!(m.command(&mut a, OK), Act::Alert(_)));
    m.dlg.set_text(100, "320");
    m.command(&mut a, 100);
    assert!(matches!(m.command(&mut a, OK), Act::End(true)));
    assert_eq!((a.doc.w, a.doc.h, a.new_size), (320, 150, (320, 150)));
}

#[test]
fn message_boxes_report_the_button() {
    let mut a = app();
    for b in [NO, CANCEL] {
        let mut m = Modal::message("Save changes to untitled?", Buttons::YesNoCancel, &a.font);
        assert!(matches!(m.command(&mut a, b), Act::End(_)));
        assert_eq!(m.result, b);
    }
}

#[test]
fn bars_can_be_hidden_and_undocked() {
    let mut a = app();
    let before = a.view();
    a.run(id::TOOL_BOX);
    a.run(id::COLOR_BOX);
    a.run(id::STATUS_BAR);
    let v = a.view();
    assert!(v.w > before.w && v.h > before.h);
    a.run(id::TOOL_BOX);
    a.toggle_dock(Panel::Tools);
    assert!(a.panel_visible(Panel::Tools));
    assert_eq!(a.view().w, v.w);
}

#[test]
fn nothing_breaks_at_any_window_size() {
    let mut a = app();
    a.run(id::ZOOM_LARGE);
    for (w, h) in [(200, 150), (201, 700), (900, 150), (333, 222), (1500, 900)] {
        (a.w, a.h) = (w, h);
        a.clamp_scroll();
        let s = a.render();
        assert_eq!((s.w, s.h), (w, h));
    }
}

#[test]
fn menus_reflect_state() {
    let mut a = app();
    a.run(id::DRAW_OPAQUE);
    let menus = a.menus();
    let find = |want: u32| {
        menus.iter().flatten().find_map(|i| match i {
            Item::Cmd { id, enabled, checked, .. } if *id == want => Some((*enabled, *checked)),
            _ => None,
        })
    };
    assert_eq!(find(id::DRAW_OPAQUE), Some((true, false)));
    assert_eq!(find(id::TOOL_BOX), Some((true, true)));
    assert_eq!(find(id::PASTE), Some((false, false)));
}

#[test]
fn the_fonts_window_comes_back_with_the_text_tool() {
    let mut a = app();
    a.show_fonts = false;
    a.set_tool(Tool::Text);
    drag(&mut a, Btn::Left, &[(10, 10), (120, 60)]);
    assert!(a.panel_visible(Panel::Fonts));
    a.close_panel(Panel::Fonts);
    a.key(Key::Char('x'), M);
    assert!(!a.panel_visible(Panel::Fonts), "stays closed while typing");
    a.set_tool(Tool::Text);
    drag(&mut a, Btn::Left, &[(10, 80), (120, 120)]);
    assert!(a.panel_visible(Panel::Fonts));
}
