//! KLEINE ZEICHNUNGEN IM REITER „MASCHINE“ ALS RUST-OBERFLÄCHE (Schalter „Rust“):
//! - Eingangs-Lämpchen (`src/ui/pinLeds.ts`): eine Zeile Lämpchen, Klasse/Hinweis/Name kommen fertig übersetzt.
//!   Freigeben, Endschalter-Test und $21 bleiben dort.
//! - Skizze beim X/Y-Antasten (`src/ui/xyProbePanel.ts`): Teil oder Tasche von oben, anklickbare Ecken/Seiten und die
//!   Pfeile der Tastrichtung. Rust rechnet die Lage und zeichnet; Auswählen, Prüfen und das Antasten selbst (jede Fahrt,
//!   der Stopp) bleiben im Reiter. Texte kommen nur als Text bzw. maskiert in die Oberfläche.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
struct Led {
    p: String,
    cls: String,
    tip: String,
    label: String,
    sep: bool,
}

/// Lämpchen-Zeile in `el` (#pin-row-main / #pin-row-ctrl) zeichnen – wie innerHTML im bisherigen Reiter
#[wasm_bindgen]
pub fn mount_pin_row(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let leds: Vec<Led> =
        serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    dlg::mount_page(el, move || {
        leds.into_iter()
            .map(|l| {
                if l.sep {
                    view! { <span class="pin-sep"></span> }.into_any()
                } else {
                    view! { <span class=l.cls data-pin=l.p data-tip=l.tip><i></i>{l.label}</span> }
                        .into_any()
                }
            })
            .collect_view()
    });
    Ok(())
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Xyp {
    kind: String,
    cx: i32,
    cy: i32,
    dir: String,
    /// Seiten, die beim „Teil“ schon gemessen sind (Richtung xp/xn/yp/yn)
    got: Vec<String>,
    /// Namen der Ecken (fl/fr/bl/br) und Seiten (je Richtung), übersetzt
    corners: HashMap<String, String>,
    sides: HashMap<String, String>,
    hole: String,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Pfeil (Tastrichtung) bei x, y in Richtung dx, dy
fn arrow(x: i32, y: i32, dx: i32, dy: i32) -> String {
    format!(
        "<path class=\"xyp-arrow\" d=\"M{x} {y}l{} {}m{} {}l{} {}l{} {}\"/>",
        dx * 16,
        dy * 16,
        -dx * 5 - dy * 4,
        -dy * 5 - dx * 4,
        dx * 5 + dy * 4,
        dy * 5 + dx * 4,
        -dx * 5 + dy * 4,
        -dy * 5 + dx * 4
    )
}

/// anklickbare Stelle (Ecke, Seite, Bohrung)
fn spot(x: i32, y: i32, on: bool, attr: &str, label: &str) -> String {
    format!(
        "<g class=\"xyp-spot{}\" {attr} role=\"button\" tabindex=\"0\" aria-label=\"{}\"><circle cx=\"{x}\" cy=\"{y}\" r=\"13\" class=\"xyp-hit\"/><circle cx=\"{x}\" cy=\"{y}\" r=\"6\"/></g>",
        if on { " on" } else { "" },
        esc(label)
    )
}

/// Skizze als SVG-Text (gleiche Zeichnung wie draw() im bisherigen Reiter)
fn xyp_svg(o: &Xyp) -> String {
    let inside = o.kind == "inner" || o.kind == "hole";
    // y nach unten, „hinten“ ist oben
    let (x0, y0, x1, y1) = (60, 26, 160, 94);
    let mut spots = String::new();
    let mut arrows = String::new();
    let get = |m: &HashMap<String, String>, k: &str| m.get(k).cloned().unwrap_or_default();
    if o.kind == "outer" || o.kind == "inner" {
        for cx in [-1, 1] {
            for cy in [-1, 1] {
                let on = o.cx == cx && o.cy == cy;
                let g = if o.kind == "outer" { 13 } else { -15 };
                let ex = if cx < 0 { x0 } else { x1 };
                let ey = if cy < 0 { y1 } else { y0 };
                let (x, y) = (ex + cx * g, ey - cy * g);
                let key = format!(
                    "{}{}",
                    if cy < 0 { "f" } else { "b" },
                    if cx < 0 { "l" } else { "r" }
                );
                spots += &spot(
                    x,
                    y,
                    on,
                    &format!("data-corner=\"{cx},{cy}\""),
                    &get(&o.corners, &key),
                );
                if on {
                    if o.kind == "outer" {
                        arrows += &arrow(ex + cx * 22, ey + cy * 26, -cx, 0);
                        arrows += &arrow(ex - cx * 30, ey - cy * 24, 0, cy);
                    } else {
                        arrows += &arrow(x, y, cx, 0);
                        arrows += &arrow(x, y, 0, -cy);
                    }
                }
            }
        }
    } else if o.kind == "hole" {
        let (x, y) = (110, 60);
        spots = spot(x, y, true, "", &o.hole);
        arrows = arrow(x + 12, y, 1, 0)
            + &arrow(x - 12, y, -1, 0)
            + &arrow(x, y - 10, 0, -1)
            + &arrow(x, y + 10, 0, 1);
    } else {
        let at = [
            ("xp", x0 - 18, 60, 1, 0),
            ("xn", x1 + 18, 60, -1, 0),
            ("yp", 110, y1 + 14, 0, -1),
            ("yn", 110, y0 - 14, 0, 1),
        ];
        for (d, x, y, dx, dy) in at {
            let on = o.dir == d;
            let got = o.kind == "part" && o.got.iter().any(|g| g == d);
            spots += &spot(x, y, on, &format!("data-dir=\"{d}\""), &get(&o.sides, d));
            if got {
                spots += &format!(
                    "<text x=\"{}\" y=\"{}\" class=\"xyp-ok\">✓</text>",
                    x + if dx != 0 { -dx * 22 } else { 20 },
                    y + 4
                );
            }
            if on {
                arrows += &arrow(x, y, dx, dy);
            }
        }
    }
    let (outer, inner) = if inside {
        ("xyp-mat", "xyp-air")
    } else {
        ("xyp-air", "xyp-mat")
    };
    format!(
        "<svg viewBox=\"0 0 220 120\" width=\"100%\" height=\"120\"><rect x=\"1\" y=\"1\" width=\"218\" height=\"118\" rx=\"6\" class=\"{outer}\"/><rect x=\"{x0}\" y=\"{y0}\" width=\"{}\" height=\"{}\" rx=\"{}\" class=\"{inner}\"/>{arrows}{spots}</svg>",
        x1 - x0,
        y1 - y0,
        if o.kind == "hole" { 8 } else { 1 }
    )
}

/// Skizze in `el` (#xyp-draw) zeichnen. data: {kind, cx, cy, dir, got, corners, sides, hole}
#[wasm_bindgen]
pub fn draw_xyp(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let o: Xyp = serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    el.set_inner_html(&xyp_svg(&o));
    Ok(())
}
