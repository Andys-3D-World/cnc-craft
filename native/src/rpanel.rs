//! RECHTES FELD, REITER „OBJEKT“ WIE IN DER APP (core/src/rightpanel.rs o-edit / o-more, src-wasm/panels.rs):
//! - Fräse: Werkzeug der Auswahl bzw. Standard-Werkzeug mit Restmaterial-Werkzeug (src-ui/toolpkw.rs), Bahn-Korrektur
//!   (src/offsetModes.ts mit core/src/millmode.rs, offene Linien werden vorher verbunden wie dort), Frästiefe, Starthöhe und
//!   „Erweitert“ (Schlichtgang, Fräsrichtung, An-/Wegfahren, Trochoidal, Flöte – src-ui/propin.rs),
//! - Laser: Liste der Laser-Ebenen (src-ui/laserw.rs, layerh.rs), Plasma: Schnitte, Bearbeitung (src-ui/plasmaw.rs) und
//!   die vier Bahn-Knöpfe,
//! - Unter-Reiter „Haltestege“: Anzahl/Länge/Höhe, automatisch oder selbst gesetzt, Zwiebelhaut (propin.rs).
//! Werte an den Formen: dieselben Felder, Grenzen und Ersatzwerte wie die App (Reihenfolge wie dort), jede Änderung ist
//! genau ein Rückgängig-Schritt. Das Standard-Werkzeug / die Standard-Ebene geht in die Datei des Probestücks (natstore.rs).
//! Weitere Bearbeitungen und „Werkzeuge zuweisen“: opspanel.rs. Material/Fräs-Profil anwenden: mprof.rs.
//! ✎/＋ an den Listen öffnen die Seite „Bibliothek“ (in der App ein eigenes Fenster). Nichts hier geht an die Maschine.
use crate::edit::Editor;
use crate::gcode::Job;
use crate::libdata::{self, Kind, Libs};
use crate::natstore::Store;
use crate::settings::{self, Settings};
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{ACCENT, ACCENT_GLOW, BG_INPUT, BG_PANEL2, BORDER, MUTED, TEXT, WARNING};
use crate::{catalogwin, editcmd, editcmd2, jsmath, millmode, onionskin, pathops, rpsect, shapes, toolmats, App};
use eframe::egui::{self, pos2, vec2, Align, Align2, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ Grenzen der App (trochoid.ts, fluting.ts, millLead.ts, onionSkin.ts)

const TRO_W: (f64, f64, f64) = (160.0, 120.0, 200.0);
const TRO_STEP: (f64, f64, f64) = (10.0, 2.0, 40.0);
const FLUTE_IN: f64 = 20.0;
const FLUTE_OUT: f64 = 20.0;
const FLUTE_MAX: f64 = 5000.0;
const LEAD_DEFAULT_LEN: f64 = 3.0;
const LEAD_MIN: f64 = 0.1;
const LEAD_MAX: f64 = 50.0;
const SKIN_DEFAULT: f64 = 0.3;
const SKIN_MIN: f64 = 0.05;
const SKIN_MAX: f64 = 3.0;
const SKIN_FEED_MIN: f64 = 10.0;
/// Enden gelten als verbunden bis 0,05 mm (JOIN_TOL in offsetModes.ts)
const JOIN_TOL_MM: f64 = 0.05;
/// Bearbeitung der Plasma-Formen (PLASMA_OPS)
const PLASMA_OPS: [&str; 5] = ["auto", "cut", "pilot", "spot", "skip"];
/// Einstellungen der App höchstens so oft neu lesen (Bibliothek oder App können sie ändern)
const RELOAD: Duration = Duration::from_millis(1500);
/// Felder der Seite, die die App beim Rechnen liest (cam.ts)
pub const DEPTH_FIELD: &str = "dim-depth";
pub const POCKET_FIELD: &str = "dim-pocket-strategy";

// ------------------------------------------------------------------ Zahlen wie in JavaScript

/// `parseFloat(text)`: führende Zahl, sonst NaN
pub fn parse_float(s: &str) -> f64 {
    let t = s.trim_start();
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    if t[i..].starts_with("Infinity") {
        return if t.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let digits = |i: &mut usize| {
        let s = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i > s
    };
    let mut any = digits(&mut i);
    if i < b.len() && b[i] == b'.' {
        let mut j = i + 1;
        if digits(&mut j) || any {
            any = true;
            i = j;
        }
    }
    if !any {
        return f64::NAN;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if digits(&mut j) {
            i = j;
        }
    }
    t[..i].parse().unwrap_or(f64::NAN)
}

/// Zahl wie in JSON aus JavaScript (2 statt 2.0, -0 wird 0)
pub fn jn(v: f64) -> Value {
    if v == 0.0 {
        return json!(0);
    }
    if v.fract() == 0.0 && v.abs() < 9.0e15 {
        return json!(v as i64);
    }
    json!(v)
}
fn clamp(lo: f64, hi: f64, v: f64) -> f64 {
    lo.max(hi.min(v))
}
/// `Number.isFinite(v) ? clamp : d` (propin.rs `between`)
fn between(v: f64, d: f64, lo: f64, hi: f64) -> Value {
    jn(if v.is_finite() { clamp(lo, hi, v) } else { d })
}
/// `String(v)` einer Zahl
fn js(v: f64) -> String {
    jsmath::js_num(v)
}
fn num_of(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
}
fn put(s: &mut Value, k: &str, v: Value) {
    if let Some(o) = s.as_object_mut() {
        o.insert(k.to_string(), v);
    }
}
fn del(s: &mut Value, k: &str) {
    if let Some(o) = s.as_object_mut() {
        o.shift_remove(k);
    }
}
fn sel_mut<'a, 'b>(shapes: &'a mut [Value], sel: &'b BTreeSet<usize>) -> impl Iterator<Item = &'a mut Value> + use<'a, 'b> {
    shapes.iter_mut().enumerate().filter(|(i, _)| sel.contains(i)).map(|(_, s)| s)
}

// ------------------------------------------------------------------ Werte an die Formen (wie propin.rs, toolpkw.rs, laserw.rs, plasmaw.rs)

/// Ein Feld der Seite als Text, wie das Fenster es hält
#[derive(Clone, Debug, PartialEq)]
pub struct Fields {
    pub depth: String,
    pub start_kind: String,
    pub start_mm: String,
    pub finish: String,
    /// eigener Vorschub für den Schlichtgang (mm/min), leer = der des Werkzeugs
    pub finish_feed: String,
    pub mill_dir: String,
    /// offene Linie: "" = auf der Linie, "left" / "right" = daneben
    pub line_side: String,
    pub lead_in: bool,
    pub lead_out: bool,
    pub lead_type: String,
    pub lead_len: String,
    pub tro: bool,
    pub tro_w: String,
    pub tro_step: String,
    pub tro_down: String,
    pub flute: bool,
    pub flute_in: String,
    pub flute_start: String,
    pub flute_out: String,
    pub flute_end: String,
    pub flute_linear: bool,
    pub tab_mode: String,
    pub tab_n: String,
    pub tab_w: String,
    pub tab_h: String,
    pub skin_on: bool,
    pub skin_h: String,
    pub skin_cut: bool,
    pub skin_feed: String,
}

impl Default for Fields {
    /// Startwerte der Felder in der Vorlage (rightpanel.rs)
    fn default() -> Self {
        Fields {
            depth: "-2.0".into(),
            start_kind: String::new(),
            start_mm: "2".into(),
            finish: "0".into(),
            finish_feed: String::new(),
            line_side: String::new(),
            mill_dir: String::new(),
            lead_in: false,
            lead_out: false,
            lead_type: "arc".into(),
            lead_len: "3".into(),
            tro: false,
            tro_w: js(TRO_W.0),
            tro_step: js(TRO_STEP.0),
            tro_down: String::new(),
            flute: false,
            flute_in: js(FLUTE_IN),
            flute_start: "0".into(),
            flute_out: js(FLUTE_OUT),
            flute_end: "0".into(),
            flute_linear: false,
            tab_mode: "auto".into(),
            tab_n: "0".into(),
            tab_w: "5".into(),
            tab_h: "1.5".into(),
            skin_on: false,
            skin_h: js(SKIN_DEFAULT),
            skin_cut: false,
            skin_feed: String::new(),
        }
    }
}

/// Welches Feld übernommen wird (wie die ids in propin.rs)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    Depth,
    Start,
    Finish,
    FinishFeed,
    LineSide,
    MillDir,
    Lead,
    Tro,
    Flute,
    TabN,
    TabW,
    TabH,
    TabMode,
    Skin,
    /// Dicke der Zwiebelhaut getippt (0 = keine Haut)
    SkinH,
}

fn tro_fits(s: &Value) -> bool {
    let m = s.get("millingMode").and_then(Value::as_str).filter(|m| !m.is_empty()).unwrap_or("outside");
    let ty = s.get("type").and_then(Value::as_str).unwrap_or("");
    (m == "outside" || m == "inside") && (ty == "circle" || (ty == "polyline" && s.get("closed") == Some(&Value::Bool(true))))
}
/// Hat die Form eine Seite, auf der Gleich-/Gegenlauf wirkt? Nicht „auf der Linie“ und nicht offen (millgcode.rs)
fn dir_fits(s: &Value) -> bool {
    let m = s.get("millingMode").and_then(Value::as_str).filter(|m| !m.is_empty()).unwrap_or("outside");
    let ty = s.get("type").and_then(Value::as_str).unwrap_or("");
    let open = ty == "line" || (ty == "polyline" && !shapes::truthy(s.get("closed")));
    // geschlossen auf der Linie: wie außen (Issue #35); Bögen auf der Linie haben keine Richtung von selbst
    !open && !(m == "on-line" && ty == "arc")
}
/// Fräsen neben der Linie: offene Linie oder Linienzug „auf der Linie“ (milljob.rs `side_path`; Bögen nicht)
fn side_fits(s: &Value) -> bool {
    let ty = s.get("type").and_then(Value::as_str).unwrap_or("");
    flute_fits(s) && ty != "arc"
}
fn flute_fits(s: &Value) -> bool {
    if s.get("millingMode").and_then(Value::as_str).filter(|m| !m.is_empty()).unwrap_or("outside") != "on-line" {
        return false;
    }
    let ty = s.get("type").and_then(Value::as_str).unwrap_or("");
    ty == "line" || ty == "arc" || (ty == "polyline" && !shapes::truthy(s.get("closed")) && s.get("points").and_then(Value::as_array).is_some_and(|p| p.len() >= 2))
}
/// Zahl im Bereich, sonst d (troSettings / fluteSettings: `typeof v === "number"`)
fn cnum(v: Option<&Value>, d: f64, lo: f64, hi: f64) -> f64 {
    num_of(v).filter(|x| x.is_finite()).map_or(d, |x| clamp(lo, hi, x))
}

/// Feld `e` an die ausgewählten Formen (Werte aus `f`), wie apply/start/lead/tro/flute/skin/tab_mode in propin.rs.
/// false = nichts zu tun (z. B. keine Zahl)
pub fn apply(shapes: &mut [Value], sel: &BTreeSet<usize>, f: &Fields, e: Edit) -> bool {
    if sel.is_empty() {
        return false;
    }
    let field = |t: &str| parse_float(t);
    match e {
        Edit::Depth => {
            let v = field(&f.depth);
            if !v.is_finite() {
                return false;
            }
            for s in sel_mut(shapes, sel) {
                // eine getippte Zahl ersetzt die Formel
                crate::livevars::drop_key(s, "depth");
                put(s, "millingDepth", jn(v));
            }
        }
        Edit::Finish => {
            let v = field(&f.finish);
            if !v.is_finite() {
                return false;
            }
            let a = clamp(0.0, 5.0, v);
            for s in sel_mut(shapes, sel) {
                if a > 0.0 {
                    put(s, "finishAllow", jn(a));
                } else {
                    del(s, "finishAllow");
                }
            }
        }
        Edit::FinishFeed => {
            let v = field(&f.finish_feed);
            let v = if v.is_finite() && v > 0.0 { clamp(1.0, 100000.0, v) } else { 0.0 };
            for s in sel_mut(shapes, sel) {
                if v > 0.0 {
                    put(s, "finishFeed", jn(v));
                } else {
                    del(s, "finishFeed");
                }
            }
        }
        Edit::Start => {
            let mm = field(&f.start_mm);
            let mm = if mm > 0.0 && mm.is_finite() { clamp(0.05, 500.0, mm) } else { 2.0 };
            for s in sel_mut(shapes, sel) {
                match f.start_kind.as_str() {
                    "pocket" => put(s, "millStart", json!("pocket")),
                    "own" => put(s, "millStart", jn(mm)),
                    _ => del(s, "millStart"),
                }
            }
        }
        Edit::LineSide => {
            let v = f.line_side.as_str();
            for s in sel_mut(shapes, sel) {
                if matches!(v, "left" | "right") && side_fits(s) {
                    put(s, "lineSide", json!(v));
                } else {
                    del(s, "lineSide");
                }
            }
        }
        Edit::MillDir => {
            let v = crate::inputs::clean_mill_dir(&json!(f.mill_dir));
            for s in sel_mut(shapes, sel) {
                if v.is_empty() {
                    del(s, "millDir");
                } else {
                    put(s, "millDir", json!(v));
                }
            }
        }
        Edit::Lead => {
            let ty = if f.lead_type == "line" { "line" } else { "arc" };
            let n = field(&f.lead_len);
            let l = if n.is_finite() && n > 0.0 { clamp(LEAD_MIN, LEAD_MAX, n) } else { LEAD_DEFAULT_LEN };
            for s in sel_mut(shapes, sel) {
                if f.lead_in {
                    put(s, "leadIn", json!(true));
                } else {
                    del(s, "leadIn");
                }
                if f.lead_out {
                    put(s, "leadOut", json!(true));
                } else {
                    del(s, "leadOut");
                }
                if shapes::truthy(s.get("leadIn")) || shapes::truthy(s.get("leadOut")) {
                    put(s, "leadType", json!(ty));
                    put(s, "leadLen", jn(l));
                } else {
                    del(s, "leadType");
                    del(s, "leadLen");
                }
            }
        }
        Edit::Tro => {
            let down = field(&f.tro_down);
            for s in sel_mut(shapes, sel) {
                for k in ["tro", "troW", "troStep", "troDown"] {
                    del(s, k);
                }
                if !f.tro || !tro_fits(s) {
                    continue;
                }
                put(s, "tro", json!(true));
                put(s, "troW", between(field(&f.tro_w), TRO_W.0, TRO_W.1, TRO_W.2));
                put(s, "troStep", between(field(&f.tro_step), TRO_STEP.0, TRO_STEP.1, TRO_STEP.2));
                if down > 0.0 {
                    put(s, "troDown", between(down, 1.0, 0.05, 200.0));
                }
            }
        }
        Edit::Flute => {
            for s in sel_mut(shapes, sel) {
                for k in ["flute", "fluteIn", "fluteOut", "fluteStart", "fluteEnd", "fluteEase"] {
                    del(s, k);
                }
                if !f.flute || !flute_fits(s) {
                    continue;
                }
                put(s, "flute", json!(true));
                put(s, "fluteIn", between(field(&f.flute_in), FLUTE_IN, 0.0, FLUTE_MAX));
                put(s, "fluteOut", between(field(&f.flute_out), FLUTE_OUT, 0.0, FLUTE_MAX));
                put(s, "fluteStart", between(field(&f.flute_start), 0.0, 0.0, 100.0));
                put(s, "fluteEnd", between(field(&f.flute_end), 0.0, 0.0, 100.0));
                if f.flute_linear {
                    put(s, "fluteEase", json!("linear"));
                }
            }
        }
        Edit::TabN | Edit::TabW | Edit::TabH => {
            // das bearbeitete Feld muss eine Zahl sein (sonst nur die Anzeige neu)
            let own = match e {
                Edit::TabN => &f.tab_n,
                Edit::TabW => &f.tab_w,
                _ => &f.tab_h,
            };
            if !field(own).is_finite() {
                return false;
            }
            let v = |t: &str, d: f64| {
                let x = field(t);
                if x.is_finite() && x >= 0.0 {
                    x
                } else {
                    d
                }
            };
            let (n, l, h) = (jsmath::js_round(v(&f.tab_n, 0.0)), v(&f.tab_w, 5.0), v(&f.tab_h, 1.5));
            for s in sel_mut(shapes, sel) {
                put(s, "tabLen", jn(l));
                put(s, "tabH", jn(h));
                // eine neue Anzahl heißt: wieder automatisch verteilen
                if e == Edit::TabN {
                    put(s, "tabN", jn(n));
                    put(s, "tabMode", json!("auto"));
                } else if s.get("tabMode") != Some(&json!("manual")) {
                    put(s, "tabN", jn(n));
                }
            }
        }
        Edit::TabMode => {
            for s in sel_mut(shapes, sel) {
                if f.tab_mode == "manual" && s.get("tabMode") != Some(&json!("manual")) {
                    // Math.round(Number(s.tabN) || 0), dann autoFractions(n) (tabs.ts)
                    let v = crate::jobtext::js_number(s.get("tabN"));
                    let n = jsmath::js_round(if v.is_nan() || v == 0.0 { 0.0 } else { v });
                    let pts: Vec<Value> = if n > 0.0 && n.is_finite() { (0..n as usize).map(|k| jn((k as f64 + 0.5) / n)).collect() } else { vec![] };
                    put(s, "tabPts", Value::Array(pts));
                }
                put(s, "tabMode", json!(f.tab_mode));
                if !(crate::jobtext::js_number(s.get("tabLen")) > 0.0) {
                    let v = field(&f.tab_w);
                    put(s, "tabLen", jn(if v.is_nan() || v == 0.0 { 5.0 } else { v }));
                }
                if !(crate::jobtext::js_number(s.get("tabH")) > 0.0) {
                    let v = field(&f.tab_h);
                    put(s, "tabH", jn(if v.is_nan() || v == 0.0 { 1.5 } else { v }));
                }
            }
        }
        Edit::Skin | Edit::SkinH => {
            let h = field(&f.skin_h);
            let on = f.skin_on && (e != Edit::SkinH || h > 0.0);
            let thick = if h > 0.0 { clamp(SKIN_MIN, SKIN_MAX, h) } else { SKIN_DEFAULT };
            let feed = field(&f.skin_feed);
            let list: Vec<Value> = sel.iter().filter_map(|&i| shapes.get(i).cloned()).collect();
            let facts = onionskin::call(&[json!("facts"), Value::Array(list)]);
            for (k, s) in sel_mut(shapes, sel).enumerate() {
                let fits = facts.get(k).and_then(|x| x.get("fits")) == Some(&Value::Bool(true));
                if !on || !fits {
                    for key in ["skinH", "skinCut", "skinFeed"] {
                        del(s, key);
                    }
                    continue;
                }
                put(s, "skinH", jn(thick));
                if f.skin_cut {
                    put(s, "skinCut", json!(true));
                } else {
                    del(s, "skinCut");
                }
                if shapes::truthy(s.get("skinCut")) && feed > 0.0 {
                    put(s, "skinFeed", jn(SKIN_FEED_MIN.max(feed)));
                } else {
                    del(s, "skinFeed");
                }
            }
        }
    }
    true
}

/// Felder nach der Auswahl (update in propin.rs): die erste ausgewählte Form zeigt ihre Werte; `focused` bleibt stehen
pub fn update(f: &mut Fields, sel: &[&Value], focused: &dyn Fn(&str) -> bool) {
    let Some(s0) = sel.first() else { return };
    let set = |name: &str, slot: &mut String, v: String| {
        if !focused(name) {
            *slot = v;
        }
    };
    if let Some(d) = num_of(s0.get("millingDepth")) {
        set("depth", &mut f.depth, js(d));
    }
    let start = s0.get("millStart");
    let own = num_of(start).filter(|n| *n > 0.0);
    f.start_kind = if own.is_some() { "own".into() } else if start == Some(&json!("pocket")) { "pocket".into() } else { String::new() };
    if let Some(n) = own {
        set("start_mm", &mut f.start_mm, js(n));
    }
    let fin = num_of(s0.get("finishAllow")).filter(|v| *v > 0.0);
    set("finish", &mut f.finish, fin.map_or("0".into(), js));
    let ff = num_of(s0.get("finishFeed")).filter(|v| *v > 0.0);
    set("finish_feed", &mut f.finish_feed, ff.map_or(String::new(), js));
    f.line_side = s0.get("lineSide").and_then(Value::as_str).filter(|v| matches!(*v, "left" | "right")).unwrap_or("").to_string();
    f.mill_dir = crate::inputs::clean_mill_dir(s0.get("millDir").filter(|v| v.is_string()).unwrap_or(&Value::Null)).to_string();
    // leadOptions
    let has = shapes::truthy(s0.get("leadIn")) && s0.get("leadIn") == Some(&json!(true)) || s0.get("leadOut") == Some(&json!(true));
    f.lead_in = has && s0.get("leadIn") == Some(&json!(true));
    f.lead_out = has && s0.get("leadOut") == Some(&json!(true));
    if has {
        f.lead_type = if s0.get("leadType") == Some(&json!("line")) { "line".into() } else { "arc".into() };
        let n = crate::jobtext::js_number(s0.get("leadLen"));
        set("lead_len", &mut f.lead_len, js(if n.is_finite() && n > 0.0 { clamp(LEAD_MIN, LEAD_MAX, n) } else { LEAD_DEFAULT_LEN }));
    }
    // Trochoidal und Flöte: die erste passende Form, die es an hat
    let tro = sel.iter().find(|s| tro_fits(s) && s.get("tro") == Some(&json!(true)));
    f.tro = tro.is_some();
    if let Some(t) = tro {
        set("tro_w", &mut f.tro_w, js(cnum(t.get("troW"), TRO_W.0, TRO_W.1, TRO_W.2)));
        set("tro_step", &mut f.tro_step, js(cnum(t.get("troStep"), TRO_STEP.0, TRO_STEP.1, TRO_STEP.2)));
        let d = cnum(t.get("troDown"), 0.0, 0.0, 200.0);
        set("tro_down", &mut f.tro_down, if d > 0.0 { js(d) } else { String::new() });
    }
    let fl = sel.iter().find(|s| flute_fits(s) && s.get("flute") == Some(&json!(true)));
    f.flute = fl.is_some();
    if let Some(t) = fl {
        set("flute_in", &mut f.flute_in, js(cnum(t.get("fluteIn"), FLUTE_IN, 0.0, FLUTE_MAX)));
        set("flute_out", &mut f.flute_out, js(cnum(t.get("fluteOut"), FLUTE_OUT, 0.0, FLUTE_MAX)));
        set("flute_start", &mut f.flute_start, js(cnum(t.get("fluteStart"), 0.0, 0.0, 100.0)));
        set("flute_end", &mut f.flute_end, js(cnum(t.get("fluteEnd"), 0.0, 0.0, 100.0)));
        f.flute_linear = t.get("fluteEase") == Some(&json!("linear"));
    }
    // Haltestege der ersten Form (ohne eigene Werte: keine Stege, Länge/Höhe bleiben stehen)
    let manual = s0.get("tabMode") == Some(&json!("manual"));
    let n = if manual { Some(s0.get("tabPts").and_then(Value::as_array).map_or(0, Vec::len) as f64) } else { Some(num_of(s0.get("tabN")).unwrap_or(0.0)).filter(|_| s0.get("tabN").is_none_or(|v| v.is_number() || v.is_null())) };
    if let Some(n) = n {
        set("tab_n", &mut f.tab_n, js(n));
    }
    if let Some(v) = num_of(s0.get("tabLen")) {
        set("tab_w", &mut f.tab_w, js(v));
    }
    if let Some(v) = num_of(s0.get("tabH")) {
        set("tab_h", &mut f.tab_h, js(v));
    }
    f.tab_mode = if manual { "manual".into() } else { "auto".into() };
    // Zwiebelhaut: die erste Form der Auswahl, die eine hat
    let list: Vec<Value> = sel.iter().map(|s| (*s).clone()).collect();
    let facts = onionskin::call(&[json!("facts"), Value::Array(list)]);
    let sk = facts.as_array().and_then(|a| a.iter().find(|x| x["fits"] == json!(true) && x["settings"].is_object())).map(|x| x["settings"].clone());
    f.skin_on = sk.is_some();
    if let Some(s) = &sk {
        set("skin_h", &mut f.skin_h, js(s["h"].as_f64().unwrap_or(SKIN_DEFAULT)));
    } else if !(parse_float(&f.skin_h) > 0.0) {
        set("skin_h", &mut f.skin_h, js(SKIN_DEFAULT));
    }
    f.skin_cut = sk.as_ref().is_some_and(|s| s["cut"] == json!(true));
    let feed = sk.as_ref().and_then(|s| s["feed"].as_f64()).unwrap_or(0.0);
    set("skin_feed", &mut f.skin_feed, if f.skin_cut && feed > 0.0 { js(feed) } else { String::new() });
}

/// Passt die Zwiebelhaut an irgendeine Form der Auswahl? (sonst ist das Häkchen gesperrt)
fn skin_fits_any(sel: &[&Value]) -> bool {
    let list: Vec<Value> = sel.iter().map(|s| (*s).clone()).collect();
    onionskin::call(&[json!("facts"), Value::Array(list)]).as_array().is_some_and(|a| a.iter().any(|x| x["fits"] == json!(true)))
}

/// Werkzeug (toolId), Restmaterial (restToolId), Ebene, Schnitt: `None` = Feld weg
pub fn set_id(shapes: &mut [Value], sel: &BTreeSet<usize>, key: &str, v: Option<&str>) {
    for s in sel_mut(shapes, sel) {
        match v {
            Some(id) => put(s, key, json!(id)),
            None => del(s, key),
        }
    }
}

/// Bearbeitung der Plasma-Formen: „auto“ = keine Angabe
pub fn set_plasma_op(shapes: &mut [Value], sel: &BTreeSet<usize>, v: &str) -> bool {
    if sel.is_empty() || !PLASMA_OPS.contains(&v) {
        return false;
    }
    set_id(shapes, sel, "plasmaOp", (v != "auto").then_some(v));
    true
}

/// Bahn-Korrektur wie die Knöpfe in offsetModes.ts (mode: part, hole, engrave, pocket, vcarve, drill, face).
/// Offene Linien, deren Enden sich treffen, werden vorher zu einer Kontur verbunden. Gibt die Meldungen zurück
pub fn path_mode(shapes: &mut Vec<Value>, sel: &mut BTreeSet<usize>, seed: &mut u64, mode: &str, tx: &Texts) -> Vec<String> {
    let mut log = vec![];
    let mut list: Vec<Value> = sel.iter().filter_map(|&i| shapes.get(i).cloned()).collect();
    if list.is_empty() {
        log.push(tx.t("mode.selectFirst"));
        return log;
    }
    let open: Vec<Value> = list.iter().filter(|s| !shapes::is_closed_shape(s)).cloned().collect();
    if !matches!(mode, "engrave" | "drill" | "face" | "tslot") && !open.is_empty() {
        let items: Vec<Vec<crate::trim::Pt>> = open.iter().map(|s| editcmd::first_path(s).map(|p| editcmd::tpts(&p.pts)).unwrap_or_default()).collect();
        let sum = pathops::join_chains(&items, JOIN_TOL_MM * crate::project::MM_TO_PX, false);
        let pick = |e: &Value| -> Vec<Value> { e["from"].as_array().map(|a| a.iter().filter_map(Value::as_u64).filter_map(|i| open.get(i as usize).cloned()).collect()).unwrap_or_default() };
        let joined: Vec<(Vec<shapes::Pt>, Vec<Value>)> = sum["closed"]
            .as_array()
            .map(|a| a.iter().map(|c| (c["pts"].as_array().map(|p| p.iter().map(|q| shapes::Pt { x: shapes::num(q, "x"), y: shapes::num(q, "y") }).collect()).unwrap_or_default(), pick(c))).collect())
            .unwrap_or_default();
        let left: Vec<Value> = sum["left"].as_array().map(|a| a.iter().flat_map(|l| pick(l)).collect()).unwrap_or_default();
        if !joined.is_empty() {
            let gone: Vec<Value> = joined.iter().flat_map(|(_, f)| f.iter().map(|s| s["id"].clone())).collect();
            let made = editcmd2::replace_with_joined(shapes, seed, &joined);
            list.retain(|s| !gone.contains(&s["id"]));
            list.extend(made.iter().cloned());
            let ids: Vec<Value> = list.iter().map(|s| s["id"].clone()).collect();
            editcmd::select_ids(shapes, sel, &ids);
            let distinct: BTreeSet<String> = gone.iter().map(|g| g.to_string()).collect();
            log.push(tx.tv("mode.joined", &[("n", distinct.len().to_string()), ("k", made.len().to_string())]));
        }
        let on_line = left.iter().filter(|s| mode == "pocket" || mode == "vcarve" || s["type"] != "arc").count();
        if on_line > 0 {
            log.push(tx.tv("mode.openLeft", &[("n", on_line.to_string())]));
        }
    }
    // welche Bahn jede Form bekommt, sagt millmode.rs (wie im Fenster)
    // dem Fenster gehen nur diese Felder mit (offsetModes.ts)
    let slim: Vec<Value> = list
        .iter()
        .map(|s| {
            let mut o = serde_json::Map::new();
            for k in ["type", "closed", "points", "x", "y", "w", "h", "midX", "midY"] {
                if let Some(v) = s.get(k).filter(|v| !v.is_null()) {
                    o.insert(k.into(), v.clone());
                }
            }
            Value::Object(o)
        })
        .collect();
    let modes = millmode::run(&json!({ "mode": mode, "shapes": slim })).unwrap_or(Value::Null);
    let Some(modes) = modes.as_array().filter(|m| m.len() == list.len()) else { return log };
    let ids: Vec<Value> = list.iter().map(|s| s["id"].clone()).collect();
    for (id, m) in ids.iter().zip(modes) {
        let Some(m) = m.as_str() else { continue };
        if let Some(s) = shapes.iter_mut().find(|s| s["id"] == *id) {
            put(s, "millingMode", json!(m));
            if m == "vcarve" {
                del(s, "vStart");
            }
        }
    }
    if mode == "drill" {
        let n = list.iter().filter(|s| !shapes::is_closed_shape(s)).count();
        if n > 0 {
            log.push(tx.tv("mode.drillOpen", &[("n", n.to_string())]));
        }
    }
    log.push(tx.tv("mode.applied", &[("n", list.len().to_string()), ("mode", tx.t(&format!("mode.{mode}")))]));
    log
}

/// Taugt das Werkzeug für V-Carve? Spitze mit Winkel, wie `mill_vcarve` in millgcode.rs es verlangt
fn carves_v(t: &Value) -> bool {
    libdata::CONE_TYPES.contains(&libdata::text(t, "type")) && libdata::num(t, "angle") > 0.0
}

/// V-Carve braucht einen Stichel mit Winkel. Formen der Auswahl mit V-Carve, deren Werkzeug (eigenes, sonst `default`) keiner
/// ist, bekommen den ersten V-Stichel der Bibliothek (sonst den ersten anderen Kegel mit Winkel). Ohne das würde der
/// V-Carve stumm übersprungen (Issue #28). Gibt die Meldungen zurück
pub(crate) fn give_vbit(shapes: &mut [Value], sel: &BTreeSet<usize>, tools: &[Value], default: Option<usize>, tx: &Texts) -> Vec<String> {
    let tool_of = |s: &Value| s.get("toolId").and_then(Value::as_str).and_then(|id| tools.iter().position(|t| libdata::id_of(t) == id)).or(default);
    let need: Vec<usize> = sel.iter().copied().filter(|&i| shapes.get(i).is_some_and(|s| s["millingMode"] == "vcarve" && !tool_of(s).is_some_and(|k| carves_v(&tools[k])))).collect();
    if need.is_empty() {
        return vec![];
    }
    let pick = tools.iter().position(|t| libdata::text(t, "type") == "vbit" && carves_v(t)).or_else(|| tools.iter().position(carves_v));
    let Some(k) = pick else { return vec![tx.t("mode.noVbit")] };
    let id = libdata::id_of(&tools[k]).to_string();
    for &i in &need {
        put(&mut shapes[i], "toolId", json!(id));
    }
    vec![tx.tv("mode.vbitPicked", &[("n", need.len().to_string()), ("tool", tool_label(tools, k))])]
}

/// Dasselbe für die T-Nut: sie geht nur mit einem T-Nut- oder Schlüsselloch-Fräser
pub(crate) fn give_tslot(shapes: &mut [Value], sel: &BTreeSet<usize>, tools: &[Value], default: Option<usize>, tx: &Texts) -> Vec<String> {
    let fits = |t: &Value| crate::tslot::Bit::of(t).is_some();
    let tool_of = |s: &Value| s.get("toolId").and_then(Value::as_str).and_then(|id| tools.iter().position(|t| libdata::id_of(t) == id)).or(default);
    let need: Vec<usize> = sel.iter().copied().filter(|&i| shapes.get(i).is_some_and(|s| s["millingMode"] == "tslot" && !tool_of(s).is_some_and(|k| fits(&tools[k])))).collect();
    if need.is_empty() {
        return vec![];
    }
    let Some(k) = tools.iter().position(fits) else { return vec![tx.t("mode.noTslot")] };
    let id = libdata::id_of(&tools[k]).to_string();
    for &i in &need {
        put(&mut shapes[i], "toolId", json!(id));
    }
    vec![tx.tv("mode.tslotPicked", &[("n", need.len().to_string()), ("tool", tool_label(tools, k))])]
}

/// Bahn-Art an der Form → Name des Knopfs in der App
fn button_of(mode: &str) -> &str {
    match mode {
        "outside" => "part",
        "inside" => "hole",
        "on-line" => "engrave",
        m => m,
    }
}

// ------------------------------------------------------------------ Zustand der Seite

/// Listen wie nach dem Öffnen (mit denen der Projektdatei), gelesen höchstens alle RELOAD
struct Cache {
    at: Instant,
    settings: Settings,
    tools: Vec<Value>,
    tool: Option<usize>,
    layers: Vec<Value>,
    layer: Option<usize>,
    cuts: Vec<Value>,
    cut: Option<usize>,
}

#[derive(Default)]
struct Panel {
    f: Fields,
    /// Felder „Zustellung“ (stepcut.rs)
    step: crate::stepcut::Bufs,
    cache: Option<Cache>,
    /// Kennung des Projekt-Stands, für den die Listen gelten
    project_sig: usize,
    /// Ebenen der Auswahl und Formen je Ebene (rp_list_body): Stand der Formen und der Ebenen, Auswahl, Ergebnis
    used: Option<(u64, crate::edit::SelKey, BTreeSet<Option<usize>>, Vec<usize>)>,
}

thread_local! {
    static PANEL: RefCell<Panel> = RefCell::new(Panel::default());
}

fn take() -> Panel {
    PANEL.with(|p| std::mem::take(&mut *p.borrow_mut()))
}
fn give(p: Panel) {
    PANEL.with(|x| *x.borrow_mut() = p);
}

/// Felder „Steglänge“ und „Steghöhe“ der Seite (dim-tab-w / dim-tab-h) für das Werkzeug „Stege setzen“
pub(crate) fn tab_fields() -> (String, String) {
    PANEL.with(|p| {
        let p = p.borrow();
        (p.f.tab_w.clone(), p.f.tab_h.clone())
    })
}

/// Einstellungen der App neu lesen lassen (nach eigenen Änderungen)
pub fn reload() {
    PANEL.with(|p| p.borrow_mut().cache = None);
}

/// Werte in die Datei des Probestücks (nie in die der App) und neu lesen
pub(crate) fn store_keys(app: &mut App, pairs: &[(&str, String)]) {
    let mut own = Store::load();
    for (k, v) in pairs {
        own.set(k, v.clone());
    }
    if let Err(e) = own.save() {
        app.log(app.tx.tv("nat.lib.saveErr", &[("e", e)]));
    }
    reload();
    app.lib.forget_cache();
}

/// Text des Werkzeugs für Listen: "T1 · Ø3 · Name" (toolLabel)
pub(crate) fn tool_label(tools: &[Value], i: usize) -> String {
    let t = &tools[i];
    format!("T{} · Ø{} · {}", i + 1, libdata::fmt(libdata::num(t, "diameter")), libdata::text(t, "name"))
}
/// Farbe des Werkzeugs nach Nummer (toolColor)
pub(crate) fn tool_color(i: usize) -> egui::Color32 {
    const C: [&str; 8] = ["#ff9f43", "#c084fc", "#f472b6", "#a3e635", "#e2b882", "#94a3b8", "#818cf8", "#fda4af"];
    crate::libtab::hex(C[i % C.len()])
}
/// toolInfo der App: „Art · n Schneiden[ · Winkel] · Ø d mm · z mm/Durchgang · F · S“
fn tool_info(t: &Value, tx: &Texts) -> String {
    let ty = libdata::text(t, "type");
    if libdata::is_knife(t) {
        return format!("{} · {}", libdata::tool_info(t, tx), tx.t("nat.knife.off"));
    }
    let f = |k: &str| libdata::fmt(libdata::num(t, k));
    let mut s = format!("{} · {}", tx.t(&format!("tl.type.{ty}")), tx.tv("tl.flutesN", &[("n", js(libdata::num(t, "flutes")))]));
    if ["vbit", "chamfer", "countersink", "spotdrill", "taper"].contains(&ty) {
        s.push_str(&format!(" · {}°", f("angle")));
    }
    if ty == "taper" {
        s.push_str(&format!(" · R{}", libdata::fmt(libdata::num(t, "tipDia") / 2.0)));
    }
    if ty == "tslot" {
        s.push_str(&format!("/{}", f("neckDia")));
    }
    if ty == "roundover" {
        s.push_str(&format!(" · R{}", f("cornerR")));
    }
    if ty == "threadmill" {
        if t.get("threadSingle") == Some(&json!(true)) {
            s.push_str(&format!(" · {}", tx.t("tl.single")));
        } else {
            let p = libdata::num(t, "pitch");
            s.push_str(&format!(" · P{}", libdata::fmt(if p != 0.0 { p } else { 1.0 })));
        }
    }
    s + " · " + &tx.tv("tool.info", &[("d", f("diameter")), ("z", f("stepZ")), ("f", js(libdata::num(t, "feedrate"))), ("s", js(libdata::num(t, "rpm")))])
}

// ------------------------------------------------------------------ Bausteine

/// Zeile „Name ……… Feld“ wie .prop-row
/// (Beschriftung und Feld werden bei Zoll zusammen umgestellt, wenn die Beschriftung genau eine Einheit nennt – unitfld.rs)
pub(crate) fn row<R>(ui: &mut egui::Ui, text: &str, tip: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    rpsect::row(ui, text, tip, add)
}
pub(crate) fn field_id(name: &str) -> egui::Id {
    egui::Id::unique(("rp-panel-field", name))
}
pub(crate) fn focused(ui: &egui::Ui, name: &str) -> bool {
    crate::calcnum::typing(ui, field_id(name))
}
/// Längenfelder der weiteren Bearbeitungen (opspanel.rs `ops-{i}-…`): Tiefe, Fasenbreite, Senkungs-Ø, Gewinde-Ø und
/// -Steigung. Ihre Beschriftung nennt keine Einheit, darum hier – sonst nähme das Feld bei Zoll mm an (Issue #34)
fn is_op_length(name: &str) -> bool {
    name.strip_prefix("ops-").and_then(|r| r.split_once('-')).is_some_and(|(i, f)| i.parse::<usize>().is_ok() && matches!(f, "depth" | "cw" | "cd" | "td" | "tp"))
}
/// Textfeld; true = übernehmen (Enter oder Feld verlassen, nicht mit Escape)
/// Steht das Feld in einer Zeile mit Einheit (oder ist es die Frästiefe), zeigt es bei Zoll Zoll; buf bleibt mm
pub(crate) fn text_in(ui: &mut egui::Ui, name: &str, buf: &mut String, width: f32, enabled: bool, hint: &str) -> bool {
    let kind = if name == "depth" || is_op_length(name) { Some(crate::unitfld::Kind::Mm) } else { crate::unitfld::row_kind() };
    crate::unitfld::text_field(ui, field_id(name), buf, kind, |b| rpsect::field_w(b, width).hint_text(hint), enabled)
}
/// Frästiefe: Zahl, Rechnung oder Formel mit Variablen. Some(Text) = Formel an die Auswahl hängen
fn depth_in(ui: &mut egui::Ui, f: &mut Fields, has_sel: bool, fx: Option<&str>, vars: &crate::livevars::Vars, tx: &Texts, todo: &mut Vec<Edit>) -> Option<String> {
    let id = field_id("depth");
    let shown = crate::unitfld::to_field(&f.depth);
    let mem = id.with("typed");
    let mut buf: String = ui.data(|d| d.get_temp(mem)).filter(|_| crate::livevars::editing(ui, id)).unwrap_or_else(|| shown.clone());
    let r = crate::livevars::field(ui, id, &mut buf, fx, vars, tx, |b| rpsect::field_w(b, 72.0));
    ui.data_mut(|d| d.insert_temp(mem, buf.clone()));
    if !r.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        return None;
    }
    let text = buf.trim();
    if text.is_empty() || Some(text) == fx || (fx.is_some() && text == shown) {
        return None;
    }
    if vars.is_formula(text) {
        if has_sel {
            return Some(text.to_string());
        }
        // ohne Auswahl gilt die Tiefe für Formen ohne eigene: einmal ausrechnen
        if let Ok(v) = vars.eval(text) {
            f.depth = js(v);
        }
        return None;
    }
    let num = crate::calcnum::eval(text).map_or_else(|| text.to_string(), js);
    f.depth = crate::unitfld::from_field(&num, &f.depth);
    todo.push(Edit::Depth);
    None
}
/// Auswahlliste; gibt den neuen Wert zurück
pub(crate) fn combo(ui: &mut egui::Ui, name: &str, cur: &str, opts: &[(String, String)], width: f32, enabled: bool) -> Option<String> {
    let shown = opts.iter().find(|o| o.0 == cur).map(|o| o.1.clone()).unwrap_or_default();
    let mut v = cur.to_string();
    ui.add_enabled_ui(enabled, |ui| {
        rpsect::combo(("rp-panel-combo", name)).width(width).selected_text(rpsect::combo_text(shown)).show_ui(ui, |ui| {
            for (val, text) in opts {
                ui.selectable_value(&mut v, val.clone(), text);
            }
        });
    });
    (v != cur).then_some(v)
}

impl App {
    fn rp_selected(&self) -> Vec<&Value> {
        self.ed.selected(&self.project)
    }

    /// Listen (Werkzeuge, Ebenen, Schnitte) wie nach dem Öffnen; neu gelesen nach RELOAD oder wenn sich das Projekt änderte
    fn rp_cache(&self, p: &mut Panel) {
        let sig = self.project.data.get("tools").map_or(0, |v| v.to_string().len()) ^ self.project.active ^ (self.ed.pos << 8);
        let fresh = p.cache.as_ref().is_some_and(|c| c.at.elapsed() < RELOAD) && p.project_sig == sig;
        if fresh {
            return;
        }
        let settings = Settings::load();
        let l = Job { project: &self.project, settings: &settings, tx: &self.tx, grbl: None }.libraries();
        p.project_sig = sig;
        p.cache = Some(Cache { at: Instant::now(), tools: l.tools, tool: l.tool, layers: l.layers, layer: l.layer, cuts: l.cuts, cut: l.cut, settings });
    }

    /// Werkzeuge wie nach dem Öffnen (für opspanel.rs)
    pub(crate) fn rp_tools(&self) -> Vec<Value> {
        let mut p = take();
        self.rp_cache(&mut p);
        let t = p.cache.as_ref().map(|c| c.tools.clone()).unwrap_or_default();
        give(p);
        t
    }
    /// Ø des Standard-Werkzeugs, wenn das aktive Bett fräst
    pub(crate) fn std_bit(&self) -> Option<f64> {
        if self.project.bed_mode(self.project.active) != "mill" {
            return None;
        }
        let tools = self.rp_tools();
        self.rp_tool_for(&Value::Null, &tools).and_then(|i| tools[i].get("diameter")).and_then(Value::as_f64)
    }
    /// Laser-Ebenen und die gewählte (für das Rechtsklick-Menü)
    pub(crate) fn rp_layers(&self) -> (Vec<Value>, Option<usize>) {
        let mut p = take();
        self.rp_cache(&mut p);
        let l = p.cache.as_ref().map(|c| (c.layers.clone(), c.layer)).unwrap_or_default();
        give(p);
        l
    }
    /// Werkzeug einer Form: eigenes, sonst das Standard-Werkzeug (toolForShape)
    pub(crate) fn rp_tool_for(&self, s: &Value, tools: &[Value]) -> Option<usize> {
        let own = s.get("toolId").and_then(Value::as_str).and_then(|id| tools.iter().position(|t| libdata::id_of(t) == id));
        own.or_else(|| PANEL.with(|p| p.borrow().cache.as_ref().and_then(|c| c.tool)).filter(|&i| i < tools.len()))
    }

    /// Änderung an der Auswahl als ein Schritt, danach neu zeichnen
    pub(crate) fn rp_change(&mut self, f: impl FnOnce(&mut Vec<Value>, &mut BTreeSet<usize>, &mut u64)) {
        Editor::change(&mut self.ed, &mut self.project, f);
        self.refresh(false);
    }

    /// Oben im Reiter (vor den Eigenschaften): Laser-Ebenen bzw. Plasma-Schnitte
    pub(crate) fn rp_object_top(&mut self, ui: &mut egui::Ui) {
        let mode = self.project.bed_mode(self.project.active).to_string();
        if mode != "laser" && mode != "plasma" {
            return;
        }
        let mut p = take();
        self.rp_cache(&mut p);
        self.rp_list(ui, &mut p, if mode == "laser" { Kind::Laser } else { Kind::Plasma });
        give(p);
    }

    /// Ohne Auswahl, Fräse: Werkzeug (Standard) und Frästiefe/Starthöhe wie in der App
    pub(crate) fn rp_object_nosel(&mut self, ui: &mut egui::Ui) {
        if self.project.bed_mode(self.project.active) != "mill" {
            return;
        }
        let mut p = take();
        self.rp_cache(&mut p);
        self.rp_tool_picker(ui, &mut p);
        let t = self.tx.t("rp.millParams");
        rpsect::show(ui, "rp.millParams", &t, true, |ui| self.rp_mill_params(ui, &mut p, false));
        give(p);
    }

    /// Mit Auswahl (nach den Eigenschaften): Werkzeug, Bahn-Korrektur und Fräs-Werte bzw. die Plasma-Knöpfe.
    /// Drehbank und Schneideplotter: wie in der App nichts weiter (toolPicker/millParams nur Fräse, Bahn-Knöpfe nur
    /// Fräse und Plasma) – ihr Bereich (Drehteil bzw. Stift der Auswahl) steht oben im Reiter (plotwin.rs bed_panels)
    pub(crate) fn rp_object_cam(&mut self, ui: &mut egui::Ui) {
        let mode = self.project.bed_mode(self.project.active).to_string();
        if mode != "mill" && mode != "plasma" && mode != "laser" {
            return;
        }
        let mut p = take();
        self.rp_cache(&mut p);
        if mode == "mill" {
            self.rp_tool_picker(ui, &mut p);
        }
        if mode != "laser" {
            let t = self.tx.t("rp.pathMode");
            rpsect::show(ui, "rp.pathMode", &t, false, |ui| {
                self.rp_path_modes(ui, mode == "mill");
                if mode == "plasma" {
                    self.rp_plasma_op(ui);
                }
            });
        }
        if mode == "mill" {
            let t = self.tx.t("rp.millParams");
            rpsect::show(ui, "rp.millParams", &t, true, |ui| self.rp_mill_params(ui, &mut p, true));
        }
        give(p);
    }

    // -------------------------------------------------------------- Werkzeug (toolpkw.rs)

    fn rp_tool_picker(&mut self, ui: &mut egui::Ui, p: &mut Panel) {
        let t = self.tx.t("tool.section");
        rpsect::show(ui, "tool.section", &t, true, |ui| self.rp_tool_body(ui, p));
    }

    fn rp_tool_body(&mut self, ui: &mut egui::Ui, p: &mut Panel) {
        let Some(c) = &p.cache else { return };
        let tools = c.tools.clone();
        let def = c.tool.filter(|&i| i < tools.len());
        let sel = self.rp_selected();
        let pos = |id: Option<&Value>| id.and_then(Value::as_str).and_then(|id| tools.iter().position(|t| libdata::id_of(t) == id));
        const DEFAULT: &str = "__default__";
        const MIXED: &str = "__mixed__";
        let mut opts: Vec<(String, String)> = vec![];
        let (value, shown) = if !sel.is_empty() {
            let own: BTreeSet<Option<usize>> = sel.iter().map(|s| pos(s.get("toolId"))).collect();
            let (v, sh) = if own.len() > 1 {
                (MIXED.to_string(), None)
            } else {
                match own.into_iter().next().flatten() {
                    Some(i) => (libdata::id_of(&tools[i]).to_string(), Some(i)),
                    None => (DEFAULT.to_string(), def),
                }
            };
            if v == MIXED {
                opts.push((MIXED.into(), self.tx.t("tool.mixed")));
            }
            let name = def.map_or("–".to_string(), |i| tool_label(&tools, i));
            opts.push((DEFAULT.into(), self.tx.tv("tool.useDefault", &[("name", name)])));
            (v, sh)
        } else {
            (def.map(|i| libdata::id_of(&tools[i]).to_string()).unwrap_or_default(), def)
        };
        // Material der Bibliothek: Fräser, die für etwas anderes angehakt sind, stehen hinten und sagen, wofür
        let material = c.settings.json("cnc_craft_tool_settings").and_then(|s| s["material"].as_str().map(str::to_string)).unwrap_or_else(|| "softwood".into());
        let (other, fit): (Vec<usize>, Vec<usize>) = (0..tools.len()).partition(|&i| toolmats::wrong_for(&tools[i], &material));
        for &i in &fit {
            opts.push((libdata::id_of(&tools[i]).to_string(), tool_label(&tools, i)));
        }
        for &i in &other {
            opts.push((libdata::id_of(&tools[i]).to_string(), format!("{} ({})", tool_label(&tools, i), catalogwin::ticks_text(&tools[i], &self.tx))));
        }
        let n_sel = sel.len();
        let rest_value = (!sel.is_empty()).then(|| {
            let ids: BTreeSet<Option<usize>> = sel.iter().map(|s| pos(s.get("restToolId"))).collect();
            if ids.len() > 1 {
                MIXED.to_string()
            } else {
                ids.into_iter().next().flatten().map(|i| libdata::id_of(&tools[i]).to_string()).unwrap_or_default()
            }
        });
        // V-Carve mit flachem Boden (Issue #30): nur wenn alle gewählten Formen V-Carve sind
        let all_vcarve = !sel.is_empty() && sel.iter().all(|s| s.get("millingMode").and_then(Value::as_str) == Some("vcarve"));
        let clear_value = all_vcarve.then(|| {
            let ids: BTreeSet<Option<usize>> = sel.iter().map(|s| pos(s.get("vClearToolId"))).collect();
            if ids.len() > 1 {
                MIXED.to_string()
            } else {
                ids.into_iter().next().flatten().map(|i| libdata::id_of(&tools[i]).to_string()).unwrap_or_default()
            }
        });
        let w = ui.available_width();
        let mut pick = None;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 6.0, shown.map_or(MUTED, tool_color));
            // Farbpunkt 14, zwei Knöpfe je 24, drei Abstände je 6
            let cw = w - 80.0;
            pick = combo(ui, "tool", &value, &opts, cw, true);
            let edit = theme::icon_button(ui, &mut self.icons, theme::Look::Strip, Slot::Flow(Vec2::splat(24.0)), "pencil", 12.0, false, shown.is_some(), None);
            let edit_clicked = edit.on_hover_text(self.tx.t("tool.editTip")).clicked();
            let add = theme::icon_button(ui, &mut self.icons, theme::Look::Strip, Slot::Flow(Vec2::splat(24.0)), "plus", 12.0, false, true, None);
            // Werkzeug bearbeiten / neu: in der App ein Fenster, hier die Seite „Bibliothek“
            if add.on_hover_text(format!("{}\n\n{}", self.tx.t("tool.newTip"), self.tx.t("nat.rp.libPage"))).clicked() || edit_clicked {
                self.st.page = crate::shell::Page::Library;
            }
        });
        let info = shown.map_or_else(|| self.tx.t("tool.mixedInfo"), |i| tool_info(&tools[i], &self.tx));
        ui.add(egui::Label::new(RichText::new(info).font(theme::font(9.4, W::Regular)).color(MUTED)).wrap());
        if let Some(i) = shown.filter(|i| other.contains(i)) {
            let s = self.tx.tv("tl.mats.wrong", &[("for", catalogwin::ticks_text(&tools[i], &self.tx)), ("mat", self.tx.t(&format!("tl.mat.{material}")))]);
            ui.add(egui::Label::new(RichText::new(format!("⚠ {s}")).font(theme::font(9.4, W::Regular)).color(theme::WARNING)).wrap());
        }
        let mut rest_pick = None;
        if let Some(rv) = &rest_value {
            let mut ropts = vec![];
            if rv == MIXED {
                ropts.push((MIXED.to_string(), self.tx.t("tool.mixed")));
            }
            ropts.push((String::new(), self.tx.t("tool.restNone")));
            for i in 0..tools.len() {
                ropts.push((libdata::id_of(&tools[i]).to_string(), tool_label(&tools, i)));
            }
            rest_pick = row(ui, &self.tx.t("tool.rest"), &self.tx.t("tool.restTip"), |ui| combo(ui, "rest", rv, &ropts, 140.0, true));
        }
        let mut clear_pick = None;
        if let Some(cv) = &clear_value {
            let mut copts = vec![];
            if cv == MIXED {
                copts.push((MIXED.to_string(), self.tx.t("tool.mixed")));
            }
            copts.push((String::new(), self.tx.t("tool.restNone")));
            // nur Fräser mit flacher Stirn (v_clear in milljob.rs)
            for i in (0..tools.len()).filter(|&i| matches!(tools[i].get("type").and_then(Value::as_str).unwrap_or(""), "" | "endmill" | "bullnose" | "facemill")) {
                copts.push((libdata::id_of(&tools[i]).to_string(), tool_label(&tools, i)));
            }
            clear_pick = row(ui, &self.tx.t("tool.vClear"), &self.tx.t("tool.vClearTip"), |ui| combo(ui, "vclear", cv, &copts, 140.0, true));
        }
        let scope = if n_sel > 0 { self.tx.tv("tool.scopeSelection", &[("n", n_sel.to_string())]) } else { self.tx.t("tool.scopeDefault") };
        ui.add(egui::Label::new(RichText::new(scope).font(theme::font(9.2, W::Regular)).color(MUTED)).wrap());
        // „Werkzeuge zuweisen“: Fenster in opspanel.rs
        let t = self.tx.t("ops.assignTitle");
        if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 24.0)), Some("wrench"), &t, true).on_hover_text(self.tx.t("ops.assignTip")).clicked() {
            self.ops_assign_open();
        }
        if let Some(v) = pick {
            if n_sel > 0 {
                if v != MIXED {
                    let id = (v != DEFAULT).then_some(v.as_str());
                    self.rp_change(|shapes, sel, _| set_id(shapes, sel, "toolId", id));
                }
            } else if v != DEFAULT && v != MIXED {
                store_keys(self, &[("cnc_craft_active_tool_id", v)]);
            }
        }
        if let Some(v) = rest_pick.filter(|v| v != MIXED) {
            let id = (!v.is_empty()).then_some(v.as_str());
            self.rp_change(|shapes, sel, _| set_id(shapes, sel, "restToolId", id));
        }
        if let Some(v) = clear_pick.filter(|v| v != MIXED) {
            let id = (!v.is_empty()).then_some(v.as_str());
            self.rp_change(|shapes, sel, _| set_id(shapes, sel, "vClearToolId", id));
        }
    }

    // -------------------------------------------------------------- Bahn-Korrektur (offsetModes.ts)

    fn rp_path_modes(&mut self, ui: &mut egui::Ui, mill: bool) {
        let modes: Vec<String> = self.rp_selected().iter().map(|s| s.get("millingMode").and_then(Value::as_str).unwrap_or("").to_string()).collect();
        let same = modes.first().filter(|m| modes.iter().all(|x| x == *m)).cloned();
        // Plasma: nur außen, innen, Mitte, Tasche (only-mill in der App)
        let list: Vec<(&str, &str, &str, &str)> = crate::shell::PATH_MODES
            .iter()
            .take(if mill { 8 } else { 4 })
            .copied()
            .chain(mill.then_some(("inlay", "rp.inlay", "rp.inlayTip", "puzzle")))
            .collect();
        // Fräse: neun Knöpfe, drei Reihen zu dreien
        let cols = if mill { 3 } else { 4 };
        let gap = 4.0;
        let bw = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let mut set_mode = None;
        for chunk in list.chunks(cols) {
            ui.spacing_mut().item_spacing.y = gap;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (val, key, tip, icon) in chunk {
                    let on = same.as_deref() == Some(*val);
                    let (rect, resp) = ui.allocate_exact_size(vec2(bw, 40.0), Sense::click());
                    let p = ui.painter();
                    p.rect_filled(rect, 7, if on { ACCENT_GLOW } else if resp.hovered() { BG_PANEL2 } else { BG_INPUT });
                    p.rect_stroke(rect, 7, Stroke::new(1.0, if on { ACCENT } else { BORDER }), StrokeKind::Inside);
                    let fg = if on { TEXT } else { MUTED };
                    self.icons.paint(ui.ctx(), p, icon, Rect::from_center_size(pos2(rect.center().x, rect.min.y + 13.0), Vec2::splat(13.0)), fg);
                    p.text(pos2(rect.center().x, rect.min.y + 29.0), Align2::CENTER_CENTER, self.tx.t(key), theme::font(9.3, W::Semi), fg);
                    if resp.on_hover_text(self.tx.t(tip)).clicked() {
                        set_mode = Some(button_of(val).to_string());
                    }
                }
            });
        }
        // Inlay: eigenes Fenster (inlay.rs)
        if set_mode.as_deref() == Some("inlay") {
            self.inlay_open();
            return;
        }
        if let Some(m) = set_mode {
            self.rp_set_path_mode(&m);
        }
    }

    /// Bahn-Korrektur der Auswahl (Knopf im Feld oder Rechtsklick-Menü)
    pub(crate) fn rp_set_path_mode(&mut self, m: &str) {
        let mut log = vec![];
        let tx = &self.tx;
        let tools = if matches!(m, "vcarve" | "tslot") { self.rp_tools() } else { vec![] };
        let default = PANEL.with(|p| p.borrow().cache.as_ref().and_then(|c| c.tool)).filter(|&i| i < tools.len());
        Editor::change(&mut self.ed, &mut self.project, |shapes, sel, seed| {
            let before = crate::stepcut::carved(shapes);
            log = path_mode(shapes, sel, seed, m, tx);
            crate::stepcut::center_new(shapes, &before);
            if m == "vcarve" {
                log.extend(give_vbit(shapes, sel, &tools, default, tx));
            }
            if m == "tslot" {
                log.extend(give_tslot(shapes, sel, &tools, default, tx));
            }
        });
        self.refresh(false);
        for l in log {
            self.log(l);
        }
    }

    // -------------------------------------------------------------- Plasma: Bearbeitung der Auswahl (plasmaw.rs)

    fn rp_plasma_op(&mut self, ui: &mut egui::Ui) {
        let ops: BTreeSet<&str> = self.rp_selected().iter().map(|s| crate::plasmaspot::plasma_op_of(s)).collect();
        let cur = if ops.len() == 1 { ops.into_iter().next().unwrap_or("").to_string() } else { String::new() };
        let mut opts: Vec<(String, String)> = PLASMA_OPS.iter().map(|o| (o.to_string(), self.tx.t(&format!("pop.{o}")))).collect();
        if cur.is_empty() {
            opts.insert(0, (String::new(), self.tx.t("pop.mixed")));
        }
        if let Some(v) = row(ui, &self.tx.t("pop.label"), &self.tx.t("pop.tip"), |ui| combo(ui, "plasma-op", &cur, &opts, 130.0, true)) {
            self.rp_change(|shapes, sel, _| {
                set_plasma_op(shapes, sel, &v);
            });
        }
    }

    // -------------------------------------------------------------- Fräs-Werte (propin.rs)

    fn rp_mill_params(&mut self, ui: &mut egui::Ui, p: &mut Panel, has_sel: bool) {
        if has_sel {
            if let Some(c) = &p.cache {
                self.mprof_picker(ui, &c.tools, c.tool, &c.settings);
            }
        }
        {
            let sel = self.rp_selected();
            let foc = |n: &str| focused(ui, n);
            update(&mut p.f, &sel, &foc);
        }
        let mut todo: Vec<Edit> = vec![];
        // mitlaufende Formel der Frästiefe (livevars.rs)
        let vars = crate::livevars::Vars::of(&self.project);
        let depth_now = self.rp_selected().first().and_then(|s| crate::livevars::get(s, "depth")).map(str::to_string);
        let mut depth_fx = None;
        let f = &mut p.f;
        let tx = &self.tx;
        // Frästiefe: ohne Auswahl gilt sie für Formen ohne eigene Tiefe (cam.ts liest das Feld)
        ui.horizontal(|ui| {
            ui.label(RichText::new(tx.t("rp.depth")).font(theme::font(10.14, W::Bold)).color(WARNING));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                depth_fx = depth_in(ui, f, has_sel, depth_now.as_deref(), &vars, tx, &mut todo);
            });
        });
        settings::set_session(DEPTH_FIELD, f.depth.clone());
        // Zustellung und Bahnabstand gleich neben der Tiefe, „hin und her“ (stepcut.rs)
        let mut steps = vec![];
        if let Some(c) = p.cache.as_ref().filter(|_| has_sel) {
            let lib = crate::milljob::Lib { list: &c.tools, len: c.tools.len(), active: c.tool };
            steps = crate::stepcut::rows(ui, tx, &mut p.step, &self.rp_selected(), &lib);
        }
        // T-Nut: Einfahren und was der Fräser daraus macht
        let mut slot_in = None;
        let slots: Vec<Value> = self.rp_selected().into_iter().filter(|s| s.get("millingMode").and_then(Value::as_str) == Some("tslot")).cloned().collect();
        if let (Some(s), Some(c)) = (slots.first(), p.cache.as_ref().filter(|_| has_sel)) {
            let now = crate::tslot::Way::read(s.get("slotIn"));
            let now = if slots.iter().all(|s| crate::tslot::Way::read(s.get("slotIn")) == now) { now } else { "" };
            slot_in = row(ui, &tx.t("ops.slotIn"), &tx.t("ops.slotInTip"), |ui| combo(ui, "slot-in", now, &crate::opspanel::slot_opts(tx), 150.0, true));
            let lib = crate::milljob::Lib { list: &c.tools, len: c.tools.len(), active: c.tool };
            crate::opspanel::slot_note(ui, tx, lib.for_shape(s).map(|t| lib.t(t)), s.get("millingDepth").and_then(Value::as_f64).unwrap_or(f64::NAN));
        }
        let start_opts = vec![(String::new(), tx.t("rp.startH.top")), ("pocket".to_string(), tx.t("rp.startH.pocket")), ("own".to_string(), tx.t("rp.startH.own"))];
        if let Some(v) = row(ui, &tx.t("rp.startH"), &tx.t("rp.startHTip"), |ui| combo(ui, "start", &f.start_kind, &start_opts, 110.0, true)) {
            f.start_kind = v;
            todo.push(Edit::Start);
        }
        if f.start_kind == "own" && row(ui, &tx.t("rp.startHMm"), &tx.t("rp.startHTip"), |ui| text_in(ui, "start_mm", &mut f.start_mm, 60.0, true, "")) {
            todo.push(Edit::Start);
        }
        if has_sel {
            rpsect::more(ui, "rp-adv-mill", &tx.t("rp.advanced"), |ui| {
                Self::rp_advanced(ui, tx, f, &mut todo, &self.rp_selected());
            });
        }
        if let Some(c) = p.cache.as_ref() {
            let lib = crate::milljob::Lib { list: &c.tools, len: c.tools.len(), active: c.tool };
            for e in steps {
                self.rp_change(|shapes, sel, _| crate::stepcut::apply(shapes, sel, &lib, &e));
            }
        }
        if let Some(w) = slot_in {
            self.rp_change(|shapes, sel, _| {
                for s in sel_mut(shapes, sel).filter(|s| s.get("millingMode").and_then(Value::as_str) == Some("tslot")) {
                    put(s, "slotIn", json!(w));
                }
            });
        }
        if let Some(text) = depth_fx {
            match self.ed.bind_depth(&mut self.project, &text) {
                Ok(()) => self.refresh(false),
                Err(no) => {
                    self.formula_refused(&no);
                }
            }
        }
        for e in todo {
            let f = p.f.clone();
            if !has_sel {
                continue;
            }
            self.rp_change(|shapes, sel, _| {
                apply(shapes, sel, &f, e);
            });
        }
    }

    fn rp_advanced(ui: &mut egui::Ui, tx: &Texts, f: &mut Fields, todo: &mut Vec<Edit>, sel: &[&Value]) {
        if row(ui, &tx.t("rp.finish"), &tx.t("rp.finishTip"), |ui| text_in(ui, "finish", &mut f.finish, 60.0, true, "")) {
            todo.push(Edit::Finish);
        }
        if row(ui, &tx.t("rp.finishFeed"), &tx.t("rp.finishFeedTip"), |ui| text_in(ui, "finish-feed", &mut f.finish_feed, 60.0, true, "")) {
            todo.push(Edit::FinishFeed);
        }
        if sel.iter().any(|s| side_fits(s)) {
            let side_opts = vec![(String::new(), tx.t("rp.lineSide.on")), ("left".into(), tx.t("rp.lineSide.left")), ("right".into(), tx.t("rp.lineSide.right"))];
            if let Some(v) = row(ui, &tx.t("rp.lineSide"), &tx.t("rp.lineSideTip"), |ui| combo(ui, "line-side", &f.line_side, &side_opts, 110.0, true)) {
                f.line_side = v;
                todo.push(Edit::LineSide);
            }
        }
        let dir_opts = vec![(String::new(), tx.t("rp.millDir.default")), ("climb".into(), tx.t("rp.millDir.climb")), ("conventional".into(), tx.t("rp.millDir.conventional"))];
        // offen: keine Seite, Gleich-/Gegenlauf wirkt nicht (issue #35); geschlossen auf der Linie wie außen
        let dir_on = sel.is_empty() || sel.iter().any(|s| dir_fits(s));
        let dir_tip = tx.t(if dir_on { "rp.millDirTip" } else { "rp.millDirNoSide" });
        if let Some(v) = row(ui, &tx.t("rp.millDir"), &dir_tip, |ui| combo(ui, "mill-dir", &f.mill_dir, &dir_opts, 110.0, dir_on)) {
            f.mill_dir = v;
            todo.push(Edit::MillDir);
        }
        let lead_tip = tx.t("rp.leadTip");
        if rpsect::check(ui, &tx.t("rp.leadIn"), &mut f.lead_in, true).on_hover_text(&lead_tip).changed() {
            todo.push(Edit::Lead);
        }
        if rpsect::check(ui, &tx.t("rp.leadOut"), &mut f.lead_out, true).on_hover_text(&lead_tip).changed() {
            todo.push(Edit::Lead);
        }
        let lead_opts = vec![("arc".to_string(), tx.t("rp.leadArc")), ("line".to_string(), tx.t("rp.leadLine"))];
        row(ui, &tx.t("rp.leadSize"), &lead_tip, |ui| {
            if text_in(ui, "lead_len", &mut f.lead_len, 54.0, true, "") {
                todo.push(Edit::Lead);
            }
            if let Some(v) = combo(ui, "lead-type", &f.lead_type, &lead_opts, 74.0, true) {
                f.lead_type = v;
                todo.push(Edit::Lead);
            }
        });
        // Trochoidal: nur geschlossene Formen außen/innen; passt keine, ist das Häkchen gesperrt
        let tro_any = sel.iter().any(|s| tro_fits(s));
        if rpsect::check(ui, &tx.t("rp.tro"), &mut f.tro, tro_any).on_hover_text(tx.t("rp.troTip")).changed() {
            todo.push(Edit::Tro);
        }
        if f.tro {
            for (name, key, tip, buf, hint) in [
                ("tro_w", "rp.troW", "rp.troWTip", &mut f.tro_w, ""),
                ("tro_step", "rp.troStep", "rp.troStepTip", &mut f.tro_step, ""),
                ("tro_down", "rp.troDown", "rp.troDownTip", &mut f.tro_down, "rp.troDownPh"),
            ] {
                let hint = if hint.is_empty() { String::new() } else { tx.t(hint) };
                if row(ui, &tx.t(key), &tx.t(tip), |ui| text_in(ui, name, buf, 60.0, true, &hint)) {
                    todo.push(Edit::Tro);
                }
            }
        }
        // Flöte: nur offene Linien „auf Linie“
        let flute_any = sel.iter().any(|s| flute_fits(s));
        if rpsect::check(ui, &tx.t("rp.flute"), &mut f.flute, flute_any).on_hover_text(tx.t("rp.fluteTip")).changed() {
            todo.push(Edit::Flute);
        }
        if f.flute {
            for (name, key, tip, buf) in [
                ("flute_in", "rp.fluteIn", "rp.fluteInTip", &mut f.flute_in),
                ("flute_start", "rp.fluteStart", "rp.fluteStartTip", &mut f.flute_start),
                ("flute_out", "rp.fluteOut", "rp.fluteOutTip", &mut f.flute_out),
                ("flute_end", "rp.fluteEnd", "rp.fluteEndTip", &mut f.flute_end),
            ] {
                if row(ui, &tx.t(key), &tx.t(tip), |ui| text_in(ui, name, buf, 60.0, true, "")) {
                    todo.push(Edit::Flute);
                }
            }
            let ease = if f.flute_linear { "linear" } else { "smooth" };
            let opts = vec![("smooth".to_string(), tx.t("rp.fluteSmooth")), ("linear".to_string(), tx.t("rp.fluteLinear"))];
            if let Some(v) = row(ui, &tx.t("rp.fluteEase"), &tx.t("rp.fluteEaseTip"), |ui| combo(ui, "flute-ease", ease, &opts, 110.0, true)) {
                f.flute_linear = v == "linear";
                todo.push(Edit::Flute);
            }
        }
    }

    // -------------------------------------------------------------- Laser-Ebenen / Plasma-Schnitte (layerh.rs, laserw.rs, plasmaw.rs)

    fn rp_list(&mut self, ui: &mut egui::Ui, p: &mut Panel, k: Kind) {
        let key = if k == Kind::Laser { "laser.layers" } else { "plasma.cuts" };
        let t = self.tx.t(key);
        rpsect::show(ui, key, &t, false, |ui| self.rp_list_body(ui, p, k));
    }

    fn rp_list_body(&mut self, ui: &mut egui::Ui, p: &mut Panel, k: Kind) {
        let Some(c) = &p.cache else { return };
        let laser = k == Kind::Laser;
        let (items, active) = if laser { (c.layers.clone(), c.layer) } else { (c.cuts.clone(), c.cut) };
        let key = if laser { "laserLayerId" } else { "plasmaCutId" };
        // Ebene einer Form: eigene, sonst Standard, sonst die erste (layerForShape / cutForShape)
        let of = |s: &Value| -> Option<usize> { s.get(key).and_then(Value::as_str).and_then(|id| items.iter().position(|x| libdata::id_of(x) == id)).or(active).or((!items.is_empty()).then_some(0)) };
        let sig = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (laser, active, self.project.laser_step(), self.project.bed_mode(self.project.active)).hash(&mut h);
            items.iter().for_each(|x| libdata::id_of(x).hash(&mut h));
            h.finish()
        };
        let known = p.used.as_ref().filter(|(s, k, ..)| *s == sig && self.ed.is_key(&self.project, k)).map(|(.., u, c)| (u.clone(), c.clone()));
        let (sel_used, counts) = known.unwrap_or_else(|| {
            let used: BTreeSet<Option<usize>> = self.rp_selected().iter().map(|s| of(s)).collect();
            let mut counts = vec![0usize; items.len()];
            // Schritt 2 „Lasern“ einer Fräse: die gefrästen Formen gehören zu keiner Laser-Ebene
            for s in self.project.shapes().iter().filter(|s| crate::laserstep::here(&self.project, s)) {
                if let Some(i) = of(s) {
                    counts[i] += 1;
                }
            }
            p.used = Some((sig, self.ed.key(&self.project), used.clone(), counts.clone()));
            (used, counts)
        });
        let n_sel = self.ed.sel.len();
        let tip = self.tx.t(match (laser, n_sel > 0) {
            (true, true) => "laser.rowTipAssign",
            (true, false) => "laser.rowTipDefault",
            (false, true) => "plasma.rowTipAssign",
            (false, false) => "plasma.rowTipDefault",
        });
        // wie .menu-body.rp-box (bg-input, Rand 8) mit .ll-row-Zeilen (mount_layer_rows in src-ui/jobw.rs)
        let mut act: Option<(&str, usize)> = None;
        // Haken „Lasern“ (laserout.rs): Ebenen ohne ihn, dazu die Formen, die deshalb nicht in den Auftrag kommen
        let quiet: Vec<bool> = if laser { crate::laserout::ids(&self.project) } else { vec![] }.iter().fold(vec![false; items.len()], |mut v, id| {
            items.iter().zip(&mut v).filter(|(x, _)| libdata::id_of(x) == id).for_each(|(_, q)| *q = true);
            v
        });
        let made = |s: &&Value| crate::laserstep::here(&self.project, s) && crate::drawlayers::made(s) && !crate::shapes::truthy(s.get("keepOut"));
        // Auge, Schloss und Deckkraft (laserview.rs): nur Anzeige und Schutz, der Auftrag bleibt gleich
        let view = if laser { crate::laserview::of(&self.project) } else { vec![] };
        let flags: Vec<crate::laserview::Flags> = items.iter().map(|x| crate::laserview::flags(&view, libdata::id_of(x))).collect();
        let n_secret = if flags.iter().any(|f| f.hidden) { self.project.shapes().iter().filter(made).filter(|s| of(s).is_some_and(|i| flags[i].hidden && !quiet[i])).count() } else { 0 };
        let light = self.light();
        let mut fade: Option<(usize, u8)> = None;
        let n_quiet = if quiet.contains(&true) { self.project.shapes().iter().filter(made).filter(|s| of(s).is_some_and(|i| quiet[i])).count() } else { 0 };
        rpsect::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let w = ui.available_width();
            let n = items.len();
            for (i, it) in items.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
                let on = sel_used.contains(&Some(i));
                let pnt = ui.painter().clone();
                // die Zeile der Auswahl: beim Laser in der Farbe der Ebene, wie der Rahmen auf der Zeichenfläche
                let green = if laser {
                    let c = crate::libtab::hex(libdata::text(it, "color"));
                    crate::laserview::readable([c.r(), c.g(), c.b()], light)
                } else {
                    egui::Color32::from_rgb(0x34, 0xd1, 0x7b)
                };
                pnt.rect_filled(r, 8, theme::BG_PANEL);
                if on {
                    pnt.rect_filled(r, 8, green.gamma_multiply(0.08));
                }
                let row_hover = ui.rect_contains_pointer(r);
                if on || row_hover {
                    pnt.rect_stroke(r, 8, Stroke::new(1.0, if on { green } else { BORDER }), StrokeKind::Inside);
                }
                let mut over_btn = false;
                let faint = if quiet[i] { 0.4 } else { 1.0 };
                let mut x0 = r.min.x + 7.0;
                if laser {
                    let sr = Rect::from_min_size(pos2(x0, r.center().y - 7.0), vec2(24.5, 14.0));
                    let b = ui.interact(sr.expand2(vec2(5.0, 9.0)), ui.scope_id().with(("rp-row-out", i)), Sense::click());
                    let name = libdata::text(it, "name");
                    b.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, !quiet[i], name));
                    let t = ui.ctx().animate_bool_with_time(b.id.with("switch"), !quiet[i], 0.12);
                    crate::controls::switch(&pnt, sr, t, b.hovered() || b.has_focus(), 1.0);
                    over_btn = b.hovered();
                    if b.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(self.tx.t("laser.outTip")).clicked() {
                        act = Some(("out", i));
                    }
                    x0 = sr.max.x + 7.0;
                }
                // Farbfeld 18 × 18, „▦“ bei Füll-Ebenen
                let sw = Rect::from_min_size(pos2(x0, r.center().y - 9.0), Vec2::splat(18.0));
                pnt.rect_filled(sw, 4, crate::libtab::hex(libdata::text(it, "color")).gamma_multiply(faint));
                if laser && libdata::text(it, "mode") != "line" {
                    // „▦“ in rgba(0,0,0,0.65) bei 0.7rem: wirkt als kleines dunkles Feld in der Mitte
                    pnt.rect_filled(Rect::from_center_size(sw.center(), Vec2::splat(7.0)), 1, egui::Color32::from_black_alpha(110));
                }
                let tx0 = sw.max.x + 7.0;
                // rechts: ▲ ▼ ✎ (blass, beim Überfahren der Zeile voll), davor die Zahl der Formen
                // beim Laser: Auge, Schloss, ▲ über ▼, ✎ und „…“
                let bx = [r.max.x - 49.0, r.max.x - 35.0, r.max.x - 21.0];
                let slot = |k: f32| r.max.x - 13.0 - 16.0 * k;
                let right = if laser { slot(4.0) - 15.0 } else { bx[0] - 7.0 };
                let mut count_w = 0.0;
                if counts[i] > 0 {
                    let g = pnt.layout_no_wrap(counts[i].to_string(), theme::font(9.1, W::Regular), MUTED);
                    count_w = g.size().x.max(12.0) + 7.0;
                    pnt.galley(pos2(right - g.size().x, r.center().y - g.size().y / 2.0), g, MUTED);
                }
                let text_clip = pnt.with_clip_rect(Rect::from_min_max(pos2(tx0, r.min.y), pos2(right - count_w, r.max.y)));
                let name = libdata::text(it, "name").to_string();
                let name_col = if quiet[i] { MUTED } else { TEXT };
                let ng = pnt.layout_no_wrap(name, theme::font(10.14, W::Regular), name_col);
                let nw = ng.size().x;
                text_clip.galley(pos2(tx0, r.min.y + 11.0 - ng.size().y / 2.0), ng, name_col);
                if active == Some(i) {
                    // .ll-def: kleines Schild mit Rand
                    let dg = pnt.layout_no_wrap(self.tx.t("laser.default"), theme::font(8.06, W::Regular), MUTED);
                    let dr = Rect::from_min_size(pos2(tx0 + nw + 6.0, r.min.y + 11.0 - dg.size().y / 2.0 - 1.0), vec2(dg.size().x + 6.0, dg.size().y + 2.0));
                    text_clip.rect_stroke(dr, 3, Stroke::new(1.0, BORDER), StrokeKind::Inside);
                    text_clip.galley(pos2(dr.min.x + 3.0, dr.min.y + 1.0), dg, MUTED);
                }
                let info = if laser { libdata::layer_info(it, &self.tx) } else { libdata::cut_info(it, &self.tx) };
                text_clip.text(pos2(tx0, r.min.y + 25.5), Align2::LEFT_CENTER, info, theme::font(8.84, W::Regular), MUTED);
                if laser {
                    let f = flags[i];
                    for (k, a, on, tip) in [(4.0, "eye", f.hidden, if f.hidden { "nat.dl.show" } else { "laser.view.hide" }), (3.0, "lock", f.locked, if f.locked { "nat.dl.unlock" } else { "laser.view.lock" }), (0.0, "more", f.fade < 100, "nat.dl.more")] {
                        let br = Rect::from_center_size(pos2(slot(k), r.center().y), vec2(16.0, 26.0));
                        let b = ui.interact(br, ui.scope_id().with(("rp-row-view", i, a)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        over_btn |= b.hovered();
                        let name = format!("{} {}", self.tx.t(tip), libdata::text(it, "name"));
                        b.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &name));
                        // was nicht wie üblich ist, fällt immer auf
                        let col = if on { WARNING } else { TEXT.gamma_multiply(if b.hovered() || b.has_focus() { 1.0 } else if row_hover { 0.7 } else { 0.35 }) };
                        let sq = Rect::from_center_size(br.center(), Vec2::splat(12.5));
                        match a {
                            "eye" if on => self.icons.paint_own(ui.ctx(), &pnt, "eyeOff", crate::layerwin::EYE_OFF, 1.7, sq, col),
                            "eye" => self.icons.paint(ui.ctx(), &pnt, "eye", sq, col),
                            "lock" => self.icons.paint(ui.ctx(), &pnt, if on { "lock" } else { "unlock" }, sq, col),
                            _ => {
                                for d in [-4.0, 0.0, 4.0] {
                                    pnt.circle_filled(br.center() + vec2(0.0, d), 1.3, col);
                                }
                            }
                        }
                        if a == "more" {
                            egui::Popup::menu(&b).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                                ui.set_min_width(190.0);
                                if let Some(v) = crate::layerwin::fade_slider(ui, &self.tx, f.fade) {
                                    fade = Some((i, v));
                                }
                                ui.separator();
                                for (key, what, can) in [
                                    ("nat.dl.only", "only", n > 1),
                                    ("nat.dl.showAll", "showAll", flags.iter().any(|f| f.hidden)),
                                    ("nat.dl.lockOthers", "lockOthers", n > 1),
                                    ("nat.dl.unlockAll", "unlockAll", flags.iter().any(|f| f.locked)),
                                ] {
                                    if ui.add_enabled(can, egui::Button::new(self.tx.t(key))).clicked() {
                                        act = Some((what, i));
                                        ui.close();
                                    }
                                }
                            });
                        }
                        if b.on_hover_text(self.tx.t(tip)).clicked() && a != "more" {
                            act = Some((a, i));
                        }
                    }
                }
                for (j, (a, t)) in [("up", "laser.upTip"), ("down", "laser.downTip"), ("edit", if laser { "laser.editTip" } else { "plasma.editTip" })].into_iter().enumerate() {
                    let br = match (laser, a) {
                        (true, "edit") => Rect::from_center_size(pos2(slot(1.0), r.center().y), vec2(16.0, 26.0)),
                        (true, _) => Rect::from_center_size(pos2(slot(2.0), r.center().y + if a == "up" { -7.0 } else { 7.0 }), vec2(16.0, 14.0)),
                        _ => Rect::from_center_size(pos2(bx[j] + 7.0, r.center().y), vec2(14.0, 18.0)),
                    };
                    let disabled = (a == "up" && i == 0) || (a == "down" && i + 1 == n);
                    let b = ui.interact(br, ui.scope_id().with(("rp-row-btn", k.id(), i, a)), if disabled { Sense::hover() } else { Sense::click() });
                    if b.hovered() {
                        over_btn = true;
                    }
                    let alpha = if disabled { 0.25 * if row_hover { 1.0 } else { 0.35 } } else if row_hover { 1.0 } else { 0.35 };
                    let col = TEXT.gamma_multiply(alpha);
                    let c = br.center();
                    match a {
                        "up" => {
                            pnt.add(egui::Shape::convex_polygon(vec![c + vec2(0.0, -3.5), c + vec2(3.5, 2.5), c + vec2(-3.5, 2.5)], col, Stroke::NONE));
                        }
                        "down" => {
                            pnt.add(egui::Shape::convex_polygon(vec![c + vec2(-3.5, -2.5), c + vec2(3.5, -2.5), c + vec2(0.0, 3.5)], col, Stroke::NONE));
                        }
                        _ => self.icons.paint(ui.ctx(), &pnt, "pencil", Rect::from_center_size(c, Vec2::splat(11.0)), col),
                    }
                    if !disabled && b.on_hover_text(self.tx.t(t)).clicked() {
                        act = Some((a, i));
                    }
                }
                if !over_btn {
                    let resp = resp.on_hover_text(&tip);
                    if resp.double_clicked() {
                        act = Some(("edit", i));
                    } else if resp.clicked() && act.is_none() {
                        act = Some(("pick", i));
                    }
                }
            }
            ui.add_space(3.0);
            let t = self.tx.t(if laser { "laser.newLayer" } else { "plasma.newCut" });
            let tipn = self.tx.t(if laser { "laser.newTip" } else { "plasma.newTip" });
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("plus"), &t, true).on_hover_text(format!("{tipn}\n\n{}", self.tx.t("nat.rp.libPage"))).clicked() {
                act = Some(("edit", usize::MAX));
            }
            ui.add_space(3.0);
            let scope = if n_sel > 0 {
                self.tx.tv(if laser { "laser.scopeSelection" } else { "plasma.scopeSelection" }, &[("n", n_sel.to_string())])
            } else {
                self.tx.t(if laser { "laser.scopeDefault" } else { "plasma.scopeDefault" })
            };
            ui.add(egui::Label::new(RichText::new(scope).font(theme::font(9.1, W::Regular)).color(MUTED)).wrap());
            if n_secret > 0 {
                let names: Vec<&str> = items.iter().enumerate().filter(|(i, _)| flags[*i].hidden && !quiet[*i] && counts[*i] > 0).map(|(_, x)| libdata::text(x, "name")).collect();
                let t = self.tx.tv("laser.view.made", &[("n", n_secret.to_string()), ("names", names.join(", "))]);
                ui.add(egui::Label::new(RichText::new(t).font(theme::font(9.1, W::Semi)).color(WARNING)).wrap());
            }
            if flags.iter().any(|f| f.hidden || f.locked) {
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    for (key, what, can) in [("nat.dl.showAll", "showAll", flags.iter().any(|f| f.hidden)), ("nat.dl.unlockAll", "unlockAll", flags.iter().any(|f| f.locked))] {
                        if can && ui.button(self.tx.t(key)).clicked() {
                            act = Some((what, 0));
                        }
                    }
                });
            }
            if n_quiet > 0 {
                let t = self.tx.tv("laser.outLeft", &[("n", n_quiet.to_string())]);
                ui.add(egui::Label::new(RichText::new(t).font(theme::font(9.1, W::Semi)).color(WARNING)).wrap());
            }
        });
        if let Some((i, v)) = fade {
            let id = libdata::id_of(&items[i]).to_string();
            self.laser_fade(&id, v);
        }
        let Some((a, i)) = act else { return };
        let ids: Vec<String> = items.iter().map(|x| libdata::id_of(x).to_string()).collect();
        match a {
            "eye" => self.laser_view_set(&ids[i..=i], |_, f| f.hidden = !f.hidden),
            "lock" => self.laser_view_set(&ids[i..=i], |_, f| f.locked = !f.locked),
            "only" => self.laser_view_set(&ids, |id, f| f.hidden = id != ids[i]),
            "showAll" => self.laser_view_set(&ids, |_, f| f.hidden = false),
            // die gewählte bleibt frei, sonst wäre alles gesperrt
            "lockOthers" => self.laser_view_set(&ids, |id, f| f.locked = id != ids[i]),
            "unlockAll" => self.laser_view_set(&ids, |_, f| f.locked = false),
            "out" => {
                self.ed.set_laser_out(&mut self.project, libdata::id_of(&items[i]), quiet[i]);
                self.refresh(false);
            }
            // bearbeiten / neu: die Seite „Bibliothek“ (in der App ein Fenster)
            "edit" => self.st.page = crate::shell::Page::Library,
            "pick" => {
                let id = libdata::id_of(&items[i]).to_string();
                if n_sel > 0 {
                    self.ed.set_field(&mut self.project, key, json!(id));
                    self.refresh(false);
                } else {
                    let (_, active_key, _) = k.keys();
                    if let Some(ak) = active_key {
                        store_keys(self, &[(ak, id)]);
                    }
                }
            }
            dir => {
                // Reihenfolge = Reihenfolge beim Lasern/Schneiden: die Liste geht in die Datei des Probestücks
                let id = libdata::id_of(&items[i]).to_string();
                let Some(c) = &p.cache else { return };
                let mut libs = Libs::load(&c.settings, &self.tx);
                libs.shift(k, &id, if dir == "up" { -1 } else { 1 });
                let mut own = Store::load();
                libs.store(k, &mut own);
                if let Err(e) = own.save() {
                    self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
                }
                reload();
                p.cache = None;
                self.lib.forget_cache();
            }
        }
    }

    // -------------------------------------------------------------- Unter-Reiter „Haltestege“

    pub(crate) fn rp_tabs_tab(&mut self, ui: &mut egui::Ui) {
        if self.ed.sel.is_empty() {
            self.note_box(ui, &self.tx.t("rp.noSel"));
            return;
        }
        let mode = self.project.bed_mode(self.project.active).to_string();
        if mode == "lathe" || mode == "plotter" {
            return;
        }
        let mill = mode == "mill";
        if mill {
            // weitere Bearbeitungen (Fase, Gewinde … je Form): opspanel.rs
            self.ops_ui(ui);
        }
        let mut p = take();
        {
            let sel = self.rp_selected();
            let foc = |n: &str| focused(ui, n);
            update(&mut p.f, &sel, &foc);
        }
        let sel_owned: Vec<Value> = self.rp_selected().into_iter().cloned().collect();
        let sel: Vec<&Value> = sel_owned.iter().collect();
        let mut todo: Vec<Edit> = vec![];
        let tx = &self.tx;
        let f = &mut p.f;
        let title = tx.t("rp.tabsTitle");
        rpsect::show(ui, "rp.tabsTitle", &title, true, |ui| {
        let tab_opts = vec![("auto".to_string(), tx.t("rp.tabsAuto")), ("manual".to_string(), tx.t("rp.tabsManual"))];
        if let Some(v) = row(ui, &tx.t("rp.tabsMode"), &tx.t("rp.tabsModeTip"), |ui| combo(ui, "tab-mode", &f.tab_mode, &tab_opts, 110.0, true)) {
            f.tab_mode = v;
            todo.push(Edit::TabMode);
        }
        if row(ui, &tx.t("rp.tabsN"), &tx.t("rp.tabsTip"), |ui| text_in(ui, "tab_n", &mut f.tab_n, 60.0, true, "")) {
            todo.push(Edit::TabN);
        }
        let w = ui.available_width();
        let t = tx.t("rp.tabsTool");
        // Stege mit der Maus auf die Kontur setzen (Werkzeug der Zeichenfläche, tabtool.rs)
        let tool_on = crate::tabtool::on();
        let b = theme::text_button(ui, &mut self.icons, if tool_on { Btn::Primary } else { Btn::Secondary }, Slot::Flow(vec2(w, 24.0)), Some("pin"), &t, true).on_hover_text(tx.t("rp.tabsToolTip"));
        if b.clicked() {
            crate::tabtool::set_on(!tool_on);
            self.ed.tool = crate::edit::Tool::Select;
        }
        if row(ui, &tx.t("rp.tabsLen"), &tx.t("rp.tabsTip"), |ui| text_in(ui, "tab_w", &mut f.tab_w, 60.0, true, "")) {
            todo.push(Edit::TabW);
        }
        if mill {
            if row(ui, &tx.t("rp.tabsH"), &tx.t("rp.tabsTip"), |ui| text_in(ui, "tab_h", &mut f.tab_h, 60.0, true, "")) {
                todo.push(Edit::TabH);
            }
            // Zwiebelhaut: nur geschlossene Formen außen/innen
            let fits = skin_fits_any(&sel);
            row(ui, &tx.t("rp.skin"), &tx.t("rp.skinTip"), |ui| {
                if text_in(ui, "skin_h", &mut f.skin_h, 64.0, fits, "") {
                    todo.push(Edit::SkinH);
                }
                if ui.add_enabled(fits, crate::controls::Check::without_text(&mut f.skin_on)).changed() {
                    todo.push(Edit::Skin);
                }
            });
            if f.skin_on {
                if rpsect::check(ui, &tx.t("rp.skinCut"), &mut f.skin_cut, true).on_hover_text(tx.t("rp.skinCutTip")).changed() {
                    todo.push(Edit::Skin);
                }
                if f.skin_cut && row(ui, &tx.t("rp.skinFeed"), &tx.t("rp.skinFeedTip"), |ui| text_in(ui, "skin_feed", &mut f.skin_feed, 64.0, true, &tx.t("rp.skinAuto"))) {
                    todo.push(Edit::Skin);
                }
            }
        }
        });
        for e in todo {
            let f = p.f.clone();
            self.rp_change(|shapes, sel, _| {
                apply(shapes, sel, &f, e);
            });
        }
        give(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(id: &str, x0: f64, y0: f64, x1: f64, y1: f64, mode: &str) -> Value {
        json!({ "id": id, "type": "polyline", "closed": true, "points": [{"x": x0, "y": y0}, {"x": x1, "y": y0}, {"x": x1, "y": y1}, {"x": x0, "y": y1}],
            "x": x0, "y": y0, "w": x1 - x0, "h": y1 - y0, "rotation": 0, "millingMode": mode, "millingDepth": -2 })
    }

    #[test]
    fn op_lengths_follow_the_inch_setting() {
        for n in ["ops-0-depth", "ops-3-cw", "ops-1-cd", "ops-2-td", "ops-0-tp"] {
            assert!(is_op_length(n), "{n}");
        }
        for n in ["ops-0-tn", "ops-0-kind", "depth", "ops-x-depth", "finish"] {
            assert!(!is_op_length(n), "{n}");
        }
    }

    #[test]
    fn numbers_like_javascript() {
        assert_eq!(parse_float(" 2,5"), 2.0);
        assert_eq!(parse_float("-0.5mm"), -0.5);
        assert_eq!(parse_float(".5"), 0.5);
        assert_eq!(parse_float("1e2x"), 100.0);
        assert!(parse_float("").is_nan() && parse_float("abc").is_nan() && parse_float("-").is_nan());
        assert_eq!(jn(2.0).to_string(), "2");
        assert_eq!(jn(-0.0).to_string(), "0");
        assert_eq!(jn(0.25).to_string(), "0.25");
    }

    #[test]
    fn fields_go_to_the_shapes_like_in_the_app() {
        let mut shapes = vec![rect("a", 0.0, 0.0, 20.0, 20.0, "outside"), rect("b", 40.0, 0.0, 60.0, 20.0, "pocket")];
        let all: BTreeSet<usize> = [0, 1].into();
        let mut f = Fields { tab_n: "3.6".into(), tab_w: "x".into(), tab_h: "2".into(), ..Default::default() };
        assert!(apply(&mut shapes, &all, &f, Edit::TabN));
        assert_eq!((&shapes[0]["tabN"], &shapes[0]["tabLen"], &shapes[0]["tabH"], &shapes[0]["tabMode"]), (&json!(4), &json!(5), &json!(2), &json!("auto")));
        f.tab_mode = "manual".into();
        apply(&mut shapes, &all, &f, Edit::TabMode);
        assert_eq!(shapes[1]["tabPts"], json!([0.125, 0.375, 0.625, 0.875]));
        // selbst gesetzt: eine andere Länge ändert die Anzahl nicht mehr
        f.tab_n = "9".into();
        apply(&mut shapes, &all, &f, Edit::TabW);
        assert_eq!(shapes[0]["tabN"], json!(4));
        // Starthöhe
        f.start_kind = "own".into();
        f.start_mm = "900".into();
        apply(&mut shapes, &all, &f, Edit::Start);
        assert_eq!(shapes[0]["millStart"], json!(500));
        f.start_kind = "pocket".into();
        apply(&mut shapes, &all, &f, Edit::Start);
        assert_eq!(shapes[1]["millStart"], json!("pocket"));
        f.start_kind = String::new();
        apply(&mut shapes, &all, &f, Edit::Start);
        assert!(shapes[1].get("millStart").is_none());
        // Trochoidal nur an der Form außen, Flöte an keiner
        f.tro = true;
        f.tro_w = "500".into();
        apply(&mut shapes, &all, &f, Edit::Tro);
        assert_eq!((&shapes[0]["tro"], &shapes[0]["troW"], &shapes[0]["troStep"]), (&json!(true), &json!(200), &json!(10)));
        assert!(shapes[1].get("tro").is_none());
        f.flute = true;
        apply(&mut shapes, &all, &f, Edit::Flute);
        assert!(shapes.iter().all(|s| s.get("flute").is_none()));
        // An-/Wegfahren, Schlichten, Richtung
        f.lead_in = true;
        f.lead_len = "0".into();
        apply(&mut shapes, &all, &f, Edit::Lead);
        assert_eq!((&shapes[0]["leadType"], &shapes[0]["leadLen"]), (&json!("arc"), &json!(3)));
        f.finish = "7".into();
        apply(&mut shapes, &all, &f, Edit::Finish);
        assert_eq!(shapes[0]["finishAllow"], json!(5));
        f.mill_dir = "nonsense".into();
        apply(&mut shapes, &all, &f, Edit::MillDir);
        assert!(shapes[0].get("millDir").is_none());
        // Zwiebelhaut nur, wo sie passt (Tasche: nein)
        f.skin_on = true;
        f.skin_h = "9".into();
        f.skin_cut = true;
        f.skin_feed = "4".into();
        apply(&mut shapes, &all, &f, Edit::Skin);
        assert_eq!((&shapes[0]["skinH"], &shapes[0]["skinCut"], &shapes[0]["skinFeed"]), (&json!(3), &json!(true), &json!(10)));
        assert!(shapes[1].get("skinH").is_none());
        // die Felder zeigen danach, was an der ersten Form steht
        let mut shown = Fields::default();
        update(&mut shown, &[&shapes[0], &shapes[1]], &|_| false);
        assert_eq!((shown.tab_n.as_str(), shown.tab_mode.as_str(), shown.skin_h.as_str(), shown.finish.as_str(), shown.tro_w.as_str()), ("4", "manual", "3", "5", "200"));
        assert!(shown.tro && shown.skin_on && shown.skin_cut && shown.lead_in && !shown.lead_out);
    }

    /// V-Carve ohne V-Stichel würde stumm übersprungen (Issue #28): der erste V-Stichel kommt an die Form
    #[test]
    fn vcarve_gets_a_vbit() {
        let tx = Texts::new("en");
        let tools = vec![
            json!({ "id": "t1", "name": "Mill", "type": "endmill", "diameter": 3 }),
            json!({ "id": "t2", "name": "Chamfer", "type": "chamfer", "diameter": 6 }),
            json!({ "id": "t3", "name": "V60", "type": "vbit", "diameter": 6, "angle": 60 }),
        ];
        let mut shapes = vec![rect("a", 0.0, 0.0, 10.0, 10.0, "vcarve"), rect("b", 20.0, 0.0, 30.0, 10.0, "vcarve"), rect("c", 40.0, 0.0, 50.0, 10.0, "pocket"), rect("d", 60.0, 0.0, 70.0, 10.0, "vcarve")];
        shapes[0]["toolId"] = json!("t1");
        shapes[3]["toolId"] = json!("t3");
        let all: BTreeSet<usize> = (0..4).collect();
        // b hat kein eigenes Werkzeug, das gewählte ist der Schaftfräser
        let log = give_vbit(&mut shapes, &all, &tools, Some(0), &tx);
        assert_eq!(log, [tx.tv("mode.vbitPicked", &[("n", "2".into()), ("tool", tool_label(&tools, 2))])]);
        let ids: Vec<&Value> = shapes.iter().map(|s| &s["toolId"]).collect();
        assert_eq!(ids, [&json!("t3"), &json!("t3"), &Value::Null, &json!("t3")]);
        // gewählt ist schon ein V-Stichel: nichts zu tun
        let mut s = vec![rect("e", 0.0, 0.0, 10.0, 10.0, "vcarve")];
        assert!(give_vbit(&mut s, &[0].into(), &tools, Some(2), &tx).is_empty());
        assert!(s[0].get("toolId").is_none());
        // keiner in der Bibliothek: Hinweis, nichts geändert
        let mut s = vec![rect("f", 0.0, 0.0, 10.0, 10.0, "vcarve")];
        assert_eq!(give_vbit(&mut s, &[0].into(), &tools[..2], Some(0), &tx), [tx.t("mode.noVbit")]);
        assert!(s[0].get("toolId").is_none());
    }

    #[test]
    fn path_modes_like_the_buttons() {
        let tx = Texts::new("en");
        // zwei offene Linien, die zusammen ein Dreieck sind, und ein Rechteck mit Loch
        let line = |id: &str, pts: &[(f64, f64)]| {
            json!({ "id": id, "type": "polyline", "closed": false, "points": pts.iter().map(|(x, y)| json!({"x": x, "y": y})).collect::<Vec<_>>(), "x": 0, "y": 0, "w": 10, "h": 10, "rotation": 0, "millingMode": "on-line", "millingDepth": -1, "toolId": "t2" })
        };
        let mut shapes = vec![line("l1", &[(0.0, 0.0), (40.0, 0.0), (20.0, 30.0)]), line("l2", &[(20.0, 30.0), (0.0, 0.0)]), rect("r1", 100.0, 0.0, 200.0, 100.0, "on-line"), rect("r2", 120.0, 20.0, 140.0, 40.0, "on-line")];
        let mut sel: BTreeSet<usize> = (0..4).collect();
        let mut seed = 7;
        let log = path_mode(&mut shapes, &mut sel, &mut seed, "part", &tx);
        assert_eq!(shapes.len(), 3);
        assert_eq!(log[0], tx.tv("mode.joined", &[("n", "2".into()), ("k", "1".into())]));
        let mode = |id: &str| shapes.iter().find(|s| s["id"] == id).map(|s| s["millingMode"].clone());
        assert_eq!((mode("r1"), mode("r2")), (Some(json!("outside")), Some(json!("inside"))));
        let made = shapes.iter().find(|s| s["id"] != "r1" && s["id"] != "r2").unwrap();
        assert_eq!((&made["millingMode"], &made["toolId"], &made["closed"]), (&json!("outside"), &json!("t2"), &json!(true)));
        assert_eq!(sel.len(), 3);
        // Bohren: offene Linien bleiben, Meldung
        let mut shapes = vec![line("l3", &[(0.0, 0.0), (5.0, 5.0)])];
        let mut sel: BTreeSet<usize> = [0].into();
        let log = path_mode(&mut shapes, &mut sel, &mut seed, "drill", &tx);
        assert_eq!(shapes[0]["millingMode"], json!("on-line"));
        assert_eq!(log, [tx.tv("mode.drillOpen", &[("n", "1".into())]), tx.tv("mode.applied", &[("n", "1".into()), ("mode", tx.t("mode.drill"))])]);
        assert_eq!(path_mode(&mut shapes, &mut BTreeSet::new(), &mut seed, "face", &tx), [tx.t("mode.selectFirst")]);
    }

    #[test]
    fn plasma_op_and_ids() {
        let mut shapes = vec![rect("a", 0.0, 0.0, 1.0, 1.0, "outside")];
        let all: BTreeSet<usize> = [0].into();
        assert!(set_plasma_op(&mut shapes, &all, "spot"));
        assert_eq!(shapes[0]["plasmaOp"], json!("spot"));
        assert!(!set_plasma_op(&mut shapes, &all, "boom"));
        set_plasma_op(&mut shapes, &all, "auto");
        assert!(shapes[0].get("plasmaOp").is_none());
        set_id(&mut shapes, &all, "toolId", Some("t9"));
        assert_eq!(shapes[0]["toolId"], json!("t9"));
        set_id(&mut shapes, &all, "toolId", None);
        assert!(shapes[0].get("toolId").is_none());
    }

    /// Zahlen wie JSON aus JavaScript (3 statt 3.0), damit Formen vergleichbar sind
    fn js_numbers(v: &Value) -> Value {
        match v {
            Value::Number(n) => jn(n.as_f64().unwrap_or(0.0)),
            Value::Array(a) => Value::Array(a.iter().map(js_numbers).collect()),
            Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), js_numbers(v))).collect()),
            x => x.clone(),
        }
    }

    fn fields_of(f: &Value) -> Fields {
        let mut out = Fields::default();
        let Some(o) = f.as_object() else { return out };
        for (k, v) in o {
            let t = v.as_str().map(str::to_string);
            let b = v.as_bool().unwrap_or(false);
            match k.as_str() {
                "depth" => out.depth = t.unwrap(),
                "start_kind" => out.start_kind = t.unwrap(),
                "start_mm" => out.start_mm = t.unwrap(),
                "finish" => out.finish = t.unwrap(),
                "finish_feed" => out.finish_feed = t.unwrap(),
                "mill_dir" => out.mill_dir = t.unwrap(),
                "line_side" => out.line_side = t.unwrap(),
                "lead_in" => out.lead_in = b,
                "lead_out" => out.lead_out = b,
                "lead_type" => out.lead_type = t.unwrap(),
                "lead_len" => out.lead_len = t.unwrap(),
                "tro" => out.tro = b,
                "tro_w" => out.tro_w = t.unwrap(),
                "tro_step" => out.tro_step = t.unwrap(),
                "tro_down" => out.tro_down = t.unwrap(),
                "flute" => out.flute = b,
                "flute_in" => out.flute_in = t.unwrap(),
                "flute_start" => out.flute_start = t.unwrap(),
                "flute_out" => out.flute_out = t.unwrap(),
                "flute_end" => out.flute_end = t.unwrap(),
                "flute_linear" => out.flute_linear = b,
                "tab_mode" => out.tab_mode = t.unwrap(),
                "tab_n" => out.tab_n = t.unwrap(),
                "tab_w" => out.tab_w = t.unwrap(),
                "tab_h" => out.tab_h = t.unwrap(),
                "skin_on" => out.skin_on = b,
                "skin_h" => out.skin_h = t.unwrap(),
                "skin_cut" => out.skin_cut = b,
                "skin_feed" => out.skin_feed = t.unwrap(),
                other => panic!("field {other}"),
            }
        }
        out
    }

    /// ZWILLING: dieselben Felder an den Formen und derselbe G-Code wie die rechte Seite der App
    /// (tests/fixtures/rpanel-twins.json aus node native/tests/rpanel-fixtures.ts)
    #[test]
    fn same_fields_and_gcode_as_the_app_panel() {
        use std::collections::HashMap;
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/rpanel-twins.json")).expect("recorded results in native/tests/fixtures");
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 8, "{} cases", cases.len());
        let mut bad = vec![];
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let mut project = crate::project::Project::parse(&c["project"].to_string()).ok().unwrap();
            let known: BTreeSet<String> = project.shapes().iter().map(|s| s["id"].as_str().unwrap().to_string()).collect();
            let mut shapes = project.shapes().to_vec();
            let mut seed = 1;
            let mut log = vec![];
            for st in c["steps"].as_array().unwrap() {
                let ids: Vec<&str> = st["sel"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
                let mut sel: BTreeSet<usize> = shapes.iter().enumerate().filter(|(_, s)| ids.contains(&s["id"].as_str().unwrap_or(""))).map(|(i, _)| i).collect();
                if let Some(m) = st["mode"].as_str() {
                    log.extend(path_mode(&mut shapes, &mut sel, &mut seed, m, &tx));
                } else if let Some(k) = st["set"].as_str() {
                    set_id(&mut shapes, &sel, k, st["value"].as_str());
                } else if let Some(op) = st["plasmaOp"].as_str() {
                    set_plasma_op(&mut shapes, &sel, op);
                } else {
                    let e = match st["edit"].as_str().unwrap() {
                        "depth" => Edit::Depth,
                        "start" => Edit::Start,
                        "finish" => Edit::Finish,
                        "finishFeed" => Edit::FinishFeed,
                        "lineSide" => Edit::LineSide,
                        "millDir" => Edit::MillDir,
                        "lead" => Edit::Lead,
                        "tro" => Edit::Tro,
                        "flute" => Edit::Flute,
                        "tabN" => Edit::TabN,
                        "tabW" => Edit::TabW,
                        "tabH" => Edit::TabH,
                        "tabMode" => Edit::TabMode,
                        "skin" => Edit::Skin,
                        "skinH" => Edit::SkinH,
                        x => panic!("edit {x}"),
                    };
                    apply(&mut shapes, &sel, &fields_of(&st["f"]), e);
                }
            }
            *project.shapes_mut() = shapes.clone();
            let mut k = 0;
            let after: Vec<Value> = shapes
                .iter()
                .map(|s| {
                    let mut s = js_numbers(s);
                    if !known.contains(s["id"].as_str().unwrap_or("")) {
                        k += 1;
                        s["id"] = json!(format!("new-{k}"));
                    }
                    s
                })
                .collect();
            let want: Vec<Value> = c["after"].as_array().unwrap().iter().map(js_numbers).collect();
            if after != want {
                let at = after.iter().zip(&want).position(|(a, b)| a != b);
                bad.push(format!("{name}: shapes differ at {at:?}: native {:?} / app {:?}", at.map(|i| &after[i]), at.map(|i| &want[i])));
            }
            let want_log: Vec<String> = c["log"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            if log != want_log {
                bad.push(format!("{name}: messages {log:?} / app {want_log:?}"));
            }
            let mut map: HashMap<String, String> = serde_json::from_value(c["settings"].clone()).unwrap();
            if let Some(o) = c.get("inputs").and_then(Value::as_object) {
                for (k, v) in o {
                    map.insert(k.clone(), v.as_str().unwrap().to_string());
                }
            }
            let settings = Settings::from_map(map);
            let job = Job { project: &project, settings: &settings, tx: &tx, grbl: None };
            let made = job.make();
            let (gcode, warnings, notes) = match &made {
                Ok(m) => (m.gcode.clone(), m.warnings.clone(), m.notes.clone()),
                Err(r) => {
                    bad.push(format!("{name}: refused {r:?}"));
                    continue;
                }
            };
            let want_g = c["gcode"].as_str().map(str::to_string);
            if gcode != want_g {
                let (a, b) = (gcode.unwrap_or_default(), want_g.unwrap_or_default());
                let at = a.lines().zip(b.lines()).position(|(x, y)| x != y).unwrap_or(a.lines().count().min(b.lines().count()));
                bad.push(format!("{name}: G-code differs at line {} (native {:?}, app {:?})", at + 1, a.lines().nth(at), b.lines().nth(at)));
            }
            let strings = |k: &str| c[k].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect::<Vec<_>>();
            if warnings != strings("warnings") || notes != strings("notes") {
                bad.push(format!("{name}: warnings {warnings:?} / notes {notes:?}, app {:?} / {:?}", strings("warnings"), strings("notes")));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }


    /// Schalter „Lasern“ je Ebene mit der Maus: nur er schaltet, die Zeile daneben wählt nur die Ebene; der Auftrag gilt danach als alt
    #[test]
    fn the_switch_of_a_laser_layer_with_the_mouse() {
        type T = crate::slots::tests::T;
        fn names(s: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
            match s {
                egui::Shape::Vec(v) => v.iter().for_each(|s| names(s, out)),
                egui::Shape::Text(t) => out.push((t.galley.text().to_string(), pos2(t.pos.x, t.pos.y + t.galley.size().y / 2.0))),
                _ => {}
            }
        }
        fn page(t: &mut T, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
            let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(390.0, 900.0));
            let app = &mut t.app;
            let out = t.ctx.run_ui(egui::RawInput { screen_rect: Some(r), events, ..Default::default() }, |ui| app.rp_object_top(ui));
            let mut v = vec![];
            out.shapes.iter().for_each(|c| names(&c.shape, &mut v));
            v
        }
        fn click(t: &mut T, pos: egui::Pos2) {
            let b = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            for e in [vec![], vec![egui::Event::PointerMoved(pos)], vec![b(true)], vec![b(false)], vec![]] {
                page(t, e);
            }
        }
        let mut t = crate::slots::tests::app();
        let file = json!({ "format": "cnc-craft-project", "version": 1, "machineMode": "laser", "shapes": [rect("a", 10.0, 10.0, 60.0, 60.0, "outside")] });
        t.app.project = crate::project::Project::parse(&file.to_string()).ok().unwrap();
        page(&mut t, vec![]);
        let (layers, active) = t.app.rp_layers();
        let (name, id) = (libdata::text(&layers[active.unwrap()], "name").to_string(), libdata::id_of(&layers[active.unwrap()]).to_string());
        let at = page(&mut t, vec![]).into_iter().find(|x| x.0 == name).unwrap().1;
        let was = crate::run::fingerprint(&t.app.project);
        let sw = at - vec2(45.0, -7.0);
        click(&mut t, sw);
        assert_eq!(crate::laserout::ids(&t.app.project), [id.clone()]);
        assert_ne!(crate::run::fingerprint(&t.app.project), was, "ein geladener Auftrag gilt als alt");
        let left = t.app.tx.tv("laser.outLeft", &[("n", "1".into())]);
        assert!(page(&mut t, vec![]).iter().any(|x| x.0 == left));
        assert!(t.app.project.shapes()[0].get("laserLayerId").is_none(), "der Schalter ordnet nichts zu");
        // auf den Namen: schaltet nichts
        click(&mut t, at + vec2(8.0, 0.0));
        assert_eq!(crate::laserout::ids(&t.app.project), [id.clone()]);
        click(&mut t, sw);
        assert!(crate::laserout::ids(&t.app.project).is_empty());
        assert_eq!(crate::run::fingerprint(&t.app.project), was);
        assert!(!page(&mut t, vec![]).iter().any(|x| x.0 == left));
        // rechts Auge und Schloss: am Auftrag ändert sich nichts, unsichtbar Gelasertes steht darunter
        let n = page(&mut t, vec![]).into_iter().find(|x| x.0 == "1" && (x.1.y - at.y - 7.0).abs() < 4.0).unwrap().1;
        let (eye, lock) = (n + vec2(20.0, 0.0), n + vec2(36.0, 0.0));
        let now = |t: &T| crate::laserview::flags(&crate::laserview::of(&t.app.project), &id);
        click(&mut t, lock);
        assert!(now(&t).locked && !now(&t).hidden);
        click(&mut t, lock);
        click(&mut t, eye);
        assert!(!now(&t).locked && now(&t).hidden, "{:?}", crate::laserview::of(&t.app.project));
        assert_eq!(crate::run::fingerprint(&t.app.project), was, "der geladene Auftrag gilt weiter");
        let made = t.app.tx.tv("laser.view.made", &[("n", "1".into()), ("names", name.clone())]);
        let p = page(&mut t, vec![]);
        assert!(p.iter().any(|x| x.0 == made), "{p:?}");
        // „Alle zeigen“ unter der Liste
        let all = t.app.tx.t("nat.dl.showAll");
        let b = p.iter().find(|x| x.0 == all).unwrap().1;
        click(&mut t, b + vec2(8.0, 0.0));
        assert!(!t.app.project.data.contains_key(crate::laserview::KEY));
    }
}
