//! Le pagine: una funzione per strumento. I clic diventano comandi, eseguiti da main.rs a disegno finito.
use crate::cut;
use crate::disk;
use crate::drag::Load;
use crate::float;
use crate::icons as ic;
use crate::icons::P;
use crate::job::{self, Job};
use crate::keys::{self, Combo, Hotkey};
use crate::lock;
use crate::media::{self, Kind};
use crate::peek;
use crate::phone;
use crate::pin;
use crate::places::{self, Group};
use crate::qr;
use crate::recent::Recent;
use crate::script;
use crate::simba;
use crate::ui::*;
use crate::update;
use crate::play;
use crate::win;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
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
pub const AVVIO: usize = 14;
pub const APPS: usize = 15;
pub const PAGES: usize = 16;
/// Non è una pagina: è il lavoro che aggiorna il programma
pub const UPDATE: usize = 16;
/// Le sezioni iniziali della barra laterale. Poi decide l'utente: nomi, ordine, quante e cosa ci sta dentro.
const GROUPS: [&str; 3] = ["File e video", "Schermo", "Computer"];
/// Quante sezioni al massimo, e quanto può essere lungo un nome
const MOST: usize = 12;
pub const NAME: usize = 24;
/// Ordine iniziale degli strumenti, con la loro sezione
const ORDER: [(usize, usize); 14] = [(YOUTUBE, 0), (CONVERT, 0), (COMPRESS, 0), (CUT, 0), (PDF, 0), (COLOR, 1), (OCR, 1), (PIN, 1), (QR, 1), (PHONE, 2), (LOCK, 2), (DISK, 2), (AVVIO, 2), (APPS, 2)];
/// Le immagini da mettere in un PDF hanno un elenco loro
pub const PICS: usize = 4;
/// Il terzo formato di YouTube: la trascrizione
pub const TEXT: usize = 2;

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
        t("Avvio", ic::POWER, "Avvio pulito", "Cosa parte insieme a Windows. Quello che spegni resta al suo posto e si riaccende quando vuoi."),
        t("Aggiorna app", ic::PACKAGE_CHECK, "Aggiorna app", "I programmi del PC, non Multi-Tool. Scegli tu quali."),
    ]
}

#[derive(Clone)]
pub enum Cmd {
    AddFiles, PickYtFolder, PasteUrl, Youtube(String), Convert, Compress(String), Pdf(String), Reveal(PathBuf), CopyFiles(Vec<PathBuf>), OpenFolder(PathBuf),
    PickColor, Copy(String), Ocr, OcrFile, Pin(isize, bool), QrCopy(String), QrSave(String), QrRead, OpenUrl(String),
    PickLockFile, PickLockFolder, CloseHolder(lock::Holder), LockAgain,
    PickDisk, ScanDisk(PathBuf), DiskBack, Trash, EmptyBin, CleanTemp, Theme, Autostart(bool), SendTo(bool), Place(PathBuf), DropPlaces(Vec<PathBuf>), Quit, GoTo(usize), SaveConfig,
    Record(usize), ClearKey(usize), ResetKeys,
    Do(usize, usize), DropAsk, CopyPrivate(String), PickCut, DropCut, Cut, PlayCut, StopPlay, OpenFile(PathBuf), ToPhone(Vec<PathBuf>), PickAny, PasteAny, OpenBin, GetParts, CheckUpdate, Update, StopUpdate, PhoneOn, PhoneOff, PhoneAdd, ClearPhone, NextNet, ShowNews, Install, NoInstall,
    /// Colore scelto dalla tavolozza, mentre si trascina; `TintDone` quando si lascia
    Tint(Color), TintDone, Minutes, SaveText(String), ClearYt, Langs(R),
    Startup(crate::startup::Place, String, bool), UpgradeSearch, Upgrade(Option<String>),
    YtWave(String), YtWatch(String), YtClose, YtPiece(f64, f64),
    ShowLook, ShowFiles, CopyPhoto(Arc<phone::Photo>), SavePhotos(Vec<Arc<phone::Photo>>), DropPhoto(Arc<phone::Photo>),
}

/// Uno strumento al suo posto: pagina, visibile, sezione.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot { pub page: usize, pub on: bool, pub group: usize }

/// Una sezione della barra. `key` la riconosce anche quando cambia nome o posto.
#[derive(Clone, Debug, PartialEq)]
pub struct Section { pub key: usize, pub name: String }

/// Strumenti e sezioni: tutto quello che l'utente può sistemare a modo suo.
pub type Order = (Vec<Slot>, Vec<Section>);

/// Un nome che si può salvare: una riga sola, senza la barretta che separa le sezioni.
fn clean(t: &str) -> String {
    let t: String = t.chars().map(|c| if c == '|' || c.is_control() { ' ' } else { c }).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME).collect::<String>().trim_end().to_string()
}

/// "0,1,x2|4,5|8": la x nasconde, la barretta passa alla sezione dopo. `names` manca fino alla 1.4.3.
fn read_order(v: &str, names: Option<&str>) -> Order {
    let mut out: Vec<Slot> = vec![];
    let natural = |n: usize| ORDER.iter().find(|o| o.0 == n).map(|o| o.1);
    let mut names: Option<Vec<String>> = names.map(|n| n.split('|').map(clean).filter(|n| !n.is_empty()).take(MOST).collect()).filter(|n: &Vec<_>| !n.is_empty());
    let count = names.as_ref().map_or(GROUPS.len(), |n| n.len());
    // Fino alla 1.4.1 i gruppi non c'erano: ognuno va nel suo, nell'ordine in cui stava
    let old = names.is_none() && !v.contains('|');
    for (g, part) in v.split('|').enumerate() {
        for x in part.split(',') {
            let (n, on) = match x.strip_prefix('x') { Some(n) => (n, false), None => (x, true) };
            let Some((page, own)) = n.parse().ok().and_then(|n| Some((n, natural(n)?))) else { continue };
            if out.iter().all(|t| t.page != page) { out.push(Slot { page, on, group: if old { own } else { g.min(count - 1) } }); }
        }
    }
    out.sort_by_key(|t| t.group);
    // Strumenti mai visti prima (prima volta o versione nuova): dietro al loro vicino naturale, ovunque sia finito
    for (k, &(page, group)) in ORDER.iter().enumerate() {
        if out.iter().any(|t| t.page == page) { continue; }
        let near = ORDER[..k].iter().rev().filter(|p| p.1 == group).find_map(|p| out.iter().position(|t| t.page == p.0));
        let group = near.map_or(group.min(count - 1), |i| out[i].group);
        let at = near.map_or_else(|| out.partition_point(|t| t.group < group), |i| i + 1);
        out.insert(at, Slot { page, on: true, group });
    }
    // Un gruppo svuotato nelle versioni vecchie non si vedeva: non deve ricomparire
    if names.is_none() {
        let full: Vec<usize> = (0..count).filter(|&g| out.iter().any(|t| t.group == g)).collect();
        for t in &mut out { t.group = full.iter().position(|&g| g == t.group).unwrap_or(0); }
        names = Some(full.iter().map(|&g| GROUPS[g].to_string()).collect());
    }
    (out, names.unwrap_or_default().into_iter().enumerate().map(|(key, name)| Section { key, name }).collect())
}

fn write_order((t, s): &Order) -> (String, String) {
    let part = |g| t.iter().filter(|t| t.group == g).map(|t| format!("{}{}", if t.on { "" } else { "x" }, t.page)).collect::<Vec<_>>().join(",");
    ((0..s.len()).map(part).collect::<Vec<_>>().join("|"), s.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join("|"))
}

/// Lo strumento `n` prende il posto di `to`, anche in un'altra sezione.
fn move_tool(t: &mut Vec<Slot>, n: usize, to: usize) {
    let (Some(i), Some(k)) = (t.iter().position(|t| t.page == n), t.iter().position(|t| t.page == to)) else { return };
    let group = t[k].group;
    let one = t.remove(i);
    t.insert(k, Slot { group, ..one });
}

/// Lo strumento `n` va nella sezione `group`, al posto `at` tra quelli che si vedono.
fn place_tool(t: &mut Vec<Slot>, n: usize, group: usize, at: usize) {
    let Some(i) = t.iter().position(|t| t.page == n) else { return };
    let one = t.remove(i);
    let seen: Vec<usize> = (0..t.len()).filter(|&i| t[i].group == group && t[i].on).collect();
    let k = seen.get(at).copied().unwrap_or_else(|| seen.last().map_or_else(|| t.partition_point(|x| x.group < group), |i| i + 1));
    t.insert(k, Slot { group, ..one });
}

/// Un posto più su o più giù; dal bordo di una sezione si passa a quella accanto.
fn step_tool(t: &mut [Slot], i: usize, down: bool, sections: usize) {
    let j = if down { i + 1 } else { i.wrapping_sub(1) };
    if t.get(j).is_some_and(|o| o.group == t[i].group) { t.swap(i, j); }
    else if down { t[i].group = (t[i].group + 1).min(sections - 1); }
    else { t[i].group = t[i].group.saturating_sub(1); }
}

/// La sezione `from` va al posto di `to`, con tutti i suoi strumenti.
fn move_section((t, s): &mut Order, from: usize, to: usize) {
    let one = s.remove(from);
    s.insert(to, one);
    for t in t.iter_mut() {
        t.group = match t.group { g if g == from => to, g if from < g && g <= to => g - 1, g if to <= g && g < from => g + 1, g => g };
    }
    t.sort_by_key(|t| t.group);
}

/// Sezione nuova e vuota sotto la `g`. Ritorna la sua chiave.
fn add_section((t, s): &mut Order, g: usize, name: &str) -> usize {
    let key = s.iter().map(|s| s.key + 1).max().unwrap_or(0);
    s.insert(g + 1, Section { key, name: name.into() });
    for t in t.iter_mut().filter(|t| t.group > g) { t.group += 1; }
    key
}

/// Toglie una sezione. I suoi strumenti passano a quella sopra, o a quella sotto se è la prima.
fn drop_section((t, s): &mut Order, g: usize) {
    if s.len() < 2 { return; }
    s.remove(g);
    for t in t.iter_mut().filter(|t| t.group >= g) { t.group = t.group.saturating_sub(1); }
}

/// Cosa si può prendere col mouse, o cliccare col tasto destro.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Thing { Tool(usize), Section(usize) }

/// Una sezione come si vede nella barra: dove sta, chiave, nome e strumenti accesi.
struct Block { g: usize, key: usize, name: String, tools: Vec<usize> }

/// Uno strumento preso col mouse, nella barra o nella Home. Nella barra può essere una sezione intera.
pub struct Carry {
    what: Thing,
    from: (f32, f32),
    /// Dove è stato preso, rispetto al suo angolo
    grip: (f32, f32),
    bar: bool,
    /// Si è mosso abbastanza: non è un clic
    pub on: bool,
    /// Com'era prima, se si cambia idea con Esc
    before: Order,
}

/// Il nome di una sezione che si sta scrivendo. `new`: la sezione è appena nata, e se si cambia idea sparisce.
pub struct Rename { pub key: usize, pub new: bool, pub ready: bool }

#[derive(Default)]
pub struct Config {
    pub theme: usize, pub accent: Color, pub tinted: bool, pub yt_audio: usize, pub yt_quality: usize, pub yt_folder: Option<PathBuf>, pub colors: Vec<Color>,
    pub told_tray: bool, pub join_lines: bool, pub private: bool, pub fast_cut: usize,
    /// Strumenti nella barra laterale e nella Home, sempre in ordine di sezione
    pub order: Order,
    /// Guarda da solo, all'avvio del PC e quando si apre la finestra, se è uscita una versione nuova
    pub auto_check: bool,
    pub keys: Vec<(String, Combo)>,
    /// Posizione della finestra: x, y, larghezza, altezza, ingrandita
    pub place: Option<[i32; 5]>,
    /// Ultima volta che GitHub ha risposto (secondi dal 1970) e versione nuova trovata allora
    pub checked: u64,
    pub found: String,
    /// Ha già detto no alla proposta di installarlo
    pub stay_portable: bool,
    /// La trascrizione dice a che minuto è ogni capoverso
    pub minutes: bool,
    /// L'ultima versione che ha già tolto i resti di quelle prima
    pub swept: String,
}

/// Il colore scelto. Fino alla 1.5.2 era il numero di uno dei cinque pronti.
fn read_accent(v: &str) -> Color {
    const OLD: [Color; 5] = [0xCF2C31, 0x2563C9, 0x1F7A4A, 0x7A3FC2, 0xB4530A];
    if v.len() == 6 { if let Ok(c) = u32::from_str_radix(v, 16) { return c; } }
    v.parse().ok().and_then(|n: usize| OLD.get(n).copied()).unwrap_or(OLD[0])
}

fn config_path() -> PathBuf { win::local_data().join("impostazioni.txt") }

impl Config {
    pub fn load() -> Config {
        let mut c = Config { accent: ACCENTS[0].1, yt_quality: 1, private: true, auto_check: true, ..Default::default() };
        let (mut tools, mut names) = (String::new(), None);
        for l in std::fs::read_to_string(config_path()).unwrap_or_default().lines() {
            let Some((k, v)) = l.split_once('=') else { continue };
            match k {
                "tema" => c.theme = v.parse().unwrap_or(0).min(2),
                "colore" => c.accent = read_accent(v),
                "sfondo_colorato" => c.tinted = v == "1",
                "riservati" => c.private = v == "1",
                "taglio_veloce" => c.fast_cut = v.parse().unwrap_or(0).min(1),
                "strumenti" => tools = v.to_string(),
                "sezioni" => names = Some(v.to_string()),
                "unisci_righe" => c.join_lines = v == "1",
                "finestra" => c.place = v.split(',').filter_map(|x| x.parse().ok()).collect::<Vec<i32>>().try_into().ok(),
                _ if k.starts_with("tasto_") => if let Some(x) = Combo::load(v) { c.keys.push((k[6..].to_string(), x)) },
                "yt_audio" => c.yt_audio = v.parse().unwrap_or(0).min(TEXT),
                "yt_qualita" => c.yt_quality = v.parse().unwrap_or(1).min(3),
                "yt_cartella" if !v.is_empty() => c.yt_folder = Some(v.into()),
                "colori" => c.colors = v.split(',').filter_map(|h| u32::from_str_radix(h, 16).ok()).take(12).collect(),
                "controllo" => c.checked = v.parse().unwrap_or(0),
                "controllo_automatico" => c.auto_check = v != "0",
                "versione_nuova" => c.found = v.to_string(),
                "resta_portatile" => c.stay_portable = v == "1",
                "minuti" => c.minutes = v == "1",
                "resti_tolti" => c.swept = v.to_string(),
                "avviso_tray" => c.told_tray = v == "1",
                _ => {}
            }
        }
        c.order = read_order(&tools, names.as_deref());
        c
    }
    pub fn reset_tools(&mut self) { self.order = read_order("", None); }
    /// Nessuno ha ancora toccato niente?
    fn untouched(&self) -> bool { write_order(&self.order) == write_order(&read_order("", None)) }
    /// Nasconde o mostra uno strumento. Almeno uno resta sempre.
    pub fn flip_tool(&mut self, page: usize) -> bool {
        let last = self.order.0.iter().filter(|t| t.on).count() == 1;
        let Some(t) = self.order.0.iter_mut().find(|t| t.page == page && !(t.on && last)) else { return false };
        t.on ^= true;
        true
    }
    pub fn save(&self) {
        let cols: Vec<String> = self.colors.iter().map(|c| format!("{c:06X}")).collect();
        let f = self.yt_folder.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        let mut t = format!("tema={}\ncolore={:06X}\nsfondo_colorato={}\nunisci_righe={}\nyt_audio={}\nyt_qualita={}\nyt_cartella={f}\ncolori={}\navviso_tray={}\n", self.theme, self.accent, self.tinted as u8, self.join_lines as u8, self.yt_audio, self.yt_quality, cols.join(","), self.told_tray as u8);
        let (tools, names) = write_order(&self.order);
        t += &format!("riservati={}\ntaglio_veloce={}\nstrumenti={tools}\nsezioni={names}\n", self.private as u8, self.fast_cut);
        if let Some(p) = self.place { t += &format!("finestra={}\n", p.map(|x| x.to_string()).join(",")); }
        t += &format!("controllo={}\ncontrollo_automatico={}\nversione_nuova={}\nresta_portatile={}\nminuti={}\nresti_tolti={}\n", self.checked, self.auto_check as u8, self.found, self.stay_portable as u8, self.minutes as u8, self.swept);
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
    /// Cosa si vede, e da quando: la schermata intera, e la sola parte sotto a titolo e schede
    pub scene: Scene,
    pub shown: Instant,
    pub part: Instant,
    /// Da dove arriva quello che entra: di lato e in altezza
    pub slide: (f32, f32),
    /// L'avviso nella Home che si sta aprendo o chiudendo: 1 il link copiato, 2 l'installazione
    pub notice: u8,
    /// Strumenti e sezioni com'erano nell'ultimo fotogramma
    pub order_was: Order,
    /// Sta sfumando tutta la finestra, barra compresa: è cambiato il tema
    pub whole: bool,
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
    /// Il codice dell'ultima condivisione, se si è spenta da sola
    pub code: Option<String>,
    pub outbox: Vec<PathBuf>,
    /// Quello che è arrivato resta in elenco anche a condivisione spenta
    pub arrived: Vec<phone::Item>,
    /// Gli ultimi file fatti, il più nuovo in cima
    pub recent: Vec<Recent>,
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
    pub startup: crate::startup::Shared,
    /// 0 gli accesi, 1 gli spenti
    pub startup_tab: usize,
    pub upgrades: crate::winget::Shared,
    /// Il video che si sta guardando per scegliere il pezzo
    pub yt: Option<Box<crate::ytview::View>>,
    /// Il bottone principale prende tutta la riga
    pub wide: f32,
    pub send_to: bool,
    /// Gira da un file qualsiasi, e su questo PC non è installato
    pub loose: bool,
    /// Tutto quello che il programma tiene sul PC, per le Impostazioni
    pub places: Vec<places::Place>,
    pub born: Instant,
    pub icon: windows::Win32::UI::WindowsAndMessaging::HICON,
    /// Misura e colore del logo già pronto
    pub icon_as: (i32, Color),
    pub tint: Tint,
    pub script: script::Shared,
    /// Ingrandimento scelto in Windows: 1 al 100%. Quello del disegno (`ui.s`) cresce anche con la finestra
    pub dpi: f32,
    /// Strumento che si sta spostando, e quando se n'è posato uno l'ultima volta
    pub carry: Option<Carry>,
    pub landed: Instant,
    /// La Home fa scegliere quali strumenti vedere
    pub tidy: bool,
    /// Dove sono disegnati strumenti e titoli, per il menu del tasto destro
    pub spots: Vec<(Thing, R)>,
    /// Quello col menu aperto resta acceso
    pub marked: Option<Thing>,
    pub rename: Option<Rename>,
    /// Com'erano strumenti e sezioni prima di Ripristina
    pub before_reset: Option<Order>,
    /// Di quanto è scesa la barra laterale, se le sezioni non ci stanno tutte
    /// I pulsanti in fondo alla barra: i loro riquadri si aprono lì sopra
    pub foot_at: R,
    /// Nome del pulsante sotto il mouse, con il posto e da quando
    pub tip: Option<(String, R, Instant)>,
    /// L'ultimo che si è visto: resta mentre svanisce
    pub tip_was: (String, R),
    /// Simba in giro per la finestra
    pub simba: Option<Box<simba::Show>>,
    /// Clic di fila sul logo, e quando è stato l'ultimo
    pub taps: (u32, Instant),
    /// I pezzi della finestra che Simba può strappare: si contano solo quando sta per arrivare
    pub parts: Vec<simba::Part>,
}

/// Clic di fila sul logo per chiamare Simba.
const CALL: u32 = 7;

/// Quello che si vede, ridotto all'osso: quando cambia, il vecchio sfuma nel nuovo.
#[derive(Clone, PartialEq)]
pub struct Scene {
    page: usize,
    /// Scheda delle Impostazioni, passo della pulizia, disco analizzato, cartella aperta
    tab: (usize, usize, bool, u32),
    /// Tutto il resto che può comparire o sparire dentro una pagina
    rest: u64,
    /// Tema, colore e sfondo
    look: (bool, Color, Color),
}

impl Scene { pub fn none() -> Scene { Scene { page: usize::MAX, tab: Default::default(), rest: 0, look: (false, 0, 0) } } }

/// La tavolozza: aperta o no, il punto scelto, e il colore scritto nella casella del codice.
#[derive(Default)]
pub struct Tint { open: bool, hsv: (f32, f32, f32), said: Option<Color> }

pub fn script_edit() -> u32 { id("yt-testo", 0) }
fn tint_edit() -> u32 { id("tinta-codice", 0) }

pub fn rename_edit() -> u32 { id("sezione", 0) }

pub const SIDE: f32 = 212.0;
/// Quanto spazio prende la tavolozza aperta
const PALETTE: f32 = 182.0;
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

/// Una cartella vale per i file che contiene (solo il primo livello) e che gli strumenti sanno trattare.
pub fn expand(list: Vec<PathBuf>) -> Vec<PathBuf> { open_up(list, |p| media::kind(p).is_some() || win::ext(p) == "pdf") }

/// Al telefono va bene qualsiasi file, tranne quelli che Windows tiene nascosti nelle cartelle.
pub fn sendable(list: Vec<PathBuf>) -> Vec<PathBuf> {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN_OR_SYSTEM: u32 = 2 | 4;
    open_up(list, |p| p.metadata().is_ok_and(|m| m.file_attributes() & HIDDEN_OR_SYSTEM == 0))
}

fn open_up(list: Vec<PathBuf>, good: impl Fn(&std::path::Path) -> bool) -> Vec<PathBuf> {
    let mut out = vec![];
    for p in list {
        if p.is_dir() {
            let mut v: Vec<PathBuf> = std::fs::read_dir(&p).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.is_file() && good(p)).collect()).unwrap_or_default();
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
        let all = if self.page == PHONE { sendable(v.clone()) } else { expand(v.clone()) };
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
                PHONE => self.share(sendable(v)),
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
        self.ui.icon(tool, cx - 17.0, cy - 17.0, 34.0, th.on_acc);
        self.ui.text(r(z.x + 20.0, cy + 74.0, z.w - 40.0, 32.0), &say, 21.0, 600, mix(bg, th.text, k), Align::Center);
        // Cosa si ha in mano
        let w = (self.ui.width(&what, 14.0, 400).ceil() + 58.0).min(z.w - 60.0);
        let p = r(cx - w / 2.0, cy + 118.0, w, 36.0);
        self.ui.round(p, 18.0, Some(th.card), Some((th.line, 1.0)));
        self.ui.icon(mark, p.x + 15.0, p.y + 10.0, 16.0, th.muted);
        self.ui.text(r(p.x + 39.0, p.y, p.w - 54.0, p.h), &what, 14.0, 400, mix(th.card, th.text, k), Align::Left);
        self.ui.fade(1.0);
    }

    /// Quello che è arrivato dal telefono, a condivisione accesa o spenta.
    pub fn inbox<T>(&mut self, f: impl FnOnce(&mut Vec<phone::Item>) -> T) -> T {
        match self.srv.clone() { Some(s) => f(&mut s.st().inbox), None => f(&mut self.arrived) }
    }

    /// Le foto che aspettano una scelta.
    pub fn photos(&self) -> Vec<Arc<phone::Photo>> {
        let get = |v: &[phone::Item]| v.iter().filter_map(|i| if let phone::Item::Photo(p) = i { Some(p.clone()) } else { None }).collect();
        match &self.srv { Some(s) => get(&s.st().inbox), None => get(&self.arrived) }
    }

    pub fn share(&mut self, f: Vec<PathBuf>) {
        if let Some(s) = &self.srv { s.add(f); } else { for p in f { if !self.outbox.contains(&p) { self.outbox.push(p); } } }
    }

    /// Le azioni sensate per quello che è arrivato: (titolo, spiegazione, icona, pagina, modalità).
    fn choices(l: &Load) -> Vec<(&'static str, &'static str, &'static [P], usize, usize)> {
        let list = match l {
            Load::Link(u) => return [
                if peek::is_youtube(u) { ("Scarica il video", "MP4 o MP3, anche solo un pezzo", ic::CIRCLE_PLAY, YOUTUBE, 0) } else { ("Prova a scaricarlo", "Funziona con molti siti di video", ic::DOWNLOAD, YOUTUBE, 0) },
                ("Trascrivi il video", "Il testo di quello che dicono", ic::CAPTIONS, YOUTUBE, TEXT),
                ("Crea un codice QR", "Da stampare o far inquadrare", ic::QR_CODE, QR, 0),
                ("Manda al telefono", "Lo apri lì inquadrando un QR", ic::SMARTPHONE, PHONE, 1),
            ].into_iter().filter(|c| c.4 != TEXT || peek::is_youtube(u)).collect(),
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
        if !f.is_empty() || !sendable(list.clone()).is_empty() { v.push(("Manda al telefono", "Lo scarichi inquadrando un QR", ic::SMARTPHONE, PHONE, 0)); }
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
        let start = self.shown;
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

    /// Il colore è cambiato sotto la mano: non è una scena nuova, e non deve sfumare.
    pub fn look_is(&mut self, t: Theme) { self.scene.look = (t.dark, t.acc, t.bg); }

    fn scene(&self) -> Scene {
        let page = if self.ask.is_some() { 999 } else { self.page };
        let mut h = DefaultHasher::new();
        // Com'è messo il lavoro della pagina, non a che punto è
        let job = |h: &mut DefaultHasher, n: usize| { let s = self.jobs[n].state(); (s.running, s.error, !s.running).hash(h); if !s.running { s.text.hash(h); } };
        if page < self.jobs.len() { job(&mut h, page); }
        match page {
            HOME => (self.tidy, self.before_reset.is_some(), self.tidy && self.cfg.untouched()).hash(&mut h),
            YOUTUBE => { (self.yt_cut, self.cfg.yt_audio).hash(&mut h); let p = self.peek.lock().unwrap(); (p.done, &p.url, self.script.lock().unwrap().v.is_empty()).hash(&mut h); }
            CONVERT | COMPRESS | PDF => {
                let f = &self.files[self.slot()];
                (self.pdf_mode, self.pw_mode, self.pw_show, self.mb == 4, f.v.is_empty(), &f.note, self.common_kind(page).map(|k| k as usize), self.undo.is_some()).hash(&mut h);
            }
            COLOR => self.cfg.colors.is_empty().hash(&mut h),
            OCR => self.ocr_ready.hash(&mut h),
            QR => (self.qr_mode, &self.qr_read).hash(&mut h),
            LOCK => (&self.lock_target, self.holders.lock().unwrap().as_ref().map(|v| v.is_empty())).hash(&mut h),
            DISK => (self.disk_view, self.sure, self.quick.lock().unwrap().is_some(), self.drives.len()).hash(&mut h),
            CUT => { let d = self.cut.lock().unwrap(); (&d.file, d.video, self.cfg.fast_cut).hash(&mut h); }
            PHONE => {
                let s = self.srv.as_ref().filter(|s| !s.stopped());
                (s.is_some(), s.is_some_and(|s| s.connected()), self.net, self.nets.len()).hash(&mut h);
                let n = s.map_or((self.outbox.len(), self.arrived.len(), false), |s| { let s = s.st(); (s.files.len(), s.inbox.len(), s.moving.is_some()) });
                (n.0 > 0, n.1 > 0, n.2, self.photos().len().min(2)).hash(&mut h);
            }
            SETTINGS => {
                (self.recording, &self.key_note, self.before_reset.is_some(), self.cfg.untouched(), self.loose).hash(&mut h);
                for p in &self.places { (&p.name, p.there()).hash(&mut h); }
                let n = self.news_now();
                (std::mem::discriminant(&n), if let float::News::Out(v, ..) = &n { v.clone() } else { String::new() }).hash(&mut h);
            }
            _ => {}
        }
        let deep = page == DISK && self.scan.lock().unwrap().is_some();
        let tab = if page == SETTINGS { (self.set_tab, 0, false, 0) } else if page == DISK { (0, self.disk_sub, deep, if deep && self.disk_view == 1 { self.disk_at } else { 0 }) } else { Default::default() };
        Scene { page, tab, rest: h.finish(), look: (self.ui.th.dark, self.ui.th.acc, self.ui.th.bg) }
    }

    /// Si passa da una scena all'altra. Quella di prima è già stata messa da parte e svanisce; la nuova arriva
    /// dalla parte giusta: dal basso se nella barra sta più giù, da destra se si va avanti.
    fn turn(&mut self, to: &Scene) {
        let was = std::mem::replace(&mut self.scene, to.clone());
        let now = Instant::now();
        let place = |p: usize| match p { HOME => -1, SETTINGS => 100, 999 => 200, usize::MAX => -2, p => self.cfg.order.0.iter().position(|t| t.page == p).map_or(50, |i| i as i32) };
        let ms = if was.page != to.page {
            self.slide = (0.0, if place(to.page) < place(was.page) { -12.0 } else { 12.0 });
            (self.shown, self.part) = (now, now);
            170.0
        } else if was.tab != to.tab {
            let up = if (was.tab.0, was.tab.2, was.tab.1) != (to.tab.0, to.tab.2, to.tab.1) { (to.tab.0, to.tab.2, to.tab.1) < (was.tab.0, was.tab.2, was.tab.1) }
                else { self.scan.lock().unwrap().as_ref().is_some_and(|s| s.inside(was.tab.3, to.tab.3)) };
            self.slide = (if up { -20.0 } else { 20.0 }, 0.0);
            self.part = now;
            170.0
        } else if was.look != to.look { 260.0 } else { 150.0 };
        self.ui.melt(ms);
    }

    pub fn frame(&mut self, w: i32, h: i32, input: Input) {
        if self.wild(w, h, input) { return; }
        let called = self.taps.0 >= CALL;
        self.parts.clear();
        // Nella copia che fa a pezzi il logo non deve restare acceso
        if called { self.ui.move_mouse((-1.0, -1.0)); }
        // Se è già cambiato qualcosa, o sta per farlo un clic, quello che si vede adesso va messo da parte
        let scene = self.scene();
        let moved = scene != self.scene;
        let click = input.release || input.key == Key::Activate;
        let look = scene.look != self.scene.look || (self.ui.melting() && self.whole);
        // Per il tema ci ha già pensato chi l'ha cambiato: adesso le caselle hanno già i colori nuovi
        if (moved || click) && !look { self.ui.snap(); }
        self.whole = look;
        if look { self.ui.together(); }
        if moved { self.turn(&scene); }
        let s = self.dpi * zoom(w as f32 / self.dpi, h as f32 / self.dpi);
        if (s - self.ui.s).abs() > 0.001 || self.icon.is_invalid() { self.ui.set_scale(s); }
        // Il logo si rifà solo quando cambia misura o colore
        let icon_as = ((30.0 * s).round() as i32, self.cfg.accent);
        if self.icon_as != icon_as || self.icon.is_invalid() {
            win::free_icon(std::mem::replace(&mut self.icon, win::logo(icon_as.0, icon_as.1)));
            self.icon_as = icon_as;
        }
        self.ui.begin(w, h, input);
        self.spin = false;
        self.spots.clear();
        let tip = self.tip.take();
        let (fw, fh) = (w as f32 / self.ui.s, h as f32 / self.ui.s);
        if self.order_was != self.cfg.order { self.order_was = self.cfg.order.clone(); self.landed = self.ui.now; }
        self.sidebar(fh, tip);
        let cw = (fw - SIDE - 64.0).min(1240.0);
        let c = r(SIDE + (fw - SIDE - cw) / 2.0, 0.0, cw, fh);
        let th = self.ui.th;
        let sheet = self.ask.is_some();
        let t = self.ui.since(self.shown, 0.0, 220.0);
        let u = self.ui.since(self.part, 0.0, 220.0);
        let k = self.ui.anim(id("invito", 0), self.drag.is_some() as u32 as f32, 170.0);
        let cover = k > 0.01;
        self.ui.hold = if t < 1.0 || u < 1.0 || cover || self.whole { Hold::All } else if click || self.ui.melting() { Hold::New } else { Hold::No };
        // Schermata nuova: scorre al suo posto di pochi pixel, mentre quella di prima svanisce
        self.ui.dy = (1.0 - t) * self.slide.1;
        if sheet { self.sheet(c); } else {
            let tool = &tools()[self.page];
            self.ui.text(r(c.x, 24.0, c.w, 34.0), tool.title, 23.0, 600, th.text, Align::Left);
            let sub = if self.page == HOME && self.tidy { "Nella barra si spostano anche i titoli. Tasto destro su un titolo per cambiargli nome." } else { tool.sub };
            self.ui.text(r(c.x, 57.0, c.w, 22.0), sub, 14.0, 400, th.muted, Align::Left);
            let body = r(c.x, 98.0, c.w, fh - 98.0 - 24.0);
            let (tw, sw) = (self.ui.width(tool.title, 23.0, 600), self.ui.width(sub, 14.0, 400));
            self.part(r(c.x - 2.0, 24.0, tw + 6.0, 34.0), 0.0, th.bg, false);
            self.part(r(c.x - 2.0, 58.0, sw + 6.0, 22.0), 0.0, th.bg, false);
            // Le schede stanno accanto al titolo, e con lui restano ferme
            let set = r(c.x, 84.0, c.w.min(900.0), fh - 84.0 - 16.0);
            if self.page == SETTINGS {
                const TABS: [&str; 4] = ["Generali", "Scorciatoie", "Strumenti", "File sul PC"];
                let w = self.ui.choice_width(&TABS);
                if self.ui.choice("set", set.right() - w, 24.0, &TABS, &mut self.set_tab) { self.cmds.push(Cmd::GoTo(SETTINGS)); }
            }
            self.ui.dx = (1.0 - u) * self.slide.0;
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
                AVVIO => self.startup_page(body),
                APPS => self.upgrades_page(body),
                _ => self.settings(set),
            }
        }
        (self.ui.dx, self.ui.dy) = (0.0, 0.0);
        // Il clic ha cambiato la scena a metà disegno: per questo fotogramma resta quella di prima, poi sfuma
        let after = self.scene();
        if after != scene { self.turn(&after); }
        self.ui.dissolve(if self.whole { r(0.0, 0.0, fw, fh) } else { r(SIDE, 0.0, fw - SIDE, fh) });
        if cover {
            self.invitation(r(SIDE, 0.0, fw - SIDE, fh), k);
        }
        self.show_tip();
        self.ui.end();
        if called {
            // Aspetta che la Home sia ferma, ma non per sempre: un lavoro in corso la muove di continuo
            if (self.ui.busy || self.ui.melting()) && self.taps.1.elapsed().as_millis() < 900 { self.ui.busy = true; return; }
            self.taps.0 = 0;
            if self.page == HOME && !sheet && !cover && !self.tidy {
                let seen = self.ui.paper().copy();
                self.simba = simba::Show::new(seen, (w, h), self.ui.s, &self.parts, !self.ui.motion).map(Box::new);
                self.ui.busy = true;
            }
        }
    }

    /// Finché c'è Simba la finestra è sua. false se non c'è, o se deve andarsene perché serve l'app vera.
    fn wild(&mut self, w: i32, h: i32, input: Input) -> bool {
        let Some(mut s) = self.simba.take() else { return false };
        if !s.fits(w, h) || self.page != HOME || self.ask.is_some() || self.drag.is_some() { return false; }
        self.ui.begin(w, h, input);
        self.spin = false;
        if s.frame(&mut self.ui, input) { self.simba = Some(s); } else { self.ui.busy = true; }
        self.ui.end();
        true
    }

    /// Un pezzo per Simba: dal più dietro al più davanti.
    fn part(&mut self, at: R, rad: f32, hole: Color, prey: bool) { if self.taps.0 >= CALL { self.parts.push(simba::Part { at, rad, hole, prey }); } }

    fn home(&mut self, b: R) {
        let th = self.ui.th;
        let start = self.shown;
        let shown: Vec<Slot> = self.cfg.order.0.iter().filter(|t| t.on || self.tidy).copied().collect();
        let rows = shown.len().div_ceil(4).max(1) as f32;
        // Un avviso alla volta: il link appena copiato viene prima
        let offer = self.loose && !self.cfg.stay_portable && self.clip_link.is_none() && !self.tidy;
        let what = if self.clip_link.is_some() { 1 } else { offer as u8 * 2 };
        if what > 0 { self.notice = what; }
        let open = self.ui.anim(id("avviso", 0), (what > 0) as u32 as f32, 190.0);
        let link = 68.0 * open;
        // Il riquadro cede spazio se no le righe di strumenti, con l'avviso aperto, finiscono fuori dalla finestra
        let zh = (b.h - link - 38.0 - rows * 90.0).clamp(130.0, 190.0).max((b.h * 0.38).min(300.0)).min(b.h - link - 50.0 - rows * 66.0).max(116.0);
        let z = r(b.x, b.y, b.w, zh);
        self.ui.round(z, 14.0, Some(th.card), None);
        self.ui.dashed(z, 14.0, mix(th.line, th.muted, 0.5), 2.0, 0.0);
        let m = z.y + z.h / 2.0;
        self.part(z, 14.0, th.bg, false);
        self.ui.text(r(z.x, m - 50.0, z.w, 28.0), "Trascina qui un file, una cartella o un link", 17.0, 600, th.text, Align::Center);
        self.ui.text(r(z.x, m - 22.0, z.w, 22.0), "Ti mostro subito cosa ci puoi fare", 14.0, 400, th.muted, Align::Center);
        let cx = z.x + z.w / 2.0;
        if self.ui.primary(id("home", 0), r(cx - 146.0, m + 12.0, 146.0, 40.0), "Scegli file", Some(ic::FOLDER_OPEN), true) { self.cmds.push(Cmd::PickAny); }
        if self.ui.button(id("home", 1), r(cx + 10.0, m + 12.0, 136.0, 40.0), "Incolla", Some(ic::CLIPBOARD_PASTE)) { self.cmds.push(Cmd::PasteAny); }
        self.part(r(cx - 146.0, m + 12.0, 146.0, 40.0), 8.0, th.card, true);
        self.part(r(cx + 10.0, m + 12.0, 136.0, 40.0), 8.0, th.card, false);
        let mut y = z.bottom() + 12.0;
        // Chiudendosi si vede ancora, ma non si preme più
        let mouse = self.ui.mouse();
        if what == 0 { self.ui.move_mouse((-1.0, -1.0)); }
        if self.notice == 1 && open > 0.01 {
            let a = r(b.x, y, b.w, 56.0);
            self.ui.round(a, 10.0, Some(th.acc_soft), None);
            self.ui.icon(ic::LINK, a.x + 18.0, a.y + 18.0, 20.0, th.acc_text);
            self.ui.text(r(a.x + 52.0, a.y, a.w - 230.0, a.h), "Hai copiato un link di YouTube", 14.0, 400, th.text, Align::Left);
            if self.ui.primary(id("home", 2), r(a.right() - 130.0, a.y + 9.0, 92.0, 38.0), "Scarica", None, true) { if let Some(u) = self.clip_link.take() { self.ask = Some(Load::Link(u)); self.cmds.push(Cmd::Do(YOUTUBE, 0)); } }
            if self.ui.icon_button(id("home", 3), r(a.right() - 34.0, a.y + 13.0, 30.0, 30.0), ic::X, true) { self.clip_link = None; }
        } else if self.notice == 2 && open > 0.01 {
            let a = r(b.x, y, b.w, 56.0);
            self.ui.round(a, 10.0, Some(th.acc_soft), None);
            self.ui.icon(ic::DOWNLOAD, a.x + 18.0, a.y + 18.0, 20.0, th.acc_text);
            self.ui.text(r(a.x + 52.0, a.y, a.w - 230.0, a.h), "Installalo: lo trovi nel menu Start, con le tue impostazioni", 14.0, 400, th.text, Align::Left);
            if self.ui.primary(id("home", 4), r(a.right() - 130.0, a.y + 9.0, 92.0, 38.0), "Installa", None, true) { self.cmds.push(Cmd::Install); }
            if self.ui.icon_button(id("home", 5), r(a.right() - 34.0, a.y + 13.0, 30.0, 30.0), ic::X, true) { self.cmds.push(Cmd::NoInstall); }
        }
        self.ui.move_mouse(mouse);
        self.ui.veil(r(b.x - 3.0, y, b.w + 6.0, 56.0), th.bg, (1.0 - open) * 1.6);
        if what > 0 { self.part(r(b.x, y, b.w, 56.0), 10.0, th.bg, false); }
        y += link;
        self.head(b.x, y + 4.0, "Strumenti");
        self.part(r(b.x - 2.0, y + 2.0, 90.0, 24.0), 0.0, th.bg, false);
        let hidden = self.cfg.order.0.iter().filter(|t| !t.on).count();
        let label = match (self.tidy, hidden) { (true, _) => "Fatto".to_string(), (_, 0) => "Personalizza".into(), (_, 1) => "Personalizza (1 nascosto)".into(), (_, n) => format!("Personalizza ({n} nascosti)") };
        let bw = self.ui.width(&label, 14.0, if self.tidy { 600 } else { 400 }).ceil() + 28.0;
        let at = r(b.right() - bw, y - 1.0, bw, 30.0);
        if self.tidy {
            if self.ui.primary(id("tidy", 0), at, &label, None, true) { self.tidy = false; self.before_reset = None; }
            // Ripristina c'è solo se serve, e finché si resta qui si può tornare indietro
            let mut end = at.x;
            let label = if self.before_reset.is_some() { "Annulla" } else { "Ripristina" };
            if self.before_reset.is_some() || !self.cfg.untouched() {
                let w = self.ui.width(label, 14.0, 400).ceil() + 28.0;
                end -= w + 8.0;
                if self.ui.button(id("tidy", 1), r(end, y - 1.0, w, 30.0), label, None) { self.reset_or_back(); }
            }
            self.ui.text(r(b.x + 84.0, y + 4.0, end - b.x - 96.0, 20.0), "Trascina per spostare, clicca per nascondere", 13.0, 400, th.muted, Align::Left);
        } else if self.ui.button(id("tidy", 0), at, &label, None) { self.tidy = true; }
        self.part(at, 8.0, th.bg, false);
        y += 38.0;
        let w = (b.w - 36.0) / 4.0;
        let h = ((b.bottom() - y) / rows - 10.0).clamp(56.0, 120.0);
        let all = tools();
        let slots: Vec<(usize, R)> = shown.iter().enumerate().map(|(k, t)| (t.page, r(b.x + (k % 4) as f32 * (w + 12.0), y + (k / 4) as f32 * (h + 10.0), w, h))).collect();
        for (k, &(_, a)) in slots.iter().enumerate() { self.part(a, 10.0, th.bg, [1, 7, 10].contains(&k)); }
        let held = self.carry_home(&slots);
        let mut flip = None;
        // Quello in mano si disegna per ultimo, sopra gli altri
        for top in [false, true] {
            for (k, &(n, a)) in slots.iter().enumerate().filter(|(_, s)| (held == Some(s.0)) == top) {
                let at = self.in_hand(Thing::Tool(n), false);
                let a = self.glide(id("glide-home", n), a, at);
                let e = self.ui.since(start, 30.0 + k as f32 * 14.0, 180.0);
                let click = self.ui.tile(id("home-t", n), a, all[n].icon, all[n].name, "", e, top);
                if self.tidy {
                    let on = shown[k].on;
                    let off = self.ui.anim(id("spento", n), !on as u32 as f32, 160.0);
                    self.ui.veil(r(a.x, a.y - 2.0, a.w, a.h + 2.0), th.bg, 0.6 * off);
                    self.ui.icon(if on { ic::EYE } else { ic::EYE_OFF }, a.right() - 24.0, a.y + 8.0, 16.0, if on { th.muted } else { th.text });
                }
                if click && held.is_none() { if self.tidy { flip = Some(n); } else { self.cmds.push(Cmd::GoTo(n)); } }
            }
        }
        if flip.is_some_and(|n| self.cfg.flip_tool(n)) { self.cmds.push(Cmd::SaveConfig); }
    }

    /// Rimette tutto come all'inizio; premuto di nuovo, torna com'era.
    fn reset_or_back(&mut self) {
        match self.before_reset.take() {
            Some(o) => self.cfg.order = o,
            None => { self.before_reset = Some(self.cfg.order.clone()); self.cfg.reset_tools(); }
        }
        self.cmds.push(Cmd::SaveConfig);
    }

    /// Il mouse prende qualcosa: diventa uno spostamento solo se si muove abbastanza. true mentre è in mano.
    fn grab(&mut self, things: &[(Thing, R)], bar: bool) -> bool {
        self.spots.extend(things);
        let m = self.ui.mouse();
        if self.ui.input.press && self.rename.is_none() {
            if let Some((what, a)) = things.iter().find(|s| s.1.has(m)) {
                self.carry = Some(Carry { what: *what, from: m, grip: (m.0 - a.x, m.1 - a.y), bar, on: false, before: Default::default() });
            }
        }
        let Some(c) = self.carry.as_mut().filter(|c| c.bar == bar) else { return false };
        if !c.on && (m.0 - c.from.0).hypot(m.1 - c.from.1) > 6.0 && m.0 >= 0.0 {
            c.on = true;
            c.before = self.cfg.order.clone();
            self.before_reset = None;
        }
        c.on
    }

    /// Il mouse ha lasciato: quello che era in mano resta dov'è arrivato.
    fn let_down(&mut self, bar: bool) {
        if !self.ui.input.release || self.carry.as_ref().is_none_or(|c| c.bar != bar) { return; }
        if self.carry.take().is_some_and(|c| c.on) { self.cmds.push(Cmd::SaveConfig); self.landed = self.ui.now; }
    }

    /// Spostare uno strumento nella Home: gli altri gli fanno posto. Ritorna quello in mano.
    fn carry_home(&mut self, slots: &[(usize, R)]) -> Option<usize> {
        let things: Vec<(Thing, R)> = slots.iter().map(|s| (Thing::Tool(s.0), s.1)).collect();
        let mut held = None;
        if self.grab(&things, false) {
            if let Some(Carry { what: Thing::Tool(n), .. }) = self.carry { held = Some(n); }
            let m = self.ui.mouse();
            if let (Some(n), Some((to, _))) = (held, slots.iter().find(|s| Some(s.0) != held && s.1.has(m))) { move_tool(&mut self.cfg.order.0, n, *to); }
        }
        self.let_down(false);
        held
    }

    /// Esc mentre si sposta: torna tutto com'era. false se non si stava spostando niente.
    pub fn put_back(&mut self) -> bool {
        let Some(c) = self.carry.take_if(|c| c.on) else { return false };
        self.cfg.order = c.before;
        self.landed = Instant::now();
        self.ui.let_go();
        true
    }

    /// Angolo di quello che si ha in mano, se è proprio `t`. Nella barra conta solo l'altezza.
    fn in_hand(&self, t: Thing, bar: bool) -> Option<(f32, f32)> {
        let m = self.ui.mouse();
        self.carry.as_ref().filter(|c| c.on && c.what == t && c.bar == bar).map(|c| (m.0 - c.grip.0, m.1 - c.grip.1))
    }

    /// Dove disegnare qualcosa che può spostarsi: in mano sta in `at`, altrimenti scivola al suo posto `a`.
    fn glide(&mut self, i: u32, a: R, at: Option<(f32, f32)>) -> R {
        let (ix, iy) = (i, i ^ 0x2222_0000);
        // Fuori dagli spostamenti il posto è quello e basta: la finestra ridimensionata non deve ondeggiare
        let still = !self.carry.as_ref().is_some_and(|c| c.on) && (self.ui.now - self.landed).as_millis() > 400;
        if at.is_some() || still {
            let (x, y) = at.unwrap_or((a.x, a.y));
            self.ui.set_anim(ix, x);
            self.ui.set_anim(iy, y);
            return r(x, y, a.w, a.h);
        }
        r(self.ui.anim(ix, a.x, 130.0), self.ui.anim(iy, a.y, 130.0), a.w, a.h)
    }

    /// Le sezioni da mostrare. Una con dentro solo strumenti nascosti non si vede; una vuota sì, o non ci si potrebbe mettere niente.
    fn blocks(&self) -> Vec<Block> {
        let (t, s) = &self.cfg.order;
        // Mentre si sposta non sparisce niente: la sezione da cui viene lo strumento deve poterlo riavere
        let before = self.carry.as_ref().filter(|c| c.on).map(|c| &c.before);
        s.iter().enumerate().filter_map(|(g, s)| {
            let tools: Vec<usize> = t.iter().filter(|t| t.on && t.group == g).map(|t| t.page).collect();
            let was = before.is_some_and(|b| b.1.iter().position(|o| o.key == s.key).is_some_and(|o| b.0.iter().any(|t| t.on && t.group == o)));
            (!tools.is_empty() || was || t.iter().all(|t| t.group != g)).then(|| Block { g, key: s.key, name: s.name.clone(), tools })
        }).collect()
    }

    /// Quello che si ha in mano nella barra prende il posto più vicino. `top`: dove comincia l'elenco; `size`: riga, titolo, stacco.
    fn settle(&mut self, blocks: &[Block], top: f32, size: (f32, f32, f32)) -> bool {
        let (step, title, gap) = size;
        let Some(what) = self.carry.as_ref().map(|c| c.what) else { return false };
        let Some((_, y)) = self.in_hand(what, true) else { return false };
        let tall = |n: usize| gap + title + n.max(1) as f32 * step;
        match what {
            Thing::Tool(n) => {
                // Ogni posto possibile, come se lo strumento non fosse ancora da nessuna parte
                let (mut at, mut best) = (top, (f32::MAX, 0, 0));
                for b in blocks {
                    let others = b.tools.iter().filter(|t| **t != n).count();
                    for i in 0..=others {
                        let d = (at + gap + title + i as f32 * step - y).abs();
                        if d < best.0 { best = (d, b.g, i); }
                    }
                    at += tall(others);
                }
                let now = blocks.iter().find_map(|b| b.tools.iter().position(|t| *t == n).map(|i| (b.g, i)));
                if now == Some((best.1, best.2)) { return false; }
                place_tool(&mut self.cfg.order.0, n, best.1, best.2);
            }
            Thing::Section(key) => {
                let Some(k) = blocks.iter().position(|b| b.key == key) else { return false };
                // Si scambia con la vicina quando ne supera la metà
                let start = |k: usize| top + blocks[..k].iter().map(|b| tall(b.tools.len())).sum::<f32>();
                let (y, mine) = (y - gap, tall(blocks[k].tools.len()));
                let to = if k > 0 && y < start(k - 1) + tall(blocks[k - 1].tools.len()) / 2.0 { k - 1 }
                    else if k + 1 < blocks.len() && y + mine > start(k + 1) + tall(blocks[k + 1].tools.len()) / 2.0 { k + 1 } else { return false };
                move_section(&mut self.cfg.order, blocks[k].g, blocks[to].g);
            }
        }
        // Un passo alla volta: se il mouse è andato lontano si continua al prossimo fotogramma
        self.ui.busy = true;
        true
    }

    /// Tasto destro su un titolo, "Nuova sezione": nasce vuota lì sotto, col nome da scrivere.
    pub fn new_section(&mut self, key: usize) {
        let Some(g) = self.cfg.order.1.iter().position(|s| s.key == key) else { return };
        if self.full() { return; }
        let key = add_section(&mut self.cfg.order, g, "Nuova sezione");
        self.rename = Some(Rename { key, new: true, ready: false });
        self.before_reset = None;
    }

    pub fn full(&self) -> bool { self.cfg.order.1.len() >= MOST }

    pub fn remove_section(&mut self, key: usize) {
        if let Some(g) = self.cfg.order.1.iter().position(|s| s.key == key) { drop_section(&mut self.cfg.order, g); self.before_reset = None; self.landed = Instant::now(); }
    }

    pub fn section_name(&self, key: usize) -> String { self.cfg.order.1.iter().find(|s| s.key == key).map(|s| s.name.clone()).unwrap_or_default() }

    /// Fine della scrittura del nome. None: si è cambiata idea.
    pub fn renamed(&mut self, name: Option<&str>) {
        let Some(n) = self.rename.take() else { return };
        match name.map(clean) {
            Some(t) => if let Some(s) = self.cfg.order.1.iter_mut().find(|s| s.key == n.key && !t.is_empty()) { s.name = t; self.before_reset = None; },
            None if n.new => self.remove_section(n.key),
            None => {}
        }
        self.cfg.save();
    }

    fn sidebar(&mut self, h: f32, tip: Option<(String, R, Instant)>) {
        // In cima il logo, che è anche il pulsante della Home
        const LOGO: R = R { x: 10.0, y: 10.0, w: SIDE - 20.0, h: 46.0 };
        // In fondo i quattro pulsanti con la sola icona
        const FOOT: f32 = 42.0;
        const FOOTERS: [usize; 4] = [SETTINGS, 101, 102, 103];
        const BAR: &str = "barra";
        let th = self.ui.th;
        self.ui.fill(r(0.0, 0.0, SIDE, h), th.side);
        let all = tools();
        let mut blocks = self.blocks();
        // Ogni titolo sta vicino alle sue voci e lontano da quelle sopra. Righe, titoli e stacchi crescono insieme
        // con la finestra, a pixel interi: mezzi pixel qua e là farebbero sembrare una sezione più stretta di un'altra
        let rows = |b: &[Block]| b.iter().map(|b| b.tools.len().max(1)).sum::<usize>() as f32;
        let (n, g, s) = (rows(&blocks), blocks.len() as f32, self.ui.s);
        let (tight, wide) = ((30.0, 20.0, 18.0), (34.0, 22.0, 24.0));
        let need = |(row, title, gap): (f32, f32, f32)| n * row + g * (title + gap) + gap + 6.0;
        let k = ((h - LOGO.bottom() - FOOT - need(tight)) / (need(wide) - need(tight))).clamp(-1.0, 1.0);
        let size = |a: f32, b: f32| ((a + (b - a) * k) * s).floor() / s;
        let (step, title, gap) = (size(tight.0, wide.0), size(tight.1, wide.1), size(tight.2, wide.2));
        // Tante sezioni in una finestra piccola: l'elenco scorre, logo e pulsanti restano
        let zone = r(0.0, LOGO.bottom(), SIDE, h - LOGO.bottom() - FOOT - gap - 6.0);
        let height = |b: &[Block]| { let t = rows(b) * step + b.len() as f32 * (title + gap); if t < zone.h + 1.0 { zone.h } else { t } };
        let total = height(&blocks);
        let off = self.ui.scroll(BAR, zone, total, step, false);
        let layout = |blocks: &[Block]| {
            let (mut y, mut slots, mut heads) = (zone.y - off, vec![], vec![]);
            for b in blocks {
                heads.push(r(10.0, y + gap - 3.0, SIDE - 20.0, title + 2.0));
                y += gap + title;
                slots.push((0..b.tools.len().max(1)).map(|i| r(10.0, y + i as f32 * step, SIDE - 20.0, step - 2.0)).collect::<Vec<_>>());
                y += slots.last().unwrap().len() as f32 * step;
            }
            (heads, slots)
        };
        let (mut heads, mut slots) = layout(&blocks);
        // Si prende solo quello che si vede
        let seen = |a: R| { let (t, b) = (a.y.max(zone.y), a.bottom().min(zone.bottom())); r(a.x, t, a.w, (b - t).max(0.0)) };
        let mut things: Vec<(Thing, R)> = vec![];
        for (b, (hd, sl)) in blocks.iter().zip(heads.iter().zip(&slots)) {
            things.push((Thing::Section(b.key), seen(*hd)));
            things.extend(b.tools.iter().zip(sl).map(|(n, a)| (Thing::Tool(*n), seen(*a))));
        }
        let held = self.grab(&things, true).then(|| self.carry.as_ref().map(|c| c.what)).flatten();
        if held.is_some() {
            let y = self.ui.mouse().1;
            if total > zone.h { if y < zone.y + 26.0 { self.ui.scroll_by(BAR, -7.0); } else if y > zone.bottom() - 26.0 { self.ui.scroll_by(BAR, 7.0); } }
            // Un titolo si prende dal suo riquadro, che comincia un po' più su della scritta
            if self.settle(&blocks, zone.y - off, (step, title, gap)) { blocks = self.blocks(); (heads, slots) = layout(&blocks); }
        }
        self.let_down(true);

        // Dove si disegna ogni cosa. Chi è dentro la sezione in mano si muove con lei
        let mut tiles: Vec<(usize, R, bool)> = vec![];
        let mut titles: Vec<(usize, R, bool)> = vec![];
        let mut lifted = None;
        for (k, b) in blocks.iter().enumerate() {
            let home = heads[k];
            let hand = self.in_hand(Thing::Section(b.key), true);
            let a = self.glide(id("glide-h", b.key), home, hand.map(|p| (home.x, p.1)));
            titles.push((k, a, hand.is_some()));
            if hand.is_some() { lifted = Some(r(6.0, a.y - 3.0, SIDE - 12.0, slots[k].last().unwrap().bottom() - home.y + 8.0)); }
            for (i, &n) in b.tools.iter().enumerate() {
                let q = slots[k][i];
                let at = hand.map(|p| (q.x, q.y + p.1 - home.y)).or_else(|| self.in_hand(Thing::Tool(n), true).map(|p| (q.x, p.1)));
                tiles.push((n, self.glide(id("glide-bar", n), q, at), at.is_some()));
            }
        }
        // I pulsanti in fondo, incolonnati con le icone sopra
        // Chi torna visibile sfuma dentro
        for t in self.cfg.order.0.iter().filter(|t| tiles.iter().all(|x| x.0 != t.page)) { self.ui.set_anim(id("c'è", t.page), 0.0); }
        let foot = |n: usize| r(10.0 + n as f32 * 50.0, h - FOOT, 42.0, 32.0);
        let sheet = self.ask.is_some();
        let free = held.is_none();

        // Ogni voce si accende e si spegne al suo posto: il grigio del mouse diventa il colore della scelta. Un
        // evidenziatore che scorre passerebbe sopra a titoli e voci che non c'entrano, e quella premuta resterebbe
        // spenta finché non arriva
        let touch = |me: &mut App, n: usize, a: R, up: bool| {
            let i = id("nav", n);
            let (over, _, click) = me.ui.hit(i, a);
            let on = me.page == n && !sheet;
            let hv = me.ui.hover(i, (over && free) || me.marked == Some(Thing::Tool(n)));
            let v = me.ui.anim(i ^ 0x44, on as u32 as f32, if on { 90.0 } else { 160.0 });
            // Sotto il logo un grigio: sul rosso il coltellino si perderebbe
            let soft = if n == HOME { th.hover } else { th.acc_soft };
            if hv.max(v) > 0.01 && !up { me.ui.round(a, 8.0, Some(mix(mix(th.side, th.hover, hv), soft, v)), None); }
            (hv, v, over && free, click && free)
        };
        let mut warm = vec![];
        for &(n, a, up) in &tiles {
            let t = touch(self, n, a, up);
            if t.3 { self.cmds.push(Cmd::GoTo(n)); }
            warm.push(t);
        }

        // Quello in mano si disegna per ultimo, sopra gli altri
        for top in [false, true] {
            if let Some(a) = lifted.filter(|_| top) { self.ui.round(a, 10.0, Some(mix(th.side, th.hover, 0.75)), Some((th.acc_text, 1.0))); }
            for &(k, a, up) in titles.iter().filter(|t| t.2 == top) {
                let b = &blocks[k];
                let me = Thing::Section(b.key);
                if self.rename.as_ref().is_some_and(|n| n.key == b.key) { self.name_box(r(10.0, a.y - 4.0, SIDE - 20.0, 28.0)); }
                else {
                    let over = up || self.marked == Some(me) || (free && self.ui.under(seen(a)));
                    let hv = self.ui.hover(id("titolo", b.key), over);
                    self.ui.text(r(22.0, a.y + 3.0, SIDE - 40.0, a.h - 4.0), &b.name, 12.0, 600, mix(th.muted, th.text, hv), Align::Left);
                }
                if b.tools.is_empty() {
                    let q = slots[k][0];
                    let q = r(q.x + 12.0, q.y + a.y - heads[k].y, q.w - 24.0, q.h);
                    self.ui.dashed(q, 7.0, mix(th.side, th.muted, 0.45), 1.0, 0.0);
                    self.ui.text(q, "Trascina qui", 12.0, 400, th.muted, Align::Center);
                }
            }
            for (&(n, a, up), &(hv, v, ..)) in tiles.iter().zip(&warm).filter(|t| t.0 .2 == top) {
                let i = id("nav", n);
                let on = self.page == n && !sheet;
                if up && lifted.is_none() { self.ui.round(a, 8.0, Some(if on { th.acc_soft } else { th.hover }), Some((th.acc_text, 1.0))); }
                let here = self.ui.anim(id("c'è", n), 1.0, 220.0);
                self.ui.icon(all[n].icon, a.x + 12.0, a.y + (a.h - 18.0) / 2.0, 18.0, mix(th.side, mix(th.muted, th.acc_text, v), here));
                self.ui.text(r(a.x + 42.0, a.y, a.w - 64.0, a.h), all[n].name, 14.0, 400, mix(th.side, mix(mix(th.text, th.muted, 0.3), th.text, v.max(hv)), here), Align::Left);
                let on = self.jobs[n].running() || (n == PHONE && self.srv.is_some());
                self.dot(i, a.right() - 14.0, a.y + a.h / 2.0, on);
                self.ui.outline(i, a, 8.0);
            }
        }
        self.ui.scrolled(BAR, zone, total);
        self.ui.fill(r(22.0, h - FOOT - ((gap + 6.0) / 2.0).round(), SIDE - 44.0, 1.0), th.line);

        // Logo e nome incolonnati con le icone e le scritte sotto
        let (_, v, _, home) = touch(self, HOME, LOGO, false);
        let keys: Vec<_> = FOOTERS.iter().enumerate().map(|(k, &n)| touch(self, n, foot(k), false)).collect();
        self.ui.app_icon(LOGO.x + 6.0, LOGO.y + 8.0, 30.0, self.icon);
        self.ui.text(r(LOGO.x + 42.0, LOGO.y + 4.0, LOGO.w - 50.0, 21.0), if crate::ident::BETA { "Multi-Tool β" } else { "Multi-Tool" }, 15.0, 600, th.text, Align::Left);
        self.ui.text(r(LOGO.x + 42.0, LOGO.y + 24.0, LOGO.w - 50.0, 17.0), all[HOME].name, 12.0, 400, mix(th.muted, th.acc_text, v), Align::Left);
        self.ui.outline(id("nav", HOME), LOGO, 8.0);
        if home {
            self.cmds.push(Cmd::GoTo(HOME));
            self.taps = (if self.taps.1.elapsed().as_millis() < 600 { self.taps.0 + 1 } else { 1 }, self.ui.now);
        }
        for &(k, a, _) in &titles { let w = self.ui.width(&blocks[k].name, 12.0, 600); self.part(r(20.0, a.y + 3.0, w + 6.0, a.h - 4.0), 0.0, th.side, false); }
        for (k, &(n, a, _)) in tiles.iter().enumerate() {
            if a.bottom() < zone.bottom() { let w = self.ui.width(all[n].name, 14.0, 400); self.part(r(a.x + 8.0, a.y, w + 42.0, a.h), 0.0, th.side, k % 6 == 2); }
        }
        self.part(LOGO, 8.0, th.side, false);
        for k in 0..FOOTERS.len() { let a = foot(k); self.part(r(a.x + 8.0, a.y + 3.0, 28.0, 26.0), 0.0, th.side, false); }

        let look = self.news_now();
        let out = match &look { float::News::Out(v, ..) => Some(v.clone()), _ => None };
        let turning = matches!(look, float::News::Asking | float::News::Busy(..));
        let icons = [ic::SETTINGS, if th.dark { ic::MOON } else { ic::SUN }, ic::REFRESH_CW, ic::HISTORY];
        let names = ["Impostazioni".to_string(), "Tema e colore".into(), out.as_ref().map_or("Aggiornamenti".into(), |v| format!("È uscita la {v}")), "Ultimi file".into()];
        for (k, ((hv, v, over, _), name)) in keys.iter().zip(names).enumerate() {
            let a = foot(k);
            let i = id("nav", FOOTERS[k]);
            let c = mix(mix(th.muted, th.text, *hv), th.acc_text, *v);
            let (x, y) = (a.x + 12.0, a.y + 7.0);
            if k == 2 && turning { let t = self.ui.clock(self.born); self.ui.icon_turned(icons[k], x, y, 18.0, th.acc_text, t * 0.9); } else { self.ui.icon(icons[k], x, y, 18.0, c); }
            let on = (k == 0 && self.jobs[SETTINGS].running()) || (k == 2 && out.is_some());
            self.dot(i, a.x + 32.0, a.y + 8.0, on);
            self.ui.outline(i, a, 8.0);
            if (*over || (self.ui.show_focus && self.ui.focus == i)) && !float::is_open() && self.marked.is_none() {
                // Passando da un pulsante all'altro il nome cambia subito, senza aspettare di nuovo
                let from = tip.as_ref().map_or(self.ui.now, |t| t.2);
                self.tip = Some((name, a, from));
            }
        }
        self.foot_at = foot(0);
        if keys[0].3 { self.cmds.push(Cmd::GoTo(SETTINGS)); }
        if keys[1].3 { self.cmds.push(Cmd::ShowLook); }
        if keys[2].3 { self.cmds.push(Cmd::ShowNews); }
        if keys[3].3 { self.cmds.push(Cmd::ShowFiles); }
    }

    /// Il pallino di "qui c'è qualcosa": cresce quando serve e si richiude.
    fn dot(&mut self, i: u32, x: f32, y: f32, on: bool) {
        let q = 4.0 * self.ui.anim(i ^ 0x8800_0000, on as u32 as f32, 200.0);
        let c = self.ui.th.acc_text;
        if q > 0.3 { self.ui.round(r(x - q, y - q, 2.0 * q, 2.0 * q), q, Some(c), None); }
    }

    /// La casella col nome di una sezione. Invio o un clic altrove lo tengono, Esc no.
    fn name_box(&mut self, a: R) {
        let i = rename_edit();
        let t = self.ui.edit(i, a, "", false);
        let m = self.ui.mouse();
        let on = self.ui.focus == i;
        let Some(n) = &mut self.rename else { return };
        // Vale da quando la casella ha avuto il cursore: prima è solo appena nata
        if (n.ready && !on) || (self.ui.input.press && !a.has(m)) { self.renamed(Some(&t)); } else { n.ready |= on; }
    }

    /// Il nome di un pulsante con la sola icona, sopra di lui.
    fn show_tip(&mut self) {
        let ready = self.tip.as_ref().is_some_and(|t| (self.ui.now - t.2).as_millis() >= 260);
        if ready { self.tip_was = self.tip.as_ref().map(|t| (t.0.clone(), t.1)).unwrap_or_default(); } else if self.tip.is_some() { self.ui.busy = true; }
        let k = self.ui.anim(id("nome", 0), ready as u32 as f32, 110.0);
        if k < 0.02 { return; }
        let (t, a) = self.tip_was.clone();
        let th = self.ui.th;
        let w = self.ui.width(&t, 13.0, 400).ceil() + 22.0;
        let q = r((a.x + a.w / 2.0 - w / 2.0).max(10.0), a.y - 34.0 + (1.0 - k) * 4.0, w, 28.0);
        self.ui.fade(k);
        self.ui.round(q, 7.0, Some(th.card), Some((mix(th.line, th.muted, 0.25), 1.0)));
        self.ui.fade(1.0);
        if k > 0.35 { self.ui.text(q, &t, 13.0, 400, mix(th.card, th.text, k), Align::Center); }
    }

    /// Gli ultimi file che ci sono ancora, per il loro riquadro. Il numero è il posto in `recent`.
    pub fn recent_rows(&self, now: u64) -> Vec<float::Row> {
        let all = tools();
        self.recent.iter().enumerate().filter_map(|(n, x)| {
            let left = x.files.iter().filter(|f| f.exists()).collect::<Vec<_>>();
            let first = *left.first()?;
            let icon = if left.len() > 1 { ic::FILE_STACK } else { match media::kind(first) { Some(Kind::Video) => ic::FILM, Some(Kind::Audio) => ic::MUSIC, Some(Kind::Image) => ic::IMAGE, None => ic::FILE } };
            let sub = format!("{}, {}", all[x.page].name, crate::recent::ago(now.saturating_sub(x.when)));
            Some(float::Row { n: n as u32, icon, name: win::file_name(first), sub: match left.len() { 1 => sub, 2 => format!("E un altro. {sub}"), k => format!("E altri {}. {sub}", k - 1) } })
        }).collect()
    }

    /// A che punto sono gli aggiornamenti, per il pulsante, il suo riquadro e le Impostazioni.
    pub fn news_now(&self) -> float::News {
        use float::News::*;
        let n = self.news.lock().unwrap().clone();
        let st = self.jobs[UPDATE].state();
        if st.running { return Busy(st.text, st.progress); }
        // Scaricata un attimo fa: `ready` e l'installazione arrivano col prossimo messaggio
        if !st.error && !st.files.is_empty() { return Busy(format!("Installo la {}...", st.text), 1.0); }
        if self.ready.is_some() { return Ready(if self.srv.is_some() { "Pronta: si installa appena spegni la condivisione col telefono" } else if !self.photos().is_empty() { "Pronta: si installa appena salvi o togli le foto arrivate dal telefono" } else { "Pronta: si installa appena finisce il lavoro in corso" }); }
        // Se le novità di una versione si sanno già si vedono subito, e la risposta le cambia solo se ne è uscita un'altra.
        // Di quella vista nei giorni scorsi si ricorda solo il numero
        if n.asking && n.next.as_ref().is_none_or(|r| r.size == 0) { return Asking; }
        if let Some(v) = n.next { return Out(v.version, v.size, v.notes, st.error.then_some(st.text)); }
        if st.error { return Failed(st.text); }
        match n.ok { None => Unknown, Some(true) => Latest, Some(false) => Silent }
    }

    /// Titoletto sopra un controllo.
    pub(crate) fn head(&mut self, x: f32, y: f32, t: &str) { let c = self.ui.th.text; self.ui.text(r(x, y, 300.0, 20.0), t, 14.0, 600, c, Align::Left); }

    /// Bottone largo quanto serve. Ritorna (cliccato, dove finisce).
    pub(crate) fn btn(&mut self, i: u32, x: f32, y: f32, h: f32, t: &str, icon: Option<&'static [P]>) -> (bool, f32) {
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
        let bw = if self.wide > 0.0 { self.wide } else { self.ui.width(label, 14.0, 600).ceil() + 64.0 };
        let go = !label.is_empty() && self.ui.primary(id("go", self.page), r(a.x, a.y, bw, 42.0), label, Some(icon), enabled);
        // La spunta si disegna quando arriva l'esito
        let e = self.ui.appear(id("esito", self.page), !st.text.is_empty(), 420.0);
        if st.text.is_empty() { return go; }
        let c = r(a.x, a.y + 54.0, a.w, 90.0);
        let (ic_, col) = if st.error { (ic::TRIANGLE_ALERT, th.err) } else if st.text == job::CANCELLED { (ic::X, th.muted) } else { (ic::CHECK, th.ok) };
        if let Some(f) = st.files.first().cloned() {
            self.ui.card(c);
            self.ui.icon_drawn(ic_, c.x + 14.0, c.y + 13.0, 18.0, col, e);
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
            self.ui.icon_drawn(ic_, c.x, c.y + 4.0, 18.0, col, e);
            self.ui.para(r(c.x + 27.0, c.y + 3.0, c.w - 27.0, 80.0), &st.text, 14.0, th.text);
        }
        go
    }

    fn youtube(&mut self, b: R) {
        if self.yt.is_some() { return self.viewer(b); }
        let th = self.ui.th;
        let text = self.cfg.yt_audio == TEXT;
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
                let (t, sub) = if p.title.is_empty() { ("Non riesco a leggere il titolo", "Il video potrebbe essere privato, ma puoi provare a scaricarlo") } else { (p.title.as_str(), p.author.as_str()) };
                self.ui.text(r(a.right() + 16.0, y + 8.0, b.right() - a.right() - 16.0, 24.0), t, 15.0, 600, th.text, Align::Left);
                self.ui.text(r(a.right() + 16.0, y + 33.0, b.right() - a.right() - 16.0, 22.0), sub, 13.0, 400, th.muted, Align::Left);
            } else { self.ui.text(r(a.right() + 16.0, y, 300.0, 64.0), "Guardo che video è...", 14.0, 400, th.muted, Align::Left); }
        } else {
            let t = if links.len() > 1 { format!("{} link: li faccio uno dopo l'altro.", links.len()) } else if text && !job::has_captions() { "La prima volta scarico anche i programmi che servono, circa 70 MB. Poi restano sul PC e parte subito.".to_string() } else if !text && !job::has_youtube() { "La prima volta scarico anche i programmi che servono, circa 160 MB. Poi restano sul PC e parte subito.".to_string() } else if text { "Prendo i sottotitoli scritti dall'autore. Se non ci sono, quelli automatici di YouTube ripuliti.".to_string() } else { "Va bene anche il link di una playlist, o di molti altri siti di video.".to_string() };
            self.ui.para(r(b.x, y + 4.0, b.w, 44.0), &t, 13.0, th.muted);
        }
        let mut ch = false;
        let y = b.y + 164.0;
        self.head(b.x, y, "Formato");
        let f = ["Video MP4", "Audio MP3", "Trascrizione"];
        if self.ui.choice("yt-fmt", b.x, y + 24.0, &f, &mut self.cfg.yt_audio) { ch = true; self.cmds.push(Cmd::ClearYt); }
        if self.cfg.yt_audio == 0 {
            let x = b.x + self.ui.choice_width(&f) + 28.0;
            self.head(x, y, "Qualità");
            ch |= self.ui.choice("yt-q", x, y + 24.0, &["Massima", "1080p", "720p", "480p"], &mut self.cfg.yt_quality);
        }
        if ch { self.cmds.push(Cmd::SaveConfig); }
        if text { let n = links.len(); return self.transcript(b, url, n); }
        let y = b.y + 234.0;
        let on = self.yt_cut;
        if self.ui.switch(id("cut", 0), b.x, y + 6.0, on) { self.yt_cut = !on; }
        self.ui.text(r(b.x + 54.0, y, 150.0, 36.0), "Solo un pezzo", 14.0, 400, th.text, Align::Left);
        if on {
            self.ui.text(r(b.x + 176.0, y, 24.0, 36.0), "da", 14.0, 400, th.muted, Align::Left);
            self.ui.edit(id("yt-from", 0), r(b.x + 200.0, y, 80.0, 36.0), "0:00", false);
            self.ui.text(r(b.x + 292.0, y, 20.0, 36.0), "a", 14.0, 400, th.muted, Align::Left);
            self.ui.edit(id("yt-to", 0), r(b.x + 310.0, y, 80.0, 36.0), "1:30", false);
            // Con un video solo il pezzo si può anche scegliere a occhio, o a orecchio
            if links.len() == 1 && peek::is_youtube(links[0]) && !self.jobs[YOUTUBE].running() {
                let audio = self.cfg.yt_audio == 1;
                let label = if audio { "Scegli sull'onda" } else { "Scegli guardando" };
                if self.ui.button(id("cut-look", 0), r(b.x + 404.0, y, 160.0, 36.0), label, None) { self.cmds.push(if audio { Cmd::YtWave(links[0].to_string()) } else { Cmd::YtWatch(links[0].to_string()) }); }
            } else {
                self.ui.text(r(b.x + 404.0, y, b.w - 404.0, 36.0), "Vuoto: dall'inizio o fino alla fine", 13.0, 400, th.muted, Align::Left);
            }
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

    /// Sotto al formato, quando si vuole il testo del video invece del video.
    fn transcript(&mut self, b: R, url: String, n: usize) {
        let th = self.ui.th;
        // A destra del formato, dove per i video c'è la qualità
        let on = self.cfg.minutes;
        let x = b.right() - 150.0;
        if self.ui.switch(id("yt-min", 0), x, b.y + 194.0, on) { self.cfg.minutes = !on; self.cmds.push(Cmd::Minutes); }
        self.ui.text(r(x + 54.0, b.y + 188.0, 96.0, 36.0), "Segna i minuti", 14.0, 400, th.text, Align::Left);
        let y = b.y + 238.0;
        let st = self.jobs[YOUTUBE].state();
        if st.running { self.action(r(b.x, y, b.w, 60.0), "", ic::CAPTIONS, false); } else {
            let label = if n > 1 { format!("Trascrivi {n} video") } else { "Trascrivi il video".to_string() };
            let w = self.ui.width(&label, 14.0, 600).ceil() + 64.0;
            if self.ui.primary(id("yt-tr", 0), r(b.x, y, w, 42.0), &label, Some(ic::CAPTIONS), n > 0) { self.cmds.push(Cmd::Youtube(url)); }
            let e = self.ui.appear(id("esito", 100), !st.text.is_empty(), 420.0);
            if !st.text.is_empty() {
                let (icon, c) = if st.error { (ic::TRIANGLE_ALERT, th.err) } else if st.text == job::CANCELLED { (ic::X, th.muted) } else { (ic::CHECK, th.ok) };
                let q = r(b.x + w + 42.0, y, b.w - w - 42.0, 42.0);
                let h = self.ui.para_height(q.w, &st.text, 13.0).min(q.h);
                self.ui.icon_drawn(icon, q.x - 24.0, y + 12.0, 18.0, c, e);
                self.ui.para(r(q.x, y + (42.0 - h) / 2.0, q.w, h), &st.text, 13.0, th.text);
            }
        }
        let (title, lang) = { let s = self.script.lock().unwrap(); match &s.v[..] { [] => return, [one] => (one.title.clone(), one.langs.get(one.at).filter(|_| one.langs.len() > 1).map(|l| l.name())), _ => ("Trascrizioni".into(), None) } };
        let t = self.ui.edit(script_edit(), r(b.x, b.y + 294.0, b.w, b.h - 294.0 - 50.0), "", true);
        let y = b.bottom() - 40.0;
        let (c, x) = self.btn(id("yt-copia", 0), b.x, y, 40.0, "Copia tutto", Some(ic::COPY));
        if c { self.cmds.push(Cmd::Copy(t.clone())); }
        let (c, x) = self.btn(id("yt-salva", 0), x + 10.0, y, 40.0, "Salva", Some(ic::SAVE));
        if c { self.cmds.push(Cmd::SaveText(t)); }
        let mut end = b.right();
        // Solo se c'è da scegliere: quasi tutti i video hanno una lingua sola
        if let Some(l) = lang.filter(|_| !st.running) {
            let t = format!("Lingua: {l}");
            let w = self.ui.width(&t, 14.0, 400).ceil() + 57.0;
            end -= w + 16.0;
            let a = r(b.right() - w, y, w, 40.0);
            if self.ui.button(id("yt-lingua", 0), a, &t, Some(ic::CAPTIONS)) { self.cmds.push(Cmd::Langs(a)); }
        }
        self.ui.text(r(x + 16.0, y, end - x - 16.0, 40.0), &title, 13.0, 400, th.muted, Align::Left);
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
        let keys: Vec<u32> = v.iter().map(|p| id(&p.to_string_lossy(), page)).collect();
        self.ui.rows("files", list, &keys, 38.0, th.card, |ui, i, q| {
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
            self.ui.round(q, 7.0, Some(col), Some((th.line, 1.0)));
            self.ui.halo(i, q, 7.0, th.text, over || f);
            if click { shade = Some(col); }
        }
        if let Some(c) = shade { self.cmds.push(Cmd::Copy(format!("#{c:06X}"))); }
        if !self.cfg.colors.is_empty() { self.head(b.x, b.y + 326.0, "Ultimi colori"); }
        let mut front = None;
        for (n, &c) in self.cfg.colors.iter().enumerate() {
            // Quello appena preso va in testa e gli altri gli fanno posto
            let x = self.ui.anim(id("sw-x", c as usize), n as f32 * 46.0, 170.0);
            let q = r(b.x + x, b.y + 352.0, 38.0, 38.0);
            if (n + 1) as f32 * 46.0 - 8.0 > b.w { break; }
            let i = id("sw", c as usize);
            let (over, _, click) = self.ui.hit(i, q);
            let f = self.ui.show_focus && self.ui.focus == i;
            self.ui.round(q, 8.0, Some(c), Some((th.line, 1.0)));
            self.ui.halo(i, q, 8.0, th.text, over || f);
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
        let keys: Vec<u32> = wins.iter().map(|w| id("finestra", w.hwnd as usize)).collect();
        self.ui.rows("wins", a.inset(6.0, 6.0), &keys, 44.0, th.card, |ui, i, q| {
            let w = &wins[i];
            if w.icon != 0 { ui.app_icon(q.x + 12.0, q.y + 12.0, 20.0, windows::Win32::UI::WindowsAndMessaging::HICON(w.icon as *mut _)); }
            ui.text(r(q.x + 44.0, q.y, q.w - 120.0, q.h), &w.title, 14.0, 400, ui.th.text, Align::Left);
            if ui.switch(id("pin", w.hwnd as usize), q.right() - 56.0, q.y + 10.0, w.top) { set = Some((w.hwnd, !w.top)); }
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
        let keys: Vec<u32> = h.iter().map(|x| id("chi", x.pid as usize)).collect();
        self.ui.rows("holders", a.inset(6.0, 6.0), &keys, 52.0, th.card, |ui, i, q| {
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
                let k = ui.anim(id("scelto", i), on as u32 as f32, 140.0);
                if k > 0.01 { ui.round(q.inset(0.0, 1.0), 6.0, Some(mix(ui.th.card, ui.th.acc_soft, k)), None); }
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
                let h = ui.hover(k, over || (ui.show_focus && ui.focus == k));
                if h > 0.01 { ui.round(q, 6.0, Some(mix(ui.th.card, ui.th.hover, h)), None); }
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
        self.ui.path_text(r(b.x, b.y - 4.0, b.w - 170.0, 34.0), &format!("{name}, {}", cut::whole(secs)), 14.0, th.text);
        if !running && self.ui.button(id("cut-pick", 1), r(b.right() - 116.0, b.y - 4.0, 116.0, 34.0), "Cambia file", None) { self.cmds.push(Cmd::PickCut); }
        if !running && self.ui.icon_button(id("cut-drop", 0), r(b.right() - 154.0, b.y - 4.0, 34.0, 34.0), ic::X, true) { self.cmds.push(Cmd::DropCut); }
        let playing = play::on();
        // Qui e non con un comando: quelli nati ridisegnando la finestra aspettano il prossimo clic
        if !running { if let Some(f) = &d.file { play::prepare(f); } }
        let mut y = b.y + 42.0;
        if d.video {
            let w = (b.w - 16.0) / 2.0;
            let h = (w * 9.0 / 16.0).min(b.h - 400.0).max(110.0);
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
                let t = format!("{} {}", ["Inizio", "Fine"][n], cut::tenths(t));
                let tw = self.ui.width(&t, 13.0, 400) + 16.0;
                self.ui.fill(r(a.x, a.bottom() - 24.0, tw, 24.0), 0x1C1B1E);
                self.ui.text(r(a.x + 8.0, a.bottom() - 24.0, tw, 24.0), &t, 13.0, 400, 0xF3F1F4, Align::Left);
            }
            y += h + 12.0;
        }
        // Striscia dei fotogrammi o onda, con il pezzo scelto
        y += 14.0;
        let a = r(b.x + 22.0, y, b.w - 44.0, if d.video { 48.0 } else { (b.h - 330.0).clamp(80.0, 160.0) });
        self.ui.fill(a, th.card);
        if d.video {
            for (k, i) in d.strip.iter().enumerate() {
                self.ui.image(r(a.x + a.w * k as f32 / cut::N as f32, a.y, a.w / cut::N as f32, a.h), i.w, i.h, &i.px);
            }
        } else if !d.peaks.is_empty() && d.view.1 > 0.0 {
            // Una barretta ogni 2 punti, alta quanto il picco più alto di quel tratto
            let n = (a.w / 2.0) as usize;
            let per = d.view.1 * d.rate / n as f64;
            for k in 0..n {
                let from = ((d.view.0 * d.rate + k as f64 * per) as usize).min(d.peaks.len() - 1);
                let to = ((d.view.0 * d.rate + (k + 1) as f64 * per).ceil() as usize).clamp(from + 1, d.peaks.len());
                let top = d.peaks[from..to].iter().copied().max().unwrap_or(0) as f32 / 255.0;
                let h = (top * (a.h - 10.0)).max(1.0);
                self.ui.fill(r(a.x + k as f32 * 2.0, a.y + (a.h - h) / 2.0, 1.4, h), th.acc_text);
            }
        }
        let mut set = None;
        let (from, to, video) = (d.from, d.to, d.video);
        let mut view = d.view;
        // Dove si è: dove sta suonando, dove si è cliccato, o all'inizio del pezzo
        let pos = if playing { play::at().unwrap_or(d.cursor.unwrap_or(from)) } else { d.cursor.unwrap_or(from) };
        if playing && !self.ui.dragging() { play::follow(&mut view, pos, secs); }
        match self.ui.wave("cut", a, secs, &mut view, from, to, !video, pos) {
            // Tenendo fermo il bordo arriva lo stesso tempo di prima: non è cambiato niente
            Waved::Range(f, t) => if (f, t) != (from, to) { set = Some((f, t)); },
            Waved::Cursor(t) => { d.cursor = Some(t); if playing { d.resume = true; play::stop(); } }
            Waved::None => {}
        }
        d.view = view;
        if playing {
            // Alla fine del pezzo ci si ferma, e ci si resta
            self.spin = true;
            if play::at().is_some_and(|t| t >= play::end() - 0.01) { d.cursor = Some(play::end()); self.cmds.push(Cmd::StopPlay); }
        }
        y += a.h + 6.0;
        self.ruler(r(a.x, y, a.w, 18.0), view);
        y += if view.1 < secs { 36.0 } else { 28.0 };
        let tr = self.transport(b, y, playing || d.resume, pos);
        y += 52.0;
        // Il pezzo scelto: i tempi si possono anche scrivere
        self.ui.text(r(b.x, y, 24.0, 36.0), "Da", 14.0, 400, th.muted, Align::Left);
        let ta = self.ui.edit(id("cut-a", 0), r(b.x + 26.0, y, 88.0, 36.0), "0:00", false);
        self.ui.text(r(b.x + 114.0, y, 24.0, 36.0), "a", 14.0, 400, th.muted, Align::Center);
        let tb = self.ui.edit(id("cut-b", 0), r(b.x + 138.0, y, 88.0, 36.0), "1:30", false);
        // In pausa si resta dove si era
        if tr.play { if playing { d.cursor = play::at().or(d.cursor); } self.cmds.push(if playing { Cmd::StopPlay } else { Cmd::PlayCut }); }
        if tr.skip != 0.0 {
            let c = (pos + tr.skip).clamp(0.0, secs);
            d.cursor = Some(c);
            play::follow(&mut d.view, c, secs);
            if playing { d.resume = true; play::stop(); }
        }
        // Qui e non con un comando, che aspetterebbe il prossimo clic
        if d.resume {
            self.spin = true;
            if !self.ui.dragging() {
                d.resume = false;
                let (f, t) = play::span(d.cursor.unwrap_or(d.from), d.from, d.to, secs);
                let (k, v) = (self.ui.s, self.view);
                let px = |v: f32| (v * k).round() as i32;
                let at = video.then(|| windows::Win32::Foundation::RECT { left: px(v.x), top: px(v.y), right: px(v.right()), bottom: px(v.bottom()) });
                if let Some(p) = &d.file { play::start(p, f, t, at, false); }
            }
        }
        if tr.set_in { set = Some((pos, if d.to <= pos + 0.1 { secs } else { d.to })); }
        if tr.set_out && pos > 0.1 { set = Some((if d.from >= pos - 0.1 { 0.0 } else { d.from }, pos)); }
        // Cambiando un bordo mentre suona ci si ferma: il cursore resta dove si era
        if playing && set.is_some() { d.cursor = Some(pos); }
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
        if before != (d.from, d.to) {
            // Il cursore si muove solo se il bordo lo raggiunge: non resta fuori dal pezzo
            d.cursor = d.cursor.map(|c| c.clamp(d.from, d.to));
            self.jobs[CUT].clear(); if play::on() { self.cmds.push(Cmd::StopPlay); } }
        let want = (cut::time(d.from), cut::time(d.to));
        if set.is_some() || d.shown.0.is_empty() {
            for (i, t, old) in [("cut-a", &want.0, &ta), ("cut-b", &want.1, &tb)] { if t != old { if let Some(h) = self.ui.edit_handle(id(i, 0)) { set_edit_text(h, t); } } }
            d.shown = want;
        }
        self.ui.text(r(b.x + 240.0, y, b.w - 410.0, 36.0), &format!("dura {}", cut::long(d.to - d.from)), 14.0, 600, th.text, Align::Left);
        let label = if d.video { "Guarda il pezzo" } else { "Ascolta il pezzo" };
        if self.ui.button(id("cut-play", 0), r(b.right() - 160.0, y, 160.0, 36.0), label, Some(ic::PLAY)) { d.cursor = None; self.cmds.push(Cmd::PlayCut); }
        y += 2.0;
        let mut wide = b.w;
        if d.video {
            let f = ["Preciso", "Veloce"];
            let w = self.ui.choice_width(&f);
            wide -= w + 12.0;
            if !running && self.ui.choice("cut-how", b.right() - w, y + 49.0, &f, &mut self.cfg.fast_cut) { self.cmds.push(Cmd::SaveConfig); }
        }
        let hint = d.video && self.cfg.fast_cut == 1;
        drop(d);
        if !self.ui.dragging() { cut::preview(&shared); }
        let y = y + 46.0;
        self.wide = wide;
        if self.action(r(b.x, y, b.w, 146.0), "Salva questo pezzo", ic::SCISSORS, true) { self.cmds.push(Cmd::Cut); }
        self.wide = 0.0;
        if hint && self.jobs[CUT].state().text.is_empty() {
            self.ui.text(r(b.x, y + 50.0, b.w, 22.0), "Veloce: istantaneo e senza perdere qualità, ma può iniziare qualche secondo prima.", 13.0, 400, th.muted, Align::Left);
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
        let keys: Vec<u32> = files.iter().map(|p| id(&p.to_string_lossy(), 0)).collect();
        self.ui.rows("ph-files", a.inset(6.0, 6.0), &keys, 36.0, th.card, |ui, i, q| {
            ui.path_text(r(q.x + 10.0, q.y, q.w - 130.0, q.h), &win::file_name(&files[i]), 14.0, ui.th.text);
            ui.text(r(q.right() - 116.0, q.y, 76.0, q.h), &win::size(media::shown_size(&files[i])), 13.0, 400, ui.th.muted, Align::Right);
            if ui.icon_button(id("ph-rm", i), r(q.right() - 34.0, q.y + 4.0, 28.0, 28.0), ic::X, true) { rm = Some(i); }
        });
        if let Some(i) = rm { match &srv { Some(s) => s.remove(i), None => { self.outbox.remove(i); } } }
        self.head(lx, b.y + 180.0, "Testo per il telefono");
        let t = self.ui.edit(id("ph-text", 0), r(lx, b.y + 206.0, lw, 62.0), "Scrivi qui un link o un testo: lo copi dal telefono", true);
        if let Some(s) = &srv { s.set_text(&t.replace("\r\n", "\n")); }
        if !t.is_empty() {
            use phone::Sent::*;
            let (say, c) = match srv.as_ref().map(|s| s.sent()) {
                None => ("Premi Avvia per mandarlo", th.muted),
                Some(Never) => ("Lo vede appena inquadra il codice", th.muted),
                Some(Asleep) => ("Lo vede appena riapre la pagina", th.muted),
                Some(Going) => ("Lo mando...", th.muted),
                Some(There) => ("Arrivato sul telefono", th.ok),
            };
            self.ui.text(r(b.right() - 270.0, b.y + 180.0, 236.0, 20.0), say, 13.0, 400, c, Align::Right);
            if self.ui.icon_button(id("ph-svuota", 0), r(b.right() - 28.0, b.y + 176.0, 28.0, 28.0), ic::X, true) { self.cmds.push(Cmd::ClearPhone); }
        }
        self.head(lx, b.y + 284.0, "Arrivati dal telefono");
        let a = r(lx, b.y + 310.0, lw, b.h - 310.0);
        self.ui.card(a);
        let (inbox, moving) = match &srv { Some(s) => { let s = s.st(); (s.inbox.clone(), s.moving.clone()) } None => (self.arrived.clone(), None) };
        let mut top = a.y + 6.0;
        if let Some((n, d, t)) = &moving {
            self.ui.text(r(a.x + 16.0, top + 2.0, a.w - 32.0, 24.0), &format!("{n}, {:.0}%", *d as f32 * 100.0 / (*t).max(1) as f32), 14.0, 400, th.text, Align::Left);
            self.ui.progress(r(a.x + 16.0, top + 28.0, a.w - 32.0, 5.0), *d as f32 / (*t).max(1) as f32);
            top += 40.0;
        } else if inbox.is_empty() { self.ui.text(a, "Le foto le copi o le salvi tu, il resto va in Download", 14.0, 400, th.muted, Align::Center); }
        let mut act = None;
        let keys: Vec<u32> = inbox.iter().map(|x| match x {
            phone::Item::File(p) => id(&p.to_string_lossy(), 0),
            phone::Item::Photo(p) => id(&p.path.to_string_lossy(), 0),
            phone::Item::Text(t) => id("arrivato", t.as_ptr() as usize),
        }).collect();
        let photos: Vec<_> = inbox.iter().filter_map(|x| if let phone::Item::Photo(p) = x { Some(p.clone()) } else { None }).collect();
        if photos.len() > 1 && self.ui.button(id("ph-tutte", 0), r(b.right() - 112.0, b.y + 278.0, 112.0, 28.0), "Salva tutte", None) { act = Some(Cmd::SavePhotos(photos.clone())); }
        let rh = if photos.is_empty() { 38.0 } else { 52.0 };
        self.ui.rows("ph-in", r(a.x + 6.0, top, a.w - 12.0, a.bottom() - 6.0 - top), &keys, rh, th.card, |ui, i, q| {
            let m = q.y + q.h / 2.0;
            let (t, tools) = match &inbox[i] {
                phone::Item::File(p) => (win::file_name(p), vec![(ic::FOLDER_OPEN, Cmd::Reveal(p.clone())), (ic::COPY, Cmd::CopyFiles(vec![p.clone()]))]),
                phone::Item::Text(t) => {
                    let mut v = vec![(ic::COPY, Cmd::CopyPrivate(t.to_string()))];
                    if win::is_url(t) { v.push((ic::EXTERNAL_LINK, Cmd::OpenUrl(t.to_string()))); }
                    (t.replace('\n', " "), v)
                }
                phone::Item::Photo(p) => {
                    // Un clic sulla foto la apre grande
                    let pic = r(q.x + 6.0, m - 21.0, 42.0, 42.0);
                    let me = id("ph-foto", i);
                    let (over, _, open) = ui.hit(me, pic);
                    if let Some(x) = &p.pic { ui.image(pic, x.w, x.h, &x.px); } else { ui.round(pic, 6.0, Some(th.hover), None); ui.icon(ic::IMAGE, pic.x + 12.0, pic.y + 12.0, 18.0, th.muted); }
                    ui.halo(me, pic, 2.0, th.acc_text, over || (ui.show_focus && ui.focus == me));
                    if open { act = Some(Cmd::OpenFile(p.path.clone())); }
                    let mut x = q.right() - 32.0;
                    if ui.icon_button(id("ph-via", i), r(x, m - 15.0, 30.0, 30.0), ic::X, true) { act = Some(Cmd::DropPhoto(p.clone())); }
                    x -= 68.0;
                    if ui.button(id("ph-salva", i), r(x, m - 16.0, 62.0, 32.0), "Salva", None) { act = Some(Cmd::SavePhotos(vec![p.clone()])); }
                    // Se Windows non sa aprirla non può nemmeno copiarla come immagine
                    if p.pic.is_some() { x -= 70.0; if ui.button(id("ph-copia", i), r(x, m - 16.0, 64.0, 32.0), "Copia", None) { act = Some(Cmd::CopyPhoto(p.clone())); } }
                    return ui.path_text(r(pic.right() + 12.0, q.y, x - pic.right() - 22.0, q.h), &win::file_name(&p.path), 14.0, th.text);
                }
            };
            ui.text(r(q.x + 10.0, q.y, q.w - 20.0 - 32.0 * tools.len() as f32, q.h), &t, 14.0, 400, ui.th.text, Align::Left);
            for (n, (icon, go)) in tools.into_iter().enumerate() {
                if ui.icon_button(id("ph-go", i * 2 + n), r(q.right() - 36.0 - 32.0 * n as f32, m - 15.0, 30.0, 30.0), icon, true) { act = Some(go); }
            }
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
        match self.set_tab { 0 => self.general(b), 1 => self.shortcuts(b), 2 => self.arrange(b), _ => self.on_disk(b) }
    }

    /// Riquadro con un titolo sopra e `n` righe alte `rh` divise da un filo. Ritorna le righe e dove finisce.
    fn group(&mut self, b: R, y: f32, title: &str, n: usize, rh: f32) -> (Vec<R>, f32) { self.group_with(b, y, title, n, rh, 0.0) }

    /// Come `group`, con altro spazio prima dell'ultima riga.
    fn group_with(&mut self, b: R, y: f32, title: &str, n: usize, rh: f32, more: f32) -> (Vec<R>, f32) {
        let th = self.ui.th;
        self.ui.text(r(b.x + 2.0, y, b.w - 4.0, 18.0), title, 13.0, 600, th.muted, Align::Left);
        let a = r(b.x, y + 25.0, b.w, n as f32 * rh + more);
        self.ui.card(a);
        let top = |i: usize| a.y + i as f32 * rh + if i + 1 == n { more } else { 0.0 };
        for i in 1..n { self.ui.fill(r(a.x + 16.0, top(i), a.w - 32.0, 1.0), mix(th.card, th.line, 0.7)); }
        ((0..n).map(|i| r(a.x + 16.0, top(i), a.w - 32.0, rh)).collect(), a.bottom() + 14.0)
    }

    /// Nome e spiegazione a sinistra. `room`: quanto spazio serve al comando a destra.
    fn label(&mut self, q: R, t: &str, sub: &str, room: f32) {
        let th = self.ui.th;
        let (w, m) = (q.w - room - 14.0, q.y + q.h / 2.0);
        self.ui.text(r(q.x, m - 19.0, w, 20.0), t, 14.0, 400, th.text, Align::Left);
        self.ui.text(r(q.x, m, w, 18.0), sub, 12.5, 400, th.muted, Align::Left);
    }

    /// Una riga che si accende e si spegne.
    fn toggle(&mut self, q: R, t: &str, sub: &str, name: &str, on: bool) -> bool {
        self.label(q, t, sub, 42.0);
        self.ui.switch(id(name, 0), q.right() - 42.0, q.y + (q.h - 24.0) / 2.0, on)
    }

    /// Un pulsante in fondo alla riga. Ritorna lo spazio che occupa e se è stato premuto.
    fn at_end(&mut self, q: R, i: u32, t: &str, main: bool) -> (f32, bool) {
        let w = self.ui.width(t, 14.0, if main { 600 } else { 400 }).ceil() + 32.0;
        let a = r(q.right() - w, q.y + (q.h - 34.0) / 2.0, w, 34.0);
        (w, if main { self.ui.primary(i, a, t, None, true) } else { self.ui.button(i, a, t, None) })
    }

    fn general(&mut self, area: R) {
        const RH: f32 = 48.0;
        let more = PALETTE * self.ui.glide(id("tavolozza", 0), self.tint.open as u32 as f32, 220.0).0;
        let total = (8.0 + self.loose as u8 as f32) * RH + 3.0 * (25.0 + 14.0) + 38.0 + 16.0 + more;
        let th = self.ui.th;
        // Quando scorre arriva fino al bordo della finestra
        let area = r(area.x, area.y, area.w, area.h + 16.0);
        let off = self.ui.scroll("generali", area, total, RH, true);
        // Il posto per la barra di scorrimento si apre insieme alla tavolozza, senza spostare tutto di colpo
        let bar = self.ui.glide(id("generali", 1), if total > area.h { 16.0 } else { 0.0 }, 220.0).0;
        let b = r(area.x, area.y - off, area.w - bar, area.h);

        let (q, y) = self.group_with(b, b.y, "Aspetto", 3, RH, more);
        const LOOKS: [&str; 3] = ["Come Windows", "Chiaro", "Scuro"];
        let w = self.ui.choice_width(&LOOKS);
        self.label(q[0], "Tema", "Lo cambi anche dalla barra, in basso", w);
        if self.ui.choice("theme", q[0].right() - w, q[0].y + (RH - 36.0) / 2.0, &LOOKS, &mut self.cfg.theme) { self.cmds.push(Cmd::Theme); }
        let accent = self.cfg.accent;
        let room = (ACCENTS.len() + 1) as f32 * SWATCH;
        let (over, click) = self.ui.swatches(q[1].right() - room + 10.0, q[1].y + (RH - 28.0) / 2.0, accent, self.tint.open);
        match click.map(|n| ACCENTS.get(n)) {
            Some(Some(c)) => if c.1 != accent { self.cfg.accent = c.1; self.cmds.push(Cmd::Theme); },
            Some(None) => { self.tint.open ^= true; self.tint.said = None; }
            None => {}
        }
        self.label(q[1], "Colore", &over.map_or_else(|| color_name(accent), swatch_name), room);
        // Lo spazio crescendo la scopre, e intanto lei si accende. Lo stesso al contrario quando si chiude
        if more > 0.0 {
            let was = self.ui.clip_to(r(q[1].x - 4.0, q[1].bottom(), q[1].w + 8.0, more));
            // La casella del codice è di Windows e non si taglia: finché lo spazio si muove si vede solo il suo disegno
            let hold = self.ui.hold;
            if more < PALETTE { self.ui.hold = Hold::All; }
            self.palette(r(q[1].x, q[1].bottom(), q[1].w, PALETTE - 16.0), area, more / PALETTE);
            self.ui.hold = hold;
            self.ui.set_clip(was);
        }
        let on = self.cfg.tinted;
        if self.toggle(q[2], "Sfondo colorato", "Il colore scelto tinge tutta l'app", "sfondo", on) { self.cfg.tinted = !on; self.cmds.push(Cmd::Theme); }

        let (q, y) = self.group(b, y, "Windows", 3 + self.loose as usize, RH);
        let on = self.autostart;
        if self.toggle(q[0], "Parte con Windows", "Si avvia in silenzio, vicino all'orologio, e non pesa niente", "auto", on) { self.cmds.push(Cmd::Autostart(!on)); }
        let on = self.send_to;
        if self.toggle(q[1], "Menu Invia a", "Tasto destro su un file, Invia a, Multi-Tool", "sendto", on) { self.cmds.push(Cmd::SendTo(!on)); }
        let on = self.cfg.private;
        if self.toggle(q[2], "Appunti riservati", "QR, testi e foto copiati non restano in Win+V", "priv", on) { self.cfg.private = !on; self.cmds.push(Cmd::SaveConfig); }

        if self.loose {
            let (w, click) = self.at_end(q[3], id("install", 0), "Installa", false);
            self.label(q[3], "Installa su questo PC", "Lo trovi nel menu Start e si toglie come ogni altra app", w);
            if click { self.cmds.push(Cmd::Install); }
        }

        let (q, y) = self.group(b, y, "Aggiornamenti", if crate::ident::BETA { 1 } else { 2 }, RH);
        if crate::ident::BETA {
            self.label(q[0], &format!("Versione {} beta", update::MINE), "La beta non si aggiorna da sola e non tocca il Multi-Tool installato", 0.0);
        } else {
            let on = self.cfg.auto_check;
            if self.toggle(q[0], "Controllo automatico", "All'avvio del PC, quando apri la finestra e ogni 3 ore", "autoupd", on) { self.cfg.auto_check = !on; self.cmds.push(Cmd::SaveConfig); }
            self.updates(q[1]);
        }

        let (c, x) = self.btn(id("quit", 0), b.x, y, 38.0, "Chiudi Multi-Tool", Some(ic::LOG_OUT));
        if c { self.cmds.push(Cmd::Quit); }
        self.ui.text(r(x + 16.0, y, b.right() - x - 18.0, 38.0), "Icone Lucide, licenza ISC", 12.5, 400, th.muted, Align::Right);
        self.ui.scrolled("generali", area, total);
    }

    /// Il quadro con forza e luce, la striscia delle tinte e il codice. Il colore cambia in tutta l'app mentre si trascina.
    fn palette(&mut self, q: R, area: R, e: f32) {
        let th = self.ui.th;
        let accent = self.cfg.accent;
        const SIDE: f32 = 150.0;
        let (new, done) = self.ui.tint(r(q.x, q.y, q.w - SIDE - 18.0, q.h), &mut self.tint.hsv, accent);
        if let Some(c) = new.filter(|c| *c != accent) { self.cmds.push(Cmd::Tint(c)); }
        if done { self.cmds.push(Cmd::TintDone); }
        let (h, s, v) = self.tint.hsv;
        let c = hsv(h, s, v);

        let x = q.right() - SIDE;
        self.ui.round(r(x, q.y, SIDE, q.h - 72.0), 8.0, Some(c), Some((th.line, 1.0)));
        self.ui.text(r(x, q.bottom() - 62.0, SIDE, 20.0), "Codice", 13.0, 600, th.muted, Align::Left);
        // La casella è di Windows e non si taglia: fuori dalla zona che scorre non va disegnata
        let code = r(x, q.bottom() - 38.0, SIDE, 36.0);
        if code.y >= area.y && code.bottom() <= area.bottom() {
            let t = self.ui.edit(tint_edit(), code, "#FF66AA", false);
            let c = hsv(self.tint.hsv.0, self.tint.hsv.1, self.tint.hsv.2);
            if self.tint.said != Some(c) && (self.tint.said.is_none() || new.is_some() || parse_color(&t) == self.tint.said) {
                if let Some(h) = self.ui.edit_handle(tint_edit()) { set_edit_text(h, &format!("#{c:06X}")); }
                self.tint.said = Some(c);
            } else if let Some(n) = parse_color(&t).filter(|n| Some(*n) != self.tint.said) {
                self.tint.said = Some(n);
                self.tint.hsv = to_hsv(n);
                self.cmds.push(Cmd::Tint(n));
                self.cmds.push(Cmd::TintDone);
            }
        }
        self.ui.veil(r(q.x - 4.0, q.y, q.w + 8.0, q.h + 6.0), th.card, 1.0 - e);
    }

    /// Dove sono tutti i file del programma, quanto pesano, e quali si possono togliere.
    fn on_disk(&mut self, b: R) {
        let th = self.ui.th;
        const RH: f32 = 52.0;
        const PARTS: [(Group, &str); 3] = [(Group::Program, "Programma"), (Group::Parts, "Componenti scaricati"), (Group::Leftovers, "Si possono togliere")];
        let st = self.jobs[SETTINGS].state();
        let busy = self.srv.is_some() || self.jobs.iter().any(|j| j.running());
        let v = self.places.clone();
        let sum: u64 = v.iter().map(|p| p.size).sum();
        let (t, c) = if st.running { (st.text, th.acc_text) } else if st.error { (st.text, th.err) }
            else { (format!("In tutto {}. I file che crei tu non sono qui: restano dove li salvi.", win::size(sum)), th.muted) };
        let area = self.sheet_area(b, &t, c);
        let groups: Vec<(&str, Vec<&places::Place>)> = PARTS.iter().map(|(g, t)| (*t, v.iter().filter(|p| p.group == *g).collect::<Vec<_>>())).filter(|g| !g.1.is_empty()).collect();
        let total = groups.iter().map(|g| g.1.len() as f32 * RH + 39.0).sum::<f32>() - 14.0;
        let off = self.ui.scroll("posti", area, total, RH, true);
        let c = r(area.x, area.y - off, area.w - if total > area.h { 16.0 } else { 0.0 }, area.h);
        let (mut y, mut n) = (c.y, 0);
        for (title, list) in groups {
            let (rows, end) = self.group(c, y, title, list.len(), RH);
            y = end;
            for (p, q) in list.into_iter().zip(rows) {
                n += 1;
                let (there, m) = (p.there(), q.y + (RH - 32.0) / 2.0);
                let w = q.w - 166.0;
                self.ui.text(r(q.x, q.y + 6.0, w, 21.0), &p.name, 14.0, 400, if there { th.text } else { th.muted }, Align::Left);
                let sub = r(q.x, q.y + 27.0, w, 18.0);
                if there { self.ui.path_text(sub, &p.path.display().to_string(), 12.5, th.muted); } else { self.ui.text(sub, "Non c'è. Si scarica da solo quando serve", 12.5, 400, th.muted, Align::Left); }
                if p.size > 0 { self.ui.text(r(q.right() - 160.0, q.y, 80.0, RH), &win::size(p.size), 13.0, 400, th.text, Align::Right); }
                if there && self.ui.icon_button(id("p-dir", n), r(q.right() - 68.0, m, 32.0, 32.0), ic::FOLDER_OPEN, true) { self.cmds.push(Cmd::Place(p.path.clone())); }
                if p.size > 0 && !p.files.is_empty() && self.ui.icon_button(id("p-via", n), r(q.right() - 32.0, m, 32.0, 32.0), ic::TRASH_2, !busy) { self.cmds.push(Cmd::DropPlaces(p.files.clone())); }
            }
        }
        self.ui.scrolled("posti", area, total);
        let y = b.bottom() - 38.0;
        if st.running { if self.btn(id("p-ferma", 0), b.x, y, 38.0, "Annulla", None).0 { self.jobs[SETTINGS].cancel(); } return; }
        if busy { return; }
        let parts = || v.iter().filter(|p| p.group == Group::Parts);
        let mut x = b.x;
        if parts().any(|p| !p.there()) { let (c, e) = self.btn(id("p-tutti", 0), x, y, 38.0, "Scarica quelli che mancano", Some(ic::DOWNLOAD)); if c { self.cmds.push(Cmd::GetParts); } x = e + 10.0; }
        if parts().any(|p| p.size > 0) && self.btn(id("p-tutti", 1), x, y, 38.0, "Togli tutti i componenti", Some(ic::TRASH_2)).0 { self.cmds.push(Cmd::DropPlaces(parts().flat_map(|p| p.files.clone()).collect())); }
    }

    /// Riga degli aggiornamenti: a che punto siamo, e il pulsante che serve adesso. Le novità stanno nel riquadro della barra.
    fn updates(&mut self, q: R) {
        use float::News::*;
        let version = format!("Versione {}", update::MINE);
        let (name, sub, button, main, cmd) = match self.news_now() {
            Busy(t, v) => {
                if v >= 0.0 { self.ui.progress(r(q.x, q.bottom() - 5.0, q.w - 104.0, 3.0), v); }
                ("Aggiornamento in corso".into(), t, "Annulla", false, Cmd::StopUpdate)
            }
            Ready(t) => ("Aggiornamento pronto".into(), t.trim_start_matches("Pronta: ").to_string(), "Annulla", false, Cmd::StopUpdate),
            Out(v, size, _, err) => (format!("È uscita la {v}"), err.unwrap_or_else(|| if size > 0 { format!("Pesa {}. Si chiude e si riapre da sola", win::size(size)) } else { "Si chiude e si riapre da sola".into() }), "Aggiorna", true, Cmd::Update),
            Asking => (version, "Controllo...".into(), "", false, Cmd::CheckUpdate),
            Failed(t) => (version, t, "Riprova", false, Cmd::CheckUpdate),
            Silent => (version, "GitHub non risponde. Controlla la connessione".into(), "Riprova", false, Cmd::CheckUpdate),
            Latest => (version, "È l'ultima".into(), "Controlla", false, Cmd::CheckUpdate),
            Unknown => (version, "Quando ne esce una nuova si accende il pallino nella barra".into(), "Controlla", false, Cmd::CheckUpdate),
        };
        let mut room = 0.0;
        if !button.is_empty() {
            let (w, click) = self.at_end(q, id("upd", main as usize), button, main);
            room = w;
            if click { self.cmds.push(cmd); }
        }
        self.label(q, &name, &sub, room);
    }

    /// Le due schede con un elenco: una riga in alto, le sezioni che scorrono, Ripristina in basso.
    fn sheet_area(&mut self, b: R, note: &str, c: Color) -> R {
        self.ui.text(r(b.x + 2.0, b.y - 4.0, b.w - 4.0, 22.0), note, 13.0, 400, c, Align::Left);
        r(b.x, b.y + 28.0, b.w, b.h - 28.0 - 52.0)
    }

    /// Ordine e visibilità degli strumenti nella barra laterale.
    fn arrange(&mut self, b: R) {
        let th = self.ui.th;
        const RH: f32 = 42.0;
        let area = self.sheet_area(b, "Si spostano anche trascinandoli nella barra. Quelli spenti si aprono con le scorciatoie.", th.muted);
        let all = tools();
        let (t, s) = self.cfg.order.clone();
        let rows: Vec<Vec<usize>> = (0..s.len()).map(|g| (0..t.len()).filter(|&i| t[i].group == g).collect()).collect();
        let total = rows.iter().map(|v| v.len().max(1) as f32 * RH + 39.0).sum::<f32>() - 14.0;
        let off = self.ui.scroll("strumenti", area, total, RH, true);
        let c = r(area.x, area.y - off, area.w - if total > area.h { 16.0 } else { 0.0 }, area.h);
        let (mut y, mut step, mut flip) = (c.y, None, None);
        for (g, v) in rows.iter().enumerate() {
            let (q, end) = self.group(c, y, &s[g].name, v.len().max(1), RH);
            y = end;
            if v.is_empty() { self.ui.text(q[0], "Vuota: trascinaci uno strumento nella barra", 13.0, 400, th.muted, Align::Left); }
            for (&i, q) in v.iter().zip(q) {
                let Slot { page: n, on, .. } = t[i];
                let ui = &mut self.ui;
                ui.icon(all[n].icon, q.x, q.y + (RH - 18.0) / 2.0, 18.0, if on { th.acc_text } else { th.muted });
                ui.text(r(q.x + 32.0, q.y, q.w - 170.0, q.h), all[n].name, 14.0, 400, if on { th.text } else { th.muted }, Align::Left);
                let m = q.y + (RH - 32.0) / 2.0;
                if ui.icon_button(id("t-up", n), r(q.right() - 126.0, m, 32.0, 32.0), ic::ARROW_UP, i > 0 || g > 0) { step = Some((i, false)); }
                if ui.icon_button(id("t-dn", n), r(q.right() - 92.0, m, 32.0, 32.0), ic::ARROW_DOWN, i + 1 < t.len() || g + 1 < s.len()) { step = Some((i, true)); }
                if ui.switch(id("t-on", n), q.right() - 42.0, q.y + (RH - 24.0) / 2.0, on) { flip = Some(n); }
            }
        }
        self.ui.scrolled("strumenti", area, total);
        if let Some((i, down)) = step { step_tool(&mut self.cfg.order.0, i, down, s.len()); self.before_reset = None; self.cmds.push(Cmd::SaveConfig); }
        if flip.is_some_and(|n| self.cfg.flip_tool(n)) { self.before_reset = None; self.cmds.push(Cmd::SaveConfig); }
        let (label, icon) = if self.before_reset.is_some() { ("Annulla il ripristino", ic::UNDO_2) } else { ("Ripristina ordine e sezioni", ic::ROTATE_CCW) };
        if (self.before_reset.is_some() || !self.cfg.untouched()) && self.btn(id("t-reset", 0), b.x, b.bottom() - 38.0, 38.0, label, Some(icon)).0 { self.reset_or_back(); }
    }

    fn shortcuts(&mut self, b: R) {
        let th = self.ui.th;
        const RH: f32 = 46.0;
        // Le prime fanno qualcosa, le altre aprono una pagina
        const PARTS: [(&str, std::ops::Range<usize>); 2] = [("Azioni", 0..5), ("Apri uno strumento", 5..15)];
        let (t, c) = if !self.key_note.is_empty() { (self.key_note.clone(), th.err) }
            else if self.recording.is_some() { ("Premi la nuova combinazione. Esc per lasciare com'era.".to_string(), th.acc_text) }
            else { ("Clicca una combinazione per cambiarla. Funzionano da qualsiasi programma.".to_string(), th.muted) };
        let area = self.sheet_area(b, &t, c);
        let total = PARTS.iter().map(|p| p.1.len() as f32 * RH + 39.0).sum::<f32>() - 14.0;
        let off = self.ui.scroll("scorciatoie", area, total, RH, true);
        let c = r(area.x, area.y - off, area.w - if total > area.h { 16.0 } else { 0.0 }, area.h);
        let live = { let mut m = keys::mod_names(keys::mods_now()); if !m.is_empty() { m.push("...".into()); } m };
        let mut y = c.y;
        for (title, range) in PARTS {
            let (rows, end) = self.group(c, y, title, range.len(), RH);
            y = end;
            for (i, q) in range.zip(rows) {
                let n = keys::SHOWN[i];
                let h = &self.hotkeys[n];
                let (what, parts, ok) = (h.what, h.combo.parts(), h.ok);
                let ui = &mut self.ui;
                ui.text(r(q.x, q.y, 220.0, q.h), if i < 5 { what } else { what.trim_start_matches("Apri la ").trim_start_matches("Apri ") }, 14.0, 400, th.text, Align::Left);
                let z = r(q.right() - 242.0, q.y + 5.0, 206.0, 36.0);
                let k = id("rec", i);
                let (over, _, click) = ui.hit(k, z);
                let on = self.recording == Some(n);
                let focus = ui.show_focus && ui.focus == k;
                let h = ui.hover(k, over);
                if h > 0.01 { ui.round(z, 8.0, Some(mix(th.card, th.hover, h)), None); }
                let k = ui.anim(k ^ 0x77, (on || focus) as u32 as f32, 140.0);
                if k > 0.01 { ui.round(z, 8.0, Some(mix(th.card, th.acc_soft, k)), Some((mix(th.card, th.acc_text, k), 1.0))); }
                let show = if on { &live } else { &parts };
                if show.is_empty() {
                    ui.text(r(z.x, z.y, z.w - 10.0, z.h), if on { "Premi i tasti" } else { "Nessuna" }, 13.0, 400, if on { th.acc_text } else { th.muted }, Align::Right);
                } else { caps(ui, z.right() - 5.0, z.y + 5.0, show); }
                if !ok && !on { ui.text(r(q.x + 222.0, q.y, z.x - q.x - 226.0, q.h), "Occupata", 13.0, 400, th.err, Align::Left); }
                if click { self.cmds.push(Cmd::Record(n)); }
                if !parts.is_empty() && !on && self.ui.icon_button(id("noc", i), r(q.right() - 30.0, q.y + 8.0, 30.0, 30.0), ic::X, true) { self.cmds.push(Cmd::ClearKey(n)); }
            }
        }
        self.ui.scrolled("scorciatoie", area, total);
        if self.btn(id("keys-reset", 0), b.x, b.bottom() - 38.0, 38.0, "Ripristina quelle iniziali", Some(ic::ROTATE_CCW)).0 { self.cmds.push(Cmd::ResetKeys); }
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

    fn tools_of(o: &Order) -> String { write_order(o).0 }
    fn names_of(o: &Order) -> String { write_order(o).1 }
    const NEW: &str = "0,1,2,11,3|4,5,6,7|13,8,9,14,15";
    const THREE: &str = "File e video|Schermo|Computer";

    #[test]
    fn una_cartella_per_il_telefono() {
        let d = std::env::temp_dir().join(format!("prova-cartella-{}", std::process::id()));
        std::fs::create_dir_all(d.join("dentro")).unwrap();
        for n in ["foto.jpg", "tema.docx", "appunti.pdf"] { std::fs::write(d.join(n), b"x").unwrap(); }
        assert_eq!(expand(vec![d.clone()]).len(), 2);
        assert_eq!(sendable(vec![d.clone()]).iter().map(|p| win::file_name(p)).collect::<Vec<_>>(), ["appunti.pdf", "foto.jpg", "tema.docx"]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn strumenti_salvati() {
        let new = read_order("", None);
        assert_eq!(write_order(&new), (NEW.into(), THREE.into()));
        // Dalla 1.4.1: ordine e strumenti nascosti restano, ognuno nel suo gruppo
        assert_eq!(tools_of(&read_order("9,x1,0,2,11,3,13,4,5,x6,7,8", None)), "x1,0,2,11,3|4,5,x6,7|9,14,15,13,8");
        // Dalla 1.4.3: gruppi scelti a mano, e roba che non esiste
        let v = "9,14,15,0,1,2,11,3|x4,5,6,7|13,8";
        assert_eq!(write_order(&read_order(v, None)), (v.into(), THREE.into()));
        assert_eq!(tools_of(&read_order("99,x,0,0|4||", None)), NEW);
        // Un gruppo svuotato nella 1.4.3 non si vedeva, e non torna
        assert_eq!(write_order(&read_order("0,1,2,11,3,4,5,6,7||13,8,9,14,15", None)), ("0,1,2,11,3,4,5,6,7|13,8,9,14,15".into(), "File e video|Computer".into()));
    }

    #[test]
    fn sezioni_salvate() {
        // Quelle scelte dall'utente restano come sono, anche vuote o una sola
        for (t, n) in [("0,1,2,11,3|4,5,6,7||13,8,9,14,15", "Uno|Due|Vuota|Tre"), ("0,1,2,11,3,4,5,6,7,13,8,x9,14,15", "Tutto")] {
            assert_eq!(write_order(&read_order(t, Some(n))), (t.into(), n.into()));
        }
        // File rovinato: niente si perde
        assert_eq!(write_order(&read_order(NEW, Some("Una"))), ("0,1,2,11,3,4,5,6,7,13,8,9,14,15".into(), "Una".into()));
        assert_eq!(names_of(&read_order(NEW, Some("||"))), THREE);
        // Uno strumento nuovo va accanto al suo vicino, ovunque sia finito
        assert_eq!(tools_of(&read_order("4,5,6,7|13,8,9,0,1,11,3", Some("A|B"))), "4,5,6,7|13,8,9,14,15,0,1,2,11,3");
        assert_eq!(clean("  Le mie|cose\n belle  "), "Le mie cose belle");
        assert_eq!(clean(&"à".repeat(40)).chars().count(), NAME);
    }

    #[test]
    fn strumenti_spostati() {
        let mut t = read_order("", None);
        move_tool(&mut t.0, YOUTUBE, COLOR);
        assert_eq!(tools_of(&t), "1,2,11,3|4,0,5,6,7|13,8,9,14,15");
        move_tool(&mut t.0, DISK, CONVERT);
        assert_eq!(tools_of(&t), "9,1,2,11,3|4,0,5,6,7|13,8,14,15");
        let mut t = read_order("0|4,5,6,7,1,2,11,3|13,8,9,14,15", None);
        step_tool(&mut t.0, 0, true, 3);
        assert_eq!(tools_of(&t), "|0,4,5,6,7,1,2,11,3|13,8,9,14,15");
        step_tool(&mut t.0, 0, false, 3);
        step_tool(&mut t.0, 0, false, 3);
        assert_eq!(tools_of(&t), "0|4,5,6,7,1,2,11,3|13,8,9,14,15");
        // Al posto esatto, contando solo quelli che si vedono
        let mut t = read_order("0,x1,2,11,3|4,5,6,7||13,8,9,14,15", Some("A|B|C|D"));
        place_tool(&mut t.0, COLOR, 0, 1);
        assert_eq!(tools_of(&t), "0,x1,4,2,11,3|5,6,7||13,8,9,14,15");
        place_tool(&mut t.0, COLOR, 2, 0);
        assert_eq!(tools_of(&t), "0,x1,2,11,3|5,6,7|4|13,8,9,14,15");
        place_tool(&mut t.0, COLOR, 3, 9);
        assert_eq!(tools_of(&t), "0,x1,2,11,3|5,6,7||13,8,9,14,15,4");
    }

    #[test]
    fn sezioni_cambiate() {
        let mut t = read_order("", None);
        move_section(&mut t, 0, 2);
        assert_eq!(write_order(&t), ("4,5,6,7|13,8,9,14,15|0,1,2,11,3".into(), "Schermo|Computer|File e video".into()));
        move_section(&mut t, 2, 0);
        assert_eq!(write_order(&t), (NEW.into(), THREE.into()));
        let key = add_section(&mut t, 0, "Mia");
        assert_eq!(write_order(&t), ("0,1,2,11,3||4,5,6,7|13,8,9,14,15".into(), "File e video|Mia|Schermo|Computer".into()));
        assert!(t.1.iter().filter(|s| s.key == key).count() == 1);
        // Gli strumenti di una sezione eliminata passano a quella accanto
        drop_section(&mut t, 2);
        assert_eq!(write_order(&t), ("0,1,2,11,3|4,5,6,7|13,8,9,14,15".into(), "File e video|Mia|Computer".into()));
        drop_section(&mut t, 0);
        assert_eq!(write_order(&t), ("0,1,2,11,3,4,5,6,7|13,8,9,14,15".into(), "Mia|Computer".into()));
        drop_section(&mut t, 1);
        drop_section(&mut t, 0);
        assert_eq!(write_order(&t), ("0,1,2,11,3,4,5,6,7,13,8,9,14,15".into(), "Mia".into()));
    }

    #[test]
    fn colore_salvato() {
        // Chi aveva scelto il blu nella 1.5.2 lo ritrova
        assert_eq!([read_accent("0"), read_accent("1"), read_accent("4")], [0xCF2C31, 0x2563C9, 0xB4530A]);
        assert_eq!([read_accent("D73384"), read_accent("000001"), read_accent("9"), read_accent("")], [0xD73384, 1, 0xCF2C31, 0xCF2C31]);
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
        assert_eq!(c.order.0.iter().filter(|t| t.on).count(), 1);
    }
}
