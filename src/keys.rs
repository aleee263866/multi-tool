//! Scorciatoie da tastiera, tutte personalizzabili.
use crate::win::from_wide;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const SHIFT: u32 = 4;
pub const WIN: u32 = 8;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Combo { pub mods: u32, pub vk: u32 }

pub struct Hotkey { pub what: &'static str, pub id: &'static str, pub combo: Combo, pub ok: bool }

const fn c(k: u8) -> Combo { Combo { mods: CTRL | ALT, vk: k as u32 } }
const NONE: Combo = Combo { mods: 0, vk: 0 };

pub const OPEN: usize = 0;
pub const COLOR: usize = 1;
pub const TEXT: usize = 2;
pub const PIN: usize = 3;
pub const QR: usize = 4;

/// La pagina che una scorciatoia apre, se ne apre una.
pub fn page(n: usize) -> Option<usize> { [None, None, None, None, None, Some(0), Some(1), Some(2), Some(3), Some(7), Some(8), Some(9), Some(12), Some(11), Some(13)].get(n).copied().flatten() }

const ALL: [(&str, &str, Combo); 15] = [
    ("Apri o nascondi Multi-Tool", "apri", c(b'M')),
    ("Prendi un colore", "colore", c(b'C')),
    ("Testo da schermo", "testo", c(b'T')),
    ("Finestra in primo piano", "piano", c(b'P')),
    ("Leggi un QR dallo schermo", "leggi_qr", NONE),
    ("Apri YouTube", "p_youtube", NONE),
    ("Apri Converti", "p_converti", NONE),
    ("Apri Comprimi", "p_comprimi", NONE),
    ("Apri PDF", "p_pdf", NONE),
    ("Apri Codice QR", "p_qr", NONE),
    ("Apri File bloccati", "p_bloccati", NONE),
    ("Apri Pulizia disco", "p_disco", NONE),
    ("Apri la Home", "p_home", NONE),
    ("Apri Taglia", "p_taglia", NONE),
    ("Apri Telefono", "p_telefono", NONE),
];
/// L'ordine in cui si vedono nelle impostazioni
pub const SHOWN: [usize; 15] = [0, 1, 2, 3, 4, 12, 5, 6, 7, 13, 8, 14, 9, 10, 11];

pub fn defaults() -> Vec<Hotkey> { // La beta parte senza: le scorciatoie di sempre restano al Multi-Tool vero
    ALL.iter().map(|&(what, id, combo)| Hotkey { what, id, combo: if crate::ident::BETA { NONE } else { combo }, ok: true }).collect() }

pub fn mods_now() -> u32 {
    let on = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 };
    (if on(VK_CONTROL) { CTRL } else { 0 }) | (if on(VK_MENU) { ALT } else { 0 }) | (if on(VK_SHIFT) { SHIFT } else { 0 }) | (if on(VK_LWIN) || on(VK_RWIN) { WIN } else { 0 })
}

pub fn is_mod(vk: u32) -> bool {
    [VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU, VK_RMENU, VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN].iter().any(|k| k.0 as u32 == vk)
}

pub fn mod_names(m: u32) -> Vec<String> {
    [(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Maiusc"), (WIN, "Win")].iter().filter(|x| m & x.0 != 0).map(|x| x.1.to_string()).collect()
}

fn key_name(vk: u32) -> String {
    match VIRTUAL_KEY(vk as u16) {
        VK_SPACE => "Spazio".into(),
        VK_LEFT => "Sinistra".into(),
        VK_RIGHT => "Destra".into(),
        VK_UP => "Su".into(),
        VK_DOWN => "Giù".into(),
        VK_INSERT => "Ins".into(),
        VK_DELETE => "Canc".into(),
        VK_HOME => "Inizio".into(),
        VK_END => "Fine".into(),
        VK_PRIOR => "Pag su".into(),
        VK_NEXT => "Pag giù".into(),
        VK_RETURN => "Invio".into(),
        VK_TAB => "Tab".into(),
        VK_SNAPSHOT => "Stamp".into(),
        VK_PAUSE => "Pausa".into(),
        _ if (0x30..=0x39).contains(&vk) || (0x41..=0x5A).contains(&vk) => (vk as u8 as char).to_string(),
        _ if (0x70..=0x87).contains(&vk) => format!("F{}", vk - 0x6F),
        _ => unsafe {
            let sc = MapVirtualKeyW(vk, MAPVK_VK_TO_VSC);
            let mut b = [0u16; 40];
            let n = GetKeyNameTextW((sc << 16) as i32, &mut b);
            if n > 0 { from_wide(&b).to_uppercase() } else { format!("Tasto {vk}") }
        },
    }
}

impl Combo {
    pub fn is_set(&self) -> bool { self.vk != 0 }
    pub fn parts(&self) -> Vec<String> {
        if !self.is_set() { return vec![]; }
        let mut v = mod_names(self.mods);
        v.push(key_name(self.vk));
        v
    }
    pub fn label(&self) -> String { self.parts().join("+") }

    /// Perché questa combinazione non va bene, se non va bene.
    pub fn problem(&self) -> Option<String> {
        let function = (0x70..=0x87).contains(&self.vk);
        if self.mods & (CTRL | ALT | WIN) == 0 && !(function && self.mods & SHIFT != 0) {
            return Some("Aggiungi Ctrl, Alt o Win: da solo quel tasto ti serve per scrivere.".into());
        }
        if self.mods == ALT && self.vk == VK_F4.0 as u32 { return Some("Alt+F4 chiude le finestre: meglio lasciarla a Windows.".into()); }
        if self.mods == CTRL && [b'C', b'V', b'X', b'Z', b'A', b'S'].iter().any(|&k| k as u32 == self.vk) {
            return Some(format!("{} serve in tutti i programmi: scegline un'altra.", self.label()));
        }
        // Ctrl+Alt equivale ad AltGr: con alcune lettere scrive simboli come € o @
        if self.mods & (CTRL | ALT) == CTRL | ALT && self.mods & WIN == 0 {
            let mut st = [0u8; 256];
            for k in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] { st[k.0 as usize] = 0x80; }
            if self.mods & SHIFT != 0 { st[VK_SHIFT.0 as usize] = 0x80; }
            let mut b = [0u16; 8];
            let n = unsafe { ToUnicodeEx(self.vk, MapVirtualKeyW(self.vk, MAPVK_VK_TO_VSC), &st, &mut b, 4, Some(GetKeyboardLayout(0))) };
            let ch = from_wide(&b);
            if n > 0 && ch.chars().next().is_some_and(|c| !c.is_control() && !c.is_whitespace() && !c.is_ascii_alphanumeric()) {
                return Some(format!("Sulla tua tastiera {} scrive {}: scegline un'altra.", self.label(), ch.chars().next().unwrap()));
            }
        }
        None
    }

    pub fn save(&self) -> String { format!("{},{}", self.mods, self.vk) }
    pub fn load(s: &str) -> Option<Combo> {
        let (a, b) = s.split_once(',')?;
        let c = Combo { mods: a.parse().ok()?, vk: b.parse().ok()? };
        (c.mods < 16 && c.vk < 256).then_some(c)
    }
}

pub fn register(h: HWND, keys: &mut [Hotkey]) {
    for (n, k) in keys.iter_mut().enumerate() {
        k.ok = !k.combo.is_set() || unsafe { RegisterHotKey(Some(h), n as i32 + 1, HOT_KEY_MODIFIERS(k.combo.mods) | MOD_NOREPEAT, k.combo.vk).is_ok() };
    }
}

pub fn unregister(h: HWND, n: usize) {
    for i in 0..n { unsafe { let _ = UnregisterHotKey(Some(h), i as i32 + 1); } }
}
