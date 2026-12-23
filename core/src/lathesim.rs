//! DREHEN SIMULIEREN (früher LatheReplay/partMeshes in `src/lathe/latheSim.ts`, dort entfernt 2.12.2026): Materialstand
//! nach jeder Bewegung (mit Zwischenständen, Bohren, Warnung bei Eilfahrt ins Material), das Drehteil als Netze und die Bahnen als
//! Linien (pathLines). Die Rechnung zum Abtragen (Raster, Werkzeugform, sweep) teilt es mit lathe.rs.
//!
//! Nur Anzeige – nichts geht an die Maschine. Das Fenster holt die Netze als WebAssembly-Sitzung (latheView.ts, src-wasm/lib.rs).
//! Fälle: `tests/fixtures/lathesim-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::lathe::{dilate, make_grid, ref_dz, shape_of, sweep, sweep_in, sweep_rings, Grid, Tool, AXIS};
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::PI;

const KEY: usize = 120;

#[derive(Deserialize, Clone, Debug)]
pub struct Move {
    pub z0: f64,
    pub r0: f64,
    pub z1: f64,
    pub r1: f64,
    pub rapid: bool,
    /// Nummer in der Werkzeugliste, −1 = keins
    pub tool: i64,
    pub line: f64,
    /// Gewindeschnitt mit dieser Steigung (0 = keiner)
    #[serde(default)]
    pub pitch: f64,
}
#[derive(Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Stock {
    #[serde(rename = "R")]
    pub r: f64,
    pub front: f64,
    pub stick_out: f64,
    /// Loch im Rohteil: Durchmesser (0 = voll) und Tiefe (0 = geht durch)
    #[serde(default)]
    pub hole_d: f64,
    #[serde(default)]
    pub hole_l: f64,
}

pub struct Replay<'a> {
    pub g: Grid,
    pub s: Vec<f64>,
    pub bore: Vec<f64>,
    pub warnings: Vec<f64>,
    keys: Vec<(Vec<f64>, Vec<f64>)>,
    at: usize,
    cs: Vec<f64>,
    cb: Vec<f64>,
    moves: &'a [Move],
    tools: &'a [Tool],
    stock: Stock,
}

impl<'a> Replay<'a> {
    fn tool(&self, m: &Move) -> Option<&'a Tool> {
        if m.tool < 0 {
            None
        } else {
            self.tools.get(m.tool as usize)
        }
    }
    pub fn new(moves: &'a [Move], tools: &'a [Tool], stock: Stock) -> Self {
        let (mut z_min, mut z_max) = (-stock.stick_out - 10.0, stock.front + 12.0);
        for m in moves {
            z_min = mn(z_min, mx(mx(-stock.stick_out - 60.0, m.z0), m.z1));
            z_max = mx(z_max, mn(mn(stock.front + 60.0, m.z0), m.z1));
        }
        let g = make_grid(z_min, z_max, mx(0.03, (z_max - z_min) / 2600.0));
        let s0: Vec<f64> = (0..g.n).map(|i| if g.z0 + i as f64 * g.h <= stock.front + 1e-6 { stock.r } else { -1e9 }).collect();
        let open = |i: usize| stock.hole_d > 0.0 && (stock.hole_l <= 0.0 || g.z0 + i as f64 * g.h >= -stock.hole_l - 1e-6);
        let b0: Vec<f64> = (0..g.n).map(|i| if open(i) { stock.hole_d / 2.0 } else { 0.0 }).collect();
        let mut r = Replay { g, s: s0.clone(), bore: b0.clone(), warnings: vec![], keys: vec![], at: 0, cs: s0, cb: b0, moves, tools, stock };
        let mut i = 0;
        loop {
            if i % KEY == 0 {
                r.keys.push((r.cs.clone(), r.cb.clone()));
            }
            if i == moves.len() {
                break;
            }
            if i > 1 {
                r.check(&moves[i]);
            }
            let (mut cs, mut cb) = (std::mem::take(&mut r.cs), std::mem::take(&mut r.cb));
            r.apply(&moves[i], 1.0, &mut cs, &mut cb);
            r.cs = cs;
            r.cb = cb;
            i += 1;
        }
        r.at = moves.len();
        r.s = r.cs.clone();
        r.bore = r.cb.clone();
        r
    }
    fn check(&mut self, m: &Move) {
        let Some(t) = self.tool(m) else { return };
        if !m.rapid || self.warnings.len() > 100 {
            return;
        }
        let g = self.g;
        let dz = ref_dz(t);
        let rr = self.stock.r;
        // in der Bohrung gespiegelt (siehe sweep_in in lathe.rs)
        let inner = || self.cs.iter().zip(&self.cb).map(|(s, b)| if *s > 0.0 { AXIS - b } else { -1e9 }).collect::<Vec<f64>>();
        let need = if t.kind == "drill" { None } else { Some(dilate(&if t.inside() { inner() } else { self.cs.clone() }, &g, &shape_of(t))) };
        let len = hypot2(m.z1 - m.z0, m.r1 - m.r0);
        let n = mn(400.0, mx(2.0, (len / 0.25).ceil()));
        let mut k = 0.0;
        while k <= n {
            let z = m.z0 + (m.z1 - m.z0) * k / n;
            let r = (m.r0 + (m.r1 - m.r0) * k / n).abs();
            let i = js_round((z - dz - g.z0) / g.h);
            k += 1.0;
            if i < 0.0 || i >= g.n as f64 {
                continue;
            }
            let i = i as usize;
            let hit = match &need {
                Some(need) if t.inside() => need[i] > AXIS - r + 0.06,
                Some(need) => need[i] > r + 0.06 && r < rr + 0.05,
                None => self.cs[i] > 0.0 && if r < 0.01 { self.cb[i] < t.dia / 2.0 - 0.05 && z < self.stock.front - 0.3 && !self.drilled_to(z) } else { r < rr + t.dia / 2.0 },
            };
            if hit {
                self.warnings.push(m.line);
                return;
            }
        }
    }
    fn drilled_to(&self, z: f64) -> bool {
        let g = self.g;
        let i = mx(0.0, js_round((z + 0.6 - g.z0) / g.h));
        i >= g.n as f64 || self.cb[i as usize] > 0.01 || self.cs[i as usize] < 0.0
    }
    fn apply(&self, m: &Move, f: f64, s: &mut [f64], b: &mut [f64]) {
        let Some(t) = self.tool(m) else { return };
        if m.rapid || f <= 0.0 {
            return;
        }
        let z1 = m.z0 + (m.z1 - m.z0) * f;
        let r1 = m.r0 + (m.r1 - m.r0) * f;
        if t.kind == "drill" {
            let zt = mn(m.z0, z1);
            let rr = t.dia / 2.0;
            let tan = jsmath::tan(59.0 * PI / 180.0);
            if mx(m.r0.abs(), r1.abs()) > 0.5 {
                return;
            }
            let start = mx(0.0, ((zt - self.g.z0) / self.g.h).ceil());
            let mut i = start as usize;
            while i < self.g.n {
                let v = mn(rr, (self.g.z0 + i as f64 * self.g.h - zt) * tan);
                if v > b[i] {
                    b[i] = v;
                }
                i += 1;
            }
            return;
        }
        let dz = ref_dz(t);
        if t.inside() {
            sweep_in(b, &self.g, &shape_of(t), [m.z0 - dz, m.r0, z1 - dz, r1], (m.pitch > 0.0).then_some((m.pitch, m.z1 - dz)));
            return;
        }
        let mut arr = s.to_vec();
        if m.pitch > 0.0 {
            sweep_rings(&mut arr, &self.g, &shape_of(t), [m.z0 - dz, z1 - dz, m.z1 - dz, r1], m.pitch);
        } else {
            sweep(&mut arr, &self.g, &shape_of(t), m.z0 - dz, m.r0, z1 - dz, r1);
        }
        s.copy_from_slice(&arr);
    }
    /// Stand nach Bewegung i (Anteil frac). i < 0: Anfang
    pub fn set_target(&mut self, i: i64, frac: f64) {
        let full = (if i < 0 { 0 } else { i as usize }).min(self.moves.len());
        if self.at > full || full - self.at > KEY {
            let k = (self.keys.len() - 1).min(full / KEY);
            if self.at > full || k * KEY > self.at {
                self.cs = self.keys[k].0.clone();
                self.cb = self.keys[k].1.clone();
                self.at = k * KEY;
            }
        }
        while self.at < full {
            let (mut cs, mut cb) = (std::mem::take(&mut self.cs), std::mem::take(&mut self.cb));
            self.apply(&self.moves[self.at], 1.0, &mut cs, &mut cb);
            self.cs = cs;
            self.cb = cb;
            self.at += 1;
        }
        let m = if i >= 0 { self.moves.get(full) } else { None };
        match m {
            Some(m) if frac > 1e-6 && !m.rapid => {
                let (mut s, mut b) = (self.cs.clone(), self.cb.clone());
                self.apply(m, mn(1.0, frac), &mut s, &mut b);
                self.s = s;
                self.bore = b;
            }
            _ => {
                self.s = self.cs.clone();
                self.bore = self.cb.clone();
            }
        }
    }
}

// ---------------- 3D-Körper ----------------

#[derive(Default)]
struct Builder {
    d: Vec<f64>,
    ix: Vec<u32>,
}
impl Builder {
    fn poly(&mut self, pts: &[[f64; 3]], n: [f64; 3]) {
        let o = (self.d.len() / 8) as u32;
        for q in pts {
            self.d.extend_from_slice(&[q[0], q[1], q[2], n[0], n[1], n[2], 0.0, 0.0]);
        }
        for k in 2..pts.len() as u32 {
            self.ix.extend_from_slice(&[o, o + k - 1, o + k]);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn turn(&mut self, xa: f64, ra: f64, xb: f64, rb: f64, seg: f64, a0: f64, a1: f64) {
        let l = hypot2(xb - xa, rb - ra);
        if l < 1e-9 || (ra < 1e-9 && rb < 1e-9) {
            return;
        }
        let (nx, nr) = (-(rb - ra) / l, (xb - xa) / l);
        let o = (self.d.len() / 8) as u32;
        let mut k = 0.0;
        while k <= seg {
            let a = a0 + (a1 - a0) * k / seg;
            let (c, s) = (jsmath::cos(a), jsmath::sin(a));
            self.d.extend_from_slice(&[xa, ra * c, ra * s, nx, nr * c, nr * s, 0.0, 0.0, xb, rb * c, rb * s, nx, nr * c, nr * s, 0.0, 0.0]);
            if k > 0.0 {
                let q = o + (k as u32 - 1) * 2;
                self.ix.extend_from_slice(&[q, q + 1, q + 2, q + 1, q + 3, q + 2]);
            }
            k += 1.0;
        }
    }
    fn done(self) -> (Vec<f32>, Vec<u32>) {
        (self.d.iter().map(|v| *v as f32).collect(), self.ix)
    }
}

/// Außenform und Bohrung auf wenige Stützstellen bringen (gleiche Stellen für beide)
fn stations(s: &[f64], b: &[f64], g: &Grid, tol: f64) -> Vec<(usize, usize, Vec<usize>)> {
    let mut out = vec![];
    let mut i = 0;
    while i < g.n {
        if !(s[i] > 0.005) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < g.n && s[j + 1] > 0.005 {
            j += 1;
        }
        let mut keep = vec![i, j];
        for arr in [s, b] {
            let mut st = vec![(i, j)];
            while let Some((p, q)) = st.pop() {
                let (mut bi, mut bd) = (None, tol);
                for k in p + 1..q {
                    let e = (arr[k] - (arr[p] + (arr[q] - arr[p]) * (k - p) as f64 / (q - p) as f64)).abs();
                    if e > bd {
                        bd = e;
                        bi = Some(k);
                    }
                }
                if let Some(bi) = bi {
                    if !keep.contains(&bi) {
                        keep.push(bi);
                    }
                    st.push((p, bi));
                    st.push((bi, q));
                }
            }
        }
        keep.sort();
        keep.dedup();
        out.push((i, j, keep));
        i = j + 1;
    }
    out
}

type Tri = (Vec<f32>, Vec<u32>);
/// Drehteil als Netze: unberührtes Rohteil, bearbeitete Flächen, Schnittflächen (cut: ein Viertel fehlt)
pub fn part_meshes(s: &[f64], bore: &[f64], g: &Grid, r_stock: f64, cut: bool, seg: f64) -> (Tri, Tri, Tri) {
    let (mut raw, mut done, mut face) = (Builder::default(), Builder::default(), Builder::default());
    let z = |i: usize| g.z0 + i as f64 * g.h;
    let a0 = if cut { PI } else { 0.0 };
    let a1 = if cut { PI * 2.5 } else { PI * 2.0 };
    let n = if cut { js_round(seg * 0.75) } else { seg };
    for (i0, _, q) in stations(s, bore, g, 0.012) {
        let inn = |i: usize| mx(0.0, mn(bore[i], s[i]));
        let (first, last) = (q[0], q[q.len() - 1]);
        for k in 1..q.len() {
            let (a, b) = (q[k - 1], q[k]);
            let un = s[a] > r_stock - 0.01 && s[b] > r_stock - 0.01;
            (if un { &mut raw } else { &mut done }).turn(z(a), s[a], z(b), s[b], n, a0, a1);
            if inn(a) > 0.005 || inn(b) > 0.005 {
                done.turn(z(b), inn(b), z(a), inn(a), n, a0, a1);
            }
            if cut {
                for ang in [a0, a1] {
                    let (c, t) = (jsmath::cos(ang), jsmath::sin(ang));
                    let pp = |i: usize, rad: f64| [z(i), rad * c, rad * t];
                    face.poly(&[pp(a, inn(a)), pp(b, inn(b)), pp(b, s[b]), pp(a, s[a])], [0.0, -t, c]);
                }
            }
        }
        done.turn(z(last), s[last], z(last), inn(last), n, a0, a1);
        (if i0 == 0 { &mut raw } else { &mut done }).turn(z(first), inn(first), z(first), s[first], n, a0, a1);
    }
    (raw.done(), done.done(), face.done())
}

/// Werkzeug aus „T3“ in Kommentar oder Befehl (allein stehend, 1 bis 4 Ziffern; ab 3 Ziffern zählen die ersten zwei)
#[allow(dead_code)] // nur im Fenster (WebAssembly)
fn tool_word(line: &str) -> Option<u32> {
    let b = line.as_bytes();
    let word = |c: Option<&u8>| c.is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
    for i in 0..b.len() {
        if b[i] != b'T' || (i > 0 && word(b.get(i - 1))) {
            continue;
        }
        let n = b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
        if (1..=4).contains(&n) && !word(b.get(i + 1 + n)) {
            return line[i + 1..i + 1 + if n > 2 { 2 } else { n }].parse().ok();
        }
    }
    None
}

/// Werkzeug (Nummer in der Liste, −1 = keins) je Programmzeile; am Ende das letzte. tools: Nummer und „ist ein Drehstahl“
#[allow(dead_code)] // nur im Fenster (WebAssembly)
pub fn line_tools<'a>(lines: impl Iterator<Item = &'a str>, tools: &[(f64, bool)]) -> Vec<i32> {
    let mut cur = tools.iter().position(|t| t.1).or(if tools.is_empty() { None } else { Some(0) });
    let idx = |c: Option<usize>| c.map_or(-1, |k| k as i32);
    let mut out = vec![];
    for l in lines {
        if let Some(n) = tool_word(l) {
            cur = tools.iter().position(|t| t.0 == n as f64).or(cur);
        }
        out.push(idx(cur));
    }
    out.push(idx(cur));
    out
}

/// Fahrten direkt aus dem Plan: je Bearbeitung die Ziele [z, r, Eilgang]; jede fängt an der sicheren Stelle an
#[allow(dead_code)] // nur im Fenster (WebAssembly)
pub fn plan_moves(runs: &[Vec<(f64, f64, bool)>], z: f64, r: f64) -> Vec<Value> {
    let mut out = vec![];
    for (run, moves) in runs.iter().enumerate() {
        let mut a = (z, r);
        for &(z1, r1, rapid) in moves {
            out.push(json!({ "z0": a.0, "r0": a.1, "z1": z1, "r1": r1, "rapid": rapid, "tool": run, "line": 0 }));
            a = (z1, r1);
        }
    }
    out
}

/// Bahnen als Linien (Eilgang und Vorschub getrennt) in der Ebene der Schneide
pub fn path_lines(moves: &[Move], side: f64) -> (Vec<f64>, Vec<f64>) {
    let (mut feed, mut rapid) = (vec![], vec![]);
    for (i, m) in moves.iter().enumerate() {
        if i < 2 {
            continue;
        }
        (if m.rapid { &mut rapid } else { &mut feed }).extend_from_slice(&[m.z0, side * m.r0, 0.05, m.z1, side * m.r1, 0.05]);
    }
    (feed, rapid)
}

// ---------------- Auftrag und Zusammenfassung ----------------

fn fnv(bytes: impl Iterator<Item = u8>) -> u64 {
    let mut h: u32 = 0x811c9dc5;
    for b in bytes {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    h as u64
}
/// −0 zählt als 0 (JSON überträgt −0 nicht)
fn h64(v: &[f64]) -> u64 {
    fnv(v.iter().flat_map(|x| (x + 0.0).to_bits().to_le_bytes()))
}
fn tri_json(t: &Tri) -> Value {
    json!({ "n": t.0.len(), "data": fnv(t.0.iter().flat_map(|x| (x + 0.0).to_bits().to_le_bytes())), "index": fnv(t.1.iter().flat_map(|x| x.to_le_bytes())) })
}

#[derive(Deserialize)]
pub struct Job {
    pub moves: Vec<Move>,
    pub tools: Vec<Tool>,
    pub stock: Stock,
    /// Stände, die zusätzlich verglichen werden: [Bewegung, Anteil]
    #[serde(default)]
    pub targets: Vec<(i64, f64)>,
    #[serde(default)]
    pub side: Option<f64>,
}

/// Zusammenfassung wie latheSimSummary in src/lathe/latheSimRust.ts
pub fn run(job: &Job) -> Value {
    let mut r = Replay::new(&job.moves, &job.tools, job.stock);
    let state = |r: &Replay, with_mesh: bool| {
        let mut v = json!({ "S": h64(&r.s), "bore": h64(&r.bore) });
        if with_mesh {
            let (a, b, c) = part_meshes(&r.s, &r.bore, &r.g, job.stock.r, false, 72.0);
            let (d, e, f) = part_meshes(&r.s, &r.bore, &r.g, job.stock.r, true, 72.0);
            v["mesh"] = json!([tri_json(&a), tri_json(&b), tri_json(&c), tri_json(&d), tri_json(&e), tri_json(&f)]);
        }
        v
    };
    let end = state(&r, true);
    let mut at = vec![];
    for &(i, f) in &job.targets {
        r.set_target(i, f);
        at.push(state(&r, false));
    }
    let (feed, rapid) = path_lines(&job.moves, job.side.unwrap_or(1.0));
    json!({ "grid": { "z0": r.g.z0, "h": r.g.h, "n": r.g.n }, "warnings": r.warnings, "end": end, "at": at, "feed": h64(&feed), "rapid": h64(&rapid), "lines": [feed.len(), rapid.len()] })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bohrstange: die Bohrung wächst, außen bleibt alles. Gewinde: je Steigung eine Rille
    #[test]
    fn boring_and_threads_remove_material() {
        let tools: Vec<Value> = ["bore", "thread"].iter().map(|k| crate::latheset::new_tool(k).unwrap()).enumerate().map(|(i, mut t)| {
            t["id"] = json!(format!("t{i}"));
            t
        }).collect();
        let tools: Vec<Tool> = crate::latheset::clean_tools(&json!(tools)).iter().map(|t| serde_json::from_value(crate::latheset::tool(t)).unwrap()).collect();
        let mv = |z0: f64, r0: f64, z1: f64, r1: f64, rapid: bool, tool: i64, pitch: f64, line: f64| Move { z0, r0, z1, r1, rapid, tool, line, pitch };
        let moves = [
            mv(5.0, 20.0, 5.0, 7.0, true, 0, 0.0, 1.0),
            mv(5.0, 7.0, 2.0, 7.0, true, 0, 0.0, 2.0),
            mv(2.0, 7.0, -10.0, 7.0, false, 0, 0.0, 3.0),
            mv(-10.0, 7.0, -10.0, 5.5, true, 0, 0.0, 4.0),
            mv(-10.0, 5.5, -20.0, 5.5, true, 0, 0.0, 5.0),
            mv(-20.0, 5.5, -20.0, 7.0, true, 0, 0.0, 6.0), // hier ist das Loch noch Ø 12
            mv(4.0, 14.0, -12.0, 14.0, false, 1, 1.5, 7.0),
        ];
        let stock = Stock { r: 15.0, front: 0.0, stick_out: 30.0, hole_d: 12.0, hole_l: 0.0 };
        let mut r = Replay::new(&moves, &tools, stock);
        assert_eq!(r.warnings, [6.0]);
        let at = |a: &[f64], g: &Grid, z: f64| a[((z - g.z0) / g.h).round() as usize];
        r.set_target(2, 0.5);
        assert!((at(&r.bore, &r.g, -2.0) - 7.0).abs() < 1e-6 && (at(&r.bore, &r.g, -8.0) - 6.0).abs() < 1e-6);
        r.set_target(moves.len() as i64, 0.0);
        assert!((at(&r.bore, &r.g, -9.0) - 7.0).abs() < 1e-6 && (at(&r.bore, &r.g, -20.0) - 6.0).abs() < 1e-6);
        // 9 mm mit Steigung 1,5: sechs Rillen bis auf 14, dazwischen steht der Kamm auf 15
        let span: Vec<f64> = (0..r.g.n).filter(|i| (-10.0..-1.0).contains(&(r.g.z0 + *i as f64 * r.g.h))).map(|i| r.s[i]).collect();
        assert_eq!(span.windows(2).filter(|w| w[0] >= 14.5 && w[1] < 14.5).count(), 6);
        assert!(span.iter().all(|v| (13.99..=15.0).contains(v)) && span.contains(&15.0));
        assert_eq!(at(&r.s, &r.g, -20.0), 15.0);
    }

    #[test]
    fn tool_of_each_line() {
        for (line, want) in [("T3", Some(3)), ("M6 T0303 (x)", Some(3)), ("T123", Some(12)), ("(T12)", Some(12)), ("AT3", None), ("T12345", None), ("T3X", None), ("ÄT3", Some(3)), ("T3_", None), ("T T7", Some(7)), ("TT7", None), ("G1", None)] {
            assert_eq!(tool_word(line), want, "{line}");
        }
        let tools = [(4.0, false), (1.0, true), (3.0, false)];
        assert_eq!(line_tools(["G0", "T3", "G1", "T9", "T4"].into_iter(), &tools), [1, 2, 2, 2, 0, 0]);
        assert_eq!(line_tools(["T1"].into_iter(), &[]), [-1, -1]);
        let m = plan_moves(&[vec![(0.0, 5.0, true), (-3.0, 5.0, false)], vec![(1.0, 2.0, false)]], 4.0, 9.0);
        assert_eq!(m.len(), 3);
        assert_eq!(m[2], json!({ "z0": 4.0, "r0": 9.0, "z1": 1.0, "r1": 2.0, "rapid": false, "tool": 1, "line": 0 }));
    }
    use std::io::Read;

    /// Zahlen auf 1e-9, der Rest genau
    fn same(a: &Value, b: &Value, at: &str) {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{at}: {x} vs {y}");
            }
            (Value::Array(x), Value::Array(y)) => {
                assert_eq!(x.len(), y.len(), "{at}: length");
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

    #[test]
    fn same_lathe_sim_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("lathesim-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 20);
        for c in &cases {
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            same(&run(&job), &c["want"], &format!("{}", c["name"]));
        }
        println!("{} lathe simulations the same as pinned (former latheSim.ts)", cases.len());
    }
}
