//! Taking a picture of a part of the screen: everything stands still, a rectangle is drawn, and what is in it is on the
//! clipboard. All of it is plain GDI in a window that lives for as long as the choosing takes, so nothing stays behind.
//! A few buttons at the top of the screen offer other ways: a window, a whole screen, any shape, the words, a colour.
use crate::clipboard::{self, Clip};
use crate::image::Pixels;
use crate::util::{id, pressed, Monitor};
use crate::Post;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("SmoothSnip");
/// Less than this in either direction was a click, or a hand that shook.
const LEAST: i32 = 4;
/// The dark comes and goes in steps, one with every tick of its timer.
const DUSK: usize = 2;
const STEP: u8 = 43;
/// A picture to look at while it flies away needs no more pixels than this.
const FINE: u32 = 1600;
/// Around the chosen part, for its line and the label with its size.
const LINE: i32 = 2;
const LABEL: (i32, i32) = (128, 30);
/// The buttons, in units of the interface: how large one is, what is around them, and how far they are from the top.
const BUTTON: (f32, f32) = (46.0, 40.0);
const PAD: f32 = 6.0;
const TOP: f32 = 22.0;
/// Between two groups of them.
const APART: f32 = 13.0;
/// The name of the button under the pointer.
const NAME: (f32, f32) = (150.0, 28.0);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tool {
    Area,
    Window,
    Screen,
    Shape,
    Words,
    Colour,
    Close,
}
const TOOLS: [(Tool, char, &str); 7] = [
    (Tool::Area, '\u{F407}', "Rectangle"),
    (Tool::Window, '\u{F7ED}', "Window"),
    (Tool::Screen, '\u{E7F4}', "Whole screen"),
    (Tool::Shape, '\u{F408}', "Any shape"),
    (Tool::Words, '\u{E8D2}', "Copy the text"),
    (Tool::Colour, '\u{EF3C}', "Colour"),
    (Tool::Close, '\u{E711}', "Close  (Esc)"),
];

/// What came of it.
pub enum Taken {
    /// Where on the desktop it was: left, top, right, bottom.
    Picture(Pixels, (i32, i32, i32, i32)),
    /// The words in the chosen part, if there were any.
    Words(Option<String>),
    /// Rather a colour than a picture.
    Colour,
}

static BUSY: AtomicBool = AtomicBool::new(false);

/// A bitmap whose pixels are ours to read, from the top row down.
struct Sheet {
    dc: HDC,
    map: HBITMAP,
    was: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}
impl Sheet {
    fn new(w: i32, h: i32) -> Option<Sheet> {
        unsafe {
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let map = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let dc = CreateCompatibleDC(None);
            let was = SelectObject(dc, map.into());
            Some(Sheet { dc, map, was, bits: bits as *mut u8, w, h })
        }
    }
    fn pixels(&self) -> &[u8] {
        // SAFETY: the section is that big and lives as long as `self`.
        unsafe { std::slice::from_raw_parts(self.bits, self.w as usize * self.h as usize * 4) }
    }
    fn pixels_mut(&mut self) -> &mut [u8] {
        // SAFETY: as above, and nobody else has it now.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize * 4) }
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.was);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.map.into());
        }
    }
}

struct Choice {
    bright: Sheet,
    dark: Sheet,
    tool: Tool,
    from: Option<(i32, i32)>,
    to: (i32, i32),
    /// The way of the pointer, while any shape is drawn.
    path: Vec<POINT>,
    taken: Option<RECT>,
    /// From here on everything is where it is in the window. The windows are listed from front to back.
    windows: Vec<RECT>,
    screens: Vec<(RECT, f32)>,
    /// The screen with the buttons, and which of them is under the pointer.
    screen: usize,
    over: Option<usize>,
    /// It has had the keyboard, so losing it means that somebody went elsewhere.
    active: bool,
    /// How dark it is by now.
    shade: u8,
}
impl Choice {
    fn size(&self) -> (i32, i32) {
        (self.bright.w, self.bright.h)
    }
    /// What would be taken now.
    fn part(&self) -> Option<RECT> {
        let (w, h) = self.size();
        let holds = |r: &&RECT| inside(r, self.to);
        match self.tool {
            Tool::Window => self.windows.iter().find(holds).copied(),
            Tool::Screen => self.screens.iter().map(|s| &s.0).find(holds).copied(),
            Tool::Shape => bounds(&self.path, w, h),
            _ => Some(between(self.from?, self.to, w, h)),
        }
    }
    fn buttons(&self) -> Option<Buttons> {
        // They are not in the way of what is being drawn.
        let (r, scale) = *self.screens.get(self.screen).filter(|_| self.from.is_none())?;
        Some(buttons(r, scale))
    }
    /// The pointer is somewhere else. Returns what has to be painted again.
    fn go(&mut self, p: (i32, i32)) -> Vec<RECT> {
        let mut stale = vec![];
        if self.from.is_none() {
            let was = self.buttons().map(|b| b.all());
            if let Some(n) = self.screens.iter().position(|s| inside(&s.0, p)).filter(|n| *n != self.screen) {
                self.screen = n;
                stale.extend(was);
                stale.extend(self.buttons().map(|b| b.all()));
            }
            let over = self.buttons().and_then(|b| b.at(p));
            if over != self.over {
                self.over = over;
                stale.extend(self.buttons().map(|b| b.all()));
            }
        }
        let was = self.part();
        self.to = p;
        if self.from.is_some() && self.tool == Tool::Shape && self.path.last().is_none_or(|l| (l.x, l.y) != p) {
            self.path.push(POINT { x: p.0, y: p.1 });
        }
        let now = self.part();
        if was != now || self.tool == Tool::Shape && self.from.is_some() {
            stale.extend([was, now].into_iter().flatten().map(around));
        }
        stale
    }
}
thread_local!(static CHOICE: RefCell<Option<Choice>> = const { RefCell::new(None) });

/// The rectangle between two points, whichever way it was drawn, both of them inside.
fn between(a: (i32, i32), b: (i32, i32), w: i32, h: i32) -> RECT {
    RECT { left: a.0.min(b.0).clamp(0, w), top: a.1.min(b.1).clamp(0, h), right: (a.0.max(b.0) + 1).clamp(0, w), bottom: (a.1.max(b.1) + 1).clamp(0, h) }
}
fn big_enough(r: &RECT) -> bool {
    r.right - r.left >= LEAST && r.bottom - r.top >= LEAST
}
fn inside(r: &RECT, p: (i32, i32)) -> bool {
    (r.left..r.right).contains(&p.0) && (r.top..r.bottom).contains(&p.1)
}
/// Everything the pointer has been to.
fn bounds(path: &[POINT], w: i32, h: i32) -> Option<RECT> {
    let (x, y) = (path.iter().map(|p| p.x), path.iter().map(|p| p.y));
    Some(between((x.clone().min()?, y.clone().min()?), (x.max()?, y.max()?), w, h))
}

/// Where the buttons are.
struct Buttons {
    ground: RECT,
    each: [RECT; TOOLS.len()],
    lines: [i32; 2],
    scale: f32,
}
fn buttons(screen: RECT, scale: f32) -> Buttons {
    let px = |v: f32| (v * scale).round() as i32;
    let w = px(PAD) * 2 + px(BUTTON.0) * TOOLS.len() as i32 + px(APART) * 2;
    let left = (screen.left + screen.right - w) / 2;
    let top = screen.top + px(TOP);
    let ground = RECT { left, top, right: left + w, bottom: top + px(BUTTON.1) + px(PAD) * 2 };
    let mut x = left + px(PAD);
    let mut lines = [0; 2];
    let each = TOOLS.map(|(t, ..)| {
        // The ways to choose a part, what else there is, and the way out.
        if let Some(n) = [Tool::Words, Tool::Close].iter().position(|a| *a == t) {
            lines[n] = x + px(APART) / 2;
            x += px(APART);
        }
        let r = RECT { left: x, top: top + px(PAD), right: x + px(BUTTON.0), bottom: top + px(PAD) + px(BUTTON.1) };
        x = r.right;
        r
    });
    Buttons { ground, each, lines, scale }
}
impl Buttons {
    fn at(&self, p: (i32, i32)) -> Option<usize> {
        self.each.iter().position(|r| inside(r, p))
    }
    fn name(&self, n: usize) -> RECT {
        let px = |v: f32| (v * self.scale).round() as i32;
        let (mid, top) = ((self.each[n].left + self.each[n].right) / 2, self.ground.bottom + px(8.0));
        RECT { left: mid - px(NAME.0) / 2, top, right: mid + px(NAME.0) / 2, bottom: top + px(NAME.1) }
    }
    /// With the names below.
    fn all(&self) -> RECT {
        RECT { left: self.name(0).left - 1, top: self.ground.top - 1, right: self.name(TOOLS.len() - 1).right + 1, bottom: self.name(0).bottom + 1 }
    }
}

/// What has to be painted again when the choice changes there.
fn around(r: RECT) -> RECT {
    RECT { left: r.left - LINE - 2, top: r.top - LINE - LABEL.1 - 8, right: (r.right + LINE + 2).max(r.left + LABEL.0 + 4), bottom: r.bottom + LINE + LABEL.1 + 8 }
}
/// The part of a picture inside a rectangle.
fn cut(all: &[u8], width: i32, r: &RECT) -> Pixels {
    let (w, h) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
    let mut bgra = Vec::with_capacity(w * h * 4);
    for y in r.top as usize..r.bottom as usize {
        let at = (y * width as usize + r.left as usize) * 4;
        bgra.extend_from_slice(&all[at..at + w * 4]);
    }
    bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|q| q[3] = 255);
    Pixels { w: w as u32, h: h as u32, bgra }
}

fn point(l: LPARAM) -> (i32, i32) {
    ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32)
}

/// How much of a pixel lies in a rectangle with round corners.
fn cover(r: &RECT, round: f32, x: i32, y: i32) -> f32 {
    let (hw, hh) = ((r.right - r.left) as f32 / 2.0, (r.bottom - r.top) as f32 / 2.0);
    let dx = (x as f32 + 0.5 - r.left as f32 - hw).abs() - hw + round;
    let dy = (y as f32 + 0.5 - r.top as f32 - hh).abs() - hh + round;
    let off = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - round;
    (0.5 - off).clamp(0.0, 1.0)
}
/// What is painted, put together out of sight so that nothing flickers: a part of the window.
struct Canvas {
    sheet: Sheet,
    x: i32,
    y: i32,
}
impl Canvas {
    fn new(r: &RECT) -> Option<Canvas> {
        let sheet = Sheet::new(r.right - r.left, r.bottom - r.top)?;
        unsafe {
            let _ = SetViewportOrgEx(sheet.dc, -r.left, -r.top, None);
            SetBkMode(sheet.dc, TRANSPARENT);
        }
        Some(Canvas { sheet, x: r.left, y: r.top })
    }
    fn copy(&self, from: &Sheet, r: &RECT) {
        unsafe {
            let _ = BitBlt(self.sheet.dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(from.dc), r.left, r.top, SRCCOPY);
        }
    }
    /// A rectangle with round corners, `strength` of 1 hides what is below.
    fn round(&mut self, r: &RECT, round: f32, color: [u8; 3], strength: f32) {
        // What GDI still has to draw belongs below.
        unsafe {
            let _ = GdiFlush();
        }
        let (x0, y0, w, h) = (self.x, self.y, self.sheet.w, self.sheet.h);
        let all = self.sheet.pixels_mut();
        for y in r.top.max(y0)..r.bottom.min(y0 + h) {
            for x in r.left.max(x0)..r.right.min(x0 + w) {
                let a = cover(r, round, x, y) * strength;
                let at = (((y - y0) * w + x - x0) * 4) as usize;
                for (to, c) in all[at..at + 3].iter_mut().zip(color) {
                    *to = (*to as f32 + (c as f32 - *to as f32) * a).round() as u8;
                }
            }
        }
    }
    /// The ground of everything that is written on, with a thin line around it as on the bar.
    fn plate(&mut self, r: &RECT, round: f32) {
        self.round(r, round, [92, 80, 74], 1.0);
        self.round(&RECT { left: r.left + 1, top: r.top + 1, right: r.right - 1, bottom: r.bottom - 1 }, round - 1.0, [32, 24, 20], 1.0);
    }
    fn write(&self, text: &str, r: &RECT, face: PCWSTR, size: f32, weight: i32) {
        unsafe {
            let dc = self.sheet.dc;
            let font = CreateFontW(-size.round() as i32, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, face);
            let old = SelectObject(dc, font.into());
            SetTextColor(dc, COLORREF(0x00ff_ffff));
            let mut text: Vec<u16> = text.encode_utf16().collect();
            DrawTextW(dc, &mut text, &mut r.clone(), DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
        }
    }
}

fn paint_part(p: &mut Canvas, c: &Choice, s: &RECT) {
    let dc = p.sheet.dc;
    unsafe {
        let white = COLORREF(0x00ff_ffff);
        if c.tool == Tool::Shape {
            let part = CreatePolygonRgn(&c.path, WINDING);
            // A region counts in pixels of the sheet.
            let _ = OffsetRgn(part, -p.x, -p.y);
            SelectClipRgn(dc, Some(part));
            p.copy(&c.bright, s);
            SelectClipRgn(dc, None);
            let _ = DeleteObject(part.into());
            let pen = CreatePen(PS_SOLID, LINE, white);
            let old = SelectObject(dc, pen.into());
            let _ = Polyline(dc, &c.path);
            SelectObject(dc, old);
            let _ = DeleteObject(pen.into());
        } else {
            let brush = CreateSolidBrush(white);
            // Around a whole screen there is no room for a line.
            let (w, h) = c.size();
            let line = RECT { left: (s.left - LINE).max(0), top: (s.top - LINE).max(0), right: (s.right + LINE).min(w), bottom: (s.bottom + LINE).min(h) };
            FillRect(dc, &line, brush);
            let _ = DeleteObject(brush.into());
            let d = if c.from.is_some() { 0 } else { LINE };
            p.copy(&c.bright, &RECT { left: s.left.max(line.left + d), top: s.top.max(line.top + d), right: s.right.min(line.right - d), bottom: s.bottom.min(line.bottom - d) });
        }
    }
    if c.from.is_some() && c.tool != Tool::Shape {
        // Its size, above it or, at the top of the screen, below.
        let y = if s.top - LABEL.1 - 6 >= 0 { s.top - LABEL.1 - 6 } else { s.bottom + 6 };
        let label = RECT { left: s.left, top: y, right: s.left + LABEL.0, bottom: y + LABEL.1 };
        p.plate(&label, 10.0);
        p.write(&format!("{} × {}", s.right - s.left, s.bottom - s.top), &label, w!("Segoe UI"), 15.0, 600);
    }
}
fn paint_buttons(p: &mut Canvas, c: &Choice, b: &Buttons) {
    let k = b.scale;
    p.plate(&b.ground, (b.ground.bottom - b.ground.top) as f32 / 2.0);
    for x in b.lines {
        let r = b.each[0];
        p.round(&RECT { left: x, top: r.top + (9.0 * k) as i32, right: x + 1, bottom: r.bottom - (9.0 * k) as i32 }, 0.0, [255; 3], 0.18);
    }
    for (n, (r, (tool, glyph, name))) in b.each.iter().zip(TOOLS).enumerate() {
        let strength = match (c.tool == tool, c.over == Some(n)) {
            (true, _) => 0.2,
            (_, true) => 0.1,
            _ => 0.0,
        };
        if strength > 0.0 {
            p.round(r, (r.bottom - r.top) as f32 / 2.0, [255; 3], strength);
        }
        p.write(&glyph.to_string(), r, w!("Segoe Fluent Icons"), 18.0 * k, 400);
        if c.over == Some(n) {
            let r = b.name(n);
            p.plate(&r, (r.bottom - r.top) as f32 / 2.0);
            p.write(name, &r, w!("Segoe UI"), 13.0 * k, 600);
        }
    }
}
unsafe fn paint(h: HWND, c: &Choice) {
    unsafe {
        let mut p = PAINTSTRUCT::default();
        let screen = BeginPaint(h, &mut p);
        let r = p.rcPaint;
        let (w, t) = (r.right - r.left, r.bottom - r.top);
        if let Some(mut canvas) = (w > 0 && t > 0).then(|| Canvas::new(&r)).flatten() {
            canvas.copy(&c.dark, &r);
            // With the pointer on a button nothing else is meant.
            if let Some(s) = c.part().filter(|_| c.over.is_none()) {
                paint_part(&mut canvas, c, &s);
            }
            if let Some(b) = c.buttons() {
                paint_buttons(&mut canvas, c, &b);
            }
            let _ = BitBlt(screen, r.left, r.top, w, t, Some(canvas.sheet.dc), r.left, r.top, SRCCOPY);
        }
        let _ = EndPaint(h, &p);
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let end = || {
            PostQuitMessage(0);
            LRESULT(0)
        };
        let all_new = || {
            let _ = InvalidateRect(Some(h), None, false);
        };
        match m {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let done = CHOICE.with_borrow(|c| c.as_ref().map(|c| paint(h, c)).is_some());
                if done {
                    return LRESULT(0);
                }
            }
            WM_SETCURSOR => {
                let over = CHOICE.with_borrow(|c| c.as_ref().is_some_and(|c| c.over.is_some()));
                if let Ok(c) = LoadCursorW(None, if over { IDC_HAND } else { IDC_CROSS }) {
                    SetCursor(Some(c));
                    return LRESULT(1);
                }
            }
            WM_LBUTTONDOWN => {
                let over = CHOICE.with_borrow_mut(|c| {
                    let c = c.as_mut()?;
                    c.go(point(l));
                    if let Some(n) = c.over {
                        c.tool = TOOLS[n].0;
                        return Some(c.tool);
                    }
                    c.path.clear();
                    c.from = Some(point(l));
                    None
                });
                all_new();
                match over {
                    Some(Tool::Close | Tool::Colour) => return end(),
                    Some(_) => {}
                    None => {
                        SetCapture(h);
                    }
                }
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                for r in CHOICE.with_borrow_mut(|c| c.as_mut().map(|c| c.go(point(l)))).into_iter().flatten() {
                    let _ = InvalidateRect(Some(h), Some(&r), false);
                }
                let _ = UpdateWindow(h);
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let taken = CHOICE.with_borrow_mut(|c| {
                    let c = c.as_mut()?;
                    c.from?;
                    c.go(point(l));
                    c.taken = c.part().filter(big_enough);
                    c.from = None;
                    c.taken
                });
                if taken.is_some() {
                    return end();
                }
                CHOICE.with_borrow_mut(|c| c.as_mut().map(|c| c.path.clear()));
                all_new();
                return LRESULT(0);
            }
            WM_RBUTTONUP | WM_CLOSE => return end(),
            WM_KEYDOWN if w.0 == VK_ESCAPE.0 as usize => return end(),
            WM_ACTIVATE => {
                let on = w.0 & 0xffff != WA_INACTIVE as usize;
                let left = CHOICE.with_borrow_mut(|c| c.as_mut().is_some_and(|c| std::mem::replace(&mut c.active, on) && !on));
                if left {
                    return end();
                }
            }
            WM_TIMER if w.0 == DUSK => {
                let shade = CHOICE.with_borrow_mut(|c| {
                    c.as_mut().map_or(255, |c| {
                        c.shade = c.shade.saturating_add(STEP);
                        c.shade
                    })
                });
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), shade, LWA_ALPHA);
                if shade == 255 {
                    let _ = KillTimer(Some(h), DUSK);
                }
                return LRESULT(0);
            }
            WM_TIMER => {
                // It may not have got the keyboard.
                if pressed(VK_ESCAPE) {
                    return end();
                }
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(h, m, w, l)
    }
}

/// Make everything outside of the drawn shape see-through.
fn trim(p: &mut Pixels, path: &[POINT], r: &RECT) -> Option<()> {
    let mut mask = Sheet::new(p.w as i32, p.h as i32)?;
    // Drawing leaves that byte alone, so only the colours tell.
    mask.pixels_mut().fill(0);
    unsafe {
        let _ = SetViewportOrgEx(mask.dc, -r.left, -r.top, None);
        let old = SelectObject(mask.dc, GetStockObject(WHITE_BRUSH));
        SetPolyFillMode(mask.dc, WINDING);
        let _ = Polygon(mask.dc, path);
        SelectObject(mask.dc, old);
        let _ = GdiFlush();
    }
    for (q, m) in p.bgra.as_chunks_mut::<4>().0.iter_mut().zip(mask.pixels().as_chunks::<4>().0) {
        if m[0] == 0 {
            *q = [0; 4];
        }
    }
    Some(())
}

/// The whole desktop as it is now, and the same in the dark.
fn freeze(x: i32, y: i32, w: i32, h: i32) -> Option<(Sheet, Sheet)> {
    unsafe {
        let (bright, mut dark) = (Sheet::new(w, h)?, Sheet::new(w, h)?);
        let screen = GetDC(None);
        let ok = BitBlt(bright.dc, 0, 0, w, h, Some(screen), x, y, SRCCOPY | CAPTUREBLT);
        ReleaseDC(None, screen);
        ok.ok()?;
        let _ = GdiFlush();
        for (to, from) in dark.pixels_mut().iter_mut().zip(bright.pixels().iter()) {
            *to = (*from as u16 * 9 / 16) as u8;
        }
        Some((bright, dark))
    }
}

/// Let the user choose a part of the screen, and copy it. Blocks until that is done, so call it on a thread of its own.
/// What was chosen is told as soon as it is known: a picture before it is on the clipboard.
pub fn take(chosen: Post<Taken>) -> bool {
    if BUSY.swap(true, SeqCst) {
        return false;
    }
    let done = unsafe { choose(chosen) }.unwrap_or(false);
    CHOICE.set(None);
    BUSY.store(false, SeqCst);
    done
}
unsafe fn choose(chosen: Post<Taken>) -> Option<bool> {
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let [x, y, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|m| GetSystemMetrics(m));
        let (bright, dark) = freeze(x, y, w, h)?;
        let here = |r: (i32, i32, i32, i32)| RECT { left: (r.0 - x).clamp(0, w), top: (r.1 - y).clamp(0, h), right: (r.2 - x).clamp(0, w), bottom: (r.3 - y).clamp(0, h) };
        let windows = crate::wins::seen().into_iter().map(here).filter(big_enough).collect();
        let screens: Vec<_> = crate::util::monitors().into_iter().map(|m: Monitor| (here((m.x, m.y, m.x + m.w, m.y + m.h)), m.scale)).collect();
        let at = crate::util::cursor();
        let to = (at.0 - x, at.1 - y);
        let screen = screens.iter().position(|s| inside(&s.0, to)).unwrap_or(0);
        CHOICE.set(Some(Choice { bright, dark, tool: Tool::Area, from: None, to, path: vec![], taken: None, windows, screens, screen, over: None, active: false, shade: 1 }));
        let hi = GetModuleHandleW(None).ok()?;
        let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_CROSS).ok()?, ..Default::default() };
        // The second time it is there already.
        RegisterClassW(&class);
        let win = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, CLASS, None, WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None).ok()?;
        let off = BOOL::from(true);
        let _ = DwmSetWindowAttribute(win, DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const _ as _, size_of::<BOOL>() as u32);
        // An earlier press does not count.
        pressed(VK_ESCAPE);
        let _ = SetLayeredWindowAttributes(win, COLORREF(0), 1, LWA_ALPHA);
        let _ = ShowWindow(win, SW_SHOW);
        let _ = UpdateWindow(win);
        SetTimer(Some(win), DUSK, 10, None);
        crate::util::foreground(win);
        SetTimer(Some(win), 1, 60, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let _ = KillTimer(Some(win), 1);
        // The big pictures go before anything else happens.
        let c = CHOICE.take()?;
        let shade = c.shade;
        let picture = c.taken.map(|r| {
            let mut p = cut(c.bright.pixels(), c.bright.w, &r);
            if c.tool == Tool::Shape {
                trim(&mut p, &c.path, &r);
            }
            (p, (r.left + x, r.top + y, r.right + x, r.bottom + y))
        });
        let tool = c.tool;
        drop(c);
        let words = picture.as_ref().filter(|_| tool == Tool::Words).map(|p| p.0.clone());
        let copied = picture.filter(|_| tool != Tool::Words).is_some_and(|(p, place)| {
            crate::keys::snipped();
            let k = (FINE as f32 / p.w.max(p.h) as f32).min(1.0);
            chosen(Taken::Picture(if k < 1.0 { p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32) } else { p.clone() }, place));
            // Only as a file does it keep what is see-through.
            let file = (tool == Tool::Shape).then(|| crate::image::png(&p).ok()).flatten();
            clipboard::write(id(win), &file.map_or(Clip::Image(p), Clip::Png))
        });
        // The last picture of the window stays with Windows, so it can fade without us.
        for a in (0..shade).rev().step_by(STEP as usize) {
            let _ = SetLayeredWindowAttributes(win, COLORREF(0), a, LWA_ALPHA);
            std::thread::sleep(Duration::from_millis(15));
        }
        let _ = ShowWindow(win, SW_HIDE);
        if copied {
            // Whoever wants to know where it comes from can still ask the window for a moment.
            std::thread::sleep(Duration::from_millis(400));
        }
        let mut done = copied;
        if tool == Tool::Colour {
            chosen(Taken::Colour);
        } else if let Some(p) = words {
            let text = crate::words::read(&p);
            done = text.as_ref().is_some_and(|t| clipboard::write(id(win), &Clip::Text(t.clone())));
            chosen(Taken::Words(text));
        }
        let _ = DestroyWindow(win);
        Some(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }
    #[test]
    fn a_choice_can_be_drawn_any_way() {
        for (a, b) in [((10, 20), (39, 59)), ((39, 59), (10, 20)), ((39, 20), (10, 59))] {
            assert_eq!(between(a, b, 100, 100), r(10, 20, 40, 60));
        }
        assert_eq!(between((-5, 50), (500, 500), 100, 100), r(0, 50, 100, 100), "never beyond the screens");
        assert!(big_enough(&between((0, 0), (3, 3), 9, 9)) && !big_enough(&between((0, 0), (90, 2), 99, 99)));
    }
    #[test]
    fn every_button_is_on_its_screen_and_can_be_hit() {
        for scale in [1.0, 1.5, 2.25] {
            let screen = r(1920, -200, 1920 + 1280, 520);
            let b = buttons(screen, scale);
            for (n, e) in b.each.iter().enumerate() {
                assert!(e.left > b.ground.left && e.right < b.ground.right && e.top > b.ground.top && e.bottom < b.ground.bottom);
                assert_eq!(b.at(((e.left + e.right) / 2, (e.top + e.bottom) / 2)), Some(n));
                assert!(n == 0 || b.each[n - 1].right <= e.left, "none lies on another");
                let (name, all) = (b.name(n), b.all());
                assert!(name.left >= all.left && name.right <= all.right && name.bottom <= all.bottom, "names are painted again too");
            }
            assert!(b.ground.left >= screen.left && b.ground.right <= screen.right && b.ground.top >= screen.top);
            assert!(b.lines.iter().all(|x| b.at((*x, b.each[0].top + 5)).is_none()));
        }
    }
    #[test]
    fn outside_of_a_drawn_shape_nothing_is_left() {
        let path = [(10, 10), (30, 10), (30, 30), (10, 30)].map(|(x, y)| POINT { x, y });
        let around = r(5, 5, 36, 36);
        let mut p = Pixels { w: 31, h: 31, bgra: vec![255; 31 * 31 * 4] };
        trim(&mut p, &path, &around).unwrap();
        let at = |x: usize, y: usize| p.bgra[(y * 31 + x) * 4 + 3];
        assert_eq!((at(15, 15), at(1, 1), at(29, 15), at(15, 29)), (255, 0, 0, 0));
        assert_eq!(bounds(&path, 100, 100), Some(r(10, 10, 31, 31)));
        assert_eq!(bounds(&[], 100, 100), None);
    }
    #[test]
    fn round_corners_are_soft() {
        let q = r(0, 0, 40, 20);
        assert_eq!((cover(&q, 10.0, 20, 10), cover(&q, 10.0, 0, 0), cover(&q, 10.0, 50, 10)), (1.0, 0.0, 0.0));
        assert!((0..20).any(|x| (0.1..0.9).contains(&cover(&q, 10.0, x, 1))));
    }
    #[test]
    fn exactly_the_chosen_pixels_are_cut_out() {
        // 5×4, each pixel knows its place.
        let all: Vec<u8> = (0..20u8).flat_map(|n| [n, 0, 0, 0]).collect();
        let p = cut(&all, 5, &r(1, 1, 4, 3));
        assert_eq!((p.w, p.h), (3, 2));
        assert_eq!(p.bgra.as_chunks::<4>().0.iter().map(|q| q[0]).collect::<Vec<_>>(), [6, 7, 8, 11, 12, 13]);
        assert!(p.bgra.as_chunks::<4>().0.iter().all(|q| q[3] == 255), "nothing is see-through");
    }
}
