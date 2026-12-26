//! Pulizia disco: cosa occupa più spazio.
use crate::job::*;
use crate::win;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub struct Dir { pub name: Box<str>, pub parent: u32, pub size: u64 }
#[derive(Default)]
pub struct Scan { pub root: PathBuf, pub dirs: Vec<Dir>, pub files: Vec<(u64, PathBuf)>, pub total: u64 }
pub type Shared = Arc<Mutex<Option<Scan>>>;

const KEEP: usize = 300;
/// File "solo online" di iCloud e OneDrive: sul disco non occupano nulla
const CLOUD: u32 = 0x1000 | 0x40000 | 0x400000;

fn protected(p: &Path) -> bool {
    let l = p.display().to_string().to_lowercase();
    let win = win::windows_dir().display().to_string().to_lowercase();
    l.starts_with(&format!("{win}\\")) || ["\\program files\\", "\\program files (x86)\\", "\\programdata\\", "\\$recycle.bin\\", "\\system volume information\\", "\\recovery\\"].iter().any(|s| l.get(2..).is_some_and(|r| r.starts_with(s)))
        || p.starts_with(win::local_data())
        || ["pagefile.sys", "hiberfil.sys", "swapfile.sys"].iter().any(|s| l.ends_with(s))
}

pub fn scan(job: &Job, root: PathBuf, out: Shared) -> Res {
    let mut s = Scan { root: root.clone(), ..Default::default() };
    s.dirs.push(Dir { name: root.display().to_string().into(), parent: 0, size: 0 });
    let mut stack = vec![(root.clone(), 0u32)];
    let (mut count, mut floor) = (0u64, 0u64);
    if std::fs::read_dir(&root).is_err() { return Err("Non riesco ad aprire questa cartella.".into()); }
    while let Some((dir, me)) = stack.pop() {
        job.check()?;
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            // Collegamenti e giunzioni portano altrove: seguirli conterebbe due volte
            if m.file_type().is_symlink() { continue; }
            let a = m.file_attributes();
            if m.is_dir() {
                s.dirs.push(Dir { name: e.file_name().to_string_lossy().into(), parent: me, size: 0 });
                stack.push((e.path(), s.dirs.len() as u32 - 1));
            } else if a & CLOUD == 0 {
                let z = m.len();
                s.dirs[me as usize].size += z;
                s.total += z;
                count += 1;
                if z > floor {
                    let p = e.path();
                    if !protected(&p) { s.files.push((z, p)); }
                    if s.files.len() >= KEEP * 4 { trim(&mut s.files); floor = s.files.last().map_or(0, |f| f.0); }
                }
            }
        }
        if count % 64 < 8 { job.set(-1.0, format!("Guardo {} file, {}", count, win::size(s.total))); }
    }
    trim(&mut s.files);
    // Ogni cartella viene dopo la sua madre: risalendo si sommano i totali
    for i in (1..s.dirs.len()).rev() {
        let (z, p) = (s.dirs[i].size, s.dirs[i].parent as usize);
        s.dirs[p].size += z;
    }
    let t = format!("{} in {} file", win::size(s.total), thousands(count));
    *out.lock().unwrap() = Some(s);
    Ok((t, vec![]))
}

fn trim(f: &mut Vec<(u64, PathBuf)>) {
    f.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    f.truncate(KEEP);
}

pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 { o.push('.'); }
        o.push(c);
    }
    o
}

impl Scan {
    pub fn children(&self, of: u32) -> Vec<u32> {
        let mut v: Vec<u32> = (1..self.dirs.len() as u32).filter(|&i| self.dirs[i as usize].parent == of && self.dirs[i as usize].size > 0).collect();
        v.sort_unstable_by_key(|&i| std::cmp::Reverse(self.dirs[i as usize].size));
        v
    }
    /// La cartella `i` sta dentro `of`?
    pub fn inside(&self, mut i: u32, of: u32) -> bool {
        while i != of { if i == 0 { return false; } i = self.dirs.get(i as usize).map_or(0, |d| d.parent); }
        true
    }

    pub fn path(&self, mut i: u32) -> PathBuf {
        let mut parts = vec![];
        while i != 0 { parts.push(&*self.dirs[i as usize].name); i = self.dirs[i as usize].parent; }
        let mut p = self.root.clone();
        for x in parts.iter().rev() { p.push(x); }
        p
    }
    /// Toglie i file cancellati dai totali.
    pub fn forget(&mut self, gone: &[PathBuf]) {
        for g in gone {
            if let Some(k) = self.files.iter().position(|f| &f.1 == g) {
                let (z, p) = self.files.remove(k);
                self.total = self.total.saturating_sub(z);
                let rel: Vec<String> = p.parent().and_then(|d| d.strip_prefix(&self.root).ok()).map(|r| r.iter().map(|c| c.to_string_lossy().into_owned()).collect()).unwrap_or_default();
                let mut at = 0u32;
                self.dirs[0].size = self.dirs[0].size.saturating_sub(z);
                for n in rel {
                    let Some(i) = (1..self.dirs.len()).find(|&i| self.dirs[i].parent == at && *self.dirs[i].name == *n) else { break };
                    self.dirs[i].size = self.dirs[i].size.saturating_sub(z);
                    at = i as u32;
                }
            }
        }
    }
}

// ---------- Dischi ----------

#[derive(Clone)]
pub struct Drive { pub root: PathBuf, pub name: String, pub total: u64, pub free: u64 }

pub fn drives() -> Vec<Drive> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::*;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u32).filter(|i| mask >> i & 1 == 1).filter_map(|i| {
        let letter = (b'A' + i as u8) as char;
        let root = format!("{letter}:\\");
        let w = win::wide(&root);
        unsafe {
            // 2 = chiavetta o scheda, 3 = disco. I lettori vuoti e la rete restano fuori
            let t = GetDriveTypeW(PCWSTR(w.as_ptr()));
            if t != 2 && t != 3 { return None; }
            let (mut total, mut free) = (0u64, 0u64);
            GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), None, Some(&mut total), Some(&mut free)).ok()?;
            let mut n = [0u16; 64];
            let _ = GetVolumeInformationW(PCWSTR(w.as_ptr()), Some(&mut n), None, None, None, None);
            let n = win::from_wide(&n);
            let n = if !n.is_empty() { n } else if t == 2 { "Chiavetta".into() } else { "Disco".into() };
            (total > 0).then(|| Drive { root: root.clone().into(), name: format!("{n} ({letter}:)"), total, free })
        }
    }).collect()
}

// ---------- Pulizia rapida ----------

pub struct Trash { pub name: String, pub from: String, pub size: u64, pub days: u64 }
/// Un gruppo di file temporanei con la stessa origine.
pub struct Group { pub who: String, pub what: String, pub files: Vec<(PathBuf, u64, u64)>, pub size: u64, pub days: u64, pub on: bool, /** Non so di chi sia: parte senza spunta */ pub unsure: bool }
#[derive(Default)]
pub struct Quick { pub bin: u64, pub bin_items: u64, pub trash: Vec<Trash>, pub temp: Vec<Group> }
pub type QuickShared = Arc<Mutex<Option<Quick>>>;

const DAY: u64 = 24 * 3600;

/// Di chi è un file temporaneo, a giudicare dal nome. (programma, cos'è)
fn owner(name: &str) -> Option<(&'static str, &'static str)> {
    let l = name.to_lowercase();
    let is = |p: &str| l.starts_with(p);
    let guid = l.len() >= 38 && is("{") && l.as_bytes()[37] == b'}';
    Some(match () {
        _ if is("scoped_dir") || is("chrome_") || is("chrome-") || is(".org.chromium") => ("Google Chrome e simili", "Pezzi di download e aggiornamenti del browser"),
        _ if is("mozilla") || is("moz") || is("firefox") => ("Firefox", "Copie temporanee del browser"),
        _ if is("vscode") || is("code-") => ("Visual Studio Code", "Avanzi dell'editor e delle estensioni"),
        _ if is("pip-") || is("pip_") || is("pyright") || is("matplotlib") || is("_mei") || is("jupyter") || is("ipykernel") => ("Python", "Resti di installazioni e programmi Python"),
        _ if is("conda") || is("mamba") => ("Conda", "Resti di installazioni di pacchetti"),
        _ if is("npm-") || is("node") || is("yarn") || is("electron") => ("Node.js", "Resti di installazioni di pacchetti"),
        _ if is("hsperfdata") || is("jna-") || is("jansi") || is("gradle") || is("kotlin") || is("java") || is("idea") || is("jetbrains") || is("eclipse") => ("Java e i suoi editor", "File di lavoro di Java, IntelliJ, Eclipse e Gradle"),
        _ if is("wct") || is("mso") || is("~df") || is("cvr") || is("excel") || is("word") || is("outlook") || is("officeclick") => ("Microsoft Office", "Copie di lavoro di Word, Excel e simili"),
        _ if is("rar$") || is("wzip") || is("7z") => ("WinRAR, 7-Zip", "File aperti da dentro un archivio"),
        _ if is("is-") || is("nsi") || is("nsu") || is("nst") || is("msi") || is("_is") || is("vs_") || is("dd_") || is("setup") || is("install") || guid => ("Installazioni", "Quello che resta dopo aver installato un programma"),
        _ if is("discord") || is("squirrel") => ("Discord e simili", "Vecchi aggiornamenti già installati"),
        _ if is("steam") || is("epic") || is("unreal") || is("curseforge") || is("minecraft") || is("lunar") => ("Giochi", "File di lavoro di giochi e launcher"),
        _ if is("nv") || is("amd") || is("intel") || is("dxdiag") => ("Scheda video", "Resti di driver e diagnosi"),
        _ if is("teams") || is("onedrive") || is("edge") || is("msedge") || is("wer") || is("windows") || is("diag") => ("Windows e Microsoft", "Diagnosi e aggiornamenti già fatti"),
        _ if is("multi-tool") => ("Multi-Tool", "File di lavoro rimasti da un'interruzione"),
        _ => return None,
    })
}

fn age(m: &std::fs::Metadata) -> u64 { [m.modified(), m.created()].into_iter().flatten().max().and_then(|t| t.elapsed().ok()).map_or(0, |d| d.as_secs() / DAY) }

/// File fermi da almeno una settimana: nessun programma aperto li sta usando.
fn walk(p: &Path, out: &mut Vec<(PathBuf, u64, u64)>, depth: u32) {
    let Ok(m) = std::fs::symlink_metadata(p) else { return };
    if m.file_type().is_symlink() || depth > 14 { return; }
    if m.is_dir() { if let Ok(rd) = std::fs::read_dir(p) { for e in rd.flatten() { walk(&e.path(), out, depth + 1); } } }
    else { let d = age(&m); if d >= 7 { out.push((p.into(), m.len(), d)); } }
}

fn temp() -> Vec<Group> {
    let mut v: Vec<Group> = vec![];
    let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) else { return v };
    for e in rd.flatten() {
        let mut f = vec![];
        walk(&e.path(), &mut f, 0);
        if f.is_empty() { continue; }
        let name = e.file_name().to_string_lossy().into_owned();
        // Quello che non riconosco parte senza spunta: potrebbe essere roba tua aperta da una mail o da uno zip
        let known = owner(&name);
        let on = known.is_some() || (!e.path().is_dir() && ["", "tmp", "log", "etl", "dmp", "ini", "xml", "json", "cache"].contains(&win::ext(&e.path()).as_str()));
        let (who, what) = match known {
            Some((w, t)) => (w.to_string(), t.to_string()),
            None if e.path().is_dir() => (name.clone(), "Non so di chi sia: guarda dentro prima".into()),
            None => match win::ext(&e.path()).as_str() {
                "" => ("File senza tipo".into(), "Sparsi nella cartella dei temporanei".to_string()),
                x => (format!("File .{x}"), if x == "log" { "Diari tecnici dei programmi".into() } else { if on { "Sparsi nella cartella dei temporanei" } else { "Potrebbero essere tuoi: dai un'occhiata" }.to_string() }),
            },
        };
        let g = match v.iter().position(|g| g.who == who) { Some(i) => &mut v[i], None => { v.push(Group { who, what, files: vec![], size: 0, days: u64::MAX, on, unsure: !on }); v.last_mut().unwrap() } };
        for x in f { g.size += x.1; g.days = g.days.min(x.2); g.files.push(x); }
    }
    for g in v.iter_mut() { g.files.sort_unstable_by(|a, b| b.1.cmp(&a.1)); }
    v.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    v
}

/// Legge i cartellini che Windows lascia accanto a ogni file cestinato.
fn trash() -> Vec<Trash> {
    let mut v = vec![];
    for d in drives() {
        let Ok(users) = std::fs::read_dir(d.root.join("$Recycle.Bin")) else { continue };
        for u in users.flatten() {
            let Ok(rd) = std::fs::read_dir(u.path()) else { continue };
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                let Some(rest) = n.strip_prefix("$I") else { continue };
                if !u.path().join(format!("$R{rest}")).exists() { continue; }
                let Ok(b) = std::fs::read(e.path()) else { continue };
                if b.len() < 28 { continue; }
                let num = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
                let text = &b[if num(0) == 1 { 24 } else { 28 }..];
                let path = win::from_wide(&text.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
                let p = PathBuf::from(&path);
                // Ora di Windows: decimi di microsecondo dal 1601
                let when = (num(16) / 10_000_000).saturating_sub(11_644_473_600);
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                v.push(Trash { name: win::file_name(&p), from: p.parent().map(|x| x.display().to_string()).unwrap_or_default(), size: num(8), days: now.saturating_sub(when) / DAY });
            }
        }
    }
    v.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    v
}

pub fn ago(days: u64) -> String { match days { 0 => "oggi".into(), 1 => "ieri".into(), 2..=59 => format!("{days} giorni fa"), 60..=729 => format!("{} mesi fa", days / 30), _ => format!("{} anni fa", days / 365) } }

pub fn quick(out: QuickShared, id: usize) {
    std::thread::spawn(move || {
        let mut q = Quick::default();
        (q.bin, q.bin_items) = win::bin_size();
        q.trash = trash();
        q.temp = temp();
        *out.lock().unwrap() = Some(q);
        wake(false, id);
    });
}

/// Ritorna i byte liberati davvero e quanti file erano in uso e sono rimasti.
pub fn clean_temp(files: &[PathBuf]) -> (u64, usize) {
    let (mut freed, mut left) = (0, 0);
    let top = std::env::temp_dir();
    for f in files {
        let z = crate::media::size(f);
        if std::fs::remove_file(f).is_err() { left += 1; continue; }
        freed += z;
        // Le cartelle rimaste vuote se ne vanno con loro (remove_dir non tocca quelle piene)
        let mut d = f.parent();
        while let Some(p) = d.filter(|p| *p != top.as_path() && p.starts_with(&top)) {
            if std::fs::remove_dir(p).is_err() { break; }
            d = p.parent();
        }
    }
    (freed, left)
}
