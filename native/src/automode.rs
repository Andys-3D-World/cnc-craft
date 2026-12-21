//! BEARBEITUNG VORSCHLAGEN (Idee aus Millwise, kein Code übernommen): setzt für die gewählten Formen – ohne Auswahl für
//! alle – die Fräsart nach der Lage in der Zeichnung. Offene Linien „auf der Linie“, geschlossene nach Verschachtelung:
//! außen liegende Umrisse „außen“, Löcher darin „innen“, eine Form im Loch wieder „außen“ usw. (wie beim Einlesen,
//! `depths` in import.rs). Texte (Gruppe „text-…“), Bilder und Formen, die die Fräse nicht kennt, bleiben, wie sie sind.
//! Es wird nur `millingMode` gesetzt; der Schritt lässt sich rückgängig machen.
use crate::editcmd::{Msg, Sel};
use crate::shapes::{self, Pt};
use serde_json::Value;

/// eine geschlossene Form: Umriss, Fläche, Rahmen
struct Closed {
    i: usize,
    pts: Vec<Pt>,
    area: f64,
    bx: [f64; 4],
}

fn is_text(s: &Value) -> bool {
    s.get("groupId").and_then(Value::as_str).is_some_and(|g| g.starts_with("text-"))
}

/// Vorschlag je Form: (Nummer, Fräsart). Nur Formen aus `idx`, verschachtelt wird mit allen Formen der Zeichnung
pub fn suggest(list: &[Value], idx: &[usize]) -> Vec<(usize, &'static str)> {
    let mut closed: Vec<Closed> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for (i, s) in list.iter().enumerate() {
        if is_text(s) || !matches!(s.get("type").and_then(Value::as_str), Some("polyline" | "circle" | "line" | "arc" | "rect" | "ellipse")) {
            continue;
        }
        let Some(p) = shapes::shape_to_paths(s).into_iter().next() else { continue };
        if !p.closed {
            open.push(i);
            continue;
        }
        if p.pts.len() < 3 || p.pts.iter().any(|q| !q.x.is_finite() || !q.y.is_finite()) {
            continue;
        }
        let bx = p.pts.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
        closed.push(Closed { i, area: shapes::path_area(&p.pts).abs(), pts: p.pts, bx });
    }
    let mut out = Vec::new();
    for c in &closed {
        if !idx.contains(&c.i) {
            continue;
        }
        let probe = c.pts[0];
        let depth = closed
            .iter()
            .filter(|o| o.i != c.i && o.area > c.area)
            .filter(|o| probe.x >= o.bx[0] && probe.x <= o.bx[2] && probe.y >= o.bx[1] && probe.y <= o.bx[3])
            .filter(|o| shapes::point_in_path(probe.x, probe.y, &o.pts))
            .count();
        out.push((c.i, if depth % 2 == 0 { "outside" } else { "inside" }));
    }
    out.extend(open.into_iter().filter(|i| idx.contains(i)).map(|i| (i, "on-line")));
    out.sort_by_key(|(i, _)| *i);
    out
}

/// Befehl „Bearbeitung vorschlagen“: Auswahl (sonst alles) bekommt ihre Fräsart; Meldung mit den Zahlen
pub fn apply(list: &mut [Value], sel: &mut Sel) -> Vec<Msg> {
    let idx: Vec<usize> = if sel.is_empty() { crate::drawlayers::open(list) } else { sel.iter().copied().collect() };
    let plan = suggest(list, &idx);
    if plan.is_empty() {
        return vec![Msg::new("auto.none")];
    }
    let (mut o, mut n, mut l, mut changed) = (0.0, 0.0, 0.0, 0.0);
    for (i, mode) in &plan {
        let s = &mut list[*i];
        if s.get("millingMode").and_then(Value::as_str) != Some(mode) {
            changed += 1.0;
        }
        s["millingMode"] = (*mode).into();
        match *mode {
            "outside" => o += 1.0,
            "inside" => n += 1.0,
            _ => l += 1.0,
        }
    }
    vec![Msg::nums("auto.done", &[("out", o), ("in", n), ("line", l), ("changed", changed)])]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rect(x: f64, y: f64, w: f64, h: f64, mode: &str) -> Value {
        json!({ "type": "polyline", "closed": true, "millingMode": mode,
            "points": [{ "x": x, "y": y }, { "x": x + w, "y": y }, { "x": x + w, "y": y + h }, { "x": x, "y": y + h }] })
    }

    /// plate with a hole, an island in the hole, a circle hole, an open line, a text letter and a second plate
    #[test]
    fn modes_follow_the_nesting() {
        let mut list = vec![
            rect(0.0, 0.0, 200.0, 100.0, "on-line"),
            rect(20.0, 20.0, 60.0, 60.0, "outside"),
            rect(40.0, 40.0, 20.0, 20.0, "inside"),
            json!({ "type": "circle", "x": 150, "y": 50, "w": 10, "h": 10, "millingMode": "outside" }),
            json!({ "type": "line", "x": 100, "y": 10, "w": 50, "h": 0, "millingMode": "outside" }),
            json!({ "type": "polyline", "closed": true, "groupId": "text-1", "millingMode": "vcarve", "points": [{ "x": 120, "y": 70 }, { "x": 130, "y": 70 }, { "x": 125, "y": 80 }] }),
            rect(300.0, 0.0, 50.0, 50.0, "pocket"),
        ];
        let mut sel = Sel::new();
        let msg = apply(&mut list, &mut sel);
        let modes: Vec<&str> = list.iter().map(|s| s["millingMode"].as_str().unwrap()).collect();
        assert_eq!(modes, ["outside", "inside", "outside", "inside", "on-line", "vcarve", "outside"]);
        assert_eq!(msg[0].key, "auto.done");
        assert_eq!(msg[0].vars, vec![("out", "3".to_string()), ("in", "2".into()), ("line", "1".into()), ("changed", "6".into())]);
        // only the selection changes, but the nesting still counts the whole drawing
        list[2]["millingMode"] = "pocket".into();
        list[0]["millingMode"] = "pocket".into();
        let mut sel: Sel = [2].into_iter().collect();
        apply(&mut list, &mut sel);
        assert_eq!((list[0]["millingMode"].as_str(), list[2]["millingMode"].as_str()), (Some("pocket"), Some("outside")));
        // nothing to do
        let mut none = vec![json!({ "type": "image", "x": 0, "y": 0, "w": 10, "h": 10 })];
        assert_eq!(apply(&mut none, &mut Sel::new())[0].key, "auto.none");
    }
}
