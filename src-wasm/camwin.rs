//! KAMERA-FENSTER – die Rechnungen (wie placeWindow, Verschieben, rememberWin, syncWindow, syncRec, normUrl und
//! isStreamUrl in src/camera/camera.ts). Gilt im Rechen-WebAssembly (Befehl "cam_win", Zwillings-Test
//! tests/camWinRust.test.ts) und im Fenster src-ui/camw.rs (dort über #[path] eingebunden).
//! Die Werte kommen aus den gemerkten Einstellungen (auch aus einer fremden Einstellungs-Datei): gelesen wie
//! JavaScript (Wahrheitswert, Number(), `||` und `??`).

use crate::jsmath::{js_num, js_round};
use crate::tcread::{js_number, js_trim};
use serde_json::{json, Value};

/// Nicht-endliche Zahl, die das Fenster als {"__n": "NaN"} schickt (JSON kennt NaN/Infinity nicht)
fn tagged(v: Option<&Value>) -> Option<f64> {
    let o = v?.as_object()?;
    if o.len() != 1 {
        return None;
    }
    match o.get("__n")?.as_str()? {
        "NaN" => Some(f64::NAN),
        "Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ => None,
    }
}
/// Number(v)
fn num(v: Option<&Value>) -> f64 {
    tagged(v).unwrap_or_else(|| js_number(v))
}

/// Wahrheitswert wie in JavaScript (fehlend = undefined = falsch)
pub fn truthy(v: Option<&Value>) -> bool {
    if let Some(x) = tagged(v) {
        return !x.is_nan();
    }
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}
fn jmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// Lage und Größe beim Öffnen: gemerkte Werte in die Grenzen des Fensters, sonst rechts oben
pub fn place(vw: f64, vh: f64, saved: &Value) -> [f64; 4] {
    let get = |k: &str| {
        if saved.is_object() {
            saved.get(k)
        } else {
            None
        }
    };
    let or = |k: &str, d: f64| if truthy(get(k)) { num(get(k)) } else { d };
    let nullish = |k: &str, d: f64| match get(k) {
        None | Some(Value::Null) => d,
        v => num(v),
    };
    let w = jmin(jmax(or("w", 420.0), 300.0), vw - 20.0);
    let h = jmin(jmax(or("h", 380.0), 240.0), vh - 20.0);
    let x = jmin(jmax(nullish("x", vw - w - 380.0), 10.0), vw - w - 10.0);
    let y = jmin(jmax(nullish("y", 70.0), 50.0), vh - h - 10.0);
    [x, y, w, h]
}

/// Lage beim Verschieben am Kopf
pub fn drag(cx: f64, cy: f64, dx: f64, dy: f64, vw: f64, vh: f64) -> (f64, f64) {
    (
        jmin(jmax(cx - dx, 0.0), vw - 80.0),
        jmin(jmax(cy - dy, 40.0), vh - 40.0),
    )
}

/// Gemerkte Lage: gerundet wie Math.round
pub fn remember(left: f64, top: f64, w: f64, h: f64) -> [f64; 4] {
    [js_round(left), js_round(top), js_round(w), js_round(h)]
}

/// Aufnahme-Anzeige "● REC m:ss"
pub fn rec_text(secs: f64) -> String {
    let s = secs.floor();
    format!(
        "● REC {}:{:0>2}",
        js_num((s / 60.0).floor()),
        js_num(s % 60.0)
    )
}

/// Adresse der IP-Kamera: Leerraum weg, ohne Schema "http://" davor
pub fn norm_url(u: &str) -> String {
    let w: Vec<u16> = u.encode_utf16().collect();
    let s = String::from_utf16_lossy(js_trim(&w));
    if s.is_empty() {
        return s;
    }
    let b = s.as_bytes();
    let n = b.iter().take_while(|c| c.is_ascii_alphabetic()).count();
    if n > 0 && s[n..].starts_with("://") {
        s
    } else {
        format!("http://{s}")
    }
}

/// Videostrom (mjpg, /stream, Port 81) statt Einzelbild? Dann muss die Anzeige nicht neu geladen werden
pub fn is_stream_url(u: &str) -> bool {
    let l = u.to_ascii_lowercase();
    if ["stream", "mjpg", "mjpeg", "video"]
        .iter()
        .any(|k| l.contains(k))
    {
        return true;
    }
    let b = l.as_bytes();
    l.match_indices(":81").any(|(i, _)| {
        b.get(i + 3)
            .is_none_or(|c| !(c.is_ascii_alphanumeric() || *c == b'_'))
    })
}

/// Anzeige der Knöpfe aus dem Zustand (syncWindow). In: rot180, mirror, overlay, xh, live, opacity, source, url
/// (wie gemerkt) und stream, rec (läuft gerade)
#[derive(Clone, Debug, PartialEq, Default)]
pub struct View {
    pub rot: bool,
    pub mir: bool,
    pub ovl: bool,
    pub xh: bool,
    pub live: bool,
    pub rec: bool,
    pub rec_disabled: bool,
    pub photo_disabled: bool,
    pub url_row: bool,
    pub opacity: String,
}
pub fn view(s: &Value) -> View {
    let g = |k: &str| s.get(k);
    let src = g("source").and_then(|v| v.as_str()).unwrap_or("");
    let stream = truthy(g("stream"));
    View {
        rot: truthy(g("rot180")),
        mir: truthy(g("mirror")),
        ovl: truthy(g("overlay")),
        xh: truthy(g("xh")),
        live: truthy(g("live")),
        rec: truthy(g("rec")),
        rec_disabled: src != "device" || !stream,
        photo_disabled: !(if src == "device" {
            stream
        } else {
            src == "ip" && truthy(g("url"))
        }),
        url_row: src == "ip",
        opacity: js_num(js_round(num(g("opacity")) * 100.0)),
    }
}

/// Befehl "cam_win" (Zwillings-Test): {place: {vw, vh, saved}} | {drag: [cx, cy, dx, dy, vw, vh]} | {remember: [l, t, w, h]}
/// | {rec: s} | {url: text} | {view: zustand}
pub fn run(a: &Value) -> Result<Value, String> {
    let nums = |v: &Value| -> Result<Vec<f64>, String> {
        v.as_array()
            .ok_or("cam_win: list")?
            .iter()
            .map(|x| x.as_f64().ok_or_else(|| "cam_win: number".to_string()))
            .collect()
    };
    if let Some(p) = a.get("place") {
        let n = |k: &str| {
            p.get(k)
                .and_then(|x| x.as_f64())
                .ok_or_else(|| format!("cam_win: {k}"))
        };
        return Ok(json!(place(
            n("vw")?,
            n("vh")?,
            p.get("saved").unwrap_or(&Value::Null)
        )
        .map(|v| if v.is_nan() { json!("NaN") } else { json!(v) })));
    }
    if let Some(d) = a.get("drag") {
        let v = nums(d)?;
        if v.len() != 6 {
            return Err("cam_win: drag".into());
        }
        let (x, y) = drag(v[0], v[1], v[2], v[3], v[4], v[5]);
        return Ok(json!([x, y]));
    }
    if let Some(r) = a.get("remember") {
        let v = nums(r)?;
        if v.len() != 4 {
            return Err("cam_win: remember".into());
        }
        return Ok(json!(remember(v[0], v[1], v[2], v[3])));
    }
    if let Some(s) = a.get("rec").and_then(|x| x.as_f64()) {
        return Ok(json!(rec_text(s)));
    }
    if let Some(u) = a.get("url").and_then(|x| x.as_str()) {
        return Ok(json!({ "norm": norm_url(u), "stream": is_stream_url(u) }));
    }
    if let Some(s) = a.get("view") {
        let v = view(s);
        return Ok(json!({
            "rot": v.rot, "mir": v.mir, "ovl": v.ovl, "xh": v.xh, "live": v.live, "rec": v.rec,
            "recDisabled": v.rec_disabled, "photoDisabled": v.photo_disabled, "urlRow": v.url_row, "opacity": v.opacity
        }));
    }
    Err("cam_win: what".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_place_and_texts() {
        assert_eq!(
            place(1600.0, 900.0, &Value::Null),
            [800.0, 70.0, 420.0, 380.0]
        );
        assert_eq!(
            place(1600.0, 900.0, &json!({ "x": 0, "y": 0, "w": 0, "h": 5000 })),
            [10.0, 10.0, 420.0, 880.0]
        );
        assert_eq!(
            place(1600.0, 900.0, &json!({ "x": "100", "y": null, "w": "500" })),
            [100.0, 70.0, 500.0, 380.0]
        );
        assert!(place(1600.0, 900.0, &json!({ "x": "a" }))[0].is_nan());
        assert_eq!(drag(5.0, 5.0, 10.0, 0.0, 1000.0, 800.0), (0.0, 40.0));
        assert_eq!(rec_text(125.9), "● REC 2:05");
        assert_eq!(
            norm_url("  192.168.1.5:81/stream "),
            "http://192.168.1.5:81/stream"
        );
        assert_eq!(norm_url("RTSP://x"), "RTSP://x");
        assert_eq!(norm_url("://x"), "http://://x");
        assert!(is_stream_url("http://a:81"));
        assert!(is_stream_url("http://a:81/x"));
        assert!(!is_stream_url("http://a:810/capture"));
        assert!(is_stream_url("http://a/MJPEG"));
        assert!(!is_stream_url("http://a/capture.jpg"));
        assert!(place(
            1600.0,
            900.0,
            &json!({ "w": { "__n": "NaN" }, "x": { "__n": "NaN" } })
        )[0]
        .is_nan());
        assert_eq!(
            place(1600.0, 900.0, &json!({ "w": { "__n": "NaN" } }))[2],
            420.0
        );
        let v = view(
            &json!({ "source": "ip", "url": "x", "opacity": 0.855, "live": 1, "rot180": { "__n": "NaN" } }),
        );
        assert!(!v.rot);
        assert_eq!(
            (
                v.photo_disabled,
                v.rec_disabled,
                v.url_row,
                v.live,
                v.opacity.as_str()
            ),
            (false, true, true, true, "86")
        );
    }
}
