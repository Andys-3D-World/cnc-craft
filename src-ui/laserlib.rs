//! REITER „LASER-BIBLIOTHEK“ ALS RUST-OBERFLÄCHE (Schalter „Rust“). Gleicher Reiter wie `src/ui/laserLibPage.ts`
//! (Kennungen, Klassen). Wie dort bleibt das Gerüst stehen: Liste und Einstellungen werden bei jeder Änderung neu
//! gefüllt (`laser_lib_state`), der Editor nur beim Auswählen, Speichern usw. (`laser_lib_editor`) – so bleibt eine
//! angefangene Eingabe im Editor stehen, wenn sich die Bibliothek anderswo ändert. Daten, Speichern, die Bilder, die
//! Infozeilen und die Laser-Einstellungen macht der Reiter (host); Namen und Material kommen nur als Text in die Oberfläche.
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
    glyph: String,
    no: String,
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
    smax: String,
    #[serde(rename = "dyn")]
    dyn_: bool,
    corner: bool,
    cacc: String,
    cmin: String,
    kerf: String,
    scan: String,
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
    glyph: String,
    name: String,
}
#[derive(Deserialize, Clone)]
struct ModeBtn {
    m: String,
    /// Inhalt des Knopfs (Bild + Name), vom Reiter gebaut und maskiert
    html: String,
    tip: String,
}
#[derive(Deserialize, Clone)]
struct Kind {
    k: String,
    label: String,
}
#[derive(Deserialize, Clone)]
struct Edit {
    /// Kennung der bearbeiteten Ebene, None = neue Ebene
    id: Option<String>,
    head: Option<Head>,
    name: String,
    color: String,
    mode: String,
    material: String,
    notes: String,
    air: bool,
    #[serde(rename = "fillKind")]
    fill_kind: String,
    vals: HashMap<String, String>,
    colors: Vec<String>,
    modes: Vec<ModeBtn>,
    kinds: Vec<Kind>,
    mats: Vec<String>,
    #[serde(rename = "canDel")]
    can_del: bool,
}

thread_local! {
    /// Liste/Einstellungen und Editor des gezeichneten Reiters (gehören zu seinem Griff in dlg::mount_page)
    static SIG: RefCell<Option<(RwSignal<Option<State>>, RwSignal<Option<(u32, Edit)>>)>> = const { RefCell::new(None) };
}

/// Gerüst zeichnen. host: select(id), def(id), add(), presets(), dup(), up(), down(), dyn(b), corner(b),
/// setting(key, v) → Text fürs Feld oder nichts, preview(json) → {svg,label,dpi}, ok(json), cancel(), del(id)
#[wasm_bindgen]
pub fn mount_laser_lib(page: web_sys::HtmlElement, texts: &str, host: JsValue) -> Result<(), JsValue> {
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
                                <div class="tlp-ico"><span class="llp-swatch" style=format!("background:{}", c.color)>{c.glyph.clone()}</span></div>
                                <div class="tlp-txt">
                                    <div class="tlp-name"><b class="llp-no">{c.no.clone()}</b>{format!(" {}", c.name)}</div>
                                    <div class="tlp-info">{c.info.clone()}</div>
                                </div>
                                <button class={if c.def { "tlp-star on" } else { "tlp-star" }} data-act="default"
                                    data-tip=t(if c.def { "llib.isDefault" } else { "llib.makeDefault" })>{if c.def { "★" } else { "☆" }}</button>
                            </div>
                        }
                    })
                    .collect_view();
                let new_item = s.is_new.then(|| {
                    view! { <div class="tlp-item sel tlp-newitem"><div class="tlp-txt"><div class="tlp-name">{format!("＋ {}", t("laser.newTitle"))}</div></div></div> }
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
        // Einstellung übernehmen; kommt Text zurück, steht er danach im Feld
        let setting = move |id: &'static str, key: &'static str| {
            move |_| {
                if let Some(v) = call("setting", &[s(key), s(&value(id))]).as_string() {
                    set_prop(id, "value", &s(&v));
                }
            }
        };
        let head = move || {
            ed.with(|e| {
                e.as_ref().map(|(_, e)| match &e.head {
                    Some(h) => view! {
                        <h3>"🔦 "<span class="llp-swatch" style=format!("background:{}", h.color)>{h.glyph.clone()}</span>{format!(" {}", h.name)}</h3>
                    }
                    .into_any(),
                    None => view! { <h3>{format!("🔦 {}", t("laser.newTitle"))}</h3> }.into_any(),
                })
            })
        };
        // bei jedem Aufruf ganz neu zeichnen (wie der bisherige Reiter), nicht nur die Felder angleichen
        let editor_view = view! { <For each=move || ed.get().into_iter() key=|(n, _)| *n children=move |(_, e)| editor(e, t, call)/> };
        let shown = move |f: fn(&State) -> bool| move || if st.with(|s| s.as_ref().map(f).unwrap_or(true)) { "" } else { "none" };
        view! {
            <div class="tlp">
                <div class="tlp-left">
                    <div class="tlp-head">
                        <button id="lp-new" class="btn-primary" on:click=move |_| { call("add", &[]); }>{format!("＋ {}", t("llib.new"))}</button>
                        <button id="lp-dup" class="btn-secondary" data-tip=t("llib.dupTip") prop:disabled=off(|s| s.dup_off) on:click=move |_| { call("dup", &[]); }>"⧉"</button>
                        <button id="lp-up" class="btn-secondary" data-tip=t("llib.upTip") prop:disabled=off(|s| s.up_off) on:click=move |_| { call("up", &[]); }>"▲"</button>
                        <button id="lp-down" class="btn-secondary" data-tip=t("llib.downTip") prop:disabled=off(|s| s.down_off) on:click=move |_| { call("down", &[]); }>"▼"</button>
                    </div>
                    <button id="lp-presets" class="btn-secondary" style="width:100%;margin:4px 0;" data-tip=t("llib.pre.tip")
                        on:click=move |_| { call("presets", &[]); }>{format!("📋 {}", t("llib.pre.button"))}</button>
                    <div id="lp-list" class="tlp-list" on:click=list_click>{list}</div>
                    <div class="tlp-settings">
                        <h4>{format!("⚙️ {}", t("laser.settings"))}</h4>
                        <label class="te-row" data-tip=t("laser.sMaxTip")><span>{t("laser.sMax")}</span><span class="dlg-num"><input id="lps-smax" type="number" min="1" step="1"
                            on:change=setting("lps-smax", "sMax")/><em>"S"</em></span></label>
                        <label class="te-row" data-tip=t("laser.dynamicTip")><span>{t("laser.dynamic")}</span><input id="lps-dyn" type="checkbox" style="width:auto;"
                            on:change=move |ev| { call("dyn", &[JsValue::from_bool(event_target_checked(&ev))]); }/></label>
                        // Ecken-Leistung nur ohne M4 (mit M4 regelt das Board selbst)
                        <div id="lps-corner-box" style:display=shown(|s| !s.dyn_)>
                            <label class="te-row" data-tip=t("laser.cornerTip")><span>{t("laser.corner")}</span><input id="lps-corner" type="checkbox" style="width:auto;"
                                on:change=move |ev| { call("corner", &[JsValue::from_bool(event_target_checked(&ev))]); }/></label>
                            <div id="lps-corner-vals" style:display=shown(|s| s.corner)>
                                <label class="te-row" data-tip=t("laser.cornerAccelTip")><span>{t("laser.cornerAccel")}</span><span class="dlg-num"><input id="lps-cacc" type="number" min="50" step="100"
                                    on:change=setting("lps-cacc", "cornerAccel")/><em>"mm/s²"</em></span></label>
                                <label class="te-row" data-tip=t("laser.cornerMinTip")><span>{t("laser.cornerMin")}</span><span class="dlg-num"><input id="lps-cmin" type="number" min="0" max="100" step="5"
                                    on:change=setting("lps-cmin", "cornerMin")/><em>"%"</em></span></label>
                            </div>
                        </div>
                        <label class="te-row" data-tip=t("laser.kerfTip")><span>{t("laser.kerf")}</span><span class="dlg-num"><input id="lps-kerf" type="number" min="0" max="2" step="0.01"
                            on:change=setting("lps-kerf", "kerf")/><em>"mm"</em></span></label>
                        <label class="te-row" data-tip=t("laser.scanTip")><span>{t("laser.scan")}</span><input id="lps-scan" type="text" placeholder="1000:0.05, 3000:0.1" style="width:130px;"
                            on:change=setting("lps-scan", "scan")/></label>
                        <div class="tool-scope">{t("llib.orderHint")}</div>
                    </div>
                </div>
                <div class="tlp-right">
                    <div class="tlp-edit-head" id="lp-edit-head">{head}</div>
                    <div id="lp-editor">{editor_view}</div>
                </div>
            </div>
        }
    });
    Ok(())
}

/// Liste und Einstellungen neu füllen (nach jeder Änderung der Bibliothek)
#[wasm_bindgen]
pub fn laser_lib_state(json: &str) -> Result<(), JsValue> {
    let st: State = serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let Some((sig, _)) = SIG.with(|g| *g.borrow()) else { return Ok(()) };
    setv("lps-smax", &st.smax);
    set_prop("lps-dyn", "checked", &JsValue::from_bool(st.dyn_));
    set_prop("lps-corner", "checked", &JsValue::from_bool(st.corner));
    setv("lps-kerf", &st.kerf);
    setv("lps-scan", &st.scan);
    setv("lps-cacc", &st.cacc);
    setv("lps-cmin", &st.cmin);
    let _ = sig.try_set(Some(st));
    Ok(())
}

/// Editor neu aufbauen (Auswahl gewechselt, gespeichert, neue Ebene …)
#[wasm_bindgen]
pub fn laser_lib_editor(json: &str) -> Result<(), JsValue> {
    let e: Edit = serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let Some((_, sig)) = SIG.with(|g| *g.borrow()) else { return Ok(()) };
    let n = sig.try_with_untracked(|x| x.as_ref().map(|(n, _)| n + 1).unwrap_or(0)).unwrap_or(0);
    let _ = sig.try_set(Some((n, e)));
    Ok(())
}

const NUMS: [&str; 11] = [
    "power",
    "speed",
    "passes",
    "leadin",
    "overcut",
    "zstep",
    "fill-power",
    "fill-speed",
    "interval",
    "angle",
    "thick",
];

fn editor(e: Edit, t: impl Fn(&str) -> String + Copy + 'static, call: impl Fn(&str, &[JsValue]) -> JsValue + Copy + 'static) -> impl IntoView {
    let Edit {
        id,
        head: _,
        name,
        color,
        mode,
        material,
        notes,
        air,
        fill_kind,
        vals,
        colors,
        modes,
        kinds,
        mats,
        can_del,
    } = e;
    let is_layer = id.is_some();
    let id = StoredValue::new(id);
    let color = RwSignal::new(color);
    let mode = RwSignal::new(mode);
    let bad_name = RwSignal::new(false);
    let bad_speed = RwSignal::new(false);
    let svg = RwSignal::new(String::new());
    let label = RwSignal::new(String::new());
    let dpi = RwSignal::new(String::new());
    let nums = move || {
        let m: serde_json::Map<String, serde_json::Value> = NUMS
            .iter()
            .map(|k| (k.to_string(), serde_json::Value::String(value(&format!("lp-{k}")))))
            .collect();
        serde_json::Value::Object(m)
    };
    let checked = |id: &str| {
        el(id)
            .and_then(|e| js_sys::Reflect::get(&e, &"checked".into()).ok())
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    };
    let preview = move |nums: serde_json::Value, air: bool, kind: String| {
        let arg = serde_json::json!({ "color": color.get_untracked(), "mode": mode.get_untracked(), "air": air, "fillKind": kind, "vals": nums }).to_string();
        let r = call("preview", &[s(&arg)]).as_string().unwrap_or_default();
        let v: serde_json::Value = serde_json::from_str(&r).unwrap_or_default();
        svg.set(v["svg"].as_str().unwrap_or("").to_string());
        label.set(v["label"].as_str().unwrap_or("").to_string());
        dpi.set(v["dpi"].as_str().unwrap_or("").to_string());
    };
    let refresh = move || preview(nums(), checked("lp-air"), value("lp-fillkind"));
    let ok = move || {
        let name = value("lp-name").trim().to_string();
        if name.is_empty() {
            focus("lp-name");
            bad_name.set(true);
            return;
        }
        let sp = dlg::num(&value("lp-speed"), f64::NAN, f64::NEG_INFINITY, f64::INFINITY);
        if !(sp > 0.0) {
            focus("lp-speed");
            bad_speed.set(true);
            return;
        }
        let data = serde_json::json!({
            "id": id.get_value(), "name": name, "color": color.get_untracked(), "mode": mode.get_untracked(),
            "air": checked("lp-air"), "fillKind": value("lp-fillkind"),
            "material": value("lp-material"), "notes": value("lp-notes"), "vals": nums(),
        });
        call("ok", &[s(&data.to_string())]);
    };
    // erstes Bild aus den Startwerten (die Felder gibt es erst nach dem Zeichnen)
    preview(
        serde_json::Value::Object(
            NUMS.iter()
                .map(|k| (k.to_string(), serde_json::Value::String(vals.get(*k).cloned().unwrap_or_default())))
                .collect(),
        ),
        air,
        fill_kind.clone(),
    );
    let vals = StoredValue::new(vals);
    // Zeilen je Art zeigen (wie refresh im Reiter): Füllen, Linie, beides
    let disp = move |f: fn(&str) -> bool| move || if mode.with(|m| f(m)) { "" } else { "none" };
    let num = move |key: &str, fid: &'static str, step: &'static str, unit: &'static str, cls: &'static str, tip: &str, min: &'static str| {
        let tip = (!tip.is_empty()).then(|| t(tip));
        let v = vals.with_value(|m| m.get(fid).cloned().unwrap_or_default());
        let invalid = move || fid == "speed" && bad_speed.get();
        let shown = move || match cls {
            "llp-line" => disp(|m| m != "fill")(),
            "llp-both" => disp(|m| m == "fill+line")(),
            _ => "",
        };
        let on_input = move |_| {
            // Leistung: Schieber mitziehen
            if fid == "power" {
                set_prop("lp-power-range", "value", &s(&value("lp-power")));
            }
            refresh();
        };
        view! {
            <label class=format!("te-row {cls}") data-tip=tip style:display=shown><span>{t(key)}</span>
                <span class="dlg-num"><input id=format!("lp-{fid}") type="number" value=v min=min step=step class:dlg-invalid=invalid on:input=on_input/><em>{unit}</em></span></label>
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
    let mode_btns = modes
        .into_iter()
        .map(|b| {
            let m2 = b.m.clone();
            let m3 = b.m.clone();
            view! {
                <button type="button" class="te-type llp-mode" class:active=move || mode.with(|x| *x == m2) data-mode=b.m.clone() data-tip=b.tip
                    inner_html=b.html on:click=move |_| { mode.set(m3.clone()); refresh(); }></button>
            }
        })
        .collect_view();
    let kind_opts = kinds
        .into_iter()
        .map(|k| {
            let on = k.k == fill_kind;
            view! { <option value=k.k selected=on>{k.label}</option> }
        })
        .collect_view();
    let power = vals.with_value(|m| m.get("power").cloned().unwrap_or_default());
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
    if !is_layer {
        set_timeout(|| focus("lp-name"), std::time::Duration::ZERO);
    }
    view! {
        <div class="te" on:keydown=keydown>
            <label class="te-row te-name"><span>{t("laser.name")}</span>
                <input id="lp-name" type="text" value=name placeholder=t("llib.namePh") class:dlg-invalid=move || bad_name.get() on:input=move |_| refresh()/></label>
            <div class="te-main">
                <div class="te-preview">
                    <div id="lp-preview" inner_html=move || svg.get()></div>
                    <div class="te-end-label" id="lp-prevlabel">{move || label.get()}</div>
                </div>
                <div class="te-fields">
                    <fieldset><legend>{t("llib.layer")}</legend>
                        <div class="te-row"><span>{t("laser.color")}</span>
                            <span class="ll-colors llp-colors">{swatches}</span></div>
                        <div class="llp-modes">{mode_btns}</div>
                    </fieldset>
                    <fieldset><legend>{t("llib.laser")}</legend>
                        <div class="te-calc-res llp-both" style:display=disp(|m| m == "fill+line")>{t("llib.bothHint")}</div>
                        {num("laser.power", "power", "1", "%", "", "llib.powerTip", "0")}
                        <input id="lp-power-range" class="llp-range" type="range" min="0" max="100" step="1" value=power
                            on:input=move |_| { set_prop("lp-power", "value", &s(&value("lp-power-range"))); refresh(); }/>
                        {num("laser.speed", "speed", "100", "mm/min", "", "", "0")}
                        {num("laser.passes", "passes", "1", "×", "", "llib.passesTip", "1")}
                        <label class="te-row"><span>{t("laser.air")}</span><input id="lp-air" type="checkbox" checked=air style="width:auto;" on:input=move |_| refresh()/></label>
                        {num("laser.leadIn", "leadin", "0.5", "mm", "llp-line", "laser.leadInTip", "0")}
                        {num("laser.overcut", "overcut", "0.5", "mm", "llp-line", "laser.overcutTip", "0")}
                        {num("laser.zStep", "zstep", "0.1", "mm", "llp-line", "laser.zStepTip", "0")}
                    </fieldset>
                    <fieldset class="llp-fill" style:display=disp(|m| m != "line")><legend>{t("llib.fill")}</legend>
                        {num("laser.fillPower", "fill-power", "1", "%", "llp-both", "llib.fillPowerTip", "0")}
                        {num("laser.fillSpeed", "fill-speed", "100", "mm/min", "llp-both", "", "0")}
                        {num("laser.interval", "interval", "0.01", "mm", "", "llib.intervalTip", "0")}
                        <div class="te-calc-res" id="lp-dpi">{move || dpi.get()}</div>
                        {num("laser.angle", "angle", "15", "°", "", "", "-180")}
                        <label class="te-row" data-tip=t("laser.fillKindTip")><span>{t("laser.fillKind")}</span>
                            <select id="lp-fillkind">{kind_opts}</select></label>
                    </fieldset>
                    <fieldset><legend>{t("llib.material")}</legend>
                        <label class="te-row"><span>{t("llib.matName")}</span>
                            <input id="lp-material" type="text" list="lp-matlist" value=material placeholder=t("llib.matPh") style="width:180px;" on:input=move |_| refresh()/></label>
                        <datalist id="lp-matlist">{mats}</datalist>
                        {num("llib.thickness", "thick", "0.5", "mm", "", "llib.thicknessTip", "0")}
                    </fieldset>
                    <label class="te-row te-notes"><span>{t("tl.notes")}</span>
                        <textarea id="lp-notes" rows="2" placeholder=t("llib.notesPh") on:input=move |_| refresh()>{notes}</textarea></label>
                </div>
            </div>
            <div class="dlg-hint">{t("laser.dlgHint")}</div>
            <div class="dlg-buttons">
                {(is_layer && can_del).then(|| view! { <button id="lp-del" class="btn-secondary dlg-danger" data-tip=t("llib.deleteTip")
                    on:click=move |_| { call("del", &[s(&id.get_value().unwrap_or_default())]); }>"🗑"</button> })}
                {(!is_layer).then(|| view! { <button id="lp-cancel" class="btn-secondary" style="flex:1;" on:click=move |_| { call("cancel", &[]); }>{t("dlg.cancel")}</button> })}
                <button id="lp-ok" class="btn-primary" style="flex:2;" on:click=move |_| ok()>{format!("✔ {}", t(if is_layer { "tool.save" } else { "tool.create" }))}</button>
            </div>
        </div>
    }
}
