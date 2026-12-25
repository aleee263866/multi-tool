//! Finestre sempre in primo piano.
use crate::win::from_wide;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone)]
pub struct Win { pub hwnd: isize, pub title: String, pub top: bool, pub icon: isize }

unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
    let v = &mut *(l.0 as *mut Vec<Win>);
    if normal(h) { v.push(Win { hwnd: h.0 as isize, title: title(h), top: is_top(h), icon: icon(h) }); }
    true.into()
}

unsafe fn icon(h: HWND) -> isize {
    // Un programma bloccato non deve bloccare noi: risposta entro 60 ms o niente icona
    for k in [2usize, 1, 0] {
        let mut r = 0usize;
        SendMessageTimeoutW(h, WM_GETICON, WPARAM(k), LPARAM(0), SMTO_ABORTIFHUNG, 60, Some(&mut r));
        if r != 0 { return r as isize; }
    }
    let i = GetClassLongPtrW(h, GCLP_HICONSM);
    if i != 0 { i as isize } else { GetClassLongPtrW(h, GCLP_HICON) as isize }
}

/// Le finestre che si vedono anche con Alt+Tab.
unsafe fn normal(h: HWND) -> bool {
    if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 { return false; }
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TOOLWINDOW.0 != 0 { return false; }
    if GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) && ex & WS_EX_APPWINDOW.0 == 0 { return false; }
    let mut cloaked = 0u32;
    let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4);
    let mut c = [0u16; 32];
    let n = GetClassNameW(h, &mut c) as usize;
    cloaked == 0 && !["Progman", "WorkerW", "Shell_TrayWnd"].contains(&String::from_utf16_lossy(&c[..n]).as_str())
}

pub fn title(h: HWND) -> String {
    let mut b = [0u16; 256];
    unsafe { GetWindowTextW(h, &mut b) };
    from_wide(&b)
}

pub fn is_top(h: HWND) -> bool { unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 } }

pub fn list(me: HWND) -> Vec<Win> {
    let mut v: Vec<Win> = vec![];
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)); }
    v.retain(|w| w.hwnd != me.0 as isize);
    v
}

pub fn set(h: HWND, top: bool) -> bool {
    let z = if top { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe { SetWindowPos(h, Some(z), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).is_ok() && is_top(h) == top }
}

/// Dalla scorciatoia: ritorna (titolo, ora in primo piano) oppure None se non si può.
pub fn toggle_front() -> Option<(String, bool)> {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() || !normal(h) { return None; }
        let want = !is_top(h);
        set(h, want).then(|| (title(h), want))
    }
}
