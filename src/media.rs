//! Converti e comprimi: tutto passa da ffmpeg.
use crate::job::*;
use crate::win;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Image, Video, Audio }

pub const IMAGES: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "gif", "tif", "tiff", "heic", "heif", "hif", "avif", "ico", "jfif"];
pub const VIDEOS: &[&str] = &["mp4", "mkv", "mov", "avi", "webm", "wmv", "flv", "m4v", "mpg", "mpeg", "ts", "3gp"];
pub const AUDIOS: &[&str] = &["mp3", "wav", "m4a", "flac", "ogg", "opus", "aac", "wma", "aiff"];

pub fn kind(p: &Path) -> Option<Kind> {
    let e = win::ext(p);
    let e = e.as_str();
    if IMAGES.contains(&e) { Some(Kind::Image) } else if VIDEOS.contains(&e) { Some(Kind::Video) } else if AUDIOS.contains(&e) { Some(Kind::Audio) } else { None }
}

pub fn pattern(lists: &[&[&str]]) -> String {
    lists.iter().flat_map(|l| l.iter()).map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";")
}

pub fn formats(k: Kind) -> &'static [&'static str] {
    match k {
        Kind::Image => &["JPG", "PNG", "WebP", "BMP", "ICO"],
        Kind::Video => &["MP4", "MKV", "WebM", "GIF", "MP3", "WAV"],
        Kind::Audio => &["MP3", "WAV", "M4A", "FLAC", "OGG"],
    }
}

pub struct Info { pub seconds: f64, pub w: u32, h: u32, audio: bool, vcodec: String, acodec: String }

pub fn probe(job: &Job, f: &Path) -> Result<Info, String> {
    let mut i = Info { seconds: 0.0, w: 0, h: 0, audio: false, vcodec: String::new(), acodec: String::new() };
    let mut kind = String::new();
    let mut codec = String::new();
    let (ok, _) = run(job, tool("ffprobe.exe").args(["-v", "error", "-show_entries", "stream=codec_name,codec_type,width,height:format=duration", "-of", "default=nk=0:nw=1"]).arg(f), |l| {
        let Some((k, v)) = l.split_once('=') else { return };
        match k {
            "codec_name" => codec = v.into(),
            "codec_type" => {
                kind = v.into();
                if v == "audio" && !i.audio { i.audio = true; i.acodec = codec.clone(); }
                if v == "video" && i.vcodec.is_empty() { i.vcodec = codec.clone(); }
            }
            "width" if kind == "video" && i.w == 0 => i.w = v.parse().unwrap_or(0),
            "height" if kind == "video" && i.h == 0 => i.h = v.parse().unwrap_or(0),
            "duration" => i.seconds = v.parse().unwrap_or(0.0),
            _ => {}
        }
    })?;
    if ok { Ok(i) } else { Err(format!("{}: file rovinato o non riconosciuto.", win::file_name(f))) }
}

/// Esegue ffmpeg mostrando l'avanzamento tra `from` e `to`.
pub fn ffmpeg(job: &Job, args: &[String], secs: f64, from: f32, to: f32, label: &str) -> Result<(), String> {
    let mut c = tool("ffmpeg.exe");
    c.args(["-hide_banner", "-v", "error", "-nostdin", "-y", "-progress", "pipe:1", "-nostats"]).args(args);
    // Un file solo senza durata: barra animata. Più file: si vede a che punto siamo
    job.set(if secs > 0.0 || from > 0.0 || to < 1.0 { from } else { -1.0 }, label);
    let (ok, err) = run(job, &mut c, |l| {
        if let Some(us) = l.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok()) {
            if secs > 0.0 {
                let p = (us / 1e6 / secs).clamp(0.0, 1.0) as f32;
                job.set(from + (to - from) * p, format!("{label}, {:.0}%", p * 100.0));
            }
        }
    })?;
    if ok { return Ok(()); }
    let why = err.lines().last().unwrap_or("").chars().take(160).collect::<String>();
    Err(format!("ffmpeg si è fermato: {why}"))
}

fn args(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

/// Elabora i file uno alla volta: se uno fallisce si va avanti con gli altri.
fn each(job: &Job, files: Vec<PathBuf>, verb: &str, mut f: impl FnMut(&Path, f32, f32, &str) -> Result<Done, String>) -> Res {
    need_ffmpeg(job)?;
    let n = files.len();
    let (mut out, mut errors, mut notes) = (vec![], vec![], vec![]);
    let (mut before, mut after) = (0u64, 0u64);
    for (i, p) in files.iter().enumerate() {
        job.check()?;
        let label = if n > 1 { format!("{verb} {} di {n}", i + 1) } else { verb.to_string() };
        match f(p, i as f32 / n as f32, (i + 1) as f32 / n as f32, &label) {
            Ok(Done::File(o)) => {
                before += size(p);
                after += size(&o);
                out.push(o);
            }
            Ok(Done::Skip(note)) => notes.push(note),
            Err(e) if e == CANCELLED => return Err(e),
            Err(e) => errors.push(e),
        }
    }
    let mut t = match out.len() {
        0 => String::new(),
        1 => format!("Fatto: {}", win::file_name(&out[0])),
        k => format!("Fatto: {k} file"),
    };
    if verb == "Comprimo" && !out.is_empty() {
        let pc = (100.0 - after as f64 * 100.0 / before.max(1) as f64).min(99.0);
        t += &format!(", da {} a {} ({pc:.0}% in meno)", win::size(before), win::size(after));
    }
    if !t.is_empty() { t.push_str(". "); }
    for x in notes.iter().chain(errors.iter()).take(2) { t += x; t.push(' '); }
    let t = t.trim().to_string();
    if out.is_empty() && !errors.is_empty() { Err(t) } else { Ok((t, out)) }
}

pub struct Temp(pub PathBuf);
impl Drop for Temp { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }

/// Un'immagine che Windows non sa aprire, rifatta come PNG.
pub fn as_png(job: &Job, src: &Path) -> Result<Temp, String> {
    need_ffmpeg(job)?;
    flatten(job, src, 0.0, 1.0, "Apro la foto")?.ok_or_else(|| "Non riesco ad aprire questa immagine.".into())
}

/// Le foto HEIC degli iPhone sono fatte a tessere e ffmpeg non le filtra direttamente: prima si ricompongono.
fn flatten(job: &Job, src: &Path, a: f32, b: f32, label: &str) -> Result<Option<Temp>, String> {
    if !["heic", "heif", "hif"].contains(&win::ext(src).as_str()) { return Ok(None); }
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let t = Temp(std::env::temp_dir().join(format!("multi-tool-{}-{n}.png", std::process::id())));
    let mut c = args(&["-i"]);
    c.push(src.display().to_string());
    c.extend(args(&["-frames:v", "1", "-compression_level", "1", "-update", "1"]));
    c.push(t.0.display().to_string());
    ffmpeg(job, &c, 0.0, a, b, label)?;
    Ok(Some(t))
}

/// Prepara ogni immagine come JPEG dritto e di misura ragionevole, per metterla in un PDF.
pub fn for_pdf(job: &Job, files: &[PathBuf]) -> Result<Vec<Temp>, String> {
    need_ffmpeg(job)?;
    let mut out = vec![];
    for (i, f) in files.iter().enumerate() {
        job.check()?;
        let (a, b) = (i as f32 / files.len() as f32, (i + 1) as f32 / files.len() as f32);
        let label = format!("Preparo {} di {}", i + 1, files.len());
        let flat = flatten(job, f, a, b, &label)?;
        let t = Temp(std::env::temp_dir().join(format!("multi-tool-{}-pagina{i}.jpg", std::process::id())));
        let mut c = args(&["-i"]);
        c.push(flat.as_ref().map_or(f, |t| &t.0).display().to_string());
        c.extend(args(&["-filter_complex", "[0:v]scale='min(2400,iw)':'min(2400,ih)':force_original_aspect_ratio=decrease:flags=lanczos,format=rgba,split[a][b];[a]drawbox=c=white:t=fill:replace=1[w];[w][b]overlay=format=auto,format=yuvj420p", "-frames:v", "1", "-q:v", "4", "-update", "1"]));
        c.push(t.0.display().to_string());
        ffmpeg(job, &c, 0.0, a, b, &label).map_err(|e| if e == CANCELLED { e } else { format!("{} non si legge.", win::file_name(f)) })?;
        out.push(t);
    }
    Ok(out)
}

enum Done { File(PathBuf), Skip(String) }

thread_local!(static SIZES: std::cell::RefCell<std::collections::HashMap<PathBuf, u64>> = Default::default());
/// Peso di un file da mostrare in un elenco: chiesto al disco una volta sola, non a ogni fotogramma.
pub fn shown_size(p: &Path) -> u64 {
    SIZES.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(z) = s.get(p) { return *z; }
        let z = size(p);
        s.insert(p.into(), z);
        z
    })
}
pub fn forget_sizes() { SIZES.with(|s| s.borrow_mut().clear()); }

pub fn size(p: &Path) -> u64 { std::fs::metadata(p).map(|m| m.len()).unwrap_or(0) }

/// Scrive accanto all'originale; se lì non si può, in Download.
pub fn output(src: &Path, stem: &str, ext: &str) -> PathBuf {
    let dir = src.parent().unwrap_or(Path::new("."));
    let probe = dir.join(".multi-tool-prova");
    if std::fs::write(&probe, b"").is_ok() {
        let _ = std::fs::remove_file(&probe);
        win::unique(dir, stem, ext)
    } else {
        win::unique(&win::downloads(), stem, ext)
    }
}

fn guarded(out: PathBuf, r: Result<(), String>) -> Result<Done, String> {
    match r {
        Ok(()) if size(&out) > 0 => Ok(Done::File(out)),
        Ok(()) => { let _ = std::fs::remove_file(&out); Err("ffmpeg non ha prodotto nulla.".into()) }
        Err(e) => { let _ = std::fs::remove_file(&out); Err(e) }
    }
}

/// Una GIF animata resta animata, e si ripete.
const MOVING: [&str; 4] = ["-c:v", "libwebp_anim", "-loop", "0"];

/// `side`: lato lungo massimo per le immagini (0 = com'è).
pub fn convert(job: &Job, files: Vec<PathBuf>, fmt: &str, side: u32) -> Res {
    let fmt = fmt.to_lowercase();
    each(job, files, "Converto", |src, a, b, label| {
        let info = probe(job, src)?;
        let out = output(src, &win::stem(src), &fmt);
        let is_img = kind(src) == Some(Kind::Image);
        let mut c = args(&["-i"]);
        let side = if is_img { side } else { 0 };
        let fit = format!("scale='min({side},iw)':'min({side},ih)':force_original_aspect_ratio=decrease:flags=lanczos");
        let flat = if fmt == "ico" || side > 0 { flatten(job, src, a, b, label)? } else { None };
        c.push(flat.as_ref().map_or(src, |t| &t.0).display().to_string());
        let even = "scale=trunc(iw/2)*2:trunc(ih/2)*2";
        let v = |c: &mut Vec<String>, s: &[&str]| c.extend(args(s));
        match fmt.as_str() {
            "webp" if win::ext(src) == "gif" => { if side > 0 { v(&mut c, &["-vf", &fit]); } v(&mut c, &MOVING); v(&mut c, &["-quality", "90"]); }
            // La trasparenza in JPG diventerebbe nera: la mettiamo su bianco
            "jpg" if ["png", "webp", "gif", "ico", "tif", "tiff"].contains(&win::ext(src).as_str()) => v(&mut c, &["-filter_complex", &format!("[0:v]{},format=rgba,split[a][b];[a]drawbox=c=white:t=fill:replace=1[w];[w][b]overlay=format=auto,format=yuvj444p", if side > 0 { &fit } else { "null" }), "-frames:v", "1", "-q:v", "2", "-update", "1"]),
            "jpg" | "png" | "bmp" | "webp" if side > 0 && c.len() == 2 => {
                v(&mut c, &["-vf", &fit, "-frames:v", "1"]);
                match fmt.as_str() { "jpg" => v(&mut c, &["-q:v", "2", "-update", "1"]), "webp" => v(&mut c, &["-c:v", "libwebp", "-quality", "90"]), _ => v(&mut c, &["-update", "1"]) }
            }
            "jpg" => v(&mut c, &["-frames:v", "1", "-q:v", "2", "-update", "1"]),
            "png" | "bmp" => v(&mut c, &["-frames:v", "1", "-update", "1"]),
            "webp" => v(&mut c, &["-frames:v", "1", "-c:v", "libwebp", "-quality", "90"]),
            "ico" => v(&mut c, &["-vf", "scale=256:256:force_original_aspect_ratio=decrease,format=rgba,pad=256:256:(ow-iw)/2:(oh-ih)/2:color=0x00000000", "-frames:v", "1"]),
            "gif" => v(&mut c, &["-vf", "fps=12,scale='min(640,iw)':-2:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse=dither=bayer:bayer_scale=4"]),
            "mp4" | "mkv" => {
                v(&mut c, &["-map", "0:v:0", "-map", "0:a:0?"]);
                // Se è già H.264 basta cambiare contenitore: immediato e senza perdite
                if info.vcodec == "h264" { v(&mut c, &["-c:v", "copy"]) } else { v(&mut c, &["-c:v", "libx264", "-crf", "20", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-vf", even]) }
                if info.acodec == "aac" || info.acodec == "mp3" { v(&mut c, &["-c:a", "copy"]) } else { v(&mut c, &["-c:a", "aac", "-b:a", "192k"]) }
                if fmt == "mp4" { v(&mut c, &["-movflags", "+faststart"]) }
            }
            "webm" => v(&mut c, &["-map", "0:v:0", "-map", "0:a:0?", "-c:v", "libvpx-vp9", "-crf", "32", "-b:v", "0", "-row-mt", "1", "-deadline", "good", "-cpu-used", "5", "-pix_fmt", "yuv420p", "-c:a", "libopus", "-b:a", "128k"]),
            "mp3" => v(&mut c, &["-vn", "-c:a", "libmp3lame", "-q:a", "0"]),
            "wav" => v(&mut c, &["-vn", "-c:a", "pcm_s16le"]),
            "m4a" => v(&mut c, &["-vn", "-c:a", "aac", "-b:a", "256k"]),
            "flac" => v(&mut c, &["-vn", "-c:a", "flac"]),
            _ => v(&mut c, &["-vn", "-c:a", "libvorbis", "-q:a", "6"]),
        }
        if ["mp3", "wav", "m4a", "flac", "ogg"].contains(&fmt.as_str()) && !info.audio {
            return Err(format!("{} non ha audio.", win::file_name(src)));
        }
        c.push(out.display().to_string());
        let r = ffmpeg(job, &c, if is_img { 0.0 } else { info.seconds }, a, b, label);
        guarded(out, r)
    })
}

/// `level`: 0 leggera, 1 media, 2 forte (immagini). `mb`: peso massimo (video).
pub fn compress(job: &Job, files: Vec<PathBuf>, level: usize, mb: u32) -> Res {
    each(job, files, "Comprimo", |src, a, b, label| match kind(src) {
        Some(Kind::Image) => image(job, src, level, a, b, label),
        _ => video(job, src, mb, a, b, label),
    })
}

fn image(job: &Job, src: &Path, level: usize, a: f32, b: f32, label: &str) -> Result<Done, String> {
    let (side, jq, wq) = [(4000, "4", "85"), (2560, "6", "76"), (1600, "9", "62")][level.min(2)];
    let jpg = ["jpg", "jpeg", "jfif", "heic", "heif", "hif", "bmp", "tif", "tiff"].contains(&win::ext(src).as_str());
    let ext = if jpg { "jpg" } else { "webp" };
    let out = output(src, &format!("{}-compresso", win::stem(src)), ext);
    let mut c = args(&["-i"]);
    let flat = flatten(job, src, a, b, label)?;
    c.push(flat.as_ref().map_or(src, |t| &t.0).display().to_string());
    c.push("-vf".into());
    c.push(format!("scale='min({side},iw)':'min({side},ih)':force_original_aspect_ratio=decrease:flags=lanczos"));
    c.extend(if jpg { args(&["-frames:v", "1", "-q:v", jq, "-update", "1"]) } else { args(if win::ext(src) == "gif" { &MOVING } else { &["-frames:v", "1", "-c:v", "libwebp"] }) });
    if !jpg { c.extend(args(&["-quality", wq, "-compression_level", "6"])); }
    c.push(out.display().to_string());
    let r = ffmpeg(job, &c, 0.0, a, b, label);
    let d = guarded(out.clone(), r)?;
    if size(&out) >= size(src) {
        let _ = std::fs::remove_file(&out);
        return Ok(Done::Skip(format!("{} è già leggera.", win::file_name(src))));
    }
    Ok(d)
}

fn video(job: &Job, src: &Path, mb: u32, a: f32, b: f32, label: &str) -> Result<Done, String> {
    let limit = mb as u64 * 1_000_000;
    let name = win::file_name(src);
    if size(src) <= limit { return Ok(Done::Skip(format!("{name} pesa già meno di {mb} MB."))); }
    let info = probe(job, src)?;
    if info.seconds <= 0.0 { return Err(format!("{name}: non riesco a leggere la durata.")); }
    let out = output(src, &format!("{}-{mb}MB", win::stem(src)), "mp4");
    let log = std::env::temp_dir().join(format!("multi-tool-{}", std::process::id()));
    let mut factor = 0.96;
    let mut result = Err(String::new());
    for _ in 0..3 {
        let total = limit as f64 * 8.0 * factor / info.seconds / 1000.0; // kbit/s
        let audio = if !info.audio { 0.0 } else if total > 900.0 { 128.0 } else if total > 350.0 { 96.0 } else { 48.0 };
        let vb = total - audio;
        if vb < 60.0 {
            let max = limit as f64 * 8.0 / 1000.0 / 110.0 / 60.0;
            return Err(format!("{name} è troppo lungo per {mb} MB: a quel peso ci stanno circa {max:.0} minuti."));
        }
        // Meno dati = risoluzione più bassa, altrimenti si vede a quadretti
        let side = if vb < 350.0 { 640 } else if vb < 900.0 { 960 } else if vb < 2200.0 { 1280 } else { 1920 };
        let scale = format!("scale='min({side},iw)':'min({side},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2,format=yuv420p");
        let base = |pass: &str| {
            let mut c = args(&["-i"]);
            c.push(src.display().to_string());
            c.extend(args(&["-map", "0:v:0", "-map", "0:a:0?", "-c:v", "libx264", "-preset", "fast", "-vf", &scale, "-b:v", &format!("{vb:.0}k"), "-maxrate", &format!("{:.0}k", vb * 2.0), "-bufsize", &format!("{:.0}k", vb * 4.0), "-pass:v", pass, "-passlogfile:v"]));
            c.push(log.display().to_string());
            c
        };
        let mid = a + (b - a) * 0.4;
        let mut one = base("1");
        one.extend(args(&["-an", "-f", "null", "NUL"]));
        result = ffmpeg(job, &one, info.seconds, a, mid, &format!("{label}, prima passata"));
        if result.is_err() { break; }
        let mut two = base("2");
        if info.audio { two.extend(args(&["-c:a", "aac", "-ac", "2", "-b:a", &format!("{audio:.0}k")])); }
        two.extend(args(&["-movflags", "+faststart"]));
        two.push(out.display().to_string());
        result = ffmpeg(job, &two, info.seconds, mid, b, &format!("{label}, seconda passata"));
        if result.is_err() || size(&out) <= limit { break; }
        factor *= limit as f64 / size(&out) as f64 * 0.97;
    }
    for s in ["-0.log", "-0.log.mbtree", "-0.log.temp", "-0.log.mbtree.temp"] { let _ = std::fs::remove_file(format!("{}{s}", log.display())); }
    guarded(out, result)
}
