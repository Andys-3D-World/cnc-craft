//! GEMEINSAMES FÜR DIE FENSTER IN RUST (Generatoren): genau ein offenes Fenster, Öffnen und Schließen, übersetzte
//! Texte aus dem Fenster, Zahlen einlesen wie im TypeScript (parseFloat, Grenzen, sonst Vorgabe).
use leptos::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

thread_local! {
    /// Texte mit Platzhaltern setzt das Fenster ein (t() in i18n.ts), damit „{w} mm“ bei Zoll umgestellt wird wie in den
    /// bisherigen Fenstern; ohne diese Hilfe setzt Rust die Werte selbst ein (dann in mm)
    static FORMAT: RefCell<Option<js_sys::Function>> = const { RefCell::new(None) };
    /// das offene Fenster (zum Schließen: Leptos räumt auf, wenn der Griff fällt)
    static OPEN: RefCell<Option<(Box<dyn std::any::Any>, web_sys::Element)>> = const { RefCell::new(None) };
    /// Fenster mit eigenem Platz (Name → Griff, Element): Fenster, aus denen weitere Fenster aufgehen (3D-Fräsen → Planen),
    /// dürfen vom neuen Fenster nicht geschlossen werden
    static SLOTS: RefCell<HashMap<&'static str, (Box<dyn std::any::Any>, web_sys::Element)>> = RefCell::new(HashMap::new());
    /// gezeichnete Reiter (Kennung des Elements → Griff): neu zeichnen räumt den alten Stand vorher ab
    static PAGES: RefCell<HashMap<String, Box<dyn std::any::Any>>> = RefCell::new(HashMap::new());
}

/// Reiter in ein Element der Seite zeichnen (wie `innerHTML = …` im bisherigen Reiter: der alte Inhalt verschwindet)
pub fn mount_page<F, N>(el: web_sys::HtmlElement, view: F)
where
    F: FnOnce() -> N + 'static,
    N: IntoView + 'static,
{
    let key = el.id();
    let old = PAGES.with(|p| p.borrow_mut().remove(&key));
    drop(old);
    el.set_inner_html("");
    let handle = leptos::mount::mount_to(el, view);
    PAGES.with(|p| p.borrow_mut().insert(key, Box::new(handle)));
}

fn drop_open() {
    if let Some((handle, el)) = OPEN.with(|o| o.borrow_mut().take()) {
        drop(handle);
        el.remove();
    }
}

/// Fenster schließen – erst nach dem laufenden Ereignis (der Klick gehört noch zum Fenster). Nur dieses Fenster: öffnet
/// der Klick gleich ein anderes Rust-Fenster (z. B. „Fehler melden“ aus „Info“), bleibt das neue offen
pub fn close() {
    let this = OPEN.with(|o| o.borrow().as_ref().map(|(_, el)| el.clone()));
    set_timeout(
        move || {
            let same = OPEN.with(|o| o.borrow().as_ref().map(|(_, el)| el.clone())) == this;
            if same {
                drop_open();
            }
        },
        std::time::Duration::ZERO,
    );
}

/// Fenster öffnen (ein schon offenes Fenster wird vorher geschlossen)
pub fn open<F, N>(view: F) -> Result<(), JsValue>
where
    F: FnOnce() -> N + 'static,
    N: IntoView + 'static,
{
    drop_open();
    let doc = document();
    let host = doc.create_element("div")?;
    doc.body().ok_or("no body")?.append_child(&host)?;
    let html: web_sys::HtmlElement = host.clone().dyn_into()?;
    let handle = leptos::mount::mount_to(html, view);
    OPEN.with(|o| *o.borrow_mut() = Some((Box::new(handle), host)));
    Ok(())
}

/// Fenster auf einem eigenen Platz öffnen (ein Fenster auf demselben Platz wird vorher geschlossen; andere Fenster bleiben)
pub fn open_slot<F, N>(slot: &'static str, view: F) -> Result<(), JsValue>
where
    F: FnOnce() -> N + 'static,
    N: IntoView + 'static,
{
    if let Some((handle, el)) = SLOTS.with(|s| s.borrow_mut().remove(slot)) {
        drop(handle);
        el.remove();
    }
    let doc = document();
    let host = doc.create_element("div")?;
    doc.body().ok_or("no body")?.append_child(&host)?;
    let html: web_sys::HtmlElement = host.clone().dyn_into()?;
    let handle = leptos::mount::mount_to(html, view);
    SLOTS.with(|s| s.borrow_mut().insert(slot, (Box::new(handle), host)));
    Ok(())
}

/// Fenster auf einem eigenen Platz schließen – wie close() erst nach dem laufenden Ereignis und nur dieses Fenster
pub fn close_slot(slot: &'static str) {
    let this = SLOTS.with(|s| s.borrow().get(slot).map(|(_, el)| el.clone()));
    set_timeout(
        move || {
            let same = SLOTS.with(|s| s.borrow().get(slot).map(|(_, el)| el.clone())) == this;
            if same {
                if let Some((handle, el)) = SLOTS.with(|s| s.borrow_mut().remove(slot)) {
                    drop(handle);
                    el.remove();
                }
            }
        },
        std::time::Duration::ZERO,
    );
}

/// Fenster auf einem eigenen Platz sofort wegnehmen (nicht aus einem Klick des Fensters selbst heraus)
pub fn drop_slot(slot: &'static str) {
    if let Some((handle, el)) = SLOTS.with(|s| s.borrow_mut().remove(slot)) {
        drop(handle);
        el.remove();
    }
}

/// übersetzte Texte (Schlüssel → Text) – fehlt einer, steht der Schlüssel da (wie t() im Fenster)
#[derive(Clone, Copy)]
pub struct Texts(StoredValue<HashMap<String, String>>);
impl Texts {
    pub fn parse(json: &str) -> Result<Texts, JsValue> {
        let m: HashMap<String, String> = serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(Texts(StoredValue::new(m)))
    }
    pub fn t(&self, k: &str) -> String {
        self.0.with_value(|m| m.get(k).cloned().unwrap_or_else(|| k.to_string()))
    }
    /// mit Platzhaltern {name} – über t() im Fenster (Zoll wie dort), sonst hier eingesetzt
    pub fn tv(&self, k: &str, vars: &[(&str, String)]) -> String {
        let map: serde_json::Map<String, serde_json::Value> = vars.iter().map(|(n, v)| (n.to_string(), serde_json::Value::String(v.clone()))).collect();
        let via_window = FORMAT.with(|f| {
            f.borrow().as_ref().and_then(|f| {
                f.call2(&JsValue::NULL, &JsValue::from_str(k), &JsValue::from_str(&serde_json::Value::Object(map).to_string())).ok()?.as_string()
            })
        });
        if let Some(s) = via_window {
            return s;
        }
        let mut s = self.t(k);
        for (n, v) in vars {
            s = s.replace(&format!("{{{n}}}"), v);
        }
        s
    }
}

/// Feldwert aus dem Signal ins Feld schreiben (`use:bind=signal` an einem `<input>`) – aber nur, wenn das Feld gerade etwas
/// anderes meldet. Sonst schreibt jede Eingabe sich selbst zurück: In der App (WebKit) meldet ein Zahlenfeld bei „1,“ noch
/// keinen Wert, das Zurückschreiben leerte das Feld und der Cursor sprang nach vorne (gefunden von Andreas).
/// Gelesen wird über `value` wie im Fenster – bei Zoll also schon in mm (unitFields.ts), wie das Signal.
pub fn bind(el: leptos::web_sys::Element, val: ReadSignal<String>) {
    Effect::new(move |_| {
        let v = val.get();
        let key = JsValue::from_str("value");
        let now = js_sys::Reflect::get(&el, &key).ok().and_then(|x| x.as_string());
        if now.as_deref() != Some(v.as_str()) {
            let _ = js_sys::Reflect::set(&el, &key, &JsValue::from_str(&v));
        }
    });
}

/// Text zu einem Schlüssel, ohne dass das Fenster ihn mitgeben muss (über t() im Fenster)
pub fn tr(k: &str, vars: &[(&str, String)]) -> String {
    let map: serde_json::Map<String, serde_json::Value> = vars.iter().map(|(n, v)| (n.to_string(), serde_json::Value::String(v.clone()))).collect();
    FORMAT
        .with(|f| f.borrow().as_ref().and_then(|f| f.call2(&JsValue::NULL, &JsValue::from_str(k), &JsValue::from_str(&serde_json::Value::Object(map).to_string())).ok()?.as_string()))
        .unwrap_or_else(|| k.to_string())
}

/// Hilfe zum Einsetzen der Platzhalter setzen: f(key, varsJson) → Text (rustUi.ts nach dem Laden)
#[wasm_bindgen]
pub fn set_text_format(f: js_sys::Function) {
    FORMAT.with(|h| *h.borrow_mut() = Some(f));
}

/// Zahl aus einem Feld wie parseFloat im Fenster: führende Zahl lesen; keine Zahl → Vorgabe, sonst in die Grenzen
pub fn num(s: &str, def: f64, lo: f64, hi: f64) -> f64 {
    let t = s.trim();
    let end = t.char_indices().take_while(|&(i, c)| c.is_ascii_digit() || c == '.' || ((c == '-' || c == '+') && i == 0) || c == 'e' || c == 'E').count();
    let mut v = f64::NAN;
    for k in (1..=end).rev() {
        if let Ok(x) = t[..k].parse::<f64>() {
            v = x;
            break;
        }
    }
    if v.is_finite() { v.max(lo).min(hi) } else { def }
}

/// Zahl wie String(Number(v.toFixed(n))) im Fenster: gerundet, ohne Nullen am Ende
pub fn fix(v: f64, n: usize) -> String {
    let r: f64 = crate::jsmath::to_fixed(v, n).parse().unwrap_or(v);
    let s = format!("{r}");
    if s == "-0" { "0".into() } else { s }
}
