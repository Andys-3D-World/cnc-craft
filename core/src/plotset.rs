//! PLOTTER – settings and their cleaning, the pen of a shape, the job for plotter.rs and when the send button is on
//! (formerly src/plotterCore.ts). The window only stores the settings and shows the texts.
use crate::shapes;
use serde_json::{json, Map, Value};

/// world coordinates: 2 per mm
const PX: f64 = 2.0;
/// same number as JOB_VERSION in plotter.rs – change both when the job changes
const JOB_VERSION: u32 = 1;
const BAUDS: [u64; 5] = [9600, 19200, 38400, 57600, 115200];

enum Kind {
    /// allowed words, the first one is the default
    Word(&'static [&'static str]),
    Num(f64, f64, f64),
    Flag(bool),
    /// free text (G-code commands of the user)
    Text,
}
use Kind::*;

/// Every setting: name, kind and default. Order as in the job the window sends.
/// speed: mm/s pen/knife down, 0 = the plotter's own setting (HPGL); travelSpeed: mm/s pen up in G-code, 0 = G0;
/// knifeOffset: typical for a 45° drag knife, 0 when the plotter does it itself;
/// turn: cutting plotter + HPGL (roll cutter): lay the drawing on the foil as on the screen (plotter.rs `turn`)
const SETTINGS: [(&str, Kind); 20] = [
    ("kind", Word(&["cut", "pen"])),
    ("format", Word(&["hpgl", "gcode"])),
    ("speed", Num(0.0, 0.0, 2000.0)),
    ("travelSpeed", Num(0.0, 0.0, 2000.0)),
    ("knifeOffset", Num(0.25, 0.0, 5.0)),
    ("overcut", Num(1.0, 0.0, 20.0)),
    ("swivelAngle", Num(30.0, 0.0, 180.0)),
    ("innerFirst", Flag(true)),
    ("optimize", Flag(true)),
    ("join", Flag(true)),
    ("mirror", Flag(false)),
    ("swapXy", Flag(false)),
    ("toOrigin", Flag(true)),
    ("turn", Flag(true)),
    ("penMode", Word(&["z", "cmd"])),
    ("zUp", Num(5.0, -200.0, 200.0)),
    ("zDown", Num(0.0, -200.0, 200.0)),
    ("zFeed", Num(300.0, 1.0, 20000.0)),
    ("upCmd", Text),
    ("downCmd", Text),
];

fn num(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        json!(x as i64)
    } else {
        json!(x)
    }
}
/// first 200 characters (counted like the window does, in UTF-16)
fn cut(s: &str, max: usize) -> String {
    String::from_utf16_lossy(&s.encode_utf16().take(max).collect::<Vec<_>>())
}
/// leading number of a text, like parseFloat
fn parse_float(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let mut end = 0;
    for i in (1..=s.len()).filter(|i| s.is_char_boundary(*i)) {
        let t = &s[..i];
        if t.parse::<f64>().is_ok_and(f64::is_finite) && !t.ends_with(|c: char| c.is_alphabetic()) {
            end = i;
        }
    }
    s[..end].parse().ok()
}

/// stored or foreign settings: only known fields, only sensible values
pub fn clean(raw: &Value) -> Value {
    let mut out = Map::new();
    for (k, kind) in SETTINGS.iter().chain([("dwell", Num(0.0, 0.0, 10.0))].iter()) {
        let v = &raw[*k];
        let x = match kind {
            Word(ok) => json!(v.as_str().filter(|s| ok.contains(s)).unwrap_or(ok[0])),
            Num(d, lo, hi) => num(v.as_f64().or_else(|| v.as_str().and_then(parse_float)).map_or(*d, |x| x.clamp(*lo, *hi))),
            Flag(d) => json!(v.as_bool().unwrap_or(*d)),
            Text => json!(cut(v.as_str().unwrap_or(""), 200)),
        };
        out.insert((*k).into(), x);
    }
    Value::Object(out)
}

/// pen of a shape (1–8); pen plotters only
pub fn pen_of(s: &Value) -> u32 {
    let x = match &s["plotPen"] {
        Value::Number(n) => n.as_f64().unwrap_or(1.0),
        Value::String(t) => t.trim().parse().unwrap_or(1.0),
        Value::Bool(true) => 1.0,
        _ => 1.0,
    };
    let n = (x + 0.5).floor();
    if (1.0..=8.0).contains(&n) {
        n as u32
    } else {
        1
    }
}
fn on(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// the job for plotter.rs; images = how many picture shapes were left out (a plotter only draws lines)
pub fn job(a: &Value) -> Value {
    let s = &a["s"];
    let mut images = 0;
    let mut paths = Vec::new();
    for sh in a["shapes"].as_array().into_iter().flatten() {
        // keep-out zones are never cut; noMill = sketch of a 3D body
        if sh.is_null() || on(&sh["keepOut"]) || on(&sh["noMill"]) {
            continue;
        }
        if sh["type"] == "image" {
            images += 1;
            continue;
        }
        // fold lines (folding box): a cutting plotter would cut them through – a pen plotter may draw them
        if on(&sh["foldLine"]) && s["kind"] == "cut" {
            continue;
        }
        for p in shapes::shape_to_paths(sh) {
            if p.pts.len() >= 2 {
                let pts: Vec<Value> = p.pts.iter().map(|q| json!([num(q.x / PX), num(q.y / PX)])).collect();
                paths.push(json!({ "pts": pts, "closed": p.closed, "pen": pen_of(sh) }));
            }
        }
    }
    json!({ "job": { "version": JOB_VERSION, "paths": paths, "settings": s, "bed": a["bed"], "texts": a["texts"] }, "images": images })
}

/// port, baud and flow control for sending; XON/XOFF by default (a plotter that never sends XOFF works the same as „none“)
pub fn clean_send(raw: &Value) -> Value {
    let baud = raw["baud"].as_u64().or_else(|| raw["baud"].as_str().and_then(|s| s.trim().parse().ok())).filter(|b| BAUDS.contains(b)).unwrap_or(BAUDS[0]);
    let flow = raw["flow"].as_str().filter(|f| ["hardware", "none"].contains(f)).unwrap_or("software");
    json!({ "port": cut(raw["port"].as_str().unwrap_or(""), 300), "baud": baud, "flow": flow })
}

/// Why the send button is off (translation key), or null = may send. Only HPGL to a cutting plotter.
pub fn send_block(o: &Value) -> Value {
    if o["inApp"] != true {
        json!("plt.onlyApp")
    } else if o["sending"] == true {
        json!("plt.send.busy")
    } else if o["format"] != "hpgl" {
        json!("plt.send.onlyHpgl")
    } else if !on(&o["port"]) {
        json!("plt.send.noPort")
    } else {
        Value::Null
    }
}

pub fn run(a: &Value) -> Result<Value, String> {
    Ok(match a["op"].as_str().unwrap_or("") {
        "clean" => clean(&a["raw"]),
        "send" => clean_send(&a["raw"]),
        "job" => job(a),
        "pen" => json!(pen_of(&a["shape"])),
        "block" => json!({ "why": send_block(&a["o"]) }),
        op => return Err(format!("plotter_set: {op}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shapes() -> Value {
        json!([
            { "id": "a", "type": "rect", "x": 20, "y": 20, "w": 80, "h": 60 },
            { "id": "b", "type": "rect", "x": 40, "y": 40, "w": 20, "h": 20, "plotPen": 2 },
            { "id": "c", "type": "line", "x": 120, "y": 20, "w": 40, "h": 0 },
            { "id": "d", "type": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "keepOut": true },
            { "id": "e", "type": "image", "x": 0, "y": 0, "w": 10, "h": 10 },
            { "id": "f", "type": "line", "x": 0, "y": 0, "w": 10, "h": 0, "foldLine": true },
        ])
    }

    /// The job for a few shapes is pinned in tests/fixtures/plotter-job.json; plotter.rs (window_job_fixture_gives_hpgl)
    /// reads the same file and checks the HPGL made from it
    #[test]
    fn job_matches_the_fixture() {
        let s = clean(&json!({ "knifeOffset": 0, "overcut": 0, "toOrigin": false, "turn": false }));
        let r = job(&json!({ "shapes": shapes(), "s": s, "bed": [600, 1000], "texts": { "header": "H", "pen": "P {n}", "end": "E" } }));
        assert_eq!(r["images"], 1);
        assert_eq!(r["job"]["paths"][2], json!({ "pts": [[60, 10], [80, 10]], "closed": false, "pen": 1 }));
        assert_eq!(r["job"]["paths"][1]["pen"], 2);
        let want: Value = serde_json::from_str(include_str!("../../tests/fixtures/plotter-job.json")).unwrap();
        assert_eq!(r["job"], want);
        // a pen plotter keeps fold lines
        let pen = job(&json!({ "shapes": shapes(), "s": clean(&json!({ "kind": "pen" })) }));
        assert_eq!(pen["job"]["paths"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn settings_are_cleaned() {
        let s = clean(&json!({ "kind": "laser", "format": "x", "speed": -5, "knifeOffset": "0.3 mm", "overcut": 99, "penMode": "?", "upCmd": 7, "mirror": "yes" }));
        assert_eq!((&s["kind"], &s["format"], &s["speed"], &s["overcut"], &s["penMode"], &s["upCmd"], &s["mirror"]), (&json!("cut"), &json!("hpgl"), &json!(0), &json!(20), &json!("z"), &json!(""), &json!(false)));
        assert_eq!(s["knifeOffset"], 0.3);
        assert_eq!(clean(&Value::Null)["zFeed"], 300);
        for (pen, want) in [(json!(3), 3), (json!(99), 1), (Value::Null, 1), (json!("2"), 2), (json!(0), 1)] {
            assert_eq!(pen_of(&json!({ "plotPen": pen })), want);
        }
    }

    #[test]
    fn sending_only_when_allowed() {
        assert_eq!(clean_send(&Value::Null), json!({ "port": "", "baud": 9600, "flow": "software" }));
        let p = json!({ "port": "/dev/cu.usbserial-1", "baud": 38400, "flow": "hardware" });
        assert_eq!(clean_send(&p), p);
        assert_eq!(clean_send(&json!({ "baud": 12345, "flow": "x", "port": 5 })), json!({ "port": "", "baud": 9600, "flow": "software" }));
        let ok = json!({ "inApp": true, "sending": false, "format": "hpgl", "port": "/dev/cu.x" });
        assert_eq!(send_block(&ok), Value::Null);
        for (k, v, want) in [("inApp", json!(false), "plt.onlyApp"), ("sending", json!(true), "plt.send.busy"), ("format", json!("gcode"), "plt.send.onlyHpgl"), ("port", json!(""), "plt.send.noPort")] {
            assert_eq!(send_block(&with(&ok, k, v)), want);
        }
    }
    fn with(o: &Value, k: &str, v: Value) -> Value {
        let mut o = o.clone();
        o[k] = v;
        o
    }
}
