//! ZAHNRAD-GENERATOR ALS RUST-FENSTER (Schalter „Rust“): Stirnrad, Zahnstange, Zahnriemenscheibe oder Kettenrad. Gleiches
//! Fenster wie `src/editor/gearGen.ts` (Klassen, Kennungen, Grenzen beim Einlesen, ein- und ausgeblendete Felder, DIN-Passfeder
//! in den gesperrten Feldern, Info und Hinweise, Vorschau der Teile im Eingriff), Rechnung aus geargen.rs.
//! „Aufs Bett“ gibt Werte und Ergebnis an das Fenster zurück – das legt die Teile in die Zeichnung (je Teil eine Gruppe).
use crate::dlg::{self, fix, num, Texts};
use crate::geargen::{belt_pitch, build, key_for, Opts, CHAINS};
use crate::jsmath::{js_num, to_fixed};
use leptos::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use std::f64::consts::PI;
use wasm_bindgen::prelude::*;

const KINDS: [&str; 4] = ["spur", "rack", "pulley", "sprocket"];
const BELT_PROFILES: [&str; 4] = ["gt2", "htd3m", "htd5m", "t5"];
const BORE_KINDS: [&str; 4] = ["none", "round", "key", "dflat"];

/// was das Fenster außerdem weiß: Fräse? und der Ø des Fräsers für die Warnung bei zu engen Zahnlücken
#[derive(Deserialize, Default)]
struct Ctx {
    mill: bool,
    tool: Option<f64>,
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
/// String(Number(v.toFixed(2))) wie f() in gearGen.ts
fn f(v: f64) -> String {
    fix(v, 2)
}

/// Umriss-Box der Außenringe einer Fläche, verschoben um at (bbox() in gearGen.ts)
fn bbox(m: &Value, at: [f64; 2]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for poly in m.as_array().into_iter().flatten() {
        for q in poly[0].as_array().into_iter().flatten() {
            let (x, y) = (n(&q[0]) + at[0], n(&q[1]) + at[1]);
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
    }
    b
}
fn at_of(p: &Value) -> [f64; 2] {
    [n(&p["at"][0]), n(&p["at"][1])]
}
fn parts_of(r: &Value) -> Vec<Value> {
    r["parts"].as_array().cloned().unwrap_or_default()
}
/// „Aufs Bett“ geht nur mit einer Fläche im ersten Teil
fn ok_of(r: &Value) -> bool {
    parts_of(r).first().and_then(|p| p["area"].as_array()).map(|a| !a.is_empty()).unwrap_or(false)
}

/// Vorschau wie previewSvg() in gearGen.ts (Teile im Eingriff, Kreuz in der Mitte jedes Teils)
fn preview_svg(parts: &[Value]) -> String {
    let bs: Vec<[f64; 4]> = parts.iter().map(|p| bbox(&p["area"], at_of(p))).collect();
    let x0 = bs.iter().map(|b| b[0]).fold(f64::INFINITY, f64::min);
    let y0 = bs.iter().map(|b| b[1]).fold(f64::INFINITY, f64::min);
    let x1 = bs.iter().map(|b| b[2]).fold(f64::NEG_INFINITY, f64::max);
    let y1 = bs.iter().map(|b| b[3]).fold(f64::NEG_INFINITY, f64::max);
    if !x0.is_finite() {
        return String::new();
    }
    let pad = (x1 - x0).max(y1 - y0) * 0.04 + 1.0;
    let xy = |x: f64, y: f64| (to_fixed(x - x0 + pad, 2), to_fixed(y1 - y + pad, 2));
    let d = |m: &Value, c: [f64; 2]| {
        let mut s = String::new();
        for poly in m.as_array().into_iter().flatten() {
            for rg in poly.as_array().into_iter().flatten() {
                for (i, q) in rg.as_array().into_iter().flatten().enumerate() {
                    let (a, b) = xy(n(&q[0]) + c[0], n(&q[1]) + c[1]);
                    s.push_str(&format!("{}{a},{b}", if i > 0 { "L" } else { "M" }));
                }
                s.push('Z');
            }
        }
        s
    };
    let sw = (x1 - x0).max(y1 - y0) / 400.0;
    let sws = to_fixed(sw, 2);
    const COLORS: [(&str, &str); 3] = [("#c98a4b", "#ffd28a"), ("#6f9fd8", "#bcd8ff"), ("#8a8f9c", "#d0d4dc")];
    let mut body = String::new();
    for (i, p) in parts.iter().enumerate() {
        let (cf, cs) = COLORS[i.min(2)];
        let at = at_of(p);
        let (cx, cy) = xy(at[0], at[1]);
        let (cxn, cyn): (f64, f64) = (cx.parse().unwrap_or(0.0), cy.parse().unwrap_or(0.0));
        body.push_str(&format!(
            "<path d=\"{}\" fill=\"{cf}\" fill-rule=\"evenodd\" stroke=\"{cs}\" stroke-width=\"{sws}\"/>\n      <path d=\"M{},{cy}h{}M{cx},{}v{}\" stroke=\"#fff\" stroke-width=\"{sws}\"/>",
            d(&p["area"], at),
            to_fixed(cxn - sw * 8.0, 2),
            to_fixed(sw * 16.0, 2),
            to_fixed(cyn - sw * 8.0, 2),
            to_fixed(sw * 16.0, 2)
        ));
    }
    format!(
        "<svg viewBox=\"0 0 {} {}\" style=\"width:100%;height:280px;\">{body}</svg>",
        to_fixed(x1 - x0 + 2.0 * pad, 2),
        to_fixed(y1 - y0 + 2.0 * pad, 2)
    )
}

/// Info und Hinweise zu einem Lauf wie withTexts() + showResult() in gearGen.ts
fn notes(tx: &Texts, o: &Opts, fx: &Value, ctx: &Ctx) -> (Vec<String>, Vec<String>) {
    let din = if o.bore == "key" && o.key_auto { key_for(o.bore_d) } else { None };
    let (mut info, mut warn) = (Vec::<String>::new(), Vec::<String>::new());
    let key_info = |info: &mut Vec<String>| {
        if fx["key"].is_object() {
            let mut s = tx.tv("gear.keyInfo", &[("b", f(n(&fx["key"]["b"]))), ("t2", f(n(&fx["key"]["t2"])))]);
            if let Some(k) = din {
                s.push(' ');
                s.push_str(&tx.tv("gear.keyNote", &[("h", f(k.h))]));
            }
            info.push(s);
        }
    };
    let wheel_notes = |info: &mut Vec<String>, warn: &mut Vec<String>| {
        key_info(info);
        if fx["boreTooClose"].as_bool() == Some(true) {
            warn.push(tx.t("gear.warnBore"));
        }
        if fx["holesMissing"].as_bool() == Some(true) {
            warn.push(tx.t("gear.warnHoles"));
        }
    };
    if fx["spur"].is_object() {
        let s = &fx["spur"];
        let g1 = &s["dims"][0];
        info.push(tx.tv("gear.info", &[("d", f(n(&g1["d"]))), ("da", f(n(&g1["da"]))), ("df", f(n(&g1["df"]))), ("p", f(n(&g1["p"])))]));
        if s["dims"][1].is_object() {
            let g2 = &s["dims"][1];
            info.push(tx.tv("gear.info2", &[
                ("z", js_num(n(&g2["z"]))),
                ("d", f(n(&g2["d"]))),
                ("a", f(n(&s["centerDist"]))),
                ("i", fix(n(&g2["z"]) / n(&g1["z"]), 3)),
            ]));
        }
        key_info(&mut info);
        let x = fix(n(&s["undercutX"]).max(0.0), 2);
        for w in s["warnings"].as_array().into_iter().flatten() {
            if let Some(k) = w.as_str() {
                warn.push(tx.tv(k, &[("x", x.clone())]));
            }
        }
    } else {
        if o.bore == "key" && o.key_auto && din.is_none() {
            warn.push(tx.t("gear.warnNoDin"));
        }
        if fx["rack"].is_object() {
            let r = &fx["rack"];
            info.push(tx.tv("gear.rackInfo", &[("l", fix(n(&r["length"]), 1)), ("h", fix(n(&r["height"]), 1)), ("p", f(PI * o.module))]));
            if r["pinion"].is_object() {
                let pin = &r["pinion"];
                let z = n(&pin["z"]);
                info.push(tx.tv("gear.pinionInfo", &[("z", js_num(z)), ("d", f(o.module * z)), ("h", f(n(&pin["h"])))]));
                wheel_notes(&mut info, &mut warn);
                if z < 17.0 {
                    warn.push(tx.t("gear.warnUndercutPinion"));
                }
            }
        } else if fx["pulley"].is_object() {
            let p = &fx["pulley"];
            let od = n(&p["od"]);
            info.push(tx.tv("gear.pulleyInfo", &[("od", f(od)), ("d", f(n(&p["d"]))), ("p", f(belt_pitch(&o.belt).unwrap_or(f64::NAN)))]));
            if o.flanges {
                info.push(tx.tv("gear.flangeInfo", &[("d", f(od + 4.0))]));
            }
            wheel_notes(&mut info, &mut warn);
            info.push(tx.t("gear.pulleyNote"));
        } else if fx["sprocket"].is_object() {
            let sp = &fx["sprocket"];
            let ch = CHAINS.iter().find(|c| c.0 == o.chain).unwrap_or(&CHAINS[0]);
            info.push(tx.tv("gear.sprocketInfo", &[
                ("d", f(n(&sp["D"]))),
                ("da", f(n(&sp["da"]))),
                ("df", f(n(&sp["df"]))),
                ("p", fix(ch.1, 3)),
                ("d1", f(ch.2)),
            ]));
            wheel_notes(&mut info, &mut warn);
        }
    }
    if ctx.mill {
        let wheel = o.kind != "rack" || o.pair;
        let gap = n(&fx["minGap"]);
        if let Some(tool) = ctx.tool {
            if tool > gap {
                warn.push(tx.tv("gear.warnTool", &[("gap", f(gap)), ("tool", f(tool))]));
            }
        }
        warn.push(tx.t(if o.bore == "key" && wheel { "gear.millNoteKey" } else { "gear.millNote" }));
    }
    (info, warn)
}

/// Fenster öffnen. settings: Werte (Opts in gearGen.ts), ctx: {mill, tool}, done: wird mit {"o": Opts, "r": Ergebnis von
/// geargen::build} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_gear_dialog(texts: &str, settings: &str, ctx: &str, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: Opts = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let ctx: Ctx = serde_json::from_str(ctx).unwrap_or_default();
    let ctx = StoredValue::new(ctx);
    let sig = |v: f64| signal(js_num(v));
    let (z, set_z) = sig(init.teeth);
    let (m, set_m) = sig(init.module);
    let (a, set_a) = sig(init.pressure_angle);
    let (bl, set_bl) = sig(init.backlash);
    let (x, set_x) = sig(init.shift);
    let (bd, set_bd) = sig(init.bore_d);
    let (kw, set_kw) = sig(init.key_w);
    let (kt, set_kt) = sig(init.key_depth);
    let (flat, set_flat) = sig(init.flat);
    let (holes, set_holes) = sig(init.holes);
    let (z2, set_z2) = sig(init.teeth2);
    let (back, set_back) = sig(init.rack_back);
    let (kind, set_kind) = signal(init.kind.clone());
    let (belt, set_belt) = signal(init.belt.clone());
    let (chain, set_chain) = signal(init.chain.clone());
    let (bore, set_bore) = signal(init.bore.clone());
    let (kauto, set_kauto) = signal(init.key_auto);
    let (pair, set_pair) = signal(init.pair);
    let (fl, set_fl) = signal(init.flanges);
    // Grenzen und Vorgaben wie read() / DEF in gearGen.ts
    let read = move || Opts {
        kind: kind.get(),
        belt: belt.get(),
        chain: chain.get(),
        flanges: fl.get(),
        rack_back: num(&back.get(), 6.0, 1.0, 200.0),
        teeth: num(&z.get(), 20.0, 6.0, 300.0).round(),
        module: num(&m.get(), 2.0, 0.2, 50.0),
        pressure_angle: num(&a.get(), 20.0, 10.0, 35.0),
        backlash: num(&bl.get(), 0.1, 0.0, 5.0),
        shift: num(&x.get(), 0.0, -1.0, 1.5),
        bore: bore.get(),
        bore_d: num(&bd.get(), 8.0, 1.0, 500.0),
        key_auto: kauto.get(),
        key_w: num(&kw.get(), 3.0, 0.5, 100.0),
        key_depth: num(&kt.get(), 1.4, 0.2, 50.0),
        flat: num(&flat.get(), 4.5, 0.5, 500.0),
        holes: num(&holes.get(), 0.0, 0.0, 12.0).round(),
        pair: pair.get(),
        teeth2: num(&z2.get(), 40.0, 6.0, 300.0).round(),
    };
    // DIN-Maße in die gesperrten Felder schreiben, damit man sieht, was verwendet wird
    let din = Memo::new(move |_| if bore.get() == "key" && kauto.get() { key_for(num(&bd.get(), 8.0, 1.0, 500.0)) } else { None });
    Effect::new(move |_| {
        if let Some(k) = din.get() {
            set_kw.set(js_num(k.b));
            set_kt.set(js_num(k.t2));
        }
    });
    let result = Memo::new(move |_| {
        let o = read();
        let r = build(&o).ok();
        (o, r)
    });
    let done = StoredValue::new_local(done);
    let place = move || {
        let (o, r) = result.get_untracked();
        let Some(r) = r else { return };
        if !ok_of(&r) {
            return;
        }
        let out = serde_json::json!({ "o": o, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, unit: &'static str, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span><span class="dlg-num">
                <input id=id type="number" min=min step=step prop:value=move || val.get() on:input=move |ev| set.set(event_target_value(&ev)) /><em>{unit}</em>
            </span></label>
        }
    };
    let locked_row = move |id: &'static str, key: &'static str, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span><span class="dlg-num">
                <input id=id type="number" min=if id == "gr-kw" { "0.5" } else { "0.2" } step="0.1" prop:value=move || val.get()
                    prop:disabled=move || din.get().is_some() on:input=move |ev| set.set(event_target_value(&ev)) /><em>"mm"</em>
            </span></label>
        }
    };
    let chk_row = move |id: &'static str, key: &'static str, val: ReadSignal<bool>, set: WriteSignal<bool>| {
        view! {
            <label class="dlg-row" style="cursor:pointer;"><span>{t(key)}</span>
                <input id=id type="checkbox" style="width:auto;" prop:checked=move || val.get() on:change=move |ev| set.set(event_target_checked(&ev)) /></label>
        }
    };
    let sel_row = move |id: &'static str, key: &'static str, opts: Vec<(String, String)>, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span>
                <select id=id style="width:auto;max-width:190px;" prop:value=move || val.get() on:change=move |ev| set.set(event_target_value(&ev))>
                    {opts.into_iter().map(|(v, l)| { let v2 = v.clone(); view! { <option value=v selected=move || val.get() == v2>{l}</option> } }).collect_view()}
                </select>
            </label>
        }
    };
    let list = move |keys: &[&str], prefix: &str| keys.iter().map(|k| (k.to_string(), t(&format!("{prefix}{k}")))).collect::<Vec<_>>();
    let chains: Vec<(String, String)> = CHAINS
        .iter()
        .map(|c| (c.0.to_string(), if c.0 == "bike" { t("gear.chain.bike") } else { format!("{} ({} × {} mm)", c.0, fix(c.1, 3), f(c.2)) }))
        .collect();
    // Felder je Art: eine Gruppe mit mehreren Arten (gr-k-spur gr-k-rack) ist bei jeder davon zu sehen
    let kinds = move |ks: &'static [&'static str]| move || if ks.contains(&kind.get().as_str()) { "" } else { "display:none" };
    let when = move |on: Memo<bool>| move || if on.get() { "" } else { "display:none" };
    let wheel = Memo::new(move |_| kind.get() != "rack" || pair.get());
    let has_bore = Memo::new(move |_| bore.get() != "none");
    let is_key = Memo::new(move |_| bore.get() == "key");
    let is_flat = Memo::new(move |_| bore.get() == "dflat");
    let is_pair = Memo::new(move |_| pair.get());
    let rack = move || kind.get() == "rack";
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="gear-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(800px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("gear.title")}</h3>
                    <div class="dlg-hint">{t("gear.desc")}</div>
                    <div style="display:grid;grid-template-columns:310px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields">
                            {sel_row("gr-kind", "gear.kind", list(&KINDS, "gear.kind."), kind, set_kind)}
                            <div class="gr-k-pulley" style=kinds(&["pulley"])>{sel_row("gr-belt", "gear.belt", list(&BELT_PROFILES, "gear.belt."), belt, set_belt)}</div>
                            <div class="gr-k-sprocket" style=kinds(&["sprocket"])>{sel_row("gr-chain", "gear.chain", chains, chain, set_chain)}</div>
                            <label class="dlg-row"><span id="gr-z-lbl">{move || t(if rack() { "gear.rackTeeth" } else { "gear.teeth" })}</span><span class="dlg-num">
                                <input id="gr-z" type="number" min="6" step="1" prop:value=move || z.get() on:input=move |ev| set_z.set(event_target_value(&ev)) /><em></em>
                            </span></label>
                            <div class="gr-k-spur gr-k-rack" style=kinds(&["spur", "rack"])>
                                {num_row("gr-m", "gear.module", "0.1", "0.2", "mm", m, set_m)}
                                {num_row("gr-a", "gear.angle", "0.5", "10", "°", a, set_a)}
                                {num_row("gr-bl", "gear.backlash", "0.02", "0", "mm", bl, set_bl)}
                            </div>
                            <div class="gr-k-spur" style=kinds(&["spur"])>{num_row("gr-x", "gear.shift", "0.05", "-1", "× m", x, set_x)}</div>
                            <div class="gr-k-rack" style=kinds(&["rack"])>{num_row("gr-back", "gear.rackBack", "0.5", "1", "mm", back, set_back)}</div>
                            <div class="gr-k-pulley" style=kinds(&["pulley"])>{chk_row("gr-fl", "gear.flanges", fl, set_fl)}</div>
                            <div class="gr-k-spur gr-k-rack" style=kinds(&["spur", "rack"])>
                                <label class="dlg-row" style="cursor:pointer;"><span id="gr-pair-lbl">{move || t(if rack() { "gear.pairPinion" } else { "gear.pair" })}</span>
                                    <input id="gr-pair" type="checkbox" style="width:auto;" prop:checked=move || pair.get() on:change=move |ev| set_pair.set(event_target_checked(&ev)) /></label>
                                <div class="gr-only-pair" style=when(is_pair)>{num_row("gr-z2", "gear.teeth2", "1", "6", "", z2, set_z2)}</div>
                            </div>
                            <div class="gr-wheel" style=when(wheel)>
                                {sel_row("gr-bore", "gear.bore", list(&BORE_KINDS, "gear.bore."), bore, set_bore)}
                                <div class="gr-only-bore" style=when(has_bore)>{num_row("gr-d", "gear.boreD", "0.1", "1", "mm", bd, set_bd)}</div>
                                <div class="gr-only-key" style=when(is_key)>
                                    {chk_row("gr-kauto", "gear.keyAuto", kauto, set_kauto)}
                                    {locked_row("gr-kw", "gear.keyW", kw, set_kw)}
                                    {locked_row("gr-kt", "gear.keyDepth", kt, set_kt)}
                                </div>
                                <div class="gr-only-flat" style=when(is_flat)>{num_row("gr-flat", "gear.flat", "0.1", "0.5", "mm", flat, set_flat)}</div>
                                {num_row("gr-holes", "gear.holes", "1", "0", "", holes, set_holes)}
                            </div>
                        </div>
                        <div class="box-prev" style="min-height:300px;">
                            <div id="gr-svg" style="flex:1;display:flex;align-items:center;"
                                inner_html=move || result.get().1.map(|r| preview_svg(&parts_of(&r))).unwrap_or_default()></div>
                            <div id="gr-info" class="dlg-hint">{move || {
                                let (o, r) = result.get();
                                r.map(|r| ctx.with_value(|c| notes(&tx, &o, &r, c)).0.into_iter().map(|s| view! { <div>{s}</div> }).collect_view())
                            }}</div>
                            <div id="gr-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || {
                                let (o, r) = result.get();
                                r.map(|r| ctx.with_value(|c| notes(&tx, &o, &r, c)).1.into_iter().map(|s| view! { <div>{s}</div> }).collect_view())
                            }}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="gr-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="gr-ok" class="btn-primary" prop:disabled=move || !result.get().1.map(|r| ok_of(&r)).unwrap_or(false)
                            on:click=move |_| place()>{format!("✔ {}", t("gear.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
