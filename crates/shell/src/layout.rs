//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island};
use smooth_core::layout::{fit_apps, grow, row, Item, Placed};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for the bar.
pub const STRIP: f32 = bar::PILL_H + MARGIN * 2.0 - 4.0;

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    let order = &st.cfg.bar.order;
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    let mut items: Vec<_> = order.iter().filter(|i| st.island_on(**i, ctx.monitor)).map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).collect();
    // Keep the user's position in the order even when all favourite apps are closed.
    items.retain(|i| i.kind != Island::Tray || i.w > 0.0);
    // The apps take what the others leave.
    let n = st.tasks_on(ctx.monitor).len();
    let places = st.app_places(ctx.monitor);
    // Without the Start mark there may be nothing at all to show.
    items.retain(|i| i.kind != Island::Apps || bar::has_apps(st, ctx.monitor));
    // One place of a fixed number goes to the arrow, if they are not enough.
    let want = if places > 0 && n > places { places - 1 } else { n };
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        let (least, room) = (10.0 + bar::SLOT * st.cfg.bar.before_apps() as f32, ctx.w - MARGIN * 2.0 - others);
        ctx.apps = fit_apps(n, bar::SLOT, least, room).min(want);
        // Empty places are the first to go.
        ctx.places = places.min(((room - least) / bar::SLOT).max(0.0) as usize);
        if ctx.apps >= want.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !i.kind.fixed()).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    // At the end of the row, the button for the desktop goes to the corner, where Windows has its own. The rest stays in the middle.
    let corner = items.pop_if(|i| i.kind == Island::ShowDesktop).map(|i| Placed { kind: i.kind, x: (ctx.w - MARGIN - i.w).floor(), w: i.w });
    let mut placed = row(&items, ctx.w, GAP);
    let corner = corner.filter(|c| {
        let room = placed.last().is_none_or(|p| p.x + p.w + GAP <= c.x);
        if !room {
            items.push(Item { kind: c.kind, w: c.w });
            placed = row(&items, ctx.w, GAP);
        }
        room
    });
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the pill.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match at.cmp(&mid) {
            Ordering::Less => 1.0,
            Ordering::Equal => 0.5,
            Ordering::Greater => 0.0,
        };
        placed = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
    }
    // Like everything next to a panel, it leaves when there is no room for both.
    placed.extend(corner.filter(|c| placed.last().is_none_or(|p| p.x + p.w + GAP <= c.x)));
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let line = if bottom { ctx.h - MARGIN - bar::PILL_H / 2.0 } else { MARGIN + bar::PILL_H / 2.0 };
    let place = |p: Placed<Island>| {
        let rest = if p.kind == Island::Pill { bar::PILL_H } else { bar::H };
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ => bar::H,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { line + rest / 2.0 - h } else { line - rest / 2.0 }, p.w, h))
    };
    placed.into_iter().map(place).collect()
}

/// Keep the whole row clear, even when a notification makes the pill taller.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let gap = if st.cfg.bar.magnify { 17.0 } else { 15.0 };
    let inset = MARGIN + bar::PILL_H + gap;
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min((ctx.h - inset - MARGIN).max(1.0));
    let x = (from.cx() - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if st.cfg.bar.edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let bottom = ctx.h - MARGIN - bar::PILL_H;
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(MARGIN + bar::PILL_H - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    if if bottom { y > ctx.h - STRIP } else { y < STRIP } {
        return above(st, ctx, rect(x, if bottom { ctx.h - STRIP } else { STRIP }, 0.0, 0.0), s, 11.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// Where the tip of a panel at `r` points when it belongs to something at `x`, with `side` units to its left and right.
/// The round corners cannot carry it.
pub fn tip(r: Rect, x: f32, side: f32) -> f32 {
    if r.w <= side * 2.0 {
        return r.cx();
    }
    x.clamp(r.x + side, r.right() - side)
}
/// Where it was dragged to, but all of it on the screen.
pub fn on_screen(ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        (Ctx { apps: 0, places: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.2);
    }

    #[test]
    fn programs_stand_beside_the_arrow_or_behind_it() {
        use crate::views::quick::{behind, beside};
        let sh = shared();
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.monitors = vec![(ctx.monitor, "A".into())];
        for i in 0..10 {
            let mut icon = smooth_platform::tray::Icon::default();
            icon.pin_key = format!("app:{i}");
            icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
            st.tray.push(icon);
        }
        let bare = bar::size(&st, &sh, ctx, Island::Status).0;
        for n in 0..=12 {
            st.cfg.bar.tray_places.insert("A".into(), n);
            let (out, rest) = (beside(&st, ctx), behind(&st, ctx));
            assert_eq!((out.len(), rest.len()), (n.min(10), 10 - n.min(10)));
            assert!(out.iter().all(|i| !rest.contains(i)));
            assert_eq!(bar::size(&st, &sh, ctx, Island::Status).0, bare + bar::BESIDE * n.min(10) as f32);
        }
        // The arrangement says which ones, and one with an island of its own is not there twice.
        st.cfg.bar.tray_places.insert("A".into(), 2);
        st.cfg.bar.tray_order = vec!["app:7".into(), "app:3".into()];
        assert_eq!(beside(&st, ctx), [7, 3]);
        st.cfg.bar.toggle_tray_pin("app:7");
        assert_eq!(beside(&st, ctx), [3, 0]);
        // One in the air opens a place, and landing there changes nothing any more.
        let wide = bar::size(&st, &sh, ctx, Island::Status).0;
        for at in 0..=2 {
            st.tray_drop = Some((ctx.monitor, crate::state::Landing::Beside(at)));
            assert_eq!(bar::size(&st, &sh, ctx, Island::Status).0, wide + bar::BESIDE);
        }
        st.tray_drop = None;
        // On another screen they are all behind the arrow.
        assert!(beside(&st, Ctx { monitor: 99, ..ctx }).is_empty());
    }

    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn popovers_clear_the_bar_on_both_edges() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            // Room for the tip that points at the button.
            assert_eq!(r.bottom(), ctx.h - MARGIN - bar::PILL_H - 15.0);
        }
    }
    #[test]
    fn the_button_for_the_desktop_goes_to_the_corner() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1536.4, 864.0);
        let before = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.order.push(Island::ShowDesktop);
        let mut after = islands(&st, &sh, &mut ctx, None);
        let (i, r) = after.pop().unwrap();
        assert_eq!((i, r.w, r.h), (Island::ShowDesktop, bar::H, bar::H));
        assert!((ctx.w - MARGIN - 1.0..=ctx.w - MARGIN).contains(&r.right()));
        assert_eq!(after, before, "the others do not make room for it");
        // It gives way to a panel that needs its place.
        for (w, stays) in [(300.0, true), (1500.0, false)] {
            let v = islands(&st, &sh, &mut ctx, Some((Island::Pill, (w, 500.0))));
            assert_eq!(v.iter().any(|(i, _)| *i == Island::ShowDesktop), stays);
        }
        // Anywhere else, and without room to stand apart, it is one of the row.
        st.cfg.bar.order.rotate_right(1);
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!((v[0].0, v[0].1.right() + GAP), (Island::ShowDesktop, v[1].1.x));
        st.cfg.bar.order.rotate_left(1);
        let w = before.last().unwrap().1.right() - before[0].1.x + 2.0 * MARGIN + GAP + bar::H;
        let v = islands(&st, &sh, &mut screen(w, 864.0).0, None);
        assert_eq!(v[v.len() - 2].1.right() + GAP, v[v.len() - 1].1.x);
    }
    #[test]
    fn every_length_is_longer_than_the_one_before() {
        let sh = shared();
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.github = vec![];
        st.screen.add(smooth_core::date::Date::of(st.now), "app", 600);
        for &i in Island::ALL {
            let mut before = 0.0;
            for &l in i.lengths().iter().filter(|l| i != Island::ScreenTime || **l != smooth_core::config::Length::Long) {
                st.cfg.bar.resize(i, l);
                let (w, h) = bar::size(&st, &sh, ctx, i);
                assert!(w > before && h == bar::H || i == Island::Tray, "{i:?} {l:?}: {w} after {before}");
                before = w;
            }
        }
    }
    #[test]
    fn the_prayers_keep_their_width_all_day() {
        use smooth_core::config::{PrayerNames, PrayerShows};
        let sh = shared();
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.show(Island::Prayer, true);
        for &names in PrayerNames::ALL {
            for &shows in PrayerShows::ALL {
                for &l in Island::Prayer.lengths() {
                    (st.cfg.prayer.names, st.cfg.prayer.shows, st.prayer) = (names, shows, None);
                    st.cfg.bar.resize(Island::Prayer, l);
                    let w = bar::size(&st, &sh, ctx, Island::Prayer).0;
                    st.cfg.prayer.found = Some((24.71, 46.68));
                    // A Thursday and a Friday.
                    for n in 0..192 {
                        st.now = smooth_core::date::Date::new(2026, 12, 24).at(n * 15);
                        st.count_prayers();
                        let now = bar::size(&st, &sh, ctx, Island::Prayer).0;
                        assert!(st.prayer.is_some() && now == w, "{names:?} {shows:?} {l:?} {n}: {now} instead of {w}");
                    }
                }
            }
        }
    }
    #[test]
    fn meters_are_of_one_width() {
        use smooth_core::config::Length;
        let sh = shared();
        let (ctx, mut st) = screen(1920.0, 1080.0);
        let all = [Island::Memory, Island::Cpu, Island::Disk];
        for l in [Length::Icon, Length::Short] {
            all.iter().for_each(|i| st.cfg.bar.resize(*i, l));
            for (cpu, used) in [(0.03, 8), (1.0, 2)] {
                (st.stats.cpu, st.stats.mem_used, st.stats.mem_total) = (cpu, used, 8);
                let w = all.map(|i| bar::size(&st, &sh, ctx, i).0);
                assert!(w[0] == w[1] && w[1] == w[2], "{l:?}: {w:?}");
            }
        }
    }
    #[test]
    fn the_pill_does_not_push_its_neighbours() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let quiet = islands(&st, &sh, &mut ctx, None);
        st.volume_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
        assert_eq!(islands(&st, &sh, &mut ctx, None), quiet);
        st.volume_until = None;
        let note = smooth_platform::notify::Note { id: 1, app: "Chat".into(), aumid: String::new(), title: "A long title ".repeat(9), body: "And more to say".into(), at: 0, face: None, link: None };
        st.toast = Some(crate::state::Toast { note, until: std::time::Instant::now() + std::time::Duration::from_secs(60), to: crate::state::To::Sender });
        assert_eq!(islands(&st, &sh, &mut ctx, None), quiet);
    }
    #[test]
    fn apps_have_the_places_they_were_given() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.monitors = vec![(0, "A".into()), (7, "B".into())];
        let open = |st: &mut State, n: usize| st.tasks = (0..n).map(|i| smooth_core::tasks::Task { id: format!("a{i}"), windows: vec![], pinned: true }).collect();
        let row = |ctx: &mut Ctx, st: &State| islands(st, &sh, ctx, None);
        open(&mut st, 5);
        let tight = row(&mut ctx, &st);
        st.cfg.bar.app_places.insert("A".into(), 9);
        let roomy = row(&mut ctx, &st);
        let apps = |v: &[(Island, Rect)]| v.iter().find(|i| i.0 == Island::Apps).unwrap().1.w;
        assert_eq!((apps(&roomy) - apps(&tight), ctx.apps), (4.0 * bar::SLOT, 5));
        // Neither more nor fewer apps move anything.
        for n in [0, 3, 9, 14] {
            open(&mut st, n);
            assert_eq!(row(&mut ctx, &st), roomy, "{n} apps");
            assert_eq!(ctx.apps, if n > 9 { 8 } else { n });
        }
        // Another screen has its own number, and on a small one the empty places go first.
        open(&mut st, 5);
        ctx.monitor = 7;
        assert_eq!(row(&mut ctx, &st), tight);
        st.cfg.bar.app_places.insert("A".into(), 60);
        for w in [1920.0, 1366.0, 1100.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = row(&mut ctx, &st);
            assert!(ctx.apps == 5 && v[0].1.x >= 0.0 && v[v.len() - 1].1.right() <= w, "{w}: {v:?}");
        }
    }
    #[test]
    fn the_start_mark_can_go() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.monitors = vec![(0, "A".into())];
        let apps = |ctx: &mut Ctx, st: &State| islands(st, &sh, ctx, None).iter().find(|i| i.0 == Island::Apps).map(|i| i.1.w);
        st.tasks = (0..3).map(|i| smooth_core::tasks::Task { id: format!("a{i}"), windows: vec![], pinned: true }).collect();
        let with = apps(&mut ctx, &st).unwrap();
        st.cfg.bar.start_mark = false;
        assert_eq!((apps(&mut ctx, &st), ctx.apps), (Some(with - bar::SLOT), 3));
        st.tasks.clear();
        assert_eq!(apps(&mut ctx, &st), None, "nothing is left of it on a screen without apps");
        st.editing = true;
        assert_eq!(apps(&mut ctx, &st), Some(10.0 + bar::SLOT), "but it can be edited");
        (st.editing, _) = (false, st.cfg.bar.app_places.insert("A".into(), 6));
        assert_eq!(apps(&mut ctx, &st), Some(10.0 + 6.0 * bar::SLOT));
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        // One that may stand apart from the row has a test of its own.
        st.cfg.bar.order = Island::ALL.iter().copied().filter(|i| *i != Island::ShowDesktop).collect();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn a_tip_points_at_its_button_but_leaves_the_corners_alone() {
        let r = rect(100.0, 50.0, 300.0, 200.0);
        assert_eq!([220.0, 90.0, 900.0].map(|x| tip(r, x, 39.0)), [220.0, 139.0, 361.0]);
        assert_eq!(tip(rect(10.0, 0.0, 20.0, 20.0), 12.0, 17.0), 20.0, "a narrow one has it in the middle");
    }
    #[test]
    fn a_dragged_panel_stays_on_the_screen() {
        let (ctx, _) = screen(1366.0, 768.0);
        let s = (880.0, 620.0);
        assert_eq!(on_screen(ctx, 100.0, 50.0, s), rect(100.0, 50.0, s.0, s.1));
        for (x, y) in [(-500.0, -500.0), (5000.0, 5000.0)] {
            let r = on_screen(ctx, x, y, s);
            assert!(r.x >= MARGIN && r.y >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h - MARGIN, "{r:?}");
        }
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
