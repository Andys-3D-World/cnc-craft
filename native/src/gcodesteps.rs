//! DREHACHSE UND ZWEISEITIG FRÄSEN im G-Code des Probestücks – wie src/rotary.ts (Einstellung, Prüfung, Schritt
//! „Drehachse“ für gcode_finish, Hinweise danach) und src/twoSidedJob.ts (Programm einer Seite: Kopfzeilen, Passstifte,
//! Zwiebelhaut-Material, Hinweise). Gerechnet wird mit den Rust-Modulen der App (rotarystock.rs, rotarywrap.rs über
//! gcodefinish.rs, twosidedjob.rs); hier stehen nur Einstellungen, Texte und die Reihenfolge wie im Fenster.
use crate::jobtext;
use crate::rotarystock::{self, RotaryStock};
use crate::settings::Settings;
use crate::texts::Texts;
use serde_json::{json, Value};
use std::collections::HashMap;

/// t(key, params) / tMm(key, params) in Millimetern: Text wie gespeichert, Platzhalter der Reihe nach
fn tp(tx: &Texts, key: &str, params: &[(&str, String)]) -> String {
    jobtext::fill(&tx.raw(key), params)
}

/// +v.toFixed(d) als Text
fn fixed_num(v: f64, d: usize) -> String {
    crate::jsmath::js_num(crate::jsmath::to_fixed(v, d).parse::<f64>().unwrap_or(f64::NAN))
}

/// `text.replace(/\s*\(.*\)\s*/, "")`: der erste Klammer-Teil samt Leerraum davor und danach
fn no_brackets(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let Some(open) = c.iter().position(|&x| x == '(') else { return s.to_string() };
    let Some(close) = c.iter().rposition(|&x| x == ')').filter(|&i| i > open) else { return s.to_string() };
    let ws = |x: char| x.is_whitespace() || x == '\u{feff}';
    let mut a = open;
    while a > 0 && ws(c[a - 1]) {
        a -= 1;
    }
    let mut b = close + 1;
    while b < c.len() && ws(c[b]) {
        b += 1;
    }
    c[..a].iter().chain(&c[b..]).collect()
}

/// Einstellung der Drehachse (cnc_craft_rotary, gelesen wie beim Laden von rotary.ts)
#[derive(Debug, Clone)]
pub struct Rotary {
    pub on: bool,
    axis: String,
    kind: String,
    diameter: f64,
    roller_dia: f64,
    mm_per_rot: f64,
    pub(crate) along: String,
    pub(crate) reverse: bool,
    pub(crate) stock: RotaryStock,
}

impl Rotary {
    pub fn load(st: &Settings) -> Rotary {
        let mut r = Rotary {
            on: false,
            axis: "y".into(),
            kind: "roller".into(),
            diameter: 80.0,
            roller_dia: 30.0,
            mm_per_rot: 100.0,
            along: "x".into(),
            reverse: false,
            stock: RotaryStock { shape: "round".into(), diameter: 80.0, width: 30.0, height: 30.0, sides: 6.0, flats: 30.0, d0: 60.0, d1: 30.0, cone_len: 100.0, around: false, corner: None },
        };
        let raw = st.get("cnc_craft_rotary").map(|r| if r.is_empty() { "null".to_string() } else { r });
        let Some(s) = raw.and_then(|r| serde_json::from_str::<Value>(&r).ok()).filter(|s| s.is_object() || s.is_array()) else {
            return r;
        };
        let text = |k: &str| s.get(k).and_then(Value::as_str);
        if let Some(b) = s.get("on").and_then(Value::as_bool) {
            r.on = b;
        }
        if let Some(a) = text("axis").filter(|a| ["y", "a"].contains(a)) {
            r.axis = a.into();
        }
        if let Some(k) = text("kind").filter(|k| ["roller", "chuck"].contains(k)) {
            r.kind = k.into();
        }
        if let Some(a) = text("along").filter(|a| ["x", "y"].contains(a)) {
            r.along = a.into();
        }
        if let Some(b) = s.get("reverse").and_then(Value::as_bool) {
            r.reverse = b;
        }
        if let Some(b) = s.get("around").and_then(Value::as_bool) {
            r.stock.around = b;
        }
        if let Some(sh) = text("shape").filter(|sh| ["round", "rect", "poly", "cone"].contains(sh)) {
            r.stock.shape = sh.into();
        }
        let n = |k: &str| jobtext::js_number(s.get(k));
        r.stock.corner = Some(n("corner")).filter(|v| v.is_finite() && *v >= 0.0);
        let sides = n("sides");
        if sides.is_finite() {
            // Math.max(3, Math.min(12, Math.round(v) || 6))
            let v = crate::jsmath::js_round(sides);
            r.stock.sides = (if v == 0.0 { 6.0 } else { v }).clamp(3.0, 12.0);
        }
        for k in ["diameter", "rollerDia", "mmPerRot", "width", "height", "flats", "d0", "d1", "coneLen"] {
            let v = n(k);
            if v.is_finite() && v > 0.0 {
                match k {
                    "diameter" => {
                        r.diameter = v;
                        r.stock.diameter = v;
                    }
                    "rollerDia" => r.roller_dia = v,
                    "mmPerRot" => r.mm_per_rot = v,
                    "width" => r.stock.width = v,
                    "height" => r.stock.height = v,
                    "flats" => r.stock.flats = v,
                    "d0" => r.stock.d0 = v,
                    "d1" => r.stock.d1 = v,
                    _ => r.stock.cone_len = v,
                }
            }
        }
        r
    }

    /// Rollen gibt es nur beim Laser
    fn kind_of(&self, laser: bool) -> &str {
        if laser {
            &self.kind
        } else {
            "chuck"
        }
    }
    fn prism(&self) -> bool {
        rotarystock::is_prism(&self.stock)
    }

    /// rotaryCheck: (block, warn). `grbl` = Einstellungen der verbundenen Maschine (das Probestück spricht nur GRBL)
    pub fn check(&self, laser: bool, grbl: Option<&HashMap<String, String>>, tx: &Texts) -> (Option<String>, Option<String>) {
        if !self.on {
            return (None, None);
        }
        let shape = &self.stock.shape;
        if shape != "round" && self.kind_of(laser) == "roller" {
            return (Some(tp(tx, "rot.noRoller", &[("name", tx.raw(&format!("rot.shape.{shape}")))])), None);
        }
        if self.prism() && self.axis != "a" {
            return (Some(tx.raw("rot.prismNeedsA")), None);
        }
        let mut warn = None;
        if self.axis == "a" && grbl.is_some_and(|g| !g.is_empty() && !g.contains_key("$103")) {
            warn = Some(tx.raw("rot.aNoAxis"));
        }
        if laser && warn.is_none() && self.prism() {
            let h = rotarystock::corner_radius(&self.stock) - rotarystock::min_radius(&self.stock);
            warn = Some(tp(tx, if rotarystock::bend(&self.stock) > 0.0 { "rot.laserAround" } else { "rot.laserCorner" }, &[("h", crate::jsmath::to_fixed(h, 1))]));
        }
        if laser && warn.is_none() && shape == "cone" {
            warn = Some(tx.raw("rot.laserCone"));
        }
        (None, warn)
    }

    /// rotaryStep: Umrechnung (wrapOptions + wrapJob) und Kommentarzeilen über dem Programm
    pub fn step(&self, laser: bool, tx: &Texts) -> Value {
        let port = if self.axis == "a" {
            "A"
        } else if self.along == "y" {
            "X"
        } else {
            "Y"
        };
        let line = |key: &str, p: &[(&str, String)]| format!("({})", jobtext::ascii(&jobtext::fill(&tx.gc_raw(key), p)));
        let kind = no_brackets(&tx.gc_raw(&format!("rot.kind.{}", self.kind_of(laser))));
        let d = fixed_num(rotarystock::ref_radius(&self.stock) * 2.0, 2);
        let mut head = vec![line("rot.gcHeader", &[("d", d), ("axis", port.into()), ("kind", kind)])];
        if self.along == "y" || self.reverse {
            let dir = tx.gc_raw(if self.reverse { "rot.dirRev" } else { "rot.dirNormal" });
            head.push(line("rot.gcLayout", &[("along", self.along.to_uppercase()), ("dir", dir)]));
        }
        let shape = &self.stock.shape;
        if shape != "round" {
            let name = no_brackets(&tx.gc_raw(&format!("rot.shape.{shape}")));
            let z = if self.prism() { jobtext::fill(&tx.gc_raw("rot.gcFace"), &[("k", "1".into())]) } else { "X 0".into() };
            head.push(line("rot.gcStock", &[("name", name), ("z", z)]));
        }
        let bend = rotarystock::bend(&self.stock);
        if bend > 0.0 {
            head.push(line("rot.gcAround", &[("r", fixed_num(bend, 2))]));
        }
        if !laser {
            head.push(line("rot.gcMill", &[]));
        }
        let fs = if self.prism() { rotarystock::faces(&self.stock) } else { vec![] };
        let drive = if self.kind_of(laser) == "roller" { self.roller_dia } else { self.diameter };
        let options = json!({
            "axis": self.axis, "driveDia": drive, "partDia": self.diameter, "mmPerRot": self.mm_per_rot, "depthFeed": !laser,
            "along": self.along, "reverse": self.reverse, "input": "machine",
            "stock": { "shape": shape, "d0": self.stock.d0, "d1": self.stock.d1, "coneLen": self.stock.cone_len },
            "overrun": if laser { 15 } else { 5 }, "laser": laser,
            "faces": fs.iter().map(|f| json!({ "k": f.k, "width": f.width, "apothem": f.apothem, "angle": f.angle, "end": f.end, "center": f.center })).collect::<Vec<_>>(),
            "cornerRadius": if self.prism() { rotarystock::corner_radius(&self.stock) } else { 0.0 },
            "bend": Some(bend).filter(|b| *b > 0.0),
            "faceLabels": fs.iter().map(|f| jobtext::ascii(&jobtext::fill(&tx.gc_raw("rot.gcFace"), &[("k", crate::jsmath::js_num(f.k + 1.0))]))).collect::<Vec<_>>(),
        });
        json!({ "options": options, "head": head })
    }

    /// rotaryNotes: Hinweise nach dem Umrechnen; Some = das umgerechnete Programm, None = keins
    pub fn notes(&self, used: &[Value], laser: bool, r: Option<&Value>, grbl: Option<&HashMap<String, String>>, tx: &Texts, warnings: &mut Vec<String>) -> Option<String> {
        let (block, warn) = self.check(laser, grbl, tx);
        if let Some(b) = block {
            warnings.insert(0, b);
            return None;
        }
        if let Some(w) = warn {
            warnings.push(w);
        }
        let boxes: Vec<Option<rotarystock::FitBox>> = used
            .iter()
            .map(|s| {
                crate::shapes::shape_bounds(s).and_then(|b| serde_json::from_value(json!({ "minX": b.min_x, "minY": b.min_y, "maxX": b.max_x, "maxY": b.max_y })).ok())
            })
            .collect();
        let (outside, across, beyond) = rotarystock::fit(&self.stock, self.along == "y", &boxes);
        if outside > 0 {
            let c = crate::jsmath::to_fixed(rotarystock::perimeter(&self.stock), 1);
            warnings.push(tp(tx, "rot.outside", &[("n", outside.to_string()), ("c", c)]));
        }
        if across > 0 {
            warnings.push(tp(tx, "rot.acrossFaces", &[("n", across.to_string())]));
        }
        if beyond > 0 {
            warnings.push(tp(tx, "rot.coneBeyond", &[("n", beyond.to_string()), ("l", crate::jsmath::js_num(self.stock.cone_len))]));
        }
        if !laser {
            // tiefer als bis zur Mitte geht auf dem Zylinder nicht: Math.max(0, ...|Number(millingDepth) || 0|)
            let mut deep = 0.0f64;
            // auf dem Boden einer Tasche oder mit eigener Starthöhe geht es ab dort hinunter
            for (s, down) in used.iter().zip(crate::twosidedjob::start_depths(used)) {
                let d = jobtext::js_number(s.get("millingDepth"));
                let d = if d.is_nan() { 0.0 } else { d.abs() + down };
                deep = deep.max(d);
            }
            let min_r = rotarystock::min_radius(&self.stock);
            if deep >= min_r {
                warnings.push(tp(tx, "rot.tooDeep", &[("d", crate::jsmath::js_num(deep)), ("r", fixed_num(min_r, 2))]));
            }
        }
        if let Some(e) = r.and_then(|r| r.get("rotaryError")).filter(|e| e.is_object()) {
            let line = e.get("line").map(jobtext::js_string).unwrap_or_default();
            warnings.insert(0, tp(tx, &format!("rot.err.{}", e.get("error").and_then(Value::as_str).unwrap_or("")), &[("n", line)]));
        }
        r.filter(|r| r.get("rotary") == Some(&Value::Bool(true))).and_then(|r| r["gcode"].as_str().map(String::from))
    }
}

// ------------------------------------------------------------------ zweiseitig fräsen

/// Programm einer Seite (TwoSidedJob): Kopfzeilen, Löcher der Passstifte, Material unter den Schnitten mit Zwiebelhaut
/// (Kennung → mm), Hinweise
pub struct Two {
    pub header: String,
    pub pins: Vec<Value>,
    pub stock_under: Value,
    pub warnings: Vec<String>,
}

/// Text aus Rust ({ "$t": Schlüssel, "p": { … } } oder schon Text) in der Sprache der Oberfläche (say in twoSidedJob.ts)
pub(crate) fn say(tx: &Texts, w: &Value) -> String {
    say_in(tx, w, false)
}

/// Wie `say`, aber für G-Code-Kommentare (bei Chinesisch englisch)
fn say_gcode(tx: &Texts, w: &Value) -> String {
    say_in(tx, w, true)
}

fn say_in(tx: &Texts, w: &Value, gcode: bool) -> String {
    if let Some(s) = w.as_str() {
        return s.to_string();
    }
    let key = w.get("$t").and_then(Value::as_str).unwrap_or("");
    let Some(p) = w.get("p").and_then(Value::as_object) else { return if gcode { tx.gc_raw(key) } else { tx.raw(key) } };
    let params: Vec<(String, String)> = p
        .iter()
        .map(|(k, v)| {
            let text = if v.is_object() && v.get("$t").is_some() { say_in(tx, v, gcode) } else { jobtext::js_string(v) };
            (k.clone(), text)
        })
        .collect();
    let refs: Vec<(&str, String)> = params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    jobtext::fill(&if gcode { tx.gc_raw(key) } else { tx.raw(key) }, &refs)
}

/// Vorderseite (das Probestück zeigt immer sie): two_sided_job „job“ mit beiden Seiten und den Werkzeugen
pub fn two_sided(setup: &Value, front: &[Value], back: &[Value], side: &str, bed: [f64; 2], lib: &[Value], active: Option<usize>, tx: &Texts) -> Result<Two, String> {
    // bedSizeMm: parseFloat(Feld) || 300 / 200
    let (w, h) = (if bed[0].is_finite() && bed[0] != 0.0 { bed[0] } else { 300.0 }, if bed[1].is_finite() && bed[1] != 0.0 { bed[1] } else { 200.0 });
    let a = crate::gcode::js_roundtrip(json!({
        "op": "job", "setup": setup, "front": front, "back": back, "bed": { "w": w, "h": h },
        "lib": lib, "libLen": lib.len(), "active": active, "side": side,
    }));
    let r = crate::twosidedjob::run(&a)?;
    let header = r["header"].as_array().map(Vec::as_slice).unwrap_or(&[]).iter().map(|x| format!("({})\n", jobtext::ascii(&say_gcode(tx, x)))).collect();
    let mut under = serde_json::Map::new();
    for e in r["stockUnder"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        if let (Some(id), Some(v)) = (e.get(0), e.get(1)) {
            under.insert(jobtext::js_string(id), v.clone());
        }
    }
    Ok(Two {
        header,
        pins: r["pins"].as_array().cloned().unwrap_or_default(),
        stock_under: Value::Object(under),
        warnings: r["warnings"].as_array().map(Vec::as_slice).unwrap_or(&[]).iter().map(|x| say(tx, x)).collect(),
    })
}

/// Formen der verdeckten Seite des Bettes so, wie die App sie hält (load_beds: „side“ entfernt); ohne Rückseiten-Ansicht die Rückseite
pub fn back_shapes(all: &[Value]) -> Vec<Value> {
    all.iter()
        .filter(|s| crate::project::on_back(s) && !crate::drawlayers::hidden(s) && !crate::drawlayers::off(s))
        .map(|s| {
            let mut s = s.clone();
            if let Some(o) = s.as_object_mut() {
                o.remove("side");
            }
            s
        })
        .collect()
}

/// Schlüssel der Texte (Test: in jeder Sprache vorhanden)
#[cfg(test)]
const KEYS: &[&str] = &["rot.noRoller", "rot.prismNeedsA", "rot.aNoAxis", "rot.laserCorner", "rot.laserCone", "rot.gcHeader", "rot.gcLayout", "rot.gcStock", "rot.gcMill",
    "rot.gcFace", "rot.gcAround", "rot.laserAround", "rot.err.crossing", "rot.dirRev", "rot.dirNormal", "rot.outside", "rot.acrossFaces", "rot.coneBeyond", "rot.tooDeep", "rot.kind.roller", "rot.kind.chuck", "ko.rotary"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brackets_go_like_the_regex() {
        assert_eq!(no_brackets("Rollen (Laser)"), "Rollen");
        assert_eq!(no_brackets("a (b) c (d) e"), "ae");
        assert_eq!(no_brackets("ohne"), "ohne");
        assert_eq!(no_brackets("nur ( auf"), "nur ( auf");
    }

    #[test]
    fn rotary_settings_are_cleaned_like_the_app() {
        let st = |v: &str| Settings::from_map([("cnc_craft_rotary".to_string(), v.to_string())].into_iter().collect());
        let r = Rotary::load(&st(r#"{"on":true,"axis":"b","sides":"0","diameter":"50","rollerDia":-3,"shape":"poly"}"#));
        assert!(r.on && r.axis == "y" && r.stock.sides == 6.0 && r.diameter == 50.0 && r.roller_dia == 30.0 && r.stock.shape == "poly");
        assert_eq!(Rotary::load(&st(r#"{"sides":20.6}"#)).stock.sides, 12.0);
        assert!(!Rotary::load(&st("[1]")).on);
        let tx = Texts::new("en");
        // Vieleck braucht eine A-Achse
        assert_eq!(r.check(false, None, &tx).0, Some(tx.raw("rot.prismNeedsA")));
        for (l, _) in crate::texts::LANGS {
            let t = Texts::new(l);
            assert!(KEYS.iter().all(|k| t.has(k)), "{l}");
        }
    }
}
