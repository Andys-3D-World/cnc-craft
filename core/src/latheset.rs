//! DREHBANK: Einstellungen und Werkzeuge aufräumen (gespeicherte oder fremde Projekte), Werkzeug-Bibliothek einlesen,
//! die Kontur aus der Zeichnung und der Auftrag für lathe.rs – früher in src/lathe/latheJob.ts und latheRust.ts.
//! Die Zeichnung ist die halbe Kontur von der Seite: waagerecht = Drehachse, rechts = Planfläche (Z0), links = Futter.
use crate::{jsmath, lathe, lathepresets, shapes};
use serde_json::{json, Map, Value};
use std::collections::HashSet;

/// Weltkoordinaten: 2 je mm
const PX: f64 = 2.0;
/// gleiche Zahl wie JOB_VERSION in lathe.rs
const JOB_VERSION: u32 = 1;

fn num(v: &Value, lo: f64, hi: f64, d: f64) -> f64 {
    v.as_f64().map_or(d, |x| x.clamp(lo, hi))
}
/// Zahl wie im Fenster (30 statt 30.0)
fn n(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        json!(x as i64)
    } else {
        json!(x)
    }
}
fn txt<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
/// Text kürzen wie slice(0, max) im Fenster (gezählt in UTF-16)
fn cut(s: &str, max: usize) -> String {
    String::from_utf16_lossy(&s.encode_utf16().take(max).collect::<Vec<_>>())
}

fn def_ops() -> Vec<Value> {
    vec![
        json!({ "kind": "face", "on": true, "tool": "l1" }),
        json!({ "kind": "rough", "on": true, "tool": "l1" }),
        json!({ "kind": "finish", "on": true, "tool": "l2" }),
        json!({ "kind": "drill", "on": false, "tool": "l4", "depth": 10 }),
        json!({ "kind": "groove", "on": false, "tool": "l3", "z": -10, "width": 2, "d": 10 }),
        json!({ "kind": "part", "on": false, "tool": "l3", "d": 0 }),
    ]
}

/// Zahlen des Auftrags: Vorgabe und erlaubter Bereich
const LIMITS: [(&str, f64, f64, f64); 13] = [
    ("stockD", 30.0, 1.0, 1000.0),
    ("faceAllow", 1.0, 0.0, 20.0),
    ("stickOut", 60.0, 1.0, 3000.0),
    ("margin", 3.0, 0.5, 50.0),
    ("allowX", 0.2, 0.0, 3.0),
    ("allowZ", 0.05, 0.0, 3.0),
    ("vc", 90.0, 1.0, 1000.0),
    ("maxRpm", 1500.0, 10.0, 10000.0),
    ("safeX", 3.0, 1.0, 100.0),
    ("safeZ", 5.0, 1.0, 200.0),
    ("clear", 0.5, 0.1, 5.0),
    ("tailD", 12.0, 0.0, 500.0),
    ("tailZ", 0.0, -3000.0, 200.0),
];

/// Zahlen, die nur im Projekt stehen, wenn sie von der Vorgabe abweichen (ältere Projekte bleiben, wie sie sind)
const EXTRA: [(&str, f64, f64, f64); 3] = [("holeD", 0.0, 0.0, 1000.0), ("holeL", 0.0, 0.0, 3000.0), ("threadFeed", lathe::THREAD_FEED, 10.0, 5000.0)];
/// Vorgabe und Bereich eines Feldes aus dem Auftrag
pub fn limit(k: &str) -> Option<(f64, f64, f64)> {
    LIMITS.iter().chain(&EXTRA).find(|l| l.0 == k).map(|l| (l.1, l.2, l.3))
}

/// alle Arten von Drehwerkzeugen
pub const TOOL_KINDS: [&str; 6] = ["turn", "groove", "drill", "bore", "thread", "threadIn"];
/// Bearbeitungen, die es mehrmals geben kann und die sich entfernen lassen
pub const MORE_OPS: [&str; 3] = ["bore", "thread", "threadIn"];

/// Regelgewinde und die gängigen Feingewinde nach ISO 262: Nenndurchmesser und Steigungen, die gröbste zuerst
pub const METRIC: [(f64, &[f64]); 18] = [
    (3.0, &[0.5, 0.35]),
    (4.0, &[0.7, 0.5]),
    (5.0, &[0.8, 0.5]),
    (6.0, &[1.0, 0.75]),
    (7.0, &[1.0, 0.75]),
    (8.0, &[1.25, 1.0, 0.75]),
    (10.0, &[1.5, 1.25, 1.0]),
    (12.0, &[1.75, 1.5, 1.25]),
    (14.0, &[2.0, 1.5]),
    (16.0, &[2.0, 1.5]),
    (18.0, &[2.5, 2.0, 1.5]),
    (20.0, &[2.5, 2.0, 1.5]),
    (22.0, &[2.5, 2.0, 1.5]),
    (24.0, &[3.0, 2.0]),
    (27.0, &[3.0, 2.0]),
    (30.0, &[3.5, 2.0]),
    (33.0, &[3.5, 2.0]),
    (36.0, &[4.0, 3.0]),
];

/// Gespeichertes oder fremdes Projekt: nur bekannte Felder, nur sinnvolle Werte
pub fn clean(raw: &Value) -> Value {
    let (j, o) = (&raw["job"], &raw["out"]);
    let mut job = Map::new();
    for (k, d, lo, hi) in LIMITS {
        job.insert(k.into(), n(num(&j[k], lo, hi, d)));
    }
    for (k, d, lo, hi) in EXTRA {
        let v = num(&j[k], lo, hi, d);
        if v != d {
            job.insert(k.into(), n(v));
        }
    }
    job.insert("tailOn".into(), json!(j["tailOn"] == true));
    job.insert("ops".into(), Value::Array(clean_ops(&j["ops"])));
    let pick = |v: &Value, ok: &[&str], d: &str| v.as_str().filter(|x| ok.contains(x)).unwrap_or(d).to_string();
    let material = txt(raw, "material");
    let good = (1..=20).contains(&material.len()) && material.bytes().all(|c| c.is_ascii_lowercase());
    let profile: Vec<&str> = raw["profile"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|x| x.encode_utf16().count() < 80).take(2000).collect();
    let mut out = json!({
        "xMode": pick(&o["xMode"], &["radius", "dia", "g8", "g7"], "radius"),
        "xSign": if o["xSign"].as_f64() == Some(-1.0) { -1 } else { 1 },
        "spindle": pick(&o["spindle"], &["hand", "m8"], "auto"),
        "dir": pick(&o["dir"], &["M4"], "M3"),
    });
    if o["sync"] == true {
        out["sync"] = json!(true);
    }
    json!({
        "job": job,
        "out": out,
        "material": if good { material } else { "steel" },
        "watt": n(num(&raw["watt"], 10.0, 50000.0, 850.0)),
        "post": pick(&raw["post"], &["rear"], "front"),
        "axis": pick(&raw["axis"], &["bottom", "middle", "zero"], "bottom"),
        "profile": profile,
    })
}

/// Neue Bearbeitung, wie die ＋-Knöpfe sie anlegen: innen ausdrehen, Gewinde außen oder innen
pub fn new_op(kind: &str, tool: &str) -> Value {
    match kind {
        "bore" => json!({ "kind": "bore", "on": true, "tool": tool, "d": 16, "depth": 15, "cham": 0, "draw": false }),
        k => json!({ "kind": k, "on": true, "tool": tool, "d": if k == "threadIn" { 16 } else { 10 }, "pitch": 1.5, "z": 0, "width": 12, "play": 0.1 }),
    }
}
fn clean_new_op(x: &Value) -> Value {
    let base = new_op(txt(x, "kind"), &cut(txt(x, "tool"), 60));
    let f = |k: &str, lo: f64, hi: f64| n(num(&x[k], lo, hi, base[k].as_f64().unwrap_or(0.0)));
    let (kind, on, tool) = (&base["kind"], x["on"] == true, &base["tool"]);
    if kind == "bore" {
        return json!({ "kind": kind, "on": on, "tool": tool, "d": f("d", 0.0, 1000.0), "depth": f("depth", 0.0, 1000.0), "cham": f("cham", 0.0, 20.0), "draw": x["draw"] == true });
    }
    json!({ "kind": kind, "on": on, "tool": tool, "d": f("d", 0.5, 500.0), "pitch": f("pitch", 0.1, 10.0), "z": f("z", -3000.0, 0.0), "width": f("width", 0.1, 500.0), "play": f("play", 0.0, 1.0) })
}

/// feste Reihenfolge: Planen, Schruppen, Schlichten, Bohren, innen ausdrehen, Einstiche, Gewinde, zuletzt Abstechen
fn clean_ops(raw: &Value) -> Vec<Value> {
    let Some(list) = raw.as_array() else { return def_ops() };
    let ok: Vec<Value> = list
        .iter()
        .filter(|x| ["face", "rough", "finish", "drill", "groove", "part"].contains(&txt(x, "kind")) || MORE_OPS.contains(&txt(x, "kind")))
        .take(40)
        .map(|x| {
            if MORE_OPS.contains(&txt(x, "kind")) {
                return clean_new_op(x);
            }
            let part = x["kind"] == "part";
            json!({
                "kind": x["kind"], "on": x["on"] == true, "tool": cut(txt(x, "tool"), 60), "z": n(num(&x["z"], -3000.0, 0.0, -10.0)),
                "width": n(num(&x["width"], 0.1, 500.0, 2.0)), "d": n(num(&x["d"], 0.0, 1000.0, if part { 0.0 } else { 10.0 })), "depth": n(num(&x["depth"], 0.0, 1000.0, 10.0)),
            })
        })
        .collect();
    let one = |k: &str| ok.iter().find(|x| x["kind"] == k).cloned().or_else(|| def_ops().into_iter().find(|x| x["kind"] == k)).unwrap_or(Value::Null);
    let all = |k: &str| ok.iter().filter(|x| x["kind"] == k).cloned().collect::<Vec<Value>>();
    let grooves = all("groove");
    let mut out = vec![one("face"), one("rough"), one("finish"), one("drill")];
    out.extend(all("bore"));
    out.extend(if grooves.is_empty() { vec![one("groove")] } else { grooves });
    out.extend(all("thread"));
    out.extend(all("threadIn"));
    out.push(one("part"));
    out
}

/// Werkzeuge ab Werk
pub fn default_tools() -> Vec<Value> {
    vec![
        json!({ "id": "l1", "num": 1, "name": "CCMT 80 R0.4", "type": "turn", "hand": "R", "nose": 0.4, "kappa": 95, "eps": 80, "width": 0, "dia": 0, "ap": 0.5, "feed": 0.1, "vcPct": 100 }),
        json!({ "id": "l2", "num": 2, "name": "VCMT 35 R0.2", "type": "turn", "hand": "R", "nose": 0.2, "kappa": 93, "eps": 35, "width": 0, "dia": 0, "ap": 0.2, "feed": 0.05, "vcPct": 120 }),
        json!({ "id": "l3", "num": 3, "name": "MGMN 2 mm", "type": "groove", "hand": "N", "nose": 0, "kappa": 90, "eps": 0, "width": 2, "dia": 0, "ap": 0.8, "feed": 0.03, "vcPct": 40 }),
        json!({ "id": "l4", "num": 4, "name": "HSS 5 mm", "type": "drill", "hand": "N", "nose": 0, "kappa": 90, "eps": 0, "width": 0, "dia": 5, "ap": 2, "feed": 0.05, "vcPct": 25 }),
    ]
}

/// Neues Werkzeug für eine Bearbeitung, zu der noch keins in der Liste ist (ohne Kennung und Nummer)
pub fn new_tool(kind: &str) -> Option<Value> {
    let name = match kind {
        "bore" => "S08K-SCLCR06 · CCMT 060204",
        "thread" => "16ER AG60",
        "threadIn" => "SNR0010K11 · 11IR A60",
        _ => return None,
    };
    lathepresets::presets().as_array()?.iter().find(|p| p["name"] == name).map(|p| {
        let mut t = p["tool"].clone();
        t["name"] = json!(name);
        t
    })
}

/// Werkzeug-Liste aufräumen: nur bekannte Arten, jede Kennung einmal, sinnvolle Werte; nichts übrig -> die ab Werk
pub fn clean_tools(raw: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for x in raw.as_array().into_iter().flatten().take(200) {
        let kind = txt(x, "type");
        if !TOOL_KINDS.contains(&kind) {
            continue;
        }
        let id: String = txt(x, "id").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(40).collect();
        if id.is_empty() || out.iter().any(|y| y["id"] == id) {
            continue;
        }
        let name = match &x["name"] {
            Value::String(s) => cut(s, 60),
            Value::Null => String::new(),
            v => cut(&v.to_string(), 60),
        };
        let (groove, drill) = (kind == "groove", kind == "drill");
        if MORE_OPS.contains(&kind) {
            let no = n((num(&x["num"], 0.0, 999.0, out.len() as f64 + 1.0) + 0.5).floor());
            out.push(clean_new_tool(x, id, no, name));
            continue;
        }
        out.push(json!({
            "id": id, "num": n((num(&x["num"], 0.0, 999.0, out.len() as f64 + 1.0) + 0.5).floor()), "name": name, "type": kind,
            "hand": match txt(x, "hand") { "L" => "L", "N" => "N", _ => "R" },
            "nose": n(num(&x["nose"], 0.0, 10.0, 0.4)), "kappa": n(num(&x["kappa"], 30.0, 117.0, 95.0)), "eps": n(num(&x["eps"], 10.0, 120.0, 80.0)),
            "width": n(num(&x["width"], if groove { 0.3 } else { 0.0 }, 20.0, 2.0)), "dia": n(num(&x["dia"], if drill { 0.3 } else { 0.0 }, 100.0, 5.0)),
            "ap": n(num(&x["ap"], 0.01, 20.0, 0.5)), "feed": n(num(&x["feed"], 0.001, 2.0, 0.1)), "vcPct": n(num(&x["vcPct"], 1.0, 500.0, 100.0)),
        }));
    }
    if out.is_empty() {
        default_tools()
    } else {
        out
    }
}

/// Bohrstange und Gewindestahl: dia = kleinste Bohrung, reach = nutzbare Länge, width = Abstand der Spitze zur Seite der
/// Platte, pMin/pMax = Steigungen. Richtung und Winkel eines Gewindestahls stehen fest (60°, neutral)
fn clean_new_tool(x: &Value, id: String, no: Value, name: String) -> Value {
    let kind = txt(x, "type");
    let base = new_tool(kind).unwrap_or(Value::Null);
    let f = |k: &str, lo: f64, hi: f64| n(num(&x[k], lo, hi, base[k].as_f64().unwrap_or(lo)));
    let bore = kind == "bore";
    let mut t = json!({
        "id": id, "num": no, "name": name, "type": kind, "hand": if bore { "R" } else { "N" },
        "nose": f("nose", 0.0, if bore { 10.0 } else { 1.0 }), "kappa": if bore { f("kappa", 90.0, 117.0) } else { json!(90) }, "eps": if bore { f("eps", 10.0, 90.0) } else { json!(60) },
        "width": if bore { json!(0) } else { f("width", 0.3, 20.0) }, "dia": if kind == "thread" { json!(0) } else { f("dia", 1.0, 300.0) },
        "ap": f("ap", 0.01, 20.0), "feed": f("feed", 0.001, 2.0), "vcPct": f("vcPct", 1.0, 500.0),
    });
    if kind != "thread" {
        t["reach"] = f("reach", 1.0, 1000.0);
    }
    if !bore {
        t["pMin"] = f("pMin", 0.0, 20.0);
        t["pMax"] = f("pMax", 0.0, 20.0);
    }
    t
}

/// Sicherung einlesen: hinzufügen überspringt gleiche, ersetzen tauscht alles. { n: übernommen, tools: neue Liste (null = nichts) }
pub fn import(data: &Value, have: &[Value], replace: bool) -> Value {
    let list: Vec<Value> = data["tools"].as_array().into_iter().flatten().filter(|x| TOOL_KINDS.contains(&txt(x, "type"))).cloned().collect();
    if list.is_empty() {
        return json!({ "n": 0, "tools": null });
    }
    let with_id = |x: &Value, id: String| {
        let mut x = x.clone();
        x["id"] = json!(id);
        x
    };
    let inc = clean_tools(&Value::Array(list.iter().enumerate().map(|(i, x)| with_id(x, format!("i{i}"))).collect()));
    if replace {
        let tools: Vec<Value> = inc.iter().enumerate().map(|(i, x)| with_id(x, format!("l{}", i + 1))).collect();
        return json!({ "n": tools.len(), "tools": tools });
    }
    // gleich = alles gleich außer Kennung und Nummer
    let key = |x: &Value| {
        let m: std::collections::BTreeMap<&String, String> = x.as_object().into_iter().flatten().filter(|(k, _)| *k != "id" && *k != "num").map(|(k, v)| (k, v.to_string())).collect();
        format!("{m:?}")
    };
    let mut seen: HashSet<String> = have.iter().map(key).collect();
    let mut out = have.to_vec();
    let mut added = 0;
    for x in &inc {
        if !seen.insert(key(x)) {
            continue;
        }
        let mut k = 1;
        while out.iter().any(|y| y["id"] == format!("l{k}")) {
            k += 1;
        }
        out.push(with_id(x, format!("l{k}")));
        added += 1;
    }
    json!({ "n": added, "tools": if added > 0 { json!(out) } else { Value::Null } })
}

/// Kontur in mm: rechtes Ende bei z = 0, Drehmitte bei r = 0. Formen: die übernommenen, sonst alles in der Zeichnung
pub fn profile(all: &[Value], s: &Value) -> Vec<Vec<(f64, f64)>> {
    let usable: Vec<&Value> = all.iter().filter(|x| !shapes_truthy(&x["keepOut"]) && x["type"] != "image").collect();
    let ids: Vec<&str> = s["profile"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let own: Vec<&Value> = usable.iter().copied().filter(|x| x["id"].as_str().is_some_and(|i| ids.contains(&i))).collect();
    let mut lines: Vec<Vec<(f64, f64)>> = Vec::new();
    for sh in if own.is_empty() { usable } else { own } {
        for p in shapes::shape_to_paths(sh) {
            let mut pts: Vec<(f64, f64)> = p.pts.iter().map(|q| (q.x / PX, q.y / PX)).collect();
            if p.closed && pts.len() > 2 {
                pts.push(pts[0]);
            }
            if pts.len() > 1 {
                lines.push(pts);
            }
        }
    }
    let (mut x1, mut y0, mut y1) = (f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for (x, y) in lines.iter().flatten() {
        x1 = x1.max(*x);
        y0 = y0.min(*y);
        y1 = y1.max(*y);
    }
    let axis = match txt(s, "axis") {
        "middle" => (y0 + y1) / 2.0,
        "zero" => 0.0,
        _ => y0,
    };
    lines.iter().map(|l| l.iter().map(|(x, y)| (x - x1, (y - axis).max(0.0))).collect()).collect()
}
fn shapes_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// Zahl oder Text wie Number() im Fenster (Werkzeuge kommen auch ungeprüft aus dem Werkzeug-Fenster)
fn js_num(v: &Value) -> f64 {
    match v {
        Value::Number(x) => x.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => s.trim().parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}
/// Ein Werkzeug so, wie lathe.rs es liest (Winkel der Schneide und ihre Winkelfunktionen fertig gerechnet)
pub fn tool(t: &Value) -> Value {
    let f = |k: &str| js_num(&t[k]);
    let (_, _, a_l, a_r) = lathe::tool_shape(txt(t, "type"), txt(t, "hand"), f("nose"), f("kappa"), f("eps"), f("width"), f("dia"));
    let trig = |deg: f64| {
        let a = deg * std::f64::consts::PI / 180.0;
        jsmath::with_window(|| [jsmath::sin(a), jsmath::cos(a), jsmath::tan(a)])
    };
    let mut out = json!({
        "id": t["id"], "num": t["num"], "name": t["name"], "type": t["type"], "hand": t["hand"], "nose": t["nose"], "width": t["width"], "dia": t["dia"],
        "ap": t["ap"], "feed": t["feed"], "vcPct": t["vcPct"], "aL": a_l, "aR": a_r, "trigL": trig(a_l), "trigR": trig(a_r),
    });
    for k in ["reach", "pMin", "pMax"] {
        if t[k].is_number() {
            out[k] = t[k].clone();
        }
    }
    out
}

/// Der Auftrag für lathe.rs. s = Einstellungen, tools = Werkzeuge (Namen schon ohne Umlaute), texts = Kommentare;
/// die Kontur kommt aus shapes oder fertig als profile
pub fn job(a: &Value) -> Value {
    let s = &a["s"];
    let prof = match a["shapes"].as_array() {
        Some(list) => json!(profile(list, s).iter().map(|l| l.iter().map(|(z, r)| json!({ "z": z, "r": r })).collect::<Vec<_>>()).collect::<Vec<_>>()),
        None => a["profile"].clone(),
    };
    json!({
        "version": JOB_VERSION, "job": s["job"], "profile": prof, "out": s["out"],
        "tools": a["tools"].as_array().into_iter().flatten().map(tool).collect::<Vec<_>>(), "texts": a["texts"],
    })
}

pub fn run(a: &Value) -> Result<Value, String> {
    let list = |k: &str| a[k].as_array().cloned().unwrap_or_default();
    Ok(match txt(a, "op") {
        "clean" => clean(&a["raw"]),
        "tools" => json!(clean_tools(&a["raw"])),
        "import" => import(&a["data"], &list("have"), a["replace"] == true),
        "tool" => tool(&a["tool"]),
        "job" => job(a),
        op => return Err(format!("lathe_set: {op}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreign_settings_are_cleaned() {
        let d = clean(&Value::Null);
        assert_eq!(d["job"]["stockD"], 30);
        assert_eq!(d["job"]["ops"].as_array().unwrap().len(), 6);
        assert_eq!(d["out"], json!({ "xMode": "radius", "xSign": 1, "spindle": "auto", "dir": "M3" }));
        let c = clean(&json!({
            "job": { "stockD": 99999, "vc": "90", "tailOn": 1, "ops": [{ "kind": "part", "on": true, "tool": 7 }, { "kind": "groove", "z": 5, "width": 3 }, { "kind": "groove" }, { "kind": "weld" }] },
            "out": { "xMode": "x", "xSign": -1, "spindle": "m8", "dir": "M4" }, "material": "<b>", "watt": 5, "axis": "zero", "profile": ["a", 5, "x".repeat(80)],
        }));
        assert_eq!(c["job"]["stockD"], 1000);
        assert_eq!(c["job"]["vc"], 90);
        assert_eq!(c["job"]["tailOn"], false);
        assert_eq!(c["material"], "steel");
        assert_eq!(c["watt"], 10);
        assert_eq!(c["profile"], json!(["a"]));
        assert_eq!(c["out"], json!({ "xMode": "radius", "xSign": -1, "spindle": "m8", "dir": "M4" }));
        let kinds: Vec<&str> = c["job"]["ops"].as_array().unwrap().iter().map(|x| txt(x, "kind")).collect();
        assert_eq!(kinds, ["face", "rough", "finish", "drill", "groove", "groove", "part"]);
        assert_eq!(c["job"]["ops"][4]["z"], 0);
        assert_eq!(c["job"]["ops"][6], json!({ "kind": "part", "on": true, "tool": "", "z": -10, "width": 2, "d": 0, "depth": 10 }));
        // noch einmal aufräumen ändert nichts mehr (die Bearbeitungen ab Werk bekommen einmal alle Felder)
        assert_eq!(clean(&clean(&c)), clean(&c));
    }

    /// Innen ausdrehen und Gewinde: eigene Felder, feste Reihenfolge. Ohne sie steht im Projekt dasselbe wie früher
    #[test]
    fn boring_and_threads_are_cleaned() {
        let mut s = clean(&Value::Null);
        assert!(["holeD", "holeL", "threadFeed"].iter().all(|k| s["job"].get(k).is_none()) && s["out"].get("sync").is_none());
        for k in ["bore", "thread", "threadIn"] {
            s["job"]["ops"].as_array_mut().unwrap().insert(0, new_op(k, "l9"));
        }
        s["job"]["holeD"] = json!(12);
        s["job"]["threadFeed"] = json!(lathe::THREAD_FEED);
        s["out"]["sync"] = json!(true);
        let c = clean(&s);
        let kinds: Vec<&str> = c["job"]["ops"].as_array().unwrap().iter().map(|x| txt(x, "kind")).collect();
        assert_eq!(kinds, ["face", "rough", "finish", "drill", "bore", "groove", "thread", "threadIn", "part"]);
        assert_eq!(c["job"]["ops"][4], new_op("bore", "l9"));
        assert_eq!(c["job"]["ops"][7], new_op("threadIn", "l9"));
        assert_eq!((&c["job"]["holeD"], c["job"].get("threadFeed"), &c["out"]["sync"]), (&json!(12), None, &json!(true)));
        assert_eq!(clean(&c), c);
        // fremde Werte
        let c = clean(&json!({ "job": { "holeD": -4, "ops": [{ "kind": "thread", "on": true, "pitch": 99, "d": -3, "z": 5, "play": "x", "evil": 1 }] } }));
        assert_eq!(c["job"]["ops"][5], json!({ "kind": "thread", "on": true, "tool": "", "d": 0.5, "pitch": 10, "z": 0, "width": 12, "play": 0.1 }));
        assert!(c["job"].get("holeD").is_none());
    }

    /// Jedes Werkzeug zum Übernehmen übersteht das Aufräumen mit genau seinen Werten
    #[test]
    fn boring_bars_and_threading_tools_keep_their_values() {
        let list: Vec<Value> = lathepresets::presets().as_array().unwrap().iter().enumerate().map(|(i, p)| {
            let mut t = p["tool"].clone();
            t["name"] = p["name"].clone();
            t["id"] = json!(format!("l{}", i + 1));
            t
        }).collect();
        let c = clean_tools(&json!(list));
        assert_eq!(c.len(), list.len());
        for (a, b) in list.iter().zip(&c).filter(|(a, _)| MORE_OPS.contains(&txt(a, "type"))) {
            for k in ["type", "hand", "name"] {
                assert_eq!(a[k], b[k]);
            }
            for k in ["nose", "kappa", "eps", "width", "dia", "reach", "pMin", "pMax", "ap", "feed", "vcPct"] {
                assert_eq!(a[k].as_f64(), b[k].as_f64(), "{} {k}", a["name"]);
            }
        }
        assert_eq!(clean_tools(&json!(c)), c);
        for k in MORE_OPS {
            assert_eq!(new_tool(k).unwrap()["type"], k);
        }
        assert!(new_tool("turn").is_none());
    }

    #[test]
    fn tools_are_cleaned_and_imported() {
        assert_eq!(clean_tools(&Value::Null), default_tools());
        assert_eq!(clean_tools(&json!(default_tools())).len(), 4);
        let t = clean_tools(&json!([{ "id": "a<b>", "type": "turn", "name": "x", "nose": -1 }, { "id": "ab", "type": "turn" }, { "id": "", "type": "turn" }, { "id": "g", "type": "groove", "width": 0 }, { "id": "z", "type": "laser" }]));
        assert_eq!(t.len(), 2);
        assert_eq!((&t[0]["id"], &t[0]["nose"], &t[1]["width"], &t[1]["num"]), (&json!("ab"), &json!(0), &json!(0.3), &json!(2)));
        let have = clean_tools(&json!(default_tools()));
        assert_eq!(import(&json!({ "tools": have }), &have, false)["n"], 0);
        let mut other = have[0].clone();
        other["ap"] = json!(0.7);
        let r = import(&json!({ "tools": [have[1], other, other] }), &have, false);
        assert_eq!(r["n"], 1);
        assert_eq!(r["tools"][4]["id"], "l5");
        assert_eq!(import(&json!({ "tools": [other] }), &have, true)["tools"][0]["id"], "l1");
        assert_eq!(import(&json!({ "tools": [5] }), &have, true), json!({ "n": 0, "tools": null }));
    }

    #[test]
    fn contour_right_end_is_zero() {
        let sh = [
            json!({ "id": "a", "type": "polyline", "points": [{ "x": 0, "y": 10 }, { "x": 100, "y": 10 }, { "x": 100, "y": 30 }] }),
            json!({ "id": "z", "type": "line", "x": 0, "y": 0, "w": 500, "h": 0, "keepOut": true }),
            json!({ "id": "p", "type": "image" }),
            json!({ "id": "b", "type": "line", "x": 0, "y": 0, "w": 200, "h": 0 }),
        ];
        let s = json!({ "axis": "bottom", "profile": ["a"] });
        assert_eq!(profile(&sh, &s), vec![vec![(-50.0, 0.0), (0.0, 0.0), (0.0, 10.0)]]);
        assert_eq!(profile(&sh, &json!({ "axis": "zero", "profile": ["gone"] }))[1], vec![(-100.0, 0.0), (0.0, 0.0)]);
        assert_eq!(profile(&sh, &json!({ "axis": "middle", "profile": ["a"] }))[0][2], (0.0, 5.0));
        assert!(profile(&[], &s).is_empty());
    }
}
