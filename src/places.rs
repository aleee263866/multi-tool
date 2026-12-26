//! Tutto quello che Multi-Tool tiene sul PC: dov'è, quanto pesa e cosa si può togliere.
//! I file creati con gli strumenti non sono qui: quelli sono dell'utente, e restano dove li salva.
use crate::job;
use crate::setup;
use crate::update;
use crate::win;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Hash)]
pub enum Group { Program, Parts, Leftovers }

#[derive(Clone)]
pub struct Place {
    pub group: Group,
    pub name: String,
    /// Quello che si mostra e si apre
    pub path: PathBuf,
    pub size: u64,
    /// Quello che si cancella per toglierlo: vuoto se da qui non si toglie
    pub files: Vec<PathBuf>,
}

impl Place { pub fn there(&self) -> bool { self.path.exists() } }

/// Il peso di un file, o di una cartella con tutto quello che contiene. I collegamenti ad altre cartelle non contano.
pub fn weight(p: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(p) else { return 0 };
    if m.is_dir() { std::fs::read_dir(p).map_or(0, |d| d.flatten().map(|e| weight(&e.path())).sum()) } else if m.is_file() { m.len() } else { 0 }
}

fn total(v: &[PathBuf]) -> u64 { v.iter().map(|p| weight(p)).sum() }

/// Quello che c'è in una cartella col nome che dà ai suoi file a metà lavoro: "multi-tool-1234...".
fn halfway(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).filter(|p| temporary(&win::file_name(p))).collect()).unwrap_or_default()
}

/// Solo col numero del programma dopo il nome: "multi-tool-appunti.txt" potrebbe essere dell'utente.
fn temporary(name: &str) -> bool { name.trim_start_matches('.').strip_prefix("multi-tool-").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())) }

/// `downloads`: le cartelle dove arrivano i file scaricati.
pub fn all(downloads: &[PathBuf]) -> Vec<Place> {
    let mut v = vec![];
    let mut add = |group, name: String, path: PathBuf, files: Vec<PathBuf>, keep: bool| {
        let size = total(&files);
        v.push(Place { group, name, path, size, files: if keep { vec![] } else { files } });
    };
    use Group::*;
    if let Ok(exe) = std::env::current_exe() {
        let mut f = vec![exe.clone()];
        f.extend(update::LEFT.iter().map(|x| update::beside(&exe, x)).filter(|p| p.exists()));
        add(Program, format!("Multi-Tool {}", update::MINE), exe, f, true);
    }
    if !setup::settled() && !setup::loose() { let t = setup::target(); add(Program, "La copia installata".into(), t.clone(), vec![t], true); }
    let set = win::local_data().join("impostazioni.txt");
    add(Program, "Le tue impostazioni".into(), set.clone(), vec![set], true);
    for (name, link) in [("Collegamento nel menu Start", win::start_link()), ("Collegamento in Invia a", win::send_to_link())] {
        if let Some(l) = link.filter(|l| l.exists()) { add(Program, name.into(), l.clone(), vec![l], true); }
    }

    let d = job::tools_dir();
    let (yt, deno, cache) = (d.join("yt-dlp.exe"), d.join("deno.exe"), job::cache_dir());
    add(Parts, "yt-dlp, per YouTube".into(), yt.clone(), vec![yt.clone(), cache], false);
    add(Parts, "Deno, per YouTube".into(), deno.clone(), vec![deno.clone()], false);
    // Tutto il resto della cartella arriva insieme a ffmpeg
    let ff = std::fs::read_dir(&d).map(|x| x.flatten().map(|e| e.path()).filter(|p| p.is_file() && *p != yt && *p != deno).collect()).unwrap_or_default();
    add(Parts, "ffmpeg, per video, audio e foto".into(), d.join("ffmpeg.exe"), ff, false);
    add(Parts, "Lettore, per Testo da schermo".into(), job::reader_dir(), vec![job::reader_dir()], false);

    // Resti di un lavoro interrotto, per esempio perché è andata via la corrente
    let mut dirs = vec![std::env::temp_dir()];
    for x in downloads { if !dirs.contains(x) { dirs.push(x.clone()); } }
    for x in dirs {
        let f = halfway(&x);
        if !f.is_empty() { add(Leftovers, "Lavori interrotti".into(), f[0].clone(), f, false); }
    }
    // Fino alla 1.5 yt-dlp e Deno tenevano qualche appunto fuori dalle nostre cartelle
    if d.exists() {
        for (n, p) in [("yt-dlp", win::home().join(".cache").join("yt-dlp")), ("Deno", win::local_data().with_file_name("deno"))] {
            // Chi usa Deno per conto suo tiene lì le sue librerie: quella cartella non è un nostro resto
            if ["npm", "deps", "remote", "registries", "location_data"].iter().any(|x| p.join(x).exists()) { continue; }
            if p.exists() { add(Leftovers, format!("Vecchi appunti di {n}"), p.clone(), vec![p], false); }
        }
    }
    v
}

/// Cancella e ritorna (spazio liberato, quanti sono rimasti perché in uso).
pub fn drop(files: &[PathBuf]) -> (u64, usize) {
    let before = total(files);
    let left = files.iter().filter(|p| {
        let r = if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) };
        r.is_err() && p.exists()
    }).count();
    (before.saturating_sub(total(files)), left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_i_suoi() {
        for n in ["multi-tool-1234.png", ".multi-tool-88", ".multi-tool-88-0.part", "multi-tool-9-0.log.mbtree"] { assert!(temporary(n), "{n}"); }
        for n in ["Multi-Tool.exe", "multi-tool-appunti.txt", "multi-tool", "mio multi-tool-3.png", "Multi-Tool-Installa.exe"] { assert!(!temporary(n), "{n}"); }
    }

    #[test]
    fn peso_e_pulizia() {
        let d = std::env::temp_dir().join(format!("prova-posti-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join("uno"), [0; 10]).unwrap();
        std::fs::write(d.join("a/b/due"), [0; 32]).unwrap();
        assert_eq!(weight(&d), 42);
        assert_eq!(weight(&d.join("niente")), 0);
        // Quello che non c'è già più non è un errore
        assert_eq!(super::drop(&[d.join("a"), d.join("niente")]), (32, 0));
        assert_eq!(super::drop(&[d.clone()]), (10, 0));
        assert!(!d.exists());
    }
}
