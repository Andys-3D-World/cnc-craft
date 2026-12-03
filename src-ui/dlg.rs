//! GEMEINSAMES FÜR DIE FENSTER IN RUST (Generatoren): genau ein offenes Fenster, Öffnen und Schließen, übersetzte
//! Texte aus dem Fenster, Zahlen einlesen wie im TypeScript (parseFloat, Grenzen, sonst Vorgabe).
use leptos::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

thread_local! {
    /// das offene Fenster (zum Schließen: Leptos räumt auf, wenn der Griff fällt)
    static OPEN: RefCell<Option<(Box<dyn std::any::Any>, web_sys::Element)>> = const { RefCell::new(None) };
}

fn drop_open() {
    if let Some((handle, el)) = OPEN.with(|o| o.borrow_mut().take()) {
        drop(handle);
        el.remove();
    }
}

/// Fenster schließen – erst nach dem laufenden Ereignis (der Klick gehört noch zum Fenster)
pub fn close() {
    set_timeout(drop_open, std::time::Duration::ZERO);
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
    /// mit Platzhaltern {name}
    pub fn tv(&self, k: &str, vars: &[(&str, String)]) -> String {
        let mut s = self.t(k);
        for (n, v) in vars {
            s = s.replace(&format!("{{{n}}}"), v);
        }
        s
    }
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
