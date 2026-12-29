//! Aggiorna i programmi con winget, lo strumento di Windows. L'elenco si legge dal testo che stampa, che cambia con la
//! lingua: si usano solo le colonne e i codici dei programmi, e una riga che non torna si lascia fuori.
use crate::job::{self, Job};
use crate::win;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Found { pub name: String, pub id: String, pub have: String, pub new: String }

#[derive(Clone, PartialEq)]
pub enum Status {
    Idle, Waiting,
    /// Cosa sta facendo, a che punto è lo scaricamento (negativo se non lo si sa), e se sta già installando
    Working(String, f32, bool),
    Done, Failed(String),
}

pub struct Row { pub app: Found, pub on: bool, pub status: Status, pub icon: isize }

impl Drop for Row {
    fn drop(&mut self) { crate::startup::drop_icon(self.icon); }
}

#[derive(Default)]
pub struct State {
    /// None: non si è ancora cercato
    pub list: Option<Vec<Row>>,
    /// I nomi di quelli che da qui non si possono aggiornare
    pub cant: Vec<String>,
    /// Su questo PC winget non c'è
    pub missing: bool,
}
pub type Shared = Arc<Mutex<State>>;

/// "Ferma": si interrompe subito quello che sta scaricando e gli altri non partono.
pub static STOP: AtomicBool = AtomicBool::new(false);
/// "Pausa": come Ferma, ma la coda resta. winget non riprende a metà: quello interrotto si riscarica.
pub static PAUSE: AtomicBool = AtomicBool::new(false);
/// "Annulla" sul programma in corso: si passa al prossimo
pub static SKIP: AtomicBool = AtomicBool::new(false);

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

/// L'elenco, e i nomi di quelli che da qui non si possono aggiornare. Si ferma alla fine della prima tabella: quelle dopo sono i
/// programmi che vanno chiesti uno per uno, e restano fuori.
pub fn parse(lines: &[String]) -> (Vec<Found>, Vec<String>) {
    let (mut out, mut cant) = (vec![], vec![]);
    let Some(rule) = lines.iter().position(|l| { let l = shown(l).trim(); l.len() >= 10 && l.chars().all(|c| c == '-') }) else { return (out, cant) };
    if rule == 0 { return (out, cant); }
    let header: Vec<char> = shown(&lines[rule - 1]).chars().collect();
    let at = columns(&header);
    if at.len() < 4 { return (out, cant); }
    for l in &lines[rule + 1..] {
        let c: Vec<char> = shown(l).chars().collect();
        // Ogni colonna deve cominciare dopo uno spazio, al suo posto
        if c.len() <= at[3] || at[1..4].iter().any(|&i| c[i - 1] != ' ') { break; }
        let field = |n: usize| c[at[n]..at.get(n + 1).map_or(c.len(), |&e| e.min(c.len()))].iter().collect::<String>().trim().to_string();
        let f = Found { name: field(0), id: field(1), have: field(2), new: field(3) };
        if f.id.is_empty() || f.have.is_empty() || f.new.is_empty() { break; }
        // Con il codice tagliato da qui non si possono aggiornare
        if f.id.ends_with('…') { cant.push(f.name); continue; }
        if f.id.contains(' ') || f.id.starts_with('-') { break; }
        out.push(f);
    }
    (out, cant)
}

/// Quelli che winget ha già detto di non poter aggiornare: "codice, tabulazione, versione". Non stanno più nell'elenco,
/// finché non esce una versione diversa.
fn cant_file() -> PathBuf { win::local_data().join("non-aggiornabili.txt") }
fn key(id: &str, new: &str) -> String { format!("{id}\t{new}") }
fn remember(id: &str, new: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(cant_file()) { let _ = writeln!(f, "{}", key(id, new)); }
}
/// Toglie quelli ricordati e ne dà i nomi.
fn without(found: &mut Vec<Found>, cant: &str) -> Vec<String> {
    let known = |f: &Found| cant.lines().any(|l| l == key(&f.id, &f.new));
    let names = found.iter().filter(|f| known(f)).map(|f| f.name.clone()).collect();
    found.retain(|f| !known(f));
    names
}

/// Cerca cosa c'è da aggiornare.
pub fn search(job: &Job, out: Shared) -> job::Res {
    let Some(winget) = exe() else {
        *out.lock().unwrap() = State { list: Some(vec![]), missing: true, cant: vec![] };
        return Ok((String::new(), vec![]));
    };
    PAUSE.store(false, Relaxed);
    job.set(-1.0, "Cerco gli aggiornamenti...");
    let mut c = Command::new(winget);
    c.args(["upgrade", "--source", "winget", "--accept-source-agreements", "--disable-interactivity"]);
    let mut lines = vec![];
    let (ok, err) = job::run(job, &mut c, |l| lines.push(l.to_string()))?;
    let (mut found, mut cant) = parse(&lines);
    if !ok && found.is_empty() {
        let why = lines.iter().map(|l| shown(l).trim()).filter(|l| l.len() > 8).last().unwrap_or_else(|| err.trim()).to_string();
        return Err(format!("winget non ha risposto: {why}"));
    }
    cant.extend(without(&mut found, &std::fs::read_to_string(cant_file()).unwrap_or_default()));
    let installed = installed();
    let list = found.into_iter().map(|app| {
        let icon = picture(&installed, &app.name).map_or(0, |f| crate::startup::icon(&f));
        Row { app, on: false, status: Status::Idle, icon }
    }).collect();
    *out.lock().unwrap() = State { list: Some(list), cant, missing: false };
    Ok((String::new(), vec![]))
}

/// I programmi installati con la loro icona, come li conosce Windows.
fn installed() -> Vec<(String, PathBuf)> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    const AT: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    const AT32: &str = "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    let mut out = vec![];
    for (root, path) in [(HKEY_LOCAL_MACHINE, AT), (HKEY_LOCAL_MACHINE, AT32), (HKEY_CURRENT_USER, AT)] {
        for (name, icon) in crate::startup::uninstall(root, path) {
            // "C:\x\y.exe,0", con o senza virgolette
            let icon = icon.rsplit_once(',').filter(|x| x.1.trim().parse::<i32>().is_ok()).map_or(icon.as_str(), |x| x.0).trim().trim_matches('"').to_string();
            let file = PathBuf::from(icon);
            if file.is_file() { out.push((name.to_lowercase(), file)); }
        }
    }
    out
}

/// winget taglia i nomi lunghi con "…": allora basta che cominci allo stesso modo.
fn picture(installed: &[(String, PathBuf)], name: &str) -> Option<PathBuf> {
    let name = name.to_lowercase();
    let cut = name.strip_suffix('…');
    installed.iter().find(|i| match cut { Some(c) => i.0.starts_with(c), None => i.0 == name }).map(|i| i.1.clone())
}

/// "12.0 MB / 45.0 MB" dentro una riga di winget: il testo e a che punto è.
fn downloaded(line: &str) -> Option<(String, f32)> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let slash = words.iter().position(|w| *w == "/")?;
    if slash < 2 || words.len() < slash + 3 { return None; }
    let amount = |n: &str, unit: &str| -> Option<f64> {
        let k = match unit { "B" => 1.0, "KB" => 1e3, "MB" => 1e6, "GB" => 1e9, _ => return None };
        n.replace(',', ".").parse::<f64>().ok().map(|v| v * k)
    };
    let (got, all) = (amount(words[slash - 2], words[slash - 1])?, amount(words[slash + 1], words[slash + 2])?);
    let text = format!("{} {} di {} {}", words[slash - 2].replace('.', ","), words[slash - 1], words[slash + 1].replace('.', ","), words[slash + 2]);
    Some((text, if all > 0.0 { (got / all).clamp(0.0, 1.0) as f32 } else { -1.0 }))
}

/// winget ha già lanciato l'installatore: da lì in poi interromperlo può lasciare il programma a metà.
fn installing(pid: u32) -> bool {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return true };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = false;
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more && !found {
            // La finestra nascosta di console non è un installatore
            found = e.th32ParentProcessID == pid && !win::from_wide(&e.szExeFile).eq_ignore_ascii_case("conhost.exe");
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

/// Un programma alla volta. L'installatore resta libero di riaprire il programma: non si chiude insieme a noi.
/// `at` riceve cosa sta succedendo e se ormai sta installando.
fn upgrade(winget: &PathBuf, id: &str, mut at: impl FnMut(String, f32, bool)) -> Result<(), String> {
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new(winget)
        .args(["upgrade", "--id", id, "--exact", "--source", "winget", "--silent", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(NO_WINDOW)
        .spawn().map_err(|_| "winget non parte".to_string())?;
    // Si legge da un altro thread: "Ferma" non deve aspettare che winget dica qualcosa
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    if let Some(mut o) = child.stdout.take() {
        std::thread::spawn(move || {
            // La barra si riscrive con un ritorno a capo senza andare a capo: si legge a pezzi
            let (mut b, mut line) = ([0u8; 512], Vec::new());
            while let Ok(n @ 1..) = o.read(&mut b) {
                for &c in &b[..n] {
                    if c != b'\r' && c != b'\n' { line.push(c); continue; }
                    if tx.send(String::from_utf8_lossy(&line).trim().to_string()).is_err() { return; }
                    line.clear();
                }
            }
        });
    }
    let mut last = String::new();
    let (mut fetched, mut locked) = (false, false);
    loop {
        let line = rx.recv_timeout(std::time::Duration::from_millis(120));
        if !locked && installing(child.id()) {
            locked = true;
            at("Installo...".into(), -1.0, true);
        }
        match line {
            Ok(t) => if let Some((text, k)) = downloaded(&t) {
                fetched = true;
                // Arrivato in fondo: parte l'installazione
                locked |= k >= 0.999;
                at(format!("Scarico {text}"), k, locked);
            } else if t.chars().filter(|c| c.is_alphabetic()).count() > 6 {
                if fetched { locked = true; at("Installo...".into(), -1.0, true); }
                last = t;
            },
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
        if !locked && (STOP.load(Relaxed) || PAUSE.load(Relaxed) || SKIP.load(Relaxed)) && !installing(child.id()) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(job::CANCELLED.into());
        }
    }
    match child.wait() {
        Ok(s) if s.success() => Ok(()),
        s => Err(match s.ok().and_then(|s| s.code()).and_then(|c| why(c as u32)) {
            Some(t) => t.into(),
            None if last.is_empty() => "Non riuscito".into(),
            None => last,
        }),
    }
}

const CANT: &str = "winget non può aggiornarlo";

/// I codici di winget (doc/windows/package-manager/winget/returnCodes.md) detti corti: le sue frasi non stanno nella riga.
fn why(code: u32) -> Option<&'static str> {
    Some(match code {
        // Non c'è niente da fare da qui: si toglie dall'elenco
        0x8A15002B | 0x8A15008E => CANT,
        0x8A150101 | 0x8A150103 | 0x8A150111 => "È aperto: chiudilo e riprova",
        0x8A150102 => "C'è un'altra installazione: riprova dopo",
        0x8A150105 => "Disco pieno",
        0x8A150107 => "Manca la connessione",
        0x8A150109 => "Riavvia il PC per finire",
        0x8A15010A => "Riavvia il PC e riprova",
        0x8A15010C => "Installazione annullata",
        _ => return None,
    })
}

/// La coda sono le righe in attesa: se ne possono aggiungere e togliere mentre va.
pub fn update(job: &Job, st: Shared) -> job::Res {
    let winget = exe().ok_or("winget non c'è su questo PC.")?;
    STOP.store(false, Relaxed);
    PAUSE.store(false, Relaxed);
    let set = |id: &str, s: Status| if let Some(r) = st.lock().unwrap().list.iter_mut().flatten().find(|r| r.app.id == id) { r.status = s; };
    let (mut done, mut failed, mut gone, mut n) = (0, 0, 0, 0);
    loop {
        let (next, waiting) = {
            let l = st.lock().unwrap();
            let mut q = l.list.iter().flatten().filter(|r| r.status == Status::Waiting);
            (q.next().map(|r| (r.app.id.clone(), r.app.name.clone())), q.count())
        };
        let Some((id, name)) = next else { break };
        if STOP.load(Relaxed) { set(&id, Status::Idle); continue; }
        if PAUSE.load(Relaxed) { break; }
        SKIP.store(false, Relaxed);
        n += 1;
        set(&id, Status::Working("Preparo...".into(), -1.0, false));
        let all = n + waiting;
        let step = format!("{n} di {all}: {name}");
        job.set((n - 1) as f32 / all as f32, step.clone());
        match upgrade(&winget, &id, |text, k, locked| {
            set(&id, Status::Working(text, k, locked));
            job.set((n as f32 - 1.0 + k.max(0.0)) / all as f32, step.clone());
        }) {
            Ok(()) => { done += 1; set(&id, Status::Done); }
            // In pausa resta in coda; annullato o fermato no
            Err(e) if e == job::CANCELLED => set(&id, if PAUSE.load(Relaxed) && !STOP.load(Relaxed) && !SKIP.load(Relaxed) { Status::Waiting } else { Status::Idle }),
            Err(e) if e == CANT => {
                gone += 1;
                let mut l = st.lock().unwrap();
                let l = &mut *l;
                if let Some(list) = l.list.as_mut() {
                    // Non sparisce e basta: il nome passa nell'avviso sopra l'elenco
                    if let Some(at) = list.iter().position(|r| r.app.id == id) { let r = list.remove(at); remember(&id, &r.app.new); l.cant.push(r.app.name.clone()); }
                }
            }
            Err(e) => { failed += 1; set(&id, Status::Failed(e)); }
        }
    }
    let mut t = match done { 1 => "1 programma aggiornato".to_string(), n => format!("{n} programmi aggiornati") };
    if failed > 0 { t += &if failed == 1 { ", 1 non riuscito".to_string() } else { format!(", {failed} non riusciti") }; }
    if gone > 0 { t += &if gone == 1 { ", 1 non si può aggiornare da qui".to_string() } else { format!(", {gone} non si possono aggiornare da qui") }; }
    Ok((t, vec![]))
}

/// L'avviso per quelli che da qui non si possono aggiornare.
pub fn cant_text(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [a] => format!("{a} non si può aggiornare da qui: aggiornalo dal programma stesso o dal suo sito."),
        [a, b] => format!("{a} e {b} non si possono aggiornare da qui: aggiornali dai programmi stessi o dai loro siti."),
        [a, b, rest @ ..] => format!("{a}, {b} e {} non si possono aggiornare da qui: aggiornali dai programmi stessi o dai loro siti.", if rest.len() == 1 { rest[0].clone() } else { format!("altri {}", rest.len()) }),
    }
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
        let (v, cant) = parse(&lines(t));
        assert_eq!(cant, ["Programma dal nom…"]);
        assert_eq!(v.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["7zip.7zip", "Git.Git"]);
        assert_eq!(v[0], Found { name: "7-Zip 23.01 (x64)".into(), id: "7zip.7zip".into(), have: "23.01".into(), new: "24.08".into() });
        assert_eq!(v[1].have, "< 2.40");
    }
    /// Con winget vero, da lanciare solo su una macchina usa e getta: aggiorna programmi.
    /// STOP: l'identificativo di un programma grande; AGGIORNA: di uno piccolo.
    #[test]
    #[ignore]
    fn winget_vero() {
        let winget = exe().expect("winget non c'è");
        let big = std::env::var("STOP_ID").unwrap();
        let small = std::env::var("AGGIORNA_ID").unwrap();
        let version = |id: &str| {
            let o = Command::new(&winget).args(["list", "--id", id, "--exact", "--source", "winget", "--accept-source-agreements", "--disable-interactivity"]).output().unwrap();
            let line = String::from_utf8_lossy(&o.stdout).lines().last().unwrap_or("").trim().to_string();
            // Se non è la riga del programma, il confronto non vorrebbe dire niente
            assert!(line.contains(id), "winget list: {line}");
            println!("{line}");
            line
        };
        // Fermato mentre scarica: smette subito e il programma resta com'era
        let before = version(&big);
        let mut pressed = None;
        let r = upgrade(&winget, &big, |t, _, locked| {
            println!("{t} {locked}");
            if pressed.is_none() && t.starts_with("Scarico") && !locked { STOP.store(true, Relaxed); pressed = Some(std::time::Instant::now()); }
        });
        let took = pressed.expect("nessuno scaricamento visto").elapsed();
        println!("fermato in {took:?}: {r:?}");
        assert_eq!(r, Err(job::CANCELLED.to_string()));
        assert!(took.as_secs_f32() < 2.0);
        std::thread::sleep(std::time::Duration::from_secs(5));
        assert_eq!(version(&big), before);
        // Lasciato andare: si aggiorna
        STOP.store(false, Relaxed);
        let before = version(&small);
        upgrade(&winget, &small, |t, _, locked| println!("{t} {locked}")).unwrap();
        assert_ne!(version(&small), before);
    }
    #[test]
    fn errori_in_parole_corte() {
        // -1978335189, come lo dà il processo
        assert_eq!(why(-1978335189i32 as u32), Some(CANT));
        assert!(why(1).is_none());
    }
    #[test]
    fn quelli_che_winget_non_puo_stanno_a_parte() {
        let f = |id: &str, new: &str| Found { name: id.into(), id: id.into(), have: "1".into(), new: new.into() };
        let mut l = vec![f("Epic", "2"), f("Git", "3"), f("Epic2", "2")];
        assert_eq!(without(&mut l, "Epic\t2\nGit\t2\n"), ["Epic"]);
        // Di Git è uscita una versione diversa: si riprova
        assert_eq!(l.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["Git", "Epic2"]);
    }
    #[test]
    fn avanzamento_di_winget() {
        let (t, k) = downloaded("  ██████▒▒▒▒  12.0 MB / 48.0 MB").unwrap();
        assert_eq!(t, "12,0 MB di 48,0 MB");
        assert!((k - 0.25).abs() < 0.001);
        assert!(downloaded("Successfully installed").is_none() && downloaded("a / b").is_none());
    }
    #[test]
    fn senza_niente_da_fare() {
        assert_eq!(parse(&lines("Nessun pacchetto installato corrispondente ai criteri di input.\n")), (vec![], vec![]));
        assert_eq!(parse(&[]), (vec![], vec![]));
    }
}
