//! INLAY (Fräse, V-Stichel) WIE IN DER APP (src-ui/fixw.rs `inlay_open`, src/editor/inlay.ts): aus den gewählten
//! geschlossenen Formen wird die V-Carve-Tasche, dazu gespiegelte Stecker rechts daneben. Gerechnet wird mit der Rechnung
//! der App (core/src/rules.rs `inlay_parts`); Tiefe und Leimspalt wie dort gemerkt (`cnc_craft_inlay`, hier in der
//! Datei des Probestücks). Ein Rückgängig-Schritt; danach sind die Stecker ausgewählt.
use crate::edit::{new_id, Editor};
use crate::jsmath::to_fixed;
use crate::rpanel::parse_float;
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::MUTED;
use crate::App;
use eframe::egui::{self, RichText};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeSet;

pub const INLAY_KEY: &str = "cnc_craft_inlay";

/// Tiefe und Leimspalt aus den Feldern: `max(0.5, parseFloat || 3)`, `max(0, parseFloat || 0)`
pub fn vals(depth: &str, gap: &str) -> (f64, f64) {
    let pf = |s: &str, d: f64| {
        let v = parse_float(s);
        if v == 0.0 || v.is_nan() {
            d
        } else {
            v
        }
    };
    (pf(depth, 3.0).max(0.5), pf(gap, 0.0).max(0.0))
}
/// `Number(v) || d`
fn num_or(v: Option<&Value>, d: f64) -> f64 {
    let n = match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse().unwrap_or(f64::NAN)
            }
        }
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Null) => 0.0,
        _ => f64::NAN,
    };
    if n == 0.0 || n.is_nan() {
        d
    } else {
        n
    }
}
/// Startwerte der Felder: { depth: 3, gap: 0.5, ...gespeichert }, dann Number(…) || 3 bzw. || 0
pub fn start_fields(saved: Option<&Value>) -> (String, String) {
    let get = |k: &str, d: f64| saved.and_then(|s| s.get(k)).cloned().unwrap_or(json!(d));
    (crate::jsmath::js_num(num_or(Some(&get("depth", 3.0)), 3.0)), crate::jsmath::js_num(num_or(Some(&get("gap", 0.5)), 0.0)))
}
pub fn info(tx: &Texts, depth: f64, gap: f64) -> String {
    let s = (depth - gap).max(0.0);
    tx.tv("inlay.info", &[("p", to_fixed(depth, 1)), ("s", to_fixed(s, 1)), ("w", to_fixed(s + depth, 1))])
}
/// Formen, aus denen ein Inlay wird: geschlossen, Linienzug oder Kreis
pub fn picks(shapes: &[Value], sel: &BTreeSet<usize>) -> Vec<usize> {
    sel.iter()
        .copied()
        .filter(|&i| shapes.get(i).is_some_and(|s| crate::shapes::is_closed_shape(s) && matches!(s.get("type").and_then(Value::as_str), Some("polyline" | "circle"))))
        .collect()
}
/// Tasche + Stecker: Originale werden V-Carve-Taschen, Stecker hinten dran und ausgewählt. Gibt die Meldung zurück
pub fn make(shapes: &mut Vec<Value>, sel: &mut BTreeSet<usize>, depth: f64, gap: f64, ids: &[Value], tx: &Texts) -> Option<String> {
    let pick = picks(shapes, sel);
    if pick.is_empty() {
        return None;
    }
    let mut copy: Vec<Value> = pick.iter().map(|&i| shapes[i].clone()).collect();
    let plugs = crate::rules::inlay_parts(&mut copy, depth, gap, ids)?;
    for (k, &i) in pick.iter().enumerate() {
        let Some(o) = shapes[i].as_object_mut() else { continue };
        o.insert("millingMode".into(), copy[k].get("millingMode").cloned().unwrap_or(Value::Null));
        o.insert("millingDepth".into(), copy[k].get("millingDepth").cloned().unwrap_or(Value::Null));
        o.shift_remove("vStart");
    }
    let start = shapes.len();
    shapes.extend(plugs);
    *sel = (start..shapes.len()).collect();
    Some(tx.tv("inlay.done", &[("n", pick.len().to_string()), ("p", to_fixed(depth, 1)), ("s", to_fixed((depth - gap).max(0.0), 1))]))
}

#[derive(Default)]
struct Dlg {
    open: bool,
    depth: String,
    gap: String,
}
thread_local! {
    static DLG: RefCell<Dlg> = RefCell::new(Dlg::default());
}

impl App {
    /// Knopf „Inlay“: ohne passende Auswahl nur der Hinweis
    pub(crate) fn inlay_open(&mut self) {
        if picks(self.project.shapes(), &self.ed.sel).is_empty() {
            self.log(self.tx.t("inlay.selectFirst"));
            return;
        }
        let (depth, gap) = start_fields(Settings::load().json(INLAY_KEY).as_ref());
        DLG.with(|d| *d.borrow_mut() = Dlg { open: true, depth, gap });
    }

    pub(crate) fn inlay_window(&mut self, ctx: &egui::Context) {
        let mut d = DLG.with(|d| std::mem::take(&mut *d.borrow_mut()));
        if !d.open {
            return;
        }
        let tx = &self.tx;
        let mut ok = false;
        let mut close = false;
        let mut open = true;
        crate::theme::window(format!("🧩 {}", tx.t("inlay.title"))).id(egui::Id::unique("inlay-dlg")).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(tx.t("inlay.desc")).color(MUTED));
            for (key, buf) in [("inlay.depth", &mut d.depth), ("inlay.gap", &mut d.gap)] {
                ui.horizontal(|ui| {
                    ui.label(crate::unitfld::label(&tx.t(key)));
                    // bei Zoll zeigt das Feld Zoll, `buf` bleibt mm (wie das Schild daneben)
                    let left = crate::unitfld::text_field(ui, egui::Id::unique(("inlay-field", key)), buf, Some(crate::unitfld::Kind::Mm), |b| crate::theme::line(b).desired_width(70.0), true);
                    if left && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        ok = true;
                    }
                });
            }
            let (dv, gv) = vals(&d.depth, &d.gap);
            ui.label(RichText::new(info(tx, dv, gv)).color(MUTED));
            ui.label(RichText::new(tx.t("inlay.howto")).color(MUTED));
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✔ {}", tx.t("inlay.create")), true, |_| {});
            if c {
                close = true;
            }
            if k {
                ok = true;
            }
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        d.open = open && !close && !ok;
        let (depth, gap) = vals(&d.depth, &d.gap);
        DLG.with(|x| *x.borrow_mut() = d);
        if !ok {
            return;
        }
        crate::rpanel::store_keys(self, &[(INLAY_KEY, json!({ "depth": depth, "gap": gap }).to_string())]);
        let mut msg = None;
        let tx2 = &self.tx;
        Editor::change(&mut self.ed, &mut self.project, |shapes, sel, seed| {
            let n = picks(shapes, sel).len();
            let ids: Vec<Value> = (0..n).map(|_| json!(new_id(seed))).collect();
            msg = make(shapes, sel, depth, gap, &ids, tx2);
        });
        self.refresh(false);
        if let Some(m) = msg {
            self.log(m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_like_the_app() {
        assert_eq!(vals("", ""), (3.0, 0.0));
        assert_eq!(vals("0.2", "-1"), (0.5, 0.0));
        assert_eq!(vals("4", "0.3"), (4.0, 0.3));
        assert_eq!(start_fields(None), ("3".to_string(), "0.5".to_string()));
        assert_eq!(start_fields(Some(&json!({ "depth": "x", "gap": 0 }))), ("3".to_string(), "0".to_string()));
    }

    /// Zwilling: tests/fixtures/inlay-twins.json aus node native/tests/inlay-fixtures.ts
    #[test]
    fn same_inlay_and_gcode_as_the_app() {
        use crate::gcode::Job;
        use std::collections::HashMap;
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/inlay-twins.json")).expect("recorded results in native/tests/fixtures");
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 2);
        let mut bad = vec![];
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let mut project = crate::project::Project::parse(&c["project"].to_string()).ok().unwrap();
            let mut shapes = project.shapes().to_vec();
            let ids: Vec<&str> = c["sel"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
            let mut sel: BTreeSet<usize> = shapes.iter().enumerate().filter(|(_, s)| ids.contains(&s["id"].as_str().unwrap_or(""))).map(|(i, _)| i).collect();
            let (depth, gap) = vals(c["depth"].as_str().unwrap(), c["gap"].as_str().unwrap());
            let new_ids: Vec<Value> = c["newIds"].as_array().unwrap().clone();
            let msg = make(&mut shapes, &mut sel, depth, gap, &new_ids, &tx);
            if msg.as_deref() != c["log"].as_str() {
                bad.push(format!("{name}: message {msg:?} / app {:?}", c["log"]));
            }
            let selected: Vec<Value> = sel.iter().map(|&i| shapes[i]["id"].clone()).collect();
            if json!(selected) != c["selected"] {
                bad.push(format!("{name}: selection {selected:?}"));
            }
            let norm = |v: &Value| -> Value { serde_json::from_str(&crate::linkedcopies::js_json(v)).unwrap() };
            let after: Vec<Value> = shapes.iter().map(norm).collect();
            let want: Vec<Value> = c["after"].as_array().unwrap().iter().map(norm).collect();
            if after != want {
                let at = after.iter().zip(&want).position(|(a, b)| a != b);
                bad.push(format!("{name}: shapes differ at {at:?}: native {:?} / app {:?}", at.map(|i| &after[i]), at.map(|i| &want[i])));
            }
            *project.shapes_mut() = shapes;
            let map: HashMap<String, String> = serde_json::from_value(c["settings"].clone()).unwrap();
            let settings = Settings::from_map(map);
            match (Job { project: &project, settings: &settings, tx: &tx, grbl: None }).make() {
                Ok(m) => {
                    if m.gcode != c["gcode"].as_str().map(str::to_string) {
                        bad.push(format!("{name}: G-code differs"));
                    }
                }
                Err(r) => bad.push(format!("{name}: refused {r:?}")),
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
