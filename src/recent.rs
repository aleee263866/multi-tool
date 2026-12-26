//! Gli ultimi file fatti con l'app, per ritrovarli da qualsiasi pagina. Si tiene solo dove sono, non i file.
use crate::win;
use std::path::PathBuf;

/// Il risultato di un lavoro: con quale strumento, quando (secondi dal 1970) e i file che ha fatto.
#[derive(Clone, Debug, PartialEq)]
pub struct Recent { pub page: usize, pub when: u64, pub files: Vec<PathBuf> }

const MOST: usize = 20;

pub fn path() -> PathBuf { win::local_data().join("ultimi.txt") }

pub fn load() -> Vec<Recent> { read(&std::fs::read_to_string(path()).unwrap_or_default()) }

/// Una riga per lavoro: "ora|strumento|file|file". La barretta nei nomi di Windows non può esserci.
fn read(t: &str) -> Vec<Recent> {
    t.lines().filter_map(|l| {
        let mut p = l.split('|');
        let (when, page) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?);
        let files: Vec<PathBuf> = p.filter(|f| !f.is_empty()).map(PathBuf::from).collect();
        (page < crate::pages::PAGES && !files.is_empty()).then_some(Recent { page, when, files })
    }).take(MOST).collect()
}

fn write(v: &[Recent]) -> String {
    v.iter().map(|r| format!("{}|{}|{}\n", r.when, r.page, r.files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join("|"))).collect()
}

/// Il più nuovo in cima. Un file rifatto uguale non compare due volte.
pub fn add(v: &mut Vec<Recent>, page: usize, when: u64, files: Vec<PathBuf>) {
    if files.is_empty() { return; }
    v.retain(|r| r.files != files);
    v.insert(0, Recent { page, when, files });
    v.truncate(MOST);
}

pub fn save(v: &[Recent]) {
    if v.is_empty() { let _ = std::fs::remove_file(path()); return; }
    let _ = std::fs::create_dir_all(win::local_data());
    let tmp = path().with_extension("nuovo");
    if std::fs::write(&tmp, write(v)).is_ok() { let _ = std::fs::rename(tmp, path()); }
}

/// Quanto tempo è passato, a parole.
pub fn ago(secs: u64) -> String {
    match secs {
        0..=59 => "adesso".into(),
        60..=3599 => format!("{} min fa", secs / 60),
        3600..=7199 => "un'ora fa".into(),
        7200..=86_399 => format!("{} ore fa", secs / 3600),
        86_400..=172_799 => "un giorno fa".into(),
        _ => format!("{} giorni fa", secs / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn andata_e_ritorno() {
        let mut v = vec![];
        add(&mut v, 0, 10, vec![r"C:\Video\Perché no.mp4".into()]);
        add(&mut v, 3, 20, vec![r"C:\a.pdf".into(), r"D:\b.pdf".into()]);
        add(&mut v, 3, 25, vec![]);
        assert_eq!(read(&write(&v)), v);
        assert_eq!(v[0].when, 20);
        // Rifatto: torna in cima, una volta sola
        add(&mut v, 0, 30, vec![r"C:\Video\Perché no.mp4".into()]);
        assert_eq!((v.len(), v[0].when), (2, 30));
        for n in 0..50 { add(&mut v, 1, n, vec![format!("{n}.png").into()]); }
        assert_eq!(v.len(), MOST);
        // Righe rovinate non fanno danni
        assert!(read("x|0|a\n5\n5|99|a\n5|0|\n\n|||").is_empty());
    }

    #[test]
    fn tempo_a_parole() {
        for (s, t) in [(0, "adesso"), (61, "1 min fa"), (3600, "un'ora fa"), (7200, "2 ore fa"), (90_000, "un giorno fa"), (200_000, "2 giorni fa")] { assert_eq!(ago(s), t); }
    }
}
