//! PRÜF-LAUF IN DER STEUERUNG (`$C`, src-tauri/src/checkmode.rs) – Ergebnis zeigen: eine Zeile in der Konsole und ein
//! Fenster mit allen Fehlern (Zeile, Text der Zeile, Fehler). Ein Klick auf einen Fehler öffnet die Simulation des Jobs
//! an dieser Zeile. Text vom Board und aus der Datei steht nur als Text im Fenster (Leptos setzt ihn als Textknoten).
use crate::dlg::{self, tr};
use crate::fixw::{arr, get, js_str, num, obj};
use js_sys::Reflect;
use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const SLOT: &str = "chkrun";

/// Ein gefundener Fehler, schon mit der Zeilennummer im geladenen Job (0-basiert)
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub line: usize,
    pub code: i64,
    pub text: String,
}

/// gesendete Zeile → Zeile im geladenen Job (Bohrzyklen und Höhenkarte ändern die Zeilen, `sentOrigin` kennt die Zuordnung)
pub fn origin_of(idx: usize, origin: Option<&[f64]>) -> usize {
    match origin.and_then(|o| o.get(idx)) {
        Some(v) if v.is_finite() && *v >= 0.0 => *v as usize,
        _ => idx,
    }
}

/// Kurzfassung für die Konsole: Schlüssel und Zahl
pub fn verdict(aborted: bool, count: usize) -> &'static str {
    match (aborted, count) {
        (true, _) => "chk.aborted",
        (false, 0) => "chk.ok",
        (false, _) => "chk.errors",
    }
}

fn err_text(code: i64) -> String {
    let k = format!("grbl.err.{code}");
    let s = tr(&k, &[]);
    if s == k { tr("grbl.errUnknown", &[]) } else { s }
}

/// Grund eines Abbruchs als Text
fn reason_text(reason: &str) -> String {
    for k in [format!("chk.why.{reason}"), format!("m.reason.{reason}")] {
        let s = tr(&k, &[]);
        if s != k {
            return s;
        }
    }
    reason.to_string()
}

/// Ende des Prüf-Laufs (machine-job-done mit "check"). `origin` = sentOrigin des Jobs (oder null), `log` = Konsole.
/// `dialog` = Fenster zeigen (nicht für eine Maschine im Hintergrund)
pub fn finished(data: &JsValue, origin: &JsValue, log: &dyn Fn(&str), dialog: bool) {
    let check = get(data, "check");
    let aborted = get(data, "aborted").is_truthy();
    let reason = get(data, "reason").as_string().unwrap_or_default();
    let count = num(&check, "count").max(0.0) as usize;
    let left = get(&check, "left").is_truthy();
    let total = num(data, "total");
    let o: Option<Vec<f64>> = origin.is_object().then(|| arr(origin).iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect());
    let list: Vec<Found> = arr(&get(&check, "list"))
        .iter()
        .map(|e| Found {
            line: origin_of(num(e, "index").max(0.0) as usize, o.as_deref()),
            code: num(e, "code") as i64,
            text: get(e, "line").as_string().unwrap_or_default(),
        })
        .collect();
    let head = match verdict(aborted, count) {
        "chk.aborted" => tr("chk.aborted", &[("reason", reason_text(&reason)), ("count", count.to_string())]),
        "chk.ok" => tr("chk.ok", &[("n", js_str(total))]),
        _ => tr("chk.errors", &[("count", count.to_string()), ("n", js_str(total))]),
    };
    log(&format!("🔍 {head}"));
    for f in list.iter().take(5) {
        log(&tr("chk.item", &[("n", (f.line + 1).to_string()), ("line", f.text.clone()), ("code", f.code.to_string()), ("text", err_text(f.code))]));
    }
    if !left {
        log(&format!("⚠ {}", tr("chk.notLeft", &[])));
    }
    // vom Nutzer gestoppt und nichts gefunden: die Konsolenzeile genügt
    if dialog && !(aborted && reason == "stopped" && count == 0) {
        let _ = open(head, list, count, left);
    }
}

/// Simulation des geladenen Jobs öffnen und an die Zeile springen
fn show_line(line: usize) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    if let Some(b) = doc.get_element_by_id("btn-sim-job").and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
        b.click();
    }
    let cb = Closure::once_into_js(move || {
        let Ok(ce) = Reflect::get(&js_sys::global(), &"CustomEvent".into()).and_then(|f| f.dyn_into::<js_sys::Function>().map_err(JsValue::from)) else {
            return;
        };
        let args = js_sys::Array::of2(&"cnc-sim-seek-line".into(), &obj(&[("detail", obj(&[("line", (line as f64).into())]))]));
        if let (Some(w), Ok(e)) = (web_sys::window(), Reflect::construct(&ce, &args)) {
            let _ = w.dispatch_event(e.unchecked_ref());
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 300);
    }
}

fn open(head: String, list: Vec<Found>, count: usize, left: bool) -> Result<(), JsValue> {
    let more = count.saturating_sub(list.len());
    dlg::open_slot(SLOT, move || {
        let close = move || dlg::close_slot(SLOT);
        let rows = list
            .into_iter()
            .map(|f| {
                let n = (f.line + 1).to_string();
                let what = tr("chk.errText", &[("code", f.code.to_string()), ("text", err_text(f.code))]);
                view! {
                    <button type="button" class="btn-secondary chk-row" style="display:flex;flex-direction:column;align-items:flex-start;gap:2px;text-align:left;width:100%;"
                        title=tr("chk.showTip", &[]) on:click=move |_| show_line(f.line)>
                        <b>{tr("chk.lineN", &[("n", n)])}<code style="margin-left:6px;font-weight:normal;">{f.text}</code></b>
                        <span style="font-size:0.75rem;color:var(--text-muted);">{what}</span>
                    </button>
                }
            })
            .collect_view();
        view! {
            <div id="chkrun-overlay" class="dlg-overlay"
                on:mousedown=move |e| { if e.target() == e.current_target() { close() } }
                on:keydown=move |e| { e.stop_propagation(); if e.key() == "Escape" { close() } }>
                <div class="dlg-box" role="dialog" style="width:520px;">
                    <h3>{format!("🔍 {}", tr("chk.title", &[]))}</h3>
                    <div id="chkrun-head">{head}</div>
                    <div class="dlg-hint">{tr("chk.hint", &[])}</div>
                    {(!left).then(|| view! { <div class="dlg-hint" style="color:var(--color-danger);">{format!("⚠ {}", tr("chk.notLeft", &[]))}</div> })}
                    <div style="display:flex;flex-direction:column;gap:4px;max-height:50vh;overflow:auto;">{rows}</div>
                    {(more > 0).then(|| view! { <div class="dlg-hint">{tr("chk.more", &[("n", more.to_string())])}</div> })}
                    <div class="dlg-buttons"><button type="button" id="chkrun-close" class="btn-primary" style="flex:1;" on:click=move |_| close()>{tr("dlg.close", &[])}</button></div>
                </div>
            </div>
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_point_at_the_loaded_line() {
        assert_eq!(origin_of(3, None), 3);
        let o = [0.0, 0.0, 1.0, 1.0, 1.0, 2.0];
        assert_eq!(origin_of(4, Some(&o)), 1);
        assert_eq!(origin_of(5, Some(&o)), 2);
        // außerhalb der Zuordnung: wie gesendet
        assert_eq!(origin_of(9, Some(&o)), 9);
        assert_eq!(origin_of(0, Some(&[f64::NAN])), 0);
    }

    #[test]
    fn verdict_per_outcome() {
        assert_eq!(verdict(false, 0), "chk.ok");
        assert_eq!(verdict(false, 2), "chk.errors");
        assert_eq!(verdict(true, 0), "chk.aborted");
        assert_eq!(verdict(true, 3), "chk.aborted");
    }
}
