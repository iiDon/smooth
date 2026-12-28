//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use crate::prayer::Prayer;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// Where the apps stand if they have more places than they need.
    Align { Middle, Left }
);
choice!(
    /// How much of itself an island shows. An icon alone tells the rest when it is pointed at.
    Length { Full, Icon, Short, Long }
);
choice!(
    /// Alt+Tab: a live picture of every window, as on a Mac one icon for every app, or all windows spread out on
    /// their screens, where they can also be moved.
    Switcher { Windows, Mac, Mission }
);
choice!(
    /// What comes when Start is asked for: ours, Raycast, or the one of Windows.
    Opens { Smooth, Raycast, Windows }
);
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(
    /// What the prayer island tells: the time to the next one, but first for a while the time since the call; or only one of them.
    PrayerShows { Both, Next, Since }
);
choice!(PrayerNames { English, Arabic });
choice!(
    /// When it is Asr: at the length of a shadow, or at twice that.
    AsrRule { Standard, Hanafi }
);
choice!(
    /// Whose rules the times of prayer follow.
    Method { UmmAlQura, MuslimWorldLeague, Egypt, Karachi, NorthAmerica, Gulf, Kuwait, Qatar, Turkey }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Prayer,
    Wallpaper,
    Tray,
    ShowDesktop,
    /// Opens the settings of Windows.
    System,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Prayer,
        Island::Wallpaper,
        Island::Tray,
        Island::ShowDesktop,
        Island::System,
    ];
    /// The lengths it comes in, shortest first.
    pub fn lengths(self) -> &'static [Length] {
        use Length::*;
        match self {
            Island::Memory | Island::Disk | Island::Network => &[Icon, Short, Full],
            Island::Cpu | Island::Github | Island::ScreenTime => &[Icon, Short, Full, Long],
            Island::Pill | Island::Prayer => &[Icon, Short, Full, Long],
            Island::Wallpaper => &[Short, Full, Long],
            Island::Status => &[Short, Full],
            _ => &[Full],
        }
    }
    /// These are always there; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status | Island::System)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub prayer: PrayerCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `auto`, or the code of one of the languages in `i18n`.
    pub language: String,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    /// Win together with another key.
    pub win_key: bool,
    /// Win on its own. Raycast listens for it by itself, so for that one it is enough to keep out of the way.
    pub win_opens: Opens,
    /// A click on the mark of Start.
    pub start_opens: Opens,
    pub alt_tab: bool,
    pub switcher: Switcher,
    pub media_keys: bool,
    /// Win+Shift+S and Print Screen copy a part of the screen.
    pub shot_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub order: Vec<Island>,
    /// Only those that are not `Full`.
    pub sizes: BTreeMap<Island, Length>,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
    /// The first icon among the apps, which opens Start.
    pub start_mark: bool,
    /// An arrow that opens the programs in the background, as the taskbar of Windows has.
    pub tray_arrow: bool,
    /// The language of the keyboard, next to the network and the volume. Only with more than one to choose from.
    pub typing: bool,
    /// How many of the programs in the background stand beside the arrow on a screen, by its name: the first ones of
    /// `tray_order`. The rest are behind it.
    pub tray_places: BTreeMap<String, usize>,
    /// How many places the apps have on a screen, by its name. An empty place is there for the next app, so nothing
    /// moves when one is opened; what does not fit is behind the arrow. Without a number there are as many as needed.
    pub app_places: BTreeMap<String, usize>,
    pub apps_align: Align,
    /// Islands that are not on every screen: `MAIN`, or what Windows calls the screen.
    pub screens: BTreeMap<Island, String>,
    /// The user's arrangement of the programs in the background, by the keys they are pinned with.
    pub tray_order: Vec<String>,
}

impl Bar {
    /// Where an island may go from its place: one to the left, one to the right.
    pub fn can_move(&self, i: Island) -> (bool, bool) {
        self.order.iter().position(|o| *o == i).map_or((false, false), |at| (at > 0, at + 1 < self.order.len()))
    }
    pub fn shift(&mut self, i: Island, right: bool) {
        let (left_free, right_free) = self.can_move(i);
        if let Some(at) = self.order.iter().position(|o| *o == i).filter(|_| if right { right_free } else { left_free }) {
            self.order.swap(at, if right { at + 1 } else { at - 1 });
        }
    }
    pub fn length(&self, i: Island) -> Length {
        self.sizes.get(&i).copied().filter(|l| i.lengths().contains(l)).unwrap_or_default()
    }
    pub fn resize(&mut self, i: Island, to: Length) {
        if to == Length::Full {
            self.sizes.remove(&i);
        } else if i.lengths().contains(&to) {
            self.sizes.insert(i, to);
        }
    }
    /// The pill, the apps and the clock belong to every bar.
    pub fn can_choose_screen(i: Island) -> bool {
        !matches!(i, Island::Pill | Island::Apps | Island::Status)
    }
    /// Whether an island is on the bar of this screen. `known`: the names of all screens. One that is gone leaves its
    /// islands to the main screen, so that nothing gets lost.
    pub fn on_screen(&self, i: Island, name: &str, main: bool, known: &[&str]) -> bool {
        match self.screens.get(&i).map(String::as_str).filter(|_| Bar::can_choose_screen(i)) {
            None => true,
            Some(s) if s != Bar::MAIN && known.contains(&s) => s == name,
            Some(_) => main,
        }
    }
    /// `None`: on every screen.
    pub fn put_on(&mut self, i: Island, screen: Option<&str>) {
        match screen {
            Some(s) => drop(self.screens.insert(i, s.into())),
            None => drop(self.screens.remove(&i)),
        }
    }
    /// Put one of the programs in the background in the place of another. `shown` are the keys in the order they have now.
    pub fn move_tray(&mut self, shown: &[String], key: &str, to: &str) {
        if let Some(at) = shown.iter().position(|k| k == to) {
            self.put_tray(shown, key, at);
        }
    }
    /// The same with the number of the place.
    pub fn put_tray(&mut self, shown: &[String], key: &str, at: usize) {
        let Some(from) = shown.iter().position(|k| k == key) else { return };
        let mut v = shown.to_vec();
        let k = v.remove(from);
        v.insert(at.min(v.len()), k);
        // Programs that do not run now keep their place among the known ones: at the end.
        v.extend(self.tray_order.iter().filter(|k| !shown.contains(k)).cloned().collect::<Vec<_>>());
        self.tray_order = v;
    }
    /// Hiding an island does not change its length.
    pub fn show(&mut self, i: Island, on: bool) {
        if !on {
            self.order.retain(|o| *o != i || i.fixed());
        } else if !self.order.contains(&i) {
            self.order.push(i);
        }
    }
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            if !self.order.contains(&Island::Tray) {
                let at = self.order.iter().position(|i| *i == Island::Status).unwrap_or(0);
                self.order.insert(at, Island::Tray);
            }
        }
    }
}

impl Bar {
    pub const MAIN: &str = "main";
    pub const SLOT: f32 = 42.0;
    pub const PLACES: (usize, usize) = (2, 60);
    /// The most programs in the background beside the arrow.
    pub const BESIDE: usize = 30;
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
    /// How many places come before the first app.
    pub fn before_apps(&self) -> usize {
        self.start_mark as usize
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrayerCfg {
    pub shows: PrayerShows,
    /// With `Both`: for how many minutes after the call.
    pub count_up: i64,
    pub names: PrayerNames,
    /// Also among the times in the panel.
    pub sunrise: bool,
    pub method: Method,
    pub asr: AsrRule,
    /// Chosen by hand. Without one it is where Windows says this computer is.
    pub town: Option<Town>,
    /// What Windows said last, latitude and longitude to about a kilometre.
    pub found: Option<(f64, f64)>,
    /// Minutes by which the mosque nearby differs.
    pub shift: BTreeMap<Prayer, i32>,
}
impl PrayerCfg {
    pub const SHIFT: i32 = 60;
    pub fn place(&self) -> Option<(f64, f64)> {
        self.town.as_ref().map(|t| (t.lat, t.lon)).or(self.found)
    }
    /// `true` when it is somewhere else than before.
    pub fn moved(&mut self, (lat, lon): (f64, f64)) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < 0.03;
        if self.found.is_some_and(|(a, b)| near(a, lat) && near(b, lon)) {
            return false;
        }
        let round = |v: f64| (v * 100.0).round() / 100.0;
        self.found = Some((round(lat), round(lon)));
        true
    }
    pub fn correct(&mut self, p: Prayer, by: i32) {
        match (self.shift.get(&p).copied().unwrap_or(0) + by).clamp(-Self::SHIFT, Self::SHIFT) {
            0 => drop(self.shift.remove(&p)),
            n => drop(self.shift.insert(p, n)),
        }
    }
}
impl Default for PrayerCfg {
    fn default() -> Self {
        Self { shows: PrayerShows::Both, count_up: 30, names: PrayerNames::English, sunrise: true, method: Method::UmmAlQura, asr: AsrRule::Standard, town: None, found: None, shift: BTreeMap::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    /// Read what the Claude app and Claude Code tell.
    pub claude: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: crate::i18n::AUTO.into(),
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            win_opens: Opens::Smooth,
            start_opens: Opens::Smooth,
            alt_tab: true,
            switcher: Switcher::Windows,
            media_keys: true,
            clips_key: true,
            shot_keys: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            order: vec![Disk, Memory, Cpu, Status, Pill, Apps, Ai, System],
            sizes: BTreeMap::new(),
            all_screens: true,
            apps_on: AppsOn::Everywhere,
            floating_panels: false,
            hide: Hide::Never,
            reserve_space: true,
            icon_size: 26.0,
            magnify: true,
            middle_click_closes: false,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
            start_mark: true,
            tray_arrow: true,
            typing: true,
            tray_places: BTreeMap::new(),
            app_places: BTreeMap::new(),
            apps_align: Align::Middle,
            screens: BTreeMap::new(),
            tray_order: vec![],
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, claude: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            prayer: section(&t, "prayer"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
        };
        c.repair();
        c
    }
    /// Does anything need the notifications of other programs? If not, nobody reads them.
    pub fn reads_notifications(&self) -> bool {
        self.home.notifications || self.alerts.in_pill || self.alerts.codes
    }
    pub fn repair(&mut self) {
        // A language this version does not have, from a newer one or a typo, follows the system.
        if crate::i18n::find(&self.general.language).is_none() {
            self.general.language = crate::i18n::AUTO.into();
        }
        for pins in [&mut self.bar.pins, &mut self.bar.start_pins].into_iter().flatten() {
            pins.retain(|p| crate::tasks::has_name(p));
        }
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        if !self.bar.order.contains(&Island::System) {
            // The button for the desktop keeps the corner, which it only has at the end.
            let at = self.bar.order.len() - (self.bar.order.last() == Some(&Island::ShowDesktop)) as usize;
            self.bar.order.insert(at, Island::System);
        }
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        self.bar.tray_places.retain(|_, n| *n > 0);
        self.bar.tray_places.values_mut().for_each(|n| *n = (*n).min(Bar::BESIDE));
        self.bar.app_places.values_mut().for_each(|n| *n = (*n).clamp(Bar::PLACES.0, Bar::PLACES.1));
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
        self.prayer.count_up = self.prayer.count_up.clamp(1, 240);
        self.prayer.shift.values_mut().for_each(|n| *n = (*n).clamp(-PrayerCfg::SHIFT, PrayerCfg::SHIFT));
        let real = |lat: f64, lon: f64| (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
        self.prayer.found = self.prayer.found.filter(|p| real(p.0, p.1));
        self.prayer.town = self.prayer.town.take().filter(|t| real(t.lat, t.lon));
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        assert!(!c.bar.order.contains(&Island::ShowDesktop));
        c.bar.order.push(Island::ShowDesktop);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn islands_move_and_shrink() {
        let mut b = Config::parse(r#"bar = { order = ["cpu", "status", "pill", "apps", "system"] }"#).bar;
        b.shift(Island::Cpu, false);
        assert_eq!(b.order[0], Island::Cpu, "it is at the end already");
        b.shift(Island::Apps, false);
        b.shift(Island::Cpu, true);
        assert_eq!(b.order, [Island::Status, Island::Cpu, Island::Apps, Island::Pill, Island::System]);
        assert_eq!((b.can_move(Island::Status), b.can_move(Island::System), b.can_move(Island::Disk)), ((false, true), (true, false), (false, false)));
        b.resize(Island::Cpu, Length::Icon);
        b.show(Island::Cpu, false);
        assert!(!b.order.contains(&Island::Cpu));
        b.show(Island::Cpu, true);
        assert_eq!((b.length(Island::Cpu), b.order.last()), (Length::Icon, Some(&Island::Cpu)), "as short as it was before");
        b.resize(Island::Status, Length::Icon);
        assert_eq!(b.length(Island::Status), Length::Full, "it has no such length");
        let c = Config { bar: b.clone(), ..Default::default() };
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()).bar, b);
        b.show(Island::Pill, false);
        assert!(b.order.contains(&Island::Pill));
    }
    #[test]
    fn an_island_can_keep_to_one_screen() {
        let mut b = Bar::default();
        let known = ["A", "B"];
        let on = |b: &Bar, i| (b.on_screen(i, "A", true, &known), b.on_screen(i, "B", false, &known));
        assert_eq!(on(&b, Island::Cpu), (true, true));
        b.put_on(Island::Cpu, Some(Bar::MAIN));
        assert_eq!(on(&b, Island::Cpu), (true, false));
        b.put_on(Island::Cpu, Some("B"));
        assert_eq!(on(&b, Island::Cpu), (false, true));
        assert!(b.on_screen(Island::Cpu, "A", true, &["A"]), "its screen is gone, so it is on the main one");
        b.put_on(Island::Apps, Some("B"));
        assert_eq!(on(&b, Island::Apps), (true, true), "every bar has the apps");
        let c = Config { bar: b.clone(), ..Default::default() };
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()).bar, b);
        b.put_on(Island::Cpu, None);
        assert_eq!(on(&b, Island::Cpu), (true, true));
    }
    #[test]
    fn programs_in_the_background_keep_their_arrangement() {
        let keys = |s: &str| s.chars().map(|c| c.to_string()).collect::<Vec<_>>();
        let mut b = Bar { tray_order: keys("xb"), ..Default::default() };
        b.move_tray(&keys("abcd"), "a", "c");
        assert_eq!(b.tray_order, keys("bcadx"));
        b.move_tray(&keys("bcad"), "d", "b");
        assert_eq!(b.tray_order, keys("dbcax"));
        b.move_tray(&keys("dbca"), "?", "b");
        let before = b.tray_order.clone();
        b.put_tray(&before, &before[3].clone(), 0);
        assert_eq!((&b.tray_order[0], &b.tray_order[1..4], b.tray_order.len()), (&before[3], &before[..3], before.len()));
        b.put_tray(&before, &before[0].clone(), 99);
        assert_eq!(b.tray_order.last(), before.first());
        b.tray_order = before;
        assert_eq!(b.tray_order, keys("dbcax"));
    }
    #[test]
    fn a_pin_without_a_name_is_dropped() {
        let c = Config::parse("[bar]\npins = [\"a\", \"\", \"window:12\", \"b\"]\nstart_pins = [\"\"]");
        assert_eq!((c.bar.pins.unwrap(), c.bar.start_pins.unwrap()), (vec!["a".to_string(), "b".into()], vec![]));
    }
    #[test]
    fn the_system_button_is_always_there() {
        let order = |s: &str| Config::parse(&format!("[bar]\norder = {s}")).bar.order;
        assert_eq!(order(r#"["status", "pill", "apps", "ai"]"#).last(), Some(&Island::System));
        assert!(order(r#"["status", "pill", "apps", "show-desktop"]"#).ends_with(&[Island::System, Island::ShowDesktop]));
        assert_eq!(order(r#"["system", "status", "pill", "apps"]"#)[0], Island::System, "it stays where it was dragged to");
        assert!(Config::default().bar.order.contains(&Island::System) && Island::System.fixed());
    }
    #[test]
    fn languages_round_trip() {
        for lang in ["auto", "en", "pl", "ru"] {
            let c = Config::parse(&format!("[general]\nlanguage = \"{lang}\"\n"));
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert_eq!(c.general.language, lang);
        }
        assert_eq!(Config::parse("[general]\nlanguage = \"unknown\"\n").general.language, "auto");
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status, Island::System] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
    #[test]
    fn a_place_is_kept_roughly_and_a_correction_can_be_undone() {
        let mut c = Config::default();
        assert!(c.prayer.place().is_none());
        assert!(c.prayer.moved((24.71355, 46.67529)) && !c.prayer.moved((24.72, 46.68)) && c.prayer.moved((21.42, 39.82)));
        assert!(c.prayer.moved((24.71355, 46.67529)));
        c.prayer.correct(Prayer::Fajr, 1);
        c.prayer.correct(Prayer::Isha, -100);
        c.prayer.correct(Prayer::Fajr, -1);
        let back: Config = toml::from_str(&toml::to_string(&c).unwrap()).unwrap();
        assert_eq!((back.prayer.place(), back.prayer.shift.len(), back.prayer.shift[&Prayer::Isha]), (Some((24.71, 46.68)), 1, -60));
        assert_eq!(back, c);
    }
}
