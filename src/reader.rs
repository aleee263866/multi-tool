//! Lettore di testo preciso: due piccole reti neurali (PP-OCRv6) fatte girare con ONNX Runtime.
//! La prima trova le righe, anche storte; la seconda legge ogni riga. Tutto sul PC, niente esce.
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;

type Ptr = *mut c_void;
type Status = *mut c_void;

/// Le funzioni di ONNX Runtime che servono, prese per posizione dalla sua tabella (stabile tra le versioni).
struct Ort { api: *const *const c_void, opts: Ptr, env: Ptr, mem: Ptr, alloc: Ptr }

macro_rules! call {
    ($o:expr, $n:expr, ($($t:ty),* $(,)?), $($a:expr),*) => {{
        let f: extern "system" fn($($t),*) -> Status = std::mem::transmute(*$o.api.add($n));
        $o.ok(f($($a),*))
    }};
}

impl Ort {
    /// `base` è la funzione OrtGetApiBase della libreria.
    unsafe fn new(base: *const c_void, threads: i32) -> Result<Ort, String> {
        #[repr(C)]
        struct Base { get: extern "system" fn(u32) -> *const *const c_void }
        let base: extern "system" fn() -> *const Base = std::mem::transmute(base);
        let api = ((*base()).get)(17);
        if api.is_null() { return Err("versione di ONNX Runtime troppo vecchia".into()); }
        let null = std::ptr::null_mut();
        let mut o = Ort { api, opts: null, env: null, mem: null, alloc: null };
        let (mut env, mut opts, mut mem, mut alloc) = (null, null, null, null);
        call!(o, 3, (i32, *const c_char, *mut Ptr), 4, c"mt".as_ptr(), &mut env)?;
        call!(o, 10, (*mut Ptr,), &mut opts)?;
        call!(o, 24, (Ptr, i32), opts, threads)?;
        call!(o, 23, (Ptr, i32), opts, 99)?;
        call!(o, 19, (Ptr,), opts)?;
        call!(o, 69, (i32, i32, *mut Ptr), 1, 0, &mut mem)?;
        call!(o, 78, (*mut Ptr,), &mut alloc)?;
        (o.env, o.opts, o.mem, o.alloc) = (env, opts, mem, alloc);
        Ok(o)
    }

    unsafe fn ok(&self, s: Status) -> Result<(), String> {
        if s.is_null() { return Ok(()); }
        let msg: extern "system" fn(Status) -> *const c_char = std::mem::transmute(*self.api.add(2));
        let t = CStr::from_ptr(msg(s)).to_string_lossy().into_owned();
        self.free(93, s);
        Err(t)
    }

    unsafe fn free(&self, n: usize, p: Ptr) {
        let f: extern "system" fn(Ptr) = std::mem::transmute(*self.api.add(n));
        f(p);
    }

    unsafe fn load(&self, model: &Path) -> Result<Ptr, String> {
        #[cfg(windows)]
        let p = crate::win::wide(model);
        #[cfg(not(windows))]
        let p = CString::new(model.to_string_lossy().as_bytes()).unwrap();
        let mut s = std::ptr::null_mut();
        call!(self, 7, (Ptr, *const c_void, Ptr, *mut Ptr), self.env, p.as_ptr() as *const c_void, self.opts, &mut s)?;
        Ok(s)
    }

    /// Una voce scritta dagli autori dentro il modello.
    unsafe fn meta(&self, session: Ptr, key: &str) -> Result<String, String> {
        let (mut m, mut v) = (std::ptr::null_mut(), std::ptr::null_mut::<c_char>());
        let key = CString::new(key).unwrap();
        call!(self, 111, (Ptr, *mut Ptr), session, &mut m)?;
        call!(self, 116, (Ptr, Ptr, *const c_char, *mut *mut c_char), m, self.alloc, key.as_ptr(), &mut v)?;
        if v.is_null() { return Err("modello senza alfabeto".into()); }
        Ok(CStr::from_ptr(v).to_string_lossy().into_owned())
    }

    /// Fa girare il modello su un'immagine 3 x h x w e passa a `f` forma e numeri del risultato.
    unsafe fn run<T>(&self, session: Ptr, data: &mut [f32], h: usize, w: usize, f: impl FnOnce(&[i64], &[f32]) -> T) -> Result<T, String> {
        let shape = [1i64, 3, h as i64, w as i64];
        let (mut x, mut y, mut info) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        call!(self, 49, (Ptr, Ptr, usize, *const i64, usize, i32, *mut Ptr), self.mem, data.as_mut_ptr() as Ptr, data.len() * 4, shape.as_ptr(), 4, 1, &mut x)?;
        let (a, b) = (c"x".as_ptr(), c"fetch_name_0".as_ptr());
        let r = call!(self, 9, (Ptr, Ptr, *const *const c_char, *const Ptr, usize, *const *const c_char, usize, *mut Ptr), session, std::ptr::null_mut(), &a, &x, 1, &b, 1, &mut y);
        self.free(96, x);
        r?;
        let (mut n, mut p) = (0usize, std::ptr::null_mut::<f32>());
        call!(self, 65, (Ptr, *mut Ptr), y, &mut info)?;
        call!(self, 61, (Ptr, *mut usize), info, &mut n)?;
        let mut dims = vec![0i64; n];
        call!(self, 62, (Ptr, *mut i64, usize), info, dims.as_mut_ptr(), n)?;
        self.free(99, info);
        call!(self, 51, (Ptr, *mut *mut f32), y, &mut p)?;
        let len = dims.iter().product::<i64>().max(0) as usize;
        let out = f(&dims, std::slice::from_raw_parts(p, len));
        self.free(96, y);
        Ok(out)
    }
}

type V = (f32, f32);
fn sub(a: V, b: V) -> V { (a.0 - b.0, a.1 - b.1) }
fn len(a: V) -> f32 { a.0.hypot(a.1) }

/// Immagine a tre canali, righe dall'alto in basso.
pub struct Pic { pub w: usize, pub h: usize, pub px: Vec<[f32; 3]> }

impl Pic {
    /// Da BGRA. La trasparenza diventa sfondo bianco.
    pub fn new(px: &[u8], w: usize, h: usize) -> Pic {
        let px = px.chunks_exact(4).take(w * h).map(|p| {
            let a = p[3] as f32 / 255.0;
            [0, 1, 2].map(|c| p[c] as f32 * a + 255.0 * (1.0 - a))
        }).collect();
        Pic { w, h, px }
    }

    #[inline]
    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let (x, y) = (x.clamp(0.0, (self.w - 1) as f32), y.clamp(0.0, (self.h - 1) as f32));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let (a, b, c, d) = (self.px[y0 * self.w + x0], self.px[y0 * self.w + x1], self.px[y1 * self.w + x0], self.px[y1 * self.w + x1]);
        [0, 1, 2].map(|i| (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + d[i] * tx) * ty)
    }

    fn half(&self) -> Pic {
        let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let q = |i: usize, j: usize| self.px[(y * 2 + j).min(self.h - 1) * self.w + (x * 2 + i).min(self.w - 1)];
                let (a, b, c, d) = (q(0, 0), q(1, 0), q(0, 1), q(1, 1));
                px.push([0, 1, 2].map(|i| (a[i] + b[i] + c[i] + d[i]) / 4.0));
            }
        }
        Pic { w, h, px }
    }

    /// Girata di `n` quarti in senso orario.
    fn turned(&self, n: usize) -> Pic {
        let (w, h) = if n % 2 == 1 { (self.h, self.w) } else { (self.w, self.h) };
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (a, b) = match n { 1 => (y, self.h - 1 - x), 2 => (self.w - 1 - x, self.h - 1 - y), _ => (self.w - 1 - y, x) };
                px.push(self.px[b * self.w + a]);
            }
        }
        Pic { w, h, px }
    }

    /// Margine attorno, del colore dei bordi: le righe attaccate al taglio si leggono male.
    fn pad(&self, m: usize) -> Pic {
        let mut edge: Vec<[f32; 3]> = (0..self.w).flat_map(|x| [self.px[x], self.px[(self.h - 1) * self.w + x]]).chain((0..self.h).flat_map(|y| [self.px[y * self.w], self.px[y * self.w + self.w - 1]])).collect();
        let k = edge.len() / 2;
        edge.sort_by(|a, b| a.iter().sum::<f32>().total_cmp(&b.iter().sum()));
        let c = edge[k];
        let (w, h) = (self.w + 2 * m, self.h + 2 * m);
        let mut px = vec![c; w * h];
        for y in 0..self.h { px[(y + m) * w + m..][..self.w].copy_from_slice(&self.px[y * self.w..][..self.w]); }
        Pic { w, h, px }
    }

    /// Numeri tra -1 e 1, un canale dopo l'altro, come li vogliono le reti.
    fn plane(w: usize, h: usize, full: usize, get: impl Fn(usize, usize) -> [f32; 3]) -> Vec<f32> {
        let mut o = vec![0.0; 3 * h * full];
        for y in 0..h {
            for x in 0..w {
                let p = get(x, y);
                for c in 0..3 { o[(c * h + y) * full + x] = p[c] / 127.5 - 1.0; }
            }
        }
        o
    }
}

/// Riga trovata: angoli in alto a sinistra, alto a destra, basso a destra, basso a sinistra.
type Quad = [V; 4];

struct Line { l: f32, t: f32, r: f32, b: f32, text: String }

pub struct Reader { ort: Ort, det: Ptr, rec: Ptr, chars: Vec<String>, latin: Vec<bool> }

/// Segni identici a lettere latine: in un testo italiano sono sempre la lettera latina.
fn twin(c: char) -> char {
    const G: &str = "ΑΒΕΖΗΙΚΜΝΟΡΤΥΧοντѕіјаеорсухАВЕКМНОРСТХ‐‑‒：；，！？（）［］％＋－＝／＜＞";
    const L: &str = "ABEZHIKMNOPTYXovtsijaeopcyxABEKMHOPCTX---:;,!?()[]%+-=/<>";
    G.chars().zip(L.chars()).find(|p| p.0 == c).map_or(c, |p| p.1)
}

/// Alfabeto di casa: latino con accenti, greco, simboli matematici, punteggiatura, valute.
fn ours(c: char) -> bool {
    matches!(c as u32, 0x20..=0x7E | 0xA1..=0x17F | 0x370..=0x3FF | 0x2010..=0x2044 | 0x2070..=0x209F | 0x20A0..=0x20BF | 0x2100..=0x214F | 0x2150..=0x218B | 0x2190..=0x22FF | 0x25A0..=0x25FF | 0x2713 | 0x2717)
}

impl Reader {
    /// # Safety
    /// `base` dev'essere OrtGetApiBase di una libreria ONNX Runtime che resta caricata.
    pub unsafe fn new(base: *const c_void, dir: &Path) -> Result<Reader, String> {
        let n = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4);
        let ort = Ort::new(base, n as i32)?;
        let det = ort.load(&dir.join("righe.onnx"))?;
        let rec = ort.load(&dir.join("lettere.onnx"))?;
        // Il posto 0 vuol dire "niente", l'ultimo è lo spazio
        let chars: Vec<String> = std::iter::once(String::new()).chain(ort.meta(rec, "character")?.split('\n').map(str::to_string)).chain([" ".to_string()]).collect();
        let latin = chars.iter().map(|c| c.chars().all(ours)).collect();
        Ok(Reader { ort, det, rec, chars, latin })
    }

    pub fn read(&self, px: &[u8], w: usize, h: usize) -> Result<String, String> {
        if w < 3 || h < 3 || px.len() < w * h * 4 { return Ok(String::new()); }
        let mut p = Pic::new(px, w, h);
        while p.w.max(p.h) > 4200 { p = p.half(); }
        let mut p = p.pad(24);
        let mut quads = self.find(&p)?;
        // Foto girata: le righe risultano in piedi. Si prova da tutte e due le parti e si tiene quella che si legge
        let up = quads.iter().filter(|q| len(sub(q[3], q[0])) >= len(sub(q[1], q[0])) * 1.5).count();
        if quads.len() >= 2 && up * 5 > quads.len() * 3 {
            let (a, b) = (p.turned(1), p.turned(3));
            let (qa, qb) = (self.find(&a)?, self.find(&b)?);
            (p, quads) = if self.taste(&a, &qa)? >= self.taste(&b, &qb)? { (a, qa) } else { (b, qb) };
        } else if quads.len() >= 2 {
            // Capovolta certe parole sembrano leggersi lo stesso: nel dubbio si confrontano i due versi
            let now = self.taste(&p, &quads)?;
            if now < 0.9 {
                let a = p.turned(2);
                let qa = self.find(&a)?;
                if self.taste(&a, &qa)? > now.max(0.85) { (p, quads) = (a, qa); }
            }
        }
        let k = slope(&quads);
        let mut lines = vec![];
        for q in quads {
            let (text, sure) = self.line(&p, &q)?;
            if sure < 0.5 || text.trim().is_empty() { continue; }
            let q = q.map(|v| level(v, k));
            let xs = q.map(|v| v.0);
            let ys = q.map(|v| v.1);
            let min = |v: &[f32; 4]| v.iter().copied().fold(f32::MAX, f32::min);
            let max = |v: &[f32; 4]| v.iter().copied().fold(f32::MIN, f32::max);
            lines.push(Line { l: min(&xs), r: max(&xs), t: min(&ys), b: max(&ys), text });
        }
        Ok(compose(lines))
    }

    /// Quanto si legge bene, assaggiando le tre righe più lunghe.
    fn taste(&self, p: &Pic, q: &[Quad]) -> Result<f32, String> {
        let mut q: Vec<&Quad> = q.iter().collect();
        q.sort_by(|a, b| len(sub(b[1], b[0])).total_cmp(&len(sub(a[1], a[0]))));
        let n = q.len().min(3);
        let mut s = 0.0;
        for q in &q[..n] { s += self.line(p, q)?.1; }
        Ok(s / n.max(1) as f32)
    }

    /// Dove sono le righe di testo.
    fn find(&self, p: &Pic) -> Result<Vec<Quad>, String> {
        // Testo piccolo: ingrandito. Immagini enormi: ridotte.
        let (a, b) = (p.w.min(p.h) as f32, p.w.max(p.h) as f32);
        let k = (736.0 / a).max(1.0).min(2.5).min(2000.0 / b);
        let side = |v: usize| (((v as f32 * k) / 32.0).round().max(1.0) * 32.0) as usize;
        let (w, h) = (side(p.w), side(p.h));
        let mut small = None;
        if k < 0.6 { small = Some(p.half()); }
        let src = small.as_ref().unwrap_or(p);
        let (sx, sy) = (src.w as f32 / w as f32, src.h as f32 / h as f32);
        let mut x = Pic::plane(w, h, w, |x, y| src.at((x as f32 + 0.5) * sx - 0.5, (y as f32 + 0.5) * sy - 0.5));
        let (rx, ry) = (p.w as f32 / w as f32, p.h as f32 / h as f32);
        unsafe {
            self.ort.run(self.det, &mut x, h, w, |_, m| {
                let mut quads = blobs(m, w, h);
                for q in &mut quads { for v in q { *v = ((v.0 * rx).clamp(0.0, p.w as f32), (v.1 * ry).clamp(0.0, p.h as f32)); } }
                quads
            })
        }
    }

    /// Legge una riga raddrizzandola. Ritorna testo e sicurezza media.
    fn line(&self, p: &Pic, q: &Quad) -> Result<(String, f32), String> {
        let (mut o, mut u, mut v) = (q[0], sub(q[1], q[0]), sub(q[3], q[0]));
        // Scritta in verticale: si gira
        if len(v) >= len(u) * 1.5 { o = q[1]; (u, v) = (v, sub(q[0], q[1])); }
        let (lw, lh) = (len(u).max(1.0), len(v).max(1.0));
        const H: usize = 48;
        let w = ((H as f32 * lw / lh).ceil() as usize).clamp(8, 6000);
        let full = w.max(320);
        // Riga molto alta: prima si riduce, o i tratti sottili sparirebbero
        let mut k = 1.0;
        let mut small: Option<Pic> = None;
        while lh * k > 110.0 { small = Some(small.as_ref().unwrap_or(p).half()); k /= 2.0; }
        let src = small.as_ref().unwrap_or(p);
        let mut x = Pic::plane(w, H, full, |x, y| {
            let (a, b) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / H as f32);
            src.at((o.0 + u.0 * a + v.0 * b) * k - 0.5, (o.1 + u.1 * a + v.1 * b) * k - 0.5)
        });
        // Il margine a destra è grigio neutro, come nell'addestramento
        if full > w { for c in 0..3 { for y in 0..H { x[(c * H + y) * full + w..(c * H + y) * full + full].fill(0.0); } } }
        unsafe {
            self.ort.run(self.rec, &mut x, H, full, |d, m| {
                let n = d.last().copied().unwrap_or(1).max(1) as usize;
                let read = |only: bool| {
                    let (mut t, mut last, mut sum, mut cnt) = (String::new(), 0usize, 0.0, 0);
                    // Quanto la rete ha creduto a uno spazio dall'ultima lettera in qua
                    let mut gap = 0f32;
                    for row in m.chunks_exact(n) {
                        let mut best = 0;
                        for (i, &s) in row.iter().enumerate() { if s > row[best] && (!only || self.latin.get(i) == Some(&true)) { best = i; } }
                        if best == 0 { gap = gap.max(row[n - 1]); } else {
                            if best != n - 1 && best != last && gap > 0.1 && missed(&t, &self.chars[best.min(self.chars.len() - 1)]) { t.push(' '); }
                            gap = 0.0;
                        }
                        if best != 0 && best != last { t.push_str(self.chars.get(best).map_or("", |s| s)); sum += row[best]; cnt += 1; }
                        last = best;
                    }
                    (t, if cnt == 0 { 0.0 } else { sum / cnt as f32 })
                };
                let any = read(false);
                // Testo in un altro alfabeto davvero, non qualche segno confuso
                let far = any.0.chars().filter(|c| !ours(*c)).count();
                if far * 3 > any.0.chars().count() && any.1 > 0.8 { return any; }
                let (t, s) = if far > 0 { read(true) } else { any };
                (t.chars().map(twin).collect(), s)
            })
        }
    }
}

/// Gli spazi stretti la rete li vede ma spesso ci crede poco. Dentro i numeri (24,90) restano fuori.
fn missed(before: &str, next: &str) -> bool {
    let Some(p) = before.chars().last() else { return false };
    p != ' ' && !(matches!(p, ',' | '.' | ':') && next.starts_with(|c: char| c.is_ascii_digit()))
}

/// Quanto pende il foglio: la pendenza di mezzo tra quelle delle righe abbastanza lunghe.
fn slope(q: &[Quad]) -> f32 {
    let mut k: Vec<f32> = q.iter().filter(|q| len(sub(q[1], q[0])) > 3.0 * len(sub(q[3], q[0]))).map(|q| {
        let (a, b) = (sub(q[1], q[0]), sub(q[2], q[3]));
        (a.1 + b.1) / (a.0 + b.0).max(1.0)
    }).collect();
    k.sort_by(f32::total_cmp);
    k.get(k.len() / 2).copied().unwrap_or(0.0)
}

/// Il punto come se il foglio fosse dritto: così prodotto e prezzo tornano sulla stessa riga.
fn level(v: V, k: f32) -> V {
    let c = 1.0 / (1.0 + k * k).sqrt();
    ((v.0 + v.1 * k) * c, (v.1 - v.0 * k) * c)
}

/// Le macchie della mappa diventano rettangoli, anche inclinati.
fn blobs(m: &[f32], w: usize, h: usize) -> Vec<Quad> {
    let on = |x: usize, y: usize| m[y * w + x] > 0.3;
    // Un pixel di dilatazione: unisce le lettere staccate per un soffio
    let mut mask = vec![false; w * h];
    for y in 0..h { for x in 0..w { mask[y * w + x] = on(x, y) || (x > 0 && on(x - 1, y)) || (y > 0 && on(x, y - 1)) || (x > 0 && y > 0 && on(x - 1, y - 1)); } }
    let mut out = vec![];
    let mut todo = vec![];
    for s in 0..w * h {
        if !mask[s] { continue; }
        mask[s] = false;
        todo.push(s);
        let mut rows: std::collections::BTreeMap<usize, (usize, usize)> = Default::default();
        while let Some(i) = todo.pop() {
            let (x, y) = (i % w, i / w);
            let e = rows.entry(y).or_insert((x, x));
            *e = (e.0.min(x), e.1.max(x));
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = ny * w + nx;
                    if mask[j] { mask[j] = false; todo.push(j); }
                }
            }
        }
        let pts: Vec<V> = rows.iter().flat_map(|(&y, &(a, b))| [(a as f32, y as f32), (b as f32, y as f32)]).collect();
        let Some((o, u, v, lu, lv)) = tight(&pts) else { continue };
        if lu.min(lv) < 3.0 { continue; }
        if inside(m, w, h, o, u, v, lu, lv) < 0.5 { continue; }
        // La rete segna il cuore della riga: si allarga quanto serve a prendere le lettere intere
        let g = lu * lv * 1.6 / (2.0 * (lu + lv));
        let p = |a: f32, b: f32| (o.0 + u.0 * a + v.0 * b, o.1 + u.1 * a + v.1 * b);
        let mut c = [p(-g, -g), p(lu + g, -g), p(lu + g, lv + g), p(-g, lv + g)];
        if lu.min(lv) + 2.0 * g < 5.0 { continue; }
        c.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (tl, bl) = if c[1].1 > c[0].1 { (c[0], c[1]) } else { (c[1], c[0]) };
        let (tr, br) = if c[3].1 > c[2].1 { (c[2], c[3]) } else { (c[3], c[2]) };
        out.push([tl, tr, br, bl]);
        if out.len() >= 1000 { break; }
    }
    out
}

/// Media della mappa dentro il rettangolo.
#[allow(clippy::too_many_arguments)]
fn inside(m: &[f32], w: usize, h: usize, o: V, u: V, v: V, lu: f32, lv: f32) -> f32 {
    let (mut s, mut n) = (0.0, 0);
    for b in 0..=lv as usize {
        for a in 0..=lu as usize {
            let (x, y) = (o.0 + u.0 * a as f32 + v.0 * b as f32, o.1 + u.1 * a as f32 + v.1 * b as f32);
            let (x, y) = (x.round(), y.round());
            if x >= 0.0 && y >= 0.0 && (x as usize) < w && (y as usize) < h { s += m[y as usize * w + x as usize]; n += 1; }
        }
    }
    s / n.max(1) as f32
}

/// Il rettangolo più piccolo che contiene i punti: angolo, due direzioni e lunghezze.
fn tight(p: &[V]) -> Option<(V, V, V, f32, f32)> {
    let mut p = p.to_vec();
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    p.dedup();
    if p.len() < 3 { return None; }
    let turn = |a: V, b: V, c: V| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let half = |it: &mut dyn Iterator<Item = &V>| {
        let mut h: Vec<V> = vec![];
        for &q in it { while h.len() >= 2 && turn(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 { h.pop(); } h.push(q); }
        h.pop();
        h
    };
    let mut hull = half(&mut p.iter());
    hull.extend(half(&mut p.iter().rev()));
    let mut best: Option<(f32, V, V, V, f32, f32)> = None;
    for i in 0..hull.len() {
        let e = sub(hull[(i + 1) % hull.len()], hull[i]);
        let l = len(e);
        if l == 0.0 { continue; }
        let u = (e.0 / l, e.1 / l);
        let v = (-u.1, u.0);
        let (mut a0, mut a1, mut b0, mut b1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for q in &hull {
            let (a, b) = (q.0 * u.0 + q.1 * u.1, q.0 * v.0 + q.1 * v.1);
            (a0, a1, b0, b1) = (a0.min(a), a1.max(a), b0.min(b), b1.max(b));
        }
        let area = (a1 - a0) * (b1 - b0);
        if best.is_none_or(|x| area < x.0) { best = Some((area, (u.0 * a0 + v.0 * b0, u.1 * a0 + v.1 * b0), u, v, a1 - a0, b1 - b0)); }
    }
    best.map(|b| (b.1, b.2, b.3, b.4, b.5))
}

/// Rimette le righe nell'ordine in cui si leggono: colonne, poi dall'alto in basso, pezzi della stessa riga insieme.
fn compose(lines: Vec<Line>) -> String {
    if lines.is_empty() { return String::new(); }
    let mut hs: Vec<f32> = lines.iter().map(|l| l.b - l.t).collect();
    hs.sort_by(f32::total_cmp);
    let mid = hs[hs.len() / 2];
    let mut out: Vec<(f32, String)> = vec![];
    split(lines, mid, &mut out);
    // Codice: l'indentazione conta e va tenuta
    let code = out.iter().filter(|(_, t)| t.ends_with([':', '{', '}', ';', ')']) || t.contains("==") || t.contains(" = ") || t.contains("()")).count();
    let left = out.iter().map(|l| l.0).fold(f32::MAX, f32::min);
    let keep = out.len() > 2 && code * 2 > out.len();
    let cell = mid * 0.42;
    out.iter().map(|(x, t)| if keep { format!("{}{t}", " ".repeat((((x - left) / cell / 4.0).round() * 4.0) as usize)) } else { t.clone() }).collect::<Vec<_>>().join("\n")
}

fn split(mut lines: Vec<Line>, mid: f32, out: &mut Vec<(f32, String)>) {
    // Un corridoio vuoto da cima a fondo con paragrafi da tutte e due le parti: sono due colonne
    if lines.len() >= 6 {
        lines.sort_by(|a, b| a.l.total_cmp(&b.l));
        let mut right = lines[0].r;
        for i in 1..lines.len() {
            if lines[i].l - right > mid * 0.8 && i >= 3 && lines.len() - i >= 3 {
                let wide = |s: &[Line]| s.iter().filter(|l| l.r - l.l > mid * 7.0).count() * 2 >= s.len();
                if wide(&lines[..i]) && wide(&lines[i..]) {
                    let rest = lines.split_off(i);
                    split(lines, mid, out);
                    split(rest, mid, out);
                    return;
                }
            }
            right = right.max(lines[i].r);
        }
    }
    lines.sort_by(|a, b| (a.t + a.b).total_cmp(&(b.t + b.b)));
    let mut rows: Vec<Vec<Line>> = vec![];
    for l in lines {
        let c = (l.t + l.b) / 2.0;
        let same = rows.last().is_some_and(|r| r.iter().all(|x| x.r <= l.l + mid * 0.5 || x.l >= l.r - mid * 0.5) && r.iter().any(|x| { let m = (x.t + x.b) / 2.0; (c - m).abs() < (x.b - x.t).min(l.b - l.t) * 0.5 }));
        if same { rows.last_mut().unwrap().push(l); } else { rows.push(vec![l]); }
    }
    for mut r in rows {
        r.sort_by(|a, b| a.l.total_cmp(&b.l));
        out.push((r[0].l, r.iter().map(|l| l.text.trim()).collect::<Vec<_>>().join(" ")));
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    /// Uno scontrino inclinato: tre prodotti a sinistra, i prezzi lontani a destra.
    #[test]
    fn scontrino_storto() {
        for k in [-0.18f32, -0.09, 0.0, 0.09, 0.18] {
            let c = 1.0 / (1.0 + k * k).sqrt();
            let put = |x: f32, y: f32| ((x - y * k) * c, (y + x * k) * c);
            let mut quads: Vec<Quad> = vec![];
            for i in 0..3 {
                let y = i as f32 * 60.0;
                for (l, r) in [(0.0, 200.0), (500.0, 600.0)] { quads.push([put(l, y), put(r, y), put(r, y + 28.0), put(l, y + 28.0)]); }
            }
            let k = slope(&quads);
            let lines = quads.iter().zip(["caffè", "1,10", "tè", "1,50", "acqua", "0,90"]).map(|(q, t)| {
                let q = q.map(|v| level(v, k));
                Line { l: q[0].0, t: q[0].1, r: q[2].0, b: q[2].1, text: t.into() }
            }).collect();
            assert_eq!(compose(lines), "caffè 1,10\ntè 1,50\nacqua 0,90");
        }
    }

    #[test]
    fn spazi_stretti() {
        assert!(missed("M350", "1") && missed("Domande?", "S"));
        assert!(!missed("24,", "9") && !missed("08:", "4") && !missed("", "a") && !missed("a ", "b"));
    }
}
