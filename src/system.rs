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
        let mut list = shared.lock().unwrap();
        let Some(list) = list.as_mut() else {
            self.spin = true;
            self.ui.text(r(b.x, b.y, b.w, 24.0), "Guardo cosa parte con Windows...", 14.0, 400, th.text, Align::Left);
            self.ui.progress(r(b.x, b.y + 34.0, b.w, 6.0), -1.0);
            return;
        };
        let on = list.iter().filter(|e| e.on).count();
        let title = if on == 0 { "Niente parte con Windows".to_string() } else { count(on, "programma parte con Windows", "programmi partono con Windows") };
        self.ui.text(r(b.x, b.y, b.w - 250.0, 36.0), &title, 17.0, 600, th.text, Align::Left);
        let tabs = [format!("Accesi {on}"), format!("Spenti {}", list.len() - on)];
        let tabs: Vec<&str> = tabs.iter().map(|s| s.as_str()).collect();
        let w = self.ui.choice_width(&tabs);
        if self.ui.choice("av-tab", b.right() - w, b.y, &tabs, &mut self.startup_tab) {
            for e in list.iter_mut() { e.was = e.on; }
            self.ui.scroll_top("avvio");
        }
        let shown: Vec<usize> = (0..list.len()).filter(|&n| list[n].was == (self.startup_tab == 0)).collect();
        // Se Windows non ha misurato niente, è inutile scriverlo su ogni riga
        let weighed = list.iter().any(|e| e.impact != Impact::Unknown);
        let a = r(b.x, b.y + 50.0, b.w, b.h - 50.0 - 40.0);
        if shown.is_empty() { self.ui.text(r(a.x, a.y + 30.0, a.w, 24.0), if self.startup_tab == 0 { "Non c'è niente di acceso" } else { "Non c'è niente di spento" }, 14.0, 400, th.muted, Align::Center); }
        let mut flip = None;
        let mut open = None;
        self.ui.list("avvio", a, shown.len(), ROW + 4.0, |ui, n, q| {
            let e = &list[shown[n]];
            // Il posto nell'elenco cambia con la scheda: il pulsante si riconosce dalla voce
            let n = shown[n];
            let q = r(q.x, q.y, q.w, ROW - 2.0);
            ui.card(q);
            let face = r(q.x + 12.0, q.y + 11.0, 32.0, 32.0);
            if e.icon != 0 { ui.app_icon(face.x + 2.0, face.y + 2.0, 28.0, HICON(e.icon as *mut _)); } else {
                ui.round(face, 8.0, Some(th.acc_soft), None);
                let first: String = e.shown.chars().take(1).flat_map(char::to_uppercase).collect();
                ui.text(face, &first, 15.0, 600, th.acc_text, Align::Center);
            }
            let x = q.x + 56.0;
            let w = q.w - 56.0 - if weighed { 200.0 } else { 112.0 };
            ui.text(r(x, q.y + 7.0, w, 20.0), &e.shown, 14.0, 600, if e.on { th.text } else { th.muted }, Align::Left);
            let gone = e.file.as_ref().is_some_and(|f| !f.is_file());
            let mut by = if gone { "Il programma non c'è più: puoi spegnerlo".to_string() } else if !e.by.is_empty() { e.by.clone() } else if e.place == Place::Store { "App del Microsoft Store".into() } else { "Autore sconosciuto".into() };
            if e.place.machine() && !e.fixed { by += " · Windows chiede il permesso"; }
            ui.text(r(x, q.y + 28.0, w, 18.0), &by, 12.5, 400, if gone { th.err } else { th.muted }, Align::Left);
            let (weight, c) = match e.impact {
                Impact::High => ("Pesa molto", th.err),
                Impact::Medium => ("Pesa medio", th.text),
                Impact::Low => ("Pesa poco", th.muted),
                Impact::Unknown => ("", th.muted),
            };
            if weighed { ui.text(r(q.right() - 200.0, q.y, 86.0, q.h), weight, 12.5, 600, c, Align::Right); }
            if e.file.is_some() && !gone && ui.icon_button(id("av-dir", n), r(q.right() - 100.0, q.y + 12.0, 30.0, 30.0), ic::FOLDER_OPEN, true) { open = e.file.clone(); }
            if e.fixed { ui.icon(ic::LOCK_KEYHOLE, q.right() - 44.0, q.y + 19.0, 16.0, th.muted); }
            else if ui.switch(id("av-on", n), q.right() - 58.0, q.y + 15.0, e.on) { flip = Some((e.place, e.name.clone(), !e.on)); }
        });
        if shown.iter().any(|&n| list[n].fixed) { self.ui.text(r(b.x, b.bottom() - 30.0, b.w, 30.0), "Quelli col lucchetto li decide Windows: da qui non si toccano.", 12.5, 400, th.muted, Align::Left); }
        if let Some((p, n, v)) = flip { self.cmds.push(Cmd::Startup(p, n, v)); }
        if let Some(f) = open { self.cmds.push(Cmd::Reveal(f)); }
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
            if running {
                self.spin = true;
                self.ui.progress(r(a.x + a.w / 2.0 - 130.0, a.y + 124.0, 260.0, 5.0), -1.0);
                if self.ui.button(id("up-cancel", 0), r(a.x + a.w / 2.0 - 60.0, a.y + 142.0, 120.0, 36.0), "Annulla", None) { self.jobs[page].cancel(); }
            }
            else if self.ui.primary(id("up-go", 0), r(a.x + a.w / 2.0 - 110.0, a.y + 140.0, 220.0, 42.0), "Cerca aggiornamenti", Some(ic::SEARCH), true) { self.cmds.push(Cmd::UpgradeSearch); }
            return;
        };
        let left = list.iter().filter(|r| r.status != Status::Done).count();
        let chosen = list.iter().filter(|r| r.on && r.status != Status::Done).count();
        let title = match (list.is_empty(), left) { (true, _) => "Niente da aggiornare".to_string(), (_, 0) => "Fatto, niente altro da aggiornare".into(), (_, n) => count(n, "aggiornamento", "aggiornamenti") };
        self.ui.text(r(b.x, b.y - 4.0, b.w - 300.0, 32.0), &title, 17.0, 600, th.text, Align::Left);
        if !running {
            if self.ui.button(id("up-again", 0), r(b.right() - 130.0, b.y - 4.0, 130.0, 32.0), "Cerca di nuovo", None) { self.cmds.push(Cmd::UpgradeSearch); }
            if left > 1 {
                let all = chosen == left;
                if self.ui.button(id("up-all", 0), r(b.right() - 290.0, b.y - 4.0, 152.0, 32.0), if all { "Deseleziona tutti" } else { "Seleziona tutti" }, None) { for r in list.iter_mut() { r.on = !all; } }
            }
        }
        // Quelli che winget non può toccare si dicono, con il nome e con cosa fare
        let warn = if st.cant.is_empty() { 0.0 } else { 56.0 };
        if warn > 0.0 {
            let q = r(b.x, b.y + 40.0, b.w, 48.0);
            self.ui.round(q, 8.0, Some(th.acc_soft), None);
            self.ui.icon(ic::TRIANGLE_ALERT, q.x + 14.0, q.y + 15.0, 18.0, th.acc_text);
            let (t, w) = (winget::cant_text(&st.cant), q.w - 98.0);
            let h = self.ui.para_height(w, &t, 13.0).min(38.0);
            self.ui.para(r(q.x + 44.0, q.y + (q.h - h) / 2.0, w, h), &t, 13.0, th.text);
            if self.ui.icon_button(id("up-ok", 0), r(q.right() - 42.0, q.y + 7.0, 34.0, 34.0), ic::X, true) { winget::close_notice(&mut st.cant); }
        }
        let a = r(b.x, b.y + 40.0 + warn, b.w, b.h - 40.0 - 84.0 - warn);
        let mut flip = None;
        let mut one = None;
        let mut out = None;
        let stopping = winget::STOP.load(std::sync::atomic::Ordering::Relaxed);
        let pausing = winget::PAUSE.load(std::sync::atomic::Ordering::Relaxed);
        let queued = list.iter().filter(|r| r.status == Status::Waiting).count();
        self.ui.list("aggiorna", a, list.len(), ROW + 4.0, |ui, n, q| {
            let row = &list[n];
            let q = r(q.x, q.y, q.w, ROW - 2.0);
            ui.card(q);
            if row.status != Status::Done && ui.check(id("up-on", n), r(q.x + 6.0, q.y, 36.0, q.h), row.on) && !running { flip = Some(n); }
            let face = r(q.x + 48.0, q.y + 11.0, 32.0, 32.0);
            if row.icon != 0 { ui.app_icon(face.x + 2.0, face.y + 2.0, 28.0, HICON(row.icon as *mut _)); } else {
                ui.round(face, 8.0, Some(th.acc_soft), None);
                let first: String = row.app.name.chars().take(1).flat_map(char::to_uppercase).collect();
                ui.text(face, &first, 15.0, 600, th.acc_text, Align::Center);
            }
            let (x, w) = (q.x + 92.0, q.w - 92.0 - 190.0);
            let failed = matches!(row.status, Status::Failed(_));
            ui.text(r(x, q.y + if failed { 2.0 } else { 7.0 }, w, 20.0), &row.app.name, 14.0, 600, th.text, Align::Left);
            let under = r(x, q.y + 29.0, w, 18.0);
            match &row.status {
                // Un messaggio che non conosciamo va a capo, per leggerlo il più possibile
                Status::Failed(e) => ui.para(r(x, q.y + 21.0, w, 32.0), e, 11.5, th.err),
                Status::Working(t, k, locked) => {
                    let t = if *locked && (stopping || pausing) { "Installo: ormai lo lascio finire, poi mi fermo" } else { t.as_str() };
                    ui.text(under, t, 12.5, 400, th.acc_text, Align::Left);
                    ui.progress(r(x, q.bottom() - 6.0, w, 3.0), *k);
                }
                s => {
                    let under = if *s == Status::Waiting && (running || pausing) {
                        let t = if pausing && !running { "In pausa · " } else { "In coda · " };
                        let tw = ui.width(t, 12.5, 600).ceil();
                        ui.text(under, t, 12.5, 600, th.acc_text, Align::Left);
                        r(under.x + tw, under.y, under.w - tw, under.h)
                    } else { under };
                    let have = format!("{}  →  ", row.app.have);
                    let hw = ui.width(&have, 12.5, 400).ceil();
                    ui.text(under, &have, 12.5, 400, th.muted, Align::Left);
                    ui.text(r(under.x + hw, under.y, (under.w - hw).max(0.0), under.h), &row.app.new, 12.5, 600, th.text, Align::Left);
                    // Cambia il primo numero: può cambiare parecchio, meglio saperlo prima di spuntarlo
                    let major = |v: &str| v.trim_start_matches(['<', ' ']).split('.').next().unwrap_or("").to_string();
                    if major(&row.app.have) != major(&row.app.new) {
                        let at = under.x + hw + ui.width(&row.app.new, 12.5, 600).ceil() + 10.0;
                        ui.text(r(at, under.y, (x + w - at).max(0.0), under.h), "versione nuova grossa", 12.5, 400, th.err, Align::Left);
                    }
                }
            }
            let side = r(q.right() - 112.0, q.y + 11.0, 100.0, 32.0);
            match &row.status {
                Status::Done => { ui.icon(ic::CHECK, side.x + 14.0, side.y + 8.0, 16.0, th.ok); ui.text(r(side.x + 36.0, side.y, 60.0, side.h), "Fatto", 13.0, 600, th.ok, Align::Left); }
                Status::Waiting if running || pausing => if ui.button(id("up-out", n), side, "Togli", None) { out = Some(n); },
                Status::Working(_, _, false) => if ui.button(id("up-skip", n), side, "Annulla", None) { winget::SKIP.store(true, std::sync::atomic::Ordering::Relaxed); },
                Status::Working(..) => ui.text(side, "Installa", 13.0, 600, th.acc_text, Align::Center),
                s => if ui.button(id("up-one", n), side, if matches!(s, Status::Failed(_)) { "Riprova" } else { "Aggiorna" }, None) { one = Some(row.app.id.clone()); },
            }
        });
        if let Some(n) = flip { list[n].on ^= true; }
        if let Some(n) = out { list[n].status = Status::Idle; }
        if let Some(id) = one { self.cmds.push(Cmd::Upgrade(Some(id))); }
        let y = b.bottom() - 74.0;
        if left > 0 { self.ui.text(r(b.x, y, b.w, 20.0), "Un programma aperto può chiudersi. Aggiornando accetti le sue licenze.", 12.5, 400, th.muted, Align::Left); }
        let y = y + 28.0;
        if running {
            self.spin = true;
            self.ui.text(r(b.x, y, b.w - 260.0, 22.0), &job.text, 14.0, 400, th.text, Align::Left);
            self.ui.progress(r(b.x, y + 28.0, b.w - 260.0, 6.0), job.progress.max(0.0));
            if self.ui.button(id("up-pause", 0), r(b.right() - 246.0, y + 2.0, 116.0, 36.0), if pausing { "Aspetta..." } else { "Pausa" }, None) { winget::PAUSE.store(true, std::sync::atomic::Ordering::Relaxed); }
            if self.ui.button(id("up-stop", 0), r(b.right() - 122.0, y + 2.0, 122.0, 36.0), if stopping { "Mi fermo..." } else { "Ferma tutto" }, None) { winget::STOP.store(true, std::sync::atomic::Ordering::Relaxed); }
        } else if pausing && queued > 0 {
            let label = format!("Riprendi ({})", count(queued, "programma", "programmi"));
            if self.ui.primary(id("up-resume", 0), r(b.x, y, b.w - 134.0, 42.0), &label, Some(ic::PLAY), true) { self.cmds.push(Cmd::Upgrade(Some(String::new()))); }
            if self.ui.button(id("up-drop", 0), r(b.right() - 122.0, y + 2.0, 122.0, 38.0), "Ferma tutto", None) {
                for r in list.iter_mut().filter(|r| r.status == Status::Waiting) { r.status = Status::Idle; }
                winget::PAUSE.store(false, std::sync::atomic::Ordering::Relaxed);
            }
        } else if left > 0 {
            let label = if chosen == 0 { "Scegli cosa aggiornare".to_string() } else { format!("Aggiorna {}", count(chosen, "programma", "programmi")) };
            if self.ui.primary(id("up-do", 0), r(b.x, y, b.w, 42.0), &label, Some(ic::DOWNLOAD), chosen > 0) { self.cmds.push(Cmd::Upgrade(None)); }
        }
    }
}
