//! HAKEN „LASERN“ JE LASER-EBENE (Diskussion #39, in LightBurn „Output“): Ohne Haken bleibt die Ebene in der Zeichnung, kommt
//! aber nicht in Simulation und Auftrag, z. B. erst nur ein schwaches Rechteck zum Ausrichten, danach das Bild.
//!
//! Der Haken gehört zum Projekt und nicht zur Bibliothek: sonst würde ein anderes Projekt mit derselben Ebene still weniger
//! lasern. Gespeichert sind nur die Kennungen der Ebenen ohne Haken; mit allen Haken steht nichts davon in der Datei. Beim
//! Öffnen ziehen sie mit den Ebenen um (projlib.rs, gcode.rs). Welche Ebene eine Form ohne eigene hat, hängt von der
//! Standard-Ebene ab, deshalb gibt es hier keinen Merker an der Form wie bei den Zeichen-Ebenen (drawlayers.rs).
use crate::project::Project;
use serde_json::{json, Map, Value};

/// Feld der Projektdatei
pub const KEY: &str = "laserOff";
const MAX: usize = 500;

fn parse(v: Option<&Value>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for id in v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if (1..=64).contains(&id.len()) && out.len() < MAX && !out.iter().any(|o| o == id) {
            out.push(id.into());
        }
    }
    out
}

/// Kennungen der Ebenen ohne Haken
pub fn ids(p: &Project) -> Vec<String> {
    parse(p.data.get(KEY))
}

/// Was nach einem Klick im Projekt steht (None = nichts); der Schritt dazu: Editor::set_laser_out
pub fn with(p: &Project, id: &str, on: bool) -> Option<Value> {
    let mut l = ids(p);
    l.retain(|x| x != id);
    if !on {
        l.push(id.into());
    }
    (!l.is_empty()).then(|| json!(l))
}

/// Gehört die Form zu einer Ebene ohne Haken?
pub fn off(off: &[String], layers: &[Value], active: Option<usize>, s: &Value) -> bool {
    !off.is_empty() && crate::costwin::layer_for(layers, active, s).and_then(|l| l.get("id")).and_then(Value::as_str).is_some_and(|id| off.iter().any(|o| o == id))
}

/// Datei: nur Ebenen nennen, die auch darin stehen. Eine unbenutzte könnte auf einem anderen Rechner eine ganz andere sein
pub fn for_file(d: &mut Map<String, Value>) {
    let has = |id: &str| d.get("laserLayers").and_then(Value::as_array).is_some_and(|l| l.iter().any(|x| x["id"] == id));
    let l: Vec<String> = parse(d.get(KEY)).into_iter().filter(|id| has(id)).collect();
    if l.is_empty() {
        d.shift_remove(KEY);
    } else {
        d.insert(KEY.into(), json!(l));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use crate::gcode::{Job, Made};
    use crate::settings::Settings;
    use crate::texts::Texts;

    fn lib() -> Value {
        json!([
            { "id": "a", "name": "Frame", "mode": "line", "power": 5, "speed": 3000 },
            { "id": "b", "name": "Photo", "mode": "fill", "power": 40, "speed": 2000 },
        ])
    }
    fn st(layers: Value, active: &str) -> Settings {
        Settings::from_map([("cnc_craft_laser_layers".to_string(), layers.to_string()), ("cnc_craft_active_laser_layer".to_string(), active.to_string())].into_iter().collect())
    }
    fn rect(id: &str, x: f64, layer: Option<&str>) -> Value {
        let mut s = json!({ "id": id, "type": "rect", "x": x, "y": 40, "w": 60, "h": 40 });
        if let Some(l) = layer {
            s["laserLayerId"] = json!(l);
        }
        s
    }
    fn proj(mode: &str, shapes: Vec<Value>) -> Project {
        Project::parse(&json!({ "format": "cnc-craft-project", "version": 1, "machineMode": mode, "shapes": shapes }).to_string()).ok().unwrap()
    }
    fn job(p: &Project, st: &Settings) -> Made {
        Job { project: p, settings: st, tx: &Texts::new("en"), grbl: None }.make().ok().unwrap()
    }
    fn tick(p: &mut Project, e: &mut Editor, id: &str, on: bool) {
        e.set_laser_out(p, id, on);
    }

    #[test]
    fn a_layer_without_the_tick_is_as_if_its_shapes_were_not_there() {
        let st = st(lib(), "a");
        let all = || vec![rect("r", 40.0, Some("a")), rect("p", 60.0, Some("b")), rect("n", 200.0, None)];
        let (mut p, mut e) = (proj("laser", all()), Editor::new(1));
        let full = job(&p, &st);
        // Ebene „b“ aus: wie ohne ihre Form, dazu ein Hinweis mit dem Namen
        tick(&mut p, &mut e, "b", false);
        let less = job(&proj("laser", vec![rect("r", 40.0, Some("a")), rect("n", 200.0, None)]), &st);
        let now = job(&p, &st);
        assert!(now.gcode.is_some() && now.gcode == less.gcode && now.gcode != full.gcode);
        assert_eq!(now.warnings.len(), less.warnings.len() + 1);
        assert!(now.warnings.last().unwrap().starts_with("1 shape") && now.warnings.last().unwrap().contains("Photo"), "{:?}", now.warnings);
        // Standard-Ebene „a“ aus: nimmt auch die Form ohne eigene Ebene mit
        tick(&mut p, &mut e, "b", true);
        assert_eq!(job(&p, &st).gcode, full.gcode);
        tick(&mut p, &mut e, "a", false);
        assert_eq!(job(&p, &st).gcode, job(&proj("laser", vec![rect("p", 60.0, Some("b"))]), &st).gcode);
        // alle aus: kein Programm, und der Grund steht da
        tick(&mut p, &mut e, "b", false);
        let none = job(&p, &st);
        assert!(none.gcode.is_none() && none.none.starts_with("3 shape"), "{}", none.none);
        // wieder alle an: nichts bleibt in der Datei, der G-Code ist der alte
        tick(&mut p, &mut e, "a", true);
        tick(&mut p, &mut e, "b", true);
        assert!(!p.to_text().contains(KEY));
        assert_eq!(job(&p, &st).gcode, full.gcode);
        // jeder Klick ist ein Schritt zurück
        assert!(e.undo(&mut p) && e.undo(&mut p));
        assert_eq!(ids(&p), ["a", "b"]);
        assert!(e.redo(&mut p));
        assert_eq!(ids(&p), ["b"]);
    }

    /// Diskussion #39: erst nur das Rechteck zum Ausrichten, danach nur das Bild; beide an derselben Stelle
    #[test]
    fn frame_first_and_then_the_picture() {
        let st = st(lib(), "a");
        let mut img = image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 0, 0, 255]));
        img.put_pixel(0, 0, image::Rgba([255, 255, 255, 255]));
        let mut png = std::io::Cursor::new(vec![]);
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        use base64::Engine;
        let src = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.into_inner()));
        let pic = json!({ "id": "i", "type": "image", "points": [{ "x": 50, "y": 50 }, { "x": 90, "y": 50 }, { "x": 90, "y": 90 }, { "x": 50, "y": 90 }], "closed": true, "laserLayerId": "b", "img": {
            "src": src, "pw": 8, "ph": 8, "raster": { "method": "threshold", "threshold": 0.5, "cell": 6, "angle": 0 }, "interval": 0.5, "minPower": 0, "overscan": 2,
            "adjust": { "black": 0, "white": 1, "gamma": 1, "brightness": 0, "contrast": 0, "sharpen": 0, "denoise": 0, "invert": false } } });
        let (mut p, mut e) = (proj("laser", vec![rect("r", 40.0, Some("a")), pic.clone()]), Editor::new(1));
        // nur Zeilen mit einem Punkt: das Rechteck liegt allein genau da, wo es im ganzen Auftrag liegt
        let points = |m: &Made| m.gcode.as_deref().unwrap_or("").lines().filter(|l| l.contains('X') && l.contains('Y')).map(String::from).collect::<Vec<_>>();
        let full = points(&job(&p, &st));
        tick(&mut p, &mut e, "b", false);
        let g = job(&p, &st);
        assert!(points(&g).len() >= 4 && points(&g).iter().all(|l| full.contains(l)), "{:?} {full:?}", points(&g));
        assert_eq!(g.gcode, job(&proj("laser", vec![rect("r", 40.0, Some("a"))]), &st).gcode);
        assert!(g.gcode.is_some());
        tick(&mut p, &mut e, "b", true);
        tick(&mut p, &mut e, "a", false);
        let g = job(&p, &st);
        assert_eq!(g.gcode, job(&proj("laser", vec![pic]), &st).gcode);
        // mit der Leistung der Bild-Ebene (40 %) und nicht mehr mit der des Rechtecks (5 %)
        let has = |t: &str| g.gcode.as_deref().unwrap_or("").lines().any(|l| l.contains(t));
        assert!(has("S400") && !has("S50"), "{} {:?}", g.none, g.gcode);
    }

    #[test]
    fn only_the_laser_looks_at_the_ticks() {
        let st = st(lib(), "a");
        for mode in ["mill", "plasma", "plotter"] {
            let (mut p, mut e) = (proj(mode, vec![rect("r", 40.0, Some("a"))]), Editor::new(1));
            let was = job(&p, &st);
            tick(&mut p, &mut e, "a", false);
            let now = job(&p, &st);
            assert_eq!((now.gcode, now.warnings), (was.gcode, was.warnings), "{mode}");
            assert!(Job { project: &p, settings: &st, tx: &Texts::new("en"), grbl: None }.libraries().lasered(&p.shapes()[0]));
        }
    }

    /// Die Ebene der Datei heißt in der Bibliothek anders: der Haken zieht mit um und trifft nicht die fremde Ebene
    #[test]
    fn the_tick_moves_with_a_renamed_layer() {
        let own = json!([{ "id": "b", "name": "Other", "mode": "line", "power": 90, "speed": 200 }]);
        let file = json!({ "format": "cnc-craft-project", "version": 1, "machineMode": "laser", "shapes": [rect("r", 40.0, Some("a")), rect("p", 60.0, Some("b"))], "laserLayers": lib(), "laserOff": ["b"] });
        let p = Project::parse(&file.to_string()).ok().unwrap();
        let st = st(own, "b");
        let tx = Texts::new("en");
        let j = Job { project: &p, settings: &st, tx: &tx, grbl: None };
        let l = j.libraries();
        assert_eq!(l.bed.iter().map(|s| l.lasered(s)).collect::<Vec<_>>(), [true, false]);
        assert!(l.lasered(&rect("x", 0.0, Some("b"))), "die eigene Ebene „b“ ist eine andere");
        assert!(job(&p, &st).warnings.last().unwrap().contains("Photo"));
        // nach dem Öffnen im Fenster
        let mut q = p.clone();
        let mut libs = crate::libdata::Libs::load(&st, &tx);
        crate::projlib::take_lists(&mut q, &mut libs, &mut Default::default());
        let new = q.shapes()[1]["laserLayerId"].as_str().unwrap().to_string();
        assert!(new != "b" && ids(&q) == [new.clone()], "{new} {:?}", ids(&q));
        // und gespeichert: nur Ebenen, die in der Datei stehen
        q.data.insert(KEY.into(), json!([new, "gone"]));
        assert_eq!(crate::projlib::for_file(&q, &libs, &st)[KEY], json!([new]));
        q.data.insert(KEY.into(), json!(["gone"]));
        assert!(!crate::projlib::for_file(&q, &libs, &st).contains_key(KEY));
    }

    #[test]
    fn odd_files_do_no_harm() {
        assert_eq!(parse(Some(&json!(["a", 3, "", null, "a", "x".repeat(65), "b"]))), ["a", "b"]);
        assert!(parse(Some(&json!("a"))).is_empty() && parse(None).is_empty());
        assert!(!off(&["a".into()], &[], None, &json!({})));
    }
}
