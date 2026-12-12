//! VERLAUF-LEISTE UNTER DER ZEICHENFLÄCHE: ein kleines Zeichen je gespeichertem Rückgängig-Schritt (älteste links), der
//! jetzige Stand hervorgehoben, zurückgenommene Schritte (Wiederholen möglich) blasser. Das Zeichen sagt, was der
//! Schritt getan hat (hinzugefügt, gelöscht, verschoben, bearbeitet, Eigenschaften, anderes – histkind.rs), der
//! Hinweis dazu auch, wie viele Formen. Klick = zu diesem Stand springen: mehrmals Rückgängig bzw. Wiederholen über
//! denselben Befehl wie Strg+Z / Strg+Y (edcmd.rs), damit Betten, Auswahl und „geändert“ genauso mitgehen.
//!
//! Gerechnet wird nur, wenn sich der Verlauf ändert (histst.rs meldet `changed`), gesammelt und kurz danach – nie je
//! Bild. Die Art eines Schritts steht danach am Schritt selbst (Felder k, n) und wandert mit ihm (Betten, Wiederholen).
//! Ausblenden mit ×, gemerkt in localStorage `cnc_craft_hist_bar` ("0" = aus); ab Werk an.
//! Nur Anzeige und Rückgängig/Wiederholen – nichts geht an die Maschine.
use crate::dlg;
use crate::fixw::get;
use crate::histkind::{self, Kind, Snap};
use crate::histst;
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

const KEY: &str = "cnc_craft_hist_bar";
/// so viele Schritte zeigt die Leiste höchstens (ältere bleiben im Verlauf, nur ohne Zeichen)
const SHOWN: usize = 40;
/// zusammengefasste Stände merken (der Stand nach einem Schritt ist der vor dem nächsten)
const SNAP_CACHE: usize = 3;
/// kurz sammeln: ein Sprung über viele Schritte zeichnet die Leiste nur einmal
const DELAY_MS: i32 = 30;

thread_local! {
    static BAR: RefCell<Option<HtmlElement>> = const { RefCell::new(None) };
    static QUEUED: Cell<bool> = const { Cell::new(false) };
    static SNAPS: RefCell<Vec<(JsValue, Rc<Snap>)>> = const { RefCell::new(Vec::new()) };
}

// ------------------------------------------------------------------ Zeichen (eigene, feste SVG – kein fremder Text)

const SVG_HEAD: &str = r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">"#;
fn icon(code: &str) -> String {
    let body = match code {
        "start" => r#"<path d="M6 21V4"/><path d="M6 4h11l-2.5 4 2.5 4H6"/>"#,
        "add" => r#"<path d="M12 5v14M5 12h14"/>"#,
        "del" => r#"<path d="M4 7h16M10 7V4.5h4V7M6.5 7l1 13h9l1-13"/>"#,
        "move" => r#"<path d="M12 3v18M3 12h18"/><path d="M9 6l3-3 3 3M9 18l3 3 3-3M6 9l-3 3 3 3M18 9l3 3-3 3"/>"#,
        "edit" => r#"<path d="M5 18C8 7 16 17 19 6"/><rect x="3" y="16" width="4" height="4" rx=".5"/><rect x="17" y="4" width="4" height="4" rx=".5"/>"#,
        "props" => r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>"#,
        "bar" => r#"<path d="M3.5 12a8.5 8.5 0 1 0 2.5-6"/><path d="M3 4v4.5h4.5"/><path d="M12 7.5V12l3 2"/>"#,
        "hide" => r#"<path d="M6 6l12 12M18 6L6 18"/>"#,
        _ => r#"<circle cx="5.5" cy="12" r="1.6"/><circle cx="12" cy="12" r="1.6"/><circle cx="18.5" cy="12" r="1.6"/>"#,
    };
    format!("{SVG_HEAD}{body}</svg>")
}

// ------------------------------------------------------------------ Einstellung

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}
fn shown() -> bool {
    storage().and_then(|s| s.get_item(KEY).ok().flatten()).is_none_or(|v| v != "0")
}
fn set_shown(on: bool) {
    if let Some(s) = storage() {
        let _ = s.set_item(KEY, if on { "1" } else { "0" });
    }
    changed();
}

fn tr(k: &str) -> String {
    dlg::tr(k, &[])
}

// ------------------------------------------------------------------ Art der Schritte

/// Stand zusammenfassen (aus dem Merker, wenn es derselbe Text ist)
fn snap_of(v: &JsValue) -> Rc<Snap> {
    if let Some(s) = SNAPS.with(|c| c.borrow().iter().find(|(k, _)| k == v).map(|(_, s)| s.clone())) {
        return s;
    }
    let s = Rc::new(histkind::snap(&v.as_string().unwrap_or_default()));
    SNAPS.with(|c| {
        let mut c = c.borrow_mut();
        c.insert(0, (v.clone(), s.clone()));
        c.truncate(SNAP_CACHE);
    });
    s
}
/// Art und Anzahl von Schritt j – einmal gerechnet, dann am Schritt gemerkt
fn kind_of(line: &histst::Line, j: usize) -> (Kind, usize) {
    let e = &line.steps[j];
    if let Some(code) = get(e, "k").as_string() {
        return (Kind::from_code(&code), get(e, "n").as_f64().unwrap_or(0.0).max(0.0) as usize);
    }
    let ch = histkind::classify(&snap_of(&line.states[j]), &snap_of(&line.states[j + 1]));
    let _ = js_sys::Reflect::set(e, &"k".into(), &ch.kind.code().into());
    let _ = js_sys::Reflect::set(e, &"n".into(), &(ch.n as f64).into());
    (ch.kind, ch.n)
}

struct Item {
    /// Nummer des Stands, zu dem ein Klick springt
    i: usize,
    /// None = Stand vor den gezeigten Schritten
    kind: Option<Kind>,
    n: usize,
    cur: bool,
    undone: bool,
}
fn tip(it: &Item) -> String {
    let mut parts = vec![match it.kind {
        Some(k) => tr(&format!("hist.k.{}", k.code())),
        None => tr("hist.start"),
    }];
    if it.kind.is_some() && it.n > 0 {
        parts.push(dlg::tr("hist.n", &[("n", it.n.to_string())]));
    }
    if it.cur {
        parts.push(tr("hist.now"));
    } else if it.undone {
        parts.push(tr("hist.undone"));
    }
    parts.join(" · ")
}

// ------------------------------------------------------------------ Zeichnen

fn render() {
    let Some(el) = BAR.with(|b| b.borrow().clone()) else {
        return;
    };
    let on = shown();
    let _ = el.class_list().toggle_with_force("off", !on);
    if !on {
        let t = tr("hist.show");
        dlg::mount_page(el, move || {
            view! {
                <button type="button" class="hist-show" data-act="show" data-tip=t.clone() aria-label=t>
                    <span class="hist-svg" inner_html=icon("bar")></span>
                </button>
            }
        });
        return;
    }
    let line = histst::line();
    let (total, cur) = (line.steps.len(), line.cur);
    let lo = histkind::window(total, cur, SHOWN);
    let mut items = vec![Item { i: lo, kind: None, n: 0, cur: cur == lo, undone: false }];
    for j in lo..total {
        let (kind, n) = kind_of(&line, j);
        items.push(Item { i: j + 1, kind: Some(kind), n, cur: cur == j + 1, undone: j + 1 > cur });
    }
    let (t_bar, t_hide, t_empty) = (tr("hist.bar"), tr("hist.hide"), (total == 0).then(|| tr("hist.empty")));
    dlg::mount_page(el.clone(), move || {
        let steps = items
            .into_iter()
            .map(|it| {
                let code = it.kind.map_or("start", Kind::code);
                let cls = format!("hist-step k-{code}{}{}", if it.cur { " cur" } else { "" }, if it.undone { " undone" } else { "" });
                let t = tip(&it);
                view! {
                    <button type="button" class=cls data-i=it.i.to_string() data-tip=t.clone() aria-label=t
                        aria-current=it.cur.then_some("step")>
                        <span class="hist-svg" inner_html=icon(code)></span>
                    </button>
                }
            })
            .collect_view();
        let empty = t_empty.map(|t| view! { <span class="hist-empty">{t}</span> });
        view! {
            <span class="hist-ico" data-tip=t_bar inner_html=icon("bar")></span>
            <div class="hist-steps">{steps}{empty}</div>
            <button type="button" class="hist-x" data-act="hide" data-tip=t_hide.clone() aria-label=t_hide>
                <span class="hist-svg" inner_html=icon("hide")></span>
            </button>
        }
    });
    scroll_to_current(&el);
}

/// den jetzigen Stand in die Mitte rollen (bzw. ans Ende, wenn nichts zurückgenommen ist)
fn scroll_to_current(el: &HtmlElement) {
    let pick = |sel: &str| el.query_selector(sel).ok().flatten().and_then(|e| e.dyn_into::<HtmlElement>().ok());
    let (Some(list), Some(cur)) = (pick(".hist-steps"), pick(".hist-step.cur")) else {
        return;
    };
    let left = cur.offset_left() + cur.offset_width() / 2 - list.client_width() / 2;
    list.set_scroll_left(left.max(0));
}

/// Verlauf hat sich geändert: Leiste gleich neu zeichnen (gesammelt)
pub(crate) fn changed() {
    if BAR.with(|b| b.borrow().is_none()) || QUEUED.with(|q| q.replace(true)) {
        return;
    }
    let f = Closure::once_into_js(|| {
        QUEUED.with(|q| q.set(false));
        render();
    });
    let queued = web_sys::window()
        .map(|w| w.set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), DELAY_MS).is_ok())
        .unwrap_or(false);
    if !queued {
        QUEUED.with(|q| q.set(false));
    }
}

// ------------------------------------------------------------------ Springen

/// Zu Stand `target` springen: Schritt für Schritt Rückgängig bzw. Wiederholen wie mit Strg+Z / Strg+Y
fn jump(target: usize) {
    let before = histst::counts();
    // offene Änderung zuerst übernehmen (wie vor jedem Rückgängig); hat sie einen Schritt ergeben, gilt das Ziel nicht mehr
    let _ = histst::commit_pending();
    if histst::counts() != before {
        changed();
        return;
    }
    let (cur, total) = before;
    if target > total || target == cur {
        return;
    }
    let back = target < cur;
    for _ in 0..cur.abs_diff(target) {
        let can = if back { histst::hist_can_undo() } else { histst::hist_can_redo() };
        let now = histst::counts().0;
        if !can {
            break;
        }
        crate::edcmd::edcmd_run(if back { "undo" } else { "redo" });
        if histst::counts().0 == now {
            break; // nichts geschehen
        }
    }
}

fn on_click(e: web_sys::Event) {
    let Some(btn) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|t| t.closest("button").ok().flatten()) else {
        return;
    };
    match btn.get_attribute("data-act").as_deref() {
        Some("hide") => set_shown(false),
        Some("show") => set_shown(true),
        _ => {
            if let Some(i) = btn.get_attribute("data-i").and_then(|v| v.parse::<usize>().ok()) {
                jump(i);
            }
        }
    }
}

/// Leiste unter die Zeichenfläche legen (einmal, aus hist_init)
pub(crate) fn init() {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Some(holder) = doc.query_selector(".canvas-panel .canvas-holder").ok().flatten() else {
        return;
    };
    let Some(panel) = holder.parent_element() else {
        return;
    };
    if let Some(old) = doc.get_element_by_id("hist-bar") {
        old.remove(); // nie zwei Leisten
    }
    let Ok(el) = doc.create_element("div") else {
        return;
    };
    el.set_id("hist-bar");
    el.set_class_name("hist-bar");
    if panel.insert_before(&el, holder.next_sibling().as_ref()).is_err() {
        return;
    }
    let click = Closure::<dyn Fn(web_sys::Event)>::new(on_click);
    let _ = el.add_event_listener_with_callback("click", click.as_ref().unchecked_ref());
    click.forget();
    let Ok(el) = el.dyn_into::<HtmlElement>() else {
        return;
    };
    BAR.with(|b| *b.borrow_mut() = Some(el));
    changed();
}
