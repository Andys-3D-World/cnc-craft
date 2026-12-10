//! FENSTER „MAKROS BEARBEITEN“ ALS RUST-OBERFLÄCHE (Schalter „Rust“). Gleiches Fenster wie `openEditorTs` in
//! `src/ui/macroPanel.ts` (Kennungen, Klassen). Rust hält die Zeilen (Name, G-Code, Reihenfolge) bis zum Speichern.
//! Prüfen, Speichern, Sichern und Einlesen bleiben im Fenster: host.save(zeilen) gibt einen Fehlertext zurück (oder "",
//! dann schließt das Fenster selbst), Einlesen und Sichern melden sich über bind zurück. Ausgeführt wird hier nichts.
//! Namen und G-Code kommen nur als Text (value) in die Oberfläche, nie als HTML.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Serialize, Clone)]
struct Raw {
    id: String,
    name: String,
    gcode: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Data {
    rows: Vec<Raw>,
    max: usize,
    name_max: usize,
}
/// was das Fenster nach Einlesen / Sichern schickt
#[derive(Deserialize, Default)]
struct Tell {
    add: Option<Vec<Raw>>,
    error: Option<String>,
}
/// eine Zeile im Fenster: Name und G-Code folgen dem Tippen
#[derive(Clone, Copy)]
struct Row {
    id: StoredValue<String>,
    name: RwSignal<String>,
    gcode: RwSignal<String>,
}
impl Row {
    fn new(r: Raw) -> Row {
        Row {
            id: StoredValue::new(r.id),
            name: RwSignal::new(r.name),
            gcode: RwSignal::new(r.gcode),
        }
    }
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into())
        .ok()?
        .dyn_into()
        .ok()
}

/// Fenster schließen (das Fenster ruft es aus seinem close())
#[wasm_bindgen]
pub fn close_macro_editor() {
    dlg::close();
}

/// Fenster öffnen. texts: macro.* + dlg.cancel (übersetzt), data: {rows, max, nameMax}.
/// host: bind(cb), newId() -> id, save(json) -> Fehlertext, export(json), import(anzahl), close()
#[wasm_bindgen]
pub fn open_macro_editor(texts: &str, data: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let Data {
        rows: first,
        max,
        name_max,
    } = serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| -> JsValue {
        host.try_with_value(|h| {
            js_fn(h, name)
                .and_then(|f| {
                    f.apply(
                        &JsValue::NULL,
                        &args.iter().cloned().collect::<js_sys::Array>(),
                    )
                    .ok()
                })
                .unwrap_or(JsValue::UNDEFINED)
        })
        .unwrap_or(JsValue::UNDEFINED)
    };
    // wie T(key) im bisherigen Fenster: Text in <span data-i18n>
    let ts = move |k: &'static str| view! { <span data-i18n=k>{t(k)}</span> };
    dlg::open(move || {
        let rows = RwSignal::new(first.into_iter().map(Row::new).collect::<Vec<_>>());
        let error = RwSignal::new(String::new());
        let raw = move || -> String {
            let list: Vec<Raw> = rows.with_untracked(|v| {
                v.iter()
                    .map(|r| Raw {
                        id: r.id.get_value(),
                        name: r.name.get_untracked(),
                        gcode: r.gcode.get_untracked(),
                    })
                    .collect()
            });
            serde_json::to_string(&list).unwrap_or_default()
        };
        let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
            let m: Tell = serde_json::from_str(&json).unwrap_or_default();
            if let Some(add) = m.add {
                rows.try_update(|v| v.extend(add.into_iter().map(Row::new)));
            }
            if let Some(e) = m.error {
                error.try_set(e);
            }
        });
        call("bind", &[cb.into_js_value()]);

        let add = move |_| {
            if rows.with_untracked(|v| v.len()) >= max {
                return;
            }
            let id = call("newId", &[]).as_string().unwrap_or_default();
            rows.update(|v| {
                v.push(Row::new(Raw {
                    id: id.clone(),
                    name: String::new(),
                    gcode: String::new(),
                }))
            });
            // neues Namensfeld bekommt den Fokus (wie .focus() im bisherigen Fenster)
            let sel = format!(".macro-row[data-id=\"{id}\"] .macro-name");
            set_timeout(
                move || {
                    if let Some(inp) = document()
                        .query_selector(&sel)
                        .ok()
                        .flatten()
                        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                    {
                        let _ = inp.focus();
                    }
                },
                std::time::Duration::ZERO,
            );
        };
        let row_view = move |r: Row| {
            let id = r.id.get_value();
            let up = move |_| {
                rows.update(|v| {
                    if let Some(i) = v.iter().position(|x| x.id.get_value() == r.id.get_value()) {
                        if i > 0 {
                            v.swap(i - 1, i);
                        }
                    }
                })
            };
            let del = move |_| rows.update(|v| v.retain(|x| x.id.get_value() != r.id.get_value()));
            view! {
                <div class="macro-row" data-id=id>
                    <div class="macro-row-top">
                        <input type="text" class="macro-name prop-input" maxlength=name_max.to_string() placeholder=t("macro.namePh")
                            prop:value=r.name.get_untracked() on:input=move |ev| r.name.set(event_target_value(&ev))/>
                        <button type="button" class="btn-secondary btn-compact" title=t("macro.up") on:click=up>"↑"</button>
                        <button type="button" class="btn-secondary btn-compact" title=t("macro.remove") on:click=del>"✕"</button>
                    </div>
                    <textarea class="macro-code prop-input" rows="3" spellcheck="false" placeholder="G53 G0 Z0\nG53 G0 X0 Y0"
                        prop:value=r.gcode.get_untracked() on:input=move |ev| r.gcode.set(event_target_value(&ev))></textarea>
                </div>
            }
        };
        view! {
            <div id="macro-dialog-overlay" class="dlg-overlay">
                <div class="dlg-box" role="dialog" style="width:520px;">
                    <h3>{ts("macro.edit")}</h3>
                    <div class="dlg-hint">{ts("macro.editHint")}</div>
                    <details class="dlg-hint macro-calc"><summary>{ts("macro.calcTitle")}</summary><div data-i18n="macro.calcHint" style="white-space: pre-line;">{t("macro.calcHint")}</div></details>
                    <div id="macro-rows" class="macro-rows">
                        <For each=move || rows.get() key=|r| r.id.get_value() children=row_view/>
                    </div>
                    <div id="macro-error" class="dlg-hint macro-error">{move || error.get()}</div>
                    <div class="dlg-buttons">
                        <button id="macro-add" class="btn-secondary" on:click=add>"+ "{ts("macro.add")}</button>
                        <button id="macro-import" class="btn-secondary"
                            on:click=move |_| { call("import", &[JsValue::from(rows.with_untracked(|v| v.len()) as u32)]); }>{ts("macro.import")}</button>
                        <button id="macro-export" class="btn-secondary" on:click=move |_| { call("export", &[JsValue::from_str(&raw())]); }>{ts("macro.export")}</button>
                        <span style="flex:1"></span>
                        <button id="macro-cancel" class="btn-secondary" on:click=move |_| { call("close", &[]); }>{ts("dlg.cancel")}</button>
                        <button id="macro-save" class="btn-primary" on:click=move |_| {
                            if let Some(e) = call("save", &[JsValue::from_str(&raw())]).as_string() {
                                if !e.is_empty() {
                                    error.set(e);
                                }
                            }
                        }>{ts("macro.save")}</button>
                    </div>
                </div>
            </div>
        }
    })
}
