//! MATERIAL IN DER SIMULATION DES PROBESTÜCKS – wie die Material-Ansicht der App (src-ui/simw.rs rebuild_carve,
//! src/sim/simCarve.ts LiveCarve, gezeichnet von src-ui/simmat.rs):
//! - Abtrag/Brandspur/Schnittspalt rechnet `simcarve.rs` der App (hier unverändert eingebunden, mit seinen Zwillings-Tests
//!   gegen simCarve.ts), in einem eigenen Faden: vorwärts bis zur Stelle der Simulation, rückwärts von vorn,
//! - Fräser je Abschnitt aus den Kommentaren (`carvetools.rs` der App, Bibliothek wie carveTools in simulation.ts),
//! - Materialdicke ohne Angabe wie auto_thickness in src-ui/simw.rs (hier abgeschrieben, Test unten), Rohteil-Dicke,
//!   zweiseitig, Zwiebelhaut, Laser-Ebene / Plasma-Schnitt,
//! - Drehachse: die Bahnen werden mit `rotarysim.rs` der App um das Teil gewickelt (finishSim in simulation.ts),
//! - Aussehen: Birke (Laser/Fräse) bzw. Stahlblech (Plasma) oder die gewählte Material-Ansicht (src-wasm/mattable.rs).
//! Gezeichnet wird anders als in der App (dort WebGL mit geglätteten Rändern): hier Säulen je Zelle eines verkleinerten
//! Rasters – auf der Grafikkarte mit Tiefenpuffer und Maserung des Materials (mesh3d.rs), sonst von hinten nach vorn gemalt. Die Zahlen (Raster, Warnungen) sind die der App.
//! Nur Anzeige – nichts geht an die Maschine.
use crate::gcodesim::{hypot2, Program, MOVE_CUT};
use crate::rotarystock::{self, RotaryStock};
use crate::rotarysim;
use crate::simcarve::{self, Live, Opts, PlateStock, ToolGeom};
use crate::{carvetools, jobtext, jsmath};
use eframe::egui::{self, epaint::Vertex, Color32, Pos2, Rect};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// so viele Zellen hat das gezeigte Raster höchstens je Seite
const SHOW_MAX: usize = 240;
/// Schwelle „durchgeschnitten“ beim Plasma (PLASMA_CUT × 0,99 in simCarveGlRust.ts)
const PLASMA_CUT: f64 = 100.0 * 0.99;
const LIGHT: [f32; 3] = [-0.45 / 1.0782, -0.6 / 1.0782, 0.75 / 1.0782];

// ------------------------------------------------------------------ Drehachse (finishSim in simulation.ts)

/// Was das Wickeln braucht (aus den Einstellungen der Drehachse, vor dem Lesen bestimmt)
#[derive(Clone, Debug)]
pub struct RotPlan {
    pub r: f64,
    /// Zeichnung auf der Oberfläche wickeln (Zeichnung, Drehachse an, nicht Plasma/Drehen)
    pub surface: bool,
    pub opts: rotarysim::WrapOpts,
}

/// Drehachse des gezeigten Programms
#[derive(Clone, Debug)]
pub struct RotInfo {
    pub r: f64,
    pub along_y: bool,
    pub stock: RotaryStock,
    /// Maße vor dem Wickeln (wie im G-Code)
    pub flat: [f64; 6],
    pub a_min: f64,
    pub a_max: f64,
    raster: Option<[Vec<f32>; 6]>,
    face: Option<Vec<i16>>,
    /// eckiges Teil: Winkel des Teils je Bewegung (rad, spinNow in simCarve.ts); rund = None
    pub theta: Option<Vec<f32>>,
}

/// Plan aus den gespeicherten Einstellungen (rotary.ts): R = Bezugsradius; Rollen-Drehachse beim Laser: aScale
pub fn rot_plan(rot: &Value, mode: &str, design: bool) -> Option<RotPlan> {
    let stock: RotaryStock = serde_json::from_value(rot.clone()).ok()?;
    let r = rotarystock::ref_radius(&stock);
    if !(r > 0.0) {
        return None;
    }
    let laser = mode == "laser";
    let s = |k: &str| rot.get(k).and_then(Value::as_str).unwrap_or("");
    let a_scale = if s("kind") == "roller" && laser && s("shape") == "round" {
        jobtext::js_number(rot.get("rollerDia")) / jobtext::js_number(rot.get("diameter"))
    } else {
        1.0
    };
    let opts = rotarysim::WrapOpts { a_scale: Some(a_scale), along: Some(s("along").to_string()), reverse: rot.get("reverse") == Some(&Value::Bool(true)), stock: Some(stock) };
    let surface = design && rot.get("on") == Some(&Value::Bool(true)) && mode != "plasma" && mode != "lathe";
    Some(RotPlan { r, surface, opts })
}

/// Programm um das Teil wickeln, wenn es eine A-Achse hat oder als Zeichnung auf der Oberfläche liegt; sonst unverändert
pub fn wrap(p: Program, plan: Option<&RotPlan>) -> (Program, Option<RotInfo>) {
    let Some(plan) = plan else { return (p, None) };
    let mode_a = p.a.is_some();
    if !mode_a && !plan.surface {
        return (p, None);
    }
    let n = p.x0.len();
    let rp = rotarysim::Prog {
        n,
        x0: p.x0.clone(),
        y0: p.y0.clone(),
        z0: p.z0.clone(),
        x1: p.x1.clone(),
        y1: p.y1.clone(),
        z1: p.z1.clone(),
        a0: p.a.as_ref().map(|a| a.0.clone()),
        a1: p.a.as_ref().map(|a| a.1.clone()),
        kind: p.kind.clone(),
        line: p.line.clone(),
        t0: p.t0.clone(),
        dur: p.dur.clone(),
        dur_plain: p.dur_plain.clone(),
    };
    let w = rotarysim::wrap_sim_program(&rp, plan.r, mode_a, &plan.opts);
    let b = &w.bounds;
    if ![b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z, w.a_min, w.a_max].iter().all(|v| v.is_finite()) {
        return (p, None);
    }
    let (cmin, cmax) = w.cut.unwrap_or((p.cut_min_z, p.cut_max_z));
    let info = RotInfo {
        r: plan.r,
        along_y: w.along_y,
        stock: plan.opts.stock.clone().unwrap_or_else(|| round_stock(plan.r)),
        flat: p.bounds,
        a_min: w.a_min,
        a_max: w.a_max,
        face: w.raster.as_ref().and_then(|r| r.face.clone()),
        theta: w.theta,
        raster: w.raster.map(|r| [r.x0, r.y0, r.z0, r.x1, r.y1, r.z1]),
    };
    let out = Program {
        x0: w.x0,
        y0: w.y0,
        z0: w.z0,
        x1: w.x1,
        y1: w.y1,
        z1: w.z1,
        kind: w.kind,
        line: w.line,
        t0: w.t0,
        dur: w.dur,
        dur_plain: w.dur_plain,
        total_time: p.total_time,
        cut_length: p.cut_length,
        rapid_length: p.rapid_length,
        bounds: [b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z],
        cut_min_z: cmin,
        cut_max_z: cmax,
        notes: p.notes,
        a: None,
    };
    (out, Some(info))
}
fn round_stock(r: f64) -> RotaryStock {
    RotaryStock { shape: "round".into(), diameter: 2.0 * r, width: 0.0, height: 0.0, sides: 4.0, flats: 0.0, d0: 0.0, d1: 0.0, cone_len: 1.0 }
}

// ------------------------------------------------------------------ Auftrag für den Abtrag (rebuild_carve in simw.rs)

/// Materialdicke ohne Angabe (auto_thickness in src-ui/simw.rs): fährt der Fräser auf der tiefsten Ebene nur schmale
/// Bahnen (Ausschneiden), ist das die Unterseite; räumt er eine Fläche aus oder erreicht sie nur schräg, bleibt Boden
pub fn auto_thickness(p: &Program, dia: f64) -> f64 {
    let cut_min_z = p.cut_min_z;
    let mut deep = -cut_min_z;
    let mut low: f64 = 0.0;
    let (mut ln, mut x0, mut y0, mut x1, mut y1, mut flat, mut sloped) = (0.0, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, 0.0, 0.0);
    for i in 0..p.kind.len() {
        if p.kind[i] != MOVE_CUT {
            continue;
        }
        let (ax, ay, az, bx, by, bz) = (p.x0[i] as f64, p.y0[i] as f64, p.z0[i] as f64, p.x1[i] as f64, p.y1[i] as f64, p.z1[i] as f64);
        low = low.max(-bz);
        let l = hypot2(bx - ax, by - ay);
        if (bz - az).abs() > 0.01 {
            sloped += l;
        } else {
            flat += l;
        }
        if (az - cut_min_z).abs() > 0.01 || (bz - cut_min_z).abs() > 0.01 {
            continue;
        }
        ln += l;
        x0 = x0.min(ax).min(bx);
        x1 = x1.max(ax).max(bx);
        y0 = y0.min(ay).min(by);
        y1 = y1.max(ay).max(by);
    }
    if sloped >= flat {
        deep = deep.max(low);
    }
    let area = (x1 - x0 + dia) * (y1 - y0 + dia);
    let through = sloped < flat && ln >= 4.0 * dia && (ln * dia) / area < 0.6;
    let t = if through { deep } else { deep + 1f64.max(deep * 0.2) };
    1f64.max(jsmath::js_round(t * 100.0) / 100.0)
}

/// Fräser je Abschnitt (carveTools in simulation.ts): Name aus der Bibliothek, „D=…“ oder der eigene Kommentar; ohne
/// Angabe der vorige bzw. das gewählte Werkzeug
pub fn carve_tools(lines: &[&str], lib: &[Value], active: Option<usize>, tpls: &[String]) -> Vec<Option<Value>> {
    let mut named: Vec<(usize, String)> = lib.iter().enumerate().map(|(i, t)| (i, jobtext::ascii(t.get("name").and_then(Value::as_str).unwrap_or("")).to_lowercase().trim().to_string())).filter(|x| x.1.encode_utf16().count() >= 3).collect();
    named.sort_by(|a, b| b.1.encode_utf16().count().cmp(&a.1.encode_utf16().count()));
    let names: Vec<String> = named.iter().map(|x| x.1.clone()).collect();
    let hits = carvetools::hits(lines, &names, tpls);
    let def = active.and_then(|i| lib.get(i)).or_else(|| lib.first()).cloned();
    let mut out: Vec<Option<Value>> = vec![];
    for (k, h) in hits.into_iter().enumerate() {
        let v = match h {
            Some(carvetools::Hit::Lib(j)) => named.get(j).map(|x| lib[x.0].clone()),
            Some(carvetools::Hit::Geom { d, kind }) => Some(json!({ "type": kind, "diameter": d, "shankDia": d, "fluteLen": 3f64.max(d * 3.0), "length": 38f64.max(d * 8.0),
                "flutes": 2, "helix": "up", "angle": if kind == "drill" { 118 } else { 90 }, "tipDia": 0, "cornerR": 0 })),
            None => None,
        };
        let v = match v {
            Some(v) => Some(v),
            None if k > 0 => out[k - 1].clone(),
            None => def.clone(),
        };
        out.push(v);
    }
    out
}

/// Was die Ansicht zum Rechnen braucht (aus Einstellungen und Programm, auf dem Hauptfaden bestimmt)
#[derive(Clone, Debug)]
pub struct Setup {
    /// "mill", "laser" oder "plasma"
    pub kind: &'static str,
    pub tools: Vec<Option<Value>>,
    /// Dicke ohne Eingabe (Platzhalter des Feldes)
    pub auto: f64,
    pub stock: PlateStock,
    pub s_max: Option<f64>,
    pub kerf: f64,
    pub look: Look,
}

/// Inputs from the app's settings for one program
pub struct SetupIn<'a> {
    pub mode: &'a str,
    pub lines: &'a [&'a str],
    pub tool_lib: &'a [Value],
    pub tool_active: Option<usize>,
    pub tpls: &'a [String],
    /// Rohteil: x, y, w, h, Dicke (0 = keine)
    pub plate: [f64; 5],
    /// zweiseitig: Dicke
    pub two_sided: Option<f64>,
    /// Zwiebelhaut: Materialdicke laut Programm
    pub skin_stock: Option<f64>,
    pub layer_thick: Option<f64>,
    pub cut_thick: Option<f64>,
    pub cut_kerf: Option<f64>,
    pub s_max: Option<f64>,
    pub look: Look,
}

pub fn setup(p: &Program, rot: Option<&RotInfo>, i: &SetupIn) -> Option<Setup> {
    if i.mode == "lathe" || i.mode == "plotter" {
        return None;
    }
    let kind = match i.mode {
        "laser" => "laser",
        "plasma" => "plasma",
        _ => "mill",
    };
    let thick = i.plate[4];
    let mut tools = vec![];
    let auto = if kind == "mill" {
        tools = carve_tools(i.lines, i.tool_lib, i.tool_active, i.tpls);
        let mut a = match rot {
            Some(r) => r.r,
            None => {
                let dia = tools.iter().fold(0.1f64, |m, t| {
                    let d = t.as_ref().map(|t| jobtext::js_number(t.get("diameter"))).unwrap_or(0.0);
                    m.max(if d != 0.0 && !d.is_nan() { d } else { 3.0 })
                });
                auto_thickness(p, dia)
            }
        };
        if rot.is_none() {
            if let Some(t) = i.two_sided {
                a = t;
            } else if thick > 0.0 {
                a = thick;
            } else if let Some(s) = i.skin_stock {
                a = a.max(s);
            }
        }
        a
    } else {
        let other = if kind == "laser" { i.layer_thick } else { i.cut_thick };
        if thick != 0.0 && !thick.is_nan() {
            thick
        } else if let Some(o) = other.filter(|o| *o != 0.0 && !o.is_nan()) {
            o
        } else if kind == "laser" {
            3.0
        } else {
            2.0
        }
    };
    let kerf = i.cut_kerf.filter(|k| *k != 0.0 && !k.is_nan()).unwrap_or(1.5);
    let stock = PlateStock { x: Some(i.plate[0]), y: Some(i.plate[1]), w: i.plate[2], h: i.plate[3] };
    Some(Setup { kind, tools, auto, stock, s_max: i.s_max, kerf, look: i.look.clone() })
}

/// Opts für LiveCarve.create (die Felder wie im Fenster)
pub fn opts(s: &Setup, thickness: f64) -> Opts {
    let tools: Vec<Option<ToolGeom>> = s.tools.iter().map(|t| t.as_ref().and_then(|t| serde_json::from_value(t.clone()).ok())).collect();
    Opts { kind: Some(s.kind.to_string()), tools, thickness, s_max: s.s_max, beam: None, kerf: Some(s.kerf), stock: Some(s.stock.clone()) }
}

/// Programm für simcarve (Zeilen ohne \r am Ende)
pub fn carve_prog(p: &Program, text: &str, rot: Option<&RotInfo>) -> simcarve::Prog {
    let lines: Vec<String> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_string()).collect();
    simcarve::Prog {
        n: p.x0.len(),
        x0: p.x0.clone(),
        y0: p.y0.clone(),
        z0: p.z0.clone(),
        x1: p.x1.clone(),
        y1: p.y1.clone(),
        z1: p.z1.clone(),
        kind: p.kind.clone(),
        line: p.line.clone(),
        dur: p.dur.clone(),
        dur_plain: p.dur_plain.clone(),
        lines,
        rotary: rot.map(|r| simcarve::Rot { r: r.r, along_y: r.along_y, stock: r.stock.clone(), raster: r.raster.clone(), face: r.face.clone() }),
    }
}

// ------------------------------------------------------------------ Aussehen (mattable.rs, simCarveGlRust.ts)

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub base: [f32; 3],
    pub core: [f32; 3],
    pub burn: [f32; 3],
    pub darken: f32,
    /// Material für die Grafikkarte (Kachel, Glanz) – mesh3d.rs
    pub mat: Option<crate::matlook::Look>,
}

/// Material der Ansicht: gewählt (cnc_craft_material_view), sonst Birke; Plasma nur Metall, sonst Stahl
pub fn look(view_id: Option<&str>, plasma: bool) -> Look {
    let table = crate::mattable::table();
    let find = |id: &str| table.as_array().and_then(|a| a.iter().find(|m| m["id"] == json!(id))).cloned();
    let chosen = view_id.filter(|v| *v != "off").and_then(find);
    let m = if plasma {
        chosen.filter(|m| m["group"] == json!("metal")).or_else(|| find("steel"))
    } else {
        chosen.or_else(|| find("birch"))
    }
    .unwrap_or(json!({ "base": [232, 211, 176], "burn": [64, 38, 22], "kind": "wood" }));
    let rgb = |k: &str| -> Option<[f32; 3]> {
        let a = m.get(k)?.as_array()?;
        Some([0, 1, 2].map(|i| a.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32 / 255.0))
    };
    let base = rgb("base").unwrap_or([0.9, 0.82, 0.69]);
    let woody = ["wood", "plywood", "mdf", "cork", "card", "leather"].contains(&m["kind"].as_str().unwrap_or(""));
    let core = rgb("core");
    let mat = m["id"].as_str().and_then(|id| crate::matlook::look(id, 0, 0.0, 1.0, 0.0, 0.0));
    Look { base, core: core.unwrap_or(base), burn: rgb("burn").unwrap_or([0.25, 0.15, 0.09]), darken: if core.is_some() && !woody { 0.15 } else { 1.0 }, mat }
}

// ------------------------------------------------------------------ Rechnen im eigenen Faden

/// Stand zum Zeichnen (verkleinertes Raster) und was die Seite zeigt
pub struct Snap {
    /// 0 Fräse, 1 Laser, 2 Plasma
    pub kind: u8,
    pub nx: usize,
    pub ny: usize,
    pub x0: f64,
    pub y0: f64,
    /// Zellgröße des gezeigten Rasters
    pub cell: f64,
    pub t: f64,
    pub cut: f64,
    pub v: Vec<f32>,
    /// volles Raster (für die Legende)
    pub full: (usize, usize, f64),
    pub warnings: Vec<(f64, &'static str)>,
    pub cyl: Option<Cyl>,
    pub version: u64,
}

/// Drehachse fürs Zeichnen (Cyl in simmat.rs)
#[derive(Clone, Debug)]
pub struct Cyl {
    pub r: f64,
    pub along_y: bool,
    pub body: u8,
    pub per: f64,
    pub rev: [f64; 4],
    /// Anfang, Ende, Abstand zur Achse, Winkel
    pub faces: Vec<[f64; 4]>,
    pub shape: String,
}

impl Cyl {
    fn of(r: &RotInfo) -> Cyl {
        let st = &r.stock;
        let fs = if rotarystock::is_prism(st) { rotarystock::faces(st) } else { vec![] };
        let per = rotarystock::perimeter(st);
        let rev = if st.shape == "cone" { [st.d0 / 2.0, st.d1 / 2.0, st.cone_len, per / (2.0 * std::f64::consts::PI)] } else { [r.r, r.r, 1.0, r.r] };
        Cyl { r: r.r, along_y: r.along_y, body: if fs.is_empty() { 1 } else { 2 }, per, rev, faces: fs.iter().map(|f| [f.start, f.end, f.apothem, f.angle]).collect(), shape: st.shape.clone() }
    }
}

fn downsample(l: &Live, kind: u8, cyl: Option<&Cyl>, version: u64) -> Snap {
    let d = l.nx.max(l.ny).div_ceil(SHOW_MAX).max(1);
    let (nx, ny) = (l.nx.div_ceil(d), l.ny.div_ceil(d));
    let mut v = vec![0f32; nx * ny];
    let floor = -(l.t as f32);
    for j in 0..ny {
        for i in 0..nx {
            let mut acc = if kind == 0 { f32::INFINITY } else { 0.0f32 };
            for jj in j * d..((j + 1) * d).min(l.ny) {
                for ii in i * d..((i + 1) * d).min(l.nx) {
                    let h = l.h[jj * l.nx + ii];
                    acc = if kind == 0 { acc.min(h.max(floor)) } else { acc.max(h) };
                }
            }
            v[j * nx + i] = acc;
        }
    }
    let cut = if kind == 2 { PLASMA_CUT } else { l.cut_dose };
    Snap { kind, nx, ny, x0: l.x0, y0: l.y0, cell: l.cell * d as f64, t: l.t, cut, v, full: (l.nx, l.ny, l.cell), warnings: l.warnings.clone(), cyl: cyl.cloned(), version }
}

/// Rechnet im eigenen Faden bis zur verlangten Stelle; das Fenster holt den letzten Stand ab
pub struct Carver {
    tx: mpsc::Sender<(usize, f64)>,
    out: Arc<Mutex<Option<Arc<Snap>>>>,
    busy: Arc<AtomicBool>,
    progress: Arc<Mutex<f64>>,
    stop: Arc<AtomicBool>,
    last: Option<(usize, f64)>,
}

impl Drop for Carver {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Carver {
    /// None = nichts zu fräsen (LiveCarve.create gab nichts)
    pub fn start(p: Arc<simcarve::Prog>, o: Opts, cyl: Option<Cyl>, ctx: Option<egui::Context>) -> Option<Carver> {
        let first = Live::create(p.clone(), &o)?;
        let kind = match o.kind.as_deref() {
            Some("laser") => 1u8,
            Some("plasma") => 2,
            _ => 0,
        };
        let (tx, rx) = mpsc::channel::<(usize, f64)>();
        let out = Arc::new(Mutex::new(None));
        let busy = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new(0.0));
        let stop = Arc::new(AtomicBool::new(false));
        let (o2, b2, p2, s2) = (out.clone(), busy.clone(), progress.clone(), stop.clone());
        let n = p.n;
        let spawned = std::thread::Builder::new().name("sim-carve".into()).spawn(move || {
            let mut live = first;
            let mut at = (0usize, 0.0f64);
            let mut version = 0u64;
            let publish = |l: &Live, v: u64| {
                if let Ok(mut g) = o2.lock() {
                    *g = Some(Arc::new(downsample(l, kind, cyl.as_ref(), v)));
                }
                if let Some(c) = &ctx {
                    c.request_repaint();
                }
            };
            publish(&live, version);
            while let Ok(mut target) = rx.recv() {
                while let Ok(t) = rx.try_recv() {
                    target = t;
                }
                if s2.load(Ordering::Relaxed) {
                    return;
                }
                if target.0 < at.0 || (target.0 == at.0 && target.1 < at.1 - 1e-9) {
                    let Some(l) = Live::create(p.clone(), &o) else { return };
                    live = l;
                    at = (0, 0.0);
                }
                b2.store(true, Ordering::Relaxed);
                let mut shown = Instant::now();
                loop {
                    if s2.load(Ordering::Relaxed) {
                        return;
                    }
                    // in Stücken: neue Ziele unterwegs annehmen
                    let step = if target.0 > at.0 + 4000 { (at.0 + 4000, 0.0) } else { target };
                    live.run_to(step.0, step.1);
                    at = step;
                    if let Ok(mut g) = p2.lock() {
                        *g = if target.0 == 0 { 1.0 } else { at.0 as f64 / target.0.max(1) as f64 };
                    }
                    if at == target {
                        break;
                    }
                    if shown.elapsed() > Duration::from_millis(150) {
                        version += 1;
                        publish(&live, version);
                        shown = Instant::now();
                    }
                    if let Ok(t) = rx.try_recv() {
                        let mut t = t;
                        while let Ok(x) = rx.try_recv() {
                            t = x;
                        }
                        if t.0 < at.0 || (t.0 == at.0 && t.1 < at.1 - 1e-9) {
                            let Some(l) = Live::create(p.clone(), &o) else { return };
                            live = l;
                            at = (0, 0.0);
                        }
                        target = t;
                    }
                }
                let _ = n;
                version += 1;
                publish(&live, version);
                b2.store(false, Ordering::Relaxed);
            }
        });
        spawned.ok()?;
        Some(Carver { tx, out, busy, progress, stop, last: None })
    }

    /// Abtrag bis Bewegung i zum Anteil u (i = n: alles)
    pub fn set_target(&mut self, i: usize, u: f64) {
        if self.last == Some((i, u)) {
            return;
        }
        self.last = Some((i, u));
        let _ = self.tx.send((i, u));
    }

    pub fn snap(&self) -> Option<Arc<Snap>> {
        self.out.lock().ok().and_then(|g| g.clone())
    }

    /// (rechnet gerade, Fortschritt 0…1)
    pub fn busy(&self) -> (bool, f64) {
        (self.busy.load(Ordering::Relaxed), self.progress.lock().map(|g| *g).unwrap_or(0.0))
    }
}

// ------------------------------------------------------------------ Zeichnen

/// eine Fläche (vier Ecken in der Welt, Farbe mit Licht)
#[derive(Clone, Copy)]
struct Quad {
    p: [[f32; 3]; 4],
    n: [f32; 3],
    c: Color32,
    /// Farbe ohne Licht (für die Grafikkarte) und Lage im Raster (mm, für die Maserung)
    raw: [f32; 3],
    uv: [[f32; 2]; 4],
}

/// Netz eines Stands (einmal je Stand gebaut, je Bild nur sortiert und abgebildet)
pub struct Mesh {
    version: u64,
    quads: Vec<Quad>,
    /// dasselbe für die Grafikkarte (nur wenn sie läuft) mit dem Material zum Einfärben und dem Rand
    gpu: Option<(Arc<crate::mesh3d::GpuMesh>, crate::matlook::Look, [f64; 6])>,
}

fn lit(c: [f32; 3], n: [f32; 3], k: f32) -> (Color32, [f32; 3]) {
    let l = 0.4 + 0.62 * (n[0] * LIGHT[0] + n[1] * LIGHT[1] + n[2] * LIGHT[2]).max(0.0);
    let f = |x: f32| ((x * k * l).clamp(0.0, 1.0) * 255.0) as u8;
    (Color32::from_rgb(f(c[0]), f(c[1]), f(c[2])), c.map(|x| x * k))
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-12 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Rasterpunkt (Kante fi, fj) mit Höhe z → Welt; Drehachse: um den Zylinder wie P() in simmat.rs (ohne Drehen des Teils)
fn world(s: &Snap, fi: f64, fj: f64, z: f64) -> [f32; 3] {
    let u = s.x0 + fi * s.cell;
    let v = s.y0 + fj * s.cell;
    let Some(c) = &s.cyl else { return [u as f32, v as f32, z as f32] };
    let (qx, qy) = if c.body == 2 {
        let w = v.rem_euclid(c.per);
        let mut f = c.faces[0];
        for k in &c.faces {
            f = *k;
            if w < k[1] {
                break;
            }
        }
        let t = w - (f[0] + f[1]) * 0.5;
        let rr = (f[2] + z).max(0.0);
        let (cs, sn) = (f[3].cos(), f[3].sin());
        ((t * cs + rr * sn) * if c.along_y { -1.0 } else { 1.0 }, -t * sn + rr * cs)
    } else {
        let r = c.rev[0] + (c.rev[1] - c.rev[0]) * (u / c.rev[2]).clamp(0.0, 1.0);
        let a = v / c.rev[3];
        let rr = (r + z).max(0.0);
        (rr * a.sin(), rr * a.cos())
    };
    let pz = qy - c.r;
    if c.along_y {
        [-qx as f32, u as f32, pz as f32]
    } else {
        [u as f32, qx as f32, pz as f32]
    }
}

/// Vierecke → Dreiecke für die Grafikkarte (ein Teil, Farbe ohne Licht je Ecke, Maserung aus dem Raster)
fn gpu_mesh(version: u64, quads: &[Quad]) -> crate::mesh3d::GpuMesh {
    let mut verts = Vec::with_capacity(quads.len() * 6);
    for q in quads {
        for k in [0, 1, 2, 0, 2, 3] {
            verts.push(crate::mesh3d::Vtx { p: q.p[k], n: q.n, c: q.raw, uv: q.uv[k] });
        }
    }
    let n = verts.len() as u32;
    crate::mesh3d::GpuMesh { key: version ^ 0x5eed_0000_0000_0000, verts, parts: vec![(0, n)] }
}

/// Rand aller Vierecke: x0 y0 z0 x1 y1 z1
fn bounds(quads: &[Quad]) -> [f64; 6] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in quads.iter().flat_map(|q| q.p) {
        for k in 0..3 {
            b[k] = b[k].min(p[k] as f64);
            b[k + 3] = b[k + 3].max(p[k] as f64);
        }
    }
    b
}

impl Mesh {
    pub fn build(s: &Snap, lk: &Look) -> Mesh {
        let (nx, ny) = (s.nx, s.ny);
        let cyl = s.cyl.is_some();
        let bottom = if cyl { -1e6 } else { -s.t };
        // Höhe je Zelle; None = durch (fehlt)
        let top = |i: usize, j: usize| -> Option<f64> {
            let v = s.v[j * nx + i] as f64;
            if s.kind == 0 {
                (cyl || v > -s.t + 0.01).then_some(v.max(-s.t))
            } else {
                (v < s.cut * 0.5).then_some(0.0)
            }
        };
        let get = |i: i64, j: i64| -> Option<f64> {
            if i < 0 || i >= nx as i64 {
                return None;
            }
            let j = if cyl { j.rem_euclid(ny as i64) } else if j < 0 || j >= ny as i64 { return None } else { j };
            top(i as usize, j as usize)
        };
        let mut quads = Vec::with_capacity(nx * ny + nx * 4);
        let w = |fi: f64, fj: f64, z: f64| world(s, fi, fj, z);
        let pl = [0.36f32, 0.27, 0.42];
        for j in 0..ny {
            for i in 0..nx {
                let Some(z) = top(i, j) else { continue };
                let (fi, fj) = (i as f64, j as f64);
                let p = [w(fi, fj, z), w(fi + 1.0, fj, z), w(fi + 1.0, fj + 1.0, z), w(fi, fj + 1.0, z)];
                // Licht aus den Nachbarn (Hänge, V-Fräser)
                let zz = |a: i64, b: i64| get(a, b).unwrap_or(z);
                let (ii, jj) = (i as i64, j as i64);
                let gx = (zz(ii + 1, jj) - zz(ii - 1, jj)) / (2.0 * s.cell);
                let gy = (zz(ii, jj + 1) - zz(ii, jj - 1)) / (2.0 * s.cell);
                let n = if cyl { norm(cross(sub(p[1], p[0]), sub(p[3], p[0]))) } else { norm([-gx as f32, -gy as f32, 1.0]) };
                let d = s.v[j * nx + i];
                let (col, raw) = if s.kind == 0 {
                    let cut = z < -0.004;
                    let depth = (-z / s.t).clamp(0.0, 1.0) as f32;
                    if cut {
                        lit(lk.core, n, 1.0 - lk.darken * (0.1 + 0.2 * depth))
                    } else {
                        lit(lk.base, n, 1.0)
                    }
                } else if s.kind == 2 {
                    lit(mix(lk.base, pl, (d / 0.6).clamp(0.0, 1.0) * 0.75), n, 1.0)
                } else {
                    lit(mix(lk.base, lk.burn, 1.0 - (-6.0 * d).exp()), n, 1.0)
                };
                let uv = [(fi, fj), (fi + 1.0, fj), (fi + 1.0, fj + 1.0), (fi, fj + 1.0)].map(|(a, b)| [(s.x0 + a * s.cell) as f32, (s.y0 + b * s.cell) as f32]);
                quads.push(Quad { p, n, c: col, raw, uv });
                // Wände zu tieferen Nachbarn und am Rand
                for (di, dj, e0, e1) in [(1i64, 0i64, (1.0, 0.0), (1.0, 1.0)), (-1, 0, (0.0, 1.0), (0.0, 0.0)), (0, 1, (1.0, 1.0), (0.0, 1.0)), (0, -1, (0.0, 0.0), (1.0, 0.0))] {
                    let nb = get(ii + di, jj + dj);
                    let low = match nb {
                        Some(h) if h < z - 1e-4 => h,
                        Some(_) => continue,
                        None => bottom,
                    };
                    let a = (fi + e0.0, fj + e0.1);
                    let b = (fi + e1.0, fj + e1.1);
                    let q = [w(a.0, a.1, z), w(b.0, b.1, z), w(b.0, b.1, low), w(a.0, a.1, low)];
                    let wn = if cyl { norm(cross(sub(q[1], q[0]), sub(q[3], q[0]))) } else { [di as f32, dj as f32, 0.0] };
                    // auf der Drehachse dreht die Reihenfolge der Ecken die Normale: nach außen (weg von der Mitte der Zelle)
                    let wn = if cyl {
                        let mid = w(fi + 0.5, fj + 0.5, z);
                        let c = [(q[0][0] + q[2][0]) / 2.0, (q[0][1] + q[2][1]) / 2.0, (q[0][2] + q[2][2]) / 2.0];
                        let o = sub(c, mid);
                        if o[0] * wn[0] + o[1] * wn[1] + o[2] * wn[2] < 0.0 { [-wn[0], -wn[1], -wn[2]] } else { wn }
                    } else {
                        wn
                    };
                    let (c, raw) = lit(lk.core, wn, 0.92);
                    let uv = [a, b, b, a].map(|e| [(s.x0 + e.0 * s.cell) as f32, (s.y0 + e.1 * s.cell) as f32]);
                    quads.push(Quad { p: q, n: wn, c, raw, uv });
                }
            }
        }
        let gpu = lk.mat.filter(|_| crate::mesh3d::ready()).map(|m| (Arc::new(gpu_mesh(s.version, &quads)), m, bounds(&quads)));
        Mesh { version: s.version, quads, gpu }
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// für die Grafikkarte: Netz, Material (Farbe × Maserung) und Rand
    pub fn gpu(&self) -> Option<&(Arc<crate::mesh3d::GpuMesh>, crate::matlook::Look, [f64; 6])> {
        self.gpu.as_ref()
    }

    /// Flächen von hinten nach vorn malen. `at` = Welt → Fläche, `view` = Richtung zum Betrachter, `depth` = Tiefe
    pub fn paint(&self, p: &egui::Painter, at: &dyn Fn([f32; 3]) -> Pos2, view: [f32; 3], depth: &dyn Fn([f32; 3]) -> f32, clip: Rect) {
        let mut order: Vec<(f32, u32)> = Vec::with_capacity(self.quads.len());
        for (k, q) in self.quads.iter().enumerate() {
            if q.n[0] * view[0] + q.n[1] * view[1] + q.n[2] * view[2] <= 1e-4 {
                continue;
            }
            let c = [(q.p[0][0] + q.p[2][0]) / 2.0, (q.p[0][1] + q.p[2][1]) / 2.0, (q.p[0][2] + q.p[2][2]) / 2.0];
            order.push((depth(c), k as u32));
        }
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        // in Teilen (egui: höchstens 2^16 Ecken je Netz ist sicher)
        for chunk in order.chunks(16000) {
            let mut m = egui::Mesh::default();
            for &(_, k) in chunk {
                let q = &self.quads[k as usize];
                let base = m.vertices.len() as u32;
                let mut any = false;
                for c in q.p {
                    let s = at(c);
                    any |= clip.expand(50.0).contains(s);
                    m.vertices.push(Vertex { pos: s, uv: egui::epaint::WHITE_UV, color: q.c });
                }
                if !any {
                    m.vertices.truncate(base as usize);
                    continue;
                }
                m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
            p.add(egui::Shape::mesh(m));
        }
    }
}

/// Legende (update_carve_ui): Rohteil-Größe bzw. Rundteil / Körper
pub fn legend(s: &Snap, tx: &crate::texts::Texts) -> String {
    let icon = if s.kind == 2 { "▦ " } else { "🪵 " };
    let along = jsmath::to_fixed(s.full.0 as f64 * s.full.2, 0);
    let t = match &s.cyl {
        Some(c) if c.shape == "round" => tx.tv("sim.stockCyl", &[("d", jsmath::to_fixed(c.r * 2.0, 1)), ("l", along)]),
        Some(c) => tx.tv("sim.stockBody", &[("name", tx.t(&format!("rot.shape.{}", c.shape))), ("l", along)]),
        None => tx.tv("sim.stockSize", &[("w", along), ("h", jsmath::to_fixed(s.full.1 as f64 * s.full.2, 0)), ("t", jsmath::to_fixed(s.t, 1))]),
    };
    format!("{icon}{t}")
}

/// Text einer Warnung (warn_key in simw.rs)
pub fn warn_key(kind: &str) -> &'static str {
    match kind {
        "rapid" => "sim.warn.rapid",
        "spindleOff" => "sim.warn.spindleOff",
        "shank" => "sim.warn.shank",
        "holder" => "sim.warn.holder",
        _ => "sim.warnTitle",
    }
}

/// Zylinder der Drehachse
pub fn cyl_of(r: &RotInfo) -> Cyl {
    Cyl::of(r)
}

/// Hilfe für Tests: Anzahl der Bewegungen
#[allow(dead_code)]
pub fn moves(p: &Program) -> usize {
    p.x0.len()
}

/// G-Code lesen wie simtab::build (Tests)
#[cfg(test)]
fn parse(text: &str) -> Program {
    crate::gcodesim::parse(text, &crate::gcodesim::Options::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_thickness_like_the_app() {
        // Ausschneiden: schmale Bahn auf der tiefsten Ebene → Unterseite = tiefste Ebene
        let p = parse("G0 Z5\nG0 X0 Y0\nG1 Z-6 F100\nG1 X100\nG1 Y100\nG1 X0\nG1 Y0\nG0 Z5\n");
        assert_eq!(auto_thickness(&p, 3.0), 6.0);
        // Tasche (Fläche ausgeräumt): Boden bleibt (+ max(1, 20 %))
        let mut t = String::from("G0 Z5\nG0 X0 Y0\nG1 Z-4 F100\n");
        for k in 0..20 {
            t += &format!("G1 X10 Y{}\nG1 X0 Y{}\n", k as f64 * 0.5, k as f64 * 0.5 + 0.25);
        }
        let p = parse(&t);
        assert_eq!(auto_thickness(&p, 3.0), 5.0);
        // nichts gefräst: mindestens 1 mm
        assert_eq!(auto_thickness(&parse("G0 X5\n"), 3.0), 1.0);
    }

    #[test]
    fn tools_from_comments_and_library() {
        let lib = vec![json!({ "id": "a", "name": "Flat 6mm", "type": "endmill", "diameter": 6 }), json!({ "id": "b", "name": "V 90", "type": "vbit", "diameter": 6, "angle": 90 })];
        let lines = ["(Flat 6mm)", "G1 X1", "M6 T2", "(D=3.175)", "G1 X2", "M6 T3", "G1 X3"];
        let t = carve_tools(&lines, &lib, Some(1), &[]);
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].as_ref().unwrap()["id"], json!("a"));
        assert_eq!(t[1].as_ref().unwrap()["diameter"], json!(3.175));
        // ohne Angabe: der vorige Fräser
        assert_eq!(t[2], t[1]);
        // nichts gefunden am Anfang: das gewählte Werkzeug
        let t = carve_tools(&["G1 X1"], &lib, Some(1), &[]);
        assert_eq!(t[0].as_ref().unwrap()["id"], json!("b"));
    }

    #[test]
    fn carving_runs_to_the_end_and_back() {
        let text = "G21\nG0 Z5\nG0 X10 Y10\nG1 Z-3 F300\nG1 X40\nG1 Y40\nG0 Z5\nG0 X60 Y60\nG1 Z-2\nG0 Z5\n";
        let p = parse(text);
        let lines: Vec<&str> = text.split('\n').collect();
        let i = SetupIn { mode: "mill", lines: &lines, tool_lib: &[json!({ "id": "a", "name": "E3", "type": "endmill", "diameter": 3 })], tool_active: Some(0), tpls: &[],
            plate: [0.0, 0.0, 300.0, 300.0, 0.0], two_sided: None, skin_stock: None, layer_thick: None, cut_thick: None, cut_kerf: None, s_max: None, look: look(None, false) };
        let s = setup(&p, None, &i).unwrap();
        assert_eq!(s.kind, "mill");
        let cp = Arc::new(carve_prog(&p, text, None));
        let o = opts(&s, s.auto);
        // dasselbe Ergebnis wie simcarve::run der App (Zusammenfassung des Fensters)
        let mut live = Live::create(cp.clone(), &o).unwrap();
        live.run_to(cp.n, 0.0);
        let deepest = live.h.iter().cloned().fold(f32::INFINITY, f32::min);
        assert!(deepest <= -2.9, "{deepest}");
        // im eigenen Faden
        let mut c = Carver::start(cp.clone(), o, None, None).unwrap();
        c.set_target(cp.n, 0.0);
        let t0 = Instant::now();
        loop {
            if let Some(sn) = c.snap() {
                if sn.version > 0 && !c.busy().0 {
                    let low = sn.v.iter().cloned().fold(f32::INFINITY, f32::min);
                    assert!(low <= -2.9);
                    let m = Mesh::build(&sn, &look(None, false));
                    assert!(!m.quads.is_empty());
                    break;
                }
            }
            assert!(t0.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
        // zurück an den Anfang: nichts gefräst
        c.set_target(0, 0.0);
        let t0 = Instant::now();
        loop {
            if let Some(sn) = c.snap() {
                if !c.busy().0 && sn.v.iter().all(|v| *v >= 0.0) {
                    break;
                }
            }
            assert!(t0.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn rotary_wraps_a_axis_programs() {
        let rot = json!({ "on": false, "axis": "a", "kind": "chuck", "diameter": 40, "rollerDia": 30, "mmPerRot": 100, "along": "x", "reverse": false,
            "shape": "round", "width": 30, "height": 30, "sides": 6, "flats": 30, "d0": 60, "d1": 30, "coneLen": 100 });
        let plan = rot_plan(&rot, "mill", false).unwrap();
        assert_eq!(plan.r, 20.0);
        assert!(!plan.surface);
        let p = parse("G0 Z5\nG1 Z-1 F100\nG1 X10 A90\n");
        assert!(p.a.is_some());
        let (w, info) = wrap(p, Some(&plan));
        let info = info.unwrap();
        assert_eq!((info.a_min, info.a_max), (0.0, 90.0));
        // gewickelt: der Weg um 90° liegt jetzt neben der Achse (y ≠ 0)
        assert!(w.x0.len() > 1);
        assert!(w.bounds[4] > 10.0);
        // ohne A und nicht als Zeichnung: unverändert
        let (_, none) = wrap(parse("G1 X5\n"), Some(&plan));
        assert!(none.is_none());
    }

    #[test]
    fn looks_like_the_app() {
        let l = look(None, false);
        assert_eq!(l.base, [232.0 / 255.0, 211.0 / 255.0, 176.0 / 255.0]);
        assert_eq!(l.darken, 1.0);
        let st = look(Some("birch"), true);
        assert_eq!(st.base, [128.0 / 255.0, 132.0 / 255.0, 138.0 / 255.0]);
        assert_eq!(st.darken, 0.15);
    }
}
