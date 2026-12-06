//! LASER-TESTKARTE ABLESEN ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `openTestCardReadTs` in
//! src/editor/testCardRead.ts (Kennungen, Klassen): bestes Feld anklicken, Werte als eigene Vorlage speichern,
//! Schnittbreite und Versatz hin/zurück übernehmen (mit Rückfrage).
//! Die Felder liest Rust aus den Formen der Karte, Name und Werte der Vorlage und den Versatz-Text rechnet Rust
//! (src-wasm/tcread.rs, hier als `tcread`). Speichern und Protokoll macht das Fenster: host.save(name, vorlage),
//! host.kerf(k), host.scan(punkte, text). Nichts geht an die Maschine.
use crate::dlg::{self, Texts};
use crate::jsmath::js_num;
use crate::tcread::{self, ReadCell};
use leptos::html::Input;
use leptos::prelude::*;
use wasm_bindgen::prelude::*;

/// Gewählte Felder: (Schlüssel, Nummer). Schlüssel = Zeile bei „je Zeile“, sonst 0. Reihenfolge wie Map in JavaScript
type Sel = RwSignal<Vec<(f64, usize)>>;

fn pick_cell(sel: Sel, cells: &[ReadCell], i: usize, per_row: bool) {
    let key = if per_row { cells[i].r } else { 0.0 };
    sel.update(|s| match s.iter().position(|(k, _)| *k == key) {
        Some(p) if s[p].1 == i => {
            s.remove(p);
        }
        Some(p) => s[p].1 = i,
        None => s.push((key, i)),
    });
}
fn picked(sel: Sel, cells: &StoredValue<Vec<ReadCell>>) -> Vec<ReadCell> {
    let s = sel.get_untracked();
    cells.with_value(|c| s.iter().map(|&(_, i)| c[i].clone()).collect())
}

/// Tabelle zum Anklicken (wie pickTable): Zeilen in der Reihenfolge ihres ersten Felds, Kopf vom ersten Feld
fn table(cells: StoredValue<Vec<ReadCell>>, kind: &'static str, per_row: bool, sel: Sel, on_pick: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    let all = cells.get_value();
    let mut rows: Vec<f64> = vec![];
    for c in &all {
        if !rows.contains(&c.r) {
            rows.push(c.r);
        }
    }
    let rows = rows
        .into_iter()
        .map(|r| {
            let idx: Vec<usize> = (0..all.len()).filter(|&i| all[i].r == r).collect();
            let head = tcread::label(kind, &all[idx[0]]).1;
            let btns = idx
                .into_iter()
                .map(|i| {
                    let c = &all[i];
                    let (text, _, tint) = tcread::label(kind, c);
                    view! {
                        <button type="button" class="tc-cell" class:on=move || sel.with(|s| s.iter().any(|&(_, j)| j == i))
                            data-r=js_num(c.r) data-c=js_num(c.c) style=format!("--a:{tint}")
                            on:click=move |_| { cells.with_value(|c| pick_cell(sel, c, i, per_row)); on_pick(); }>{text}</button>
                    }
                })
                .collect_view();
            view! {
                <div class="tc-row">
                    {(!head.is_empty()).then(|| view! { <span class="tc-head">{head.clone()}</span> })}
                    {btns}
                </div>
            }
        })
        .collect_view();
    view! { <div class="tc-table">{rows}</div> }
}

/// Wert eines Felds als UTF-16 (auch ein halbes Emoji bleibt erhalten)
fn value16(el: &web_sys::HtmlInputElement) -> Vec<u16> {
    js_sys::Reflect::get(el, &"value".into()).ok().and_then(|v| v.dyn_into::<js_sys::JsString>().ok()).map(|s| s.iter().collect()).unwrap_or_default()
}

/// Fenster öffnen. shapes: die Formen der Karte (Rust liest nur cardCell und laserOverride); material und thickness so,
/// wie sie in den Einstellungen der Karte stehen (beliebige Werte)
#[wasm_bindgen]
pub fn open_test_card_read(texts: &str, shapes: JsValue, material: JsValue, thickness: JsValue, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    // wie s?.cardCell / s?.laserOverride im Fenster (fehlt etwas: fällt weg)
    let cards: Vec<serde_json::Value> = js_sys::Array::from(&shapes)
        .iter()
        .map(|s| {
            let mut m = serde_json::Map::new();
            for k in ["cardCell", "laserOverride"] {
                if let Some(v) = crate::jsval::field(&s, k) {
                    m.insert(k.into(), v);
                }
            }
            serde_json::Value::Object(m)
        })
        .collect();
    let get = |k: &str| -> Result<js_sys::Function, JsValue> { js_sys::Reflect::get(&host, &k.into())?.dyn_into() };
    let save_fn = StoredValue::new_local(get("save")?);
    let kerf_fn = StoredValue::new_local(get("kerf")?);
    let scan_fn = StoredValue::new_local(get("scan")?);
    // wie: typeof material === "string" ? material.slice(0, 60) : ""; Number.isFinite(thickness) ? thickness : 0
    let material: js_sys::JsString = material.dyn_into::<js_sys::JsString>().map(|s| s.slice(0, 60)).unwrap_or_else(|_| "".into());
    let thickness = thickness.as_f64().filter(|v| v.is_finite()).unwrap_or(0.0);

    let read = |p: &str| tcread::read_cells(&cards, p);
    let engrave = read("engrave");
    let iv = read("interval");
    let cut = read("cut");
    let kerf: Vec<ReadCell> = read("kerf").into_iter().filter(|c| c.v.is_some()).collect();
    let scan: Vec<ReadCell> = read("scan").into_iter().filter(|c| c.scan_mm.is_some()).collect();

    let mat_in = NodeRef::<Input>::new();
    let th_in = NodeRef::<Input>::new();
    // wie th(): parseFloat, nur endlich und ≥ 0
    let th = move || {
        let v = th_in.get_untracked().map_or(f64::NAN, |el| js_sys::parse_float(&el.value()));
        if v.is_finite() && v >= 0.0 {
            v
        } else {
            0.0
        }
    };
    let mat16 = move || mat_in.get_untracked().map(|el| value16(&el)).unwrap_or_default();
    let js16 = |u: &[u16]| JsValue::from(js_sys::JsString::from_char_code(u));
    let confirm = |msg: &str| web_sys::window().and_then(|w| w.confirm_with_message(msg).ok()).unwrap_or(false);

    // ---- Raster: Leistung × Geschwindigkeit -> eigene Vorlage (beim Gravieren mit Linienabstand als Zusatz) ----
    let iv_sel: Sel = RwSignal::new(vec![]);
    let iv_cells = StoredValue::new(iv);
    let grid_section = move |panel: &'static str, cells: Vec<ReadCell>, with_iv: bool| {
        let cells = StoredValue::new(cells);
        let sel: Sel = RwSignal::new(vec![]);
        let done = RwSignal::new(false);
        let save = move |_| {
            let Some(cell) = picked(sel, &cells).into_iter().next() else { return };
            let kind16: Vec<u16> = t(&format!("tcard.kind.{panel}")).encode_utf16().collect();
            let name = tcread::preset_name(&mat16(), th(), &kind16, &cell);
            let iv_pick = if with_iv { picked(iv_sel, &iv_cells).into_iter().next() } else { None };
            // wie presetFromCell – gleiche Reihenfolge der Felder
            let o = js_sys::Object::new();
            let set = |k: &str, v: JsValue| {
                let _ = js_sys::Reflect::set(&o, &k.into(), &v);
            };
            let n = JsValue::from_f64;
            set("name", js16(&name));
            set("mode", (if panel == "engrave" { "fill" } else { "line" }).into());
            set("power", n(cell.power));
            set("speed", n(cell.speed));
            set("fillPower", n(cell.power));
            set("fillSpeed", n(cell.speed));
            set("passes", n(1.0));
            set("interval", n(tcread::preset_interval(&cell, iv_pick.as_ref())));
            set("angle", n(0.0));
            set("air", JsValue::from_bool(cell.air));
            set("leadIn", n(0.0));
            set("material", js16(&tcread::preset_material(&mat16())));
            set("thickness", n(th()));
            set("notes", t("tcard.presetNote").into());
            save_fn.with_value(|f| {
                let _ = f.call2(&JsValue::NULL, &js16(&name), &o);
            });
            done.set(true);
        };
        view! {
            <div class="tc-read-sect">
                <div class="tc-sect">{t(&format!("tcard.p.{panel}"))}</div>
                {table(cells, "grid", false, sel, move || done.set(false))}
                {(with_iv && iv_cells.with_value(|c| !c.is_empty())).then(|| view! {
                    <div class="dlg-hint">{t("tcard.pickInterval")}</div>
                    {table(iv_cells, "interval", false, iv_sel, || {})}
                })}
                <button type="button" class="btn-secondary btn-compact"
                    disabled=move || done.get() || sel.with(|s| s.is_empty()) on:click=save>
                    {move || if done.get() { format!("✔ {}", t("tcard.savedShort")) } else { format!("💾 {}", t("tcard.saveBest")) }}
                </button>
            </div>
        }
    };
    // ---- Schnittbreite / Versatz: Wert übernehmen nach Rückfrage ----
    let use_section = move |panel: &'static str, cells: Vec<ReadCell>| {
        let per_row = panel == "scan";
        let cells = StoredValue::new(cells);
        let sel: Sel = RwSignal::new(vec![]);
        let done = RwSignal::new(false);
        let apply = move |_| {
            let p = picked(sel, &cells);
            if per_row {
                let points: Vec<(f64, f64)> = p.iter().filter_map(|c| Some((c.speed, c.scan_mm?))).collect();
                let list = tcread::format_scan_text(&points);
                if points.is_empty() || !confirm(&tx.tv("tcard.confirmScan", &[("list", list.clone())])) {
                    return;
                }
                let arr = js_sys::Array::new();
                for (speed, mm) in points {
                    let o = js_sys::Object::new();
                    let _ = js_sys::Reflect::set(&o, &"speed".into(), &JsValue::from_f64(speed));
                    let _ = js_sys::Reflect::set(&o, &"mm".into(), &JsValue::from_f64(mm));
                    arr.push(&o);
                }
                scan_fn.with_value(|f| {
                    let _ = f.call2(&JsValue::NULL, &arr, &list.into());
                });
            } else {
                let Some(k) = p.first().and_then(|c| c.v) else { return };
                if !confirm(&tx.tv("tcard.confirmKerf", &[("k", js_num(k))])) {
                    return;
                }
                kerf_fn.with_value(|f| {
                    let _ = f.call1(&JsValue::NULL, &JsValue::from_f64(k));
                });
            }
            done.set(true);
        };
        let label = if per_row { t("tcard.useScan") } else { t("tcard.useKerf") };
        view! {
            <div class="tc-read-sect">
                <div class="tc-sect">{t(&format!("tcard.p.{panel}"))}</div>
                {table(cells, panel, per_row, sel, move || done.set(false))}
                <button type="button" class="btn-secondary btn-compact"
                    disabled=move || done.get() || sel.with(|s| s.is_empty()) on:click=apply>{format!("✔ {label}")}</button>
            </div>
        }
    };

    let nothing = engrave.is_empty() && cut.is_empty() && kerf.is_empty() && scan.is_empty();
    let th_start = js_num(thickness);
    dlg::open(move || {
        let body = view! {
            {(!engrave.is_empty()).then(|| grid_section("engrave", engrave, true))}
            {(!cut.is_empty()).then(|| grid_section("cut", cut, false))}
            {(!kerf.is_empty()).then(|| use_section("kerf", kerf))}
            {(!scan.is_empty()).then(|| use_section("scan", scan))}
            {nothing.then(|| view! { <div class="dlg-hint">{t("tcard.nothing")}</div> })}
        };
        view! {
            <div id="tc-read-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:680px;">
                    <h3>"🔍 "{t("tcard.readTitle")}</h3>
                    <div class="dlg-hint">{t("tcard.readDesc")}</div>
                    <label class="dlg-row"><span>{t("tcard.material")}</span><input id="tcr-material" type="text" maxlength="60"
                        style="width:200px;" node_ref=mat_in/></label>
                    <label class="dlg-row"><span>{t("tcard.thickness")}</span><span class="dlg-num"><input id="tcr-thickness"
                        type="number" step="0.5" min="0" value=th_start node_ref=th_in/><em>"mm"</em></span></label>
                    <div id="tcr-body">{body}</div>
                    <details class="tc-help"><summary>{t("tcard.helpTitle")}</summary><ul class="tc-help-list">
                        {(1..=6).map(|i| view! { <li>{t(&format!("tcard.help.{i}"))}</li> }).collect_view()}
                    </ul></details>
                    <div class="dlg-buttons"><button id="tcr-close" class="btn-primary" on:click=move |_| dlg::close()>{t("tcard.close")}</button></div>
                </div>
            </div>
        }
    })?;
    // Material als Attribut wie im Fenster (value="…"); als JavaScript-Text, damit nichts verloren geht
    if let Some(el) = mat_in.get_untracked() {
        let set: js_sys::Function = js_sys::Reflect::get(&el, &"setAttribute".into())?.dyn_into()?;
        set.call2(&el, &"value".into(), &material)?;
    }
    Ok(())
}
