//! Schermata "congelata" per scegliere un colore o un'area, e avviso a comparsa.
use crate::ui::{colorref, ease, fade_away, lay, make_font, motion, r, theme, Align, Color, Ui};
use std::cell::RefCell;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode { Color, Area }
pub enum Picked { Color(Color), Area(Vec<u8>, usize, usize), Nothing }

struct Shot {
    mode: Mode,
    hwnd: HWND,
    shot: HDC,
    dim: HDC,
    buf: HDC,
    bits: *const u8,
    w: i32,
    h: i32,
    s: f32,
    at: POINT,
    from: Option<POINT>,
    done: fn(Picked),
    /// Da quando si vede, finché non è tutta scura
    born: Option<std::time::Instant>,
}

thread_local! {
    static SHOT: RefCell<Option<Shot>> = const { RefCell::new(None) };
    /// L'ultima chiusa, che forse sta ancora svanendo
    static GONE: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

pub fn register() {
    unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default().into();
        for (n, p, c) in [(w!("MultiToolOverlay"), overlay_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT, true), (w!("MultiToolToast"), toast_proc, false)] {
            let wc = WNDCLASSW { lpfnWndProc: Some(p), hInstance: inst, lpszClassName: n, hCursor: LoadCursorW(None, if c { IDC_CROSS } else { IDC_ARROW }).unwrap_or_default(), ..Default::default() };
            RegisterClassW(&wc);
        }
    }
}

unsafe fn canvas(screen: HDC, w: i32, h: i32) -> (HDC, *mut u8) {
    let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let dc = CreateCompatibleDC(Some(screen));
    let mut bits = std::ptr::null_mut();
    let bmp = CreateDIBSection(Some(screen), &bi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();
    SelectObject(dc, bmp.into());
    SetBkMode(dc, TRANSPARENT);
    (dc, bits as *mut u8)
}

unsafe fn drop_canvas(dc: HDC) {
    if dc.is_invalid() { return; }
    let b = GetCurrentObject(dc, OBJ_BITMAP);
    let _ = DeleteDC(dc);
    let _ = DeleteObject(b);
}

pub fn open(mode: Mode, done: fn(Picked)) {
    if SHOT.with(|s| s.borrow().is_some()) { return; }
    unsafe {
        // Una scelta appena finita non deve entrare nella foto di quella nuova
        let gone = HWND(GONE.with(|g| g.replace(0)) as *mut _);
        if !gone.is_invalid() && IsWindow(Some(gone)).as_bool() { let _ = DestroyWindow(gone); let _ = windows::Win32::Graphics::Dwm::DwmFlush(); }
        let m = |i| GetSystemMetrics(i);
        let (x, y, w, h) = (m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN), m(SM_CYVIRTUALSCREEN));
        let screen = GetDC(None);
        let (shot, bits) = canvas(screen, w, h);
        let (buf, bb) = canvas(screen, w, h);
        if bits.is_null() || bb.is_null() {
            drop_canvas(shot);
            drop_canvas(buf);
            ReleaseDC(None, screen);
            return done(Picked::Nothing);
        }
        let _ = BitBlt(shot, 0, 0, w, h, Some(screen), x, y, SRCCOPY);
        let _ = GdiFlush();
        let dim = if mode == Mode::Area {
            let (d, db) = canvas(screen, w, h);
            if !db.is_null() {
                let n = (w * h * 4) as usize;
                let (a, b) = (std::slice::from_raw_parts(bits, n), std::slice::from_raw_parts_mut(db, n));
                for (o, i) in b.iter_mut().zip(a) { *o = (*i as u16 * 115 >> 8) as u8; }
            }
            d
        } else { HDC::default() };
        ReleaseDC(None, screen);
        let mut c = POINT::default();
        let _ = GetCursorPos(&mut c);
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, w!("MultiToolOverlay"), w!("Multi-Tool: scegli"), WS_POPUP, x, y, w, h, None, None, None, None).unwrap_or_default();
        if hwnd.is_invalid() {
            for d in [shot, buf, dim] { drop_canvas(d); }
            return done(Picked::Nothing);
        }
        let s = crate::ui::scale_of(hwnd);
        SHOT.with(|o| *o.borrow_mut() = Some(Shot { mode, hwnd, shot, dim, buf, bits, w, h, s, at: POINT { x: c.x - x, y: c.y - y }, from: None, done, born: motion().then(std::time::Instant::now) }));
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), if motion() { 0 } else { 255 }, LWA_ALPHA);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        SetTimer(Some(hwnd), 1, if motion() { 15 } else { 40 }, None);
    }
}

fn finish(p: Picked) {
    let Some(s) = SHOT.with(|s| s.borrow_mut().take()) else { return };
    unsafe {
        let _ = ReleaseCapture();
        GONE.with(|g| g.set(s.hwnd.0 as isize));
        fade_away(s.hwnd, true);
        for d in [s.shot, s.dim, s.buf] { drop_canvas(d); }
    }
    (s.done)(p);
}

impl Shot {
    fn pixel(&self, x: i32, y: i32) -> Color {
        if x < 0 || y < 0 || x >= self.w || y >= self.h { return 0; }
        unsafe {
            let p = self.bits.add(((y * self.w + x) * 4) as usize);
            (*p.add(2) as u32) << 16 | (*p.add(1) as u32) << 8 | *p as u32
        }
    }

    fn sel(&self) -> RECT {
        let f = self.from.unwrap_or(self.at);
        RECT { left: f.x.min(self.at.x), top: f.y.min(self.at.y), right: f.x.max(self.at.x), bottom: f.y.max(self.at.y) }
    }

    /// Lente: 15x15 pixel ingranditi e sotto il codice del colore.
    fn lens(&self) -> RECT {
        let cell = (9.0 * self.s) as i32;
        let (w, h) = (cell * 15 + 4, cell * 15 + 4 + (34.0 * self.s) as i32);
        let gap = (22.0 * self.s) as i32;
        let x = if self.at.x + gap + w > self.w { self.at.x - gap - w } else { self.at.x + gap };
        let y = if self.at.y + gap + h > self.h { self.at.y - gap - h } else { self.at.y + gap };
        RECT { left: x, top: y, right: x + w, bottom: y + h }
    }

    fn area(&self) -> RECT { if self.mode == Mode::Color { self.lens() } else { let r = self.sel(); RECT { left: r.left - 3, top: r.top - 3, right: r.right + 3, bottom: r.bottom + 3 } } }

    unsafe fn paint(&self, r: &RECT) {
        let base = if self.mode == Mode::Color { self.shot } else { self.dim };
        let _ = BitBlt(self.buf, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(base), r.left, r.top, SRCCOPY);
        let solid = |r: RECT, c: Color| { let b = CreateSolidBrush(colorref(c)); FillRect(self.buf, &r, b); let _ = DeleteObject(b.into()); };
        let frame = |r: RECT, t: i32, c: Color| {
            solid(RECT { bottom: r.top + t, ..r }, c);
            solid(RECT { top: r.bottom - t, ..r }, c);
            solid(RECT { right: r.left + t, ..r }, c);
            solid(RECT { left: r.right - t, ..r }, c);
        };
        if self.mode == Mode::Area {
            if self.from.is_some() {
                let q = self.sel();
                let _ = BitBlt(self.buf, q.left, q.top, q.right - q.left, q.bottom - q.top, Some(self.shot), q.left, q.top, SRCCOPY);
                frame(RECT { left: q.left - 2, top: q.top - 2, right: q.right + 2, bottom: q.bottom + 2 }, 2, 0xFF5A5F);
            }
            return;
        }
        let l = self.lens();
        let cell = (9.0 * self.s) as i32;
        solid(l, 0x1C1B1E);
        for j in 0..15 {
            for i in 0..15 {
                let (x, y) = (l.left + 2 + i * cell, l.top + 2 + j * cell);
                solid(RECT { left: x, top: y, right: x + cell, bottom: y + cell }, self.pixel(self.at.x + i - 7, self.at.y + j - 7));
            }
        }
        let (x, y) = (l.left + 2 + 7 * cell, l.top + 2 + 7 * cell);
        frame(RECT { left: x - 2, top: y - 2, right: x + cell + 2, bottom: y + cell + 2 }, 1, 0x000000);
        frame(RECT { left: x - 1, top: y - 1, right: x + cell + 1, bottom: y + cell + 1 }, 1, 0xFFFFFF);
        let c = self.pixel(self.at.x, self.at.y);
        let f = make_font((15.0 * self.s) as i32, 400, true);
        let old = SelectObject(self.buf, f.into());
        SetTextColor(self.buf, COLORREF(0xFFFFFF));
        let mut t: Vec<u16> = format!("#{c:06X}").encode_utf16().collect();
        let mut q = RECT { top: l.top + 4 + 15 * cell, ..l };
        DrawTextW(self.buf, &mut t, &mut q, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        SelectObject(self.buf, old);
        let _ = DeleteObject(f.into());
    }

    fn crop(&self) -> Picked {
        let r = self.sel();
        let (l, t, rt, b) = (r.left.max(0), r.top.max(0), r.right.min(self.w), r.bottom.min(self.h));
        let (w, h) = (rt - l, b - t);
        if w < 6 || h < 6 { return Picked::Nothing; }
        let mut v = Vec::with_capacity((w * h * 4) as usize);
        for y in t..b {
            v.extend_from_slice(unsafe { std::slice::from_raw_parts(self.bits.add(((y * self.w + l) * 4) as usize), (w * 4) as usize) });
        }
        for p in v.chunks_exact_mut(4) { p[3] = 255; }
        Picked::Area(v, w as usize, h as usize)
    }
}

fn union(a: RECT, b: RECT) -> RECT { RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) } }

unsafe extern "system" fn overlay_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let xy = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
    let moved = |p: POINT| SHOT.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            if let Some(s) = s.as_mut() {
                let a = s.area();
                s.at = p;
                let u = union(a, s.area());
                let _ = InvalidateRect(Some(h), Some(&u), false);
            }
        }
    });
    let act = |f: &mut dyn FnMut(&mut Shot) -> Option<Picked>| {
        let r = SHOT.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().and_then(|s| f(s))));
        if let Some(p) = r { finish(p); }
    };
    match m {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            SHOT.with(|s| if let Ok(s) = s.try_borrow() { if let Some(s) = s.as_ref() {
                let r = ps.rcPaint;
                s.paint(&r);
                let _ = BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(s.buf), r.left, r.top, SRCCOPY);
            }});
            let _ = EndPaint(h, &ps);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEMOVE => moved(xy),
        WM_LBUTTONDOWN => {
            moved(xy);
            act(&mut |s| {
                if s.mode == Mode::Area { s.from = Some(s.at); SetCapture(h); }
                None
            });
        }
        WM_LBUTTONUP => {
            moved(xy);
            let _ = ReleaseCapture();
            act(&mut |s| match s.mode {
                Mode::Color => Some(Picked::Color(s.pixel(s.at.x, s.at.y))),
                Mode::Area if s.from.is_some() => {
                    let c = s.crop();
                    // Un clic senza trascinare non conta: si può riprovare
                    if matches!(c, Picked::Nothing) { s.from = None; None } else { Some(c) }
                }
                _ => None,
            });
        }
        WM_RBUTTONUP => finish(Picked::Nothing),
        // Esc deve funzionare sempre, anche se la tastiera è rimasta a un altro programma
        WM_TIMER if GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0 => finish(Picked::Nothing),
        WM_TIMER => {
            // Lo schermo si scurisce in un attimo, poi il timer guarda solo Esc
            let v = SHOT.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().and_then(|s| {
                let v = (s.born?.elapsed().as_secs_f32() / 0.13).min(1.0);
                if v >= 1.0 { s.born = None; }
                Some(v)
            })));
            if let Some(v) = v {
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), (255.0 * ease(v)) as u8, LWA_ALPHA);
                if v >= 1.0 { SetTimer(Some(h), 1, 40, None); }
            }
        }
        WM_KEYDOWN => {
            let k = VIRTUAL_KEY(wp.0 as u16);
            let (dx, dy) = match k { VK_LEFT => (-1, 0), VK_RIGHT => (1, 0), VK_UP => (0, -1), VK_DOWN => (0, 1), _ => (0, 0) };
            if k == VK_ESCAPE { finish(Picked::Nothing); }
            else if k == VK_RETURN { act(&mut |s| (s.mode == Mode::Color).then(|| Picked::Color(s.pixel(s.at.x, s.at.y)))); }
            else if (dx, dy) != (0, 0) {
                // Le frecce spostano di un pixel esatto
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let _ = SetCursorPos(p.x + dx, p.y + dy);
            }
        }
        // Se si passa a un'altra finestra la scelta si annulla
        WM_ACTIVATE if wp.0 & 0xFFFF == 0 && SHOT.with(|s| s.try_borrow().is_ok_and(|s| s.as_ref().is_some_and(|s| s.hwnd == h))) => { let _ = PostMessageW(Some(h), WM_APP, WPARAM(0), LPARAM(0)); }
        WM_APP => finish(Picked::Nothing),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

// ---------- Avviso ----------

/// Spazio intorno per l'ombra
const M: f32 = 18.0;
const IN: f32 = 200.0;
const OUT: f32 = 200.0;

/// Si disegna una volta sola: poi cambiano solo opacità e posto.
struct Toast { hwnd: HWND, ui: Ui, s: f32, born: std::time::Instant, stay: f32, x: i32, y: i32, moving: bool }
thread_local!(static TOAST: RefCell<Option<Toast>> = const { RefCell::new(None) });

impl Toast {
    /// Quanto si vede: entra, resta, esce.
    fn seen(&self) -> f32 {
        let ms = self.born.elapsed().as_secs_f32() * 1000.0;
        if self.moving { ease((ms / IN).min((self.stay + OUT - ms) / OUT)) } else { 1.0 }
    }
}

pub fn toast(text: &str, swatch: Option<Color>) {
    let old = TOAST.with(|t| t.borrow_mut().take());
    unsafe {
        // Uno nuovo prende il posto di quello che c'è già senza rientrare da capo
        let was = old.as_ref().map_or(0.0, |o| o.seen());
        if let Some(o) = old { let _ = DestroyWindow(o.hwnd); }
        let mut c = POINT::default();
        let _ = GetCursorPos(&mut c);
        let mon = MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let s = dx as f32 / 96.0;
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED, w!("MultiToolToast"), None, WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap_or_default();
        if hwnd.is_invalid() { return; }
        // Scuro anche col tema chiaro: sta sopra a qualsiasi cosa
        let th = theme(true, 0, false);
        let mut ui = Ui::bare(hwnd, s, th);
        let q = mi.rcWork;
        ui.begin(8, 8, Default::default());
        let left = if swatch.is_some() { 46.0 } else { 18.0 };
        let w = (ui.width(text, 14.0, 600).ceil() + left + 18.0).min((q.right - q.left) as f32 / s - 40.0);
        const H: f32 = 44.0;
        let px = |v: f32| (v * s).round() as i32;
        let (pw, ph) = (px(w + 2.0 * M), px(H + 2.0 * M));
        ui.begin(pw, ph, Default::default());
        let a = r(M, M, w, H);
        ui.fill(r(0.0, 0.0, w + 2.0 * M, H + 2.0 * M), th.line);
        ui.round(a, 12.0, Some(0x2B292E), Some((th.line, 1.0)));
        if let Some(c) = swatch { ui.round(r(a.x + 13.0, a.y + 11.0, 22.0, 22.0), 6.0, Some(c), Some((0xFFFFFF, 1.0))); }
        ui.text(r(a.x + left, a.y, w - left - 10.0, H), text, 14.0, 600, th.text, Align::Left);
        ui.end();
        ui.cut_out(a, 12.0, M);
        let (x, y) = ((q.left + q.right - pw) / 2, q.bottom - ph - px(44.0 - M));
        let moving = motion();
        let from = std::time::Duration::from_secs_f32(IN / 1000.0 * (1.0 - (1.0 - was).cbrt()).clamp(0.0, 1.0));
        let mut t = Toast { hwnd, ui, s, born: std::time::Instant::now().checked_sub(from).unwrap_or_else(std::time::Instant::now), stay: 1900.0 + text.len() as f32 * 25.0, x, y, moving };
        t.lay();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(Some(hwnd), 1, if moving { 15 } else { t.stay as u32 }, None);
        TOAST.with(|x| *x.borrow_mut() = Some(t));
    }
}

impl Toast {
    /// Il disegno resta quello: cambiano solo opacità e posto.
    fn lay(&mut self) {
        let k = self.seen();
        let at = POINT { x: self.x, y: self.y + ((1.0 - k) * 14.0 * self.s) as i32 };
        lay(self.hwnd, &mut self.ui, Some(at), k * 0.97);
    }
}

unsafe extern "system" fn toast_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m != WM_TIMER { return DefWindowProcW(h, m, wp, lp); }
    // Mentre è fermo il timer dorme
    let end = TOAST.with(|t| {
        let mut t = t.borrow_mut();
        let Some(t) = t.as_mut().filter(|t| t.hwnd == h) else { return true };
        let ms = t.born.elapsed().as_secs_f32() * 1000.0;
        if !t.moving || ms >= t.stay + OUT { return true; }
        t.lay();
        SetTimer(Some(h), 1, if ms > IN && ms < t.stay { (t.stay - ms) as u32 + 1 } else { 15 }, None);
        false
    });
    if end {
        TOAST.with(|t| { let mut t = t.borrow_mut(); if t.as_ref().is_some_and(|t| t.hwnd == h) { *t = None; } });
        let _ = DestroyWindow(h);
    }
    LRESULT(0)
}
