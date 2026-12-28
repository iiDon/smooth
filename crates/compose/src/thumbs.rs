//! Live pictures of other windows, drawn by the window manager on top of everything else in ours.
use smooth_motion::{Animated, Spring};
use smooth_shapes::{rect, Rect};
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::*;
use windows_numerics::Matrix3x2;

type Shared = unsafe extern "system" fn(HWND, HWND, u32, *const DWM_THUMBNAIL_PROPERTIES, *mut c_void, *mut *mut c_void, *mut isize) -> HRESULT;

/// Not in the documentation, but what the system's own window switcher is made of. Without it
/// the pictures still work, only their corners are square.
fn shared() -> Option<Shared> {
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("dwmapi.dll")).ok()?, PCSTR(147 as _))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Shared>(f))
    }
}

struct Tree {
    dev: IDCompositionDesktopDevice,
    host: IDCompositionVisual2,
    _target: IDCompositionTarget,
}

impl Tree {
    fn new(win: HWND) -> Option<Tree> {
        unsafe {
            (|| -> Result<Tree> {
                let dev: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
                let _target = dev.CreateTargetForHwnd(win, true)?;
                let host = dev.CreateVisual()?;
                _target.SetRoot(&host)?;
                Ok(Tree { dev, host, _target })
            })()
            .ok()
        }
    }
    fn valid(&self) -> bool {
        unsafe {
            match self.dev.cast::<IDCompositionDevice>() {
                Ok(d) => d.CheckDeviceState().is_ok_and(|ok| ok.as_bool()),
                Err(_) => true,
            }
        }
    }
}

pub struct Thumbs {
    win: HWND,
    tree: Option<Tree>,
    shown: Vec<Pic>,
    /// On their way out, and until when.
    gone: Vec<(Pic, Instant)>,
    /// The last list applied on the current tree, including windows DWM refused to register.
    wanted: Vec<(isize, Rect)>,
    /// A window of which only a part is shown, and that part.
    part: Option<(isize, Rect)>,
}

/// How a picture that was not there before comes in.
#[derive(Clone, Copy, Debug, Default)]
pub struct Enter {
    /// Where it sets out from; `None`: it is simply there.
    pub from: Option<Rect>,
    pub fade: Duration,
}

struct Pic {
    source: isize,
    /// The place it was given, and the part of it that it fills.
    at: Rect,
    fills: Rect,
    size: (f32, f32),
    id: isize,
    /// Only with rounded corners. Left, top and scale are mirrored here while the compositor moves them.
    page: Option<Page>,
}

struct Page {
    visual: IDCompositionVisual2,
    matrix: IDCompositionMatrixTransform,
    now: [Animated; 3],
}

/// How big a window of that size is in a place, and where in it.
fn fit(at: Rect, (w, h): (f32, f32)) -> (Rect, f32) {
    let k = (at.w / w).min(at.h / h).min(1.0);
    let q = at.center((w * k).round(), (h * k).round());
    (rect(q.x.round(), q.y.round(), q.w, q.h), k)
}

/// A spring as the pieces of cubic curves the compositor can play by itself, at the pace of each screen:
/// when each begins, and its four coefficients.
fn pieces(spring: Spring, x0: f32, v0: f32, to: f32) -> (Vec<(f64, [f32; 4])>, f64) {
    let time = spring.settle(0.001);
    let n = (time / 0.02).ceil().max(1.0) as usize;
    let h = time / n as f32;
    let mut out = Vec::with_capacity(n);
    let (mut p0, mut m0) = (x0, v0);
    for i in 0..n {
        let (p1, m1) = spring.sample(x0, v0, to, (i + 1) as f32 * h);
        let d = (p1 - p0) / h;
        out.push(((i as f32 * h) as f64, [p0, m0, (3.0 * d - 2.0 * m0 - m1) / h, (m0 + m1 - 2.0 * d) / (h * h)]));
        (p0, m0) = (p1, m1);
    }
    (out, time as f64)
}

impl Tree {
    fn spring(&self, spring: Spring, x0: f32, v0: f32, to: f32) -> Result<IDCompositionAnimation> {
        unsafe {
            let a = self.dev.CreateAnimation()?;
            let (v, end) = pieces(spring, x0, v0, to);
            for (t, [c, l, q, u]) in v {
                a.AddCubic(t, c, l, q, u)?;
            }
            a.End(end, to)?;
            Ok(a)
        }
    }
    /// Quick start, soft landing.
    fn fade(&self, v: &IDCompositionVisual2, from: f32, to: f32, time: Duration) -> Result<()> {
        unsafe {
            let v: IDCompositionVisual3 = v.cast()?;
            let t = time.as_secs_f32();
            if t < 0.005 {
                return v.SetOpacity2(to);
            }
            let (a, d) = (self.dev.CreateAnimation()?, to - from);
            a.AddCubic(0.0, from, 3.0 * d / t, -3.0 * d / (t * t), d / (t * t * t))?;
            a.End(t as f64, to)?;
            v.SetOpacity(&a)
        }
    }
}

impl Page {
    fn go(&mut self, t: &Tree, to: [f32; 3], on: Option<Spring>) -> Result<()> {
        let now = Instant::now();
        for (i, to) in to.into_iter().enumerate() {
            let a = &mut self.now[i];
            if a.target() == to && (on.is_some() || a.settled(now)) {
                continue;
            }
            let (x, v) = a.at(now);
            a.go(now, to, on);
            // Left and top are the last row of the matrix, the scale is there twice.
            let cells: &[(i32, i32)] = match i {
                0 => &[(2, 0)],
                1 => &[(2, 1)],
                _ => &[(0, 0), (1, 1)],
            };
            let play = on.map(|s| t.spring(s, x, v, to)).transpose()?;
            for (row, col) in cells {
                unsafe {
                    match &play {
                        Some(a) => self.matrix.SetMatrixElement(*row, *col, a)?,
                        None => self.matrix.SetMatrixElement2(*row, *col, to)?,
                    }
                }
            }
        }
        Ok(())
    }
    fn left(&self, now: Instant) -> Duration {
        self.now.iter().zip([0.6, 0.6, 0.0008]).map(|(a, eps)| a.left(now, eps)).max().unwrap_or_default()
    }
}

#[derive(Debug, PartialEq)]
enum Recovery {
    /// Committed cleanly, or nothing needed DirectComposition.
    Done,
    /// Device failed on first try: drop it, build a fresh one, and try rounded thumbnails again.
    Rebuild,
    /// Still failing after a rebuild: drop it and fall back to plain DWM thumbnails.
    Plain,
}

fn after_commit(ok: bool, rebuilt: bool) -> Recovery {
    if ok {
        Recovery::Done
    } else if !rebuilt {
        Recovery::Rebuild
    } else {
        Recovery::Plain
    }
}

fn settled(tree_valid: bool, wanted: &[(isize, Rect)], list: &[(isize, Rect)]) -> bool {
    tree_valid && wanted == list
}

impl Thumbs {
    pub fn new(win: isize) -> Thumbs {
        Thumbs { win: HWND(win as _), tree: None, shown: vec![], gone: vec![], wanted: vec![], part: None }
    }
    /// Of this window only show a part, in its own pixels. The desktop is one window behind all screens.
    pub fn part(&mut self, win: isize, part: Rect) {
        self.part = Some((win, part));
    }
    /// Whether the composition device, if created, is still valid.
    pub fn healthy(&self) -> bool {
        self.tree.as_ref().is_none_or(Tree::valid)
    }
    fn tree(&mut self) -> Option<&Tree> {
        if !self.healthy() {
            self.tree = None;
        }
        if self.tree.is_none() {
            self.tree = Tree::new(self.win);
        }
        self.tree.as_ref()
    }
    /// Whether this exact list has already been applied on a healthy device.
    pub fn shows(&self, list: &[(isize, Rect)]) -> bool {
        settled(self.healthy(), &self.wanted, list)
    }
    /// Drop the composition device so the next preview builds a fresh one after a display or DWM reset.
    pub fn recover(&mut self) {
        self.clear();
        self.tree = None;
    }
    /// Show exactly these windows at these places, in pixels of our window. Each is fitted inside its place.
    pub fn show(&mut self, list: &[(isize, Rect)], radius: f32) {
        self.play(list, radius, None, &|_, _| Enter::default());
    }
    /// The same, but what is there already moves on a spring, what is new comes in as `enter` says for its window and
    /// place, and what is no longer wanted fades. The compositor does all of it.
    pub fn play(&mut self, list: &[(isize, Rect)], radius: f32, on: Option<Spring>, enter: &dyn Fn(isize, Rect) -> Enter) {
        if !self.healthy() {
            self.recover();
        }
        if self.wanted == list {
            return;
        }
        self.apply(list, radius, true, on, enter);
        let mut rebuilt = false;
        loop {
            let ok = self.tree.as_ref().is_none_or(|t| unsafe { t.dev.Commit() }.is_ok());
            match after_commit(ok, rebuilt) {
                Recovery::Done => break,
                Recovery::Rebuild => {
                    rebuilt = true;
                    self.recover();
                    self.apply(list, radius, true, None, &|_, _| Enter::default());
                }
                Recovery::Plain => {
                    self.recover();
                    self.apply(list, radius, false, None, &|_, _| Enter::default());
                    break;
                }
            }
        }
        self.wanted.clear();
        self.wanted.extend_from_slice(list);
    }
    fn apply(&mut self, list: &[(isize, Rect)], radius: f32, rounded: bool, on: Option<Spring>, enter: &dyn Fn(isize, Rect) -> Enter) {
        let mut old = std::mem::take(&mut self.shown);
        for (source, at) in list {
            // Starting over makes it blink, so one that has only moved is moved. One without rounded corners cannot
            // change its size; rounding to whole pixels may have changed that by one.
            let same = |p: &Pic| p.source == *source && (p.page.is_some() || (p.at.w - at.w).abs() < 1.5 && (p.at.h - at.h).abs() < 1.5);
            let pic = match old.iter().position(same) {
                Some(i) => Some(old.remove(i).moved(self.tree.as_ref(), *at, on)),
                None => self.add(*source, *at, radius, rounded, on, enter(*source, *at)),
            };
            self.shown.extend(pic);
        }
        for p in old {
            self.send_off(p, None, None, if on.is_some() { Duration::from_millis(110) } else { Duration::ZERO });
        }
    }
    /// Let one go: to a place, if it has one, and fading, if that takes any time. It is there until both are over.
    fn send_off(&mut self, mut p: Pic, to: Option<Rect>, on: Option<Spring>, fade: Duration) {
        let time = match (&mut p.page, &self.tree) {
            (Some(page), Some(t)) => {
                if let Some(to) = to {
                    let (q, k) = fit(to, p.size);
                    let _ = page.go(t, [q.x, q.y, k], on);
                }
                if !fade.is_zero() {
                    let _ = t.fade(&page.visual, 1.0, 0.0, fade);
                }
                page.left(Instant::now()).max(fade)
            }
            _ => Duration::ZERO,
        };
        if time.is_zero() {
            self.drop_pic(p);
        } else {
            self.gone.push((p, Instant::now() + time));
        }
    }
    /// Take all of them away: those `to` knows a place for go there, `front` above the others, and the rest fade.
    /// Returns how long that takes.
    pub fn leave(&mut self, to: &dyn Fn(isize) -> Option<Rect>, front: Option<isize>, on: Option<Spring>, fade: Duration) -> Duration {
        self.wanted.clear();
        let now = Instant::now();
        for p in std::mem::take(&mut self.shown) {
            if let (true, Some(page), Some(t)) = (front == Some(p.source), &p.page, &self.tree) {
                unsafe {
                    let _ = t.host.RemoveVisual(&page.visual);
                    let _ = t.host.AddVisual(&page.visual, false, None);
                }
            }
            let to = to(p.source);
            self.send_off(p, to, on, if to.is_some() { Duration::ZERO } else { fade });
        }
        self.commit();
        self.gone.iter().map(|g| g.1.saturating_duration_since(now)).max().unwrap_or_default()
    }
    /// Remove those that have left. Returns when to call again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        if self.gone.iter().any(|g| now >= g.1) {
            for (p, t) in std::mem::take(&mut self.gone) {
                if now >= t {
                    self.drop_pic(p);
                } else {
                    self.gone.push((p, t));
                }
            }
            self.commit();
        }
        self.gone.iter().map(|g| g.1).min()
    }
    fn commit(&mut self) {
        if let Some(t) = &self.tree {
            if !t.valid() || unsafe { t.dev.Commit() }.is_err() {
                self.tree = None;
            }
        }
    }
    pub fn clear(&mut self) {
        self.wanted.clear();
        if self.shown.is_empty() && self.gone.is_empty() {
            if !self.healthy() {
                self.tree = None;
            }
            return;
        }
        let gone = std::mem::take(&mut self.gone).into_iter().map(|g| g.0);
        for p in std::mem::take(&mut self.shown).into_iter().chain(gone) {
            self.drop_pic(p);
        }
        self.commit();
    }
    fn drop_pic(&self, p: Pic) {
        unsafe {
            let _ = DwmUnregisterThumbnail(p.id);
            if let (Some(v), Some(t)) = (p.page, &self.tree) {
                let _ = t.host.RemoveVisual(&v.visual);
            }
        }
    }
    fn add(&mut self, src: isize, at: Rect, radius: f32, rounded: bool, on: Option<Spring>, enter: Enter) -> Option<Pic> {
        let win = self.win;
        let source = HWND(src as _);
        unsafe {
            let plain = DwmRegisterThumbnail(win, source).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            if size.cx <= 0 || size.cy <= 0 {
                let _ = DwmUnregisterThumbnail(plain);
                return None;
            }
            let part = self.part.filter(|p| p.0 == src).map(|p| p.1);
            let (w, h) = part.map_or((size.cx as f32, size.cy as f32), |p| (p.w, p.h));
            let (q, k) = fit(at, (w, h));
            let whole = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
            let seen = part.map_or(whole, |p| RECT { left: p.x as i32, top: p.y as i32, right: p.right() as i32, bottom: p.bottom() as i32 });
            if rounded {
                if let (Some(f), Some(t)) = (shared(), self.tree()) {
                    const ENABLE_3D: u32 = 0x400_0000;
                    let p = DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                        rcDestination: whole,
                        rcSource: seen,
                        opacity: 255,
                        fVisible: true.into(),
                        ..Default::default()
                    };
                    let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
                    if f(win, source, 2, &p, t.dev.as_raw(), &mut v, &mut id).is_ok() && !v.is_null() {
                        let v = IUnknown::from_raw(v);
                        let from = enter.from.filter(|_| on.is_some()).map_or((q, k), |r| fit(r, (w, h)));
                        if let Ok(mut page) = place(t, &v, from, k, (w, h), radius) {
                            let _ = page.go(t, [q.x, q.y, k], on);
                            if !enter.fade.is_zero() {
                                let _ = t.fade(&page.visual, 0.0, 1.0, enter.fade);
                            }
                            let _ = DwmUnregisterThumbnail(plain);
                            return Some(Pic { source: src, at, fills: q, size: (w, h), id, page: Some(page) });
                        }
                        let _ = DwmUnregisterThumbnail(id);
                    }
                }
            }
            if part.is_some() {
                let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTSOURCE, rcSource: seen, ..Default::default() };
                let _ = DwmUpdateThumbnailProperties(plain, &p);
            }
            let p = Pic { source: src, at, fills: q, size: (w, h), id: plain, page: None };
            p.put();
            Some(p)
        }
    }
}

impl Pic {
    fn moved(mut self, t: Option<&Tree>, at: Rect, on: Option<Spring>) -> Pic {
        let (q, k) = fit(at, self.size);
        // Without a change of size a whole step stays a whole step.
        let same = (self.at.w - at.w).abs() < 1.5 && (self.at.h - at.h).abs() < 1.5;
        self.fills = if same { self.fills.offset(at.x - self.at.x, at.y - self.at.y) } else { q };
        self.at = at;
        match (&mut self.page, t) {
            (Some(p), Some(t)) => {
                let k = if same { p.now[2].target() } else { k };
                let _ = p.go(t, [self.fills.x, self.fills.y, k], on);
            }
            _ => self.put(),
        }
        self
    }
    /// For one without rounded corners.
    fn put(&self) {
        let q = self.fills;
        let to = RECT { left: q.x as i32, top: q.y as i32, right: q.right() as i32, bottom: q.bottom() as i32 };
        let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION, rcDestination: to, fVisible: true.into(), ..Default::default() };
        unsafe {
            let _ = DwmUpdateThumbnailProperties(self.id, &p);
        }
    }
}

/// `at`: where it is to begin with; `k`: how big it is going to be, which the corners are made for.
fn place(t: &Tree, v: &IUnknown, at: (Rect, f32), k: f32, size: (f32, f32), radius: f32) -> Result<Page> {
    unsafe {
        let v: IDCompositionVisual2 = v.cast()?;
        let clip = t.dev.CreateRectangleClip()?;
        clip.SetLeft2(0.0)?;
        clip.SetTop2(0.0)?;
        clip.SetRight2(size.0)?;
        clip.SetBottom2(size.1)?;
        let q = radius / k;
        clip.SetTopLeftRadiusX2(q)?;
        clip.SetTopLeftRadiusY2(q)?;
        clip.SetTopRightRadiusX2(q)?;
        clip.SetTopRightRadiusY2(q)?;
        clip.SetBottomLeftRadiusX2(q)?;
        clip.SetBottomLeftRadiusY2(q)?;
        clip.SetBottomRightRadiusX2(q)?;
        clip.SetBottomRightRadiusY2(q)?;
        let page = t.dev.CreateVisual()?;
        let matrix = t.dev.CreateMatrixTransform()?;
        let (r, k) = at;
        matrix.SetMatrix(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: r.x, M32: r.y })?;
        page.SetTransform(&matrix)?;
        page.SetClip(&clip)?;
        page.AddVisual(&v, false, None)?;
        t.host.AddVisual(&page, false, None)?;
        Ok(Page { visual: page, matrix, now: [r.x, r.y, k].map(Animated::new) })
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_failure_rebuilds_once_then_falls_back_to_plain() {
        assert_eq!(after_commit(true, false), Recovery::Done);
        assert_eq!(after_commit(true, true), Recovery::Done);
        assert_eq!(after_commit(false, false), Recovery::Rebuild);
        assert_eq!(after_commit(false, true), Recovery::Plain);
    }

    #[test]
    fn cubic_pieces_follow_the_spring() {
        for (spring, v0) in [(Spring::new(17.0, 0.86), 0.0), (Spring::new(21.0, 1.0), -900.0)] {
            let (v, end) = pieces(spring, 1200.0, v0, 80.0);
            assert_eq!(v[0].0, 0.0);
            for i in 0..200 {
                let t = end * i as f64 / 200.0;
                let (begin, [c, l, q, u]) = *v.iter().rev().find(|p| p.0 <= t).unwrap();
                let d = (t - begin) as f32;
                let x = c + d * (l + d * (q + d * u));
                assert!((x - spring.sample(1200.0, v0, 80.0, t as f32).0).abs() < 1.0, "at {t}: {x}");
            }
        }
    }

    #[test]
    fn settled_list_requires_a_healthy_device_and_matching_targets() {
        let a = [(1, rect(0.0, 0.0, 100.0, 60.0))];
        let b = [(2, rect(0.0, 0.0, 100.0, 60.0))];
        assert!(settled(true, &a, &a));
        assert!(!settled(false, &a, &a), "a lost device must rebuild even for the same list");
        assert!(!settled(true, &a, &b));
        assert!(!settled(true, &[], &a));
    }
}
