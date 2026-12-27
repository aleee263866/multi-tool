//! PDF: unisci, dividi, alleggerisci. Tutto in locale, senza programmi esterni.
use crate::job::*;
use crate::win;
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

fn load(p: &Path) -> Result<Document, String> {
    let name = win::file_name(p);
    let d = Document::load(p).map_err(|e| {
        if format!("{e:?}").to_lowercase().contains("password") { format!("{name} è protetto da password.") } else { format!("{name} non è un PDF leggibile.") }
    })?;
    if d.is_encrypted() { return Err(format!("{name} è protetto da password.")); }
    if d.get_pages().is_empty() { return Err(format!("{name} non contiene pagine leggibili.")); }
    Ok(d)
}

fn save(d: &mut Document, out: &Path) -> Result<(), String> {
    d.compress();
    let r = d.save(out).map(|_| ()).map_err(|e| format!("Non riesco a salvare {}: {e}", win::file_name(out)));
    if r.is_err() { let _ = std::fs::remove_file(out); }
    r
}

fn dir(p: &Path) -> &Path { p.parent().unwrap_or(Path::new(".")) }

fn count(n: usize) -> String { format!("{n} {}", if n == 1 { "pagina" } else { "pagine" }) }

/// Copia le pagine scelte in un documento nuovo, portandosi dietro solo quello che usano.
struct Builder { doc: Document, kids: Vec<Object>, root: ObjectId }

impl Builder {
    fn new() -> Builder {
        let mut doc = Document::with_version("1.7");
        let root = doc.new_object_id();
        Builder { doc, kids: vec![], root }
    }

    fn add(&mut self, src: &Document, pages: &[ObjectId]) {
        let all: HashSet<ObjectId> = src.get_pages().into_values().collect();
        let mut map: HashMap<ObjectId, ObjectId> = HashMap::new();
        for p in pages { map.entry(*p).or_insert_with(|| self.doc.new_object_id()); }
        let mut todo: Vec<ObjectId> = vec![];
        let mut done: HashSet<ObjectId> = HashSet::new();
        for p in pages {
            // La stessa pagina ripetuta diventa una copia
            let new = if done.insert(*p) { map[p] } else { self.doc.new_object_id() };
            let Ok(d) = src.get_dictionary(*p) else { continue };
            let mut d = d.clone();
            // Alcune proprietà si ereditano dai nodi superiori: le scriviamo sulla pagina
            let mut up = d.get(b"Parent").and_then(Object::as_reference).ok();
            for _ in 0..64 {
                let Some(id) = up else { break };
                let Ok(node) = src.get_dictionary(id) else { break };
                for k in [&b"Resources"[..], b"MediaBox", b"CropBox", b"Rotate"] {
                    if !d.has(k) { if let Ok(v) = node.get(k) { d.set(k, v.clone()); } }
                }
                up = node.get(b"Parent").and_then(Object::as_reference).ok();
            }
            d.remove(b"Parent");
            d.remove(b"StructParents");
            d.remove(b"B");
            let mut o = Object::Dictionary(d);
            self.fix(&mut o, &all, &mut map, &mut todo);
            if let Object::Dictionary(d) = &mut o { d.set("Parent", self.root); }
            self.doc.objects.insert(new, o);
            self.kids.push(new.into());
        }
        while let Some(old) = todo.pop() {
            let mut o = src.objects.get(&old).cloned().unwrap_or(Object::Null);
            self.fix(&mut o, &all, &mut map, &mut todo);
            self.doc.objects.insert(map[&old], o);
        }
    }

    fn fix(&mut self, o: &mut Object, pages: &HashSet<ObjectId>, map: &mut HashMap<ObjectId, ObjectId>, todo: &mut Vec<ObjectId>) {
        match o {
            Object::Reference(id) => {
                if let Some(n) = map.get(id) { *id = *n; }
                // Un link verso una pagina rimasta fuori non deve trascinarsela dentro
                else if pages.contains(id) { *o = Object::Null; }
                else {
                    let n = self.doc.new_object_id();
                    map.insert(*id, n);
                    todo.push(*id);
                    *id = n;
                }
            }
            Object::Array(a) => for x in a { self.fix(x, pages, map, todo) },
            Object::Dictionary(d) => for (_, x) in d.iter_mut() { self.fix(x, pages, map, todo) },
            Object::Stream(s) => for (_, x) in s.dict.iter_mut() { self.fix(x, pages, map, todo) },
            _ => {}
        }
    }

    fn finish(mut self) -> Document {
        let n = self.kids.len() as i64;
        self.doc.objects.insert(self.root, dictionary! { "Type" => "Pages", "Kids" => self.kids, "Count" => n }.into());
        let cat = self.doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => self.root });
        self.doc.trailer.set("Root", cat);
        self.doc
    }
}

pub fn merge(job: &Job, files: Vec<PathBuf>) -> Res {
    let mut b = Builder::new();
    for (i, f) in files.iter().enumerate() {
        job.check()?;
        job.set(i as f32 / files.len() as f32, format!("Unisco {} di {}", i + 1, files.len()));
        let d = load(f)?;
        let pages: Vec<_> = d.get_pages().into_values().collect();
        b.add(&d, &pages);
    }
    job.set(-1.0, "Salvo...");
    let out = win::unique(dir(&files[0]), &format!("{}-unito", win::stem(&files[0])), "pdf");
    let n = b.kids.len();
    save(&mut b.finish(), &out)?;
    Ok((format!("Fatto: {} ({})", win::file_name(&out), count(n)), vec![out]))
}

/// Mette la password con AES a 256 bit, lo standard più recente dei PDF.
pub fn protect(job: &Job, files: Vec<PathBuf>, pw: &str) -> Res {
    use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
    use lopdf::{EncryptionState, EncryptionVersion, Permissions};
    let mut out = vec![];
    for (i, f) in files.iter().enumerate() {
        job.check()?;
        job.set(i as f32 / files.len() as f32, format!("Proteggo {}", win::file_name(f)));
        let mut d = load(f)?;
        d.trailer.remove(b"Encrypt");
        let mut id = [0u8; 16];
        win::random(&mut id);
        d.trailer.set("ID", vec![Object::string_literal(id.to_vec()), Object::string_literal(id.to_vec())]);
        // Chi non ha la password non apre; chi ce l'ha può fare tutto. Quella "del proprietario" è casuale
        let (mut key, owner) = ([0u8; 32], win::random_code(24));
        win::random(&mut key);
        let filter: std::sync::Arc<dyn CryptFilter> = std::sync::Arc::new(Aes256CryptFilter);
        let v = EncryptionVersion::V5 {
            encrypt_metadata: true, crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]), file_encryption_key: &key,
            stream_filter: b"StdCF".to_vec(), string_filter: b"StdCF".to_vec(), owner_password: &owner, user_password: pw, permissions: Permissions::all(),
        };
        let bad = |e: String| format!("Non riesco a proteggere {}: {e}", win::file_name(f));
        d.compress();
        d.version = "2.0".into();
        let st = EncryptionState::try_from(v).map_err(|e| bad(e.to_string()))?;
        d.encrypt(&st).map_err(|e| bad(e.to_string()))?;
        let o = win::unique(dir(f), &format!("{}-protetto", win::stem(f)), "pdf");
        if let Err(e) = d.save(&o) { let _ = std::fs::remove_file(&o); return Err(bad(e.to_string())); }
        out.push(o);
    }
    Ok((if out.len() == 1 { format!("Fatto: {}. Prova ad aprirlo prima di mandarlo.", win::file_name(&out[0])) } else { format!("Fatto: {} PDF protetti", out.len()) }, out))
}

pub fn unlock(job: &Job, files: Vec<PathBuf>, pw: &str) -> Res {
    let mut out = vec![];
    for (i, f) in files.iter().enumerate() {
        job.check()?;
        job.set(i as f32 / files.len() as f32, format!("Apro {}", win::file_name(f)));
        let name = win::file_name(f);
        let mut d = match Document::load(f) {
            Ok(d) if !d.is_encrypted() && !d.was_encrypted() => return Err(format!("{name} non ha nessuna password.")),
            Ok(d) if !d.is_encrypted() => d,
            _ => Document::load_with_password(f, pw).map_err(|e| if format!("{e:?}").to_lowercase().contains("password") { format!("La password di {name} non è questa.") } else { format!("{name} non è un PDF leggibile.") })?,
        };
        if d.is_encrypted() || d.get_pages().is_empty() { return Err(format!("La password di {name} non è questa.")); }
        d.trailer.remove(b"Encrypt");
        d.encryption_state = None;
        let o = win::unique(dir(f), &format!("{}-libero", win::stem(f)), "pdf");
        save(&mut d, &o)?;
        out.push(o);
    }
    Ok((if out.len() == 1 { format!("Fatto: {}", win::file_name(&out[0])) } else { format!("Fatto: {} PDF senza password", out.len()) }, out))
}

/// Una pagina A4 per immagine, dritta o sdraiata a seconda della foto.
pub fn from_images(job: &Job, files: Vec<PathBuf>) -> Res {
    let pics = crate::media::for_pdf(job, &files)?;
    job.set(-1.0, "Creo il PDF...");
    let mut b = Builder::new();
    for t in &pics {
        job.check()?;
        let data = std::fs::read(&t.0).map_err(|e| e.to_string())?;
        let mut d = zune_jpeg::JpegDecoder::new(zune_jpeg::zune_core::bytestream::ZCursor::new(&data[..]));
        d.decode_headers().map_err(|_| "Un'immagine non si legge.".to_string())?;
        let (w, h) = d.dimensions().ok_or("Un'immagine non si legge.")?;
        let img = b.doc.add_object(Stream::new(dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => w as i64, "Height" => h as i64,
            "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode",
        }, data).with_compression(false));
        let (pw, ph) = if w > h { (842.0f32, 595.0f32) } else { (595.0, 842.0) };
        let k = (pw / w as f32).min(ph / h as f32);
        let (iw, ih) = (w as f32 * k, h as f32 * k);
        let draw = format!("q {iw:.2} 0 0 {ih:.2} {:.2} {:.2} cm /I Do Q", (pw - iw) / 2.0, (ph - ih) / 2.0);
        let content = b.doc.add_object(Stream::new(dictionary! {}, draw.into_bytes()));
        let page = b.doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => b.root, "MediaBox" => vec![0.into(), 0.into(), pw.into(), ph.into()],
            "Resources" => dictionary! { "XObject" => dictionary! { "I" => img } }, "Contents" => content,
        });
        b.kids.push(page.into());
    }
    let out = win::unique(dir(&files[0]), &win::stem(&files[0]), "pdf");
    let n = b.kids.len();
    save(&mut b.finish(), &out)?;
    Ok((format!("Fatto: {} ({})", win::file_name(&out), count(n)), vec![out]))
}

/// "1-3, 7, 10-" -> [1,2,3,7,10,...]
pub fn parse_pages(s: &str, max: u32) -> Result<Vec<u32>, String> {
    let mut v = vec![];
    for t in s.split([',', ';', ' ']).map(str::trim).filter(|t| !t.is_empty()) {
        let bad = || format!("Non capisco \"{t}\". Scrivi per esempio 1-3, 7.");
        let (a, b) = match t.split_once('-') {
            Some((a, b)) => (if a.is_empty() { 1 } else { a.parse().map_err(|_| bad())? }, if b.is_empty() { max } else { b.parse().map_err(|_| bad())? }),
            None => { let n: u32 = t.parse().map_err(|_| bad())?; (n, n) }
        };
        if a == 0 || a > max || b == 0 || b > max { return Err(format!("Il PDF ha {max} pagine: \"{t}\" va oltre.")); }
        if a <= b { v.extend(a..=b) } else { v.extend((b..=a).rev()) }
    }
    Ok(v)
}

pub fn split(job: &Job, file: PathBuf, pages: &str) -> Res {
    job.set(-1.0, "Apro il PDF...");
    let d = load(&file)?;
    let all = d.get_pages();
    let want = parse_pages(&pages.replace(" - ", "-").replace("- ", "-").replace(" -", "-"), all.len() as u32)?;
    let ids: BTreeMap<u32, ObjectId> = all.values().enumerate().map(|(i, p)| (i as u32 + 1, *p)).collect();
    let stem = win::stem(&file);
    if !want.is_empty() {
        let mut b = Builder::new();
        b.add(&d, &want.iter().map(|n| ids[n]).collect::<Vec<_>>());
        let out = win::unique(dir(&file), &format!("{stem}-pagine"), "pdf");
        save(&mut b.finish(), &out)?;
        return Ok((format!("Fatto: {} ({})", win::file_name(&out), count(want.len())), vec![out]));
    }
    // Nessuna pagina indicata: un file per pagina, in una cartella sua
    let mut folder = dir(&file).join(format!("{stem}-pagine"));
    let mut n = 2;
    while folder.exists() { folder = dir(&file).join(format!("{stem}-pagine ({n})")); n += 1; }
    std::fs::create_dir(&folder).map_err(|e| format!("Non riesco a creare la cartella: {e}"))?;
    let digits = ids.len().to_string().len();
    let mut files = vec![];
    for (n, id) in &ids {
        job.check()?;
        job.set(*n as f32 / ids.len() as f32, format!("Pagina {n} di {}", ids.len()));
        let mut b = Builder::new();
        b.add(&d, &[*id]);
        let out = folder.join(format!("{stem}-{n:0digits$}.pdf"));
        save(&mut b.finish(), &out)?;
        files.push(out);
    }
    Ok((format!("Fatto: {} file nella cartella {}", files.len(), win::file_name(&folder)), files))
}

pub fn shrink(job: &Job, files: Vec<PathBuf>) -> Res {
    let (mut out, mut notes) = (vec![], vec![]);
    let (mut before, mut after) = (0, 0);
    for (i, f) in files.iter().enumerate() {
        let from = i as f32 / files.len() as f32;
        job.set(from, format!("Leggo {}", win::file_name(f)));
        let mut d = load(f)?;
        let masks: HashSet<ObjectId> = d.objects.values().filter_map(|o| o.as_stream().ok())
            .flat_map(|s| [&b"SMask"[..], b"Mask"].into_iter().filter_map(|k| s.dict.get(k).and_then(Object::as_reference).ok())).collect();
        let imgs: Vec<ObjectId> = d.objects.iter()
            .filter(|(id, o)| !masks.contains(id) && o.as_stream().is_ok_and(|s| s.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Image")))
            .map(|(id, _)| *id).collect();
        for (k, id) in imgs.iter().enumerate() {
            job.check()?;
            job.set(from + k as f32 / imgs.len() as f32 / files.len() as f32, format!("Alleggerisco le immagini: {} di {}", k + 1, imgs.len()));
            if let Some(new) = d.get_object(*id).and_then(Object::as_stream).ok().and_then(|s| smaller(&d, s)) {
                d.objects.insert(*id, Object::Stream(new));
            }
        }
        d.prune_objects();
        let o = win::unique(dir(f), &format!("{}-leggero", win::stem(f)), "pdf");
        save(&mut d, &o)?;
        let (a, b) = (crate::media::size(f), crate::media::size(&o));
        if b as f64 > a as f64 * 0.97 {
            let _ = std::fs::remove_file(&o);
            notes.push(format!("{} è già leggero.", win::file_name(f)));
        } else {
            before += a;
            after += b;
            out.push(o);
        }
    }
    let mut t = String::new();
    if !out.is_empty() {
        t = format!("Fatto: da {} a {} ({:.0}% in meno). ", win::size(before), win::size(after), (100.0 - after as f64 * 100.0 / before as f64).min(99.0));
    }
    t += &notes.join(" ");
    Ok((t.trim().into(), out))
}

/// Ricomprime un'immagine in JPEG; None se non conviene o se il formato è particolare.
fn smaller(doc: &Document, s: &Stream) -> Option<Stream> {
    let get = |k: &[u8]| s.dict.get(k).ok().and_then(|o| doc.dereference(o).ok()).map(|(_, o)| o);
    let int = |k: &[u8]| get(k).and_then(|o| o.as_i64().ok());
    let (w, h) = (int(b"Width")? as usize, int(b"Height")? as usize);
    if w * h < 40_000 || w * h > 120_000_000 || int(b"BitsPerComponent") != Some(8) { return None; }
    if matches!(get(b"Mask"), Some(Object::Array(_))) || get(b"Decode").is_some() { return None; }
    let comps = match get(b"ColorSpace")? {
        Object::Name(n) if n == b"DeviceRGB" => 3,
        Object::Name(n) if n == b"DeviceGray" => 1,
        Object::Array(a) => match a.first()?.as_name().ok()? {
            b"ICCBased" => {
                let (_, p) = doc.dereference(a.get(1)?).ok()?;
                match p.as_stream().ok()?.dict.get(b"N").ok()?.as_i64().ok()? { 3 => 3, 1 => 1, _ => return None }
            }
            b"CalRGB" => 3,
            b"CalGray" => 1,
            _ => return None,
        },
        _ => return None,
    };
    let filters: Vec<Vec<u8>> = match get(b"Filter") {
        Some(Object::Name(n)) => vec![n.clone()],
        Some(Object::Array(a)) => a.iter().filter_map(|x| x.as_name().ok().map(|n| n.to_vec())).collect(),
        _ => vec![],
    };
    let raw = match filters.as_slice() {
        [f] if f == b"DCTDecode" => {
            use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
            let cs = if comps == 3 { ColorSpace::RGB } else { ColorSpace::Luma };
            let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(&s.content[..]), DecoderOptions::default().jpeg_set_out_colorspace(cs));
            let px = d.decode().ok()?;
            if d.dimensions()? != (w, h) || d.input_colorspace()?.num_components() != comps { return None; }
            px
        }
        [] => s.content.clone(),
        f if f.iter().all(|f| f == b"FlateDecode" || f == b"LZWDecode") => s.decompressed_content().ok()?,
        _ => return None,
    };
    if raw.len() < w * h * comps { return None; }
    const SIDE: usize = 1700; // circa 150 dpi su un A4
    let k = (w.max(h) as f64 / SIDE as f64).max(1.0);
    let (nw, nh) = (((w as f64 / k).round() as usize).max(1), ((h as f64 / k).round() as usize).max(1));
    let px = if k > 1.0 { area(&raw, w, h, comps, nw, nh) } else { raw };
    let mut jpg = vec![];
    let ct = if comps == 3 { jpeg_encoder::ColorType::Rgb } else { jpeg_encoder::ColorType::Luma };
    jpeg_encoder::Encoder::new(&mut jpg, 62).encode(&px[..nw * nh * comps], nw as u16, nh as u16, ct).ok()?;
    if jpg.len() as f64 > s.content.len() as f64 * 0.9 { return None; }
    let mut dict: Dictionary = s.dict.clone();
    dict.set("Width", nw as i64);
    dict.set("Height", nh as i64);
    dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
    dict.remove(b"DecodeParms");
    Some(Stream::new(dict, jpg).with_compression(false))
}

/// Riduzione a media d'area, nitida e senza effetto scalettato.
fn area(p: &[u8], w: usize, h: usize, c: usize, nw: usize, nh: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(nw * nh * c);
    for y in 0..nh {
        let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
        for x in 0..nw {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
            let mut sum = [0u32; 3];
            for yy in y0..y1 {
                for q in p[(yy * w + x0) * c..(yy * w + x1) * c].chunks_exact(c) {
                    for (s, v) in sum.iter_mut().zip(q) { *s += *v as u32; }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            out.extend(sum[..c].iter().map(|s| ((s + n / 2) / n) as u8));
        }
    }
    out
}
