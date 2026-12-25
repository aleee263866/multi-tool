//! Testo dalle immagini. Legge il lettore preciso (`reader`), in una copia usa e getta del programma: carica
//! centinaia di MB e quando ha finito sparisce tutto. Se non si può scaricare, c'è quello incluso in Windows.
use crate::job::{self, Job, CANCELLED};
use crate::reader::Reader;
use crate::{media, win};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use windows::core::{Interface, PCWSTR};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::WinRT::*;

pub const ARG: &str = "--leggi";
/// La copia usa e getta non sa aprire quel tipo di immagine
const NOT_OPENED: i32 = 3;
const NOTHING: &str = "Qui non trovo testo. Prova a selezionare un'area un po' più grande.";

/// Se l'ultima volta ha letto il lettore di riserva
pub static BACKUP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub enum From { Screen(Vec<u8>, usize, usize), File(PathBuf) }

/// Ritorna il testo e se ha letto il lettore di riserva.
pub fn read(job: &Job, what: &From) -> Result<(String, bool), String> {
    let ready = job::need_reader(job);
    if job.cancelled() { return Err(CANCELLED.into()); }
    if ready.is_ok() {
        job.set(-1.0, "Leggo...");
        match ask(job, what) {
            Ok(t) if t.trim().is_empty() => return Err(NOTHING.into()),
            Ok(t) => return Ok((t, false)),
            Err(e) if e == CANCELLED => return Err(e),
            _ => {}
        }
    }
    match what {
        From::Screen(px, w, h) => old(px.clone(), *w, *h).map(|t| (t, true)),
        From::File(_) => Err(ready.err().unwrap_or_else(|| "Non riesco ad aprire questa immagine.".into())),
    }
}

fn ask(job: &Job, what: &From) -> Result<String, String> {
    match what {
        From::Screen(px, w, h) => {
            let mut b = Vec::with_capacity(px.len() + 8);
            b.extend_from_slice(&(*w as u32).to_le_bytes());
            b.extend_from_slice(&(*h as u32).to_le_bytes());
            b.extend_from_slice(px);
            helper(job, None, b).map_err(|e| e.1)
        }
        From::File(p) => match helper(job, Some(p), vec![]) {
            // Le foto HEIC su molti PC le sa aprire solo ffmpeg
            Err((NOT_OPENED, _)) => { let t = media::as_png(job, p)?; helper(job, Some(&t.0), vec![]).map_err(|e| e.1) }
            r => r.map_err(|e| e.1),
        },
    }
}

fn helper(job: &Job, file: Option<&Path>, input: Vec<u8>) -> Result<String, (i32, String)> {
    let err = |e: std::io::Error| (1, e.to_string());
    let mut c = std::process::Command::new(std::env::current_exe().map_err(err)?);
    c.arg(ARG);
    if let Some(f) = file { c.arg(f); }
    let mut p = win::spawn_talking(&mut c).map_err(err)?;
    let mut to = p.child.stdin.take().unwrap();
    std::thread::spawn(move || { let _ = to.write_all(&input); });
    let mut from = p.child.stdout.take().unwrap();
    let got = std::thread::spawn(move || { let mut b = vec![]; let _ = from.read_to_end(&mut b); b });
    let t = std::time::Instant::now();
    let st = loop {
        if job.cancelled() { p.kill(); return Err((1, CANCELLED.into())); }
        if t.elapsed().as_secs() > 120 { p.kill(); return Err((1, String::new())); }
        match p.child.try_wait() { Ok(Some(s)) => break s, Ok(None) => std::thread::sleep(std::time::Duration::from_millis(15)), Err(e) => return Err(err(e)) }
    };
    let out = String::from_utf8_lossy(&got.join().unwrap_or_default()).into_owned();
    if st.success() { Ok(out) } else { Err((st.code().unwrap_or(1), out)) }
}

/// Parte al posto del programma quando il primo argomento è `ARG`.
pub fn serve() -> i32 {
    let img = match std::env::args_os().nth(2) {
        Some(f) => match unsafe { decode(Path::new(&f)) } { Ok(i) => i, Err(_) => return NOT_OPENED },
        None => {
            let mut b = vec![];
            if std::io::stdin().read_to_end(&mut b).is_err() || b.len() < 8 { return 1; }
            let n = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
            let (w, h) = (n(0), n(4));
            // Lo schermo non ha trasparenza: il quarto byte può valere qualsiasi cosa
            (b[8..].chunks_exact(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect(), w, h)
        }
    };
    match unsafe { read_here(&img) } {
        Ok(t) => { let _ = std::io::stdout().write_all(t.replace('\n', "\r\n").as_bytes()); 0 }
        Err(e) => { let _ = std::io::stdout().write_all(e.as_bytes()); 1 }
    }
}

unsafe fn read_here((px, w, h): &(Vec<u8>, usize, usize)) -> Result<String, String> {
    let d = job::reader_dir();
    let dll = win::wide(d.join("onnxruntime.dll"));
    // Le librerie che gli servono stanno nella stessa cartella
    let lib = LoadLibraryExW(PCWSTR(dll.as_ptr()), None, LOAD_WITH_ALTERED_SEARCH_PATH).map_err(|e| e.to_string())?;
    let base = GetProcAddress(lib, windows::core::s!("OrtGetApiBase")).ok_or("libreria incompleta")?;
    Reader::new(base as *const std::ffi::c_void, &d)?.read(px, *w, *h)
}

/// Apre un'immagine con i decodificatori di Windows, già dritta se la foto dice com'era girata.
unsafe fn decode(p: &Path) -> windows::core::Result<(Vec<u8>, usize, usize)> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
    let path = win::wide(p);
    let d = f.CreateDecoderFromFilename(PCWSTR(path.as_ptr()), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
    let frame = d.GetFrame(0)?;
    let turn = frame.GetMetadataQueryReader().ok().and_then(|q| {
        let mut v = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::default();
        q.GetMetadataByName(windows::core::w!("/app1/ifd/{ushort=274}"), &mut v).ok()?;
        // Il numero sta dopo gli 8 byte del tipo
        Some(*(&v as *const _ as *const u16).add(4))
    });
    let c = f.CreateFormatConverter()?;
    c.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let mut src: IWICBitmapSource = c.cast()?;
    let how = match turn { Some(3) => WICBitmapTransformRotate180, Some(6) => WICBitmapTransformRotate90, Some(8) => WICBitmapTransformRotate270, _ => WICBitmapTransformRotate0 };
    if how != WICBitmapTransformRotate0 {
        // Il giratore legge a pezzi sparsi: prima si tiene tutto in memoria
        let all = f.CreateBitmapFromSource(&src, WICBitmapCacheOnLoad)?;
        let r = f.CreateBitmapFlipRotator()?;
        r.Initialize(&all, how)?;
        src = r.cast()?;
    }
    let (mut w, mut h) = (0, 0);
    src.GetSize(&mut w, &mut h)?;
    if w as u64 * h as u64 > 150_000_000 { return Err(windows::Win32::Foundation::E_OUTOFMEMORY.into()); }
    let mut px = vec![0u8; w as usize * h as usize * 4];
    src.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
    Ok((px, w as usize, h as usize))
}

// ---------- Il lettore di Windows, di riserva ----------

/// `px`: BGRA, righe dall'alto in basso.
fn old(px: Vec<u8>, w: usize, h: usize) -> Result<String, String> {
    unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
    let max = OcrEngine::MaxImageDimension().unwrap_or(2600) as usize;
    // I caratteri piccoli si leggono molto meglio ingranditi
    let k = if w.max(h) * 3 <= max && h < 400 { 3 } else if w.max(h) * 2 <= max { 2 } else { 1 };
    let (px, w, h) = if w.max(h) > max { down(&px, w, h, max) } else if k > 1 { up(&px, w, h, k) } else { (px, w, h) };
    let run = || -> windows::core::Result<Option<String>> {
        let buf = CryptographicBuffer::CreateFromByteArray(&px)?;
        let bmp = SoftwareBitmap::CreateCopyFromBuffer(&buf, BitmapPixelFormat::Bgra8, w as i32, h as i32)?;
        let e = OcrEngine::TryCreateFromUserProfileLanguages()?;
        if e.as_raw().is_null() { return Ok(None); }
        let r = e.RecognizeAsync(&bmp)?.get()?;
        let mut lines = vec![];
        for l in r.Lines()? { lines.push(l.Text()?.to_string()); }
        Ok(Some(lines.join("\r\n")))
    };
    match run() {
        Ok(Some(t)) if t.trim().is_empty() => Err(NOTHING.into()),
        Ok(Some(t)) => Ok(t),
        _ => Err("Il lettore preciso non si è scaricato, e in Windows manca il riconoscimento del testo per la tua lingua. Si aggiunge da Impostazioni di Windows, Data/ora e lingua.".into()),
    }
}

/// Ingrandimento bilineare con un piccolo margine attorno.
fn up(p: &[u8], w: usize, h: usize, k: usize) -> (Vec<u8>, usize, usize) {
    let (nw, nh) = (w * k, h * k);
    let mut o = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        let fy = (y as f32 + 0.5) / k as f32 - 0.5;
        let (y0, ty) = (fy.max(0.0) as usize, fy.max(0.0).fract());
        let y1 = (y0 + 1).min(h - 1);
        for x in 0..nw {
            let fx = (x as f32 + 0.5) / k as f32 - 0.5;
            let (x0, tx) = (fx.max(0.0) as usize, fx.max(0.0).fract());
            let x1 = (x0 + 1).min(w - 1);
            for c in 0..3 {
                let g = |x: usize, y: usize| p[(y * w + x) * 4 + c] as f32;
                let a = g(x0, y0) * (1.0 - tx) + g(x1, y0) * tx;
                let b = g(x0, y1) * (1.0 - tx) + g(x1, y1) * tx;
                o.push((a * (1.0 - ty) + b * ty + 0.5) as u8);
            }
            o.push(255);
        }
    }
    (o, nw, nh)
}

fn down(p: &[u8], w: usize, h: usize, max: usize) -> (Vec<u8>, usize, usize) {
    let k = w.max(h) as f32 / max as f32;
    let (nw, nh) = ((w as f32 / k) as usize, (h as f32 / k) as usize);
    let mut o = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            let i = ((y as f32 * k) as usize * w + (x as f32 * k) as usize) * 4;
            o.extend_from_slice(&[p[i], p[i + 1], p[i + 2], 255]);
        }
    }
    (o, nw, nh)
}
