//! KLEINE REGELN – Zwillinge kleiner Rechnungen ohne Oberfläche:
//! - `src/stopPlan.ts`: was der Stopp-Knopf ohne Job tut (stopPlanFor) und wann nach dem Feed Hold der Reset kommt
//! - `src/spindleDir.ts`: M3/M4 vertauscht bei falsch verkabelter Spindel (spindleCode, mit der Einstellung als Argument)
//! - `src/jobOrigin.ts`: „Auftrag hier starten“ (Bezugspunkt, G10-L20-Befehl, Lage ab dem Kopf)
//! - `src/sim/simStops.ts`: M0/M1-Zeilen, nächster Halt, Zeile vor/zurück, Zeit mit Vorschub-Regler
//! - `src/editor/selectSimilar.ts`: offene Formen, gleiche Größe (auch um 90° gedreht)
//! - `src/pierceCount.ts`: Zündungen des Plasmabrenners in einem Job zählen
//! - `src/laserPresets.ts`: Startwerte einer Laser-Vorlage für den eigenen Laser
//! - `src/editor/inlay.ts` (inlayParts): Tasche und gespiegelter Stecker für ein Inlay
//! - `src/wcs.ts`: aktives System aus `$G`, Nullpunkt-Befehl, Systemwechsel und Programmende in einer Zeile
//! - `src/syncStamp.ts`: Sync-Daten säubern, Verwaltungsfelder, Reihenfolge der Bibliothek
//!
//! SICHERHEIT: nur Vergleich. Der Stopp-Knopf entscheidet und handelt im Fenster; erst danach merkt es sich den Fall,
//! verglichen wird später (ruleCheckRust.ts). Rust schickt nichts an die Maschine. Aufrufe [Name, Argumente …];
//! Fälle: `tests/fixtures/rules-cases.json.gz`.

use crate::heightmap::{fixed, strip_semicolon};
use crate::twosided::js_to_number;
use serde_json::{json, Value};

// ---------------- Stopp ----------------

pub fn stop_plan_for(state: &str) -> &'static str {
    match state.split(':').next().unwrap_or("") {
        "Run" => "hold-reset",
        "Hold" => "reset",
        "Jog" => "jog-cancel",
        "Home" => "reset",
        _ => "none",
    }
}

pub fn hold_settled(state: &str, waited_ms: f64, max_ms: f64) -> bool {
    state == "Hold:0" || (!state.starts_with("Hold") && !state.starts_with("Run")) || waited_ms >= max_ms
}

// ---------------- Spindel ----------------

pub fn spindle_code(want: &str, inverted: bool) -> &'static str {
    let m3 = want == "M3";
    match (inverted, m3) {
        (true, true) => "M4",
        (true, false) => "M3",
        (false, true) => "M3",
        (false, false) => "M4",
    }
}

// ---------------- Auftrag hier starten ----------------

fn anchor_point(b: &Value, a: &str) -> (f64, f64) {
    let n = |k: &str| js_to_number(b.get(k));
    let (x0, y0, x1, y1) = (n("x0"), n("y0"), n("x1"), n("y1"));
    let c: Vec<char> = a.chars().collect();
    let (c0, c1) = (c.first().copied(), c.get(1).copied());
    let x = match c1 {
        Some('l') => x0,
        Some('r') => x1,
        _ => (x0 + x1) / 2.0,
    };
    let y = match c0 {
        Some('b') => y0,
        Some('t') => y1,
        _ => (y0 + y1) / 2.0,
    };
    (x, y)
}

// ---------------- Simulation: Anhalten ----------------

/// `/\([^)]*(?:\)|$)/g` weg: Klammern, eine offene bis zum Ende
fn strip_parens_open(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(p) = rest.find('(') {
        out.push_str(&rest[..p]);
        match rest[p + 1..].find(')') {
            Some(b) => rest = &rest[p + 1 + b + 1..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `/M\s*0*[ab](?![\d.])/` (mit `ci`: auch m) irgendwo in der Zeile
fn has_m_code(l: &str, digits: [char; 2], ci: bool) -> bool {
    let c: Vec<char> = l.chars().collect();
    for i in 0..c.len() {
        if !(c[i] == 'M' || (ci && c[i] == 'm')) {
            continue;
        }
        let mut j = i + 1;
        while j < c.len() && crate::gcodelint::js_space(c[j]) {
            j += 1;
        }
        let zeros = c[j..].iter().take_while(|&&x| x == '0').count();
        // 0* darf weniger nehmen: die gesuchte Ziffer kann auch eine der Nullen sein
        for k in (0..=zeros).rev() {
            let p = j + k;
            if p < c.len() && digits.contains(&c[p]) && !c.get(p + 1).is_some_and(|x| x.is_ascii_digit() || *x == '.') {
                return true;
            }
        }
    }
    false
}

pub fn halt_lines(lines: &[String]) -> Vec<usize> {
    halt_lines_of(lines.iter().map(|l| l.as_str()))
}

/// wie halt_lines, aber für Zeilen ohne eigene Kopie (das ganze Programm als Text, Zeilen getrennt durch \n)
pub fn halt_lines_of<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<usize> {
    lines
        .enumerate()
        .filter(|(_, l)| (l.contains('M') || l.contains('m')) && has_m_code(&strip_semicolon(&strip_parens_open(l)), ['0', '1'], true))
        .map(|(i, _)| i)
        .collect()
}

#[allow(dead_code)] // die schmalen Spalten nutzt nur das Programm (native)
/// Zahlen je Bewegung: aus dem Fenster als f64, im Programm dieselben Spalten wie die Simulation (keine zweite Kopie)
pub enum Nums {
    F64(crate::gcodesim::Col<f64>),
    F32(crate::gcodesim::Col<f32>),
    U32(crate::gcodesim::Col<u32>),
    U8(crate::gcodesim::Col<u8>),
}
impl Nums {
    fn get(&self, i: usize) -> Option<f64> {
        match self {
            Nums::F64(v) => v.get(i).copied(),
            Nums::F32(v) => v.get(i).map(|&x| x as f64),
            Nums::U32(v) => v.get(i).map(|&x| x as f64),
            Nums::U8(v) => v.get(i).map(|&x| x as f64),
        }
    }
}

/// das Programm der Simulation, so wie das Fenster es hat (Bewegungen: Zeile, Start, Dauer, Art)
pub struct Prog {
    pub n: usize,
    pub line: Nums,
    pub t0: Nums,
    pub dur: Nums,
    pub kind: Nums,
    pub total: f64,
    pub lines_len: usize,
}

impl Prog {
    fn from(v: &Value) -> Prog {
        let nums = |k: &str| -> Nums { Nums::F64(v.get(k).and_then(|x| x.as_array()).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect::<Vec<f64>>()).unwrap_or_default().into()) };
        Prog {
            n: v.get("n").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
            line: nums("line"),
            t0: nums("t0"),
            dur: nums("dur"),
            kind: nums("type"),
            total: v.get("totalTime").and_then(|x| x.as_f64()).unwrap_or(0.0),
            lines_len: v.get("linesLen").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
        }
    }
    fn line_at(&self, i: usize) -> f64 {
        self.line.get(i).unwrap_or(f64::NAN)
    }
    fn t0_at(&self, i: usize) -> f64 {
        self.t0.get(i).unwrap_or(f64::NAN)
    }
    /// moveAtTime: −1 ohne Bewegungen
    fn move_at_time(&self, t: f64) -> isize {
        if self.n == 0 {
            return -1;
        }
        if t <= 0.0 {
            return 0;
        }
        if t >= self.total {
            return self.n as isize - 1;
        }
        let (mut lo, mut hi) = (0usize, self.n - 1);
        while lo < hi {
            let mid = (lo + hi + 1) >> 1;
            if self.t0_at(mid) <= t {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo as isize
    }
    fn first_move_of_line(&self, line: f64) -> usize {
        let (mut lo, mut hi) = (0usize, self.n);
        while lo < hi {
            let mid = (lo + hi) >> 1;
            if self.line_at(mid) < line {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }
    fn time_before_line(&self, line: f64) -> f64 {
        let i = self.first_move_of_line(line);
        if i >= self.n {
            self.total
        } else {
            self.t0_at(i)
        }
    }
}

const EPS: f64 = 1e-5;

pub fn next_stop(p: &Prog, from: f64, to: f64, single: bool, breaks: &[f64], halts: &[f64]) -> Value {
    let mut best: Option<(f64, f64, &str)> = None;
    let mut take = |time: f64, line: f64, why: &'static str| {
        if time > from + EPS && time <= to && best.is_none_or(|b| time < b.0) {
            best = Some((time, line, why));
        }
    };
    // ein Set: jede Zeile nur einmal, in der Reihenfolge des ersten Auftretens
    let mut seen: Vec<f64> = Vec::new();
    for &l in breaks {
        if seen.contains(&l) {
            continue;
        }
        seen.push(l);
        if l >= 0.0 && l < p.lines_len as f64 {
            take(p.time_before_line(l), l, "break");
        }
    }
    for &l in halts {
        take(p.time_before_line(l), l, "halt");
    }
    if single && p.n > 0 {
        let mut i = p.move_at_time(from + EPS).max(0) as usize;
        let cur = p.line_at(i);
        while i < p.n && p.line_at(i) == cur {
            i += 1;
        }
        take(if i < p.n { p.t0_at(i) } else { p.total }, if i < p.n { p.line_at(i) } else { cur }, "single");
    }
    match best {
        Some((time, line, why)) => json!({ "time": time, "line": line, "why": why }),
        None => Value::Null,
    }
}

pub fn step_line(p: &Prog, now: f64, dir: f64) -> f64 {
    if p.n == 0 {
        return 0.0;
    }
    let mut i = p.move_at_time(now) as usize;
    if dir > 0.0 {
        if now > EPS {
            let cur = p.line_at(i);
            while i < p.n && p.line_at(i) == cur {
                i += 1;
            }
        }
        if i >= p.n {
            return p.total;
        }
        let l = p.line_at(i);
        while i + 1 < p.n && p.line_at(i + 1) == l {
            i += 1;
        }
        let d = p.dur.get(i).unwrap_or(f64::NAN);
        return crate::gcodesim::mx(p.t0_at(i), p.t0_at(i) + d - 1e-6);
    }
    let first = p.first_move_of_line(p.line_at(i));
    if first > 0 {
        crate::gcodesim::mx(0.0, p.t0_at(first) - 1e-6)
    } else {
        0.0
    }
}

pub fn scaled_time(p: &Prog, factor: f64) -> f64 {
    let mut rapid = 0.0;
    for i in 0..p.n {
        if p.kind.get(i) == Some(0.0) {
            rapid += p.dur.get(i).unwrap_or(f64::NAN);
        }
    }
    rapid + (p.total - rapid) / crate::gcodesim::mx(0.01, factor)
}

// ---------------- Ähnliches auswählen ----------------

pub(crate) fn is_truthy(v: Option<&Value>) -> bool {
    truthy(v)
}
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

pub fn is_open_shape(s: &Value) -> bool {
    let t = s.get("type").and_then(|x| x.as_str());
    if t == Some("line") || t == Some("arc") {
        return true;
    }
    t == Some("polyline") && !truthy(s.get("closed"))
}

fn size_of(u: &Value) -> (f64, f64) {
    (js_to_number(u.get("w")), js_to_number(u.get("h")))
}
pub fn same_size(a: &Value, b: &Value, tol: f64) -> bool {
    let eq = |x: f64, y: f64| (x - y).abs() <= tol;
    let ((aw, ah), (bw, bh)) = (size_of(a), size_of(b));
    (eq(aw, bw) && eq(ah, bh)) || (eq(aw, bh) && eq(ah, bw))
}

pub fn units_of_same_size(all: &[Value], ref_keys: &[Value], tol: f64) -> Vec<Value> {
    let refs: Vec<&Value> = all.iter().filter(|u| u.get("key").is_some_and(|k| ref_keys.contains(k))).collect();
    let mut out: Vec<Value> = Vec::new();
    for u in all {
        if refs.iter().any(|r| same_size(u, r, tol)) {
            let k = u.get("key").cloned().unwrap_or(Value::Null);
            if !out.contains(&k) {
                out.push(k);
            }
        }
    }
    out
}

// ---------------- Plasma: Zündungen ----------------

/// `/S\s*(\d*\.?\d+)/`: die erste Leistungsangabe, None = keine
fn first_s(l: &[char]) -> Option<f64> {
    for i in 0..l.len() {
        if l[i] != 'S' {
            continue;
        }
        let mut j = i + 1;
        while j < l.len() && crate::gcodelint::js_space(l[j]) {
            j += 1;
        }
        let d1 = l[j..].iter().take_while(|c| c.is_ascii_digit()).count();
        let e = j + d1;
        let d2 = if e < l.len() && l[e] == '.' { l[e + 1..].iter().take_while(|c| c.is_ascii_digit()).count() } else { 0 };
        let text: String = if d2 > 0 {
            l[j..e + 1 + d2].iter().collect()
        } else if d1 > 0 {
            l[j..e].iter().collect()
        } else {
            continue;
        };
        return Some(text.parse::<f64>().unwrap_or(f64::NAN));
    }
    None
}

pub fn count_pierces(lines: &[String], from: f64, to: f64) -> usize {
    let start = crate::gcodesim::mx(0.0, from);
    let end = crate::gcodesim::mn(lines.len() as f64, to);
    let mut n = 0;
    let mut i = start;
    while i < end {
        // lines[i] mit nicht ganzer Zahl wäre undefined → Fehler im Fenster; hier wie dort nur ganze Schritte ab from
        let Some(raw) = (if i.fract() == 0.0 { lines.get(i as usize) } else { None }) else {
            i += 1.0;
            continue;
        };
        let l = strip_semicolon(&strip_parens_open(raw)).to_uppercase();
        if has_m_code(&l, ['3', '4'], false) {
            let c: Vec<char> = l.chars().collect();
            match first_s(&c) {
                Some(v) if !(v > 0.0) => {}
                _ => n += 1,
            }
        }
        i += 1.0;
    }
    n
}

// ---------------- Laser-Vorlagen ----------------

/// presetValues (laserPresets.ts): Startwerte einer Vorlage für den eigenen Laser; None = Laserart nicht geeignet
pub fn preset_values(p: &Value, kind: &str, watt: f64) -> Option<Value> {
    use crate::gcodesim::{mn, mx};
    use crate::jsmath::js_round;
    let (ref_watt, min_p, max_v, min_cut_v) = match kind {
        "diode" => (10.0, 1.0, 6000.0, 100.0),
        "co2" => (50.0, 10.0, 24000.0, 300.0),
        "fiber" => (30.0, 10.0, 600000.0, 3000.0),
        _ => return None,
    };
    let v0 = p.get(kind).filter(|v| truthy(Some(v)))?;
    let at = |i: usize| js_to_number(v0.get(i));
    let (p0, s0, n0) = (at(0), at(1), at(2));
    let k = mx(0.05, watt / ref_watt);
    let (mut power, mut speed, mut passes) = (p0, s0, n0);
    if p.get("op").and_then(|x| x.as_str()) == Some("cut") {
        passes = mx(1.0, (n0 / mx(1.0, k)).ceil());
        speed = mn(max_v, s0 * k * passes / n0);
        if speed < min_cut_v {
            let more = (passes * min_cut_v / speed).ceil();
            speed = speed * more / passes;
            passes = more;
        }
    } else {
        power = p0 / k;
        if power > 100.0 {
            speed = s0 * 100.0 / power;
            power = 100.0;
        } else if power < min_p {
            speed = mn(max_v, s0 * min_p / power);
            power = min_p;
        }
    }
    let round = |v: f64, step: f64| js_round(v / step) * step;
    Some(json!({
        "power": mx(min_p, mn(100.0, round(power, 1.0))),
        "speed": mx(10.0, round(speed, if speed >= 1000.0 { 50.0 } else { 10.0 })),
        "passes": passes,
        "weak": passes > 6.0
    }))
}

// ---------------- Inlay ----------------

/// inlayParts (editor/inlay.ts): die Originale werden V-Carve-Taschen, die Stecker liegen gespiegelt rechts daneben
pub fn inlay_parts(sel: &mut [Value], depth: f64, gap: f64, ids: &[Value]) -> Option<Vec<Value>> {
    use crate::gcodesim::mx;
    let start = mx(0.0, depth - gap);
    let b = crate::shapes::group_bounds(sel)?;
    let mid = (b.min_x + b.max_x) / 2.0;
    let shift = (b.max_x - b.min_x) + 15.0 * 2.0;
    let mut plugs = Vec::new();
    for (i, s) in sel.iter().enumerate() {
        let mut c = s.clone();
        let Some(o) = c.as_object_mut() else { continue };
        o.insert("id".into(), ids.get(i).cloned().unwrap_or(Value::Null));
        o.shift_remove("gen");
        if o.get("type").and_then(|x| x.as_str()) == Some("circle") {
            let x = js_to_number(o.get("x"));
            o.insert("x".into(), json!(2.0 * mid - x + shift));
        } else {
            // mirrorX: x gespiegelt, Reihenfolge umgedreht, dann verschoben (übrige Felder der Punkte bleiben)
            let pts = o.get("points").and_then(|x| x.as_array()).cloned().unwrap_or_default();
            let moved: Vec<Value> = pts
                .iter()
                .rev()
                .map(|p| {
                    let mut q = p.clone();
                    let x = js_to_number(p.get("x"));
                    if let Some(qo) = q.as_object_mut() {
                        qo.insert("x".into(), json!(2.0 * mid - x + shift));
                    }
                    q
                })
                .collect();
            o.insert("points".into(), Value::Array(moved));
            crate::shapes::update_polyline_bounds(&mut c);
        }
        let o = c.as_object_mut().unwrap();
        o.insert("millingMode".into(), json!("vplug"));
        o.insert("vStart".into(), json!(start));
        o.insert("millingDepth".into(), json!(-(start + depth)));
        o.shift_remove("groupId");
        o.shift_remove("parentChainId");
        o.shift_remove("tabs");
        plugs.push(c);
    }
    for s in sel.iter_mut() {
        if let Some(o) = s.as_object_mut() {
            o.insert("millingMode".into(), json!("vcarve"));
            o.insert("millingDepth".into(), json!(-depth));
            o.shift_remove("vStart");
        }
    }
    Some(plugs)
}

// ---------------- Koordinatensystem (wcs.ts) ----------------

const WCS_LIST: [&str; 6] = ["G54", "G55", "G56", "G57", "G58", "G59"];

/// parseActiveWcs: das aktive System aus `[GC:…]`
pub fn parse_active_wcs(line: &str) -> &'static str {
    let t = crate::gcodelint::js_trim(line);
    let Some(body) = t.strip_prefix("[GC:").and_then(|b| b.strip_suffix(']')) else { return "" };
    // `.` hält an Zeilenenden an
    if body.chars().any(|c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')) {
        return "";
    }
    let up = body.to_uppercase();
    up.split(crate::gcodelint::js_space).find_map(|g| WCS_LIST.iter().find(|w| **w == g).copied()).unwrap_or("")
}

pub fn zero_command(axes: &str) -> String {
    let up = axes.to_uppercase();
    let parts: Vec<String> = up.chars().map(|a| format!("{a}0")).collect();
    format!("G10 L20 P0 {}", parts.join(" "))
}

fn wcs_code(line: &str) -> Vec<char> {
    strip_semicolon(&crate::heightmap::parens_to_space(line)).to_uppercase().chars().collect()
}
fn lookahead_ok(c: &[char], p: usize) -> bool {
    !c.get(p).is_some_and(|x| x.is_ascii_digit() || *x == '.')
}

/// wcsInLine: das letzte gewählte System G54–G59 (G54.1 zählt nicht)
pub fn wcs_in_line(line: &str) -> String {
    let c = wcs_code(line);
    let mut last = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == 'G' {
            let mut j = i + 1;
            while j < c.len() && crate::gcodelint::js_space(c[j]) {
                j += 1;
            }
            let p = j + c[j..].iter().take_while(|&&x| x == '0').count();
            if c.get(p) == Some(&'5') && c.get(p + 1).is_some_and(|x| ('4'..='9').contains(x)) && lookahead_ok(&c, p + 2) {
                last = format!("G5{}", c[p + 1]);
                i = p + 2;
                continue;
            }
        }
        i += 1;
    }
    last
}

/// lineResetsWcs: M2 oder M30 (Programmende)
pub fn line_resets_wcs(line: &str) -> bool {
    let c = wcs_code(line);
    for i in 0..c.len() {
        if c[i] != 'M' {
            continue;
        }
        let mut j = i + 1;
        while j < c.len() && crate::gcodelint::js_space(c[j]) {
            j += 1;
        }
        let p = j + c[j..].iter().take_while(|&&x| x == '0').count();
        if c.get(p) == Some(&'2') && lookahead_ok(&c, p + 1) {
            return true;
        }
        if c.get(p) == Some(&'3') && c.get(p + 1) == Some(&'0') && lookahead_ok(&c, p + 2) {
            return true;
        }
    }
    false
}

// ---------------- Werkstatt-Sync: Stempel (syncStamp.ts) ----------------

fn stamp_num(v: Option<&Value>) -> f64 {
    let n = crate::jsmath::js_round(js_to_number(v));
    if n.is_finite() && n > 0.0 {
        n
    } else {
        0.0
    }
}
fn clean_device(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(40).collect(),
        _ => String::new(),
    }
}
/// `String(v).replace(/[^A-Za-z0-9_.-]/g, "_").slice(0, 64)` – je UTF-16-Einheit ein „_“
fn clean_sync_id(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
            out.push(c);
        } else {
            for _ in 0..c.len_utf16() {
                out.push('_');
            }
        }
    }
    out.chars().take(64).collect()
}

/// getMeta: gespeicherte Sync-Daten gesäubert (Text wie in localStorage; kaputt = Standardwerte)
pub fn sync_meta(text: Option<&str>) -> Value {
    let kinds = ["tools", "laser", "plasma"];
    let empty = || json!({ "tombstones": [], "order": { "updated": 0, "device": "" } });
    let mut meta = json!({ "tools": empty(), "laser": empty(), "plasma": empty(), "lastSync": 0 });
    let t = match text {
        Some(t) if !t.is_empty() => t,
        _ => "{}",
    };
    let Ok(m) = serde_json::from_str::<Value>(t) else { return meta };
    let prop = |v: Option<&Value>, k: &str| v.and_then(|x| x.as_object()).and_then(|o| o.get(k)).cloned();
    for k in kinds {
        let x = prop(Some(&m), k);
        let Some(x) = x.filter(|x| x.is_object() || x.is_array()) else { continue };
        let tombs: Vec<Value> = prop(Some(&x), "tombstones")
            .and_then(|a| a.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter(|t| t.get("id").is_some_and(|i| i.is_string()) && t.is_object())
            .map(|t| json!({ "id": clean_sync_id(t["id"].as_str().unwrap()), "deleted": true, "updated": stamp_num(t.get("updated")), "device": clean_device(t.get("device")) }))
            .collect();
        let order = prop(Some(&x), "order");
        meta[k]["tombstones"] = Value::Array(tombs);
        meta[k]["order"] = json!({ "updated": stamp_num(prop(order.as_ref(), "updated").as_ref()), "device": clean_device(prop(order.as_ref(), "device").as_ref()) });
    }
    meta["lastSync"] = json!(stamp_num(prop(Some(&m), "lastSync").as_ref()));
    meta
}

pub fn sync_fields(x: Option<&Value>) -> Value {
    let p = |k: &str| x.and_then(|v| v.as_object()).and_then(|o| o.get(k));
    json!({ "updated": stamp_num(p("updated")), "device": clean_device(p("device")) })
}

/// sortByOrder: nach der gemeinsamen Reihenfolge, doppelte IDs weg, Unbekannte hinten
pub fn sort_by_order(list: &[Value], order: &[Value]) -> Vec<Value> {
    let mut seen: Vec<Value> = Vec::new();
    let mut keyed: Vec<(f64, Value)> = Vec::new();
    for x in list {
        let id = x.get("id").cloned().unwrap_or(Value::Null);
        if seen.contains(&id) {
            continue;
        }
        seen.push(id.clone());
        let i = keyed.len();
        // Map: das letzte Vorkommen in order zählt
        let pos = order.iter().rposition(|o| *o == id);
        keyed.push((pos.map(|p| p as f64).unwrap_or((order.len() + i) as f64), x.clone()));
    }
    keyed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    keyed.into_iter().map(|(_, x)| x).collect()
}

// ---------------- Aufrufe ----------------

fn strs(v: Option<&Value>) -> Vec<String> {
    v.and_then(|x| x.as_array()).map(|a| a.iter().map(crate::twosided::js_string).collect()).unwrap_or_default()
}
fn nums(v: Option<&Value>) -> Vec<f64> {
    v.and_then(|x| x.as_array()).map(|a| a.iter().map(|x| js_to_number(Some(x))).collect()).unwrap_or_default()
}

/// Aufruf [Name, Argumente …] wie im Test; das Ergebnis so, wie JSON.stringify es schreiben würde
pub fn call(c: &[Value]) -> Value {
    let name = c.first().and_then(|v| v.as_str()).unwrap_or("");
    let s = |i: usize| c.get(i).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let n = |i: usize| js_to_number(c.get(i));
    let opt_n = |i: usize, def: f64| match c.get(i) {
        None | Some(Value::Null) => def,
        x => js_to_number(x),
    };
    let null = Value::Null;
    let g = |i: usize| c.get(i).unwrap_or(&null);
    match name {
        "stopPlanFor" => json!(stop_plan_for(&s(1))),
        "holdSettled" => json!(hold_settled(&s(1), n(2), opt_n(3, 3000.0))),
        "spindleCode" => json!(spindle_code(&s(1), truthy(c.get(2)))),
        "anchorPoint" => {
            let (x, y) = anchor_point(g(1), &s(2));
            json!({ "x": x, "y": y })
        }
        "jobHereCommand" => {
            let (x, y) = anchor_point(g(1), &s(2));
            json!(format!("G10 L20 P0 X{} Y{}", fixed(x, 3), fixed(y, 3)))
        }
        "extentFromHead" => {
            let b = g(1);
            let (x, y) = anchor_point(b, &s(2));
            let k = |key: &str| js_to_number(b.get(key));
            json!({ "left": x - k("x0"), "right": k("x1") - x, "down": y - k("y0"), "up": k("y1") - y })
        }
        "haltLines" => json!(halt_lines(&strs(c.get(1)))),
        "nextStop" => {
            let p = Prog::from(g(1));
            let r = g(4);
            next_stop(&p, n(2), n(3), truthy(r.get("single")), &nums(r.get("breaks")), &nums(r.get("halts")))
        }
        "stepLine" => json!(step_line(&Prog::from(g(1)), n(2), n(3))),
        "scaledTime" => json!(scaled_time(&Prog::from(g(1)), n(2))),
        "isOpenShape" => json!(is_open_shape(g(1))),
        "sameSize" => json!(same_size(g(1), g(2), n(3))),
        "unitsOfSameSize" => {
            let all = c.get(1).and_then(|x| x.as_array()).cloned().unwrap_or_default();
            let keys = c.get(2).and_then(|x| x.as_array()).cloned().unwrap_or_default();
            json!(units_of_same_size(&all, &keys, n(3)))
        }
        "countPierces" => {
            let lines = strs(c.get(1));
            let len = lines.len() as f64;
            json!(count_pierces(&lines, opt_n(2, 0.0), opt_n(3, len)))
        }
        "parseActiveWcs" => json!(parse_active_wcs(&s(1))),
        "zeroCommand" => json!(zero_command(&s(1))),
        "wcsInLine" => json!(wcs_in_line(&s(1))),
        "lineResetsWcs" => json!(line_resets_wcs(&s(1))),
        "syncMeta" => sync_meta(c.get(1).and_then(|x| x.as_str())),
        "syncFields" => sync_fields(c.get(1)),
        "sortByOrder" => {
            let list = c.get(1).and_then(|x| x.as_array()).cloned().unwrap_or_default();
            let order = c.get(2).and_then(|x| x.as_array()).cloned().unwrap_or_default();
            json!(sort_by_order(&list, &order))
        }
        "presetValues" => preset_values(g(1), &s(2), n(3)).unwrap_or(Value::Null),
        "inlayParts" => {
            let mut sel = c.get(1).and_then(|x| x.as_array()).cloned().unwrap_or_default();
            let v = g(2);
            let ids = c.get(3).and_then(|x| x.as_array()).cloned().unwrap_or_default();
            match inlay_parts(&mut sel, js_to_number(v.get("depth")), js_to_number(v.get("gap")), &ids) {
                Some(plugs) => json!({ "plugs": plugs, "sel": sel }),
                None => Value::Null,
            }
        }
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[test]
    fn same_rules_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/rules-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<(Vec<Value>, Value)> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 150, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for (c, want) in &cases {
            if let Some(d) = exact_diff(&call(c), want, "") {
                bad.push(format!("{}: {d}", serde_json::to_string(c).unwrap_or_default().chars().take(200).collect::<String>()));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
