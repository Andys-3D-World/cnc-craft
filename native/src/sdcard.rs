//! JOB AUF DER SD-KARTE DES BOARDS IM PROBESTÜCK – wie jr_card / start(To::CardWrite | To::CardRun) in src-ui/jobrun.rs
//! und card_upload / card_run in core/src/lib.rs; Datei, Hochladen und Startzeile aus core/src/sdjob.rs
//! (unverändert eingebunden).
//!
//! Beide Knöpfe laufen durch den gewöhnlichen Start (run.rs): `$$` lesen, Koordinatensystem, Grenzen, Stopp seit dem
//! Klick – „Auf die Karte schreiben“ ohne Checkliste (es fährt nichts), „Von der Karte starten“ mit Checkliste.
//! Gestartet wird nur genau der Job, der vorher geschrieben wurde (Prüfsumme, Verbindung, Zeilenzahl).
//! NICHT an einer echten Maschine ausprobiert (sdjob.rs nur mit Schein-Board).
use crate::mach::Link;
use crate::run::Runner;
use crate::sdfiles::{self, Card, Fw};
use crate::sdjob;
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, MUTED};
use crate::App;
use eframe::egui::{self, vec2, RichText};
use std::sync::mpsc::channel;
use std::sync::Mutex;

/// Wohin die fertigen Zeilen gehen (To in jobrun.rs)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum To {
    #[default]
    Machine,
    /// in eine Datei auf der Karte des Boards (es startet nichts)
    CardWrite,
    /// die vorher geschriebene Datei starten
    CardRun,
    /// nichts fährt: die Steuerung prüft das Programm in ihrem Prüfmodus `$C` (chkrun.rs)
    Check,
    /// Probelauf: das Programm abfahren, Spindel, Laser und Brenner bleiben aus (dryrun.rs)
    Dry,
}

/// Welche Datei auf der Karte genau der geladene Job ist – geschrieben oder von dort geholt (CARD_FILE in lib.rs)
#[derive(Debug, Clone, PartialEq)]
pub struct OnCard {
    /// Verbindung, für die das gilt
    pub target: String,
    /// Pfad für die Startzeile („/cnccraft.nc“, bei grblHAL samt Einhängepunkt)
    pub path: String,
    pub sum: u64,
    pub lines: usize,
}
static CARD_FILE: Mutex<Option<OnCard>> = Mutex::new(None);

/// „Von der Karte starten“ gilt ab jetzt für diese Datei
pub fn set_file(f: Option<OnCard>) {
    *CARD_FILE.lock().unwrap_or_else(|e| e.into_inner()) = f;
}
pub fn the_file() -> Option<OnCard> {
    CARD_FILE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
/// Datei gelöscht, ersetzt oder umbenannt: von dort startet nichts mehr
pub fn forget(target: &str, path: &str) {
    if the_file().is_some_and(|f| f.target == target && crate::sdfiles::same(&f.path, path)) {
        set_file(None);
    }
}

/// Wohin „Job auf die Karte schreiben“ schreibt, wenn der Dateimanager einen anderen Platz gewählt hat
#[derive(Debug, Clone, PartialEq)]
pub struct Dest {
    pub base: String,
    pub dir: String,
    pub name: String,
}

pub fn checksum(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Text zu dem, was Board oder Karte antworteten (card_why)
pub fn why(e: &str, tx: &Texts) -> String {
    // der angefangene Teil ließ sich nicht wegräumen
    if let Some(e) = e.strip_suffix("+rest") {
        return format!("{} {}", why(e, tx), tx.t("card.err.rest"));
    }
    let (k, v) = e.split_once(':').or_else(|| e.strip_prefix("http-").map(|c| ("http", c))).unwrap_or((e, ""));
    let key = format!("card.err.{k}");
    if tx.has_key(&key) {
        return tx.tv(&key, &[("v", v.to_string())]);
    }
    let key = format!("m.why.{e}");
    if tx.has_key(&key) {
        tx.t(&key)
    } else if e.contains("os error") {
        // keine Verbindung zur Weboberfläche: der Satz des Systems allein hilft niemandem
        tx.t("card.err.no-answer")
    } else {
        e.to_string()
    }
}

/// Karte nur mit GRBL über WLAN (over_wifi: Ziel „tcp://…“) und nicht an der Drehbank
pub fn card_why(link: &Link, lathe: bool) -> Option<&'static str> {
    let grbl = link.connected() && crate::run::grbl_family(link.firmware.as_deref(), link.last_status.is_some());
    if !(grbl && link.target.starts_with("tcp://")) {
        Some("card.needWifi")
    } else if lathe {
        Some("card.noLathe")
    } else {
        None
    }
}

impl Runner {
    /// Unmittelbar vor dem Senden (nach allen Prüfungen in fire): schreiben oder starten
    pub(crate) fn card_fire(&mut self, link: &mut Link, to: To, job_id: u64, send: &[String], tx: &Texts) -> Vec<String> {
        let failed = |e: &str| vec![tx.tv("card.failed", &[("e", why(e, tx))])];
        let Some(m) = link.handle() else { return failed("no-wifi") };
        let target = link.target.clone();
        let Some(host) = sdjob::host_of(&target) else { return failed("no-wifi") };
        let (text, n) = match sdjob::file_text(send) {
            Ok(x) => x,
            Err(e) => return failed(&e),
        };
        match to {
            To::Machine | To::Check | To::Dry => vec![],
            To::CardWrite => {
                set_file(None);
                let dest = self.card_dest.take().unwrap_or(Dest { base: String::new(), dir: "/".into(), name: sdjob::FILE.trim_start_matches('/').into() });
                if let Err(e) = m.begin_upload() {
                    return failed(&e);
                }
                let (stops, epoch) = (link.stop_counter(), link.stops());
                let fw = Fw::of(link.firmware.as_deref().unwrap_or(""));
                let mut card = Card { host, port: self.card_port(), fw, base: dest.base.clone() };
                let sum = checksum(&text);
                let (otx, rx) = channel::<String>();
                let t2 = Texts::new(&tx.lang);
                std::thread::spawn(move || {
                    // Stopp und Trennen brechen auch das Schreiben ab
                    let off = || stops.load(std::sync::atomic::Ordering::SeqCst) != epoch;
                    let done = sdfiles::write(&mut card, &dest.dir, &dest.name, text.as_bytes(), &|_, _| {}, &off);
                    m.end_upload();
                    let msg = match done {
                        Ok(proven) => {
                            set_file(Some(OnCard { target, path: format!("{}{}", dest.base, sdfiles::join(&dest.dir, &dest.name)), sum, lines: n }));
                            t2.t(if proven { "card.written" } else { "card.writtenBlind" })
                        }
                        Err(e) => t2.tv("card.failed", &[("e", why(&e, &t2))]),
                    };
                    let _ = otx.send(msg);
                });
                self.card_rx = Some(rx);
                vec![tx.t("card.writing")]
            }
            To::CardRun => {
                let Some(there) = the_file().filter(|f| f.target == target && f.sum == checksum(&text) && f.lines == n && sdfiles::startable(&f.path)) else {
                    return failed("changed");
                };
                let fw = link.firmware.clone().unwrap_or_default();
                match m.run_card(&sdjob::run_line_of(&fw, &there.path), n) {
                    Ok(()) => {
                        self.started = Some(job_id);
                        self.runs += 1;
                        link.last_done = None;
                        link.ended = None;
                        link.dry = false;
                        link.change_at = None;
                        vec![tx.tv("card.started", &[("n", n.to_string())])]
                    }
                    Err(e) => failed(&e),
                }
            }
        }
    }

    /// Meldung des Schreib-Fadens, falls fertig
    pub fn card_poll(&mut self) -> Vec<String> {
        let Some(rx) = &self.card_rx else { return vec![] };
        let out: Vec<String> = rx.try_iter().collect();
        if !out.is_empty() {
            self.card_rx = None;
        }
        out
    }
    /// Wird gerade mit der Karte gearbeitet (Job schreiben oder Dateimanager)?
    pub fn card_writing(&self) -> bool {
        self.card_rx.is_some() || self.card_files
    }
    /// Weboberfläche des Boards (nur die Tests nehmen einen anderen Anschluss)
    pub(crate) fn card_port(&self) -> u16 {
        if self.card_web == 0 { 80 } else { self.card_web }
    }
}

impl App {
    /// Abschnitt „SD-Karte im Board“ (Auftrag → Ausgabe), nur mit einer Maschine im WLAN
    pub(crate) fn card_section(&mut self, ui: &mut egui::Ui) {
        let lathe = self.project.bed_mode(self.project.active) == "lathe";
        if card_why(&self.link, lathe).is_some() || self.project.bed_mode(self.project.active) == "plotter" {
            return;
        }
        let t = self.tx.t("card.title");
        crate::rpsect::show(ui, "card.title", &t, true, |ui| self.card_body(ui));
    }

    fn card_body(&mut self, ui: &mut egui::Ui) {
        let tx = &self.tx;
        let w = ui.available_width();
        let busy = self.runner.busy() || self.runner.card_writing();
        let (rw, _) = ui.allocate_exact_size(vec2(w, 28.0), egui::Sense::hover());
        let write = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::At(rw), Some("export"), &tx.t("card.write"), !busy).on_hover_text(tx.t("card.writeTip")).clicked();
        let (rr, _) = ui.allocate_exact_size(vec2(w, 28.0), egui::Sense::hover());
        let run = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::At(rr), Some("play"), &tx.t("card.run"), !busy).on_hover_text(tx.t("card.runTip")).clicked();
        let (rf, _) = ui.allocate_exact_size(vec2(w, 28.0), egui::Sense::hover());
        let files = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::At(rf), Some("file"), &tx.t("sd.open"), true).on_hover_text(tx.t("sd.openTip")).clicked();
        ui.add(egui::Label::new(RichText::new(tx.t("card.hint")).font(theme::font(9.2, theme::W::Regular)).color(MUTED)).wrap());
        if files {
            self.sd_open();
        }
        if (write || run) && !busy {
            self.runner.card_dest = None;
            self.card_click(if run { To::CardRun } else { To::CardWrite });
        }
    }

    /// jr_card: erst die Lage, dann der gewöhnliche Start mit diesem Ziel
    pub(crate) fn card_click(&mut self, to: To) {
        let lathe = self.project.bed_mode(self.project.active) == "lathe";
        if let Some(k) = card_why(&self.link, lathe) {
            self.log(self.tx.t(k));
            return;
        }
        self.go_from(crate::startgate::Go::Card(to), false);
    }

    pub(crate) fn card_frame(&mut self, ctx: &egui::Context) {
        self.card_tick(ctx);
        self.sd_frame(ctx);
    }

    /// jedes Bild, auch bei verdecktem Fenster (hidden.rs): Ergebnis des Schreibens und des Dateimanagers
    pub(crate) fn card_tick(&mut self, ctx: &egui::Context) {
        if self.runner.card_writing() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let out = self.runner.card_poll();
        for l in out {
            self.sd_job_written(&l);
            self.log(l);
        }
        self.sd_tick(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::{Board, Contact};
    use crate::machine::RT_STATUS;
    use std::time::{Duration, Instant};

    fn setup() -> (Link, Board) {
        let none: Contact = Box::new(|_| false);
        let (b, rd, wr) = Board::start([-100.0, -100.0, -5.0], [-200.0, -150.0, -40.0], none);
        let mut link = Link::default();
        link.attach(rd, wr);
        let t0 = Instant::now();
        let h = link.handle().unwrap();
        while link.watch.snap().reports == 0 {
            let _ = h.realtime(RT_STATUS);
            assert!(t0.elapsed() < Duration::from_secs(3), "no status");
            std::thread::sleep(Duration::from_millis(10));
        }
        (link, b)
    }

    #[test]
    fn card_texts_and_reasons_like_the_app() {
        let tx = Texts::new("en");
        assert_eq!(why("toolchange:12", &tx), tx.tv("card.err.toolchange", &[("v", "12".into())]));
        assert_eq!(why("board:no card", &tx), tx.tv("card.err.board", &[("v", "no card".into())]));
        assert_eq!(why("changed", &tx), tx.t("card.err.changed"));
        assert_eq!(why("xyz", &tx), "xyz");
        for (lang, _) in crate::texts::LANGS {
            let tx = Texts::new(lang);
            for k in ["card.title", "card.write", "card.writeTip", "card.run", "card.runTip", "card.hint", "card.needWifi", "card.noLathe", "card.writing", "card.written", "card.writtenBlind", "card.started", "card.failed", "card.err.toolchange", "card.err.changed", "card.err.no-wifi", "card.err.board", "card.err.verify", "card.err.broken", "card.err.no-answer", "card.err.auth", "card.err.no-card-web"] {
                assert!(tx.has(k), "{lang}: {k}");
            }
        }
    }

    /// Ohne WLAN-Verbindung: nichts (USB-Ziel); gestartet wird nur genau der geschriebene Job
    #[test]
    fn run_only_the_job_written_before() {
        // „die Datei auf der Karte“ gilt für das ganze Programm: nicht neben den Tests von sdwin.rs
        let _one = crate::slots::tests::app();
        let tx = Texts::new("en");
        let (mut link, b) = setup();
        assert_eq!(card_why(&link, false), Some("card.needWifi"));
        let mut r = Runner::default();
        let lines: Vec<String> = vec!["G21 G90".into(), "G0 X1 Y1".into(), "M2".into()];
        // USB: kein Host – nichts geht hinaus
        let out = r.card_fire(&mut link, To::CardRun, 1, &lines, &tx);
        assert_eq!(out, vec![tx.tv("card.failed", &[("e", tx.t("card.err.no-wifi"))])]);
        link.target = "tcp://127.0.0.1:23".into();
        // noch nichts geschrieben: „changed“, nichts gesendet
        set_file(None);
        let out = r.card_fire(&mut link, To::CardRun, 1, &lines, &tx);
        assert_eq!(out, vec![tx.tv("card.failed", &[("e", tx.t("card.err.changed"))])]);
        // Werkzeugwechsel: nie auf die Karte
        let tc: Vec<String> = vec!["G0 X1".into(), "M6 T2".into()];
        let out = r.card_fire(&mut link, To::CardWrite, 1, &tc, &tx);
        assert_eq!(out, vec![tx.tv("card.failed", &[("e", tx.tv("card.err.toolchange", &[("v", "2".into())]))])]);
        std::thread::sleep(Duration::from_millis(50));
        assert!(b.lines().is_empty(), "{:?}", b.lines());
        // der geschriebene Job (wie card_upload ihn merkt): genau die Startzeile der Firmware
        let (text, n) = sdjob::file_text(&lines).unwrap();
        set_file(Some(OnCard { target: "tcp://127.0.0.1:23".into(), path: sdjob::FILE.into(), sum: checksum(&text), lines: n }));
        // ein anderer Job (eine Zeile mehr) startet nicht
        let mut other = lines.clone();
        other.push("G0 X2".into());
        let out = r.card_fire(&mut link, To::CardRun, 1, &other, &tx);
        assert_eq!(out, vec![tx.tv("card.failed", &[("e", tx.t("card.err.changed"))])]);
        let out = r.card_fire(&mut link, To::CardRun, 1, &lines, &tx);
        assert_eq!(out, vec![tx.tv("card.started", &[("n", "3".into())])], "{:?}", b.lines());
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(b.lines(), vec![sdjob::run_line(link.firmware.as_deref().unwrap_or(""))]);
        set_file(None);
    }
}
