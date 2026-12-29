//! Le pagine Avvio e Aggiorna app.
use crate::icons as ic;
use crate::pages::{App, Cmd};
use crate::startup::{Impact, Place};
use crate::ui::*;
use crate::winget::{self, Status};
use windows::Win32::UI::WindowsAndMessaging::HICON;

const ROW: f32 = 56.0;

fn count(n: usize, one: &str, many: &str) -> String { if n == 1 { format!("1 {one}") } else { format!("{n} {many}") } }

impl App {
    pub fn startup_page(&mut self, b: R) {
        let th = self.ui.th;
        let shared = self.startup.clone();
        let list = shared.lock().unwrap();
        let Some(list) = list.as_ref() else {
            self.ui.text(r(b.x, b.y, b.w, 24.0), "Guardo cosa parte con Windows...", 14.0, 400, th.muted, Align::Left);
            return;
        };
        let on = list.iter().filter(|e| e.on).count();
        self.head(b.x, b.y, &format!("{}, {} in tutto", count(on, "acceso", "accesi"), list.len()));
        let a = r(b.x, b.y + 28.0, b.w, b.h - 28.0 - 40.0);
        let mut flip = None;
        let mut open = None;
        let mut settings = false;
        self.ui.list("avvio", a, list.len(), ROW, |ui, n, q| {
            let e = &list[n];
            let q = r(q.x, q.y, q.w, ROW - 6.0);
            ui.card(q);
            if e.icon != 0 { ui.app_icon(q.x + 12.0, q.y + 11.0, 28.0, HICON(e.icon as *mut _)); } else { ui.icon(ic::POWER, q.x + 16.0, q.y + 15.0, 20.0, th.muted); }
            let text = if e.on { th.text } else { th.muted };
            let w = q.w - 52.0 - 250.0;
            ui.text(r(q.x + 52.0, q.y + 6.0, w, 20.0), &e.shown, 14.0, 600, text, Align::Left);
            let mut by = match (e.by.is_empty(), e.signed) {
                (true, _) => "Autore sconosciuto".to_string(),
                (false, true) => format!("Di {}", e.by),
                (false, false) => format!("Di {}, non verificato", e.by),
            };
            if e.file.as_ref().is_some_and(|f| !f.is_file()) { by = "Il file non c'è più".into(); }
            if e.place.machine() { by += " · tutto il PC"; }
            ui.text(r(q.x + 52.0, q.y + 26.0, w, 18.0), &by, 12.5, 400, th.muted, Align::Left);
            let (weight, c) = match e.impact {
                Impact::High => ("Pesa molto", th.acc_text),
                Impact::Medium => ("Pesa medio", th.text),
                Impact::Low => ("Pesa poco", th.muted),
                Impact::Unknown => ("Non misurato", th.muted),
            };
            ui.text(r(q.right() - 232.0, q.y, 100.0, q.h), weight, 12.5, 400, c, Align::Right);
            if e.file.as_ref().is_some_and(|f| f.is_file()) && ui.icon_button(id("av-dir", n), r(q.right() - 108.0, q.y + 10.0, 30.0, 30.0), ic::FOLDER_OPEN, true) { open = e.file.clone(); }
            if e.place == Place::Store {
                if ui.icon_button(id("av-set", n), r(q.right() - 52.0, q.y + 10.0, 30.0, 30.0), ic::EXTERNAL_LINK, true) { settings = true; }
            } else if !e.fixed && ui.switch(id("av-on", n), q.right() - 58.0, q.y + 13.0, e.on) { flip = Some((e.place, e.name.clone(), !e.on)); }
        });
        self.ui.text(r(b.x, b.bottom() - 30.0, b.w, 30.0), "Il peso è il lavoro che fanno all'accensione, secondo Windows. Servizi, driver e operazioni pianificate non compaiono.", 12.5, 400, th.muted, Align::Left);
        if let Some((p, n, v)) = flip { self.cmds.push(Cmd::Startup(p, n, v)); }
        if let Some(f) = open { self.cmds.push(Cmd::Reveal(f)); }
        if settings { self.cmds.push(Cmd::StartupSettings); }
    }

    pub fn upgrades_page(&mut self, b: R) {
        let th = self.ui.th;
        let page = self.page;
        let running = self.jobs[page].running();
        let job = self.jobs[page].state();
        let shared = self.upgrades.clone();
        let mut st = shared.lock().unwrap();
        let st = &mut *st;
        if st.missing {
            self.ui.para(r(b.x, b.y, b.w, 60.0), "Su questo PC manca winget, lo strumento di Windows che aggiorna i programmi. Si installa gratis dal Microsoft Store (si chiama \"Programma di installazione app\").", 14.0, th.text);
            if self.ui.button(id("up-get", 0), r(b.x, b.y + 72.0, 200.0, 38.0), "Apri la pagina", Some(ic::EXTERNAL_LINK)) { winget::open_store(); }
            return;
        }
        let Some(list) = st.list.as_mut() else {
            let a = r(b.x, b.y, b.w, 230.0);
            self.ui.card(a);
            self.ui.icon(ic::PACKAGE_CHECK, a.x + a.w / 2.0 - 16.0, a.y + 40.0, 32.0, th.muted);
            let text = if running || job.error { job.text.as_str() } else { "Vedi quali programmi hanno una versione nuova" };
            self.ui.text(r(a.x + 16.0, a.y + 90.0, a.w - 32.0, 26.0), text, 15.0, 600, th.text, Align::Center);
            if running { self.spin = true; }
            else if self.ui.primary(id("up-go", 0), r(a.x + a.w / 2.0 - 110.0, a.y + 140.0, 220.0, 42.0), "Cerca aggiornamenti", Some(ic::SEARCH), true) { self.cmds.push(Cmd::UpgradeSearch); }
            return;
        };
        let chosen = list.iter().filter(|r| r.on && r.status != Status::Done).count();
        let title = if list.is_empty() { "È tutto aggiornato".to_string() } else { count(list.len(), "programma da aggiornare", "programmi da aggiornare") };
        self.head(b.x, b.y, &title);
        if !running && self.ui.button(id("up-again", 0), r(b.right() - 130.0, b.y - 6.0, 130.0, 32.0), "Cerca di nuovo", None) { self.cmds.push(Cmd::UpgradeSearch); }
        let a = r(b.x, b.y + 32.0, b.w, b.h - 32.0 - 96.0);
        let mut flip = None;
        self.ui.list("aggiorna", a, list.len(), ROW, |ui, n, q| {
            let row = &list[n];
            let q = r(q.x, q.y, q.w, ROW - 6.0);
            ui.card(q);
            if ui.check(id("up-on", n), r(q.x + 6.0, q.y, 36.0, q.h), row.on) && !running { flip = Some(n); }
            let w = q.w - 50.0 - 230.0;
            ui.text(r(q.x + 50.0, q.y + 6.0, w, 20.0), &row.app.name, 14.0, 600, th.text, Align::Left);
            let (sub, c) = match &row.status {
                Status::Idle => (format!("{} → {}", row.app.have, row.app.new), th.muted),
                Status::Waiting => ("In attesa".into(), th.muted),
                Status::Working => ("Scarico e installo...".into(), th.acc_text),
                Status::Done => (format!("Aggiornato alla {}", row.app.new), th.acc_text),
                Status::Failed(e) => (e.clone(), th.text),
            };
            ui.text(r(q.x + 50.0, q.y + 26.0, q.w - 62.0, 18.0), &sub, 12.5, 400, c, Align::Left);
            ui.text(r(q.right() - 230.0, q.y + 6.0, 218.0, 20.0), &row.app.id, 12.0, 400, th.muted, Align::Right);
        });
        if let Some(n) = flip { list[n].on ^= true; }
        let y = b.bottom() - 88.0;
        let mut note = "Alcuni programmi si aggiornano solo da soli, e qui non compaiono. Un programma aperto può chiudersi.".to_string();
        if st.hidden > 0 { note = format!("{} non si possono aggiornare da qui. {note}", count(st.hidden, "altro", "altri")); }
        self.ui.text(r(b.x, y, b.w, 20.0), &note, 12.5, 400, th.muted, Align::Left);
        self.ui.text(r(b.x, y + 18.0, b.w, 20.0), "Aggiornando accetti le licenze dei programmi. Windows può chiederti il permesso.", 12.5, 400, th.muted, Align::Left);
        let y = y + 48.0;
        if running {
            self.spin = true;
            self.ui.text(r(b.x, y, b.w - 130.0, 36.0), &job.text, 14.0, 400, th.text, Align::Left);
            if self.ui.button(id("up-stop", 0), r(b.right() - 116.0, y, 116.0, 36.0), "Ferma", None) { winget::STOP.store(true, std::sync::atomic::Ordering::Relaxed); }
        } else if !list.is_empty() {
            if !job.text.is_empty() { self.ui.text(r(b.x, y, b.w - 260.0, 40.0), &job.text, 14.0, 400, th.text, Align::Left); }
            let label = format!("Aggiorna {}", count(chosen, "programma", "programmi"));
            if self.ui.primary(id("up-do", 0), r(b.right() - 240.0, y, 240.0, 40.0), &label, Some(ic::DOWNLOAD), chosen > 0) { self.cmds.push(Cmd::Upgrade); }
        }
    }
}
