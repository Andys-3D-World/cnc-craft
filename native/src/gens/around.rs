//! WAS BEIM ÖFFNEN EINES GENERATORS UM DAS FENSTER HERUM GILT: Auswahl (als Fläche, als Rahmen, das eine Bild), Laser-Ebenen
//! und die zuletzt erstellte Box. Wie selection_area/take_of in src-ui/gens3.rs (eigene Form aus der Auswahl), sel_info in
//! gens5.rs (Puzzle über der Auswahl) und last_box in gens2.rs (Fächer-Einsatz). Beim Bearbeiten eines Laufs ist die
//! Auswahl wie in der App leer (ausgewählt ist dann der alte Lauf selbst).
use super::orn::Packed;
use crate::polyclip::{self, Multi, Op};
use crate::project::MM_TO_PX;
use crate::shapebox::{pack_area, sized_area};
use crate::shapes::{shape_bounds, shape_to_paths};
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct Around {
    /// Auswahl als gepackte eigene Form, 100 mm breit (leer = keine geschlossene Kontur ausgewählt)
    pub take: Packed,
    /// Rahmen der Auswahl in mm: x, y, Breite, Höhe (nur, wenn größer als 1 × 1 mm)
    pub rect: Option<[f64; 4]>,
    /// genau ein Bild in der Auswahl
    pub image: Option<Value>,
    /// nur dieses eine ungedrehte Bild ist ausgewählt: in der Vorschau zeigen
    pub alone: bool,
    /// Laser-Ebenen des Projekts
    pub layers: Vec<Value>,
    /// gespeicherte Werte der zuletzt erstellten Box
    pub last_box: Option<Value>,
}

/// geschlossene Konturen der Auswahl als Fläche (gerade/ungerade), in mm
pub fn selection_area(sel: &[&Value]) -> Multi {
    let mut rings: Vec<Multi> = Vec::new();
    for p in sel.iter().flat_map(|s| shape_to_paths(s)) {
        if !p.closed || p.pts.len() < 3 {
            continue;
        }
        let mut r: Vec<[f64; 2]> = p.pts.iter().map(|q| [q.x / MM_TO_PX, q.y / MM_TO_PX]).collect();
        r.push(r[0]);
        rings.push(vec![vec![r]]);
    }
    if rings.is_empty() {
        return Vec::new();
    }
    polyclip::run(Op::Xor, &rings).unwrap_or_default()
}

/// eigene Form aus der Auswahl: auf 100 mm Breite gebracht und gepackt (höchstens etwa 700 Punkte), sonst leer
pub fn take_of(sel: &[&Value]) -> Packed {
    let area = selection_area(sel);
    if area.is_empty() {
        return Vec::new();
    }
    pack_area(&sized_area(&area, 100.0, 0.0), 700.0)
}

impl Around {
    pub fn of(sel: &[&Value], layers: Vec<Value>) -> Around {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for q in sel.iter().filter_map(|s| shape_bounds(s)) {
            b = [b[0].min(q.min_x), b[1].min(q.min_y), b[2].max(q.max_x), b[3].max(q.max_y)];
        }
        // ohne Auswahl ist die Breite −∞ und fällt hier mit weg
        let rect = (b[2] - b[0] > 2.0 && b[3] - b[1] > 2.0).then(|| [b[0] / MM_TO_PX, b[1] / MM_TO_PX, (b[2] - b[0]) / MM_TO_PX, (b[3] - b[1]) / MM_TO_PX]);
        let imgs: Vec<&&Value> = sel.iter().filter(|s| s.get("type").and_then(Value::as_str) == Some("image")).collect();
        let image = (imgs.len() == 1).then(|| (**imgs[0]).clone());
        let y = |s: &Value, i: usize| s["points"][i]["y"].as_f64().unwrap_or(f64::NAN);
        let alone = sel.len() == 1 && image.as_ref().is_some_and(|s| (y(s, 0) - y(s, 1)).abs() < 1e-6);
        Around { take: take_of(sel), rect, image, alone, layers, last_box: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Value {
        json!({ "id": "a", "type": "polyline", "closed": true, "points": [{ "x": x, "y": y }, { "x": x + w, "y": y }, { "x": x + w, "y": y + h }, { "x": x, "y": y + h }], "x": x, "y": y, "w": w, "h": h, "rotation": 0 })
    }

    #[test]
    fn selection_becomes_a_shape_100_mm_wide() {
        let (a, b) = (rect(20.0, 20.0, 40.0, 20.0), rect(30.0, 25.0, 10.0, 10.0));
        let mut open = rect(0.0, 0.0, 500.0, 500.0);
        open["closed"] = false.into();
        let t = take_of(&[&a, &b, &open]);
        // Rechteck 20 × 10 mm mit Loch, auf 100 mm Breite: außen 100 × 50, Loch 25 × 25 bei (25, 12,5)
        assert_eq!(t.len(), 2);
        let span = |r: &Vec<[f64; 2]>, k: usize| (r.iter().map(|q| q[k]).fold(f64::MAX, f64::min), r.iter().map(|q| q[k]).fold(f64::MIN, f64::max));
        assert_eq!((span(&t[0], 0), span(&t[0], 1)), ((0.0, 100.0), (0.0, 50.0)));
        assert_eq!((span(&t[1], 0), span(&t[1], 1)), ((25.0, 50.0), (12.5, 37.5)));
        assert!(take_of(&[&open]).is_empty() && take_of(&[]).is_empty());
    }

    #[test]
    fn frame_and_the_one_picture() {
        let mut im = rect(20.0, 40.0, 100.0, 60.0);
        im["type"] = "image".into();
        let other = rect(0.0, 0.0, 10.0, 10.0);
        let one = Around::of(&[&im], vec![]);
        assert_eq!(one.rect, Some([10.0, 20.0, 50.0, 30.0]));
        assert!(one.alone && one.image.is_some());
        let two = Around::of(&[&im, &other], vec![]);
        assert!(!two.alone && two.image.is_some());
        assert!(Around::of(&[&im, &im], vec![]).image.is_none());
        assert!(Around::of(&[&rect(0.0, 0.0, 2.0, 50.0)], vec![]).rect.is_none());
        assert!(Around::of(&[], vec![]).rect.is_none());
    }
}
