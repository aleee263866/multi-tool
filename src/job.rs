//! Lavori in secondo piano, componenti esterni (yt-dlp, ffmpeg, Deno) e download HTTP.
use crate::win::{self, wide};
use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_JOB: u32 = WM_APP + 1;
pub static MAIN: AtomicIsize = AtomicIsize::new(0);

/// Sveglia la finestra: `done` se il lavoro dello strumento `id` è finito.
pub fn wake(done: bool, id: usize) {
    let h = HWND(MAIN.load(Ordering::Relaxed) as *mut c_void);
    unsafe { let _ = PostMessageW(Some(h), WM_JOB, WPARAM(done as usize), LPARAM(id as isize)); }
}

#[derive(Default, Clone)]
pub struct State {
    pub running: bool,
    pub text: String,
    /// Negativo = durata sconosciuta
    pub progress: f32,
    pub error: bool,
    /// File prodotti, per "Mostra nella cartella"
    pub files: Vec<PathBuf>,
}

#[derive(Default)]
struct Inner { state: Mutex<State>, cancel: AtomicBool, id: usize }

#[derive(Clone)]
pub struct Job(Arc<Inner>);

pub type Res = Result<(String, Vec<PathBuf>), String>;
pub const CANCELLED: &str = "Annullato.";

impl Job {
    pub fn new(id: usize) -> Job { Job(Arc::new(Inner { id, ..Default::default() })) }
    fn lock(&self) -> MutexGuard<'_, State> { self.0.state.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn state(&self) -> State { self.lock().clone() }
    pub fn running(&self) -> bool { self.lock().running }
    pub fn cancelled(&self) -> bool { self.0.cancel.load(Ordering::Relaxed) }
    pub fn cancel(&self) {
        self.0.cancel.store(true, Ordering::Relaxed);
        self.lock().text = "Annullo...".into();
    }
    pub fn check(&self) -> Result<(), String> { if self.cancelled() { Err(CANCELLED.into()) } else { Ok(()) } }
    pub fn clear(&self) { let mut s = self.lock(); if !s.running { *s = State::default(); } }

    pub fn set(&self, progress: f32, text: impl Into<String>) {
        if self.cancelled() { return; }
        let t = text.into();
        {
            let mut s = self.lock();
            // Niente ridisegni inutili
            if s.text == t && (s.progress - progress).abs() < 0.002 { return; }
            s.text = t;
            s.progress = progress;
        }
        wake(false, self.0.id);
    }

    pub fn fail(&self, text: &str) {
        *self.lock() = State { text: text.into(), error: true, ..Default::default() };
    }

    pub fn done(&self, text: String) { *self.lock() = State { text, ..Default::default() }; }

    pub fn start(&self, f: impl FnOnce(&Job) -> Res + Send + 'static) {
        {
            let mut s = self.lock();
            if s.running { return; }
            *s = State { running: true, text: "Preparo...".into(), progress: -1.0, ..Default::default() };
        }
        self.0.cancel.store(false, Ordering::Relaxed);
        let me = self.clone();
        std::thread::spawn(move || {
            // Un file malformato non deve far cadere tutto il programma
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&me)))
                .unwrap_or_else(|_| Err("Questo file mi ha mandato in confusione: probabilmente è rovinato.".into()));
            let mut s = me.lock();
            *s = match r {
                Ok((text, files)) => State { text, files, progress: 1.0, ..Default::default() },
                Err(text) => State { error: text != CANCELLED, text, ..Default::default() },
            };
            drop(s);
            wake(true, me.0.id);
        });
    }
}

// ---------- Componenti ----------

pub fn tools_dir() -> PathBuf { win::local_data().join("componenti") }

const YTDLP: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const FFMPEG: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-win64-gpl-shared.zip";
const DENO: &str = "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip";

/// Gli appunti che yt-dlp e Deno prendono per andare più svelti: qui, e non sparsi per il PC
pub fn cache_dir() -> PathBuf { tools_dir().join("appunti") }

pub fn has_ffmpeg() -> bool {
    let d = tools_dir();
    d.join("ffmpeg.exe").exists() && d.join("ffprobe.exe").exists()
}
/// Per leggere un video, sottotitoli compresi, ffmpeg non serve
pub fn has_captions() -> bool { let d = tools_dir(); d.join("yt-dlp.exe").exists() && d.join("deno.exe").exists() }
pub fn has_youtube() -> bool { has_ffmpeg() && has_captions() }

const YTDLP_SUM: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";
const FFMPEG_SUM: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download/checksums.sha256";
const DENO_SUM: &str = "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip.sha256sum";

/// Scarica in memoria qualcosa di piccolo. None se non arriva entro pochi secondi.
pub fn http_small(url: &str, max: usize) -> Option<Vec<u8>> { http_ask(url, max, None) }

/// Lo stesso, mandando prima `json` se c'è.
pub fn http_ask(url: &str, max: usize, json: Option<&str>) -> Option<Vec<u8>> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    let (whost, wpath) = (wide(host), wide(format!("/{path}")));
    unsafe {
        let open = |p: *mut c_void| (!p.is_null()).then_some(Net(p));
        let s = open(WinHttpOpen(w!("Multi-Tool/1.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let _ = WinHttpSetTimeouts(s.0, 4000, 4000, 6000, 6000);
        let c = open(WinHttpConnect(s.0, PCWSTR(whost.as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let q = open(WinHttpOpenRequest(c.0, if json.is_some() { w!("POST") } else { w!("GET") }, PCWSTR(wpath.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        let kind: Vec<u16> = "Content-Type: application/json".encode_utf16().collect();
        let n = json.map_or(0, |j| j.len() as u32);
        WinHttpSendRequest(q.0, json.map(|_| &kind[..]), json.map(|j| j.as_ptr() as *const c_void), n, n, 0).ok()?;
        WinHttpReceiveResponse(q.0, std::ptr::null_mut()).ok()?;
        let (mut b, mut n) = ([0u16; 32], 64u32);
        WinHttpQueryHeaders(q.0, WINHTTP_QUERY_STATUS_CODE, PCWSTR::null(), Some(b.as_mut_ptr() as *mut c_void), &mut n, std::ptr::null_mut()).ok()?;
        if win::from_wide(&b).trim() != "200" { return None; }
        let mut out = vec![];
        let mut buf = vec![0u8; 32 * 1024];
        loop {
            let mut n = 0u32;
            WinHttpReadData(q.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut n).ok()?;
            if n == 0 { return Some(out); }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > max { return None; }
        }
    }
}

/// L'impronta pubblicata per `name`: vale sia l'elenco "impronta  nome" sia il file con una sola impronta.
fn published(list: &str, name: &str) -> Option<String> {
    let hash = |l: &str| l.split_whitespace().map(|w| w.trim_start_matches('\\')).find(|w| w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_lowercase);
    let named = list.lines().filter(|l| l.split_whitespace().last().is_some_and(|w| w.trim_start_matches('*') == name)).find_map(hash);
    let all: Vec<String> = list.lines().filter_map(hash).collect();
    named.or_else(|| (all.len() == 1).then(|| all[0].clone()))
}

const FIRST: &str = "Solo la prima volta: scarico";

/// Scarica e accetta il file solo se la sua impronta SHA-256 è quella pubblicata dagli autori.
fn get_checked(job: &Job, url: &str, sums: &str, to: &Path, name: &str) -> Result<(), String> {
    let list = to.with_extension("impronte");
    let file = url.rsplit('/').next().unwrap_or("");
    let mut last = String::new();
    // Se esce una versione nuova proprio in quel momento, file e impronta possono non combaciare: si riprova
    for _ in 0..2 {
        http_get(job, url, to, name, FIRST)?;
        job.set(-1.0, format!("Controllo l'impronta di {name}..."));
        let r = http_get(job, sums, &list, name, FIRST);
        let want = r.and_then(|_| std::fs::read_to_string(&list).map_err(disk_error));
        let _ = std::fs::remove_file(&list);
        let got = win::sha256(to).map_err(disk_error);
        match (want, got) {
            (Ok(w), Ok(g)) if published(&w, file).as_deref() == Some(g.as_str()) => return Ok(()),
            (Err(e), _) | (_, Err(e)) => last = e,
            _ => last = format!("{name} non corrisponde all'impronta pubblicata dagli autori: l'ho cancellato per sicurezza. Riprova più tardi."),
        }
        let _ = std::fs::remove_file(to);
        job.check()?;
    }
    Err(last)
}

/// Lettore di testo: versioni fisse con la loro impronta, prese dall'archivio ufficiale dei pacchetti Python.
const READER: [(&str, &str); 3] = [
    ("https://files.pythonhosted.org/packages/95/6b/9867b4316ef83931a631470c9a79145a4f1206866085363b012b7bf58c75/rapidocr-3.10.1-py3-none-any.whl", "2ee479ab844a802aaffb22b8dd3ae05b5a5f73094578cfdd533c16bf8431a31d"),
    ("https://files.pythonhosted.org/packages/a9/3e/27039badc39a1b01628b6b40b1ff1bf4a886e6dfb2f311c483606b7c86f7/onnxruntime-1.32.0-cp312-cp312-win_amd64.whl", "efe7456952c243a05a53d5b8732953625144642c2f3989094277f6217f0c0c40"),
    ("https://files.pythonhosted.org/packages/98/33/be9ef68901200813fc174a06758b4ae48ca4eb58fa783280dd879d5fd048/msvc_runtime-14.51.36231-cp312-cp312-win_amd64.whl", "89f70d1a37bb64164cdb09d02dd82d6b1400e1310be2995b4ed5a9f23efe2222"),
];
pub fn reader_dir() -> PathBuf { tools_dir().join("lettore") }
/// L'ultimo file messo a posto è la libreria: se c'è lei, c'è tutto.
pub fn has_reader() -> bool { reader_dir().join("onnxruntime.dll").exists() }

pub fn need_reader(job: &Job) -> Result<(), String> {
    let _one = INSTALLING.lock().unwrap_or_else(|e| e.into_inner());
    if has_reader() { return Ok(()); }
    const NAME: &str = "il lettore di testo";
    let d = reader_dir();
    let keep = |n: &str| {
        let f = n.rsplit('/').next()?;
        Some(match f {
            "PP-OCRv6_det_small.onnx" => "righe.onnx",
            "PP-OCRv6_rec_small.onnx" => "lettere.onnx",
            "onnxruntime.dll" | "msvcp140.dll" | "msvcp140_1.dll" | "vcruntime140.dll" | "vcruntime140_1.dll" => f,
            _ => return None,
        }.to_string())
    };
    // La libreria grande per ultima
    for (n, i) in [0usize, 2, 1].into_iter().enumerate() {
        let (url, sha) = READER[i];
        let zip = d.join(format!("pezzo{n}.zip"));
        http_get(job, url, &zip, &format!("{NAME}, pezzo {} di 3", n + 1), FIRST)?;
        job.set(-1.0, "Controllo e sistemo il lettore...");
        let r = if win::sha256(&zip).is_ok_and(|h| h == sha) { unzip(job, &zip, &d, NAME, keep) } else { Err("Il lettore scaricato non è quello originale: l'ho cancellato. Riprova più tardi.".into()) };
        let _ = std::fs::remove_file(&zip);
        // A metà non serve a niente: la prossima volta si riparte puliti
        if r.is_err() { let _ = std::fs::remove_dir_all(&d); }
        r?;
    }
    Ok(())
}

static INSTALLING: Mutex<()> = Mutex::new(());

pub fn need_ffmpeg(job: &Job) -> Result<(), String> {
    // Due strumenti insieme non devono scaricare la stessa cosa due volte
    let _one = INSTALLING.lock().unwrap_or_else(|e| e.into_inner());
    if has_ffmpeg() { return Ok(()); }
    install_zip(job, FFMPEG, FFMPEG_SUM, "ffmpeg", |n| {
        let (dir, name) = n.rsplit_once('/')?;
        (dir.ends_with("/bin") && name != "ffplay.exe" && (name.ends_with(".dll") || name.ends_with(".exe"))).then(|| name.to_string())
    })
}

pub fn need_youtube(job: &Job) -> Result<(), String> {
    need_ffmpeg(job)?;
    need_captions(job)
}

pub fn need_captions(job: &Job) -> Result<(), String> {
    let _one = INSTALLING.lock().unwrap_or_else(|e| e.into_inner());
    let d = tools_dir();
    if !d.join("yt-dlp.exe").exists() { get_checked(job, YTDLP, YTDLP_SUM, &d.join("yt-dlp.exe"), "yt-dlp")?; }
    if !d.join("deno.exe").exists() { install_zip(job, DENO, DENO_SUM, "Deno", |n| (n == "deno.exe").then(|| n.to_string()))?; }
    Ok(())
}

fn install_zip(job: &Job, url: &str, sums: &str, name: &str, keep: impl Fn(&str) -> Option<String>) -> Result<(), String> {
    let d = tools_dir();
    let zip = d.join(format!("{name}.zip"));
    get_checked(job, url, sums, &zip, name)?;
    job.set(-1.0, format!("Sistemo {name}..."));
    let r = unzip(job, &zip, &d, name, keep);
    let _ = std::fs::remove_file(&zip);
    r
}

/// Tira fuori dal pacchetto solo i file che `keep` riconosce, col nome che lui dice.
fn unzip(job: &Job, zip: &Path, d: &Path, name: &str, keep: impl Fn(&str) -> Option<String>) -> Result<(), String> {
    let bad = |_| format!("Il pacchetto di {name} non è leggibile. Riprova.");
    let mut a = zip::ZipArchive::new(File::open(zip).map_err(|e| e.to_string())?).map_err(|e| bad(e.to_string()))?;
    let mut ready = vec![];
    for i in 0..a.len() {
        job.check()?;
        let mut f = a.by_index(i).map_err(|e| bad(e.to_string()))?;
        let Some(out) = f.name().ok().and_then(|n| keep(&n)) else { continue };
        // Alcuni pacchetti portano lo stesso file due volte
        if ready.iter().any(|(_, p): &(PathBuf, PathBuf)| p.ends_with(&out)) { continue; }
        let part = d.join(format!("{out}.part"));
        let mut o = File::create(&part).map_err(disk_error)?;
        std::io::copy(&mut f, &mut o).map_err(disk_error)?;
        ready.push((part, d.join(out)));
    }
    if ready.is_empty() { return Err(bad(String::new())); }
    // Gli .exe per ultimi: se ci sono loro, c'è tutto
    ready.sort_by_key(|(_, p)| win::ext(p) == "exe");
    for (a, b) in ready { std::fs::rename(a, b).map_err(disk_error)?; }
    Ok(())
}

fn disk_error(e: std::io::Error) -> String { format!("Non riesco a scrivere sul disco: {e}") }

struct Net(*mut c_void);
impl Drop for Net { fn drop(&mut self) { unsafe { let _ = WinHttpCloseHandle(self.0); } } }

/// `verb`: come comincia la scritta di avanzamento.
pub fn http_get(job: &Job, url: &str, to: &Path, name: &str, verb: &str) -> Result<(), String> {
    let dir = to.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(disk_error)?;
    let part = to.with_extension("part");
    let net = || format!("Non riesco a scaricare {name}. Controlla la connessione e riprova.");
    let (host, path) = url.trim_start_matches("https://").split_once('/').ok_or_else(net)?;
    let (whost, wpath) = (wide(host), wide(format!("/{path}")));
    let r = unsafe {
        (|| -> Result<(), String> {
            let open = |p: *mut c_void| if p.is_null() { Err(net()) } else { Ok(Net(p)) };
            let s = open(WinHttpOpen(w!("Multi-Tool/1.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
            let c = open(WinHttpConnect(s.0, PCWSTR(whost.as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
            let q = open(WinHttpOpenRequest(c.0, w!("GET"), PCWSTR(wpath.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
            WinHttpSendRequest(q.0, None, None, 0, 0, 0).map_err(|_| net())?;
            WinHttpReceiveResponse(q.0, std::ptr::null_mut()).map_err(|_| net())?;
            let number = |what: u32| {
                let (mut b, mut n) = ([0u16; 32], 64u32);
                WinHttpQueryHeaders(q.0, what, PCWSTR::null(), Some(b.as_mut_ptr() as *mut c_void), &mut n, std::ptr::null_mut()).ok()?;
                win::from_wide(&b).trim().parse::<u64>().ok()
            };
            if number(WINHTTP_QUERY_STATUS_CODE) != Some(200) { return Err(net()); }
            let total = number(WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0);
            let mut f = File::create(&part).map_err(disk_error)?;
            let mut buf = vec![0u8; 128 * 1024];
            let mut got = 0u64;
            loop {
                job.check()?;
                let mut n = 0u32;
                WinHttpReadData(q.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut n).map_err(|_| net())?;
                if n == 0 { break; }
                f.write_all(&buf[..n as usize]).map_err(disk_error)?;
                got += n as u64;
                let mb = |v: u64| v / 1_048_576;
                if total > 1_048_576 {
                    job.set(got as f32 / total as f32, format!("{verb} {name} ({} di {} MB)", mb(got), mb(total)));
                }
            }
            if total > 0 && got != total { return Err(net()); }
            Ok(())
        })()
    };
    match r {
        Ok(()) => { let _ = std::fs::remove_file(to); std::fs::rename(&part, to).map_err(disk_error) }
        Err(e) => { let _ = std::fs::remove_file(&part); Err(e) }
    }
}

pub fn tool(name: &str) -> Command {
    let d = tools_dir();
    let mut c = Command::new(d.join(name));
    let mut path = d.as_os_str().to_owned();
    path.push(";");
    path.push(std::env::var_os("PATH").unwrap_or_default());
    c.env("PATH", path).env("XDG_CACHE_HOME", cache_dir()).env("DENO_DIR", cache_dir().join("deno"));
    c
}

/// Lancia il programma, passa ogni riga di stdout a `line` e ritorna lo stderr. Si ferma se annullato.
pub fn run(job: &Job, cmd: &mut Command, mut line: impl FnMut(&str)) -> Result<(bool, String), String> {
    use std::io::{BufRead, BufReader, Read};
    let mut p = win::spawn(cmd).map_err(|_| "Un componente non parte. In Impostazioni rimuovi i componenti e riprova: li riscarico da capo.".to_string())?;
    let (out, mut err) = (p.child.stdout.take().unwrap(), p.child.stderr.take().unwrap());
    let errs = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = err.read_to_end(&mut b);
        String::from_utf8_lossy(&b).into_owned()
    });
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        let mut rd = BufReader::new(out);
        let mut b = vec![];
        while matches!(rd.read_until(b'\n', &mut b), Ok(n) if n > 0) {
            if tx.send(String::from_utf8_lossy(&b).trim_end().to_string()).is_err() { break; }
            b.clear();
        }
    });
    loop {
        if job.cancelled() {
            p.kill();
            let _ = p.child.wait();
            return Err(CANCELLED.into());
        }
        match rx.recv_timeout(std::time::Duration::from_millis(150)) {
            Ok(l) => line(&l),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    let ok = p.child.wait().map(|s| s.success()).unwrap_or(false);
    Ok((ok, errs.join().unwrap_or_default()))
}

// ---------- YouTube ----------

#[derive(Clone)]
pub struct Video { pub audio: bool, pub height: u32, pub folder: PathBuf, pub from: Option<f64>, pub to: Option<f64> }

/// "1:20", "80", "1:02:03" in secondi.
pub fn parse_time(s: &str) -> Result<Option<f64>, String> {
    let s = s.trim().replace(',', ".");
    if s.is_empty() { return Ok(None); }
    let mut t = 0.0;
    let parts: Vec<&str> = s.split(':').collect();
    for p in &parts {
        let v: f64 = p.trim().parse().ok().filter(|v| (0.0..100_000.0).contains(v)).ok_or(format!("Non capisco il tempo \"{s}\". Scrivilo come 1:20."))?;
        t = t * 60.0 + v;
    }
    if parts.len() > 3 { return Err(format!("Non capisco il tempo \"{s}\". Scrivilo come 1:20.")); }
    Ok(Some(t))
}

pub fn youtube(job: &Job, urls: Vec<String>, v: Video) -> Res {
    need_youtube(job)?;
    let mut last = String::new();
    let mut before = String::new();
    let (files, errors) = each_link(job, &urls, |tag, u| {
        let again = std::mem::replace(&mut before, u.to_string()) == u;
        let mut r = ytdlp(job, u, &v, tag, false);
        // YouTube a volte nega l'audio da solo ma non il video leggero, che dentro ce l'ha
        if again && v.audio && matches!(&r, Err(e) if e == DENIED) { r = ytdlp(job, u, &v, tag, true); }
        r.map(|(t, f)| { last = t; f })
    })?;
    let mut t = match files.len() { 0 => String::new(), 1 => last, k => format!("Fatto: {k} file") };
    if !errors.is_empty() {
        if !t.is_empty() { t += ". "; }
        t += &errors.iter().take(2).cloned().collect::<Vec<_>>().join(" ");
    }
    if files.is_empty() { Err(t) } else { Ok((t, files)) }
}

/// Un link alla volta, senza fermarsi se uno non va. Ritorna quello che ha raccolto e gli errori.
pub fn each_link<T>(job: &Job, urls: &[String], mut one: impl FnMut(&str, &str) -> Result<Vec<T>, String>) -> Result<(Vec<T>, Vec<String>), String> {
    let n = urls.len();
    let (mut out, mut errors) = (vec![], vec![]);
    let mut updated = false;
    for (i, u) in urls.iter().enumerate() {
        let tag = if n > 1 { format!("{} di {n}. ", i + 1) } else { String::new() };
        let mut r = one(&tag, u);
        if matches!(&r, Err(e) if e != CANCELLED && e != crate::script::NONE) && !updated {
            // YouTube cambia spesso: se c'è una versione nuova di yt-dlp, aggiorna e riprova una volta
            updated = true;
            job.set(-1.0, "Non è andata: cerco un aggiornamento...");
            let mut new = false;
            run(job, tool("yt-dlp.exe").arg("-U"), |l| new |= l.contains("Updated yt-dlp"))?;
            if new { r = one(&tag, u); }
        }
        // Un rifiuto spesso è passeggero: ci si riprova una volta
        if matches!(&r, Err(e) if e == DENIED) {
            job.set(-1.0, "YouTube ha detto di no: riprovo...");
            r = one(&tag, u);
        }
        match r {
            Ok(f) => out.extend(f),
            // Annullando, i video già finiti restano
            Err(e) if e == CANCELLED => return Err(e),
            Err(e) => errors.push(if n > 1 { format!("Link {}: {e}", i + 1) } else { e }),
        }
    }
    Ok((out, errors))
}

/// Cartella di lavoro che sparisce sempre, anche se si annulla: niente file a metà in giro.
pub struct Work(pub PathBuf);
impl Work {
    /// `name`: come comincia il nome della cartella. Lo riconosce `places`, se un giorno resta indietro.
    pub fn new(dir: &Path, name: &str) -> Result<Work, String> {
        let w = Work(dir.join(format!("{name}{}", std::process::id())));
        std::fs::create_dir_all(&w.0).map_err(disk_error)?;
        Ok(w)
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        for _ in 0..10 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() { return; }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
}

/// Errore 403
const DENIED: &str = "YouTube ha rifiutato il download (errore 403). Riprova tra qualche minuto.";

/// `light`: l'audio si prende dal video leggero.
fn ytdlp(job: &Job, url: &str, v: &Video, tag: &str, light: bool) -> Res {
    let (audio, height, folder) = (v.audio, v.height, v.folder.as_path());
    let work = Work::new(folder, ".multi-tool-")?;
    job.set(-1.0, format!("{tag}Leggo il video..."));
    let mut c = tool("yt-dlp.exe");
    c.args(["--ignore-config", "--no-playlist", "--windows-filenames", "--trim-filenames", "150", "--encoding", "utf-8", "--newline", "--progress"])
        .args(["--progress-template", "download:@P|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes,progress.total_bytes_estimate)s"])
        .args(["--print", "before_dl:@T|%(playlist_index|0)s|%(n_entries|0)s|%(title)s", "--print", "after_move:@F|%(filepath)s", "--ffmpeg-location"])
        .arg(tools_dir()).args(["-o", "%(title)s.%(ext)s", "-P"]).arg(&work.0);
    if audio {
        c.args(["-f", if light { "18/b" } else { "ba/b" }, "-x", "--audio-format", "mp3", "--audio-quality", "0", "--embed-metadata", "--embed-thumbnail", "--convert-thumbnails", "jpg"]);
    } else {
        // H.264 + AAC si aprono ovunque; oltre i 1080p YouTube offre solo altri formati
        let sort = if height == 0 { "res,vcodec:h264,acodec:m4a".to_string() } else { format!("res:{height},vcodec:h264,acodec:m4a") };
        c.args(["-S", &sort, "--merge-output-format", "mp4", "--remux-video", "mp4"]);
    }
    let cut = v.from.is_some() || v.to.is_some();
    if cut {
        let end = v.to.map_or("inf".to_string(), |t| t.to_string());
        c.args(["--download-sections", &format!("*{}-{end}", v.from.unwrap_or(0.0)), "--force-keyframes-at-cuts"]);
    }
    c.arg("--").arg(url);
    let (mut title, mut list, mut done) = (String::new(), String::new(), Vec::<PathBuf>::new());
    let mut part = 0;
    let mut last = 0.0f32;
    // Di un pezzo yt-dlp non dice niente mentre scarica: si guarda quanto crescono i file
    let _watch = cut.then(|| Grow::new(job.clone(), work.0.clone(), format!("{tag}Scarico il pezzo scelto")));
    let (ok, err) = run(job, &mut c, |l| {
        if let Some(t) = l.strip_prefix("@T|") {
            let p: Vec<&str> = t.splitn(3, '|').collect();
            if p.len() == 3 {
                list = if p[1].parse::<u32>().unwrap_or(0) > 1 { format!("{} di {}. ", p[0], p[1]) } else { String::new() };
                title = p[2].to_string();
            }
            part = 0;
            last = 0.0;
            if cut { job.set(-1.0, format!("{tag}{list}Scarico solo il pezzo scelto...")); }
        }
        else if let Some(f) = l.strip_prefix("@F|") { done.push(PathBuf::from(f)); }
        else if let Some(p) = l.strip_prefix("@P|") {
            let v: Vec<&str> = p.split('|').map(str::trim).collect();
            let pc = v[0].trim_end_matches('%').trim().parse::<f32>().unwrap_or(0.0) / 100.0;
            if pc + 0.5 < last { part += 1; }
            last = pc;
            let what = if audio || part > 0 { "audio" } else { "video" };
            let mut t = format!("{tag}{list}Scarico {what}: {:.0}%", pc * 100.0);
            let byte = |n: usize| v.get(n).and_then(|s| s.parse::<f64>().ok()).filter(|b| *b > 0.0);
            match (byte(3), byte(4)) {
                (Some(d), Some(all)) => t += &format!(", {} di {}", megabytes(d), megabytes(all)),
                (Some(d), None) => t += &format!(", {}", megabytes(d)),
                _ => {}
            }
            if let Some(s) = v.get(1).filter(|s| !s.contains("Unknown") && !s.contains("N/A")) { t += &format!(", {}", s.replace("iB/s", "B/s").replace('.', ",")); }
            if let Some(s) = v.get(2).filter(|s| s.contains(':') && !s.contains("Unknown")) { t += &format!(", mancano {s}"); }
            if cut { } else if pc >= 0.999 { job.set(-1.0, format!("{tag}{list}Quasi pronto: sistemo il file...")); } else { job.set(pc, t); }
        }
    })?;
    let mut out = vec![];
    for f in done.iter().filter(|f| f.exists()) {
        let to = win::unique(folder, &win::stem(f), &win::ext(f));
        std::fs::rename(f, &to).map_err(disk_error)?;
        out.push(to);
    }
    if out.len() > 1 { return Ok((format!("Fatto: {} file", out.len()), out)); }
    if let Some(f) = out.first() {
        if title.is_empty() { title = win::stem(f); }
        return Ok((format!("Fatto: {title}"), out));
    }
    if ok { return Err("yt-dlp non ha prodotto nessun file. Controlla che il link porti a un video.".into()); }
    Err(explain(&err))
}

pub fn megabytes(b: f64) -> String { format!("{:.1} MB", b / 1_000_000.0).replace('.', ",") }

/// Mentre vive, scrive quanti MB ci sono nella cartella.
struct Grow(std::sync::Arc<std::sync::atomic::AtomicBool>);
impl Grow {
    fn new(job: Job, dir: PathBuf, what: String) -> Grow {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::spawn(move || {
            while !flag.load(std::sync::atomic::Ordering::Relaxed) {
                let size: u64 = std::fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| std::fs::metadata(e.path()).ok()).map(|m| m.len()).sum();
                if size > 0 { job.set(-1.0, format!("{what}: {}", megabytes(size as f64))); }
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
        });
        Grow(stop)
    }
}
impl Drop for Grow { fn drop(&mut self) { self.0.store(true, std::sync::atomic::Ordering::Relaxed); } }

pub fn explain(err: &str) -> String {
    let l = err.lines().rev().find(|l| l.starts_with("ERROR"))
        .or_else(|| err.lines().rev().find(|l| !l.trim().is_empty() && !l.starts_with("WARNING"))).unwrap_or("Download non riuscito, senza spiegazioni da yt-dlp.");
    let low = l.to_lowercase();
    let has = |s: &str| low.contains(s);
    if has("private video") { "Il video è privato.".into() }
    else if has("not a bot") || has("429") { "YouTube sta limitando le richieste dalla tua rete. Riprova più tardi.".into() }
    else if has("confirm your age") { "Il video ha un limite d'età e richiede l'accesso.".into() }
    else if has("members-only") || has("join this channel") { "Il video è riservato agli abbonati del canale.".into() }
    else if has("unavailable") || has("not available") { "Il video non è disponibile.".into() }
    else if has("unsupported url") || has("not a valid url") { "Questo link non porta a un video che so scaricare.".into() }
    else if has("getaddrinfo") || has("timed out") || has("unable to connect") || has("failed to resolve") { "Connessione assente o troppo lenta. Riprova.".into() }
    // Col pezzo lo dice ffmpeg, più su dell'ultima riga
    else if err.contains("403") && err.contains("Forbidden") { DENIED.into() }
    else { l.trim_start_matches("ERROR:").trim().chars().take(220).collect() }
}
