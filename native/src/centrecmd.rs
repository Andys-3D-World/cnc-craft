//! BEFEHL „MITTELLINIE“: die ausgewählten geschlossenen Formen (z. B. ein Text in einer normalen Schrift) werden durch die
//! Linie in der Mitte ihrer Striche ersetzt (Rechnung: core/src/centreline.rs). Die Linien fräsen „auf der Linie“,
//! Punkte (i-Punkte, kleine Kreise) werden Bohrungen mit dem Halbmesser des Punkts. Jede Gruppe (z. B. ein Text) wird für
//! sich gerechnet, alle Formen ohne Gruppe zusammen – innen liegende Umrisse sind dann Löcher (gerade/ungerade).
//! Offene Linien bleiben, wie sie sind. Ein Schritt rückgängig (Strg+Z bringt die Umrisse zurück).
use crate::centreline::{centre_lines, KEEP};
use crate::editcmd::{as_polyline, select_ids, Msg, Sel};
use crate::project::MM_TO_PX;
use crate::shapes::{self, Pt};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Gruppe einer Form ("" = keine)
fn group_of(s: &Value) -> String {
    s.get("groupId").filter(|g| shapes::truthy(Some(g))).map(|g| g.to_string()).unwrap_or_default()
}

pub fn apply(list: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64) -> Vec<Msg> {
    let picked: Vec<usize> = sel.iter().copied().filter(|&i| shapes::is_closed_shape(&list[i])).collect();
    if picked.is_empty() {
        return vec![Msg::new("ctr.select")];
    }
    // je Gruppe die Formen
    let mut units: Vec<Vec<usize>> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for &i in &picked {
        let u = *at.entry(group_of(&list[i])).or_insert(units.len());
        if u == units.len() {
            units.push(Vec::new());
        }
        units[u].push(i);
    }
    let (mut lines, mut dots, mut failed) = (0usize, 0usize, 0usize);
    let mut gone: HashSet<usize> = HashSet::new();
    let mut made: HashMap<usize, Vec<Value>> = HashMap::new();
    // jede Gruppe für sich: auf mehrere Kerne verteilt
    let src: &[Value] = list;
    let found = crate::par::each(units.len(), |u| {
        let loops: Vec<Vec<[f64; 2]>> = units[u]
            .iter()
            .flat_map(|&i| shapes::shape_to_paths(&src[i]))
            .filter(|p| p.closed && p.pts.len() >= 3)
            .map(|p| p.pts.iter().map(|q| [q.x / MM_TO_PX, q.y / MM_TO_PX]).collect())
            .collect();
        centre_lines(&loops, KEEP)
    });
    for (idx, c) in units.iter().zip(found) {
        let Some(c) = c else {
            failed += 1;
            continue;
        };
        if c.lines.is_empty() && c.dots.is_empty() {
            failed += 1;
            continue;
        }
        let like = &list[idx[0]];
        let mut out = Vec::new();
        for (pts, closed) in &c.lines {
            let px: Vec<Pt> = pts.iter().map(|q| Pt { x: q[0] * MM_TO_PX, y: q[1] * MM_TO_PX }).collect();
            let mut s = as_polyline(like, &px, *closed, seed);
            s["millingMode"] = "on-line".into();
            out.push(s);
        }
        for d in &c.dots {
            // Kreis: x, y = Mitte, w = h = Halbmesser
            let mut s = as_polyline(like, &[Pt { x: d[0] * MM_TO_PX, y: d[1] * MM_TO_PX }], false, seed);
            if let Some(o) = s.as_object_mut() {
                o.shift_remove("points");
                o.shift_remove("closed");
            }
            s["type"] = "circle".into();
            s["x"] = (d[0] * MM_TO_PX).into();
            s["y"] = (d[1] * MM_TO_PX).into();
            s["w"] = (d[2] * MM_TO_PX).into();
            s["h"] = (d[2] * MM_TO_PX).into();
            s["millingMode"] = "drill".into();
            out.push(s);
        }
        lines += c.lines.len();
        dots += c.dots.len();
        gone.extend(idx);
        made.insert(idx[0], out);
    }
    if made.is_empty() {
        return vec![Msg::new("ctr.failed")];
    }
    // neue Formen an die Stelle der ersten alten der Gruppe, die alten weg
    let mut ids = Vec::new();
    let mut next: Vec<Value> = Vec::with_capacity(list.len());
    for (i, s) in list.drain(..).enumerate() {
        if let Some(out) = made.remove(&i) {
            ids.extend(out.iter().map(|s| s["id"].clone()));
            next.extend(out);
        }
        if !gone.contains(&i) {
            next.push(s);
        }
    }
    *list = next;
    sel.clear();
    select_ids(list, sel, &ids);
    let mut msg = vec![Msg::nums("ctr.done", &[("n", lines as f64), ("d", dots as f64)])];
    if failed > 0 {
        msg.push(Msg::nums("ctr.someFailed", &[("n", failed as f64)]));
    }
    msg
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn poly(id: &str, pts: &[[f64; 2]], group: Option<&str>) -> Value {
        let mut s = json!({ "id": id, "type": "polyline", "closed": true, "millingMode": "outside",
            "points": pts.iter().map(|q| json!({ "x": q[0] * MM_TO_PX, "y": q[1] * MM_TO_PX })).collect::<Vec<_>>() });
        if let Some(g) = group {
            s["groupId"] = g.into();
        }
        shapes::update_polyline_bounds(&mut s);
        s
    }
    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<[f64; 2]> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }

    #[test]
    fn outlines_become_centre_lines_on_the_line_and_dots_become_holes() {
        // a text-like group: an "i" (stem and square dot) plus a drawn ring, and an open line that stays
        let mut list = vec![
            poly("stem", &rect(0.0, 0.0, 3.0, 20.0), Some("t1")),
            poly("dot", &rect(0.0, 23.0, 3.0, 26.0), Some("t1")),
            json!({ "id": "open", "type": "line", "x": 0, "y": 0, "w": 10, "h": 0, "millingMode": "on-line" }),
            poly("outer", &rect(40.0, 0.0, 60.0, 20.0), None),
            poly("inner", &rect(44.0, 4.0, 56.0, 16.0), None),
        ];
        let mut sel: Sel = [0, 1, 2, 3, 4].into_iter().collect();
        let mut seed = 7;
        let msg = apply(&mut list, &mut sel, &mut seed);
        assert_eq!(msg, vec![Msg::nums("ctr.done", &[("n", 2.0), ("d", 1.0)])]);
        // stem line + dot hole of the "i" first, the open line stays, then the ring
        let kinds: Vec<(String, String, bool)> = list.iter().map(|s| (s["type"].as_str().unwrap().into(), s["millingMode"].as_str().unwrap().into(), shapes::truthy(s.get("closed")))).collect();
        assert_eq!(kinds, vec![
            ("polyline".into(), "on-line".into(), false),
            ("circle".into(), "drill".into(), false),
            ("line".into(), "on-line".into(), false),
            ("polyline".into(), "on-line".into(), true),
        ]);
        assert_eq!(list[0]["groupId"], "t1");
        assert!(list[3].get("groupId").is_none());
        // the dot sits in the middle of the square with half its width
        assert!((list[1]["x"].as_f64().unwrap() - 1.5 * MM_TO_PX).abs() < 0.02 && (list[1]["w"].as_f64().unwrap() - 1.5 * MM_TO_PX).abs() < 0.02);
        // the new shapes are selected, the open line is not
        assert_eq!(sel.iter().copied().collect::<Vec<_>>(), vec![0, 1, 3]);
    }

    /// real fonts: every letter gets a centre line inside its outline, quickly. With CTR_SVG=file.svg the result is drawn
    #[test]
    fn real_fonts_give_lines_inside_the_letters() {
        use crate::polyclip::Multi;
        let mut svg = String::new();
        let mut y0 = 0.0;
        for font in ["Open Sans", "Pacifico", "Arvo", "Bebas Neue"] {
            let Ok((v, _)) = crate::fontlib::plate_text("Hallo Mia 8!", font, false, 140.0) else { continue };
            let area: Multi = serde_json::from_value(v["area"].clone()).unwrap_or_default();
            let all: Vec<[f64; 2]> = area.iter().flatten().flatten().copied().collect();
            if all.is_empty() {
                continue;
            }
            let (lo, hi) = all.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[1]), b.max(q[1])));
            // scaled to 30 mm high
            let k = 30.0 / (hi - lo);
            let loops: Vec<Vec<[f64; 2]>> = area.iter().flatten().map(|r| r.iter().map(|q| [q[0] * k, (q[1] - lo) * k + y0]).collect()).collect();
            let t = std::time::Instant::now();
            let c = centre_lines(&loops, KEEP).unwrap_or_else(|| panic!("{font}: no centre line"));
            assert!(t.elapsed().as_secs_f64() < 5.0, "{font}: slow");
            assert!(c.lines.len() >= 9, "{font}: {} lines", c.lines.len());
            // every point of every line lies inside the letters (even/odd)
            let inside = |p: [f64; 2]| loops.iter().filter(|l| shapes::point_in_path(p[0], p[1], &l.iter().map(|q| Pt { x: q[0], y: q[1] }).collect::<Vec<_>>())).count() % 2 == 1;
            for (l, _) in &c.lines {
                assert!(l.iter().all(|p| inside(*p)), "{font}: line outside the letters");
            }
            for l in &loops {
                svg += &format!("<polygon points='{}' fill='#ddd' stroke='#888' stroke-width='0.1'/>", l.iter().map(|q| format!("{:.2},{:.2}", q[0], q[1])).collect::<Vec<_>>().join(" "));
            }
            for (l, closed) in &c.lines {
                let tag = if *closed { "polygon" } else { "polyline" };
                svg += &format!("<{tag} points='{}' fill='none' stroke='red' stroke-width='0.3'/>", l.iter().map(|q| format!("{:.2},{:.2}", q[0], q[1])).collect::<Vec<_>>().join(" "));
            }
            for d in &c.dots {
                svg += &format!("<circle cx='{:.2}' cy='{:.2}' r='{:.2}' fill='blue'/>", d[0], d[1], d[2]);
            }
            y0 += 36.0;
        }
        if let Ok(p) = std::env::var("CTR_SVG") {
            let _ = std::fs::write(p, format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='-5 -5 260 {}' width='1300' style='background:white'><g transform='translate(0 {}) scale(1 -1)'>{svg}</g></svg>", y0 + 10.0, y0));
        }
    }

    #[test]
    fn nothing_closed_selected_says_so() {
        let mut list = vec![json!({ "id": "open", "type": "line", "x": 0, "y": 0, "w": 10, "h": 0 })];
        let mut sel: Sel = [0].into_iter().collect();
        assert_eq!(apply(&mut list, &mut sel, &mut 1), vec![Msg::new("ctr.select")]);
        assert_eq!(list.len(), 1);
    }
}
