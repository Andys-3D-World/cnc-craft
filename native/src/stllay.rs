//! 3D-MODELL IN SCHICHTEN im Probestück – wie src-ui/stllayw.rs: Fenster aus dem 3D-Import (stlwin.rs) mit Materialdicke,
//! Nummern, Anreiß-Linien, Passstiften, kleiner Vorschau und „Aufs Bett“. Gerechnet wird in src-tauri/src/meshlayers.rs
//! (unverändert eingebunden). Eingefügt wird nur, gestartet wird nichts. Gemerkt wird in `cnc_craft_stl_layers`
//! (nur trial-settings.json über natstore.rs).
use crate::meshlayers::{self, Layers, Opts, Pt};
use crate::modelcore::Model;
use crate::stlslice::{self, View};
use crate::texts::Texts;
use crate::theme::{MUTED, TEXT, WARNING};
use crate::{edit, App};
use eframe::egui::{self, pos2, vec2, Color32, Sense, Stroke};
use serde_json::{json, Map, Value};
use std::sync::Arc;

pub const KEY: &str = "cnc_craft_stl_layers";
const MARGIN: f64 = 10.0;
const MM: f64 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub struct LayOpts {
    pub thick: f64,
    pub pin_dia: f64,
    pub numbers: bool,
    pub outline: bool,
    pub pins: bool,
}

impl LayOpts {
    /// gemerkte Werte (Zahlen > 0, sonst Startwert)
    pub fn load(old: Option<&Value>) -> Self {
        let pos = |k: &str, d: f64| old.and_then(|o| o.get(k)).and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(d);
        let flag = |k: &str, d: bool| old.and_then(|o| o.get(k)).and_then(Value::as_bool).unwrap_or(d);
        LayOpts { thick: pos("t", 3.0), pin_dia: pos("pin", 3.0), numbers: flag("numbers", true), outline: flag("outline", true), pins: flag("pins", false) }
    }
    pub fn stored_text(&self) -> String {
        json!({ "t": crate::picture::jn(self.thick), "pin": crate::picture::jn(self.pin_dia), "numbers": self.numbers, "outline": self.outline, "pins": self.pins }).to_string()
    }
}

/// Rechnen: Platten oder Fehler-Text; dazu Info und Warnungen
pub fn compute(m: &Model, vc: &View, scale: f64, o: &LayOpts, bed: [f64; 2], tx: &Texts) -> (Option<Layers>, String, Vec<String>) {
    let r = meshlayers::layers(
        &m.welded,
        vc,
        &Opts { thickness: o.thick, scale, bed_w: bed[0], gap: 4.0, margin: MARGIN, numbers: o.numbers, outline: o.outline, pins: o.pins, pin_dia: o.pin_dia },
    );
    let num = |v: f64| crate::jsmath::js_num(v);
    match r {
        Ok(l) => {
            let info = tx.tv("stl.lay.info", &[("n", l.sheets.len().to_string()), ("w", num(l.w.ceil())), ("h", num(l.h.ceil()))]);
            let mut w = vec![];
            if l.too_wide || l.h > bed[1] - MARGIN + 1e-6 {
                w.push(tx.tv("stl.lay.bed", &[("w", num(bed[0])), ("h", num(bed[1]))]));
            }
            if l.open > 0 {
                w.push(tx.t("stl.lay.open"));
            }
            if l.empty > 0 {
                w.push(tx.tv("stl.lay.empty", &[("n", l.empty.to_string())]));
            }
            if l.no_pins {
                w.push(tx.t("stl.lay.noPins"));
            }
            (Some(l), info, w)
        }
        Err(e) => (None, String::new(), vec![tx.tv(&format!("stl.lay.err.{e}"), &[("n", meshlayers::MAX_LAYERS.to_string())])]),
    }
}

fn circle(c: Pt, r: f64) -> Vec<Pt> {
    (0..36)
        .map(|i| {
            let a = i as f64 * std::f64::consts::TAU / 36.0;
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
        .collect()
}

/// Laser-Ebene „Anreißen“ holen oder anlegen, vor der Schneid-Ebene (ensureLayerBefore in src/laserLayers.ts; ohne Zeitstempel)
pub fn ensure_layer_before(list: &mut Vec<Value>, id: &str, data: &Map<String, Value>, before: Option<&str>) -> String {
    let name = data.get("name").and_then(Value::as_str).unwrap_or("");
    let pos = list.iter().position(|l| l.get("id").and_then(Value::as_str) == Some(id)).or_else(|| list.iter().position(|l| l.get("name").and_then(Value::as_str) == Some(name)));
    let from = match pos {
        None => {
            let used = |c: &str| list.iter().any(|l| l.get("color").and_then(Value::as_str) == Some(c));
            let color = data
                .get("color")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map(String::from)
                .or_else(|| crate::project::LAYER_COLORS.iter().find(|c| !used(c)).map(|c| c.to_string()))
                .unwrap_or_else(|| crate::project::LAYER_COLORS[3].to_string());
            let mut m = data.clone();
            m.insert("mode".into(), json!("line"));
            m.insert("color".into(), json!(color));
            m.insert("id".into(), json!(id));
            list.push(crate::layercuts::laser_sanitize(&Value::Object(m)));
            list.len() - 1
        }
        Some(i) => {
            if list[i].get("mode").and_then(Value::as_str) != Some("line") {
                let mut m = list[i].as_object().cloned().unwrap_or_default();
                m.insert("mode".into(), json!("line"));
                list[i] = crate::layercuts::laser_sanitize(&Value::Object(m));
            }
            i
        }
    };
    let out = list[from].get("id").and_then(Value::as_str).unwrap_or("").to_string();
    if let Some(to) = before.and_then(|b| list.iter().position(|x| x.get("id").and_then(Value::as_str) == Some(b))) {
        if from > to {
            let l = list.remove(from);
            list.insert(to, l);
        }
    }
    out
}

/// Formen in die Zeichnung: je Platte eine Gruppe – Anreißen zuerst, dann Löcher, Umriss zuletzt (insert in stllayw.rs).
/// mode = Maschinenart des Bettes, cut/mark = Laser-Ebenen
pub fn shapes_of(l: &Layers, thick: f64, pin_dia: f64, mode: &str, cut: Option<&str>, mark: Option<&str>, file: &str, seed: &mut u64) -> Vec<Value> {
    let plasma = mode == "plasma";
    let px = |p: &[Pt]| -> Vec<crate::shapes::Pt> { p.iter().map(|q| crate::shapes::Pt { x: q[0] * MM, y: q[1] * MM }).collect() };
    let mut made = vec![];
    for s in &l.sheets {
        let gid = format!("sheet-{}", edit::new_id(seed));
        let with = |mut sh: Value, id: Option<&str>, depth: f64, score: bool| {
            sh["groupId"] = json!(gid);
            sh["source"] = json!(file);
            sh["millingDepth"] = crate::picture::jn(depth);
            if let Some(id) = id.filter(|i| !i.is_empty()) {
                sh["laserLayerId"] = json!(id);
            }
            if score {
                sh["isScore"] = json!(true);
            }
            sh
        };
        if !plasma {
            for p in s.marks.iter().chain(&s.number) {
                let sh = edit::polyline(seed, &px(p), false, "on-line");
                made.push(with(sh, mark, -thick.min(0.3), true));
            }
        }
        for p in &s.holes {
            let sh = edit::polyline(seed, &px(p), true, "inside");
            made.push(with(sh, cut, -thick, false));
        }
        for p in &s.pins {
            let sh = edit::polyline(seed, &px(&circle(*p, pin_dia / 2.0)), true, "inside");
            made.push(with(sh, cut, -thick, false));
        }
        for p in &s.outers {
            let sh = edit::polyline(seed, &px(p), true, "outside");
            made.push(with(sh, cut, -thick, false));
        }
    }
    made
}

pub struct LayWin {
    model: Arc<Model>,
    view: View,
    scale: f64,
    o: LayOpts,
    res: Option<Layers>,
    info: String,
    warn: Vec<String>,
}

impl App {
    /// aus dem Import-Fenster: Blickrichtung und Maßstab
    pub(crate) fn open_layers(&mut self, m: Arc<Model>, view: &str, scale: f64) {
        let vc = match stlslice::view_coords(&m.welded, view) {
            Ok(v) => v,
            Err(e) => return self.log(self.tx.tv("stl.loadError", &[("e", e)])),
        };
        let o = LayOpts::load(crate::settings::Settings::load().json(KEY).as_ref());
        let mut w = LayWin { model: m, view: vc, scale, o, res: None, info: String::new(), warn: vec![] };
        self.layers_recompute(&mut w);
        self.st.models.lay = Some(w);
    }

    fn layers_recompute(&self, w: &mut LayWin) {
        let (r, info, warn) = compute(&w.model, &w.view, w.scale, &w.o, self.project.bed, &self.tx);
        w.res = r;
        w.info = info;
        w.warn = warn;
    }

    pub(crate) fn layers_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.st.models.lay.take() else { return };
        let tx = &self.tx;
        let mut open = true;
        let (mut place, mut close, mut changed) = (false, false, false);
        crate::theme::window(crate::imgwin::no_icons(&tx.t("stl.lay.title"))).id(egui::Id::unique("stl-layers-win")).open(&mut open).collapsible(false).default_width(760.0).show(ctx, |ui| {
            ui.label(egui::RichText::new(tx.t("stl.lay.hint")).color(MUTED).small());
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(260.0);
                    let ch = std::cell::Cell::new(false);
                    let num = |ui: &mut egui::Ui, v: &mut f64, label: &str| {
                        if let Some(n) = crate::reliefwin::num_row(ui, &tx.t(label), "", *v, 0.1, "mm") {
                            if n.is_finite() && n > 0.0 {
                                *v = n;
                                ch.set(true);
                            }
                        }
                    };
                    num(ui, &mut w.o.thick, "stl.lay.thick");
                    for (v, k) in [(&mut w.o.numbers, "stl.lay.numbers"), (&mut w.o.outline, "stl.lay.outline"), (&mut w.o.pins, "stl.lay.pins")] {
                        if ui.checkbox(v, tx.t(k)).changed() {
                            changed = true;
                        }
                    }
                    if w.o.pins {
                        num(ui, &mut w.o.pin_dia, "stl.lay.pinDia");
                    }
                    if ch.get() {
                        changed = true;
                    }
                });
                ui.vertical(|ui| {
                    preview(ui, w.res.as_ref());
                    ui.label(egui::RichText::new(&w.info).color(TEXT).small());
                });
            });
            if !w.warn.is_empty() {
                ui.label(egui::RichText::new(w.warn.join(" ")).color(WARNING));
            }
            ui.separator();
            ui.horizontal(|ui| {
                let ok = w.res.as_ref().is_some_and(|l| !l.sheets.is_empty());
                if ui.add_enabled(ok, egui::Button::new(egui::RichText::new(tx.t("stl.lay.place")).strong())).clicked() {
                    place = true;
                }
                if ui.button(tx.t("dlg.cancel")).clicked() {
                    close = true;
                }
            });
        });
        if changed {
            self.layers_recompute(&mut w);
        }
        if !open || close {
            return;
        }
        if place {
            self.layers_place(&w);
            // „Aufs Bett“ schließt auch das Import-Fenster
            self.st.models.stl = None;
            return;
        }
        self.st.models.lay = Some(w);
    }

    fn layers_place(&mut self, w: &LayWin) {
        let mut s = crate::natstore::Store::load();
        s.set(KEY, w.o.stored_text());
        let _ = s.save();
        let Some(l) = &w.res else { return };
        let mode = self.project.bed_mode(self.project.active).to_string();
        let (mut cut, mut mark) = (None, None);
        if mode == "laser" {
            cut = self.project.cut_layer();
            let any = l.sheets.iter().any(|s| !s.marks.is_empty() || !s.number.is_empty());
            if any {
                let mut d = Map::new();
                d.insert("name".into(), json!(self.tx.t("stl.lay.markLayer")));
                for (k, v) in [("power", json!(15)), ("speed", json!(1500)), ("passes", json!(1)), ("air", json!(false))] {
                    d.insert(k.into(), v);
                }
                if !self.project.data.get("laserLayers").is_some_and(Value::is_array) {
                    self.project.data.insert("laserLayers".into(), Value::Array(vec![]));
                }
                if let Some(Value::Array(list)) = self.project.data.get_mut("laserLayers") {
                    mark = Some(ensure_layer_before(list, "stl-mark", &d, cut.as_deref()));
                }
            }
        }
        let shapes = shapes_of(l, w.o.thick, w.o.pin_dia, &mode, cut.as_deref(), mark.as_deref(), &w.model.name, &mut self.seed);
        self.ed.add(&mut self.project, shapes);
        self.refresh(false);
        self.log(self.tx.tv("stl.lay.done", &[("n", l.sheets.len().to_string()), ("t", crate::jsmath::js_num(w.o.thick))]));
    }
}

/// kleine Vorschau der Platten (wie das SVG der App: Umrisse hell, Anreißen gelb)
fn preview(ui: &mut egui::Ui, l: Option<&Layers>) {
    let (rect, _) = ui.allocate_exact_size(vec2(420.0, 300.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 8.0, Color32::from_rgb(0x12, 0x12, 0x16));
    let Some(l) = l.filter(|l| l.w > 0.0 && l.h > 0.0) else { return };
    let k = ((rect.width() - 12.0) as f64 / l.w).min((rect.height() - 12.0) as f64 / l.h);
    let at = |q: &Pt| pos2(rect.min.x + 6.0 + (q[0] * k) as f32, rect.max.y - 6.0 - (q[1] * k) as f32);
    let line = |pts: &[Pt], closed: bool, c: Color32| {
        let mut v: Vec<egui::Pos2> = pts.iter().map(at).collect();
        if closed && !v.is_empty() {
            v.push(v[0]);
        }
        p.add(egui::Shape::line(v, Stroke::new(1.0, c)));
    };
    for s in &l.sheets {
        for o in &s.outers {
            line(o, true, Color32::from_rgb(0xdd, 0xdd, 0xdd));
        }
        for h in &s.holes {
            line(h, true, Color32::from_rgb(0x9a, 0x9a, 0xa8));
        }
        for m in s.marks.iter().chain(&s.number) {
            line(m, false, Color32::from_rgb(0xff, 0xb4, 0x54));
        }
        for c in &s.pins {
            p.circle_stroke(at(c), 2.0, Stroke::new(1.0, Color32::from_rgb(0x59, 0xa6, 0xf2)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelcore::{read, tests::{cube, stl_bytes}};

    #[test]
    fn cube_in_layers() {
        let tx = Texts::new("en");
        let tris = cube(0.0, 0.0, 0.0, 40.0, 30.0, 9.0);
        let (m, _) = read(&tx, "c.stl", &stl_bytes(&tris)).unwrap();
        let vc = stlslice::view_coords(&m.welded, "top").unwrap();
        let o = LayOpts::load(None);
        let (l, info, warn) = compute(&m, &vc, 1.0, &o, [300.0, 200.0], &tx);
        let l = l.unwrap();
        assert_eq!(l.sheets.len(), 3, "{info}");
        assert!(warn.is_empty(), "{warn:?}");
        let mut seed = 3;
        let mut list = vec![json!({ "id": "a", "name": "Cut", "mode": "line", "power": 90, "speed": 1000, "color": "#ff4040" })];
        let mut d = Map::new();
        d.insert("name".into(), json!("Layer marks"));
        let mark = ensure_layer_before(&mut list, "stl-mark", &d, Some("a"));
        assert_eq!((mark.as_str(), list[0]["id"].as_str()), ("stl-mark", Some("stl-mark")));
        let sh = shapes_of(&l, 3.0, 3.0, "laser", Some("a"), Some(&mark), "c.stl", &mut seed);
        // je Platte: Nummer/Anreißen (offen) zuerst, Umriss zuletzt
        assert_eq!(sh.last().unwrap()["millingMode"], "outside");
        assert!(sh.iter().filter(|s| s["millingMode"] == "outside").all(|s| s["laserLayerId"] == "a" && s["millingDepth"] == -3.0));
        assert!(sh.iter().filter(|s| s["millingMode"] == "on-line").all(|s| s["isScore"] == true && s["millingDepth"] == -0.3));
        // Plasma: keine Anreiß-Linien
        let p = shapes_of(&l, 3.0, 3.0, "plasma", None, None, "c.stl", &mut seed);
        assert!(p.iter().all(|s| s["millingMode"] != "on-line"));
        assert_eq!(LayOpts::load(serde_json::from_str::<Value>(&o.stored_text()).ok().as_ref()), o);
    }
}
