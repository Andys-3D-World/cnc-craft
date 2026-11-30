//! PLOTTER – pen plotters and cutting (vinyl) plotters with a drag knife.
//!
//! The window (`src/plotterJob.ts`) sends the shapes as plain paths in mm (with a pen number) plus the plotter settings.
//! Everything else is calculated here:
//!   cleaning (double points, too short paths) · mirroring (heat transfer vinyl) · joining open lines whose ends touch ·
//!   order (pen by pen, inner shapes before the shape around them, short pen-up moves, start at the nearest corner) ·
//!   drag-knife offset (the blade tip trails behind the holder: the holder leads by the offset and swivels around
//!   corners) · overcut on closed shapes · swap X/Y · move to the origin · output as HPGL (.plt) or G-code.
//!
//! There is no TypeScript twin: plotter output exists only in the app (the browser preview says so).
//! NOT tried on a real plotter yet.

use crate::jsmath::{js_num, js_round};
use crate::polyoffset::{point_in_poly, polygon_area};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

type P = [f64; 2];

/// Same number as PLOTTER_JOB_VERSION in plotterJob.ts
pub const JOB_VERSION: u32 = 1;

/// HPGL plotter units per mm (1 unit = 0.025 mm)
const HPGL_PER_MM: f64 = 40.0;
/// Most points in one PD command (some cutters have a small input buffer)
const HPGL_MAX_PD: usize = 64;
/// Ends closer than this (mm) count as touching
const JOIN_TOL: f64 = 0.01;
/// Points closer than this (mm) are the same point
const SAME_PT: f64 = 1e-6;
/// Swivel arcs: at most this many degrees per piece
const ARC_STEP_DEG: f64 = 10.0;

fn one() -> u32 {
    1
}

#[derive(Deserialize, Clone, Debug)]
pub struct PathIn {
    pub pts: Vec<P>,
    pub closed: bool,
    #[serde(default = "one")]
    pub pen: u32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// "cut" (drag knife) or "pen"
    pub kind: String,
    /// "hpgl" or "gcode"
    pub format: String,
    /// mm/s while the pen/knife is down; 0 = the plotter's own setting (HPGL only)
    pub speed: f64,
    /// mm/s for pen-up moves in G-code (0 = G0, the machine's rapid speed)
    #[serde(default)]
    pub travel_speed: f64,
    /// drag knife: distance blade tip ↔ holder axis in mm (0 = none, e.g. when the plotter does it itself)
    pub knife_offset: f64,
    /// closed shapes: cut this far past the start (mm)
    pub overcut: f64,
    /// direction changes above this angle (degrees) get a swivel arc
    pub swivel_angle: f64,
    pub inner_first: bool,
    pub optimize: bool,
    pub join: bool,
    pub mirror: bool,
    pub swap_xy: bool,
    pub to_origin: bool,
    /// cutting plotter with HPGL (roll cutter): HPGL X runs along the foil and Y across it, the zero point is at the front
    /// right. `turn` lays the drawing on the foil as it looks on the screen from the front of the plotter: drawing bottom =
    /// front edge of the foil (HPGL X = drawing y), drawing right edge of the bed = plotter zero (HPGL Y = bed width − x).
    /// With to_origin the drawing then only moves to the front edge (no foil fed out before cutting); left/right stays.
    #[serde(default)]
    pub turn: bool,
    /// G-code: "z" (pen/knife up and down with the Z axis) or "cmd" (own commands, e.g. a servo)
    pub pen_mode: String,
    pub z_up: f64,
    pub z_down: f64,
    /// mm/min for lowering in Z
    pub z_feed: f64,
    pub up_cmd: String,
    pub down_cmd: String,
    /// seconds to wait after pen down and after pen up (G-code, 0 = none)
    pub dwell: f64,
}

/// G-code comments, already translated and made safe by the window (ascii()); `{n}` = pen number
#[derive(Deserialize, Clone, Debug, Default)]
pub struct Texts {
    #[serde(default)]
    pub header: String,
    #[serde(default)]
    pub pen: String,
    #[serde(default)]
    pub end: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Job {
    pub version: u32,
    pub paths: Vec<PathIn>,
    pub settings: Settings,
    /// working area of the plotter in mm (0 = unknown)
    #[serde(default)]
    pub bed: P,
    #[serde(default)]
    pub texts: Texts,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Warn {
    pub key: String,
    pub p: Vec<(String, String)>,
}

fn warn(key: &str, p: &[(&str, String)]) -> Warn {
    Warn { key: key.into(), p: p.iter().map(|(k, v)| (k.to_string(), v.clone())).collect() }
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub paths: usize,
    pub pens: Vec<u32>,
    /// mm with pen/knife down, mm with pen/knife up
    pub down_mm: f64,
    pub up_mm: f64,
    /// size of the output in mm (after swap/origin)
    pub w: f64,
    pub h: f64,
    /// lowest corner of the output (mm)
    pub min_x: f64,
    pub min_y: f64,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    /// pen/knife down, in drawing coordinates (after mirroring, before swap/origin) – with the knife offset applied
    pub down: Vec<Vec<P>>,
    /// pen-up moves (from, to)
    pub up: Vec<[P; 2]>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Output {
    /// the file text; None = nothing to send (see warnings)
    pub text: Option<String>,
    /// "plt" or "gcode"
    pub ext: String,
    pub warnings: Vec<Warn>,
    pub stats: Stats,
    pub preview: Preview,
}

// ---------------------------------------------------------------- small helpers

fn dist(a: P, b: P) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn dir(a: P, b: P) -> P {
    let l = dist(a, b);
    [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
}

/// signed angle (radians) from direction a to direction b, -π..π
fn turn(a: P, b: P) -> f64 {
    let cross = a[0] * b[1] - a[1] * b[0];
    let dot = a[0] * b[0] + a[1] * b[1];
    cross.atan2(dot)
}

fn rot(d: P, a: f64) -> P {
    let (s, c) = a.sin_cos();
    [d[0] * c - d[1] * s, d[0] * s + d[1] * c]
}

fn fin(v: f64, d: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        d
    }
}

/// number with at most 3 decimals for G-code
fn n3(v: f64) -> String {
    js_num(js_round(v * 1000.0) / 1000.0)
}

fn hpgl_int(v: f64) -> i64 {
    js_round(v * HPGL_PER_MM) as i64
}

// ---------------------------------------------------------------- planning

#[derive(Clone, Debug)]
struct Path {
    pts: Vec<P>,
    closed: bool,
    pen: u32,
}

/// Remove double points and the repeated start of closed paths; drop paths that are too short.
fn clean(paths: &[PathIn], pens: bool) -> (Vec<Path>, usize) {
    let mut out = Vec::new();
    let mut skipped = 0;
    for p in paths {
        let mut pts: Vec<P> = Vec::with_capacity(p.pts.len());
        for &q in &p.pts {
            if !q[0].is_finite() || !q[1].is_finite() {
                continue;
            }
            if pts.last().map_or(true, |&l| dist(l, q) > SAME_PT) {
                pts.push(q);
            }
        }
        let mut closed = p.closed;
        if pts.len() > 2 && dist(pts[0], pts[pts.len() - 1]) <= SAME_PT {
            pts.pop();
            closed = true;
        }
        if closed && pts.len() < 3 {
            closed = false;
        }
        if pts.len() < 2 {
            skipped += 1;
            continue;
        }
        out.push(Path { pts, closed, pen: if pens { p.pen.clamp(1, 99) } else { 1 } });
    }
    (out, skipped)
}

fn mirror(paths: &mut [Path]) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in paths.iter() {
        for q in &p.pts {
            lo = lo.min(q[0]);
            hi = hi.max(q[0]);
        }
    }
    if !lo.is_finite() {
        return;
    }
    for p in paths.iter_mut() {
        for q in p.pts.iter_mut() {
            q[0] = lo + hi - q[0];
        }
    }
}

/// Join open paths of the same pen whose ends touch into longer lines (fewer knife lifts, no gaps at the joints).
fn join_open(paths: Vec<Path>) -> Vec<Path> {
    let key = |q: P| ((q[0] / JOIN_TOL).floor() as i64, (q[1] / JOIN_TOL).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, p) in paths.iter().enumerate() {
        if p.closed {
            continue;
        }
        for q in [p.pts[0], p.pts[p.pts.len() - 1]] {
            grid.entry(key(q)).or_default().push(i);
        }
    }
    let mut used = vec![false; paths.len()];
    // an unused open path of this pen with an end at q (not `me`): (index, true = it starts there)
    let find = |q: P, me: usize, pen: u32, used: &[bool]| -> Option<(usize, bool)> {
        let (kx, ky) = key(q);
        let mut best: Option<(usize, bool)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(list) = grid.get(&(kx + dx, ky + dy)) {
                    for &j in list {
                        if j == me || used[j] || paths[j].pen != pen {
                            continue;
                        }
                        let pj = &paths[j].pts;
                        let cand = if dist(pj[0], q) <= JOIN_TOL {
                            Some((j, true))
                        } else if dist(pj[pj.len() - 1], q) <= JOIN_TOL {
                            Some((j, false))
                        } else {
                            None
                        };
                        if let Some(c) = cand {
                            if best.map_or(true, |b| c.0 < b.0) {
                                best = Some(c);
                            }
                        }
                    }
                }
            }
        }
        best
    };
    let mut out = Vec::new();
    for i in 0..paths.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        if paths[i].closed {
            out.push(paths[i].clone());
            continue;
        }
        let pen = paths[i].pen;
        let mut pts = paths[i].pts.clone();
        // grow at the end, then at the start
        for _side in 0..2 {
            while let Some((j, starts)) = find(pts[pts.len() - 1], i, pen, &used) {
                used[j] = true;
                let mut add = paths[j].pts.clone();
                if !starts {
                    add.reverse();
                }
                pts.extend_from_slice(&add[1..]);
            }
            pts.reverse();
        }
        let mut closed = false;
        if pts.len() > 3 && dist(pts[0], pts[pts.len() - 1]) <= JOIN_TOL {
            pts.pop();
            closed = true;
        }
        out.push(Path { pts, closed, pen });
    }
    out
}

/// For every path: the closed paths that lie around it (it must be cut before them).
fn containers(paths: &[Path]) -> Vec<Vec<usize>> {
    let bbox: Vec<[f64; 4]> = paths
        .iter()
        .map(|p| {
            let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
            for q in &p.pts {
                b[0] = b[0].min(q[0]);
                b[1] = b[1].min(q[1]);
                b[2] = b[2].max(q[0]);
                b[3] = b[3].max(q[1]);
            }
            b
        })
        .collect();
    let area: Vec<f64> = paths.iter().map(|p| if p.closed { polygon_area(&p.pts).abs() } else { 0.0 }).collect();
    let mut out = vec![Vec::new(); paths.len()];
    for (i, p) in paths.iter().enumerate() {
        for (j, o) in paths.iter().enumerate() {
            if i == j || !o.closed || o.pen != p.pen {
                continue;
            }
            let (a, b) = (bbox[i], bbox[j]);
            if a[0] < b[0] || a[1] < b[1] || a[2] > b[2] || a[3] > b[3] {
                continue;
            }
            if p.closed && area[i] >= area[j] {
                continue;
            }
            // most points inside (a point exactly on the edge may count either way)
            let inside = p.pts.iter().filter(|q| point_in_poly(q[0], q[1], &o.pts)).count();
            if inside * 2 > p.pts.len() {
                out[i].push(j);
            }
        }
    }
    out
}

/// Order of the paths (pen by pen) and where each one starts. Returns paths ready to draw/cut, start point first.
fn order(paths: Vec<Path>, s: &Settings) -> Vec<Path> {
    let mut pens: Vec<u32> = paths.iter().map(|p| p.pen).collect();
    pens.sort_unstable();
    pens.dedup();
    let around = if s.inner_first { containers(&paths) } else { vec![Vec::new(); paths.len()] };
    // how many paths inside each path are still to do
    let mut waiting = vec![0usize; paths.len()];
    for list in &around {
        for &j in list {
            waiting[j] += 1;
        }
    }
    let mut done = vec![false; paths.len()];
    let mut out = Vec::with_capacity(paths.len());
    let mut at: P = [0.0, 0.0];
    for pen in pens {
        loop {
            // next path: nearest one that is free (or the first free one in drawing order)
            let mut best: Option<(usize, f64, usize, bool)> = None; // index, distance, start vertex, reversed
            for (i, p) in paths.iter().enumerate() {
                if done[i] || p.pen != pen || waiting[i] > 0 {
                    continue;
                }
                if !s.optimize {
                    best = Some((i, 0.0, 0, false));
                    break;
                }
                let (mut d, mut k, mut rev) = (dist(at, p.pts[0]), 0usize, false);
                if p.closed {
                    for (vi, &q) in p.pts.iter().enumerate() {
                        let dq = dist(at, q);
                        if dq < d {
                            d = dq;
                            k = vi;
                        }
                    }
                } else {
                    let de = dist(at, p.pts[p.pts.len() - 1]);
                    if de < d {
                        d = de;
                        rev = true;
                    }
                }
                if best.map_or(true, |b| d < b.1) {
                    best = Some((i, d, k, rev));
                }
            }
            let Some((i, _, k, rev)) = best else {
                // a ring of shapes that all contain each other cannot happen with real areas; take what is left
                if let Some(i) = (0..paths.len()).find(|&i| !done[i] && paths[i].pen == pen) {
                    waiting[i] = 0;
                    continue;
                }
                break;
            };
            done[i] = true;
            for &j in &around[i] {
                waiting[j] = waiting[j].saturating_sub(1);
            }
            let mut p = paths[i].clone();
            if p.closed && k > 0 {
                p.pts.rotate_left(k);
            }
            if rev {
                p.pts.reverse();
            }
            at = if p.closed { p.pts[0] } else { p.pts[p.pts.len() - 1] };
            out.push(p);
        }
    }
    out
}

/// The line the blade tip / pen tip follows: closed paths go back to the start and on by the overcut.
fn tip_line(p: &Path, overcut: f64) -> Vec<P> {
    let mut t = p.pts.clone();
    if !p.closed {
        return t;
    }
    t.push(p.pts[0]);
    let n = p.pts.len();
    let mut left = overcut;
    let mut i = 0;
    while left > 1e-9 && i < n {
        let (a, b) = (p.pts[i], p.pts[(i + 1) % n]);
        let l = dist(a, b);
        if l >= left {
            let f = left / l;
            t.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
            break;
        }
        t.push(b);
        left -= l;
        i += 1;
    }
    t
}

/// Drag knife: the holder axis leads the blade tip by `off` in the cutting direction. At a corner sharper than
/// `swivel` the holder goes round the corner point on an arc, so the blade turns on the spot. `blade` = the blade's
/// direction from the last cut (it keeps it while lifted); it is updated.
fn knife_line(t: &[P], off: f64, swivel: f64, blade: &mut P) -> Vec<P> {
    let mut out = Vec::with_capacity(t.len() * 2);
    let at = |q: P, d: P| [q[0] + off * d[0], q[1] + off * d[1]];
    let arc = |out: &mut Vec<P>, c: P, from: P, to: P| {
        let a = turn(from, to);
        let n = (a.abs().to_degrees() / ARC_STEP_DEG).ceil().max(1.0) as usize;
        for k in 1..=n {
            out.push(at(c, rot(from, a * k as f64 / n as f64)));
        }
    };
    // lowered with the blade still pointing the old way
    let d0 = dir(t[0], t[1]);
    out.push(at(t[0], *blade));
    if turn(*blade, d0).abs() > swivel {
        arc(&mut out, t[0], *blade, d0);
    } else {
        out.push(at(t[0], d0));
    }
    let mut d = d0;
    for k in 1..t.len() {
        out.push(at(t[k], d));
        if k + 1 < t.len() {
            let nd = dir(t[k], t[k + 1]);
            if turn(d, nd).abs() > swivel {
                arc(&mut out, t[k], d, nd);
            } else {
                out.push(at(t[k], nd));
            }
            d = nd;
        }
    }
    *blade = d;
    // the small steps of nearly straight runs can repeat a point
    out.dedup_by(|a, b| dist(*a, *b) <= SAME_PT);
    out
}

// ---------------------------------------------------------------- output

fn check_cmd(cmd: &str) -> Option<Vec<String>> {
    let lines: Vec<String> = cmd.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    if lines.is_empty() {
        return None;
    }
    let ok = lines.iter().all(|l| l.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '.' || c == '-' || c == '+'));
    if ok {
        Some(lines)
    } else {
        Some(Vec::new())
    }
}

/// G-code comment: only plain ASCII, no brackets or line breaks (the window already did this – once more to be sure)
fn comment(s: &str) -> String {
    let c: String = s.chars().map(|c| if c.is_ascii() && !c.is_ascii_control() && c != '(' && c != ')' { c } else { ' ' }).collect();
    format!("({})", c.trim())
}

fn hpgl(lines: &[(u32, Vec<P>)], s: &Settings, pen_plot: bool) -> String {
    let mut o = String::from("IN;");
    let mut cur_pen = 0;
    if s.speed > 0.0 {
        // VS takes cm/s
        let vs = js_round(s.speed / 10.0).max(1.0);
        o += &format!("VS{};", js_num(vs));
    }
    for (pen, pts) in lines {
        if *pen != cur_pen {
            o += &format!("SP{pen};");
            cur_pen = *pen;
        }
        o += &format!("PU{},{};", hpgl_int(pts[0][0]), hpgl_int(pts[0][1]));
        for chunk in pts[1..].chunks(HPGL_MAX_PD) {
            o += "PD";
            let parts: Vec<String> = chunk.iter().map(|q| format!("{},{}", hpgl_int(q[0]), hpgl_int(q[1]))).collect();
            o += &parts.join(",");
            o += ";";
        }
    }
    o += "PU;";
    if pen_plot {
        o += "SP0;";
    }
    o
}

fn gcode(lines: &[(u32, Vec<P>)], s: &Settings, texts: &Texts, up: &[String], down: &[String], pen_plot: bool) -> String {
    let mut o: Vec<String> = Vec::new();
    let feed = s.speed * 60.0;
    let travel = if s.travel_speed > 0.0 { Some(s.travel_speed * 60.0) } else { None };
    let use_z = s.pen_mode != "cmd";
    let dwell = |o: &mut Vec<String>| {
        if s.dwell > 0.0 {
            o.push(format!("G4 P{}", n3(s.dwell)));
        }
    };
    let pen_up = |o: &mut Vec<String>| {
        if use_z {
            o.push(format!("G0 Z{}", n3(s.z_up)));
        } else {
            o.extend(up.iter().cloned());
        }
        dwell(o);
    };
    let pen_down = |o: &mut Vec<String>| {
        if use_z {
            o.push(format!("G1 Z{} F{}", n3(s.z_down), n3(s.z_feed)));
        } else {
            o.extend(down.iter().cloned());
        }
        dwell(o);
    };
    if !texts.header.is_empty() {
        o.push(comment(&texts.header));
    }
    o.push("G21".into());
    o.push("G90".into());
    // nothing may switch on by itself: spindle/laser off (only in Z mode – own commands may use M3/M5 for a servo)
    if use_z {
        o.push("M5".into());
    }
    pen_up(&mut o);
    let mut cur_pen = 0;
    for (pen, pts) in lines {
        if *pen != cur_pen {
            if pen_plot && cur_pen != 0 {
                // one pen holder: stop and let the user change the pen
                o.push("G0 X0 Y0".into());
                if !texts.pen.is_empty() {
                    o.push(comment(&texts.pen.replace("{n}", &pen.to_string())));
                }
                o.push("M0".into());
            }
            cur_pen = *pen;
        }
        let p0 = pts[0];
        match travel {
            Some(f) => o.push(format!("G1 X{} Y{} F{}", n3(p0[0]), n3(p0[1]), n3(f))),
            None => o.push(format!("G0 X{} Y{}", n3(p0[0]), n3(p0[1]))),
        }
        pen_down(&mut o);
        let mut first = true;
        for q in &pts[1..] {
            if first {
                o.push(format!("G1 X{} Y{} F{}", n3(q[0]), n3(q[1]), n3(feed)));
                first = false;
            } else {
                o.push(format!("G1 X{} Y{}", n3(q[0]), n3(q[1])));
            }
        }
        pen_up(&mut o);
    }
    o.push("G0 X0 Y0".into());
    if !texts.end.is_empty() {
        o.push(comment(&texts.end));
    }
    o.push("M2".into());
    o.join("\n") + "\n"
}

// ---------------------------------------------------------------- main

pub fn generate(job: &Job) -> Result<Output, String> {
    if job.version != JOB_VERSION {
        return Err(format!("plotter job version {} (expected {})", job.version, JOB_VERSION));
    }
    let s = &job.settings;
    let cut = s.kind != "pen";
    let hp = s.format != "gcode";
    let mut out = Output { ext: if hp { "plt".into() } else { "gcode".into() }, ..Default::default() };

    // settings that make the output impossible
    let (mut up, mut down) = (Vec::new(), Vec::new());
    if !hp {
        if !(fin(s.speed, 0.0) > 0.0) {
            out.warnings.push(warn("plt.w.noSpeed", &[]));
        }
        if s.pen_mode == "cmd" {
            match (check_cmd(&s.up_cmd), check_cmd(&s.down_cmd)) {
                (Some(u), Some(d)) if !u.is_empty() && !d.is_empty() => {
                    up = u;
                    down = d;
                }
                (None, _) | (_, None) => out.warnings.push(warn("plt.w.cmdEmpty", &[])),
                _ => out.warnings.push(warn("plt.w.cmdChars", &[])),
            }
        } else if !(s.z_up > s.z_down) || !s.z_up.is_finite() || !s.z_down.is_finite() {
            out.warnings.push(warn("plt.w.zOrder", &[]));
        } else if !(fin(s.z_feed, 0.0) > 0.0) {
            out.warnings.push(warn("plt.w.noSpeed", &[]));
        }
    }
    let blocked = !out.warnings.is_empty();

    let (mut paths, skipped) = clean(&job.paths, !cut);
    if skipped > 0 {
        out.warnings.push(warn("plt.w.skipped", &[("n", skipped.to_string())]));
    }
    if paths.is_empty() {
        out.warnings.push(warn("plt.w.noPaths", &[]));
        return Ok(out);
    }
    if s.mirror {
        mirror(&mut paths);
    }
    if s.join {
        paths = join_open(paths);
    }
    let paths = order(paths, s);

    // the lines that are drawn / cut
    let off = if cut { fin(s.knife_offset, 0.0).clamp(0.0, 5.0) } else { 0.0 };
    let over = if cut { fin(s.overcut, 0.0).clamp(0.0, 20.0) } else { 0.0 };
    let swivel = fin(s.swivel_angle, 30.0).clamp(0.0, 180.0).to_radians();
    let mut blade: P = [1.0, 0.0];
    let mut lines: Vec<(u32, Vec<P>)> = Vec::with_capacity(paths.len());
    for p in &paths {
        let t = tip_line(p, over);
        let l = if off > 0.0 { knife_line(&t, off, swivel, &mut blade) } else { t };
        lines.push((p.pen, l));
    }

    // preview (drawing coordinates) and lengths
    let mut at: P = [0.0, 0.0];
    for (_, l) in &lines {
        out.preview.up.push([at, l[0]]);
        out.stats.up_mm += dist(at, l[0]);
        out.stats.down_mm += l.windows(2).map(|w| dist(w[0], w[1])).sum::<f64>();
        at = l[l.len() - 1];
        out.preview.down.push(l.clone());
    }
    out.stats.paths = lines.len();
    let mut pens: Vec<u32> = lines.iter().map(|l| l.0).collect();
    pens.dedup();
    pens.sort_unstable();
    pens.dedup();
    out.stats.pens = pens;

    // machine coordinates: turn (roll cutter), swap, then to the origin
    let turn = cut && hp && s.turn;
    let (bw, bh) = (fin(job.bed[0], 0.0), fin(job.bed[1], 0.0));
    if turn {
        for (_, l) in lines.iter_mut() {
            for q in l.iter_mut() {
                *q = [q[1], bw - q[0]];
            }
        }
    }
    if s.swap_xy {
        for (_, l) in lines.iter_mut() {
            for q in l.iter_mut() {
                *q = [q[1], q[0]];
            }
        }
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for (_, l) in &lines {
        for q in l {
            for a in 0..2 {
                lo[a] = lo[a].min(q[a]);
                hi[a] = hi[a].max(q[a]);
            }
        }
    }
    if s.to_origin {
        // turned: only along the foil (to its front edge); across stays where it is on the screen
        let dy = if turn { 0.0 } else { lo[1] };
        for (_, l) in lines.iter_mut() {
            for q in l.iter_mut() {
                q[0] -= lo[0];
                q[1] -= dy;
            }
        }
        hi = [hi[0] - lo[0], hi[1] - dy];
        lo = [0.0, lo[1] - dy];
    }
    let (sw, sh) = (hi[0] - lo[0], hi[1] - lo[1]);
    (out.stats.w, out.stats.h) = if turn { (sh, sw) } else { (sw, sh) };
    out.stats.min_x = lo[0];
    out.stats.min_y = lo[1];
    if hp && (lo[0] < -0.0125 || lo[1] < -0.0125) {
        out.warnings.push(warn("plt.w.negative", &[]));
    }
    // in drawing directions (turned: X along the foil = drawing height)
    let (dw, dh) = if turn { (hi[1], hi[0]) } else { (hi[0], hi[1]) };
    if (bw > 0.0 && dw > bw + 0.01) || (bh > 0.0 && dh > bh + 0.01) {
        out.warnings.push(warn("plt.w.bed", &[("w", n3(dw)), ("h", n3(dh)), ("bw", n3(bw)), ("bh", n3(bh))]));
    }

    if blocked {
        return Ok(out);
    }
    out.text = Some(if hp { hpgl(&lines, s, !cut) } else { gcode(&lines, s, &job.texts, &up, &down, !cut) });
    Ok(out)
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings {
            kind: "cut".into(),
            format: "hpgl".into(),
            speed: 0.0,
            travel_speed: 0.0,
            knife_offset: 0.0,
            overcut: 0.0,
            swivel_angle: 30.0,
            inner_first: true,
            optimize: true,
            join: true,
            mirror: false,
            swap_xy: false,
            to_origin: false,
            turn: false,
            pen_mode: "z".into(),
            z_up: 5.0,
            z_down: 0.0,
            z_feed: 300.0,
            up_cmd: String::new(),
            down_cmd: String::new(),
            dwell: 0.0,
        }
    }

    fn path(pts: &[P], closed: bool) -> PathIn {
        PathIn { pts: pts.to_vec(), closed, pen: 1 }
    }

    fn square(x: f64, y: f64, a: f64) -> PathIn {
        path(&[[x, y], [x + a, y], [x + a, y + a], [x, y + a]], true)
    }

    fn job(paths: Vec<PathIn>, s: Settings) -> Job {
        Job { version: JOB_VERSION, paths, settings: s, bed: [0.0, 0.0], texts: Texts::default() }
    }

    fn run(paths: Vec<PathIn>, s: Settings) -> Output {
        generate(&job(paths, s)).unwrap()
    }

    #[test]
    fn hpgl_square_exact() {
        let o = run(vec![square(1.0, 2.0, 10.0)], settings());
        // 40 units per mm, start at the corner nearest to 0,0, closed back to the start
        assert_eq!(o.text.unwrap(), "IN;SP1;PU40,80;PD440,80,440,480,40,480,40,80;PU;");
        assert_eq!(o.ext, "plt");
        assert!(o.warnings.is_empty());
        assert_eq!(o.stats.paths, 1);
        assert!((o.stats.down_mm - 40.0).abs() < 1e-9);
    }

    #[test]
    fn hpgl_speed_in_cm_per_s_and_long_lines_split() {
        let mut s = settings();
        s.speed = 150.0;
        let pts: Vec<P> = (0..=100).map(|i| [i as f64, 0.0]).collect();
        let o = run(vec![path(&pts, false)], s);
        let t = o.text.unwrap();
        assert!(t.starts_with("IN;VS15;SP1;PU0,0;PD"));
        // 100 points after the start: 64 + 36
        assert_eq!(t.matches("PD").count(), 2);
        assert!(t.ends_with("PD2600,0,2640,0,2680,0,2720,0,2760,0,2800,0,2840,0,2880,0,2920,0,2960,0,3000,0,3040,0,3080,0,3120,0,3160,0,3200,0,3240,0,3280,0,3320,0,3360,0,3400,0,3440,0,3480,0,3520,0,3560,0,3600,0,3640,0,3680,0,3720,0,3760,0,3800,0,3840,0,3880,0,3920,0,3960,0,4000,0;PU;"));
    }

    #[test]
    fn overcut_goes_past_the_start() {
        let mut s = settings();
        s.overcut = 1.5;
        let o = run(vec![square(0.0, 0.0, 10.0)], s);
        assert_eq!(o.text.unwrap(), "IN;SP1;PU0,0;PD400,0,400,400,0,400,0,0,60,0;PU;");
        // longer than the first side: goes round the corner
        let mut s = settings();
        s.overcut = 12.0;
        let o = run(vec![square(0.0, 0.0, 10.0)], s);
        assert_eq!(o.text.unwrap(), "IN;SP1;PU0,0;PD400,0,400,400,0,400,0,0,400,0,400,80;PU;");
    }

    #[test]
    fn knife_offset_leads_and_swivels_round_corners() {
        let mut s = settings();
        s.knife_offset = 0.5;
        let o = run(vec![square(0.0, 0.0, 10.0)], s);
        let l = &o.preview.down[0];
        // lowered 0.5 mm ahead in the old blade direction (+X), straight on along the first side
        assert_eq!(l[0], [0.5, 0.0]);
        assert_eq!(l[1], [10.5, 0.0]);
        // then a quarter circle around the corner (10,0) to (10,0.5), every point 0.5 mm from the corner
        let corner: Vec<&P> = l.iter().take_while(|q| q[1] < 9.0).skip(1).collect();
        assert!(corner.len() >= 10, "{corner:?}");
        for q in &corner {
            assert!((dist(**q, [10.0, 0.0]) - 0.5).abs() < 1e-9, "{q:?}");
        }
        let last_corner = corner[corner.len() - 1];
        assert!((last_corner[0] - 10.0).abs() < 1e-9 && (last_corner[1] - 0.5).abs() < 1e-9);
        // the blade tip (holder minus offset in its direction) traces the square exactly: check every straight run
        let mut tip_len = 0.0;
        for w in l.windows(2) {
            let (a, b) = (w[0], w[1]);
            let d = dist(a, b);
            if d > 1.0 {
                let u = dir(a, b);
                let (ta, tb) = ([a[0] - 0.5 * u[0], a[1] - 0.5 * u[1]], [b[0] - 0.5 * u[0], b[1] - 0.5 * u[1]]);
                for q in [ta, tb] {
                    let on_edge = q[0].abs() < 1e-9 || (q[0] - 10.0).abs() < 1e-9 || q[1].abs() < 1e-9 || (q[1] - 10.0).abs() < 1e-9;
                    assert!(on_edge, "{q:?}");
                }
                tip_len += d;
            }
        }
        assert!((tip_len - 40.0).abs() < 1e-9, "{tip_len}");
    }

    #[test]
    fn gentle_bends_get_no_swivel() {
        let mut s = settings();
        s.knife_offset = 0.25;
        s.swivel_angle = 30.0;
        // 20° bend: below the threshold
        let a = 20f64.to_radians();
        let o = run(vec![path(&[[0.0, 0.0], [10.0, 0.0], [10.0 + 10.0 * a.cos(), 10.0 * a.sin()]], false)], s);
        assert_eq!(o.preview.down[0].len(), 4);
        // 90° bend: arc of 9 pieces (10° each)
        let mut s = settings();
        s.knife_offset = 0.25;
        let o = run(vec![path(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], false)], s);
        assert_eq!(o.preview.down[0].len(), 2 + 9 + 1);
    }

    #[test]
    fn inner_shapes_are_cut_first() {
        // outer drawn first, inner second, a far square third
        let o = run(vec![square(0.0, 0.0, 50.0), square(20.0, 20.0, 10.0), square(100.0, 0.0, 5.0)], settings());
        let starts: Vec<P> = o.preview.down.iter().map(|l| l[0]).collect();
        assert_eq!(starts[0], [20.0, 20.0]);
        assert_eq!(starts[1], [0.0, 0.0]);
        assert_eq!(starts[2], [100.0, 0.0]);
        // without: the outer one is nearest to the origin and comes first
        let mut s = settings();
        s.inner_first = false;
        let o = run(vec![square(0.0, 0.0, 50.0), square(20.0, 20.0, 10.0)], s);
        assert_eq!(o.preview.down[0][0], [0.0, 0.0]);
    }

    #[test]
    fn letter_with_two_holes_waits_for_both() {
        // an "8": outer contour with two holes; the holes come first, whichever is nearer
        let o = run(vec![square(0.0, 0.0, 30.0), square(5.0, 18.0, 6.0), square(5.0, 4.0, 6.0)], settings());
        let starts: Vec<P> = o.preview.down.iter().map(|l| l[0]).collect();
        assert_eq!(starts, vec![[5.0, 4.0], [5.0, 18.0], [0.0, 30.0]]);
    }

    #[test]
    fn open_lines_with_touching_ends_are_joined() {
        // three pieces of one square, one of them backwards, and a separate line
        let o = run(
            vec![
                path(&[[0.0, 0.0], [10.0, 0.0]], false),
                path(&[[10.0, 10.0], [10.0, 0.0]], false),
                path(&[[10.0, 10.0], [0.0, 10.0], [0.0, 0.0]], false),
                path(&[[50.0, 0.0], [60.0, 0.0]], false),
            ],
            settings(),
        );
        assert_eq!(o.stats.paths, 2);
        assert_eq!(o.text.unwrap(), "IN;SP1;PU0,0;PD400,0,400,400,0,400,0,0;PU2000,0;PD2400,0;PU;");
        // not joined when switched off
        let mut s = settings();
        s.join = false;
        let o = run(vec![path(&[[0.0, 0.0], [10.0, 0.0]], false), path(&[[10.0, 0.0], [10.0, 10.0]], false)], s);
        assert_eq!(o.stats.paths, 2);
    }

    #[test]
    fn open_lines_are_reversed_when_the_end_is_nearer() {
        let o = run(vec![path(&[[30.0, 0.0], [20.0, 0.0]], false), path(&[[0.0, 0.0], [10.0, 0.0]], false)], settings());
        assert_eq!(o.text.unwrap(), "IN;SP1;PU0,0;PD400,0;PU800,0;PD1200,0;PU;");
        let mut s = settings();
        s.optimize = false;
        let o = run(vec![path(&[[30.0, 0.0], [20.0, 0.0]], false), path(&[[0.0, 0.0], [10.0, 0.0]], false)], s);
        assert_eq!(o.text.unwrap(), "IN;SP1;PU1200,0;PD800,0;PU0,0;PD400,0;PU;");
    }

    #[test]
    fn mirror_swap_and_origin() {
        let mut s = settings();
        s.mirror = true;
        let o = run(vec![path(&[[10.0, 5.0], [20.0, 5.0], [20.0, 8.0]], false)], s);
        // mirrored around the middle of the drawing (x 10..20 stays 10..20); then reversed: (10,8) is nearer to 0,0
        assert_eq!(o.preview.down[0], vec![[10.0, 8.0], [10.0, 5.0], [20.0, 5.0]]);
        let mut s = settings();
        s.swap_xy = true;
        s.to_origin = true;
        let o = run(vec![path(&[[10.0, 5.0], [20.0, 5.0]], false)], s);
        assert_eq!(o.text.unwrap(), "IN;SP1;PU0,0;PD0,400;PU;");
        assert_eq!((o.stats.w, o.stats.h), (0.0, 10.0));
    }

    #[test]
    fn warnings_for_negative_and_bed() {
        let o = run(vec![path(&[[-5.0, 0.0], [5.0, 0.0]], false)], settings());
        assert_eq!(o.warnings[0].key, "plt.w.negative");
        let mut j = job(vec![path(&[[0.0, 0.0], [700.0, 0.0]], false)], settings());
        j.bed = [600.0, 1000.0];
        let o = generate(&j).unwrap();
        assert_eq!(o.warnings[0].key, "plt.w.bed");
        assert!(o.text.is_some());
        let o = run(vec![path(&[[1.0, 1.0]], false), path(&[[1.0, 1.0], [1.0, 1.0]], false)], settings());
        assert_eq!(o.warnings.iter().map(|w| w.key.as_str()).collect::<Vec<_>>(), vec!["plt.w.skipped", "plt.w.noPaths"]);
        assert!(o.text.is_none());
    }

    #[test]
    fn pens_sorted_and_changed() {
        let mut s = settings();
        s.kind = "pen".into();
        let mut a = square(0.0, 0.0, 10.0);
        a.pen = 2;
        let b = square(20.0, 0.0, 10.0);
        let o = run(vec![a, b], s.clone());
        assert_eq!(o.stats.pens, vec![1, 2]);
        assert_eq!(o.text.unwrap(), "IN;SP1;PU800,0;PD1200,0,1200,400,800,400,800,0;SP2;PU400,0;PD400,400,0,400,0,0,400,0;PU;SP0;");
        // cutting plotter: one knife, pens ignored, nearest first
        let mut a = square(0.0, 0.0, 10.0);
        a.pen = 2;
        let o = run(vec![a, square(20.0, 0.0, 10.0)], settings());
        assert_eq!(o.stats.pens, vec![1]);
        assert!(o.text.unwrap().starts_with("IN;SP1;PU0,0;"));
    }

    #[test]
    fn pen_plotter_has_no_offset_or_overcut() {
        let mut s = settings();
        s.kind = "pen".into();
        s.knife_offset = 1.0;
        s.overcut = 3.0;
        let o = run(vec![square(0.0, 0.0, 10.0)], s);
        assert_eq!(o.text.unwrap(), "IN;SP1;PU0,0;PD400,0,400,400,0,400,0,0;PU;SP0;");
    }

    #[test]
    fn gcode_with_z_exact() {
        let mut s = settings();
        s.format = "gcode".into();
        s.kind = "pen".into();
        s.speed = 25.0;
        s.z_up = 3.0;
        s.z_down = -0.5;
        s.z_feed = 200.0;
        let mut j = job(vec![path(&[[0.0, 0.0], [10.0, 0.0]], false), path(&[[10.0, 5.0], [0.0, 5.0]], false)], s);
        j.texts = Texts { header: "CNC Craft (plotter)".into(), pen: "Insert pen {n}".into(), end: "End".into() };
        j.paths[1].pen = 2;
        let o = generate(&j).unwrap();
        assert_eq!(o.ext, "gcode");
        assert_eq!(
            o.text.unwrap(),
            "(CNC Craft  plotter)\nG21\nG90\nM5\nG0 Z3\nG0 X0 Y0\nG1 Z-0.5 F200\nG1 X10 Y0 F1500\nG0 Z3\n\
             G0 X0 Y0\n(Insert pen 2)\nM0\nG0 X10 Y5\nG1 Z-0.5 F200\nG1 X0 Y5 F1500\nG0 Z3\nG0 X0 Y0\n(End)\nM2\n"
        );
    }

    #[test]
    fn gcode_with_own_commands_and_dwell() {
        let mut s = settings();
        s.format = "gcode".into();
        s.speed = 10.0;
        s.travel_speed = 50.0;
        s.pen_mode = "cmd".into();
        s.up_cmd = "M280 P0 S90".into();
        s.down_cmd = "M280 P0 S30\n".into();
        s.dwell = 0.15;
        let o = run(vec![path(&[[0.0, 0.0], [1.234567, 0.0]], false)], s);
        assert_eq!(
            o.text.unwrap(),
            "G21\nG90\nM280 P0 S90\nG4 P0.15\nG1 X0 Y0 F3000\nM280 P0 S30\nG4 P0.15\nG1 X1.235 Y0 F600\nM280 P0 S90\nG4 P0.15\nG0 X0 Y0\nM2\n"
        );
    }

    #[test]
    fn gcode_refuses_unsafe_settings() {
        let base = || {
            let mut s = settings();
            s.format = "gcode".into();
            s.speed = 10.0;
            s
        };
        let p = || vec![path(&[[0.0, 0.0], [1.0, 0.0]], false)];
        let mut s = base();
        s.z_up = 0.0;
        s.z_down = 1.0;
        let o = run(p(), s);
        assert!(o.text.is_none());
        assert_eq!(o.warnings[0].key, "plt.w.zOrder");
        let mut s = base();
        s.speed = 0.0;
        assert_eq!(run(p(), s).warnings[0].key, "plt.w.noSpeed");
        let mut s = base();
        s.pen_mode = "cmd".into();
        s.up_cmd = "M5".into();
        assert_eq!(run(p(), s).warnings[0].key, "plt.w.cmdEmpty");
        let mut s = base();
        s.pen_mode = "cmd".into();
        s.up_cmd = "M5".into();
        s.down_cmd = "M3 S90 (down)".into();
        let o = run(p(), s);
        assert_eq!(o.warnings[0].key, "plt.w.cmdChars");
        assert!(o.text.is_none());
        // the preview is still there, so the user sees the shapes
        assert_eq!(o.preview.down.len(), 1);
    }

    /// G-code sample for tests/plotterLint.test.ts: the G-code check (gcodeLint.ts) must find nothing in plotter output.
    /// Knife with offset and overcut, a hole, an open line, two pens, Z up/down. `UPDATE_FIXTURES=1 cargo test` rewrites it.
    #[test]
    fn gcode_sample_is_the_fixture() {
        let mut s = settings();
        s.format = "gcode".into();
        s.speed = 20.0;
        s.knife_offset = 0.25;
        s.overcut = 1.0;
        s.z_up = 3.0;
        s.z_down = -0.3;
        s.to_origin = true;
        let mut j = job(
            vec![square(10.0, 10.0, 40.0), square(20.0, 20.0, 10.0), path(&[[60.0, 10.0], [80.0, 30.0], [100.0, 10.0]], false)],
            s.clone(),
        );
        j.bed = [600.0, 1000.0];
        j.texts = Texts { header: "CNC Craft - plotter".into(), pen: "Change pen: insert pen {n}, then continue".into(), end: "End".into() };
        let knife = generate(&j).unwrap().text.unwrap();
        let mut s2 = s;
        s2.kind = "pen".into();
        let mut j2 = job(vec![square(0.0, 0.0, 20.0), square(30.0, 0.0, 20.0)], s2);
        j2.paths[1].pen = 2;
        j2.texts = j.texts.clone();
        let pens = generate(&j2).unwrap().text.unwrap();
        let text = format!("{knife};----\n{pens}");
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/plotter-sample.gcode");
        if std::env::var("UPDATE_FIXTURES").is_ok() {
            std::fs::write(&path, &text).unwrap();
        }
        assert!(std::fs::read_to_string(&path).unwrap() == text, "plotter-sample.gcode is not what generate() gives now");
    }

    /// The job exactly as the window builds it (tests/fixtures/plotter-job.json, pinned by tests/plotterJob.test.ts):
    /// field names and the HPGL that comes out. Rect 10..50 × 10..40 with a pen-2 hole and an open line; cutting plotter
    /// (pens ignored), no knife offset, no overcut, not moved to the origin.
    #[test]
    fn window_job_fixture_gives_hpgl() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/plotter-job.json");
        let j: Job = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(j.version, JOB_VERSION);
        assert_eq!(j.bed, [600.0, 1000.0]);
        let o = generate(&j).unwrap();
        assert!(o.warnings.is_empty(), "{:?}", o.warnings);
        assert_eq!(o.text.unwrap(), "IN;SP1;PU800,800;PD1200,800,1200,1200,800,1200,800,800;PU400,400;PD2000,400,2000,1600,400,1600,400,400;PU2400,400;PD3200,400;PU;");
    }

    /// Roll cutter: drawing bottom = front edge of the foil, bed right edge = plotter zero. Bed 100 × 500, square
    /// 10..20 × 30..40: HPGL X (along the foil) = y, Y (across) = 100 − x.
    #[test]
    fn turn_lays_the_drawing_on_the_foil_as_on_the_screen() {
        let mut s = settings();
        s.turn = true;
        let mut j = job(vec![square(10.0, 30.0, 10.0)], s.clone());
        j.bed = [100.0, 500.0];
        let o = generate(&j).unwrap();
        // X 30..40 mm = 1200..1600, Y 80..90 mm = 3200..3600; starts at the corner nearest to the drawing's 0,0 = (10,30)
        assert_eq!(o.text.unwrap(), "IN;SP1;PU1200,3600;PD1200,3200,1600,3200,1600,3600,1200,3600;PU;");
        assert!((o.stats.w - 10.0).abs() < 1e-9 && (o.stats.h - 10.0).abs() < 1e-9);
        // to the origin: only along the foil (no foil fed out first), left/right stays as on the screen
        s.to_origin = true;
        let mut j = job(vec![square(10.0, 30.0, 10.0)], s.clone());
        j.bed = [100.0, 500.0];
        assert_eq!(generate(&j).unwrap().text.unwrap(), "IN;SP1;PU0,3600;PD0,3200,400,3200,400,3600,0,3600;PU;");
        // the left part of the drawing is cut further left (higher Y) than the right part
        let mut j = job(vec![square(10.0, 0.0, 5.0), square(80.0, 0.0, 5.0)], s.clone());
        j.bed = [100.0, 500.0];
        let t = generate(&j).unwrap().text.unwrap();
        assert!(t.contains("PU0,3600;") && t.contains("PU0,800;"), "{t}");
        // pen plotters and G-code are not turned
        s.kind = "pen".into();
        let mut j = job(vec![square(10.0, 30.0, 10.0)], s.clone());
        j.bed = [100.0, 500.0];
        assert_eq!(generate(&j).unwrap().text.unwrap(), "IN;SP1;PU0,0;PD400,0,400,400,0,400,0,0;PU;SP0;");
    }

    #[test]
    fn wrong_version_is_refused() {
        let mut j = job(vec![square(0.0, 0.0, 1.0)], settings());
        j.version = 99;
        assert!(generate(&j).is_err());
    }

    #[test]
    fn job_reads_from_json() {
        let j: Job = serde_json::from_str(
            r#"{"version":1,"bed":[600,1000],"paths":[{"pts":[[0,0],[1,0],[1,1]],"closed":true}],
            "settings":{"kind":"cut","format":"hpgl","speed":0,"knifeOffset":0.25,"overcut":1,"swivelAngle":30,"innerFirst":true,
            "optimize":true,"join":true,"mirror":false,"swapXy":false,"toOrigin":true,"penMode":"z","zUp":5,"zDown":0,"zFeed":300,
            "upCmd":"","downCmd":"","dwell":0},"texts":{"header":"x"}}"#,
        )
        .unwrap();
        let o = generate(&j).unwrap();
        assert!(o.text.unwrap().starts_with("IN;SP1;PU"));
        let v = serde_json::to_value(&o.stats).unwrap();
        assert!(v.get("downMm").is_some());
    }

    #[test]
    fn hpgl_reads_back_with_the_importer() {
        // our own file read by the HPGL importer gives the same lines (in mm)
        let mut s = settings();
        s.overcut = 1.0;
        s.knife_offset = 0.25;
        let o = run(vec![square(0.0, 0.0, 20.0), square(5.0, 5.0, 5.0)], s);
        let parsed = crate::importplt::parse_hpgl(o.text.as_ref().unwrap());
        assert_eq!(parsed.paths.len(), 2);
        for (a, b) in parsed.paths.iter().zip(o.preview.down.iter()) {
            assert_eq!(a.pts.len(), b.len());
            for (p, q) in a.pts.iter().zip(b.iter()) {
                assert!((p.x - q[0]).abs() <= 0.0125 + 1e-9 && (p.y - q[1]).abs() <= 0.0125 + 1e-9);
            }
        }
    }
}
