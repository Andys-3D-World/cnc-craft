//! FORMEN-BIBLIOTHEK ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `openShapeLibraryTs` in
//! src/editor/shapeLibrary.ts (Kennungen, Klassen): Reiter wählen, Form anklicken = einfügen, Größe merken.
//! Formen, Vorschaubilder, Umriss und die Datei zum Einfügen rechnet Rust (src-wasm/shapelib.rs). Das Einlesen der
//! Datei, das Protokoll und das Merken der Größe macht das Fenster (host.insert, host.size). Nichts geht an die Maschine.
use crate::dlg::{self, Texts};
use crate::jsmath::js_num;
use crate::shapecalc::{self, CATS};
use leptos::html::Input;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Init {
    /// gemerkte Breite in mm
    size: f64,
    /// Bett in mm (die Form kommt in die Mitte)
    bed_w: f64,
    bed_h: f64,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Fenster öffnen. host.insert(dateiname, svg, name, breite) liest die Form ein; host.size(breite) merkt die Breite
#[wasm_bindgen]
pub fn open_shape_lib(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let get = |k: &str| -> Result<js_sys::Function, JsValue> { js_sys::Reflect::get(&host, &k.into())?.dyn_into() };
    let insert = StoredValue::new_local(get("insert")?);
    let save_size = StoredValue::new_local(get("size")?);
    let shapes = StoredValue::new(shapecalc::shapes());
    let size = StoredValue::new(if init.size > 0.0 { init.size } else { 50.0 });
    let (bed_w, bed_h) = (init.bed_w, init.bed_h);
    let (cat, set_cat) = signal(CATS[0]);
    let input = NodeRef::<Input>::new();

    // Raster der Formen einer Gruppe (Bilder sind eigene Pfade, Namen maskiert)
    let grid = move |c: &str| {
        shapes.with_value(|all| {
            all.iter()
                .filter(|s| s.cat == c)
                .map(|s| {
                    let name = esc(&t(&format!("sl.{}", s.id)));
                    format!(
                        r#"<button type="button" class="sl-item" data-id="{}" title="{name}">{}<span>{name}</span></button>"#,
                        s.id,
                        shapecalc::shape_svg(&s.d, 46.0)
                    )
                })
                .collect::<String>()
        })
    };
    let pick = move |ev: leptos::ev::MouseEvent| {
        let Some(el) = ev.target().and_then(|x| x.dyn_into::<web_sys::Element>().ok()) else { return };
        let Ok(Some(b)) = el.closest("[data-id]") else { return };
        let Some(id) = b.get_attribute("data-id") else { return };
        let Some(d) = shapes.with_value(|all| all.iter().find(|s| s.id == id).map(|s| s.d.clone())) else { return };
        let w = size.get_value();
        let name = t(&format!("sl.{id}"));
        let svg = shapecalc::shape_file(&d, w, bed_w, bed_h);
        let args = js_sys::Array::of4(&shapecalc::file_name(&name).into(), &svg.into(), &name.into(), &JsValue::from_f64(w));
        insert.with_value(|f| {
            let _ = f.apply(&JsValue::NULL, &args);
        });
        dlg::close();
    };
    let start = js_num(size.get_value());
    dlg::open(move || {
        view! {
            <div id="sl-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:560px;">
                    <h3>"🔷 "{t("sl.title")}</h3>
                    <div class="sl-cats">
                        {CATS.iter().map(|&c| view! {
                            <button type="button" class="sl-cat" class:active=move || cat.get() == c data-cat=c
                                on:click=move |_| set_cat.set(c)>{t(&format!("sl.cat.{c}"))}</button>
                        }).collect_view()}
                    </div>
                    <div class="sl-grid" id="sl-grid" inner_html=move || grid(cat.get()) on:click=pick></div>
                    <label class="prop-row">{t("sl.size")}<input type="number" id="sl-size" min="1" step="1" class="prop-input"
                        value=start node_ref=input
                        on:change=move |_| {
                            let Some(el) = input.get_untracked() else { return };
                            let v = js_sys::parse_float(&el.value());
                            if v > 0.0 {
                                size.set_value(v);
                                save_size.with_value(|f| { let _ = f.call1(&JsValue::NULL, &JsValue::from_f64(v)); });
                            } else {
                                el.set_value(&js_num(size.get_value()));
                            }
                        }/></label>
                    <div class="dlg-hint">{t("sl.hint")}</div>
                    <div class="dlg-buttons"><button id="sl-close" class="btn-secondary" style="margin-left:auto;"
                        on:click=move |_| dlg::close()>{t("dlg.close")}</button></div>
                </div>
            </div>
        }
    })
}
