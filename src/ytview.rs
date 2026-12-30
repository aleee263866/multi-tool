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
    /// I tempi scritti nelle caselle
    typed: (String, String),
}

impl View {
    pub fn new() -> View {
        View { found: Default::default(), from: 0.0, to: 0.0, pos: 0.0, placed: false, playing: false, until: 0.0, view: (0.0, 0.0), resume: false, peek: None, toggle: false, shown: false, asked: None, typed: Default::default() }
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
    /// Il pezzo è cambiato: si vede il fotogramma del bordo che si è mosso, e il cursore si sposta solo se il bordo lo raggiunge.
    fn cut(&mut self, f: f64, t: f64) {
        self.peek = Some(if f != self.from { f } else { t });
        (self.from, self.to) = (f, t);
        self.lost();
        self.pos = self.pos.clamp(f, t);
    }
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
pub struct Transport { pub play: bool, pub skip: f64, pub home: bool }

impl App {
    /// Sotto la barra, uguale per video e audio: un play solo, i 5 secondi e il ritorno all'inizio del pezzo.
    /// `whole`: non si è ancora scelto niente, e allora si dice come si fa.
    pub(crate) fn transport(&mut self, b: R, y: f32, playing: bool, whole: bool) -> Transport {
        let cx = b.x + b.w / 2.0;
        let play = self.ui.primary(id("tr-play", 0), r(cx - 32.0, y, 64.0, 40.0), "", None, true);
        let white = self.ui.th.on_acc;
        self.ui.icon(if playing { ic::PAUSE } else { ic::PLAY }, cx - 9.0, y + 11.0, 18.0, white);
        let home = self.ui.icon_button(id("tr-home", 0), r(cx - 132.0, y, 44.0, 40.0), ic::SKIP_BACK, true);
        let back = self.ui.skip_button(id("tr-back", 0), r(cx - 84.0, y, 44.0, 40.0), ic::ROTATE_CCW, "5");
        let on = self.ui.skip_button(id("tr-on", 0), r(cx + 40.0, y, 44.0, 40.0), ic::ROTATE_CW, "5");
        if whole { let c = self.ui.th.muted; self.ui.para(r(b.x, y + 2.0, b.w / 2.0 - 144.0, 38.0), "Trascina i due bordi per scegliere il pezzo", 13.0, c); }
        Transport { play, home, skip: if back { -5.0 } else if on { 5.0 } else { 0.0 } }
    }

    /// Il pezzo scelto, in numeri: l'inizio sotto il bordo sinistro, la fine sotto il destro, in mezzo quanto dura.
    /// I tempi si scrivono o si ritoccano con - e +. Ritorna quelli nuovi, se sono cambiati.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn trim(&mut self, b: R, y: f32, name: &str, (from, to): (f64, f64), secs: f64, fine: bool, shown: &mut (String, String)) -> Option<(f64, f64)> {
        let th = self.ui.th;
        let step = if fine { 0.1 } else { 1.0 };
        let mut out = None;
        let mut typed = [String::new(), String::new()];
        let ids = [id(name, 10), id(name, 11)];
        for n in 0..2 {
            let x = if n == 0 { b.x } else { b.right() - 164.0 };
            self.ui.text(r(x, y, 164.0, 18.0), ["Inizio", "Fine"][n], 13.0, 400, th.muted, Align::Center);
            let less = self.ui.button(id(name, 20 + n), r(x, y + 20.0, 34.0, 36.0), "", None);
            self.ui.icon(ic::MINUS, x + 9.0, y + 30.0, 16.0, th.text);
            typed[n] = self.ui.edit(ids[n], r(x + 38.0, y + 20.0, 88.0, 36.0), "0:00", false);
            let more = self.ui.button(id(name, 30 + n), r(x + 130.0, y + 20.0, 34.0, 36.0), "", None);
            self.ui.icon(ic::PLUS, x + 139.0, y + 30.0, 16.0, th.text);
            if less || more {
                let t = [from, to][n];
                let t = ((t / step).round() + if more { 1.0 } else { -1.0 }) * step;
                out = Some(if n == 0 { (t.clamp(0.0, (to - 0.1).max(0.0)), to) } else { (from, t.clamp((from + 0.1).min(secs), secs)) });
            }
        }
        let mid = r(b.x + 172.0, y, b.w - 344.0, 18.0);
        self.ui.text(mid, "Durata", 13.0, 400, th.muted, Align::Center);
        self.ui.text(r(mid.x, y + 20.0, mid.w, 36.0), &cut::lasts(from, to, fine), 20.0, 600, th.text, Align::Center);
        // La durata qui sopra è ancora quella di prima: si ridisegna
        if out.is_some() { self.spin = true; }
        let [a, z] = &typed;
        if out.is_none() && !shown.0.is_empty() && (a, z) != (&shown.0, &shown.1) {
            // Scritto a mano: vale appena ha senso
            if let (Ok(f), Ok(t)) = (job::parse_time(a), job::parse_time(z)) {
                let (f, t) = (f.unwrap_or(0.0).min(secs), t.unwrap_or(secs).min(secs));
                if t - f >= 0.1 { out = Some((f, t)); self.spin = true; }
            }
            *shown = typed.into();
            return out;
        }
        // Spostati in altro modo: le caselle seguono, ma mai mentre ci si scrive
        let (f, t) = out.unwrap_or((from, to));
        let read = |t: f64| if !fine && secs - t < 1.0 { cut::whole(t) } else { cut::tenths(t) };
        let want = (read(f), read(t));
        if *shown != want && !ids.contains(&self.ui.focus) {
            if let (Some(p), Some(q)) = (self.ui.edit_handle(ids[0]), self.ui.edit_handle(ids[1])) {
                set_edit_text(p, &want.0);
                set_edit_text(q, &want.1);
                *shown = want;
            }
        }
        out
    }

    /// Sotto la barra: i tempi di riferimento.
    pub(crate) fn ruler(&mut self, a: R, view: (f64, f64)) {
        let c = self.ui.th.muted;
        for k in 0..5 {
            let t = view.0 + view.1 * k as f64 / 4.0;
            let (x, al) = match k { 0 => (a.x, Align::Left), 4 => (a.right() - 80.0, Align::Right), _ => (a.x + a.w * k as f32 / 4.0 - 40.0, Align::Center) };
            self.ui.text(r(x, a.y, 80.0, a.h), &if view.1 < 20.0 { cut::tenths(t) } else { cut::whole(t) }, 12.0, 400, c, al);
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
        let h = (b.h - 338.0).max(150.0).min(b.w * 9.0 / 16.0);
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
        let bar = r(b.x + 22.0, y, b.w - 44.0, 56.0);
        self.ui.round(bar, 6.0, Some(th.card), Some((th.line, 1.0)));
        for k in 1..20 { self.ui.fill(r(bar.x + bar.w * k as f32 / 20.0, bar.y + if k % 5 == 0 { 18.0 } else { 24.0 }, 1.0, if k % 5 == 0 { 24.0 } else { 12.0 }), th.line); }
        let mut view = v.view;
        if v.playing && !self.ui.dragging() { play::follow(&mut view, v.pos, s.secs); }
        match self.ui.wave("yv", bar, s.secs, &mut view, v.from, v.to, true, v.pos) {
            // Tenendo fermo il bordo arriva lo stesso tempo di prima: non è cambiato niente
            Waved::Range(f, t) => if (f, t) != (v.from, v.to) { v.cut(f, t) },
            Waved::Cursor(t) => if t != v.pos {
                v.pos = t;
                v.again();
            },
            Waved::None => {}
        }
        v.view = view;
        y += bar.h + 12.0;
        self.ruler(r(bar.x, y, bar.w, 18.0), view);
        y += if view.1 < s.secs { 36.0 } else { 28.0 };
        let whole = v.from <= 0.0 && v.to >= s.secs;
        let t = self.transport(b, y, v.playing || v.resume, whole);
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
        if t.skip != 0.0 || t.home {
            v.pos = if t.home { v.from } else { (v.pos + t.skip).clamp(0.0, s.secs) };
            v.again();
            play::follow(&mut v.view, v.pos, s.secs);
            self.spin = true;
        }
        y += 50.0;
        let mut typed = std::mem::take(&mut v.typed);
        if let Some((f, t)) = self.trim(b, y, "yv", (v.from, v.to), s.secs, cut::fine(view.1), &mut typed) { v.cut(f, t); }
        v.typed = typed;
        y += 70.0;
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
