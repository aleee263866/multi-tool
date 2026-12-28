//! Disegno delle forme direttamente nella memoria della finestra: bordi morbidi, nessuna libreria grafica.
//! Un fotogramma intero costa pochissimo, così tutto segue il mouse.
use crate::icons::P;
use std::collections::HashMap;

pub type Color = u32; // 0xRRGGBB

pub struct Paint {
    bits: *mut u32,
    w: i32,
    h: i32,
    /// Zona dove si può disegnare: sinistra, alto, destra, basso
    clip: [i32; 4],
    /// Quanto si vede quello che si disegna: 256 pieno, meno mentre compare o sparisce
    pub fade: u32,
    /// Icone già calcolate: quanto è coperto ogni pixel, da 0 a 256
    icons: HashMap<(usize, u32), (i32, Box<[u16]>)>,
}

/// `a` coperto da `c` per `k` parti su 256.
#[inline(always)]
fn over(a: u32, c: u32, k: u32) -> u32 {
    let n = 256 - k;
    (((a & 0xFF00FF) * n + (c & 0xFF00FF) * k) >> 8 & 0xFF00FF) | (((a & 0x00FF00) * n + (c & 0x00FF00) * k) >> 8 & 0x00FF00)
}

/// Porta una riga di pixel verso `to` per `k` parti su 256. `to` è lunga uguale, oppure quattro pixel che si ripetono.
fn lay(row: &mut [u32], to: &[u32], k: u32) {
    let one = to.len() < row.len();
    let mut i = 0;
    // Quattro pixel alla volta: sfumare una finestra intera deve costare quasi niente
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use std::arch::x86_64::*;
        // SAFETY: SSE2 c'è su ogni processore a 64 bit, e si leggono e scrivono solo gruppi interi di quattro
        let (z, n, k) = (_mm_setzero_si128(), _mm_set1_epi16(256 - k as i16), _mm_set1_epi16(k as i16));
        while i + 4 <= row.len() {
            let p = row.as_mut_ptr().add(i) as *mut __m128i;
            let (a, b) = (_mm_loadu_si128(p), _mm_loadu_si128(to.as_ptr().add(if one { 0 } else { i }) as *const __m128i));
            let half = |a, b| _mm_srli_epi16(_mm_add_epi16(_mm_mullo_epi16(a, n), _mm_mullo_epi16(b, k)), 8);
            _mm_storeu_si128(p, _mm_packus_epi16(half(_mm_unpacklo_epi8(a, z), _mm_unpacklo_epi8(b, z)), half(_mm_unpackhi_epi8(a, z), _mm_unpackhi_epi8(b, z))));
            i += 4;
        }
    }
    for i in i..row.len() { row[i] = over(row[i], to[if one { i & 3 } else { i }], k); }
}

fn parts(v: f32) -> u32 { (v.clamp(0.0, 1.0) * 256.0 + 0.5) as u32 }

/// Un'immagine con la trasparenza: 0xAARRGGBB, colori già moltiplicati per l'opacità.
#[derive(Default)]
pub struct Sprite { pub w: i32, pub h: i32, pub px: Vec<u32> }

impl Sprite {
    /// `p` per `k` parti su 256.
    #[inline(always)]
    pub fn thin(p: u32, k: u32) -> u32 { ((p >> 8 & 0xFF00FF) * k & 0xFF00FF00) | ((p & 0xFF00FF) * k >> 8 & 0xFF00FF) }

    /// La stessa immagine larga `w`: ogni pixel nuovo è la media di quelli che copre.
    pub fn fit(self, w: i32) -> Sprite {
        if w < 1 || w == self.w { return self; }
        let k = self.w as f32 / w as f32;
        let h = ((self.h as f32 / k).round() as i32).max(1);
        let n = k.ceil().max(2.0) as i32;
        let mut px = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u32; 4];
                for j in 0..n {
                    for i in 0..n {
                        let at = |v: i32, m: i32| ((v as f32 + (m as f32 + 0.5) / n as f32) * k - 0.5) * 256.0;
                        let c = self.at(at(x, i) as i32, at(y, j) as i32);
                        for (b, s) in sum.iter_mut().enumerate() { *s += c >> (b * 8) & 255; }
                    }
                }
                let n = (n * n) as u32;
                px.push(sum.iter().enumerate().fold(0, |p, (b, s)| p | ((s + n / 2) / n) << (b * 8)));
            }
        }
        Sprite { w, h, px }
    }

    /// Il colore in un punto, in 256esimi di pixel, mescolando i quattro vicini. Fuori è trasparente.
    #[inline]
    fn at(&self, x: i32, y: i32) -> u32 {
        let (i, j, fx, fy) = (x >> 8, y >> 8, (x & 255) as u32, (y & 255) as u32);
        let g = |i: i32, j: i32| if i < 0 || j < 0 || i >= self.w || j >= self.h { 0 } else { self.px[(j * self.w + i) as usize] };
        let (a, b, c, d) = (g(i, j), g(i + 1, j), g(i, j + 1), g(i + 1, j + 1));
        if a == b && a == c && a == d { return a; }
        let two = |a, b, k| Sprite::thin(a, 256 - k) + Sprite::thin(b, k);
        two(two(a, b, fx), two(c, d, fx), fy)
    }
}

impl Paint {
    /// Rimette dei pixel così come sono, grandi quanto il riquadro.
    pub fn patch(&mut self, [l, t, r, b]: [i32; 4], px: &[u32]) {
        let w = (r - l) as usize;
        if w == 0 || l < 0 || r > self.w || px.len() != w * (b - t) as usize { return; }
        for (y, from) in (t..b).zip(px.chunks_exact(w)) { let q = self.row(y, l, r); if q.len() == w { q.copy_from_slice(from); } }
    }

    /// Un'immagine girata di `turn` radianti attorno al suo punto `pin`, che finisce in `at`. `size` negativo la specchia.
    pub fn sprite(&mut self, q: &Sprite, at: (f32, f32), pin: (f32, f32), turn: f32, size: (f32, f32), alpha: u32) {
        let (sin, cos) = turn.sin_cos();
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (x, y) in [(0, 0), (q.w, 0), (0, q.h), (q.w, q.h)] {
            let (x, y) = ((x as f32 - pin.0) * size.0, (y as f32 - pin.1) * size.1);
            let (x, y) = (at.0 + x * cos - y * sin, at.1 + x * sin + y * cos);
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
        let (l, r) = ((b[0].floor() as i32 - 1).max(self.clip[0]), (b[2].ceil() as i32 + 1).min(self.clip[2]));
        // Di quanto ci si sposta nell'immagine a ogni pixel verso destra
        let (ux, uy) = ((cos / size.0 * 256.0), (-sin / size.1 * 256.0));
        for y in (b[1].floor() as i32 - 1).max(self.clip[1])..(b[3].ceil() as i32 + 1).min(self.clip[3]) {
            let (dx, dy) = (l as f32 + 0.5 - at.0, y as f32 + 0.5 - at.1);
            let (x0, y0) = (((dx * cos + dy * sin) / size.0 + pin.0 - 0.5) * 256.0, ((dy * cos - dx * sin) / size.1 + pin.1 - 0.5) * 256.0);
            for (i, p) in self.row(y, l, r).iter_mut().enumerate() {
                let mut c = q.at((x0 + ux * i as f32).floor() as i32, (y0 + uy * i as f32).floor() as i32);
                if c == 0 { continue; }
                if alpha < 256 { c = Sprite::thin(c, alpha); }
                let a = c >> 24;
                *p = if a == 255 { c & 0xFFFFFF } else { (c & 0xFFFFFF) + Sprite::thin(*p & 0xFFFFFF, 256 - a - (a >> 7)) };
            }
        }
    }

    pub fn new() -> Paint { Paint { bits: std::ptr::null_mut(), w: 0, h: 0, clip: [0; 4], fade: 256, icons: HashMap::new() } }

    /// `bits` deve restare valido, e grande w per h, finché non si chiama di nuovo.
    pub fn target(&mut self, bits: *mut u32, w: i32, h: i32) { (self.bits, self.w, self.h) = (bits, w, h); self.clip(None); }

    pub fn clip(&mut self, a: Option<[i32; 4]>) {
        let [l, t, r, b] = a.unwrap_or([0, 0, self.w, self.h]);
        self.clip = [l.max(0), t.max(0), r.min(self.w), b.min(self.h)];
    }

    pub fn forget(&mut self) { self.icons = HashMap::new(); self.target(std::ptr::null_mut(), 0, 0); }

    /// I pixel della riga y tra l e r, tagliati alla zona visibile.
    #[inline]
    fn row(&mut self, y: i32, l: i32, r: i32) -> &mut [u32] {
        let (l, r) = (l.max(self.clip[0]), r.min(self.clip[2]));
        if self.bits.is_null() || y < self.clip[1] || y >= self.clip[3] || l >= r { return &mut []; }
        // SAFETY: la zona visibile sta sempre dentro w per h
        unsafe { std::slice::from_raw_parts_mut(self.bits.add((y * self.w + l) as usize), (r - l) as usize) }
    }

    #[inline]
    fn dot(&mut self, x: i32, y: i32, c: Color, k: u32) { let k = k * self.fade >> 8; if k > 0 { if let Some(p) = self.row(y, x, x + 1).first_mut() { *p = over(*p, c, k); } } }

    #[inline]
    fn span(&mut self, y: i32, l: i32, r: i32, c: Color) {
        let k = self.fade;
        let q = self.row(y, l, r);
        if k >= 256 { q.fill(c); } else { for p in q { *p = over(*p, c, k); } }
    }

    /// Rettangolo, pieno se `alpha` è 256.
    pub fn rect(&mut self, [l, t, r, b]: [i32; 4], c: Color, alpha: u32) {
        for y in t.max(self.clip[1])..b.min(self.clip[3]) {
            let q = self.row(y, l, r);
            if alpha >= 256 { q.fill(c); } else { lay(q, &[c; 4], alpha); }
        }
    }

    /// Una copia di quello che si vede adesso.
    pub fn copy(&self) -> Vec<u32> {
        if self.bits.is_null() { return vec![]; }
        // SAFETY: `target` promette w per h pixel
        unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h) as usize) }.to_vec()
    }

    /// Sopra a quello che c'è rimette `old`, una copia grande uguale, per `k` parti su 256. Le zone `live` restano nuove.
    pub fn melt(&mut self, [l, t, r, b]: [i32; 4], old: &mut [u32], k: u32, live: &[[i32; 4]]) {
        if old.len() != (self.w * self.h) as usize { return; }
        let w = self.w;
        let (l, r) = (l.clamp(0, w), r.clamp(0, w));
        for y in t.max(0)..b.min(self.h) {
            let row = self.row(y, l, r);
            let from = (y * w + l) as usize;
            for q in live.iter().filter(|q| y >= q[1] && y < q[3]) {
                let (a, b) = (q[0].clamp(l, r), q[2].clamp(l, r));
                if a < b { old[(y * w + a) as usize..(y * w + b) as usize].copy_from_slice(&row[(a - l) as usize..(b - l) as usize]); }
            }
            let old = &old[from..from + row.len()];
            if k >= 256 { row.copy_from_slice(old); } else { lay(row, old, k); }
        }
    }

    /// Rettangolo con gli angoli tondi. Bordo di `w` pixel verso l'interno.
    pub fn round(&mut self, [l, t, r, b]: [i32; 4], rad: f32, fill: Option<Color>, line: Option<(Color, i32)>) {
        let (w, h) = (r - l, b - t);
        if w <= 0 || h <= 0 || b <= self.clip[1] || t >= self.clip[3] { return; }
        let rad = rad.min(w as f32 / 2.0).min(h as f32 / 2.0);
        let lw = line.map_or(0, |x| x.1.min(w / 2).min(h / 2));
        // Lato del quadrato d'angolo: fuori da lì i bordi sono dritti
        let z = (rad.ceil() as i32).max(lw).min((w + 1) / 2).min((h + 1) / 2);
        for y in t.max(self.clip[1])..b.min(self.clip[3]) {
            let dy = (y - t).min(b - 1 - y);
            let edge = dy < lw;
            if dy >= z {
                if let Some((c, n)) = line { self.span(y, l, l + n, c); self.span(y, r - n, r, c); }
                if let Some(c) = fill { self.span(y, l + lw, r - lw, c); }
                continue;
            }
            if let Some(c) = if edge { line.map(|x| x.0) } else { fill } { self.span(y, l + z, r - z, c); }
            for i in 0..z {
                // Distanza dal bordo tondo: negativa dentro
                let (ax, ay) = (rad - i as f32 - 0.5, rad - dy as f32 - 0.5);
                let d = if ax > 0.0 && ay > 0.0 { (ax * ax + ay * ay).sqrt() - rad } else { ax.max(ay) - rad };
                let out = parts(0.5 - d);
                if out == 0 { continue; }
                let inn = if lw > 0 { parts(0.5 - d - lw as f32) } else { out };
                for x in [l + i, r - 1 - i] {
                    if x == l + i || r - 1 - i > l + i {
                        // Prima il bordo su tutto l'angolo, poi l'interno dove tocca a lui
                        match (line, fill) {
                            (Some((lc, _)), Some(f)) => { let c = over(lc, f, inn * 256 / out); self.dot(x, y, c, out); }
                            (Some((lc, _)), None) => self.dot(x, y, lc, out - inn),
                            (None, Some(f)) => self.dot(x, y, f, out),
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    /// Riquadro dagli angoli tondi con un colore per ogni punto. `f` riceve la posizione da 0 a 1.
    pub fn field(&mut self, [l, t, r, b]: [i32; 4], rad: f32, f: impl Fn(f32, f32) -> Color) {
        let (w, h) = ((r - l) as f32, (b - t) as f32);
        let rad = rad.min(w / 2.0).min(h / 2.0);
        for y in t.max(self.clip[1])..b.min(self.clip[3]) {
            let py = (y - t) as f32 + 0.5;
            let ay = (rad - py).max(py - (h - rad));
            for x in l.max(self.clip[0])..r.min(self.clip[2]) {
                let px = (x - l) as f32 + 0.5;
                let ax = (rad - px).max(px - (w - rad));
                let k = if ax > 0.0 && ay > 0.0 { parts(rad - ax.hypot(ay) + 0.5) } else { 256 };
                if k > 0 { self.dot(x, y, f(px / w, py / h), k); }
            }
        }
    }

    /// Cornice tonda tratteggiata, spessa `w` pixel. `go`: di quanti trattini è avanzata lungo il giro.
    pub fn dashed(&mut self, [l, t, r, b]: [i32; 4], rad: f32, c: Color, w: f32, go: f32) {
        let (wi, he) = ((r - l) as f32, (b - t) as f32);
        let rad = rad.min(wi / 2.0).min(he / 2.0);
        let m = rad - w / 2.0;
        let arc = std::f32::consts::FRAC_PI_2 * m;
        let (sx, sy) = (wi - 2.0 * rad, he - 2.0 * rad);
        let whole = 2.0 * (sx + sy) + 4.0 * arc;
        // Un numero intero di trattini: nessuno spezzato dove il giro si chiude
        let step = whole / (whole / (w * 4.0)).round().max(1.0);
        let z = rad.ceil() as i32;
        let band = w.ceil() as i32;
        for y in t..b {
            let near = y - t < z || b - 1 - y < z;
            // Lontano dagli angoli contano solo i due bordi
            let (a, b1) = if near { (r, r) } else { (l + band, r - band) };
            for x in (l..a).chain(b1..r) {
                if near && x - l >= z && r - 1 - x >= z && y - t >= band && b - 1 - y >= band { continue; }
                let (px, py) = (x as f32 + 0.5 - l as f32, y as f32 + 0.5 - t as f32);
                let (cx, cy) = (px.clamp(rad, wi - rad), py.clamp(rad, he - rad));
                let (dx, dy) = (px - cx, py - cy);
                let d = (dx * dx + dy * dy).sqrt();
                let cov = (rad - d + 0.5).clamp(0.0, 1.0).min((d - (rad - w) + 0.5).clamp(0.0, 1.0));
                if cov <= 0.0 { continue; }
                // Quanta strada dall'angolo in alto a sinistra, in senso orario
                let turn = |a: f32, b: f32| a.atan2(b) * m;
                let s = if dy < 0.0 && dx == 0.0 { cx - rad }
                    else if dx > 0.0 && dy < 0.0 { sx + turn(dx, -dy) }
                    else if dx > 0.0 && dy == 0.0 { sx + arc + cy - rad }
                    else if dx > 0.0 { sx + arc + sy + turn(dy, dx) }
                    else if dy > 0.0 && dx == 0.0 { sx + 2.0 * arc + sy + (wi - rad - cx) }
                    else if dy > 0.0 { 2.0 * sx + 2.0 * arc + sy + turn(-dx, dy) }
                    else if dy == 0.0 { 2.0 * sx + 3.0 * arc + sy + (he - rad - cy) }
                    else { 2.0 * (sx + sy) + 3.0 * arc + turn(-dy, -dx) };
                let p = (s - go * step).rem_euclid(step);
                let on = step * 0.62;
                let dash = (p + 0.5).min(on - p + 0.5).max(p - step + 0.5).clamp(0.0, 1.0);
                self.dot(x, y, c, parts(cov * dash));
            }
        }
    }

    /// Icona a tratto su griglia 24x24, larga `size` pixel.
    pub fn icon(&mut self, ic: &'static [P], x: i32, y: i32, size: f32, c: Color) {
        let key = (ic.as_ptr() as usize, (size * 16.0) as u32);
        let (n, m) = self.icons.entry(key).or_insert_with(|| mask(ic, size / 24.0, 0.0, 1.0));
        let (n, m) = (*n, std::mem::take(m));
        for j in 0..n {
            for i in 0..n { self.dot(x + i - 1, y + j - 1, c, m[(j * n + i) as usize] as u32); }
        }
        self.icons.insert(key, (n, m));
    }

    /// Come `icon`, girata di `turn` giri. Si ricalcola ogni volta: è per ciò che ruota.
    pub fn turned(&mut self, ic: &[P], x: i32, y: i32, size: f32, c: Color, turn: f32) {
        self.once(&mask(ic, size / 24.0, turn * std::f32::consts::TAU, 1.0), x, y, c);
    }

    /// Solo la prima parte del tratto, come se una penna la stesse disegnando. `part` da 0 a 1.
    pub fn drawn(&mut self, ic: &[P], x: i32, y: i32, size: f32, c: Color, part: f32) { self.once(&mask(ic, size / 24.0, 0.0, part), x, y, c); }

    fn once(&mut self, (n, m): &(i32, Box<[u16]>), x: i32, y: i32, c: Color) {
        for j in 0..*n {
            for i in 0..*n { self.dot(x + i - 1, y + j - 1, c, m[(j * n + i) as usize] as u32); }
        }
    }

    /// Ritaglia un riquadro tondo e gli mette un'ombra intorno: tutto il resto diventa trasparente.
    /// Il risultato è per `UpdateLayeredWindow`: colori già moltiplicati per l'opacità.
    pub fn cut_out(&mut self, [l, t, r, b]: [i32; 4], rad: f32, soft: f32, dark: f32) {
        if self.bits.is_null() { return; }
        // SAFETY: `target` promette w per h pixel
        let px = unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) };
        let (cx, cy) = ((l + r) as f32 / 2.0, (t + b) as f32 / 2.0);
        let (hx, hy) = ((r - l) as f32 / 2.0 - rad, (b - t) as f32 / 2.0 - rad);
        // Distanza dal bordo tondo: negativa dentro
        let far = |x: f32, y: f32| { let (dx, dy) = ((x - cx).abs() - hx, (y - cy).abs() - hy); dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - rad };
        for y in 0..self.h {
            for x in 0..self.w {
                let p = &mut px[(y * self.w + x) as usize];
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let d = far(fx, fy);
                if d <= -1.0 { *p |= 0xFF00_0000; continue; }
                let inside = (0.5 - d).clamp(0.0, 1.0);
                let s = (1.0 - far(fx, fy - soft * 0.25) / soft).clamp(0.0, 1.0);
                let a = inside + (1.0 - inside) * s * s * dark;
                let m = |i: u32| ((*p >> i & 255) as f32 * inside + 0.5) as u32;
                *p = ((a * 255.0 + 0.5) as u32) << 24 | m(16) << 16 | m(8) << 8 | m(0);
            }
        }
    }
}

/// Quanto un tratto spesso 1.9/24 copre ogni pixel. Un pixel di margine per lato. `part`: quanto tratto c'è già.
fn mask(ic: &[P], k: f32, turn: f32, part: f32) -> (i32, Box<[u16]>) {
    let mut seg: Vec<[f32; 4]> = vec![];
    let (mut cur, mut start) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
    for op in ic {
        match *op {
            P::M(a, b) => { cur = (a, b); start = cur; }
            P::L(a, b) => { seg.push([cur.0, cur.1, a, b]); cur = (a, b); }
            P::C(a, b, d, e, f, g) => {
                let from = cur;
                for i in 1..=10 {
                    let t = i as f32 / 10.0;
                    let u = 1.0 - t;
                    let q = |p0: f32, p1: f32, p2: f32, p3: f32| u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3;
                    let n = (q(from.0, a, d, f), q(from.1, b, e, g));
                    seg.push([cur.0, cur.1, n.0, n.1]);
                    cur = n;
                }
            }
            P::Z => { seg.push([cur.0, cur.1, start.0, start.1]); cur = start; }
        }
    }
    if part < 1.0 {
        let long = |s: &[f32; 4]| (s[2] - s[0]).hypot(s[3] - s[1]);
        let mut left = seg.iter().map(long).sum::<f32>() * part;
        seg.retain_mut(|s| {
            let l = long(s);
            if left <= 0.0 { return false; }
            if l > left { let q = left / l; (s[2], s[3]) = (s[0] + (s[2] - s[0]) * q, s[1] + (s[3] - s[1]) * q); }
            left -= l;
            true
        });
    }
    if turn != 0.0 {
        let (sin, cos) = turn.sin_cos();
        let go = |x: f32, y: f32| (12.0 + (x - 12.0) * cos - (y - 12.0) * sin, 12.0 + (x - 12.0) * sin + (y - 12.0) * cos);
        for s in &mut seg { let (a, b) = (go(s[0], s[1]), go(s[2], s[3])); *s = [a.0, a.1, b.0, b.1]; }
    }
    let n = (24.0 * k).ceil() as i32 + 2;
    let half = 0.95 * k;
    let mut m = vec![0u16; (n * n) as usize].into_boxed_slice();
    for j in 0..n {
        for i in 0..n {
            let (px, py) = ((i as f32 - 0.5) / k, (j as f32 - 0.5) / k);
            let mut best = f32::MAX;
            for &[x0, y0, x1, y1] in &seg {
                let (vx, vy, wx, wy) = (x1 - x0, y1 - y0, px - x0, py - y0);
                let l = vx * vx + vy * vy;
                let t = if l > 0.0 { ((wx * vx + wy * vy) / l).clamp(0.0, 1.0) } else { 0.0 };
                let (dx, dy) = (wx - vx * t, wy - vy * t);
                best = best.min(dx * dx + dy * dy);
            }
            m[(j * n + i) as usize] = parts(half + 0.5 - best.sqrt() * k) as u16;
        }
    }
    (n, m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sfumature_a_quattro_a_quattro() {
        // Quattro pixel insieme o uno alla volta: il colore deve venire identico
        let row: Vec<u32> = (0..23u32).map(|i| i.wrapping_mul(0x0A3C_71F5) & 0xFFFFFF).collect();
        let to: Vec<u32> = (0..23u32).map(|i| i.wrapping_mul(0x5BD1_E995) & 0xFFFFFF).collect();
        for k in [0, 1, 77, 128, 200, 255, 256] {
            let mut a = row.clone();
            lay(&mut a, &to, k);
            assert!(a.iter().enumerate().all(|(i, &p)| p == over(row[i], to[i], k)), "{k}");
            let mut a = row.clone();
            lay(&mut a, &[0xCF2C31; 4], k);
            assert!(a.iter().enumerate().all(|(i, &p)| p == over(row[i], 0xCF2C31, k)), "{k}");
        }
    }

    #[test]
    fn dissolvenza() {
        let mut p = Paint::new();
        let mut px = vec![0x000000u32; 40];
        p.target(px.as_mut_ptr(), 10, 4);
        let mut old = vec![0xFFFFFFu32; 40];
        // La zona viva resta nuova, il resto torna com'era
        p.melt([2, 0, 10, 4], &mut old, 256, &[[4, 1, 6, 3]]);
        let at = |x: usize, y: usize| px[y * 10 + x];
        assert_eq!([at(1, 1), at(2, 1), at(4, 1), at(5, 2), at(6, 2), at(4, 3), at(9, 3)], [0, 0xFFFFFF, 0, 0, 0xFFFFFF, 0xFFFFFF, 0xFFFFFF]);
        // Una copia di un'altra misura non si usa
        p.melt([0, 0, 10, 4], &mut [0; 7], 128, &[]);
        assert_eq!(p.copy().len(), 40);
    }
}
