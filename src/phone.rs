//! PC <-> telefono: un piccolo server web, acceso solo durante la condivisione e raggiungibile
//! solo da chi ha il codice casuale contenuto nel QR.
use crate::job::wake;
use crate::win;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const IDLE: Duration = Duration::from_secs(10 * 60);
const MAX_TEXT: u64 = 4_000_000;
/// Quanto resta aperta una domanda del telefono quando non c'è niente di nuovo. La pagina ne aspetta di più.
const HOLD: Duration = Duration::from_secs(20);
/// Conta le novità senza ripartire mai da capo: un telefono rimasto indietro non scambia uno stato nuovo per quello che ha già
static REV: AtomicU64 = AtomicU64::new(1);
fn next_rev() -> u64 { REV.fetch_add(1, Relaxed) + 1 }

#[derive(Clone)]
pub enum Item {
    File(PathBuf),
    Text(Arc<str>),
    /// Arrivata, ma non ancora salvata: decide l'utente
    Photo(Arc<Photo>),
}

/// Una foto in attesa sta in una cartella temporanea solo sua, che sparisce insieme a lei.
pub struct Photo { pub path: PathBuf, pub pic: Option<crate::cut::Img> }

impl Drop for Photo { fn drop(&mut self) { if let Some(d) = self.path.parent() { let _ = std::fs::remove_dir_all(d); } } }

impl Photo {
    /// La mette tra i file scaricati, e ritorna dove.
    pub fn save(&self) -> std::io::Result<PathBuf> {
        let to = free(&win::downloads(), &win::file_name(&self.path));
        // Download può stare su un altro disco: lì non si sposta, si copia
        if std::fs::rename(&self.path, &to).is_err() {
            if let Err(e) = std::fs::copy(&self.path, &to) { let _ = std::fs::remove_file(&to); return Err(e); }
        }
        Ok(to)
    }
}

/// Dove aspettano le foto di questa esecuzione.
pub fn waiting_room() -> PathBuf { std::env::temp_dir().join(format!("multi-tool-{}{ROOM}", std::process::id())) }
const ROOM: &str = "-foto";

/// Le foto rimaste da una volta in cui il programma non si è chiuso bene. Quelle di adesso non le tocca.
pub fn tidy() {
    for p in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten().map(|e| e.path()) {
        let n = win::file_name(&p);
        let ours = n.strip_prefix("multi-tool-").and_then(|n| n.strip_suffix(ROOM)).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if ours && p != waiting_room() { let _ = std::fs::remove_dir_all(p); }
    }
}

/// Un nome libero in `dir`, anche per i file senza estensione.
fn free(dir: &Path, name: &str) -> PathBuf {
    let p = Path::new(name);
    match p.extension() {
        Some(e) => win::unique(dir, &win::stem(p), &e.to_string_lossy()),
        None => (1..).map(|k| dir.join(if k == 1 { name.to_string() } else { format!("{name} ({k})") })).find(|t| !t.exists()).unwrap_or_default(),
    }
}

pub struct St {
    pub files: Vec<PathBuf>,
    pub text: String,
    rev: u64,
    /// La novità con cui è cambiato il testo, e l'ultima che il telefono ha detto di avere sullo schermo
    text_rev: u64,
    got: u64,
    pub inbox: Vec<Item>,
    /// Ultimo segno di vita del telefono
    seen: Option<Instant>,
    last: Instant,
    /// Trasferimento in corso: nome, fatto, totale
    pub moving: Option<(String, u64, u64)>,
    /// Novità da annunciare
    pub news: Vec<String>,
    /// File appena salvati, per l'elenco degli ultimi
    pub saved: Vec<PathBuf>,
}

pub struct Srv {
    st: Mutex<St>,
    /// Suona a ogni novità: sveglia le domande lasciate aperte dal telefono
    bell: Condvar,
    stop: AtomicBool,
    active: AtomicUsize,
    pub port: u16,
    pub token: String,
    page: String,
    id: usize,
}

pub type Server = Arc<Srv>;

/// Che fine ha fatto il testo scritto sul PC.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sent { Never, Asleep, Going, There }

/// `code`: quello di prima, se la pagina già aperta sul telefono deve ricollegarsi da sola.
pub fn start(files: Vec<PathBuf>, code: Option<String>, id: usize, accent: u32, ink: u32) -> Result<Server, String> {
    // Porta fissa quando si può; il permesso del firewall comunque vale per il programma
    let l = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 48620)).or_else(|_| TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))).map_err(|e| format!("Non riesco ad aprire la condivisione: {e}"))?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    let now = Instant::now();
    let s = Arc::new(Srv {
        st: Mutex::new(St { files, text: String::new(), rev: next_rev(), text_rev: 0, got: 0, inbox: vec![], seen: None, last: now, moving: None, news: vec![], saved: vec![] }),
        bell: Condvar::new(), stop: AtomicBool::new(false), active: AtomicUsize::new(0), port, token: code.unwrap_or_else(|| win::random_code(18)), id,
        page: include_str!("telefono.html").replace("#CF2C31", &format!("#{accent:06X}")).replace("--on:#fff", &format!("--on:#{ink:06X}")),
    });
    let me = s.clone();
    std::thread::spawn(move || {
        for c in l.incoming() {
            if me.stop.load(Relaxed) { break; }
            let Ok(c) = c else { continue };
            if me.active.load(Relaxed) >= 32 { continue; }
            me.active.fetch_add(1, Relaxed);
            let s = me.clone();
            std::thread::spawn(move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let _ = s.serve(c); }));
                s.active.fetch_sub(1, Relaxed);
            });
        }
    });
    // Dopo dieci minuti senza nessuno si spegne da sola
    let me = s.clone();
    std::thread::spawn(move || {
        let mut on = false;
        while !me.stop.load(Relaxed) {
            std::thread::sleep(Duration::from_secs(2));
            if me.active.load(Relaxed) == 0 && me.st().last.elapsed() > IDLE { me.stop(); }
            if me.connected() != on { on = !on; wake(false, me.id); }
        }
        wake(false, me.id);
    });
    Ok(s)
}

impl Srv {
    pub fn st(&self) -> MutexGuard<'_, St> { self.st.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn stopped(&self) -> bool { self.stop.load(Relaxed) }
    pub fn stop(&self) {
        if !self.stop.swap(true, Relaxed) {
            // Chi è in attesa lo viene a sapere subito
            drop(self.st());
            self.bell.notify_all();
            // Una connessione a vuoto sveglia chi aspetta e libera la porta
            let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)), Duration::from_millis(300));
        }
    }
    pub fn url(&self, ip: Ipv4Addr) -> String { format!("http://{ip}:{}/{}/", self.port, self.token) }
    pub fn connected(&self) -> bool { self.st().seen.is_some_and(|t| t.elapsed() < Duration::from_secs(8)) }
    pub fn set_text(&self, t: &str) { let mut s = self.st(); if s.text != t { s.text = t.into(); s.text_rev = self.tell(&mut s); s.last = Instant::now(); } }
    pub fn add(&self, f: Vec<PathBuf>) { let mut s = self.st(); for p in f { if !s.files.contains(&p) { s.files.push(p); } } self.tell(&mut s); s.last = Instant::now(); }
    pub fn remove(&self, i: usize) { let mut s = self.st(); if i < s.files.len() { s.files.remove(i); self.tell(&mut s); } }

    /// C'è una novità: il telefono la riceve adesso, senza doverla venire a cercare.
    fn tell(&self, s: &mut St) -> u64 { s.rev = next_rev(); self.bell.notify_all(); s.rev }

    pub fn sent(&self) -> Sent {
        let on = self.connected();
        let s = self.st();
        if s.got >= s.text_rev && s.got > 0 { Sent::There } else if on { Sent::Going } else if s.got > 0 { Sent::Asleep } else { Sent::Never }
    }

    /// Il telefono ha `have` sullo schermo e vuole sapere il seguito: si risponde appena c'è, o dopo un po' a vuoto.
    /// None se intanto se n'è andato.
    fn news_after(&self, have: Option<u64>, c: &TcpStream) -> Option<String> {
        let from = Instant::now();
        let mut s = self.st();
        if let Some(h) = have.filter(|h| *h > s.got && *h <= s.rev) { s.got = h; wake(false, self.id); }
        while have == Some(s.rev) && from.elapsed() < HOLD && !self.stopped() {
            s = self.bell.wait_timeout(s, Duration::from_secs(1)).unwrap_or_else(|e| e.into_inner()).0;
            if gone(c) { return None; }
            s.last = Instant::now();
            s.seen = Some(s.last);
        }
        drop(s);
        Some(if self.stopped() { "{\"spento\":true}".into() } else { self.json() })
    }

    fn file(&self, path: &str) -> Option<PathBuf> {
        let k = path.split('/').next()?;
        self.st().files.iter().find(|p| key(p) == k).cloned()
    }

    fn serve(&self, c: TcpStream) -> std::io::Result<()> {
        c.set_read_timeout(Some(Duration::from_secs(30)))?;
        c.set_write_timeout(Some(Duration::from_secs(60)))?;
        c.set_nodelay(true)?;
        let mut out = c.try_clone()?;
        let mut r = BufReader::with_capacity(64 * 1024, c);
        let mut line = String::new();
        (&mut r).take(8192).read_line(&mut line)?;
        let mut p = line.split_whitespace();
        let (method, target) = (p.next().unwrap_or("").to_string(), p.next().unwrap_or("").to_string());
        let (mut len, mut range) = (None, None);
        for _ in 0..100 {
            let mut h = String::new();
            if (&mut r).take(8192).read_line(&mut h)? == 0 || h.trim().is_empty() { break; }
            if let Some((k, v)) = h.split_once(':') {
                match k.to_ascii_lowercase().as_str() {
                    "content-length" => len = v.trim().parse::<u64>().ok(),
                    "range" => range = Some(v.trim().to_string()),
                    _ => {}
                }
            }
        }
        // Senza il codice giusto non si vede nemmeno che qui c'è Multi-Tool
        let Some(rest) = target.strip_prefix('/').and_then(|t| t.strip_prefix(self.token.as_str())) else { return reply(&mut out, "404 Not Found", "text/plain", b"") };
        {
            let mut s = self.st();
            s.last = Instant::now();
            s.seen = Some(Instant::now());
        }
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        match (method.as_str(), path) {
            ("GET", "") => { write!(out, "HTTP/1.1 302 Found\r\nLocation: /{}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", self.token)?; Ok(()) }
            ("GET", "/") => { wake(false, self.id); reply(&mut out, "200 OK", "text/html; charset=utf-8", self.page.as_bytes()) }
            ("GET", "/stato") => match self.news_after(query.strip_prefix("r=").and_then(|r| r.parse().ok()), r.get_ref()) {
                Some(j) => reply(&mut out, "200 OK", "application/json; charset=utf-8", j.as_bytes()),
                None => Ok(()),
            },
            ("GET", p) if p.starts_with("/f/") => {
                match self.file(&p[3..]) { Some(f) => self.send(&mut out, &f, range.as_deref(), query == "apri"), None => reply(&mut out, "404 Not Found", "text/plain", b"") }
            }
            ("GET", p) if p.starts_with("/m/") => match self.file(&p[3..]).and_then(|f| crate::photo::small(&f)).and_then(|m| jpeg(&m)) {
                Some(j) => reply(&mut out, "200 OK", "image/jpeg", &j),
                None => reply(&mut out, "404 Not Found", "text/plain", b""),
            },
            ("POST", "/testo") => {
                let n = len.unwrap_or(0);
                if n == 0 || n > MAX_TEXT { return reply(&mut out, "413 Content Too Large", "text/plain", b""); }
                let mut b = vec![0u8; n as usize];
                r.read_exact(&mut b)?;
                let t = String::from_utf8_lossy(&b).trim().to_string();
                if !t.is_empty() {
                    let mut s = self.st();
                    s.inbox.insert(0, Item::Text(t.into()));
                    s.news.push("Testo arrivato dal telefono".into());
                }
                wake(false, self.id);
                reply(&mut out, "200 OK", "text/plain", b"ok")
            }
            ("POST", "/file") => {
                let Some(n) = len else { return reply(&mut out, "411 Length Required", "text/plain", b"") };
                let name = clean_name(&unescape(query.strip_prefix("n=").unwrap_or("")));
                let res = self.receive(&mut r, &name, n);
                wake(false, self.id);
                match res {
                    Ok(()) => reply(&mut out, "200 OK", "text/plain", b"ok"),
                    Err(e) => { let _ = reply(&mut out, "507 Insufficient Storage", "text/plain", b""); Err(e) }
                }
            }
            _ => reply(&mut out, "404 Not Found", "text/plain", b""),
        }
    }

    fn progress(&self, name: &str, done: u64, total: u64, last: &mut Instant) {
        if last.elapsed() < Duration::from_millis(150) { return; }
        *last = Instant::now();
        let mut s = self.st();
        s.moving = Some((name.into(), done, total));
        s.last = *last;
        s.seen = Some(*last);
        drop(s);
        wake(false, self.id);
    }

    fn receive(&self, r: &mut impl Read, name: &str, total: u64) -> std::io::Result<()> {
        static N: AtomicUsize = AtomicUsize::new(0);
        let k = N.fetch_add(1, Relaxed);
        // Le foto aspettano da parte che l'utente dica se copiarle o salvarle
        let photo = crate::media::kind(Path::new(name)) == Some(crate::media::Kind::Image);
        let dir = if photo { waiting_room().join(k.to_string()) } else { win::downloads() };
        if photo { std::fs::create_dir_all(&dir)?; }
        let part = dir.join(format!(".multi-tool-{}-{k}.part", std::process::id()));
        let give_up = |e| { let _ = if photo { std::fs::remove_dir_all(&dir) } else { std::fs::remove_file(&part) }; Err(e) };
        let mut run = || -> std::io::Result<()> {
            let mut f = File::create(&part)?;
            let mut b = vec![0u8; 256 * 1024];
            let (mut got, mut tick) = (0u64, Instant::now());
            while got < total {
                if self.stopped() { return Err(std::io::ErrorKind::Interrupted.into()); }
                let want = b.len().min((total - got) as usize);
                let n = r.read(&mut b[..want])?;
                if n == 0 { return Err(std::io::ErrorKind::UnexpectedEof.into()); }
                f.write_all(&b[..n])?;
                got += n as u64;
                self.progress(name, got, total, &mut tick);
            }
            Ok(())
        };
        let res = run();
        self.st().moving = None;
        if let Err(e) = res { return give_up(e); }
        let to = free(&dir, name);
        if let Err(e) = std::fs::rename(&part, &to) { return give_up(e); }
        let item = if photo { Item::Photo(Arc::new(Photo { pic: crate::photo::small(&to), path: to.clone() })) } else { Item::File(to.clone()) };
        let mut s = self.st();
        s.inbox.insert(0, item);
        if photo {
            let n = s.inbox.iter().filter(|i| matches!(i, Item::Photo(_))).count();
            s.news.push(if n == 1 { "Foto arrivata: scegli se copiarla o salvarla".into() } else { format!("{n} foto arrivate: scegli se copiarle o salvarle") });
        } else {
            s.news.push(format!("Arrivato: {}", win::file_name(&to)));
            s.saved.push(to);
        }
        Ok(())
    }

    fn send(&self, out: &mut TcpStream, p: &Path, range: Option<&str>, inline: bool) -> std::io::Result<()> {
        let Ok(mut f) = File::open(p) else { return reply(out, "404 Not Found", "text/plain", b"") };
        let total = f.metadata()?.len();
        // I video sul telefono si guardano chiedendo un pezzo alla volta
        let part = range.and_then(|r| r.strip_prefix("bytes=")).and_then(|r| r.split_once('-')).and_then(|(a, b)| {
            let (a, b) = if a.is_empty() { (total.saturating_sub(b.parse().ok()?), total.checked_sub(1)?) } else { (a.parse::<u64>().ok()?, b.parse::<u64>().unwrap_or(u64::MAX).min(total.checked_sub(1)?)) };
            (a <= b).then_some((a, b))
        });
        let name = win::file_name(p);
        // Nel browser si aprono solo formati innocui; tutto il resto si può solo scaricare
        let inline = inline && ["image/", "video/", "audio/", "application/pdf"].iter().any(|t| mime(p).starts_with(t));
        let (from, len) = part.map_or((0, total), |(a, b)| (a, b - a + 1));
        let status = if part.is_some() { "206 Partial Content" } else { "200 OK" };
        write!(out, "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {len}\r\nAccept-Ranges: bytes\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; img-src 'self'; media-src 'self'; style-src 'unsafe-inline'\r\nCache-Control: no-store\r\nContent-Disposition: {}; filename*=UTF-8''{}\r\nConnection: close\r\n", mime(p), if inline { "inline" } else { "attachment" }, escape(&name))?;
        if let Some((a, b)) = part { write!(out, "Content-Range: bytes {a}-{b}/{total}\r\n")?; }
        write!(out, "\r\n")?;
        f.seek(SeekFrom::Start(from))?;
        let mut b = vec![0u8; 256 * 1024];
        let (mut left, mut tick) = (len, Instant::now());
        let res = (|| {
            while left > 0 {
                if self.stopped() { return Err(std::io::ErrorKind::Interrupted.into()); }
                let want = b.len().min(left as usize);
                let n = f.read(&mut b[..want])?;
                if n == 0 { break; }
                out.write_all(&b[..n])?;
                left -= n as u64;
                self.progress(&name, from + len - left, total, &mut tick);
            }
            Ok(())
        })();
        self.st().moving = None;
        wake(false, self.id);
        res
    }

    fn json(&self) -> String {
        // I file si guardano a mani libere: su un disco lento bloccherebbero la finestra
        let (rev, text, files) = { let s = self.st(); (s.rev, s.text.clone(), s.files.clone()) };
        let f: Vec<String> = files.iter().map(|p| {
            use crate::media::Kind::*;
            let kind = crate::media::kind(p);
            let k = match kind { Some(Image) => "img", Some(Video) => "vid", Some(Audio) => "aud", None => "doc" };
            // Quelli che un telefono non sa aprire si possono solo scaricare
            let k = if win::ext(p) == "heic" || mime(p) == "application/octet-stream" { "doc" } else { k };
            format!("{{\"id\":\"{}\",\"n\":{},\"s\":{},\"k\":\"{k}\",\"m\":{}}}", key(p), quote(&win::file_name(p)), quote(&win::size(crate::media::size(p))), kind == Some(Image))
        }).collect();
        format!("{{\"rev\":{rev},\"testo\":{},\"file\":[{}]}}", quote(&text), f.join(","))
    }
}

/// Il nome di un file nell'indirizzo. Non è il suo posto in elenco: togliendone uno, il telefono scaricherebbe quello sbagliato.
fn key(p: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    p.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// L'altro capo ha chiuso?
fn gone(c: &TcpStream) -> bool {
    if c.set_nonblocking(true).is_err() { return true; }
    let r = c.peek(&mut [0]);
    let _ = c.set_nonblocking(false);
    match r { Ok(n) => n == 0, Err(e) => e.kind() != std::io::ErrorKind::WouldBlock }
}

fn jpeg(m: &crate::cut::Img) -> Option<Vec<u8>> {
    let mut v = vec![];
    jpeg_encoder::Encoder::new(&mut v, 80).encode(&m.px, m.w as u16, m.h as u16, jpeg_encoder::ColorType::Bgra).ok()?;
    Some(v)
}

fn reply(out: &mut TcpStream, status: &str, ty: &str, body: &[u8]) -> std::io::Result<()> {
    write!(out, "HTTP/1.1 {status}\r\nContent-Type: {ty}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'\r\nConnection: close\r\n\r\n", body.len())?;
    out.write_all(body)?;
    out.flush()
}

fn mime(p: &Path) -> &'static str {
    match win::ext(p).as_str() {
        "jpg" | "jpeg" | "jfif" => "image/jpeg", "png" => "image/png", "gif" => "image/gif", "webp" => "image/webp", "heic" => "image/heic", "avif" => "image/avif", "bmp" => "image/bmp",
        "mp4" | "m4v" => "video/mp4", "mov" => "video/quicktime", "webm" => "video/webm", "mp3" => "audio/mpeg", "m4a" => "audio/mp4", "aac" => "audio/aac", "wav" => "audio/wav", "flac" => "audio/flac", "ogg" | "opus" => "audio/ogg",
        "pdf" => "application/pdf", "txt" => "text/plain; charset=utf-8", "zip" => "application/zip", _ => "application/octet-stream",
    }
}

fn quote(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), '\n' => o.push_str("\\n"), c if (c as u32) < 32 || c == '\u{2028}' || c == '\u{2029}' => o.push_str(&format!("\\u{:04x}", c as u32)), c => o.push(c) }
    }
    o.push('"');
    o
}

fn escape(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let (mut o, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%' && i + 2 < b.len()).then(|| std::str::from_utf8(&b[i + 1..(i + 3).min(b.len())]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        match hex { Some(v) => { o.push(v); i += 3; } None => { o.push(b[i]); i += 1; } }
    }
    String::from_utf8_lossy(&o).into_owned()
}

/// Il nome arriva da fuori: niente cartelle, simboli vietati o nomi riservati di Windows.
fn clean_name(s: &str) -> String {
    let last = s.rsplit(['/', '\\']).next().unwrap_or("");
    let mut n: String = last.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    n = n.trim_matches([' ', '.']).to_string();
    if n.chars().count() > 120 {
        let ext: String = Path::new(&n).extension().map(|e| format!(".{}", e.to_string_lossy())).filter(|e| e.len() < 12).unwrap_or_default();
        n = n.chars().take(110).collect::<String>().trim().to_string() + &ext;
    }
    let base = n.split('.').next().unwrap_or("").to_ascii_uppercase();
    if ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) || (base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT"))) { n.insert(0, '_'); }
    if n.is_empty() { "file".into() } else { n }
}

/// Gli indirizzi del PC nelle reti a cui è collegato, il più probabile per primo.
pub fn addresses() -> Vec<(String, Ipv4Addr)> {
    use windows::Win32::NetworkManagement::IpHelper::*;
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    let mut v: Vec<(u32, String, Ipv4Addr)> = vec![];
    unsafe {
        let mut n = 32 * 1024u32;
        let mut buf = vec![0u64; n as usize / 8];
        let mut e = GetAdaptersAddresses(AF_INET.0 as u32, GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER, None, Some(buf.as_mut_ptr() as *mut _), &mut n);
        if e == 111 {
            buf = vec![0u64; n as usize / 8 + 1];
            e = GetAdaptersAddresses(AF_INET.0 as u32, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(buf.as_mut_ptr() as *mut _), &mut n);
        }
        let mut a = if e == 0 { buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH } else { std::ptr::null() };
        while let Some(x) = a.as_ref() {
            a = x.Next;
            if x.OperStatus != IfOperStatusUp || x.IfType == 24 { continue; }
            let desc = x.Description.to_string().unwrap_or_default().to_lowercase();
            let virt = ["virtual", "vmware", "hyper-v", "vpn", "tap-", "tunnel", "wireguard", "loopback", "bluetooth"].iter().any(|s| desc.contains(s));
            let mut u = x.FirstUnicastAddress;
            while let Some(y) = u.as_ref() {
                u = y.Next;
                let sa = y.Address.lpSockaddr as *const SOCKADDR_IN;
                if sa.is_null() || (*sa).sin_family != AF_INET { continue; }
                let ip = Ipv4Addr::from(u32::from_be((*sa).sin_addr.S_un.S_addr));
                if ip.is_loopback() || ip.is_link_local() { continue; }
                // Con un router davanti, non virtuale, Wi-Fi prima del cavo
                let score = (x.FirstGatewayAddress.is_null() as u32) * 4 + virt as u32 * 2 + (x.IfType != 71) as u32;
                v.push((score, x.FriendlyName.to_string().unwrap_or_default(), ip));
            }
        }
    }
    v.sort_by_key(|x| x.0);
    // Le reti virtuali senza uscita confondono e basta, se ce n'è una vera
    let best = v.first().map_or(0, |x| x.0);
    v.into_iter().filter(|x| x.0 < 4 || best >= 4).map(|x| (x.1, x.2)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_foto_aspetta_e_poi_sparisce() {
        let d = waiting_room().join("prova");
        std::fs::create_dir_all(&d).unwrap();
        let path = free(&d, "IMG_1.jpg");
        std::fs::write(&path, b"x").unwrap();
        assert_eq!(win::file_name(&free(&d, "IMG_1.jpg")), "IMG_1 (2).jpg");
        let p = Arc::new(Photo { path: path.clone(), pic: None });
        let q = p.clone();
        drop(p);
        assert!(path.exists());
        drop(q);
        assert!(!d.exists());
        // Rimasta da una volta chiusa male
        let old = std::env::temp_dir().join(format!("multi-tool-0{ROOM}"));
        std::fs::create_dir_all(old.join("prova")).unwrap();
        // La pulizia gira mentre l'app è già aperta: le foto di adesso restano
        std::fs::create_dir_all(&d).unwrap();
        tidy();
        assert!(!old.exists() && d.exists());
        std::fs::remove_dir_all(waiting_room()).unwrap();
    }

    fn ask(s: &Server, path: &str) -> String {
        let mut c = TcpStream::connect((Ipv4Addr::LOCALHOST, s.port)).unwrap();
        write!(c, "GET /{}{path} HTTP/1.1\r\nHost: pc\r\n\r\n", s.token).unwrap();
        let mut t = vec![];
        c.read_to_end(&mut t).unwrap();
        String::from_utf8_lossy(&t).into_owned()
    }

    fn rev(s: &Server) -> u64 { s.st().rev }

    /// Il testo arriva mentre lo si scrive, e il PC sa se il telefono l'ha davvero sullo schermo.
    #[test]
    fn il_testo_arriva_subito() {
        let s = start(vec![], None, 0, 0, 0).unwrap();
        assert_eq!(s.sent(), Sent::Never);
        s.set_text("uno");
        assert!(ask(&s, "/stato").contains("\"testo\":\"uno\""));
        assert_eq!(s.sent(), Sent::Going);
        let (me, had) = (s.clone(), rev(&s));
        let phone = std::thread::spawn(move || (ask(&me, &format!("/stato?r={had}")), Instant::now()));
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(s.sent(), Sent::There);
        let typed = Instant::now();
        s.set_text("uno due\n\"tre\"");
        let (got, at) = phone.join().unwrap();
        assert!(got.contains(r#""testo":"uno due\n\"tre\"""#), "{got}");
        assert!(at - typed < Duration::from_millis(500), "{:?}", at - typed);
        // Mandato non vuol dire visto: finché non lo conferma non è arrivato
        assert_eq!(s.sent(), Sent::Going);
        // Chi è in attesa sa subito che la condivisione è finita
        let (me, had) = (s.clone(), rev(&s));
        let phone = std::thread::spawn(move || ask(&me, &format!("/stato?r={had}")));
        std::thread::sleep(Duration::from_millis(300));
        s.stop();
        assert!(phone.join().unwrap().contains("spento"));
    }

    /// Togliendo un file, gli altri tengono il loro indirizzo.
    #[test]
    fn ogni_file_ha_il_suo_indirizzo() {
        let d = std::env::temp_dir().join(format!("prova-indirizzi-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f: Vec<PathBuf> = ["a.txt", "b.txt"].iter().map(|n| { let p = d.join(n); std::fs::write(&p, n).unwrap(); p }).collect();
        let s = start(f.clone(), None, 0, 0, 0).unwrap();
        let url = |p: &Path| format!("/f/{}/x", key(p));
        s.remove(0);
        assert!(ask(&s, &url(&f[1])).ends_with("b.txt"));
        assert!(ask(&s, &url(&f[0])).starts_with("HTTP/1.1 404"));
        s.stop();
        let _ = std::fs::remove_dir_all(d);
    }
}
