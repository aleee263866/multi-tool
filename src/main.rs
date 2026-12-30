//! Multi-Tool: dieci strumenti in un programma leggero che vive vicino all'orologio.
#![windows_subsystem = "windows"]

mod cut;
mod disk;
mod drag;
mod float;
mod icons;
mod job;
mod ident;
mod keys;
mod lock;
mod media;
mod ocr;
mod overlay;
mod pages;
mod paint;
mod pdf;
mod photo;
mod peek;
mod phone;
mod pin;
mod places;
mod play;
mod qr;
mod recent;
mod reader;
mod script;
mod setup;
mod simba;
mod startup;
mod system;
mod ui;
mod update;
mod win;
mod winget;
mod ytview;

use drag::Load;
use pages::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use ui::{Input, Key, Theme, Ui};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY: u32 = WM_APP + 2;
const WM_SHOW_ME: u32 = WM_APP + 3;
const WM_PICK: u32 = WM_APP + 4;
const WM_SWEPT: u32 = WM_APP + 8;
/// La foto da copiare è pronta per gli appunti
const WM_PHOTO: u32 = WM_APP + 9;
const T_ANIM: usize = 1;
const T_BORN: usize = 9;
const T_PICK: usize = 2;
const T_TRIM: usize = 3;
const T_SWEEP: usize = 4;
const T_WATCH: usize = 5;
const T_FORGET: usize = 6;

/// Quanto resta tutto com'era dopo che la finestra è stata chiusa: chi la riapre prima ha solo sbagliato clic.
fn patience() -> std::time::Duration {
    #[cfg(feature = "controllo")]
    if let Some(s) = std::env::var("MT_PAZIENZA").ok().and_then(|s| s.parse().ok()) { return std::time::Duration::from_secs(s); }
    std::time::Duration::from_secs(5 * 60)
}

/// Cosa fare dell'area scelta sullo schermo.
#[derive(Clone, Copy, PartialEq)]
enum Want { Color, Text, Qr }

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// Scelta dallo schermo in corso: (cosa, la finestra era visibile)
    static PICKING: Cell<Option<(Want, bool)>> = const { Cell::new(None) };
    /// Icone della finestra e il colore che hanno: quelle date a Windows vanno liberate da noi
    static DRESS: Cell<(ui::Color, [HICON; 2])> = const { Cell::new((ui::ACCENTS[0].1, [HICON(std::ptr::null_mut()); 2])) };
    /// Da ingrandire alla prima apertura
    static BIG: Cell<bool> = const { Cell::new(false) };
    /// Quando è stata nascosta l'ultima volta
    static AWAY: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
    /// Le pagine già viste e ferme quando è stata nascosta: sono quelle che poi si svuotano
    static STALE: Cell<[bool; PAGES + 1]> = const { Cell::new([false; PAGES + 1]) };
    static PROGRESS: RefCell<Option<ITaskbarList3>> = const { RefCell::new(None) };
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
    /// Quando controllare da sola se è uscita una versione nuova
    static WATCH: Cell<update::Watch> = Cell::new(Default::default());
    /// La versione nuova di cui dice il pallino sull'icona vicino all'orologio, vuota se non c'è
    static OUT: RefCell<String> = const { RefCell::new(String::new()) };
    /// Il posto di istanza unica: durante un aggiornamento passa alla versione nuova
    static ONLY: Cell<HANDLE> = const { Cell::new(HANDLE(std::ptr::null_mut())) };
    /// Il mouse si è mosso: serve un fotogramma, ma uno solo per tutti i movimenti in coda
    static MOVED: Cell<bool> = const { Cell::new(false) };
    /// WM_PAINT ha già disegnato in questo giro
    static DRAWN: Cell<bool> = const { Cell::new(false) };
    /// Windows ci sta già avvisando quando il mouse esce
    static TRACKING: Cell<bool> = const { Cell::new(false) };
}

/// Accesso all'app. None se la stiamo già usando (messaggi arrivati a metà disegno).
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn segna(n: &str) {
    use std::io::Write;
    let Some(p) = std::env::var_os("MT_TEMPI") else { return };
    unsafe {
        let (mut a, mut b, mut c, mut d) = Default::default();
        let _ = windows::Win32::System::Threading::GetProcessTimes(windows::Win32::System::Threading::GetCurrentProcess(), &mut a, &mut b, &mut c, &mut d);
        let born = (a.dwHighDateTime as u64) << 32 | a.dwLowDateTime as u64;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64 / 100 + 116_444_736_000_000_000;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{:.1} {n}", (now - born) as f64 / 1e4); }
    }
}
fn main() {
    segna("main");
    if std::env::args_os().nth(1).is_some_and(|a| a == play::ARG) { return play::serve(); }
    if std::env::args_os().nth(1).is_some_and(|a| a == startup::ARG) { std::process::exit(startup::serve()); }
    if std::env::args_os().nth(1).is_some_and(|a| a == ocr::ARG) { std::process::exit(ocr::serve()); }
    if let Some(j) = setup::asked() { std::process::exit(setup::serve(j)); }
    // File passati da "Invia a" o trascinati sull'icona del programma
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).filter(|p| p.exists()).collect();
    // Appena aggiornato: si presenta come si era lasciato, aperto o nascosto
    let fresh = std::env::args_os().nth(1).is_some_and(|a| a == update::ARG);
    let quiet = std::env::args().any(|a| a == "--tray") || (fresh && std::env::args().nth(2).as_deref() == Some("0"));
    let files = if fresh { vec![] } else { files };
    let settled = std::env::args_os().nth(1).is_some_and(|a| a == setup::DONE);
    // Gli errori imprevisti li raccoglie `Job::start`
    std::panic::set_hook(Box::new(|_| {}));
    unsafe {
        if !alone() {
            // Già acceso: mostra quello
            if let Ok(h) = FindWindowW(ident::WINDOW, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                if files.is_empty() {
                    if !quiet { let _ = PostMessageW(Some(h), WM_SHOW_ME, WPARAM(0), LPARAM(0)); }
                } else {
                    let list: Vec<u16> = files.iter().flat_map(win::wide).collect();
                    let d = COPYDATASTRUCT { dwData: 0x4D54, cbData: (list.len() * 2) as u32, lpData: list.as_ptr() as *mut _ };
                    SendMessageW(h, WM_COPYDATA, Some(WPARAM(0)), Some(LPARAM(&d as *const _ as isize)));
                }
            }
            return;
        }
        if ident::BETA { ident::borrow_parts(); } else { adopt_old_components(); }
        // Resti di una chiusura improvvisa. Da parte: la cartella dei file temporanei può averne migliaia, e la finestra non aspetta
        std::thread::spawn(|| { cut::drop_fetched(); ytview::drop_copy(); phone::tidy(); });
        if !fresh { update::tidy(settled); }
        segna("pulizie");
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        overlay::register();
        float::register();
        TASKBAR.with(|t| t.set(RegisterWindowMessageW(w!("TaskbarCreated"))));

        segna("com e classi");
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let icon = |z| LoadImageW(Some(inst), windows::core::PCWSTR(1 as _), IMAGE_ICON, z, z, LR_DEFAULTCOLOR).map(|h| HICON(h.0)).unwrap_or_default();
        let big = icon(64);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: ident::WINDOW,
            hIcon: big,
            hIconSm: icon(GetSystemMetrics(SM_CXSMICON)),
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let Ok(hwnd) = CreateWindowExW(WINDOW_EX_STYLE(0), ident::WINDOW, ident::TITLE, WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, 100, 100, None, None, Some(inst), None) else { return };
        segna("finestra creata");
        job::MAIN.store(hwnd.0 as isize, Ordering::Relaxed);
        let s = crate::ui::scale_of(hwnd);
        let cfg = Config::load();
        let th = theme(&cfg);
        segna("impostazioni e tema");
        let mut hotkeys = keys::defaults();
        for k in hotkeys.iter_mut() {
            if let Some((_, c)) = cfg.keys.iter().find(|(n, _)| n == k.id) { k.combo = *c; }
        }
        keys::register(hwnd, &mut hotkeys);
        segna("tasti");
        let busy = hotkeys.iter().find(|k| !k.ok).map(|k| k.combo.label());
        let (page, spot) = (HOME, cfg.place);
        let known = update::known(&cfg.found);
        let app = App {
            ui: Ui::new(hwnd, s, th), cfg, page, cmds: vec![], jobs: std::array::from_fn(job::Job::new), ask: None, cut: Default::default(), srv: None, code: None, outbox: vec![], arrived: vec![], recent: recent::load(), nets: vec![], net: 0, pw_mode: 0, files: Default::default(), fmt: [0; 3], side: 0, level: 1, mb: 0,
            yt_cut: false, yt_seen: String::new(), pdf_mode: 0, ocr_ready: false, wins: vec![], qr_mode: 0, qr_read: None, lock_target: None, holders: Default::default(),
            scan: Default::default(), quick: Default::default(), sure: false, disk_view: 0, disk_at: 0, kids: None, picked: Default::default(), hotkeys,
            yt: None, wide: 0.0, startup: Default::default(), startup_tab: 0, upgrades: Default::default(), recording: None, key_note: String::new(), set_tab: 0, autostart: win::autostart(), send_to: win::send_to(), loose: setup::loose(), places: vec![], born: std::time::Instant::now(), icon: HICON::default(), icon_as: (0, 0), tint: Default::default(), script: Default::default(), dpi: s, carry: None, landed: std::time::Instant::now(), tidy: false, spots: vec![], marked: None, rename: None, before_reset: None, foot_at: ui::r(0.0, 0.0, 0.0, 0.0), tip: None, news: known, ready: None,
            drag: None, invite: pages::Invite::none(), scene: pages::Scene::none(), shown: std::time::Instant::now(), part: std::time::Instant::now(), slide: (0.0, 0.0), notice: 0, order_was: Default::default(), whole: false, tip_was: Default::default(), simba: None, taps: (0, std::time::Instant::now()), parts: vec![], undo: None, peek: Default::default(), typed: (String::new(), std::time::Instant::now()),
            clip_link: None, pw_show: false, drives: vec![], disk_sub: 0, spin: false, view: ui::r(0.0, 0.0, 0.0, 0.0),
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        segna("app pronta");
        place(hwnd, s, spot);
        DragAcceptFiles(hwnd, true);
        paint_frame(hwnd, th);
        dress(hwnd);
        out_now();
        tray(hwnd, NIM_ADD);
        if !ident::BETA && with(|a| a.cfg.swept != update::MINE) == Some(true) { SetTimer(Some(hwnd), T_SWEEP, 6000, None); }
        segna("vestita, tray");
        if !files.is_empty() { with(|a| a.route(Load::Files(files), true)); }
        if quiet { SetTimer(Some(hwnd), T_TRIM, 3000, None); } else {
            show(hwnd);
            if settled { overlay::toast("Installato. Il file scaricato ora puoi buttarlo", None); }
            else if let Some(k) = busy { overlay::toast(&format!("{k} è già usata: cambiala in Impostazioni"), None); }
        }

        segna("mostrata");
        setup::keep_entry();
        if fresh { SetTimer(Some(hwnd), T_BORN, 700, None); }
        // Partita insieme a Windows: il primo controllo è comunque fra un minuto
        else if quiet { WATCH.with(|w| w.set(update::Watch::boot())); }
        SetTimer(Some(hwnd), T_WATCH, 60_000, None);
        if update::TRIAL && std::env::var_os("MT_AGGIORNA").is_some() && !fresh { exec(hwnd, Cmd::Update); }
        run(hwnd);
        std::process::exit(0);
    }
}

/// Prende il posto di istanza unica. false se ce l'ha già un'altra copia.
unsafe fn alone() -> bool {
    let m = CreateMutexW(None, false, ident::ONLY);
    if GetLastError() == ERROR_ALREADY_EXISTS { return false; }
    if let Ok(m) = m { ONLY.with(|o| o.set(m)); }
    true
}

fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

/// Quando apri la finestra guarda se è uscita una versione nuova, al massimo una volta all'ora. Si spegne da Impostazioni.
fn check_on_show() {
    if with(|a| a.cfg.auto_check && update::due(a.cfg.checked, now())) == Some(true) { ask_news(); }
}

/// Suona la sveglia, anche con la finestra chiusa: chiede se è il momento, e si rimette da sola.
fn watch(h: HWND) {
    let nap = with(|a| {
        if !a.cfg.auto_check { return Some(1800); }
        let out = a.news.lock().unwrap().next.is_some();
        WATCH.with(|w| w.get()).nap(a.cfg.checked, now(), out, win::away)
    }).unwrap_or(Some(60));
    if nap.is_none() { ask_news(); }
    // La risposta dice da sola quando riprovare: intanto basta riguardare tra poco
    unsafe { SetTimer(Some(h), T_WATCH, nap.unwrap_or(300) as u32 * 1000, None); }
}

/// Tiene in pari `OUT`. true se è cambiata.
fn out_now() -> bool {
    let Some(v) = with(|a| a.news.lock().unwrap().next.as_ref().map(|r| r.version.clone()).unwrap_or_default()) else { return false };
    OUT.with(|o| o.replace(v.clone())) != v
}
fn ask_news() { if ident::BETA { return; } if let Some(n) = with(|a| a.news.clone()) { update::ask(&n, |_| job::wake(false, UPDATE)); } }

/// Se il controllo ha risposto, si segna quando e cosa.
fn news_came(h: HWND) {
    let ok = with(|a| {
        let n = { let mut n = a.news.lock().unwrap(); if !std::mem::take(&mut n.fresh) { return None; } n.clone() };
        if n.ok != Some(true) { return Some(false); }
        let found = n.next.map(|r| r.version).unwrap_or_default();
        a.cfg.checked = now();
        a.cfg.found = found;
        a.cfg.save();
        Some(true)
    }).flatten();
    if out_now() { tray(h, NIM_MODIFY); }
    let Some(ok) = ok else { return };
    WATCH.with(|w| { let mut v = w.get(); v.answered(ok, now()); w.set(v); });
    // Quello che è servito per chiedere non resta in memoria
    if unsafe { !IsWindowVisible(h).as_bool() } { unsafe { SetTimer(Some(h), T_TRIM, 3000, None); } }
}

/// La versione nuova è pronta: appena non c'è niente in corso prende il posto di questa.
fn install(h: HWND) {
    let Some(Some(new)) = with(|a| if a.srv.is_some() || a.jobs.iter().any(|j| j.running()) || !a.photos().is_empty() { None } else { a.ready.take() }) else { return };
    unsafe {
        let seen = IsWindowVisible(h).as_bool();
        float::close(0);
        remember(h);
        play::close();
        drag::close(h);
        let _ = ShowWindow(h, SW_HIDE);
        tray(h, NIM_DELETE);
        with(|a| keys::unregister(h, a.hotkeys.len()));
        let _ = CloseHandle(ONLY.with(|o| o.replace(HANDLE::default())));
        let job = std::thread::spawn(move || update::swap(&new, seen));
        meanwhile(h, || job.is_finished());
        let why = match job.join() { Ok(Ok(())) => std::process::exit(0), Ok(Err(why)) => why, Err(_) => "L'aggiornamento non è riuscito. Riprova.".into() };
        // Niente da fare: si riprende da dov'eravamo
        alone();
        tray(h, NIM_ADD);
        with(|a| { keys::register(h, &mut a.hotkeys); a.jobs[UPDATE].fail(&why); });
        if seen { show(h); go(h, SETTINGS); } else { overlay::toast(&why, None); }
    }
}

/// Aspetta `done` con la finestra già chiusa. Riquadri e avvisi che stanno svanendo finiscono di farlo: fermi, resterebbero
/// sullo schermo fino alla fine dell'attesa. Tutto il resto resta in coda.
fn meanwhile(h: HWND, done: impl Fn() -> bool) {
    let mut m = MSG::default();
    while !done() {
        unsafe {
            while PeekMessageW(&mut m, None, WM_TIMER, WM_TIMER, PM_REMOVE).as_bool() { if m.hwnd != h { DispatchMessageW(&m); } }
            MsgWaitForMultipleObjects(None, false, 15, QS_TIMER);
        }
    }
}

/// Il cuore del programma. Prima si smaltisce tutto quello che è in coda, poi si disegna una volta sola, al
/// passo dello schermo. Un mouse da gioco manda mille movimenti al secondo: disegnare per ognuno bloccherebbe tutto.
unsafe fn run(h: HWND) {
    let mut m = MSG::default();
    let mut last = std::time::Instant::now();
    loop {
        let t = std::time::Instant::now();
        let mut more = false;
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            if m.message == WM_QUIT { return; }
            dispatch(h, &m);
            if t.elapsed().as_millis() >= 8 { more = true; break; }
        }
        // Se il mouse si sposta senza entrare o uscire da niente si vedrebbe la stessa cosa: non si ridisegna
        let moved = MOVED.with(|c| c.take()) && with(|a| a.carry.is_some() || a.simba.is_some() || a.ui.mouse_changes()).unwrap_or(false);
        let busy = with(|a| a.ui.busy).unwrap_or(false);
        let drawn = DRAWN.with(|c| c.take());
        if (moved || busy) && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() {
            if moved || !drawn { draw(h, Input { mouse: with(|a| a.ui.mouse_at()), ..Default::default() }); }
            // Il prossimo fotogramma quando lo schermo è pronto a mostrarlo
            let _ = DwmFlush();
            let gap = last.elapsed();
            if gap.as_micros() < 3500 { std::thread::sleep(std::time::Duration::from_micros(3500) - gap); }
            last = std::time::Instant::now();
        } else if !more { let _ = WaitMessage(); }
    }
}

unsafe fn dispatch(h: HWND, m: &MSG) {
    // Un riquadro aperto ha i suoi tasti
    if float::owns(m.hwnd) { DispatchMessageW(m); return; }
    if (m.message == WM_KEYDOWN || m.message == WM_SYSKEYDOWN) && record(h, m) { return; }
    if (m.message == WM_KEYUP || m.message == WM_SYSKEYUP) && with(|a| a.recording.is_some()) == Some(true) { return refresh(h); }
    if m.message == WM_KEYDOWN && key(h, m) { return; }
    let _ = TranslateMessage(m);
    DispatchMessageW(m);
}

/// La versione di prova teneva i componenti in "Coltellino": li riusiamo invece di riscaricarli.
fn adopt_old_components() {
    let old = win::local_data().with_file_name("Coltellino");
    let new = job::tools_dir();
    if old.join("yt-dlp.exe").exists() && !new.exists() {
        let _ = std::fs::create_dir_all(win::local_data());
        let _ = std::fs::rename(old, new);
    }
}

fn theme(c: &Config) -> Theme {
    ui::theme(match c.theme { 1 => false, 2 => true, _ => win::system_is_dark() }, c.accent, c.tinted)
}

/// Barra del titolo dello stesso colore della finestra (Windows 11) o almeno chiara/scura (Windows 10).
fn paint_frame(h: HWND, th: Theme) {
    unsafe {
        let d = windows::core::BOOL(th.dark as i32);
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &d as *const _ as *const _, 4);
        let c = ui::colorref(th.side);
        let _ = DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, &c as *const _ as *const _, 4);
    }
}

unsafe fn place(h: HWND, s: f32, spot: Option<[i32; 5]>) {
    if let Some([x, y, w, ht, max]) = spot {
        let r = RECT { left: x, top: y, right: x + w, bottom: y + ht };
        // Vale solo se quello schermo c'è ancora
        let middle = POINT { x: x + w / 2, y: y + 40 };
        if w > 300 && ht > 200 && !MonitorFromPoint(middle, MONITOR_DEFAULTTONULL).is_invalid() {
            let p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, showCmd: SW_HIDE.0 as u32, rcNormalPosition: r, ..Default::default() };
            let _ = SetWindowPlacement(h, &p);
            BIG.with(|b| b.set(max == 1));
            return;
        }
    }
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut mi);
    let r = mi.rcWork;
    let (w, ht) = (((920.0 * s) as i32).min(r.right - r.left), ((720.0 * s) as i32).min(r.bottom - r.top));
    let _ = SetWindowPos(h, None, (r.left + r.right - w) / 2, (r.top + r.bottom - ht) / 2, w, ht, SWP_NOZORDER | SWP_NOACTIVATE);
}

/// Ricorda dove l'utente tiene la finestra.
fn remember(h: HWND) {
    unsafe {
        let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if GetWindowPlacement(h, &mut p).is_err() { return; }
        let r = p.rcNormalPosition;
        let max = IsZoomed(h).as_bool() as i32;
        with(|a| {
            a.cfg.place = Some([r.left, r.top, r.right - r.left, r.bottom - r.top, max]);
            a.cfg.save();
        });
    }
}

/// Mentre si registra una scorciatoia ogni tasto arriva qui.
unsafe fn record(h: HWND, m: &MSG) -> bool {
    let Some(Some(n)) = with(|a| a.recording) else { return false };
    let vk = m.wParam.0 as u32;
    if keys::is_mod(vk) { refresh(h); return true; }
    let combo = keys::Combo { mods: keys::mods_now(), vk };
    if vk == VK_ESCAPE.0 as u32 && combo.mods == 0 { stop_recording(h, String::new()); return true; }
    let clash = with(|a| a.hotkeys.iter().enumerate().find(|(i, k)| *i != n && k.combo == combo).map(|(_, k)| k.what)).flatten();
    if let Some(why) = combo.problem().or(clash.map(|w| format!("{} è già di \"{w}\".", combo.label()))) {
        with(|a| a.key_note = why);
        refresh(h);
        return true;
    }
    // Prova sul campo: se Windows o un altro programma la tiene già, resta quella di prima
    let old = with(|a| std::mem::replace(&mut a.hotkeys[n].combo, combo));
    stop_recording(h, String::new());
    if with(|a| a.hotkeys[n].ok) == Some(false) {
        if let Some(o) = old { with(|a| a.hotkeys[n].combo = o); }
        stop_recording(h, format!("{} è già usata da Windows o da un altro programma.", combo.label()));
    }
    save_keys();
    true
}

fn stop_recording(h: HWND, note: String) {
    with(|a| {
        a.recording = None;
        a.key_note = note;
        keys::unregister(h, a.hotkeys.len());
        keys::register(h, &mut a.hotkeys);
    });
    refresh(h);
}

fn save_keys() {
    with(|a| {
        // Solo quelle cambiate: le altre seguono i valori iniziali
        let d = keys::defaults();
        a.cfg.keys = a.hotkeys.iter().zip(&d).filter(|(k, d)| k.combo != d.combo).map(|(k, _)| (k.id.to_string(), k.combo)).collect();
        a.cfg.save();
    });
}

fn tray(h: HWND, action: NOTIFY_ICON_MESSAGE) {
    unsafe {
        let mut d = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default() };
        let (z, c, out) = (GetSystemMetrics(SM_CXSMICON), DRESS.with(|d| d.get().0), OUT.with(|o| o.borrow().clone()));
        d.hIcon = if out.is_empty() { win::logo(z, c) } else { win::logo_dot(z, c) };
        let tip = if out.is_empty() { ident::NAME.to_string() } else { format!("Multi-Tool: è uscita la {out}") };
        for (a, b) in d.szTip.iter_mut().zip(win::wide(&tip)) { *a = b; }
        let _ = Shell_NotifyIconW(action, &d);
        // Windows se ne fa una copia
        win::free_icon(d.hIcon);
    }
}

/// Il logo nella barra delle applicazioni e vicino all'orologio prende il colore scelto. Lavora solo se è cambiato.
fn dress(h: HWND) {
    let Some(c) = with(|a| a.cfg.accent) else { return };
    let (was, old) = DRESS.with(|d| d.get());
    if was == c { return; }
    unsafe {
        let new = [win::logo(64, c), win::logo(GetSystemMetrics(SM_CXSMICON), c)];
        for (i, kind) in new.iter().zip([ICON_BIG, ICON_SMALL]) { SendMessageW(h, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(i.0 as isize))); }
        DRESS.with(|d| d.set((c, new)));
        for i in old { win::free_icon(i); }
    }
}

fn show(h: HWND) {
    unsafe {
        let _ = KillTimer(Some(h), T_TRIM);
        drag::open(h, dragging);
        let big = BIG.with(|b| b.replace(false));
        let _ = ShowWindow(h, if big { SW_SHOWMAXIMIZED } else if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(h);
    }
    back(h);
    let page = with(|a| a.page).unwrap_or(HOME);
    go(h, page);
    offer_link(h);
    check_on_show();
}

/// La finestra sta per riaprirsi: se è stata chiusa a lungo si riparte puliti dalla Home, a meno che nella pagina ci sia
/// qualcosa in ballo o ancora da vedere. Va prima di metterci dentro altro.
fn back(h: HWND) {
    unsafe { let _ = KillTimer(Some(h), T_FORGET); }
    if !AWAY.with(|t| t.take()).is_some_and(|t| t.elapsed() >= patience()) { return; }
    forget(h);
    with(|a| {
        let busy = a.jobs[a.page].running() || !a.jobs[a.page].state().text.is_empty() || (a.page == PHONE && a.srv.is_some());
        if a.ask.is_none() && !busy { a.page = HOME; }
    });
}

/// Se hai appena copiato un link di YouTube, te lo propone (una volta sola per link).
fn offer_link(h: HWND) {
    let Some(t) = win::paste_text(h).map(|t| t.trim().to_string()) else { return };
    if !win::is_url(&t) || !peek::is_youtube(&t) { return; }
    let edit = with(|a| {
        if a.yt_seen == t || a.jobs[YOUTUBE].running() { return None; }
        a.yt_seen = t.clone();
        if a.page == YOUTUBE { return a.ui.edit_handle(url_edit()); }
        a.clip_link = Some(t.clone());
        None
    }).flatten();
    if let Some(e) = edit { if text_of(e).trim().is_empty() { ui::set_edit_text(e, &t); } }
}

fn hide(h: HWND) {
    float::close(0);
    end_rename(true);
    if with(|a| a.recording.is_some()) == Some(true) { stop_recording(h, String::new()); }
    remember(h);
    play::close();
    unsafe { let _ = ShowWindow(h, SW_HIDE); }
    drag::close(h);
    AWAY.with(|t| t.set(Some(std::time::Instant::now())));
    let idle = with(|a| std::array::from_fn(|n| !a.jobs[n].running() && (n != PHONE || a.srv.is_none()))).unwrap_or([false; PAGES + 1]);
    STALE.with(|s| s.set(idle));
    let first = with(|a| {
        let first = !a.cfg.told_tray;
        if first { a.cfg.told_tray = true; a.cfg.save(); }
        a.drag = None;
        a.carry = None;
        a.pw_show = false;
        a.ui.release();
        cut::rest(&a.cut);
        first
    });
    if first == Some(true) { overlay::toast("Resto acceso qui, vicino all'orologio", None); }
    unsafe { SetTimer(Some(h), T_TRIM, 2500, None); SetTimer(Some(h), T_FORGET, patience().as_millis() as u32, None); }
}

/// Quello che c'è da vedere nella pagina è arrivato a finestra chiusa: non va svuotata prima che l'utente la apra.
fn unseen(page: usize) { STALE.with(|s| { let mut v = s.get(); v[page] = false; s.set(v); }); }

/// La finestra è chiusa da un po': le pagine ripartono vuote, e non resta niente di delicato. Si salvano solo i lavori
/// in corso e quelli finiti nel frattempo. Le scelte, come formato e qualità, restano.
fn forget(h: HWND) {
    let stale = STALE.with(|s| s.replace([false; PAGES + 1]));
    // Il link già usato non va riproposto alla riapertura solo perché è ancora negli appunti
    if stale[YOUTUBE] {
        let had = with(|a| a.ui.edit_handle(url_edit())).flatten().map(text_of).unwrap_or_default();
        if let Some(t) = win::paste_text(h).map(|t| t.trim().to_string()).filter(|t| !t.is_empty() && had.contains(t.as_str())) { with(|a| a.yt_seen = t); }
    }
    let edits = with(|a| {
        if stale.iter().any(|s| *s) {
            a.ask = None;
            a.tidy = false;
            a.before_reset = None;
            a.clip_link = None;
        }
        let mut edits = vec![];
        for n in (0..PAGES).filter(|&n| stale[n] && !a.jobs[n].running()) {
            a.jobs[n].clear();
            if a.undo.as_ref().is_some_and(|u| u.0 == n || (n == PDF && u.0 == PICS)) { a.undo = None; }
            let mut texts = |v: &[(&str, usize)]| edits.extend(v.iter().map(|(n, k)| ui::id(n, *k)));
            match n {
                YOUTUBE => {
                    a.yt = None;
                    a.yt_cut = false;
                    a.typed.0.clear();
                    *a.peek.lock().unwrap() = Default::default();
                    *a.script.lock().unwrap() = Default::default();
                    texts(&[("yt-from", 0), ("yt-to", 0)]);
                    edits.extend([url_edit(), script_edit()]);
                }
                CONVERT | COMPRESS => a.files[n] = Default::default(),
                PDF => {
                    a.files[PDF] = Default::default();
                    a.files[PICS] = Default::default();
                    texts(&[("pdf-pages", 0), ("pdf-pw", 0), ("pdf-pw", 1)]);
                }
                COLOR => edits.push(color_edit()),
                OCR => { a.ocr_ready = false; edits.push(ocr_edit()); }
                QR => { a.qr_read = None; texts(&[("qr-text", 0), ("qr-ssid", 0), ("qr-pass", 0)]); }
                LOCK => { a.lock_target = None; *a.holders.lock().unwrap() = None; }
                DISK => { *a.scan.lock().unwrap() = None; a.kids = None; a.picked.clear(); a.disk_sub = 0; }
                CUT => { *a.cut.lock().unwrap() = Default::default(); cut::drop_fetched(); texts(&[("cut", 10), ("cut", 11)]); }
                PHONE => { a.outbox.clear(); a.arrived.clear(); texts(&[("ph-text", 0)]); }
                APPS => *a.upgrades.lock().unwrap() = Default::default(),
                _ => {}
            }
        }
        edits.into_iter().filter_map(|i| a.ui.edit_handle(i)).collect::<Vec<_>>()
    }).unwrap_or_default();
    for e in edits { ui::set_edit_text(e, ""); }
    // Senza più foto in attesa un aggiornamento può partire
    if stale[PHONE] { job::wake(false, UPDATE); }
}

/// Chiude il video di YouTube e il suo lettore.
fn close_video() {
    play::close();
    with(|a| if a.yt.take().is_some() { if a.jobs[YOUTUBE].running() { a.jobs[YOUTUBE].cancel(); } else { a.jobs[YOUTUBE].clear(); } });
    ytview::drop_copy();
}

/// Il lettore non ha aperto il video di YouTube.
fn video_failed() {
    with(|a| {
        if let Some(v) = a.yt.as_mut() { v.lost(); v.found.lock().unwrap().take(); }
        a.jobs[YOUTUBE].fail("Windows non riesce ad aprire questo video. Scrivi i tempi a mano: il download funziona lo stesso.");
    });
}

fn go(h: HWND, page: usize) {
    if with(|a| a.recording.is_some()) == Some(true) { stop_recording(h, String::new()); }
    if with(|a| a.page) != Some(page) { close_video(); play::close(); }
    end_rename(true);
    media::forget_sizes();
    with(|a| {
        if page == DISK && a.page != DISK { a.disk_sub = 0; }
        a.page = page;
        a.tidy = false;
        if page != SETTINGS { a.before_reset = None; }
        a.key_note.clear();
        a.sure = false;
        if page == DISK && a.scan.lock().unwrap().is_none() { a.drives = disk::drives(); disk::quick(a.quick.clone(), DISK); }
        if page == PIN { a.wins = pin::list(h); }
        // Ogni volta si riguarda da capo; uscendo si libera quello che si teneva
        a.startup = Default::default();
        a.startup_tab = 0;
        if page == AVVIO { startup::scan(a.startup.clone(), || job::wake(false, AVVIO)); }
        if page != APPS && !a.jobs[APPS].running() && !winget::PAUSE.load(std::sync::atomic::Ordering::Relaxed) { *a.upgrades.lock().unwrap() = Default::default(); a.jobs[APPS].clear(); }
        if page == SETTINGS { a.autostart = win::autostart(); let d = [a.cfg.folder(), win::downloads()]; a.places = places::all(&d); }
    });
    refresh(h);
}

/// Esegue i comandi nati fuori dal disegno (file trascinati, incollati, inviati).
fn flush(h: HWND) {
    for c in with(|a| std::mem::take(&mut a.cmds)).unwrap_or_default() { exec(h, c); }
    refresh(h);
}

fn refresh(h: HWND) { unsafe { let _ = InvalidateRect(Some(h), None, false); } }

/// Un fotogramma, subito sullo schermo.
fn draw(h: HWND, i: Input) {
    let mut hand = (false, false);
    let mut dragging = false;
    let cmds = with(|a| unsafe {
        let mut r = RECT::default();
        let _ = GetClientRect(h, &mut r);
        if r.right < 1 || r.bottom < 1 { return vec![]; }
        hand.0 = a.ui.hand;
        let t0 = std::time::Instant::now();
        a.frame(r.right, r.bottom, i);
        segna(&format!("disegno pagina {} in {:.1} ms", a.page, t0.elapsed().as_secs_f32() * 1000.0));
        let dc = GetDC(Some(h));
        a.ui.blit(dc);
        ReleaseDC(Some(h), dc);
        let _ = ValidateRect(Some(h), None);
        hand.1 = a.ui.hand;
        dragging = a.ui.dragging();
        std::mem::take(&mut a.cmds)
    }).unwrap_or_default();
    unsafe {
        // Il cursore cambia insieme a quello che ha sotto
        let mut p = POINT::default();
        if hand.0 != hand.1 && GetCursorPos(&mut p).is_ok() && WindowFromPoint(p) == h { SetCursor(LoadCursorW(None, if hand.1 { IDC_HAND } else { IDC_ARROW }).ok()); }
    }
    animate(h);
    let again = dragging || !cmds.is_empty();
    for c in cmds { exec(h, c); }
    if again { refresh(h); }
}

/// Un clic, la rotella o un tasto: possono cambiare quello che è appena stato disegnato, quindi si ridisegna.
fn input(h: HWND, i: Input) {
    draw(h, i);
    refresh(h);
}

/// Tasti per i nostri controlli; le caselle di testo tengono i loro.
unsafe fn key(h: HWND, m: &MSG) -> bool {
    if m.hwnd != h && GetParent(m.hwnd).unwrap_or_default() != h { return false; }
    let k = VIRTUAL_KEY(m.wParam.0 as u16);
    let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
    let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
    let in_edit = m.hwnd != h;
    let mut i = Input::default();
    match k {
        VK_TAB if !ctrl => i.key = if shift { Key::BackTab } else { Key::Tab },
        VK_ESCAPE if with(|a| a.rename.is_some()) == Some(true) => { end_rename(false); refresh(h); return true; }
        VK_RETURN if in_edit && with(|a| a.rename.is_some() && a.ui.edit_handle(rename_edit()) == Some(m.hwnd)) == Some(true) => { end_rename(true); refresh(h); return true; }
        VK_ESCAPE => { if with(|a| a.put_back() || a.simba.take().is_some() || a.ask.take().is_some() || std::mem::take(&mut a.tidy)) == Some(true) { refresh(h); } else { hide(h); } return true; }
        // Tasto tenuto premuto: vale una volta sola
        VK_SPACE | VK_RETURN if !in_edit && m.lParam.0 >> 30 & 1 == 1 => return true,
        // In Taglia lo spazio fa partire e ferma, se non è su un altro pulsante
        VK_SPACE if !in_edit && with(|a| a.page == CUT && a.ask.is_none() && a.ui.spare_focus()) == Some(true) => {
            if play::on() { with(|a| { let mut d = a.cut.lock().unwrap(); d.cursor = play::at().or(d.cursor); }); exec(h, Cmd::StopPlay); } else { exec(h, Cmd::PlayCut); }
            refresh(h);
            return true;
        }
        // Lo stesso guardando il video di YouTube
        VK_SPACE if !in_edit && with(|a| a.page == YOUTUBE && a.ask.is_none() && a.ui.spare_focus() && a.yt.is_some()) == Some(true) => {
            with(|a| if let Some(v) = &mut a.yt { v.toggle = true; });
            refresh(h);
            return true;
        }
        VK_SPACE | VK_RETURN if !in_edit => i.key = Key::Activate,
        // Invio scarica; Maiusc+Invio va a capo per un altro link
        VK_RETURN if !shift && with(|a| a.page == YOUTUBE && a.ui.edit_handle(url_edit()) == Some(m.hwnd)) == Some(true) => {
            let t = text_of(m.hwnd);
            if !t.trim().is_empty() { exec(h, Cmd::Youtube(t)); refresh(h); }
            return true;
        }
        // Incolla file copiati da Esplora file, o il link se siamo su YouTube
        VK_V if ctrl && !in_edit => {
            let f = win::paste_files(h);
            if !f.is_empty() { with(|a| a.route(Load::Files(f), false)); flush(h); } else if with(|a| a.page) == Some(YOUTUBE) { exec(h, Cmd::PasteUrl); refresh(h); } else { exec(h, Cmd::PasteAny); refresh(h); }
            return true;
        }
        VK_A if ctrl && in_edit => { SendMessageW(m.hwnd, windows::Win32::UI::Controls::EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))); return true; }
        // Guardando il video: un secondo avanti e indietro, con Maiusc un decimo
        VK_LEFT | VK_RIGHT if !in_edit && with(|a| a.page == YOUTUBE && a.yt.is_some()) == Some(true) => {
            let by = if shift { 0.1 } else { 1.0 } * if k == VK_LEFT { -1.0 } else { 1.0 };
            with(|a| if let Some(v) = &mut a.yt { v.step(by); });
            refresh(h);
            return true;
        }
        VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT if !in_edit => i.key_scroll = match k { VK_UP => -1.0, VK_DOWN => 1.0, VK_PRIOR => -6.0, _ => 6.0 },
        _ => return false,
    }
    input(h, i);
    true
}

fn text_of(h: HWND) -> String {
    unsafe {
        let mut b = vec![0u16; GetWindowTextLengthW(h) as usize + 1];
        GetWindowTextW(h, &mut b);
        win::from_wide(&b)
    }
}

/// Il nome della sezione è scritto: si tiene, o si torna a quello di prima.
fn end_rename(keep: bool) {
    let Some(e) = with(|a| a.rename.as_ref().and_then(|_| a.ui.edit_handle(rename_edit()))).flatten() else { return };
    let t = text_of(e);
    with(|a| a.renamed(keep.then_some(t.as_str())));
}

/// Apre la casella col nome della sezione, già tutto selezionato.
fn begin_rename(h: HWND, key: usize, new: bool) {
    with(|a| if new { a.new_section(key) } else { a.rename = Some(Rename { key, new: false, ready: false }) });
    let Some(t) = with(|a| a.rename.as_ref().map(|n| a.section_name(n.key))).flatten() else { return };
    // La casella nasce al primo disegno
    draw(h, Input::default());
    set_text(rename_edit(), &t);
    let e = with(|a| a.ui.edit_handle(rename_edit())).flatten();
    if let Some(e) = e { unsafe { SendMessageW(e, windows::Win32::UI::Controls::EM_SETLIMITTEXT, Some(WPARAM(NAME)), Some(LPARAM(0))); } }
    with(|a| a.ui.set_focus(rename_edit()));
    refresh(h);
}

/// Dove si aprono i riquadri dei pulsanti in basso a sinistra: subito sopra, in fila con la barra.
fn above_foot(h: HWND) -> Option<(f32, Theme, POINT)> {
    let (s, th, at) = with(|a| (a.ui.s, a.ui.th, a.foot_at))?;
    let mut p = POINT { x: (10.0 * s) as i32, y: ((at.y - 8.0) * s) as i32 };
    unsafe { let _ = ClientToScreen(h, &mut p); }
    Some((s, th, p))
}

fn show_look(h: HWND) {
    let Some((s, _, p)) = above_foot(h) else { return };
    let now = || with(|a| float::Look { theme: a.cfg.theme, accent: a.cfg.accent, tinted: a.cfg.tinted, th: a.ui.th }).unwrap_or(float::Look { theme: 0, accent: ui::ACCENTS[0].1, tinted: false, th: ui::theme(false, ui::ACCENTS[0].1, false) });
    float::look(h, s, p, now, |h, c| {
        let v = c & 0xFF_FFFF;
        match c & !0xFF_FFFF {
            float::THEME => { with(|a| a.cfg.theme = v as usize); exec(h, Cmd::Theme); }
            float::ACCENT => { with(|a| a.cfg.accent = v); exec(h, Cmd::Theme); }
            float::TINTED => { with(|a| a.cfg.tinted = v == 1); exec(h, Cmd::Theme); }
            float::TINT => exec(h, Cmd::Tint(v)),
            float::TINT_DONE => { exec(h, Cmd::Tint(v)); exec(h, Cmd::TintDone); }
            _ => {}
        }
        refresh(h);
    });
}

fn show_files(h: HWND) {
    let (Some((s, th, p)), Some(rows)) = (above_foot(h), with(|a| a.recent_rows(now()))) else { return };
    float::files(h, s, th, p, rows, |h, c| {
        if c == float::EMPTY { with(|a| { a.recent.clear(); recent::save(&a.recent); }); }
        let files: Vec<PathBuf> = with(|a| a.recent.get((c & 0xFF_FFFF) as usize).map(|x| x.files.iter().filter(|f| f.exists()).cloned().collect())).flatten().unwrap_or_default();
        let one = files.len() == 1;
        if let Some(f) = files.first().cloned() {
            match c & !0xFF_FFFF {
                // Di tanti file insieme si apre la cartella
                float::OPEN if one => exec(h, Cmd::OpenFile(f)),
                float::OPEN | float::REVEAL => exec(h, Cmd::Reveal(f)),
                float::COPY => exec(h, Cmd::CopyFiles(files)),
                _ => {}
            }
        }
        refresh(h);
    });
}

/// Segna i file appena fatti con lo strumento `page`.
fn made(page: usize, files: Vec<PathBuf>) {
    if !files.is_empty() { with(|a| { recent::add(&mut a.recent, page, now(), files); recent::save(&a.recent); }); }
}

/// Il riquadro sopra il pulsante degli aggiornamenti. Intanto controlla, a meno che non ci sia un aggiornamento in corso.
fn show_news(h: HWND) {
    use float::News::*;
    let (Some(look), Some((s, th, p))) = (with(|a| a.news_now()), above_foot(h)) else { return };
    // Anche se una versione è già nota: intanto può esserne uscita un'altra
    if matches!(look, Unknown | Latest | Silent | Failed(_) | Out(_, _, _, None)) { exec(h, Cmd::CheckUpdate); }
    float::news(h, s, th, p, || with(|a| a.news_now()).unwrap_or(Unknown), |h, c| {
        match c { 1 => exec(h, Cmd::Update), 2 => exec(h, Cmd::StopUpdate), 3 => exec(h, Cmd::CheckUpdate), _ => {} }
        refresh(h);
    });
}

fn set_text(id: u32, t: &str) {
    if let Some(Some(e)) = with(|a| a.ui.edit_handle(id)) { ui::set_edit_text(e, t); }
}

fn start(page: usize, f: impl FnOnce(&job::Job) -> job::Res + Send + 'static) {
    if let Some(j) = with(|a| a.jobs[page].clone()) { j.start(f); }
}

/// Finché qualcosa si muove si ridisegna, poi più nulla. I fotogrammi li fa `run`; questo timer serve quando
/// il giro è in mano a Windows (menu, finestra trascinata) e per le barre di avanzamento, che si accontentano di poco.
fn animate(h: HWND) {
    let (fast, slow) = with(|a| (a.ui.busy, a.spin)).unwrap_or((false, false));
    unsafe { if fast { SetTimer(Some(h), T_ANIM, 30, None); } else if slow { SetTimer(Some(h), T_ANIM, 33, None); } else { let _ = KillTimer(Some(h), T_ANIM); } }
}

/// Trascinamento sopra la finestra: true se quello che arriva ci interessa.
fn dragging(h: HWND, m: drag::Move) -> bool {
    use drag::Move::*;
    if let Enter(_) = m { play::stop(); }
    let ok = with(|a| {
        // Col file in mano non si clicca niente: i pulsanti sotto non devono accendersi
        a.ui.move_mouse((-1.0, -1.0));
        match m {
            Enter(l) => { a.greet(l); true }
            Over => a.drag.is_some(),
            Leave => { a.drag = None; true }
            Drop => {
                let Some(l) = a.drag.take() else { return false };
                a.route(l, false);
                true
            }
        }
    }).unwrap_or(false);
    if ok && with(|a| a.drag.is_none()) == Some(true) { flush(h); } else { refresh(h); }
    ok
}

fn exec(h: HWND, c: Cmd) {
    let page = with(|a| a.page).unwrap_or(0);
    match c {
        Cmd::GoTo(p) => { with(|a| a.ask = None); go(h, p); }
        Cmd::SaveConfig => { with(|a| a.cfg.save()); }
        Cmd::AddFiles => {
            let (l, p) = match page {
                PDF if with(|a| a.slot()) == Some(PICS) => ("Immagini", media::pattern(&[media::IMAGES])),
                PDF => ("PDF", "*.pdf".to_string()),
                COMPRESS => ("Video e immagini", media::pattern(&[media::VIDEOS, media::IMAGES])),
                _ => ("Immagini, video e audio", media::pattern(&[media::IMAGES, media::VIDEOS, media::AUDIOS])),
            };
            let f = win::pick_files(h, l, &p, true);
            if !f.is_empty() { with(|a| a.add(a.slot(), f)); }
        }
        Cmd::PickYtFolder => if let Some(p) = win::pick_folder(h) { with(|a| { a.cfg.yt_folder = Some(p); a.cfg.save(); }); },
        Cmd::PasteUrl => if let Some(t) = win::paste_text(h) {
            let t: Vec<&str> = t.split_whitespace().collect();
            // Si aggiunge in coda a quelli già scritti
            let old = with(|a| a.ui.edit_handle(url_edit())).flatten().map(text_of).unwrap_or_default();
            let mut all: Vec<&str> = old.split_whitespace().collect();
            for x in t { if !all.contains(&x) { all.push(x); } }
            set_text(url_edit(), &all.join("\r\n"));
        },
        Cmd::Youtube(u) => {
            let Some(j) = with(|a| a.jobs[YOUTUBE].clone()) else { return };
            if j.running() { return; }
            let text = with(|a| a.cfg.yt_audio) == Some(TEXT);
            let urls: Vec<String> = u.split_whitespace().map(|u| if !u.contains("://") && u.contains('.') { format!("https://{u}") } else { u.to_string() }).collect();
            if let Some(bad) = urls.iter().find(|u| !win::is_url(u)) {
                return j.fail(&format!("\"{}\" non sembra un link. Copialo dalla barra del browser e incollalo qui.", bad.chars().take(60).collect::<String>()));
            }
            if text {
                let Some(out) = with(|a| { *a.script.lock().unwrap() = Default::default(); a.script.clone() }) else { return };
                return start(YOUTUBE, move |j| script::get(j, urls, out));
            }
            let read = |n: &str| with(|a| a.ui.edit_handle(ui::id(n, 0))).flatten().map(text_of).unwrap_or_default();
            let (mut from, mut to) = (None, None);
            if with(|a| a.yt_cut) == Some(true) {
                match (job::parse_time(&read("yt-from")), job::parse_time(&read("yt-to"))) {
                    (Ok(a), Ok(b)) => { from = a; to = b; }
                    (Err(e), _) | (_, Err(e)) => return j.fail(&e),
                }
                if from.is_none() && to.is_none() { return j.fail("Scrivi da che punto a che punto, per esempio da 0:30 a 1:45."); }
                if to.is_some_and(|t| t <= from.unwrap_or(0.0)) { return j.fail("La fine deve venire dopo l'inizio."); }
            }
            let Some(v) = with(|a| job::Video { audio: a.cfg.yt_audio == 1, height: [0, 1080, 720, 480][a.cfg.yt_quality], folder: a.cfg.folder(), from, to }) else { return };
            start(YOUTUBE, move |j| job::youtube(j, urls, v));
        }
        Cmd::Startup(place, name, on) => {
            let Some(list) = with(|a| a.startup.clone()) else { return };
            std::thread::spawn(move || {
                let ok = startup::change(place, &name, on);
                if ok { if let Some(e) = list.lock().unwrap().iter_mut().flatten().find(|e| e.place == place && e.name == name) { e.on = on; } }
                job::wake(false, AVVIO);
            });
        }
        Cmd::UpgradeSearch => {
            let Some(out) = with(|a| { *a.upgrades.lock().unwrap() = Default::default(); a.upgrades.clone() }) else { return };
            start(APPS, move |j| winget::search(j, out));
        }
        Cmd::Upgrade(one) => {
            let Some(st) = with(|a| a.upgrades.clone()) else { return };
            // Premuto qualcosa: la pausa è finita
            winget::PAUSE.store(false, std::sync::atomic::Ordering::Relaxed);
            // In coda subito: se sta già andando, li prende quando tocca a loro
            for r in st.lock().unwrap().list.iter_mut().flatten() {
                let take = one.as_ref().map_or(r.on, |o| *o == r.app.id);
                if take && !matches!(r.status, winget::Status::Done | winget::Status::Working(..)) { r.status = winget::Status::Waiting; }
            }
            start(APPS, move |j| winget::update(j, st));
        }
        Cmd::YtWave(url) => {
            let Some((d, folder, false)) = with(|a| (a.cut.clone(), a.cfg.folder(), a.jobs[CUT].running())) else { return };
            go(h, CUT);
            cut::drop_fetched();
            *d.lock().unwrap() = Default::default();
            start(CUT, move |j| {
                let dir = cut::fetched_dir();
                std::fs::create_dir_all(&dir).map_err(|e| format!("Non riesco a scrivere sul disco: {e}"))?;
                let (_, files) = job::youtube(j, vec![url], job::Video { audio: true, height: 0, folder: dir, from: None, to: None })?;
                let file = files.into_iter().next().ok_or("Il video non si è scaricato.")?;
                d.lock().unwrap().keep_in = Some(folder);
                let r = cut::open(j, file, d.clone());
                if r.is_err() { *d.lock().unwrap() = Default::default(); }
                r
            });
        }
        Cmd::YtWatch(url) => {
            if with(|a| a.jobs[YOUTUBE].running()) == Some(true) { return; }
            let v = ytview::View::new();
            let out = v.found.clone();
            with(|a| { a.jobs[YOUTUBE].clear(); a.yt = Some(Box::new(v)); });
            start(YOUTUBE, move |j| ytview::fetch(j, url, out));
        }
        Cmd::YtClose => close_video(),
        Cmd::YtPiece(from, to) => {
            for (n, t) in [("yt-from", from), ("yt-to", to)] { set_text(ui::id(n, 0), &cut::time(t)); }
            close_video();
            with(|a| a.yt_cut = true);
            draw(h, Input::default());
            if with(|a| a.cfg.yt_audio) != Some(TEXT) {
                let url = with(|a| a.ui.edit_handle(url_edit())).flatten().map(text_of).unwrap_or_default();
                exec(h, Cmd::Youtube(url));
            }
        }
        Cmd::Minutes => { with(|a| a.cfg.save()); show_script(h); }
        Cmd::Langs(a) => lang_menu(h, a),
        Cmd::ClearYt => { with(|a| a.jobs[YOUTUBE].clear()); }
        Cmd::SaveText(t) => {
            let name = with(|a| match &a.script.lock().unwrap().v[..] { [one] => win::safe_name(&one.title), _ => "trascrizioni".into() }).unwrap_or_default();
            if let Some(p) = win::pick_save(h, &name, "Testo", "txt") {
                overlay::toast(&match std::fs::write(&p, t) { Ok(()) => { made(YOUTUBE, vec![p]); "Trascrizione salvata".to_string() } Err(e) => format!("Non salvata: {e}") }, None);
            }
        }
        // Tutta l'app segue la tavolozza senza dissolvenze; icone fuori dalla finestra e file aspettano che si lasci
        Cmd::Tint(c) => {
            let new = with(|a| { a.cfg.accent = c; let t = theme(&a.cfg); let was = a.ui.th.side; a.ui.set_theme(t); a.look_is(t); (t.side != was).then_some(t) }).flatten();
            // Con lo sfondo colorato anche la barra del titolo va dietro alla mano
            if let Some(t) = new { paint_frame(h, t); }
        }
        Cmd::TintDone => { with(|a| a.cfg.save()); redress(h); }
        Cmd::Convert => {
            let Some((v, f, side)) = with(|a| { let (f, k) = a.formats(); (a.files[CONVERT].v.clone(), f[a.fmt[k].min(f.len() - 1)], SIDES[a.side]) }) else { return };
            start(CONVERT, move |j| media::convert(j, v, f, side));
        }
        Cmd::Compress(own) => {
            let Some((v, l, n, j)) = with(|a| (a.files[COMPRESS].v.clone(), a.level, a.mb, a.jobs[COMPRESS].clone())) else { return };
            let mb = match MB.get(n) {
                Some(m) => *m,
                None => match own.trim().parse::<u32>() { Ok(m) if (1..=10_000).contains(&m) => m, _ => return j.fail("Scrivi il peso massimo in MB, per esempio 16.") },
            };
            start(COMPRESS, move |j| media::compress(j, v, l, mb));
        }
        Cmd::Pdf(pages) => {
            let Some((v, m)) = with(|a| (a.files[a.slot()].v.clone(), a.pdf_mode)) else { return };
            if m == 4 {
                let take = with(|a| a.pw_mode).unwrap_or(0) == 1;
                if !take && pages.chars().count() < 6 {
                    with(|a| a.jobs[PDF].fail("Troppo corta: usa almeno 6 caratteri, meglio se di più."));
                    return;
                }
                set_text(ui::id("pdf-pw", take as usize), "");
                return start(PDF, move |j| if take { pdf::unlock(j, v, &pages) } else { pdf::protect(j, v, &pages) });
            }
            start(PDF, move |j| match m { 0 => pdf::merge(j, v), 1 => pdf::split(j, v[0].clone(), &pages), 2 => pdf::shrink(j, v), _ => pdf::from_images(j, v) });
        }
        Cmd::Reveal(p) => win::reveal(&p),
        Cmd::OpenFolder(p) => win::open_folder(&p),
        Cmd::CopyFiles(f) => {
            let f: Vec<PathBuf> = f.into_iter().filter(|p| p.exists()).collect();
            let ok = !f.is_empty() && win::copy_files(h, &f);
            overlay::toast(match (ok, f.len()) { (false, _) => "Non riesco a copiare: il file c'è ancora?", (_, 1) => "File copiato: incollalo in una chat o in una cartella", _ => "File copiati: incollali in una chat o in una cartella" }, None);
        }
        Cmd::PickColor => pick(h, Want::Color),
        Cmd::Ocr => pick(h, Want::Text),
        Cmd::OcrFile => if let Some(p) = win::pick_files(h, "Immagini", &media::pattern(&[media::IMAGES]), false).pop() { read_text(ocr::From::File(p), true); },
        Cmd::QrRead => pick(h, Want::Qr),
        Cmd::OpenUrl(u) => win::open_url(&u),
        Cmd::Copy(_) | Cmd::CopyPrivate(_) => {
            let (t, private) = match c { Cmd::CopyPrivate(t) => (t, secret()), Cmd::Copy(t) => (t, false), _ => return };
            let ok = win::copy_text(h, &t, private);
            let short = t.chars().count() <= 40;
            overlay::toast(&if !ok { "Non riesco a copiare: riprova".into() } else if short { format!("Copiato {t}") } else { "Copiato".to_string() }, None);
        }
        Cmd::Pin(w, on) => {
            if !pin::set(HWND(w as *mut _), on) { overlay::toast("Windows non mi lascia toccare questa finestra", None); }
            with(|a| a.wins = pin::list(h));
        }
        Cmd::QrCopy(t) => if let Some(q) = qr::make(&t) {
            let (z, v) = qr::image(&q);
            overlay::toast(if win::copy_image(h, z, z, &v, secret()) { "Codice QR copiato" } else { "Non riesco a copiare: riprova" }, None);
        },
        Cmd::QrSave(t) => if let (Some(q), Some(p)) = (qr::make(&t), win::pick_save(h, "codice-qr", "Immagine PNG", "png")) {
            overlay::toast(&match qr::save(&q, &p) { Ok(()) => { made(QR, vec![p]); "Codice QR salvato".to_string() } Err(e) => format!("Non salvato: {e}") }, None);
        },
        Cmd::PickLockFile => if let Some(p) = win::pick_files(h, "Tutti i file", "*.*", false).pop() { check_lock(p); },
        Cmd::PickLockFolder => if let Some(p) = win::pick_folder(h) { check_lock(p); },
        Cmd::LockAgain => if let Some(Some(p)) = with(|a| a.lock_target.clone()) { check_lock(p); },
        Cmd::CloseHolder(x) => {
            let Some((Some(t), o)) = with(|a| (a.lock_target.clone(), a.holders.clone())) else { return };
            start(LOCK, move |j| lock::close(j, x, t, o));
        }
        Cmd::PickDisk => if let Some(p) = win::pick_folder(h) { exec(h, Cmd::ScanDisk(p)); },
        Cmd::ScanDisk(p) => {
            let Some(o) = with(|a| { *a.scan.lock().unwrap() = None; a.kids = None; a.disk_at = 0; a.picked.clear(); a.ui.scroll_top("big"); a.ui.scroll_top("dirs"); a.scan.clone() }) else { return };
            start(DISK, move |j| disk::scan(j, p, o));
        }
        Cmd::Trash => {
            let v: Vec<PathBuf> = with(|a| a.picked.iter().cloned().collect()).unwrap_or_default();
            let ok = win::recycle(h, &v);
            let gone: Vec<PathBuf> = v.iter().filter(|p| !p.exists()).cloned().collect();
            with(|a| {
                if let Some(s) = a.scan.lock().unwrap().as_mut() { s.forget(&gone); }
                a.kids = None;
                a.picked.retain(|p| !gone.contains(p));
            });
            overlay::toast(&match (ok && gone.len() == v.len(), gone.len()) { (true, 1) => "1 file nel Cestino".to_string(), (true, n) => format!("{n} file nel Cestino"), (_, n) => format!("{n} su {} nel Cestino: gli altri sono in uso o protetti", v.len()) }, None);
        }
        Cmd::Do(p, m) => act(h, p, m),
        Cmd::DropAsk => { with(|a| a.ask = None); }
        Cmd::PickCut => if let Some(p) = win::pick_files(h, "Video e audio", &media::pattern(&[media::VIDEOS, media::AUDIOS]), false).pop() {
            if matches!(media::kind(&p), Some(media::Kind::Video | media::Kind::Audio)) { open_cut(p); } else { with(|a| a.jobs[CUT].fail("Qui vanno solo video e audio.")); }
        },
        // Lo toglie solo dalla schermata: il file resta dov'è
        Cmd::DropCut => {
            play::close();
            with(|a| if !a.jobs[CUT].running() { *a.cut.lock().unwrap() = Default::default(); a.jobs[CUT].clear(); cut::drop_fetched(); });
        }
        Cmd::Cut => {
            let Some(Some((f, from, to, v, exact, keep))) = with(|a| { let d = a.cut.lock().unwrap(); d.file.clone().map(|f| (f, d.from, d.to, d.video, a.cfg.fast_cut == 0, d.keep_in.clone())) }) else { return };
            start(CUT, move |j| match keep { Some(to_dir) => cut::keep_piece(j, f, from, to, to_dir), None => cut::cut(j, f, from, to, v, exact) });
        }
        Cmd::PlayCut => {
            let Some(Some((f, from, to, video, v, s))) = with(|a| { let d = a.cut.lock().unwrap(); d.file.clone().map(|f| {
                // Dal punto cliccato, se ce n'è uno: fino alla fine del pezzo, o del file se è più in là
                let (from, to) = d.cursor.map_or((d.from, d.to), |c| play::span(c, d.from, d.to, d.secs));
                (f, from, to, d.video, a.view, a.ui.s)
            }) }) else { return };
            let px = |v: f32| (v * s).round() as i32;
            let at = video.then(|| RECT { left: px(v.x), top: px(v.y), right: px(v.x + v.w), bottom: px(v.y + v.h) });
            if !play::start(&f, from, to, at, false) { overlay::toast("Windows non sa riprodurre questo file, ma puoi tagliarlo lo stesso", None); }
        }
        Cmd::StopPlay => play::stop(),
        Cmd::OpenFile(p) => win::open_file(&p),
        Cmd::OpenBin => win::open_bin(),
        Cmd::ToPhone(f) => { with(|a| a.ask = Some(Load::Files(f))); act(h, PHONE, 0); }
        Cmd::PickAny => { let f = win::pick_files(h, "Tutti i file", "*.*", true); if !f.is_empty() { with(|a| a.route(Load::Files(f), true)); } }
        Cmd::PasteAny => {
            let f = win::paste_files(h);
            let t = win::paste_text(h).map(|t| t.trim().to_string()).unwrap_or_default();
            if !f.is_empty() { with(|a| a.route(Load::Files(f), true)); }
            else if win::is_url(&t) { with(|a| { a.clip_link = None; a.route(Load::Link(t), true) }); }
            else { overlay::toast("Copia prima un file o un link, poi premi Incolla", None); }
        }
        Cmd::GetParts => start(SETTINGS, |j| { job::need_youtube(j)?; job::need_reader(j)?; Ok((String::new(), vec![])) }),
        Cmd::CheckUpdate => { with(|a| a.jobs[UPDATE].clear()); ask_news(); }
        Cmd::ShowNews => show_news(h),
        Cmd::ShowLook => show_look(h),
        Cmd::ShowFiles => show_files(h),
        // Una foto grande ci mette un attimo ad aprirsi: intanto la finestra resta viva
        Cmd::CopyPhoto(p) => { std::thread::spawn(move || unsafe {
            let d = Box::into_raw(Box::new(std::panic::catch_unwind(|| photo::for_clipboard(&p.path)).ok().flatten()));
            if PostMessageW(Some(HWND(job::MAIN.load(Ordering::Relaxed) as *mut _)), WM_PHOTO, WPARAM(0), LPARAM(d as isize)).is_err() { drop(Box::from_raw(d)); }
        }); }
        Cmd::SavePhotos(v) => {
            let (mut done, mut error) = (vec![], None);
            for p in &v {
                match p.save() {
                    Ok(to) => {
                        with(|a| a.inbox(|i| for x in i.iter_mut() { if matches!(x, phone::Item::Photo(y) if std::sync::Arc::ptr_eq(y, p)) { *x = phone::Item::File(to.clone()); } }));
                        done.push(to);
                    }
                    Err(e) => error = Some(e),
                }
            }
            overlay::toast(&match (error, done.len()) { (Some(e), _) => format!("Non salvata: {e}"), (_, 1) => "Foto salvata in Download".into(), (_, n) => format!("{n} foto salvate in Download") }, None);
            made(PHONE, done);
            // Un aggiornamento poteva star aspettando questo
            job::wake(false, UPDATE);
        }
        Cmd::DropPhoto(p) => {
            with(|a| a.inbox(|i| i.retain(|x| !matches!(x, phone::Item::Photo(y) if std::sync::Arc::ptr_eq(y, &p)))));
            job::wake(false, UPDATE);
        }
        Cmd::Update => start(UPDATE, update::fetch),
        Cmd::StopUpdate => {
            if let Some(Some(p)) = with(|a| { a.jobs[UPDATE].cancel(); a.ready.take() }) { let _ = std::fs::remove_file(p); }
        }
        Cmd::PhoneOn => {
            if with(|a| a.srv.is_some()) == Some(true) { return; }
            let Some((f, acc)) = with(|a| (std::mem::take(&mut a.outbox), a.ui.th)) else { return };
            match phone::start(f.clone(), with(|a| a.code.take()).flatten(), PHONE, acc.acc, acc.on_acc) {
                Ok(s) => { with(|a| { s.st().inbox = std::mem::take(&mut a.arrived); a.srv = Some(s); a.nets = phone::addresses(); a.net = 0; }); }
                Err(e) => { with(|a| a.outbox = f); overlay::toast(&e, None); }
            }
        }
        Cmd::PhoneOff => {
            with(|a| if let Some(s) = a.srv.take() {
                // Spenta da sola per il troppo silenzio: riaccendendola, la pagina già aperta sul telefono torna a funzionare.
                // Fermata apposta: il codice vecchio non vale più.
                a.code = s.stopped().then(|| s.token.clone());
                s.stop();
                let mut t = s.st();
                a.outbox = std::mem::take(&mut t.files);
                a.arrived = std::mem::take(&mut t.inbox);
            });
            // Un aggiornamento poteva star aspettando questo
            job::wake(false, UPDATE);
        }
        Cmd::PhoneAdd => { let f = win::pick_files(h, "Tutti i file", "*.*", true); with(|a| a.share(f)); }
        Cmd::ClearPhone => set_text(ui::id("ph-text", 0), ""),
        Cmd::NextNet => { with(|a| { let old = a.nets.len(); a.nets = phone::addresses(); a.net = if a.nets.len() == old && old > 0 { (a.net + 1) % old } else { 0 }; }); }
        Cmd::DiskBack => {
            with(|a| { *a.scan.lock().unwrap() = None; a.kids = None; a.picked.clear(); a.jobs[DISK].clear(); });
            go(h, DISK);
        }
        Cmd::EmptyBin => { win::empty_bin(h); with(|a| a.disk_sub = 0); go(h, DISK); }
        Cmd::CleanTemp => {
            let f: Vec<PathBuf> = with(|a| a.quick.lock().unwrap().as_ref().map(|q| q.temp.iter().filter(|g| g.on).flat_map(|g| g.files.iter().map(|f| f.0.clone())).collect())).flatten().unwrap_or_default();
            let (z, left) = disk::clean_temp(&f);
            overlay::toast(&if left == 0 { format!("Liberati {}", win::size(z)) } else { format!("Liberati {}. {left} file erano in uso e li ho lasciati", win::size(z)) }, None);
            with(|a| a.disk_sub = 0);
            go(h, DISK);
        }
        Cmd::SendTo(on) => { win::set_send_to(std::env::current_exe().ok().filter(|_| on).as_deref()); with(|a| a.send_to = win::send_to()); }
        Cmd::Record(n) => {
            // Mentre si registra le nostre scorciatoie tacciono, così si possono premere
            with(|a| { a.recording = Some(n); a.key_note.clear(); keys::unregister(h, a.hotkeys.len()); });
            unsafe { let _ = SetFocus(Some(h)); }
        }
        Cmd::ClearKey(n) => { with(|a| a.hotkeys[n].combo = keys::Combo::default()); stop_recording(h, String::new()); save_keys(); }
        Cmd::ResetKeys => {
            with(|a| for (k, d) in a.hotkeys.iter_mut().zip(keys::defaults()) { k.combo = d.combo; });
            stop_recording(h, String::new());
            save_keys();
        }
        // Lo fa un'altra copia di questo file, che chiude questa e apre quella installata
        Cmd::Install => {
            if working() { return overlay::toast("Aspetto che finisca il lavoro in corso, poi riprova", None); }
            let ok = std::env::current_exe().and_then(|e| std::process::Command::new(e).args([setup::INSTALL, setup::NOW]).spawn()).is_ok();
            if !ok { overlay::toast("Windows non mi fa avviare l'installazione", None); }
        }
        Cmd::NoInstall => { with(|a| { a.cfg.stay_portable = true; a.cfg.save(); }); overlay::toast("Va bene. Se cambi idea è in Impostazioni", None); }
        Cmd::Theme => { with(|a| a.cfg.save()); retheme(h); }
        Cmd::Autostart(on) => { win::set_autostart(std::env::current_exe().ok().filter(|_| on).as_deref()); with(|a| a.autostart = win::autostart()); }
        Cmd::Place(p) => if p.is_dir() { win::open_folder(&p) } else { win::reveal(&p) },
        Cmd::DropPlaces(f) => {
            if working() { return overlay::toast("Aspetta che finisca il lavoro in corso, poi riprova", None); }
            let (z, left) = places::drop(&f);
            overlay::toast(&if left == 0 { format!("Liberati {}", win::size(z)) } else { format!("Liberati {}. Il resto è in uso: riprova tra poco", win::size(z)) }, None);
            go(h, SETTINGS);
        }
        Cmd::Quit => {
            float::close(0);
            remember(h);
            unsafe { let _ = ShowWindow(h, SW_HIDE); }
            exec(h, Cmd::PhoneOff);
            if let Some(Some(p)) = with(|a| a.ready.take()) { let _ = std::fs::remove_file(p); }
            play::close();
            // I lavori a metà si fermano e puliscono i loro file prima di uscire
            let jobs: Vec<job::Job> = with(|a| a.jobs.iter().filter(|j| j.running()).cloned().collect()).unwrap_or_default();
            for j in &jobs { j.cancel(); }
            let _ = std::fs::remove_dir_all(phone::waiting_room());
            let from = std::time::Instant::now();
            meanwhile(h, || from.elapsed().as_secs() >= 4 || !jobs.iter().any(|j| j.running()));
            unsafe { let _ = DestroyWindow(h); }
        }
    }
}

/// C'è un lavoro a metà, o il telefono è collegato?
fn working() -> bool { with(|a| a.srv.is_some() || a.jobs.iter().any(|j| j.running())).unwrap_or(true) }

fn secret() -> bool { with(|a| a.cfg.private).unwrap_or(true) }

/// Apre lo strumento scelto con quello che è in attesa già dentro.
fn act(h: HWND, page: usize, mode: usize) {
    let Some(l) = with(|a| a.ask.take()).flatten() else { return };
    let list = match l {
        Load::Link(u) => {
            go(h, page);
            if page == PHONE { exec(h, Cmd::PhoneOn); }
            if page == QR { with(|a| a.qr_mode = 0); }
            if page == YOUTUBE { with(|a| if (a.cfg.yt_audio == TEXT) != (mode == TEXT) { a.cfg.yt_audio = mode; a.jobs[YOUTUBE].clear(); a.cfg.save(); }); }
            // La casella nasce al primo disegno
            input(h, Input::default());
            set_text(match page { YOUTUBE => url_edit(), QR => ui::id("qr-text", 0), _ => ui::id("ph-text", 0) }, &u);
            return refresh(h);
        }
        Load::Files(v) => v,
    };
    match page {
        LOCK => { go(h, LOCK); if let Some(p) = list.into_iter().next() { check_lock(p); } }
        DISK => { go(h, DISK); if let Some(p) = list.into_iter().next() { exec(h, Cmd::ScanDisk(p)); } }
        CUT => { go(h, CUT); if let Some(p) = expand(list).into_iter().next() { open_cut(p); } }
        OCR => { go(h, OCR); if let Some(p) = expand(list).into_iter().next() { read_text(ocr::From::File(p), true); } }
        PHONE => { go(h, PHONE); with(|a| a.share(sendable(list))); exec(h, Cmd::PhoneOn); }
        _ => {
            if page == PDF { with(|a| a.pdf_mode = mode); }
            go(h, page);
            // Un lavoro nuovo parte da un elenco pulito
            with(|a| if !a.jobs[page].running() { let s = a.slot(); a.files[s] = Files::default(); a.add(s, list); });
        }
    }
    refresh(h);
}

fn open_cut(p: PathBuf) {
    let Some((d, false)) = with(|a| (a.cut.clone(), a.jobs[CUT].running())) else { return };
    play::close();
    *d.lock().unwrap() = Default::default();
    if !p.starts_with(cut::fetched_dir()) { cut::drop_fetched(); }
    start(CUT, move |j| { let r = cut::open(j, p, d.clone()); if r.is_err() { *d.lock().unwrap() = Default::default(); } r });
}

/// Avanzamento sull'icona nella barra delle applicazioni.
fn progress(h: HWND, finished: Option<bool>) {
    let now = with(|a| {
        let j = a.jobs.iter().map(|j| j.state()).find(|s| s.running).map(|s| s.progress);
        j.or_else(|| a.srv.as_ref().and_then(|s| s.st().moving.as_ref().map(|m| m.1 as f32 / m.2.max(1) as f32)))
    }).flatten();
    PROGRESS.with(|p| {
        let mut p = p.borrow_mut();
        if p.is_none() {
            if now.is_none() { return; }
            *p = unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok() };
        }
        let Some(t) = p.as_ref() else { return };
        unsafe {
            match now {
                Some(v) if v >= 0.0 => { let _ = t.SetProgressState(h, TBPF_NORMAL); let _ = t.SetProgressValue(h, (v * 1000.0) as u64, 1000); }
                Some(_) => { let _ = t.SetProgressState(h, TBPF_INDETERMINATE); }
                None => { let _ = t.SetProgressState(h, TBPF_NOPROGRESS); }
            }
            // Finito mentre guardavi altro: l'icona lampeggia
            if finished.is_some() && now.is_none() && GetForegroundWindow() != h && IsWindowVisible(h).as_bool() {
                let f = FLASHWINFO { cbSize: std::mem::size_of::<FLASHWINFO>() as u32, hwnd: h, dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 3, dwTimeout: 0 };
                let _ = FlashWindowEx(&f);
            }
        }
    });
}

fn phone_news(h: HWND) {
    let Some(s) = with(|a| a.srv.clone()).flatten() else { return };
    let (news, saved) = { let mut t = s.st(); (std::mem::take(&mut t.news), std::mem::take(&mut t.saved)) };
    for f in saved { made(PHONE, vec![f]); }
    if let Some(n) = news.last() { overlay::toast(n, None); }
    if s.stopped() { exec(h, Cmd::PhoneOff); }
}

fn retheme(h: HWND) {
    if let Some(t) = with(|a| { let t = theme(&a.cfg); if t != a.ui.th { a.ui.snap(); } a.ui.set_theme(t); t }) { paint_frame(h, t); }
    redress(h);
    refresh(h);
}

/// Dopo un cambio di colore: anche l'icona vicino all'orologio, che c'è già.
fn redress(h: HWND) {
    let was = DRESS.with(|d| d.get().0);
    dress(h);
    if DRESS.with(|d| d.get().0) != was { tray(h, NIM_MODIFY); }
}

fn check_lock(p: PathBuf) {
    let Some(o) = with(|a| { *a.holders.lock().unwrap() = None; a.lock_target = Some(p.clone()); a.holders.clone() }) else { return };
    start(LOCK, move |j| lock::find(j, p, o));
}

/// Nasconde la finestra, aspetta che sparisca davvero e fotografa lo schermo.
fn pick(h: HWND, m: Want) {
    if PICKING.with(|p| p.get().is_some()) { return; }
    unsafe {
        let vis = IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool();
        PICKING.with(|p| p.set(Some((m, vis))));
        if vis { let _ = ShowWindow(h, SW_HIDE); }
        SetTimer(Some(h), T_PICK, if vis { 220 } else { 10 }, None);
    }
}

fn picked(p: overlay::Picked) {
    let h = HWND(job::MAIN.load(Ordering::Relaxed) as *mut _);
    let (want, vis) = PICKING.with(|p| p.take()).unwrap_or((Want::Color, false));
    match p {
        overlay::Picked::Color(c) => {
            with(|a| { a.cfg.colors.retain(|&x| x != c); a.cfg.colors.insert(0, c); a.cfg.colors.truncate(12); a.cfg.save(); });
            set_text(color_edit(), "");
            let t = format!("#{c:06X}");
            let ok = win::copy_text(h, &t, false);
            overlay::toast(&if ok { format!("{t} copiato") } else { t }, Some(c));
        }
        overlay::Picked::Area(px, w, ht) if want == Want::Qr => match qr::read(&px, w, ht) {
            Some(t) => {
                win::copy_text(h, &t, secret());
                overlay::toast(&format!("Copiato {}", t.chars().take(48).collect::<String>()), None);
                with(|a| a.qr_read = Some(t));
                if !vis { unseen(QR); }
            }
            None => overlay::toast("Qui non vedo un codice QR. Selezionalo tutto, con un po' di bordo", None),
        },
        overlay::Picked::Area(px, w, ht) => read_text(ocr::From::Screen(px, w, ht), vis),
        overlay::Picked::Nothing => {}
    }
    if vis { show(h); }
}

/// Legge il testo e lo mette negli appunti. `seen`: la finestra è aperta e mostra l'avanzamento.
fn read_text(from: ocr::From, seen: bool) {
    let join = with(|a| a.cfg.join_lines).unwrap_or(false);
    if !seen && !job::has_reader() { overlay::toast("Solo la prima volta: scarico il lettore di testo, 46 MB", None); }
    start(OCR, move |j| {
        let (t, backup) = match (ocr::read(j, &from), &from) {
            (Ok(t), _) => t,
            (Err(e), _) if e == job::CANCELLED => return Err(e),
            // Niente testo ma c'è un QR? Allora serviva quello
            (Err(e), ocr::From::Screen(px, w, h)) => (qr::read(px, *w, *h).ok_or(e)?, false),
            (Err(e), _) => return Err(e),
        };
        ocr::BACKUP.store(backup, Ordering::Relaxed);
        Ok((if join { joined(&t) } else { t }, vec![]))
    });
}

/// Toglie gli a capo di impaginazione e ricuce le parole spezzate col trattino.
fn joined(t: &str) -> String {
    let mut o = String::new();
    for l in t.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let split = o.ends_with('-') && o.chars().rev().nth(1).is_some_and(char::is_alphabetic) && l.chars().next().is_some_and(char::is_lowercase);
        if split { o.pop(); } else if !o.is_empty() { o.push(' '); }
        o += l;
    }
    o
}

/// Il testo letto va subito negli appunti e nella pagina.
fn ocr_done(h: HWND) {
    let Some((j, st)) = with(|a| (a.jobs[OCR].clone(), a.jobs[OCR].state())) else { return };
    let vis = unsafe { IsWindowVisible(h).as_bool() };
    if st.error { if !vis { overlay::toast(&st.text, None); } return; }
    win::copy_text(h, &st.text, secret());
    let n = st.text.split_whitespace().count();
    let msg = if n == 1 { "Copiato: 1 parola".to_string() } else { format!("Copiato: {n} parole") };
    overlay::toast(&msg, None);
    with(|a| a.ocr_ready = true);
    // Un disegno a vuoto crea la casella, se non c'è ancora
    let old = with(|a| std::mem::replace(&mut a.page, OCR));
    input(h, Input::default());
    set_text(ocr_edit(), &st.text);
    if let Some(o) = old { with(|a| a.page = o); }
    j.done(if ocr::BACKUP.load(Ordering::Relaxed) { format!("{msg}. Ha letto il lettore di Windows, meno preciso: l'altro non si è scaricato.") } else { format!("{msg}. Se vuoi, correggi qui sotto.") });
}

/// La trascrizione appena arrivata, o la stessa con e senza minuti, va nella sua casella.
fn show_script(h: HWND) {
    let Some(t) = with(|a| { let mut s = a.script.lock().unwrap(); s.fresh = false; script::text(&s.v, a.cfg.minutes) }).filter(|t| !t.is_empty()) else { return };
    // La casella nasce al primo disegno della pagina
    if with(|a| a.ui.edit_handle(script_edit()).is_none()) == Some(true) {
        let old = with(|a| std::mem::replace(&mut a.page, YOUTUBE));
        draw(h, Input::default());
        if let Some(o) = old { with(|a| a.page = o); }
    }
    set_text(script_edit(), &t);
}

/// Le lingue in cui si può avere la trascrizione, sotto al loro pulsante.
fn lang_menu(h: HWND, a: ui::R) {
    let Some((items, s, th, accent, keys)) = with(|w| {
        w.ui.move_mouse((-1.0, -1.0));
        let items = w.script.lock().unwrap().v.first().map(|v| v.langs.iter().enumerate().map(|(n, l)| {
            float::Item { key: if l.original { "originale".into() } else { String::new() }, ..float::item(n as u32 + 1, l.name(), if n == v.at { icons::CHECK } else { icons::CAPTIONS }) }
        }).collect::<Vec<_>>()).unwrap_or_default();
        (items, w.ui.s, w.ui.th, w.cfg.accent, w.ui.show_focus)
    }) else { return };
    let mut p = POINT { x: (a.x * s) as i32, y: ((a.bottom() + 4.0) * s) as i32 };
    unsafe { let _ = ClientToScreen(h, &mut p); }
    float::menu(h, s, th, accent, items, p, keys, |h, c| {
        let Some(n) = (c as usize).checked_sub(1) else { return };
        let Some(out) = with(|a| a.script.clone()) else { return };
        if out.lock().unwrap().v.first().is_some_and(|v| v.at != n) { start(YOUTUBE, move |j| script::switch(j, n, out)); }
        refresh(h);
    });
}

/// Tasto destro sull'icona vicino all'orologio.
unsafe fn tray_menu(h: HWND) {
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let (mut x, mut y) = (96, 96);
    let _ = GetDpiForMonitor(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut x, &mut y);
    let Some(items) = with(|a| {
        let key = |n: usize| a.hotkeys.get(n).filter(|k| k.ok).map(|k| k.combo.label()).unwrap_or_default();
        [("Apri Multi-Tool", &[][..], keys::OPEN), ("Prendi un colore", icons::PIPETTE, keys::COLOR), ("Testo da schermo", icons::SCAN_TEXT, keys::TEXT), ("Leggi un codice QR", icons::QR_CODE, keys::QR)].iter().enumerate()
            .map(|(n, &(t, i, k))| float::Item { key: key(k), ..float::item(n as u32 + 1, t, i) })
            .chain([float::Item { line: true, ..float::item(9, "Chiudi Multi-Tool", icons::LOG_OUT) }]).collect::<Vec<_>>()
    }) else { return };
    let Some((th, accent)) = with(|a| (a.ui.th, a.cfg.accent)) else { return };
    float::menu(h, x as f32 / 96.0, th, accent, items, p, false, |h, c| match c { 1 => show(h), 2 => pick(h, Want::Color), 3 => pick(h, Want::Text), 4 => pick(h, Want::Qr), 9 => exec(h, Cmd::Quit), _ => {} });
}

/// Tasto destro su uno strumento, sul titolo di una sezione o su un punto vuoto della barra.
/// `keys`: chiesto da tastiera, vale per lo strumento scelto con Tab.
unsafe fn tool_menu(h: HWND, keys: bool) {
    if with(|a| a.simba.is_some()) == Some(true) { return; }
    if with(|a| a.rename.is_some()) == Some(true) { end_rename(true); }
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let found = with(|a| {
        let m = a.ui.mouse();
        let spot = a.spots.iter().find(|s| if keys { matches!(s.0, Thing::Tool(n) if [ui::id("nav", n), ui::id("home-t", n)].contains(&a.ui.focus)) } else { s.1.has(m) }).copied();
        if spot.is_none() && (keys || m.0 >= SIDE || m.0 < 0.0) { return None; }
        let last = a.cfg.order.0.iter().filter(|t| t.on).count() == 1;
        let items = match spot {
            Some((Thing::Section(_), _)) => vec![
                float::item(3, "Rinomina", icons::PENCIL),
                float::Item { on: !a.full(), ..float::item(4, "Nuova sezione", icons::PLUS) },
                float::Item { on: a.cfg.order.1.len() > 1, line: true, ..float::item(5, "Elimina", icons::TRASH_2) },
            ],
            Some((Thing::Tool(n), _)) => {
                let on = a.cfg.order.0.iter().any(|t| t.page == n && t.on);
                vec![if on { float::Item { on: !last, ..float::item(1, "Nascondi", icons::EYE_OFF) } } else { float::item(1, "Mostra", icons::EYE) }, float::item(2, "Personalizza gli strumenti", icons::SLIDERS_HORIZONTAL)]
            }
            None => vec![float::item(2, "Personalizza gli strumenti", icons::SLIDERS_HORIZONTAL)],
        };
        a.marked = spot.map(|s| s.0);
        a.ui.move_mouse((-1.0, -1.0));
        Some((items, spot, a.ui.s, a.ui.th, a.cfg.accent))
    }).flatten();
    let Some((items, spot, s, th, accent)) = found else { return };
    if let Some((_, a)) = spot.filter(|_| keys) {
        p = POINT { x: ((a.x + 24.0) * s) as i32, y: (a.bottom() * s) as i32 };
        let _ = ClientToScreen(h, &mut p);
    }
    refresh(h);
    float::menu(h, s, th, accent, items, p, keys, |h, c| {
        let what = with(|a| a.marked.take()).flatten();
        match (c, what) {
            (1, Some(Thing::Tool(n))) => {
                let on = with(|a| a.cfg.order.0.iter().any(|t| t.page == n && t.on)) == Some(true);
                if with(|a| { let ok = a.cfg.flip_tool(n); if ok { a.before_reset = None; a.cfg.save(); } ok && !a.tidy }) == Some(true) && on { overlay::toast("Nascosto. Per rivederlo: Home, Personalizza", None); }
            }
            (2, _) => { exec(h, Cmd::GoTo(HOME)); with(|a| a.tidy = true); }
            (3 | 4, Some(Thing::Section(k))) => begin_rename(h, k, c == 4),
            (5, Some(Thing::Section(k))) => { with(|a| { a.remove_section(k); a.cfg.save(); }); }
            _ => {}
        }
        refresh(h);
    });
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let xy = || {
        let s = with(|a| a.ui.s).unwrap_or(1.0);
        Some((lp.0 as i16 as f32 / s, (lp.0 >> 16) as i16 as f32 / s))
    };
    match m {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            if r.right > 0 && r.bottom > 0 {
                with(|a| { a.frame(r.right, r.bottom, Input::default()); a.ui.blit(dc); });
                animate(h);
                DRAWN.with(|c| c.set(true));
            }
            let _ = EndPaint(h, &ps);
            // Un codice scritto in una casella diventa un comando qui, senza clic né tasti che lo portino avanti
            if with(|a| !a.cmds.is_empty()) == Some(true) { flush(h); }
        }
        WM_ERASEBKGND => return LRESULT(1),
        // Qui si prende solo nota: il fotogramma lo fa `run`, una volta sola
        WM_MOUSEMOVE => {
            if !TRACKING.with(|t| t.replace(true)) {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
            }
            if let Some(p) = xy() { with(|a| a.ui.move_mouse(p)); }
            MOVED.with(|c| c.set(true));
        }
        // WM_MOUSELEAVE
        0x02A3 => { TRACKING.with(|t| t.set(false)); with(|a| a.ui.move_mouse((-1.0, -1.0))); MOVED.with(|c| c.set(true)); }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => { SetCapture(h); input(h, Input { mouse: xy(), press: true, ..Default::default() }); }
        WM_LBUTTONUP => { let _ = ReleaseCapture(); input(h, Input { mouse: xy(), release: true, ..Default::default() }); }
        WM_RBUTTONUP => tool_menu(h, false),
        // Il tasto Menu della tastiera, o Maiusc+F10
        WM_CONTEXTMENU if lp.0 == -1 => tool_menu(h, true),
        // Un riquadro aperto è parte di questa finestra: la barra del titolo resta accesa
        WM_NCACTIVATE if wp.0 == 0 && float::is_open() => return DefWindowProcW(h, m, WPARAM(1), lp),
        WM_MOUSEWHEEL => input(h, Input { wheel: (wp.0 >> 16) as i16 as f32 / 120.0, ..Default::default() }),
        WM_SETCURSOR if lp.0 as u32 & 0xFFFF == HTCLIENT && HWND(wp.0 as *mut _) == h => {
            let hand = with(|a| a.ui.hand).unwrap_or(false);
            SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).ok());
            return LRESULT(1);
        }
        WM_COMMAND => match (wp.0 >> 16) as u32 {
            EN_CHANGE => refresh(h),
            EN_SETFOCUS => { with(|a| a.ui.edit_got_focus(HWND(lp.0 as *mut _))); refresh(h); }
            _ => {}
        },
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let (b, bg, fg) = ui::EDIT_COLORS.with(|c| c.get());
            let dc = HDC(wp.0 as *mut _);
            SetBkColor(dc, COLORREF(bg));
            SetTextColor(dc, COLORREF(fg));
            return LRESULT(b);
        }
        WM_DROPFILES => {
            let d = HDROP(wp.0 as *mut _);
            let mut v = win::dropped(d);
            DragFinish(d);
            let _ = SetForegroundWindow(h);
            if with(|a| a.page) == Some(LOCK) { if let Some(p) = v.pop() { check_lock(p); } } else { with(|a| a.route(Load::Files(v), false)); flush(h); }
            refresh(h);
        }
        WM_COPYDATA => {
            let d = &*(lp.0 as *const COPYDATASTRUCT);
            if d.dwData == 0x4D54 && !d.lpData.is_null() {
                let b = std::slice::from_raw_parts(d.lpData as *const u16, d.cbData as usize / 2);
                let v = b.split(|&c| c == 0).filter(|s| !s.is_empty()).map(|s| PathBuf::from(win::from_wide(s))).collect();
                back(h);
                with(|a| a.route(Load::Files(v), true));
                show(h);
                return LRESULT(1);
            }
        }
        WM_GETMINMAXINFO => {
            let s = crate::ui::scale_of(h);
            let i = &mut *(lp.0 as *mut MINMAXINFO);
            i.ptMinTrackSize = POINT { x: (900.0 * s) as i32, y: (640.0 * s) as i32 };
        }
        // Il video in riproduzione ha un posto fisso: se la finestra cambia si ferma
        WM_SIZE => {
            // Il video segue la finestra; ridotta a icona, si ferma
            let seen = with(|a| a.yt.as_mut().map(|v| if wp.0 == SIZE_MINIMIZED as usize { play::stop(); v.lost(); } else { v.again(); })).flatten().is_some();
            if !seen && play::on() { play::stop(); }
            refresh(h);
        }
        WM_DPICHANGED => {
            with(|a| a.dpi = (wp.0 & 0xFFFF) as f32 / 96.0);
            let r = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        // Il PC si è svegliato: si riguarda fra un minuto, il tempo di ritrovare la rete
        WM_POWERBROADCAST => {
            if wp.0 as u32 == PBT_APMRESUMEAUTOMATIC { WATCH.with(|w| { let mut v = w.get(); v.woke(); w.set(v); }); SetTimer(Some(h), T_WATCH, 60_000, None); }
            return LRESULT(1);
        }
        WM_SETTINGCHANGE => { with(|a| a.ui.motion = ui::motion()); retheme(h); }
        play::WM_PLAY_AT => play::moved(wp.0, lp.0),
        play::WM_PLAY_END => {
            if lp.0 == 1 { if with(|a| a.yt.is_some()) == Some(true) { play::failed(); video_failed(); } else if play::failed() { overlay::toast("Windows non sa riprodurre questo file, ma puoi tagliarlo lo stesso", None); } } else if play::current(wp.0) { if with(|a| a.yt.is_some()) == Some(true) { play::done(); } else {
                // Finito il pezzo si resta lì, non dove si era partiti
                with(|a| a.cut.lock().unwrap().cursor = Some(play::end()));
                play::stop();
            } }
            refresh(h);
        }
        WM_ACTIVATE => {
            if wp.0 & 0xFFFF == 0 && with(|a| a.recording.is_some()) == Some(true) { stop_recording(h, String::new()); }
            if wp.0 & 0xFFFF != 0 && with(|a| a.page) == Some(PIN) { with(|a| a.wins = pin::list(h)); refresh(h); }
            return DefWindowProcW(h, m, wp, lp);
        }
        WM_HOTKEY => match wp.0 {
            1 => if GetForegroundWindow() == h { hide(h) } else { show(h) },
            2 => pick(h, Want::Color),
            3 => pick(h, Want::Text),
            4 => {
                let t = match pin::toggle_front() {
                    Some((t, on)) => { let t: String = t.chars().take(40).collect(); if on { format!("In primo piano: {t}") } else { format!("Non più in primo piano: {t}") } }
                    None => "Questa finestra non si può bloccare".into(),
                };
                overlay::toast(&t, None);
            }
            5 => pick(h, Want::Qr),
            n => if let Some(p) = keys::page(n - 1) { back(h); with(|a| { a.page = p; a.ask = None; }); show(h); },
        },
        WM_TIMER => match wp.0 {
            T_BORN => {
                let _ = KillTimer(Some(h), T_BORN);
                update::started();
                update::tidy(true);
            }
            // Un passo di animazione: il disegno decide se ne serve un altro
            T_ANIM => { let _ = KillTimer(Some(h), T_ANIM); flush(h); }
            // Partita da un po': via i resti delle versioni vecchie, una volta sola per versione
            T_SWEEP => {
                let _ = KillTimer(Some(h), T_SWEEP);
                let dirs = with(|a| [a.cfg.folder(), win::downloads()]).unwrap_or_default();
                // I file più nuovi dell'avvio sono di un lavoro di adesso
                let before = std::time::SystemTime::now() - with(|a| a.born.elapsed()).unwrap_or_default() - std::time::Duration::from_secs(5);
                std::thread::spawn(move || { let z = places::sweep(&dirs, before); let _ = PostMessageW(Some(HWND(job::MAIN.load(Ordering::Relaxed) as *mut _)), WM_SWEPT, WPARAM(z as usize), LPARAM(0)); });
            }
            T_WATCH => watch(h),
            T_PICK => {
                let _ = KillTimer(Some(h), T_PICK);
                let _ = PostMessageW(Some(h), WM_PICK, WPARAM(0), LPARAM(0));
            }
            T_FORGET => { let _ = KillTimer(Some(h), T_FORGET); if !IsWindowVisible(h).as_bool() { forget(h); SetTimer(Some(h), T_TRIM, 2500, None); } }
            T_TRIM => {
                // Ferma vicino all'orologio: restituisce a Windows la memoria che non usa
                let _ = KillTimer(Some(h), T_TRIM);
                let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
            }
            _ => {}
        },
        WM_SWEPT => {
            with(|a| { a.cfg.swept = update::MINE.into(); a.cfg.save(); });
            if wp.0 > 0 {
                overlay::toast(&format!("Tolti i resti delle versioni vecchie: liberati {}", win::size(wp.0 as u64)), None);
                if with(|a| a.page) == Some(SETTINGS) { go(h, SETTINGS); }
            }
        }
        WM_PHOTO => {
            let d = *Box::from_raw(lp.0 as *mut Option<Vec<u8>>);
            overlay::toast(if d.is_some_and(|d| win::copy_dib(h, &d, secret())) { "Foto copiata: incollala dove vuoi" } else { "Non riesco a copiarla: prova a salvarla" }, None);
        }
        WM_PICK => if let Some((w, _)) = PICKING.with(|p| p.get()) { overlay::open(if w == Want::Color { overlay::Mode::Color } else { overlay::Mode::Area }, picked); },
        job::WM_JOB => {
            if lp.0 as usize == PHONE { phone_news(h); }
            if lp.0 as usize == UPDATE {
                if wp.0 == 0 { news_came(h); }
                // Scaricata e controllata
                else { with(|a| { let s = a.jobs[UPDATE].state(); if !s.error { if let Some(f) = s.files.first() { a.ready = Some(f.clone()); a.jobs[UPDATE].clear(); } } }); }
            }
            if wp.0 == 1 {
                let id = lp.0 as usize;
                if !IsWindowVisible(h).as_bool() { unseen(id); }
                if [YOUTUBE, CONVERT, COMPRESS, PDF, CUT].contains(&id) { if let Some(f) = with(|a| a.jobs[id].state().files) { made(id, f); } }
                if id == SETTINGS && with(|a| a.page) == Some(SETTINGS) { go(h, SETTINGS); }
                if id == YOUTUBE && with(|a| a.script.lock().unwrap().fresh) == Some(true) { show_script(h); }
                if id == OCR { ocr_done(h); } else if !IsWindowVisible(h).as_bool() && [YOUTUBE, CONVERT, COMPRESS, PDF, CUT].contains(&id) {
                    // Finito mentre la finestra era chiusa: un avviso basta
                    if let Some(s) = with(|a| a.jobs[id].state()) { if s.text != job::CANCELLED && !s.text.is_empty() { overlay::toast(&s.text, None); } }
                }
            }
            if wp.0 == 1 || with(|a| a.srv.is_none()) == Some(true) { install(h); }
            float::refresh();
            progress(h, (wp.0 == 1).then_some(true));
            refresh(h);
        }
        WM_TRAY => match lp.0 as u32 & 0xFFFF {
            WM_LBUTTONUP => show(h),
            WM_RBUTTONUP | WM_CONTEXTMENU => tray_menu(h),
            _ => {}
        },
        WM_SHOW_ME => show(h),
        // Chi installa o disinstalla chiede il posto. Si risponde subito, e si esce dopo
        setup::WM_LEAVE => {
            if wp.0 == 1 { exec(h, Cmd::Quit); return LRESULT(0); }
            if working() { return LRESULT(setup::BUSY); }
            let _ = PostMessageW(Some(h), setup::WM_LEAVE, WPARAM(1), LPARAM(0));
            return LRESULT(setup::LEAVING);
        }
        // Windows si sta spegnendo: salva e lascia fare
        WM_ENDSESSION if wp.0 != 0 => { let _ = std::fs::remove_dir_all(phone::waiting_room()); remember(h); }
        WM_CLOSE => hide(h),
        WM_DESTROY => {
            tray(h, NIM_DELETE);
            // I programmi lanciati si chiudono da soli insieme a noi
            PostQuitMessage(0);
        }
        _ if m == TASKBAR.with(|t| t.get()) && m != 0 => tray(h, NIM_ADD),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}
