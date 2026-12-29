//! Aggiorna i programmi con winget, lo strumento di Windows. L'elenco si legge dal testo che stampa, che cambia con la
//! lingua: si usano solo le colonne e i codici dei programmi, e una riga che non torna si lascia fuori.
use crate::job::{self, Job};
use crate::win;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq)]
pub struct Found { pub name: String, pub id: String, pub have: String, pub new: String }

#[derive(Clone, PartialEq)]
pub enum Status { Idle, Waiting, Working, Done, Failed(String) }

pub struct Row { pub app: Found, pub on: bool, pub status: Status }

#[derive(Default)]
pub struct State {
    /// None: non si è ancora cercato
    pub list: Option<Vec<Row>>,
    /// Trovati ma con il codice tagliato: non si possono aggiornare da qui
    pub hidden: usize,
    /// Su questo PC winget non c'è
    pub missing: bool,
}
pub type Shared = Arc<Mutex<State>>;

/// "Ferma": quello in corso finisce, gli altri non partono.
pub static STOP: AtomicBool = AtomicBool::new(false);

fn exe() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Microsoft\\WindowsApps\\winget.exe");
    // È un collegamento speciale: `is_file` non lo segue
    p.symlink_metadata().is_ok().then_some(p)
}

/// Dove stanno le colonne: dove comincia ogni parola della riga dei titoli.
fn columns(header: &[char]) -> Vec<usize> {
    (0..header.len()).filter(|&i| header[i] != ' ' && (i == 0 || header[i - 1] == ' ')).collect()
}

/// Quello che si vede di una riga: la rotellina di avanzamento la riscrive da capo con un ritorno.
fn shown(l: &str) -> &str { l.trim_end_matches(['\r', '\n']).rsplit('\r').next().unwrap_or("") }

/// L'elenco, e quanti si sono dovuti lasciare fuori. Si ferma alla fine della prima tabella: quelle dopo sono i
/// programmi che vanno chiesti uno per uno, e restano fuori.
pub fn parse(lines: &[String]) -> (Vec<Found>, usize) {
    let (mut out, mut hidden) = (vec![], 0);
    let Some(rule) = lines.iter().position(|l| { let l = shown(l).trim(); l.len() >= 10 && l.chars().all(|c| c == '-') }) else { return (out, hidden) };
    if rule == 0 { return (out, hidden); }
    let header: Vec<char> = shown(&lines[rule - 1]).chars().collect();
    let at = columns(&header);
    if at.len() < 4 { return (out, hidden); }
    for l in &lines[rule + 1..] {
        let c: Vec<char> = shown(l).chars().collect();
        // Ogni colonna deve cominciare dopo uno spazio, al suo posto
        if c.len() <= at[3] || at[1..4].iter().any(|&i| c[i - 1] != ' ') { break; }
        let field = |n: usize| c[at[n]..at.get(n + 1).map_or(c.len(), |&e| e.min(c.len()))].iter().collect::<String>().trim().to_string();
        let f = Found { name: field(0), id: field(1), have: field(2), new: field(3) };
        if f.id.is_empty() || f.have.is_empty() || f.new.is_empty() { break; }
        if f.id.ends_with('…') { hidden += 1; continue; }
        if f.id.contains(' ') || f.id.starts_with('-') { break; }
        out.push(f);
    }
    (out, hidden)
}

/// Cerca cosa c'è da aggiornare.
pub fn search(job: &Job, out: Shared) -> job::Res {
    let Some(winget) = exe() else {
        *out.lock().unwrap() = State { list: Some(vec![]), missing: true, hidden: 0 };
        return Ok((String::new(), vec![]));
    };
    job.set(-1.0, "Cerco gli aggiornamenti...");
    let mut c = Command::new(winget);
    c.args(["upgrade", "--source", "winget", "--accept-source-agreements", "--disable-interactivity"]);
    let mut lines = vec![];
    let (ok, err) = job::run(job, &mut c, |l| lines.push(l.to_string()))?;
    let (found, hidden) = parse(&lines);
    if !ok && found.is_empty() {
        let why = lines.iter().map(|l| shown(l).trim()).filter(|l| l.len() > 8).last().unwrap_or_else(|| err.trim()).to_string();
        return Err(format!("winget non ha risposto: {why}"));
    }
    let list = found.into_iter().map(|app| Row { app, on: true, status: Status::Idle }).collect();
    *out.lock().unwrap() = State { list: Some(list), hidden, missing: false };
    Ok((String::new(), vec![]))
}

/// Un programma alla volta. L'installatore resta libero di riaprire il programma: non si chiude insieme a noi.
fn upgrade(winget: &PathBuf, id: &str) -> Result<(), String> {
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new(winget)
        .args(["upgrade", "--id", id, "--exact", "--source", "winget", "--silent", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(NO_WINDOW)
        .spawn().map_err(|_| "winget non parte".to_string())?;
    let mut last = String::new();
    if let Some(o) = child.stdout.take() {
        let mut r = BufReader::new(o);
        let mut b = vec![];
        while matches!(r.read_until(b'\n', &mut b), Ok(n) if n > 0) {
            let t = String::from_utf8_lossy(&b);
            let l = shown(&t).trim();
            // Le ultime parole che ha detto, saltando barre e rotelline
            if l.chars().filter(|c| c.is_alphabetic()).count() > 6 { last = l.to_string(); }
            b.clear();
        }
    }
    match child.wait() {
        Ok(s) if s.success() => Ok(()),
        _ => Err(if last.is_empty() { "Non riuscito".into() } else { last }),
    }
}

pub fn update(job: &Job, st: Shared) -> job::Res {
    let winget = exe().ok_or("winget non c'è su questo PC.")?;
    STOP.store(false, Relaxed);
    let ids: Vec<String> = st.lock().unwrap().list.iter_mut().flatten().filter(|r| r.on && r.status != Status::Done)
        .map(|r| { r.status = Status::Waiting; r.app.id.clone() }).collect();
    let set = |id: &str, s: Status| if let Some(r) = st.lock().unwrap().list.iter_mut().flatten().find(|r| r.app.id == id) { r.status = s; };
    let (mut done, mut failed) = (0, 0);
    for (n, id) in ids.iter().enumerate() {
        if STOP.load(Relaxed) { set(id, Status::Idle); continue; }
        set(id, Status::Working);
        job.set(n as f32 / ids.len() as f32, format!("Aggiorno {} di {}...", n + 1, ids.len()));
        match upgrade(&winget, id) {
            Ok(()) => { done += 1; set(id, Status::Done); }
            Err(e) => { failed += 1; set(id, Status::Failed(e)); }
        }
    }
    let mut t = match done { 1 => "1 programma aggiornato".to_string(), n => format!("{n} programmi aggiornati") };
    if failed > 0 { t += &format!(", {failed} non riusciti"); }
    Ok((t, vec![]))
}

/// La pagina di Microsoft per avere winget.
pub fn open_store() { win::open_url("https://apps.microsoft.com/detail/9nblggh4nns1"); }

#[cfg(test)]
mod tests {
    use super::*;
    fn lines(t: &str) -> Vec<String> { t.lines().map(str::to_string).collect() }
    #[test]
    fn tabella_di_winget() {
        let t = "   - \r   \\ \rNome                 Id                  Versione  Disponibile Origine\n\
                 -------------------------------------------------------------------------\n\
                 7-Zip 23.01 (x64)    7zip.7zip           23.01     24.08       winget\n\
                 Programma dal nom…   Editore.NomeLungo…  1.0       2.0         winget\n\
                 Git                  Git.Git             < 2.40    2.47.1      winget\n\
                 2 aggiornamenti disponibili.\n\
                 \n\
                 Nome                 Id                  Versione  Disponibile Origine\n\
                 -------------------------------------------------------------------------\n\
                 Discord              Discord.Discord     1.0       1.1         winget\n";
        let (v, hidden) = parse(&lines(t));
        assert_eq!(hidden, 1);
        assert_eq!(v.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["7zip.7zip", "Git.Git"]);
        assert_eq!(v[0], Found { name: "7-Zip 23.01 (x64)".into(), id: "7zip.7zip".into(), have: "23.01".into(), new: "24.08".into() });
        assert_eq!(v[1].have, "< 2.40");
    }
    #[test]
    fn senza_niente_da_fare() {
        assert_eq!(parse(&lines("Nessun pacchetto installato corrispondente ai criteri di input.\n")), (vec![], 0));
        assert_eq!(parse(&[]), (vec![], 0));
    }
}
