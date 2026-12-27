//! Next to the bar while it is being edited: what can be put on it, and how big everything is.
use super::settings::island_name;
use crate::state::*;
use crate::ui::*;
use smooth_core::config::{Island, Size};
use smooth_core::i18n::tr;
use smooth_core::rect;
use std::rc::Rc;

pub const TITLE: &str = "Edit the bar";
const PAD: f32 = 20.0;
const COLS: usize = 4;
const CARD: f32 = 58.0;

/// Not on the bar yet. Tray icons come with their pins.
fn hidden(st: &State) -> Vec<Island> {
    Island::ALL.iter().copied().filter(|i| *i != Island::Tray && !st.cfg.bar.order.contains(i)).collect()
}
fn glyph(i: Island) -> char {
    match i {
        Island::Memory => g::MEMORY,
        Island::Cpu => g::CPU,
        Island::Disk => g::DISK,
        Island::Network => g::NETWORK,
        Island::Ai => g::BOLT,
        Island::Github => g::CODE,
        Island::ScreenTime => g::CLOCK,
        Island::Prayer => g::MOSQUE,
        Island::Wallpaper => g::PICTURE,
        Island::ShowDesktop => g::SCREEN,
        Island::System => g::SETTINGS,
        Island::Status | Island::Tray | Island::Pill | Island::Apps => g::APPS,
    }
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let rows = hidden(st).len().div_ceil(COLS).max(1) as f32;
    (640f32.min(ctx.w - 24.0), PAD * 2.0 + 36.0 + 26.0 + 30.0 + rows * CARD + 10.0 + 38.0)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(36.0);
    ui.button(head.cut_right(84.0).center(84.0, 34.0), None, "Done", Kind::Primary, Act::Close);
    ui.text(TITLE, head, 18.0, 600, c.text);
    ui.text("Drag to move. Pull the blue corner to resize. Click one to choose its screens.", a.cut_top(26.0), 12.5, 400, c.dim);
    ui.text("Add to the bar", a.cut_top(30.0), 12.5, 600, c.dim);
    let hidden = hidden(st);
    if hidden.is_empty() {
        ui.center("Everything is on the bar", a.cut_top(CARD), 13.0, 400, c.faint);
    }
    for row in hidden.chunks(COLS) {
        for (&i, r) in row.iter().zip(a.cut_top(CARD).columns(COLS, 8.0)) {
            let r = rect(r.x, r.y, r.w, CARD - 8.0);
            ui.p.fill(r, 15.0, c.card);
            let mut q = r.inset(10.0, 0.0);
            let round = q.cut_left(30.0).center(30.0, 30.0);
            ui.p.circle(round.cx(), round.cy(), 15.0, c.track);
            ui.p.icon(glyph(i), round, 14.0, c.text);
            q.cut_left(8.0);
            ui.p.icon(g::ADD, q.cut_right(14.0), 11.0, c.accent);
            ui.text(island_name(i), q, 12.5, 600, c.text);
            ui.spot(r, island_name(i), 15.0, Act::Set(Rc::new(move |c| c.bar.show(i, true))));
        }
    }
    a.cut_top(10.0);
    let mut foot = a.cut_top(38.0);
    ui.button(foot.cut_right(130.0).center(130.0, 34.0), None, "More settings", Kind::Normal, Act::Open(What::Settings(Page::Bar)));
    foot.cut_right(16.0);
    ui.text(tr("Size"), foot.cut_left(56.0), 13.0, 600, c.text);
    let now = st.cfg.general.size;
    let sizes = [(tr("Small"), Size::Small), (tr("Normal"), Size::Normal), (tr("Large"), Size::Large), (tr("Larger"), Size::Larger)];
    let items = sizes.map(|(n, s)| (n.to_string(), now == s, Act::Set(Rc::new(move |c| c.general.size = s))));
    ui.segments(foot, &items);
}
