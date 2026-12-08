//! FRÄSWERKZEUGE ALS RUST-OBERFLÄCHE (Schalter „Rust“). Gleicher Editor wie `src/ui/toolEditor.ts` (Kennungen,
//! Klassen), einmal als Fenster („tl-…“, aus dem CAM-Bereich) und einmal im Reiter „Werkzeuge“ („tp-…“, Liste mit
//! Filtern, Gruppen und Einstellungen). Wie dort sind die Felder selbst der Stand: Art-Knopf, Schneiden, Rechner und
//! die Kopplung gemessener Ø ↔ Verschleiß ↔ Schaft schreiben in die Felder. Bilder, Belastung, Wählrad, Namensvorschlag,
//! Prüfen und Speichern macht der Reiter (host); Namen und Notizen kommen nur als Text in die Oberfläche.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}
/// host.name(args…) aufrufen
fn caller(host: JsValue) -> impl Fn(&str, &[JsValue]) -> JsValue + Copy + 'static {
    let host = StoredValue::new_local(host);
    move |name: &str, args: &[JsValue]| -> JsValue {
        host.try_with_value(|h| {
            let Some(f) = js_fn(h, name) else { return JsValue::UNDEFINED };
            f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>())
                .unwrap_or(JsValue::UNDEFINED)
        })
        .unwrap_or(JsValue::UNDEFINED)
    }
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}
fn el(id: &str) -> Option<web_sys::Element> {
    document().get_element_by_id(id)
}
/// Feldwert (Eingabe, Auswahl, Textfeld) wie `.value`
fn value(id: &str) -> String {
    el(id)
        .and_then(|e| js_sys::Reflect::get(&e, &"value".into()).ok())
        .and_then(|v| v.as_string())
        .unwrap_or_default()
}
fn checked(id: &str) -> bool {
    el(id)
        .and_then(|e| js_sys::Reflect::get(&e, &"checked".into()).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}
fn set_prop(id: &str, key: &str, v: &JsValue) {
    if let Some(e) = el(id) {
        let _ = js_sys::Reflect::set(&e, &key.into(), v);
    }
}
fn set_val(id: &str, v: &str) {
    set_prop(id, "value", &s(v));
}
/// Feld füllen, außer man tippt gerade darin (wie setv im Reiter)
fn setv(id: &str, v: &str) {
    if let Some(e) = el(id) {
        if document().active_element().as_ref() != Some(&e) {
            let _ = js_sys::Reflect::set(&e, &"value".into(), &s(v));
        }
    }
}
fn focused(id: &str) -> bool {
    el(id).is_some() && document().active_element() == el(id)
}
fn focus(id: &str, select: bool) {
    if let Some(e) = el(id).and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok()) {
        let _ = e.focus();
        if select {
            e.select();
        }
    } else if let Some(e) = el(id).and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
        let _ = e.focus();
    }
}
/// parseFloat wie im Fenster
fn pf(v: &str) -> f64 {
    dlg::num(v, f64::NAN, f64::NEG_INFINITY, f64::INFINITY)
}
/// String(zahl) wie im Fenster
fn js_str(v: f64) -> String {
    if v == 0.0 {
        "0".into()
    } else {
        format!("{v}")
    }
}
fn jstr(v: &Value) -> Option<String> {
    v.as_str().map(|x| x.to_string())
}

#[derive(Deserialize, Clone)]
struct TypeBtn {
    ty: String,
    /// Inhalt des Knopfs (Bild + Name), vom Reiter gebaut und maskiert
    html: String,
    tip: String,
}
#[derive(Deserialize, Clone)]
struct Opt {
    v: String,
    label: String,
}
#[derive(Deserialize, Clone)]
struct Mat {
    id: String,
    name: String,
}
#[derive(Deserialize, Clone)]
struct Edit {
    #[serde(rename = "isNew")]
    is_new: bool,
    compact: bool,
    #[serde(rename = "canDel")]
    can_del: bool,
    #[serde(rename = "canCancel")]
    can_cancel: bool,
    #[serde(rename = "type")]
    ty: String,
    #[serde(rename = "lastAuto")]
    last_auto: Option<String>,
    v: HashMap<String, String>,
    single: bool,
    types: Vec<TypeBtn>,
    cones: Vec<String>,
    coats: Vec<Opt>,
    mats: Vec<Mat>,
}

/// Felder, die der Reiter beim Rechnen liest (Präfix + Name)
const FIELDS: [&str; 23] = [
    "name", "dia", "real", "wear", "shank", "flutelen", "len", "angle", "neck", "pitch", "tip", "corner", "flutes", "helix", "tmat", "coat", "rpm", "feed",
    "plunge", "ramp", "stepz", "notes", "mat",
];
const FLUTE_CHOICES: [u32; 5] = [1, 2, 3, 4, 6];
const HELIX: [&str; 4] = ["up", "down", "compression", "straight"];

/// Der Editor. p = "tl-" (Fenster) oder "tp-" (Reiter); im Fenster schließen Speichern, Abbrechen und Löschen es.
fn editor(
    p: &'static str,
    e: Edit,
    t: impl Fn(&str) -> String + Copy + 'static,
    call: impl Fn(&str, &[JsValue]) -> JsValue + Copy + 'static,
    dialog: bool,
) -> impl IntoView {
    let Edit {
        is_new,
        compact,
        can_del,
        can_cancel,
        ty,
        last_auto,
        v,
        single,
        types,
        cones,
        coats,
        mats,
    } = e;
    let id = move |k: &str| format!("{p}{k}");
    let g = |k: &str| v.get(k).cloned().unwrap_or_default();
    let ty_sig = RwSignal::new(ty);
    let single_sig = RwSignal::new(single);
    let flutes_on = RwSignal::new(pf(&g("flutes")));
    let side = RwSignal::new(String::new());
    let end = RwSignal::new(String::new());
    let end_label = RwSignal::new(String::new());
    let load = RwSignal::new((false, String::new()));
    let dial = RwSignal::new((false, String::new()));
    let calc_res = RwSignal::new(String::new());
    let last_auto = StoredValue::new(last_auto);
    let prev_dia = StoredValue::new(pf(&g("dia")));
    let cones = StoredValue::new(cones);
    let is_cone = move |ty: &str| cones.with_value(|c| c.iter().any(|x| x == ty));

    let read_raw = move || {
        let mut m: serde_json::Map<String, Value> = FIELDS.iter().map(|k| (k.to_string(), Value::String(value(&id(k))))).collect();
        m.insert("type".into(), Value::String(ty_sig.get_untracked()));
        m.insert("single".into(), Value::Bool(checked(&id("single"))));
        Value::Object(m).to_string()
    };
    let refresh = move || {
        // Fenster schon zu (z. B. sofort wieder geschlossen, bevor der erste Auffrisch-Schritt lief): nichts mehr zu tun
        if ty_sig.try_get_untracked().is_none() {
            return;
        }
        let r: Value = serde_json::from_str(&call("refresh", &[s(&read_raw())]).as_string().unwrap_or_default()).unwrap_or_default();
        let _ = single_sig.try_set(checked(&id("single")));
        set_prop(&id("flutelen"), "placeholder", &s(r["flPh"].as_str().unwrap_or("")));
        let _ = flutes_on.try_set(r["flutes"].as_f64().unwrap_or(f64::NAN));
        let _ = side.try_set(jstr(&r["side"]).unwrap_or_default());
        let _ = end.try_set(jstr(&r["end"]).unwrap_or_default());
        let _ = end_label.try_set(jstr(&r["endLabel"]).unwrap_or_default());
        // wie bisher: ohne Anzeige bleibt der alte Inhalt versteckt stehen
        let _ = load.try_update(|(on, h)| match jstr(&r["load"]) {
            Some(x) => {
                *on = true;
                *h = x;
            }
            None => *on = false,
        });
        let _ = dial.try_update(|(on, h)| match jstr(&r["dial"]) {
            Some(x) => {
                *on = true;
                *h = x;
            }
            None => *on = false,
        });
        if let Some(Some(last)) = last_auto.try_get_value() {
            let nm = value(&id("name"));
            if nm == last || nm.is_empty() {
                let auto = jstr(&r["auto"]).unwrap_or_default();
                set_val(&id("name"), &auto);
                last_auto.set_value(Some(auto));
            }
        }
    };
    // jede Eingabe (wie der Horcher an allen Feldern im bisherigen Editor)
    let on_input = move |k: &'static str| {
        move |_: web_sys::Event| {
            if k == "name" {
                last_auto.set_value(None);
                return;
            }
            // Gemessener Ø und Verschleiß hängen zusammen: Verschleiß = Nenn-Ø − gemessener Ø
            if k == "real" || k == "dia" {
                let (real, d) = (pf(&value(&id("real"))), pf(&value(&id("dia"))));
                if real > 0.0 && d > 0.0 {
                    set_val(&id("wear"), &dlg::fix(d - real, 4));
                } else if k == "real" {
                    set_val(&id("wear"), "0");
                }
            }
            if k == "wear" {
                let (w, d) = (pf(&value(&id("wear"))), pf(&value(&id("dia"))));
                set_val(
                    &id("real"),
                    &if w != 0.0 && !w.is_nan() && d > 0.0 {
                        dlg::fix(d - w, 4)
                    } else {
                        String::new()
                    },
                );
            }
            if k == "dia" {
                // Schaft-Ø zieht mit, solange er gleich groß war
                let d = pf(&value(&id("dia")));
                let ty = ty_sig.get_untracked();
                let cone = matches!(ty.as_str(), "vbit" | "chamfer" | "countersink" | "facemill" | "taper");
                if !cone && d > 0.0 && (pf(&value(&id("shank"))) - prev_dia.get_value()).abs() < 1e-6 {
                    set_val(&id("shank"), &js_str(d));
                }
                if d > 0.0 {
                    prev_dia.set_value(d);
                }
                set_prop(&id("real"), "placeholder", &s(&if d > 0.0 { js_str(d) } else { String::new() }));
            }
            refresh();
        }
    };
    // Art wählen: Winkel/Spitze/Radius/Spirale/Schneiden auf typische Werte, bei neuem Werkzeug alle Maße
    let type_click = move |ev: web_sys::MouseEvent| {
        let Some(b) = ev
            .target()
            .and_then(|x| x.dyn_into::<web_sys::Element>().ok())
            .and_then(|x| x.closest(".te-type").ok().flatten())
        else {
            return;
        };
        let ty = b.get_attribute("data-type").unwrap_or_default();
        ty_sig.set(ty.clone());
        let d: Value = serde_json::from_str(&call("defaults", &[s(&ty)]).as_string().unwrap_or_default()).unwrap_or_default();
        let set = |k: &str, key: &str| {
            if let Some(x) = d[key].as_str() {
                set_val(&id(k), x);
            }
        };
        set("angle", "angle");
        set("tip", "tip");
        set("corner", "corner");
        set("flutes", "flutes");
        set("pitch", "pitch");
        set("neck", "neck");
        if let Some(b) = d["single"].as_bool() {
            set_prop(&id("single"), "checked", &JsValue::from_bool(b));
        }
        set("helix", "helix");
        if is_new {
            set("dia", "dia");
            set("shank", "shank");
            set("len", "len");
            prev_dia.set_value(d["prevDia"].as_f64().unwrap_or(f64::NAN));
        }
        set("flutelen", "flutelen");
        refresh();
    };
    let calc = move |_| {
        let r: Value = serde_json::from_str(&call("calc", &[s(&read_raw())]).as_string().unwrap_or_default()).unwrap_or_default();
        for k in ["rpm", "feed", "plunge", "stepz"] {
            set_val(&id(k), r[k].as_str().unwrap_or(""));
        }
        calc_res.set(jstr(&r["text"]).unwrap_or_default());
        refresh();
    };
    let ok = move || {
        let bad = call("ok", &[s(&read_raw())]).as_string().unwrap_or_default();
        if !bad.is_empty() {
            focus(&id(&bad), false);
            if let Some(x) = el(&id(&bad)) {
                let _ = x.class_list().add_1("dlg-invalid");
            }
        } else if dialog {
            dlg::close();
        }
    };
    let keydown = move |ev: web_sys::KeyboardEvent| {
        let tag = ev
            .target()
            .and_then(|x| x.dyn_into::<web_sys::Element>().ok())
            .map(|x| x.tag_name())
            .unwrap_or_default();
        if ev.key() == "Enter" && tag != "TEXTAREA" {
            ev.prevent_default();
            ok();
        }
    };

    // Zeilen je Art zeigen (wie refresh im bisherigen Editor)
    let shown = move |cls: &'static str| {
        move || {
            let ty = ty_sig.get();
            let cone = is_cone(&ty);
            let single = ty == "threadmill" && single_sig.get();
            let on = match cls {
                "te-cone" => cone || ty == "threadmill" || ty == "taper",
                "te-single" => ty == "threadmill",
                "te-neck" => single,
                "te-pitch" => ty == "threadmill" && !single,
                "te-tip" => ty == "vbit" || ty == "chamfer" || ty == "taper",
                "te-taper" => ty == "taper",
                "te-corner" => ty == "bullnose",
                "te-wear" => !(cone || ty == "taper"),
                "te-helix-row" => !(cone && ty != "drill"),
                _ => true,
            };
            if on {
                ""
            } else {
                "none"
            }
        }
    };
    let num = move |key: &str, k: &'static str, step: &'static str, unit: String, cls: &'static str, tip: &str| {
        let tip = (!tip.is_empty()).then(|| t(tip));
        let (min, max) = if k == "wear" { ("-1", Some("1")) } else { ("0", None) };
        view! {
            <label class=format!("te-row {cls}") data-tip=tip style:display=shown(cls)><span>{t(key)}</span>
                <span class="dlg-num"><input id=id(k) type="number" value=g(k) min=min max=max step=step on:input=on_input(k)/><em>{unit}</em></span></label>
        }
    };
    let mm = || "mm".to_string();
    let type_btns = types
        .into_iter()
        .map(|b| {
            let ty2 = b.ty.clone();
            view! { <button type="button" class="te-type" class:active=move || ty_sig.with(|x| *x == ty2) data-type=b.ty data-tip=b.tip inner_html=b.html></button> }
        })
        .collect_view();
    let flute_btns = FLUTE_CHOICES
        .iter()
        .map(|&z| {
            view! {
                <button type="button" class="te-flute" class:active=move || flutes_on.get() == z as f64 data-z=z.to_string()
                    on:click=move |_| { set_val(&id("flutes"), &z.to_string()); refresh(); }>{z.to_string()}</button>
            }
        })
        .collect_view();
    let helix = g("helix");
    let helix_opts = HELIX
        .iter()
        .map(|x| view! { <option value=*x selected=helix == *x>{t(&format!("tl.helix.{x}"))}</option> })
        .collect_view();
    let tmat = g("tmat");
    let coat = g("coat");
    let coat_opts = coats
        .into_iter()
        .map(|c| view! { <option value=c.v.clone() selected=c.v == coat>{c.label}</option> })
        .collect_view();
    let mat = g("mat");
    let mat_opts = mats
        .into_iter()
        .map(|m| view! { <option value=m.id.clone() selected=m.id == mat>{m.name}</option> })
        .collect_view();
    // erstes Bild und Namensvorschlag, sobald die Felder stehen (wie refresh() am Ende von mountEditor)
    set_timeout(refresh, std::time::Duration::ZERO);

    view! {
        <div class=if compact { "te te-compact" } else { "te" } on:keydown=keydown>
            <label class="te-row te-name"><span>{t("tool.name")}</span>
                <input id=id("name") type="text" value=g("name") placeholder=t("lib.namePh") on:input=on_input("name")/></label>
            <div class="te-types" id=id("types") on:click=type_click>{type_btns}</div>
            <div class="te-main">
                <div class="te-preview">
                    <div class="te-side" id=id("side") inner_html=move || side.get()></div>
                    <div class="te-endbox">
                        <div id=id("end") inner_html=move || end.get()></div>
                        <div class="te-end-label" id=id("endlabel")>{move || end_label.get()}</div>
                    </div>
                </div>
                <div class="te-fields">
                    <fieldset><legend>{t("tl.geometry")}</legend>
                        {num("tool.dia", "dia", "0.1", mm(), "", "tl.diaTip")}
                        <label class="te-row te-wear" data-tip=t("tl.realDiaTip") style:display=shown("te-wear")><span>{t("tl.g.realDia")}</span>
                            <span class="dlg-num"><input id=id("real") type="number" value=g("real") placeholder=g("realPh") min="0" step="0.01" on:input=on_input("real")/><em>"mm"</em></span></label>
                        {num("tl.g.wear", "wear", "0.01", mm(), "te-wear", "tl.wearTip")}
                        {num("tl.g.shank", "shank", "0.1", mm(), "", "")}
                        {num("tl.g.fluteLen", "flutelen", "0.5", mm(), "", "tl.fluteLenTip")}
                        {num("tl.g.length", "len", "1", mm(), "", "tl.lengthTip")}
                        {num("tl.g.angle", "angle", "1", "°".into(), "te-cone", "")}
                        <label class="te-row te-single" data-tip=t("tl.singleTip") style:display=shown("te-single")><span>{t("tl.single")}</span>
                            <input id=id("single") type="checkbox" style="width:auto;" checked=single on:input=on_input("single")/></label>
                        {num("tl.g.neck", "neck", "0.05", mm(), "te-neck", "tl.neckTip")}
                        {num("tl.g.pitch", "pitch", "0.05", mm(), "te-pitch", "tl.pitchTip")}
                        {num("tl.g.tip", "tip", "0.05", mm(), "te-tip", "tl.tipTip")}
                        <div class="te-calc-res te-taper" style:display=shown("te-taper")>{t("tl.taperHint")}</div>
                        {num("tl.g.corner", "corner", "0.1", mm(), "te-corner", "")}
                        <div class="te-row"><span>{t("tl.g.flutes")}</span>
                            <span class="te-flutes">{flute_btns}<input id=id("flutes") type="number" min="1" max="12" step="1" value=g("flutes") on:input=on_input("flutes")/></span></div>
                        <label class="te-row te-helix-row" data-tip=t("tl.helixTip") style:display=shown("te-helix-row")><span>{t("tl.g.helix")}</span>
                            <select id=id("helix") on:input=on_input("helix")>{helix_opts}</select></label>
                        <label class="te-row"><span>{t("tl.g.toolMat")}</span>
                            <select id=id("tmat") on:input=on_input("tmat")>
                                <option value="carbide" selected=tmat != "hss">{t("tl.tmat.carbide")}</option>
                                <option value="hss" selected=tmat == "hss">{t("tl.tmat.hss")}</option>
                            </select></label>
                        <label class="te-row" data-tip=t("tl.coatTip")><span>{t("tl.g.coating")}</span>
                            <select id=id("coat") on:input=on_input("coat")>{coat_opts}</select></label>
                    </fieldset>
                    <fieldset><legend>{t("tl.cutting")}</legend>
                        {num("tool.rpm", "rpm", "500", t("unit.rpm"), "", "")}
                        <div class="te-calc-res te-dial" id=id("dial") style:display=move || if dial.with(|d| d.0) { "" } else { "none" }>{move || dial.with(|d| d.1.clone())}</div>
                        {num("tool.feed", "feed", "50", "mm/min".into(), "", "")}
                        {num("tool.plunge", "plunge", "50", "mm/min".into(), "", "")}
                        {num("tool.ramp", "ramp", "0.5", "°".into(), "", "tool.rampTip")}
                        {num("tool.stepz", "stepz", "0.1", mm(), "", "")}
                        <div class="te-calc" data-tip=t("tl.calcTip")>
                            <select id=id("mat") on:input=on_input("mat")>{mat_opts}</select>
                            <button type="button" id=id("calc") class="btn-secondary" on:click=calc>{format!("🧮 {}", t("tl.calc"))}</button>
                        </div>
                        <div class="te-calc-res" id=id("calcres")>{move || calc_res.get()}</div>
                        <div class="te-load" id=id("load") data-tip=t("load.tip") style:display=move || if load.with(|d| d.0) { "" } else { "none" }
                            inner_html=move || load.with(|d| d.1.clone())></div>
                    </fieldset>
                    <label class="te-row te-notes"><span>{t("tl.notes")}</span>
                        <textarea id=id("notes") rows="2" placeholder=t("tl.notesPh") on:input=on_input("notes")>{g("notes")}</textarea></label>
                </div>
            </div>
            <div class="dlg-buttons">
                {can_del.then(|| view! { <button id=id("del") class="btn-secondary dlg-danger" data-tip=t("tool.deleteTip")
                    on:click=move |_| { if call("del", &[]).as_bool().unwrap_or(false) && dialog { dlg::close(); } }>"🗑"</button> })}
                {can_cancel.then(|| view! { <button id=id("cancel") class="btn-secondary" style="flex:1;"
                    on:click=move |_| { call("cancel", &[]); if dialog { dlg::close(); } }>{t("dlg.cancel")}</button> })}
                <button id=id("ok") class="btn-primary" style="flex:2;" on:click=move |_| ok()>{format!("✔ {}", t(if is_new { "tool.create" } else { "tool.save" }))}</button>
            </div>
        </div>
    }
}

/// Werkzeug-Fenster öffnen. host: refresh(raw) → Bilder…, defaults(art), calc(raw), ok(raw) → falsches Feld oder "",
/// cancel(), del() → gelöscht?
#[wasm_bindgen]
pub fn open_tool_dialog(texts: &str, title: &str, edit: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let e: Edit = serde_json::from_str(edit).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let call = caller(host);
    let title = format!("🛠️ {title}");
    let close = move || {
        call("cancel", &[]);
        dlg::close();
    };
    dlg::open(move || {
        view! {
            <div id="tool-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { close(); } }>
                <div class="dlg-box te-dlg" role="dialog"><h3>{title}</h3><div class="te-host">{editor("tl-", e, t, call, true)}</div></div>
            </div>
        }
    })?;
    // wie bisher: Name markieren (nach dem Namensvorschlag)
    set_timeout(|| focus("tl-name", true), std::time::Duration::ZERO);
    Ok(())
}

// ---------------------------------------------------------------------
// Reiter „Werkzeuge“
// ---------------------------------------------------------------------

#[derive(Deserialize, Clone, PartialEq)]
struct Chip {
    f: String,
    on: bool,
    tip: Option<String>,
    html: String,
}
#[derive(Deserialize, Clone, PartialEq)]
struct Row {
    kind: String,
    #[serde(default)]
    ty: String,
    #[serde(default)]
    open: bool,
    #[serde(default)]
    html: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    sel: bool,
    #[serde(default)]
    def: bool,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    color: String,
    #[serde(default)]
    no: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    info: String,
    #[serde(default)]
    tip: String,
}
#[derive(Deserialize, Clone, PartialEq)]
struct PageMat {
    id: String,
    name: String,
}
#[derive(Deserialize, Clone, PartialEq)]
struct State {
    chips: Vec<Chip>,
    rows: Vec<Row>,
    #[serde(rename = "isNew")]
    is_new: bool,
    maxrpm: String,
    minrpm: String,
    maxfeed: String,
    spindle: String,
    mat: String,
    mats: Vec<PageMat>,
    rigid: String,
    router: String,
    dial: String,
    #[serde(rename = "dialRow")]
    dial_row: bool,
    #[serde(rename = "dupOff")]
    dup_off: bool,
    #[serde(rename = "upOff")]
    up_off: bool,
    #[serde(rename = "downOff")]
    down_off: bool,
}
#[derive(Deserialize, Clone)]
struct Head {
    color: String,
    no: String,
    name: String,
}
#[derive(Deserialize, Clone)]
struct PageEdit {
    head: Option<Head>,
    edit: Edit,
    focus: bool,
}

/// Auswahl-Listen des Reiters (Steifigkeit, Oberfräse) mit Texten
#[derive(Deserialize)]
struct Init {
    rigids: Vec<Opt>,
    routers: Vec<Opt>,
}

type EdSig = RwSignal<Option<(u32, PageEdit)>>;
thread_local! {
    /// Liste/Einstellungen, Material-Liste und Editor des gezeichneten Reiters (gehören zu seinem Griff in dlg::mount_page)
    static SIG: RefCell<Option<(RwSignal<Option<State>>, RwSignal<Vec<PageMat>>, EdSig)>> = const { RefCell::new(None) };
    /// Rechnungen des zuletzt gezeigten Editors (je Werkzeug eigene)
    static ED_HOST: RefCell<HashMap<u32, JsValue>> = RefCell::new(HashMap::new());
}

/// Gerüst des Reiters zeichnen. host: chip(f), search(v), group(art), select(id), def(id), add(), dup(), up(), down(),
/// setting(key, v), dialOk(v) → bool, matdb(), all()
#[wasm_bindgen]
pub fn mount_tool_page(page: web_sys::HtmlElement, texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let t = move |k: &str| tx.t(k);
    let call = caller(host);
    dlg::mount_page(page, move || {
        let st = RwSignal::new(None::<State>);
        let mats = RwSignal::new(Vec::<PageMat>::new());
        let ed: EdSig = RwSignal::new(None);
        SIG.with(|g| *g.borrow_mut() = Some((st, mats, ed)));
        let off = move |f: fn(&State) -> bool| move || st.with(|s| s.as_ref().map(f).unwrap_or(false));
        let chips = move || {
            st.with(|x| {
                x.as_ref()
                    .map(|x| {
                        x.chips
                            .iter()
                            .map(|c| {
                                let f = c.f.clone();
                                view! {
                                    <button type="button" class=if c.on { "tlp-chip on" } else { "tlp-chip" } data-filter=c.f.clone() data-tip=c.tip.clone()
                                        inner_html=c.html.clone() on:click=move |_| { call("chip", &[s(&f)]); }></button>
                                }
                            })
                            .collect_view()
                    })
                    .into_any()
            })
        };
        let list = move || {
            st.with(|s| {
                let Some(s) = s else { return ().into_any() };
                let rows = s
                    .rows
                    .iter()
                    .map(|r| {
                        if r.kind == "g" {
                            view! {
                                <div class=if r.open { "tlp-group" } else { "tlp-group closed" } data-group=r.ty.clone() data-tip=t("tl.groupTip")
                                    inner_html=r.html.clone()></div>
                            }
                            .into_any()
                        } else {
                            view! {
                                <div class=if r.sel { "tlp-item sel" } else { "tlp-item" } data-id=r.id.clone()>
                                    <div class="tlp-ico" inner_html=r.icon.clone()></div>
                                    <div class="tlp-txt">
                                        <div class="tlp-name"><b style=format!("color:{}", r.color)>{r.no.clone()}</b>{format!(" {}", r.name)}</div>
                                        <div class="tlp-info">{r.info.clone()}</div>
                                    </div>
                                    <button class=if r.def { "tlp-star on" } else { "tlp-star" } data-act="default" data-tip=r.tip.clone()>{if r.def { "★" } else { "☆" }}</button>
                                </div>
                            }
                            .into_any()
                        }
                    })
                    .collect_view();
                let empty = s.rows.is_empty().then(|| view! { <div class="tlp-empty">{t("tl.noMatch")}</div> });
                let new_item = s.is_new.then(|| {
                    view! { <div class="tlp-item sel tlp-newitem"><div class="tlp-txt"><div class="tlp-name">{format!("＋ {}", t("tool.newTitle"))}</div></div></div> }
                });
                view! { {rows}{empty}{new_item} }.into_any()
            })
        };
        // wie der Klick-Horcher an der Liste: Gruppe auf/zu, Stern = Standard, sonst auswählen
        let list_click = move |ev: web_sys::MouseEvent| {
            let Some(target) = ev.target().and_then(|x| x.dyn_into::<web_sys::Element>().ok()) else {
                return;
            };
            if let Some(g) = target.closest(".tlp-group").ok().flatten() {
                call("group", &[s(&g.get_attribute("data-group").unwrap_or_default())]);
                return;
            }
            let Some(item) = target.closest(".tlp-item[data-id]").ok().flatten() else {
                return;
            };
            let id = item.get_attribute("data-id").unwrap_or_default();
            if target.closest("[data-act=default]").ok().flatten().is_some() {
                call("def", &[s(&id)]);
                return;
            }
            call("select", &[s(&id)]);
        };
        // Einstellung übernehmen; Wählrad-Anzeige im offenen Werkzeug mitziehen; Wählrad-Liste prüfen
        let setting = move |fid: &'static str, key: &'static str| {
            move |_: web_sys::Event| {
                call("setting", &[s(key), s(&value(fid))]);
                if key == "router" || key == "dial" {
                    if let Some(x) = el("tp-rpm") {
                        if let Ok(ev) = web_sys::Event::new("input") {
                            let _ = x.dispatch_event(&ev);
                        }
                    }
                }
                if key == "dial" {
                    if let Some(x) = el("tps-dial") {
                        let ok = call("dialOk", &[s(&value("tps-dial"))]).as_bool().unwrap_or(false);
                        let _ = x.class_list().toggle_with_force("dlg-invalid", !ok);
                    }
                }
            }
        };
        let head = move || {
            ed.with(|e| {
                e.as_ref().map(|(_, e)| match &e.head {
                    Some(h) => view! { <h3>"🛠️ "<b style=format!("color:{}", h.color)>{h.no.clone()}</b>{format!(" {}", h.name)}</h3> }.into_any(),
                    None => view! { <h3>{format!("🛠️ {}", t("tool.newTitle"))}</h3> }.into_any(),
                })
            })
        };
        // bei jedem Aufruf ganz neu zeichnen (wie der bisherige Reiter), nicht nur die Felder angleichen
        let editor_view = view! {
            <For each=move || ed.get().into_iter() key=|(n, _)| *n children=move |(n, e)| {
                let h = ED_HOST.with(|m| m.borrow().get(&n).cloned()).unwrap_or(JsValue::UNDEFINED);
                editor("tp-", e.edit, t, caller(h), false)
            }/>
        };
        let opt_list = |items: Vec<Opt>| items.into_iter().map(|o| view! { <option value=o.v>{o.label}</option> }).collect_view();
        let mat_opts = move || mats.get().into_iter().map(|m| view! { <option value=m.id>{m.name}</option> }).collect_view();
        view! {
            <div class="tlp">
                <div class="tlp-left">
                    <div class="tlp-head">
                        <button id="tp-new" class="btn-primary" on:click=move |_| { call("add", &[]); }>{format!("＋ {}", t("tl.new"))}</button>
                        <button id="tp-dup" class="btn-secondary" data-tip=t("tl.dupTip") prop:disabled=off(|s| s.dup_off) on:click=move |_| { call("dup", &[]); }>"⧉"</button>
                        <button id="tp-up" class="btn-secondary" data-tip=t("tl.upTip") prop:disabled=off(|s| s.up_off) on:click=move |_| { call("up", &[]); }>"▲"</button>
                        <button id="tp-down" class="btn-secondary" data-tip=t("tl.downTip") prop:disabled=off(|s| s.down_off) on:click=move |_| { call("down", &[]); }>"▼"</button>
                    </div>
                    <div id="tp-chips" class="tlp-chips" style:display=move || if st.with(|s| s.as_ref().map(|s| s.chips.is_empty()).unwrap_or(true)) { "none" } else { "" }>{chips}</div>
                    <input id="tp-search" class="tlp-search" type="search" placeholder=t("tl.searchPh") on:input=move |ev| { call("search", &[s(&event_target_value(&ev))]); }/>
                    <div id="tp-list" class="tlp-list" on:click=list_click>{list}</div>
                    <div class="tlp-settings">
                        <h4>{format!("⚙️ {}", t("tl.settings"))}</h4>
                        <label class="te-row" data-tip=t("tl.set.maxRpmTip")><span>{t("tl.set.maxRpm")}</span><span class="dlg-num"><input id="tps-maxrpm" type="number" min="100" step="1000"
                            on:change=setting("tps-maxrpm", "maxRpm")/><em>{t("unit.rpm")}</em></span></label>
                        <label class="te-row" data-tip=t("tl.set.minRpmTip")><span>{t("tl.set.minRpm")}</span><span class="dlg-num"><input id="tps-minrpm" type="number" min="0" step="1000"
                            on:change=setting("tps-minrpm", "minRpm")/><em>{t("unit.rpm")}</em></span></label>
                        <label class="te-row" data-tip=t("tl.set.maxFeedTip")><span>{t("tl.set.maxFeed")}</span><span class="dlg-num"><input id="tps-maxfeed" type="number" min="10" step="100"
                            on:change=setting("tps-maxfeed", "maxFeed")/><em>"mm/min"</em></span></label>
                        <label class="te-row" data-tip=t("tl.set.spindleTip")><span>{t("tl.set.spindle")}</span><span class="dlg-num"><input id="tps-spindle" type="number" min="0" step="50"
                            on:change=setting("tps-spindle", "spindleW")/><em>"W"</em></span></label>
                        <label class="te-row" data-tip=t("tl.set.rigidTip")><span>{t("tl.set.rigid")}</span><select id="tps-rigid" on:change=setting("tps-rigid", "rigid")>
                            {opt_list(init.rigids)}</select></label>
                        <label class="te-row" data-tip=t("tl.set.routerTip")><span>{t("tl.set.router")}</span><select id="tps-router" on:change=setting("tps-router", "router")>
                            {opt_list(init.routers)}</select></label>
                        <label class="te-row" id="tps-dial-row" data-tip=t("tl.set.dialTip") style:display=move || if st.with(|s| s.as_ref().map(|s| s.dial_row).unwrap_or(true)) { "" } else { "none" }>
                            <span>{t("tl.set.dial")}</span><input id="tps-dial" type="text" maxlength="120" placeholder="10000, 12000, 17000 …" on:change=setting("tps-dial", "dial")/></label>
                        <label class="te-row"><span>{t("tl.set.material")}</span><span class="tps-matrow"><select id="tps-mat" on:change=setting("tps-mat", "material")>{mat_opts}</select>
                            <button id="tps-matdb" class="btn-secondary btn-icon" type="button" data-tip=t("matdb.btnTip") on:click=move |_| { call("matdb", &[]); }>"📚"</button></span></label>
                        <button id="tps-all" class="btn-secondary" data-tip=t("tl.set.allTip") on:click=move |_| { call("all", &[]); }>{format!("🧮 {}", t("tl.set.all"))}</button>
                        <div class="tool-scope">{t("tl.set.hint")}</div>
                    </div>
                </div>
                <div class="tlp-right">
                    <div class="tlp-edit-head" id="tp-edit-head">{head}</div>
                    <div id="tp-editor">{editor_view}</div>
                </div>
            </div>
        }
    });
    Ok(())
}

/// Liste, Filter und Einstellungen neu füllen (nach jeder Änderung der Bibliothek)
#[wasm_bindgen]
pub fn tool_page_state(json: &str) -> Result<(), JsValue> {
    let st: State = serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let Some((sig, mats, _)) = SIG.with(|g| *g.borrow()) else { return Ok(()) };
    // Material-Liste nur neu, wenn man nicht gerade darin wählt
    if !focused("tps-mat") {
        let _ = mats.try_set(st.mats.clone());
    }
    let vals = [
        ("tps-maxrpm", st.maxrpm.clone()),
        ("tps-minrpm", st.minrpm.clone()),
        ("tps-maxfeed", st.maxfeed.clone()),
        ("tps-spindle", st.spindle.clone()),
        ("tps-mat", st.mat.clone()),
        ("tps-rigid", st.rigid.clone()),
        ("tps-router", st.router.clone()),
        ("tps-dial", st.dial.clone()),
    ];
    let _ = sig.try_set(Some(st));
    // erst wenn die Auswahl-Listen stehen (Leptos zeichnet kurz danach)
    set_timeout(
        move || {
            for (id, v) in vals.iter() {
                setv(id, v);
            }
        },
        std::time::Duration::ZERO,
    );
    Ok(())
}

/// Editor neu aufbauen (Auswahl gewechselt, gespeichert, neues Werkzeug …); host = Rechnungen für dieses Werkzeug
#[wasm_bindgen]
pub fn tool_page_editor(json: &str, host: JsValue) -> Result<(), JsValue> {
    let e: PageEdit = serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let Some((_, _, sig)) = SIG.with(|g| *g.borrow()) else { return Ok(()) };
    let n = sig.try_with_untracked(|x| x.as_ref().map(|(n, _)| n + 1).unwrap_or(0)).unwrap_or(0);
    ED_HOST.with(|m| {
        let mut m = m.borrow_mut();
        m.clear();
        m.insert(n, host);
    });
    let focus_name = e.focus;
    let _ = sig.try_set(Some((n, e)));
    if focus_name {
        set_timeout(|| set_timeout(|| focus("tp-name", true), std::time::Duration::ZERO), std::time::Duration::ZERO);
    }
    Ok(())
}
