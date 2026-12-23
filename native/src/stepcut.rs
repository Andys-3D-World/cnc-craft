//! ZUSTELLUNG NEBEN DER FRÄSTIEFE (Issue 21) – Zustellung je Durchgang und seitlicher Bahnabstand an der Form selbst,
//! dazu „hin und her“ für offene Linien (Issue 18). Leeres Feld = Wert des Werkzeugs oder Material-Profils (blass im
//! Feld zu sehen). Gerechnet wird in milljob.rs (`step_cut`, `both_ways_fits`) und millgcode.rs.
//! Beim V-Carve: Mittellinie (`vCenter`, Issue 26, vcarveline.rs) oder Ringe wie früher.
//!
//! Mehrere Zustellungen („0.3; 2“) gelten der Reihe nach, die letzte bis zur Frästiefe (`list`, nicht beim V-Carve).
//!
//! An der Form steht `stepCut` = { d, ty, z?, list?, over? }: Ø und Art des Fräsers, für den getippt wurde. Mit einem anderen
//! Fräser gilt der Wert nicht (er könnte daran brechen) – darunter steht dann ein Hinweis.
use crate::jobtext::js_number;
use crate::milljob::{both_ways_fits, step_cut, step_list, takes_list, Lib, STEP_LIST_MAX, STEP_OVER_FACE, STEP_OVER_POCKET};
use crate::rpanel::{field_id, focused, jn, parse_float, row, text_in};
use crate::texts::Texts;
use crate::theme::{self, W};
use crate::rpsect;
use eframe::egui::{self, RichText};
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Default, Clone)]
pub struct Bufs {
    down: String,
    over: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// eine Zustellung für alle Durchgänge oder mehrere der Reihe nach; leer = wieder wie das Werkzeug
    Down(Vec<f64>),
    Over(Option<f64>),
    Both(bool),
    /// V-Carve: eine Bahn auf der Mittellinie (an) oder Ringe (aus)
    Center(bool),
}

fn mode(s: &Value) -> &str {
    s.get("millingMode").and_then(Value::as_str).filter(|m| !m.is_empty()).unwrap_or("outside")
}
fn has_down(s: &Value) -> bool {
    matches!(mode(s), "outside" | "inside" | "on-line" | "pocket" | "face" | "vcarve" | "vplug")
}
/// Wird an dieser Form mit V-Carve gefräst (selbst oder als weitere Bearbeitung)?
fn v_carves(s: &Value) -> bool {
    mode(s) == "vcarve" || s.get("ops").and_then(Value::as_array).is_some_and(|o| o.iter().any(|o| o["kind"] == "vcarve"))
}
/// Formen mit V-Carve – vor einer Änderung gemerkt, für `center_new`
pub fn carved(shapes: &[Value]) -> BTreeSet<String> {
    shapes.iter().filter(|s| v_carves(s)).map(|s| s["id"].to_string()).collect()
}
/// Neue V-Carve-Formen bekommen die Mittellinie. Was schon V-Carve war, bleibt wie es ist: ein altes Projekt behält seine
/// Ringe, bis jemand den Haken setzt
pub fn center_new(shapes: &mut [Value], before: &BTreeSet<String>) {
    for s in shapes.iter_mut().filter(|s| v_carves(s) && s.get("vCenter").is_none()) {
        if !before.contains(&s["id"].to_string()) {
            s["vCenter"] = json!(true);
        }
    }
}
fn has_over(s: &Value) -> bool {
    matches!(mode(s), "pocket" | "face")
}

/// Was für eine Form gilt: (eigene Zustellung, Zustellung ohne eigene, eigener Bahnabstand %, Bahnabstand ohne eigenen %)
fn values(s: &Value, tool: Option<&Value>) -> (Option<f64>, f64, Option<f64>, f64) {
    let (down, over) = step_cut(s, tool, mode(s));
    let prof = crate::mprof::clean(s.get("cutData")).filter(|c| crate::mprof::fits(c, tool));
    let z = prof.as_ref().map_or_else(|| tool.map_or(1.5, |t| js_number(t.get("stepZ"))), |c| js_number(c.get("stepZ")));
    (down, z.abs(), over.map(|o| o * 100.0), if mode(s) == "face" { 60.0 } else { 40.0 })
}

/// Getipptes: leer = zurück zum Werkzeug, keine Zahl = nichts tun
pub fn parse(t: &str, max: f64) -> Option<Option<f64>> {
    if t.trim().is_empty() {
        return Some(None);
    }
    let v = parse_float(t).abs();
    if !v.is_finite() {
        return None;
    }
    Some((v > 0.0).then(|| v.min(max)))
}

/// Eine oder mehrere Zustellungen: getrennt mit Semikolon, sonst mit Leerzeichen zwischen einfachen Zahlen oder mit Kommas,
/// wenn es mehrere sind (ein einzelnes Komma ist das Dezimalkomma). Ein Bruch wie 1/8 oder „1 1/2“ (Zoll) bleibt ein Wert.
/// `one` rechnet einen Teil in mm um. None = nichts tun
pub fn parse_steps(t: &str, max: f64, one: impl Fn(usize, &str) -> String) -> Option<Vec<f64>> {
    let t = t.trim();
    let commas = t.matches(',').count();
    let plain = |p: &str| p.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',');
    let parts: Vec<String> = if t.contains(';') {
        t.split(';').map(|p| p.trim().replace(',', ".")).collect()
    } else if commas > 1 && !t.contains(char::is_whitespace) || commas > 0 && t.contains('.') {
        t.split(',').map(|p| p.trim().to_string()).collect()
    } else if t.split_whitespace().all(plain) {
        t.split_whitespace().map(|p| p.replace(',', ".")).collect()
    } else {
        vec![t.replace(',', ".")]
    };
    let mut out = vec![];
    for (i, p) in parts.iter().filter(|p| !p.is_empty()).enumerate().take(STEP_LIST_MAX) {
        let v = parse(&one(i, p), max)?;
        // eine Null mitten in der Liste zählt nicht; allein heißt sie „wie das Werkzeug“
        out.extend(v);
    }
    Some(out)
}

/// An die ausgewählten Formen
pub fn apply(shapes: &mut [Value], sel: &BTreeSet<usize>, lib: &Lib, c: &Change) {
    for &i in sel {
        let Some(s) = shapes.get_mut(i) else { continue };
        if let Change::Both(on) = c {
            if *on && both_ways_fits(s) {
                s["cutBoth"] = json!(true);
            } else if let Some(o) = s.as_object_mut() {
                o.shift_remove("cutBoth");
            }
            continue;
        }
        if let Change::Center(on) = c {
            if v_carves(s) {
                s["vCenter"] = json!(*on);
            }
            continue;
        }
        if !has_down(s) || matches!(c, Change::Over(_)) && !has_over(s) {
            continue;
        }
        let tool = lib.for_shape(s).map(|t| lib.t(t));
        // was für einen anderen Fräser getippt war, zählt nicht mehr
        let keep = |k: &str| if step_fits(s, tool) { s["stepCut"].get(k).cloned() } else { None };
        let (mut z, mut list, mut over) = (keep("z"), keep("list"), keep("over"));
        match c {
            Change::Down(v) => {
                z = v.last().map(|v| jn(v.max(0.05)));
                list = (v.len() > 1 && takes_list(mode(s))).then(|| v.iter().map(|v| jn(v.max(0.05))).collect());
            }
            Change::Over(v) => over = v.map(|v| jn(v.max(5.0))),
            Change::Both(_) | Change::Center(_) => {}
        }
        let Some(o) = s.as_object_mut() else { continue };
        if z.is_none() && over.is_none() {
            o.shift_remove("stepCut");
            continue;
        }
        let d = tool.map_or(3.0, |t| js_number(t.get("diameter")));
        let mut v = json!({ "d": jn(d), "ty": tool.and_then(|t| t.get("type")).and_then(Value::as_str).unwrap_or("") });
        for (k, x) in [("z", z), ("list", list), ("over", over)] {
            if let Some(x) = x {
                v[k] = x;
            }
        }
        o.insert("stepCut".into(), v);
    }
}
fn step_fits(s: &Value, tool: Option<&Value>) -> bool {
    // mit einem Wert, der immer gilt, gefragt: passt der Fräser?
    let mut probe = json!({ "stepCut": s.get("stepCut").cloned().unwrap_or(Value::Null) });
    let Some(o) = probe["stepCut"].as_object_mut() else { return false };
    o.shift_remove("list");
    probe["stepCut"]["z"] = json!(1);
    step_cut(&probe, tool, "outside").0.is_some()
}

/// Zustellungen, die an der Form stehen und gelten: mehrere, eine oder keine
fn own_steps(s: &Value, tool: Option<&Value>) -> Vec<f64> {
    let list = step_list(s, tool, mode(s));
    if list.is_empty() { step_cut(s, tool, mode(s)).0.into_iter().collect() } else { list }
}

/// gleicher Wert bei allen? sonst None
fn same<T: PartialEq>(mut l: impl Iterator<Item = T>) -> Option<T> {
    let first = l.next()?;
    l.all(|x| x == first).then_some(first)
}

/// „4 Durchgänge bis 0.3 · 2.3 · 4.3 · 6 mm“ (bei vielen nur die ersten und der letzte)
fn passes_text(tx: &Texts, p: &[f64]) -> String {
    let f = |z: &f64| crate::unitfld::to_field(&crate::jsmath::js_num((z.abs() * 1000.0).round() / 1000.0));
    let list = if p.len() > 7 { format!("{} · … · {}", p[..5].iter().map(f).collect::<Vec<_>>().join(" · "), f(&p[p.len() - 1])) } else { p.iter().map(f).collect::<Vec<_>>().join(" · ") };
    tx.tv("nat.step.passes", &[("n", p.len().to_string()), ("list", format!("{list} {}", crate::unitfld::Kind::Mm.name(crate::unitfld::inch())))])
}

/// Die Zeilen unter der Frästiefe; gibt die Änderungen zurück
pub fn rows(ui: &mut egui::Ui, tx: &Texts, b: &mut Bufs, sel: &[&Value], lib: &Lib) -> Vec<Change> {
    let mut out = vec![];
    let of = |s: &Value| values(s, lib.for_shape(s).map(|t| lib.t(t)));
    let show = |v: Option<f64>| v.map(|v| crate::jsmath::js_num((v * 1000.0).round() / 1000.0)).unwrap_or_default();
    let downs: Vec<_> = sel.iter().filter(|s| has_down(s)).map(|s| of(s)).collect();
    if !downs.is_empty() {
        let own = same(sel.iter().filter(|s| has_down(s)).map(|s| own_steps(s, lib.for_shape(s).map(|t| lib.t(t)))));
        let mm: Vec<String> = own.iter().flatten().map(|v| show(Some(*v))).collect();
        // im Feld stehen die Werte in der gezeigten Einheit; ein nicht geänderter behält seinen mm-Wert
        let typed: Vec<String> = mm.iter().map(|v| crate::unitfld::to_field(v)).collect();
        if !focused(ui, "step-down") {
            b.down = typed.join("; ");
        }
        let hint = if own.is_none() { "…".to_string() } else { same(downs.iter().map(|v| v.1)).map_or("…".into(), |v| crate::unitfld::to_field(&show(Some(v)))) };
        if row(ui, &tx.t("nat.step.down"), &tx.t("nat.step.downTip"), |ui| {
            crate::unitfld::text_field(ui, field_id("step-down"), &mut b.down, None, |b| rpsect::field_w(b, 72.0).hint_text(&hint), true)
        }) {
            let one = |i: usize, p: &str| if typed.get(i).is_some_and(|t| t == p) { mm[i].clone() } else { crate::unitfld::from_field(p, "") };
            out.extend(parse_steps(&b.down, 100.0, one).map(Change::Down));
        }
        // von Hand: so tief wird es nach jedem Durchgang
        if let Some(l) = own.filter(|l| l.len() > 1) {
            let depths = same(sel.iter().filter(|s| takes_list(mode(s))).map(|s| js_number(s.get("millingDepth")))).filter(|d| *d < 0.0);
            if let Some(d) = depths {
                ui.add(egui::Label::new(RichText::new(passes_text(tx, &crate::millgcode::passes_by(d, l[l.len() - 1], &l))).font(theme::font(9.2, W::Regular)).color(theme::MUTED)).wrap());
            }
        }
    }
    let overs: Vec<_> = sel.iter().filter(|s| has_over(s)).map(|s| of(s)).collect();
    if !overs.is_empty() {
        let own = same(overs.iter().map(|v| v.2));
        if !focused(ui, "step-over") {
            b.over = show(own.flatten());
        }
        let max = if sel.iter().any(|s| mode(s) == "pocket") { STEP_OVER_POCKET } else { STEP_OVER_FACE };
        let hint = if own.is_none() { "…".to_string() } else { same(overs.iter().map(|v| v.3)).map_or("…".into(), |v| show(Some(v))) };
        if row(ui, &tx.t("nat.step.over"), &tx.tv("nat.step.overTip", &[("max", show(Some(max)))]), |ui| text_in(ui, "step-over", &mut b.over, 72.0, true, &hint)) {
            out.extend(parse(&b.over, max).map(Change::Over));
        }
    }
    if sel.iter().any(|s| has_down(s) && s.get("stepCut").is_some_and(Value::is_object) && !step_fits(s, lib.for_shape(s).map(|t| lib.t(t)))) {
        ui.add(egui::Label::new(RichText::new(tx.t("nat.step.off")).font(theme::font(9.2, W::Regular)).color(theme::WARNING)).wrap());
    }
    let open: Vec<bool> = sel.iter().filter(|s| both_ways_fits(s)).map(|s| s.get("cutBoth") == Some(&json!(true))).collect();
    if !open.is_empty() {
        let mut on = open.iter().all(|x| *x);
        if rpsect::check(ui, &tx.t("nat.step.both"), &mut on, true).on_hover_text(tx.t("nat.step.bothTip")).changed() {
            out.push(Change::Both(on));
        }
    }
    let carve: Vec<bool> = sel.iter().filter(|s| v_carves(s)).map(|s| s.get("vCenter") == Some(&json!(true))).collect();
    if !carve.is_empty() {
        let mut on = carve.iter().all(|x| *x);
        if rpsect::check(ui, &tx.t("nat.step.center"), &mut on, true).on_hover_text(tx.t("nat.step.centerTip")).changed() {
            out.push(Change::Center(on));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_values_go_to_the_shapes_with_their_tool() {
        let tools = [json!({ "id": "a", "type": "endmill", "diameter": 6, "stepZ": 2 }), json!({ "id": "b", "type": "endmill", "diameter": 1, "stepZ": 0.3 })];
        let lib = Lib { list: &tools, len: 2, active: Some(0) };
        let mut l = vec![
            json!({ "id": "p", "toolId": "a", "millingMode": "pocket" }),
            json!({ "id": "o", "toolId": "b", "millingMode": "outside" }),
            json!({ "id": "d", "toolId": "a", "millingMode": "drill" }),
            json!({ "id": "n", "type": "line", "millingMode": "on-line" }),
        ];
        let all: BTreeSet<usize> = (0..4).collect();
        apply(&mut l, &all, &lib, &Change::Down(vec![0.5]));
        apply(&mut l, &all, &lib, &Change::Over(Some(50.0)));
        apply(&mut l, &all, &lib, &Change::Both(true));
        assert_eq!(l[0]["stepCut"], json!({ "d": 6, "ty": "endmill", "z": 0.5, "over": 50 }));
        assert_eq!(l[1]["stepCut"], json!({ "d": 1, "ty": "endmill", "z": 0.5 }));
        assert!(l[2].get("stepCut").is_none());
        assert_eq!((l[0].get("cutBoth"), l[3].get("cutBoth")), (None, Some(&json!(true))));
        assert_eq!(values(&l[0], Some(&tools[0])), (Some(0.5), 2.0, Some(50.0), 40.0));
        // another cutter for the pocket: its own value is not used, and the next edit does not bring the old one back
        l[0]["toolId"] = json!("b");
        assert!(!step_fits(&l[0], Some(&tools[1])));
        assert_eq!(values(&l[0], Some(&tools[1])), (None, 0.3, None, 40.0));
        apply(&mut l, &[0].into(), &lib, &Change::Over(Some(30.0)));
        assert_eq!(l[0]["stepCut"], json!({ "d": 1, "ty": "endmill", "over": 30 }));
        // emptied: nothing left at the shape
        for c in [Change::Down(vec![]), Change::Over(None), Change::Both(false)] {
            apply(&mut l, &all, &lib, &c);
        }
        assert!(l.iter().all(|s| s.get("stepCut").is_none() && s.get("cutBoth").is_none()));
    }

    /// mehrere Zustellungen an einer Form: der Reihe nach, beim V-Carve nur die letzte
    #[test]
    fn depths_by_hand() {
        let raw = |_: usize, p: &str| p.to_string();
        let p = |t: &str| parse_steps(t, 100.0, raw);
        for t in ["0,3; 2", "0.3 2", "0,3 2", " 0,3 ;2; ", "0.3, 2", "0.3;0;2"] {
            assert_eq!(p(t), Some(vec![0.3, 2.0]), "{t}");
        }
        assert_eq!((p("1,2,3"), p("1,5"), p("1.5"), p(""), p("0"), p("1; x")), (Some(vec![1.0, 2.0, 3.0]), Some(vec![1.5]), Some(vec![1.5]), Some(vec![]), Some(vec![]), None));

        // Brüche (Zoll) bleiben ganz
        let seen = std::cell::RefCell::new(vec![]);
        let note = |_: usize, p: &str| {
            seen.borrow_mut().push(p.to_string());
            "1".to_string()
        };
        for t in ["1/8", "1 1/2", "1/16; 1/8", "0.5 in"] {
            parse_steps(t, 100.0, note);
        }
        assert_eq!(*seen.borrow(), ["1/8", "1 1/2", "1/16", "1/8", "0.5 in"]);

        let tools = [json!({ "id": "a", "type": "endmill", "diameter": 6, "stepZ": 2, "fluteLen": 10 })];
        let lib = Lib { list: &tools, len: 1, active: Some(0) };
        let mut l = vec![json!({ "id": "p", "toolId": "a", "millingMode": "pocket" }), json!({ "id": "v", "toolId": "a", "millingMode": "vcarve" })];
        let all: BTreeSet<usize> = (0..2).collect();
        apply(&mut l, &all, &lib, &Change::Down(vec![0.3, 2.0, 15.0]));
        assert_eq!(l[0]["stepCut"], json!({ "d": 6, "ty": "endmill", "z": 15, "list": [0.3, 2, 15] }));
        assert_eq!(l[1]["stepCut"], json!({ "d": 6, "ty": "endmill", "z": 15 }));
        assert_eq!(own_steps(&l[0], Some(&tools[0])), [0.3, 2.0, 10.0]);
        // Bahnabstand geändert: die Liste bleibt; eine einzelne Zustellung nimmt sie weg
        apply(&mut l, &all, &lib, &Change::Over(Some(50.0)));
        assert_eq!(l[0]["stepCut"]["list"], json!([0.3, 2, 15]));
        apply(&mut l, &all, &lib, &Change::Down(vec![1.0]));
        assert_eq!(l[0]["stepCut"], json!({ "d": 6, "ty": "endmill", "z": 1, "over": 50 }));
        let tx = Texts::new("de");
        assert!(passes_text(&tx, &[-0.3, -2.3, -3.0]).contains("0.3 · 2.3 · 3 mm"));
        assert!(passes_text(&tx, &[-1.0, -2.0, -3.0, -4.0, -5.0, -6.0, -7.0, -8.0]).contains("5 · … · 8 mm"));
    }

    /// Issue 26: neue V-Carve-Formen nehmen die Mittellinie, alte behalten ihre Ringe, bis jemand den Haken setzt
    #[test]
    fn centre_line_for_new_v_carves_only() {
        let lib = Lib { list: &[], len: 0, active: None };
        let mut l = vec![
            json!({ "id": "old", "millingMode": "vcarve" }),
            json!({ "id": "new", "millingMode": "pocket" }),
            json!({ "id": "off", "millingMode": "pocket", "vCenter": false }),
            json!({ "id": "op", "millingMode": "pocket" }),
            json!({ "id": "cut", "millingMode": "outside" }),
        ];
        let before = carved(&l);
        l[1]["millingMode"] = json!("vcarve");
        l[2]["millingMode"] = json!("vcarve");
        l[3]["ops"] = json!([{ "kind": "vcarve", "depth": -2 }]);
        center_new(&mut l, &before);
        let has = |l: &[Value]| l.iter().map(|s| s.get("vCenter").and_then(Value::as_bool)).collect::<Vec<_>>();
        assert_eq!(has(&l), [None, Some(true), Some(false), Some(true), None]);
        let all: BTreeSet<usize> = (0..5).collect();
        apply(&mut l, &all, &lib, &Change::Center(true));
        assert_eq!(has(&l), [Some(true), Some(true), Some(true), Some(true), None]);
        apply(&mut l, &[0].into(), &lib, &Change::Center(false));
        assert_eq!(l[0]["vCenter"], json!(false));
    }

    /// Echte Buchstaben durch den ganzen Weg (Schrift → Formen → G-Code): die Prüfung findet nichts, der Kegel ragt nie
    /// über den Rand der Buchstaben, und die Mittellinie braucht viel weniger Zeit als die Ringe
    #[test]
    fn letters_along_the_centre_line() {
        use crate::project::{Project, MM_TO_PX};
        use crate::textshape::{self, FontSrc, TextParams};
        let tx = Texts::new("en");
        let st = crate::settings::Settings::from_map(Default::default());
        let tan = 30f64.to_radians().tan();
        let mut seed = 1;
        for (file, text, h) in [
            ("opensans/OpenSans-Variable.ttf", "A8 &", 20.0),
            ("lora/Lora-Variable.ttf", "Rag", 25.0),
            ("greatvibes/GreatVibes-Regular.ttf", "Love", 25.0),
            ("cinzel/Cinzel-Variable.ttf", "QUEEN", 18.0),
            ("pressstart2p/PressStart2P-Regular.ttf", "B4", 10.0),
        ] {
            let p = TextParams { text: text.into(), height_mm: h, ..TextParams::default() };
            let t = textshape::trace(FontSrc::Bytes(&textshape::tests::font_bytes(file)), &p).unwrap();
            let shapes = textshape::text_shapes(&p, &t, 10.0 * MM_TO_PX, 10.0 * MM_TO_PX, Some("vcarve"), &mut seed);
            let edges: Vec<[[f64; 2]; 2]> = t.loops.iter().flat_map(|l| (0..l.len()).map(move |i| [l[i], l[(i + 1) % l.len()]])).collect();
            // (innen?, Abstand zum Rand)
            let info = |x: f64, y: f64| {
                let (mut ins, mut d) = (false, f64::INFINITY);
                for [a, b] in &edges {
                    if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
                        ins = !ins;
                    }
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let u = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                    d = d.min((x - a[0] - u * dx).hypot(y - a[1] - u * dy));
                }
                (ins, d)
            };
            for (depth, step) in [(-20.0, 50.0), (-1.5, 0.8)] {
                let make = |center: bool| {
                    let list: Vec<Value> = shapes
                        .iter()
                        .map(|s| {
                            let mut s = s.clone();
                            s["toolId"] = json!("v");
                            s["millingDepth"] = json!(depth);
                            if center {
                                s["vCenter"] = json!(true);
                            }
                            s
                        })
                        .collect();
                    let tool = json!([{ "id": "v", "name": "V 60", "type": "vbit", "diameter": 12, "angle": 60, "tipDia": 0.1, "stepZ": step, "feedrate": 1000, "plungeFeed": 300, "rpm": 18000 }]);
                    let text = json!({ "format": "cnc-craft-project", "machineMode": "mill", "tools": tool, "shapes": list }).to_string();
                    let project = Project::parse(&text).ok().unwrap();
                    let g = crate::gcode::Job { project: &project, settings: &st, tx: &tx, grbl: None }.make().ok().unwrap().gcode.unwrap();
                    let o: crate::gcodelint::LintOptions = serde_json::from_value(json!({ "kind": "mill", "bedW": 400, "bedH": 400 })).unwrap();
                    assert_eq!(crate::gcodelint::lint_gcode(&g, &o), json!([]), "{file} {depth} {center}");
                    let sim = crate::gcodesim::parse(&g, &crate::simtab::options());
                    (g, sim)
                };
                let ((_, rings), (g, line)) = (make(false), make(true));
                assert!(line.total_time < rings.total_time * 0.6, "{file} {depth}: {} {}", line.total_time, rings.total_time);
                let (mut at, mut worst) = ([0.0f64, 0.0, 5.0], 0.0f64);
                for l in g.lines().map(|l| l.split('(').next().unwrap_or("")).filter(|l| l.starts_with("G1") || l.starts_with("G0")) {
                    let mut to = at;
                    for w in l.split_whitespace() {
                        if let Some(k) = "XYZ".find(&w[..1]) {
                            to[k] = w[1..].parse().unwrap();
                        }
                    }
                    for i in 0..=4 {
                        let q: Vec<f64> = (0..3).map(|k| at[k] + (to[k] - at[k]) * i as f64 / 4.0).collect();
                        if q[2] < -0.001 {
                            let (ins, d) = info(q[0] - 10.0, q[1] - 10.0);
                            worst = worst.max(0.05 - q[2] * tan - if ins { d } else { -d });
                        }
                    }
                    at = to;
                }
                assert!(worst < 0.01, "{file} {depth}: {worst} mm over the edge");
            }
        }
    }

    /// Issue #28: ein V-Carve-Text allein. Ohne V-Stichel gibt es keinen Job (mit Grund) statt einer leeren Simulation;
    /// mit Schlichtgang geht es erst bis knapp über die Tiefengrenze und dann in einem letzten Gang auf sie
    #[test]
    fn lone_vcarve_text_finish_pass_and_no_vbit() {
        use crate::project::{Project, MM_TO_PX};
        use crate::textshape::{self, FontSrc, TextParams};
        let tx = Texts::new("en");
        let st = crate::settings::Settings::from_map(Default::default());
        let mut seed = 1;
        let p = TextParams { text: "OH".into(), height_mm: 20.0, ..TextParams::default() };
        let t = textshape::trace(FontSrc::Bytes(&textshape::tests::font_bytes("opensans/OpenSans-Variable.ttf")), &p).unwrap();
        let shapes = textshape::text_shapes(&p, &t, 10.0 * MM_TO_PX, 10.0 * MM_TO_PX, Some("vcarve"), &mut seed);
        let make = |tool: &str, center: bool, allow: f64| {
            let list: Vec<Value> = shapes
                .iter()
                .map(|s| {
                    let mut s = s.clone();
                    s["toolId"] = json!(tool);
                    s["millingDepth"] = json!(-20.0);
                    s["vCenter"] = json!(center);
                    if allow > 0.0 {
                        s["finishAllow"] = json!(allow);
                    }
                    s
                })
                .collect();
            let tools = json!([{ "id": "v", "name": "V 60", "type": "vbit", "diameter": 6, "angle": 60, "tipDia": 0.1, "stepZ": 50, "feedrate": 1000, "plungeFeed": 300, "rpm": 18000 },
                { "id": "e", "name": "Mill", "type": "endmill", "diameter": 3, "stepZ": 1, "feedrate": 1000, "plungeFeed": 300, "rpm": 18000 }]);
            let text = json!({ "format": "cnc-craft-project", "machineMode": "mill", "tools": tools, "shapes": list }).to_string();
            let project = Project::parse(&text).ok().unwrap();
            crate::gcode::Job { project: &project, settings: &st, tx: &tx, grbl: None }.make().ok().unwrap()
        };
        // Schaftfräser: kein Job, der Grund ist die Meldung
        let m = make("e", true, 0.0);
        assert!(m.gcode.is_none());
        assert!(m.none.contains("V-bit"), "{}", m.none);
        // Z jeder Schnittbewegung
        let zs = |g: &str| -> Vec<f64> {
            let mut z = 5.0;
            let mut out = vec![];
            for l in g.lines().map(|l| l.split('(').next().unwrap_or("")) {
                if let Some(w) = l.split_whitespace().find(|w| w.starts_with('Z')) {
                    z = w[1..].parse().unwrap();
                }
                if l.starts_with("G1") {
                    out.push(z);
                }
            }
            out
        };
        for center in [true, false] {
            let plain = make("v", center, 0.0).gcode.unwrap();
            let fin = make("v", center, 0.5).gcode.unwrap();
            let o: crate::gcodelint::LintOptions = serde_json::from_value(json!({ "kind": "mill", "bedW": 400, "bedH": 400 })).unwrap();
            assert_eq!(crate::gcodelint::lint_gcode(&fin, &o), json!([]), "{center}");
            let low = |g: &str| zs(g).into_iter().fold(0.0, f64::min);
            let deepest = low(&plain);
            // die Tiefe ist von der Breite der Buchstaben begrenzt (weniger als 20 mm), der Schlichtgang ändert sie nicht
            assert!(deepest > -6.0 && deepest < -1.0, "{center} {deepest}");
            assert!((low(&fin) - deepest).abs() < 0.002, "{center}: {} {deepest}", low(&fin));
            // ohne Schlichtgang ein Gang; mit ihm erst bis 0,5 mm darüber, dann ganz hinunter
            let at = |g: &str, z: f64| zs(g).iter().filter(|v| (**v - z).abs() < 0.002).count();
            assert_eq!(at(&plain, deepest + 0.5), 0, "{center}");
            assert!(at(&fin, deepest + 0.5) > 0 && at(&fin, deepest) > 0, "{center}");
            let z = zs(&fin);
            // erst der Gang bis 0,5 mm darüber (dort wird geklemmt), erst danach geht es tiefer
            let below = z.iter().position(|v| *v < deepest + 0.5 - 0.002).unwrap();
            assert!(z[..below].iter().filter(|v| (**v - deepest - 0.5).abs() < 0.002).count() > 10, "{center}: the rough pass comes first");
        }
    }

    #[test]
    fn typed_text() {
        assert_eq!(parse(" ", 70.0), Some(None));
        assert_eq!(parse("0", 70.0), Some(None));
        assert_eq!(parse("x", 70.0), None);
        assert_eq!(parse("-1.5", 70.0), Some(Some(1.5)));
        assert_eq!(parse("95", 70.0), Some(Some(70.0)));
    }
}
