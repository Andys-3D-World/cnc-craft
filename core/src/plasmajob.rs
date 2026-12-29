//! PLASMA-AUFTRAG – baut aus der Zeichnung den Auftrag für plasmagcode.rs (früher plasmaJob/planInput in
//! src/plasmaJob.ts und src/plasmaCam.ts, shapeCutData in src/planRust.ts).
//!
//! Das Fenster schickt die Formen, die Schnitt-Einstellungen in ihrer Reihenfolge, die Plasma-Einstellungen und die
//! Texte der Sprache (`tmm`: tMm ohne Werte, `warnTexts`: t). Hier: Faltlinien weglassen, Formen ihrem Schnitt zuordnen,
//! je Form entscheiden (schneiden, ankörnen, auslassen – plasmaspot.rs), die Bahnen in mm mit dem halben Schnittspalt
//! versetzen (polyoffset.rs), jede Form planen (cutplan.rs) und alles wie bisher zum Auftrag zusammenstellen.
//! Der G-Code daraus entsteht unverändert in plasmagcode.rs.

use crate::cutplan;
use crate::jobtext::{ascii, fill, js_number, js_string};
use crate::jsmath::js_num;
use crate::plasmaspot;
use crate::polyoffset;
use crate::shapes::{self, Pt};
use serde_json::{json, Map, Value};

/// Welt-Pixel je mm (MM_TO_PIXEL in shapeTransform.ts)
pub const PX: f64 = 2.0;

/// gleiche Zahl wie JOB_VERSION in plasmagcode.rs
const JOB_VERSION: u32 = 1;

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.as_object().and_then(|o| o.get(k))
}
fn truthy(v: Option<&Value>) -> bool {
    shapes::truthy(v)
}
fn xy(p: &Pt) -> Value {
    json!({ "x": p.x, "y": p.y })
}

/// cutStartOf (cutSetting.ts): Zahl von 0 bis 1, sonst keiner
fn cut_start_of(s: &Value) -> Option<f64> {
    get(s, "cutStart")
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
}
/// cutDirOf (cutSetting.ts)
fn cut_dir_of(s: &Value) -> Value {
    match get(s, "cutDir").and_then(|v| v.as_str()) {
        Some(d @ ("cw" | "ccw" | "forward" | "reverse")) => json!(d),
        _ => Value::Null,
    }
}

/// outline (tabs.ts): Kontur der Form in Welt-Pixeln – Kreise und geschlossene Linienzüge
fn outline(s: &Value) -> Value {
    match get(s, "type").and_then(|t| t.as_str()) {
        Some("circle") => {
            let r = shapes::num(s, "w").abs();
            json!(crate::jsmath::with_window(|| shapes::make_ellipse_points(shapes::num(s, "x"), shapes::num(s, "y"), r, r))
                .iter()
                .map(xy)
                .collect::<Vec<_>>())
        }
        Some("polyline") if truthy(get(s, "closed")) => match get(s, "points").and_then(|p| p.as_array()) {
            Some(a) if a.len() >= 3 => json!(a.iter().map(|q| json!({ "x": get(q, "x"), "y": get(q, "y") })).collect::<Vec<_>>()),
            _ => Value::Null,
        },
        _ => Value::Null,
    }
}

/// Was an der Form für die Planung zählt (shapeCutData in planRust.ts)
pub fn shape_cut_data(s: &Value) -> Value {
    let start = cut_start_of(s);
    let first = if start.is_some() {
        crate::jsmath::with_window(|| shapes::shape_to_paths(s)).into_iter().next()
    } else {
        None
    };
    let manual = get(s, "tabMode").and_then(|v| v.as_str()) == Some("manual");
    let tab_pts = get(s, "tabPts").and_then(|v| v.as_array());
    let or0 = |v: f64| if v.is_nan() || v == 0.0 { 0.0 } else { v };
    let mode = match get(s, "tabMode") {
        None | Some(Value::Null) => String::new(),
        Some(v) => js_string(v),
    };
    json!({
        "dir": cut_dir_of(s), "start": start,
        "path": first.map(|p| json!({ "pts": p.pts.iter().map(xy).collect::<Vec<_>>(), "closed": p.closed })),
        "px": PX,
        "tab": {
            "len": or0(js_number(get(s, "tabLen"))), "mode": mode, "n": or0(js_number(get(s, "tabN"))),
            "list": tab_pts.is_some(),
            "pts": match tab_pts { Some(a) if manual => a.iter().map(|f| json!(js_number(Some(f)))).collect::<Vec<_>>(), _ => vec![] },
            "outline": if manual { outline(s) } else { Value::Null },
        },
    })
}

/// Womit Rust eine Form plant (planInput in plasmaCam.ts): die Bahnen in mm, bei Konturen dazu die um den halben
/// Schnittspalt versetzten Schleifen. Err = die Form hat keine brauchbare Schnitt-Art
pub fn plan_input(s: &Value, kerf: f64, lead_in: &Value, lead_out: &Value, overcut: &Value, small_hole: &Value) -> Result<Value, String> {
    plan_input_with(s, kerf, lead_in, lead_out, overcut, small_hole, &|_| kerf)
}

/// Wie plan_input, aber der Schnittspalt darf für kleine Löcher ein eigener sein: `kerf_in(größte Ausdehnung in mm)`
fn plan_input_with(s: &Value, kerf: f64, lead_in: &Value, lead_out: &Value, overcut: &Value, small_hole: &Value, kerf_in: &dyn Fn(f64) -> f64) -> Result<Value, String> {
    let mode = match get(s, "millingMode") {
        Some(Value::String(m)) if !m.is_empty() => m.clone(),
        v if !truthy(v) => "outside".to_string(),
        _ => return Err("millingMode is not a text".into()),
    };
    let mut paths = vec![];
    for path in crate::jsmath::with_window(|| shapes::shape_to_paths(s)) {
        if path.pts.len() < 2 {
            continue;
        }
        let pts: Vec<Pt> = path.pts.iter().map(|p| Pt { x: p.x / PX, y: p.y / PX }).collect();
        let plain = |l: &[Pt]| json!(l.iter().map(xy).collect::<Vec<_>>());
        if !path.closed || mode == "on-line" {
            paths.push(json!({ "closed": path.closed, "pts": plain(&pts), "loops": null }));
            continue;
        }
        let (all, wide) = (kerf, |f: fn(&Pt) -> f64| pts.iter().map(f).fold(f64::NEG_INFINITY, f64::max) - pts.iter().map(f).fold(f64::INFINITY, f64::min));
        let kerf = if mode == "inside" { kerf_in(wide(|p| p.x).max(wide(|p| p.y))) } else { all };
        let loops: Vec<Value> = if kerf > 0.0 {
            let poly: Vec<[f64; 2]> = pts.iter().map(|p| [p.x, p.y]).collect();
            let d = if mode == "outside" { 1.0 } else { -1.0 } * (kerf / 2.0);
            polyoffset::offset_polygon(&poly, d, 0.02)
                .iter()
                .map(|l| json!(l.iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect::<Vec<_>>()))
                .collect()
        } else {
            vec![plain(&pts)]
        };
        paths.push(json!({ "closed": true, "pts": plain(&pts), "loops": loops }));
    }
    Ok(json!({
        "cut": shape_cut_data(s), "mode": mode, "kerf": kerf, "leadIn": lead_in, "leadOut": lead_out,
        "overcut": overcut, "smallHole": small_hole, "paths": paths,
    }))
}

/// Eine Form planen (planShape in plasmaCam.ts): (Eingabe, Plan)
pub fn plan_shape(s: &Value, cut: &Value, settings: &Value) -> Result<(Value, cutplan::ShapePlan), String> {
    let nul = Value::Null;
    let kerf = get(cut, "kerf").and_then(|v| v.as_f64()).ok_or("cut without kerf")?;
    let num = |v: &Value, k: &str| get(v, k).and_then(|v| v.as_f64()).filter(|v| v.is_finite()).unwrap_or(0.0);
    let (hole_kerf, small) = (num(cut, "holeKerf"), num(settings, "smallHole"));
    // vorschneiden: um so viel kleiner im Durchmesser, zum Aufbohren
    let under = if plasmaspot::plasma_op_of(s) == "pilot" { get(settings, "pilotUnder").and_then(|v| v.as_f64()).filter(|v| *v > 0.0).unwrap_or(PILOT_UNDER) } else { 0.0 };
    let mut input = plan_input_with(
        s,
        kerf,
        get(cut, "leadIn").unwrap_or(&nul),
        get(cut, "leadOut").unwrap_or(&nul),
        get(settings, "overcut").unwrap_or(&nul),
        get(settings, "smallHole").unwrap_or(&nul),
        &|size| under + if hole_kerf > 0.0 && small > 0.0 && size <= small + 1e-9 { hole_kerf } else { kerf },
    )?;
    if truthy(get(settings, "leadArc")) {
        input["leadArc"] = json!(true);
    }
    if num(settings, "holeOff") > 0.0 {
        input["holeOff"] = json!(num(settings, "holeOff"));
    }
    let parsed: cutplan::PlasmaIn = serde_json::from_value(input.clone()).map_err(|e| format!("plasmaPlan: {e}"))?;
    Ok((input, cutplan::plasma_plan(&parsed)))
}

/// Was mit der Form geschieht (shapeOp in plasmaCam.ts): {op} oder {op: "spot", at} in mm
pub fn shape_op(s: &Value, settings: &Value) -> Value {
    let paths: Vec<(Vec<[f64; 2]>, bool)> = crate::jsmath::with_window(|| shapes::shape_to_paths(s))
        .into_iter()
        .filter(|p| p.pts.len() >= 2)
        .map(|p| (p.pts.iter().map(|q| [q.x, q.y]).collect(), p.closed))
        .collect();
    let r = plasmaspot::shape_op(s, &paths, js_number(get(settings, "spotMax")) * PX);
    match r.get("op").and_then(|v| v.as_str()) {
        Some("spot") => {
            json!({ "op": "spot", "at": { "x": r["at"]["x"].as_f64().unwrap_or(f64::NAN) / PX, "y": r["at"]["y"].as_f64().unwrap_or(f64::NAN) / PX } })
        }
        _ => r,
    }
}

/// Plan als Liste [x, y] für plasmagcode.rs; false = eine Zahl ist keine (dann kein Auftrag)
fn plan_json(p: &cutplan::PlasmaPlan, ok: &mut bool) -> Value {
    let mut c = |q: &cutplan::Pt| {
        if !q.x.is_finite() || !q.y.is_finite() {
            *ok = false;
        }
        json!([q.x, q.y])
    };
    let pts: Vec<Value> = p.pts.iter().map(&mut c).collect();
    let lead = p.lead.as_ref().map(&mut c);
    let over: Vec<Value> = p.over.iter().map(&mut c).collect();
    let out = p.out.as_ref().map(&mut c);
    let runs = p
        .runs
        .as_ref()
        .map(|rs| rs.iter().map(|r| r.iter().map(&mut c).collect::<Vec<_>>()).collect::<Vec<_>>());
    let way: Vec<Value> = p.way.iter().map(&mut c).collect();
    let edge = p.edge.as_ref().map(&mut c);
    if !p.area.is_finite() || !p.size.is_finite() {
        *ok = false;
    }
    let mut j = json!({ "pts": pts, "closed": p.closed, "lead": lead, "over": over, "out": out, "area": p.area, "hole": p.hole, "size": p.size, "runs": runs });
    if !way.is_empty() {
        j["way"] = json!(way);
    }
    if p.off > 0.0 {
        j["off"] = json!(p.off);
    }
    if let Some(e) = edge {
        j["edge"] = e;
    }
    j
}

/// Eine geplante Kontur mit ihrer Form (Nummer für die Meldungen, Startpunkt von Hand)
struct Planned {
    p: cutplan::PlasmaPlan,
    n: usize,
    fixed: bool,
}

/// Alle Konturen des Auftrags zusammen: Start am Blechrand (wenn eingeschaltet), und keine Anfahrt durch ein anderes Teil
fn place_leads(cuts: &mut [CutPlans], settings: &Value, sheet: Option<[f64; 4]>) {
    let num = |v: &Value, k: &str| get(v, k).and_then(|v| v.as_f64()).filter(|v| v.is_finite()).unwrap_or(0.0);
    let areas: Vec<cutplan::Area> = cuts.iter().flat_map(|c| &c.plans).filter(|q| q.p.closed && q.p.area > 0.0).map(|q| cutplan::Area::new(q.p.pts.clone(), !q.p.hole)).collect();
    let (reach, beside, over) = (num(settings, "edgeMax"), num(settings, "edgeOut"), num(settings, "overcut"));
    let mut me = 0;
    for c in cuts {
        let o = |fixed: bool| cutplan::Approach { len: num(&c.cut, "leadIn"), out: num(&c.cut, "leadOut"), over, arc: truthy(get(settings, "leadArc")), fixed };
        let name = get(&c.cut, "name").map(js_string).unwrap_or_else(|| "undefined".into());
        for q in &mut c.plans {
            let mine = me;
            if q.p.closed && q.p.area > 0.0 {
                me += 1;
            }
            if let Some(s) = sheet.filter(|_| reach > 0.0 && !q.fixed) {
                if cutplan::start_at_edge(&mut q.p, &areas, s, reach, beside, over) {
                    continue;
                }
            }
            if q.p.lead.is_none() && q.p.out.is_none() {
                continue;
            }
            if cutplan::clear_of_parts(&mut q.p, &areas, mine, &o(q.fixed)) == cutplan::Moved::OnLine {
                c.warns.push(warn("pgw.leadPart", &[("name", name.clone()), ("n", js_num(q.n as f64))]));
            }
        }
    }
}

/// Eine Schnitt-Einstellung, während der Auftrag entsteht
struct CutPlans {
    cut: Value,
    /// Rest zerschneiden
    last: bool,
    head: String,
    plans: Vec<Planned>,
    spots: Vec<Value>,
    warns: Vec<Value>,
    skipped: usize,
}

fn warn(key: &str, p: &[(&str, String)]) -> Value {
    json!({ "key": key, "p": p.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>() })
}

/// Neighbours share a cut: an approach that would start in the neighbour moves to another place, and what an earlier
/// contour already cuts is left out. Answer: which entry of `plans`, and its plan
fn share_cuts(plans: &[(&Value, cutplan::PlasmaPlan)], cut: &Value, settings: &Value) -> Result<Vec<(usize, cutplan::PlasmaPlan)>, String> {
    let polys: Vec<Vec<[f64; 2]>> = plans.iter().map(|(_, p)| p.pts.iter().map(|q| [q.x, q.y]).collect()).collect();
    // in the material of another part (inside an odd number of the other contours)
    let in_part = |me: usize, q: &cutplan::Pt| {
        (0..polys.len()).filter(|&k| k != me && plans[k].1.closed && polyoffset::point_in_poly(q.x, q.y, &polys[k])).count() % 2 == 1
    };
    let mut out: Vec<cutplan::PlasmaPlan> = vec![];
    for (i, (s, p)) in plans.iter().enumerate() {
        let mut p = p.clone();
        let outside = p.closed && !p.hole;
        if outside && p.runs.is_none() && p.lead.as_ref().is_some_and(|q| in_part(i, q)) {
            let mut best = None;
            if plans.iter().filter(|o| std::ptr::eq(o.0, *s)).count() == 1 {
                for k in 0..48 {
                    let mut moved = (*s).clone();
                    moved["cutStart"] = json!((k as f64 + 0.5) / 48.0);
                    let (_, sp) = plan_shape(&moved, cut, settings)?;
                    if let [q] = &sp.plans[..] {
                        if q.lead.as_ref().is_some_and(|l| !in_part(i, l)) {
                            best = Some(q.clone());
                            break;
                        }
                    }
                }
            }
            match best {
                Some(q) => p = q,
                None => p.lead = None,
            }
        }
        if outside && p.out.as_ref().is_some_and(|q| in_part(i, q)) {
            p.out = None;
        }
        out.push(p);
    }
    let plain = |l: &[cutplan::Pt]| -> Vec<[f64; 2]> { l.iter().map(|q| [q.x, q.y]).collect() };
    let cuts: Vec<(Vec<Vec<[f64; 2]>>, bool)> = out
        .iter()
        .map(|p| match &p.runs {
            Some(r) => (r.iter().map(|r| plain(r)).collect(), false),
            None => (vec![plain(&p.pts)], p.closed),
        })
        .collect();
    let left = crate::pathops::shared_cuts(&cuts, SHARE_TOL);
    Ok(out
        .into_iter()
        .zip(left)
        .enumerate()
        .filter_map(|(i, (mut p, l))| {
            if let Some(l) = l {
                if l.is_empty() {
                    return None;
                }
                p.runs = Some(l.iter().map(|r| r.iter().map(|q| cutplan::Pt { x: q[0], y: q[1] }).collect()).collect());
                p.lead = None;
                p.out = None;
                p.over = vec![];
            }
            Some((i, p))
        })
        .collect())
}
/// ab Werk: so viele mm kleiner wird ein Loch vorgeschnitten, das aufgebohrt wird
pub const PILOT_UNDER: f64 = 2.0;
/// ab Werk: so viele mm vor und nach einer Ecke wird langsamer geschnitten
pub const CORNER_DIST: f64 = 5.0;
/// ab Werk: Sekunden zwischen Zünden am Blechrand und Losfahren
pub const EDGE_DELAY: f64 = 0.3;

/// Schnitt mit den Werten eines Testschnitts ({speed, pierceDelay, kerf, holeKerf} an der Form)
fn with_test(cut: &Value, own: Option<&Value>) -> Value {
    let mut c = cut.clone();
    for k in ["speed", "pierceDelay", "kerf", "holeKerf"] {
        if let Some(v) = own.and_then(|o| get(o, k)).and_then(|v| v.as_f64()).filter(|v| v.is_finite() && *v >= 0.0) {
            c[k] = if v.fract() == 0.0 { json!(v as i64) } else { json!(v) };
        }
    }
    c
}

/// Mitte der Form in mm
fn spot_of(s: &Value) -> Option<Value> {
    let paths: Vec<(Vec<[f64; 2]>, bool)> = crate::jsmath::with_window(|| shapes::shape_to_paths(s)).into_iter().map(|p| (p.pts.iter().map(|q| [q.x / PX, q.y / PX]).collect(), p.closed)).collect();
    plasmaspot::box_of(&paths).map(|(c, _)| json!([c[0], c[1]]))
}

/// how close two lines have to lie to count as the same cut (mm)
const SHARE_TOL: f64 = 0.05;

/// Der Auftrag (plasmaJob in plasmaJob.ts). Antwort { job } oder { no: Grund }; mit `record` dazu je geplanter Form
/// { input, plan } für tests/cutPlanRust.test.ts
pub fn run(a: &Value) -> Result<Value, String> {
    let nul = Value::Null;
    let all: &[Value] = get(a, "shapes").and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&[]);
    let cuts: &[Value] = get(a, "cuts").and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&[]);
    let fallback = get(a, "fallback").and_then(|v| v.as_str());
    let settings = get(a, "settings").unwrap_or(&nul);
    let empty = Map::new();
    let tmm = get(a, "tmm").and_then(|v| v.as_object()).unwrap_or(&empty);
    let record = truthy(get(a, "record"));
    let share = truthy(get(settings, "shareCuts"));
    let text = |k: &str| {
        tmm.get(k)
            .and_then(|v| v.as_str())
            .map(String::from)
            .unwrap_or_else(|| k.to_string())
    };

    // Faltlinien aus der Faltschachtel: Plasma schneidet immer durch – also nicht mitnehmen
    let shapes: Vec<&Value> = all.iter().filter(|s| !truthy(get(s, "foldLine"))).collect();
    if shapes.is_empty() {
        return Ok(json!({ "no": "no shapes" }));
    }
    // cutForShape (plasmaCuts.ts): eigener Schnitt, sonst der gewählte, sonst der erste
    let id_of = |c: &Value| get(c, "id").and_then(|v| v.as_str()).map(String::from);
    let first_id = cuts.first().and_then(id_of);
    let mut groups: Vec<(String, Vec<&Value>)> = vec![];
    for s in &shapes {
        let own = get(s, "plasmaCutId")
            .and_then(|v| v.as_str())
            .filter(|id| !id.is_empty() && cuts.iter().any(|c| id_of(c).as_deref() == Some(*id)));
        let Some(id) = own
            .map(String::from)
            .or_else(|| fallback.map(String::from))
            .or_else(|| first_id.clone())
        else {
            continue;
        };
        match groups.iter_mut().find(|g| g.0 == id) {
            Some(g) => g.1.push(s),
            None => groups.push((id, vec![s])),
        }
    }
    // Rest zerschneiden (scrapcut.rs): erst, wenn alle Teile fertig sind – ein eigener Block je Schnitt ganz am Ende
    let is_last = |s: &Value| truthy(get(s, "plasmaLast"));
    // Testschnitte (plasmatest.rs) bringen eigene Werte mit: je Satz Werte ein eigener Block mit seiner Überschrift
    let mut order: Vec<(Value, bool, Vec<&Value>)> = vec![];
    for last in [false, true] {
        for cut in cuts {
            let Some((_, list)) = id_of(cut).and_then(|id| groups.iter().find(|g| g.0 == id)) else { continue };
            let mut sets: Vec<(Option<&Value>, Vec<&Value>)> = vec![];
            for s in list.iter().copied().filter(|s| is_last(s) == last) {
                let own = get(s, "plasmaTest").filter(|v| v.is_object());
                match sets.iter_mut().find(|x| x.0 == own) {
                    Some(x) => x.1.push(s),
                    None => sets.push((own, vec![s])),
                }
            }
            for (own, l) in sets {
                order.push((with_test(cut, own), last, l));
            }
        }
    }
    let mut ok = true;
    let mut rec = vec![];
    let mut done: Vec<CutPlans> = vec![];
    for (cut, last, list) in &order {
        let last = *last;
        let ci = done.len();
        let name = get(cut, "name").map(js_string).unwrap_or_else(|| "undefined".into());
        let kerf = get(cut, "kerf").map(js_string).unwrap_or_else(|| "undefined".into());
        let (mut plans, mut spots, mut warns, mut skipped) = (vec![], vec![], vec![], 0usize);
        let mut shared: Vec<(&Value, cutplan::PlasmaPlan)> = vec![];
        // Nummer der Form und Startpunkt von Hand zu jedem Eintrag
        let mut origin: Vec<(usize, bool)> = vec![];
        for (si, s) in list.iter().enumerate() {
            let what = shape_op(s, settings);
            match what["op"].as_str() {
                Some("skip") => {
                    skipped += 1;
                    continue;
                }
                Some("spot") => {
                    spots.push(json!([what["at"]["x"], what["at"]["y"]]));
                    continue;
                }
                _ => {}
            }
            let (input, sp) = plan_shape(s, cut, settings)?;
            let n = js_num((si + 1) as f64);
            if sp.too_small {
                warns.push(warn(
                    "pgw.tooSmall",
                    &[("name", name.clone()), ("n", n.clone()), ("k", kerf.clone())],
                ));
            }
            if sp.lead_short {
                warns.push(warn("pgw.leadShort", &[("name", name.clone()), ("n", n.clone())]));
            }
            if sp.dir_by_hand {
                warns.push(warn("cut.plasmaDir", &[("name", name.clone()), ("n", n.clone())]));
            }
            if sp.start_in_tab {
                warns.push(warn("cut.startInTab", &[]));
            }
            // zum Vorschneiden bleibt nichts übrig: wenigstens die Mitte markieren
            if sp.plans.is_empty() && plasmaspot::plasma_op_of(s) == "pilot" {
                if let Some(at) = spot_of(s) {
                    warns.pop();
                    spots.push(at);
                    continue;
                }
            }
            let fixed = get(s, "cutStart").is_some_and(|v| v.is_number());
            for p in &sp.plans {
                if share {
                    shared.push((*s, p.clone()));
                    origin.push((si + 1, fixed));
                } else {
                    plans.push(Planned { p: p.clone(), n: si + 1, fixed });
                }
            }
            if record {
                rec.push(json!({ "input": input, "plan": serde_json::to_value(&sp).map_err(|e| e.to_string())? }));
            }
        }
        if share {
            for (k, p) in share_cuts(&shared, cut, settings)? {
                let (n, fixed) = origin[k];
                plans.push(Planned { p, n, fixed });
            }
        }
        let num_s = |k: &str| get(cut, k).map(js_string).unwrap_or_else(|| "undefined".into());
        // Überschrift des Schnitts (mit seinem Namen) fertig als Kommentar
        let head = format!(
            "({})",
            ascii(&fill(
                &text(if last { "pgc.scrap" } else { "pgc.cut" }),
                &[
                    ("i", js_num((ci + 1) as f64)),
                    // `gcName`: siehe laserjob.rs
                    ("name", get(cut, "gcName").map(js_string).unwrap_or_else(|| name.clone())),
                    ("f", num_s("speed")),
                    ("k", kerf.clone())
                ]
            ))
        );
        done.push(CutPlans { cut: cut.clone(), last, head, plans, spots, warns, skipped });
    }
    let sheet = get(a, "sheet").and_then(|v| v.as_array()).and_then(|v| Some([v.first()?.as_f64()?, v.get(1)?.as_f64()?, v.get(2)?.as_f64()?, v.get(3)?.as_f64()?]));
    place_leads(&mut done, settings, sheet);
    // vor dem ersten Schnitt durch den Rest anhalten: nur, wenn vorher etwas geschnitten wurde und es nicht abgestellt ist
    let stop = done.iter().position(|c| c.last).filter(|i| *i > 0 && get(settings, "scrapPause") != Some(&json!(false)));
    let out_cuts: Vec<Value> = done
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let v = |k: &str| get(&c.cut, k);
            let plans: Vec<Value> = c.plans.iter().map(|q| plan_json(&q.p, &mut ok)).collect();
            let mut j = json!({
                "head": c.head, "speed": v("speed"), "pierceHeight": v("pierceHeight"), "pierceDelay": v("pierceDelay"),
                "cutHeight": v("cutHeight"), "plans": plans, "spots": c.spots, "warns": c.warns, "skipped": c.skipped,
            });
            if stop == Some(i) {
                j["pause"] = json!(true);
            }
            // in Bewegung einstechen: nur, wenn es eingestellt ist
            for k in ["pierceMove", "pierceWait"] {
                if let Some(n) = v(k).and_then(|v| v.as_f64()).filter(|n| *n > 0.0) {
                    j[k] = json!(n);
                }
            }
            j
        })
        .collect();
    let g = |k: &str| get(settings, k).cloned().unwrap_or(Value::Null);
    let b = |k: &str| truthy(get(settings, k));
    let texts: Map<String, Value> = tmm
        .iter()
        .filter(|(k, _)| k.as_str() != "pgc.cut")
        .map(|(k, v)| (k.clone(), json!(ascii(v.as_str().unwrap_or(k)))))
        .collect();
    let mut job = json!({
        "version": JOB_VERSION,
        "folds": all.len() - shapes.len(),
        "settings": Value::Null,
        // Arbeitsfläche: Umwege bleiben darauf (ohne Angabe keine Grenze)
        "bed": if b("avoidCut") { get(a, "bed").cloned().unwrap_or(Value::Null) } else { Value::Null },
        "cuts": out_cuts,
        "texts": texts,
        "warnTexts": get(a, "warnTexts").cloned().unwrap_or(json!({})),
    });
    job["settings"] = json!({
            "safeZ": g("safeZ"), "useZ": b("useZ"), "probe": b("probe"), "probeOffset": g("probeOffset"), "probeDist": g("probeDist"),
            "thc": g("thc"), "thcOut": g("thcOut"), "antiDive": g("antiDive"), "smallHole": g("smallHole"), "holeSpeed": g("holeSpeed"),
            "avoidCut": b("avoidCut"), "optimizeOrder": b("optimizeOrder"), "spotTime": g("spotTime"), "probeSkip": g("probeSkip"), "spread": b("spread"),
    });
    // neuere Einstellungen nur mitgeben, wenn sie etwas ändern
    let n = |k: &str| get(settings, k).and_then(|v| v.as_f64()).filter(|v| v.is_finite());
    if let Some(p) = n("cornerPct").filter(|p| *p < 100.0) {
        job["settings"]["cornerPct"] = json!(p);
        job["settings"]["cornerDist"] = json!(n("cornerDist").unwrap_or(CORNER_DIST));
    }
    if n("edgeMax").is_some_and(|v| v > 0.0) {
        job["settings"]["edgeDelay"] = json!(n("edgeDelay").unwrap_or(EDGE_DELAY));
    }
    // nur Zahlen, die JSON unverändert überträgt
    let mut r = if ok {
        json!({ "job": job })
    } else {
        json!({ "no": "a value is not a number" })
    };
    if record {
        r["record"] = json!(rec);
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64, mode: &str) -> Value {
        let p = |x: f64, y: f64| json!({ "x": x * PX, "y": y * PX });
        json!({ "type": "polyline", "closed": true, "millingMode": mode, "points": [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)] })
    }
    fn cut(id: &str, name: &str) -> Value {
        json!({ "id": id, "name": name, "speed": 1500, "kerf": 1.5, "pierceHeight": 3.8, "pierceDelay": 0.5, "cutHeight": 1.5, "leadIn": 3, "leadOut": 0 })
    }
    fn settings() -> Value {
        json!({ "safeZ": 10, "useZ": true, "probe": false, "probeOffset": 0, "probeDist": 100, "overcut": 1, "thc": "none", "thcOut": "M8",
                "antiDive": 5, "smallHole": 25, "holeSpeed": 60, "avoidCut": false, "optimizeOrder": true, "spotMax": 0, "spotTime": 100, "probeSkip": 0, "spread": false })
    }

    #[test]
    fn groups_by_cut_in_list_order_and_leaves_out_folds() {
        let mut own = rect(20.0, 0.0, 30.0, 10.0, "inside");
        own["plasmaCutId"] = json!("B");
        let a = json!({
            "shapes": [rect(0.0, 0.0, 10.0, 10.0, "outside"), json!({ "type": "line", "x": 0, "y": 0, "w": 10, "h": 0, "foldLine": true }), own],
            "cuts": [cut("B", "Dünn (2 mm)"), cut("A", "Dick")], "fallback": "A", "settings": settings(),
            "tmm": { "pgc.cut": "Schnitt {i}: {name} F{f} Spalt {k}", "gc.end": "Ende" }, "warnTexts": {},
        });
        let r = run(&a).unwrap();
        let job = &r["job"];
        assert_eq!(job["folds"], 1);
        let cuts = job["cuts"].as_array().unwrap();
        assert_eq!(cuts.len(), 2);
        assert_eq!(cuts[0]["head"], "(Schnitt 1: Duenn 2 mm F1500 Spalt 1.5)");
        assert_eq!(cuts[1]["head"], "(Schnitt 2: Dick F1500 Spalt 1.5)");
        assert_eq!(cuts[0]["plans"].as_array().unwrap().len(), 1);
        assert_eq!(job["texts"], json!({ "gc.end": "Ende" }));
        assert!(job["bed"].is_null());
        // der Auftrag passt zu plasmagcode.rs
        let parsed: crate::plasmagcode::Job = serde_json::from_value(job.clone()).unwrap();
        assert!(crate::plasmagcode::generate(&parsed).unwrap().gcode.is_some());
    }

    #[test]
    fn only_folds_or_nothing() {
        let a = json!({ "shapes": [json!({ "type": "line", "foldLine": true })], "cuts": [cut("A", "x")], "settings": settings() });
        assert_eq!(run(&a).unwrap(), json!({ "no": "no shapes" }));
    }

    #[test]
    fn neighbours_share_a_cut_and_start_outside_each_other() {
        // two plates exactly one kerf apart; the approach of the second would start in the first one
        let mut right = rect(41.5, 0.0, 81.5, 30.0, "outside");
        right["cutStart"] = json!(0.0);
        let mut a = json!({ "shapes": [rect(0.0, 0.0, 40.0, 30.0, "outside"), right], "cuts": [cut("A", "x")], "settings": settings(), "tmm": {} });
        let free = run(&a).unwrap();
        assert_eq!(free["job"]["cuts"][0]["plans"].as_array().unwrap().len(), 2);
        a["settings"]["shareCuts"] = json!(true);
        let r = run(&a).unwrap();
        let p = r["job"]["cuts"][0]["plans"].as_array().unwrap().clone();
        // the first one whole, with its approach in the waste
        assert!(p[0]["runs"].is_null() && !p[0]["lead"].is_null(), "{}", p[0]);
        let l = [p[0]["lead"][0].as_f64().unwrap(), p[0]["lead"][1].as_f64().unwrap()];
        assert!(!(l[0] > 41.5 && l[0] < 81.5 && l[1] > 0.0 && l[1] < 30.0), "{l:?}");
        // the second one without the common side
        let runs = p[1]["runs"].as_array().unwrap();
        assert_eq!(runs.len(), 1);
        for q in runs[0].as_array().unwrap() {
            let (x, y) = (q[0].as_f64().unwrap(), q[1].as_f64().unwrap());
            assert!((x - 40.75).abs() > 0.05 || y <= 0.2 || y >= 29.8, "{q}");
        }
        assert!(p[1]["lead"].is_null() && p[1]["out"].is_null());
        let parsed: crate::plasmagcode::Job = serde_json::from_value(r["job"].clone()).unwrap();
        assert!(crate::plasmagcode::generate(&parsed).unwrap().gcode.is_some());
    }

    fn pts_of(v: &Value) -> Vec<[f64; 2]> {
        v.as_array().map(|a| a.iter().map(|q| [q[0].as_f64().unwrap(), q[1].as_f64().unwrap()]).collect()).unwrap_or_default()
    }
    fn gcode(a: &Value) -> (String, Vec<String>) {
        let r = run(a).unwrap();
        let parsed: crate::plasmagcode::Job = serde_json::from_value(r["job"].clone()).unwrap();
        let o = crate::plasmagcode::generate(&parsed).unwrap();
        (o.gcode.unwrap(), o.warnings.iter().map(|w| w.key.clone()).collect())
    }

    /// Der Einstich darf nie in einem Nachbarteil liegen: drei Teile nebeneinander, Lücke kleiner als die Anfahrt
    #[test]
    fn never_pierces_in_the_part_next_door() {
        for arc in [false, true] {
            for (gap, lead) in [(2.0, 3.0), (3.0, 3.0), (3.0, 5.0), (5.0, 5.0), (5.0, 7.0), (10.0, 7.0), (2.0, 12.0)] {
                let l = rect(-60.0 - gap, -40.0, -gap, 70.0, "outside");
                let r = rect(40.0 + gap, -40.0, 100.0 + gap, 70.0, "outside");
                let mut c = cut("A", "x");
                c["leadIn"] = json!(lead);
                c["leadOut"] = json!(lead);
                let mut s = settings();
                s["leadArc"] = json!(arc);
                let a = json!({ "shapes": [rect(0.0, 0.0, 40.0, 30.0, "outside"), l, r], "cuts": [c], "settings": s, "tmm": {} });
                let o = run(&a).unwrap();
                for p in o["job"]["cuts"][0]["plans"].as_array().unwrap() {
                    let mut all = pts_of(&json!([p["lead"]]));
                    all.extend(pts_of(&p["way"]));
                    if !p["out"].is_null() {
                        all.extend(pts_of(&json!([p["out"]])));
                    }
                    assert!(!all.is_empty(), "arc {arc} gap {gap} lead {lead}: no approach");
                    for q in all {
                        let part = |x0: f64, y0: f64, x1: f64, y1: f64| q[0] > x0 && q[0] < x1 && q[1] > y0 && q[1] < y1;
                        assert!(!part(0.0, 0.0, 40.0, 30.0) && !part(-60.0 - gap, -40.0, -gap, 70.0) && !part(40.0 + gap, -40.0, 100.0 + gap, 70.0), "arc {arc} gap {gap} lead {lead}: {q:?}");
                    }
                }
                assert_eq!(o["job"]["cuts"][0]["warns"], json!([]));
            }
        }
    }

    /// ganz umbaut (Lücke 1,8 mm): Einstich auf der Kontur, mit Hinweis. Ein kleines Teil im Loch zählt auch
    #[test]
    fn walled_in_parts_and_parts_in_holes() {
        let c = cut("A", "x");
        let a = json!({ "shapes": [rect(0.0, 0.0, 20.0, 20.0, "outside"), rect(-60.0, -60.0, 80.0, -1.8, "outside"), rect(-60.0, 21.8, 80.0, 80.0, "outside"),
            rect(-60.0, -1.7, -1.8, 21.7, "outside"), rect(21.8, -1.7, 80.0, 21.7, "outside")], "cuts": [c.clone()], "settings": settings(), "tmm": {} });
        let o = run(&a).unwrap();
        assert!(o["job"]["cuts"][0]["plans"][0]["lead"].is_null());
        assert_eq!(o["job"]["cuts"][0]["warns"][0]["key"], "pgw.leadPart");
        // Loch 40 × 40 mit einem Teil 34 × 34 darin: Anfahrt des Lochs läge im kleinen Teil
        let mut c = c;
        c["leadIn"] = json!(6);
        let a = json!({ "shapes": [rect(0.0, 0.0, 60.0, 60.0, "outside"), rect(10.0, 10.0, 50.0, 50.0, "inside"), rect(13.0, 13.0, 47.0, 47.0, "outside")], "cuts": [c], "settings": settings(), "tmm": {} });
        let o = run(&a).unwrap();
        let l = pts_of(&json!([o["job"]["cuts"][0]["plans"][1]["lead"]]))[0];
        assert!(!(l[0] > 13.0 && l[0] < 47.0 && l[1] > 13.0 && l[1] < 47.0), "{l:?}");
        assert!(l[0] > 10.0 && l[0] < 50.0 && l[1] > 10.0 && l[1] < 50.0, "{l:?}");
    }

    /// Im Bogen: der letzte Schritt der Anfahrt läuft in Richtung der Kontur, alles bleibt im Abfall
    #[test]
    fn arc_lead_runs_smoothly_into_the_contour() {
        let mut s = settings();
        s["leadArc"] = json!(true);
        s["smallHole"] = json!(0);
        let circle = |r: f64| json!({ "id": "c", "type": "circle", "x": 200.0, "y": 200.0, "w": r * PX, "h": 0.0, "millingMode": "inside" });
        for shape in [rect(0.0, 0.0, 40.0, 30.0, "outside"), rect(0.0, 0.0, 40.0, 30.0, "inside"), circle(6.0), circle(30.0)] {
            let hole = shape["millingMode"] == "inside";
            let mut c = cut("A", "x");
            c["leadIn"] = json!(5);
            let o = run(&json!({ "shapes": [shape], "cuts": [c], "settings": s, "tmm": {} })).unwrap();
            let p = &o["job"]["cuts"][0]["plans"][0];
            let (pts, way) = (pts_of(&p["pts"]), pts_of(&p["way"]));
            assert!(way.len() >= 5, "{p}");
            let (a, b, q) = (way[way.len() - 1], pts[0], pts[1]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [q[0] - b[0], q[1] - b[1]]);
            let turn = ((u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1])).to_degrees().abs();
            assert!(turn < 16.0, "{turn}°");
            for w in way.iter().chain([&pts_of(&json!([p["lead"]]))[0]]) {
                assert_eq!(polyoffset::point_in_poly(w[0], w[1], &pts), hole, "{w:?}");
            }
        }
    }

    /// Kleines Loch: eigener Schnittspalt, kein Überlauf, 2 mm vor dem Ende aus. Ø 10 mit Spalt 2 → Bahn Ø 8 = 25,13 mm
    #[test]
    fn small_holes_have_their_own_kerf_and_stop_early() {
        let mut s = settings();
        s["holeOff"] = json!(2);
        let mut c = cut("A", "x");
        c["holeKerf"] = json!(2);
        c["leadIn"] = json!(2);
        let hole = json!({ "id": "c", "type": "circle", "x": 100.0, "y": 100.0, "w": 5.0 * PX, "h": 0.0, "millingMode": "inside" });
        let a = json!({ "shapes": [hole.clone()], "cuts": [c.clone()], "settings": s, "tmm": {} });
        let p = run(&a).unwrap()["job"]["cuts"][0]["plans"][0].clone();
        assert!((p["size"].as_f64().unwrap() - 8.0).abs() < 0.05, "{}", p["size"]);
        assert_eq!(p["off"], 2.0);
        assert_eq!(p["over"], json!([]));
        let (g, _) = gcode(&a);
        let pts: Vec<[f64; 2]> = g.lines().filter(|l| l.starts_with("G1 X")).map(|l| { let v: Vec<f64> = l[3..].split(' ').map(|w| w[1..].parse().unwrap_or(0.0)).collect(); [v[0], v[1]] }).collect();
        // ohne den ersten Punkt (Anfahrt bis zur Kontur)
        let len: f64 = pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        assert!((len - (8.0 * std::f64::consts::PI - 2.0)).abs() < 0.1, "{len}");
        // zum Aufbohren: 2 mm kleiner (ab Werk) → Bahn Ø 6; bleibt nichts übrig, nur die Mitte markieren
        let mut pilot = hole;
        pilot["plasmaOp"] = json!("pilot");
        let p = run(&json!({ "shapes": [pilot.clone()], "cuts": [c.clone()], "settings": s, "tmm": {} })).unwrap()["job"]["cuts"][0]["plans"][0].clone();
        assert!((p["size"].as_f64().unwrap() - 6.0).abs() < 0.05, "{}", p["size"]);
        pilot["w"] = json!(1.5 * PX);
        let o = run(&json!({ "shapes": [pilot], "cuts": [c], "settings": s, "tmm": {} })).unwrap();
        assert_eq!(o["job"]["cuts"][0]["spots"], json!([[50.0, 50.0]]));
        assert_eq!(o["job"]["cuts"][0]["warns"], json!([]));
    }

    /// Rechteck 100 × 50 außen, Ecken mit 50 %: jede der vier Ecken langsam, dazwischen wieder voll; ohne Einstellung wie immer
    #[test]
    fn corners_are_slower_and_stop_the_height_control() {
        let mut s = settings();
        s["thc"] = json!("grblhal");
        let base = json!({ "shapes": [rect(0.0, 0.0, 100.0, 50.0, "outside")], "cuts": [cut("A", "x")], "settings": s, "tmm": {} });
        let (plain, _) = gcode(&base);
        let mut a = base.clone();
        a["settings"]["cornerPct"] = json!(100);
        assert_eq!(gcode(&a).0, plain);
        a["settings"]["cornerPct"] = json!(50);
        let (g, _) = gcode(&a);
        assert!(g.matches(" F750").count() >= 3 && g.matches(" F1500").count() >= 3, "{g}");
        assert!(g.matches("M62 P2").count() >= 4, "{g}");
        // von der externen Box kann mitten im Schnitt nichts umgeschaltet werden, ohne anzuhalten: nur langsamer
        a["settings"]["thc"] = json!("external");
        let (g, _) = gcode(&a);
        assert_eq!(g.matches("M8 ").count(), 1, "{g}");
        assert!(g.contains(" F750"));
        // der Weg ist derselbe: die Länge ändert sich nicht
        let way = |g: &str| -> f64 {
            let p: Vec<[f64; 2]> = g.lines().filter(|l| l.starts_with("G1 X")).map(|l| { let v: Vec<f64> = l[3..].split(' ').map(|w| w[1..].parse().unwrap_or(0.0)).collect(); [v[0], v[1]] }).collect();
            p.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum()
        };
        assert!((way(&g) - way(&plain)).abs() < 0.02, "{} {}", way(&g), way(&plain));
    }

    /// Start am Blechrand: Teil 8 mm vom linken Rand, der Brenner zündet auf der Kante bei x = 0 und misst vorher auf dem Blech
    #[test]
    fn starts_at_the_edge_of_the_sheet() {
        let mut s = settings();
        s["probe"] = json!(true);
        s["edgeMax"] = json!(10);
        let a = json!({ "shapes": [rect(8.0, 50.0, 60.0, 90.0, "outside"), rect(20.0, 60.0, 40.0, 80.0, "inside")], "cuts": [cut("A", "x")], "settings": s, "tmm": {}, "sheet": [0, 0, 200, 200] });
        let o = run(&a).unwrap();
        let p = &o["job"]["cuts"][0]["plans"];
        assert_eq!(p[0]["lead"][0], 0.0);
        assert!(p[0]["edge"][0].as_f64().unwrap() >= 15.0 - 1e-9, "{}", p[0]["edge"]);
        assert!(p[1]["edge"].is_null());
        let (g, _) = gcode(&a);
        let at = [g.rfind("G38.2").unwrap(), g.find("G0 X0 Y9").unwrap(), g.rfind("M3 S1000").unwrap()];
        assert!(at[0] < at[1] && at[1] < at[2], "{g}");
        // ohne Platte, zu weit weg oder Startpunkt von Hand: wie immer
        for (k, v) in [("sheet", Value::Null), ("sheet", json!([-50, 0, 300, 200]))] {
            let mut b = a.clone();
            b[k] = v;
            assert!(run(&b).unwrap()["job"]["cuts"][0]["plans"][0]["edge"].is_null());
        }
        let mut b = a.clone();
        b["shapes"][0]["cutStart"] = json!(0.6);
        assert!(run(&b).unwrap()["job"]["cuts"][0]["plans"][0]["edge"].is_null());
    }

    /// In Bewegung einstechen: 4 mm in 1 s (1,5 s Einstechzeit, 0,5 s warten) = F240 auf Einstechhöhe, dann im Fahren sinken
    #[test]
    fn pierces_while_moving() {
        let mut c = cut("A", "x");
        c["leadIn"] = json!(8);
        c["pierceDelay"] = json!(1.5);
        c["pierceMove"] = json!(4);
        c["pierceWait"] = json!(0.5);
        let a = json!({ "shapes": [rect(0.0, 0.0, 100.0, 50.0, "outside")], "cuts": [c], "settings": settings(), "tmm": {} });
        let (g, w) = gcode(&a);
        assert!(w.is_empty(), "{w:?}");
        assert!(g.contains("G4 P0.5") && !g.contains("G4 P1.5") && g.contains("G1 F240"), "{g}");
        assert!(g.lines().any(|l| l.starts_with("G1 X") && l.contains(" Z1.5 ")), "{g}");
        // Anfahrt zu kurz: im Stand wie immer, mit Hinweis
        let mut b = a.clone();
        b["cuts"][0]["leadIn"] = json!(3);
        let (g, w) = gcode(&b);
        assert_eq!(w, ["pgw.moveShort"]);
        assert!(g.contains("G4 P1.5"));
    }

    /// Rest zerschneiden kommt zuletzt, Testschnitte mit eigenen Werten bekommen eigene Blöcke
    #[test]
    fn scrap_last_and_test_values() {
        let line = |x: f64| json!({ "id": "l", "type": "line", "x": x * PX, "y": 0.0, "w": 0.0, "h": 100.0, "plasmaLast": true });
        let mut t = rect(0.0, 0.0, 10.0, 10.0, "on-line");
        t["plasmaTest"] = json!({ "speed": 900, "pierceDelay": 0.8 });
        let a = json!({ "shapes": [line(5.0), t, rect(20.0, 0.0, 30.0, 10.0, "outside")], "cuts": [cut("A", "x"), cut("B", "y")], "settings": settings(), "tmm": { "pgc.scrap": "Rest {i}", "pgc.cut": "Schnitt {i} F{f}" } });
        let o = run(&a).unwrap();
        let c = o["job"]["cuts"].as_array().unwrap();
        assert_eq!(c.iter().map(|c| c["head"].as_str().unwrap()).collect::<Vec<_>>(), ["(Schnitt 1 F900)", "(Schnitt 2 F1500)", "(Rest 3)"]);
        assert_eq!((&c[0]["speed"], &c[0]["pierceDelay"]), (&json!(900), &json!(0.8)));
        assert_eq!(c[2]["plans"][0]["closed"], false);
    }

    #[test]
    fn spot_and_skip() {
        let mut s = settings();
        s["spotMax"] = json!(8);
        let mut skip = rect(40.0, 0.0, 50.0, 10.0, "outside");
        skip["plasmaOp"] = json!("skip");
        let a = json!({ "shapes": [rect(0.0, 0.0, 5.0, 5.0, "inside"), skip], "cuts": [cut("A", "x")], "settings": s, "tmm": {} });
        let r = run(&a).unwrap();
        let c = &r["job"]["cuts"][0];
        assert_eq!(c["spots"], json!([[2.5, 2.5]]));
        assert_eq!(c["skipped"], 1);
        assert_eq!(c["plans"], json!([]));
    }

    #[test]
    fn tabs_read_like_javascript() {
        let mut s = rect(0.0, 0.0, 80.0, 50.0, "outside");
        s["tabMode"] = json!("manual");
        s["tabPts"] = json!([0, 0.1, "0.75", null, "x"]);
        s["tabLen"] = json!("4");
        let d = shape_cut_data(&s);
        assert_eq!(d["tab"]["pts"], json!([0.0, 0.1, 0.75, 0.0, null]));
        assert_eq!(d["tab"]["len"], json!(4.0));
        assert_eq!(d["tab"]["n"], json!(0.0));
        assert_eq!(d["tab"]["outline"].as_array().unwrap().len(), 4);
        assert!(d["path"].is_null());
    }

    /// Shared cuts keep a start set by hand, also when a doubled part in front of it falls away
    #[test]
    fn shared_cuts_keep_the_start_set_by_hand() {
        let mut parts = vec![rect(0.0, 0.0, 40.0, 30.0, "outside"), rect(41.5, 0.0, 81.5, 30.0, "outside"), rect(100.0, 0.0, 140.0, 30.0, "outside")];
        parts[2]["cutStart"] = json!(0.6);
        // lies on the first one: nothing of it is left to cut
        parts.insert(1, rect(0.0, 0.0, 40.0, 30.0, "outside"));
        let mut a = json!({ "shapes": parts, "cuts": [cut("A", "x")], "settings": settings(), "tmm": {} });
        let free = run(&a).unwrap();
        a["settings"]["shareCuts"] = json!(true);
        let r = run(&a).unwrap();
        let last = |r: &Value| r["job"]["cuts"][0]["plans"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(last(&r)["pts"][0], last(&free)["pts"][0], "the start set by hand");
    }
}
