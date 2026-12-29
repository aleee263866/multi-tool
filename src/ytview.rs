//! Il video di YouTube dentro la pagina, per scegliere il pezzo guardandolo. Senza Edge: yt-dlp dà l'indirizzo di una
//! copia leggera e la apre il lettore di Windows che usa già Taglia, nel suo processo a parte.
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
    pub url: String,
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
    /// Il lettore non l'ha aperto in diretta: se ne sta usando una copia scaricata
    pub retried: bool,
}

impl View {
    pub fn new(url: String) -> View {
        View { url, found: Default::default(), from: 0.0, to: 0.0, pos: 0.0, placed: false, playing: false, until: 0.0, retried: false }
    }
    /// Il lettore è stato fermato o chiuso da fuori: la prossima volta si riparte da qui.
    pub fn lost(&mut self) { self.placed = false; self.playing = false; }
}

const FORMAT: &str = "18/b[height<=480][acodec!=none][vcodec^=avc1][protocol^=http]";

/// Dove sta la copia scaricata quando il lettore non apre il video in diretta
pub fn copy_dir() -> PathBuf { job::tools_dir().join("appunti").join("video") }
pub fn drop_copy() { let _ = std::fs::remove_dir_all(copy_dir()); }

/// Chiede a yt-dlp l'indirizzo della copia a 360p con l'audio dentro. Con `copy` la scarica: più lento, ma il lettore
/// apre sempre un file e dentro ci si sposta subito.
pub fn fetch(job: &Job, url: String, out: Arc<Mutex<Option<Stream>>>, copy: bool) -> job::Res {
    job::need_youtube(job)?;
    job.set(-1.0, "Apro il video...");
    let mut c = job::tool("yt-dlp.exe");
    c.args(["--ignore-config", "--no-playlist", "--encoding", "utf-8", "-f", FORMAT, "--print", "%(duration)s", "--print", "%(title)s"]);
    if copy {
        drop_copy();
        std::fs::create_dir_all(copy_dir()).map_err(|e| format!("Non riesco a scrivere sul disco: {e}"))?;
        c.args(["--print", "after_move:filepath", "--newline", "--progress", "--progress-template", "download:@P|%(progress._percent_str)s", "-o", "%(id)s.%(ext)s", "-P"]).arg(copy_dir());
    } else {
        c.args(["--print", "urls"]);
    }
    c.arg("--").arg(&url);
    let mut lines = vec![];
    let (ok, err) = job::run(job, &mut c, |l| match l.strip_prefix("@P|") {
        Some(p) => if let Ok(p) = p.trim().trim_end_matches('%').parse::<f32>() { job.set(p / 100.0, format!("Scarico una copia leggera da guardare: {p:.0}%")) },
        None => lines.push(l.to_string()),
    })?;
    match parse(&lines) {
        Some(s) if ok => { *out.lock().unwrap() = Some(s); Ok((String::new(), vec![])) }
        _ if err.contains("Requested format is not available") => Err("YouTube non mi dà la copia da guardare per questo video. Scrivi i tempi a mano: il download funziona lo stesso.".into()),
        _ if ok => Err("Questo video non si può guardare qui (è una diretta?). Scrivi i tempi a mano.".into()),
        _ => Err(job::explain(&err)),
    }
}

fn parse(l: &[String]) -> Option<Stream> {
    let [secs, title, address] = l else { return None };
    let secs: f64 = secs.parse().ok().filter(|s| *s > 0.5)?;
    (address.starts_with("https://") || PathBuf::from(address).is_file()).then(|| Stream { address: address.clone(), title: title.clone(), secs })
}

impl App {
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
            let text = if st.running || st.error { st.text.clone() } else { "Apro il video...".into() };
            self.ui.para(r(a.x + 24.0, a.y + 90.0, a.w - 48.0, 100.0), &text, 14.0, if st.error { th.text } else { th.muted });
            if st.running { self.spin = true; self.ui.progress(r(a.x + 24.0, a.y + 150.0, a.w - 48.0, 6.0), st.progress); }
            self.yt = Some(v);
            return;
        };
        if v.to <= v.from { (v.from, v.to) = (0.0, s.secs); }
        self.ui.path_text(r(b.x, b.y - 4.0, b.w - 130.0, 34.0), &s.title, 14.0, th.text);
        // Il video, in 16:9, quanto ci sta
        let h = (b.h - 176.0).max(150.0).min(b.w * 9.0 / 16.0);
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
        if v.playing {
            if let Some(t) = play::at() { v.pos = t; }
            if !play::on() { v.playing = false; v.placed = false; v.pos = v.pos.min(v.until); }
            else { self.spin = true; }
        } else if !v.placed && !self.ui.dragging() {
            v.placed = play::start(&file, v.pos, s.secs, Some(at), true);
        }
        let mut y = video.bottom() + 12.0;
        let bar = r(b.x + 12.0, y, b.w - 24.0, 28.0);
        self.ui.round(bar, 6.0, Some(th.card), None);
        let mut whole = (0.0, s.secs);
        match self.ui.wave("yv", bar, s.secs, &mut whole, v.from, v.to, false) {
            Waved::Range(f, t) => {
                // Si vede il fotogramma del bordo che si sta muovendo
                v.pos = if f != v.from { f } else { t };
                (v.from, v.to) = (f, t);
                v.lost();
            }
            Waved::Cursor(t) => { v.pos = t; v.lost(); }
            Waved::None => {}
        }
        self.ui.fill(r(bar.x + bar.w * (v.pos / s.secs) as f32 - 1.0, bar.y - 4.0, 2.0, bar.h + 8.0), th.text);
        y += 40.0;
        let label = if v.playing { "Pausa" } else { "Play" };
        if self.ui.primary(id("yv-play", 0), r(b.x, y, 108.0, 36.0), label, Some(if v.playing { ic::SQUARE } else { ic::PLAY }), true) {
            if v.playing {
                play::stop();
                v.lost();
            } else {
                let from = if v.pos >= s.secs - 0.2 { 0.0 } else { v.pos };
                v.playing = play::start(&file, from, s.secs, Some(at), false);
                (v.placed, v.until) = (v.playing, s.secs);
            }
        }
        self.ui.text(r(b.x + 120.0, y, 150.0, 36.0), &format!("{} di {}", cut::time(v.pos), cut::time(s.secs)), 13.0, 400, th.muted, Align::Left);
        let mut x = b.x + 274.0;
        let (c, n) = self.btn(id("yv-in", 0), x, y, 36.0, "Inizia qui", None);
        if c { v.from = v.pos; if v.to <= v.from + 0.1 { v.to = s.secs; } }
        x = n + 8.0;
        let (c, _) = self.btn(id("yv-out", 0), x, y, 36.0, "Finisci qui", None);
        if c { v.to = v.pos; if v.from >= v.to - 0.1 { v.from = 0.0; } }
        y += 48.0;
        self.ui.text(r(b.x, y, 200.0, 36.0), &format!("Pezzo: da {} a {}", cut::time(v.from), cut::time(v.to)), 14.0, 600, th.text, Align::Left);
        let (c, n) = self.btn(id("yv-again", 0), b.x + 232.0, y, 36.0, "Riascolta il pezzo", None);
        if c {
            v.pos = v.from;
            v.playing = play::start(&file, v.from, v.to, Some(at), false);
            (v.placed, v.until) = (v.playing, v.to);
        }
        let label = if self.cfg.yt_audio == 1 { "Scarica l'audio" } else if self.cfg.yt_audio == TEXT { "Usa questi tempi" } else { "Scarica il video" };
        if self.ui.primary(id("yv-get", 0), r((n + 8.0).max(b.right() - 180.0), y, 180.0, 36.0), label, Some(ic::DOWNLOAD), true) { self.cmds.push(Cmd::YtPiece(v.from, v.to)); }
        self.yt = Some(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn risposta_di_ytdlp() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let s = parse(&l(&["213", "Titolo | strano", "https://x.googlevideo.com/videoplayback?a=1"])).unwrap();
        assert!(s.secs == 213.0 && s.title == "Titolo | strano");
        // Una diretta non ha durata
        assert!(parse(&l(&["NA", "t", "https://x"])).is_none());
        assert!(parse(&l(&["10", "t"])).is_none());
    }
}
