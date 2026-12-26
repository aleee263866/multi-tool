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
    /// È appena arrivata una risposta, ancora da segnare
    pub fresh: bool,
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

/// Ogni quanto si chiede a GitHub mentre l'app sta vicino all'orologio, in secondi
const EVERY: u64 = 3 * 3600;
/// La sveglia non dorme mai più di così: una sospensione del PC la ferma, e deve accorgersene poco dopo il risveglio
const LONGEST: u64 = 30 * 60;

/// La sveglia dei controlli da sola. Quando suona costa solo questo conto: la rete si usa solo se è il momento.
#[derive(Clone, Copy, Default)]
pub struct Watch {
    /// Partita col PC, e quel primo controllo non è ancora riuscito
    boot: bool,
    fails: u32,
    /// Dopo un tentativo a vuoto: prima di quest'ora non si riprova
    hold: u64,
}

impl Watch {
    /// L'app è partita insieme al PC
    pub fn boot() -> Watch { Watch { boot: true, ..Default::default() } }

    /// Fra quanti secondi riguardare. None: adesso si chiede. `out`: una versione nuova è già stata trovata.
    /// `away` si guarda solo se serve: PC bloccato, nessuno davanti, o qualcosa a schermo intero.
    pub fn nap(&self, checked: u64, now: u64, out: bool, away: impl FnOnce() -> bool) -> Option<u64> {
        // Il pallino è già acceso: non c'è altro da sapere
        if out && !self.boot { return Some(LONGEST); }
        // Se l'orologio è tornato indietro quello che è segnato non vale più
        let left = |from: u64, long: u64| if from > now { 0 } else { (from + long).saturating_sub(now) };
        let mut wait = if self.boot { 0 } else { left(checked, EVERY) };
        if self.hold > now && self.hold - now <= EVERY { wait = wait.max(self.hold - now); }
        if wait > 0 { return Some(wait.min(LONGEST)); }
        away().then_some(10 * 60)
    }

    /// Com'è andata. Senza rete si aspetta sempre di più: 5 minuti, 15, 45, poi ogni 3 ore.
    pub fn answered(&mut self, ok: bool, now: u64) {
        if ok { *self = Watch::default(); return; }
        self.hold = now + (300 * 3u64.pow(self.fails.min(4))).min(EVERY);
        self.fails += 1;
    }

    /// Il PC si è appena svegliato: la rete può essere tornata.
    pub fn woke(&mut self) { self.hold = 0; self.fails = 0; }
}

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
            n.fresh = true;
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
    fn sveglia() {
        let (t, h, here) = (1_000_000, 3600, || false);
        let mut w = Watch::default();
        // Appena controllato: dorme, ma mai più di mezz'ora. Verso le 3 ore dorme solo quanto manca
        assert_eq!(w.nap(t, t, false, here), Some(LONGEST));
        assert_eq!(w.nap(t, t + 3 * h - 60, false, here), Some(60));
        assert_eq!(w.nap(t, t + 3 * h, false, here), None);
        // Mai controllato, o l'orologio è tornato indietro
        assert_eq!((w.nap(0, t, false, here), w.nap(t + h, t, false, here)), (None, None));
        // Già trovata: non chiede più. Nessuno davanti: rimanda di poco
        assert_eq!(w.nap(0, t, true, here), Some(LONGEST));
        assert_eq!(w.nap(0, t, false, || true), Some(600));
        // All'avvio del PC chiede anche se ha controllato da poco o ne conosce già una
        w.boot = true;
        assert_eq!((w.nap(t, t, false, here), w.nap(t, t, true, here)), (None, None));
        // Senza rete le attese si allungano, fino a 3 ore
        for m in [5, 15, 45, 135, 180, 180] {
            w.answered(false, t);
            assert_eq!(w.nap(0, t, false, here), Some((m * 60).min(LONGEST)));
            assert!(w.nap(0, t + m * 60 - 1, false, here).is_some());
            assert_eq!(w.nap(0, t + m * 60, false, here), None);
        }
        w.woke();
        assert_eq!(w.nap(0, t, false, here), None);
        w.answered(true, t);
        assert!(!w.boot);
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
