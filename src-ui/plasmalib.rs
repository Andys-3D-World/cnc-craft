//! REITER „PLASMA-BIBLIOTHEK“ ALS RUST-OBERFLÄCHE (Schalter „Rust“). Gleicher Reiter wie `src/ui/plasmaLibPage.ts`
//! (Kennungen, Klassen). Wie dort bleibt das Gerüst stehen: Liste und Einstellungen werden bei jeder Änderung neu
//! gefüllt (`plasma_lib_state`), der Editor nur beim Auswählen, Speichern usw. (`plasma_lib_editor`) – so bleibt eine
//! angefangene Eingabe im Editor stehen, wenn sich die Bibliothek anderswo ändert. Daten, Speichern, das Bild und die
//! Infozeile macht der Reiter (host); Namen und Material kommen nur als Text in die Oberfläche.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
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
        host.with_value(|h| {
            let Some(f) = js_fn(h, name) else { return JsValue::UNDEFINED };
            f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>())
                .unwrap_or(JsValue::UNDEFINED)
        })
    }
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}
fn el(id: &str) -> Option<web_sys::Element> {
    document().get_element_by_id(id)
}
/// Feldwert (Eingabe, Textfeld) wie `.value`
fn value(id: &str) -> String {
    el(id)
        .and_then(|e| js_sys::Reflect::get(&e, &"value".into()).ok())
        .and_then(|v| v.as_string())
        .unwrap_or_default()
}
fn set_prop(id: &str, key: &str, v: &JsValue) {
    if let Some(e) = el(id) {
        let _ = js_sys::Reflect::set(&e, &key.into(), v);
    }
}
/// Feld füllen, außer man tippt gerade darin (wie setv im Reiter)
fn setv(id: &str, v: &str) {
    if let Some(e) = el(id) {
        if document().active_element().as_ref() != Some(&e) {
            let _ = js_sys::Reflect::set(&e, &"value".into(), &s(v));
        }
    }
}
fn focus(id: &str) {
    if let Some(e) = el(id).and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
        let _ = e.focus();
    }
}

#[derive(Deserialize, Clone, PartialEq)]
struct Item {
    id: String,
    color: String,
    name: String,
    info: String,
    sel: bool,
    def: bool,
}
#[derive(Deserialize, Clone, PartialEq)]
struct State {
    items: Vec<Item>,
    #[serde(rename = "isNew")]
    is_new: bool,
    #[serde(rename = "safeZ")]
    safe_z: String,
    overcut: String,
    #[serde(rename = "useZ")]
    use_z: bool,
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
    name: String,
}
#[derive(Deserialize, Clone)]
struct Edit {
    /// Kennung des bearbeiteten Schnitts, None = neuer Schnitt
    id: Option<String>,
    head: Option<Head>,
    name: String,
    color: String,
    material: String,
    notes: String,
    vals: HashMap<String, String>,
    colors: Vec<String>,
    mats: Vec<String>,
    #[serde(rename = "canDel")]
    can_del: bool,
}

thread_local! {
    /// Liste/Einstellungen und Editor des gezeichneten Reiters (gehören zu seinem Griff in dlg::mount_page)
    static SIG: RefCell<Option<(RwSignal<Option<State>>, RwSignal<Option<(u32, Edit)>>)>> = const { RefCell::new(None) };
}

/// Gerüst zeichnen. host: select(id), def(id), add(), presets(), dup(), up(), down(), useZ(b), setting(key, v) → Wert,
/// preview(json) → {svg,label}, ok(json), cancel(), del(id)
#[wasm_bindgen]
pub fn mount_plasma_lib(page: web_sys::HtmlElement, texts: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let call = caller(host);
    dlg::mount_page(page, move || {
        let st = RwSignal::new(None::<State>);
        let ed = RwSignal::new(None::<(u32, Edit)>);
        SIG.with(|g| *g.borrow_mut() = Some((st, ed)));
        let off = move |f: fn(&State) -> bool| move || st.with(|s| s.as_ref().map(f).unwrap_or(false));
        let list = move || {
            st.with(|s| {
                let Some(s) = s else { return ().into_any() };
                let items = s
                    .items
                    .iter()
                    .map(|c| {
                        view! {
                            <div class={if c.sel { "tlp-item sel" } else { "tlp-item" }} data-id=c.id.clone()>
                                <div class="tlp-ico"><span class="llp-swatch" style=format!("background:{}", c.color)></span></div>
                                <div class="tlp-txt">
                                    <div class="tlp-name">{c.name.clone()}</div>
                                    <div class="tlp-info">{c.info.clone()}</div>
                                </div>
                                <button class={if c.def { "tlp-star on" } else { "tlp-star" }} data-act="default"
                                    data-tip=t(if c.def { "plib.isDefault" } else { "plib.makeDefault" })>{if c.def { "★" } else { "☆" }}</button>
                            </div>
                        }
                    })
                    .collect_view();
                let new_item = s.is_new.then(|| {
                    view! { <div class="tlp-item sel tlp-newitem"><div class="tlp-txt"><div class="tlp-name">{format!("＋ {}", t("plasma.newTitle"))}</div></div></div> }
                });
                view! { {items}{new_item} }.into_any()
            })
        };
        // wie der Klick-Horcher an der Liste: Stern = Standard, sonst auswählen
        let list_click = move |ev: web_sys::MouseEvent| {
            let Some(target) = ev.target().and_then(|x| x.dyn_into::<web_sys::Element>().ok()) else {
                return;
            };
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
        let setting = move |id: &'static str, key: &'static str| {
            move |_| {
                let v = call("setting", &[s(key), s(&value(id))]).as_string().unwrap_or_default();
                set_prop(id, "value", &s(&v));
            }
        };
        let head = move || {
            ed.with(|e| {
                e.as_ref().map(|(_, e)| match &e.head {
                    Some(h) => {
                        view! { <h3>"🔥 "<span class="llp-swatch" style=format!("background:{}", h.color)></span>{format!(" {}", h.name)}</h3> }.into_any()
                    }
                    None => view! { <h3>{format!("🔥 {}", t("plasma.newTitle"))}</h3> }.into_any(),
                })
            })
        };
        // bei jedem Aufruf ganz neu zeichnen (wie der bisherige Reiter), nicht nur die Felder angleichen
        let editor_view = view! { <For each=move || ed.get().into_iter() key=|(n, _)| *n children=move |(_, e)| editor(e, t, call)/> };
        view! {
            <div class="tlp">
                <div class="tlp-left">
                    <div class="tlp-head">
                        <button id="pp-new" class="btn-primary" on:click=move |_| { call("add", &[]); }>{format!("＋ {}", t("plib.new"))}</button>
                        <button id="pp-dup" class="btn-secondary" data-tip=t("plib.dupTip") prop:disabled=off(|s| s.dup_off) on:click=move |_| { call("dup", &[]); }>"⧉"</button>
                        <button id="pp-up" class="btn-secondary" data-tip=t("plib.upTip") prop:disabled=off(|s| s.up_off) on:click=move |_| { call("up", &[]); }>"▲"</button>
                        <button id="pp-down" class="btn-secondary" data-tip=t("plib.downTip") prop:disabled=off(|s| s.down_off) on:click=move |_| { call("down", &[]); }>"▼"</button>
                    </div>
                    <button id="pp-presets" class="btn-secondary" style="width:100%;margin:4px 0;" data-tip=t("ppre.tip")
                        on:click=move |_| { call("presets", &[]); }>{format!("📋 {}", t("llib.pre.button"))}</button>
                    <div id="pp-list" class="tlp-list" on:click=list_click>{list}</div>
                    <div class="tlp-settings">
                        <h4>{format!("⚙️ {}", t("plasma.settings"))}</h4>
                        <label class="te-row" data-tip=t("plasma.useZTip")><span>{t("plasma.useZ")}</span><input id="pps-usez" type="checkbox" style="width:auto;"
                            on:change=move |ev| { call("useZ", &[JsValue::from_bool(event_target_checked(&ev))]); }/></label>
                        <label class="te-row"><span>{t("plasma.safeZ")}</span><span class="dlg-num"><input id="pps-safez" type="number" min="0" step="1"
                            prop:disabled=move || st.with(|s| s.as_ref().map(|s| !s.use_z).unwrap_or(false)) on:change=setting("pps-safez", "safeZ")/><em>"mm"</em></span></label>
                        <label class="te-row" data-tip=t("plasma.overcutTip")><span>{t("plasma.overcut")}</span><span class="dlg-num"><input id="pps-overcut" type="number" min="0" step="0.5"
                            on:change=setting("pps-overcut", "overcut")/><em>"mm"</em></span></label>
                        <div class="tool-scope">{t("plib.settingsHint")}</div>
                    </div>
                </div>
                <div class="tlp-right">
                    <div class="tlp-edit-head" id="pp-edit-head">{head}</div>
                    <div id="pp-editor">{editor_view}</div>
                </div>
            </div>
        }
    });
    Ok(())
}

/// Liste und Einstellungen neu füllen (nach jeder Änderung der Bibliothek)
#[wasm_bindgen]
pub fn plasma_lib_state(json: &str) -> Result<(), JsValue> {
    let st: State = serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let Some((sig, _)) = SIG.with(|g| *g.borrow()) else { return Ok(()) };
    setv("pps-safez", &st.safe_z);
    setv("pps-overcut", &st.overcut);
    set_prop("pps-usez", "checked", &JsValue::from_bool(st.use_z));
    let _ = sig.try_set(Some(st));
    Ok(())
}

/// Editor neu aufbauen (Auswahl gewechselt, gespeichert, neuer Schnitt …)
#[wasm_bindgen]
pub fn plasma_lib_editor(json: &str) -> Result<(), JsValue> {
    let e: Edit = serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let Some((_, sig)) = SIG.with(|g| *g.borrow()) else { return Ok(()) };
    let n = sig.try_with_untracked(|x| x.as_ref().map(|(n, _)| n + 1).unwrap_or(0)).unwrap_or(0);
    let _ = sig.try_set(Some((n, e)));
    Ok(())
}

const NUMS: [&str; 9] = ["thick", "amps", "speed", "kerf", "lead", "leadout", "ph", "pd", "ch"];

fn editor(e: Edit, t: impl Fn(&str) -> String + Copy + 'static, call: impl Fn(&str, &[JsValue]) -> JsValue + Copy + 'static) -> impl IntoView {
    let Edit {
        id,
        head: _,
        name,
        color,
        material,
        notes,
        vals,
        colors,
        mats,
        can_del,
    } = e;
    let is_cut = id.is_some();
    let id = StoredValue::new(id);
    let color = RwSignal::new(color);
    let bad_name = RwSignal::new(false);
    let bad_speed = RwSignal::new(false);
    let svg = RwSignal::new(String::new());
    let label = RwSignal::new(String::new());
    let nums = move || {
        let m: serde_json::Map<String, serde_json::Value> = NUMS
            .iter()
            .map(|k| (k.to_string(), serde_json::Value::String(value(&format!("pp-{k}")))))
            .collect();
        serde_json::Value::Object(m)
    };
    let preview = move |nums: serde_json::Value| {
        let arg = serde_json::json!({ "color": color.get_untracked(), "vals": nums }).to_string();
        let r = call("preview", &[s(&arg)]).as_string().unwrap_or_default();
        let v: serde_json::Value = serde_json::from_str(&r).unwrap_or_default();
        svg.set(v["svg"].as_str().unwrap_or("").to_string());
        label.set(v["label"].as_str().unwrap_or("").to_string());
    };
    let refresh = move || preview(nums());
    let ok = move || {
        let name = value("pp-name").trim().to_string();
        if name.is_empty() {
            focus("pp-name");
            bad_name.set(true);
            return;
        }
        let sp = dlg::num(&value("pp-speed"), f64::NAN, f64::NEG_INFINITY, f64::INFINITY);
        if !(sp > 0.0) {
            focus("pp-speed");
            bad_speed.set(true);
            return;
        }
        let data = serde_json::json!({
            "id": id.get_value(), "name": name, "color": color.get_untracked(),
            "material": value("pp-material").trim(), "notes": value("pp-notes"), "vals": nums(),
        });
        call("ok", &[s(&data.to_string())]);
    };
    // erstes Bild aus den Startwerten (die Felder gibt es erst nach dem Zeichnen)
    preview(serde_json::Value::Object(
        NUMS.iter()
            .map(|k| (k.to_string(), serde_json::Value::String(vals.get(*k).cloned().unwrap_or_default())))
            .collect(),
    ));
    let num = move |key: &str, fid: &'static str, step: &'static str, unit: &'static str, tip: &str| {
        let tip = (!tip.is_empty()).then(|| t(tip));
        let v = vals.get(fid).cloned().unwrap_or_default();
        let invalid = move || fid == "speed" && bad_speed.get();
        view! {
            <label class="te-row" data-tip=tip><span>{t(key)}</span>
                <span class="dlg-num"><input id=format!("pp-{fid}") type="number" value=v min="0" step=step class:dlg-invalid=invalid on:input=move |_| refresh()/><em>{unit}</em></span></label>
        }
    };
    let swatches = colors
        .into_iter()
        .map(|c| {
            let c2 = c.clone();
            let c3 = c.clone();
            view! {
                <button type="button" class="ll-color" class:active=move || color.with(|x| *x == c2) data-color=c.clone() style=format!("background:{c}")
                    on:click=move |_| { color.set(c3.clone()); refresh(); }></button>
            }
        })
        .collect_view();
    let mats = mats.into_iter().map(|m| view! { <option value=m></option> }).collect_view();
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
    if !is_cut {
        set_timeout(|| focus("pp-name"), std::time::Duration::ZERO);
    }
    view! {
        <div class="te" on:keydown=keydown>
            <label class="te-row te-name"><span>{t("laser.name")}</span>
                <input id="pp-name" type="text" value=name placeholder=t("plasma.namePh") class:dlg-invalid=move || bad_name.get() on:input=move |_| refresh()/></label>
            <div class="te-main">
                <div class="te-preview">
                    <div id="pp-preview" inner_html=move || svg.get()></div>
                    <div class="te-end-label" id="pp-prevlabel">{move || label.get()}</div>
                </div>
                <div class="te-fields">
                    <fieldset><legend>{t("plib.material")}</legend>
                        <div class="te-row"><span>{t("laser.color")}</span>
                            <span class="ll-colors llp-colors">{swatches}</span></div>
                        <label class="te-row"><span>{t("llib.matName")}</span>
                            <input id="pp-material" type="text" list="pp-matlist" value=material placeholder=t("plib.matPh") style="width:180px;" on:input=move |_| refresh()/></label>
                        <datalist id="pp-matlist">{mats}</datalist>
                        {num("plib.thickness", "thick", "0.5", "mm", "")}
                        {num("plib.amps", "amps", "5", "A", "plib.ampsTip")}
                    </fieldset>
                    <fieldset><legend>{t("plib.cutting")}</legend>
                        {num("laser.speed", "speed", "100", "mm/min", "")}
                        {num("plasma.kerf", "kerf", "0.1", "mm", "plib.kerfTip")}
                        {num("plasma.leadIn", "lead", "0.5", "mm", "plib.leadTip")}
                        {num("plasma.leadOut", "leadout", "0.5", "mm", "plasma.leadOutTip")}
                    </fieldset>
                    <fieldset><legend>{t("plib.heights")}</legend>
                        {num("plasma.pierceHeight", "ph", "0.1", "mm", "plib.phTip")}
                        {num("plasma.pierceDelay", "pd", "0.1", "s", "plib.pdTip")}
                        {num("plasma.cutHeight", "ch", "0.1", "mm", "plib.chTip")}
                    </fieldset>
                    <label class="te-row te-notes"><span>{t("tl.notes")}</span>
                        <textarea id="pp-notes" rows="2" placeholder=t("plib.notesPh") on:input=move |_| refresh()>{notes}</textarea></label>
                </div>
            </div>
            <div class="dlg-hint">{t("plasma.dlgHint")}</div>
            <div class="dlg-buttons">
                {(is_cut && can_del).then(|| view! { <button id="pp-del" class="btn-secondary dlg-danger" data-tip=t("plib.deleteTip")
                    on:click=move |_| { call("del", &[s(&id.get_value().unwrap_or_default())]); }>"🗑"</button> })}
                {(!is_cut).then(|| view! { <button id="pp-cancel" class="btn-secondary" style="flex:1;" on:click=move |_| { call("cancel", &[]); }>{t("dlg.cancel")}</button> })}
                <button id="pp-ok" class="btn-primary" style="flex:2;" on:click=move |_| ok()>{format!("✔ {}", t(if is_cut { "tool.save" } else { "tool.create" }))}</button>
            </div>
        </div>
    }
}
