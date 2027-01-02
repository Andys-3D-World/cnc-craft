//! BEISPIELPROJEKTE zum Öffnen: neun kleine, fertige Zeichnungen für Laser, Fräse und Plasma (Startseite, „Datei →
//! Beispiele“). Sie liegen nicht als Dateien bei, sondern werden beim Öffnen gebaut: aus den Generatoren und einfachen
//! Formen, in der Sprache des Programms und mit den Laser-Ebenen und Werkzeugen des Nutzers. So passen sie immer zum
//! Programm, und kein fremder Wert für Leistung oder Vorschub kommt in die Bibliothek.
use crate::gens::{GenWin, Ctx};
use crate::libdata::{id_of, num, text, Kind, Libs};
use crate::project::{Project, MM_TO_PX};
use crate::shapes;
use crate::texts::Texts;
use serde_json::{json, Value};

pub struct Example {
    pub id: &'static str,
    pub mode: &'static str,
    /// Generator und seine Werte, oder „shapes“ und Formen wie beim KI-Zugriff (mcptools.rs). `@name` = Text
    /// `ex.<id>.<name>`; bei Werkzeugen: `@bit` = kleiner Schaftfräser, `@v` = V-Fräser. `tool`, `tabs` (Haltestege)
    /// und `cut` (Frästiefe) gelten auch für die Teile eines Generators. „pcb“: ein leeres Bett, darüber öffnet sich
    /// „Platine fräsen“ mit den Dateien aus pcbsample.rs
    make: (&'static str, &'static str),
}

pub const LIST: [Example; 9] = [
    Example { id: "tag", mode: "laser", make: ("keychain", r#"{"text":"@text"}"#) },
    Example { id: "box", mode: "laser", make: ("boxgen", r#"{"type":"open","w":85,"d":60,"h":40,"t":3}"#) },
    Example { id: "heart", mode: "laser", make: ("wordArt", r#"{"words":"@words","w":170,"h":155,"min":6}"#) },
    Example { id: "wing", mode: "laser", make: ("wingRibs", r#"{"second":true,"span":260,"n":6}"#) },
    Example {
        id: "sign",
        mode: "mill",
        make: ("shapes", r#"[
            {"type":"rect","x":0,"y":0,"width":180,"height":70,"radius":12,"mode":"outside","depth":8,"tabs":4},
            {"type":"circle","cx":12,"cy":35,"r":2.6,"mode":"inside","depth":8,"tool":"@bit"},
            {"type":"circle","cx":168,"cy":35,"r":2.6,"mode":"inside","depth":8,"tool":"@bit"},
            {"type":"text","text":"@text","font":"Poppins","bold":true,"x":0,"y":0,"height":22,"mode":"vcarve","depth":5,"tool":"@v","fit":[24,14,156,56]}
        ]"#),
    },
    Example {
        id: "coaster",
        mode: "mill",
        make: ("shapes", r#"[
            {"type":"circle","cx":50,"cy":50,"r":50,"mode":"outside","depth":8,"tabs":3},
            {"type":"circle","cx":50,"cy":50,"r":42,"mode":"pocket","depth":3}
        ]"#),
    },
    Example { id: "corner", mode: "mill", make: ("joint", r#"{"kind":"finger","width":80,"thickness":10,"lengthA":70,"lengthB":70,"tool":"@bit","tabs":4,"cut":10}"#) },
    Example { id: "board", mode: "mill", make: ("pcb", "") },
    Example {
        id: "bracket",
        mode: "plasma",
        make: ("shapes", r#"[
            {"type":"polyline","closed":true,"points":[[0,0],[120,0],[120,30],[110,40],[40,40],[40,110],[30,120],[0,120]],"mode":"outside","depth":3},
            {"type":"circle","cx":20,"cy":100,"r":5.5,"mode":"inside","depth":3},
            {"type":"circle","cx":20,"cy":60,"r":5.5,"mode":"inside","depth":3},
            {"type":"circle","cx":60,"cy":20,"r":5.5,"mode":"inside","depth":3},
            {"type":"circle","cx":100,"cy":20,"r":5.5,"mode":"inside","depth":3}
        ]"#),
    },
];

impl Example {
    pub fn is_board(&self) -> bool {
        self.make.0 == "pcb"
    }
}

pub fn get(id: &str) -> Option<&'static Example> {
    LIST.iter().find(|e| e.id == id)
}

/// Werkzeug der Bibliothek: der Schaftfräser, der 3 mm am nächsten kommt (höchstens 4), oder der erste V-Fräser
fn tool<'a>(libs: &'a Libs, v: bool) -> Option<&'a Value> {
    let l = &libs.lib(Kind::Tools).items;
    if v {
        return l.iter().find(|t| text(t, "type") == "vbit");
    }
    let off = |t: &Value| (num(t, "diameter") - 3.0).abs();
    l.iter().filter(|t| text(t, "type") == "endmill" && num(t, "diameter") > 0.5 && num(t, "diameter") <= 4.0).min_by(|a, b| off(a).total_cmp(&off(b)))
}

/// `@…` einsetzen
fn fill(v: &mut Value, e: &Example, tx: &Texts, libs: &Libs) {
    match v {
        Value::Array(l) => l.iter_mut().for_each(|v| fill(v, e, tx, libs)),
        Value::Object(o) => o.values_mut().for_each(|v| fill(v, e, tx, libs)),
        Value::String(s) => {
            let Some(k) = s.strip_prefix('@') else { return };
            *v = match k {
                "v" => tool(libs, true).map_or(Value::Null, |t| id_of(t).into()),
                "bit" => tool(libs, false).map_or(Value::Null, |t| id_of(t).into()),
                k => tx.t(&format!("ex.{}.{k}", e.id)).into(),
            };
        }
        _ => {}
    }
}

/// Beispiel als Projekt; `bed` in mm. Vorne links, 10 mm vom Rand (dort läuft der Fräser außen herum)
pub fn project(id: &str, tx: &Texts, libs: &Libs, bed: [f64; 2], seed: &mut u64) -> Option<Project> {
    let e = get(id)?;
    let mut p = Project::empty();
    p.bed = bed;
    p.data.insert("bed".into(), json!({ "w": bed[0], "h": bed[1] }));
    p.data.insert("machineMode".into(), e.mode.into());
    p.data.insert("laserLayers".into(), Value::Array(libs.lib(Kind::Laser).items.clone()));
    if e.is_board() {
        return Some(p);
    }
    let mut v: Value = serde_json::from_str(e.make.1).ok()?;
    fill(&mut v, e, tx, libs);
    let mut made = if e.make.0 == "shapes" { drawn(v.as_array()?, &tool(libs, false).map_or(Value::Null, |t| id_of(t).into()), tx, bed, seed) } else { generated(e.make.0, &v, tool(libs, false).map_or(3.0, |t| num(t, "diameter")), &mut p, tx, seed)? };
    if made.is_empty() {
        return None;
    }
    let b = shapes::group_bounds(&made)?;
    let edge = 10.0 * MM_TO_PX;
    made.iter_mut().for_each(|s| shapes::translate_shape(s, edge - b.min_x, edge - b.min_y));
    *p.shapes_mut() = made;
    Some(p)
}

/// Was die Karte auf der Startseite zeigt: das Projekt, bei der Platine ihr Kupfer
pub fn picture(id: &str, tx: &Texts, libs: &Libs, bed: [f64; 2]) -> Option<Project> {
    let mut p = project(id, tx, libs, bed, &mut 1)?;
    if get(id)?.is_board() {
        crate::pcbsample::draw(&mut p)?;
    }
    Some(p)
}

/// Generator wie im Fenster, die Teile bleiben als Lauf bearbeitbar
fn generated(key: &str, set: &Value, bit: f64, p: &mut Project, tx: &Texts, seed: &mut u64) -> Option<Vec<Value>> {
    let mode = p.file_mode().to_string();
    let mut win = GenWin::new(|_| None);
    win.set_layers(p);
    win.set_bit((mode == "mill").then_some(bit));
    // manche Generatoren verteilen ihre Teile auf die Breite des Betts: rundum 10 mm Platz lassen
    let c = Ctx { tx, bed: p.bed.map(|v| (v - 20.0).max(50.0)), mode: &mode, tool_d: None };
    let layer = p.cut_layer();
    let (out, made, _) = win.run_headless(key, &set.to_string(), &c, layer.as_deref(), seed)?;
    if !out.ok() {
        return None;
    }
    let mut list = crate::genpost::finish(made.shapes, made.kind, &made.settings, &mode, p, tx, seed);
    crate::genedit::check_made(&mut list, p.bed, &mode, tx);
    crate::genedit::tag_new(&mut list, made.kind, &made.settings, seed);
    tool_and_tabs(&mut list, set);
    Some(list)
}

/// Formen. Gravierter Text ohne V-Fräser in der Bibliothek (ab Werk steht keiner drin) oder ohne seine Schrift nimmt die
/// eingebaute Linien-Schrift und den kleinen Schaftfräser: ausgeräumt fehlte bei 3 mm der Querstrich im „e“
fn drawn(list: &[Value], small: &Value, tx: &Texts, bed: [f64; 2], seed: &mut u64) -> Vec<Value> {
    let k = MM_TO_PX;
    let mut out = vec![];
    for a in list {
        let mut a = a.clone();
        let mut one = crate::mcptools::build(&a, seed, tx, bed);
        if a["type"] == "text" && (one.is_err() || a["tool"].is_null()) {
            a["font"] = crate::singleline::SINGLE_LINE_FONT.into();
            a["bold"] = false.into();
            (a["mode"], a["depth"], a["tool"]) = ("on-line".into(), json!(2), small.clone());
            one = crate::mcptools::build(&a, seed, tx, bed);
        }
        let Ok(mut one) = one else { continue };
        // Text in sein Feld einpassen: so groß wie möglich, in der Mitte
        if let (Some(f), Some(b)) = (a["fit"].as_array(), shapes::group_bounds(&one)) {
            let f: Vec<f64> = f.iter().filter_map(Value::as_f64).map(|v| v * k).collect();
            let (w, h) = (b.max_x - b.min_x, b.max_y - b.min_y);
            let s = ((f[2] - f[0]) / w).min((f[3] - f[1]) / h);
            a["height"] = (a["height"].as_f64().unwrap_or(20.0) * s).into();
            if let Ok(n) = crate::mcptools::build(&a, seed, tx, bed) {
                one = n;
            }
            if let Some(b) = shapes::group_bounds(&one) {
                let d = [(f[0] + f[2] - b.min_x - b.max_x) / 2.0, (f[1] + f[3] - b.min_y - b.max_y) / 2.0];
                one.iter_mut().for_each(|s| shapes::translate_shape(s, d[0], d[1]));
            }
        }
        if crate::mcptools::finish_props(&mut one, &a, &Value::Null, &[]).is_err() {
            continue;
        }
        tool_and_tabs(&mut one, &a);
        out.extend(one);
    }
    out
}

/// `tool` = Kennung des Werkzeugs, `cut` = Frästiefe, `tabs` = Zahl der Haltestege je Umriss
fn tool_and_tabs(list: &mut [Value], a: &Value) {
    for s in list.iter_mut().filter_map(Value::as_object_mut) {
        if let Some(t) = a["tool"].as_str() {
            s.insert("toolId".into(), t.into());
        }
        if let Some(d) = a["cut"].as_f64() {
            s.insert("millingDepth".into(), json!(-d));
        }
        if let Some(n) = a["tabs"].as_f64() {
            s.extend([("tabN".to_string(), json!(n)), ("tabLen".to_string(), json!(5)), ("tabH".to_string(), json!(1.5)), ("tabMode".to_string(), json!("auto"))]);
        }
    }
}

/// Größe in mm
pub fn size(p: &Project) -> [f64; 2] {
    shapes::group_bounds(p.shapes()).map_or([0.0; 2], |b| [(b.max_x - b.min_x) / MM_TO_PX, (b.max_y - b.min_y) / MM_TO_PX])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn all(lang: &str, map: &[(&str, &str)]) -> (Texts, Settings, Vec<(&'static Example, Project)>) {
        let tx = Texts::new(lang);
        let st = Settings::from_map(map.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
        let libs = Libs::load(&st, &tx);
        let list = LIST.iter().map(|e| (e, project(e.id, &tx, &libs, [300.0, 200.0], &mut 7).unwrap_or_else(|| panic!("{lang} {}", e.id)))).collect();
        (tx, st, list)
    }

    /// jedes Beispiel passt auf ein kleines Bett, liegt 10 mm vom Rand und gibt G-Code ohne Fund in der Prüfung
    #[test]
    fn every_example_fits_and_gives_clean_gcode() {
        let mut bad: Vec<String> = vec![];
        for (lang, _) in crate::texts::LANGS {
            let (tx, st, list) = all(lang, &[]);
            // die Platine: eigener Test in pcbwin.rs
            for (e, p) in list.iter().filter(|q| !q.0.is_board()) {
                let what = format!("{lang} {}", e.id);
                let b = shapes::group_bounds(p.shapes()).unwrap();
                let at = [b.min_x, b.min_y, b.max_x, b.max_y].map(|v| v / MM_TO_PX);
                if p.bed_mode(0) != e.mode || (at[0] - 10.0).abs() > 1e-6 || (at[1] - 10.0).abs() > 1e-6 || at[2] > 290.0 || at[3] > 190.0 {
                    bad.push(format!("{what}: {} {at:?}", p.bed_mode(0)));
                }
                // gespeichert und wieder geöffnet: dieselben Formen
                if Project::parse(&p.to_text()).ok().map(|q| q.shapes().to_vec()).as_deref() != Some(p.shapes()) {
                    bad.push(format!("{what}: changed by saving"));
                }
                match (crate::gcode::Job { project: p, settings: &st, tx: &tx, grbl: None }).make() {
                    Ok(m) => {
                        let o = json!({ "kind": e.mode, "sMax": crate::gcode::s_max_now(p, &st, &tx, None), "knife": crate::run::knife_text(&tx) });
                        let l = m.gcode.as_ref().map_or(json!("no G-code"), |c| crate::gcodelint::lint_gcode(c, &serde_json::from_value(o).unwrap()));
                        if l.as_array().is_none_or(|l| !l.is_empty()) {
                            bad.push(format!("{what}: {l:.300}"));
                        }
                    }
                    Err(r) => bad.push(format!("{what}: refused {r:?}")),
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// Texte, Werkzeuge und Tiefen kommen an; Generator-Beispiele bleiben bearbeitbar
    #[test]
    fn signs_use_the_tools_of_the_library() {
        let mut tools = Libs::load(&Settings::from_map(Default::default()), &Texts::new("en")).lib(Kind::Tools).items.clone();
        // ab Werk ohne V-Fräser: Linien-Schrift mit dem 3-mm-Fräser
        let plain = all("en", &[]).2;
        let s = &plain.iter().find(|q| q.0.id == "sign").unwrap().1.shapes()[3..];
        assert!(!s.is_empty() && s.iter().all(|l| l["millingMode"] == "on-line" && l["closed"] != true && l["millingDepth"] == -2.0 && l["toolId"] == tools[0]["id"]), "{:.300}", s[0]);
        tools.push(json!({ "id": "v60", "name": "V 60", "type": "vbit", "diameter": 6, "angle": 60, "flutes": 2, "stepZ": 1, "feedrate": 900, "rpm": 18000 }));
        let (tx, _, list) = all("en", &[("cnc_craft_tool_library", &Value::Array(tools).to_string())]);
        let sign = &list.iter().find(|q| q.0.id == "sign").unwrap().1;
        let s = sign.shapes();
        assert_eq!((s[0]["millingMode"].as_str(), s[0]["millingDepth"].as_f64(), s[0]["tabN"].as_f64()), (Some("outside"), Some(-8.0), Some(4.0)));
        let letters: Vec<&Value> = s[3..].iter().collect();
        assert!(!letters.is_empty() && letters.iter().all(|l| l["millingMode"] == "vcarve" && l["toolId"] == "v60"), "{:.300}", letters[0]);
        // der Schriftzug steht mittig im Schild: 180 × 70 und 10 mm Rand
        let b = shapes::group_bounds(&s[3..]).unwrap();
        let k = MM_TO_PX;
        assert!(((b.min_x + b.max_x) / 2.0 / k - 100.0).abs() < 0.01 && ((b.min_y + b.max_y) / 2.0 / k - 45.0).abs() < 0.01);
        assert!((b.max_x - b.min_x) / k <= 132.5 && (b.max_y - b.min_y) / k <= 42.5);
        // die Eckverbindung hat Platz für den runden Fräser in den Innenecken, Haltestege und ein Werkzeug
        let corner = plain.iter().find(|q| q.0.id == "corner").unwrap().1.shapes();
        let round = |s: &Value| s["points"].as_array().map_or(0, |p| p.len()) > 40;
        assert!(corner.len() == 2 && corner.iter().all(|s| round(s) && s["tabN"] == 4.0 && s["toolId"].is_string() && s["millingDepth"] == -10.0), "{} {:?}", corner.len(), corner.iter().map(|s| (round(s), s["millingDepth"].clone(), s["tabN"].clone(), s["toolId"].clone(), s["millingMode"].clone())).collect::<Vec<_>>());
        // gefräst wird nie mit der Vorgabe des Programms (2 mm): jede Form bringt ihre Tiefe mit
        for (e, p) in list.iter().filter(|q| q.0.mode == "mill") {
            assert!(p.shapes().iter().all(|s| s["millingDepth"].as_f64().is_some_and(|d| d < 0.0)), "{}", e.id);
        }
        for (e, p) in &list {
            let run = p.shapes().iter().all(|s| s.pointer("/gen/type").is_some());
            assert!(e.is_board() || run == (e.make.0 != "shapes"), "{}", e.id);
            for k in ["name", "what", "how"] {
                let key = format!("ex.{}.{k}", e.id);
                assert_ne!(tx.t(&key), key);
            }
        }
    }

    /// nur ein dicker Fräser in der Bibliothek: Linien-Schrift ohne eigenes Werkzeug, und trotzdem ein Projekt
    #[test]
    fn without_a_small_bit_the_letters_are_lines() {
        let one = r#"[{"id":"x","name":"6 mm","type":"endmill","diameter":6,"feed":1000,"plunge":300,"stepdown":2,"stepover":40,"rpm":18000}]"#;
        let (_, _, list) = all("en", &[("cnc_craft_tool_library", one)]);
        let s = list.iter().find(|q| q.0.id == "sign").unwrap().1.shapes().to_vec();
        assert!(s[3..].iter().all(|l| l["millingMode"] == "on-line" && l["toolId"].is_null()), "{:.300}", s[3]);
        assert!(s[1]["toolId"].is_null());
    }
}
