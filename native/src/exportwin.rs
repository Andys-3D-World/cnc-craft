//! ZEICHNUNG EXPORTIEREN im Probestück – wie src-ui/exportw.rs und das Export-Menü der App (ctx_export_menu):
//! Auswahl (ohne Auswahl: alles) als SVG, DXF, PDF oder PLT. Die Formen werden in neutrale Elemente in mm umgewandelt
//! (Ebene: Laser-Ebene, Bearbeitungsart oder „plasma“); Kurven erkennen und Schreiben macht vexport.rs der App
//! (unverändert). Die Datei landet genau unter dem Pfad aus dem Speichern-Dialog.
//! Zwilling: `tests/job-extras-fixtures.ts` → `tests/fixtures/job-extras-twins.json`.
use crate::costwin::layer_for;
use crate::gcode::Job;
use crate::jobtext::{js_number, js_string};
use crate::project::not_shown;
use crate::settings::Settings;
use crate::shapes::{self, truthy};
use crate::texts::Texts;
use crate::vexport::{self, Item};
use crate::App;
use eframe::egui;
use serde_json::{json, Map, Value};

pub const FORMATS: [&str; 4] = ["svg", "dxf", "pdf", "plt"];
const MM: f64 = 2.0;

/// Name des Formats im Dialog (NAMES in exportMenu.ts)
pub fn format_name(f: &str) -> &'static str {
    match f {
        "svg" => "SVG",
        "dxf" => "DXF",
        "pdf" => "PDF",
        _ => "PLT / HPGL",
    }
}

/// Farbe je Bearbeitungsart (modeColor in render.ts, dunkle Ansicht)
pub fn mode_color(mode: Option<&str>) -> &'static str {
    match mode {
        Some("inside") => "#ffc107",
        Some("outside") => "#1e90ff",
        Some("on-line") => "#00ffcc",
        Some("pocket") => "#ff4d4d",
        Some("vcarve") => "#e05cff",
        Some("vplug") => "#ff9f1c",
        Some("drill") => "#7CFC00",
        Some("face") => "#c8a165",
        Some("tslot") => "#ff7ab8",
        _ => "#6d4aff",
    }
}

/// `v || alt` als Text
fn or(v: Option<&Value>, alt: &str) -> Value {
    if truthy(v) {
        v.cloned().unwrap_or(Value::Null)
    } else {
        json!(alt)
    }
}

/// Formen → Export-Elemente in mm (items in exportw.rs). mode: Maschinen-Art; layers: Laser-Ebenen und die gewählte
/// `own`: Zeichen-Ebenen (Name, Farbe) statt der Bearbeitungen als Ebenen der Datei
pub fn items(list: &[Value], mode: &str, layers: &[Value], active: Option<usize>, own: &[crate::drawlayers::Layer]) -> Vec<Value> {
    let k = 1.0 / MM;
    let mut out = vec![];
    for s in list.iter().filter(|s| !truthy(s.get("keepOut"))) {
        let mine = own.iter().enumerate().find(|(_, l)| s.get(crate::drawlayers::ID).and_then(Value::as_str) == Some(l.id.as_str()));
        let (layer, color) = if let Some((i, l)) = mine {
            let c = l.paint(i);
            (json!(l.name), json!(format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])))
        } else if mode == "plasma" {
            (json!("plasma"), json!("#ff4040"))
        } else if mode == "laser" {
            let l = layer_for(layers, active, s);
            (or(l.and_then(|l| l.get("name")), "0"), or(l.and_then(|l| l.get("color")), "#ff4040"))
        } else {
            let m = s.get("millingMode");
            (or(m, "outside"), json!(mode_color(m.and_then(Value::as_str))))
        };
        let base = |kind: &str| {
            let mut o = Map::new();
            o.insert("layer".into(), layer.clone());
            o.insert("color".into(), color.clone());
            if truthy(s.get("groupId")) {
                o.insert("group".into(), json!(js_string(&s["groupId"])));
            }
            o.insert("kind".into(), json!(kind));
            o
        };
        let n = |k: &str| js_number(s.get(k));
        let ty = s.get("type").and_then(Value::as_str).unwrap_or("");
        let arc = if ty == "arc" { shapes::arc_geometry(s) } else { None };
        if ty == "circle" {
            let mut o = base("circle");
            o.insert("cx".into(), json!(n("x") * k));
            o.insert("cy".into(), json!(n("y") * k));
            o.insert("r".into(), json!(n("w").abs() * k));
            out.push(Value::Object(o));
        } else if let Some(g) = arc {
            let mut o = base("arc");
            o.insert("cx".into(), json!(g.cx * k));
            o.insert("cy".into(), json!(g.cy * k));
            o.insert("r".into(), json!(g.r * k));
            o.insert("start".into(), json!(g.start));
            o.insert("sweep".into(), json!(g.sweep));
            out.push(Value::Object(o));
        } else if ty == "image" {
            let p = s.get("points").and_then(Value::as_array);
            let src = s.get("img").and_then(|i| i.get("src")).and_then(Value::as_str);
            if let (Some(p), Some(src)) = (p.filter(|p| p.len() == 4), src) {
                let mut o = base("image");
                o.insert("src".into(), json!(src));
                let c: Vec<Value> = p.iter().map(|q| json!({ "x": js_number(q.get("x")) * k, "y": js_number(q.get("y")) * k })).collect();
                o.insert("corners".into(), Value::Array(c));
                out.push(Value::Object(o));
            }
        } else {
            for p in shapes::shape_to_paths(s) {
                if p.pts.len() < 2 {
                    continue;
                }
                let mut o = base("path");
                o.insert("closed".into(), json!(p.closed));
                o.insert("pts".into(), Value::Array(p.pts.iter().map(|q| json!({ "x": q.x * k, "y": q.y * k })).collect()));
                out.push(Value::Object(o));
            }
        }
    }
    out
}

/// Gleiche Namen bekommen eine Nummer: in der Datei sind die Ebenen nur am Namen zu unterscheiden
fn unique_names(mut l: Vec<crate::drawlayers::Layer>) -> Vec<crate::drawlayers::Layer> {
    for i in 1..l.len() {
        let (name, mut n) = (l[i].name.clone(), 1);
        while l[..i].iter().any(|o| o.name == l[i].name) {
            n += 1;
            l[i].name = format!("{name} {n}");
        }
    }
    l
}

/// Datei-Inhalt eines Formats; None = nichts zu exportieren (exp.empty). Gibt (Text, übersprungene Bilder)
pub fn write(raw: &[Value], format: &str) -> Option<(String, u32)> {
    let list: Vec<Item> = raw.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect();
    if vexport::curve_items(&list, 0.02).is_empty() {
        return None;
    }
    vexport::export(&list, format).map(|r| (r.data, r.skipped_images))
}

/// Formen und ihre Export-Elemente: Auswahl (sel, ohne Auswahl oder all: alles), Vorderseite des aktiven Bettes
pub fn shapes_for(app_shapes: &[Value], lib_bed: &[Value], sel: &[usize], all: bool) -> Vec<Value> {
    let pick: Vec<usize> = if !all && !sel.is_empty() { sel.to_vec() } else { (0..app_shapes.len()).collect() };
    pick.into_iter().filter(|&i| app_shapes.get(i).is_some_and(|s| !not_shown(s))).filter_map(|i| lib_bed.get(i).cloned()).collect()
}

/// Was das Menü zeigt: Einträge (Format, alles?) mit Beschriftung
pub fn entries(tx: &Texts, n_sel: usize) -> Vec<(Option<String>, Vec<(&'static str, bool, String)>)> {
    let list = |all: bool| FORMATS.iter().map(|f| (*f, all, tx.t(&format!("exp.{f}")))).collect::<Vec<_>>();
    if n_sel > 0 {
        vec![(Some(tx.tv("cm.exportSel", &[("n", n_sel.to_string())])), list(false)), (Some(tx.t("cm.exportAll")), list(true))]
    } else {
        vec![(None, list(true))]
    }
}

impl App {
    /// Auswahl bzw. alles im gewählten Format speichern (export_drawing)
    /// Inhalt der Datei, übersprungene Bilder und Anzahl der Formen; None = nichts zu exportieren
    pub(crate) fn export_data(&self, format: &str, all: bool) -> Option<(String, u32, usize)> {
        let st = Settings::load();
        let lib = Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.libraries();
        let sel: Vec<usize> = self.ed.sel.iter().copied().collect();
        let list = shapes_for(self.project.shapes(), &lib.bed, &sel, all);
        let mode = self.project.bed_mode(self.project.active).to_string();
        let own = if self.jw.export_layers { unique_names(crate::drawlayers::of(&self.project)) } else { vec![] };
        let raw = items(&list, &mode, &lib.layers, lib.layer, &own);
        write(&raw, format).map(|(data, skipped)| (data, skipped, list.len()))
    }

    pub(crate) fn export_drawing(&mut self, format: &str, all: bool) {
        let Some((data, skipped, n)) = self.export_data(format, all) else { return self.log(self.tx.t("exp.empty")) };
        let name = format_name(format);
        let d = crate::filedlg::FileDialog::new().set_title(self.tx.tv("exp.saveTitle", &[("fmt", name.into())])).add_filter(name, &[format]).set_file_name(format!("cnc-craft.{format}"));
        let Some(p) = d.save_file() else { return };
        match std::fs::write(&p, data.as_bytes()) {
            Ok(()) => {
                let m = self.tx.tv("exp.saved", &[("n", n.to_string()), ("p", p.display().to_string())]);
                self.log(m);
                if skipped > 0 {
                    let m = self.tx.tv("exp.skippedImages", &[("n", skipped.to_string()), ("fmt", name.into())]);
                    self.log(m);
                }
            }
            Err(e) => self.log(format!("{} {e}", self.tx.t("log.error"))),
        }
    }

    /// Fenster mit den Formaten (statt des Menüs unter dem Knopf)
    pub(crate) fn export_window(&mut self, ctx: &egui::Context) {
        if !self.jw.export {
            return;
        }
        let mut open = true;
        let mut pick: Option<(&'static str, bool)> = None;
        let has = !crate::drawlayers::of(&self.project).is_empty();
        let own = &mut self.jw.export_layers;
        let groups = entries(&self.tx, self.ed.sel.len());
        crate::theme::window(self.tx.t("nat.exp.title")).id(egui::Id::unique("nat-export")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            for (head, list) in &groups {
                if let Some(h) = head {
                    crate::theme::section(ui, &h.to_string());
                }
                for (f, all, label) in list {
                    if ui.button(label).clicked() {
                        pick = Some((f, *all));
                    }
                }
                ui.add_space(4.0);
            }
            if has {
                crate::controls::check(ui, own, self.tx.t("nat.dl.exp")).on_hover_text(self.tx.t("nat.dl.expTip"));
            }
        });
        if let Some((f, all)) = pick {
            self.jw.export = false;
            self.export_drawing(f, all);
            return;
        }
        self.jw.export = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawlayers::{Layer, ID};

    /// Zeichen-Ebenen gehen mit Namen und Farbe in die Datei, alles andere wie bisher
    #[test]
    fn drawing_layers_go_into_the_file() {
        let shape = |id: &str, layer: Option<&str>| {
            let mut s = json!({ "id": id, "type": "circle", "x": 20.0, "y": 20.0, "w": 10.0, "h": 10.0, "millingMode": "inside" });
            if let Some(l) = layer {
                s[ID] = json!(l);
            }
            s
        };
        let list = [shape("a", Some("l1")), shape("b", Some("l2")), shape("c", None), shape("d", Some("weg"))];
        let mut own = [Layer::new("l1".into(), "Rahmen".into()), Layer::new("l2".into(), "Rahmen".into())];
        own[1].color = "#0a0b0c".into();
        let own = unique_names(own.to_vec());
        let v = items(&list, "mill", &[], None, &own);
        let names: Vec<&str> = v.iter().map(|i| i["layer"].as_str().unwrap()).collect();
        // ohne Ebene oder mit einer Ebene, die es nicht mehr gibt: nach der Bearbeitung
        assert_eq!(names, ["Rahmen", "Rahmen 2", "inside", "inside"]);
        assert_eq!(v[1]["color"], "#0a0b0c");
        // ohne Haken: genau wie vorher
        assert!(items(&list, "mill", &[], None, &[]).iter().all(|i| i["layer"] == "inside"));
        let text = write(&v, "svg").unwrap().0;
        assert!(text.contains("inkscape:label=\"Rahmen 2\"") && text.contains("#0a0b0c"), "{text}");
        assert!(write(&v, "dxf").unwrap().0.contains("RAHMEN_2"));
    }
}
