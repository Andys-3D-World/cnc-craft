//! ZWEISEITIG FRÄSEN – aus der Zeichnung die Zusätze der beiden Programme (früher `src/twoSidedJob.ts`)
//!
//! Jede Seite hat ihre eigene Liste Formen. Hier entsteht, was zu einer Seite gehört: die Löcher der Passstifte
//! (Programm der Vorderseite), die Kommentarzeilen oben im Programm, die Warnungen, die beide Seiten zusammen brauchen,
//! und für die Zwiebelhaut das Material unter jeder Form (je Kennung). Die Rechnungen selbst stehen in `twosided.rs`,
//! `onionskin.rs`, `polyoffset.rs` und `milljob.rs` (Werkzeug je Form, weitere Bearbeitungen).
//!
//! Texte: Rust gibt Schlüssel und Werte zurück ({ "$t": Schlüssel, "p": { … } }), übersetzt wird im Fenster
//! (t() bzw. für den G-Code tMm()) – so gelten Sprache und Zoll-Anzeige wie überall.
//!
//! Zahlen gehen wie früher über JSON in die Teilrechnungen: Wo das Fenster eine nicht endliche Zahl als null geschickt
//! hätte und Rust die Teilrechnung darum ablehnte, lehnt auch dieser Auftrag ab (Fehler statt Ergebnis).

use crate::jsmath::{self, to_fixed};
use crate::millgcode::SkinSettings;
use crate::milljob::{
    expand_ops, get, jn, js, js_max, js_min, json_clone, mode_of, numv, paths_of, s_of, slim, tr, type_of, Lib, CONE_TYPES,
};
use crate::onionskin;
use crate::polyoffset;
use crate::shapes;
use crate::twosided::{self, Removal, Setup};
use serde_json::{json, Map, Value};

const PX: f64 = 2.0;

/// Übersetzbarer Text: Schlüssel und Werte (Werte dürfen selbst Texte sein)
fn tx(key: &str, p: Option<Value>) -> Value {
    match p {
        Some(p) => json!({ "$t": key, "p": p }),
        None => json!({ "$t": key }),
    }
}

/// cutDiameter (toolLibrary.ts) als Zahl
fn cut_dia(t: &Value) -> f64 {
    let ty = type_of(t);
    if CONE_TYPES.contains(&ty) || matches!(ty, "taper" | "roundover" | "tslot") {
        return jn(get(t, "diameter"));
    }
    let wear = if tr(get(t, "wearOffset")) { jn(get(t, "wearOffset")) } else { 0.0 };
    js_max(0.01, jn(get(t, "diameter")) - wear)
}

/// Math.abs(Zahl und endlich ? millingDepth : 2)
fn depth_of(s: &Value) -> f64 {
    match numv(get(s, "millingDepth")) {
        Some(d) if d.is_finite() => d.abs(),
        _ => 2.0,
    }
}

/// tabSettings(shape)?.h ?? 0 (tabs.ts)
fn tab_h(s: &Value) -> f64 {
    let num0 = |k: &str| {
        let x = jn(get(s, k));
        if x.is_nan() {
            0.0
        } else {
            x
        }
    };
    let (len, h) = (num0("tabLen"), num0("tabH"));
    if len <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    if s_of(s, "tabMode") == Some("manual") {
        let has = get(s, "tabPts").and_then(|v| v.as_array()).is_some_and(|a| !a.is_empty());
        return if has { h } else { 0.0 };
    }
    if jsmath::js_round(num0("tabN")) > 0.0 {
        h
    } else {
        0.0
    }
}

/// Formen, die geschnitten werden: ohne Sperrzonen und Bilder, mit weiteren Bearbeitungen (cutShapes)
fn cut_shapes(list: &[Value]) -> (Vec<Value>, Vec<Option<usize>>) {
    let kept: Vec<Value> = list
        .iter()
        .filter(|s| !tr(get(s, "keepOut")) && s_of(s, "type") != Some("image"))
        .cloned()
        .collect();
    expand_ops(&kept)
}

fn pt_json(x: f64, y: f64) -> Value {
    json!({ "x": x, "y": y })
}

/// Punkt im Vorderseiten-Rahmen (Rückseite gedreht)
fn turn(p: (f64, f64), back: bool, s: &Setup) -> (f64, f64) {
    if back {
        let q = twosided::mirror_point(twosided::Pt { x: p.0, y: p.1 }, s);
        (q.x, q.y)
    } else {
        p
    }
}

struct Cut {
    /// wie das Fenster es an Rust geschickt hätte (nicht endliche Zahlen schon null)
    removal: Value,
    label: Value,
    id: String,
    skin: Option<SkinSettings>,
}

#[allow(clippy::too_many_arguments)]
fn removal(side: &str, n: usize, kind: &str, pts: &[(f64, f64)], closed: bool, depth: f64, width: f64, outline: bool, tab_h: f64) -> Value {
    json!({
        "side": side, "n": n, "kind": kind, "pts": pts.iter().map(|p| pt_json(p.0, p.1)).collect::<Vec<_>>(), "closed": closed,
        "depth": depth, "width": width, "outline": outline, "tabH": tab_h,
    })
}

/// Wie tief jede Form ab der Oberfläche beginnt (startheight.rs): eine feste Starthöhe, oder auf dem Boden der Tasche
/// darunter. Ohne Starthöhe alles 0
fn starts(all: &[Value], bases: &[Option<usize>]) -> Vec<f64> {
    use crate::startheight::{resolve, Item, Start};
    let of = |s: &Value| match get(s, "millStart") {
        Some(Value::String(p)) if p == "pocket" => Start::Pocket,
        v => numv(v).filter(|d| *d > 0.0 && d.is_finite()).map_or(Start::Top, |d| Start::At(js_min(d, 500.0))),
    };
    let items: Vec<Item> = all
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let path = paths_of(e).into_iter().next();
            let mode = mode_of(e);
            Item {
                closed: path.as_ref().is_some_and(|p| p.closed),
                pts: path.as_ref().map(|p| p.pts.iter().map(|q| [q.x / PX, q.y / PX]).collect()).unwrap_or_default(),
                pocket: mode == "pocket",
                depth: depth_of(e),
                start: of(e),
                island: path.as_ref().is_some_and(|p| p.closed) && !tr(get(e, "noIsland")) && bases[i].is_none() && of(e) == Start::Top,
                base: bases[i],
                reach: 0.0,
            }
        })
        .collect();
    resolve(&items).into_iter().map(|f| f.start).collect()
}

/// `starts` für eine Liste ohne weitere Bearbeitungen (Drehachse: „tiefer als bis zur Mitte“)
pub fn start_depths(list: &[Value]) -> Vec<f64> {
    starts(list, &vec![None; list.len()])
}

/// Was jede Seite wegnimmt, alles im Rahmen der Vorderseite (cutsOf)
fn cuts_of(front: &[Value], back: &[Value], s: &Setup, lib: &Lib) -> Result<Vec<Cut>, String> {
    let mut out: Vec<Cut> = vec![];
    for (list, side) in [(front, "front"), (back, "back")] {
        let is_back = side == "back";
        let (all, bases) = cut_shapes(list);
        let down = starts(&all, &bases);
        for (i, e) in all.iter().enumerate() {
            let mode_v = mode_of(e);
            let mode = mode_v.as_str().unwrap_or("\u{1}");
            if matches!(mode, "chamfer" | "roundover" | "thread" | "cbore") {
                continue;
            }
            let paths = paths_of(e);
            let b = jsmath::with_window(|| shapes::shape_bounds(e));
            let (Some(path), Some(b)) = (paths.first(), b) else { continue };
            if path.pts.len() < 2 {
                continue;
            }
            let dia = lib.for_shape(e).map_or(3.0, |t| cut_dia(lib.t(t)));
            // ab der Oberfläche: die Starthöhe zählt mit
            let depth = depth_of(e) + down[i];
            let own: Vec<(f64, f64)> = path.pts.iter().map(|p| (p.x / PX, p.y / PX)).collect();
            let (cx, cy) = ((b.min_x + b.max_x) / 2.0 / PX, (b.min_y + b.max_y) / 2.0 / PX);
            let mode_key = if ["outside", "inside", "pocket", "drill", "face", "vcarve"].contains(&mode) {
                mode
            } else {
                "line"
            };
            let label = tx(
                "two.shapeAt",
                Some(json!({
                    "side": tx(if is_back { "two.back" } else { "two.front" }, None),
                    "mode": tx(&format!("two.mode.{mode_key}"), None),
                    "x": to_fixed(cx, 1), "y": to_fixed(cy, 1),
                })),
            );
            let tn = |l: &[(f64, f64)]| -> Vec<(f64, f64)> { l.iter().map(|&p| turn(p, is_back, s)).collect() };
            let n = out.len() + 1;
            let r = if mode == "drill" {
                let ring: Vec<(f64, f64)> = jsmath::with_window(|| {
                    (0..16)
                        .map(|k| {
                            let a = (k as f64 * std::f64::consts::PI) / 8.0;
                            (cx + (dia / 2.0) * jsmath::cos(a), cy + (dia / 2.0) * jsmath::sin(a))
                        })
                        .collect()
                });
                removal(side, n, "area", &tn(&ring), true, depth, 0.0, false, 0.0)
            } else if mode == "face" {
                let bx: Vec<(f64, f64)> = [(b.min_x, b.min_y), (b.max_x, b.min_y), (b.max_x, b.max_y), (b.min_x, b.max_y)]
                    .iter()
                    .map(|p| (p.0 / PX, p.1 / PX))
                    .collect();
                removal(side, n, "area", &tn(&bx), true, depth, 0.0, false, 0.0)
            } else if path.closed && matches!(mode, "pocket" | "vcarve" | "vplug") {
                removal(side, n, "area", &tn(&own), true, depth, 0.0, false, 0.0)
            } else {
                // Kontur: die Fräsermitte läuft einen halben Fräser neben der Linie (außen/innen), sonst darauf
                let mut line = own.clone();
                if path.closed && matches!(mode, "outside" | "inside") {
                    let poly: Vec<[f64; 2]> = own.iter().map(|p| [p.0, p.1]).collect();
                    let loops = polyoffset::offset_polygon(&poly, if mode == "outside" { dia / 2.0 } else { -dia / 2.0 }, 0.01);
                    if loops.len() == 1 {
                        line = loops[0].iter().map(|p| (p[0], p[1])).collect();
                    }
                }
                let th = if matches!(mode, "outside" | "inside") { tab_h(e) } else { 0.0 };
                removal(
                    side,
                    n,
                    "groove",
                    &tn(&line),
                    path.closed,
                    depth,
                    dia,
                    path.closed && mode == "outside",
                    th,
                )
            };
            // Zwiebelhaut dieser Form (skinFactsSure)
            let base = bases[i].map(|k| &all[k]);
            let facts = onionskin::call(&[json!("facts"), json!([slim(e, base)])]);
            let f = facts.as_array().and_then(|l| l.first()).ok_or("onion skin: no usable answer")?;
            let skin = if f.get("role").and_then(|v| v.as_str()) == Some("skin") {
                Some(
                    serde_json::from_value::<SkinSettings>(f.get("settings").cloned().unwrap_or(Value::Null))
                        .map_err(|e| format!("onion skin: {e}"))?,
                )
            } else {
                None
            };
            out.push(Cut {
                removal: r,
                label,
                id: js(get(e, "id")),
                skin,
            });
        }
    }
    Ok(out)
}

/// Schnittlinien beider Seiten, um die ein Stift frei bleiben muss (obstaclesOf)
fn obstacles_of(front: &[Value], back: &[Value], s: &Setup, lib: &Lib) -> Vec<Value> {
    let mut out = vec![];
    for (list, back_side) in [(front, false), (back, true)] {
        let (all, _) = cut_shapes(list);
        for e in &all {
            let dia = lib.for_shape(e).map_or(3.0, |t| cut_dia(lib.t(t)));
            let outside = mode_of(e).as_str() == Some("outside");
            for p in paths_of(e) {
                if p.pts.is_empty() {
                    continue;
                }
                let pts: Vec<Value> = p
                    .pts
                    .iter()
                    .map(|q| {
                        let r = turn((q.x / PX, q.y / PX), back_side, s);
                        pt_json(r.0, r.1)
                    })
                    .collect();
                out.push(json!({ "pts": pts, "closed": p.closed, "grow": if outside { dia } else { dia / 2.0 } }));
            }
        }
    }
    out
}

/// Kästen der Teile (Vorderseiten-Rahmen, mm) für die automatische Lage der Stifte (partBoxes)
fn part_boxes(obstacles: &[Value]) -> Vec<Value> {
    let num = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
    obstacles
        .iter()
        .filter(|o| o["closed"] == json!(true) && o["pts"].as_array().is_some_and(|p| p.len() >= 3))
        .map(|o| {
            let pts = o["pts"].as_array().unwrap();
            let grow = num(&o["grow"]);
            let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for p in pts {
                let (x, y) = (num(&p["x"]), num(&p["y"]));
                (x0, y0) = (js_min(x0, x), js_min(y0, y));
                (x1, y1) = (js_max(x1, x), js_max(y1, y));
            }
            json!({ "minX": x0 - grow, "minY": y0 - grow, "maxX": x1 + grow, "maxY": y1 + grow })
        })
        .collect()
}

fn parse_removal(v: &Value) -> Result<Removal, String> {
    serde_json::from_value(v.clone()).map_err(|e| format!("two-sided: {e}"))
}

/// Was die andere Seite unter diesem Schnitt wegnimmt, wie früher über JSON (otherSideDepth)
fn other_depth(r: &Value, all: &[Value]) -> Result<f64, String> {
    let others = all.iter().map(parse_removal).collect::<Result<Vec<_>, _>>()?;
    Ok(twosided::other_side_depth(&parse_removal(r)?, &others))
}

/// Die Schnitte, wie sie wirklich enden: mit bleibender Haut endet ein Schnitt über der Unterseite (withSkin)
fn with_skin(cuts: &[Cut], t: f64) -> Result<Vec<Value>, String> {
    let all: Vec<Value> = cuts.iter().map(|c| c.removal.clone()).collect();
    let mut out = vec![];
    for c in cuts {
        let Some(sk) = c.skin.as_ref().filter(|sk| !sk.cut) else {
            out.push(c.removal.clone());
            continue;
        };
        let under = js_max(0.0, t - other_depth(&c.removal, &all)?);
        let depth = c.removal["depth"].as_f64().ok_or("onion skin plan: no depth")?;
        let r = onionskin::plan_json(-depth, 1.0, sk, under.is_finite().then_some(under));
        let plan = &r["plan"];
        if plan.is_null() {
            out.push(c.removal.clone());
            continue;
        }
        let (floor, skin) = (plan["floor"].as_f64(), plan["skin"].as_f64());
        let (Some(floor), Some(skin)) = (floor, skin) else {
            return Err("onion skin plan: no usable answer".into());
        };
        let mut m = c.removal.as_object().cloned().unwrap_or_default();
        m.insert("depth".into(), json!(-floor));
        m.insert("skin".into(), json!(skin));
        out.push(Value::Object(m));
    }
    Ok(out)
}

/// Werkzeug für die Stift-Löcher: das gewählte, sonst das Standard-Werkzeug (pinTool)
fn pin_tool<'a>(raw: &Value, lib: &'a Lib) -> Option<&'a Value> {
    lib.get(get(raw, "pinToolId")).or(lib.active).map(|i| lib.t(i))
}

/// pinCut wie früher über JSON: ohne endlichen Werkzeug-Ø keine Antwort
fn pin_cut(s: &Setup, tool: Option<&Value>) -> Result<&'static str, String> {
    let dia = tool.map_or(3.0, cut_dia);
    if !dia.is_finite() || !s.pin_dia.is_finite() {
        return Err("two-sided pinCut: no answer".into());
    }
    Ok(twosided::pin_cut(s.pin_dia, dia, tool.is_some_and(|t| type_of(t) == "drill")))
}

/// Die Stift-Löcher als Formen des Vorderseiten-Programms (pinShapes): (Formen, Werkzeug zu dick)
fn pin_shapes(s: &Setup, raw: &Value, lib: &Lib) -> Result<(Vec<Value>, bool), String> {
    if !s.pins_on || s.pins.is_empty() {
        return Ok((vec![], false));
    }
    let tool = pin_tool(raw, lib);
    let cut = pin_cut(s, tool)?;
    if cut == "tooBig" {
        return Ok((vec![], true));
    }
    let r = (s.pin_dia / 2.0) * PX;
    let shapes = s
        .pins
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut m = Map::new();
            m.insert("id".into(), json!(format!("two-pin-{}", i + 1)));
            m.insert("type".into(), json!("circle"));
            m.insert("x".into(), json!(p.x * PX));
            m.insert("y".into(), json!(p.y * PX));
            m.insert("w".into(), json!(r));
            m.insert("h".into(), json!(r));
            m.insert("millingMode".into(), json!(cut));
            m.insert("millingDepth".into(), json!(-(s.thickness + s.pin_depth)));
            if let Some(id) = tool.and_then(|t| get(t, "id")) {
                m.insert("toolId".into(), json_clone(id));
            }
            m.insert("pin".into(), json!(i + 1));
            Value::Object(m)
        })
        .collect();
    Ok((shapes, false))
}

/// Wert für t(): String(v) im Fenster – fehlt er, steht dort „undefined“
fn param(v: Option<&Value>) -> Value {
    match v {
        None => json!("undefined"),
        Some(x) => json_clone(x),
    }
}

/// Warnungen zu den Stiften (pinWarnings)
fn pin_warnings(s: &Setup, raw: &Value, lib: &Lib, issues: &[twosided::PinIssue]) -> Result<Vec<Value>, String> {
    let mut out = vec![];
    if !s.pins_on {
        return Ok(out);
    }
    let tool = pin_tool(raw, lib);
    let dia = tool.map_or(3.0, cut_dia);
    let name = || tool.map_or(json!("Standard"), |t| param(get(t, "name")));
    if pin_shapes(s, raw, lib)?.1 {
        out.push(tx("two.w.pinTool", Some(json!({ "name": name(), "d": dia, "p": s.pin_dia }))));
    }
    if let Some(t) = tool {
        let flute = jn(get(t, "fluteLen"));
        if flute > 0.0 && s.thickness + s.pin_depth > flute + 1e-6 {
            let l: f64 = to_fixed(s.thickness + s.pin_depth, 2).parse().unwrap_or(f64::NAN);
            out.push(tx(
                "two.w.pinReach",
                Some(json!({ "name": name(), "l": l, "r": param(get(t, "fluteLen")) })),
            ));
        }
    }
    for i in issues {
        out.push(tx(&format!("two.w.pin.{}", i.code), Some(json!({ "n": i.pin }))));
    }
    Ok(out)
}

/// Warnungen zur Tiefe beider Seiten zusammen (depthWarnings)
fn depth_warnings(s: &Setup, cuts: &[Cut], issues: &[twosided::DepthIssue]) -> Vec<Value> {
    let name = |n: f64| -> Value {
        if n >= 1.0 && n.fract() == 0.0 {
            if let Some(c) = cuts.get(n as usize - 1) {
                return c.label.clone();
            }
        }
        json!("?")
    };
    issues
        .iter()
        .map(|i| {
            let b = if i.back != 0.0 && !i.back.is_nan() {
                name(i.back)
            } else {
                json!("")
            };
            tx(
                &format!("two.w.depth.{}", i.code),
                Some(json!({ "a": name(i.front), "b": b, "left": to_fixed(i.left, 2), "t": s.thickness })),
            )
        })
        .collect()
}

/// Die Prüfungen beider Seiten in einem Zug (checksOf) – der Auftrag wie früher als JSON an twosided.rs
fn checks(
    s_raw: &Value,
    obstacles: &[Value],
    bed: &Value,
    removals: &[Value],
    all: &[Value],
    parts: &[Value],
    tool: Option<&Value>,
) -> Result<twosided::Job, String> {
    let tool_dia = tool.map_or(3.0, cut_dia);
    let job = json!({
        "setup": json_clone(s_raw), "obstacles": obstacles, "bed": bed, "removals": removals, "all": all, "parts": parts,
        "toolDia": tool_dia, "toolDrill": tool.is_some_and(|t| type_of(t) == "drill"),
    });
    serde_json::from_value(job).map_err(|e| format!("twoSided: no answer from Rust ({e})"))
}

/// Einstellung wie full() im Fenster: fehlende Felder aus den Grundwerten
fn full_setup(raw: &Value) -> Result<Setup, String> {
    let mut m =
        json!({ "on": false, "flip": "lr", "stock": { "x": 0, "y": 0, "w": 0, "h": 0 }, "thickness": 0, "zRef": "spoil", "pinsOn": true,
        "pinDia": 0, "pinDepth": 0, "pins": [], "pinsAuto": true })
        .as_object()
        .cloned()
        .unwrap_or_default();
    if let Some(o) = raw.as_object() {
        for (k, v) in o {
            m.insert(k.clone(), json_clone(v));
        }
    }
    m.shift_remove("pinToolId");
    serde_json::from_value(Value::Object(m)).map_err(|e| format!("two-sided setup: {e}"))
}

/// Befehl `two_sided_job`. Eingaben: setup, front, back (Formen beider Seiten), lib/libLen/active (Werkzeuge wie beim
/// Fräs-Auftrag), bed ({w,h} | null). op:
///   "job" { side }            → { header: [Text], pins: [Form], stockUnder: [[Kennung, mm]], warnings: [Text] }
///   "pinWarnings"             → [Text]
///   "depthWarnings"           → [Text]
///   "partBoxes"               → [{minX, minY, maxX, maxY}]
///   "through" { selected, side } → je gewählter Form die Tiefe für „durchfräsen“ (null = nicht geändert)
pub fn run(a: &Value) -> Result<Value, String> {
    let empty: Vec<Value> = vec![];
    let arr = |k: &str| -> &[Value] { get(a, k).and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&empty) };
    let lib_list = arr("lib");
    let lib = Lib {
        list: lib_list,
        len: get(a, "libLen")
            .and_then(|v| v.as_u64())
            .map_or(lib_list.len(), |l| (l as usize).min(lib_list.len())),
        active: get(a, "active")
            .and_then(|v| v.as_u64())
            .map(|i| i as usize)
            .filter(|i| *i < lib_list.len()),
    };
    let raw = get(a, "setup").cloned().unwrap_or(Value::Null);
    let s = full_setup(&raw)?;
    let (front, back) = (arr("front"), arr("back"));
    let bed = get(a, "bed").map_or(Value::Null, json_clone);
    let op = s_of(a, "op").unwrap_or("");
    let t = s.thickness;
    let obstacles = || obstacles_of(front, back, &s, &lib);
    let issues_pin = || -> Result<Vec<twosided::PinIssue>, String> {
        let obs: Vec<twosided::Obstacle> = serde_json::from_value(json!(obstacles())).map_err(|e| format!("two-sided pinIssues: {e}"))?;
        let bed: Option<twosided::Bed> = serde_json::from_value(bed.clone()).map_err(|e| format!("two-sided pinIssues: {e}"))?;
        Ok(twosided::pin_issues(&s, &obs, bed))
    };
    let depth_issues = |cuts: &[Cut]| -> Result<Vec<twosided::DepthIssue>, String> {
        let list = with_skin(cuts, t)?.iter().map(parse_removal).collect::<Result<Vec<_>, _>>()?;
        Ok(twosided::depth_issues(&list, t))
    };
    match op {
        "partBoxes" => Ok(json!(part_boxes(&obstacles()))),
        "pinWarnings" => Ok(json!(if s.pins_on {
            pin_warnings(&s, &raw, &lib, &issues_pin()?)?
        } else {
            vec![]
        })),
        "depthWarnings" => {
            let cuts = cuts_of(front, back, &s, &lib)?;
            Ok(json!(depth_warnings(&s, &cuts, &depth_issues(&cuts)?)))
        }
        "through" => {
            let side = s_of(a, "side").unwrap_or("front");
            let all: Vec<Value> = cuts_of(front, back, &s, &lib)?.into_iter().map(|c| c.removal).collect();
            let mut out = vec![];
            for shape in arr("selected") {
                if tr(get(shape, "keepOut")) || s_of(shape, "type") == Some("image") {
                    out.push(Value::Null);
                    continue;
                }
                let mut one = shape.as_object().cloned().unwrap_or_default();
                one.shift_remove("ops");
                let one = [Value::Object(one)];
                let (f, b): (&[Value], &[Value]) = if side == "front" { (&one, &[]) } else { (&[], &one) };
                let own = cuts_of(f, b, &s, &lib)?.into_iter().next().map(|c| c.removal);
                let other = match own {
                    Some(r) => other_depth(&r, &all)?,
                    None => 0.0,
                };
                let d = twosided::through_depth(t, other, twosided::THROUGH_EXTRA);
                let v: f64 = -to_fixed(d, 3).parse::<f64>().unwrap_or(f64::NAN);
                // nicht endlich: als Text, JSON kennt die Zahl nicht
                out.push(if v.is_finite() { json!(v) } else { json!(jsmath::js_num(v)) });
            }
            Ok(json!(out))
        }
        "job" => {
            let side = s_of(a, "side").unwrap_or("front");
            let mut header: Vec<Value> = vec![];
            let turn = tx(if s.flip == "lr" { "two.gc.turnLr" } else { "two.gc.turnFb" }, None);
            let mut pins = vec![];
            if side == "front" {
                header.push(tx("two.gc.front", None));
                pins = pin_shapes(&s, &raw, &lib)?.0;
                if !pins.is_empty() {
                    header.push(tx(
                        "two.gc.pins",
                        Some(json!({ "n": pins.len(), "d": s.pin_dia, "depth": s.pin_depth })),
                    ));
                }
                header.push(tx("two.gc.after", Some(json!({ "turn": turn }))));
            } else {
                header.push(tx("two.gc.back", None));
                header.push(tx("two.gc.before", Some(json!({ "turn": turn }))));
                header.push(tx("two.gc.zero", None));
            }
            header.push(tx(
                if s.z_ref == "spoil" { "two.gc.zSpoil" } else { "two.gc.zTop" },
                Some(json!({ "t": t })),
            ));
            let cuts = cuts_of(front, back, &s, &lib)?;
            let obs = obstacles();
            let parts = part_boxes(&obs);
            let removals = with_skin(&cuts, t)?;
            let all: Vec<Value> = cuts.iter().map(|c| c.removal.clone()).collect();
            let k = checks(&raw, &obs, &bed, &removals, &all, &parts, pin_tool(&raw, &lib))?;
            let other: Vec<f64> = k.all.iter().map(|r| twosided::other_side_depth(r, &k.all)).collect();
            let stock_under: Vec<Value> = cuts
                .iter()
                .enumerate()
                .filter(|(_, c)| c.skin.is_some() && c.removal["side"] == json!(side))
                .map(|(i, c)| json!([c.id, js_max(0.0, t - other[i])]))
                .collect();
            let pin_issues = twosided::pin_issues(&k.setup, &k.obstacles, k.bed);
            let depth = twosided::depth_issues(&k.removals, k.setup.thickness);
            let mut warnings = pin_warnings(&s, &raw, &lib, &pin_issues)?;
            warnings.extend(depth_warnings(&s, &cuts, &depth));
            Ok(json!({ "header": header, "pins": pins, "stockUnder": stock_under, "warnings": warnings }))
        }
        o => Err(format!("two_sided_job: unknown op {o}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(op: &str, front: Value, back: Value, extra: Value) -> Value {
        let mut a = json!({
            "op": op,
            "setup": { "on": true, "flip": "lr", "stock": { "x": 0, "y": 0, "w": 200, "h": 100 }, "thickness": 12, "zRef": "spoil",
                "pinsOn": true, "pinDia": 6, "pinDepth": 5, "pins": [{ "x": 100, "y": 10 }, { "x": 100, "y": 90 }], "pinsAuto": false },
            "front": front, "back": back, "bed": { "w": 300, "h": 300 },
            "lib": [{ "id": "t1", "name": "Fräser 3", "type": "endmill", "diameter": 3, "fluteLen": 10 }], "libLen": 1, "active": 0,
        });
        for (k, v) in extra.as_object().unwrap() {
            a[k] = v.clone();
        }
        a
    }

    #[test]
    fn front_program_gets_pins_header_and_reach_warning() {
        let sq = json!([{ "id": "a", "type": "polyline", "closed": true, "x": 40, "y": 40, "w": 40, "h": 40, "millingMode": "outside", "millingDepth": -8,
            "points": [{ "x": 40, "y": 40 }, { "x": 80, "y": 40 }, { "x": 80, "y": 80 }, { "x": 40, "y": 80 }] }]);
        let r = run(&args("job", sq.clone(), json!([]), json!({ "side": "front" }))).unwrap();
        let keys: Vec<&str> = r["header"].as_array().unwrap().iter().map(|h| h["$t"].as_str().unwrap()).collect();
        assert_eq!(keys, ["two.gc.front", "two.gc.pins", "two.gc.after", "two.gc.zSpoil"]);
        let pins = r["pins"].as_array().unwrap();
        assert_eq!(pins.len(), 2);
        assert_eq!(pins[0]["id"], "two-pin-1");
        assert_eq!(pins[0]["x"], 200.0);
        assert_eq!(pins[0]["millingDepth"], -17.0);
        assert_eq!(pins[0]["toolId"], "t1");
        // 12 + 5 mm deep with a 10 mm long cutter
        let w: Vec<&str> = r["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["$t"].as_str().unwrap())
            .collect();
        assert!(w.contains(&"two.w.pinReach"), "{w:?}");
        // back program: no pins, other header
        let r = run(&args("job", sq, json!([]), json!({ "side": "back" }))).unwrap();
        assert!(r["pins"].as_array().unwrap().is_empty());
        assert_eq!(r["header"][0]["$t"], "two.gc.back");
    }

    #[test]
    fn through_depth_and_skipped_shapes() {
        let pocket =
            json!({ "id": "p", "type": "circle", "x": 60, "y": 60, "w": 10, "h": 10, "millingMode": "pocket", "millingDepth": -5 });
        // on the back the same place is mirrored about x = 100 mm: 30 mm → 170 mm (340 px)
        let mut back = pocket.clone();
        back["x"] = json!(340);
        let sel = json!({ "selected": [pocket.clone(), { "id": "k", "keepOut": { "height": 2 } }], "side": "front" });
        // the back pocket takes 5 mm away under the front shape: 12 − 5 + 0.2
        assert_eq!(
            run(&args("through", json!([]), json!([back]), sel.clone())).unwrap(),
            json!([-7.2, null])
        );
        // nothing on the back: all the way through
        assert_eq!(run(&args("through", json!([]), json!([]), sel)).unwrap(), json!([-12.2, null]));
    }

    /// A pocket that starts deeper takes more away: 3 mm start + 5 mm depth on the back leave 4 mm for the front
    #[test]
    fn the_start_height_counts_for_the_depth() {
        let front = json!({ "id": "p", "type": "circle", "x": 60, "y": 60, "w": 10, "h": 10, "millingMode": "pocket", "millingDepth": -5 });
        let mut back = front.clone();
        back["x"] = json!(340);
        back["millStart"] = json!(3);
        let sel = json!({ "selected": [front.clone()], "side": "front" });
        assert_eq!(run(&args("through", json!([]), json!([back]), sel)).unwrap(), json!([-4.2]));
        let mut deep = front;
        deep["millStart"] = json!(2.5);
        assert_eq!(start_depths(&[deep]), [2.5]);
    }
}
