//! STL FÜR DEN 3D-DRUCK (Extras → STL exportieren) im Probestück – Ablauf wie src-ui/stlh.rs, Fenster wie src-ui/stl.rs.
//! Die Auswahl (ohne Auswahl: alles) wird zu einem Körper. Die Formen sind in Gruppen eingeteilt – Laser: je Ebene,
//! Fräse: je Bearbeitungsart, Plasma: eine Gruppe. Jede Gruppe ist Grundkörper (Höhe), Vertiefung (Tiefe), Erhebung
//! (Höhe) oder bleibt weg. Körper und STL-Daten rechnen die Rust-Module der App (solid.rs, shellout.rs) unverändert.
//! Die 3D-Vorschau der App (WebGL) ist hier ein einfaches Bild von schräg oben (Maus ziehen = drehen).
//! Gemerkt wird je Gruppe Art und Wert (`cnc_craft_stl`, nur in trial-settings.json über natstore.rs).
//! Zwillings-Test: `tests/fixtures/stl-export-twins.json` (native/tests/stl-export-fixtures.ts).
use crate::jobtext::{js_number, js_string};
use crate::jsmath::{js_num, to_fixed};
use crate::rpanel::parse_float;
use crate::texts::Texts;
use crate::theme::{MUTED, TEXT};
use crate::{shellout, shapes, solid, App};
use eframe::egui::{self, pos2, vec2, Color32, Sense};
use serde_json::{json, Map, Value};

pub const KEY: &str = "cnc_craft_stl";
pub const KINDS: [&str; 4] = ["body", "recess", "raise", "skip"];

/// Startwert je Art (def_value); None = weglassen
pub fn def_value(kind: &str) -> Option<f64> {
    match kind {
        "body" => Some(3.0),
        "recess" => Some(0.6),
        "raise" => Some(1.0),
        "skip" => Some(0.0),
        _ => None,
    }
}
fn mill_name(m: &str) -> Option<&'static str> {
    match m {
        "on-line" => Some("mode.engrave"),
        "pocket" => Some("mode.pocket"),
        "vcarve" => Some("mode.vcarve"),
        "drill" => Some("mode.drill"),
        "tslot" => Some("mode.tslot"),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct Group {
    pub key: String,
    pub name: String,
    pub color: String,
    pub kind: String,
    /// Wert wie im Feld (Text)
    pub text: String,
    pub value: f64,
    pub shapes: Vec<Value>,
}

/// Formen in Gruppen einteilen, mit Vorschlag für die Art (make_groups). mode = "laser" | "mill" | "plasma";
/// layer = Ebene der Form (layerForShape); stored = gemerkte Einstellungen (cnc_craft_stl)
pub fn groups(mode: &str, shapes: &[Value], layer: &dyn Fn(&Value) -> Option<Value>, stored: Option<&Value>, tx: &Texts) -> Vec<Group> {
    let mut list: Vec<Group> = vec![];
    for s in shapes.iter().filter(|s| shapes::is_closed_shape(s)) {
        let (key, name);
        let mut color = "#999".to_string();
        let mut kind = "body";
        let mut value = 3.0;
        if mode == "plasma" {
            key = "P".to_string();
            name = tx.t("stl.all");
        } else if mode == "laser" {
            let l = layer(s);
            let lv = |k: &str| l.as_ref().and_then(|l| l.get(k)).cloned().unwrap_or(Value::Null);
            let truthy = |v: &Value| crate::gcode::truthy(Some(v));
            let id = lv("id");
            key = format!("L:{}", if truthy(&id) { js_string(&id) } else { "-".into() });
            let n = lv("name");
            name = if truthy(&n) { js_string(&n) } else { "–".into() };
            let c = lv("color");
            if truthy(&c) {
                color = js_string(&c);
            }
            let mode = lv("mode");
            let has = l.is_some();
            let cut = has && mode != json!("fill") && js_number(Some(&lv("power"))) >= 70.0;
            kind = if cut {
                "body"
            } else if has && mode != json!("line") {
                "recess"
            } else {
                "skip"
            };
            value = def_value(kind).unwrap_or(f64::NAN);
        } else {
            let mm = s.get("millingMode").cloned().unwrap_or(Value::Null);
            let m = if crate::gcode::truthy(Some(&mm)) { js_string(&mm) } else { "outside".into() };
            // außen + innen gehören zusammen, sonst würde ein Loch zu einem eigenen Körper statt frei zu bleiben
            let cut = m == "outside" || m == "inside";
            key = format!("M:{}", if cut { "cut" } else { &m });
            name = if cut {
                format!("{} / {}", tx.t("mode.part"), tx.t("mode.hole"))
            } else if let Some(k) = mill_name(&m) {
                tx.t(k)
            } else {
                m.clone()
            };
            kind = if cut {
                "body"
            } else if m == "pocket" || m == "vcarve" || m == "drill" {
                "recess"
            } else {
                "skip"
            };
            value = if kind == "recess" {
                let d = js_number(s.get("millingDepth")).abs();
                if d == 0.0 || d.is_nan() {
                    0.6
                } else {
                    d
                }
            } else {
                def_value(kind).unwrap_or(f64::NAN)
            };
        }
        match list.iter_mut().find(|g| g.key == key) {
            Some(g) => g.shapes.push(s.clone()),
            None => list.push(Group { key, name, color, kind: kind.into(), text: String::new(), value, shapes: vec![s.clone()] }),
        }
    }
    // zuletzt benutzte Einstellungen je Gruppe
    let mem = stored.and_then(|o| o.get("groups")).filter(|g| crate::gcode::truthy(Some(g)));
    for g in list.iter_mut() {
        let Some(m) = mem.and_then(|o| o.get(&g.key)).filter(|m| crate::gcode::truthy(Some(m))) else { continue };
        let k = m.get("kind").and_then(Value::as_str);
        let v = js_number(m.get("value"));
        if let Some(k) = k.filter(|k| KINDS.contains(k)) {
            if v.is_finite() && v >= 0.0 {
                g.kind = k.into();
                g.value = v;
            }
        }
    }
    for g in list.iter_mut() {
        g.text = js_num(g.value);
    }
    list
}

/// Text des Werts übernehmen (build): eine Zahl ≥ 0, sonst der Startwert der Art
pub fn take_values(list: &mut [Group]) {
    for g in list.iter_mut() {
        let v = parse_float(&g.text);
        g.value = if v.is_finite() && v >= 0.0 { v } else { def_value(&g.kind).unwrap_or(f64::NAN) };
    }
}

/// Form ohne lange Texte (Bilddaten), wie lean in solidRust.ts
fn lean(s: &Value) -> Value {
    match s {
        Value::Object(m) => Value::Object(m.iter().filter(|(_, v)| !matches!(v, Value::String(t) if t.encode_utf16().count() > 10000)).map(|(k, v)| (k.clone(), v.clone())).collect::<Map<_, _>>()),
        v => v.clone(),
    }
}

/// Teile für den Körper (partsForRust), ohne weggelassene Gruppen
pub fn parts(list: &[Group]) -> Value {
    let p: Vec<Value> = list
        .iter()
        .filter(|g| g.kind != "skip")
        .map(|g| json!({ "kind": g.kind, "value": crate::picture::jn(g.value), "shapes": g.shapes.iter().map(lean).collect::<Vec<_>>() }))
        .collect();
    crate::gcode::js_roundtrip(Value::Array(p))
}

/// Körper (buildSolid / solid_check): [(Art, Dreiecke)]. Err = Text vom Rechenkern
pub fn build(list: &[Group]) -> Result<Vec<(String, Vec<f64>)>, String> {
    let job: solid::Job = serde_json::from_value(json!({ "op": "solid", "parts": parts(list) })).map_err(|e| e.to_string())?;
    let r = solid::run(&job);
    if let Some(e) = r.get("error") {
        return Err(js_string(e));
    }
    Ok(r.as_array()
        .map(|a| {
            a.iter()
                .map(|s| (js_string(&s["kind"]), s["tris"].as_array().map(|t| t.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()))
                .collect()
        })
        .unwrap_or_default())
}

fn all_tris(shells: &[(String, Vec<f64>)]) -> Vec<f64> {
    shells.iter().flat_map(|s| s.1.iter().copied()).collect()
}

/// Zeile unter der Vorschau (stl.info / stl.empty)
pub fn info(shells: &[(String, Vec<f64>)], tx: &Texts) -> String {
    let n: usize = shells.iter().map(|s| s.1.len() / 9).sum();
    match shellout::bounds(&all_tris(shells)) {
        Some(b) => tx.tv("stl.info", &[("w", to_fixed(b[3] - b[0], 1)), ("d", to_fixed(b[4] - b[1], 1)), ("h", to_fixed(b[5] - b[2], 1)), ("n", n.to_string())]),
        None => tx.t("stl.empty"),
    }
}

/// Datei (stlBinary)
pub fn stl_bytes(shells: &[(String, Vec<f64>)]) -> Vec<u8> {
    shellout::stl(&all_tris(shells), "CNC Craft STL")
}

/// Merken: alte Gruppen bleiben, diese werden überschrieben (save in stlh.rs)
pub fn stored_text(old: Option<&Value>, list: &[Group]) -> String {
    let mut o = match old {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    let mut gr = match o.get("groups") {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    for g in list {
        gr.insert(g.key.clone(), json!({ "kind": g.kind, "value": crate::picture::jn(g.value) }));
    }
    o.insert("groups".into(), Value::Object(gr));
    crate::gcode::js_roundtrip(Value::Object(o)).to_string()
}

// ------------------------------------------------------------------ Fenster

pub struct StlWin {
    desc: String,
    groups: Vec<Group>,
    shells: Vec<(String, Vec<f64>)>,
    info: String,
    /// Blick: Drehung um Z und Neigung (Grad)
    yaw: f32,
    pitch: f32,
}

impl StlWin {
    fn rebuild(&mut self, tx: &Texts) {
        take_values(&mut self.groups);
        match build(&self.groups) {
            Ok(s) => {
                self.info = info(&s, tx);
                self.shells = s;
            }
            Err(e) => {
                self.shells.clear();
                self.info = format!("{} {e}", tx.t("log.error"));
            }
        }
    }
}

impl App {
    /// Extras → STL exportieren
    pub(crate) fn stl_export_open(&mut self) {
        let st = crate::settings::Settings::load();
        let lib = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.libraries();
        // Formen des Bettes mit den Ebenen-Kennungen der Liste (gleiche Reihenfolge wie die Zeichnung)
        let bed = if lib.bed.len() == self.project.shapes().len() { lib.bed.clone() } else { self.project.shapes().to_vec() };
        let sel: Vec<Value> = self.ed.sel.iter().filter_map(|&i| bed.get(i).cloned()).collect();
        let has_sel = !sel.is_empty();
        let mut list = if has_sel { sel } else { bed };
        list.retain(|s| !crate::drawlayers::hidden(s) && !crate::drawlayers::off(s));
        let mode = self.project.bed_mode(self.project.active).to_string();
        let layer = |s: &Value| crate::costwin::layer_for(&lib.layers, lib.layer, s).cloned();
        let gs = groups(&mode, &list, &layer, st.json(KEY).as_ref(), &self.tx);
        if gs.is_empty() {
            return self.log(self.tx.t("stl.none"));
        }
        let total: usize = gs.iter().map(|g| g.shapes.len()).sum();
        let desc = self.tx.tv(if has_sel { "stl.descSel" } else { "stl.descAll" }, &[("n", total.to_string())]);
        let mut w = StlWin { desc, groups: gs, shells: vec![], info: String::new(), yaw: -35.0, pitch: 55.0 };
        w.rebuild(&self.tx);
        self.st.models.stlx = Some(w);
    }

    pub(crate) fn stl_export_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.st.models.stlx.take() else { return };
        let tx = &self.tx;
        let mut open = true;
        let (mut save, mut close) = (false, false);
        crate::theme::window(crate::imgwin::no_icons(&tx.t("stlx.title"))).id(egui::Id::unique("stl-export-win")).open(&mut open).collapsible(false).default_width(760.0).show(ctx, |ui| {
            ui.label(egui::RichText::new(&w.desc).color(MUTED).small());
            let mut changed = false;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(340.0);
                    for (i, g) in w.groups.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            let c = parse_hex(&g.color);
                            let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                            ui.painter().rect_filled(r, 2.0, c);
                            ui.label(egui::RichText::new(format!("{} ({})", crate::simtab::clean_line(&g.name), g.shapes.len())).color(TEXT)).on_hover_text(&g.name);
                        });
                        ui.horizontal(|ui| {
                            crate::controls::combo(("stlx-kind", i)).selected_text(tx.t(&format!("stl.kind.{}", g.kind))).show_ui(ui, |ui| {
                                for k in KINDS {
                                    if ui.selectable_label(g.kind == k, tx.t(&format!("stl.kind.{k}"))).clicked() && g.kind != k {
                                        g.kind = k.into();
                                        // neue Art: passenden Standardwert vorschlagen
                                        if let Some(d) = def_value(k) {
                                            g.text = js_num(d);
                                        }
                                        changed = true;
                                    }
                                }
                            });
                            let r = ui.add_enabled(g.kind != "skip", crate::theme::line(&mut g.text).desired_width(64.0));
                            if crate::calcnum::live(&mut g.text, &r).is_some() {
                                changed = true;
                            }
                            ui.label(egui::RichText::new("mm").color(MUTED));
                        });
                    }
                    ui.label(egui::RichText::new(tx.t("stl.kindHint")).color(MUTED).small());
                });
                ui.vertical(|ui| {
                    preview(ui, &mut w);
                    ui.label(egui::RichText::new(&w.info).color(MUTED).small());
                });
            });
            if changed {
                w.rebuild(tx);
            }
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &crate::imgwin::no_icons(&tx.t("stl.save")), !w.shells.is_empty(), |_| {});
            if c {
                close = true;
            }
            if k {
                save = true;
            }
        });
        if !open || close {
            return;
        }
        if save && self.stl_export_save(&w) {
            return;
        }
        self.st.models.stlx = Some(w);
    }

    /// Speichern-Dialog, dann STL schreiben. true = gespeichert (Fenster zu)
    fn stl_export_save(&mut self, w: &StlWin) -> bool {
        if w.shells.is_empty() {
            return false;
        }
        let old = crate::settings::Settings::load().json(KEY);
        let mut s = crate::natstore::Store::load();
        s.set(KEY, stored_text(old.as_ref(), &w.groups));
        let _ = s.save();
        let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("stl.saveTitle")).add_filter("STL", &["stl"]).set_file_name("cnc-craft.stl").save_file() else { return false };
        let data = stl_bytes(&w.shells);
        match std::fs::write(&p, &data) {
            Ok(()) => {
                let n = (data.len() - 84) / 50;
                self.log(self.tx.tv("stl.saved", &[("n", n.to_string()), ("p", p.display().to_string())]));
                true
            }
            Err(e) => {
                self.log(format!("{} {e}", self.tx.t("log.error")));
                false
            }
        }
    }
}

fn parse_hex(c: &str) -> Color32 {
    let h = c.trim_start_matches('#');
    let v = |s: &str| u8::from_str_radix(s, 16).ok();
    match h.len() {
        3 => {
            let d: Vec<u8> = h.chars().filter_map(|ch| v(&ch.to_string()).map(|x| x * 17)).collect();
            if d.len() == 3 {
                Color32::from_rgb(d[0], d[1], d[2])
            } else {
                Color32::GRAY
            }
        }
        6 if h.is_ascii() => match (v(&h[0..2]), v(&h[2..4]), v(&h[4..6])) {
            (Some(r), Some(g), Some(b)) => Color32::from_rgb(r, g, b),
            _ => Color32::GRAY,
        },
        _ => Color32::GRAY,
    }
}

/// Bild der Körper von schräg oben: Dreiecke von hinten nach vorn, Licht von links oben. Ziehen = drehen
fn preview(ui: &mut egui::Ui, w: &mut StlWin) {
    let (rect, resp) = ui.allocate_exact_size(vec2(380.0, 320.0), Sense::drag());
    if resp.dragged() {
        let d = resp.drag_delta();
        w.yaw += d.x * 0.5;
        w.pitch = (w.pitch - d.y * 0.5).clamp(5.0, 90.0);
    }
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 8.0, crate::theme::BG_INPUT);
    let all = all_tris(&w.shells);
    let Some(b) = shellout::bounds(&all) else { return };
    let c = [(b[0] + b[3]) / 2.0, (b[1] + b[4]) / 2.0, (b[2] + b[5]) / 2.0];
    let size = (b[3] - b[0]).max(b[4] - b[1]).max(b[5] - b[2]).max(1e-6);
    let (sy, cy) = (w.yaw.to_radians() as f64).sin_cos();
    let (sp, cp) = (w.pitch.to_radians() as f64).sin_cos();
    // Blick: um Z drehen, dann kippen; Bild x = rechts, y = nach oben auf dem Schirm, z = zum Betrachter
    let view = |q: &[f64]| -> [f64; 3] {
        let (x, y, z) = (q[0] - c[0], q[1] - c[1], q[2] - c[2]);
        let (x1, y1) = (x * cy - y * sy, x * sy + y * cy);
        [x1, y1 * cp + z * sp, -y1 * sp + z * cp]
    };
    let k = (rect.width().min(rect.height()) as f64 * 0.8) / (size * 1.5);
    let mid = rect.center();
    let colors = [("body", [220.0, 140.0, 56.0]), ("recess", [220.0, 140.0, 56.0]), ("raise", [89.0, 166.0, 242.0])];
    let mut list: Vec<(f64, [egui::Pos2; 3], Color32)> = vec![];
    for (kind, tris) in &w.shells {
        let base = colors.iter().find(|x| x.0 == kind).map_or([200.0, 200.0, 200.0], |x| x.1);
        for t in tris.chunks_exact(9) {
            let v = [view(&t[0..3]), view(&t[3..6]), view(&t[6..9])];
            let n = shellout::normals(&[v[0][0], v[0][1], v[0][2], v[1][0], v[1][1], v[1][2], v[2][0], v[2][1], v[2][2]]);
            let nz = n[2] as f64;
            if nz <= 0.0 {
                continue; // Rückseite
            }
            let light = (0.35 + 0.65 * (nz * 0.8 + n[1] as f64 * 0.3 - n[0] as f64 * 0.2).clamp(0.0, 1.0)) as f32;
            let col = Color32::from_rgb((base[0] * light) as u8, (base[1] * light) as u8, (base[2] * light) as u8);
            let pt = |q: [f64; 3]| pos2(mid.x + (q[0] * k) as f32, mid.y - (q[1] * k) as f32);
            list.push(((v[0][2] + v[1][2] + v[2][2]) / 3.0, [pt(v[0]), pt(v[1]), pt(v[2])], col));
        }
    }
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut mesh = egui::Mesh::default();
    for (_, q, col) in list {
        let i = mesh.vertices.len() as u32;
        for v in q {
            mesh.colored_vertex(v, col);
        }
        mesh.add_triangle(i, i + 1, i + 2);
    }
    p.add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64, extra: Value) -> Value {
        let mut s = json!({ "id": "r", "type": "rect", "x": x, "y": y, "w": w, "h": h, "rotation": 0 });
        if let (Value::Object(a), Value::Object(b)) = (&mut s, extra) {
            a.extend(b);
        }
        s
    }

    #[test]
    fn mill_groups_and_solid() {
        let tx = Texts::new("en");
        let shapes = vec![
            rect(0.0, 0.0, 100.0, 60.0, json!({ "millingMode": "outside" })),
            rect(20.0, 20.0, 20.0, 20.0, json!({ "millingMode": "pocket", "millingDepth": -1.5 })),
            rect(60.0, 20.0, 10.0, 10.0, json!({ "millingMode": "inside" })),
        ];
        let none = |_: &Value| None;
        let mut g = groups("mill", &shapes, &none, None, &tx);
        assert_eq!(g.iter().map(|g| (g.key.as_str(), g.kind.as_str(), g.value, g.shapes.len())).collect::<Vec<_>>(), vec![("M:cut", "body", 3.0, 2), ("M:pocket", "recess", 1.5, 1)]);
        take_values(&mut g);
        let s = build(&g).unwrap();
        assert_eq!(info(&s, &tx), "Size 50.0 × 30.0 × 3.0 mm · ".to_string() + &(s[0].1.len() / 9).to_string() + " triangles");
        let b = stl_bytes(&s);
        assert_eq!(b.len(), 84 + 50 * (s[0].1.len() / 9));
        // gemerkt: Art und Wert je Gruppe
        let text = stored_text(None, &g);
        let mut g2 = groups("mill", &shapes, &none, serde_json::from_str::<Value>(&text).ok().as_ref(), &tx);
        assert_eq!(g2[1].value, 1.5);
        g2[0].text = "x".into();
        take_values(&mut g2);
        assert_eq!(g2[0].value, 3.0);
    }
}

/// ZWILLINGE gegen die App (tests/fixtures/stl-export-twins.json, geschrieben von native/tests/stl-export-fixtures.ts)
#[cfg(test)]
mod twins {
    use super::*;
    use base64::Engine;

    #[test]
    fn colours_that_are_none_become_grey() {
        assert_eq!(parse_hex("#ff8000"), Color32::from_rgb(255, 128, 0));
        assert_eq!(parse_hex("#f80"), Color32::from_rgb(255, 136, 0));
        // six bytes, but not six digits
        for c in ["äöü", "aäbc", "€€", "#zzzzzz", ""] {
            assert_eq!(parse_hex(c), Color32::GRAY, "{c}");
        }
    }

    #[test]
    fn stl_export_like_the_app() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/stl-export-twins.json")).expect("recorded results in native/tests/fixtures");
        let all: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(all.len() >= 6);
        for c in &all {
            let name = c["name"].as_str().unwrap();
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let shapes: Vec<Value> = c["shapes"].as_array().unwrap().clone();
            let layers: Vec<Value> = c.get("layers").and_then(Value::as_array).cloned().unwrap_or_default();
            let layer = |s: &Value| crate::costwin::layer_for(&layers, None, s).cloned();
            let mut g = groups(c["mode"].as_str().unwrap(), &shapes, &layer, c.get("stored"), &tx);
            let got: Vec<Value> = g.iter().map(|g| json!({ "key": g.key, "name": g.name, "color": g.color, "kind": g.kind, "text": g.text, "n": g.shapes.len() })).collect();
            assert_eq!(Value::Array(got), c["groups"], "{name}: groups");
            // Änderungen im Fenster wie im Skript
            if let Some(ed) = c.get("edits").and_then(Value::as_array) {
                for (i, e) in ed.iter().enumerate() {
                    let Some(gr) = g.get_mut(i) else { continue };
                    if let Some(k) = e.get("kind").and_then(Value::as_str) {
                        gr.kind = k.into();
                        gr.text = js_num(def_value(k).unwrap());
                    }
                    if let Some(t) = e.get("text").and_then(Value::as_str) {
                        gr.text = t.into();
                    }
                }
            }
            assert_eq!(json!(g.iter().map(|g| g.text.clone()).collect::<Vec<_>>()), c["texts"], "{name}: texts");
            take_values(&mut g);
            assert_eq!(parts(&g), c["parts"], "{name}: parts");
            let sh = build(&g).unwrap();
            assert_eq!(info(&sh, &tx), c["info"].as_str().unwrap(), "{name}: info");
            let want = c["stl"].as_str().map(|b| base64::engine::general_purpose::STANDARD.decode(b).unwrap());
            let got = (!sh.is_empty()).then(|| stl_bytes(&sh));
            assert!(got == want, "{name}: STL bytes differ");
        }
    }
}
