//! RECHEN-MODULE ALS WEBASSEMBLY (für das Fenster, siehe src/wasm/rustNow.ts)
//!
//! Bindet dieselben Dateien wie die App ein (src-tauri/src) – es gibt keine zweite Fassung der Rechnungen. Nur Module ohne
//! Zeit, Dateien, Threads oder Netz. Aufruf: Befehlsname + Auftrag als JSON-Text hinein, Antwort als JSON-Text heraus
//! ({"ok": …} oder {"err": "…"}). Der Speicher wird über wasm_alloc/wasm_free geteilt; die Antwort liegt bis zum
//! nächsten Aufruf bereit (wasm_out_ptr/wasm_out_len). Ein Absturz (panic) wird im Fenster als Fehler gefangen; das
//! Fenster rechnet dann selbst.
#![allow(dead_code, clippy::all)]

#[path = "../src-tauri/src/jsmath.rs"] pub mod jsmath;
#[path = "../src-tauri/src/gcodesim.rs"] pub mod gcodesim;
#[path = "../src-tauri/src/gcodelint.rs"] pub mod gcodelint;
#[path = "../src-tauri/src/importdxf.rs"] pub mod importdxf;
#[path = "../src-tauri/src/importplt.rs"] pub mod importplt;
#[path = "../src-tauri/src/importsvg.rs"] pub mod importsvg;
#[path = "../src-tauri/src/shapes.rs"] pub mod shapes;
#[path = "../src-tauri/src/trim.rs"] pub mod trim;
#[path = "../src-tauri/src/twosided.rs"] pub mod twosided;
#[path = "../src-tauri/src/units.rs"] pub mod units;
#[path = "../src-tauri/src/snapgeom.rs"] pub mod snapgeom;
#[path = "../src-tauri/src/sketchsolve.rs"] pub mod sketchsolve;
#[path = "../src-tauri/src/inputs.rs"] pub mod inputs;
#[path = "../src-tauri/src/editmath.rs"] pub mod editmath;
#[path = "../src-tauri/src/linkedcopies.rs"] pub mod linkedcopies;
#[path = "../src-tauri/src/singleline.rs"] pub mod singleline;
#[path = "../src-tauri/src/polyclip.rs"] pub mod polyclip;
#[path = "../src-tauri/src/layercuts.rs"] pub mod layercuts;
#[path = "../src-tauri/src/cutdata.rs"] pub mod cutdata;
#[path = "../src-tauri/src/halinfo.rs"] pub mod halinfo;
#[path = "../src-tauri/src/magazine.rs"] pub mod magazine;
#[path = "../src-tauri/src/places.rs"] pub mod places;
#[path = "../src-tauri/src/cameraoffset.rs"] pub mod cameraoffset;
#[path = "../src-tauri/src/heightmap.rs"] pub mod heightmap;
#[path = "../src-tauri/src/softlimits.rs"] pub mod softlimits;
#[path = "../src-tauri/src/xyprobe.rs"] pub mod xyprobe;
#[path = "../src-tauri/src/jogrules.rs"] pub mod jogrules;
#[path = "../src-tauri/src/rules.rs"] pub mod rules;
#[path = "../src-tauri/src/calcops.rs"] pub mod calcops;
#[path = "../src-tauri/src/cutplan.rs"] pub mod cutplan;
#[path = "../src-tauri/src/pathops.rs"] pub mod pathops;
#[path = "../src-tauri/src/setupsheet.rs"] pub mod setupsheet;
#[path = "../src-tauri/src/jobresume.rs"] pub mod jobresume;
#[path = "../src-tauri/src/lathe.rs"] pub mod lathe;
#[path = "../src-tauri/src/lathesim.rs"] pub mod lathesim;

use serde_json::{json, Value};
use std::collections::HashMap;

fn parse<T: serde::de::DeserializeOwned>(v: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(v.get(key).cloned().unwrap_or(Value::Null)).map_err(|e| format!("{key}: {e}"))
}

/// Dieselben Befehle wie in der App (lib.rs), gleiche Namen und Argumente
fn dispatch(cmd: &str, a: &Value) -> Result<Value, String> {
    Ok(match cmd {
        "snap_check" => snapgeom::run(&parse(a, "job")?),
        "inputs_check" => inputs::run(&parse(a, "job")?),
        "edit_math_check" => editmath::run(&parse(a, "job")?),
        "link_check" => linkedcopies::run(&parse(a, "job")?)?,
        "units_check" => {
            let calls: Vec<Vec<Value>> = parse(a, "calls")?;
            json!(calls.iter().map(|c| units::call(c)).collect::<Vec<_>>())
        }
        "single_line_check" => singleline::traced_json(&singleline::trace(&parse(a, "p")?)),
        "sketch_solve" => {
            let shapes: sketchsolve::Shapes = parse(a, "shapes")?;
            let cons: Vec<sketchsolve::GCon> = parse(a, "cons")?;
            let weights: HashMap<String, Vec<f64>> = parse(a, "weights")?;
            json!(sketchsolve::solve(&shapes, &cons, &weights, 60))
        }
        "sketch_freedom" => {
            let shapes: sketchsolve::Shapes = parse(a, "shapes")?;
            let cons: Vec<sketchsolve::GCon> = parse(a, "cons")?;
            let circles: Vec<String> = parse(a, "circles")?;
            json!(sketchsolve::freedom(&shapes, &cons, &circles))
        }
        "layer_cuts_check" => layercuts::run(&parse(a, "job")?),
        "cut_data_check" => cutdata::run(&parse(a, "job")?),
        "hal_info_check" => halinfo::run(&parse(a, "job")?),
        "calc_check" => calcops::run(&parse(a, "job")?),
        "plan_check" => json!(cutplan::run(&parse(a, "job")?)),
        "path_op_check" => pathops::run(&parse(a, "job")?),
        "job_resume_check" => jobresume::run(&parse(a, "job")?),
        "import_svg" => json!(importsvg::run(&importsvg::Job { paths: parse(a, "paths")?, transforms: parse(a, "transforms")? })),
        "places_check" => places::run(&parse(a, "job")?),
        "two_sided" => twosided::run(&parse(a, "job")?),
        "gcode_lint_check" => gcodelint::run(&parse(a, "job")?),
        "two_sided_clean" => json!(twosided::clean_setup(a.get("raw").unwrap_or(&Value::Null))),
        "magazine_clean" => json!(magazine::clean_magazine(a.get("raw").unwrap_or(&Value::Null))),
        "magazine_forget" => {
            let prev: magazine::Magazine = parse(a, "prev")?;
            json!(magazine::forget_tests(&prev, &magazine::clean_magazine(a.get("raw").unwrap_or(&Value::Null))))
        }
        "rules_check" => {
            let calls: Vec<Vec<Value>> = parse(a, "calls")?;
            json!(calls.iter().map(|c| rules::call(c)).collect::<Vec<_>>())
        }
        "jog_rules_check" => {
            let calls: Vec<Vec<Value>> = parse(a, "calls")?;
            json!(calls.iter().map(|c| jogrules::call(c)).collect::<Vec<_>>())
        }
        "camera_offset_check" => {
            let calls: Vec<Vec<Value>> = parse(a, "calls")?;
            json!(calls.iter().map(|c| cameraoffset::call(c)).collect::<Vec<_>>())
        }
        "height_map_check" => heightmap::run(&parse(a, "job")?),
        "soft_limits" => {
            let text: String = parse(a, "text")?;
            let lines: Vec<String> = text.split('\n').map(String::from).collect();
            let ext = softlimits::scan_job_extents(&lines, &parse(a, "start")?);
            let res = softlimits::check_limits(&ext, &parse(a, "env")?);
            json!({ "ext": ext, "res": res })
        }
        "xy_probe_check" => {
            let log: Option<Vec<xyprobe::Call>> = parse(a, "log")?;
            xyprobe::run(&parse(a, "job")?, &log.unwrap_or_default())
        }
        _ => return Err(format!("unknown command {cmd}")),
    })
}

static mut OUT: Vec<u8> = Vec::new();

/// Speicher für einen Text des Fensters (wird nach dem Aufruf mit wasm_free zurückgegeben)
#[no_mangle]
pub extern "C" fn wasm_alloc(len: usize) -> *mut u8 {
    let mut v: Vec<u8> = Vec::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

#[no_mangle]
pub unsafe extern "C" fn wasm_free(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

/// Befehl ausführen; Rückgabe: Länge der Antwort (liegt bei wasm_out_ptr)
#[no_mangle]
pub unsafe extern "C" fn wasm_call(cmd_ptr: *const u8, cmd_len: usize, arg_ptr: *const u8, arg_len: usize) -> usize {
    let cmd = std::str::from_utf8(std::slice::from_raw_parts(cmd_ptr, cmd_len)).unwrap_or("");
    let args = std::slice::from_raw_parts(arg_ptr, arg_len);
    let out = match serde_json::from_slice::<Value>(args) {
        Ok(a) => match dispatch(cmd, &a) {
            Ok(v) => json!({ "ok": v }),
            Err(e) => json!({ "err": e }),
        },
        Err(e) => json!({ "err": format!("args: {e}") }),
    };
    let text = serde_json::to_vec(&out).unwrap_or_else(|_| b"{\"err\":\"answer\"}".to_vec());
    let o = &mut *std::ptr::addr_of_mut!(OUT);
    *o = text;
    o.len()
}

/// Befehle mit Rohdaten statt JSON (Zahlen bitgenau): polyclip = derselbe Aufbau wie polyclip_check in der App
fn dispatch_raw(cmd: &str, data: &[u8]) -> Result<Value, String> {
    match cmd {
        "polyclip" => polyclip::run_body(data),
        _ => Err(format!("unknown raw command {cmd}")),
    }
}

/// wie wasm_call, aber der Auftrag sind Rohdaten (Antwort weiter als JSON-Text)
#[no_mangle]
pub unsafe extern "C" fn wasm_call_raw(cmd_ptr: *const u8, cmd_len: usize, data_ptr: *const u8, data_len: usize) -> usize {
    let cmd = std::str::from_utf8(std::slice::from_raw_parts(cmd_ptr, cmd_len)).unwrap_or("");
    let data = std::slice::from_raw_parts(data_ptr, data_len);
    let out = match dispatch_raw(cmd, data) {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "err": e }),
    };
    let text = serde_json::to_vec(&out).unwrap_or_else(|_| b"{\"err\":\"answer\"}".to_vec());
    let o = &mut *std::ptr::addr_of_mut!(OUT);
    *o = text;
    o.len()
}

#[no_mangle]
pub unsafe extern "C" fn wasm_out_ptr() -> *const u8 {
    (*std::ptr::addr_of!(OUT)).as_ptr()
}

// ---------------------------------------------------------------------------------------------------------------------
// DREHBANK-SIMULATION ALS SITZUNG (lathesim.rs): einmal öffnen (Bewegungen, Werkzeuge, Rohteil), danach je Bild den Stand
// nach Bewegung i (Anteil frac) als Netze holen – wie LatheReplay + partMeshes in src/lathe/latheSim.ts. Es gibt genau
// eine Sitzung; eine neue ersetzt die alte. Die Netze gehen als Rohdaten zurück (je Netz: Anzahl Werte, Anzahl Indizes
// als u32, dann die Werte als f32 und die Indizes als u32, alles little endian).
// ---------------------------------------------------------------------------------------------------------------------

struct LatheSession {
    job: *mut lathesim::Job,
    replay: Option<lathesim::Replay<'static>>,
}
static mut LATHE: Option<LatheSession> = None;

unsafe fn lathe_drop() {
    if let Some(mut s) = (*std::ptr::addr_of_mut!(LATHE)).take() {
        s.replay = None; // erst die Simulation (sie leiht sich den Auftrag), dann den Auftrag
        drop(Box::from_raw(s.job));
    }
}

unsafe fn set_out(bytes: Vec<u8>) -> usize {
    let o = &mut *std::ptr::addr_of_mut!(OUT);
    *o = bytes;
    o.len()
}

/// Sitzung schließen (Speicher frei)
#[no_mangle]
pub unsafe extern "C" fn wasm_lathe_close() {
    lathe_drop();
}

/// Sitzung öffnen; Antwort als JSON: {"ok": {"grid": {z0, h, n}, "warnings": [Zeile …]}} oder {"err": …}
#[no_mangle]
pub unsafe extern "C" fn wasm_lathe_open(ptr: *const u8, len: usize) -> usize {
    lathe_drop();
    let out = match serde_json::from_slice::<lathesim::Job>(std::slice::from_raw_parts(ptr, len)) {
        Ok(job) => {
            let p = Box::into_raw(Box::new(job));
            let j: &'static lathesim::Job = &*p;
            let r = lathesim::Replay::new(&j.moves, &j.tools, j.stock);
            let v = json!({ "ok": { "grid": { "z0": r.g.z0, "h": r.g.h, "n": r.g.n }, "warnings": r.warnings } });
            *std::ptr::addr_of_mut!(LATHE) = Some(LatheSession { job: p, replay: Some(r) });
            v
        }
        Err(e) => json!({ "err": format!("job: {e}") }),
    };
    set_out(serde_json::to_vec(&out).unwrap_or_else(|_| b"{\"err\":\"answer\"}".to_vec()))
}

/// Stand nach Bewegung i (Anteil frac; i < 0 = Anfang) als drei Netze (Rohteil, Fertiges, Schnittfläche). 0 = keine Sitzung
#[no_mangle]
pub unsafe extern "C" fn wasm_lathe_frame(i: f64, frac: f64, cut: u32, seg: f64) -> usize {
    let Some(s) = (*std::ptr::addr_of_mut!(LATHE)).as_mut() else { return set_out(Vec::new()) };
    let (Some(r), job) = (s.replay.as_mut(), &*s.job) else { return set_out(Vec::new()) };
    r.set_target(i as i64, frac);
    let (a, b, c) = lathesim::part_meshes(&r.s, &r.bore, &r.g, job.stock.r, cut != 0, seg);
    let mut out: Vec<u8> = Vec::with_capacity(24 + 4 * (a.0.len() + a.1.len() + b.0.len() + b.1.len() + c.0.len() + c.1.len()));
    for t in [&a, &b, &c] {
        out.extend_from_slice(&(t.0.len() as u32).to_le_bytes());
        out.extend_from_slice(&(t.1.len() as u32).to_le_bytes());
    }
    for t in [&a, &b, &c] {
        for v in &t.0 {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in &t.1 {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    set_out(out)
}
