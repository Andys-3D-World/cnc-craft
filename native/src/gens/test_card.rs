//! LASER-TESTKARTE – Felder, Vorgaben, Grenzen und Hinweise wie das Fenster src-ui/tc.rs, Laden/Prüfen/Einfügen wie
//! src-ui/gens2.rs (clean_card, valid_card, layer_data, tc_insert_card), Rechnung `build_card()` aus core/src/testcard.rs.
//! Einfügen wie die App: um 10 mm nach rechts und oben, alle Formen eine Gruppe „tcard-…“, je Rolle eine Laser-Ebene
//! (gleicher Name -> Werte gesetzt, sonst angelegt: `Project::ensure_layer`), jede Form mit ihren eigenen Werten
//! (`laserOverride`) und Feld-Lage (`cardCell`). Texte in Einlinien-Schrift (singleline.rs, wie traceSingleLine) und
//! an ihren Platz gelegt wie `labelLoops` in src/materialGrid.ts (hier `label_loops`, Zwillings-Test unten).
//! Fokus-Leiter: meldet das verbundene Board keine Z-Strecke (`$132`), wird „Z bestätigt“ abgehakt und gesperrt.
use super::{boxkit::hint, check, num, pick, text, Ctx, Generator, Layout, Line, Out, OwnPlace, OwnShape, Part, XY};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::singleline::{trace, TextParams};
use crate::testcard::{build_card, CardOptions, CardResult, Item, PANEL_IDS};
use crate::texts::Texts;
use eframe::egui;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

const LASER_TYPES: [&str; 4] = ["diode", "co2", "fiber", "other"];
const COUNTS: [&str; 5] = ["eCols", "eRows", "cCols", "cRows", "focusSteps"];
/// Zahlenfeld: Schlüssel, Beschriftung, Schritt, Einheit, kleinster und größter Wert (wie valid_card; Fokus prüft die App nicht)
type Field = (&'static str, &'static str, f64, &'static str, f64, f64);
const PW: (f64, f64) = (0.0, 100.0);
const SP: (f64, f64) = (1.0, 100000.0);
const CARD: [Field; 4] = [("laserW", "tcard.laserW", 1.0, "W", 0.0, 100000.0), ("cardW", "tcard.cardW", 5.0, "mm", 30.0, 2000.0), ("cardH", "tcard.cardH", 5.0, "mm", 30.0, 2000.0), ("thickness", "tcard.thickness", 0.5, "mm", 0.0, 50.0)];
const ENGRAVE: [Field; 12] = [
    ("ePMin", "mt.pMin", 5.0, "%", PW.0, PW.1), ("ePMax", "mt.pMax", 5.0, "%", PW.0, PW.1), ("eCols", "mt.cols", 1.0, "", 1.0, 15.0),
    ("eSMin", "tcard.sMin", 100.0, "mm/min", SP.0, SP.1), ("eSMax", "tcard.sMax", 100.0, "mm/min", SP.0, SP.1), ("eRows", "mt.rows", 1.0, "", 1.0, 15.0),
    ("interval", "laser.interval", 0.01, "mm", 0.01, 10.0), ("iMin", "tcard.iMin", 0.01, "mm", 0.01, 10.0), ("iMax", "tcard.iMax", 0.01, "mm", 0.01, 10.0),
    ("refPower", "tcard.refPower", 1.0, "%", PW.0, PW.1), ("refSpeed", "tcard.refSpeed", 100.0, "mm/min", SP.0, SP.1), ("scanMax", "tcard.scanMax", 0.05, "mm", 0.01, 2.0),
];
const CUT: [Field; 9] = [
    ("cPMin", "mt.pMin", 5.0, "%", PW.0, PW.1), ("cPMax", "mt.pMax", 5.0, "%", PW.0, PW.1), ("cCols", "mt.cols", 1.0, "", 1.0, 15.0),
    ("cSMin", "tcard.sMin", 10.0, "mm/min", SP.0, SP.1), ("cSMax", "tcard.sMax", 10.0, "mm/min", SP.0, SP.1), ("cRows", "mt.rows", 1.0, "", 1.0, 15.0),
    ("cutPower", "tcard.cutPower", 1.0, "%", PW.0, PW.1), ("cutSpeed", "tcard.cutSpeed", 10.0, "mm/min", SP.0, SP.1), ("kerfMax", "tcard.kerfMax", 0.05, "mm", 0.05, 1.0),
];
const TEXT: [Field; 2] = [("textPower", "mt.labelPower", 1.0, "%", PW.0, PW.1), ("textSpeed", "mt.labelSpeed", 100.0, "mm/min", SP.0, SP.1)];
const CELL: Field = ("cell", "mt.cell", 0.5, "mm", 3.0, 40.0);
const FOCUS: [Field; 2] = [("focusStep", "tcard.focusStep", 0.1, "mm", 0.0, 100.0), ("focusSteps", "tcard.focusSteps", 1.0, "", 0.0, 100.0)];

/// DEFAULT_CARD in src/testCard.ts (Reihenfolge = gespeicherte Reihenfolge)
pub fn defaults() -> Map<String, Value> {
    let panels: Vec<&str> = PANEL_IDS.iter().copied().filter(|p| *p != "focus").collect();
    let v = json!({
        "laserType": "diode", "laserW": 10, "cardW": 170, "cardH": 150, "material": "", "thickness": 3, "machine": "", "header": true, "outline": true,
        "panels": panels,
        "ePMin": 20, "ePMax": 100, "eCols": 6, "eSMin": 1000, "eSMax": 6000, "eRows": 5, "interval": 0.1,
        "cPMin": 60, "cPMax": 100, "cCols": 5, "cSMin": 150, "cSMax": 750, "cRows": 4, "cutAir": true,
        "refPower": 40, "refSpeed": 3000, "cutPower": 100, "cutSpeed": 300,
        "iMin": 0.05, "iMax": 0.3, "scanMax": 0.3, "kerfMax": 0.3,
        "textPower": 20, "textSpeed": 2000, "cell": 6,
        "focusStep": 0.5, "focusSteps": 5, "zConfirmed": false
    });
    v.as_object().cloned().unwrap_or_default()
}

/// clean_card: Vorgaben + matchDefaults (gleiche Art, Texte höchstens 4000), Felder nur bekannte, Laser-Art aus der Liste,
/// Material/Maschine höchstens 60 Zeichen. Die Felder-Liste steht danach in der Reihenfolge der Haken (wie read())
pub fn clean(raw: &Value) -> Map<String, Value> {
    let def = defaults();
    let mut o = def.clone();
    if let Some(r) = raw.as_object() {
        for (k, d) in &def {
            let Some(v) = r.get(k) else { continue };
            match (d, v) {
                (Value::String(_), Value::String(s)) => {
                    o.insert(k.clone(), super::family::cut16(s, 4000).into());
                }
                (Value::Number(_), Value::Number(_)) | (Value::Bool(_), Value::Bool(_)) | (Value::Array(_), Value::Array(_)) => {
                    o.insert(k.clone(), v.clone());
                }
                _ => {}
            }
        }
    }
    let have: Vec<String> = o["panels"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    o.insert("panels".into(), PANEL_IDS.iter().filter(|p| have.iter().any(|h| h == *p)).map(|p| Value::from(*p)).collect());
    if !o["laserType"].as_str().is_some_and(|t| LASER_TYPES.contains(&t)) {
        o.insert("laserType".into(), "other".into());
    }
    for k in ["material", "machine"] {
        let s = super::family::cut16(o[k].as_str().unwrap_or(""), 60);
        o.insert(k.into(), s.into());
    }
    o
}

fn f(o: &Map<String, Value>, k: &str) -> f64 {
    o.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}

/// valid_card
pub fn valid(o: &Map<String, Value>) -> bool {
    let ok = |k: &str, lo: f64, hi: f64| {
        let v = f(o, k);
        v.is_finite() && v >= lo && v <= hi
    };
    let pw = |k: &str| ok(k, 0.0, 100.0);
    let sp = |k: &str| ok(k, 1.0, 100000.0);
    ok("cardW", 30.0, 2000.0) && ok("cardH", 30.0, 2000.0) && ok("thickness", 0.0, 50.0) && ok("laserW", 0.0, 100000.0)
        && pw("ePMin") && pw("ePMax") && ok("eCols", 1.0, 15.0) && sp("eSMin") && sp("eSMax") && ok("eRows", 1.0, 15.0) && ok("interval", 0.01, 10.0)
        && pw("cPMin") && pw("cPMax") && ok("cCols", 1.0, 15.0) && sp("cSMin") && sp("cSMax") && ok("cRows", 1.0, 15.0)
        && pw("refPower") && sp("refSpeed") && pw("cutPower") && sp("cutSpeed") && ok("iMin", 0.01, 10.0) && ok("iMax", 0.01, 10.0)
        && ok("scanMax", 0.01, 2.0) && ok("kerfMax", 0.05, 1.0) && pw("textPower") && sp("textSpeed") && ok("cell", 3.0, 40.0)
}

/// layer_data: Werte der Ebene je Rolle
pub fn layer_data(o: &Map<String, Value>, role: &str) -> Map<String, Value> {
    let g = |k: &str| o.get(k).cloned().unwrap_or(Value::Null);
    let v = match role {
        "text" => json!({ "mode": "line", "power": g("textPower"), "speed": g("textSpeed"), "passes": 1 }),
        "engrave" => json!({ "mode": "fill", "power": g("refPower"), "speed": g("refSpeed"), "interval": g("interval"), "passes": 1, "air": false }),
        "line" => json!({ "mode": "line", "power": g("refPower"), "speed": g("refSpeed"), "passes": 1, "air": false }),
        "cut" => json!({ "mode": "line", "power": g("cutPower"), "speed": g("cutSpeed"), "passes": 1, "air": g("cutAir") }),
        _ => json!({}),
    };
    v.as_object().cloned().unwrap_or_default()
}

/// no_z in gens2.rs: nicht verbunden -> keine Einschränkung; sonst `$132` (fehlt: "1") wie parseFloat, keine Z-Strecke = nicht > 0
pub fn no_z(connected: bool, v132: Option<&str>) -> bool {
    connected && !(crate::importdxf::parse_float(v132.unwrap_or("1")) > 0.0)
}

/// labelLoops (src/materialGrid.ts): Linien einer Beschriftung an ihren Platz; `rot` = 90° gedreht, von unten nach oben lesbar
pub fn label_loops(x: f64, y: f64, align: &str, rot: bool, loops: &[Vec<XY>], width: f64, height: f64) -> Vec<Vec<XY>> {
    let w = if rot { height } else { width };
    let x0 = if align == "right" { x - w } else if align == "center" { x - w / 2.0 } else { x };
    loops.iter().map(|l| l.iter().map(|q| if rot { [x0 + height - q[1], y + q[0]] } else { [x0 + q[0], y + q[1]] }).collect()).collect()
}

/// alle Testkarten-Texte der Sprache (wie tc_texts -> tr: Schlüssel „tcard.*“, Text wie t()); bei Chinesisch auf Englisch
fn card_texts(tx: &Texts) -> HashMap<String, String> {
    tx.en_keys().into_iter().filter(|k| k.starts_with("tcard.")).map(|k| (k.to_string(), tx.gc_raw(k))).collect()
}

/// Namen von Material und Maschine bei Chinesisch: nur was die Einlinien-Schrift hat, der Rest fällt weg statt „?“ zu werden
fn card_safe(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let a = crate::jobtext::ascii(&ch.to_string());
        if ch != '?' && a == "?" {
            continue;
        }
        out.extend(a.chars().filter(|c| c.is_ascii_graphic() || *c == ' '));
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Karte rechnen – nur bei gültigen Werten; ohne Z-Strecke nie mit bestätigtem Z (result in tc.rs)
pub fn card(o: &Map<String, Value>, no_z: bool, tx: &Texts) -> Option<CardResult> {
    let mut o = o.clone();
    if no_z {
        o.insert("zConfirmed".into(), false.into());
    }
    if !valid(&o) {
        return None;
    }
    if tx.lang == "zh" {
        for k in ["material", "machine"] {
            let safe = card_safe(o.get(k).and_then(Value::as_str).unwrap_or(""));
            o.insert(k.into(), safe.into());
        }
    }
    let c: CardOptions = serde_json::from_value(Value::Object(o)).ok()?;
    Some(build_card(&c, &card_texts(tx)))
}

/// Formen der Karte (mm, Karte links unten bei 0, 0) wie tc_insert_card: Flächen und Linien wie sie sind, Texte in
/// Einlinien-Schrift (2 Pt. Linienabstand 170 %, links), jede Schleife eine offene oder geschlossene Linie
pub fn card_shapes(o: &Map<String, Value>, card: &CardResult, tx: &Texts) -> Vec<OwnShape> {
    shapes_with_role(o, card, tx).into_iter().map(|(_, s)| s).collect()
}

/// wie `card_shapes`, dazu die Rolle jeder Form (text, engrave, line, cut) für die Vorschau
fn shapes_with_role<'a>(o: &Map<String, Value>, card: &'a CardResult, tx: &Texts) -> Vec<(&'a str, OwnShape)> {
    let layer = |role: &str| Some((tx.raw(&format!("tcard.layer.{role}")), layer_data(o, role)));
    let mut out = Vec::new();
    for it in &card.items {
        match it {
            Item::Poly { pts, closed, role, ov, cell } => {
                let mut extra = Map::new();
                extra.insert("laserOverride".into(), serde_json::to_value(ov).unwrap_or(Value::Null));
                if let Some(c) = cell {
                    extra.insert("cardCell".into(), serde_json::to_value(c).unwrap_or(Value::Null));
                }
                out.push((role.as_str(), OwnShape { pts: pts.iter().map(|q| [q.x, q.y]).collect(), closed: *closed, mode: "on-line", layer: layer(role), extra }));
            }
            Item::Text { text, x, y, h, align, rot, ov } => {
                // traceSingleLine: zu lange Texte geben nichts
                if text.encode_utf16().count() > 20000 {
                    continue;
                }
                let tr = trace(&TextParams { text: text.clone(), height_mm: *h, italic: false, align: "left".into(), line_spacing: 170.0, letter_spacing: 0.0, width_mm: 0.0 });
                if tr.loops.is_empty() {
                    continue;
                }
                let ov = serde_json::to_value(ov).unwrap_or(Value::Null);
                for (i, pts) in label_loops(*x, *y, align, *rot == Some(true), &tr.loops, tr.width, tr.height).into_iter().enumerate() {
                    let mut extra = Map::new();
                    extra.insert("laserOverride".into(), ov.clone());
                    out.push(("text", OwnShape { pts, closed: tr.closed.get(i).copied().unwrap_or(false), mode: "on-line", layer: layer("text"), extra }));
                }
            }
        }
    }
    out
}

pub struct TestCard {
    o: Map<String, Value>,
    /// Board ohne Z-Strecke (vom Fenster)
    no_z: bool,
    /// „Z bestätigt“ gesperrt – bleibt, sobald einmal keine Z-Strecke gemeldet wurde (wie z_lock in tc.rs)
    z_lock: bool,
}

impl Default for TestCard {
    fn default() -> Self {
        TestCard { o: defaults(), no_z: false, z_lock: false }
    }
}

impl TestCard {
    fn num_row(&mut self, ui: &mut egui::Ui, tx: &Texts, fd: &Field) {
        let (k, key, step, unit, lo, hi) = *fd;
        let mut v = f(&self.o, k);
        if v.is_nan() {
            v = lo;
        }
        if num(ui, tx.t(key), &mut v, lo, hi, step, unit) {
            if COUNTS.contains(&k) {
                v = js_round(v);
            }
            self.o.insert(k.into(), json!(v));
        }
    }
    fn flag(&mut self, ui: &mut egui::Ui, label: String, k: &str) {
        let mut b = self.o.get(k).and_then(Value::as_bool).unwrap_or(false);
        if check(ui, label, &mut b) {
            self.o.insert(k.into(), b.into());
        }
    }
    fn text_field(&mut self, ui: &mut egui::Ui, label: String, k: &str) {
        let mut s = self.o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        if text(ui, label, &mut s, 60) {
            self.o.insert(k.into(), s.into());
        }
    }
    fn panels(&self) -> Vec<String> {
        self.o["panels"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
    }
}

fn section(ui: &mut egui::Ui, s: String) {
    super::form::card_named(ui, s, "sliders");
}

impl Generator for TestCard {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie tc.rs der App: Karte Holz, Felder dunkel, Schnitt rot, Linien und Schrift dunkel
        use super::look::*;
        let dark = egui::Color32::from_rgb(0x2a, 0x1a, 0x0c);
        let p = Paint { body: None, edge: egui::Color32::from_rgb(0xe0, 0x20, 0x20), area: egui::Color32::from_rgba_unmultiplied(0x2a, 0x1a, 0x0c, 160), line: dark, mark: dark };
        Look { legend: false, backdrop: Some((WOOD, 0.0)), ..Look::of(p) }
    }
    fn key(&self) -> &'static str {
        "testCard"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_test_card"
    }
    fn title_key(&self) -> &'static str {
        "tcard.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("tcard.desc")
    }
    fn place_key(&self) -> &'static str {
        "tcard.create"
    }
    fn load(&mut self, saved: &str) {
        // tc_load: kaputter Text -> Vorgaben
        self.o = clean(&serde_json::from_str::<Value>(saved).unwrap_or(Value::Null));
    }
    fn save(&self) -> String {
        Value::Object(self.o.clone()).to_string()
    }
    fn reset(&mut self) {
        self.o = defaults();
        if self.z_lock {
            self.o.insert("zConfirmed".into(), false.into());
        }
    }
    fn cache_key(&self) -> String {
        format!("{}{}", self.save(), self.no_z)
    }
    fn machine(&mut self, no_z: bool) {
        self.no_z = no_z;
        if no_z {
            self.z_lock = true;
            self.o.insert("zConfirmed".into(), false.into());
        }
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        section(ui, tx.t("tcard.s.card"));
        crate::tcardread::button(ui, tx);
        if c.mode != "laser" {
            super::form::note(ui, tx.t("tcard.notLaser"), crate::theme::WARNING, false);
        }
        let mut lt = self.o["laserType"].as_str().unwrap_or("other").to_string();
        if pick(ui, tx, "tc-laserType", tx.t("tcard.laserType"), &mut lt, &LASER_TYPES, "tcard.type.") {
            self.o.insert("laserType".into(), lt.into());
        }
        for fd in &CARD[..3] {
            self.num_row(ui, tx, fd);
        }
        self.text_field(ui, tx.t("tcard.material"), "material");
        self.num_row(ui, tx, &CARD[3]);
        self.text_field(ui, tx.t("tcard.machine"), "machine");
        let mut hd = self.o["header"].as_bool().unwrap_or(false);
        ui.label(tx.t("tcard.header")).on_hover_text(tx.t("tcard.headerTip"));
        if super::tick(ui, true, &mut hd) {
            self.o.insert("header".into(), hd.into());
        }
        self.flag(ui, tx.t("tcard.outline"), "outline");
        self.num_row(ui, tx, &CELL);
        section(ui, tx.t("tcard.s.engrave"));
        for fd in &ENGRAVE {
            self.num_row(ui, tx, fd);
        }
        section(ui, tx.t("tcard.s.cut"));
        for fd in &CUT {
            self.num_row(ui, tx, fd);
        }
        self.flag(ui, tx.t("tcard.cutAir"), "cutAir");
        section(ui, tx.t("tcard.s.text"));
        for fd in &TEXT {
            self.num_row(ui, tx, fd);
        }
        // Felder der Karte: Haken in der Reihenfolge von PANEL_IDS, Tipp = wie man es abliest
        section(ui, tx.t("tcard.s.panels"));
        let have = self.panels();
        let mut list = Vec::new();
        for p in PANEL_IDS {
            let mut on = have.iter().any(|h| h == p);
            let tip = tx.t(&format!("tcard.read.{p}"));
            ui.label(tx.t(&format!("tcard.p.{p}"))).on_hover_text(&tip);
            super::tick(ui, true, &mut on);
            if on {
                list.push(Value::from(p));
            }
        }
        self.o.insert("panels".into(), Value::Array(list));
        if self.panels().iter().any(|p| p == "focus") {
            super::form::note(ui, format!("⚠ {}", tx.t("tcard.focusWarn")), crate::theme::WARNING, false);
            for fd in &FOCUS {
                self.num_row(ui, tx, fd);
            }
            let mut z = self.o["zConfirmed"].as_bool().unwrap_or(false);
            ui.label(tx.t("tcard.zConfirm"));
            if super::tick(ui, !self.z_lock, &mut z) {
                self.o.insert("zConfirmed".into(), z.into());
            }
            // Hinweis zur Leiter nur bei gültigen Werten
            let (st, n) = (f(&self.o, "focusStep"), f(&self.o, "focusSteps"));
            if valid(&self.o) && st.is_finite() && n.is_finite() {
                let up: f64 = to_fixed(st * (n - 1.0), 2).parse().unwrap_or(f64::NAN);
                hint(ui, tx.tv("tcard.focusInfo", &[("up", js_num(up)), ("n", js_num(n)), ("s", js_num(st))]));
            }
        }
        super::form::wide(ui, "help", |ui| ui.collapsing(tx.t("tcard.helpTitle"), |ui| {
            for i in 1..=6 {
                ui.add(egui::Label::new(egui::RichText::new(format!("• {}", tx.t(&format!("tcard.help.{i}")))).small()).wrap());
            }
        }));
    }
    fn build(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        let o = &self.o;
        let Some(card) = card(o, self.no_z, tx) else {
            return Out { info: vec![tx.t("tcard.invalid")], ..Default::default() };
        };
        let fields = card.items.iter().filter(|i| matches!(i, Item::Poly { cell: Some(_), .. })).count();
        let info = tx.tv(
            "tcard.info",
            &[("w", js_num(f(o, "cardW"))), ("h", js_num(f(o, "cardH"))), ("n", card.placed.len().to_string()), ("f", fields.to_string()), ("s", js_num(js_round(card.scale * 100.0)))],
        );
        let mut warn = Vec::new();
        if !card.left.is_empty() {
            let list = card.left.iter().map(|p| tx.t(&format!("tcard.p.{p}"))).collect::<Vec<_>>().join(", ");
            warn.push(tx.tv("tcard.w.left", &[("list", list)]));
        }
        if card.focus_refused {
            warn.push(tx.t(if self.no_z { "tcard.w.noZ" } else { "tcard.w.focus" }));
        }
        if f(o, "cardW") + 10.0 > c.bed[0] || f(o, "cardH") + 10.0 > c.bed[1] {
            warn.push(tx.tv("tcard.w.bed", &[("w", js_num(c.bed[0])), ("h", js_num(c.bed[1]))]));
        }
        // Vorschau: Gravur-Felder als Fläche, Schnitte hell, Linien und Schrift als Linie (nur zum Ansehen)
        let lines: Vec<Line> = shapes_with_role(o, &card, tx)
            .into_iter()
            .map(|(role, s)| {
                let mode = match role {
                    "engrave" => "pocket",
                    "cut" => "outside",
                    _ => "on-line",
                };
                Line { pts: s.pts, closed: s.closed, mode }
            })
            .collect();
        Out {
            parts: vec![Part { lines, label: tx.t("tcard.title") }],
            layout: Layout::Offset([10.0, 10.0]),
            info: vec![info, tx.t("tcard.hint")],
            warn,
            done: String::new(),
        }
    }
    fn own_place(&self, c: &Ctx) -> Option<OwnPlace> {
        let tx = c.tx;
        let card = card(&self.o, self.no_z, tx)?;
        let shapes = card_shapes(&self.o, &card, tx);
        let mut done = tx.tv("tcard.done", &[("n", shapes.len().to_string()), ("p", card.placed.len().to_string())]);
        if !card.left.is_empty() {
            let names = card.left.iter().map(|p| tx.t(&format!("tcard.p.{p}"))).collect::<Vec<_>>().join(", ");
            done.push_str(&format!("\n⚠ {}", tx.tv("tcard.w.left", &[("list", names)])));
        }
        Some(OwnPlace { shapes, prefix: "tcard", source: tx.raw("tcard.title"), offset: [10.0, 10.0], done })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gens::place_own;
    use crate::project::Project;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [400.0, 300.0], mode: "laser", tool_d: None }
    }
    fn empty_project() -> Project {
        Project::parse(r#"{"format":"cnc-craft-project","version":1,"bed":{"w":400,"h":300},"shapes":[]}"#).ok().unwrap()
    }

    #[test]
    fn defaults_are_the_apps_default_card() {
        let d = defaults();
        assert_eq!(d.len(), 38);
        let keys: Vec<&str> = d.keys().map(String::as_str).collect();
        assert_eq!(&keys[..10], &["laserType", "laserW", "cardW", "cardH", "material", "thickness", "machine", "header", "outline", "panels"]);
        assert_eq!(keys.last(), Some(&"zConfirmed"));
        assert_eq!(d["panels"].as_array().unwrap().len(), 12);
        assert!(!d["panels"].as_array().unwrap().iter().any(|p| p == "focus"));
        assert_eq!((f(&d, "cardW"), f(&d, "cardH"), f(&d, "interval"), f(&d, "cell"), f(&d, "focusStep")), (170.0, 150.0, 0.1, 6.0, 0.5));
        assert!(valid(&d));
    }

    #[test]
    fn clean_keeps_known_values_and_repairs_the_rest() {
        let raw = json!({
            "laserType": "laser", "cardW": 999, "cardH": "big", "material": "x".repeat(80), "header": 1, "outline": false,
            "panels": ["focus", "cut", 5, "nope", "engrave", "cut"], "thickness": -2, "unknown": 1
        });
        let o = clean(&raw);
        assert_eq!(o["laserType"], "other");
        assert_eq!((f(&o, "cardW"), f(&o, "cardH"), f(&o, "thickness")), (999.0, 150.0, -2.0));
        assert_eq!(o["material"].as_str().unwrap().len(), 60);
        assert_eq!((o["header"].as_bool(), o["outline"].as_bool()), (Some(true), Some(false)));
        assert_eq!(o["panels"], json!(["engrave", "cut", "focus"]));
        assert!(!o.contains_key("unknown"));
        // ungültige Zahlen bleiben stehen, die Karte meldet „Bitte Werte prüfen“
        assert!(!valid(&o));
        assert_eq!(clean(&Value::Null), defaults());
        // Laden + Speichern geben dieselben Werte zurück
        let mut g = TestCard::default();
        g.load(&json!({ "cell": 8, "laserType": "co2" }).to_string());
        assert_eq!((f(&g.o, "cell"), g.o["laserType"].as_str()), (8.0, Some("co2")));
        let mut h = TestCard::default();
        h.load(&g.save());
        assert_eq!(h.o, g.o);
        h.load("not json");
        assert_eq!(h.o, defaults());
    }

    #[test]
    fn valid_has_the_limits_of_the_window() {
        let d = defaults();
        for (k, bad, good) in [("cardW", 29.0, 30.0), ("cell", 40.5, 40.0), ("kerfMax", 0.04, 0.05), ("eCols", 16.0, 15.0), ("interval", 0.0, 0.01), ("refSpeed", 0.5, 1.0)] {
            let mut o = d.clone();
            o.insert(k.into(), json!(bad));
            assert!(!valid(&o), "{k}={bad}");
            o.insert(k.into(), json!(good));
            assert!(valid(&o), "{k}={good}");
        }
        let mut o = d.clone();
        o.insert("cardW".into(), Value::Null);
        assert!(!valid(&o));
    }

    #[test]
    fn no_z_reads_132_like_the_app() {
        assert!(!no_z(false, Some("0")));
        assert!(!no_z(true, None));
        assert!(!no_z(true, Some("200.000")));
        assert!(no_z(true, Some("0.000")));
        assert!(no_z(true, Some("-5")));
        assert!(no_z(true, Some("abc")));
        assert!(!no_z(true, Some(" 12abc")));
    }

    #[derive(serde::Deserialize)]
    struct LbCase {
        name: String,
        lb: Value,
        tr: Value,
        want: Vec<Vec<Value>>,
    }

    /// Zwilling: labelLoops aus src/materialGrid.ts (tests/fixtures/labelloops-twins.json, node tests/labelloops-fixtures.ts) – Bit für Bit
    #[test]
    fn label_loops_like_typescript() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/labelloops-twins.json")).expect("recorded results in native/tests/fixtures");
        let cases: Vec<LbCase> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 30, "too few cases: {}", cases.len());
        let xy = |q: &Value| [q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap()];
        let mut points = 0;
        for c in &cases {
            let loops: Vec<Vec<XY>> = c.tr["loops"].as_array().unwrap().iter().map(|l| l.as_array().unwrap().iter().map(xy).collect()).collect();
            let got = label_loops(c.lb["x"].as_f64().unwrap(), c.lb["y"].as_f64().unwrap(), c.lb["align"].as_str().unwrap(), c.lb["rot"] == json!(true), &loops, c.tr["width"].as_f64().unwrap(), c.tr["height"].as_f64().unwrap());
            assert_eq!(got.len(), c.want.len(), "{}", c.name);
            for (g, w) in got.iter().zip(&c.want) {
                assert_eq!(g.len(), w.len(), "{}", c.name);
                for (a, b) in g.iter().zip(w) {
                    let b = xy(b);
                    assert!(a[0].to_bits() == b[0].to_bits() && a[1].to_bits() == b[1].to_bits(), "{}: {a:?} != {b:?}", c.name);
                    points += 1;
                }
            }
        }
        assert!(points > 300, "{points}");
    }

    #[test]
    fn card_geometry_stays_english_and_has_no_question_marks() {
        let mut o = defaults();
        o.insert("material".into(), json!("椴木 3 mm"));
        o.insert("machine".into(), json!("我的激光机"));
        let zh = Texts::new("zh");
        let header_of = |o: &Map<String, Value>, tx: &Texts| {
            let c = card(o, false, tx).unwrap();
            let t = c.items.iter().rev().find_map(|it| match it {
                Item::Text { text, .. } if text.contains("mm") && text.contains('W') => Some(text.clone()),
                _ => None,
            });
            t.unwrap_or_default()
        };
        let header = header_of(&o, &zh);
        assert!(!header.is_empty(), "header text missing");
        assert!(header.contains("Diode") || header.contains("Laser"), "{header}");
        assert!(!header.contains('?'), "question mark in card text: {header}");
        assert!(header.is_ascii(), "non-ASCII card text: {header}");
        let texts = card_texts(&zh);
        assert_eq!(texts.get("tcard.p.ruler").map(String::as_str), Some("Ruler"));
        assert_eq!(texts.get("tcard.p.wedge").map(String::as_str), Some("Gray wedge"));
        // die anderen Sprachen behalten ihre Texte und ihre Umlaute
        let de = Texts::new("de");
        o.insert("material".into(), json!("Pappel, geölt"));
        assert!(header_of(&o, &de).contains("Pappel, geölt"), "{}", header_of(&o, &de));
        assert_eq!(card_texts(&de).get("tcard.p.ruler").map(String::as_str), Some("Lineal"));
    }

    #[test]
    fn shapes_follow_the_card_items() {
        let tx = Texts::new("en");
        let o = defaults();
        let card = card(&o, false, &tx).unwrap();
        assert!(card.left.is_empty(), "{:?}", card.left);
        let shapes = card_shapes(&o, &card, &tx);
        let polys: Vec<&Item> = card.items.iter().filter(|i| matches!(i, Item::Poly { .. })).collect();
        let with_cell = shapes.iter().filter(|s| s.extra.contains_key("cardCell")).count();
        let cells = polys.iter().filter(|i| matches!(i, Item::Poly { cell: Some(_), .. })).count();
        assert_eq!(with_cell, cells);
        assert!(cells > 40, "{cells}");
        assert!(shapes.len() > polys.len(), "texts add lines");
        // Flächen und Linien unverändert (Punkt für Punkt), Texte als Schleifen der Einlinien-Schrift – in der Reihenfolge der Karte
        let mut at = 0;
        for it in &card.items {
            match it {
                Item::Poly { pts, closed, role, ov, cell } => {
                    let s = &shapes[at];
                    at += 1;
                    assert_eq!(s.pts, pts.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>());
                    assert_eq!(s.closed, *closed);
                    assert_eq!(s.mode, "on-line");
                    assert_eq!(s.layer.as_ref().unwrap().0, tx.raw(&format!("tcard.layer.{role}")));
                    assert_eq!(s.layer.as_ref().unwrap().1, layer_data(&o, role));
                    assert_eq!(s.extra["laserOverride"], serde_json::to_value(ov).unwrap());
                    assert_eq!(s.extra.get("cardCell"), cell.as_ref().map(|c| serde_json::to_value(c).unwrap()).as_ref());
                }
                Item::Text { text, x, y, h, align, rot, ov } => {
                    let tr = trace(&TextParams { text: text.clone(), height_mm: *h, italic: false, align: "left".into(), line_spacing: 170.0, letter_spacing: 0.0, width_mm: 0.0 });
                    for (i, want) in label_loops(*x, *y, align, *rot == Some(true), &tr.loops, tr.width, tr.height).into_iter().enumerate() {
                        let s = &shapes[at];
                        at += 1;
                        assert_eq!(s.pts, want, "{text}");
                        assert_eq!(s.closed, tr.closed.get(i).copied().unwrap_or(false));
                        assert_eq!(s.layer.as_ref().unwrap().0, "Test card text");
                        assert_eq!(s.extra["laserOverride"], serde_json::to_value(ov).unwrap());
                        assert!(!s.extra.contains_key("cardCell"));
                    }
                }
            }
        }
        assert_eq!(at, shapes.len());
    }

    #[test]
    fn placing_makes_the_layers_once_and_one_group() {
        let tx = Texts::new("en");
        let g = TestCard::default();
        let c = ctx(&tx);
        let op = g.own_place(&c).unwrap();
        let mut p = empty_project();
        let mut seed = 11;
        let made = place_own(&op, &mut p, &mut seed);
        assert_eq!(made.len(), op.shapes.len());
        assert!(op.done.contains(&made.len().to_string()));
        let layers = p.data["laserLayers"].as_array().unwrap().clone();
        let names: Vec<&str> = layers.iter().map(|l| l["name"].as_str().unwrap()).collect();
        // angelegt in der Reihenfolge des ersten Gebrauchs (Texte zuerst, der Umriss zuletzt)
        assert_eq!(names.first(), Some(&"Test card text"));
        assert_eq!(names.last(), Some(&"Test card cut"));
        // „line“ nutzt nur die Fokus-Leiter (ab Werk aus)
        assert_eq!(names.len(), 3);
        let cut = &layers[2];
        assert_eq!((cut["mode"].as_str(), cut["power"].as_f64(), cut["speed"].as_f64(), cut["air"].as_bool()), (Some("line"), Some(100.0), Some(300.0), Some(true)));
        let eng = layers.iter().find(|l| l["name"] == "Test card engrave").unwrap();
        assert_eq!((eng["mode"].as_str(), eng["interval"].as_f64(), eng["power"].as_f64()), (Some("fill"), Some(0.1), Some(40.0)));
        // eine Gruppe „tcard-…“, Quelle = Titel, Felder wie createPolyline
        let gid = made[0]["groupId"].as_str().unwrap().to_string();
        assert!(gid.starts_with("tcard-"));
        for (s, sh) in made.iter().zip(&op.shapes) {
            assert_eq!(s["groupId"], gid.as_str());
            assert_eq!(s["source"], "Laser test card");
            let lid = s["laserLayerId"].as_str().unwrap();
            let l = layers.iter().find(|l| l["id"] == lid).unwrap();
            assert_eq!(l["name"].as_str(), sh.layer.as_ref().map(|x| x.0.as_str()));
            let pts: Vec<XY> = s["points"].as_array().unwrap().iter().map(|q| [q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap()]).collect();
            assert_eq!(pts, sh.pts.iter().map(|q| [(q[0] + 10.0) * 2.0, (q[1] + 10.0) * 2.0]).collect::<Vec<_>>());
            assert_eq!((s["millingMode"].as_str(), s["millingDepth"].as_f64(), s["closed"].as_bool()), (Some("on-line"), Some(-2.0), Some(sh.closed)));
        }
        let cell = made.iter().find(|s| s.get("cardCell").is_some()).unwrap();
        let keys: Vec<&str> = cell.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["id", "type", "points", "closed", "x", "y", "w", "h", "rotation", "millingMode", "millingDepth", "groupId", "source", "laserLayerId", "laserOverride", "cardCell"]);
        // zweite Karte mit anderen Schnittwerten: gleiche Ebenen, neue Werte
        let mut g2 = TestCard::default();
        g2.o.insert("cutPower".into(), json!(80.0));
        let made2 = place_own(&g2.own_place(&c).unwrap(), &mut p, &mut seed);
        let layers2 = p.data["laserLayers"].as_array().unwrap();
        assert_eq!(layers2.len(), 3);
        assert_eq!(layers2[2]["id"], cut["id"]);
        assert_eq!(layers2[2]["power"].as_f64(), Some(80.0));
        assert_ne!(made2[0]["groupId"], gid.as_str());
    }

    #[test]
    fn focus_ladder_needs_a_z_axis() {
        let tx = Texts::new("en");
        let c = ctx(&tx);
        let mut g = TestCard::default();
        let mut panels = g.o["panels"].as_array().unwrap().clone();
        panels.push("focus".into());
        g.o.insert("panels".into(), Value::Array(panels));
        g.o.insert("zConfirmed".into(), true.into());
        g.o.insert("cardW".into(), json!(300.0));
        g.o.insert("cardH".into(), json!(250.0));
        let bed = Ctx { bed: [600.0, 600.0], ..c };
        let ok = g.build(&bed);
        assert!(ok.warn.is_empty(), "{:?}", ok.warn);
        assert!(card(&g.o, false, &tx).unwrap().placed.iter().any(|p| p.id == "focus"));
        // die Leiter liegt auf der Ebene „Linie“, jede Stufe mit ihrer Z-Höhe
        let op = g.own_place(&c).unwrap();
        let ladder: Vec<&OwnShape> = op.shapes.iter().filter(|s| s.layer.as_ref().unwrap().0 == "Test card line").collect();
        assert_eq!(ladder.len(), 5);
        assert!(ladder[1].extra["laserOverride"]["zOff"].as_f64() == Some(0.5) && ladder[0].extra["laserOverride"].get("zOff").is_none());
        // Board ohne Z-Strecke: Haken weg und gesperrt, Leiter bleibt weg, Hinweis nennt $132
        g.machine(true);
        assert_eq!(g.o["zConfirmed"], false);
        let out = g.build(&bed);
        assert_eq!(out.warn, vec![tx.t("tcard.w.noZ")]);
        // wieder ohne Einschränkung: der Haken bleibt gesperrt und aus (wie im Fenster der App)
        g.machine(false);
        assert!(g.z_lock);
        assert_eq!(g.build(&bed).warn, vec![tx.t("tcard.w.focus")]);
        assert_ne!(g.cache_key(), {
            let mut h = TestCard { o: g.o.clone(), no_z: true, z_lock: true };
            h.machine(true);
            h.cache_key()
        });
    }

    #[test]
    fn hints_for_bed_size_and_bad_values() {
        let tx = Texts::new("en");
        let g = TestCard::default();
        let small = Ctx { tx: &tx, bed: [170.0, 300.0], mode: "laser", tool_d: None };
        assert_eq!(g.build(&small).warn, vec![tx.tv("tcard.w.bed", &[("w", "170".into()), ("h", "300".into())])]);
        let ok = g.build(&ctx(&tx));
        assert!(ok.ok() && ok.warn.is_empty());
        assert!(ok.info[0].starts_with("170 × 150 mm"), "{}", ok.info[0]);
        let mut bad = TestCard::default();
        bad.o.insert("cell".into(), json!(2.0));
        let out = bad.build(&ctx(&tx));
        assert!(!out.ok());
        assert_eq!(out.info, vec![tx.t("tcard.invalid")]);
        assert!(bad.own_place(&ctx(&tx)).is_none());
        // zu kleine Karte: Felder fallen weg und werden genannt
        let mut tiny = TestCard::default();
        tiny.o.insert("cardW".into(), json!(40.0));
        tiny.o.insert("cardH".into(), json!(40.0));
        let out = tiny.build(&ctx(&tx));
        assert!(out.warn.iter().any(|w| w.starts_with("Doesn't fit")), "{:?}", out.warn);
        assert!(tiny.own_place(&ctx(&tx)).unwrap().done.contains("\n⚠ Doesn't fit"));
    }
}
