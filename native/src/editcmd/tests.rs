//! Tests der Bearbeiten-Befehle: Formen rein → erwartete Formen raus, ein Rückgängig-Schritt stellt alles wieder her,
//! Kennungen bleiben eindeutig, danach ist ausgewählt, was die App auswählt.
use super::*;
use crate::edit::Editor;

const MM: f64 = MM_TO_PX;

fn proj(shapes: &[Value]) -> Project {
    let text = json!({ "format": "cnc-craft-project", "version": 1, "bed": { "w": 300, "h": 200 }, "shapes": shapes }).to_string();
    Project::parse(&text).ok().unwrap()
}
fn rect(id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
    json!({ "id": id, "type": "rect", "x": x, "y": y, "w": w, "h": h, "millingMode": "outside", "millingDepth": -2.0 })
}
fn line(id: &str, a: [f64; 2], b: [f64; 2]) -> Value {
    json!({ "id": id, "type": "line", "x": a[0], "y": a[1], "w": b[0] - a[0], "h": b[1] - a[1], "millingMode": "on-line" })
}
fn poly(id: &str, pts: &[[f64; 2]], closed: bool) -> Value {
    let mut s = json!({ "id": id, "type": "polyline", "points": pts.iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect::<Vec<_>>(),
        "closed": closed, "x": 0, "y": 0, "w": 0, "h": 0, "millingMode": if closed { "outside" } else { "on-line" } });
    shapes::update_polyline_bounds(&mut s);
    s
}
fn circle(id: &str, x: f64, y: f64, r: f64) -> Value {
    json!({ "id": id, "type": "circle", "x": x, "y": y, "w": r, "h": r, "millingMode": "outside" })
}

/// Befehl als ein Schritt: höchstens ein neuer Rückgängig-Schritt, Kennungen eindeutig, Rückgängig/Wiederholen stimmen.
/// Antwort: Meldungen und Auswahl gleich nach dem Befehl
fn run(p: &mut Project, ed: &mut Editor, f: impl FnOnce(&mut Vec<Value>, &mut Sel, &mut u64) -> Vec<Msg>) -> (Vec<Msg>, Sel) {
    let before = p.shapes().to_vec();
    let steps = ed.pos;
    let mut out = vec![];
    ed.change(p, |s, sel, seed| out = f(s, sel, seed));
    let sel = ed.sel.clone();
    if p.shapes() == before.as_slice() {
        assert_eq!(ed.pos, steps, "no change, no step");
        return (out, sel);
    }
    assert_eq!(ed.pos, steps + 1, "exactly one undo step");
    let mut ids: Vec<String> = p.shapes().iter().map(|s| s["id"].to_string()).collect();
    ids.sort();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n, "ids stay unique");
    let after = p.shapes().to_vec();
    assert!(ed.undo(p));
    assert_eq!(p.shapes(), before.as_slice(), "undo restores");
    assert!(ed.redo(p));
    assert_eq!(p.shapes(), after.as_slice(), "redo again");
    (out, sel)
}
fn ed_with(sel: &[usize]) -> Editor {
    let mut ed = Editor::new(12345);
    ed.sel = sel.iter().copied().collect();
    ed
}
fn bounds(s: &Value) -> [f64; 4] {
    let b = shapes::shape_bounds(s).unwrap();
    [b.min_x, b.min_y, b.max_x, b.max_y]
}
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}
fn keys(m: &[Msg]) -> Vec<&str> {
    m.iter().map(|x| x.key.as_str()).collect()
}
fn var<'a>(m: &'a Msg, k: &str) -> &'a str {
    m.vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str()).unwrap()
}
fn pts_of(s: &Value) -> Vec<[f64; 2]> {
    s["points"].as_array().unwrap().iter().map(|q| [q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap()]).collect()
}
fn ctx(machine: &'static str) -> Ctx {
    Ctx {
        machine,
        layers: vec![json!({ "id": "cut", "mode": "line", "power": 90 }), json!({ "id": "mark", "mode": "line", "power": 15 }), json!({ "id": "fill", "mode": "fill", "power": 5 })],
        cuts: vec![json!({ "id": "p1" }), json!({ "id": "p2" })],
    }
}

// ------------------------------------------------------------------ kombinieren

#[test]
fn union_subtract_intersect_like_the_app() {
    let shapes = [rect("a", 0.0, 0.0, 40.0, 20.0), rect("b", 20.0, 0.0, 40.0, 20.0), circle("c", 200.0, 100.0, 5.0)];
    // Vereinen: ein Umriss von 0 bis 60
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0, 1]);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| combine(s, sel, seed, "union"));
    assert_eq!(m, vec![Msg::nums("ops.unionDone", &[("n", 2.0), ("m", 1.0)])]);
    assert_eq!(p.shapes().len(), 2);
    assert_eq!(p.shapes()[0]["id"], "c");
    let u = &p.shapes()[1];
    assert_eq!((u["type"].as_str(), u["closed"].as_bool()), (Some("polyline"), Some(true)));
    assert_eq!(bounds(u), [0.0, 0.0, 60.0, 20.0]);
    assert_eq!(sel, [1].into_iter().collect());
    // Abziehen: die zweite Form fällt weg, übrig bleibt 0..20
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0, 1]);
    let (m, _) = run(&mut p, &mut ed, |s, sel, seed| combine(s, sel, seed, "subtract"));
    assert_eq!(keys(&m), ["ops.subtractDone"]);
    assert_eq!(bounds(&p.shapes()[1]), [0.0, 0.0, 20.0, 20.0]);
    // Schnittmenge: 20..40
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0, 1]);
    let (m, _) = run(&mut p, &mut ed, |s, sel, seed| combine(s, sel, seed, "intersect"));
    assert_eq!(keys(&m), ["ops.intersectDone"]);
    assert_eq!(bounds(&p.shapes()[1]), [20.0, 0.0, 40.0, 20.0]);
    // ohne Überlappung: Meldung, nichts geändert
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0, 2]);
    let (m, _) = run(&mut p, &mut ed, |s, sel, seed| combine(s, sel, seed, "intersect"));
    assert_eq!(keys(&m), ["ops.noOverlap"]);
    assert_eq!(p.shapes(), &shapes[..]);
    // nur eine Form: braucht zwei
    let mut ed = ed_with(&[0]);
    let (m, _) = run(&mut p, &mut ed, |s, sel, seed| combine(s, sel, seed, "union"));
    assert_eq!(keys(&m), ["ops.needTwo"]);
}

#[test]
fn split_by_a_line_and_weld_with_scores() {
    let mut p = proj(&[rect("a", 0.0, 0.0, 40.0, 20.0), line("l", [20.0, -10.0], [20.0, 30.0])]);
    let mut ed = ed_with(&[0, 1]);
    let (m, sel) = run(&mut p, &mut ed, split_by_line);
    assert_eq!(m, vec![Msg::nums("ops.splitDone", &[("n", 2.0), ("m", 2.0)])]);
    let mut b: Vec<[f64; 4]> = p.shapes().iter().map(bounds).collect();
    b.sort_by(|x, y| x[0].total_cmp(&y[0]));
    // die Schnittlinie nimmt 0,01 Welt-Pixel auf jeder Seite weg (shapeops.rs)
    assert_eq!(b, [[0.0, 0.0, 19.99, 20.0], [20.01, 0.0, 40.0, 20.0]]);
    assert_eq!(sel.len(), 2);

    // Verbinden + Anritzen: Ritzlinie in der schwächsten Linien-Ebene, 0,3 mm tief
    assert_eq!(mark_extra(&ctx("laser")), json!({ "laserLayerId": "mark", "millingDepth": -0.3 }));
    let mut p = proj(&[rect("a", 0.0, 0.0, 40.0, 20.0), rect("b", 20.0, 0.0, 40.0, 20.0)]);
    let mut ed = ed_with(&[0, 1]);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| weld_score(s, sel, seed, &ctx("laser")));
    assert_eq!(keys(&m), ["weld.done", "weld.scores"]);
    let scores: Vec<&Value> = p.shapes().iter().filter(|s| s["isScore"] == true).collect();
    assert!(!scores.is_empty());
    assert!(scores.iter().all(|s| s["laserLayerId"] == "mark" && s["millingDepth"] == -0.3));
    assert_eq!(var(&m[1], "n"), scores.len().to_string());
    assert_eq!(sel.len(), p.shapes().len());
}

#[test]
fn build_adds_groups_like_the_app() {
    let mut seed = 7;
    let adds = [
        json!({ "pts": [[0, 0], [10, 0], [10, 10]], "mode": "outside", "closed": true, "grouped": true, "isScore": false, "keep": { "toolId": "t1" } }),
        json!({ "pts": [[2, 2], [4, 2], [4, 4]], "mode": "inside", "closed": true, "grouped": true, "isScore": false, "keep": {} }),
        json!({ "pts": [[20, 0], [30, 0], [30, 10]], "mode": "outside", "closed": true, "grouped": true, "isScore": false, "keep": {} }),
        json!({ "pts": [[0, 0], [5, 5]], "mode": "on-line", "closed": false, "grouped": false, "isScore": true, "keep": {} }),
    ];
    let out = build_adds(&adds, &mut seed);
    // Loch in der Gruppe seines Umrisses, neuer Umriss = neue Gruppe, ungruppiert = ohne Gruppe
    assert_eq!(out[0]["groupId"], out[1]["groupId"]);
    assert_ne!(out[0]["groupId"], out[2]["groupId"]);
    assert!(out[0]["groupId"].as_str().unwrap().starts_with("grp-") && out[0]["groupId"].as_str().unwrap().len() == 12);
    assert!(out[3].get("groupId").is_none());
    assert_eq!(out[3]["isScore"], true);
    assert_eq!(out[0]["toolId"], "t1");
    // Felder wie createPolyline: Reihenfolge und Werte
    let k: Vec<&String> = out[1].as_object().unwrap().keys().collect();
    assert_eq!(k, ["id", "type", "points", "closed", "x", "y", "w", "h", "rotation", "millingMode", "millingDepth", "groupId"]);
    assert_eq!((out[1]["x"].as_f64(), out[1]["w"].as_f64(), out[1]["millingMode"].as_str()), (Some(2.0), Some(2.0), Some("inside")));
}

// ------------------------------------------------------------------ verbinden, auflösen

#[test]
fn join_lines_into_one_polyline_at_the_place_of_the_first() {
    // zwei Linien ergeben einen Zug, drei Linien ein geschlossenes Dreieck; die Kreis bleibt
    let shapes = [
        circle("c", 500.0, 500.0, 5.0),
        line("a", [0.0, 0.0], [10.0, 0.0]),
        line("b", [10.0, 0.0], [10.0, 10.0]),
        line("t1", [100.0, 0.0], [120.0, 0.0]),
        line("t2", [120.0, 0.0], [110.0, 20.0]),
        line("t3", [110.0, 20.0], [100.0, 0.0]),
    ];
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[1, 2, 3, 4, 5]);
    let (m, sel) = run(&mut p, &mut ed, join_lines);
    assert_eq!(m, vec![Msg::nums("join.done", &[("n", 5.0), ("m", 2.0), ("c", 1.0)])]);
    let s = p.shapes();
    assert_eq!(s.len(), 3);
    assert_eq!(s[0]["id"], "c");
    assert_eq!(pts_of(&s[1]), [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]]);
    assert_eq!((s[1]["closed"].as_bool(), s[1]["millingMode"].as_str()), (Some(false), Some("on-line")));
    assert_eq!(pts_of(&s[2]), [[100.0, 0.0], [120.0, 0.0], [110.0, 20.0]]);
    assert_eq!(s[2]["closed"], true);
    assert_eq!(sel, [1, 2].into_iter().collect());
    // nichts trifft sich
    let mut p = proj(&[line("a", [0.0, 0.0], [10.0, 0.0]), line("b", [50.0, 0.0], [60.0, 0.0])]);
    let mut ed = ed_with(&[0, 1]);
    assert_eq!(keys(&run(&mut p, &mut ed, join_lines).0), ["join.none"]);
    let mut ed = ed_with(&[0]);
    assert_eq!(keys(&run(&mut p, &mut ed, join_lines).0), ["join.select"]);
}

#[test]
fn explode_into_segments_in_place_and_ungroup() {
    let mut sq = poly("sq", &[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], true);
    sq["groupId"] = "g".into();
    sq["tabMode"] = "manual".into();
    let shapes = [circle("c", 50.0, 50.0, 5.0), sq, circle("d", 80.0, 50.0, 5.0)];
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[1]);
    let (m, sel) = run(&mut p, &mut ed, explode);
    assert_eq!(m, vec![Msg::nums("explode.done", &[("n", 4.0), ("g", 1.0)])]);
    let s = p.shapes();
    assert_eq!(s.len(), 6);
    assert_eq!((s[0]["id"].as_str(), s[5]["id"].as_str()), (Some("c"), Some("d")));
    let segs: Vec<Vec<[f64; 2]>> = s[1..5].iter().map(pts_of).collect();
    assert_eq!(segs, [vec![[0.0, 0.0], [10.0, 0.0]], vec![[10.0, 0.0], [10.0, 10.0]], vec![[10.0, 10.0], [0.0, 10.0]], vec![[0.0, 10.0], [0.0, 0.0]]]);
    for q in &s[1..5] {
        assert_eq!((q["closed"].as_bool(), q["millingMode"].as_str(), q["tabMode"].as_str()), (Some(false), Some("on-line"), Some("auto")));
        assert!(q.get("groupId").is_none());
    }
    assert_eq!(sel, (1..5).collect());
    // nur Kreise: nichts zu tun
    let mut p = proj(&[circle("c", 0.0, 0.0, 5.0)]);
    let mut ed = ed_with(&[0]);
    assert_eq!(keys(&run(&mut p, &mut ed, explode).0), ["explode.none"]);
}

// ------------------------------------------------------------------ vereinfachen, doppelte Linien

#[test]
fn simplify_drops_points_on_a_straight_line() {
    let mut s = poly("p", &[[0.0, 0.0], [5.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], true);
    s["bez"] = json!([{ "x": 0, "y": 0 }]);
    let mut p = proj(&[s, circle("c", 0.0, 0.0, 3.0)]);
    let mut ed = ed_with(&[0, 1]);
    assert_eq!(simplify_count(p.shapes(), &ed.sel, 0.05), (5, 4));
    let (m, sel) = run(&mut p, &mut ed, |s, sel, _| simplify(s, sel, 0.05));
    assert_eq!(m, vec![Msg::nums("simplify.done", &[("before", 5.0), ("after", 4.0)])]);
    assert_eq!(pts_of(&p.shapes()[0]).len(), 4);
    assert!(p.shapes()[0].get("bez").is_none());
    assert_eq!(sel, [0, 1].into_iter().collect());
    let mut ed = ed_with(&[1]);
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, _| simplify(s, sel, 0.05)).0), ["simplify.select"]);
}

#[test]
fn dedupe_removes_copies_and_shortens_overlaps() {
    // b liegt genau auf a; c überdeckt a zur Hälfte und ragt darüber hinaus
    let shapes = [line("a", [0.0, 0.0], [40.0, 0.0]), line("b", [0.0, 0.0], [40.0, 0.0]), line("c", [20.0, 0.0], [60.0, 0.0])];
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[]);
    assert_eq!(dedupe_count(p.shapes(), &ed.sel, 0.01), Ok((1, 1)));
    let (m, _) = run(&mut p, &mut ed, |s, sel, seed| dedupe(s, sel, seed, 0.01));
    assert_eq!(m, vec![Msg::nums("dedupe.done", &[("n", 1.0), ("m", 1.0)])]);
    let s = p.shapes();
    assert_eq!(s.len(), 2);
    assert_eq!(s[0]["id"], "a");
    assert_eq!(pts_of(&s[1]), [[40.0, 0.0], [60.0, 0.0]]);
    assert_eq!(s[1]["millingMode"], "on-line");
    // nichts doppelt
    let mut p = proj(&[line("a", [0.0, 0.0], [40.0, 0.0]), line("d", [0.0, 10.0], [40.0, 10.0])]);
    let mut ed = ed_with(&[0, 1]);
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, seed| dedupe(s, sel, seed, 0.01)).0), ["dedupe.none"]);
    let mut ed = ed_with(&[0]);
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, seed| dedupe(s, sel, seed, 0.01)).0), ["dedupe.needTwo"]);
}

/// Zahl wie in JavaScript gerechnet: gleich bis auf die letzte Stelle von Sinus/Kosinus (jsmath.rs gegen Math.sin/cos
/// im Browser, wie in polyoffset.rs beschrieben) – höchstens 2 Schritte der letzten Binärstelle
fn same_js(a: f64, b: f64) -> bool {
    a == b || (a.signum() == b.signum() && (a.to_bits() as i64 - b.to_bits() as i64).abs() <= 2)
}

/// piecesFromSpans (trim.ts): Kreis und Bogen werden echte Bögen. Zahlen aus der Rechnung in JavaScript (Math.cos/sin)
/// mit derselben Konturlänge – Punkt für Punkt gleich (bis auf die letzte Stelle der Winkelfunktionen)
#[test]
fn pieces_from_spans_like_trim_ts() {
    let mut seed = 3;
    let c = json!({ "id": "c", "type": "circle", "x": 100, "y": 50, "w": 20, "h": 20, "millingMode": "outside", "laserLayerId": "L", "groupId": "g" });
    let p = first_path(&c).unwrap();
    let path = trim::normalize_path(&trim::Path { pts: tpts(&p.pts), closed: p.closed }, TRIM_EPS);
    assert_eq!(trim::path_length(&path), 125.62270470007593);
    let spans = [trim::Span { from: 10.0, to: 40.0 }, trim::Span { from: 100.0, to: 140.0 }, trim::Span { from: 50.0, to: 50.01 }];
    let out = pieces_from_spans(&c, &path, &spans, &mut seed);
    assert_eq!(out.len(), 2, "pieces up to TRIM_EPS are dropped");
    let want = [
        [117.55008622811314, 59.59137494761794, -25.884892448901, 8.58913674105343, 106.29870335009363, 68.98226372452767],
        [105.70453404966122, 30.83079836622673, 9.343451374413817, 32.34334808342325, 119.21431256741495, 44.44930701968846],
    ];
    for (s, w) in out.iter().zip(want) {
        let got = ["x", "y", "w", "h", "midX", "midY"].map(|k| s[k].as_f64().unwrap());
        assert!(got.iter().zip(w).all(|(a, b)| same_js(*a, b)), "{got:?} vs {w:?}");
        assert_eq!((s["type"].as_str(), s["millingMode"].as_str(), s["laserLayerId"].as_str(), s["groupId"].as_str()), (Some("arc"), Some("on-line"), Some("L"), Some("g")));
    }
    let k: Vec<&String> = out[0].as_object().unwrap().keys().collect();
    assert_eq!(k, ["id", "type", "x", "y", "w", "h", "midX", "midY", "rotation", "millingMode", "millingDepth", "laserLayerId", "groupId"]);
    // Bogen: offen, also bleibt seine Bahn-Art
    let a = json!({ "id": "a", "type": "arc", "x": 0, "y": 0, "w": 20, "h": 0, "midX": 10, "midY": 10, "millingMode": "inside" });
    let ap = first_path(&a).unwrap();
    let apath = trim::normalize_path(&trim::Path { pts: tpts(&ap.pts), closed: ap.closed }, TRIM_EPS);
    assert_eq!(trim::path_length(&apath), 31.395259764656686);
    let out = pieces_from_spans(&a, &apath, &[trim::Span { from: 5.0, to: 20.0 }], &mut seed);
    let got = ["x", "y", "w", "h", "midX", "midY"].map(|k| out[0][k].as_f64().unwrap());
    let w = [1.2257528299747484, 4.797143587522042, 12.947683313544655, 4.290344005645055, 6.854586124673246, 9.492437598051511];
    assert!(got.iter().zip(w).all(|(a, b)| same_js(*a, b)), "{got:?} vs {w:?}");
    assert_eq!(out[0]["millingMode"], "inside");
    // Linienzug: das Stück als offene Polylinie
    let l = poly("p", &[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], false);
    let lp = trim::Path { pts: tpts(&first_path(&l).unwrap().pts), closed: false };
    let out = pieces_from_spans(&l, &lp, &[trim::Span { from: 5.0, to: 15.0 }], &mut seed);
    assert_eq!(pts_of(&out[0]), [[5.0, 0.0], [10.0, 0.0], [10.0, 5.0]]);
}

// ------------------------------------------------------------------ Richtung, Startpunkt

#[test]
fn reverse_direction_per_machine_rule() {
    let mut inside = rect("i", 0.0, 0.0, 10.0, 10.0);
    inside["millingMode"] = "inside".into();
    let mut climb = rect("k", 0.0, 0.0, 10.0, 10.0);
    climb["millDir"] = "climb".into();
    let shapes = [rect("r", 0.0, 0.0, 10.0, 10.0), line("l", [0.0, 0.0], [5.0, 0.0]), inside, climb, json!({ "id": "img", "type": "image", "x": 0, "y": 0, "w": 5, "h": 5 })];
    let dirs = |p: &Project| p.shapes().iter().map(|s| s["cutDir"].as_str().unwrap_or("-").to_string()).collect::<Vec<_>>();
    // Laser: gezeichnet gegen den Uhrzeigersinn → im Uhrzeigersinn; Linie rückwärts
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0, 1, 2, 3, 4]);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, _| reverse_dir(s, sel, &ctx("laser")));
    assert_eq!(m, vec![Msg::nums("cut.reversed", &[("n", 4.0)])]);
    assert_eq!(dirs(&p), ["cw", "reverse", "cw", "cw", "-"]);
    assert_eq!(sel.len(), 5);
    // Fräse: außen ohne Vorgabe = ccw → cw; innen = cw → ccw; Gleichlauf außen = cw → ccw
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0, 2, 3]);
    run(&mut p, &mut ed, |s, sel, _| reverse_dir(s, sel, &ctx("mill")));
    assert_eq!(dirs(&p), ["cw", "-", "ccw", "ccw", "-"]);
    // Plasma: innen gegen den Uhrzeigersinn
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0, 2]);
    run(&mut p, &mut ed, |s, sel, _| reverse_dir(s, sel, &ctx("plasma")));
    assert_eq!(dirs(&p), ["ccw", "-", "cw", "-", "-"]);
    // zweimal = wieder wie vorher (von Hand gesetzt)
    let mut ed = ed_with(&[0, 2]);
    run(&mut p, &mut ed, |s, sel, _| reverse_dir(s, sel, &ctx("plasma")));
    assert_eq!(dirs(&p), ["cw", "-", "ccw", "-", "-"]);
    let mut ed = ed_with(&[4]);
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, _| reverse_dir(s, sel, &ctx("laser"))).0), ["cut.select"]);
}

#[test]
fn cut_start_click_and_apply() {
    let sq = poly("sq", &[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], true);
    let shapes = vec![sq, line("l", [50.0, 0.0], [70.0, 0.0])];
    assert_eq!(fraction_at(&[Pt { x: 0.0, y: 0.0 }, Pt { x: 10.0, y: 0.0 }, Pt { x: 10.0, y: 10.0 }, Pt { x: 0.0, y: 10.0 }], true, Pt { x: 5.0, y: -1.0 }), 0.125);
    let list = [0, 1];
    match cut_click(&shapes, &list, Pt { x: 10.5, y: 5.0 }, 2.0) {
        Some((0, CutPick::Start(f))) => assert_eq!(f, 0.375),
        _ => panic!("start on the square"),
    }
    assert_eq!(start_point(&shapes[0], 0.375), Some(Pt { x: 10.0, y: 5.0 }));
    match cut_click(&shapes, &list, Pt { x: 68.0, y: 1.0 }, 2.0) {
        Some((1, CutPick::Dir(d))) => assert_eq!(d, "reverse"),
        _ => panic!("nearer end of the line"),
    }
    assert!(cut_click(&shapes, &list, Pt { x: 30.0, y: 30.0 }, 2.0).is_none());
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0, 1]);
    let set = vec![(json!("sq"), Some("cw".to_string()), Some(0.375)), (json!("l"), None, None)];
    let (m, _) = run(&mut p, &mut ed, |s, _, _| apply_cut(s, &set));
    assert_eq!(m, vec![Msg::nums("cut.done", &[("n", 2.0)])]);
    assert_eq!((p.shapes()[0]["cutDir"].as_str(), p.shapes()[0]["cutStart"].as_f64()), (Some("cw"), Some(0.375)));
    assert!(p.shapes()[1].get("cutDir").is_none());
}

// ------------------------------------------------------------------ verteilen, Ähnliches auswählen

#[test]
fn distribute_with_equal_gaps_and_groups_as_one_part() {
    let mut g1 = rect("g1", 30.0, 0.0, 10.0, 10.0);
    g1["groupId"] = "G".into();
    let mut g2 = rect("g2", 30.0, 20.0, 10.0, 10.0);
    g2["groupId"] = "G".into();
    let shapes = [rect("a", 0.0, 0.0, 10.0, 10.0), g1, g2, rect("c", 100.0, 0.0, 10.0, 10.0)];
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0, 1, 2, 3]);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, _| distribute(s, sel, true));
    // drei Teile je 10 breit auf 0..110: Lücke 40 Welt-Pixel = 20 mm
    assert_eq!(m, vec![Msg::nums("dist.done", &[("n", 3.0)]).var("gap", "20.00".into())]);
    let xs: Vec<f64> = p.shapes().iter().map(|s| s["x"].as_f64().unwrap()).collect();
    assert_eq!(xs, [0.0, 50.0, 50.0, 100.0]);
    assert_eq!(sel.len(), 4);
    let mut ed = ed_with(&[0, 3]);
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, _| distribute(s, sel, true)).0), ["dist.needThree"]);
}

#[test]
fn select_open_same_layer_same_size() {
    let mut a = rect("a", 0.0, 0.0, 20.0, 10.0);
    a["laserLayerId"] = "mark".into();
    let mut b = rect("b", 50.0, 0.0, 10.0, 20.0); // gedreht gleich groß
    b["laserLayerId"] = "cut".into();
    let c = rect("c", 100.0, 0.0, 30.0, 10.0); // ohne Ebene = erste Ebene "cut"
    let shapes = vec![a, b, c, line("l", [0.0, 50.0], [10.0, 50.0]), poly("o", &[[0.0, 0.0], [1.0, 1.0], [2.0, 0.0]], false)];
    let mut sel: Sel = Sel::new();
    assert_eq!(select_open(&shapes, &mut sel), vec![Msg::nums("selsim.open", &[("n", 2.0)])]);
    assert_eq!(sel, [3, 4].into_iter().collect());
    let mut sel: Sel = [1].into_iter().collect();
    assert_eq!(select_same_layer(&shapes, &mut sel, &ctx("laser")), vec![Msg::nums("selsim.layer", &[("n", 4.0)])]);
    assert_eq!(sel, [1, 2, 3, 4].into_iter().collect());
    let mut sel: Sel = [0].into_iter().collect();
    select_same_layer(&shapes, &mut sel, &ctx("mill"));
    assert_eq!(sel, [0, 1, 2].into_iter().collect(), "mill: tool|outside|-2");
    let mut sel: Sel = [0].into_iter().collect();
    assert_eq!(select_same_size(&shapes, &mut sel), vec![Msg::nums("selsim.size", &[("n", 2.0)])]);
    assert_eq!(sel, [0, 1].into_iter().collect());
    let mut sel = Sel::new();
    assert_eq!(keys(&select_same_size(&shapes, &mut sel)), ["selsim.needOne"]);
}

// ------------------------------------------------------------------ Versatz, Ecken, Dogbones, Materialstärke

#[test]
fn offset_closed_shapes_and_holes_the_other_way() {
    let mut hole = rect("h", 4.0, 4.0, 12.0, 12.0);
    hole["millingMode"] = "inside".into();
    let mut p = proj(&[rect("r", 0.0, 0.0, 20.0, 20.0), hole.clone()]);
    let mut ed = ed_with(&[0, 1]);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| offset_closed(s, sel, seed, 1.0, "out", false));
    assert_eq!(m, vec![Msg::nums("offset.created", &[("n", 2.0)])]);
    let s = p.shapes();
    assert_eq!(s.len(), 4);
    let (outer, inner) = (&s[2], &s[3]);
    // nach außen: das Teil 1 mm größer, das Loch 1 mm kleiner
    let bo = bounds(outer);
    assert!(close(bo[0], -MM) && close(bo[1], -MM) && close(bo[2], 20.0 + MM) && close(bo[3], 20.0 + MM), "{bo:?}");
    let bi = bounds(inner);
    assert!(close(bi[0], 4.0 + MM) && close(bi[2], 16.0 - MM), "{bi:?}");
    assert_eq!((outer["millingMode"].as_str(), inner["millingMode"].as_str()), (Some("outside"), Some("inside")));
    assert_eq!(outer["groupId"], inner["groupId"]);
    assert!(outer["groupId"].as_str().unwrap().starts_with("offs-"));
    assert_eq!(sel, [2, 3].into_iter().collect());
    // beide Richtungen, Original löschen
    let mut p = proj(&[rect("r", 0.0, 0.0, 20.0, 20.0)]);
    let mut ed = ed_with(&[0]);
    let (m, _) = run(&mut p, &mut ed, |s, sel, seed| offset_closed(s, sel, seed, 1.0, "both", true));
    assert_eq!(m, vec![Msg::nums("offset.created", &[("n", 2.0)])]);
    assert_eq!(p.shapes().len(), 2);
    assert!(p.shapes().iter().all(|s| s["id"] != "r"));
    // zu groß nach innen: nichts
    let mut p = proj(&[rect("r", 0.0, 0.0, 4.0, 4.0)]);
    let mut ed = ed_with(&[0]);
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, seed| offset_closed(s, sel, seed, 5.0, "in", false)).0), ["offset.none"]);
}

#[test]
fn offset_open_lines_both_sides_or_the_clicked_side() {
    let shapes = [line("l", [0.0, 0.0], [40.0, 0.0])];
    let ids = [json!("l")];
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0]);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| offset_open(s, sel, seed, &ids, 1.0, None, false, false));
    assert_eq!(m, vec![Msg::nums("offset.created", &[("n", 2.0)])]);
    let ys: Vec<f64> = p.shapes()[1..].iter().map(|s| pts_of(s)[0][1]).collect();
    assert_eq!(ys, [MM, -MM]);
    assert_eq!(sel, [1, 2].into_iter().collect());
    // geklickte Seite (unterhalb), Original weg
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0]);
    let (_, sel) = run(&mut p, &mut ed, |s, sel, seed| offset_open(s, sel, seed, &ids, 1.0, Some(Pt { x: 20.0, y: -5.0 }), true, false));
    assert_eq!(p.shapes().len(), 1);
    assert_eq!(pts_of(&p.shapes()[0]), [[0.0, -MM], [40.0, -MM]]);
    assert_eq!(p.shapes()[0]["millingMode"], "on-line");
    assert_eq!(sel, [0].into_iter().collect());
    assert_eq!(offset_open_preview(&shapes, &ids, 1.0, Pt { x: 20.0, y: 5.0 }), vec![vec![Pt { x: 0.0, y: MM }, Pt { x: 40.0, y: MM }]]);
}

#[test]
fn fillet_rounds_every_corner() {
    let mut p = proj(&[rect("r", 0.0, 0.0, 40.0, 20.0), line("l", [0.0, 0.0], [5.0, 5.0])]);
    let mut ed = ed_with(&[0, 1]);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, _| fillet(s, sel, 2.0, false));
    assert_eq!(m, vec![Msg::nums("ops.filletDone", &[("n", 4.0), ("r", 2.0)])]);
    let r = &p.shapes()[0];
    assert_eq!((r["type"].as_str(), r["closed"].as_bool()), (Some("polyline"), Some(true)));
    assert!(pts_of(r).len() > 12);
    assert_eq!(bounds(r), [0.0, 0.0, 40.0, 20.0]);
    assert!(!pts_of(r).contains(&[0.0, 0.0]), "the corner is cut off");
    assert_eq!(sel.len(), 2);
    // Fase: zwei Punkte je Ecke
    let mut p = proj(&[rect("r", 0.0, 0.0, 40.0, 20.0)]);
    let mut ed = ed_with(&[0]);
    run(&mut p, &mut ed, |s, sel, _| fillet(s, sel, 2.0, true));
    assert_eq!(pts_of(&p.shapes()[0]), [[0.0, 4.0], [4.0, 0.0], [36.0, 0.0], [40.0, 4.0], [40.0, 16.0], [36.0, 20.0], [4.0, 20.0], [0.0, 16.0]]);
    let mut ed = ed_with(&[]);
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, _| fillet(s, sel, 2.0, true)).0), ["ops.filletSelect"]);
}

#[test]
fn dogbones_in_a_pocket_and_thickness_of_a_slot() {
    let mut pocket = rect("r", 0.0, 0.0, 40.0, 20.0);
    pocket["millingMode"] = "inside".into();
    let mut p = proj(&[pocket]);
    let mut ed = ed_with(&[0]);
    let o = BoneOpts { kind: "dogbone".into(), tside: "long".into(), radius: 1.5, extra: 0.05, max_angle: 100.0, min_edge: 0.5 };
    let src = fix_source(p.shapes(), &ed.sel).unwrap();
    assert_eq!(dogbone_count(p.shapes(), &src, &o), (4, 0));
    let (m, sel) = run(&mut p, &mut ed, |s, sel, _| dogbone(s, sel, &o));
    assert_eq!(m, vec![Msg::nums("bone.done", &[("n", 4.0), ("r", 1.55)])]);
    assert_eq!(p.shapes()[0]["id"], "r");
    assert!(pts_of(&p.shapes()[0]).len() > 4);
    assert_eq!(sel, [0].into_iter().collect());
    // nur Linien: keine geschlossene Kontur
    let mut p = proj(&[line("l", [0.0, 0.0], [5.0, 0.0])]);
    let mut ed = ed_with(&[]);
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, _| dogbone(s, sel, &o)).0), ["bone.none"]);

    // Platte 40 × 20 mm mit einem Schlitz 3 mm breit, 10 mm tief: auf 3,6 mm
    let k = MM;
    let plate = poly(
        "pl",
        &[[0.0, 0.0], [40.0 * k, 0.0], [40.0 * k, 20.0 * k], [21.5 * k, 20.0 * k], [21.5 * k, 10.0 * k], [18.5 * k, 10.0 * k], [18.5 * k, 20.0 * k], [0.0, 20.0 * k]],
        true,
    );
    let mut p = proj(&[plate]);
    let mut ed = ed_with(&[0]);
    let src = fix_source(p.shapes(), &ed.sel).unwrap();
    assert_eq!(guess_thickness(p.shapes(), &src), Some(3.0));
    let o = ThickOpts { from: 3.0, to: 3.6, tol: 0.25, slots: true, tabs: true, holes: true, scale: 100.0, kerf: 0.0 };
    assert_eq!(thickness_count(p.shapes(), &src, &o), Some(([1, 0, 0, 0], false)));
    let (m, _) = run(&mut p, &mut ed, |s, sel, _| thickness(s, sel, &o));
    assert_eq!(m, vec![Msg::nums("thick.done", &[("s", 1.0), ("t", 0.0), ("h", 0.0), ("v", 3.6)])]);
    let xs: Vec<f64> = pts_of(&p.shapes()[0]).iter().filter(|q| close(q[1], 10.0 * k)).map(|q| q[0]).collect();
    assert_eq!(xs.len(), 2);
    assert!(close((xs[0] - xs[1]).abs(), 3.6 * k), "{xs:?}");
    // nichts in dieser Breite
    let o2 = ThickOpts { from: 6.0, ..o };
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, _| thickness(s, sel, &o2)).0), ["thick.found0"]);
}

// ------------------------------------------------------------------ Kopien

#[test]
fn make_copies_new_ids_groups_runs_and_links() {
    let mut seed = 11;
    let src = [
        json!({ "id": "a", "type": "rect", "groupId": "G", "gen": { "id": "run1" }, "ngOut": true, "linkFrame": {}, "x": 0, "y": 0, "w": 1, "h": 1 }),
        json!({ "id": "b", "type": "rect", "groupId": "G", "gen": { "id": "run1" }, "islandFor": "a", "x": 0, "y": 0, "w": 1, "h": 1 }),
    ];
    let out = make_copies(&src, &mut seed);
    assert_ne!(out[0]["id"], "a");
    assert_eq!(out[0]["groupId"], out[1]["groupId"]);
    assert!(out[0]["groupId"].as_str().unwrap().starts_with("grp-"));
    assert_eq!(out[0]["gen"]["id"], out[1]["gen"]["id"]);
    assert_ne!(out[0]["gen"]["id"], "run1");
    assert_eq!(out[1]["islandFor"], out[0]["id"]);
    assert!(out[0].get("ngOut").is_none() && out[0].get("linkFrame").is_none());
}

#[test]
fn array_grid_and_circle() {
    let mut p = proj(&[rect("a", 0.0, 0.0, 10.0, 10.0)]);
    let mut ed = ed_with(&[0]);
    let mut o = EdOpts::array();
    o.cols = 3.0;
    o.rows = 1.0;
    o.gap_x = 5.0;
    assert_eq!(array_places(p.shapes(), &ed.sel, &o).len(), 2);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| array(s, sel, seed, &o));
    assert_eq!(m, vec![Msg::nums("array.done", &[("n", 2.0)])]);
    let xs: Vec<f64> = p.shapes().iter().map(|s| s["x"].as_f64().unwrap()).collect();
    assert_eq!(xs, [0.0, 20.0, 40.0], "10 wide + 5 mm (10 px) gap");
    assert_eq!(sel, [0, 1, 2].into_iter().collect());
    // Kreis: 4 Stück um (0, 0) mm, gedreht
    let mut p = proj(&[rect("a", 20.0, -5.0, 10.0, 10.0)]);
    let mut ed = ed_with(&[0]);
    let mut o = EdOpts::array();
    o.kind = "polar".into();
    o.count = 4.0;
    o.cx = 0.0;
    o.cy = 0.0;
    let (m, _) = run(&mut p, &mut ed, |s, sel, seed| array(s, sel, seed, &o));
    assert_eq!(m, vec![Msg::nums("array.done", &[("n", 3.0)])]);
    let c: Vec<[f64; 2]> = p.shapes().iter().map(|s| {
        let b = bounds(s);
        [((b[0] + b[2]) / 2.0 * 1e6).round() / 1e6, ((b[1] + b[3]) / 2.0 * 1e6).round() / 1e6]
    }).collect();
    assert_eq!(c, [[25.0, 0.0], [0.0, 25.0], [-25.0, 0.0], [0.0, -25.0]]);
    let mut o = EdOpts::array();
    o.cols = 1.0;
    o.rows = 1.0;
    let mut ed = ed_with(&[0]);
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, seed| array(s, sel, seed, &o)).0), ["array.nothing"]);
}

/// Startwerte wie die App (load_array_options)
struct EdOpts;
impl EdOpts {
    fn array() -> ArrayOpts {
        ArrayOpts { kind: "grid".into(), cols: 3.0, rows: 2.0, spacing: "gap".into(), gap_x: 5.0, gap_y: 5.0, count: 6.0, total: 360.0, rotate: true, cx: 0.0, cy: 0.0 }
    }
}

#[test]
fn copies_on_a_path_and_pattern_fill() {
    // Strecke 0..100 waagerecht, Teil = Kreis bei (0, 50); drei Kopien bei 0, 50, 100
    let shapes = [line("path", [0.0, 0.0], [100.0, 0.0]), circle("c", 0.0, 50.0, 4.0)];
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0, 1]);
    assert_eq!(path_and_parts(p.shapes(), &ed.sel), Some((0, vec![1])));
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| copies_on_path(s, sel, seed, 3.0, true, true));
    assert_eq!(m, vec![Msg::nums("pathcopy.done", &[("n", 3.0)])]);
    let s = p.shapes();
    assert_eq!(s.len(), 4);
    assert_eq!(s[0]["id"], "path");
    let xy: Vec<[f64; 2]> = s[1..].iter().map(|c| [c["x"].as_f64().unwrap(), c["y"].as_f64().unwrap()]).collect();
    assert_eq!(xy, [[0.0, 0.0], [50.0, 0.0], [100.0, 0.0]]);
    assert_eq!(sel, [1, 2, 3].into_iter().collect());
    assert_eq!(path_length_mm(&s[0]), 50.0);
    // Muster: kleine Kreise in einem großen Rechteck
    let mut p = proj(&[rect("area", 0.0, 0.0, 100.0, 100.0), circle("m", 10.0, 10.0, 4.0)]);
    let mut ed = ed_with(&[0, 1]);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| pattern(s, sel, seed, 3.0, 3.0, false, false));
    assert_eq!(keys(&m), ["pat.done"]);
    let added = p.shapes().len() - 2;
    assert!(added > 4, "{added}");
    assert_eq!(var(&m[0], "n"), added.to_string(), "each copy its own group");
    assert!(p.shapes()[2]["groupId"].as_str().unwrap().starts_with("pat-"));
    assert_eq!(sel, (2..p.shapes().len()).collect());
    let mut ed = ed_with(&[0]);
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, seed| pattern(s, sel, seed, 3.0, 3.0, false, false)).0), ["pat.select"]);
}

// ------------------------------------------------------------------ Perforieren, Scheren, Skalieren, Strecken

#[test]
fn perforate_a_line() {
    let mut l = line("l", [0.0, 0.0], [22.0 * MM, 0.0]);
    l["laserLayerId"] = "cut".into();
    let mut p = proj(&[l]);
    let mut ed = ed_with(&[0]);
    // offen: 5 mm schneiden, 1 mm Steg → 0–5, 6–11, 12–17, 18–22
    assert_eq!(perforate_count(p.shapes(), &ed.sel, 5.0, 1.0), 4);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| perforate(s, sel, seed, 5.0, 1.0));
    assert_eq!(m, vec![Msg::nums("perf.done", &[("n", 4.0)])]);
    let s = p.shapes();
    assert_eq!(pts_of(&s[0]), [[0.0, 0.0], [10.0, 0.0]]);
    assert!(s.iter().all(|q| q["laserLayerId"] == "cut" && q["groupId"] == s[0]["groupId"] && q["millingMode"] == "on-line"));
    assert_eq!(sel, (0..4).collect());
}

/// Millionen Stücke werden abgelehnt, ohne sie erst anzulegen
#[test]
fn perforate_far_too_fine_is_refused_at_once() {
    let mut p = proj(&[line("l", [0.0, 0.0], [1e9 * MM, 0.0])]);
    let mut ed = ed_with(&[0]);
    let t0 = std::time::Instant::now();
    assert!(perforate_count(p.shapes(), &ed.sel, 0.1, 0.05) > MAX_PIECES);
    let (m, _) = run(&mut p, &mut ed, |s, sel, seed| perforate(s, sel, seed, 0.1, 0.05));
    assert_eq!(keys(&m), ["perf.tooMany"]);
    assert_eq!(p.shapes().len(), 1);
    assert!(t0.elapsed().as_secs() < 2);
}

#[test]
fn shear_scale_stretch() {
    let mut p = proj(&[rect("r", 0.0, 0.0, 20.0, 20.0)]);
    let mut ed = ed_with(&[0]);
    let (m, _) = run(&mut p, &mut ed, |s, sel, _| shear(s, sel, 45.0, 0.0));
    assert_eq!(m, vec![Msg::nums("shear.done", &[("n", 1.0)])]);
    let b = bounds(&p.shapes()[0]);
    assert!(close(b[0], -10.0) && close(b[2], 30.0), "{b:?}");
    // Skalieren um (0, 0)
    let mut p = proj(&[rect("r", 10.0, 10.0, 20.0, 20.0)]);
    let mut ed = ed_with(&[0]);
    let (m, _) = run(&mut p, &mut ed, |s, sel, _| scale(s, sel, Pt { x: 0.0, y: 0.0 }, 2.0));
    assert_eq!(m, vec![Msg::nums("cl.scaled", &[("f", 2.0)])]);
    assert_eq!(bounds(&p.shapes()[0]), [20.0, 20.0, 60.0, 60.0]);
    let mut ed = ed_with(&[]);
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, _| scale(s, sel, Pt { x: 0.0, y: 0.0 }, 2.0)).0), ["cl.selectFirst"]);
    // Strecken: Fenster um die rechte Kante; Rechteck wird länger, Linie mit einem Ende im Fenster auch, der Kreis rückt
    let shapes = [rect("r", 0.0, 0.0, 20.0, 10.0), line("l", [0.0, 30.0], [20.0, 30.0]), circle("c", 20.0, 50.0, 2.0), circle("far", 100.0, 100.0, 2.0)];
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[]);
    let (m, _) = run(&mut p, &mut ed, |s, _, _| stretch(s, Pt { x: 15.0, y: -5.0 }, Pt { x: 25.0, y: 60.0 }, 10.0, 0.0));
    assert_eq!(m, vec![Msg::nums("cl.stretched", &[("n", 3.0)])]);
    let s = p.shapes();
    assert_eq!(bounds(&s[0]), [0.0, 0.0, 30.0, 10.0]);
    assert_eq!(s[0]["type"], "polyline");
    assert_eq!((s[1]["x"].as_f64(), s[1]["w"].as_f64()), (Some(0.0), Some(30.0)));
    assert_eq!(s[2]["x"], 30.0);
    assert_eq!(s[3]["x"], 100.0);
}

// ------------------------------------------------------------------ Teile, mittig

#[test]
fn split_parts_and_center_fix() {
    let mut hole = circle("h", 10.0, 10.0, 3.0);
    hole["millingMode"] = "inside".into();
    let mut p = proj(&[rect("a", 0.0, 0.0, 20.0, 20.0), hole, rect("b", 50.0, 0.0, 20.0, 20.0)]);
    let mut ed = ed_with(&[]);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| split_parts(s, sel, seed));
    assert_eq!(m, vec![Msg::nums("edit.splitParts", &[("n", 2.0)])]);
    let s = p.shapes();
    assert_eq!(s[0]["groupId"], s[1]["groupId"]);
    assert_ne!(s[0]["groupId"], s[2]["groupId"]);
    assert!(sel.is_empty());

    // Mittig: Kreis zur Mitte der großen Platte, Bedingungen wie center_on
    let mut p = proj(&[rect("plate", 0.0, 0.0, 100.0, 60.0), circle("c", 10.0, 10.0, 5.0)]);
    let mut ed = ed_with(&[0, 1]);
    let (m, _) = run(&mut p, &mut ed, |s, sel, _| center_fix(s, sel));
    assert_eq!(m, vec![Msg::nums("dims.centered", &[("n", 1.0)])]);
    let c = &p.shapes()[1];
    assert_eq!((c["x"].as_f64(), c["y"].as_f64()), (Some(50.0), Some(30.0)));
    let cons = c["cons"].as_array().unwrap();
    assert_eq!(cons.len(), 2);
    assert_eq!(cons[0], json!({ "axis": "x", "ref": "plate", "rk": "c", "ok": "c", "value": 0, "pos": 0, "force": true, "center": true }));
    let mut ed = ed_with(&[0]);
    assert_eq!(keys(&run(&mut p, &mut ed, |s, sel, _| center_fix(s, sel)).0), ["dims.needTwo"]);
}

/// Copies point to their own island and partner; a constraint with a shape that was not copied stays with the original
#[test]
fn copies_have_their_own_islands_and_constraints() {
    let mut pocket = rect("p", 0.0, 0.0, 50.0, 50.0);
    pocket["islandFor"] = json!(["i", "gone"]);
    pocket["cons"] = json!([{ "ref": "i", "d": 3 }, { "ref": "other", "d": 4 }]);
    pocket["gcons"] = json!([{ "t": "dist", "ns": { "p": 1, "i": 2 } }, { "t": "dist", "ns": { "p": 1, "other": 2 } }]);
    let src = [pocket, rect("i", 10.0, 10.0, 5.0, 5.0)];
    let mut seed = 7;
    let c = make_copies(&src, &mut seed);
    let (p, i) = (c[0]["id"].as_str().unwrap(), c[1]["id"].as_str().unwrap());
    assert_eq!(c[0]["islandFor"], json!([i]));
    assert_eq!(c[0]["cons"], json!([{ "ref": i, "d": 3 }, { "ref": "other", "d": 4 }]));
    let g = c[0]["gcons"].as_array().unwrap();
    assert_eq!(g.len(), 1);
    assert!(g[0]["ns"].get(p).is_some() && g[0]["ns"].get(i).is_some(), "{g:?}");
    // alone it keeps the island of the original
    assert_eq!(make_copies(&src[..1], &mut seed)[0]["islandFor"], src[0]["islandFor"]);
}

/// No command picks shapes by itself that nobody sees: hidden or locked layers and the other side of a two-sided part
#[test]
fn selecting_takes_only_what_can_be_seen() {
    let on = |id: &str, k: &str, v: Value| {
        let mut s = line(id, [0.0, 0.0], [10.0, 0.0]);
        s[k] = v;
        s
    };
    let shapes = vec![line("a", [0.0, 0.0], [10.0, 0.0]), on("b", "side", json!("back")), on("c", "dlHidden", json!(true)), on("d", "dlLocked", json!(true)), line("e", [0.0, 5.0], [10.0, 5.0])];
    let mut sel = Sel::new();
    select_open(&shapes, &mut sel);
    assert_eq!(sel, [0, 4].into());
    sel = [0].into();
    select_same_layer(&shapes, &mut sel, &Ctx { machine: "mill", layers: vec![], cuts: vec![] });
    assert_eq!(sel, [0, 4].into());
    sel = [0].into();
    select_same_size(&shapes, &mut sel);
    assert_eq!(sel, [0, 4].into());
    let mut l = shapes.clone();
    stretch(&mut l, Pt { x: -1.0, y: -1.0 }, Pt { x: 11.0, y: 11.0 }, 3.0, 0.0);
    let moved: Vec<bool> = l.iter().zip(&shapes).map(|(a, b)| a != b).collect();
    assert_eq!(moved, [true, false, false, false, true]);
}
