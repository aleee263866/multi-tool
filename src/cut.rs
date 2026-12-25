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
    pub first: Option<Img>,
    pub last: Option<Img>,
    asked: (f64, f64),
    busy: bool,
}
pub type Shared = Arc<Mutex<Data>>;

/// 83.4 -> "1:23,4"
pub fn time(t: f64) -> String {
    let d = (t * 10.0).round() as u64;
    let (s, dec) = (d / 10, d % 10);
    let mut o = if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) };
    if dec > 0 { o += &format!(",{dec}"); }
    o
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
    *d.lock().unwrap() = Data { file: Some(file.clone()), secs: i.seconds, video, from: 0.0, to: i.seconds, asked: (-1.0, -1.0), ..Default::default() };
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
    } else if let Some(w) = grab(&[], &file, "[0:a]aformat=channel_layouts=mono,showwavespic=s=1200x104:colors=#8a8590:scale=sqrt", 1200, 104) {
        d.lock().unwrap().strip.push(w);
    }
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
