//! Tests der Bearbeiten-Befehle Teil 2: Formen rein → erwartete Formen raus, genau ein Rückgängig-Schritt, Kennungen
//! eindeutig, Auswahl wie in der App. Wo die App eine gemeinsame Rechnung ruft (pathops, stencilbridge, layoutops,
//! shapeops, singleline), wird Punkt für Punkt gegen deren Antwort verglichen.
use super::*;
use crate::edit::Editor;
use crate::project::Project;

const MM: f64 = MM_TO_PX;

fn proj(shapes: &[Value]) -> Project {
    let text = json!({ "format": "cnc-craft-project", "version": 1, "bed": { "w": 300, "h": 200 }, "shapes": shapes }).to_string();
    Project::parse(&text).ok().unwrap()
}
/// Linienzug, Punkte in mm
fn poly(id: &str, pts: &[[f64; 2]], closed: bool) -> Value {
    let mut s = json!({ "id": id, "type": "polyline", "points": pts.iter().map(|q| json!({ "x": q[0] * MM, "y": q[1] * MM })).collect::<Vec<_>>(),
        "closed": closed, "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0, "millingMode": if closed { "outside" } else { "on-line" }, "millingDepth": -2.0 });
    shapes::update_polyline_bounds(&mut s);
    s
}
/// Quadrat in mm
fn square(id: &str, x: f64, y: f64, a: f64) -> Value {
    poly(id, &[[x, y], [x + a, y], [x + a, y + a], [x, y + a]], true)
}
fn rect(id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
    json!({ "id": id, "type": "rect", "x": x * MM, "y": y * MM, "w": w * MM, "h": h * MM, "millingMode": "outside", "millingDepth": -2.0 })
}
fn ctx() -> Ctx {
    Ctx { machine: "laser", layers: vec![json!({ "id": "cut", "mode": "line", "power": 90 }), json!({ "id": "mark", "mode": "line", "power": 15 })], cuts: vec![] }
}

/// Befehl als ein Schritt: höchstens ein neuer Rückgängig-Schritt, Kennungen eindeutig, Rückgängig/Wiederholen stimmen
fn run<T>(p: &mut Project, ed: &mut Editor, f: impl FnOnce(&mut Vec<Value>, &mut Sel, &mut u64) -> T) -> (T, Sel) {
    let before = p.shapes().to_vec();
    let steps = ed.pos;
    let mut out = None;
    ed.change(p, |s, sel, seed| out = Some(f(s, sel, seed)));
    let sel = ed.sel.clone();
    let out = out.unwrap();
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
    let mut ed = Editor::new(4242);
    ed.sel = sel.iter().copied().collect();
    ed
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
fn ids(shapes: &[Value]) -> Vec<&str> {
    shapes.iter().map(|s| s["id"].as_str().unwrap()).collect()
}

// ------------------------------------------------------------------ Vektoren schließen

/// drei Linien mit 0,05 mm Lücken um ein Dreieck, dazu eine Linie weit weg
fn triangle_lines() -> Vec<Value> {
    let mut a = poly("a", &[[0.0, 0.0], [40.0, 0.0]], false);
    a["toolId"] = json!("t3");
    a["millingDepth"] = json!(-1.5);
    vec![
        rect("r", 100.0, 100.0, 10.0, 10.0),
        a,
        poly("b", &[[40.05, 0.0], [20.0, 30.0]], false),
        poly("c", &[[20.0, 30.05], [0.0, 0.05]], false),
        poly("far", &[[200.0, 0.0], [250.0, 0.0]], false),
    ]
}

#[test]
fn heal_picks_open_single_paths_only() {
    let shapes = triangle_lines();
    assert!(!healable(&shapes[0]), "closed rect");
    assert!(healable(&shapes[1]));
    assert!(!healable(&json!({ "id": "i", "type": "image", "x": 0, "y": 0, "w": 10, "h": 10 })));
    assert!(!healable(&square("q", 0.0, 0.0, 5.0)));
    // ohne Auswahl: das ganze Bett, mit Auswahl nur sie
    assert_eq!(heal_scope(&shapes, &Sel::new()), (vec![1, 2, 3, 4], false));
    assert_eq!(heal_scope(&shapes, &[0, 2, 4].into_iter().collect()), (vec![2, 4], true));
}

#[test]
fn heal_closes_the_triangle_like_the_app() {
    let shapes = triangle_lines();
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[]);
    let (list, _) = heal_scope(p.shapes(), &ed.sel);
    let open: Vec<Value> = list.iter().map(|&i| p.shapes()[i]["id"].clone()).collect();
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| heal(s, sel, seed, &open, 0.1));
    assert_eq!(keys(&m), ["heal.done", "heal.left"]);
    assert_eq!((var(&m[0], "k"), var(&m[0], "n")), ("1", "3"));
    assert_eq!((var(&m[1], "n"), var(&m[1], "gaps")), ("1", "50.00 mm"));
    // an der Stelle der ersten weggefallenen Form, dahinter der Rest
    assert_eq!(p.shapes().len(), 3);
    let made = &p.shapes()[1];
    assert_eq!((p.shapes()[0]["id"].as_str(), p.shapes()[2]["id"].as_str()), (Some("r"), Some("far")));
    // Zwilling: dieselben Punkte wie joinChains der App (keepGaps, Lücke 0,1 mm)
    let items: Vec<Vec<trim::Pt>> = shapes[1..4].iter().map(|s| tpts(&first_path(s).unwrap().pts)).collect();
    let sum = pathops::join_chains(&items, 0.1 * MM, true);
    assert_eq!(sum["closed"].as_array().unwrap().len(), 1);
    let want: Vec<[f64; 2]> = sum["closed"][0]["pts"].as_array().unwrap().iter().map(|q| [q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap()]).collect();
    assert_eq!(pts_of(made), want);
    assert_eq!(want.len(), 6, "keepGaps: the tiny gaps stay as short pieces");
    // Einstellungen der ersten Form, geschlossen, neue Kennung; Bahn-Art der ersten Form bleibt (…extra wie in der App)
    assert_eq!((made["type"].as_str(), made["closed"].as_bool()), (Some("polyline"), Some(true)));
    assert_eq!((made["toolId"].as_str(), made["millingDepth"].as_f64()), (Some("t3"), Some(-1.5)));
    assert_eq!(made["millingMode"], "on-line");
    assert!(!["a", "b", "c"].contains(&made["id"].as_str().unwrap()));
    // offen Gebliebenes ist ausgewählt
    assert_eq!(sel, [2].into_iter().collect());
}

#[test]
fn heal_selects_the_new_contours_when_nothing_stays_open() {
    let shapes = triangle_lines();
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[1, 2, 3]);
    let open: Vec<Value> = ["a", "b", "c"].iter().map(|s| json!(s)).collect();
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| heal(s, sel, seed, &open, 0.1));
    assert_eq!(keys(&m), ["heal.done"]);
    assert_eq!(sel, [1].into_iter().collect());
    // zu kleine Lücke: nichts schließt, alles bleibt offen und ausgewählt
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[]);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| heal(s, sel, seed, &open, 0.01));
    assert_eq!(keys(&m), ["heal.done", "heal.left"]);
    assert_eq!((var(&m[0], "k"), var(&m[0], "n")), ("0", "0"));
    assert_eq!(var(&m[1], "n"), "3", "every line stays its own open chain");
    assert_eq!(p.shapes(), &shapes[..]);
    assert_eq!(sel.len(), 3);
}

#[test]
fn heal_lists_at_most_eight_gaps() {
    let shapes: Vec<Value> = (0..10).map(|i| poly(&format!("l{i}"), &[[0.0, i as f64 * 10.0], [5.0, i as f64 * 10.0]], false)).collect();
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[]);
    let open: Vec<Value> = shapes.iter().map(|s| s["id"].clone()).collect();
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| heal(s, sel, seed, &open, 1.0));
    assert_eq!(var(&m[1], "n"), "10");
    let gaps = var(&m[1], "gaps");
    assert!(gaps.ends_with(" …") && gaps.matches(", ").count() == 7, "{gaps}");
    assert!(gaps.starts_with("5.00 mm"), "{gaps}");
    assert_eq!(sel.len(), 10);
}

// ------------------------------------------------------------------ Schablonen-Stege

/// Blech 0..100, Ausschnitt 20..80, Mittelstück 40..60 (fällt heraus)
fn stencil_shapes() -> Vec<Value> {
    let mut hole = square("hole", 20.0, 20.0, 60.0);
    hole["millingMode"] = json!("inside");
    hole["laserLayerId"] = json!("cut");
    hole["groupId"] = json!("g1");
    vec![square("sheet", 0.0, 0.0, 100.0), hole, square("island", 40.0, 40.0, 20.0), json!({ "id": "img", "type": "image", "x": 0, "y": 0, "w": 9, "h": 9 })]
}

#[test]
fn stencil_finds_the_loose_piece_and_the_options() {
    let shapes = stencil_shapes();
    let src = stencil_source(&shapes, &Sel::new()).unwrap();
    assert_eq!(src.ids, vec![json!("sheet"), json!("hole"), json!("island")]);
    assert_eq!(src.loops[1][0], [20.0, 20.0]);
    assert!(stencil_outer_guess(&src.loops));
    assert_eq!(stencil_islands(&src.loops, true), vec![2]);
    // äußerste Kontur als Ausschnitt: dann fällt das Innere des Blechs (die 20..80-Kontur) heraus
    assert_eq!(stencil_islands(&src.loops, false), vec![1]);
    // weniger als zwei Konturen: Hinweis
    assert!(stencil_source(&shapes, &[0, 3].into_iter().collect()).is_none());
    // Felder wie read(): Breite ≥ 0,1, Stege 1 … 4 (gerundet wie Math.round), Richtung nur ohne „kürzester Weg“
    let b = StbOpts { width: 0.0, count: 2.5, auto: false, angle: 45.0, outer_is_part: false }.bridge();
    assert_eq!((b.width, b.count, b.angle, b.outer_is_part), (0.1, 3.0, Some(45.0), false));
    let b = StbOpts { count: 9.0, ..StbOpts::default() }.bridge();
    assert_eq!((b.width, b.count, b.angle), (2.0, 4.0, None));
    assert_eq!(StbOpts { count: -3.0, ..StbOpts::default() }.bridge().count, 1.0);
}

#[test]
fn stencil_bridges_replace_cutout_and_island() {
    let shapes = stencil_shapes();
    let src = stencil_source(&shapes, &Sel::new()).unwrap();
    let o = StbOpts::default();
    let res = stencil_calc(&src.loops, &o);
    // Zwilling: dieselbe Antwort wie stencil_check der App
    let want = stencilbridge::bridge_islands(&src.loops, &BridgeOptions { width: 2.0, count: 1.0, angle: None, outer_is_part: true });
    assert_eq!(res, want);
    let (info, warn) = stencil_info(&src.loops, &o, &res);
    assert_eq!((info.key.as_str(), var(&info, "n"), var(&info, "b"), warn), ("stb.info", "1", "1", false));
    let (rings, bridges, dots) = stencil_preview(&src.loops, &o, &res);
    assert_eq!(bridges.len(), 1);
    assert_eq!(dots, vec![Pt { x: 50.0 * MM, y: 50.0 * MM }]);
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[]);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| stencil_apply(s, sel, seed, &src.ids, &res));
    assert_eq!(keys(&m), ["stb.done"]);
    assert_eq!((var(&m[0], "n"), var(&m[0], "b")), ("1", "1"));
    // Ausschnitt und Mittelstück weg, Blech und Bild bleiben, die neuen Konturen hinten und ausgewählt
    assert_eq!(&ids(p.shapes())[..2], ["sheet", "img"]);
    let made = &p.shapes()[2..];
    assert_eq!(made.len(), rings.len());
    assert_eq!(sel, (2..p.shapes().len()).collect());
    let rings_want: Vec<Vec<[f64; 2]>> = res["cutouts"][0]["rings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_array().unwrap().iter().map(|q| [q[0].as_f64().unwrap() * MM, q[1].as_f64().unwrap() * MM]).collect())
        .collect();
    for (s, r) in made.iter().zip(&rings_want) {
        assert_eq!(&pts_of(s), r);
        // Schnittseite, Ebene und Gruppe des Ausschnitts bleiben
        assert_eq!((s["millingMode"].as_str(), s["laserLayerId"].as_str(), s["groupId"].as_str()), (Some("inside"), Some("cut"), Some("g1")));
        assert_eq!(s["closed"], true);
    }
}

#[test]
fn stencil_info_texts_and_nothing_to_do() {
    let loops = vec![vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], vec![[20.0, 0.0], [30.0, 0.0], [30.0, 10.0]]];
    let o = StbOpts::default();
    let res = stencil_calc(&loops, &o);
    assert_eq!(stencil_info(&loops, &o, &res).0.key, "stb.none");
    // ohne Ausschnitte ändert Übernehmen nichts (das Fenster bleibt offen)
    let shapes = stencil_shapes();
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[]);
    let (m, _) = run(&mut p, &mut ed, |s, sel, seed| stencil_apply(s, sel, seed, &[], &res));
    assert!(m.is_empty());
    // noch lose Stücke: Warnung
    let src = stencil_source(&shapes, &Sel::new()).unwrap();
    let (i, warn) = stencil_info(&src.loops, &o, &json!({ "loose": 2, "bridges": [] }));
    assert_eq!((i.key.as_str(), var(&i, "loose"), warn), ("stb.infoLoose", "2", true));
}

// ------------------------------------------------------------------ Text auf Pfad

fn arc_line() -> Value {
    poly("curve", &[[0.0, 0.0], [100.0, 0.0]], false)
}
fn sl_text(text: &str) -> Value {
    json!({ "text": text, "font": singleline::SINGLE_LINE_FONT, "heightMm": 10, "bold": false, "italic": false })
}

#[test]
fn text_on_path_needs_one_curve() {
    let circle = json!({ "id": "o", "type": "circle", "x": 50, "y": 50, "w": 20, "h": 20, "millingMode": "outside" });
    let shapes = vec![arc_line(), circle, square("q", 0.0, 50.0, 5.0)];
    assert_eq!(tp_from_selection(&shapes, &Sel::new()).unwrap_err().key, "topath.select");
    assert_eq!(tp_from_selection(&shapes, &[0, 1].into_iter().collect()).unwrap_err().key, "topath.select");
    let init = tp_from_selection(&shapes, &[0].into_iter().collect()).unwrap();
    assert_eq!(init.initial, text_defaults());
    assert_eq!((init.old.len(), init.curve.clone()), (0, Some(json!("curve"))));
    assert_eq!(init.data["closed"], false);
    assert_eq!(init.data["pts"], json!([{ "x": 0.0, "y": 0.0 }, { "x": 200.0, "y": 0.0 }]));
    let f = TpFields::of(&init);
    assert_eq!((f.anchor.as_str(), f.side.as_str(), f.offset, f.flip, f.del), ("start", "above", 0.0, false, false));
    assert_eq!((f.text.as_str(), f.font.as_str(), f.height), ("CNC Craft", FALLBACK_FONT, 20.0));
    // geschlossene Kurve: Bezugspunkt Mitte
    let init = tp_from_selection(&shapes, &[1].into_iter().collect()).unwrap();
    assert_eq!(TpFields::of(&init).anchor, "center");
    // read(): Höhe mindestens 0,5, Abstand immer 0, leere Schrift = die des Textes
    let mut f = TpFields::of(&init);
    f.height = 0.1;
    f.font.clear();
    let t = f.text_value(&init);
    assert_eq!((t["heightMm"].as_f64(), t["letterSpacing"].as_f64(), t["font"].as_str()), (Some(0.5), Some(0.0), Some(FALLBACK_FONT)));
}

#[test]
fn one_line_joins_lines_like_the_app() {
    assert_eq!(textshape::one_line("a \n\n  b"), "a b");
    assert_eq!(textshape::one_line("a\nb\n"), "a b ");
    assert_eq!(textshape::one_line("a  b\t"), "a  b\t");
}

#[test]
fn single_line_glyphs_are_grouped_like_the_app() {
    let g = single_line_glyphs(&sl_text("Ab c\nd"));
    let t = singleline::trace(&singleline::TextParams {
        text: "Ab c d".into(),
        height_mm: 10.0,
        italic: false,
        align: "left".into(),
        line_spacing: 170.0,
        letter_spacing: 0.0,
        width_mm: 0.0,
    });
    // je Buchstabe eine Gruppe (Leerzeichen haben keine Linien), Linien in Welt-Pixeln, Grundlinie mal MM
    let list = g.glyphs.as_array().unwrap();
    assert_eq!(list.len(), 4);
    let flat: Vec<[f64; 2]> = list.iter().flat_map(|q| q["loops"].as_array().unwrap().iter().flat_map(|l| l.as_array().unwrap().iter().map(|p| [p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap()]))).collect();
    let want: Vec<[f64; 2]> = t.loops.iter().flat_map(|l| l.iter().map(|q| [q[0] * MM, q[1] * MM])).collect();
    assert_eq!(flat, want);
    let closed: Vec<bool> = list.iter().flat_map(|q| q["closed"].as_array().unwrap().iter().map(|c| c.as_bool().unwrap())).collect();
    assert_eq!(closed, t.closed);
    assert_eq!((g.baseline, g.missing), (t.baseline * MM, false));
}

#[test]
fn text_on_path_lays_out_and_applies_as_one_step() {
    let mut text_shape = poly("old", &[[0.0, 60.0], [5.0, 60.0], [5.0, 65.0]], true);
    text_shape["textData"] = sl_text("OLD");
    text_shape["groupId"] = json!("text-old");
    text_shape["millingMode"] = json!("engrave");
    text_shape["toolId"] = json!("t1");
    let mut curve = arc_line();
    curve["laserLayerId"] = json!("cut");
    let shapes = vec![curve, text_shape, rect("x", 150.0, 150.0, 5.0, 5.0)];
    let init = tp_from_selection(&shapes, &[0, 1].into_iter().collect()).unwrap();
    assert_eq!(init.old, vec![json!("old")]);
    assert_eq!(init.initial["font"].as_str(), Some(singleline::SINGLE_LINE_FONT));
    let mut f = TpFields::of(&init);
    f.text = "HI".into();
    f.height = 10.0;
    f.offset = 10.0;
    f.del = true;
    let text = f.text_value(&init);
    let g = tp_glyphs(&text, true).unwrap();
    let laid = tp_layout(&g, &f, &init);
    // Zwilling: layoutops mit dem Auftrag der App
    let job = json!({ "op": "textOnPath", "glyphs": g.glyphs, "path": init.data["pts"], "closed": false, "flip": false,
        "o": { "offset": 20.0, "spacing": 0.0, "distance": 0.0, "side": "above", "anchor": "start", "capHeight": 20.0, "baseline": g.baseline } });
    assert_eq!(laid, layoutops::run(&serde_json::from_value(job).unwrap()));
    assert_eq!(laid["pathLength"].as_f64(), Some(200.0));
    assert_eq!(laid["overflow"], false);
    let (i, warn) = tp_info(&laid, false, "x");
    assert_eq!((i.key.as_str(), var(&i, "path"), warn), ("topath.info", "100.0", false));
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0, 1]);
    let (m, sel) = run(&mut p, &mut ed, |s, sel, seed| tp_apply(s, sel, seed, &init, &f, &laid));
    assert_eq!(keys(&m.unwrap()), ["topath.done"]);
    // alter Text und (gewünscht) die Kurve weg; neue Buchstaben hinten, eine Gruppe "text-…", ausgewählt
    assert_eq!(ids(p.shapes())[0], "x");
    let made = &p.shapes()[1..];
    assert_eq!(made.len(), laid["loops"].as_array().unwrap().len());
    assert_eq!(sel, (1..p.shapes().len()).collect());
    let gid = made[0]["groupId"].as_str().unwrap();
    assert!(gid.starts_with("text-") && made.iter().all(|s| s["groupId"] == gid));
    for (s, l) in made.iter().zip(laid["loops"].as_array().unwrap()) {
        assert_eq!(s["points"], l["pts"]);
        assert_eq!(s["closed"], l["closed"]);
        // Bahn-Art und Einstellungen des alten Textes
        assert_eq!((s["millingMode"].as_str(), s["toolId"].as_str()), (Some("engrave"), Some("t1")));
        assert_eq!(s["textData"], text);
    }
    assert_eq!(made[0]["textPath"], f.data_value(&init));
    assert!(made[1..].iter().all(|s| s.get("textPath").is_none()));
    // Doppelklick: dasselbe Fenster mit denselben Werten
    let again = tp_from_members(p.shapes(), 2).unwrap();
    assert_eq!((again.curve.clone(), again.old.len()), (None, made.len()));
    assert_eq!(again.data, f.data_value(&init));
    let f2 = TpFields::of(&again);
    assert_eq!((f2.text.as_str(), f2.offset, f2.height, f2.anchor.as_str()), ("HI", 10.0, 10.0, "start"));
    assert!(tp_from_members(p.shapes(), 0).is_none());
}

#[test]
fn text_on_path_keeps_the_curve_and_refuses_empty_text() {
    let shapes = vec![arc_line()];
    let init = tp_from_selection(&shapes, &[0].into_iter().collect()).unwrap();
    let mut f = TpFields::of(&init);
    f.font = singleline::SINGLE_LINE_FONT.into();
    f.text = "Z".into();
    let g = tp_glyphs(&f.text_value(&init), true).unwrap();
    let laid = tp_layout(&g, &f, &init);
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0]);
    let (_, _) = run(&mut p, &mut ed, |s, sel, seed| tp_apply(s, sel, seed, &init, &f, &laid));
    assert_eq!(ids(p.shapes())[0], "curve");
    // ohne Bahn-Art eines alten Textes: auf der Linie, Ebene der Kurve
    assert_eq!(p.shapes()[1]["millingMode"], "on-line");
    // leerer Text: Meldung, nichts geändert
    f.text = " ".into();
    let g = tp_glyphs(&f.text_value(&init), true).unwrap();
    let laid = tp_layout(&g, &f, &init);
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0]);
    let (r, _) = run(&mut p, &mut ed, |s, sel, seed| tp_apply(s, sel, seed, &init, &f, &laid));
    assert_eq!(r.unwrap_err().key, "topath.empty");
    assert_eq!(p.shapes(), &shapes[..]);
    // zu lang: Warnung
    let (i, warn) = tp_info(&json!({ "textLength": 300.0, "pathLength": 200.0, "overflow": true }), false, "x");
    assert_eq!((i.key.as_str(), var(&i, "text"), warn), ("topath.overflow", "150.0", true));
    let (i, warn) = tp_info(&laid, true, "Nope");
    assert_eq!((i.key.as_str(), var(&i, "font"), var(&i, "fallback"), warn), ("text.fontMissing", "Nope", FALLBACK_FONT, true));
}

#[test]
fn outline_glyphs_one_per_character() {
    let b = textshape::tests::font_bytes("opensans/OpenSans-Variable.ttf");
    let p = TextParams { text: "Ag i".into(), height_mm: 10.0, ..TextParams::default() };
    let (list, base) = textshape::glyph_outlines(&b, &p).unwrap();
    assert_eq!(list.len(), 4);
    assert!(list[2].is_empty(), "space");
    assert!(!list[0].is_empty() && list[1].len() >= 2 && list[3].len() == 2, "g has a hole, i has two parts");
    // linke untere Ecke 0/0, Grundlinie über der Unterlänge von g
    let all: Vec<[f64; 2]> = list.iter().flatten().flatten().copied().collect();
    let min = |k: usize| all.iter().map(|q| q[k]).fold(f64::INFINITY, f64::min);
    assert!(min(0).abs() < 1e-9 && min(1).abs() < 1e-9);
    assert!(base > 1.0 && base < 5.0, "{base}");
    // Buchstaben nebeneinander: A links von g, g links von i
    let max_x = |l: &Vec<Vec<[f64; 2]>>| l.iter().flatten().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max);
    let min_x = |l: &Vec<Vec<[f64; 2]>>| l.iter().flatten().map(|q| q[0]).fold(f64::INFINITY, f64::min);
    assert!(min_x(&list[1]) > min_x(&list[0]) && min_x(&list[3]) > max_x(&list[1]));
}

// ------------------------------------------------------------------ Kacheln

#[test]
fn tiles_count_and_refusals() {
    assert_eq!(tile_grid(150.0, 50.0, 100.0, 100.0), (2.0, 1.0));
    assert_eq!(tile_grid(100.0, 100.0, 100.0, 100.0), (1.0, 1.0));
    assert_eq!(TileOpts { w: 1.0, h: f64::NAN, beds: true, marks: true }.size([300.0, 200.0]), (5.0, 200.0));
    let shapes = vec![rect("a", 0.0, 0.0, 300.0, 100.0), crate::imgcut::tests::image("img")];
    let o = TileOpts { w: 100.0, h: 100.0, beds: false, marks: false };
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[]);
    let (out, _) = run(&mut p, &mut ed, |s, sel, seed| tiles(s, sel, seed, &o, [300.0, 200.0], &ctx()));
    assert_eq!(keys(&out.msgs), ["tile.select"]);
    let mut ed = ed_with(&[0, 1]);
    let (out, _) = run(&mut p, &mut ed, |s, sel, seed| tiles(s, sel, seed, &o, [300.0, 200.0], &ctx()));
    // Bild 400 × 200 an den Grenzen geteilt, jedes Stück in seiner Kachel (Welt-Pixel: Kacheln 200 breit)
    assert_eq!(keys(&out.msgs), ["tile.done"]);
    let imgs: Vec<&Value> = p.shapes().iter().filter(|s| s["type"] == "image").collect();
    assert_eq!(imgs.iter().map(|s| s["img"]["pw"].as_f64().unwrap()).collect::<Vec<_>>(), [20.0, 20.0]);
    let mut p = proj(&shapes);
    // mehr als 400 Kacheln (unter 5 mm zählt als 5 mm: 60 × 20)
    let mut ed = ed_with(&[0]);
    let tiny = TileOpts { w: 5.0, h: 1.0, ..o.clone() };
    let (out, _) = run(&mut p, &mut ed, |s, sel, seed| tiles(s, sel, seed, &tiny, [300.0, 200.0], &ctx()));
    assert_eq!(keys(&out.msgs), ["tile.tooMany"]);
    assert_eq!(p.shapes(), &shapes[..]);
}

#[test]
fn tiles_on_one_bed_are_pulled_apart() {
    let mut small = rect("s1", 10.0, 10.0, 5.0, 5.0);
    small["groupId"] = json!("g");
    let mut small2 = rect("s2", 20.0, 10.0, 5.0, 5.0);
    small2["groupId"] = json!("g");
    let shapes = vec![rect("big", 0.0, 0.0, 150.0, 50.0), small, small2, rect("other", 200.0, 150.0, 5.0, 5.0)];
    let o = TileOpts { w: 100.0, h: 100.0, beds: false, marks: true };
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0, 1, 2]);
    let (out, sel) = run(&mut p, &mut ed, |s, sel, seed| tiles(s, sel, seed, &o, [300.0, 200.0], &ctx()));
    assert_eq!(keys(&out.msgs), ["tile.done"]);
    assert_eq!(var(&out.msgs[0], "n"), "2");
    assert!(out.to_beds.is_empty());
    // Zwilling: dieselbe Aufteilung wie tileShapes der App
    let sum = shapeops::tile_shapes(&shapes[..3], 100.0 * MM, 100.0 * MM).unwrap();
    let t = sum["tiles"].as_array().unwrap();
    assert_eq!(t.len(), 2);
    let n0 = t[0]["shapes"].as_array().unwrap().len();
    let n1 = t[1]["shapes"].as_array().unwrap().len();
    // Auswahl weg, „other“ bleibt vorn; je Kachel ihre Teile + 4 Passermarken
    assert_eq!(ids(p.shapes())[0], "other");
    assert_eq!(p.shapes().len(), 1 + n0 + 4 + n1 + 4);
    assert_eq!(sel, (1..p.shapes().len()).collect());
    // ganze Teile bleiben Kopien mit ihrer Kennung; die Gruppe aus zwei Formen bekommt eine neue gemeinsame Gruppe
    let s1 = p.shapes().iter().find(|s| s["id"] == "s1").unwrap();
    let s2 = p.shapes().iter().find(|s| s["id"] == "s2").unwrap();
    assert_eq!(s1["groupId"], s2["groupId"]);
    assert_ne!(s1["groupId"], "g");
    assert_eq!(s1["x"].as_f64(), Some(10.0 * MM), "first tile stays");
    // Passermarken: Winkel 4 mm, schwächste Linien-Ebene, 0,3 mm tief
    let marks: Vec<&Value> = p.shapes().iter().filter(|s| s["millingDepth"] == -0.3).collect();
    assert_eq!(marks.len(), 8);
    assert!(marks.iter().all(|m| m["laserLayerId"] == "mark" && m["closed"] == false && m["millingMode"] == "on-line"));
    assert_eq!(pts_of(marks[0]), vec![[4.0 * MM, 0.0], [0.0, 0.0], [0.0, 4.0 * MM]]);
    // zweite Kachel 8 mm nach rechts: ihr Stück beginnt bei 100 + 8 mm
    let second = &p.shapes()[1 + n0 + 4];
    let b = shapes::shape_bounds(second).unwrap();
    assert!((b.min_x - 108.0 * MM).abs() < 1e-9 && (b.max_x - 158.0 * MM).abs() < 1e-9, "{b:?}");
}

#[test]
fn tiles_each_on_their_own_bed() {
    let shapes = vec![rect("big", 0.0, 0.0, 250.0, 50.0)];
    let o = TileOpts { w: 100.0, h: 100.0, beds: true, marks: false };
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0]);
    let (out, sel) = run(&mut p, &mut ed, |s, sel, seed| tiles(s, sel, seed, &o, [300.0, 200.0], &ctx()));
    assert_eq!(keys(&out.msgs), ["tile.doneBeds"]);
    assert_eq!(var(&out.msgs[0], "n"), "3");
    assert!(sel.is_empty());
    assert_eq!(out.to_beds.len(), 2);
    // jede Kachel am Nullpunkt
    for s in p.shapes() {
        let b = shapes::shape_bounds(s).unwrap();
        assert!(b.min_x.abs() < 1e-9 && b.min_y.abs() < 1e-9, "{b:?}");
    }
    assert!(crate::editwin2::tiles_to_beds(&mut p, &out.to_beds));
    let n: Vec<usize> = p.infos().iter().map(|b| b.n).collect();
    assert_eq!(n, vec![1, 1, 1]);
    let b = shapes::shape_bounds(&p.beds[2][0]).unwrap();
    assert!((b.max_x - 50.0 * MM).abs() < 1e-9, "last tile is 50 mm wide: {b:?}");
}

/// Cutting into tiles: a part of the same group that is not selected is in no tile, so it has to stay
#[test]
fn tiles_leave_the_rest_of_the_group_alone() {
    let on = |mut s: Value| {
        s["groupId"] = json!("g");
        s
    };
    let shapes = vec![on(rect("big", 0.0, 0.0, 150.0, 50.0)), on(rect("rest", 200.0, 100.0, 5.0, 5.0))];
    let mut p = proj(&shapes);
    let mut ed = ed_with(&[0]);
    run(&mut p, &mut ed, |s, sel, seed| tiles(s, sel, seed, &TileOpts { w: 100.0, h: 100.0, beds: false, marks: false }, [300.0, 200.0], &ctx()));
    assert!(p.shapes().iter().any(|s| s["id"] == "rest") && !p.shapes().iter().any(|s| s["id"] == "big"));
}

/// Joined lines are a new line: nodes, bends and constraints of the first old one do not fit any more
#[test]
fn joined_lines_carry_nothing_of_the_old_line() {
    let mut a = poly("a", &[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], false);
    for (k, v) in [("bez", json!([{ "x": 0, "y": 0 }])), ("warp", json!({ "k": 1 })), ("cons", json!([{ "ref": "b" }])), ("tabPts", json!([0.5])), ("tabMode", json!("manual")), ("toolId", json!("t1"))] {
        a[k] = v;
    }
    let mut p = proj(&[a, poly("b", &[[10.0, 10.0], [0.0, 10.0], [0.0, 0.0]], false)]);
    let ids: Vec<Value> = p.shapes().iter().map(|s| s["id"].clone()).collect();
    let mut ed = ed_with(&[0, 1]);
    run(&mut p, &mut ed, |s, sel, seed| heal(s, sel, seed, &ids, 0.1));
    let s = &p.shapes()[0];
    assert_eq!((p.shapes().len(), &s["closed"], &s["toolId"], &s["tabMode"]), (1, &json!(true), &json!("t1"), &json!("auto")));
    for k in ["bez", "warp", "cons", "tabPts"] {
        assert!(s.get(k).is_none(), "{k}: {s}");
    }
}

/// Text on a path in a group with a frame: editing it again takes only the text
#[test]
fn text_on_a_path_leaves_the_frame_of_its_group() {
    let on = |mut s: Value, t: bool| {
        s["groupId"] = json!("g");
        if t {
            s["textData"] = json!({ "text": "AB" });
        }
        s
    };
    let mut first = on(square("t1", 0.0, 0.0, 5.0), true);
    first["textPath"] = json!({ "pts": [{ "x": 0, "y": 0 }, { "x": 90, "y": 0 }] });
    let shapes = vec![on(square("frame", -10.0, -10.0, 60.0), false), first, on(square("t2", 8.0, 0.0, 5.0), true)];
    let init = tp_from_members(&shapes, 2).unwrap();
    assert_eq!(init.old, [json!("t1"), json!("t2")]);
    assert!(tp_from_members(&shapes, 0).is_none(), "the frame itself is no text");
}
