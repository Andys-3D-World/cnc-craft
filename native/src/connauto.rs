//! BEIM VERBINDEN: BETT LESEN, REFERENZFAHRT – wie on_connect_setup / connect_wait in src-ui/connw.rs, die Entscheidung
//! zur Referenzfahrt wie autoHomeStep in src/connectHome.ts (Zwillings-Test gegen die App).
//!
//! Haken (gemerkt unter `cnc_craft_connect_auto` = {"bed","home"}, ab Werk Bett an, Referenzfahrt aus) stehen auf der
//! Seite „Programm“ (progset.rs); gespeichert nur in der Datei des Probestücks (natstore.rs).
//! Ablauf je NEUER Verbindung: warten, bis sich das Board gemeldet hat (Firmware + erster Status, höchstens 5 s), dann
//! 0,5 s später: „Bett lesen“ wie der Knopf (rp_sync_bed in rpjob.rs; nur GRBL-Familie und Ruida), danach die
//! Referenzfahrt: NIE ungefragt (Issue #15) – nur GRBL, $22 nicht 0, Maschine steht (Idle/Alarm), kein Job; dann eine
//! Rückfrage. Erst nach „Referenzfahrt starten“ wird alles noch einmal geprüft und `$H` geschickt.
//! Strenger als die App: wurde zwischendurch gestoppt, zurückgesetzt oder getrennt (Stopp-Zähler der Verbindung), ist
//! der Ablauf vorbei – ein gestoppter Ablauf bleibt gestoppt. Wechsel zu einer schon verbundenen Maschine (switched,
//! slots.rs): zählt nie als neue Verbindung (`switched` unten), also nie ein Lesen oder eine Referenzfahrt.
use crate::mach::Link;
use crate::settings::Settings;
use crate::texts::Texts;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const AUTO_KEY: &str = "cnc_craft_connect_auto";

/// gemerkte Haken (bed, home); nur echte true/false gelten, sonst wie die Kästchen ab Werk (Bett an, Referenzfahrt aus)
pub fn load(st: &Settings) -> (bool, bool) {
    let a = st.json(AUTO_KEY).unwrap_or(Value::Null);
    (a.get("bed").and_then(Value::as_bool).unwrap_or(true), a.get("home").and_then(Value::as_bool).unwrap_or(false))
}

/// gespeichert wie save_auto
pub fn stored(bed: bool, home: bool) -> String {
    json!({ "bed": bed, "home": home }).to_string()
}

/// Eingaben der Entscheidung (AutoHomeContext)
#[derive(Debug, Clone, PartialEq)]
pub struct HomeCtx {
    pub wanted: bool,
    pub switched: bool,
    pub grbl: bool,
    pub connected: bool,
    pub setting22: Option<String>,
    pub state: String,
    pub job_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Skip,
    Off22,
    Busy,
    Ask,
}

/// autoHomeStep: skip = nichts tun, off22 / busy = nur Meldung, ask = nachfragen (bzw. nach der Rückfrage: jetzt schicken)
pub fn auto_home_step(c: &HomeCtx) -> Step {
    if !c.wanted || c.switched || !c.grbl || !c.connected {
        return Step::Skip;
    }
    if c.setting22.as_deref() == Some("0") {
        return Step::Off22;
    }
    let s = c.state.split(':').next().unwrap_or("");
    if c.job_active || (!s.is_empty() && s != "Idle" && s != "Alarm") {
        return Step::Busy;
    }
    Step::Ask
}

/// Eingaben aus der Verbindung (home_ctx in connw.rs)
pub fn ctx_of(link: &Link, wanted: bool) -> HomeCtx {
    HomeCtx {
        wanted,
        switched: false,
        grbl: link.is_grbl(),
        connected: link.connected(),
        setting22: link.settings.get("$22").cloned(),
        state: link.state.clone(),
        job_active: link.has_job(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Phase {
    #[default]
    Idle,
    /// auf die Meldung des Boards warten (connect_wait); ready = ab dann loslegen
    Wait { t0: Instant, stops: u64, ready: Option<Instant> },
    /// Bett wird gelesen; danach die Referenzfahrt prüfen
    Bed { stops: u64 },
    /// Rückfrage offen
    Ask { stops: u64 },
}

/// was das Programm tun soll
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// „Größe von der Steuerung lesen“ wie der Knopf
    SyncBed,
    /// Zeile in die Konsole
    Log(String),
    /// Rückfrage zeigen
    Ask,
}

#[derive(Debug, Default)]
pub struct AutoConn {
    phase: Phase,
    was: bool,
}

impl AutoConn {
    pub fn asking(&self) -> bool {
        matches!(self.phase, Phase::Ask { .. })
    }
    pub fn idle(&self) -> bool {
        self.phase == Phase::Idle && self.was
    }

    /// jedes Bild. auto() = gemerkte Haken (bed, home), nur gelesen, wenn es gebraucht wird; bed_busy = das Lesen des
    /// Betts wartet noch auf `$$`
    pub fn tick(&mut self, link: &Link, now: Instant, auto: &dyn Fn() -> (bool, bool), bed_busy: bool, tx: &Texts) -> Vec<Act> {
        let conn = link.connected();
        let fresh = conn && !self.was;
        self.was = conn;
        if fresh {
            // nur einmal je Verbindung – nicht nach jedem Reset des Boards
            self.phase = Phase::Wait { t0: now, stops: link.stops(), ready: None };
        }
        match self.phase {
            Phase::Idle | Phase::Ask { .. } => vec![],
            Phase::Wait { stops, .. } | Phase::Bed { stops } if !conn || link.stops() != stops => {
                self.phase = Phase::Idle;
                vec![]
            }
            Phase::Wait { t0, stops, ready } => {
                match ready {
                    None => {
                        // Firmware und erster Status da – oder 25 × 200 ms vergeblich gewartet; dann noch 500 ms
                        let ok = link.firmware.is_some() && !link.state.is_empty();
                        if ok || now.duration_since(t0) > Duration::from_millis(25 * 200) {
                            self.phase = Phase::Wait { t0, stops, ready: Some(now + Duration::from_millis(500)) };
                        }
                        vec![]
                    }
                    Some(at) if now < at => vec![],
                    Some(_) => {
                        self.phase = Phase::Bed { stops };
                        let (bed, _) = auto();
                        if bed && (link.is_grbl() || link.protocol() == "ruida") {
                            vec![Act::SyncBed]
                        } else {
                            vec![]
                        }
                    }
                }
            }
            Phase::Bed { stops } => {
                if bed_busy {
                    return vec![];
                }
                let (_, home) = auto();
                match auto_home_step(&ctx_of(link, home)) {
                    Step::Skip => {
                        self.phase = Phase::Idle;
                        vec![]
                    }
                    Step::Off22 => {
                        self.phase = Phase::Idle;
                        vec![Act::Log(tx.t("conn.autoHomeOff"))]
                    }
                    Step::Busy => {
                        self.phase = Phase::Idle;
                        vec![Act::Log(tx.tv("m.jogNotIdle", &[("s", link.state.clone())]))]
                    }
                    Step::Ask => {
                        self.phase = Phase::Ask { stops };
                        vec![Act::Ask]
                    }
                }
            }
        }
    }

    /// Antwort auf die Rückfrage: yes = „Referenzfahrt starten“. Erst jetzt wird (nach erneuter Prüfung) `$H` geschickt.
    pub fn answer(&mut self, link: &Link, yes: bool, wanted: bool, tx: &Texts) -> Vec<String> {
        let Phase::Ask { stops } = self.phase else { return vec![] };
        self.phase = Phase::Idle;
        if !yes {
            return vec![tx.t("conn.autoHomeNo")];
        }
        // während der Rückfrage kann sich alles geändert haben (getrennt, gestoppt, gefahren, Haken weg)
        if !link.connected() || link.stops() != stops {
            return vec![tx.t("conn.autoHomeGone")];
        }
        match auto_home_step(&ctx_of(link, wanted)) {
            Step::Busy => vec![tx.tv("m.jogNotIdle", &[("s", link.state.clone())])],
            Step::Ask => {
                let mut out = vec![tx.t("conn.autoHoming")];
                if let Err(e) = link.send("$H") {
                    out.push(format!("{} {e}", tx.t("log.error")));
                }
                out
            }
            _ => vec![tx.t("conn.autoHomeGone")],
        }
    }
}

thread_local! {
    static AUTO: std::cell::RefCell<AutoConn> = std::cell::RefCell::new(AutoConn::default());
}

/// Andere Maschine ausgewählt: was noch lief, ist vorbei; sie gilt als längst verbunden (oder als getrennt)
pub fn switched(connected: bool) {
    AUTO.with(|a| *a.borrow_mut() = AutoConn { phase: Phase::Idle, was: connected });
}

impl crate::App {
    /// jedes Bild (aus machine_poll): Ablauf weiterführen, Rückfrage zeigen
    pub(crate) fn auto_conn_frame(&mut self, ctx: &eframe::egui::Context) {
        let auto = || load(&Settings::load());
        let busy = crate::rpjob::rp_sync_busy();
        let acts = AUTO.with(|a| a.borrow_mut().tick(&self.link, Instant::now(), &auto, busy, &self.tx));
        for a in acts {
            match a {
                Act::SyncBed => self.rp_sync_bed(),
                Act::Log(l) => self.log(l),
                Act::Ask => ctx.request_repaint(),
            }
        }
        if !AUTO.with(|a| a.borrow().asking()) {
            if !AUTO.with(|a| a.borrow().idle()) && self.link.connected() {
                // wartet (Startmeldung, 0,5 s, `$$`): weiter nachsehen, auch ohne Mausbewegung
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            return;
        }
        use crate::theme::{self, Btn, Slot};
        use eframe::egui::{self, vec2, RichText};
        let mut answer: Option<bool> = None;
        let tx = &self.tx;
        let icons = &mut self.icons;
        egui::Modal::new(egui::Id::unique("conn-auto-home-ask")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(tx.t("conn.autoHomeAskTitle")).strong().size(15.0));
            ui.add_space(6.0);
            ui.label(RichText::new(tx.t("conn.autoHomeAskText")).color(theme::WARNING));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(120.0, 30.0)), None, &tx.t("dlg.cancel"), true).clicked() {
                    answer = Some(false);
                }
                if theme::text_button(ui, icons, Btn::Primary, Slot::Flow(vec2(220.0, 30.0)), Some("home"), &tx.t("conn.autoHomeStart"), true).clicked() {
                    answer = Some(true);
                }
            });
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(false);
            }
        });
        if let Some(yes) = answer {
            let (_, home) = auto();
            let lines = AUTO.with(|a| a.borrow_mut().answer(&self.link, yes, home, &self.tx));
            for l in lines {
                self.log(l);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Zwilling: dieselbe Entscheidung wie autoHomeStep der App (native/tests/connauto-fixtures.ts)
    #[test]
    fn home_step_twins_like_the_app() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/connauto-twins.json")).expect("connauto-twins.json – node native/tests/connauto-fixtures.ts");
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert_eq!(cases.len(), 1056);
        for c in &cases {
            let b = |k: &str| c[k].as_bool().unwrap();
            let ctx = HomeCtx {
                wanted: b("wanted"),
                switched: b("switched"),
                grbl: b("grbl"),
                connected: b("connected"),
                setting22: c["setting22"].as_str().map(String::from),
                state: c["state"].as_str().unwrap().into(),
                job_active: b("jobActive"),
            };
            let want = match c["step"].as_str().unwrap() {
                "skip" => Step::Skip,
                "off22" => Step::Off22,
                "busy" => Step::Busy,
                _ => Step::Ask,
            };
            assert_eq!(auto_home_step(&ctx), want, "{c}");
        }
    }

    #[test]
    fn stored_flags_like_the_app() {
        let st = |v: &str| Settings::from_map([(AUTO_KEY.to_string(), v.to_string())].into_iter().collect::<HashMap<_, _>>());
        assert_eq!(load(&Settings::from_map(HashMap::new())), (true, false));
        assert_eq!(load(&st(r#"{"bed":false,"home":true}"#)), (false, true));
        assert_eq!(load(&st(r#"{"bed":1,"home":"yes"}"#)), (true, false));
        assert_eq!(load(&st("x")), (true, false));
        assert_eq!(stored(false, true), r#"{"bed":false,"home":true}"#);
        for (l, _) in crate::texts::LANGS {
            let t = Texts::new(l);
            for k in ["conn.autoBed", "conn.autoBedTip", "conn.autoHome", "conn.autoHomeTip", "conn.autoHomeOff", "conn.autoHoming", "conn.autoHomeAskTitle", "conn.autoHomeAskText", "conn.autoHomeStart", "conn.autoHomeNo", "conn.autoHomeGone", "m.jogNotIdle", "dlg.cancel"] {
                assert!(t.has(k), "{l}: {k}");
            }
        }
    }

    /// gegen das Schein-Board: nach dem Verbinden fragt es, `$H` geht erst nach „starten“ raus; „abbrechen“, Stopp
    /// während der Rückfrage oder $22=0 schicken nie `$H`
    #[test]
    fn homes_only_after_confirmation_on_a_fake_board() {
        use crate::fakegrbl::Board;
        let tx = Texts::new("en");
        let run = |answer: Option<bool>, stop_first: bool, s22_off: bool, wanted: bool| -> (Vec<String>, Vec<String>, bool) {
            let (b, rd, wr) = Board::start([0.0; 3], [0.0; 3], Box::new(|_: [f64; 3]| false));
            if s22_off {
                b.sim.lock().unwrap().settings = crate::fakegrbl::DEFAULT_SETTINGS.replace("$22=1", "$22=0");
            }
            let mut link = Link::default();
            let mut a = AutoConn::default();
            let auto = move || (true, wanted);
            let mut logs = Vec::new();
            let mut asked = false;
            let mut sync: Option<u64> = None;
            let t0 = Instant::now();
            link.attach(rd, wr);
            // Zeit läuft im Test schneller: „jetzt“ = echte Zeit + 1 s je Durchgang über die Wartezeiten
            let mut fake = Instant::now();
            while t0.elapsed() < Duration::from_secs(6) {
                let _ = link.poll(&tx);
                if let Some(id) = sync {
                    if link.settings_answered(id) {
                        link.end_read();
                        sync = None;
                    }
                }
                fake += Duration::from_millis(100);
                for act in a.tick(&link, fake, &auto, sync.is_some(), &tx) {
                    match act {
                        Act::SyncBed => sync = link.read_settings().ok(),
                        Act::Log(l) => logs.push(l),
                        Act::Ask => asked = true,
                    }
                }
                if asked || a.idle() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            if asked {
                if stop_first {
                    link.stop().unwrap();
                }
                if let Some(yes) = answer {
                    logs.extend(a.answer(&link, yes, wanted, &tx));
                }
            }
            for _ in 0..40 {
                let _ = link.poll(&tx);
                std::thread::sleep(Duration::from_millis(5));
            }
            let lines = b.lines();
            link.close_blocking();
            (logs, lines, asked)
        };
        // bestätigt: Bett gelesen ($$), dann `$H`
        let (logs, lines, asked) = run(Some(true), false, false, true);
        assert!(asked);
        assert_eq!(logs, vec![tx.t("conn.autoHoming")]);
        assert!(lines.contains(&"$$".to_string()), "{lines:?}");
        assert_eq!(lines.iter().filter(|l| *l == "$H").count(), 1, "{lines:?}");
        assert!(lines.iter().position(|l| l == "$$") < lines.iter().position(|l| l == "$H"));
        // abgebrochen
        let (logs, lines, asked) = run(Some(false), false, false, true);
        assert!(asked && logs == vec![tx.t("conn.autoHomeNo")]);
        assert!(!lines.contains(&"$H".to_string()));
        // Stopp während der Rückfrage: bleibt gestoppt
        let (logs, lines, _) = run(Some(true), true, false, true);
        assert_eq!(logs, vec![tx.t("conn.autoHomeGone")]);
        assert!(!lines.contains(&"$H".to_string()));
        // $22=0: nur Meldung, keine Frage
        let (logs, lines, asked) = run(None, false, true, true);
        assert!(!asked);
        assert_eq!(logs, vec![tx.t("conn.autoHomeOff")]);
        assert!(!lines.contains(&"$H".to_string()));
        // Haken aus: nichts
        let (logs, lines, asked) = run(None, false, false, false);
        assert!(!asked && logs.is_empty());
        assert!(!lines.contains(&"$H".to_string()));
    }
}
