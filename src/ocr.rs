//! Testo dalle immagini con il riconoscimento già incluso in Windows.
use windows::core::Interface;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::System::WinRT::*;

/// `px`: BGRA, righe dall'alto in basso.
pub fn read(px: Vec<u8>, w: usize, h: usize) -> Result<String, String> {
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
        Ok(Some(t)) if t.trim().is_empty() => Err("Qui non trovo testo. Prova a selezionare un'area un po' più grande.".into()),
        Ok(Some(t)) => Ok(t),
        _ => Err("In Windows manca il riconoscimento del testo per la tua lingua. Si aggiunge da Impostazioni di Windows, Data/ora e lingua.".into()),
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
