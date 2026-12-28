//! BAUKASTEN FÜR DIE KISTEN-GENERATOREN (boxgen, shapeBox, birdhouse, foldBox, candyHolder, shelf, divider):
//! Reihen-Anordnung wie `layout()` in boxw.rs, Platten (`boxgen::Panel`) als Teile, Meldungen `{key, vars}` als Text.
use super::{Line, Part, XY};
use crate::boxgen::{Panel, Pt2};
use crate::jsmath::js_num;
use crate::texts::Texts;
use eframe::egui;
use serde_json::Value;

/// graue Zeile über beide Spalten (Hinweis unter einem Feld)
pub fn hint(ui: &mut egui::Ui, text: String) {
    super::form::note(ui, text, crate::theme::MUTED, true);
}

/// Teile nebeneinander in Reihen (Breite `max_w`), links unten – wie `layout()` in boxw.rs / `layout_parts` in slotparts.rs
pub fn rows(sizes: &[(f64, f64)], gap: f64, max_w: f64) -> Vec<XY> {
    let (mut x, mut y, mut row_h) = (0.0f64, 0.0f64, 0.0f64);
    let mut pos = Vec::with_capacity(sizes.len());
    for &(w, h) in sizes {
        if x > 0.0 && x + w > max_w {
            x = 0.0;
            y += row_h + gap;
            row_h = 0.0;
        }
        pos.push([x, y]);
        x += w + gap;
        row_h = row_h.max(h);
    }
    pos
}

fn shifted(pts: &[Pt2], d: XY) -> Vec<XY> {
    pts.iter().map(|q| [q.x + d[0], q.y + d[1]]).collect()
}

/// Name einer Platte für den Bildschirm („Boden“, „Deckel“ …)
pub fn panel_name(tx: &Texts, name: &str) -> Option<String> {
    let key = format!("gen.3d.p.{name}");
    tx.has_key(&key).then(|| tx.t(&key))
}

/// Platten wie `panels_to_bed` der App: Umriss „outside“, Löcher „inside“, offene Linien „on-line“, jede Platte ein Teil;
/// Reihen mit 5 mm Abstand, höchstens Bettbreite − 20 mm (oder die breiteste Platte). Hat eine Platte keinen eigenen
/// Namen, heißt sie wie der Text `title`
pub fn panel_parts(ps: &[Panel], tx: &Texts, title: &str, bed_w: f64) -> Vec<Part> {
    let max_w = ps.iter().fold(f64::NEG_INFINITY, |m, p| m.max(p.w));
    let pos = rows(&ps.iter().map(|p| (p.w, p.h)).collect::<Vec<_>>(), 5.0, (bed_w - 20.0).max(max_w));
    ps.iter()
        .zip(pos)
        .map(|(p, d)| {
            let mut lines = vec![Line::closed(shifted(&p.pts, d), "outside")];
            for h in p.holes.iter().flatten() {
                lines.push(Line::closed(shifted(h, d), "inside"));
            }
            for l in p.lines.iter().flatten() {
                lines.push(Line::open(shifted(l, d), "on-line"));
            }
            Part { lines, label: panel_name(tx, &p.name).unwrap_or_else(|| tx.t(title)) }
        })
        .collect()
}

/// Platten aus der Antwort einer Rechnung, die JSON liefert (shape_box, birdhouse)
pub fn panels_of(v: &Value) -> Vec<Panel> {
    let pts = |v: &Value| -> Vec<Pt2> { serde_json::from_value(v.clone()).unwrap_or_default() };
    let rings = |v: &Value| -> Option<Vec<Vec<Pt2>>> { v.as_array().map(|a| a.iter().map(pts).collect()) };
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|p| Panel {
                    name: p["name"].as_str().unwrap_or("").to_string(),
                    w: p["w"].as_f64().unwrap_or(0.0),
                    h: p["h"].as_f64().unwrap_or(0.0),
                    pts: pts(&p["pts"]),
                    holes: rings(&p["holes"]),
                    lines: rings(&p["lines"]),
                    at: None,
                    wrap: None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Meldung `{key, vars}` aus einer Rechnung als Text (Zahlen wie JavaScript)
pub fn msg(tx: &Texts, m: &Value) -> String {
    let key = m["key"].as_str().unwrap_or_default();
    let vars: Vec<(&str, String)> = m["vars"]
        .as_object()
        .map(|o| o.iter().map(|(k, v)| (k.as_str(), v.as_f64().map(js_num).unwrap_or_else(|| v.as_str().unwrap_or_default().to_string()))).collect())
        .unwrap_or_default();
    if vars.is_empty() { tx.t(key) } else { tx.tv(key, &vars) }
}

/// Fehlende Text-Schlüssel in allen 7 Sprachen (für die Tests der Generatoren)
#[cfg(test)]
pub fn missing(keys: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for l in ["de", "en", "fr", "es", "it", "nl", "pl", "zh"] {
        let tx = Texts::new(l);
        for k in keys {
            if !tx.has(k) {
                out.push(format!("{l}: {k}"));
            }
        }
    }
    out
}

/// Fläche (Multi) als Linien wie `toShapes` der App: erster Ring jeder Fläche „outside“, die übrigen („Löcher“) „inside“,
/// um `d` verschoben; der doppelte Schlusspunkt fällt weg
pub fn area_lines(area: &crate::polyclip::Multi, d: XY) -> Vec<Line> {
    let mut out = Vec::new();
    for poly in area {
        for (i, ring) in poly.iter().enumerate() {
            let mut pts: Vec<XY> = ring.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect();
            if pts.len() > 1 && pts[0] == pts[pts.len() - 1] {
                pts.pop();
            }
            if pts.len() >= 3 {
                out.push(Line::closed(pts, if i == 0 { "outside" } else { "inside" }));
            }
        }
    }
    out
}
