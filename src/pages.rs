//! Le pagine: una funzione per strumento. I clic diventano comandi, eseguiti da main.rs a disegno finito.
use crate::cut;
use crate::disk;
use crate::drag::Load;
use crate::icons as ic;
use crate::icons::P;
use crate::job::{self, Job};
use crate::keys::{self, Combo, Hotkey};
use crate::lock;
use crate::media::{self, Kind};
use crate::peek;
use crate::phone;
use crate::pin;
use crate::qr;
use crate::ui::*;
use crate::update;
use crate::play;
use crate::win;
use std::path::PathBuf;
use std::time::Instant;

pub const YOUTUBE: usize = 0;
pub const CONVERT: usize = 1;
pub const COMPRESS: usize = 2;
pub const PDF: usize = 3;
pub const COLOR: usize = 4;
pub const OCR: usize = 5;
pub const PIN: usize = 6;
pub const QR: usize = 7;
pub const LOCK: usize = 8;
pub const DISK: usize = 9;
pub const SETTINGS: usize = 10;
pub const CUT: usize = 11;
pub const HOME: usize = 12;
pub const PHONE: usize = 13;
pub const PAGES: usize = 14;
/// Non è una pagina: è il lavoro che aggiorna il programma
pub const UPDATE: usize = 14;
/// I gruppi della barra laterale. Ogni strumento può stare in qualsiasi gruppo: decide l'utente.
const GROUPS: [&str; 3] = ["File e video", "Schermo", "Computer"];
/// Ordine iniziale degli strumenti, col loro gruppo
const ORDER: [(usize, usize); 12] = [(YOUTUBE, 0), (CONVERT, 0), (COMPRESS, 0), (CUT, 0), (PDF, 0), (COLOR, 1), (OCR, 1), (PIN, 1), (QR, 1), (PHONE, 2), (LOCK, 2), (DISK, 2)];
/// Le immagini da mettere in un PDF hanno un elenco loro
pub const PICS: usize = 4;

struct Tool { name: &'static str, icon: &'static [P], title: &'static str, sub: &'static str }
fn tools() -> [Tool; PAGES] {
    let t = |name, icon, title, sub| Tool { name, icon, title, sub };
    [
        t("YouTube", ic::CIRCLE_PLAY, "Scarica da YouTube", "Per i tuoi video e per quelli che hai il permesso di scaricare."),
        t("Converti", ic::ARROW_LEFT_RIGHT, "Converti file", "Immagini, video e audio. Gli originali restano come sono."),
        t("Comprimi", ic::SHRINK, "Comprimi", "Video sotto un peso preciso, immagini più leggere."),
        t("PDF", ic::FILE_STACK, "PDF", "Resta tutto sul tuo PC."),
        t("Colore", ic::PIPETTE, "Prendi un colore", "Clicca un punto dello schermo e il codice è già copiato."),
        t("Testo da schermo", ic::SCAN_TEXT, "Testo da schermo", "Dallo schermo o da una foto: il testo finisce negli appunti."),
        t("In primo piano", ic::PIN, "Sempre in primo piano", "Tieni una finestra sopra tutte le altre."),
        t("Codice QR", ic::QR_CODE, "Codice QR", "Creane uno da un link, un testo o il Wi-Fi, oppure leggilo dallo schermo."),
        t("File bloccati", ic::LOCK_KEYHOLE, "Chi blocca il file?", "Quando Windows dice che un file o una cartella è \"in uso\"."),
        t("Pulizia disco", ic::HARD_DRIVE, "Pulizia disco", "Vedi cosa occupa spazio e decidi tu cosa buttare."),
        t("Impostazioni", ic::SETTINGS, "Impostazioni", ""),
        t("Taglia", ic::SCISSORS, "Taglia", "Tieni solo il pezzo che ti serve. L'originale resta com'è."),
        t("Home", ic::HOUSE, "Cosa facciamo?", "Parti da un file oppure scegli uno strumento."),
        t("Telefono", ic::SMARTPHONE, "PC e telefono", "File e testi da una parte all'altra, sulla stessa rete Wi-Fi."),
    ]
}

#[derive(Clone)]
pub enum Cmd {
    AddFiles, PickYtFolder, PasteUrl, Youtube(String), Convert, Compress(String), Pdf(String), Reveal(PathBuf), CopyFiles(Vec<PathBuf>), OpenFolder(PathBuf),
    PickColor, Copy(String), Ocr, OcrFile, Pin(isize, bool), QrCopy(String), QrSave(String), QrRead, OpenUrl(String),
    PickLockFile, PickLockFolder, CloseHolder(lock::Holder), LockAgain,
    PickDisk, ScanDisk(PathBuf), DiskBack, Trash, EmptyBin, CleanTemp, Theme, Autostart(bool), SendTo(bool), RemoveComponents, Quit, GoTo(usize), SaveConfig,
    Record(usize), ClearKey(usize), ResetKeys,
    Do(usize, usize), DropAsk, CopyPrivate(String), PickCut, DropCut, Cut, PlayCut, StopPlay, OpenFile(PathBuf), ToPhone(Vec<PathBuf>), PickAny, PasteAny, OpenBin, GetParts, CheckUpdate, Update, StopUpdate, PhoneOn, PhoneOff, PhoneAdd, NextNet,
}

/// Uno strumento al suo posto: pagina, visibile, gruppo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot { pub page: usize, pub on: bool, pub group: usize }

/// "0,1,x2|4,5|8": la x nasconde, la barretta passa al gruppo dopo.
fn read_tools(v: &str) -> Vec<Slot> {
    let mut out: Vec<Slot> = vec![];
    let natural = |n: usize| ORDER.iter().find(|o| o.0 == n).map(|o| o.1);
    // Fino alla 1.4.1 i gruppi non c'erano: ognuno va nel suo, nell'ordine in cui stava
    let old = !v.contains('|');
    for (g, part) in v.split('|').enumerate() {
        for x in part.split(',') {
            let (n, on) = match x.strip_prefix('x') { Some(n) => (n, false), None => (x, true) };
            let Some((page, own)) = n.parse().ok().and_then(|n| Some((n, natural(n)?))) else { continue };
            if out.iter().all(|t| t.page != page) { out.push(Slot { page, on, group: if old { own } else { g.min(GROUPS.len() - 1) } }); }
        }
    }
    out.sort_by_key(|t| t.group);
    // Strumenti mai visti prima (prima volta o versione nuova): al loro posto naturale
    for (k, &(page, group)) in ORDER.iter().enumerate() {
        if out.iter().any(|t| t.page == page) { continue; }
        let at = ORDER[..k].iter().rev().find_map(|p| out.iter().position(|t| t.page == p.0 && t.group == group)).map_or_else(|| out.partition_point(|t| t.group < group), |i| i + 1);
        out.insert(at, Slot { page, on: true, group });
    }
    out
}

fn write_tools(t: &[Slot]) -> String {
    let part = |g| t.iter().filter(|t| t.group == g).map(|t| format!("{}{}", if t.on { "" } else { "x" }, t.page)).collect::<Vec<_>>().join(",");
    (0..GROUPS.len()).map(part).collect::<Vec<_>>().join("|")
}

/// Lo strumento `n` prende il posto di `to`, anche in un altro gruppo.
fn move_tool(t: &mut Vec<Slot>, n: usize, to: usize) {
    let (Some(i), Some(k)) = (t.iter().position(|t| t.page == n), t.iter().position(|t| t.page == to)) else { return };
    let group = t[k].group;
    let one = t.remove(i);
    t.insert(k, Slot { group, ..one });
}

/// Un posto più su o più giù; dal bordo di un gruppo si passa a quello accanto.
fn step_tool(t: &mut [Slot], i: usize, down: bool) {
    let j = if down { i + 1 } else { i.wrapping_sub(1) };
    if t.get(j).is_some_and(|o| o.group == t[i].group) { t.swap(i, j); }
    else if down { t[i].group = (t[i].group + 1).min(GROUPS.len() - 1); }
    else { t[i].group = t[i].group.saturating_sub(1); }
}

/// Uno strumento preso col mouse, nella barra o nella Home.
pub struct Carry {
    page: usize,
    from: (f32, f32),
    /// Dove è stato preso, rispetto al suo angolo
    grip: (f32, f32),
    bar: bool,
    /// Si è mosso abbastanza: non è un clic
    pub on: bool,
    /// Com'era prima, se si cambia idea con Esc
    before: Vec<Slot>,
}

#[derive(Default)]
pub struct Config {
    pub theme: usize, pub accent: usize, pub yt_audio: usize, pub yt_quality: usize, pub yt_folder: Option<PathBuf>, pub colors: Vec<Color>,
    pub told_tray: bool, pub join_lines: bool, pub private: bool, pub fast_cut: usize,
    /// Strumenti nella barra laterale e nella Home, sempre in ordine di gruppo
    pub tools: Vec<Slot>,
    /// Guarda da solo, una volta al giorno, se è uscita una versione nuova
    pub auto_check: bool,
    pub keys: Vec<(String, Combo)>,
    /// Posizione della finestra: x, y, larghezza, altezza, ingrandita
    pub place: Option<[i32; 5]>,
    /// Ultima volta che GitHub ha risposto (secondi dal 1970) e versione nuova trovata allora
    pub checked: u64,
    pub found: String,
}

fn config_path() -> PathBuf { win::local_data().join("impostazioni.txt") }

impl Config {
    pub fn load() -> Config {
        let mut c = Config { yt_quality: 1, private: true, auto_check: true, ..Default::default() };
        for l in std::fs::read_to_string(config_path()).unwrap_or_default().lines() {
            let Some((k, v)) = l.split_once('=') else { continue };
            match k {
                "tema" => c.theme = v.parse().unwrap_or(0).min(2),
                "colore" => c.accent = v.parse().unwrap_or(0).min(4),
                "riservati" => c.private = v == "1",
                "taglio_veloce" => c.fast_cut = v.parse().unwrap_or(0).min(1),
                "strumenti" => c.tools = read_tools(v),
                "unisci_righe" => c.join_lines = v == "1",
                "finestra" => c.place = v.split(',').filter_map(|x| x.parse().ok()).collect::<Vec<i32>>().try_into().ok(),
                _ if k.starts_with("tasto_") => if let Some(x) = Combo::load(v) { c.keys.push((k[6..].to_string(), x)) },
                "yt_audio" => c.yt_audio = v.parse().unwrap_or(0).min(1),
                "yt_qualita" => c.yt_quality = v.parse().unwrap_or(1).min(3),
                "yt_cartella" if !v.is_empty() => c.yt_folder = Some(v.into()),
                "colori" => c.colors = v.split(',').filter_map(|h| u32::from_str_radix(h, 16).ok()).take(12).collect(),
                "controllo" => c.checked = v.parse().unwrap_or(0),
                "controllo_automatico" => c.auto_check = v != "0",
                "versione_nuova" => c.found = v.to_string(),
                "avviso_tray" => c.told_tray = v == "1",
                _ => {}
            }
        }
        if c.tools.is_empty() { c.reset_tools(); }
        c
    }
    pub fn reset_tools(&mut self) { self.tools = read_tools(""); }
    /// Nasconde o mostra uno strumento. Almeno uno resta sempre.
    pub fn flip_tool(&mut self, page: usize) -> bool {
        let last = self.tools.iter().filter(|t| t.on).count() == 1;
        let Some(t) = self.tools.iter_mut().find(|t| t.page == page && !(t.on && last)) else { return false };
        t.on ^= true;
        true
    }
    pub fn save(&self) {
        let cols: Vec<String> = self.colors.iter().map(|c| format!("{c:06X}")).collect();
        let f = self.yt_folder.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        let mut t = format!("tema={}\ncolore={}\nunisci_righe={}\nyt_audio={}\nyt_qualita={}\nyt_cartella={f}\ncolori={}\navviso_tray={}\n", self.theme, self.accent, self.join_lines as u8, self.yt_audio, self.yt_quality, cols.join(","), self.told_tray as u8);
        t += &format!("riservati={}\ntaglio_veloce={}\nstrumenti={}\n", self.private as u8, self.fast_cut, write_tools(&self.tools));
        if let Some(p) = self.place { t += &format!("finestra={}\n", p.map(|x| x.to_string()).join(",")); }
        t += &format!("controllo={}\ncontrollo_automatico={}\nversione_nuova={}\n", self.checked, self.auto_check as u8, self.found);
        for (k, c) in &self.keys { t += &format!("tasto_{k}={}\n", c.save()); }
        let _ = std::fs::create_dir_all(win::local_data());
        // Prima un file nuovo, poi lo scambio: se salta la corrente le impostazioni restano intere
        let tmp = config_path().with_extension("nuovo");
        if std::fs::write(&tmp, t).is_ok() { let _ = std::fs::rename(tmp, config_path()); }
    }
    pub fn folder(&self) -> PathBuf { self.yt_folder.clone().filter(|p| p.is_dir()).unwrap_or_else(win::downloads) }
}

#[derive(Default)]
pub struct Files { pub v: Vec<PathBuf>, pub note: String }

/// L'invito a lasciare quello che si trascina: frase, nomi con la loro icona, icona dello strumento, da quando.
#[derive(Clone)]
pub struct Invite { say: String, what: String, mark: &'static [P], tool: &'static [P], from: Instant }

impl Invite { pub fn none() -> Invite { Invite { say: String::new(), what: String::new(), mark: ic::FILE, tool: ic::DOWNLOAD, from: Instant::now() } } }

pub struct App {
    pub ui: Ui,
    pub cfg: Config,
    pub page: usize,
    pub cmds: Vec<Cmd>,
    pub jobs: [Job; PAGES + 1],
    pub news: update::Shared,
    /// Versione nuova già scaricata e controllata, in attesa di prendere il posto di questa
    pub ready: Option<PathBuf>,
    /// File in attesa di sapere cosa farne
    pub ask: Option<Load>,
    /// Quello che si sta trascinando sopra la finestra in questo momento
    pub drag: Option<Load>,
    /// Cosa dire mentre lo si trascina. Resta anche dopo, finché sfuma
    pub invite: Invite,
    /// Da quando si vede la schermata attuale, per farla entrare morbida
    pub shown: (u64, Instant),
    pub undo: Option<(usize, Vec<PathBuf>)>,
    pub peek: peek::Shared,
    pub typed: (String, Instant),
    pub clip_link: Option<String>,
    pub pw_show: bool,
    pub drives: Vec<disk::Drive>,
    /// Pulizia: 0 inizio, 1 temporanei, 2 Cestino, 3+n file del gruppo n
    pub disk_sub: usize,
    pub spin: bool,
    /// Riquadro dove far vedere il video
    pub view: R,
    pub cut: cut::Shared,
    pub srv: Option<phone::Server>,
    pub outbox: Vec<PathBuf>,
    /// Quello che è arrivato resta in elenco anche a condivisione spenta
    pub arrived: Vec<phone::Item>,
    pub nets: Vec<(String, std::net::Ipv4Addr)>,
    pub net: usize,
    pub pw_mode: usize,
    pub files: [Files; 5],
    pub fmt: [usize; 3],
    pub side: usize,
    pub level: usize,
    pub mb: usize,
    pub yt_cut: bool,
    pub yt_seen: String,
    pub pdf_mode: usize,
    pub ocr_ready: bool,
    pub wins: Vec<pin::Win>,
    pub qr_mode: usize,
    pub qr_read: Option<String>,
    pub lock_target: Option<PathBuf>,
    pub holders: lock::Shared,
    pub scan: disk::Shared,
    pub quick: disk::QuickShared,
    pub sure: bool,
    pub disk_view: usize,
    pub disk_at: u32,
    pub kids: Option<(u32, Vec<u32>)>,
    pub picked: std::collections::HashSet<PathBuf>,
    pub hotkeys: Vec<Hotkey>,
    pub recording: Option<usize>,
    pub key_note: String,
    pub set_tab: usize,
    pub autostart: bool,
    pub send_to: bool,
    pub parts_size: u64,
    pub born: Instant,
    pub icon: windows::Win32::UI::WindowsAndMessaging::HICON,
    /// Ingrandimento scelto in Windows: 1 al 100%. Quello del disegno (`ui.s`) cresce anche con la finestra
    pub dpi: f32,
    /// Strumento che si sta spostando, e quando se n'è posato uno l'ultima volta
    pub carry: Option<Carry>,
    pub landed: Instant,
    /// La Home fa scegliere quali strumenti vedere
    pub tidy: bool,
    /// Dove sono disegnati gli strumenti, per il menu del tasto destro
    pub spots: Vec<(usize, R)>,
}

pub const SIDE: f32 = 212.0;
pub const MB: [u32; 4] = [10, 25, 50, 100];
pub const SIDES: [u32; 4] = [0, 1920, 1280, 800];

pub fn color_edit() -> u32 { id("col", 0) }

/// #F80, FF8800, "255, 136, 0" o rgb(255, 136, 0).
fn parse_color(t: &str) -> Option<Color> {
    let t = t.trim().to_lowercase();
    let h = t.trim_start_matches('#');
    if h.is_ascii() && h.bytes().all(|b| b.is_ascii_hexdigit()) {
        let v = u32::from_str_radix(h, 16).ok()?;
        if h.len() == 6 { return Some(v); }
        if h.len() == 3 { return Some((v >> 8) * 0x110000 | (v >> 4 & 15) * 0x1100 | (v & 15) * 0x11); }
        return None;
    }
    if t.starts_with("hsl") { return None; }
    let n: Vec<u32> = t.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).map(|x| x.parse().ok()).collect::<Option<_>>()?;
    match n[..] { [r, g, b] if r < 256 && g < 256 && b < 256 => Some(r << 16 | g << 8 | b), _ => None }
}

/// Dati di un programma installato: cancellarli può rompere qualcosa.
fn serves(p: &std::path::Path) -> bool {
    let d = p.parent().map(|d| d.display().to_string().to_lowercase()).unwrap_or_default();
    d.contains("\\appdata\\") && !d.contains("\\temp")
}

/// Con la finestra grande cresce tutto insieme, a passi del 5%: più leggibile e senza mezzo schermo vuoto.
fn zoom(w: f32, h: f32) -> f32 {
    let k = (w / 1000.0).min(h / 680.0);
    ((1.0 + (k - 1.0) * 0.6).clamp(1.0, 1.6) * 20.0).floor() / 20.0
}

fn names(v: &[PathBuf]) -> String {
    match v { [p] => win::file_name(p), v => format!("{} elementi: {}", v.len(), v.iter().take(3).map(|p| win::file_name(p)).collect::<Vec<_>>().join(", ")) }
}

/// Posizione dell'azione numero n, su due colonne.
fn tile_at(c: R, n: usize) -> R {
    let w = (c.w - 12.0) / 2.0;
    r(c.x + (n % 2) as f32 * (w + 12.0), 98.0 + (n / 2) as f32 * 88.0, w, 76.0)
}

/// Una cartella vale per i file che contiene (solo il primo livello).
pub fn expand(list: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out = vec![];
    for p in list {
        if p.is_dir() {
            let mut v: Vec<PathBuf> = std::fs::read_dir(&p).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.is_file() && (media::kind(p).is_some() || win::ext(p) == "pdf")).collect()).unwrap_or_default();
            v.sort();
            out.extend(v);
        } else if p.is_file() { out.push(p); }
    }
    out
}

pub fn url_edit() -> u32 { id("yt-url", 0) }
pub fn ocr_edit() -> u32 { id("ocr-text", 0) }

impl App {
    pub fn common_kind(&self, page: usize) -> Option<Kind> {
        // Video e audio insieme si possono convertire solo in audio
        let k: Vec<Kind> = self.files[page].v.iter().filter_map(|p| media::kind(p)).collect();
        if k.is_empty() { None } else if k.contains(&Kind::Audio) { Some(Kind::Audio) } else { Some(k[0]) }
    }

    pub fn formats(&self) -> (&'static [&'static str], usize) {
        let k = self.common_kind(CONVERT).unwrap_or(Kind::Image);
        (media::formats(k), k as usize)
    }

    /// L'elenco di file della pagina aperta.
    pub fn slot(&self) -> usize { if self.page == PDF && self.pdf_mode == 3 { PICS } else { self.page } }

    fn fits(&self, slot: usize, p: &std::path::Path, first: Option<Kind>) -> bool {
        let k = media::kind(p);
        match slot {
            PDF => win::ext(p) == "pdf",
            PICS => k == Some(Kind::Image),
            COMPRESS => matches!(k, Some(Kind::Image | Kind::Video)) && (first.is_none() || first == k),
            CONVERT => k.is_some() && (first.is_none() || (first == Some(Kind::Image)) == (k == Some(Kind::Image))),
            _ => false,
        }
    }

    /// La pagina aperta prende volentieri questi file?
    fn takes(&self, l: &Load) -> bool {
        if self.ask.is_some() { return false; }
        let Load::Files(v) = l else { return self.page == YOUTUBE };
        let all = expand(v.clone());
        if all.is_empty() { return false; }
        match self.page {
            CONVERT | COMPRESS | PDF => { let s = self.slot(); all.iter().all(|p| self.fits(s, p, None)) }
            PHONE => true,
            CUT => all.len() == 1 && matches!(media::kind(&all[0]), Some(Kind::Video | Kind::Audio)) && !self.jobs[CUT].running(),
            OCR => all.len() == 1 && media::kind(&all[0]) == Some(Kind::Image) && !self.jobs[OCR].running(),
            LOCK => v.len() == 1,
            DISK => v.len() == 1 && v[0].is_dir() && !self.jobs[DISK].running(),
            _ => false,
        }
    }

    /// Qualcosa arrivato da fuori: se la pagina aperta lo vuole lo prende, altrimenti chiede cosa farne.
    pub fn route(&mut self, l: Load, always_ask: bool) {
        if !always_ask && self.takes(&l) {
            let Load::Files(v) = l else { self.ask = Some(l); self.cmds.push(Cmd::Do(self.page, 0)); return };
            match self.page {
                PHONE => self.share(expand(v)),
                CUT | LOCK | OCR | DISK => { self.ask = Some(Load::Files(v)); self.cmds.push(Cmd::Do(self.page, 0)); }
                _ => { let s = self.slot(); self.add(s, v); }
            }
            return;
        }
        self.ask = Some(l);
    }

    /// Qualcosa è arrivato sopra la finestra: la pagina resta dov'è e un invito dice cosa succede a lasciarlo.
    pub fn greet(&mut self, l: Load) {
        let (what, mark) = match &l { Load::Link(u) => (u.clone(), ic::LINK), Load::Files(v) => (names(v), if v.iter().all(|p| p.is_dir()) { ic::FOLDER } else { ic::FILE }) };
        let mine = self.takes(&l);
        let say = if !mine { "Rilascia, poi scegli cosa farne".to_string() } else { match self.page {
            YOUTUBE => "Rilascia per scaricare".into(),
            LOCK => "Rilascia per vedere chi lo blocca".into(),
            CUT => "Rilascia per tagliare".into(),
            OCR => "Rilascia per leggere il testo".into(),
            DISK => "Rilascia per vedere cosa occupa spazio".into(),
            PHONE => "Rilascia per mandare al telefono".into(),
            p => format!("Rilascia per aggiungere a {}", tools()[p].name),
        } };
        self.invite = Invite { say, what, mark, tool: if mine { tools()[self.page].icon } else { ic::DOWNLOAD }, from: Instant::now() };
        self.drag = Some(l);
    }

    /// Mentre si trascina, tutta la pagina `a` diventa un solo riquadro: si lascia dove si vuole.
    /// Quella sotto sparisce del tutto, perché il suo "Trascina qui" indicherebbe un altro posto.
    fn invitation(&mut self, a: R, k: f32) {
        let th = self.ui.th;
        let Invite { say, what, mark, tool, from } = self.invite.clone();
        let time = self.ui.clock(from);
        self.ui.veil(a, th.bg, k);
        self.ui.fade(k);
        let out = 14.0 + (1.0 - k) * 10.0;
        let z = a.inset(out, out);
        let bg = mix(th.bg, th.acc_soft, 0.4);
        self.ui.round(z, 16.0, Some(bg), None);
        self.ui.dashed(z, 16.0, th.acc_text, 2.0, time * 1.6);
        // Lo strumento che lo aspetta, con due onde che si allargano piano
        let (cx, cy) = (a.x + a.w / 2.0, a.y + a.h / 2.0 - 50.0 + (1.0 - k) * 14.0);
        let disc = |q: f32| r(cx - q, cy - q, 2.0 * q, 2.0 * q);
        for n in [0.0, 0.5] {
            let w = (time / 2.4 + n).fract();
            self.ui.fade(k * 0.22 * (1.0 - w));
            self.ui.round(disc(40.0 + 38.0 * w), 80.0, Some(th.acc), None);
        }
        self.ui.fade(k);
        self.ui.round(disc(40.0), 40.0, Some(th.acc), None);
        self.ui.icon(tool, cx - 17.0, cy - 17.0, 34.0, 0xFFFFFF);
        self.ui.text(r(z.x + 20.0, cy + 74.0, z.w - 40.0, 32.0), &say, 21.0, 600, mix(bg, th.text, k), Align::Center);
        // Cosa si ha in mano
        let w = (self.ui.width(&what, 14.0, 400).ceil() + 58.0).min(z.w - 60.0);
        let p = r(cx - w / 2.0, cy + 118.0, w, 36.0);
        self.ui.round(p, 18.0, Some(th.card), Some((th.line, 1.0)));
        self.ui.icon(mark, p.x + 15.0, p.y + 10.0, 16.0, th.muted);
        self.ui.text(r(p.x + 39.0, p.y, p.w - 54.0, p.h), &what, 14.0, 400, mix(th.card, th.text, k), Align::Left);
        self.ui.fade(1.0);
    }

    pub fn share(&mut self, f: Vec<PathBuf>) {
        if let Some(s) = &self.srv { s.add(f); } else { for p in f { if !self.outbox.contains(&p) { self.outbox.push(p); } } }
    }

    /// Le azioni sensate per quello che è arrivato: (titolo, spiegazione, icona, pagina, modalità).
    fn choices(l: &Load) -> Vec<(&'static str, &'static str, &'static [P], usize, usize)> {
        let list = match l {
            Load::Link(u) => return vec![
                if peek::is_youtube(u) { ("Scarica il video", "MP4 o MP3, anche solo un pezzo", ic::CIRCLE_PLAY, YOUTUBE, 0) } else { ("Prova a scaricarlo", "Funziona con molti siti di video", ic::DOWNLOAD, YOUTUBE, 0) },
                ("Crea un codice QR", "Da stampare o far inquadrare", ic::QR_CODE, QR, 0),
                ("Manda al telefono", "Lo apri lì inquadrando un QR", ic::SMARTPHONE, PHONE, 1),
            ],
            Load::Files(v) => v,
        };
        let f = expand(list.clone());
        let one = f.len() == 1;
        let folder = list.len() == 1 && list[0].is_dir();
        let k: Vec<Option<Kind>> = f.iter().map(|p| media::kind(p)).collect();
        let all = |x: Kind| !k.is_empty() && k.iter().all(|y| *y == Some(x));
        let mut v: Vec<(&str, &str, &[P], usize, usize)> = vec![];
        if !f.is_empty() && f.iter().all(|p| win::ext(p) == "pdf") {
            if one { v.push(("Dividi", "Estrai le pagine che ti servono", ic::FILE_STACK, PDF, 1)); } else { v.push(("Unisci", "Un solo PDF, nell'ordine che vuoi", ic::FILE_STACK, PDF, 0)); }
            v.push(("Alleggerisci", "Più facile da mandare", ic::SHRINK, PDF, 2));
            v.push(("Password", "Mettila o toglila", ic::KEY_ROUND, PDF, 4));
        } else if all(Kind::Image) {
            v.push(("Converti", "Altro formato o altra misura", ic::ARROW_LEFT_RIGHT, CONVERT, 0));
            v.push(("Comprimi", "Stessa foto, meno peso", ic::SHRINK, COMPRESS, 0));
            v.push(("Metti in un PDF", "Una pagina per immagine", ic::FILE_STACK, PDF, 3));
            if one { v.push(("Leggi il testo", "Da una foto o uno screenshot", ic::SCAN_TEXT, OCR, 0)); }
        } else if all(Kind::Video) {
            if one { v.push(("Taglia", "Tieni solo un pezzo", ic::SCISSORS, CUT, 0)); }
            v.push(("Comprimi", "Sotto il peso che decidi tu", ic::SHRINK, COMPRESS, 0));
            v.push(("Converti", "Altro formato, GIF o solo l'audio", ic::ARROW_LEFT_RIGHT, CONVERT, 0));
        } else if !k.is_empty() && k.iter().all(|x| matches!(x, Some(Kind::Audio | Kind::Video))) {
            if one { v.push(("Taglia", "Tieni solo un pezzo", ic::SCISSORS, CUT, 0)); }
            v.push(("Converti", "MP3, WAV, M4A e altri", ic::ARROW_LEFT_RIGHT, CONVERT, 0));
        }
        if !f.is_empty() { v.push(("Manda al telefono", "Lo scarichi inquadrando un QR", ic::SMARTPHONE, PHONE, 0)); }
        if folder { v.push(("Vedi cosa occupa spazio", "Le cartelle e i file più grandi", ic::HARD_DRIVE, DISK, 0)); }
        if list.len() == 1 { v.push((if folder { "Vedi chi la blocca" } else { "Vedi chi lo blocca" }, "Se Windows dice che è in uso", ic::LOCK_KEYHOLE, LOCK, 0)); }
        v
    }

    fn sheet(&mut self, c: R) {
        let th = self.ui.th;
        let Some(l) = self.ask.clone() else { return };
        self.ui.text(r(c.x, 24.0, c.w, 34.0), "Cosa ci faccio?", 23.0, 600, th.text, Align::Left);
        let what = match &l {
            Load::Link(u) => u.clone(),
            Load::Files(v) => names(v),
        };
        self.ui.path_text(r(c.x, 57.0, c.w, 22.0), &what, 14.0, th.muted);
        let v = Self::choices(&l);
        let start = self.shown.1;
        for (n, (t, sub, icon, page, mode)) in v.iter().enumerate() {
            let a = tile_at(c, n);
            // Entrano uno dopo l'altro, in fretta
            let e = self.ui.since(start, 40.0 + n as f32 * 35.0, 190.0);
            if self.ui.tile(id("ask", n), a, icon, t, sub, e, false) { self.cmds.push(Cmd::Do(*page, *mode)); }
        }
        let y = tile_at(c, v.len().div_ceil(2) * 2).y + 6.0;
        if self.btn(id("ask-no", 0), c.x, y, 38.0, "Niente, lascia stare", None).0 { self.cmds.push(Cmd::DropAsk); }
    }

    /// Aggiunge file trascinati, incollati o scelti, tenendo solo quelli adatti allo strumento.
    pub fn add(&mut self, slot: usize, list: Vec<PathBuf>) {
        let job = &self.jobs[if slot == PICS { PDF } else { slot }];
        if job.running() { return; }
        job.clear();
        if self.undo.as_ref().is_some_and(|u| u.0 == slot) { self.undo = None; }
        let mut refused = 0;
        let before = self.files[slot].v.len();
        for p in expand(list) {
            let first = self.files[slot].v.first().and_then(|p| media::kind(p));
            if !self.fits(slot, &p, first) { refused += 1; } else if !self.files[slot].v.contains(&p) { self.files[slot].v.push(p); }
        }
        self.files[slot].note = match (refused, slot) {
            (0, _) => String::new(),
            (_, PDF) => "Qui vanno solo PDF: gli altri file li ho lasciati fuori.".into(),
            (_, PICS) => "Qui vanno solo immagini: gli altri file li ho lasciati fuori.".into(),
            (_, COMPRESS) => "Solo immagini o solo video, non insieme: gli altri li ho lasciati fuori.".into(),
            _ => "Immagini separate da video e audio: gli altri file li ho lasciati fuori.".into(),
        };
        if slot == CONVERT && before == 0 && !self.files[slot].v.is_empty() {
            // Da JPG a JPG non serve a nessuno: propone il primo formato diverso
            let (f, k) = self.formats();
            let same = |n: &str| self.files[slot].v.iter().all(|p| win::ext(p).replace("jpeg", "jpg") == n.to_lowercase());
            if same(f[self.fmt[k]]) { let other = if k == 1 { f.iter().position(|n| *n == "MP3") } else { None };
                if let Some(i) = other.or_else(|| f.iter().position(|n| !same(n))) { self.fmt[k] = i; } }
        }
    }

    pub fn frame(&mut self, w: i32, h: i32, input: Input) {
        let s = self.dpi * zoom(w as f32 / self.dpi, h as f32 / self.dpi);
        if (s - self.ui.s).abs() > 0.001 || self.icon.is_invalid() {
            self.ui.set_scale(s);
            win::free_icon(std::mem::replace(&mut self.icon, win::logo((30.0 * s).round() as i32)));
        }
        self.ui.begin(w, h, input);
        self.spin = false;
        self.spots.clear();
        let (fw, fh) = (w as f32 / self.ui.s, h as f32 / self.ui.s);
        self.sidebar(fh);
        let cw = (fw - SIDE - 64.0).min(1240.0);
        let c = r(SIDE + (fw - SIDE - cw) / 2.0, 0.0, cw, fh);
        let th = self.ui.th;
        let sheet = self.ask.is_some();
        // Schermata nuova: entra salendo di pochi pixel, in meno di due decimi
        let scan = self.page == DISK && self.scan.lock().unwrap().is_some();
        let key = if sheet { 999 } else { self.page as u64 | (self.set_tab as u64) << 8 | (self.disk_sub as u64) << 16 | (scan as u64) << 40 };
        if key != self.shown.0 { self.shown = (key, self.ui.now); }
        let t = self.ui.since(self.shown.1, 0.0, 190.0);
        let k = self.ui.anim(id("invito", 0), self.drag.is_some() as u32 as f32, 170.0);
        let cover = k > 0.01;
        self.ui.hold = t < 1.0 || cover;
        self.ui.dy = (1.0 - t) * 10.0;
        if sheet { self.sheet(c); } else {
            let t = &tools()[self.page];
            self.ui.text(r(c.x, 24.0, c.w, 34.0), t.title, 23.0, 600, th.text, Align::Left);
            self.ui.text(r(c.x, 57.0, c.w, 22.0), t.sub, 14.0, 400, th.muted, Align::Left);
            let body = r(c.x, 98.0, c.w, fh - 98.0 - 24.0);
            match self.page {
                HOME => self.home(body),
                YOUTUBE => self.youtube(body),
                CONVERT => self.convert(body),
                COMPRESS => self.compress(body),
                PDF => self.pdf(body),
                COLOR => self.color(body),
                OCR => self.ocr(body),
                PIN => self.pins(body),
                QR => self.qr(body),
                LOCK => self.locks(body),
                DISK => self.disk(body),
                CUT => self.cutter(body),
                PHONE => self.phone(body),
                _ => self.settings(r(body.x, body.y, body.w.min(900.0), body.h)),
            }
        }
        self.ui.dy = 0.0;
        self.ui.veil(r(SIDE, 0.0, fw - SIDE, fh), th.bg, 1.0 - t);
        if cover {
            self.invitation(r(SIDE, 0.0, fw - SIDE, fh), k);
        }
        self.ui.end();
    }

    fn home(&mut self, b: R) {
        let th = self.ui.th;
        let start = self.shown.1;
        let shown: Vec<Slot> = self.cfg.tools.iter().filter(|t| t.on || self.tidy).copied().collect();
        let rows = shown.len().div_ceil(4).max(1) as f32;
        let link = if self.clip_link.is_some() { 68.0 } else { 0.0 };
        let zh = (b.h - link - 38.0 - rows * 90.0).clamp(130.0, 190.0).max((b.h * 0.38).min(300.0));
        let z = r(b.x, b.y, b.w, zh);
        self.ui.round(z, 14.0, Some(th.card), None);
        self.ui.dashed(z, 14.0, mix(th.line, th.muted, 0.5), 2.0, 0.0);
        let m = z.y + z.h / 2.0;
        self.ui.text(r(z.x, m - 50.0, z.w, 28.0), "Trascina qui un file, una cartella o un link", 17.0, 600, th.text, Align::Center);
        self.ui.text(r(z.x, m - 22.0, z.w, 22.0), "Ti mostro subito cosa ci puoi fare", 14.0, 400, th.muted, Align::Center);
        let cx = z.x + z.w / 2.0;
        if self.ui.primary(id("home", 0), r(cx - 146.0, m + 12.0, 146.0, 40.0), "Scegli file", Some(ic::FOLDER_OPEN), true) { self.cmds.push(Cmd::PickAny); }
        if self.ui.button(id("home", 1), r(cx + 10.0, m + 12.0, 136.0, 40.0), "Incolla", Some(ic::CLIPBOARD_PASTE)) { self.cmds.push(Cmd::PasteAny); }
        let mut y = z.bottom() + 12.0;
        if self.clip_link.is_some() {
            let a = r(b.x, y, b.w, 56.0);
            self.ui.round(a, 10.0, Some(th.acc_soft), None);
            self.ui.icon(ic::LINK, a.x + 18.0, a.y + 18.0, 20.0, th.acc_text);
            self.ui.text(r(a.x + 52.0, a.y, a.w - 230.0, a.h), "Hai copiato un link di YouTube", 14.0, 400, th.text, Align::Left);
            if self.ui.primary(id("home", 2), r(a.right() - 130.0, a.y + 9.0, 92.0, 38.0), "Scarica", None, true) { if let Some(u) = self.clip_link.take() { self.ask = Some(Load::Link(u)); self.cmds.push(Cmd::Do(YOUTUBE, 0)); } }
            if self.ui.icon_button(id("home", 3), r(a.right() - 34.0, a.y + 13.0, 30.0, 30.0), ic::X, true) { self.clip_link = None; }
            y += link;
        }
        self.head(b.x, y + 4.0, "Strumenti");
        let hidden = self.cfg.tools.iter().filter(|t| !t.on).count();
        let label = match (self.tidy, hidden) { (true, _) => "Fatto".to_string(), (_, 0) => "Personalizza".into(), (_, 1) => "Personalizza (1 nascosto)".into(), (_, n) => format!("Personalizza ({n} nascosti)") };
        let bw = self.ui.width(&label, 14.0, if self.tidy { 600 } else { 400 }).ceil() + 28.0;
        let at = r(b.right() - bw, y - 1.0, bw, 30.0);
        if self.tidy {
            self.ui.text(r(b.x + 84.0, y + 4.0, at.x - b.x - 96.0, 20.0), "Trascina per spostare, clicca per nascondere o mostrare", 13.0, 400, th.muted, Align::Left);
            if self.ui.primary(id("tidy", 0), at, &label, None, true) { self.tidy = false; }
        } else if self.ui.button(id("tidy", 0), at, &label, None) { self.tidy = true; }
        y += 38.0;
        let w = (b.w - 36.0) / 4.0;
        let h = ((b.bottom() - y) / rows - 10.0).clamp(56.0, 120.0);
        let all = tools();
        let slots: Vec<(usize, R)> = shown.iter().enumerate().map(|(k, t)| (t.page, r(b.x + (k % 4) as f32 * (w + 12.0), y + (k / 4) as f32 * (h + 10.0), w, h))).collect();
        let held = self.carry(&slots, false);
        let mut flip = None;
        // Quello in mano si disegna per ultimo, sopra gli altri
        for top in [false, true] {
            for (k, &(n, a)) in slots.iter().enumerate().filter(|(_, s)| (held == Some(s.0)) == top) {
                let a = self.glide(n, a, false);
                let e = self.ui.since(start, 30.0 + k as f32 * 14.0, 180.0);
                let click = self.ui.tile(id("home-t", n), a, all[n].icon, all[n].name, "", e, top);
                if self.tidy {
                    let on = shown[k].on;
                    if !on { self.ui.veil(a, th.bg, 0.6); }
                    self.ui.icon(if on { ic::EYE } else { ic::EYE_OFF }, a.right() - 24.0, a.y + 8.0, 16.0, if on { th.muted } else { th.text });
                }
                if click && held.is_none() { if self.tidy { flip = Some(n); } else { self.cmds.push(Cmd::GoTo(n)); } }
            }
        }
        if flip.is_some_and(|n| self.cfg.flip_tool(n)) { self.cmds.push(Cmd::SaveConfig); }
    }

    /// Prendere uno strumento e portarlo altrove: gli altri si spostano per fargli posto. Ritorna quello in mano.
    fn carry(&mut self, slots: &[(usize, R)], bar: bool) -> Option<usize> {
        self.spots.extend(slots);
        let m = self.ui.mouse();
        if self.ui.input.press {
            if let Some((n, a)) = slots.iter().find(|s| s.1.has(m)) {
                self.carry = Some(Carry { page: *n, from: m, grip: (m.0 - a.x, m.1 - a.y), bar, on: false, before: vec![] });
            }
        }
        let c = self.carry.as_mut().filter(|c| c.bar == bar)?;
        if !c.on && (m.0 - c.from.0).hypot(m.1 - c.from.1) > 6.0 && m.0 >= 0.0 {
            c.on = true;
            c.before = self.cfg.tools.clone();
        }
        let held = c.on.then_some(c.page);
        if let Some(n) = held {
            // Nella barra conta solo l'altezza
            let p = if bar { (slots[0].1.x + 1.0, m.1) } else { m };
            if let Some((to, _)) = slots.iter().find(|s| s.0 != n && s.1.has(p)) { move_tool(&mut self.cfg.tools, n, *to); }
        }
        if self.ui.input.release {
            if held.is_some() { self.cmds.push(Cmd::SaveConfig); self.landed = self.ui.now; }
            self.carry = None;
        }
        held
    }

    /// Esc mentre si sposta: torna tutto com'era. false se non si stava spostando niente.
    pub fn put_back(&mut self) -> bool {
        let Some(c) = self.carry.take_if(|c| c.on) else { return false };
        self.cfg.tools = c.before;
        self.landed = Instant::now();
        self.ui.let_go();
        true
    }

    /// Dove disegnare uno strumento: in mano segue il mouse, gli altri scivolano al loro posto.
    fn glide(&mut self, n: usize, a: R, bar: bool) -> R {
        let (ix, iy) = (id("glide-x", n * 2 + bar as usize), id("glide-y", n * 2 + bar as usize));
        let m = self.ui.mouse();
        if let Some(c) = self.carry.as_ref().filter(|c| c.on && c.page == n && c.bar == bar) {
            let at = r(if bar { a.x } else { m.0 - c.grip.0 }, m.1 - c.grip.1, a.w, a.h);
            self.ui.set_anim(ix, at.x);
            self.ui.set_anim(iy, at.y);
            return at;
        }
        // Fuori dagli spostamenti il posto è quello e basta: la finestra ridimensionata non deve ondeggiare
        if !self.carry.as_ref().is_some_and(|c| c.on) && (self.ui.now - self.landed).as_millis() > 400 {
            self.ui.set_anim(ix, a.x);
            self.ui.set_anim(iy, a.y);
            return a;
        }
        r(self.ui.anim(ix, a.x, 130.0), self.ui.anim(iy, a.y, 130.0), a.w, a.h)
    }

    fn sidebar(&mut self, h: f32) {
        // In cima il logo, che è anche il pulsante della Home
        const LOGO: R = R { x: 10.0, y: 10.0, w: SIDE - 20.0, h: 46.0 };
        const FOOT: f32 = 44.0;
        let th = self.ui.th;
        self.ui.fill(r(0.0, 0.0, SIDE, h), th.side);
        let all = tools();
        let shown: Vec<Slot> = self.cfg.tools.iter().filter(|t| t.on).copied().collect();
        let groups = (0..GROUPS.len()).filter(|&g| shown.iter().any(|t| t.group == g)).count();
        // Ogni titolo sta vicino alle sue voci e lontano da quelle sopra. Righe, titoli e stacchi crescono insieme
        // con la finestra, a pixel interi: mezzi pixel qua e là farebbero sembrare un gruppo più stretto di un altro
        let (n, g, s) = (shown.len() as f32, groups as f32, self.ui.s);
        let (tight, wide) = ((30.0, 20.0, 18.0), (34.0, 22.0, 24.0));
        let need = |(row, title, gap): (f32, f32, f32)| n * row + g * (title + gap) + gap + 6.0;
        let k = ((h - LOGO.bottom() - FOOT - need(tight)) / (need(wide) - need(tight))).clamp(-1.0, 1.0);
        let size = |a: f32, b: f32| ((a + (b - a) * k) * s).floor() / s;
        let (step, title, gap) = (size(tight.0, wide.0), size(tight.1, wide.1), size(tight.2, wide.2));
        let row = |y: f32| r(10.0, y, SIDE - 20.0, step - 2.0);
        let mut y = LOGO.bottom();
        let (mut slots, mut heads) = (vec![], vec![]);
        for (k, t) in shown.iter().enumerate() {
            if k == 0 || shown[k - 1].group != t.group {
                heads.push((GROUPS[t.group], r(22.0, y + gap, SIDE - 32.0, title - 2.0)));
                y += gap + title;
            }
            slots.push((t.page, row(y)));
            y += step;
        }
        let held = self.carry(&slots, true);
        let mut places: Vec<(usize, R)> = vec![(HOME, LOGO)];
        for (n, a) in slots { places.push((n, self.glide(n, a, true))); }
        // Il separatore sta a metà dello stacco, così non pesa sull'ultimo gruppo
        self.ui.fill(r(22.0, h - 10.0 - step - (gap + 6.0) / 2.0, SIDE - 44.0, 1.0), th.line);
        places.push((SETTINGS, row(h - 10.0 - step)));
        // Quello in mano si disegna per ultimo, sopra gli altri
        places.sort_by_key(|p| held == Some(p.0));
        let sheet = self.ask.is_some();
        // Prima gli sfondi del mouse: l'evidenziatore ci passa sopra, o la riga appena scelta lo coprirebbe
        let mut under = vec![];
        for &(n, a) in &places {
            let i = id("nav", n);
            let (over, _, click) = self.ui.hit(i, a);
            let hv = self.ui.hover(i, over && !(self.page == n && !sheet) && held.is_none());
            if hv > 0.01 && held != Some(n) { self.ui.round(a, 8.0, Some(mix(th.side, th.hover, hv)), None); }
            under.push((hv, click));
        }
        // L'evidenziatore scorre fino alla voce scelta
        if let Some(&(_, a)) = places.iter().find(|p| p.0 == self.page) {
            if held.is_some() { self.ui.set_anim(id("nav-qui", 0), a.y); }
            let y = self.ui.anim(id("nav-qui", 0), a.y, 190.0);
            let a = r(a.x, a.y, a.w, self.ui.anim(id("nav-qui", 2), a.h, 190.0));
            // Sotto il logo un grigio: sul rosso il coltellino si perderebbe
            let soft = mix(th.acc_soft, th.hover, self.ui.anim(id("nav-qui", 3), (self.page == HOME) as u32 as f32, 190.0));
            let v = self.ui.anim(id("nav-qui", 1), !sheet as u32 as f32, 150.0);
            if v > 0.01 { self.ui.round(r(a.x, y, a.w, a.h), 8.0, Some(mix(th.side, soft, v)), None); }
        }
        for (t, a) in heads { self.ui.text(a, t, 12.0, 600, th.muted, Align::Left); }
        let fresh = self.news.lock().unwrap().next.is_some();
        for ((n, a), (hv, click)) in places.into_iter().zip(under) {
            let t = &all[n];
            let i = id("nav", n);
            let on = self.page == n && !sheet;
            if held == Some(n) { self.ui.round(a, 8.0, Some(if on { th.acc_soft } else { th.hover }), Some((th.acc_text, 1.0))); }
            let v = self.ui.anim(i ^ 0x44, on as u32 as f32, 150.0);
            if n == HOME {
                // Logo e nome incolonnati con le icone e le scritte sotto
                self.ui.app_icon(a.x + 6.0, a.y + 8.0, 30.0, self.icon);
                self.ui.text(r(a.x + 42.0, a.y + 4.0, a.w - 50.0, 21.0), "Multi-Tool", 15.0, 600, th.text, Align::Left);
                self.ui.text(r(a.x + 42.0, a.y + 24.0, a.w - 50.0, 17.0), t.name, 12.0, 400, mix(th.muted, th.acc_text, v), Align::Left);
            } else {
                self.ui.icon(t.icon, a.x + 12.0, a.y + (a.h - 18.0) / 2.0, 18.0, mix(th.muted, th.acc_text, v));
                self.ui.text(r(a.x + 42.0, a.y, a.w - 64.0, a.h), t.name, 14.0, 400, mix(mix(th.text, th.muted, 0.3), th.text, v.max(hv)), Align::Left);
            }
            if self.jobs[n].running() || (n == PHONE && self.srv.is_some()) || (n == SETTINGS && fresh) { self.ui.round(r(a.right() - 18.0, a.y + a.h / 2.0 - 4.0, 8.0, 8.0), 4.0, Some(th.acc_text), None); }
            if self.ui.show_focus && self.ui.focus == i { self.ui.round(a, 8.0, None, Some((th.text, 2.0))); }
            if click && held.is_none() { self.cmds.push(Cmd::GoTo(n)); }
        }
    }

    /// Titoletto sopra un controllo.
    fn head(&mut self, x: f32, y: f32, t: &str) { let c = self.ui.th.text; self.ui.text(r(x, y, 300.0, 20.0), t, 14.0, 600, c, Align::Left); }

    /// Bottone largo quanto serve. Ritorna (cliccato, dove finisce).
    fn btn(&mut self, i: u32, x: f32, y: f32, h: f32, t: &str, icon: Option<&'static [P]>) -> (bool, f32) {
        let w = self.ui.width(t, 14.0, 400).ceil() + if icon.is_some() { 57.0 } else { 32.0 };
        (self.ui.button(i, r(x, y, w, h), t, icon), x + w)
    }

    /// Bottone principale + avanzamento + esito con i passi successivi. Occupa 146 px in altezza.
    fn action(&mut self, a: R, label: &str, icon: &'static [P], enabled: bool) -> bool {
        let th = self.ui.th;
        let job = self.jobs[self.page].clone();
        let st = job.state();
        if st.running {
            self.ui.text(r(a.x, a.y, a.w - 110.0, 24.0), &st.text, 14.0, 400, th.text, Align::Left);
            let bar = r(a.x, a.y + 32.0, a.w - 110.0, 6.0);
            if st.progress >= 0.0 { self.ui.progress(bar, st.progress); } else {
                self.ui.round(bar, 3.0, Some(th.line), None);
                self.spin = true;
                let k = 0.5 - 0.5 * ((self.ui.now - self.born).as_secs_f32() * 0.55 * std::f32::consts::TAU).cos();
                self.ui.round(r(bar.x + (bar.w - 90.0) * k, bar.y, 90.0, bar.h), 3.0, Some(th.acc), None);
            }
            if self.ui.button(id("cancel", self.page), r(a.right() - 94.0, a.y + 3.0, 94.0, 36.0), "Annulla", None) { job.cancel(); }
            return false;
        }
        let bw = self.ui.width(label, 14.0, 600).ceil() + 64.0;
        let go = !label.is_empty() && self.ui.primary(id("go", self.page), r(a.x, a.y, bw, 42.0), label, Some(icon), enabled);
        // L'esito sfuma dentro quando arriva
        let e = self.ui.anim(id("esito", self.page), !st.text.is_empty() as u32 as f32, 240.0);
        if st.text.is_empty() { return go; }
        let c = r(a.x, a.y + 54.0, a.w, 90.0);
        let (ic_, col) = if st.error { (ic::TRIANGLE_ALERT, th.err) } else if st.text == job::CANCELLED { (ic::X, th.muted) } else { (ic::CHECK, th.ok) };
        if let Some(f) = st.files.first().cloned() {
            self.ui.card(c);
            self.ui.icon(ic_, c.x + 14.0, c.y + 13.0, 18.0, col);
            self.ui.text(r(c.x + 42.0, c.y + 8.0, c.w - 54.0, 28.0), &st.text, 14.0, 400, th.text, Align::Left);
            // Dove è finito, senza doverlo cercare
            let tx = c.x + 42.0 + self.ui.width(&st.text, 14.0, 400).ceil() + 14.0;
            if let Some(d) = f.parent().filter(|_| c.right() - tx > 130.0) { self.ui.path_text(r(tx, c.y + 8.0, c.right() - tx - 14.0, 28.0), &d.display().to_string(), 13.0, th.muted); }
            let (y, mut x) = (c.y + 44.0, c.x + 12.0);
            let many = st.files.len() > 1;
            let mut act = None;
            if !many { let (k, n) = self.btn(id("r-open", 0), x, y, 34.0, "Apri", None); x = n + 8.0; if k { act = Some(Cmd::OpenFile(f.clone())); } }
            let (k, n) = self.btn(id("r-dir", 0), x, y, 34.0, "Mostra nella cartella", None); x = n + 8.0;
            if k { act = Some(Cmd::Reveal(f.clone())); }
            let (k, n) = self.btn(id("r-copy", 0), x, y, 34.0, "Copia", None); x = n + 8.0;
            if k { act = Some(Cmd::CopyFiles(st.files.clone())); }
            let (k, n) = self.btn(id("r-phone", 0), x, y, 34.0, "Manda al telefono", None); x = n + 8.0;
            if k { act = Some(Cmd::ToPhone(st.files.clone())); }
            if !many && self.page != CUT && matches!(media::kind(&f), Some(Kind::Video | Kind::Audio)) {
                if self.btn(id("r-cut", 0), x, y, 34.0, "Taglia", None).0 { self.ask = Some(Load::Files(vec![f])); act = Some(Cmd::Do(CUT, 0)); }
            }
            if let Some(c) = act { self.cmds.push(c); }
        } else {
            self.ui.icon(ic_, c.x, c.y + 4.0, 18.0, col);
            self.ui.para(r(c.x + 27.0, c.y + 3.0, c.w - 27.0, 80.0), &st.text, 14.0, th.text);
        }
        self.ui.veil(c.inset(-2.0, -2.0), th.bg, 1.0 - e);
        go
    }

    fn youtube(&mut self, b: R) {
        let th = self.ui.th;
        self.head(b.x, b.y, "Link del video");
        let url = self.ui.edit(url_edit(), r(b.x, b.y + 24.0, b.w - 112.0, 52.0), "Copia il link dal browser e incollalo qui. Vanno bene anche più link insieme.", true);
        if self.ui.button(id("paste", 0), r(b.right() - 102.0, b.y + 24.0, 102.0, 40.0), "Incolla", Some(ic::CLIPBOARD_PASTE)) { self.cmds.push(Cmd::PasteUrl); }
        let links: Vec<&str> = url.split_whitespace().collect();
        // Anteprima: si vede subito se il link è quello giusto
        let y = b.y + 86.0;
        if links.len() == 1 && peek::is_youtube(links[0]) {
            if self.typed.0 != links[0] { self.typed = (links[0].to_string(), self.ui.now); }
            let mut p = self.peek.lock().unwrap();
            if p.url != links[0] {
                // Aspetta un attimo che si finisca di scrivere
                if (self.ui.now - self.typed.1).as_millis() > 350 { drop(p); peek::start(links[0].to_string(), self.peek.clone()); p = self.peek.lock().unwrap(); } else { self.spin = true; }
            }
            let same = p.url == links[0];
            let a = r(b.x, y, 114.0, 64.0);
            self.ui.round(a, 6.0, Some(th.card), Some((th.line, 1.0)));
            if same && p.done {
                if let Some(i) = &p.pic { self.ui.image(a, i.w, i.h, &i.px); }
                let e = self.ui.anim(id("peek", links[0].len()), 1.0, 200.0);
                let (t, sub) = if p.title.is_empty() { ("Non riesco a leggere il titolo", "Il video potrebbe essere privato, ma puoi provare a scaricarlo") } else { (p.title.as_str(), p.author.as_str()) };
                self.ui.text(r(a.right() + 16.0, y + 8.0, b.right() - a.right() - 16.0, 24.0), t, 15.0, 600, th.text, Align::Left);
                self.ui.text(r(a.right() + 16.0, y + 33.0, b.right() - a.right() - 16.0, 22.0), sub, 13.0, 400, th.muted, Align::Left);
                self.ui.veil(r(b.x, y, b.w, 64.0), th.bg, 1.0 - e);
            } else { self.ui.text(r(a.right() + 16.0, y, 300.0, 64.0), "Guardo che video è...", 14.0, 400, th.muted, Align::Left); }
        } else {
            let t = if links.len() > 1 { format!("{} link: li scarico uno dopo l'altro.", links.len()) } else if !job::has_youtube() { "La prima volta scarico anche i programmi che servono, circa 160 MB. Poi restano sul PC e parte subito.".to_string() } else { "Va bene anche il link di una playlist, o di molti altri siti di video.".to_string() };
            self.ui.para(r(b.x, y + 4.0, b.w, 44.0), &t, 13.0, th.muted);
        }
        let mut ch = false;
        let y = b.y + 164.0;
        self.head(b.x, y, "Formato");
        let f = ["Video MP4", "Audio MP3"];
        ch |= self.ui.choice("yt-fmt", b.x, y + 24.0, &f, &mut self.cfg.yt_audio);
        if self.cfg.yt_audio == 0 {
            let x = b.x + self.ui.choice_width(&f) + 28.0;
            self.head(x, y, "Qualità");
            ch |= self.ui.choice("yt-q", x, y + 24.0, &["Massima", "1080p", "720p", "480p"], &mut self.cfg.yt_quality);
        }
        if ch { self.cmds.push(Cmd::SaveConfig); }
        let y = b.y + 234.0;
        let on = self.yt_cut;
        if self.ui.switch(id("cut", 0), b.x, y + 6.0, on) { self.yt_cut = !on; }
        self.ui.text(r(b.x + 54.0, y, 150.0, 36.0), "Solo un pezzo", 14.0, 400, th.text, Align::Left);
        if on {
            self.ui.text(r(b.x + 176.0, y, 24.0, 36.0), "da", 14.0, 400, th.muted, Align::Left);
            self.ui.edit(id("yt-from", 0), r(b.x + 200.0, y, 80.0, 36.0), "0:00", false);
            self.ui.text(r(b.x + 292.0, y, 20.0, 36.0), "a", 14.0, 400, th.muted, Align::Left);
            self.ui.edit(id("yt-to", 0), r(b.x + 310.0, y, 80.0, 36.0), "1:30", false);
            self.ui.text(r(b.x + 404.0, y, b.w - 404.0, 36.0), "Vuoto: dall'inizio o fino alla fine", 13.0, 400, th.muted, Align::Left);
        }
        let y = b.y + 276.0;
        let f = self.cfg.folder();
        self.ui.icon(ic::FOLDER, b.x + 12.0, y + 9.0, 18.0, th.muted);
        self.ui.path_text(r(b.x + 54.0, y, b.w - 160.0, 36.0), &f.display().to_string(), 14.0, th.text);
        if self.ui.button(id("yt-dir", 0), r(b.right() - 92.0, y, 92.0, 36.0), "Cambia", None) { self.cmds.push(Cmd::PickYtFolder); }
        let n = links.len();
        let label = if n > 1 { format!("Scarica {n} video") } else if self.cfg.yt_audio == 1 { "Scarica l'audio".to_string() } else { "Scarica il video".to_string() };
        if self.action(r(b.x, b.y + 326.0, b.w, 146.0), &label, ic::DOWNLOAD, n > 0) { self.cmds.push(Cmd::Youtube(url)); }
    }

    /// Elenco dei file, o invito a trascinarli.
    fn file_box(&mut self, a: R, what: &str, order: bool) {
        let th = self.ui.th;
        let page = self.slot();
        self.ui.card(a);
        if self.files[page].v.is_empty() {
            let m = a.y + a.h / 2.0;
            self.ui.icon(ic::PLUS, a.x + a.w / 2.0 - 14.0, m - 74.0, 28.0, th.muted);
            self.ui.text(r(a.x, m - 38.0, a.w, 26.0), &format!("Trascina qui {what}"), 16.0, 600, th.text, Align::Center);
            let back = self.undo.as_ref().filter(|u| u.0 == page).map(|u| u.1.len());
            let x = a.x + a.w / 2.0 - if back.is_some() { 160.0 } else { 72.0 };
            if self.ui.button(id("add", page), r(x, m + 2.0, 144.0, 38.0), "Scegli file", Some(ic::FOLDER_OPEN)) { self.cmds.push(Cmd::AddFiles); }
            if back.is_some() && self.ui.button(id("undo", page), r(x + 154.0, m + 2.0, 166.0, 38.0), "Rimetti com'era", Some(ic::UNDO_2)) { if let Some((_, v)) = self.undo.take() { self.files[page].v = v; } return; }
            let note = self.files[page].note.clone();
            let (t, c) = if note.is_empty() { ("Oppure copiali e premi Ctrl+V", th.muted) } else { (note.as_str(), th.err) };
            self.ui.text(r(a.x + 16.0, m + 50.0, a.w - 32.0, 22.0), t, 13.0, 400, c, Align::Center);
            return;
        }
        let owner = self.page;
        let busy = self.jobs[owner].running();
        let head = r(a.x + 16.0, a.y + 6.0, a.w - 22.0, 38.0);
        let n = self.files[page].v.len();
        let note = if self.files[page].note.is_empty() { format!("{n} file") } else { self.files[page].note.clone() };
        let nc = if self.files[page].note.is_empty() { th.muted } else { th.err };
        self.ui.text(r(head.x, head.y, head.w - 190.0, head.h), &note, 13.0, 400, nc, Align::Left);
        if !busy {
            if self.ui.button(id("clear", page), r(head.right() - 78.0, head.y + 3.0, 78.0, 32.0), "Svuota", None) {
                self.undo = Some((page, std::mem::take(&mut self.files[page].v)));
                self.files[page].note.clear();
                self.jobs[owner].clear();
                return;
            }
            if self.ui.button(id("add", page), r(head.right() - 186.0, head.y + 3.0, 100.0, 32.0), "Aggiungi", None) { self.cmds.push(Cmd::AddFiles); }
        }
        self.ui.fill(r(a.x + 1.0, a.y + 49.0, a.w - 2.0, 1.0), th.line);
        let list = r(a.x + 6.0, a.y + 52.0, a.w - 12.0, a.h - 58.0);
        let v = &self.files[page].v;
        let (mut remove, mut swap) = (None, None);
        self.ui.list("files", list, n, 38.0, |ui, i, q| {
            let p = &v[i];
            let k = match media::kind(p) { Some(Kind::Image) => ic::IMAGE, Some(Kind::Video) => ic::FILM, Some(Kind::Audio) => ic::MUSIC, None => ic::FILE };
            ui.icon(k, q.x + 10.0, q.y + 10.0, 18.0, ui.th.muted);
            let c = if order && !busy { 184.0 } else { 122.0 };
            ui.path_text(r(q.x + 38.0, q.y, q.w - 38.0 - c, q.h), &win::file_name(p), 14.0, ui.th.text);
            ui.text(r(q.right() - c, q.y, 76.0, q.h), &win::size(media::shown_size(p)), 13.0, 400, ui.th.muted, Align::Right);
            if !busy {
                let mut x = q.right() - 36.0;
                if ui.icon_button(id("rm", i), r(x, q.y + 4.0, 30.0, 30.0), ic::X, true) { remove = Some(i); }
                if order {
                    x -= 32.0;
                    if ui.icon_button(id("dn", i), r(x, q.y + 4.0, 30.0, 30.0), ic::ARROW_DOWN, i + 1 < n) { swap = Some((i, i + 1)); }
                    x -= 32.0;
                    if ui.icon_button(id("up", i), r(x, q.y + 4.0, 30.0, 30.0), ic::ARROW_UP, i > 0) { swap = Some((i, i - 1)); }
                }
            }
            let e = ui.appear(id(&p.to_string_lossy(), page + 1), true, 200.0);
            ui.veil(q, ui.th.card, 1.0 - e);
        });
        if let Some(i) = remove { self.files[page].v.remove(i); self.files[page].note.clear(); }
        if let Some((i, j)) = swap { self.files[page].v.swap(i, j); }
    }

    fn convert(&mut self, b: R) {
        let th = self.ui.th;
        let y = b.bottom() - 146.0;
        self.file_box(r(b.x, b.y, b.w, y - b.y - 86.0), "immagini, video o audio", false);
        self.head(b.x, y - 74.0, "Converti in");
        let empty = self.files[CONVERT].v.is_empty();
        if empty {
            self.ui.text(r(b.x, y - 50.0, b.w, 36.0), "I formati compaiono appena scegli i file.", 14.0, 400, th.muted, Align::Left);
        } else {
            let (f, k) = self.formats();
            self.ui.choice(["fi", "fv", "fa"][k], b.x, y - 50.0, f, &mut self.fmt[k]);
            if k == Kind::Image as usize && f[self.fmt[0]] != "ICO" {
                let x = b.x + self.ui.choice_width(f) + 24.0;
                self.head(x, y - 74.0, "Lato lungo");
                self.ui.choice("side", x, y - 50.0, &["Com'è", "1920", "1280", "800"], &mut self.side);
            }
        }
        if self.action(r(b.x, y, b.w, 146.0), "Converti", ic::ARROW_LEFT_RIGHT, !empty) { self.cmds.push(Cmd::Convert); }
    }

    fn compress(&mut self, b: R) {
        let th = self.ui.th;
        let y = b.bottom() - 146.0;
        self.file_box(r(b.x, b.y, b.w, y - b.y - 86.0), "video o immagini", false);
        let mut mb = String::new();
        if self.common_kind(COMPRESS) == Some(Kind::Image) {
            self.head(b.x, y - 74.0, "Quanto comprimere");
            self.ui.choice("lvl", b.x, y - 50.0, &["Poco", "Medio", "Tanto"], &mut self.level);
        } else {
            self.head(b.x, y - 74.0, "Peso massimo per video");
            let f = ["10 MB", "25 MB", "50 MB", "100 MB", "Altro"];
            self.ui.choice("mb", b.x, y - 50.0, &f, &mut self.mb);
            let x = b.x + self.ui.choice_width(&f) + 12.0;
            if self.mb == 4 {
                mb = self.ui.edit(id("mb-own", 0), r(x, y - 50.0, 72.0, 36.0), "16", false);
                self.ui.text(r(x + 82.0, y - 50.0, 40.0, 36.0), "MB", 14.0, 400, th.muted, Align::Left);
            } else {
                let t = ["Va bene per Discord", "Va bene per le email", "", ""][self.mb];
                self.ui.text(r(x + 4.0, y - 50.0, b.right() - x - 4.0, 36.0), t, 13.0, 400, th.muted, Align::Left);
            }
        }
        let on = !self.files[COMPRESS].v.is_empty();
        if self.action(r(b.x, y, b.w, 146.0), "Comprimi", ic::SHRINK, on) { self.cmds.push(Cmd::Compress(mb)); }
    }

    fn pdf(&mut self, b: R) {
        let th = self.ui.th;
        let y = b.bottom() - 146.0;
        self.ui.choice("pdf", b.x, b.y, &["Unisci", "Dividi", "Alleggerisci", "Da immagini", "Password"], &mut self.pdf_mode);
        let m = self.pdf_mode;
        let n = self.files[self.slot()].v.len();
        let foot = if m == 1 || m == 4 { 86.0 } else { 46.0 };
        self.file_box(r(b.x, b.y + 48.0, b.w, y - b.y - 48.0 - foot), ["i PDF", "un PDF", "i PDF", "le foto o le scansioni", "i PDF"][m], m == 0 || m == 3);
        let mut pages = String::new();
        if m == 1 {
            self.head(b.x, y - 74.0, "Pagine da estrarre");
            pages = self.ui.edit(id("pdf-pages", 0), r(b.x, y - 50.0, 190.0, 36.0), "1-3, 7", false);
            let (t, c) = if n > 1 { ("Si divide un PDF alla volta: lasciane uno solo", th.err) } else { ("Vuoto: un file per ogni pagina", th.muted) };
            self.ui.text(r(b.x + 204.0, y - 50.0, b.w - 204.0, 36.0), t, 13.0, 400, c, Align::Left);
        } else if m == 4 {
            self.head(b.x, y - 74.0, "Cosa fare");
            let f = ["Metti", "Togli"];
            self.ui.choice("pw", b.x, y - 50.0, &f, &mut self.pw_mode);
            let x = b.x + self.ui.choice_width(&f) + 20.0;
            self.head(x, y - 74.0, "Password");
            pages = self.ui.secret(id("pdf-pw", self.pw_mode), r(x, y - 50.0, 180.0, 36.0), if self.pw_mode == 0 { "Almeno 6 caratteri" } else { "Quella attuale" });
            if self.ui.icon_button(id("pw-eye", 0), r(x + 184.0, y - 48.0, 32.0, 32.0), if self.pw_show { ic::EYE_OFF } else { ic::EYE }, true) { self.pw_show = !self.pw_show; }
            if let Some(h) = self.ui.edit_handle(id("pdf-pw", self.pw_mode)) { show_password(h, self.pw_show); }
            let t = if self.pw_mode == 0 { "Segnatela: se la perdi non si recupera." } else { "Serve quella giusta: non la indovino." };
            self.ui.text(r(x + 224.0, y - 50.0, b.right() - x - 224.0, 36.0), t, 13.0, 400, th.muted, Align::Left);
        } else {
            let t = [if n == 1 { "Aggiungine almeno un altro, poi si uniscono nell'ordine dell'elenco." } else { "Si uniscono nell'ordine dell'elenco, dall'alto in basso." }, "", "Riduce le immagini a circa 150 dpi. Il testo resta com'è.", "Una pagina A4 per immagine, nell'ordine dell'elenco."][m];
            self.ui.text(r(b.x, y - 38.0, b.w, 24.0), t, 13.0, 400, th.muted, Align::Left);
        }
        let (label, icon, on) = match m { 0 => ("Unisci", ic::FILE_STACK, n > 1), 1 => ("Dividi", ic::FILE_STACK, n == 1), 2 => ("Alleggerisci", ic::SHRINK, n > 0), 3 => ("Crea il PDF", ic::FILE_STACK, n > 0),
            _ if self.pw_mode == 0 => ("Proteggi", ic::KEY_ROUND, n > 0 && !pages.is_empty()), _ => ("Togli la password", ic::KEY_ROUND, n > 0) };
        if self.action(r(b.x, y, b.w, 146.0), label, icon, on) { self.cmds.push(Cmd::Pdf(pages)); }
    }

    fn key(&self, n: usize) -> String {
        self.hotkeys.get(n).filter(|h| h.ok && h.combo.is_set()).map(|h| format!("Oppure {}, da qualsiasi programma", h.combo.label())).unwrap_or_default()
    }

    fn color(&mut self, b: R) {
        let th = self.ui.th;
        if self.ui.primary(id("pick", 0), r(b.x, b.y, 190.0, 42.0), "Prendi un colore", Some(ic::PIPETTE), true) { self.cmds.push(Cmd::PickColor); }
        let k = self.key(keys::COLOR);
        self.ui.text(r(b.x + 206.0, b.y, b.w - 206.0 - 190.0, 42.0), k.split(", ").next().unwrap_or(""), 13.0, 400, th.muted, Align::Left);
        // Chi ha già un codice lo scrive e ne vede formati e sfumature
        let own = self.ui.edit(color_edit(), r(b.right() - 180.0, b.y + 3.0, 180.0, 36.0), "Hai un codice? #FF8800", false);
        let own = parse_color(&own);
        let Some(c) = own.or(self.cfg.colors.first().copied()) else {
            self.ui.para(r(b.x, b.y + 66.0, b.w, 60.0), "Una lente ti fa vedere i singoli pixel. Le frecce spostano di un pixel, Esc annulla.", 14.0, th.muted);
            return;
        };
        let a = r(b.x, b.y + 66.0, b.w, 152.0);
        self.ui.card(a);
        // Il campione sfuma da un colore all'altro
        let part = |ui: &mut Ui, n: usize, v: u32| ui.anim(id("tinta", n), v as f32, 140.0).round().clamp(0.0, 255.0) as u32;
        let soft = part(&mut self.ui, 0, c >> 16) << 16 | part(&mut self.ui, 1, c >> 8 & 255) << 8 | part(&mut self.ui, 2, c & 255);
        self.ui.round(r(a.x + 16.0, a.y + 16.0, 120.0, 120.0), 8.0, Some(soft), Some((th.line, 1.0)));
        let (rr, g, bb) = (c >> 16, c >> 8 & 255, c & 255);
        let (hh, ss, l) = hsl(c);
        for (n, (k, v)) in [("HEX", format!("#{c:06X}")), ("RGB", format!("rgb({rr}, {g}, {bb})")), ("HSL", format!("hsl({hh}, {ss}%, {l}%)"))].into_iter().enumerate() {
            let y = a.y + 16.0 + n as f32 * 40.0;
            self.ui.text(r(a.x + 158.0, y, 50.0, 40.0), k, 13.0, 400, th.muted, Align::Left);
            self.ui.mono(r(a.x + 208.0, y, a.w - 270.0, 40.0), &v, 16.0, th.text);
            if self.ui.icon_button(id("cp", n), r(a.right() - 50.0, y + 4.0, 32.0, 32.0), ic::COPY, true) { self.cmds.push(Cmd::Copy(v)); }
        }
        // Dal più chiaro al più scuro, stessa tinta
        self.head(b.x, b.y + 238.0, "Sfumature");
        let sw = (b.w / 9.0).floor();
        let mut shade = None;
        for n in 0..9 {
            let q = r(b.x + n as f32 * sw, b.y + 264.0, sw - 4.0, 40.0);
            let col = with_light(c, 0.94 - n as f32 * 0.105);
            let i = id("shade", n);
            let (over, _, click) = self.ui.hit(i, q);
            let f = self.ui.show_focus && self.ui.focus == i;
            self.ui.round(q, 7.0, Some(col), Some(if over || f { (th.text, 2.0) } else { (th.line, 1.0) }));
            if click { shade = Some(col); }
        }
        if let Some(c) = shade { self.cmds.push(Cmd::Copy(format!("#{c:06X}"))); }
        if !self.cfg.colors.is_empty() { self.head(b.x, b.y + 326.0, "Ultimi colori"); }
        let mut front = None;
        for (n, &c) in self.cfg.colors.iter().enumerate() {
            let q = r(b.x + n as f32 * 46.0, b.y + 352.0, 38.0, 38.0);
            if q.right() > b.right() { break; }
            let i = id("sw", n);
            let (over, _, click) = self.ui.hit(i, q);
            let f = self.ui.show_focus && self.ui.focus == i;
            self.ui.round(q, 8.0, Some(c), Some(if over || f { (th.text, 2.0) } else { (th.line, 1.0) }));
            if click { front = Some(n); }
        }
        if let Some(n) = front {
            let c = self.cfg.colors.remove(n);
            self.cfg.colors.insert(0, c);
            if let Some(e) = self.ui.edit_handle(color_edit()) { set_edit_text(e, ""); }
            self.cmds.push(Cmd::Copy(format!("#{c:06X}")));
        }
    }

    fn ocr(&mut self, b: R) {
        let th = self.ui.th;
        let st = self.jobs[OCR].state();
        if st.running { self.action(r(b.x, b.y + 2.0, b.w, 60.0), "", ic::SEARCH, false); } else {
            if self.ui.primary(id("ocr", 0), r(b.x, b.y, 180.0, 42.0), "Seleziona l'area", Some(ic::SCAN_TEXT), true) { self.cmds.push(Cmd::Ocr); }
            let (c, x) = self.btn(id("ocr-file", 0), b.x + 190.0, b.y, 42.0, "Apri un'immagine", Some(ic::FOLDER_OPEN));
            if c { self.cmds.push(Cmd::OcrFile); }
            let k = self.key(keys::TEXT);
            self.ui.text(r(x + 16.0, b.y, b.right() - x - 16.0, 42.0), k.split(", ").next().unwrap_or(""), 13.0, 400, th.muted, Align::Left);
            // Appena letto, prima di finire nella casella, qui passa il testo intero: non va mostrato
            let t = if st.text.is_empty() || (!st.error && !st.text.starts_with("Copiato") && st.text != job::CANCELLED) { "Funziona con slide, foto, video, errori e tutto quello che non si lascia copiare. Puoi anche trascinare qui un'immagine." } else { &st.text };
            self.ui.para(r(b.x, b.y + 54.0, b.w, 42.0), t, 14.0, if st.error { th.err } else { th.muted });
        }
        let on = self.cfg.join_lines;
        if self.ui.switch(id("join", 0), b.x, b.y + 104.0, on) { self.cfg.join_lines = !on; self.cmds.push(Cmd::SaveConfig); }
        self.ui.text(r(b.x + 54.0, b.y + 98.0, b.w - 54.0, 36.0), "Unisci le righe in un testo continuo", 14.0, 400, th.text, Align::Left);
        if self.ocr_ready {
            let t = self.ui.edit(ocr_edit(), r(b.x, b.y + 146.0, b.w, b.h - 146.0 - 54.0), "", true);
            if self.btn(id("ocr-cp", 0), b.x, b.bottom() - 40.0, 40.0, "Copia tutto", Some(ic::COPY)).0 { self.cmds.push(Cmd::CopyPrivate(t)); }
        }
    }

    fn pins(&mut self, b: R) {
        let th = self.ui.th;
        let k = self.hotkeys.get(keys::PIN).filter(|h| h.ok && h.combo.is_set()).map(|h| h.combo.label());
        let t = match k { Some(k) => format!("{k} blocca o sblocca la finestra che stai usando."), None => "Attiva l'interruttore accanto alla finestra.".into() };
        self.ui.text(r(b.x, b.y, b.w, 24.0), &t, 14.0, 400, th.text, Align::Left);
        let a = r(b.x, b.y + 40.0, b.w, b.h - 40.0);
        self.ui.card(a);
        if self.wins.is_empty() {
            self.ui.text(a, "Nessuna finestra aperta al momento.", 14.0, 400, th.muted, Align::Center);
            return;
        }
        let wins = &self.wins;
        let mut set = None;
        self.ui.list("wins", a.inset(6.0, 6.0), wins.len(), 44.0, |ui, i, q| {
            let w = &wins[i];
            if w.icon != 0 { ui.app_icon(q.x + 12.0, q.y + 12.0, 20.0, windows::Win32::UI::WindowsAndMessaging::HICON(w.icon as *mut _)); }
            ui.text(r(q.x + 44.0, q.y, q.w - 120.0, q.h), &w.title, 14.0, 400, ui.th.text, Align::Left);
            if ui.switch(id("pin", i), q.right() - 56.0, q.y + 10.0, w.top) { set = Some((w.hwnd, !w.top)); }
        });
        if let Some((h, t)) = set { self.cmds.push(Cmd::Pin(h, t)); }
    }

    fn qr(&mut self, b: R) {
        let th = self.ui.th;
        self.ui.choice("qr", b.x, b.y, &["Link o testo", "Wi-Fi", "Leggi dallo schermo"], &mut self.qr_mode);
        if self.qr_mode == 2 {
            if self.ui.primary(id("qr-read", 0), r(b.x, b.y + 58.0, 190.0, 42.0), "Seleziona il codice", Some(ic::QR_CODE), true) { self.cmds.push(Cmd::QrRead); }
            let k = self.key(keys::QR);
            self.ui.text(r(b.x + 206.0, b.y + 58.0, b.w - 206.0, 42.0), &k, 13.0, 400, th.muted, Align::Left);
            let Some(t) = self.qr_read.clone() else {
                self.ui.para(r(b.x, b.y + 118.0, b.w, 40.0), "Ti leggo cosa c'è scritto prima di aprirlo: utile con i codici di cui non ti fidi.", 14.0, th.muted);
                return;
            };
            let a = r(b.x, b.y + 122.0, b.w, 120.0);
            self.ui.card(a);
            self.ui.para(a.inset(16.0, 14.0), &t, 14.0, th.text);
            let (c, x) = self.btn(id("qr-t", 0), b.x, a.bottom() + 12.0, 40.0, "Copia", Some(ic::COPY));
            if c { self.cmds.push(Cmd::CopyPrivate(t.clone())); }
            if win::is_url(&t) && self.btn(id("qr-t", 1), x + 10.0, a.bottom() + 12.0, 40.0, "Apri il link", Some(ic::EXTERNAL_LINK)).0 { self.cmds.push(Cmd::OpenUrl(t)); }
            return;
        }
        let side = (b.h - 170.0).min(b.w * 0.4).clamp(246.0, 380.0);
        let lw = b.w - side - 24.0;
        let text = if self.qr_mode == 0 {
            self.ui.edit(id("qr-text", 0), r(b.x, b.y + 54.0, lw, 120.0), "Scrivi o incolla qui", true)
        } else {
            self.ui.text(r(b.x, b.y + 54.0, lw, 20.0), "Nome della rete", 14.0, 600, th.text, Align::Left);
            let n = self.ui.edit(id("qr-ssid", 0), r(b.x, b.y + 80.0, lw, 40.0), "Come appare sul telefono", false);
            self.ui.text(r(b.x, b.y + 136.0, lw, 20.0), "Password", 14.0, 600, th.text, Align::Left);
            let p = self.ui.edit(id("qr-pass", 0), r(b.x, b.y + 162.0, lw, 40.0), "Vuota se la rete è aperta", false);
            self.ui.para(r(b.x, b.y + 214.0, lw, 40.0), "Chi lo inquadra si collega senza scrivere nulla.", 13.0, th.muted);
            qr::wifi(&n, &p)
        };
        let q = r(b.right() - side, b.y + 54.0, side, side);
        let half = (side - 10.0) / 2.0;
        let code = qr::make(&text);
        let e = self.ui.appear(id("qr-on", 0), code.is_some(), 200.0);
        match code {
            Some(code) => {
                self.ui.qr(q, code.size() as usize, |x, y| code.get_module(x as i32, y as i32));
                if self.ui.button(id("qr-cp", 0), r(q.x, q.bottom() + 12.0, half, 40.0), "Copia", Some(ic::COPY)) { self.cmds.push(Cmd::QrCopy(text.clone())); }
                if self.ui.button(id("qr-sv", 0), r(q.x + half + 10.0, q.bottom() + 12.0, half, 40.0), "Salva", Some(ic::SAVE)) { self.cmds.push(Cmd::QrSave(text)); }
                self.ui.veil(r(q.x - 2.0, q.y - 2.0, q.w + 4.0, q.h + 56.0), th.bg, 1.0 - e);
            }
            None => {
                self.ui.card(q);
                let t = if text.is_empty() { "Il codice appare qui" } else { "Testo troppo lungo" };
                self.ui.text(q, t, 14.0, 400, th.muted, Align::Center);
            }
        }
    }

    fn locks(&mut self, b: R) {
        let th = self.ui.th;
        let st = self.jobs[LOCK].state();
        // Finché è vuota la zona riempie la pagina, come negli altri strumenti
        let big = if self.lock_target.is_none() && !st.running { (b.h - 280.0).clamp(0.0, 340.0) } else { 0.0 };
        let drop = r(b.x, b.y, b.w, 112.0 + big);
        let mid = drop.y + big / 2.0;
        self.ui.card(drop);
        let t = self.lock_target.as_ref().map(|p| p.display().to_string());
        match &t {
            None => self.ui.text(r(drop.x, mid + 14.0, drop.w, 28.0), "Trascina qui il file o la cartella", 16.0, 600, th.text, Align::Center),
            Some(t) => self.ui.path_text(r(drop.x + 18.0, drop.y + 14.0, drop.w - 36.0, 28.0), t, 14.0, th.text),
        }
        let bx = if t.is_some() { drop.x + 18.0 } else { drop.x + drop.w / 2.0 - 153.0 };
        if self.ui.button(id("lk-file", 0), r(bx, mid + 56.0, 140.0, 38.0), "Scegli file", Some(ic::FILE)) { self.cmds.push(Cmd::PickLockFile); }
        if self.ui.button(id("lk-dir", 0), r(bx + 150.0, mid + 56.0, 156.0, 38.0), "Scegli cartella", Some(ic::FOLDER)) { self.cmds.push(Cmd::PickLockFolder); }
        if t.is_some() && !st.running && self.ui.button(id("lk-again", 0), r(drop.right() - 134.0, drop.y + 56.0, 116.0, 38.0), "Ricontrolla", None) { self.cmds.push(Cmd::LockAgain); }
        if st.running { self.action(r(b.x, b.y + 128.0, b.w, 60.0), "", ic::SEARCH, false); return; }
        self.ui.para(r(b.x, b.y + 124.0 + big, b.w, 64.0), &st.text, 14.0, if st.error { th.err } else { th.text });
        if t.is_none() { self.ui.para(r(b.x, b.y + 124.0 + big, b.w, 64.0), "Ti dico quale programma lo tiene aperto e te lo faccio chiudere, senza riavviare il PC.", 14.0, th.muted); }
        let h = self.holders.lock().unwrap().clone().unwrap_or_default();
        if h.is_empty() { return; }
        let a = r(b.x, b.y + 162.0, b.w, (h.len() as f32 * 52.0 + 12.0).min(b.h - 162.0));
        self.ui.card(a);
        let mut close = None;
        self.ui.list("holders", a.inset(6.0, 6.0), h.len(), 52.0, |ui, i, q| {
            let x = &h[i];
            ui.text(r(q.x + 14.0, q.y + 5.0, q.w - 180.0, 23.0), &x.name, 14.0, 600, ui.th.text, Align::Left);
            let k = match x.kind { lock::What::Service => "Servizio di Windows", lock::What::System => "Fa parte di Windows", _ => "Lo tiene aperto" };
            let u = match x.uses.as_slice() { [] => k.to_string(), [a] => format!("Usa: {a}"), [a, rest @ ..] => format!("Usa: {a} e altri {}", rest.len()) };
            ui.text(r(q.x + 14.0, q.y + 26.0, q.w - 180.0, 20.0), &u, 13.0, 400, ui.th.muted, Align::Left);
            if matches!(x.kind, lock::What::App | lock::What::Explorer) && !st.running {
                let z = r(q.right() - 150.0, q.y + 7.0, 140.0, 38.0);
                let c = if x.force { ui.primary(id("cl", i), z, "Forza chiusura", None, true) } else { ui.button(id("cl", i), r(z.right() - 90.0, z.y, 90.0, z.h), "Chiudi", None) };
                if c { close = Some(x.clone()); }
            }
            let e = ui.appear(id("chi", x.pid as usize), true, 220.0);
            ui.veil(q, ui.th.card, 1.0 - e);
        });
        if let Some(x) = close { self.cmds.push(Cmd::CloseHolder(x)); }
    }

    fn disk(&mut self, b: R) {
        let th = self.ui.th;
        let st = self.jobs[DISK].state();
        let shared = self.scan.clone();
        let guard = shared.lock().unwrap();
        let Some(s) = guard.as_ref().filter(|_| !st.running) else {
            drop(guard);
            if st.running { self.action(r(b.x, b.y, b.w, 146.0), "", ic::SEARCH, false); return; }
            match self.disk_sub { 0 => self.disk_start(b, &st), 2 => self.trash_view(b), _ => self.temp_view(b) }
            return;
        };
        self.ui.choice("dv", b.x, b.y, &["File più grandi", "Cartelle"], &mut self.disk_view);
        if self.ui.button(id("scan", 2), r(b.right() - 130.0, b.y, 130.0, 36.0), "Torna indietro", None) { self.cmds.push(Cmd::DiskBack); }
        let foot = if self.disk_view == 0 { 58.0 } else { 0.0 };
        let top = if self.disk_view == 0 { 108.0 } else { 84.0 };
        let a = r(b.x, b.y + top, b.w, b.h - top - foot);
        let line = r(b.x, b.y + 42.0, b.w, 28.0);
        if self.disk_view == 0 {
            self.ui.text(line, &format!("{} occupati in {}. I file di Windows e dei programmi non li elenco.", win::size(s.total), s.root.display()), 13.0, 400, th.muted, Align::Left);
            // Quelli che servono a un programma si scelgono solo uno per uno
            let free = s.files.iter().filter(|f| !serves(&f.1));
            let (total, on) = free.fold((0, 0), |n, f| (n.0 + 1, n.1 + self.picked.contains(&f.1) as usize));
            let left = s.files.len() - total;
            let note = if left > 0 { format!("tranne {left} che servono a un programma") } else { String::new() };
            if self.all_row(b.x, b.y + 72.0, b.w, on, total, &note) {
                self.sure = false;
                if on == total { self.picked.retain(|p| serves(p)); } else { for f in s.files.iter().filter(|f| !serves(&f.1)) { self.picked.insert(f.1.clone()); } }
            }
            self.ui.card(a);
            let picked = &self.picked;
            let (mut toggle, mut show) = (None, None);
            self.ui.list("big", a.inset(6.0, 6.0), s.files.len(), 46.0, |ui, i, q| {
                let (z, p) = &s.files[i];
                let on = picked.contains(p);
                if on { ui.round(q.inset(0.0, 1.0), 6.0, Some(ui.th.acc_soft), None); }
                if ui.check(id("ck", i), r(q.x + 4.0, q.y + 5.0, 36.0, 36.0), on) { toggle = Some(p.clone()); }
                ui.path_text(r(q.x + 46.0, q.y + 3.0, q.w - 182.0, 22.0), &win::file_name(p), 14.0, ui.th.text);
                let d = p.parent().map(|d| d.display().to_string()).unwrap_or_default();
                let mut x = q.x + 46.0;
                if serves(p) {
                    // Cancellarli può rompere qualcosa: meglio dirlo
                    let t = "Serve a un programma";
                    let w = ui.width(t, 12.0, 600);
                    ui.text(r(x, q.y + 23.0, w + 4.0, 18.0), t, 12.0, 600, ui.th.err, Align::Left);
                    x += w + 10.0;
                }
                ui.path_text(r(x, q.y + 23.0, q.right() - 136.0 - x, 18.0), &d, 12.0, ui.th.muted);
                ui.text(r(q.right() - 130.0, q.y, 82.0, q.h), &win::size(*z), 14.0, 600, ui.th.text, Align::Right);
                if ui.icon_button(id("sh", i), r(q.right() - 40.0, q.y + 7.0, 32.0, 32.0), ic::FOLDER_OPEN, true) { show = Some(p.clone()); }
            });
            if let Some(p) = toggle { self.sure = false; if !self.picked.remove(&p) { self.picked.insert(p); } }
            if let Some(p) = show { self.cmds.push(Cmd::Reveal(p)); }
            let (n, z) = s.files.iter().filter(|f| self.picked.contains(&f.1)).fold((0u64, 0), |a, f| (a.0 + 1, a.1 + f.0));
            // Tanti file in un colpo solo: una conferma in più
            let t = if n == 0 { "Sposta nel Cestino".to_string() } else if self.sure { format!("Sì, sposta {} file nel Cestino", disk::thousands(n)) } else { format!("Sposta {} nel Cestino, {}", disk::thousands(n), win::size(z)) };
            let w = self.ui.width(&t, 14.0, 600) + 64.0;
            if self.ui.primary(id("trash", 0), r(b.x, b.bottom() - 42.0, w, 42.0), &t, Some(ic::TRASH_2), n > 0) { if n > 10 && !self.sure { self.sure = true; } else { self.sure = false; self.cmds.push(Cmd::Trash); } }
            if self.sure { if self.btn(id("trash", 1), b.x + w + 10.0, b.bottom() - 42.0, 42.0, "No, aspetta", None).0 { self.sure = false; } }
            else { self.ui.text(r(b.x + w + 14.0, b.bottom() - 42.0, b.w - w - 14.0, 42.0), "Lo spazio si libera quando svuoti il Cestino.", 13.0, 400, th.muted, Align::Left); }
        } else {
            let at = self.disk_at;
            if self.ui.icon_button(id("up-dir", 0), r(b.x - 4.0, line.y - 1.0, 30.0, 30.0), ic::ARROW_LEFT, at != 0) { self.disk_at = s.dirs[at as usize].parent; self.ui.scroll_top("dirs"); }
            let p = s.path(at);
            self.ui.path_text(r(line.x + 32.0, line.y, line.w - 160.0, line.h), &p.display().to_string(), 13.0, th.muted);
            if self.ui.button(id("op-dir", 0), r(b.right() - 116.0, line.y - 1.0, 116.0, 32.0), "Apri cartella", None) { self.cmds.push(Cmd::OpenFolder(p)); }
            self.ui.card(a);
            if self.kids.as_ref().is_none_or(|k| k.0 != at) { self.kids = Some((at, s.children(at))); }
            let kids = &self.kids.as_ref().unwrap().1;
            if kids.is_empty() { self.ui.text(a, "Qui dentro non ci sono altre cartelle.", 14.0, 400, th.muted, Align::Center); }
            let max = kids.first().map_or(1, |&k| s.dirs[k as usize].size).max(1);
            let mut go = None;
            self.ui.list("dirs", a.inset(6.0, 6.0), kids.len(), 46.0, |ui, i, q| {
                let d = &s.dirs[kids[i] as usize];
                let k = id("dir", i);
                let (over, _, click) = ui.hit(k, q);
                if over || (ui.show_focus && ui.focus == k) { ui.round(q, 6.0, Some(ui.th.hover), None); }
                ui.icon(ic::FOLDER, q.x + 12.0, q.y + 9.0, 18.0, ui.th.muted);
                ui.text(r(q.x + 42.0, q.y + 4.0, q.w - 180.0, 26.0), &d.name, 14.0, 400, ui.th.text, Align::Left);
                ui.progress(r(q.x + 42.0, q.y + 34.0, q.w - 180.0, 4.0), d.size as f32 / max as f32);
                ui.text(r(q.right() - 126.0, q.y, 90.0, q.h), &win::size(d.size), 14.0, 600, ui.th.text, Align::Right);
                ui.icon(ic::CHEVRON_RIGHT, q.right() - 26.0, q.y + 15.0, 16.0, ui.th.muted);
                if click { go = Some(kids[i]); }
            });
            if let Some(g) = go { self.disk_at = g; self.ui.scroll_top("dirs"); }
        }
    }

    fn cutter(&mut self, b: R) {
        let th = self.ui.th;
        let shared = self.cut.clone();
        let mut d = shared.lock().unwrap();
        let running = self.jobs[CUT].running();
        if d.file.is_none() {
            let a = r(b.x, b.y, b.w, (b.h - 160.0).clamp(250.0, 460.0));
            self.ui.card(a);
            let m = a.y + a.h / 2.0;
            self.ui.icon(ic::SCISSORS, a.x + a.w / 2.0 - 14.0, m - 74.0, 28.0, th.muted);
            self.ui.text(r(a.x, m - 38.0, a.w, 26.0), "Trascina qui un video o un audio", 16.0, 600, th.text, Align::Center);
            if !running && self.ui.button(id("cut-pick", 0), r(a.x + a.w / 2.0 - 72.0, m + 2.0, 144.0, 38.0), "Scegli file", Some(ic::FOLDER_OPEN)) { self.cmds.push(Cmd::PickCut); }
            drop(d);
            if running || !self.jobs[CUT].state().text.is_empty() { self.action(r(b.x, a.bottom() + 24.0, b.w, 116.0), "Taglia", ic::SCISSORS, false); }
            return;
        }
        let secs = d.secs;
        let name = d.file.as_deref().map(win::file_name).unwrap_or_default();
        self.ui.path_text(r(b.x, b.y - 4.0, b.w - 334.0, 34.0), &format!("{name}, {}", cut::time(secs)), 14.0, th.text);
        if !running && self.ui.button(id("cut-pick", 1), r(b.right() - 286.0, b.y - 4.0, 116.0, 34.0), "Cambia file", None) { self.cmds.push(Cmd::PickCut); }
        if !running && self.ui.icon_button(id("cut-drop", 0), r(b.right() - 324.0, b.y - 4.0, 34.0, 34.0), ic::X, true) { self.cmds.push(Cmd::DropCut); }
        let playing = play::on();
        // Qui e non con un comando: quelli nati ridisegnando la finestra aspettano il prossimo clic
        if !running { if let Some(f) = &d.file { play::prepare(f); } }
        if self.ui.button(id("cut-play", 0), r(b.right() - 160.0, b.y - 4.0, 160.0, 34.0), if playing { "Ferma" } else if d.video { "Guarda il pezzo" } else { "Ascolta il pezzo" }, Some(if playing { ic::SQUARE } else { ic::PLAY })) { self.cmds.push(if playing { Cmd::StopPlay } else { Cmd::PlayCut }); }
        let mut y = b.y + 42.0;
        if d.video {
            let w = (b.w - 16.0) / 2.0;
            let h = (w * 9.0 / 16.0).min(b.h - 322.0).max(110.0);
            self.view = r(b.x, y, w, h);
            for (n, (f, t)) in [(&d.first, d.from), (&d.last, d.to)].into_iter().enumerate() {
                let a = r(b.x + n as f32 * (w + 16.0), y, w, h);
                self.ui.fill(a, 0x000000);
                if let Some(i) = f {
                    // Dentro il riquadro senza deformare
                    let k = (a.w / i.w as f32).min(a.h / i.h as f32);
                    let (iw, ih) = (i.w as f32 * k, i.h as f32 * k);
                    self.ui.image(r(a.x + (a.w - iw) / 2.0, a.y + (a.h - ih) / 2.0, iw, ih), i.w, i.h, &i.px);
                }
                let t = format!("{} {}", ["Inizio", "Fine"][n], cut::time(t));
                let tw = self.ui.width(&t, 13.0, 400) + 16.0;
                self.ui.fill(r(a.x, a.bottom() - 24.0, tw, 24.0), 0x1C1B1E);
                self.ui.text(r(a.x + 8.0, a.bottom() - 24.0, tw, 24.0), &t, 13.0, 400, 0xF3F1F4, Align::Left);
            }
            y += h + 14.0;
        }
        // Striscia con le due maniglie
        let a = r(b.x + 12.0, y, b.w - 24.0, 52.0);
        self.ui.fill(a, th.card);
        let n = if d.video { cut::N } else { 1 };
        for (k, i) in d.strip.iter().enumerate() {
            if !d.video {
                // L'onda arriva grigia su nero: si ricolora con il tema
                let (c, bg) = (th.acc_text, th.card);
                let px: Vec<u8> = i.px.chunks_exact(4).flat_map(|p| { let v = (p[1] as u32 * 255 / 0x85).min(255); let m = |s: u32| (((c >> s & 255) * v + (bg >> s & 255) * (255 - v)) / 255) as u8; [m(0), m(8), m(16), 0] }).collect();
                self.ui.image(a, i.w, i.h, &px);
                continue;
            }
            self.ui.image(r(a.x + a.w * k as f32 / n as f32, a.y, a.w / n as f32, a.h), i.w, i.h, &i.px); }
        let mut set = None;
        if let Some((f, t)) = self.ui.range("cut", a, (d.from / secs) as f32, (d.to / secs) as f32, (0.1 / secs) as f32) {
            // Decimi di secondo, senza spostare la maniglia ferma
            let snap = |v: f32, old: f64| if (v as f64 * secs - old).abs() < 0.0005 * secs.max(1.0) { old } else { (v as f64 * secs * 10.0).round() / 10.0 };
            set = Some((snap(f, d.from).min(d.to), snap(t, d.to).min(secs)));
        }
        if playing {
            // Il cursore segue il video; alla fine del pezzo ci si ferma
            self.spin = true;
            if let Some(t) = play::at() {
                if t >= d.from && t < d.to { self.ui.fill(r(a.x + a.w * (t / secs) as f32 - 1.0, a.y - 3.0, 2.0, a.h + 6.0), th.text); }
                if t >= d.to { self.cmds.push(Cmd::StopPlay); }
            }
        }
        y += 66.0;
        self.ui.text(r(b.x, y, 26.0, 36.0), "Da", 14.0, 400, th.muted, Align::Left);
        let ta = self.ui.edit(id("cut-a", 0), r(b.x + 28.0, y, 92.0, 36.0), "0:00", false);
        self.ui.text(r(b.x + 134.0, y, 16.0, 36.0), "a", 14.0, 400, th.muted, Align::Left);
        let tb = self.ui.edit(id("cut-b", 0), r(b.x + 152.0, y, 92.0, 36.0), "1:30", false);
        // Se cambia il pezzo, l'esito di prima non vale più
        let before = (d.from, d.to);
        if let Some((f, t)) = set { (d.from, d.to) = (f, t); }
        else if (ta.as_str(), tb.as_str()) != (d.shown.0.as_str(), d.shown.1.as_str()) && !d.shown.0.is_empty() {
            // Scritto a mano: vale appena ha senso
            if let (Ok(f), Ok(t)) = (job::parse_time(&ta), job::parse_time(&tb)) {
                let (f, t) = (f.unwrap_or(0.0).min(secs), t.unwrap_or(secs).min(secs));
                if t - f >= 0.1 { (d.from, d.to) = (f, t); }
            }
            d.shown = (ta.clone(), tb.clone());
        }
        if before != (d.from, d.to) { self.jobs[CUT].clear(); if play::on() { self.cmds.push(Cmd::StopPlay); } }
        let want = (cut::time(d.from), cut::time(d.to));
        if set.is_some() || d.shown.0.is_empty() {
            for (i, t, old) in [("cut-a", &want.0, &ta), ("cut-b", &want.1, &tb)] { if t != old { if let Some(h) = self.ui.edit_handle(id(i, 0)) { set_edit_text(h, t); } } }
            d.shown = want;
        }
        self.ui.text(r(b.x + 260.0, y, 130.0, 36.0), &format!("Restano {}", cut::time(d.to - d.from)), 13.0, 400, th.muted, Align::Left);
        if d.video {
            let f = ["Preciso", "Veloce"];
            let w = self.ui.choice_width(&f);
            if self.ui.choice("cut-how", b.right() - w, y, &f, &mut self.cfg.fast_cut) { self.cmds.push(Cmd::SaveConfig); }
        }
        let hint = d.video && self.cfg.fast_cut == 1;
        drop(d);
        if !self.ui.dragging() { cut::preview(&shared); }
        let y = y + 52.0;
        if self.action(r(b.x, y, b.w, 146.0), "Taglia", ic::SCISSORS, true) { self.cmds.push(Cmd::Cut); }
        if self.jobs[CUT].state().text.is_empty() {
            let t = if hint { "Veloce: istantaneo e senza perdere qualità, ma può iniziare qualche secondo prima." } else { "Trascina le maniglie o scrivi i tempi. Il pezzo tagliato è un file nuovo." };
            self.ui.text(r(b.x, y + 54.0, b.w, 22.0), t, 13.0, 400, th.muted, Align::Left);
        }
    }

    fn phone(&mut self, b: R) {
        let th = self.ui.th;
        let srv = self.srv.clone().filter(|s| !s.stopped());
        let files = match &srv { Some(s) => s.st().files.clone(), None => self.outbox.clone() };
        let (lx, lw) = (b.x + 252.0, b.w - 252.0);
        // A sinistra il codice
        let q = r(b.x, b.y, 228.0, 228.0);
        match (&srv, self.nets.get(self.net)) {
            (Some(s), Some((net, ip))) => {
                if let Some(c) = qr::make(&s.url(*ip)) { self.ui.qr(q, c.size() as usize, |x, y| c.get_module(x as i32, y as i32)); }
                let on = s.connected();
                self.ui.round(r(b.x + 2.0, q.bottom() + 20.0, 9.0, 9.0), 4.5, Some(if on { th.ok } else { th.line }), None);
                self.ui.text(r(b.x + 20.0, q.bottom() + 12.0, 208.0, 24.0), if on { "Telefono collegato" } else { "Inquadralo con la fotocamera" }, 14.0, 400, th.text, Align::Left);
                self.ui.text(r(b.x, q.bottom() + 38.0, 228.0, 20.0), &format!("Rete: {net}"), 13.0, 400, th.muted, Align::Left);
                if self.nets.len() > 1 && self.ui.button(id("net", 0), r(b.x, q.bottom() + 66.0, 228.0, 34.0), "Prova un'altra rete", None) { self.cmds.push(Cmd::NextNet); }
                if !on { self.ui.para(r(b.x, q.bottom() + 108.0, 228.0, 84.0), "Non si apre? Telefono e PC devono stare sulla stessa rete e Windows deve permettere a Multi-Tool di usarla.", 13.0, th.muted); }
                if self.ui.button(id("ph-off", 0), r(b.x, b.bottom() - 40.0, 228.0, 40.0), "Ferma la condivisione", None) { self.cmds.push(Cmd::PhoneOff); }
            }
            (Some(_), None) => {
                self.ui.card(q);
                self.ui.para(q.inset(20.0, 60.0), "Il PC non è collegato a nessuna rete. Accendi il Wi-Fi o l'hotspot del telefono.", 14.0, th.err);
                if self.ui.button(id("net", 1), r(b.x, q.bottom() + 12.0, 228.0, 38.0), "Riprova", None) { self.cmds.push(Cmd::NextNet); }
            }
            _ => {
                self.ui.card(q);
                self.ui.icon(ic::SMARTPHONE, q.x + 100.0, q.y + 56.0, 28.0, th.muted);
                self.ui.para(r(q.x + 22.0, q.y + 100.0, q.w - 44.0, 90.0), "Avvia e inquadra il codice col telefono. Non serve installare nulla.", 14.0, th.muted);
                if self.ui.primary(id("ph-on", 0), r(b.x, q.bottom() + 12.0, 228.0, 42.0), "Avvia", Some(ic::SMARTPHONE), true) { self.cmds.push(Cmd::PhoneOn); }
                self.ui.para(r(b.x, q.bottom() + 66.0, 228.0, 100.0), "La prima volta Windows chiede il permesso per la rete: accetta. Si spegne da sola dopo 10 minuti senza nessuno.", 13.0, th.muted);
            }
        }
        // A destra: da mandare, testo, arrivati
        self.head(lx, b.y, "Per il telefono");
        if self.ui.button(id("ph-add", 0), r(b.right() - 112.0, b.y - 6.0, 112.0, 32.0), "Aggiungi file", None) { self.cmds.push(Cmd::PhoneAdd); }
        let a = r(lx, b.y + 32.0, lw, 132.0);
        self.ui.card(a);
        let mut rm = None;
        if files.is_empty() { self.ui.text(a, "Trascina qui i file da mandare", 14.0, 400, th.muted, Align::Center); }
        self.ui.list("ph-files", a.inset(6.0, 6.0), files.len(), 36.0, |ui, i, q| {
            ui.path_text(r(q.x + 10.0, q.y, q.w - 130.0, q.h), &win::file_name(&files[i]), 14.0, ui.th.text);
            ui.text(r(q.right() - 116.0, q.y, 76.0, q.h), &win::size(media::shown_size(&files[i])), 13.0, 400, ui.th.muted, Align::Right);
            if ui.icon_button(id("ph-rm", i), r(q.right() - 34.0, q.y + 4.0, 28.0, 28.0), ic::X, true) { rm = Some(i); }
        });
        if let Some(i) = rm { match &srv { Some(s) => s.remove(i), None => { self.outbox.remove(i); } } }
        self.head(lx, b.y + 180.0, "Testo per il telefono");
        let t = self.ui.edit(id("ph-text", 0), r(lx, b.y + 206.0, lw, 62.0), "Scrivi qui un link o un testo: lo copi dal telefono", true);
        if let Some(s) = &srv { s.set_text(&t.replace("\r\n", "\n")); }
        self.head(lx, b.y + 284.0, "Arrivati dal telefono");
        let a = r(lx, b.y + 310.0, lw, b.h - 310.0);
        self.ui.card(a);
        let (inbox, moving) = match &srv { Some(s) => { let s = s.st(); (s.inbox.clone(), s.moving.clone()) } None => (self.arrived.clone(), None) };
        let mut top = a.y + 6.0;
        if let Some((n, d, t)) = &moving {
            self.ui.text(r(a.x + 16.0, top + 2.0, a.w - 32.0, 24.0), &format!("{n}, {:.0}%", *d as f32 * 100.0 / (*t).max(1) as f32), 14.0, 400, th.text, Align::Left);
            self.ui.progress(r(a.x + 16.0, top + 28.0, a.w - 32.0, 5.0), *d as f32 / (*t).max(1) as f32);
            top += 40.0;
        } else if inbox.is_empty() { self.ui.text(a, "Finiscono nella cartella Download", 14.0, 400, th.muted, Align::Center); }
        let mut act = None;
        self.ui.list("ph-in", r(a.x + 6.0, top, a.w - 12.0, a.bottom() - 6.0 - top), inbox.len(), 38.0, |ui, i, q| {
            let (t, icon, go) = match &inbox[i] { phone::Item::File(p) => (win::file_name(p), ic::FOLDER_OPEN, Cmd::Reveal(p.clone())), phone::Item::Text(t) => (t.replace('\n', " "), ic::COPY, Cmd::CopyPrivate(t.clone())) };
            ui.text(r(q.x + 10.0, q.y, q.w - 52.0, q.h), &t, 14.0, 400, ui.th.text, Align::Left);
            if ui.icon_button(id("ph-go", i), r(q.right() - 36.0, q.y + 4.0, 30.0, 30.0), icon, true) { act = Some(go); }
        });
        if let Some(c) = act { self.cmds.push(c); }
    }

    fn disk_start(&mut self, b: R, st: &job::State) {
        let th = self.ui.th;
        self.head(b.x, b.y, "Quale disco guardo?");
        let n = self.drives.len().max(1);
        let cols = n.min(3) as f32;
        let w = ((b.w - 12.0 * (cols - 1.0)) / cols).min(312.0);
        let ds = self.drives.clone();
        for (k, d) in ds.iter().enumerate().take(6) {
            let a = r(b.x + (k % 3) as f32 * (w + 12.0), b.y + 28.0 + (k / 3) as f32 * 100.0, w, 88.0);
            let i = id("drive", k);
            let (over, _, click) = self.ui.hit(i, a);
            let h = self.ui.hover(i, over || (self.ui.show_focus && self.ui.focus == i));
            self.ui.round(a, 10.0, Some(mix(th.card, th.hover, h)), Some((mix(th.line, th.acc_text, h * 0.6), 1.0)));
            self.ui.icon(ic::HARD_DRIVE, a.x + 16.0, a.y + 14.0, 20.0, th.acc_text);
            self.ui.text(r(a.x + 46.0, a.y + 12.0, a.w - 56.0, 24.0), &d.name, 14.0, 600, th.text, Align::Left);
            self.ui.progress(r(a.x + 16.0, a.y + 46.0, a.w - 32.0, 6.0), 1.0 - d.free as f32 / d.total as f32);
            self.ui.text(r(a.x + 16.0, a.y + 58.0, a.w - 32.0, 20.0), &format!("{} liberi su {}", win::size(d.free), win::size(d.total)), 13.0, 400, th.muted, Align::Left);
            if click { self.cmds.push(Cmd::ScanDisk(d.root.clone())); }
        }
        let mut y = b.y + 28.0 + (n.min(6)).div_ceil(3) as f32 * 100.0 + 2.0;
        let (c, x) = self.btn(id("scan", 0), b.x, y, 38.0, "Solo i miei file", None);
        if c { self.cmds.push(Cmd::ScanDisk(win::home())); }
        if self.btn(id("scan", 1), x + 10.0, y, 38.0, "Una cartella...", None).0 { self.cmds.push(Cmd::PickDisk); }
        if !st.text.is_empty() { self.ui.text(r(x + 160.0, y, b.right() - x - 160.0, 38.0), &st.text, 13.0, 400, if st.error { th.err } else { th.muted }, Align::Left); }
        y += 62.0;
        self.head(b.x, y, "Pulizia rapida");
        let a = r(b.x, y + 26.0, b.w, 145.0);
        self.ui.card(a);
        self.ui.fill(r(a.x + 1.0, a.y + 72.0, a.w - 2.0, 1.0), th.line);
        let q = self.quick.clone();
        let q = q.lock().unwrap();
        let rows = match q.as_ref() {
            None => ["Guardo...".to_string(), "Guardo...".to_string()],
            Some(q) => [
                if q.bin_items == 0 { "È vuoto".into() } else { format!("{} in {} elementi", win::size(q.bin), disk::thousands(q.bin_items)) },
                if q.temp.is_empty() { "Niente da togliere".into() } else { format!("{} che nessuno tocca da almeno una settimana", win::size(q.temp.iter().map(|g| g.size).sum())) },
            ],
        };
        for (n, (t, icon)) in [("Cestino", ic::TRASH_2), ("File temporanei", ic::FILE)].into_iter().enumerate() {
            let y = a.y + n as f32 * 72.0;
            self.ui.icon(icon, a.x + 18.0, y + 27.0, 18.0, th.muted);
            self.ui.text(r(a.x + 50.0, y + 14.0, a.w - 220.0, 22.0), t, 14.0, 400, th.text, Align::Left);
            self.ui.text(r(a.x + 50.0, y + 36.0, a.w - 200.0, 20.0), &rows[n], 13.0, 400, th.muted, Align::Left);
        }
        let has = q.as_ref().map_or([false; 2], |q| [q.bin_items > 0, !q.temp.is_empty()]);
        drop(q);
        // Prima si guarda cosa c'è dentro, poi si decide
        if has[0] && self.ui.button(id("see", 0), r(a.right() - 142.0, a.y + 18.0, 126.0, 36.0), "Vedi cosa c'è", None) { self.disk_sub = 2; self.sure = false; }
        if has[1] && self.ui.button(id("see", 1), r(a.right() - 142.0, a.y + 90.0, 126.0, 36.0), "Vedi cosa c'è", None) { self.disk_sub = 1; self.sure = false; }
    }

    fn back(&mut self, b: R, title: &str) -> bool {
        let th = self.ui.th;
        let c = self.ui.icon_button(id("indietro", 0), r(b.x - 6.0, b.y - 4.0, 34.0, 34.0), ic::ARROW_LEFT, true);
        self.ui.text(r(b.x + 34.0, b.y - 4.0, b.w - 34.0, 34.0), title, 15.0, 600, th.text, Align::Left);
        c
    }

    fn trash_view(&mut self, b: R) {
        let th = self.ui.th;
        let q = self.quick.clone();
        let q = q.lock().unwrap();
        let Some(q) = q.as_ref() else { self.disk_sub = 0; return };
        if self.back(b, &format!("Nel Cestino: {} in {} elementi", win::size(q.bin), disk::thousands(q.bin_items))) { self.disk_sub = 0; }
        let a = r(b.x, b.y + 42.0, b.w, (q.trash.len().max(2) as f32 * 46.0 + 12.0).min(b.h - 42.0 - 58.0));
        self.ui.card(a);
        if q.trash.is_empty() { self.ui.para(r(a.x + 24.0, a.y + 24.0, a.w - 48.0, 60.0), "Non riesco a leggere l'elenco da qui. Aprilo in Esplora file per vedere cosa c'è.", 14.0, th.muted); }
        self.ui.list("cestino", a.inset(6.0, 6.0), q.trash.len(), 46.0, |ui, i, z| {
            let t = &q.trash[i];
            ui.text(r(z.x + 12.0, z.y + 3.0, z.w - 220.0, 22.0), &t.name, 14.0, 400, ui.th.text, Align::Left);
            ui.path_text(r(z.x + 12.0, z.y + 23.0, z.w - 220.0, 18.0), &format!("Era in {}", t.from), 12.0, ui.th.muted);
            ui.text(r(z.right() - 200.0, z.y, 104.0, z.h), &disk::ago(t.days), 13.0, 400, ui.th.muted, Align::Right);
            ui.text(r(z.right() - 92.0, z.y, 80.0, z.h), &win::size(t.size), 14.0, 400, ui.th.text, Align::Right);
        });
        let (c, x) = { let w = self.ui.width("Svuota il Cestino", 14.0, 600) + 64.0; (self.ui.primary(id("bin", 0), r(b.x, b.bottom() - 42.0, w, 42.0), "Svuota il Cestino", Some(ic::TRASH_2), true), b.x + w) };
        if c { self.cmds.push(Cmd::EmptyBin); }
        if self.btn(id("bin", 1), x + 10.0, b.bottom() - 42.0, 42.0, "Recupera qualcosa", Some(ic::UNDO_2)).0 { self.cmds.push(Cmd::OpenBin); }
    }

    /// Riga "Seleziona tutto" sopra un elenco con le spunte. true se va cambiato tutto.
    fn all_row(&mut self, x: f32, y: f32, w: f32, on: usize, total: usize, note: &str) -> bool {
        let th = self.ui.th;
        let t = if total > 0 && on == total { "Deseleziona tutto" } else { "Seleziona tutto" };
        let tw = self.ui.width(t, 14.0, 400).ceil();
        let c = total > 0 && self.ui.check_some(id("tutto", 0), r(x + 10.0, y, 46.0 + tw, 34.0), x + 19.0, on > 0, on == total);
        self.ui.text(r(x + 52.0, y, tw + 4.0, 34.0), t, 14.0, 400, if total > 0 { th.text } else { th.muted }, Align::Left);
        let n = if on == 0 { String::new() } else { format!("{} su {}", disk::thousands(on as u64), disk::thousands(total as u64)) };
        let n = [n.as_str(), note].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(", ");
        self.ui.text(r(x + 68.0 + tw, y, w - 68.0 - tw, 34.0), &n, 13.0, 400, th.muted, Align::Left);
        c
    }

    fn temp_view(&mut self, b: R) {
        let th = self.ui.th;
        let q = self.quick.clone();
        let mut q = q.lock().unwrap();
        let Some(q) = q.as_mut().filter(|q| !q.temp.is_empty()) else { self.disk_sub = 0; return };
        if self.disk_sub >= 3 {
            let Some(g) = q.temp.get(self.disk_sub - 3) else { self.disk_sub = 1; return };
            if self.back(b, &format!("{}: {} file, {}", g.who, disk::thousands(g.files.len() as u64), win::size(g.size))) { self.disk_sub = 1; self.ui.scroll_top("temp-file"); }
            let a = r(b.x, b.y + 42.0, b.w, (g.files.len() as f32 * 46.0 + 12.0).min(b.h - 42.0));
            self.ui.card(a);
            let mut show = None;
            self.ui.list("temp-file", a.inset(6.0, 6.0), g.files.len(), 46.0, |ui, i, z| {
                let (p, size, days) = &g.files[i];
                ui.path_text(r(z.x + 12.0, z.y + 3.0, z.w - 250.0, 22.0), &win::file_name(p), 14.0, ui.th.text);
                ui.path_text(r(z.x + 12.0, z.y + 23.0, z.w - 250.0, 18.0), &p.parent().map(|d| d.display().to_string()).unwrap_or_default(), 12.0, ui.th.muted);
                ui.text(r(z.right() - 236.0, z.y, 104.0, z.h), &disk::ago(*days), 13.0, 400, ui.th.muted, Align::Right);
                ui.text(r(z.right() - 126.0, z.y, 80.0, z.h), &win::size(*size), 14.0, 400, ui.th.text, Align::Right);
                if ui.icon_button(id("tf", i), r(z.right() - 38.0, z.y + 7.0, 32.0, 32.0), ic::FOLDER_OPEN, true) { show = Some(p.clone()); }
            });
            if let Some(p) = show { self.cmds.push(Cmd::Reveal(p)); }
            return;
        }
        if self.back(b, "File temporanei") { self.disk_sub = 0; }
        self.ui.para(r(b.x, b.y + 36.0, b.w, 40.0), "Avanzi che i programmi creano mentre lavorano e poi dimenticano. Qui ci sono solo quelli fermi da almeno una settimana; se a un programma servono ancora, li ricrea.", 13.0, th.muted);
        let on = q.temp.iter().filter(|g| g.on).count();
        let left = q.temp.iter().filter(|g| g.unsure).count();
        let note = if left > 0 && on == q.temp.len() { "compresi quelli che non so di chi siano: dagli un'occhiata".to_string() } else { String::new() };
        if self.all_row(b.x, b.y + 80.0, b.w, on, q.temp.len(), &note) {
            self.sure = false;
            let v = on < q.temp.len();
            for g in &mut q.temp { g.on = v; }
        }
        let a = r(b.x, b.y + 116.0, b.w, (q.temp.len() as f32 * 54.0 + 12.0).min(b.h - 116.0 - 58.0));
        self.ui.card(a);
        let (mut flip, mut open) = (None, None);
        self.ui.list("temp", a.inset(6.0, 6.0), q.temp.len(), 54.0, |ui, i, z| {
            let g = &q.temp[i];
            if ui.check(id("tg", i), r(z.x + 4.0, z.y + 9.0, 36.0, 36.0), g.on) { flip = Some(i); }
            let row = r(z.x + 44.0, z.y + 2.0, z.w - 44.0, z.h - 4.0);
            let k = id("tgo", i);
            let (over, _, click) = ui.hit(k, row);
            let h = ui.hover(k, over || (ui.show_focus && ui.focus == k));
            if h > 0.01 { let c = mix(ui.th.card, ui.th.hover, h); ui.round(row, 6.0, Some(c), None); }
            ui.text(r(row.x + 8.0, z.y + 5.0, row.w - 150.0, 24.0), &g.who, 14.0, 600, ui.th.text, Align::Left);
            ui.text(r(row.x + 8.0, z.y + 27.0, row.w - 150.0, 20.0), &format!("{} file, {}. {}", disk::thousands(g.files.len() as u64), disk::ago(g.days), g.what), 13.0, 400, ui.th.muted, Align::Left);
            ui.text(r(z.right() - 130.0, z.y, 90.0, z.h), &win::size(g.size), 14.0, 400, ui.th.text, Align::Right);
            ui.icon(ic::CHEVRON_RIGHT, z.right() - 28.0, z.y + 19.0, 16.0, ui.th.muted);
            if click { open = Some(i); }
        });
        if let Some(i) = flip { q.temp[i].on ^= true; self.sure = false; }
        if let Some(i) = open { self.disk_sub = 3 + i; }
        let size: u64 = q.temp.iter().filter(|g| g.on).map(|g| g.size).sum();
        let any = q.temp.iter().any(|g| g.on);
        let t = if self.sure { "Sì, elimina per sempre".to_string() } else { format!("Elimina i selezionati, {}", win::size(size)) };
        let w = self.ui.width(&t, 14.0, 600).ceil() + 64.0;
        if self.ui.primary(id("temp", self.sure as usize), r(b.x, b.bottom() - 42.0, w, 42.0), &t, Some(ic::TRASH_2), any) { if self.sure { self.cmds.push(Cmd::CleanTemp); } else { self.sure = true; } }
        if self.sure { if self.btn(id("temp", 2), b.x + w + 10.0, b.bottom() - 42.0, 42.0, "No, aspetta", None).0 { self.sure = false; } }
        else { self.ui.text(r(b.x + w + 14.0, b.bottom() - 42.0, b.w - w - 14.0, 42.0), "Clicca una riga per vedere i file. Non passano dal Cestino.", 13.0, 400, th.muted, Align::Left); }
    }

    fn settings(&mut self, b: R) {
        let b = r(b.x, b.y - 26.0, b.w, b.h + 26.0);
        if self.ui.choice("set", b.x, b.y, &["Generali", "Scorciatoie", "Strumenti"], &mut self.set_tab) { self.cmds.push(Cmd::GoTo(SETTINGS)); }
        let c = r(b.x, b.y + 60.0, b.w, b.h - 60.0);
        match self.set_tab { 0 => self.general(c), 1 => self.shortcuts(c), _ => self.arrange(c) }
    }

    fn general(&mut self, b: R) {
        let th = self.ui.th;
        let x = b.x + 170.0;
        let row = |ui: &mut Ui, y: f32, t: &str| ui.text(r(b.x, y, 165.0, 36.0), t, 14.0, 400, th.text, Align::Left);
        row(&mut self.ui, b.y, "Aspetto");
        if self.ui.choice("theme", x, b.y, &["Come Windows", "Chiaro", "Scuro"], &mut self.cfg.theme) { self.cmds.push(Cmd::Theme); }
        row(&mut self.ui, b.y + 44.0, "Colore");
        let mut hovered = None;
        for (n, name) in ACCENTS.iter().enumerate() {
            let a = r(x + n as f32 * 44.0, b.y + 46.0, 32.0, 32.0);
            let i = id("acc", n);
            let (over, _, click) = self.ui.hit(i, a);
            let on = self.cfg.accent == n;
            self.ui.round(a, 16.0, Some(accent_sample(n)), None);
            if on { self.ui.icon(ic::CHECK, a.x + 7.0, a.y + 7.0, 18.0, 0xFFFFFF); }
            if over || (self.ui.show_focus && self.ui.focus == i) { self.ui.round(a.inset(-3.0, -3.0), 19.0, None, Some((th.muted, 2.0))); }
            if over { hovered = Some(*name); }
            if click && !on { self.cfg.accent = n; self.cmds.push(Cmd::Theme); }
        }
        self.ui.text(r(x + 230.0, b.y + 44.0, 120.0, 36.0), hovered.unwrap_or(ACCENTS[self.cfg.accent]), 13.0, 400, th.muted, Align::Left);
        row(&mut self.ui, b.y + 88.0, "Parte con Windows");
        let on = self.autostart;
        if self.ui.switch(id("auto", 0), x, b.y + 94.0, on) { self.cmds.push(Cmd::Autostart(!on)); }
        self.ui.text(r(x + 56.0, b.y + 88.0, b.right() - x - 56.0, 36.0), "Si avvia in silenzio, vicino all'orologio", 13.0, 400, th.muted, Align::Left);
        row(&mut self.ui, b.y + 132.0, "Menu Invia a");
        let on = self.send_to;
        if self.ui.switch(id("sendto", 0), x, b.y + 138.0, on) { self.cmds.push(Cmd::SendTo(!on)); }
        self.ui.text(r(x + 56.0, b.y + 132.0, b.right() - x - 56.0, 36.0), "Tasto destro su un file, Invia a, Multi-Tool", 13.0, 400, th.muted, Align::Left);
        row(&mut self.ui, b.y + 176.0, "Appunti riservati");
        let on = self.cfg.private;
        if self.ui.switch(id("priv", 0), x, b.y + 182.0, on) { self.cfg.private = !on; self.cmds.push(Cmd::SaveConfig); }
        self.ui.text(r(x + 56.0, b.y + 176.0, b.right() - x - 56.0, 36.0), "QR e testi copiati non restano in Win+V", 13.0, 400, th.muted, Align::Left);
        row(&mut self.ui, b.y + 220.0, "Componenti");
        let st = self.jobs[SETTINGS].state();
        let t = if st.running || st.error { st.text.clone() } else if self.parts_size == 0 { "Per video, foto e testo. Si scaricano da soli".to_string() } else {
            let l: Vec<&str> = [(job::has_youtube(), "YouTube"), (job::has_ffmpeg(), "video e foto"), (job::has_reader(), "lettore di testo")].iter().filter(|x| x.0).map(|x| x.1).collect();
            format!("{}: {}", l.join(", "), win::size(self.parts_size))
        };
        self.ui.text(r(x, b.y + 220.0, b.right() - x - 132.0, 36.0), &t, 13.0, 400, th.muted, Align::Left);
        let busy = [YOUTUBE, CONVERT, COMPRESS, PDF, CUT, OCR, SETTINGS].iter().any(|&i| self.jobs[i].running());
        if self.parts_size > 0 && !busy && self.ui.button(id("rmparts", 0), r(b.right() - 92.0, b.y + 220.0, 92.0, 36.0), "Rimuovi", None) { self.cmds.push(Cmd::RemoveComponents); }
        if self.parts_size == 0 && !busy && self.ui.button(id("getparts", 0), r(b.right() - 116.0, b.y + 220.0, 116.0, 36.0), "Scarica ora", None) { self.cmds.push(Cmd::GetParts); }
        row(&mut self.ui, b.y + 264.0, "Controllo automatico");
        let on = self.cfg.auto_check;
        if self.ui.switch(id("autoupd", 0), x, b.y + 270.0, on) { self.cfg.auto_check = !on; self.cmds.push(Cmd::SaveConfig); }
        self.ui.text(r(x + 56.0, b.y + 264.0, b.right() - x - 56.0, 36.0), "Guarda ogni giorno se c'è una versione nuova", 13.0, 400, th.muted, Align::Left);
        row(&mut self.ui, b.y + 308.0, "Aggiornamenti");
        self.updates(r(x, b.y + 308.0, b.right() - x, 90.0));
        let (c, x) = self.btn(id("quit", 0), b.x, b.bottom() - 40.0, 40.0, "Chiudi Multi-Tool", Some(ic::LOG_OUT));
        if c { self.cmds.push(Cmd::Quit); }
        self.ui.text(r(x + 16.0, b.bottom() - 40.0, b.right() - x - 16.0, 40.0), "Icone Lucide, licenza ISC.", 13.0, 400, th.muted, Align::Left);
    }

    /// Riga degli aggiornamenti: cosa c'è di nuovo, e il pulsante per prenderlo.
    fn updates(&mut self, a: R) {
        let th = self.ui.th;
        let n = self.news.lock().unwrap().clone();
        let st = self.jobs[UPDATE].state();
        let line = |w: f32| r(a.x, a.y, a.w - w - 16.0, 36.0);
        if st.running {
            self.ui.text(line(94.0), &st.text, 13.0, 400, th.text, Align::Left);
            if st.progress >= 0.0 { self.ui.progress(r(a.x, a.y + 38.0, a.w - 110.0, 4.0), st.progress); }
            if self.ui.button(id("upd-stop", 0), r(a.right() - 94.0, a.y, 94.0, 36.0), "Annulla", None) { self.cmds.push(Cmd::StopUpdate); }
            return;
        }
        if self.ready.is_some() {
            let t = if self.srv.is_some() { "Pronta: si installa appena spegni la condivisione col telefono" } else { "Pronta: si installa appena finisce il lavoro in corso" };
            self.ui.text(line(94.0), t, 13.0, 400, th.text, Align::Left);
            if self.ui.button(id("upd-stop", 1), r(a.right() - 94.0, a.y, 94.0, 36.0), "Annulla", None) { self.cmds.push(Cmd::StopUpdate); }
            return;
        }
        if let Some(v) = &n.next {
            let t = if v.size > 0 { format!("È uscita la {}, {}", v.version, win::size(v.size)) } else { format!("È uscita la {}", v.version) };
            self.ui.text(line(116.0), &t, 14.0, 600, th.text, Align::Left);
            if self.ui.primary(id("upd", 0), r(a.right() - 116.0, a.y, 116.0, 36.0), "Aggiorna", None, true) { self.cmds.push(Cmd::Update); }
            let (t, c) = if st.error { (st.text.clone(), th.err) } else if v.notes.is_empty() { ("Si chiude e si riapre da sola. Le impostazioni restano.".into(), th.muted) } else { (v.notes.clone(), th.muted) };
            self.ui.para(r(a.x, a.y + 36.0, a.w - 132.0, 54.0), &t, 13.0, c);
            return;
        }
        let t = if n.asking { "Controllo...".to_string() } else {
            match n.ok {
                Some(false) => "GitHub non risponde. Controlla la connessione e riprova".into(),
                Some(true) => format!("Hai l'ultima versione, la {}", update::MINE),
                None if self.cfg.auto_check => format!("Versione {}. Controllo una volta al giorno", update::MINE),
                None => format!("Versione {}. Controllo solo se me lo chiedi", update::MINE),
            }
        };
        self.ui.text(line(116.0), &t, 13.0, 400, th.muted, Align::Left);
        if !n.asking && self.ui.button(id("upd", 1), r(a.right() - 116.0, a.y, 116.0, 36.0), "Controlla", None) { self.cmds.push(Cmd::CheckUpdate); }
        if st.error { self.ui.para(r(a.x, a.y + 36.0, a.w - 132.0, 54.0), &st.text, 13.0, th.err); }
    }

    /// Ordine e visibilità degli strumenti nella barra laterale.
    fn arrange(&mut self, b: R) {
        let th = self.ui.th;
        self.ui.text(r(b.x, b.y - 14.0, b.w, 24.0), "Si spostano anche trascinandoli dalla barra o dalla Home. Quelli spenti si aprono con le scorciatoie.", 13.0, 400, th.muted, Align::Left);
        let a = r(b.x, b.y + 18.0, b.w, b.h - 18.0 - 54.0);
        self.ui.card(a);
        let all = tools();
        let t = self.cfg.tools.clone();
        // Righe: il titolo di ogni gruppo, poi i suoi strumenti
        let rows: Vec<Result<usize, usize>> = (0..GROUPS.len()).flat_map(|g| std::iter::once(Err(g)).chain((0..t.len()).filter(|&i| t[i].group == g).map(Ok)).collect::<Vec<_>>()).collect();
        let (mut step, mut flip) = (None, None);
        self.ui.list("tools", a.inset(6.0, 6.0), rows.len(), 44.0, |ui, k, q| {
            let i = match rows[k] {
                Ok(i) => i,
                Err(g) => return ui.text(r(q.x + 12.0, q.y + 14.0, q.w - 24.0, 24.0), GROUPS[g], 13.0, 600, ui.th.muted, Align::Left),
            };
            let Slot { page: n, on, group } = t[i];
            ui.icon(all[n].icon, q.x + 12.0, q.y + 13.0, 18.0, ui.th.muted);
            ui.text(r(q.x + 42.0, q.y, q.w - 210.0, q.h), all[n].name, 14.0, 400, if on { ui.th.text } else { ui.th.muted }, Align::Left);
            if ui.icon_button(id("t-up", i), r(q.right() - 136.0, q.y + 6.0, 32.0, 32.0), ic::ARROW_UP, i > 0 || group > 0) { step = Some((i, false)); }
            if ui.icon_button(id("t-dn", i), r(q.right() - 102.0, q.y + 6.0, 32.0, 32.0), ic::ARROW_DOWN, i + 1 < t.len() || group + 1 < GROUPS.len()) { step = Some((i, true)); }
            if ui.switch(id("t-on", i), q.right() - 54.0, q.y + 10.0, on) { flip = Some(n); }
        });
        if let Some((i, down)) = step { step_tool(&mut self.cfg.tools, i, down); self.cmds.push(Cmd::SaveConfig); }
        if flip.is_some_and(|n| self.cfg.flip_tool(n)) { self.cmds.push(Cmd::SaveConfig); }
        if self.btn(id("t-reset", 0), b.x, b.bottom() - 40.0, 40.0, "Ripristina l'ordine iniziale", Some(ic::ROTATE_CCW)).0 { self.cfg.reset_tools(); self.cmds.push(Cmd::SaveConfig); }
    }

    fn shortcuts(&mut self, b: R) {
        let th = self.ui.th;
        let (t, c) = if !self.key_note.is_empty() { (self.key_note.clone(), th.err) }
            else if self.recording.is_some() { ("Premi la nuova combinazione. Esc per lasciare com'era.".to_string(), th.acc_text) }
            else { ("Clicca una combinazione per cambiarla. Funzionano da qualsiasi programma.".to_string(), th.muted) };
        self.ui.text(r(b.x, b.y - 14.0, b.w, 24.0), &t, 13.0, 400, c, Align::Left);
        let a = r(b.x, b.y + 18.0, b.w, b.h - 18.0 - 54.0);
        self.ui.card(a);
        let n = self.hotkeys.len();
        // `list` presta la Ui alla riga: qui servono anche altri campi, quindi si raccoglie e si agisce dopo
        let rows: Vec<(&'static str, Vec<String>, bool)> = keys::SHOWN.iter().map(|&k| &self.hotkeys[k]).map(|h| (h.what, h.combo.parts(), h.ok)).collect();
        let rec = self.recording.and_then(|k| keys::SHOWN.iter().position(|x| *x == k));
        let live = { let mut m = keys::mod_names(keys::mods_now()); if !m.is_empty() { m.push("...".into()); } m };
        let (mut start, mut clear) = (None, None);
        self.ui.list("keys", a.inset(6.0, 6.0), n, 46.0, |ui, i, q| {
            let (what, parts, ok) = &rows[i];
            ui.text(r(q.x + 12.0, q.y, 220.0, q.h), what, 14.0, 400, ui.th.text, Align::Left);
            let z = r(q.right() - 250.0, q.y + 5.0, 206.0, 36.0);
            let k = id("rec", i);
            let (over, _, click) = ui.hit(k, z);
            let on = rec == Some(i);
            let focus = ui.show_focus && ui.focus == k;
            if on || focus { ui.round(z, 8.0, Some(ui.th.acc_soft), Some((ui.th.acc_text, 1.0))); } else if over { ui.round(z, 8.0, Some(ui.th.hover), None); }
            let show = if on { &live } else { parts };
            if show.is_empty() {
                ui.text(r(z.x, z.y, z.w - 10.0, z.h), if on { "Premi i tasti" } else { "Nessuna" }, 13.0, 400, if on { ui.th.acc_text } else { ui.th.muted }, Align::Right);
            } else { caps(ui, z.right() - 5.0, z.y + 5.0, show); }
            if !ok && !on { ui.text(r(q.x + 232.0, q.y, z.x - q.x - 226.0, q.h), "Occupata", 13.0, 400, ui.th.err, Align::Left); }
            if click { start = Some(i); }
            if !parts.is_empty() && !on && ui.icon_button(id("noc", i), r(q.right() - 38.0, q.y + 8.0, 30.0, 30.0), ic::X, true) { clear = Some(i); }
        });
        if let Some(i) = start { self.cmds.push(Cmd::Record(keys::SHOWN[i])); }
        if let Some(i) = clear { self.cmds.push(Cmd::ClearKey(keys::SHOWN[i])); }
        if self.btn(id("keys-reset", 0), b.x, b.bottom() - 40.0, 40.0, "Ripristina quelle iniziali", Some(ic::ROTATE_CCW)).0 { self.cmds.push(Cmd::ResetKeys); }
    }
}

/// Tasti disegnati uno per uno, allineati a destra.
fn caps(ui: &mut Ui, right: f32, y: f32, parts: &[String]) {
    let th = ui.th;
    let mut x = right;
    for p in parts.iter().rev() {
        let w = (ui.width(p, 13.0, 400).ceil() + 16.0).max(28.0);
        x -= w;
        ui.round(r(x, y, w, 26.0), 6.0, Some(th.bg), Some((th.line, 1.0)));
        ui.text(r(x, y, w, 26.0), p, 13.0, 400, th.text, Align::Center);
        x -= 4.0;
    }
}

/// Stessa tinta, altra luminosità.
fn with_light(c: Color, l: f32) -> Color {
    let (h, s, _) = hsl(c);
    let (h, s) = (h as f32, s as f32 / 100.0);
    let a = s * l.min(1.0 - l);
    let f = |n: f32| { let k = (n + h / 30.0) % 12.0; ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u32 };
    f(0.0) << 16 | f(8.0) << 8 | f(4.0)
}

fn hsl(c: Color) -> (u32, u32, u32) {
    let [r, g, b] = [c >> 16, c >> 8 & 255, c & 255].map(|v| v as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((mx + mn) / 2.0, mx - mn);
    if d == 0.0 { return (0, 0, (l * 100.0).round() as u32); }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if mx == r { ((g - b) / d).rem_euclid(6.0) } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    ((h * 60.0).round() as u32 % 360, (s * 100.0).round() as u32, (l * 100.0).round() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strumenti_salvati() {
        let new = read_tools("");
        assert_eq!(write_tools(&new), "0,1,2,11,3|4,5,6,7|13,8,9");
        // Dalla 1.4.1: ordine e strumenti nascosti restano, ognuno nel suo gruppo
        assert_eq!(write_tools(&read_tools("9,x1,0,2,11,3,13,4,5,x6,7,8")), "x1,0,2,11,3|4,5,x6,7|9,13,8");
        // Gruppi scelti a mano, anche vuoti, e roba che non esiste
        for t in ["9,0,1,2,11,3|x4,5,6,7|13,8", "0,1,2,11,3,4,5,6,7||13,8,9"] { assert_eq!(write_tools(&read_tools(t)), t); }
        assert_eq!(write_tools(&read_tools("99,x,0,0|4||")), "0,1,2,11,3|4,5,6,7|13,8,9");
    }

    #[test]
    fn strumenti_spostati() {
        let mut t = read_tools("");
        move_tool(&mut t, YOUTUBE, COLOR);
        assert_eq!(write_tools(&t), "1,2,11,3|4,0,5,6,7|13,8,9");
        move_tool(&mut t, DISK, CONVERT);
        assert_eq!(write_tools(&t), "9,1,2,11,3|4,0,5,6,7|13,8");
        let mut t = read_tools("0|4,5,6,7,1,2,11,3|13,8,9");
        step_tool(&mut t, 0, true);
        assert_eq!(write_tools(&t), "|0,4,5,6,7,1,2,11,3|13,8,9");
        step_tool(&mut t, 0, false);
        step_tool(&mut t, 0, false);
        assert_eq!(write_tools(&t), "0|4,5,6,7,1,2,11,3|13,8,9");
    }

    #[test]
    fn ingrandimento() {
        // Finestra minima e iniziale: nessuno. Poi cresce, ma non senza fine
        assert_eq!((zoom(884.0, 601.0), zoom(904.0, 681.0)), (1.0, 1.0));
        assert!(zoom(1400.0, 830.0) > 1.0 && zoom(1920.0, 1010.0) < 1.35);
        assert_eq!(zoom(3840.0, 2100.0), 1.6);
    }

    #[test]
    fn almeno_uno_resta() {
        let mut c = Config::default();
        c.reset_tools();
        for t in ORDER { c.flip_tool(t.0); }
        assert_eq!(c.tools.iter().filter(|t| t.on).count(), 1);
    }
}
