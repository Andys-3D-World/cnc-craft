//! RÜCKGÄNGIG / WIEDERHOLEN IN RUST – vorher src/editor/history.ts.
//!
//! Nach jeder Benutzer-Aktion (Maus loslassen, Taste loslassen, Feld geändert) wird geprüft, ob sich die Formen
//! geändert haben. Wenn ja, wird der vorherige Stand gespeichert. So funktioniert Rückgängig automatisch für ALLE
//! Funktionen, ohne dass jede Funktion daran denken muss. Die Stände bleiben JSON-Texte des Fensters (kein Kopieren
//! nach Rust); die Schritte sind dieselben Objekte wie vorher ({ s } bzw. { s, tag }), denn die Betten tauschen sie.
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, JsString, Set, JSON};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const MAX_STEPS: u32 = 100;
/// ca. 120 MB Speicher für die gesamte Historie
const MAX_CHARS: f64 = 60_000_000.0;

struct Hist {
    /// Stand nach dem letzten Schritt (JSON der Formen), null = noch keiner
    committed: JsValue,
    undo: Array,
    redo: Array,
    /// Betten: den Teil der anderen Betten eines markierten Schritts zurücknehmen / wiederholen
    tag_hook: JsValue,
    /// verknüpfte Kopien: nach einer Aktion abgleichen (true = Formen geändert), nach Rückgängig auffrischen
    link_sync: JsValue,
    link_refresh: JsValue,
    /// Werkzeuge des Fensters aus hist_init (für die Verlauf-Leiste: offenen Schritt übernehmen)
    host: JsValue,
}
thread_local! {
    static H: RefCell<Hist> = RefCell::new(Hist {
        committed: JsValue::NULL,
        undo: Array::new(),
        redo: Array::new(),
        tag_hook: JsValue::NULL,
        link_sync: JsValue::NULL,
        link_refresh: JsValue::NULL,
        host: JsValue::NULL,
    });
}
fn with<T>(f: impl FnOnce(&mut Hist) -> T) -> T {
    H.with(|h| f(&mut h.borrow_mut()))
}
fn committed() -> JsValue {
    with(|h| h.committed.clone())
}
fn set_committed(v: JsValue) {
    with(|h| h.committed = v);
}
/// `JSON.stringify(v)` (undefined bleibt undefined)
fn json(v: &JsValue) -> R<JsValue> {
    Ok(JSON::stringify(v)?.into())
}
fn shapes_json(g: &G) -> R<JsValue> {
    json(&pget(&g.c("app", &[])?, "shapes")?)
}
fn step(s: JsValue, tag: Option<JsValue>) -> JsValue {
    match tag {
        Some(t) => obj(&[("s", s), ("tag", t)]),
        None => obj(&[("s", s)]),
    }
}
/// Art und Anzahl (k, n) gehören zum Übergang, nicht zur Richtung: beim Wechsel zwischen Rückgängig und Wiederholen
/// mitnehmen (histbar.rs rechnet sie sonst neu)
fn keep_kind(from: &JsValue, to: &JsValue) {
    for k in ["k", "n"] {
        let v = get(from, k);
        if !v.is_undefined() {
            set(to, k, v);
        }
    }
}
fn slen(s: &JsValue) -> f64 {
    s.dyn_ref::<JsString>().map(|x| x.length() as f64).unwrap_or(f64::NAN)
}
fn trim() {
    with(|h| {
        while h.undo.length() > MAX_STEPS {
            h.undo.shift();
        }
        let mut total: f64 = h.undo.iter().map(|e| slen(&get(&e, "s"))).sum();
        while h.undo.length() > 1 && total > MAX_CHARS {
            total -= slen(&get(&h.undo.shift(), "s"));
        }
    });
}

#[wasm_bindgen]
pub fn hist_set_tag_hook(f: JsValue) {
    with(|h| h.tag_hook = f);
}
#[wasm_bindgen]
pub fn hist_set_link_hooks(sync: JsValue, refresh: JsValue) {
    with(|h| {
        h.link_sync = sync;
        h.link_refresh = refresh;
    });
}

#[wasm_bindgen]
pub fn hist_init(host: JsValue) -> Result<(), JsValue> {
    with(|h| h.host = host.clone());
    let g = G(host);
    set_committed(shapes_json(&g)?);
    let w = web_sys::window().ok_or_else(|| terr("no window"))?;
    let g2 = g.clone();
    let check = Closure::<dyn Fn()>::new(move || {
        let _ = checkpoint(&g2);
    })
    .into_js_value();
    let later = Closure::<dyn Fn(JsValue)>::new(move |_e: JsValue| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(check.unchecked_ref(), 0);
        }
    })
    .into_js_value();
    for ev in ["mouseup", "keyup", "change", "click"] {
        w.add_event_listener_with_callback_and_bool(ev, later.unchecked_ref(), true)?;
    }
    crate::histbar::init();
    Ok(())
}

/// Aktuellen Stand übernehmen (wird auch automatisch aufgerufen)
fn checkpoint(g: &G) -> R<()> {
    let st = g.c("app", &[])?;
    if !st.is_truthy() {
        return Ok(());
    }
    let mut now = json(&pget(&st, "shapes")?)?;
    let c = committed();
    if now == c {
        return Ok(());
    }
    let sync = with(|h| h.link_sync.clone());
    if !c.is_null() && sync.is_truthy() && fcall(&sync, &JsValue::NULL, &[c.clone()], "linkSync")?.is_truthy() {
        now = json(&pget(&st, "shapes")?)?;
    }
    if !c.is_null() {
        with(|h| h.undo.push(&step(c, None)));
        trim();
    }
    with(|h| h.redo.set_length(0));
    set_committed(now);
    crate::histbar::changed();
    g.c("markDirty", &[])?;
    Ok(())
}
#[wasm_bindgen]
pub fn hist_checkpoint(host: JsValue) -> Result<(), JsValue> {
    checkpoint(&G(host))
}

/// Eine Aktion, die mehrere Betten auf einmal geändert hat: ein Rückgängig-Schritt, ohne Abgleich der Kopien
#[wasm_bindgen]
pub fn hist_checkpoint_tagged(host: JsValue, tag: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let now = shapes_json(&g)?;
    let c = committed();
    if !c.is_null() {
        with(|h| h.undo.push(&step(c, Some(tag))));
        trim();
    }
    with(|h| h.redo.set_length(0));
    set_committed(now);
    crate::histbar::changed();
    g.c("markDirty", &[])?;
    Ok(())
}

fn restore(g: &G, snapshot: &JsValue) -> R<()> {
    let st = g.c("app", &[])?;
    let json_obj = js_sys::Reflect::get(&js_sys::global(), &"JSON".into())?;
    set(&st, "shapes", mc(&json_obj, "parse", &[snapshot.clone()])?);
    let ids = Set::new(&JsValue::UNDEFINED);
    for s in items(&pget(&st, "shapes")?)?.iter() {
        ids.add(&pget(&s, "id")?);
    }
    let sel: Array = items(&pget(&st, "selectedShapeIds")?)?.iter().filter(|id| ids.has(id)).collect();
    set(&st, "selectedShapeIds", sel);
    // Kopien, deren Original auf einem anderen Bett liegt, müssen ihm vielleicht folgen
    let refresh = with(|h| h.link_refresh.clone());
    if refresh.is_truthy() && fcall(&refresh, &JsValue::NULL, &[], "linkRefresh")?.is_truthy() {
        set_committed(json(&pget(&st, "shapes")?)?);
    }
    Ok(())
}

fn go(g: &G, back: bool) -> R<bool> {
    checkpoint(g)?;
    let c = committed();
    let (from, to) = with(|h| if back { (h.undo.clone(), h.redo.clone()) } else { (h.redo.clone(), h.undo.clone()) });
    if from.length() == 0 || c.is_null() {
        return Ok(false);
    }
    let st = from.pop();
    let tag = get(&st, "tag");
    let moved = step(c, Some(tag.clone()));
    keep_kind(&st, &moved);
    to.push(&moved);
    crate::histbar::changed();
    let s = get(&st, "s");
    set_committed(s.clone());
    if tag.is_truthy() {
        let hook = with(|h| h.tag_hook.clone());
        if hook.is_truthy() {
            fcall(&hook, &JsValue::NULL, &[tag, (if back { "undo" } else { "redo" }).into()], "tagHook")?;
        }
    }
    restore(g, &s)?;
    g.c("markDirty", &[])?;
    Ok(true)
}
#[wasm_bindgen]
pub fn hist_undo(host: JsValue) -> Result<bool, JsValue> {
    go(&G(host), true)
}
#[wasm_bindgen]
pub fn hist_redo(host: JsValue) -> Result<bool, JsValue> {
    go(&G(host), false)
}
#[wasm_bindgen]
pub fn hist_can_undo() -> bool {
    with(|h| h.undo.length() > 0)
}
#[wasm_bindgen]
pub fn hist_can_redo() -> bool {
    with(|h| h.redo.length() > 0)
}

/// Verlauf eines Bettes (beim Wechseln mitnehmen, damit Rückgängig nur im eigenen Bett wirkt)
#[wasm_bindgen]
pub fn hist_take(host: JsValue) -> Result<JsValue, JsValue> {
    checkpoint(&G(host))?;
    let (c, u, r) = with(|h| {
        let (u, r) = (h.undo.slice(0, h.undo.length()), h.redo.slice(0, h.redo.length()));
        h.undo.set_length(0);
        h.redo.set_length(0);
        (h.committed.clone(), u, r)
    });
    crate::histbar::changed();
    Ok(obj(&[("committed", c), ("undo", u.into()), ("redo", r.into())]))
}
/// Verlauf übernehmen – ohne (oder wenn er nicht mehr zum Stand passt) neu beginnen
#[wasm_bindgen]
pub fn hist_put(host: JsValue, h: JsValue) -> Result<(), JsValue> {
    let now = shapes_json(&G(host))?;
    with(|x| {
        x.undo.set_length(0);
        x.redo.set_length(0);
    });
    if h.is_truthy() && get(&h, "committed") == now {
        let (u, r) = (pget(&h, "undo")?, pget(&h, "redo")?);
        with(|x| {
            for e in Array::from(&u).iter() {
                x.undo.push(&e);
            }
            for e in Array::from(&r).iter() {
                x.redo.push(&e);
            }
        });
    }
    set_committed(now);
    crate::histbar::changed();
    Ok(())
}

// ------------------------------------------------------------------ für die Verlauf-Leiste (histbar.rs)

/// Alle Schritte (älteste zuerst; Schritt j führt von Stand j zu Stand j + 1) und die Stände dazwischen.
/// `cur` = Anzahl der getanen Schritte = Nummer des jetzigen Stands
pub(crate) struct Line {
    pub steps: Vec<JsValue>,
    pub states: Vec<JsValue>,
    pub cur: usize,
}
pub(crate) fn line() -> Line {
    with(|h| {
        let (k, m) = (h.undo.length(), h.redo.length());
        let mut steps = Vec::with_capacity((k + m) as usize);
        let mut states = Vec::with_capacity((k + m + 1) as usize);
        for e in h.undo.iter() {
            states.push(get(&e, "s"));
            steps.push(e);
        }
        states.push(h.committed.clone());
        // Wiederholen: der oberste (letzte) Eintrag ist der nächste Stand
        for j in (0..m).rev() {
            let e = h.redo.get(j);
            states.push(get(&e, "s"));
            steps.push(e);
        }
        Line { steps, states, cur: k as usize }
    })
}
/// (getane, alle) Schritte
pub(crate) fn counts() -> (usize, usize) {
    with(|h| (h.undo.length() as usize, (h.undo.length() + h.redo.length()) as usize))
}
/// Eine noch nicht übernommene Änderung jetzt als Schritt übernehmen (wie vor jedem Rückgängig)
pub(crate) fn commit_pending() -> Result<(), JsValue> {
    let host = with(|h| h.host.clone());
    if host.is_null() {
        return Ok(());
    }
    checkpoint(&G(host))
}
