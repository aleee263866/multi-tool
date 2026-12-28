//! Sette clic sul logo e arriva Simba: strappa i pezzi della finestra e li rimette a posto quando lo si accarezza.
//! Quello che distrugge è una copia di quanto si vede: l'app vera aspetta sotto, e riappare com'era.
use crate::paint::{Paint, Sprite};
use crate::ui::{ease, r, Align, Input, Key, Ui, R};
use std::time::Instant;

/// Un pezzo della finestra che si può strappare. `rad`: angoli tondi; zero per le scritte, che vengono via dallo sfondo.
#[derive(Clone, Copy)]
pub struct Part { pub at: R, pub rad: f32, pub hole: u32, pub prey: bool }

/// Come sta un pezzo adesso: spostato di quanto, girato di quanto, attorno a quale suo punto.
#[derive(Clone, Copy, PartialEq)]
struct Pose { x: f32, y: f32, turn: f32, size: f32, pin: (f32, f32) }
const HOME: Pose = Pose { x: 0.0, y: 0.0, turn: 0.0, size: 1.0, pin: (0.0, 0.0) };

#[derive(Clone, Copy, PartialEq)]
enum Now { Home, Falling(Instant, f32, f32), Down, Held, Gone }

struct Piece { px: [i32; 4], at: R, rad: f32, hole: u32, raw: Vec<u32>, cut: Sprite, pose: Pose, now: Now,
    /// Quando è caduto, contando i pezzi: l'ultimo sta sopra
    turn: u32 }

#[derive(Clone, Copy)]
enum Step {
    /// Di corsa da un punto all'altro. Con un pezzo in bocca, se ce l'ha
    Run { from: (f32, f32), to: (f32, f32), prey: usize, loaded: bool },
    Tug { prey: usize },
    Rest,
    Sit,
    Glad,
    Mend,
    Leave,
}

struct Crumb { at: (f32, f32), go: (f32, f32), size: f32, color: u32, born: Instant }
struct Heart { at: (f32, f32), side: f32, born: Instant }

/// La bocca nel disegno di profilo: è da lì che si guida, e lì che stanno i pezzi rubati.
const MOUTH: (f32, f32) = (0.91, 0.52);
const LONG: f32 = 230.0;
const TALL: f32 = LONG * 338.0 / 460.0;
const SEAT: (f32, f32) = (240.0, 240.0 * 549.0 / 480.0);
const STROKES: u32 = 4;

pub struct Show {
    px: (i32, i32),
    s: f32,
    /// La finestra senza più niente, e la finestra con quello che adesso è fermo
    bare: Vec<u32>,
    still: Vec<u32>,
    stale: bool,
    fallen: u32,
    pieces: Vec<Piece>,
    prey: Vec<usize>,
    paws: Vec<(f32, f32, f32)>,
    paw: Sprite,
    heart: Sprite,
    /// Fermo, di corsa, seduto, felice
    dog: [Sprite; 4],
    step: Step,
    since: Instant,
    mouth: (f32, f32),
    way: f32,
    lean: f32,
    walked: f32,
    next_paw: f32,
    crumbs: Vec<Crumb>,
    hearts: Vec<Heart>,
    strokes: u32,
    stroked: Option<Instant>,
    hand: Option<(f32, f32)>,
    rubbed: f32,
    calm: bool,
    dice: u32,
}

fn load(png: &[u8], w: i32) -> Option<Sprite> {
    let mut d = png::Decoder::new(std::io::Cursor::new(png));
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut d = d.read_info().ok()?;
    let mut b = vec![0; d.output_buffer_size()?];
    let i = d.next_frame(&mut b).ok()?;
    let px = b.chunks_exact(4).map(|p| {
        let a = p[3] as u32;
        let m = |v: u8| (v as u32 * a + 127) / 255;
        a << 24 | m(p[0]) << 16 | m(p[1]) << 8 | m(p[2])
    }).collect();
    Some(Sprite { w: i.width as i32, h: i.height as i32, px }.fit(w))
}

/// Una sagoma di un colore solo, coi bordi morbidi. `inside` riceve la posizione da -1 a 1.
fn shape(n: i32, color: u32, inside: impl Fn(f32, f32) -> bool) -> Sprite {
    let px = (0..n * n).map(|i| {
        let hits = (0..16).filter(|k| {
            let at = |v: i32, k: i32| (v as f32 + (k as f32 + 0.5) / 4.0) / n as f32 * 2.0 - 1.0;
            inside(at(i % n, k % 4), at(i / n, k / 4))
        }).count() as u32;
        let a = hits * 255 / 16;
        let m = |s: u32| (color >> s & 255) * a / 255;
        a << 24 | m(16) << 16 | m(8) << 8 | m(0)
    }).collect();
    Sprite { w: n, h: n, px }
}

impl Piece {
    /// I riquadri larghi fanno da sfondo agli altri, anche quando cadono.
    fn wide(&self) -> bool { self.at.w > 300.0 }
    fn holds(&self, p: &Piece) -> bool { self.wide() && p.at.w < self.at.w && self.at.has((p.at.x + p.at.w / 2.0, p.at.y + p.at.h / 2.0)) }

    /// Rifà il pezzo intero, senza morsi.
    fn whole(&mut self) {
        let (w, h) = (self.px[2] - self.px[0], self.px[3] - self.px[1]);
        let rad = self.rad.min(w as f32 / 2.0).min(h as f32 / 2.0);
        self.cut = Sprite { w, h, px: self.raw.iter().enumerate().map(|(i, &c)| {
            let c = c & 0xFFFFFF;
            if rad <= 0.0 { return if c == self.hole { 0 } else { 0xFF00_0000 | c }; }
            let (x, y) = ((i as i32 % w) as f32 + 0.5, (i as i32 / w) as f32 + 0.5);
            let (dx, dy) = ((rad - x).max(x - w as f32 + rad).max(0.0), (rad - y).max(y - h as f32 + rad).max(0.0));
            let a = ((rad - dx.hypot(dy) + 0.5).clamp(0.0, 1.0) * 255.0) as u32;
            let m = |s: u32| (c >> s & 255) * a / 255;
            a << 24 | m(16) << 16 | m(8) << 8 | m(0)
        }).collect() };
    }

    /// Un morso: tre buchi tondi nel bordo sinistro (`way` 1) o destro (-1), all'altezza `y` del pezzo.
    fn bite(&mut self, way: f32, y: f32, s: f32) {
        let (w, h) = (self.cut.w as f32, self.cut.h as f32);
        let g = (20.0 * s).min(h * 0.28);
        let (x, y) = (if way < 0.0 { w } else { 0.0 }, h * y);
        for (cx, cy) in [(x, y - g), (x + way * g * 0.5, y), (x, y + g)] {
            for (i, p) in self.cut.px.iter_mut().enumerate() {
                let d = ((i as i32 % self.cut.w) as f32 + 0.5 - cx).hypot((i as i32 / self.cut.w) as f32 + 0.5 - cy) - g;
                if d < -0.5 { *p = 0; } else if d < 0.5 { *p = Sprite::thin(*p, ((d + 0.5) * 256.0) as u32); }
            }
        }
    }

    fn draw(&self, p: &mut Paint, s: f32) {
        let q = self.pose;
        if q == HOME { return p.patch(self.px, &self.raw); }
        let pin = (q.pin.0 * s, q.pin.1 * s);
        p.sprite(&self.cut, (self.px[0] as f32 + pin.0 + q.x * s, self.px[1] as f32 + pin.1 + q.y * s), pin, q.turn, (q.size, q.size), 256);
    }
}

impl Show {
    /// `seen` è quello che si vede adesso, `px` quanto è grande; `parts` va dal più dietro al più davanti.
    pub fn new(seen: Vec<u32>, px: (i32, i32), s: f32, parts: &[Part], calm: bool) -> Option<Show> {
        if seen.len() != (px.0 * px.1) as usize || seen.is_empty() { return None; }
        let mut bare = seen;
        // Prima quelli davanti: levati loro, sotto resta il buco e non una seconda copia
        let mut pieces: Vec<(Piece, bool)> = vec![];
        for q in parts.iter().rev() {
            let f = |v: f32, m: i32| ((v * s).round() as i32).clamp(0, m);
            let b = [f(q.at.x, px.0), f(q.at.y, px.1), f(q.at.right(), px.0), f(q.at.bottom(), px.1)];
            if b[2] - b[0] < 4 || b[3] - b[1] < 4 { continue; }
            let mut raw = Vec::with_capacity(((b[2] - b[0]) * (b[3] - b[1])) as usize);
            for y in b[1]..b[3] {
                let row = &mut bare[(y * px.0 + b[0]) as usize..(y * px.0 + b[2]) as usize];
                raw.extend_from_slice(row);
                row.fill(q.hole);
            }
            let mut p = Piece { px: b, at: q.at, rad: q.rad * s, hole: q.hole & 0xFFFFFF, raw, cut: Sprite::default(), pose: HOME, now: Now::Home, turn: 0 };
            p.whole();
            pieces.push((p, q.prey));
        }
        pieces.reverse();
        let mut prey: Vec<usize> = pieces.iter().enumerate().filter(|p| p.1 .1).map(|p| p.0).collect();
        // Prima vengono le voci della barra: si alternano con i pulsanti della Home
        if prey.len() > 3 { prey.swap(1, 3); }
        let pieces: Vec<Piece> = pieces.into_iter().map(|p| p.0).collect();
        let z = |v: f32| (v * s).round() as i32;
        let paw = shape(z(24.0), 0x8A5A3C, |x, y| [(0.0f32, 0.32f32, 0.44f32, 0.38f32), (-0.6, -0.12, 0.18, 0.24), (-0.22, -0.5, 0.18, 0.25), (0.22, -0.5, 0.18, 0.25), (0.6, -0.12, 0.18, 0.24)].iter().any(|e| ((x - e.0) / e.2).powi(2) + ((y - e.1) / e.3).powi(2) < 1.0));
        let heart = shape(z(34.0), 0xE0457B, |x, y| { let (x, y) = (x * 1.25, 0.15 - y * 1.25); (x * x + y * y - 1.0).powi(3) < x * x * y * y * y });
        let dog = [
            load(include_bytes!("../assets/simba/fermo.png"), z(LONG))?, load(include_bytes!("../assets/simba/corsa.png"), z(LONG))?,
            load(include_bytes!("../assets/simba/seduto.png"), z(SEAT.0))?, load(include_bytes!("../assets/simba/felice.png"), z(SEAT.0))?,
        ];
        let mut me = Show {
            px, s, still: bare.clone(), bare, stale: true, fallen: 0, pieces, prey, paws: vec![], paw, heart, dog, step: Step::Rest, since: Instant::now(), mouth: (0.0, 0.0), way: -1.0, lean: 0.0,
            walked: 0.0, next_paw: 0.0, crumbs: vec![], hearts: vec![], strokes: 0, stroked: None, hand: None, rubbed: 0.0, calm, dice: 0x2F6E_2B1,
        };
        if calm || me.prey.is_empty() {
            for &i in &me.prey { me.pieces[i].now = Now::Gone; }
            me.wreck(usize::MAX, Instant::now());
            for p in &mut me.pieces { if let Now::Falling(_, turn, down) = p.now { (p.pose.turn, p.pose.y, p.now) = (turn, down, Now::Down); } }
            me.step = Step::Sit;
        } else { me.go_for(0); }
        Some(me)
    }

    /// Vale finché la finestra resta grande uguale.
    pub fn fits(&self, w: i32, h: i32) -> bool { self.px == (w, h) }

    fn size(&self) -> (f32, f32) { (self.px.0 as f32 / self.s, self.px.1 as f32 / self.s) }

    fn roll(&mut self, a: f32, b: f32) -> f32 {
        self.dice ^= self.dice << 13; self.dice ^= self.dice >> 17; self.dice ^= self.dice << 5;
        a + (b - a) * (self.dice >> 8) as f32 / 16_777_216.0
    }

    /// Dove morde il pezzo `n`, e da che parte guarda: una volta arriva da destra, una da sinistra, ma sempre tutto dentro la finestra.
    fn grip(&self, n: usize) -> ((f32, f32), f32) {
        let a = self.pieces[self.prey[n]].at;
        let fits = |way: f32| if way < 0.0 { a.right() + LONG * MOUTH.0 < self.size().0 + 24.0 } else { a.x - LONG * MOUTH.0 > -24.0 };
        let way = if n % 2 == 0 { -1.0 } else { 1.0 };
        let way = if fits(way) || !fits(-way) { way } else { -way };
        ((if way < 0.0 { a.right() - 8.0 } else { a.x + 8.0 }, a.y + a.h / 2.0), way)
    }

    /// Fuori dalla finestra, dal lato `side`: -1 a sinistra, 1 a destra.
    fn outside(&self, side: f32) -> f32 { if side > 0.0 { self.size().0 + LONG * 1.3 } else { -LONG * 1.3 } }

    fn go_for(&mut self, n: usize) {
        let (to, way) = self.grip(n);
        self.step = Step::Run { from: (self.outside(-way), to.1), to, prey: n, loaded: false };
    }

    /// Quello che resta finisce storto, un gruppo a ogni furto; `usize::MAX` tutto quello che manca.
    fn wreck(&mut self, n: usize, now: Instant) {
        let left: Vec<usize> = (0..self.pieces.len()).filter(|i| self.pieces[*i].now == Now::Home && !self.prey.contains(i)).collect();
        let groups = self.prey.len().saturating_sub(n).max(1);
        // Ogni volta i più vicini a dove è passato
        let y = if n < self.prey.len() { self.pieces[self.prey[n]].at.y } else { 0.0 };
        // Un riquadro non cade finché ha sopra qualcosa da rubare, e quando cade si porta dietro il resto
        let mut near: Vec<usize> = left.iter().copied().filter(|i| !self.prey.iter().any(|q| self.pieces[*q].now == Now::Home && self.pieces[*i].holds(&self.pieces[*q]))).collect();
        near.sort_by(|a, b| (self.pieces[*a].at.y - y).abs().total_cmp(&(self.pieces[*b].at.y - y).abs()));
        near.truncate(left.len().div_ceil(groups));
        for i in left { if !near.contains(&i) && near.iter().any(|n| self.pieces[*n].holds(&self.pieces[i])) { near.push(i); } }
        for (k, i) in near.into_iter().enumerate() {
            let (wide, word) = (self.pieces[i].wide(), self.pieces[i].rad <= 0.0);
            let side = if (k + n.min(9)) % 2 == 0 { -1.0 } else { 1.0 };
            // Le scritte sono fitte: cadono di poco, o finirebbero una sull'altra
            let (turn, down) = if wide { (self.roll(1.5, 3.0), self.roll(6.0, 14.0)) } else if word { (self.roll(4.0, 11.0), self.roll(1.0, 6.0)) } else { (self.roll(7.0, 18.0), self.roll(6.0, 22.0)) };
            let (s, y) = (self.s, self.roll(0.4, 0.7));
            self.fallen += 1;
            let p = &mut self.pieces[i];
            p.turn = self.fallen;
            p.pose.pin = (if side > 0.0 { 0.0 } else { p.at.w }, 0.0);
            p.now = Now::Falling(now, side * turn.to_radians(), down);
            // Si morde dove c'è un riquadro: una scritta coi buchi non si capirebbe
            if !word && p.at.h > 48.0 && (wide || k % 2 == 0) { p.bite(side, y, s); }
        }
        self.stale = true;
    }

    fn crumble(&mut self, at: (f32, f32), colors: [u32; 2], now: Instant) {
        for k in 0..12 {
            let (a, v, size) = (self.roll(0.0, std::f32::consts::TAU), self.roll(60.0, 260.0), self.roll(4.0, 10.0));
            self.crumbs.push(Crumb { at, go: (a.cos() * v, a.sin() * v - 120.0), size, color: colors[k % 2], born: now });
        }
    }

    /// L'ordine in cui si disegnano: i riquadri larghi, quelli ancora a posto, poi i caduti, l'ultimo più in alto di tutti.
    fn order(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.pieces.len()).filter(|i| self.pieces[*i].now != Now::Gone).collect();
        v.sort_by_key(|i| { let p = &self.pieces[*i]; (!p.wide(), p.now == Now::Held, p.turn) });
        v
    }

    /// Da quale posto dell'ordine in poi si disegna a ogni fotogramma: dal primo che si muove. Prima è tutto fermo.
    fn first(&self, order: &[usize]) -> usize { order.iter().position(|i| matches!(self.pieces[*i].now, Now::Falling(..) | Now::Held)).unwrap_or(order.len()) }

    /// Ridisegna in `still` tutto quello che sta sotto al primo pezzo che si muove.
    fn settle(&mut self) {
        self.stale = false;
        self.still.copy_from_slice(&self.bare);
        let mut p = Paint::new();
        // `still` non cambia misura e vive più di `p`
        p.target(self.still.as_mut_ptr(), self.px.0, self.px.1);
        let order = self.order();
        for i in &order[..self.first(&order)] { self.pieces[*i].draw(&mut p, self.s); }
    }

    /// Un fotogramma, dopo `ui.begin`. false quando è finito e può tornare l'app vera.
    pub fn frame(&mut self, ui: &mut Ui, i: Input) -> bool {
        let (now, (w, h), th) = (ui.now, self.size(), ui.th);
        let ms = |t: Instant| now.saturating_duration_since(t).as_secs_f32() * 1000.0;
        let t = ms(self.since);
        let mut next = None;
        let mut moving = true;
        match self.step {
            Step::Run { from, to, prey, loaded } => {
                let d = (to.0 - from.0).hypot(to.1 - from.1);
                let k = (t / (d / 1.5).max(160.0)).min(1.0);
                let gone = self.walked + d * k;
                self.way = if to.0 > from.0 { 1.0 } else { -1.0 };
                self.lean = 0.0;
                let y = from.1 + (to.1 - from.1) * k;
                self.mouth = (from.0 + (to.0 - from.0) * k, y - (gone / 58.0).sin().abs() * 13.0);
                if gone > self.next_paw {
                    self.next_paw = gone + 74.0;
                    let q = (self.mouth.0 - self.way * LONG * 0.5, y + TALL * 0.44, self.way * std::f32::consts::FRAC_PI_2 + self.roll(-0.25, 0.25));
                    if q.0 > 0.0 && q.0 < w {
                        self.paws.push(q);
                    }
                }
                if loaded {
                    let (g, way) = (self.grip(prey).0, self.way);
                    let q = &mut self.pieces[self.prey[prey]];
                    q.pose = Pose { x: self.mouth.0 - g.0, y: self.mouth.1 - g.1, turn: way * (0.2 + (gone / 24.0).sin() * 0.16), size: 0.88, pin: (g.0 - q.at.x, g.1 - q.at.y) };
                }
                if k >= 1.0 {
                    self.walked = gone;
                    next = Some(if !loaded { Step::Tug { prey } } else {
                        self.pieces[self.prey[prey]].now = Now::Gone;
                        if prey + 1 < self.prey.len() { self.go_for(prey + 1); self.step } else { Step::Rest }
                    });
                }
            }
            Step::Tug { prey } => {
                let k = (t / (560.0 - prey as f32 * 45.0).max(300.0)).min(1.0);
                let (g, way) = self.grip(prey);
                let (shake, pull) = ((k * std::f32::consts::PI * 6.0).sin(), -way * 13.0 * k);
                let n = self.prey[prey];
                if self.pieces[n].now == Now::Home { self.pieces[n].now = Now::Held; self.stale = true; }
                (self.way, self.lean, self.mouth) = (way, shake * 0.15, (g.0 + pull + shake * 3.0, g.1));
                let q = &mut self.pieces[n];
                q.pose = Pose { x: pull + shake * 3.0, y: 0.0, turn: shake * 0.09, size: 1.0, pin: (g.0 - q.at.x, g.1 - q.at.y) };
                if k >= 1.0 {
                    let s = self.s;
                    if self.pieces[n].rad > 0.0 { self.pieces[n].bite(way, 0.5, s); }
                    self.crumble(g, [th.acc, th.muted], now);
                    self.wreck(prey, now);
                    // Tira dritto col pezzo in bocca, davanti a sé: così si vede cosa si porta via
                    next = Some(Step::Run { from: self.mouth, to: (self.outside(way), g.1 - 20.0), prey, loaded: true });
                }
            }
            Step::Rest => if t > 450.0 { next = Some(Step::Sit); },
            Step::Sit => {
                moving = !self.calm && t < 500.0;
                let q = self.seat();
                let m = ui.mouse();
                if t > 250.0 || self.calm {
                    // Vale il mouse che va avanti e indietro, e valgono anche il clic e la barra spaziatrice
                    let mut touch = None;
                    if q.has(m) {
                        ui.hand = true;
                        if let Some(o) = self.hand { self.rubbed += (m.0 - o.0).hypot(m.1 - o.1); }
                        self.hand = Some(m);
                        if i.press || self.rubbed > 170.0 { touch = Some(m); }
                    } else { self.hand = None; }
                    if i.key == Key::Activate { touch = Some((q.x + q.w / 2.0, q.y + q.h * 0.3)); }
                    if let Some(at) = touch {
                        self.rubbed = 0.0;
                        self.strokes += 1;
                        self.stroked = Some(now);
                        let side = self.roll(-45.0, 45.0);
                        self.hearts.push(Heart { at, side, born: now });
                        if self.strokes >= STROKES { next = Some(Step::Glad); }
                    }
                }
            }
            Step::Glad => if t > 700.0 { next = Some(Step::Mend); },
            Step::Mend => {
                // Tutto torna al suo posto, un pezzo dopo l'altro
                let n = self.pieces.len() as f32;
                if self.calm || t > 620.0 + n * 16.0 + 550.0 { next = Some(Step::Leave); }
            }
            Step::Leave => if t > if self.calm { 900.0 } else { 300.0 } { return false; },
        }
        for p in &mut self.pieces {
            if let Now::Falling(from, turn, down) = p.now {
                let k = (ms(from) / 480.0).min(1.0);
                let o = 1.0 - (-5.0 * k).exp() * (11.0 * k).cos() * (1.0 - k);
                (p.pose.turn, p.pose.y) = (turn * o, down * o);
                if k >= 1.0 { p.now = Now::Down; self.stale = true; }
            }
        }
        let mending = matches!(self.step, Step::Mend | Step::Leave);
        if !mending && self.stale { self.settle(); }

        // Dal più dietro al più davanti
        let s = self.s;
        let p = ui.paper();
        p.patch([0, 0, self.px.0, self.px.1], if mending { &self.bare } else { &self.still });
        if mending {
            let done = !matches!(self.step, Step::Mend) || self.calm;
            let mut order: Vec<usize> = (0..self.pieces.len()).collect();
            order.sort_by_key(|i| (!self.pieces[*i].wide(), self.pieces[*i].turn));
            for (n, i) in order.into_iter().enumerate() {
                let q = &mut self.pieces[i];
                let k = if done { 1.0 } else { ((t - n as f32 * 16.0) / 620.0).clamp(0.0, 1.0) };
                let was = q.pose;
                if k >= 1.0 { q.pose = HOME; } else {
                    // Arriva un po' lungo e si assesta
                    let u = k - 1.0;
                    let left = -(u * u * (2.5 * u + 1.5));
                    q.pose = Pose { x: was.x * left, y: was.y * left, turn: was.turn * left, size: 1.0 + (was.size - 1.0) * left, pin: was.pin };
                }
                q.draw(p, s);
                if !done { q.pose = was; }
            }
            let k = if done { 0.0 } else { 1.0 - t / 400.0 };
            if k > 0.0 { for &w in &self.paws { stamp(p, &self.paw, w, s, (130.0 * k) as u32); } }
        } else {
            let order = self.order();
            for i in &order[self.first(&order)..] { if self.pieces[*i].now != Now::Held { self.pieces[*i].draw(p, s); } }
            for &w in &self.paws { stamp(p, &self.paw, w, s, 130); }
            for q in self.pieces.iter().filter(|q| q.now == Now::Held) { q.draw(p, s); }
        }
        if matches!(self.step, Step::Run { .. } | Step::Tug { .. }) {
            let run = matches!(self.step, Step::Run { .. }) && ((self.walked + t * 1.5) / 135.0) as i32 % 2 == 0;
            let g = &self.dog[run as usize];
            p.sprite(g, (self.mouth.0 * s, self.mouth.1 * s), (g.w as f32 * MOUTH.0, g.h as f32 * MOUTH.1), self.lean, (self.way, 1.0), 256);
        }
        self.crumbs.retain(|c| ms(c.born) < 800.0);
        for c in &self.crumbs {
            let k = ms(c.born) / 1000.0;
            let (x, y, z) = (c.at.0 + c.go.0 * k, c.at.1 + c.go.1 * k + 620.0 * k * k, c.size * (1.0 - k * 0.8));
            ui.round(r(x - z / 2.0, y - z / 2.0, z, z), z * 0.3, Some(c.color), None);
        }

        if matches!(self.step, Step::Sit | Step::Glad | Step::Mend | Step::Leave) {
            let down = match self.step {
                Step::Sit if !self.calm => { let u = (t / 480.0).min(1.0) - 1.0; -(u * u * (2.4 * u + 1.4)) }
                Step::Leave if !self.calm => (t / 300.0).min(1.0).powi(2),
                _ => 0.0,
            } * (SEAT.1 + 80.0);
            let since = self.stroked.map(ms);
            let glad = !matches!(self.step, Step::Sit) || since.is_some_and(|v| v < 900.0);
            // Finché ha un'espressione da cambiare si continua a disegnare
            moving |= since.is_some_and(|v| v < 950.0);
            let wag = since.filter(|v| *v < 380.0 && !self.calm).map_or(0.0, |v| (v / 380.0 * std::f32::consts::TAU).sin() * 0.075);
            let (q, g) = (self.seat(), &self.dog[2 + glad as usize]);
            ui.paper().sprite(g, ((q.x + q.w / 2.0) * s, (q.bottom() + down) * s), (g.w as f32 / 2.0, g.h as f32), wag, (1.0, 1.0), 256);
            let say = if matches!(self.step, Step::Sit) { "Simba ha distrutto l'app. Accarezzalo!" } else { "Bravo Simba. Tutto a posto!" };
            let bw = ui.width(say, 15.0, 600).ceil() + 36.0;
            let b = r((w - bw) / 2.0, q.y - 54.0 + down, bw, 40.0);
            ui.round(b, 12.0, Some(th.text), None);
            if b.y < h { ui.text(b, say, 15.0, 600, th.bg, Align::Center); }
        }
        self.hearts.retain(|c| ms(c.born) < 950.0);
        for c in &self.hearts {
            let k = ms(c.born) / 950.0;
            let z = 0.4 + 0.7 * ease((k * 3.5).min(1.0));
            let mid = self.heart.w as f32 / 2.0;
            ui.paper().sprite(&self.heart, ((c.at.0 + c.side * k) * s, (c.at.1 - 20.0 - 95.0 * ease(k)) * s), (mid, mid), c.side * 0.006, (z, z), ((1.0 - k * k) * 256.0) as u32);
        }
        if let Some(n) = next {
            if matches!(n, Step::Sit) { self.wreck(usize::MAX, now); }
            if matches!(n, Step::Leave) { for p in &mut self.pieces { p.pose = HOME; } }
            (self.step, self.since) = (n, now);
        }
        ui.busy |= moving || next.is_some() || !self.hearts.is_empty() || !self.crumbs.is_empty() || self.pieces.iter().any(|p| matches!(p.now, Now::Falling(..)));
        true
    }

    fn seat(&self) -> R { let (w, h) = self.size(); r((w - SEAT.0) / 2.0, h - SEAT.1 - 14.0, SEAT.0, SEAT.1) }
}

fn stamp(p: &mut Paint, paw: &Sprite, (x, y, turn): (f32, f32, f32), s: f32, alpha: u32) {
    p.sprite(paw, (x * s, y * s), (paw.w as f32 / 2.0, paw.h as f32 / 2.0), turn, (1.0, 1.0), alpha);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i_pezzi_al_loro_posto_ridanno_la_finestra() {
        let seen: Vec<u32> = (0..120 * 90u32).map(|i| i.wrapping_mul(0x5BD1_E995) & 0xFFFFFF).collect();
        let p = |x, y, w, h, rad| Part { at: r(x, y, w, h), rad, hole: 0x112233, prey: false };
        // Uno dentro l'altro, uno mezzo fuori
        let mut s = Show::new(seen.clone(), (120, 90), 1.0, &[p(10.0, 10.0, 80.0, 60.0, 9.0), p(20.0, 20.0, 30.0, 20.0, 6.0), p(100.0, 70.0, 60.0, 60.0, 0.0)], true).unwrap();
        assert_ne!(s.still, seen);
        for q in &mut s.pieces { (q.pose, q.now) = (HOME, Now::Home); }
        s.settle();
        assert!(s.still == seen);
    }
}
