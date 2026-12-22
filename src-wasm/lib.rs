//! RECHEN-MODULE ALS WEBASSEMBLY (für das Fenster, siehe src/wasm/rustNow.ts)
//!
//! Bindet dieselben Dateien wie die App ein (src-tauri/src) – es gibt keine zweite Fassung der Rechnungen. Nur Module ohne
//! Zeit, Dateien, Threads oder Netz. Aufruf: Befehlsname + Auftrag als JSON-Text hinein, Antwort als JSON-Text heraus
//! ({"ok": …} oder {"err": "…"}). Der Speicher wird über wasm_alloc/wasm_free geteilt; die Antwort liegt bis zum
//! nächsten Aufruf bereit (wasm_out_ptr/wasm_out_len). Ein Absturz (panic) wird im Fenster als Fehler gefangen; das
//! Fenster rechnet dann selbst.
#![allow(dead_code, clippy::all)]

// Fräsergebnis als Netz mit glattem Rand – nur fürs Fenster (3D-Ansicht), darum hier und nicht in src-tauri/src
pub mod carvemesh;
pub mod carvescene;
pub mod partsmesh;
pub mod stlshade;
pub mod imgextra;
pub mod shellout;
pub mod toolprofile;
pub mod toolsvg;
pub mod gcode3d;
pub mod facing;
pub mod wifiplan;
pub mod importjoin;
pub mod serialtext;
pub mod carvetools;
pub mod toolnote;
pub mod laserfire;
pub mod rightpanel;
pub mod tcfloat;
pub mod vfdui;
pub mod gamepadui;
pub mod panels;
pub mod layerdlg;
pub mod smalldlg;
pub mod mattable;
pub mod connlist;
pub mod latheset;
pub mod plotset;
pub mod shapelib;
pub mod tables;
pub mod icons;
pub mod profiles;
pub mod fonttable;
pub mod posts;
pub mod lathepresets;
pub mod laserpresets;
pub mod plasmapresets;
pub mod nameicons;
pub mod gcoderef;
pub mod emojimap;
pub mod tcread;
pub mod camwin;
pub mod zipread;
pub mod svgdoc;
pub mod nodedefs;
pub mod noderules;
pub mod nestprep;
pub mod millmode;

#[path = "../src-tauri/src/jsmath.rs"] pub mod jsmath;
#[path = "../src-tauri/src/gcodesim.rs"] pub mod gcodesim;
#[path = "../src-tauri/src/gcodelint.rs"] pub mod gcodelint;
#[path = "../src-tauri/src/importdxf.rs"] pub mod importdxf;
#[path = "../src-tauri/src/importplt.rs"] pub mod importplt;
#[path = "../src-tauri/src/importsvg.rs"] pub mod importsvg;
#[path = "../src-tauri/src/meshimport.rs"] pub mod meshimport;
#[path = "../src-tauri/src/shapes.rs"] pub mod shapes;
#[path = "../src-tauri/src/trim.rs"] pub mod trim;
#[path = "../src-tauri/src/twosided.rs"] pub mod twosided;
#[path = "../src-tauri/src/bedmode.rs"] pub mod bedmode;
#[path = "../src-tauri/src/units.rs"] pub mod units;
#[path = "../src-tauri/src/snapgeom.rs"] pub mod snapgeom;
#[path = "../src-tauri/src/sketchsolve.rs"] pub mod sketchsolve;
#[path = "../src-tauri/src/inputs.rs"] pub mod inputs;
#[path = "../src-tauri/src/editmath.rs"] pub mod editmath;
#[path = "../src-tauri/src/linkedcopies.rs"] pub mod linkedcopies;
#[path = "../src-tauri/src/singleline.rs"] pub mod singleline;
#[path = "../src-tauri/src/textwrap.rs"] pub mod textwrap;
#[path = "../src-tauri/src/calc.rs"] pub mod calc;
#[path = "../src-tauri/src/parttpl.rs"] pub mod parttpl;
#[path = "../src-tauri/src/polyclip.rs"] pub mod polyclip;
#[path = "../src-tauri/src/layercuts.rs"] pub mod layercuts;
#[path = "../src-tauri/src/cutdata.rs"] pub mod cutdata;
#[path = "../src-tauri/src/halinfo.rs"] pub mod halinfo;
#[path = "../src-tauri/src/magazine.rs"] pub mod magazine;
#[path = "../src-tauri/src/places.rs"] pub mod places;
#[path = "../src-tauri/src/cameraoffset.rs"] pub mod cameraoffset;
#[path = "../src-tauri/src/heightmap.rs"] pub mod heightmap;
#[path = "../src-tauri/src/softlimits.rs"] pub mod softlimits;
#[path = "../src-tauri/src/jogrules.rs"] pub mod jogrules;
#[path = "../src-tauri/src/rules.rs"] pub mod rules;
#[path = "../src-tauri/src/onionskin.rs"] pub mod onionskin;
#[path = "../src-tauri/src/pcbjob.rs"] pub mod pcbjob;
#[path = "../src-tauri/src/plasmaspot.rs"] pub mod plasmaspot;
#[path = "../src-tauri/src/genresult.rs"] pub mod genresult;
#[path = "../src-tauri/src/calcops.rs"] pub mod calcops;
#[path = "../src-tauri/src/cutplan.rs"] pub mod cutplan;
#[path = "../src-tauri/src/pathops.rs"] pub mod pathops;
#[path = "../src-tauri/src/setupsheet.rs"] pub mod setupsheet;
#[path = "../src-tauri/src/sheetpage.rs"] pub mod sheetpage;
#[path = "../src-tauri/src/jobresume.rs"] pub mod jobresume;
#[path = "../src-tauri/src/lathe.rs"] pub mod lathe;
#[path = "../src-tauri/src/lathesim.rs"] pub mod lathesim;
#[path = "../src-tauri/src/rotarystock.rs"] pub mod rotarystock;
#[path = "../src-tauri/src/rotarysim.rs"] pub mod rotarysim;
#[path = "../src-tauri/src/genrun.rs"] pub mod genrun;
#[path = "../src-tauri/src/boxgen.rs"] pub mod boxgen;
#[path = "../src-tauri/src/boxpattern.rs"] pub mod boxpattern;
#[path = "../src-tauri/src/joints.rs"] pub mod joints;
#[path = "../src-tauri/src/slotparts.rs"] pub mod slotparts;
#[path = "../src-tauri/src/birdhouse.rs"] pub mod birdhouse;
#[path = "../src-tauri/src/foldbox.rs"] pub mod foldbox;
#[path = "../src-tauri/src/shapebox.rs"] pub mod shapebox;
#[path = "../src-tauri/src/birthletter.rs"] pub mod birthletter;
#[path = "../src-tauri/src/smallparts.rs"] pub mod smallparts;
#[path = "../src-tauri/src/deco.rs"] pub mod deco;
#[path = "../src-tauri/src/reimport.rs"] pub mod reimport;
#[path = "../src-tauri/src/carvesim.rs"] pub mod carvesim;
#[path = "../src-tauri/src/simcarve.rs"] pub mod simcarve;
#[path = "../src-tauri/src/stencilbridge.rs"] pub mod stencilbridge;
#[path = "../src-tauri/src/shadowbox.rs"] pub mod shadowbox;
#[path = "../src-tauri/src/wordtiles.rs"] pub mod wordtiles;
#[path = "../src-tauri/src/lettertopper.rs"] pub mod lettertopper;
#[path = "../src-tauri/src/familydeco.rs"] pub mod familydeco;
#[path = "../src-tauri/src/candyholder.rs"] pub mod candyholder;
// Knotengraph „Aufs Bett“ (nodegraph.rs) mit allem, was seine Knoten rechnen
#[path = "../src-tauri/src/editops.rs"] pub mod editops;
#[path = "../src-tauri/src/geargen.rs"] pub mod geargen;
#[path = "../src-tauri/src/generators.rs"] pub mod generators;
#[path = "../src-tauri/src/layoutops.rs"] pub mod layoutops;
#[path = "../src-tauri/src/polyoffset.rs"] pub mod polyoffset;
#[path = "../src-tauri/src/puzzle.rs"] pub mod puzzle;
#[path = "../src-tauri/src/nameconnect.rs"] pub mod nameconnect;
#[path = "../src-tauri/src/shapeops.rs"] pub mod shapeops;
#[path = "../src-tauri/src/ornament.rs"] pub mod ornament;
#[path = "../src-tauri/src/landscape.rs"] pub mod landscape;
#[path = "../src-tauri/src/seasonshapes.rs"] pub mod seasonshapes;
#[path = "../src-tauri/src/nodegraph.rs"] pub mod nodegraph;
#[path = "../src-tauri/src/nest.rs"] pub mod nest;
#[path = "../src-tauri/src/stlslice.rs"] pub mod stlslice;
#[path = "../src-tauri/src/relief.rs"] pub mod relief;
#[path = "../src-tauri/src/fusiontools.rs"] pub mod fusiontools;
#[path = "../src-tauri/src/photovcarve.rs"] pub mod photovcarve;
#[path = "../src-tauri/src/longboard.rs"] pub mod longboard;
#[path = "../src-tauri/src/postproc.rs"] pub mod postproc;
#[path = "../src-tauri/src/pathcheck.rs"] pub mod pathcheck;
#[path = "../src-tauri/src/cutorder.rs"] pub mod cutorder;
#[path = "../src-tauri/src/rotarywrap.rs"] pub mod rotarywrap;
#[path = "../src-tauri/src/feedadapt.rs"] pub mod feedadapt;
#[path = "../src-tauri/src/keepout.rs"] pub mod keepout;
#[path = "../src-tauri/src/materialdetect.rs"] pub mod materialdetect;
#[path = "../src-tauri/src/imagetrace.rs"] pub mod imagetrace;
#[path = "../src-tauri/src/body3d.rs"] pub mod body3d;
#[path = "../src-tauri/src/earcut.rs"] pub mod earcut;
#[path = "../src-tauri/src/solid.rs"] pub mod solid;
#[path = "../src-tauri/src/arcfit.rs"] pub mod arcfit;
#[path = "../src-tauri/src/gcodefinish.rs"] pub mod gcodefinish;
#[path = "../src-tauri/src/spindlestart.rs"] pub mod spindlestart;
#[path = "../src-tauri/src/toolsplit.rs"] pub mod toolsplit;
#[allow(dead_code)]
#[path = "../src-tauri/src/gcodelines.rs"] pub mod gcodelines;
#[path = "../src-tauri/src/vexport.rs"] pub mod vexport;
#[path = "../src-tauri/src/importpdf.rs"] pub mod importpdf;
#[path = "../src-tauri/src/pcbparse.rs"] pub mod pcbparse;
#[path = "../src-tauri/src/offsetopen.rs"] pub mod offsetopen;
#[path = "../src-tauri/src/qrencode.rs"] pub mod qrencode;
#[path = "../src-tauri/src/barcode.rs"] pub mod barcode;
#[path = "../src-tauri/src/seamsplit.rs"] pub mod seamsplit;
#[path = "../src-tauri/src/splitpieces.rs"] pub mod splitpieces;
#[path = "../src-tauri/src/milllead.rs"] pub mod milllead;
#[path = "../src-tauri/src/pocket.rs"] pub mod pocket;
#[path = "../src-tauri/src/pocketlink.rs"] pub mod pocketlink;
#[path = "../src-tauri/src/vcarve.rs"] pub mod vcarve;
#[path = "../src-tauri/src/vcarveline.rs"] pub mod vcarveline;
#[path = "../src-tauri/src/dragknife.rs"] pub mod dragknife;
#[path = "../src-tauri/src/millgcode.rs"] pub mod millgcode;
#[path = "../src-tauri/src/startheight.rs"] pub mod startheight;
#[path = "../src-tauri/src/joinstrips.rs"] pub mod joinstrips;
#[path = "../src-tauri/src/lasergcode.rs"] pub mod lasergcode;
#[path = "../src-tauri/src/plasmagcode.rs"] pub mod plasmagcode;
#[path = "../src-tauri/src/plasmajob.rs"] pub mod plasmajob;
#[path = "../src-tauri/src/jobtext.rs"] pub mod jobtext;
#[path = "../src-tauri/src/laserjob.rs"] pub mod laserjob;
#[path = "../src-tauri/src/milljob.rs"] pub mod milljob;
#[path = "../src-tauri/src/twosidedjob.rs"] pub mod twosidedjob;
#[path = "../src-tauri/src/toolgroups.rs"] pub mod toolgroups;
#[path = "../src-tauri/src/toolmesh.rs"] pub mod toolmesh;
#[path = "../src-ui/lathemesh.rs"] pub mod lathemesh;
#[path = "../src-tauri/src/testcard.rs"] pub mod testcard;
#[path = "../src-tauri/src/cameramath.rs"] pub mod cameramath;
#[path = "../src-tauri/src/splitbeam.rs"] pub mod splitbeam;
#[path = "../src-tauri/src/reimportapply.rs"] pub mod reimportapply;
#[path = "../src-tauri/src/stockgrid.rs"] pub mod stockgrid;
#[path = "../src-tauri/src/imgraster.rs"] pub mod imgraster;
#[path = "../src-tauri/src/pcbiso.rs"] pub mod pcbiso;
#[path = "../src-tauri/src/rotary3d.rs"] pub mod rotary3d;

use serde_json::{json, Value};
use std::collections::HashMap;

fn parse<T: serde::de::DeserializeOwned>(v: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(v.get(key).cloned().unwrap_or(Value::Null)).map_err(|e| format!("{key}: {e}"))
}
/// Breite und Höhe eines Teils (layoutParts)
#[derive(serde::Deserialize)]
struct Wh {
    w: f64,
    h: f64,
}
/// Rahmen eines Teils (rowLayout)
#[derive(serde::Deserialize)]
struct Bx {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

/// Zahl für das Fenster: keine endliche (NaN, ±Infinity) als Text wie String() – JSON kennt sie nicht, Number() liest sie
fn js_or_text(v: f64) -> Value {
    if v.is_finite() { json!(v) } else { json!(jsmath::js_num(v)) }
}

/// Dieselben Befehle wie in der App (lib.rs), gleiche Namen und Argumente
/// „want“ im Auftrag (nicht null): dann soll Rust rechnen und vergleichen
fn want_of(a: &Value) -> Option<&Value> {
    a.get("want").filter(|w| !w.is_null())
}

/// Winkelfunktionen des Fensters (Math.sin … aus rustNow.ts): nur wo jsmath::with_window sie verlangt (Auftrags-Bauer)
mod window_trig {
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn cnc_sin(x: f64) -> f64;
        fn cnc_cos(x: f64) -> f64;
        fn cnc_tan(x: f64) -> f64;
        fn cnc_acos(x: f64) -> f64;
        fn cnc_asin(x: f64) -> f64;
        fn cnc_atan(x: f64) -> f64;
        fn cnc_atan2(y: f64, x: f64) -> f64;
    }
    fn sin(x: f64) -> f64 {
        unsafe { cnc_sin(x) }
    }
    fn cos(x: f64) -> f64 {
        unsafe { cnc_cos(x) }
    }
    fn tan(x: f64) -> f64 {
        unsafe { cnc_tan(x) }
    }
    fn acos(x: f64) -> f64 {
        unsafe { cnc_acos(x) }
    }
    fn asin(x: f64) -> f64 {
        unsafe { cnc_asin(x) }
    }
    fn atan(x: f64) -> f64 {
        unsafe { cnc_atan(x) }
    }
    fn atan2(y: f64, x: f64) -> f64 {
        unsafe { cnc_atan2(y, x) }
    }
    pub static TRIG: crate::jsmath::Trig = crate::jsmath::Trig { sin, cos, tan, acos, asin, atan, atan2 };
}

fn dispatch(cmd: &str, a: &Value) -> Result<Value, String> {
    jsmath::install_window(&window_trig::TRIG);
    Ok(match cmd {
        // Umriss der Drehmeißel-Schneide (src-ui/lathemesh.rs) { tool } → [[z, r], …]
        "lathe_outline" => json!(lathemesh::outline_of(a.get("tool").ok_or("tool")?)),
        // G-Code der Formen wie in der App (millgcode_make / plasma_generate / lathe_generate in lib.rs) – Fräse, Plasma, Drehbank
        "millgcode_make" => {
            let full = millgcode::generate_full(&parse(a, "job")?)?;
            json!({ "gcode": full.gcode, "warnings": full.warnings, "threads": full.threads, "sectionTools": full.section_tools })
        }
        "plasma_generate" => json!(plasmagcode::generate(&parse(a, "job")?)?),
        // Plasma-Auftrag aus der Zeichnung (plasmajob.rs, früher src/plasmaJob.ts): { job } | { no }, mit record die Pläne je Form
        "plasma_job" => plasmajob::run(a)?,
        // eine Form planen und entscheiden (planShape/shapeOp in plasmaCam.ts – fürs Zeichnen der Anfahrbahnen)
        "plasma_shape_plan" => {
            let (input, plan) = plasmajob::plan_shape(&a["shape"], &a["cut"], &a["settings"])?;
            json!({ "input": input, "plan": plan })
        }
        "plasma_shape_op" => plasmajob::shape_op(&a["shape"], &a["settings"]),
        // Laser-Auftrag aus der Zeichnung (laserjob.rs, früher src/laserJob.ts): { job, blobOrder } | { no }
        "laser_job" => laserjob::run(a)?,
        // Fräs-Auftrag aus der Zeichnung (milljob.rs, früher millJob in src/camJob.ts): { job, toolIdx } | { no }
        "mill_job" => milljob::run(a)?,
        // weitere Bearbeitungen einer Form (milljob.rs, früher extraOps in src/ops.ts)
        "mill_ops" => milljob::ops_of(a),
        // Umriss eines Fräsers im Werkzeug-Dialog (toolprofile.rs, früher cutterProfile/fullProfile in src/toolGraphics.ts)
        "tool_profile" => toolprofile::run(&a["g"]),
        // Werkzeug-Zeichnung als SVG (toolsvg.rs, früher toolSideSvg/toolEndSvg in src/toolGraphics.ts)
        "tool_svg" => jsmath::with_window(|| toolsvg::run(a)),
        // Bild als Form (imgextra.rs, früher in src/raster/imageShape.ts): Größe, Raster, Ausschnitte
        "img_geo" => imgextra::geo(a)?,
        // Fläche der geschlossenen Formen nach Gerade/Ungerade (solid.rs): { region } | { error }
        "solid_region" => match jsmath::with_window(|| solid::region_of(a.get("shapes").and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&[]))) {
            Ok(r) => json!({ "region": r }),
            Err(e) => json!({ "error": e }),
        },
        // Planfräsen (facing.rs, früher facingPath in src/facing.ts und facingGcode in src/ui/facingDialog.ts)
        "facing_path" => facing::path_json(&a["p"]),
        // WLAN-Zugangsdaten ans Board (wifiplan.rs, früher src/wifiCodec.ts): { op: plan | analyze | hostSlug | hostLine |
        // isDefaultHost | apList, … } – enthält das Passwort: nie eine Fehlermeldung mit Werten
        "wifi" => wifiplan::run(a),
        "serial_text" => serialtext::run(a)?,
        "tool_note" => toolnote::run(a)?,
        "laser_fire" => laserfire::run(a)?,
        "gc_wrap" => facing::wrap_json(a)?,
        // Gerüst der rechten Seite (rightpanel.rs, früher die Vorlage in src/ui/rightPanel.ts)
        "right_panel" => rightpanel::run(a)?,
        // Werkzeugwechsel-Fenster (tcfloat.rs, früher render() in src/ui/toolChangeDialog.ts)
        "tc_float" => tcfloat::run(a)?,
        // Frequenzumrichter-Fenster (vfdui.rs, früher in src/ui/vfdPanel.ts)
        "vfd_panel" => vfdui::panel(a)?,
        "vfd_ui" => vfdui::run(a)?,
        // Gamepad-Abschnitt (gamepadui.rs, früher in src/ui/gamepadPanel.ts) – nur Anzeige
        "gp_panel" => gamepadui::panel(a)?,
        "gp_view" => gamepadui::view(a)?,
        // kleine Abschnitte der rechten Seite (panels.rs, früher in den einzelnen src/ui/*Panel.ts) – nur HTML
        "ui_panel" => panels::run(a)?,
        // Dialoge Laser-Ebene / Plasma-Schnitt (layerdlg.rs, früher in laserLayers.ts / plasmaCuts.ts) – nur HTML
        "layer_dlg" => layerdlg::layer(a)?,
        "cut_dlg" => layerdlg::cut(a)?,
        // kleine Fenster und Listen (smalldlg.rs, früher in shapeLibrary.ts, testCardRead.ts, camera.ts) – nur HTML
        "sl_dlg" => smalldlg::sl_dlg(a)?,
        "sl_grid" => smalldlg::sl_grid(a)?,
        "tc_dlg" => smalldlg::tc_dlg(a)?,
        "tc_help" => smalldlg::tc_help(a)?,
        "tc_table" => smalldlg::tc_table(a)?,
        "tc_div" => smalldlg::tc_div(a)?,
        "cam_src" => smalldlg::cam_src(a)?,
        // Listen beim Verbinden (connlist.rs, früher in connection.ts) – nur HTML; „Alle stoppen“ prüft das Fenster
        "net_find" => connlist::net_find(a)?,
        "k40_opts" => connlist::k40_opts(a)?,
        "port_opts" => connlist::port_opts(a)?,
        "m_slots" => connlist::m_slots(a)?,
        // Formen-Bibliothek: Pfade, Umriss, Datei zum Einfügen (shapelib.rs, früher in shapeLibrary.ts)
        "shape_lib" => shapelib::run(a)?,
        // Tabellen (Symbole, Maschinenprofile, Schriften, Steuerungen …): tables.rs
        "table" => tables::get(a)?,
        "tc_read" => tcread::run(a)?,
        "cam_win" => camwin::run(a)?,
        "facing_gcode" => {
            let texts = a["texts"].as_object().ok_or("facing_gcode: texts")?.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect();
            let num = |k: &str| a.get(k).and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
            let g = facing::gcode(&facing::params(&a["p"]), &texts, a["name"].as_str().unwrap_or(""), num("d"), num("rpm"), a["spindle"].as_str().unwrap_or("M3"));
            json!({ "g": g })
        }
        // Drehbank-Einstellungen, Werkzeuge, Kontur, Auftrag (latheset.rs, früher in src/lathe/latheJob.ts)
        // Plotter: Einstellungen, Auftrag, Senden erlaubt? (plotset.rs, früher in src/plotterCore.ts)
        "plotter_set" => plotset::run(a)?,
        "lathe_set" => latheset::run(a)?,
        "lathe_generate" => json!(lathe::generate(&parse(a, "job")?)?),
        "lathe_plan" => json!(lathe::plan_for(&parse(a, "job")?)?),
        // Drehbank-Ansicht: Fahrten aus dem Plan (lathesim.rs)
        "lathe_plan_moves" => {
            let runs: Vec<Vec<(f64, f64, bool)>> = parse(a, "runs")?;
            json!(lathesim::plan_moves(&runs, parse(a, "z")?, parse(a, "r")?))
        }
        // Simulation: Fräser mit Schaft und Spannzange, Höhe der Schneide an den Stellen r (null = außerhalb) – simcarve.rs
        "tool_holder" => simcarve::holder_json(a.get("tool").and_then(|v| serde_json::from_value(v.clone()).ok()).as_ref()),
        "tool_height" => {
            let t: Option<simcarve::ToolGeom> = a.get("tool").and_then(|v| serde_json::from_value(v.clone()).ok());
            json!(parse::<Vec<f64>>(a, "r")?.iter().map(|&r| simcarve::tool_height(t.as_ref(), r)).collect::<Vec<_>>())
        }
        "lathe_state" => lathe::material_state(&parse(a, "job")?),
        // Drehbank für die Tests: Raster, Schneidenform, Abtragen (lathe.rs) und die Simulation (lathesim.rs) – früher
        // makeGrid/toolEdge/dilate/sweep in src/lathe/turn.ts und LatheReplay/partMeshes in src/lathe/latheSim.ts
        "lathe_parts" => {
            let arr = |k: &str| -> Result<Vec<f64>, String> { Ok(a[k].as_array().ok_or(k.to_string())?.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()) };
            let grid = || -> Result<lathe::Grid, String> { let g = &a["grid"]; Ok(lathe::Grid { z0: parse(g, "z0")?, h: parse(g, "h")?, n: parse(g, "n")? }) };
            let shape = || -> Result<_, String> { Ok(lathe::shape_of(&parse(a, "tool")?)) };
            match a.get("op").and_then(|v| v.as_str()).unwrap_or("") {
                "grid" => {
                    let g = lathe::make_grid(parse(a, "zMin")?, parse(a, "zMax")?, parse(a, "h")?);
                    json!({ "z0": g.z0, "h": g.h, "n": g.n })
                }
                "edge" => {
                    let s = shape()?;
                    json!(arr("dz")?.iter().map(|&d| lathe::tool_edge(&s, d)).collect::<Vec<_>>())
                }
                "refDz" => json!(lathe::ref_dz(&parse(a, "tool")?)),
                // Werkzeugform, Drehzahl und Leistung für das Fenster (turn.ts); keine endliche Zahl als Text wie String()
                "shape" => {
                    // Zahlen wie im Fenster (Number(…): fehlt = NaN, keine endliche als Text)
                    let t = &a["tool"];
                    let n = |k: &str| jobtext::js_number(t.get(k));
                    let s = |k: &str| t.get(k).and_then(Value::as_str).unwrap_or("");
                    let (flat, nose, a_l, a_r) = lathe::tool_shape(s("type"), s("hand"), n("nose"), n("kappa"), n("eps"), n("width"), n("dia"));
                    json!({ "flat": js_or_text(flat), "nose": js_or_text(nose), "aL": js_or_text(a_l), "aR": js_or_text(a_r) })
                }
                "rpm" => {
                    let n = |k: &str| jobtext::js_number(a.get(k));
                    js_or_text(lathe::rpm_for(n("vc"), n("d"), n("max")))
                }
                "power" => {
                    let n = |k: &str| jobtext::js_number(a.get(k));
                    js_or_text(lathe::power_w(n("vc"), n("ap"), n("f"), n("kc")))
                }
                "dilate" => json!(lathe::dilate(&arr("p")?, &grid()?, &shape()?)),
                "sweep" => {
                    let mut s = arr("s")?;
                    lathe::sweep(&mut s, &grid()?, &shape()?, parse(a, "z1")?, parse(a, "r1")?, parse(a, "z2")?, parse(a, "r2")?);
                    json!(s)
                }
                // Stand nach jedem Ziel [Bewegung, Anteil] der Reihe nach (wie setTarget), auf Wunsch mit den Netzen
                "replay" => {
                    let job: lathesim::Job = parse(a, "job")?;
                    let (mesh, seg) = (a["mesh"].as_bool().unwrap_or(false), a["seg"].as_f64().unwrap_or(72.0));
                    let mut r = lathesim::Replay::new(&job.moves, &job.tools, job.stock);
                    let tri = |t: (Vec<f32>, Vec<u32>)| json!({ "data": t.0, "index": t.1 });
                    let states: Vec<Value> = job.targets.iter().map(|&(i, f)| {
                        r.set_target(i, f);
                        let mut v = json!({ "S": r.s, "bore": r.bore });
                        if mesh {
                            v["mesh"] = json!([false, true].iter().map(|&cut| {
                                let (x, y, z) = lathesim::part_meshes(&r.s, &r.bore, &r.g, job.stock.r, cut, seg);
                                json!({ "raw": tri(x), "done": tri(y), "face": tri(z) })
                            }).collect::<Vec<_>>());
                        }
                        v
                    }).collect();
                    json!({ "grid": { "z0": r.g.z0, "h": r.g.h, "n": r.g.n }, "warnings": r.warnings, "states": states })
                }
                "run" => lathesim::run(&parse(a, "job")?),
                _ => return Err("lathe_parts: op".into()),
            }
        }
        "laser_parts" => lasergcode::parts(a)?,
        "pocket_parts" => pocket::parts(a)?,
        "polyoffset_parts" => polyoffset::parts(a)?,
        "vcarve_parts" => vcarve::parts(a)?,
        "cutplan_parts" => cutplan::parts(a)?,
        "rotary3d_parts" => rotary3d::parts(a)?,
        // Isolationsbahnen der Platine wie pcb_isolate in der App (minGap: unendlich = null)
        "pcb_isolate" => json!(pcbiso::isolate(&parse(a, "job")?)),
        "mill_parts" => millgcode::parts(a)?,
        "snap_parts" => snapgeom::parts(a)?,
        "snap_check" => snapgeom::run(&parse(a, "job")?),
        "inputs_check" => inputs::run(&parse(a, "job")?),
        // verpackt ({ r }), damit eine gewollte null (z. B. kein Punkt gelesen) keine fehlende Antwort ist
        "inputs_wrapped" => json!({ "r": inputs::run(&parse(a, "job")?) }),
        "edit_math_check" => editmath::run(&parse(a, "job")?),
        // verpackt ({ r }), damit eine gewollte null (z. B. „weniger als 3 Teile“) keine fehlende Antwort ist
        "edit_math_wrapped" => json!({ "r": editmath::run(&parse(a, "job")?) }),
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
            json!(sketchsolve::solve(&shapes, &cons, &weights, a.get("maxIter").and_then(|v| v.as_u64()).unwrap_or(60) as usize))
        }
        "sketch_satisfied" => {
            let shapes: sketchsolve::Shapes = parse(a, "shapes")?;
            let c: sketchsolve::GCon = parse(a, "c")?;
            // ungültige Bezüge: Fehler statt Absturz (das Fenster warf dort früher auch einen Fehler)
            if !sketchsolve::valid(&c, &shapes) {
                return Err("sketch_satisfied: invalid reference".into());
            }
            json!(sketchsolve::satisfied(&c, &shapes, a.get("tol").and_then(|v| v.as_f64()).unwrap_or(1e-3)))
        }
        // Umkreis durch drei Punkte (circumcircle im Fenster): k = null auf einer Geraden; keine endliche Zahl als Text
        "sketch_circumcircle" => {
            let p = |k: &str| sketchsolve::P { x: jobtext::js_number(a[k].get("x")), y: jobtext::js_number(a[k].get("y")) };
            json!({ "k": sketchsolve::circumcircle(p("a"), p("b"), p("c")).map(|(c, r)| json!({ "c": { "x": js_or_text(c.x), "y": js_or_text(c.y) }, "r": js_or_text(r) })) })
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
        // grblHAL-Einstellungen beim Abfragen ($EG/$ES/$ESG) Zeile für Zeile, Stand bleibt hier (je Maschine gemerkt)
        "hal_line" => json!(HAL.with(|h| h.borrow_mut().0.parse_line(a.get("raw").and_then(|v| v.as_str()).unwrap_or("")))),
        "hal_flush" => HAL.with(|h| {
            h.borrow_mut().0.flush();
            Ok::<Value, String>(json!({ "ok": true }))
        })?,
        "hal_reset" => HAL.with(|h| {
            h.borrow_mut().0 = halinfo::Hal::default();
            Ok::<Value, String>(json!({ "ok": true }))
        })?,
        "hal_swap" => HAL.with(|h| {
            let mut h = h.borrow_mut();
            h.0.flush();
            if let Some(from) = a.get("from").and_then(|v| v.as_str()) {
                let keep = (a.get("loaded").and_then(|v| v.as_bool()).unwrap_or(false), h.0.clone());
                h.1.insert(from.to_string(), keep);
            }
            let to = a.get("to").and_then(|v| v.as_str()).unwrap_or("");
            let (loaded, cur) = h.1.get(to).cloned().unwrap_or_default();
            h.0 = cur;
            Ok::<Value, String>(json!({ "loaded": loaded }))
        })?,
        "hal_state" => HAL.with(|h| h.borrow().0.summary()),
        "calc_check" => calcops::run(&parse(a, "job")?),
        // verpackt ({ r }), damit eine gewollte null („keine Belastung“) keine fehlende Antwort ist
        "calc_wrapped" => json!({ "r": calcops::run(&parse(a, "job")?) }),
        "plan_check" => json!(cutplan::run(&parse(a, "job")?)),
        "path_op_check" => pathops::run(&parse(a, "job")?),
        "job_resume_check" => jobresume::run(&parse(a, "job")?),
        "import_svg" => json!(importsvg::run(&importsvg::Job { paths: parse(a, "paths")?, transforms: parse(a, "transforms")? })),
        "places_check" => places::run(&parse(a, "job")?),
        "two_sided" => twosided::run(&parse(a, "job")?),
        // zweiseitig fräsen: Stift-Löcher, Programmkopf, Warnungen, Zwiebelhaut-Material (twosidedjob.rs, früher twoSidedJob.ts)
        "two_sided_job" => twosidedjob::run(a)?,
        // Werkzeug-Gruppen und ihre Reihenfolge für die Übersicht im Reiter „Fräsen“ (toolgroups.rs, früher orderToolGroups in cam.ts)
        "tool_groups" => toolgroups::run(a)?,
        // die einzelnen Rechnungen für das Fenster (Panel, Einrichteblatt, „durchfräsen“) und die Tests
        "two_sided_parts" => match a.get("op").and_then(|v| v.as_str()).unwrap_or("") {
            "pinIssues" => json!(twosided::pin_issues(&parse(a, "setup")?, &parse::<Vec<twosided::Obstacle>>(a, "obstacles")?, parse(a, "bed")?)),
            "depthIssues" => json!(twosided::depth_issues(&parse::<Vec<twosided::Removal>>(a, "list")?, parse(a, "t")?)),
            "otherSideDepth" => json!(twosided::other_side_depth(&parse(a, "shape")?, &parse::<Vec<twosided::Removal>>(a, "others")?)),
            "throughDepth" => json!(twosided::through_depth(parse(a, "t")?, parse(a, "other")?, parse(a, "extra")?)),
            "pinCut" => json!(twosided::pin_cut(parse(a, "pinDia")?, parse(a, "toolDia")?, parse(a, "toolDrill")?)),
            "defaultPins" => json!(twosided::default_pins(&parse(a, "setup")?, &parse::<Vec<twosided::BoxR>>(a, "parts")?)),
            "flipLine" => twosided::flip_line_json(&parse::<String>(a, "flip")?, &parse(a, "stock")?),
            "mirror" => json!(twosided::mirror_point(parse(a, "p")?, &parse(a, "setup")?)),
            "pinMargin" => json!(twosided::pin_margin(parse(a, "dia")?)),
            _ => Value::Null,
        },
        "gen_run_check" => genrun::run(&parse(a, "job")?),
        "box_check" => json!(boxgen::box_panels(&parse(a, "o")?)),
        "divider_check" => slotparts::divider(&parse(a, "o")?).unwrap_or_else(|e| json!({ "err": e })),
        "birdhouse_check" => birdhouse::birdhouse(&parse(a, "o")?).unwrap_or_else(|e| json!({ "err": e })),
        "shelf_check" => slotparts::shelf(&parse(a, "o")?).unwrap_or_else(|e| json!({ "err": e })),
        "joint_check" => joints::joint(&parse(a, "o")?).unwrap_or_else(|e| json!({ "err": e })),
        "gear_parts" => geargen::parts(a)?,
        "gear_check" => geargen::build(&parse(a, "o")?).unwrap_or_else(|e| json!({ "err": e })),
        "fold_box_check" => foldbox::fold_box(&parse(a, "o")?).unwrap_or_else(|e| json!({ "err": e })),
        // Generatoren mit want: Rust rechnet und vergleicht wie cargo test ({"diff": null} = gleich), sonst das Ergebnis
        "ornament_check" => {
            let job: ornament::Job = parse(a, "job")?;
            match want_of(a) {
                Some(w) => json!({ "diff": ornament::check(&job, w) }),
                None => ornament::ornament(&job.o, &job.text).unwrap_or_else(|e| json!({ "err": e })),
            }
        }
        "candy_parts" => candyholder::parts(a)?,
        "candy_suggest" => candyholder::suggest_json(&parse(a, "o")?),
        "gen_parts" => generators::parts(a)?,
        "candy_holder_check" => {
            let job: candyholder::Job = parse(a, "job")?;
            match want_of(a) {
                Some(w) => json!({ "diff": candyholder::check(&job, w) }),
                None => candyholder::candy_holder(&job.o, &job.text).unwrap_or_else(|e| json!({ "err": e })),
            }
        }
        "family_deco_check" => {
            let job: familydeco::Job = parse(a, "job")?;
            match want_of(a) {
                Some(w) => json!({ "diff": familydeco::check(&job, w) }),
                None => familydeco::family_deco(&job.o, &job.family, &job.names).unwrap_or_else(|e| json!({ "err": e })),
            }
        }
        "letter_topper_check" => {
            let job: lettertopper::Job = parse(a, "job")?;
            match want_of(a) {
                Some(w) => json!({ "diff": lettertopper::check(&job, w) }),
                None => lettertopper::run(&job).unwrap_or_else(|e| json!({ "err": e })),
            }
        }
        "birth_layout_check" => birthletter::layout_birth(&parse(a, "inp")?),
        "birth_grid_parts" => birthletter::grid_parts(a)?,
        // Zeichen, Motive, Trenner und das Einpassen ins Feld (birthletter.rs) für den Geburtsbuchstaben im Fenster
        "birth_lines" => match a.get("op").and_then(|v| v.as_str()).unwrap_or("") {
            "icon" => json!(birthletter::icon_lines(&parse::<String>(a, "kind")?)),
            "divider" => json!(birthletter::divider_lines(parse(a, "w")?, parse(a, "h")?)),
            "fit" => json!(birthletter::fit_lines(&parse::<Vec<birthletter::Line>>(a, "lines")?, &parse(a, "b")?)),
            _ => return Err("op".into()),
        },
        "shadow_box_check" => {
            let job: shadowbox::Job = parse(a, "job")?;
            match want_of(a) {
                Some(w) => json!({ "diff": shadowbox::check(&job, w) }),
                None => shadowbox::shadow_box(&job.o, &job.text).unwrap_or_else(|e| json!({ "err": e })),
            }
        }
        "puzzle_check" => puzzle::puzzle(&parse(a, "o")?),
        "reimport_check" => reimport::run(a.get("job").unwrap_or(&Value::Null))?,
        "reimport_imp" => reimport::imp_call(a),
        "split_pieces_check" => {
            let job: splitpieces::Job = parse(a, "job")?;
            splitpieces::split(&job)
        }
        "seam_geom" => seamsplit::geom(a)?,
        // Fugen fürs Fenster (seamSplit.ts): bereinigen, gleichmäßig verteilen, Stück-Name, an die Bett-Ecke
        "seam_parts" => seamsplit::parts(a)?,
        // kleinste gleichmäßige Aufteilung, die aufs Bett passt
        "seam_fit_grid" => splitpieces::fit_grid(&mut parse(a, "job")?, a.get("like").unwrap_or(&Value::Null))?,
        "seam_layout_check" => {
            let job: seamsplit::Job = parse(a, "job")?;
            seamsplit::seam_layouts(&job).unwrap_or_else(|e| json!({ "err": e }))
        }
        "qr_parts" => qrencode::parts(a)?,
        "barcode_parts" => barcode::parts(a)?,
        // Editor-Werkzeuge (gleiche Namen und Argumente wie die App-Befehle in lib.rs)
        "trim_parts" => trim::parts(a)?,
        "trim_check" => trim::check(&parse(a, "path")?, &parse::<Vec<trim::Path>>(a, "cutters")?, parse(a, "at")?),
        "offset_open" => {
            let pts: Vec<offsetopen::P> = parse(a, "pts")?;
            let at: Option<offsetopen::P> = parse(a, "at")?;
            json!({ "lines": offsetopen::offset_open_path(&pts, parse(a, "d")?, parse(a, "tol")?), "side": at.map(|p| offsetopen::side_of(&pts, p)) })
        }
        "dogbone_check" => editops::add_dogbones(&parse::<Vec<Value>>(a, "src")?, &parse(a, "o")?, parse::<Option<bool>>(a, "full")?.unwrap_or(false)),
        "thickness_check" => {
            let src: Vec<Value> = parse(a, "src")?;
            json!({ "result": editops::adjust_thickness(&src, &parse(a, "o")?, parse::<Option<bool>>(a, "full")?.unwrap_or(false)), "guess": editops::guess_thickness(&src) })
        }
        "layout_parts" => layoutops::parts(a)?,
        "layout_check" => layoutops::run(&parse(a, "job")?),
        "shape_ops_check" => shapeops::run(&parse(a, "job")?).unwrap_or_else(|e| json!({ "err": e })),
        // Dateien lesen sofort im Fenster: Antwort { ok: … } oder { error: "…" } (wie die Meldung beim Lesen)
        "import_dxf_now" => match importdxf::parse_dxf(&parse::<String>(a, "text")?) {
            Ok(p) => json!({ "ok": p }),
            Err(e) => json!({ "error": e }),
        },
        "import_plt_now" => {
            let text: String = parse(a, "text")?;
            let kind: String = parse(a, "kind")?;
            json!({ "ok": if kind == "hpgl" { importplt::parse_hpgl(&text) } else { importplt::parse_gcode(&text) } })
        }
        "pcb_parse_now" => {
            let text: String = parse(a, "text")?;
            let kind: String = parse(a, "kind")?;
            let r = if kind == "gerber" { pcbparse::parse_gerber(&text).map(|g| json!(g)) } else { pcbparse::parse_excellon(&text).map(|d| json!(d)) };
            match r {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "error": e }),
            }
        }
        "arcfit_parts" => arcfit::parts(a)?,
        "milllead_parts" => milllead::parts(a)?,
        "live_carve_close" => {
            simcarve::session_close(parse::<f64>(a, "id")? as u32);
            json!(true)
        }
        // Kamera ausrichten (cameramath.rs) wie camera_check in der App: Abbildung beim Speichern, G-Code der Kreuze
        "camera_check" => cameramath::run(&parse(a, "job")?),
        // Teilen für Laser/Plasma (splitbeam.rs) wie split_beam_check in der App
        "split_beam_check" => splitbeam::run(&parse(a, "job")?),
        // Laser-Testkarte (testcard.rs) wie test_card in der App: Einstellungen und übersetzte Texte
        // Neu einlesen: Plan ausführen (reimportapply.rs) wie reimport_apply_check in der App
        "reimport_apply_check" => reimportapply::apply_plan(&parse(a, "job")?),
        // Materialtest-Raster mit Beschriftung (testcard.rs) wie material_test_check in der App
        "material_test_check" => testcard::material_test(&parse(a, "o")?),
        // Rohteil-Platte (stockgrid.rs): verbrauchte Fläche aus dem G-Code, freie Stelle für die Auswahl
        // Material-Platte (stockgrid.rs): Lage { pose }, gespeicherter Text { text, undos }, sonst neue Platte { w, h }
        "stock_plate" => {
            if let Some(p) = a.get("pose") {
                stockgrid::plate_pose(p)
            } else if let Some(t) = a.get("text").and_then(Value::as_str) {
                stockgrid::plate_read(t, parse(a, "undos")?)
            } else {
                stockgrid::plate_new(twosided::js_to_number(a.get("w")), twosided::js_to_number(a.get("h")))
            }
        }
        // Materialien der Anzeige (mattable.rs)
        "material_table" => mattable::table(),
        "stock_mark_check" => stockgrid::mark(&parse(a, "job")?),
        "free_spot_check" => stockgrid::spot(&parse(a, "job")?),
        // Werkzeugmagazin (magazine.rs) wie magazine_check in der App: die Fahrschritte für Holen/Ablegen/Anfahren
        // Werkzeugmagazin beim Start (magazine.rs) wie magazine_start in der App: Werkzeugnummern im Programm, ihre Plätze
        // Formen ändern (shapes.rs) wie shape_check in der App: Spiegeln, Drehen …
        "shape_check" => shapes::run(a.get("job").unwrap_or(&Value::Null))?,
        // Magazin-Regeln (magazine.rs): stimmt die Einrichtung (problem), darf die Reihe gerade fahren (blocked)
        "magazine_rules" => {
            let m: magazine::Magazine = parse(a, "m")?;
            let env: magazine::RackEnv = parse(a, "env")?;
            json!({ "problem": magazine::rack_problem(&m), "blocked": magazine::rack_blocked(&m, &env) })
        }
        "magazine_start" => {
            let m: magazine::Magazine = parse(a, "m")?;
            let text: String = parse(a, "text")?;
            let first: String = parse(a, "first")?;
            let ids: Vec<String> = parse(a, "ids")?;
            let lines: Vec<String> = text.split('\n').map(String::from).collect();
            let nums = magazine::tool_numbers_in(&lines);
            let at = |id: &str| magazine::slot_for_tool(&m, id).map(|s| s.n);
            let slots: Vec<Option<f64>> = nums.iter().map(|&n| at(if n >= 1.0 { ids.get(n as usize - 1).map_or("", |s| s.as_str()) } else { "" })).collect();
            json!({ "nums": nums, "first": if first.is_empty() { None } else { at(&first) }, "slots": slots })
        }
        "magazine_check" => {
            let m: magazine::Magazine = parse(a, "m")?;
            let slot: magazine::Slot = parse(a, "slot")?;
            let what: String = parse(a, "what")?;
            let env: magazine::RackEnv = parse(a, "env")?;
            let need = magazine::needs_steps(&m, &slot, if what == "put" { "put" } else { "get" });
            json!({ "steps": magazine::steps(&m, &slot, &what), "blocked": magazine::rack_blocked(&m, &env), "need": need, "runs": magazine::runs_on(&m, &slot) })
        }
        "test_card" => json!(testcard::build_card(&parse(a, "o")?, &parse(a, "tr")?)),
        // kleine Rechnungen der Generatoren für die Tests (Schubladen, Scharnierloch, Fächer, Regal, Faltschachtel, Dogbones)
        "genhelp_parts" => match a.get("op").and_then(|v| v.as_str()).unwrap_or("") {
            "cabinetDrawer" => {
                let (n, w, d, h) = boxgen::cabinet_drawer(&parse(a, "o")?);
                json!({ "n": n, "w": w, "d": d, "h": h })
            }
            "decoNesting" => json!(deco::nesting(&parse::<Vec<Vec<deco::Pt>>>(a, "loops")?)),
            "profileZ" => json!(deco::profile_z(&parse::<String>(a, "kind")?, parse(a, "u")?, parse(a, "w")?, parse(a, "h")?)),
            "ridgeHeight" => json!(deco::ridge_height(parse(a, "d")?, parse(a, "depth")?, parse(a, "angle")?, parse(a, "tipDia")?)),
            "mouldLanes" => deco::mould_lanes(&parse(a, "look")?),
            "cutterZ" => json!(deco::mould_cutter_z(parse(a, "u")?, &parse(a, "look")?)),
            "decoOffsetOpen" => json!(deco::offset_open(&parse::<Vec<deco::Pt>>(a, "pts")?, parse(a, "d")?)),
            "hingeHoleD" => json!(boxgen::hinge_hole_d(parse(a, "t")?, parse(a, "kerf")?)),
            "boxSize" => {
                let o: boxgen::BoxOptions = parse(a, "o")?;
                let (w, d, h) = boxgen::outer_size(&o);
                json!({ "W": w, "D": d, "H": h, "diceMin": boxgen::dice_min_height(&o), "diceDeg": boxgen::dice_angle(&o) })
            }
            "axisRange" => json!({ "r": softlimits::axis_range(a["travel"].as_f64().unwrap_or(f64::NAN), a["mpos"].as_f64().unwrap_or(f64::NAN), parse(a, "inverted")?, parse(a, "pulloff")?) }),
            "coatingFromText" => json!(fusiontools::coating_from_text(&parse::<String>(a, "s")?)),
            "resolveSizes" => json!(slotparts::resolve_sizes(&parse::<String>(a, "text")?, parse(a, "count")?, parse(a, "space")?, parse(a, "t")?)),
            "linePositions" => json!(slotparts::line_positions(&parse::<Vec<f64>>(a, "sizes")?, parse(a, "t")?)),
            "innerSize" => {
                let (w, d, h) = slotparts::inner_size(&parse(a, "o")?);
                json!({ "w": w, "d": d, "h": h })
            }
            "shelfLevels" => json!(slotparts::shelf_levels(&parse(a, "o")?)),
            "foldInnerSizes" => {
                let (w, d, h) = foldbox::inner_sizes(&parse(a, "o")?);
                json!({ "w": w, "d": d, "h": h })
            }
            "topperFrame" => match lettertopper::frame_holes(&parse(a, "o")?) {
                Ok((at, r, open)) => json!({ "holeAt": at, "holeR": r, "open": open }),
                Err(e) => json!({ "err": e }),
            },
            "nearestOrder" => {
                let xy = |v: &Value| [v["x"].as_f64().unwrap_or(f64::NAN), v["y"].as_f64().unwrap_or(f64::NAN)];
                let pts: Vec<[f64; 2]> = a["points"].as_array().ok_or("points")?.iter().map(xy).collect();
                json!(plasmagcode::nearest_order(&pts, xy(&a["from"])).iter().map(|p| json!({ "x": p[0], "y": p[1] })).collect::<Vec<_>>())
            }
            "fitSimilar" => {
                let pts = |k: &str| -> Result<Vec<shapes::Pt>, String> {
                    Ok(a[k].as_array().ok_or(k.to_string())?.iter().map(|v| shapes::Pt { x: v["x"].as_f64().unwrap_or(f64::NAN), y: v["y"].as_f64().unwrap_or(f64::NAN) }).collect())
                };
                json!({ "m": reimport::fit_similar(&pts("from")?, &pts("to")?, parse(a, "tol")?) })
            }
            "widthAtDepth" => json!(photovcarve::width_at_depth(parse(a, "d")?, &parse(a, "o")?)),
            "coneDepth" => json!(photovcarve::cone_depth(&parse(a, "o")?)),
            "depthForWidth" => json!(photovcarve::depth_for_width(parse(a, "w")?, &parse(a, "o")?)),
            "rigidK" => {
                let (ap, fz) = cutdata::rigid_k(a.get("r").unwrap_or(&Value::Null));
                json!({ "ap": ap, "fz": fz })
            }
            "rulerTicks" => json!(generators::ruler_ticks(&parse::<String>(a, "unit")?, parse(a, "length")?)
                .into_iter().map(|(pos, level, label)| json!({ "pos": pos, "level": level, "label": label })).collect::<Vec<_>>()),
            "fillCloseHoles" => json!(shadowbox::fill_close_holes(parse(a, "layer")?)),
            // Laser-Testkarte (testcard.rs): kleine Rechnungen für die Tests
            "cardWrap" => json!(testcard::wrap_text(&parse::<String>(a, "s")?, parse(a, "w")?, parse(a, "h")?)),
            "cardKerfSlots" => json!(testcard::kerf_slots(parse(a, "kerfMax")?, parse(a, "n")?).into_iter().map(|(k, width)| json!({ "k": k, "width": width })).collect::<Vec<_>>()),
            "cardFocus" => {
                let o: testcard::CardOptions = parse(a, "o")?;
                json!({ "ok": testcard::focus_allowed(&o), "speeds": testcard::scan_speeds(&o) })
            }
            "cardPack" => {
                let sizes: Vec<(String, f64, f64)> = parse(a, "sizes")?;
                let refs: Vec<(&str, f64, f64)> = sizes.iter().map(|(id, w, h)| (id.as_str(), *w, *h)).collect();
                let (placed, left) = testcard::pack_panels(&refs, parse(a, "w")?, parse(a, "h")?, parse(a, "gap")?);
                json!({ "placed": placed, "left": left })
            }
            // verknüpfte Kopien (linkedcopies.rs): Bausteine für die Tests
            "linkFitRigid" => {
                let pts = |k: &str| -> Result<Vec<shapes::Pt>, String> {
                    Ok(a[k].as_array().ok_or(k.to_string())?.iter().map(|v| shapes::Pt { x: v["x"].as_f64().unwrap_or(f64::NAN), y: v["y"].as_f64().unwrap_or(f64::NAN) }).collect())
                };
                json!({ "m": linkedcopies::fit_rigid(&pts("from")?, &pts("to")?, parse(a, "tol")?) })
            }
            "linkPlacement" => json!({ "m": linkedcopies::placement_of(&a["src"], &a["copy"]) }),
            "linkCleanMat" => json!({ "m": linkedcopies::clean_mat(a.get("v")) }),
            "linkMaterialize" => {
                let mut copy = a["copy"].clone();
                linkedcopies::materialize(&a["src"], &mut copy, &parse(a, "m")?);
                copy
            }
            // Maschinengrenzen (softlimits.rs) in zwei Hälften für die Tests; leere Achsen: null = unendlich
            "scanJobExtents" => {
                let lines: Vec<String> = parse(a, "lines")?;
                json!(softlimits::scan_job_extents(&lines, &parse(a, "start")?))
            }
            "checkLimits" => {
                let v = &a["ext"];
                let nums = |k: &str, inf: f64| -> Vec<f64> { v[k].as_array().map(|l| l.iter().map(|x| x.as_f64().unwrap_or(inf)).collect()).unwrap_or_default() };
                let bools = |k: &str| -> Vec<bool> { v[k].as_array().map(|l| l.iter().map(|x| x.as_bool().unwrap_or(false)).collect()).unwrap_or_default() };
                let ext = softlimits::JobExtents {
                    min: nums("min", f64::INFINITY),
                    max: nums("max", f64::NEG_INFINITY),
                    used: bools("used"),
                    z_later: serde_json::from_value(v["zLater"].clone()).ok().flatten(),
                    mach_min: nums("machMin", f64::INFINITY),
                    mach_max: nums("machMax", f64::NEG_INFINITY),
                    mach_used: bools("machUsed"),
                    notes: serde_json::from_value(v["notes"].clone()).unwrap_or_default(),
                };
                json!(softlimits::check_limits(&ext, &parse(a, "env")?))
            }
            "kerfFromFit" => json!(testcard::kerf_from_fit(parse(a, "tab")?, parse(a, "slotWidth")?)),
            "clipLine" => json!(splitpieces::clip_line(&parse::<Vec<[f64; 2]>>(a, "pts")?, &parse(a, "m")?)),
            "inArea" => json!(splitpieces::in_area(&parse(a, "m")?, parse(a, "x")?, parse(a, "y")?)),
            "inradius" => json!(deco::inradius(&parse::<Vec<Vec<deco::Pt>>>(a, "loops")?)),
            "ridgeDepth" => deco::ridge_depth(parse(a, "inr")?, &parse(a, "o")?),
            "addBones" => match joints::add_bones(parse(a, "m")?, parse(a, "r")?, &parse::<String>(a, "kind")?) {
                Ok((area, n)) => json!({ "area": area, "n": n }),
                Err(e) => json!({ "err": e }),
            },
            // Teile aufs Bett legen (Steckregal, Fachteiler: layoutParts; kleine Teile: rowLayout)
            "layoutParts" => {
                let sizes: Vec<(f64, f64)> = parse::<Vec<Wh>>(a, "sizes")?.into_iter().map(|s| (s.w, s.h)).collect();
                let (at, w, h) = slotparts::layout_parts(&sizes, parse(a, "maxW")?, parse(a, "gap")?);
                json!({ "at": at, "w": w, "h": h })
            }
            "rowLayout" => {
                let boxes: Vec<[f64; 4]> = parse::<Vec<Bx>>(a, "parts")?.into_iter().map(|b| [b.x0, b.y0, b.x1, b.y1]).collect();
                let at = smallparts::row_layout(&boxes, parse(a, "bedW")?, parse(a, "bedH")?, parse(a, "gap")?, parse(a, "margin")?);
                json!(at.iter().map(|p| json!({ "x": p[0], "y": p[1] })).collect::<Vec<_>>())
            }
            // Fachteiler: Maße aus dem Box-Generator ({ box: null } = passt nicht)
            "dividerFromBox" => json!({ "box": slotparts::from_box(a.get("b").unwrap_or(&Value::Null)) }),
            // Formbox / Anhänger: eigene Form auf Breite bringen und zum Speichern packen
            "sizedArea" => json!(shapebox::sized_area(&parse(a, "m")?, parse(a, "w")?, parse(a, "d")?)),
            "packArea" => json!(shapebox::pack_area(&parse(a, "m")?, parse(a, "maxPts")?)),
            // Fläche versetzen (> 0 größer, < 0 kleiner), Außenring und Löcher
            "offsetArea" => match joints::offset_area(&parse(a, "m")?, parse(a, "d")?) {
                Ok(m) => json!(m),
                Err(e) => json!({ "err": e }),
            },
            _ => return Err("op".into()),
        },
        // Drehachse, kleine Rechnungen für die Tests: Tiefe am gewickelten Teil, Fläche im Band, Y auf der Oberfläche
        "rotary_parts" => match a.get("op").and_then(|v| v.as_str()).unwrap_or("") {
            "radialDepth" => json!(rotarysim::radial_depth(parse(a, "q")?, parse(a, "z")?, parse(a, "r")?)),
            "faceAt" => {
                let fs = rotarystock::faces(&parse(a, "stock")?);
                if fs.is_empty() {
                    return Err("no faces".into());
                }
                let (i, center) = rotarystock::face_at(&fs, parse(a, "u")?);
                json!({ "k": fs[i].k, "center": center })
            }
            // Hinweise beim Erzeugen: wie viele Formen nicht aufs Rohteil passen (rotary.ts)
            "fit" => {
                let boxes: Vec<Option<rotarystock::FitBox>> = parse(a, "boxes")?;
                let (outside, across, beyond) = rotarystock::fit(&parse(a, "stock")?, a["ay"] == true, &boxes);
                json!({ "outside": outside, "across": across, "beyond": beyond })
            }
            // Lage der Drehachse: Wörter X/Y/I/J für Achse entlang Y (toMachine) bzw. zurück (axesToMachine im Fenster)
            "axes" => {
                let lines: Vec<String> = parse(a, "lines")?;
                json!(rotarywrap::remap_axes(&lines, a.get("toMachine").and_then(Value::as_bool).unwrap_or(true)))
            }
            "mapSurfaceY" => json!(rotarywrap::map_surface_y(parse(a, "y")?, &parse(a, "o")?)),
            // Form des Rohteils für das Fenster (rotaryStock.ts): Zahlen, die keine endlichen sind, als Text
            "stock" => {
                let st: rotarystock::RotaryStock = parse(a, "stock")?;
                let num = |v: f64| if v.is_finite() { json!(v) } else { json!(if v.is_nan() { "NaN".to_string() } else if v > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() }) };
                let f = |k: &str| a.get(k).and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
                match a.get("what").and_then(|v| v.as_str()).unwrap_or("") {
                    "faces" => json!(rotarystock::faces(&st).iter().map(|x| json!({ "k": x.k, "width": num(x.width), "apothem": num(x.apothem), "angle": num(x.angle), "start": num(x.start), "end": num(x.end), "center": num(x.center) })).collect::<Vec<_>>()),
                    "perimeter" => num(rotarystock::perimeter(&st)),
                    "cornerRadius" => num(rotarystock::corner_radius(&st)),
                    "refRadius" => num(rotarystock::ref_radius(&st)),
                    "minRadius" => num(rotarystock::min_radius(&st)),
                    "coneRadius" => num(rotarystock::cone_radius(&st, f("along"))),
                    "coneCenter" => num(rotarystock::cone_center(&st)),
                    "sectionAt" => json!(rotarystock::section_at(&st, f("along"), f("n")).iter().map(|q| json!([num(q[0]), num(q[1])])).collect::<Vec<_>>()),
                    "surfaceRadius" => num(rotarystock::surface_radius(&st, &rotarystock::faces(&st), f("along"), f("phi"))),
                    _ => return Err("what".into()),
                }
            }
            _ => return Err("op".into()),
        },
        "cut_order_parts" => cutorder::parts(a)?,
        "vexport_parts" => vexport::parts(a)?,
        "setup_sheet_check" => setupsheet::run(&parse(a, "job")?),
        "body3d_check" => body3d::run(&parse(a, "job")?),
        "solid_check" => solid::run(&parse(a, "job")?),
        // Schritte nach dem G-Code (gleiche Argumente wie der App-Befehl gcode_finish)
        "gcode_finish" => gcodefinish::finish(parse(a, "gcode")?, &parse(a, "steps")?),
        // eigene G-Code-Zeilen: Gespeichertes prüfen; { bad } = nicht brauchbar, null = keine
        "own_lines" => match gcodelines::stored(&parse::<String>(a, "raw")?, &parse::<String>(a, "mode")?) {
            Ok(None) => Value::Null,
            Ok(Some(mut o)) => {
                o.notes = parse(a, "notes")?;
                json!(o)
            }
            Err(()) => json!({ "bad": true }),
        },
        // Sperrzone: Höhe und Luft abgesichert (keepValues in keepOut.ts)
        "keep_out_values" => {
            let (height, margin) = keepout::keep_values(a.get("height"), a.get("margin"));
            json!({ "height": height, "margin": margin })
        }
        // Vorschub in engen Kurven senken (G-Code einer Form)
        "feed_adapt" => json!(feedadapt::adapt_feed(&parse::<String>(a, "gcode")?, parse(a, "toolRadius")?, parse(a, "minPct")?)),
        // Post-Prozessor: Datei für eine andere Steuerung schreiben (ohne Rückprüfung) und die Rückprüfung allein
        "post_parts" => match a.get("op").and_then(|v| v.as_str()) {
            Some("process") => json!(postproc::post_process(&parse::<String>(a, "neutral")?, &parse(a, "def")?, &parse(a, "o")?)),
            Some("same") => json!(pathcheck::same_path(&parse::<String>(a, "neutral")?, &parse::<String>(a, "posted")?, parse(a, "inch")?,
                a.get("tol").and_then(|v| v.as_f64()).unwrap_or(0.02))),
            _ => return Err("post_parts: op".into()),
        },
        "long_board" => longboard::run(&parse(a, "job")?),
        "long_board_parts" => longboard::parts(a)?,
        "fusion_tools_check" => fusiontools::run(&parse(a, "job")?),
        "relief_parts" => relief::parts(a)?,
        // Flächen-Bausteine der Deko-Generatoren (Vereinigen, Wachsen, Ritzlinien …): {fn, …}
        "nameconnect_parts" => nameconnect::parts(a)?,
        // Jahreszeiten-Formen und Landschaften: {fn, …}
        "season_parts" => landscape::parts(a)?,
        // Helfer der Anhänger und Kisten (Schrift einpassen, Motiv, Grundform …): {op, …}
        "ornament_parts" => ornament::parts(a)?,
        "stl_run" => stl_run(a)?,
        // Bahn-Korrektur: außen/innen/Mitte … je Form der Auswahl (millmode.rs, src/offsetModes.ts)
        "mill_modes" => millmode::run(a)?,
        // Verschachteln: Teile, Rastermaße, gesperrte Zellen, Drehungen (nestprep.rs, src/editor/nest.ts)
        "nest_prepare" => jsmath::with_window(|| nestprep::run(a))?,
        // Verbindungsstege und Zusammenschieben enger Teile (joinstrips.rs)
        "join_strips" => jsmath::with_window(|| joinstrips::run(a))?,
        "nest_check" => {
            let job: nest::Job = parse(a, "job")?;
            nest::run(&job)
        }
        "stencil_islands" => {
            let loops: Vec<Vec<stencilbridge::XY>> = parse(a, "loops")?;
            stencilbridge::islands_info(&loops, parse(a, "outerIsPart")?)
        }
        "stencil_check" => {
            let job: stencilbridge::Job = parse(a, "job")?;
            stencilbridge::bridge_islands(&job.loops, &job.o)
        }
        // Profilleiste und erhabene Schrift mit Grat wie mould_check / ridge_check in der App (deco.rs)
        "mould_check" => deco::mould_lines(&parse(a, "job")?),
        "deco_preview" => match a.get("kind").and_then(|v| v.as_str()).unwrap_or("") {
            "mould" => deco::mould_preview(&parse(a, "look")?, parse(a, "u0")?, parse(a, "u1")?, parse(a, "n")?),
            "ridge" => json!(deco::ridge_curve(parse(a, "inr")?, parse(a, "span")?, parse(a, "depth")?, parse(a, "angle")?, parse(a, "tipDia")?, parse(a, "n")?)),
            _ => Value::Null,
        },
        "ridge_check" => {
            let loops: Vec<Vec<deco::Pt>> = parse(a, "loops")?;
            deco::ridge_plan(&loops, &parse(a, "o")?)
        }
        "texture_check" => {
            let loops: Vec<Vec<deco::Pt>> = parse(a, "loops")?;
            deco::make_texture(&loops, &parse(a, "o")?).map(|t| json!(t)).unwrap_or_else(|e| json!({ "err": e }))
        }
        "small_parts_check" => smallparts::build(&parse(a, "job")?).unwrap_or_else(|e| json!({ "err": e })),
        "slot_ornament_check" => ornament::slot_ornament(&parse(a, "o")?).unwrap_or_else(|e| json!({ "err": e })),
        "gen_check" => generators::run(&parse(a, "job")?)?,
        "word_tiles_parts" => wordtiles::parts(a)?,
        "word_tiles_check" => {
            let job: wordtiles::Job = parse(a, "job")?;
            match want_of(a) {
                Some(w) => json!({ "diff": wordtiles::check(&job, w) }),
                None => wordtiles::run(&job).unwrap_or_else(|e| json!({ "err": e })),
            }
        }
        "shape_box_check" => {
            let job: shapebox::Job = parse(a, "job")?;
            match a.get("want") {
                // mit want: Rust rechnet und vergleicht wie cargo test (locker nur für die Kisten in shapebox.rs LOOSE)
                Some(w) if !w.is_null() => json!({ "diff": shapebox::check(&job, w) }),
                _ => shapebox::shape_box(&job.o),
            }
        }
        // Knoten-Editor: ein Knoten, „Aufs Bett“ (src/nodes/nodeRust.ts); die ganzen Graphen darunter nur für Tests
        "node_graph_node" => match a["kind"].as_str() {
            // Winkelfunktionen des Fensters, wo die Punkte früher dort gerechnet wurden
            Some("rect" | "polygon" | "star" | "frame" | "transform") => jsmath::with_window(|| nodegraph::node(a))?,
            // Formen-Bibliothek: die Pfad-Daten der gewählten Vorlage kommen von hier
            Some("libShape") => {
                let mut a = a.clone();
                let d = shapelib::shapes().into_iter().find(|s| a["params"]["shape"].as_str() == Some(s.id)).map(|s| s.d);
                if let Some(p) = a["params"].as_object_mut() {
                    p.insert("libD".into(), json!(d));
                }
                nodegraph::node(&a)?
            }
            _ => nodegraph::node(a)?,
        },
        // Knoten-Editor: Tabelle der Knoten und Vorlagen (nodedefs.rs), Regeln des Graphen (noderules.rs)
        "node_defs" => nodedefs::run(a),
        "node_rules" => noderules::run(a)?,
        "node_graph_put" => nodegraph::put(a)?,
        "node_graph_check" => nodegraph::evaluate(&parse(a, "job")?),
        "node_graph_place" => nodegraph::place(&parse(a, "job")?),
        "gcode_lint_check" => gcodelint::run(&parse(a, "job")?),
        // Fräs-G-Code: eine Datei je Werkzeug (Post-Prozessor „Werkzeugwechsel: eine Datei je Werkzeug“, cam.ts)
        "gcode_split_tools" => toolsplit::run(a),
        // Regeln je Maschinenart (lintKindOf in gcodeLint.ts)
        "gcode_lint_kind" => json!(gcodelint::lint_kind_of(&parse::<String>(a, "mode")?)),
        // Abbildungen der verknüpften Kopien einzeln (Tests)
        "mat_parts" => linkedcopies::mat_parts(a)?,
        "two_sided_clean" => json!(twosided::clean_setup(a.get("raw").unwrap_or(&Value::Null))),
        // Maschinenart je Bett (beds.ts): Arten aus der Projektdatei, nächstes Bett derselben Art
        "bed_modes_clean" => json!(bedmode::clean_modes(
            a.get("list").unwrap_or(&Value::Null),
            a.get("n").and_then(Value::as_u64).unwrap_or(0) as usize,
            a.get("fallback").unwrap_or(&Value::Null)
        )),
        "bed_next_same" => {
            let modes: Vec<String> = parse(a, "modes")?;
            json!(bedmode::next_same(&modes, a.get("from").and_then(Value::as_u64).unwrap_or(0) as usize).map_or(-1, |j| j as i64))
        }
        "magazine_clean" => json!(magazine::clean_magazine(a.get("raw").unwrap_or(&Value::Null))),
        // einzelne Fragen an das Magazin (magazine.ts): Platz suchen, Schritt für Schritt fragen?, Lage in der Zeichnung
        "magazine_parts" => magazine::parts(a)?,
        "magazine_forget" => {
            let prev: magazine::Magazine = parse(a, "prev")?;
            json!(magazine::forget_tests(&prev, &magazine::clean_magazine(a.get("raw").unwrap_or(&Value::Null))))
        }
        "rules_check" => {
            let calls: Vec<Vec<Value>> = parse(a, "calls")?;
            json!(calls.iter().map(|c| rules::call(c)).collect::<Vec<_>>())
        }
        "gen_result_check" => {
            let calls: Vec<Vec<Value>> = parse(a, "calls")?;
            json!(calls.iter().map(|c| genresult::call(c)).collect::<Vec<_>>())
        }
        "plasma_spot_check" => {
            let calls: Vec<Vec<Value>> = parse(a, "calls")?;
            json!(calls.iter().map(|c| plasmaspot::call(c)).collect::<Vec<_>>())
        }
        "pcb_job_check" => {
            let calls: Vec<Vec<Value>> = parse(a, "calls")?;
            json!(calls.iter().map(|c| pcbjob::call(c)).collect::<Vec<_>>())
        }
        "skin_check" => {
            let calls: Vec<Vec<Value>> = parse(a, "calls")?;
            json!(calls.iter().map(|c| onionskin::call(c)).collect::<Vec<_>>())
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
        Ok(a) => dispatch(cmd, &a).map_err(|e| json!(e)),
        Err(e) => Err(json!(format!("args: {e}"))),
    };
    // die Antwort gleich hineinschreiben (json!({ "ok": v }) würde sie erst ganz kopieren)
    let mut text = if out.is_ok() { b"{\"ok\":".to_vec() } else { b"{\"err\":".to_vec() };
    let written = serde_json::to_writer(&mut text, match &out { Ok(v) | Err(v) => v });
    text.push(b'}');
    if written.is_err() {
        text = b"{\"err\":\"answer\"}".to_vec();
    }
    let o = &mut *std::ptr::addr_of_mut!(OUT);
    *o = text;
    o.len()
}

/// Befehle mit Rohdaten statt JSON (Zahlen bitgenau): polyclip = derselbe Aufbau wie polyclip_check in der App
// ---- STL-Sitzung: das geschweißte Netz bleibt hier, Schnitte beim Schieben des Reglers brauchen es nicht neu ----
struct StlSession {
    mesh: stlslice::Welded,
    views: HashMap<String, (stlslice::View, stlslice::Slab)>,
}
thread_local! {
    /// grblHAL-Einstellungen der gewählten Maschine und die gemerkten der anderen (Kennung -> geladen, Stand)
    static HAL: std::cell::RefCell<(halinfo::Hal, HashMap<String, (bool, halinfo::Hal)>)> = std::cell::RefCell::new(Default::default());
    static STL: std::cell::RefCell<Option<StlSession>> = const { std::cell::RefCell::new(None) };
}

/// Rohdaten: u32 Punkte, u32 Dreiecke, dann x, y, z (f64) und die Ecken (u32, 3 je Dreieck)
fn stl_open(data: &[u8]) -> Result<Value, String> {
    let u32_at = |i: usize| -> Result<u32, String> { Ok(u32::from_le_bytes(data.get(i..i + 4).ok_or("stl_open: short")?.try_into().map_err(|_| "stl_open: short")?)) };
    let (nv, nt) = (u32_at(0)? as usize, u32_at(4)? as usize);
    if data.len() != 8 + nv * 24 + nt * 12 {
        return Err("stl_open: size".into());
    }
    let f64s = |at: usize| -> Vec<f64> { data[at..at + nv * 8].chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect() };
    let x = f64s(8);
    let y = f64s(8 + nv * 8);
    let z = f64s(8 + nv * 16);
    let tris: Vec<u32> = data[8 + nv * 24..].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    if tris.iter().any(|&t| t as usize >= nv) {
        return Err("stl_open: corner out of range".into());
    }
    STL.with(|s| *s.borrow_mut() = Some(StlSession { mesh: stlslice::Welded { x, y, z, tris }, views: HashMap::new() }));
    Ok(json!({ "ok": true }))
}

/// Auftrag an die offene Sitzung: op "slice" (Höhe), "best" (automatische Höhe), "features", "levels"
fn stl_run(a: &Value) -> Result<Value, String> {
    let view: String = parse(a, "view")?;
    STL.with(|s| {
        let mut g = s.borrow_mut();
        let ses = g.as_mut().ok_or("stl: no mesh open")?;
        if !ses.views.contains_key(&view) {
            let vc = stlslice::view_coords(&ses.mesh, &view)?;
            let slab = stlslice::slab_index(&ses.mesh, &vc);
            ses.views.insert(view.clone(), (vc, slab));
        }
        let (vc, slab) = &ses.views[&view];
        let m = &ses.mesh;
        match a.get("op").and_then(|v| v.as_str()) {
            Some("slice") => Ok(json!(stlslice::slice_mesh(m, vc, slab, parse(a, "height")?))),
            Some("best") => Ok(json!(stlslice::find_best_height(m, vc, slab, a.get("samples").and_then(|v| v.as_u64()).unwrap_or(40) as usize))),
            Some("features") => Ok(stlslice::recognize_features(m, vc, slab)),
            Some("levels") => Ok(json!(stlslice::floor_levels(m, vc))),
            Some("range") => Ok(json!({ "minW": vc.min_w, "maxW": vc.max_w })),
            _ => Err("stl: op".into()),
        }
    })
}

fn dispatch_raw(cmd: &str, data: &[u8]) -> Result<Value, String> {
    match cmd {
        "polyclip" => polyclip::run_body(data),
        "stl_open" => stl_open(data),
        // Materialabtrag der Simulation (simcarve.rs) wie live_carve_open in der App: das Programm als Rohdaten
        "live_carve_open" => simcarve::session_open(data),
        // Material-Platte (stockgrid.rs): Raster (ein Byte je Zelle) → Lauflängen-Text
        "stock_encode" => Ok(json!(stockgrid::encode(data))),
        // PDF sofort im Fenster lesen (Rohdaten hin, { ok: … } zurück)
        // Bild nachzeichnen sofort im Fenster: Auftrag wie traceBody() (Kopf + Graustufen), Antwort { otsu, paths }
        // Text-Werkzeug: Umrisse der gezeichneten Buchstaben (Kopf {w, h, mmPerPx} + Graustufen)
        "text_loops_now" => imagetrace::text_loops_body(data),
        // Haltepunkte der Simulation (rules.rs halt_lines): das Programm als Text, Zeilen getrennt durch \n – ohne den
        // Umweg über eine JSON-Liste aller Zeilen (bei großen Programmen sonst gut 0,1 s)
        // Sprungmarken beim Laden eines Jobs (jobresume.rs): der Text roh statt als JSON-Zeichenkette
        "resume_marks_now" => Ok(jobresume::resume_marks(std::str::from_utf8(data).map_err(|e| e.to_string())?)),
        // Fingerabdruck einer Aufteilung (seamsplit.rs): der Text roh, Zeichen für Zeichen
        "split_fingerprint" => Ok(json!(seamsplit::fingerprint(std::str::from_utf8(data).map_err(|e| e.to_string())?)?)),
        "halt_lines_now" => Ok(json!(rules::halt_lines_of(std::str::from_utf8(data).map_err(|e| e.to_string())?.split('\n')))),
        "trace_now" => {
            let (o, gray) = imagetrace::split_body(data)?;
            Ok(json!(imagetrace::run(&gray, &o)))
        }
        // nur die Schwelle nach Otsu aus Graustufen (f32, little-endian)
        "trace_otsu" => {
            let gray: Vec<f32> = data.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            Ok(json!(imagetrace::otsu(&gray)))
        }
        // Material erkennen sofort im Fenster: 4 Bytes Länge, Auftrag (JSON), dann die Bilder (RGBA); Antwort wie material_detect_check
        "material_now" => {
            if data.len() < 4 {
                return Err("material_now: no header".into());
            }
            let n = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
            let head = data.get(4..4 + n).ok_or("material_now: header too short")?;
            let job: materialdetect::Job = serde_json::from_slice(head).map_err(|e| e.to_string())?;
            Ok(materialdetect::run(&data[4 + n..], &job))
        }
        // Foto-V-Carve: Kopf (Einstellungen, Rastergröße) + Raster wie beim App-Befehl photo_check
        "photo_now" => {
            let (head, g) = photovcarve::split_body(data)?;
            Ok(photovcarve::run(&head, &g))
        }
        "import_pdf_now" => Ok(json!({ "ok": importpdf::parse_pdf(data) })),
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
// nach Bewegung i (Anteil frac) als Netze holen (früher LatheReplay + partMeshes in src/lathe/latheSim.ts). Es gibt genau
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

// ---------------------------------------------------------------------------------------------------------------------
// ROHDATEN HINEIN, ROHDATEN HERAUS (für große Zahlenlisten): Antwort = 4 Byte Länge eines JSON-Kopfs, der Kopf, dann
// die Listen (little endian). Fehler: leere Antwort, der Text steht dann als JSON {"err"} – siehe wasm_bin_err.
// ---------------------------------------------------------------------------------------------------------------------

fn bin_with_head(head: &Value, lists: &[&[u8]]) -> Vec<u8> {
    let h = serde_json::to_vec(head).unwrap_or_default();
    let mut out = Vec::with_capacity(4 + h.len() + lists.iter().map(|l| l.len()).sum::<usize>());
    out.extend_from_slice(&(h.len() as u32).to_le_bytes());
    out.extend_from_slice(&h);
    for l in lists {
        out.extend_from_slice(l);
    }
    out
}
/// Auftrag zerlegen: u32 Kopflänge, Kopf (JSON), dann Rohdaten
fn head_body(data: &[u8]) -> Result<(Value, &[u8]), String> {
    let n = u32::from_le_bytes(data.get(..4).ok_or("no header")?.try_into().map_err(|_| "no header")?) as usize;
    let head = serde_json::from_slice(data.get(4..4 + n).ok_or("header too short")?).map_err(|e| e.to_string())?;
    Ok((head, &data[4 + n..]))
}
fn le_f32(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// Drehachse (rotarysim.rs): das gelesene Programm wickeln wie wrapSimProgram in src/sim/rotarySim.ts. Hinein wie
/// rotary_sim_check (rotarySimBody); heraus der Kopf {n, bounds, cut, aMin, aMax, alongY, plain, theta, raster, face}
/// und die Listen x0 y0 z0 x1 y1 z1 dur [durPlain] depth [theta] [Raster x0 … z1] als f32, type als u8, line als u32,
/// t0 als f64, [face als i16]
fn rotary_wrap(data: &[u8]) -> Result<Vec<u8>, String> {
    let (head, p) = rotarysim::split_body(data)?;
    let w = rotarysim::wrap_sim_program(&p, head.r, head.mode == "a", &head.o);
    let h = json!({ "n": w.n, "bounds": w.bounds, "cut": w.cut.map(|(a, b)| [a, b]), "aMin": w.a_min, "aMax": w.a_max, "alongY": w.along_y,
        "plain": w.dur_plain.is_some(), "theta": w.theta.is_some(), "raster": w.raster.is_some(),
        "face": w.raster.as_ref().is_some_and(|r| r.face.is_some()) });
    let mut lists: Vec<Vec<u8>> = vec![le_f32(&w.x0), le_f32(&w.y0), le_f32(&w.z0), le_f32(&w.x1), le_f32(&w.y1), le_f32(&w.z1), le_f32(&w.dur)];
    if let Some(d) = &w.dur_plain {
        lists.push(le_f32(d));
    }
    lists.push(le_f32(&w.depth));
    if let Some(t) = &w.theta {
        lists.push(le_f32(t));
    }
    if let Some(r) = &w.raster {
        for l in [&r.x0, &r.y0, &r.z0, &r.x1, &r.y1, &r.z1] {
            lists.push(le_f32(l));
        }
    }
    lists.push(w.kind.clone());
    lists.push(w.line.iter().flat_map(|x| x.to_le_bytes()).collect());
    lists.push(w.t0.iter().flat_map(|x| x.to_le_bytes()).collect());
    if let Some(f) = w.raster.as_ref().and_then(|r| r.face.as_ref()) {
        lists.push(f.iter().flat_map(|x| x.to_le_bytes()).collect());
    }
    let refs: Vec<&[u8]> = lists.iter().map(|l| l.as_slice()).collect();
    Ok(bin_with_head(&h, &refs))
}

fn dispatch_bin(cmd: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    match cmd {
        // Fräser-Netz und Werkzeug-Bild (toolmesh.rs) wie tool_mill / tool_picture der
        // Rust-Oberfläche – hier für den Fall ohne Oberfläche (Tests). Eingabe: der Auftrag als JSON, Antwort: {} und die Bytes
        "toolmesh_mill" => Ok(bin_with_head(&json!({}), &[&toolmesh::mill_bytes(&serde_json::from_slice(data).map_err(|e| e.to_string())?)])),
        // Futter, Reitstock, Werkzeug der Drehbank (src-ui/lathemesh.rs, wie lathe_part der Oberfläche).
        // Eingabe { name, spec }; Antwort {} und die Bytes von lathemesh::part_bytes. "lathe_outline" { tool }: Kopf { pts } = Umriss der Schneide
        "lathe_part" => {
            let v: Value = serde_json::from_slice(data).map_err(|e| e.to_string())?;
            let name = v.get("name").and_then(|x| x.as_str()).ok_or("name")?;
            let spec = v.get("spec").map(|x| x.to_string()).unwrap_or_default();
            Ok(bin_with_head(&json!({}), &[&lathemesh::part_bytes(name, &spec)?]))
        }
        "toolmesh_picture" => Ok(bin_with_head(&json!({}), &[&toolmesh::picture(&serde_json::from_slice(data).map_err(|e| e.to_string())?)?])),
        // 3MF / OBJ einlesen (meshimport.rs, wie import_mesh_data in der App): meshBody aus stlMesh.ts. Antwort: Kopf
        // { err } (Fehler-Art, z. B. "badIndex line 3"; dann keine Daten) oder {}, dann die Eckpunkte als f32
        "import_mesh" => {
            let r = meshimport::split_body(data).and_then(|(h, d)| meshimport::positions_raw(&h, d));
            Ok(match r {
                Ok(raw) => bin_with_head(&json!({}), &[&raw]),
                Err(e) => bin_with_head(&json!({ "err": e }), &[]),
            })
        }
        // SVG-Datei lesen (svgdoc.rs): Kopf { paths: [[n, closed, key, layer]], circles: [[key, layer]], skippedPath,
        // skippedText, skippedImage, w, h } und alle Punkte als f64 (Pfade, dann Kreise cx, cy, r) – oder { err }
        "svg_doc" => Ok(match svgdoc::read(&String::from_utf8_lossy(data)) {
            Ok(d) => {
                let (head, nums) = svgdoc::to_bin(&d);
                bin_with_head(&head, &[&nums])
            }
            Err(e) => bin_with_head(&json!({ "err": e }), &[]),
        }),
        // ZIP: Inhaltsverzeichnis (zipread.rs). Antwort: Kopf { names, cand } oder { err: "zip-invalid" }
        "zip_list" => Ok(match zipread::directory(data) {
            Ok(d) => bin_with_head(&json!({ "names": d.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
                "cand": d.iter().map(|i| i.cand).collect::<Vec<_>>() }), &[]),
            Err(e) => bin_with_head(&json!({ "err": e }), &[]),
        }),
        // ZIP: ausgewählte Dateien entpacken. Daten: u32 Kopflänge, Kopf { pick, maxFiles, maxFile, maxTotal }, ZIP.
        // Antwort: Kopf { names, sizes } und die Dateien hintereinander, oder { err: "too-big" | "zip-invalid" }
        "zip_files" => {
            if data.len() < 4 {
                return Err("zip_files: data".into());
            }
            let hl = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
            let a: Value = serde_json::from_slice(data.get(4..4 + hl).ok_or("zip_files: head")?).map_err(|e| e.to_string())?;
            let pick: Vec<usize> = parse(&a, "pick")?;
            let lim = |k: &str| a.get(k).and_then(|x| x.as_f64()).filter(|x| *x >= 0.0).map(|x| x as usize).ok_or(format!("zip_files: {k}"));
            Ok(match zipread::files(&data[4 + hl..], &pick, lim("maxFiles")?, lim("maxFile")?, lim("maxTotal")?) {
                Ok(f) => {
                    let head = json!({ "names": f.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), "sizes": f.iter().map(|x| x.1.len()).collect::<Vec<_>>() });
                    let refs: Vec<&[u8]> = f.iter().map(|x| x.1.as_slice()).collect();
                    bin_with_head(&head, &refs)
                }
                Err(e) => bin_with_head(&json!({ "err": e }), &[]),
            })
        }
        "rotary_wrap" => rotary_wrap(data),
        // Material-Platte: Kopf { len } + Lauflängen-Text → ein Byte je Zelle
        "stock_decode" => {
            let (head, body) = head_body(data)?;
            let len = head.get("len").and_then(|v| v.as_u64()).filter(|n| *n <= 1 << 28).ok_or("stock_decode: len")? as usize;
            Ok(bin_with_head(&json!({}), &[&stockgrid::decode(std::str::from_utf8(body).map_err(|e| e.to_string())?, len)]))
        }
        // Dreiecksliste (f32, 9 je Dreieck) prüfen und messen (meshimport.rs): Kopf { ok, min, max } (leer: null-Werte)
        "mesh_check" => {
            let f: Vec<f32> = data.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
            let s = meshimport::summary(&f);
            let ok = !f.is_empty() && data.len() % 36 == 0 && f.iter().all(|v| v.is_finite());
            Ok(bin_with_head(&json!({ "ok": ok, "min": s.min, "max": s.max }), &[]))
        }
        // Körper für Anzeige und STL-Datei (shellout.rs): Kopf { op: normals | bounds | stl, header? }, dann die Dreiecke als f64
        "shells" => {
            let (head, body) = head_body(data)?;
            let t: Vec<f64> = body.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect();
            match head.get("op").and_then(|v| v.as_str()) {
                Some("normals") => Ok(bin_with_head(&json!({}), &[&le_f32(&shellout::normals(&t))])),
                Some("bounds") => Ok(bin_with_head(&json!({ "b": shellout::bounds(&t) }), &[])),
                Some("stl") => Ok(bin_with_head(&json!({}), &[&shellout::stl(&t, head.get("header").and_then(|v| v.as_str()).unwrap_or(""))])),
                _ => Err("shells: op".into()),
            }
        }
        // Fräsergebnis als Netz (carvemesh.rs): Kopf (u32 Länge + JSON { nx, ny, x0, y0, cs, t, smooth, cyl?, shift? }), dann die Höhen als f32.
        // Antwort: Kopf { verts, n }, dann je Eckpunkt 8 × f32, dann n Eckennummern als u32
        "carve_surface" => {
            if data.len() < 4 {
                return Err("carve_surface: data".into());
            }
            let hl = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
            let head: Value = serde_json::from_slice(data.get(4..4 + hl).ok_or("carve_surface: head")?).map_err(|e| e.to_string())?;
            let f = |k: &str| head.get(k).and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
            let (nx, ny) = (f("nx") as usize, f("ny") as usize);
            let rest = &data[4 + hl..];
            if rest.len() != nx * ny * 4 || !(f("cs") > 0.0) {
                return Err("carve_surface: grid".into());
            }
            let h: Vec<f32> = rest.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            let smooth = head.get("smooth").and_then(|v| v.as_bool()).unwrap_or(true);
            // rundes Teil: { cyl: Radius, shift: Drehung } – Netz um die Achse wickeln (y = Bogen, z = Abstand von der Achse);
            // ebene Rechtecke dann nur eine Zeile hoch (sonst Sehnen quer durchs Teil)
            let cyl = f("cyl") > 0.0;
            let mut s = carvemesh::carve_surface_rows(&h, nx, ny, f("x0"), f("y0"), f("cs"), f("t"), smooth, if cyl { 1 } else { usize::MAX });
            if cyl {
                carvemesh::wrap_cylinder(&mut s, f("cyl"), if f("shift").is_finite() { f("shift") } else { 0.0 });
            }
            let head = json!({ "verts": s.data.len() / 8, "n": s.index.len() }).to_string();
            let mut out = (head.len() as u32).to_le_bytes().to_vec();
            out.extend(head.as_bytes());
            out.reserve(s.data.len() * 4 + s.index.len() * 4);
            for v in &s.data {
                out.extend(v.to_le_bytes());
            }
            for v in &s.index {
                out.extend(v.to_le_bytes());
            }
            Ok(out)
        }
        // Teile als 3D-Körper (partsmesh.rs): Kopf (u32 Länge + JSON { sizes: Punkte je Kontur, b: [x0, y0, x1, y1], t, sheet }),
        // dann alle Punkte als f64 (x, y). Antwort: Kopf { parts, bodies: [[Deckel, uv, Boden, Seiten, Licht] Anzahl Zahlen] }
        // (oder { error } wie polygon-clipping), dann die Zahlen aller Körper als f32 in dieser Reihenfolge
        "parts_scene" => {
            let hl = u32::from_le_bytes(data.get(..4).ok_or("parts_scene: data")?.try_into().map_err(|_| "parts_scene: data")?) as usize;
            let head: Value = serde_json::from_slice(data.get(4..4 + hl).ok_or("parts_scene: head")?).map_err(|e| e.to_string())?;
            let nums: Vec<f64> = data[4 + hl..].chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect();
            let sizes: Vec<usize> = head.get("sizes").and_then(|v| v.as_array()).ok_or("parts_scene: sizes")?
                .iter().map(|v| v.as_u64().unwrap_or(0) as usize).collect();
            if sizes.iter().sum::<usize>() * 2 != nums.len() {
                return Err("parts_scene: points".into());
            }
            let mut at = 0;
            let rings: Vec<partsmesh::Ring> = sizes.iter().map(|&n| {
                let r = nums[at..at + n * 2].chunks_exact(2).map(|c| [c[0], c[1]]).collect();
                at += n * 2;
                r
            }).collect();
            let bb: Vec<f64> = head.get("b").and_then(|v| v.as_array()).map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default();
            if bb.len() != 4 {
                return Err("parts_scene: b".into());
            }
            let b = partsmesh::Rect { x0: bb[0], y0: bb[1], x1: bb[2], y1: bb[3] };
            let t = head.get("t").and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
            let sheet = head.get("sheet").and_then(|v| v.as_bool()).unwrap_or(false);
            let (head, bodies) = match partsmesh::parts(rings, b, t, sheet) {
                Ok((n, bodies)) => {
                    let lens: Vec<[usize; 5]> = bodies.iter().map(|o| [o.top.len(), o.uv.len(), o.bottom.len(), o.side.len(), o.side_n.len()]).collect();
                    (json!({ "parts": n, "bodies": lens }), bodies)
                }
                Err(e) => (json!({ "error": e }), vec![]),
            };
            let head = head.to_string();
            let mut out = (head.len() as u32).to_le_bytes().to_vec();
            out.extend(head.as_bytes());
            for o in &bodies {
                for v in o.top.iter().chain(&o.uv).chain(&o.bottom).chain(&o.side).chain(&o.side_n) {
                    out.extend(v.to_le_bytes());
                }
            }
            Ok(out)
        }
        // eine Fläche als Körper von z0 bis z1 (partsmesh.rs): JSON { mp, z0, z1, b: [x0, y0, x1, y1] (Bild auf dem Deckel) }.
        // Antwort: Kopf { n: [Deckel, uv, Boden, Seiten, Licht] Anzahl Zahlen }, dann die Zahlen als f32
        "extrude_body" => {
            let a: Value = serde_json::from_slice(data).map_err(|e| e.to_string())?;
            let mp: polyclip::Multi = parse(&a, "mp")?;
            let b: [f64; 4] = parse(&a, "b")?;
            let o = partsmesh::extrude(&mp, parse(&a, "z0")?, parse(&a, "z1")?, partsmesh::Rect { x0: b[0], y0: b[1], x1: b[2], y1: b[3] });
            let l = [&o.top, &o.uv, &o.bottom, &o.side, &o.side_n];
            Ok(bin_with_head(&json!({ "n": l.map(|v| v.len()) }), &l.map(|v| le_f32(v)).iter().map(|v| v.as_slice()).collect::<Vec<_>>()))
        }
        // Relief-Höhenfeld (relief.rs field_op): Kopf { op, nx, ny, w, h, … } + z als f32 → Kopf { v } + Dreiecke als f32
        "relief_field" => {
            let (head, body) = head_body(data)?;
            let (v, tris) = relief::field_op(&head, body)?;
            Ok(bin_with_head(&v, &[&le_f32(&tris)]))
        }
        // Raster des Materialabtrags fürs Fenster (simcarve.rs): Rohdaten wie live_carve_open → Kopf { grid }, Abschnitte i32
        "live_grid" => {
            let (head, sect) = simcarve::grid_answer(data)?;
            Ok(bin_with_head(&head, &[&sect.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()]))
        }
        // Fahrten der Drehbank aus einem gelesenen Programm (lathesim.rs): Kopf { n, k, tools: [[Nummer, Drehstahl?]] }, dann
        // x0 z0 x1 z1 als f64, Zeile je Bewegung als u32, die Zeilen als Text. Antwort: z0 r0 z1 r1 als f64, Werkzeug als i32
        "lathe_moves" => {
            let (head, body) = head_body(data)?;
            let (n, k): (usize, f64) = (parse(&head, "n")?, parse(&head, "k")?);
            let tools: Vec<(f64, bool)> = parse(&head, "tools")?;
            let at = n.checked_mul(36).filter(|at| *at <= body.len()).ok_or("lathe_moves: data")?;
            let text = std::str::from_utf8(&body[at..]).map_err(|_| "lathe_moves: text")?;
            let per_line = lathesim::line_tools(text.split('\n'), &tools);
            let f: Vec<f64> = body[..n * 32].chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect();
            let mut out = Vec::with_capacity(at);
            for (list, div) in [(1, 1.0), (0, k), (3, 1.0), (2, k)] {
                out.extend(f[list * n..(list + 1) * n].iter().flat_map(|v| (v / div).to_le_bytes()));
            }
            for c in body[n * 32..at].chunks_exact(4) {
                let line = u32::from_le_bytes(c.try_into().unwrap()) as usize;
                out.extend(per_line.get(line).or(per_line.last()).copied().unwrap_or(-1).to_le_bytes());
            }
            Ok(bin_with_head(&json!({}), &[&out]))
        }
        // Bahnen der Drehbank als Linien (lathesim.rs): Kopf { n, side }, dann z0 r0 z1 r1 als f64, Eilgang als u8. Antwort:
        // Kopf { feed: Anzahl Zahlen }, dann Vorschub und Eilgang als f32
        "lathe_lines" => {
            let (head, body) = head_body(data)?;
            let n: usize = parse(&head, "n")?;
            if n.checked_mul(33) != Some(body.len()) {
                return Err("lathe_lines: data".into());
            }
            let f = |list: usize, m: usize| f64::from_le_bytes(body[(list * n + m) * 8..][..8].try_into().unwrap());
            let moves: Vec<lathesim::Move> = (0..n).map(|m| lathesim::Move { z0: f(0, m), r0: f(1, m), z1: f(2, m), r1: f(3, m), rapid: body[n * 32 + m] != 0, tool: -1, line: 0.0 }).collect();
            let (feed, rapid) = lathesim::path_lines(&moves, parse(&head, "side")?);
            let f32s = |v: &[f64]| le_f32(&v.iter().map(|x| *x as f32).collect::<Vec<_>>());
            Ok(bin_with_head(&json!({ "feed": feed.len() }), &[&f32s(&feed), &f32s(&rapid)]))
        }
        // rundes Teil (partsmesh.rs): JSON { len, r, shift }. Antwort: Kopf { n: [Mantel, Licht, uv, Stirnseiten] }, dann f32
        "cylinder_body" => {
            let a: Value = serde_json::from_slice(data).map_err(|e| e.to_string())?;
            let (len, r, shift) = (parse(&a, "len")?, parse(&a, "r")?, parse(&a, "shift")?);
            jsmath::install_window(&window_trig::TRIG);
            let l = jsmath::with_window(|| partsmesh::cylinder(len, r, shift));
            Ok(bin_with_head(&json!({ "n": l.each_ref().map(|v| v.len()) }), &l.each_ref().map(|v| le_f32(v)).iter().map(|v| v.as_slice()).collect::<Vec<_>>()))
        }
        // Höhenraster um 90° drehen (partsmesh.rs): Kopf { nx, ny } + f32 → f32 (ny × nx)
        "grid_turn" => {
            let (head, body) = head_body(data)?;
            let (nx, ny): (usize, usize) = (parse(&head, "nx")?, parse(&head, "ny")?);
            if nx.checked_mul(ny).and_then(|n| n.checked_mul(4)) != Some(body.len()) {
                return Err("grid_turn: grid".into());
            }
            let h: Vec<f32> = body.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
            Ok(bin_with_head(&json!({}), &[&le_f32(&partsmesh::turn_grid(&h, nx, ny))]))
        }
        // Gewindeflanken für die 3D-Ansicht (partsmesh.rs): JSON { top, threads: [{ cx, cy, P, length, majorD, minorD,
        // internal, left }] }. Antwort: Kopf { m: [[Flanken, Licht, Ringe] Anzahl Zahlen] }, dann die Zahlen als f32
        "thread_meshes" => {
            let a: Value = serde_json::from_slice(data).map_err(|e| e.to_string())?;
            let top = a.get("top").and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
            let list: Vec<partsmesh::Thread> = a.get("threads").and_then(|v| v.as_array()).ok_or("thread_meshes: threads")?
                .iter().map(|t| {
                    let f = |k: &str| t.get(k).and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
                    let b = |k: &str| t.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
                    partsmesh::Thread { cx: f("cx"), cy: f("cy"), p: f("P"), length: f("length"), major_d: f("majorD"), minor_d: f("minorD"),
                        internal: b("internal"), left: b("left") }
                }).collect();
            let m = partsmesh::threads(&list, top);
            let head = json!({ "m": m.iter().map(|(w, n, c)| [w.len(), n.len(), c.len()]).collect::<Vec<_>>() }).to_string();
            let mut out = (head.len() as u32).to_le_bytes().to_vec();
            out.extend(head.as_bytes());
            for (w, n, c) in &m {
                for v in w.iter().chain(n).chain(c) {
                    out.extend(v.to_le_bytes());
                }
            }
            Ok(out)
        }
        // Fußabdruck einer Form auf der Platte (stockgrid.rs): JSON { shape, grid, R }. Antwort: Kopf { n, c: [von, bis], r: [von, bis] }, dann n Zellen
        // als i32-Paare (Spalte, Zeile) für footprintRust in stockCore.ts
        "stock_footprint" => {
            let a: Value = serde_json::from_slice(data).map_err(|e| e.to_string())?;
            let g: stockgrid::Grid = parse(&a, "grid")?;
            let big_r = a.get("R").and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
            let cells = stockgrid::footprint_flat(a.get("shape").unwrap_or(&Value::Null), &g, big_r);
            let range = |k: usize| {
                let it = || cells.iter().skip(k).step_by(2);
                json!([it().min(), it().max()])
            };
            let head = json!({ "n": cells.len() / 2, "c": range(0), "r": range(1) }).to_string();
            let mut out = (head.len() as u32).to_le_bytes().to_vec();
            out.extend(head.as_bytes());
            for v in &cells {
                out.extend(v.to_le_bytes());
            }
            Ok(out)
        }
        // ganzes Fräsergebnis für die 3D-Ansicht (carvescene.rs): Kopf (u32 Länge + JSON { kind: "flat"|"cyl", nx, ny, x0, y0,
        // cell, t | d }), dann die Höhen als f32. Antwort: Kopf { verts, n, a, b }, dann Oberfläche (8 × f32 je Eckpunkt,
        // n × u32), dann a und b Zahlen als f32 (flach: Unterseite, Seiten; rund: Stirnseiten, leer)
        // G-Code für 3D-Fräsen (gcode3d.rs, früher gcode3d/stats3d in src/cam3d.ts): u32 Kopflänge, Kopf-JSON { name,
        // rough, finish (je { tool, allowance, stepDown } oder null), texts, spindle, toolTable, defaultPlunge, rotary, stats },
        // dann die Bahnen (je u32 kind, u32 layer, f64 top, f64 a, u32 n, n × f32). Antwort: Kopf { n } + G-Code als Text,
        // bei stats nur der Kopf { rough, finish, minutes }
        // Import: offene Linien verbinden (importjoin.rs, früher joinPaths in src/importers/common.ts): u32 Kopflänge, Kopf
        // { tol, paths: [{ n, closed, keys?, layer? }] }, dann je Punkt x, y als f64. Antwort genauso aufgebaut.
        "carve_tools" => {
            if data.len() < 4 {
                return Err("carve_tools: data".into());
            }
            let hl = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
            let a: Value = serde_json::from_slice(data.get(4..4 + hl).ok_or("carve_tools: head")?).map_err(|e| e.to_string())?;
            let text = std::str::from_utf8(&data[4 + hl..]).map_err(|_| "carve_tools: text")?;
            let head = carvetools::run(&a, text)?.to_string();
            let mut out = (head.len() as u32).to_le_bytes().to_vec();
            out.extend(head.as_bytes());
            Ok(out)
        }
        "import_join" => {
            if data.len() < 4 {
                return Err("import_join: data".into());
            }
            let hl = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
            let a: Value = serde_json::from_slice(data.get(4..4 + hl).ok_or("import_join: head")?).map_err(|e| e.to_string())?;
            let nums: Vec<f64> = data[4 + hl..].chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect();
            let list = a["paths"].as_array().ok_or("import_join: paths")?;
            let mut paths = Vec::with_capacity(list.len());
            let mut o = 0usize;
            for p in list {
                let n = p["n"].as_u64().ok_or("import_join: n")? as usize;
                let pts: Vec<[f64; 2]> = nums.get(o..o + 2 * n).ok_or("import_join: points")?.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
                o += 2 * n;
                let keys = p.get("keys").and_then(|k| k.as_array()).map(|k| k.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect());
                let layer = p.get("layer").and_then(|l| l.as_str()).map(|l| l.to_string());
                paths.push(importjoin::ImpPath { pts, closed: p["closed"].as_bool().unwrap_or(false), origin: importjoin::Origin { keys, layer } });
            }
            if o != nums.len() {
                return Err("import_join: points".into());
            }
            let tol = a["tol"].as_f64().ok_or("import_join: tol")?;
            let r = importjoin::join(&paths, tol);
            let head: Vec<Value> = r.iter().map(|p| {
                let mut h = json!({ "n": p.pts.len(), "closed": p.closed });
                if let Some(k) = &p.origin.keys { h["keys"] = json!(k); }
                if let Some(l) = &p.origin.layer { h["layer"] = json!(l); }
                h
            }).collect();
            let head = json!({ "paths": head }).to_string();
            let mut out = (head.len() as u32).to_le_bytes().to_vec();
            out.extend(head.as_bytes());
            for p in &r {
                for q in &p.pts {
                    out.extend(q[0].to_le_bytes());
                    out.extend(q[1].to_le_bytes());
                }
            }
            Ok(out)
        }
        "cam3d_gcode" => {
            if data.len() < 4 {
                return Err("cam3d_gcode: data".into());
            }
            let hl = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
            let a: Value = serde_json::from_slice(data.get(4..4 + hl).ok_or("cam3d_gcode: head")?).map_err(|e| e.to_string())?;
            let paths = gcode3d::read_paths(&data[4 + hl..])?;
            let num = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_f64()).unwrap_or(f64::NAN);
            let text = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let op = |k: &str| -> Option<gcode3d::Op> {
                let o = a.get(k).filter(|o| o.is_object())?;
                let t = o.get("tool")?;
                Some(gcode3d::Op {
                    tool: gcode3d::Tool { name: text(t, "name"), diameter: num(t, "diameter"), feedrate: num(t, "feedrate"),
                        plunge_feed: num(t, "plungeFeed"), rpm: num(t, "rpm"), ramp_angle: num(t, "rampAngle"), change: text(t, "change") },
                    allowance: num(o, "allowance"), step_down: num(o, "stepDown"),
                })
            };
            let out = |head: Value, body: &[u8]| {
                let head = head.to_string();
                let mut out = (head.len() as u32).to_le_bytes().to_vec();
                out.extend(head.as_bytes());
                out.extend(body);
                out
            };
            if a.get("stats").and_then(|v| v.as_bool()).unwrap_or(false) {
                let feed = |k: &str| a.get(k).and_then(|o| o.get("tool")).map_or(f64::NAN, |t| num(t, "feedrate"));
                let s = gcode3d::stats(&paths, feed("rough"), feed("finish"), feed("engrave"), f64::NAN);
                return Ok(out(json!({ "rough": s[0], "finish": s[1], "minutes": s[2] }), &[]));
            }
            let texts = a.get("texts").and_then(|v| v.as_object()).ok_or("cam3d_gcode: texts")?
                .iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect();
            let job = gcode3d::Job { name: text(&a, "name"), rough: op("rough"), finish: op("finish"), engrave: op("engrave"), cutout: None, texts, spindle: text(&a, "spindle"),
                tool_table: a.get("toolTable").and_then(|v| v.as_bool()).unwrap_or(false), default_plunge: num(&a, "defaultPlunge"),
                rotary: text(&a, "rotary") };
            let g = gcode3d::gcode(&paths, &job);
            Ok(out(json!({ "n": g.len() }), g.as_bytes()))
        }
        "carve_scene" => {
            if data.len() < 4 {
                return Err("carve_scene: data".into());
            }
            let hl = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
            let head: Value = serde_json::from_slice(data.get(4..4 + hl).ok_or("carve_scene: head")?).map_err(|e| e.to_string())?;
            let f = |k: &str| head.get(k).and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
            let (nx, ny) = (f("nx") as usize, f("ny") as usize);
            let rest = &data[4 + hl..];
            if nx == 0 || ny == 0 || rest.len() != nx * ny * 4 || !(f("cell") > 0.0) {
                return Err("carve_scene: grid".into());
            }
            let h: Vec<f32> = rest.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            let r = carvescene::Carve { h: &h, nx, ny, x0: f("x0"), y0: f("y0"), cell: f("cell") };
            let s = match head.get("kind").and_then(|v| v.as_str()) {
                Some("cyl") if f("d") > 0.0 => carvescene::cylinder(&r, f("d")),
                Some("flat") if f("t").is_finite() => carvescene::flat(&r, f("t")),
                _ => return Err("carve_scene: kind".into()),
            };
            let head = json!({ "verts": s.surf.data.len() / 8, "n": s.surf.index.len(), "a": s.a.len(), "b": s.b.len(), "uvmm": s.uvmm }).to_string();
            let mut out = (head.len() as u32).to_le_bytes().to_vec();
            out.extend(head.as_bytes());
            out.reserve((s.surf.data.len() + s.surf.index.len() + s.a.len() + s.b.len()) * 4);
            for v in &s.surf.data {
                out.extend(v.to_le_bytes());
            }
            for v in &s.surf.index {
                out.extend(v.to_le_bytes());
            }
            for v in s.a.iter().chain(&s.b) {
                out.extend(v.to_le_bytes());
            }
            Ok(out)
        }
        // einen Schritt der Simulation rechnen (Auftrag als JSON { id, i, u, ms }); Antwort wie live_carve_step in der App
        "live_carve_step" => {
            let a: Value = serde_json::from_slice(data).map_err(|e| e.to_string())?;
            let f = |k: &str| a.get(k).and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
            simcarve::session_step(f("id") as u32, f("i"), f("u"), f("ms"))
        }
        // STL lesen und Ecken verschweißen (stlslice.rs): "stl_read" = die Datei, "stl_weld" = Dreiecke als f32 (3MF, OBJ, STEP).
        // Antwort: Kopf { format, triangles, vertices, min, max } (oder { error }), dann x, y, z als f64, die Dreiecke als
        // f32 (nur bei stl_read) und die Eckennummern als u32
        "stl_read" | "stl_weld" => {
            let mesh = if cmd == "stl_read" {
                match stlslice::read_stl(data) {
                    Ok(m) => m,
                    Err(e) => {
                        let head = json!({ "error": e }).to_string();
                        let mut out = (head.len() as u32).to_le_bytes().to_vec();
                        out.extend(head.as_bytes());
                        return Ok(out);
                    }
                }
            } else {
                if data.len() % 36 != 0 {
                    return Err("stl_weld: data".into());
                }
                let positions: Vec<f32> = data.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
                stlslice::Mesh { positions, min: [0.0; 3], max: [0.0; 3] }
            };
            let w = stlslice::weld_mesh(&mesh);
            let head = json!({
                "format": if cmd == "stl_read" { if stlslice::is_binary(data) { "binary" } else { "ascii" } } else { "positions" },
                "triangles": mesh.positions.len() / 9, "vertices": w.x.len(), "min": mesh.min, "max": mesh.max,
            })
            .to_string();
            let mut out = (head.len() as u32).to_le_bytes().to_vec();
            out.extend(head.as_bytes());
            for v in w.x.iter().chain(&w.y).chain(&w.z) {
                out.extend(v.to_le_bytes());
            }
            if cmd == "stl_read" {
                for v in &mesh.positions {
                    out.extend(v.to_le_bytes());
                }
            }
            for t in &w.tris {
                out.extend(t.to_le_bytes());
            }
            Ok(out)
        }
        // Drehachse + 3D-Modell wie rotary3d_run in der App: Kopf (JSON) + f32 hinein, Antwort Kopf + f32 (rotary3d.rs run_raw)
        "rotary3d_run" => {
            let (head, d) = rotary3d::split_body(data)?;
            rotary3d::run_raw(&head, &d)
        }
        // Bildgravur (imgraster.rs): 4 Bytes Länge, Kopf (JSON: op und Maße), dann Graustufen als f32. Antwort: Kopf "{}" + f32
        // Bildgravur, der Rest aus dem Fenster (imgextra.rs): 4 Bytes Länge, Kopf { op, … }, dann Daten. op "gray": RGBA-Bytes
        // → Grau (f32); "auto" { strong }: Grau → Kopf { black, white, gamma, local }; "stats" { w, h }: Grau → Kopf
        // { mean, contrast, detail, clipped }; "lut" { pts }: nichts → 256 × f32 (Bildkurve)
        "imgraster_info" => {
            if data.len() < 4 {
                return Err("imgraster_info: no header".into());
            }
            let n = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
            let head: Value = serde_json::from_slice(data.get(4..4 + n).ok_or("imgraster_info: header too short")?).map_err(|e| e.to_string())?;
            let body = &data[4 + n..];
            let floats = |v: &[f32]| {
                let mut out = vec![2u8, 0, 0, 0, b'{', b'}'];
                for x in v {
                    out.extend(x.to_le_bytes());
                }
                out
            };
            let answer = |j: Value| {
                let s = j.to_string();
                let mut out = (s.len() as u32).to_le_bytes().to_vec();
                out.extend(s.as_bytes());
                out
            };
            let g = || -> Result<Vec<f32>, String> {
                if body.len() % 4 != 0 {
                    return Err("imgraster_info: data".into());
                }
                Ok(imgraster::floats(body))
            };
            match head.get("op").and_then(|v| v.as_str()) {
                Some("gray") => Ok(floats(&imgextra::to_gray(body))),
                Some("auto") => {
                    let a = imgextra::auto_adjust(&g()?, head.get("strong").and_then(|v| v.as_bool()).unwrap_or(false));
                    Ok(answer(json!({ "black": a.black, "white": a.white, "gamma": a.gamma, "local": a.local, "contrast": a.contrast, "sharpen": a.sharpen })))
                }
                Some("stats") => {
                    let s = imgextra::stats(&g()?, parse(&head, "w")?, parse(&head, "h")?);
                    Ok(answer(json!({ "mean": s[0], "contrast": s[1], "detail": s[2], "clipped": s[3] })))
                }
                Some("lut") => Ok(floats(&imgraster::curve_lut(&parse::<Vec<Vec<f64>>>(&head, "pts")?))),
                Some("identity") => Ok(answer(json!({ "ok": imgraster::curve_is_identity(parse::<Option<Vec<Vec<f64>>>>(&head, "pts")?.as_ref()) }))),
                // Vorschau-Pixel (RGBA); tint: [r, g, b] = in dieser Farbe, so deckend wie gebrannt
                Some("pixels") => {
                    let tint: Option<[f64; 3]> = head.get("tint").and_then(|v| serde_json::from_value(v.clone()).ok());
                    Ok(bin_with_head(&json!({}), &[&imgextra::pixels(&g()?, tint)]))
                }
                _ => Err("imgraster_info: op".into()),
            }
        }
        "imgraster_parts" => {
            if data.len() < 4 {
                return Err("imgraster_parts: no header".into());
            }
            let n = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
            let head: Value = serde_json::from_slice(data.get(4..4 + n).ok_or("imgraster_parts: header too short")?).map_err(|e| e.to_string())?;
            let body = &data[4 + n..];
            if body.len() % 4 != 0 {
                return Err("imgraster_parts: data".into());
            }
            let mut out = vec![2u8, 0, 0, 0, b'{', b'}'];
            for v in imgraster::parts(&head, &imgraster::floats(body))? {
                out.extend(v.to_le_bytes());
            }
            Ok(out)
        }
        // Laser-G-Code wie laser_generate in der App: dieselben Rohdaten (4 Bytes Länge, Auftrag, Bildpunkte). Antwort: Kopf = Output
        "laser_generate" => {
            let (job, px) = lasergcode::split_body(data)?;
            let head = serde_json::to_vec(&lasergcode::generate(&job, px)?).map_err(|e| e.to_string())?;
            let mut out = (head.len() as u32).to_le_bytes().to_vec();
            out.extend(head);
            Ok(out)
        }
        // G-Code für die Simulation lesen: 4 Bytes Länge, Einstellungen (JSON), dann der Text. Antwort: Kopf "{}" + gcodesim::encode
        // 3D-Fräsergebnis: 4 Bytes Länge, Auftrag (JSON wie carvesim_run), dann der G-Code. Antwort: Kopf "{}" + carvesim::encode
        "carve_now" => {
            if data.len() < 4 {
                return Err("carve_now: no header".into());
            }
            let n = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
            let head = data.get(4..4 + n).ok_or("carve_now: header too short")?;
            let job: carvesim::Job = serde_json::from_slice(head).map_err(|e| e.to_string())?;
            let res = carvesim::carve(&String::from_utf8_lossy(&data[4 + n..]), &job, &mut |_| true);
            let mut out = vec![2u8, 0, 0, 0, b'{', b'}'];
            if let Some(r) = res {
                out.extend(carvesim::encode(&r));
            }
            Ok(out)
        }
        // Relief (Bild oder Vektor): Auftrag wie relief_build (Kopf + Grauwerte). Antwort: Kopf "{}" + relief::build_raw
        "relief_now" => {
            let (head, gray) = relief::split_body(data)?;
            let mut out = vec![2u8, 0, 0, 0, b'{', b'}'];
            out.extend(relief::build_raw(&head, &gray)?);
            Ok(out)
        }
        // Grauwerte auf nx × ny bringen: 4 × u32 (sw, sh, nx, ny), dann sw·sh f32. Antwort: Kopf "{}" + nx·ny f32
        "resample_gray" => {
            let u = |k: usize| -> Result<usize, String> {
                let b = data.get(k * 4..k * 4 + 4).ok_or("resample_gray: header too short")?;
                Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            };
            let (sw, sh, nx, ny) = (u(0)?, u(1)?, u(2)?, u(3)?);
            let body = &data[16..];
            if sw == 0 || sh == 0 || body.len() != sw * sh * 4 {
                return Err("resample_gray: wrong size".into());
            }
            let gray: Vec<f32> = body.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            let mut out = vec![2u8, 0, 0, 0, b'{', b'}'];
            for v in relief::resample_gray(&gray, sw, sh, nx, ny) {
                out.extend(v.to_le_bytes());
            }
            Ok(out)
        }
        "sim_parse" => {
            if data.len() < 4 {
                return Err("sim_parse: no header".into());
            }
            let n = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
            let head = data.get(4..4 + n).ok_or("sim_parse: header too short")?;
            let opts: gcodesim::Options = if head.is_empty() { Default::default() } else { serde_json::from_slice(head).map_err(|e| e.to_string())? };
            let prog = gcodesim::parse(&String::from_utf8_lossy(&data[4 + n..]), &opts);
            let mut out = vec![2u8, 0, 0, 0, b'{', b'}'];
            out.extend(gcodesim::encode(&prog));
            Ok(out)
        }
        _ => Err(format!("unknown binary command {cmd}")),
    }
}

/// Rohdaten hinein, Rohdaten heraus (bei wasm_out_ptr). Bei einem Fehler steht dort {"err": …} als JSON mit Länge 0x80000000 | n
#[no_mangle]
pub unsafe extern "C" fn wasm_call_bin(cmd_ptr: *const u8, cmd_len: usize, data_ptr: *const u8, data_len: usize) -> usize {
    let cmd = std::str::from_utf8(std::slice::from_raw_parts(cmd_ptr, cmd_len)).unwrap_or("");
    let data = std::slice::from_raw_parts(data_ptr, data_len);
    match dispatch_bin(cmd, data) {
        Ok(b) => set_out(b),
        Err(e) => set_out(serde_json::to_vec(&json!({ "err": e })).unwrap_or_default()) | 0x8000_0000,
    }
}
