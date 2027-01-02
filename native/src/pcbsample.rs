//! BEISPIEL-PLATINE zum Ausprobieren von „Platine fräsen“: eigene Zeichnung, 50 × 35 mm, zwei LEDs mit Vorwiderständen,
//! Taster und Klemme. Breite Bahnen (1 mm) und mindestens 1,5 mm Abstand, damit sie auch mit einem 1-mm-Fräser geht.
//! Klemme und Taster haben ihre Bahnen unten, weil sie oben auf ihren Lötaugen sitzen; W1 ist ein Stück Draht, das beide
//! Seiten verbindet (gefräste Löcher haben innen kein Kupfer). Das Beispiel öffnet das Fenster mit diesen Dateien
//! (projsafe.rs), eingefügt wird erst mit „Einfügen“.
use crate::pcbcore::{self as pc, Core, PcbFile};
use crate::project::{Project, MM_TO_PX};
use serde_json::{json, Value};

const FILES: [(&str, &str); 7] = [
    ("F_Cu.gbr", include_str!("pcbsample/F_Cu.gbr")),
    ("B_Cu.gbr", include_str!("pcbsample/B_Cu.gbr")),
    ("Edge_Cuts.gbr", include_str!("pcbsample/Edge_Cuts.gbr")),
    ("drill.drl", include_str!("pcbsample/drill.drl")),
    ("F_Mask.gbr", include_str!("pcbsample/F_Mask.gbr")),
    ("B_Mask.gbr", include_str!("pcbsample/B_Mask.gbr")),
    ("F_Silkscreen.gbr", include_str!("pcbsample/F_Silkscreen.gbr")),
];

pub fn files() -> Vec<PcbFile> {
    FILES.iter().filter_map(|(name, text)| pc::read_file(name, text)).collect()
}

/// Bild für die Karte auf der Startseite: Umriss, Löcher und das Kupfer der Oberseite
pub fn draw(p: &mut Project) -> Option<()> {
    let tools = [json!({ "id": "a", "type": "endmill", "diameter": 0.5 })];
    let mut c = Core { files: files(), o: pc::opts(None, &tools), ..Default::default() };
    c.board_and_holes(&tools);
    let copper = pc::isolate(&c.iso_job(0, &tools).ok()?)?;
    let b = c.board.as_ref()?;
    let n = |v: &Value, k: &str| v[k].as_f64().unwrap_or(0.0) * MM_TO_PX;
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let mut out: Vec<Value> = vec![];
    for l in list(&b["loops"]).iter().chain(&list(&copper["copper"])) {
        let pts: Vec<Value> = list(l).iter().map(|q| json!({ "x": n(q, "x"), "y": n(q, "y") })).collect();
        let mut s = json!({ "id": format!("b{}", out.len()), "type": "polyline", "points": pts, "closed": true, "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0 });
        crate::shapes::update_polyline_bounds(&mut s);
        out.push(s);
    }
    for h in list(&b["holes"]) {
        let r = n(&h, "d") / 2.0;
        out.push(json!({ "id": format!("b{}", out.len()), "type": "circle", "x": n(&h, "x"), "y": n(&h, "y"), "w": r, "h": r, "rotation": 0 }));
    }
    *p.shapes_mut() = out;
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files are read the way a user's own files are, and every gap leaves room for a 1 mm cutter on both sides
    #[test]
    fn the_sample_board_is_complete_and_coarse_enough() {
        let tools = [json!({ "id": "a", "type": "endmill", "diameter": 1 })];
        let mut c = Core { files: files(), o: pc::opts(None, &tools), ..Default::default() };
        assert_eq!(c.files.iter().map(|f| f.role.as_str()).collect::<Vec<_>>(), ["top", "bottom", "outline", "drill", "maskTop", "maskBottom", "silkTop"]);
        for k in ["side", "maskOn", "silkOn"] {
            c.o.insert(k.into(), if k == "side" { json!("both") } else { json!(true) });
        }
        c.board_and_holes(&tools);
        let b = c.board.as_ref().unwrap();
        let x = |k: &str| b["box"][k].as_f64().unwrap();
        assert!((x("x1") - x("x0") - 50.0).abs() < 0.01 && (x("y1") - x("y0") - 35.0).abs() < 0.01, "{}", b["box"]);
        assert_eq!((b["loops"].as_array().unwrap().len(), b["open"].as_f64()), (1, Some(0.0)));
        assert_eq!(c.sizes(), [(1.0, 13), (1.3, 2), (3.2, 4)]);
        for w in c.work(&tools).unwrap() {
            let i = w.side;
            c.made[i] = pc::make(w).unwrap();
        }
        let tx = crate::texts::Texts::new("en");
        assert_eq!(c.bridges(&tx), Vec::<String>::new());
        // separate pieces of copper: 15 pads, joined by the tracks of that side
        let islands = |i: usize| c.made[i].iso.as_ref().unwrap()["copper"].as_array().unwrap().len();
        assert_eq!((islands(0), islands(1)), (11, 11));
        assert!(c.made.iter().all(|m| m.mask.as_ref().unwrap().edges.len() == 15));
        assert!(c.made[0].silk.as_ref().unwrap().as_array().unwrap().len() > 30);
    }
}
