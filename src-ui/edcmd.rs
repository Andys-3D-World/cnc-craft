//! BEARBEITEN-BEFEHLE + TASTENKÜRZEL IN RUST – vorher src/editor/commands.ts (gleiche Befehle, gleiche Reihenfolge,
//! gleiche Meldungen, gleiche Kürzel wie in LightBurn).
//!
//!  Strg+Z / Strg+Y      Rückgängig / Wiederholen (auch Strg+Shift+Z)
//!  Strg+C / X / V       Kopieren / Ausschneiden / Einfügen
//!  Strg+D               Duplizieren (Strg+Alt+D verknüpft)
//!  Strg+A               Alles auswählen
//!  Strg+G / Strg+U      Gruppieren / Gruppe auflösen
//!  Strg+Shift+U         In Teile aufteilen (Kontur + Löcher = ein Teil)
//!  Entf / Rücktaste     Löschen
//!  Pfeiltasten          1 mm verschieben (Shift = 10 mm, Alt = 0,1 mm)
//!  V H L R C E P A T M N B D   Werkzeuge
//!  Strg+I / Strg+E      Importieren / Exportieren
//!  Strg+O / Strg+S      Projekt öffnen / speichern (Strg+Shift+S = speichern unter)
//!  F                    Alles zeigen, Enter Befehlszeile, F8 Ortho, Leertaste halten = Ansicht verschieben
//!
//! Hier: alle Befehle (Kopieren, Ausrichten, Verteilen, Verbinden, Auflösen, Versatz, Verschachteln, Kacheln, Muster,
//! Ecken abrunden, Bildmaske, Bild teilen, Duplizieren …), Knöpfe mit data-cmd und die Tastatur. Die Formen-Werkzeuge
//! (Kopieren einer Form, Verschieben, Pfade, Rust-Rechnungen über readInRust/rustNow) gibt das Fenster (commands.ts) mit.
//! Nichts geht an die Maschine.
use crate::fixw::{arr, get, mcall, obj, Host};
use crate::tcflow::promise_now;
use js_sys::{Array, Function, Map, Math, Object, Promise, Reflect, Set};
use std::cell::RefCell;
use std::future::Future;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

const NEST_KEY: &str = "cnc_craft_nest";
const NEST_DIRS: [&str; 4] = ["left", "up", "down", "right"];

/// Werkzeug-Kürzel (Taste klein geschrieben)
fn tool_key(k: &str) -> Option<&'static str> {
    Some(match k {
        "v" => "select",
        "h" => "pan",
        "l" => "line",
        "r" => "rect",
        "c" => "circle",
        "e" => "ellipse",
        "p" => "polygon",
        "a" => "arc",
        "t" => "text",
        "m" => "measure",
        "n" => "node",
        "b" => "pen",
        "d" => "dim",
        _ => return None,
    })
}

/// Generator-Befehle → Name des Generators
fn generator(name: &str) -> Option<&'static str> {
    Some(match name {
        "boxgen" => "box",
        "mandala" => "mandala",
        "birdhouse" => "birdhouse",
        "ornament" => "ornament",
        "gear" => "gear",
        "hinge" => "hinge",
        "scale" => "scale",
        "joint" => "joint",
        "shelf" => "shelf",
        "divider" => "divider",
        "foldBox" => "foldBox",
        "vent" => "vent",
        "own" => "own",
        "birth" => "birth",
        "letterTopper" => "letterTopper",
        "puzzle" => "puzzle",
        "wordTiles" => "wordTiles",
        "shadowBox" => "shadowBox",
        "slotOrnament" => "slotOrnament",
        "candyHolder" => "candyHolder",
        "shapeBox" => "shapeBox",
        "family" => "family",
        "nameGen" => "name",
        "materialTest" => "materialTest",
        "testCard" => "testCard",
        "label" => "label",
        "keychain" => "keychain",
        "frame" => "frame",
        _ => return None,
    })
}

/// Alle Befehle (wie die Schlüssel von `commands` im alten TypeScript)
const NAMES: &[&str] = &[
    "undo", "redo", "copy", "cut", "paste", "duplicate", "duplicateLinked", "unlink", "selectOriginal", "selectLinked",
    "delete", "selectAll", "selectOpen", "selectSameLayer", "selectSameSize", "shear", "printCut", "toImage", "group",
    "keepOut", "heal", "relief", "texture", "ridge", "moulding", "ungroup", "toFront", "toBack", "toPath", "splitParts",
    "mirrorH", "mirrorV", "rotateLeft", "rotateRight", "alignLeft", "alignCenterH", "alignRight", "alignTop",
    "alignCenterV", "alignBottom", "distributeH", "distributeV", "offset", "boolUnion", "boolSubtract", "boolIntersect",
    "splitByLine", "fillet", "imageMask", "imageSplit", "patternFill", "weldScore", "centerFix", "nest", "strips", "boxgen",
    "mandala", "birdhouse", "ornament", "gear", "hinge", "scale", "joint", "shelf", "divider", "foldBox", "vent", "own", "birth",
    "letterTopper", "puzzle", "wordTiles", "shadowBox", "slotOrnament", "candyHolder", "shapeBox", "family", "surface",
    "shapeLib", "nameGen", "materialTest", "testCard", "testCardRead", "qrCode", "editGenerator", "serial", "thickness",
    "dogbone", "view3d", "stlExport", "nodeGraph", "tiles", "seamSplit", "longBoard", "duplicateDialog", "array",
    "copiesOnPath", "perforate", "stencilBridge", "fontTest", "dimNames", "label", "keychain", "frame", "textOnPath", "simplify",
    "dedupe", "cutStart", "reverseDir", "importFile", "reimport", "openProject", "recentProjects", "saveProject",
    "saveProjectAs", "zoomFit", "cmdLine", "joinLines", "explode", "stretch", "scaleRef", "ortho", "body3d", "extrude",
    "exportVector", "toolSelect", "toolPan", "toolLine", "toolRect", "toolEllipse", "toolPolygon", "toolArc", "toolText",
    "toolMeasure",
];

struct St {
    log: JsValue,
    redraw: JsValue,
    canvas: JsValue,
    clip: Vec<JsValue>,
    paste: f64,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static ST: RefCell<Option<St>> = const { RefCell::new(None) };
}

// ------------------------------------------------------------------ Helfer

fn h() -> Host {
    HOST.with(|x| x.borrow().clone()).unwrap_or(Host(JsValue::UNDEFINED))
}
fn st<T>(f: impl FnOnce(&mut St) -> T) -> T {
    ST.with(|s| {
        let mut b = s.borrow_mut();
        let s = b.get_or_insert_with(|| St {
            log: noop(),
            redraw: noop(),
            canvas: JsValue::UNDEFINED,
            clip: vec![],
            paste: 0.0,
        });
        f(s)
    })
}
fn noop() -> JsValue {
    Closure::<dyn Fn(JsValue)>::new(|_| {}).into_js_value()
}
fn hc(k: &str, args: &[JsValue]) -> JsValue {
    h().call(k, args)
}
/// Wert aus dem Fenster (Konstanten, Objekte)
fn hv(k: &str) -> JsValue {
    get(&h().0, k)
}
/// Fenster-Funktion rufen; Fehler (auch geworfene) kommen zurück
fn call(k: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: Function = hv(k).dyn_into().map_err(|_| JsValue::from_str(&format!("{k} fehlt")))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
/// `await v`
pub(crate) async fn aw(v: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
/// `await fn(...)`
async fn acall(k: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let v = call(k, args)?;
    aw(v).await
}
fn mm() -> f64 {
    hv("MM").as_f64().unwrap_or(2.0)
}
fn t(k: &str) -> String {
    h().t(k)
}
/// `t(k)` mit einem Schlüssel aus einer Antwort (z. B. r.error)
fn tj(k: &JsValue) -> String {
    hc("t", std::slice::from_ref(k)).as_string().unwrap_or_else(|| jstr(k))
}
fn tv(k: &str, v: &[(&str, JsValue)]) -> String {
    h().tv(k, v)
}
fn log_fn() -> JsValue {
    st(|s| s.log.clone())
}
fn redraw_fn() -> JsValue {
    st(|s| s.redraw.clone())
}
fn log(s: &str) {
    if let Ok(f) = log_fn().dyn_into::<Function>() {
        let _ = f.call1(&JsValue::NULL, &s.into());
    }
}
fn redraw() {
    if let Ok(f) = redraw_fn().dyn_into::<Function>() {
        let _ = f.call0(&JsValue::NULL);
    }
}
fn done() {
    hc("updateDimensionInputs", &[JsValue::NULL]);
    redraw();
}
fn checkpoint() {
    hc("checkpoint", &[]);
}
/// Rückruf „fertig“ für Fenster: neu zeichnen und Rückgängig-Punkt
fn done_ck() -> JsValue {
    Closure::<dyn Fn()>::new(|| {
        done();
        checkpoint();
    })
    .into_js_value()
}
fn app() -> JsValue {
    hc("app", &[])
}
fn selected() -> Vec<JsValue> {
    arr(&hc("selectedShapes", &[]))
}
pub(crate) fn global_fn(name: &str) -> Function {
    Reflect::get(&js_sys::global(), &name.into()).unwrap_or(JsValue::UNDEFINED).unchecked_into()
}
/// `String(v)`
pub(crate) fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        global_fn("String").call1(&JsValue::NULL, v).ok().and_then(|s| s.as_string()).unwrap_or_default()
    })
}
/// `Number(v)`
pub(crate) fn jnum(v: &JsValue) -> f64 {
    v.as_f64().unwrap_or_else(|| {
        global_fn("Number").call1(&JsValue::NULL, v).ok().and_then(|n| n.as_f64()).unwrap_or(f64::NAN)
    })
}
pub(crate) fn n(o: &JsValue, k: &str) -> f64 {
    jnum(&get(o, k))
}
/// `a || b`
pub(crate) fn or(a: JsValue, b: JsValue) -> JsValue {
    if a.is_truthy() {
        a
    } else {
        b
    }
}
pub(crate) fn sv(o: &JsValue, k: &str, v: impl Into<JsValue>) {
    if o.is_null() || o.is_undefined() {
        return;
    }
    let _ = Reflect::set(o, &k.into(), &v.into());
}
pub(crate) fn del(o: &JsValue, k: &str) {
    if let Some(o) = o.dyn_ref::<Object>() {
        let _ = Reflect::delete_property(o, &k.into());
    }
}
pub(crate) fn at(o: &JsValue, i: u32) -> JsValue {
    if o.is_null() || o.is_undefined() {
        return JsValue::UNDEFINED;
    }
    Reflect::get(o, &JsValue::from(i)).unwrap_or(JsValue::UNDEFINED)
}
pub(crate) fn idx(o: &JsValue, i: &JsValue) -> JsValue {
    if o.is_null() || o.is_undefined() {
        return JsValue::UNDEFINED;
    }
    Reflect::get(o, i).unwrap_or(JsValue::UNDEFINED)
}
pub(crate) fn len(v: &JsValue) -> f64 {
    jnum(&get(v, "length"))
}
pub(crate) fn ty(s: &JsValue) -> String {
    get(s, "type").as_string().unwrap_or_default()
}
pub(crate) fn ja(list: &[JsValue]) -> Array {
    list.iter().collect()
}
/// `s.groupId || s.id`
fn unit_key(s: &JsValue) -> JsValue {
    or(get(s, "groupId"), get(s, "id"))
}
pub(crate) fn ids_of(list: &[JsValue]) -> Array {
    list.iter().map(|s| get(s, "id")).collect()
}
pub(crate) fn set_of(list: impl IntoIterator<Item = JsValue>) -> Set {
    let s = Set::new(&JsValue::UNDEFINED);
    for v in list {
        s.add(&v);
    }
    s
}
/// `[...a, ...b]`
pub(crate) fn concat(a: &JsValue, b: &[JsValue]) -> Array {
    arr(a).into_iter().chain(b.iter().cloned()).collect()
}
fn set_shapes(st: &JsValue, v: Array) {
    sv(st, "shapes", v);
}
fn set_sel(st: &JsValue, v: Array) {
    sv(st, "selectedShapeIds", v);
}
fn shapes(st: &JsValue) -> Vec<JsValue> {
    arr(&get(st, "shapes"))
}
/// `{ ...a }`
pub(crate) fn spread(a: &JsValue) -> Object {
    Object::assign(&Object::new(), a.unchecked_ref::<Object>())
}
pub(crate) fn doc() -> JsValue {
    get(&js_sys::global().into(), "document")
}
pub(crate) fn byid(id: &str) -> JsValue {
    mcall(&doc(), "getElementById", &[id.into()])
}
pub(crate) fn listen(target: &JsValue, ev: &str, f: impl FnMut(JsValue) + 'static) {
    if target.is_null() || target.is_undefined() {
        return;
    }
    let cb = Closure::<dyn FnMut(JsValue)>::new(f);
    mcall(target, "addEventListener", &[ev.into(), cb.as_ref().clone()]);
    cb.forget();
}
/// Weiter im nächsten Mikroschritt (wie `loadRustUi().then(...)` im alten Fenster)
fn later(f: impl FnOnce() + 'static) {
    spawn_local(async move { f() });
}
/// async-Ablauf sofort bis zum ersten Warten (wie JS); Ergebnis als Promise
pub(crate) fn go(f: impl Future<Output = Result<(), JsValue>> + 'static) -> JsValue {
    promise_now(async move { f.await.map(|_| JsValue::UNDEFINED) }).into()
}
/// readInRust(cmd, args, ts, { usable })
fn read_in_rust(cmd: &str, args: JsValue, ts: JsValue, usable: Option<JsValue>) -> Result<JsValue, JsValue> {
    let mut a = vec![cmd.into(), args, ts];
    if let Some(u) = usable {
        a.push(obj(&[("usable", u)]));
    }
    call("readInRust", &a)
}
pub(crate) fn f0(f: impl Fn() -> JsValue + 'static) -> JsValue {
    Closure::<dyn Fn() -> JsValue>::new(f).into_js_value()
}
pub(crate) fn f1(f: impl Fn(JsValue) -> JsValue + 'static) -> JsValue {
    Closure::<dyn Fn(JsValue) -> JsValue>::new(f).into_js_value()
}
/// Gruppen zählen als ein Teil: Teile in der Reihenfolge des ersten Auftretens
fn units(list: &[JsValue]) -> Vec<Vec<JsValue>> {
    let m = Map::new();
    let mut out: Vec<Vec<JsValue>> = vec![];
    for s in list {
        let k = unit_key(s);
        let i = m.get(&k);
        if let Some(i) = i.as_f64() {
            out[i as usize].push(s.clone());
        } else {
            m.set(&k, &JsValue::from(out.len() as f64));
            out.push(vec![s.clone()]);
        }
    }
    out
}

// ------------------------------------------------------------------ Befehle

fn has(name: &str) -> bool {
    NAMES.contains(&name)
}

/// Einen Befehl ausführen (Rückgabe wie im alten TypeScript: Promise bei den wartenden Befehlen)
fn run(name: &str) -> JsValue {
    let u = JsValue::UNDEFINED;
    let m = mm();
    if let Some(g) = generator(name) {
        return hc("openGenerator", &[g.into(), log_fn(), done_ck()]);
    }
    match name {
        "undo" => {
            if hc("undo", &[]).is_truthy() {
                done();
            } else {
                log(&t("edit.nothingToUndo"));
            }
        }
        "redo" => {
            if hc("redo", &[]).is_truthy() {
                done();
            }
        }
        "copy" => copy(),
        "cut" => {
            copy();
            delete();
        }
        "paste" => {
            let clip = st(|s| s.clip.clone());
            if clip.is_empty() {
                return u;
            }
            let k = st(|s| {
                s.paste += 1.0;
                s.paste
            });
            insert_copies(&clip, 5.0 * m * k, false);
        }
        "duplicate" => {
            let sel = selected();
            if sel.is_empty() {
                return u;
            }
            insert_copies(&sel, 5.0 * m, false);
        }
        "duplicateLinked" => {
            let sel = selected();
            if sel.is_empty() {
                log(&t("dup.selectFirst"));
                return u;
            }
            insert_copies(&arr(&hc("prepareLinkSources", &[ja(&sel).into()])), 5.0 * m, true);
        }
        "unlink" | "selectOriginal" | "selectLinked" => {
            let f = match name {
                "unlink" => "unlinkSelection",
                "selectOriginal" => "selectOriginal",
                _ => "selectFamily",
            };
            hc(f, &[ja(&selected()).into()]);
            done();
        }
        "delete" => delete(),
        "selectAll" => {
            let st = app();
            set_sel(&st, ids_of(&shapes(&st)));
            done();
        }
        "selectOpen" => {
            let st = app();
            let list: Vec<JsValue> = shapes(&st).into_iter().filter(|s| hc("isOpenShape", &[s.clone()]).is_truthy()).collect();
            set_sel(&st, ids_of(&list));
            log(&tv("selsim.open", &[("n", (list.len() as f64).into())]));
            done();
        }
        "selectSameLayer" => {
            let st = app();
            let sel = selected();
            if sel.is_empty() {
                log(&t("selsim.needOne"));
                return u;
            }
            let key = f1(|s| layer_key(&s));
            let list = arr(&hc("shapesWithSameKey", &[get(&st, "shapes"), ja(&sel).into(), key]));
            set_sel(&st, ids_of(&list));
            log(&tv("selsim.layer", &[("n", (list.len() as f64).into())]));
            done();
        }
        "selectSameSize" => select_same_size(),
        "shear" => return hc("openShearDialog", &[]),
        "printCut" => return hc("openPrintCutDialog", &[]),
        "toImage" => return hc("openToImageDialog", &[]),
        "group" => {
            let sel = selected();
            if sel.len() < 2 {
                log(&t("edit.groupNeedTwo"));
                return u;
            }
            let gid = format!("grp-{}", jstr(&hc("newId", &[])));
            for s in &sel {
                sv(s, "groupId", gid.as_str());
            }
            log(&tv("edit.grouped", &[("n", (sel.len() as f64).into())]));
            done();
        }
        "keepOut" => return hc("openKeepOutDialog", &[log_fn(), done_ck()]),
        "heal" => return hc("openHealDialog", &[log_fn(), done_ck()]),
        "relief" => return hc("openReliefFromSelection", &[log_fn()]),
        "texture" => return hc("openTexture", &[log_fn(), redraw_fn()]),
        "ridge" => return hc("openRidge", &[log_fn(), redraw_fn()]),
        "moulding" => return hc("openMoulding", &[log_fn()]),
        "ungroup" => {
            let mut k = 0;
            for s in selected() {
                if get(&s, "groupId").is_truthy() {
                    del(&s, "groupId");
                    k += 1;
                }
            }
            if k > 0 {
                log(&tv("edit.ungrouped", &[("n", (k as f64).into())]));
            }
            done();
        }
        "toFront" => reorder(true),
        "toBack" => reorder(false),
        "toPath" => {
            let sel: Vec<JsValue> = selected().into_iter().filter(|s| ty(s) != "polyline" && ty(s) != "image").collect();
            if sel.is_empty() {
                return u;
            }
            for s in &sel {
                hc("convertToPolyline", &[s.clone()]);
            }
            log(&tv("cm.toPathDone", &[("n", (sel.len() as f64).into())]));
            done();
        }
        "splitParts" => return go(split_parts()),
        "mirrorH" | "mirrorV" | "rotateLeft" | "rotateRight" => return go(transform_selection(name.to_string())),
        "alignLeft" => align("left"),
        "alignCenterH" => align("centerH"),
        "alignRight" => align("right"),
        "alignTop" => align("top"),
        "alignCenterV" => align("centerV"),
        "alignBottom" => align("bottom"),
        "distributeH" => return go(distribute(true)),
        "distributeV" => return go(distribute(false)),
        "offset" => open_offset_dialog(),
        "boolUnion" => return go(run_combine("union")),
        "boolSubtract" => return go(run_combine("subtract")),
        "boolIntersect" => return go(run_combine("intersect")),
        "splitByLine" => {
            return go(async {
                let sel = selected();
                let r = checked_op("split", &sel, hv("splitByLines"), obj(&[])).await?;
                apply_op(&r, "ops.splitDone");
                Ok(())
            })
        }
        "fillet" => open_fillet_dialog(),
        "imageMask" => image_mask(),
        "imageSplit" => {
            go(image_split());
        }
        "patternFill" => open_pattern_dialog(),
        "weldScore" => return go(weld_score()),
        "centerFix" => center_fix(),
        "nest" => open_nest_dialog(),
        "strips" => open_strips_dialog(),
        "surface" => {
            if hc("getMachineMode", &[]) != "mill" {
                log(&t("face.spoil.millOnly"));
                return u;
            }
            let b = hc("bedSizeMm", &[]);
            let o = obj(&[
                ("x0", 0.into()),
                ("y0", 0.into()),
                ("w", get(&b, "w")),
                ("h", get(&b, "h")),
                ("thick", 0.into()),
                ("height", 0.into()),
                ("spoil", true.into()),
                ("bed", b),
            ]);
            hc("openFacingDialog", &[o, log_fn()]);
        }
        "shapeLib" => return hc("openShapeLibrary", &[log_fn()]),
        "testCardRead" => {
            let run = hc("runInSelection", &[ja(&selected()).into()]);
            if get(&run, "type") == "testCard" {
                let id = get(&run, "id");
                let list: Array = shapes(&app()).into_iter().filter(|s| get(&get(s, "gen"), "id") == id).collect();
                hc("openTestCardRead", &[list.into(), get(&run, "s"), log_fn()]);
            }
        }
        "qrCode" => return hc("openQrDialog", &[log_fn(), done_ck()]),
        "editGenerator" => {
            let sel = selected();
            let run = hc("runInSelection", &[ja(&sel).into()]);
            let qr = sel.iter().find(|s| get(s, "qrData").is_truthy()).cloned();
            if run.is_truthy() {
                hc("editRun", &[run, log_fn(), done_ck()]);
            } else if let Some(qr) = qr {
                hc("openQrDialog", &[log_fn(), done_ck(), qr]);
            }
        }
        "serial" => return hc("openSerialDialog", &[log_fn(), done_ck()]),
        "thickness" => return hc("openThicknessDialog", &[log_fn(), done_ck()]),
        "dogbone" => return hc("openDogboneDialog", &[log_fn(), done_ck()]),
        "view3d" => return hc("openView3D", &[]),
        "stlExport" => return hc("openStlExport", &[log_fn()]),
        "nodeGraph" => return hc("openNodeEditor", &[log_fn()]),
        "tiles" => open_tile_dialog(),
        "seamSplit" => return hc("openSplitPanel", &[]),
        "longBoard" => return hc("openLongBoard", &[log_fn()]),
        "duplicateDialog" => open_duplicate_dialog(),
        "array" => return hc("openArrayDialog", &[]),
        "copiesOnPath" => return hc("openCopiesOnPathDialog", &[]),
        "perforate" => return hc("openPerforateDialog", &[]),
        "stencilBridge" => return hc("openStencilDialog", &[log_fn(), redraw_fn(), done_ck()]),
        "fontTest" => return hc("openFontTester", &[log_fn()]),
        "dimNames" => {
            let _ = crate::calcfld::open_names();
            return JsValue::UNDEFINED;
        }
        "textOnPath" => return hc("openTextOnPathDialog", &[]),
        "simplify" => return hc("openSimplifyDialog", &[]),
        "dedupe" => return hc("openDedupeDialog", &[]),
        "cutStart" => return hc("openCutStartDialog", &[]),
        "reverseDir" => return hc("reverseDirection", &[]),
        "importFile" => {
            hc("importWithDialog", &[]);
        }
        "reimport" => return hc("openReimport", &[log_fn()]),
        "openProject" => {
            hc("openProjectWithDialog", &[]);
        }
        "recentProjects" => {
            hc("openStartPage", &[false.into()]);
        }
        "saveProject" => {
            hc("saveProject", &[false.into()]);
        }
        "saveProjectAs" => {
            hc("saveProject", &[true.into()]);
        }
        "zoomFit" => zoom_fit(),
        "cmdLine" => return hc("toggleCmdLine", &[]),
        "joinLines" => return go(join_lines()),
        "explode" => return go(explode_shapes()),
        "stretch" => return hc("runCommand", &["stretch".into()]),
        "scaleRef" => return hc("runCommand", &["scale".into()]),
        "ortho" => toggle_ortho(),
        "body3d" => return hc("openBodyDialog", &[log_fn(), false.into(), redraw_fn()]),
        "extrude" => return hc("openBodyDialog", &[log_fn(), true.into(), redraw_fn()]),
        "exportVector" => {
            let btn = mcall(&doc(), "querySelector", &[r#"[data-fly="file"] [data-fly-btn]"#.into()]);
            return hc("openExportMenu", &[btn]);
        }
        "toolSelect" => return hc("setTool", &["select".into()]),
        "toolPan" => return hc("setTool", &["pan".into()]),
        "toolLine" => return hc("setTool", &["line".into()]),
        "toolRect" => return hc("setTool", &["rect".into()]),
        "toolEllipse" => return hc("setTool", &["ellipse".into()]),
        "toolPolygon" => return hc("setTool", &["polygon".into()]),
        "toolArc" => return hc("setTool", &["arc".into()]),
        "toolText" => return hc("setTool", &["text".into()]),
        "toolMeasure" => return hc("setTool", &["measure".into()]),
        _ => {}
    }
    u
}

fn copy() {
    let sel = selected();
    if sel.is_empty() {
        return;
    }
    let clip: Vec<JsValue> = sel.iter().map(|s| hc("cloneShape", &[s.clone()])).collect();
    st(|s| {
        s.clip = clip;
        s.paste = 0.0;
    });
    log(&tv("edit.copied", &[("n", (sel.len() as f64).into())]));
}

fn delete() {
    let st = app();
    let k = len(&get(&st, "selectedShapeIds"));
    if !(k != 0.0) {
        return;
    }
    let ids = set_of(arr(&get(&st, "selectedShapeIds")));
    set_shapes(&st, shapes(&st).into_iter().filter(|s| !ids.has(&get(s, "id"))).collect());
    set_sel(&st, Array::new());
    log(&tv("edit.deleted", &[("n", k.into())]));
    done();
}

fn select_same_size() {
    let st = app();
    let sel = selected();
    if sel.is_empty() {
        log(&t("selsim.needOne"));
        return;
    }
    let m = mm();
    let all = shapes(&st);
    let sizes: Array = units(&all)
        .into_iter()
        .filter_map(|members| {
            let b = hc("groupBounds", &[ja(&members).into()]);
            if !b.is_truthy() {
                return None;
            }
            let key = unit_key(&members[0]);
            Some(obj(&[
                ("key", key),
                ("w", ((n(&b, "maxX") - n(&b, "minX")) / m).into()),
                ("h", ((n(&b, "maxY") - n(&b, "minY")) / m).into()),
            ]))
        })
        .collect();
    // gleich große Teile: nur Rust (WebAssembly) sucht; nur bekannte Schlüssel gelten, sonst wird nichts gewählt
    let refs: Array = set_of(sel.iter().map(unit_key)).values().into_iter().map(|v| v.unwrap_or_default()).collect();
    let known = set_of(sizes.iter().map(|u| get(&u, "key")));
    let ok = f1(move |r| {
        (Array::is_array(&r) && Array::from(&r).iter().all(|k| k.is_string() && known.has(&k))).into()
    });
    let call_args: Array = [JsValue::from("unitsOfSameSize"), sizes.into(), refs.into(), hv("SIZE_TOL_MM")].iter().collect();
    let found = hc("ruleNow", &[call_args.into(), Array::new().into(), ok]);
    let keys = set_of(arr(&found));
    set_sel(&st, all.iter().filter(|s| keys.has(&unit_key(s))).map(|s| get(s, "id")).collect());
    log(&tv("selsim.size", &[("n", keys.size().into())]));
    done();
}

/// Kopien mit neuen IDs und eigenen Gruppen, um offset_px nach rechts unten versetzt. linked = verknüpfte Kopien
fn make_copies(source: &[JsValue], offset_px: f64, linked: bool) -> Vec<JsValue> {
    let group_map = Map::new();
    let gen_map = Map::new();
    let out: Vec<JsValue> = source
        .iter()
        .map(|s| {
            let c = hc("cloneShape", &[s.clone()]);
            sv(&c, "id", hc("newId", &[]));
            del(&c, "ngOut"); // Kopie gehört nicht mehr zum Ergebnis des Knotengraphen
            del(&c, "from3d"); // Kopie einer Fräsform aus dem 3D-Körper: wird beim nächsten Erzeugen nicht mitgelöscht
            let gen = get(&c, "gen");
            if gen.is_truthy() {
                // Kopie eines Generator-Laufs = eigener Lauf
                let gid = get(&gen, "id");
                if !gen_map.has(&gid) {
                    gen_map.set(&gid, &hc("newId", &[]));
                }
                sv(&gen, "id", gen_map.get(&gid));
            }
            let grp = get(&c, "groupId");
            if grp.is_truthy() {
                if !group_map.has(&grp) {
                    group_map.set(&grp, &format!("grp-{}", jstr(&hc("newId", &[]))).into());
                }
                sv(&c, "groupId", group_map.get(&grp));
            }
            hc("translateShape", &[c.clone(), offset_px.into(), (-offset_px).into()]);
            c
        })
        .collect();
    // Bedingungen (constrainTool.ts) auf die neuen Kennungen umschreiben; was auf nicht mitkopierte Formen zeigt, fällt weg
    let id_map = Map::new();
    for (i, s) in source.iter().enumerate() {
        id_map.set(&get(s, "id"), &get(&out[i], "id"));
    }
    for c in &out {
        let gc = get(c, "gcons");
        if !gc.is_truthy() {
            continue;
        }
        let list: Array = arr(&gc)
            .into_iter()
            .filter(|g| {
                let ns = or(get(g, "ns"), Object::new().into());
                Object::keys(ns.unchecked_ref::<Object>()).iter().all(|id| id_map.has(&id))
            })
            .map(|g| {
                let m = js_sys::JSON::parse(&js_sys::JSON::stringify(&g).map(String::from).unwrap_or_default()).unwrap_or_default();
                for k in ["a", "b", "c", "d", "p", "q"] {
                    let r = get(&m, k);
                    if get(&r, "id").is_truthy() {
                        sv(&r, "id", id_map.get(&get(&r, "id")));
                    }
                }
                let ns = get(&m, "ns");
                let e = Object::new();
                if let Some(nso) = ns.dyn_ref::<Object>() {
                    for kv in Object::entries(nso).iter() {
                        let key = id_map.get(&at(&kv, 0));
                        let _ = Reflect::set(&e, &key, &at(&kv, 1));
                    }
                }
                sv(&m, "ns", e);
                m
            })
            .collect();
        let empty = list.length() == 0;
        sv(c, "gcons", list);
        if empty {
            del(c, "gcons");
        }
    }
    // Inseln einer bestimmten Tasche (Fräsformen aus dem 3D-Körper): auf die kopierte Tasche zeigen
    for c in &out {
        let isl = get(c, "islandFor");
        if Array::is_array(&isl) {
            let l: Array = arr(&isl)
                .into_iter()
                .map(|id| {
                    let v = id_map.get(&id);
                    if v.is_null() || v.is_undefined() {
                        id
                    } else {
                        v
                    }
                })
                .collect();
            sv(c, "islandFor", l);
        }
    }
    // 3D-Schritte (bodyDialog.ts): Profil auf die neuen Kennungen, nur wenn alle Profil-Formen mitkopiert wurden
    for c in &out {
        let f3 = get(c, "feat3d");
        if !f3.is_truthy() {
            continue;
        }
        let l: Array = arr(&f3)
            .into_iter()
            .filter(|f| arr(&get(f, "profile")).iter().all(|id| id_map.has(id)))
            .map(|f| {
                let o = spread(&f);
                let _ = Reflect::set(&o, &"id".into(), &format!("f-{}", jstr(&hc("newId", &[]))).into());
                let p: Array = arr(&get(&f, "profile")).iter().map(|id| id_map.get(id)).collect();
                let _ = Reflect::set(&o, &"profile".into(), &p);
                JsValue::from(o)
            })
            .collect();
        let empty = l.length() == 0;
        sv(c, "feat3d", l);
        if empty {
            del(c, "feat3d");
        }
    }
    if linked {
        hc("markLinked", &[ja(source).into(), ja(&out).into()]);
    } else {
        for c in &out {
            del(c, "linkFrame"); // a plain copy of an original is no original itself
        }
    }
    out
}

fn insert_copies(source: &[JsValue], offset_px: f64, linked: bool) {
    let st = app();
    let copies = make_copies(source, offset_px, linked);
    set_shapes(&st, concat(&get(&st, "shapes"), &copies));
    set_sel(&st, ids_of(&copies));
    if linked {
        let k = set_of(copies.iter().map(unit_key)).size();
        log(&tv("link.made", &[("n", k.into())]));
    } else {
        log(&tv("edit.pasted", &[("n", (copies.len() as f64).into())]));
    }
    done();
}

async fn transform_selection(name: String) -> Result<(), JsValue> {
    let b = hc("selectionBounds", &[]);
    if !b.is_truthy() {
        return Ok(());
    }
    let (x, y) = ((n(&b, "minX") + n(&b, "maxX")) / 2.0, (n(&b, "minY") + n(&b, "maxY")) / 2.0);
    let op = match name.as_str() {
        "mirrorH" => obj(&[("kind", "scale".into()), ("ox", x.into()), ("oy", y.into()), ("sx", (-1).into()), ("sy", 1.into())]),
        "mirrorV" => obj(&[("kind", "scale".into()), ("ox", x.into()), ("oy", y.into()), ("sx", 1.into()), ("sy", (-1).into())]),
        "rotateLeft" => obj(&[("kind", "rotate".into()), ("cx", x.into()), ("cy", y.into()), ("angle", std::f64::consts::FRAC_PI_2.into())]),
        _ => obj(&[("kind", "rotate".into()), ("cx", x.into()), ("cy", y.into()), ("angle", (-std::f64::consts::FRAC_PI_2).into())]),
    };
    let sel = selected();
    // nur Rust ändert die Formen (shapes.rs, shape_check als WebAssembly); lange Texte (Bilddaten) gehen als Platzhalter mit.
    // Ohne brauchbare Antwort bleibt alles, wie es ist
    let holder = Reflect::construct(&hv("Holder").unchecked_into::<Function>(), &Array::new())?;
    let packed = mcall(&holder, "pack", &[ja(&sel).into()]);
    let job = obj(&[("job", obj(&[("kind", "transform".into()), ("op", op), ("shapes", packed)]))]);
    let r = hc("rustNow", &["shape_check".into(), job]);
    let fits = Array::is_array(&r) && len(&r) == sel.len() as f64 && {
        let list = arr(&r);
        list.iter().enumerate().all(|(i, x)| x.is_truthy() && get(x, "id") == get(&sel[i], "id"))
    };
    let got = if fits { mcall(&holder, "unpack", &[r]) } else { JsValue::NULL };
    if !got.is_truthy() {
        log(&t("edit.noRust"));
        return Ok(());
    }
    for (i, s) in sel.iter().enumerate() {
        let g = at(&got, i as u32);
        for k in Object::keys(s.unchecked_ref::<Object>()).iter() {
            if !Reflect::has(g.unchecked_ref::<Object>(), &k).unwrap_or(false) {
                let _ = Reflect::delete_property(s.unchecked_ref::<Object>(), &k);
            }
        }
        Object::assign(s.unchecked_ref::<Object>(), g.unchecked_ref::<Object>());
    }
    done();
    Ok(())
}

/// Ausrichten: Mehrere Teile (Gruppen zählen als ein Teil) an der Auswahl ausrichten.
/// Ist nur ein Teil ausgewählt, wird es am Arbeitsbereich (Bett) ausgerichtet.
fn align(kind: &str) {
    let sel = selected();
    if sel.is_empty() {
        return;
    }
    let us = units(&sel);
    let m = mm();
    let (rx0, ry0, rx1, ry1) = if us.len() == 1 {
        let bed = hc("bedSizeMm", &[]);
        (0.0, 0.0, n(&bed, "w") * m, n(&bed, "h") * m)
    } else {
        let r = hc("groupBounds", &[ja(&sel).into()]);
        (n(&r, "minX"), n(&r, "minY"), n(&r, "maxX"), n(&r, "maxY"))
    };
    for members in us {
        let b = hc("groupBounds", &[ja(&members).into()]);
        let (bx0, by0, bx1, by1) = (n(&b, "minX"), n(&b, "minY"), n(&b, "maxX"), n(&b, "maxY"));
        let mut dx = 0.0;
        let mut dy = 0.0;
        match kind {
            "left" => dx = rx0 - bx0,
            "right" => dx = rx1 - bx1,
            "centerH" => dx = (rx0 + rx1) / 2.0 - (bx0 + bx1) / 2.0,
            "bottom" => dy = ry0 - by0,
            "top" => dy = ry1 - by1,
            _ => dy = (ry0 + ry1) / 2.0 - (by0 + by1) / 2.0,
        }
        for s in &members {
            hc("translateShape", &[s.clone(), dx.into(), dy.into()]);
        }
    }
    done();
}

/// „Ebene“ je Maschine: Laser-Ebene, Plasma-Schnitt; an der Fräse Werkzeug + Bearbeitungsart + Tiefe
fn layer_key(s: &JsValue) -> JsValue {
    let mode = hc("getMachineMode", &[]);
    let nn = |v: JsValue| if v.is_null() || v.is_undefined() { JsValue::from("") } else { v };
    if mode == "laser" {
        return nn(get(&hc("effectiveLayer", &[s.clone()]), "id"));
    }
    if mode == "plasma" {
        return nn(get(&hc("cutForShape", &[s.clone()]), "id"));
    }
    let a: Array = [nn(get(s, "toolId")), nn(get(s, "millingMode")), nn(get(s, "millingDepth"))].iter().collect();
    a.join("|").into()
}

/// Gleichmäßig verteilen: gleiche Lücken zwischen 3 oder mehr Teilen (Gruppen zählen als ein Teil)
async fn distribute(x_axis: bool) -> Result<(), JsValue> {
    let list = units(&selected());
    let items: Array = list
        .iter()
        .map(|m| {
            let b = hc("groupBounds", &[ja(m).into()]);
            if x_axis {
                obj(&[("min", get(&b, "minX")), ("max", get(&b, "maxX"))])
            } else {
                obj(&[("min", get(&b, "minY")), ("max", get(&b, "maxY"))])
            }
        })
        .collect();
    // in the app Rust works out the moves (editmath.rs, edit_math_check), without Rust the window does
    let it = items.clone();
    let ts = f0(move || {
        let x = hc("distributeDeltas", &[it.clone().into()]);
        if x.is_truthy() {
            obj(&[("deltas", Array::from(&get(&x, "deltas")).into()), ("gap", get(&x, "gap"))])
        } else {
            JsValue::NULL
        }
    });
    let k = items.length() as f64;
    let usable = f1(move |x| {
        let finite = |v: &JsValue| v.as_f64().is_some_and(f64::is_finite);
        (x.is_null()
            || (len(&get(&x, "deltas")) == k && arr(&get(&x, "deltas")).iter().all(finite) && finite(&get(&x, "gap"))))
        .into()
    });
    let args = obj(&[("job", obj(&[("op", "distribute".into()), ("items", items.into())]))]);
    let r = aw(read_in_rust("edit_math_check", args, ts, Some(usable))?).await?;
    if !r.is_truthy() {
        log(&t("dist.needThree"));
        return Ok(());
    }
    let deltas = get(&r, "deltas");
    for (i, m) in list.iter().enumerate() {
        let d = at(&deltas, i as u32);
        for s in m {
            let (dx, dy) = if x_axis { (d.clone(), JsValue::from(0)) } else { (JsValue::from(0), d.clone()) };
            hc("translateShape", &[s.clone(), dx, dy]);
        }
    }
    let gap = n(&r, "gap");
    let key = if gap < 0.0 { "dist.overlap" } else { "dist.done" };
    log(&tv(key, &[("n", (list.len() as f64).into()), ("gap", crate::fixw::fixed(gap / mm(), 2).into())]));
    done();
    Ok(())
}

/// Ansicht so zoomen, dass Bett und alle Formen sichtbar sind
fn zoom_fit() {
    let st = app();
    let bed = hc("bedSizeMm", &[]);
    // alle Betten zeigen (bei mehreren liegen sie nebeneinander), oben Platz für die Bett-Namen
    let mut b = hc("allBedsBounds", &[]);
    if jnum(&hc("bedCount", &[])) > 1.0 {
        let y = n(&b, "maxY") + 24.0 / Math::max(0.05, n(&st, "scale"));
        sv(&b, "maxY", y);
    }
    let sb = hc("groupBounds", &[get(&st, "shapes")]);
    if sb.is_truthy() {
        b = obj(&[
            ("minX", Math::min(n(&b, "minX"), n(&sb, "minX")).into()),
            ("minY", Math::min(n(&b, "minY"), n(&sb, "minY")).into()),
            ("maxX", Math::max(n(&b, "maxX"), n(&sb, "maxX")).into()),
            ("maxY", Math::max(n(&b, "maxY"), n(&sb, "maxY")).into()),
        ]);
    }
    let canvas = st_canvas();
    let w = n(&canvas, "width");
    let hh = n(&canvas, "height") - 22.0;
    let margin = 40.0;
    let scale = Math::min(
        (w - margin * 2.0) / (n(&b, "maxX") - n(&b, "minX")),
        (hh - margin * 2.0) / (n(&b, "maxY") - n(&b, "minY")),
    );
    sv(&st, "scale", scale);
    let bed_h = n(&bed, "h") * mm();
    // Mitte der Box in die Mitte des Canvas
    let cx = (n(&b, "minX") + n(&b, "maxX")) / 2.0;
    let cy = (n(&b, "minY") + n(&b, "maxY")) / 2.0;
    sv(&st, "offsetX", w / 2.0 - cx * scale);
    sv(&st, "offsetY", hh / 2.0 - (bed_h - cy) * scale);
    redraw();
}
fn st_canvas() -> JsValue {
    st(|s| s.canvas.clone())
}

/// Ortho ein/aus (F8, Befehl ORTHO, Haken in der Leiste)
fn toggle_ortho() {
    let o = hv("options");
    let on = !get(&o, "ortho").is_truthy();
    sv(&o, "ortho", on);
    hc("saveOptions", &[]);
    let bx = byid("opt-ortho");
    if bx.is_truthy() {
        sv(&bx, "checked", get(&o, "ortho"));
    }
    log(&t(if get(&o, "ortho").is_truthy() { "ortho.on" } else { "ortho.off" }));
    redraw();
}

/// Formen-Eigenschaften (Werkzeug, Tiefe, Ebene …) behalten, Geometrie neu als Polylinie
fn as_polyline(like: &JsValue, pts: &JsValue, closed: &JsValue) -> JsValue {
    let c = hc("cloneShape", &[like.clone()]);
    sv(&c, "id", hc("newId", &[]));
    sv(&c, "type", "polyline");
    let p: Array = arr(pts).iter().map(|p| JsValue::from(spread(p))).collect();
    sv(&c, "points", p);
    sv(&c, "closed", closed.clone());
    for k in ["midX", "midY", "bez", "tabPts", "gcons", "feat3d", "textData", "radius"] {
        del(&c, k);
    }
    if get(&c, "tabMode") == "manual" {
        sv(&c, "tabMode", "auto");
    }
    let mm_ = get(&c, "millingMode");
    if !closed.is_truthy() && (mm_ == "outside" || mm_ == "inside" || mm_ == "pocket") {
        sv(&c, "millingMode", "on-line");
    }
    hc("updatePolylineBounds", &[c.clone()]);
    c
}

/// Offene Linien für den Versatz: offene Polylinien, Linien, Bögen
fn is_open_line(s: &JsValue) -> bool {
    let k = ty(s);
    !get(s, "textData").is_truthy()
        && ((k == "polyline" && !get(s, "closed").is_truthy() && len(&get(s, "points")) >= 2.0) || k == "line" || k == "arc")
}
fn first_pts(s: &JsValue) -> JsValue {
    get(&at(&hc("shapeToPaths", &[s.clone()]), 0), "pts")
}

/// Verbinden (Join): offene Linien der Auswahl, deren Enden sich treffen, werden ein Linienzug
async fn join_lines() -> Result<(), JsValue> {
    let st = app();
    let sel: Vec<JsValue> = selected().into_iter().filter(is_open_line).collect();
    if sel.len() < 2 {
        log(&t("join.select"));
        return Ok(());
    }
    let sel_a = ja(&sel);
    let items: Array = sel.iter().map(|s| obj(&[("ref", s.clone()), ("pts", or(first_pts(s), Array::new().into()))])).collect();
    let tol = 0.05 * mm();
    // in der App verbindet Rust (pathops.rs, op "joinOpen") und nennt die Linien mit ihrer Stelle in der Auswahl
    let rp: Array = items.iter().map(|i| hc("rustPts", &[get(&i, "pts")])).collect();
    let args = obj(&[("job", obj(&[("op", "joinOpen".into()), ("items", rp.into()), ("tol", tol.into())]))]);
    let (s1, it) = (sel_a.clone(), items.clone());
    let ts = f0(move || hc("joinOpenSummary", &[s1.clone().into(), hc("joinOpen", &[it.clone().into(), tol.into()])]));
    let s2 = sel_a.clone();
    let usable = f1(move |r| {
        (Array::is_array(&r) && arr(&r).iter().all(|c| arr(&get(c, "from")).iter().all(|i| idx(&s2, i).is_truthy()))).into()
    });
    let sum = aw(read_in_rust("path_op_check", args, ts, Some(usable))?).await?;
    let mut made: Vec<JsValue> = vec![];
    let shapes_a = Array::from(&get(&st, "shapes"));
    let mut shapes_a: Array = shapes_a.iter().collect();
    let mut joined = 0.0;
    for c in arr(&sum) {
        let from: Vec<JsValue> = arr(&get(&c, "from")).iter().map(|i| idx(&sel_a, i)).collect();
        if from.len() < 2 {
            continue;
        }
        let first = &from[0];
        let closed = get(&c, "closed");
        let nw = as_polyline(first, &get(&c, "pts"), &closed);
        if closed.is_truthy() && get(first, "millingMode") == "on-line" {
            sv(&nw, "millingMode", "on-line");
        }
        let gone = set_of(from.iter().map(|s| get(s, "id")));
        let pos = shapes_a.index_of(first, 0);
        shapes_a = shapes_a.iter().filter(|s| !gone.has(&get(s, "id"))).collect();
        // wie splice(Math.min(at, length), 0, n): at = -1 heißt vor dem letzten Eintrag
        let l = shapes_a.length() as i64;
        let k = (pos as i64).min(l);
        let start = if k < 0 { (l + k).max(0) } else { k };
        shapes_a.splice(start as u32, 0, &nw);
        made.push(nw);
        joined += from.len() as f64;
    }
    if made.is_empty() {
        log(&t("join.none"));
        return Ok(());
    }
    set_shapes(&st, shapes_a);
    set_sel(&st, ids_of(&made));
    let closed_n = made.iter().filter(|s| get(s, "closed").is_truthy()).count() as f64;
    log(&tv("join.done", &[("n", joined.into()), ("m", (made.len() as f64).into()), ("c", closed_n.into())]));
    done();
    Ok(())
}

/// Auflösen (Explode): Linienzüge der Auswahl in einzelne Strecken; Gruppen werden aufgelöst
async fn explode_shapes() -> Result<(), JsValue> {
    let st = app();
    let sel = selected();
    if sel.is_empty() {
        log(&t("explode.select"));
        return Ok(());
    }
    let (mut pieces, mut ungrouped, mut skipped) = (0.0, 0.0, 0.0);
    let mut made: Vec<JsValue> = vec![];
    let mut todo: Vec<(JsValue, JsValue)> = vec![];
    for s in &sel {
        if get(s, "groupId").is_truthy() {
            del(s, "groupId");
            ungrouped += 1.0;
        }
        if ty(s) != "polyline" && ty(s) != "rect" {
            continue;
        }
        let np = get(&get(s, "points"), "length");
        let np = if np.is_truthy() { jnum(&np) } else { 0.0 };
        if get(s, "textData").is_truthy() || np > 2000.0 {
            skipped += 1.0;
            continue;
        }
        let p = at(&hc("shapeToPaths", &[s.clone()]), 0);
        if !p.is_truthy() || len(&get(&p, "pts")) < 3.0 {
            continue;
        }
        todo.push((s.clone(), p));
    }
    // in der App zerlegt Rust (pathops.rs, op "explode"), sonst joinExplode.ts – je Form die Strecken
    let segs_list = if !todo.is_empty() {
        let list: Array = todo.iter().map(|(_, p)| hc("rustPath", &[p.clone()])).collect();
        let args = obj(&[("job", obj(&[("op", "explode".into()), ("list", list.into())]))]);
        let paths: Vec<JsValue> = todo.iter().map(|(_, p)| p.clone()).collect();
        let ts = f0(move || {
            paths
                .iter()
                .map(|p| {
                    let segs = hc("explodePath", &[get(p, "pts"), get(p, "closed")]);
                    JsValue::from(arr(&segs).iter().map(|sg| hc("rustPts", &[sg.clone()])).collect::<Array>())
                })
                .collect::<Array>()
                .into()
        });
        let k = todo.len() as f64;
        let usable = f1(move |r| (Array::is_array(&r) && len(&r) == k).into());
        aw(read_in_rust("path_op_check", args, ts, Some(usable))?).await?
    } else {
        Array::new().into()
    };
    let mut shapes_a: Array = arr(&get(&st, "shapes")).iter().collect();
    for (k, (s, _)) in todo.iter().enumerate() {
        let segs = at(&segs_list, k as u32);
        if len(&segs) < 2.0 {
            continue;
        }
        let parts: Vec<JsValue> = arr(&segs)
            .iter()
            .map(|sg| {
                let ab: Array = [at(sg, 0), at(sg, 1)].iter().collect();
                as_polyline(s, &ab.into(), &false.into())
            })
            .collect();
        let pos = shapes_a.index_of(s, 0);
        if pos < 0 {
            continue; // inzwischen gelöscht
        }
        let mut v: Vec<JsValue> = shapes_a.iter().collect();
        let _ = v.splice(pos as usize..pos as usize + 1, parts.iter().cloned());
        shapes_a = ja(&v);
        pieces += parts.len() as f64;
        made.extend(parts);
    }
    if pieces == 0.0 && ungrouped == 0.0 {
        log(&t(if skipped > 0.0 { "explode.tooMany" } else { "explode.none" }));
        return Ok(());
    }
    set_shapes(&st, shapes_a);
    if !made.is_empty() {
        set_sel(&st, ids_of(&made));
    }
    log(&tv("explode.done", &[("n", pieces.into()), ("g", ungrouped.into())]));
    done();
    Ok(())
}

/// Versatz-Fenster (cmdw.rs); hier nur, was danach mit der Zeichnung geschieht
fn open_offset_dialog() {
    let sel: Vec<JsValue> = selected().into_iter().filter(|s| hc("isClosedShape", &[s.clone()]).is_truthy()).collect();
    let open: Vec<JsValue> = selected().into_iter().filter(is_open_line).collect();
    if sel.is_empty() && open.is_empty() {
        log(&t("offset.selectFirst"));
        return;
    }
    later(move || {
        let (has_closed, has_open) = (!sel.is_empty(), !open.is_empty());
        let run = Closure::<dyn Fn(JsValue, JsValue, JsValue, JsValue)>::new(move |dist: JsValue, dir: JsValue, del: JsValue, side: JsValue| {
            let d = jnum(&dist) * mm();
            if !sel.is_empty() {
                make_offsets(&sel, d, &jstr(&dir), del.is_truthy());
            }
            if !open.is_empty() {
                if side == "both" {
                    make_open_offsets(&open, d, None, del.is_truthy(), !sel.is_empty());
                } else {
                    pick_offset_side(open.clone(), d, del.is_truthy(), !sel.is_empty());
                }
            }
        })
        .into_js_value();
        let _ = crate::cmdw::offset_open(obj(&[
            ("t", hv("t")),
            ("hasClosed", has_closed.into()),
            ("hasOpen", has_open.into()),
            ("run", run),
        ]));
    });
}

/// Versatz offener Linien (offsetopen.rs). at = Punkt für die Seite (geklickt), None = beide Seiten.
/// keep_sel: die eben erzeugten geschlossenen Versätze bleiben mit ausgewählt
fn make_open_offsets(open: &[JsValue], d: f64, at_pt: Option<JsValue>, delete_original: bool, keep_sel: bool) {
    let st = app();
    let gid = format!("offs-{}", jstr(&hc("newId", &[])));
    let mut created: Vec<JsValue> = vec![];
    let m = mm();
    for s in open {
        let pts = first_pts(s);
        if !pts.is_truthy() || len(&pts) < 2.0 {
            continue;
        }
        let sides: Vec<f64> = match &at_pt {
            Some(p) => vec![jnum(&hc("sideOf", &[pts.clone(), p.clone()]))],
            None => vec![1.0, -1.0],
        };
        for k in sides {
            let tol = 0.01 * m;
            // nur Rust (offsetopen.rs, sofort als WebAssembly)
            let lines = hc("offsetOpenPath", &[pts.clone(), (d * k).into(), tol.into()]);
            for line in arr(&lines) {
                created.push(hc(
                    "createPolyline",
                    &[line, false.into(), "on-line".into(), obj(&[("groupId", gid.as_str().into())])],
                ));
            }
        }
    }
    if delete_original {
        let ids = set_of(open.iter().map(|s| get(s, "id")));
        set_shapes(&st, shapes(&st).into_iter().filter(|s| !ids.has(&get(s, "id"))).collect());
    }
    set_shapes(&st, concat(&get(&st, "shapes"), &created));
    let mut sel: Vec<JsValue> = if keep_sel { arr(&get(&st, "selectedShapeIds")) } else { vec![] };
    sel.extend(created.iter().map(|c| get(c, "id")));
    set_sel(&st, ja(&sel));
    log(&if created.is_empty() {
        t("offset.openNone")
    } else {
        tv("offset.created", &[("n", (created.len() as f64).into())])
    });
    done();
}

/// Offene Linien: Seite mit der Maus wählen – Vorschau gelb gestrichelt, Klick erzeugt, Esc bricht ab
fn pick_offset_side(open: Vec<JsValue>, d: f64, delete_original: bool, keep_sel: bool) {
    let paths: Vec<JsValue> = open.iter().map(first_pts).filter(|p| p.is_truthy() && len(p) >= 2.0).collect();
    let pick = hv("pick");
    let clear = {
        let pick = pick.clone();
        move || {
            for k in ["hook", "move", "cancel", "lines"] {
                sv(&pick, k, JsValue::NULL);
            }
        }
    };
    log(&t("offset.pickSide"));
    sv(&pick, "from", JsValue::NULL);
    let p2 = pick.clone();
    let mv = Closure::<dyn Fn(JsValue)>::new(move |p: JsValue| {
        let lines: Array = paths
            .iter()
            .flat_map(|pts| {
                let side = jnum(&hc("sideOf", &[pts.clone(), p.clone()]));
                arr(&hc("offsetOpenPath", &[pts.clone(), (d * side).into(), (0.02 * mm()).into()]))
            })
            .collect();
        sv(&p2, "lines", lines);
    })
    .into_js_value();
    sv(&pick, "move", mv);
    let c1 = clear.clone();
    let hook = Closure::<dyn Fn(JsValue) -> JsValue>::new(move |p: JsValue| {
        let (c1, open) = (c1.clone(), open.clone());
        go(async move {
            c1();
            make_open_offsets(&open, d, Some(p), delete_original, keep_sel);
            aw(JsValue::UNDEFINED).await?;
            checkpoint();
            Ok(())
        })
    })
    .into_js_value();
    sv(&pick, "hook", hook);
    sv(&pick, "cancel", Closure::<dyn Fn()>::new(clear).into_js_value());
    redraw();
}

/// Löcher werden "andersherum" versetzt: Nach außen = Teil wird größer, also Löcher kleiner.
fn make_offsets(sel: &[JsValue], d: f64, dir: &str, delete_original: bool) {
    let st = app();
    let paths: Vec<JsValue> = sel
        .iter()
        .map(|s| at(&hc("shapeToPaths", &[s.clone()]), 0))
        .filter(|p| p.is_truthy() && get(p, "closed").is_truthy() && len(&get(p, "pts")) >= 3.0)
        .collect();
    let areas: Vec<f64> = paths.iter().map(|p| jnum(&hc("pathArea", &[get(p, "pts")])).abs()).collect();
    let mut created: Vec<JsValue> = vec![];
    let gid = format!("offs-{}", jstr(&hc("newId", &[])));
    for (i, p) in paths.iter().enumerate() {
        let p0 = at(&get(p, "pts"), 0);
        let mut depth = 0;
        for (j, q) in paths.iter().enumerate() {
            if j != i
                && areas[j] > areas[i]
                && hc("pointInPath", &[get(&p0, "x"), get(&p0, "y"), get(q, "pts")]).is_truthy()
            {
                depth += 1;
            }
        }
        let sign = if depth % 2 == 1 { -1.0 } else { 1.0 };
        let dists = if dir == "both" { vec![d, -d] } else if dir == "in" { vec![-d] } else { vec![d] };
        for dd in dists {
            for lp in arr(&hc("offsetPolygon", &[get(p, "pts"), (dd * sign).into(), 0.02.into()])) {
                let mode = if depth % 2 == 1 { "inside" } else { "outside" };
                created.push(hc("createPolyline", &[lp, true.into(), mode.into(), obj(&[("groupId", gid.as_str().into())])]));
            }
        }
    }
    if delete_original {
        let ids = set_of(sel.iter().map(|s| get(s, "id")));
        set_shapes(&st, shapes(&st).into_iter().filter(|s| !ids.has(&get(s, "id"))).collect());
    }
    set_shapes(&st, concat(&get(&st, "shapes"), &created));
    set_sel(&st, ids_of(&created));
    log(&if created.is_empty() { t("offset.none") } else { tv("offset.created", &[("n", (created.len() as f64).into())]) });
    done();
}

// ------------------------------------------------------------------ Verschachteln

/// gemerkte Einstellungen fürs Verschachteln (Abstand, Rand, Drehen, Löcher, Ecke, Richtung)
fn load_nest_options() -> JsValue {
    let def = || {
        obj(&[
            ("gapMm", 3.into()),
            ("marginMm", 3.into()),
            ("rotate", "90".into()),
            ("holes", false.into()),
            ("anchor", "bl".into()),
            ("dir", "right".into()),
            ("share", false.into()),
            ("strips", false.into()),
        ])
    };
    let Some(s) = crate::fixw::saved(NEST_KEY) else {
        return def();
    };
    #[allow(deprecated)]
    let num = |k: &str, d: f64| {
        let v = js_sys::Number::new(&get(&s, k)).value_of();
        if v.is_finite() && v >= 0.0 {
            v
        } else {
            d
        }
    };
    let rot = get(&s, "rotate");
    let rotate = if ["none", "90", "45", "auto"].iter().any(|x| rot == *x) { rot } else { "90".into() };
    let anc = get(&s, "anchor");
    let anchor = if arr(&hv("NEST_ANCHORS")).iter().any(|a| crate::fixw::same_value_zero(a, &anc)) { anc } else { "bl".into() };
    let dv = get(&s, "dir");
    let dir = if NEST_DIRS.iter().any(|x| dv == *x) { dv } else { "right".into() };
    obj(&[
        ("gapMm", num("gapMm", 3.0).into()),
        ("marginMm", num("marginMm", 3.0).into()),
        ("rotate", rotate),
        ("holes", get(&s, "holes").is_truthy().into()),
        ("anchor", anchor),
        ("dir", dir),
        ("share", get(&s, "share").is_truthy().into()),
        ("strips", get(&s, "strips").is_truthy().into()),
    ])
}

/// Was nicht aufs aktive Bett gepasst hat, kommt aufs nächste Bett (gibt es keins, wird eins angelegt) und wird
/// dort verschachtelt – so lange, bis alles liegt. Passt ein Teil nicht mal auf ein leeres Bett, ist es zu groß.
async fn spill_to_beds(opts: JsValue, failed_ids: JsValue, placed_here: JsValue) -> Result<(), JsValue> {
    let start = hc("activeBed", &[]);
    let mut used = vec![format!("{} ({})", jstr(&hc("bedName", &[start.clone()])), jstr(&placed_here))];
    let mut left = failed_ids;
    let mut guard = 0;
    while len(&left) > 0.0 && guard < 100 {
        let next = hc("nextBedSameMode", &[]); // only beds of the same machine type (bedmode.rs)
        let target = if jnum(&next) >= 0.0 { next } else { hc("addBed", &[]) };
        let was_empty = len(&hc("bedShapes", &[target.clone()])) == 0.0;
        let ids = set_of(arr(&left));
        hc("moveToBed", &[left.clone(), target.clone()]);
        hc("switchBed", &[target.clone()]);
        let only: Array = shapes(&app()).into_iter().filter(|s| ids.has(&get(s, "id"))).collect();
        let r = acall("nestShapesAsync", &[opts.clone(), only.into()]).await?;
        if get(&r, "placed").is_truthy() {
            used.push(format!("{} ({})", jstr(&hc("bedName", &[target.clone()])), jstr(&get(&r, "placed"))));
        }
        if !get(&r, "placed").is_truthy() && was_empty {
            log(&tv("nest.tooBig", &[("n", get(&r, "failed")), ("name", hc("bedName", &[]))]));
            break;
        }
        left = get(&r, "failedIds");
        guard += 1;
    }
    hc("switchBed", &[start]);
    zoom_fit();
    log(&tv("nest.spread", &[("list", used.join(", ").into())]));
    Ok(())
}

/// größte ausgewählte geschlossene Form (Fläche) – der Bezug für „in eigener Kontur“ und „Mittig fixieren“
fn largest_closed(sel: &[JsValue]) -> (JsValue, f64) {
    let mut best = JsValue::NULL;
    let mut best_a = 0.0;
    for s in sel {
        let p = arr(&hc("shapeToPaths", &[s.clone()]))
            .into_iter()
            .find(|q| get(q, "closed").is_truthy() && len(&get(q, "pts")) >= 3.0);
        let Some(p) = p else { continue };
        let a = jnum(&hc("pathArea", &[get(&p, "pts")])).abs();
        if a > best_a {
            best_a = a;
            best = s.clone();
        }
    }
    (best, best_a)
}

/// Umrandung fürs Verschachteln in einer eigenen Kontur: die größte ausgewählte geschlossene Form –
/// aber nur, wenn außer ihr (und ihrer Gruppe) noch etwas anderes ausgewählt ist
fn nest_container() -> JsValue {
    let sel = selected();
    let (best, _) = largest_closed(&sel);
    if !best.is_truthy() {
        return JsValue::NULL;
    }
    let bg = get(&best, "groupId");
    let others = sel.iter().filter(|s| **s != best && !(bg.is_truthy() && get(s, "groupId") == bg)).count();
    if others > 0 {
        best
    } else {
        JsValue::NULL
    }
}

/// Verschachteln-Fenster (cmdw.rs); hier nur das Verschachteln selbst
fn open_nest_dialog() {
    let st = app();
    if len(&get(&st, "shapes")) == 0.0 {
        log(&t("nest.empty"));
        return;
    }
    let container = nest_container();
    later(move || {
        let c2 = container.clone();
        let st2 = st.clone();
        let run = Closure::<dyn Fn(JsValue, JsValue, JsValue) -> JsValue>::new(move |opts: JsValue, overflow: JsValue, inside: JsValue| {
            let (container, st) = (c2.clone(), st2.clone());
            go(async move {
                // what is nested: the selection, otherwise everything (nest.ts decides the same way)
                let sel = selected();
                let list = if sel.is_empty() { shapes(&st) } else { sel };
                let share = get(&opts, "share").is_truthy();
                let opts: JsValue = if share {
                    let o = spread(&opts);
                    let _ = Reflect::set(&o, &"gapMm".into(), &cut_width(&list).into());
                    o.into()
                } else {
                    opts
                };
                // In eigener Kontur: die größte ausgewählte geschlossene Form ist die Umrandung, der Rest wird hineingelegt
                if inside.is_truthy() && container.is_truthy() {
                    let cg = get(&container, "groupId");
                    let keep = set_of(
                        shapes(&st).into_iter().filter(|s| *s == container || (cg.is_truthy() && get(s, "groupId") == cg)),
                    );
                    let parts: Array = selected().into_iter().filter(|s| !keep.has(s)).collect();
                    let o = spread(&opts);
                    let _ = Reflect::set(&o, &"container".into(), &container);
                    let r = acall("nestShapesAsync", &[o.into(), parts.clone().into()]).await?;
                    if !get(&r, "total").is_truthy() {
                        log(&t("nest.empty"));
                    } else if get(&r, "failed").is_truthy() {
                        log(&tv(
                            "nest.insidePartial",
                            &[("n", get(&r, "placed")), ("total", get(&r, "total")), ("failed", get(&r, "failed"))],
                        ));
                    } else {
                        log(&tv("nest.insideDone", &[("n", get(&r, "placed"))]));
                    }
                    let parts: Vec<JsValue> = parts.iter().collect();
                    after_nest(&parts, &get(&r, "failedIds"), &opts);
                    done();
                    checkpoint();
                    return Ok(());
                }
                let r = acall("nestShapesAsync", &[opts.clone()]).await?;
                if !get(&r, "total").is_truthy() {
                    log(&t("nest.empty"));
                } else if get(&r, "failed").is_truthy() && overflow.is_truthy() {
                    checkpoint();
                    spill_to_beds(opts.clone(), get(&r, "failedIds"), get(&r, "placed")).await?;
                } else if get(&r, "failed").is_truthy() {
                    log(&tv(
                        "nest.partial",
                        &[("n", get(&r, "placed")), ("total", get(&r, "total")), ("failed", get(&r, "failed"))],
                    ));
                } else {
                    log(&tv("nest.done", &[("n", get(&r, "placed"))]));
                }
                after_nest(&list, &get(&r, "failedIds"), &opts);
                done();
                checkpoint();
                Ok(())
            })
        })
        .into_js_value();
        let _ = crate::cmdw::nest_open(obj(&[
            ("t", hv("t")),
            ("o", load_nest_options()),
            ("n", len(&get(&st, "selectedShapeIds")).into()),
            ("container", container.is_truthy().into()),
            ("anchors", hv("NEST_ANCHORS")),
            ("run", run),
        ]));
    });
}

// ------------------------------------------------------------------ Verbindungsstege, gemeinsame Schnitte (joinstrips.rs)

/// Width of the cut in mm for these shapes: the cutter, the kerf of the plasma cut; the laser cuts on the line
fn cut_width(list: &[JsValue]) -> f64 {
    let mode = hc("getMachineMode", &[]);
    if mode == "laser" {
        return 0.0;
    }
    let one = |s: &JsValue| {
        let v = if mode == "plasma" { get(&hc("cutForShape", &[s.clone()]), "kerf") } else { get(&hc("toolForShape", &[s.clone()]), "diameter") };
        v.as_f64().filter(|v| v.is_finite()).unwrap_or(0.0)
    };
    let sided = |s: &&JsValue| ["outside", "inside"].contains(&jstr(&or(get(s, "millingMode"), "outside".into())).as_str());
    list.iter().filter(sided).map(one).fold(0.0, f64::max)
}
/// The sheet (stock) in mm
fn sheet() -> JsValue {
    let s = hc("getStock", &[]);
    Array::of4(&get(&s, "x"), &get(&s, "y"), &get(&s, "w"), &get(&s, "h")).into()
}

/// After nesting: push the parts together so that neighbours share one cut, then join them with strips
fn after_nest(list: &[JsValue], failed: &JsValue, opts: &JsValue) {
    let st = app();
    let failed = set_of(arr(failed));
    let here = set_of(shapes(&st));
    let parts: Vec<JsValue> = list.iter().filter(|s| here.has(s) && !failed.has(&get(s, "id"))).cloned().collect();
    if parts.is_empty() {
        return;
    }
    if get(opts, "share").is_truthy() {
        let mine = set_of(parts.iter().cloned());
        let others: Vec<JsValue> = shapes(&st).into_iter().filter(|s| !mine.has(s)).collect();
        let anchor = jstr(&get(opts, "anchor"));
        let to = Array::of2(&JsValue::from(if anchor.ends_with('r') { 1 } else { -1 }), &JsValue::from(if anchor.starts_with('t') { 1 } else { -1 }));
        let gap = cut_width(&parts);
        let r = hc(
            "rustNow",
            &[
                "join_strips".into(),
                obj(&[
                    ("op", "snug".into()),
                    ("shapes", hc("forRust", &[ja(&parts).into()])),
                    ("others", hc("forRust", &[ja(&others).into()])),
                    ("gap", gap.into()),
                    ("margin", get(opts, "marginMm")),
                    ("sheet", sheet()),
                    ("to", to.into()),
                ]),
            ],
        );
        for m in arr(&get(&r, "moves")) {
            let d = get(&m, "d");
            let (dx, dy) = (at(&d, 0), at(&d, 1));
            for i in arr(&get(&m, "i")) {
                if let Some(s) = i.as_f64().and_then(|i| parts.get(i as usize)) {
                    hc("translateShape", &[s.clone(), dx.clone(), dy.clone()]);
                }
            }
        }
        // laser and plasma cut the common line only once (the router goes along it twice, the second time through air)
        let on = obj(&[("shareCuts", true.into())]);
        let mode = hc("getMachineMode", &[]);
        if mode == "laser" {
            hc("setLaserSettings", &[on]);
        } else if mode == "plasma" {
            hc("setPlasmaSettings", &[on]);
        }
        log(&tv("nest.shared", &[("mm", gap.into())]));
    }
    if get(opts, "strips").is_truthy() {
        place_strips(&parts, &strip_options());
    }
}

fn strips_key() -> String {
    format!("cnc_craft_strips_{}", jstr(&hc("getMachineMode", &[])))
}
/// Strips: width and height in mm, how many per part (remembered for each kind of machine)
fn strip_options() -> JsValue {
    let mode = hc("getMachineMode", &[]);
    let wide = if mode == "laser" { 1.0 } else if mode == "plasma" { 4.0 } else { 5.0 };
    let s = crate::fixw::saved(&strips_key()).unwrap_or(JsValue::NULL);
    let num = |k: &str, d: f64, lo: f64, hi: f64| get(&s, k).as_f64().filter(|v| v.is_finite()).unwrap_or(d).clamp(lo, hi);
    obj(&[("width", num("width", wide, 0.2, 50.0).into()), ("height", num("height", 1.5, 0.1, 50.0).into()), ("count", num("count", 2.0, 1.0, 12.0).into())])
}

/// Holding strips between neighbouring parts and to the sheet (joinstrips.rs): sets the tabs of the shapes by hand
fn place_strips(list: &[JsValue], o: &JsValue) {
    let st = app();
    let mode = hc("getMachineMode", &[]);
    let mine = set_of(list.iter().cloned());
    let all = shapes(&st);
    let roles: Array = all
        .iter()
        .map(|s| -> JsValue {
            if get(s, "foldLine").is_truthy() || (mode == "plasma" && get(s, "plasmaOp") == "skip") {
                return "none".into();
            }
            if mode == "laser" {
                // only what the laser cuts; what it engraves doesn't matter here
                let lines = jstr(&get(&hc("effectiveLayer", &[s.clone()]), "mode")).contains("line");
                return if !lines { "none" } else if mine.has(s) { "auto" } else { "other" }.into();
            }
            let how = jstr(&or(get(s, "millingMode"), "outside".into()));
            match how.as_str() {
                "outside" if mine.has(s) => "outer",
                "inside" if mine.has(s) => "hole",
                _ => "other",
            }
            .into()
        })
        .collect();
    let cut = if mode == "laser" { 0.05 } else { cut_width(list) };
    let r = hc(
        "rustNow",
        &[
            "join_strips".into(),
            obj(&[
                ("op", "strips".into()),
                ("shapes", hc("forRust", &[ja(&all).into()])),
                ("roles", roles.into()),
                ("strip", get(o, "width")),
                ("cut", cut.into()),
                ("count", get(o, "count")),
                ("sheet", sheet()),
            ]),
        ],
    );
    let tabs = arr(&get(&r, "tabs"));
    for t in &tabs {
        let Some(s) = get(t, "i").as_f64().and_then(|i| all.get(i as usize)) else { continue };
        sv(s, "tabMode", "manual");
        sv(s, "tabPts", get(t, "pts"));
        sv(s, "tabLen", get(o, "width"));
        if mode == "mill" || !(n(s, "tabH") > 0.0) {
            sv(s, "tabH", get(o, "height"));
        }
    }
    if tabs.is_empty() {
        log(&t("strips.none"));
    } else {
        log(&tv("strips.done", &[("n", get(&r, "parts")), ("k", get(&r, "links")), ("f", get(&r, "toSheet"))]));
    }
    let loose = len(&get(&r, "loose"));
    if loose > 0.0 && !tabs.is_empty() {
        log(&tv("strips.loose", &[("n", loose.into())]));
    }
    for (k, key) in [("island", "strips.island"), ("close", "strips.close")] {
        if get(&r, k).is_truthy() {
            log(&tv(key, &[("n", get(&r, k))]));
        }
    }
}

fn open_strips_dialog() {
    let st = app();
    if len(&get(&st, "shapes")) == 0.0 {
        log(&t("nest.empty"));
        return;
    }
    let run = Closure::<dyn Fn(JsValue)>::new(move |o: JsValue| {
        crate::fixw::store(&strips_key(), &o);
        let sel = selected();
        let list = if sel.is_empty() { shapes(&app()) } else { sel };
        place_strips(&list, &strip_options());
        done();
        checkpoint();
    })
    .into_js_value();
    let _ = crate::cmdw::strips_open(obj(&[
        ("t", hv("t")),
        ("o", strip_options()),
        ("n", len(&get(&st, "selectedShapeIds")).into()),
        ("mill", (hc("getMachineMode", &[]) == "mill").into()),
        ("run", run),
    ]));
}

// ------------------------------------------------------------------ Kombinieren / Zerschneiden / Abrunden

async fn run_combine(op: &'static str) -> Result<(), JsValue> {
    let sel = selected();
    if sel.len() < 2 {
        log(&t("ops.needTwo"));
        return Ok(());
    }
    let comb = f1(move |shapes| hc("combine", &[op.into(), shapes]));
    let r = checked_op(op, &sel, comb, obj(&[])).await?;
    apply_op(&r, &format!("ops.{op}Done"));
    Ok(())
}

/// Kombinieren/Zerschneiden/Verbinden: Rust rechnet (shapeops.rs, shape_ops_check), sonst das Fenster (run).
/// Beide geben dieselbe Zusammenfassung, aus der die neuen Formen gebaut werden (opFromSummary in shapeOpsRust.ts).
async fn checked_op(op: &str, sel: &[JsValue], run: JsValue, more: JsValue) -> Result<JsValue, JsValue> {
    let sa = ja(sel);
    let job = Object::new();
    let _ = Reflect::set(&job, &"op".into(), &op.into());
    let _ = Reflect::set(&job, &"shapes".into(), &hc("forRust", &[sa.clone().into()]));
    let cl = global_fn("structuredClone").call1(&JsValue::NULL, &more)?;
    Object::assign(&job, cl.unchecked_ref::<Object>());
    let s2 = sa.clone();
    let usable = f1(move |r| (r.is_truthy() && hc("opSumUsable", &[r, s2.clone().into()]).is_truthy()).into());
    let sum = aw(read_in_rust("shape_ops_check", obj(&[("job", job.into())]), f0(|| JsValue::NULL), Some(usable))?).await?;
    if sum.is_truthy() {
        call("opFromSummary", &[sum, sa.into()])
    } else {
        run.unchecked_ref::<Function>().call1(&JsValue::NULL, &sa)
    }
}

/// Ergebnis übernehmen: alte Formen raus, neue rein und auswählen
fn apply_op(r: &JsValue, done_key: &str) {
    if get(r, "error").is_truthy() {
        log(&tj(&get(r, "error")));
        return;
    }
    let st = app();
    let gone = set_of(arr(&get(r, "remove")));
    let add = arr(&get(r, "add"));
    let keep: Vec<JsValue> = shapes(&st).into_iter().filter(|s| !gone.has(s)).collect();
    set_shapes(&st, concat(&ja(&keep).into(), &add));
    set_sel(&st, ids_of(&add));
    log(&tv(done_key, &[("n", len(&get(r, "remove")).into()), ("m", (add.len() as f64).into())]));
    done();
    checkpoint();
}

/// Bildmaske: ein Bild + geschlossene Kontur(en) auswählen → das Bild wird nur innerhalb graviert.
/// Die Kontur bleibt stehen (zum Ausschneiden). Nur das Bild ausgewählt → Maske wieder weg.
fn image_mask() {
    let sel = selected();
    let imgs: Vec<JsValue> = sel.iter().filter(|s| ty(s) == "image").cloned().collect();
    if imgs.len() != 1 {
        log(&t("mask.selectOne"));
        return;
    }
    let im = imgs[0].clone();
    let rings: Vec<JsValue> = sel
        .iter()
        .filter(|s| **s != im)
        .flat_map(|s| {
            arr(&hc("shapeToPaths", &[s.clone()]))
                .into_iter()
                .filter(|p| get(p, "closed").is_truthy() && len(&get(p, "pts")) >= 3.0)
                .map(|p| get(&p, "pts"))
                .collect::<Vec<_>>()
        })
        .collect();
    if rings.is_empty() {
        let img = get(&im, "img");
        if get(&img, "mask").is_truthy() {
            del(&img, "mask");
            log(&t("mask.removed"));
            done();
            checkpoint();
        } else {
            log(&t("mask.needContour"));
        }
        return;
    }
    let o = spread(&get(&im, "img"));
    let mask: Array = rings
        .iter()
        .map(|r| JsValue::from(arr(r).into_iter().map(|q| hc("toImageUV", &[im.clone(), q])).collect::<Array>()))
        .collect();
    let _ = Reflect::set(&o, &"mask".into(), &mask);
    sv(&im, "img", o);
    set_sel(&app(), ja(&[get(&im, "id")]));
    log(&tv("mask.done", &[("n", (rings.len() as f64).into())]));
    done();
    checkpoint();
}

/// Bild teilen: Bild + gerade Linien auswählen; fast senkrechte Linien teilen links/rechts, fast waagerechte oben/unten
async fn image_split() -> Result<(), JsValue> {
    let sel = selected();
    let imgs: Vec<JsValue> = sel.iter().filter(|s| ty(s) == "image").cloned().collect();
    if imgs.len() != 1 {
        log(&t("isplit.select"));
        return Ok(());
    }
    let im = imgs[0].clone();
    let lines: Vec<JsValue> = sel
        .iter()
        .filter(|s| {
            **s != im
                && arr(&hc("shapeToPaths", &[(*s).clone()]))
                    .iter()
                    .any(|p| !get(p, "closed").is_truthy() && len(&get(p, "pts")) >= 2.0)
        })
        .cloned()
        .collect();
    if lines.is_empty() {
        log(&t("isplit.needLine"));
        return Ok(());
    }
    let (cu, cv) = (Array::new(), Array::new());
    for l in &lines {
        let p = arr(&hc("shapeToPaths", &[l.clone()])).into_iter().find(|q| !get(q, "closed").is_truthy());
        let p = get(&p.unwrap_or_default(), "pts");
        let a = hc("toImageUV", &[im.clone(), at(&p, 0)]);
        let b = hc("toImageUV", &[im.clone(), at(&p, (len(&p) - 1.0) as u32)]);
        if (n(&b, "u") - n(&a, "u")).abs() < (n(&b, "v") - n(&a, "v")).abs() {
            cu.push(&((n(&a, "u") + n(&b, "u")) / 2.0).into());
        } else {
            cv.push(&((n(&a, "v") + n(&b, "v")) / 2.0).into());
        }
    }
    let pieces = arr(&acall("splitImage", &[im.clone(), cu.into(), cv.into()]).await?);
    if pieces.len() < 2 {
        log(&t("isplit.outside"));
        return Ok(());
    }
    let st = app();
    let gone = set_of(std::iter::once(im).chain(lines.iter().cloned()));
    let keep: Vec<JsValue> = shapes(&st).into_iter().filter(|s| !gone.has(s)).collect();
    set_shapes(&st, concat(&ja(&keep).into(), &pieces));
    set_sel(&st, ids_of(&pieces));
    log(&tv("isplit.done", &[("n", (pieces.len() as f64).into())]));
    done();
    checkpoint();
    Ok(())
}

/// Ritzlinien: schwächste Linien-Ebene (Laser) bzw. flach graviert (Fräse)
fn mark_extra() -> JsValue {
    let lines: Array = arr(&hc("getLayers", &[])).into_iter().filter(|l| get(l, "mode") == "line").collect();
    let cmp = Closure::<dyn Fn(JsValue, JsValue) -> f64>::new(|a: JsValue, b: JsValue| n(&a, "power") - n(&b, "power")).into_js_value();
    let sorted = mcall(&lines.into(), "sort", &[cmp]);
    let mark = at(&sorted, 0);
    let o = Object::new();
    if mark.is_truthy() {
        let _ = Reflect::set(&o, &"laserLayerId".into(), &get(&mark, "id"));
    }
    let _ = Reflect::set(&o, &"millingDepth".into(), &(-0.3).into());
    o.into()
}

/// Verbinden und Anritzen: Ritzlinien kommen in die schwächste Linien-Ebene (Laser) bzw. werden flach graviert (Fräse)
async fn weld_score() -> Result<(), JsValue> {
    let sel = selected();
    let extra = mark_extra();
    let e2 = extra.clone();
    let run = f1(move |shapes| hc("weldAndScore", &[shapes, e2.clone()]));
    let r = checked_op("weld", &sel, run, obj(&[("scoreExtra", extra)])).await?;
    if get(&r, "error").is_truthy() {
        log(&tj(&get(&r, "error")));
        return Ok(());
    }
    apply_op(&r, "weld.done");
    log(&tv("weld.scores", &[("n", or(get(&r, "scores"), 0.into()))]));
    Ok(())
}

/// Mittig fixieren: die größte ausgewählte geschlossene Form ist der Bezug, alle anderen bleiben darauf mittig
fn center_fix() {
    let sel = selected();
    let mut rf = JsValue::NULL;
    let mut best = 0.0;
    for s in &sel {
        let p = arr(&hc("shapeToPaths", &[s.clone()]))
            .into_iter()
            .find(|q| get(q, "closed").is_truthy() && len(&get(q, "pts")) >= 3.0);
        let a = p.map(|p| jnum(&hc("pathArea", &[get(&p, "pts")])).abs()).unwrap_or(0.0);
        if a > best {
            best = a;
            rf = s.clone();
        }
    }
    let k = if rf.is_truthy() { hc("centerOn", &[rf, ja(&sel).into()]) } else { 0.into() };
    if !k.is_truthy() {
        log(&t("dims.needTwo"));
        return;
    }
    log(&tv("dims.centered", &[("n", k)]));
    done();
    checkpoint();
}

// ------------------------------------------------------------------ Kacheln / Muster / Abrunden

/// Kacheln-Fenster (cmdw.rs); hier nur das Teilen (run_tiles)
fn open_tile_dialog() {
    let sel = selected();
    if sel.is_empty() {
        log(&t("tile.select"));
        return;
    }
    let sb = hc("groupBounds", &[ja(&sel).into()]);
    later(move || {
        let m = mm();
        let s2 = sel.clone();
        let run = f1(move |o| go(run_tiles(s2.clone(), o)));
        let _ = crate::cmdw::tile_open(obj(&[
            ("t", hv("t")),
            ("bed", hc("bedSizeMm", &[])),
            ("sw", ((n(&sb, "maxX") - n(&sb, "minX")) / m).into()),
            ("sh", ((n(&sb, "maxY") - n(&sb, "minY")) / m).into()),
            ("run", run),
        ]));
    });
}

async fn run_tiles(sel: Vec<JsValue>, o: JsValue) -> Result<(), JsValue> {
    let m = mm();
    let (w, hh) = (n(&o, "w") * m, n(&o, "h") * m);
    let sa = ja(&sel);
    // Rust teilt (shapeops.rs), sonst das Fenster; beide geben dieselbe Zusammenfassung – bevor die Bilder dazukommen
    let job = obj(&[(
        "job",
        obj(&[("op", "tiles".into()), ("shapes", hc("forRust", &[sa.clone().into()])), ("w", w.into()), ("h", hh.into())]),
    )]);
    let s2 = sa.clone();
    let usable = f1(move |x| (x.is_truthy() && hc("tileSumUsable", &[x, s2.clone().into()]).is_truthy()).into());
    let sum = aw(read_in_rust("shape_ops_check", job, f0(|| JsValue::NULL), Some(usable))?).await?;
    let r = if sum.is_truthy() {
        call("tilesFromSummary", &[sum, sa.clone().into()])?
    } else {
        call("tileShapes", &[sa.clone().into(), w.into(), hh.into()])?
    };
    if get(&r, "error").is_truthy() {
        log(&tj(&get(&r, "error")));
        return Ok(());
    }
    let tiles = arr(&get(&r, "tiles"));
    let tile_at = |x: f64, y: f64| -> Option<JsValue> {
        tiles
            .iter()
            .find(|tl| {
                x >= n(tl, "x0") - 1e-6 && x <= n(tl, "x1") + 1e-6 && y >= n(tl, "y0") - 1e-6 && y <= n(tl, "y1") + 1e-6
            })
            .cloned()
    };
    // Bilder an den Kachelgrenzen teilen (nur nicht gedrehte; gedrehte bleiben ganz in der Kachel ihrer Mitte)
    for im in sel.iter().filter(|s| ty(s) == "image") {
        let pts = get(im, "points");
        let (p0, p1, p3) = (at(&pts, 0), at(&pts, 1), at(&pts, 3));
        let straight = (n(&p1, "y") - n(&p0, "y")).abs() < 1e-6 && (n(&p3, "x") - n(&p0, "x")).abs() < 1e-6;
        let mut pieces = vec![hc("cloneShape", &[im.clone()])];
        if straight {
            let xs = set_of(tiles.iter().map(|tl| get(tl, "x0")));
            let ys = set_of(tiles.iter().map(|tl| get(tl, "y0")));
            let cu: Array = xs
                .values()
                .into_iter()
                .map(|x| get(&hc("toImageUV", &[im.clone(), obj(&[("x", x.unwrap_or_default()), ("y", get(&p0, "y"))])]), "u"))
                .collect();
            let cv: Array = ys
                .values()
                .into_iter()
                .map(|y| get(&hc("toImageUV", &[im.clone(), obj(&[("x", get(&p0, "x")), ("y", y.unwrap_or_default())])]), "v"))
                .collect();
            pieces = arr(&acall("splitImage", &[im.clone(), cu.into(), cv.into()]).await?);
        } else {
            log(&t("tile.imageRotated"));
        }
        for pc in pieces {
            let pp = arr(&get(&pc, "points"));
            let cx = pp.iter().fold(0.0, |a, q| a + n(q, "x")) / 4.0;
            let cy = pp.iter().fold(0.0, |a, q| a + n(q, "y")) / 4.0;
            let tl = tile_at(cx, cy).unwrap_or_else(|| tiles.first().cloned().unwrap_or_default());
            mcall(&get(&tl, "shapes"), "push", &[pc]);
        }
    }
    let used: Vec<JsValue> = tiles.iter().filter(|tl| len(&get(tl, "shapes")) != 0.0).cloned().collect();
    if used.is_empty() {
        log(&t("tile.select"));
        return Ok(());
    }
    // Passermarken: kleine Winkel in den Kachel-Ecken (schwächste Linien-Ebene bzw. flach graviert)
    if get(&o, "marks").is_truthy() && tiles.len() > 1 {
        let extra = mark_extra();
        let l = 4.0 * m;
        for tl in &used {
            let (x0, y0, x1, y1) = (n(tl, "x0"), n(tl, "y0"), n(tl, "x1"), n(tl, "y1"));
            for (x, y, sx, sy) in [(x0, y0, 1.0, 1.0), (x1, y0, -1.0, 1.0), (x1, y1, -1.0, -1.0), (x0, y1, 1.0, -1.0)] {
                let pts: Array = [
                    obj(&[("x", (x + sx * l).into()), ("y", y.into())]),
                    obj(&[("x", x.into()), ("y", y.into())]),
                    obj(&[("x", x.into()), ("y", (y + sy * l).into())]),
                ]
                .iter()
                .collect();
                let pl = hc("createPolyline", &[pts.into(), false.into(), "on-line".into(), spread(&extra).into()]);
                mcall(&get(tl, "shapes"), "push", &[pl]);
            }
        }
    }
    let st = app();
    let all = shapes(&st);
    let gone = set_of(sel.iter().flat_map(|s| {
        let g = get(s, "groupId");
        if g.is_truthy() {
            all.iter().filter(|q| get(q, "groupId") == g).cloned().collect::<Vec<_>>()
        } else {
            vec![s.clone()]
        }
    }));
    set_shapes(&st, all.iter().filter(|s| !gone.has(s)).cloned().collect());
    set_sel(&st, Array::new());
    if get(&o, "beds").is_truthy() && used.len() > 1 {
        // jede Kachel an den Nullpunkt, Kachel 1 bleibt auf diesem Bett, die anderen bekommen je ein neues Bett
        for (i, tl) in used.iter().enumerate() {
            let ts = arr(&get(tl, "shapes"));
            for s in &ts {
                hc("translateShape", &[s.clone(), (-n(tl, "x0")).into(), (-n(tl, "y0")).into()]);
            }
            set_shapes(&st, concat(&get(&st, "shapes"), &ts));
            if i > 0 {
                let ids = ids_of(&ts);
                hc("moveToBed", &[ids.into(), hc("addBed", &[])]);
            }
        }
        log(&tv("tile.doneBeds", &[("n", (used.len() as f64).into())]));
        zoom_fit();
    } else {
        // auf demselben Bett etwas auseinanderziehen, damit man die Kacheln sieht
        let gap = 8.0 * m;
        for tl in &used {
            let ts = arr(&get(tl, "shapes"));
            for s in &ts {
                hc("translateShape", &[s.clone(), (n(tl, "col") * gap).into(), (n(tl, "row") * gap).into()]);
            }
            set_shapes(&st, concat(&get(&st, "shapes"), &ts));
        }
        let ids: Array = used.iter().flat_map(|tl| arr(&get(tl, "shapes")).into_iter().map(|s| get(&s, "id"))).collect();
        set_sel(&st, ids);
        log(&tv("tile.done", &[("n", (used.len() as f64).into())]));
    }
    done();
    checkpoint();
    Ok(())
}

/// Muster-Fenster (cmdw.rs); hier nur das Füllen
fn open_pattern_dialog() {
    let sel = selected();
    if sel.len() < 2 {
        log(&t("pat.select"));
        return;
    }
    later(move || {
        let run = f1(move |opts| {
            let sel = sel.clone();
            go(async move {
                // Rust plant (shapeops.rs, plan) und das Fenster baut die Kopien danach; ohne Rust füllt das Fenster selbst
                let sa = ja(&sel);
                let job = obj(&[
                    ("op", "pattern".into()),
                    ("shapes", hc("forRust", &[sa.clone().into()])),
                    ("o", opts.clone()),
                    ("plan", true.into()),
                ]);
                let s2 = sa.clone();
                let usable = f1(move |x| (x.is_truthy() && hc("patternPlanUsable", &[x, s2.clone().into()]).is_truthy()).into());
                let plan = aw(read_in_rust("shape_ops_check", obj(&[("job", job)]), f0(|| JsValue::NULL), Some(usable))?).await?;
                let r = if plan.is_truthy() {
                    call("patternFromPlan", &[plan, sa.into()])?
                } else {
                    call("patternFill", &[sa.into(), opts])?
                };
                if get(&r, "error").is_truthy() {
                    log(&tj(&get(&r, "error")));
                    return Ok(());
                }
                let st = app();
                let add = arr(&get(&r, "add"));
                set_shapes(&st, concat(&get(&st, "shapes"), &add));
                set_sel(&st, ids_of(&add));
                let k = set_of(add.iter().map(unit_key)).size();
                log(&tv("pat.done", &[("n", k.into())]));
                done();
                checkpoint();
                Ok(())
            })
        });
        let _ = crate::cmdw::pattern_open(obj(&[("t", hv("t")), ("run", run)]));
    });
}

/// Ecken-abrunden-Fenster (cmdw.rs); hier nur das Abrunden
fn open_fillet_dialog() {
    let sel: Vec<JsValue> = selected()
        .into_iter()
        .filter(|s| ty(s) == "rect" || (ty(s) == "polyline" && get(s, "closed").is_truthy()))
        .collect();
    if sel.is_empty() {
        log(&t("ops.filletSelect"));
        return;
    }
    later(move || {
        let k = sel.len() as f64;
        let run = Closure::<dyn Fn(JsValue, JsValue) -> JsValue>::new(move |r: JsValue, chamfer: JsValue| {
            let sel = sel.clone();
            go(async move {
                // Rust rundet eine Kopie ab (shapeops.rs) und die Formen übernehmen sein Ergebnis; ohne Rust rundet das Fenster
                let sa = ja(&sel);
                let rp = jnum(&r) * mm();
                let job = obj(&[
                    ("op", "fillet".into()),
                    ("shapes", hc("forRust", &[sa.clone().into()])),
                    ("r", rp.into()),
                    ("chamfer", chamfer.clone()),
                ]);
                let s2 = sa.clone();
                let usable = f1(move |x| (x.is_truthy() && hc("filletUsable", &[x, s2.clone().into()]).is_truthy()).into());
                let rows = aw(read_in_rust("shape_ops_check", obj(&[("job", job)]), f0(|| JsValue::NULL), Some(usable))?).await?;
                let counts: Vec<JsValue> = if rows.is_truthy() {
                    arr(&call("applyFillet", &[rows, sa.into()])?)
                } else {
                    sel.iter().map(|s| hc("roundCorners", &[s.clone(), rp.into(), chamfer.clone()])).collect()
                };
                let corners = counts.iter().fold(0.0, |a, b| a + jnum(b));
                log(&if corners != 0.0 && !corners.is_nan() {
                    tv("ops.filletDone", &[("n", corners.into()), ("r", r)])
                } else {
                    t("ops.filletNone")
                });
                done();
                checkpoint();
                Ok(())
            })
        })
        .into_js_value();
        let _ = crate::cmdw::fillet_open(obj(&[("t", hv("t")), ("n", k.into()), ("run", run)]));
    });
}

// ------------------------------------------------------------------ Duplizieren

/// Fläche, die ein Satz der Auswahl mindestens belegt (Löcher abgezogen, plus etwas Abstand) – zum Schätzen
fn occupied_area(sel: &[JsValue], gap_px: f64) -> f64 {
    let paths: Vec<JsValue> = sel.iter().flat_map(|s| arr(&hc("shapeToPaths", &[s.clone()]))).collect();
    let closed: Vec<&JsValue> = paths.iter().filter(|p| get(p, "closed").is_truthy() && len(&get(p, "pts")) >= 3.0).collect();
    let mut area = 0.0;
    let mut perim = 0.0;
    for (i, p) in closed.iter().enumerate() {
        let p0 = at(&get(p, "pts"), 0);
        let depth = closed
            .iter()
            .enumerate()
            .filter(|(j, q)| *j != i && hc("pointInPath", &[get(&p0, "x"), get(&p0, "y"), get(q, "pts")]).is_truthy())
            .count();
        area += (if depth % 2 == 1 { -1.0 } else { 1.0 }) * jnum(&hc("pathArea", &[get(p, "pts")])).abs();
    }
    for p in &paths {
        let pts = arr(&get(p, "pts"));
        for i in 1..pts.len() {
            perim += Math::hypot(n(&pts[i], "x") - n(&pts[i - 1], "x"), n(&pts[i], "y") - n(&pts[i - 1], "y"));
        }
    }
    Math::max(0.0, area) + (perim * gap_px) / 4.0
}

/// Duplizieren-Fenster (cmdw.rs); hier nur das Kopieren (duplicate_many)
fn open_duplicate_dialog() {
    let sel = selected();
    if sel.is_empty() {
        log(&t("dup.selectFirst"));
        return;
    }
    later(move || {
        let k = sel.len() as f64;
        let run = Closure::<dyn Fn(JsValue, JsValue, JsValue, JsValue, JsValue)>::new(
            move |fill: JsValue, count: JsValue, nest: JsValue, opts: JsValue, linked: JsValue| {
                let src = if linked.is_truthy() { arr(&hc("prepareLinkSources", &[ja(&sel).into()])) } else { sel.clone() };
                go(duplicate_many(src, fill.is_truthy(), count, nest.is_truthy(), opts, linked.is_truthy()));
            },
        )
        .into_js_value();
        let _ = crate::cmdw::dup_open(obj(&[
            ("t", hv("t")),
            ("n", k.into()),
            ("o", load_nest_options()),
            ("nestOptions", f0(load_nest_options)),
            ("run", run),
        ]));
    });
}

async fn duplicate_many(sel: Vec<JsValue>, fill: bool, count: JsValue, nest: bool, opts: JsValue, linked: bool) -> Result<(), JsValue> {
    let st = app();
    let m = mm();
    let mut want = jnum(&count);
    if fill {
        // Obergrenze schätzen: freie Fläche ÷ Fläche eines Satzes (zu viele Kopien werden danach wieder entfernt)
        let bed = hc("bedSizeMm", &[]);
        let mg = 2.0 * n(&opts, "marginMm");
        let free = Math::max(0.0, n(&bed, "w") - mg) * Math::max(0.0, n(&bed, "h") - mg) * m * m;
        let one = occupied_area(&sel, n(&opts, "gapMm") * m);
        want = Math::min(999.0, if one > 0.0 { (free / one).floor() } else { 999.0 });
    }
    let mut sets: Vec<Vec<JsValue>> = vec![sel.clone()];
    let mut i = 1.0;
    while i <= want {
        sets.push(make_copies(&sel, if nest { 0.0 } else { 5.0 * m * i }, linked));
        i += 1.0;
    }
    let copies: Vec<JsValue> = sets[1..].iter().flatten().cloned().collect();
    set_shapes(&st, concat(&get(&st, "shapes"), &copies));
    let mut made = want;
    if nest && !copies.is_empty() {
        let sets_a: Array = sets.iter().map(|s| JsValue::from(ja(s))).collect();
        let r = acall("nestShapesAsync", &[opts.clone(), JsValue::UNDEFINED, sets_a.into()]).await?;
        // Kopien, die nicht mehr aufs Bett passen, wieder weg (die Originale bleiben immer)
        let failed = set_of(arr(&get(&r, "failedIds")));
        let gone: Vec<&JsValue> = copies.iter().filter(|c| failed.has(&get(c, "id"))).collect();
        if !gone.is_empty() {
            let gone_ids = set_of(gone.iter().map(|c| get(c, "id")));
            set_shapes(&st, shapes(&st).into_iter().filter(|s| !gone_ids.has(&get(s, "id"))).collect());
            made = Math::max(0.0, Math::round(want - gone.len() as f64 / sel.len() as f64));
        }
    }
    let kept = set_of(shapes(&st).iter().map(|s| get(s, "id")));
    let ids: Array = sel
        .iter()
        .map(|s| get(s, "id"))
        .chain(copies.iter().map(|c| get(c, "id")).filter(|id| kept.has(id)))
        .collect();
    set_sel(&st, ids);
    if made == 0.0 || made.is_nan() {
        log(&t("dup.none"));
    } else if fill {
        log(&tv("dup.full", &[("n", made.into())]));
    } else if made < jnum(&count) {
        log(&tv("dup.partial", &[("n", made.into()), ("want", count)]));
    } else {
        log(&tv("dup.done", &[("n", made.into())]));
    }
    if made != 0.0 && !made.is_nan() && linked {
        log(&tv("link.made", &[("n", made.into())]));
    }
    done();
    checkpoint();
    Ok(())
}

fn reorder(front: bool) {
    let st = app();
    let ids = set_of(arr(&get(&st, "selectedShapeIds")));
    if ids.size() == 0 {
        return;
    }
    let all = shapes(&st);
    let (sel, rest): (Vec<JsValue>, Vec<JsValue>) = all.into_iter().partition(|s| ids.has(&get(s, "id")));
    let v: Vec<JsValue> = if front { rest.into_iter().chain(sel).collect() } else { sel.into_iter().chain(rest).collect() };
    set_shapes(&st, ja(&v));
    done();
}

async fn split_parts() -> Result<(), JsValue> {
    let st = app();
    let sel = selected();
    let list: JsValue = if sel.is_empty() { get(&st, "shapes") } else { ja(&sel).into() };
    if len(&list) == 0.0 {
        return Ok(());
    }
    let k = acall("checkedPartGroups", &[list, hv("assignPartGroups")]).await?; // in the app Rust finds the parts (editmath.rs)
    log(&tv("edit.splitParts", &[("n", k)]));
    set_sel(&st, Array::new());
    done();
    Ok(())
}

// ------------------------------------------------------------------ Tastatur

fn nudge(e: &JsValue) {
    let sel = selected();
    if sel.is_empty() {
        return;
    }
    let step = if get(e, "shiftKey").is_truthy() {
        10.0
    } else if get(e, "altKey").is_truthy() {
        0.1
    } else {
        1.0
    };
    let d = step * mm();
    let key = get(e, "key");
    let dx = if key == "ArrowLeft" { -d } else if key == "ArrowRight" { d } else { 0.0 };
    let dy = if key == "ArrowDown" { -d } else if key == "ArrowUp" { d } else { 0.0 };
    for s in &sel {
        hc("translateShape", &[s.clone(), dx.into(), dy.into()]);
    }
    done();
}

const BLOCKING: &str = "#text-dialog-overlay, #stl-dialog-overlay, #offset-dialog-overlay, #nest-dialog-overlay, #dup-dialog-overlay, #box-dialog-overlay, #mandala-dialog-overlay, #bird-dialog-overlay, #orn-dialog-overlay, #lt-dialog-overlay, #puzzle-dialog-overlay, #wt-dialog-overlay, #sbox-dialog-overlay, #slot-dialog-overlay, #face-overlay, #fillet-dialog-overlay, #pattern-dialog-overlay, #eng-dialog-overlay, #imguse-overlay, #tool-dialog-overlay, #stock-dialog-overlay";

fn prevent(e: &JsValue) {
    mcall(e, "preventDefault", &[]);
}

fn on_keydown(e: JsValue) {
    let target = get(&e, "target");
    let tag = get(&target, "tagName");
    let typing = target.is_truthy()
        && (tag == "INPUT" || tag == "TEXTAREA" || tag == "SELECT" || get(&target, "isContentEditable").is_truthy());
    if typing {
        return;
    }
    if mcall(&doc(), "querySelector", &[".dlg-overlay".into()]).is_truthy() {
        return; // offenes Fenster: keine Kürzel für die Zeichnung dahinter
    }
    if mcall(&doc(), "querySelector", &[BLOCKING.into()]).is_truthy() {
        return;
    }
    // Nur reagieren, wenn der CAM-Tab sichtbar ist
    let cam = byid("tab-cam");
    if cam.is_truthy() && !mcall(&get(&cam, "classList"), "contains", &["active".into()]).is_truthy() {
        return;
    }
    let ctrl = get(&e, "ctrlKey").is_truthy() || get(&e, "metaKey").is_truthy();
    let raw = jstr(&get(&e, "key"));
    let key: String = js_sys::JsString::from(raw.as_str()).to_lower_case().into();
    let shift = get(&e, "shiftKey").is_truthy();
    let alt = get(&e, "altKey").is_truthy();

    if raw == " " {
        let live = hv("live");
        if !get(&live, "spaceDown").is_truthy() {
            sv(&live, "spaceDown", true);
            hc("updateCursor", &[]);
        }
        prevent(&e);
        return;
    }
    if hc("onToolKey", &[e.clone()]).is_truthy() {
        prevent(&e);
        return;
    }
    let mut handled = true;
    if ctrl && key == "z" && !shift {
        run("undo");
    } else if ctrl && (key == "y" || (key == "z" && shift)) {
        run("redo");
    } else if ctrl && key == "c" {
        run("copy");
    } else if ctrl && key == "x" {
        run("cut");
    } else if ctrl && key == "v" {
        run("paste");
    } else if ctrl && alt && get(&e, "code") == "KeyD" {
        run("duplicateLinked");
    } else if ctrl && key == "d" {
        run("duplicate");
    } else if ctrl && key == "a" {
        run("selectAll");
    } else if ctrl && key == "g" {
        run("group");
    } else if ctrl && key == "u" && shift {
        run("splitParts");
    } else if ctrl && key == "u" {
        run("ungroup");
    } else if ctrl && key == "i" {
        run("importFile");
    } else if ctrl && key == "e" {
        run("exportVector");
    } else if ctrl && key == "o" {
        run("openProject");
    } else if ctrl && key == "s" {
        run(if shift { "saveProjectAs" } else { "saveProject" });
    } else if !ctrl && (raw == "Delete" || raw == "Backspace") {
        run("delete");
    } else if !ctrl && raw.starts_with("Arrow") {
        nudge(&e);
    } else if !ctrl && !alt && key == "f" {
        zoom_fit();
    } else if !ctrl && !alt && raw == "Enter" {
        hc("openCmdLine", &[]); // Enter ohne laufende Zeichnung: Befehlszeile
    } else if raw == "F8" {
        toggle_ortho();
    } else if let (false, false, Some(tool)) = (ctrl, alt, tool_key(&key)) {
        hc("setTool", &[tool.into()]);
    } else {
        handled = false;
    }
    if handled {
        prevent(&e);
    }
}

// ------------------------------------------------------------------ Schnittstelle zum Fenster

/// Werkzeuge des Fensters (commands.ts): Formen, Auswahl, Rust-Rechnungen, Fenster öffnen …
#[wasm_bindgen]
pub fn edcmd_host(host: JsValue) {
    HOST.with(|x| *x.borrow_mut() = Some(Host(host)));
}

/// Gibt es diesen Befehl?
#[wasm_bindgen]
pub fn edcmd_has(name: &str) -> bool {
    has(name)
}

/// Befehl ausführen (wie `commands[name]()`)
#[wasm_bindgen]
pub fn edcmd_run(name: &str) -> JsValue {
    if !has(name) {
        return JsValue::UNDEFINED;
    }
    run(name)
}

/// Kopien mit neuen IDs (für Befehlszeile, Werkzeuge, beidseitig Fräsen)
#[wasm_bindgen]
pub fn edcmd_make_copies(source: JsValue, offset_px: f64, linked: bool) -> Array {
    ja(&make_copies(&arr(&source), offset_px, linked))
}

#[wasm_bindgen]
pub fn edcmd_zoom_fit() {
    zoom_fit();
}

#[wasm_bindgen]
pub fn edcmd_toggle_ortho() {
    toggle_ortho();
}

/// Ist etwas zum Einfügen da? (Rechtsklick-Menü)
#[wasm_bindgen]
pub fn edcmd_has_clipboard() -> bool {
    st(|s| !s.clip.is_empty())
}

/// Knöpfe + Tastatur (wie initCommands)
#[wasm_bindgen]
pub fn edcmd_init(canvas: JsValue, redraw_f: JsValue, append: JsValue) {
    st(|s| {
        s.canvas = canvas.clone();
        s.redraw = redraw_f.clone();
    });
    let refresh = Closure::<dyn Fn()>::new(done).into_js_value();
    hc("setGenRefresh", &[refresh]);
    st(|s| s.log = append.clone());
    hc("initCanvasMenu", &[redraw_f.clone(), append.clone()]);
    hc("initLinks", &[append.clone()]);
    hc("initEditTools", &[canvas.clone(), redraw_f.clone(), append.clone()]);
    hc("initTextOnPath", &[redraw_f.clone(), append.clone()]);
    hc("setTrimLog", &[append]);
    hc("initCmdLine", &[redraw_f]);

    // „Stege setzen“ im Panel (Fräs-Parameter) schaltet das Werkzeug ein
    listen(&byid("btn-tab-tool"), "click", |_| {
        hc("setTool", &["tab".into()]);
    });

    // Alle Knöpfe mit data-cmd="..." verbinden
    let nl = mcall(&doc(), "querySelectorAll", &["[data-cmd]".into()]);
    for btn in Array::from(&nl).iter() {
        let name = jstr(&get(&get(&btn, "dataset"), "cmd"));
        if !has(&name) {
            continue;
        }
        listen(&btn, "click", move |_| {
            run(&name);
            checkpoint();
        });
    }

    // Nach dem Klick auf einen Knopf den Fokus entfernen, sonst löst die Leertaste ihn erneut aus
    listen(&doc(), "click", |e| {
        let tg = get(&e, "target");
        let btn = if get(&tg, "closest").is_function() { mcall(&tg, "closest", &["button".into()]) } else { JsValue::UNDEFINED };
        if btn.is_truthy() {
            mcall(&btn, "blur", &[]);
        }
    });

    let w: JsValue = js_sys::global().into();
    listen(&w, "keydown", on_keydown);
    listen(&w, "keyup", |e| {
        let live = hv("live");
        if get(&e, "key") == " " && get(&live, "spaceDown").is_truthy() {
            sv(&live, "spaceDown", false);
            hc("updateCursor", &[]);
        }
    });
}
