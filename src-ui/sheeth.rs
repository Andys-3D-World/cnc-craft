//! EINRICHTEBLATT: ABLAUF IN RUST – vorher src/ui/setupSheetDialog.ts.
//!
//! Sammelt, was auf das Blatt kommt (Werkzeuge, Bearbeitungen, Zeit, Nullpunkt, Bild, zweiseitig fräsen, Zusammenbau
//! geteilter Teile), lässt die Seite von sheetw.rs schreiben und legt sie über die App. Drucken gibt nur sie aus
//! (styles.css @media print), Speichern schreibt eine HTML-Datei. Programme werden nur gelesen, nichts wird gestartet.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::sheetpage;
use js_sys::{Array, Function, Math, Object, Promise, Set};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, spawn_local, JsFuture};

/// `String(v)` einer Zahl
fn js(v: f64) -> String {
    jstr(&v.into())
}
/// `v.toFixed(n)` (wirft wie JS, wenn v keine Zahl ist)
fn tf(v: &JsValue, n: u8) -> R<JsValue> {
    mc(v, "toFixed", &[n.into()])
}
fn f1(v: &JsValue) -> R<String> {
    Ok(js(jnum(&tf(v, 2)?)))
}
/// `Math.min(a, b)` / `Math.max(a, b)`
fn jmin(a: f64, b: f64) -> f64 {
    Math::min(a, b)
}
fn jmax(a: f64, b: f64) -> f64 {
    Math::max(a, b)
}
/// `a.filter(Boolean).join(sep)`
fn join_truthy(a: &[JsValue], sep: &str) -> R<JsValue> {
    let x: Array = a.iter().cloned().collect();
    mc(&mc(&x.into(), "filter", &[global_fn("Boolean").into()])?, "join", &[sep.into()])
}
fn global_fn(name: &str) -> Function {
    js_sys::Reflect::get(&js_sys::global(), &name.into())
        .unwrap_or(JsValue::UNDEFINED)
        .unchecked_into()
}
async fn wait(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}

fn fmt_time(s: f64) -> String {
    let m = Math::round(s / 60.0);
    if s < 60.0 {
        return format!("{} s", js(Math::round(s)));
    }
    if m >= 60.0 {
        let mm = js(m % 60.0);
        let mm = if mm.encode_utf16().count() < 2 { format!("0{mm}") } else { mm };
        format!("{} h {} min", js((m / 60.0).floor()), mm)
    } else {
        format!("{} min", js(m))
    }
}

/// Werkzeuge der Zeichnung (Laser: Ebenen, Plasma: Schnitte) – aus einer Datei: keine
fn tool_rows(g: &G, from_drawing: bool, list: &JsValue, extra: &[JsValue]) -> R<Array> {
    let rows = Array::new();
    if !from_drawing {
        return Ok(rows);
    }
    let mut shapes = vec![];
    for s in items(list)?.iter() {
        if !g.c("isKeepOut", &[s.clone()])?.is_truthy() && pget(&s, "type")? != JsValue::from("image") {
            shapes.push(s);
        }
    }
    let sh: Array = shapes.iter().cloned().collect();
    let mode = g.c("getMachineMode", &[])?;
    let dash = JsValue::from("–");
    if mode == JsValue::from("laser") {
        for (i, l) in items(&g.c("layersUsedBy", &[sh.into()])?)?.iter().enumerate() {
            let th = pget(&l, "thickness")?;
            let thick = if jnum(&th) > 0.0 {
                format!("{} mm", js(jnum(&tf(&th, 2)?))).into()
            } else {
                JsValue::from("")
            };
            rows.push(&obj(&[
                ("no", js((i + 1) as f64).into()),
                ("name", pget(&l, "name")?),
                ("dia", dash.clone()),
                ("type", join_truthy(&[pget(&l, "material")?, thick], " ")?),
                ("len", dash.clone()),
            ]));
        }
        return Ok(rows);
    }
    if mode == JsValue::from("plasma") {
        let seen = Set::new(&JsValue::UNDEFINED);
        for s in &shapes {
            let c = g.c("cutForShape", &[s.clone()])?;
            if !c.is_truthy() || seen.has(&c) {
                continue;
            }
            seen.add(&c);
            let kerf = pget(&c, "kerf")?;
            rows.push(&obj(&[
                ("no", js((rows.length() + 1) as f64).into()),
                ("name", pget(&c, "name")?),
                (
                    "dia",
                    if kerf.is_truthy() {
                        format!("{} mm", jstr(&kerf)).into()
                    } else {
                        dash.clone()
                    },
                ),
                ("type", "".into()),
                ("len", dash.clone()),
            ]));
        }
        return Ok(rows);
    }
    let seen = Set::new(&JsValue::UNDEFINED);
    let add = |tl: &JsValue| -> R<()> {
        if !tl.is_truthy() || seen.has(&pget(tl, "id")?) {
            return Ok(());
        }
        seen.add(&pget(tl, "id")?);
        let at = g.c("slotNumber", &[pget(tl, "id")?])?;
        let mut no = format!("T{}", jstr(&g.c("toolNumber", &[tl.clone()])?));
        if !at.is_null() {
            no += &format!(" · {}", jstr(&g.tw("mag.slotN", &[("n", at)])?));
        }
        let len = pget(tl, "length")?;
        rows.push(&obj(&[
            ("no", no.into()),
            ("name", pget(tl, "name")?),
            ("dia", format!("{} mm", jstr(&pget(tl, "diameter")?)).into()),
            ("type", g.c("t", &[format!("tl.type.{}", jstr(&pget(tl, "type")?)).into()])?),
            ("len", if len.is_truthy() { format!("{} mm", jstr(&len)).into() } else { dash.clone() }),
        ]));
        Ok(())
    };
    for s in &shapes {
        add(&g.c("toolForShape", &[s.clone()])?)?;
        for op in items(&g.c("extraOps", &[s.clone()])?)?.iter() {
            add(&g.c("getTool", &[pget(&op, "toolId")?])?)?;
        }
    }
    for x in extra {
        add(x)?;
    }
    Ok(rows)
}

/// Was das Blatt aus einem Programm liest: Rahmen der Schnitte, Bearbeitungen, Zeit, Bild
struct Info {
    prog: JsValue,
    motion: JsValue,
    has: bool,
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
    ops: JsValue,
    changes: JsValue,
    skin: String,
    skin_stock: f64,
    part_size: String,
    time: String,
    svg: JsValue,
}

fn f32s(v: &JsValue) -> Vec<f64> {
    v.dyn_ref::<js_sys::Float32Array>()
        .map(|a| a.to_vec().into_iter().map(f64::from).collect())
        .unwrap_or_default()
}

/// Wert aus dem Fenster als Rust-Daten; null/undefined = None
fn from_js<T: serde::de::DeserializeOwned>(v: &JsValue) -> R<Option<T>> {
    if v.is_null() || v.is_undefined() {
        return Ok(None);
    }
    serde_json::from_str(&stringify(v)?).map(Some).map_err(|e| terr(&e.to_string()))
}

async fn program_info(g: &G, lines: &JsValue, zones: &JsValue, marks: &JsValue) -> R<Info> {
    let motion = g.c("motionLimits", &[])?;
    let prog = g.c("parseGcodeProgram", &[lines.clone(), obj(&[("motion", motion.clone())])])?;
    let types: Vec<u8> = get(&prog, "type").dyn_ref::<js_sys::Uint8Array>().map(|a| a.to_vec()).unwrap_or_default();
    let cut = jnum(&g.v("MOVE_CUT"));
    let is_cut = move |i: usize| types.get(i).map(|&t| f64::from(t) == cut).unwrap_or(false);
    let (x0, y0, x1, y1) = (
        f32s(&get(&prog, "x0")),
        f32s(&get(&prog, "y0")),
        f32s(&get(&prog, "x1")),
        f32s(&get(&prog, "y1")),
    );
    let n = jnum(&get(&prog, "n"));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let at = |a: &Vec<f64>, i: usize| a.get(i).copied().unwrap_or(f64::NAN);
    let mut i = 0usize;
    while (i as f64) < n {
        if is_cut(i) {
            min_x = jmin(jmin(min_x, at(&x0, i)), at(&x1, i));
            max_x = jmax(jmax(max_x, at(&x0, i)), at(&x1, i));
            min_y = jmin(jmin(min_y, at(&y0, i)), at(&y1, i));
            max_y = jmax(jmax(max_y, at(&y0, i)), at(&y1, i));
        }
        i += 1;
    }
    let has = min_x != f64::INFINITY;
    // in der App liest Rust die Zeilen (setupsheet.rs, bis 200 000 Zeilen), sonst das Fenster
    let sum = if len(lines)? <= 200000.0 {
        let l2 = lines.clone();
        let g2 = G(g.0.clone());
        let ts = Closure::once_into_js(move || -> Result<JsValue, JsValue> { g2.c("summarizeJob", &[l2]) });
        let usable = Closure::<dyn Fn(JsValue) -> bool>::new(|r: JsValue| {
            let ok = |k: &str| !r.is_null() && !r.is_undefined() && Array::is_array(&get(&r, k));
            ok("ops") && ok("changes")
        })
        .into_js_value();
        let args = obj(&[("job", obj(&[("op", "summarize".into()), ("lines", lines.clone())]))]);
        wait(g.c("readInRust", &["setup_sheet_check".into(), args, ts, obj(&[("usable", usable)])])?).await?
    } else {
        g.c("summarizeJob", &[lines.clone()])?
    };
    let (ops, changes) = (pget(&sum, "ops")?, pget(&sum, "changes")?);
    // Zwiebelhaut (onionSkin.ts): steht im Programm – bleibt sie stehen, hängen die Teile nach dem Job noch daran
    let sk = g.c("skinInfo", &[lines.clone()])?;
    let (skin, skin_stock) = if sk.is_truthy() {
        let (h_min, h_max) = (pget(&sk, "hMin")?, pget(&sk, "hMax")?);
        let h: JsValue = if jnum(&h_max) - jnum(&h_min) > 0.005 {
            format!("{}–{}", jstr(&tf(&h_min, 2)?), jstr(&tf(&h_max, 2)?)).into()
        } else {
            tf(&h_max, 2)?
        };
        let (shapes, cutn) = (jnum(&pget(&sk, "shapes")?), jnum(&pget(&sk, "cut")?));
        let a = if shapes - cutn > 0.0 {
            g.tw("sheet.skinStay", &[("n", (shapes - cutn).into()), ("h", h.clone())])?
        } else {
            "".into()
        };
        let b = if cutn > 0.0 {
            g.tw("sheet.skinCut", &[("n", jmin(cutn, shapes).into()), ("h", h)])?
        } else {
            "".into()
        };
        (jstr(&join_truthy(&[a, b], " · ")?), jnum(&pget(&sk, "stock")?))
    } else {
        (String::new(), 0.0)
    };
    let fx1 = |v: f64| -> R<String> { Ok(jstr(&tf(&v.into(), 1)?)) };
    let part_size = if has {
        format!("{} × {} mm", fx1(max_x - min_x)?, fx1(max_y - min_y)?)
    } else {
        "–".into()
    };
    let time = format!("~ {}", fmt_time(jnum(&get(&prog, "totalTime"))));
    let segs: Vec<[f64; 4]> = (0..n as usize)
        .filter(|&i| is_cut(i))
        .map(|i| [at(&x0, i), at(&y0, i), at(&x1, i), at(&y1, i)])
        .collect();
    let zones: Vec<sheetpage::Zone> = from_js(zones)?.unwrap_or_default();
    let marks: Option<sheetpage::Marks> = from_js(marks)?;
    let svg: JsValue = sheetpage::job_svg(&segs, &zones, 6000.0, marks.as_ref()).into();
    Ok(Info {
        prog,
        motion,
        has,
        min_x,
        min_y,
        max_x,
        max_y,
        ops,
        changes,
        skin,
        skin_stock,
        part_size,
        time,
        svg,
    })
}

/// Zweiseitig fräsen: gemeinsame Einrichtung, Schritte am Tisch und je Seite ein Programm (None = geht nicht)
async fn two_sided_sheet(g: &G, two: &JsValue, log: &JsValue) -> R<Option<(JsValue, Array)>> {
    let lr = pget(two, "flip")? == JsValue::from("lr");
    let turn = g.t(if lr { "two.turnLr" } else { "two.turnFb" })?;
    let sides = Array::new();
    let common = Set::new(&JsValue::UNDEFINED);
    let shared = Set::new(&JsValue::UNDEFINED);
    for w in items(&g.c("pinWarnings", &[two.clone()])?)?
        .iter()
        .chain(items(&g.c("depthWarnings", &[two.clone()])?)?.iter())
    {
        shared.add(&w);
    }
    let line = g.c("flipLine", &[two.clone()])?;
    if !line.is_truthy() {
        return Err(terr("flipLine: no answer from Rust"));
    }
    let mut none = JsValue::from("");
    let pins_on = pget(two, "pinsOn")?.is_truthy();
    for side in ["front", "back"] {
        let res = wait(g.c(
            "generateGcodeFull",
            &[pget(&g.v("state"), "shapes")?, obj(&[("side", side.into()), ("preview", true.into())])],
        )?)
        .await?;
        let gc = pget(&res, "gcode")?;
        none = pget(&res, "none")?;
        let name = g.tw(if side == "front" { "sheet.two.front" } else { "sheet.two.back" }, &[("turn", turn.clone())])?;
        if !gc.is_truthy() {
            let e = || JsValue::from(Array::new());
            sides.push(&obj(&[
                ("name", name),
                ("time", "–".into()),
                ("partSize", "–".into()),
                ("tools", e()),
                ("ops", e()),
                ("changes", e()),
                ("warnings", Array::of1(&pget(&res, "none")?).into()),
                ("svg", "".into()),
            ]));
            continue;
        }
        let lines = mc(&gc, "split", &["\n".into()])?;
        // Warnungen zu Stiften und Tiefen gelten für beide Seiten – nur einmal unten nennen
        let own = Array::new();
        for w in items(&pget(&res, "warnings")?)?.iter().chain(items(&pget(&res, "notes")?)?.iter()) {
            if shared.has(&w) {
                common.add(&w);
            } else {
                own.push(&w);
            }
        }
        for w in items(&g.c("limitReport", &[lines.clone()])?)?.iter() {
            own.push(&w);
        }
        let pins = Array::new();
        if pins_on {
            let r = jnum(&pget(two, "pinDia")?) / 2.0;
            for p in items(&pget(two, "pins")?)?.iter() {
                let p = if side == "back" { g.c("mirrorPoint", &[p, two.clone()])? } else { p };
                pins.push(&obj(&[("x", pget(&p, "x")?), ("y", pget(&p, "y")?), ("r", r.into())]));
            }
        }
        let list = g.c("sideShapes", &[side.into()])?;
        let zones = g.c("zonesFromShapes", &[list.clone()])?;
        let marks = obj(&[("rect", pget(two, "stock")?), ("line", line.clone()), ("pins", pins.into())]);
        let info = program_info(g, &lines, &zones, &marks).await?;
        let extra = if side == "front" && pins_on {
            vec![g.c("pinTool", &[two.clone()])?]
        } else {
            vec![]
        };
        let tools = tool_rows(g, true, &list, &extra)?;
        sides.push(&obj(&[
            ("name", name),
            ("time", info.time.into()),
            ("partSize", info.part_size.into()),
            ("ops", info.ops),
            ("changes", info.changes),
            ("warnings", own.into()),
            ("svg", info.svg),
            ("skin", info.skin.into()),
            ("tools", tools.into()),
        ]));
    }
    if sides.iter().all(|sd| !get(&sd, "svg").is_truthy()) {
        fcall(log, &JsValue::NULL, &[none], "log")?;
        return Ok(None);
    }
    let st = pget(two, "stock")?;
    let spoil = pget(two, "zRef")? == JsValue::from("spoil");
    let th = pget(two, "thickness")?;
    let (pin_dia, pin_depth) = (pget(two, "pinDia")?, pget(two, "pinDepth")?);
    let np = len(&pget(two, "pins")?)?;
    let row = |a: JsValue, b: JsValue| JsValue::from(Array::of2(&a, &b));
    let rows: Array = [
        row(g.t("sheet.two.turn")?, g.t(if lr { "sheet.two.turnLr" } else { "sheet.two.turnFb" })?),
        row(
            g.t("sheet.two.corner")?,
            g.tw(
                "sheet.two.cornerVal",
                &[("x", f1(&pget(&st, "x")?)?.into()), ("y", f1(&pget(&st, "y")?)?.into())],
            )?,
        ),
        row(g.t("sheet.zero")?, g.t("sheet.two.zeroXY")?),
        row(
            g.t("sheet.zeroZ")?,
            g.tw(if spoil { "sheet.two.zSpoil" } else { "sheet.two.zTop" }, &[("t", f1(&th)?.into())])?,
        ),
        row(
            g.t("sheet.two.pinRow")?,
            if pins_on {
                g.tw(
                    "sheet.two.pinVal",
                    &[
                        ("n", np.into()),
                        ("d", f1(&pin_dia)?.into()),
                        ("z", f1(&pin_depth)?.into()),
                        ("total", f1(&(jnum(&th) + jnum(&pin_depth)).into())?.into()),
                    ],
                )?
            } else {
                g.t("sheet.two.pinNone")?
            },
        ),
    ]
    .into_iter()
    .collect();
    let steps: Array = [
        g.tw(
            "sheet.two.s1",
            &[
                ("w", f1(&pget(&st, "w")?)?.into()),
                ("h", f1(&pget(&st, "h")?)?.into()),
                ("t", f1(&th)?.into()),
                ("x", f1(&pget(&st, "x")?)?.into()),
                ("y", f1(&pget(&st, "y")?)?.into()),
            ],
        )?,
        g.tw(if spoil { "sheet.two.s2Spoil" } else { "sheet.two.s2Top" }, &[("t", f1(&th)?.into())])?,
        g.tw(
            if pins_on { "sheet.two.s3" } else { "sheet.two.s3NoPins" },
            &[("n", np.into()), ("d", f1(&pin_dia)?.into())],
        )?,
        g.tw(
            if pins_on { "sheet.two.s4" } else { "sheet.two.s4NoPins" },
            &[("n", np.into()), ("d", f1(&pin_dia)?.into()), ("turn", turn.clone())],
        )?,
        g.tw(if spoil { "sheet.two.s5Spoil" } else { "sheet.two.s5Top" }, &[("t", f1(&th)?.into())])?,
        g.t("sheet.two.s6")?,
    ]
    .into_iter()
    .collect();
    let pins = Array::new();
    if pins_on {
        for (i, p) in items(&pget(two, "pins")?)?.iter().enumerate() {
            pins.push(&obj(&[
                ("no", js((i + 1) as f64).into()),
                ("x", f1(&pget(&p, "x")?)?.into()),
                ("y", f1(&pget(&p, "y")?)?.into()),
            ]));
        }
    }
    let part = obj(&[("rows", rows.into()), ("steps", steps.into()), ("sides", sides.into()), ("pins", pins.into())]);
    Ok(Some((part, Array::from(&common))))
}

/// Großes Teil teilen: Seite „Zusammenbau“ für das Original-Bett und für jedes Stück-Bett (None = keine Fugen)
fn assembly_sheet(g: &G) -> R<Option<JsValue>> {
    let sp = g.c("splitOfBed", &[])?;
    if !sp.is_truthy() {
        return Ok(None);
    }
    let r = g.c("computeSplit", &[pget(&sp, "shapes")?, pget(&sp, "setup")?])?;
    let pieces = items(&pget(&r, "pieces")?)?;
    if pieces.length() == 0 {
        return Ok(None);
    }
    let seams = items(&pget(&r, "seams")?)?;
    let by_axis = |ax: &str| -> R<JsValue> {
        let ax = JsValue::from(ax);
        let f: Array = seams.iter().filter(|l| get(&get(l, "seam"), "axis") == ax).collect();
        let cmp =
            Closure::<dyn Fn(JsValue, JsValue) -> f64>::new(|a: JsValue, b: JsValue| jnum(&get(&get(&a, "seam"), "pos")) - jnum(&get(&get(&b, "seam"), "pos")));
        let out = mc(&f.into(), "sort", &[cmp.as_ref().clone()])?;
        Ok(out)
    };
    let (xs, ys) = (by_axis("x")?, by_axis("y")?);
    let joints_of = |name: &JsValue| -> R<JsValue> {
        // welche Fugen an diesem Stück liegen und wie sie verbunden sind
        let pc = pieces.iter().find(|p| get(p, "name") == *name).unwrap_or(JsValue::UNDEFINED);
        let (col, row) = (jnum(&pget(&pc, "col")?), jnum(&pget(&pc, "row")?));
        let yl = len(&ys)?;
        let idx = |a: &JsValue, i: f64| js_sys::Reflect::get(a, &i.into()).unwrap_or(JsValue::UNDEFINED);
        let near = [idx(&xs, col - 1.0), idx(&xs, col), idx(&ys, yl - row - 1.0), idx(&ys, yl - row)];
        let seen = Set::new(&JsValue::UNDEFINED);
        for l in near.iter().filter(|l| l.is_truthy()) {
            let k = if jnum(&pget(&pget(l, "feats")?, "length")?) != 0.0 && !jnum(&pget(&pget(l, "feats")?, "length")?).is_nan() {
                format!("seam.joint.{}", jstr(&pget(&pget(l, "seam")?, "joint")?))
            } else {
                "seam.joint.butt".to_string()
            };
            seen.add(&g.c("t", &[k.into()])?);
        }
        let a = Array::from(&seen);
        let j = jstr(&a.join(", "));
        Ok(if j.is_empty() { "–".into() } else { j.into() })
    };
    let kind = pget(&r, "kind")?;
    let notes = Array::new();
    for i in items(&pget(&r, "issues")?)?.iter() {
        if pget(&i, "code")? != JsValue::from("noFit") {
            notes.push(&g.c("issueText", &[i, kind.clone()])?);
        }
    }
    if pget(&sp, "stale")?.is_truthy() {
        notes.unshift(&g.t("sheet.asm.stale")?);
    }
    let mut clear = 0.0;
    for l in seams.iter() {
        clear = jmax(clear, jnum(&pget(&pget(&l, "profile")?, "c")?));
    }
    let piece = pget(&sp, "piece")?;
    let plasma = kind == JsValue::from("plasma");
    let title = g.t("sheet.asm.title")?;
    let intro = g.tw(
        if piece.is_truthy() { "sheet.asm.introPiece" } else { "sheet.asm.intro" },
        &[
            ("name", if piece.is_null() || piece.is_undefined() { "".into() } else { piece.clone() }),
            ("n", pieces.length().into()),
        ],
    )?;
    let ps = Array::new();
    for p in pieces.iter() {
        ps.push(&obj(&[("name", pget(&p, "name")?), ("region", pget(&p, "region")?)]));
    }
    let ps: Vec<sheetpage::AsmPiece> = from_js(&ps.into())?.unwrap_or_default();
    let svg: JsValue = sheetpage::assembly_svg(&ps, piece.as_string().as_deref()).into();
    let head: Array = [g.t("sheet.asm.piece")?, g.t("sheet.asm.size")?, g.t("sheet.asm.joints")?]
        .into_iter()
        .collect();
    let rows = Array::new();
    for p in pieces.iter() {
        let ex = pget(&p, "extent")?;
        let size: JsValue = if ex.is_truthy() {
            let w = jnum(&pget(&ex, "maxX")?) - jnum(&pget(&ex, "minX")?);
            let h = jnum(&pget(&ex, "maxY")?) - jnum(&pget(&ex, "minY")?);
            format!(
                "{} × {}",
                jstr(&g.c("fmtLenU", &[w.into(), 1.into()])?),
                jstr(&g.c("fmtLenU", &[h.into(), 1.into()])?)
            )
            .into()
        } else {
            "–".into()
        };
        let name = pget(&p, "name")?;
        let row: Array = [name.clone(), size, joints_of(&name)?].into_iter().collect();
        rows.push(&row);
    }
    let steps: Array = [
        g.t("sheet.asm.s1")?,
        g.tw(
            if plasma { "sheet.asm.s2Plasma" } else { "sheet.asm.s2" },
            &[("g", g.c("fmtLenU", &[(2.0 * clear).into(), 2.into()])?)],
        )?,
        g.t(if plasma { "sheet.asm.s3Plasma" } else { "sheet.asm.s3" })?,
    ]
    .into_iter()
    .collect();
    Ok(Some(obj(&[
        ("title", title),
        ("intro", intro),
        ("svg", svg),
        ("head", head.into()),
        ("rows", rows.into()),
        ("steps", steps.into()),
        ("notes", notes.into()),
    ])))
}

async fn open(g: G, log: JsValue) -> R<()> {
    let say = |m: JsValue| fcall(&log, &JsValue::NULL, &[m], "log");
    let ss = g.v("streamState");
    let state = g.v("state");
    let from_file = len(&pget(&ss, "loadedLines")?)? > 0.0;
    let warnings: Array;
    let lines: JsValue;
    // Zweiseitig fräsen: ein Blatt für beide Seiten – aus der Zeichnung, auch wenn schon ein Job einer Seite geladen ist
    let two_setup = g.c("activeSetup", &[])?;
    let two = if two_setup.is_truthy() {
        two_sided_sheet(&g, &two_setup, &log).await?
    } else {
        None
    };
    if two_setup.is_truthy() && two.is_none() {
        return Ok(());
    }
    if let Some((_, w)) = &two {
        lines = Array::new().into();
        warnings = w.clone();
    } else if from_file {
        lines = pget(&ss, "loadedLines")?;
        warnings = Array::new();
    } else {
        let res = wait(g.c("generateGcodeFull", &[pget(&state, "shapes")?, obj(&[("preview", true.into())])])?).await?;
        let gc = pget(&res, "gcode")?;
        if !gc.is_truthy() {
            say(pget(&res, "none")?)?;
            return Ok(());
        }
        lines = mc(&gc, "split", &["\n".into()])?;
        warnings = items(&pget(&res, "warnings")?)?.concat(&items(&pget(&res, "notes")?)?);
    }
    let drawing = !from_file || two.is_some();
    let zones = if drawing {
        g.c("zonesFromShapes", &[pget(&state, "shapes")?])?
    } else {
        Array::new().into()
    };
    let info = program_info(&g, &lines, &zones, &JsValue::UNDEFINED).await?;
    let prog = &info.prog;
    let st = g.c("getStock", &[])?;
    // mit Zwiebelhaut ist das Material dicker als der tiefste Schnitt
    let deep = jmax(jmax(0.0, -jnum(&pget(prog, "cutMinZ")?)), info.skin_stock);
    if two.is_none() {
        for w in items(&g.c("limitReport", &[lines.clone()])?)?.iter() {
            warnings.push(&w);
        }
    }
    let (min_x, min_y, max_x, max_y) = (info.min_x, info.min_y, info.max_x, info.max_y);
    let zero = if info.has {
        let g2 = G(g.0.clone());
        let ts = Closure::once_into_js(move || -> Result<JsValue, JsValue> {
            g2.c(
                "zeroPosition",
                &[obj(&[
                    ("minX", min_x.into()),
                    ("minY", min_y.into()),
                    ("maxX", max_x.into()),
                    ("maxY", max_y.into()),
                ])],
            )
        });
        let usable = Closure::<dyn Fn(JsValue) -> bool>::new(|r: JsValue| r.is_string()).into_js_value();
        let args = obj(&[(
            "job",
            obj(&[
                ("op", "zero".into()),
                ("minX", min_x.into()),
                ("minY", min_y.into()),
                ("maxX", max_x.into()),
                ("maxY", max_y.into()),
            ]),
        )]);
        wait(g.c("readInRust", &["setup_sheet_check".into(), args, ts, obj(&[("usable", usable)])])?).await?
    } else {
        "other".into()
    };
    let zero_text = if zero == JsValue::from("other") && info.has {
        g.tw("sheet.zero.other", &[("x", tf(&min_x.into(), 1)?), ("y", tf(&min_y.into(), 1)?)])?
    } else {
        g.c("t", &[format!("sheet.zero.{}", jstr(&zero)).into()])?
    };
    let name = if drawing {
        let bp = g.c("bedPiece", &[])?;
        if bp.is_truthy() {
            let bp2 = g.c("bedPiece", &[])?;
            format!("{} – {}", jstr(&g.t("sim.currentDesign")?), jstr(&pget(&bp2, "name")?)).into()
        } else {
            g.t("sim.currentDesign")?
        }
    } else {
        pget(&ss, "label")?
    };
    let title = g.tw("sheet.title", &[("name", name)])?;
    let date = js_sys::Date::new_0().to_locale_string(&jstr(&g.c("currentLanguage", &[])?), &JsValue::UNDEFINED);
    let tools = tool_rows(&g, drawing, &pget(&state, "shapes")?, &[])?;
    let stock = if two.is_some() && two_setup.is_truthy() {
        let s = pget(&two_setup, "stock")?;
        g.tw(
            "sheet.stockVal",
            &[("x", pget(&s, "w")?), ("y", pget(&s, "h")?), ("z", tf(&pget(&two_setup, "thickness")?, 2)?)],
        )?
    } else {
        let th = pget(&st, "thick")?;
        let z = if th.is_truthy() { th } else { deep.into() };
        g.tw("sheet.stockVal", &[("x", pget(&st, "w")?), ("y", pget(&st, "h")?), ("z", tf(&z, 2)?)])?
    };
    let src = pget(&info.motion, "source")?;
    let basis = g.c(
        "t",
        &[format!("sim.timeBasis.{}", if src.is_truthy() { jstr(&src) } else { "default".into() }).into()],
    )?;
    let (cmax, cmin) = (jnum(&pget(prog, "cutMaxZ")?), jnum(&pget(prog, "cutMinZ")?));
    let zero_z = g.t(if cmax <= 0.01 {
        "sheet.zeroZ.top"
    } else if cmin >= -0.01 {
        "sheet.zeroZ.bottom"
    } else {
        "sheet.zeroZ.other"
    })?;
    let m = g.v("machine");
    let wcs = if pget(&m, "connected")?.is_truthy() && pget(&m, "wcs")?.is_truthy() {
        pget(&m, "wcs")?
    } else {
        g.t("sheet.wcsUnknown")?
    };
    let zl = Array::new();
    let mut i = 0;
    for s in items(&pget(&state, "shapes")?)?.iter() {
        if !g.c("isKeepOut", &[s.clone()])?.is_truthy() {
            continue;
        }
        i += 1;
        let v = g.c("keepValues", &[s])?;
        let (hh, mg) = (pget(&v, "height")?, pget(&v, "margin")?);
        zl.push(&g.tw(
            "sheet.zoneRow",
            &[("n", i.into()), ("h", hh.clone()), ("z", tf(&(jnum(&hh) + jnum(&mg)).into(), 1)?)],
        )?);
    }
    let data = obj(&[
        ("title", title.clone()),
        ("date", date.into()),
        ("tools", tools.into()),
        ("toolsNote", g.t("sheet.toolsFromFile")?),
        ("stock", stock),
        ("partSize", info.part_size.clone().into()),
        ("time", info.time.clone().into()),
        ("timeBasis", basis),
        ("zero", zero_text),
        ("zeroZ", zero_z),
        ("wcs", wcs),
        ("ops", info.ops.clone()),
        ("changes", info.changes.clone()),
        ("warnings", warnings.into()),
        ("zones", zl.into()),
        ("svg", info.svg.clone()),
    ]);
    if !info.skin.is_empty() {
        set(&data, "skin", info.skin.clone());
    }
    if let Some((part, _)) = &two {
        set(&data, "two", part.clone());
    }
    if drawing {
        if let Some(a) = assembly_sheet(&g)? {
            set(&data, "assembly", a);
        }
    }
    // Rust schreibt die Seite (sheet_html) und zeichnet das Fenster
    let keys = g.c("keysWithPrefix", &["sheet.".into()])?;
    let tx = Object::new();
    for k in items(&keys)?.iter() {
        let _ = js_sys::Reflect::set(&tx, &k, &g.c("t", &[k.clone()])?);
    }
    let body = crate::sheetw::sheet_html(&stringify(&data)?, &stringify(&tx.into())?)?;

    let doc = web_sys::window().and_then(|w| w.document()).ok_or_else(|| terr("no document"))?;
    if let Some(e) = doc.get_element_by_id("setup-sheet-overlay") {
        e.remove();
    }
    let ov: web_sys::HtmlElement = doc.create_element("div")?.unchecked_into();
    ov.set_id("setup-sheet-overlay");
    // direkt unter body: beim Drucken blendet styles.css alles andere aus
    doc.body().ok_or_else(|| terr("no body"))?.append_child(&ov)?;
    let bar = vec![jstr(&g.t("sheet.print")?), jstr(&g.t("sheet.save")?), jstr(&g.t("sheet.close")?)];
    crate::sheetw::mount_setup_sheet(ov.clone(), bar, body.clone());
    let on_key: std::rc::Rc<std::cell::RefCell<JsValue>> = Default::default();
    let close = {
        let (ov, on_key, doc) = (ov.clone(), on_key.clone(), doc.clone());
        move || {
            ov.remove();
            let f = on_key.borrow().clone();
            let _ = doc.remove_event_listener_with_callback_and_bool("keydown", f.unchecked_ref(), true);
        }
    };
    let close = std::rc::Rc::new(close);
    let c2 = close.clone();
    let key = Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
        if e.key() == "Escape" {
            e.prevent_default();
            e.stop_propagation();
            c2();
        }
    })
    .into_js_value();
    *on_key.borrow_mut() = key.clone();
    doc.add_event_listener_with_callback_and_bool("keydown", key.unchecked_ref(), true)?;
    let btn = |id: &str| -> R<JsValue> {
        let e = ov.query_selector(&format!("#{id}"))?.ok_or_else(|| terr(&format!("#{id} missing")))?;
        Ok(e.into())
    };
    let c3 = close.clone();
    set(&btn("sheet-close")?, "onclick", Closure::<dyn Fn()>::new(move || c3()).into_js_value());
    set(
        &btn("sheet-print")?,
        "onclick",
        Closure::<dyn Fn()>::new(|| {
            if let Some(w) = web_sys::window() {
                let _ = w.print();
            }
        })
        .into_js_value(),
    );
    let host = g.0.clone();
    set(
        &btn("sheet-save")?,
        "onclick",
        Closure::<dyn Fn()>::new(move || {
            let (g, log, body, title) = (G(host.clone()), log.clone(), body.clone(), title.clone());
            spawn_local(async move {
                let say = |m: JsValue| {
                    let _ = fcall(&log, &JsValue::NULL, &[m], "log");
                };
                let r: R<()> = async {
                    let opts = obj(&[
                        ("title", g.t("sheet.save")?),
                        ("defaultPath", "setup-sheet.html".into()),
                        (
                            "filters",
                            Array::of1(&obj(&[("name", "HTML".into()), ("extensions", Array::of1(&"html".into()).into())])).into(),
                        ),
                    ]);
                    let path = wait(g.c("save", &[opts])?).await?;
                    if !path.is_truthy() {
                        return Ok(());
                    }
                    let html = sheetpage::document(&body, &jstr(&title));
                    let bytes = js_sys::Uint8Array::from(html.as_bytes());
                    wait(g.c("writeFile", &[path.clone(), bytes.into()])?).await?;
                    say(g.tw("sheet.saved", &[("p", path)])?);
                    Ok(())
                }
                .await;
                if let Err(e) = r {
                    if let Ok(m) = g.tw("sheet.saveFailed", &[("e", jstr(&e).into())]) {
                        say(m);
                    }
                }
            });
        })
        .into_js_value(),
    );
    Ok(())
}

/// Einrichteblatt öffnen. host: siehe src/ui/setupSheetDialog.ts, log: Meldung in die Konsole
#[wasm_bindgen]
pub fn setup_sheet_open(host: JsValue, log: JsValue) -> Promise {
    future_to_promise(async move {
        open(G(host), log).await?;
        Ok(JsValue::UNDEFINED)
    })
}
