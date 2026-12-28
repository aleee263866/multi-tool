//! I riquadri sospesi sopra tutto: il menu del tasto destro e quelli dei pulsanti in basso a sinistra.
//! Sono una finestrella a parte, con angoli tondi e ombra disegnati da noi. Esiste solo mentre si vede.
use crate::icons as ic;
use crate::icons::P;
use crate::ui::*;
use crate::update;
use crate::win;
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Spazio intorno al riquadro per l'ombra
const M: f32 = 20.0;
const PAD: f32 = 5.0;
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
const NEWS_W: f32 = 340.0;
const LOOK_W: f32 = 6.0 * SWATCH + 28.0 + 36.0;
/// Alto quanto tema, colori pronti e sfondo colorato, e quanto cresce con la tavolozza
const LOOK_H: f32 = 206.0;
const TINT_H: f32 = 186.0;
/// Righe degli ultimi file: quanto sono alte, e quante se ne vedono senza scorrere
const FILE: f32 = 50.0;
const SEEN: usize = 6;

// Le scelte del riquadro di tema e colore, nel byte in alto; sotto c'è il numero del tema o il colore
pub const THEME: u32 = 1 << 24;
pub const ACCENT: u32 = 2 << 24;
pub const TINT: u32 = 3 << 24;
pub const TINT_DONE: u32 = 4 << 24;
/// Sfondo colorato: sotto c'è 1 se va acceso
pub const TINTED: u32 = 5 << 24;
// Quelle degli ultimi file; sotto c'è il numero della riga
pub const OPEN: u32 = 1 << 24;
pub const COPY: u32 = 2 << 24;
pub const REVEAL: u32 = 3 << 24;
pub const EMPTY: u32 = 4 << 24;

/// Una voce del menu. `icon` vuota: il logo.
pub struct Item { pub n: u32, pub text: Cow<'static, str>, pub icon: &'static [P], pub key: String, pub on: bool, pub line: bool }

pub fn item(n: u32, text: impl Into<Cow<'static, str>>, icon: &'static [P]) -> Item { Item { n, text: text.into(), icon, key: String::new(), on: true, line: false } }

/// A che punto sono gli aggiornamenti.
#[derive(Clone, PartialEq)]
pub enum News {
    /// Mai chiesto in questa sessione
    Unknown,
    Asking,
    Latest,
    Silent,
    /// Numero, peso, novità, perché l'ultimo tentativo non è riuscito
    Out(String, u64, String, Option<String>),
    /// Cosa sta facendo, avanzamento
    Busy(String, f32),
    Ready(&'static str),
    Failed(String),
}

/// Tema e colore come sono adesso. `theme`: 0 come Windows, 1 chiaro, 2 scuro.
#[derive(Clone, Copy)]
pub struct Look { pub theme: usize, pub accent: Color, pub tinted: bool, pub th: Theme }

/// Un lavoro finito: il suo numero, l'icona, il nome del file e da dove viene.
pub struct Row { pub n: u32, pub icon: &'static [P], pub name: String, pub sub: String }

/// Come leggere dall'app quello che il riquadro mostra mentre è aperto.
#[derive(Clone, Copy)]
enum Ask { News(fn() -> News), Look(fn() -> Look) }
enum Fresh { News(News), Look(Look) }

enum Body {
    Menu { items: Vec<Item>, at: Option<usize>, logo: HICON },
    /// Da quando si vede la risposta, e se il mouse è lì sopra non si chiude da solo
    News { look: fn() -> News, last: News, since: Instant },
    /// Il punto scelto nella tavolozza, e se è aperta
    Look { look: fn() -> Look, last: Look, at: (f32, f32, f32), wide: bool },
    Files(Vec<Row>),
}

/// Il punto a cui sta attaccato, sullo schermo: l'angolo in alto a sinistra di un menu, quello in basso di un riquadro.
struct Float { hwnd: HWND, ui: Ui, body: Body, at: POINT, up: bool, born: Instant, leaving: Option<Instant>, down: bool, cursor: POINT, done: fn(HWND, u32) }

thread_local! {
    static FLOAT: RefCell<Option<Float>> = const { RefCell::new(None) };
    static SHOWN: Cell<isize> = const { Cell::new(0) };
}

pub fn register() {
    unsafe {
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(None).unwrap_or_default().into(), lpszClassName: w!("MultiToolFloat"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&wc);
    }
}

pub fn is_open() -> bool { SHOWN.with(|s| s.get()) != 0 }
pub fn owns(h: HWND) -> bool { is_open() && h.0 as isize == SHOWN.with(|s| s.get()) }

/// Menu nel punto `at` dello schermo. `done` riceve il numero della voce scelta, o 0. `first`: aperto da tastiera, la prima voce è già pronta.
pub fn menu(h: HWND, s: f32, th: Theme, accent: Color, items: Vec<Item>, at: POINT, first: bool, done: fn(HWND, u32)) {
    let logo = if items.iter().any(|i| i.icon.is_empty()) { win::logo((18.0 * s).round() as i32, accent) } else { HICON::default() };
    open(h, s, th, Body::Menu { at: first.then_some(0), items, logo }, at, false, done);
}

/// Riquadro degli aggiornamenti, che cresce verso l'alto da `at`.
pub fn news(h: HWND, s: f32, th: Theme, at: POINT, look: fn() -> News, done: fn(HWND, u32)) {
    open(h, s, th, Body::News { look, last: look(), since: Instant::now() }, at, true, done);
}

/// Tema e colore: l'app cambia sotto gli occhi mentre si sceglie.
pub fn look(h: HWND, s: f32, at: POINT, look: fn() -> Look, done: fn(HWND, u32)) {
    let last = look();
    open(h, s, last.th, Body::Look { look, last, at: to_hsv(last.accent), wide: false }, at, true, done);
}

/// Gli ultimi file fatti con l'app.
pub fn files(h: HWND, s: f32, th: Theme, at: POINT, rows: Vec<Row>, done: fn(HWND, u32)) { open(h, s, th, Body::Files(rows), at, true, done); }

fn open(h: HWND, s: f32, th: Theme, body: Body, at: POINT, up: bool, done: fn(HWND, u32)) {
    close(0);
    unsafe {
        // Legata alla finestra solo se quella si vede: con una finestra ridotta a icona sparirebbe anche questa
        let owner = (IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool()).then_some(h);
        let Ok(hwnd) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("MultiToolFloat"), w!("Multi-Tool"), WS_POPUP, at.x, at.y, 1, 1, owner, None, None, None) else { return };
        SHOWN.with(|s| s.set(hwnd.0 as isize));
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        FLOAT.with(|f| *f.borrow_mut() = Some(Float { hwnd, ui: Ui::bare(hwnd, s, th), body, at, up, born: Instant::now(), leaving: None, down: false, cursor, done }));
        render(Input::default());
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        // Un clic fuori arriva qui: chiude e basta, senza premere quello che c'è sotto
        SetCapture(hwnd);
    }
}

/// Chiude il riquadro aperto e dice com'è andata: 0 se non si è scelto niente.
pub fn close(choice: u32) {
    let Some(f) = FLOAT.with(|f| f.try_borrow_mut().ok().and_then(|mut f| f.take())) else { return };
    SHOWN.with(|s| s.set(0));
    let main = HWND(crate::job::MAIN.load(std::sync::atomic::Ordering::Relaxed) as *mut _);
    unsafe {
        let _ = ReleaseCapture();
        // Svanisce da solo; la finestra sotto torna subito quella attiva
        if GetForegroundWindow() == f.hwnd && IsWindowVisible(main).as_bool() && !IsIconic(main).as_bool() { let _ = SetForegroundWindow(main); }
        fade_away(f.hwnd, false);
        // Intanto la barra del titolo sembrava ancora attiva: ora torna a dire il vero
        if GetForegroundWindow() != main { SendMessageW(main, WM_NCACTIVATE, Some(WPARAM(0)), Some(LPARAM(0))); }
    }
    if let Body::Menu { logo, .. } = f.body { win::free_icon(logo); }
    (f.done)(main, choice);
}

/// Qualcosa è cambiato fuori: si ridisegna.
pub fn refresh() { if is_open() { render(Input::default()); } }

/// Un fotogramma, con quello che ha fatto l'utente. Se è una scelta, la esegue.
fn render(i: Input) {
    // Prima di prendere il riquadro: `look` usa l'app
    let look = FLOAT.with(|f| f.try_borrow().ok().and_then(|f| f.as_ref().and_then(|f| match &f.body { Body::News { look, .. } => Some(Ask::News(*look)), Body::Look { look, .. } => Some(Ask::Look(*look)), _ => None })));
    let fresh = look.map(|l| match l { Ask::News(l) => Fresh::News(l()), Ask::Look(l) => Fresh::Look(l()) });
    let choice = FLOAT.with(|f| f.try_borrow_mut().ok().and_then(|mut f| f.as_mut().and_then(|f| f.frame(i, fresh))));
    match (choice, look) {
        // Quelli che mostrano com'è andata restano aperti
        (Some(c), Some(_)) if c > 0 => {
            let done = FLOAT.with(|f| f.borrow().as_ref().map(|f| f.done));
            if let Some(d) = done { d(HWND(crate::job::MAIN.load(std::sync::atomic::Ordering::Relaxed) as *mut _), c); }
            refresh();
        }
        (Some(c), _) => close(c),
        _ => {}
    }
}

impl Float {
    /// Disegna e mostra. Some: va chiuso, con quella scelta.
    fn frame(&mut self, i: Input, fresh: Option<Fresh>) -> Option<u32> {
        if let (Body::Look { last, .. }, Some(Fresh::Look(n))) = (&mut self.body, &fresh) {
            // Il riquadro sfuma nei colori nuovi insieme alla finestra. Mentre si trascina nella tavolozza no: li segue
            if n.th != self.ui.th && !self.ui.dragging() { self.ui.snap(); self.ui.together(); self.ui.melt(260.0); }
            *last = *n;
            self.ui.th = n.th;
        }
        if let (Body::News { last, since, .. }, Some(Fresh::News(n))) = (&mut self.body, fresh) {
            // Un controllo che dura un lampo farebbe solo sfarfallare: si vede almeno per un attimo
            let wait = *last == News::Asking && n != News::Asking && since.elapsed().as_millis() < 650;
            if !wait && *last != n {
                if std::mem::discriminant(last) != std::mem::discriminant(&n) { *since = Instant::now(); self.leaving = None; }
                *last = n;
            }
        }
        // Per misurare le scritte serve una tela qualsiasi
        if self.ui.px == (0, 0) { self.ui.begin(8, 8, Input::default()); }
        let (w, h) = self.size();
        // Tra un controllo e la sua risposta il riquadro cresce, non salta
        let (h, moving) = self.ui.glide(id("alto", 0), h, 220.0);
        let s = self.ui.s;
        let px = |v: f32| (v * s).round() as i32;
        let (pw, ph) = (px(w + 2.0 * M), px(h + 2.0 * M));
        self.ui.begin(pw, ph, i);
        self.ui.busy |= moving;
        let a = r(M, M, w, h);
        let th = self.ui.th;
        // Tutto del colore del bordo: così sugli angoli non traspare altro
        self.ui.fill(r(0.0, 0.0, w + 2.0 * M, h + 2.0 * M), th.line);
        self.ui.round(a, 11.0, Some(th.card), Some((th.line, 1.0)));
        let choice = match &self.body { Body::Menu { .. } => self.draw_menu(a), Body::News { .. } => self.draw_news(a), Body::Look { .. } => self.draw_look(a), Body::Files(_) => self.draw_files(a) };
        self.ui.dissolve(a);
        self.ui.end();
        self.ui.cut_out(a, 11.0, M);
        let e = self.ui.since(self.born, 0.0, 130.0);
        let out = self.leaving.map_or(0.0, |t| self.ui.since(t, 0.0, 170.0));
        let slide = (1.0 - e) * 7.0 * if self.up { 1.0 } else { -1.0 };
        unsafe {
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromPoint(self.at, MONITOR_DEFAULTTONEAREST), &mut mi);
            let q = mi.rcWork;
            let (iw, ih) = (px(w), px(h));
            // Se non ci sta si apre dall'altra parte del mouse, e comunque resta tutto dentro lo schermo
            let x = if self.at.x + iw > q.right && !self.up { self.at.x - iw } else { self.at.x };
            let y = if self.up || self.at.y + ih > q.bottom { self.at.y - ih } else { self.at.y };
            let (x, y) = (x.min(q.right - iw - 4).max(q.left + 4), y.min(q.bottom - ih - 4).max(q.top + 4));
            let to = POINT { x: x - px(M), y: y - px(M) + px(slide) };
            lay(self.hwnd, &mut self.ui, Some(to), e * (1.0 - out));
            SetTimer(Some(self.hwnd), 1, if self.ui.busy { 15 } else if self.live() { 100 } else { 60_000 }, None);
        }
        if self.leaving.is_some() && out >= 1.0 { return Some(0); }
        choice
    }

    /// Ha un orologio che cammina anche quando niente si muove?
    fn live(&self) -> bool { matches!(&self.body, Body::News { last: News::Latest | News::Asking, .. }) }

    fn size(&mut self) -> (f32, f32) {
        match &self.body {
            Body::Menu { items, .. } => {
                let (mut w, mut h) = (190.0f32, 2.0 * PAD);
                for i in items {
                    let key = if i.key.is_empty() { 0.0 } else { self.ui.width(&i.key, 12.5, 400).ceil() + 28.0 };
                    w = w.max(self.ui.width(&i.text, 14.0, 400).ceil() + key + 2.0 * PAD + 56.0);
                    h += ROW + if i.line { GAP } else { 0.0 };
                }
                (w, h)
            }
            Body::Look { wide, .. } => (LOOK_W, if *wide { LOOK_H + TINT_H } else { LOOK_H }),
            Body::Files(v) => (NEWS_W, if v.is_empty() { 68.0 } else { 50.0 + v.len().min(SEEN) as f32 * FILE }),
            Body::News { last, .. } => {
                let last = last.clone();
                (NEWS_W, match last {
                    News::Unknown | News::Asking | News::Latest | News::Silent => 68.0,
                    News::Busy(..) | News::Ready(_) => 112.0,
                    News::Failed(t) => 58.0 + self.ui.para_height(NEWS_W - 36.0, &t, 13.0) + 58.0,
                    News::Out(_, _, notes, err) => 70.0 + self.notes(&notes, 0.0, None) + err.map_or(0.0, |e| self.ui.para_height(NEWS_W - 36.0, &e, 13.0) + 12.0) + 58.0,
                })
            }
        }
    }

    /// Le novità, una riga del file per punto. Senza `at` misura soltanto.
    fn notes(&mut self, t: &str, y: f32, at: Option<f32>) -> f32 {
        const MOST: f32 = 330.0;
        let th = self.ui.th;
        let w = NEWS_W - 36.0 - 14.0;
        let mut used = 0.0;
        for l in t.lines() {
            let h = self.ui.para_height(w, l, 13.0);
            if used + h > MOST { break; }
            if let Some(x) = at {
                self.ui.round(r(x + 1.0, y + used + 7.0, 5.0, 5.0), 2.5, Some(th.acc_text), None);
                self.ui.para(r(x + 14.0, y + used, w, h + 2.0), l, 13.0, mix(th.card, th.text, 0.86));
            }
            used += h + 7.0;
        }
        if used > 0.0 { used + 5.0 } else { 0.0 }
    }

    fn draw_menu(&mut self, a: R) -> Option<u32> {
        let Body::Menu { items, at, logo } = &mut self.body else { return None };
        let th = self.ui.th;
        let ui = &mut self.ui;
        let m = ui.mouse();
        let (mut y, mut chosen) = (a.y + PAD, None);
        let moved = ui.input.mouse.is_some();
        if moved && !a.has(m) { *at = None; }
        for (n, i) in items.iter().enumerate() {
            if i.line { ui.fill(r(a.x + 12.0, y + 4.0, a.w - 24.0, 1.0), th.line); y += GAP; }
            let q = r(a.x + PAD, y, a.w - 2.0 * PAD, ROW);
            if moved && q.has(m) { *at = Some(n); }
            let on = i.on && *at == Some(n);
            let h = ui.hover(id("voce", n), on);
            if h > 0.01 { ui.round(q, 7.0, Some(mix(th.card, th.hover, h)), None); }
            let c = if i.on { th.text } else { mix(th.card, th.muted, 0.6) };
            if i.icon.is_empty() { ui.app_icon(q.x + 11.0, q.y + 8.0, 18.0, *logo); }
            else { ui.icon(i.icon, q.x + 12.0, q.y + (ROW - 16.0) / 2.0, 16.0, if i.on { mix(th.muted, th.acc_text, h) } else { c }); }
            ui.text(r(q.x + 40.0, q.y, q.w - 50.0, q.h), &i.text, 14.0, 400, c, Align::Left);
            ui.text(r(q.x + 40.0, q.y, q.w - 52.0, q.h), &i.key, 12.5, 400, th.muted, Align::Right);
            if on && (ui.input.key == Key::Activate || (ui.input.release && q.has(m))) { chosen = Some(i.n); }
            y += ROW;
        }
        chosen
    }

    fn draw_news(&mut self, a: R) -> Option<u32> {
        let Body::News { last, since, .. } = &self.body else { return None };
        let (n, since, th) = (last.clone(), *since, self.ui.th);
        let (x, w) = (a.x + 18.0, a.w - 36.0);
        // Icona a sinistra, titolo e spiegazione accanto
        let top = |ui: &mut Ui, icon: &'static [P], c: Color, turn: f32, t: &str, sub: &str, room: f32| {
            let e = ui.since(since, 0.0, 200.0);
            ui.round(r(x - 2.0, a.y + 16.0, 36.0, 36.0), 18.0, Some(mix(th.card, c, 0.16)), None);
            let c = mix(th.card, c, e);
            if turn != 0.0 { ui.icon_turned(icon, x + 7.0, a.y + 25.0, 18.0, c, turn); } else { ui.icon(icon, x + 7.0, a.y + 25.0, 18.0, c); }
            ui.text(r(x + 46.0, a.y + 13.0, w - 46.0 - room, 22.0), t, 15.0, 600, mix(th.card, th.text, e), Align::Left);
            ui.text(r(x + 46.0, a.y + 34.0, w - 46.0 - room, 19.0), sub, 13.0, 400, mix(th.card, th.muted, e), Align::Left);
        };
        let mine = format!("Ora hai la {}", update::MINE);
        let foot = a.bottom() - 18.0 - 36.0;
        match n {
            News::Unknown | News::Asking => {
                let t = self.ui.clock(self.born);
                top(&mut self.ui, ic::REFRESH_CW, th.acc_text, t * 0.9, "Controllo...", &mine, 0.0);
            }
            News::Latest => {
                top(&mut self.ui, ic::CHECK, th.ok, 0.0, "Sei aggiornato", &format!("La {} è l'ultima versione", update::MINE), 0.0);
                // Ha detto quello che doveva: se ne va da solo, a meno che tu non sia lì sopra
                if self.leaving.is_none() && since.elapsed().as_millis() > 2600 && !a.has(self.ui.mouse()) { self.leaving = Some(Instant::now()); self.ui.busy = true; }
            }
            News::Silent => {
                top(&mut self.ui, ic::TRIANGLE_ALERT, th.err, 0.0, "GitHub non risponde", "Controlla la connessione", 84.0);
                if self.ui.button(id("fl", 0), r(a.right() - 98.0, a.y + 16.0, 80.0, 36.0), "Riprova", None) { return Some(3); }
            }
            News::Failed(t) => {
                top(&mut self.ui, ic::TRIANGLE_ALERT, th.err, 0.0, "Non ci sono riuscito", &mine, 0.0);
                self.ui.para(r(x, a.y + 62.0, w, foot - a.y - 62.0), &t, 13.0, th.text);
                if self.ui.button(id("fl", 0), r(x, foot, w, 36.0), "Riprova", None) { return Some(3); }
            }
            News::Out(v, size, notes, err) => {
                let sub = if size > 0 { format!("{mine}. Pesa {}", win::size(size)) } else { mine };
                top(&mut self.ui, ic::DOWNLOAD, th.acc_text, 0.0, &format!("È uscita la {v}"), &sub, 0.0);
                let y = a.y + 66.0;
                let used = self.notes(&notes, y, Some(x));
                if let Some(e) = err { self.ui.para(r(x, y + used, w, foot - y - used), &e, 13.0, th.err); }
                if self.ui.primary(id("fl", 1), r(x, foot, w, 36.0), "Aggiorna", None, true) { return Some(1); }
            }
            News::Busy(t, v) => {
                self.ui.text(r(x, a.y + 14.0, w, 22.0), &t, 14.0, 400, th.text, Align::Left);
                let bar = r(x, a.y + 42.0, w, 6.0);
                if v >= 0.0 { self.ui.progress(bar, v); } else {
                    self.ui.round(bar, 3.0, Some(th.line), None);
                    let k = 0.5 - 0.5 * (self.ui.clock(self.born) * 0.55 * std::f32::consts::TAU).cos();
                    self.ui.round(r(bar.x + (bar.w - 80.0) * k, bar.y, 80.0, bar.h), 3.0, Some(th.acc), None);
                }
                if self.ui.button(id("fl", 2), r(a.right() - 18.0 - 90.0, a.y + 60.0, 90.0, 36.0), "Annulla", None) { return Some(2); }
            }
            News::Ready(t) => {
                self.ui.para(r(x, a.y + 14.0, w, 40.0), t, 13.0, th.text);
                if self.ui.button(id("fl", 2), r(a.right() - 18.0 - 90.0, a.y + 60.0, 90.0, 36.0), "Annulla", None) { return Some(2); }
            }
        }
        None
    }

    fn draw_look(&mut self, a: R) -> Option<u32> {
        let Body::Look { last, at, wide, .. } = &mut self.body else { return None };
        let (ui, th, accent) = (&mut self.ui, last.th, last.accent);
        let (x, w) = (a.x + 18.0, a.w - 36.0);
        let mut chosen = None;
        ui.text(r(x, a.y + 13.0, w, 20.0), "Tema", 13.0, 600, th.muted, Align::Left);
        // Nell'ordine in cui si leggono; nelle impostazioni 0 è "come Windows"
        const ORDER: [usize; 3] = [1, 2, 0];
        let mut n = ORDER.iter().position(|&t| t == last.theme).unwrap_or(0);
        if ui.choice_in("tema", x, a.y + 38.0, w, &["Chiaro", "Scuro", "Automatico"], &mut n) { chosen = Some(THEME | ORDER[n] as u32); }
        let (over, click) = ui.swatches(x, a.y + 114.0, accent, *wide);
        ui.text(r(x, a.y + 86.0, 60.0, 20.0), "Colore", 13.0, 600, th.muted, Align::Left);
        ui.text(r(x + 60.0, a.y + 86.0, w - 60.0, 20.0), &over.map_or_else(|| color_name(accent), swatch_name), 13.0, 400, th.muted, Align::Right);
        match click.map(|n| ACCENTS.get(n)) {
            Some(Some(c)) => if c.1 != accent { chosen = Some(ACCENT | c.1); },
            // La misura nuova la vede il prossimo fotogramma: va chiesto, o il riquadro resta fermo finché non muovi il mouse
            Some(None) => { *wide ^= true; ui.busy = true; }
            None => {}
        }
        // Il riquadro crescendo la scopre, e intanto lei si accende. Lo stesso al contrario quando si chiude
        let e = ((a.h - LOOK_H) / TINT_H).clamp(0.0, 1.0);
        if e > 0.0 {
            let was = ui.clip_to(r(a.x, a.y, a.w, a.h - 1.0));
            let q = r(x, a.y + 158.0, w, 170.0);
            let (new, done) = ui.tint(q, at, accent);
            if let Some(c) = new { if done { chosen = Some(TINT_DONE | c); } else if c != accent { chosen = Some(TINT | c); } }
            ui.veil(q.inset(-4.0, -4.0), th.card, 1.0 - e);
            ui.set_clip(was);
        }
        let y = a.bottom() - 50.0;
        ui.fill(r(x, y, w, 1.0), mix(th.card, th.line, 0.7));
        ui.text(r(x, y + 1.0, w - 52.0, 48.0), "Sfondo colorato", 14.0, 400, th.text, Align::Left);
        if ui.switch(id("sfondo", 0), a.right() - 18.0 - 42.0, y + 13.0, last.tinted) { chosen = Some(TINTED | !last.tinted as u32); }
        chosen
    }

    fn draw_files(&mut self, a: R) -> Option<u32> {
        let Body::Files(rows) = &self.body else { return None };
        let th = self.ui.th;
        let ui = &mut self.ui;
        if rows.is_empty() {
            ui.round(r(a.x + 16.0, a.y + 16.0, 36.0, 36.0), 18.0, Some(mix(th.card, th.acc_text, 0.16)), None);
            ui.icon(ic::HISTORY, a.x + 25.0, a.y + 25.0, 18.0, th.acc_text);
            ui.text(r(a.x + 64.0, a.y + 13.0, a.w - 82.0, 22.0), "Ancora niente", 15.0, 600, th.text, Align::Left);
            ui.text(r(a.x + 64.0, a.y + 34.0, a.w - 82.0, 19.0), "Qui trovi i file appena fatti con l'app", 13.0, 400, th.muted, Align::Left);
            return None;
        }
        let mut chosen = None;
        ui.text(r(a.x + 18.0, a.y + 11.0, 180.0, 22.0), "Ultimi file", 15.0, 600, th.text, Align::Left);
        let w = ui.width("Svuota", 13.0, 400).ceil() + 18.0;
        let q = r(a.right() - w - 9.0, a.y + 9.0, w, 26.0);
        let (over, _, click) = ui.hit(id("f-svuota", 0), q);
        let k = ui.hover(id("f-svuota", 0), over);
        if k > 0.01 { ui.round(q, 6.0, Some(mix(th.card, th.hover, k)), None); }
        ui.text(q, "Svuota", 13.0, 400, mix(th.muted, th.text, k), Align::Center);
        ui.outline(id("f-svuota", 0), q, 6.0);
        if click { chosen = Some(EMPTY); }
        let zone = r(a.x + 6.0, a.y + 43.0, a.w - 12.0, rows.len().min(SEEN) as f32 * FILE);
        ui.list("f-righe", zone, rows.len(), FILE, |ui, i, q| {
            let (row, q) = (&rows[i], q.inset(0.0, 1.0));
            let me = id("f-riga", i);
            let (over, _, click) = ui.hit(me, q);
            let copy = r(q.right() - 70.0, q.y + 8.0, 32.0, 32.0);
            let dir = r(q.right() - 36.0, q.y + 8.0, 32.0, 32.0);
            let k = ui.hover(me, over);
            if k > 0.01 { ui.round(q, 8.0, Some(mix(th.card, th.hover, k * 0.55)), None); }
            ui.icon(row.icon, q.x + 12.0, q.y + 15.0, 18.0, mix(th.muted, th.acc_text, k));
            let w = copy.x - q.x - 50.0;
            ui.path_text(r(q.x + 42.0, q.y + 5.0, w, 20.0), &row.name, 14.0, th.text);
            // Sopra ai pulsanti la seconda riga dice cosa fanno
            let m = ui.mouse();
            let say = if over && copy.has(m) { "Copia, per incollarlo altrove" } else if over && dir.has(m) { "Mostra nella cartella" } else { &row.sub };
            ui.text(r(q.x + 42.0, q.y + 25.0, w, 18.0), say, 12.5, 400, th.muted, Align::Left);
            ui.outline(me, q, 8.0);
            if click { chosen = Some(OPEN | row.n); }
            if ui.icon_button(id("f-copia", i), copy, ic::COPY, true) { chosen = Some(COPY | row.n); }
            if ui.icon_button(id("f-dir", i), dir, ic::FOLDER_OPEN, true) { chosen = Some(REVEAL | row.n); }
        });
        chosen
    }

    /// Frecce, Inizio, Fine e l'iniziale di una voce.
    fn walk(&mut self, k: VIRTUAL_KEY) {
        let Body::Menu { items, at, .. } = &mut self.body else { return };
        let n = items.len();
        let from = match (k, *at) { (VK_HOME, _) => n - 1, (VK_END, _) => 0, (VK_UP, None) => 0, (_, None) => n - 1, (_, Some(i)) => i };
        let back = matches!(k, VK_UP | VK_END);
        let letter = (0x41..=0x5A).contains(&k.0).then_some(k.0 as u8 as char);
        let next = (1..=n).map(|d| if back { (from + n - d) % n } else { (from + d) % n }).find(|&i| items[i].on && letter.is_none_or(|l| items[i].text.starts_with(l)));
        if next.is_some() { *at = next; }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if !owns(h) { return DefWindowProcW(h, m, wp, lp); }
    let state = |f: &dyn Fn(&mut Float)| FLOAT.with(|x| if let Some(x) = x.try_borrow_mut().ok().as_mut().and_then(|x| x.as_mut()) { f(x) });
    let xy = || {
        let s = FLOAT.with(|f| f.try_borrow().ok().and_then(|f| f.as_ref().map(|f| f.ui.s))).unwrap_or(1.0);
        (lp.0 as i16 as f32 / s, (lp.0 >> 16) as i16 as f32 / s)
    };
    let inside = |p: (f32, f32)| FLOAT.with(|f| f.try_borrow().ok().and_then(|f| f.as_ref().map(|f| r(M, M, f.ui.px.0 as f32 / f.ui.s - 2.0 * M, f.ui.px.1 as f32 / f.ui.s - 2.0 * M).has(p)))).unwrap_or(true);
    match m {
        WM_MOUSEMOVE => {
            // Windows lo manda anche quando è la finestra a muoversi sotto il mouse: non deve cambiare la scelta fatta coi tasti
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let same = std::cell::Cell::new(false);
            state(&|f| same.set(std::mem::replace(&mut f.cursor, p) == p));
            if same.get() { return LRESULT(0); }
            render(Input { mouse: Some(xy()), ..Default::default() });
            let hand = FLOAT.with(|f| f.try_borrow().ok().and_then(|f| f.as_ref().map(|f| f.ui.hand))).unwrap_or(false);
            SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).ok());
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN => {
            if !inside(xy()) { close(0); return LRESULT(0); }
            state(&|f| f.down = true);
            if m != WM_RBUTTONDOWN { render(Input { mouse: Some(xy()), press: true, ..Default::default() }); }
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            // Il rilascio del clic che ha aperto il riquadro non sceglie niente
            let mine = std::cell::Cell::new(false);
            state(&|f| mine.set(std::mem::take(&mut f.down)));
            if mine.get() { render(Input { mouse: Some(xy()), release: true, ..Default::default() }); }
            // Un clic può togliere la cattura: serve ancora per accorgersi dei clic fuori
            if owns(h) { SetCapture(h); }
        }
        WM_KEYDOWN => {
            let k = VIRTUAL_KEY(wp.0 as u16);
            let menu = std::cell::Cell::new(false);
            state(&|f| menu.set(matches!(f.body, Body::Menu { .. })));
            match k {
                VK_ESCAPE | VK_APPS => close(0),
                VK_RETURN | VK_SPACE if lp.0 >> 30 & 1 == 0 => render(Input { key: Key::Activate, ..Default::default() }),
                VK_TAB if !menu.get() => render(Input { key: if GetKeyState(VK_SHIFT.0 as i32) < 0 { Key::BackTab } else { Key::Tab }, ..Default::default() }),
                VK_UP | VK_DOWN if !menu.get() => render(Input { key_scroll: if k == VK_UP { -1.0 } else { 1.0 }, ..Default::default() }),
                VK_TAB => { state(&|f| f.walk(VK_DOWN)); render(Input::default()); }
                k => { state(&|f| if matches!(k, VK_UP | VK_DOWN | VK_HOME | VK_END) || (0x41..=0x5A).contains(&k.0) { f.walk(k) }); render(Input::default()); }
            }
        }
        WM_MOUSEWHEEL => render(Input { wheel: (wp.0 >> 16) as i16 as f32 / 120.0, ..Default::default() }),
        // Alt o F10: come in ogni menu, si chiude
        WM_SYSKEYDOWN => close(0),
        WM_ACTIVATE if wp.0 & 0xFFFF == 0 => close(0),
        WM_TIMER => render(Input::default()),
        WM_SETCURSOR => return LRESULT(1),
        WM_CLOSE => close(0),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}
