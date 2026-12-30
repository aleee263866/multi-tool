//! Riproduce un pezzo di video o audio con il lettore già incluso in Windows.
//!
//! Il lettore carica decine di MB di decodificatori che poi Windows non restituisce più. Per questo gira in
//! una copia usa e getta del programma, che apre il file in anticipo e sparisce, con tutto il suo peso, quando
//! si cambia file o schermata o si chiude la finestra.
use crate::job::{wake, MAIN};
use crate::win::wide;
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::time::Instant;
use windows::core::{implement, w, Interface, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const ARG: &str = "--riproduci";
/// Pezzo finito: wparam dice di quale partenza. Con lparam 1 il file non si può riprodurre
pub const WM_PLAY_END: u32 = WM_APP + 5;
/// lparam = a che punto siamo, in millesimi; wparam come sopra
pub const WM_PLAY_AT: u32 = WM_APP + 6;

struct Run { child: Child, file: PathBuf, /** Sta riproducendo: prima è solo pronto, nascosto e fermo */ going: bool, /** Quante volte è partito */ turn: usize }

thread_local! {
    static NOW: RefCell<Option<Run>> = const { RefCell::new(None) };
    static AT: Cell<Option<f64>> = const { Cell::new(None) };
    static END: Cell<f64> = const { Cell::new(0.0) };
    /// File che non si è lasciato aprire: non ci si riprova finché non si preme il pulsante
    static BAD: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Il lettore è aperto
pub fn loaded() -> bool { NOW.with(|n| n.borrow().is_some()) }
pub fn on() -> bool { NOW.with(|n| n.borrow().as_ref().is_some_and(|r| r.going)) }
/// Dove si ferma quello che sta andando
pub fn end() -> f64 { END.with(|e| e.get()) }
/// A che punto del file siamo, in secondi. Vuoto finché il video non si muove.
pub fn at() -> Option<f64> { AT.with(|a| a.get()) }
/// Un avviso rimasto in coda da una riproduzione già fermata non conta
pub fn current(turn: usize) -> bool { NOW.with(|n| n.borrow().as_ref().is_some_and(|r| r.going && r.turn == turn)) }
pub fn moved(turn: usize, ms: isize) { if current(turn) { AT.with(|a| a.set(Some(ms as f64 / 1000.0))); } }

/// Arrivato in fondo da solo: il lettore si è già messo in pausa, e l'ultimo fotogramma resta lì.
pub fn done() {
    AT.with(|a| a.set(None));
    NOW.with(|n| if let Some(r) = n.borrow_mut().as_mut() { r.going = false; });
}

/// Da dove a dove va il play premuto stando in `pos`: fino alla fine del pezzo; se si è già lì si riguarda il pezzo,
/// e se si è più in là si va avanti fino in fondo.
pub fn span(pos: f64, from: f64, to: f64, secs: f64) -> (f64, f64) {
    if pos > to + 0.3 && pos < secs - 0.2 { (pos, secs) } else if pos >= to - 0.3 { (from, to) } else { (pos, to) }
}

/// Ingrandendo la barra, il cursore che va esce dalla parte che si vede: la si sposta con lui.
pub fn follow(view: &mut (f64, f64), pos: f64, secs: f64) {
    if view.1 > 0.0 && view.1 < secs && (pos < view.0 || pos > view.0 + view.1) { view.0 = (pos - view.1 * 0.05).clamp(0.0, secs - view.1); }
}

/// Ferma il video e lo nasconde. Il lettore resta aperto, così la volta dopo parte subito.
pub fn stop() {
    AT.with(|a| a.set(None));
    let was = NOW.with(|n| n.borrow_mut().as_mut().is_some_and(|r| std::mem::take(&mut r.going)));
    if was {
        if !say("\n") { close(); }
        wake(false, crate::pages::CUT);
    }
}

/// Chiude il lettore e libera la sua memoria.
pub fn close() {
    AT.with(|a| a.set(None));
    if let Some(mut r) = NOW.with(|n| n.borrow_mut().take()) {
        let _ = r.child.kill();
        let _ = r.child.wait();
        if r.going { wake(false, crate::pages::CUT); }
    }
}

/// Il lettore non ce l'ha fatta. true se qualcuno lo stava guardando, e quindi va detto.
pub fn failed() -> bool {
    let seen = on();
    BAD.with(|b| *b.borrow_mut() = NOW.with(|n| n.borrow().as_ref().map(|r| r.file.clone())));
    close();
    seen
}

/// In pausa con il fotogramma che si vede. Il riquadro resta.
pub fn hold() {
    let turn = NOW.with(|n| n.borrow_mut().as_mut().map(|r| { r.turn += 1; r.turn }));
    if let Some(t) = turn { if !say(&format!("{t} -1 0 0 0 0 0 1\n")) { close(); } }
}

fn say(t: &str) -> bool { NOW.with(|n| n.borrow_mut().as_mut().and_then(|r| r.child.stdin.as_mut()).is_some_and(|i| i.write_all(t.as_bytes()).is_ok())) }

fn open_for(file: &Path) {
    if NOW.with(|n| n.borrow().as_ref().is_some_and(|r| r.file == file)) { return; }
    close();
    let c = std::env::current_exe().and_then(|e| Command::new(e).arg(ARG).arg(MAIN.load(Relaxed).to_string()).arg(file).stdin(Stdio::piped()).spawn());
    if let Ok(child) = c { NOW.with(|n| *n.borrow_mut() = Some(Run { child, file: file.into(), going: false, turn: 0 })); }
}

/// Serve ancora aprire il lettore per questo file?
fn wanted(file: &Path) -> bool { NOW.with(|n| n.borrow().as_ref().is_none_or(|r| r.file != file)) && BAD.with(|b| b.borrow().as_deref() != Some(file)) }

/// Apre il file in anticipo: può volerci qualche secondo, e così al clic il video parte subito.
pub fn prepare(file: &Path) { if wanted(file) { open_for(file); if NOW.with(|n| n.borrow().is_none()) { BAD.with(|b| *b.borrow_mut() = Some(file.into())); } } }

/// `at`: dove far vedere il video, in pixel della finestra. Vuoto per i soli audio.
pub fn start(file: &Path, from: f64, to: f64, at: Option<RECT>, still: bool) -> bool {
    // Col video il riquadro resta: si vede il fotogramma di prima finché non c'è quello nuovo, senza lampi neri
    if still || at.is_some() { AT.with(|a| a.set(None)); } else { stop(); }
    END.with(|e| e.set(to));
    open_for(file);
    let turn = NOW.with(|n| n.borrow_mut().as_mut().map_or(0, |r| { r.turn += 1; r.going = true; r.turn }));
    let r = at.unwrap_or_default();
    // L'ordine resta in coda anche se il lettore sta ancora aprendo il file
    let ok = say(&format!("{turn} {from} {to} {} {} {} {} {}\n", r.left, r.top, r.right - r.left, r.bottom - r.top, still as u8));
    if !ok { close(); }
    ok
}

#[cfg(test)]
mod tests {
    #[test]
    fn il_play_si_ferma_alla_fine_del_pezzo() {
        let s = |pos| super::span(pos, 10.0, 20.0, 100.0);
        assert_eq!(s(12.0), (12.0, 20.0));
        assert_eq!(s(0.0), (0.0, 20.0));
        // Fermi sulla fine: si riguarda il pezzo
        assert_eq!(s(20.02), (10.0, 20.0));
        assert_eq!(s(50.0), (50.0, 100.0));
        assert_eq!(super::span(100.0, 0.0, 100.0, 100.0), (0.0, 100.0));
    }

    /// Col lettore vero di Windows. LETTORE_APP: il programma compilato; LETTORE_VIDEO: un video grigio che schiarisce di
    /// 2 al secondo, così dal colore sullo schermo si sa che punto si sta vedendo.
    #[test]
    #[ignore]
    fn lettore_vero() {
        use super::*;
        use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
        thread_local! { static GOT: RefCell<Vec<(u32, usize, isize)>> = const { RefCell::new(vec![]) }; }
        unsafe extern "system" fn hear(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if m == WM_PLAY_AT || m == WM_PLAY_END { GOT.with(|g| g.borrow_mut().push((m, wp.0, lp.0))); return LRESULT(0); }
            DefWindowProcW(h, m, wp, lp)
        }
        unsafe fn pump(secs: f32) {
            let t = Instant::now();
            while t.elapsed().as_secs_f32() < secs {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        unsafe {
            let wc = WNDCLASSW { lpfnWndProc: Some(hear), lpszClassName: w!("ProvaLettore"), ..Default::default() };
            RegisterClassW(&wc);
            let home = CreateWindowExW(WS_EX_TOPMOST, w!("ProvaLettore"), w!("Prova"), WS_POPUP | WS_VISIBLE, 40, 40, 700, 420, None, None, None, None).unwrap();
            let mut c = Command::new(std::env::var("LETTORE_APP").unwrap()).arg(ARG).arg((home.0 as isize).to_string()).arg(std::env::var("LETTORE_VIDEO").unwrap()).stdin(Stdio::piped()).spawn().unwrap();
            let mut turn = 0;
            let mut say = |from: f64, to: f64, still: bool| {
                turn += 1;
                GOT.with(|g| g.borrow_mut().clear());
                c.stdin.as_mut().unwrap().write_all(format!("{turn} {from} {to} 20 20 640 360 {}\n", still as u8).as_bytes()).unwrap();
                turn
            };
            // Che secondo del video si vede. Vicino al bordo: al centro si apre da solo il menu Start
            let seen = || { let d = GetDC(None); let p = GetPixel(d, 40 + 40, 40 + 200).0 & 255; ReleaseDC(None, d); (p as f64 - 20.0) / 2.0 };
            let last = |turn: usize| GOT.with(|g| g.borrow().iter().rev().find(|x| x.0 == WM_PLAY_AT && x.1 == turn).map(|x| x.2 as f64 / 1000.0));
            let ended = || GOT.with(|g| g.borrow().iter().filter(|x| x.0 == WM_PLAY_END).map(|x| (x.1, x.2)).collect::<Vec<_>>());
            let mut wrong = vec![];
            let mut check = |what: &str, ok: bool, more: String| { println!("{} {what}: {more}", if ok { "ok  " } else { "MALE" }); if !ok { wrong.push(what.to_string()); } };
            let t = say(3.0, 100.0, true);
            let began = Instant::now();
            while last(t).is_none() && began.elapsed().as_secs() < 20 { pump(0.05); }
            println!("aperto in {:.1} s", began.elapsed().as_secs_f32());
            pump(0.7);
            check("primo fotogramma, da fermo", (seen() - 3.0).abs() < 2.5, format!("{:.1}, {:?}", seen(), last(t)));
            let t = say(3.0, 100.0, false); pump(2.5);
            check("play", last(t).is_some_and(|x| x > 4.0), format!("{:.1}, {:?}", seen(), last(t)));
            let t = say(-1.0, 0.0, true); pump(0.5); let a = seen(); pump(1.5);
            check("pausa", (a - seen()).abs() < 0.6 && last(t).is_some(), format!("{a:.1} {:.1}", seen()));
            // Trascinando: tanti ordini uno sull'altro
            let mut t = 0;
            for n in 0..40 { t = say(10.0 + n as f64 * 2.0, 100.0, true); pump(0.03); }
            let began = Instant::now();
            while last(t).is_none() && began.elapsed().as_secs() < 4 { pump(0.02); }
            let took = began.elapsed().as_secs_f32();
            pump(0.5);
            check("trascinando", took < 2.0 && (seen() - 88.0).abs() < 2.5, format!("{:.1}, dopo {took:.2} s", seen()));
            let t = say(30.0, 100.0, false); pump(2.0);
            check("play dopo aver trascinato", last(t).is_some_and(|x| x > 30.5), format!("{:.1}, {:?}", seen(), last(t)));
            // Il fondo del video: qui si piantava
            say(120.0, 120.0, true); pump(1.5);
            check("fotogramma in fondo", seen() > 95.0, format!("{:.1}", seen()));
            let t = say(50.0, 100.0, false); pump(2.0);
            check("play dopo il fondo", last(t).is_some_and(|x| x > 50.5) && (seen() - 52.0).abs() < 3.5, format!("{:.1}, {:?}", seen(), last(t)));
            let t = say(60.0, 62.0, false); pump(4.0);
            check("si ferma alla fine del pezzo", ended() == [(t, 0)] && last(t).is_some_and(|x| x < 62.3) && (seen() - 62.0).abs() < 2.5, format!("{:.1}, {:?}, {:?}", seen(), last(t), ended()));
            let t = say(98.0, 1000.0, false); pump(5.0);
            check("arriva in fondo da solo", ended() == [(t, 0)], format!("{:?}, {:?}", last(t), ended()));
            let t = say(20.0, 100.0, false); pump(2.5);
            check("riparte dopo la fine", last(t).is_some_and(|x| x > 20.5) && (seen() - 22.0).abs() < 3.5, format!("{:.1}, {:?}", seen(), last(t)));
            for n in 0..12 { say(5.0 + n as f64 * 7.0, 100.0, n % 2 == 0); pump(0.02); }
            let t = say(40.0, 100.0, false); pump(2.5);
            check("play e fermo alla rinfusa", last(t).is_some_and(|x| x > 40.5) && (seen() - 42.0).abs() < 3.5, format!("{:.1}, {:?}", seen(), last(t)));
            let _ = c.kill();
            // La prima volta Windows carica i decodificatori: conta quanto ci mette dalla seconda
            GOT.with(|g| g.borrow_mut().clear());
            let mut c = Command::new(std::env::var("LETTORE_APP").unwrap()).arg(ARG).arg((home.0 as isize).to_string()).arg(std::env::var("LETTORE_VIDEO").unwrap()).stdin(Stdio::piped()).spawn().unwrap();
            c.stdin.as_mut().unwrap().write_all(b"999 5 100 20 20 640 360 1\n").unwrap();
            let began = Instant::now();
            while last(999).is_none() && began.elapsed().as_secs() < 20 { pump(0.05); }
            println!("riaperto in {:.1} s", began.elapsed().as_secs_f32());
            let _ = c.kill();
            assert!(wrong.is_empty(), "{wrong:?}");
        }
    }
}

// ---------- La copia usa e getta ----------

/// Messaggio a noi stessi: un ordine dal programma, None per fermarsi
const ORDER: u32 = WM_APP + 1;
/// Messaggio a noi stessi: il fotogramma fermo c'è, si può mostrare
const SHOW_STILL: u32 = WM_APP + 2;
#[derive(Clone, Copy)]
struct Order { turn: usize, from: f64, to: f64, place: [i32; 4], /** Fermo su quel punto: si vede il fotogramma e basta */ still: bool }

#[derive(Clone, Copy, PartialEq)]
enum Step { Still, Seeking, /** Fermo, si aspetta il fotogramma */ Framing, Playing, Shown }

thread_local! {
    static PLAYER: RefCell<Option<IMFPMediaPlayer>> = const { RefCell::new(None) };
    static TODO: Cell<Option<Order>> = const { Cell::new(None) };
    static STEP: Cell<Step> = const { Cell::new(Step::Still) };
    static OPEN: Cell<bool> = const { Cell::new(false) };
    /// Lo spostamento chiesto e non ancora arrivato. Se ne manda uno alla volta: accavallati, il lettore si pianta
    static BUSY: Cell<bool> = const { Cell::new(false) };
    /// Mentre ci si spostava è arrivato un altro ordine: finito quello, vale l'ultimo
    static AGAIN: Cell<bool> = const { Cell::new(false) };
    /// Da quando si aspetta che il lettore faccia quello che gli è stato chiesto
    static SINCE: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Quante volte lo si è riaperto di fila perché non rispondeva
    static REBUILT: Cell<u32> = const { Cell::new(0) };
    /// Ha dato errore spostandosi: si riapre appena usciti da lui, mai da dentro un suo avviso
    static BROKEN: Cell<bool> = const { Cell::new(false) };
    static VIEW: Cell<isize> = const { Cell::new(0) };
    static FILE: RefCell<PathBuf> = const { RefCell::new(PathBuf::new()) };
}
static HOME: AtomicIsize = AtomicIsize::new(0);
fn tell(m: u32, a: usize, b: isize) { unsafe { let _ = PostMessageW(Some(HWND(HOME.load(Relaxed) as *mut _)), m, WPARAM(a), LPARAM(b)); } }
fn player() -> Option<IMFPMediaPlayer> { PLAYER.with(|p| p.borrow().clone()) }

/// Solo se sta andando: da fermo il lettore risponde con un errore.
unsafe fn pause(p: &IMFPMediaPlayer) { if p.GetState().is_ok_and(|s| s == MFP_MEDIAPLAYER_STATE_PLAYING) { let _ = p.Pause(); } }

/// I 100 nanosecondi dentro un valore di Windows: stanno dopo gli 8 byte del tipo.
unsafe fn ticks(v: &PROPVARIANT) -> f64 { *(v as *const PROPVARIANT as *const i64).add(1) as f64 / 1e7 }

/// Va all'inizio del pezzo; il via vero arriva quando c'è (vedi `Events`).
fn seek() {
    let (Some(p), Some(o)) = (player(), TODO.with(|t| t.get())) else { return };
    if BUSY.with(|b| b.get()) { return AGAIN.with(|a| a.set(true)); }
    STEP.with(|s| s.set(Step::Seeking));
    SINCE.with(|s| s.set(Some(Instant::now())));
    unsafe {
        pause(&p);
        // Mai proprio in fondo: lì il lettore considera finito il video e poi non risponde più
        let end = p.GetDuration(&GUID::zeroed()).map_or(f64::MAX, |v| ticks(&v));
        let to = o.from.min(end - 0.3).max(0.0);
        if p.SetPosition(&GUID::zeroed(), &PROPVARIANT::from((to * 1e7) as i64)).is_ok() { BUSY.with(|b| b.set(true)); } else { BROKEN.with(|b| b.set(true)); }
    }
}

/// Il lettore non risponde: se ne apre uno nuovo nello stesso riquadro, che riparte dall'ultimo ordine.
fn rebuild() {
    let n = REBUILT.with(|r| { r.set(r.get() + 1); r.get() });
    OPEN.with(|o| o.set(false));
    BUSY.with(|b| b.set(false));
    AGAIN.with(|a| a.set(false));
    SINCE.with(|s| s.set(Some(Instant::now())));
    if let Some(p) = PLAYER.with(|p| p.borrow_mut().take()) { unsafe { let _ = p.Shutdown(); } }
    let view = HWND(VIEW.with(|v| v.get()) as *mut _);
    if n > 3 || unsafe { load(view, &FILE.with(|f| f.borrow().clone())) }.is_err() { tell(WM_PLAY_END, 0, 1); }
}

/// Il lettore ha fatto quello che gli si era chiesto.
fn answered() { SINCE.with(|s| s.set(None)); REBUILT.with(|r| r.set(0)); }

#[implement(IMFPMediaPlayerCallback)]
struct Events;

impl IMFPMediaPlayerCallback_Impl for Events_Impl {
    fn OnMediaPlayerEvent(&self, e: *const MFP_EVENT_HEADER) {
        let Some(e) = (unsafe { e.as_ref() }) else { return };
        // Se non riescono la pausa o il primo fotogramma in anticipo, il video va lo stesso
        if e.hrEvent.is_err() && e.eEventType == MFP_EVENT_TYPE_PAUSE { return; }
        if e.eEventType == MFP_EVENT_TYPE_FRAME_STEP { return framed(); }
        if e.hrEvent.is_err() && e.eEventType == MFP_EVENT_TYPE_POSITION_SET { return BROKEN.with(|b| b.set(true)); }
        if e.hrEvent.is_err() || e.eEventType == MFP_EVENT_TYPE_ERROR { return tell(WM_PLAY_END, 0, 1); }
        let step = STEP.with(|s| s.get());
        let order = TODO.with(|t| t.get());
        match e.eEventType {
            MFP_EVENT_TYPE_MEDIAITEM_SET => {
                OPEN.with(|o| o.set(true));
                if order.is_some() { seek(); } else if let Some(p) = player() {
                    SINCE.with(|s| s.set(None));
                    // Decodifica già il primo fotogramma, senza audio: è la parte lenta
                    unsafe { let _ = p.FrameStep(); }
                }
            }
            MFP_EVENT_TYPE_POSITION_SET => {
                let Some((p, o)) = player().zip(order).filter(|_| step == Step::Seeking) else { free(); return };
                if o.still {
                    // Fermo il lettore non disegna il punto nuovo: un passo di un fotogramma lo fa comparire
                    STEP.with(|s| s.set(Step::Framing));
                    if unsafe { p.FrameStep() }.is_err() { framed(); }
                } else if !free() {
                    STEP.with(|s| s.set(Step::Playing));
                    SINCE.with(|s| s.set(Some(Instant::now())));
                    unsafe { let _ = p.Play(); }
                }
            }
            MFP_EVENT_TYPE_PLAYBACK_ENDED => if let Some(o) = order.filter(|_| matches!(step, Step::Playing | Step::Shown)) {
                STEP.with(|s| s.set(Step::Still));
                answered();
                tell(WM_PLAY_END, o.turn, 0);
            },
            _ => {}
        }
    }
}

/// Lo spostamento è finito. Se intanto è arrivato altro si riparte, e si dice.
fn free() -> bool {
    BUSY.with(|b| b.set(false));
    SINCE.with(|s| s.set(None));
    let again = AGAIN.with(|a| a.replace(false));
    if again { seek(); }
    again
}

/// Il fotogramma fermo c'è.
fn framed() {
    if STEP.with(|s| s.get()) != Step::Framing { if BUSY.with(|b| b.get()) && STEP.with(|s| s.get()) == Step::Still { free(); } return; }
    STEP.with(|s| s.set(Step::Still));
    answered();
    unsafe { let _ = PostThreadMessageW(GetCurrentThreadId(), SHOW_STILL, WPARAM(0), LPARAM(0)); }
    free();
}

type Create = unsafe extern "system" fn(PCWSTR, windows::core::BOOL, i32, *mut std::ffi::c_void, HWND, *mut *mut std::ffi::c_void) -> HRESULT;

fn order(l: &str) -> Option<Order> {
    let v: Vec<f64> = l.split_whitespace().map_while(|x| x.parse().ok()).collect();
    (v.len() == 8).then(|| Order { turn: v[0] as usize, from: v[1], to: v[2], place: [3, 4, 5, 6].map(|i| v[i] as i32), still: v[7] > 0.0 })
}

/// Parte al posto del programma quando il primo argomento è `ARG`.
pub fn serve() {
    let a: Vec<_> = std::env::args_os().skip(2).collect();
    let (Some(home), Some(file)) = (a.first().and_then(|v| v.to_str()).and_then(|v| v.parse::<isize>().ok()), a.get(1)) else { return };
    HOME.store(home, Relaxed);
    let main = HWND(home as *mut _);
    unsafe {
        if !IsWindow(Some(main)).as_bool() { return; }
        // La coda dei messaggi deve esistere prima che qualcuno ci scriva
        let mut m = MSG::default();
        let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
        let me = GetCurrentThreadId();
        std::thread::spawn(move || {
            for l in std::io::stdin().lines().map_while(Result::ok) {
                let _ = PostThreadMessageW(me, ORDER, WPARAM(0), LPARAM(order(&l).map_or(0, |o| Box::into_raw(Box::new(o)) as isize)));
            }
            // Il programma non c'è più: si chiude anche questo
            std::process::exit(0);
        });
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(view) = open(Path::new(file)) else { return tell(WM_PLAY_END, 0, 1) };
        SetTimer(None, 0, 15, None);
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.hwnd.is_invalid() && m.message == ORDER {
                let o = (m.lParam.0 != 0).then(|| *Box::from_raw(m.lParam.0 as *mut Order));
                let was = TODO.with(|t| t.replace(o));
                // In pausa dove si è: basta fermarsi, senza andare a cercare il punto
                if let (Some(o), Some(old)) = (o.filter(|o| o.still && o.from < 0.0), was) {
                    TODO.with(|t| t.set(Some(Order { turn: o.turn, still: true, ..old })));
                    // Se ci si sta ancora spostando, arrivati lì ci si ferma
                    if matches!(STEP.with(|s| s.get()), Step::Playing | Step::Shown) {
                        STEP.with(|s| s.set(Step::Still));
                        answered();
                        if let Some(p) = player() { pause(&p); }
                        let _ = PostThreadMessageW(me, SHOW_STILL, WPARAM(0), LPARAM(0));
                    }
                    continue;
                }
                if !OPEN.with(|o| o.get()) { SINCE.with(|s| s.set(Some(Instant::now()))); }
                if o.is_none() { let _ = ShowWindow(view, SW_HIDE); }
                if o.is_some() { if OPEN.with(|o| o.get()) { seek(); } } else {
                    STEP.with(|s| s.set(Step::Still));
                    if let Some(p) = player() { pause(&p); }
                }
            }
            if m.hwnd.is_invalid() && m.message == WM_TIMER { watch(main, view); }
            if m.hwnd.is_invalid() && m.message == SHOW_STILL { if let Some(o) = TODO.with(|t| t.get()).filter(|o| o.still) { put(main, view, o.place); tell(WM_PLAY_AT, o.turn, (o.from * 1000.0) as isize); } }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// Mette il riquadro del video nella finestra del programma, al suo posto.
unsafe fn put(main: HWND, view: HWND, [x, y, w, h]: [i32; 4]) {
    if w <= 0 { return; }
    SetWindowLongPtrW(view, GWL_STYLE, (WS_CHILD | WS_DISABLED).0 as isize);
    let _ = SetParent(view, Some(main));
    let _ = SetWindowPos(view, Some(HWND_TOP), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED);
    if let Some(p) = player() { let _ = p.UpdateVideo(); }
}

/// Dice al programma a che punto siamo e si ferma alla fine del pezzo.
unsafe fn watch(main: HWND, view: HWND) {
    let step = STEP.with(|s| s.get());
    // Aprire il file può voler dire aspettare il disco: lì si ha più pazienza
    let wait = if OPEN.with(|o| o.get()) { 3.0 } else { 40.0 };
    if BROKEN.with(|b| b.replace(false)) || SINCE.with(|s| s.get()).is_some_and(|t| t.elapsed().as_secs_f32() > wait) { return rebuild(); }
    if step != Step::Playing && step != Step::Shown { return; }
    let (Some(p), Some(o)) = (player(), TODO.with(|t| t.get())) else { return };
    let Some(t) = p.GetPosition(&GUID::zeroed()).ok().map(|v| ticks(&v)) else { return };
    if step == Step::Playing {
        if t <= o.from { return; }
        answered();
        // Compare solo quando il video si muove: fino ad allora si vede il fotogramma fermo del programma.
        // Entra nella sua finestra adesso e non prima, perché aprendo il file l'avrebbe rallentata.
        put(main, view, o.place);
        STEP.with(|s| s.set(Step::Shown));
    }
    tell(WM_PLAY_AT, o.turn, (t * 1000.0) as isize);
    if t >= o.to {
        STEP.with(|s| s.set(Step::Still));
        let _ = p.Pause();
        tell(WM_PLAY_END, o.turn, 0);
    }
}

/// Il riquadro del video. Non disegna mai uno sfondo suo, che si vedrebbe come un lampo.
unsafe extern "system" fn screen(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(h, &mut ps);
            let _ = EndPaint(h, &ps);
            if OPEN.with(|o| o.get()) { if let Some(p) = player() { let _ = p.UpdateVideo(); } }
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// Apre il file, fermo e nascosto. Ritorna il riquadro.
unsafe fn open(file: &Path) -> windows::core::Result<HWND> {
    let wc = WNDCLASSW { lpfnWndProc: Some(screen), lpszClassName: w!("MultiToolVideo"), ..Default::default() };
    RegisterClassW(&wc);
    let view = CreateWindowExW(WS_EX_NOPARENTNOTIFY | WS_EX_TOOLWINDOW, w!("MultiToolVideo"), None, WS_POPUP | WS_DISABLED, 0, 0, 640, 360, None, None, None, None)?;
    VIEW.with(|v| v.set(view.0 as isize));
    FILE.with(|f| *f.borrow_mut() = file.into());
    load(view, file)?;
    Ok(view)
}

unsafe fn load(view: HWND, file: &Path) -> windows::core::Result<()> {
    // Caricato a mano: alcune edizioni di Windows non ce l'hanno e il resto deve funzionare lo stesso
    let lib = LoadLibraryExW(w!("mfplay.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
    let f = GetProcAddress(lib, windows::core::s!("MFPCreateMediaPlayer")).ok_or(E_NOTIMPL)?;
    let create: Create = std::mem::transmute(f);
    let cb: IMFPMediaPlayerCallback = Events.into();
    let mut raw = std::ptr::null_mut();
    create(PCWSTR::null(), false.into(), 0, cb.as_raw(), view, &mut raw).ok()?;
    let player = IMFPMediaPlayer::from_raw(raw);
    let w = wide(file);
    let mut item = None;
    player.CreateMediaItemFromURL(PCWSTR(w.as_ptr()), true, 0, Some(&mut item))?;
    PLAYER.with(|p| *p.borrow_mut() = Some(player.clone()));
    // Il pezzo non si dice al lettore: rifiuta una fine uguale alla durata, e cambiarlo vorrebbe dire riaprire tutto
    player.SetMediaItem(&item.ok_or(E_FAIL)?)
}
