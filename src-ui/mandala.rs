//! MANDALA-GENERATOR ALS RUST-FENSTER (Weg A, Probestück für die Dialoge; Schalter „Rust“ in der Werkzeugleiste).
//!
//! Gleiches Fenster wie `src/editor/mandalaGen.ts` (gleiche Klassen, gleiche Kennungen, gleiche Grenzen beim Einlesen),
//! aber Felder, Vorschau und Rechnung in Rust (Leptos; die Geometrie aus generators.rs wie überall). Die Texte kommen
//! fertig übersetzt aus dem Fenster. „Erstellen“ gibt Werte und Ergebnis an das Fenster zurück – das setzt die Formen
//! in die Zeichnung (die Zeichnung selbst liegt noch im TypeScript). Nur Zeichnen – nichts geht an die Maschine.
use crate::generators::{mandala, Mandala, MandalaOptions, Pt};
use crate::dlg::bind;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const EDGES: [&str; 5] = ["round", "wavy", "petals", "zigzag", "lace"];
const CENTERS: [&str; 5] = ["hole", "flower", "none", "star", "dots"];
const STYLES: [&str; 11] = ["mixed", "petal", "drop", "circle", "diamond", "arch", "spike", "onion", "hourglass", "capsule", "fan"];

/// Werte des Fensters (wie Opts in mandalaGen.ts)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Opts {
    pub d: f64,
    pub n: f64,
    pub rings: f64,
    pub web: f64,
    pub edge: String,
    pub center: String,
    pub seed: f64,
    pub engrave: bool,
    pub motif: String,
}

thread_local! {
    /// das offene Fenster (zum Schließen: Leptos räumt auf, wenn der Griff fällt)
    static OPEN: RefCell<Option<(Box<dyn std::any::Any>, web_sys::Element)>> = const { RefCell::new(None) };
}

fn close() {
    // erst nach dem laufenden Ereignis abbauen (der Klick gehört noch zum Fenster)
    set_timeout(
        || {
            if let Some((handle, el)) = OPEN.with(|o| o.borrow_mut().take()) {
                drop(handle);
                el.remove();
            }
        },
        std::time::Duration::ZERO,
    );
}

/// Pfad eines Rings für die Vorschau (y nach oben → im SVG nach unten), wie ring() in mandalaGen.ts
fn ring(pts: &[Pt]) -> String {
    let mut s = String::with_capacity(pts.len() * 16);
    for (k, q) in pts.iter().enumerate() {
        s.push_str(&format!("{}{:.2},{:.2}", if k == 0 { "M" } else { "L" }, q.x, -q.y));
    }
    s.push('Z');
    s
}

/// Mandala-Fenster öffnen. texts: übersetzte Texte (Schlüssel → Text, dazu "_icon"), settings: gespeicherte Werte (Opts),
/// done: wird mit {"o": Opts, "r": Mandala} gerufen (Erstellen) – bei Abbrechen nicht
#[wasm_bindgen]
pub fn open_mandala_dialog(texts: &str, settings: &str, done: js_sys::Function) -> Result<(), JsValue> {
    OPEN.with(|o| {
        if let Some((h, el)) = o.borrow_mut().take() {
            drop(h);
            el.remove();
        }
    });
    let tx: HashMap<String, String> = serde_json::from_str(texts).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let o: Opts = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let tr = move |k: &str| tx.get(k).cloned().unwrap_or_else(|| k.to_string());
    let tr = StoredValue::new(tr);
    let t = move |k: &str| tr.with_value(|f| f(k));

    let doc = document();
    let host = doc.create_element("div")?;
    doc.body().ok_or("no body")?.append_child(&host)?;
    let host_html: web_sys::HtmlElement = host.clone().dyn_into()?;

    // Eingaben als Text (wie die Felder), gelesen mit denselben Grenzen wie read() in mandalaGen.ts
    let (d, set_d) = signal(o.d.to_string());
    let (n, set_n) = signal(o.n.to_string());
    let (rings, set_rings) = signal(o.rings.to_string());
    let (web, set_web) = signal(o.web.to_string());
    let (motif, set_motif) = signal(if STYLES.contains(&o.motif.as_str()) { o.motif.clone() } else { "mixed".into() });
    let (edge, set_edge) = signal(o.edge.clone());
    let (center, set_center) = signal(o.center.clone());
    let (engrave, set_engrave) = signal(o.engrave);
    let (seed, set_seed) = signal(o.seed);
    let start = o.clone();
    let read = move || -> Opts {
        let num = |s: String, def: f64, lo: f64, hi: f64| match s.trim().parse::<f64>() {
            Ok(v) if v.is_finite() => v.max(lo).min(hi),
            _ => def,
        };
        Opts {
            d: num(d.get(), start.d, 20.0, 2000.0),
            n: num(n.get(), start.n, 3.0, 36.0).round(),
            rings: num(rings.get(), start.rings, 1.0, 8.0).round(),
            web: num(web.get(), start.web, 0.3, 20.0),
            edge: edge.get(),
            center: center.get(),
            seed: seed.get(),
            engrave: engrave.get(),
            motif: motif.get(),
        }
    };
    let result = Memo::new(move |_| {
        let m = read();
        let r = mandala(&MandalaOptions { d: m.d, n: m.n, rings: m.rings, web: m.web, edge: m.edge.clone(), center: m.center.clone(), seed: m.seed, motif: Some(m.motif.clone()) });
        (m, r)
    });
    let done = StoredValue::new_local(done);
    let create = move || {
        let (m, r): (Opts, Mandala) = result.get_untracked();
        let out = serde_json::json!({ "o": m, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        close();
    };

    let num_row = move |id: &'static str, key: &'static str, val: ReadSignal<String>, set: WriteSignal<String>, step: &'static str, min: &'static str| {
        view! {
            <label class="prop-row">{t(key)}
                <input id=id type="number" step=step min=min class="prop-input" use:bind=val
                    on:input=move |ev| set.set(event_target_value(&ev)) />
            </label>
        }
    };
    let sel_row = move |id: &'static str, key: &'static str, list: &'static [&'static str], prefix: &'static str, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="prop-row">{t(key)}
                <select id=id class="prop-input" style="width:auto;" prop:value=move || val.get() on:change=move |ev| set.set(event_target_value(&ev))>
                    {list.iter().map(|k| view! { <option value=*k selected=move || val.get() == *k>{t(&format!("{prefix}{k}"))}</option> }).collect_view()}
                </select>
            </label>
        }
    };
    let icon = t("_icon");
    let view = move || {
        view! {
            <div id="mandala-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| {
                    ev.stop_propagation();
                    match ev.key().as_str() { "Escape" => close(), "Enter" => create(), _ => {} }
                }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { close(); } }>
                <div class="dlg-box" role="dialog" style="width:560px;">
                    <h3><span inner_html=icon.clone()></span>{t("mand.title")}</h3>
                    <div class="dlg-hint">{t("mand.desc")}</div>
                    <div class="box-grid">
                        <div class="box-fields">
                            {num_row("mand-d", "mand.d", d, set_d, "5", "20")}
                            {num_row("mand-n", "mand.n", n, set_n, "1", "3")}
                            {num_row("mand-rings", "mand.rings", rings, set_rings, "1", "1")}
                            {num_row("mand-web", "mand.web", web, set_web, "0.1", "0.3")}
                            {sel_row("mand-motif", "mand.motif", &STYLES, "mand.motif.", motif, set_motif)}
                            {sel_row("mand-edge", "mand.edge", &EDGES, "mand.edge.", edge, set_edge)}
                            {sel_row("mand-center", "mand.center", &CENTERS, "mand.center.", center, set_center)}
                            <label class="prop-row" style="cursor:pointer;"><span>{t("mand.engrave")}</span>
                                <input id="mand-engrave" type="checkbox" style="width:auto;" prop:checked=move || engrave.get()
                                    on:change=move |ev| set_engrave.set(event_target_checked(&ev)) /></label>
                            <button id="mand-dice" class="btn-secondary" type="button" style="width:100%;margin-top:6px;"
                                on:click=move |_| set_seed.set(1.0 + (js_sys::Math::random() * 99999.0).floor())>
                                {format!("🎲 {}", t("mand.dice"))}
                            </button>
                        </div>
                        <div class="box-prev">
                            {move || {
                                let (m, r) = result.get();
                                let rr = m.d / 2.0;
                                let vb = format!("{} {} {} {}", -rr - 2.0, -rr - 2.0, m.d + 4.0, m.d + 4.0);
                                let holes: String = r.holes.iter().map(|h| ring(h)).collect();
                                if m.engrave {
                                    view! { <svg id="mand-svg" viewBox=vb><path d=ring(&r.outer) class="box-panel"/><path d=holes class="box-cut"/></svg> }.into_any()
                                } else {
                                    view! { <svg id="mand-svg" viewBox=vb><path d=format!("{}{}", ring(&r.outer), holes) fill-rule="evenodd" class="box-panel"/></svg> }.into_any()
                                }
                            }}
                            <div id="mand-info" class="dlg-hint">{move || {
                                let (m, r) = result.get();
                                t("mand.info").replace("{n}", &r.holes.len().to_string()).replace("{d}", &m.d.to_string()).replace("{s}", &m.seed.to_string())
                            }}</div>
                        </div>
                    </div>
                    <div class="dlg-hint">{t("mand.hint")}</div>
                    <div class="dlg-buttons">
                        <button id="mand-cancel" class="btn-secondary" on:click=move |_| close()>{t("dlg.cancel")}</button>
                        <button id="mand-ok" class="btn-primary" on:click=move |_| create()>{format!("✔ {}", t("mand.create"))}</button>
                    </div>
                </div>
            </div>
        }
    };
    let handle = leptos::mount::mount_to(host_html, view);
    OPEN.with(|o| *o.borrow_mut() = Some((Box::new(handle), host)));
    Ok(())
}
