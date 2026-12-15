//! ZUSTELLUNG NEBEN DER FRÄSTIEFE (Issue 21) – Zustellung je Durchgang und seitlicher Bahnabstand an der Form selbst,
//! dazu „hin und her“ für offene Linien (Issue 18). Leeres Feld = Wert des Werkzeugs oder Material-Profils (blass im
//! Feld zu sehen). Gerechnet wird in milljob.rs (`step_cut`, `both_ways_fits`) und millgcode.rs.
//!
//! An der Form steht `stepCut` = { d, ty, z?, over? }: Ø und Art des Fräsers, für den getippt wurde. Mit einem anderen
//! Fräser gilt der Wert nicht (er könnte daran brechen) – darunter steht dann ein Hinweis.
use crate::jobtext::js_number;
use crate::milljob::{both_ways_fits, step_cut, Lib, STEP_OVER_FACE, STEP_OVER_POCKET};
use crate::rpanel::{focused, jn, parse_float, row, text_in};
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
    /// None = wieder wie das Werkzeug
    Down(Option<f64>),
    Over(Option<f64>),
    Both(bool),
}

fn mode(s: &Value) -> &str {
    s.get("millingMode").and_then(Value::as_str).filter(|m| !m.is_empty()).unwrap_or("outside")
}
fn has_down(s: &Value) -> bool {
    matches!(mode(s), "outside" | "inside" | "on-line" | "pocket" | "face" | "vcarve" | "vplug")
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
        if !has_down(s) || matches!(c, Change::Over(_)) && !has_over(s) {
            continue;
        }
        let tool = lib.for_shape(s).map(|t| lib.t(t));
        // was für einen anderen Fräser getippt war, zählt nicht mehr
        let keep = |k: &str| if step_fits(s, tool) { s["stepCut"].get(k).cloned() } else { None };
        let (mut z, mut over) = (keep("z"), keep("over"));
        match c {
            Change::Down(v) => z = v.map(|v| jn(v.max(0.05))),
            Change::Over(v) => over = v.map(|v| jn(v.max(5.0))),
            Change::Both(_) => {}
        }
        let Some(o) = s.as_object_mut() else { continue };
        if z.is_none() && over.is_none() {
            o.shift_remove("stepCut");
            continue;
        }
        let d = tool.map_or(3.0, |t| js_number(t.get("diameter")));
        let mut v = json!({ "d": jn(d), "ty": tool.and_then(|t| t.get("type")).and_then(Value::as_str).unwrap_or("") });
        for (k, x) in [("z", z), ("over", over)] {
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
    if !probe["stepCut"].is_object() {
        return false;
    }
    probe["stepCut"]["z"] = json!(1);
    step_cut(&probe, tool, "outside").0.is_some()
}

/// gleicher Wert bei allen? sonst None
fn same<T: PartialEq>(mut l: impl Iterator<Item = T>) -> Option<T> {
    let first = l.next()?;
    l.all(|x| x == first).then_some(first)
}

/// Die Zeilen unter der Frästiefe; gibt die Änderungen zurück
pub fn rows(ui: &mut egui::Ui, tx: &Texts, b: &mut Bufs, sel: &[&Value], lib: &Lib) -> Vec<Change> {
    let mut out = vec![];
    let of = |s: &Value| values(s, lib.for_shape(s).map(|t| lib.t(t)));
    let show = |v: Option<f64>| v.map(|v| crate::jsmath::js_num((v * 1000.0).round() / 1000.0)).unwrap_or_default();
    let downs: Vec<_> = sel.iter().filter(|s| has_down(s)).map(|s| of(s)).collect();
    if !downs.is_empty() {
        let own = same(downs.iter().map(|v| v.0));
        if !focused(ui, "step-down") {
            b.down = show(own.flatten());
        }
        let hint = if own.is_none() { "…".to_string() } else { same(downs.iter().map(|v| v.1)).map_or("…".into(), |v| crate::unitfld::to_field(&show(Some(v)))) };
        if row(ui, &tx.t("nat.step.down"), &tx.t("nat.step.downTip"), |ui| text_in(ui, "step-down", &mut b.down, 72.0, true, &hint)) {
            out.extend(parse(&b.down, 100.0).map(Change::Down));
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
        apply(&mut l, &all, &lib, &Change::Down(Some(0.5)));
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
        for c in [Change::Down(None), Change::Over(None), Change::Both(false)] {
            apply(&mut l, &all, &lib, &c);
        }
        assert!(l.iter().all(|s| s.get("stepCut").is_none() && s.get("cutBoth").is_none()));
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
