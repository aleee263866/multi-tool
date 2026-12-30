use qrcodegen::{QrCode, QrCodeEcc};
use std::path::Path;

pub fn make(t: &str) -> Option<QrCode> {
    if t.is_empty() { return None; }
    QrCode::encode_text(t, QrCodeEcc::Medium).ok()
}

pub fn wifi(name: &str, pass: &str) -> String {
    let esc = |s: &str| s.chars().flat_map(|c| if "\\;,:\"".contains(c) { vec!['\\', c] } else { vec![c] }).collect::<String>();
    if name.is_empty() { String::new() } else if pass.is_empty() { format!("WIFI:T:nopass;S:{};;", esc(name)) } else { format!("WIFI:T:WPA;S:{};P:{};;", esc(name), esc(pass)) }
}

/// Immagine in scala di grigi con il margine bianco richiesto dallo standard.
pub fn image(q: &QrCode) -> (usize, Vec<u8>) {
    let n = q.size() as usize + 8;
    let k = (1000 / n).max(4);
    let z = n * k;
    let mut v = vec![255u8; z * z];
    for y in 0..z {
        for x in 0..z {
            if q.get_module((x / k) as i32 - 4, (y / k) as i32 - 4) { v[y * z + x] = 0; }
        }
    }
    (z, v)
}

pub fn save(q: &QrCode, p: &Path) -> Result<(), String> {
    let (z, v) = image(q);
    let f = std::fs::File::create(p).map_err(|e| e.to_string())?;
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), z as u32, z as u32);
    e.set_color(png::ColorType::Grayscale);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().and_then(|mut w| w.write_image_data(&v)).map_err(|e| e.to_string())
}

/// Cerca un codice QR in un'immagine BGRA.
pub fn read(px: &[u8], w: usize, h: usize) -> Option<String> {
    let gray = |x: usize, y: usize| { let i = (y * w + x) * 4; ((px[i] as u32 * 29 + px[i + 1] as u32 * 150 + px[i + 2] as u32 * 77) >> 8) as u8 };
    // Prima com'è, poi ingrandito, poi in negativo (codici chiari su sfondo scuro)
    for (k, flip) in [(1, false), (2, false), (1, true), (2, true)] {
        if w * k > 6000 || h * k > 6000 { continue; }
        let mut img = rqrr::PreparedImage::prepare_from_greyscale(w * k, h * k, |x, y| { let g = gray(x / k, y / k); if flip { 255 - g } else { g } });
        for g in img.detect_grids() {
            if let Ok((_, t)) = g.decode() { return Some(t); }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    /// Il codice disegnato in BGRA, con `bad` quadratini scambiati a partire dal centro.
    fn drawn(t: &str, bad: usize) -> (Vec<u8>, usize) {
        let q = qrcodegen::QrCode::encode_text(t, qrcodegen::QrCodeEcc::Medium).unwrap();
        let (n, k) = (q.size(), 6);
        let side = ((n + 8) * k) as usize;
        let px = (0..side * side).flat_map(|i| {
            let (x, y) = ((i % side) as i32 / k - 4, (i / side) as i32 / k - 4);
            let at = (y - n / 2) * n + x;
            let hit = (0..n).contains(&x) && at >= 0 && (at as usize) < bad;
            let v = if q.get_module(x, y) != hit { 0 } else { 255 };
            [v, v, v, 255]
        }).collect();
        (px, side)
    }

    #[test]
    fn legge_i_codici_anche_rovinati() {
        for t in ["https://github.com/aleee263866/multi-tool", "WIFI:T:WPA;S:Casa;P:perché no?;;", &"lungo ".repeat(120)] {
            let (px, w) = drawn(t, 0);
            assert_eq!(super::read(&px, w, w).as_deref(), Some(t));
            let (px, w) = drawn(t, 20);
            assert_eq!(super::read(&px, w, w).as_deref(), Some(t), "rovinato");
        }
    }
}
