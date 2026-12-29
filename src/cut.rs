//! Taglia un pezzo da un video o da un audio che hai già.
use crate::job::*;
use crate::media::{self, Kind};
use crate::win;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub struct Img { pub w: i32, pub h: i32, pub px: Vec<u8> }

#[derive(Default)]
pub struct Data {
    pub file: Option<PathBuf>,
    pub secs: f64,
    pub video: bool,
    pub from: f64,
    pub to: f64,
    /// Testo scritto da noi nelle due caselle: se cambia, l'ha cambiato l'utente
    pub shown: (String, String),
    pub strip: Vec<Img>,
    /// L'onda dei soli audio: il picco di ogni fettina, `rate` fettine al secondo
    pub peaks: Vec<u8>,
    pub rate: f64,
    /// La parte che si vede: inizio e durata in secondi
    pub view: (f64, f64),
    /// Il punto cliccato sull'onda: il play parte da lì
    pub cursor: Option<f64>,
    /// Si è toccata l'onda mentre suonava: al rilascio riparte da lì
    pub resume: bool,
    /// Scaricato apposta da YouTube: il pezzo va in questa cartella, e il file intero poi si cancella
    pub keep_in: Option<PathBuf>,
    pub first: Option<Img>,
    pub last: Option<Img>,
    asked: (f64, f64),
    busy: bool,
}
pub type Shared = Arc<Mutex<Data>>;

/// 83.4 -> "1:23,4", 83.45 -> "1:23,45"
pub fn time(t: f64) -> String {
    let d = (t * 100.0).round() as u64;
    let (s, dec) = (d / 100, d % 100);
    let mut o = if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) };
    if dec > 0 { o += &if dec % 10 == 0 { format!(",{}", dec / 10) } else { format!(",{dec:02}") }; }
    o
}

/// Per leggere e basta: niente centesimi, che ballano e non dicono niente.
pub fn tenths(t: f64) -> String { time((t * 10.0).round() / 10.0) }
pub fn whole(t: f64) -> String { time(t.round()) }
/// I decimi si leggono e si scelgono solo quando la barra mostra abbastanza poco da distinguerli.
pub fn fine(shown: f64) -> bool { shown < 240.0 }
pub fn read(t: f64, fine: bool) -> String { if fine { tenths(t) } else { whole(t) } }
/// Quanto dura, a parole: "15 min 27 s" non si confonde con un punto del video.
pub fn lasts(from: f64, to: f64, fine: bool) -> String {
    // La differenza tra i tempi come si leggono, se no i conti non tornano
    let k = if fine { 10.0 } else { 1.0 };
    let t = (to * k).round() / k - (from * k).round() / k;
    if t < 59.95 { return format!("{} s", format!("{:.1}", t).trim_end_matches(".0").replace('.', ",")); }
    let t = t.round() as u64;
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    let part = |n: u64, u: &str| if n > 0 { format!("{n} {u} ") } else { String::new() };
    (part(h, "h") + &part(m, "min") + &part(s, "s")).trim_end().to_string()
}

/// Fettine al secondo: 200, ma mai più di un milione e mezzo in tutto, così un file di ore non pesa di più.
pub fn rate_for(secs: f64) -> f64 { (1_440_000.0 / secs.max(1.0)).min(200.0) }

const HZ: f64 = 8000.0;

/// I picchi di un flusso di campioni a 16 bit, un pezzo alla volta: non serve tenere l'audio in memoria.
pub struct Peaks { pub out: Vec<u8>, per: f64, seen: u64, top: u16, half: Option<u8> }

impl Peaks {
    pub fn new(rate: f64) -> Peaks { Peaks { out: vec![], per: HZ / rate, seen: 0, top: 0, half: None } }
    pub fn take(&mut self, b: &[u8]) {
        for &x in b {
            let Some(low) = self.half.take() else { self.half = Some(x); continue };
            self.top = self.top.max(i16::from_le_bytes([low, x]).unsigned_abs());
            self.seen += 1;
            if self.seen as f64 >= (self.out.len() + 1) as f64 * self.per { self.push(); }
        }
    }
    fn push(&mut self) {
        // Radice: le parti piano si vedono lo stesso
        self.out.push(((self.top as f64 / 32768.0).sqrt() * 255.0).min(255.0) as u8);
        self.top = 0;
    }
    pub fn end(mut self) -> Vec<u8> { if self.top > 0 { self.push(); } self.out }
}

fn wave(job: &Job, file: &Path, secs: f64) -> Option<(Vec<u8>, f64)> {
    use std::io::Read;
    let rate = rate_for(secs);
    let mut c = tool("ffmpeg.exe");
    c.args(["-v", "quiet", "-nostdin", "-i"]).arg(file).args(["-map", "0:a:0", "-ac", "1", "-ar", "8000", "-f", "s16le", "pipe:1"]);
    let mut p = win::spawn(&mut c).ok()?;
    let mut out = p.child.stdout.take()?;
    let mut peaks = Peaks::new(rate);
    let mut b = [0u8; 65536];
    loop {
        if job.cancelled() { p.kill(); return None; }
        match out.read(&mut b) { Ok(0) | Err(_) => break, Ok(n) => peaks.take(&b[..n]) }
        job.set((peaks.out.len() as f64 / (secs * rate)).min(1.0) as f32, "Disegno l'onda...");
    }
    let _ = p.child.wait();
    let v = peaks.end();
    (!v.is_empty()).then_some((v, rate))
}

fn grab(args: &[&str], file: &Path, vf: &str, w: i32, h: i32) -> Option<Img> {
    use std::io::Read;
    let mut c = tool("ffmpeg.exe");
    c.args(["-v", "quiet", "-nostdin"]).args(args).arg("-i").arg(file).args(["-frames:v", "1"]).args([if vf.starts_with('[') { "-filter_complex" } else { "-vf" }, vf, "-f", "rawvideo", "-pix_fmt", "bgr0", "pipe:1"]);
    let mut p = win::spawn(&mut c).ok()?;
    let mut px = vec![];
    p.child.stdout.take()?.read_to_end(&mut px).ok()?;
    let _ = p.child.wait();
    (px.len() >= (w * h * 4) as usize).then_some(Img { w, h, px })
}

fn frame(file: &Path, t: f64, w: i32, h: i32, crop: bool) -> Option<Img> {
    let how = if crop { format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}") } else { format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2") };
    grab(&["-ss", &format!("{t:.3}")], file, &how, w, h)
}

pub const N: usize = 10;

pub fn open(job: &Job, file: PathBuf, d: Shared) -> Res {
    need_ffmpeg(job)?;
    job.set(-1.0, "Apro il file...");
    let i = media::probe(job, &file)?;
    if i.seconds < 0.2 { return Err(format!("{}: non riesco a leggere la durata.", win::file_name(&file))); }
    let video = media::kind(&file) == Some(Kind::Video) && i.w > 0;
    let keep_in = d.lock().unwrap().keep_in.take();
    *d.lock().unwrap() = Data { file: Some(file.clone()), secs: i.seconds, video, from: 0.0, to: i.seconds, view: (0.0, i.seconds), keep_in, asked: (-1.0, -1.0), ..Default::default() };
    wake(false, crate::pages::CUT);
    if video {
        for n in 0..N {
            job.check()?;
            job.set(n as f32 / N as f32, "Preparo l'anteprima...");
            let f = frame(&file, i.seconds * (n as f64 + 0.5) / N as f64, 120, 104, true);
            let mut x = d.lock().unwrap();
            if x.file.as_ref() != Some(&file) { break; }
            x.strip.push(f.unwrap_or(Img { w: 1, h: 1, px: vec![40, 40, 40, 0] }));
        }
    } else if let Some((v, rate)) = wave(job, &file, i.seconds) {
        let mut x = d.lock().unwrap();
        if x.file.as_ref() == Some(&file) { x.peaks = v; x.rate = rate; }
    }
    job.check()?;
    Ok((String::new(), vec![]))
}

/// Aggiorna i due fotogrammi di inizio e fine, uno alla volta e solo quando servono.
pub fn preview(d: &Shared) {
    let mut x = d.lock().unwrap();
    if !x.video || x.busy || x.asked == (x.from, x.to) || x.file.is_none() { return; }
    x.busy = true;
    let d = d.clone();
    drop(x);
    std::thread::spawn(move || loop {
        let (f, want, had) = {
            let mut x = d.lock().unwrap();
            let want = (x.from, x.to);
            if x.asked == want || x.file.is_none() { x.busy = false; break; }
            let had = std::mem::replace(&mut x.asked, want);
            (x.file.clone().unwrap(), want, had)
        };
        for (n, t, old) in [(0, want.0, had.0), (1, (want.1 - 0.08).max(0.0), had.1 - 0.08)] {
            if (t - old).abs() < 0.001 { continue; }
            let i = frame(&f, t, 588, 330, false);
            let mut x = d.lock().unwrap();
            if x.file.as_ref() == Some(&f) { if n == 0 { x.first = i } else { x.last = i } }
        }
        wake(false, crate::pages::CUT);
    });
}

/// La cartella degli audio scaricati per scegliere il pezzo sull'onda. Si svuota appena non servono.
pub fn fetched_dir() -> PathBuf { tools_dir().join("appunti").join("onda") }

pub fn drop_fetched() { let _ = std::fs::remove_dir_all(fetched_dir()); }

/// Il pezzo di un audio di YouTube: copiato com'è, con titolo e copertina, nella cartella scelta.
pub fn keep_piece(job: &Job, file: PathBuf, from: f64, to: f64, folder: PathBuf) -> Res {
    let out = win::unique(&folder, &win::stem(&file), "mp3");
    let a: Vec<String> = ["-ss", &format!("{from:.3}"), "-i", &file.display().to_string(), "-t", &format!("{:.3}", to - from), "-map", "0", "-c", "copy", "-id3v2_version", "3", &out.display().to_string()].iter().map(|x| x.to_string()).collect();
    if let Err(e) = media::ffmpeg(job, &a, to - from, 0.0, 1.0, "Salvo il pezzo") { let _ = std::fs::remove_file(&out); return Err(e); }
    Ok((format!("Fatto: {}, {}", win::file_name(&out), win::size(media::size(&out))), vec![out]))
}

pub fn cut(job: &Job, file: PathBuf, from: f64, to: f64, video: bool, exact: bool) -> Res {
    let ext = win::ext(&file);
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let copy = video && !exact;
    let out_ext = if copy { ext.as_str() } else if video { "mp4" } else if ["mp3", "wav", "m4a", "flac", "ogg", "opus"].contains(&ext.as_str()) { ext.as_str() } else { "mp3" };
    let out = media::output(&file, &format!("{}-taglio", win::stem(&file)), out_ext);
    let mut a = s(&["-ss", &format!("{from:.3}"), "-i", &file.display().to_string(), "-t", &format!("{:.3}", to - from)]);
    a.extend(if copy { s(&["-map", "0:v:0", "-map", "0:a?", "-c", "copy", "-avoid_negative_ts", "make_zero"]) }
        else if video { s(&["-map", "0:v:0", "-map", "0:a:0?", "-c:v", "libx264", "-crf", "18", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart"]) }
        else { match out_ext { "wav" => s(&["-vn"]), "flac" => s(&["-vn", "-c:a", "flac"]), "m4a" => s(&["-vn", "-c:a", "aac", "-b:a", "256k"]), "ogg" => s(&["-vn", "-c:a", "libvorbis", "-q:a", "7"]), "opus" => s(&["-vn", "-c:a", "libopus", "-b:a", "160k"]), _ => s(&["-map", "0:a:0", "-c:a", "libmp3lame", "-q:a", "0"]) } });
    a.push(out.display().to_string());
    if let Err(e) = media::ffmpeg(job, &a, to - from, 0.0, 1.0, "Taglio") { let _ = std::fs::remove_file(&out); return Err(e); }
    Ok((format!("Fatto: {}, {}", win::file_name(&out), win::size(media::size(&out))), vec![out]))
}

/// A finestra nascosta i fotogrammi grandi non servono: si rifanno alla riapertura.
pub fn rest(d: &Shared) {
    if let Ok(mut x) = d.try_lock() { if !x.busy { x.first = None; x.last = None; x.asked = (-1.0, -1.0); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tempi_fino_ai_centesimi() {
        for (t, s) in [(83.0, "1:23"), (83.4, "1:23,4"), (83.45, "1:23,45"), (83.05, "1:23,05"), (3723.0, "1:02:03")] { assert_eq!(time(t), s); }
    }
    #[test]
    fn durate_a_parole() {
        assert_eq!(lasts(415.3, 1342.7, false), "15 min 28 s");
        assert_eq!(lasts(10.0, 18.3, true), "8,3 s");
        assert_eq!(lasts(0.0, 60.0, true), "1 min");
        assert_eq!(lasts(0.0, 3725.0, false), "1 h 2 min 5 s");
        assert_eq!((read(415.3, false), read(83.4, true)), ("6:55".into(), "1:23,4".into()));
    }
    #[test]
    fn picchi_a_pezzi() {
        let mut p = Peaks::new(100.0);
        let s: Vec<u8> = (0..800).flat_map(|n| (if n < 400 { 0i16 } else { i16::MIN }).to_le_bytes()).collect();
        // Tagliato a metà di un campione, come può arrivare da un flusso
        p.take(&s[..801]);
        p.take(&s[801..]);
        assert_eq!(p.end(), [0, 0, 0, 0, 0, 255, 255, 255, 255, 255]);
        assert!(rate_for(60.0) == 200.0 && rate_for(36_000.0) * 36_000.0 <= 1_440_000.5);
    }
}
