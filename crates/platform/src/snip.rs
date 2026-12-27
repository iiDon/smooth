//! Taking a picture of a part of the screen: everything stands still, a rectangle is drawn, and what is in it is on the
//! clipboard. All of it is plain GDI in a window that lives for as long as the choosing takes, so nothing stays behind.
use crate::clipboard::{self, Clip};
use crate::image::Pixels;
use crate::util::{id, pressed};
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
    from: Option<(i32, i32)>,
    to: (i32, i32),
    taken: Option<RECT>,
    /// It has had the keyboard, so losing it means that somebody went elsewhere.
    active: bool,
    /// How dark it is by now.
    shade: u8,
}
thread_local!(static CHOICE: RefCell<Option<Choice>> = const { RefCell::new(None) });

/// The rectangle between two points, whichever way it was drawn, both of them inside.
fn between(a: (i32, i32), b: (i32, i32), w: i32, h: i32) -> RECT {
    RECT { left: a.0.min(b.0).clamp(0, w), top: a.1.min(b.1).clamp(0, h), right: (a.0.max(b.0) + 1).clamp(0, w), bottom: (a.1.max(b.1) + 1).clamp(0, h) }
}
fn big_enough(r: &RECT) -> bool {
    r.right - r.left >= LEAST && r.bottom - r.top >= LEAST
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

unsafe fn paint(h: HWND, c: &Choice) {
    unsafe {
        let mut p = PAINTSTRUCT::default();
        let screen = BeginPaint(h, &mut p);
        let r = p.rcPaint;
        let (w, t) = (r.right - r.left, r.bottom - r.top);
        if w > 0 && t > 0 {
            // Put together out of sight, so that nothing flickers.
            let dc = CreateCompatibleDC(Some(screen));
            let map = CreateCompatibleBitmap(screen, w, t);
            let was = SelectObject(dc, map.into());
            let _ = SetViewportOrgEx(dc, -r.left, -r.top, None);
            let _ = BitBlt(dc, r.left, r.top, w, t, Some(c.dark.dc), r.left, r.top, SRCCOPY);
            if let Some(from) = c.from {
                let s = between(from, c.to, c.bright.w, c.bright.h);
                let white = CreateSolidBrush(COLORREF(0x00ff_ffff));
                let line = RECT { left: s.left - LINE, top: s.top - LINE, right: s.right + LINE, bottom: s.bottom + LINE };
                FillRect(dc, &line, white);
                let _ = DeleteObject(white.into());
                let _ = BitBlt(dc, s.left, s.top, s.right - s.left, s.bottom - s.top, Some(c.bright.dc), s.left, s.top, SRCCOPY);
                // Its size, above it or, at the top of the screen, below.
                let y = if s.top - LABEL.1 - 6 >= 0 { s.top - LABEL.1 - 6 } else { s.bottom + 6 };
                let mut label = RECT { left: s.left, top: y, right: s.left + LABEL.0, bottom: y + LABEL.1 };
                let back = CreateSolidBrush(COLORREF(0x0020_1c1a));
                FillRect(dc, &label, back);
                let _ = DeleteObject(back.into());
                let font = CreateFontW(-15, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
                let old = SelectObject(dc, font.into());
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, COLORREF(0x00ff_ffff));
                let mut text: Vec<u16> = format!("{} × {}", s.right - s.left, s.bottom - s.top).encode_utf16().collect();
                DrawTextW(dc, &mut text, &mut label, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                SelectObject(dc, old);
                let _ = DeleteObject(font.into());
            }
            let _ = BitBlt(screen, r.left, r.top, w, t, Some(dc), r.left, r.top, SRCCOPY);
            SelectObject(dc, was);
            let _ = DeleteObject(map.into());
            let _ = DeleteDC(dc);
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
        match m {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let done = CHOICE.with_borrow(|c| c.as_ref().map(|c| paint(h, c)).is_some());
                if done {
                    return LRESULT(0);
                }
            }
            WM_LBUTTONDOWN => {
                SetCapture(h);
                CHOICE.with_borrow_mut(|c| {
                    if let Some(c) = c {
                        (c.from, c.to) = (Some(point(l)), point(l));
                    }
                });
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                let changed = CHOICE.with_borrow_mut(|c| {
                    let c = c.as_mut()?;
                    let from = c.from?;
                    let was = std::mem::replace(&mut c.to, point(l));
                    (was != c.to).then(|| [was, c.to].map(|p| around(between(from, p, c.bright.w, c.bright.h))))
                });
                for r in changed.into_iter().flatten() {
                    let _ = InvalidateRect(Some(h), Some(&r), false);
                }
                let _ = UpdateWindow(h);
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let taken = CHOICE.with_borrow_mut(|c| {
                    let c = c.as_mut()?;
                    let r = between(c.from.take()?, point(l), c.bright.w, c.bright.h);
                    c.taken = Some(r).filter(big_enough);
                    c.taken
                });
                if taken.is_some() {
                    return end();
                }
                let _ = InvalidateRect(Some(h), None, false);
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
/// What was chosen, and where on the desktop, is told as soon as it is known: before it is on the clipboard.
pub fn take(chosen: Post<(Pixels, (i32, i32, i32, i32))>) -> bool {
    if BUSY.swap(true, SeqCst) {
        return false;
    }
    let done = unsafe { choose(chosen) }.unwrap_or(false);
    CHOICE.set(None);
    BUSY.store(false, SeqCst);
    done
}
unsafe fn choose(chosen: Post<(Pixels, (i32, i32, i32, i32))>) -> Option<bool> {
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let [x, y, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|m| GetSystemMetrics(m));
        let (bright, dark) = freeze(x, y, w, h)?;
        CHOICE.set(Some(Choice { bright, dark, from: None, to: (0, 0), taken: None, active: false, shade: 1 }));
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
        let picture = CHOICE.with_borrow(|c| {
            let c = c.as_ref()?;
            let r = c.taken?;
            Some((cut(c.bright.pixels(), c.bright.w, &r), (r.left + x, r.top + y, r.right + x, r.bottom + y)))
        });
        let shade = CHOICE.with_borrow(|c| c.as_ref().map_or(255, |c| c.shade));
        // The big pictures go before anything else happens.
        CHOICE.set(None);
        let copied = picture.is_some_and(|(p, place)| {
            crate::keys::snipped();
            let k = (FINE as f32 / p.w.max(p.h) as f32).min(1.0);
            chosen((if k < 1.0 { p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32) } else { p.clone() }, place));
            clipboard::write(id(win), &Clip::Image(p))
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
        let _ = DestroyWindow(win);
        Some(copied)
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
    fn exactly_the_chosen_pixels_are_cut_out() {
        // 5×4, each pixel knows its place.
        let all: Vec<u8> = (0..20u8).flat_map(|n| [n, 0, 0, 0]).collect();
        let p = cut(&all, 5, &r(1, 1, 4, 3));
        assert_eq!((p.w, p.h), (3, 2));
        assert_eq!(p.bgra.as_chunks::<4>().0.iter().map(|q| q[0]).collect::<Vec<_>>(), [6, 7, 8, 11, 12, 13]);
        assert!(p.bgra.as_chunks::<4>().0.iter().all(|q| q[3] == 255), "nothing is see-through");
    }
}
