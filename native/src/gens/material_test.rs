//! MATERIAL-TESTRASTER (Extras → Materialtest, Laser) – Felder, Vorgaben, Grenzen und Hinweise wie src-ui/mtestw.rs,
//! Einfügen (Ebenen anlegen, Felder mit eigenen Werten, Beschriftung) wie src-ui/mtinsert.rs. Das Raster samt
//! Beschriftung rechnet `material_test()` aus src-tauri/src/testcard.rs (dieselbe Rechnung wie die App, dort mit
//! Zwillings-Test gegen TypeScript). Nichts geht an die Maschine.
use super::{check, num, pick, Ctx, Generator, Line, OwnPlace, OwnShape, Out, Part, XY};
use crate::jsmath::{js_num, to_fixed};
use crate::testcard::{layout_test, material_test, step, MatOpts, MaterialTestOptions};
use eframe::egui;
use serde_json::{json, Map, Value};

pub const KEY: &str = "cnc_craft_material_test";
const NUM_KEYS: [&str; 14] = ["cols", "pMin", "pMax", "rows", "rMin", "rMax", "speed", "interval", "passes", "cell", "gap", "textH", "labelPower", "labelSpeed"];
const COLS: usize = 0;
const PMIN: usize = 1;
const PMAX: usize = 2;
const ROWS: usize = 3;
const RMIN: usize = 4;
const RMAX: usize = 5;
const SPEED: usize = 6;
const INTERVAL: usize = 7;
const PASSES: usize = 8;
const CELL: usize = 9;
const GAP: usize = 10;
const TEXTH: usize = 11;
const LPOWER: usize = 12;
const LSPEED: usize = 13;
const DEF_N: [f64; 14] = [10.0, 10.0, 100.0, 8.0, 1000.0, 6000.0, 3000.0, 0.1, 1.0, 10.0, 2.0, 3.0, 20.0, 2000.0];

/// MaterialTestOptions der App (mode und rowVar so, wie gespeichert)
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialTest {
    pub mode: String,
    pub row_var: String,
    pub n: [f64; 14],
    pub labels: bool,
}

impl Default for MaterialTest {
    fn default() -> Self {
        MaterialTest { mode: "fill".into(), row_var: "speed".into(), n: DEF_N, labels: true }
    }
}

/// Math.round (x.5 nach oben)
fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

impl MaterialTest {
    /// Werte so, wie das Fenster sie liest (read() in mtestw.rs): Strich-Modus kennt nur „Geschwindigkeit je Zeile“,
    /// Spalten, Zeilen und Durchgänge ganzzahlig
    pub fn read(&self) -> MaterialTest {
        let mode = if self.mode == "line" { "line" } else { "fill" };
        let row_var = if mode == "fill" && self.row_var == "interval" { "interval" } else { "speed" };
        let mut n = self.n;
        for i in [COLS, ROWS, PASSES] {
            n[i] = js_round(n[i]);
        }
        MaterialTest { mode: mode.into(), row_var: row_var.into(), n, labels: self.labels }
    }

    /// valid() in mtestw.rs
    pub fn valid(&self) -> bool {
        let n = &self.n;
        let ok = |i: usize, lo: f64, hi: f64| n[i].is_finite() && n[i] >= lo && n[i] <= hi;
        ok(COLS, 1.0, 30.0)
            && ok(ROWS, 1.0, 30.0)
            && ok(PMIN, 0.0, 100.0)
            && ok(PMAX, 0.0, 100.0)
            && ok(CELL, 1.0, 200.0)
            && ok(GAP, 0.0, 100.0)
            && ok(PASSES, 1.0, 100.0)
            && ok(TEXTH, 0.5, 50.0)
            && ok(LPOWER, 0.0, 100.0)
            && ok(LSPEED, 1.0, 100000.0)
            && if self.row_var == "speed" {
                ok(RMIN, 1.0, 100000.0) && ok(RMAX, 1.0, 100000.0) && ok(INTERVAL, 0.01, 10.0)
            } else {
                ok(RMIN, 0.01, 10.0) && ok(RMAX, 0.01, 10.0) && ok(SPEED, 1.0, 100000.0)
            }
    }

    /// gespeicherte Werte wie `Mt::js()` (Reihenfolge des Fensters)
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("mode".into(), self.mode.clone().into());
        m.insert("rowVar".into(), self.row_var.clone().into());
        for i in [COLS, PMIN, PMAX, ROWS, RMIN, RMAX, SPEED, INTERVAL, PASSES, CELL, GAP] {
            m.insert(NUM_KEYS[i].into(), json!(self.n[i]));
        }
        m.insert("labels".into(), self.labels.into());
        for i in [TEXTH, LPOWER, LSPEED] {
            m.insert(NUM_KEYS[i].into(), json!(self.n[i]));
        }
        Value::Object(m)
    }

    /// `{ ...DEF, ...gespeichert }` (load() in mtestw.rs)
    pub fn from_json(raw: &Value) -> MaterialTest {
        let mut o = MaterialTest::default();
        let Some(m) = raw.as_object() else { return o };
        if let Some(v) = m.get("mode").and_then(Value::as_str) {
            o.mode = v.chars().take(4000).collect();
        }
        if let Some(v) = m.get("rowVar").and_then(Value::as_str) {
            o.row_var = v.chars().take(4000).collect();
        }
        for (i, k) in NUM_KEYS.iter().enumerate() {
            if let Some(v) = m.get(*k).and_then(Value::as_f64).filter(|v| v.is_finite()) {
                o.n[i] = v;
            }
        }
        if let Some(b) = m.get("labels").and_then(Value::as_bool) {
            o.labels = b;
        }
        o
    }

    fn options(&self) -> MaterialTestOptions {
        let n = &self.n;
        MaterialTestOptions {
            mode: self.mode.clone(),
            row_var: self.row_var.clone(),
            cols: n[COLS],
            p_min: n[PMIN],
            p_max: n[PMAX],
            rows: n[ROWS],
            r_min: n[RMIN],
            r_max: n[RMAX],
            speed: n[SPEED],
            interval: n[INTERVAL],
            cell: n[CELL],
            gap: n[GAP],
            labels: self.labels,
            text_h: n[TEXTH],
        }
    }

    /// Formen wie insert() in mtinsert.rs: erst die Felder (Ebene „Testraster Füllung/Linie“, eigene Werte), dann die
    /// Beschriftung (Ebene „Testraster Text“). Punkte in mm (Welt-Pixel / 2), Y nach oben
    pub fn shapes(&self, tx: &crate::texts::Texts) -> Vec<OwnShape> {
        let o = self.options();
        let r = material_test(&o);
        let n = &self.n;
        let pts = |v: &Value| -> Vec<XY> {
            v.as_array().map(|a| a.iter().map(|q| [q["x"].as_f64().unwrap_or(0.0) / 2.0, q["y"].as_f64().unwrap_or(0.0) / 2.0]).collect()).unwrap_or_default()
        };
        let mut test = Map::new();
        test.insert("mode".into(), self.mode.clone().into());
        test.insert("passes".into(), json!(n[PASSES]));
        test.insert("interval".into(), json!(n[INTERVAL]));
        test.insert("speed".into(), json!(n[SPEED]));
        test.insert("power".into(), json!(n[PMAX]));
        let test_layer = (tx.raw(&format!("mt.layer.{}", self.mode)), test);
        let mut out = Vec::new();
        for c in r["cells"].as_array().into_iter().flatten() {
            let mut extra = Map::new();
            extra.insert("laserOverride".into(), json!({ "power": c["power"], "speed": c["speed"], "interval": c["interval"] }));
            out.push(OwnShape { pts: pts(&c["pts"]), closed: true, mode: "on-line", layer: Some(test_layer.clone()), extra });
        }
        if self.labels {
            let mut lab = Map::new();
            lab.insert("mode".into(), "line".into());
            lab.insert("power".into(), json!(n[LPOWER]));
            lab.insert("speed".into(), json!(n[LSPEED]));
            lab.insert("passes".into(), json!(1));
            let lab_layer = (tx.raw("mt.labelLayer"), lab);
            for l in r["labels"].as_array().into_iter().flatten() {
                out.push(OwnShape { pts: pts(&l["pts"]), closed: l["closed"].as_bool().unwrap_or(false), mode: "on-line", layer: Some(lab_layer.clone()), extra: Map::new() });
            }
        }
        out
    }
}

pub struct MatTestGen {
    pub o: MaterialTest,
    /// Zeilen-Größe beim letzten Bild (Wechsel setzt die passenden Standardwerte)
    last_row_var: String,
}

impl Default for MatTestGen {
    fn default() -> Self {
        MatTestGen { o: MaterialTest::default(), last_row_var: "speed".into() }
    }
}

impl Generator for MatTestGen {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        use super::look::*;
        let brown = egui::Color32::from_rgb(0x8a, 0x5a, 0x2b);
        let p = Paint { body: None, edge: brown, area: egui::Color32::from_rgba_unmultiplied(0x8a, 0x5a, 0x2b, 120), line: brown, mark: brown };
        Look::of(p)
    }
    fn key(&self) -> &'static str {
        "materialTest"
    }
    fn store_key(&self) -> &'static str {
        KEY
    }
    fn title_key(&self) -> &'static str {
        "mt.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("mt.desc")
    }
    fn place_key(&self) -> &'static str {
        "mt.create"
    }
    fn load(&mut self, saved: &str) {
        self.o = serde_json::from_str::<Value>(saved).map(|v| MaterialTest::from_json(&v)).unwrap_or_default();
        self.last_row_var = self.o.read().row_var;
    }
    fn save(&self) -> String {
        self.o.read().to_json().to_string()
    }
    fn reset(&mut self) {
        *self = MatTestGen::default();
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        if c.mode != "laser" {
            ui.label("");
            ui.add(egui::Label::new(egui::RichText::new(tx.t("mt.notLaser")).color(crate::theme::WARNING)).wrap());
            ui.end_row();
        }
        let o = &mut self.o;
        // Auswahl-Listen: Texte aus den Laser-Feldern der App
        ui.label(tx.t("mt.mode"));
        egui::ComboBox::from_id_salt("mt-mode").selected_text(tx.t(&format!("laser.mode.{}", if o.mode == "line" { "line" } else { "fill" }))).width(150.0).show_ui(ui, |ui| {
            for m in ["fill", "line"] {
                ui.selectable_value(&mut o.mode, m.to_string(), tx.t(&format!("laser.mode.{m}")));
            }
        });
        ui.end_row();
        let fill = o.mode != "line";
        if fill {
            let mut rv = if o.row_var == "interval" { "interval".to_string() } else { "speed".to_string() };
            if pick(ui, tx, "mt-rowvar", tx.t("mt.rowVar"), &mut rv, &["speed", "interval"], "laser.") {
                o.row_var = rv;
            }
        }
        // Zeilen-Größe gewechselt: passende Standardwerte (mm/min <-> mm)
        let now = o.read().row_var;
        if now != self.last_row_var {
            let d = if now == "speed" { [1000.0, 6000.0] } else { [0.05, 0.3] };
            o.n[RMIN] = d[0];
            o.n[RMAX] = d[1];
            self.last_row_var = now.clone();
        }
        let row_speed = now == "speed";
        let unit = if row_speed { "mm/min" } else { "mm" };
        let (rlo, rhi, rstep) = if row_speed { (1.0, 100000.0, 10.0) } else { (0.01, 10.0, 0.01) };
        num(ui, tx.t("mt.cols"), &mut o.n[COLS], 1.0, 30.0, 1.0, "");
        num(ui, tx.t("mt.pMin"), &mut o.n[PMIN], 0.0, 100.0, 1.0, "%");
        num(ui, tx.t("mt.pMax"), &mut o.n[PMAX], 0.0, 100.0, 1.0, "%");
        num(ui, tx.t("mt.rows"), &mut o.n[ROWS], 1.0, 30.0, 1.0, "");
        num(ui, tx.t("mt.rMin"), &mut o.n[RMIN], rlo, rhi, rstep, unit);
        num(ui, tx.t("mt.rMax"), &mut o.n[RMAX], rlo, rhi, rstep, unit);
        if !row_speed {
            num(ui, tx.t("laser.speed"), &mut o.n[SPEED], 1.0, 100000.0, 100.0, "mm/min");
        }
        if fill && row_speed {
            num(ui, tx.t("laser.interval"), &mut o.n[INTERVAL], 0.01, 10.0, 0.01, "mm");
        }
        num(ui, tx.t("laser.passes"), &mut o.n[PASSES], 1.0, 100.0, 1.0, "×");
        num(ui, tx.t("mt.cell"), &mut o.n[CELL], 1.0, 200.0, 1.0, "mm");
        num(ui, tx.t("mt.gap"), &mut o.n[GAP], 0.0, 100.0, 0.5, "mm");
        check(ui, tx.t("mt.labels"), &mut o.labels);
        if o.labels {
            num(ui, tx.t("mt.textH"), &mut o.n[TEXTH], 0.5, 50.0, 0.5, "mm");
            num(ui, tx.t("mt.labelPower"), &mut o.n[LPOWER], 0.0, 100.0, 1.0, "%");
            num(ui, tx.t("mt.labelSpeed"), &mut o.n[LSPEED], 1.0, 100000.0, 100.0, "mm/min");
        }
        ui.label("");
        ui.add(egui::Label::new(egui::RichText::new(tx.t("mt.hint")).color(crate::theme::MUTED).small()).wrap());
        ui.end_row();
    }
    fn build(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        let m = self.o.read();
        if !m.valid() {
            return Out { warn: vec![tx.t("mt.invalid")], ..Default::default() };
        }
        let n = &m.n;
        let (_, _, w, h) = layout_test(&MatOpts {
            fill: m.mode == "fill",
            row_speed: m.row_var == "speed",
            cols: n[COLS],
            pmin: n[PMIN],
            pmax: n[PMAX],
            rows: n[ROWS],
            rmin: n[RMIN],
            rmax: n[RMAX],
            speed: n[SPEED],
            interval: n[INTERVAL],
            cell: n[CELL],
            gap: n[GAP],
            text_h: n[TEXTH],
        });
        let lm = if m.labels { n[TEXTH] * 4.5 } else { 0.0 };
        let tm = if m.labels { n[TEXTH] * 4.0 } else { 0.0 };
        let shapes = m.shapes(tx);
        let cells = shapes.iter().filter(|s| s.extra.contains_key("laserOverride")).count();
        let lines: Vec<Line> = shapes
            .iter()
            .map(|s| Line { pts: s.pts.clone(), closed: s.closed, mode: if s.extra.contains_key("laserOverride") && m.mode == "fill" { "pocket" } else { "on-line" } })
            .collect();
        let dp = step(n[PMIN], n[PMAX], 1.0, n[COLS], 1) - n[PMIN];
        Out {
            parts: vec![Part { lines, label: tx.raw("mt.title") }],
            info: vec![tx.tv(
                "mt.info",
                &[("n", cells.to_string()), ("w", to_fixed(w + lm, 0)), ("h", to_fixed(h + tm, 0)), ("dp", js_num(dp)), ("pitch", to_fixed(n[CELL] + n[GAP], 1))],
            )],
            done: tx.tv("mt.done", &[("n", cells.to_string())]),
            ..Default::default()
        }
    }
    fn own_place(&self, c: &Ctx) -> Option<OwnPlace> {
        let m = self.o.read();
        if !m.valid() {
            return None;
        }
        let shapes = m.shapes(c.tx);
        let cells = shapes.iter().filter(|s| s.extra.contains_key("laserOverride")).count();
        Some(OwnPlace { shapes, prefix: "mtest", source: c.tx.raw("mt.title"), offset: [0.0, 0.0], done: c.tx.tv("mt.done", &[("n", cells.to_string())]) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gens::place_own;
    use crate::project::Project;
    use crate::texts::Texts;

    #[test]
    fn saved_values_and_limits_like_the_window() {
        let o = MaterialTest::from_json(&json!({ "mode": "line", "rowVar": "interval", "cols": 12.4, "pMin": "x", "labels": false }));
        assert_eq!((o.mode.as_str(), o.row_var.as_str(), o.n[COLS], o.n[PMIN], o.labels), ("line", "interval", 12.4, 10.0, false));
        let r = o.read();
        // Strich: Zeilen immer Geschwindigkeit, Spalten ganzzahlig
        assert_eq!((r.row_var.as_str(), r.n[COLS]), ("speed", 12.0));
        assert!(r.valid());
        let mut bad = MaterialTest::default();
        bad.n[COLS] = 31.0;
        assert!(!bad.valid());
        let mut iv = MaterialTest { row_var: "interval".into(), ..Default::default() };
        assert!(!iv.valid(), "1000–6000 mm sind kein Linienabstand");
        iv.n[RMIN] = 0.05;
        iv.n[RMAX] = 0.3;
        assert!(iv.valid());
        assert_eq!(MaterialTest::from_json(&Value::Null), MaterialTest::default());
        let keys: Vec<String> = MaterialTest::default().to_json().as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys.join(","), "mode,rowVar,cols,pMin,pMax,rows,rMin,rMax,speed,interval,passes,cell,gap,labels,textH,labelPower,labelSpeed");
    }

    #[test]
    fn insert_makes_cells_with_own_values_and_two_layers() {
        let tx = Texts::new("en");
        let o = MaterialTest::default();
        let r = material_test(&o.options());
        let shapes = o.shapes(&tx);
        let cells = r["cells"].as_array().unwrap();
        assert_eq!(cells.len(), 80);
        assert_eq!(shapes.len(), 80 + r["labels"].as_array().unwrap().len());
        // Punkte genau die der Rechnung (Welt-Pixel)
        let mut p = Project::parse(r#"{"format":"cnc-craft-project","version":1,"bed":{"w":400,"h":300},"shapes":[]}"#).ok().unwrap();
        let mut seed = 7u64;
        let op = MatTestGen::default().own_place(&crate::gens::Ctx { tx: &tx, bed: [400.0, 300.0], mode: "laser", tool_d: None }).unwrap();
        let made = place_own(&op, &mut p, &mut seed);
        assert_eq!(made.len(), shapes.len());
        assert_eq!(made[0]["points"], cells[0]["pts"]);
        assert_eq!(made[5]["laserOverride"], json!({ "power": cells[5]["power"], "speed": cells[5]["speed"], "interval": cells[5]["interval"] }));
        assert_eq!(made[0]["millingMode"], "on-line");
        assert_eq!(made[0]["source"], "Material test grid");
        assert!(made[0]["groupId"].as_str().unwrap().starts_with("mtest-"));
        let layers = p.data["laserLayers"].as_array().unwrap();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0]["name"], "Test grid fill");
        assert_eq!((layers[0]["mode"].as_str(), layers[0]["power"].as_f64(), layers[0]["speed"].as_f64()), (Some("fill"), Some(100.0), Some(3000.0)));
        assert_eq!((layers[1]["name"].as_str(), layers[1]["power"].as_f64(), layers[1]["passes"].as_f64()), (Some("Test grid text"), Some(20.0), Some(1.0)));
        assert_eq!(made[0]["laserLayerId"], layers[0]["id"]);
        assert_eq!(made.last().unwrap()["laserLayerId"], layers[1]["id"]);
        // ohne Beschriftung: nur die Felder, eine Ebene
        let mut no = MatTestGen::default();
        no.o.labels = false;
        assert_eq!(no.o.shapes(&tx).len(), 80);
    }
}
