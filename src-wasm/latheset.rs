//! DREHBANK: Einstellungen und Werkzeuge aufräumen (gespeicherte oder fremde Projekte), Werkzeug-Bibliothek einlesen,
//! die Kontur aus der Zeichnung und der Auftrag für lathe.rs – früher in src/lathe/latheJob.ts und latheRust.ts.
//! Die Zeichnung ist die halbe Kontur von der Seite: waagerecht = Drehachse, rechts = Planfläche (Z0), links = Futter.
use crate::{jsmath, lathe, shapes};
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

/// Gespeichertes oder fremdes Projekt: nur bekannte Felder, nur sinnvolle Werte
pub fn clean(raw: &Value) -> Value {
    let (j, o) = (&raw["job"], &raw["out"]);
    let mut job = Map::new();
    for (k, d, lo, hi) in LIMITS {
        job.insert(k.into(), n(num(&j[k], lo, hi, d)));
    }
    job.insert("tailOn".into(), json!(j["tailOn"] == true));
    job.insert("ops".into(), Value::Array(clean_ops(&j["ops"])));
    let pick = |v: &Value, ok: &[&str], d: &str| v.as_str().filter(|x| ok.contains(x)).unwrap_or(d).to_string();
    let material = txt(raw, "material");
    let good = (1..=20).contains(&material.len()) && material.bytes().all(|c| c.is_ascii_lowercase());
    let profile: Vec<&str> = raw["profile"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|x| x.encode_utf16().count() < 80).take(2000).collect();
    json!({
        "job": job,
        "out": {
            "xMode": pick(&o["xMode"], &["radius", "dia", "g8", "g7"], "radius"),
            "xSign": if o["xSign"].as_f64() == Some(-1.0) { -1 } else { 1 },
            "spindle": pick(&o["spindle"], &["hand", "m8"], "auto"),
            "dir": pick(&o["dir"], &["M4"], "M3"),
        },
        "material": if good { material } else { "steel" },
        "watt": n(num(&raw["watt"], 10.0, 50000.0, 850.0)),
        "post": pick(&raw["post"], &["rear"], "front"),
        "axis": pick(&raw["axis"], &["bottom", "middle", "zero"], "bottom"),
        "profile": profile,
    })
}

/// feste Reihenfolge: Planen, Schruppen, Schlichten, Bohren, Einstiche, zuletzt Abstechen
fn clean_ops(raw: &Value) -> Vec<Value> {
    let Some(list) = raw.as_array() else { return def_ops() };
    let ok: Vec<Value> = list
        .iter()
        .filter(|x| ["face", "rough", "finish", "drill", "groove", "part"].contains(&txt(x, "kind")))
        .take(40)
        .map(|x| {
            let part = x["kind"] == "part";
            json!({
                "kind": x["kind"], "on": x["on"] == true, "tool": cut(txt(x, "tool"), 60), "z": n(num(&x["z"], -3000.0, 0.0, -10.0)),
                "width": n(num(&x["width"], 0.1, 500.0, 2.0)), "d": n(num(&x["d"], 0.0, 1000.0, if part { 0.0 } else { 10.0 })), "depth": n(num(&x["depth"], 0.0, 1000.0, 10.0)),
            })
        })
        .collect();
    let one = |k: &str| ok.iter().find(|x| x["kind"] == k).cloned().or_else(|| def_ops().into_iter().find(|x| x["kind"] == k)).unwrap_or(Value::Null);
    let grooves: Vec<Value> = ok.iter().filter(|x| x["kind"] == "groove").cloned().collect();
    let mut out = vec![one("face"), one("rough"), one("finish"), one("drill")];
    out.extend(if grooves.is_empty() { vec![one("groove")] } else { grooves });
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

/// Werkzeug-Liste aufräumen: nur bekannte Arten, jede Kennung einmal, sinnvolle Werte; nichts übrig -> die ab Werk
pub fn clean_tools(raw: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for x in raw.as_array().into_iter().flatten().take(200) {
        let kind = txt(x, "type");
        if !["turn", "groove", "drill"].contains(&kind) {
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

/// Sicherung einlesen: hinzufügen überspringt gleiche, ersetzen tauscht alles. { n: übernommen, tools: neue Liste (null = nichts) }
pub fn import(data: &Value, have: &[Value], replace: bool) -> Value {
    let list: Vec<Value> = data["tools"].as_array().into_iter().flatten().filter(|x| ["turn", "groove", "drill"].contains(&txt(x, "type"))).cloned().collect();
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
    json!({
        "id": t["id"], "num": t["num"], "name": t["name"], "type": t["type"], "hand": t["hand"], "nose": t["nose"], "width": t["width"], "dia": t["dia"],
        "ap": t["ap"], "feed": t["feed"], "vcPct": t["vcPct"], "aL": a_l, "aR": a_r, "trigL": trig(a_l), "trigR": trig(a_r),
    })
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
