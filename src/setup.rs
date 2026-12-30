//! Installa e disinstalla Multi-Tool: una finestrella con un pulsante solo.
//!
//! L'installer è questo stesso programma con un altro nome: "Multi-Tool-Installa.exe". Si copia in una cartella
//! dell'utente, quindi non servono permessi, e mette le voci nel menu Start e in App installate. Le impostazioni e i
//! componenti stanno già altrove (`win::local_data`), perciò chi usava il file da solo ritrova tutto.
use crate::icons as ic;
use crate::job;
use crate::pages::Config;
use crate::places;
use crate::ui::*;
use crate::update;
use crate::win;
use std::cell::RefCell;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const INSTALL: &str = "--installa";
const REMOVE: &str = "--disinstalla";
/// Senza aspettare il clic: l'ha già fatto nel programma
pub const NOW: &str = "--subito";
/// Disinstallando, via anche impostazioni e componenti
const ALL: &str = "--tutto";
/// Senza finestra
const QUIET: &str = "--zitto";
/// Primo argomento della copia appena installata
pub const DONE: &str = "--installato";

/// Chiede al programma acceso di chiudersi. Le versioni fino alla 1.4.4 non la conoscono e rispondono 0.
pub const WM_LEAVE: u32 = WM_APP + 7;
pub const LEAVING: isize = 1;
pub const BUSY: isize = 2;

#[derive(Clone, Copy, PartialEq)]
enum What { Install, Remove }
#[derive(Clone, Copy)]
pub struct Order { what: What, now: bool, quiet: bool, all: bool }

/// Questa copia deve installare o disinstallare? Altrimenti è il programma normale.
pub fn asked() -> Option<Order> {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    let what = match args.first().map(String::as_str) {
        Some(INSTALL) => What::Install,
        Some(REMOVE) => What::Remove,
        _ if std::env::current_exe().is_ok_and(|e| is_installer(&e)) => What::Install,
        _ => return None,
    };
    Some(Order { what, now: has(NOW), quiet: has(QUIET), all: has(ALL) })
}

/// Vale anche "Multi-Tool-Installa (1).exe", come lo chiama il browser la seconda volta.
fn is_installer(exe: &Path) -> bool { win::stem(exe).to_lowercase().starts_with("multi-tool-installa") }

fn home() -> PathBuf { win::local_data().with_file_name("Programs").join("Multi-Tool") }
pub fn target() -> PathBuf { home().join("Multi-Tool.exe") }

/// Questa è la copia installata?
pub fn settled() -> bool {
    let real = |p: PathBuf| std::fs::canonicalize(p).ok();
    matches!((std::env::current_exe().ok().and_then(real), real(target())), (Some(a), Some(b)) if a == b)
}

/// Gira da un file qualsiasi, e su questo PC non è installato.
pub fn loose() -> bool { !crate::ident::BETA && !target().exists() }

/// All'avvio la copia installata rimette in pari la voce in App installate: dopo un aggiornamento cambiano numero e peso.
pub fn keep_entry() { if !crate::ident::BETA && settled() { std::thread::spawn(|| { entry(); }); } }

fn entry() -> bool {
    let exe = target();
    let size = std::fs::metadata(&exe).map_or(0, |m| m.len()) + places::weight(&job::tools_dir());
    win::set_entry(&exe, update::MINE, size, REMOVE, QUIET)
}

// ---------- Il lavoro ----------

type Done = Result<(), String>;

/// Fa uscire il programma, se è acceso. Dopo, il suo posto di istanza unica è libero.
fn make_room() -> Done {
    let name = w!("Local\\Multi-Tool-unica-istanza");
    let on = || unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, name).map(|m| { let _ = CloseHandle(m); }).is_ok() };
    if !on() { return Ok(()); }
    unsafe {
        if let Ok(h) = FindWindowW(w!("MultiTool"), None) {
            let mut said = 0usize;
            SendMessageTimeoutW(h, WM_LEAVE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 3000, Some(&mut said));
            match said as isize {
                BUSY => return Err("Multi-Tool sta finendo un lavoro. Aspetta che abbia finito e riprova.".into()),
                LEAVING => {}
                // Una versione vecchia: prima ricorda dov'è la finestra, poi esce
                _ => {
                    SendMessageTimeoutW(h, WM_ENDSESSION, WPARAM(1), LPARAM(0), SMTO_ABORTIFHUNG, 3000, None);
                    let _ = PostMessageW(Some(h), WM_DESTROY, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
    let t = Instant::now();
    while on() {
        if t.elapsed() > Duration::from_secs(12) { return Err("Multi-Tool è aperto e non si chiude. Chiudilo dall'icona vicino all'orologio e riprova.".into()); }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// Un file appena lasciato da un altro programma può restare occupato ancora un attimo.
fn insist<T>(f: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    let t = Instant::now();
    loop {
        match f() { Err(_) if t.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(100)), r => return r }
    }
}

/// C'è già una copia uguale o più nuova: basta aprirla.
fn already() -> bool {
    let exe = target();
    if !exe.exists() { return false; }
    let same = || matches!((std::env::current_exe().and_then(|e| win::sha256(&e)), win::sha256(&exe)), (Ok(a), Ok(b)) if a == b);
    win::entry_version().is_some_and(|v| update::newer(&v)) || same()
}

fn install() -> Done {
    if already() { return Ok(()); }
    make_room()?;
    let to = target();
    let bad = |e: std::io::Error| format!("Non riesco a scrivere in {}: {e}", home().display());
    std::fs::create_dir_all(home()).map_err(bad)?;
    // Prima si scrive accanto, poi si scambia: se qualcosa va storto resta quella che c'era
    let (new, old) = (update::beside(&to, "nuovo"), update::beside(&to, "vecchio"));
    let me = std::env::current_exe().and_then(std::fs::read).map_err(|e| format!("Non riesco a leggere questo file: {e}"))?;
    std::fs::write(&new, me).map_err(bad)?;
    let _ = std::fs::remove_file(&old);
    let before = to.exists();
    if before { insist(|| std::fs::rename(&to, &old)).map_err(bad)?; }
    if let Err(e) = insist(|| std::fs::rename(&new, &to)) {
        if before { let _ = std::fs::rename(&old, &to); }
        let _ = std::fs::remove_file(&new);
        return Err(bad(e));
    }
    let _ = std::fs::remove_file(&old);
    if !win::set_start(Some(&to)) { return Err("Il programma è al suo posto, ma Windows non mi fa aggiungere la voce nel menu Start.".into()); }
    if !entry() { return Err("Il programma è al suo posto, ma Windows non mi fa aggiungerlo alle app installate.".into()); }
    // Chi li aveva accesi li ritrova, ma dal posto nuovo
    if win::autostart() { win::set_autostart(Some(&to)); }
    if win::send_to() { win::set_send_to(Some(&to)); }
    light_again(&to);
    Ok(())
}

/// Nelle impostazioni lasciate da una disinstallazione: i due interruttori che stanno in Windows e non nel file
const AGAIN: &str = "riaccendi=";
fn settings() -> PathBuf { win::local_data().join("impostazioni.txt") }

fn note_lights() {
    let on: Vec<&str> = [(win::autostart(), "windows"), (win::send_to(), "invia")].iter().filter(|x| x.0).map(|x| x.1).collect();
    if on.is_empty() { return; }
    let t = std::fs::read_to_string(settings()).unwrap_or_default();
    let _ = std::fs::write(settings(), format!("{}{AGAIN}{}\n", without_lights(&t).0, on.join(",")));
}

/// Chi reinstalla ritrova accesi quelli che aveva. Vale una volta sola.
fn light_again(exe: &Path) {
    let (rest, on) = without_lights(&std::fs::read_to_string(settings()).unwrap_or_default());
    let Some(on) = on else { return };
    if on.contains("windows") { win::set_autostart(Some(exe)); }
    if on.contains("invia") { win::set_send_to(Some(exe)); }
    let _ = std::fs::write(settings(), rest);
}

fn without_lights(t: &str) -> (String, Option<String>) {
    (t.lines().filter(|l| !l.starts_with(AGAIN)).map(|l| format!("{l}\n")).collect(), t.lines().find_map(|l| l.strip_prefix(AGAIN)).map(String::from))
}

/// `all`: anche impostazioni e componenti. Altrimenti restano dove sono, per la prossima volta.
fn remove(all: bool) -> Done {
    make_room()?;
    let data = win::local_data();
    // Senza LOCALAPPDATA il percorso sarebbe a metà: meglio non cancellare niente
    if !data.is_absolute() { return Err("Windows non mi dice dove sono i dati di Multi-Tool.".into()); }
    if all { for p in crate::places::all(&[]).iter().filter(|p| p.group == crate::places::Group::Leftovers) { crate::places::drop(&p.files); } }
    if !all { note_lights(); }
    else if data.exists() { insist(|| std::fs::remove_dir_all(&data)).map_err(|e| format!("Non riesco a togliere {}: {e}", data.display()))?; }
    win::set_autostart(None);
    win::set_send_to(None);
    win::set_start(None);
    win::drop_entry();
    for x in update::LEFT { let _ = std::fs::remove_file(update::beside(&target(), x)); }
    Ok(())
}

/// Un programma non può cancellare sé stesso: lo fa Windows appena questo si è chiuso.
fn vanish() {
    const NO_WINDOW: u32 = 0x0800_0000;
    // Si parte dalla cartella che la contiene, così nel comando non c'è nessun percorso. Va via solo se resta vuota
    let _ = Command::new(win::windows_dir().join("System32\\cmd.exe")).current_dir(win::local_data().with_file_name("Programs")).creation_flags(NO_WINDOW)
        .raw_arg("/d /c \"for /l %i in (1,1,60) do (del /f /q Multi-Tool\\Multi-Tool.exe 2>nul & if exist Multi-Tool\\Multi-Tool.exe (ping -n 2 127.0.0.1 >nul) else (rd Multi-Tool & exit))\"").spawn();
}

fn launch() -> bool {
    match Command::new(target()).arg(DONE).spawn() {
        Ok(c) => { unsafe { let _ = AllowSetForegroundWindow(c.id()); } true }
        Err(_) => false,
    }
}

// ---------- La finestrella ----------

/// Spazio intorno per l'ombra
const M: f32 = 30.0;
const W: f32 = 400.0;
/// Quello che disinstalla è più alto: c'è una scelta da fare
fn tall(what: What) -> f32 { if what == What::Install { 372.0 } else { 478.0 } }
const PAD: f32 = 32.0;

enum Step { Ask, Work(Instant), Good(Instant), Bad(String) }

struct Panel {
    hwnd: HWND, ui: Ui, what: What, step: Step, born: Instant,
    /// Quando il lavoro finisce lascia qui com'è andata
    out: Arc<Mutex<Option<Done>>>,
    logo: HICON, logo_px: i32, accent: Color,
    /// Basta aprire quella che c'è
    ready: bool,
    size: u64,
    /// Disinstallando, via anche impostazioni e componenti
    all: bool,
    /// Il passo che si vedeva nell'ultimo fotogramma
    was: std::mem::Discriminant<Step>,
}

thread_local!(static BOX: RefCell<Option<Panel>> = const { RefCell::new(None) });

/// Fa quello che è stato chiesto. Ritorna il codice di uscita.
pub fn serve(o: Order) -> i32 {
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    if o.quiet {
        let r = if o.what == What::Install { install() } else { remove(o.all) };
        if o.what == What::Remove && r.is_ok() { vanish(); }
        return r.is_err() as i32;
    }
    unsafe { window(o) }
}

unsafe fn window(o: Order) -> i32 {
    // Due clic di troppo aprono la stessa finestrella, non due
    let _only = CreateMutexW(None, false, w!("Local\\Multi-Tool-installa"));
    if GetLastError() == ERROR_ALREADY_EXISTS {
        if let Ok(h) = FindWindowW(w!("MultiToolSetup"), None) { let _ = SetForegroundWindow(h); }
        return 0;
    }
    let cfg = Config::load();
    let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("MultiToolSetup"), hIcon: win::logo(64, cfg.accent), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
    RegisterClassW(&wc);
    // Al centro dello schermo dove sta il mouse
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let screen = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
    let (mut dx, mut dy) = (96, 96);
    let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(screen, &mut mi);
    let s = dx as f32 / 96.0;
    let q = mi.rcWork;
    let (w, h) = pixels(s, o.what);
    let title = if o.what == What::Install { w!("Installa Multi-Tool") } else { w!("Disinstalla Multi-Tool") };
    let Ok(hwnd) = CreateWindowExW(WS_EX_LAYERED | WS_EX_APPWINDOW, w!("MultiToolSetup"), title, WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX, (q.left + q.right - w) / 2, (q.top + q.bottom - h) / 2, w, h, None, None, Some(inst), None) else { return 1 };
    let th = theme(match cfg.theme { 1 => false, 2 => true, _ => win::system_is_dark() }, cfg.accent, cfg.tinted);
    let mut ui = Ui::bare(hwnd, s, th);
    // Invio preme subito il pulsante
    ui.focus = id("setup", 0);
    let size = if o.what == What::Install { std::env::current_exe().and_then(std::fs::metadata).map_or(0, |m| m.len()) } else { places::weight(&win::local_data()) };
    let ready = o.what == What::Install && already();
    BOX.with(|b| *b.borrow_mut() = Some(Panel { hwnd, ui, what: o.what, step: Step::Ask, born: Instant::now(), out: Default::default(), logo: HICON::default(), logo_px: 0, accent: cfg.accent, ready, size, all: o.all, was: std::mem::discriminant(&Step::Ask) }));
    if o.now { with(|b| b.go()); }
    render(Input::default());
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    let good = with(|b| matches!(b.step, Step::Good(_))) == Some(true);
    if o.what == What::Remove && good { vanish(); }
    0
}

fn pixels(s: f32, what: What) -> (i32, i32) { (((W + 2.0 * M) * s).round() as i32, ((tall(what) + 2.0 * M) * s).round() as i32) }

fn with<T>(f: impl FnOnce(&mut Panel) -> T) -> Option<T> { BOX.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f))) }

fn render(i: Input) {
    if with(|b| b.frame(i)) == Some(true) { leave(); }
}

/// Svanisce, poi il programma finisce.
fn leave() {
    if let Some(h) = with(|b| b.hwnd).filter(|_| motion()) {
        for n in (0..7).rev() { veil_window(h, None, n as f32 / 7.0); std::thread::sleep(Duration::from_millis(15)); }
    }
    unsafe { PostQuitMessage(0); }
}

impl Panel {
    fn go(&mut self) {
        self.step = Step::Work(Instant::now());
        *self.out.lock().unwrap() = None;
        let (out, what, all) = (self.out.clone(), self.what, self.all);
        std::thread::spawn(move || {
            // I collegamenti si creano con COM, che va acceso in ogni filo
            unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
            let r = if what == What::Install { install() } else { remove(all) };
            *out.lock().unwrap() = Some(r);
        });
    }

    /// Il lavoro dura meno di un secondo: la barra lo accompagna senza essere un lampo.
    fn news(&mut self) {
        let Step::Work(t) = self.step else { return };
        if t.elapsed().as_millis() < 900 { return; }
        let Some(r) = self.out.lock().unwrap().take() else { return };
        self.step = match r { Ok(()) => Step::Good(Instant::now()), Err(e) => Step::Bad(e) };
    }

    /// Disegna e mostra. true: si chiude.
    fn frame(&mut self, i: Input) -> bool {
        self.news();
        let s = self.ui.s;
        let h = tall(self.what);
        let (pw, ph) = pixels(s, self.what);
        // Da un passo all'altro il vecchio sfuma nel nuovo
        let step = std::mem::discriminant(&self.step);
        if step != self.was { self.ui.snap(); self.ui.melt(200.0); self.was = step; }
        self.ui.begin(pw, ph, i);
        let a = r(M, M, W, h);
        let th = self.ui.th;
        self.ui.fill(r(0.0, 0.0, W + 2.0 * M, h + 2.0 * M), th.line);
        self.ui.round(a, 16.0, Some(th.bg), Some((th.line, 1.0)));
        let end = self.draw(a);
        self.ui.dissolve(r(a.x + 1.0, a.y + 17.0, W - 2.0, h - 34.0));
        self.ui.end();
        self.ui.cut_out(a, 16.0, M);
        let e = self.ui.since(self.born, 0.0, 200.0);
        unsafe {
            lay(self.hwnd, &mut self.ui, None, e);
            let wait = match self.step { _ if self.ui.busy => 15, Step::Work(_) | Step::Good(_) => 50, _ => 60_000 };
            SetTimer(Some(self.hwnd), 1, wait, None);
        }
        end
    }

    fn draw(&mut self, a: R) -> bool {
        let th = self.ui.th;
        let (x, w, cx) = (a.x + PAD, a.w - 2.0 * PAD, a.x + a.w / 2.0);
        let work = matches!(self.step, Step::Work(_));
        let new = self.what == What::Install;

        // Il logo, con due onde che si allargano mentre lavora
        const Z: f32 = 88.0;
        let cy = a.y + 52.0 + Z / 2.0;
        let k = self.ui.anim(id("onde", 0), work as u8 as f32, 260.0);
        if k > 0.01 {
            let t = self.ui.clock(self.born);
            for n in [0.0, 0.5] {
                let v = (t / 1.8 + n).fract();
                let q = Z / 2.0 - 6.0 + 34.0 * v;
                self.ui.fade(k * 0.26 * (1.0 - v));
                self.ui.round(r(cx - q, cy - q, 2.0 * q, 2.0 * q), q, Some(th.acc), None);
            }
            self.ui.fade(1.0);
        }
        let px = (Z * self.ui.s).round() as i32;
        if self.logo_px != px { win::free_icon(std::mem::replace(&mut self.logo, win::logo(px, self.accent))); self.logo_px = px; }
        self.ui.app_icon(cx - Z / 2.0, cy - Z / 2.0, Z, self.logo);
        // Finito: la spunta compare sull'angolo del logo
        if let Step::Good(t) = self.step {
            let e = self.ui.since(t, 0.0, 260.0);
            let q = 17.0 * e;
            let (bx, by) = (cx + Z / 2.0 - 6.0, cy + Z / 2.0 - 8.0);
            self.ui.round(r(bx - q - 3.0, by - q - 3.0, 2.0 * q + 6.0, 2.0 * q + 6.0), 20.0, Some(th.bg), None);
            self.ui.round(r(bx - q, by - q, 2.0 * q, 2.0 * q), q, Some(0x1F7A4A), None);
            let e = self.ui.since(t, 140.0, 380.0);
            if e > 0.0 { self.ui.icon_drawn(ic::CHECK, bx - 9.0, by - 9.0, 18.0, 0xFFFFFF, e); }
        }

        let good = matches!(self.step, Step::Good(_));
        let title = match (good, new) { (true, true) => "Installato", (false, true) => "Multi-Tool", (false, false) if work => "Multi-Tool", (false, false) => "Disinstallare Multi-Tool?", (true, false) => "Multi-Tool non c'è più" };
        self.ui.text(r(x, a.y + 160.0, w, 34.0), title, 24.0, 600, th.text, Align::Center);
        let top = a.y + 198.0;
        let foot = a.bottom() - PAD - 46.0;
        let mut end = false;
        if !work && self.ui.icon_button(id("setup", 9), r(a.right() - 44.0, a.y + 12.0, 32.0, 32.0), ic::X, true) { end = true; }
        match &self.step {
            Step::Ask if new => {
                self.ui.text(r(x, top, w, 22.0), "I tuoi strumenti, sempre a portata di mano", 14.0, 400, th.muted, Align::Center);
                let (t, icon, note) = if self.ready { ("Apri", None, "È già installato su questo PC".to_string()) } else { ("Installa", Some(ic::DOWNLOAD), format!("Versione {}. Occupa {}", update::MINE, win::size(self.size))) };
                self.ui.text(r(x, foot - 34.0, w, 20.0), &note, 12.5, 400, th.muted, Align::Center);
                if self.ui.primary(id("setup", 0), r(x, foot, w, 46.0), t, icon, true) { if self.ready { return self.open(); } self.go(); }
            }
            Step::Ask => {
                let all = [("Tieni impostazioni e componenti", "Se la reinstalli ritrovi tutto com'era".to_string()), ("Elimina tutto", format!("Via anche impostazioni e componenti: {}", win::size(self.size)))];
                for (n, (t, sub)) in all.iter().enumerate() {
                    if self.pick(id("scelta", n), r(x, top + 8.0 + n as f32 * 66.0, w, 58.0), t, sub, self.all == (n == 1)) { self.all = n == 1; }
                }
                self.ui.text(r(x, foot - 34.0, w, 20.0), "I file che hai creato restano dove sono", 12.5, 400, th.muted, Align::Center);
                let half = (w - 10.0) / 2.0;
                if self.ui.button(id("setup", 1), r(x, foot, half, 46.0), "Annulla", None) { end = true; }
                if self.ui.primary(id("setup", 0), r(x + half + 10.0, foot, half, 46.0), "Disinstalla", Some(ic::TRASH_2), true) { self.go(); }
            }
            Step::Work(t) => {
                let t = *t;
                self.ui.text(r(x, top, w, 22.0), if new { "Lo metto al suo posto..." } else if self.all { "Tolgo tutto..." } else { "Tolgo il programma..." }, 14.0, 400, th.muted, Align::Center);
                // Arriva quasi in fondo in un secondo, e lì aspetta
                let v = 0.92 * self.ui.since(t, 0.0, 1100.0);
                self.ui.progress(r(x, foot + 20.0, w, 6.0), v);
            }
            Step::Good(t) => {
                let t = *t;
                self.ui.text(r(x, top, w, 22.0), if new { "Lo trovi nel menu Start" } else if self.all { "I tuoi file sono rimasti dov'erano" } else { "Impostazioni e componenti ti aspettano qui" }, 14.0, 400, th.muted, Align::Center);
                if new {
                    self.ui.progress(r(x, foot + 20.0, w, 6.0), 1.0);
                    if t.elapsed().as_millis() > 1300 { return self.open(); }
                } else if self.ui.primary(id("setup", 0), r(x, foot, w, 46.0), "Chiudi", None, true) { end = true; }
            }
            Step::Bad(e) => {
                let e = e.clone();
                self.middle(r(x, top, w, foot - top - 6.0), &e, th.err);
                if self.ui.primary(id("setup", 0), r(x, foot, w, 46.0), "Riprova", None, true) { self.go(); }
            }
        }
        end
    }

    fn open(&mut self) -> bool {
        // Chi ha tolto per sbaglio la voce dal menu Start la ritrova
        if self.ready { win::set_start(Some(&target())); }
        if launch() { return true; }
        self.step = Step::Bad("È installato, ma Windows non me lo fa aprire. Provalo dal menu Start.".into());
        false
    }

    /// Una delle due strade, col suo pallino.
    fn pick(&mut self, i: u32, a: R, t: &str, sub: &str, on: bool) -> bool {
        let th = self.ui.th;
        let (over, down, click) = self.ui.hit(i, a);
        let (h, p, k) = (self.ui.hover(i, over), self.ui.press(i, down), self.ui.anim(i ^ 0x66, on as u32 as f32, 170.0));
        self.ui.round(a, 10.0, Some(mix(mix(th.card, th.hover, h * 0.6 + p * 0.4), th.acc_soft, k)), Some((mix(th.line, th.acc_text, k), 1.0)));
        let (cx, cy) = (a.x + 25.0, a.y + a.h / 2.0);
        self.ui.round(r(cx - 9.0, cy - 9.0, 18.0, 18.0), 9.0, Some(mix(th.card, th.acc, k)), Some((mix(th.muted, th.acc, k), 1.0)));
        let q = 4.0 * k;
        if q > 0.3 { self.ui.round(r(cx - q, cy - q, 2.0 * q, 2.0 * q), q, Some(th.on_acc), None); }
        self.ui.text(r(a.x + 48.0, a.y + 9.0, a.w - 58.0, 21.0), t, 14.0, 600, th.text, Align::Left);
        self.ui.text(r(a.x + 48.0, a.y + 30.0, a.w - 58.0, 18.0), sub, 12.5, 400, th.muted, Align::Left);
        self.ui.outline(i, a, 10.0);
        click
    }

    /// Qualche riga al centro, andando a capo da sola.
    fn middle(&mut self, a: R, t: &str, c: Color) {
        let mut lines = vec![];
        for t in t.lines() {
            let mut line = String::new();
            for p in t.split_whitespace() {
                let longer = if line.is_empty() { p.to_string() } else { format!("{line} {p}") };
                if !line.is_empty() && self.ui.width(&longer, 14.0, 400) > a.w { lines.push(std::mem::replace(&mut line, p.to_string())); } else { line = longer; }
            }
            lines.push(line);
        }
        for (n, l) in lines.iter().enumerate() {
            let y = a.y + n as f32 * 20.0;
            if y + 20.0 <= a.bottom() { self.ui.text(r(a.x, y, a.w, 20.0), l, 14.0, 400, c, Align::Center); }
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let xy = || {
        let s = with(|b| b.ui.s).unwrap_or(1.0);
        (lp.0 as i16 as f32 / s, (lp.0 >> 16) as i16 as f32 / s)
    };
    match m {
        WM_MOUSEMOVE => {
            render(Input { mouse: Some(xy()), ..Default::default() });
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            SetCursor(LoadCursorW(None, if with(|b| b.ui.hand) == Some(true) { IDC_HAND } else { IDC_ARROW }).ok());
        }
        // WM_MOUSELEAVE
        0x02A3 => render(Input { mouse: Some((-1.0, -1.0)), ..Default::default() }),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            render(Input { mouse: Some(xy()), press: true, ..Default::default() });
            // Fuori dai pulsanti si prende e si sposta
            if with(|b| b.ui.hand) == Some(false) { with(|b| b.ui.let_go()); SendMessageW(h, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0))); } else { SetCapture(h); }
        }
        WM_LBUTTONUP => { let _ = ReleaseCapture(); render(Input { mouse: Some(xy()), release: true, ..Default::default() }); }
        WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
            VK_ESCAPE => { SendMessageW(h, WM_CLOSE, None, None); }
            VK_RETURN | VK_SPACE if lp.0 >> 30 & 1 == 0 => render(Input { key: Key::Activate, ..Default::default() }),
            // Le frecce passano da una scelta all'altra
            k @ (VK_UP | VK_DOWN) => { with(|b| if matches!(b.step, Step::Ask) && b.what == What::Remove { b.all = k == VK_DOWN; }); render(Input::default()); }
            VK_TAB => render(Input { key: if GetKeyState(VK_SHIFT.0 as i32) < 0 { Key::BackTab } else { Key::Tab }, ..Default::default() }),
            _ => {}
        },
        WM_TIMER => render(Input::default()),
        WM_DPICHANGED => {
            with(|b| b.ui.set_scale((wp.0 & 0xFFFF) as f32 / 96.0));
            let q = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, q.left, q.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            render(Input::default());
        }
        WM_SETCURSOR => return LRESULT(1),
        // A metà lavoro non si lascia
        WM_CLOSE => if with(|b| matches!(b.step, Step::Work(_))) != Some(true) { leave(); },
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interruttori_da_riaccendere() {
        assert_eq!(without_lights("tema=2\nriaccendi=windows,invia\nsezioni=Mie\n"), ("tema=2\nsezioni=Mie\n".into(), Some("windows,invia".into())));
        assert_eq!(without_lights("tema=2\n"), ("tema=2\n".into(), None));
    }

    #[test]
    fn nome_dell_installer() {
        for n in ["Multi-Tool-Installa.exe", "multi-tool-installa (1).exe", "C:\\x\\Multi-Tool-Installa - Copia.exe"] { assert!(is_installer(Path::new(n)), "{n}"); }
        for n in ["Multi-Tool.exe", "Multi-Tool (1).exe", "multi-tool.exe"] { assert!(!is_installer(Path::new(n)), "{n}"); }
    }
}
