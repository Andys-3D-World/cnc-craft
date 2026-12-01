//! GROSSES TEIL TEILEN, LASER UND PLASMA – Zwilling von `src/splitBeam.ts`: welche Laser-Ebenen den Umriss schneiden
//! (von Hand gewählt, sonst die kräftigste mit Linie auf einer geschlossenen Form), was jede Form für das Teilen ist
//! (Schnitt, Füllen, Linie, Schnittspalt, Randabstand für Anfahrbahn, Umweg und Gravur-Überlauf) und der Fingerabdruck,
//! an dem das Fenster merkt, dass die Stücke nicht mehr zum Original passen.
//!
//! Nur Vergleich (splitBeamRust.ts); das Teilen benutzt die Werte des Fensters. Fälle: `tests/fixtures/splitbeam-cases.json.gz`.

use crate::gcodesim::mx;
use crate::jsmath::js_num;
use crate::twosided::js_to_number;
use serde::Deserialize;
use serde_json::{json, Value};

const LASER_AVOID: f64 = 3.0;
const PLASMA_AVOID: f64 = 5.0;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub kind: String,
    pub shapes: Vec<Value>,
    #[serde(default)]
    pub setup: Value,
    #[serde(default)]
    pub layers: Vec<Value>,
    #[serde(default)]
    pub active_layer: Value,
    #[serde(default)]
    pub laser: Value,
    #[serde(default)]
    pub cuts: Vec<Value>,
    #[serde(default)]
    pub active_cut: Value,
    #[serde(default)]
    pub plasma_avoid: bool,
    /// Probe-Formen (eine Bearbeitung zur Probe, beim Teilen): Werte mit denselben Schneid-Ebenen wie die echten
    /// Formen, aber ohne Einfluss auf deren Auswahl. Nur wenn gegeben, steht `probeBeams` in der Antwort
    #[serde(default)]
    pub probes: Vec<Value>,
}

fn truthy(v: Option<&Value>) -> bool {
    crate::rules::is_truthy(v)
}
/// `${v}` in einer Vorlage
fn tpl(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => js_num(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => s.clone(),
        Some(x) => crate::twosided::js_string(x),
    }
}
fn num(v: Option<&Value>) -> f64 {
    js_to_number(v)
}
/// `x || 0`
fn or0(v: Option<&Value>) -> f64 {
    if truthy(v) {
        num(v)
    } else {
        0.0
    }
}

fn is_closed(s: &Value) -> bool {
    crate::shapes::shape_to_paths(s).first().is_some_and(|p| p.closed && p.pts.len() >= 3)
}

/// getLayer(id) || activeLayer || layers[0] || null
fn pick<'a>(list: &'a [Value], id: Option<&Value>, active: &'a Value) -> Option<&'a Value> {
    if let Some(id) = id.filter(|i| truthy(Some(i))) {
        if let Some(l) = list.iter().find(|l| l.get("id") == Some(id)) {
            return Some(l);
        }
    }
    if truthy(Some(active)) {
        return Some(active);
    }
    list.first()
}
fn mode_of(l: &Value) -> &str {
    l.get("mode").and_then(|m| m.as_str()).unwrap_or("")
}
fn has_fill(l: &Value) -> bool {
    matches!(mode_of(l), "fill" | "fill+line")
}
fn has_line(l: &Value) -> bool {
    matches!(mode_of(l), "line" | "fill+line")
}
fn energy(l: &Value) -> f64 {
    (num(l.get("power")) * num(l.get("passes"))) / mx(1.0, num(l.get("speed")))
}

/// laserCutLayers: Kandidaten in der Reihenfolge der Liste, `on` = Schneid-Ebene, `auto` = die kräftigste genommen
pub fn laser_cut_layers(job: &Job) -> (Vec<Value>, bool) {
    let mut used: Vec<Value> = Vec::new();
    for s in &job.shapes {
        if s.is_null() || truthy(s.get("keepOut")) || s.get("type").and_then(|t| t.as_str()) == Some("image") || !is_closed(s) {
            continue;
        }
        if let Some(l) = pick(&job.layers, s.get("laserLayerId"), &job.active_layer) {
            if has_line(l) {
                let id = l.get("id").cloned().unwrap_or(Value::Null);
                if !used.contains(&id) {
                    used.push(id);
                }
            }
        }
    }
    let id_of = |l: &Value| l.get("id").cloned().unwrap_or(Value::Null);
    let cands: Vec<&Value> = job.layers.iter().filter(|l| used.contains(&id_of(l))).collect();
    let chosen: Vec<Value> = job.setup.get("cutLayers").and_then(|c| c.as_array()).cloned().unwrap_or_default().into_iter().filter(|id| used.contains(id)).collect();
    let auto = chosen.is_empty();
    let mut on = chosen;
    if auto && !cands.is_empty() {
        let mut best = cands[0];
        for &l in &cands[1..] {
            if energy(l) > energy(best) {
                best = l;
            }
        }
        on = vec![id_of(best)];
    }
    let list = cands.iter().map(|l| json!({ "id": id_of(l), "name": l.get("name").cloned().unwrap_or(Value::Null), "color": l.get("color").cloned().unwrap_or(Value::Null), "on": on.contains(&id_of(l)) })).collect();
    (list, auto)
}

fn laser_beam(job: &Job, s: &Value, on: &[Value]) -> Value {
    let kerf = mx(0.0, or0(job.laser.get("kerf")));
    let offsets = job.laser.get("scanOffsets").and_then(|o| o.as_array()).cloned().unwrap_or_default();
    let scan = offsets.iter().fold(0.0, |m, p| mx(m, num(p.get("mm")).abs())) / 2.0;
    if s.get("type").and_then(|t| t.as_str()) == Some("image") {
        let over = num(s.get("img").and_then(|i| i.get("overscan")));
        let over = if over.is_nan() { 0.0 } else { over };
        return json!({ "cut": false, "fill": false, "line": false, "kerf": kerf, "margin": mx(0.0, over) + scan });
    }
    let Some(l) = pick(&job.layers, s.get("laserLayerId"), &job.active_layer) else { return Value::Null };
    let line = has_line(l);
    let avoid = if truthy(job.laser.get("avoidCut")) { LASER_AVOID } else { 0.0 };
    let id = l.get("id").cloned().unwrap_or(Value::Null);
    let lead = mx(mx(0.0, or0(l.get("leadIn"))), avoid);
    json!({
        "cut": line && on.contains(&id), "fill": has_fill(l), "line": line, "kerf": kerf,
        "margin": mx(if line { lead } else { 0.0 }, if has_fill(l) { scan } else { 0.0 })
    })
}

fn plasma_beam(job: &Job, s: &Value) -> Value {
    let Some(c) = pick(&job.cuts, s.get("plasmaCutId"), &job.active_cut) else { return Value::Null };
    let mode = match s.get("millingMode") {
        Some(m) if truthy(Some(m)) => tpl(Some(m)),
        _ => "outside".into(),
    };
    let on_line = mode == "on-line";
    let kerf = mx(0.0, num(c.get("kerf")));
    let avoid = if job.plasma_avoid { PLASMA_AVOID } else { 0.0 };
    let margin = if on_line { 0.0 } else { kerf / 2.0 + mx(mx(mx(0.0, num(c.get("leadIn"))), num(c.get("leadOut"))), avoid) };
    json!({ "cut": !on_line, "fill": false, "line": true, "kerf": kerf, "margin": margin })
}

pub fn run(job: &Job) -> Value {
    if job.kind == "laser" {
        let (list, auto) = laser_cut_layers(job);
        let on: Vec<Value> = list.iter().filter(|c| c["on"] == json!(true)).map(|c| c["id"].clone()).collect();
        let beams: Vec<Value> = job.shapes.iter().map(|s| laser_beam(job, s, &on)).collect();
        let layers: Vec<String> = job.layers.iter().map(|l| format!("{}:{}:{}", tpl(l.get("id")), tpl(l.get("mode")), tpl(l.get("leadIn")))).collect();
        let active = match &job.active_layer {
            Value::Object(o) => match o.get("id") {
                None | Some(Value::Null) => String::new(),
                id => tpl(id),
            },
            _ => String::new(),
        };
        let cut: Vec<String> = on.iter().map(|v| tpl(Some(v))).collect();
        let fp = format!("laser|{}|{}|{}|{}|{}", tpl(job.laser.get("kerf")), if truthy(job.laser.get("avoidCut")) { 1 } else { 0 }, layers.join(","), active, cut.join(","));
        let mut out = json!({ "cutLayers": { "list": list, "auto": auto }, "beams": beams, "fingerprint": fp });
        if !job.probes.is_empty() {
            out["probeBeams"] = json!(job.probes.iter().map(|s| laser_beam(job, s, &on)).collect::<Vec<_>>());
        }
        return out;
    }
    let beams: Vec<Value> = job.shapes.iter().map(|s| plasma_beam(job, s)).collect();
    let cuts: Vec<String> = job
        .cuts
        .iter()
        .map(|c| format!("{}:{}:{}{}", tpl(c.get("id")), tpl(c.get("kerf")), tpl(c.get("leadIn")), if num(c.get("leadOut")) > 0.0 { format!(":{}", tpl(c.get("leadOut"))) } else { String::new() }))
        .collect();
    let active = match &job.active_cut {
        Value::Object(o) => match o.get("id") {
            None | Some(Value::Null) => String::new(),
            id => tpl(id),
        },
        _ => String::new(),
    };
    let fp = format!("plasma|{}|{}|{}", if job.plasma_avoid { 1 } else { 0 }, cuts.join(","), active);
    let mut out = json!({ "cutLayers": null, "beams": beams, "fingerprint": fp });
    if !job.probes.is_empty() {
        out["probeBeams"] = json!(job.probes.iter().map(|s| plasma_beam(job, s)).collect::<Vec<_>>());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Job,
        want: Value,
    }

    #[test]
    fn same_split_beams_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/splitbeam-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 12, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            if let Some(d) = exact_diff(&run(&c.job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
