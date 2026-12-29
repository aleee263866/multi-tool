//! Piccoli aiuti sopra le API di Windows.
use std::ffi::{c_void, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use windows::core::{w, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, LoadImageW, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, SW_SHOWNORMAL};

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

pub fn from_wide(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
}

pub fn local_data() -> PathBuf {
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    base.join(crate::ident::NAME)
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
}

pub fn downloads() -> PathBuf { known(&FOLDERID_Downloads, "Downloads") }

fn known(id: &windows::core::GUID, name: &str) -> PathBuf { shell_folder(id).unwrap_or_else(|| home().join(name)) }

fn shell_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = PathBuf::from(OsString::from_wide(p.as_wide()));
        CoTaskMemFree(Some(p.0 as *const c_void));
        Some(path)
    }
}

// ---------- Crittografia (quella di Windows) ----------

pub fn random(b: &mut [u8]) {
    use windows::Win32::Security::Cryptography::*;
    let ok = unsafe { BCryptGenRandom(None, b, BCRYPT_USE_SYSTEM_PREFERRED_RNG).is_ok() };
    assert!(ok, "generatore casuale non disponibile");
}

/// Codice casuale di lettere e cifre, buono per un indirizzo web.
pub fn random_code(n: usize) -> String {
    const A: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut b = vec![0u8; n];
    random(&mut b);
    b.iter().map(|x| A[(x & 31) as usize] as char).collect()
}

pub fn sha256(file: &Path) -> std::io::Result<String> {
    use std::io::Read;
    use windows::Win32::Security::Cryptography::*;
    let bad = || std::io::Error::other("sha256");
    unsafe {
        let mut h = BCRYPT_HASH_HANDLE::default();
        BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0).ok().map_err(|_| bad())?;
        let run = || -> std::io::Result<String> {
            let mut f = std::fs::File::open(file)?;
            let mut b = vec![0u8; 1 << 20];
            loop {
                let n = f.read(&mut b)?;
                if n == 0 { break; }
                BCryptHashData(h, &b[..n], 0).ok().map_err(|_| bad())?;
            }
            let mut o = [0u8; 32];
            BCryptFinishHash(h, &mut o, 0).ok().map_err(|_| bad())?;
            Ok(o.iter().map(|x| format!("{x:02x}")).collect())
        };
        let r = run();
        let _ = BCryptDestroyHash(h);
        r
    }
}

/// "3,2 GB"
pub fn size(b: u64) -> String {
    let (v, u) = match b {
        0..=1023 => return format!("{b} B"),
        1024..=1048575 => (b as f64 / 1024.0, "KB"),
        1048576..=1073741823 => (b as f64 / 1048576.0, "MB"),
        _ => (b as f64 / 1073741824.0, "GB"),
    };
    if v < 10.0 { format!("{v:.1} {u}").replace('.', ",") } else { format!("{v:.0} {u}") }
}

/// Un nome libero nella stessa cartella: "foto.jpg", "foto (2).jpg"...
pub fn unique(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    p
}

pub fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

/// Il nome di una lingua come lo scrive Windows: "Inglese (Stati Uniti)". YouTube a volte allunga il codice con una sigla sua.
pub fn language(code: &str) -> String {
    let mut parts = code.split('-');
    let mut tag = match parts.next().unwrap_or("") { "iw" => "he".to_string(), l => l.to_string() };
    if let Some(p) = parts.next().filter(|p| (matches!(p.len(), 2 | 4) && p.chars().all(|c| c.is_ascii_alphabetic())) || (p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))) { tag = format!("{tag}-{p}"); }
    let w = wide(&tag);
    let mut b = [0u16; 128];
    let n = unsafe { windows::Win32::Globalization::GetLocaleInfoEx(PCWSTR(w.as_ptr()), windows::Win32::Globalization::LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut b)) };
    let t = String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]);
    let mut c = t.chars();
    c.next().map_or(code.to_string(), |f| f.to_uppercase().chain(c).collect())
}

/// Un titolo diventato nome di file: via quello che Windows non accetta.
pub fn safe_name(t: &str) -> String {
    let t: String = t.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
    let t = t.trim_end_matches(['.', ' ']);
    if t.is_empty() { "trascrizione".into() } else { t.to_string() }
}

pub fn stem(p: &Path) -> String {
    p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn ext(p: &Path) -> String {
    p.extension().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

// ---------- Appunti ----------

unsafe fn global(bytes: &[u8]) -> Option<HGLOBAL> {
    let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).ok()?;
    let p = GlobalLock(mem) as *mut u8;
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
    let _ = GlobalUnlock(mem);
    Some(mem)
}

/// Con `private` il contenuto si incolla come sempre, ma non resta nella cronologia di Win+V
/// e non viene sincronizzato con altri dispositivi.
fn set_clipboard(owner: HWND, format: u32, bytes: &[u8], private: bool) -> bool {
    unsafe {
        let Some(mem) = global(bytes) else { return false };
        // Gli appunti possono essere occupati un attimo da un altro programma
        for _ in 0..10 {
            if OpenClipboard(Some(owner)).is_ok() {
                let _ = EmptyClipboard();
                if private {
                    for n in [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard")] {
                        if let Some(m) = global(&0u32.to_le_bytes()) { let _ = SetClipboardData(RegisterClipboardFormatW(n), Some(HANDLE(m.0))); }
                    }
                }
                let ok = SetClipboardData(format, Some(HANDLE(mem.0))).is_ok();
                let _ = CloseClipboard();
                // Se non se la sono presa gli appunti, la memoria è ancora nostra
                if !ok { let _ = GlobalFree(Some(mem)); }
                return ok;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = GlobalFree(Some(mem));
        false
    }
}

pub fn copy_text(owner: HWND, s: &str, private: bool) -> bool {
    let w = wide(s);
    let bytes: Vec<u8> = w.iter().flat_map(|c| c.to_le_bytes()).collect();
    set_clipboard(owner, 13, &bytes, private)
}

/// Un'immagine come la vogliono gli appunti: `row` aggiunge i tre byte di ogni punto della riga y, contata dall'alto.
pub fn dib(w: usize, h: usize, row: impl Fn(usize, &mut Vec<u8>)) -> Vec<u8> {
    let stride = (w * 3 + 3) & !3;
    let mut b = Vec::with_capacity(40 + stride * h);
    for v in [40u32, w as u32, h as u32, 1 | 24 << 16, 0, (stride * h) as u32, 0, 0, 0, 0] {
        b.extend(v.to_le_bytes());
    }
    for y in (0..h).rev() {
        let start = b.len();
        row(y, &mut b);
        b.resize(start + stride, 0);
    }
    b
}

/// `gray`: un byte per pixel, righe dall'alto in basso.
pub fn copy_image(owner: HWND, w: usize, h: usize, gray: &[u8], private: bool) -> bool {
    copy_dib(owner, &dib(w, h, |y, b| b.extend(gray[y * w..(y + 1) * w].iter().flat_map(|&g| [g, g, g]))), private)
}

pub fn copy_dib(owner: HWND, dib: &[u8], private: bool) -> bool { set_clipboard(owner, 8, dib, private) }

/// Copia i file veri e propri: si incollano in una chat o in una cartella.
pub fn copy_files(owner: HWND, files: &[PathBuf]) -> bool {
    let mut b: Vec<u8> = vec![];
    for v in [20u32, 0, 0, 0, 1] { b.extend(v.to_le_bytes()); } // DROPFILES, con nomi Unicode
    for f in files { b.extend(wide(f).iter().flat_map(|c| c.to_le_bytes())); }
    b.extend([0, 0]);
    set_clipboard(owner, 15, &b, false)
}

pub fn paste_files(owner: HWND) -> Vec<PathBuf> {
    unsafe {
        if IsClipboardFormatAvailable(15).is_err() || OpenClipboard(Some(owner)).is_err() { return vec![]; }
        let v = GetClipboardData(15).map(|h| dropped(HDROP(h.0))).unwrap_or_default();
        let _ = CloseClipboard();
        v
    }
}

pub fn dropped(d: HDROP) -> Vec<PathBuf> {
    unsafe {
        (0..DragQueryFileW(d, u32::MAX, None)).map(|i| {
            let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
            DragQueryFileW(d, i, Some(&mut b));
            PathBuf::from(OsString::from_wide(&b[..b.len() - 1]))
        }).collect()
    }
}

pub fn global_text(mem: HGLOBAL) -> Option<String> {
    unsafe {
        let p = GlobalLock(mem) as *const u16;
        if p.is_null() { return None; }
        let s = from_wide(std::slice::from_raw_parts(p, GlobalSize(mem) / 2));
        let _ = GlobalUnlock(mem);
        Some(s)
    }
}

pub fn paste_text(owner: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let r = GetClipboardData(13).ok().and_then(|h| {
            let mem = HGLOBAL(h.0);
            let p = GlobalLock(mem) as *const u16;
            if p.is_null() {
                return None;
            }
            let max = GlobalSize(mem) / 2;
            let s = from_wide(std::slice::from_raw_parts(p, max));
            let _ = GlobalUnlock(mem);
            Some(s)
        });
        let _ = CloseClipboard();
        r
    }
}

// ---------- Finestre di scelta ----------

unsafe fn item_path(item: &IShellItem) -> Option<PathBuf> {
    let p: PWSTR = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let path = PathBuf::from(OsString::from_wide(p.as_wide()));
    CoTaskMemFree(Some(p.0 as *const c_void));
    Some(path)
}

pub fn pick_files(owner: HWND, label: &str, pattern: &str, multi: bool) -> Vec<PathBuf> {
    let (l, p) = (wide(label), wide(pattern));
    unsafe {
        let run = || -> windows::core::Result<Vec<PathBuf>> {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let filters = [
                COMDLG_FILTERSPEC { pszName: PCWSTR(l.as_ptr()), pszSpec: PCWSTR(p.as_ptr()) },
                COMDLG_FILTERSPEC { pszName: w!("Tutti i file"), pszSpec: w!("*.*") },
            ];
            d.SetFileTypes(&filters)?;
            let mut o = d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST;
            if multi {
                o |= FOS_ALLOWMULTISELECT;
            }
            d.SetOptions(o)?;
            d.Show(Some(owner))?;
            let list = d.GetResults()?;
            let n = list.GetCount()?;
            Ok((0..n).filter_map(|i| list.GetItemAt(i).ok().and_then(|x| item_path(&x))).collect())
        };
        run().unwrap_or_default()
    }
}

pub fn pick_folder(owner: HWND) -> Option<PathBuf> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        d.Show(Some(owner)).ok()?;
        item_path(&d.GetResult().ok()?)
    }
}

pub fn pick_save(owner: HWND, name: &str, label: &str, ext: &str) -> Option<PathBuf> {
    let (n, l, p, e) = (wide(name), wide(label), wide(format!("*.{ext}")), wide(ext));
    unsafe {
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(l.as_ptr()), pszSpec: PCWSTR(p.as_ptr()) }]).ok()?;
        d.SetDefaultExtension(PCWSTR(e.as_ptr())).ok()?;
        d.SetFileName(PCWSTR(n.as_ptr())).ok()?;
        d.Show(Some(owner)).ok()?;
        let r: IFileDialog = d.cast().ok()?;
        item_path(&r.GetResult().ok()?)
    }
}

/// Apre il file con il suo programma.
pub fn open_file(p: &Path) {
    let w = wide(p);
    unsafe { ShellExecuteW(None, w!("open"), PCWSTR(w.as_ptr()), None, None, SW_SHOWNORMAL) };
}

pub fn open_bin() { unsafe { ShellExecuteW(None, w!("open"), w!("shell:RecycleBinFolder"), None, None, SW_SHOWNORMAL) }; }

/// Apre Esplora file con il file già selezionato.
pub fn reveal(p: &Path) {
    unsafe {
        let w = wide(p);
        let pidl = ILCreateFromPathW(PCWSTR(w.as_ptr()));
        if !pidl.is_null() {
            let _ = SHOpenFolderAndSelectItems(pidl, None, 0);
            ILFree(Some(pidl));
        }
    }
}

pub fn open_folder(p: &Path) {
    let w = wide(p);
    unsafe { ShellExecuteW(None, w!("explore"), PCWSTR(w.as_ptr()), None, None, SW_SHOWNORMAL) };
}

/// Sposta nel Cestino. Se un file è troppo grande per il Cestino, Windows chiede prima.
pub fn recycle(owner: HWND, files: &[PathBuf]) -> bool {
    let mut from: Vec<u16> = Vec::new();
    for f in files {
        from.extend(wide(f));
    }
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        hwnd: owner,
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_WANTNUKEWARNING.0) as u16,
        ..Default::default()
    };
    unsafe { SHFileOperationW(&mut op) == 0 && !op.fAnyOperationsAborted.as_bool() }
}

/// Apre un indirizzo web nel browser. Solo http e https.
pub fn open_url(u: &str) {
    if !is_url(u) { return; }
    let w = wide(u);
    unsafe { ShellExecuteW(None, w!("open"), PCWSTR(w.as_ptr()), None, None, SW_SHOWNORMAL) };
}

/// Una pagina delle Impostazioni di Windows.
pub fn open_settings(page: &str) {
    let w = wide(format!("ms-settings:{page}"));
    unsafe { ShellExecuteW(None, w!("open"), PCWSTR(w.as_ptr()), None, None, SW_SHOWNORMAL) };
}

pub fn is_url(u: &str) -> bool {
    let l = u.to_lowercase();
    (l.starts_with("https://") || l.starts_with("http://")) && u.len() > 10 && !u.contains(char::is_whitespace)
}

// ---------- Cestino ----------

pub fn bin_size() -> (u64, u64) {
    let mut i = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { let _ = SHQueryRecycleBinW(None, &mut i); }
    (i.i64Size.max(0) as u64, i.i64NumItems.max(0) as u64)
}

/// La conferma la chiede Windows.
pub fn empty_bin(owner: HWND) { unsafe { let _ = SHEmptyRecycleBinW(Some(owner), None, SHERB_NOSOUND); } }

// ---------- Collegamenti: menu "Invia a" e menu Start ----------

pub fn send_to_link() -> Option<PathBuf> { Some(shell_folder(&FOLDERID_SendTo)?.join(format!("{}.lnk", crate::ident::NAME))) }
pub fn start_link() -> Option<PathBuf> { Some(shell_folder(&FOLDERID_Programs)?.join(format!("{}.lnk", crate::ident::NAME))) }

pub fn send_to() -> bool { send_to_link().is_some_and(|p| p.exists()) }

/// Il collegamento a `exe` nel menu "Invia a", o niente.
pub fn set_send_to(exe: Option<&Path>) -> bool { set_link(send_to_link(), exe, "Converti, comprimi o unisci con Multi-Tool") }

/// Lo stesso nel menu Start.
pub fn set_start(exe: Option<&Path>) -> bool { set_link(start_link(), exe, "I tuoi strumenti, sempre a portata di mano") }

fn set_link(link: Option<PathBuf>, exe: Option<&Path>, about: &str) -> bool {
    let Some(link) = link else { return false };
    let Some(exe) = exe else { return !link.exists() || std::fs::remove_file(link).is_ok() };
    let (e, l, a) = (wide(exe), wide(&link), wide(about));
    unsafe {
        let run = || -> windows::core::Result<()> {
            let s: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            s.SetPath(PCWSTR(e.as_ptr()))?;
            s.SetDescription(PCWSTR(a.as_ptr()))?;
            let f: IPersistFile = s.cast()?;
            f.Save(PCWSTR(l.as_ptr()), true)
        };
        run().is_ok()
    }
}

// ---------- Registro ----------

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

pub fn autostart() -> bool {
    // Spenta da Gestione attività o da Avvio vuol dire spenta anche qui
    crate::startup::enabled(crate::startup::Place::RunUser, crate::ident::NAME) && unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, PCWSTR(wide(crate::ident::NAME).as_ptr()), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

/// Fa partire `exe` insieme a Windows, o niente.
pub fn set_autostart(exe: Option<&Path>) {
    match exe {
        Some(exe) => {
            set_text(RUN, crate::ident::NAME, &format!("\"{}\" --tray", exe.display()));
            crate::startup::set(crate::startup::Place::RunUser, crate::ident::NAME, true);
        }
        None => unsafe { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, PCWSTR(wide(crate::ident::NAME).as_ptr())); },
    }
}

fn set_text(key: PCWSTR, name: &str, v: &str) -> bool {
    let (n, v) = (wide(name), wide(v));
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, PCWSTR(n.as_ptr()), REG_SZ.0, Some(v.as_ptr() as *const c_void), (v.len() * 2) as u32).is_ok() }
}

fn set_number(key: PCWSTR, name: &str, v: u32) -> bool {
    let n = wide(name);
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, PCWSTR(n.as_ptr()), REG_DWORD.0, Some(&v as *const u32 as *const c_void), 4).is_ok() }
}

/// La voce in Impostazioni di Windows, App installate.
const ENTRY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Multi-Tool");

/// Adesso non è il momento di fare altro: PC bloccato, gioco, video o presentazione a schermo intero, o nessuno davanti da 10 minuti.
pub fn away() -> bool {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    unsafe {
        if matches!(SHQueryUserNotificationState(), Ok(QUNS_NOT_PRESENT | QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)) { return true; }
        let mut l = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        GetLastInputInfo(&mut l).as_bool() && GetTickCount().wrapping_sub(l.dwTime) > 10 * 60_000
    }
}

/// Scrive o aggiorna quella voce. `size` in byte.
pub fn set_entry(exe: &Path, version: &str, size: u64, remove: &str, quiet: &str) -> bool {
    let e = exe.display();
    let dir = exe.parent().unwrap_or(exe).display().to_string();
    let texts = [
        ("DisplayName", "Multi-Tool".to_string()), ("DisplayVersion", version.into()), ("Publisher", "Multi-Tool".into()), ("DisplayIcon", e.to_string()), ("InstallLocation", dir),
        ("UninstallString", format!("\"{e}\" {remove}")), ("QuietUninstallString", format!("\"{e}\" {remove} {quiet}")), ("URLInfoAbout", "https://github.com/aleee263866/multi-tool".into()),
    ];
    texts.iter().all(|(n, v)| set_text(ENTRY, n, v)) && [("EstimatedSize", (size / 1024) as u32), ("NoModify", 1), ("NoRepair", 1)].iter().all(|&(n, v)| set_number(ENTRY, n, v))
}

pub fn drop_entry() { unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, ENTRY); } }

/// La versione scritta in quella voce.
pub fn entry_version() -> Option<String> {
    let mut b = [0u16; 64];
    let mut n = std::mem::size_of_val(&b) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, ENTRY, w!("DisplayVersion"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut c_void), Some(&mut n)).is_ok().then(|| from_wide(&b)) }
}

pub fn system_is_dark() -> bool {
    let mut v = 1u32;
    let mut n = 4u32;
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut c_void),
            Some(&mut n),
        );
    }
    v == 0
}

// ---------- Programmi esterni ----------

/// Un "recinto": tutto quello che lanciamo muore insieme a noi.
struct Fence(HANDLE);
unsafe impl Send for Fence {}
unsafe impl Sync for Fence {}

fn new_fence() -> Option<Fence> {
    unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as *const c_void, std::mem::size_of_val(&info) as u32).ok()?;
        Some(Fence(job))
    }
}

pub struct Proc {
    pub child: Child,
    fence: Option<Fence>,
}

impl Proc {
    pub fn kill(&mut self) {
        if let Some(f) = &self.fence {
            unsafe { let _ = TerminateJobObject(f.0, 1); }
        }
        let _ = self.child.kill();
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        if let Some(f) = self.fence.take() {
            unsafe { let _ = CloseHandle(f.0); }
        }
    }
}

/// Avvia senza finestra nera e a priorità ridotta, così il PC resta usabile.
pub fn spawn(cmd: &mut Command) -> std::io::Result<Proc> { launch(cmd.stdin(Stdio::null()).stdout(Stdio::piped()), 0x0000_4000) }

/// Come `spawn`, ma con cui si può parlare: priorità normale, perché qualcuno sta aspettando la risposta.
pub fn spawn_talking(cmd: &mut Command) -> std::io::Result<Proc> { launch(cmd.stdin(Stdio::piped()).stdout(Stdio::piped()), 0) }

fn launch(cmd: &mut Command, priority: u32) -> std::io::Result<Proc> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let child = cmd.creation_flags(CREATE_NO_WINDOW | priority).stderr(Stdio::piped()).spawn()?;
    let fence = new_fence();
    if let Some(f) = &fence {
        unsafe { let _ = AssignProcessToJobObject(f.0, HANDLE(child.as_raw_handle())); }
    }
    Ok(Proc { child, fence })
}

pub fn windows_dir() -> &'static Path {
    static W: OnceLock<PathBuf> = OnceLock::new();
    W.get_or_init(|| PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())))
}

/// Il logo, nitido alla misura chiesta e col manico del colore scelto.
pub fn logo(z: i32, accent: u32) -> HICON {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        // Rimpicciolisce la misura più grande con cura; l'altra strada a volte seghetta i bordi
        let i = windows::Win32::UI::Controls::LoadIconWithScaleDown(Some(inst), PCWSTR(1 as _), z, z)
            .or_else(|_| LoadImageW(Some(inst), PCWSTR(1 as _), IMAGE_ICON, z, z, LR_DEFAULTCOLOR).map(|h| HICON(h.0))).unwrap_or_default();
        if accent == HANDLE_RED || i.is_invalid() { return i; }
        match redrawn(i, |px, w| tint(px, w, accent)) { Some(n) => { free_icon(i); n } None => i }
    }
}

/// Il logo col pallino nell'angolo: è uscita una versione nuova.
pub fn logo_dot(z: i32, accent: u32) -> HICON {
    let i = logo(z, accent);
    match unsafe { redrawn(i, |px, w| dot(px, w, dot_color(accent))) } { Some(n) => { free_icon(i); n } None => i }
}

/// Azzurro o arancio, quello che si confonde meno col manico. Si vedono tutti e due sulla barra chiara e su quella scura.
fn dot_color(accent: u32) -> u32 {
    let [r, g, b] = [accent >> 16 & 255, accent >> 8 & 255, accent & 255];
    if b > r || g > r { 0xF2600C } else { 0x1E88E5 }
}

/// Un pallino in alto a destra, dove il disegno è quasi vuoto, staccato dal disegno da un filo trasparente.
fn dot(px: &mut [u32], w: usize, color: u32) {
    let z = w as f32;
    let (r, gap) = (z * 0.2, (z * 0.06).max(1.0));
    let (cx, cy) = (z - r, r);
    for (n, p) in px.iter_mut().enumerate() {
        let d = ((n % w) as f32 + 0.5 - cx).hypot((n / w) as f32 + 0.5 - cy);
        // Quanto del pixel sta dentro un cerchio, col bordo morbido
        let inside = |r: f32| (r - d + 0.5).clamp(0.0, 1.0);
        let on = inside(r);
        if on > 0.0 { *p = ((on * 255.0).round() as u32) << 24 | color; }
        else { *p = (((*p >> 24) as f32 * (1.0 - inside(r + gap))).round() as u32) << 24 | *p & 0xFFFFFF; }
    }
}

/// Il rosso del manico nel disegno (tools/genera_logo.py)
const HANDLE_RED: u32 = 0xCF2C31;
const DRAWN_RED: [f32; 3] = [212.0, 43.0, 48.0];

/// La stessa icona, coi pixel passati a `edit` insieme alla larghezza.
unsafe fn redrawn(i: HICON, edit: impl Fn(&mut [u32], usize)) -> Option<HICON> {
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, GetIconInfo, ICONINFO};
    let mut info = ICONINFO::default();
    GetIconInfo(i, &mut info).ok()?;
    let mut bm = BITMAP::default();
    GetObjectW(info.hbmColor.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void));
    let (w, h) = (bm.bmWidth, bm.bmHeight);
    let mut out = None;
    if w > 0 && h > 0 && w <= 512 && h <= 512 {
        let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = vec![0u32; (w * h) as usize];
        let dc = GetDC(None);
        let got = GetDIBits(dc, info.hbmColor, 0, h as u32, Some(px.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        // Senza trasparenza non è il nostro disegno: meglio lasciarlo com'è
        if got == h && px.iter().any(|p| p >> 24 != 0) {
            edit(&mut px, w as usize);
            let mut bits = std::ptr::null_mut();
            if let Ok(color) = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
                std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
                out = CreateIconIndirect(&ICONINFO { hbmColor: color, ..info }).ok();
                let _ = DeleteObject(color.into());
            }
        }
    }
    let _ = DeleteObject(info.hbmColor.into());
    let _ = DeleteObject(info.hbmMask.into());
    out
}

/// Dove c'è il rosso del manico mette `accent`, anche dove è mischiato a una lama o al perno: contano solo quanto
/// rosso c'è in ogni punto. Con un colore che si perderebbe su uno dei due temi aggiunge un bordino dentro la forma.
fn tint(px: &mut [u32], w: usize, accent: u32) {
    use crate::ui::{contrast, light, mix};
    let red = |p: u32| (((p >> 16 & 255) as f32 - (p >> 8 & 255) as f32) / (DRAWN_RED[0] - DRAWN_RED[1])).clamp(0.0, 1.0);
    let h = px.len() / w;
    // Quanto manico c'è in ogni punto, contando la trasparenza
    let part: Vec<f32> = px.iter().map(|&p| red(p) * (p >> 24) as f32 / 255.0).collect();
    let lost = contrast(accent, 0x151417) < 1.8 || contrast(accent, 0xF2F0F1) < 1.6;
    let rim = mix(accent, if light(accent) < 0.2 { 0xFFFFFF } else { 0x000000 }, 0.5);
    let wide = (w as f32 / 26.0).max(1.0);
    let reach = wide.ceil() as isize;
    // Quanto manco è vicino il bordo: 1 proprio lì, 0 nel mezzo
    let edge = |i: usize| {
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        let mut low = 1.0f32;
        for dy in -reach..=reach { for dx in -reach..=reach {
            let near = (wide + 1.0 - (dx as f32).hypot(dy as f32)).clamp(0.0, 1.0);
            let (a, b) = (x + dx, y + dy);
            let there = if a < 0 || b < 0 || a >= w as isize || b >= h as isize { 0.0 } else { part[b as usize * w + a as usize] };
            low = low.min(1.0 - near * (1.0 - there));
        } }
        1.0 - low
    };
    for i in 0..px.len() {
        let (p, t) = (px[i], red(px[i]));
        if p >> 24 == 0 || t == 0.0 { continue; }
        let to = if lost { mix(accent, rim, edge(i)) } else { accent };
        let ch = |s: u32, n: usize| ((p >> s & 255) as f32 + t * ((to >> s & 255) as f32 - DRAWN_RED[n])).round().clamp(0.0, 255.0) as u32;
        px[i] = p & 0xFF00_0000 | ch(16, 0) << 16 | ch(8, 1) << 8 | ch(0, 2);
    }
}

pub fn free_icon(i: HICON) { if !i.is_invalid() { unsafe { let _ = DestroyIcon(i); } } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cambia_solo_il_manico() {
        let (blade, pivot, handle, half) = (0xFFA8A9B0u32, 0xFFFFEDEB, 0xFFD42B30, 0x80D42B30);
        let mut px = vec![blade, pivot, handle, half, 0, blade, handle, handle, handle];
        tint(&mut px, 3, 0x2563C9);
        assert_eq!([px[0], px[2], px[3], px[4]], [blade, 0xFF2563C9, 0x802563C9, 0]);
        // Il perno resta quasi bianco
        assert!(px[1] >> 8 & 255 > 230 && px[1] & 255 > 230);
        // Nero e bianco hanno il bordino, e il mezzo resta del colore scelto
        for c in [0x000000, 0xFFFFFF] {
            let mut px = vec![handle; 81];
            tint(&mut px, 9, c);
            assert_eq!(px[40] & 0xFFFFFF, c);
            assert!(crate::ui::contrast(px[0] & 0xFFFFFF, c) > 2.0);
        }
    }

    #[test]
    fn pallino_sul_logo() {
        for z in [16usize, 20, 24, 32] {
            let mut px = vec![0xFFD42B30u32; z * z];
            dot(&mut px, z, 0x1E88E5);
            let at = |x: usize, y: usize| px[y * z + x];
            let c = (z as f32 * 0.2) as usize;
            assert_eq!(at(z - 1 - c, c), 0xFF1E88E5);
            // Il resto del disegno non cambia
            assert_eq!([at(0, 0), at(z / 4, z / 2)], [0xFFD42B30; 2]);
            // Tra i due c'è il filo trasparente: è di un pixel, e a cavallo di due diventa mezzo e mezzo
            assert!((0..z).any(|x| at(x, c) >> 24 <= 128), "{z}");
        }
        for (_, a) in crate::ui::ACCENTS { assert!(crate::ui::contrast(dot_color(a), 0xF3F3F3) > 2.5 && crate::ui::contrast(dot_color(a), 0x202020) > 3.0); }
        assert_eq!([dot_color(0x2563C9), dot_color(0xCF2C31), dot_color(0xB4530A)], [0xF2600C, 0x1E88E5, 0x1E88E5]);
    }

    #[test]
    fn nome_per_un_file() {
        assert_eq!(safe_name("AC/DC: \"Live\"?  <2020>\n"), "AC DC Live 2020");
        assert_eq!(safe_name("???"), "trascrizione");
        assert_eq!(safe_name(&"a".repeat(300)).len(), 120);
    }
}
