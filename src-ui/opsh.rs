//! BEARBEITUNGEN DER AUSWAHL: LISTE AUFFRISCHEN IN RUST – vorher `refreshOps` in src/ui/opsPanel.ts.
//!
//! Rechte Seite, Reiter „Objekt“ (nur Fräse): erste Bearbeitung = die Form selbst, darunter die weiteren (shape.ops).
//! „Gilt für“: alle ausgewählten Formen oder nur die einer Art. Hier: Auswahl lesen, Zeichen-Signatur (nur bei
//! Änderungen neu zeichnen), Auswahl „Gilt für“ und die Zeilen; zeichnen tun jobw.rs, Klicks verdrahtet opsw.rs.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Object, Set};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

/// Arten der Bearbeitungen (milljob.rs OP_KINDS)
pub const OP_KINDS: [&str; 10] = ["outside", "inside", "pocket", "on-line", "vcarve", "drill", "chamfer", "thread", "face", "cbore"];
/// Senkungen für Zylinderkopfschrauben (DIN 912): Name, Ø nach DIN 974-1 Reihe 1, Tiefe = Kopfhöhe + 0,4 mm Luft
pub const SCREWS: [(&str, f64, f64); 7] = [("M3", 6.5, 3.4), ("M4", 8.0, 4.4), ("M5", 10.0, 5.4), ("M6", 11.0, 6.4), ("M8", 15.0, 8.4), ("M10", 18.0, 10.4), ("M12", 20.0, 12.4)];
const MILL_DIRS: [&str; 3] = ["", "climb", "conventional"];
/// Arten, bei denen die Fräsrichtung etwas bedeutet (Gewinde läuft immer im Gleichlauf)
const DIR_KINDS: [&str; 4] = ["outside", "inside", "pocket", "chamfer"];
const OPS_TX: [&str; 24] = [
    "ops.firstTip",
    "ops.delTip",
    "ops.cw",
    "ops.cwTip",
    "ops.threadLen",
    "ops.threadLenTip",
    "ops.threadD",
    "ops.threadDTip",
    "ops.threadPitch",
    "ops.threadPitchTip",
    "ops.threadPasses",
    "ops.threadPassesTip",
    "ops.threadSpring",
    "ops.threadSpringTip",
    "ops.threadLeft",
    "ops.threadLeftTip",
    "ops.screw",
    "ops.screwTip",
    "ops.cboreD",
    "ops.cboreDTip",
    "ops.cboreDepthTip",
    "rp.depth",
    "rp.millDir",
    "rp.millDirTip",
];

/// „Gilt für“ ("all" oder eine Bearbeitungsart) und die letzte Zeichen-Signatur stehen am host (wie bisher je Modul einmal)
fn for_kind(g: &G) -> String {
    let v = g.v("__forKind");
    if v.is_string() {
        jstr(&v)
    } else {
        "all".into()
    }
}
fn set_for_kind(g: &G, k: &str) {
    set(&g.0, "__forKind", k);
}

fn s(v: &str) -> JsValue {
    v.into()
}
fn mode_of(x: &JsValue) -> String {
    let m = get(x, "millingMode");
    if m.is_truthy() {
        jstr(&m)
    } else {
        "outside".into()
    }
}
fn kind_label(g: &G, k: &str) -> R<JsValue> {
    g.t(&format!("ops.kind.{k}"))
}
/// ausgewählte Formen ohne Bilder und Sperrzonen
fn selected(g: &G) -> R<Vec<JsValue>> {
    let st = g.c("state", &[])?;
    if !st.is_truthy() {
        return Ok(vec![]);
    }
    let ids = Set::new(&pget(&st, "selectedShapeIds")?);
    let mut out = vec![];
    for x in items(&pget(&st, "shapes")?)?.iter() {
        if ids.has(&get(&x, "id")) && get(&x, "type") != s("image") && !get(&x, "keepOut").is_truthy() {
            out.push(x);
        }
    }
    Ok(out)
}
fn targets_of(g: &G) -> R<Vec<JsValue>> {
    let sel = selected(g)?;
    let fk = for_kind(g);
    let only: Vec<JsValue> = sel.iter().filter(|x| mode_of(x) == fk).cloned().collect();
    Ok(if fk != "all" && !only.is_empty() { only } else { sel })
}

/// die Formen, für die Änderungen gelten (für opsw.rs)
#[wasm_bindgen]
pub fn ops_targets(host: JsValue) -> Result<Array, JsValue> {
    Ok(targets_of(&G(host))?.into_iter().collect())
}
/// „Gilt für“ setzen
#[wasm_bindgen]
pub fn ops_set_for(host: JsValue, k: JsValue) {
    set_for_kind(&G(host), &jstr(&k));
}

fn draw(name: &str, el: &web_sys::Element, data: &JsValue) {
    let r = (|| -> R<()> {
        let el: web_sys::HtmlElement = el.clone().dyn_into().map_err(|_| terr("not an HtmlElement"))?;
        let d = stringify(data)?;
        if name == "mount_options" {
            crate::jobw::mount_options(el, &d)
        } else {
            crate::jobw::mount_ops_list(el, &d)
        }
    })();
    if let Err(e) = r {
        web_sys::console::warn_3(&"Rust list".into(), &name.into(), &e);
    }
}

/// Liste an die Auswahl anpassen (aus der Zeichenschleife – macht nur bei Änderungen etwas)
#[wasm_bindgen]
pub fn ops_refresh(host: JsValue, force: bool) -> Result<(), JsValue> {
    let g = G(host);
    let doc = web_sys::window().unwrap().document().unwrap();
    let Some(list) = doc.get_element_by_id("ops-list") else { return Ok(()) };
    let sel = selected(&g)?;
    // Arten in der Auswahl (z. B. 1 außen + 2 innen) → Auswahl „Gilt für“
    let mut kinds: Vec<(String, u32)> = vec![];
    for x in &sel {
        let m = mode_of(x);
        match kinds.iter_mut().find(|k| k.0 == m) {
            Some(k) => k.1 += 1,
            None => kinds.push((m, 1)),
        }
    }
    if !kinds.iter().any(|k| k.0 == for_kind(&g)) {
        set_for_kind(&g, "all");
    }
    let fk = for_kind(&g);
    let tg = targets_of(&g)?;
    let s0 = tg.first().cloned();
    let ids: Array = sel.iter().map(|x| get(x, "id")).collect();
    let mut sig = format!("{}|{}|", jstr(&mc(&ids, "join", &[s(",")])?), fk);
    if let Some(s0) = &s0 {
        let a: Array = ["millingMode", "toolId", "millingDepth", "ops"].iter().map(|k| get(s0, k)).collect();
        sig += &stringify(&a)?;
    }
    sig += &format!("|{}", jstr(&len(&g.c("getTools", &[])?)?.into()));
    if !force && g.v("__lastSig") == JsValue::from(sig.as_str()) {
        return Ok(());
    }
    if !force {
        let act = doc.active_element();
        if list.contains(act.as_ref().map(|a| a.unchecked_ref::<web_sys::Node>())) {
            return Ok(()); // nicht unter den Fingern neu zeichnen
        }
    }
    set(&g.0, "__lastSig", sig.as_str());
    let for_row = doc.get_element_by_id("ops-for-row");
    let for_sel = doc.get_element_by_id("ops-for");
    if let (Some(row), Some(fs)) = (for_row, for_sel) {
        let row: web_sys::HtmlElement = row.unchecked_into();
        row.style().set_property("display", if kinds.len() > 1 { "" } else { "none" })?;
        let opts = Array::new();
        opts.push(&obj(&[("v", s("all")), ("l", g.tw("ops.forAll", &[("n", (sel.len() as f64).into())])?)]));
        for (k, n) in &kinds {
            opts.push(&obj(&[
                ("v", s(k)),
                ("l", g.tw("ops.forKind", &[("k", kind_label(&g, k)?), ("n", (*n).into())])?),
            ]));
        }
        draw("mount_options", &fs, &opts.into());
        set(&fs, "value", fk.as_str());
    }
    let Some(s0) = s0 else {
        list.set_inner_html("");
        return Ok(());
    };
    let tools = items(&g.c("getTools", &[])?)?;
    let main = g.c("toolForShape", &[s0.clone()])?;
    let d0 = get(&s0, "millingDepth");
    let depth0: JsValue = if d0.as_f64().is_some() { d0 } else { (-2.0).into() };
    let tx: JsValue = Object::new().into();
    for k in OPS_TX {
        set(&tx, k, g.t(k)?);
    }
    let main_l = if main.is_truthy() { jstr(&g.c("toolLabel", &[main])?) } else { "–".into() };
    let first = format!(
        "{} · {} · {} {}",
        jstr(&kind_label(&g, &mode_of(&s0))?),
        main_l,
        jstr(&g.c("fmtLenShort", &[jnum(&depth0).into(), 3.into()])?),
        jstr(&g.c("unitName", &[])?)
    );
    let rows = Array::new();
    for o in items(&g.c("extraOps", &[s0.clone()])?)?.iter() {
        let kind = get(&o, "kind");
        let kinds_a = Array::new();
        for k in OP_KINDS {
            kinds_a.push(&Array::of3(&s(k), &kind_label(&g, k)?, &(kind == s(k)).into()));
        }
        let tools_a = Array::new();
        tools_a.push(&Array::of3(&s(""), &g.t("ops.toolDefault")?, &false.into()));
        for tl in tools.iter() {
            let id = get(&tl, "id");
            tools_a.push(&Array::of3(&id, &g.c("toolLabel", &[tl.clone()])?, &(id == get(&o, "toolId")).into()));
        }
        let or = |k: &str, d: f64| -> JsValue {
            let v = get(&o, k);
            if v.is_truthy() {
                jstr(&v).into()
            } else {
                jstr(&d.into()).into()
            }
        };
        let v = obj(&[
            ("cw", jstr(&get(&o, "chamferW")).into()),
            ("depth", jstr(&get(&o, "depth")).into()),
            ("td", or("threadD", 0.0)),
            ("tp", or("threadPitch", 0.0)),
            ("tn", or("threadPasses", 1.0)),
            ("cd", jstr(&get(&o, "cboreD")).into()),
        ]);
        let screws_a = Array::new();
        for (id, d, depth) in SCREWS {
            let on = get(&o, "cboreD") == JsValue::from(d) && (depth + jnum(&get(&o, "depth"))).abs() < 0.01;
            screws_a.push(&Array::of2(&s(id), &on.into()));
        }
        let dirs = Array::new();
        if DIR_KINDS.iter().any(|k| kind == s(k)) {
            let md = get(&o, "millDir");
            let md = if md.is_truthy() { md } else { s("") };
            for d in MILL_DIRS {
                let key = format!("rp.millDir.{}", if d.is_empty() { "default" } else { d });
                dirs.push(&Array::of3(&s(d), &g.t(&key)?, &(md == s(d)).into()));
            }
        }
        rows.push(&obj(&[
            ("kind", kind),
            ("kinds", kinds_a.into()),
            ("tools", tools_a.into()),
            ("v", v),
            ("spring", get(&o, "threadSpring").is_truthy().into()),
            ("left", get(&o, "threadLeft").is_truthy().into()),
            ("screws", screws_a.into()),
            ("dirs", dirs.into()),
        ]));
    }
    draw("mount_ops_list", &list, &obj(&[("tx", tx), ("first", first.into()), ("rows", rows.into())]));
    if let Some(scope) = doc.get_element_by_id("ops-scope") {
        let txt = if tg.len() > 1 {
            jstr(&g.tw("ops.scope", &[("n", (tg.len() as f64).into())])?)
        } else {
            String::new()
        };
        scope.set_text_content(Some(&txt));
    }
    Ok(())
}
