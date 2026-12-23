//! DREHEN – Zwilling von `planLathe` und `latheGcode` in `src/lathe/turn.ts` (Bahnen und G-Code der Drehbank).
//!
//! Folgt dem TypeScript Zeile für Zeile. Die Winkelfunktionen der Werkzeugform (Sinus, Kosinus, Tangens der beiden
//! Schneidkanten) kommen fertig aus dem Fenster (`src/lathe/latheRust.ts`): ihre letzte Stelle kann zwischen Rust und dem
//! Fenster abweichen, und hier entscheiden sie über Rundungen (Rasterzellen, Bahnen auf 0,001 mm).
//! Gemeinsame Fälle: `tests/fixtures/lathe-cases.json.gz` (festgehalten von `tests/latheRust.test.ts`).

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::lathein;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub(crate) type Arr = Vec<f64>;

/// Das Format, das diese Datei versteht (gleiche Zahl wie LATHE_JOB_VERSION in latheRust.ts)
pub const JOB_VERSION: u32 = 1;

pub(crate) const HUGE: f64 = 1e9;
pub(crate) const EPS: f64 = 1e-6;

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub id: String,
    pub num: f64,
    /// Name, schon ohne Umlaute und Klammern (für die Kommentare)
    pub name: String,
    /// "turn" | "groove" | "drill" | "bore" (Bohrstange) | "thread" | "threadIn" (Gewindestahl außen, innen)
    #[serde(rename = "type")]
    pub kind: String,
    /// "R" | "L" | "N"
    pub hand: String,
    pub nose: f64,
    /// Stechbreite; beim Gewindestahl der Abstand von der Spitze zur linken Kante der Platte
    pub width: f64,
    /// Bohrer-Durchmesser; bei Bohrstangen die kleinste Bohrung, in die sie passen
    pub dia: f64,
    pub ap: f64,
    pub feed: f64,
    pub vc_pct: f64,
    /// Werkzeugform (shapeOf in turn.ts): Kantenwinkel links/rechts in Grad
    pub a_l: f64,
    pub a_r: f64,
    /// sin, cos, tan des linken und des rechten Kantenwinkels, im Fenster gerechnet
    pub trig_l: [f64; 3],
    pub trig_r: [f64; 3],
    /// Innen-Werkzeuge: so weit reicht die Stange in die Bohrung
    #[serde(default)]
    pub reach: f64,
    /// Gewindestahl: kleinste und größte Steigung der Platte
    #[serde(default)]
    pub p_min: f64,
    #[serde(default)]
    pub p_max: f64,
}
impl Tool {
    /// arbeitet in der Bohrung (Schneide zeigt nach außen)
    pub(crate) fn inside(&self) -> bool {
        self.kind == "bore" || self.kind == "threadIn"
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct Op {
    /// "face" | "rough" | "finish" | "drill" | "bore" | "groove" | "thread" | "threadIn" | "part"
    pub kind: String,
    pub on: bool,
    pub tool: String,
    #[serde(default)]
    pub z: Option<f64>,
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub d: Option<f64>,
    #[serde(default)]
    pub depth: Option<f64>,
    /// Innen ausdrehen: Fase vorne, oder die Innenkontur aus der Zeichnung
    #[serde(default)]
    pub cham: Option<f64>,
    #[serde(default)]
    pub draw: bool,
    /// Gewinde: Steigung und Spiel im Durchmesser
    #[serde(default)]
    pub pitch: Option<f64>,
    #[serde(default)]
    pub play: Option<f64>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub stock_d: f64,
    pub face_allow: f64,
    pub stick_out: f64,
    pub margin: f64,
    pub allow_x: f64,
    pub allow_z: f64,
    pub vc: f64,
    pub max_rpm: f64,
    pub safe_x: f64,
    pub safe_z: f64,
    pub clear: f64,
    pub tail_on: bool,
    pub tail_d: f64,
    pub tail_z: f64,
    pub ops: Vec<Op>,
    /// Loch im Rohteil: Durchmesser (0 = voll) und Tiefe (0 = geht durch)
    #[serde(default)]
    pub hole_d: f64,
    #[serde(default)]
    pub hole_l: f64,
    /// Gewinde: so schnell darf Z dabei höchstens fahren (mm/min)
    #[serde(default = "thread_feed")]
    pub thread_feed: f64,
}
/// Vorgabe für `thread_feed`
pub const THREAD_FEED: f64 = 500.0;
fn thread_feed() -> f64 {
    THREAD_FEED
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Out {
    /// "radius" | "dia" | "g8" | "g7"
    pub x_mode: String,
    pub x_sign: f64,
    /// "auto" | "m8" | "hand"
    pub spindle: String,
    /// "M3" | "M4"
    pub dir: String,
    /// die Steuerung liest einen Drehgeber an der Spindel mit (G33 geht)
    #[serde(default)]
    pub sync: bool,
}

#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Pt {
    pub z: f64,
    pub r: f64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Job {
    pub version: u32,
    pub job: Settings,
    pub tools: Vec<Tool>,
    /// Kontur: rechtes Ende bei z = 0
    pub profile: Vec<Vec<Pt>>,
    pub out: Out,
    /// Kommentare (lathe.gc.*), schon ohne Umlaute, mit Platzhaltern {n}
    pub texts: HashMap<String, String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Issue {
    pub code: String,
    pub op: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub v: Option<f64>,
    pub hard: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Output {
    /// None: harte Meldungen oder nichts zu tun (dann gibt das Fenster keinen G-Code aus)
    pub gcode: Option<String>,
    pub issues: Vec<Issue>,
    /// Zahl der Bearbeitungen mit Bahnen
    pub runs: usize,
}

// ---------------- Material im Dreh-Fenster (2D-Vorschau) ----------------

#[derive(Deserialize, Clone, Debug)]
pub struct StateMove {
    pub rapid: bool,
    pub z: f64,
    pub r: f64,
    /// Gewindeschnitt mit dieser Steigung (0 = keiner)
    #[serde(default)]
    pub pitch: f64,
}
#[derive(Deserialize, Clone, Debug)]
pub struct StateRun {
    pub tool: Tool,
    pub moves: Vec<StateMove>,
}
/// Auftrag: Raster, Material bis jetzt (s; null = keine Zahl), Bohrung, Bahnen und welche Fahrten (from … to) jetzt dazukommen
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct StateJob {
    pub z0: f64,
    pub h: f64,
    pub n: usize,
    pub s: Vec<Option<f64>>,
    /// Halbmesser der Bohrung je Stelle (0 = voll); fehlt er, gibt es auch keine Antwort dazu
    #[serde(default)]
    pub b: Option<Vec<f64>>,
    pub drill: [f64; 2],
    pub runs: Vec<StateRun>,
    pub from: usize,
    pub to: usize,
    pub start_z: f64,
    pub start_r: f64,
}

/// Material nach den ersten `to` Fahrten, weitergerechnet ab `from` (wie stateAt im Dreh-Fenster). Antwort: s, drill {d, z},
/// tip {z, r, run} der letzten Fahrt, n = so weit gerechnet
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // im Fenster als WebAssembly (lathe_state)
pub fn material_state(j: &StateJob) -> serde_json::Value {
    let g = Grid { z0: j.z0, h: j.h, n: j.n };
    let mut s: Arr = j.s.iter().map(|v| v.unwrap_or(f64::NAN)).collect();
    let mut b: Option<Arr> = j.b.clone().filter(|b| b.len() == j.n);
    let (mut d, mut dz_drill) = (j.drill[0], j.drill[1]);
    let mut tip: Option<(f64, f64, usize)> = None;
    let mut done = j.from;
    let mut k = 0usize;
    'all: for (ri, run) in j.runs.iter().enumerate() {
        let sh = shape_of(&run.tool);
        let dz = ref_dz(&run.tool);
        let (mut pz, mut pr) = (j.start_z, j.start_r);
        for m in &run.moves {
            if k >= j.to {
                break 'all;
            }
            if k >= j.from {
                if !m.rapid {
                    if run.tool.kind == "drill" {
                        d = run.tool.dia;
                        dz_drill = mn(dz_drill, m.z);
                        if let Some(b) = &mut b {
                            drill_hole(b, &g, run.tool.dia, m.z);
                        }
                    } else if run.tool.inside() {
                        if let Some(b) = &mut b {
                            sweep_in(b, &g, &sh, [pz - dz, pr, m.z - dz, m.r], (m.pitch > 0.0).then_some((m.pitch, m.z - dz)));
                        }
                    } else if m.pitch > 0.0 {
                        sweep_rings(&mut s, &g, &sh, [pz - dz, m.z - dz, m.z - dz, m.r], m.pitch);
                    } else {
                        sweep(&mut s, &g, &sh, pz - dz, pr, m.z - dz, m.r);
                    }
                }
                tip = Some((m.z, m.r, ri));
                done = k + 1;
            }
            pz = m.z;
            pr = m.r;
            k += 1;
        }
    }
    let num = |v: f64| if v.is_finite() { serde_json::json!(v) } else { serde_json::Value::Null };
    let mut out = serde_json::json!({
        "s": s.iter().map(|&v| num(v)).collect::<Vec<_>>(),
        "drill": { "d": d, "z": dz_drill },
        "tip": tip.map(|(z, r, ri)| serde_json::json!({ "z": z, "r": r, "run": ri })),
        "n": done,
    });
    if let Some(b) = b {
        out["b"] = serde_json::json!(b);
    }
    out
}

// ---------------- Raster ----------------
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub(crate) z0: f64,
    pub(crate) h: f64,
    pub(crate) n: usize,
}
pub(crate) fn make_grid(z_min: f64, z_max: f64, h: f64) -> Grid {
    let z0 = (z_min / h).floor() * h;
    Grid { z0, h, n: (((z_max - z0) / h).ceil() + 1.0).max(0.0) as usize }
}
pub(crate) fn z_of(g: &Grid, i: usize) -> f64 {
    g.z0 + i as f64 * g.h
}
pub(crate) fn i_of(g: &Grid, z: f64) -> usize {
    mx(0.0, mn(g.n as f64 - 1.0, js_round((z - g.z0) / g.h))) as usize
}

/// Höhenlinie der Kontur: größter Radius je Stelle. Links vom Teil bleibt das Rohteil stehen, rechts ist Luft
fn height_line(lines: &[Vec<Pt>], g: &Grid, left: f64) -> Arr {
    let mut p = vec![-HUGE; g.n];
    let put = |i: f64, r: f64, p: &mut Arr| {
        if i >= 0.0 && (i as usize) < g.n && r > p[i as usize] {
            p[i as usize] = r;
        }
    };
    let mut z_min = HUGE;
    for l in lines {
        for k in 0..l.len() {
            let (b, a) = (l[k], l[k.saturating_sub(1)]);
            z_min = mn(z_min, b.z);
            let (lo, hi) = if a.z <= b.z { (a, b) } else { (b, a) };
            let i0 = ((lo.z - g.z0) / g.h - 0.5 - EPS).ceil();
            let i1 = ((hi.z - g.z0) / g.h + 0.5 - 1e-3).floor();
            if hi.z - lo.z < EPS {
                put(js_round((lo.z - g.z0) / g.h), mx(lo.r, hi.r), &mut p);
                continue;
            }
            let at = |z: f64| lo.r + (hi.r - lo.r) * mx(0.0, mn(1.0, (z - lo.z) / (hi.z - lo.z)));
            let mut i = i0;
            while i <= i1 {
                let z = g.z0 + i * g.h;
                put(i, mx(at(mx(lo.z, z - g.h / 2.0)), at(mn(hi.z, z + g.h / 2.0))), &mut p);
                i += 1.0;
            }
        }
    }
    if z_min < HUGE {
        let mut i = 0;
        while i < g.n && z_of(g, i) < z_min - g.h / 2.0 {
            p[i] = left;
            i += 1;
        }
    }
    p
}

// ---------------- Werkzeugform ----------------
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shape {
    pub(crate) flat: f64,
    pub(crate) nose: f64,
    a_l: f64,
    a_r: f64,
    /// sin, cos, tan
    t_l: [f64; 3],
    t_r: [f64; 3],
    /// Platte zu Ende: weiter weg von der Spitze ist nichts mehr (HUGE = ohne Grenze, wie bei Drehmeißeln gerechnet)
    lim: f64,
}
impl Shape {
    /// so weit reicht die Schneide links von ihrem tiefsten Punkt (für den Abstand zum Futter)
    pub(crate) fn left(&self) -> f64 {
        if self.lim < HUGE {
            self.lim
        } else {
            or(self.flat, self.nose * self.t_l[0])
        }
    }
    fn right(&self) -> f64 {
        if self.lim < HUGE {
            self.lim
        } else {
            or(self.flat, self.nose)
        }
    }
}
pub(crate) fn shape_of(t: &Tool) -> Shape {
    let flat = match t.kind.as_str() {
        "groove" => t.width / 2.0,
        "drill" => t.dia / 2.0,
        _ => 0.0,
    };
    let thread = t.kind == "thread" || t.kind == "threadIn";
    let nose = if t.kind == "turn" || t.kind == "bore" || thread { t.nose } else { 0.0 };
    let lim = if thread { mx(0.3, t.width) } else { HUGE };
    Shape { flat, nose, a_l: t.a_l, a_r: t.a_r, t_l: t.trig_l, t_r: t.trig_r, lim }
}
fn mirror(s: &Shape) -> Shape {
    Shape { a_l: s.a_r, a_r: s.a_l, t_l: s.t_r, t_r: s.t_l, ..*s }
}
/// Werkzeugform aus den Angaben der Platte (shapeOf im Fenster): (flache Breite, Schneidenradius, Kantenwinkel links,
/// rechts in Grad; 90 = senkrecht). Stechen/Bohren flach, Drehmeißel nach Einstell- und Spitzenwinkel und Richtung.
#[allow(clippy::too_many_arguments, dead_code)] // nur im Fenster (src-wasm, lathe_parts)
pub fn tool_shape(kind: &str, hand: &str, nose: f64, kappa: f64, eps: f64, width: f64, dia: f64) -> (f64, f64, f64, f64) {
    match kind {
        "groove" => (width / 2.0, 0.0, 90.0, 90.0),
        "drill" => (dia / 2.0, 0.0, 90.0, 90.0),
        _ => {
            let main = mn(90.0, kappa);
            let back = mx(1.0, mn(90.0, 180.0 - kappa - eps));
            match hand {
                "N" => {
                    let a = mn(90.0, (180.0 - eps) / 2.0);
                    (0.0, nose, a, a)
                }
                "R" => (0.0, nose, main, back),
                _ => (0.0, nose, back, main),
            }
        }
    }
}

/// benötigte Leistung in W (Schruppen)
#[allow(dead_code)]
pub fn power_w(vc: f64, ap: f64, f: f64, kc: f64) -> f64 {
    vc * ap * f * kc / 60.0
}

/// Abstand der programmierten Spitze von der Mitte des Schneidenradius
pub(crate) fn ref_dz(t: &Tool) -> f64 {
    match t.kind.as_str() {
        "groove" => -t.width / 2.0,
        "drill" => 0.0,
        _ => match t.hand.as_str() {
            "R" => -t.nose,
            "L" => t.nose,
            _ => 0.0,
        },
    }
}
/// `flat || x` in JavaScript: die flache Breite, wenn sie nicht 0 ist (oder keine Zahl), sonst x
fn or(flat: f64, x: f64) -> f64 {
    if flat != 0.0 && !flat.is_nan() {
        flat
    } else {
        x
    }
}

/// Werkzeug-Unterkante über dem tiefsten Punkt an der Stelle dz
pub(crate) fn tool_edge(s: &Shape, dz: f64) -> f64 {
    if s.flat != 0.0 && !s.flat.is_nan() {
        return if dz.abs() <= s.flat + EPS { 0.0 } else { HUGE };
    }
    let (a, t) = if dz < 0.0 { (s.a_l, s.t_l) } else { (s.a_r, s.t_r) };
    let d = dz.abs();
    if d > s.lim + EPS {
        return HUGE;
    }
    let d0 = s.nose * t[0];
    if d <= d0 + EPS {
        return s.nose - mx(0.0, s.nose * s.nose - d * d).sqrt();
    }
    if a >= 90.0 - EPS {
        HUGE
    } else {
        s.nose * (1.0 - t[1]) + (d - d0) * t[2]
    }
}

/// F[c] = max über i von p[i] − t(z_i − z_c): so tief darf der tiefste Punkt der Schneide an der Stelle c
pub(crate) fn dilate(p: &[f64], g: &Grid, s: &Shape) -> Arr {
    let (n, h) = (g.n, g.h);
    let mut f = vec![-HUGE; n];
    let ended = s.lim < HUGE;
    let kl = (if ended { s.lim } else { or(s.flat, s.nose * s.t_l[0]) } / h + 1e-6).floor() as i64;
    let kr = (if ended { s.lim } else { or(s.flat, s.nose * s.t_r[0]) } / h + 1e-6).floor() as i64;
    let off: Vec<f64> = (-kl..=kr).map(|k| tool_edge(s, k as f64 * h)).collect();
    let ni = n as i64;
    for c in 0..ni {
        let mut best = -HUGE;
        let (mut k, e) = ((-kl).max(-c), kr.min(ni - 1 - c));
        while k <= e {
            let v = p[(c + k) as usize] - off[(k + kl) as usize];
            if v > best {
                best = v;
            }
            k += 1;
        }
        f[c as usize] = best;
    }
    if !ended && !(s.flat != 0.0 && !s.flat.is_nan()) {
        let side = |a: f64, t: [f64; 3], k0: i64, dir: i64, f: &mut Arr| {
            if a >= 90.0 - EPS {
                return;
            }
            let tan = t[2];
            let c0 = s.nose * (1.0 - t[1]) - s.nose * t[0] * tan;
            let mut run = -HUGE;
            for q in 0..ni {
                let c = if dir < 0 { q } else { ni - 1 - q };
                let i = c + dir * (k0 + 1); // dir −1: Material links vom Werkzeug
                run -= tan * h;
                if i >= 0 && i < ni && p[i as usize] - tan * (k0 + 1) as f64 * h > run {
                    run = p[i as usize] - tan * (k0 + 1) as f64 * h;
                }
                if run - c0 > f[c as usize] {
                    f[c as usize] = run - c0;
                }
            }
        };
        side(s.a_l, s.t_l, kl, -1, &mut f);
        side(s.a_r, s.t_r, kr, 1, &mut f);
    }
    f
}

/// Restmaterial nach einer geraden Fahrt des tiefsten Punkts von (z1, r1) nach (z2, r2)
#[allow(clippy::too_many_arguments)]
pub(crate) fn sweep(s_arr: &mut Arr, g: &Grid, s: &Shape, z1: f64, r1: f64, z2: f64, r2: f64) {
    let mut a_arr = vec![-HUGE; g.n];
    let (a, b) = (mn(z1, z2), mx(z1, z2));
    let i0 = mx(0.0, ((a - g.z0) / g.h - 1e-6).ceil());
    let i1 = mn(g.n as f64 - 1.0, ((b - g.z0) / g.h + 1e-6).floor());
    let put = |i: usize, r: f64, a_arr: &mut Arr| {
        if -r > a_arr[i] {
            a_arr[i] = -r;
        }
    };
    if b - a < EPS {
        put(i_of(g, a), mn(r1, r2), &mut a_arr);
    } else {
        let mut i = i0;
        while i <= i1 {
            put(i as usize, r1 + (r2 - r1) * (g.z0 + i * g.h - z1) / (z2 - z1), &mut a_arr);
            i += 1.0;
        }
    }
    take(s_arr, g, s, &a_arr);
}
/// Material weg, wo die Schneide war (a_arr = −Halbmesser ihres tiefsten Punkts je Stelle)
fn take(s_arr: &mut Arr, g: &Grid, s: &Shape, a_arr: &[f64]) {
    let e = dilate(a_arr, g, &mirror(s));
    for i in 0..g.n {
        if -e[i] < s_arr[i] {
            s_arr[i] = if -e[i] > 1e-6 { -e[i] } else { -HUGE }; // bis zur Mitte: dort ist kein Material mehr
        }
    }
}

/// Gewindeschnitt: gerechnet als Rillen im Abstand der Steigung (die Schraubenlinie im Längsschnitt). at = [von, bis
/// (soweit gefahren), Ende der Fahrt, Halbmesser]; gezählt wird vom Ende der Fahrt aus, dort bleibt der Stahl stehen
pub(crate) fn sweep_rings(s_arr: &mut Arr, g: &Grid, s: &Shape, at: [f64; 4], pitch: f64) {
    let [from, to, end, r] = at;
    if !(pitch > 1e-3) {
        return;
    }
    let mut a_arr = vec![-HUGE; g.n];
    let (lo, hi) = (mn(from, to), mx(from, to));
    let dir = if from >= end { 1.0 } else { -1.0 };
    let mut k = 0.0;
    while k * pitch <= (from - end).abs() + EPS {
        let z = end + dir * k * pitch;
        if z >= lo - EPS && z <= hi + EPS {
            let i = i_of(g, z);
            a_arr[i] = mx(a_arr[i], -r);
        }
        k += 1.0;
    }
    take(s_arr, g, s, &a_arr);
}

/// Höhe der Drehmitte in der gespiegelten Rechnung (größer als jeder Halbmesser)
pub(crate) const AXIS: f64 = 1000.0;
/// In der Bohrung schneiden. Innen gerechnet wird gespiegelt: aus dem Halbmesser r wird c − r, dann liegt das Material
/// wie außen unter der Schneide. b = Halbmesser der Bohrung je Stelle, m = [z1, r1, z2, r2]
/// Gewinde: thread = Steigung und Ende der ganzen Fahrt
pub(crate) fn sweep_in(b: &mut [f64], g: &Grid, s: &Shape, m: [f64; 4], thread: Option<(f64, f64)>) {
    let c = AXIS;
    let mut sm: Arr = b.iter().map(|b| c - b).collect();
    if let Some((pitch, end)) = thread {
        sweep_rings(&mut sm, g, s, [m[0], m[2], end, c - m[3]], pitch);
    } else {
        sweep(&mut sm, g, s, m[0], c - m[1], m[2], c - m[3]);
    }
    for (b, v) in b.iter_mut().zip(sm) {
        *b = mx(*b, c - v);
    }
}

/// Bohrer mit 118°-Spitze bis zur Stelle z
pub(crate) fn drill_hole(b: &mut [f64], g: &Grid, dia: f64, z: f64) {
    for (i, b) in b.iter_mut().enumerate() {
        let d = z_of(g, i) - z;
        if d >= 0.0 {
            *b = mx(*b, mn(dia / 2.0, d * DRILL_TAN));
        }
    }
}
/// tan 59° (halber Spitzenwinkel des Bohrers)
pub(crate) const DRILL_TAN: f64 = 1.664_279_482_350_518;

#[derive(Clone, Copy, Debug)]
pub(crate) struct P2 {
    pub(crate) z: f64,
    pub(crate) r: f64,
}

/// Bahn vereinfachen (Douglas-Peucker)
pub(crate) fn simplify(pts: &[P2], tol: f64) -> Vec<P2> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut st: Vec<(usize, usize)> = vec![(0, pts.len() - 1)];
    while let Some((a, b)) = st.pop() {
        let (pa, pb) = (pts[a], pts[b]);
        let (dz, dr) = (pb.z - pa.z, pb.r - pa.r);
        let l = hypot2(dz, dr);
        let (mut bi, mut bd) = (None, tol);
        for (i, q) in pts.iter().enumerate().take(b).skip(a + 1) {
            let d = if l < 1e-9 { hypot2(q.z - pa.z, q.r - pa.r) } else { ((q.z - pa.z) * dr - (q.r - pa.r) * dz).abs() / l };
            if d > bd {
                bd = d;
                bi = Some(i);
            }
        }
        if let Some(bi) = bi {
            keep[bi] = true;
            st.push((a, bi));
            st.push((bi, b));
        }
    }
    pts.iter().enumerate().filter(|(i, _)| keep[*i]).map(|(_, p)| *p).collect()
}

/// Drehzahl aus Schnittgeschwindigkeit, begrenzt
pub(crate) fn rpm_for(vc: f64, d: f64, max: f64) -> f64 {
    mx(1.0, js_round(mn(max, vc * 1000.0 / (std::f64::consts::PI * mx(0.5, d)))))
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Move {
    pub(crate) rapid: bool,
    pub(crate) z: f64,
    pub(crate) r: f64,
    pub(crate) feed: f64,
    /// Gewindeschnitt (G33) mit dieser Steigung, 0 = gewöhnliche Fahrt
    #[serde(skip_serializing_if = "is_zero")]
    pub(crate) pitch: f64,
}
fn is_zero(v: &f64) -> bool {
    *v == 0.0
}
#[derive(Serialize)]
pub(crate) struct Run {
    op: usize,
    tool: usize,
    rpm: f64,
    pub(crate) moves: Vec<Move>,
    pub(crate) passes: usize,
    rpms: Vec<f64>,
}

fn grid_step(len: f64) -> f64 {
    mx(0.01, len / 6000.0)
}
pub(crate) fn right_end(s: &[f64], g: &Grid) -> f64 {
    for i in (0..g.n).rev() {
        if s[i] > 0.01 {
            return z_of(g, i);
        }
    }
    0.0
}

pub(crate) struct Issues(Vec<Issue>);
impl Issues {
    pub(crate) fn bad(&mut self, code: &str, op: i64, v: Option<f64>, hard: bool) {
        if !self.0.iter().any(|i| i.code == code && i.op == op) {
            self.0.push(Issue { code: code.into(), op, v, hard });
        }
    }
    fn any_hard(&self) -> bool {
        self.0.iter().any(|i| i.hard)
    }
}

/// Zustand einer Bearbeitung (die Hilfsfunktionen in planLathe)
pub(crate) struct OpState<'a> {
    pub(crate) job: &'a Settings,
    pub(crate) g: Grid,
    pub(crate) sh: Shape,
    pub(crate) dz: f64,
    pub(crate) tool: &'a Tool,
    pub(crate) oi: i64,
    pub(crate) big_r: f64,
    z_chuck: f64,
    pub(crate) cz: f64,
    pub(crate) cr: f64,
    rpm: f64,
    need: Arr,
    pub(crate) stale: bool,
    pub(crate) run: Run,
    /// in der Bohrung: gerechnet wird mit c − r statt r (siehe sweep_in); hier steht c
    pub(crate) flip: Option<f64>,
    /// Laufzeit aller Bearbeitungen (Sekunden): Eilgang 1500 mm/min, sonst Vorschub × Drehzahl
    secs: &'a std::cell::Cell<f64>,
}

impl OpState<'_> {
    pub(crate) fn fresh(&mut self, s: &[f64]) {
        if self.stale {
            self.need = dilate(s, &self.g, &self.sh);
            self.stale = false;
        }
    }
    /// so hoch muss die Schneide an der Stelle z mindestens stehen, um nichts zu berühren
    pub(crate) fn need_at(&mut self, s: &[f64], z: f64) -> f64 {
        self.fresh(s);
        self.need[i_of(&self.g, z)]
    }
    /// Fahrt ohne Prüfung gegen das Material: nur vor dem Teil (Weg zwischen außen und der Bohrung)
    pub(crate) fn free(&mut self, z: f64, r: f64) {
        self.note(true, z, r, 0.0, 0.0);
    }
    /// Gewindeschnitt bis z auf der jetzigen Höhe, eine Steigung je Umdrehung
    pub(crate) fn thread(&mut self, s: &mut Arr, issues: &mut Issues, z: f64, pitch: f64) {
        let (g, sh) = (self.g, self.sh);
        sweep_rings(s, &g, &sh, [self.cz, z, z, self.cr], pitch);
        self.stale = true;
        self.near(issues, z, self.cr);
        self.note(false, z, self.cr, pitch, pitch);
    }
    /// Abstand zu Futter und Reitstock (nur außen: in der Bohrung sind beide nicht im Weg)
    fn near(&self, issues: &mut Issues, z: f64, r: f64) {
        let (job, sh) = (self.job, self.sh);
        if self.flip.is_some() {
            return;
        }
        let left_edge = z - sh.left();
        if left_edge < self.z_chuck + job.margin - 1e-6 {
            issues.bad("chuck", self.oi, None, true);
        }
        if job.tail_on && self.tool.kind == "drill" {
            issues.bad("tailDrill", self.oi, None, true);
        }
        if job.tail_on && mn(r, self.cr) < job.tail_d / 2.0 + 0.2 && mx(z, self.cz) + sh.right() > job.tail_z {
            issues.bad("tail", self.oi, None, true);
        }
    }
    fn note(&mut self, rapid: bool, z: f64, r: f64, f: f64, pitch: f64) {
        self.add_time(rapid, z, r, f);
        let real = self.flip.map_or(r, |c| c - r);
        self.run.moves.push(Move { rapid, z: z + self.dz, r: real, feed: if rapid { 0.0 } else { f }, pitch });
        self.run.rpms.push(self.rpm);
        self.cz = z;
        self.cr = r;
    }
    pub(crate) fn push(&mut self, s: &mut Arr, issues: &mut Issues, rapid: bool, z: f64, r: f64, f: f64) {
        let (g, sh) = (self.g, self.sh);
        if (z - self.cz).abs() < 1e-9 && (r - self.cr).abs() < 1e-9 {
            return;
        }
        // geprüft wird jede Fahrt: im Eilgang nie ins Material, nie ins Futter, nie in den Reitstock
        if rapid {
            self.fresh(s);
            let (i0, i1) = (i_of(&g, mn(z, self.cz)), i_of(&g, mx(z, self.cz)));
            for i in i0..=i1 {
                let rr = if i0 == i1 || (z - self.cz).abs() < 1e-9 { mn(r, self.cr) } else { self.cr + (r - self.cr) * mx(0.0, mn(1.0, (z_of(&g, i) - self.cz) / (z - self.cz))) };
                if self.need[i] > rr + 0.02 && rr < self.big_r + 0.02 {
                    issues.bad("rapidHit", self.oi, None, true);
                    break;
                }
            }
        } else if self.tool.kind != "drill" {
            sweep(s, &g, &sh, self.cz, self.cr, z, r);
            self.stale = true;
        }
        self.near(issues, z, r);
        self.note(rapid, z, r, f, 0.0);
    }
    fn add_time(&self, rapid: bool, z: f64, r: f64, f: f64) {
        let len = hypot2(z - self.cz, r - self.cr);
        self.secs.set(self.secs.get() + if rapid { len / 1500.0 * 60.0 } else { len / mx(0.1, f * self.rpm) * 60.0 });
    }
    /// höchste Stelle, über der das Werkzeug zwischen zwei Stellen frei ist
    pub(crate) fn top(&mut self, s: &[f64], a: f64, b: f64) -> f64 {
        self.fresh(s);
        let mut m = -HUGE;
        for i in i_of(&self.g, mn(a, b))..=i_of(&self.g, mx(a, b)) {
            if self.need[i] > m {
                m = self.need[i];
            }
        }
        m
    }
    /// im Eilgang nach (z, r): erst hoch, dann längs, dann so weit wie frei hinunter, den Rest im Vorschub
    pub(crate) fn travel(&mut self, s: &mut Arr, issues: &mut Issues, z: f64, r: f64, f: f64, safe_r: f64) {
        let t = mx(mx(self.top(s, self.cz, z) + self.job.clear, self.cr), mn(r, safe_r));
        if self.cr < t {
            self.push(s, issues, true, self.cz, t, 0.0);
        }
        self.push(s, issues, true, z, t, 0.0);
        let free = mx(r, self.top(s, z, z) + self.job.clear);
        if free < t {
            self.push(s, issues, true, z, free, 0.0);
        }
        if free > r {
            self.push(s, issues, false, z, r, f);
        }
    }
    pub(crate) fn set_rpm(&mut self, vc: f64, d: f64) {
        self.set_rpm_max(vc, d, self.job.max_rpm);
    }
    pub(crate) fn set_rpm_max(&mut self, vc: f64, d: f64, max: f64) {
        self.rpm = rpm_for(vc, d, max);
        if self.run.rpm == 0.0 {
            self.run.rpm = self.rpm;
        }
    }
}

/// Der ganze Plan (für die Ansicht im Drehbank-Fenster, latheJob.ts): Bahnen, Meldungen, Raster, Kontur (wie weit das
/// Teil je Rasterstelle reicht), Rohteil vorher und nachher, Laufzeit, Teillänge
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    runs: Vec<Run>,
    issues: Vec<Issue>,
    grid: GridOut,
    profile: Arr,
    stock: Arr,
    left: Arr,
    seconds: f64,
    part_len: f64,
    /// Loch im Rohteil: Halbmesser je Stelle (fehlt ohne Loch)
    #[serde(skip_serializing_if = "Option::is_none")]
    hole: Option<Arr>,
}
#[derive(Serialize)]
struct GridOut {
    z0: f64,
    h: f64,
    n: usize,
}

fn plan(j: &Job) -> (Vec<Run>, Issues) {
    let p = plan_full(&j.job, &j.tools, &j.profile, j.out.sync);
    (p.runs, Issues(p.issues))
}

fn plan_full(job: &Settings, tools: &[Tool], profile: &[Vec<Pt>], sync: bool) -> Plan {
    let mut issues = Issues(Vec::new());
    let big_r = job.stock_d / 2.0;
    let (mut z_end, mut r_top) = (0.0f64, 0.0f64);
    for l in profile {
        for p in l {
            z_end = mn(z_end, p.z);
            r_top = mx(r_top, p.r);
        }
    }
    let part_len = -z_end;
    let part_op = job.ops.iter().find(|o| o.kind == "part" && o.on);
    let part_tool = part_op.and_then(|o| tools.iter().find(|x| x.id == o.tool));
    let ext = part_tool.map_or(0.0, |t| t.width + 1.0); // hinter dem Teil Platz für den Abstechstahl
    let z_min = mn(z_end - ext, -job.stick_out) - 6.0;
    let z_max = job.face_allow + job.safe_z + 12.0;
    let g = make_grid(z_min, z_max, grid_step(z_max - z_min));
    let mut runs: Vec<Run> = Vec::new();
    let (z_stock, z_chuck) = (job.face_allow, -job.stick_out);

    if !profile.iter().any(|l| l.len() > 1) || !(part_len > 0.05) {
        issues.bad("noProfile", -1, None, true);
    }
    if r_top > big_r + 1e-3 {
        issues.bad("stockSmall", -1, Some(r_top * 2.0), true);
    }
    if !(big_r > 0.0) {
        issues.bad("stockBad", -1, None, true);
    }
    if !(job.max_rpm > 0.0) || !(job.vc > 0.0) {
        issues.bad("speedBad", -1, None, true);
    }
    if -z_end + ext > job.stick_out - job.margin + 1e-6 {
        issues.bad("stickOut", -1, Some(part_len + ext + job.margin), true);
    }
    let lod = job.stick_out / mx(0.1, job.stock_d);
    if !job.tail_on && lod > 4.0 {
        issues.bad("slender", -1, Some(js_round(lod * 10.0) / 10.0), false);
    }
    let last = profile.iter().flat_map(|l| l.iter().filter(|q| (q.z - z_end).abs() < 1e-6)).fold(0.0, |m, q| mx(m, q.r));
    let mut prof: Vec<Vec<Pt>> = profile.to_vec();
    if ext != 0.0 && !ext.is_nan() {
        prof.push(vec![Pt { z: z_end - ext, r: last }, Pt { z: z_end, r: last }]);
    }
    let p = height_line(&prof, &g, big_r);
    // Rohteil
    let mut s: Arr = (0..g.n).map(|i| if z_of(&g, i) <= z_stock + EPS { big_r } else { -HUGE }).collect();
    let stock = s.clone();
    let grid = GridOut { z0: g.z0, h: g.h, n: g.n };
    // Bohrung: Halbmesser je Stelle, 0 = voll
    let mut b: Arr = vec![0.0; g.n];
    let hole = (job.hole_d > 0.0).then(|| {
        for (i, v) in b.iter_mut().enumerate() {
            if job.hole_l <= 0.0 || z_of(&g, i) >= -job.hole_l - EPS {
                *v = job.hole_d / 2.0;
            }
        }
        b.clone()
    });
    if job.hole_d > 0.0 && job.hole_d >= job.stock_d - 0.2 {
        issues.bad("holeBig", -1, None, true);
    }
    if issues.any_hard() {
        return Plan { runs, issues: issues.0, grid, profile: p, stock, left: s, seconds: 0.0, part_len, hole };
    }
    let mut hollow = hole.is_some();
    let secs = std::cell::Cell::new(0.0f64);

    for (oi, op) in job.ops.iter().enumerate() {
        if !op.on {
            continue;
        }
        let oi_i = oi as i64;
        let Some(ti) = tools.iter().position(|x| x.id == op.tool) else {
            issues.bad("noTool", oi_i, None, true);
            continue;
        };
        let tool = &tools[ti];
        let want = match op.kind.as_str() {
            "drill" => "drill",
            "groove" | "part" => "groove",
            k @ ("bore" | "thread" | "threadIn") => k,
            _ => "turn",
        };
        if tool.kind != want {
            issues.bad("wrongTool", oi_i, None, true);
            continue;
        }
        let sh = shape_of(tool);
        let dz = ref_dz(tool);
        let vc = job.vc * tool.vc_pct / 100.0;
        if !(tool.feed > 0.0) || !(tool.ap > 0.0) || !(vc > 0.0) {
            issues.bad("toolBad", oi_i, None, true);
            continue;
        }
        if want == "bore" || want.starts_with("thread") {
            if want != "bore" && !sync {
                issues.bad("threadSync", oi_i, None, true);
            }
            hollow |= tool.inside();
            let start = [z_stock + mx(job.safe_z, sh.left() + 1.0) - dz, big_r + job.safe_x];
            let st = OpState { job, g, sh, dz, tool, oi: oi_i, big_r, z_chuck, cz: start[0], cr: start[1], rpm: 0.0, need: vec![], stale: true, run: Run { op: oi, tool: ti, rpm: 0.0, moves: vec![], passes: 0, rpms: vec![] }, flip: None, secs: &secs };
            let w = lathein::Work { st, s: &mut s, b: &mut b, z_end, vc, op, out: start, profile };
            let run = match want {
                "bore" => w.bore(&mut issues),
                _ => w.thread(&mut issues),
            };
            runs.extend(run.filter(|r| r.passes > 0));
            continue;
        }
        let safe_r = big_r + job.safe_x;
        let safe_c = z_stock + job.safe_z;
        let need = dilate(&s, &g, &sh);
        let mut st = OpState { job, g, sh, dz, tool, oi: oi_i, big_r, z_chuck, cz: safe_c - dz, cr: safe_r, rpm: 0.0, need, stale: false, run: Run { op: oi, tool: ti, rpm: 0.0, moves: vec![], passes: 0, rpms: vec![] }, flip: None, secs: &secs };
        st.set_rpm(vc, job.stock_d);
        let iss = &mut issues;

        match op.kind.as_str() {
            "face" => {
                // Planen: von außen zur Mitte, Schneide muss mit dem Radius über die Mitte hinaus
                let n = mx(1.0, (job.face_allow / tool.ap - 1e-6).ceil());
                let nose_l = sh.nose * sh.t_l[0];
                if job.face_allow < 1e-6 {
                    iss.bad("faceNothing", oi_i, None, false);
                }
                if job.tail_on {
                    iss.bad("tailFace", oi_i, None, true);
                }
                let mut k = 1.0;
                while k <= n && job.face_allow >= 1e-6 {
                    let z = job.face_allow * (1.0 - k / n) + nose_l;
                    if st.cr < safe_r {
                        let cz = st.cz;
                        st.push(&mut s, iss, true, cz, safe_r, 0.0);
                    }
                    st.push(&mut s, iss, true, z, safe_r, 0.0);
                    st.push(&mut s, iss, true, z, big_r + job.clear, 0.0);
                    st.push(&mut s, iss, false, z, -tool.nose, tool.feed);
                    st.push(&mut s, iss, false, z + job.clear, -tool.nose, tool.feed * 2.0);
                    st.push(&mut s, iss, true, z + job.clear, safe_r, 0.0);
                    st.run.passes += 1;
                    k += 1.0;
                }
            }
            "rough" => {
                let w = js_round(job.allow_z / g.h) as i64;
                let ni = g.n as i64;
                let pa: Arr = (0..ni)
                    .map(|i| {
                        let mut m = -HUGE;
                        let (mut k, e) = ((i - w).max(0), (i + w).min(ni - 1));
                        while k <= e {
                            if p[k as usize] > m {
                                m = p[k as usize];
                            }
                            k += 1;
                        }
                        if m > -HUGE / 2.0 {
                            m + job.allow_x
                        } else {
                            -HUGE
                        }
                    })
                    .collect();
                let f = dilate(&pa, &g, &sh);
                let z_right = mx(0.0, right_end(&s, &g)) + job.clear + or(sh.flat, tool.nose);
                let (cs, c_min) = (i_of(&g, z_right) as i64, i_of(&g, z_chuck + job.margin + tool.nose) as i64);
                let mut low = big_r;
                let mut c = c_min;
                while c <= i_of(&g, 0.0) as i64 {
                    let fc = f[c as usize];
                    if fc > -HUGE / 2.0 && fc < low {
                        low = fc;
                    }
                    c += 1;
                }
                low = mx(low, 0.0);
                let n = mx(1.0, ((big_r - low) / tool.ap - 1e-6).ceil());
                let step = (big_r - low) / n;
                let mut k = 1.0;
                while k <= n && step > 1e-4 {
                    let r = big_r - step * k;
                    let r_prev = r + step;
                    st.set_rpm(vc, r_prev * 2.0);
                    let mut b = cs;
                    while b >= c_min {
                        if f[b as usize] > r + EPS {
                            b -= 1;
                            continue;
                        }
                        let mut a = b;
                        while a - 1 >= c_min && f[(a - 1) as usize] <= r + EPS {
                            a -= 1;
                        }
                        let any = (a..=b).any(|i| s[i as usize] > r + 2e-3);
                        // auch links vom Ende des Intervalls nimmt die Schneide noch Material mit (Schneidenradius)
                        if any {
                            if b == cs {
                                st.travel(&mut s, iss, z_of(&g, b as usize), r, tool.feed, safe_r);
                            } else {
                                // Tal: an der rechten Flanke (Freiwinkel des Stahls) entlang hinunter
                                let mut q = b;
                                while q < cs && f[(q + 1) as usize] <= r_prev && f[(q + 1) as usize] > f[q as usize] - EPS {
                                    q += 1;
                                }
                                st.travel(&mut s, iss, z_of(&g, q as usize), mx(f[q as usize], r), tool.feed, safe_r);
                                if q > b {
                                    let pts: Vec<P2> = (b..=q).rev().map(|i| P2 { z: z_of(&g, i as usize), r: mx(f[i as usize], r) }).collect();
                                    for t in simplify(&pts, 0.005).into_iter().skip(1) {
                                        st.push(&mut s, iss, false, t.z, t.r, tool.feed);
                                    }
                                }
                                st.push(&mut s, iss, false, z_of(&g, b as usize), r, tool.feed);
                            }
                            st.push(&mut s, iss, false, z_of(&g, a as usize), r, tool.feed);
                            // am Ende der Kontur nach bis zur vorigen Höhe: keine Stufen
                            let mut e = a;
                            let mut up: Vec<P2> = vec![P2 { z: z_of(&g, a as usize), r }];
                            while e - 1 >= c_min && f[(e - 1) as usize] <= r_prev {
                                e -= 1;
                                up.push(P2 { z: z_of(&g, e as usize), r: mx(r, f[e as usize]) });
                            }
                            for t in simplify(&up, 0.005).into_iter().skip(1) {
                                st.push(&mut s, iss, false, t.z, t.r, tool.feed);
                            }
                            if st.cr < r_prev {
                                let cz = st.cz;
                                st.push(&mut s, iss, false, cz, r_prev, tool.feed);
                            }
                            let (cz, cr) = (st.cz, st.cr);
                            st.push(&mut s, iss, false, cz + mn(0.3, job.clear), cr + mn(0.3, job.clear), tool.feed * 3.0);
                            st.run.passes += 1;
                        }
                        b = a - 1;
                    }
                    k += 1.0;
                }
            }
            "finish" => {
                let f = dilate(&p, &g, &sh);
                let z_right = mx(0.0, right_end(&s, &g)) + job.clear + tool.nose;
                let (cs, c_min) = (i_of(&g, z_right), i_of(&g, z_chuck + job.margin + tool.nose));
                let mut c = cs;
                while c > c_min && f[c] < -tool.nose - EPS {
                    c -= 1;
                }
                let r0 = mx(-tool.nose, f[c]);
                let mut pts: Vec<P2> = vec![P2 { z: z_of(&g, c), r: r0 }];
                let mut i = c as i64 - 1;
                while i >= c_min as i64 {
                    let iu = i as usize;
                    let r = mx(-tool.nose, f[iu]);
                    pts.push(P2 { z: z_of(&g, iu), r: mn(r, big_r + 0.3) });
                    if r >= big_r - EPS && z_of(&g, iu) < z_end - ext {
                        break;
                    }
                    i -= 1;
                }
                // Schlichten heißt wenig abnehmen: steht irgendwo noch viel Material, wird es abgelehnt (erst schruppen)
                let thr = mx(job.allow_x, tool.ap) * 2.0 + 0.1;
                let (mut run0, mut big) = (0usize, 0.0f64);
                for i in 0..g.n {
                    let zi = z_of(&g, i);
                    let e = if zi >= z_end && zi <= z_stock { s[i] - mx(0.0, p[i]) } else { 0.0 };
                    if e > thr {
                        run0 += 1;
                        big = mx(big, e);
                        if run0 as f64 * g.h > job.allow_z + thr + 4.0 * g.h && f[i] < s[i] - thr {
                            iss.bad("finishDeep", oi_i, Some(js_round(big * 10.0) / 10.0), true);
                        }
                    } else {
                        run0 = 0;
                        big = 0.0;
                    }
                }
                let mut d_max = 0.0;
                for i in 0..g.n {
                    if z_of(&g, i) >= z_end && p[i] > d_max {
                        d_max = p[i];
                    }
                }
                st.set_rpm(vc, d_max * 2.0);
                st.travel(&mut s, iss, z_of(&g, cs), r0, tool.feed, safe_r);
                for t in simplify(&pts, 0.002) {
                    st.push(&mut s, iss, false, t.z, t.r, tool.feed);
                }
                if st.cr < big_r + 0.3 {
                    let (cz, cr) = (st.cz, st.cr);
                    let up = mn(big_r + 0.3, mx(cr + 0.3, st.top(&s, cz, cz) + 0.3));
                    st.push(&mut s, iss, false, cz, up, tool.feed);
                }
                st.run.passes = 1;
                // was dieser Stahl nicht erreicht (der Schneidenradius in Ecken zählt nicht)
                let mut rest = 0.0;
                for i in 0..g.n {
                    let zi = z_of(&g, i);
                    if zi >= z_end + 0.05 && zi <= -0.05 && p[i] > 0.0 {
                        rest = mx(rest, s[i] - p[i]);
                    }
                }
                if rest > mx(0.05, tool.nose) {
                    iss.bad("rest", oi_i, Some(js_round(rest * 100.0) / 100.0), false);
                }
            }
            "groove" | "part" => {
                let w = tool.width;
                let is_part = op.kind == "part";
                let z_l = if is_part { z_end - w } else { op.z.unwrap_or(-10.0) };
                let ww = if is_part { w } else { op.width.unwrap_or(w) };
                let r_b = if is_part { mx(0.0, op.d.unwrap_or(0.0) / 2.0) } else { op.d.unwrap_or(0.0) / 2.0 };
                if ww < w - 1e-6 {
                    iss.bad("grooveNarrow", oi_i, Some(w), true);
                    continue;
                }
                if r_b >= big_r - 1e-6 || r_b < 0.0 {
                    iss.bad("grooveDepth", oi_i, None, true);
                    continue;
                }
                if !is_part && (z_l < z_end - 1e-6 || z_l + ww > 1e-6) {
                    iss.bad("grooveOutside", oi_i, None, true);
                }
                let cnt = mx(1.0, ((ww - w) / (w * 0.8) - 1e-6).ceil() + 1.0);
                let bottom = if cnt > 1.0 { r_b + 0.05 } else { r_b };
                let r_out = mx(0.0, st.top(&s, z_l + w / 2.0, z_l + ww - w / 2.0)) + job.clear;
                st.set_rpm(vc, mx(1.0, (r_out - job.clear) * 2.0));
                // hohl: das Teil fällt schon ab, sobald der Stahl in der Bohrung ankommt
                if r_b < 0.02 || is_part && r_b <= b[i_of(&g, z_l + w / 2.0)] {
                    iss.bad("falls", oi_i, None, false);
                }
                let mut k = 0.0;
                while k < cnt {
                    let z = z_l + ww - w / 2.0 - if cnt > 1.0 { (ww - w) * k / (cnt - 1.0) } else { 0.0 };
                    st.travel(&mut s, iss, z, mx(r_out, r_b + job.clear), tool.feed, safe_r);
                    let mut r = mx(0.0, st.top(&s, z, z));
                    while r > bottom + 1e-6 {
                        r = mx(bottom, r - tool.ap);
                        // nahe der Mitte langsamer (Abstechen)
                        let f = if r < mn(3.0, big_r * 0.3) && is_part { tool.feed * 0.5 } else { tool.feed };
                        st.push(&mut s, iss, false, z, r, f);
                        if r > bottom + 1e-6 {
                            st.push(&mut s, iss, false, z, r + 0.2, tool.feed * 3.0);
                        }
                    }
                    let cr = st.cr;
                    st.push(&mut s, iss, false, z, mx(cr, r_out), tool.feed * 4.0);
                    st.run.passes += 1;
                    k += 1.0;
                }
                if cnt > 1.0 {
                    st.travel(&mut s, iss, z_l + ww - w / 2.0, r_out, tool.feed, safe_r);
                    st.push(&mut s, iss, false, z_l + ww - w / 2.0, r_b, tool.feed);
                    st.push(&mut s, iss, false, z_l + w / 2.0, r_b, tool.feed);
                    st.push(&mut s, iss, false, z_l + w / 2.0, r_out, tool.feed * 4.0);
                }
            }
            "drill" => {
                let depth = op.depth.unwrap_or(0.0);
                if !(depth > 0.0) {
                    iss.bad("drillDepth", oi_i, None, true);
                    continue;
                }
                if tool.dia >= job.stock_d {
                    iss.bad("drillBig", oi_i, None, true);
                    continue;
                }
                if depth > job.stick_out + 1e-6 {
                    iss.bad("drillDeep", oi_i, Some(depth), false);
                }
                st.set_rpm(vc, tool.dia);
                let z_top = mx(0.0, right_end(&s, &g));
                // der Bohrer steht auf der Drehmitte: erst vor dem Teil zur Mitte, dann längs (die Außenform zählt hier nicht)
                let mut raw = |st: &mut OpState, rapid: bool, z: f64, r: f64, f: f64| {
                    if job.tail_on {
                        iss.bad("tailDrill", oi_i, None, true);
                    }
                    if rapid && z < z_top + 0.2 && r > 1e-6 {
                        iss.bad("rapidHit", oi_i, None, true);
                    }
                    st.add_time(rapid, z, r, f);
                    st.run.moves.push(Move { rapid, z, r, feed: if rapid { 0.0 } else { f }, pitch: 0.0 });
                    st.run.rpms.push(st.rpm);
                    st.cz = z;
                    st.cr = r;
                };
                raw(&mut st, true, safe_c, 0.0, 0.0);
                raw(&mut st, true, z_top + job.clear, 0.0, 0.0);
                let mut z = z_top;
                while z > -depth + 1e-6 {
                    let next = mx(-depth, z - tool.ap);
                    if z < z_top {
                        raw(&mut st, true, z_top + job.clear, 0.0, 0.0);
                        raw(&mut st, true, z + 0.5, 0.0, 0.0);
                    }
                    raw(&mut st, false, next, 0.0, tool.feed);
                    z = next;
                    st.run.passes += 1;
                }
                raw(&mut st, true, safe_c, 0.0, 0.0);
                raw(&mut st, true, safe_c, safe_r, 0.0);
                runs.push(st.run);
                drill_hole(&mut b, &g, tool.dia, -depth);
                continue;
            }
            _ => {}
        }
        // frei fahren: erst nach außen, dann vor das Teil
        if st.cr < safe_r {
            let cz = st.cz;
            st.push(&mut s, iss, true, cz, safe_r, 0.0);
        }
        st.push(&mut s, iss, true, safe_c - dz, safe_r, 0.0);
        if st.run.passes > 0 {
            runs.push(st.run);
        }
    }
    if hollow {
        // Wand zwischen Bohrung und Außenform, mit allen Einstichen und Gewinden
        let mut wall = HUGE;
        for i in 0..g.n {
            let z = z_of(&g, i);
            if z > z_end + 0.1 && z < -0.1 && b[i] > 0.0 && s[i] > -HUGE / 2.0 {
                wall = mn(wall, s[i] - b[i]);
            }
        }
        if wall < WALL_SOFT {
            issues.bad(if wall < WALL_HARD { "wallGone" } else { "wallThin" }, -1, Some(mx(0.0, js_round(wall * 100.0) / 100.0)), wall < WALL_HARD);
        }
    }
    Plan { runs, issues: issues.0, grid, profile: p, stock, left: s, seconds: secs.get(), part_len, hole }
}
/// Wand zwischen Bohrung und Außenform: darunter gibt es kein Programm, darunter eine Warnung (mm)
const WALL_HARD: f64 = 0.2;
const WALL_SOFT: f64 = 1.0;

/// Der Plan für die Ansicht (Befehl lathe_plan; im Fenster als WebAssembly)
#[allow(dead_code)]
pub fn plan_for(j: &Job) -> Result<Plan, String> {
    if j.version != JOB_VERSION {
        return Err(format!("job version {} (this build understands {})", j.version, JOB_VERSION));
    }
    Ok(plan_full(&j.job, &j.tools, &j.profile, j.out.sync))
}

/// Bahnen, Meldungen und – wenn nichts Hartes dagegen spricht – der G-Code (latheGcodeFromDesign in latheJob.ts)
pub fn generate(j: &Job) -> Result<Output, String> {
    if j.version != JOB_VERSION {
        return Err(format!("job version {} (this build understands {})", j.version, JOB_VERSION));
    }
    let (runs, issues) = plan(j);
    let n_runs = runs.len();
    if issues.any_hard() || runs.is_empty() {
        return Ok(Output { gcode: None, issues: issues.0, runs: n_runs });
    }
    Ok(Output { gcode: Some(gcode(&runs, j)), issues: issues.0, runs: n_runs })
}

fn gcode(runs: &[Run], j: &Job) -> String {
    let (job, o) = (&j.job, &j.out);
    let c = |key: &str, params: &[(&str, String)]| -> String {
        let mut s = j.texts.get(key).cloned().unwrap_or_else(|| key.to_string());
        for (k, v) in params {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        format!("({s})")
    };
    let mut out: Vec<String> = Vec::new();
    let k = (if o.x_mode == "dia" || o.x_mode == "g7" { 2.0 } else { 1.0 }) * o.x_sign;
    let f3 = |v: f64| to_fixed(if v.abs() < 5e-4 { 0.0 } else { v }, 3);
    let x_w = |r: f64| format!("X{}", f3(r * k));
    let z_w = |z: f64| format!("Z{}", f3(z));
    let safe_r = job.stock_d / 2.0 + job.safe_x;
    let safe_z = job.face_allow + job.safe_z;
    out.push(c("title", &[]));
    out.push(format!("G21 {}", c("mm", &[])));
    out.push(format!("G90 {}", c("abs", &[])));
    out.push(format!("G94 {}", c("feedMin", &[])));
    if o.x_mode == "g7" {
        out.push(format!("G7 {}", c("g7", &[])));
    }
    if o.x_mode == "g8" {
        out.push(format!("G8 {}", c("g8", &[])));
    }
    // m8: Ein/Aus des Motorreglers hängt am Kühlmittel-Ausgang
    let ctl = o.spindle != "hand";
    let stop = |out: &mut Vec<String>| {
        if o.spindle == "m8" {
            out.push(format!("M9 {}", c("off", &[])));
        }
        out.push(format!("M5 {}", c("off", &[])));
    };
    let mut tool_id = String::new();
    let mut on = 0.0f64;
    for (ri, run) in runs.iter().enumerate() {
        let tool = &j.tools[run.tool];
        let tn = [("n", js_num(tool.num)), ("name", tool.name.clone())];
        let same = ri > 0 && tool_id == tool.id;
        if ri > 0 && !same {
            if on != 0.0 && ctl {
                stop(&mut out);
            }
            out.push(format!("M0 {}", c("tool", &tn)));
            on = 0.0;
        }
        if o.spindle == "hand" {
            if on != run.rpm {
                out.push(format!("M0 {}", c("hand", &[("rpm", js_num(run.rpm))])));
            }
            on = run.rpm;
        }
        // nach jeder Pause kann die Maschine von Hand verfahren worden sein: immer erst vor das Teil, dann nach außen
        out.push(format!("G0 {} {}", z_w(safe_z), c(&format!("op.{}", job.ops[run.op].kind), &tn)));
        out.push(format!("G0 {}", x_w(safe_r)));
        let threads = run.moves.iter().any(|m| m.pitch > 0.0);
        let (mut rpm, mut feed, mut lz, mut lr) = (on, -1.0f64, safe_z, safe_r);
        for (i, m) in run.moves.iter().enumerate() {
            let want = run.rpms[i];
            if ctl && want != rpm && (on == 0.0 || m.rapid) {
                out.push(format!("{} S{} {}", o.dir, js_num(want), c("on", &[("rpm", js_num(want))])));
                if on == 0.0 && o.spindle == "m8" {
                    out.push(format!("M8 {}", c("on", &[("rpm", js_num(want))])));
                }
                if on == 0.0 {
                    out.push(format!("G4 P3 {}", c("spinUp", &[])));
                } else if threads {
                    // beim Gewinde muss die Drehzahl vor dem ersten Schnitt stehen
                    out.push(format!("G4 P2 {}", c("spinUp", &[])));
                }
                rpm = want;
                on = want;
            }
            let mut w: Vec<String> = Vec::new();
            if (m.z - lz).abs() > 4e-4 {
                w.push(z_w(m.z));
            }
            if (m.r - lr).abs() > 4e-4 {
                w.push(x_w(m.r));
            }
            if w.is_empty() {
                continue;
            }
            if m.pitch > 0.0 {
                // Z hängt an der Spindel: K = Weg je Umdrehung. Danach gilt kein Vorschub mehr
                out.push(format!("G33 {} K{}", w.join(" "), js_num(js_round(m.pitch * 1e4) / 1e4)));
                feed = -1.0;
                lz = m.z;
                lr = m.r;
                continue;
            }
            // Vorschub je Minute aus der Drehzahl, die gerade läuft
            let f = mx(1.0, js_round(m.feed * if o.spindle == "hand" { run.rpm } else { rpm }));
            out.push(if m.rapid { format!("G0 {}", w.join(" ")) } else { format!("G1 {}{}", w.join(" "), if f != feed { format!(" F{}", js_num(f)) } else { String::new() }) });
            if !m.rapid {
                feed = f;
            }
            lz = m.z;
            lr = m.r;
        }
        tool_id = tool.id.clone();
    }
    if ctl {
        stop(&mut out);
    } else {
        out.push(format!("M0 {}", c("handOff", &[])));
    }
    out.push(format!("M30 {}", c("end", &[])));
    out.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// von Hand: Raster ab −10 in Schritten von 0,5 bis +3 → 27 Zellen, Zelle 20 liegt bei 0
    #[test]
    fn grid_and_speed() {
        let g = make_grid(-10.0, 3.0, 0.5);
        assert_eq!((g.z0, g.n), (-10.0, 27));
        assert_eq!(i_of(&g, 0.0), 20);
        assert_eq!(i_of(&g, 100.0), 26);
        // 90 m/min an Ø 30: 90 000 / (π · 30) = 954,9 → 955 U/min; begrenzt auf 800
        assert_eq!(rpm_for(90.0, 30.0, 1500.0), 955.0);
        assert_eq!(rpm_for(90.0, 30.0, 800.0), 800.0);
        assert!(rpm_for(90.0, 30.0, f64::NAN).is_nan());
        assert_eq!(power_w(90.0, 0.5, 0.1, 2000.0), 150.0);
    }

    /// von Hand: CCMT 95°/80° rechts → hinten 180 − 95 − 80 = 5°; links gespiegelt; neutral (180 − 35) / 2 = 72,5°
    #[test]
    fn tool_shapes() {
        assert_eq!(tool_shape("turn", "R", 0.4, 95.0, 80.0, 0.0, 0.0), (0.0, 0.4, 90.0, 5.0));
        assert_eq!(tool_shape("turn", "L", 0.4, 95.0, 80.0, 0.0, 0.0), (0.0, 0.4, 5.0, 90.0));
        assert_eq!(tool_shape("turn", "N", 0.2, 93.0, 35.0, 0.0, 0.0), (0.0, 0.2, 72.5, 72.5));
        assert_eq!(tool_shape("groove", "N", 0.0, 90.0, 0.0, 2.0, 0.0), (1.0, 0.0, 90.0, 90.0));
        assert_eq!(tool_shape("drill", "N", 0.0, 90.0, 0.0, 0.0, 5.0), (2.5, 0.0, 90.0, 90.0));
        // sehr spitze Platte: hinten mindestens 1°; fehlender Winkel bleibt keine Zahl (wie Math.min im Fenster)
        assert_eq!(tool_shape("turn", "R", 0.4, 95.0, 90.0, 0.0, 0.0).3, 1.0);
        assert!(tool_shape("turn", "R", 0.4, f64::NAN, 80.0, 0.0, 0.0).2.is_nan());
    }

    /// Vergleich mit turn.ts: dieselben Fälle wie tests/latheRust.test.ts – Meldungen und G-Code genau gleich
    #[test]
    fn same_result_as_typescript() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/lathe-cases.json.gz");
        let cases: Value = serde_json::from_reader(flate2::read::GzDecoder::new(std::fs::File::open(&path).unwrap())).unwrap();
        let cases = cases.as_array().unwrap();
        assert!(cases.len() >= 30, "only {} cases", cases.len());
        let (mut lines, mut issues) = (0usize, 0usize);
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
            let out = generate(&job).unwrap_or_else(|e| panic!("{name}: {e}"));
            let want: Vec<(String, i64, Option<f64>, bool)> = c["issues"].as_array().unwrap().iter().map(|i| (i["code"].as_str().unwrap().to_string(), i["op"].as_i64().unwrap(), i["v"].as_f64(), i["hard"].as_bool().unwrap())).collect();
            let got: Vec<(String, i64, Option<f64>, bool)> = out.issues.iter().map(|i| (i.code.clone(), i.op, i.v, i.hard)).collect();
            assert_eq!(got, want, "{name}: issues");
            assert_eq!(out.runs as u64, c["runs"].as_u64().unwrap(), "{name}: runs");
            match (out.gcode.as_deref(), c["gcode"].as_str()) {
                (None, None) => {}
                (Some(got), Some(want)) => {
                    let (got, want): (Vec<&str>, Vec<&str>) = (got.split('\n').collect(), want.split('\n').collect());
                    for (k, (a, b)) in got.iter().zip(&want).enumerate() {
                        assert!(a == b, "{name}: line {}\n  Rust:    {a}\n  turn.ts: {b}", k + 1);
                    }
                    assert_eq!(got.len(), want.len(), "{name}: number of lines");
                    lines += want.len();
                }
                (g, w) => panic!("{name}: Rust gives a program: {}, turn.ts: {}", g.is_some(), w.is_some()),
            }
            issues += out.issues.len();
        }
        println!("{} cases, {lines} G-code lines and {issues} messages the same as turn.ts", cases.len());
    }
}
