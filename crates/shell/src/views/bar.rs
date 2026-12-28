//! The bar: the islands and the pill at rest.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::Align;
use smooth_core::agents::Phase;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Ai, Count, Detail, DiskShows, Edge, Island, Length, Opens, PrayerNames, PrayerShows};
use smooth_core::date::{countdown, minutes, Date};
use smooth_core::feeds::Sky;
use smooth_core::i18n::{plural, span, tr, weekday_short};
use smooth_core::prayer::{self, Between, Prayer, Tells};
use smooth_core::{rect, Rect};

pub const H: f32 = 40.0;
/// As high as everything else on the bar, whatever it shows.
pub const PILL_H: f32 = H;
/// Where two lines of text go.
const LINES: (f32, f32) = (3.0, 20.0);
/// Room for a program in the background, beside the arrow.
pub const BESIDE: f32 = 28.0;
/// The least room for an app.
pub const SLOT: f32 = smooth_core::config::Bar::SLOT;
/// The sprite of the mark, among those of the apps.
const START: &str = "start:";
/// The picture of a screenshot in the pill.
const SHOT_H: f32 = 34.0;
const SHOT_GAP: f32 = 6.0;
pub const SHOT_ROUND: f32 = 10.0;
pub const CODE_SIZE: (f32, f32) = (400.0, 196.0);

/// Lays things out from left to right. Without a painter it only measures.
struct Flow<'u, 'a, 'p> {
    ui: Option<&'u mut Ui<'a, 'p>>,
    sh: &'u Shared,
    c: Palette,
    x: f32,
    h: f32,
}
impl<'a, 'p> Flow<'_, 'a, 'p> {
    fn add(&mut self, w: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let r = rect(self.x, 0.0, w, self.h);
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
        self.x += w;
    }
    fn gap(&mut self, w: f32) {
        self.x += w;
    }
    fn text(&mut self, s: &str, size: f32, weight: u16, col: Color) {
        self.sized(s, s, size, weight, col);
    }
    /// Text in the space `like` would take, so that the island does not twitch with every digit.
    fn sized(&mut self, s: &str, like: &str, size: f32, weight: u16, col: Color) {
        let w = self.sh.measure(s, size, weight, None).0.max(self.sh.measure(like, size, weight, None).0).ceil() + 1.0;
        self.add(w, |ui, r| ui.text(s, r, size, weight, col));
    }
    fn icon(&mut self, glyph: char, size: f32, col: Color) {
        self.add(size + 2.0, |ui, r| ui.p.icon(glyph, r, size, col));
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> (f32, f32) {
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h: H };
    island(&mut f, st, ctx, i);
    (f.x.ceil(), H)
}
pub fn draw(ui: &mut Ui, i: Island) {
    let (st, ctx, c, h) = (ui.st, ui.ctx, ui.c, ui.p.area().h);
    let sh = ui.p.shared();
    if let Some(whole) = whole(st, i) {
        let a = ui.p.area();
        let s = ui.spot(a, &whole.0, a.h / 2.0, whole.1);
        // While its own button is about a new version, its menu is where the menus are.
        s.alt = Act::Open(What::Menu(if i == Island::System && st.update.asks() { Menu::Hub } else { Menu::Bar }));
        s.detail = detail(st, i);
        s.take = st.shot.map(|s| s.id).filter(|_| i == Island::Pill && st.pill() == Pill::Shot);
        // Without words on it, it says them when pointed at.
        s.tip = match i {
            Island::Ai if st.cfg.ai.detail == Detail::Rings => Some(s.detail.clone()),
            Island::ShowDesktop | Island::System => Some(s.label.clone()),
            Island::Prayer => (st.cfg.bar.length(i) != Length::Long).then(|| s.detail.clone()),
            _ if st.cfg.bar.length(i) == Length::Icon => Some(if s.detail.is_empty() { s.label.clone() } else { format!("{}: {}", s.label, s.detail) }),
            _ => None,
        };
    }
    island(&mut Flow { ui: Some(&mut *ui), sh, c, x: 0.0, h }, st, ctx, i);
    if st.editing {
        handles(ui, i);
    }
}

/// While the bar is being edited an island is no button: it can be moved, pulled longer at its right end, and taken away.
fn handles(ui: &mut Ui, i: Island) {
    let (a, c) = (ui.p.area(), ui.c);
    let name = super::settings::island_name(i);
    ui.out.spots.clear();
    ui.p.stroke(a.inset(1.0, 1.0), a.h / 2.0 - 1.0, 1.4, c.accent.alpha(0.55));
    ui.spot(a, name, a.h / 2.0, Act::Open(What::Menu(Menu::Island(i)))).alt = Act::Open(What::Menu(Menu::Island(i)));
    if i == Island::Apps || i.lengths().len() > 1 {
        // On the rim itself, around its lower right corner.
        let q = a.h / 2.0;
        ui.p.arc(a.right() - q, a.cy(), q - 3.0, 4.6, 0.28, 0.47, c.accent);
        let s = ui.spot(rect(a.right() - 20.0, 0.0, 20.0, a.h), "Resize", 8.0, Act::Resize(i));
        s.detail = name.into();
        s.glow = None;
    }
    if !i.fixed() {
        let r = rect(3.0, 3.0, 17.0, 17.0);
        ui.p.circle(r.cx(), r.cy(), r.w / 2.0, c.text);
        ui.p.fill(r.center(8.0, 1.8), 0.9, if c.dark { Color::BLACK } else { Color::WHITE });
        let s = ui.spot(rect(0.0, 0.0, 22.0, a.h * 0.6), tr("Remove"), 8.0, Act::Set(std::rc::Rc::new(move |c| c.bar.show(i, false))));
        s.detail = name.into();
        s.glow = None;
    }
}

/// What an island says, in words.
fn detail(st: &State, i: Island) -> String {
    let s = &st.stats;
    match i {
        Island::Memory if s.mem_total > 0 => format!("{}, {}", percent(s.mem_used as f32 / s.mem_total as f32), bytes(s.mem_used)),
        Island::Cpu => percent(s.cpu),
        Island::Disk => s.disks.first().map_or(String::new(), |d| match st.cfg.bar.disk {
            DiskShows::Free => format!("{}: {}", d.letter, tr("{} free").replace("{}", &bytes(d.free))),
            DiskShows::Activity => format!("{}: {}", d.letter, tr("{} active").replace("{}", &percent(d.busy))),
        }),
        Island::Network => format!("{} {}, {} {}", tr("Download"), speed(s.down), tr("Upload"), speed(s.up)),
        Island::Ai => {
            let all: Vec<_> = on_bar(st).map(|(p, w)| format!("{} {}", p.name, percent(st.cfg.ai.shown(w.used / 100.0)))).collect();
            let what = if st.cfg.ai.count == Count::Left && !all.is_empty() { format!("{} ", tr("Left:")) } else { String::new() };
            what + &all.join(", ")
        }
        Island::Prayer => match prayers(st) {
            Some(b) => {
                let arabic = st.cfg.prayer.names == PrayerNames::Arabic;
                let say = |t, at| prayer::sentence(t, &st.cfg.prayer, prayer::friday(at));
                let mark = if arabic { "، " } else { ", " };

                say(Tells::Next(b.next.0, b.left), b.next.1) + mark + &say(Tells::Since(b.last.0, b.since), b.last.1)
            }
            None => "Choose where you are".into(),
        },
        Island::ScreenTime => span(st.screen.total(Date::of(st.now))),
        Island::Github => format!("{} {}", st.github.iter().find(|d| d.0 == Date::of(st.now)).map_or(0, |d| d.2), tr("today")),
        _ => String::new(),
    }
}

/// Islands that are one big button: what they are called and what they open.
fn whole(st: &State, i: Island) -> Option<(String, Act)> {
    let w = |s: &'static str| Some((tr(s).to_string(), Act::Toggle(What::Widget(i))));
    match i {
        Island::Pill => Some(match st.pill() {
            Pill::Toast => {
                let t = st.toast.as_ref()?;
                (
                    format!("{}: {}. {}", t.note.app, t.note.title, t.note.body),
                    match &t.to {
                        To::Sender => Act::NoteOpen(t.note.id),
                        To::Thread(id) => Act::Agent(id.clone()),
                        To::Update => Act::Open(What::Update),
                    },
                )
            }
            Pill::Agents => match st.busy_agents()[..] {
                [a] => (format!("{}: {}", a.title, doing(a.phase)), Act::Agent(a.id.clone())),
                _ => ("T3 Code".into(), st.t3().map_or(Act::Toggle(What::Home), |a| Act::App(a.id.clone()))),
            },
            Pill::Shot => (tr("Screenshot").into(), Act::Open(What::Shot)),
            Pill::Code => (format!("{}: {}", tr("Copy"), st.code.as_ref()?.digits), Act::CopyCode),
            Pill::Media => (st.track.as_ref().map(|t| format!("{} – {}", t.title, t.artist))?, Act::Toggle(What::Home)),
            _ => (tr("Home").to_string(), Act::Toggle(What::Home)),
        }),
        Island::Memory => w("Memory"),
        Island::Cpu => w("Processor"),
        Island::Disk => w("Disks"),
        Island::Network => w("Network"),
        Island::Ai => w("AI limits"),
        Island::Github => w("GitHub"),
        Island::ScreenTime => w("Screen time"),
        Island::Prayer if st.prayer.is_none() => Some(("Prayer times".into(), Act::Open(What::Settings(Page::Prayer)))),
        Island::Prayer => Some(("Prayer times".into(), Act::Toggle(What::Widget(i)))),
        Island::Wallpaper => w("Wallpaper"),
        Island::ShowDesktop => Some((super::settings::island_name(i).into(), Act::ShowDesktop)),
        Island::System => Some(match st.update.newer() {
            Some(r) if st.update.asks() => (tr("Update to {}").replace("{}", &r.version.to_string()), Act::Toggle(What::Update)),
            _ => (super::settings::island_name(i).into(), Act::Open(What::Menu(Menu::Hub))),
        }),
        Island::Status | Island::Apps | Island::Tray => None,
    }
}

/// The AI accounts on the bar, each with the limit that stands for it.
fn on_bar(st: &State) -> impl Iterator<Item = (&smooth_core::usage::Plan, smooth_core::usage::Window)> {
    let seats = smooth_core::usage::seats(&st.cfg.ai, &st.accounts);
    st.accounts.iter().zip(seats).filter(|x| x.1 == smooth_core::config::Seat::Bar).filter_map(|(p, _)| Some((p, p.main(st.cfg.ai.number, utc(st))?)))
}

pub fn percent(v: f32) -> String {
    smooth_core::i18n::percent((v.clamp(0.0, 1.0) * 100.0).round() as u32)
}
pub fn load_color(c: &Palette, v: f32) -> Color {
    if v > 0.92 {
        c.bad
    } else if v > 0.8 {
        c.warn
    } else {
        c.accent
    }
}
/// The empty part next to it. That is all there is to see of a limit with nothing left, so it has to say so.
pub fn load_track(c: &Palette, v: f32) -> Color {
    if v > 0.8 {
        load_color(c, v).alpha(0.3)
    } else {
        c.track
    }
}
/// How far a limit is used, in words.
pub fn limit(ai: &Ai, used: f32) -> String {
    let p = percent(ai.shown(used / 100.0));
    match ai.count {
        Count::Left => tr("{} left").replace("{}", &p),
        Count::Used => p,
    }
}
pub fn speed(v: f64) -> String {
    format!("{}{}", bytes(v as u64), tr("/s"))
}

/// How far the ring of the disk goes.
fn disk_load(st: &State, d: &smooth_platform::stats::Disk) -> f32 {
    match st.cfg.bar.disk {
        DiskShows::Free if d.total > 0 => 1.0 - d.free as f32 / d.total as f32,
        DiskShows::Free => 0.0,
        DiskShows::Activity => d.busy,
    }
}

/// How full or busy a part of the computer is, and its picture.
fn meter(st: &State, i: Island) -> Option<(f32, char)> {
    let s = &st.stats;
    match i {
        Island::Memory => Some((if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 }, g::MEMORY)),
        Island::Cpu => Some((s.cpu, g::CPU)),
        Island::Disk => Some((s.disks.first().map_or(0.0, |d| disk_load(st, d)), g::DISK)),
        _ => None,
    }
}

fn gauge(f: &mut Flow, v: f32, glyph: char) {
    let c = f.c;
    f.add(24.0, |ui, r| {
        ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, v, load_color(&c, v), c.track);
        ui.p.icon(glyph, r, 10.0, c.dim);
    });
}

pub fn prayers(st: &State) -> Option<Between> {
    st.prayer.as_ref()?.between(st.now)
}
/// Green for a while after the call, and a warning when the next one is close.
pub fn prayer_color(st: &State, c: &Palette, b: &Between) -> Color {
    match prayer::tells(b, &st.cfg.prayer) {
        Tells::Since(..) if st.cfg.prayer.shows == PrayerShows::Both => c.good,
        _ if b.left <= 10 * 60 => c.warn,
        _ => c.accent,
    }
}

/// A piece of text, and the longest it gets while the same prayer is meant.
type Word = (String, String, f32, u16, Color);
fn prayer_words(st: &State, c: &Palette, t: Tells, friday: bool, name: bool) -> Vec<Word> {
    let cfg = &st.cfg.prayer;
    // The longest time to wait is the one from Isha to Fajr.
    let (p, value, like) = match t {
        Tells::Next(p, s) => (p, prayer::length(s, cfg.names), prayer::length(10 * 3600 + 58 * 60, cfg.names)),
        Tells::Since(p, s) => {
            let most = if cfg.shows == PrayerShows::Both && st.cfg.bar.length(Island::Prayer) != Length::Long { cfg.count_up.min(58) * 60 } else { 10 * 3600 + 58 * 60 };
            (p, prayer::ago(s, cfg.names), prayer::ago(most, cfg.names))
        }
    };
    // The Arabic letters are smaller for their size.
    let (big, small) = if cfg.names == PrayerNames::Arabic { (14.0, 13.5) } else { (13.0, 12.5) };
    let mut v = vec![(value, like, big, 600, c.text)];
    if name {
        let n = p.name(cfg.names, friday).to_string();
        v.insert(0, (n.clone(), n, small, 400, c.dim));
    }
    v
}
const WORD_GAP: f32 = 5.0;

/// A ring that fills from one call to prayer to the next, and as many words as wanted. The island is always as wide
/// as its longest text, so nothing beside it moves.
fn prayer_island(f: &mut Flow, st: &State, length: Length) {
    let (c, sh) = (f.c, f.sh);
    let now = prayers(st);
    let ring = |f: &mut Flow| {
        f.add(24.0, |ui, r| {
            let (v, col) = now.as_ref().map_or((0.0, c.accent), |b| (b.share(), prayer_color(st, &c, b)));
            ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, v, col, c.track);
            ui.p.icon(g::MOSQUE, rect(r.x, r.y - 0.5, r.w, r.h), 12.0, if now.is_some() { c.text } else { c.dim });
        })
    };
    if length == Length::Icon {
        f.gap((f.h - 24.0) / 2.0);
        ring(f);
        return f.gap((f.h - 24.0) / 2.0);
    }
    let (named, both, shows) = (length != Length::Short, length == Length::Long, st.cfg.prayer.shows);
    let width = |w: &[Word]| w.iter().map(|w| sh.measure(&w.1, w.2, w.3, None).0.max(sh.measure(&w.0, w.2, w.3, None).0).ceil() + 1.0).sum::<f32>() + (w.len() as f32 - 1.0) * WORD_GAP;
    let calls = || Prayer::ALL.into_iter().filter(|p| *p != Prayer::Sunrise).flat_map(|p| [(p, false), (p, true)]);
    let widest = |t: fn(Prayer, i64) -> Tells| calls().map(|(p, fri)| width(&prayer_words(st, &c, t(p, 0), fri, named))).fold(0.0, f32::max);
    let room = match (both, shows) {
        (true, _) => widest(Tells::Next) + widest(Tells::Since) + 17.0,
        (_, PrayerShows::Both) => widest(Tells::Next).max(widest(Tells::Since)),
        (_, PrayerShows::Next) => widest(Tells::Next),
        (_, PrayerShows::Since) => widest(Tells::Since),
    };
    let mut parts: Vec<Vec<Word>> = vec![];
    if let Some(b) = &now {
        let next = prayer_words(st, &c, Tells::Next(b.next.0, b.left), prayer::friday(b.next.1), named);
        let last = prayer_words(st, &c, Tells::Since(b.last.0, b.since), prayer::friday(b.last.1), named);
        match prayer::tells(b, &st.cfg.prayer) {
            _ if both => parts.extend([next, last]),
            Tells::Next(..) => parts.push(next),
            Tells::Since(..) => parts.push(last),
        }
    } else {
        parts.push(vec![("–".into(), "–".into(), 13.0, 600, c.dim)]);
    }
    const LINE: f32 = 17.0;
    let used = parts.iter().map(|p| width(p)).sum::<f32>() + (parts.len() as f32 - 1.0) * LINE;
    let spare = ((room - used) / 2.0).max(0.0);
    // What stands beside what, from where one begins to read.
    enum Piece<'w> {
        Gap(f32),
        Ring,
        Line,
        Word(&'w Word),
    }
    let mut row = vec![Piece::Gap(10.0 + spare), Piece::Ring, Piece::Gap(8.0)];
    for (n, part) in parts.iter().enumerate() {
        row.extend((n > 0).then_some(Piece::Line));
        for (k, w) in part.iter().enumerate() {
            row.extend((k > 0).then_some(Piece::Gap(WORD_GAP)));
            row.push(Piece::Word(w));
        }
    }
    row.push(Piece::Gap(12.0 + spare));
    let arabic = st.cfg.prayer.names == PrayerNames::Arabic;
    if arabic {
        row.reverse();
    }
    let from = f.x;
    for piece in row {
        match piece {
            Piece::Gap(w) => f.gap(w),
            Piece::Ring => ring(f),
            Piece::Line => f.add(LINE, |ui, r| ui.p.fill(r.center(1.0, 14.0), 0.5, c.line)),
            Piece::Word(w) => f.add(width(std::slice::from_ref(w)), |ui, r| if arabic { ui.right(&w.0, r, w.2, w.3, w.4) } else { ui.text(&w.0, r, w.2, w.3, w.4) }),
        }
    }
    f.x = from + 10.0 + 24.0 + 8.0 + room + 12.0;
}

pub fn sky_glyph(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "☀️",
        Sky::Clear => "🌙",
        Sky::Partly if day => "⛅",
        Sky::Partly | Sky::Cloudy => "☁️",
        Sky::Fog => "🌫️",
        Sky::Rain => "🌧️",
        Sky::Snow => "🌨️",
        Sky::Storm => "⛈️",
    }
}
pub fn degrees(st: &State, t: f32) -> String {
    let t = if st.cfg.weather.units == smooth_core::config::Units::Fahrenheit { t * 1.8 + 32.0 } else { t };
    format!("{}°", t.round() as i32)
}
pub fn net_glyph(st: &State) -> char {
    let n = &st.net;
    if n.name.is_empty() {
        g::OFFLINE
    } else if n.wireless {
        g::WIFI[n.bars.min(4) as usize]
    } else {
        g::ETHERNET
    }
}
pub fn volume_glyph(st: &State) -> char {
    let s = &st.sound;
    match (s.volume * 100.0) as u32 {
        _ if s.muted => g::MUTE,
        0 => g::VOLUME[0],
        1..=33 => g::VOLUME[1],
        34..=66 => g::VOLUME[2],
        _ => g::VOLUME[3],
    }
}
pub fn battery_glyph(b: &smooth_platform::power::Battery) -> char {
    let i = (b.percent as usize + 5) / 10;
    if b.plugged {
        g::CHARGING[i.min(10)]
    } else {
        g::BATTERY[i.min(10)]
    }
}

fn pinned_tray(st: &State) -> impl Iterator<Item = usize> + '_ {
    st.cfg.bar.tray_pins.iter().filter_map(|key| st.tray.iter().position(|t| t.available() && t.pin_key == *key))
}

fn tray(f: &mut Flow, st: &State, ctx: Ctx) {
    let pins: Vec<_> = pinned_tray(st).collect();
    if pins.is_empty() {
        return;
    }
    let slots = ((ctx.w * 0.18 / 32.0) as usize).max(2);
    let visible = if pins.len() > slots { slots - 1 } else { pins.len() };
    f.gap(5.0);
    for &i in &pins[..visible] {
        f.add(32.0, |ui, r| super::quick::tray_icon(ui, i, r.center(32.0, 32.0)));
    }
    if visible < pins.len() {
        f.add(36.0, |ui, r| {
            let q = r.center(36.0, 32.0);
            ui.center(&format!("+{}", pins.len() - visible), q, 12.0, 600, ui.c.dim);
            ui.spot(q, tr("In the background"), 11.0, Act::Open(What::Quick(Quick::Main)));
        });
    }
    f.gap(5.0);
}

fn island(f: &mut Flow, st: &State, ctx: Ctx, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    let length = st.cfg.bar.length(i);
    let (short, long) = (length == Length::Short, length == Length::Long);
    match i {
        Island::Pill => {
            if length == Length::Icon {
                return f.add(H, |ui, r| pill_icon(ui, r));
            }
            // Always the same, or everything next to it would move with every song.
            let w = match length {
                Length::Long => 430.0,
                Length::Full => 300.0,
                _ => 220.0,
            };
            let from = f.x;
            let mut bare = Flow { ui: None, sh: f.sh, c, x: 0.0, h: f.h };
            pill(&mut bare, st, w);
            // A screenshot flies to a place it knows, so that one stays where it is.
            if st.pill() != Pill::Shot {
                f.gap(((w - bare.x) / 2.0).max(0.0));
            }
            pill(f, st, w);
            f.x = from + w;
            return;
        }
        Island::Apps => return apps(f, st, ctx),
        Island::Tray => return tray(f, st, ctx),
        Island::Prayer => return prayer_island(f, st, length),
        Island::ShowDesktop => return f.add(H, |ui, r| ui.p.icon(g::SCREEN, r, 18.0, c.text)),
        Island::System => return f.add(H, |ui, r| hub(ui, r)),
        Island::Status => {
            f.gap(6.0);
            let chunk = |f: &mut Flow, label: &str, detail: String, act: Act, draw: &mut dyn FnMut(&mut Flow)| {
                let from = f.x;
                // The clickable area goes under what is drawn, so reserve it first.
                f.gap(9.0);
                draw(f);
                f.gap(9.0);
                let r = rect(from, 4.0, f.x - from, f.h - 8.0);
                if let Some(ui) = &mut f.ui {
                    let s = ui.spot(r, label, 16.0, act);
                    s.alt = Act::Open(What::Menu(Menu::Bar));
                    s.detail = detail;
                }
            };
            if let Some(w) = &st.weather {
                chunk(f, tr("Weather"), degrees(st, w.temp), Act::Toggle(What::Weather), &mut |f| {
                    f.text(sky_glyph(w.sky, w.day), 14.0, 400, c.text);
                    f.gap(5.0);
                    f.text(&degrees(st, w.temp), 13.0, 600, c.text);
                });
            }
            if st.cfg.bar.tray_arrow {
                chunk(f, tr("In the background"), String::new(), Act::Toggle(What::Quick(Quick::Background)), &mut |f| {
                    let glyph = if st.cfg.bar.edge == Edge::Top { g::DOWN } else { g::UP };
                    // What is lifted off the bar can be dropped here, and it shows when that is about to happen.
                    let lifted = st.tray_held.as_ref().is_some_and(|k| super::quick::beside(st, ctx).iter().any(|i| st.tray[*i].pin_key == *k));
                    let over = st.tray_drop == Some((ctx.monitor, Landing::Behind));
                    f.add(14.0, |ui, r| {
                        if over || lifted {
                            ui.p.circle(r.cx(), r.cy(), if over { 17.0 } else { 14.0 }, c.accent.alpha(if over { 0.9 } else { 0.22 }));
                        }
                        ui.p.icon(glyph, r, 12.0, if over { c.on_accent } else { c.text });
                    })
                });
            }
            let gap = st.tray_drop.and_then(|(m, d)| match d {
                Landing::Beside(at) if m == ctx.monitor => Some(at),
                _ => None,
            });
            // The others step aside for what is held above them.
            let landing = |f: &mut Flow| f.add(BESIDE, |ui, r| super::quick::landing(ui, r));
            let icons = super::quick::beside(st, ctx);
            for (n, &i) in icons.iter().enumerate() {
                if gap == Some(n) {
                    landing(f);
                }
                f.add(BESIDE, |ui, r| super::quick::tray_icon(ui, i, r.center(BESIDE, 32.0)));
            }
            if gap.is_some_and(|at| at >= icons.len()) {
                landing(f);
            }
            if st.cfg.bar.typing && st.typing.all.len() > 1 {
                let signs: Vec<String> = st.typing.all.iter().map(|l| smooth_core::i18n::typed_sign(l)).collect();
                let wide = signs.iter().map(|s| f.sh.measure(s, 13.0, 600, None).0).fold(0.0, f32::max).ceil() + 2.0;
                chunk(f, "Language of the keyboard", st.typing.name.clone(), Act::TypeNext, &mut |f| {
                    // As wide as the widest of them, so that nothing beside it moves.
                    f.add(wide, |ui, r| match smooth_core::i18n::typed_sign(&st.typing.now).as_str() {
                        // Its tail hangs below the line the others stand on.
                        "ع" => ui.center("\u{200f}ع", r.offset(0.0, -2.0), 15.0, 600, c.text),
                        sign => ui.center(sign, r, 13.0, 600, c.text),
                    })
                });
            }
            let now = format!("{}, {}", if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name }, percent(st.sound.volume));
            chunk(f, tr("Quick settings"), now, Act::Toggle(What::Quick(Quick::Main)), &mut |f| {
                if !st.in_use.microphone.is_empty() {
                    f.icon(g::MIC, 13.0, c.warn);
                    f.gap(7.0);
                }
                if !st.in_use.camera.is_empty() {
                    f.icon(g::CAMERA, 13.0, c.good);
                    f.gap(7.0);
                }
                f.icon(net_glyph(st), 15.0, if st.net.online { c.text } else { c.dim });
                f.gap(8.0);
                f.icon(volume_glyph(st), 15.0, if st.sound.muted { c.dim } else { c.text });
                if let Some(b) = &st.battery {
                    f.gap(8.0);
                    f.icon(battery_glyph(b), 17.0, if b.percent <= 10 && !b.plugged { c.bad } else { c.text });
                    f.gap(3.0);
                    f.sized(&smooth_core::i18n::percent(b.percent), "88%", 12.5, 400, c.dim);
                }
            });
            let now = smooth_core::i18n::long_date(day) + ", " + &st.clock(minutes(st.now));
            chunk(f, tr("Home"), now, Act::Toggle(What::Home), &mut |f| {
                if !short {
                    f.text(&format!("{} {}", weekday_short(day.weekday()), day.d), 13.0, 400, c.dim);
                    f.gap(7.0);
                }
                f.sized(&st.clock(minutes(st.now)), &st.clock(20 * 60), 13.5, 600, c.text);
            });
            f.gap(6.0);
            return;
        }
        _ => {}
    }
    if length == Length::Icon {
        f.gap((f.h - 24.0) / 2.0);
        match meter(st, i) {
            Some((v, glyph)) => gauge(f, v, glyph),
            None => {
                let glyph = match i {
                    Island::Network => g::NETWORK,
                    Island::Github => g::CODE,
                    _ => g::CLOCK,
                };
                f.add(24.0, |ui, r| ui.p.icon(glyph, r, 17.0, c.text));
            }
        }
        return f.gap((f.h - 24.0) / 2.0);
    }
    // The three that measure the computer look alike: a ring, a share, and the same width to the pixel.
    if let (true, Some((v, glyph))) = (short, meter(st, i)) {
        f.gap(10.0);
        gauge(f, v, glyph);
        f.gap(8.0);
        f.sized(&percent(v), "100%", 13.0, 600, c.text);
        return f.gap(12.0);
    }
    f.gap(10.0);
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            gauge(f, v, g::MEMORY);
            f.gap(8.0);
            f.sized(&percent(v), "88%", 13.0, 600, c.text);
            if !short {
                f.gap(6.0);
                f.sized(&bytes(s.mem_used), &bytes(s.mem_total), 12.5, 400, c.dim);
            }
        }
        Island::Cpu => {
            let v = st.stats.cpu;
            gauge(f, v, g::CPU);
            f.gap(8.0);
            f.sized(&percent(v), "88%", 13.0, 600, c.text);
            if !short {
                f.gap(8.0);
                f.add(if long { 120.0 } else { 52.0 }, |ui, r| {
                    let mut h: Vec<f32> = st.cpu.iter().copied().collect();
                    while h.len() < 30 {
                        h.insert(0, 0.0);
                    }
                    ui.p.chart(rect(r.x, 11.0, r.w, r.h - 22.0), &h[h.len() - 30..], 1.6, load_color(&c, v), true);
                });
            }
        }
        Island::Disk => {
            let d = st.stats.disks.first().cloned().unwrap_or_default();
            match st.cfg.bar.disk {
                DiskShows::Free => {
                    gauge(f, disk_load(st, &d), g::DISK);
                    f.gap(8.0);
                    f.sized(&bytes(d.free), "888 GB", 13.0, 600, c.text);
                    if !short {
                        f.gap(5.0);
                        f.text(tr("free"), 12.5, 400, c.dim);
                    }
                }
                DiskShows::Activity => {
                    gauge(f, disk_load(st, &d), g::DISK);
                    f.gap(8.0);
                    f.sized(&percent(d.busy), "88%", 13.0, 600, c.text);
                }
            }
        }
        Island::Network => {
            for (glyph, v) in [('↓', st.stats.down), ('↑', st.stats.up)].into_iter().take(if short { 1 } else { 2 }) {
                f.text(&glyph.to_string(), 13.0, 600, c.accent);
                f.gap(4.0);
                f.sized(&speed(v), "88.8 MB/s", 12.5, 400, c.text);
                f.gap(if glyph == '↓' && !short { 8.0 } else { 0.0 });
            }
        }
        Island::Ai => {
            let mut any = false;
            let cfg = &st.cfg.ai;
            if cfg.detail == Detail::Rings && on_bar(st).next().is_some() {
                // One small thing, quiet until a limit is nearly used up. The rest is a click away.
                f.x = (f.h - 24.0) / 2.0;
                f.add(24.0, |ui, r| {
                    for (i, (_, w)) in on_bar(st).take(3).enumerate() {
                        let v = w.used / 100.0;
                        ui.p.ring(r.cx(), r.cy(), 10.6 - 3.7 * i as f32, 2.3, cfg.shown(v), if v > 0.8 { load_color(&c, v) } else { c.dim }, load_track(&c, v));
                    }
                });
                f.x += (f.h - 24.0) / 2.0;
                return;
            }
            for (p, w) in on_bar(st) {
                let v = w.used / 100.0;
                let shown = cfg.shown(v);
                f.gap(if any { 12.0 } else { 0.0 });
                any = true;
                f.add(20.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 8.5, 3.0, shown, load_color(&c, v), load_track(&c, v)));
                f.gap(7.0);
                if cfg.detail == Detail::Names {
                    f.text(&p.name, 12.5, 400, c.dim);
                    f.gap(5.0);
                }
                f.sized(&percent(shown), "88%", 13.0, 600, c.text);
            }
            if !any {
                f.icon(g::BOLT, 14.0, c.dim);
                f.gap(7.0);
                f.text(tr("AI limits"), 12.5, 400, c.dim);
            }
        }
        Island::Github => {
            let today = st.github.iter().find(|d| d.0 == day).map_or(0, |d| d.2);
            f.icon(g::CODE, 14.0, c.dim);
            f.gap(8.0);
            f.text(&today.to_string(), 13.0, 600, c.text);
            if !short {
                f.gap(5.0);
                f.text(tr("today"), 12.5, 400, c.dim);
                f.gap(9.0);
            }
            for i in (0..if short {
                0
            } else if long {
                14
            } else {
                7
            })
                .rev()
            {
                let level = st.github.iter().find(|d| d.0 == day.add(-i)).map_or(0, |d| d.1);
                f.add(10.0, |ui, r| ui.p.fill(r.center(10.0, 10.0), 3.0, level_color(&c, level)));
                f.gap(if i > 0 { 3.0 } else { 0.0 });
            }
        }
        Island::ScreenTime => {
            for (id, _) in st.screen.top(
                day,
                if short {
                    0
                } else if long {
                    6
                } else {
                    3
                },
            ) {
                f.add(20.0, |ui, r| ui.picture(&IconRef::App(id), r.center(20.0, 20.0)));
                f.gap(3.0);
            }
            f.gap(5.0);
            f.text(&span(st.screen.total(day)), 13.0, 600, c.text);
        }
        Island::Wallpaper => {
            f.x = 5.0;
            f.add(
                if short {
                    30.0
                } else if long {
                    130.0
                } else {
                    74.0
                },
                |ui, r| {
                    let r = r.inset(0.0, 5.0);
                    match &st.wallpaper {
                        Some(b) => ui.p.image(b, r, r.h / 2.0, 1.0),
                        None => ui.p.fill(r, r.h / 2.0, c.track),
                    }
                },
            );
            f.gap(5.0);
            return;
        }
        _ => {}
    }
    f.gap(14.0);
}

/// Seconds since 1970 in UTC; the state keeps local time.
pub fn utc(_: &State) -> i64 {
    smooth_platform::util::now()
}
pub fn level_color(c: &Palette, level: u8) -> Color {
    match level {
        0 => c.track,
        n => c.accent.alpha([0.35, 0.55, 0.78, 1.0][(n as usize - 1).min(3)]),
    }
}

/// The button of an app: its icon, how many windows it has, and the bubble with its name. The same on the bar and
/// behind the arrow at its end.
pub fn app_button(ui: &mut Ui, t: &smooth_core::tasks::Task, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let icon = st.cfg.bar.icon_size;
    let name = st.app_name(&t.id);
    let on = t.windows.contains(&st.active);
    let alert = st.alert(t);
    let open = if t.windows.is_empty() { String::new() } else { format!(", {}", plural(t.windows.len() as u64, "window", "windows")) };
    let s = ui.spot(r.center(38.0, 34.0), &format!("{name}{open}"), 11.0, Act::App(t.id.clone()));
    s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
    s.tip = Some(name.clone());
    s.drag = Some(t.id.clone());
    s.pic = s.drag.clone();
    let icon = rect(r.cx() - icon / 2.0, r.cy() - icon / 2.0 - 1.0, icon, icon);
    let key = st.cfg.bar.icons.get(&t.id).unwrap_or(&t.id);
    let draw = match ui.st.icon(key) {
        Some(b) => Drawn::Icon(b, 1.0),
        None => Drawn::Letter(name),
    };
    ui.out.sprites.push(Sprite { key: t.id.clone(), r: icon, draw, magnify: true });
    if !t.windows.is_empty() {
        let w = if on {
            16.0
        } else if t.windows.len() > 1 {
            9.0
        } else {
            4.0
        };
        let col = if alert {
            c.warn
        } else if on {
            c.accent
        } else {
            c.faint
        };
        ui.out.sprites.push(Sprite { key: format!("dot:{}", t.id), r: rect(r.cx() - w / 2.0, r.bottom() - 6.0, w, 3.4), draw: Drawn::Dot(col), magnify: false });
    }
}

/// Whether the part of the bar with the apps has anything to show on a screen. While it is edited it always does.
pub fn has_apps(st: &State, monitor: isize) -> bool {
    st.cfg.bar.start_mark || st.editing || st.app_places(monitor) > 0 || !st.tasks_on(monitor).is_empty()
}
fn apps(f: &mut Flow, st: &State, ctx: Ctx) {
    let c = f.c;
    let icon = st.cfg.bar.icon_size;
    let tasks = st.tasks_on(ctx.monitor);
    let n = tasks.len().min(ctx.apps);
    let empty = SLOT * ctx.places.saturating_sub(n + (n < tasks.len()) as usize) as f32;
    let before = match st.cfg.bar.apps_align {
        smooth_core::config::Align::Middle => (empty / 2.0).floor(),
        smooth_core::config::Align::Left => 0.0,
    };
    f.gap(5.0 + before);
    if st.cfg.bar.start_mark {
        f.add(SLOT, |ui, r| {
            let a = r.center(36.0, 32.0);
            ui.out.sprites.push(Sprite { key: START.into(), r: a.center(icon, icon), draw: Drawn::Mark, magnify: true });
            let act = match st.cfg.general.start_opens {
                Opens::Smooth => Act::Toggle(What::Start),
                other => Act::Start(other),
            };
            let s = ui.spot(a, tr("Start"), 11.0, act);
            s.alt = Act::Open(What::Menu(Menu::Power));
            s.pic = Some(START.into());
        });
    } else if tasks.is_empty() && ctx.places == 0 {
        f.gap(SLOT);
    }
    for t in &tasks[..n] {
        f.add(SLOT, |ui, r| app_button(ui, t, r));
    }
    if n < tasks.len() {
        f.add(SLOT, |ui, r| {
            let alert = tasks[n..].iter().any(|t| st.alert(t));
            ui.p.icon(g::RIGHT, r, 14.0, if alert { c.warn } else { c.text });
            let s = ui.spot(r.center(36.0, 32.0), tr("More apps"), 11.0, Act::Toggle(What::Widget(Island::Apps)));
            s.tip = Some(format!("{}: {}", tr("More apps"), tasks.len() - n));
        });
    }
    f.gap(empty - before + 5.0);
}

/// What an agent is up to.
pub fn doing(p: Phase) -> &'static str {
    match p {
        Phase::Question => tr("Waiting for your answer"),
        Phase::Approval => tr("Waiting for your permission"),
        Phase::Failed => tr("Stopped by an error"),
        Phase::Done => tr("Finished"),
        Phase::Working | Phase::Idle => tr("At work"),
    }
}
pub fn greeting(st: &State) -> String {
    let hello = match minutes(st.now) / 60 {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        18..=22 => tr("Good evening"),
        _ => tr("Good night"),
    };
    let name = if st.cfg.general.name.is_empty() { st.user.split(' ').next().unwrap_or("") } else { &st.cfg.general.name };
    if name.is_empty() {
        hello.into()
    } else {
        format!("{hello}, {name}")
    }
}
/// The colour of the album cover, if that is wanted and there is one.
pub fn music_color(st: &State) -> Color {
    st.cover.as_ref().and_then(|c| c.2).filter(|_| st.cfg.look.album_colour).unwrap_or(st.pal.accent)
}

/// Where the picture of a screenshot sits in the pill.
pub fn shot_place(st: &State) -> Option<Rect> {
    let p = st.stash.get(st.shot?.id)?.picture?;
    if st.cfg.bar.length(Island::Pill) == Length::Icon {
        return Some(rect(5.0, 5.0, H - 10.0, H - 10.0));
    }
    let w = (SHOT_H * p.w as f32 / p.h.max(1) as f32).clamp(SHOT_H, 64.0).round();
    Some(rect(SHOT_GAP, (PILL_H - SHOT_H) / 2.0, w, SHOT_H))
}

/// The round button. It turns into an arrow when there is a new version, and fills up while that one is on its way.
/// After "Not now" only a dot is left of it.
fn hub(ui: &mut Ui, r: Rect) {
    let (st, c, x, y) = (ui.st, ui.c, r.cx(), r.cy());
    let u = &st.update;
    if !u.asks() {
        ui.p.ring(x, y, 8.2, 2.2, 1.0, c.text, c.text);
        if u.newer().is_some() {
            ui.p.circle(x + 9.0, y - 9.0, 3.6, c.accent);
        }
        return;
    }
    let done = match u.stage {
        Stage::Fetching(v) => Some(v),
        Stage::Ready => Some(1.0),
        _ => None,
    };
    match done {
        Some(v) => {
            ui.p.ring(x, y, 14.0, 2.6, v, c.accent, c.track);
            ui.p.icon(g::DOWNLOAD, r, 12.0, c.accent);
        }
        None => {
            ui.p.circle(x, y, 15.0, c.accent);
            ui.p.icon(g::DOWNLOAD, r, 14.0, c.on_accent);
        }
    }
}

/// The pill as an icon alone. What it has to say is in the bubble when it is pointed at.
fn pill_icon(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let r = r.center(30.0, 30.0);
    match st.pill() {
        Pill::Idle => ui.p.circle(r.cx(), r.cy(), 4.0, c.accent),
        Pill::Agents => match st.t3() {
            Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(26.0, 26.0)),
            None => ui.p.icon(g::CODE, r, 16.0, c.dim),
        },
        Pill::Media => match (&st.cover, &st.track) {
            (Some(k), _) => ui.p.image(&k.1, r, 15.0, 1.0),
            (_, Some(t)) => ui.picture(&IconRef::App(t.app.clone()), r.center(24.0, 24.0)),
            _ => {}
        },
        Pill::Timer => {
            if let Some(t) = &st.timer {
                ui.p.ring(r.cx(), r.cy(), 12.0, 3.0, t.left().as_secs_f32() / t.total.max(1) as f32, c.accent, c.track);
                ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 11.0, c.dim);
            }
        }
        Pill::Toast => match &st.toast {
            Some(t) if !t.note.aumid.is_empty() || t.note.face.is_some() => ui.sender(&t.note, r.center(26.0, 26.0)),
            _ => ui.p.icon(g::BELL, r, 16.0, c.accent),
        },
        Pill::Shot => ui.p.icon(g::PICTURE, r, 16.0, c.accent),
        Pill::Code => ui.p.icon(g::KEY, r, 16.0, c.accent),
        Pill::Volume => {
            let v = if st.sound.muted { 0.0 } else { st.sound.volume };
            ui.p.ring(r.cx(), r.cy(), 13.0, 2.6, v, c.accent, c.track);
            ui.p.icon(volume_glyph(st), r, 12.0, c.text);
        }
        Pill::Next(..) => ui.p.icon(g::CALENDAR, r, 16.0, c.accent),
    }
}

/// `room`: how wide it is, whatever it shows.
fn pill(f: &mut Flow, st: &State, room: f32) {
    let c = f.c;
    match st.pill() {
        Pill::Idle => {
            f.gap(18.0);
            f.add(8.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.5, c.accent));
            f.gap(9.0);
            let hello = greeting(st);
            let w = (f.sh.measure(&hello, 13.5, 600, None).0.ceil() + 1.0).min(room - 55.0);
            f.add(w, |ui, r| ui.text(&hello, r, 13.5, 600, c.text));
            f.gap(20.0);
        }
        Pill::Agents => {
            let list = st.busy_agents();
            let Some(a) = list.first() else { return };
            let waits = a.phase.waits();
            f.gap(11.0);
            f.add(26.0, |ui, r| match st.t3() {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(26.0, 26.0)),
                None => ui.p.icon(g::CODE, r, 16.0, c.dim),
            });
            f.gap(10.0);
            let n = list.len() as u64;
            let title = match n {
                1 => a.title.clone(),
                _ if waits => plural(n, "agent waits for you", "agents wait for you"),
                _ => plural(n, "agent at work", "agents at work"),
            };
            let w = f.sh.measure(&title, 13.0, 600, None).0.ceil() + 2.0;
            f.add(w.clamp(60.0, room - 65.0), |ui, r| {
                if n > 1 {
                    return ui.text(&title, r, 13.0, 600, if waits { c.warn } else { c.text });
                }
                ui.text(&title, rect(r.x, LINES.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(doing(a.phase), rect(r.x, LINES.1, r.w, 16.0), 11.5, 400, if waits { c.warn } else { c.dim });
            });
            f.gap(18.0);
        }
        Pill::Media => {
            let Some(t) = &st.track else { return };
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                match &st.cover {
                    Some(k) => ui.p.image(&k.1, r, 9.0, 1.0),
                    None => ui.picture(&IconRef::App(t.app.clone()), r),
                }
            });
            f.gap(10.0);
            // The cover stays on the left and the wave on the right.
            f.add(room - 104.0, |ui, r| {
                let full = ui.p.measure(&t.title, 13.0, 600);
                let (title, artist) = if t.artist.is_empty() { (r, None) } else { (rect(r.x, LINES.0, r.w, 18.0), Some(rect(r.x, LINES.1, r.w, 16.0))) };
                let style = Ui::style(13.0, 600, c.text, Align::Left);
                if full > r.w && st.cfg.look.marquee && st.look.animations {
                    ui.out.marquee = Some((title, t.title.clone(), style));
                } else {
                    ui.p.text(&t.title, title, style);
                }
                if let Some(a) = artist {
                    ui.text(&t.artist, a, 11.5, 400, c.dim);
                }
            });
            f.gap(14.0);
            f.add(26.0, |ui, r| ui.out.wave = Some((r.center(26.0, 20.0), music_color(st))));
            f.gap(16.0);
        }
        Pill::Timer => {
            let Some(t) = &st.timer else { return };
            let left = t.left().as_secs_f32();
            f.gap(10.0);
            f.add(28.0, |ui, r| {
                ui.p.ring(r.cx(), r.cy(), 12.0, 3.0, left / t.total.max(1) as f32, c.accent, c.track);
                ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 11.0, c.dim);
            });
            f.gap(10.0);
            f.sized(&countdown(left.ceil() as i64), &countdown(t.total), 15.0, 600, c.text);
            f.gap(8.0);
            f.text(
                if t.paused.is_some() {
                    tr("Paused")
                } else if t.focus {
                    tr("Focus")
                } else {
                    tr("Timer")
                },
                12.5,
                400,
                c.dim,
            );
            f.gap(10.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
                ui.icon_button(r, gl, l, Act::TimerPause);
            });
            f.gap(8.0);
        }
        Pill::Toast => {
            let Some(Toast { note: n, .. }) = &st.toast else { return };
            f.gap(16.0);
            f.add(32.0, |ui, r| match smooth_core::color::Color::parse(&n.body) {
                _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, r.center(30.0, 30.0)),
                Some(picked) => ui.p.fill(r.center(28.0, 28.0), 9.0, picked),
                None if n.app == smooth_core::APP => super::welcome::mark(ui, r.center(26.0, 26.0)),
                None => ui.p.icon(g::BELL, r, 20.0, c.dim),
            });
            f.gap(13.0);
            let body = n.body.replace('\n', " · ");
            let w = f.sh.measure(&n.title, 13.5, 600, None).0.max(f.sh.measure(&body, 12.5, 400, None).0).clamp(60.0, room - 113.0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(if n.title.is_empty() { &n.app } else { &n.title }, rect(r.x, LINES.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(if body.is_empty() { &n.app } else { &body }, rect(r.x, LINES.1, r.w, 16.0), 11.5, 400, c.dim);
            });
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                ui.icon_button(r.center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
            });
            f.gap(12.0);
        }
        Pill::Shot => {
            let Some((shot, item, place)) = st.shot.and_then(|s| Some((s, st.stash.get(s.id)?, shot_place(st)?))) else { return };
            f.gap(SHOT_GAP);
            f.add(place.w, |ui, r| {
                let r = r.center(place.w, place.h);
                match item.face().and_then(|p| st.icon(&format!("{}{p}", crate::icons::BIG))) {
                    Some(b) if !shot.away => {
                        ui.p.image(&b, r, SHOT_ROUND, 1.0);
                        ui.p.stroke(r, SHOT_ROUND, 1.0, c.line);
                    }
                    // Its place, until it is there.
                    _ => ui.p.fill(r, SHOT_ROUND, c.track),
                }
            });
            f.gap(11.0);
            let (title, sub) = (tr("Screenshot"), tr("Drag it anywhere"));
            let w = f.sh.measure(title, 13.0, 600, None).0.max(f.sh.measure(sub, 11.5, 400, None).0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(title, rect(r.x, LINES.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(sub, rect(r.x, LINES.1, r.w, 16.0), 11.5, 400, c.dim);
            });
            f.gap(20.0);
        }
        Pill::Code => {
            let Some(k) = &st.code else { return };
            f.gap(18.0);
            f.icon(g::KEY, 14.0, c.dim);
            f.gap(9.0);
            f.text(&spaced(&k.digits), 16.0, 600, c.text);
            f.gap(10.0);
            f.icon(if k.copied { g::CHECK } else { g::COPY }, 14.0, if k.copied { c.good } else { c.dim });
            f.gap(18.0);
        }
        Pill::Volume => {
            let v = if st.sound.muted { 0.0 } else { st.sound.volume };
            f.gap(16.0);
            f.icon(volume_glyph(st), 16.0, c.text);
            f.gap(12.0);
            f.add((room - 125.0).min(180.0), |ui, r| {
                let b = rect(r.x, r.cy() - 3.0, r.w, 6.0);
                ui.p.fill(b, 3.0, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(if v > 0.0 { 6.0 } else { 0.0 }), b.h), 3.0, c.accent);
            });
            f.gap(12.0);
            f.sized(&percent(v), "100%", 13.0, 600, c.text);
            f.gap(16.0);
        }
        Pill::Next(start, title) => {
            let min = (start - st.now + 59) / 60;
            f.gap(16.0);
            f.icon(g::CALENDAR, 15.0, c.accent);
            f.gap(10.0);
            let w = f.sh.measure(&title, 13.0, 600, None).0.min(room - 135.0).ceil() + 1.0;
            f.add(w, |ui, r| ui.text(&title, r, 13.0, 600, c.text));
            f.gap(8.0);
            f.text(&if min > 0 { tr("in {}").replace("{}", &format!("{min} {}", tr("min"))) } else { tr("now").to_string() }, 12.5, 400, c.dim);
            f.gap(18.0);
        }
    }
}

/// `482913` → `482 913`.
pub fn spaced(d: &str) -> String {
    let n = d.chars().count();
    if n < 5 || d.contains(['-', ' ']) {
        return d.into();
    }
    d.chars().take(n / 2).chain([' ']).chain(d.chars().skip(n / 2)).collect()
}

/// A one-time code from a notification.
pub fn code(ui: &mut Ui) {
    let Some(k) = &ui.st.code else { return };
    let c = ui.c;
    let mut a = ui.p.area().inset(22.0, 20.0);
    let mut head = a.cut_top(22.0);
    ui.icon_button(head.cut_right(24.0), g::CLOSE, tr("Close"), Act::Close);
    ui.p.icon(g::KEY, head.cut_left(18.0), 14.0, c.dim);
    head.cut_left(8.0);
    ui.text(&tr("Code from {}").replace("{}", &k.from), head, 13.0, 400, c.dim);
    a.cut_top(16.0);
    let row = a.cut_top(60.0);
    let n = k.digits.chars().count();
    let half = if n >= 5 { n / 2 } else { n };
    let (w, gap, mid) = (((row.w - 16.0) / n as f32 - 6.0).min(48.0), 6.0, 14.0);
    let total = n as f32 * w + (n as f32 - 1.0) * gap + if half < n { mid - gap } else { 0.0 };
    let mut x = row.cx() - total / 2.0;
    for (i, ch) in k.digits.chars().enumerate() {
        let r = rect(x, row.y, w, row.h);
        ui.p.fill(r, 13.0, if k.copied { c.good.alpha(0.22) } else { c.card });
        ui.center(&ch.to_string(), r, 28.0, 600, if k.copied { c.good } else { c.text });
        x += w + if i + 1 == half { mid } else { gap };
    }
    let b = a.cut_bottom(38.0);
    let (gl, l) = if k.copied { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    ui.button(b, Some(gl), l, if k.copied { Kind::Normal } else { Kind::Primary }, Act::CopyCode);
}

#[cfg(test)]
mod tests {
    #[test]
    fn show_desktop_is_a_button_without_a_panel() {
        use super::*;
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let st = State::new(Default::default(), look);
        assert!(matches!(whole(&st, Island::ShowDesktop), Some((_, Act::ShowDesktop))));
    }

    #[test]
    fn codes_are_split_in_half() {
        assert_eq!(super::spaced("482913"), "482 913");
        assert_eq!(super::spaced("1234"), "1234");
        assert_eq!(super::spaced("AB-12-CD"), "AB-12-CD");
    }
}
