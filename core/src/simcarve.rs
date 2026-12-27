//! MATERIALABTRAG LIVE IN DER SIMULATION – Zwilling von `src/sim/simCarve.ts` (LiveCarve vorwärts bis zu einer Stelle,
//! holderFor, toolSections, linePower, rasterMoves): Fräsen ins Höhenraster (genauer Abdruck, Kegel), Laser-Dosis,
//! Plasma, Drehachse (rund, eckig mit Flächen, Kegel), Warnungen (Eilgang/Spindel aus im Material, Schaft, Halter).
//!
//! Gerechnet wird wie im Fenster in Stücken (300 Zellen je Stück); das Stück hängt nicht von der Zeit ab. Zwischenstände
//! (16 Bit) braucht es hier nicht: verglichen wird nur, wenn das Fenster von vorn bis zum Ziel durchgerechnet hat.
//! Nur Anzeige – nichts geht an die Maschine. Fälle: `tests/fixtures/simcarve-cases.json.gz`.

use crate::carvesim::{is_tool_change, profile, Profile, Tool as CTool};
use crate::gcodesim::{hypot2, hypot3, mn, mx};
use crate::jsmath::{self, js_round};
use crate::rotarystock::{cone_radius, corner_radius, faces, is_prism, perimeter, RotaryStock};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::f64::consts::PI;

/// Uhr für die Rechenzeit je Schritt: in der App die des Rechners; im WebAssembly gibt es keine – dort die des Browsers
/// (performance.now, beim Laden in rustNow.ts als `env.cnc_now_ms` mitgegeben)
#[cfg(not(target_arch = "wasm32"))]
mod clock {
    pub type Instant = std::time::Instant;
    pub fn now() -> Instant {
        std::time::Instant::now()
    }
}
#[cfg(target_arch = "wasm32")]
mod clock {
    use std::time::Duration;
    #[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
    pub struct Instant(f64);
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn cnc_now_ms() -> f64;
    }
    pub fn now() -> Instant {
        Instant(unsafe { cnc_now_ms() })
    }
    impl Instant {
        pub fn elapsed(&self) -> Duration {
            Duration::from_secs_f64((now().0 - self.0).max(0.0) / 1000.0)
        }
    }
    impl std::ops::Add<Duration> for Instant {
        type Output = Instant;
        fn add(self, d: Duration) -> Instant {
            Instant(self.0 + d.as_secs_f64() * 1000.0)
        }
    }
}

const MAX_CELLS: f64 = 3_000_000.0;
const MAX_SIDE: f64 = 4096.0;
const TOUCH: f64 = 0.05;
const DOSE_MAX: f64 = 150.0;
const PLASMA_CUT: f64 = 100.0;
const PLASMA_HEAT: f64 = 0.6;
const MOVE_RAPID: u8 = 0;
const MOVE_CUT: u8 = 1;

fn opt_num<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    Ok(Option::<f64>::deserialize(d)?)
}

/// Fräser des Fensters (ToolGeom): Form und Maße für Schaft und Halter
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ToolGeom {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default, deserialize_with = "opt_num")]
    pub diameter: Option<f64>,
    #[serde(default, deserialize_with = "opt_num")]
    pub angle: Option<f64>,
    #[serde(default, deserialize_with = "opt_num")]
    pub tip_dia: Option<f64>,
    #[serde(default, deserialize_with = "opt_num")]
    pub corner_r: Option<f64>,
    #[serde(default, deserialize_with = "opt_num")]
    pub round_h: Option<f64>,
    /// T-Nut-Fräser: Ø des Halses und Höhe des Kopfs
    #[serde(default, deserialize_with = "opt_num")]
    pub neck_dia: Option<f64>,
    #[serde(default, deserialize_with = "opt_num")]
    pub head_h: Option<f64>,
    #[serde(default, deserialize_with = "opt_num")]
    pub shank_dia: Option<f64>,
    #[serde(default, deserialize_with = "opt_num")]
    pub flute_len: Option<f64>,
    #[serde(default, deserialize_with = "opt_num")]
    pub length: Option<f64>,
    /// eingetragener Überstand aus der Spannzange (fehlt: geschätzt)
    #[serde(default, deserialize_with = "opt_num")]
    pub stickout: Option<f64>,
    /// Ø der Spannmutter (fehlt: nach dem Schaft geschätzt)
    #[serde(default, deserialize_with = "opt_num")]
    pub holder_dia: Option<f64>,
}
impl ToolGeom {
    fn ctool(&self) -> CTool {
        CTool { kind: self.kind.clone(), diameter: self.diameter, angle: self.angle, tip_dia: self.tip_dia, corner_r: self.corner_r, round_h: self.round_h, neck_dia: self.neck_dia }
    }
    /// T-Nut-Fräser: sein Kopf, wie er beim Eintauchen von oben ein rundes Loch macht
    fn head(&self) -> Option<ToolGeom> {
        (self.kind.as_deref() == Some(crate::tslot::KIND)).then(|| endmill(self.diameter.unwrap_or(3.0)))
    }
}
/// a || b (0, NaN und fehlend zählen als nicht angegeben)
fn or(a: Option<f64>, b: f64) -> f64 {
    a.filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(b)
}
fn prof(t: Option<&ToolGeom>) -> Profile {
    let c = t.map(|t| t.ctool());
    profile(c.as_ref())
}

#[derive(Clone, Copy, Debug)]
pub struct Holder {
    pub r: f64,
    pub shank_r: f64,
    pub flute_len: f64,
    pub stickout: f64,
    pub holder_r: f64,
}
/// Fräser mit Schaft und Spannzange (holderFor)
pub fn holder_for(t: Option<&ToolGeom>) -> Holder {
    let r = mx(0.05, or(t.and_then(|t| t.diameter), 3.0) / 2.0);
    let cone = prof(t).at(r);
    let shank_r = mx(0.5, or(t.and_then(|t| t.shank_dia), or(t.and_then(|t| t.diameter), 3.0)) / 2.0);
    let flute_len = mx(mx(0.5, or(t.and_then(|t| t.flute_len), 4.0 * r)), if cone.is_finite() { cone } else { 0.0 });
    let length = mx(flute_len + 5.0, or(t.and_then(|t| t.length), 38.0));
    let stickout = mx(1.0, or(t.and_then(|t| t.stickout), mx(flute_len + 3.0, length * 0.6)));
    let guess = if shank_r <= 3.6 { 9.5 } else if shank_r <= 5.1 { 14.0 } else { 17.5 };
    let holder_r = or(t.and_then(|t| t.holder_dia), guess * 2.0) / 2.0;
    Holder { r, shank_r, flute_len, stickout, holder_r }
}

/// Abschnitt (Werkzeug) je Zeile: nach jedem M0/M1/M6 kommt der nächste Fräser
pub fn tool_sections<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<i32> {
    let mut out = vec![];
    let mut k = 0;
    let mut buf = vec![];
    for l in lines {
        out.push(k);
        if is_tool_change(l, &mut buf) {
            k += 1;
        }
    }
    out.push(k);
    out
}
/// Höhe der Schneide über der Spitze im Abstand r von der Mitte (Unendlich = außerhalb) – fürs Bild des Fräsers
#[allow(dead_code)] // nur im Fenster (WebAssembly)
pub fn tool_height(t: Option<&ToolGeom>, r: f64) -> f64 {
    prof(t).at(r)
}

/// Laserleistung je Zeile (S modal, 0…1); ohne S überall 1
pub fn line_power<'a>(lines: impl Iterator<Item = &'a str>, s_max: f64) -> Vec<f32> {
    let max = mx(1.0, s_max);
    let mut s = -1.0;
    lines
        .map(|l| {
            // Kommentare weg: (…) geschlossen, ; bis zum Ende
            let c: Vec<char> = l.chars().collect();
            let mut t: Vec<char> = vec![];
            let mut i = 0;
            while i < c.len() {
                if c[i] == '(' {
                    if let Some(k) = c[i + 1..].iter().position(|&x| x == ')') {
                        i += k + 2;
                        continue;
                    }
                }
                if c[i] == ';' {
                    break;
                }
                t.push(c[i]);
                i += 1;
            }
            if let Some(v) = s_word(&t) {
                s = v;
            }
            (if s < 0.0 { 1.0 } else { mn(1.0, s / max) }) as f32
        })
        .collect()
}
/// /S\s*(\d*\.?\d+)/i: erste Stelle, an der es passt
fn s_word(t: &[char]) -> Option<f64> {
    for k in 0..t.len() {
        if t[k] != 'S' && t[k] != 's' {
            continue;
        }
        let mut i = k + 1;
        while i < t.len() && crate::gcodesim::js_space(t[i]) {
            i += 1;
        }
        let a0 = i;
        while i < t.len() && t[i].is_ascii_digit() {
            i += 1;
        }
        let a = &t[a0..i];
        if i < t.len() && t[i] == '.' && i + 1 < t.len() && t[i + 1].is_ascii_digit() {
            let mut j = i + 1;
            while j < t.len() && t[j].is_ascii_digit() {
                j += 1;
            }
            let txt: String = t[a0..j].iter().collect();
            return crate::importdxf::parse_float(&txt).into();
        }
        if !a.is_empty() {
            let txt: String = a.iter().collect();
            return Some(crate::importdxf::parse_float(&txt));
        }
    }
    None
}

// ---------------------------------------------------------------------
// Zellen um den Fräser
// ---------------------------------------------------------------------

struct Kernel {
    di: Vec<i32>,
    dj: Vec<i32>,
    dz: Vec<f32>,
    dist: Vec<f32>,
    r: f64,
}
/// kernel() in carveSim.ts: Zellen bis Radius + halbe Zelle, nach Abstand sortiert, mit Höhe der Schneide
fn kernel(t: Option<&ToolGeom>, c: f64) -> Kernel {
    let r = mx(0.05, t.and_then(|t| t.diameter).unwrap_or(3.0) / 2.0);
    let f = prof(t);
    let n = (r / c).ceil();
    let n = if n.is_finite() { n as i64 } else { 0 };
    let mut list: Vec<(i32, i32, f64, f64)> = vec![];
    for j in -n..=n {
        for i in -n..=n {
            let d = hypot2(i as f64, j as f64) * c;
            if d <= r + c * 0.5 {
                list.push((i as i32, j as i32, f.at(mn(d, r)), d));
            }
        }
    }
    list.sort_by(|a, b| a.3.partial_cmp(&b.3).unwrap_or(std::cmp::Ordering::Equal));
    Kernel { di: list.iter().map(|q| q.0).collect(), dj: list.iter().map(|q| q.1).collect(), dz: list.iter().map(|q| q.2 as f32).collect(), dist: list.iter().map(|q| q.3 as f32).collect(), r }
}
fn endmill(d: f64) -> ToolGeom {
    ToolGeom { kind: Some("endmill".into()), diameter: Some(d), ..Default::default() }
}
/// exactKernel(): etwas größer als der Fräser (die Mitte liegt nicht auf einer Zellmitte), R = echter Radius
fn exact_kernel(t: Option<&ToolGeom>, c: f64) -> Kernel {
    let dia = t.and_then(|t| t.diameter).unwrap_or(3.0);
    let mut k = kernel(Some(&endmill(dia + 2.0 * c)), c);
    k.r = mx(0.05, dia / 2.0);
    k
}

// ---------------------------------------------------------------------
// Programm und Auftrag
// ---------------------------------------------------------------------

use crate::gcodesim::Col;

/// G-Code des Programms: ein gemeinsamer Text statt eines Textes je Zeile
#[derive(Clone)]
pub struct Lines(pub std::sync::Arc<String>);
impl Lines {
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l))
    }
}

pub struct Prog {
    pub n: usize,
    pub x0: Col<f32>,
    pub y0: Col<f32>,
    pub z0: Col<f32>,
    pub x1: Col<f32>,
    pub y1: Col<f32>,
    pub z1: Col<f32>,
    pub kind: Col<u8>,
    pub line: Col<u32>,
    pub dur: Col<f32>,
    pub dur_plain: Option<Col<f32>>,
    pub lines: Lines,
    pub rotary: Option<Rot>,
}
pub struct Rot {
    pub r: f64,
    pub along_y: bool,
    pub stock: RotaryStock,
    /// nicht rund: Bewegungen schon im Raster-System, Fläche je Bewegung (eckig)
    pub raster: Option<[Vec<f32>; 6]>,
    pub face: Option<Vec<i16>>,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct PlateStock {
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
    pub w: f64,
    pub h: f64,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Opts {
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub tools: Vec<Option<ToolGeom>>,
    pub thickness: f64,
    #[serde(default)]
    pub s_max: Option<f64>,
    #[serde(default)]
    pub beam: Option<f64>,
    #[serde(default)]
    pub kerf: Option<f64>,
    #[serde(default)]
    pub stock: Option<PlateStock>,
}

struct Moves {
    x0: Col<f32>,
    y0: Col<f32>,
    z0: Col<f32>,
    x1: Col<f32>,
    y1: Col<f32>,
    z1: Col<f32>,
}

/// Bewegungen im Raster-System (rasterMoves)
/// Laser: Striche – eine Bewegung setzt den Strich der vorigen fort, wenn beide schneiden, ohne Absetzen aneinander
/// anschließen und in dieselbe Richtung gehen (Gravurzeile aus vielen Bildpunkt-Stücken, gerade Linie aus mehreren
/// Stücken). Wert = erste Bewegung des Strichs
fn strokes(p: &Prog, g: &Moves) -> Vec<i32> {
    let mut out = Vec::with_capacity(p.n);
    for m in 0..p.n {
        let mut same = false;
        if m > 0 && p.kind[m] == MOVE_CUT && p.kind[m - 1] == MOVE_CUT {
            let k = m - 1;
            let joined = g.x1[k] == g.x0[m] && g.y1[k] == g.y0[m] && g.z1[k] == g.z0[m];
            let (ax, ay, az) = (g.x1[k] as f64 - g.x0[k] as f64, g.y1[k] as f64 - g.y0[k] as f64, g.z1[k] as f64 - g.z0[k] as f64);
            let (bx, by, bz) = (g.x1[m] as f64 - g.x0[m] as f64, g.y1[m] as f64 - g.y0[m] as f64, g.z1[m] as f64 - g.z0[m] as f64);
            let (la, lb) = (hypot3(ax, ay, az), hypot3(bx, by, bz));
            if joined && la > 1e-9 && lb > 1e-9 {
                let dot = (ax * bx + ay * by + az * bz) / (la * lb);
                same = dot > 0.9999;
            }
        }
        out.push(if same { out[m - 1] } else { m as i32 });
    }
    out
}

fn raster_moves(p: &Prog) -> Moves {
    let Some(rot) = &p.rotary else {
        return Moves { x0: p.x0.clone(), y0: p.y0.clone(), z0: p.z0.clone(), x1: p.x1.clone(), y1: p.y1.clone(), z1: p.z1.clone() };
    };
    if let Some(q) = &rot.raster {
        return Moves { x0: q[0].clone().into(), y0: q[1].clone().into(), z0: q[2].clone().into(), x1: q[3].clone().into(), y1: q[4].clone().into(), z1: q[5].clone().into() };
    }
    let n = p.n;
    let mut c: [Vec<f32>; 6] = std::array::from_fn(|_| vec![0.0; n]);
    for m in 0..n {
        let q = unroll([p.x0[m], p.y0[m], p.z0[m], p.x1[m], p.y1[m], p.z1[m]], rot.r, rot.along_y);
        for (v, q) in c.iter_mut().zip(q) {
            v[m] = q;
        }
    }
    let [x0, y0, z0, x1, y1, z1] = c.map(Col::new);
    Moves { x0, y0, z0, x1, y1, z1 }
}

/// eine gewickelte Bewegung zurück auf die Abwicklung: x = entlang der Achse, y = Winkel × R (stetig), z = Abstand − R
fn unroll(p: [f32; 6], r: f64, along_y: bool) -> [f32; 6] {
    let mut out = [0f32; 6];
    let pp = PI * r;
    for end in [0, 3] {
        let (x, y, z) = (p[end] as f64, p[end + 1] as f64, p[end + 2] as f64);
        let (along, q) = if along_y { (y, -x) } else { (x, y) };
        let mut w = jsmath::atan2(q, z + r) * r;
        if end > 0 {
            while w - out[1] as f64 > pp {
                w -= 2.0 * pp;
            }
            while w - (out[1] as f64) < -pp {
                w += 2.0 * pp;
            }
        }
        out[end] = along as f32;
        out[end + 1] = w as f32;
        out[end + 2] = (hypot2(q, z + r) - r) as f32;
    }
    out
}

/// Raster des Materials: Zellen, linke untere Ecke, Zellgröße, Tiefe, Dosis zum Durchschneiden
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub nx: usize,
    pub ny: usize,
    pub x0: f64,
    pub y0: f64,
    pub cell: f64,
    pub t: f64,
    pub cut_dose: f64,
}

/// Laserpunkt / Schnittspalt als Radius
fn spot_of(kind: Kind, o: &Opts) -> f64 {
    if kind == Kind::Laser { mx(0.02, o.beam.unwrap_or(0.15) / 2.0) } else { mx(0.1, o.kerf.unwrap_or(1.5) / 2.0) }
}
fn kind_of(o: &Opts) -> Kind {
    match o.kind.as_deref() {
        Some("laser") => Kind::Laser,
        Some("plasma") => Kind::Plasma,
        _ => Kind::Mill,
    }
}

/// Raster um n Bewegungen: mv(m) = x0 y0 z0 x1 y1 z1 im Raster-System, cut(m) = Schnitt (Laser/Plasma), tool(m) = Fräser.
/// None = nichts zu fräsen
fn grid_for(n: usize, o: &Opts, tools: &[Option<ToolGeom>], rot: Option<&RotaryStock>, mv: impl Fn(usize) -> [f32; 6], cut: impl Fn(usize) -> bool, tool: impl Fn(usize) -> usize) -> Option<Grid> {
    let kind = kind_of(o);
    let spot = spot_of(kind, o);
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for m in 0..n {
        let [gx0, gy0, gz0, gx1, gy1, gz1] = mv(m).map(f64::from);
        let skip = if kind == Kind::Mill { mn(gz0, gz1) >= 0.0 } else { !cut(m) };
        if skip {
            continue;
        }
        let r = if kind == Kind::Mill { mx(0.05, or(tools[tool(m)].as_ref().and_then(|t| t.diameter), 3.0) / 2.0) } else { spot * if kind == Kind::Plasma { 2.0 } else { 1.0 } };
        let (a, b, c, d) = (gx0, gx1, gy0, gy1);
        x0 = mn(mn(x0, a - r), b - r);
        x1 = mx(mx(x1, a + r), b + r);
        y0 = mn(mn(y0, c - r), d - r);
        y1 = mx(mx(y1, c + r), d + r);
    }
    if !(x1 > x0) {
        return None;
    }
    let margin = mx(4.0, 0.06 * mx(x1 - x0, y1 - y0));
    let mut a = (x0 - margin, y0 - margin, x1 + margin, y1 + margin);
    if let Some(st) = rot {
        let pp = perimeter(st);
        a = if is_prism(st) { (a.0, 0.0, a.2, pp) } else { (a.0, -pp / 2.0, a.2, pp / 2.0) };
        if st.shape == "cone" {
            a.0 = mn(a.0, 0.0);
            a.2 = mx(a.2, st.cone_len);
        }
    }
    let plate = if rot.is_some() { None } else { o.stock.as_ref() };
    if let Some(s) = plate {
        if s.w > 0.0 && s.h > 0.0 {
            let (sx, sy) = (s.x.unwrap_or(0.0), s.y.unwrap_or(0.0));
            let (sx1, sy1) = (sx + s.w, sy + s.h);
            if s.w * s.h <= 4.0 * (a.2 - a.0) * (a.3 - a.1) {
                a = (mn(sx, x0), mn(sy, y0), mx(sx1, x1), mx(sy1, y1));
            } else {
                let c = (mx(a.0, mn(sx, x0)), mx(a.1, mn(sy, y0)), mn(a.2, mx(sx1, x1)), mn(a.3, mx(sy1, y1)));
                if c.2 > c.0 && c.3 > c.1 {
                    a = c;
                }
            }
        }
    }
    // Konstruktor
    let (w, hh) = (a.2 - a.0, a.3 - a.1);
    let r_min = if kind == Kind::Mill { tools.iter().map(|x| mx(0.05, or(x.as_ref().and_then(|t| t.diameter), 3.0) / 2.0)).fold(f64::INFINITY, mn) } else { 0.1 };
    let mut c = mx(mn(0.08, mx(0.03, r_min / 4.0)), ((w * hh) / MAX_CELLS).sqrt());
    c = mx(mx(c, w / MAX_SIDE), hh / MAX_SIDE);
    if rot.is_some() {
        c = hh / mx(8.0, js_round(hh / c));
    }
    let nx = mx(2.0, (w / c).ceil()) as usize;
    let ny = mx(2.0, if rot.is_some() { js_round(hh / c) } else { (hh / c).ceil() }) as usize;
    // Fräsen um die Achse: tiefer als bis zur Achse geht nicht
    let t = match rot {
        Some(st) if kind == Kind::Mill => corner_radius(st),
        _ => mx(0.2, mn(160.0, o.thickness)),
    };
    Some(Grid { nx, ny, x0: a.0, y0: a.1, cell: c, t, cut_dose: 0.5 * mx(0.2, o.thickness) })
}

/// Raster fürs Fenster, ohne das Programm zu kopieren: dieselben Rohdaten wie session_open. Antwort: Raster und Abschnitt
/// (Fräser) je Zeile; None = nichts zu fräsen
#[allow(dead_code)] // nur im Fenster (WebAssembly)
pub fn grid_of(body: &[u8]) -> Result<Option<(Grid, Vec<i32>)>, String> {
    let hl = u32::from_le_bytes(body.get(..4).ok_or("short body")?.try_into().map_err(|_| "short body")?) as usize;
    let head: Head = serde_json::from_slice(body.get(4..4 + hl).ok_or("short body")?).map_err(|e| e.to_string())?;
    let n = head.n;
    let (raster, face) = head.rotary.as_ref().map_or((false, false), |r| (r.raster, r.face));
    let first = 9 + usize::from(head.has_plain);
    let lists = first + if raster { 6 } else { 0 } + usize::from(face);
    let text = head.lines_bytes.unwrap_or(0);
    let (at, size) = (4 + hl, n.checked_mul(lists * 4).ok_or("too big")?);
    if body.len() != at + size + text {
        return Err(format!("expected {} bytes, got {}", at + size + text, body.len()));
    }
    let f = |list: usize, m: usize| -> f32 {
        let k = at + (list * n + m) * 4;
        f32::from_le_bytes([body[k], body[k + 1], body[k + 2], body[k + 3]])
    };
    let sect = match head.lines_bytes {
        Some(_) => tool_sections(std::str::from_utf8(&body[at + size..]).map_err(|e| e.to_string())?.split('\n')),
        None => tool_sections(head.lines.iter().map(|l| l.as_str())),
    };
    let one = [None];
    let tools: &[Option<ToolGeom>] = if head.o.tools.is_empty() { &one } else { &head.o.tools };
    let base = if raster { first } else { 0 };
    let mv = |m: usize| -> [f32; 6] {
        let q = [0, 1, 2, 3, 4, 5].map(|k| f(base + k, m));
        match &head.rotary {
            Some(r) if !raster => unroll(q, r.r, r.along.as_deref() == Some("y")),
            _ => q,
        }
    };
    let tool = |m: usize| (sect.get(f(7, m) as usize).copied().unwrap_or(0) as usize).min(tools.len() - 1);
    let g = grid_for(n, &head.o, tools, head.rotary.as_ref().map(|r| &r.stock), mv, |m| f(6, m) as u8 == MOVE_CUT, tool);
    Ok(g.map(|g| (g, sect)))
}

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Mill,
    Laser,
    Plasma,
}

pub struct Live {
    p: std::sync::Arc<Prog>,
    g: Moves,
    kind: Kind,
    pub nx: usize,
    pub ny: usize,
    pub x0: f64,
    pub y0: f64,
    pub cell: f64,
    pub t: f64,
    pub cut_dose: f64,
    pub h: Vec<f32>,
    pub warnings: Vec<(f64, &'static str)>,
    warned: std::collections::HashSet<(u64, &'static str)>,
    tools: Vec<Option<ToolGeom>>,
    sect: Vec<i32>,
    spot: f64,
    pow: Option<Vec<f32>>,
    pub touched: Option<Vec<i32>>,
    /// Laser: Dosis, die die Zelle im laufenden Strich schon bekam (der stärkste Teil zählt, nicht jeder)
    added: Option<Vec<f32>>,
    /// Laser: Strich je Bewegung (erste Bewegung des Strichs), siehe strokes()
    stroke: Vec<i32>,
    kernels: HashMap<usize, Kernel>,
    discs: HashMap<i64, Kernel>,
    holders: HashMap<usize, Holder>,
    cyl: bool,
    /// siehe set_fine()
    fine: bool,
    face_of: Option<Vec<i16>>,
    face_rows: Vec<(f64, f64)>,
    j_lo: f64,
    j_hi: f64,
    cone: Option<RotaryStock>,
    at: (usize, f64),
    /// geänderte Kacheln (64 × 64 Zellen) seit dem letzten Abholen – fürs Fenster (Simulation aus Rust)
    chunk_mark: Vec<bool>,
    chunk_list: Vec<usize>,
    /// Zwischenstände (Simulation aus Rust): am Anfang einer Bewegung das ganze Raster und die „berührt“-Liste, genau.
    /// Ein Schritt zurück fängt beim letzten davor an statt am Anfang – das Ergebnis ist dasselbe, nur schneller
    snaps: Vec<Snap>,
    /// Rechenzeit seit dem letzten Zwischenstand und Abstand zwischen zwei Zwischenständen
    since_snap: std::time::Duration,
    snap_every: std::time::Duration,
}

fn before(a: (usize, f64), b: (usize, f64)) -> bool {
    a.0 < b.0 || (a.0 == b.0 && a.1 < b.1 - 1e-9)
}

impl Live {
    /// LiveCarve.create: None = nichts zu fräsen
    pub fn create(p: std::sync::Arc<Prog>, o: &Opts) -> Option<Live> {
        let kind = kind_of(o);
        let sect = tool_sections(p.lines.iter());
        let tools: Vec<Option<ToolGeom>> = if o.tools.is_empty() { vec![None] } else { o.tools.clone() };
        let tool_idx = |m: usize| -> usize {
            let s = sect.get(p.line[m] as usize).copied().unwrap_or(0) as usize;
            s.min(tools.len() - 1)
        };
        let spot = spot_of(kind, o);
        let g = raster_moves(&p);
        let grid = grid_for(p.n, o, &tools, p.rotary.as_ref().map(|r| &r.stock), |m| [g.x0[m], g.y0[m], g.z0[m], g.x1[m], g.y1[m], g.z1[m]], |m| p.kind[m] == MOVE_CUT, tool_idx)?;
        let Grid { nx, ny, x0, y0, cell: c, t, cut_dose } = grid;
        let rot = p.rotary.as_ref();
        let face_of = rot.and_then(|r| r.face.clone());
        let face_rows: Vec<(f64, f64)> = match (rot, &face_of) {
            (Some(r), Some(_)) => faces(&r.stock).iter().map(|f| ((f.start / c).floor(), (f.end / c).ceil())).collect(),
            _ => vec![],
        };
        let cone = rot.filter(|r| r.stock.shape == "cone").map(|r| r.stock.clone());
        let pow = if kind == Kind::Laser { Some(line_power(p.lines.iter(), o.s_max.unwrap_or(1000.0))) } else { None };
        let stroke = if kind == Kind::Laser { strokes(&p, &g) } else { vec![] };
        let cyl = p.rotary.is_some();
        Some(Live {
            p,
            g,
            kind,
            nx,
            ny,
            x0,
            y0,
            cell: c,
            t,
            cut_dose,
            h: vec![0.0; nx * ny],
            warnings: vec![],
            warned: Default::default(),
            tools,
            sect,
            spot,
            pow,
            touched: if kind == Kind::Mill { None } else { Some(vec![-1; nx * ny]) },
            added: if kind == Kind::Laser { Some(vec![0.0; nx * ny]) } else { None },
            stroke,
            kernels: HashMap::new(),
            discs: HashMap::new(),
            holders: HashMap::new(),
            cyl,
            fine: false,
            face_of,
            face_rows,
            j_lo: 0.0,
            j_hi: f64::INFINITY,
            cone,
            at: (0, 0.0),
            chunk_mark: vec![false; nx.div_ceil(64) * ny.div_ceil(64)],
            chunk_list: vec![],
            snaps: vec![],
            since_snap: std::time::Duration::ZERO,
            snap_every: SNAP_EVERY,
        })
    }

    fn tool_idx(&self, m: usize) -> usize {
        let p = &self.p;
        if p.n == 0 {
            return 0;
        }
        let line = p.line[m.min(p.n - 1)] as usize;
        (self.sect.get(line).copied().unwrap_or(0) as usize).min(self.tools.len() - 1)
    }

    /// Form und Radius aller Fräser – für genaue Kanten im nativen Programm (native/src/cutedge.rs)
    #[allow(dead_code)]
    pub(crate) fn cutters(&self) -> Vec<(Profile, f64)> {
        let one = |t: Option<&ToolGeom>| {
            let f = prof(t);
            // T-Nut-Fräser: so breit wie sein Hals
            let r = match f {
                Profile::Flat { r } => r,
                _ => mx(0.05, t.and_then(|t| t.diameter).unwrap_or(3.0) / 2.0),
            };
            (f, r)
        };
        let mut list: Vec<(Profile, f64)> = self.tools.iter().map(|t| one(t.as_ref())).collect();
        // dahinter noch einmal für die senkrechten Wege: dort zählt der Kopf (siehe cutter_of)
        if self.tools.iter().flatten().any(|t| t.head().is_some()) {
            list.extend(self.tools.iter().map(|t| one(t.as_ref().and_then(ToolGeom::head).as_ref().or(t.as_ref()))));
        }
        list
    }
    /// senkrechte Bewegung mit einem T-Nut-Fräser: der Kopf macht ein rundes Loch, so breit wie er ist
    fn by_head(&self, m: usize, ti: usize) -> Option<ToolGeom> {
        let g = &self.g;
        let head = self.tools[ti].as_ref()?.head()?;
        ((g.x0[m] - g.x1[m]).abs() < 1e-6 && (g.y0[m] - g.y1[m]).abs() < 1e-6).then_some(head)
    }
    /// Fräser der Bewegung m
    #[allow(dead_code)]
    pub fn cutter_of(&self, m: usize) -> usize {
        let ti = self.tool_idx(m);
        if m < self.p.n && self.by_head(m, ti).is_some() {
            ti + self.tools.len()
        } else {
            ti
        }
    }
    /// schräges Eintauchen mit geradem Schaftfräser in feinen Schritten (sonst wird die Schräge eine Treppe). Nur fürs
    /// Bild im nativen Programm; ohne diesen Schalter bleibt alles Punkt für Punkt wie simCarve.ts
    #[allow(dead_code)]
    pub fn set_fine(&mut self, on: bool) {
        self.fine = on;
    }

    /// vorwärts bis Bewegung i zum Anteil u (i = n: alles)
    pub fn run_to(&mut self, i: usize, u: f64) {
        let n = self.p.n;
        let target = (i.min(n), if i >= n { 0.0 } else { mx(0.0, mn(1.0, u)) });
        while before(self.at, target) {
            let m = self.at.0;
            if m >= n {
                break;
            }
            let ub = if m == target.0 { target.1 } else { 1.0 };
            let g = &self.g;
            // erst genau machen, dann abziehen – wie das Fenster (Math.hypot über die gelesenen Werte); sonst ist die Länge in
            // der letzten Stelle anders und lange Bahnen werden an anderen Stellen geteilt
            let len = hypot3(g.x1[m] as f64 - g.x0[m] as f64, g.y1[m] as f64 - g.y0[m] as f64, g.z1[m] as f64 - g.z0[m] as f64);
            let piece = if len > 1e-9 { (300.0 * mx(self.cell, 0.05)) / len } else { 1.0 };
            let ue = mn(ub, self.at.1 + piece);
            self.carve_span(m, self.at.1, ue);
            self.at = if ue >= 1.0 - 1e-9 { (m + 1, 0.0) } else { (m, ue) };
        }
    }

    fn carve_span(&mut self, m: usize, ua: f64, ub: f64) -> bool {
        if self.kind != Kind::Mill {
            return self.burn_span(m, ua, ub);
        }
        let g = &self.g;
        let (ax, ay, az) = (g.x0[m] as f64, g.y0[m] as f64, g.z0[m] as f64);
        let (dx, dy, dz) = (g.x1[m] as f64 - ax, g.y1[m] as f64 - ay, g.z1[m] as f64 - az);
        let (za, zb) = (az + dz * ua, az + dz * ub);
        if mn(za, zb) >= (if self.cone.is_some() { 50.0 } else { 0.0 }) || ub <= ua {
            return false;
        }
        let ti = self.tool_idx(m);
        let c = self.cell;
        let head = self.by_head(m, ti);
        let ki = if head.is_some() { ti + self.tools.len() } else { ti };
        if !self.kernels.contains_key(&ki) {
            let tl = head.as_ref().or(self.tools[ti].as_ref());
            let k = if self.cone.is_some() { kernel(tl, c) } else { exact_kernel(tl, c) };
            self.kernels.insert(ki, k);
        }
        let f = prof(head.as_ref().or(self.tools[ti].as_ref()));
        // T-Nut-Fräser: abgetragen wird oben nur die Breite des Halses
        let kr = match f {
            Profile::Flat { r } => mn(r, self.kernels[&ki].r),
            _ => self.kernels[&ki].r,
        };
        let zmin = mn(za, zb);
        let mut reach = kr;
        if f.at(kr) > -zmin {
            let (mut lo, mut hi) = (0.0, kr);
            for _ in 0..20 {
                let mid = (lo + hi) / 2.0;
                if f.at(mid) <= -zmin {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            reach = lo + c;
        }
        let len = hypot3(dx, dy, dz) * (ub - ua);
        let step = mx(c * 0.7, mn(reach / 4.0, c * 3.0));
        let mut n = mx(1.0, (len / step).ceil());
        if self.fine && matches!(f, Profile::Flat { .. }) {
            n = mx(n, mn(((zb - za).abs() / 0.02).ceil(), (len / (c * 0.25)).ceil()));
        }
        let hd = *self.holders.entry(ti).or_insert_with(|| holder_for(self.tools[ti].as_ref()));
        let mk = self.p.kind[m];
        if let Some(fo) = &self.face_of {
            let fk = fo[m];
            // −1 = Drehung ohne Schnitt, −2 = Schnitt um die Ecken: der hört an keiner Kante auf
            if fk == -1 {
                return false;
            }
            let (a, b) = if fk < 0 { (f64::NEG_INFINITY, f64::INFINITY) } else { self.face_rows[fk as usize] };
            self.j_lo = a;
            self.j_hi = b;
        }
        let (mut removed, mut shank, mut holder) = (0.0f64, false, false);
        let mut s = 0.0;
        while s <= n {
            let u = ua + ((ub - ua) * s) / n;
            let z = az + dz * u;
            let (x, y) = (ax + dx * u, ay + dy * u);
            s += 1.0;
            let lim = match &self.cone {
                Some(cn) => (cn.d1 - cn.d0).abs() / 2.0 / cn.cone_len * kr,
                None => 0.0,
            };
            if z >= lim {
                continue;
            }
            removed = mx(removed, self.stamp(ki, &f, x, y, z, reach));
            if !shank && z + hd.flute_len < -TOUCH && hd.shank_r > reach && self.touches(hd.shank_r, x, y, z + hd.flute_len) {
                shank = true;
            }
            if !holder && z + hd.stickout < -TOUCH && self.touches(hd.holder_r, x, y, z + hd.stickout) {
                holder = true;
            }
        }
        let line = self.p.line[m] as f64;
        // Schleppmesser: dort steht die Spindel mit Absicht (Issue #36); ein Eilgang im Material bleibt ein Fehler
        let knife = || self.tools[ti].as_ref().is_some_and(|t| t.kind.as_deref() == Some("dragknife"));
        if removed > TOUCH && mk != MOVE_CUT && (mk == MOVE_RAPID || !knife()) {
            self.warn(line, if mk == MOVE_RAPID { "rapid" } else { "spindleOff" });
        }
        if shank {
            self.warn(line, "shank");
        }
        if holder {
            self.warn(line, "holder");
        }
        removed > 0.0
    }

    fn stamp(&mut self, ti: usize, f: &Profile, x: f64, y: f64, z: f64, reach: f64) -> f64 {
        let (nx, ny, x0, y0, c) = (self.nx as i64, self.ny as i64, self.x0, self.y0, self.cell);
        let ci = ((x - x0) / c).floor() as i64;
        let cj0f = ((y - y0) / c).floor();
        let cj0 = cj0f as i64;
        let r = (reach / c).ceil() as i64 + 1;
        let wrap = self.cyl;
        let cj = if wrap { ((cj0 % ny) + ny) % ny } else { cj0 };
        if ci + r < 0 || ci - r >= nx || (!wrap && (cj + r < 0 || cj - r >= ny)) {
            return 0.0;
        }
        let k = &self.kernels[&ti];
        let floor = -self.t - 1.0;
        let mut most = 0.0;
        if let Some(cone) = &self.cone {
            let rr = cone_radius(cone, x);
            let k_y = (perimeter(cone) / (2.0 * PI)) / rr;
            let inside = x > 0.0 && x < cone.cone_len;
            let slope = if inside { (cone.d1 - cone.d0) / 2.0 / cone.cone_len } else { 0.0 };
            for q in 0..k.di.len() {
                if k.dist[q] as f64 > reach {
                    break;
                }
                let i = ci + k.di[q] as i64;
                if i < 0 || i >= nx {
                    continue;
                }
                let v = mx(floor, z + k.dz[q] as f64 - slope * k.di[q] as f64 * c);
                let ja = ((k.dj[q] as f64 - 0.5) * k_y).ceil() as i64;
                let jb = ((k.dj[q] as f64 + 0.5) * k_y).ceil() as i64 - 1;
                let mut jj = ja;
                while jj <= jb {
                    let j = ((cj + jj) % ny + ny) % ny;
                    let id = (j * nx + i) as usize;
                    let d = self.h[id] as f64 - v;
                    if d > 0.0 {
                        self.h[id] = v as f32;
                        if d > most {
                            most = d;
                        }
                    }
                    jj += 1;
                }
            }
            if most > 0.0 {
                self.mark_dirty(ci, cj, (r as f64 * k_y).ceil() as i64);
            }
            return most;
        }
        let fx = (x - x0) / c - ((x - x0) / c).floor() - 0.5;
        let fy = (y - y0) / c - cj0f - 0.5;
        let limit = reach + c;
        for q in 0..k.di.len() {
            if k.dist[q] as f64 > limit {
                break;
            }
            let i = ci + k.di[q] as i64;
            let mut j = cj + k.dj[q] as i64;
            if wrap {
                j = if j < 0 { j + ny } else if j >= ny { j - ny } else { j };
            }
            if i < 0 || j < 0 || i >= nx || j >= ny {
                continue;
            }
            if (j as f64) < self.j_lo || (j as f64) >= self.j_hi {
                continue;
            }
            let (ex, ey) = (k.di[q] as f64 - fx, k.dj[q] as f64 - fy);
            let r2 = (ex * ex + ey * ey).sqrt() * c;
            if r2 > reach {
                continue;
            }
            let v = mx(floor, z + f.at(r2));
            let id = (j * nx + i) as usize;
            let d = self.h[id] as f64 - v;
            if d > 0.0 {
                self.h[id] = v as f32;
                if d > most {
                    most = d;
                }
            }
        }
        if most > 0.0 {
            self.mark_dirty(ci, cj, r);
        }
        most
    }

    /// markDirty: Bereich um (ci, cj) mit Radius r (rundherum über die Naht: ganze Höhe) – als Kacheln merken
    fn mark_dirty(&mut self, ci: i64, cj: i64, r: i64) {
        let (nx, ny) = (self.nx as i64, self.ny as i64);
        let (i0, i1) = ((ci - r).max(0), (ci + r + 1).min(nx));
        let (mut j0, mut j1) = ((cj - r).max(0), (cj + r + 1).min(ny));
        if self.cyl && (cj - r < 0 || cj + r >= ny) {
            j0 = 0;
            j1 = ny;
        }
        if i1 <= i0 || j1 <= j0 {
            return;
        }
        let ncx = self.nx.div_ceil(64);
        for b in (j0 >> 6)..=((j1 - 1) >> 6) {
            for a in (i0 >> 6)..=((i1 - 1) >> 6) {
                let k = b as usize * ncx + a as usize;
                if !self.chunk_mark[k] {
                    self.chunk_mark[k] = true;
                    self.chunk_list.push(k);
                }
            }
        }
    }

    /// alle Kacheln als geändert merken (Neuanfang)
    fn mark_all(&mut self) {
        self.chunk_list.clear();
        for (k, m) in self.chunk_mark.iter_mut().enumerate() {
            *m = true;
            self.chunk_list.push(k);
        }
    }

    fn burn_span(&mut self, m: usize, ua: f64, ub: f64) -> bool {
        let p = std::sync::Arc::clone(&self.p);
        if p.kind[m] != MOVE_CUT || ub <= ua {
            return false;
        }
        let g = &self.g;
        let (ax, ay) = (g.x0[m] as f64, g.y0[m] as f64);
        let (dx, dy) = (g.x1[m] as f64 - ax, g.y1[m] as f64 - ay);
        let dzz = g.z1[m] as f64 - g.z0[m] as f64;
        let c = self.cell;
        let plasma = self.kind == Kind::Plasma;
        let mut dose = PLASMA_CUT;
        if !plasma {
            let len3 = hypot3(dx, dy, dzz);
            let d = p.dur_plain.as_ref().unwrap_or(&p.dur)[m] as f64;
            let feed = if d > 1e-9 { mx(10.0, (len3 / d) * 60.0) } else { 1000.0 };
            let pw = self.pow.as_ref().map_or(1.0, |pw| pw.get(p.line[m] as usize).map_or(f64::NAN, |v| *v as f64));
            dose = pw * (1000.0 / feed);
            if len3 < 1e-6 {
                dose = pw * mx(0.2, d) * 5.0;
            }
            if dose <= 0.0 {
                return false;
            }
        }
        let outer = if plasma { self.spot * 2.0 } else { self.spot };
        let reach = mx(outer, c * 0.55);
        if !plasma && reach > self.spot {
            // Zelle breiter als der Strahl: die Dosis verteilt sich über die ganze Zelle. Sonst bekommt bei großen Platten
            // (Zelle 0,28 mm) eine Zelle von jeder Bildgravur-Zeile darüber (0,1 mm Abstand) die volle Dosis und die Gravur
            // sieht durchgebrannt aus. Feine Raster (Zelle schmaler als der Strahl) bleiben genau wie vorher
            dose *= self.spot / reach;
        }
        let key = -js_round(reach * 1000.0) as i64 - 1;
        self.discs.entry(key).or_insert_with(|| kernel(Some(&endmill(2.0 * mx(0.005, reach - c * 0.5))), c));
        let inner = mx(self.spot, c * 0.55);
        let len = hypot2(dx, dy) * (ub - ua);
        let n = mx(1.0, (len / mx(c * 0.6, mn(reach, c * 2.0))).ceil());
        let (nx, ny, x0, y0, wrap) = (self.nx as i64, self.ny as i64, self.x0, self.y0, self.cyl);
        let k = &self.discs[&key];
        let touched = self.touched.as_mut().unwrap();
        let st = self.stroke.get(m).copied().unwrap_or(m as i32);
        let mut added = self.added.as_mut();
        let mut any = false;
        let mut hits: Vec<(i64, i64)> = Vec::new();
        let mut s = 0.0;
        while s <= n {
            let u = ua + ((ub - ua) * s) / n;
            s += 1.0;
            let ci = ((ax + dx * u - x0) / c).floor() as i64;
            let cj0 = ((ay + dy * u - y0) / c).floor() as i64;
            let cj = if wrap { ((cj0 % ny) + ny) % ny } else { cj0 };
            let mut hit = false;
            for q in 0..k.di.len() {
                let i = ci + k.di[q] as i64;
                let mut j = cj + k.dj[q] as i64;
                if wrap {
                    j = if j < 0 { j + ny } else if j >= ny { j - ny } else { j };
                }
                if i < 0 || j < 0 || i >= nx || j >= ny {
                    continue;
                }
                let id = (j * nx + i) as usize;
                if plasma {
                    let v = if k.dist[q] as f64 <= inner { PLASMA_CUT } else { PLASMA_HEAT };
                    if (self.h[id] as f64) < v {
                        self.h[id] = v as f32;
                        hit = true;
                    }
                } else {
                    // ein Strich (Gravurzeile aus vielen Stücken) gibt jeder Zelle seine Dosis nur einmal: die des stärksten
                    // Stücks darüber. Früher je Stück – eine Zelle unter 3–5 kurzen Bildpunkt-Stücken bekam 3–5-mal Dosis
                    // und sah durchgebrannt aus
                    let ad = added.as_deref_mut();
                    if touched[id] != st {
                        touched[id] = st;
                        if let Some(a) = ad {
                            a[id] = dose as f32;
                        }
                        self.h[id] = mn(DOSE_MAX, self.h[id] as f64 + dose) as f32;
                        hit = true;
                    } else if let Some(a) = ad {
                        if dose > a[id] as f64 {
                            self.h[id] = mn(DOSE_MAX, self.h[id] as f64 + dose - a[id] as f64) as f32;
                            a[id] = dose as f32;
                            hit = true;
                        }
                    }
                }
            }
            if hit {
                any = true;
                hits.push((ci, cj));
            }
        }
        let rr = (reach / c).ceil() as i64 + 1;
        for (ci, cj) in hits {
            self.mark_dirty(ci, cj, rr);
        }
        any
    }

    fn touches(&mut self, r: f64, x: f64, y: f64, z: f64) -> bool {
        let key = js_round(r * 100.0) as i64;
        let c = self.cell;
        self.discs.entry(key).or_insert_with(|| kernel(Some(&endmill(2.0 * r)), c));
        let d = &self.discs[&key];
        let (nx, ny, x0, y0) = (self.nx as i64, self.ny as i64, self.x0, self.y0);
        let ci = ((x - x0) / c).floor() as i64;
        let cj0 = ((y - y0) / c).floor() as i64;
        let cj = if self.cyl { ((cj0 % ny) + ny) % ny } else { cj0 };
        let lim = z + TOUCH;
        for q in 0..d.di.len() {
            let i = ci + d.di[q] as i64;
            let mut j = cj + d.dj[q] as i64;
            if self.cyl {
                j = if j < 0 { j + ny } else if j >= ny { j - ny } else { j };
            }
            if i < 0 || j < 0 || i >= nx || j >= ny {
                continue;
            }
            if (j as f64) < self.j_lo || (j as f64) >= self.j_hi {
                continue;
            }
            if self.h[(j * nx + i) as usize] as f64 > lim {
                return true;
            }
        }
        false
    }

    fn warn(&mut self, line: f64, kind: &'static str) {
        // jede Zeile und Art einmal; als Menge, sonst dauert ein Programm mit hunderttausend Hinweisen ewig
        if !self.warned.insert((line.to_bits(), kind)) {
            return;
        }
        let mut k = self.warnings.len();
        while k > 0 && self.warnings[k - 1].0 > line {
            k -= 1;
        }
        self.warnings.insert(k, (line, kind));
    }
}

// ---------------------------------------------------------------------
// Rohdaten und Zusammenfassung
// ---------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Head {
    pub o: Opts,
    pub n: usize,
    /// die Zeilen des Programms – oder leer, wenn sie als Text hinter den Zahlen kommen (lines_bytes)
    #[serde(default)]
    pub lines: Vec<String>,
    /// so viele Bytes Text (UTF-8, Zeilen getrennt durch \n) stehen am Ende – spart das Fenster eine JSON-Liste aller Zeilen
    #[serde(default)]
    pub lines_bytes: Option<usize>,
    #[serde(default)]
    pub has_plain: bool,
    #[serde(default)]
    pub rotary: Option<RotHead>,
    /// Ziel: Bewegung und Anteil (n = alles)
    pub target: (usize, f64),
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RotHead {
    #[serde(rename = "R")]
    pub r: f64,
    #[serde(default)]
    pub along: Option<String>,
    pub stock: RotaryStock,
    #[serde(default)]
    pub raster: bool,
    #[serde(default)]
    pub face: bool,
}

/// Rohdaten: 4 Byte Länge, Kopf (JSON), dann f32: x0 y0 z0 x1 y1 z1 type line dur [durPlain] [raster x0…z1] [face],
/// dann (mit linesBytes) die Zeilen als Text
pub fn split_body(body: &[u8]) -> Result<(Head, Prog), String> {
    let hl = u32::from_le_bytes(body.get(..4).ok_or("short body")?.try_into().map_err(|_| "short body")?) as usize;
    let head: Head = serde_json::from_slice(body.get(4..4 + hl).ok_or("short body")?).map_err(|e| e.to_string())?;
    let n = head.n;
    let (raster, face) = head.rotary.as_ref().map_or((false, false), |r| (r.raster, r.face));
    let lists = 9 + usize::from(head.has_plain) + if raster { 6 } else { 0 } + usize::from(face);
    let text = head.lines_bytes.unwrap_or(0);
    let need = 4 + hl + n.checked_mul(lists * 4).ok_or("too big")? + text;
    if body.len() != need {
        return Err(format!("expected {need} bytes, got {}", body.len()));
    }
    let mut at = 4 + hl;
    let mut f32s = || {
        let v: Vec<f32> = body[at..at + n * 4].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        at += n * 4;
        v
    };
    let (x0, y0, z0, x1, y1, z1) = (f32s(), f32s(), f32s(), f32s(), f32s(), f32s());
    let kind: Vec<u8> = f32s().into_iter().map(|v| v as u8).collect();
    let line: Vec<u32> = f32s().into_iter().map(|v| v as u32).collect();
    let dur = f32s();
    let dur_plain = if head.has_plain { Some(f32s()) } else { None };
    let rast = if raster { Some([f32s(), f32s(), f32s(), f32s(), f32s(), f32s()]) } else { None };
    let fc = if face { Some(f32s().into_iter().map(|v| v as i16).collect()) } else { None };
    let rotary = head.rotary.as_ref().map(|r| Rot { r: r.r, along_y: r.along.as_deref() == Some("y"), stock: r.stock.clone(), raster: rast, face: fc });
    let lines = match head.lines_bytes {
        Some(k) => std::str::from_utf8(&body[at..at + k]).map_err(|e| e.to_string())?.to_string(),
        None => head.lines.join("\n"),
    };
    let lines = Lines(lines.into());
    let [x0, y0, z0, x1, y1, z1, dur] = [x0, y0, z0, x1, y1, z1, dur].map(Col::new);
    Ok((head, Prog { n, x0, y0, z0, x1, y1, z1, kind: kind.into(), line: line.into(), dur, dur_plain: dur_plain.map(Col::new), lines, rotary }))
}

fn fnv(bytes: impl Iterator<Item = u8>) -> u64 {
    let mut h: u32 = 0x811c9dc5;
    for b in bytes {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    h as u64
}

/// Zusammenfassung wie liveCarveSummary in src/sim/simCarveRust.ts
pub fn run(head: &Head, p: Prog) -> Value {
    let Some(mut live) = Live::create(std::sync::Arc::new(p), &head.o) else { return Value::Null };
    live.run_to(head.target.0, head.target.1);
    json!({
        "nx": live.nx, "ny": live.ny, "x0": live.x0, "y0": live.y0, "cell": live.cell, "T": live.t, "cutDose": live.cut_dose,
        "h": fnv(live.h.iter().flat_map(|v| (v + 0.0).to_bits().to_le_bytes())),
        "touched": live.touched.as_ref().map(|t| fnv(t.iter().flat_map(|v| v.to_le_bytes()))),
        "warnings": live.warnings.iter().map(|(l, k)| json!({ "line": l, "kind": k })).collect::<Vec<_>>(),
        "holders": live.tools.iter().map(|t| holder_json(t.as_ref())).collect::<Vec<_>>(),
    })
}

// ---------------------------------------------------------------------
// Simulation aus Rust: eine laufende Sitzung je Programm (simCarveRust.ts, RustCarve)
// ---------------------------------------------------------------------

/// Eine Sitzung: der Abtrag rechnet in Rust; das Fenster holt nach jedem Schritt die geänderten Zeilen zum Zeichnen
pub struct Session {
    live: Live,
    sent_warnings: usize,
}

static SESSIONS: std::sync::Mutex<Vec<(u32, Session)>> = std::sync::Mutex::new(Vec::new());
static NEXT_SESSION: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
/// höchstens so viele gleichzeitig (jede hält ihr Raster): die ältesten fallen weg
const MAX_SESSIONS: usize = 3;

/// ein Zwischenstand: Bewegung, an deren Anfang er gilt, Raster, „berührt“-Liste (Laser/Plasma)
struct Snap {
    at: usize,
    h: Vec<f32>,
    touched: Option<Vec<i32>>,
    added: Option<Vec<f32>>,
}
/// erster Abstand zwischen zwei Zwischenständen (Rechenzeit); wird verdoppelt, wenn es zu viele werden
const SNAP_EVERY: std::time::Duration = std::time::Duration::from_millis(150);
/// so viel Speicher dürfen die Zwischenstände einer Sitzung höchstens belegen
const SNAP_BYTES: usize = 160 << 20;

impl Live {
    /// höchstens so viele Zwischenstände (Speicher), mindestens 2
    fn max_snaps(&self) -> usize {
        let per = self.h.len() * 4 + self.touched.as_ref().map_or(0, |t| t.len() * 4) + self.added.as_ref().map_or(0, |t| t.len() * 4);
        (SNAP_BYTES / per.max(1)).clamp(2, 32)
    }

    fn snapshot(&mut self) {
        self.snaps.push(Snap { at: self.at.0, h: self.h.clone(), touched: self.touched.clone(), added: self.added.clone() });
        self.since_snap = std::time::Duration::ZERO;
        // zu viele: jeden zweiten wegwerfen, ab jetzt halb so oft (wie im Fenster)
        if self.snaps.len() > self.max_snaps() {
            let old = std::mem::take(&mut self.snaps);
            self.snaps = old.into_iter().enumerate().filter(|(k, _)| k % 2 == 1).map(|(_, s)| s).collect();
            self.snap_every *= 2;
        }
    }

    /// zurück vor `target`: letzter Zwischenstand davor, sonst der Anfang. Alles neu zeichnen
    fn back_to(&mut self, target: (usize, f64)) {
        match self.snaps.iter().rposition(|s| s.at <= target.0) {
            Some(k) => {
                // neuere Zwischenstände liegen hinter dem Ziel und werden wieder neu gerechnet
                self.snaps.truncate(k + 1);
                let s = &self.snaps[k];
                self.h.copy_from_slice(&s.h);
                if let (Some(t), Some(st)) = (self.touched.as_mut(), s.touched.as_ref()) {
                    t.copy_from_slice(st);
                }
                if let (Some(a), Some(sa)) = (self.added.as_mut(), s.added.as_ref()) {
                    a.copy_from_slice(sa);
                }
                self.at = (s.at, 0.0);
                self.since_snap = std::time::Duration::ZERO;
                self.mark_all();
            }
            None => self.reset(),
        }
    }

    /// zurück an den Anfang (rückwärts springen): Raster leer, alles neu zeichnen. Warnungen bleiben (wie im Fenster)
    fn reset(&mut self) {
        self.h.iter_mut().for_each(|v| *v = 0.0);
        if let Some(t) = self.touched.as_mut() {
            t.iter_mut().for_each(|v| *v = -1);
        }
        self.at = (0, 0.0);
        self.snaps.clear();
        self.since_snap = std::time::Duration::ZERO;
        self.mark_all();
    }

    /// vorwärts bis zum Ziel, aber höchstens bis `until`; true = Ziel erreicht
    fn run_until(&mut self, target: (usize, f64), until: clock::Instant) -> bool {
        let n = self.p.n;
        while before(self.at, target) {
            let m = self.at.0;
            if m >= n {
                break;
            }
            let ub = if m == target.0 { target.1 } else { 1.0 };
            let g = &self.g;
            let len = hypot3(g.x1[m] as f64 - g.x0[m] as f64, g.y1[m] as f64 - g.y0[m] as f64, g.z1[m] as f64 - g.z0[m] as f64);
            let piece = if len > 1e-9 { (300.0 * mx(self.cell, 0.05)) / len } else { 1.0 };
            let ue = mn(ub, self.at.1 + piece);
            let t0 = clock::now();
            self.carve_span(m, self.at.1, ue);
            self.since_snap += t0.elapsed();
            self.at = if ue >= 1.0 - 1e-9 { (m + 1, 0.0) } else { (m, ue) };
            // am Anfang einer Bewegung, nach genug Rechenzeit: Zwischenstand merken
            if self.at.1 == 0.0 && self.since_snap >= self.snap_every {
                self.snapshot();
            }
            if clock::now() >= until {
                break;
            }
        }
        !before(self.at, target)
    }
}

/// Sitzung öffnen (Rohdaten wie live_carve_check). Antwort: Kennung und Rastermaße zum Vergleich mit dem Fenster
pub fn session_open(body: &[u8]) -> Result<Value, String> {
    let (head, p) = split_body(body)?;
    let Some(live) = Live::create(std::sync::Arc::new(p), &head.o) else { return Ok(json!({ "id": null })) };
    let info = json!({ "nx": live.nx, "ny": live.ny, "x0": live.x0, "y0": live.y0, "cell": live.cell, "T": live.t, "cutDose": live.cut_dose });
    let id = NEXT_SESSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut all = SESSIONS.lock().map_err(|_| "sessions poisoned")?;
    while all.len() >= MAX_SESSIONS {
        all.remove(0);
    }
    all.push((id, Session { live, sent_warnings: 0 }));
    Ok(json!({ "id": id, "info": info }))
}

/// Raster und Abschnitte fürs Fenster (Befehl live_grid): Kopf (JSON: grid oder null), dann die Abschnitte je Zeile als i32
#[allow(dead_code)] // nur im Fenster (WebAssembly)
pub fn grid_answer(body: &[u8]) -> Result<(Value, Vec<i32>), String> {
    Ok(match grid_of(body)? {
        Some((g, sect)) => (json!({ "grid": { "nx": g.nx, "ny": g.ny, "x0": g.x0, "y0": g.y0, "cell": g.cell, "T": g.t, "cutDose": g.cut_dose } }), sect),
        None => (json!({ "grid": null }), vec![]),
    })
}

pub fn session_close(id: u32) {
    if let Ok(mut all) = SESSIONS.lock() {
        all.retain(|(k, _)| *k != id);
    }
}

/// Einen Schritt rechnen: Ziel (Bewegung i, Anteil u), höchstens ms Millisekunden. Antwort (Rohdaten): 4 Byte Länge,
/// Kopf (JSON: at, busy, chunks, warnings), dann je geänderter Kachel (64 × 64 Zellen) ihre Höhen als f32, Zeile für Zeile
pub fn session_step(id: u32, i: f64, u: f64, ms: f64) -> Result<Vec<u8>, String> {
    let mut all = SESSIONS.lock().map_err(|_| "sessions poisoned")?;
    let Some((_, s)) = all.iter_mut().find(|(k, _)| *k == id) else { return Err("no such session".into()) };
    let live = &mut s.live;
    let n = live.p.n;
    // wie setTarget im Fenster: das Ende einer Bewegung ist der Anfang der nächsten
    let ti = if i.is_finite() { (i.max(0.0) as usize).min(n) } else { n };
    let mut target = (ti, if ti >= n { 0.0 } else { mx(0.0, mn(1.0, u)) });
    if target.0 < n && target.1 >= 1.0 - 1e-9 {
        target = (target.0 + 1, 0.0);
    }
    if before(target, live.at) {
        live.back_to(target);
    }
    let until = clock::now() + std::time::Duration::from_secs_f64(mx(1.0, mn(200.0, ms)) / 1000.0);
    let done = live.run_until(target, until);
    let warnings = if live.warnings.len() != s.sent_warnings {
        s.sent_warnings = live.warnings.len();
        Some(live.warnings.iter().map(|(l, k)| json!({ "line": l, "kind": k })).collect::<Vec<_>>())
    } else {
        None
    };
    // geänderte Kacheln: Kennung wie im Fenster (Zeile × 65536 + Spalte), Daten Kachel für Kachel, Zeile für Zeile
    let ncx = live.nx.div_ceil(64);
    let mut list = std::mem::take(&mut live.chunk_list);
    list.sort_unstable();
    for &k in &list {
        live.chunk_mark[k] = false;
    }
    let keys: Vec<usize> = list.iter().map(|&k| (k / ncx) * 65536 + (k % ncx)).collect();
    let head = json!({ "at": [live.at.0, live.at.1], "busy": !done, "chunks": keys, "warnings": warnings });
    let hb = serde_json::to_vec(&head).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(4 + hb.len() + list.len() * 64 * 64 * 4);
    out.extend_from_slice(&(hb.len() as u32).to_le_bytes());
    out.extend_from_slice(&hb);
    let (nx, ny) = (live.nx, live.ny);
    for &k in &list {
        let (ci, cj) = (k % ncx, k / ncx);
        let (i0, i1) = (ci * 64, ((ci + 1) * 64).min(nx));
        for j in (cj * 64)..((cj + 1) * 64).min(ny) {
            for v in &live.h[j * nx + i0..j * nx + i1] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    Ok(out)
}

/// holderFor als JSON
pub fn holder_json(t: Option<&ToolGeom>) -> Value {
    let h = holder_for(t);
    json!({ "R": h.r, "shankR": h.shank_r, "fluteLen": h.flute_len, "stickout": h.stickout, "holderR": h.holder_r })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn b64(s: &str) -> Vec<u8> {
        let val = |c: u8| match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        } as u32;
        let chars: Vec<u8> = s.bytes().filter(|&c| c != b'=').collect();
        let mut out = vec![];
        for ch in chars.chunks(4) {
            let n = ch.iter().enumerate().fold(0u32, |a, (i, &c)| a | (val(c) << (18 - 6 * i)));
            out.push((n >> 16) as u8);
            if ch.len() > 2 {
                out.push((n >> 8) as u8);
            }
            if ch.len() > 3 {
                out.push(n as u8);
            }
        }
        out
    }
    /// Zahlen auf 1e-9, der Rest genau
    fn same(a: &Value, b: &Value, at: &str) {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{at}: {x} vs {y}");
            }
            (Value::Array(x), Value::Array(y)) => {
                assert_eq!(x.len(), y.len(), "{at}: length {a} vs {b}");
                for (k, (p, q)) in x.iter().zip(y).enumerate() {
                    same(p, q, &format!("{at}[{k}]"));
                }
            }
            (Value::Object(x), Value::Object(y)) => {
                let (mut kx, mut ky): (Vec<_>, Vec<_>) = (x.keys().collect(), y.keys().collect());
                kx.sort();
                ky.sort();
                assert_eq!(kx, ky, "{at}: keys");
                for (k, p) in x {
                    same(p, &y[k], &format!("{at}.{k}"));
                }
            }
            _ => assert_eq!(a, b, "{at}"),
        }
    }

    /// Laser-Gravur aus Zeilen; `pieces` Stücke je Zeile (Bildgravur: ein Stück je Bildpunkt), hin und her
    fn engrave(pieces: usize, big: bool) -> Live {
        // groß: so breit, dass das Raster grob wird wie bei einer Bildgravur über die ganze Platte
        let (lines_n, w, step, feed) = (30usize, if big { 590.0f32 } else { 10.0 }, 0.1f32, 3000.0f32);
        let mut p = Prog { n: 0, x0: Col::default(), y0: Col::default(), z0: Col::default(), x1: Col::default(), y1: Col::default(), z1: Col::default(), kind: Col::default(), line: Col::default(), dur: Col::default(), dur_plain: None, lines: Lines("G1 S500".to_string().into()), rotary: None };
        let push = |p: &mut Prog, a: [f32; 2], b: [f32; 2], kind: u8| {
            Col::make_mut(&mut p.x0).push(a[0]);
            Col::make_mut(&mut p.y0).push(a[1]);
            Col::make_mut(&mut p.z0).push(0.0);
            Col::make_mut(&mut p.x1).push(b[0]);
            Col::make_mut(&mut p.y1).push(b[1]);
            Col::make_mut(&mut p.z1).push(0.0);
            Col::make_mut(&mut p.kind).push(kind);
            Col::make_mut(&mut p.line).push(0);
            Col::make_mut(&mut p.dur).push(((b[0] - a[0]).hypot(b[1] - a[1]) / feed) * 60.0);
            p.n += 1;
        };
        for k in 0..lines_n {
            let y = k as f32 * step;
            let (xa, xb) = if k % 2 == 0 { (0.0, w) } else { (w, 0.0) };
            for q in 0..pieces {
                let (u0, u1) = (q as f32 / pieces as f32, (q + 1) as f32 / pieces as f32);
                push(&mut p, [xa + (xb - xa) * u0, y], [xa + (xb - xa) * u1, y], MOVE_CUT);
            }
            push(&mut p, [xb, y], [xb, y + step], MOVE_RAPID);
        }
        let mut o: Opts = serde_json::from_value(json!({ "kind": "laser", "thickness": 3, "sMax": 1000, "beam": 0.1 })).unwrap();
        if big {
            o.stock = Some(serde_json::from_value(json!({ "w": 600, "h": 400 })).unwrap());
        }
        let mut l = Live::create(std::sync::Arc::new(p), &o).unwrap();
        l.run_to(usize::MAX, 0.0);
        l
    }

    #[test]
    fn engraving_in_pixel_pieces_burns_like_whole_lines() {
        // 50 % Leistung, 3000 mm/min auf 3 mm: wird nicht durchgebrannt – auch nicht, wenn jede Zeile aus 100 Bildpunkt-
        // Stücken besteht (früher bekam eine Zelle von jedem Stück darüber Dosis und sah durchgebrannt aus)
        let whole = engrave(1, false);
        let pixels = engrave(100, false);
        let max = |l: &Live| l.h.iter().fold(0.0f32, |a, &v| a.max(v)) as f64;
        assert!(max(&whole) > 0.0);
        assert!(max(&pixels) < whole.cut_dose, "{} vs {}", max(&pixels), whole.cut_dose);
        assert!((max(&pixels) - max(&whole)).abs() < 1e-6, "{} vs {}", max(&pixels), max(&whole));
    }

    #[test]
    fn engraving_on_a_big_plate_is_not_burnt_through() {
        // große Fläche: Zelle breiter als Strahl und Zeilenabstand 0,1 mm – die Dosis verteilt sich über die Zelle, statt
        // dass jede Zeile darüber die volle Dosis gibt (Andreas' Projekt mit Bildgravur sah durchgebrannt aus)
        let l = engrave(100, true);
        assert!(l.cell > 0.1, "{}", l.cell);
        let max = l.h.iter().fold(0.0f32, |a, &v| a.max(v)) as f64;
        // eine Zeile allein: 50 % bei 3000 mm/min = 0,167. Ohne Verteilen bekamen Zellen zwei Zeilen voll (0,33)
        let one = 0.5 * 1000.0 / 3000.0;
        assert!(max > 0.0 && max < one * 1.3, "{max} vs {one}");
        assert!(max < l.cut_dose * 0.5);
    }

    /// Eingetragener Überstand und echte Mutter ersetzen die Schätzung; ohne sie bleibt alles wie bisher
    #[test]
    fn real_stickout_and_nut_replace_the_guess() {
        let t = |v: Value| serde_json::from_value::<ToolGeom>(v).unwrap();
        let guess = holder_for(Some(&t(json!({ "type": "endmill", "diameter": 6, "shankDia": 6, "fluteLen": 22, "length": 50 }))));
        assert_eq!((guess.stickout, guess.holder_r), (30.0, 9.5));
        let real = holder_for(Some(&t(json!({ "type": "endmill", "diameter": 6, "shankDia": 6, "fluteLen": 22, "length": 50, "stickout": 12, "holderDia": 34 }))));
        assert_eq!((real.stickout, real.holder_r, real.flute_len), (12.0, 17.0, 22.0));
        assert_eq!(holder_for(Some(&t(json!({ "diameter": 6, "shankDia": 6, "fluteLen": 22, "length": 50, "stickout": 0, "holderDia": null })))).stickout, 30.0);
    }

    #[test]
    fn strokes_join_straight_runs_only() {
        let o = engrave(4, false);
        // je Zeile 4 Stücke ein Strich, der Eilgang danach eigener
        assert_eq!(&o.stroke[..10], &[0, 0, 0, 0, 4, 5, 5, 5, 5, 9]);
    }

    #[test]
    fn same_carve_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("simcarve-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 30);
        for c in &cases {
            let body = b64(c["body"].as_str().unwrap());
            let (head, p) = split_body(&body).unwrap();
            // das Raster fürs Fenster (ohne das Programm zu kopieren) und die Abschnitte je Zeile
            let sect = tool_sections(p.lines.iter());
            let g = grid_of(&body).unwrap();
            assert_eq!(g.is_none(), c["want"].is_null(), "{}", c["name"]);
            if let Some((g, s)) = g {
                let w = &c["want"];
                let got = json!({ "nx": g.nx, "ny": g.ny, "x0": g.x0, "y0": g.y0, "cell": g.cell, "T": g.t, "cutDose": g.cut_dose });
                same(&got, &json!({ "nx": w["nx"], "ny": w["ny"], "x0": w["x0"], "y0": w["y0"], "cell": w["cell"], "T": w["T"], "cutDose": w["cutDose"] }), "grid");
                assert_eq!(s, sect);
            }
            same(&run(&head, p), &c["want"], &format!("{}", c["name"]));
        }
        let lines: Vec<String> = ["S100", "G1 X1", "s 50 (S9)", "S.5", "S12.", "M3 S", "S-5 S7", "(S3) ; S4", "S1e3", "x", "S 2000 F10"].iter().map(|s| s.to_string()).collect();
        assert_eq!(line_power(lines.iter().map(|l| l.as_str()), 1000.0), vec![0.1, 0.1, 0.05, 0.0005, 0.012, 0.012, 0.007, 0.007, 0.001, 0.001, 1.0]);
        println!("{} live carves the same as simCarve.ts", cases.len());
    }

    /// Simulation aus Rust: in kleinen Schritten (mit Zwischenzielen und einem Sprung zurück) kommt dasselbe Raster
    /// heraus wie am Stück, und die geänderten Zeilen reichen, um die Kopie im Fenster aktuell zu halten
    #[test]
    fn going_back_starts_at_a_snapshot_and_gives_the_same_raster() {
        // Rückschritte wie bei der Live-Anzeige eines Jobs: oft ein kleines Stück zurück. Mit Zwischenständen fängt Rust
        // dort an statt am Anfang – und das Raster am Ende ist genau das vom Lauf am Stück
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("simcarve-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        let mut checked = 0;
        for c in cases.iter().filter(|c| c["name"].as_str().is_some_and(|n| n.ends_with("/0") && !n.contains("→ 0/"))) {
            let body = b64(c["body"].as_str().unwrap());
            let (head, p) = split_body(&body).unwrap();
            let n = p.n;
            if n < 8 {
                continue;
            }
            let p = std::sync::Arc::new(p);
            let Some(mut whole) = Live::create(p.clone(), &head.o) else { continue };
            whole.run_to(n, 0.0);
            let mut live = Live::create(p, &head.o).unwrap();
            live.snap_every = std::time::Duration::ZERO; // nach jeder Bewegung ein Zwischenstand
            let far = clock::now() + std::time::Duration::from_secs(600);
            let mut used = 0;
            let mut k = n / 4;
            while k < n {
                live.run_until((k, 0.0), far);
                // ein Stück zurück, dann weiter
                let back = (k - k / 8 - 1, 0.0);
                live.back_to(back);
                assert!(live.at.0 <= back.0, "{}: behind the target after going back", c["name"]);
                if live.at.0 > 0 {
                    used += 1;
                }
                k += n / 4 + 1;
            }
            live.run_until((n, 0.0), far);
            assert!(live.h == whole.h, "{}: going back with snapshots is not the same as in one go", c["name"]);
            assert_eq!(live.touched, whole.touched, "{}: touched", c["name"]);
            assert!(used > 0, "{}: no snapshot was used", c["name"]);
            assert!(live.snaps.len() <= live.max_snaps());
            checked += 1;
        }
        assert!(checked >= 10, "checked {checked}");
    }

    #[test]
    fn session_steps_give_the_same_raster() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("simcarve-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        let mut checked = 0;
        for c in cases.iter().filter(|c| c["name"].as_str().is_some_and(|n| n.ends_with("/0") && !n.contains("→ 0/"))) {
            let body = b64(c["body"].as_str().unwrap());
            let (head, p) = split_body(&body).unwrap();
            let n = p.n;
            let Some(mut whole) = Live::create(std::sync::Arc::new(p), &head.o) else { continue };
            whole.run_to(n, 0.0);
            let open = session_open(&body).unwrap();
            let id = open["id"].as_u64().unwrap() as u32;
            let (nx, ny) = (open["info"]["nx"].as_u64().unwrap() as usize, open["info"]["ny"].as_u64().unwrap() as usize);
            assert_eq!((nx, ny), (whole.nx, whole.ny));
            let mut copy = vec![0.0f32; nx * ny];
            let mut apply = |bytes: Vec<u8>| -> bool {
                let hl = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
                let h: Value = serde_json::from_slice(&bytes[4..4 + hl]).unwrap();
                let mut at = 4 + hl;
                for key in h["chunks"].as_array().unwrap() {
                    let key = key.as_u64().unwrap() as usize;
                    let (ci, cj) = (key % 65536, key / 65536);
                    for j in (cj * 64)..((cj + 1) * 64).min(ny) {
                        for i in (ci * 64)..((ci + 1) * 64).min(nx) {
                            copy[j * nx + i] = f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
                            at += 4;
                        }
                    }
                }
                assert_eq!(at, bytes.len());
                h["busy"].as_bool().unwrap()
            };
            // Zwischenziele wie beim Abspielen, dann zurück an den Anfang der Hälfte, dann bis zum Ende in 1-ms-Schritten
            for k in 1..=5 {
                let t = (n * k / 6) as f64;
                while apply(session_step(id, t, 0.37, 1.0).unwrap()) {}
            }
            while apply(session_step(id, (n / 3) as f64, 1.0, 1.0).unwrap()) {}
            while apply(session_step(id, n as f64, 0.0, 1.0).unwrap()) {}
            session_close(id);
            // abgespielt ist nicht ganz dasselbe wie am Stück (wie im Fenster) – nach dem Sprung zurück aber schon
            let reopened = session_open(&body).unwrap();
            let id2 = reopened["id"].as_u64().unwrap() as u32;
            let mut copy2 = vec![0.0f32; nx * ny];
            loop {
                let bytes = session_step(id2, n as f64, 0.0, 1.0).unwrap();
                let hl = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
                let h: Value = serde_json::from_slice(&bytes[4..4 + hl]).unwrap();
                let mut at = 4 + hl;
                for key in h["chunks"].as_array().unwrap() {
                    let key = key.as_u64().unwrap() as usize;
                    let (ci, cj) = (key % 65536, key / 65536);
                    for j in (cj * 64)..((cj + 1) * 64).min(ny) {
                        for i in (ci * 64)..((ci + 1) * 64).min(nx) {
                            copy2[j * nx + i] = f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
                            at += 4;
                        }
                    }
                }
                assert_eq!(at, bytes.len());
                if !h["busy"].as_bool().unwrap() {
                    break;
                }
            }
            session_close(id2);
            assert!(copy2 == whole.h, "{}: in steps not the same as in one go", c["name"]);
            checked += 1;
        }
        assert!(checked >= 15, "checked {checked}");
    }
}
