//! FALTSCHACHTEL ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/foldBoxGen.ts` (Klassen, Kennungen,
//! Grenzen beim Einlesen, Vorschau, Fehler sperren „Aufs Bett“), Rechnung aus foldbox.rs. Die Laser-Ebenen (Name, Leistung,
//! Tempo) schlägt das Fenster nach und gibt sie mit. „Aufs Bett“ gibt Werte und Ergebnis zurück – das Fenster legt die
//! Schachtel in die Zeichnung und legt die Falz-Ebene an.
use crate::dlg::{self, fix, num, Texts};
use crate::foldbox::{fold_box, FoldBoxOptions};
use leptos::prelude::*;
use serde_json::Value;
use wasm_bindgen::prelude::*;

const STYLES: [&str; 2] = ["tuck", "tray"];
const OUTPUTS: [&str; 2] = ["score", "perforate"];

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
/// Zahl wie String(v) im Fenster (ganze Zahlen ohne „.0“)
fn js(v: &Value) -> String {
    match v {
        Value::Number(x) => x.as_f64().map(|f| if f.fract() == 0.0 && f.abs() < 1e15 { format!("{}", f as i64) } else { format!("{f}") }).unwrap_or_default(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Vorschau wie previewSvg() in foldBoxGen.ts
fn preview_svg(r: &Value, perforated: bool) -> String {
    let (w, h) = (n(&r["w"]), n(&r["h"]));
    let pad = w.max(h) * 0.02 + 1.0;
    let sw = w.max(h) / 450.0;
    let x = |v: f64| format!("{:.2}", v + pad);
    let y = |v: f64| format!("{:.2}", h - v + pad);
    let ring = |pts: &Value| {
        let mut s = String::new();
        for (i, q) in pts.as_array().into_iter().flatten().enumerate() {
            s.push_str(&format!("{}{},{}", if i > 0 { "L" } else { "M" }, x(n(&q[0])), y(n(&q[1]))));
        }
        s.push('Z');
        s
    };
    let holes: String = r["holes"].as_array().into_iter().flatten().map(|hh| ring(hh)).collect();
    let body = format!(r##"<path d="{}{}" fill="rgba(201,138,75,0.22)" fill-rule="evenodd" stroke="#ff6b5e" stroke-width="{:.2}"/>"##, ring(&r["outline"]), holes, sw);
    let lines: String = r[if perforated { "dashes" } else { "folds" }].as_array().into_iter().flatten().map(|l| {
        format!("M{},{}L{},{}", x(n(&l[0][0])), y(n(&l[0][1])), x(n(&l[1][0])), y(n(&l[1][1])))
    }).collect();
    let dash = if perforated { String::new() } else { format!(r#" stroke-dasharray="{:.2} {:.2}""#, sw * 5.0, sw * 3.0) };
    format!(
        r##"<svg viewBox="0 0 {:.2} {:.2}" style="width:100%;height:340px;">{body}<path d="{lines}" fill="none" stroke="#5aa9ff" stroke-width="{:.2}"{dash}/></svg>"##,
        w + 2.0 * pad, h + 2.0 * pad, sw * 1.2
    )
}

/// Fenster öffnen. settings: Werte (FoldBoxOptions), mode: "laser" | "mill" | "plasma", bed: Bettgröße in mm,
/// layers: {"score": {name, power, speed}, "perf": {...}, "cutPower": Zahl|null} (nur Laser), done: wird mit
/// {"o": FoldBoxOptions, "r": Ergebnis von foldbox::fold_box} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_fold_box_dialog(texts: &str, settings: &str, mode: &str, bed_w: f64, bed_h: f64, layers: &str, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: FoldBoxOptions = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let lay: Value = serde_json::from_str(layers).unwrap_or(Value::Null);
    let lay = StoredValue::new(lay);
    let laser = mode == "laser";
    let plasma = mode == "plasma";
    let mode_hint = if laser { None } else { Some(t(if plasma { "fold.modePlasma" } else { "fold.modeMill" })) };
    let sig = |v: f64| signal(v.to_string());
    let (w, set_w) = sig(init.width);
    let (d, set_d) = sig(init.depth);
    let (h, set_h) = sig(init.height);
    let (th, set_th) = sig(init.thickness);
    let (flap, set_flap) = sig(init.flap);
    let (cl, set_cl) = sig(init.clearance);
    let (ww, set_ww) = sig(init.window_w);
    let (wh, set_wh) = sig(init.window_h);
    let (hang, set_hang) = sig(init.hang_d);
    let (style, set_style) = signal(init.style.clone());
    let (size, set_size) = signal(if init.outside { "out".to_string() } else { "in".to_string() });
    let (out, set_out) = signal(init.fold_out.clone());
    let (lock, set_lock) = signal(init.lock);
    // wie read() in foldBoxGen.ts: keine Zahl = 0, sonst 0 … Höchstwert
    let read = move || FoldBoxOptions {
        style: style.get(),
        width: num(&w.get(), 0.0, 0.0, 5000.0),
        depth: num(&d.get(), 0.0, 0.0, 5000.0),
        height: num(&h.get(), 0.0, 0.0, 5000.0),
        outside: size.get() == "out",
        thickness: num(&th.get(), 0.0, 0.0, 100.0),
        flap: num(&flap.get(), 0.0, 0.0, 5000.0),
        clearance: num(&cl.get(), 0.0, 0.0, 2.0),
        lock: lock.get(),
        window_w: num(&ww.get(), 0.0, 0.0, 5000.0),
        window_h: num(&wh.get(), 0.0, 0.0, 5000.0),
        hang_d: num(&hang.get(), 0.0, 0.0, 500.0),
        fold_out: out.get(),
    };
    let result = Memo::new(move |_| {
        let o = read();
        let r = fold_box(&o).ok();
        (o, r)
    });
    let msg = move |m: &Value| {
        let vars: Vec<(String, String)> = m["vars"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), js(v))).collect()).unwrap_or_default();
        let refs: Vec<(&str, String)> = vars.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        tx.tv(m["key"].as_str().unwrap_or(""), &refs)
    };
    let errors = move || result.get().1.map(|r| r["errors"].as_array().map(|a| !a.is_empty()).unwrap_or(false)).unwrap_or(true);
    let done = StoredValue::new_local(done);
    let place = move || {
        let (o, r) = result.get_untracked();
        let Some(r) = r else { return };
        if r["errors"].as_array().map(|a| !a.is_empty()).unwrap_or(true) || plasma {
            return;
        }
        let out = serde_json::json!({ "o": o, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span><span class="dlg-num">
                <input id=id type="number" min=min step=step prop:value=move || val.get() on:input=move |ev| set.set(event_target_value(&ev)) /><em>"mm"</em>
            </span></label>
        }
    };
    let sel_row = move |id: &'static str, key: &'static str, opts: Vec<(&'static str, String)>, val: ReadSignal<String>, set: WriteSignal<String>, disabled: bool| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span>
                <select id=id style="width:auto;max-width:190px;" disabled=disabled prop:value=move || val.get() on:change=move |ev| set.set(event_target_value(&ev))>
                    {opts.into_iter().map(|(v, l)| view! { <option value=v selected=move || val.get() == v>{l}</option> }).collect_view()}
                </select>
            </label>
        }
    };
    let icon = t("_icon");
    let desc = t("fold.desc");
    dlg::open(move || {
        view! {
            <div id="foldbox-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(900px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("fold.title")}</h3>
                    // eigene Übersetzung (Sprachpakete erlauben nur <b> und <br>)
                    <div class="dlg-hint" inner_html=desc.clone()></div>
                    {mode_hint.clone().map(|s| view! { <div class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{s}</div> })}
                    <div style="display:grid;grid-template-columns:320px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields" style="max-height:62vh;overflow:auto;">
                            {sel_row("fb-style", "fold.style", STYLES.iter().map(|k| (*k, t(&format!("fold.style.{k}")))).collect(), style, set_style, false)}
                            {sel_row("fb-size", "fold.sizeMode", vec![("in", t("fold.inside")), ("out", t("fold.outside"))], size, set_size, false)}
                            {num_row("fb-w", "fold.width", "1", "1", w, set_w)}
                            {num_row("fb-d", "fold.depth", "1", "1", d, set_d)}
                            {num_row("fb-h", "fold.height", "1", "1", h, set_h)}
                            {num_row("fb-t", "fold.thickness", "0.05", "0.1", th, set_th)}
                            {num_row("fb-flap", "fold.flap", "1", "1", flap, set_flap)}
                            {num_row("fb-cl", "fold.clearance", "0.05", "0", cl, set_cl)}
                            <label class="dlg-row" style="cursor:pointer;" title=t("fold.lockTip")><span>{t("fold.lock")}</span>
                                <input id="fb-lock" type="checkbox" style="width:auto;" prop:checked=move || lock.get() on:change=move |ev| set_lock.set(event_target_checked(&ev)) /></label>
                            {num_row("fb-win-w", "fold.windowW", "1", "0", ww, set_ww)}
                            {num_row("fb-win-h", "fold.windowH", "1", "0", wh, set_wh)}
                            {num_row("fb-hang", "fold.hang", "0.5", "0", hang, set_hang)}
                            {sel_row("fb-out", "fold.foldOut", OUTPUTS.iter().map(|k| (*k, t(&format!("fold.foldOut.{k}")))).collect(), out, set_out, !laser)}
                        </div>
                        <div class="box-prev" style="min-height:340px;">
                            <div id="fb-svg" style="flex:1;display:flex;align-items:center;" inner_html=move || {
                                let (o, r) = result.get();
                                match r { Some(r) if !errors() => preview_svg(&r, laser && o.fold_out == "perforate"), _ => String::new() }
                            }></div>
                            <div class="dlg-hint"><span style="color:#ff6b5e;">"━"</span>{format!(" {} \u{a0} ", t("fold.legendCut"))}<span style="color:#5aa9ff;">"╌"</span>{format!(" {}", t("fold.legendFold"))}</div>
                            <div id="fb-info" class="dlg-hint">{move || {
                                let (o, r) = result.get();
                                let mut lines: Vec<String> = vec![];
                                if let Some(r) = r.filter(|_| !errors()) {
                                    lines.push(tx.tv("fold.info", &[("w", fix(n(&r["w"]), 0)), ("h", fix(n(&r["h"]), 0)), ("iw", fix(n(&r["inner"]["w"]), 1)), ("id", fix(n(&r["inner"]["d"]), 1)),
                                        ("ih", fix(n(&r["inner"]["h"]), 1)), ("ow", fix(n(&r["outer"]["w"]), 1)), ("od", fix(n(&r["outer"]["d"]), 1)), ("oh", fix(n(&r["outer"]["h"]), 1)),
                                        ("tuck", fix(n(&r["lengths"]["tuck"]), 1))]));
                                    lines.push(t(&format!("fold.how.{}", o.style)));
                                    if laser {
                                        let perf = o.fold_out == "perforate";
                                        let l = lay.with_value(|v| v[if perf { "perf" } else { "score" }].clone());
                                        lines.push(tx.tv(if perf { "fold.infoPerf" } else { "fold.infoLayer" }, &[("name", l["name"].as_str().unwrap_or("").to_string()), ("p", fix(n(&l["power"]), 1)), ("f", fix(n(&l["speed"]), 0))]));
                                    }
                                }
                                lines.into_iter().map(|s| view! { <div>{s}</div> }).collect_view()
                            }}</div>
                            <div id="fb-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || {
                                let (o, r) = result.get();
                                let mut warn: Vec<String> = vec![];
                                if let Some(r) = r {
                                    if errors() {
                                        warn = r["errors"].as_array().into_iter().flatten().map(|m| msg(m)).collect();
                                    } else {
                                        warn = r["warnings"].as_array().into_iter().flatten().map(|m| msg(m)).collect();
                                        if n(&r["w"]) > bed_w + 1e-6 || n(&r["h"]) > bed_h + 1e-6 {
                                            warn.push(tx.tv("fold.warnBed", &[("w", fix(bed_w, 0)), ("h", fix(bed_h, 0))]));
                                        }
                                        if laser {
                                            let perf = o.fold_out == "perforate";
                                            let (l, cut) = lay.with_value(|v| (v[if perf { "perf" } else { "score" }].clone(), v["cutPower"].as_f64()));
                                            let power = n(&l["power"]);
                                            if !perf {
                                                if let Some(cp) = cut {
                                                    if power >= cp * 0.5 {
                                                        warn.push(tx.tv("fold.warnPower", &[("name", l["name"].as_str().unwrap_or("").to_string()), ("p", fix(power, 1)), ("cut", fix(cp, 1))]));
                                                    }
                                                }
                                            } else {
                                                warn.push(t("fold.warnPerf"));
                                            }
                                        }
                                    }
                                }
                                warn.into_iter().map(|s| view! { <div>{s}</div> }).collect_view()
                            }}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="fb-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="fb-ok" class="btn-primary" prop:disabled=move || errors() || plasma on:click=move |_| place()>{format!("✔ {}", t("fold.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
