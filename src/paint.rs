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

fn parts(v: f32) -> u32 { (v.clamp(0.0, 1.0) * 256.0 + 0.5) as u32 }

impl Paint {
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
            if alpha >= 256 { q.fill(c); } else { for p in q { *p = over(*p, c, alpha); } }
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
        let (n, m) = self.icons.entry(key).or_insert_with(|| mask(ic, size / 24.0, 0.0));
        let (n, m) = (*n, std::mem::take(m));
        for j in 0..n {
            for i in 0..n { self.dot(x + i - 1, y + j - 1, c, m[(j * n + i) as usize] as u32); }
        }
        self.icons.insert(key, (n, m));
    }

    /// Come `icon`, girata di `turn` giri. Si ricalcola ogni volta: è per ciò che ruota.
    pub fn turned(&mut self, ic: &[P], x: i32, y: i32, size: f32, c: Color, turn: f32) {
        let (n, m) = mask(ic, size / 24.0, turn * std::f32::consts::TAU);
        for j in 0..n {
            for i in 0..n { self.dot(x + i - 1, y + j - 1, c, m[(j * n + i) as usize] as u32); }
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

/// Quanto un tratto spesso 1.9/24 copre ogni pixel. Un pixel di margine per lato.
fn mask(ic: &[P], k: f32, turn: f32) -> (i32, Box<[u16]>) {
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
