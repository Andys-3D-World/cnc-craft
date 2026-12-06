//! WERTE AUS DEM FENSTER DIREKT LESEN: ein JavaScript-Wert wird zu serde_json::Value – wie JSON.stringify (gleiche
//! Reihenfolge der Schlüssel, toJSON, undefined/Funktionen fallen weg, in Listen werden sie null), aber NaN und
//! Infinity bleiben erhalten: als {"__n": "NaN"} (so liest sie tcread::js_number / camwin wie JavaScript), und ein
//! Datum wird seine Zahl (wie Number(datum)).
//! Damit braucht das Fenster keinen eigenen Umweg über JSON mehr.
use serde_json::{json, Map, Value};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const DEPTH: usize = 32;

/// JavaScript-Wert → Value; None = fällt weg (undefined, Funktion, Symbol, BigInt)
pub fn to_value(v: &JsValue) -> Option<Value> {
    conv(v, 0)
}

fn conv(v: &JsValue, depth: usize) -> Option<Value> {
    if v.is_undefined() || v.is_function() || v.is_symbol() || v.is_bigint() {
        return None;
    }
    if v.is_null() || depth > DEPTH {
        return Some(Value::Null);
    }
    if let Some(b) = v.as_bool() {
        return Some(Value::Bool(b));
    }
    if let Some(n) = v.as_f64() {
        return Some(if n.is_finite() {
            json!(n)
        } else {
            json!({ "__n": if n.is_nan() { "NaN" } else if n > 0.0 { "Infinity" } else { "-Infinity" } })
        });
    }
    if let Some(s) = v.as_string() {
        return Some(Value::String(s));
    }
    // Datum: als Zahl (Millisekunden), denn gerechnet wird damit wie mit Number(datum) im Fenster
    if let Some(d) = v.dyn_ref::<js_sys::Date>() {
        return conv(&JsValue::from_f64(d.get_time()), depth + 1);
    }
    // toJSON wie JSON.stringify
    if let Ok(f) = js_sys::Reflect::get(v, &"toJSON".into()) {
        if let Some(f) = f.dyn_ref::<js_sys::Function>() {
            return f.call0(v).ok().and_then(|r| conv(&r, depth + 1));
        }
    }
    if js_sys::Array::is_array(v) {
        let a: &js_sys::Array = v.unchecked_ref();
        return Some(Value::Array(
            a.iter()
                .map(|x| conv(&x, depth + 1).unwrap_or(Value::Null))
                .collect(),
        ));
    }
    let o: &js_sys::Object = v.dyn_ref()?;
    let mut m = Map::new();
    for k in js_sys::Object::keys(o).iter() {
        let Some(key) = k.as_string() else { continue };
        if let Some(x) = js_sys::Reflect::get(o, &k)
            .ok()
            .and_then(|x| conv(&x, depth + 1))
        {
            m.insert(key, x);
        }
    }
    Some(Value::Object(m))
}

/// Ein Feld eines Objekts lesen (fehlt es: None)
pub fn field(v: &JsValue, k: &str) -> Option<Value> {
    if v.is_null() || v.is_undefined() {
        return None;
    }
    js_sys::Reflect::get(v, &k.into())
        .ok()
        .and_then(|x| to_value(&x))
}
