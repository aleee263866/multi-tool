//! Titolo e copertina di un video di YouTube prima di scaricarlo, con una richiesta leggerissima.
use crate::cut::Img;
use crate::job;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Peek { pub url: String, pub title: String, pub author: String, pub pic: Option<Img>, pub done: bool }
pub type Shared = Arc<Mutex<Peek>>;

pub fn is_youtube(u: &str) -> bool {
    let l = u.to_lowercase();
    let host = l.split("://").nth(1).unwrap_or(&l).split('/').next().unwrap_or("").trim_start_matches("www.").trim_start_matches("m.").trim_start_matches("music.").to_string();
    (host == "youtube.com" && l.len() > 25) || (host == "youtu.be" && l.len() > 18)
}

/// Il valore di una chiave di testo in un JSON piatto.
fn field(j: &str, key: &str) -> Option<String> {
    let at = j.find(&format!("\"{key}\""))? + key.len() + 2;
    unquote(j[at..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?)
}

/// Un testo JSON, da dopo la virgoletta che lo apre a quella che lo chiude. Gli a capo diventano spazi.
pub fn unquote(rest: &str) -> Option<String> {
    let mut o = vec![];
    let mut it = rest.chars();
    let u16s = |v: &mut Vec<u16>, c: char| { let mut b = [0u16; 2]; v.extend_from_slice(c.encode_utf16(&mut b)); };
    while let Some(c) = it.next() {
        match c {
            '"' => return Some(String::from_utf16_lossy(&o)),
            '\\' => match it.next()? { 'u' => { let h: String = it.by_ref().take(4).collect(); o.push(u16::from_str_radix(&h, 16).ok()?); } 'n' | 't' | 'r' => o.push(32), c => u16s(&mut o, c) },
            c => u16s(&mut o, c),
        }
    }
    None
}

pub fn start(url: String, d: Shared) {
    *d.lock().unwrap() = Peek { url: url.clone(), ..Default::default() };
    std::thread::spawn(move || {
        let esc: String = url.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        let j = job::http_small(&format!("{OEMBED}{esc}"), 64 * 1024).map(|b| String::from_utf8_lossy(&b).into_owned());
        let (mut p, mut thumb) = (Peek { url: url.clone(), done: true, ..Default::default() }, None);
        if let Some(j) = &j {
            p.title = field(j, "title").unwrap_or_default();
            p.author = field(j, "author_name").unwrap_or_default();
            thumb = field(j, "thumbnail_url");
        }
        if let Some(b) = thumb.and_then(|t| job::http_small(&t, 2 << 20)) { p.pic = std::panic::catch_unwind(|| picture(&b)).ok().flatten(); }
        let mut x = d.lock().unwrap();
        // Nel frattempo il link può essere cambiato
        if x.url == url { *x = p; drop(x); job::wake(false, crate::pages::YOUTUBE); }
    });
}

const OEMBED: &str = "https://www.youtube.com/oembed?format=json&url=";

/// JPEG in BGRA, senza le bande nere delle copertine 4:3.
fn picture(b: &[u8]) -> Option<Img> {
    use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(b), DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB));
    let px = d.decode().ok()?;
    let (w, h) = d.dimensions()?;
    let vis = (w * 9 / 16).min(h);
    let top = (h - vis) / 2;
    let out = px[top * w * 3..(top + vis) * w * 3].chunks_exact(3).flat_map(|p| [p[2], p[1], p[0], 0]).collect();
    Some(Img { w: w as i32, h: vis as i32, px: out })
}
