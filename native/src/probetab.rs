//! MASCHINE → WERKZEUG (Antasten, X/Y antasten) und die Nullpunkt-Teile unter „Fahren“ (Koordinatensystem, Nullfahrt,
//! Kamera-Nullpunkt, Drehbank-Nullpunkt) – wie src-ui/probew.rs, xyprobew.rs, panelsw.rs (wcs_panel_init), connw.rs
//! (zero_home), camzerow.rs und src/ui/lathePanel.ts. Die Abläufe selbst sind probeio.rs und laufen im eigenen Faden.
//!
//! Sicherheit (.claude/skills/machine-safety): Jeder Ablauf, der fährt, fragt erst (wie die App), liest dann die
//! Einstellungen der Steuerung frisch ($$, still) und prüft den Weg gegen die Maschinengrenzen, bevor etwas fährt.
//! Ein Stopp in der Zeit beendet ihn. Stopp in der Job-Leiste wirkt immer (beim Antasten: Halt, Jog-Abbruch, Reset).
//! Nichts davon ist an einer echten Maschine ausprobiert.
use crate::rpsect;
use crate::jsmath::{js_num, to_fixed};
use crate::probeio::{self, CamIn, LimitHere, Pio, ProbeSet, Sides, XySet, LIFT_MAX, PROBE_KEY, XY_KEY};
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{ACCENT, BG_INPUT, BORDER, DANGER, MUTED, SUCCESS, TEXT, WARNING};
use crate::App;
use eframe::egui::{self, vec2, Align2, Color32, RichText, Sense, Stroke, StrokeKind};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// so lange wird auf die Antwort auf `$$` gewartet (wie READ_WAIT in run.rs)
const READ_WAIT: Duration = Duration::from_secs(3);

/// was gefahren oder gesetzt werden soll
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Plate,
    Sensor(f64),
    Xy,
    CamStay,
    CamDrive,
    ZeroHome,
    Wcs(String),
    WcsSync,
    Lathe(char, f64),
    /// Höhenkarte (hmap.rs): Punkte X/Y, Abstand X/Y, Abstand nach oben
    Map(f64, f64, f64, f64, f64),
    /// nur die auffälligen Punkte der Höhenkarte neu messen
    MapAgain,
    /// „Höhenkarte löschen“ (fährt nichts, nur die Frage davor)
    MapClear,
    /// auffällige Punkte aus den Nachbarn berechnen (fährt nichts, nur die Frage davor)
    MapFill,
    /// Spindel warmlaufen lassen (warmwin.rs): fährt nicht, sperrt aber alles andere
    Warm(crate::warmwin::Run),
}

impl Act {
    /// fährt es? Dann erst $$ lesen und die Grenzen prüfen
    fn moves(&self) -> bool {
        matches!(self, Act::Plate | Act::Sensor(_) | Act::Xy | Act::CamDrive | Act::Map(..) | Act::MapAgain)
    }
    /// Antasten: Stopp hält an und setzt danach zurück
    fn probing(&self) -> bool {
        matches!(self, Act::Plate | Act::Sensor(_) | Act::Xy | Act::Map(..) | Act::MapAgain)
    }
    /// tastet die Höhenkarte ab („Abtasten stoppen“ gilt dafür)
    fn mapping(&self) -> bool {
        matches!(self, Act::Map(..) | Act::MapAgain)
    }
}

enum Out {
    Done(bool),
    Map(Option<crate::hmap::Map>),
    Xy(String, XySet, Sides),
}

struct Running {
    act: Act,
    rx: Receiver<String>,
    h: JoinHandle<Out>,
}

/// gefragt / $$ wird gelesen
struct Reading {
    act: Act,
    id: u64,
    t0: Instant,
    stops: u64,
}

pub struct ProbeUi {
    loaded: bool,
    pub set: ProbeSet,
    pub xy: XySet,
    pub sides: Sides,
    pub xy_result: String,
    /// Kamera-Einstellungen der App (cnc_craft_camera, ganz) und der Offset daraus
    pub(crate) cam: Value,
    pub(crate) off: (Option<f64>, Option<f64>),
    /// Bild der IP-Kamera, Fadenkreuz, Offset messen, Ausrichten (camwin.rs)
    pub(crate) camv: crate::camwin::CamUi,
    /// Fenster „Material erkennen“ (matwin.rs)
    pub(crate) matw: crate::matwin::MatWin,
    bufs: HashMap<String, String>,
    confirm: Option<(String, Act)>,
    /// Kamera: Fenster „Nullpunkt setzen“ offen (mit der Lage beim Öffnen), Fahrt gewählt?
    cam_dialog: Option<[f64; 3]>,
    cam_drive: bool,
    reading: Option<Reading>,
    running: Option<Running>,
    wcs_try: Option<Instant>,
    wcs_failed: u32,
    was_connected: bool,
    lathe_x: String,
    lathe_z: String,
    /// Höhenkarte: „Abtasten stoppen“ gedrückt (vor dem nächsten Punkt Schluss)
    pub(crate) map_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Stand beim Warmlaufen der Spindel; für Bilder ein Beispiel
    warm: crate::warmwin::Shared,
    warm_look: Option<(Vec<(f64, f64)>, Instant)>,
}

impl Default for ProbeUi {
    fn default() -> Self {
        ProbeUi {
            loaded: false,
            set: ProbeSet::load(None),
            xy: XySet::load(None),
            sides: Sides::default(),
            xy_result: String::new(),
            cam: json!({}),
            off: (None, None),
            camv: Default::default(),
            matw: Default::default(),
            bufs: HashMap::new(),
            confirm: None,
            cam_dialog: None,
            cam_drive: false,
            reading: None,
            running: None,
            wcs_try: None,
            wcs_failed: 0,
            was_connected: false,
            lathe_x: String::new(),
            lathe_z: "0".into(),
            map_cancel: Default::default(),
            warm: Default::default(),
            warm_look: None,
        }
    }
}

/// Was beim Antasten nur zu EINER Maschine gehört (slots.rs tauscht es beim Auswählen)
#[derive(Default)]
pub struct ProbeMach {
    sides: Sides,
    xy_result: String,
    wcs_try: Option<Instant>,
    wcs_failed: u32,
    was_connected: bool,
}

/// Abgleich des Koordinatensystems einer Maschine im Hintergrund (Zeilen für die Konsole, Faden)
pub type WcsJob = (Receiver<String>, std::thread::JoinHandle<bool>);

impl ProbeMach {
    /// Maschine im Hintergrund: nach Jobende oder Reset das Koordinatensystem lesen und die Wahl wieder einstellen, wie
    /// `probe_poll` bei der ausgewählten – über IHRE Verbindung. So muss das Auswählen später nichts mehr schicken
    pub fn wcs_background(&mut self, link: &crate::mach::Link, lang: &str) -> Option<WcsJob> {
        let due = link.connected()
            && link.state == "Idle"
            && !link.has_job()
            && link.job.is_none()
            && link.watch.wcs().0.is_empty()
            && self.wcs_failed < 2
            && self.wcs_try.is_none_or(|t| t.elapsed() > Duration::from_secs(2));
        if !due {
            return None;
        }
        self.wcs_try = Some(Instant::now());
        let (tx, rx) = channel::<String>();
        let io = Pio::new(link.handle()?, link.watch.clone(), link.stop_counter(), Texts::new(lang), Box::new(move |s| {
            let _ = tx.send(s);
        }));
        let h = std::thread::spawn(move || {
            let locked = || io.m.has_job() || io.state() != "Idle";
            probeio::wcs_sync(&io, &locked)
        });
        Some((rx, h))
    }
    pub fn wcs_done(&mut self, ok: bool) {
        self.wcs_failed = if ok { 0 } else { self.wcs_failed + 1 };
    }
}

impl ProbeUi {
    /// Andere Maschine: gemessene Seiten und Abgleich tauschen; offene Fragen galten der alten und sind zu
    pub fn swap_mach(&mut self, m: &mut ProbeMach) {
        std::mem::swap(&mut self.sides, &mut m.sides);
        std::mem::swap(&mut self.xy_result, &mut m.xy_result);
        std::mem::swap(&mut self.wcs_try, &mut m.wcs_try);
        std::mem::swap(&mut self.wcs_failed, &mut m.wcs_failed);
        std::mem::swap(&mut self.was_connected, &mut m.was_connected);
        (self.confirm, self.cam_dialog, self.cam_drive) = (None, None, false);
    }
    /// Einstellungen der App lesen (einmal; Änderungen des Probestücks liegen darüber)
    pub(crate) fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let st = crate::settings::Settings::load();
        self.set = ProbeSet::load(st.json(PROBE_KEY).as_ref());
        self.xy = XySet::load(st.json(XY_KEY).as_ref());
        self.cam = st.json(probeio::CAM_KEY).filter(Value::is_object).unwrap_or_else(|| json!({}));
        self.off = (crate::cameraoffset::parse_offset_value(self.cam.get("offX")), crate::cameraoffset::parse_offset_value(self.cam.get("offY")));
    }
    /// läuft gerade etwas (oder wird es vorbereitet)?
    pub fn busy(&self) -> bool {
        self.running.is_some() || self.reading.is_some()
    }
    /// Spindel läuft gerade warm: Stufen, laufende Stufe und seit wann
    pub(crate) fn warm_live(&self) -> Option<crate::warmwin::LiveView> {
        if let Some((plan, t)) = &self.warm_look {
            return Some((plan.clone(), Some((1, *t))));
        }
        match &self.running.as_ref()?.act {
            Act::Warm(r) => Some((r.plan.clone(), self.warm.lock().ok().and_then(|l| l.at()))),
            _ => None,
        }
    }
    /// nur für Bilder: läuft seit `s` Sekunden in der zweiten Stufe
    pub(crate) fn look_warm(&mut self, plan: Vec<(f64, f64)>, s: u64) {
        self.warm_look = Instant::now().checked_sub(Duration::from_secs(s)).map(|t| (plan, t));
    }
    /// wie `busy`, aber ohne den stillen Abgleich des Koordinatensystems (er fährt nichts; der Start wartet selbst darauf)
    pub fn moving(&self) -> bool {
        self.running.as_ref().is_some_and(|r| r.act != Act::WcsSync) || self.reading.is_some()
    }
}

/// Eigene Werte nur in trial-settings.json (natstore.rs)
fn store(key: &str, v: String) -> Result<(), String> {
    let mut own = crate::natstore::Store::load();
    own.set(key, v);
    own.save()
}

fn small(ui: &mut egui::Ui, text: String, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::font(9.1, W::Regular)).color(color)).wrap());
}

/// Kleine Farbkarte: blau = tief, rot = hoch; Y nach oben wie auf der Maschine. Gezeigt wird die Fläche, mit der gerechnet
/// wird (gerade Stücke oder rund), darauf die Messpunkte; auffällige haben einen Ring
fn hmap_picture(ui: &mut egui::Ui, m: &crate::hmap::Map, odd: &[crate::heightmap::Doubt]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::hover());
    let (min, max) = m.range();
    let span = if max - min == 0.0 || (max - min).is_nan() { 1.0 } else { max - min };
    let hm = m.for_rust();
    let (w, h) = ((m.nx - 1) as f64 * m.dx, (m.ny - 1) as f64 * m.dy);
    let inner = rect.shrink(7.0);
    let place = |x: f64, y: f64| egui::pos2(inner.left() + (x / w) as f32 * inner.width(), inner.bottom() - (y / h) as f32 * inner.height());
    // Farbnetz über das ganze Feld; am Rand gilt die Höhe des nächsten Punkts
    const COLS: u32 = 60;
    const ROWS: u32 = 20;
    let mut mesh = egui::Mesh::default();
    for b in 0..=ROWS {
        for a in 0..=COLS {
            let p = rect.min + vec2(rect.width() * a as f32 / COLS as f32, rect.height() * b as f32 / ROWS as f32);
            let x = m.x0 + ((p.x - inner.left()) / inner.width()) as f64 * w;
            let y = m.y0 + ((inner.bottom() - p.y) / inner.height()) as f64 * h;
            let c = crate::hmap::colour(((crate::heightmap::height_at(&hm, x, y) - min) / span).clamp(0.0, 1.0));
            mesh.colored_vertex(p, Color32::from_rgb(c[0], c[1], c[2]));
            if a > 0 && b > 0 {
                let k = b * (COLS + 1) + a;
                mesh.add_triangle(k, k - 1, k - COLS - 1);
                mesh.add_triangle(k - 1, k - COLS - 2, k - COLS - 1);
            }
        }
    }
    let p = ui.painter();
    p.add(mesh);
    for at in 0..m.z.len() {
        p.circle_filled(place((at % m.nx) as f64 * m.dx, (at / m.nx) as f64 * m.dy), 1.3, Color32::from_white_alpha(170));
    }
    for d in odd {
        let c = place((d.at % m.nx) as f64 * m.dx, (d.at / m.nx) as f64 * m.dy);
        p.circle_stroke(c, 5.0, Stroke::new(3.5, Color32::from_black_alpha(170)));
        p.circle_stroke(c, 5.0, Stroke::new(1.8, Color32::WHITE));
    }
}

impl App {
    // ------------------------------------------------------------------ jedes Bild

    /// Meldungen der Abläufe in die Konsole, Ende abholen, $$ abwarten, Koordinatensystem abgleichen
    pub fn probe_poll(&mut self, ctx: &egui::Context) {
        self.cam_poll(ctx);
        // Meldungen
        if let Some(r) = &self.probe.running {
            let lines: Vec<String> = r.rx.try_iter().collect();
            for l in lines {
                self.log(l);
            }
        }
        if self.probe.running.as_ref().is_some_and(|r| r.h.is_finished()) {
            let r = self.probe.running.take().unwrap();
            for l in r.rx.try_iter() {
                self.log(l);
            }
            self.link.probing.store(false, Ordering::SeqCst);
            match r.h.join() {
                Ok(Out::Xy(text, o, sides)) => {
                    self.probe.xy_result = text;
                    // die nächste fehlende Seite ist vorgeschlagen (Mitte des Teils)
                    self.probe.xy.dir = o.dir;
                    self.probe.sides = sides;
                    if let Some(deg) = o.angle {
                        self.runner.turn = deg;
                    }
                }
                Ok(Out::Map(m)) => self.hmap_done(m, r.act == Act::MapAgain),
                Ok(Out::Done(ok)) => {
                    if r.act == Act::WcsSync {
                        self.probe.wcs_failed = if ok { 0 } else { self.probe.wcs_failed + 1 };
                    }
                    if matches!(r.act, Act::Warm(_)) {
                        self.warm_done(ok);
                    }
                    if r.act == Act::ZeroHome {
                        self.log(self.tx.t(if ok { "m.zeroHomeDone" } else { "m.zeroHomeFail" }));
                    }
                }
                Err(_) => {}
            }
        }
        // $$ beantwortet (oder Zeit um): weiter
        if let Some(rd) = &self.probe.reading {
            let stopped = self.link.stops() != rd.stops || !self.link.connected();
            let done = self.link.settings_answered(rd.id) || rd.t0.elapsed() > READ_WAIT;
            if stopped {
                self.link.end_read();
                self.probe.reading = None;
                self.log(self.tx.t("scl.cancelled"));
            } else if done {
                self.link.end_read();
                let act = self.probe.reading.take().unwrap().act;
                self.probe_go(act, ctx);
            }
        }
        // getrennt / neu verbunden: Seiten und Abgleich vergessen
        let conn = self.link.connected();
        if conn != self.probe.was_connected {
            self.probe.was_connected = conn;
            self.probe.sides = Sides::default();
            self.probe.wcs_failed = 0;
            if self.probe.running.is_none() {
                self.probe.xy_result.clear();
            }
        }
        let head = self.link.state.split(':').next().unwrap_or("").to_string();
        if head == "Alarm" || head == "Home" {
            self.probe.sides = Sides::default();
        }
        // Koordinatensystem unbekannt (nach Reset, Jobende, Verbinden): beim nächsten Stillstand lesen und die Wahl wieder einstellen
        if conn
            && head == "Idle"
            && !self.probe.busy()
            && !self.link.has_job()
            && self.runner_idle()
            && !self.b3.mac.running()
            && self.link.watch.wcs().0.is_empty()
            && self.probe.wcs_failed < 2
            && self.probe.wcs_try.is_none_or(|t| t.elapsed() > Duration::from_secs(2))
        {
            self.probe.wcs_try = Some(Instant::now());
            self.probe_spawn(Act::WcsSync, ctx);
        }
    }

    /// Der Start-Ablauf (run.rs) bereitet gerade nichts vor?
    fn runner_idle(&self) -> bool {
        !self.runner.busy()
    }

    // ------------------------------------------------------------------ Prüfen, fragen, starten

    /// ready() in probew.rs: verbunden, GRBL, nichts anderes läuft, Leerlauf, Taster offen
    fn probe_ready(&mut self, need_open_probe: bool) -> bool {
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return false;
        }
        if self.link.firmware.as_deref().is_some_and(|f| f.starts_with("Marlin")) {
            self.log(self.tx.t("pr.grblOnly"));
            return false;
        }
        if self.probe.busy() || self.link.has_job() || self.runner.busy() || self.tc.busy() || self.b3.mac.running() {
            self.log(self.tx.t("sp.jobRunning"));
            return false;
        }
        let s = self.link.watch.snap();
        if s.state == "Alarm" {
            self.log(self.tx.t("m.unlockFirst"));
            return false;
        }
        if s.state != "Idle" {
            self.log(self.tx.tv("m.jogNotIdle", &[("s", s.state)]));
            return false;
        }
        if need_open_probe && s.pins.contains('P') {
            self.log(self.tx.t("pr.alreadyTriggered"));
            return false;
        }
        true
    }

    /// nach „Ja“: fährt es, erst $$ lesen (still), sonst gleich
    fn probe_begin(&mut self, act: Act, ctx: &egui::Context) {
        if act.moves() {
            match self.link.read_settings() {
                Ok(id) => self.probe.reading = Some(Reading { act, id, t0: Instant::now(), stops: self.link.stops() }),
                Err(e) => self.log(format!("{} {e}", self.tx.t("log.error"))),
            }
        } else {
            self.probe_spawn(act, ctx);
        }
    }

    /// Einstellungen sind gelesen: noch einmal prüfen, Grenzen, dann fahren
    fn probe_go(&mut self, act: Act, ctx: &egui::Context) {
        if !self.probe_ready(act.probing()) {
            return;
        }
        let s = self.link.watch.snap();
        let m = s.mpos;
        let travel = self.probe.set.get("travel").max(1.0);
        let points: Vec<[Option<f64>; 3]> = match &act {
            Act::Plate => vec![[None, None, Some(m[2] - travel)]],
            Act::Sensor(_) => {
                let (x, y) = (self.probe.set.get("sx"), self.probe.set.get("sy"));
                vec![[Some(x), Some(y), None], [Some(x), Some(y), Some(m[2] - travel)]]
            }
            Act::Xy => probeio::xy_envelope(&self.probe.xy, m),
            Act::Map(nx, ny, dx, dy, hop) => crate::hmap::envelope(&self.probe.set, (*nx, *ny, *dx, *dy, *hop), m),
            Act::MapAgain => {
                let Some(map) = self.hmap_here(s.wpos) else { return };
                crate::hmap::envelope(&self.probe.set, crate::hmap::grid_of(&map, &self.probe.set), m)
            }
            _ => vec![],
        };
        if !points.is_empty() {
            let here = LimitHere { settings: &self.link.settings, mpos: m, wpos: s.wpos, home_lost: self.link.home_lost() };
            match probeio::limits_for(&points, &here, &self.tx) {
                Ok(warn) => {
                    for w in warn {
                        self.log(w);
                    }
                }
                Err(e) => {
                    self.log(e);
                    return;
                }
            }
        }
        self.probe_spawn(act, ctx);
    }

    /// Ablauf im eigenen Faden starten
    fn probe_spawn(&mut self, act: Act, ctx: &egui::Context) {
        // Warmlaufen geht auch mit Marlin, alles andere braucht die Echtzeit-Befehle von GRBL
        let m = if matches!(act, Act::Warm(_)) { self.link.any_handle() } else { self.link.handle().map(crate::protos::Conn::Grbl) };
        let Some(m) = m else {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        };
        let (tx, rx) = channel::<String>();
        let c = ctx.clone();
        let io = Pio::new(m, self.link.watch.clone(), self.link.stop_counter(), Texts::new(&self.tx.lang), Box::new(move |s| {
            let _ = tx.send(s);
            c.request_repaint();
        }));
        if act.probing() {
            self.link.probing.store(true, Ordering::SeqCst);
        }
        if act == Act::Xy {
            self.probe.xy_result = self.tx.t("xyp.running");
        }
        let set = self.probe.set.clone();
        let map = if act == Act::MapAgain { crate::hmap::load(&crate::settings::Settings::load()).0 } else { None };
        let (mut xy, mut sides) = (self.probe.xy.clone(), self.probe.sides.clone());
        let cam = CamIn {
            ox: self.probe.off.0.unwrap_or(f64::NAN),
            oy: self.probe.off.1.unwrap_or(f64::NAN),
            top_z: crate::cameraoffset::top_z_from_settings(&|k| self.link.settings.get(k).cloned()),
            bed: (self.project.bed[0], self.project.bed[1]),
        };
        let (settings, home_lost) = (self.link.settings.clone(), self.link.home_lost());
        let lim_tx = Texts::new(&self.tx.lang);
        let a = act.clone();
        let cancel = self.probe.map_cancel.clone();
        cancel.store(false, Ordering::SeqCst);
        let live = crate::warmwin::Shared::default();
        self.probe.warm = live.clone();
        if act == Act::ZeroHome {
            self.link.note_home();
        }
        let h = std::thread::spawn(move || {
            let mut io = io;
            match a {
                Act::Plate => Out::Done(probeio::guarded(&mut io, |io| probeio::plate_seq(io, &set))),
                Act::Sensor(z) => Out::Done(probeio::guarded(&mut io, |io| probeio::sensor_seq(io, &set, z))),
                Act::Xy => {
                    let (_, text) = probeio::guarded(&mut io, |io| probeio::xy_attempt(io, &mut xy, &mut sides));
                    Out::Xy(text, xy, sides)
                }
                Act::Map(nx, ny, dx, dy, hop) => {
                    let stop = || cancel.load(Ordering::SeqCst);
                    Out::Map(probeio::guarded(&mut io, |io| crate::hmap::map_seq(io, &set, nx, ny, dx, dy, hop, &stop)))
                }
                Act::MapAgain => {
                    let stop = || cancel.load(Ordering::SeqCst);
                    Out::Map(map.and_then(|m| probeio::guarded(&mut io, |io| crate::hmap::again_seq(io, &set, &m, &stop))))
                }
                Act::CamStay => Out::Done(probeio::cam_send_zero(&io, &crate::cameraoffset::zero_at_crosshair_command(cam.ox, cam.oy))),
                Act::CamDrive => {
                    let check = |plan: &Value, m: [f64; 3], w: [f64; 3]| {
                        let to = plan["liftTo"].as_f64();
                        let t = |i: usize| plan["target"][i].as_f64();
                        let here = LimitHere { settings: &settings, mpos: m, wpos: w, home_lost };
                        probeio::limits_for(&[[None, None, to], [t(0), t(1), to]], &here, &lim_tx).map(|_| ())
                    };
                    Out::Done(probeio::cam_drive(&io, &cam, &check))
                }
                Act::ZeroHome => Out::Done(probeio::zero_home(&io, &|| io.m.has_job())),
                Act::Wcs(w) => {
                    probeio::wcs_select(&io, &w);
                    Out::Done(true)
                }
                Act::WcsSync => {
                    let locked = || io.m.has_job() || io.state() != "Idle";
                    Out::Done(probeio::wcs_sync(&io, &locked))
                }
                Act::MapClear | Act::MapFill => Out::Done(true),
                Act::Warm(r) => Out::Done(crate::warmwin::sequence(&io, &r, &live, &|| cancel.load(Ordering::SeqCst))),
                Act::Lathe(axis, val) => {
                    let a = io.send_and_wait(&format!("G21 G10 L20 P0 {axis}{}", to_fixed(val, 3)), 4000.0, true);
                    io.log(if a.ok { io.tx.tv("lathe.zeroDone", &[("a", axis.to_string()), ("v", to_fixed(val, 3))]) } else { io.tx.t("lathe.zeroFailed") });
                    Out::Done(a.ok)
                }
            }
        });
        self.probe.running = Some(Running { act, rx, h });
    }

    pub(crate) fn warm_spawn(&mut self, r: crate::warmwin::Run, ctx: &egui::Context) {
        self.link.note_tool(true);
        self.probe_spawn(Act::Warm(r), ctx);
    }

    /// Frage vor dem Fahren (confirm() der App)
    fn probe_dialogs(&mut self, ctx: &egui::Context) {
        if let Some((text, act)) = self.probe.confirm.clone() {
            let mut close = false;
            egui::Modal::new(egui::Id::unique("probe-confirm")).show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.add(egui::Label::new(text).wrap());
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(self.tx.t("dlg.cancel")).clicked() {
                        close = true;
                    }
                    // „Höhenkarte löschen“ und „Aus den Nachbarn berechnen“ fahren nichts
                    let label = match act {
                        Act::MapClear => "hm.clear",
                        Act::MapFill => "hm.fill",
                        _ => "rp.start",
                    };
                    if ui.button(RichText::new(self.tx.t(label)).strong()).clicked() {
                        close = true;
                        match act {
                            Act::MapClear => self.hmap_store(None, false),
                            Act::MapFill => {
                                if let (Some(m), on) = crate::hmap::load(&crate::settings::Settings::load()) {
                                    self.hmap_store(Some(&m.filled()), on);
                                }
                            }
                            _ => self.probe_begin(act.clone(), ctx),
                        }
                    }
                });
            });
            if close {
                self.probe.confirm = None;
            }
        }
        if let Some(from) = self.probe.cam_dialog {
            self.cam_dialog(ctx, from);
        }
    }

    // ------------------------------------------------------------------ Maschine → Werkzeug

    pub fn machine_tool_tab(&mut self, ui: &mut egui::Ui) {
        self.probe.load();
        let ctx = ui.ctx().clone();
        self.probe_dialogs(&ctx);
        // only-mill not-ruida not-k40 not-marlin; läuft gerade etwas, bleibt der Bereich stehen
        let mode = self.project.bed_mode(self.project.active);
        let grbl = !matches!(self.proto_now(), "ruida" | "k40" | "marlin");
        if mode == "plasma" && grbl {
            // Plasma: nur die Höhenkarte, gemessen mit dem Brenner
            let t = self.tx.t("hm.title");
            rpsect::show(ui, "hm.title", &t, false, |ui| {
                small(ui, self.tx.t("hm.pl.hint"), MUTED);
                self.probe_live(ui);
                self.hmap_section(ui);
                self.probe_more(ui);
                small(ui, self.tx.t("nat.machUntested"), WARNING);
            });
            return;
        }
        let here = mode == "mill" && grbl;
        if !here && !self.probe.busy() {
            return;
        }
        let t = self.tx.t("pr.title");
        rpsect::show(ui, "pr.title", &t, true, |ui| self.probe_body(ui));
    }

    fn probe_body(&mut self, ui: &mut egui::Ui) {
        // Tasterplatte
        rpsect::sub(ui, &self.tx.t("pr.plateTitle"));
        self.probe_live(ui);
        self.probe_field(ui, "plate", "pr.plate", "pr.plateTip");
        let w = ui.available_width();
        let can = self.link.connected() && !self.probe.busy() && !self.link.has_job();
        let r = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("triangleDown"), &self.tx.t("pr.plateGo"), can);
        if r.on_hover_text(self.tx.t("pr.plateGoTip")).clicked() && self.probe_ready(true) {
            let d = js_num(self.probe.set.get("plate"));
            self.probe.confirm = Some((self.tx.tv("pr.plateConfirm", &[("d", d)]), Act::Plate));
        }
        self.xy_section(ui);
        // Werkzeuglängensensor
        rpsect::sub(ui, &self.tx.t("pr.sensorTitle"));
        self.probe_field(ui, "sx", "pr.sx", "pr.sxTip");
        self.probe_field(ui, "sy", "pr.sy", "pr.syTip");
        if rpsect::wide(ui, &mut self.icons, Some("pin"), &self.tx.t("pr.here"), true).on_hover_text(self.tx.t("pr.hereTip")).clicked() {
            self.probe_here();
        }
        self.probe_field(ui, "sensorH", "pr.sensorH", "pr.sensorHTip");
        self.probe_field(ui, "material", "pr.material", "pr.materialTip");
        let z = self.probe.set.get("sensorH") - self.probe.set.get("material");
        small(ui, self.tx.tv("pr.result", &[("z", to_fixed(z, 2))]), MUTED);
        let r = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("target"), &self.tx.t("pr.sensorGo"), can);
        if r.on_hover_text(self.tx.t("pr.sensorGoTip")).clicked() && self.probe_ready(true) {
            if self.probe.set.get("sensorSet") == 0.0 || self.probe.set.get("sensorSet").is_nan() {
                self.log(self.tx.t("pr.sensorNotSet"));
            } else {
                let s = &self.probe.set;
                let q = self.tx.tv("pr.sensorConfirm", &[("x", js_num(s.get("sx"))), ("y", js_num(s.get("sy"))), ("z", to_fixed(z, 2))]);
                self.probe.confirm = Some((q, Act::Sensor(z)));
            }
        }
        rpsect::sub(ui, &self.tx.t("hm.title"));
        self.hmap_section(ui);
        self.probe_more(ui);
        self.tc_section(ui);
        small(ui, self.tx.t("pr.hint"), MUTED);
        small(ui, self.tx.t("nat.machUntested"), WARNING);
    }

    /// mehr Einstellungen (Suchweg, Tempo, Hochfahren)
    fn probe_more(&mut self, ui: &mut egui::Ui) {
        let t = self.tx.t("pr.more");
        rpsect::more(ui, "pr-more", &t, |ui| {
            for (k, l, t) in [("travel", "pr.travel", "pr.travelTip"), ("fast", "pr.fast", "pr.fastTip"), ("slow", "pr.slow", "pr.slowTip"), ("lift", "pr.lift", "pr.liftTip")] {
                self.probe_field(ui, k, l, t);
            }
        });
    }

    /// Taster live: offen / Kontakt (Pn:P)
    fn probe_live(&mut self, ui: &mut egui::Ui) {
        let on = self.link.connected();
        let c = self.link.watch.snap().pins.contains('P');
        let (text, col) = if !on {
            (self.tx.t("pr.liveOff"), MUTED)
        } else if c {
            (self.tx.t("pr.liveOn"), DANGER)
        } else {
            (self.tx.t("pr.liveOpen"), SUCCESS)
        };
        let w = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 6, BG_INPUT);
        p.rect_stroke(r, 6, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        p.circle_filled(r.left_center() + vec2(12.0, 0.0), 4.5, col);
        p.text(r.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, text, theme::font(9.8, W::Semi), col);
        resp.on_hover_text(self.tx.t("pr.liveTip"));
    }

    /// ein Zahlenfeld der Antast-Einstellungen (übernommen bei Enter/Verlassen, wie „change“ in probew.rs)
    fn probe_field(&mut self, ui: &mut egui::Ui, k: &str, label: &str, tip: &str) {
        let cur = js_num(self.probe.set.get(k));
        let id = egui::Id::unique(("pr-field", k));
        let mut commit = None;
        rpsect::plain_row(ui, &self.tx.t(label), &self.tx.t(tip), |ui| {
            let focused = crate::calcnum::typing(ui, id);
            let b = self.probe.bufs.entry(k.to_string()).or_default();
            if !focused {
                *b = cur.clone();
            }
            let r = ui.add(rpsect::field(b).id(id));
            if r.lost_focus() {
                commit = Some(b.clone());
            }
        });
        if let Some(raw) = commit {
            let v = crate::lathewin::parse_float(&raw);
            if v.is_finite() {
                let val = if k == "lift" { v.clamp(0.0, LIFT_MAX) } else { v };
                self.probe.set.set(k, val);
                if k == "lift" && v > LIFT_MAX {
                    self.log(self.tx.tv("pr.liftMax", &[("mm", js_num(LIFT_MAX))]));
                }
                if k == "sx" || k == "sy" {
                    self.probe.set.set("sensorSet", 1.0);
                }
                self.probe_save();
            }
        }
    }

    pub(crate) fn probe_save(&mut self) {
        if let Err(e) = store(PROBE_KEY, self.probe.set.to_json()) {
            self.log(format!("{} {e}", self.tx.t("log.error")));
        }
    }

    /// „Aktuelle Position als Sensor-Platz“
    fn probe_here(&mut self) {
        let Some(m) = self.link.mpos.filter(|_| self.link.connected()) else {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        };
        let sx = crate::lathewin::parse_float(&to_fixed(m[0], 3));
        let sy = crate::lathewin::parse_float(&to_fixed(m[1], 3));
        self.probe.set.set("sx", sx);
        self.probe.set.set("sy", sy);
        self.probe.set.set("sensorSet", 1.0);
        self.probe_save();
        self.log(self.tx.tv("pr.hereDone", &[("x", js_num(sx)), ("y", js_num(sy))]));
    }

    // ------------------------------------------------------------------ Höhenkarte (probew.rs: pr-map-*)

    fn hmap_section(&mut self, ui: &mut egui::Ui) {
        for (k, l, t) in [("mx", "hm.mx", "hm.mxTip"), ("my", "hm.my", "hm.myTip"), ("mnx", "hm.mnx", "hm.mnxTip"), ("mny", "hm.mny", "hm.mnyTip"), ("hop", "hm.hop", "hm.hopTip")] {
            self.probe_field(ui, k, l, t);
        }
        for (k, l, t) in [("mzero", "hm.mzero", "hm.mzeroTip"), ("mcheck", "hm.check", "hm.checkTip")] {
            let mut on = self.probe.set.get(k) != 0.0;
            if rpsect::check(ui, &self.tx.t(l), &mut on, true).on_hover_text(self.tx.t(t)).changed() {
                self.probe.set.set(k, if on { 1.0 } else { 0.0 });
                self.probe_save();
            }
        }
        let running = self.probe.running.as_ref().is_some_and(|r| r.act.mapping());
        let w = ui.available_width();
        // während des Abtastens = „Abtasten stoppen“ (endet vor dem nächsten Punkt; Stopp in der Job-Leiste hält sofort an)
        let can = running || (self.link.connected() && !self.probe.busy() && !self.link.has_job());
        let label = if running { self.tx.t("hm.stop") } else { self.tx.t("hm.go") };
        let r = theme::text_button(ui, &mut self.icons, if running { Btn::Danger } else { Btn::Secondary }, Slot::Flow(vec2(w, 26.0)), Some(if running { "stop" } else { "surface" }), &label, can);
        if r.on_hover_text(self.tx.t("hm.goTip")).clicked() {
            self.hmap_go(running);
        }
        let (map, on) = crate::hmap::load(&crate::settings::Settings::load());
        match &map {
            None => small(ui, self.tx.t("hm.none"), MUTED),
            Some(m) => {
                let odd = m.doubts();
                hmap_picture(ui, m, &odd);
                small(ui, crate::hmap::info(m, &self.tx), MUTED);
                self.hmap_odd(ui, m, &odd, can && !running);
                if m.plasma != (self.project.bed_mode(self.project.active) == "plasma") {
                    small(ui, self.tx.t(if m.plasma { "hm.pl.onlyPlasma" } else { "hm.pl.onlyMill" }), WARNING);
                }
            }
        }
        let mut use_it = on;
        let r = rpsect::check(ui, &self.tx.t("hm.use"), &mut use_it, map.is_some()).on_hover_text(self.tx.t("hm.useTip"));
        if r.changed() {
            self.hmap_store(map.as_ref(), use_it);
        }
        // runde Fläche: gilt für die Karte hier und für die nächste
        let mut round = map.as_ref().map_or(self.probe.set.get("msmooth") != 0.0, |m| m.smooth);
        if rpsect::check(ui, &self.tx.t("hm.smooth"), &mut round, !running).on_hover_text(self.tx.t("hm.smoothTip")).changed() {
            self.probe.set.set("msmooth", if round { 1.0 } else { 0.0 });
            self.probe_save();
            if let Some(m) = &map {
                self.hmap_store(Some(&crate::hmap::Map { smooth: round, ..m.clone() }), use_it);
            }
        }
        if rpsect::wide(ui, &mut self.icons, Some("delete"), &self.tx.t("hm.clear"), map.is_some() && !running).clicked() {
            self.probe.confirm = Some((self.tx.t("hm.clearConfirm"), Act::MapClear));
        }
    }

    /// Auffällige Punkte: welche, wie weit daneben, und was man tun kann (`can` = Maschine frei und verbunden)
    fn hmap_odd(&mut self, ui: &mut egui::Ui, m: &crate::hmap::Map, odd: &[crate::heightmap::Doubt], can: bool) {
        if odd.is_empty() {
            return;
        }
        for d in odd.iter().take(3) {
            let (x, y) = m.place(d.at);
            let k = if d.off > 0.0 { "hm.doubtHigh" } else { "hm.doubtLow" };
            let mut t = self.tx.tv(k, &[("k", crate::hmap::number(m.nx, d.at).to_string()), ("x", to_fixed(x, 1)), ("y", to_fixed(y, 1)), ("d", to_fixed(d.off.abs(), 2))]);
            if m.again.contains(&d.at) {
                t = format!("{t} {}", self.tx.t("hm.doubtTwice"));
            }
            small(ui, t, WARNING);
        }
        if odd.len() > 3 {
            small(ui, self.tx.tv("hm.doubtMore", &[("n", (odd.len() - 3).to_string())]), WARNING);
        }
        small(ui, self.tx.t("hm.doubtHint"), MUTED);
        if rpsect::wide(ui, &mut self.icons, Some("surface"), &self.tx.t("hm.again"), can).on_hover_text(self.tx.t("hm.againTip")).clicked()
            && self.probe_ready(true)
            && self.hmap_here(self.link.watch.snap().wpos).is_some()
        {
            let mut q = self.tx.tv("hm.againConfirm", &[("n", odd.len().to_string())]);
            if m.plasma {
                q = format!("{q}\n\n{}", self.tx.t("hm.pl.confirm"));
            }
            self.probe.confirm = Some((q, Act::MapAgain));
        }
        if rpsect::wide(ui, &mut self.icons, None, &self.tx.t("hm.fill"), !self.probe.busy()).on_hover_text(self.tx.t("hm.fillTip")).clicked() {
            self.probe.confirm = Some((self.tx.t("hm.fillConfirm"), Act::MapFill));
        }
    }

    /// Die Karte, wenn der Fräser über ihrem ersten Punkt steht; sonst sagt die Konsole, wohin er muss
    fn hmap_here(&mut self, wpos: [f64; 3]) -> Option<crate::hmap::Map> {
        let m = crate::hmap::load(&crate::settings::Settings::load()).0?;
        if crate::hmap::at_first(&m, wpos) {
            return Some(m);
        }
        self.log(self.tx.tv("hm.againWhere", &[("x", to_fixed(m.x0, 1)), ("y", to_fixed(m.y0, 1))]));
        None
    }

    /// Klick auf „Oberfläche abtasten“ / „Abtasten stoppen“ (pr-map-go in probew.rs)
    fn hmap_go(&mut self, running: bool) {
        if running {
            self.probe.map_cancel.store(true, Ordering::SeqCst);
            self.log(self.tx.t("hm.cancelling"));
            return;
        }
        if !self.probe_ready(true) {
            return;
        }
        let Some(g) = crate::hmap::grid(&self.probe.set) else {
            self.log(self.tx.tv("hm.badInput", &[("max", js_num(crate::hmap::MAP_MAX))]));
            return;
        };
        // Plasma: Der Schalter am Brennerhalter löst erst aus, wenn der Brenner schon etwas eingefedert ist
        let plasma = self.project.bed_mode(self.project.active) == "plasma";
        let shift = crate::settings::Settings::load().json("cnc_craft_plasma_settings").map_or(0.0, |s| crate::twosided::js_to_number(s.get("probeOffset")));
        (self.probe.set.plasma, self.probe.set.zero) = (plasma, if plasma && shift.is_finite() { shift } else { 0.0 });
        let s = &self.probe.set;
        let mut q = self.tx.tv("hm.confirm", &[("n", js_num(g.0 * g.1)), ("w", js_num(s.get("mx"))), ("h", js_num(s.get("my"))), ("hop", js_num(g.4))]);
        if s.get("mcheck") != 0.0 && g.0 > 2.0 && g.1 > 2.0 {
            q = format!("{q}\n\n{}", self.tx.t("hm.confirmCheck"));
        }
        if plasma {
            q = format!("{q}\n\n{}", self.tx.t("hm.pl.confirm"));
        }
        self.probe.confirm = Some((q, Act::Map(g.0, g.1, g.2, g.3, g.4)));
    }

    /// Abtasten fertig: neue Karte speichern und einschalten (setHeightMap + setHeightMapEnabled(true)). Nur einzelne Punkte
    /// neu gemessen: ob sie beim Senden gilt, bleibt wie eingestellt
    fn hmap_done(&mut self, m: Option<crate::hmap::Map>, again: bool) {
        if let Some(m) = m {
            let on = !again || crate::hmap::load(&crate::settings::Settings::load()).1;
            self.hmap_store(Some(&m), on);
        }
    }

    fn hmap_store(&mut self, m: Option<&crate::hmap::Map>, on: bool) {
        if let Err(e) = crate::hmap::store(m, on) {
            self.log(format!("{} {e}", self.tx.t("log.error")));
        }
    }

    // ------------------------------------------------------------------ X/Y antasten

    fn xy_section(&mut self, ui: &mut egui::Ui) {
        rpsect::sub(ui, &self.tx.t("xyp.title"));
        let running = self.probe.running.as_ref().is_some_and(|r| r.act == Act::Xy);
        let w = ui.available_width();
        // Art
        let mut pick: Option<&str> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for k in probeio::XY_KINDS {
                let on = self.probe.xy.kind == k;
                let r = ui.add_enabled(!running, egui::Button::new(RichText::new(self.tx.t(&format!("xyp.kind.{k}"))).font(theme::font(9.4, W::Semi))).selected(on));
                if r.on_hover_text(self.tx.t(&format!("xyp.kind.{k}Tip"))).clicked() {
                    pick = Some(k);
                }
            }
        });
        if let Some(k) = pick {
            self.probe.xy.kind = k.into();
            self.probe.sides = Sides::default();
            self.probe.xy_result.clear();
            self.xy_save();
        }
        let kind = self.probe.xy.kind.clone();
        small(ui, self.tx.t(&format!("xyp.hint.{kind}")), MUTED);
        // Ecke oder Seite
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            if kind == "outer" || kind == "inner" || kind == "turn" {
                for (key, cx, cy) in [("bl", -1.0, 1.0), ("br", 1.0, 1.0), ("fl", -1.0, -1.0), ("fr", 1.0, -1.0)] {
                    let on = self.probe.xy.cx == cx && self.probe.xy.cy == cy;
                    if ui.add_enabled(!running, egui::Button::new(self.tx.t(&format!("xyp.corner.{key}"))).selected(on)).clicked() {
                        (self.probe.xy.cx, self.probe.xy.cy) = (cx, cy);
                    }
                }
            } else if kind == "edge" || kind == "part" {
                for d in ["xp", "xn", "yp", "yn"] {
                    let on = self.probe.xy.dir == d;
                    let mut t = self.tx.t(&format!("xyp.side.{}", probeio::side_of(d)));
                    if kind == "part" && self.probe.sides.count() > 0 && [("xp", "left"), ("xn", "right"), ("yp", "front"), ("yn", "back")].iter().any(|(x, s)| *x == d && side_done(&self.probe.sides, s)) {
                        t = format!("{t} ✓");
                    }
                    if ui.add_enabled(!running, egui::Button::new(t).selected(on)).clicked() {
                        self.probe.xy.dir = d.into();
                    }
                }
            }
        });
        // Felder
        let x_dir = self.probe.xy.dir.starts_with('x');
        let mut rows: Vec<(&str, &str, &str)> = vec![("tip", "xyp.tip", "xyp.tipTip")];
        if kind == "outer" || kind == "edge" || kind == "part" {
            rows.push(("side", "xyp.side", "xyp.sideTip"));
        }
        rows.push(("search", "xyp.search", "xyp.searchTip"));
        if kind == "outer" || kind == "turn" {
            rows.push(("along", "xyp.along", "xyp.alongTip"));
        }
        if kind == "turn" {
            rows.push(("span", "xyp.span", "xyp.spanTip"));
        }
        if kind != "edge" || x_dir {
            rows.push(("vx", "xyp.vx", "xyp.vxTip"));
        }
        if kind != "edge" || !x_dir {
            rows.push(("vy", "xyp.vy", "xyp.vyTip"));
        }
        for (k, l, t) in rows {
            self.xy_field(ui, k, l, t, running);
        }
        if kind == "part" && self.probe.sides.count() > 0 && !running && rpsect::wide(ui, &mut self.icons, None, &self.tx.t("xyp.reset"), true).clicked() {
            self.probe.sides = Sides::default();
            self.probe.xy_result.clear();
        }
        let label = if running { self.tx.t("xyp.stop") } else { self.tx.t("xyp.go") };
        let can = running || (self.link.connected() && !self.probe.busy() && !self.link.has_job());
        let r = theme::text_button(ui, &mut self.icons, if running { Btn::Danger } else { Btn::Secondary }, Slot::Flow(vec2(w, 26.0)), Some(if running { "stop" } else { "target" }), &label, can);
        if r.on_hover_text(self.tx.t("xyp.goTip")).clicked() {
            self.xy_go(running);
        }
        if !self.probe.xy_result.is_empty() {
            small(ui, self.probe.xy_result.clone(), TEXT);
        }
    }

    fn xy_field(&mut self, ui: &mut egui::Ui, k: &str, label: &str, tip: &str, running: bool) {
        let o = &self.probe.xy;
        let cur = js_num(match k {
            "tip" => o.tip,
            "side" => o.side,
            "search" => o.search,
            "along" => o.along,
            "span" => o.span,
            "vx" => o.vx,
            _ => o.vy,
        });
        let id = egui::Id::unique(("xyp-field", k));
        let mut commit = None;
        rpsect::plain_row(ui, &self.tx.t(label), &self.tx.t(tip), |ui| {
            let focused = crate::calcnum::typing(ui, id);
            let b = self.probe.bufs.entry(format!("xy-{k}")).or_default();
            if !focused {
                *b = cur.clone();
            }
            let r = ui.add_enabled(!running, rpsect::field(b).id(id));
            if r.lost_focus() {
                commit = Some(b.clone());
            }
        });
        if let Some(raw) = commit {
            self.probe.xy.set_field(k, crate::lathewin::parse_float(&raw));
            self.xy_save();
        }
    }

    fn xy_save(&mut self) {
        if let Err(e) = store(XY_KEY, self.probe.xy.to_json()) {
            self.log(format!("{} {e}", self.tx.t("log.error")));
        }
    }

    /// Klick auf „Antasten“ / „Antasten stoppen“ (go_click in xyprobew.rs)
    fn xy_go(&mut self, running: bool) {
        if running {
            self.machine_stop();
            return;
        }
        if !self.probe_ready(true) {
            return;
        }
        // Spindel läuft: ein drehender Fräser darf nirgends angetastet werden
        let s = self.link.watch.snap();
        let spinning = match &s.acc {
            Some(a) => a.contains('S') || a.contains('C'),
            None => s.spindle > 0.0,
        };
        if spinning {
            self.log(self.tx.t("xyp.spindleOn"));
            return;
        }
        let o = &self.probe.xy;
        let key = match o.kind.as_str() {
            "outer" => "xyp.confirm.outer",
            "inner" => "xyp.confirm.inner",
            "hole" => "xyp.confirm.hole",
            "turn" => "xyp.confirm.turn",
            _ => "xyp.confirm.edge",
        };
        let wh = if o.kind == "outer" || o.kind == "inner" || o.kind == "turn" {
            self.tx.t(&format!("xyp.corner.{}{}", if o.cy < 0.0 { "f" } else { "b" }, if o.cx < 0.0 { "l" } else { "r" }))
        } else {
            self.tx.t(&format!("xyp.side.{}", probeio::side_of(&o.dir)))
        };
        let q = format!(
            "{}\n\n{}",
            self.tx.tv(key, &[("s", js_num(o.search)), ("a", js_num(o.along)), ("tip", js_num(o.tip)), ("where", wh), ("d", js_num(o.span))]),
            self.tx.t("xyp.confirm.z")
        );
        self.probe.confirm = Some((q, Act::Xy));
    }

    // ------------------------------------------------------------------ Maschine → Fahren: Nullpunkte

    /// unter „Status & Position“: Nullfahrt, Koordinatensystem, Drehbank-Nullpunkt, Kamera-Nullpunkt
    pub fn machine_zero_parts(&mut self, ui: &mut egui::Ui) {
        self.probe.load();
        let ctx = ui.ctx().clone();
        self.probe_dialogs(&ctx);
        if self.project.bed_mode(self.project.active) == "lathe" {
            self.lathe_zero(ui, &ctx);
        } else {
            self.cam_section(ui);
        }
    }

    /// „Nullfahrt“ unter den Knöpfen, über die ganze Breite (m-zero-home)
    pub fn zero_home_button(&mut self, ui: &mut egui::Ui) {
        let can = self.link.connected() && !self.probe.busy();
        let w = ui.available_width();
        let r = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 24.0)), Some("home"), &self.tx.t("m.zeroHome"), can);
        if r.on_hover_text(self.tx.t("m.zeroHomeTip")).clicked() {
            self.zero_home_click(&ui.ctx().clone());
        }
    }

    /// Zeile „Koordinatensystem“ (wcsRow)
    pub fn wcs_line(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.wcs_row(ui, &ctx);
    }

    fn zero_home_click(&mut self, ctx: &egui::Context) {
        if self.project.bed_mode(self.project.active) == "lathe" {
            self.log(self.tx.t("lathe.noMove"));
            return;
        }
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        if self.link.has_job() {
            self.log(self.tx.t("m.why.job running"));
            return;
        }
        if self.probe.busy() {
            self.log(self.tx.t("pr.running"));
            return;
        }
        self.probe_spawn(Act::ZeroHome, ctx);
    }

    /// Koordinatensystem G54–G59 und „Nullpunkt hier“ (wcs_panel_init)
    fn wcs_row(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let head = self.link.state.split(':').next().unwrap_or("").to_string();
        let locked = !self.link.connected() || self.link.has_job() || self.probe.busy() || head != "Idle";
        let shown = if self.link.connected() { self.link.watch.wcs().0 } else { String::new() };
        let mut chosen: Option<String> = None;
        let mut zero = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new(self.tx.t("wcs.label")).font(theme::font(9.75, W::Regular)).color(MUTED)).on_hover_text(self.tx.t("wcs.tip"));
            ui.add_enabled_ui(!locked, |ui| {
                rpsect::combo("m-wcs")
                    .selected_text(rpsect::combo_text(if shown.is_empty() { "—".to_string() } else { shown.clone() }))
                    .width(70.0)
                    .show_ui(ui, |ui| {
                        for w in ["G54", "G55", "G56", "G57", "G58", "G59"] {
                            if ui.selectable_label(shown == w, w).clicked() {
                                chosen = Some(w.into());
                            }
                        }
                    });
                let t = self.tx.t("wcs.zero");
                if rpsect::wide(ui, &mut self.icons, None, &t, !locked).on_hover_text(self.tx.t("wcs.zeroTip")).clicked() {
                    zero = true;
                }
            });
        });
        if let Some(w) = chosen {
            self.probe_spawn(Act::Wcs(w), ctx);
        }
        if zero && !locked {
            let line = crate::rules::zero_command("XYZ");
            self.log(format!("> {line}"));
            if let Err(e) = self.link.send(&line) {
                self.log(format!("{} {e}", self.tx.t("log.error")));
            }
        }
    }

    /// Drehbank: Nullpunkt setzen, es fährt nichts (latheZero in lathePanel.ts)
    fn lathe_zero(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let t = self.tx.t("lathe.zero");
        rpsect::show(ui, "lathe.zero", &t, true, |ui| self.lathe_zero_body(ui, ctx));
    }

    fn lathe_zero_body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        small(ui, self.tx.t("lathe.zeroHint"), MUTED);
        let mut go: Option<char> = None;
        for (axis, label, tip) in [('X', "lathe.zeroX", "lathe.zeroXTip"), ('Z', "lathe.zeroZ", "lathe.zeroZTip")] {
            rpsect::plain_row(ui, &self.tx.t(label), &self.tx.t(tip), |ui| {
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(28.0, rpsect::FIELD_H)), None, &axis.to_string(), true).clicked() {
                    go = Some(axis);
                }
                let b = if axis == 'X' { &mut self.probe.lathe_x } else { &mut self.probe.lathe_z };
                ui.add(rpsect::field(b));
            });
        }
        let Some(axis) = go else { return };
        let raw = if axis == 'X' { &self.probe.lathe_x } else { &self.probe.lathe_z };
        let v = crate::lathewin::parse_float(raw);
        if !v.is_finite() || (axis == 'X' && !(v > 0.0)) {
            self.log(self.tx.t("lathe.zeroBad"));
            return;
        }
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        if self.probe.busy() {
            self.log(self.tx.t("pr.running"));
            return;
        }
        let st = self.link.watch.snap().state;
        if self.link.has_job() || ["Run", "Jog", "Home", "Alarm"].iter().any(|s| st.starts_with(s)) {
            self.log(self.tx.tv("m.jogNotIdle", &[("s", st)]));
            return;
        }
        let out = crate::settings::Settings::load().json(crate::lathewin::KEY).map(|v| crate::latheset::clean(&v)).unwrap_or_else(|| crate::latheset::clean(&json!({})));
        let o = &out["out"];
        let mode = o["xMode"].as_str().unwrap_or("radius");
        let sign = o["xSign"].as_f64().unwrap_or(1.0);
        let val = if axis == 'X' { (if mode == "dia" || mode == "g7" { v } else { v / 2.0 }) * sign } else { v };
        self.probe_spawn(Act::Lathe(axis, val), ctx);
    }

    // ------------------------------------------------------------------ Kamera-Nullpunkt (Bild: camwin.rs)

    fn cam_section(&mut self, ui: &mut egui::Ui) {
        let t = self.tx.t("camz.set");
        rpsect::show(ui, "camz.set", &t, true, |ui| self.cam_body(ui));
    }

    fn cam_body(&mut self, ui: &mut egui::Ui) {
        self.cam_picture(ui);
        // Abstand und Fahrt: not-ruida not-k40 not-marlin (camzerow.rs). Läuft gerade eine Fahrt, bleibt ihr Stopp-Knopf da
        if matches!(self.proto_now(), "ruida" | "k40" | "marlin") && !self.probe.busy() {
            return;
        }
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.tx.t("camz.offset")).font(theme::font(9.6, W::Regular)).color(MUTED)).on_hover_text(self.tx.t("camz.offTip"));
            for (i, a) in ["X", "Y"].iter().enumerate() {
                let cur = [self.probe.off.0, self.probe.off.1][i].map(js_num).unwrap_or_default();
                let id = egui::Id::unique(("camz-off", i));
                let focused = crate::calcnum::typing(ui, id);
                let b = self.probe.bufs.entry(format!("cam{i}")).or_default();
                if !focused {
                    *b = cur;
                }
                ui.label(*a);
                let r = ui.add(rpsect::field_w(b, 52.0).id(id));
                if r.lost_focus() {
                    let v = crate::cameraoffset::parse_offset_value(Some(&Value::String(b.clone())));
                    if i == 0 {
                        self.probe.off.0 = v;
                    } else {
                        self.probe.off.1 = v;
                    }
                    changed = true;
                }
            }
        });
        if changed {
            self.probe.cam["offX"] = self.probe.off.0.map_or(Value::Null, |v| json!(v));
            self.probe.cam["offY"] = self.probe.off.1.map_or(Value::Null, |v| json!(v));
            if let Err(e) = store(probeio::CAM_KEY, self.probe.cam.to_string()) {
                self.log(format!("{} {e}", self.tx.t("log.error")));
            }
        }
        let problem = crate::cameraoffset::offset_problem(self.probe.off.0, self.probe.off.1);
        if !problem.is_empty() {
            small(ui, format!("⚠ {}", self.tx.t(&format!("camz.warn.{problem}"))), WARNING);
        }
        let w = ui.available_width();
        let driving = self.probe.running.as_ref().is_some_and(|r| r.act == Act::CamDrive);
        let label = self.tx.t(if driving { "camz.stop" } else { "camz.set" });
        let why = self.cam_block();
        self.cam_measure(ui, why, driving);
        let r = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some(if driving { "stop" } else { "camera" }), &label, driving || why.is_empty());
        let r = if why.is_empty() || driving { r.on_hover_text(self.tx.t("camz.setTip")) } else { r.on_disabled_hover_text(self.tx.t(&format!("camz.why.{why}"))) };
        if r.clicked() {
            if driving {
                self.machine_stop();
            } else {
                self.probe.cam_drive = false;
                self.probe.cam_dialog = Some(self.link.watch.snap().mpos);
            }
        }
    }

    /// zero_block_reason (cameraoffset.rs)
    fn cam_block(&self) -> &'static str {
        let s = self.link.watch.snap();
        let m = json!({
            "connected": self.link.connected(),
            "protocol": if self.link.firmware.as_deref().is_some_and(|f| f.starts_with("Marlin")) { "marlin" } else { "grbl" },
            "jobActive": self.link.has_job(),
            "state": s.state,
            "otherBusy": self.probe.busy(),
        });
        crate::cameraoffset::zero_block_reason(&m)
    }

    /// Fenster „Kamera-Nullpunkt setzen“: ohne Fahrt (Standard) oder mit Fahrt (Weg wird gezeigt)
    fn cam_dialog(&mut self, ctx: &egui::Context, from: [f64; 3]) {
        let s = self.link.watch.snap();
        let (ox, oy) = self.probe.off;
        let problem = crate::cameraoffset::offset_problem(ox, oy);
        let top = crate::cameraoffset::top_z_from_settings(&|k| self.link.settings.get(k).cloned());
        let plan = match (ox, oy) {
            (Some(ox), Some(oy)) => Some(probeio::cam_plan(&CamIn { ox, oy, top_z: top, bed: (self.project.bed[0], self.project.bed[1]) }, s.mpos, s.wpos)),
            _ => None,
        };
        let can_drive = plan.as_ref().is_some_and(|p| p["dist"].as_f64().unwrap_or(0.0) > 0.0 && p["outside"].as_array().is_none_or(|a| a.is_empty()));
        let wcs = {
            let w = self.link.watch.wcs().0;
            if w.is_empty() { self.tx.t("camz.activeWcs") } else { w }
        };
        let (mut close, mut ok) = (false, false);
        let mm = |v: f64| to_fixed(if v == 0.0 { 0.0 } else { v }, 3);
        let signed = |v: f64| if v > 0.0 { format!("+{}", mm(v)) } else { mm(v) };
        egui::Modal::new(egui::Id::unique("camz-dialog")).show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.label(RichText::new(self.tx.t("camz.set")).font(theme::font(12.0, W::Bold)).color(TEXT));
            ui.add(egui::Label::new(self.tx.tv("camz.dlg.intro", &[("wcs", wcs.clone())])).wrap());
            if !problem.is_empty() {
                ui.add(egui::Label::new(RichText::new(format!("⚠ {}", self.tx.t(&format!("camz.warn.{problem}")))).color(WARNING)).wrap());
            }
            if let (Some(ox), Some(oy), Some(p)) = (ox, oy, &plan) {
                ui.add_space(6.0);
                ui.radio_value(&mut self.probe.cam_drive, false, RichText::new(self.tx.t("camz.dlg.stay")).strong());
                small(ui, format!("{}\n{}", self.tx.t("camz.dlg.stayHint"), crate::cameraoffset::zero_at_crosshair_command(ox, oy)), MUTED);
                ui.add_enabled_ui(can_drive, |ui| {
                    ui.radio_value(&mut self.probe.cam_drive, true, RichText::new(self.tx.t("camz.dlg.drive")).strong());
                });
                let lift = p["lift"].as_f64().unwrap_or(0.0);
                let lift_t = if lift > 0.0 { self.tx.tv("camz.dlg.lift", &[("lift", mm(lift))]) } else { self.tx.t("camz.dlg.noLift") };
                let path = self.tx.tv(
                    "camz.dlg.path",
                    &[("dx", signed(p["dx"].as_f64().unwrap_or(0.0))), ("dy", signed(p["dy"].as_f64().unwrap_or(0.0))), ("dist", mm(p["dist"].as_f64().unwrap_or(0.0)))],
                );
                small(ui, format!("{lift_t}\n{path}\n{}", p["zeroCmd"].as_str().unwrap_or("")), MUTED);
                if p["outside"].as_array().is_some_and(|a| !a.is_empty()) {
                    small(ui, self.tx.t("camz.dlg.outside"), WARNING);
                }
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(self.tx.t("camz.cancel")).clicked() {
                    close = true;
                }
                if plan.is_some() {
                    let t = self.tx.t(if self.probe.cam_drive { "camz.dlg.okDrive" } else { "camz.dlg.okStay" });
                    if ui.button(RichText::new(t).strong().color(ACCENT)).clicked() {
                        ok = true;
                    }
                }
            });
        });
        if !(close || ok) {
            return;
        }
        self.probe.cam_dialog = None;
        if !ok {
            return;
        }
        // Zwischendurch könnte etwas gefahren sein: dann stimmt der angezeigte Weg nicht mehr
        let now = self.link.watch.snap().mpos;
        if (now[0] - from[0]).abs() > 0.01 || (now[1] - from[1]).abs() > 0.01 {
            self.log(self.tx.t("camz.log.moved"));
            return;
        }
        let why = self.cam_block();
        if !why.is_empty() {
            self.log(self.tx.t(&format!("camz.why.{why}")));
            return;
        }
        if self.probe.cam_drive && can_drive {
            self.probe_begin(Act::CamDrive, ctx);
        } else {
            self.probe_spawn(Act::CamStay, ctx);
        }
    }
}

fn side_done(s: &Sides, k: &str) -> bool {
    match k {
        "left" => s.left.is_some(),
        "right" => s.right.is_some(),
        "front" => s.front.is_some(),
        _ => s.back.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use crate::texts::{Texts, LANGS};

    #[test]
    fn texts_exist_in_every_language() {
        let keys = [
            "hm.title", "hm.mx", "hm.mxTip", "hm.my", "hm.myTip", "hm.mnx", "hm.mnxTip", "hm.mny", "hm.mnyTip", "hm.hop", "hm.hopTip", "hm.mzero", "hm.mzeroTip",
            "hm.go", "hm.goTip", "hm.stop", "hm.use", "hm.useTip", "hm.clear", "hm.clearConfirm", "hm.none", "hm.info", "hm.cancelling", "hm.cancelled",
            "hm.badInput", "hm.confirm", "hm.start", "hm.point", "hm.failedAt", "hm.done", "hm.bigSpread", "hm.zeroHint", "hm.applied", "hm.outside", "hm.refused",
            "pr.title", "pr.hint", "pr.plateTitle", "pr.plate", "pr.plateTip", "pr.plateGo", "pr.plateGoTip", "pr.plateConfirm", "pr.sensorTitle", "pr.sx", "pr.sxTip",
            "pr.sy", "pr.syTip", "pr.here", "pr.hereTip", "pr.hereDone", "pr.sensorH", "pr.sensorHTip", "pr.material", "pr.materialTip", "pr.result", "pr.sensorGo",
            "pr.sensorGoTip", "pr.sensorConfirm", "pr.sensorNotSet", "pr.more", "pr.travel", "pr.travelTip", "pr.fast", "pr.fastTip", "pr.slow", "pr.slowTip",
            "pr.lift", "pr.liftTip", "pr.liftMax", "pr.liveOff", "pr.liveOn", "pr.liveOpen", "pr.liveTip", "pr.grblOnly", "pr.alreadyTriggered", "pr.running",
            "pr.failed", "pr.noContact", "pr.plateStart", "pr.plateDone", "pr.sensorStart", "pr.sensorDone", "pr.guardNoStop", "pr.guardWrongDir", "pr.unlockHint",
            "pr.phaseSearch", "pr.phaseMeasure", "pr.phaseLift", "pr.phaseTravel", "pr.phaseNoLift", "pr.unstable", "pr.glitch", "pr.tooManyGlitches",
            "xyp.title", "xyp.tip", "xyp.side", "xyp.search", "xyp.along", "xyp.vx", "xyp.vy", "xyp.go", "xyp.goTip", "xyp.stop", "xyp.reset", "xyp.running",
            "xyp.spindleOn", "xyp.confirm.z", "xyp.sideOk", "xyp.doneMid", "xyp.doneEdge", "xyp.doneHole", "xyp.doneCorner", "xyp.doneTurn", "xyp.doneStraight", "xyp.span", "xyp.spanTip", "xyp.confirm.turn", "xyp.err.turnFar", "m.zeroHome", "m.zeroHomeTip",
            "m.zeroHomeDone", "m.zeroHomeFail", "m.why.job running", "lathe.noMove", "m.unlockFirst", "wcs.label", "wcs.tip", "wcs.zero", "wcs.zeroTip",
            "wcs.selected", "wcs.failed", "wcs.restored", "lathe.zero", "lathe.zeroHint", "lathe.zeroX", "lathe.zeroXTip", "lathe.zeroZ", "lathe.zeroZTip",
            "lathe.zeroBad", "lathe.zeroDone", "lathe.zeroFailed", "camz.set", "camz.setTip", "camz.stop", "camz.offset", "camz.offTip", "camz.cancel",
            "camz.activeWcs", "camz.dlg.intro", "camz.dlg.stay", "camz.dlg.stayHint", "camz.dlg.drive", "camz.dlg.lift", "camz.dlg.noLift", "camz.dlg.path",
            "camz.dlg.outside", "camz.dlg.okStay", "camz.dlg.okDrive", "camz.log.done", "camz.log.failed", "camz.log.moved", "camz.log.notArrived",
            "camz.warn.unset", "camz.warn.zero", "camz.why.notConnected", "camz.why.notGrbl", "camz.why.job", "camz.why.alarm", "camz.why.busy",
            "camz.why.notIdle", "lim.notHomed", "lim.noSettings", "lim.unknownPos", "lim.over", "lim.span", "scl.cancelled", "rp.start", "dlg.cancel",
            "nat.pr.limits", "nat.camz.unsafe", "hm.check", "hm.checkTip", "hm.smooth", "hm.smoothTip", "hm.confirmCheck", "hm.recheck", "hm.recheckPoint",
            "hm.recheckFail", "hm.doubtLeft", "hm.doubtHigh", "hm.doubtLow", "hm.doubtTwice", "hm.doubtMore", "hm.doubtHint", "hm.again", "hm.againTip",
            "hm.againConfirm", "hm.againWhere", "hm.againStart", "hm.againDone", "hm.fill", "hm.fillTip", "hm.fillConfirm",
        ];
        for k in crate::probeio::XY_KINDS {
            for l in LANGS {
                let t = Texts::new(l.0);
                for x in [format!("xyp.kind.{k}"), format!("xyp.kind.{k}Tip"), format!("xyp.hint.{k}")] {
                    assert!(t.has(&x), "{}: {x}", l.0);
                }
            }
        }
        for (lang, _) in LANGS {
            let t = Texts::new(lang);
            for k in keys {
                assert!(t.has(k), "{lang}: {k}");
            }
            for c in ["aborted", "lost", "alarm", "jog", "noContact", "contactOnWay", "stuck", "unstable", "timeout", "size"] {
                assert!(t.has(&format!("xyp.err.{c}")), "{lang}: xyp.err.{c}");
            }
            for c in ["fl", "fr", "bl", "br"] {
                assert!(t.has(&format!("xyp.corner.{c}")), "{lang}");
            }
            for c in ["left", "right", "front", "back"] {
                assert!(t.has(&format!("xyp.side.{c}")), "{lang}");
            }
        }
    }
}
