//! HANDY-ANSICHT IM PROBESTÜCK (Maschine → Verbinden) – wie rem_* in src-ui/extras.rs und remote_act / remote_halt in
//! src-tauri/src/lib.rs. Server, Code, Sitzung und Seite unverändert aus src-tauri/src/remote.rs (eingebunden).
//!
//! SICHERHEIT (.claude/skills/machine-safety): nach jedem Programmstart AUS (nichts wird gespeichert), nur im Heimnetz,
//! Port 8470–8479, Code + Sitzung. Die Seite kann nur Pause und Stopp – nie Start, Weiter oder Fahren. Stopp wirkt sofort
//! im Faden des Servers (wie remote_halt: Job beenden, sonst Halt und danach Reset, Jog-Abbruch), danach drückt die
//! Oberfläche selbst „Stopp“ (Stopp-Zähler: Antasten, Werkzeugwechsel, Gamepad … hören auf). Kein Not-Aus.
//! NICHT an einer echten Maschine ausprobiert.
use crate::machine::Machine;
use crate::remote::{self, Act};
use crate::theme::MUTED;
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Sense};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Kennung der einen Verbindung des Probestücks für remote::note
pub const ID: &str = "m";

/// die Verbindung, an die Pause/Stopp gehen (jedes Bild neu gesetzt) und der Weg zurück zur Oberfläche
static CONN: Mutex<Option<Machine>> = Mutex::new(None);
static BACK: Mutex<Option<(Sender<Act>, Box<dyn Fn() + Send>)>> = Mutex::new(None);

#[derive(Default)]
pub struct PhoneUi {
    info: Option<remote::Info>,
    rx: Option<Receiver<Act>>,
}

/// Pause oder Stopp vom Handy (remote_act): sofort an die Maschine, dann an die Oberfläche
fn act(a: Act) {
    let m = CONN.lock().ok().and_then(|c| c.clone());
    if let Some(m) = m {
        match a {
            Act::Pause => {
                let _ = m.pause_job();
            }
            Act::Stop => halt(&m),
        }
    }
    if let Ok(b) = BACK.lock() {
        if let Some((tx, repaint)) = b.as_ref() {
            let _ = tx.send(a);
            repaint();
        }
    }
}

/// wie der Stopp-Knopf: Job ordentlich beenden, jede andere Fahrt bremsen und dann löschen (remote_halt)
pub fn halt(m: &Machine) {
    halt_in(m, &remote::state_of(ID));
}
fn halt_in(m: &Machine, state: &str) {
    if m.has_job() {
        let _ = m.stop_job();
        return;
    }
    match state {
        "Run" => {
            let _ = m.realtime(0x21);
            let m = m.clone();
            std::thread::spawn(move || {
                let t0 = Instant::now();
                loop {
                    std::thread::sleep(Duration::from_millis(100));
                    let s = remote::state_of(ID);
                    if (s != "Run" && s != "Hold") || t0.elapsed() > Duration::from_millis(2500) {
                        break;
                    }
                }
                let _ = m.realtime(0x18);
            });
        }
        "Hold" | "Home" => {
            let _ = m.realtime(0x18);
        }
        "Jog" => {
            let _ = m.realtime(0x85);
        }
        _ => {}
    }
}

impl App {
    /// Texte der Seite: rem.page.* ohne den Anfang
    fn phone_texts(&self) -> remote::Texts {
        self.tx.en_keys().into_iter().filter(|k| k.starts_with("rem.page.")).map(|k| (k.trim_start_matches("rem.page.").to_string(), self.tx.t(k))).collect()
    }

    fn phone_on(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let c = ctx.clone();
        if let Ok(mut b) = BACK.lock() {
            *b = Some((tx, Box::new(move || c.request_repaint())));
        }
        self.phone.rx = Some(rx);
        match remote::start(self.phone_texts(), Box::new(act)) {
            Ok(i) => self.phone.info = Some(i),
            Err(e) => {
                self.phone.info = None;
                let k = format!("rem.err.{e}");
                let m = if self.tx.has_key(&k) { self.tx.t(&k) } else { e };
                self.log(m);
            }
        }
    }

    /// jedes Bild: Verbindung für Pause/Stopp, Meldungen vom Handy
    pub(crate) fn phone_frame(&mut self) {
        if self.phone.info.is_none() {
            return;
        }
        if let Ok(mut c) = CONN.lock() {
            *c = self.link.handle();
        }
        let acts: Vec<Act> = self.phone.rx.as_ref().map(|r| r.try_iter().collect()).unwrap_or_default();
        for a in acts {
            if a == Act::Stop {
                // die Maschine bekam den Stopp schon (act); hier endet, was im Fenster läuft (wie btn-job-stop der App)
                let _ = self.link.stop();
                self.log(self.tx.t("rem.log.stop"));
            } else {
                self.log(self.tx.t("rem.log.pause"));
            }
        }
    }

    /// Abschnitt „Handy“ – nach jedem Start aus
    pub(crate) fn phone_section(&mut self, ui: &mut egui::Ui) {
        let tx = &self.tx;
        let mut toggle = None;
        egui::CollapsingHeader::new(tx.t("rem.title")).id_salt("nat-phone").default_open(false).show(ui, |ui| {
            ui.label(RichText::new(tx.t("rem.intro")).color(MUTED).small());
            let mut on = self.phone.info.is_some();
            if ui.checkbox(&mut on, tx.t("rem.on")).on_hover_text(tx.t("rem.onTip")).changed() {
                toggle = Some(on);
            }
            if let Some(i) = &self.phone.info {
                qr(ui, &i.qr, i.qr_size);
                ui.label(RichText::new(&i.url).monospace());
                ui.horizontal(|ui| {
                    ui.label(tx.t("rem.code"));
                    ui.label(RichText::new(&i.code).monospace().strong());
                });
                ui.add(egui::Label::new(RichText::new(tx.t("rem.hint")).color(MUTED).small()).wrap());
            }
        });
        match toggle {
            Some(true) => {
                if let Ok(mut c) = CONN.lock() {
                    *c = self.link.handle();
                }
                let ctx = ui.ctx().clone();
                self.phone_on(&ctx);
            }
            Some(false) => {
                remote::stop();
                self.phone.info = None;
            }
            None => {}
        }
    }
}

/// QR-Pfad aus remote.rs („Mx yh1v1h-1z“ je Feld) als Quadrate, mit vier Feldern Rand
fn qr(ui: &mut egui::Ui, path: &str, size: usize) {
    if size == 0 {
        return;
    }
    let side = 180.0f32;
    let k = side / (size as f32 + 8.0);
    let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 0, Color32::WHITE);
    for (x, y) in qr_cells(path) {
        let min = pos2(r.min.x + (x as f32 + 4.0) * k, r.min.y + (y as f32 + 4.0) * k);
        p.rect_filled(Rect::from_min_size(min, vec2(k, k)), 0, Color32::BLACK);
    }
}

/// Felder aus dem Pfad
pub fn qr_cells(path: &str) -> Vec<(usize, usize)> {
    path.split('M')
        .filter_map(|c| {
            let c = c.split('h').next()?;
            let (x, y) = c.trim().split_once(' ')?;
            Some((x.parse().ok()?, y.parse().ok()?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_path_cells() {
        assert_eq!(qr_cells("M0 0h1v1h-1zM3 12h1v1h-1z"), vec![(0, 0), (3, 12)]);
        assert!(qr_cells("").is_empty());
    }

    #[test]
    fn phone_texts_exist_in_every_language() {
        for (lang, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(lang);
            for k in ["rem.title", "rem.intro", "rem.on", "rem.onTip", "rem.code", "rem.hint", "rem.err.no-network", "rem.err.no-port", "rem.log.stop", "rem.log.pause", "rem.page.stop", "rem.page.pause"] {
                assert!(tx.has(k), "{lang}: {k}");
            }
        }
    }

    /// Stopp vom Handy ohne Job: Jog → 0x85, Halt → Reset (wie remote_halt); Pause/Stopp sind die einzigen Befehle
    #[test]
    fn halt_like_remote_halt() {
        use crate::fakegrbl::{Board, Contact};
        let none: Contact = Box::new(|_| false);
        let (b, rd, wr) = Board::start([0.0; 3], [0.0; 3], none);
        let mut link = crate::mach::Link::default();
        link.attach(rd, wr);
        let m = link.handle().unwrap();
        halt_in(&m, "Jog");
        halt_in(&m, "Hold");
        halt_in(&m, "Idle");
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(b.lines(), vec!["<0x85>", "<0x18>"]);
    }
}
