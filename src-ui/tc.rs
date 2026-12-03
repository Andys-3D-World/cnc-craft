//! LASER-TESTKARTE ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/testCardGen.ts` (Klassen,
//! Kennungen, Einlesen wie parseFloat, Prüfung wie validCard, Vorschau, Hinweise), Rechnung aus testcard.rs.
//! Fokus-Leiter: wie im alten Fenster fragt das Fenster bei jeder Änderung `host.noZ()` – meldet das verbundene Board
//! keine Z-Strecke, wird „Z bestätigt“ abgehakt und gesperrt. Gesendet wird hier nichts. „Erstellen“ gibt Werte und
//! Karte zurück – das Fenster schreibt die Texte (Einlinien-Schrift) und legt die Karte in die Zeichnung.
use crate::dlg::{self, bind, num, Texts};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::testcard::{build_card, CardOptions, CardResult, Item, PANEL_IDS};
use leptos::prelude::*;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const LASER_TYPES: [&str; 4] = ["diode", "co2", "fiber", "other"];
const COUNTS: [&str; 5] = ["eCols", "eRows", "cCols", "cRows", "focusSteps"];
/// Zahlenfelder: Schlüssel (Kennung tc-…), Beschriftung, Schritt, Einheit
type Field = (&'static str, &'static str, &'static str, &'static str);
const CARD: [Field; 4] = [("laserW", "tcard.laserW", "1", "W"), ("cardW", "tcard.cardW", "5", "mm"), ("cardH", "tcard.cardH", "5", "mm"), ("thickness", "tcard.thickness", "0.5", "mm")];
const ENGRAVE: [Field; 12] = [
    ("ePMin", "mt.pMin", "5", "%"), ("ePMax", "mt.pMax", "5", "%"), ("eCols", "mt.cols", "1", ""),
    ("eSMin", "tcard.sMin", "100", "mm/min"), ("eSMax", "tcard.sMax", "100", "mm/min"), ("eRows", "mt.rows", "1", ""),
    ("interval", "laser.interval", "0.01", "mm"), ("iMin", "tcard.iMin", "0.01", "mm"), ("iMax", "tcard.iMax", "0.01", "mm"),
    ("refPower", "tcard.refPower", "1", "%"), ("refSpeed", "tcard.refSpeed", "100", "mm/min"), ("scanMax", "tcard.scanMax", "0.05", "mm"),
];
const CUT: [Field; 9] = [
    ("cPMin", "mt.pMin", "5", "%"), ("cPMax", "mt.pMax", "5", "%"), ("cCols", "mt.cols", "1", ""),
    ("cSMin", "tcard.sMin", "10", "mm/min"), ("cSMax", "tcard.sMax", "10", "mm/min"), ("cRows", "mt.rows", "1", ""),
    ("cutPower", "tcard.cutPower", "1", "%"), ("cutSpeed", "tcard.cutSpeed", "10", "mm/min"), ("kerfMax", "tcard.kerfMax", "0.05", "mm"),
];
const TEXT: [Field; 2] = [("textPower", "mt.labelPower", "1", "%"), ("textSpeed", "mt.labelSpeed", "100", "mm/min")];
const CELL: Field = ("cell", "mt.cell", "0.5", "mm");
const FOCUS: [Field; 2] = [("focusStep", "tcard.focusStep", "0.1", "mm"), ("focusSteps", "tcard.focusSteps", "1", "")];

fn all_fields() -> impl Iterator<Item = &'static Field> {
    CARD.iter().chain(ENGRAVE.iter()).chain(CUT.iter()).chain(TEXT.iter()).chain(std::iter::once(&CELL)).chain(FOCUS.iter())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}
fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(f64::NAN)
}

/// wie validCard in testCardGen.ts
fn valid(o: &Value) -> bool {
    let ok = |k: &str, lo: f64, hi: f64| {
        let v = f(o, k);
        v.is_finite() && v >= lo && v <= hi
    };
    let pw = |k: &str| ok(k, 0.0, 100.0);
    let sp = |k: &str| ok(k, 1.0, 100000.0);
    ok("cardW", 30.0, 2000.0) && ok("cardH", 30.0, 2000.0) && ok("thickness", 0.0, 50.0) && ok("laserW", 0.0, 100000.0)
        && pw("ePMin") && pw("ePMax") && ok("eCols", 1.0, 15.0) && sp("eSMin") && sp("eSMax") && ok("eRows", 1.0, 15.0) && ok("interval", 0.01, 10.0)
        && pw("cPMin") && pw("cPMax") && ok("cCols", 1.0, 15.0) && sp("cSMin") && sp("cSMax") && ok("cRows", 1.0, 15.0)
        && pw("refPower") && sp("refSpeed") && pw("cutPower") && sp("cutSpeed") && ok("iMin", 0.01, 10.0) && ok("iMax", 0.01, 10.0)
        && ok("scanMax", 0.01, 2.0) && ok("kerfMax", 0.05, 1.0) && pw("textPower") && sp("textSpeed") && ok("cell", 3.0, 40.0)
}

/// Vorschau wie previewSvg() in testCardGen.ts
fn preview(o: &Value, card: &CardResult) -> String {
    let (cw, ch) = (f(o, "cardW"), f(o, "cardH"));
    let sy = |y: f64| ch - y;
    let path_of = |pts: &[crate::testcard::Pt], closed: bool| {
        let mut s = String::new();
        for (i, p) in pts.iter().enumerate() {
            s.push_str(&format!("{}{} {}", if i > 0 { "L" } else { "M" }, to_fixed(p.x, 2), to_fixed(sy(p.y), 2)));
        }
        if closed {
            s.push('Z');
        }
        s
    };
    let mut out = format!(r##"<rect x="0" y="0" width="{}" height="{}" fill="#c98a4b"/>"##, js_num(cw), js_num(ch));
    for it in &card.items {
        match it {
            Item::Poly { pts, closed, role, ov, .. } => {
                let d = path_of(pts, *closed);
                if role == "engrave" {
                    out.push_str(&format!(r##"<path d="{d}" fill="#2a1a0c" fill-opacity="{}"/>"##, to_fixed(0.15 + 0.8 * ov.power / 100.0, 2)));
                } else {
                    out.push_str(&format!(r##"<path d="{d}" fill="none" stroke="{}" stroke-width="0.25"/>"##, if role == "cut" { "#e02020" } else { "#2a1a0c" }));
                }
            }
            Item::Text { text, x, y, h, align, rot, .. } => {
                let rot = rot.unwrap_or(false);
                let x0 = if rot { x + h * 0.35 } else { *x };
                let y0 = sy(*y);
                let anchor = if rot { "start" } else if align == "right" { "end" } else if align == "center" { "middle" } else { "start" };
                let tr = if rot { format!(r#" transform="rotate(-90 {} {})""#, to_fixed(x0, 2), to_fixed(y0, 2)) } else { String::new() };
                out.push_str(&format!(
                    r##"<text x="{}" y="{}" font-size="{}" fill="#2a1a0c" text-anchor="{anchor}"{tr}>{}</text>"##,
                    to_fixed(x0, 2), to_fixed(y0, 2), js_num(h * 1.3), esc(text)
                ));
            }
        }
    }
    out
}

fn call(host: &JsValue, name: &str) -> Option<JsValue> {
    let fun: js_sys::Function = js_sys::Reflect::get(host, &JsValue::from_str(name)).ok()?.dyn_into().ok()?;
    fun.call0(host).ok()
}

/// was das Fenster außerdem weiß
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ctx {
    not_laser: bool,
    has_old: bool,
    bed_w: f64,
    bed_h: f64,
}

/// Fenster öffnen. settings: Werte (TestCardOptions), ctx: {notLaser, hasOld, bedW, bedH}, host: {noZ(): bool,
/// read(): Ablese-Fenster der letzten Karte öffnen}, done: wird mit {"o": Werte, "r": Karte} gerufen („Erstellen“)
#[wasm_bindgen]
pub fn open_test_card_dialog(texts: &str, settings: &str, ctx: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    // die Karte bekommt die Testkarten-Texte der Sprache (wie cardNow() im alten Fenster)
    let all: HashMap<String, String> = serde_json::from_str(texts).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let tr: HashMap<String, String> = all.into_iter().filter(|(k, _)| k.starts_with("tcard.")).collect();
    let tr = StoredValue::new(tr);
    let init: Map<String, Value> = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let ctx: Ctx = serde_json::from_str(ctx).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let fields: HashMap<&'static str, RwSignal<String>> = all_fields().map(|(k, ..)| (*k, RwSignal::new(js_num(init.get(*k).and_then(|v| v.as_f64()).unwrap_or(f64::NAN))))).collect();
    let fields = StoredValue::new(fields);
    let fld = move |k: &str| fields.with_value(|m| m[k]);
    let s = |k: &str| RwSignal::new(init.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string());
    let laser_type = s("laserType");
    let material = s("material");
    let mach = s("machine");
    let b = |k: &str| RwSignal::new(init.get(k).and_then(|v| v.as_bool()).unwrap_or(false));
    let header = b("header");
    let outline = b("outline");
    let cut_air = b("cutAir");
    let z_conf = b("zConfirmed");
    let z_lock = RwSignal::new(false);
    let start_panels: Vec<String> = init.get("panels").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let panels: HashMap<&'static str, RwSignal<bool>> = PANEL_IDS.iter().map(|p| (*p, RwSignal::new(start_panels.iter().any(|x| x == p)))).collect();
    let panels = StoredValue::new(panels);
    let pan = move |k: &str| panels.with_value(|m| m[k]);
    let host = StoredValue::new_local(host);
    let no_z = move || host.with_value(|h| call(h, "noZ")).and_then(|v| v.as_bool()).unwrap_or(false);
    // wie read() in testCardGen.ts: Zahlen wie parseFloat (leer = NaN, kommt als null), Anzahlen gerundet
    let read = move || {
        let mut o = init.clone();
        for (k, ..) in all_fields() {
            let mut v = num(&fld(k).get(), f64::NAN, f64::NEG_INFINITY, f64::INFINITY);
            if COUNTS.contains(k) {
                v = js_round(v);
            }
            o.insert(k.to_string(), serde_json::Number::from_f64(v).map(Value::Number).unwrap_or(Value::Null));
        }
        o.insert("laserType".into(), Value::String(laser_type.get()));
        o.insert("material".into(), Value::String(material.get()));
        o.insert("machine".into(), Value::String(mach.get()));
        o.insert("header".into(), Value::Bool(header.get()));
        o.insert("outline".into(), Value::Bool(outline.get()));
        o.insert("cutAir".into(), Value::Bool(cut_air.get()));
        o.insert("zConfirmed".into(), Value::Bool(z_conf.get()));
        o.insert("panels".into(), Value::Array(PANEL_IDS.iter().filter(|p| pan(p).get()).map(|p| Value::String(p.to_string())).collect()));
        Value::Object(o)
    };
    // Karte nur bei gültigen Werten; ohne Z-Strecke nie mit bestätigtem Z
    let result = Memo::new(move |_| {
        let mut o = read();
        let nz = no_z();
        if nz {
            o["zConfirmed"] = Value::Bool(false);
        }
        let card = if valid(&o) {
            serde_json::from_value::<CardOptions>(o.clone()).ok().map(|c| tr.with_value(|tr| build_card(&c, tr)))
        } else {
            None
        };
        (o, card, nz)
    });
    Effect::new(move |_| {
        if result.with(|r| r.2) {
            z_conf.set(false);
            z_lock.set(true);
        }
    });
    let focus_on = move || pan("focus").get();
    let info = move || {
        let (o, card, _) = result.get();
        match card {
            None => t("tcard.invalid"),
            Some(c) => {
                let fields = c.items.iter().filter(|i| matches!(i, Item::Poly { cell: Some(_), .. })).count();
                tx.tv("tcard.info", &[("w", js_num(f(&o, "cardW"))), ("h", js_num(f(&o, "cardH"))), ("n", c.placed.len().to_string()), ("f", fields.to_string()), ("s", js_num(js_round(c.scale * 100.0)))])
            }
        }
    };
    let warn = move || {
        let (o, card, nz) = result.get();
        let Some(c) = card else { return String::new() };
        let mut lines: Vec<String> = Vec::new();
        if !c.left.is_empty() {
            let list = c.left.iter().map(|p| t(&format!("tcard.p.{p}"))).collect::<Vec<_>>().join(", ");
            lines.push(tx.tv("tcard.w.left", &[("list", list)]));
        }
        if c.focus_refused {
            lines.push(t(if nz { "tcard.w.noZ" } else { "tcard.w.focus" }));
        }
        if f(&o, "cardW") + 10.0 > ctx.bed_w || f(&o, "cardH") + 10.0 > ctx.bed_h {
            lines.push(tx.tv("tcard.w.bed", &[("w", js_num(ctx.bed_w)), ("h", js_num(ctx.bed_h))]));
        }
        lines.join(" ")
    };
    // wie im alten Fenster: ohne gültige Zahlen bleibt der letzte Text stehen
    let focus_info = Memo::new(move |prev: Option<&String>| {
        let (o, card, _) = result.get();
        let (st, n) = (f(&o, "focusStep"), f(&o, "focusSteps"));
        if card.is_some() && focus_on() && st.is_finite() && n.is_finite() {
            let up: f64 = to_fixed(st * (n - 1.0), 2).parse().unwrap_or(f64::NAN);
            tx.tv("tcard.focusInfo", &[("up", js_num(up)), ("n", js_num(n)), ("s", js_num(st))])
        } else {
            prev.cloned().unwrap_or_default()
        }
    });
    let done = StoredValue::new_local(done);
    let place = move || {
        let (o, card, _) = result.get_untracked();
        let Some(c) = card else { return };
        let out = serde_json::json!({ "o": o, "r": c }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    let read_old = move || {
        dlg::close();
        host.with_value(|h| call(h, "read"));
    };
    let num_row = move |fd: &'static Field| {
        let (k, key, step, unit) = *fd;
        let sig = fld(k);
        view! {
            <label class="dlg-row"><span>{t(key)}</span><span class="dlg-num"><input id=format!("tc-{k}") type="number" step=step use:bind=sig.read_only()
                on:input=move |ev| sig.set(event_target_value(&ev)) /><em>{unit}</em></span></label>
        }
    };
    let rows = move |list: &'static [Field]| list.iter().map(num_row).collect_view();
    let chk = move |id: &'static str, key: &'static str, sig: RwSignal<bool>| {
        view! {
            <label class="dlg-row" style="cursor:pointer;"><span>{t(key)}</span>
                <input id=id type="checkbox" style="width:auto;" prop:checked=move || sig.get() on:change=move |ev| sig.set(event_target_checked(&ev)) /></label>
        }
    };
    let txt = move |id: &'static str, key: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span>
                <input id=id type="text" maxlength="60" style="width:120px;" use:bind=sig.read_only() on:input=move |ev| sig.set(event_target_value(&ev)) /></label>
        }
    };
    let help = format!("<ul class=\"tc-help-list\">{}</ul>", (1..=6).map(|i| format!("<li>{}</li>", esc(&t(&format!("tcard.help.{i}"))))).collect::<String>());
    dlg::open(move || {
        view! {
            <div id="tc-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:860px;">
                    <h3>{format!("🧾 {}", t("tcard.title"))}</h3>
                    <div class="dlg-hint">{t("tcard.desc")}</div>
                    {ctx.not_laser.then(|| view! { <div class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{t("tcard.notLaser")}</div> })}
                    <div class="box-grid" style="grid-template-columns:300px 1fr;">
                        <div class="box-fields tc-fields">
                            <div class="tc-sect">{t("tcard.s.card")}</div>
                            <label class="dlg-row"><span>{t("tcard.laserType")}</span>
                                <select id="tc-laserType" style="width:120px;" prop:value=move || laser_type.get() on:change=move |ev| laser_type.set(event_target_value(&ev))>
                                    {LASER_TYPES.iter().map(|k| { let k = *k; view! { <option value=k selected=move || laser_type.get() == k>{t(&format!("tcard.type.{k}"))}</option> } }).collect_view()}
                                </select></label>
                            {num_row(&CARD[0])}{num_row(&CARD[1])}{num_row(&CARD[2])}
                            {txt("tc-material", "tcard.material", material)}
                            {num_row(&CARD[3])}
                            {txt("tc-machine", "tcard.machine", mach)}
                            <label class="dlg-row" style="cursor:pointer;" data-tip=t("tcard.headerTip")><span>{t("tcard.header")}</span>
                                <input id="tc-header" type="checkbox" style="width:auto;" prop:checked=move || header.get() on:change=move |ev| header.set(event_target_checked(&ev)) /></label>
                            {chk("tc-outline", "tcard.outline", outline)}
                            {num_row(&CELL)}
                            <div class="tc-sect">{t("tcard.s.engrave")}</div>
                            {rows(&ENGRAVE)}
                            <div class="tc-sect">{t("tcard.s.cut")}</div>
                            {rows(&CUT)}
                            {chk("tc-cutAir", "tcard.cutAir", cut_air)}
                            <div class="tc-sect">{t("tcard.s.text")}</div>
                            {rows(&TEXT)}
                        </div>
                        <div>
                            <div class="box-prev">
                                {move || {
                                    let (o, card, _) = result.get();
                                    let (vb, body) = match card {
                                        Some(c) => (format!("-2 -2 {} {}", js_num(f(&o, "cardW") + 4.0), js_num(f(&o, "cardH") + 4.0)), preview(&o, &c)),
                                        None => ("0 0 100 100".to_string(), String::new()),
                                    };
                                    view! { <svg id="tc-svg" viewBox=vb style="height:320px;" inner_html=body></svg> }
                                }}
                                <div id="tc-info" class="dlg-hint">{info}</div>
                            </div>
                            <div id="tc-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{warn}</div>
                            <div class="tc-sect">{t("tcard.s.panels")}</div>
                            <div class="tc-panels">
                                {PANEL_IDS.iter().map(|p| {
                                    let p = *p;
                                    let sig = pan(p);
                                    view! { <label data-tip=t(&format!("tcard.read.{p}"))><input type="checkbox" data-panel=p prop:checked=move || sig.get()
                                        on:change=move |ev| sig.set(event_target_checked(&ev)) />{format!(" {}", t(&format!("tcard.p.{p}")))}</label> }
                                }).collect_view()}
                            </div>
                            <div id="tc-focus-box" class="tc-focus" style=move || if focus_on() { "" } else { "display:none" }>
                                <div class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{format!("⚠ {}", t("tcard.focusWarn"))}</div>
                                {rows(&FOCUS)}
                                <label class="dlg-row" style="cursor:pointer;"><span>{t("tcard.zConfirm")}</span>
                                    <input id="tc-zConfirmed" type="checkbox" style="width:auto;" prop:checked=move || z_conf.get() prop:disabled=move || z_lock.get()
                                        on:change=move |ev| z_conf.set(event_target_checked(&ev)) /></label>
                                <div id="tc-focus-info" class="dlg-hint">{move || focus_info.get()}</div>
                            </div>
                            <details class="tc-help"><summary>{t("tcard.helpTitle")}</summary><div inner_html=help.clone()></div></details>
                        </div>
                    </div>
                    <div class="dlg-hint">{t("tcard.hint")}</div>
                    <div class="dlg-buttons">
                        {ctx.has_old.then(|| view! { <button id="tc-read" class="btn-secondary" on:click=move |_| read_old()>{format!("🔍 {}", t("tcard.readButton"))}</button> })}
                        <button id="tc-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="tc-ok" class="btn-primary" prop:disabled=move || result.with(|r| r.1.is_none()) on:click=move |_| place()>{format!("✔ {}", t("tcard.create"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
