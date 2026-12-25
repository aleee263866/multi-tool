//! Riproduce un pezzo di video o audio con il lettore già incluso in Windows.
//!
//! Il lettore carica decine di MB di decodificatori che poi Windows non restituisce più. Per questo gira in
//! una copia usa e getta del programma: quando la riproduzione finisce sparisce, e con lei tutto il suo peso.
use crate::job::{wake, MAIN};
use crate::win::wide;
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use windows::core::{implement, w, Interface, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const ARG: &str = "--riproduci";
/// wparam 1 = il file non si può riprodurre
pub const WM_PLAY_END: u32 = WM_APP + 5;
/// lparam = a che punto siamo, in millesimi
pub const WM_PLAY_AT: u32 = WM_APP + 6;

thread_local! {
    static NOW: RefCell<Option<Child>> = const { RefCell::new(None) };
    static AT: Cell<Option<f64>> = const { Cell::new(None) };
}

pub fn on() -> bool { NOW.with(|n| n.borrow().is_some()) }
/// A che punto del file siamo, in secondi.
pub fn at() -> Option<f64> { AT.with(|a| a.get()) }
pub fn moved(ms: isize) { if on() { AT.with(|a| a.set(Some(ms as f64 / 1000.0))); } }

pub fn stop() {
    AT.with(|a| a.set(None));
    if let Some(mut c) = NOW.with(|n| n.borrow_mut().take()) {
        let _ = c.kill();
        let _ = c.wait();
        wake(false, crate::pages::CUT);
    }
}

/// `at`: dove far vedere il video, in pixel della finestra. Vuoto per i soli audio.
pub fn start(file: &Path, from: f64, to: f64, at: Option<RECT>) -> bool {
    stop();
    let r = at.unwrap_or_default();
    let Ok(exe) = std::env::current_exe() else { return false };
    let c = Command::new(exe).arg(ARG).arg(MAIN.load(Relaxed).to_string()).args([r.left, r.top, r.right - r.left, r.bottom - r.top].map(|v| v.to_string())).args([from, to].map(|v| v.to_string())).arg(file).spawn();
    let Ok(c) = c else { return false };
    NOW.with(|n| *n.borrow_mut() = Some(c));
    true
}

// ---------- La copia usa e getta ----------

thread_local! { static PLAYER: RefCell<Option<IMFPMediaPlayer>> = const { RefCell::new(None) }; }
static HOME: AtomicIsize = AtomicIsize::new(0);
fn tell(m: u32, a: usize, b: isize) { unsafe { let _ = PostMessageW(Some(HWND(HOME.load(Relaxed) as *mut _)), m, WPARAM(a), LPARAM(b)); } }

#[implement(IMFPMediaPlayerCallback)]
struct Events;

impl IMFPMediaPlayerCallback_Impl for Events_Impl {
    fn OnMediaPlayerEvent(&self, e: *const MFP_EVENT_HEADER) {
        let Some(e) = (unsafe { e.as_ref() }) else { return };
        let bad = e.hrEvent.is_err() || e.eEventType == MFP_EVENT_TYPE_ERROR;
        if !bad && e.eEventType == MFP_EVENT_TYPE_MEDIAITEM_SET {
            if let Some(p) = e.pMediaPlayer.as_ref() { unsafe { let _ = p.Play(); } }
        } else if bad || e.eEventType == MFP_EVENT_TYPE_PLAYBACK_ENDED { tell(WM_PLAY_END, bad as usize, 0); }
    }
}

type Create = unsafe extern "system" fn(PCWSTR, windows::core::BOOL, i32, *mut std::ffi::c_void, HWND, *mut *mut std::ffi::c_void) -> HRESULT;

/// Parte al posto del programma quando il primo argomento è `ARG`.
pub fn serve() {
    let a: Vec<_> = std::env::args_os().skip(2).collect();
    let n = |i: usize| a.get(i).and_then(|v| v.to_str()).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let Some(file) = a.get(7) else { return };
    let home = a[0].to_str().and_then(|v| v.parse::<isize>().ok()).unwrap_or(0);
    HOME.store(home, Relaxed);
    let main = HWND(home as *mut _);
    unsafe {
        if !IsWindow(Some(main)).as_bool() { return; }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(player) = open(main, Path::new(file), [1, 2, 3, 4].map(|i| n(i) as i32), n(5), n(6)) else { return tell(WM_PLAY_END, 1, 0) };
        SetTimer(None, 0, 40, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == WM_TIMER && m.hwnd.is_invalid() {
                // Se il programma si chiude, si chiude anche questo
                if !IsWindow(Some(main)).as_bool() { break; }
                // Il numero sta dopo gli 8 byte del tipo
                if let Some(t) = player.GetPosition(&GUID::zeroed()).ok().map(|v| *(&v as *const PROPVARIANT as *const i64).add(1)) { tell(WM_PLAY_AT, 0, (t / 10_000) as isize); }
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let _ = player.Shutdown();
    }
}

/// Il riquadro del video. Non disegna mai uno sfondo suo: finché il lettore non ha un'immagine, e mentre si
/// chiude, sotto resta il fotogramma fermo. (Un controllo STATIC qui si colorava di bianco.)
unsafe extern "system" fn screen(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(h, &mut ps);
            let _ = EndPaint(h, &ps);
            // Copiato fuori: il lettore può mandare altri messaggi mentre ridisegna
            if let Some(p) = PLAYER.with(|p| p.borrow().clone()) { let _ = p.UpdateVideo(); }
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

unsafe fn open(main: HWND, file: &Path, [x, y, wi, he]: [i32; 4], from: f64, to: f64) -> windows::core::Result<IMFPMediaPlayer> {
    // Caricato a mano: alcune edizioni di Windows non ce l'hanno e il resto deve funzionare lo stesso
    let lib = LoadLibraryExW(w!("mfplay.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
    let f = GetProcAddress(lib, windows::core::s!("MFPCreateMediaPlayer")).ok_or(E_NOTIMPL)?;
    let create: Create = std::mem::transmute(f);
    let wc = WNDCLASSW { lpfnWndProc: Some(screen), lpszClassName: w!("MultiToolVideo"), ..Default::default() };
    RegisterClassW(&wc);
    let view = CreateWindowExW(WS_EX_NOPARENTNOTIFY, w!("MultiToolVideo"), None, WS_CHILD | WS_DISABLED | if wi > 0 { WS_VISIBLE } else { WINDOW_STYLE(0) }, x, y, wi, he, Some(main), None, None, None)?;
    let cb: IMFPMediaPlayerCallback = Events.into();
    let mut raw = std::ptr::null_mut();
    create(PCWSTR::null(), false.into(), 0, cb.as_raw(), view, &mut raw).ok()?;
    let player = IMFPMediaPlayer::from_raw(raw);
    let w = wide(file);
    let mut item = None;
    player.CreateMediaItemFromURL(PCWSTR(w.as_ptr()), true, 0, Some(&mut item))?;
    let item = item.ok_or(E_FAIL)?;
    // Oltre la durata esatta il lettore rifiuta: in quel caso si va fino in fondo
    let units = GUID::zeroed();
    let (a, b) = (PROPVARIANT::from((from * 1e7) as i64), PROPVARIANT::from((to * 1e7) as i64));
    let (u, pa) = if from > 0.0 { (Some(&units as *const GUID), Some(&a as *const PROPVARIANT)) } else { (None, None) };
    if item.SetStartStopPosition(u, pa, Some(&units), Some(&b)).is_err() { item.SetStartStopPosition(u, pa, None, None)?; }
    PLAYER.with(|p| *p.borrow_mut() = Some(player.clone()));
    player.SetMediaItem(&item)?;
    Ok(player)
}
