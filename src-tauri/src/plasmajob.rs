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
    let input = plan_input(
        s,
        kerf,
        get(cut, "leadIn").unwrap_or(&nul),
        get(cut, "leadOut").unwrap_or(&nul),
        get(settings, "overcut").unwrap_or(&nul),
        get(settings, "smallHole").unwrap_or(&nul),
    )?;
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
    if !p.area.is_finite() || !p.size.is_finite() {
        *ok = false;
    }
    json!({ "pts": pts, "closed": p.closed, "lead": lead, "over": over, "out": out, "area": p.area, "hole": p.hole, "size": p.size, "runs": runs })
}

fn warn(key: &str, p: &[(&str, String)]) -> Value {
    json!({ "key": key, "p": p.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>() })
}

/// Neighbours share a cut: an approach that would start in the neighbour moves to another place, and what an earlier
/// contour already cuts is left out
fn share_cuts(plans: &[(&Value, cutplan::PlasmaPlan)], cut: &Value, settings: &Value) -> Result<Vec<cutplan::PlasmaPlan>, String> {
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
        .filter_map(|(mut p, l)| {
            if let Some(l) = l {
                if l.is_empty() {
                    return None;
                }
                p.runs = Some(l.iter().map(|r| r.iter().map(|q| cutplan::Pt { x: q[0], y: q[1] }).collect()).collect());
                p.lead = None;
                p.out = None;
                p.over = vec![];
            }
            Some(p)
        })
        .collect())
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
    let mut ok = true;
    let mut rec = vec![];
    let mut out_cuts = vec![];
    for cut in cuts {
        let Some(id) = id_of(cut) else { continue };
        let Some((_, list)) = groups.iter().find(|g| g.0 == id) else {
            continue;
        };
        let ci = out_cuts.len();
        let name = get(cut, "name").map(js_string).unwrap_or_else(|| "undefined".into());
        let kerf = get(cut, "kerf").map(js_string).unwrap_or_else(|| "undefined".into());
        let (mut plans, mut spots, mut warns, mut skipped) = (vec![], vec![], vec![], 0usize);
        let mut shared: Vec<(&Value, cutplan::PlasmaPlan)> = vec![];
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
            for p in &sp.plans {
                if share {
                    shared.push((*s, p.clone()));
                } else {
                    plans.push(plan_json(p, &mut ok));
                }
            }
            if record {
                rec.push(json!({ "input": input, "plan": serde_json::to_value(&sp).map_err(|e| e.to_string())? }));
            }
        }
        if share {
            for p in share_cuts(&shared, cut, settings)? {
                plans.push(plan_json(&p, &mut ok));
            }
        }
        let num_s = |k: &str| get(cut, k).map(js_string).unwrap_or_else(|| "undefined".into());
        // Überschrift des Schnitts (mit seinem Namen) fertig als Kommentar
        let head = format!(
            "({})",
            ascii(&fill(
                &text("pgc.cut"),
                &[
                    ("i", js_num((ci + 1) as f64)),
                    ("name", name.clone()),
                    ("f", num_s("speed")),
                    ("k", kerf.clone())
                ]
            ))
        );
        out_cuts.push(json!({
            "head": head, "speed": get(cut, "speed"), "pierceHeight": get(cut, "pierceHeight"), "pierceDelay": get(cut, "pierceDelay"),
            "cutHeight": get(cut, "cutHeight"), "plans": plans, "spots": spots, "warns": warns, "skipped": skipped,
        }));
    }
    let g = |k: &str| get(settings, k).cloned().unwrap_or(Value::Null);
    let b = |k: &str| truthy(get(settings, k));
    let texts: Map<String, Value> = tmm
        .iter()
        .filter(|(k, _)| k.as_str() != "pgc.cut")
        .map(|(k, v)| (k.clone(), json!(ascii(v.as_str().unwrap_or(k)))))
        .collect();
    let job = json!({
        "version": JOB_VERSION,
        "folds": all.len() - shapes.len(),
        "settings": {
            "safeZ": g("safeZ"), "useZ": b("useZ"), "probe": b("probe"), "probeOffset": g("probeOffset"), "probeDist": g("probeDist"),
            "thc": g("thc"), "thcOut": g("thcOut"), "antiDive": g("antiDive"), "smallHole": g("smallHole"), "holeSpeed": g("holeSpeed"),
            "avoidCut": b("avoidCut"), "optimizeOrder": b("optimizeOrder"), "spotTime": g("spotTime"), "probeSkip": g("probeSkip"), "spread": b("spread"),
        },
        // Arbeitsfläche: Umwege bleiben darauf (ohne Angabe keine Grenze)
        "bed": if b("avoidCut") { get(a, "bed").cloned().unwrap_or(Value::Null) } else { Value::Null },
        "cuts": out_cuts,
        "texts": texts,
        "warnTexts": get(a, "warnTexts").cloned().unwrap_or(json!({})),
    });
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
}
