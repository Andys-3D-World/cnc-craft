//! EINRICHTEBLATT im Probestück – wie src-ui/sheeth.rs der App: Werkzeuge, Platte, Teilgröße, Laufzeit, Nullpunkt,
//! Bearbeitungen, Werkzeugwechsel, Hinweise, Sperrzonen und das Bild der Schnitte. Aus der Zeichnung oder – ist ein Job
//! geladen – aus seinen Zeilen. Die Seite selbst schreibt sheetpage.rs der App (unverändert); „Als HTML speichern“
//! schreibt dieselbe Datei wie die App genau unter den gewählten Pfad, „Drucken“ öffnet sie im Browser.
//! Zweiseitig fräsen: gemeinsame Einrichtung, Stifte, Schritte am Tisch und je Seite ein Programm (two_sided_sheet);
//! geteilte Teile: Seite „Zusammenbau“ mit Stücken, Größen, Verbindungen und dem Hinweis „veraltet“ (assembly_sheet).
//! Programme werden nur gelesen, nichts wird gestartet.
//! Zwilling: `tests/job-extras-fixtures.ts` → `tests/fixtures/job-extras-twins.json`.
use crate::costwin::{layers_used, motion, stock};
use crate::gcode::Job;
use crate::jobtext::{ascii, js_number, js_string};
use crate::jsmath::{js_num, to_fixed};
use crate::project::{is_keep_out, Project};
use crate::settings::Settings;
use crate::shapes::{self, truthy};
use crate::texts::{plain, Texts};
use crate::theme::{MUTED, TEXT, WARNING};
use crate::{gcodesim, keepout, magazine, milljob, onionskin, setupsheet, sheetpage, softlimits, App};
use eframe::egui::{self, RichText};
use serde_json::{json, Value};
use std::collections::HashMap;

const MM: f64 = 2.0;

/// Text der App mit Platzhaltern, wie gespeichert (die Seite maskiert ihn selbst)
fn tr(tx: &Texts, k: &str, vars: &[(&str, String)]) -> String {
    let mut s = tx.raw(k);
    for (n, v) in vars {
        s = s.split(&format!("{{{n}}}")).collect::<Vec<_>>().join(v);
    }
    s
}

fn fmt_time(s: f64) -> String {
    let m = crate::jsmath::js_round(s / 60.0);
    if s < 60.0 {
        return format!("{} s", js_num(crate::jsmath::js_round(s)));
    }
    if m >= 60.0 {
        let mm = js_num(m % 60.0);
        let mm = if mm.encode_utf16().count() < 2 { format!("0{mm}") } else { mm };
        format!("{} h {} min", js_num((m / 60.0).floor()), mm)
    } else {
        format!("{} min", js_num(m))
    }
}

/// `String(Number(v.toFixed(2)))`
fn f2(v: f64) -> String {
    js_num(to_fixed(v, 2).parse::<f64>().unwrap_or(f64::NAN))
}

/// Was der Maschinenteil zum Blatt beiträgt
#[derive(Default)]
pub struct Machine<'a> {
    pub settings: Option<&'a HashMap<String, String>>,
    pub firmware: Option<&'a str>,
    pub mpos: Option<[f64; 3]>,
    pub wpos: Option<[f64; 3]>,
    pub home_lost: bool,
}

/// Ein geladener Job (Zeilen und Name), den das Blatt statt der Zeichnung zeigt
pub struct Loaded<'a> {
    pub lines: &'a [String],
    pub label: &'a str,
}

/// Werkzeuge der Zeichnung (Laser: Ebenen, Plasma: Schnitte) – aus einer Datei: keine (tool_rows)
/// list: Formen einer Seite (Kennungen umgehängt wie lib.bed), extra: Werkzeuge dahinter (Stifte der Vorderseite)
fn tool_rows(p: &Project, st: &Settings, tx: &Texts, lib: &crate::gcode::Libraries, list: &[Value], extra: &[Value]) -> Vec<Value> {
    let job = Job { project: p, settings: st, tx, grbl: None };
    let list: Vec<Value> = list.iter().filter(|s| !is_keep_out(s) && s.get("type").and_then(Value::as_str) != Some("image")).cloned().collect();
    let mode = p.bed_mode(p.active);
    let dash = || json!("–");
    let mut rows = vec![];
    if mode == "laser" {
        for (i, l) in layers_used(&lib.layers, lib.layer, &list).into_iter().enumerate() {
            let th = js_number(l.get("thickness"));
            let mut parts = vec![];
            if truthy(l.get("material")) {
                parts.push(js_string(&l["material"]));
            }
            if th > 0.0 {
                parts.push(format!("{} mm", f2(th)));
            }
            rows.push(json!({ "no": js_num((i + 1) as f64), "name": l.get("name").cloned().unwrap_or(Value::Null), "dia": dash(), "type": parts.join(" "), "len": dash() }));
        }
        return rows;
    }
    let id_of = |v: &Value| v.get("id").and_then(Value::as_str).map(String::from);
    if mode == "plasma" {
        let mut seen: Vec<String> = vec![];
        for s in &list {
            let id = s.get("plasmaCutId").and_then(Value::as_str).filter(|i| !i.is_empty());
            let c = id.and_then(|i| lib.cuts.iter().find(|c| c.get("id").and_then(Value::as_str) == Some(i))).or_else(|| lib.cut.and_then(|i| lib.cuts.get(i))).or_else(|| lib.cuts.first());
            let Some(c) = c else { continue };
            let key = id_of(c).unwrap_or_default();
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            let kerf = c.get("kerf");
            rows.push(json!({ "no": js_num((rows.len() + 1) as f64), "name": c.get("name").cloned().unwrap_or(Value::Null),
                "dia": if truthy(kerf) { json!(format!("{} mm", js_string(&c["kerf"]))) } else { dash() }, "type": "", "len": dash() }));
        }
        return rows;
    }
    let mag = magazine::clean_magazine(&job.magazine_raw());
    let get_tool = |id: Option<&str>| id.filter(|i| !i.is_empty()).and_then(|i| lib.tools.iter().find(|t| t.get("id").and_then(Value::as_str) == Some(i)));
    let mut seen: Vec<String> = vec![];
    let mut add = |tl: Option<&Value>, rows: &mut Vec<Value>| {
        let Some(tl) = tl else { return };
        let id = id_of(tl).unwrap_or_default();
        if seen.contains(&id) {
            return;
        }
        seen.push(id.clone());
        let n = lib.tools.iter().position(|t| id_of(t).as_deref() == Some(id.as_str())).map_or(0, |i| i + 1);
        let mut no = format!("T{n}");
        if mode == "mill" {
            if let Some(sl) = magazine::slot_for_tool(&mag, &id) {
                no += &format!(" · {}", tr(tx, "mag.slotN", &[("n", js_num(sl.n))]));
            }
        }
        let len = tl.get("length");
        rows.push(json!({
            "no": no, "name": tl.get("name").cloned().unwrap_or(Value::Null),
            "dia": format!("{} mm", tl.get("diameter").map(js_string).unwrap_or_else(|| "undefined".into())),
            "type": tx.raw(&format!("tl.type.{}", tl.get("type").map(js_string).unwrap_or_else(|| "undefined".into()))),
            "len": if truthy(len) { json!(format!("{} mm", js_string(&tl["length"]))) } else { dash() },
        }));
    };
    for s in &list {
        let own = get_tool(s.get("toolId").and_then(Value::as_str)).or_else(|| lib.tool.and_then(|i| lib.tools.get(i))).or_else(|| lib.tools.first());
        add(own, &mut rows);
        let ops = milljob::ops_of(&json!({ "ops": s.get("ops").cloned().unwrap_or(Value::Null) }));
        for op in ops.as_array().cloned().unwrap_or_default() {
            add(get_tool(op.get("toolId").and_then(Value::as_str)), &mut rows);
        }
    }
    for x in extra {
        add(Some(x), &mut rows);
    }
    rows
}

/// Texte eines Schlüssels in allen Sprachen der App und in der gewählten, ohne Sonderzeichen (skinInfo)
fn all_texts(tx: &Texts, key: &str) -> Vec<String> {
    let mut v = crate::texts::everywhere(key);
    v.push(tx.raw(key));
    v.iter().map(|s| ascii(s)).collect()
}

/// Was das Blatt aus einem Programm liest (program_info)
struct Info {
    prog: gcodesim::Program,
    has: bool,
    b: [f64; 4],
    ops: Value,
    changes: Value,
    skin: String,
    skin_stock: f64,
    part_size: String,
    time: String,
    svg: String,
}

fn program_info(lines: &[String], zones: &[sheetpage::Zone], marks: Option<&sheetpage::Marks>, opts: &gcodesim::Options, tx: &Texts) -> Info {
    let prog = gcodesim::parse(&lines.join("\n"), opts);
    let cut = |i: usize| prog.kind[i] == gcodesim::MOVE_CUT;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut segs = vec![];
    for i in (0..prog.kind.len()).filter(|&i| cut(i)) {
        let (a, b, c, d) = (prog.x0[i] as f64, prog.y0[i] as f64, prog.x1[i] as f64, prog.y1[i] as f64);
        x0 = x0.min(a).min(c);
        x1 = x1.max(a).max(c);
        y0 = y0.min(b).min(d);
        y1 = y1.max(b).max(d);
        segs.push([a, b, c, d]);
    }
    let has = x0 != f64::INFINITY;
    let sum = setupsheet::summarize_job(lines);
    let comments: Vec<Value> = lines.iter().filter(|l| l.starts_with('(')).map(|l| json!(l)).collect();
    let sk = if comments.is_empty() { Value::Null } else { onionskin::skin_from_gcode(&comments, &all_texts(tx, "gc.skin"), &all_texts(tx, "gc.skinCut")) };
    let (skin, skin_stock) = if sk.is_object() {
        let n = |k: &str| js_number(sk.get(k));
        let (h_min, h_max) = (n("hMin"), n("hMax"));
        let h = if h_max - h_min > 0.005 { format!("{}–{}", to_fixed(h_min, 2), to_fixed(h_max, 2)) } else { to_fixed(h_max, 2) };
        let (sh, cutn) = (n("shapes"), n("cut"));
        let mut parts = vec![];
        if sh - cutn > 0.0 {
            parts.push(tr(tx, "sheet.skinStay", &[("n", js_num(sh - cutn)), ("h", h.clone())]));
        }
        if cutn > 0.0 {
            parts.push(tr(tx, "sheet.skinCut", &[("n", js_num(cutn.min(sh))), ("h", h)]));
        }
        (parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · "), n("stock"))
    } else {
        (String::new(), 0.0)
    };
    let part_size = if has { format!("{} × {} mm", to_fixed(x1 - x0, 1), to_fixed(y1 - y0, 1)) } else { "–".into() };
    let time = format!("~ {}", fmt_time(prog.total_time));
    let svg = sheetpage::job_svg(&segs, zones, 6000.0, marks);
    Info { has, b: [x0, y0, x1, y1], ops: sum["ops"].clone(), changes: sum["changes"].clone(), skin, skin_stock, part_size, time, svg, prog }
}

/// Sperrzonen in mm (zonesFromShapes): erster Umriss je Zone
fn zones_of(list: &[Value]) -> Vec<sheetpage::Zone> {
    let z: Vec<Value> = list
        .iter()
        .filter(|s| is_keep_out(s))
        .map(|s| {
            let pts: Vec<Value> = shapes::shape_to_paths(s).first().map(|p| p.pts.iter().map(|q| json!({ "x": q.x / MM, "y": q.y / MM })).collect()).unwrap_or_default();
            json!({ "pts": pts })
        })
        .collect();
    serde_json::from_value(Value::Array(z)).unwrap_or_default()
}

/// Überschreitungen der Verfahrwege (limit_report): nur mit verbundener Maschine
fn limit_report(lines: &[String], m: &Machine, tx: &Texts) -> Vec<String> {
    let Some(settings) = m.settings else { return vec![] };
    let here = crate::run::Here { settings, mpos: m.mpos, wpos: m.wpos, home_lost: m.home_lost, wcs: String::new() };
    let (start, env) = crate::run::limit_inputs(&here);
    let ext = softlimits::scan_job_extents(lines, &start);
    let res = softlimits::check_limits(&ext, &env);
    let over: Vec<String> = res
        .over
        .iter()
        .map(|o| {
            let by = to_fixed(o.by, 2);
            if o.kind == "span" {
                tr(tx, "lim.span", &[("axis", o.axis.clone()), ("by", by)])
            } else {
                tr(tx, "lim.over", &[("axis", o.axis.clone()), ("by", by), ("dir", if o.kind == "+" { "+" } else { "−" }.into())])
            }
        })
        .collect();
    if over.is_empty() {
        vec![]
    } else {
        vec![tr(tx, "sheet.limitOver", &[("list", over.join(", "))])]
    }
}

/// diese Sekunden (UTC) als Ortszeit, wie `new Date().toLocaleString(lang)`
pub fn local_text(secs: u64, lang: &str) -> String {
    date_text((secs as i64 + crate::chrome::local_offset(secs as i64)).max(0) as u64, lang)
}
/// dasselbe ohne Zeitzone
pub fn date_text(secs: u64, lang: &str) -> String {
    let days = (secs / 86400) as i64;
    let (h, mi, s) = ((secs % 86400) / 3600, (secs % 3600) / 60, secs % 60);
    // Tage seit 1970 → Jahr, Monat, Tag (civil_from_days)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let t = format!("{h:02}:{mi:02}:{s:02}");
    match lang {
        "en" => format!("{m}/{d}/{y}, {}:{mi:02}:{s:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, if h < 12 { "AM" } else { "PM" }),
        "zh" => format!("{y}/{m:02}/{d:02} {t}"),
        "de" => format!("{d}.{m}.{y}, {t}"),
        "fr" => format!("{d:02}/{m:02}/{y} {t}"),
        "es" => format!("{d}/{m}/{y}, {}:{mi:02}:{s:02}", h),
        "it" => format!("{d:02}/{m:02}/{y}, {t}"),
        "nl" => format!("{d}-{m}-{y}, {t}"),
        "pl" => format!("{d}.{m:02}.{y}, {t}"),
        "pt" => format!("{d:02}/{m:02}/{y}, {t}"),
        "cs" => format!("{d}. {m}. {y} {h}:{mi:02}:{s:02}"),
        "tr" => format!("{d:02}.{m:02}.{y} {t}"),
        _ => format!("{y}-{m:02}-{d:02} {t}"),
    }
}

/// Formen der gezeigten Seite mit umgehängten Kennungen (state.shapes der App) und die Listen dazu
fn shown_list(p: &Project, st: &Settings, tx: &Texts) -> (crate::gcode::Libraries, Vec<Value>) {
    let lib = Job { project: p, settings: st, tx, grbl: None }.libraries();
    let list = lib.bed.iter().filter(|s| crate::drawlayers::made(s) && crate::laserstep::here(p, s) && (p.laser_step() || !crate::laserstep::flag(s)) && lib.lasered(s)).cloned().collect();
    (lib, list)
}

/// Zweiseitig fräsen (two_sided_sheet in sheeth.rs): gemeinsame Einrichtung, Schritte am Tisch und je Seite ein Programm.
/// Gibt den Teil `two` und die Warnungen, die für beide Seiten gelten; Err = Meldung (keine Seite hat ein Programm)
fn two_sided_sheet(p: &Project, st: &Settings, tx: &Texts, s: &crate::twosided::Setup, m: &Machine) -> Result<(Value, Vec<String>), String> {
    let lr = s.flip == "lr";
    let turn = tx.raw(if lr { "two.turnLr" } else { "two.turnFb" });
    let shared = crate::twowin::Ask::for_project(p, st, tx).warnings(s, tx);
    let mut common: Vec<String> = vec![];
    let (along_y, at) = crate::twosided::flip_line(&s.flip, &s.stock);
    let line = json!({ "along": if along_y { "y" } else { "x" }, "at": at });
    let machine = m.settings.map(|x| (x, m.firmware));
    let (opts, _) = motion(st, machine);
    let mut sides = vec![];
    let mut none = String::new();
    for side in ["front", "back"] {
        // das Programm einer Seite: das Bett zeigt sie (generateGcodeFull mit side)
        let mut q = p.clone();
        q.show_side(side == "back");
        let made = Job { project: &q, settings: st, tx, grbl: m.settings }.make().map_err(|r| tx.tv("nat.gc.refuse", &[("what", r.what(tx))]))?;
        none = made.none.clone();
        let name = tr(tx, if side == "front" { "sheet.two.front" } else { "sheet.two.back" }, &[("turn", turn.clone())]);
        let Some(gc) = made.gcode else {
            sides.push(json!({ "name": name, "time": "–", "partSize": "–", "tools": [], "ops": [], "changes": [], "warnings": [made.none], "svg": "" }));
            continue;
        };
        let lines: Vec<String> = gc.split('\n').map(String::from).collect();
        // Warnungen zu Stiften und Tiefen gelten für beide Seiten – nur einmal unten nennen
        let mut own = vec![];
        for w in made.warnings.iter().chain(&made.notes) {
            if shared.contains(w) {
                if !common.contains(w) {
                    common.push(w.clone());
                }
            } else {
                own.push(w.clone());
            }
        }
        own.extend(limit_report(&lines, m, tx));
        let mut pins = vec![];
        if s.pins_on {
            let r = s.pin_dia / 2.0;
            for &pt in &s.pins {
                let pt = if side == "back" { crate::twosided::mirror_point(pt, s) } else { pt };
                pins.push(json!({ "x": pt.x, "y": pt.y, "r": r }));
            }
        }
        let (lib, list) = shown_list(&q, st, tx);
        let zones = zones_of(&list);
        let marks: Option<sheetpage::Marks> = serde_json::from_value(json!({ "rect": s.stock, "line": line, "pins": pins })).ok();
        let info = program_info(&lines, &zones, marks.as_ref(), &opts, tx);
        // Werkzeug der Stifte (pinTool): das gewählte, sonst das aktive
        let extra: Vec<Value> = if side == "front" && s.pins_on {
            let own_tool = s.pin_tool_id.as_deref().filter(|i| !i.is_empty()).and_then(|i| lib.tools.iter().find(|t| t.get("id").and_then(Value::as_str) == Some(i)));
            own_tool.or_else(|| lib.tool.and_then(|i| lib.tools.get(i))).cloned().into_iter().collect()
        } else {
            vec![]
        };
        let tools = tool_rows(&q, st, tx, &lib, &list, &extra);
        sides.push(json!({
            "name": name, "time": info.time, "partSize": info.part_size, "ops": info.ops, "changes": info.changes, "warnings": own,
            "svg": info.svg, "skin": info.skin, "tools": tools,
        }));
    }
    if sides.iter().all(|sd| sd["svg"].as_str().is_none_or(str::is_empty)) {
        return Err(plain(&none));
    }
    let spoil = s.z_ref == "spoil";
    let th = s.thickness;
    let np = s.pins.len().to_string();
    let st_ = &s.stock;
    let rows = vec![
        json!([tx.raw("sheet.two.turn"), tx.raw(if lr { "sheet.two.turnLr" } else { "sheet.two.turnFb" })]),
        json!([tx.raw("sheet.two.corner"), tr(tx, "sheet.two.cornerVal", &[("x", f2(st_.x)), ("y", f2(st_.y))])]),
        json!([tx.raw("sheet.zero"), tx.raw("sheet.two.zeroXY")]),
        json!([tx.raw("sheet.zeroZ"), tr(tx, if spoil { "sheet.two.zSpoil" } else { "sheet.two.zTop" }, &[("t", f2(th))])]),
        json!([
            tx.raw("sheet.two.pinRow"),
            if s.pins_on {
                tr(tx, "sheet.two.pinVal", &[("n", np.clone()), ("d", f2(s.pin_dia)), ("z", f2(s.pin_depth)), ("total", f2(th + s.pin_depth))])
            } else {
                tx.raw("sheet.two.pinNone")
            }
        ]),
    ];
    let steps = vec![
        tr(tx, "sheet.two.s1", &[("w", f2(st_.w)), ("h", f2(st_.h)), ("t", f2(th)), ("x", f2(st_.x)), ("y", f2(st_.y))]),
        tr(tx, if spoil { "sheet.two.s2Spoil" } else { "sheet.two.s2Top" }, &[("t", f2(th))]),
        tr(tx, if s.pins_on { "sheet.two.s3" } else { "sheet.two.s3NoPins" }, &[("n", np.clone()), ("d", f2(s.pin_dia))]),
        tr(tx, if s.pins_on { "sheet.two.s4" } else { "sheet.two.s4NoPins" }, &[("n", np.clone()), ("d", f2(s.pin_dia)), ("turn", turn.clone())]),
        tr(tx, if spoil { "sheet.two.s5Spoil" } else { "sheet.two.s5Top" }, &[("t", f2(th))]),
        tx.raw("sheet.two.s6"),
    ];
    let pins: Vec<Value> = if s.pins_on {
        s.pins.iter().enumerate().map(|(i, pt)| json!({ "no": js_num((i + 1) as f64), "x": f2(pt.x), "y": f2(pt.y) })).collect()
    } else {
        vec![]
    };
    Ok((json!({ "rows": rows, "steps": steps, "sides": sides, "pins": pins }), common))
}

/// `Math.max(a, b)` (NaN gewinnt)
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// Großes Teil teilen (assembly_sheet in sheeth.rs): Seite „Zusammenbau“ für das Original-Bett und für jedes Stück-Bett.
/// None = keine Fugen. issue: Text eines Hinweises (issueText)
fn assembly_sheet(p: &Project, st: &Settings, tx: &Texts, issue: &dyn Fn(&Value, &str) -> String) -> Option<Value> {
    use crate::seamcore as sc;
    let a = p.active;
    // splitOfBed: Aufteilung des Originals, zu dem das Bett gehört (Original oder Stück)
    let at = |src: usize| {
        let mut q = p.clone();
        q.active = src;
        q
    };
    let (src, setup, piece, stale) = match sc::bed_split(p, a).filter(|s| s["seams"].as_array().is_some_and(|l| !l.is_empty())) {
        Some(own) => {
            let made = own.get("made").filter(|v| truthy(Some(v))).cloned();
            let stale = made.is_some_and(|m| Some(m) != sc::Kit::of(p, st, tx).fingerprint(&own).map(Value::String));
            (a, own, None, stale)
        }
        None => {
            let (of, name) = sc::bed_piece(p, a)?;
            let src = sc::split_source(p, &of)?;
            let setup = sc::bed_split(p, src)?;
            let fp = sc::Kit::of(&at(src), st, tx).fingerprint(&setup).map(Value::String);
            let stale = setup.get("made").cloned() != fp || fp.is_none();
            (src, setup, Some(name), stale)
        }
    };
    let q = at(src);
    let kit = sc::Kit::of(&q, st, tx);
    let mut seed = 7;
    let r = kit.compute(&setup, &mut seed).ok()?;
    if r.pieces.is_empty() {
        return None;
    }
    let by_axis = |ax: &str| {
        let mut l: Vec<&Value> = r.seams.iter().filter(|l| l["seam"]["axis"] == ax).collect();
        l.sort_by(|x, y| {
            let (a, b) = (crate::twosided::js_to_number(x["seam"].get("pos")), crate::twosided::js_to_number(y["seam"].get("pos")));
            (a - b).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
        });
        l
    };
    let (xs, ys) = (by_axis("x"), by_axis("y"));
    let sum_piece = |name: &str| r.sum["pieces"].as_array().and_then(|l| l.iter().find(|x| x["name"] == name)).cloned().unwrap_or(Value::Null);
    let joints_of = |name: &str| {
        // welche Fugen an diesem Stück liegen und wie sie verbunden sind
        let pc = sum_piece(name);
        let (col, row) = (crate::twosided::js_to_number(pc.get("col")), crate::twosided::js_to_number(pc.get("row")));
        let yl = ys.len() as f64;
        let idx = |l: &[&Value], i: f64| if i >= 0.0 && i.fract() == 0.0 { l.get(i as usize).map(|v| (*v).clone()) } else { None };
        let near = [idx(&xs, col - 1.0), idx(&xs, col), idx(&ys, yl - row - 1.0), idx(&ys, yl - row)];
        let mut seen: Vec<String> = vec![];
        for l in near.iter().flatten() {
            let feats = l["feats"].as_array().map_or(0, Vec::len);
            let k = if feats != 0 { format!("seam.joint.{}", js_string(&l["seam"]["joint"])) } else { "seam.joint.butt".to_string() };
            let t = tx.raw(&k);
            if !seen.contains(&t) {
                seen.push(t);
            }
        }
        let j = seen.join(", ");
        if j.is_empty() {
            "–".to_string()
        } else {
            j
        }
    };
    let kind = js_string(&r.sum["kind"]);
    let mut notes: Vec<String> = r.issues().iter().filter(|i| i["code"] != "noFit").map(|i| issue(i, &kind)).collect();
    if stale {
        notes.insert(0, tx.raw("sheet.asm.stale"));
    }
    let mut clear = 0.0;
    for l in &r.seams {
        clear = jmax(clear, crate::twosided::js_to_number(l["profile"].get("c")));
    }
    let plasma = kind == "plasma";
    let n = r.pieces.len().to_string();
    let intro = tr(tx, if piece.is_some() { "sheet.asm.introPiece" } else { "sheet.asm.intro" }, &[("name", piece.clone().unwrap_or_default()), ("n", n)]);
    let ps: Vec<sheetpage::AsmPiece> = serde_json::from_value(Value::Array(r.pieces.iter().map(|p| json!({ "name": p.name, "region": p.region })).collect())).unwrap_or_default();
    let svg = sheetpage::assembly_svg(&ps, piece.as_deref());
    let fmt = |v: f64, d: f64| crate::unitfld::fmt_len_u(v, d);
    let rows: Vec<Value> = r
        .pieces
        .iter()
        .map(|pc| {
            let ex = &pc.extent;
            let size = if truthy(Some(ex)) {
                let g = |k: &str| crate::twosided::js_to_number(ex.get(k));
                format!("{} × {}", fmt(g("maxX") - g("minX"), 1.0), fmt(g("maxY") - g("minY"), 1.0))
            } else {
                "–".to_string()
            };
            json!([pc.name, size, joints_of(&pc.name)])
        })
        .collect();
    let steps = vec![
        tx.raw("sheet.asm.s1"),
        tr(tx, if plasma { "sheet.asm.s2Plasma" } else { "sheet.asm.s2" }, &[("g", fmt(2.0 * clear, 2.0))]),
        tx.raw(if plasma { "sheet.asm.s3Plasma" } else { "sheet.asm.s3" }),
    ];
    Some(json!({
        "title": tx.raw("sheet.asm.title"), "intro": intro, "svg": svg,
        "head": [tx.raw("sheet.asm.piece"), tx.raw("sheet.asm.size"), tx.raw("sheet.asm.joints")],
        "rows": rows, "steps": steps, "notes": notes,
    }))
}

/// Alles, was aufs Blatt kommt (data in sheeth.rs); Err = Meldung für die Konsole (nichts zu zeigen)
pub fn sheet_data(p: &Project, st: &Settings, tx: &Texts, loaded: Option<Loaded>, m: &Machine, date: &str) -> Result<Value, String> {
    sheet_data_with(p, st, tx, loaded, m, date, &|i, kind| crate::seamcore::issue_text(tx, i, kind))
}

/// wie sheet_data, Text der Teilen-Hinweise von außen (Zwilling)
pub fn sheet_data_with(p: &Project, st: &Settings, tx: &Texts, loaded: Option<Loaded>, m: &Machine, date: &str, issue: &dyn Fn(&Value, &str) -> String) -> Result<Value, String> {
    let mode = p.bed_mode(p.active).to_string();
    let rot = crate::gcodesteps::Rotary::load(st);
    // zweiseitig fräsen: ein Blatt für beide Seiten – aus der Zeichnung, auch wenn schon ein Job einer Seite geladen ist
    let setup = if mode == "mill" && !rot.on { p.bed_entry(p.active).and_then(|b| b.get("twoSided")).and_then(crate::twosided::clean_setup).filter(|s| s.on) } else { None };
    let two = match &setup {
        Some(s) => Some(two_sided_sheet(p, st, tx, s, m)?),
        None => None,
    };
    let list = crate::costwin::front_made(p, st, tx);
    let from_file = two.is_none() && loaded.as_ref().is_some_and(|l| !l.lines.is_empty());
    let (lines, mut warnings, label): (Vec<String>, Vec<String>, String) = match (&two, &loaded) {
        (Some((_, common)), _) => (vec![], common.clone(), String::new()),
        (None, Some(l)) if from_file => (l.lines.to_vec(), vec![], l.label.to_string()),
        _ => {
            let made = Job { project: p, settings: st, tx, grbl: m.settings }.make().map_err(|r| tx.tv("nat.gc.refuse", &[("what", r.what(tx))]))?;
            let Some(gc) = made.gcode else { return Err(plain(&made.none)) };
            let w = made.warnings.iter().chain(&made.notes).cloned().collect();
            (gc.split('\n').map(String::from).collect(), w, String::new())
        }
    };
    let drawing = !from_file;
    let zones = if drawing { zones_of(&list) } else { vec![] };
    let machine = m.settings.map(|s| (s, m.firmware));
    let (opts, source) = motion(st, machine);
    let info = program_info(&lines, &zones, None, &opts, tx);
    let (sw, sh, thick) = stock(st, p.machine_mode(p.active), p.active, p.bed);
    let deep = 0f64.max(-info.prog.cut_min_z).max(info.skin_stock);
    if two.is_none() {
        warnings.extend(limit_report(&lines, m, tx));
    }
    let [x0, y0, x1, y1] = info.b;
    let zero = if info.has { setupsheet::zero_position(x0, y0, x1, y1, 2.0) } else { "other" };
    let zero_text = if zero == "other" && info.has {
        tr(tx, "sheet.zero.other", &[("x", to_fixed(x0, 1)), ("y", to_fixed(y0, 1))])
    } else {
        tx.raw(&format!("sheet.zero.{zero}"))
    };
    let name = if drawing {
        match p.bed_entry(p.active).and_then(|b| b.get("piece")).filter(|v| truthy(Some(v))) {
            Some(pc) => format!("{} – {}", tx.raw("sim.currentDesign"), pc.get("name").map(js_string).unwrap_or_else(|| "undefined".into())),
            None => tx.raw("sim.currentDesign"),
        }
    } else {
        label
    };
    let title = tr(tx, "sheet.title", &[("name", name)]);
    let tools = if drawing {
        let (lib, shown) = shown_list(p, st, tx);
        tool_rows(p, st, tx, &lib, &shown, &[])
    } else {
        vec![]
    };
    let stock_text = match &setup {
        Some(s) if two.is_some() => tr(tx, "sheet.stockVal", &[("x", js_num(s.stock.w)), ("y", js_num(s.stock.h)), ("z", to_fixed(s.thickness, 2))]),
        _ => {
            let z = if thick != 0.0 && !thick.is_nan() { thick } else { deep };
            tr(tx, "sheet.stockVal", &[("x", js_num(sw)), ("y", js_num(sh)), ("z", to_fixed(z, 2))])
        }
    };
    let basis = tx.raw(&format!("sim.timeBasis.{source}"));
    let (cmax, cmin) = (info.prog.cut_max_z, info.prog.cut_min_z);
    let zero_z = tx.raw(if cmax <= 0.01 {
        "sheet.zeroZ.top"
    } else if cmin >= -0.01 {
        "sheet.zeroZ.bottom"
    } else {
        "sheet.zeroZ.other"
    });
    let mut zl = vec![];
    for s in list.iter().filter(|s| is_keep_out(s)) {
        let k = s.get("keepOut");
        let (h, mg) = keepout::keep_values(k.and_then(|k| k.get("height")), k.and_then(|k| k.get("margin")));
        zl.push(tr(tx, "sheet.zoneRow", &[("n", (zl.len() + 1).to_string()), ("h", js_num(h)), ("z", to_fixed(h + mg, 1))]));
    }
    let mut data = json!({
        "title": title, "date": date, "tools": tools, "toolsNote": tx.raw("sheet.toolsFromFile"), "stock": stock_text,
        "partSize": info.part_size, "time": info.time, "timeBasis": basis, "zero": zero_text, "zeroZ": zero_z,
        "wcs": tx.raw("sheet.wcsUnknown"), "ops": info.ops, "changes": info.changes, "warnings": warnings, "zones": zl, "svg": info.svg,
    });
    if !info.skin.is_empty() {
        data["skin"] = json!(info.skin);
    }
    if let Some((part, _)) = two {
        data["two"] = part;
    }
    if drawing {
        if let Some(a) = assembly_sheet(p, st, tx, issue) {
            data["assembly"] = a;
        }
    }
    Ok(data)
}

/// Texte sheet.* (keysWithPrefix + t) für sheetpage.rs
pub fn sheet_texts(tx: &Texts) -> sheetpage::Texts {
    sheetpage::Texts(tx.en_keys().into_iter().filter(|k| k.starts_with("sheet.")).map(|k| (k.to_string(), tx.raw(k))).collect())
}

/// Seite (ohne Kopf) und ganze Datei wie die App sie speichert
pub fn page(data: &Value, tx: &Texts) -> (String, String) {
    let d: sheetpage::Data = serde_json::from_value(data.clone()).unwrap_or_default();
    let body = sheetpage::html(&d, &sheet_texts(tx));
    let doc = sheetpage::document(&body, data["title"].as_str().unwrap_or(""));
    (body, doc)
}

pub struct SheetWin {
    data: Value,
    doc: String,
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(js_string).collect()).unwrap_or_default()
}

impl App {
    pub(crate) fn sheet_open(&mut self) {
        let st = Settings::load();
        let connected = self.link.connected();
        let m = Machine {
            settings: connected.then_some(&self.link.settings),
            firmware: self.link.firmware.as_deref(),
            mpos: self.link.mpos,
            wpos: self.link.wpos,
            home_lost: self.link.home_lost(),
        };
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let date = local_text(secs, &self.tx.lang);
        let loaded = self.runner.job.as_ref().map(|j| Loaded { lines: &j.lines, label: &j.name });
        match sheet_data(&self.project, &st, &self.tx, loaded, &m, &date) {
            Ok(data) => {
                let (_, doc) = page(&data, &self.tx);
                self.jw.sheet = Some(SheetWin { data, doc });
            }
            Err(msg) => self.log(msg),
        }
    }

    pub(crate) fn sheet_window(&mut self, ctx: &egui::Context) {
        let Some(w) = self.jw.sheet.take() else { return };
        let tx = &self.tx;
        let mut open = true;
        let (mut close, mut save, mut print) = (false, false, false);
        let d = &w.data;
        let s = |k: &str| d[k].as_str().unwrap_or("").to_string();
        crate::theme::window(s("title")).id(egui::Id::unique("nat-sheet")).open(&mut open).collapsible(false).default_width(640.0).default_height(620.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                print = ui.button(tx.t("sheet.print")).on_hover_text(tx.t("nat.sheet.printTip")).clicked();
                save = ui.button(tx.t("sheet.save")).clicked();
                close = ui.button(tx.t("sheet.close")).clicked();
            });
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| sheet_body(ui, tx, d));
        });
        let file_name = |p: &std::path::Path| p.display().to_string();
        if save {
            let dlg = crate::filedlg::FileDialog::new().set_title(self.tx.t("sheet.save")).add_filter("HTML", &["html"]).set_file_name("setup-sheet.html");
            if let Some(p) = dlg.save_file() {
                let m = match std::fs::write(&p, w.doc.as_bytes()) {
                    Ok(()) => self.tx.tv("sheet.saved", &[("p", file_name(&p))]),
                    Err(e) => self.tx.tv("sheet.saveFailed", &[("e", e.to_string())]),
                };
                self.log(m);
            }
        }
        if print {
            let p = print_dir().join("cnc-craft-setup-sheet.html");
            let r = std::fs::write(&p, w.doc.as_bytes()).map_err(|e| e.to_string()).and_then(|_| open_in_browser(&p));
            if let Err(e) = r {
                self.log(self.tx.tv("nat.sheet.browserErr", &[("e", e)]));
            }
        }
        if open && !close {
            self.jw.sheet = Some(w);
        }
    }
}

/// Inhalt des Fensters – dieselben Teile wie die Seite (sheetpage.rs html): normal, zweiseitig, Zusammenbau
fn sheet_body(ui: &mut egui::Ui, tx: &Texts, d: &Value) {
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    ui.label(RichText::new(s(d, "date")).color(MUTED));
    let row = |ui: &mut egui::Ui, k: &str, v: String| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(plain(k)).strong());
            ui.label(RichText::new(v).color(TEXT));
        });
    };
    let head = |ui: &mut egui::Ui, k: &str| {
        ui.add_space(6.0);
        ui.label(RichText::new(plain(k)).strong().size(14.0));
    };
    let tools = |ui: &mut egui::Ui, list: &Value, empty: String| {
        let l = list.as_array().cloned().unwrap_or_default();
        if l.is_empty() {
            ui.label(RichText::new(empty).color(MUTED));
        }
        for t in &l {
            let f = |k: &str| t.get(k).map(js_string).unwrap_or_default();
            ui.label(format!("{}  {}  ·  {}  ·  {}  ·  {}", f("no"), f("name"), f("dia"), f("type"), f("len")));
        }
    };
    let ops = |ui: &mut egui::Ui, list: &Value| {
        for o in list.as_array().cloned().unwrap_or_default() {
            let n = |k: &str| o.get(k).and_then(Value::as_f64).map(|v| to_fixed(v, if k == "depth" { 2 } else { 0 })).unwrap_or_else(|| "–".into());
            ui.label(format!("{}  ·  Z {}  ·  F {}", o.get("label").map(js_string).unwrap_or_default(), n("depth"), n("feed")));
        }
    };
    let changes = |ui: &mut egui::Ui, list: &Value| {
        let l = list.as_array().cloned().unwrap_or_default();
        if !l.is_empty() {
            head(ui, &tx.raw("sheet.changes"));
            for c in l {
                let f = |k: &str| c.get(k).map(js_string).unwrap_or_default();
                ui.label(format!("{}  {}", f("code"), f("note")));
            }
        }
    };
    let warnings = |ui: &mut egui::Ui, list: &Value| {
        let warn = strs(list);
        if !warn.is_empty() {
            head(ui, &tx.raw("sheet.warnings"));
            for x in warn {
                ui.label(RichText::new(plain(&x)).color(WARNING));
            }
        }
    };
    let zones = |ui: &mut egui::Ui| {
        let z = strs(&d["zones"]);
        if !z.is_empty() {
            head(ui, &tx.raw("sheet.zones"));
            for z in z {
                ui.label(z);
            }
        }
    };
    if let Some(w) = d.get("two").filter(|w| w.is_object()) {
        // zweiseitig: gemeinsame Einrichtung, Stifte, Schritte, dann je Seite ein Programm
        head(ui, &tx.raw("sheet.setup"));
        row(ui, &tx.raw("sheet.stock"), s(d, "stock"));
        for r in w["rows"].as_array().cloned().unwrap_or_default() {
            row(ui, &js_string(&r[0]), js_string(&r[1]));
        }
        row(ui, &tx.raw("sheet.wcs"), s(d, "wcs"));
        row(ui, &tx.raw("sheet.timeBasis"), s(d, "timeBasis"));
        let pins = w["pins"].as_array().cloned().unwrap_or_default();
        if !pins.is_empty() {
            head(ui, &tx.raw("sheet.two.pins"));
            for p in pins {
                ui.label(format!("{}   X {}   Y {}", js_string(&p["no"]), js_string(&p["x"]), js_string(&p["y"])));
            }
        }
        head(ui, &tx.raw("sheet.two.steps"));
        for (i, st) in strs(&w["steps"]).into_iter().enumerate() {
            ui.label(format!("{}. {}", i + 1, plain(&st)));
        }
        for sd in w["sides"].as_array().cloned().unwrap_or_default() {
            ui.add_space(4.0);
            ui.separator();
            ui.label(RichText::new(s(&sd, "name")).strong().size(15.0));
            row(ui, &tx.raw("sheet.part"), s(&sd, "partSize"));
            row(ui, &tx.raw("sheet.time"), s(&sd, "time"));
            if !s(&sd, "skin").is_empty() {
                row(ui, &tx.raw("sheet.skin"), s(&sd, "skin"));
            }
            head(ui, &tx.raw("sheet.tools"));
            tools(ui, &sd["tools"], "–".into());
            head(ui, &tx.raw("sheet.ops"));
            ops(ui, &sd["ops"]);
            changes(ui, &sd["changes"]);
            warnings(ui, &sd["warnings"]);
        }
        zones(ui);
        warnings(ui, &d["warnings"]);
    } else {
        head(ui, &tx.raw("sheet.tools"));
        tools(ui, &d["tools"], s(d, "toolsNote"));
        head(ui, &tx.raw("sheet.setup"));
        row(ui, &tx.raw("sheet.stock"), s(d, "stock"));
        if d.get("skin").is_some() {
            row(ui, &tx.raw("sheet.skin"), s(d, "skin"));
        }
        row(ui, &tx.raw("sheet.part"), s(d, "partSize"));
        row(ui, &tx.raw("sheet.zero"), s(d, "zero"));
        row(ui, &tx.raw("sheet.zeroZ"), s(d, "zeroZ"));
        row(ui, &tx.raw("sheet.wcs"), s(d, "wcs"));
        row(ui, &tx.raw("sheet.time"), format!("{} ({})", s(d, "time"), s(d, "timeBasis")));
        head(ui, &tx.raw("sheet.ops"));
        ops(ui, &d["ops"]);
        changes(ui, &d["changes"]);
        zones(ui);
        warnings(ui, &d["warnings"]);
    }
    if let Some(a) = d.get("assembly").filter(|a| a.is_object()) {
        // Zusammenbau der Stücke eines geteilten Teils
        ui.add_space(4.0);
        ui.separator();
        ui.label(RichText::new(s(a, "title")).strong().size(15.0));
        ui.label(plain(&s(a, "intro")));
        let hd = strs(&a["head"]);
        egui::Grid::new("sheet-asm").striped(true).num_columns(3).show(ui, |ui| {
            for h in &hd {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for r in a["rows"].as_array().cloned().unwrap_or_default() {
                for c in strs(&r) {
                    ui.label(c);
                }
                ui.end_row();
            }
        });
        ui.add_space(4.0);
        for (i, st) in strs(&a["steps"]).into_iter().enumerate() {
            ui.label(format!("{}. {}", i + 1, plain(&st)));
        }
        for n in strs(&a["notes"]) {
            ui.label(RichText::new(plain(&n)).color(WARNING));
        }
    }
}

/// Ordner für Seiten zum Drucken. Unter Linux läuft der Browser oft abgeschottet (Snap, Flatpak) und sieht /tmp nicht –
/// dort der Download-Ordner
pub(crate) fn print_dir() -> std::path::PathBuf {
    if cfg!(all(unix, not(target_os = "macos"))) { crate::bugwin::downloads() } else { std::env::temp_dir() }
}

/// eigene Datei im Standard-Browser öffnen (dort drucken)
pub(crate) fn open_in_browser(p: &std::path::Path) -> Result<(), String> {
    let mut c = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        // nicht über `cmd /c start`: ein & im Ordnernamen wäre dort ein neuer Befehl (wie open_url in a2.rs)
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    c.arg(p).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_like_the_app() {
        // 5. Januar 2026, 08:04:09 UTC
        let t = 1767600249;
        assert_eq!(date_text(t, "de"), "5.1.2026, 08:04:09");
        assert_eq!(date_text(t, "en"), "1/5/2026, 8:04:09 AM");
        assert_eq!(date_text(t, "fr"), "05/01/2026 08:04:09");
        assert_eq!(date_text(t, "es"), "5/1/2026, 8:04:09");
        assert_eq!(date_text(t, "pl"), "5.01.2026, 08:04:09");
        assert_eq!(date_text(t, "pt"), "05/01/2026, 08:04:09");
        assert_eq!(date_text(t, "cs"), "5. 1. 2026 8:04:09");
        assert_eq!(date_text(t, "tr"), "05.01.2026 08:04:09");
        assert_eq!(local_text(t, "nl"), date_text((t as i64 + crate::chrome::local_offset(t as i64)) as u64, "nl"));
        assert_eq!(fmt_time(59.4), "59 s");
        assert_eq!(fmt_time(3700.0), "1 h 02 min");
    }
}
