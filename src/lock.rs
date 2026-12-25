//! Chi sta usando un file o una cartella, e chiusura gentile dei programmi.
//! Due strade insieme: il Restart Manager di Windows e l'elenco di tutto ciò che ogni programma tiene aperto.
#![allow(non_upper_case_globals)] // costanti di Windows usate nei match
use crate::job::*;
use crate::win::{self, from_wide, wide};
use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{PCWSTR, PWSTR};
use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::RestartManager::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone)]
pub struct Holder { pub pid: u32, pub start: FILETIME, pub name: String, pub kind: What, pub force: bool, /// Cosa tiene aperto, detto in breve
    pub uses: Vec<String> }
#[derive(Clone, Copy, PartialEq)]
pub enum What { App, Explorer, Service, System }
pub type Shared = Arc<Mutex<Option<Vec<Holder>>>>;

fn collect(p: &Path, out: &mut Vec<PathBuf>, job: &Job, max: usize) {
    if out.len() >= max || job.cancelled() { return; }
    if p.is_dir() {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() { if e.file_type().is_ok_and(|t| !t.is_symlink()) { collect(&e.path(), out, job, max); } }
        }
    } else { out.push(p.into()); }
}

#[derive(PartialEq, Clone, Copy)]
enum Now { Free, Busy, Denied, Gone }

/// Chiede a Windows, senza toccare nulla: "se volessi cancellarlo adesso, potrei?"
fn state(p: &Path) -> Now {
    let w = wide(p);
    unsafe {
        match CreateFileW(PCWSTR(w.as_ptr()), DELETE.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, None) {
            Ok(h) => { let _ = CloseHandle(h); Now::Free }
            Err(e) => match e.code() {
                c if c == ERROR_SHARING_VIOLATION.to_hresult() || c == ERROR_LOCK_VIOLATION.to_hresult() || c == ERROR_USER_MAPPED_FILE.to_hresult() => Now::Busy,
                c if c == ERROR_FILE_NOT_FOUND.to_hresult() || c == ERROR_PATH_NOT_FOUND.to_hresult() => Now::Gone,
                _ => Now::Denied,
            },
        }
    }
}

pub fn find(job: &Job, target: PathBuf, out: Shared) -> Res {
    job.set(-1.0, "Cerco chi lo sta usando...");
    let dir = target.is_dir();
    let mut st = state(&target);
    if st == Now::Gone { *out.lock().unwrap() = Some(vec![]); return Err("Non lo trovo più: è già stato spostato o cancellato.".into()); }
    let mut files = vec![];
    collect(&target, &mut files, job, 20_000);
    let mut stuck: Option<PathBuf> = None;
    if dir && st == Now::Free {
        // La cartella può essere libera e un file dentro no
        if let Some(f) = files.iter().take(5000).find(|f| state(f) == Now::Busy) { st = Now::Busy; stuck = Some(f.clone()); }
    }
    let mut found: HashMap<u32, Holder> = HashMap::new();
    for chunk in files.chunks(500) {
        job.check()?;
        for h in restart_manager(chunk).unwrap_or_default() { found.entry(h.pid).or_insert(h); }
    }
    let open = opened(job, &target)?;
    for (pid, path) in open {
        let what = if path == target { if dir { "la cartella stessa".to_string() } else { String::new() } } else { path.strip_prefix(&target).map(|p| p.display().to_string()).unwrap_or_else(|_| win::file_name(&path)) };
        if !found.contains_key(&pid) { let Some(h) = describe(pid) else { continue }; found.insert(pid, h); }
        let h = found.get_mut(&pid).unwrap();
        if !what.is_empty() && !h.uses.contains(&what) { h.uses.push(what); }
    }
    let me = std::process::id();
    let mut list: Vec<Holder> = found.into_values().filter(|h| h.pid != me).collect();
    list.sort_by_key(|h| (h.kind != What::App, h.kind != What::Explorer, h.name.to_lowercase()));
    let it = if dir { "la cartella" } else { "il file" };
    let t = match (list.len(), st) {
        (1, _) => format!("{} sta usando {it}.", list[0].name),
        (n, _) if n > 1 => format!("{n} programmi stanno usando {it}."),
        (_, Now::Busy) => format!("È bloccato{}, ma da un programma che non posso vedere: di solito è l'antivirus o qualcosa aperto come amministratore. Riprova tra un minuto; se resta così, riavvia il PC.", stuck.map(|f| format!(" (per colpa di {})", win::file_name(&f))).unwrap_or_default()),
        (_, Now::Denied) => "Non lo sta usando nessuno: ti manca il permesso. Serve un account amministratore, oppure il file è di sistema.".into(),
        _ => format!("Adesso è libero: puoi spostare, rinominare o cancellare {it}. Alcuni programmi, come Blocco note, leggono il file e lo lasciano subito, quindi non lo bloccano."),
    };
    *out.lock().unwrap() = Some(list);
    Ok((t, vec![]))
}

// ---------- Tutto quello che è aperto ----------

#[repr(C)]
#[derive(Clone, Copy)]
struct Entry { object: *mut c_void, pid: usize, handle: usize, access: u32, creator: u16, kind: u16, attributes: u32, reserved: u32 }
unsafe impl Send for Entry {}
unsafe impl Sync for Entry {}

fn all_handles() -> Vec<Entry> {
    let mut size = 4 << 20;
    unsafe {
        for _ in 0..8 {
            let mut b = vec![0u64; size / 8];
            let mut need = 0u32;
            let r = NtQuerySystemInformation(SYSTEM_INFORMATION_CLASS(64), b.as_mut_ptr() as *mut c_void, size as u32, &mut need);
            if r == STATUS_INFO_LENGTH_MISMATCH { size = (need as usize + (1 << 20)).max(size * 2); continue; }
            if r.is_err() { return vec![]; }
            let n = (b[0] as usize).min((size - 16) / std::mem::size_of::<Entry>());
            return std::slice::from_raw_parts((b.as_ptr() as *const u8).add(16) as *const Entry, n).to_vec();
        }
    }
    vec![]
}

fn real_path(h: HANDLE) -> Option<String> {
    let mut b = [0u16; 1024];
    let n = unsafe { GetFinalPathNameByHandleW(h, &mut b, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) } as usize;
    if n > 0 && n < b.len() { return Some(String::from_utf16_lossy(&b[..n])); }
    if n < b.len() { return None; }
    let mut b = vec![0u16; n + 1];
    let n = unsafe { GetFinalPathNameByHandleW(h, &mut b, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) } as usize;
    (n > 0).then(|| String::from_utf16_lossy(&b[..n]))
}

fn plain(p: &str) -> PathBuf { PathBuf::from(p.strip_prefix(r"\\?\UNC\").map(|r| format!(r"\\{r}")).unwrap_or_else(|| p.trim_start_matches(r"\\?\").to_string())) }

/// (chi, cosa) per ogni file aperto dentro `target`.
fn opened(job: &Job, target: &Path) -> Result<Vec<(u32, PathBuf)>, String> {
    let w = wide(target);
    let Ok(t) = (unsafe { CreateFileW(PCWSTR(w.as_ptr()), FILE_READ_ATTRIBUTES.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None) }) else { return Ok(vec![]) };
    let name = real_path(t);
    unsafe { let _ = CloseHandle(t); }
    let Some(name) = name else { return Ok(vec![]) };
    let me = std::process::id() as usize;
    // Un nostro file serve a scoprire quale numero usa oggi Windows per dire "file"
    let Ok(probe) = std::env::current_exe().and_then(std::fs::File::open) else { return Ok(vec![]) };
    let mut all = all_handles();
    let Some(kind) = all.iter().find(|e| e.pid == me && e.handle == probe.as_raw_handle() as usize).map(|e| e.kind) else { return Ok(vec![]) };
    all.retain(|e| e.kind == kind && e.pid != me && e.pid > 4);
    let all = Arc::new(all);
    let (tx, rx) = std::sync::mpsc::channel::<(u32, PathBuf)>();
    let (low, inside) = (name.to_lowercase(), format!("{}\\", name.trim_end_matches('\\').to_lowercase()));
    let mut from = 0;
    // Alcune voci (pipe occupate) bloccano chi le guarda: se un aiutante si ferma, ne parte un altro dalla voce dopo
    for _ in 0..200 {
        let at = Arc::new(AtomicUsize::new(from));
        let (done, quit) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        {
            let (all, tx, at, done, quit, low, inside) = (all.clone(), tx.clone(), at.clone(), done.clone(), quit.clone(), low.clone(), inside.clone());
            std::thread::spawn(move || unsafe {
                let mut procs: HashMap<usize, Option<HANDLE>> = HashMap::new();
                for i in from..all.len() {
                    at.store(i, Relaxed);
                    if quit.load(Relaxed) { break; }
                    let e = all[i];
                    let p = *procs.entry(e.pid).or_insert_with(|| OpenProcess(PROCESS_DUP_HANDLE, false, e.pid as u32).ok());
                    let Some(p) = p else { continue };
                    let mut h = HANDLE::default();
                    if DuplicateHandle(p, HANDLE(e.handle as *mut c_void), GetCurrentProcess(), &mut h, 0, false, DUPLICATE_SAME_ACCESS).is_err() { continue; }
                    if GetFileType(h) == FILE_TYPE_DISK {
                        if let Some(n) = real_path(h) {
                            let l = n.to_lowercase();
                            if l == low || l.starts_with(&inside) { let _ = tx.send((e.pid as u32, plain(&n))); }
                        }
                    }
                    let _ = CloseHandle(h);
                }
                for p in procs.into_values().flatten() { let _ = CloseHandle(p); }
                done.store(true, Relaxed);
            });
        }
        let (mut seen, mut still) = (usize::MAX, 0);
        let hung = loop {
            std::thread::sleep(Duration::from_millis(15));
            if done.load(Relaxed) { break false; }
            if job.cancelled() { quit.store(true, Relaxed); return Err(CANCELLED.into()); }
            let n = at.load(Relaxed);
            if n == seen { still += 1; } else { seen = n; still = 0; job.set(n as f32 / all.len().max(1) as f32, "Guardo cosa tiene aperto ogni programma..."); }
            if still > 25 { quit.store(true, Relaxed); break true; }
        };
        if !hung { break; }
        from = at.load(Relaxed) + 1;
        if from >= all.len() { break; }
    }
    drop(tx);
    let mut v: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    v.dedup();
    // Il nome vero può differire da quello scelto (maiuscole, scorciatoie): si riporta al nostro
    let root = plain(&name);
    for (_, p) in v.iter_mut() { if let Ok(r) = p.strip_prefix(&root) { *p = if r.as_os_str().is_empty() { target.to_path_buf() } else { target.join(r) }; } }
    Ok(v)
}

/// Nome leggibile di un programma, preso dal suo stesso file.
fn describe(pid: u32) -> Option<Holder> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut c, mut e, mut k, mut u) = Default::default();
        let _ = GetProcessTimes(p, &mut c, &mut e, &mut k, &mut u);
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        let path = if ok { PathBuf::from(String::from_utf16_lossy(&b[..n as usize])) } else { PathBuf::from(format!("Processo {pid}")) };
        let exe = win::file_name(&path).to_lowercase();
        let kind = if exe == "explorer.exe" { What::Explorer } else if ["svchost.exe", "services.exe", "lsass.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "smss.exe", "dwm.exe"].contains(&exe.as_str()) { What::System } else { What::App };
        let name = if kind == What::Explorer { "Esplora file".to_string() } else { friendly(&path).unwrap_or_else(|| win::stem(&path)) };
        Some(Holder { pid, start: c, name, kind, force: false, uses: vec![] })
    }
}

type Size = unsafe extern "system" fn(PCWSTR, *mut u32) -> u32;
type Info = unsafe extern "system" fn(PCWSTR, u32, u32, *mut c_void) -> i32;
type Query = unsafe extern "system" fn(*const c_void, PCWSTR, *mut *mut c_void, *mut u32) -> i32;

fn friendly(exe: &Path) -> Option<String> {
    let w = wide(exe);
    unsafe {
        // Caricata solo qui: serve di rado e da ferma non deve pesare
        let lib = LoadLibraryExW(windows::core::w!("version.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let size: Size = std::mem::transmute(GetProcAddress(lib, windows::core::s!("GetFileVersionInfoSizeW"))?);
        let info: Info = std::mem::transmute(GetProcAddress(lib, windows::core::s!("GetFileVersionInfoW"))?);
        let query: Query = std::mem::transmute(GetProcAddress(lib, windows::core::s!("VerQueryValueW"))?);
        let mut z = 0;
        let n = size(PCWSTR(w.as_ptr()), &mut z);
        if n == 0 { return None; }
        let mut b = vec![0u8; n as usize];
        if info(PCWSTR(w.as_ptr()), 0, n, b.as_mut_ptr() as *mut c_void) == 0 { return None; }
        let ask = |q: &str| {
            let q = wide(q);
            let (mut p, mut n) = (std::ptr::null_mut::<c_void>(), 0u32);
            (query(b.as_ptr() as *const c_void, PCWSTR(q.as_ptr()), &mut p, &mut n) != 0 && n > 0).then_some((p, n))
        };
        let (t, _) = ask("\\VarFileInfo\\Translation")?;
        let (l, c) = (*(t as *const u16), *(t as *const u16).add(1));
        let (d, n) = ask(&format!("\\StringFileInfo\\{l:04x}{c:04x}\\FileDescription"))?;
        let s = from_wide(std::slice::from_raw_parts(d as *const u16, n as usize)).trim().to_string();
        (!s.is_empty()).then_some(s)
    }
}

fn restart_manager(files: &[PathBuf]) -> Result<Vec<Holder>, WIN32_ERROR> {
    let ws: Vec<Vec<u16>> = files.iter().map(wide).collect();
    let ps: Vec<PCWSTR> = ws.iter().map(|w| PCWSTR(w.as_ptr())).collect();
    let ck = |e: WIN32_ERROR| if e == ERROR_SUCCESS { Ok(()) } else { Err(e) };
    unsafe {
        let mut s = 0u32;
        let mut key = [0u16; 33];
        ck(RmStartSession(&mut s, None, PWSTR(key.as_mut_ptr())))?;
        let r = (|| {
            ck(RmRegisterResources(s, Some(&ps), None, None))?;
            let mut cap = 16u32;
            loop {
                let mut v = vec![RM_PROCESS_INFO::default(); cap as usize];
                let (mut need, mut n, mut why) = (0u32, cap, 0u32);
                let e = RmGetList(s, &mut need, &mut n, Some(v.as_mut_ptr()), &mut why);
                if e == ERROR_MORE_DATA && cap < 4096 { cap = need.max(cap) + 8; continue; }
                ck(e)?;
                v.truncate(n as usize);
                return Ok(v.iter().map(|p| {
                    let kind = match p.ApplicationType { RmExplorer => What::Explorer, RmService => What::Service, RmCritical => What::System, _ => What::App };
                    let d = describe(p.Process.dwProcessId);
                    let name = d.map(|d| d.name).unwrap_or_else(|| from_wide(&p.strAppName));
                    Holder { pid: p.Process.dwProcessId, start: p.Process.ProcessStartTime, name, kind, force: false, uses: vec![] }
                }).collect());
            }
        })();
        let _ = RmEndSession(s);
        r
    }
}

// ---------- Chiusura ----------

struct Ask { pid: u32, explorer: bool, sent: bool }

unsafe extern "system" fn ask(h: HWND, l: LPARAM) -> windows::core::BOOL {
    let a = &mut *(l.0 as *mut Ask);
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == a.pid && IsWindowVisible(h).as_bool() {
        let mut c = [0u16; 64];
        let n = GetClassNameW(h, &mut c) as usize;
        // Di Esplora file si chiudono solo le cartelle, mai desktop e barra
        let ok = !a.explorer || String::from_utf16_lossy(&c[..n]) == "CabinetWClass";
        if ok && PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() { a.sent = true; }
    }
    true.into()
}

unsafe fn alive(h: &Holder, rights: PROCESS_ACCESS_RIGHTS) -> Option<HANDLE> {
    let p = OpenProcess(rights | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, h.pid).ok()?;
    // Il numero di processo può essere stato riciclato: controlliamo l'ora di avvio
    let (mut c, mut e, mut k, mut u) = Default::default();
    let same = GetProcessTimes(p, &mut c, &mut e, &mut k, &mut u).is_ok() && c == h.start;
    if same && WaitForSingleObject(p, 0) != WAIT_OBJECT_0 { Some(p) } else { let _ = CloseHandle(p); None }
}

/// Prima chiede al programma di chiudersi; solo al secondo tentativo lo termina.
pub fn close(job: &Job, h: Holder, target: PathBuf, out: Shared) -> Res {
    job.set(-1.0, format!("Chiudo {}...", h.name));
    let sent;
    unsafe {
        let rights = if h.force { PROCESS_TERMINATE } else { PROCESS_ACCESS_RIGHTS(0) };
        let Some(p) = alive(&h, rights) else {
            if h.force && OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, h.pid).map(|x| CloseHandle(x)).is_ok() {
                return Err(format!("Windows non mi permette di chiudere {}: probabilmente è aperto come amministratore.", h.name));
            }
            return find(job, target, out);
        };
        let mut a = Ask { pid: h.pid, explorer: h.kind == What::Explorer, sent: false };
        if h.force { let _ = TerminateProcess(p, 1); } else { let _ = EnumWindows(Some(ask), LPARAM(&mut a as *mut Ask as isize)); }
        sent = a.sent;
        if h.kind == What::Explorer { std::thread::sleep(Duration::from_millis(1200)); } else if h.force || a.sent { WaitForSingleObject(p, 4000); }
        let _ = CloseHandle(p);
    }
    let r = find(job, target, out.clone())?;
    let mut v = out.lock().unwrap();
    if let Some(x) = v.as_mut().and_then(|v| v.iter_mut().find(|x| x.pid == h.pid && x.start == h.start)) {
        if x.kind == What::App {
            x.force = true;
            return Ok((if sent { format!("{} è ancora aperto: forse ti sta chiedendo di salvare. Se lo forzi, il lavoro non salvato va perso.", x.name) } else { format!("{} lavora in background e non ha una finestra da chiudere. Puoi solo forzarlo.", x.name) }, vec![]));
        }
        return Ok((format!("{} lo sta ancora usando.", x.name), vec![]));
    }
    Ok((format!("{} chiuso. {}", h.name, r.0), vec![]))
}
