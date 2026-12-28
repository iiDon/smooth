//! Every window on its screen, side by side: one click opens it, and it can be dragged to another screen.
use crate::layout::STRIP;
use crate::state::*;
use crate::ui::*;
use smooth_core::color::Color;
use smooth_core::i18n::tr;
use smooth_core::layout::spread;
use smooth_core::rect;

const PAD: f32 = 44.0;
const GAP: f32 = 30.0;
/// The desktop: how high its picture is, and how far from the top of the screen. Always there, whatever is open.
const DESK: f32 = 118.0;
const TOP: f32 = 22.0;
/// The name under a window.
const NAME: f32 = 34.0;

pub fn size(ctx: Ctx) -> (f32, f32) {
    // The bar stays where it is.
    (ctx.w, ctx.h - STRIP)
}

pub fn draw(ui: &mut Ui) {
    let (st, c, monitor) = (ui.st, ui.c, ui.ctx.monitor);
    let a = ui.p.area();
    if st.hauled.is_some_and(|h| h.1 == Some(monitor)) {
        let r = a.inset(10.0, 10.0);
        ui.p.fill(r, 22.0, c.accent.alpha(0.1));
        ui.p.stroke(r, 22.0, 3.0, c.accent);
    }
    let win = |h: &isize| st.wins.iter().find(|w| w.hwnd == *h && w.monitor == monitor);
    let here: Vec<_> = st.spread.iter().filter_map(|h| Some((win(h)?, *st.frames.get(h)?))).collect();
    let chosen = st.switch.get(st.selected).copied();
    let mut rest = a;
    if let Some((h, _)) = st.desktop {
        rest.cut_top(TOP + DESK + NAME - PAD + GAP);
        let w = (DESK * ui.ctx.w / ui.ctx.h).round();
        let r = rect((a.cx() - w / 2.0).round(), a.y + TOP, w, DESK);
        let on = chosen == Some(h);
        if on {
            ui.out.ring = Some((r.inset(-6.0, -6.0), 15.0));
        }
        let s = ui.spot(rect(r.x, r.y, r.w, r.h + NAME), "Desktop", 12.0, Act::Window(h));
        s.role = Role::Radio(on);
        s.glow = None;
        // Until its live picture is there, and if there is none.
        match &st.wallpaper {
            Some(b) => ui.p.image(b, r, 9.0, 1.0),
            None => ui.p.fill(r, 9.0, c.card),
        }
        ui.out.thumbs.push((h, r));
        ui.center("Desktop", rect(r.x, r.bottom() + 9.0, r.w, 20.0), 13.0, if on { 600 } else { 400 }, if on { Color::WHITE } else { Color::WHITE.alpha(0.78) });
    }
    if here.is_empty() {
        return ui.empty(rest, g::WINDOW, tr("No windows"), "");
    }
    let frames: Vec<_> = here.iter().map(|w| w.1).collect();
    for ((w, _), r) in here.iter().zip(spread(&frames, rest.inset(PAD, PAD), GAP, NAME, 0.86)) {
        let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
        let on = chosen == Some(w.hwnd);
        let held = st.hauled.is_some_and(|h| h.0 == w.hwnd);
        if on && !held {
            ui.out.ring = Some((r.inset(-6.0, -6.0), 15.0));
        }
        let s = ui.spot(rect(r.x, r.y, r.w, r.h + NAME), &w.title, 12.0, Act::Window(w.hwnd));
        s.role = Role::Radio(on);
        s.glow = None;
        if st.over == Some(w.hwnd) {
            ui.p.stroke(r.inset(-7.0, -7.0), 16.0, 3.0, c.accent);
        }
        if held {
            ui.p.stroke(r, 10.0, 1.5, c.line);
            continue;
        }
        if w.minimized {
            ui.p.fill(r, 10.0, c.card);
            let d = r.h.min(r.w).min(150.0) * 0.5;
            ui.picture(&IconRef::App(id.clone()), r.center(d, d));
        }
        ui.out.thumbs.push((w.hwnd, r));
        let (size, weight) = (13.0, if on { 600 } else { 400 });
        let wide = ui.p.measure(&w.title, size, weight).min((r.w - 26.0).max(60.0)).ceil() + 1.0;
        let mut line = rect(r.cx() - (wide + 24.0) / 2.0, r.bottom() + 9.0, wide + 24.0, 20.0);
        ui.picture(&IconRef::App(id), line.cut_left(18.0).center(18.0, 18.0));
        line.cut_left(6.0);
        // On the darkened desktop, in the light theme too.
        ui.text(&w.title, line, size, weight, if on { Color::WHITE } else { Color::WHITE.alpha(0.78) });
    }
    // The one in front lies on top while they fly.
    ui.out.thumbs.sort_by_key(|t| std::cmp::Reverse(st.wins.iter().position(|w| w.hwnd == t.0).unwrap_or(usize::MAX)));
}
