//! PLANFRÄSEN im Probestück (Extras → „Opferplatte planen“) – Ablauf wie src-ui/facingh.rs, Fenster wie src-ui/facew.rs.
//! Fläche, Tiefe, Werkzeug wählen, „Als Auftrag laden“. Bahn und Programm rechnet src-wasm/facing.rs (unverändert
//! eingebunden). Geladen wird nur – gestartet wird an der Maschine wie jeder Auftrag mit eigenem Klick.
use crate::facing;
use crate::jobtext::{ascii, js_string};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::texts::Texts;
use crate::theme;
use eframe::egui::{self, RichText};
use serde_json::Value;
use std::collections::HashMap;

pub const KEY: &str = "cnc_craft_facing";
const SAFE_Z: f64 = 5.0;
/// DEFAULT_PLUNGE in toolLibrary.ts
const DEFAULT_PLUNGE: f64 = 300.0;
const FACE_TEXTS: [&str; 10] = ["face.gcHead", "gc.tool", "gc.unitMm", "gc.absolute", "gc.safeZ", "gc.spindleOn", "gc.spinUp", "gc.spindleOff", "gc.park", "gc.end"];
/// Feld im Fenster → Wert, Text, Schritt, Hinweis
pub const FIELDS: [(&str, &str, &str, f64, &str); 7] = [
    ("face-x0", "x0", "c3d.posX", 0.1, ""),
    ("face-y0", "y0", "c3d.posY", 0.1, ""),
    ("face-w", "w", "c3d.sizeX", 0.1, ""),
    ("face-h", "h", "c3d.sizeY", 0.1, ""),
    ("face-depth", "depth", "face.depth", 0.1, "face.depthTip"),
    ("face-stepz", "stepZ", "c3d.stepDown", 0.1, ""),
    ("face-over", "over", "face.over", 5.0, ""),
];

/// FacingStart der App: Fläche, Dicke vorher, Höhe des Modells, Opferplatte, Bett
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub x0: f64,
    pub y0: f64,
    pub w: f64,
    pub h: f64,
    pub thick: f64,
    pub height: f64,
    pub spoil: bool,
    pub bed: Option<[f64; 2]>,
}

impl Start {
    /// „Opferplatte planen“ (Extras → surface in edcmd.rs): das ganze Bett, eine Seite
    pub fn spoil(bed: [f64; 2]) -> Start {
        Start { x0: 0.0, y0: 0.0, w: bed[0], h: bed[1], thick: 0.0, height: 0.0, spoil: true, bed: Some(bed) }
    }
}

fn num(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}
/// JS-Wahrheitswert einer Zahl/eines Werts
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        _ => true,
    }
}
/// `+(v).toFixed(n)`
fn fixed_num(v: f64, n: usize) -> f64 {
    to_fixed(v, n).parse::<f64>().unwrap_or(f64::NAN)
}

/// Werkzeug-Vorschlag: Planfräser, sonst der größte Schaft-/Torusfräser, sonst das erste
pub fn pick_tool(tools: &[Value]) -> Option<&Value> {
    let biggest = |f: &dyn Fn(&str) -> bool| -> Option<&Value> {
        let mut l: Vec<&Value> = tools.iter().filter(|t| f(t.get("type").and_then(Value::as_str).unwrap_or(""))).collect();
        // sort((a, b) => b.diameter - a.diameter) – stabil; NaN zählt als gleich
        l.sort_by(|a, b| {
            let d = num(b, "diameter") - num(a, "diameter");
            if d > 0.0 {
                std::cmp::Ordering::Greater
            } else if d < 0.0 {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        });
        l.first().copied()
    };
    biggest(&|t| t == "facemill").or_else(|| biggest(&|t| t == "endmill" || t == "bullnose")).or_else(|| tools.first())
}

/// Werte des Fensters (o in facingh.rs)
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub start: Start,
    pub x0: f64,
    pub y0: f64,
    pub w: f64,
    pub h: f64,
    pub depth: f64,
    pub step_z: f64,
    pub over: f64,
    pub dir: String,
    pub tool_id: Value,
    pub tools: Vec<Value>,
    /// Zustellung folgt dem Werkzeug, bis man sie selbst ändert
    pub auto: bool,
}

/// Was das Fenster zeigt
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub info: String,
    pub warn: String,
    pub off: bool,
}

impl Face {
    /// setup() in facingh.rs: Vorgaben, gespeicherte Wahl, Zustellung aus dem Werkzeug. Kein Werkzeug = None
    pub fn new(start: Start, tools: Vec<Value>, saved: Option<&Value>) -> Option<Face> {
        let first = pick_tool(&tools)?.get("id").cloned().unwrap_or(Value::Null);
        let mut f = Face {
            x0: start.x0,
            y0: start.y0,
            w: start.w,
            h: start.h,
            start,
            depth: 0.5,
            step_z: 0.0,
            over: 60.0,
            dir: "x".into(),
            tool_id: first,
            tools,
            auto: true,
        };
        if let Some(s) = saved {
            for k in ["depth", "over"] {
                if let Some(v) = s.get(k).and_then(Value::as_f64).filter(|v| *v > 0.0) {
                    if k == "depth" {
                        f.depth = v;
                    } else {
                        f.over = v;
                    }
                }
            }
            if let Some(d) = s.get("dir").and_then(Value::as_str).filter(|d| *d == "x" || *d == "y") {
                f.dir = d.into();
            }
            if let Some(tid) = s.get("toolId") {
                if f.tools.iter().any(|x| x.get("id").unwrap_or(&Value::Null) == tid) {
                    f.tool_id = tid.clone();
                }
            }
        }
        f.step_z = f.step_from_tool();
        Some(f)
    }

    pub fn spoil(&self) -> bool {
        self.start.spoil
    }
    /// Opferplatte: eigene Texte (face.spoil.*)
    pub fn k(&self, key: &str) -> String {
        match (self.spoil(), key.strip_prefix("face.")) {
            (true, Some(rest)) => format!("face.spoil.{rest}"),
            _ => key.to_string(),
        }
    }
    pub fn tool(&self) -> Value {
        self.tools.iter().find(|x| x.get("id").unwrap_or(&Value::Null) == &self.tool_id).or_else(|| self.tools.first()).cloned().unwrap_or(Value::Null)
    }
    fn step_from_tool(&self) -> f64 {
        let t = self.tool();
        let s = if truthy(t.get("stepZ")) { num(&t, "stepZ") } else { 1.0 };
        self.depth.min(fixed_num(s, 2))
    }
    fn auto_step(&mut self) {
        if self.auto {
            self.step_z = self.step_from_tool();
        }
    }
    pub fn get(&self, f: &str) -> f64 {
        match f {
            "x0" => self.x0,
            "y0" => self.y0,
            "w" => self.w,
            "h" => self.h,
            "depth" => self.depth,
            "stepZ" => self.step_z,
            "over" => self.over,
            _ => f64::NAN,
        }
    }
    /// Eingabe in ein Feld (Text wie im Feld; parseFloat)
    pub fn input(&mut self, id: &str, raw: &str) {
        let Some(&(_, f, ..)) = FIELDS.iter().find(|x| x.0 == id) else { return };
        let v = crate::rpanel::parse_float(raw);
        if v.is_finite() && (v >= 0.0 || f == "x0" || f == "y0") {
            match f {
                "x0" => self.x0 = v,
                "y0" => self.y0 = v,
                "w" => self.w = v,
                "h" => self.h = v,
                "depth" => self.depth = v,
                "stepZ" => self.step_z = v,
                _ => self.over = v,
            }
        }
        if f == "stepZ" {
            self.auto = false;
        }
        if f == "depth" {
            self.auto_step();
        }
    }
    pub fn set_tool(&mut self, id: Value) {
        self.tool_id = id;
        self.auto_step();
    }
    pub fn set_dir(&mut self, d: &str) {
        self.dir = d.into();
    }

    /// FacingParams (params() in facingh.rs)
    pub fn params(&self) -> facing::Params {
        let tl = self.tool();
        let feed = if truthy(tl.get("feedrate")) { num(&tl, "feedrate") } else { 800.0 };
        let plunge = match tl.get("plungeFeed") {
            None | Some(Value::Null) => DEFAULT_PLUNGE,
            Some(v) => v.as_f64().unwrap_or(f64::NAN),
        };
        facing::Params {
            x0: self.x0,
            y0: self.y0,
            w: self.w,
            h: self.h,
            depth: self.depth,
            step_z: if self.step_z != 0.0 && !self.step_z.is_nan() { self.step_z } else { self.depth },
            tool_d: crate::reliefcam::cut_diameter(&tl),
            step_over: self.over / 100.0,
            feed,
            plunge,
            safe_z: SAFE_Z,
            along_x: self.dir == "x",
            bounds: self.start.bed.map(|b| [0.0, 0.0, b[0], b[1]]),
        }
    }

    /// facingJsonOk: alle Zahlen endlich
    fn json_ok(p: &facing::Params) -> bool {
        [p.x0, p.y0, p.w, p.h, p.depth, p.step_z, p.tool_d, p.step_over, p.feed, p.plunge, p.safe_z].iter().all(|v| v.is_finite())
            && p.bounds.is_none_or(|b| b.iter().all(|v| v.is_finite()))
    }

    /// refresh() in facingh.rs
    pub fn shown(&self, tx: &Texts) -> Shown {
        let p = self.params();
        let res = if Face::json_ok(&p) { facing::path(&p) } else { facing::Path { lines: Vec::new(), passes: 0.0, rows: 0.0, length: 0.0 } };
        let min = res.length / p.feed.max(1.0);
        let lines = res.lines.len();
        let (thick, depth, height) = (self.start.thick, self.depth, self.start.height);
        let info = if lines > 0 {
            let mut s = tx.tv(&self.k("face.info"), &[("n", js_num(res.passes)), ("r", js_num(res.rows)), ("m", js_num(1f64.max(js_round(min))))]);
            if thick > 0.0 {
                let a = fixed_num(thick - 2.0 * depth, 2);
                s += &format!(" {}", tx.tv("face.after", &[("a", js_num(a)), ("b", js_num(thick))]));
            }
            s
        } else {
            tx.t("face.invalid")
        };
        let warn = if thick > 0.0 && height > 0.0 && thick - 2.0 * depth < height - 1e-6 { tx.tv("face.warnThin", &[("h", js_num(height))]) } else { String::new() };
        Shown { info, warn, off: lines == 0 }
    }

    /// Programm für eine Seite (facing_gcode in facingh.rs); None = keine Bahn
    pub fn gcode(&self, tx: &Texts, spindle: &str) -> Option<String> {
        let tl = self.tool();
        let rpm = if truthy(tl.get("rpm")) { num(&tl, "rpm") } else { 12000.0 };
        let p = self.params();
        let d = num(&tl, "diameter");
        if !(Face::json_ok(&p) && d.is_finite() && rpm.is_finite()) {
            return None;
        }
        let texts: HashMap<String, String> = FACE_TEXTS.iter().map(|k| (k.to_string(), ascii(&tx.raw(k)))).collect();
        let name = ascii(&tl.get("name").map(js_string).unwrap_or_default());
        facing::gcode(&p, &texts, &name, d, rpm, spindle)
    }

    /// gespeicherte Wahl (beim Laden)
    pub fn stored(&self) -> String {
        // JSON.stringify: Zahlen wie in JavaScript
        format!(r#"{{"depth":{},"over":{},"dir":{},"toolId":{}}}"#, js_num(self.depth), js_num(self.over), Value::from(self.dir.clone()), self.tool_id)
    }
    pub fn job_name(&self, tx: &Texts) -> String {
        tx.tv(&self.k("face.jobName"), &[("d", js_num(self.depth))])
    }
    pub fn loaded(&self, tx: &Texts) -> String {
        tx.tv(&self.k("face.loaded"), &[("d", js_num(self.depth))])
    }
    /// Text eines Felds (`+v.toFixed(3)`)
    pub fn field_text(&self, f: &str) -> String {
        js_num(fixed_num(self.get(f), 3))
    }
    /// Liste der Werkzeuge: „Name · ØD · Art“
    pub fn tool_label(t: &Value, tx: &Texts) -> String {
        let s = |k: &str| t.get(k).map(js_string).unwrap_or_else(|| "undefined".into());
        format!("{} · Ø{} · {}", s("name"), s("diameter"), tx.t(&format!("tl.type.{}", s("type"))))
    }
}

/// Extras → „Opferplatte planen“ (surface in edcmd.rs): nur Fräse, das ganze Bett; Fehler = Meldung für die Konsole
pub fn open_spoil(project: &crate::project::Project, st: &crate::settings::Settings, tx: &Texts) -> Result<Face, String> {
    if project.bed_mode(project.active) != "mill" {
        return Err(tx.t("face.spoil.millOnly"));
    }
    open(Start::spoil(project.bed), project, st, tx)
}

/// Fenster mit dieser Fläche öffnen (setup() in facingh.rs); ohne Werkzeug eine Meldung
pub fn open(start: Start, project: &crate::project::Project, st: &crate::settings::Settings, tx: &Texts) -> Result<Face, String> {
    let tools = crate::gcode::Job { project, settings: st, tx, grbl: None }.tools_mill();
    Face::new(start, tools, st.json(KEY).as_ref()).ok_or_else(|| tx.t("face.noTool"))
}

/// Fenster: Feld-Texte (bis zur nächsten Eingabe)
pub struct FaceWin {
    pub f: Face,
    texts: Vec<String>,
}

pub enum Act {
    None,
    Close,
    Load,
}

impl FaceWin {
    pub fn new(f: Face) -> Self {
        let texts = FIELDS.iter().map(|x| f.field_text(x.1)).collect();
        FaceWin { f, texts }
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> Act {
        let mut act = Act::None;
        let mut open = true;
        let sh = self.f.shown(tx);
        crate::theme::window(format!("🪵 {}", tx.t(&self.f.k("face.title")))).id(egui::Id::unique("facing")).open(&mut open).collapsible(false).resizable(false).default_width(460.0).show(ctx, |ui| {
            ui.add(egui::Label::new(RichText::new(tx.t(&self.f.k("face.intro"))).color(theme::MUTED)).wrap());
            ui.add_space(6.0);
            egui::Grid::new("face-grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                let row = |me: &mut FaceWin, ui: &mut egui::Ui, i: usize| {
                    let (id, _, label, _, tip) = FIELDS[i];
                    let unit = if id == "face-over" { "%" } else { "mm" };
                    let l = ui.label(tx.t(label));
                    if !tip.is_empty() {
                        l.on_hover_text(tx.t(tip));
                    }
                    ui.horizontal(|ui| {
                        let r = ui.add(egui::TextEdit::singleline(&mut me.texts[i]).desired_width(90.0));
                        if let Some(raw) = crate::calcnum::live(&mut me.texts[i], &r) {
                            me.f.input(id, &raw);
                            // Zustellung folgt dem Abtrag: Feld nachziehen
                            if id == "face-depth" && me.f.auto {
                                me.texts[5] = me.f.field_text("stepZ");
                            }
                        }
                        ui.label(unit);
                    });
                    ui.end_row();
                };
                for i in 0..5 {
                    row(self, ui, i);
                }
                ui.label(tx.t("face.tool"));
                let cur = self.f.tool();
                egui::ComboBox::from_id_salt("face-tool").selected_text(Face::tool_label(&cur, tx)).width(260.0).show_ui(ui, |ui| {
                    for t in self.f.tools.clone() {
                        let id = t.get("id").cloned().unwrap_or(Value::Null);
                        if ui.selectable_label(id == self.f.tool_id, Face::tool_label(&t, tx)).clicked() {
                            self.f.set_tool(id);
                            if self.f.auto {
                                self.texts[5] = self.f.field_text("stepZ");
                            }
                        }
                    }
                });
                ui.end_row();
                for i in 5..7 {
                    row(self, ui, i);
                }
                ui.label(tx.t("c3d.dir"));
                ui.horizontal(|ui| {
                    for (d, k) in [("x", "c3d.dirX"), ("y", "c3d.dirY")] {
                        if ui.radio(self.f.dir == d, tx.t(k)).clicked() {
                            self.f.set_dir(d);
                        }
                    }
                });
                ui.end_row();
            });
            ui.add_space(4.0);
            ui.label(RichText::new(&sh.info).color(theme::MUTED));
            if !sh.warn.is_empty() {
                ui.label(RichText::new(&sh.warn).color(theme::WARNING));
            }
            ui.add_space(4.0);
            for i in 1..=(if self.f.spoil() { 3 } else { 4 }) {
                ui.label(format!("{i}. {}", tx.t(&self.f.k(&format!("face.step{i}")))));
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.add_enabled(!sh.off, egui::Button::new(tx.t("c3d.load"))).clicked() {
                    act = Act::Load;
                }
                if ui.button(tx.t("dlg.close")).clicked() {
                    act = Act::Close;
                }
            });
        });
        if !open {
            act = Act::Close;
        }
        act
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;
    use crate::settings::Settings;

    fn cases() -> Vec<Value> {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/facing-twins.json")).expect("facing-twins.json – node native/tests/facing-fixtures.ts");
        serde_json::from_str(&text).unwrap()
    }

    /// ZWILLING: dieselben Werte, Hinweise und dasselbe Programm wie die App (src-ui/facingh.rs), Zeichen für Zeichen
    #[test]
    fn twin_facing_like_the_app() {
        let all = cases();
        assert!(all.len() >= 14);
        for c in &all {
            let name = c["name"].as_str().unwrap();
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let st = Settings::from_map(c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect());
            let project = Project::parse(&c["project"].to_string()).ok().unwrap();
            let log: Vec<String> = c["log"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            let res = match c.get("start") {
                Some(s) => {
                    let n = |k: &str| s[k].as_f64().unwrap_or(0.0);
                    let start = Start { x0: n("x0"), y0: n("y0"), w: n("w"), h: n("h"), thick: n("thick"), height: n("height"), spoil: s["spoil"].as_bool().unwrap_or(false), bed: None };
                    open(start, &project, &st, &tx)
                }
                None => open_spoil(&project, &st, &tx),
            };
            let mut f = match res {
                Err(m) => {
                    assert_eq!(vec![m], log, "{name}");
                    continue;
                }
                Ok(f) => f,
            };
            assert!(log.is_empty(), "{name}");
            for a in c.get("acts").and_then(Value::as_array).into_iter().flatten() {
                let a: Vec<&str> = a.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
                match a[0] {
                    "input" => f.input(a[1], a[2]),
                    "tool" => f.set_tool(Value::from(a[1])),
                    _ => f.set_dir(a[1]),
                }
            }
            let o = &c["o"];
            for k in ["x0", "y0", "w", "h", "depth", "stepZ", "over"] {
                assert_eq!(f.get(k), o[k].as_f64().unwrap(), "{name}: {k}");
            }
            assert_eq!((f.dir.as_str(), &f.tool_id, f.auto), (o["dir"].as_str().unwrap(), &o["toolId"], o["auto"].as_bool().unwrap()), "{name}");
            let texts: Vec<String> = FIELDS.iter().map(|x| f.field_text(x.1)).collect();
            assert_eq!(serde_json::to_value(&texts).unwrap(), c["fieldTexts"], "{name}: fields");
            let labels: Vec<String> = f.tools.iter().map(|t| Face::tool_label(t, &tx)).collect();
            assert_eq!(serde_json::to_value(&labels).unwrap(), c["toolLabels"], "{name}: tools");
            assert_eq!(tx.t(&f.k("face.title")), c["title"].as_str().unwrap(), "{name}");
            let steps: Vec<String> = (1..=(if f.spoil() { 3 } else { 4 })).map(|i| tx.t(&f.k(&format!("face.step{i}")))).collect();
            assert_eq!(serde_json::to_value(&steps).unwrap(), c["steps"], "{name}: steps");
            let sh = f.shown(&tx);
            assert_eq!((sh.info.as_str(), sh.warn.as_str(), sh.off), (c["info"].as_str().unwrap(), c["warn"].as_str().unwrap(), c["off"].as_bool().unwrap()), "{name}: shown");
            let spindle = if st.get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
            assert_eq!(f.gcode(&tx, spindle).map(Value::from).unwrap_or(Value::Null), c["gcode"], "{name}: gcode");
            assert_eq!(f.job_name(&tx), c["jobName"].as_str().unwrap(), "{name}");
            assert_eq!(f.loaded(&tx), c["loaded"].as_str().unwrap(), "{name}");
            assert_eq!(f.stored(), c["stored"].as_str().unwrap(), "{name}: stored");
        }
    }
}
