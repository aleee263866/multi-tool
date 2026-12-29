//! Interfaccia disegnata a mano: a ogni evento si ridisegna la pagina e i controlli rispondono subito.
//! Forme disegnate da noi (`paint`), testo con GDI, caselle di testo native di Windows.
use crate::icons::P;
use crate::win::{from_wide, wide};
use std::cell::Cell;
use std::collections::HashMap;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub use crate::paint::Color;
use crate::paint::Paint;

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub bg: Color,
    pub side: Color,
    pub card: Color,
    pub hover: Color,
    pub line: Color,
    pub text: Color,
    pub muted: Color,
    /// Colore scelto dall'utente: pieno, al passaggio del mouse, per scritte e icone, tenue
    pub acc: Color,
    /// Scritte e icone sopra al colore pieno
    pub on_acc: Color,
    pub acc_hover: Color,
    pub acc_text: Color,
    pub acc_soft: Color,
    pub err: Color,
    pub ok: Color,
}

/// I colori pronti. Chi ne vuole un altro lo sceglie dalla tavolozza.
pub const ACCENTS: [(&str, Color); 6] = [("Rosso", 0xCF2C31), ("Rosa", 0xD73384), ("Arancio", 0xB4530A), ("Verde", 0x1F7A4A), ("Blu", 0x2563C9), ("Viola", 0x7A3FC2)];
// [passaggio, scritte, tenue] sullo scuro, poi sul chiaro, scelti a occhio uno per uno
const TINTS: [([Color; 3], [Color; 3]); 6] = [
    ([0xDC3B40, 0xFF8583, 0x43232A], [0xB31D23, 0xB31D23, 0xFBE3E3]),
    ([0xE34795, 0xFF8FC4, 0x472338], [0xB3226A, 0xB3226A, 0xFCE3EF]),
    ([0xC25C0C, 0xFFB27A, 0x45301F], [0x96440A, 0x96440A, 0xFBE9DB]),
    ([0x268F58, 0x6FD39B, 0x1E3A2C], [0x186239, 0x186239, 0xDFF3E7]),
    ([0x3574DB, 0x8AB8FF, 0x22304A], [0x1D52AB, 0x1D52AB, 0xE2ECFB]),
    ([0x8A50D2, 0xC4A1F7, 0x35264B], [0x6531A6, 0x6531A6, 0xEFE5FA]),
];

/// Da un colore pronto al successivo
pub const SWATCH: f32 = 38.0;

/// Come si chiama un colore: il nome di quelli pronti, il codice degli altri.
pub fn color_name(c: Color) -> String { ACCENTS.iter().find(|a| a.1 == c).map_or(format!("Il tuo: #{c:06X}"), |a| a.0.to_string()) }

/// Quello che dice il pulsante numero `n` della fila.
pub fn swatch_name(n: usize) -> String { ACCENTS.get(n).map_or("Tutti gli altri colori".into(), |c| c.0.to_string()) }

/// Quanta luce fa un colore, da 0 a 1, come la vede l'occhio.
pub fn light(c: Color) -> f32 {
    let p = |s: u32| { let v = (c >> s & 255) as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    0.2126 * p(16) + 0.7152 * p(8) + 0.0722 * p(0)
}

/// Quanto si distinguono due colori: 1 per niente, 21 nero su bianco. Una scritta si legge bene da 4.5 in su.
pub fn contrast(a: Color, b: Color) -> f32 { let (a, b) = (light(a) + 0.05, light(b) + 0.05); a.max(b) / a.min(b) }

/// Bianco o quasi nero: quello che si legge meglio sopra `c`. A parità quasi vince il bianco.
pub fn ink(c: Color) -> Color { if contrast(c, 0xFFFFFF) >= 3.4 { 0xFFFFFF } else { 0x1E1C20 } }

/// Tutti i colori dell'app. `tinted`: il colore scelto tinge anche lo sfondo.
pub fn theme(dark: bool, accent: Color, tinted: bool) -> Theme {
    let mut base = if dark {
        Theme { dark, bg: 0x1C1B1E, side: 0x151417, card: 0x272529, hover: 0x333036, line: 0x3B383F, text: 0xF3F1F4, muted: 0xABA6B0, acc: accent, on_acc: ink(accent), acc_hover: 0, acc_text: 0, acc_soft: 0, err: 0xFF8583, ok: 0x6CCB94 }
    } else {
        Theme { dark, bg: 0xFCFBFB, side: 0xF2F0F1, card: 0xFFFFFF, hover: 0xEAE7E9, line: 0xDAD6D9, text: 0x1E1C20, muted: 0x67626B, acc: accent, on_acc: ink(accent), acc_hover: 0, acc_text: 0, acc_soft: 0, err: 0xB31D23, ok: 0x1B7A45 }
    };
    let away = if dark { 0xFFFFFF } else { 0x000000 };
    let until = |c: Color, ok: &dyn Fn(Color) -> bool| (0..=32).map(|n| mix(c, away, n as f32 / 32.0)).find(|c| ok(*c)).unwrap_or(away);
    if tinted {
        // Le stesse dosi della web app, più la barra laterale che lì non c'è
        let [bg, side, card, hover, line] = if dark { [0.12, 0.10, 0.17, 0.24, 0.30] } else { [0.09, 0.13, 0.025, 0.17, 0.24] };
        let t = |c: Color, k: f32| mix(c, accent, k);
        base = Theme { bg: t(base.bg, bg), side: t(base.side, side), card: t(base.card, card), hover: t(base.hover, hover), line: t(base.line, line), ..base };
        // Grigio, rosso e verde delle scritte devono restare leggibili anche qui
        let under = [base.bg, base.side, base.card, base.hover];
        let clear = |c: Color| until(c, &|c| under.iter().all(|u| contrast(c, *u) >= 4.5));
        base = Theme { muted: clear(base.muted), err: clear(base.err), ok: clear(base.ok), ..base };
    } else if let Some(n) = ACCENTS.iter().position(|a| a.1 == accent) {
        let [acc_hover, acc_text, acc_soft] = if dark { TINTS[n].0 } else { TINTS[n].1 };
        return Theme { acc_hover, acc_text, acc_soft, ..base };
    }
    // Un colore qualsiasi: resta quello scelto, ma i pulsanti devono staccarsi dallo sfondo e le scritte leggersi
    let acc = until(accent, &|c| contrast(c, base.bg).min(contrast(c, base.card)) >= 1.45);
    let l = light(acc);
    let acc_hover = mix(acc, if l > 0.5 || (!dark && l > 0.03) { 0x000000 } else { 0xFFFFFF }, 0.12);
    // Sullo sfondo tinto il tenue deve staccare di più, o la voce scelta nella barra non si vede
    let acc_soft = mix(base.card, acc, if dark { 0.2 } else if tinted { 0.24 } else { 0.13 });
    // Un grigio a metà sembrerebbe una voce spenta: meno c'è colore, più la scritta deve staccare
    let [r, g, b] = [16, 8, 0].map(|s| (acc >> s & 255) as f32 / 255.0);
    let pale = (1.0 - (r.max(g).max(b) - r.min(g).min(b)) * 4.0).max(0.0);
    let acc_text = until(acc, &|c| contrast(c, acc_soft).min(contrast(c, base.hover)) >= 4.5 + 5.0 * pale);
    Theme { acc, on_acc: ink(acc), acc_hover, acc_text, acc_soft, ..base }
}

/// Tinta, forza e luce, tutte da 0 a 1.
pub fn hsv(h: f32, s: f32, v: f32) -> Color {
    let p = |n: f32| { let k = (n + h * 6.0) % 6.0; ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0 + 0.5) as u32 };
    p(5.0) << 16 | p(3.0) << 8 | p(1.0)
}

pub fn to_hsv(c: Color) -> (f32, f32, f32) {
    let [r, g, b] = [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 { 0.0 } else if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h / 6.0, if max == 0.0 { 0.0 } else { d / max }, max)
}

pub fn colorref(c: Color) -> COLORREF {
    COLORREF((c & 0xFF) << 16 | (c & 0xFF00) | c >> 16)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

pub fn r(x: f32, y: f32, w: f32, h: f32) -> R { R { x, y, w, h } }

impl R {
    pub fn has(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.1 >= self.y && p.0 < self.x + self.w && p.1 < self.y + self.h
    }
    pub fn inset(&self, dx: f32, dy: f32) -> R { r(self.x + dx, self.y + dy, self.w - 2.0 * dx, self.h - 2.0 * dy) }
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Key { #[default] None, Tab, BackTab, Activate }

#[derive(Clone, Copy, Default)]
pub struct Input {
    pub mouse: Option<(f32, f32)>,
    pub press: bool,
    pub release: bool,
    pub wheel: f32,
    pub key_scroll: f32,
    pub key: Key,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align { Left, Center, Right }

/// Cosa si è fatto sull'onda
static BORN: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);

#[derive(Clone, Copy, PartialEq)]
pub enum Waved { None, Range(f64, f64), Cursor(f64) }

struct Edit { hwnd: HWND, seen: bool, placed: RECT }

/// Le caselle di testo sono di Windows e non sanno sfumare: durante un passaggio le disegniamo noi.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub enum Hold {
    No,
    /// Aspettano solo quelle che stanno comparendo: dove si sta scrivendo non si tocca niente
    New,
    All,
}

// Usati da WM_CTLCOLOREDIT, che può arrivare mentre stiamo disegnando
thread_local! {
    pub static EDIT_COLORS: Cell<(isize, u32, u32)> = const { Cell::new((0, 0, 0)) };
}

pub struct Ui {
    pub hwnd: HWND,
    pub th: Theme,
    pub s: f32,
    pub input: Input,
    mouse: (f32, f32),
    /// Le zone in cui l'ultimo disegno ha cercato il mouse, e dov'era: per sapere se muoverlo cambia qualcosa
    watched: Vec<R>,
    drawn_at: (f32, f32),
    active: u32,
    /// Dove è cominciato un trascinamento sull'onda: x, inizio e fine di allora, se si è già mosso
    grab: (f32, f64, f64, bool),
    /// Prendendo un bordo, dov'era il cursore: passandoci vicino ci si aggancia
    magnet: Option<f64>,
    pub focus: u32,
    pub show_focus: bool,
    order: Vec<u32>,
    pub hand: bool,
    dc: HDC,
    bmp: HBITMAP,
    pub px: (i32, i32),
    paint: Paint,
    /// Nomi già accorciati: (testo, larghezza, corpo)
    short: HashMap<(String, u32, u32), String>,
    #[cfg(feature = "controllo")]
    seen: Vec<(RECT, Option<String>, Option<RECT>)>,
    /// GDI ha scritto da poco: prima di toccare i pixel va aspettato
    gdi: bool,
    clip: Option<R>,
    fonts: HashMap<(u32, u32, bool), HFONT>,
    edits: HashMap<u32, Edit>,
    scroll: HashMap<u32, f32>,
    brush: HBRUSH,
    // Animazioni: valore attuale di ogni cosa che si muove
    anims: HashMap<u32, f32>,
    /// Quelle che vanno da un punto all'altro in un tempo fisso: da dove, verso dove, da quando
    glides: HashMap<u32, (f32, f32, std::time::Instant)>,
    last: std::time::Instant,
    dt: f32,
    pub now: std::time::Instant,
    /// Qualcosa si sta ancora muovendo: serve un altro disegno
    pub busy: bool,
    /// L'utente vuole le animazioni (impostazione di Windows)
    pub motion: bool,
    /// Spostamento verticale di ciò che sta entrando
    pub dy: f32,
    /// Lo stesso di lato, per ciò che viene da destra o da sinistra
    pub dx: f32,
    /// Quello che si vedeva prima: resta sopra al nuovo mentre svanisce, poi libera la memoria
    old: Vec<u32>,
    melting: Option<(std::time::Instant, f32)>,
    /// Comandi con un movimento loro: dove sono in questo fotogramma e dov'erano in `old`
    live: Vec<(u32, [i32; 4])>,
    was_live: Vec<(u32, [i32; 4])>,
    /// Per ogni elenco, dove sta ogni riga e quanto si vede
    rows: HashMap<u32, HashMap<u32, (f32, f32)>>,
    /// Il tasto Tab ha appena spostato la scelta: se è fuori da una zona che scorre, la zona la raggiunge
    follow: bool,
    chase: Option<R>,
    pub hold: Hold,
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = (t.clamp(0.0, 1.0) * 256.0) as u32;
    let m = |s: u32| (((a >> s & 255) * (256 - t) + (b >> s & 255) * t) >> 8) << s;
    m(16) | m(8) | m(0)
}

/// Parte svelta e arriva dolce.
pub fn ease(t: f32) -> f32 { let u = 1.0 - t.clamp(0.0, 1.0); 1.0 - u * u * u }

pub fn id(name: &str, n: usize) -> u32 {
    let mut h = 0x811C_9DC5u32;
    for b in name.bytes().chain((n as u32).to_le_bytes()) {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    h | 1
}

pub fn motion() -> bool {
    let mut on = windows::core::BOOL(1);
    unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); }
    on.as_bool()
}

#[cfg(feature = "controllo")]
fn say(t: &str) {
    use std::io::Write;
    static SEEN: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());
    if SEEN.lock().unwrap().insert(t.to_string()) { if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(std::env::temp_dir().join("controllo.txt")) { let _ = writeln!(f, "{t}"); } }
}

/// Ingrandimento dello schermo: 1 al 100%.
pub fn scale_of(h: HWND) -> f32 {
    #[cfg(feature = "controllo")]
    if let Some(s) = std::env::var("MT_SCALA").ok().and_then(|s| s.parse().ok()) { return s; }
    unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(h).max(96) as f32 / 96.0 }
}

pub fn make_font(px: i32, weight: u32, mono: bool) -> HFONT {
    let mut lf = LOGFONTW { lfHeight: -px, lfWeight: if weight == 600 { 0 } else { weight as i32 }, lfQuality: FONT_QUALITY(6), // ClearType con spaziatura naturale
         lfCharSet: DEFAULT_CHARSET, ..Default::default() };
    // "Segoe UI" a peso 600 diventerebbe grassetto pieno: il semi-grassetto è una famiglia a parte
    let face = wide(if mono { "Consolas" } else if weight == 600 { "Segoe UI Semibold" } else { "Segoe UI" });
    lf.lfFaceName[..face.len()].copy_from_slice(&face);
    unsafe { CreateFontIndirectW(&lf) }
}

impl Ui {
    pub fn new(hwnd: HWND, s: f32, th: Theme) -> Ui {
        let mut ui = Ui::bare(hwnd, s, th);
        ui.set_theme(th);
        ui
    }

    /// Senza caselle di testo: per i riquadri che si aprono e si chiudono in fretta.
    pub fn bare(hwnd: HWND, s: f32, th: Theme) -> Ui {
        Ui {
            hwnd, th, s, input: Input::default(), mouse: (-1.0, -1.0), watched: vec![], drawn_at: (-1.0, -1.0), active: 0, grab: (0.0, 0.0, 0.0, false), magnet: None, focus: 0, show_focus: false, order: vec![], hand: false,
            dc: HDC::default(), bmp: HBITMAP::default(), px: (0, 0), paint: Paint::new(), short: HashMap::new(), #[cfg(feature = "controllo")] seen: vec![], gdi: false, clip: None, fonts: HashMap::new(),
            edits: HashMap::new(), scroll: HashMap::new(), brush: HBRUSH::default(),
            anims: HashMap::new(), glides: HashMap::new(), last: std::time::Instant::now(), dt: 0.0, now: std::time::Instant::now(), busy: false, motion: motion(), dy: 0.0, dx: 0.0, old: vec![], melting: None, live: vec![], was_live: vec![], rows: HashMap::new(), hold: Hold::No, follow: false, chase: None,
        }
    }

    pub fn set_theme(&mut self, th: Theme) {
        // Alle caselle di testo interessano solo il loro fondo e la scritta
        let same = !self.brush.is_invalid() && (self.th.dark, self.th.card, self.th.text) == (th.dark, th.card, th.text);
        self.th = th;
        if same { return; }
        unsafe {
            let old = self.brush;
            self.brush = CreateSolidBrush(colorref(th.card));
            EDIT_COLORS.with(|c| c.set((self.brush.0 as isize, colorref(th.card).0, colorref(th.text).0)));
            if !old.is_invalid() { let _ = DeleteObject(old.into()); }
            for e in self.edits.values() {
                scrollbars(e.hwnd, th.dark);
                let _ = InvalidateRect(Some(e.hwnd), None, true);
            }
        }
    }

    pub fn set_scale(&mut self, s: f32) {
        self.s = s;
        for (_, f) in self.fonts.drain() { unsafe { let _ = DeleteObject(f.into()); } }
        let f = self.font(14.0, 400, false);
        for e in self.edits.values_mut() {
            e.placed = RECT::default();
            unsafe { SendMessageW(e.hwnd, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(0))) };
        }
    }

    /// Libera la memoria del disegno quando la finestra è nascosta.
    pub fn release(&mut self) {
        unsafe {
            if !self.dc.is_invalid() {
                let _ = DeleteDC(self.dc);
                let _ = DeleteObject(self.bmp.into());
            }
        }
        self.dc = HDC::default();
        self.px = (0, 0);
        self.paint.forget();
        self.short = HashMap::new();
        self.gdi = false;
        self.anims.clear();
        self.glides.clear();
        self.rows.clear();
        self.still();
        // Il carattere delle caselle di testo è in uso: quello resta
        self.fonts.retain(|k, f| {
            let keep = *k == (1400, 400, false);
            if !keep { unsafe { let _ = DeleteObject((*f).into()); } }
            keep
        });
    }

    pub fn begin(&mut self, w: i32, h: i32, input: Input) {
        unsafe {
            if self.px != (w, h) || self.dc.is_invalid() {
                if !self.dc.is_invalid() {
                    let _ = DeleteDC(self.dc);
                    let _ = DeleteObject(self.bmp.into());
                }
                let bi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w.max(1), biHeight: -h.max(1), biPlanes: 1, biBitCount: 32, ..Default::default() },
                    ..Default::default()
                };
                let mut bits = std::ptr::null_mut();
                self.dc = CreateCompatibleDC(None);
                self.bmp = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();
                if self.bmp.is_invalid() { bits = std::ptr::null_mut(); }
                SelectObject(self.dc, self.bmp.into());
                SetBkMode(self.dc, TRANSPARENT);
                self.px = (w, h);
                self.still();
                self.paint.target(bits as *mut u32, w.max(1), h.max(1));
            }
        }
        self.now = std::time::Instant::now();
        // Dopo una pausa si riparte con un passo normale, senza salti
        self.dt = (self.now - self.last).as_secs_f32().min(if self.busy { 0.034 } else { 1.0 / 60.0 });
        self.last = self.now;
        self.busy = false;
        (self.dx, self.dy) = (0.0, 0.0);
        self.hold = Hold::No;
        self.live.clear();
        self.input = input;
        if let Some(m) = input.mouse { self.mouse = m; }
        self.drawn_at = self.mouse;
        self.watched.clear();
        self.hand = false;
        self.order.clear();
        self.clip = None;
        for e in self.edits.values_mut() { e.seen = false; }
        self.fill(r(0.0, 0.0, w as f32 / self.s, h as f32 / self.s), self.th.bg);
    }

    pub fn end(&mut self) {
        self.ready();
        #[cfg(feature = "controllo")]
        self.report();
        if self.input.release { self.active = 0; }
        for e in self.edits.values_mut() {
            if !e.seen && e.placed != RECT::default() {
                e.placed = RECT::default();
                unsafe {
                    if GetFocus() == e.hwnd { let _ = SetFocus(Some(self.hwnd)); }
                    let _ = ShowWindow(e.hwnd, SW_HIDE);
                }
            }
        }
        if matches!(self.input.key, Key::Tab | Key::BackTab) && !self.order.is_empty() {
            let n = self.order.len();
            let at = self.order.iter().position(|&i| i == self.focus);
            let next = match (at, self.input.key) {
                (None, Key::Tab) => 0,
                (None, _) => n - 1,
                (Some(i), Key::Tab) => (i + 1) % n,
                (Some(i), _) => (i + n - 1) % n,
            };
            self.show_focus = true;
            self.follow = true;
            self.set_focus(self.order[next]);
        }
    }

    /// Mette da parte quello che si vede adesso, prima di disegnare altro.
    pub fn snap(&mut self) {
        if !self.motion || self.px.0 < 1 || self.dc.is_invalid() { return; }
        // Anche il testo delle caselle, che sta in finestrelle a parte
        for e in self.edits.values().filter(|e| e.placed != RECT::default()) {
            unsafe {
                let on = SaveDC(self.dc);
                IntersectClipRect(self.dc, e.placed.left, e.placed.top, e.placed.right, e.placed.bottom);
                let _ = SetViewportOrgEx(self.dc, e.placed.left, e.placed.top, None);
                SendMessageW(e.hwnd, WM_PRINTCLIENT, Some(WPARAM(self.dc.0 as usize)), Some(LPARAM(PRF_CLIENT as isize)));
                let _ = RestoreDC(self.dc, on);
            }
            self.gdi = true;
        }
        self.ready();
        self.old = self.paint.copy();
        self.was_live = self.live.clone();
        self.melting = None;
    }

    /// Da adesso quello messo da parte svanisce sopra al nuovo, in `ms` millesimi.
    pub fn melt(&mut self, ms: f32) { if !self.old.is_empty() { self.melting = Some((std::time::Instant::now(), ms)); } }
    pub fn melting(&self) -> bool { self.melting.is_some() }

    /// Niente dissolvenza: quello messo da parte non serve più.
    pub fn still(&mut self) { self.old = vec![]; self.was_live = vec![]; self.melting = None; }

    /// Cambia tutto insieme, anche i comandi che si muovono da soli.
    pub fn together(&mut self) { self.was_live.clear(); }

    /// Un fotogramma della dissolvenza, dentro `a`. Va chiamato quando il resto è già disegnato.
    pub fn dissolve(&mut self, a: R) {
        let Some((from, ms)) = self.melting else { return self.still() };
        let t = self.since(from, 0.0, ms);
        if t >= 1.0 { return self.still(); }
        self.ready();
        let q = self.sides(a);
        let live: Vec<[i32; 4]> = self.live.iter().filter(|l| self.was_live.contains(l)).map(|l| l.1).collect();
        self.paint.melt(q, &mut self.old, ((1.0 - t) * 256.0) as u32, &live);
    }

    /// Questo comando si muove già da solo: se era qui anche prima, la dissolvenza non lo tocca.
    fn alive(&mut self, i: u32, a: R) { let q = self.sides(a); self.live.push((i, q)); }

    /// Lo spazio non ha un pulsante da premere: nessun contorno da tastiera, o è su una maniglia dell'onda.
    pub fn spare_focus(&self) -> bool { !self.show_focus || self.focus == id("cut", 0) || self.focus == id("cut", 1) }
    pub fn set_focus(&mut self, i: u32) {
        self.focus = i;
        unsafe {
            if let Some(e) = self.edits.get(&i) {
                let _ = SetFocus(Some(e.hwnd));
                SendMessageW(e.hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            } else {
                let _ = SetFocus(Some(self.hwnd));
            }
        }
    }

    pub fn edit_got_focus(&mut self, h: HWND) {
        if let Some((k, _)) = self.edits.iter().find(|(_, e)| e.hwnd == h) { self.focus = *k; }
    }

    pub fn blit(&self, to: HDC) {
        unsafe { let _ = BitBlt(to, 0, 0, self.px.0, self.px.1, Some(self.dc), 0, 0, SRCCOPY); }
    }

    /// Avvicina il valore `i` a `to`, in circa `ms` millesimi. La prima volta è già arrivato.
    pub fn anim(&mut self, i: u32, to: f32, ms: f32) -> f32 {
        let k = if self.motion { 1.0 - (-self.dt * 4000.0 / ms).exp() } else { 1.0 };
        let v = self.anims.entry(i).or_insert(to);
        let near = 0.004 * to.abs().max(1.0);
        if (*v - to).abs() <= near { *v = to; } else { *v += (to - *v) * k; self.busy = true; }
        *v
    }

    /// Porta il valore `i` a `to` in `ms` millesimi giusti, partendo e arrivando piano: per i riquadri che cambiano misura.
    /// Dice anche se si muove ancora: chi la chiama prima di `begin` deve segnarlo dopo in `busy`, che lì si azzera.
    pub fn glide(&mut self, i: u32, to: f32, ms: f32) -> (f32, bool) {
        let now = std::time::Instant::now();
        let g = self.glides.entry(i).or_insert((to, to, now));
        let at = |g: &(f32, f32, std::time::Instant)| { let t = ((now - g.2).as_secs_f32() * 1000.0 / ms).min(1.0); (g.0 + (g.1 - g.0) * t * t * (3.0 - 2.0 * t), t < 1.0) };
        if g.1 != to { *g = (at(g).0, to, now); }
        let (v, on) = at(g);
        let on = on && self.motion && g.0 != g.1;
        self.busy |= on;
        (if on { v } else { to }, on)
    }

    /// Mette il valore `i` già arrivato a `v`.
    pub fn set_anim(&mut self, i: u32, v: f32) { self.anims.insert(i, v); }

    /// Da 0 a 1 da quando è iniziato `from`, dopo un'attesa.
    /// Secondi passati da `from`, per ciò che si muove di continuo. Fermo se Windows ha le animazioni spente.
    pub fn clock(&mut self, from: std::time::Instant) -> f32 {
        if !self.motion { return 0.0; }
        self.busy = true;
        (self.now - from).as_secs_f32()
    }

    /// Qualcosa che c'è o non c'è: sale da 0 a 1 quando compare, torna subito a 0 quando sparisce.
    pub fn appear(&mut self, i: u32, on: bool, ms: f32) -> f32 {
        if !on { self.anims.insert(i, 0.0); return 0.0; }
        self.anims.entry(i).or_insert(0.0);
        self.anim(i, 1.0, ms)
    }

    pub fn since(&mut self, from: std::time::Instant, wait: f32, ms: f32) -> f32 {
        if !self.motion { return 1.0; }
        let t = (((self.now - from).as_secs_f32() * 1000.0 - wait) / ms).clamp(0.0, 1.0);
        if t < 1.0 { self.busy = true; }
        ease(t)
    }

    /// Si accende subito e si spegne con calma: così sembra attaccato al mouse.
    pub fn hover(&mut self, i: u32, over: bool) -> f32 { self.anim(i ^ 0x5A5A_0000, over as u32 as f32, if over { 60.0 } else { 160.0 }) }

    /// Copre un'area con un colore: è così che le cose sfumano.
    pub fn veil(&mut self, a: R, c: Color, alpha: f32) { if alpha > 0.004 { self.shade(a, c, (alpha.min(1.0) * 255.0) as u32); } }

    // ---------- Disegno ----------

    fn px_rect(&self, a: R) -> RECT {
        let f = |v: f32| (v * self.s).round() as i32;
        let (o, d) = (f(self.dx), f(self.dy));
        RECT { left: f(a.x) + o, top: f(a.y) + d, right: f(a.right()) + o, bottom: f(a.bottom()) + d }
    }

    /// I pixel sono nostri: GDI ha finito di scriverci.
    /// I pixel della finestra, per chi disegna da sé: in pixel veri, non nelle misure dell'app.
    pub fn paper(&mut self) -> &mut Paint { self.ready(); &mut self.paint }

    fn ready(&mut self) { if std::mem::take(&mut self.gdi) { unsafe { let _ = GdiFlush(); } } }

    fn sides(&self, a: R) -> [i32; 4] { let q = self.px_rect(a); [q.left, q.top, q.right, q.bottom] }

    pub fn fill(&mut self, a: R, c: Color) {
        self.ready();
        let q = self.sides(a);
        self.paint.rect(q, c, 256);
    }

    pub fn round(&mut self, a: R, rad: f32, fill: Option<Color>, stroke: Option<(Color, f32)>) {
        #[cfg(feature = "controllo")]
        if fill.is_some() && self.dy == 0.0 && self.dx == 0.0 { self.seen.push((self.px_rect(a), None, self.clip.map(|c| self.px_rect(c)))); }
        self.ready();
        let q = self.sides(a);
        let s = self.s;
        self.paint.round(q, rad * s, fill, stroke.map(|(c, w)| (c, (w * s).round().max(1.0) as i32)));
    }

    pub fn icon(&mut self, ic: &'static [P], x: f32, y: f32, size: f32, c: Color) {
        self.ready();
        let q = self.px_rect(r(x, y, 0.0, 0.0));
        self.paint.icon(ic, q.left, q.top, size * self.s, c);
    }

    /// Icona che gira: `turn` in giri.
    pub fn icon_turned(&mut self, ic: &'static [P], x: f32, y: f32, size: f32, c: Color, turn: f32) {
        self.ready();
        let q = self.px_rect(r(x, y, 0.0, 0.0));
        self.paint.turned(ic, q.left, q.top, size * self.s, c, turn);
    }

    /// Icona che si disegna da sola: `part` da 0 a 1.
    pub fn icon_drawn(&mut self, ic: &'static [P], x: f32, y: f32, size: f32, c: Color, part: f32) {
        if part >= 1.0 { return self.icon(ic, x, y, size, c); }
        self.ready();
        let q = self.px_rect(r(x, y, 0.0, 0.0));
        self.paint.drawn(ic, q.left, q.top, size * self.s, c, part);
    }

    /// Tutto trasparente tranne `a`, con la sua ombra: è la finestra di un riquadro sospeso.
    pub fn cut_out(&mut self, a: R, rad: f32, soft: f32) {
        self.ready();
        let (q, dark) = (self.sides(a), if self.th.dark { 0.5 } else { 0.26 });
        self.paint.cut_out(q, rad * self.s, soft * self.s, dark);
    }

    /// La memoria del disegno, da passare a Windows.
    pub fn canvas(&mut self) -> HDC { self.ready(); self.dc }

    pub fn font(&mut self, size: f32, weight: u32, mono: bool) -> HFONT {
        let s = self.s;
        *self.fonts.entry(((size * 100.0) as u32, weight, mono)).or_insert_with(|| make_font((size * s).round() as i32, weight, mono))
    }

    fn draw_text(&mut self, a: R, t: &str, size: f32, weight: u32, mono: bool, c: Color, flags: DRAW_TEXT_FORMAT) {
        #[cfg(feature = "controllo")]
        self.watch_text(a, t, size, weight, mono, flags);
        let f = self.font(size, weight, mono);
        let mut q = self.px_rect(a);
        let mut w: Vec<u16> = t.encode_utf16().collect();
        if w.is_empty() { return; }
        unsafe {
            self.gdi = true;
            let old = SelectObject(self.dc, f.into());
            SetTextColor(self.dc, colorref(c));
            DrawTextW(self.dc, &mut w, &mut q, flags | DT_NOPREFIX);
            SelectObject(self.dc, old);
        }
    }

    #[cfg(feature = "controllo")]
    fn watch_text(&mut self, a: R, t: &str, size: f32, weight: u32, mono: bool, flags: DRAW_TEXT_FORMAT) {
        if t.is_empty() { return; }
        let f = self.font(size, weight, mono);
        let q = self.px_rect(a);
        let mut m = q;
        let mut w: Vec<u16> = t.encode_utf16().collect();
        let one = flags.0 & DT_SINGLELINE.0 != 0;
        unsafe {
            let old = SelectObject(self.dc, f.into());
            DrawTextW(self.dc, &mut w, &mut m, (flags & !DT_END_ELLIPSIS & !DT_PATH_ELLIPSIS) | DT_NOPREFIX | DT_CALCRECT);
            SelectObject(self.dc, old);
        }
        let (tw, th) = (m.right - m.left, m.bottom - m.top);
        let cut = if one { tw > q.right - q.left } else { th > q.bottom - q.top || tw > q.right - q.left };
        if cut && flags.0 & DT_PATH_ELLIPSIS.0 == 0 { say(&format!("TAGLIATA {}x{} in {}x{}: {t}", tw, th, q.right - q.left, q.bottom - q.top)); }
        let tw = tw.min(q.right - q.left);
        let l = if flags.0 & DT_CENTER.0 != 0 { (q.left + q.right - tw) / 2 } else if flags.0 & DT_RIGHT.0 != 0 { q.right - tw } else { q.left };
        let y = if one { (q.top + q.bottom - th) / 2 } else { q.top };
        self.seen.push((RECT { left: l, top: y + 3, right: l + tw, bottom: y + th - 3 }, Some(t.to_string()), self.clip.map(|c| self.px_rect(c))));
    }

    /// Scritte coperte da qualcosa disegnato dopo, o una sopra l'altra, o fuori dalla finestra.
    #[cfg(feature = "controllo")]
    fn report(&mut self) {
        let v = std::mem::take(&mut self.seen);
        if self.busy || self.hold != Hold::No { return; }
        let hit = |a: &RECT, b: &RECT| a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
        for (i, (a, t, clip)) in v.iter().enumerate() {
            let Some(t) = t else { continue };
            // Le righe di un elenco che escono dal bordo sono normali
            if clip.is_some_and(|c| a.top < c.top || a.bottom > c.bottom) { continue; }
            if a.right > self.px.0 || a.bottom > self.px.1 || a.left < 0 || a.top < 0 { say(&format!("FUORI {},{},{},{} di {:?}: {t}", a.left, a.top, a.right, a.bottom, self.px)); }
            for (b, u, c2) in &v[i + 1..] {
                if clip.is_none() && c2.is_some_and(|c| !hit(a, &c)) { continue; }
                if hit(a, b) { say(&format!("COPERTA {t} | da {}", u.as_deref().unwrap_or("un riquadro"))); }
            }
        }
    }

    /// Una riga, centrata in verticale, con i puntini se non ci sta.
    pub fn text(&mut self, a: R, t: &str, size: f32, weight: u32, c: Color, al: Align) {
        let f = match al { Align::Left => DT_LEFT, Align::Center => DT_CENTER, Align::Right => DT_RIGHT };
        self.draw_text(a, t, size, weight, false, c, f | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    pub fn mono(&mut self, a: R, t: &str, size: f32, c: Color) {
        self.draw_text(a, t, size, 400, true, c, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    /// Nomi di file e percorsi: se non ci stanno si accorciano in mezzo, perché inizio e fine sono le parti che contano.
    pub fn path_text(&mut self, a: R, t: &str, size: f32, c: Color) {
        let t = self.shorten(t, a.w, size);
        self.draw_text(a, &t, size, 400, false, c, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }

    fn shorten(&mut self, t: &str, w: f32, size: f32) -> String {
        if t.len() < 12 || self.width(t, size, 400) <= w { return t.to_string(); }
        let key = (t.to_string(), (w * 10.0) as u32, (size * 10.0) as u32);
        if let Some(s) = self.short.get(&key) { return s.clone(); }
        let c: Vec<char> = t.chars().collect();
        let make = |n: usize| { let tail = n * 2 / 5; c[..n - tail].iter().collect::<String>().trim_end().to_string() + "…" + c[c.len() - tail..].iter().collect::<String>().trim_start() };
        let (mut lo, mut hi) = (4usize, c.len());
        while lo + 1 < hi {
            let m = (lo + hi) / 2;
            if self.width(&make(m), size, 400) <= w { lo = m; } else { hi = m; }
        }
        if self.short.len() > 400 { self.short.clear(); }
        let s = make(lo);
        self.short.insert(key, s.clone());
        s
    }

    pub fn para(&mut self, a: R, t: &str, size: f32, c: Color) {
        self.draw_text(a, t, size, 400, false, c, DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS);
    }

    /// Quanto è alto un testo che va a capo in `w`.
    pub fn para_height(&mut self, w: f32, t: &str, size: f32) -> f32 {
        let f = self.font(size, 400, false);
        let mut q = self.px_rect(r(0.0, 0.0, w, 0.0));
        let mut t: Vec<u16> = t.encode_utf16().collect();
        if t.is_empty() { return 0.0; }
        unsafe {
            let old = SelectObject(self.dc, f.into());
            DrawTextW(self.dc, &mut t, &mut q, DT_LEFT | DT_WORDBREAK | DT_NOPREFIX | DT_CALCRECT);
            SelectObject(self.dc, old);
        }
        (q.bottom - q.top) as f32 / self.s
    }

    pub fn width(&mut self, t: &str, size: f32, weight: u32) -> f32 {
        let f = self.font(size, weight, false);
        let w: Vec<u16> = t.encode_utf16().collect();
        let mut z = SIZE::default();
        unsafe {
            let old = SelectObject(self.dc, f.into());
            let _ = GetTextExtentPoint32W(self.dc, &w, &mut z);
            SelectObject(self.dc, old);
        }
        z.cx as f32 / self.s
    }

    /// Restringe la zona dove si disegna. Ritorna quella di prima, da ridare a `set_clip`.
    pub fn clip_to(&mut self, a: R) -> Option<R> {
        let was = self.clip;
        let q = was.map_or(a, |c| { let (x, y) = (a.x.max(c.x), a.y.max(c.y)); r(x, y, (a.right().min(c.right()) - x).max(0.0), (a.bottom().min(c.bottom()) - y).max(0.0)) });
        self.set_clip(Some(q));
        was
    }

    pub fn set_clip(&mut self, a: Option<R>) {
        self.clip = a;
        unsafe {
            self.paint.clip(None);
            SelectClipRgn(self.dc, None);
            if let Some(a) = a {
                let q = self.px_rect(a);
                self.paint.clip(Some([q.left, q.top, q.right, q.bottom]));
                IntersectClipRect(self.dc, q.left, q.top, q.right, q.bottom);
            }
        }
    }

    // ---------- Controlli ----------

    /// Cornice tratteggiata, per le zone dove si lasciano i file.
    pub fn dashed(&mut self, a: R, rad: f32, c: Color, w: f32, go: f32) {
        self.ready();
        let q = self.sides(a);
        self.paint.dashed(q, rad * self.s, c, (w * self.s).round().max(1.0), go);
    }

    /// Riquadro cliccabile con icona, titolo e spiegazione. `enter` va da 0 (invisibile) a 1.
    pub fn tile(&mut self, i: u32, a: R, icon: &'static [P], t: &str, sub: &str, enter: f32, target: bool) -> bool {
        let th = self.th;
        let (over, down, click) = self.hit(i, a);
        let lit = over || target || (self.show_focus && self.focus == i);
        let h = self.hover(i, lit);
        let p = self.press(i, down);
        let old = self.dy;
        // Sotto il mouse si solleva appena, premuto torna giù
        self.dy += (1.0 - enter) * 12.0 - 2.0 * h * (1.0 - p);
        let (bg, line) = if target { (th.acc_soft, th.acc_text) } else { (mix(mix(th.card, th.hover, h), th.line, p * 0.4), mix(th.line, th.acc_text, h * 0.6)) };
        self.round(a, 10.0, Some(bg), Some((line, if target { 2.0 } else { 1.0 })));
        if sub.is_empty() {
            self.icon(icon, a.x + (a.w - 22.0) / 2.0, a.y + a.h / 2.0 - 25.0, 22.0, th.acc_text);
            self.text(r(a.x + 6.0, a.y + a.h / 2.0 + 5.0, a.w - 12.0, 22.0), t, 14.0, 400, th.text, Align::Center);
        } else {
            self.icon(icon, a.x + 20.0, a.y + (a.h - 24.0) / 2.0, 24.0, th.acc_text);
            self.text(r(a.x + 62.0, a.y + a.h / 2.0 - 24.0, a.w - 72.0, 24.0), t, 15.0, 600, th.text, Align::Left);
            self.text(r(a.x + 62.0, a.y + a.h / 2.0, a.w - 72.0, 20.0), sub, 13.0, 400, th.muted, Align::Left);
        }
        if enter < 1.0 { let bg = th.bg; self.veil(a.inset(-3.0, -3.0), bg, 1.0 - enter); }
        self.dy = old;
        click
    }

    /// Stato di un'area cliccabile: (sopra, premuto, cliccato).
    pub fn hit(&mut self, i: u32, a: R) -> (bool, bool, bool) {
        self.order.push(i);
        if self.follow && self.focus == i { self.follow = false; self.chase = self.clip.map(|_| a); }
        let over = self.under(a) && self.clip.is_none_or(|c| self.under(c));
        if over { self.hand = true; }
        if over && self.input.press {
            self.active = i;
            self.show_focus = false;
            self.set_focus(i);
        }
        let mut click = over && self.input.release && self.active == i;
        if self.input.key == Key::Activate && self.focus == i { click = true; }
        (over, self.active == i && over, click)
    }

    /// Contorno di ciò che è scelto da tastiera, dentro i suoi bordi.
    pub fn outline(&mut self, i: u32, a: R, rad: f32) {
        let on = self.show_focus && self.focus == i;
        let c = self.th.text;
        self.halo(i, a, rad, c, on);
    }

    fn ring(&mut self, i: u32, a: R, rad: f32) { self.outline(i, a.inset(-3.0, -3.0), rad + 3.0); }

    /// Contorno che compare e sparisce sfumando.
    pub fn halo(&mut self, i: u32, a: R, rad: f32, c: Color, on: bool) {
        let k = self.anim(i ^ 0x9900_0000, on as u32 as f32, 120.0);
        if k < 0.01 { return; }
        let was = std::mem::replace(&mut self.paint.fade, (k * 256.0) as u32);
        self.round(a, rad, None, Some((c, 2.0)));
        self.paint.fade = was;
    }

    /// Quanto è premuto: giù in un attimo, su con calma.
    pub fn press(&mut self, i: u32, down: bool) -> f32 { self.anim(i ^ 0x3300_0000, down as u32 as f32, if down { 40.0 } else { 180.0 }) }

    pub fn primary(&mut self, i: u32, a: R, t: &str, ic: Option<&'static [P]>, enabled: bool) -> bool {
        let th = self.th;
        let (over, down, click) = if enabled { self.hit(i, a) } else { (false, false, false) };
        let (h, p) = (self.hover(i, over), self.press(i, down));
        // Si accende quando diventa utile
        let on = self.anim(i ^ 0x4400_0000, enabled as u32 as f32, 160.0);
        let c = mix(mix(th.acc, th.acc_hover, h), 0x000000, p * 0.16);
        self.round(a.inset(p, p), 8.0, Some(mix(th.hover, c, on)), None);
        self.label(a, t, ic, mix(th.muted, th.on_acc, on), 600);
        self.ring(i, a, 8.0);
        click
    }

    fn label(&mut self, a: R, t: &str, ic: Option<&'static [P]>, c: Color, wt: u32) {
        let w = self.width(t, 14.0, wt);
        let extra = if ic.is_some() { 25.0 } else { 0.0 };
        let mut x = a.x + (a.w - w - extra) / 2.0;
        if let Some(ic) = ic {
            self.icon(ic, x, a.y + (a.h - 17.0) / 2.0, 17.0, c);
            x += extra;
        }
        self.text(r(x, a.y, a.right() - x, a.h), t, 14.0, wt, c, Align::Left);
    }

    pub fn button(&mut self, i: u32, a: R, t: &str, ic: Option<&'static [P]>) -> bool {
        let th = self.th;
        let (over, down, click) = self.hit(i, a);
        let (h, p) = (self.hover(i, over), self.press(i, down));
        // Al buio un po' più chiaro dello sfondo, o sopra una scheda non si vedrebbe
        let base = if th.dark { mix(th.card, th.hover, 0.6) } else { th.card };
        let c = mix(base, if th.dark { mix(th.hover, 0xFFFFFF, 0.07) } else { th.hover }, h);
        self.round(a.inset(p, p), 8.0, Some(mix(c, th.line, p * 0.6)), Some((th.line, 1.0)));
        self.label(a, t, ic, th.text, 400);
        self.ring(i, a, 8.0);
        click
    }

    pub fn icon_button(&mut self, i: u32, a: R, ic: &'static [P], enabled: bool) -> bool {
        let th = self.th;
        let z = 17.0;
        let (x, y) = (a.x + (a.w - z) / 2.0, a.y + (a.h - z) / 2.0);
        let (over, down, click) = if enabled { self.hit(i, a) } else { (false, false, false) };
        let (h, p) = (self.hover(i, over), self.press(i, down));
        let on = self.anim(i ^ 0x4400_0000, enabled as u32 as f32, 140.0);
        if h > 0.01 { let c = mix(mix(th.card, th.hover, h), th.line, p * 0.6); self.round(a.inset(p, p), 6.0, Some(c), None); }
        self.icon(ic, x, y, z, mix(th.line, mix(th.muted, th.text, h), on));
        self.ring(i, a, 6.0);
        click
    }

    /// Avanti o indietro di qualche secondo: la freccia che gira con il numero in mezzo.
    pub fn skip_button(&mut self, i: u32, a: R, ic: &'static [P], secs: &str) -> bool {
        let th = self.th;
        let (over, down, click) = self.hit(i, a);
        let (h, p) = (self.hover(i, over), self.press(i, down));
        if h > 0.01 { let c = mix(mix(th.bg, th.hover, h), th.line, p * 0.6); self.round(a.inset(p, p), 8.0, Some(c), None); }
        let c = mix(th.muted, th.text, 0.5 + h * 0.5);
        self.icon(ic, a.x + (a.w - 28.0) / 2.0, a.y + (a.h - 28.0) / 2.0, 28.0, c);
        self.text(r(a.x, a.y + 1.0, a.w, a.h), secs, 11.0, 600, c, Align::Center);
        self.ring(i, a, 8.0);
        click
    }

    /// Scelta tra poche opzioni, in un'unica striscia. Il testo non cambia mai peso né posto.
    pub fn choice(&mut self, name: &str, x: f32, y: f32, items: &[&str], sel: &mut usize) -> bool { self.choice_in(name, x, y, 0.0, items, sel) }

    /// Come `choice`, ma larga almeno `w`: lo spazio che avanza va diviso tra tutte.
    pub fn choice_in(&mut self, name: &str, x: f32, y: f32, w: f32, items: &[&str], sel: &mut usize) -> bool {
        let th = self.th;
        let more = ((w - self.choice_width(items)) / items.len() as f32).max(0.0);
        let ws: Vec<f32> = items.iter().map(|t| self.width(t, 14.0, 400).ceil() + 28.0 + more).collect();
        let total: f32 = ws.iter().sum::<f32>() + 6.0;
        self.round(r(x, y, total, 36.0), 9.0, Some(th.card), Some((th.line, 1.0)));
        self.alive(id(name, 9001), r(x, y, total, 36.0));
        let mut cx = x + 3.0;
        let mut picked = None;
        // Il grigio del mouse diventa il colore della scelta sul posto, senza passare sopra alle altre
        for (n, w) in ws.iter().enumerate() {
            let a = r(cx, y + 3.0, *w, 30.0);
            let i = id(name, n);
            let (over, _, click) = self.hit(i, a);
            let on = *sel == n;
            let h = self.hover(i, over);
            let c = self.anim(i ^ 0x77, on as u32 as f32, if on { 90.0 } else { 160.0 });
            if h.max(c) > 0.01 { self.round(a, 6.0, Some(mix(mix(th.card, th.hover, h), th.acc_soft, c)), None); }
            self.text(a, items[n], 14.0, 400, mix(th.text, th.acc_text, c), Align::Center);
            self.ring(i, a, 6.0);
            if click && !on { picked = Some(n); }
            cx += w;
        }
        if let Some(n) = picked { *sel = n; }
        picked.is_some()
    }

    pub fn choice_width(&mut self, items: &[&str]) -> f32 { items.iter().map(|t| self.width(t, 14.0, 400).ceil() + 28.0).sum::<f32>() + 6.0 }

    pub fn check(&mut self, i: u32, a: R, on: bool) -> bool { self.check_some(i, a, a.x + (a.w - 18.0) / 2.0, on, on) }

    /// Casella in `x` dentro la zona cliccabile `a`. `some` senza `all`: solo una parte è scelta, e si vede un trattino al posto della spunta.
    pub fn check_some(&mut self, i: u32, a: R, x: f32, some: bool, all: bool) -> bool {
        let th = self.th;
        let (over, _, click) = self.hit(i, a);
        let b = r(x, a.y + (a.h - 18.0) / 2.0, 18.0, 18.0);
        let k = self.anim(i ^ 0x66, some as u32 as f32, 150.0);
        let h = self.hover(i, over);
        self.round(b, 5.0, Some(mix(th.card, th.acc, k)), Some((mix(mix(th.muted, th.text, h), th.acc, k), 1.0)));
        if k > 0.02 {
            // La spunta si disegna da sola, e togliendola torna indietro
            if all || !some { self.icon_drawn(crate::icons::CHECK, b.x + 2.0, b.y + 2.0, 14.0, th.on_acc, k); } else { self.round(r(b.x + 4.0, b.y + 8.0, 10.0, 2.0), 1.0, Some(th.on_acc), None); }
        }
        self.ring(i, b, 5.0);
        click
    }

    pub fn switch(&mut self, i: u32, x: f32, y: f32, on: bool) -> bool {
        let th = self.th;
        let a = r(x, y, 42.0, 24.0);
        let (over, down, click) = self.hit(i, a);
        let v = self.anim(i ^ 0x33, on as u32 as f32, 170.0);
        let (h, p) = (self.hover(i, over), self.press(i, down));
        self.round(a, 12.0, Some(mix(th.card, mix(th.acc, th.acc_hover, h), v)), Some((mix(mix(th.muted, th.text, h), th.acc, v), 1.0)));
        // Premuto, il pallino si allunga verso dove sta per andare
        let (z, w) = (14.0 + 4.0 * v, 4.0 * p);
        self.round(r(x + 5.0 + 16.0 * v - w * v, y + 12.0 - z / 2.0, z + w, z), 9.0, Some(mix(mix(th.muted, th.text, h), th.on_acc, v)), None);
        self.ring(i, a, 12.0);
        self.alive(i, a);
        click
    }

    pub fn progress(&mut self, a: R, v: f32) {
        let th = self.th;
        self.round(a, a.h / 2.0, Some(th.line), None);
        // Non si sa a che punto è: un pezzetto va avanti e indietro. Chi la usa deve continuare a ridisegnare
        if v < 0.0 {
            let w = (a.w * 0.3).min(90.0);
            let k = 0.5 - 0.5 * ((self.now.duration_since(*BORN).as_secs_f32()) * 0.55 * std::f32::consts::TAU).cos();
            return self.round(r(a.x + (a.w - w) * k, a.y, w, a.h), a.h / 2.0, Some(th.acc), None);
        }
        let i = id("avanzamento", (a.x * 7.0 + a.y * 131.0) as usize);
        // Avanza liscio; se torna indietro è un lavoro nuovo e riparte da capo
        if self.anims.get(&i).is_some_and(|o| v < *o - 0.02) { self.anims.insert(i, v); }
        let v = self.anim(i, v.clamp(0.0, 1.0), 260.0);
        let w = a.w * v;
        if w > 1.0 { self.round(r(a.x, a.y, w.max(a.h), a.h), a.h / 2.0, Some(th.acc), None); }
    }

    pub fn card(&mut self, a: R) {
        let th = self.th;
        self.round(a, 10.0, Some(th.card), Some((th.line, 1.0)));
    }

    /// Casella di testo nativa dentro una cornice disegnata. Ritorna il testo.
    pub fn edit(&mut self, i: u32, a: R, hint: &str, multi: bool) -> String { self.edit_as(i, a, hint, multi, false) }

    pub fn secret(&mut self, i: u32, a: R, hint: &str) -> String { self.edit_as(i, a, hint, false, true) }

    fn edit_as(&mut self, i: u32, a: R, hint: &str, multi: bool, secret: bool) -> String {
        let th = self.th;
        self.order.push(i);
        let on = self.focus == i;
        self.round(a, 8.0, Some(th.card), Some((th.line, 1.0)));
        self.halo(i, a, 8.0, th.acc_text, on);
        let inner = if multi { a.inset(10.0, 8.0) } else { r(a.x + 11.0, a.y + (a.h - 20.0) / 2.0, a.w - 22.0, 20.0) };
        let q = self.px_rect(inner);
        let f = self.font(14.0, 400, false);
        let parent = self.hwnd;
        let dark = th.dark;
        let e = self.edits.entry(i).or_insert_with(|| unsafe {
            let mut st = WS_CHILD | WINDOW_STYLE(if multi { ES_MULTILINE | ES_AUTOVSCROLL } else { ES_AUTOHSCROLL } as u32);
            // Nelle caselle basse la barra di scorrimento ruberebbe solo spazio
            if secret { st |= WINDOW_STYLE(ES_PASSWORD as u32); }
            if multi && a.h > 130.0 { st |= WS_VSCROLL; }
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), None, st, 0, 0, 10, 10, Some(parent), None, None, None).unwrap_or_default();
            SendMessageW(h, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(0)));
            SendMessageW(h, EM_SETLIMITTEXT, Some(WPARAM(100_000)), Some(LPARAM(0)));
            scrollbars(h, dark);
            let hw = wide(hint);
            SendMessageW(h, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(hw.as_ptr() as isize)));
            // Le caselle a più righe non hanno il suggerimento: lo scriviamo noi
            if multi && !hint.is_empty() { let old = SetWindowLongPtrW(h, GWLP_WNDPROC, hinted as *const () as isize); SetWindowLongPtrW(h, GWLP_USERDATA, Box::into_raw(Box::new((old, hw))) as isize); }
            Edit { hwnd: h, seen: false, placed: RECT::default() }
        });
        let hold = self.hold == Hold::All || (self.hold == Hold::New && e.placed != q);
        e.seen = !hold;
        unsafe {
            if !hold && e.placed != q {
                e.placed = q;
                let _ = SetWindowPos(e.hwnd, None, q.left, q.top, q.right - q.left, q.bottom - q.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
            let n = GetWindowTextLengthW(e.hwnd) as usize;
            let mut b = vec![0u16; n + 1];
            GetWindowTextW(e.hwnd, &mut b);
            let t = from_wide(&b);
            // Mentre la pagina entra la casella vera aspetta: la scritta la disegniamo noi, così non compare di colpo alla fine
            if hold && !secret {
                let (show, c) = if t.is_empty() { (hint, if multi { 0x8A858A } else { 0x6D6D6D }) } else { (t.as_str(), th.text) };
                let q = r(inner.x + if t.is_empty() { 1.0 } else { 0.0 }, inner.y, inner.w, inner.h);
                if multi { self.draw_text(q, show, 14.0, 400, false, c, DT_LEFT | DT_WORDBREAK); } else { self.draw_text(q, show, 14.0, 400, false, c, DT_LEFT | DT_SINGLELINE | DT_VCENTER); }
            }
            t
        }
    }

    /// La casella esiste solo dopo essere stata disegnata almeno una volta.
    pub fn edit_handle(&self, i: u32) -> Option<HWND> { self.edits.get(&i).map(|e| e.hwnd) }

    /// Elenco a scorrimento: `row` disegna la riga n nel rettangolo dato.
    pub fn list(&mut self, name: &str, a: R, n: usize, rh: f32, mut row: impl FnMut(&mut Ui, usize, R)) {
        let total = n as f32 * rh;
        let off = self.scroll(name, a, total, rh, true);
        let first = (off / rh) as usize;
        let last = (((off + a.h) / rh).ceil() as usize).min(n);
        for i in first..last {
            let y = a.y + i as f32 * rh - off;
            row(self, i, r(a.x, y, a.w - if total > a.h { 12.0 } else { 0.0 }, rh));
        }
        self.scrolled(name, a, total);
    }

    /// Come `list`, ma le righe hanno un nome: quelle che cambiano posto ci scivolano, le nuove sfumano dentro. `bg`: lo sfondo dietro.
    pub fn rows(&mut self, name: &str, a: R, keys: &[u32], rh: f32, bg: Color, mut row: impl FnMut(&mut Ui, usize, R)) {
        let n = keys.len();
        let total = n as f32 * rh;
        let off = self.scroll(name, a, total, rh, true);
        let was = self.rows.remove(&id(name, 1));
        let (k, step) = if self.motion { (1.0 - (-self.dt * 28.0).exp(), self.dt / 0.2) } else { (1.0, 1.0) };
        let mut now = HashMap::with_capacity(n);
        for (i, key) in keys.iter().enumerate() {
            let goal = i as f32 * rh;
            // La prima volta che si apre l'elenco sono già tutte al loro posto
            let (mut y, mut on) = was.as_ref().map_or((goal, 1.0), |w| w.get(key).copied().unwrap_or((goal, 0.0)));
            if (y - goal).abs() < 0.5 { y = goal; } else { y += (goal - y) * k; self.busy = true; }
            if on < 1.0 { on = (on + step).min(1.0); self.busy = true; }
            now.insert(*key, (y, on));
            let q = r(a.x, a.y + y - off, a.w - if total > a.h { 12.0 } else { 0.0 }, rh);
            if q.bottom() <= a.y || q.y >= a.bottom() { continue; }
            row(self, i, q);
            self.veil(q, bg, 1.0 - on);
        }
        self.rows.insert(id(name, 1), now);
        self.scrolled(name, a, total);
    }

    /// Apre una zona che scorre, alta `total`: ritorna di quanto è scesa. Si chiude con `scrolled`.
    /// `step`: quanto vale uno scatto. `keys`: risponde anche alle frecce.
    pub fn scroll(&mut self, name: &str, a: R, total: f32, step: f32, keys: bool) -> f32 {
        let key = id(name, 0);
        let max = (total - a.h).max(0.0);
        let mut aim = self.scroll.get(&key).copied().unwrap_or(0.0);
        if a.has(self.mouse) { aim -= self.input.wheel * step * 2.0; }
        if keys { aim += self.input.key_scroll * step; }
        aim = aim.clamp(0.0, max);
        self.scroll.insert(key, aim);
        // `aim` è dove si vuole arrivare; quello che si vede ci scivola sopra
        let v = self.anims.entry(key ^ 0x5C80).or_insert(aim);
        if !self.motion || self.active == id(name, usize::MAX) || (*v - aim).abs() < 0.6 { *v = aim; } else { *v += (aim - *v) * (1.0 - (-self.dt * 22.0).exp()); self.busy = true; }
        let off = (v.clamp(0.0, max) * self.s).round() / self.s;
        self.chase = None;
        if max > 0.0 { self.set_clip(Some(a)); }
        off
    }

    /// Chiude la zona e disegna la barra a destra, se serve.
    pub fn scrolled(&mut self, name: &str, a: R, total: f32) {
        self.set_clip(None);
        let max = total - a.h;
        if max <= 0.0 { return; }
        let (key, grab) = (id(name, 0), id(name, usize::MAX));
        let off = self.anims.get(&(key ^ 0x5C80)).copied().unwrap_or(0.0).clamp(0.0, max);
        let mut to = self.scroll.get(&key).copied().unwrap_or(0.0);
        if let Some(q) = self.chase.take() {
            if q.y < a.y + 8.0 { to = (off - (a.y + 8.0 - q.y)).max(0.0); } else if q.bottom() > a.bottom() - 8.0 { to = (off + q.bottom() - a.bottom() + 8.0).min(max); }
            self.busy = true;
        }
        // Sottile finché non serve, si allarga sotto il mouse
        let near = self.under(r(a.right() - 13.0, a.y, 13.0, a.h)) || self.active == grab;
        let wide = self.hover(grab, near);
        let track = r(a.right() - 7.0 - 2.0 * wide, a.y + 3.0, 4.0 + 3.0 * wide, a.h - 6.0);
        let h = (a.h / total * track.h).max(28.0);
        let zone = r(a.right() - 13.0, a.y, 13.0, a.h);
        if zone.has(self.mouse) && self.input.press { self.active = grab; }
        if self.active == grab && self.input.mouse.is_some() {
            to = ((self.mouse.1 - track.y - h / 2.0) / (track.h - h) * max).clamp(0.0, max);
        }
        let off = if self.active == grab { to } else { off };
        let c = mix(self.th.line, self.th.muted, wide);
        self.round(r(track.x, track.y + off / max * (track.h - h), track.w, h), 3.0, Some(c), None);
        self.scroll.insert(key, to);
    }

    /// Sposta una zona di `by`, per esempio mentre si trascina qualcosa verso il suo bordo.
    pub fn scroll_by(&mut self, name: &str, by: f32) { *self.scroll.entry(id(name, 0)).or_insert(0.0) += by * self.dt * 60.0; self.busy = true; }

    pub fn scroll_top(&mut self, name: &str) { let k = id(name, 0); self.scroll.remove(&k); self.anims.remove(&(k ^ 0x5C80)); }

    /// Quadrettatura del QR, a pixel interi.
    pub fn qr(&mut self, a: R, n: usize, dark: impl Fn(usize, usize) -> bool) {
        self.round(a, 10.0, Some(0xFFFFFF), Some((self.th.line, 1.0)));
        let q = self.px_rect(a);
        let cell = (q.right - q.left) / (n as i32 + 8);
        let off = (q.right - q.left - cell * n as i32) / 2;
        unsafe {
            self.gdi = true;
            let b = HBRUSH(GetStockObject(BLACK_BRUSH).0);
            for y in 0..n {
                for x in 0..n {
                    if dark(x, y) {
                        let (l, t) = (q.left + off + x as i32 * cell, q.top + off + y as i32 * cell);
                        FillRect(self.dc, &RECT { left: l, top: t, right: l + cell, bottom: t + cell }, b);
                    }
                }
            }
        }
    }

    /// Immagine BGRA stirata nel rettangolo.
    pub fn image(&mut self, a: R, w: i32, h: i32, px: &[u8]) {
        if w < 1 || h < 1 || px.len() < (w * h * 4) as usize { return; }
        let q = self.px_rect(a);
        let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        unsafe {
            self.gdi = true;
            SetStretchBltMode(self.dc, HALFTONE);
            StretchDIBits(self.dc, q.left, q.top, q.right - q.left, q.bottom - q.top, 0, 0, w, h, Some(px.as_ptr() as *const _), &bi, DIB_RGB_COLORS, SRCCOPY);
        }
    }

    /// L'onda (o la striscia dei fotogrammi) con il pezzo scelto: due bordi da trascinare, il pezzo che si sposta
    /// intero, un clic per mettere il cursore. Con `zoom` la rotella ingrandisce. Il contenuto lo disegna chi chiama,
    /// prima, secondo `view` (inizio e durata di quello che si vede).
    #[allow(clippy::too_many_arguments)]
    pub fn wave(&mut self, name: &str, a: R, secs: f64, view: &mut (f64, f64), from: f64, to: f64, zoom: bool, pos: f64) -> Waved {
        let th = self.th;
        let mut out = Waved::None;
        if view.1 <= 0.0 || view.1 > secs { *view = (0.0, secs); }
        let fine = crate::cut::fine(view.1);
        let step = if view.1 < 30.0 { 0.01 } else if fine { 0.1 } else { 1.0 };
        let min = 0.1f64.min(secs);
        if zoom && a.has(self.mouse) && self.input.wheel != 0.0 {
            let k = ((self.mouse.0 - a.x) / a.w).clamp(0.0, 1.0) as f64;
            let at = view.0 + k * view.1;
            let len = (view.1 * 0.75f64.powf(self.input.wheel as f64)).clamp(2.0f64.min(secs), secs);
            *view = ((at - k * len).clamp(0.0, secs - len), len);
            self.busy = true;
        }
        let v = *view;
        let x = |t: f64| a.x + ((t - v.0) / v.1) as f32 * a.w;
        let time = |px: f32| v.0 + ((px - a.x) / a.w) as f64 * v.1;
        let snap = |t: f64| (t / step).round() * step;
        // Fuori dal pezzo scelto si vede spento
        for (l, rr) in [(a.x, x(from).clamp(a.x, a.right())), (x(to).clamp(a.x, a.right()), a.right())] {
            if rr - l > 0.5 { self.shade(r(l, a.y, rr - l, a.h), if th.dark { 0x000000 } else { 0xFFFFFF }, 175); }
        }
        let (l, rr) = (x(from).clamp(a.x, a.right()), x(to).clamp(a.x, a.right()));
        // Il pezzo scelto è colorato e dice dove inizia e dove finisce
        if rr > l {
            self.shade(r(l, a.y, rr - l, a.h), th.acc, 55);
            self.fill(r(l, a.y, rr - l, 3.0), th.acc); self.fill(r(l, a.bottom() - 3.0, rr - l, 3.0), th.acc);
        }
        let (body, grip, ids) = (id(name, 2), id(name, 4), [id(name, 0), id(name, 1)]);
        for (n, (i, t)) in ids.into_iter().zip([from, to]).enumerate() {
            let hx = if n == 0 { x(t) - 20.0 } else { x(t) };
            let shown = hx > a.x - 21.0 && hx < a.right() + 1.0;
            let h = r(hx, a.y - 4.0, 20.0, a.h + 8.0);
            self.order.push(i);
            let over = shown && self.under(h.inset(-6.0, -4.0));
            if over || self.active == i { self.hand = true; }
            if over && self.input.press && self.active == 0 { self.active = i; self.show_focus = false; self.set_focus(i); self.grab = (self.mouse.0, from, to, false); self.magnet = Some(pos).filter(|p| x(*p) - x(t) > 8.0 || x(t) - x(*p) > 8.0); }
            if shown {
                let lit = self.hover(i, over || self.active == i);
                self.round(h.inset(-lit, -lit), 5.0, Some(mix(th.acc, th.acc_hover, lit)), None);
                for d in [-2.5, 1.0] { self.fill(r(h.x + h.w / 2.0 + d, h.y + h.h / 2.0 - 8.0, 1.5, 16.0), th.on_acc); }
                self.ring(i, h, 5.0);
            }
            // Da tastiera: frecce su e giù
            let keys = if self.focus == i { self.input.key_scroll as f64 * step } else { 0.0 };
            let drag = self.active == i && self.input.mouse.is_some() && (self.mouse.0 - self.grab.0).abs() > 0.5;
            if drag { self.grab.3 = true; }
            // Un clic sul bordo, senza spostarlo, porta lì il cursore
            if self.active == i && self.input.release && !self.grab.3 { out = Waved::Cursor(t); }
            if drag || keys != 0.0 {
                // Il bordo segue la mano da dove l'ha preso, senza saltare
                let (at, f0, t0, _) = self.grab;
                let t = if drag {
                    let t = if n == 0 { f0 } else { t0 } + ((self.mouse.0 - at) / a.w) as f64 * v.1;
                    self.magnet.filter(|p| (x(*p) - x(t)).abs() < 7.0).unwrap_or_else(|| snap(t))
                } else { snap(t + keys) };
                out = if n == 0 { Waved::Range(t.clamp(0.0, (to - min).max(0.0)), to) } else { Waved::Range(from, t.clamp((from + min).min(secs), secs)) };
            }
        }
        // La linguetta sotto sposta il pezzo intero: c'è solo se c'è dove spostarlo
        if to - from < secs - 0.05 && rr - l >= 24.0 {
            let tab = r((l + rr) / 2.0 - 34.0, a.bottom() - 9.0, 68.0, 20.0);
            let over = self.under(tab.inset(-4.0, -4.0));
            if over || self.active == grip { self.hand = true; }
            if over && self.input.press && self.active == 0 { self.active = grip; self.set_focus(0); self.grab = (self.mouse.0, from, to, false); }
            let lit = self.hover(grip, over || self.active == grip);
            self.round(tab.inset(-lit, -lit), 10.0, Some(mix(th.acc, th.acc_hover, lit)), None);
            for d in [-6.0, 0.0, 6.0] { self.fill(r(tab.x + tab.w / 2.0 + d - 1.0, tab.y + 7.0, 3.0, 6.0), th.on_acc); }
        }
        if self.active == grip && (self.mouse.0 - self.grab.0).abs() > 0.5 {
            let (at, f0, t0, _) = self.grab;
            let f = snap(f0 + ((self.mouse.0 - at) / a.w) as f64 * v.1).clamp(0.0, (secs - (t0 - f0)).max(0.0));
            out = Waved::Range(f, f + (t0 - f0));
        }
        // Ovunque altro: si va lì, e tenendo premuto si scorre
        let touch = r(a.x - 20.0, a.y - 18.0, a.w + 40.0, a.h + 18.0);
        if self.under(touch) && self.input.press && self.active == 0 { self.active = body; self.set_focus(0); }
        if self.under(touch) || self.active == body { self.hand = true; }
        if self.active == body {
            // Vicino a un bordo ci si aggancia, da fuori per tutta la maniglia: a mano il punto esatto non si prende
            let m = self.mouse.0;
            let near = |t: f64, out: f32, inn: f32| { let d = m - x(t); (d >= -out && d <= inn).then_some((d.abs(), t)) };
            let edge = [near(from, 22.0, 10.0), near(to, 10.0, 22.0)].into_iter().flatten().min_by(|p, q| p.0.total_cmp(&q.0));
            out = Waved::Cursor(edge.map_or_else(|| snap(time(m)).clamp(0.0, secs), |e| e.1));
        }
        // Il punto in cui si è: una riga con un pomello sopra, da prendere
        let pos = match out { Waved::Cursor(t) => t, _ => pos };
        if pos >= v.0 && pos <= v.0 + v.1 {
            let px = x(pos);
            self.fill(r(px - 1.5, a.y - 8.0, 3.0, a.h + 11.0), th.text);
            let big = if self.active == body { 2.0 } else { 0.0 };
            self.round(r(px - 9.0 - big, a.y - 19.0 - big, 18.0 + big * 2.0, 18.0 + big * 2.0), 9.0 + big, Some(th.text), None);
            // Il tempo accanto al pomello; vicino al bordo destro passa dall'altra parte
            let (tx, al) = if px > a.right() - 80.0 { (px - 84.0, Align::Right) } else { (px + 12.0, Align::Left) };
            self.text(r(tx, a.y - 18.0, 72.0, 16.0), &crate::cut::read(pos, fine), 12.5, 600, th.text, al);
        }
        // Trascinando fino al limite della vista, l'onda scorre da sola
        if v.1 < secs && (self.active == body || self.active == grip || ids.contains(&self.active)) {
            let push = if self.mouse.0 > a.right() - 6.0 { 1.0 } else if self.mouse.0 < a.x + 6.0 { -1.0 } else { 0.0 };
            if push != 0.0 {
                let by = push * v.1 * self.dt as f64 * 0.8;
                let start = (v.0 + by).clamp(0.0, secs - v.1);
                if start != v.0 { view.0 = start; self.grab.0 -= ((start - v.0) / v.1) as f32 * a.w; self.busy = true; }
            }
        }
        // La barretta per scorrere, solo da ingrandita
        if v.1 < secs {
            let i = id(name, 3);
            let track = r(a.x, a.bottom() + 28.0, a.w, 6.0);
            let w = (a.w * (v.1 / secs) as f32).max(24.0);
            let thumb = r(track.x + (track.w - w) * (v.0 / (secs - v.1)) as f32, track.y, w, track.h);
            if self.under(track.inset(0.0, -4.0)) && self.input.press && self.active == 0 {
                self.active = i;
                self.grab = (if thumb.inset(0.0, -4.0).has(self.mouse) { self.mouse.0 - thumb.x } else { w / 2.0 }, 0.0, 0.0, false);
            }
            if self.active == i {
                let k = ((self.mouse.0 - self.grab.0 - track.x) / (track.w - w).max(1.0)).clamp(0.0, 1.0) as f64;
                view.0 = k * (secs - v.1);
                self.busy = true;
            }
            self.round(track, 3.0, Some(th.line), None);
            self.round(thumb, 3.0, Some(th.muted), None);
        }
        out
    }

    /// Una zona dove si sceglie un punto tenendo premuto: ritorna dove, da 0 a 1 in largo e in alto, e se si è appena lasciato.
    pub fn pad(&mut self, i: u32, a: R) -> (Option<(f32, f32)>, bool) {
        let over = self.under(a) && self.clip.is_none_or(|c| self.under(c));
        if over || self.active == i { self.hand = true; }
        if over && self.input.press { self.active = i; self.show_focus = false; self.set_focus(i); }
        if self.active != i { return (None, false); }
        let at = |v: f32, from: f32, long: f32| ((v - from) / long).clamp(0.0, 1.0);
        (self.input.mouse.map(|m| (at(m.0, a.x, a.w), at(m.1, a.y, a.h))), self.input.release)
    }

    /// La fila dei colori pronti da `x`, e in fondo la tavolozza. Ritorna dove sta il mouse e cosa si è cliccato: il
    /// numero in `ACCENTS`, o `ACCENTS.len()` per la tavolozza.
    pub fn swatches(&mut self, x: f32, y: f32, accent: Color, open: bool) -> (Option<usize>, Option<usize>) {
        let th = self.th;
        let own = ACCENTS.iter().all(|a| a.1 != accent);
        let (mut hovered, mut clicked) = (None, None);
        for n in 0..=ACCENTS.len() {
            let a = r(x + n as f32 * SWATCH, y, 28.0, 28.0);
            let i = id("acc", n);
            let (over, _, click) = self.hit(i, a);
            let ready = ACCENTS.get(n);
            let on = ready.map_or(own, |c| c.1 == accent);
            let k = self.anim(i ^ 0x66, on as u32 as f32, 180.0);
            let c = ready.map_or(accent, |c| c.1);
            if ready.is_some() { self.round(a, 14.0, Some(c), None); } else {
                // L'ultimo è la tavolozza: tutti i colori in giro, e in mezzo quello scelto se non è tra i pronti
                self.field(a, 14.0, |x, y| { let (x, y) = (x - 0.5, y - 0.5); hsv(y.atan2(x) / std::f32::consts::TAU + 0.5, (x.hypot(y) * 2.6).min(0.85), 1.0) });
                if k > 0.02 { let z = 4.0 + 10.0 * (1.0 - k); self.round(a.inset(z, z), 14.0, Some(c), Some((th.card, 1.5))); }
            }
            if k > 0.02 { let z = if ready.is_some() { 16.0 } else { 12.0 }; self.icon_drawn(crate::icons::CHECK, a.x + (28.0 - z) / 2.0, a.y + (28.0 - z) / 2.0, z, ink(c), k); }
            let near = over || (self.show_focus && self.focus == i) || (ready.is_none() && open);
            self.halo(i, a.inset(-3.0, -3.0), 17.0, th.muted, near);
            if over { hovered = Some(n); }
            if click { clicked = Some(n); }
        }
        (hovered, clicked)
    }

    /// Il quadro con forza e luce, e sotto la striscia delle tinte. `at` è il punto scelto, e segue `accent` se è
    /// cambiato altrove. Ritorna il colore sotto la mano mentre si trascina, e se si è appena lasciato.
    pub fn tint(&mut self, q: R, at: &mut (f32, f32, f32), accent: Color) -> (Option<Color>, bool) {
        // La tinta si tiene anche quando il colore diventa grigio
        if hsv(at.0, at.1, at.2) != accent { let n = to_hsv(accent); *at = (if n.1 == 0.0 { at.0 } else { n.0 }, n.1, n.2); }
        let (mut h, mut s, mut v) = *at;
        let box_ = r(q.x, q.y, q.w, q.h - 28.0);
        let strip = r(q.x, box_.bottom() + 12.0, q.w, 16.0);
        let (spot, end) = self.pad(id("tinta-quadro", 0), box_);
        if let Some(p) = spot { (s, v) = (p.0, 1.0 - p.1); }
        let (go, stop) = self.pad(id("tinta-striscia", 0), strip);
        // Il fondo della striscia è di nuovo rosso, come l'inizio
        if let Some(p) = go { h = p.0.min(0.9999); }
        self.field(box_, 8.0, |x, y| hsv(h, x, 1.0 - y));
        self.field(strip, 8.0, |x, _| hsv(x.min(0.9999), 0.9, 1.0));
        let c = hsv(h, s, v);
        // Un anello bianco con un filo scuro intorno si vede su qualsiasi colore
        let mut ring = |x: f32, y: f32, c: Color| {
            self.round(r(x - 9.0, y - 9.0, 18.0, 18.0), 9.0, Some(0x1E1C20), None);
            self.round(r(x - 8.0, y - 8.0, 16.0, 16.0), 8.0, Some(c), Some((0xFFFFFF, 2.5)));
        };
        ring((box_.x + s * box_.w).clamp(box_.x + 8.0, box_.right() - 8.0), (box_.y + (1.0 - v) * box_.h).clamp(box_.y + 8.0, box_.bottom() - 8.0), c);
        ring((strip.x + h * strip.w).clamp(strip.x + 8.0, strip.right() - 8.0), strip.y + 8.0, hsv(h, 0.9, 1.0));
        *at = (h, s, v);
        ((spot.is_some() || go.is_some()).then_some(c), end || stop)
    }

    /// Un riquadro dagli angoli tondi dove ogni punto ha il suo colore: `f` riceve la posizione da 0 a 1.
    pub fn field(&mut self, a: R, rad: f32, f: impl Fn(f32, f32) -> Color) {
        self.ready();
        let (q, s) = (self.sides(a), self.s);
        self.paint.field(q, rad * s, f);
    }

    /// Da qui in poi forme e icone si disegnano velate: 1 è pieno. Le scritte no: quelle si sfumano col colore.
    pub fn fade(&mut self, k: f32) { self.paint.fade = (k.clamp(0.0, 1.0) * 256.0) as u32; }
    pub fn mouse_at(&self) -> (f32, f32) { self.mouse }
    pub fn move_mouse(&mut self, m: (f32, f32)) { self.mouse = m; }

    fn shade(&mut self, a: R, c: Color, alpha: u32) {
        self.ready();
        let q = self.sides(a);
        self.paint.rect(q, c, alpha + (alpha >> 7));
    }

    pub fn mouse(&self) -> (f32, f32) { self.mouse }

    /// Il mouse è dentro `a`? Chi disegna diverso a seconda di dove sta lo chiede da qui.
    pub fn under(&mut self, a: R) -> bool { self.watched.push(a); a.has(self.mouse) }

    /// Da quando si è disegnato, il mouse è entrato o uscito da una zona, o sta tenendo premuto qualcosa.
    pub fn mouse_changes(&self) -> bool { self.active != 0 || self.watched.iter().any(|a| a.has(self.drawn_at) != a.has(self.mouse)) }
    /// Dimentica cosa era premuto: il rilascio non conterà come clic
    pub fn let_go(&mut self) { self.active = 0; }
    pub fn dragging(&self) -> bool { self.active != 0 }

    pub fn app_icon(&mut self, x: f32, y: f32, z: f32, ic: HICON) {
        let q = self.px_rect(r(x, y, z, z));
        unsafe {
            self.gdi = true;
            let _ = DrawIconEx(self.dc, q.left, q.top, ic, q.right - q.left, q.bottom - q.top, 0, None, DI_NORMAL);
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        self.release();
        unsafe {
            for (_, f) in self.fonts.drain() { let _ = DeleteObject(f.into()); }
            if !self.brush.is_invalid() { let _ = DeleteObject(self.brush.into()); }
        }
    }
}

/// Posa sullo schermo una finestrella con l'ombra: quello che ha disegnato `ui`, all'opacità `alpha`.
pub fn lay(h: HWND, ui: &mut Ui, at: Option<POINT>, alpha: f32) {
    let z = SIZE { cx: ui.px.0, cy: ui.px.1 };
    unsafe { let _ = UpdateLayeredWindow(h, None, at.as_ref().map(|p| p as *const _), Some(&z), Some(ui.canvas()), Some(&POINT::default()), COLORREF(0), Some(&blend(alpha)), ULW_ALPHA); }
}

fn blend(alpha: f32) -> BLENDFUNCTION { BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (255.0 * alpha.clamp(0.0, 1.0)) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() } }

/// Cambia solo opacità e posto di una finestrella già disegnata: non costa quasi niente.
pub fn veil_window(h: HWND, at: Option<POINT>, alpha: f32) {
    unsafe { let _ = UpdateLayeredWindow(h, None, at.as_ref().map(|p| p as *const _), None, None, None, COLORREF(0), Some(&blend(alpha)), ULW_ALPHA); }
}

const OUT: f32 = 110.0;

/// Chiude una finestrella lasciandola svanire da sola: da subito non prende più né clic né tasti. `plain`: opaca, senza ombra.
pub fn fade_away(h: HWND, plain: bool) {
    unsafe {
        if !motion() || !IsWindowVisible(h).as_bool() { let _ = DestroyWindow(h); return; }
        SetWindowLongPtrW(h, GWL_EXSTYLE, GetWindowLongPtrW(h, GWL_EXSTYLE) | WS_EX_TRANSPARENT.0 as isize);
        // Nella memoria della finestra: quando è iniziato e di che tipo è
        SetWindowLongPtrW(h, GWLP_USERDATA, (windows::Win32::System::SystemInformation::GetTickCount64() as isize) << 1 | plain as isize);
        SetTimer(Some(h), 1, 15, Some(fading));
    }
}

unsafe extern "system" fn fading(h: HWND, _: u32, _: usize, _: u32) {
    let d = GetWindowLongPtrW(h, GWLP_USERDATA);
    let t = (windows::Win32::System::SystemInformation::GetTickCount64() as isize - (d >> 1)) as f32 / OUT;
    if t >= 1.0 { let _ = DestroyWindow(h); }
    else if d & 1 == 1 { let _ = SetLayeredWindowAttributes(h, COLORREF(0), (255.0 * (1.0 - t)) as u8, LWA_ALPHA); }
    else { veil_window(h, None, 1.0 - t); }
}

unsafe extern "system" fn hinted(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some((old, hint)) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *const (isize, Vec<u16>)).as_ref() else { return DefWindowProcW(h, m, wp, lp) };
    let r = CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(*old), h, m, wp, lp);
    if (m == WM_PAINT || m == WM_PRINTCLIENT) && GetWindowTextLengthW(h) == 0 {
        let dc = if m == WM_PAINT { GetDC(Some(h)) } else { HDC(wp.0 as *mut _) };
        let f = SendMessageW(h, WM_GETFONT, None, None);
        let old = SelectObject(dc, HGDIOBJ(f.0 as *mut _));
        let mut q = RECT::default();
        SendMessageW(h, EM_GETRECT, None, Some(LPARAM(&mut q as *mut _ as isize)));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x8A858A));
        let mut t = hint[..hint.len() - 1].to_vec();
        q.left += 1;
        DrawTextW(dc, &mut t, &mut q, DT_LEFT | DT_WORDBREAK | DT_NOPREFIX);
        SelectObject(dc, old);
        if m == WM_PAINT { ReleaseDC(Some(h), dc); }
    }
    r
}

fn scrollbars(h: HWND, dark: bool) {
    unsafe { let _ = SetWindowTheme(h, if dark { w!("DarkMode_Explorer") } else { w!("Explorer") }, None); }
}

pub fn show_password(h: HWND, on: bool) {
    unsafe {
        let want = if on { 0 } else { 0x25CF };
        if SendMessageW(h, EM_GETPASSWORDCHAR, None, None).0 != want {
            SendMessageW(h, EM_SETPASSWORDCHAR, Some(WPARAM(want as usize)), None);
            let _ = InvalidateRect(Some(h), None, true);
        }
    }
}

pub fn set_edit_text(h: HWND, t: &str) {
    let w = wide(t);
    unsafe {
        let _ = SetWindowTextW(h, PCWSTR(w.as_ptr()));
        // Ctrl+Z non deve riportare indietro quello che c'era prima
        SendMessageW(h, EM_EMPTYUNDOBUFFER, None, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn il_mouse_ridisegna_solo_se_cambia_qualcosa() {
        let mut ui = Ui::bare(HWND::default(), 1.0, theme(false, ACCENTS[0].1, false));
        ui.move_mouse((5.0, 5.0));
        ui.drawn_at = ui.mouse;
        assert!(!ui.under(r(10.0, 10.0, 20.0, 20.0)));
        ui.move_mouse((8.0, 8.0));
        assert!(!ui.mouse_changes());
        ui.move_mouse((15.0, 15.0));
        assert!(ui.mouse_changes());
        ui.move_mouse((8.0, 8.0));
        ui.active = 1;
        assert!(ui.mouse_changes());
    }

    #[test]
    fn ogni_colore_si_legge() {
        for dark in [false, true] {
            let extra = [0x000000, 0xFFFFFF, 0x808080, 0xFFFF00, 0x00FF00, 0x0000FF, 0xFF00FF, 0x1C1B1E, 0x272529, 0xFCFBFB, 0xFFC0CB];
            let all = (0..36).flat_map(|h| [0.2, 0.6, 1.0].into_iter().flat_map(move |s| [0.1, 0.5, 1.0].map(|v| hsv(h as f32 / 36.0, s, v))));
            for c in all.chain(extra).chain(ACCENTS.map(|a| a.1)) {
                for tinted in [false, true] {
                    let t = theme(dark, c, tinted);
                    assert!(contrast(t.on_acc, t.acc) >= 3.4, "scritta sul pulsante {c:06X} {dark}");
                    assert!(contrast(t.acc_text, t.acc_soft) >= 4.4, "scritta sul tenue {c:06X} {dark}");
                    assert!(contrast(t.acc_text, t.card) >= 4.4, "scritta sulla scheda {c:06X} {dark}");
                    assert!(contrast(t.acc, t.bg) >= 1.4, "pulsante sullo sfondo {c:06X} {dark}");
                    for (n, under) in [t.bg, t.side, t.card, t.hover].into_iter().enumerate() {
                        assert!(contrast(t.text, under) >= 4.5, "scritta su {n} {c:06X} {dark} {tinted}");
                        assert!(contrast(t.muted, under) >= 4.4, "grigio su {n} {c:06X} {dark} {tinted}");
                    }
                    assert!(contrast(t.err, t.card).min(contrast(t.ok, t.card)) >= 4.4, "esito {c:06X} {dark} {tinted}");
                }
            }
            // Finché si può resta esattamente quello scelto
            assert_eq!([false, true].map(|t| theme(dark, 0x18A0A0, t).acc), [0x18A0A0; 2]);
        }
    }

    #[test]
    fn andata_e_ritorno() {
        for c in [0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xD73384, 0x123456, 0x808080, 0x01FE7F] {
            let (h, s, v) = to_hsv(c);
            assert_eq!(hsv(h, s, v), c, "{c:06X}");
        }
    }
}
