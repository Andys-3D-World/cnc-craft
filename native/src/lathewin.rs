//! DREHEN im Probestück – wie das Dreh-Fenster der App (Ablauf src-ui/lathh.rs, Fenster src-ui/lathew.rs) und der
//! Drehbank-Bereich rechts (lathe_panel_init in src-ui/panelsw.rs).
//!
//! Rohteil, Spindel, Maschine, Aufmaße, Bearbeitungen und Werkzeuge einstellen; der Plan (Bahnen, Kontur, Rohteil,
//! Laufzeit, Meldungen) kommt aus lathe.rs (unverändert eingebunden), der Materialabtrag bis zur Fahrt n aus
//! lathe.rs material_state. „Als Auftrag laden“ legt das Programm nur als Job bereit (run.rs) – gestartet wird hier nichts;
//! „Speichern“ schreibt es in eine Datei. Das Programm selbst macht gcodeother.rs (dieselbe Datei wie „G-Code speichern“).
//! Einstellungen und Werkzeuge landen in der Datei des Probestücks (natstore.rs), nie in der der App.
//! Bild 2D oder 3D (lathe3d.rs, gemerkt unter cnc_craft_lathe_3d wie in der App).
//! Nicht da: „Nullpunkt setzen“ (schickt einen Befehl an die Maschine).
use crate::gcode::js_roundtrip;
use crate::jobtext::{ascii, fill, js_number, js_string};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::settings::Settings;
use crate::texts::{plain, Texts};
use crate::{gcodeother, lathe, latheset, theme, App};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, RichText, Stroke};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const KEY: &str = "cnc_craft_lathe";
pub const KEY_TOOLS: &str = "cnc_craft_lathe_tools";
/// vorsichtige Schnittgeschwindigkeiten (m/min) für Wendeplatten auf kleinen Drehbänken: Kennung, vc, kc (wie lathh.rs)
pub const MATERIALS: [(&str, f64, f64); 5] = [("alu", 150.0, 800.0), ("brass", 120.0, 900.0), ("steel", 90.0, 2000.0), ("stainless", 60.0, 2400.0), ("plastic", 150.0, 300.0)];
/// Zahlenfelder des Formulars: Kennung, Text, Einheit, Hinweis
const FORM: [(&str, &str, &str, &str); 17] = [
    ("stockD", "lathe.stockD", "mm", ""),
    ("stickOut", "lathe.stickOut", "mm", "lathe.stickOutTip"),
    ("faceAllow", "lathe.faceAllow", "mm", "lathe.faceAllowTip"),
    ("margin", "lathe.margin", "mm", "lathe.marginTip"),
    ("tailD", "lathe.tailD", "mm", ""),
    ("tailZ", "lathe.tailZ", "mm", "lathe.tailZTip"),
    ("vc", "lathe.vc", "m/min", "lathe.vcTip"),
    ("maxRpm", "lathe.maxRpm", "1/min", "lathe.maxRpmTip"),
    ("watt", "lathe.watt", "W", "lathe.wattTip"),
    ("safeX", "lathe.safeX", "mm", ""),
    ("safeZ", "lathe.safeZ", "mm", ""),
    ("clear", "lathe.clear", "mm", ""),
    ("allowX", "lathe.allowX", "mm", ""),
    ("allowZ", "lathe.allowZ", "mm", ""),
    ("holeD", "lathe.holeD", "mm", "lathe.holeDTip"),
    ("holeL", "lathe.holeL", "mm", "lathe.holeLTip"),
    ("threadFeed", "lathe.threadFeed", "mm/min", "lathe.threadFeedTip"),
];
/// nach einer Eingabe so lange warten, bis neu gerechnet wird (wie later() im Fenster)
const LATER: Duration = Duration::from_millis(200);

/// Grenzen der Zahlenfelder (lim in lathh.rs)
pub fn lim(k: &str) -> Option<(f64, f64)> {
    Some(match k {
        "stockD" => (1.0, 1000.0),
        "stickOut" => (1.0, 3000.0),
        "faceAllow" => (0.0, 20.0),
        "margin" => (0.5, 50.0),
        "tailD" => (0.0, 500.0),
        "tailZ" => (-3000.0, 200.0),
        "vc" => (1.0, 1000.0),
        "maxRpm" => (10.0, 10000.0),
        "safeX" => (1.0, 100.0),
        "safeZ" => (1.0, 200.0),
        "clear" => (0.1, 5.0),
        "allowX" => (0.0, 3.0),
        "allowZ" => (0.0, 3.0),
        _ => return latheset::limit(k).map(|l| (l.1, l.2)),
    })
}
/// welche Werkzeug-Art eine Bearbeitung braucht
fn want(kind: &str) -> &'static str {
    match kind {
        "face" | "rough" | "finish" => "turn",
        "drill" => "drill",
        "groove" | "part" => "groove",
        "bore" => "bore",
        "thread" => "thread",
        "threadIn" => "threadIn",
        _ => "",
    }
}
/// Platz einer Bearbeitung in der Liste (wie clean_ops in latheset.rs)
fn rank(kind: &str) -> usize {
    ["face", "rough", "finish", "drill", "bore", "groove", "thread", "threadIn", "part"].iter().position(|k| *k == kind).unwrap_or(5)
}
fn is_thread(kind: &str) -> bool {
    kind == "thread" || kind == "threadIn"
}
/// Gewindegrößen zur Auswahl: Kennung „10x1.5“ und Name. Die gröbste Steigung ist das Regelgewinde, sie steht nicht dabei
fn thread_sizes() -> Vec<(String, String)> {
    let mut out = vec![];
    for (d, pitches) in latheset::METRIC {
        for (i, p) in pitches.iter().enumerate() {
            let (d, p) = (js_num(d), js_num(*p));
            out.push((format!("{d}x{p}"), if i == 0 { format!("M{d}") } else { format!("M{d} × {p}") }));
        }
    }
    out
}
/// Zahl wie in JavaScript gespeichert (30 statt 30.0)
fn jv(x: f64) -> Value {
    js_roundtrip(json!(x))
}
fn n(v: &Value, k: &str) -> f64 {
    js_number(v.get(k))
}
fn s_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
/// `parseFloat(s)` in JavaScript: längster Zahl-Anfang (nur Ziffern, Punkt, Vorzeichen, Exponent, „Infinity“)
pub fn parse_float(s: &str) -> f64 {
    let t = s.trim_start();
    let (sign, rest) = match t.as_bytes().first() {
        Some(b'-') => (-1.0, &t[1..]),
        Some(b'+') => (1.0, &t[1..]),
        _ => (1.0, t),
    };
    if rest.starts_with("Infinity") {
        return sign * f64::INFINITY;
    }
    let mut best = f64::NAN;
    for i in 1..=rest.len() {
        let p = &rest[..i];
        if !p.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-')) {
            break;
        }
        if p.ends_with(['e', 'E', '+', '-']) {
            continue;
        }
        if let Ok(v) = p.parse::<f64>() {
            best = sign * v;
        }
    }
    best
}

/// Wohin ein Zahlenfeld einer Zeile schreibt
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// Bearbeitung i, Schlüssel
    Op(usize, &'static str),
    /// Werkzeug i, Schlüssel, gerundet
    Tool(usize, &'static str, bool),
}
/// Zahlenfeld in einer Zeile (cell in lathh.rs)
#[derive(Clone, Debug)]
pub struct Cel {
    pub label: String,
    pub val: String,
    pub lo: f64,
    pub hi: f64,
    pub w: f32,
    pub target: Target,
    /// Hinweis zum Feld („“ = keiner)
    pub tip: &'static str,
}
impl Cel {
    fn tip(mut self, key: &'static str) -> Cel {
        self.tip = key;
        self
    }
}
fn cel(label: String, val: &Value, target: Target, lo: f64, hi: f64, w: f32) -> Cel {
    Cel { label, val: js_string(val), lo, hi, w, target, tip: "" }
}
#[derive(Clone, Debug)]
pub struct OpRow {
    pub on: bool,
    pub label: String,
    /// Kennung, Text, gewählt
    pub tools: Vec<(String, String, bool)>,
    pub cells: Vec<Cel>,
    pub info: String,
    pub del: bool,
    /// Ausdrehen: Häkchen „Innenkontur aus der Zeichnung“
    pub draw: Option<bool>,
    /// Gewinde: gewählte Größe („10x1.5“), auch wenn sie nicht in der Auswahl steht
    pub size: Option<String>,
}
#[derive(Clone, Debug)]
pub struct ToolRow {
    pub num: Cel,
    pub name: String,
    pub kind: String,
    pub hand: Option<String>,
    pub cells: Vec<Cel>,
    pub del: bool,
}

/// Material nach den ersten n Fahrten (Cache in lathh.rs)
#[derive(Clone, Debug)]
pub struct Cache {
    pub n: usize,
    pub s: Vec<Option<f64>>,
    /// Halbmesser der Bohrung je Stelle; nur wenn innen gedreht wird oder das Rohteil ein Loch hat
    pub b: Option<Vec<f64>>,
    pub drill: [f64; 2],
    /// z, r, Lauf der letzten Fahrt
    pub tip: Option<(f64, f64, usize)>,
    /// Bearbeitung der letzten Fahrt, -1 = keine
    pub op: i64,
}

/// Der Ablauf des Fensters ohne Bildschirm (Lt in lathh.rs)
pub struct Lt {
    /// Einstellungen (latheSettings): job, out, material, watt, post, axis, profile
    pub s: Value,
    pub tools: Vec<Value>,
    /// Rusts Plan als JSON (lathe_plan)
    pub plan: Value,
    /// Plan passt zu den Werten (sonst sind Laden und Speichern aus)
    pub fresh: bool,
    pub hard: Vec<String>,
    pub soft: Vec<String>,
    pub ok: bool,
    pub pos: usize,
    pub cache: Option<Cache>,
    pub ops: Vec<OpRow>,
    pub trows: Vec<ToolRow>,
}

fn read(st: &Settings, key: &str) -> Value {
    st.get(key).filter(|r| !r.is_empty()).and_then(|r| serde_json::from_str(&r).ok()).unwrap_or(Value::Null)
}

impl Lt {
    /// Einstellungen und Werkzeuge wie initLathe (Rust räumt Gespeichertes auf), dann die Zeilen
    pub fn open(st: &Settings, tx: &Texts) -> Lt {
        let mut l = Lt {
            s: js_roundtrip(latheset::clean(&read(st, KEY))),
            tools: {
                let mut l: Vec<Value> = latheset::clean_tools(&read(st, KEY_TOOLS)).into_iter().map(js_roundtrip).collect();
                crate::shipnames::follow_all(crate::libdata::Kind::Lathe, &mut l, &tx.lang);
                l
            },
            plan: Value::Null,
            fresh: true,
            hard: vec![],
            soft: vec![],
            ok: false,
            pos: 0,
            cache: None,
            ops: vec![],
            trows: vec![],
        };
        l.draw_ops(tx);
        l.draw_tools(tx);
        l
    }
    fn j(&self) -> &Value {
        &self.s["job"]
    }
    fn ops_list(&self) -> Vec<Value> {
        self.s["job"]["ops"].as_array().cloned().unwrap_or_default()
    }
    /// gespeicherter Text der Einstellungen (saveLathe: JSON.stringify)
    pub fn stored(&self) -> String {
        serde_json::to_string(&self.s).unwrap_or_default()
    }
    pub fn stored_tools(&self) -> String {
        serde_json::to_string(&self.tools).unwrap_or_default()
    }
    /// setLatheTools: aufräumen wie die App
    fn set_tools(&mut self, list: Vec<Value>) {
        self.tools = latheset::clean_tools(&Value::Array(list)).into_iter().map(js_roundtrip).collect();
    }
    /// setLatheSettings beim Schließen: aufräumen
    pub fn close_clean(&mut self) {
        self.s = js_roundtrip(latheset::clean(&self.s));
    }

    /// Auftrag für lathe.rs (rustJob in latheJob.ts): Formen, Einstellungen, Werkzeuge ohne Umlaute, Kommentare
    pub fn rust_job(&self, shapes: &[Value], tx: &Texts) -> Value {
        let tools: Vec<Value> = self
            .tools
            .iter()
            .map(|x| {
                let mut x = x.clone();
                x["name"] = json!(ascii(&x.get("name").map(js_string).unwrap_or_else(|| "undefined".into())));
                x
            })
            .collect();
        let texts: serde_json::Map<String, Value> = tx.en_keys().into_iter().filter(|k| k.starts_with("lathe.gc.")).map(|k| (k[9..].to_string(), json!(ascii(&tx.gc_raw(k))))).collect();
        latheset::job(&js_roundtrip(json!({ "shapes": shapes, "s": self.s, "tools": tools, "texts": texts })))
    }
    /// Der Plan (planFromDesign); ohne Antwort ein leerer Plan mit der Meldung im Fehler
    pub fn plan_for(&self, shapes: &[Value], tx: &Texts) -> Result<Value, String> {
        let job: lathe::Job = serde_json::from_value(js_roundtrip(self.rust_job(shapes, tx))).map_err(|e| e.to_string())?;
        let p = lathe::plan_for(&job)?;
        Ok(js_roundtrip(serde_json::to_value(p).map_err(|e| e.to_string())?))
    }
    /// Meldungen als Sätze, harte zuerst (issueTexts)
    pub fn issue_texts(&self, plan: &Value, tx: &Texts) -> (Vec<String>, Vec<String>) {
        let ops = self.ops_list();
        let (mut hard, mut soft) = (vec![], vec![]);
        for i in plan["issues"].as_array().into_iter().flatten() {
            let op = i["op"].as_f64().unwrap_or(-1.0);
            let name = if op >= 0.0 {
                let kind = ops.get(op as usize).map(|o| js_string(&o["kind"])).unwrap_or_else(|| "undefined".into());
                format!("{}: ", tx.raw(&format!("lathe.op.{kind}")))
            } else {
                String::new()
            };
            let v = i.get("v").filter(|v| !v.is_null()).map(js_string).unwrap_or_default();
            let text = name + &fill(&tx.raw(&format!("lathe.err.{}", js_string(&i["code"]))), &[("v", v)]);
            if i["hard"] == true {
                hard.push(text);
            } else {
                soft.push(text);
            }
        }
        (hard, soft)
    }
    pub fn total(&self) -> usize {
        self.plan["runs"].as_array().into_iter().flatten().map(|r| r["moves"].as_array().map_or(0, Vec::len)).sum()
    }

    /// neu rechnen (refresh): Plan, Meldungen (mit Leistung beim Schruppen), Knöpfe, ans Ende springen
    pub fn refresh(&mut self, shapes: &[Value], tx: &Texts) {
        self.plan = match self.plan_for(shapes, tx) {
            Ok(p) => p,
            Err(e) => json!({ "runs": [], "issues": [], "grid": { "z0": 0, "h": 1, "n": 0 }, "profile": [], "stock": [], "left": [], "seconds": 0, "partLen": 0, "error": e }),
        };
        self.cache = None;
        self.fresh = true;
        let plan = self.plan.clone();
        let (hard, mut soft) = self.issue_texts(&plan, tx);
        let mat = s_of(&self.s, "material").to_string();
        let kc = MATERIALS.iter().find(|x| x.0 == mat).map_or(2000.0, |x| x.2);
        let watt = n(&self.s, "watt");
        for o in self.ops_list() {
            if o["on"] == true && o["kind"] == "rough" {
                let Some(x) = self.tools.iter().find(|x| x["id"] == o["tool"]) else { continue };
                // benötigte Leistung in W (Schruppen)
                let p = n(self.j(), "vc") * n(x, "vcPct") / 100.0 * n(x, "ap") * n(x, "feed") * kc / 60.0;
                if p > watt * 0.6 {
                    soft.push(fill(&tx.raw("lathe.power"), &[("p", js_num(js_round(p))), ("w", js_string(&self.s["watt"]))]));
                }
            }
        }
        self.ok = hard.is_empty() && plan["runs"].as_array().is_some_and(|r| !r.is_empty());
        self.hard = hard;
        self.soft = soft;
        self.pos = self.total();
    }
    /// Text unter dem Bild (harte zuerst), rot bei harten
    pub fn msg(&self) -> (String, bool) {
        let lines: Vec<String> = self.hard.iter().map(|x| format!("⛔ {x}")).chain(self.soft.iter().map(|x| format!("⚠ {x}"))).collect();
        (lines.join("\n"), !self.hard.is_empty())
    }
    /// Laden/Speichern gesperrt (nicht frisch oder harte Meldung)
    pub fn blocked(&self) -> bool {
        !self.fresh || self.plan["issues"].as_array().into_iter().flatten().any(|i| i["hard"] == true)
    }

    // ---------------- Material nach den ersten n Fahrten (lathe.rs material_state) ----------------
    /// Bohrung am Anfang: das Loch im Rohteil, sonst voll. None = innen passiert nichts, was man sehen müsste
    fn hollow(&self) -> Option<Vec<f64>> {
        if let Some(h) = self.plan["hole"].as_array() {
            return Some(h.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect());
        }
        let ops = self.ops_list();
        let inner = self.plan["runs"].as_array().into_iter().flatten().filter_map(|r| r["op"].as_u64()).any(|i| ops.get(i as usize).is_some_and(|o| ["bore", "threadIn"].contains(&s_of(o, "kind"))));
        inner.then(|| vec![0.0; self.plan["grid"]["n"].as_u64().unwrap_or(0) as usize])
    }
    pub fn state_at(&mut self, to: usize) {
        if self.cache.as_ref().is_none_or(|c| c.n > to) {
            let s = self.plan["stock"].as_array().into_iter().flatten().map(Value::as_f64).collect();
            self.cache = Some(Cache { n: 0, s, b: self.hollow(), drill: [0.0, 0.0], tip: None, op: -1 });
        }
        let Some(c) = self.cache.as_ref() else { return };
        if to <= c.n {
            return;
        }
        let grid = &self.plan["grid"];
        let runs: Vec<Value> = self
            .plan["runs"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| {
                let tool = self.tools.get(r["tool"].as_u64().unwrap_or(0) as usize).cloned().unwrap_or(Value::Null);
                let moves: Vec<Value> = r["moves"].as_array().into_iter().flatten().map(|m| json!({ "rapid": m["rapid"], "z": m["z"], "r": m["r"], "pitch": m["pitch"].as_f64().unwrap_or(0.0) })).collect();
                json!({ "tool": latheset::tool(&tool), "moves": moves })
            })
            .collect();
        let j = self.j();
        let job = json!({
            "z0": grid["z0"], "h": grid["h"], "n": grid["n"], "s": c.s, "b": c.b, "drill": c.drill, "from": c.n, "to": to,
            "startZ": n(j, "faceAllow") + n(j, "safeZ"), "startR": n(j, "stockD") / 2.0 + n(j, "safeX"), "runs": runs,
        });
        let Ok(sj) = serde_json::from_value::<lathe::StateJob>(js_roundtrip(job)) else { return };
        let r = lathe::material_state(&sj);
        let Some(rs) = r["s"].as_array().filter(|a| a.len() == c.s.len()) else { return };
        let s: Vec<Option<f64>> = rs.iter().map(Value::as_f64).collect();
        let tip = r["tip"].as_object().map(|t| (t["z"].as_f64().unwrap_or(f64::NAN), t["r"].as_f64().unwrap_or(f64::NAN), t["run"].as_u64().unwrap_or(0) as usize));
        let op = tip.and_then(|(_, _, run)| self.plan["runs"][run]["op"].as_i64());
        let c = self.cache.as_mut().unwrap();
        c.s = s;
        if let Some(b) = r["b"].as_array() {
            c.b = Some(b.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect());
        }
        c.drill = [r["drill"]["d"].as_f64().unwrap_or(0.0), r["drill"]["z"].as_f64().unwrap_or(0.0)];
        if let Some(t) = tip {
            c.tip = Some(t);
            c.op = op.unwrap_or(-1);
        }
        c.n = r["n"].as_u64().unwrap_or(c.n as u64) as usize;
    }
    /// Zeile neben dem Regler: Bearbeitung, solange es läuft, sonst die Laufzeit
    pub fn state_text(&self, tx: &Texts) -> String {
        let op = self.cache.as_ref().map_or(-1, |c| c.op);
        if op >= 0 && self.pos < self.total() {
            let kind = self.ops_list().get(op as usize).map(|o| js_string(&o["kind"])).unwrap_or_default();
            tx.raw(&format!("lathe.op.{kind}"))
        } else {
            let m = (js_round(self.plan["seconds"].as_f64().unwrap_or(0.0) / 60.0)).max(1.0);
            fill(&tx.raw("lathe.time"), &[("m", js_num(m))])
        }
    }

    // ---------------- Bearbeitungen und Werkzeuge (draw_ops / draw_tools) ----------------
    pub fn draw_ops(&mut self, tx: &Texts) {
        let mut ops = self.ops_list();
        let grooves = ops.iter().filter(|o| o["kind"] == "groove").count();
        let mut rows = vec![];
        for (i, o) in ops.iter_mut().enumerate() {
            let kind = js_string(&o["kind"]);
            let tools: Vec<&Value> = self.tools.iter().filter(|x| x["type"] == want(&kind)).collect();
            if !tools.iter().any(|x| x["id"] == o["tool"]) && !tools.is_empty() {
                o["tool"] = tools[0]["id"].clone();
            }
            let or = |k: &str, d: f64| o.get(k).filter(|v| !v.is_null()).cloned().unwrap_or(jv(d));
            let mut cells = vec![];
            match kind.as_str() {
                "drill" => cells.push(cel(tx.raw("lathe.depth"), &or("depth", 10.0), Target::Op(i, "depth"), 0.1, 1000.0, 62.0)),
                "groove" => {
                    cells.push(cel("Z".into(), &or("z", -10.0), Target::Op(i, "z"), -3000.0, 0.0, 62.0));
                    cells.push(cel(tx.raw("lathe.width"), &or("width", 2.0), Target::Op(i, "width"), 0.1, 500.0, 62.0));
                    cells.push(cel("Ø".into(), &or("d", 10.0), Target::Op(i, "d"), 0.0, 1000.0, 62.0));
                }
                "part" => cells.push(cel(tx.raw("lathe.partD"), &or("d", 0.0), Target::Op(i, "d"), 0.0, 1000.0, 62.0)),
                "bore" if o["draw"] != true => {
                    cells.push(cel("Ø".into(), &or("d", 16.0), Target::Op(i, "d"), 0.0, 1000.0, 62.0));
                    cells.push(cel(tx.raw("lathe.depth"), &or("depth", 15.0), Target::Op(i, "depth"), 0.0, 1000.0, 62.0));
                    cells.push(cel(tx.raw("lathe.cham"), &or("cham", 0.0), Target::Op(i, "cham"), 0.0, 20.0, 48.0).tip("lathe.chamTip"));
                }
                "thread" | "threadIn" => {
                    cells.push(cel("Ø".into(), &or("d", 10.0), Target::Op(i, "d"), 0.5, 500.0, 52.0).tip("lathe.threadDTip"));
                    cells.push(cel(tx.raw("lathe.pitch"), &or("pitch", 1.5), Target::Op(i, "pitch"), 0.1, 10.0, 48.0));
                    cells.push(cel("Z".into(), &or("z", 0.0), Target::Op(i, "z"), -3000.0, 0.0, 52.0).tip("lathe.threadZTip"));
                    cells.push(cel(tx.raw("lathe.len"), &or("width", 12.0), Target::Op(i, "width"), 0.1, 500.0, 52.0));
                    cells.push(cel(tx.raw("lathe.slack"), &or("play", 0.1), Target::Op(i, "play"), 0.0, 1.0, 48.0).tip("lathe.slackTip"));
                }
                _ => {}
            }
            let x = self.tools.iter().find(|q| q["id"] == o["tool"]);
            let info = match x {
                Some(x) if is_thread(&kind) => self.thread_info(o, x, tx),
                Some(x) => {
                    let j = &self.s["job"];
                    let d = if kind == "drill" { js_number(x.get("dia")) } else if kind == "bore" && o["draw"] != true { n(o, "d") } else { n(j, "stockD") };
                    let rpm = lathe::rpm_for(n(j, "vc") * n(x, "vcPct") / 100.0, d, n(j, "maxRpm"));
                    fill(&tx.raw("lathe.opInfo"), &[("n", js_num(rpm)), ("f", js_string(&x["feed"])), ("a", js_string(&x["ap"]))])
                }
                None => String::new(),
            };
            rows.push(OpRow {
                on: o["on"] == true,
                label: tx.raw(&format!("lathe.op.{kind}")),
                tools: tools.iter().map(|q| (js_string(&q["id"]), format!("T{} {}", js_string(&q["num"]), js_string(&q["name"])), q["id"] == o["tool"])).collect(),
                cells,
                info,
                del: kind == "groove" && grooves > 1 || latheset::MORE_OPS.contains(&kind.as_str()),
                draw: (kind == "bore").then(|| o["draw"] == true),
                size: is_thread(&kind).then(|| format!("{}x{}", js_string(&o["d"]), js_string(&o["pitch"]))),
            });
        }
        self.s["job"]["ops"] = Value::Array(ops);
        self.ops = rows;
    }
    /// Gewinde: Drehzahl, Zahl der Durchgänge und Tiefe, innen dazu das nötige Kernloch
    fn thread_info(&self, o: &Value, x: &Value, tx: &Texts) -> String {
        let (j, inside, p, d) = (&self.s["job"], s_of(x, "type") == "threadIn", n(o, "pitch"), n(o, "d"));
        let feed = j["threadFeed"].as_f64().unwrap_or(lathe::THREAD_FEED);
        let rpm = lathe::rpm_for(n(j, "vc") * n(x, "vcPct") / 100.0, d, n(j, "maxRpm").min(feed / p.max(0.01)));
        let deep = crate::lathein::thread_depth(inside, p, n(x, "nose")) + n(o, "play") / 2.0;
        if !(deep > 0.0 && deep.is_finite()) {
            return String::new();
        }
        let k = crate::lathein::infeed(deep, n(x, "ap")).len();
        let vars = [("n", js_num(rpm)), ("k", k.to_string()), ("t", to_fixed(deep, 2)), ("d", to_fixed(crate::lathein::core_d(d, p), 2))];
        fill(&tx.raw(if inside { "lathe.threadInfoIn" } else { "lathe.threadInfo" }), &vars)
    }
    pub fn draw_tools(&mut self, tx: &Texts) {
        let mut rows = vec![];
        let more = self.tools.len() > 1;
        for (i, x) in self.tools.iter().enumerate() {
            let num = cel("T".into(), &x["num"], Target::Tool(i, "num", true), 0.0, 999.0, 44.0);
            let ty = js_string(&x["type"]);
            let mut cells = vec![];
            if ty == "turn" {
                cells.push(cel("R".into(), &x["nose"], Target::Tool(i, "nose", false), 0.0, 10.0, 48.0));
                cells.push(cel(tx.raw("lathe.kappa"), &x["kappa"], Target::Tool(i, "kappa", false), 30.0, 117.0, 52.0));
                cells.push(cel(tx.raw("lathe.eps"), &x["eps"], Target::Tool(i, "eps", false), 10.0, 120.0, 52.0));
            }
            if ty == "groove" {
                cells.push(cel(tx.raw("lathe.width"), &x["width"], Target::Tool(i, "width", false), 0.3, 20.0, 62.0));
            }
            if ty == "drill" {
                cells.push(cel("Ø".into(), &x["dia"], Target::Tool(i, "dia", false), 0.3, 100.0, 62.0));
            }
            if ty == "bore" {
                cells.push(cel("R".into(), &x["nose"], Target::Tool(i, "nose", false), 0.0, 10.0, 48.0));
                cells.push(cel(tx.raw("lathe.kappa"), &x["kappa"], Target::Tool(i, "kappa", false), 90.0, 117.0, 52.0));
                cells.push(cel(tx.raw("lathe.eps"), &x["eps"], Target::Tool(i, "eps", false), 10.0, 90.0, 52.0));
            }
            if is_thread(&ty) {
                cells.push(cel("R".into(), &x["nose"], Target::Tool(i, "nose", false), 0.0, 1.0, 48.0));
                cells.push(cel(tx.raw("lathe.tipSide"), &x["width"], Target::Tool(i, "width", false), 0.3, 20.0, 48.0).tip("lathe.tipSideTip"));
                cells.push(cel(tx.raw("lathe.pitch"), &x["pMin"], Target::Tool(i, "pMin", false), 0.0, 20.0, 44.0).tip("lathe.pitchTip"));
                cells.push(cel("–".into(), &x["pMax"], Target::Tool(i, "pMax", false), 0.0, 20.0, 44.0).tip("lathe.pitchTip"));
            }
            if ty == "bore" || ty == "threadIn" {
                cells.push(cel(tx.raw("lathe.minHole"), &x["dia"], Target::Tool(i, "dia", false), 1.0, 300.0, 52.0).tip("lathe.minHoleTip"));
                cells.push(cel(tx.raw("lathe.reach"), &x["reach"], Target::Tool(i, "reach", false), 1.0, 1000.0, 52.0).tip("lathe.reachTip"));
            }
            let ap = cel("ap".into(), &x["ap"], Target::Tool(i, "ap", false), 0.01, 20.0, 54.0);
            if is_thread(&ty) {
                // der Vorschub ist die Steigung
                cells.push(ap.tip("lathe.apThreadTip"));
            } else {
                cells.push(ap);
                cells.push(cel(tx.raw("lathe.feedRev"), &x["feed"], Target::Tool(i, "feed", false), 0.001, 2.0, 58.0));
            }
            cells.push(cel("vc %".into(), &x["vcPct"], Target::Tool(i, "vcPct", false), 1.0, 500.0, 54.0));
            rows.push(ToolRow {
                num,
                name: js_string(&x["name"]),
                kind: tx.raw(&format!("lathe.type.{ty}")),
                hand: (ty == "turn").then(|| js_string(&x["hand"])),
                cells,
                del: more,
            });
        }
        self.trows = rows;
    }

    // ---------------- Eingaben (jede gibt zurück, ob sich etwas geändert hat) ----------------
    /// Zahlenfeld des Formulars: gültig? (rot sonst); übernommen wird nur ein gültiger Wert
    pub fn field(&mut self, k: &str, raw: &str) -> (bool, bool) {
        if k == "watt" {
            let v = parse_float(raw);
            let ok = (10.0..=50000.0).contains(&v);
            if ok {
                self.s["watt"] = jv(v);
            }
            return (true, ok);
        }
        let Some((lo, hi)) = lim(k) else { return (true, false) };
        let v = parse_float(raw);
        let ok = v >= lo && v <= hi;
        if ok {
            self.s["job"][k] = jv(v);
            // neuere Felder stehen nur da, wenn sie von der Vorgabe abweichen
            if NEW_FIELDS.contains(&k) && latheset::limit(k).is_some_and(|l| l.0 == v) {
                if let Some(o) = self.s["job"].as_object_mut() {
                    o.remove(k);
                }
            }
        }
        (ok, ok)
    }
    /// Wert eines Formularfelds als Text (wie er gespeichert ist)
    pub fn field_val(&self, k: &str) -> String {
        if k == "watt" {
            js_string(&self.s["watt"])
        } else if NEW_FIELDS.contains(&k) && !self.s["job"][k].is_number() {
            js_num(latheset::limit(k).map_or(0.0, |l| l.0))
        } else {
            js_string(&self.s["job"][k])
        }
    }
    /// Steuerung liest die Spindel mit (nötig für Gewinde)
    pub fn sync(&mut self, on: bool) {
        if on {
            self.s["out"]["sync"] = json!(true);
        } else if let Some(o) = self.s["out"].as_object_mut() {
            o.remove("sync");
        }
    }
    /// Ist eine Bearbeitung mit Gewinde in der Liste?
    pub fn threads(&self) -> bool {
        self.ops_list().iter().any(|o| is_thread(s_of(o, "kind")))
    }
    pub fn tail(&mut self, on: bool) {
        self.s["job"]["tailOn"] = json!(on);
    }
    /// Auswahlfelder (pick)
    pub fn pick(&mut self, id: &str, v: &str) -> bool {
        match id {
            "axis" => self.s["axis"] = json!(v),
            "spindle" | "dir" | "xMode" => self.s["out"][id] = json!(v),
            "xSign" => self.s["out"]["xSign"] = json!(if v == "-1" { -1 } else { 1 }),
            "material" => {
                self.s["material"] = json!(v);
                if let Some(m) = MATERIALS.iter().find(|x| x.0 == v) {
                    self.s["job"]["vc"] = jv(m.1);
                }
            }
            "post" => self.s["post"] = json!(if v == "rear" { "rear" } else { "front" }),
            _ => return false,
        }
        true
    }
    pub fn op_on(&mut self, i: usize, on: bool) -> bool {
        match self.s["job"]["ops"].get_mut(i) {
            Some(o) => {
                o["on"] = json!(on);
                true
            }
            None => false,
        }
    }
    pub fn op_tool(&mut self, i: usize, id: &str) -> bool {
        match self.s["job"]["ops"].get_mut(i) {
            Some(o) => {
                o["tool"] = json!(id);
                true
            }
            None => false,
        }
    }
    pub fn op_del(&mut self, i: usize) -> bool {
        match self.s["job"]["ops"].as_array_mut() {
            Some(a) if i < a.len() => {
                a.remove(i);
                true
            }
            _ => false,
        }
    }
    /// Ausdrehen: Innenkontur aus der Zeichnung nehmen
    pub fn op_draw(&mut self, i: usize, on: bool) -> bool {
        match self.s["job"]["ops"].get_mut(i) {
            Some(o) => {
                o["draw"] = json!(on);
                true
            }
            None => false,
        }
    }
    /// Gewindegröße aus der Auswahl („10x1.5“)
    pub fn op_size(&mut self, i: usize, size: &str) -> bool {
        let v: Vec<f64> = size.split('x').filter_map(|p| p.parse().ok()).collect();
        match (self.s["job"]["ops"].get_mut(i), v.as_slice()) {
            (Some(o), [d, p]) => {
                o["d"] = jv(*d);
                o["pitch"] = jv(*p);
                true
            }
            _ => false,
        }
    }
    /// „+ Innen ausdrehen“, „+ Gewinde außen/innen“: neue Bearbeitung an ihrem Platz, dazu ein Werkzeug, wenn noch keins
    /// in der Liste ist. Antwort: kam ein Werkzeug dazu?
    pub fn add_op(&mut self, kind: &str, tx: &Texts) -> bool {
        let new = !self.tools.iter().any(|x| x["type"] == want(kind));
        if new {
            self.add_tool(want(kind), tx);
        }
        let Some(x) = self.tools.iter().find(|x| x["type"] == want(kind)).cloned() else { return new };
        let mut o = latheset::new_op(kind, s_of(&x, "id"));
        match kind {
            // gut 4 mm mehr als das Loch, in das die Stange gerade passt
            "bore" => o["d"] = jv(js_round(n(&x, "dia") + n(self.j(), "clear") + 4.0)),
            "thread" => {
                // das größte Regelgewinde, das auf das Rohteil passt und das die Platte kann
                let (stock, most) = (n(self.j(), "stockD"), n(&x, "pMax"));
                if let Some((d, p)) = latheset::METRIC.iter().rev().find(|m| m.0 <= stock && m.1[0] <= most) {
                    (o["d"], o["pitch"]) = (jv(*d), jv(p[0]));
                }
            }
            _ => {}
        }
        if let Some(a) = self.s["job"]["ops"].as_array_mut() {
            a.push(js_roundtrip(o));
            a.sort_by_key(|o| rank(s_of(o, "kind")));
        }
        new
    }
    /// „+ Einstich“: Kopie des ersten Einstichs vor dem Abstechen
    pub fn add_groove(&mut self) {
        let Some(a) = self.s["job"]["ops"].as_array_mut() else { return };
        let gr = a.iter().find(|o| o["kind"] == "groove").cloned();
        let copy = match gr {
            Some(mut g) => {
                g["on"] = json!(true);
                g
            }
            None => json!({ "on": true }),
        };
        // splice(-1, 0, x) ohne Abstechen: vor dem letzten Eintrag
        match a.iter().position(|o| o["kind"] == "part") {
            Some(i) => a.insert(i, copy),
            None => {
                let at = a.len().saturating_sub(1);
                a.insert(at, copy);
            }
        }
    }
    /// Zahlenfeld einer Zeile (cell_in): nur gültige Werte
    pub fn cell_in(&mut self, c: &Cel, raw: &str) -> bool {
        let v = parse_float(raw);
        if !(v.is_finite() && v >= c.lo && v <= c.hi) {
            return false;
        }
        match c.target {
            Target::Op(i, k) => match self.s["job"]["ops"].get_mut(i) {
                Some(o) => o[k] = jv(v),
                None => return false,
            },
            Target::Tool(i, k, round) => {
                let mut list = self.tools.clone();
                let Some(x) = list.get_mut(i) else { return false };
                x[k] = jv(if round { js_round(v) } else { v });
                self.set_tools(list);
            }
        }
        true
    }
    /// Name oder Hand eines Werkzeugs
    pub fn tool_text(&mut self, i: usize, key: &str, v: &str) -> bool {
        let mut list = self.tools.clone();
        let Some(x) = list.get_mut(i) else { return false };
        x[key] = json!(v);
        self.set_tools(list);
        true
    }
    pub fn tool_del(&mut self, i: usize) -> bool {
        if i >= self.tools.len() {
            return false;
        }
        let rest: Vec<Value> = self.tools.iter().enumerate().filter(|(q, _)| *q != i).map(|(_, x)| x.clone()).collect();
        self.set_tools(rest);
        true
    }
    /// neues Werkzeug dieser Art: Kopie des ersten gleicher Art (sonst Vorgaben), neue Kennung und Nummer
    pub fn add_tool(&mut self, k: &str, tx: &Texts) {
        let base = self.tools.iter().find(|x| x["type"] == k).cloned();
        let mut i = 1;
        while self.tools.iter().any(|x| x["id"] == format!("l{i}")) {
            i += 1;
        }
        let num = self.tools.iter().fold(0.0f64, |m, x| m.max(n(x, "num"))) + 1.0;
        let ready = if base.is_none() { latheset::new_tool(k) } else { None };
        let name = ready.as_ref().map_or_else(|| tx.raw(&format!("lathe.type.{k}")), |t| js_string(&t["name"]));
        let mut t = base.or(ready).unwrap_or_else(|| json!({ "hand": "R", "nose": 0.4, "kappa": 95, "eps": 80, "width": 2, "dia": 5, "ap": 0.5, "feed": 0.05, "vcPct": 50 }));
        t["id"] = json!(format!("l{i}"));
        t["num"] = jv(num);
        t["type"] = json!(k);
        t["name"] = json!(name);
        let mut list = self.tools.clone();
        list.push(t);
        self.set_tools(list);
    }
    /// „Auswahl übernehmen“ (Drehbank-Bereich): die gewählten Formen sind die Kontur. Gibt die Zeilen fürs Protokoll
    pub fn take(&mut self, ids: Vec<String>, shapes: &[Value], tx: &Texts) -> Vec<String> {
        let k = ids.len();
        self.s["profile"] = json!(ids);
        let mut out = vec![];
        let plan = self.plan_for(shapes, tx).unwrap_or(Value::Null);
        let (hard, _) = self.issue_texts(&plan, tx);
        if k > 0 {
            let l = to_fixed(plan["partLen"].as_f64().unwrap_or(f64::NAN), 1);
            out.push(fill(&tx.raw("lathe.taken"), &[("n", k.to_string()), ("l", l)]));
        } else {
            out.push(tx.raw("lathe.infoAll"));
        }
        for h in hard.iter().take(2) {
            out.push(format!("{} {h}", tx.raw("log.warning")));
        }
        out
    }
    /// Übersicht im Drehbank-Bereich (lathe_refresh)
    pub fn info(&self, shapes: &[Value], tx: &Texts) -> String {
        let profile: Vec<&Value> = self.s["profile"].as_array().into_iter().flatten().collect();
        let own = shapes.iter().filter(|x| profile.contains(&&x["id"])).count();
        let on = self.ops_list().iter().filter(|o| o["on"] == true).count();
        let first = fill(&tx.raw("lathe.info"), &[("d", js_string(&self.s["job"]["stockD"])), ("n", on.to_string())]);
        let second = if own > 0 { fill(&tx.raw("lathe.infoOwn"), &[("n", own.to_string())]) } else { tx.raw("lathe.infoAll") };
        format!("{first}\n{second}")
    }
}

// ------------------------------------------------------------------ Fenster

/// Was das Fenster gerade zeigt und was noch zu tun ist
#[derive(Default)]
pub struct LatheWin {
    pub lt: Option<Lt>,
    /// Eingaben, die noch nicht neu gerechnet sind (wie der Zeitgeber in later())
    dirty: Option<Instant>,
    /// Text der Zahlenfelder, solange man tippt
    bufs: HashMap<String, String>,
    /// Feld mit ungültigem Wert (rot)
    bad: std::collections::HashSet<String>,
    playing: Option<Instant>,
    /// Drehbank-Frage vor dem Start (run.rs Phase::LatheAsk)
    pub ask_open: bool,
    /// Bild in 3D (KEY3D), die Ansicht und der Plan, zu dem ihre Szene gehört
    pub on3d: bool,
    v3: Option<crate::lathe3d::LatheView>,
    v3_plan: Option<Value>,
    /// so weit sind Formular und Bearbeitungen beim Öffnen gerollt (nur für Bilder, lookscene.rs)
    down: Option<f32>,
}

/// Felder im Auftrag, die es erst später gab (EXTRA in latheset.rs)
const NEW_FIELDS: [&str; 3] = ["holeD", "holeL", "threadFeed"];

/// gemerkt: Bild in 3D („1“) oder 2D (KEY3D in lathh.rs)
pub const KEY3D: &str = "cnc_craft_lathe_3d";

/// Was das Fenster vom Programm will
#[derive(Debug, PartialEq)]
enum Act {
    Store,
    StoreTools,
    Store3d,
    Load,
    Save,
}

fn num_edit(ui: &mut egui::Ui, bufs: &mut HashMap<String, String>, id: &str, val: &str, w: f32, bad: bool) -> (Option<String>, bool) {
    let eid = egui::Id::unique(("lt-num", id));
    let focused = crate::calcnum::typing(ui, eid);
    let b = bufs.entry(id.to_string()).or_insert_with(|| val.to_string());
    if !focused {
        *b = val.to_string();
    }
    let mut te = crate::theme::line(b).id(eid).desired_width(w);
    if bad {
        te = te.text_color(theme::WARNING);
    }
    let r = ui.add(te);
    // Rechnung („100/3“, „dicke*2“): erst beim Verlassen ausrechnen, bis dahin keine Änderung (wie calcfld.rs der App)
    let changed = crate::calcnum::live(b, &r);
    (changed, r.lost_focus())
}

/// Name vor einem Zahlenfeld, mit Hinweis
/// Beschriftung und Feld bleiben zusammen: passt beides nicht mehr in die Zeile, geht es eingerückt in der nächsten weiter
fn keep_together(ui: &mut egui::Ui, text: &str, more: f32, indent: f32, high: f32) {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let w = ui.painter().layout_no_wrap(text.to_string(), font, theme::MUTED).size().x + more;
    if ui.available_size_before_wrap().x < w && w + indent < ui.max_rect().width() {
        ui.end_row();
        // gleich so hoch wie das Feld, sonst sitzt die Beschriftung davor zu weit oben
        ui.allocate_exact_size(egui::vec2(indent - ui.spacing().item_spacing.x, high), egui::Sense::hover());
    }
}

fn label(ui: &mut egui::Ui, tx: &Texts, c: &Cel) {
    let r = ui.label(RichText::new(&c.label).color(theme::MUTED).small());
    if !c.tip.is_empty() {
        r.on_hover_text(tx.t(c.tip));
    }
}

fn combo(ui: &mut egui::Ui, id: &str, cur: &str, opts: &[(String, String)], width: f32) -> Option<String> {
    let shown = opts.iter().find(|(v, _)| v == cur).map(|(_, l)| l.clone()).unwrap_or_else(|| cur.to_string());
    let mut out = None;
    crate::controls::combo(("lt", id)).selected_text(shown).width(width).show_ui(ui, |ui| {
        for (v, l) in opts {
            if ui.selectable_label(v == cur, l).clicked() && v != cur {
                out = Some(v.clone());
            }
        }
    });
    out
}

fn lathe_ui(ctx: &egui::Context, tx: &Texts, w: &mut LatheWin, shapes: &[Value]) -> (Vec<Act>, bool) {
    let mut acts = vec![];
    let (mut open, mut shut) = (true, false);
    let LatheWin { lt, dirty, bufs, bad, playing, on3d, v3, v3_plan, down, .. } = w;
    let Some(l) = lt.as_mut() else { return (acts, true) };
    let mut changed = false;
    let mut tools_changed = false;
    let t = |k: &str| tx.t(k);
    let down = down.take();
    let rolled = |a: egui::ScrollArea| if let Some(y) = down { a.vertical_scroll_offset(y) } else { a };
    // Höhe zwischen Einleitung und Fußleiste: 900 Punkte hohe Fenster zeigen alles, in kleinen lassen sich die Spalten rollen
    let high = (crate::theme::room(ctx).height() - 190.0).clamp(280.0, 650.0);
    crate::theme::window(t("lathe.title")).id(egui::Id::unique("native-lathe")).open(&mut open).default_width(1180.0).collapsible(false).show(ctx, |ui| {
        ui.label(RichText::new(t("lathe.intro")).color(theme::MUTED));
        ui.horizontal_top(|ui| {
            // ---------------- Formular
            ui.vertical(|ui| {
                ui.set_width(340.0 + theme::BAR);
                ui.spacing_mut().scroll.floating_allocated_width = theme::BAR; // Rollbalken neben den Feldern, nicht darauf
                rolled(egui::ScrollArea::vertical().id_salt("lt-form").max_height(high)).show(ui, |ui| {
                    let mut field = |ui: &mut egui::Ui, l: &mut Lt, k: &str, changed: &mut bool| {
                        let Some((_, label, unit, tip)) = FORM.iter().find(|f| f.0 == k) else { return };
                        ui.horizontal(|ui| {
                            let r = ui.label(t(label));
                            if !tip.is_empty() {
                                r.on_hover_text(t(tip));
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                // Einheiten gleich breit, damit die Felder untereinander stehen
                                ui.allocate_ui_with_layout(egui::vec2(34.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    ui.set_min_width(34.0);
                                    ui.label(RichText::new(crate::unitfld::shown_unit(unit)).color(theme::MUTED));
                                });
                                // mm zeigt bei Zoll Zoll (unitfld.rs), das Feld der Drehbank bleibt mm
                                let len = crate::unitfld::Kind::parse(unit).is_some() && crate::unitfld::inch();
                                let mm = l.field_val(k);
                                let shown = if len { crate::unitfld::to_field(&mm) } else { mm.clone() };
                                let (ch, lost) = num_edit(ui, bufs, k, &shown, 80.0, bad.contains(k));
                                if let Some(raw) = ch {
                                    let raw = if len { crate::unitfld::from_field(&raw, &mm) } else { raw };
                                    let (ok, set) = l.field(k, &raw);
                                    if ok {
                                        bad.remove(k);
                                    } else {
                                        bad.insert(k.to_string());
                                    }
                                    *changed |= set;
                                }
                                if lost {
                                    bad.remove(k);
                                    bufs.remove(k);
                                }
                            });
                        });
                    };
                    let sel = |ui: &mut egui::Ui, id: &str, label: &str, tip: &str, cur: &str, opts: Vec<(String, String)>| -> Option<String> {
                        let mut out = None;
                        ui.horizontal(|ui| {
                            let r = ui.label(t(label));
                            if !tip.is_empty() {
                                r.on_hover_text(t(tip));
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| out = combo(ui, id, cur, &opts, 150.0));
                        });
                        out
                    };
                    let o = |pairs: &[(&str, &str)]| pairs.iter().map(|(v, k)| (v.to_string(), t(k))).collect::<Vec<_>>();
                    let mut picks: Vec<(&str, String)> = vec![];
                    theme::section(ui, &t("lathe.stock"));
                    for k in ["stockD", "stickOut", "faceAllow", "margin", "holeD"] {
                        field(ui, l, k, &mut changed);
                    }
                    if l.s["job"]["holeD"].as_f64().is_some_and(|d| d > 0.0) {
                        field(ui, l, "holeL", &mut changed);
                    }
                    let axis = s_of(&l.s, "axis").to_string();
                    if let Some(v) = sel(ui, "axis", "lathe.axis", "lathe.axisTip", &axis, o(&[("bottom", "lathe.axis.bottom"), ("middle", "lathe.axis.middle"), ("zero", "lathe.axis.zero")])) {
                        picks.push(("axis", v));
                    }
                    let mut tail = l.s["job"]["tailOn"] == true;
                    if crate::controls::check(ui, &mut tail, t("lathe.tail")).changed() {
                        l.tail(tail);
                        changed = true;
                    }
                    if l.s["job"]["tailOn"] == true {
                        for k in ["tailD", "tailZ"] {
                            field(ui, l, k, &mut changed);
                        }
                    }
                    theme::section(ui, &t("lathe.spindle"));
                    let mats: Vec<(String, String)> = MATERIALS.iter().map(|m| (m.0.to_string(), t(&format!("lathe.mat.{}", m.0)))).collect();
                    let mat = s_of(&l.s, "material").to_string();
                    if let Some(v) = sel(ui, "material", "lathe.material", "", &mat, mats) {
                        picks.push(("material", v));
                    }
                    for k in ["vc", "maxRpm", "watt"] {
                        field(ui, l, k, &mut changed);
                    }
                    let out = l.s["out"].clone();
                    if let Some(v) = sel(ui, "spindle", "lathe.spindleMode", "lathe.spindleTip", s_of(&out, "spindle"), o(&[("auto", "lathe.spindle.auto"), ("m8", "lathe.spindle.m8"), ("hand", "lathe.spindle.hand")])) {
                        picks.push(("spindle", v));
                    }
                    if let Some(v) = sel(ui, "dir", "lathe.dir", "lathe.dirTip", s_of(&out, "dir"), o(&[("M3", "lathe.dir.M3"), ("M4", "lathe.dir.M4")])) {
                        picks.push(("dir", v));
                    }
                    theme::section(ui, &t("lathe.machine"));
                    if let Some(v) = sel(ui, "xMode", "lathe.xMode", "lathe.xModeTip", s_of(&out, "xMode"), o(&[("radius", "lathe.x.radius"), ("dia", "lathe.x.dia"), ("g8", "lathe.x.g8"), ("g7", "lathe.x.g7")])) {
                        picks.push(("xMode", v));
                    }
                    let post = s_of(&l.s, "post").to_string();
                    if let Some(v) = sel(ui, "post", "lathe.post", "lathe.postTip", &post, o(&[("front", "lathe.post.front"), ("rear", "lathe.post.rear")])) {
                        picks.push(("post", v));
                    }
                    let xs = js_string(&out["xSign"]);
                    if let Some(v) = sel(ui, "xSign", "lathe.xSign", "lathe.xSignTip", &xs, o(&[("1", "lathe.xSign.out"), ("-1", "lathe.xSign.in")])) {
                        picks.push(("xSign", v));
                    }
                    for k in ["safeX", "safeZ", "clear"] {
                        field(ui, l, k, &mut changed);
                    }
                    if l.threads() {
                        theme::section(ui, &t("lathe.threads"));
                        let mut on = l.s["out"]["sync"] == true;
                        if crate::controls::check(ui, &mut on, t("lathe.sync")).on_hover_text(t("lathe.syncTip")).changed() {
                            l.sync(on);
                            changed = true;
                        }
                        field(ui, l, "threadFeed", &mut changed);
                    }
                    theme::section(ui, &t("lathe.allow"));
                    for k in ["allowX", "allowZ"] {
                        field(ui, l, k, &mut changed);
                    }
                    for (id, v) in picks {
                        changed |= l.pick(id, &v);
                        if id == "material" {
                            bufs.remove("vc");
                        }
                    }
                });
            });
            // ---------------- Bild, Regler, Meldungen, Listen
            ui.vertical(|ui| {
                let total = l.total();
                ui.horizontal(|ui| {
                    if ui.selectable_label(!*on3d, "2D").clicked() && *on3d {
                        *on3d = false;
                        acts.push(Act::Store3d);
                    }
                    if ui.selectable_label(*on3d, "3D").clicked() && !*on3d {
                        *on3d = true;
                        acts.push(Act::Store3d);
                    }
                    if *on3d {
                        if let Some(v) = v3.as_mut() {
                            crate::controls::check(ui, &mut v.cut, t("sim.latheCut"));
                        }
                    }
                });
                let wide = ui.available_width().clamp(300.0, 1100.0);
                // Listen und Regler behalten unter dem Bild rund 210 Punkte
                let size = vec2(wide, (wide * 430.0 / 1100.0).min(high - 210.0).max(130.0));
                if *on3d {
                    // Szene zum Plan (draw3d in lathh.rs): bei neuem Plan neu, Kamera bleibt
                    let v = v3.get_or_insert_with(crate::lathe3d::LatheView::new);
                    if v3_plan.as_ref() != Some(&l.plan) {
                        let keep = v3_plan.is_some();
                        *v3_plan = Some(l.plan.clone());
                        let (moves, tools) = crate::lathe3d::plan_moves(&l.plan, &l.s, &l.tools);
                        v.set_scene(Some(crate::lathe3d::Scene::new(&l.s, moves, tools)), keep);
                    }
                    let pos = l.pos as f64;
                    let a = if l.pos >= total { -1 } else { (pos - 1.0).max(0.0) as i64 };
                    let b = if l.pos >= total { 0.0 } else if l.pos != 0 { 1.0 } else { 0.0 };
                    v.set_progress(a, b);
                    v.ui(ui, size);
                } else {
                    let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    if l.fresh {
                        draw(l, ui.painter(), r);
                    }
                }
                ui.horizontal(|ui| {
                    // Abspielen/Anhalten: Zeichen der App-Symbole (play/pause), ⏸ hat in den Schriften keine Form
                    let (rr, resp) = ui.allocate_exact_size(vec2(26.0, 22.0), egui::Sense::click());
                    let col = if resp.hovered() { Color32::WHITE } else { theme::MUTED };
                    if playing.is_some() {
                        for dx in [-4.0, 4.0] {
                            ui.painter().rect_filled(Rect::from_center_size(rr.center() + vec2(dx, 0.0), vec2(3.0, 12.0)), 0.0, col);
                        }
                    } else {
                        let c = rr.center();
                        ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(-5.0, -7.0), c + vec2(7.0, 0.0), c + vec2(-5.0, 7.0)], col, Stroke::NONE));
                    }
                    if resp.on_hover_text(t("lathe.play")).clicked() {
                        if playing.is_some() {
                            *playing = None;
                        } else {
                            if l.pos >= total {
                                l.pos = 0;
                            }
                            *playing = Some(Instant::now());
                        }
                    }
                    let mut p = l.pos;
                    ui.spacing_mut().slider_width = (ui.available_width() - 230.0).max(80.0);
                    if ui.add(egui::Slider::new(&mut p, 0..=total.max(1)).show_value(false)).changed() {
                        *playing = None;
                        l.pos = p.min(total);
                    }
                    ui.label(RichText::new(l.state_text(tx)).color(theme::MUTED));
                });
                let (m, red) = l.msg();
                if !m.is_empty() {
                    // ⛔ hat in den Schriften keine Form: harte Meldungen mit × (Text sonst wie in der App)
                    ui.label(RichText::new(m.replace('⛔', "×")).color(if red { Color32::from_rgb(0xff, 0x6b, 0x6b) } else { Color32::from_rgb(0xff, 0xb4, 0x54) }));
                }
                if let Some(e) = l.plan.get("error").and_then(Value::as_str) {
                    ui.label(RichText::new(e).color(theme::WARNING));
                }
                theme::section(ui, &t("lathe.ops"));
                rolled(egui::ScrollArea::vertical().id_salt("lt-lists").max_height((high - size.y - 100.0).clamp(90.0, 260.0))).show(ui, |ui| {
                    let rows = l.ops.clone();
                    for (i, o) in rows.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            let mut on = o.on;
                            let gap = ui.spacing().item_spacing.x;
                            let indent = 150.0 + gap;
                            // Häkchen untereinander, das Werkzeug dahinter in einer Spalte
                            let hit = ui.allocate_ui_with_layout(egui::vec2(150.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_min_width(150.0);
                                crate::controls::check(ui, &mut on, &o.label).changed()
                            });
                            if hit.inner {
                                changed |= l.op_on(i, on);
                            }
                            let opts: Vec<(String, String)> = o.tools.iter().map(|(id, lb, _)| (id.clone(), lb.clone())).collect();
                            let cur = o.tools.iter().find(|x| x.2).map(|x| x.0.clone()).unwrap_or_default();
                            if let Some(v) = combo(ui, &format!("op-tool-{i}"), &cur, &opts, 170.0) {
                                changed |= l.op_tool(i, &v);
                            }
                            if let Some(mut own) = o.draw {
                                if crate::controls::check(ui, &mut own, t("lathe.boreDraw")).on_hover_text(t("lathe.boreDrawTip")).changed() {
                                    changed |= l.op_draw(i, own);
                                }
                            }
                            if let Some(size) = &o.size {
                                let mut opts = thread_sizes();
                                if !opts.iter().any(|x| x.0 == *size) {
                                    opts.insert(0, (size.clone(), t("lathe.ownSize")));
                                }
                                if let Some(v) = combo(ui, &format!("op-size-{i}"), size, &opts, 92.0) {
                                    changed |= l.op_size(i, &v);
                                }
                            }
                            for (ci, c) in o.cells.iter().enumerate() {
                                keep_together(ui, &c.label, c.w + 2.0 * gap, indent, 26.0);
                                label(ui, tx, c);
                                if let (Some(raw), _) = num_edit(ui, bufs, &format!("op-{i}-{ci}"), &c.val, c.w, false) {
                                    changed |= l.cell_in(c, &raw);
                                }
                            }
                            keep_together(ui, &o.info, if o.del { 32.0 } else { 0.0 } + gap, indent, 18.0);
                            ui.label(RichText::new(&o.info).color(theme::MUTED).small());
                            if o.del && ui.small_button("×").on_hover_text(t("lathe.remove")).clicked() {
                                changed |= l.op_del(i);
                                bufs.retain(|k, _| !k.starts_with("op-"));
                            }
                        });
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(format!("+ {}", t("lathe.op.groove"))).clicked() {
                            l.add_groove();
                            changed = true;
                        }
                        for k in latheset::MORE_OPS {
                            if ui.button(format!("+ {}", t(&format!("lathe.op.{k}")))).on_hover_text(t(&format!("lathe.add.{k}"))).clicked() {
                                tools_changed |= l.add_op(k, tx);
                                bufs.retain(|k, _| !k.starts_with("op-"));
                                changed = true;
                            }
                        }
                    });
                    egui::CollapsingHeader::new(RichText::new(t("lathe.tools")).strong()).id_salt("lt-tools").show(ui, |ui| {
                        ui.label(RichText::new(t("lathe.toolsHint")).color(theme::MUTED).small());
                        let rows = l.trows.clone();
                        for (i, x) in rows.iter().enumerate() {
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(&x.num.label).color(theme::MUTED).small());
                                if let (Some(raw), _) = num_edit(ui, bufs, &format!("tool-{i}-n"), &x.num.val, x.num.w, false) {
                                    tools_changed |= l.cell_in(&x.num, &raw);
                                }
                                let id = format!("tool-{i}-name");
                                let (ch, _) = {
                                    let eid = egui::Id::unique(("lt-name", i));
                                    let focused = crate::calcnum::typing(ui, eid);
                                    let b = bufs.entry(id.clone()).or_insert_with(|| x.name.clone());
                                    if !focused {
                                        *b = x.name.clone();
                                    }
                                    let r = ui.add(crate::theme::line(b).id(eid).desired_width(130.0).char_limit(60));
                                    (r.changed().then(|| b.clone()), ())
                                };
                                if let Some(v) = ch {
                                    tools_changed |= l.tool_text(i, "name", &v);
                                }
                                ui.label(RichText::new(&x.kind).small());
                                if let Some(h) = &x.hand {
                                    let opts: Vec<(String, String)> = ["R", "L", "N"].iter().map(|k| (k.to_string(), t(&format!("lathe.hand.{k}")))).collect();
                                    if let Some(v) = combo(ui, &format!("tool-hand-{i}"), h, &opts, 96.0) {
                                        tools_changed |= l.tool_text(i, "hand", &v);
                                    }
                                }
                                for (ci, c) in x.cells.iter().enumerate() {
                                    keep_together(ui, &c.label, c.w + 2.0 * ui.spacing().item_spacing.x, 24.0, 26.0);
                                    label(ui, tx, c);
                                    if let (Some(raw), _) = num_edit(ui, bufs, &format!("tool-{i}-{ci}"), &c.val, c.w, false) {
                                        tools_changed |= l.cell_in(c, &raw);
                                    }
                                }
                                if x.del && ui.small_button("×").on_hover_text(t("lathe.remove")).clicked() {
                                    tools_changed |= l.tool_del(i);
                                    bufs.retain(|k, _| !k.starts_with("tool-"));
                                }
                            });
                        }
                        ui.horizontal_wrapped(|ui| {
                            for k in latheset::TOOL_KINDS {
                                if ui.button(format!("+ {}", t(&format!("lathe.type.{k}")))).clicked() {
                                    l.add_tool(k, tx);
                                    tools_changed = true;
                                }
                            }
                        });
                    });
                });
            });
        });
        let can = l.ok && dirty.is_none();
        let (c, load) = crate::pagelook::footer(ui, &t("dlg.close"), &t("c3d.load"), can, |ui| {
            if crate::pagelook::button_w(ui, &t("c3d.save"), crate::pagelook::Tone::Plain, can, 100.0).clicked() {
                acts.push(Act::Save);
            }
        });
        shut |= c;
        if load {
            acts.push(Act::Load);
        }
    });
    // abspielen: alle 60 ms ein Stück weiter
    if let Some(at) = *playing {
        let total = l.total();
        if at.elapsed() >= Duration::from_millis(60) {
            let step = (js_round(total as f64 / 250.0)).max(1.0) as usize;
            l.pos = (l.pos + step).min(total);
            *playing = if l.pos >= total { None } else { Some(Instant::now()) };
        }
        ctx.request_repaint_after(Duration::from_millis(60));
    }
    if tools_changed {
        acts.push(Act::StoreTools);
        changed = true;
    }
    if changed {
        // later(): Knöpfe aus, speichern, gleich neu rechnen
        l.fresh = false;
        l.ok = false;
        l.draw_ops(tx);
        l.draw_tools(tx);
        acts.push(Act::Store);
        *dirty = Some(Instant::now());
    }
    if let Some(at) = *dirty {
        if at.elapsed() >= LATER {
            *dirty = None;
            l.refresh(shapes, tx);
        } else {
            ctx.request_repaint_after(LATER);
        }
    }
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input();
    (acts, !open || shut || esc)
}

/// 2D-Bild: Futter, Rohteil, Kontur, Bohrung, Bahnen bis zur Stelle, Achse, Reitstock, Schneide (draw in lathh.rs)
fn draw(l: &mut Lt, p: &egui::Painter, rect: Rect) {
    p.rect_filled(rect, 6.0, Color32::from_rgb(0x16, 0x16, 0x1c));
    let pos = l.pos;
    l.state_at(pos);
    let j = l.s["job"].clone();
    let r_ = n(&j, "stockD") / 2.0;
    let stick = n(&j, "stickOut");
    let z_l = -stick - 14.0;
    let z_r = n(&j, "faceAllow") + n(&j, "safeZ") + 4.0;
    // gerechnet in Bildpunkten der Fläche der App (1100 × 430), dann auf das Rechteck verkleinert
    let (cw, chh) = (1100.0f64, 430.0f64);
    let sc = (rect.width() as f64 / cw).min(rect.height() as f64 / chh);
    let corner = rect.center() - vec2((cw * sc / 2.0) as f32, (chh * sc / 2.0) as f32);
    let safe_x = n(&j, "safeX");
    let k = ((cw - 30.0) / (z_r - z_l)).min((chh - 20.0) / (2.0 * (r_ + safe_x + 4.0)));
    let x = |z: f64| 15.0 + (z - z_l) * k + (cw - 30.0 - (z_r - z_l) * k).max(0.0) / 2.0;
    let y = |r: f64| chh / 2.0 - r * k;
    let at = |a: f64, b: f64| -> Pos2 { pos2(corner.x + (a * sc) as f32, corner.y + (b * sc) as f32) };
    let rc = |x0: f64, y0: f64, w: f64, h: f64| Rect::from_two_pos(at(x0, y0), at(x0 + w, y0 + h));
    let p = p.with_clip_rect(rect);
    // Futter und Sperrbereich davor
    p.rect_filled(rc(x(z_l), y(r_ + 8.0), x(-stick) - x(z_l), (2.0 * r_ + 16.0) * k), 0.0, Color32::from_rgb(0x4a, 0x4a, 0x55));
    p.rect_filled(rc(x(-stick), y(r_ + safe_x), n(&j, "margin") * k, 2.0 * (r_ + safe_x) * k), 0.0, Color32::from_rgba_unmultiplied(255, 80, 80, 31));
    let grid = &l.plan["grid"];
    let (gz0, gh, gn) = (grid["z0"].as_f64().unwrap_or(0.0), grid["h"].as_f64().unwrap_or(1.0), grid["n"].as_u64().unwrap_or(0) as usize);
    let Some(c) = l.cache.clone() else { return };
    let get = |a: &[Option<f64>], i: usize| a.get(i).copied().flatten().unwrap_or(f64::NAN);
    // Rohteil: je Spalte der größte Radius (als Balken, gleiche Fläche wie der Umriss der App)
    let step = ((0.4 / k / gh).floor()).max(1.0) as usize;
    let mut i = 0;
    while i < gn {
        let mut m = -1.0f64;
        for q in i..gn.min(i + step) {
            let v = get(&c.s, q);
            if v > m {
                m = v;
            }
        }
        if m > 0.005 {
            let z = gz0 + i as f64 * gh;
            p.rect_filled(Rect::from_two_pos(at(x(z), y(m)), at(x(z + step as f64 * gh), y(-m))), 0.0, Color32::from_rgb(0x8f, 0x9b, 0xb0));
        }
        i += step;
    }
    // Kontur
    let profile: Vec<Option<f64>> = l.plan["profile"].as_array().into_iter().flatten().map(Value::as_f64).collect();
    let part_len = l.plan["partLen"].as_f64().unwrap_or(0.0);
    for sg in [1.0, -1.0] {
        let mut line: Vec<Pos2> = vec![];
        for i in 0..gn {
            let z = gz0 + i as f64 * gh;
            let pv = get(&profile, i);
            if z < -part_len - 1e-6 || pv < 0.0 || pv.is_nan() {
                if line.len() > 1 {
                    p.add(egui::Shape::line(std::mem::take(&mut line), Stroke::new(2.0, Color32::from_rgb(0x34, 0xd1, 0x7b))));
                }
                line.clear();
                continue;
            }
            line.push(at(x(z), y(sg * pv)));
        }
        if line.len() > 1 {
            p.add(egui::Shape::line(line, Stroke::new(2.0, Color32::from_rgb(0x34, 0xd1, 0x7b))));
        }
    }
    let dd = c.drill[0];
    if let Some(b) = &c.b {
        // Bohrung je Spalte: der kleinste Halbmesser, dahinter dunkel wie der Hintergrund
        let mut i = 0;
        while i < gn {
            let e = gn.min(i + step);
            let solid = (i..e).any(|q| get(&c.s, q) > 0.005);
            let m = b.get(i..e).map_or(0.0, |v| v.iter().fold(f64::INFINITY, |m, v| m.min(*v)));
            if solid && m > 0.005 && m.is_finite() {
                let z = gz0 + i as f64 * gh;
                p.rect_filled(Rect::from_two_pos(at(x(z), y(m)), at(x(z + step as f64 * gh), y(-m))), 0.0, Color32::from_rgb(0x2a, 0x2b, 0x36));
            }
            i = e;
        }
    } else if dd != 0.0 && !dd.is_nan() {
        let dz = c.drill[1];
        p.rect_filled(rc(x(dz), y(dd / 2.0), x(n(&j, "faceAllow")) - x(dz), dd * k), 0.0, Color32::from_rgb(0x16, 0x16, 0x1c));
    }
    // Bahnen bis zur Stelle
    let mut cnt = 0usize;
    'runs: for run in l.plan["runs"].as_array().into_iter().flatten() {
        let (mut az, mut ar) = (n(&j, "faceAllow") + n(&j, "safeZ"), r_ + safe_x);
        for m in run["moves"].as_array().into_iter().flatten() {
            let was = cnt;
            cnt += 1;
            if was >= pos && pos > 0 {
                break 'runs;
            }
            let col = if m["rapid"] == true { Color32::from_rgba_unmultiplied(255, 170, 60, 89) } else { Color32::from_rgba_unmultiplied(54, 179, 255, 191) };
            let (mz, mr) = (n(m, "z"), n(m, "r"));
            p.line_segment([at(x(az), y(ar)), at(x(mz), y(mr))], Stroke::new(1.0, col));
            az = mz;
            ar = mr;
        }
    }
    p.extend(egui::Shape::dashed_line(&[at(x(z_l), y(0.0)), at(x(z_r), y(0.0))], Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 102)), 12.0 * sc as f32, 5.0 * sc as f32));
    if j["tailOn"] == true {
        let (tz, td) = (n(&j, "tailZ"), n(&j, "tailD"));
        p.rect_filled(rc(x(tz), y(td / 2.0), (x(z_r) - x(tz)).max(8.0), td * k), 0.0, Color32::from_rgba_unmultiplied(255, 80, 80, 128));
    }
    let total = l.total();
    if let (Some((tz, tr, run)), true) = (c.tip, pos < total) {
        let ri = l.plan["runs"][run]["tool"].as_u64().unwrap_or(0) as usize;
        let tl = l.tools.get(ri).cloned().unwrap_or(Value::Null);
        let ty = s_of(&tl, "type");
        let w = match ty {
            "groove" => n(&tl, "width"),
            "drill" => n(&tl, "dia"),
            _ => (n(&tl, "nose") * 2.0).max(1.5),
        };
        let yel = Color32::from_rgb(0xff, 0xd2, 0x3c);
        if ty == "drill" {
            p.rect_filled(rc(x(tz), y(w / 2.0), 14.0 * k, w * k), 0.0, yel);
        } else if ty == "groove" {
            p.rect_filled(rc(x(tz), y(tr) - 12.0 * k, w * k, 12.0 * k), 0.0, yel);
        } else if ["bore", "thread", "threadIn"].contains(&ty) {
            // Schneide wie gerechnet (lathemesh.rs); innen zeigt sie von der Mitte weg und sitzt an einer Stange
            let inside = ty != "thread";
            let (d, sg) = (if inside { n(&tl, "dia") } else { 16.0 }, if inside { 1.0 } else { -1.0 });
            let deep = if inside { d * 0.45 } else { 7.0 };
            let o = crate::lathemesh::outline_of(&tl);
            let pts: Vec<Pos2> = o.iter().map(|q| at(x(tz + q[0].min(8.0)), y(tr) + sg * q[1].min(deep) * k)).collect();
            if inside {
                let left = o.iter().fold(0.0f64, |m, q| m.min(q[0])) + 0.5;
                p.rect_filled(rc(x(tz + left), y(tr) + d * 0.12 * k, (n(&tl, "reach") + 6.0) * k, d * 0.76 * k), 0.0, Color32::from_rgb(0x6d, 0x72, 0x80));
            }
            p.add(egui::Shape::convex_polygon(pts, yel, Stroke::NONE));
        } else {
            let d = if s_of(&tl, "hand") == "L" { -1.0 } else { 1.0 };
            let pts = vec![at(x(tz), y(tr)), at(x(tz), y(tr) - 8.0 * k), at(x(tz + d * 7.0), y(tr) - 8.0 * k), at(x(tz + d * w), y(tr))];
            p.add(egui::Shape::convex_polygon(pts, yel, Stroke::NONE));
        }
    }
}

impl LatheWin {
    /// Szene für ein Bild: in 3D an der Stelle 0 … 1 (lookscene.rs)
    pub(crate) fn look(&mut self, at: f64, on3d: bool, down: Option<f32>) {
        self.on3d = on3d;
        self.down = down;
        if let Some(l) = &mut self.lt {
            l.pos = (l.total() as f64 * at.clamp(0.0, 1.0)) as usize;
        }
    }
}

impl App {
    /// Aktive Formen (Vorderseite), wie das Fenster sie nimmt
    fn lathe_shapes(&self) -> Vec<Value> {
        self.project.shapes().iter().filter(|s| crate::drawlayers::made(s)).cloned().collect()
    }

    /// Dreh-Fenster öffnen (lathe_dialog_open)
    pub fn lathe_open(&mut self) {
        if self.project.bed_mode(self.project.active) != "lathe" {
            self.log(self.tx.t("lathe.onlyLathe"));
            return;
        }
        let mut lt = Lt::open(&Settings::load(), &self.tx);
        let shapes = self.lathe_shapes();
        lt.refresh(&shapes, &self.tx);
        self.lathe.lt = Some(lt);
        self.lathe.on3d = Settings::load().get(KEY3D).as_deref() == Some("1");
        self.lathe.v3 = None;
        self.lathe.v3_plan = None;
        self.lathe.bufs.clear();
        self.lathe.bad.clear();
        self.lathe.dirty = None;
        self.lathe.playing = None;
    }

    fn lathe_store(&mut self, key: &str, text: String) {
        let mut own = crate::natstore::Store::load();
        own.set(key, text);
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
    }

    /// Fenster zeichnen und ausführen
    pub fn lathe_window(&mut self, ctx: &egui::Context) {
        if self.lathe.lt.is_none() {
            return;
        }
        let shapes = self.lathe_shapes();
        let (acts, close) = lathe_ui(ctx, &self.tx, &mut self.lathe, &shapes);
        for a in acts {
            match a {
                Act::Store => {
                    let s = self.lathe.lt.as_ref().map(Lt::stored).unwrap_or_default();
                    self.lathe_store(KEY, s);
                }
                Act::StoreTools => {
                    let s = self.lathe.lt.as_ref().map(Lt::stored_tools).unwrap_or_default();
                    self.lathe_store(KEY_TOOLS, s);
                }
                Act::Store3d => {
                    let on = if self.lathe.on3d { "1" } else { "0" };
                    self.lathe_store(KEY3D, on.into());
                }
                Act::Load => self.lathe_load(),
                Act::Save => self.lathe_save(),
            }
        }
        if close {
            // setLatheSettings: aufgeräumt speichern
            if let Some(mut lt) = self.lathe.lt.take() {
                lt.close_clean();
                self.lathe_store(KEY, lt.stored());
            }
            self.lathe.playing = None;
        }
    }

    /// das Programm (rust_gcode): dieselbe Rechnung wie „G-Code speichern“; ohne Programm steht der Grund im Protokoll
    fn lathe_gcode(&mut self) -> Option<String> {
        let blocked = self.lathe.lt.as_ref().is_none_or(Lt::blocked);
        if blocked {
            return None;
        }
        let made = gcodeother::lathe(&self.lathe_shapes(), &Settings::load(), &self.tx);
        if made.gcode.is_none() {
            let w = made.warnings.first().cloned().unwrap_or_else(|| self.tx.t("lathe.nothing"));
            self.log(plain(&w));
        }
        made.gcode
    }

    /// „Als Auftrag laden“: nur bereitlegen (run.rs prüft beim Start und fragt vorher nach der Drehbank)
    fn lathe_load(&mut self) {
        let Some(text) = self.lathe_gcode() else { return };
        let st = Settings::load();
        let name = self.tx.t("lathe.title");
        let inp = crate::run::LoadIn {
            text: &text,
            name: &name,
            mode: "lathe",
            print: crate::run::fingerprint(&self.project),
            s_max: crate::gcode::laser_s_max(&st, &self.tx),
            spin: crate::spindlestart::Setting::default(),
            rotary: crate::gcodesteps::Rotary::load(&st).on,
            step: 0,
        };
        let (out, loaded) = self.runner.load(&mut self.link, inp, &self.tx);
        for m in out {
            self.log(m);
        }
        if let Some(t) = loaded {
            self.on_job_loaded(&name, t);
            self.log(self.tx.t("lathe.loaded"));
        }
    }

    fn lathe_save(&mut self) {
        let Some(text) = self.lathe_gcode() else { return };
        let mut d = crate::filedlg::FileDialog::new().set_title(self.tx.t("rp.saveGcode")).add_filter(self.tx.t("stream.dlgFilter"), &["gcode", "nc", "ngc", "tap"]).set_file_name("turning.gcode");
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(p) = d.save_file() else { return };
        let msg = match std::fs::write(&p, text.as_bytes()) {
            Ok(()) => self.tx.tv("gcw.saved", &[("p", p.display().to_string())]),
            Err(e) => self.tx.tv("gcw.saveError", &[("e", e.to_string())]),
        };
        self.log(msg);
    }

    /// Drehbank-Bereich im Reiter „Objekt“ (lathePanel): Hinweis, Fenster öffnen, Auswahl übernehmen, Übersicht
    pub fn lathe_panel(&mut self, ui: &mut egui::Ui) {
        let t = self.tx.t("lathe.title");
        crate::rpsect::show(ui, "lathe.title", &t, true, |ui| self.lathe_panel_body(ui));
    }

    fn lathe_panel_body(&mut self, ui: &mut egui::Ui) {
        crate::rpsect::hint(ui, &self.tx.t("lathe.drawHint"), theme::MUTED);
        if crate::rpsect::wide_primary(ui, &mut self.icons, None, &self.tx.t("lathe.open"), true).on_hover_text(self.tx.t("lathe.openTip")).clicked() {
            self.lathe_open();
        }
        if crate::rpsect::wide(ui, &mut self.icons, None, &self.tx.t("lathe.take"), true).on_hover_text(self.tx.t("lathe.takeTip")).clicked() {
            self.lathe_take();
        }
        let shapes = self.lathe_shapes();
        let info = match &self.lathe.lt {
            Some(l) => l.info(&shapes, &self.tx),
            None => Lt::open(&Settings::load(), &self.tx).info(&shapes, &self.tx),
        };
        ui.label(RichText::new(info).color(theme::MUTED).small());
    }

    fn lathe_take(&mut self) {
        let ids: Vec<String> = self.ed.selected(&self.project).iter().filter_map(|s| s.get("id").and_then(Value::as_str).map(String::from)).collect();
        let shapes = self.lathe_shapes();
        let open = self.lathe.lt.is_some();
        let mut lt = match self.lathe.lt.take() {
            Some(l) => l,
            None => Lt::open(&Settings::load(), &self.tx),
        };
        let out = lt.take(ids, &shapes, &self.tx);
        self.lathe_store(KEY, lt.stored());
        if open {
            // offenes Fenster: gleich neu rechnen (die Kontur hat sich geändert)
            lt.refresh(&shapes, &self.tx);
            self.lathe.lt = Some(lt);
        }
        for m in out {
            self.log(plain(&m));
        }
    }
}

/// Text der Drehbank-Frage vor dem Start (latheStartOk in src/lathe/latheStart.ts), mit den gespeicherten Einstellungen
pub fn ask_text(st: &Settings, tx: &Texts) -> String {
    let s = latheset::clean(&read(st, KEY));
    let hand = s["out"]["spindle"] == "hand";
    let j = &s["job"];
    let vars = [("rpm", js_string(&j["maxRpm"])), ("d", js_string(&j["stockD"])), ("l", js_string(&j["stickOut"]))];
    let mut keys = vec!["lathe.ask.1", "lathe.ask.2", "lathe.ask.3", "lathe.ask.4"];
    if !hand {
        keys.push("lathe.ask.sel");
    }
    keys.push(if hand { "lathe.ask.hand" } else { "lathe.ask.auto" });
    if j["ops"].as_array().into_iter().flatten().any(|o| o["on"] == true && is_thread(s_of(o, "kind"))) {
        keys.push("lathe.ask.thread");
    }
    keys.iter().map(|k| format!("• {}", fill(&tx.raw(k), &vars))).collect::<Vec<_>>().join("\n")
}

impl App {
    /// Drehbank-Frage vor dem Start (run.rs Phase::LatheAsk): „Abbrechen“ ist vorgewählt; nur „Ja“ liest weiter
    pub fn lathe_ask(&mut self, ctx: &egui::Context) {
        if !matches!(self.runner.pending, Some(crate::run::Pending { phase: crate::run::Phase::LatheAsk, .. })) {
            self.lathe.ask_open = false;
            return;
        }
        let text = ask_text(&Settings::load(), &self.tx);
        let first = !self.lathe.ask_open;
        self.lathe.ask_open = true;
        let (mut open, mut ok, mut cancel) = (true, false, false);
        crate::theme::window(self.tx.t("lathe.ask.title"))
            .id(egui::Id::unique("nat-lathe-ask"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(plain(&text));
                (cancel, ok) = crate::pagelook::footer_ask(ui, &self.tx.t("dlg.cancel"), &self.tx.t("lathe.ask.ok"), first);
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        let out = if cancel || !open {
            self.runner.cancel(&mut self.link, &self.tx)
        } else if ok {
            let print = self.print_now();
            self.runner.lathe_ok(&mut self.link, &print, Instant::now(), &self.tx)
        } else {
            return;
        };
        self.lathe.ask_open = false;
        for m in out {
            self.log(m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;

    fn cases() -> Vec<Value> {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/lathe-twins.json")).expect("recorded results in native/tests/fixtures");
        serde_json::from_str(&text).unwrap()
    }
    fn digest(a: &[Option<f64>]) -> Value {
        let (mut nul, mut s, mut w) = (0, 0.0f64, 0.0f64);
        for (i, v) in a.iter().enumerate() {
            match v {
                Some(v) if v.is_finite() => {
                    s += v;
                    w += (i + 1) as f64 * v;
                }
                _ => nul += 1,
            }
        }
        js_roundtrip(json!({ "n": a.len(), "nul": nul, "s": s, "w": w }))
    }
    fn nums(v: &Value) -> Vec<Option<f64>> {
        v.as_array().into_iter().flatten().map(Value::as_f64).collect()
    }
    fn cel_js(c: &Cel) -> Value {
        json!({ "label": c.label, "val": c.val })
    }
    fn open_case(c: &Value) -> (Lt, Texts, Vec<Value>, Settings) {
        let tx = Texts::new(c["lang"].as_str().unwrap());
        let settings: HashMap<String, String> = c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
        let st = Settings::from_map(settings);
        let project = Project::parse(&c["project"].to_string()).ok().unwrap();
        let shapes: Vec<Value> = project.shapes().iter().filter(|s| !crate::project::not_shown(s)).cloned().collect();
        (Lt::open(&st, &tx), tx, shapes, st)
    }
    fn act(l: &mut Lt, a: &[Value], shapes: &[Value], tx: &Texts) -> Vec<String> {
        let s = |i: usize| a[i].as_str().unwrap_or("").to_string();
        let u = |i: usize| a[i].as_u64().unwrap_or(0) as usize;
        match a[0].as_str().unwrap() {
            "field" => {
                l.field(&s(1), &s(2));
            }
            "watt" => {
                l.field("watt", &s(1));
            }
            "tail" => l.tail(a[1] == true),
            "pick" => {
                l.pick(&s(1), &s(2));
            }
            "opOn" => {
                l.op_on(u(1), a[2] == true);
            }
            "opTool" => {
                l.op_tool(u(1), &s(2));
            }
            "opCell" => {
                if let Some(c) = l.ops.get(u(1)).and_then(|r| r.cells.get(u(2))).cloned() {
                    l.cell_in(&c, &s(3));
                }
            }
            "opDel" => {
                l.op_del(u(1));
            }
            "addGroove" => l.add_groove(),
            "toolCell" => {
                let c = l.trows.get(u(1)).and_then(|r| if u(2) == 0 { Some(r.num.clone()) } else { r.cells.get(u(2) - 1).cloned() });
                if let Some(c) = c {
                    l.cell_in(&c, &s(3));
                }
            }
            "toolName" => {
                l.tool_text(u(1), "name", &s(2));
            }
            "toolHand" => {
                l.tool_text(u(1), "hand", &s(2));
            }
            "toolDel" => {
                l.tool_del(u(1));
            }
            "addTool" => l.add_tool(&s(1), tx),
            "take" => {
                let ids = a[1].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
                return l.take(ids, shapes, tx);
            }
            other => panic!("act {other}"),
        }
        vec![]
    }

    /// ZWILLING: Einstellungen, Zeilen, Plan, Meldungen, Material und Programm wie das Dreh-Fenster der App
    #[test]
    fn twin_lathe_window_like_the_app() {
        let all = cases();
        assert!(all.len() >= 39);
        for c in &all {
            let name = c["name"].as_str().unwrap();
            let (mut l, tx, shapes, st) = open_case(c);
            let mut log = vec![];
            let mut stored: Option<String> = None;
            let mut stored_tools: Option<String> = None;
            for a in c.get("acts").and_then(Value::as_array).into_iter().flatten() {
                let a = a.as_array().unwrap();
                log.extend(act(&mut l, a, &shapes, &tx));
                stored = Some(l.stored());
                if ["toolCell", "toolName", "toolHand", "toolDel", "addTool"].contains(&a[0].as_str().unwrap()) {
                    stored_tools = Some(l.stored_tools());
                }
                l.draw_tools(&tx);
                l.draw_ops(&tx);
                stored = Some(l.stored()).filter(|_| stored.is_some());
            }
            assert_eq!(log, c["log"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>(), "{name}: log");
            l.refresh(&shapes, &tx);
            assert_eq!(l.s, c["s"], "{name}: settings");
            assert_eq!(Value::Array(l.tools.clone()), c["tools"], "{name}: tools");
            let ops: Vec<Value> = l
                .ops
                .iter()
                .map(|o| {
                    json!({ "on": o.on, "label": o.label, "tools": o.tools.iter().map(|(id, lb, sel)| json!({ "id": id, "label": lb, "sel": sel })).collect::<Vec<_>>(),
                        "cells": o.cells.iter().map(cel_js).collect::<Vec<_>>(), "info": o.info, "del": o.del })
                })
                .collect();
            assert_eq!(Value::Array(ops), c["opRows"], "{name}: op rows");
            let trows: Vec<Value> = l
                .trows
                .iter()
                .map(|x| {
                    json!({ "num": { "label": x.num.label, "val": x.num.val, "lo": jv(x.num.lo), "hi": jv(x.num.hi) }, "name": x.name, "type": x.kind, "hand": x.hand,
                        "cells": x.cells.iter().map(cel_js).collect::<Vec<_>>(), "del": x.del })
                })
                .collect();
            assert_eq!(Value::Array(trows), c["toolRows"], "{name}: tool rows");
            let (m, red) = l.msg();
            assert_eq!(json!([m, if red { "red" } else { "amber" }]), c["msg"], "{name}: msg");
            assert_eq!(l.ok, c["ok"].as_bool().unwrap(), "{name}: ok");
            let total = l.total();
            assert_eq!(total as u64, c["total"].as_u64().unwrap(), "{name}: total");
            // Plan: Läufe, Meldungen, Raster, Zahlenreihen
            let p = &l.plan;
            let w = &c["plan"];
            assert_eq!(p["issues"], w["issues"], "{name}: issues");
            assert_eq!(p["grid"], w["grid"], "{name}: grid");
            assert_eq!(p["seconds"], w["seconds"], "{name}: seconds");
            assert_eq!(p["partLen"], w["partLen"], "{name}: partLen");
            for k in ["profile", "stock", "left"] {
                assert_eq!(digest(&nums(&p[k])), w[k], "{name}: {k}");
            }
            let runs = p["runs"].as_array().unwrap();
            assert_eq!(runs.len(), w["runs"].as_array().unwrap().len(), "{name}: runs");
            for (r, wr) in runs.iter().zip(w["runs"].as_array().unwrap()) {
                for k in ["op", "tool", "rpm", "passes", "rpms"] {
                    assert_eq!(r[k], wr[k], "{name}: run {k}");
                }
                let mv = r["moves"].as_array().unwrap();
                let col = |k: &str| mv.iter().map(|m| m[k].as_f64()).collect::<Vec<_>>();
                let got = json!({ "n": mv.len(), "rapid": mv.iter().filter(|m| m["rapid"] == true).count(), "z": digest(&col("z")), "r": digest(&col("r")), "feed": digest(&col("feed")) });
                assert_eq!(js_roundtrip(got), wr["moves"], "{name}: moves");
            }
            // Material und Zeile neben dem Regler an einigen Stellen (immer vom Anfang)
            for sw in c["states"].as_array().unwrap() {
                let pos = sw["pos"].as_u64().unwrap() as usize;
                l.cache = None;
                l.pos = pos;
                l.state_at(pos);
                let ca = l.cache.clone().unwrap();
                assert_eq!(digest(&ca.s), sw["s"], "{name}: material at {pos}");
                assert_eq!(js_roundtrip(json!({ "d": ca.drill[0], "z": ca.drill[1] })), sw["drill"], "{name}: drill at {pos}");
                let tip = ca.tip.map(|(z, r, run)| json!({ "z": z, "r": r, "run": run }));
                assert_eq!(js_roundtrip(json!(tip)), sw["tip"], "{name}: tip at {pos}");
                assert_eq!(ca.op, sw["op"].as_i64().unwrap(), "{name}: op at {pos}");
                assert_eq!(l.state_text(&tx), sw["text"].as_str().unwrap(), "{name}: state text at {pos}");
            }
            assert_eq!(l.blocked(), c["blocked"].as_bool().unwrap(), "{name}: blocked");
            // das Programm für Laden und Speichern: mit den gespeicherten Werten (wie das Probestück sie liest)
            let mut map: HashMap<String, String> = c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
            map.insert(KEY.into(), l.stored());
            map.insert(KEY_TOOLS.into(), l.stored_tools());
            let _ = st;
            let made = gcodeother::lathe(&shapes, &Settings::from_map(map), &tx);
            assert_eq!(made.gcode.as_deref(), c["gcode"]["gcode"].as_str(), "{name}: gcode");
            assert_eq!(json!(made.warnings), c["gcode"]["warnings"], "{name}: warnings");
            assert_eq!(json!(made.notes), c["gcode"]["notes"], "{name}: notes");
            assert_eq!(l.info(&shapes, &tx), c["info"].as_str().unwrap(), "{name}: info");
            // gespeichert: was das Fenster schrieb, sonst steht noch der Wert vom Anfang da
            let before = |k: &str| c["settings"][k].as_str().map(String::from);
            assert_eq!(stored.or_else(|| before(KEY)).as_deref(), c["stored"].as_str(), "{name}: stored");
            assert_eq!(stored_tools.or_else(|| before(KEY_TOOLS)).as_deref(), c["storedTools"].as_str(), "{name}: stored tools");
            l.close_clean();
            assert_eq!(Some(l.stored()).as_deref(), c["closed"].as_str(), "{name}: closed");
        }
    }

    /// Innen ausdrehen und Gewinde über die Knöpfe: Werkzeuge kommen dazu, die Vorschau zeigt die Bohrung, und ein Programm
    /// gibt es erst, wenn die Steuerung die Spindel mitliest
    #[test]
    fn boring_and_threads_from_the_buttons() {
        for (lang, _) in crate::texts::LANGS {
            let tx = Texts::new(lang);
            let mut l = Lt::open(&Settings::from_map(HashMap::new()), &tx);
            let before = (l.stored(), l.stored_tools());
            // Welle Ø 28 × 25 (2 Einheiten je mm)
            let shapes = vec![json!({ "id": "a", "type": "polyline", "points": [{ "x": 0, "y": 0 }, { "x": 0, "y": 28 }, { "x": 50, "y": 28 }, { "x": 50, "y": 0 }] })];
            assert!(l.add_op("threadIn", &tx) && l.add_op("thread", &tx) && l.add_op("bore", &tx));
            l.draw_ops(&tx);
            l.draw_tools(&tx);
            let kinds: Vec<String> = l.ops_list().iter().map(|o| s_of(o, "kind").to_string()).collect();
            assert_eq!(kinds, ["face", "rough", "finish", "drill", "bore", "groove", "thread", "threadIn", "part"]);
            assert_eq!(l.ops[6].size.as_deref(), Some("27x3"), "largest coarse thread on Ø 30");
            assert!(!l.add_op("bore", &tx) && l.op_del(5), "the bar is there already; more than one bore can be removed");
            l.draw_ops(&tx);
            let set = |l: &mut Lt, i: usize, k: &str, v: &str| {
                let c = l.ops[i].cells.iter().find(|c| c.target == Target::Op(i, match k { "d" => "d", "pitch" => "pitch", _ => "depth" })).unwrap().clone();
                assert!(l.cell_in(&c, v), "{k} {v}");
            };
            // Bohrer Ø 12 bis 20 tief, Kernloch Ø 14,4 × 15, innen M16 × 1,5, außen Ø 28 × 1,5
            let di = l.trows.iter().position(|r| r.kind == tx.raw("lathe.type.drill")).unwrap();
            let c = l.trows[di].cells[0].clone();
            assert!(l.cell_in(&c, "12") && l.op_on(3, true));
            l.draw_ops(&tx);
            set(&mut l, 3, "depth", "20");
            set(&mut l, 4, "d", "14.4");
            set(&mut l, 6, "d", "28");
            set(&mut l, 6, "pitch", "1.5");
            assert!(l.op_size(7, "16x1.5"));
            l.draw_ops(&tx);
            assert!(l.ops.iter().all(|o| !o.info.contains('{')) && l.ops[7].info.contains("14.38"), "{}", l.ops[7].info);
            l.refresh(&shapes, &tx);
            assert_eq!(l.hard.len(), 2, "{:?} {:?}", l.hard, l.soft);
            assert!(l.hard.iter().all(|h| h.ends_with(&tx.raw("lathe.err.threadSync"))));
            l.sync(true);
            l.refresh(&shapes, &tx);
            assert!(l.ok && l.hard.is_empty(), "{:?}", l.hard);
            // Vorschau: nach allem ist die Bohrung innen weiter, am Anfang voll
            l.state_at(0);
            assert!(l.cache.as_ref().unwrap().b.as_ref().unwrap().iter().all(|b| *b == 0.0));
            l.state_at(l.total());
            let b = l.cache.as_ref().unwrap().b.clone().unwrap();
            let most = b.iter().fold(0.0f64, |m, v| m.max(*v));
            assert!((7.9..8.2).contains(&most), "bottom of the M16 thread: {most}");
            let map = HashMap::from([(KEY.to_string(), l.stored()), (KEY_TOOLS.to_string(), l.stored_tools())]);
            let st = Settings::from_map(map);
            let made = gcodeother::lathe(&shapes, &st, &tx);
            let g = made.gcode.expect("a program");
            assert!(g.lines().filter(|l| l.starts_with("G33 ")).count() > 10 && g.is_ascii());
            assert!(ask_text(&st, &tx).contains(&tx.raw("lathe.ask.thread")));
            // Fenster zeichnen, 2D und 3D, mitten in jeder Bearbeitung
            let mut w = LatheWin { lt: Some(l), ..Default::default() };
            let ctx = egui::Context::default();
            for k in 0..12 {
                let l = w.lt.as_mut().unwrap();
                l.pos = l.total() * k / 12;
                w.on3d = k % 3 == 0;
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1500.0, 1000.0))), ..Default::default() };
                let _ = ctx.run_ui(input, |ui| {
                    let (acts, close) = lathe_ui(ui.ctx(), &tx, &mut w, &shapes);
                    assert!(acts.is_empty() && !close);
                });
            }
            // alles wieder weg: gespeichert ist dasselbe wie vorher, nur die Werkzeuge bleiben
            let mut l = w.lt.take().unwrap();
            for i in [7, 6, 4] {
                assert!(l.op_del(i));
            }
            l.sync(false);
            l.op_on(3, false);
            l.draw_ops(&tx);
            assert_ne!(l.stored_tools(), before.1);
            let old: Value = serde_json::from_str(&before.0).unwrap();
            assert_eq!(l.s["out"], old["out"]);
            assert_eq!(l.s["job"]["ops"].as_array().unwrap().len(), old["job"]["ops"].as_array().unwrap().len());
        }
    }

    /// Loch im Rohteil und größter Vorschub: stehen nur im Projekt, wenn sie von der Vorgabe abweichen
    #[test]
    fn new_fields_only_when_they_matter() {
        let tx = Texts::new("de");
        let mut l = Lt::open(&Settings::from_map(HashMap::new()), &tx);
        let before = l.stored();
        assert_eq!((l.field_val("holeD"), l.field_val("threadFeed")), ("0".into(), "500".into()));
        assert_eq!(l.field("holeD", "12"), (true, true));
        assert_eq!(l.field("threadFeed", "800"), (true, true));
        assert_eq!(l.field("threadFeed", "5"), (false, false));
        assert_eq!((l.field_val("holeD"), l.field_val("threadFeed")), ("12".into(), "800".into()));
        l.field("holeD", "0");
        l.field("threadFeed", "500");
        assert_eq!(l.stored(), before);
        let sizes = thread_sizes();
        assert!(sizes.contains(&("10x1.5".into(), "M10".into())) && sizes.contains(&("10x1.25".into(), "M10 × 1.25".into())));
    }

    #[test]
    fn parse_float_like_javascript() {
        assert_eq!(parse_float("0,3"), 0.0);
        assert_eq!(parse_float(" 12.5mm"), 12.5);
        assert!(parse_float("abc").is_nan());
        assert!(parse_float("inf").is_nan());
        assert_eq!(parse_float("-Infinity"), f64::NEG_INFINITY);
        assert_eq!(parse_float("1e3"), 1000.0);
        assert_eq!(parse_float("1e"), 1.0);
        assert_eq!(parse_float("-.5"), -0.5);
    }

    /// Fenster ohne Bildschirm zeichnen: keine Panik; eine Eingabe macht Laden/Speichern grau, bis neu gerechnet ist
    #[test]
    fn the_window_draws_and_waits_before_refresh() {
        let all = cases();
        let c = all.iter().find(|c| c["name"] == "everything").unwrap();
        let (mut l, tx, shapes, _) = open_case(c);
        l.refresh(&shapes, &tx);
        assert!(l.ok && !l.blocked());
        let mut w = LatheWin { lt: Some(l), ..Default::default() };
        let ctx = egui::Context::default();
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1500.0, 1000.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                let (acts, close) = lathe_ui(ui.ctx(), &tx, &mut w, &shapes);
                assert!(acts.is_empty() && !close);
            });
        }
        let l = w.lt.as_mut().unwrap();
        assert!(l.field("stockD", "40").1);
        l.fresh = false;
        assert!(l.blocked());
        l.refresh(&shapes, &tx);
        assert!(!l.blocked());
        // Mittelstellung: die Schneide wird gezeichnet
        l.pos = l.total() / 2;
        let mut w = LatheWin { lt: w.lt.take(), ..Default::default() };
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1500.0, 1000.0))), ..Default::default() };
        let _ = ctx.run_ui(input, |ui| {
            let _ = lathe_ui(ui.ctx(), &tx, &mut w, &shapes);
        });
        assert!(w.lt.as_ref().unwrap().cache.as_ref().unwrap().tip.is_some());
    }

    #[test]
    fn every_language_has_the_lathe_texts() {
        let keys = [
            "lathe.title", "lathe.intro", "lathe.stock", "lathe.spindle", "lathe.machine", "lathe.allow", "lathe.ops", "lathe.tools", "lathe.toolsHint", "lathe.play",
            "lathe.remove", "lathe.open", "lathe.openTip", "lathe.take", "lathe.takeTip", "lathe.drawHint", "lathe.loaded", "lathe.onlyLathe", "lathe.ask.title",
            "lathe.ask.ok", "c3d.load", "c3d.save", "dlg.close", "nat.notYet",
        ];
        for (lang, _) in crate::texts::LANGS {
            let t = Texts::new(lang);
            let missing: Vec<&str> = keys.iter().copied().filter(|k| !t.has(k)).collect();
            assert!(missing.is_empty(), "{lang}: {missing:?}");
        }
    }
}
