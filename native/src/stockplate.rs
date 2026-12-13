//! MATERIAL-PLATTE (Rohteil) WIE src/stock.ts: Größe, Lage, Dicke, verbrauchte Fläche, Markieren aus dem G-Code,
//! Zurücknehmen, neue Platte, Reststücke (Speicherstand). Gerechnet wird mit der Rust-Rechnung der App (stockgrid.rs:
//! Raster, Lesen, Lage, Markieren; remnants.rs: Reststück-Liste). Gespeichert wird wie `save()` in stock.ts:
//! `JSON.stringify({w, h, x, y, thick, own, cell, used, jobs, undo, undos})` unter `cnc_craft_stock_{art}[_bed{n}]` –
//! hier in die Datei des Probestücks (natstore.rs), der G-Code des Probestücks (gcode.rs) liest denselben Schlüssel.
use crate::linkedcopies::js_json;
use crate::settings::Settings;
use crate::stockgrid;
use serde_json::{json, Value};

/// wie UNDO_STEPS in stock.ts
pub const UNDO_STEPS: usize = 20;
pub const KEY_OPTIONS: &str = "cnc_craft_stock_options";
pub const REM_KEY: &str = "cnc_craft_remnants";

pub fn key(mode: &str, bed: usize) -> String {
    format!("cnc_craft_stock_{mode}{}", if bed > 0 { format!("_bed{bed}") } else { String::new() })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
    pub thick: f64,
    pub own: bool,
    pub cell: f64,
    pub cols: usize,
    pub rows: usize,
    pub used: Vec<u8>,
    pub jobs: Vec<Value>,
    pub undo: Option<String>,
    pub undos: Vec<String>,
}

fn num(d: &Value, k: &str) -> f64 {
    d.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}

impl Plate {
    /// Neue Platte, alles frei (blankOrNull); None = keine brauchbaren Maße
    pub fn blank(w: f64, h: f64) -> Option<Plate> {
        let p = stockgrid::plate_new(w, h);
        Plate::from_value(&p, None)
    }
    fn from_value(d: &Value, used: Option<&str>) -> Option<Plate> {
        let (cols, rows) = (d.get("cols")?.as_u64()? as usize, d.get("rows")?.as_u64()? as usize);
        let used = match used {
            Some(u) => stockgrid::decode(u, cols * rows),
            None => vec![0; cols * rows],
        };
        Some(Plate {
            w: num(d, "w"),
            h: num(d, "h"),
            x: num(d, "x"),
            y: num(d, "y"),
            thick: num(d, "thick"),
            own: d.get("own") == Some(&Value::Bool(true)),
            cell: num(d, "cell"),
            cols,
            rows,
            used,
            jobs: d.get("jobs").and_then(Value::as_array).cloned().unwrap_or_default(),
            undo: d.get("undo").and_then(Value::as_str).map(String::from),
            undos: d.get("undos").and_then(Value::as_array).map(|a| a.iter().filter_map(|u| u.as_str().map(String::from)).collect()).unwrap_or_default(),
        })
    }

    /// getStock: die gespeicherte Platte, sonst eine freie in der Größe des Arbeitsraums
    pub fn load(st: &Settings, mode: &str, bed: usize, bed_mm: [f64; 2]) -> Option<Plate> {
        if let Some(raw) = st.get(&key(mode, bed)) {
            let d = stockgrid::plate_read(&raw, UNDO_STEPS);
            if !d.is_null() {
                let used = d.get("used").and_then(Value::as_str).unwrap_or("").to_string();
                return Plate::from_value(&d, Some(&used));
            }
        }
        Plate::blank(bed_size(bed_mm[0]), bed_size(bed_mm[1]))
    }

    /// Text wie save() in stock.ts
    pub fn to_text(&self) -> String {
        let o = json!({
            "w": self.w, "h": self.h, "x": self.x, "y": self.y, "thick": self.thick, "own": self.own, "cell": self.cell,
            "used": stockgrid::encode(&self.used), "jobs": self.jobs, "undo": self.undo, "undos": self.undos,
        });
        js_json(&o)
    }

    pub fn has_used(&self) -> bool {
        self.used.iter().any(|&u| u != 0)
    }
    /// usedPercent
    pub fn percent(&self) -> f64 {
        let n: f64 = self.used.iter().map(|&u| u as f64).sum();
        if self.used.is_empty() {
            0.0
        } else {
            (n / self.used.len() as f64) * 100.0
        }
    }

    /// newPlate(w?, h?): alles frei, Lage, Dicke und „eigene Maße“ bleiben
    pub fn new_plate(&self, size: Option<(f64, f64)>) -> Option<Plate> {
        let (w, h) = size.filter(|(w, h)| *w != 0.0 && *h != 0.0 && !w.is_nan() && !h.is_nan()).unwrap_or((self.w, self.h));
        let mut s = Plate::blank(w, h)?;
        s.x = self.x;
        s.y = self.y;
        s.thick = self.thick;
        s.own = self.own;
        Some(s)
    }
    /// newOwnPlate
    pub fn new_own(&self, w: f64, h: f64) -> Option<Plate> {
        let mut s = self.new_plate(Some((w, h)))?;
        s.own = true;
        Some(s)
    }
    /// setStockPose: nur Felder in den Grenzen, danach eigene Maße
    pub fn set_pose(&mut self, p: &Value) {
        let ok = stockgrid::plate_pose(p);
        for (k, v) in ok.as_object().into_iter().flatten() {
            let v = v.as_f64().unwrap_or(0.0);
            match k.as_str() {
                "x" => self.x = v,
                "y" => self.y = v,
                _ => self.thick = v,
            }
        }
        self.own = true;
    }
    /// undoLastMark
    pub fn undo_mark(&mut self) -> bool {
        let Some(u) = self.undo.clone() else { return false };
        self.used = stockgrid::decode(&u, self.cols * self.rows);
        self.undo = self.undos.pop();
        self.jobs.pop();
        true
    }
    /// markFromGcode: Rückgabe = neu verbrauchte Fläche in Prozent
    pub fn mark(&mut self, text: &str, label: &str, width: f64, up_to: Option<f64>, mode: &str, date: &str) -> f64 {
        let before_text = stockgrid::encode(&self.used);
        let job = stockgrid::MarkJob {
            grid: stockgrid::Grid { cols: self.cols, rows: self.rows, cell: self.cell, x: self.x, y: self.y },
            before: before_text.clone(),
            text: text.to_string(),
            width,
            up_to_line: up_to,
            mode: mode.to_string(),
        };
        let r = stockgrid::mark(&job);
        let Some(u) = r.get("used").and_then(Value::as_str) else { return 0.0 };
        let marked = stockgrid::decode(u, self.cols * self.rows);
        let before = self.percent();
        if let Some(old) = self.undo.take() {
            self.undos.push(old);
            if self.undos.len() > UNDO_STEPS {
                self.undos.remove(0);
            }
        }
        self.undo = Some(before_text);
        self.used = marked;
        let after = self.percent();
        self.jobs.push(json!({ "date": date, "label": label, "percent": crate::jsmath::js_round(after * 10.0) / 10.0 }));
        if self.jobs.len() > 50 {
            self.jobs.remove(0);
        }
        after - before
    }
    /// plateSnapshot (für ein Reststück)
    pub fn snapshot(&self) -> Value {
        json!({ "w": self.w, "h": self.h, "thick": self.thick, "cell": self.cell, "used": stockgrid::encode(&self.used), "percent": self.percent() })
    }
    /// loadPlateSnapshot: None = die Daten passen nicht
    pub fn load_snapshot(&self, d: &Value, label: &str, date: &str) -> Option<Plate> {
        let mut s = Plate::blank(num(d, "w"), num(d, "h"))?;
        if s.cell != num(d, "cell") {
            return None;
        }
        s.x = self.x;
        s.y = self.y;
        let t = num(d, "thick");
        s.thick = if t.is_nan() || t == 0.0 { 0.0 } else { t };
        s.own = self.own;
        s.used = stockgrid::decode(d.get("used").and_then(Value::as_str)?, s.cols * s.rows);
        s.jobs = vec![json!({ "date": date, "label": label, "percent": s.percent() })];
        Some(s)
    }
}

/// bedMm(): parseFloat(feld || "300") || 300
fn bed_size(v: f64) -> f64 {
    if v.is_nan() || v == 0.0 {
        300.0
    } else {
        v
    }
}

/// stockOptions nach initStock (Standard margin 2, show, skipUsed)
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub margin: f64,
    pub show: bool,
    pub skip_used: bool,
}
impl Options {
    pub fn load(st: &Settings) -> Options {
        let mut o = Options { margin: 2.0, show: true, skip_used: true };
        if let Some(v) = st.json(KEY_OPTIONS) {
            let m = crate::jobtext::js_number(v.get("margin"));
            if m.is_finite() && m >= 0.0 {
                o.margin = m;
            }
            if let Some(b) = v.get("show").and_then(Value::as_bool) {
                o.show = b;
            }
            if let Some(b) = v.get("skipUsed").and_then(Value::as_bool) {
                o.skip_used = b;
            }
        }
        o
    }
    /// saveStockOptions: JSON.stringify(stockOptions)
    pub fn to_text(&self) -> String {
        js_json(&json!({ "margin": self.margin, "show": self.show, "skipUsed": self.skip_used }))
    }
}

/// cutWidthFor: Schnittbreite für das Markieren (Laser 0,3; Plasma größter Spalt; Fräse größtes Werkzeug)
pub fn cut_width(mode: &str, shape_widths: &[f64], all_widths: &[f64]) -> f64 {
    if mode == "laser" {
        return 0.3;
    }
    let pick = |l: &[f64]| l.iter().copied().filter(|v| !v.is_nan()).fold(0.0, f64::max);
    let mut d = pick(shape_widths);
    if d == 0.0 {
        d = pick(all_widths);
    }
    if mode == "plasma" {
        0.5f64.max(d)
    } else {
        0.5f64.max(if d == 0.0 { 3.0 } else { d })
    }
}

/// Datum wie Date.toISOString()
pub fn now_iso() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let (secs, ms) = (d.as_secs() as i64, d.subsec_millis());
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{ms:03}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Date.parse(s) ist eine Zahl (für die Reststück-Liste): Datum im ISO-Format
pub fn date_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10 && b[4] == b'-' && b[7] == b'-' && s[..4].chars().all(|c| c.is_ascii_digit())
}
/// localeCompare (vereinfacht: ohne Groß/Klein, dann genau)
pub fn locale_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

// ------------------------------------------------------------------ Einstich-Zähler (pierceCount.ts)
pub const PIERCE_KEY: &str = "cnc_craft_plasma_pierces";

/// loadPierces: Anzahl, Erinnerung ab, seit (Datum oder "")
#[derive(Clone, Debug, PartialEq)]
pub struct Pierces {
    pub count: f64,
    pub limit: f64,
    pub since: String,
}
/// Math.min(max, Math.max(0, Math.floor(Number(v)))), sonst 0
fn pint(v: Option<&Value>, max: f64) -> f64 {
    let n = crate::jobtext::js_number(v).floor();
    if n.is_finite() {
        max.min(0f64.max(n))
    } else {
        0.0
    }
}
impl Pierces {
    pub fn load(st: &Settings) -> Pierces {
        let d = st.get(PIERCE_KEY).and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(|v| !v.is_null()).unwrap_or(json!({}));
        let since = d.get("since").and_then(Value::as_str).filter(|s| date_ok(s)).unwrap_or("").to_string();
        Pierces { count: pint(d.get("count"), 1e9), limit: pint(d.get("limit"), 1e6), since }
    }
    pub fn to_text(&self) -> String {
        js_json(&json!({ "count": self.count, "limit": self.limit, "since": self.since }))
    }
    /// resetPierces
    pub fn reset(&self, now: &str) -> Pierces {
        Pierces { count: 0.0, limit: self.limit, since: now.to_string() }
    }
    /// setPierceLimit (parseFloat des Feldes)
    pub fn with_limit(&self, v: f64) -> Pierces {
        Pierces { count: self.count, limit: pint(Some(&json!(v)), 1e6), since: self.since.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remnants::{clean_remnants, put_remnant};

    /// ZWILLING: dieselben gespeicherten Texte wie stock.ts nach jedem Schritt (Fixture aus native/tests/stock-fixtures.ts)
    #[test]
    fn same_plate_as_stock_ts() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/stock-twins.json");
        let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(path).expect("stock-twins.json")).unwrap();
        assert!(cases.len() >= 2);
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let mode = c["mode"].as_str().unwrap();
            let bed_mm = [c["bed"][0].as_f64().unwrap(), c["bed"][1].as_f64().unwrap()];
            let mut map: std::collections::BTreeMap<String, String> =
                c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
            let date = c["date"].as_str().unwrap();
            let k = key(mode, 0);
            let mut snaps: Vec<Value> = vec![];
            for (i, step) in c["steps"].as_array().unwrap().iter().enumerate() {
                let st = Settings::from_map(map.clone().into_iter().collect());
                let mut p = Plate::load(&st, mode, 0, bed_mm).unwrap();
                let f = |k: &str| step[k].as_f64().unwrap_or(f64::NAN);
                let op = step["op"].as_str().unwrap();
                let mut ret = Value::Null;
                match op {
                    "pose" => p.set_pose(&step["p"]),
                    "newOwn" => p = p.new_own(f("w"), f("h")).unwrap(),
                    "new" => p = p.new_plate(None).unwrap(),
                    "reset" => p = Plate::blank(bed_mm[0], bed_mm[1]).unwrap(),
                    "undo" => ret = json!(p.undo_mark()),
                    "mark" => ret = json!(p.mark(step["text"].as_str().unwrap(), step["label"].as_str().unwrap(), f("width"), step["upTo"].as_f64(), mode, date)),
                    "snap" => snaps.push(p.snapshot()),
                    "loadSnap" => {
                        p = p.load_snapshot(&snaps[0], step["label"].as_str().unwrap(), date).unwrap();
                        ret = json!(true);
                    }
                    "opts" => {
                        let mut o = Options::load(&st);
                        o.margin = step["o"]["margin"].as_f64().unwrap_or(o.margin);
                        o.skip_used = step["o"]["skipUsed"].as_bool().unwrap_or(o.skip_used);
                        map.insert(KEY_OPTIONS.into(), o.to_text());
                    }
                    _ => panic!("{op}"),
                }
                if op != "opts" && op != "snap" {
                    map.insert(k.clone(), p.to_text());
                }
                let want = &step["after"];
                assert_eq!(map.get(&k).map(String::as_str), want["plate"].as_str(), "{name} step {i} {op}: plate");
                assert_eq!(map.get(KEY_OPTIONS).map(String::as_str), want["options"].as_str(), "{name} step {i} {op}: options");
                if !want["ret"].is_null() {
                    let (a, b) = (ret.as_f64().unwrap_or(f64::NAN), want["ret"].as_f64().unwrap_or(f64::NAN));
                    if ret.is_boolean() {
                        assert_eq!(ret, want["ret"], "{name} step {i} {op}: result");
                    } else {
                        assert_eq!(a.to_bits(), b.to_bits(), "{name} step {i} {op}: result {a} / app {b}");
                    }
                }
                assert_eq!(js_json(&json!(Plate::load(&Settings::from_map(map.clone().into_iter().collect()), mode, 0, bed_mm).unwrap().percent())), js_json(&want["percent"]), "{name} step {i}: percent");
            }
            // danach derselbe G-Code wie die App (die Platte wirkt auf Überspringen, Warnungen, Rohteil)
            if let Some(g) = c.get("gcode") {
                let project = crate::project::Project::parse(&c["project"].to_string()).ok().unwrap();
                let st = Settings::from_map(map.clone().into_iter().collect());
                let tx = crate::texts::Texts::new(c["lang"].as_str().unwrap());
                let job = crate::gcode::Job { project: &project, settings: &st, tx: &tx, grbl: None };
                let made = job.make().unwrap();
                assert_eq!(made.gcode.as_deref(), g["gcode"].as_str(), "{name}: G-code");
                let w: Vec<String> = serde_json::from_value(g["warnings"].clone()).unwrap();
                assert_eq!(made.warnings, w, "{name}: warnings");
            }
        }
    }

    #[test]
    fn remnant_round_trip() {
        let mut p = Plate::blank(200.0, 100.0).unwrap();
        p.thick = 4.0;
        p.mark("G0 X10 Y10\nG1 Z-1 F300\nG1 X60 Y10 F500\nG1 X60 Y60\nG1 X10 Y60\nG1 X10 Y10\n", "a", 3.0, None, "mill", "2026-01-01T00:00:00.000Z");
        let snap = p.snapshot();
        let mut r = json!({ "name": "steel", "mode": "mill" });
        for (k, v) in snap.as_object().unwrap() {
            r[k] = v.clone();
        }
        r["date"] = json!("2026-01-01T00:00:00.000Z");
        let list = put_remnant(&[], &r, &date_ok, &locale_cmp).unwrap();
        let back = clean_remnants(&serde_json::from_str(&crate::remnants::to_json(&list)).unwrap(), &date_ok);
        assert_eq!(back.len(), 1);
        let fresh = Plate::blank(300.0, 300.0).unwrap();
        let q = fresh.load_snapshot(&serde_json::from_str(&back[0].to_json()).unwrap(), "steel", "x").unwrap();
        assert_eq!((q.used.clone(), q.thick, q.w), (p.used.clone(), 4.0, 200.0));
        assert!(p.percent() > 0.0 && q.has_used());
    }

    #[test]
    fn pierces_like_pierce_count_ts() {
        let st = Settings::from_map([(PIERCE_KEY.to_string(), r#"{"count":"12.7","limit":-4,"since":"nope"}"#.to_string())].into_iter().collect());
        let p = Pierces::load(&st);
        assert_eq!(p, Pierces { count: 12.0, limit: 0.0, since: String::new() });
        assert_eq!(p.with_limit(2500.9).to_text(), r#"{"count":12,"limit":2500,"since":""}"#);
        assert_eq!(p.reset("2026-01-01T00:00:00.000Z").to_text(), r#"{"count":0,"limit":0,"since":"2026-01-01T00:00:00.000Z"}"#);
        assert_eq!(Pierces::load(&Settings::from_map(Default::default())).count, 0.0);
    }

    #[test]
    fn cut_width_like_the_app() {
        assert_eq!(cut_width("laser", &[6.0], &[]), 0.3);
        assert_eq!(cut_width("mill", &[], &[]), 3.0);
        assert_eq!(cut_width("mill", &[0.2], &[6.0]), 0.5);
        assert_eq!(cut_width("plasma", &[], &[1.6, 1.8]), 1.8);
    }
}
