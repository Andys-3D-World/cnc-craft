//! KLEINE FENSTER DES BEARBEITEN-MENÜS ALS RUST-FENSTER – vorher in src/editor/commands.ts (gleiche Kennungen, Klassen,
//! Abläufe): Versatz, Verschachteln, Kacheln, Muster füllen, Ecken abrunden, Duplizieren.
//! Rust baut das Fenster, liest und merkt die Werte; was danach mit der Zeichnung geschieht (Rust-Rechnung, Formen
//! einfügen, Betten), bleibt wie vorher im Fenster-Teil und wird über host.run gerufen.
use crate::dlg;
use crate::fixw::{get, num, obj, saved, storage, store, Host};
use js_sys::{Function, Object, Reflect};
use leptos::prelude::*;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlButtonElement, HtmlElement, HtmlInputElement, HtmlSelectElement, KeyboardEvent, MouseEvent};

const OVERLAY_CSS: &str =
    "position:fixed;inset:0;z-index:5000;background:rgba(0,0,0,0.6);display:flex;align-items:center;justify-content:center;";
const BOX: &str = "background:var(--bg-panel);border:1px solid var(--border-color);border-radius:12px;padding:18px;width:WIDTHpx;color:var(--text-main);display:flex;flex-direction:column;gap:10px;font-family:var(--font-ui);";
const ROW: &str = "display:flex;justify-content:space-between;align-items:center;gap:10px;font-size:0.85rem;";
const CHECK: &str = "display:flex;gap:6px;align-items:center;font-size:0.85rem;";

/// `String(v)`
fn jstr(v: &JsValue) -> String {
    Reflect::get(&js_sys::global(), &"String".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call1(&JsValue::NULL, v).ok())
        .and_then(|s| s.as_string())
        .unwrap_or_default()
}
fn el<E: JsCast>(id: &str) -> Option<E> {
    web_sys::window()?.document()?.get_element_by_id(id)?.dyn_into::<E>().ok()
}
fn input(id: &str) -> Option<HtmlInputElement> {
    el(id)
}
fn val(id: &str) -> String {
    input(id).map(|i| i.value()).unwrap_or_default()
}
fn checked(id: &str) -> bool {
    input(id).map(|i| i.checked()).unwrap_or(false)
}
fn sel_val(id: &str) -> String {
    el::<HtmlSelectElement>(id).map(|s| s.value()).unwrap_or_default()
}
/// `parseFloat(v) || d`
fn pf_or(v: &str, d: f64) -> f64 {
    let x = js_sys::parse_float(v);
    if x == 0.0 || x.is_nan() {
        d
    } else {
        x
    }
}
/// `Math.max(0, parseFloat(v) || 0)`
fn num0(id: &str) -> f64 {
    0f64.max(pf_or(&val(id), 0.0))
}
/// `{ ...defaults, ...JSON.parse(localStorage.getItem(key) || "{}") }` (Fehler → Vorgabe)
fn merged(defaults: JsValue, key: &str) -> JsValue {
    let o = Object::assign(&Object::new(), defaults.unchecked_ref());
    if let Some(v) = saved(key) {
        Object::assign(&o, v.unchecked_ref());
    }
    o.into()
}
/// Feld später markieren (wie setTimeout(() => x.select(), 0))
fn select_later(id: &'static str) {
    let cb = Closure::once_into_js(move || {
        if let Some(i) = input(id) {
            i.select();
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 0);
    }
}
fn click(id: &str) {
    if let Some(b) = el::<HtmlElement>(id) {
        b.click();
    }
}
/// Tasten im Fenster: nichts an den Editor weitergeben, Escape schließt, Enter = OK
fn keys(e: KeyboardEvent, ok: &str) {
    e.stop_propagation();
    if e.key() == "Escape" {
        dlg::close();
    }
    if e.key() == "Enter" {
        click(ok);
    }
}
fn bg(e: MouseEvent) {
    if e.target() == e.current_target() {
        dlg::close();
    }
}
/// Fenster mit eigenem style.cssText (wie vorher ov.style.cssText = …)
fn overlay_css(id: &str) {
    if let Some(o) = el::<HtmlElement>(id) {
        o.style().set_css_text(OVERLAY_CSS);
    }
}
fn boxs(w: u32) -> String {
    BOX.replace("WIDTH", &w.to_string())
}

// ---------------------------------------------------------------- Versatz

/// host: { t, hasClosed, hasOpen, run(dist, dir, del, side) }
#[wasm_bindgen]
pub fn offset_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let (closed, open) = (get(&h.0, "hasClosed").is_truthy(), get(&h.0, "hasOpen").is_truthy());
    let hv = StoredValue::new_local(h.clone());
    let disp = |on: bool| {
        format!(
            "display:{};justify-content:space-between;align-items:center;font-size:0.85rem;",
            if on { "flex" } else { "none" }
        )
    };
    dlg::open(move || {
        let t = |k: &str| h.t(k);
        view! {
            <div id="offset-dialog-overlay" on:keydown=|e| keys(e, "off-ok") on:mousedown=bg>
                <div style=boxs(340)>
                    <h3 style="margin:0;font-size:1rem;">{format!("⧉ {}", t("offset.title"))}</h3>
                    <label style="display:flex;justify-content:space-between;align-items:center;font-size:0.85rem;">{t("offset.distance")}
                        <input id="off-dist" type="number" value="2" min="0.01" step="0.5" style="width:90px;"/></label>
                    <label style=disp(closed)>{t("offset.direction")}
                        <select id="off-dir" style="width:120px;">
                            <option value="out">{t("offset.out")}</option>
                            <option value="in">{t("offset.in")}</option>
                            <option value="both">{t("offset.both")}</option>
                        </select></label>
                    <label style=disp(open)>{t("offset.openLines")}
                        <select id="off-side" style="width:140px;">
                            <option value="pick">{t("offset.sidePick")}</option>
                            <option value="both">{t("offset.sideBoth")}</option>
                        </select></label>
                    <label style=CHECK><input id="off-del" type="checkbox"/>{format!(" {}", t("offset.deleteOriginal"))}</label>
                    <div style="display:flex;gap:8px;">
                        <button id="off-cancel" class="btn-secondary" style="flex:1;" on:click=|_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="off-ok" class="btn-primary" style="flex:2;" on:click=move |_| {
                            let dist = pf_or(&val("off-dist"), 0.0);
                            let (dir, del, side) = (sel_val("off-dir"), checked("off-del"), sel_val("off-side"));
                            dlg::close();
                            if dist <= 0.0 { return; }
                            hv.with_value(|h| h.call("run", &[dist.into(), dir.into(), del.into(), side.into()]));
                        }>{format!("✔ {}", t("offset.create"))}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    overlay_css("offset-dialog-overlay");
    select_later("off-dist");
    Ok(())
}

// ---------------------------------------------------------------- Verschachteln

const NEST_DIRS: [&str; 4] = ["left", "up", "down", "right"];
fn nest_arrow(d: &str) -> &'static str {
    match d {
        "left" => "←",
        "up" => "↑",
        "down" => "↓",
        _ => "→",
    }
}
/// Richtung, die von diesem Startpunkt aus in die Wand zeigen würde, ist nicht erlaubt (wie nestDirAllowed in nest.ts)
fn dir_allowed(a: &str, d: &str) -> bool {
    let c: Vec<char> = a.chars().collect();
    let (a0, a1) = (c.first().copied(), c.get(1).copied());
    !((a1 == Some('l') && d == "left")
        || (a1 == Some('r') && d == "right")
        || (a0 == Some('t') && d == "up")
        || (a0 == Some('b') && d == "down"))
}

struct NestPick {
    anchor: std::cell::RefCell<String>,
    dir: std::cell::RefCell<String>,
}
/// Startpunkt + Richtung: gewählter Knopf leuchtet, Pfeile in die Wand sind gesperrt
fn nest_paint(p: &NestPick) {
    let anchor = p.anchor.borrow().clone();
    if !dir_allowed(&anchor, &p.dir.borrow()) {
        if let Some(d) = NEST_DIRS
            .iter()
            .find(|d| dir_allowed(&anchor, d) && (**d == "right" || **d == "left"))
        {
            *p.dir.borrow_mut() = d.to_string();
        }
    }
    let dir = p.dir.borrow().clone();
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(list) = doc.query_selector_all("#nest-dialog-overlay .nest-pick") else {
        return;
    };
    for i in 0..list.length() {
        let Some(b) = list.item(i).and_then(|n| n.dyn_into::<HtmlButtonElement>().ok()) else {
            continue;
        };
        let ds = b.dataset();
        let (a, d) = (ds.get("anchor").filter(|s| !s.is_empty()), ds.get("dir").filter(|s| !s.is_empty()));
        let on = match &a {
            Some(a) => *a == anchor,
            None => d.as_deref() == Some(dir.as_str()),
        };
        b.set_disabled(d.as_deref().is_some_and(|d| !dir_allowed(&anchor, d)));
        let css = format!(
            "width:28px;height:28px;padding:0;border-radius:5px;cursor:pointer;font-size:{};border:1px solid {};background:{};color:{};opacity:{};",
            if a.is_some() { "0.6rem" } else { "0.95rem" },
            if on { "var(--accent-color)" } else { "var(--border-color)" },
            if on { "var(--accent-color)" } else { "transparent" },
            if on { "#fff" } else { "var(--text-muted)" },
            if b.disabled() { "0.25" } else { "1" }
        );
        HtmlElement::style(&b).set_css_text(&css);
    }
}

/// host: { t, o (gespeicherte Werte), n (Anzahl ausgewählt), container (bool), anchors, run(opts, overflow, inside) }
#[wasm_bindgen]
pub fn nest_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let o = get(&h.0, "o");
    let n = num(&h.0, "n");
    let container = get(&h.0, "container").is_truthy();
    let anchors: Vec<String> = crate::fixw::arr(&get(&h.0, "anchors"))
        .iter()
        .filter_map(|v| v.as_string())
        .collect();
    // overflowPref(): JSON.parse(…).overflow === true
    let overflow = saved("cnc_craft_nest")
        .map(|s| get(&s, "overflow") == JsValue::TRUE)
        .unwrap_or(false);
    let pick = Rc::new(NestPick {
        anchor: std::cell::RefCell::new(jstr(&get(&o, "anchor"))),
        dir: std::cell::RefCell::new(jstr(&get(&o, "dir"))),
    });
    let pv = StoredValue::new_local(pick.clone());
    let hv = StoredValue::new_local(h.clone());
    let o2 = o.clone();
    dlg::open(move || {
        let t = |k: &str| h.t(k);
        let anchor_btns = anchors
            .iter()
            .map(|a| {
                let a2 = a.clone();
                let tt = t(&format!("nest.a.{a}"));
                view! {
                    <button type="button" class="nest-pick" data-anchor=a.clone() title=tt.clone() aria-label=tt
                        on:click=move |_| pv.with_value(|p| { *p.anchor.borrow_mut() = a2.clone(); nest_paint(p); })>"●"</button>
                }
            })
            .collect_view();
        let h2 = h.clone();
        let dir_btn = move |d: &'static str| {
            let tt = h2.t(&format!("nest.d.{d}"));
            view! {
                <button type="button" class="nest-pick" data-dir=d title=tt.clone() aria-label=tt
                    on:click=move |_| pv.with_value(|p| { *p.dir.borrow_mut() = d.to_string(); nest_paint(p); })>{nest_arrow(d)}</button>
            }
        };
        let scope = if n != 0.0 && !n.is_nan() {
            h.tv("nest.scopeSel", &[("n", n.into())])
        } else {
            t("nest.scopeAll")
        };
        view! {
            <div id="nest-dialog-overlay" on:keydown=|e| keys(e, "nest-ok") on:mousedown=bg>
                <div style=boxs(360)>
                    <h3 style="margin:0;font-size:1rem;">{format!("▦ {}", t("nest.title"))}</h3>
                    <div style="font-size:0.8rem;color:var(--text-muted);">{scope}</div>
                    <label style=ROW>{t("nest.gap")}
                        <input id="nest-gap" type="number" value=jstr(&get(&o2, "gapMm")) min="0" step="0.5" style="width:90px;" disabled=get(&o2, "share").is_truthy()/></label>
                    <label style=ROW>{t("nest.margin")}
                        <input id="nest-margin" type="number" value=jstr(&get(&o2, "marginMm")) min="0" step="0.5" style="width:90px;"/></label>
                    <label style=ROW>{t("nest.rotate")}
                        <select id="nest-rot" style="width:150px;">
                            <option value="none">{t("nest.rotNone")}</option>
                            <option value="90">"90°"</option>
                            <option value="45">"45°"</option>
                            <option value="auto">{t("nest.rotAuto")}</option>
                        </select></label>
                    <label style=CHECK><input id="nest-holes" type="checkbox" checked=get(&o2, "holes").is_truthy()/>{format!(" {}", t("nest.holes"))}</label>
                    <label style=CHECK title=t("nest.overflowTip")><input id="nest-overflow" type="checkbox" checked=overflow/>{format!(" {}", t("nest.overflow"))}</label>
                    {container.then(|| view! {
                        <label style=CHECK title=h.t("nest.insideTip")><input id="nest-inside" type="checkbox" checked=true/>{format!(" {}", h.t("nest.inside"))}</label>
                    })}
                    <label style=CHECK title=t("nest.shareTip")><input id="nest-share" type="checkbox" checked=get(&o2, "share").is_truthy()
                        on:change=|_| if let Some(i) = input("nest-gap") { i.set_disabled(checked("nest-share")) }/>{format!(" {}", t("nest.share"))}</label>
                    <label style=CHECK title=t("nest.stripsTip")><input id="nest-strips" type="checkbox" checked=get(&o2, "strips").is_truthy()/>{format!(" {}", t("nest.strips"))}</label>
                    <div style="display:flex;justify-content:space-between;gap:12px;font-size:0.85rem;">
                        <div style="display:flex;flex-direction:column;gap:6px;">{t("nest.start")}
                            <div style="display:grid;grid-template-columns:repeat(3,28px);gap:4px;padding:5px;border:1px dashed var(--border-color);border-radius:6px;width:max-content;">
                                {anchor_btns}
                            </div></div>
                        <div style="display:flex;flex-direction:column;gap:6px;">{t("nest.dir")}
                            <div style="display:grid;grid-template-columns:repeat(3,28px);grid-template-rows:repeat(2,28px);gap:4px;">
                                <span></span>{dir_btn("up")}<span></span>
                                {dir_btn("left")}
                                {dir_btn("down")}
                                {dir_btn("right")}
                            </div></div>
                    </div>
                    <div class="only-mill" style="font-size:0.78rem;color:var(--text-muted);">{t("nest.millHint")}</div>
                    <div style="display:flex;gap:8px;">
                        <button id="nest-cancel" class="btn-secondary" style="flex:1;" on:click=|_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="nest-ok" class="btn-primary" style="flex:2;" on:click=move |_| {
                            let (anchor, dir) = pv.with_value(|p| (p.anchor.borrow().clone(), p.dir.borrow().clone()));
                            let opts = obj(&[
                                ("gapMm", num0("nest-gap").into()),
                                ("marginMm", num0("nest-margin").into()),
                                ("rotate", sel_val("nest-rot").into()),
                                ("holes", checked("nest-holes").into()),
                                ("share", checked("nest-share").into()),
                                ("strips", checked("nest-strips").into()),
                                ("anchor", anchor.into()),
                                ("dir", dir.into()),
                            ]);
                            let overflow = checked("nest-overflow");
                            let keep = Object::assign(&Object::new(), opts.unchecked_ref());
                            let _ = Reflect::set(&keep, &"overflow".into(), &overflow.into());
                            store("cnc_craft_nest", &keep);
                            // „in eigener Kontur“ vor dem Schließen lesen (danach ist das Feld weg)
                            let inside = container && checked("nest-inside");
                            dlg::close();
                            hv.with_value(|h| h.call("run", &[opts, overflow.into(), inside.into()]));
                        }>{format!("✔ {}", t("nest.run"))}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    overlay_css("nest-dialog-overlay");
    if let Some(s) = el::<HtmlSelectElement>("nest-rot") {
        s.set_value(&jstr(&get(&o, "rotate")));
    }
    nest_paint(&pick);
    select_later("nest-gap");
    Ok(())
}

// ---------------------------------------------------------------- Verbindungsstege

/// host: { t, o: {width, height, count}, n (selected shapes), mill, run(opts) }
pub fn strips_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let o = get(&h.0, "o");
    let n = num(&h.0, "n");
    let mill = get(&h.0, "mill").is_truthy();
    let hv = StoredValue::new_local(h.clone());
    dlg::open(move || {
        let t = |k: &str| h.t(k);
        let scope = if n > 0.0 { h.tv("strips.scopeSel", &[("n", n.into())]) } else { t("strips.scopeAll") };
        let old_height = get(&o, "height");
        view! {
            <div id="strips-dialog-overlay" on:keydown=|e| keys(e, "strips-ok") on:mousedown=bg>
                <div style=boxs(360)>
                    <h3 style="margin:0;font-size:1rem;">{t("strips.title")}</h3>
                    <div style="font-size:0.8rem;color:var(--text-muted);">{scope}</div>
                    <label style=ROW title=t("strips.widthTip")>{t("strips.width")}
                        <input id="strips-width" type="number" value=jstr(&get(&o, "width")) min="0.2" step="0.5" style="width:90px;"/></label>
                    {mill.then(|| view! {
                        <label style=ROW title=h.t("strips.heightTip")>{h.t("strips.height")}
                            <input id="strips-height" type="number" value=jstr(&get(&o, "height")) min="0.1" step="0.5" style="width:90px;"/></label>
                    })}
                    <label style=ROW>{t("strips.count")}
                        <input id="strips-count" type="number" value=jstr(&get(&o, "count")) min="1" max="12" step="1" style="width:90px;"/></label>
                    <div style="font-size:0.78rem;color:var(--text-muted);">{t("strips.hint")}</div>
                    <div style="display:flex;gap:8px;">
                        <button id="strips-cancel" class="btn-secondary" style="flex:1;" on:click=|_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="strips-ok" class="btn-primary" style="flex:2;" on:click=move |_| {
                            let opts = obj(&[
                                ("width", num0("strips-width").into()),
                                ("height", if mill { num0("strips-height").into() } else { old_height.clone() }),
                                ("count", num0("strips-count").into()),
                            ]);
                            dlg::close();
                            hv.with_value(|h| h.call("run", &[opts]));
                        }>{format!("✔ {}", t("strips.run"))}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    overlay_css("strips-dialog-overlay");
    select_later("strips-width");
    Ok(())
}

// ---------------------------------------------------------------- Kacheln

/// host: { t, bed: {w, h}, sw, sh (Größe der Auswahl in mm), run(opts) }
#[wasm_bindgen]
pub fn tile_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let bed = get(&h.0, "bed");
    let (bw, bh) = (num(&bed, "w"), num(&bed, "h"));
    let (sw, sh) = (num(&h.0, "sw"), num(&h.0, "sh"));
    let o = merged(
        obj(&[("w", bw.into()), ("h", bh.into()), ("beds", true.into()), ("marks", true.into())]),
        "cnc_craft_tiles",
    );
    let hv = StoredValue::new_local(h.clone());
    let read = move || {
        obj(&[
            ("w", 5f64.max(pf_or(&val("tile-w"), bw)).into()),
            ("h", 5f64.max(pf_or(&val("tile-h"), bh)).into()),
            ("beds", checked("tile-beds").into()),
            ("marks", checked("tile-marks").into()),
        ])
    };
    let info = move || {
        let r = read();
        let c = 1f64.max((sw / num(&r, "w") - 1e-6).ceil());
        let n = 1f64.max((sh / num(&r, "h") - 1e-6).ceil());
        let s = hv.with_value(|h| h.tv("tile.info", &[("c", c.into()), ("r", n.into()), ("n", (c * n).into())]));
        if let Some(x) = el::<HtmlElement>("tile-info") {
            x.set_text_content(Some(&s));
        }
    };
    dlg::open(move || {
        let t = |k: &str| h.t(k);
        let desc = h.tv(
            "tile.desc",
            &[("w", crate::fixw::fixed(sw, 1).into()), ("h", crate::fixw::fixed(sh, 1).into())],
        );
        view! {
            <div id="tile-dialog-overlay" class="dlg-overlay" on:keydown=|e| keys(e, "tile-ok") on:mousedown=bg>
                <div class="dlg-box" role="dialog" style="width:380px;">
                    <h3>{format!("🧩 {}", t("tile.title"))}</h3>
                    <div class="dlg-hint">{desc}</div>
                    <label class="prop-row">{t("tile.w")}<input id="tile-w" type="number" step="1" min="5" class="prop-input" style="width:90px;" on:input=move |_| info()/></label>
                    <label class="prop-row">{t("tile.h")}<input id="tile-h" type="number" step="1" min="5" class="prop-input" style="width:90px;" on:input=move |_| info()/></label>
                    <button type="button" id="tile-bed" class="btn-secondary btn-compact" on:click=move |_| {
                        if let Some(i) = input("tile-w") { i.set_value(&crate::fixw::js_str(bw)); }
                        if let Some(i) = input("tile-h") { i.set_value(&crate::fixw::js_str(bh)); }
                        info();
                    }>{h.tv("tile.useBed", &[("w", bw.into()), ("h", bh.into())])}</button>
                    <label class="prop-row" style="cursor:pointer;"><span>{t("tile.beds")}</span><input id="tile-beds" type="checkbox" style="width:auto;" on:input=move |_| info()/></label>
                    <label class="prop-row" style="cursor:pointer;"><span>{t("tile.marks")}</span><input id="tile-marks" type="checkbox" style="width:auto;" on:input=move |_| info()/></label>
                    <div class="tool-info" id="tile-info"></div>
                    <div class="dlg-buttons">
                        <button id="tile-cancel" class="btn-secondary" on:click=|_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="tile-ok" class="btn-primary" on:click=move |_| {
                            let opts = read();
                            store("cnc_craft_tiles", &opts);
                            dlg::close();
                            hv.with_value(|h| h.call("run", &[opts]));
                        }>{format!("✔ {}", t("tile.run"))}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    if let Some(i) = input("tile-w") {
        i.set_value(&jstr(&get(&o, "w")));
    }
    if let Some(i) = input("tile-h") {
        i.set_value(&jstr(&get(&o, "h")));
    }
    if let Some(i) = input("tile-beds") {
        i.set_checked(get(&o, "beds").is_truthy());
    }
    if let Some(i) = input("tile-marks") {
        i.set_checked(get(&o, "marks").is_truthy());
    }
    info();
    Ok(())
}

// ---------------------------------------------------------------- Muster füllen

/// host: { t, run(opts) }
#[wasm_bindgen]
pub fn pattern_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let o = merged(
        obj(&[
            ("gapX", 3.into()),
            ("gapY", 3.into()),
            ("brick", false.into()),
            ("clip", false.into()),
        ]),
        "cnc_craft_pattern",
    );
    let hv = StoredValue::new_local(h.clone());
    dlg::open(move || {
        let t = |k: &str| h.t(k);
        view! {
            <div id="pattern-dialog-overlay" class="dlg-overlay" on:keydown=|e| keys(e, "pat-ok") on:mousedown=bg>
                <div class="dlg-box" role="dialog" style="width:360px;">
                    <h3>{format!("▦ {}", t("pat.title"))}</h3>
                    <div class="dlg-hint">{t("pat.desc")}</div>
                    <label class="prop-row">{t("pat.gapX")}<input id="pat-gx" type="number" step="0.5" min="0" class="prop-input" style="width:90px;"/></label>
                    <label class="prop-row">{t("pat.gapY")}<input id="pat-gy" type="number" step="0.5" min="0" class="prop-input" style="width:90px;"/></label>
                    <label class="prop-row" style="cursor:pointer;"><span>{t("pat.brick")}</span><input id="pat-brick" type="checkbox" style="width:auto;"/></label>
                    <label class="prop-row" style="cursor:pointer;"><span>{t("pat.clip")}</span><input id="pat-clip" type="checkbox" style="width:auto;"/></label>
                    <div class="dlg-buttons">
                        <button id="pat-cancel" class="btn-secondary" on:click=|_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="pat-ok" class="btn-primary" on:click=move |_| {
                            let opts = obj(&[
                                ("gapX", num0("pat-gx").into()),
                                ("gapY", num0("pat-gy").into()),
                                ("brick", checked("pat-brick").into()),
                                ("clip", checked("pat-clip").into()),
                            ]);
                            store("cnc_craft_pattern", &opts);
                            dlg::close();
                            hv.with_value(|h| h.call("run", &[opts]));
                        }>{format!("✔ {}", t("pat.run"))}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    if let Some(i) = input("pat-gx") {
        i.set_value(&jstr(&get(&o, "gapX")));
    }
    if let Some(i) = input("pat-gy") {
        i.set_value(&jstr(&get(&o, "gapY")));
    }
    if let Some(i) = input("pat-brick") {
        i.set_checked(get(&o, "brick").is_truthy());
    }
    if let Some(i) = input("pat-clip") {
        i.set_checked(get(&o, "clip").is_truthy());
    }
    select_later("pat-gx");
    Ok(())
}

// ---------------------------------------------------------------- Ecken abrunden

/// host: { t, n (Anzahl Formen), run(r, chamfer) }
#[wasm_bindgen]
pub fn fillet_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let o = merged(obj(&[("r", 3.into()), ("chamfer", false.into())]), "cnc_craft_fillet");
    let hv = StoredValue::new_local(h.clone());
    dlg::open(move || {
        let t = |k: &str| h.t(k);
        view! {
            <div id="fillet-dialog-overlay" class="dlg-overlay" on:keydown=|e| keys(e, "fil-ok") on:mousedown=bg>
                <div class="dlg-box" role="dialog" style="width:340px;">
                    <h3>{format!("◜ {}", t("ops.filletTitle"))}</h3>
                    <div class="dlg-hint">{h.tv("ops.filletDesc", &[("n", get(&h.0, "n"))])}</div>
                    <label class="prop-row">{t("ops.filletKind")}
                        <select id="fil-kind" class="prop-input" style="width:auto;">
                            <option value="round">{t("ops.filletRound")}</option><option value="chamfer">{t("ops.filletChamfer")}</option>
                        </select></label>
                    <label class="prop-row">{t("ops.filletRadius")}
                        <input id="fil-r" type="number" min="0.1" step="0.5" class="prop-input" style="width:90px;"/></label>
                    <div class="dlg-buttons">
                        <button id="fil-cancel" class="btn-secondary" on:click=|_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="fil-ok" class="btn-primary" on:click=move |_| {
                            let r = js_sys::parse_float(&val("fil-r"));
                            let chamfer = sel_val("fil-kind") == "chamfer";
                            dlg::close();
                            if !(r > 0.0) { return; }
                            store("cnc_craft_fillet", &obj(&[("r", r.into()), ("chamfer", chamfer.into())]));
                            hv.with_value(|h| h.call("run", &[r.into(), chamfer.into()]));
                        }>{format!("✔ {}", t("ops.filletApply"))}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    if let Some(i) = input("fil-r") {
        i.set_value(&jstr(&get(&o, "r")));
    }
    if let Some(s) = el::<HtmlSelectElement>("fil-kind") {
        s.set_value(if get(&o, "chamfer").is_truthy() { "chamfer" } else { "round" });
    }
    select_later("fil-r");
    Ok(())
}

// ---------------------------------------------------------------- Duplizieren

const DUP_LINKED_KEY: &str = "cnc_craft_dup_linked";

/// „Bett voll“ geht nur mit Verschachteln
fn dup_sync() {
    let fill = dup_mode() == "fill";
    let nest = input("dup-nest");
    if let Some(n) = &nest {
        if fill {
            n.set_checked(true);
        }
        n.set_disabled(fill);
    }
    if let Some(c) = input("dup-count") {
        c.set_disabled(fill);
    }
    if let Some(o) = el::<HtmlElement>("dup-nest-opts") {
        let _ = o
            .style()
            .set_property("opacity", if nest.map(|n| n.checked()).unwrap_or(false) { "1" } else { "0.4" });
    }
}
fn dup_mode() -> String {
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| {
            d.query_selector("#dup-dialog-overlay input[name=\"dup-mode\"]:checked")
                .ok()
                .flatten()
        })
        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
        .map(|i| i.value())
        .unwrap_or_default()
}

/// host: { t, n (Anzahl ausgewählt), o (gespeicherte Werte fürs Verschachteln), nestOptions(), run(fill, count, nest, opts, linked) }
#[wasm_bindgen]
pub fn dup_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let o = get(&h.0, "o");
    let linked0 = storage().and_then(|s| s.get_item(DUP_LINKED_KEY).ok().flatten()).as_deref() == Some("1");
    let hv = StoredValue::new_local(h.clone());
    let lbl = "display:flex;gap:6px;align-items:center;font-size:0.85rem;";
    dlg::open(move || {
        let t = |k: &str| h.t(k);
        let sync = move |_| dup_sync();
        view! {
            <div id="dup-dialog-overlay" on:keydown=|e| keys(e, "dup-ok") on:mousedown=bg>
                <div style=boxs(360)>
                    <h3 style="margin:0;font-size:1rem;">{format!("⧉ {}", t("dup.title"))}</h3>
                    <div style="font-size:0.8rem;color:var(--text-muted);">{h.tv("dup.scope", &[("n", get(&h.0, "n"))])}</div>
                    <label style=ROW><span><input type="radio" name="dup-mode" value="count" checked=true on:change=sync/>{format!(" {}", t("dup.count"))}</span>
                        <input id="dup-count" type="number" value="1" min="1" max="999" step="1" style="width:90px;" on:change=sync
                            on:focus=move |_| {
                                if let Some(r) = web_sys::window().and_then(|w| w.document())
                                    .and_then(|d| d.query_selector("#dup-dialog-overlay input[value=\"count\"]").ok().flatten())
                                    .and_then(|e| e.dyn_into::<HtmlInputElement>().ok()) { r.set_checked(true); }
                                dup_sync();
                            }/></label>
                    <label style=lbl><input type="radio" name="dup-mode" value="fill" on:change=sync/>{format!(" {}", t("dup.fill"))}</label>
                    <label style=lbl title=t("dup.linkedHint")><input id="dup-linked" type="checkbox" checked=linked0 on:change=sync/>{format!(" {}", t("dup.linked"))}</label>
                    <label style=lbl><input id="dup-nest" type="checkbox" checked=true on:change=sync/>{format!(" {}", t("dup.nest"))}</label>
                    <div id="dup-nest-opts" style="display:flex;flex-direction:column;gap:8px;padding-left:22px;">
                        <label style=ROW>{t("nest.gap")}
                            <input id="dup-gap" type="number" value=jstr(&get(&o, "gapMm")) min="0" step="0.5" style="width:90px;" on:change=sync/></label>
                        <label style=ROW>{t("nest.margin")}
                            <input id="dup-margin" type="number" value=jstr(&get(&o, "marginMm")) min="0" step="0.5" style="width:90px;" on:change=sync/></label>
                        <div style="font-size:0.78rem;color:var(--text-muted);">{t("dup.nestHint")}</div>
                    </div>
                    <div style="display:flex;gap:8px;">
                        <button id="dup-cancel" class="btn-secondary" style="flex:1;" on:click=|_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="dup-ok" class="btn-primary" style="flex:2;" on:click=move |_| {
                            let fill = dup_mode() == "fill";
                            let nest = checked("dup-nest");
                            let linked = checked("dup-linked");
                            if let Some(s) = storage() { let _ = s.set_item(DUP_LINKED_KEY, if linked { "1" } else { "0" }); }
                            let opts: JsValue = hv.with_value(|h| {
                                let base = h.call("nestOptions", &[]);
                                Object::assign(&Object::new(), base.unchecked_ref()).into()
                            });
                            let _ = Reflect::set(&opts, &"gapMm".into(), &num0("dup-gap").into());
                            let _ = Reflect::set(&opts, &"marginMm".into(), &num0("dup-margin").into());
                            let count = 999f64.min(1f64.max(js_sys::Math::round(num0("dup-count"))));
                            dlg::close();
                            if nest { store("cnc_craft_nest", &opts); }
                            hv.with_value(|h| h.call("run", &[fill.into(), count.into(), nest.into(), opts, linked.into()]));
                        }>{format!("✔ {}", t("dup.run"))}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    overlay_css("dup-dialog-overlay");
    dup_sync();
    select_later("dup-count");
    Ok(())
}
