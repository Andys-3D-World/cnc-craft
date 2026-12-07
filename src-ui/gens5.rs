//! GENERATOR-KLEBER IN RUST, TEIL 5 – vorher src/editor/{puzzle,birthLetter}Gen.ts:
//! gespeicherte Werte lesen, Texte, Fenster öffnen (Bilder laden, Schrift nachzeichnen, Datum in der Sprache) und „Aufs Bett“.
//! Die Fenster selbst sind pz.rs und birth.rs. Bilder (Dateiinhalt) bleiben hier im Speicher, das Fenster bekommt nur Name,
//! Seitenverhältnis und Vorschau.
use crate::edcmd::{doc, jnum, jstr};
use crate::fixw::{get, obj};
use crate::gens1::{ks, load_with};
use crate::gglue::*;
use js_sys::{Array, Function, Math, Promise, Reflect, Uint8Array, JSON};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

async fn wait(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
fn nothing(v: &JsValue) -> bool {
    v.is_null() || v.is_undefined()
}
/// Datei-Auswahl öffnen; `on(file)` nur, wenn eine Datei gewählt wurde
fn pick_file(accept: &str, on: impl Fn(JsValue) + 'static) -> R<()> {
    let inp = mc(&doc(), "createElement", &["input".into()])?;
    set(&inp, "type", "file");
    set(&inp, "accept", accept);
    let inp2 = inp.clone();
    let cl = Closure::<dyn FnMut()>::new(move || {
        let files = get(&inp2, "files");
        let f = if nothing(&files) { JsValue::UNDEFINED } else { Reflect::get(&files, &0.into()).unwrap_or(JsValue::UNDEFINED) };
        if f.is_truthy() {
            on(f);
        }
    });
    set(&inp, "onchange", cl.into_js_value());
    mc(&inp, "click", &[])?;
    Ok(())
}
/// Bild aus einer Datei lesen: `{name, bytes, ratio, src}` (Name auf `max` Zeichen gekürzt, wenn angegeben)
async fn read_picture(g: &G, f: &JsValue, max: Option<u32>) -> R<JsValue> {
    let bytes = Uint8Array::new(&wait(mc(f, "arrayBuffer", &[])?).await?);
    let name = pget(f, "name")?;
    let probe = wait(g.c("createImageShape", &[name.clone(), bytes.clone().into(), 100.into(), 0.into(), 0.into()])?).await?;
    let img = pget(&probe, "img")?;
    let ratio = jnum(&pget(&img, "ph")?) / jnum(&pget(&img, "pw")?);
    let name = match max {
        Some(n) => mc(&name, "slice", &[0.into(), n.into()])?,
        None => name,
    };
    Ok(obj(&[("name", name), ("bytes", bytes.into()), ("ratio", ratio.into()), ("src", pget(&img, "src")?)]))
}
/// `{name, ratio, src}` – was das Fenster von einem Bild wissen darf
fn pic_info(p: &JsValue) -> R<JsValue> {
    Ok(obj(&[("name", pget(p, "name")?), ("ratio", pget(p, "ratio")?), ("src", pget(p, "src")?)]))
}
fn fill_layer(g: &G) -> R<JsValue> {
    Ok(items(&g.c("getLayers", &[])?)?.iter().find(|x| get(x, "mode") == JsValue::from("fill")).unwrap_or(JsValue::UNDEFINED))
}

// ===================================================================== Puzzle (puzzleGen.ts)

const PZ_KEY: &str = "cnc_craft_puzzle";
fn pz_def() -> JsValue {
    defobj(&[
        ("w", 200.into()),
        ("h", 150.into()),
        ("cols", 8.into()),
        ("rows", 6.into()),
        ("shape", "rect".into()),
        ("tab", 100.into()),
        ("jitter", 50.into()),
        ("seed", 1.into()),
        ("over", true.into()),
        ("clip", true.into()),
    ])
}
fn pz_load(g: &G) -> JsValue {
    load_with(g, PZ_KEY, pz_def, |s, o| {
        take_nums(s, o, &["w", "h", "cols", "rows", "tab", "jitter", "seed"], false)?;
        g.take_enum(s, o, "shape", "PUZZLE_SHAPES")?;
        take_bool(s, o, "over")?;
        take_bool(s, o, "clip")
    })
}
fn pz_texts(g: &G) -> R<String> {
    let mut k = ks(&[
        "pz.title", "pz.desc", "pz.load", "pz.over", "pz.clip", "pz.clipTip", "pz.w", "pz.h", "pz.shape", "pz.cols", "pz.rows", "pz.tab", "pz.jitter", "pz.dice", "pz.info",
        "pz.hint", "pz.hintSel", "pz.create", "dlg.cancel",
    ]);
    k.extend(g.keys_of("PUZZLE_SHAPES", "pz.shape."));
    g.texts(&k, "puzzle")
}
/// Auswahl beim Öffnen: Größe und Lage (mm), ein einzelnes ungedrehtes Bild für die Vorschau, genau ein Bild für die Maske
fn sel_info(g: &G, sb: &JsValue, shapes: &JsValue) -> R<(JsValue, JsValue, JsValue)> {
    let k = g.mm();
    let n = |key: &str| -> R<f64> { Ok(jnum(&pget(sb, key)?)) };
    let sel = if sb.is_truthy() && n("maxX")? - n("minX")? > 2.0 && n("maxY")? - n("minY")? > 2.0 {
        obj(&[
            ("x", (n("minX")? / k).into()),
            ("y", (n("minY")? / k).into()),
            ("w", ((n("maxX")? - n("minX")?) / k).into()),
            ("h", ((n("maxY")? - n("minY")?) / k).into()),
        ])
    } else {
        JsValue::NULL
    };
    let list = items(shapes)?;
    let is_img = |s: &JsValue| get(s, "type") == JsValue::from("image");
    let mut img = JsValue::NULL;
    if list.length() == 1 {
        let s0 = list.get(0);
        if is_img(&s0) {
            let im = pget(&s0, "img")?;
            if !nothing(&im) && pget(&im, "src")?.is_truthy() {
                let pts = pget(&s0, "points")?;
                let (a, b) = (jnum(&pget(&at(&pts, 0)?, "y")?), jnum(&pget(&at(&pts, 1)?, "y")?));
                if Math::abs(a - b) < 1e-6 {
                    img = s0;
                }
            }
        }
    }
    let imgs: Vec<JsValue> = list.iter().filter(is_img).collect();
    let sel_img = if imgs.len() == 1 { imgs[0].clone() } else { JsValue::NULL };
    Ok((sel, img, sel_img))
}
/// „puzzle-“ + 8 Zeichen Zufall (Math.random in 36er-Schrift, wie vorher)
fn rand_id() -> R<String> {
    let s = jstr(&mc(&Math::random().into(), "toString", &[36.into()])?);
    Ok(format!("puzzle-{}", s.chars().skip(2).take(8).collect::<String>()))
}
/// Werte merken und das Puzzle einfügen (Linien auf die Schnitt-Ebene, Bild mit Maske).
/// `fresh`: das Bild wurde in diesem Fenster neu geladen – dann kommt danach wie beim Bild-Import das Gravur-Fenster
#[allow(clippy::too_many_arguments)]
async fn pz_insert(g: &G, p: &JsValue, r: &JsValue, o: &JsValue, sel: &JsValue, sel_img: &JsValue, loaded: &JsValue, fresh: bool, lg: &JsValue, dn: &JsValue) -> R<()> {
    let over = pget(p, "over")?.is_truthy();
    let use_sel = over && sel.is_truthy();
    let (w, h) = if use_sel { (pget(o, "w")?, pget(o, "h")?) } else { (pget(p, "w")?, pget(p, "h")?) };
    g.save(PZ_KEY, &spread_with(p, &[("w", w), ("h", h)]))?;
    let (bw, bh) = g.bed()?;
    let (x0, y0) = if use_sel {
        (jnum(&pget(sel, "x")?), jnum(&pget(sel, "y")?))
    } else {
        ((bw - jnum(&pget(p, "w")?)) / 2.0, (bh - jnum(&pget(p, "h")?)) / 2.0)
    };
    let k = g.mm();
    let to_w = |pts: &JsValue| map_pts(pts, |x, y| ((x0 + x) * k, (y0 + y) * k));
    // alles auf die Schnitt-Ebene (stärkste Linien-Ebene), an der Fräse auf der Linie
    let cut_l = g.cut_layer()?;
    let ex = obj(&[("source", g.t("pz.title")?), ("groupId", rand_id()?.into())]);
    if cut_l.is_truthy() {
        set(&ex, "laserLayerId", get(&cut_l, "id"));
    }
    let outline = pget(r, "outline")?;
    let made = Array::new();
    made.push(&g.poly(to_w(&outline)?, true.into(), "on-line", &ex)?);
    for l in items(&pget(r, "lines")?)?.iter() {
        made.push(&g.poly(to_w(&pget(&l, "pts")?)?, false.into(), "on-line", &ex)?);
    }
    // Bild: das geladene kommt mit aufs Bett (Gravier-Ebene); Maske = Puzzle-Umriss, damit nur im Puzzle graviert wird
    let mut pic = if over { sel_img.clone() } else { JsValue::NULL };
    if pic.is_truthy() {
        g.c("forgetSettings", &[])?; // die Maske hängt an einem Bild außerhalb des Puzzles: später nicht bearbeitbar
    }
    if loaded.is_truthy() {
        pic = wait(g.c("createImageShape", &[pget(loaded, "name")?, pget(loaded, "bytes")?, pget(p, "w")?, x0.into(), y0.into()])?).await?;
        let eng = fill_layer(g)?;
        if eng.is_truthy() {
            set(&pic, "laserLayerId", get(&eng, "id"));
        }
        made.unshift(&pic);
    }
    let clip = pget(p, "clip")?.is_truthy();
    if pic.is_truthy() && clip {
        let uv = Array::new();
        for q in items(&to_w(&outline)?)?.iter() {
            uv.push(&g.c("toImageUV", &[pic.clone(), q])?);
        }
        let img = spread_with(&pget(&pic, "img")?, &[("mask", Array::of1(&uv).into())]);
        set(&pic, "img", img);
    }
    g.commit(&made)?;
    let n = jnum(&pget(p, "cols")?) * jnum(&pget(p, "rows")?);
    log(lg, g.tw(if pic.is_truthy() && clip { "pz.doneClip" } else { "pz.done" }, &[("n", n.into())])?)?;
    done(dn)?;
    // wie beim Bild-Import: Gravur gleich einstellen
    if fresh && loaded.is_truthy() && pic.is_truthy() {
        g.c("openEngraveDialog", &[pic, lg.clone(), g.v("genRefresh")])?;
    }
    Ok(())
}
const PZ_ACCEPT: &str = "image/png,image/jpeg,image/bmp,image/gif,image/webp,image/avif,.avif";
/// Puzzle-Fenster öffnen. `sb`, `shapes`: Auswahl-Rahmen und ausgewählte Formen, schon beim Klick gelesen
/// (beim Bearbeiten ist die Auswahl nur in diesem Moment leer)
#[wasm_bindgen]
pub fn puzzle_gen_open(host: JsValue, sb: JsValue, shapes: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let (sel, img, sel_img) = sel_info(&g, &sb, &shapes)?;
    let o = pz_load(&g);
    let first = at(&g.c("editImages", &[])?, 0)?;
    let first = if nothing(&first) { JsValue::NULL } else { first };
    let loaded = Rc::new(RefCell::new(first.clone()));
    if sel.is_truthy() && pget(&o, "over")?.is_truthy() {
        for (key, from) in [("w", "w"), ("h", "h")] {
            set(&o, key, Math::round(jnum(&pget(&sel, from)?) * 10.0) / 10.0);
        }
    }
    // Bild wählen: hier bleiben die Daten, das Fenster bekommt Name, Seitenverhältnis und Vorschau
    let (gp, lp, lgp) = (g.clone(), loaded.clone(), lg.clone());
    let pick = Closure::<dyn Fn(JsValue)>::new(move |cb: JsValue| {
        let (g, loaded, lg) = (gp.clone(), lp.clone(), lgp.clone());
        let _ = pick_file(PZ_ACCEPT, move |f| {
            let (g, loaded, lg, cb) = (g.clone(), loaded.clone(), lg.clone(), cb.clone());
            spawn_local(async move {
                match read_picture(&g, &f, None).await {
                    Ok(got) => {
                        *loaded.borrow_mut() = got.clone();
                        if let Ok(s) = pic_info(&got).and_then(|v| stringify(&v)) {
                            let _ = fcall(&cb, &JsValue::NULL, &[s.into()], "cb");
                        }
                    }
                    Err(_) => {
                        if let Ok(m) = g.t("pz.loadFail") {
                            let _ = log(&lg, m);
                        }
                    }
                }
            });
        });
    })
    .into_js_value();
    let cur = loaded.borrow().clone();
    let img_src = if nothing(&img) { JsValue::NULL } else { pget(&pget(&img, "img")?, "src")? };
    let ctx = obj(&[
        ("img", if nothing(&img_src) { JsValue::NULL } else { img_src }),
        ("selImg", sel_img.is_truthy().into()),
        ("loaded", if cur.is_truthy() { pic_info(&cur)? } else { JsValue::NULL }),
    ]);
    let g2 = g.clone();
    let (o2, sel2, si2) = (o.clone(), sel.clone(), sel_img.clone());
    let finish = func(move |j: String| {
        let v = JSON::parse(&j)?;
        let (p, r) = (pget(&v, "o")?, pget(&v, "r")?);
        let now = loaded.borrow().clone();
        let fresh = now != first;
        let (g, o, sel, si, lg, dn) = (g2.clone(), o2.clone(), sel2.clone(), si2.clone(), lg.clone(), dn.clone());
        spawn_local(async move {
            let _ = pz_insert(&g, &p, &r, &o, &sel, &si, &now, fresh, &lg, &dn).await;
        });
        Ok(())
    });
    crate::pz::open_puzzle_dialog(&pz_texts(&g)?, &stringify(&o)?, &stringify(&sel)?, &stringify(&ctx)?, pick.unchecked_into(), finish)
}

// ===================================================================== Geburtsbuchstabe (birthLetterGen.ts)

const BL_KEY: &str = "cnc_craft_birth";
fn bl_def() -> JsValue {
    defobj(&[
        ("letter", "".into()),
        ("letterFont", "Nunito".into()),
        ("height", 200.into()),
        ("margin", 5.into()),
        ("bold", 7.into()),
        ("name", "Milo".into()),
        ("nameFont", "Dancing Script".into()),
        ("nameSize", 16.into()),
        ("date", "".into()),
        ("time", "".into()),
        ("length", "".into()),
        ("weight", "".into()),
        ("feet", true.into()),
        ("infoSize", 4.into()),
        ("motifs", Array::of3(&"heart".into(), &"star".into(), &"leaf".into()).into()),
        ("motifCount", 14.into()),
        ("motifSize", 9.into()),
    ])
}
fn bl_load(g: &G) -> JsValue {
    load_with(g, BL_KEY, bl_def, |s, o| {
        for k in ["letter", "letterFont", "name", "nameFont", "date", "time", "length", "weight"] {
            let v = pget(s, k)?;
            if v.is_string() {
                set(o, k, slice(&v, 60));
            }
        }
        take_nums(s, o, &["height", "margin", "bold", "nameSize", "infoSize", "motifCount", "motifSize"], false)?;
        take_bool(s, o, "feet")?;
        let m = pget(s, "motifs")?;
        if Array::is_array(&m) {
            let keep: Array = Array::from(&m).iter().filter(|x| g.incl("MOTIF_KINDS", x)).collect();
            set(o, "motifs", keep);
        }
        Ok(())
    })
}
/// Werte beim Öffnen: gespeichert, Datum = heute, wenn keins
fn bl_init(g: &G) -> R<JsValue> {
    let o = bl_load(g);
    if !pget(&o, "date")?.is_truthy() {
        let n = js_sys::Date::new_0();
        set(&o, "date", format!("{}-{:02}-{:02}", n.get_full_year(), n.get_month() + 1, n.get_date()));
    }
    Ok(o)
}
fn bl_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "birth.")?;
    k.extend(ks(&["dlg.cancel"]));
    g.texts(&k, "birth")
}
fn prefixed(g: &G, pre: &str) -> R<Vec<String>> {
    Ok(Array::from(&g.c("keysWithPrefix", &[pre.into()])?).iter().map(|k| jstr(&k)).collect())
}
/// nachgezeichnete Schrift auf ihre echten Außenmaße bringen: links unten bei (0, 0) – `{area, lines, w, h}`
fn normalize(area: &JsValue, lines: &[(JsValue, JsValue)]) -> R<JsValue> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut take = |q: &JsValue| -> R<()> {
        let (x, y) = pxy(q)?;
        x0 = Math::min(x0, x);
        x1 = Math::max(x1, x);
        y0 = Math::min(y0, y);
        y1 = Math::max(y1, y);
        Ok(())
    };
    for poly in items(area)?.iter() {
        for q in items(&at(&poly, 0)?)?.iter() {
            take(&q)?;
        }
    }
    for (pts, _) in lines {
        for q in items(pts)?.iter() {
            take(&q)?;
        }
    }
    if !x0.is_finite() {
        return Ok(obj(&[("area", Array::new().into()), ("lines", Array::new().into()), ("w", 0.into()), ("h", 0.into())]));
    }
    let mv = |x: f64, y: f64| (x - x0, y - y0);
    let out_lines = Array::new();
    for (pts, closed) in lines {
        let moved = Array::new();
        for q in items(pts)?.iter() {
            let (x, y) = pxy(&q)?;
            let (a, b) = mv(x, y);
            moved.push(&xy(a, b));
        }
        out_lines.push(&obj(&[("closed", closed.clone()), ("pts", moved.into())]));
    }
    Ok(obj(&[("area", map_area(area, mv)?), ("lines", out_lines.into()), ("w", (x1 - x0).into()), ("h", (y1 - y0).into())]))
}
/// `tr.loops` als Punktlisten `[x, y]`
fn loops_of(tr: &JsValue) -> R<Vec<JsValue>> {
    let mut out = vec![];
    for l in items(&pget(tr, "loops")?)?.iter() {
        let a = Array::new();
        for p in items(&l)?.iter() {
            a.push(&Array::of2(&pget(&p, "x")?, &pget(&p, "y")?));
        }
        out.push(a.into());
    }
    Ok(out)
}
/// Text als Fläche (Gerade/Ungerade) oder – bei Einzellinien-Schrift – als Linien
async fn trace_area(g: &G, text: JsValue, font: JsValue, bold: JsValue) -> R<JsValue> {
    let arg = obj(&[
        ("text", text),
        ("font", font),
        ("heightMm", 10.into()),
        ("bold", bold),
        ("italic", false.into()),
        ("align", "center".into()),
        ("lineSpacing", 140.into()),
        ("letterSpacing", 0.into()),
    ]);
    let tr = pget(&wait(g.c("traceTextWithFont", &[arg])?).await?, "traced")?;
    let loops = loops_of(&tr)?;
    let closed = pget(&tr, "closed")?;
    let has = !nothing(&closed);
    if has && items(&closed)?.iter().any(|c| !c.is_truthy()) {
        let mut lines = vec![];
        for (i, pts) in loops.into_iter().enumerate() {
            let c = at(&closed, i as u32)?;
            lines.push((pts, (c != JsValue::FALSE).into()));
        }
        return normalize(&Array::new().into(), &lines);
    }
    let mut rings: Vec<Vec<Vec<[f64; 2]>>> = vec![];
    let mut raw: Vec<JsValue> = vec![];
    for l in loops.iter() {
        let a = items(l)?;
        if a.length() < 3 {
            continue;
        }
        let mut r = vec![];
        for q in a.iter() {
            let (x, y) = pxy(&q)?;
            r.push([x, y]);
        }
        r.push(r[0]);
        rings.push(vec![r]);
        let closed_ring = Array::new();
        for q in a.iter() {
            closed_ring.push(&q);
        }
        closed_ring.push(&a.get(0));
        raw.push(Array::of1(&closed_ring).into());
    }
    let area: JsValue = match rings.len() {
        0 => Array::new().into(),
        1 => Array::of1(&raw[0]).into(),
        _ => multi_js(&xor_all(rings)?),
    };
    normalize(&area, &[])
}
/// Einzellinien-Text (Datum, Daten) als Linien
async fn trace_line(g: &G, text: JsValue) -> R<JsValue> {
    let arg = obj(&[
        ("text", text),
        ("font", "".into()),
        ("heightMm", 10.into()),
        ("bold", false.into()),
        ("italic", false.into()),
        ("align", "left".into()),
        ("lineSpacing", 170.into()),
        ("letterSpacing", 0.into()),
    ]);
    let tr = wait(g.c("traceSingleLine", &[arg])?).await?;
    let closed = pget(&tr, "closed")?;
    let mut lines = vec![];
    for (i, pts) in loops_of(&tr)?.into_iter().enumerate() {
        let c = if nothing(&closed) { JsValue::UNDEFINED } else { at(&closed, i as u32)? };
        lines.push((pts, if nothing(&c) { false.into() } else { c }));
    }
    normalize(&Array::new().into(), &lines)
}
/// Datum `JJJJ-MM-TT` in der Sprache des Programms („12. März 2026“); sonst leer
fn date_text(g: &G, iso: &JsValue) -> String {
    let s = jstr(iso);
    let b = s.as_bytes();
    let ok = b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() });
    if !ok {
        return String::new();
    }
    let (y, m, d): (u32, i32, i32) = (s[0..4].parse().unwrap_or(0), s[5..7].parse().unwrap_or(0), s[8..10].parse().unwrap_or(0));
    let fmt = (|| -> R<String> {
        let intl = Reflect::get(&js_sys::global(), &"Intl".into())?;
        let ctor: Function = Reflect::get(&intl, &"DateTimeFormat".into())?.dyn_into()?;
        let opts = obj(&[("day", "numeric".into()), ("month", "long".into()), ("year", "numeric".into())]);
        let f = Reflect::construct(&ctor, &Array::of2(&g.c("currentLanguage", &[])?, &opts))?;
        let date = js_sys::Date::new_with_year_month_day(y, m - 1, d);
        Ok(jstr(&mc(&f, "format", &[date.into()])?))
    })();
    fmt.unwrap_or_else(|_| format!("{d}.{m}.{y}"))
}
/// `String(Number(v.toFixed(1)))`
fn f1(v: &JsValue) -> R<JsValue> {
    let s = mc(v, "toFixed", &[1.into()])?;
    Ok(jstr(&jnum(&s).into()).into())
}
/// alles als eine Gruppe in die Bettmitte: Umriss schneiden, Name gravieren, Linien schwächste Ebene, Bilder Füll-Ebene
async fn bl_place(g: &G, b: &JsValue, images: &[(JsValue, JsValue)], name: &JsValue) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let (w, h) = (jnum(&pget(b, "w")?), jnum(&pget(b, "h")?));
    let (dx, dy) = (bw / 2.0 - w / 2.0, bh / 2.0 - h / 2.0);
    let k = g.mm();
    let px = |m: &JsValue| map_area(m, |x, y| ((x + dx) * k, (y + dy) * k));
    let ll = g.line_layers(true)?;
    let n = ll.length();
    let (cut_l, mark_l, fill_l) = (ll.get(0), if n > 0 { ll.get(n - 1) } else { JsValue::UNDEFINED }, fill_layer(g)?);
    let gid: JsValue = format!("birth-{}", g.new_id()?).into();
    let source = mc(name, "slice", &[0.into(), 40.into()])?;
    let made = Array::new();
    for (pic, bx) in images {
        // Bild genau ins Kästchen (Seitenverhältnis bleibt): Breite = kleinere Seite passend
        let ratio = jnum(&pget(pic, "ratio")?);
        let (bxw, bxh) = (jnum(&pget(bx, "w")?), jnum(&pget(bx, "h")?));
        let iw = Math::min(bxw, bxh / ratio);
        let ih = iw * ratio;
        let x = jnum(&pget(bx, "x")?) + (bxw - iw) / 2.0 + dx;
        let y = jnum(&pget(bx, "y")?) + (bxh - ih) / 2.0 + dy;
        let im = wait(g.c("createImageShape", &[pget(pic, "name")?, pget(pic, "bytes")?, iw.into(), x.into(), y.into()])?).await?;
        if fill_l.is_truthy() {
            set(&im, "laserLayerId", get(&fill_l, "id"));
        }
        made.push(&spread_with(&im, &[("groupId", gid.clone()), ("source", source.clone())]));
    }
    for s in g.to_shapes(px(&pget(b, "nameArea")?)?, layer_of(&fill_l))?.iter() {
        made.push(&spread_with(
            &s,
            &[("groupId", gid.clone()), ("millingMode", "pocket".into()), ("millingDepth", (-0.5).into()), ("source", source.clone())],
        ));
    }
    for l in items(&pget(b, "lines")?)?.iter() {
        let pts = pget(&l, "pts")?;
        if len(&pts)? >= 2.0 {
            let ex = extra(&mark_l, &[("millingDepth", (-0.3).into()), ("isScore", true.into()), ("groupId", gid.clone()), ("source", source.clone())]);
            made.push(&g.poly(map_pts(&pts, |x, y| ((x + dx) * k, (y + dy) * k))?, pget(&l, "closed")?, "on-line", &ex)?);
        }
    }
    for s in g.to_shapes(px(&pget(b, "letter")?)?, layer_of(&cut_l))?.iter() {
        made.push(&spread_with(&s, &[("groupId", gid.clone()), ("source", source.clone())]));
    }
    g.commit(&made)
}
/// Werte merken, alles aufs Bett, melden
async fn bl_insert(g: &G, o: &JsValue, b: &JsValue, images: &[(JsValue, JsValue)], lg: &JsValue, dn: &JsValue) -> R<()> {
    g.save(BL_KEY, o)?;
    let nm = mc(&pget(o, "name")?, "trim", &[])?;
    let name = if nm.is_truthy() { nm } else { g.t("birth.title")? };
    bl_place(g, b, images, &name).await?;
    log(lg, g.tw("birth.done", &[("w", f1(&pget(b, "w")?)?), ("h", f1(&pget(b, "h")?)?)])?)?;
    done(dn)
}
/// `b.images.filter(x => pics[x.i]).map(x => ({ pic: pics[x.i], box: x.box }))`
fn bl_images(b: &JsValue, pics: &JsValue) -> R<Vec<(JsValue, JsValue)>> {
    let mut out = vec![];
    for x in items(&pget(b, "images")?)?.iter() {
        let p = Reflect::get(pics, &pget(&x, "i")?)?;
        if p.is_truthy() {
            out.push((p, pget(&x, "box")?));
        }
    }
    Ok(out)
}
const BL_ACCEPT: &str = "image/png,image/jpeg,image/webp,image/avif,.avif,image/gif,image/bmp,image/svg+xml,.svg";
fn pic_list(pics: &Array) -> String {
    let a: Array = pics.iter().map(|p| pic_info(&p).unwrap_or(JsValue::NULL)).collect();
    stringify(&a.into()).unwrap_or_default()
}
#[wasm_bindgen]
pub fn birth_letter_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let pics: Array = mc(&g.c("editImages", &[])?, "slice", &[0.into(), 3.into()])?.unchecked_into();
    // Schrift, Datum in der Sprache und die Bilder bleiben hier
    let (gt, gl, gd) = (g.clone(), g.clone(), g.clone());
    let trace = Closure::<dyn Fn(JsValue, JsValue, JsValue, JsValue)>::new(move |text, font, bold, cb: JsValue| {
        let g = gt.clone();
        answer(async move { trace_area(&g, text, font, bold).await }, cb, "{}");
    })
    .into_js_value();
    let trace_l = Closure::<dyn Fn(JsValue, JsValue)>::new(move |text, cb: JsValue| {
        let g = gl.clone();
        answer(async move { trace_line(&g, text).await }, cb, "{}");
    })
    .into_js_value();
    let date = Closure::<dyn Fn(JsValue) -> String>::new(move |iso: JsValue| date_text(&gd, &iso)).into_js_value();
    let (gp, pp, lp) = (g.clone(), pics.clone(), lg.clone());
    let pick = Closure::<dyn Fn(JsValue, JsValue)>::new(move |slot: JsValue, cb: JsValue| {
        let (g, pics, lg) = (gp.clone(), pp.clone(), lp.clone());
        let _ = pick_file(BL_ACCEPT, move |f| {
            let (g, pics, lg, cb) = (g.clone(), pics.clone(), lg.clone(), cb.clone());
            // die Stelle zählt wie vorher vor dem Lesen der Datei
            let i = Math::min(jnum(&slot), pics.length() as f64);
            spawn_local(async move {
                match read_picture(&g, &f, Some(80)).await {
                    Ok(p) => {
                        let _ = Reflect::set(&pics, &i.into(), &p);
                        let _ = fcall(&cb, &JsValue::NULL, &[pic_list(&pics).into()], "cb");
                    }
                    Err(_) => {
                        if let Ok(m) = g.t("birth.imageFail") {
                            let _ = log(&lg, m);
                        }
                    }
                }
            });
        });
    })
    .into_js_value();
    let pd = pics.clone();
    let drop_img = Closure::<dyn Fn(JsValue) -> String>::new(move |i: JsValue| {
        let _ = mc(&pd, "splice", &[i, 1.into()]);
        pic_list(&pd)
    })
    .into_js_value();
    let host = obj(&[
        ("trace", trace),
        ("traceLine", trace_l),
        ("dateText", date),
        ("fontPicker", g.v("createFontPicker")),
        ("pickImage", pick),
        ("dropImage", drop_img),
    ]);
    let (g2, pf) = (g.clone(), pics.clone());
    let finish = func(move |j: String| {
        let v = JSON::parse(&j)?;
        let (o, b) = (pget(&v, "o")?, pget(&v, "b")?);
        let images = bl_images(&b, &pf)?;
        let (g, lg, dn) = (g2.clone(), lg.clone(), dn.clone());
        spawn_local(async move {
            let _ = bl_insert(&g, &o, &b, &images, &lg, &dn).await;
        });
        Ok(())
    });
    crate::birth::open_birth_letter_dialog(&bl_texts(&g)?, &stringify(&bl_init(&g)?)?, &pic_list(&pics), host, finish)
}

// ===================================================================== für den Vergleichstest

#[wasm_bindgen]
pub fn gens5_load(which: &str, host: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    match which {
        "puzzle" => Ok(pz_load(&g)),
        "birthInit" => bl_init(&g),
        _ => Ok(bl_load(&g)),
    }
}
#[wasm_bindgen]
pub fn gens5_texts(which: &str, host: JsValue) -> Result<String, JsValue> {
    let g = G(host);
    if which == "puzzle" {
        pz_texts(&g)
    } else {
        bl_texts(&g)
    }
}
/// selInfo (a = Rahmen, b = Formen) → [sel, img, selImg]; date (a = iso) → Text; trace (a, b, c) / traceLine (a) → Versprechen mit JSON
#[wasm_bindgen]
pub fn gens5_extra(which: &str, host: JsValue, a: JsValue, b: JsValue, c: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    match which {
        "selInfo" => {
            let (s, i, si) = sel_info(&g, &a, &b)?;
            Ok(Array::of3(&s, &i, &si).into())
        }
        "date" => Ok(date_text(&g, &a).into()),
        "trace" => Ok(wasm_bindgen_futures::future_to_promise(async move { Ok(stringify(&trace_area(&g, a, b, c).await?)?.into()) }).into()),
        _ => Ok(wasm_bindgen_futures::future_to_promise(async move { Ok(stringify(&trace_line(&g, a).await?)?.into()) }).into()),
    }
}
/// „Aufs Bett“ wie nach dem Fenster: Puzzle (`args` = [o beim Öffnen, sel, selImg, loaded, fresh]) oder Geburtsbuchstabe (`args` = [pics])
#[wasm_bindgen]
pub fn gens5_insert(which: String, host: JsValue, json: String, args: Array, lg: JsValue, dn: JsValue) -> Promise {
    wasm_bindgen_futures::future_to_promise(async move {
        let g = G(host);
        let v = JSON::parse(&json)?;
        if which == "puzzle" {
            let (p, r) = (pget(&v, "o")?, pget(&v, "r")?);
            pz_insert(&g, &p, &r, &args.get(0), &args.get(1), &args.get(2), &args.get(3), args.get(4).is_truthy(), &lg, &dn).await?;
        } else {
            let (o, b) = (pget(&v, "o")?, pget(&v, "b")?);
            let images = bl_images(&b, &args.get(0))?;
            bl_insert(&g, &o, &b, &images, &lg, &dn).await?;
        }
        Ok(JsValue::UNDEFINED)
    })
}
