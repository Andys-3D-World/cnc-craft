//! FESTE SPANNPLÄTZE IM PROBESTÜCK (Auftrag → Material) – wie src-ui/placesw.rs (Liste, Info-Zeilen, Fenster „Platz“) und
//! src-ui/placesh.rs (Sperrgrund, „Nullpunkt hierher“, „Backen einfügen“). Gerechnet wird nur in places.rs der App (hier
//! unverändert eingebunden), gespeichert wie placesStore.ts unter `cnc_craft_places` / `cnc_craft_place_active_<art>` –
//! im Probestück in trial-settings.json (natstore.rs).
//!
//! SICHERHEIT (.claude/skills/machine-safety) – nicht an einer echten Maschine ausprobiert:
//!  - „Nullpunkt hierher“ setzt nur X/Y mit einem G10 L20. Es FÄHRT NICHTS, Z bleibt (wie die App). Daher gibt es hier
//!    weder eine Z-Fahrt noch einen Weg, der gegen die Maschinengrenzen geprüft werden müsste.
//!  - Erst die Sperrgründe (zero_blocked aus places.rs: verbunden, GRBL, keine Drehachse, nicht Rückseite, Leerlauf ohne
//!    Job/Antasten/Werkzeugwechsel, referenziert, mm), dann die Rückfrage, danach alles noch einmal (gleicher Platz,
//!    gleiche Verbindung, gleicher Nullpunkt). Ein Stopp seit dem Klick beendet den Ablauf; vor jeder Zeile wird der
//!    Stopp-Zähler geprüft (probeio.rs), nach einem Stopp geht nichts mehr hinaus.
//!  - Anders als die App: die Rückseite (zweiseitig) zählt hier nie als gewählt – das Probestück zeigt immer die Vorderseite.
use crate::jsmath::to_fixed;
use crate::places::{self, BlockIn, Place, Rect, XY};
use crate::probeio::Pio;
use crate::settings::Settings;
use crate::stockplate::Plate;
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{MUTED, SUCCESS, WARNING};
use crate::App;
use eframe::egui::{self, vec2, RichText};
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const KEY: &str = "cnc_craft_places";
pub fn active_key(mode: &str) -> String {
    format!("cnc_craft_place_active_{mode}")
}
const WCS: [&str; 6] = ["G54", "G55", "G56", "G57", "G58", "G59"];
/// so lange wird auf `$$` gewartet (sendAndWait("$$", 5000) in placesh.rs)
const READ_WAIT: Duration = Duration::from_secs(5);
/// Werkstück-Pixel je mm (MM_TO_PIXEL der App)
const K: f64 = 2.0;

/// was nach dem Lesen von `$$` geschieht
#[derive(Clone, Debug, PartialEq)]
enum Then {
    /// „Nullpunkt hierher“: Sperrgrund prüfen, dann fragen
    Ask,
    /// Fenster: Stelle von der Maschine übernehmen (true = Spindel steht dort, false = aus dem Nullpunkt)
    Take(bool),
}

struct Reading {
    then: Then,
    id: Option<u64>,
    t0: Instant,
}

/// Fenster „Platz“
#[derive(Clone, Debug)]
struct Dlg {
    edit: Option<Value>,
    name: String,
    kind: String,
    corner: String,
    x: String,
    y: String,
    wcs: String,
    clamp: String,
    jaw: [String; 4],
    msg: String,
}

/// Rückfrage vor dem Nullpunkt: Text, Platz, Nullpunkt, Verbindung, Stopp-Zähler beim Klick
struct Ask {
    text: String,
    place: Value,
    zero: XY,
    target: String,
    epoch: u64,
}

#[derive(Default)]
pub struct PlacesUi {
    reading: Option<Reading>,
    dlg: Option<Dlg>,
    ask: Option<Ask>,
    del: Option<Value>,
    running: Option<(Receiver<String>, JoinHandle<bool>)>,
}

impl PlacesUi {
    /// `$$` vor einer Frage unterwegs
    pub fn reading(&self) -> bool {
        self.reading.is_some()
    }
    /// G10 unterwegs (BUSY in placesh.rs)
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }
}

// ------------------------------------------------------------------ Speicher (placesStore.ts)

/// alle gespeicherten Plätze, gesäubert (cleanPlaces in places.rs)
pub fn all(st: &Settings) -> Vec<Value> {
    st.json(KEY).map(|v| places::clean_places(&v)).unwrap_or_default()
}
/// Maschinen-Koordinaten gelten nur für die eine Maschine: `id|name` der gemerkten Maschine, sonst ""
pub fn machine_key(st: &Settings, mode: &str) -> String {
    crate::machprof::load(st, mode)
        .map(|m| format!("{}|{}", m["id"].as_str().unwrap_or(""), m["name"].as_str().unwrap_or("")))
        .unwrap_or_default()
}
/// Plätze dieser Maschinenart und Maschine
pub fn list(all: &[Value], mode: &str, key: &str) -> Vec<Value> {
    all.iter().filter(|p| p["mode"] == json!(mode) && p["machine"] == json!(key)).cloned().collect()
}
pub fn active(st: &Settings, mode: &str) -> Option<Value> {
    let id = st.get(&active_key(mode)).unwrap_or_default();
    list(&all(st), mode, &machine_key(st, mode)).into_iter().find(|p| p["id"] == json!(id))
}
/// putPlace: ersetzen oder anhängen; None = Liste voll oder Eintrag unbrauchbar
pub fn put(all: &[Value], p: &Value) -> Option<Vec<Value>> {
    let mut next: Vec<Value> = all.to_vec();
    match next.iter_mut().find(|o| o["id"] == p["id"]) {
        Some(o) => *o = p.clone(),
        None => next.push(p.clone()),
    }
    let clean = places::clean_places(&Value::Array(next.clone()));
    (clean.len() == next.len()).then_some(clean)
}

/// Nullpunkt der Zeichnung auf der Maschine laut gewähltem Spannplatz (placeView in placesRust.ts)
pub fn active_zero(st: &Settings, mode: &str, bed: usize, bed_mm: [f64; 2]) -> Option<crate::magazine::XY> {
    let z = places::zero_for(&place_of(&active(st, mode)?)?, &stock_rect(st, mode, bed, bed_mm));
    Some(crate::magazine::XY { x: z.x, y: z.y })
}

fn place_of(v: &Value) -> Option<Place> {
    serde_json::from_value(v.clone()).ok()
}

/// Was die Rechnung vom Rohteil braucht (getStock: x, y, Breite, Höhe)
fn stock_rect(st: &Settings, mode: &str, bed: usize, bed_mm: [f64; 2]) -> Rect {
    match Plate::load(st, mode, bed, bed_mm) {
        Some(p) => Rect { x: p.x, y: p.y, w: p.w, h: p.h },
        None => Rect { x: 0.0, y: 0.0, w: bed_mm[0], h: bed_mm[1] },
    }
}

fn parse_num(s: &str) -> f64 {
    crate::importdxf::parse_float(s.trim())
}

/// `x | 0` wie in JS
fn int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4294967296.0);
    (if m >= 2147483648.0 { m - 4294967296.0 } else { m }) as i32
}

/// Referenzfahrt eingeschaltet ($22 & 1) und seitdem kein Alarm (homed in placesh.rs)
pub fn homed(settings: &std::collections::HashMap<String, String>, home: crate::mach::Home) -> bool {
    let s22 = parse_num(settings.get("$22").map(String::as_str).unwrap_or(""));
    (int32(s22) & 1) == 1 && !matches!(home, crate::mach::Home::Lost | crate::mach::Home::Pending)
}

/// reportsInches($13)
fn inches(v: Option<&String>) -> bool {
    v.is_some_and(|s| !s.trim().is_empty() && crate::importdxf::parse_float(s.trim()) == 1.0)
}

// ------------------------------------------------------------------ Ablauf im eigenen Faden

/// „Nullpunkt hierher“, nachdem gefragt und alles noch einmal geprüft ist: falls der Platz ein eigenes
/// Koordinatensystem hat, dieses wählen (wcs_select, wie selectWcs), dann den G10-Befehl aus der Lage von JETZT
/// (places.rs) schicken. Fährt nichts. Ein Stopp seit `io` angelegt wurde: nichts mehr senden.
pub fn zero_seq(io: &Pio, place: &Place, name: &str, wcs: &str, stock: &Rect) -> bool {
    if io.stopped() || !io.connected() {
        return false;
    }
    if !wcs.is_empty() && io.w.wcs().0 != wcs {
        crate::probeio::wcs_select(io, wcs);
        if io.w.wcs().0 != wcs {
            return false; // wcs_select hat gemeldet, warum
        }
    }
    io.fresh_status();
    let s = io.snap();
    if io.stopped() || !io.connected() || io.m.has_job() || s.state != "Idle" || !s.mpos[0].is_finite() || !s.mpos[1].is_finite() {
        if !io.stopped() {
            io.log(io.tx.t(if io.connected() { "place.why.busy" } else { "place.why.connect" }));
        }
        return false;
    }
    let cmd = places::zero_command_for(&XY { x: s.mpos[0], y: s.mpos[1] }, &places::zero_for(place, stock));
    let a = io.send_and_wait(&cmd, 4000.0, true);
    io.log(if a.ok { io.tx.tv("place.done", &[("name", name.to_string())]) } else { io.tx.t("place.failed") });
    a.ok
}

// ------------------------------------------------------------------ Oberfläche

impl App {
    fn places_mode(&self) -> String {
        self.project.bed_mode(self.project.active).to_string()
    }

    /// Eingaben für zero_blocked (block_input in placesh.rs)
    fn places_block(&self, st: &Settings) -> BlockIn {
        let mode = self.places_mode();
        let connected = self.link.connected();
        let grbl = connected && crate::run::grbl_family(self.link.firmware.as_deref(), self.link.last_status.is_some());
        let rotary = crate::shapes::truthy(crate::rpjob::rotary_load(st).get("on")) && mode != "plasma";
        let head = self.link.state.split(':').next().unwrap_or("");
        let locked = self.places.busy() || !grbl || self.link.has_job() || self.link.job.is_some() || self.tc.busy() || self.probe.busy() || head != "Idle";
        BlockIn {
            connected,
            grbl,
            rotary,
            back: self.two_back_blocks(),
            locked,
            homed: homed(&self.link.settings, self.link.home_state()),
            inches: inches(self.link.settings.get("$13")),
        }
    }

    fn places_current_zero(&self) -> Option<XY> {
        let (m, w) = (self.link.mpos?, self.link.wpos?);
        Some(XY { x: m[0] - w[0], y: m[1] - w[1] })
    }

    /// `$$` holen, falls $22 noch unbekannt (need_settings); danach geht es mit `then` weiter
    fn places_need(&mut self, then: Then) {
        let st = Settings::load();
        let locked = self.places_block(&st).locked;
        if self.link.settings.contains_key("$22") || locked || !self.link.connected() {
            self.places_after(then);
            return;
        }
        let id = self.link.read_settings().ok();
        self.places.reading = Some(Reading { then, id, t0: Instant::now() });
    }

    /// jedes Bild: `$$` beantwortet? Meldungen des Ablaufs, Ende
    pub fn places_poll(&mut self) {
        if let Some(r) = &self.places.reading {
            let done = r.id.is_none_or(|id| self.link.settings_answered(id)) || r.t0.elapsed() > READ_WAIT || !self.link.connected();
            if done {
                let r = self.places.reading.take().unwrap();
                if r.id.is_some() {
                    self.link.end_read();
                }
                self.places_after(r.then);
            }
        }
        if let Some((rx, _)) = &self.places.running {
            let lines: Vec<String> = rx.try_iter().collect();
            for l in lines {
                self.log(l);
            }
        }
        if self.places.running.as_ref().is_some_and(|(_, h)| h.is_finished()) {
            let (rx, h) = self.places.running.take().unwrap();
            for l in rx.try_iter() {
                self.log(l);
            }
            let _ = h.join();
        }
    }

    fn places_after(&mut self, then: Then) {
        let st = Settings::load();
        let why = places::zero_blocked(&self.places_block(&st));
        match then {
            Then::Ask => {
                if !why.is_empty() {
                    self.log(self.tx.t(&format!("place.why.{why}")));
                    return;
                }
                self.places_ask(&st);
            }
            Then::Take(from_pos) => {
                let Some(d) = self.places.dlg.as_mut() else { return };
                if !why.is_empty() && why != "back" {
                    d.msg = self.tx.t(&format!("place.why.{why}"));
                    return;
                }
                let mode = self.project.bed_mode(self.project.active).to_string();
                let stock = stock_rect(&st, &mode, self.project.active, self.project.bed);
                let pos = if from_pos {
                    self.link.mpos.map(|m| XY { x: m[0], y: m[1] })
                } else {
                    let corner = d.corner.clone();
                    self.places_current_zero().map(|z| places::place_from_zero(&z, &stock, &corner))
                };
                let Some(d) = self.places.dlg.as_mut() else { return };
                let Some(p) = pos.filter(|p| p.x.is_finite() && p.y.is_finite()) else {
                    d.msg = self.tx.t("place.why.noRust");
                    return;
                };
                d.x = to_fixed(p.x, 3);
                d.y = to_fixed(p.y, 3);
                let cn = self.tx.t(&format!("place.c.{}", d.corner));
                d.msg = self.tx.tv(if from_pos { "place.tookPos" } else { "place.tookZero" }, &[("corner", cn)]);
            }
        }
    }

    /// Rückfrage „Nullpunkt hierher“ (place.ask)
    fn places_ask(&mut self, st: &Settings) {
        let mode = self.places_mode();
        let Some(p) = active(st, &mode) else { return };
        let Some(pl) = place_of(&p) else { return };
        let stock = stock_rect(st, &mode, self.project.active, self.project.bed);
        let z = places::zero_for(&pl, &stock);
        let fmt = |v: f64| crate::unitfld::fmt_len_u(v, 2.0);
        let wcs = match p["wcs"].as_str().filter(|w| !w.is_empty()) {
            Some(w) => w.to_string(),
            None => Some(self.link.watch.wcs().0).filter(|w| !w.is_empty()).unwrap_or_else(|| "G54".into()),
        };
        let text = self.tx.tv(
            "place.ask",
            &[
                ("name", p["name"].as_str().unwrap_or("").to_string()),
                ("corner", self.tx.t(&format!("place.c.{}", pl.corner))),
                ("w", fmt(stock.w)),
                ("h", fmt(stock.h)),
                ("x", fmt(z.x)),
                ("y", fmt(z.y)),
                ("wcs", wcs),
            ],
        );
        let epoch = self.link.stops();
        self.places.ask = Some(Ask { text, place: p, zero: z, target: self.link.target.clone(), epoch });
    }

    /// „Nullpunkt setzen“ in der Rückfrage: alles noch einmal, dann im eigenen Faden
    fn places_zero_go(&mut self, a: Ask, ctx: &egui::Context) {
        let st = Settings::load();
        let mode = self.places_mode();
        let stock = stock_rect(&st, &mode, self.project.active, self.project.bed);
        let q = active(&st, &mode);
        let z2 = q.as_ref().and_then(place_of).map(|pl| places::zero_for(&pl, &stock));
        let changed = q.as_ref().is_none_or(|q| q["id"] != a.place["id"])
            || self.link.target != a.target
            || z2.is_none_or(|z| z.x != a.zero.x || z.y != a.zero.y)
            || self.link.stops() != a.epoch;
        if changed {
            self.log(self.tx.t("place.changed"));
            return;
        }
        let why = places::zero_blocked(&self.places_block(&st));
        if !why.is_empty() {
            self.log(self.tx.t(&format!("place.why.{why}")));
            return;
        }
        let (Some(m), Some(pl)) = (self.link.handle(), place_of(&a.place)) else { return };
        let (tx, rx) = channel::<String>();
        let c = ctx.clone();
        let io = Pio::new(m, self.link.watch.clone(), self.link.stop_counter(), Texts::new(&self.tx.lang), Box::new(move |s| {
            let _ = tx.send(s);
            c.request_repaint();
        }));
        let wcs = a.place["wcs"].as_str().unwrap_or("").to_string();
        let name = a.place["name"].as_str().unwrap_or("").to_string();
        let h = std::thread::spawn(move || zero_seq(&io, &pl, &name, &wcs, &stock));
        self.places.running = Some((rx, h));
    }

    /// Backen als Sperrzonen (insert_jaws in placesh.rs): früher eingefügte werden ersetzt
    fn places_jaws(&mut self) {
        let st = Settings::load();
        let mode = self.places_mode();
        let Some(p) = active(&st, &mode) else { return };
        let Some(pl) = place_of(&p) else { return };
        let stock = stock_rect(&st, &mode, self.project.active, self.project.bed);
        let j = places::jaws(&pl, &stock);
        if j.is_null() {
            return;
        }
        let margin = crate::keepout::KEEP_MARGIN;
        let jaw_z = p["jawZ"].as_f64().unwrap_or(-5.0);
        let mut made = vec![];
        for key in ["fixed", "moving"] {
            let r = &j[key];
            let n = |k: &str| r[k].as_f64().unwrap_or(0.0);
            let pts = crate::shapes::make_rect_points(n("x") * K, n("y") * K, (n("x") + n("w")) * K, (n("y") + n("h")) * K, 0.0);
            let mut s = crate::edit::polyline(&mut self.seed, &pts, true, "outside");
            s["keepOut"] = json!({ "height": jaw_z, "margin": margin });
            s["placeJaw"] = json!(true);
            made.push(s);
        }
        let old: std::collections::BTreeSet<usize> =
            self.project.shapes().iter().enumerate().filter(|(_, s)| crate::shapes::truthy(s.get("placeJaw"))).map(|(i, _)| i).collect();
        self.ed.replace(&mut self.project, &old, made);
        self.refresh(false);
        let z = crate::unitfld::fmt_len_u(jaw_z + margin, 2.0);
        self.log(self.tx.tv("place.jawsDone", &[("z", z)]));
    }

    fn places_dialog_open(&mut self, edit: Option<Value>) {
        let e = edit.clone().unwrap_or_else(|| json!({ "clamp": "y", "jawW": 100, "jawD": 20, "jawOff": 0, "jawZ": -5, "name": "", "x": "", "y": "", "wcs": "", "kind": "stop" }));
        let s = |k: &str| match &e[k] {
            Value::String(s) => s.clone(),
            Value::Number(n) => crate::jsmath::js_num(n.as_f64().unwrap_or(0.0)),
            _ => String::new(),
        };
        let corner = edit.as_ref().and_then(|p| p["corner"].as_str()).unwrap_or("bl").to_string();
        self.places.dlg = Some(Dlg {
            edit,
            name: s("name"),
            kind: if s("kind") == "vise" { "vise".into() } else { "stop".into() },
            corner,
            x: s("x"),
            y: s("y"),
            wcs: s("wcs"),
            clamp: if s("clamp") == "x" { "x".into() } else { "y".into() },
            jaw: [s("jawW"), s("jawD"), s("jawOff"), s("jawZ")],
            msg: String::new(),
        });
    }

    /// „Speichern“ im Fenster; true = gespeichert
    fn places_save(&mut self) -> bool {
        let st = Settings::load();
        let mode = self.places_mode();
        let Some(d) = self.places.dlg.as_mut() else { return false };
        let name = crate::gcodelint::js_trim(&d.name).to_string();
        if name.is_empty() {
            d.msg = self.tx.t("rem.needName");
            return false;
        }
        let (x, y) = (parse_num(&d.x), parse_num(&d.y));
        if !x.is_finite() || !y.is_finite() {
            d.msg = self.tx.t("place.needPos");
            return false;
        }
        let pick = |k: &str| d.edit.as_ref().map(|e| e[k].clone()).filter(|v| crate::shapes::truthy(Some(v)));
        let id = pick("id").unwrap_or_else(|| json!(crate::edit::new_id(&mut self.seed)));
        let p = json!({
            "id": id, "name": name, "mode": pick("mode").unwrap_or_else(|| json!(mode)),
            "machine": d.edit.as_ref().map(|e| e["machine"].clone()).unwrap_or_else(|| json!(machine_key(&st, &mode))),
            "x": x, "y": y, "corner": d.corner, "wcs": d.wcs, "kind": d.kind, "clamp": d.clamp,
            "jawW": parse_num(&d.jaw[0]), "jawD": parse_num(&d.jaw[1]), "jawOff": parse_num(&d.jaw[2]), "jawZ": parse_num(&d.jaw[3]),
        });
        let Some(next) = put(&all(&st), &p) else {
            d.msg = self.tx.t("place.full");
            return false;
        };
        crate::rpanel::store_keys(self, &[(KEY, Value::Array(next).to_string()), (&active_key(&mode), id.as_str().unwrap_or("").to_string())]);
        self.log(self.tx.tv("place.saved", &[("name", name)]));
        true
    }

    /// Abschnitt „Feste Spannplätze“ (Auftrag → Material), nicht Drehbank/Plotter
    pub(crate) fn places_section(&mut self, ui: &mut egui::Ui) {
        let st = Settings::load();
        let mode = self.places_mode();
        if !matches!(mode.as_str(), "mill" | "laser" | "plasma") {
            return;
        }
        let t = self.tx.t("place.title");
        crate::rpsect::show(ui, "place.title", &t, true, |ui| self.places_body(ui, &st, mode));
    }

    fn places_body(&mut self, ui: &mut egui::Ui, st: &Settings, mode: String) {
        let tx = &self.tx;
        crate::rpjob::hint(ui, &tx.t("place.hint"));
        let key = machine_key(st, &mode);
        let items = list(&all(st), &mode, &key);
        let a = active(st, &mode);
        let cur_id = a.as_ref().and_then(|p| p["id"].as_str()).unwrap_or("").to_string();
        let mut pick = cur_id.clone();
        let none = tx.t(if items.is_empty() { "place.empty" } else { "place.none" });
        let shown = a.as_ref().and_then(|p| p["name"].as_str()).map(str::to_string).unwrap_or_else(|| none.clone());
        crate::rpsect::combo("place-list").width(ui.available_width()).selected_text(crate::rpsect::combo_text(shown)).show_ui(ui, |ui| {
            ui.selectable_value(&mut pick, String::new(), none.clone());
            for p in &items {
                let id = p["id"].as_str().unwrap_or("").to_string();
                ui.selectable_value(&mut pick, id, p["name"].as_str().unwrap_or(""));
            }
        });
        // Info-Zeilen
        let stock = stock_rect(st, &mode, self.project.active, self.project.bed);
        let block = self.places_block(st);
        let why = places::zero_blocked(&block);
        if let Some(p) = &a {
            if let Some(pl) = place_of(p) {
                let fmt = |v: f64| crate::unitfld::fmt_len_u(v, 2.0);
                let info = tx.tv(
                    "place.info",
                    &[("corner", tx.t(&format!("place.c.{}", pl.corner))), ("x", fmt(pl.x)), ("y", fmt(pl.y)), ("w", fmt(stock.w)), ("h", fmt(stock.h))],
                );
                ui.add(egui::Label::new(RichText::new(info).font(theme::font(9.6, W::Regular))).wrap());
                let wcs = p["wcs"].as_str().unwrap_or("");
                if block.connected && block.grbl && block.homed && (wcs.is_empty() || wcs == self.link.watch.wcs().0) {
                    if let Some(cur) = self.places_current_zero() {
                        let o = places::zero_offset(&cur, &places::zero_for(&pl, &stock), 0.02);
                        let (t, c) = if o["ok"] == json!(true) {
                            (format!("✓ {}", tx.t("place.match")), SUCCESS)
                        } else {
                            let f = |k: &str| crate::unitfld::fmt_len_u(o[k].as_f64().unwrap_or(f64::NAN), 2.0);
                            (format!("⚠ {}", tx.tv("place.differs", &[("dx", f("dx")), ("dy", f("dy"))])), WARNING)
                        };
                        ui.add(egui::Label::new(RichText::new(t).font(theme::font(9.6, W::Regular)).color(c)).wrap());
                    }
                }
                if !why.is_empty() {
                    ui.add(egui::Label::new(RichText::new(tx.t(&format!("place.why.{why}"))).font(theme::font(9.4, W::Regular)).color(MUTED)).wrap());
                }
            }
        }
        let w = ui.available_width();
        let zero_on = a.is_some() && (why.is_empty() || why == "home") && self.places.reading.is_none() && self.places.ask.is_none();
        let r = theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(w, 26.0)), Some("target"), &tx.t("place.zero"), zero_on);
        let zero = r.on_hover_text(tx.t("place.zeroTip")).clicked() && zero_on && !self.places.busy() && mode != "lathe";
        let hw = (w - 4.0) / 2.0;
        let (mut new, mut edit, mut jaws, mut del) = (false, false, false, false);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            new = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(hw, 24.0)), Some("plus"), &tx.t("place.new"), true).clicked();
            edit = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(hw, 24.0)), Some("pencil"), &tx.t("place.edit"), a.is_some()).clicked();
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if mode == "mill" {
                let vise = a.as_ref().is_some_and(|p| p["kind"] == json!("vise"));
                jaws = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(hw, 24.0)), Some("keepOut"), &tx.t("place.jaws"), vise)
                    .on_hover_text(tx.t("place.jawsTip"))
                    .clicked()
                    && vise;
            }
            del = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(hw, 24.0)), Some("delete"), &tx.t("rem.delete"), a.is_some()).clicked();
        });
        if pick != cur_id {
            crate::rpanel::store_keys(self, &[(&active_key(&mode), pick)]);
            return;
        }
        if zero {
            self.places_need(Then::Ask);
        }
        if new {
            self.places_dialog_open(None);
        }
        if edit && a.is_some() {
            self.places_dialog_open(a.clone());
        }
        if jaws {
            self.places_jaws();
        }
        if del {
            self.places.del = a;
        }
    }

    /// Fenster und Rückfragen, einmal je Bild
    pub(crate) fn places_windows(&mut self, ctx: &egui::Context) {
        self.places_poll();
        let tx = &self.tx;
        // Rückfrage „Nullpunkt hierher“
        if let Some(a) = &self.places.ask {
            let mut res = None;
            egui::Modal::new(egui::Id::unique("place-ask")).show(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label(RichText::new(tx.t("place.zero")).strong());
                ui.add_space(6.0);
                ui.add(egui::Label::new(a.text.clone()).wrap());
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(tx.t("ko.cancel")).clicked() {
                        res = Some(false);
                    }
                    if ui.button(RichText::new(tx.t("place.askYes")).strong()).clicked() {
                        res = Some(true);
                    }
                });
            });
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                res = Some(false);
            }
            if let Some(go) = res {
                let a = self.places.ask.take().unwrap();
                if go {
                    self.places_zero_go(a, ctx);
                }
            }
        }
        // Löschen
        let tx = &self.tx;
        if let Some(p) = &self.places.del {
            let name = p["name"].as_str().unwrap_or("").to_string();
            let mut res = None;
            egui::Modal::new(egui::Id::unique("place-del")).show(ctx, |ui| {
                ui.set_max_width(400.0);
                ui.add(egui::Label::new(tx.tv("place.confirmDelete", &[("name", name.clone())])).wrap());
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(tx.t("ko.cancel")).clicked() {
                        res = Some(false);
                    }
                    if ui.button(RichText::new(tx.t("rem.delete")).strong()).clicked() {
                        res = Some(true);
                    }
                });
            });
            if let Some(go) = res {
                let p = self.places.del.take().unwrap();
                if go {
                    let st = Settings::load();
                    let next: Vec<Value> = all(&st).into_iter().filter(|o| o["id"] != p["id"]).collect();
                    let msg = tx.tv("place.deleted", &[("name", name)]);
                    crate::rpanel::store_keys(self, &[(KEY, Value::Array(next).to_string())]);
                    self.log(msg);
                }
            }
        }
        self.places_dialog(ctx);
    }

    fn places_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.places.dlg.clone() else { return };
        let tx = &self.tx;
        let st = Settings::load();
        let mode = self.places_mode();
        let stock = stock_rect(&st, &mode, self.project.active, self.project.bed);
        let (mut close, mut save, mut take) = (false, false, None);
        let title = tx.t(if d.edit.is_some() { "place.editTitle" } else { "place.newTitle" });
        egui::Modal::new(egui::Id::unique("place-dlg")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.label(RichText::new(&title).strong());
            ui.add(egui::Label::new(RichText::new(tx.t("place.dlgHint")).font(theme::font(9.4, W::Regular)).color(MUTED)).wrap());
            ui.add_space(6.0);
            egui::Grid::new("place-grid").num_columns(2).spacing(vec2(8.0, 5.0)).show(ui, |ui| {
                ui.label(tx.t("place.name"));
                ui.add(egui::TextEdit::singleline(&mut d.name).char_limit(40).desired_width(220.0));
                ui.end_row();
                ui.label(tx.t("place.kind"));
                egui::ComboBox::from_id_salt("pl-kind").selected_text(tx.t(&format!("place.kind.{}", d.kind))).show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.kind, "stop".into(), tx.t("place.kind.stop"));
                    ui.selectable_value(&mut d.kind, "vise".into(), tx.t("place.kind.vise"));
                });
                ui.end_row();
                ui.label(tx.t("place.corner"));
                ui.horizontal(|ui| {
                    for c in places_corners() {
                        if ui.selectable_label(d.corner == c, tx.t(&format!("place.c.{c}"))).clicked() {
                            d.corner = c.to_string();
                        }
                    }
                });
                ui.end_row();
            });
            ui.add(egui::Label::new(RichText::new(tx.tv("place.where", &[("w", crate::unitfld::fmt_len_u(stock.w, 2.0)), ("h", crate::unitfld::fmt_len_u(stock.h, 2.0))])).font(theme::font(9.4, W::Regular))).wrap());
            ui.horizontal(|ui| {
                if ui.button(tx.t("place.fromZero")).clicked() {
                    take = Some(false);
                }
                if ui.button(tx.t("place.fromPos")).clicked() {
                    take = Some(true);
                }
            });
            egui::Grid::new("place-grid2").num_columns(2).spacing(vec2(8.0, 5.0)).show(ui, |ui| {
                ui.label(tx.t("place.x"));
                ui.add(egui::TextEdit::singleline(&mut d.x).desired_width(110.0));
                ui.end_row();
                ui.label(tx.t("place.y"));
                ui.add(egui::TextEdit::singleline(&mut d.y).desired_width(110.0));
                ui.end_row();
                ui.label(tx.t("place.wcs"));
                let shown = if d.wcs.is_empty() { tx.t("place.wcsActive") } else { d.wcs.clone() };
                egui::ComboBox::from_id_salt("pl-wcs").selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.wcs, String::new(), tx.t("place.wcsActive"));
                    for w in WCS {
                        ui.selectable_value(&mut d.wcs, w.to_string(), w);
                    }
                });
                ui.end_row();
                if d.kind == "vise" {
                    ui.label(tx.t("place.clamp"));
                    egui::ComboBox::from_id_salt("pl-clamp").selected_text(tx.t(&format!("place.clamp.{}", d.clamp))).show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.clamp, "y".into(), tx.t("place.clamp.y"));
                        ui.selectable_value(&mut d.clamp, "x".into(), tx.t("place.clamp.x"));
                    });
                    ui.end_row();
                    for (i, k) in ["place.jawW", "place.jawD", "place.jawOff", "place.jawZ"].iter().enumerate() {
                        ui.label(tx.t(k));
                        ui.add(egui::TextEdit::singleline(&mut d.jaw[i]).desired_width(110.0));
                        ui.end_row();
                    }
                }
            });
            if !d.msg.is_empty() {
                ui.add(egui::Label::new(RichText::new(&d.msg).font(theme::font(9.4, W::Regular)).color(WARNING)).wrap());
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tx.t("ko.cancel")).clicked() {
                    close = true;
                }
                if ui.button(RichText::new(tx.t("tool.save")).strong()).clicked() {
                    save = true;
                }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        self.places.dlg = Some(d);
        if close {
            self.places.dlg = None;
            return;
        }
        if let Some(from_pos) = take {
            if self.places.reading.is_none() {
                self.places_need(Then::Take(from_pos));
            }
        }
        if save && self.places_save() {
            self.places.dlg = None;
        }
    }
}

fn places_corners() -> [&'static str; 4] {
    ["tl", "tr", "bl", "br"]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::{Board, Contact};
    use crate::machine::RT_STATUS;
    use crate::mach::Link;
    use std::sync::{Arc, Mutex};

    fn en() -> Texts {
        Texts::new("en")
    }
    fn setup(pos: [f64; 3], wco: [f64; 3]) -> (Link, Board) {
        let none: Contact = Box::new(|_| false);
        let (b, rd, wr) = Board::start(pos, wco, none);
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
    fn pio(link: &Link) -> (Pio, Arc<Mutex<Vec<String>>>) {
        let out = Arc::new(Mutex::new(vec![]));
        let o = out.clone();
        let io = Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), en(), Box::new(move |s| o.lock().unwrap().push(s)));
        (io, out)
    }
    fn place() -> (Place, Rect) {
        let p: Place = serde_json::from_value(json!({ "x": -300.0, "y": -100.0, "corner": "tl", "kind": "stop", "clamp": "y", "jawW": 100.0, "jawD": 20.0, "jawOff": 0.0 })).unwrap();
        (p, Rect { x: 0.0, y: 0.0, w: 80.0, h: 50.0 })
    }

    /// Nullpunkt hierher: genau der G10-Befehl, den places.rs aus der Lage rechnet – nichts fährt, Z bleibt
    #[test]
    fn zero_here_sends_only_the_g10_of_places_rs() {
        let (link, b) = setup([-100.0, -100.0, -5.0], [-200.0, -150.0, -40.0]);
        let (io, out) = pio(&link);
        let (p, s) = place();
        assert!(zero_seq(&io, &p, "A", "", &s));
        // Nullpunkt (-300, -150); Lage (-100, -100) → X200 Y50
        assert_eq!(b.lines(), vec!["G10 L20 P0 X200.000 Y50.000"]);
        assert_eq!(b.wco(), [-300.0, -150.0, -40.0]);
        assert_eq!(b.pos(), [-100.0, -100.0, -5.0]);
        assert_eq!(places::zero_command_for(&XY { x: -100.0, y: -100.0 }, &places::zero_for(&p, &s)), "G10 L20 P0 X200.000 Y50.000");
        assert!(out.lock().unwrap().iter().any(|l| l.starts_with("[Place]")), "{:?}", out.lock().unwrap());
    }

    /// eigenes Koordinatensystem: erst wählen (wie selectWcs), dann G10 darin
    #[test]
    fn zero_here_selects_the_place_wcs_first() {
        let (link, b) = setup([-100.0, -100.0, -5.0], [-200.0, -150.0, -40.0]);
        let (io, _) = pio(&link);
        let (p, s) = place();
        assert!(zero_seq(&io, &p, "A", "G55", &s));
        assert_eq!(b.lines(), vec!["G55", "$G", "G10 L20 P0 X200.000 Y50.000"]);
    }

    /// Stopp nach dem Klick: nichts geht mehr hinaus
    #[test]
    fn a_stop_before_sending_sends_nothing() {
        let (link, b) = setup([-100.0, -100.0, -5.0], [-200.0, -150.0, -40.0]);
        let (io, _) = pio(&link);
        link.stop().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let (p, s) = place();
        assert!(!zero_seq(&io, &p, "A", "G55", &s));
        assert!(b.lines().iter().all(|l| l.starts_with('<')), "{:?}", b.lines());
    }

    /// Sperrgründe in der Reihenfolge von places.rs, referenziert nach $22 und Alarm
    #[test]
    fn blocked_and_homed_like_the_app() {
        use crate::mach::Home;
        let mut s = std::collections::HashMap::new();
        assert!(!homed(&s, Home::Unknown));
        s.insert("$22".to_string(), "1".to_string());
        assert!(homed(&s, Home::Unknown) && homed(&s, Home::Homed));
        assert!(!homed(&s, Home::Lost) && !homed(&s, Home::Pending));
        s.insert("$22".to_string(), "2".to_string());
        assert!(!homed(&s, Home::Homed));
        let b = BlockIn { connected: true, grbl: true, rotary: false, back: false, locked: false, homed: true, inches: false };
        assert_eq!(places::zero_blocked(&b), "");
        assert_eq!(places::zero_blocked(&BlockIn { inches: true, ..b }), "inch");
        assert_eq!(places::zero_blocked(&BlockIn { homed: false, locked: true, ..b }), "busy");
        assert_eq!(places::zero_blocked(&BlockIn { connected: false, ..b }), "connect");
        assert!(inches(Some(&"1".to_string())) && !inches(Some(&" ".to_string())) && !inches(None) && !inches(Some(&"0".to_string())));
    }

    /// Speicher wie placesStore.ts: je Art und Maschine, höchstens 40, kaputte Einträge machen das Speichern ungültig
    #[test]
    fn store_like_places_store() {
        let p = |id: &str, mode: &str, m: &str| json!({ "id": id, "name": id, "mode": mode, "machine": m, "x": 1, "y": 2, "corner": "bl" });
        let all = vec![places::clean_place(&p("a", "mill", "")).unwrap(), places::clean_place(&p("b", "laser", "")).unwrap(), places::clean_place(&p("c", "mill", "x|y")).unwrap()];
        assert_eq!(list(&all, "mill", "").len(), 1);
        assert_eq!(list(&all, "mill", "x|y")[0]["id"], json!("c"));
        let next = put(&all, &p("a", "mill", "")).unwrap();
        assert_eq!(next.len(), 3);
        assert!(put(&all, &json!({ "id": "z", "name": "", "mode": "mill" })).is_none());
        let many: Vec<Value> = (0..40).map(|i| places::clean_place(&p(&format!("p{i}"), "mill", "")).unwrap()).collect();
        assert!(put(&many, &p("q", "mill", "")).is_none());
    }

    #[test]
    fn place_texts_exist_in_every_language() {
        for (lang, _) in crate::texts::LANGS {
            let tx = Texts::new(lang);
            for k in [
                "place.title", "place.hint", "place.none", "place.empty", "place.info", "place.match", "place.differs", "place.zero", "place.zeroTip",
                "place.new", "place.edit", "place.jaws", "place.jawsTip", "place.jawsDone", "place.ask", "place.askYes", "place.changed", "place.done",
                "place.failed", "place.saved", "place.deleted", "place.confirmDelete", "place.full", "place.newTitle", "place.editTitle", "place.dlgHint",
                "place.name", "place.kind", "place.kind.stop", "place.kind.vise", "place.corner", "place.where", "place.fromZero", "place.fromPos",
                "place.tookZero", "place.tookPos", "place.x", "place.y", "place.needPos", "place.wcs", "place.wcsActive", "place.clamp", "place.clamp.y",
                "place.clamp.x", "place.jawW", "place.jawD", "place.jawOff", "place.jawZ", "rem.needName", "rem.delete", "ko.cancel", "tool.save",
            ] {
                assert!(tx.has(k), "{lang}: {k}");
            }
            for w in ["connect", "grbl", "rotary", "back", "busy", "home", "inch", "noRust"] {
                assert!(tx.has(&format!("place.why.{w}")), "{lang}: {w}");
            }
            for c in places_corners() {
                assert!(tx.has(&format!("place.c.{c}")), "{lang}: {c}");
            }
        }
    }
}
