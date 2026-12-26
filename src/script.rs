//! Trascrizione di un video: i sottotitoli che YouTube ha già, rimessi in forma di testo da leggere.
use crate::job::{self, Job};
use crate::{peek, win};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Un video trascritto: i capoversi, ognuno col secondo in cui comincia. `langs` sono le lingue in cui si può avere,
/// `at` quella mostrata; `info` è quello che yt-dlp sa del video, per cambiare lingua senza richiedere tutto.
#[derive(Clone, Default)]
pub struct Script { pub title: String, pub parts: Vec<(u32, String)>, pub langs: Vec<Lang>, pub at: usize, id: String, info: Arc<Vec<u8>> }

/// `parts` è vuoto finché non la si sceglie.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Lang { pub code: String, auto: bool, pub original: bool, parts: Vec<(u32, String)> }

impl Lang { pub fn name(&self) -> String { win::language(self.code.trim_end_matches("-orig")) } }

/// `fresh`: è appena arrivato e la pagina non l'ha ancora mostrato.
#[derive(Default)]
pub struct Sheet { pub v: Vec<Script>, pub fresh: bool }
pub type Shared = Arc<Mutex<Sheet>>;

pub const NONE: &str = "Questo video non ha sottotitoli su YouTube, nemmeno automatici. Senza quelli non posso trascriverlo.";

/// Un pezzo di parlato: da quando a quando, in millesimi. `line`: comincia una riga nuova dei sottotitoli.
struct Bit { at: u64, end: u64, text: String, line: bool }

/// Una riga del formato json3 di YouTube, con le sue parole.
#[derive(Default)]
struct Event { at: u64, long: u64, words: Vec<(u64, String)> }

/// Legge il json3 saltando da una virgoletta all'altra: servono solo quattro chiavi. Dentro un testo le virgolette
/// hanno la barra davanti, quindi una chiave non si può confondere con una frase.
fn events(j: &str) -> Vec<Event> {
    let mut v: Vec<Event> = vec![];
    let mut at = 0;
    let value = |from: usize| j[from..].trim_start().strip_prefix(':').map(str::trim_start);
    let number = |from: usize| value(from).and_then(|t| t[..t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len())].parse::<u64>().ok()).unwrap_or(0);
    while let Some(q) = j[at..].find('"') {
        let from = at + q;
        at = from + 1;
        let Some(key) = ["\"tStartMs\"", "\"dDurationMs\"", "\"utf8\"", "\"tOffsetMs\""].into_iter().find(|k| j[from..].starts_with(k)) else { continue };
        let end = from + key.len();
        if key == "\"tStartMs\"" { v.push(Event { at: number(end), ..Default::default() }); continue; }
        let Some(e) = v.last_mut() else { continue };
        match key {
            "\"dDurationMs\"" => e.long = number(end),
            "\"utf8\"" => if let Some(t) = value(end).and_then(|t| t.strip_prefix('"')).and_then(peek::unquote) { e.words.push((0, t)); },
            _ => if let Some(w) = e.words.last_mut() { w.0 = number(end); },
        }
    }
    v
}

/// Via i caratteri che non si vedono e le note che circondano i versi delle canzoni; ogni spazio, a capo compresi, diventa uno solo.
fn plain(t: &str) -> String {
    let t: String = t.chars().filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}' | '\u{feff}' | '♪' | '♫' | '♩' | '♬')).collect();
    t.split_whitespace().filter(|w| !matches!(*w, "[]" | "()")).collect::<Vec<_>>().join(" ")
}

/// "[Musica]", "[Applausi]": rumori segnati da YouTube. "[ __ ]" è una parola coperta, e resta.
fn noise(t: &str) -> bool { t.trim().strip_prefix('[').and_then(|t| t.strip_suffix(']')).is_some_and(|t| t.chars().any(char::is_alphabetic) && t.chars().all(|c| c.is_alphabetic() || c == ' ')) }

fn bits(v: Vec<Event>, auto: bool) -> Vec<Bit> {
    let mut out: Vec<Bit> = vec![];
    let mut last = String::new();
    for e in v {
        if auto {
            let mut line = true;
            for (off, text) in e.words {
                if text.trim().is_empty() || noise(&text) { continue; }
                // La durata delle righe automatiche copre anche quella dopo: conta quando si dice ogni parola
                let at = e.at + off;
                out.push(Bit { at, end: at + 300 + 45 * text.chars().count() as u64, text, line });
                line = false;
            }
        } else {
            let text = plain(&e.words.into_iter().map(|w| w.1).collect::<String>());
            // Certi sottotitoli ripetono la stessa riga per tenerla sullo schermo
            if text.is_empty() || text == last { continue; }
            last.clone_from(&text);
            out.push(Bit { at: e.at, end: e.at + e.long, text, line: true });
        }
    }
    out
}

/// Cinese, giapponese e simili non mettono spazi tra le parole.
fn packed(c: char) -> bool { matches!(c as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF) }

/// Ricuce le righe in capoversi: si va a capo quando cambia chi parla, a una pausa o a fine frase, mai a metà di una parola.
fn paragraphs(v: Vec<Bit>) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = vec![];
    let (mut cur, mut from, mut end) = (String::new(), 0, 0);
    for b in v {
        let (other, text) = match b.text.trim_start().strip_prefix(">>") { Some(t) => (true, t.trim_start_matches('>').to_string()), None => (false, b.text) };
        if text.trim().is_empty() && !other { continue; }
        let long = cur.chars().count();
        let gap = b.at.saturating_sub(end);
        let closed = cur.trim_end().ends_with(['.', '?', '!', '…', '。', '？', '！']);
        // Un pezzo attaccato al precedente, come "l'" e "acqua", non si separa
        let free = b.line || text.starts_with(' ');
        if other || (free && ((long > 160 && gap > if closed { 1500 } else { 5000 }) || (long > 420 && closed) || (long > 700 && gap > 500) || long > 1100)) {
            let t = plain(&cur);
            if !t.is_empty() { out.push((from, t)); }
            cur.clear();
        }
        if cur.is_empty() { from = (b.at / 1000) as u32; }
        else if b.line && !(cur.trim_end().chars().last().is_some_and(packed) && text.trim_start().chars().next().is_some_and(packed)) { cur.push(' '); }
        cur += &text;
        end = b.end;
    }
    let t = plain(&cur);
    if !t.is_empty() { out.push((from, t)); }
    out
}

fn clock(s: u32) -> String { if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }

/// Il testo da mostrare, copiare e salvare. I titoli servono solo se i video sono più di uno.
pub fn text(v: &[Script], minutes: bool) -> String {
    let mut o: Vec<String> = vec![];
    for s in v {
        if v.len() > 1 { o.push(s.title.to_uppercase()); }
        for (at, t) in &s.parts { o.push(if minutes { format!("[{}] {t}", clock(*at)) } else { t.clone() }); }
    }
    o.join("\r\n\r\n")
}

/// La lingua in cui si parla davvero, dall'elenco delle tracce audio in json. Un video doppiato da YouTube ne ha più
/// d'una: yt-dlp dà 10 a quella originale e 5 a quella di partenza. Vuoto se non lo sa.
fn original(formats: &str) -> &str {
    let value = |f: &str, key: &str| f.find(key).map(|i| i + key.len());
    let mut best = (4, "");
    for f in formats.split('}') {
        let Some(lang) = value(f, "\"language\":").and_then(|i| f[i..].trim_start().strip_prefix('"')).and_then(|t| t.split('"').next()) else { continue };
        let rank = value(f, "\"language_preference\":").and_then(|i| f[i..].trim_start().split(|c: char| c != '-' && !c.is_ascii_digit()).next()).and_then(|n| n.parse::<i32>().ok()).unwrap_or(-1);
        if rank > best.0 && !lang.is_empty() { best = (rank, lang); }
    }
    best.1
}

/// La lingua parlata. `guess` è quella del formato scelto da yt-dlp: se il formato non la dice, lui ci mette la prima dei
/// sottotitoli automatici, che può essere il doppiaggio. Perciò contano di più le tracce audio e, se tacciono anche loro,
/// il codice: nel video visto il doppiaggio era "en-US" e il parlato vero un "it" senza paese.
fn spoken<'a>(formats: &'a str, guess: &'a str, auto: &[&'a str]) -> &'a str {
    let sure = original(formats);
    if !sure.is_empty() { return sure; }
    let heard: Vec<&str> = auto.iter().filter_map(|l| l.strip_suffix("-orig")).collect();
    let mut plain = heard.iter().filter(|l| !l.contains('-'));
    match (heard.len() > 1, plain.next(), plain.next()) { (true, Some(l), None) => l, _ => guess }
}

/// Quali sottotitoli prendere: (lingua, sono automatici). Prima quelli scritti dall'autore nella lingua del video,
/// poi quelli automatici, che sono comunque nella lingua in cui si parla. Una traduzione solo se non c'è altro.
fn choose(spoken: &str, own: &[&str], auto: &[&str]) -> Option<(String, bool)> {
    let base = |l: &str| l.split(['-', '_']).next().unwrap_or("").to_lowercase();
    let orig = auto.iter().find(|l| l.ends_with("-orig") && (spoken.is_empty() || base(l) == base(spoken))).or_else(|| auto.iter().find(|l| l.ends_with("-orig")));
    let lang = if !spoken.is_empty() { base(spoken) } else { orig.map(|l| base(l)).unwrap_or_default() };
    let own: Vec<&str> = own.iter().copied().filter(|l| *l != "live_chat").collect();
    let mine = own.iter().find(|l| l.eq_ignore_ascii_case(spoken)).or_else(|| own.iter().find(|l| !lang.is_empty() && base(l) == lang));
    let robot = || orig.or_else(|| auto.iter().find(|l| !lang.is_empty() && base(l) == lang)).or_else(|| auto.first());
    // Un solo sottotitolo scritto a mano e lingua ignota: è quasi certamente quella del video
    let only = own.first().filter(|_| lang.is_empty() && own.len() == 1);
    mine.or(only).map(|l| (l.to_string(), false)).or_else(|| robot().map(|l| (l.to_string(), true)))
        .or_else(|| ["it", "en"].iter().find_map(|w| own.iter().find(|l| base(l) == *w)).or(own.first()).map(|l| (l.to_string(), false)))
}

/// Le lingue da proporre, con quella già scelta per prima: i sottotitoli dell'autore e quelli automatici di ogni voce.
/// Le traduzioni automatiche no: sono più di cento e peggiori.
fn langs(first: &(String, bool), spoken: &str, own: &[&str], auto: &[&str]) -> Vec<Lang> {
    let base = |l: &str| l.split('-').next().unwrap_or("").to_lowercase();
    let mut v = vec![Lang { code: first.0.clone(), auto: first.1, original: !spoken.is_empty() && base(&first.0) == base(spoken), ..Default::default() }];
    let mut rest: Vec<(&str, bool)> = own.iter().filter(|l| **l != "live_chat").map(|l| (*l, false)).chain(auto.iter().filter(|l| l.ends_with("-orig")).map(|l| (*l, true))).collect();
    rest.sort_by_key(|l| match &*base(l.0) { "it" => 0, "en" => 1, _ => 2 });
    for (code, auto) in rest {
        let bare = code.trim_end_matches("-orig");
        if v.len() < 12 && !v.iter().any(|l| l.code.trim_end_matches("-orig") == bare) { v.push(Lang { code: code.into(), auto, ..Default::default() }); }
    }
    v
}

/// Com'è andata, da scrivere accanto al pulsante.
fn said(v: &[Script]) -> String {
    let n: usize = v.iter().flat_map(|s| &s.parts).map(|p| p.1.split_whitespace().count()).sum();
    let hand = v.iter().filter(|s| s.langs.get(s.at).is_some_and(|l| !l.auto)).count();
    let from = if hand == v.len() { "Sottotitoli scritti dall'autore" } else if hand == 0 { "Sottotitoli automatici di YouTube: qualche parola può essere sbagliata" } else { "In parte sottotitoli automatici" };
    format!("{n} parole. {from}.")
}

/// Lo stesso video in un'altra delle sue lingue. Se non va, resta il testo che c'era.
pub fn switch(job: &Job, n: usize, out: Shared) -> job::Res {
    let Some(mut s) = out.lock().unwrap().v.first().cloned().filter(|s| n < s.langs.len()) else { return Err(job::CANCELLED.into()) };
    if s.langs[n].parts.is_empty() {
        job.set(-1.0, "Scarico il testo...");
        let work = job::Work::new(&std::env::temp_dir(), "multi-tool-")?;
        std::fs::write(work.0.join(format!("{}.info.json", s.id)), &*s.info).map_err(|e| e.to_string())?;
        s.langs[n].parts = fetch(job, &work, &s.id, &s.langs[n].code, s.langs[n].auto)?;
    }
    s.parts = s.langs[n].parts.clone();
    s.at = n;
    let v = vec![s];
    let t = said(&v);
    *out.lock().unwrap() = Sheet { v, fresh: true };
    Ok((t, vec![]))
}

pub fn get(job: &Job, urls: Vec<String>, out: Shared) -> job::Res {
    if let Some(u) = urls.iter().find(|u| !peek::is_youtube(u)) { return Err(format!("La trascrizione funziona solo con YouTube, e questo link è di un altro sito: {}", u.chars().take(80).collect::<String>())); }
    job::need_captions(job)?;
    let (v, errors) = job::each_link(job, &urls, |tag, u| one(job, u, tag))?;
    let mut t = if v.is_empty() { String::new() } else { said(&v) };
    if !errors.is_empty() { t = format!("{t} {}", errors.iter().take(2).cloned().collect::<Vec<_>>().join(" ")).trim().to_string(); }
    if v.is_empty() { return Err(t); }
    *out.lock().unwrap() = Sheet { v, fresh: true };
    Ok((t, vec![]))
}

/// I sottotitoli di un video in una lingua. Le informazioni del video sono già in `work`.
fn fetch(job: &Job, work: &job::Work, id: &str, lang: &str, robot: bool) -> Result<Vec<(u32, String)>, String> {
    let mut c = job::tool("yt-dlp.exe");
    base(&mut c, work);
    c.args([if robot { "--write-auto-subs" } else { "--write-subs" }, "--sub-langs", lang, "--sub-format", "json3", "--load-info-json"]).arg(work.0.join(format!("{id}.info.json")));
    let (_, err) = job::run(job, &mut c, |_| {})?;
    let parts = read(&work.0.join(format!("{id}.{lang}.json3")), robot);
    if !parts.is_empty() { return Ok(parts); }
    Err(if err.contains("429") { job::explain("ERROR: 429") } else { "YouTube non mi ha dato il testo di questo video. Riprova tra poco.".into() })
}

fn base(c: &mut std::process::Command, work: &job::Work) {
    c.args(["--ignore-config", "--no-playlist", "--encoding", "utf-8", "--skip-download", "--no-simulate", "--ignore-no-formats-error", "--no-write-playlist-metafiles", "-o", "%(id)s.%(ext)s", "-P"]).arg(&work.0);
}

/// Un link: di solito un video, ma può essere una playlist.
fn one(job: &Job, url: &str, tag: &str) -> Result<Vec<Script>, String> {
    let work = job::Work::new(&std::env::temp_dir(), "multi-tool-")?;
    job.set(-1.0, format!("{tag}Guardo che sottotitoli ha..."));
    let mut c = job::tool("yt-dlp.exe");
    base(&mut c, &work);
    // missing_pot: fa elencare anche le tracce che non si potrebbero scaricare. Qui serve solo sapere che lingua hanno.
    c.args(["--extractor-args", "youtube:formats=missing_pot"]);
    // Le informazioni si salvano: così il secondo passo non deve richiedere tutto a YouTube
    c.args(["--write-info-json", "--print", "@S|%(id)s|%(language|)s|%(subtitles|)l|%(automatic_captions|)l|%(formats.:.{language,language_preference}|)j|%(title)s", "--"]).arg(url);
    let mut found = vec![];
    let (_, err) = job::run(job, &mut c, |l| if let Some(l) = l.strip_prefix("@S|") { let p: Vec<String> = l.splitn(6, '|').map(String::from).collect(); if p.len() == 6 { found.push(p); } })?;
    if found.is_empty() { return Err(job::explain(&err)); }
    let mut v = vec![];
    let mut why = String::new();
    let many = found.len();
    for (i, p) in found.iter().enumerate() {
        job.check()?;
        job.set(-1.0, if many > 1 { format!("{tag}Scarico il testo {} di {many}...", i + 1) } else { format!("{tag}Scarico il testo...") });
        let [id, guess, own, auto, formats, title] = &p[..] else { continue };
        let (own, auto) = (list(own), list(auto));
        let spoken = spoken(formats, guess, &auto);
        let Some(pick) = choose(spoken, &own, &auto) else {
            why = missing(&err);
            continue;
        };
        let parts = match fetch(job, &work, id, &pick.0, pick.1) { Ok(p) => p, Err(e) if e == job::CANCELLED => return Err(e), Err(e) => { why = e; continue; } };
        let mut langs = langs(&pick, spoken, &own, &auto);
        langs[0].parts.clone_from(&parts);
        // Con più video la lingua non si sceglie, e le informazioni di una playlist lunga peserebbero
        let info = if many == 1 && langs.len() > 1 { std::fs::read(work.0.join(format!("{id}.info.json"))).unwrap_or_default() } else { vec![] };
        v.push(Script { title: title.clone(), parts, langs, at: 0, id: id.clone(), info: Arc::new(info) });
    }
    if v.is_empty() { Err(why) } else { Ok(v) }
}

/// Perché non ci sono sottotitoli. Si dice che il video non li ha solo se YouTube l'ha fatto leggere: quando lo tiene
/// chiuso yt-dlp non dà errore, li lascia vuoti e il motivo resta tra gli avvisi.
fn missing(err: &str) -> String {
    let low = err.to_lowercase();
    if low.contains("no video formats found") {
        for sign in ["private video", "not a bot", "confirm your age", "members-only", "join this channel", "unavailable", "not available"] {
            if low.lines().any(|l| l.contains(sign) && !l.contains("requested format")) { return job::explain(&format!("ERROR: {sign}")); }
        }
        return "YouTube non mi ha fatto leggere questo video. Riprova più tardi.".into();
    }
    // Capita che ci siano, ma che YouTube non li dia a un yt-dlp vecchio
    if low.contains("po token") && low.contains("subtitles") { "YouTube adesso non mi dà i sottotitoli di questo video. Riprova più tardi.".into() } else { NONE.into() }
}

/// "it, en" come elenco.
fn list(t: &str) -> Vec<&str> { t.split(',').map(str::trim).filter(|x| !x.is_empty()).collect() }

fn read(f: &Path, auto: bool) -> Vec<(u32, String)> { std::fs::read(f).map(|b| paragraphs(bits(events(&String::from_utf8_lossy(&b)), auto))).unwrap_or_default() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatici() {
        // Com'è fatto davvero: righe che si accavallano, a capo a parte, rumori tra parentesi
        let j = r#"{"wireMagic":"pb3","events":[{"tStartMs":0,"dDurationMs":90000,"id":1,"wpWinPosId":1},
            {"tStartMs":160,"dDurationMs":4000,"wWinId":1,"segs":[{"utf8":"[Musica]"}]},
            {"tStartMs":1000,"dDurationMs":5000,"segs":[{"utf8":"ciao","acAsrConf":0},{"utf8":" a","tOffsetMs":300},{"utf8":" \"tutti\"","tOffsetMs":500}]},
            {"tStartMs":2990,"dDurationMs":2000,"aAppend":1,"segs":[{"utf8":"\n"}]},
            {"tStartMs":3000,"dDurationMs":4000,"segs":[{"utf8":"perch\u00e9"},{"utf8":" [ __ ]","tOffsetMs":200},{"utf8":" oggi","tOffsetMs":400}]},
            {"tStartMs":65000,"dDurationMs":4000,"segs":[{"utf8":">> altra"},{"utf8":" voce","tOffsetMs":400}]}]}"#;
        let v = paragraphs(bits(events(j), true));
        assert_eq!(v, [(1, "ciao a \"tutti\" perché [ __ ] oggi".to_string()), (65, "altra voce".to_string())]);
        let s = [Script { title: "Uno".into(), parts: v, ..Default::default() }];
        assert_eq!(text(&s, false), "ciao a \"tutti\" perché [ __ ] oggi\r\n\r\naltra voce");
        assert!(text(&s, true).starts_with("[0:01] ciao") && text(&s, true).contains("\r\n\r\n[1:05] altra"));
        assert!(text(&[s[0].clone(), s[0].clone()], false).starts_with("UNO\r\n\r\nciao"));
    }

    #[test]
    fn scritti_a_mano() {
        let j = r#"{"events":[{"tStartMs":0,"dDurationMs":2000,"segs":[{"utf8":"Prima riga\nseconda"}]},{"tStartMs":2000,"dDurationMs":2000,"segs":[{"utf8":"Prima riga\nseconda"}]},{"tStartMs":4000,"dDurationMs":1000,"segs":[{"utf8":"e [ride] fine."}]}]}"#;
        assert_eq!(paragraphs(bits(events(j), false)), [(0, "Prima riga seconda e [ride] fine.".to_string())]);
        let song = r#"{ "events" : [ {
            "tStartMs": 0, "dDurationMs": 900, "segs": [ { "utf8": "[♪♪♪]" } ] }, {
            "tStartMs": 1000, "dDurationMs": 900, "segs": [ {
              "utf8": "♪ Prima ♪\n♪ seconda ♪" } ] } ] }"#;
        assert_eq!(paragraphs(bits(events(song), false)), [(1, "Prima seconda".to_string())]);
        assert!(events("").is_empty() && events("<html>\"utf8\"").is_empty());
        assert_eq!(paragraphs(vec![Bit { at: 0, end: 1, text: "你好".into(), line: true }, Bit { at: 1, end: 2, text: "世界".into(), line: true }])[0].1, "你好世界");
    }

    #[test]
    fn capoversi() {
        // Nessun capoverso infinito, nemmeno senza punteggiatura, e nessuna parola persa
        let v: Vec<Bit> = (0..2000).map(|i| Bit { at: i * 300, end: i * 300 + 300, text: format!(" p{i}"), line: i % 8 == 0 }).collect();
        let p = paragraphs(v);
        assert!(p.iter().all(|p| p.1.chars().count() < 1200));
        assert_eq!(p.iter().map(|p| p.1.split(' ').count()).sum::<usize>(), 2000);
        assert_eq!([clock(5), clock(65), clock(3725)], ["0:05", "1:05", "1:02:05"]);
    }

    #[test]
    fn lingua_giusta() {
        let c = |s, o: &[&str], a: &[&str]| choose(s, o, a);
        let some = |l: &str, r| Some((l.to_string(), r));
        assert_eq!(c("it", &["en", "it"], &["it-orig", "it"]), some("it", false));
        assert_eq!(c("en-US", &["en-nP7-2PuUl7o", "it"], &["en-orig", "en"]), some("en-nP7-2PuUl7o", false));
        // Una traduzione non è quello che si dice nel video
        assert_eq!(c("en", &["it"], &["en-orig", "en"]), some("en-orig", true));
        assert_eq!(c("", &["it", "live_chat"], &[]), some("it", false));
        assert_eq!(c("", &["fr", "en"], &["fr-orig", "fr"]), some("fr", false));
        assert_eq!(c("ja", &["fr", "en"], &[]), some("en", false));
        assert_eq!(c("it", &["live_chat"], &[]), None);
        assert_eq!(list("it, en"), ["it", "en"]);
        assert!(list("").is_empty());
    }

    #[test]
    fn doppiato() {
        // Video italiano col doppiaggio automatico inglese: il formato 18 non dice la lingua e yt-dlp gli dà la prima, en-US
        let f = r#"[{}, {"language": "en-US", "language_preference": -1}, {"language": "it", "language_preference": 10}, {"language": "it-desc", "language_preference": -10}, {"language_preference": -1}]"#;
        assert_eq!(original(f), "it");
        let auto = ["en-US-orig", "en-US", "en", "it-orig", "it"];
        assert_eq!(choose(original(f), &[], &auto), Some(("it-orig".into(), true)));
        // Le tracce tacciono: "en-US" è solo la prima della lista
        assert_eq!(spoken(r#"[{"language": "en-US", "language_preference": -1}]"#, "en-US", &auto), "it");
        assert_eq!([spoken("[]", "en", &["en-orig", "en"]), spoken("[]", "de", &["de-orig", "en-orig"]), spoken(f, "en-US", &auto)], ["en", "de", "it"]);
        // Così usciva in inglese
        assert_eq!(choose("en-US", &[], &auto), Some(("en-US-orig".into(), true)));
        assert_eq!(original(r#"[{"language": "en", "language_preference": 5}, {"language": "de", "language_preference": -1}]"#), "en");
        // Una lingua sola: resta quella che dice yt-dlp
        assert_eq!([original(r#"[{"language": "en", "language_preference": -1}, {"language": "en"}]"#), original("[]"), original("")], [""; 3]);
    }

    #[test]
    fn altre_lingue() {
        let show = |v: Vec<Lang>| v.into_iter().map(|l| format!("{}{}{}", l.code, if l.auto { " auto" } else { "" }, if l.original { " originale" } else { "" })).collect::<Vec<_>>();
        let auto = ["en-US-orig", "en-US", "en", "fr", "it-orig", "it"];
        assert_eq!(show(langs(&("it-orig".into(), true), "it", &[], &auto)), ["it-orig auto originale", "en-US-orig auto"]);
        // Quelli dell'autore vincono sugli automatici della stessa lingua, e la chat non è una lingua
        assert_eq!(show(langs(&("en".into(), false), "en", &["en", "de", "live_chat", "it"], &["en-orig", "en", "ja"])), ["en originale", "it", "de"]);
        assert_eq!(langs(&("en-orig".into(), true), "en", &[], &["en-orig", "en", "it"]).len(), 1);
        for (c, n) in [("en-US-orig", "("), ("en-nP7-2PuUl7o", "")] { let t = Lang { code: c.into(), ..Default::default() }.name(); println!("{c}: {t}"); assert!(t.contains(n) && !t.contains("nP7") && t.len() > 3, "{t}"); }
    }

    #[test]
    fn perche_mancano() {
        // Risposta vera di YouTube a un computer che non gli piace
        let e = "WARNING: [youtube] Sign in to confirm you're not a bot. This helps protect our community.\nWARNING: No video formats found!\nWARNING: Requested format is not available\n";
        assert!(missing(e).contains("limitando"));
        assert!(missing("WARNING: [youtube] Private video. Sign in\nWARNING: No video formats found!").contains("privato"));
        assert!(missing("WARNING: No video formats found!\nWARNING: Requested format is not available").contains("Riprova"));
        assert_eq!(missing("WARNING: ffmpeg not found."), NONE);
    }

    /// Con YouTube vero: `cargo test -- --ignored --nocapture dal_vero`. Scarica i componenti, e il link si cambia con MT_LINK.
    #[test]
    #[ignore = "serve YouTube"]
    fn dal_vero() {
        let link = std::env::var("MT_LINK").unwrap_or("https://www.youtube.com/watch?v=dQw4w9WgXcQ".into());
        let out = Shared::default();
        let said = get(&Job::new(0), link.split(' ').map(String::from).collect(), out.clone()).map(|r| r.0);
        let t = text(&out.lock().unwrap().v, true);
        println!("{t}");
        // Un file di sottotitoli automatici già scaricato
        if let Ok(f) = std::env::var("MT_FILE") { println!("{:#?}", read(Path::new(&f), true)); }
        assert!(said.is_ok() && t.split_whitespace().count() > 10, "{said:?}\n{t}");
    }
}
