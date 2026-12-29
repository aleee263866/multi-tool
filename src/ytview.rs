//! Il video di YouTube dentro la pagina, per scegliere il pezzo guardandolo. Senza Edge: yt-dlp scarica
//! una copia leggera e la apre il lettore di Windows che usa già Taglia, nel suo processo a parte.
use crate::job::{self, Job};
use crate::pages::{App, Cmd, TEXT, YOUTUBE};
use crate::ui::*;
use crate::icons as ic;
use crate::{cut, play};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::RECT;

#[derive(Clone)]
pub struct Stream { pub address: String, pub title: String, pub secs: f64 }

pub struct View {
    pub found: Arc<Mutex<Option<Stream>>>,
    pub from: f64,
    pub to: f64,
    /// Dove si è fermi
    pub pos: f64,
    /// Il lettore ha già il video aperto in quel punto
    placed: bool,
    pub playing: bool,
    /// Fin dove va quello che sta andando
    until: f64,
    /// La parte di video che la barra mostra: con la rotella si ingrandisce
    view: (f64, f64),
    /// Si è toccata la barra mentre andava: al rilascio riparte da lì
    resume: bool,
    /// Il bordo che si sta trascinando: se ne vede il fotogramma, ma il cursore resta dov'è
    peek: Option<f64>,
    /// Premuto spazio
    pub toggle: bool,
    /// Il lettore ha mostrato quello che gli si era chiesto
    shown: bool,
    /// Quando si è chiesto l'ultimo fotogramma, per non chiederne troppi trascinando
    asked: Option<std::time::Instant>,
}

impl View {
    pub fn new() -> View {
        View { found: Default::default(), from: 0.0, to: 0.0, pos: 0.0, placed: false, playing: false, until: 0.0, view: (0.0, 0.0), resume: false, peek: None, toggle: false, shown: false, asked: None }
    }
    /// Avanti o indietro con le frecce: se andava, va avanti da lì.
    pub fn step(&mut self, by: f64) {
        let secs = self.found.lock().unwrap().as_ref().map_or(0.0, |s| s.secs);
        self.pos = (self.pos + by).clamp(0.0, secs);
        self.again();
    }
    /// Il posto o il punto sono cambiati: si rifà, e se andava riparte.
    pub fn again(&mut self) { self.resume |= self.playing; (self.playing, self.placed) = (false, false); }
    /// Il lettore è stato fermato o chiuso da fuori: la prossima volta si riparte da qui.
    pub fn lost(&mut self) { self.placed = false; self.playing = false; self.resume = false; }
}

const FORMAT: &str = "18/b[height<=480][acodec!=none][vcodec^=avc1][protocol^=http]";

/// Dove sta la copia da guardare
pub fn copy_dir() -> PathBuf { job::tools_dir().join("appunti").join("video") }
pub fn drop_copy() { let _ = std::fs::remove_dir_all(copy_dir()); }

/// Scarica con yt-dlp la copia a 360p con l'audio dentro. In diretta il lettore di Windows spesso non la apre; da un
/// file invece va sempre, e ci si sposta subito.
pub fn fetch(job: &Job, url: String, out: Arc<Mutex<Option<Stream>>>) -> job::Res {
    job::need_youtube(job)?;
    // Se non va, si guarda se è uscito un yt-dlp nuovo e si riprova
    let (found, errors) = job::each_link(job, &[url], |_, u| copy(job, u).map(|s| vec![s]))?;
    let Some(s) = found.into_iter().next() else { return Err(errors.into_iter().next().unwrap_or_default()) };
    *out.lock().unwrap() = Some(s);
    Ok((String::new(), vec![]))
}

fn copy(job: &Job, url: &str) -> Result<Stream, String> {
    job.set(-1.0, "Cerco il video su YouTube...");
    drop_copy();
    std::fs::create_dir_all(copy_dir()).map_err(|e| format!("Non riesco a scrivere sul disco: {e}"))?;
    let mut c = job::tool("yt-dlp.exe");
    c.args(["--ignore-config", "--no-playlist", "--encoding", "utf-8", "-f", FORMAT, "--print", "%(duration)s", "--print", "%(title)s", "--print", "after_move:filepath"]);
    c.args(["--newline", "--progress", "--progress-template", "download:@P|%(progress._percent_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes,progress.total_bytes_estimate)s", "-o", "%(id)s.%(ext)s", "-P"]).arg(copy_dir());
    c.arg("--").arg(url);
    let mut lines = vec![];
    let (ok, err) = job::run(job, &mut c, |l| match l.strip_prefix("@P|") {
        Some(p) => {
            let v: Vec<&str> = p.split('|').map(str::trim).collect();
            let Ok(pc) = v[0].trim_end_matches('%').trim().parse::<f32>() else { return };
            let byte = |n: usize| v.get(n).and_then(|s| s.parse::<f64>().ok()).filter(|b| *b > 0.0);
            let size = match (byte(1), byte(2)) { (Some(d), Some(all)) => format!(", {} di {}", job::megabytes(d), job::megabytes(all)), _ => String::new() };
            job.set(pc / 100.0, format!("Preparo una copia leggera da guardare: {pc:.0}%{size}"))
        }
        None => lines.push(l.to_string()),
    })?;
    match parse(&lines) {
        Some(s) if ok => Ok(s),
        _ if err.contains("Requested format is not available") => Err("YouTube non mi dà la copia da guardare per questo video. Scrivi i tempi a mano: il download funziona lo stesso.".into()),
        _ if ok => Err("Questo video non si può guardare qui (è una diretta?). Scrivi i tempi a mano.".into()),
        _ => Err(job::explain(&err)),
    }
}

fn parse(l: &[String]) -> Option<Stream> {
    let [secs, title, address] = l else { return None };
    let secs: f64 = secs.parse().ok().filter(|s| *s > 0.5)?;
    (!address.is_empty()).then(|| Stream { address: address.clone(), title: title.clone(), secs })
}

/// Quello che si è premuto sotto la barra.
pub struct Transport { pub play: bool, pub skip: f64, pub set_in: bool, pub set_out: bool }

impl App {
    /// Sotto la barra, uguale per video e audio: al centro il play e i 5 secondi, ai lati i bordi del pezzo. I pulsanti
    /// dicono il tempo a cui li si mette, che è quello del cursore.
    pub(crate) fn transport(&mut self, b: R, y: f32, playing: bool, pos: f64) -> Transport {
        let cx = b.x + b.w / 2.0;
        let play = self.ui.primary(id("tr-play", 0), r(cx - 32.0, y, 64.0, 40.0), "", None, true);
        let white = self.ui.th.on_acc;
        self.ui.icon(if playing { ic::PAUSE } else { ic::PLAY }, cx - 9.0, y + 11.0, 18.0, white);
        let back = self.ui.skip_button(id("tr-back", 0), r(cx - 84.0, y, 44.0, 40.0), ic::ROTATE_CCW, "5");
        let on = self.ui.skip_button(id("tr-on", 0), r(cx + 40.0, y, 44.0, 40.0), ic::ROTATE_CW, "5");
        // Mentre va i decimi correrebbero e basta
        let t = if playing { cut::time(pos.floor()) } else { cut::tenths(pos) };
        let w = ((b.w - 190.0) / 2.0).min(190.0);
        let set_in = self.ui.button(id("tr-in", 0), r(b.x, y + 2.0, w, 36.0), &format!("Inizia da {t}"), Some(ic::ARROW_LEFT_TO_LINE));
        let set_out = self.ui.button(id("tr-out", 0), r(b.right() - w, y + 2.0, w, 36.0), &format!("Finisci a {t}"), Some(ic::ARROW_RIGHT_TO_LINE));
        Transport { play, set_in, set_out, skip: if back { -5.0 } else if on { 5.0 } else { 0.0 } }
    }

    /// Sotto la barra: i tempi di riferimento.
    pub(crate) fn ruler(&mut self, a: R, view: (f64, f64)) {
        let c = self.ui.th.muted;
        for k in 0..5 {
            let t = view.0 + view.1 * k as f64 / 4.0;
            let (x, al) = match k { 0 => (a.x, Align::Left), 4 => (a.right() - 80.0, Align::Right), _ => (a.x + a.w * k as f32 / 4.0 - 40.0, Align::Center) };
            self.ui.text(r(x, a.y, 80.0, a.h), &if view.1 < 20.0 { cut::tenths(t) } else { cut::time(t.floor()) }, 12.0, 400, c, al);
        }
    }

    /// La pagina YouTube mentre si guarda il video.
    pub fn viewer(&mut self, b: R) {
        let th = self.ui.th;
        let Some(mut v) = self.yt.take() else { return };
        let found = v.found.lock().unwrap().clone();
        if self.ui.button(id("yv-close", 0), r(b.right() - 116.0, b.y - 4.0, 116.0, 34.0), "Chiudi video", None) { self.cmds.push(Cmd::YtClose); }
        let Some(s) = found else {
            let a = r(b.x, b.y + 42.0, b.w, 220.0);
            self.ui.card(a);
            let st = self.jobs[YOUTUBE].state();
            let text = if st.running || st.error { st.text.clone() } else { "Cerco il video su YouTube...".into() };
            self.ui.para(r(a.x + 24.0, a.y + 90.0, a.w - 48.0, 100.0), &text, 14.0, if st.error { th.text } else { th.muted });
            if st.running { self.spin = true; self.ui.progress(r(a.x + 24.0, a.y + 150.0, a.w - 48.0, 6.0), st.progress); }
            self.yt = Some(v);
            return;
        };
        if v.to <= v.from { (v.from, v.to) = (0.0, s.secs); }
        self.ui.path_text(r(b.x, b.y - 4.0, b.w - 130.0, 34.0), &s.title, 14.0, th.text);
        // Il video, in 16:9, quanto ci sta
        let h = (b.h - 318.0).max(150.0).min(b.w * 9.0 / 16.0);
        let w = (h * 16.0 / 9.0).min(b.w);
        let video = r(b.x + (b.w - w) / 2.0, b.y + 38.0, w, h);
        self.ui.fill(video, 0x000000);
        self.ui.text(r(video.x, video.y + video.h / 2.0 - 12.0, video.w, 24.0), "Carico il video...", 14.0, 400, 0x9A959C, Align::Center);
        let k = self.ui.s;
        let px = |x: f32| (x * k).round() as i32;
        let at = RECT { left: px(video.x), top: px(video.y), right: px(video.right()), bottom: px(video.bottom()) };
        let file = PathBuf::from(&s.address);
        // Chiusa la finestra il lettore se n'è andato
        if v.placed && !play::loaded() { v.lost(); }
        // Il lettore si comanda subito e non con un comando, che aspetterebbe il prossimo clic
        let go = |v: &mut View, from: f64, to: f64| {
            v.pos = from;
            v.playing = play::start(&file, from, to, Some(at), false);
            (v.shown, v.asked) = (false, Some(std::time::Instant::now()));
            (v.placed, v.until, v.resume) = (v.playing, to, false);
        };
        let hold = |v: &mut View| {
            v.placed = play::start(&file, v.peek.unwrap_or(v.pos), s.secs, Some(at), true);
            v.shown = false;
            (v.playing, v.asked) = (false, Some(std::time::Instant::now()));
        };
        // Lasciato il bordo si torna a vedere il punto del cursore
        if v.peek.is_some() && !self.ui.dragging() { v.peek = None; v.placed = false; }
        if v.playing {
            if let Some(t) = play::at() { v.pos = t; }
            // Arrivato in fondo: il lettore resta fermo sull'ultimo fotogramma
            if !play::on() { v.playing = false; v.pos = v.until; v.shown = true; }
            else { self.spin = true; }
        } else if v.resume && !self.ui.dragging() {
            let to = play::span(v.pos, v.from, v.to, s.secs).1;
            let from = v.pos;
            go(&mut v, from, to);
        } else if !v.placed && (!self.ui.dragging() || v.asked.is_none_or(|t| t.elapsed().as_millis() > 200)) {
            hold(&mut v);
        }
        // Senza niente di nuovo sotto gli occhi, si vede che sta lavorando
        if play::at().is_some() { v.shown = true; }
        if !v.shown && v.asked.is_some_and(|t| t.elapsed().as_millis() > 350) { self.ui.progress(r(video.x, video.bottom() + 1.0, video.w, 3.0), -1.0); }
        if !v.shown || !v.placed || v.resume { self.spin = true; }
        let mut y = video.bottom() + 26.0;
        let bar = r(b.x + 22.0, y, b.w - 44.0, 60.0);
        self.ui.round(bar, 6.0, Some(th.card), Some((th.line, 1.0)));
        for k in 1..20 { self.ui.fill(r(bar.x + bar.w * k as f32 / 20.0, bar.y + if k % 5 == 0 { 18.0 } else { 24.0 }, 1.0, if k % 5 == 0 { 24.0 } else { 12.0 }), th.line); }
        let mut view = v.view;
        if v.playing && !self.ui.dragging() { play::follow(&mut view, v.pos, s.secs); }
        match self.ui.wave("yv", bar, s.secs, &mut view, v.from, v.to, true, v.pos) {
            // Tenendo fermo il bordo arriva lo stesso tempo di prima: non è cambiato niente
            Waved::Range(f, t) => if (f, t) != (v.from, v.to) {
                // Si vede il fotogramma del bordo che si sta muovendo
                let edge = if f != v.from { f } else { t };
                (v.from, v.to) = (f, t);
                v.lost();
                v.peek = Some(edge);
                // Il cursore si muove solo se il bordo lo raggiunge
                v.pos = v.pos.clamp(f, t);
            },
            Waved::Cursor(t) => if t != v.pos {
                v.pos = t;
                v.again();
            },
            Waved::None => {}
        }
        v.view = view;
        y += bar.h + 8.0;
        self.ruler(r(bar.x, y, bar.w, 18.0), view);
        y += if view.1 < s.secs { 36.0 } else { 28.0 };
        let t = self.transport(b, y, v.playing || v.resume, v.pos);
        if t.play || std::mem::take(&mut v.toggle) {
            if v.playing {
                // Fermi dove si è, senza ricaricare niente
                play::hold();
                (v.playing, v.resume, v.placed) = (false, false, true);
            } else {
                let (from, to) = play::span(v.pos, v.from, v.to, s.secs);
                go(&mut v, from, to);
            }
        }
        if t.skip != 0.0 {
            v.pos = (v.pos + t.skip).clamp(0.0, s.secs);
            v.again();
            play::follow(&mut v.view, v.pos, s.secs);
            self.spin = true;
        }
        if t.set_in { v.from = v.pos; if v.to <= v.from + 0.1 { v.to = s.secs; } }
        if t.set_out {
            v.to = v.pos;
            if v.from >= v.to - 0.1 { v.from = 0.0; }
            // La fine è qui: non si va oltre
            if v.playing { play::hold(); (v.playing, v.placed) = (false, true); }
        }
        y += 52.0;
        let whole = v.from <= 0.0 && v.to >= s.secs;
        let what = if whole { format!("Tutto il video, dura {}", cut::long(s.secs)) } else { format!("Da {} a {}, dura {}", cut::tenths(v.from), cut::tenths(v.to), cut::long(v.to - v.from)) };
        self.ui.text(r(b.x, y, b.w - 170.0, 36.0), &what, 14.0, 600, th.text, Align::Left);
        if !whole && self.ui.button(id("yv-again", 0), r(b.right() - 160.0, y, 160.0, 36.0), "Guarda il pezzo", Some(ic::PLAY)) {
            let (from, to) = (v.from, v.to);
            go(&mut v, from, to);
        }
        y += 48.0;
        let label = match (self.cfg.yt_audio, whole) { (1, true) => "Scarica tutto l'audio", (1, false) => "Scarica l'audio di questo pezzo", (TEXT, _) => "Usa questi tempi", (_, true) => "Scarica tutto il video", _ => "Scarica questo pezzo" };
        if self.ui.primary(id("yv-get", 0), r(b.x, y, b.w, 42.0), label, Some(ic::DOWNLOAD), true) { self.cmds.push(Cmd::YtPiece(v.from, v.to)); }
        self.yt = Some(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn risposta_di_ytdlp() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let s = parse(&l(&["213", "Titolo | strano", "C:\\copie\\x.mp4"])).unwrap();
        assert!(s.secs == 213.0 && s.title == "Titolo | strano");
        // Una diretta non ha durata
        assert!(parse(&l(&["NA", "t", "x.mp4"])).is_none());
        assert!(parse(&l(&["10", "t"])).is_none());
    }
}
