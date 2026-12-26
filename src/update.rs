//! Aggiornamento del programma dalle release pubblicate su GitHub.
//!
//! Ogni release porta due file: l'exe e `versione.txt` (numero, impronta SHA-256, peso, novità). Il programma
//! legge il secondo, scarica il primo, controlla l'impronta e si scambia di posto con lui. La versione vecchia
//! resta accanto finché la nuova non dice di essere partita: se non lo fa, torna quella di prima.
use crate::job::{self, Job};
use crate::win;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;

/// Si cambia solo compilando, per le prove.
const BASE: &str = match option_env!("MULTITOOL_RELEASES") { Some(b) => b, None => "https://github.com/aleee263866/multi-tool/releases" };
/// Versione compilata apposta per provare l'aggiornamento con un server finto
pub const TRIAL: bool = option_env!("MULTITOOL_RELEASES").is_some();
pub const MINE: &str = env!("CARGO_PKG_VERSION");
/// Primo argomento della versione nuova appena installata
pub const ARG: &str = "--aggiornato";
/// I resti che un aggiornamento può lasciare accanto al programma
pub const LEFT: [&str; 4] = ["vecchio", "guasto", "nuovo", "part"];
const STARTED: PCWSTR = w!("Local\\Multi-Tool-partito");

#[derive(Clone, Default, PartialEq)]
pub struct Release { pub version: String, sha: String, pub size: u64, pub notes: String }

#[derive(Clone, Default)]
pub struct News {
    pub asking: bool,
    /// Uscita e più nuova di questa
    pub next: Option<Release>,
    /// Com'è andato l'ultimo controllo: None se non ce n'è stato uno in questa sessione
    pub ok: Option<bool>,
}
pub type Shared = Arc<Mutex<News>>;

fn number(v: &str) -> Option<[u32; 3]> {
    let mut p = v.trim().trim_start_matches('v').split('.').map(|x| x.parse::<u32>().ok());
    let n = [p.next()??, p.next()??, p.next().unwrap_or(Some(0))?];
    p.next().is_none().then_some(n)
}

/// `v` è più nuova di questa?
pub fn newer(v: &str) -> bool { matches!((number(v), number(MINE)), (Some(a), Some(b)) if a > b) }

/// È passata almeno un'ora dall'ultimo controllo riuscito? Se l'orologio è tornato indietro, sì.
pub fn due(checked: u64, now: u64) -> bool { checked > now || now - checked >= 3600 }

fn parse(t: &str) -> Option<Release> {
    let mut l = t.trim_start_matches('\u{feff}').lines().map(str::trim);
    let version = l.next()?.trim_start_matches('v').to_string();
    number(&version)?;
    let sha = l.next()?.to_lowercase();
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let size = l.next()?.parse().ok()?;
    let notes = l.filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    Some(Release { version, sha, size, notes })
}

fn latest() -> Option<Release> {
    let b = job::http_small(&format!("{BASE}/latest/download/versione.txt"), 20_000)?;
    parse(&String::from_utf8_lossy(&b))
}

/// Chiede a GitHub se è uscito qualcosa, senza far aspettare nessuno. `done` riceve se la risposta è arrivata.
pub fn ask(news: &Shared, done: fn(bool)) {
    {
        let mut n = news.lock().unwrap();
        if n.asking { return; }
        n.asking = true;
    }
    let news = news.clone();
    std::thread::spawn(move || {
        let r = latest();
        let ok = r.is_some();
        {
            let mut n = news.lock().unwrap();
            n.asking = false;
            n.ok = Some(ok);
            // Senza risposta resta quello che si sapeva già
            if ok { n.next = r.filter(|r| newer(&r.version)); }
        }
        done(ok);
    });
}

/// Quello che si sapeva già dall'ultimo controllo, così il pallino resta anche dopo un riavvio.
pub fn known(version: &str) -> Shared {
    let next = newer(version).then(|| Release { version: version.trim().into(), ..Default::default() });
    Arc::new(Mutex::new(News { next, ..Default::default() }))
}

/// Un file accanto al programma: "Multi-Tool.vecchio", "Multi-Tool.nuovo"...
pub fn beside(exe: &Path, what: &str) -> PathBuf {
    let stem = exe.file_stem().unwrap_or_default().to_string_lossy();
    exe.with_file_name(format!("{stem}.{what}"))
}

/// Scarica la versione nuova accanto a questa e la controlla.
pub fn fetch(job: &Job) -> job::Res {
    job.set(-1.0, "Chiedo a GitHub qual è l'ultima versione...");
    let r = latest().ok_or("Non riesco a contattare GitHub. Controlla la connessione e riprova.")?;
    if !newer(&r.version) { return Err("Hai già l'ultima versione.".into()); }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = beside(&exe, "nuovo");
    // Meglio saperlo prima di scaricare
    std::fs::write(&new, b"").map_err(|_| "Non posso scrivere nella cartella dove sta Multi-Tool. Spostalo per esempio in Documenti e riprova.")?;
    let _ = std::fs::remove_file(&new);
    let what = format!("Multi-Tool {}", r.version);
    job::http_get(job, &format!("{BASE}/download/v{}/Multi-Tool.exe", r.version), &new, &what, "Scarico")?;
    job.set(-1.0, "Controllo che sia arrivato intero...");
    let good = std::fs::metadata(&new).is_ok_and(|m| m.len() == r.size) && win::sha256(&new).is_ok_and(|h| h == r.sha);
    if !good {
        let _ = std::fs::remove_file(&new);
        return Err("Il file scaricato non è quello pubblicato: l'ho cancellato. Riprova tra qualche minuto.".into());
    }
    Ok((r.version, vec![new]))
}

/// Mette la versione nuova al posto di questa e la avvia. Va chiamata quando questa ha già lasciato icona,
/// scorciatoie e il suo posto di istanza unica. Err: è tutto come prima.
pub fn swap(new: &Path, seen: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let old = beside(&exe, "vecchio");
    let _ = std::fs::remove_file(&old);
    let fail = |e: std::io::Error| format!("Non riesco a sostituire il programma: {e}");
    // Un programma aperto non si può cancellare, ma spostare sì
    std::fs::rename(&exe, &old).map_err(fail)?;
    if let Err(e) = std::fs::rename(new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(fail(e));
    }
    let back = |why: &str| {
        let bad = beside(&exe, "guasto");
        let _ = std::fs::remove_file(&bad);
        let _ = std::fs::rename(&exe, &bad);
        let r = std::fs::rename(&old, &exe);
        let _ = std::fs::remove_file(&bad);
        match r { Ok(()) => why.to_string(), Err(_) => format!("{why} La trovi nella stessa cartella con il nome {}.", win::file_name(&old)) }
    };
    unsafe {
        let ev = CreateEventW(None, true, false, STARTED).map_err(|e| back(&e.to_string()))?;
        let _ = ResetEvent(ev);
        let r = match std::process::Command::new(&exe).arg(ARG).arg(if seen { "1" } else { "0" }).spawn() {
            Ok(mut c) => {
                let t = Instant::now();
                loop {
                    if WaitForSingleObject(ev, 100) == WAIT_OBJECT_0 { break Ok(()); }
                    let gone = matches!(c.try_wait(), Ok(Some(_)));
                    if gone || t.elapsed() > Duration::from_secs(30) {
                        let _ = c.kill();
                        let _ = c.wait();
                        break Err(back("La versione nuova non è partita su questo PC: ho rimesso quella di prima."));
                    }
                }
            }
            Err(_) => Err(back("Windows non mi fa avviare la versione nuova: ho rimesso quella di prima.")),
        };
        let _ = CloseHandle(ev);
        r
    }
}

/// La versione nuova avvisa quella vecchia che può andarsene.
pub fn started() {
    unsafe {
        if let Ok(ev) = OpenEventW(EVENT_MODIFY_STATE, false, STARTED) {
            let _ = SetEvent(ev);
            let _ = CloseHandle(ev);
        }
    }
}

/// Toglie i resti di un aggiornamento. La versione vecchia può metterci un attimo a chiudersi.
pub fn tidy(wait: bool) {
    let Ok(exe) = std::env::current_exe() else { return };
    let left: Vec<PathBuf> = LEFT.iter().map(|x| beside(&exe, x)).filter(|p| p.exists()).collect();
    if left.is_empty() { return; }
    std::thread::spawn(move || {
        for _ in 0..if wait { 40 } else { 1 } {
            if left.iter().all(|p| !p.exists() || std::fs::remove_file(p).is_ok()) { return; }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(number("v1.4.0"), Some([1, 4, 0]));
        assert_eq!(number("2.0"), Some([2, 0, 0]));
        for bad in ["", "1", "1.x.0", "1.2.3.4", "<html>"] { assert_eq!(number(bad), None, "{bad}"); }
        assert!(newer("99.0.0"));
        assert!(!newer(MINE) && !newer("0.9.9") && !newer(""));
        // Il dieci viene dopo il nove
        assert!(number("1.10.0") > number("1.9.9"));
    }

    #[test]
    fn once_an_hour() {
        assert!(due(0, 1_000_000) && due(1_000_000, 1_003_600) && due(2_000_000, 1_000_000));
        assert!(!due(1_000_000, 1_000_000) && !due(1_000_000, 1_003_599));
    }

    #[test]
    fn release_file() {
        let sha = "A".repeat(64);
        let r = parse(&format!("\u{feff}v1.5.0\r\n{sha}\r\n2500000\r\nPrima riga\r\n\r\nSeconda\r\n")).unwrap();
        assert_eq!((r.version.as_str(), r.size, r.notes.as_str()), ("1.5.0", 2_500_000, "Prima riga\nSeconda"));
        assert_eq!(r.sha, "a".repeat(64));
        // Una pagina d'errore o un file monco non devono passare per un aggiornamento
        assert!(parse("<!DOCTYPE html>").is_none());
        assert!(parse("1.5.0\nabc\n10").is_none());
        assert!(parse(&format!("1.5.0\n{sha}")).is_none());
    }
}
