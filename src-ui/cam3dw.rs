//! 3D-FRÄSEN ALS RUST-FENSTER (Schalter „Rust“): Lage, Größe, Dicke, Schruppen/Schlichten, Drehachse, Material und Knöpfe.
//! Gleiches Fenster wie `cam3dTs` in `src/ui/cam3dDialog.ts` (Kennungen, Klassen). Rust zeichnet, meldet Eingaben und Klicks
//! und zeigt Werte, Sichtbarkeit, Hinweis, Warnung und Knopf-Stand, die zurückkommen. Rechnen, 3D-Ansicht (zeichnet in die
//! Leinwand dieses Fensters), Warnungen, Laden und Speichern bleiben im Fenster – geladen wird nur, gestartet wird nichts.
//! Eigener Platz (`dlg::open_slot`): das Planen-Fenster, das hieraus aufgeht, schließt dieses Fenster nicht.
//! Datei- und Werkzeugnamen nur als Text.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const SLOT: &str = "cam3d";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Spec {
    name: String,
    rotary_on: bool,
    texts: HashMap<String, String>,
    tools: Vec<(String, String)>,
    rough_tool: String,
    finish_tool: String,
    mats: Vec<(String, Vec<(String, String)>)>,
}
#[derive(Deserialize)]
struct Fill {
    vals: HashMap<String, String>,
    sels: HashMap<String, String>,
    checks: HashMap<String, bool>,
    show: HashMap<String, bool>,
    rhint: Option<String>,
    /// Hinweistexte: Kennung → Text
    #[serde(default)]
    texts: HashMap<String, String>,
}
#[derive(Deserialize, Default)]
struct Tell {
    fill: Option<Fill>,
    val: Option<(String, String)>,
    info: Option<String>,
    warn: Option<(String, bool)>,
    buttons: Option<(bool, bool)>,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}
fn set_prop(id: &str, key: &str, v: &JsValue) {
    if let Some(e) = document().get_element_by_id(id) {
        let _ = js_sys::Reflect::set(&e, &key.into(), v);
    }
}
fn show(id: &str, on: bool) {
    if let Some(e) = document().get_element_by_id(id) {
        if let Ok(st) = js_sys::Reflect::get(&e, &"style".into()) {
            let _ = js_sys::Reflect::set(&st, &"display".into(), &s(if on { "" } else { "none" }));
        }
    }
}

/// Fenster schließen (das Fenster ruft es aus seinem remove())
#[wasm_bindgen]
pub fn close_cam3d() {
    dlg::close_slot(SLOT);
}

/// Fenster öffnen. spec: CSpec aus cam3dDialog.ts. host: bind(cb), num(id, v), check(id, on), sel(id, v), face(), run(), stop(),
/// load(), save(), close(), clear()
#[wasm_bindgen]
pub fn open_cam3d(spec: &str, host: JsValue) -> Result<(), JsValue> {
    let Spec {
        name,
        rotary_on,
        texts,
        tools,
        rough_tool,
        finish_tool,
        mats,
    } = serde_json::from_str(spec).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let t = move |k: &str| texts.get(k).cloned().unwrap_or_else(|| k.to_string());
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| {
        host.try_with_value(|h| {
            if let Some(f) = js_fn(h, name) {
                let _ = f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>());
            }
        });
    };

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        if let Some(f) = m.fill {
            for (id, v) in &f.vals {
                set_prop(id, "value", &s(v));
            }
            for (id, v) in &f.sels {
                set_prop(id, "value", &s(v));
            }
            for (id, on) in &f.checks {
                set_prop(id, "checked", &JsValue::from_bool(*on));
            }
            for (id, on) in &f.show {
                show(id, *on);
            }
            for (id, v) in &f.texts {
                set_prop(id, "textContent", &s(v));
            }
            if let Some(h) = f.rhint {
                set_prop("c3d-rhint", "textContent", &s(&h));
            }
        }
        if let Some((id, v)) = m.val {
            set_prop(&id, "value", &s(&v));
        }
        if let Some(text) = m.info {
            set_prop("c3d-info", "textContent", &s(&text));
        }
        if let Some((text, on)) = m.warn {
            show("c3d-warn", on);
            set_prop("c3d-warn", "textContent", &s(&text));
        }
        if let Some((running, has)) = m.buttons {
            show("c3d-run", !running);
            show("c3d-stop", running);
            set_prop("c3d-load", "disabled", &JsValue::from_bool(running || !has));
            set_prop("c3d-save", "disabled", &JsValue::from_bool(running || !has));
        }
    });
    call("bind", &[cb.into_js_value()]);

    let num = move |id: &'static str, label: String, unit: &'static str, step: &'static str| {
        view! {
            <div class="dlg-row"><span>{label}</span><span class="dlg-num"><input id=id type="number" step=step class="prop-input"
                on:change=move |ev| { call("num", &[s(id), s(&event_target_value(&ev))]); }/><em>{unit}</em></span></div>
        }
    };
    let select = move |id: &'static str, style: &'static str, opts: Vec<(String, String, bool)>| {
        let opts = opts
            .into_iter()
            .map(|(v, l, sel)| view! { <option value=v selected=sel>{l}</option> })
            .collect_view();
        view! { <select id=id class="prop-input" style=style on:change=move |ev| { call("sel", &[s(id), s(&event_target_value(&ev))]); }>{opts}</select> }
    };
    let opts = |list: &[(&str, String)]| list.iter().map(|(v, l)| (v.to_string(), l.clone(), false)).collect::<Vec<_>>();
    let check = move |id: &'static str, cls: &'static str, tip: Option<String>, label: String| {
        view! {
            <label class=cls data-tip=tip><input type="checkbox" id=id
                on:change=move |ev| { call("check", &[s(id), JsValue::from_bool(event_target_checked(&ev))]); }/>{format!(" {label}")}</label>
        }
    };
    let tool_opts = |sel: &str| tools.iter().map(|(id, l)| (id.clone(), l.clone(), *id == sel)).collect::<Vec<_>>();
    // Restbearbeitung: „—“ = alles, sonst der größere Fräser von vorher
    let rest_opts = || std::iter::once((String::new(), t("c3d.restNone"), true)).chain(tool_opts("").into_iter()).collect::<Vec<_>>();

    let rot = if rotary_on {
        view! {
            <div class="c3d-sec">{format!("⟳ {}", t("rot.title"))}</div>
            {select("c3d-rmode", "width:100%;", opts(&[("flat", t("r3d.mode.flat")), ("wrap", t("r3d.mode.wrap")), ("index", t("r3d.mode.index"))]))}
            <div id="c3d-rbox">
                <div class="dlg-row"><span>{t("r3d.axis")}</span>{select("c3d-raxis", "width:auto;", opts(&[("0", "X".into()), ("1", "Y".into()), ("2", "Z".into())]))}</div>
                {num("c3d-rlen", t("r3d.len"), "mm", "0.1")}{num("c3d-rdia", t("rot.dia"), "mm", "0.1")}{num("c3d-rcore", t("r3d.core"), "mm", "0.1")}
                <div id="c3d-rsides-row">{num("c3d-rsides", t("r3d.sides"), "", "1")}</div>
                <div class="dlg-hint" id="c3d-rhint"></div>
            </div>
        }
        .into_any()
    } else {
        view! { <div class="dlg-hint">{format!("⟳ {}", t("r3d.offHint"))}</div> }.into_any()
    };
    let flat = view! {
        <div id="c3d-flatbox">
            <div class="c3d-sec">{t("c3d.model")}</div>
            {num("c3d-x0", t("c3d.posX"), "mm", "0.1")}{num("c3d-y0", t("c3d.posY"), "mm", "0.1")}
            {num("c3d-sx", t("c3d.sizeX"), "mm", "0.1")}{num("c3d-sy", t("c3d.sizeY"), "mm", "0.1")}
            {check("c3d-keep", "eng-ck", None, t("c3d.keep"))}
            {num("c3d-h", t("c3d.height"), "mm", "0.1")}{num("c3d-t", t("c3d.thick"), "mm", "0.1")}
            {check("c3d-margin", "eng-ck", Some(t("c3d.marginTip")), t("c3d.margin"))}
            <div id="c3d-two-all">
                {check("c3d-two", "c3d-sec eng-ck", Some(t("c3d.twoTip")), t("c3d.two"))}
                <div id="c3d-two-box">
                    <div class="dlg-row"><span>{t("c3d.twoSide")}</span>{select("c3d-tside", "width:auto;", opts(&[("front", t("c3d.twoFront")), ("back", t("c3d.twoBack"))]))}</div>
                    <div class="dlg-row"><span>{t("c3d.twoFlip")}</span>{select("c3d-tflip", "width:auto;", opts(&[("lr", t("c3d.twoLr")), ("fb", t("c3d.twoFb"))]))}</div>
                    {num("c3d-tunder", t("c3d.twoUnder"), "mm", "0.1")}{num("c3d-tpart", t("c3d.twoPart"), "mm", "0.1")}
                    <div class="dlg-row"><span>{t("c3d.twoTabs")}</span>{select("c3d-ttabs", "width:auto;", opts(&[("0", "0".into()), ("2", "2".into()), ("4", "4".into())]))}</div>
                    {num("c3d-ttabw", t("c3d.twoTabW"), "mm", "0.5")}{num("c3d-ttabh", t("c3d.twoTabH"), "mm", "0.5")}
                    {num("c3d-tpin", t("c3d.twoPin"), "mm", "0.1")}{num("c3d-tpind", t("c3d.twoPinDepth"), "mm", "0.5")}
                    <div class="dlg-hint" id="c3d-thint"></div>
                </div>
            </div>
            {check("c3d-faces", "c3d-sec eng-ck", Some(t("c3d.facesTip")), t("c3d.faces"))}
            <div id="c3d-faces-box">
                <div class="dlg-hint" id="c3d-fcount"></div>
                {num("c3d-fang", t("c3d.facesAngle"), "°", "1")}{num("c3d-fmore", t("c3d.facesMore"), "mm", "0.5")}
                <button id="c3d-fclear" class="btn-secondary" style="width:100%;" on:click=move |_| { call("clear", &[]); }>{t("c3d.facesClear")}</button>
            </div>
        </div>
    };
    let rough = view! {
        {check("c3d-rough", "c3d-sec eng-ck", None, t("c3d.rough"))}
        <div id="c3d-rough-box">
            {select("c3d-rtool", "width:100%;", tool_opts(&rough_tool))}
            {num("c3d-rdown", t("c3d.stepDown"), "mm", "0.1")}{num("c3d-rover", t("c3d.stepOver"), "mm", "0.1")}{num("c3d-allow", t("c3d.allow"), "mm", "0.05")}
            <div id="c3d-flats-row">{check("c3d-flats", "eng-ck", Some(t("c3d.flatsTip")), t("c3d.flats"))}</div>
            <div id="c3d-adaptive-row">{check("c3d-adaptive", "eng-ck", Some(t("c3d.adaptiveTip")), t("c3d.adaptive"))}</div>
            <div class="dlg-row" id="c3d-rrest-row" data-tip=t("c3d.restTip")><span>{t("c3d.restAfter")}</span>{select("c3d-rrest", "width:auto;max-width:60%;", rest_opts())}</div>
        </div>
    };
    let finish = view! {
        {check("c3d-finish", "c3d-sec eng-ck", None, t("c3d.finish"))}
        <div id="c3d-finish-box">
            {select("c3d-ftool", "width:100%;", tool_opts(&finish_tool))}
            {num("c3d-fover", t("c3d.stepOver"), "mm", "0.05")}
            <div class="dlg-row" id="c3d-dir-row"><span>{t("c3d.dir")}</span>{select("c3d-dir", "width:auto;", opts(&[("x", t("c3d.dirX")), ("y", t("c3d.dirY")), ("xy", t("c3d.dirXY")), ("angle", t("c3d.dirAngle")), ("z", t("c3d.dirZ")), ("spiral", t("c3d.dirSpiral")), ("radial", t("c3d.dirRadial")), ("scallop", t("c3d.dirScallop")), ("pencil", t("c3d.dirPencil"))]))}</div>
            <div id="c3d-z-hint" class="dlg-hint">{t("c3d.dirZHint")}</div>
            <div id="c3d-angle-row">{num("c3d-angle", t("c3d.angle"), "°", "5")}</div>
            <div id="c3d-curved-row">{check("c3d-curved", "eng-ck", Some(t("c3d.curvedTip")), t("c3d.curved"))}</div>
            <div class="dlg-row" id="c3d-rdir-row"><span>{t("c3d.dir")}</span>{select("c3d-rdir", "width:auto;", opts(&[("x", t("r3d.dirX")), ("around", t("r3d.dirAround"))]))}</div>
            {num("c3d-tol", t("c3d.tol"), "mm", "0.005")}
            <div id="c3d-fdown-row">{num("c3d-fdown", t("c3d.stepDown"), "mm", "0.1")}<div class="dlg-hint">{t("c3d.finishStepHint")}</div></div>
            <div id="c3d-slope-row">
                {num("c3d-smin", t("c3d.slopeMin"), "°", "5")}{num("c3d-smax", t("c3d.slopeMax"), "°", "5")}
                <div class="dlg-hint">{t("c3d.slopeHint")}</div>
            </div>
            <div class="dlg-row" id="c3d-frest-row" data-tip=t("c3d.restTip")><span>{t("c3d.restAfter")}</span>{select("c3d-frest", "width:auto;max-width:60%;", rest_opts())}</div>
        </div>
    };
    let engrave = view! {
        <div id="c3d-engrave-all">
            {check("c3d-engrave", "c3d-sec eng-ck", Some(t("c3d.engraveTip")), t("c3d.engrave"))}
            <div id="c3d-engrave-box">
                {select("c3d-etool", "width:100%;", tool_opts(&finish_tool))}
                {num("c3d-edepth", t("c3d.engraveDepth"), "mm", "0.05")}{num("c3d-edown", t("c3d.stepDown"), "mm", "0.05")}
                <div class="dlg-hint" id="c3d-ecount"></div>
            </div>
        </div>
    };
    let mats = mats
        .into_iter()
        .map(|(g, list)| {
            let list = list.into_iter().map(|(id, l)| view! { <option value=id>{l}</option> }).collect_view();
            view! { <optgroup label=g>{list}</optgroup> }
        })
        .collect_view();
    let mat = view! { <select id="c3d-mat" class="prop-input" style="width:auto;" on:change=move |ev| { call("sel", &[s("c3d-mat"), s(&event_target_value(&ev))]); }>{mats}</select> };
    let (title, tool_hint) = (format!("🏔 {} ", t("c3d.title")), t("c3d.toolHint"));
    let (compute, cancel, load, save) = (
        format!("▶ {}", t("c3d.compute")),
        format!("■ {}", t("c3d.cancel")),
        t("c3d.load"),
        format!("💾 {}", t("c3d.save")),
    );
    let (face_tip, face, close) = (t("face.btnTip"), format!("🪵 {}", t("face.btn")), t("dlg.close"));

    dlg::open_slot(SLOT, move || {
        view! {
            <div id="c3d-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { call("close", &[]); } }>
                <div class="dlg-box" role="dialog" style="width:min(1100px, calc(100vw - 32px));">
                    <h3>{title}<span class="dlg-hint" style="font-weight:400;">{name}</span></h3>
                    <div class="c3d-grid">
                        <div class="c3d-form">
                            {rot}
                            {flat}
                            {rough}
                            {finish}
                            {engrave}
                            <div class="dlg-hint">{tool_hint}</div>
                        </div>
                        <div class="c3d-view">
                            <canvas id="c3d-cv"></canvas>
                            <div class="c3d-bar">
                                {mat}
                                <span class="dlg-hint" id="c3d-info"></span>
                            </div>
                            <div id="c3d-warn" class="mat-beta" style="display:none;"></div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="c3d-run" class="btn-primary" on:click=move |_| { call("run", &[]); }>{compute}</button>
                        <button id="c3d-stop" class="btn-secondary" style="display:none;" on:click=move |_| { call("stop", &[]); }>{cancel}</button>
                        <button id="c3d-load" class="btn-secondary" disabled=true on:click=move |_| { call("load", &[]); }>{load}</button>
                        <button id="c3d-save" class="btn-secondary" disabled=true on:click=move |_| { call("save", &[]); }>{save}</button>
                        <button id="c3d-face" class="btn-secondary" data-tip=face_tip on:click=move |_| { call("face", &[]); }>{face}</button>
                        <button id="c3d-close" class="btn-secondary" style="margin-left:auto;" on:click=move |_| { call("close", &[]); }>{close}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    Ok(())
}
