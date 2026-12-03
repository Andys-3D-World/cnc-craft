//! DREHEN ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/latheDialog.ts` (Kennungen, Klassen): Rohteil,
//! Spindel, Maschine, Aufmaße, Vorschau 2D/3D mit Regler und Abspielen, Bearbeitungen und Werkzeuge. Rechnen, die Bilder,
//! Laden und Speichern macht das Fenster (host) – Rust zeichnet das Formular und die Listen, meldet Eingaben und zeigt, was
//! zurückkommt. Werkzeugnamen nur als Text. „Als Auftrag laden“ lädt nur – gestartet wird hier nichts.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone)]
struct CellD {
    label: String,
    val: String,
    step: String,
    w: u32,
}
#[derive(Deserialize, Clone)]
struct ToolOpt {
    id: String,
    label: String,
    sel: bool,
}
#[derive(Deserialize, Clone)]
struct OpRow {
    on: bool,
    label: String,
    tools: Vec<ToolOpt>,
    cells: Vec<CellD>,
    info: String,
    del: bool,
}
#[derive(Deserialize, Clone)]
struct ToolRow {
    num: CellD,
    name: String,
    #[serde(rename = "type")]
    kind: String,
    hand: Option<String>,
    cells: Vec<CellD>,
    del: bool,
}
#[derive(Deserialize)]
struct Init {
    vals: HashMap<String, String>,
    sels: HashMap<String, String>,
    #[serde(rename = "tailOn")]
    tail_on: bool,
    materials: Vec<String>,
}
#[derive(Deserialize, Default)]
struct Tell {
    msg: Option<(String, String)>,
    btns: Option<bool>,
    pos: Option<(Option<String>, String)>,
    tail: Option<bool>,
    invalid: Option<(String, bool)>,
    val: Option<(String, String)>,
    state: Option<String>,
    play: Option<String>,
    view: Option<bool>,
    ops: Option<Vec<OpRow>>,
    tools: Option<Vec<ToolRow>>,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}
fn n(i: usize) -> JsValue {
    JsValue::from_f64(i as f64)
}
fn by_id(id: &str) -> Option<web_sys::Element> {
    document().get_element_by_id(id)
}

/// Fenster schließen (das Fenster ruft es aus seinem remove())
#[wasm_bindgen]
pub fn close_lathe() {
    dlg::close();
}

/// Fenster öffnen. init: {vals, sels, tailOn, materials}. host: bind(cb), field(k, v), fieldDone(k), watt(v), tailOn(on), pick(id, v),
/// pos(v), play(), load(), save(), close(), view(on3d), cut(on), addTool(k), addGroove(), opOn(i, on), opTool(i, v), opCell(i, c, v),
/// opDel(i), toolCell(i, c, v), toolName(i, v), toolHand(i, v), toolDel(i)
#[wasm_bindgen]
pub fn open_lathe(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| {
        host.try_with_value(|h| {
            if let Some(f) = js_fn(h, name) {
                let _ = f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>());
            }
        });
    };
    let msg = RwSignal::new((String::new(), String::new()));
    let ok = RwSignal::new(true);
    let tail = RwSignal::new(true);
    let state = RwSignal::new(String::new());
    let play = RwSignal::new("▶".to_string());
    let on3d = RwSignal::new(None::<bool>);
    let ops = RwSignal::new((0u32, Vec::<OpRow>::new()));
    let tools = RwSignal::new((0u32, Vec::<ToolRow>::new()));

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        if let Some(x) = m.msg {
            let _ = msg.try_set(x);
        }
        if let Some(x) = m.btns {
            let _ = ok.try_set(x);
        }
        if let Some((max, v)) = m.pos {
            // erst das Ende, dann den Stand – sonst schneidet der Regler den Stand am alten Ende ab
            if let Some(e) = by_id("lt-pos") {
                if let Some(x) = max {
                    let _ = e.set_attribute("max", &x);
                }
                let _ = js_sys::Reflect::set(&e, &"value".into(), &s(&v));
            }
        }
        if let Some(x) = m.tail {
            let _ = tail.try_set(x);
        }
        if let Some((k, on)) = m.invalid {
            // wie classList.toggle("dlg-invalid", on) im Fenster
            if let Some(e) = by_id(&format!("lt-{k}")) {
                if let Ok(cl) = js_sys::Reflect::get(&e, &"classList".into()) {
                    if let Some(f) = js_fn(&cl, "toggle") {
                        let _ = f.call2(&cl, &s("dlg-invalid"), &JsValue::from_bool(on));
                    }
                }
            }
        }
        if let Some((k, v)) = m.val {
            if let Some(e) = by_id(&format!("lt-{k}")) {
                let _ = js_sys::Reflect::set(&e, &"value".into(), &s(&v));
            }
        }
        if let Some(x) = m.state {
            let _ = state.try_set(x);
        }
        if let Some(x) = m.play {
            let _ = play.try_set(x);
        }
        if let Some(x) = m.view {
            let _ = on3d.try_set(Some(x));
        }
        if let Some(x) = m.ops {
            let _ = ops.try_update(|(g, v)| {
                *g += 1;
                *v = x;
            });
        }
        if let Some(x) = m.tools {
            let _ = tools.try_update(|(g, v)| {
                *g += 1;
                *v = x;
            });
        }
    });
    call("bind", &[cb.into_js_value()]);

    let vals = init.vals;
    let sels = init.sels;
    // Zahlenfeld im Formular; field = mit Grenzen (rot bei falschen Werten, beim Verlassen zurück auf den gültigen Wert)
    let num = move |id: &'static str, label: &str, unit: &'static str, step: &'static str, tip: &str| {
        let tip = (!tip.is_empty()).then(|| t(tip));
        let val = vals.get(id).cloned().unwrap_or_default();
        let watt = id == "watt";
        view! {
            <div class="dlg-row" data-tip=tip><span>{t(label)}</span><span class="dlg-num"><input id=format!("lt-{id}") type="number" step=step class="prop-input" value=val
                on:input=move |ev| { let v = event_target_value(&ev); if watt { call("watt", &[s(&v)]); } else { call("field", &[s(id), s(&v)]); } }
                on:change=move |_| { if !watt { call("fieldDone", &[s(id)]); } }/><em>{unit}</em></span></div>
        }
    };
    let sel = move |id: &'static str, label: &str, opts: Vec<(String, String)>, tip: &str| {
        let tip = (!tip.is_empty()).then(|| t(tip));
        let cur = sels.get(id).cloned().unwrap_or_default();
        let opts = opts
            .into_iter()
            .map(|(v, l)| view! { <option value=v.clone() selected=v == cur>{l}</option> })
            .collect_view();
        view! {
            <div class="dlg-row" data-tip=tip><span>{t(label)}</span><select id=format!("lt-{id}") class="prop-input" style="width:150px;"
                on:change=move |ev| { call("pick", &[s(id), s(&event_target_value(&ev))]); }>{opts}</select></div>
        }
    };
    let o = move |pairs: &[(&str, &str)]| pairs.iter().map(|(v, k)| (v.to_string(), t(k))).collect::<Vec<_>>();
    let mats = init.materials.iter().map(|m| (m.clone(), t(&format!("lathe.mat.{m}")))).collect::<Vec<_>>();
    let form = view! {
        <div class="c3d-sec">{t("lathe.stock")}</div>
        {num("stockD", "lathe.stockD", "mm", "0.1", "")}{num("stickOut", "lathe.stickOut", "mm", "1", "lathe.stickOutTip")}
        {num("faceAllow", "lathe.faceAllow", "mm", "0.1", "lathe.faceAllowTip")}{num("margin", "lathe.margin", "mm", "0.5", "lathe.marginTip")}
        {sel("axis", "lathe.axis", o(&[("bottom", "lathe.axis.bottom"), ("middle", "lathe.axis.middle"), ("zero", "lathe.axis.zero")]), "lathe.axisTip")}
        <label class="dlg-row" style="cursor:pointer;"><span>{t("lathe.tail")}</span><input type="checkbox" id="lt-tailOn" checked=init.tail_on
            on:change=move |ev| { call("tailOn", &[JsValue::from_bool(event_target_checked(&ev))]); }/></label>
        <div id="lt-tailbox" style:display=move || if tail.get() { "" } else { "none" }>
            {num("tailD", "lathe.tailD", "mm", "0.1", "")}{num("tailZ", "lathe.tailZ", "mm", "0.5", "lathe.tailZTip")}</div>
        <div class="c3d-sec">{t("lathe.spindle")}</div>
        {sel("material", "lathe.material", mats, "")}
        {num("vc", "lathe.vc", "m/min", "5", "lathe.vcTip")}{num("maxRpm", "lathe.maxRpm", "1/min", "50", "lathe.maxRpmTip")}{num("watt", "lathe.watt", "W", "50", "lathe.wattTip")}
        {sel("spindle", "lathe.spindleMode", o(&[("auto", "lathe.spindle.auto"), ("m8", "lathe.spindle.m8"), ("hand", "lathe.spindle.hand")]), "lathe.spindleTip")}
        {sel("dir", "lathe.dir", o(&[("M3", "lathe.dir.M3"), ("M4", "lathe.dir.M4")]), "lathe.dirTip")}
        <div class="c3d-sec">{t("lathe.machine")}</div>
        {sel("xMode", "lathe.xMode", o(&[("radius", "lathe.x.radius"), ("dia", "lathe.x.dia"), ("g8", "lathe.x.g8"), ("g7", "lathe.x.g7")]), "lathe.xModeTip")}
        {sel("post", "lathe.post", o(&[("front", "lathe.post.front"), ("rear", "lathe.post.rear")]), "lathe.postTip")}
        {sel("xSign", "lathe.xSign", o(&[("1", "lathe.xSign.out"), ("-1", "lathe.xSign.in")]), "lathe.xSignTip")}
        {num("safeX", "lathe.safeX", "mm", "0.1", "")}{num("safeZ", "lathe.safeZ", "mm", "0.1", "")}{num("clear", "lathe.clear", "mm", "0.1", "")}
        <div class="c3d-sec">{t("lathe.allow")}</div>
        {num("allowX", "lathe.allowX", "mm", "0.05", "")}{num("allowZ", "lathe.allowZ", "mm", "0.05", "")}
    };

    // Zahlenfeld in einer Zeile der Listen (wie cell() im Fenster)
    let cell = move |c: CellD, on: Box<dyn Fn(String)>| {
        view! {
            <label style="display: flex; gap: 4px; align-items: center; font-size: 0.74rem; color: var(--text-muted);">{c.label}
                <input type="number" step=c.step class="prop-input" style=format!("width: {}px;", c.w) prop:value=c.val
                    on:input=move |ev| on(event_target_value(&ev))/></label>
        }
    };
    let del = move |name: &'static str, i: usize| {
        view! { <button type="button" class="btn-secondary btn-compact" aria-label=t("lathe.remove") on:click=move |_| { call(name, &[n(i)]); }>"✕"</button> }
    };
    let op_row = move |i: usize, o: OpRow| {
        let cells = o
            .cells
            .into_iter()
            .enumerate()
            .map(|(ci, c)| cell(c, Box::new(move |v: String| call("opCell", &[n(i), n(ci), s(&v)]))))
            .collect_view();
        let opts = o
            .tools
            .into_iter()
            .map(|x| view! { <option value=x.id prop:selected=x.sel>{x.label}</option> })
            .collect_view();
        view! {
            <div style="display: flex; gap: 8px; align-items: center; flex-wrap: wrap;">
                <label style="display: flex; gap: 6px; align-items: center; width: 150px; cursor: pointer;"><input type="checkbox" prop:checked=o.on
                    on:change=move |ev| { call("opOn", &[n(i), JsValue::from_bool(event_target_checked(&ev))]); }/>{o.label}</label>
                <select class="prop-input" style="width: 170px;" aria-label=t("lathe.tools") on:change=move |ev| { call("opTool", &[n(i), s(&event_target_value(&ev))]); }>{opts}</select>
                {cells}
                <small style="color: var(--text-muted);">{o.info}</small>
                {o.del.then(|| del("opDel", i))}
            </div>
        }
    };
    let tool_row = move |i: usize, x: ToolRow| {
        let num = cell(x.num, Box::new(move |v: String| call("toolCell", &[n(i), n(0), s(&v)])));
        let cells = x
            .cells
            .into_iter()
            .enumerate()
            .map(|(ci, c)| cell(c, Box::new(move |v: String| call("toolCell", &[n(i), n(ci + 1), s(&v)]))))
            .collect_view();
        let hand = x.hand.map(|h| {
            let opts = ["R", "L", "N"].iter().map(|k| view! { <option value=*k prop:selected=*k == h>{t(&format!("lathe.hand.{k}"))}</option> }).collect_view();
            view! { <select class="prop-input" style="width: 96px;" aria-label=t("lathe.hand") on:change=move |ev| { call("toolHand", &[n(i), s(&event_target_value(&ev))]); }>{opts}</select> }
        });
        view! {
            <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap;border-top:1px solid var(--border-color);padding-top:4px;">
                {num}
                <input type="text" class="prop-input" style="width: 130px;" prop:value=x.name maxlength="60" aria-label=t("lathe.toolName")
                    on:input=move |ev| { call("toolName", &[n(i), s(&event_target_value(&ev))]); }/>
                <small style="width: 62px;">{x.kind}</small>
                {hand}
                {cells}
                {x.del.then(|| del("toolDel", i))}
            </div>
        }
    };
    let add_tools = ["turn", "groove", "drill"]
        .iter()
        .map(|k| view! { <button class="btn-secondary btn-compact lt-addtool" data-k=*k on:click=move |_| { call("addTool", &[s(k)]); }>{format!("＋ {}", t(&format!("lathe.type.{k}")))}</button> })
        .collect_view();
    let disp = move |when3d: bool, show: &'static str| move || on3d.get().map(|v| if v == when3d { show } else { "none" });

    dlg::open(move || {
        let op_list = move || ops.with(|(g, v)| v.iter().cloned().enumerate().map(|(i, x)| (*g, i, x)).collect::<Vec<_>>());
        let tool_list = move || tools.with(|(g, v)| v.iter().cloned().enumerate().map(|(i, x)| (*g, i, x)).collect::<Vec<_>>());
        view! {
            <div id="lathe-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }>
                <div class="dlg-box" role="dialog" data-unit-scope="none" style="width:min(1180px, calc(100vw - 32px));max-height:calc(100vh - 24px);overflow:auto;">
                    <h3>{format!("🔩 {}", t("lathe.title"))}</h3>
                    <div class="dlg-hint">{t("lathe.intro")}</div>
                    <div class="c3d-grid" style="grid-template-columns:340px 1fr;">
                        <div class="c3d-form">{form}</div>
                        <div style="min-width:0;">
                            <div style="display:flex;gap:6px;align-items:center;margin-bottom:6px;font-size:0.78rem;">
                                <span class="sim-seg">
                                    <button type="button" class="sim-btn" id="lt-2d" class:active=move || on3d.get() == Some(false) on:click=move |_| { call("view", &[JsValue::FALSE]); }>"2D"</button>
                                    <button type="button" class="sim-btn" id="lt-3d" class:active=move || on3d.get() == Some(true) on:click=move |_| { call("view", &[JsValue::TRUE]); }>"3D"</button>
                                </span>
                                <label style="display:flex;gap:5px;align-items:center;cursor:pointer;" id="lt-cutrow" style:display=disp(true, "flex")>
                                    <input type="checkbox" id="lt-cut" style="width:auto;" on:change=move |ev| { call("cut", &[JsValue::from_bool(event_target_checked(&ev))]); }/>
                                    {format!(" {}", t("sim.latheCut"))}</label>
                            </div>
                            <canvas id="lt-cv" width="1100" height="430" style="width:100%;border-radius:6px;display:block;background:#16161c;" style:display=disp(false, "block")></canvas>
                            <canvas id="lt-gl" style="width:100%;aspect-ratio:1100/430;border-radius:6px;display:none;cursor:grab;" style:display=disp(true, "block")></canvas>
                            <div style="display:flex;gap:8px;align-items:center;margin-top:6px;">
                                <button id="lt-play" class="btn-secondary btn-compact" aria-label=t("lathe.play") prop:textContent=move || play.get() on:click=move |_| { call("play", &[]); }></button>
                                <input id="lt-pos" type="range" min="0" max="1" step="1" style="flex:1;min-width:0;" on:input=move |ev| { call("pos", &[s(&event_target_value(&ev))]); }/>
                                <small id="lt-state" style="width:210px;text-align:right;color:var(--text-muted);" prop:textContent=move || state.get()></small>
                            </div>
                            <div class="dlg-hint" id="lt-msg" style="white-space:pre-line;" style:color=move || msg.with(|m| m.1.clone()) prop:textContent=move || msg.with(|m| m.0.clone())></div>
                            <div class="c3d-sec">{t("lathe.ops")}</div>
                            <div id="lt-ops" style="display:flex;flex-direction:column;gap:4px;">
                                <For each=op_list key=|(g, i, _)| (*g, *i) children=move |(_, i, x)| op_row(i, x)/>
                            </div>
                            <button id="lt-addgroove" class="btn-secondary btn-compact" style="margin-top:4px;" on:click=move |_| { call("addGroove", &[]); }>{format!("＋ {}", t("lathe.op.groove"))}</button>
                            <details style="margin-top:8px;"><summary class="c3d-sec" style="cursor:pointer;">{t("lathe.tools")}</summary>
                                <div class="dlg-hint">{t("lathe.toolsHint")}</div>
                                <div id="lt-tools" style="display:flex;flex-direction:column;gap:4px;">
                                    <For each=tool_list key=|(g, i, _)| (*g, *i) children=move |(_, i, x)| tool_row(i, x)/>
                                </div>
                                <div style="display:flex;gap:6px;margin-top:4px;">{add_tools}</div>
                            </details>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="lt-close" class="btn-secondary" on:click=move |_| { call("close", &[]); }>{t("dlg.close")}</button>
                        <button id="lt-save" class="btn-secondary" style="margin-left:auto;" prop:disabled=move || !ok.get() on:click=move |_| { call("save", &[]); }>{format!("💾 {}", t("c3d.save"))}</button>
                        <button id="lt-load" class="btn-primary" prop:disabled=move || !ok.get() on:click=move |_| { call("load", &[]); }>{t("c3d.load")}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    Ok(())
}
