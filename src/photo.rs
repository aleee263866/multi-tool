//! Apre le immagini con i decodificatori di Windows, già dritte e coi colori giusti.
use crate::cut::Img;
use crate::win;
use std::path::Path;
use windows::core::{Interface, Result, PCWSTR};
use windows::Win32::Foundation::{E_OUTOFMEMORY, GENERIC_READ};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

/// BGRA, righe dall'alto in basso, larghezza e altezza. `short`: rimpicciolita finché il lato corto è quello.
/// `exact`: i colori di una foto con un profilo suo (iPhone) passano a quelli che tutti i programmi si aspettano.
pub unsafe fn decode(p: &Path, short: Option<u32>, exact: bool) -> Result<(Vec<u8>, usize, usize)> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
    let path = win::wide(p);
    let d = f.CreateDecoderFromFilename(PCWSTR(path.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
    let frame = d.GetFrame(0)?;
    let turn = frame.GetMetadataQueryReader().ok().and_then(|q| {
        let mut v = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::default();
        q.GetMetadataByName(windows::core::w!("/app1/ifd/{ushort=274}"), &mut v).ok()?;
        // Il numero sta dopo gli 8 byte del tipo
        Some(*(&v as *const _ as *const u16).add(4))
    });
    let mut src: IWICBitmapSource = frame.cast()?;
    let (mut w, mut h) = (0, 0);
    src.GetSize(&mut w, &mut h)?;
    let c = f.CreateFormatConverter()?;
    c.Initialize(&src, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    src = c.cast()?;
    if let Some(z) = short.filter(|z| *z < w.min(h)) {
        let k = z as f64 / w.min(h) as f64;
        let s = f.CreateBitmapScaler()?;
        s.Initialize(&src, (w as f64 * k).round() as u32, (h as f64 * k).round() as u32, WICBitmapInterpolationModeFant)?;
        src = s.cast()?;
    }
    if exact { if let Some(s) = common_colors(&f, &frame, &src) { src = s; } }
    let how = match turn { Some(3) => WICBitmapTransformRotate180, Some(6) => WICBitmapTransformRotate90, Some(8) => WICBitmapTransformRotate270, _ => WICBitmapTransformRotate0 };
    if how != WICBitmapTransformRotate0 {
        // Il giratore legge a pezzi sparsi: prima si tiene tutto in memoria
        let all = f.CreateBitmapFromSource(&src, WICBitmapCacheOnLoad)?;
        let r = f.CreateBitmapFlipRotator()?;
        r.Initialize(&all, how)?;
        src = r.cast()?;
    }
    src.GetSize(&mut w, &mut h)?;
    if w as u64 * h as u64 > 150_000_000 { return Err(E_OUTOFMEMORY.into()); }
    let mut px = vec![0u8; w as usize * h as usize * 4];
    src.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
    Ok((px, w as usize, h as usize))
}

/// Dal profilo dentro la foto a sRGB. None se non ne ha uno, o se Windows non ci riesce: resta com'è.
unsafe fn common_colors(f: &IWICImagingFactory, frame: &IWICBitmapFrameDecode, src: &IWICBitmapSource) -> Option<IWICBitmapSource> {
    // Il profilo di una foto in quadricromia non vale per i colori già convertiti
    if ![GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGR, GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat24bppRGB].contains(&frame.GetPixelFormat().ok()?) { return None; }
    let mut own = [Some(f.CreateColorContext().ok()?)];
    let mut n = 0;
    frame.GetColorContexts(&mut own, &mut n).ok()?;
    let own = own[0].take().filter(|c| n > 0 && c.GetType().is_ok_and(|t| t == WICColorContextProfile))?;
    let common = f.CreateColorContext().ok()?;
    common.InitializeFromExifColorSpace(1).ok()?;
    let t = f.CreateColorTransformer().ok()?;
    t.Initialize(src, &own, &common, &GUID_WICPixelFormat32bppBGRA).ok()?;
    t.cast().ok()
}

/// Dove è trasparente si vede il bianco.
fn on_white(px: &mut [u8]) {
    for p in px.chunks_exact_mut(4).filter(|p| p[3] < 255) {
        let a = p[3] as u32;
        for c in &mut p[..3] { *c = ((*c as u32 * a + 255 * (255 - a)) / 255) as u8; }
        p[3] = 255;
    }
}

/// Un quadratino con il centro della foto, per gli elenchi.
pub fn small(p: &Path) -> Option<Img> {
    const Z: usize = 160;
    let (mut px, w, h) = unsafe { decode(p, Some(Z as u32), true) }.ok()?;
    on_white(&mut px);
    let z = w.min(h);
    let (x, y) = ((w - z) / 2, (h - z) / 2);
    let px = (y..y + z).flat_map(|r| px[(r * w + x) * 4..(r * w + x + z) * 4].iter().copied()).collect();
    Some(Img { w: z as i32, h: z as i32, px })
}

/// La foto intera nel formato degli appunti.
pub fn for_clipboard(p: &Path) -> Option<Vec<u8>> {
    let (mut px, w, h) = unsafe { decode(p, None, true) }.ok()?;
    on_white(&mut px);
    Some(win::dib(w, h, |y, b| b.extend(px[y * w * 4..(y + 1) * w * 4].chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foto_negli_appunti() {
        // 2x3 punti: rosso, verde / blu, bianco / trasparente, nero
        let f = std::env::temp_dir().join(format!("prova-foto-{}.png", std::process::id()));
        let mut e = png::Encoder::new(std::fs::File::create(&f).unwrap(), 2, 3);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255, 9, 9, 9, 0, 0, 0, 0, 255]).unwrap();
        let b = for_clipboard(&f).unwrap();
        let s = small(&f).unwrap();
        let _ = std::fs::remove_file(&f);
        // Dal basso in alto, tre byte per punto, righe lunghe un multiplo di quattro
        assert_eq!(b.len(), 40 + 3 * 8);
        assert_eq!(b[40..46], [255, 255, 255, 0, 0, 0]);
        assert_eq!(b[56..62], [0, 0, 255, 0, 255, 0]);
        assert_eq!((s.w, s.h, s.px.len()), (2, 2, 16));
        assert!(for_clipboard(Path::new("non-c'è.jpg")).is_none());
    }

    /// Come le fa l'iPhone: coricata, con scritto quanto girarla, e coi colori in un profilo suo.
    #[test]
    fn foto_del_telefono_dritta_e_coi_colori_giusti() {
        // Wine non legge queste informazioni: si prova solo su Windows
        let wine = unsafe {
            use windows::Win32::System::LibraryLoader::*;
            GetModuleHandleW(windows::core::w!("ntdll.dll")).is_ok_and(|m| GetProcAddress(m, windows::core::s!("wine_get_version")).is_some())
        };
        if wine { return; }
        let (px, w, h) = unsafe { decode(Path::new("prove/girata.jpg"), None, true) }.unwrap();
        assert_eq!((w, h), (16, 32));
        let at = |y: usize| { let p = &px[(y * w + 8) * 4..]; (p[2], p[1], p[0]) };
        let (top, bottom) = (at(4), at(28));
        // Il rosso 200,50,50 dell'iPhone è più acceso di quello comune
        assert!(top.0 > 208 && top.1 < 40, "{top:?}");
        assert!(bottom.2 > 190 && bottom.0 < 70, "{bottom:?}");
    }
}
