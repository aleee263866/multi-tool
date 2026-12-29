//! Cosa parte insieme a Windows: le stesse voci della pagina "App di avvio". Si spegne con lo stesso segno di Gestione
//! attività, senza cancellare niente. Servizi, driver e operazioni pianificate restano fuori.
use crate::win::{self, from_wide, wide};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use windows::core::{w, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::Security::WinTrust::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, SW_HIDE};

/// Argomento con cui la copia col permesso di Windows fa la sua unica modifica
pub const ARG: &str = "--avvio";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place { RunUser, RunMachine, RunMachine32, FolderUser, FolderCommon, Store }

impl Place {
    const ALL: [Place; 5] = [Place::RunUser, Place::RunMachine, Place::RunMachine32, Place::FolderUser, Place::FolderCommon];
    /// Vale per tutto il PC: per cambiarla serve il permesso
    pub fn machine(self) -> bool { matches!(self, Place::RunMachine | Place::RunMachine32 | Place::FolderCommon) }
    fn root(self) -> HKEY { if self.machine() { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER } }
    fn approved(self) -> &'static str {
        match self { Place::RunMachine32 => "Run32", Place::FolderUser | Place::FolderCommon => "StartupFolder", _ => "Run" }
    }
}

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Impact { Unknown, Low, Medium, High }

pub struct Entry {
    pub place: Place,
    /// Il nome con cui Windows la conosce
    pub name: String,
    pub shown: String,
    pub file: Option<PathBuf>,
    pub by: String,
    pub impact: Impact,
    pub on: bool,
    /// Senza interruttore: la sicurezza di Windows, o quello che decide chi amministra il PC
    pub fixed: bool,
    pub icon: isize,
    /// Com'era aprendo la pagina: cambiandola resta sotto gli occhi, invece di saltare nell'altro elenco
    pub was: bool,
}

impl Drop for Entry {
    fn drop(&mut self) { drop_icon(self.icon); }
}

pub type Shared = Arc<Mutex<Option<Vec<Entry>>>>;

pub(crate) fn drop_icon(icon: isize) { if icon != 0 { unsafe { let _ = DestroyIcon(HICON(icon as *mut _)); } } }

/// Nome e icona dei programmi elencati in una chiave di disinstallazione.
pub(crate) fn uninstall(root: HKEY, path: &str) -> Vec<(String, String)> {
    let Some(k) = open(root, path, KEY_READ) else { return vec![] };
    subkeys(&k).into_iter().filter_map(|s| {
        let k = open(root, &format!("{path}\\{s}"), KEY_READ)?;
        let v = values(&k);
        let get = |n: &str| v.iter().find(|x| x.0 == n).map(|x| expand(&x.1));
        Some((get("DisplayName")?, get("DisplayIcon")?))
    }).collect()
}

// ---------- Registro ----------

struct Key(HKEY);
impl Drop for Key { fn drop(&mut self) { unsafe { let _ = RegCloseKey(self.0); } } }

fn open(root: HKEY, path: &str, access: REG_SAM_FLAGS) -> Option<Key> {
    let p = wide(path);
    let mut k = HKEY::default();
    unsafe { RegOpenKeyExW(root, PCWSTR(p.as_ptr()), None, access | KEY_WOW64_64KEY, &mut k) }.ok().ok()?;
    Some(Key(k))
}

fn run_path(p: Place) -> &'static str {
    if p == Place::RunMachine32 { "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run" } else { "Software\\Microsoft\\Windows\\CurrentVersion\\Run" }
}

fn approved_path(p: Place) -> String { format!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\{}", p.approved()) }

/// Nomi e testi dei valori di una chiave.
fn values(k: &Key) -> Vec<(String, String)> {
    let mut out = vec![];
    for n in 0.. {
        let mut name = [0u16; 512];
        let mut len = name.len() as u32;
        let mut data = vec![0u16; 4096];
        let mut size = (data.len() * 2) as u32;
        let mut kind = 0u32;
        let r = unsafe { RegEnumValueW(k.0, n, Some(PWSTR(name.as_mut_ptr())), &mut len, None, Some(&mut kind), Some(data.as_mut_ptr() as *mut u8), Some(&mut size)) };
        if r == ERROR_NO_MORE_ITEMS { break; }
        if r == ERROR_MORE_DATA { continue; }
        if r != ERROR_SUCCESS { break; }
        if kind == REG_SZ.0 || kind == REG_EXPAND_SZ.0 {
            data.truncate(size as usize / 2);
            out.push((from_wide(&name), from_wide(&data)));
        }
    }
    out
}

fn subkeys(k: &Key) -> Vec<String> {
    let mut out = vec![];
    for n in 0.. {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        if unsafe { RegEnumKeyExW(k.0, n, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None) } != ERROR_SUCCESS { break; }
        out.push(from_wide(&name));
    }
    out
}

/// Il segno di Gestione attività: il primo byte dispari vuol dire spento.
fn is_off(mark: &[u8]) -> bool { mark.first().is_some_and(|b| b & 1 == 1) }

/// 2 acceso, 3 spento con il momento in cui lo si è fatto.
fn mark(on: bool, when: u64) -> [u8; 12] {
    let mut m = [0u8; 12];
    m[0] = if on { 2 } else { 3 };
    if !on { m[4..].copy_from_slice(&when.to_le_bytes()); }
    m
}

pub fn enabled(p: Place, name: &str) -> bool {
    let Some(k) = open(p.root(), &approved_path(p), KEY_READ) else { return true };
    let n = wide(name);
    let mut b = [0u8; 32];
    let mut size = b.len() as u32;
    let r = unsafe { RegGetValueW(k.0, None, PCWSTR(n.as_ptr()), RRF_RT_REG_BINARY, None, Some(b.as_mut_ptr() as *mut _), Some(&mut size)) };
    r != ERROR_SUCCESS || !is_off(&b[..size as usize])
}

/// Scrive il segno. false se Windows non lo permette.
pub fn set(p: Place, name: &str, on: bool) -> bool {
    let path = wide(approved_path(p));
    let mut k = HKEY::default();
    if unsafe { RegCreateKeyExW(p.root(), PCWSTR(path.as_ptr()), None, None, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE | KEY_WOW64_64KEY, None, &mut k, None) } != ERROR_SUCCESS { return false; }
    let k = Key(k);
    // Ora di Windows: centinaia di nanosecondi dal 1601
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| (d.as_secs() + 11_644_473_600) * 10_000_000);
    let n = wide(name);
    unsafe { RegSetValueExW(k.0, PCWSTR(n.as_ptr()), None, REG_BINARY, Some(&mark(on, now))) == ERROR_SUCCESS }
}

// ---------- L'elenco ----------

fn expand(s: &str) -> String {
    let w = wide(s);
    let mut b = vec![0u16; 4096];
    let n = unsafe { ExpandEnvironmentStringsW(PCWSTR(w.as_ptr()), Some(&mut b)) };
    if n == 0 || n as usize > b.len() { s.to_string() } else { from_wide(&b) }
}

/// Il programma dentro una riga di comando.
fn program(line: &str) -> Option<PathBuf> {
    let line = line.trim();
    if let Some(rest) = line.strip_prefix('"') { return rest.split('"').next().filter(|s| !s.is_empty()).map(PathBuf::from); }
    // Senza virgolette il percorso può avere spazi: finisce dove finisce ".exe"
    let low = line.to_ascii_lowercase();
    match low.find(".exe") { Some(i) => Some(PathBuf::from(&line[..i + 4])), None => line.split_whitespace().next().map(PathBuf::from) }
}

/// Un file senza cartella si cerca dove lo cercherebbe Windows.
fn found(p: PathBuf) -> PathBuf {
    if p.is_absolute() { return p; }
    [win::windows_dir().join("System32"), win::windows_dir().to_path_buf()].iter().map(|d| d.join(&p)).find(|f| f.is_file()).unwrap_or(p)
}

fn folder(p: Place) -> Option<PathBuf> {
    let id = if p == Place::FolderUser { &FOLDERID_Startup } else { &FOLDERID_CommonStartup };
    unsafe {
        let t = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = t.to_string().ok();
        CoTaskMemFree(Some(t.0 as *const _));
        s.map(PathBuf::from)
    }
}

/// Dove porta un collegamento.
fn target(link: &Path) -> Option<PathBuf> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let w = wide(link);
        l.cast::<IPersistFile>().ok()?.Load(PCWSTR(w.as_ptr()), STGM_READ).ok()?;
        let mut b = [0u16; 600];
        l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        let s = from_wide(&b);
        (!s.is_empty()).then(|| PathBuf::from(expand(&s)))
    }
}

/// Le voci di un posto: nome, programma. Senza guardare i file: la usa anche la copia col permesso.
fn names(p: Place) -> Vec<(String, Option<PathBuf>)> {
    match p {
        Place::RunUser | Place::RunMachine | Place::RunMachine32 => {
            let Some(k) = open(p.root(), run_path(p), KEY_READ) else { return vec![] };
            values(&k).into_iter().filter(|(n, v)| !n.is_empty() && !v.is_empty()).map(|(n, v)| (n, program(&expand(&v)).map(found))).collect()
        }
        Place::FolderUser | Place::FolderCommon => {
            let Some(d) = folder(p) else { return vec![] };
            std::fs::read_dir(d).into_iter().flatten().flatten().filter(|e| e.path().is_file()).filter_map(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.eq_ignore_ascii_case("desktop.ini") { return None; }
                let f = if win::ext(&e.path()) == "lnk" { target(&e.path()) } else { Some(e.path()) };
                Some((n, f))
            }).collect()
        }
        Place::Store => vec![],
    }
}

const STORE_DATA: &str = "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\SystemAppData";

fn dword(k: &Key, value: PCWSTR) -> Option<u32> {
    let (mut v, mut size) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(k.0, None, value, RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut size)) };
    (r == ERROR_SUCCESS).then_some(v)
}

/// Il nome che l'app dello Store si dà, se Windows lo sa dire.
fn package_title(package: &str) -> Option<String> {
    const REPO: &str = "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\Repository\\Packages";
    // La cartella ha il nome completo: nome_versione_processore__editore
    let (name, publisher) = package.split_once('_')?;
    let repo = open(HKEY_CURRENT_USER, REPO, KEY_READ)?;
    let full = subkeys(&repo).into_iter().find(|f| f.split_once('_').is_some_and(|x| x.0 == name) && f.ends_with(&format!("_{publisher}")))?;
    let k = open(HKEY_CURRENT_USER, &format!("{REPO}\\{full}"), KEY_READ)?;
    let mut b = [0u16; 1024];
    let mut size = (b.len() * 2) as u32;
    unsafe { RegGetValueW(k.0, None, w!("DisplayName"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut _), Some(&mut size)) }.ok().ok()?;
    let mut text = from_wide(&b);
    if text.starts_with('@') {
        let w = wide(&text);
        let mut out = [0u16; 512];
        unsafe { SHLoadIndirectString(PCWSTR(w.as_ptr()), &mut out, None) }.ok()?;
        text = from_wide(&out);
    }
    Some(text).filter(|t| !t.is_empty() && !t.starts_with("ms-resource:"))
}

/// Le app dello Store che chiedono di partire con Windows. Il nome è "pacchetto\compito".
fn store() -> Vec<Entry> {
    let Some(base) = open(HKEY_CURRENT_USER, STORE_DATA, KEY_READ) else { return vec![] };
    let mut out = vec![];
    for package in subkeys(&base) {
        let Some(k) = open(HKEY_CURRENT_USER, &format!("{STORE_DATA}\\{package}"), KEY_READ) else { continue };
        for task in subkeys(&k) {
            let Some(t) = open(HKEY_CURRENT_USER, &format!("{STORE_DATA}\\{package}\\{task}"), KEY_READ) else { continue };
            // 0 e 1 spenta, 2 accesa, 3 e 4 decise da chi amministra il PC
            let Some(state) = dword(&t, w!("State")).filter(|&s| s <= 4) else { continue };
            // "Microsoft.SkypeApp_kzf8qxf38zg5c": di chi è, e come si chiama
            let id = package.split('_').next().unwrap_or(&package);
            let (by, short) = id.split_once('.').unwrap_or(("", id));
            let by = if by.chars().all(|c| c.is_ascii_hexdigit()) { "" } else { by };
            let title = package_title(&package);
            // Un codice al posto del nome non dice niente: se è spenta si lascia fuori
            if title.is_none() && state < 2 && short.chars().all(|c| c.is_ascii_hexdigit()) { continue; }
            let shown = title.unwrap_or_else(|| short.to_string());
            out.push(Entry { place: Place::Store, name: format!("{package}\\{task}"), shown, file: None, by: by.to_string(), impact: Impact::Unknown, on: state == 2 || state == 4, fixed: state >= 3, icon: 0, was: state == 2 || state == 4 });
        }
    }
    out
}

/// Scrive lo stesso stato che scrive Gestione attività. Vale solo per l'utente, senza permessi.
fn set_store(name: &str, on: bool) -> bool {
    let Some(k) = open(HKEY_CURRENT_USER, &format!("{STORE_DATA}\\{name}"), KEY_QUERY_VALUE | KEY_SET_VALUE) else { return false };
    if dword(&k, w!("State")).is_none_or(|s| s >= 3) { return false; }
    let state: u32 = if on { 2 } else { 1 };
    unsafe { RegSetValueExW(k.0, w!("State"), None, REG_DWORD, Some(&state.to_le_bytes())) == ERROR_SUCCESS }
}

/// Il nome dentro la firma del file, se la firma regge.
fn signer(file: &Path) -> Option<String> {
    let w = wide(file);
    let mut info = WINTRUST_FILE_INFO { cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: PCWSTR(w.as_ptr()), ..Default::default() };
    let mut data = WINTRUST_DATA { cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32, dwUIChoice: WTD_UI_NONE, fdwRevocationChecks: WTD_REVOKE_NONE, dwUnionChoice: WTD_CHOICE_FILE, dwStateAction: WTD_STATEACTION_VERIFY, dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL, ..Default::default() };
    data.Anonymous.pFile = &mut info;
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    unsafe {
        let ok = WinVerifyTrust(HWND::default(), &mut action, &mut data as *mut _ as *mut _) == 0;
        let mut name = None;
        if ok {
            let prov = WTHelperProvDataFromStateData(data.hWVTStateData);
            if !prov.is_null() {
                let s = WTHelperGetProvSignerFromChain(prov, 0, false, 0);
                if !s.is_null() && (*s).csCertChain > 0 && !(*s).pasCertChain.is_null() {
                    let mut b = [0u16; 256];
                    CertGetNameStringW((*(*s).pasCertChain).pCert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut b));
                    name = Some(from_wide(&b)).filter(|n| !n.is_empty());
                }
            }
        }
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(HWND::default(), &mut action, &mut data as *mut _ as *mut _);
        name
    }
}

/// Azienda e descrizione scritte dentro il file. Non sono verificate.
fn written(file: &Path) -> (Option<String>, Option<String>) {
    let w = wide(file);
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(w.as_ptr()), None);
        if size == 0 { return (None, None); }
        let mut b = vec![0u8; size as usize];
        if GetFileVersionInfoW(PCWSTR(w.as_ptr()), None, size, b.as_mut_ptr() as *mut _).is_err() { return (None, None); }
        let query = |path: &str| -> Option<(*const u16, u32)> {
            let p = wide(path);
            let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
            (VerQueryValueW(b.as_ptr() as *const _, PCWSTR(p.as_ptr()), &mut at, &mut len).as_bool() && len > 0).then_some((at as *const u16, len))
        };
        let lang = query("\\VarFileInfo\\Translation").map(|(p, _)| (*p, *p.add(1)));
        let text = |what: &str| {
            let (l, c) = lang.unwrap_or((0x409, 1200));
            let (p, n) = query(&format!("\\StringFileInfo\\{l:04x}{c:04x}\\{what}"))?;
            Some(from_wide(std::slice::from_raw_parts(p, n as usize)).trim().to_string()).filter(|s| !s.is_empty())
        };
        (text("CompanyName"), text("FileDescription"))
    }
}

pub(crate) fn icon(file: &Path) -> isize {
    let w = wide(file);
    let mut i = SHFILEINFOW::default();
    let ok = unsafe { SHGetFileInfoW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut i), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON) };
    if ok == 0 { 0 } else { i.hIcon.0 as isize }
}

// ---------- Quanto rallenta ----------

/// Le misure dell'ultima accensione, se Windows le lascia leggere: nome del file, microsecondi di processore, byte letti.
fn measured() -> Vec<(String, u64, u64)> {
    let dir = win::windows_dir().join("System32\\WDI\\LogFiles\\StartupInfo");
    let mut files: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).filter(|(_, p)| win::ext(p) == "xml").collect();
    files.sort();
    let Some((_, f)) = files.pop() else { return vec![] };
    let Ok(b) = std::fs::read(f) else { return vec![] };
    let text = if b.starts_with(&[0xFF, 0xFE]) { String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { String::from_utf8_lossy(&b).into_owned() };
    measures(&text)
}

fn measures(xml: &str) -> Vec<(String, u64, u64)> {
    let number = |part: &str, tag: &str| -> Option<u64> {
        let at = part.find(&format!("<{tag}"))?;
        let rest = &part[at..];
        rest[rest.find('>')? + 1..].split('<').next()?.trim().parse().ok()
    };
    xml.split("<Process ").skip(1).filter_map(|p| {
        let path = p.split("Name=\"").nth(1)?.split('"').next()?;
        let file = path.rsplit('\\').next()?.to_lowercase();
        Some((file, number(p, "CpuUsage")?, number(p, "DiskUsage")?))
    }).collect()
}

/// Le soglie di Gestione attività.
fn weigh(cpu_us: u64, disk: u64) -> Impact {
    if cpu_us > 1_000_000 || disk > 3 * 1024 * 1024 { Impact::High } else if cpu_us < 300_000 && disk < 300 * 1024 { Impact::Low } else { Impact::Medium }
}

/// Tutto l'elenco: prima gli accesi, dal più pesante.
pub fn all() -> Vec<Entry> {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
    let seen = measured();
    let mut out = vec![];
    for place in Place::ALL {
        for (name, file) in names(place) {
            let there = file.as_ref().filter(|f| f.is_file());
            let (company, about) = there.map(|f| written(f)).unwrap_or_default();
            let sign = there.and_then(|f| signer(f));
            let by = sign.or(company).unwrap_or_default();
            let stem = Path::new(&name).file_stem().map_or_else(|| name.clone(), |s| s.to_string_lossy().into_owned());
            let shown = about.unwrap_or_else(|| if matches!(place, Place::FolderUser | Place::FolderCommon) { stem } else { name.clone() });
            let low = there.and_then(|f| f.file_name()).map(|n| n.to_string_lossy().to_lowercase());
            let impact = seen.iter().find(|m| Some(&m.0) == low.as_ref()).map_or(Impact::Unknown, |m| weigh(m.1, m.2));
            let fixed = name == "SecurityHealth";
            let on = enabled(place, &name);
            out.push(Entry { place, on, was: on, icon: there.map_or(0, |f| icon(f)), name, shown, file, by, impact, fixed });
        }
    }
    out.extend(store());
    out.sort_by(|a, b| b.on.cmp(&a.on).then_with(|| b.impact.partial_cmp(&a.impact).unwrap_or(std::cmp::Ordering::Equal)).then_with(|| a.shown.to_lowercase().cmp(&b.shown.to_lowercase())));
    if com { unsafe { CoUninitialize() }; }
    out
}

pub fn scan(out: Shared, done: fn()) {
    std::thread::spawn(move || {
        let v = all();
        *out.lock().unwrap() = Some(v);
        done();
    });
}

// ---------- Con il permesso di Windows ----------

/// Accende o spegne una voce. Quelle di tutto il PC le cambia una copia del programma a cui Windows dà il permesso.
/// Si usa da un thread a parte: può aspettare che l'utente risponda.
pub fn change(p: Place, name: &str, on: bool) -> bool {
    if p == Place::Store { return set_store(name, on); }
    if !p.machine() { return set(p, name, on); }
    let Ok(exe) = std::env::current_exe() else { return false };
    let code = Place::ALL.iter().position(|&x| x == p).unwrap_or(0);
    // Le virgolette e le barre finali non possono stare in un argomento tra virgolette senza cambiarne il senso
    if name.contains('"') || name.ends_with('\\') { return false; }
    let (file, args) = (wide(&exe), wide(format!("{ARG} {code} {} \"{name}\"", on as u8)));
    let mut i = SHELLEXECUTEINFOW { cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS, lpVerb: w!("runas"), lpFile: PCWSTR(file.as_ptr()), lpParameters: PCWSTR(args.as_ptr()), nShow: SW_HIDE.0, ..Default::default() };
    unsafe {
        if ShellExecuteExW(&mut i).is_err() || i.hProcess.is_invalid() { return false; }
        WaitForSingleObject(i.hProcess, INFINITE);
        let mut c = 1u32;
        let _ = GetExitCodeProcess(i.hProcess, &mut c);
        let _ = CloseHandle(i.hProcess);
        c == 0
    }
}

/// La copia col permesso: cambia solo una voce che trova lei nell'elenco, mai un percorso o un comando ricevuto.
pub fn serve() -> i32 {
    let a: Vec<String> = std::env::args_os().skip(2).map(|a| a.to_string_lossy().into_owned()).collect();
    let [code, on, name] = &a[..] else { return 2 };
    let Some(&place) = code.parse::<usize>().ok().and_then(|n| Place::ALL.get(n)) else { return 2 };
    if !place.machine() || name == "SecurityHealth" { return 2; }
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
    let known = names(place).iter().any(|(n, _)| n == name);
    if com { unsafe { CoUninitialize() }; }
    if known && set(place, name, on == "1") { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn programma_dalla_riga() {
        for (l, p) in [("\"C:\\A B\\x.exe\" -z", "C:\\A B\\x.exe"), ("C:\\Program Files\\y\\Y.EXE /avvio", "C:\\Program Files\\y\\Y.EXE"), ("rundll32 cosa.dll,Avvia", "rundll32")] {
            assert_eq!(program(l), Some(PathBuf::from(p)), "{l}");
        }
    }
    #[test]
    fn segno_di_gestione_attivita() {
        assert!(!is_off(&mark(true, 7)) && is_off(&mark(false, 7)));
        assert!(is_off(&[3]) && is_off(&[7]) && !is_off(&[6]) && !is_off(&[]));
    }
    #[test]
    fn misure_di_windows() {
        let x = "<StartupData><Process Name=\"C:\\a\\Uno.exe\" PID=\"4\"><DiskUsage Units=\"bytes\">5000000</DiskUsage><CpuUsage Units=\"us\">10</CpuUsage></Process><Process Name=\"C:\\b\\due.exe\"><CommandLine>x</CommandLine><DiskUsage Units=\"bytes\">10</DiskUsage><CpuUsage Units=\"us\">400000</CpuUsage></Process></StartupData>";
        let m = measures(x);
        assert_eq!(m, [("uno.exe".to_string(), 10, 5_000_000), ("due.exe".to_string(), 400_000, 10)]);
        assert!(weigh(m[0].1, m[0].2) == Impact::High && weigh(m[1].1, m[1].2) == Impact::Medium && weigh(0, 0) == Impact::Low);
    }
}
