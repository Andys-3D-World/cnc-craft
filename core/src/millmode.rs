//! BAHN-KORREKTUR (früher in src/offsetModes.ts): welche Bahn bekommt jede Form der Auswahl – außen, innen, Mitte, Tasche …
//! „Teil“ wie in Estlcam: äußere Kontur außen, Loch innen, Insel im Loch wieder außen.

use crate::edgerows::Outline;
use crate::shapes::{is_closed_shape, path_area, shape_to_paths, Pt};
use serde_json::{json, Value};

/// Wie tief liegt jede Kontur in anderen? 0 = außen, 1 = Loch, 2 = Insel im Loch …
fn depths(shapes: &[&Value]) -> Vec<usize> {
    let paths: Vec<Vec<Pt>> = shapes
        .iter()
        .map(|s| {
            shape_to_paths(s)
                .into_iter()
                .next()
                .map(|p| p.pts)
                .unwrap_or_default()
        })
        .collect();
    let areas: Vec<f64> = paths.iter().map(|p| path_area(p).abs()).collect();
    let outlines: Vec<Outline> = paths.iter().map(|p| Outline::of(p)).collect();
    let depth = |i: usize| {
        let Some(probe) = paths[i].first() else {
            return 0;
        };
        (0..paths.len())
            .filter(|&j| {
                j != i && areas[j] > areas[i] && outlines[j].holds(probe.x, probe.y)
            })
            .count()
    };
    (0..paths.len()).map(depth).collect()
}

/// Befehl "mill_modes": `{ mode, shapes }` → je Form die neue Bahn (`millingMode`), null = bleibt, wie sie ist
pub fn run(a: &Value) -> Result<Value, String> {
    let mode = a["mode"].as_str().unwrap_or("");
    let shapes = a["shapes"].as_array().ok_or("shapes")?;
    let closed: Vec<&Value> = shapes.iter().filter(|s| is_closed_shape(s)).collect();
    // nur „Teil“ fragt danach, ob etwas in etwas anderem liegt
    let mut depth = if mode == "part" {
        depths(&closed)
    } else {
        vec![]
    }
    .into_iter();
    let one = |s: &Value| {
        let arc = s["type"] == "arc";
        Some(match mode {
            // Planfräsen nimmt das umgebende Rechteck – geht mit jeder Form
            "face" => "face",
            // T-Nut: jede Form auf der Linie
            "tslot" => "tslot",
            // Bohren nur bei geschlossenen Formen (Mitte)
            "drill" if !is_closed_shape(s) => return None,
            "part" if arc => "outside",
            "hole" if arc => "inside",
            _ if !is_closed_shape(s) => "on-line",
            "part" => ["outside", "inside"][depth.next().unwrap_or(0) % 2],
            "hole" => "inside",
            "engrave" => "on-line",
            "pocket" => "pocket",
            "vcarve" => "vcarve",
            "drill" => "drill",
            _ => return None,
        })
    };
    Ok(json!(shapes.iter().map(one).collect::<Vec<_>>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes() {
        let rect = |x: f64, w: f64| json!({ "type": "rect", "x": x, "y": x, "w": w, "h": w });
        // Teil mit Loch, Insel im Loch und Loch darin, daneben ein Teil; offene Linie, Bogen, Bild
        let pts = json!([{ "x": 0, "y": 0 }, { "x": 5, "y": 5 }]);
        let shapes = json!([
            rect(10.0, 80.0),
            { "type": "line", "x": 0, "y": 0, "w": 9, "h": 9 },
            rect(0.0, 100.0),
            { "type": "circle", "x": 50, "y": 50, "w": 30 },
            rect(200.0, 10.0),
            { "type": "arc", "x": 0, "y": 0, "w": 9, "h": 0, "midX": 4, "midY": 4 },
            { "type": "polyline", "closed": false, "points": pts, "x": 0, "y": 0, "w": 5, "h": 5 },
            { "type": "image", "x": 0, "y": 0, "w": 5, "h": 5 },
            rect(45.0, 10.0),
        ]);
        let go = |mode: &str| run(&json!({ "mode": mode, "shapes": shapes })).unwrap();
        assert_eq!(
            go("part"),
            json!([
                "inside", "on-line", "outside", "outside", "outside", "outside", "on-line",
                "on-line", "inside"
            ])
        );
        assert_eq!(
            go("hole"),
            json!([
                "inside", "on-line", "inside", "inside", "inside", "inside", "on-line", "on-line",
                "inside"
            ])
        );
        assert_eq!(
            go("drill"),
            json!(["drill", null, "drill", "drill", "drill", null, null, null, "drill"])
        );
        assert_eq!(go("face"), json!(vec!["face"; 9]));
        assert_eq!(go("tslot"), json!(vec!["tslot"; 9]));
        for (mode, want) in [
            ("engrave", "on-line"),
            ("pocket", "pocket"),
            ("vcarve", "vcarve"),
        ] {
            assert_eq!(
                go(mode),
                json!([want, "on-line", want, want, want, "on-line", "on-line", "on-line", want]),
                "{mode}"
            );
        }
        // gleich große Formen übereinander liegen nicht ineinander
        assert_eq!(
            run(&json!({ "mode": "part", "shapes": [rect(0.0, 10.0), rect(0.0, 10.0)] })).unwrap(),
            json!(["outside", "outside"])
        );
    }
}
