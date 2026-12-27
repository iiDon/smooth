//! The times of prayer, worked out here from the date and the place. Nothing is asked of the network.
use crate::config::{AsrRule, Method, PrayerCfg, PrayerNames, PrayerShows};
use crate::date::{minutes, Date, DAY};
use crate::i18n::span;
use serde::{Deserialize, Serialize};
use smooth_shapes::RTL;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Prayer {
    Fajr,
    /// Not a prayer, but the end of the time for Fajr.
    Sunrise,
    Dhuhr,
    Asr,
    Maghrib,
    Isha,
}
impl Prayer {
    pub const ALL: [Prayer; 6] = [Prayer::Fajr, Prayer::Sunrise, Prayer::Dhuhr, Prayer::Asr, Prayer::Maghrib, Prayer::Isha];
    /// On Fridays the one at noon is another.
    pub fn name(self, names: PrayerNames, friday: bool) -> &'static str {
        let (en, ar) = match self {
            Prayer::Fajr => ("Fajr", "\u{200F}الفجر"),
            Prayer::Sunrise => ("Sunrise", "\u{200F}الشروق"),
            Prayer::Dhuhr if friday => ("Jumuah", "\u{200F}الجمعة"),
            Prayer::Dhuhr => ("Dhuhr", "\u{200F}الظهر"),
            Prayer::Asr => ("Asr", "\u{200F}العصر"),
            Prayer::Maghrib => ("Maghrib", "\u{200F}المغرب"),
            Prayer::Isha => ("Isha", "\u{200F}العشاء"),
        };
        match names {
            PrayerNames::English => en,
            PrayerNames::Arabic => ar,
        }
    }
}

/// When the sky is dark enough for Isha.
enum Night {
    Angle(f64),
    /// Minutes after Maghrib, in Ramadan and otherwise.
    After(f64, f64),
}
impl Method {
    pub fn name(self, names: PrayerNames) -> &'static str {
        let (en, ar) = match self {
            Method::UmmAlQura => ("Umm al-Qura, Makkah", "تقويم أم القرى"),
            Method::MuslimWorldLeague => ("Muslim World League", "رابطة العالم الإسلامي"),
            Method::Egypt => ("Egypt", "الهيئة المصرية"),
            Method::Karachi => ("Karachi", "جامعة كراتشي"),
            Method::NorthAmerica => ("North America (ISNA)", "أمريكا الشمالية"),
            Method::Gulf => ("Gulf region", "منطقة الخليج"),
            Method::Kuwait => ("Kuwait", "الكويت"),
            Method::Qatar => ("Qatar", "قطر"),
            Method::Turkey => ("Türkiye (Diyanet)", "رئاسة الشؤون الدينية التركية"),
        };
        match names {
            PrayerNames::English => en,
            PrayerNames::Arabic => ar,
        }
    }
    /// How far the sun is below the horizon at Fajr, and what makes it Isha.
    fn rule(self) -> (f64, Night) {
        match self {
            Method::UmmAlQura => (18.5, Night::After(120.0, 90.0)),
            Method::MuslimWorldLeague => (18.0, Night::Angle(17.0)),
            Method::Egypt => (19.5, Night::Angle(17.5)),
            Method::Karachi => (18.0, Night::Angle(18.0)),
            Method::NorthAmerica => (15.0, Night::Angle(15.0)),
            Method::Gulf => (19.5, Night::After(90.0, 90.0)),
            Method::Kuwait => (18.0, Night::Angle(17.5)),
            Method::Qatar => (18.0, Night::After(90.0, 90.0)),
            Method::Turkey => (18.0, Night::Angle(17.0)),
        }
    }
}

/// The declination of the sun in degrees and the equation of time in hours, for days since 1 January 2000, noon.
fn sun(d: f64) -> (f64, f64) {
    let g = (357.529 + 0.985_600_28 * d).to_radians();
    let q = (280.459 + 0.985_647_36 * d).rem_euclid(360.0);
    let l = (q + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()).to_radians();
    let e = (23.439 - 0.000_000_36 * d).to_radians();
    let ascension = (e.cos() * l.sin()).atan2(l.cos()).to_degrees().rem_euclid(360.0) / 15.0;
    let equation = (q / 15.0 - ascension + 12.0).rem_euclid(24.0) - 12.0;
    ((e.sin() * l.sin()).asin().to_degrees(), equation)
}

/// All six of a day, in seconds of UTC and to the full minute. `None` where the sun does not rise or set on that day.
pub fn of_day(day: Date, (lat, lon): (f64, f64), cfg: &PrayerCfg, ramadan: bool) -> Option<[i64; 6]> {
    // 2000-01-01 is day 10957 since 1970.
    let base = day.days() as f64 - 10_957.0 - 0.5;
    let noon = |guess: f64| 12.0 - lon / 15.0 - sun(base + guess / 24.0).1;
    // The hour at which the sun is this high, before noon or after it. It moves on meanwhile, so look again.
    let at = |height: &dyn Fn(f64) -> f64, side: f64| {
        let mut hour = noon(12.0 - lon / 15.0);
        for _ in 0..4 {
            let dec = sun(base + hour / 24.0).0;
            let (h, d, p) = (height(dec).to_radians(), dec.to_radians(), lat.to_radians());
            let cos = (h.sin() - p.sin() * d.sin()) / (p.cos() * d.cos());
            if !(-1.0..=1.0).contains(&cos) {
                return None;
            }
            hour = noon(hour) + side * cos.acos().to_degrees() / 15.0;
        }
        Some(hour)
    };
    let (rise, set) = (at(&|_| -0.833, -1.0)?, at(&|_| -0.833, 1.0)?);
    let shadow = if cfg.asr == AsrRule::Hanafi { 2.0 } else { 1.0 };
    let asr = at(&|dec| (1.0 / (shadow + (lat - dec).abs().to_radians().tan())).atan().to_degrees(), 1.0)?;
    // Far in the north it does not get dark in summer. Then a part of the night stands for it.
    let (dawn, dusk) = cfg.method.rule();
    let night = 24.0 - (set - rise);
    let fajr = at(&|_| -dawn, -1.0).unwrap_or(f64::MIN).max(rise - night * dawn / 60.0);
    let isha = match dusk {
        Night::After(in_ramadan, else_) => set + if ramadan { in_ramadan } else { else_ } / 60.0,
        Night::Angle(a) => at(&|_| -a, 1.0).unwrap_or(f64::MAX).min(set + night * a / 60.0),
    };
    let hours = [fajr, rise, noon(12.0 - lon / 15.0), asr, set, isha];
    let mut out = [0; 6];
    for ((o, h), p) in out.iter_mut().zip(hours).zip(Prayer::ALL) {
        *o = day.days() * DAY + ((h * 60.0).round() as i64 + cfg.shift.get(&p).copied().unwrap_or(0) as i64) * 60;
    }
    Some(out)
}

/// The day as a whole, on the user's own clock.
#[derive(Clone, Debug, PartialEq)]
pub struct Times {
    pub today: [i64; 6],
    /// Every call to prayer from yesterday to tomorrow, in order.
    calls: Vec<(Prayer, i64)>,
    /// The date after the moon, already in words.
    pub moon: String,
}
/// Between two calls to prayer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Between {
    pub last: (Prayer, i64),
    pub next: (Prayer, i64),
    /// Full minutes, in seconds.
    pub since: i64,
    pub left: i64,
}
impl Between {
    /// How much of the way from one to the other is done.
    pub fn share(&self) -> f32 {
        self.since as f32 / (self.since + self.left).max(1) as f32
    }
}
impl Times {
    /// `ramadan` and `local` ask Windows: for the calendar of the moon, and the clock of this place.
    pub fn new(today: Date, place: (f64, f64), cfg: &PrayerCfg, moon: String, ramadan: impl Fn(Date) -> bool, local: impl Fn(i64) -> i64) -> Option<Times> {
        let day = |n: i64| of_day(today.add(n), place, cfg, ramadan(today.add(n))).map(|t| t.map(&local));
        let days = [day(-1)?, day(0)?, day(1)?];
        let calls = days.iter().flat_map(|d| Prayer::ALL.into_iter().zip(*d)).filter(|c| c.0 != Prayer::Sunrise).collect();
        Some(Times { today: days[1], calls, moon })
    }
    /// What a list for one day shows. After Isha the next Fajr is already the one of tomorrow.
    pub fn listed(&self, now: i64) -> [i64; 6] {
        let mut t = self.today;
        if let Some(b) = self.between(now).filter(|b| b.next.1 > t[5]) {
            t[0] = b.next.1;
        }
        t
    }
    pub fn between(&self, now: i64) -> Option<Between> {
        let now = now - now.rem_euclid(60);
        let at = self.calls.iter().position(|c| c.1 > now)?;
        let (last, next) = (*self.calls.get(at.checked_sub(1)?)?, self.calls[at]);
        Some(Between { last, next, since: now - last.1, left: next.1 - now })
    }
}

/// What the bar tells at the moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tells {
    Next(Prayer, i64),
    Since(Prayer, i64),
}
pub fn tells(b: &Between, cfg: &PrayerCfg) -> Tells {
    let since = match cfg.shows {
        PrayerShows::Next => false,
        PrayerShows::Since => true,
        PrayerShows::Both => b.since < cfg.count_up * 60,
    };
    if since {
        Tells::Since(b.last.0, b.since)
    } else {
        Tells::Next(b.next.0, b.left)
    }
}

const ARABIC: PrayerNames = PrayerNames::Arabic;

/// `4h 13m`, `4 س 13 د`.
pub fn length(secs: i64, names: PrayerNames) -> String {
    if names != ARABIC {
        let s = span(secs);
        return s.strip_suffix(" 0m").map(String::from).unwrap_or(s);
    }
    // The spaces between a number and its unit do not break.
    match (secs / 3600, secs / 60 % 60) {
        (0, m) => format!("{RTL}{m}\u{A0}د"),
        (h, 0) => format!("{RTL}{h}\u{A0}س"),
        (h, m) => format!("{RTL}{h}\u{A0}س {m}\u{A0}د"),
    }
}
/// A length of time as one says it: `ساعة و20 دقيقة`.
fn spoken(secs: i64) -> String {
    let count = |n: i64, [one, two, few, many]: [&str; 4]| match n {
        1 => one.to_string(),
        2 => two.to_string(),
        3..=10 => format!("{n} {few}"),
        _ => format!("{n} {many}"),
    };
    let hours = |h| count(h, ["ساعة", "ساعتين", "ساعات", "ساعة"]);
    let minutes = |m| count(m, ["دقيقة", "دقيقتين", "دقائق", "دقيقة"]);
    match (secs / 3600, secs / 60 % 60) {
        (0, m) => minutes(m),
        (h, 0) => hours(h),
        (h, m) => format!("{} و{}", hours(h), minutes(m)),
    }
}
pub fn until(secs: i64, names: PrayerNames) -> String {
    match names {
        PrayerNames::English => format!("in {}", length(secs, names)),
        PrayerNames::Arabic => format!("{RTL}بعد {}", length(secs, names)),
    }
}
pub fn ago(secs: i64, names: PrayerNames) -> String {
    match names {
        PrayerNames::English if secs < 60 => "now".into(),
        PrayerNames::Arabic if secs < 60 => format!("{RTL}الآن"),
        PrayerNames::English => format!("{} ago", length(secs, names)),
        PrayerNames::Arabic => format!("{RTL}منذ {}", length(secs, names)),
    }
}
/// A name and how far it is, as one text.
pub fn sentence(t: Tells, cfg: &PrayerCfg, friday: bool) -> String {
    let (Tells::Next(p, s) | Tells::Since(p, s)) = t;
    let name = p.name(cfg.names, friday);
    match t {
        Tells::Next(..) if cfg.names == ARABIC => format!("{name} بعد {}", spoken(s)),
        Tells::Since(..) if cfg.names == ARABIC && s < 60 => format!("{name} الآن"),
        Tells::Since(..) if cfg.names == ARABIC => format!("{name} قبل {}", spoken(s)),
        Tells::Next(..) => format!("{name} {}", until(s, cfg.names)),
        Tells::Since(..) => format!("{name} {}", ago(s, cfg.names)),
    }
}
/// The time on the clock.
pub fn clock(at: i64, h24: bool, names: PrayerNames) -> String {
    let m = minutes(at);
    match names {
        PrayerNames::Arabic if h24 => format!("{RTL}{}", crate::date::clock(m, true)),
        PrayerNames::Arabic => {
            let h = m / 60;
            format!("{RTL}{}:{:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, m % 60, if h < 12 { "ص" } else { "م" })
        }
        PrayerNames::English => crate::date::clock(m, h24),
    }
}

/// The months of the moon.
const MOONS: [(&str, &str); 12] = [
    ("Muharram", "محرم"),
    ("Safar", "صفر"),
    ("Rabi I", "ربيع الأول"),
    ("Rabi II", "ربيع الآخر"),
    ("Jumada I", "جمادى الأولى"),
    ("Jumada II", "جمادى الآخرة"),
    ("Rajab", "رجب"),
    ("Shaban", "شعبان"),
    ("Ramadan", "رمضان"),
    ("Shawwal", "شوال"),
    ("Dhu al-Qadah", "ذو القعدة"),
    ("Dhu al-Hijjah", "ذو الحجة"),
];
pub const RAMADAN: i32 = 9;
pub fn moon((y, m, d): (i32, i32, i32), names: PrayerNames) -> String {
    let (en, ar) = MOONS[(m - 1).clamp(0, 11) as usize];
    match names {
        PrayerNames::English => format!("{d} {en} {y}"),
        PrayerNames::Arabic => format!("{RTL}{d} {ar} {y} هـ"),
    }
}
pub fn friday(at: i64) -> bool {
    Date::of(at).weekday() == 4
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAKKAH: (f64, f64) = (21.4225, 39.8262);
    fn times(d: Date, at: (f64, f64), zone: i64, cfg: &PrayerCfg, ramadan: bool) -> Vec<String> {
        of_day(d, at, cfg, ramadan).unwrap().iter().map(|t| crate::date::clock(minutes(t + zone * 3600), true)).collect()
    }
    /// To the minute or one beside it: others round differently.
    fn close(got: &[String], want: &str) {
        let m = |s: &str| s.split_once(':').map(|(h, m)| h.parse::<i64>().unwrap() * 60 + m.parse::<i64>().unwrap()).unwrap();
        for (g, w) in got.iter().zip(want.split(' ')) {
            assert!((m(g) - m(w)).abs() <= 1, "{got:?} instead of {want}");
        }
    }

    #[test]
    fn agrees_with_published_times() {
        let cfg = PrayerCfg::default();
        close(&times(Date::new(2026, 12, 27), MAKKAH, 3, &cfg, false), "05:35 06:57 12:22 15:26 17:47 19:17");
        // In Ramadan Isha is two hours after Maghrib there.
        close(&times(Date::new(2026, 2, 20), MAKKAH, 3, &cfg, true), "05:31 06:48 12:34 15:53 18:21 20:21");
        let league = PrayerCfg { method: Method::MuslimWorldLeague, ..PrayerCfg::default() };
        // It does not get dark in London in June.
        close(&times(Date::new(2026, 6, 21), (51.5, -0.12), 1, &league, false), "02:31 04:43 13:02 17:25 21:21 23:27");
        let hanafi = PrayerCfg { asr: AsrRule::Hanafi, ..league };
        close(&times(Date::new(2026, 6, 21), (41.01, 28.98), 3, &hanafi, false), "03:24 05:32 13:06 18:21 20:40 22:38");
    }
    #[test]
    fn stays_in_order_all_year_and_everywhere() {
        for (lat, lon) in [MAKKAH, (0.0, 0.0), (-33.9, 151.2), (21.3, -157.8), (59.9, 10.7), (40.7, -74.0), (-36.8, 174.8)] {
            for n in 0..366 {
                for &method in Method::ALL {
                    let cfg = PrayerCfg { method, ..PrayerCfg::default() };
                    let t = of_day(Date::new(2027, 1, 1).add(n), (lat, lon), &cfg, false).unwrap();
                    assert!(t.windows(2).all(|w| w[0] < w[1]), "{lat} {lon} {n} {method:?} {t:?}");
                }
            }
        }
        // The sun does not set on Svalbard in June.
        assert!(of_day(Date::new(2026, 6, 21), (78.2, 15.6), &PrayerCfg::default(), false).is_none());
    }
    fn makkah(cfg: &PrayerCfg) -> Times {
        Times::new(Date::new(2026, 12, 27), MAKKAH, cfg, String::new(), |_| false, |t| t + 3 * 3600).unwrap()
    }
    #[test]
    fn counts_to_the_next_and_from_the_last() {
        let cfg = PrayerCfg::default();
        let (t, day) = (makkah(&cfg), Date::new(2026, 12, 27));
        let asr = t.today[3];
        let b = t.between(asr - 80 * 60 + 25).unwrap();
        assert_eq!((b.next.0, b.left, b.last.0), (Prayer::Asr, 80 * 60, Prayer::Dhuhr));
        assert_eq!(tells(&b, &cfg), Tells::Next(Prayer::Asr, 80 * 60));
        // At the call itself it is that one's turn, for a while.
        let b = t.between(asr).unwrap();
        assert_eq!((b.last.0, b.since, b.share()), (Prayer::Asr, 0, 0.0));
        assert_eq!(tells(&b, &cfg), Tells::Since(Prayer::Asr, 0));
        assert_eq!(tells(&t.between(asr + cfg.count_up * 60).unwrap(), &cfg), Tells::Next(Prayer::Maghrib, b.left - cfg.count_up * 60));
        // Before Fajr the last one was yesterday, after Isha the next is tomorrow, and sunrise is none of them.
        assert_eq!(t.between(day.at(60)).unwrap().last.0, Prayer::Isha);
        assert_eq!(t.between(day.at(23 * 60)).unwrap().next.0, Prayer::Fajr);
        assert_eq!(t.listed(day.at(23 * 60))[0], t.between(day.at(23 * 60)).unwrap().next.1);
        assert_eq!(t.listed(day.at(60)), t.today);
        assert_eq!(t.between(t.today[1] + 60).unwrap().next.0, Prayer::Dhuhr);
        let always = PrayerCfg { shows: PrayerShows::Since, ..cfg.clone() };
        assert_eq!(tells(&t.between(asr - 60).unwrap(), &always), Tells::Since(Prayer::Dhuhr, asr - 60 - t.today[2]));
    }
    #[test]
    fn a_correction_moves_one_of_them() {
        let mut cfg = PrayerCfg::default();
        let before = makkah(&cfg).today;
        cfg.shift.insert(Prayer::Fajr, -4);
        let after = makkah(&cfg).today;
        assert_eq!((after[0], after[3]), (before[0] - 240, before[3]));
    }
    #[test]
    fn says_it_in_both_languages() {
        let (en, ar) = (PrayerCfg::default(), PrayerCfg { names: PrayerNames::Arabic, ..PrayerCfg::default() });
        assert_eq!(sentence(Tells::Next(Prayer::Asr, 80 * 60), &en, false), "Asr in 1h 20m");
        assert_eq!(sentence(Tells::Since(Prayer::Dhuhr, 12 * 60), &en, true), "Jumuah 12m ago");
        // Every Arabic text says that it is one, so that it is drawn from right to left.
        let says = |t, want: &str| assert_eq!(sentence(t, &ar, false), format!("{RTL}{want}"));
        says(Tells::Next(Prayer::Asr, 80 * 60), "العصر بعد ساعة و20 دقيقة");
        says(Tells::Next(Prayer::Fajr, 10 * 3600 + 120), "الفجر بعد 10 ساعات ودقيقتين");
        says(Tells::Since(Prayer::Dhuhr, 2 * 3600 + 300), "الظهر قبل ساعتين و5 دقائق");
        says(Tells::Since(Prayer::Isha, 0), "العشاء الآن");
        let all = [until(7200, ar.names), ago(720, ar.names), ago(0, ar.names), length(4800, ar.names), clock(13 * 3600, true, ar.names), moon((1448, 7, 18), ar.names)];
        assert!(all.iter().all(|s| s.starts_with(RTL)), "{all:?}");
        assert_eq!((until(7200, en.names), moon((1448, 7, 18), en.names)), ("in 2h".into(), "18 Rajab 1448".into()));
        assert_eq!((clock(15 * 3600 + 720, false, ar.names), clock(300, false, ar.names)), (format!("{RTL}3:12 م"), format!("{RTL}12:05 ص")));
        assert!(friday(Date::new(2026, 12, 25).at(700)) && !friday(Date::new(2026, 12, 27).at(700)));
    }
}
