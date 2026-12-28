//! $$-Seite bei FluidNC: config.yaml vom Board lesen, bearbeiten und sicher zurückschreiben (Rechnung: fncfg.rs).
//!
//! Lesen und Schreiben brauchen den USB-Port für sich (XModem, Zeilen mit Einrückung): die Verbindung wird dafür kurz
//! getrennt – nur im Stillstand und ohne Job – und danach wieder aufgebaut. Vor jedem Schreiben liegt eine Kopie der
//! alten Datei auf dem Computer (Datenordner/fluidnc-backups). Neu gestartet wird das Board nur auf Wunsch.
use crate::fncfg::{self, Issue};
use crate::pagelook::{self as look, Note, Tone};
use crate::texts::Texts;
use crate::theme::{self, MUTED, TEXT, W};
use crate::App;
use eframe::egui;
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// gemerkte Ansicht der Einstellungsdatei: "simple" (Standard) oder "text"
const VIEW_KEY: &str = "cnc_craft_fluidnc_cfg_view";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Read,
    Write,
    Restore,
}

/// was der Faden zurückgibt
enum Out {
    Read(String, String),
    Written(fncfg::Written),
    Restored(fncfg::Restored),
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Write,
    Restore,
}

#[derive(Default)]
pub struct FnCfg {
    /// Inhalt im Editor
    pub text: String,
    /// so, wie er zuletzt auf dem Board stand (leer = noch nicht gelesen)
    orig: String,
    /// Dateiname auf dem Board (`/config.yaml`)
    name: String,
    work: Option<(Kind, JoinHandle<(Result<Out, String>, Vec<String>)>)>,
    ask: Option<Ask>,
    restart: bool,
    /// danach wieder verbinden (Port), ab wann
    reconnect: Option<(String, Instant)>,
    /// letzte Meldung (Text, gut?)
    status: Option<(String, bool)>,
    /// zuletzt FluidNC verbunden: Karte bleibt beim kurzen Trennen sichtbar
    seen: bool,
    /// Ansicht „Als Text“ statt der einfachen Ansicht
    text_view: bool,
    simple: crate::fncfgsimple::Simple,
    view_loaded: bool,
}

impl FnCfg {
    pub fn busy(&self) -> bool {
        self.work.is_some() || self.reconnect.is_some()
    }
    fn changed(&self) -> bool {
        !self.orig.is_empty() && !fncfg::same(&self.text, &self.orig)
    }
}

/// Ordner für die Sicherungen auf dem Computer
fn backup_dir() -> Option<PathBuf> {
    crate::settings::app_dir().map(|d| d.join("fluidnc-backups"))
}

/// Kopie auf dem Computer ablegen; Antwort: Pfad
fn save_copy(name: &str, text: &str) -> Result<PathBuf, String> {
    let dir = backup_dir().ok_or("no data folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let p = dir.join(fncfg::mac_backup_name(name, secs, crate::chrome::local_offset(secs)));
    std::fs::write(&p, text).map_err(|e| e.to_string())?;
    Ok(p)
}

/// Port öffnen wie die Maschinen-Verbindung (DTR/RTS aus, sonst hängt ein ESP32 evtl. im Reset)
fn open(port: &str, baud: u32) -> Result<fncfg::Session<Box<dyn serialport::SerialPort>>, String> {
    let mut last = String::new();
    // die Lese-Fäden der alten Verbindung lassen den Port kurz danach los
    for _ in 0..15 {
        match serialport::new(port, baud).timeout(Duration::from_millis(20)).open() {
            Ok(mut p) => {
                let _ = p.write_data_terminal_ready(false);
                let _ = p.write_request_to_send(false);
                return Ok(fncfg::Session::new(p));
            }
            Err(e) => {
                last = e.to_string();
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
    Err(last)
}

fn issue_text(tx: &Texts, i: &Issue) -> String {
    match i {
        Issue::Empty => tx.t("fc.iss.empty"),
        Issue::Tab(n) => tx.tv("fc.iss.tab", &[("n", n.to_string())]),
        Issue::Long(n) => tx.tv("fc.iss.long", &[("n", n.to_string()), ("max", fncfg::MAX_LINE.to_string())]),
        Issue::NoBoard => tx.t("fc.iss.noBoard"),
    }
}

impl App {
    /// `CNC_NATIVE_SHOW=setup.fnc`: die Karte ohne Board zeigen, mit der Datei aus CNC_NATIVE_YAML (nur zum Ansehen)
    pub(crate) fn fc_look(&mut self) {
        let Some(t) = std::env::var("CNC_NATIVE_YAML").ok().and_then(|p| std::fs::read_to_string(p).ok()) else { return };
        let fc = &mut self.sp.fc;
        (fc.seen, fc.name, fc.orig, fc.text) = (true, "/config.yaml".into(), t.clone(), t);
    }

    /// Warum gerade nicht? None = es geht
    fn fc_blocked(&self) -> Option<String> {
        let tx = &self.tx;
        if self.sp.fc.busy() {
            return Some(String::new());
        }
        if !self.link.connected() {
            return Some(tx.t("fc.why.offline"));
        }
        if self.link.target.starts_with("tcp://") {
            return Some(tx.t("fc.why.usb"));
        }
        if !self.sp_free() {
            return Some(tx.t("m.why.job running"));
        }
        if !fncfg::standing(&self.link.state) {
            return Some(tx.tv("fc.why.state", &[("s", self.link.state.clone())]));
        }
        None
    }

    fn fc_start(&mut self, kind: Kind) {
        if let Some(why) = self.fc_blocked() {
            if !why.is_empty() {
                self.log(why);
            }
            return;
        }
        let port = self.link.target.clone();
        let baud = if self.mui.baud > 0 { self.mui.baud } else { 115_200 };
        let restart = self.sp.fc.restart;
        let text = self.sp.fc.text.clone();
        if kind == Kind::Write {
            // zuerst die Datei vom Board auf dem Computer sichern – ohne Sicherung kein Schreiben
            match save_copy(&self.sp.fc.name, &self.sp.fc.orig) {
                Ok(p) => self.log(self.tx.tv("fc.savedCopy", &[("p", p.display().to_string())])),
                Err(e) => {
                    self.log(format!("{} {e}", self.tx.t("log.error")));
                    return;
                }
            }
        }
        // Verbindung freigeben (kein Job, Stillstand – geprüft in fc_blocked)
        self.link.close();
        self.log(self.tx.t(match kind {
            Kind::Read => "fc.reading",
            Kind::Write => "fc.writing",
            Kind::Restore => "fc.restoring",
        }));
        let h = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            let mut s = match open(&port, baud) {
                Ok(s) => s,
                Err(e) => return (Err(e), vec![]),
            };
            let r = match kind {
                Kind::Read => fncfg::read(&mut s).map(|(n, t)| Out::Read(n, t)),
                Kind::Write => fncfg::write(&mut s, &text, restart).map(Out::Written),
                Kind::Restore => fncfg::restore(&mut s, restart).map(Out::Restored),
            };
            (r, std::mem::take(&mut s.log))
        });
        let target = self.link.target.clone();
        self.sp.fc.work = Some((kind, h));
        self.sp.fc.status = None;
        // die Verbindung kommt erst nach dem Ende zurück (fc_poll)
        self.sp.fc.reconnect = Some((target, Instant::now() + Duration::from_secs(3600)));
    }

    /// jedes Bild (aus sp_poll): Ende des Ablaufs, danach wieder verbinden
    pub(crate) fn fc_poll(&mut self, ctx: &egui::Context) {
        if self.link.connected() {
            self.sp.fc.seen = crate::setpage::fw_parts(self.link.firmware.as_deref()).0 == "FluidNC";
        }
        if let Some((kind, h)) = &self.sp.fc.work {
            ctx.request_repaint_after(Duration::from_millis(100));
            if !h.is_finished() {
                return;
            }
            let kind = *kind;
            let Some((_, h)) = self.sp.fc.work.take() else { return };
            let (r, log) = h.join().unwrap_or_else(|_| (Err("thread".into()), vec![]));
            for l in log {
                self.log(l);
            }
            let tx = Texts::new(&self.tx.lang);
            let restarted = self.sp.fc.restart && matches!(kind, Kind::Write | Kind::Restore);
            let fc = &mut self.sp.fc;
            let msg = match r {
                Ok(Out::Read(name, text)) => {
                    let n = text.lines().count();
                    fc.name = name.clone();
                    fc.orig = text.clone();
                    fc.text = text;
                    (tx.tv("fc.readOk", &[("name", name), ("n", n.to_string())]), true)
                }
                Ok(Out::Written(w)) => {
                    let differs = !fncfg::same(&w.old, &fc.orig);
                    fc.orig = fncfg::prepared(&fc.text);
                    fc.text = fc.orig.clone();
                    if differs {
                        // stand auf dem Board inzwischen etwas anderes: das auch sichern
                        let _ = save_copy(&w.name, &w.old);
                    }
                    let k = if restarted { "fc.writtenRestart" } else { "fc.written" };
                    (tx.tv(k, &[("name", w.name.clone()), ("backup", fncfg::backup_name(&w.name))]), true)
                }
                Ok(Out::Restored(r)) => {
                    // die Datei, die gerade ersetzt wurde, bleibt auf dem Computer
                    if let Some(prev) = &r.previous {
                        let _ = save_copy(&format!("{}-replaced", r.name.trim_end_matches(".yaml")), prev);
                    }
                    fc.name = r.name.clone();
                    fc.orig = r.text.clone();
                    fc.text = r.text;
                    let k = if restarted { "fc.restoredRestart" } else { "fc.restored" };
                    (tx.tv(k, &[("name", r.name)]), true)
                }
                Err(e) => (tx.tv("fc.failed", &[("e", e)]), false),
            };
            self.log(msg.0.clone());
            self.sp.fc.status = Some(msg);
            // nach einem Neustart braucht das Board ein paar Sekunden
            if let Some((_, at)) = self.sp.fc.reconnect.as_mut() {
                *at = Instant::now() + Duration::from_millis(if restarted { 5000 } else { 300 });
            }
        }
        if let Some((target, at)) = self.sp.fc.reconnect.clone() {
            if Instant::now() < at {
                ctx.request_repaint_after(at - Instant::now());
                return;
            }
            self.sp.fc.reconnect = None;
            if !self.link.connected() && !self.link.connecting() && self.mui.target().as_deref() == Some(target.as_str()) {
                self.connect(ctx.clone());
            } else if !self.link.connected() {
                self.log(self.tx.t("fc.reconnect"));
            }
        }
    }

    /// Karte auf der $$-Seite (nur bei FluidNC)
    pub(crate) fn fc_card(&mut self, ui: &mut egui::Ui, fw: &str) {
        if fw != "FluidNC" && !self.sp.fc.busy() && !(self.sp.fc.seen && !self.link.connected()) {
            return;
        }
        let tx = Texts::new(&self.tx.lang);
        let blocked = self.fc_blocked();
        let free = blocked.is_none();
        let busy = self.sp.fc.busy();
        let have = !self.sp.fc.orig.is_empty();
        let changed = self.sp.fc.changed();
        let issues = fncfg::issues(&self.sp.fc.text);
        let mut act: Option<&str> = None;
        // zuletzt gewählte Ansicht (einfach / als Text) einmal laden
        if !self.sp.fc.view_loaded {
            self.sp.fc.view_loaded = true;
            self.sp.fc.text_view = crate::settings::Settings::load().get(VIEW_KEY).as_deref() == Some("text");
        }
        let mut view_pick: Option<bool> = None;
        let title = if self.sp.fc.name.is_empty() { "config.yaml".to_string() } else { self.sp.fc.name.trim_start_matches('/').to_string() };
        look::section(ui, &mut self.icons, "file", &tx.tv("fc.title", &[("name", title)]), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            emotext_label(ui, &tx.t("fc.desc"), MUTED);
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                ui.set_row_height(look::BTN_H);
                let read = if busy && self.sp.fc.work.as_ref().is_some_and(|w| w.0 == Kind::Read) { "fc.readingBtn" } else if have { "fc.reread" } else { "fc.read" };
                let b: [(&str, String, Tone, bool, &str); 5] = [
                    ("read", format!("⟳ {}", tx.t(read)), if have { Tone::Plain } else { Tone::Primary }, free, "fc.readTip"),
                    ("write", format!("💾 {}", tx.t("fc.write")), Tone::Primary, free && have && changed && !issues.contains(&Issue::Empty), "fc.writeTip"),
                    ("undo", format!("✕ {}", tx.t("fc.undo")), Tone::Plain, !busy && changed, ""),
                    ("file", format!("⬆ {}", tx.t("fc.open")), Tone::Plain, !busy && have, "fc.openTip"),
                    ("restore", format!("↩ {}", tx.t("fc.restore")), Tone::Amber, free, "fc.restoreTip"),
                ];
                for (id, text, tone, on, tip) in b {
                    let mut r = look::button_tone(ui, &text, tone, on);
                    if !tip.is_empty() {
                        r = r.on_hover_text(tx.t(tip));
                    }
                    if r.clicked() {
                        act = Some(id);
                    }
                }
            });
            ui.add_space(8.0);
            if let Some(why) = blocked.as_ref().filter(|w| !w.is_empty()) {
                emotext_label(ui, why, MUTED);
                ui.add_space(8.0);
            }
            if busy {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(14.0));
                    emotext_label(ui, &tx.t("fc.busy"), TEXT);
                });
                ui.add_space(8.0);
            }
            if let Some((s, ok)) = &self.sp.fc.status {
                look::bar_note(ui, if *ok { Note::Ok } else { Note::Danger }, s);
                ui.add_space(8.0);
            }
            if have {
                for i in &issues {
                    look::bar_note(ui, Note::Warn, &issue_text(&tx, i));
                    ui.add_space(6.0);
                }
                let lines = self.sp.fc.text.lines().count();
                let info = if changed { tx.tv("fc.changed", &[("n", lines.to_string())]) } else { tx.tv("fc.unchanged", &[("n", lines.to_string())]) };
                // Ansicht: einfach (Felder und Schalter) oder die ganze Datei als Text
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (tv, k) in [(false, "fs.view.simple"), (true, "fs.view.text")] {
                        if crate::fncfgsimple::chip(ui, &tx.t(k), self.sp.fc.text_view == tv, true).clicked() && self.sp.fc.text_view != tv {
                            self.sp.fc.text_view = tv;
                            view_pick = Some(tv);
                        }
                    }
                    ui.add_space(10.0);
                    emotext_label(ui, &info, if changed { theme::WARNING } else { MUTED });
                });
                ui.add_space(8.0);
                if self.sp.fc.text_view {
                    egui::ScrollArea::vertical().id_salt("fc-edit").max_height(460.0).show(ui, |ui| {
                        ui.add_enabled(
                            !busy,
                            egui::TextEdit::multiline(&mut self.sp.fc.text).font(theme::mono(11.5)).code_editor().desired_width(f32::INFINITY).desired_rows(18).lock_focus(true),
                        );
                    });
                } else {
                    let s_max = crate::gcode::laser_s_max(&crate::settings::Settings::load(), &tx);
                    let fc = &mut self.sp.fc;
                    crate::fncfgsimple::show(ui, &tx, &mut fc.text, &mut fc.simple, !busy, s_max);
                }
            }
        });
        ui.add_space(10.0);
        if let Some(tv) = view_pick {
            crate::rpanel::store_keys(self, &[(VIEW_KEY, if tv { "text" } else { "simple" }.to_string())]);
        }
        match act {
            Some("read") => {
                if changed {
                    // ungeschriebene Änderungen nicht einfach wegwerfen: als Kopie sichern
                    self.fc_start_read_keep();
                } else {
                    self.fc_start(Kind::Read);
                }
            }
            Some("write") => {
                self.sp.fc.restart = false;
                self.sp.fc.ask = Some(Ask::Write);
            }
            Some("undo") => self.sp.fc.text = self.sp.fc.orig.clone(),
            Some("file") => self.fc_open_file(),
            Some("restore") => {
                self.sp.fc.restart = false;
                self.sp.fc.ask = Some(Ask::Restore);
            }
            _ => {}
        }
        self.fc_ask(ui.ctx());
    }

    /// Neu lesen trotz Änderungen: die Änderungen als Kopie sichern, dann lesen
    fn fc_start_read_keep(&mut self) {
        let name = format!("{}-edited", self.sp.fc.name.trim_end_matches(".yaml"));
        match save_copy(&name, &self.sp.fc.text) {
            Ok(p) => self.log(self.tx.tv("fc.keptEdits", &[("p", p.display().to_string())])),
            Err(e) => {
                self.log(format!("{} {e}", self.tx.t("log.error")));
                return;
            }
        }
        self.fc_start(Kind::Read);
    }

    /// Datei vom Computer in den Editor laden (geschrieben wird erst mit „Schreiben“)
    fn fc_open_file(&mut self) {
        let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("fc.open")).add_filter("YAML", &["yaml", "yml"]).pick_file() else { return };
        match std::fs::read(&p) {
            Ok(b) if b.len() <= 512 * 1024 => match String::from_utf8(b) {
                Ok(t) => {
                    self.sp.fc.text = t;
                    self.log(self.tx.tv("fc.loaded", &[("p", p.display().to_string())]));
                }
                Err(_) => self.log(self.tx.t("fc.notText")),
            },
            Ok(_) => self.log(self.tx.t("fc.tooBig")),
            Err(e) => self.log(format!("{} {e}", self.tx.t("log.error"))),
        }
    }

    /// Rückfragen vor Schreiben und Zurückholen
    fn fc_ask(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.sp.fc.ask else { return };
        let tx = Texts::new(&self.tx.lang);
        let name = self.sp.fc.name.trim_start_matches('/').to_string();
        let name = if name.is_empty() { "config.yaml".to_string() } else { name };
        let backup = fncfg::backup_name(&name).trim_start_matches('/').to_string();
        let (title, body, go) = match ask {
            Ask::Write => ("fc.ask.writeTitle", tx.tv("fc.ask.write", &[("name", name.clone()), ("backup", backup.clone())]), "fc.write"),
            Ask::Restore => ("fc.ask.restoreTitle", tx.tv("fc.ask.restore", &[("name", name.clone()), ("backup", backup.clone())]), "fc.restore"),
        };
        let mut answer: Option<bool> = None;
        let mut restart = self.sp.fc.restart;
        look::modal(ctx, "fc-ask", 520.0, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            emotext_label_f(ui, &tx.t(title), theme::font(14.0, W::Bold), TEXT);
            ui.add_space(10.0);
            emotext_label(ui, &body, TEXT);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                look::toggle(ui, &mut restart);
                ui.add_space(8.0);
                emotext_label(ui, &tx.t("fc.ask.restart"), TEXT);
            });
            ui.add_space(4.0);
            emotext_label(ui, &tx.t("fc.ask.restartHint"), MUTED);
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if look::button_tone(ui, &tx.t(go), Tone::Primary, true).clicked() {
                    answer = Some(true);
                }
                if look::button_tone(ui, &tx.t("dlg.cancel"), Tone::Plain, true).clicked() {
                    answer = Some(false);
                }
            });
        });
        self.sp.fc.restart = restart;
        match answer {
            Some(true) => {
                self.sp.fc.ask = None;
                self.fc_start(if ask == Ask::Write { Kind::Write } else { Kind::Restore });
            }
            Some(false) => self.sp.fc.ask = None,
            None => {}
        }
    }
}

fn emotext_label(ui: &mut egui::Ui, text: &str, c: egui::Color32) {
    emotext_label_f(ui, text, theme::font(11.05, W::Regular), c);
}
fn emotext_label_f(ui: &mut egui::Ui, text: &str, f: egui::FontId, c: egui::Color32) {
    crate::emotext::label_lh(ui, text, f, c, 1.45);
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    /// Port-Ersatz, der meldet, wann er geschlossen (fallen gelassen) wird
    struct Port(Arc<AtomicBool>);
    impl std::io::Write for Port {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl Drop for Port {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    struct Quiet(Arc<AtomicBool>);
    impl std::io::Read for Quiet {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            std::thread::sleep(Duration::from_millis(5));
            Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "t"))
        }
    }
    impl Drop for Quiet {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    /// After closing, the connection lets go of the port (it used to stay open until the program ended,
    /// so reconnecting or reading config.yaml failed with "Unable to acquire exclusive lock")
    #[test]
    fn closing_frees_the_port() {
        let (w, r) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let mut link = crate::mach::Link::default();
        link.attach(Box::new(Quiet(r.clone())), Box::new(Port(w.clone())));
        assert!(link.connected());
        link.close();
        let end = std::time::Instant::now() + Duration::from_secs(3);
        while !(w.load(Ordering::SeqCst) && r.load(Ordering::SeqCst)) && std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(w.load(Ordering::SeqCst), "writer still open");
        assert!(r.load(Ordering::SeqCst), "reader still open");
    }

    /// Only by hand at the real board: `CNC_FNC_PORT=/dev/cu.… cargo test --release fncfgui -- --ignored --nocapture`.
    /// Same path as the button: connect, close, read config.yaml on our own, connect again. Writes nothing
    #[test]
    #[ignore]
    fn real_board_read_between_connections() {
        let Ok(port) = std::env::var("CNC_FNC_PORT") else { return };
        let mut link = crate::mach::Link::default();
        link.connect(&port, 115_200, Arc::new(|| {})).unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        link.close();
        std::thread::sleep(Duration::from_millis(400));
        let mut s = super::open(&port, 115_200).unwrap();
        let (name, text) = crate::fncfg::read(&mut s).unwrap();
        println!("{name}: {} lines", text.lines().count());
        drop(s);
        link.connect(&port, 115_200, Arc::new(|| {})).unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        link.close_blocking();
    }

    #[test]
    fn texts_in_all_languages() {
        let keys = [
            "fc.title", "fc.desc", "fc.read", "fc.reread", "fc.readingBtn", "fc.readTip", "fc.write", "fc.writeTip", "fc.undo", "fc.open", "fc.openTip",
            "fc.restore", "fc.restoreTip", "fc.busy", "fc.changed", "fc.unchanged", "fc.why.offline", "fc.why.usb", "fc.why.state", "fc.savedCopy",
            "fc.keptEdits", "fc.reading", "fc.writing", "fc.restoring", "fc.readOk", "fc.written", "fc.writtenRestart", "fc.restored",
            "fc.restoredRestart", "fc.failed", "fc.reconnect", "fc.loaded", "fc.notText", "fc.tooBig", "fc.iss.empty", "fc.iss.tab", "fc.iss.long",
            "fc.iss.noBoard", "fc.ask.writeTitle", "fc.ask.write", "fc.ask.restoreTitle", "fc.ask.restore", "fc.ask.restart", "fc.ask.restartHint",
        ];
        for lang in ["de", "en", "fr", "es", "it", "nl", "pl", "zh"] {
            let p = format!("{}/../src/i18n/lang/{lang}.json", env!("CARGO_MANIFEST_DIR"));
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            for k in keys {
                assert!(v[k].as_str().is_some_and(|s| !s.trim().is_empty()), "{lang}: {k}");
            }
        }
    }
}
