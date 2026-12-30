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
        let mut p = look(&url);
        p.url = url.clone();
        p.done = true;
        let mut x = d.lock().unwrap();
        // Nel frattempo il link può essere cambiato
        if x.url == url { *x = p; drop(x); job::wake(false, crate::pages::YOUTUBE); }
    });
}

fn look(url: &str) -> Peek {
    let esc: String = url.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let j = job::http_small(&format!("{OEMBED}{esc}"), 64 * 1024).map(|b| String::from_utf8_lossy(&b).into_owned());
    let (mut p, mut thumb) = (Peek::default(), None);
    if let Some(j) = &j {
        p.title = field(j, "title").unwrap_or_default();
        p.author = field(j, "author_name").unwrap_or_default();
        thumb = field(j, "thumbnail_url");
    }
    // Chi vieta il video fuori da YouTube (Sky, per esempio) lo nega anche qui: allora si chiede al lettore di YouTube
    if let (true, Some(v)) = (p.title.is_empty(), video(url)) {
        let ask = format!(r#"{{"context":{{"client":{{"clientName":"WEB","clientVersion":"2.20261201.00.00","hl":"it"}}}},"videoId":"{v}"}}"#);
        let j = job::http_ask(PLAYER, 512 * 1024, Some(&ask)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        (p.title, p.author) = details(&j).unwrap_or_default();
        thumb = Some(format!("https://i.ytimg.com/vi/{v}/mqdefault.jpg"));
    }
    if let Some(b) = thumb.and_then(|t| job::http_small(&t, 2 << 20)) { p.pic = std::panic::catch_unwind(|| picture(&b)).ok().flatten(); }
    p
}

/// Il codice del video dentro il link.
fn video(url: &str) -> Option<&str> {
    let at = ["?v=", "&v=", "youtu.be/", "/shorts/", "/live/", "/embed/"].iter().find_map(|k| url.find(k).map(|i| i + k.len()))?;
    let v = url.get(at..at + 11)?;
    v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_').then_some(v)
}

/// Titolo e canale dalla risposta del lettore.
fn details(j: &str) -> Option<(String, String)> {
    let j = &j[j.find("\"videoDetails\"")?..];
    Some((field(j, "title")?, field(j, "author").unwrap_or_default()))
}

const PLAYER: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trova_il_codice_del_video() {
        for u in ["https://youtu.be/KJmSahXa76A", "https://youtu.be/KJmSahXa76A?si=abc", "https://www.youtube.com/watch?v=KJmSahXa76A&t=3s", "https://m.youtube.com/watch?app=desktop&v=KJmSahXa76A", "https://www.youtube.com/shorts/KJmSahXa76A"] { assert_eq!(video(u), Some("KJmSahXa76A"), "{u}"); }
        for u in ["https://www.youtube.com/@SkySport", "https://youtu.be/corto", "https://youtu.be/KJmSahXa7\"A", "https://youtu.be/àèìòùàèìòùà"] { assert_eq!(video(u), None, "{u}"); }
    }

    #[test]
    fn legge_titolo_e_canale() {
        let j = r#"{"title":"no","videoDetails":{"videoId":"x","title":"Caressa e il \"bushido\"","keywords":["calcio"],"author":"Sky Sport"}}"#;
        assert_eq!(details(j), Some(("Caressa e il \"bushido\"".into(), "Sky Sport".into())));
        assert_eq!(details(r#"{"playabilityStatus":{"status":"ERROR"}}"#), None);
    }

    /// Il primo non si può mostrare fuori da YouTube, il secondo sì.
    #[test]
    #[ignore]
    fn titolo_vero() {
        for v in ["KJmSahXa76A", "dQw4w9WgXcQ"] {
            let p = look(&format!("https://youtu.be/{v}"));
            println!("{v}: {} | {} | copertina {:?}", p.title, p.author, p.pic.as_ref().map(|i| (i.w, i.h)));
            assert!(!p.title.is_empty() && !p.author.is_empty() && p.pic.is_some());
        }
    }
}
