//! MATERIAL IN DER SIMULATION DES PROBESTÜCKS – wie die Material-Ansicht der App (src-ui/simw.rs rebuild_carve,
//! src/sim/simCarve.ts LiveCarve, gezeichnet von src-ui/simmat.rs):
//! - Abtrag/Brandspur/Schnittspalt rechnet `simcarve.rs` der App (hier unverändert eingebunden, mit seinen Zwillings-Tests
//!   gegen simCarve.ts), in einem eigenen Faden: vorwärts bis zur Stelle der Simulation, rückwärts von vorn,
//! - Fräser je Abschnitt aus den Kommentaren (`carvetools.rs` der App, Bibliothek wie carveTools in simulation.ts),
//! - Materialdicke ohne Angabe wie auto_thickness in src-ui/simw.rs (hier abgeschrieben, Test unten), Rohteil-Dicke,
//!   zweiseitig, Zwiebelhaut, Laser-Ebene / Plasma-Schnitt,
//! - Drehachse: die Bahnen werden mit `rotarysim.rs` der App um das Teil gewickelt (finishSim in simulation.ts),
//! - Aussehen: Birke (Laser/Fräse) bzw. Stahlblech (Plasma) oder die gewählte Material-Ansicht (core/src/mattable.rs).
//! Gezeichnet wird ein verkleinertes Raster mit geglätteten Rändern wie die App (stockmesh.rs) – auf der Grafikkarte mit
//! Tiefenpuffer und Maserung des Materials (mesh3d.rs), sonst von hinten nach vorn gemalt. Die Zahlen (Raster, Warnungen) sind die der App.
//! Nur Anzeige – nichts geht an die Maschine.
use crate::cutedge::Cuts;
use crate::cutfield::{self, Field, Map};
use crate::gcodesim::{hypot2, Program, MOVE_CUT};
use crate::rotarystock::{self, RotaryStock};
use crate::rotarysim;
use crate::simcarve::{self, Live, Opts, PlateStock, ToolGeom};
use crate::{carvetools, jobtext, jsmath};
use eframe::egui;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// so viele Zellen hat das gezeigte Raster höchstens je Seite (flach gefräst). Schräge Flächen (Relief) brauchen überall
/// Dreiecke: sind es mehr als TILTED_MAX Zellen, gilt SHOW_LOW. Das Licht kommt in beiden Fällen aus dem vollen Raster
const SHOW_MAX: usize = 1024;
const SHOW_LOW: usize = 640;
/// mit V-Fräser oder Kugel zählt jede Zelle an der Schräge: lange Platten dürfen feiner sein, insgesamt aber nicht mehr Zellen
const SHOW_FINE: usize = 2048;
const CELLS_MAX: usize = 1_100_000;
const TILTED_MAX: usize = 420_000;
/// Schwelle „durchgeschnitten“ beim Plasma (PLASMA_CUT × 0,99 in simCarveGlRust.ts)
const PLASMA_CUT: f64 = 100.0 * 0.99;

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
        x0: p.x0.to_vec(),
        y0: p.y0.to_vec(),
        z0: p.z0.to_vec(),
        x1: p.x1.to_vec(),
        y1: p.y1.to_vec(),
        z1: p.z1.to_vec(),
        a0: p.a.as_ref().map(|a| a.0.clone()),
        a1: p.a.as_ref().map(|a| a.1.clone()),
        kind: p.kind.to_vec(),
        line: p.line.to_vec(),
        t0: p.t0.to_vec(),
        dur: p.dur.to_vec(),
        dur_plain: p.dur_plain.as_ref().map(|d| d.to_vec()),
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
        x0: w.x0.into(),
        y0: w.y0.into(),
        z0: w.z0.into(),
        x1: w.x1.into(),
        y1: w.y1.into(),
        z1: w.z1.into(),
        kind: w.kind.into(),
        line: w.line.into(),
        t0: w.t0.into(),
        dur: w.dur.into(),
        dur_plain: w.dur_plain.map(Into::into),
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
    RotaryStock { shape: "round".into(), diameter: 2.0 * r, width: 0.0, height: 0.0, sides: 4.0, flats: 0.0, d0: 0.0, d1: 0.0, cone_len: 1.0, around: false, corner: None }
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
    /// Spannmutter der Maschine (stickout.rs)
    pub nut: crate::stickout::Nut,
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
        for t in tools.iter_mut().flatten() {
            *t = crate::stickout::with_nut(t, &i.nut);
        }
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
pub fn carve_prog(p: &Program, text: &Arc<String>, rot: Option<&RotInfo>) -> simcarve::Prog {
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
        lines: simcarve::Lines(text.clone()),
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
    /// Laser/Plasma auf einer flachen Platte: Abstand zum Schnitt (cutfield.rs)
    pub plate: Option<Field>,
    /// Karte fürs Licht bzw. den Brand (cutfield.rs)
    pub map: Option<Arc<Map>>,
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
    /// Anfang, Ende, Abstand zur Achse, Winkel (rad)
    pub faces: Vec<[f64; 4]>,
    /// eckig: Radius der Ecken, wenn Schnitte um sie herum laufen (sonst 0)
    pub bend: f64,
    pub shape: String,
}

impl Cyl {
    fn of(r: &RotInfo) -> Cyl {
        let st = &r.stock;
        let fs = if rotarystock::is_prism(st) { rotarystock::faces(st) } else { vec![] };
        let per = rotarystock::perimeter(st);
        let rev = if st.shape == "cone" { [st.d0 / 2.0, st.d1 / 2.0, st.cone_len, per / (2.0 * std::f64::consts::PI)] } else { [r.r, r.r, 1.0, r.r] };
        Cyl { r: r.r, along_y: r.along_y, body: if fs.is_empty() { 1 } else { 2 }, per, rev, faces: fs.iter().map(|f| [f.start, f.end, f.apothem, f.angle.to_radians()]).collect(), bend: rotarystock::bend(st), shape: st.shape.clone() }
    }
}

pub(crate) fn downsample(l: &Live, kind: u8, cyl: Option<&Cyl>, field: Option<&Field>, version: u64) -> Snap {
    let tilted = |s: &Snap| {
        let mut n = 0;
        for bj in (0..s.ny).step_by(8) {
            for bi in (0..s.nx).step_by(8) {
                let z = s.v[bj * s.nx + bi];
                let (ei, ej) = ((bi + 8).min(s.nx), (bj + 8).min(s.ny));
                if (bj..ej).any(|j| s.v[j * s.nx + bi..j * s.nx + ei].iter().any(|v| *v != z)) {
                    n += (ei - bi) * (ej - bj);
                }
            }
        }
        n
    };
    let mut s = if kind != 0 || cyl.is_some() {
        shrink(l, kind, cyl, SHOW_LOW, version)
    } else {
        let sloped = l.cutters().iter().any(|(f, _)| !matches!(f, crate::carvesim::Profile::Flat { .. }));
        let mut most = SHOW_MAX;
        while sloped && most < SHOW_FINE {
            let d = l.nx.max(l.ny).div_ceil(most + 256);
            if l.nx.div_ceil(d) * l.ny.div_ceil(d) > CELLS_MAX {
                break;
            }
            most += 256;
        }
        let mut s = shrink(l, kind, cyl, most, version);
        for next in [SHOW_MAX, SHOW_LOW] {
            if tilted(&s) <= TILTED_MAX {
                break;
            }
            if next < most {
                s = shrink(l, kind, cyl, next, version);
            }
        }
        s
    };
    if cyl.is_none() {
        s.map = Some(Arc::new(match (kind, field) {
            (2, Some(f)) => cutfield::plasma_map(f),
            (1, _) => cutfield::laser_map(l),
            _ => cutfield::mill_map(l),
        }));
        s.plate = field.cloned();
    }
    s
}

fn shrink(l: &Live, kind: u8, cyl: Option<&Cyl>, most: usize, version: u64) -> Snap {
    let d = l.nx.max(l.ny).div_ceil(most).max(1);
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
    Snap { kind, nx, ny, x0: l.x0, y0: l.y0, cell: l.cell * d as f64, t: l.t, cut, v, full: (l.nx, l.ny, l.cell), warnings: l.warnings.clone(), cyl: cyl.cloned(), plate: None, map: None, version }
}

/// Rechnet im eigenen Faden bis zur verlangten Stelle; das Fenster holt den letzten Stand ab
pub struct Carver {
    tx: mpsc::Sender<(usize, f64)>,
    /// Schnittansicht (simcut.rs): gilt fürs nächste Netz
    section: Arc<Mutex<Option<crate::simcut::Section>>>,
    out: Arc<Mutex<Option<(Arc<Snap>, Arc<Mesh>)>>>,
    busy: Arc<AtomicBool>,
    progress: Arc<Mutex<f64>>,
    stop: Arc<AtomicBool>,
    /// folgt dem laufenden Job: zwischen zwei Netzen ruhen (`rest`)
    calm: Arc<AtomicBool>,
    /// Ruhe sofort beenden (andere Schnittebene)
    hurry: Arc<AtomicBool>,
    last: Option<(usize, f64)>,
}

/// Pause nach einem Netz, das `cost` gedauert hat. Beim Abspielen kurz, damit es flüssig aussieht. Hinter dem laufenden
/// Job her (`calm`) höchstens ein Viertel der Zeit rechnen: dort geht es langsam voran, oft stundenlang, und der Rechner
/// soll nebenbei den Job schicken
fn rest(cost: Duration, calm: bool) -> Duration {
    if calm {
        (cost * 3).clamp(Duration::from_millis(150), Duration::from_secs(1))
    } else {
        (cost / 2).min(Duration::from_millis(80))
    }
}

impl Drop for Carver {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Carver {
    /// None = nichts zu fräsen (LiveCarve.create gab nichts)
    pub fn start(p: Arc<simcarve::Prog>, o: Opts, cyl: Option<Cyl>, look: Look, ctx: Option<egui::Context>) -> Option<Carver> {
        let create = |p: &Arc<simcarve::Prog>, o: &Opts| -> Option<Live> {
            let mut l = Live::create(p.clone(), o)?;
            l.set_fine(true);
            Some(l)
        };
        let first = create(&p, &o)?;
        let kind = match o.kind.as_deref() {
            Some("laser") => 1u8,
            Some("plasma") => 2,
            _ => 0,
        };
        let (tx, rx) = mpsc::channel::<(usize, f64)>();
        let mut field = (kind != 0 && cyl.is_none()).then(|| {
            let spot = if kind == 2 { o.kerf.unwrap_or(1.5) } else { o.beam.unwrap_or(0.15) } / 2.0;
            Field::new(&first, kind == 2, spot)
        });
        // Fräse: die Bahnen selbst, für genaue Kanten
        let mut cuts = (kind == 0 && cyl.is_none()).then(|| Cuts::new(&first, first.cell * first.nx.max(first.ny).div_ceil(SHOW_LOW).max(1) as f64));
        let out = Arc::new(Mutex::new(None));
        let busy = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new(0.0));
        let stop = Arc::new(AtomicBool::new(false));
        let (calm, hurry) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (o2, b2, p2, s2) = (out.clone(), busy.clone(), progress.clone(), stop.clone());
        let (c2, h2) = (calm.clone(), hurry.clone());
        let section = Arc::new(Mutex::new(None::<crate::simcut::Section>));
        let sec = section.clone();
        let n = p.n;
        let spawned = std::thread::Builder::new().name("sim-carve".into()).spawn(move || {
            let mut live = first;
            let mut at = (0usize, 0.0f64);
            let mut version = 0u64;
            // Raster verkleinern und Netz bauen gehört hierher, damit das Fenster flüssig bleibt. Ergebnis: Dauer
            let publish = |l: &Live, f: Option<&Field>, q: Option<&Cuts>, v: u64| {
                let t0 = Instant::now();
                let mut s = downsample(l, kind, cyl.as_ref(), f, v);
                if let Some(c) = sec.lock().ok().and_then(|g| *g) {
                    s = c.cut(s);
                }
                let m = Mesh::build_exact(&s, &look, q);
                if std::env::var_os("CNC_NATIVE_TIMES").is_some() {
                    eprintln!("material {v}: {:.0} ms, {} x {} of {} x {}", t0.elapsed().as_secs_f64() * 1e3, s.nx, s.ny, l.nx, l.ny);
                }
                if let Ok(mut g) = o2.lock() {
                    *g = Some((Arc::new(s), Arc::new(m)));
                }
                if let Some(c) = &ctx {
                    c.request_repaint();
                }
                t0.elapsed()
            };
            let mut cost = publish(&live, field.as_ref(), cuts.as_ref(), version);
            while let Ok(mut target) = rx.recv() {
                while let Ok(t) = rx.try_recv() {
                    target = t;
                }
                if s2.load(Ordering::Relaxed) {
                    return;
                }
                if target.0 < at.0 || (target.0 == at.0 && target.1 < at.1 - 1e-9) {
                    let Some(l) = create(&p, &o) else { return };
                    live = l;
                    at = (0, 0.0);
                    if let Some(f) = &mut field {
                        f.clear();
                    }
                    if let Some(q) = &mut cuts {
                        q.clear();
                    }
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
                    if let Some(f) = &mut field {
                        f.advance(&live, &p, kind == 2, at, step);
                    }
                    if let Some(q) = &mut cuts {
                        q.advance(&live, &p, at, step);
                    }
                    at = step;
                    if let Ok(mut g) = p2.lock() {
                        *g = if target.0 == 0 { 1.0 } else { at.0 as f64 / target.0.max(1) as f64 };
                    }
                    if at == target {
                        break;
                    }
                    if shown.elapsed() > Duration::from_millis(150).max(cost * 3) {
                        version += 1;
                        cost = publish(&live, field.as_ref(), cuts.as_ref(), version);
                        shown = Instant::now();
                    }
                    if let Ok(t) = rx.try_recv() {
                        let mut t = t;
                        while let Ok(x) = rx.try_recv() {
                            t = x;
                        }
                        if t.0 < at.0 || (t.0 == at.0 && t.1 < at.1 - 1e-9) {
                            let Some(l) = create(&p, &o) else { return };
                            live = l;
                            at = (0, 0.0);
                            if let Some(f) = &mut field {
                                f.clear();
                            }
                            if let Some(q) = &mut cuts {
                                q.clear();
                            }
                        }
                        target = t;
                    }
                }
                let _ = n;
                version += 1;
                cost = publish(&live, field.as_ref(), cuts.as_ref(), version);
                b2.store(false, Ordering::Relaxed);
                // nicht ohne Pause rechnen (alte Rechner); in kleinen Stücken, damit sie gleich endet, wenn der Job fertig ist
                let t0 = Instant::now();
                while let Some(left) = rest(cost, c2.load(Ordering::Relaxed)).checked_sub(t0.elapsed()).filter(|d| !d.is_zero()) {
                    if s2.load(Ordering::Relaxed) || h2.swap(false, Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(left.min(Duration::from_millis(20)));
                }
            }
        });
        spawned.ok()?;
        Some(Carver { tx, section, out, busy, progress, stop, calm, hurry, last: None })
    }

    /// jedes Bild: folgt die Ansicht gerade dem laufenden Job?
    pub fn set_calm(&self, on: bool) {
        self.calm.store(on, Ordering::Relaxed);
    }

    /// Abtrag bis Bewegung i zum Anteil u (i = n: alles)
    pub fn set_target(&mut self, i: usize, u: f64) {
        if self.last == Some((i, u)) {
            return;
        }
        self.last = Some((i, u));
        let _ = self.tx.send((i, u));
    }

    /// an dieser Ebene aufschneiden (None = ganzes Teil); rechnet nur das Netz neu
    pub fn set_section(&mut self, s: Option<crate::simcut::Section>) {
        if let Ok(mut g) = self.section.lock() {
            *g = s;
        }
        self.hurry.store(true, Ordering::Relaxed);
        if let Some(t) = self.last {
            let _ = self.tx.send(t);
        }
    }

    #[cfg(test)]
    pub fn snap(&self) -> Option<Arc<Snap>> {
        self.both().map(|b| b.0)
    }

    /// letzter Stand und sein Netz
    pub fn both(&self) -> Option<(Arc<Snap>, Arc<Mesh>)> {
        self.out.lock().ok().and_then(|g| g.clone())
    }

    /// (rechnet gerade, Fortschritt 0…1)
    pub fn busy(&self) -> (bool, f64) {
        (self.busy.load(Ordering::Relaxed), self.progress.lock().map(|g| *g).unwrap_or(0.0))
    }
}

// ------------------------------------------------------------------ Zeichnen

/// Netz eines Stands: stockmesh.rs (Ecken je Rasterpunkt, geglättete Ränder wie die App)
pub use crate::stockmesh::Mesh;

/// Legende (update_carve_ui): Rohteil-Größe bzw. Rundteil / Körper
pub fn legend(s: &Snap, tx: &crate::texts::Texts) -> String {
        let along = jsmath::to_fixed(s.full.0 as f64 * s.full.2, 0);
    match &s.cyl {
        Some(c) if c.shape == "round" => tx.tv("sim.stockCyl", &[("d", jsmath::to_fixed(c.r * 2.0, 1)), ("l", along)]),
        Some(c) => tx.tv("sim.stockBody", &[("name", tx.t(&format!("rot.shape.{}", c.shape))), ("l", along)]),
        None => tx.tv("sim.stockSize", &[("w", along), ("h", jsmath::to_fixed(s.full.1 as f64 * s.full.2, 0)), ("t", jsmath::to_fixed(s.t, 1))]),
    }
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
        let i = SetupIn { mode: "mill", lines: &lines, tool_lib: &[json!({ "id": "a", "name": "E3", "type": "endmill", "diameter": 3 })], tool_active: Some(0), nut: Default::default(), tpls: &[],
            plate: [0.0, 0.0, 300.0, 300.0, 0.0], two_sided: None, skin_stock: None, layer_thick: None, cut_thick: None, cut_kerf: None, s_max: None, look: look(None, false) };
        let s = setup(&p, None, &i).unwrap();
        assert_eq!(s.kind, "mill");
        let cp = Arc::new(carve_prog(&p, &Arc::new(text.to_string()), None));
        let o = opts(&s, s.auto);
        // dasselbe Ergebnis wie simcarve::run der App (Zusammenfassung des Fensters)
        let mut live = Live::create(cp.clone(), &o).unwrap();
        live.run_to(cp.n, 0.0);
        let deepest = live.h.iter().cloned().fold(f32::INFINITY, f32::min);
        assert!(deepest <= -2.9, "{deepest}");
        // im eigenen Faden
        let mut c = Carver::start(cp.clone(), o, None, look(None, false), None).unwrap();
        c.set_target(cp.n, 0.0);
        let t0 = Instant::now();
        loop {
            if let Some(sn) = c.snap() {
                if sn.version > 0 && !c.busy().0 {
                    let low = sn.v.iter().cloned().fold(f32::INFINITY, f32::min);
                    assert!(low <= -2.9);
                    let m = Mesh::build(&sn, &look(None, false));
                    assert!(m.counts().0 > 0);
                    break;
                }
            }
            assert!(t0.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
        // zurück an den Anfang: nichts gefräst – auch mit langer Pause hinter dem laufenden Job
        c.set_calm(true);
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

    /// beim Abspielen wie immer, hinter dem laufenden Job höchstens ein Viertel der Zeit und nie über 1 s Pause
    #[test]
    fn the_material_rests_while_it_follows_a_job() {
        let ms = Duration::from_millis;
        assert_eq!([10, 100, 900].map(|c| rest(ms(c), false)), [ms(5), ms(50), ms(80)]);
        assert_eq!([10, 100, 900].map(|c| rest(ms(c), true)), [ms(150), ms(300), ms(1000)]);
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

    /// eckiges Rohteil der Drehachse: Jede Stelle des Bands liegt auf dem Umriss, auf der richtigen Fläche – auch an runden Ecken
    #[test]
    fn a_square_part_has_its_faces_in_the_right_place() {
        for (around, along_y) in [(false, false), (false, true), (true, false), (true, true)] {
            let stock: crate::rotarystock::RotaryStock = serde_json::from_value(json!({ "shape": "rect", "width": 40, "height": 20, "around": around, "corner": 3 })).unwrap();
            let info = RotInfo { r: 10.0, along_y, stock: stock.clone(), flat: [0.0; 6], a_min: 0.0, a_max: 0.0, face: None, theta: None, raster: None };
            let s = Snap { kind: 0, nx: 4, ny: 4, x0: 0.0, y0: 0.0, cell: 0.25, t: 3.0, cut: 0.0, v: vec![0.0; 16], full: (4, 4, 0.25), warnings: vec![], cyl: Some(cyl_of(&info)), plate: None, map: None, version: 1 };
            let spot = |u: f64, z: f64| {
                let p = crate::stockmesh::world(&s, 0.0, u / s.cell - 0.5, z);
                // Fläche 2 liegt auf der Seite, zu der die Achse quer dazu wächst
                [if along_y { p[0] } else { p[1] } as f64, p[2] as f64 + 10.0]
            };
            let fs = crate::rotarystock::faces(&stock);
            for (f, [y, z]) in fs.iter().zip([[0.0, 1.0], [1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]]) {
                let (p, q) = (spot(f.center, 0.0), spot(f.center, -2.0));
                assert!((p[0] - y * f.apothem).abs() < 1e-4 && (p[1] - z * f.apothem).abs() < 1e-4, "{around} {along_y} {p:?}");
                assert!((p[0] - q[0] - 2.0 * y).abs() < 1e-4 && (p[1] - q[1] - 2.0 * z).abs() < 1e-4);
            }
            let all = crate::rotarystock::perimeter(&stock);
            for i in 0..500 {
                let (p, q) = (spot(all * i as f64 / 500.0, 0.0), spot(all * (i + 1) as f64 / 500.0, 0.0));
                let r = crate::rotarystock::surface_radius(&stock, &fs, 0.0, p[0].atan2(p[1]));
                assert!((p[0].hypot(p[1]) - r).abs() < 1e-3, "{i}: {p:?} {r}");
                // ohne Sprung und überall gleich weit
                assert!((p[0] - q[0]).hypot(p[1] - q[1]) < all / 500.0 + 1e-3, "{i}");
            }
        }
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
