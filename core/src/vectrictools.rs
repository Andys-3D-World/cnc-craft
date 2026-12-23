//! WERKZEUGLISTEN AUS VECTRIC (VCarve, Aspire, Cut2D; Datei .vtdb) – Art, Maße in mm, Schneiden und Schnittwerte passend zum
//! Material, wie fusiontools.rs für Fusion 360. Die Datei ist eine SQLite-Datenbank (sqliteread.rs).
//!
//! Vectric beschreibt die Datei nicht. Tabellen und Felder stammen aus einer öffentlich gezeigten Tabellen-Liste und den
//! Namens-Platzhaltern in Vectrics Hilfe; sicher belegt sind Zoll, Zoll/min und die Arten Kugel, Schaft, V, Gravur, Bohrer.
//! Darum steht im Fenster immer der Hinweis, die Werte zu vergleichen. (Vectric, VCarve und Aspire sind Marken von Vectric;
//! gelesen wird nur die Datei des Nutzers.)
//!
//! Winkel: beim V-Fräser und Bohrer steht der ganze Winkel in der Datei, bei Gravur und konischem Kugelfräser der Winkel je
//! Seite – CNC Craft kennt nur den ganzen.
use crate::jsmath::{js_num, js_round};
use crate::sqliteread::{Cell, Db, Row};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

/// Art in der Datei → (Art bei uns, Name für {Tool Type}). Was fehlt (Formfräser, Diamant, Laser, Gewinde), wird übersprungen
fn kind(n: f64) -> Option<(&'static str, &'static str)> {
    Some(match n as i64 {
        0 => ("ball", "Ball Nose"),
        1 => ("endmill", "End Mill"),
        2 => ("bullnose", "Radiused End Mill"),
        3 => ("vbit", "V-Bit"),
        4 => ("vbit", "Engraving"),
        5 => ("taper", "Tapered Ball Nose"),
        6 => ("drill", "Drill"),
        _ => return None,
    })
}
/// Einheit einer Geschwindigkeit → mm/min
fn rate(units: f64) -> Option<f64> {
    [60.0, 1.0, 1000.0, 25.4 * 60.0, 25.4, 304.8].get(units as usize).copied().filter(|_| units >= 0.0)
}
const RATE_NAMES: [&str; 6] = ["mm/sec", "mm/min", "m/min", "inches/sec", "inches/min", "feet/min"];

fn num(r: &Row, k: &str) -> Option<f64> {
    r.get(k).and_then(Cell::num)
}
fn text(r: &Row, k: &str) -> Option<String> {
    r.get(k).and_then(Cell::text)
}
fn round4(v: f64) -> f64 {
    js_round(v * 10000.0) / 10000.0
}

/// Zahl nach dem Muster in {Diameter|0.00}: so viele Stellen, vorne mit Nullen; „F“ = Bruch in Zoll
fn masked(v: f64, m: &str) -> String {
    if m.eq_ignore_ascii_case("f") {
        for d in [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0] {
            let n = v * d;
            if (n - n.round()).abs() < 1e-3 {
                let (n, d) = (n.round() as i64, d as i64);
                let (whole, rest) = (n / d, n % d);
                return match (whole, rest) {
                    (_, 0) => whole.to_string(),
                    (0, _) => format!("{rest}/{d}"),
                    _ => format!("{whole} {rest}/{d}"),
                };
            }
        }
    }
    if m.is_empty() || !m.chars().all(|c| c == '0' || c == '.') {
        return js_num(round4(v));
    }
    let (a, b) = m.split_once('.').unwrap_or((m, ""));
    let (a, b) = (a.len().min(9), b.len().min(9));
    let s = format!("{v:.b$}");
    let s = if a == 0 { s.strip_prefix('0').unwrap_or(&s).to_string() } else { s };
    let width = if b > 0 { a + 1 + b } else { a };
    format!("{}{s}", "0".repeat(width.saturating_sub(s.len())))
}

/// Namens-Muster wie `{Tool Type} ({Diameter|0.00}{Units Short})` ausfüllen; Unbekanntes bleibt leer
fn fill(format: &str, val: impl Fn(&str) -> Option<Result<f64, String>>) -> String {
    let (mut out, mut rest) = (String::new(), format);
    while let Some(a) = rest.find('{') {
        out += &rest[..a];
        let Some(b) = rest[a..].find('}') else {
            rest = &rest[a..];
            break;
        };
        let (name, m) = rest[a + 1..a + b].split_once('|').unwrap_or((&rest[a + 1..a + b], ""));
        match val(name.trim()) {
            Some(Ok(v)) => out += &masked(v, m.trim()),
            Some(Err(s)) => out += &match m.trim() {
                "U" => s.to_uppercase(),
                "L" => s.to_lowercase(),
                _ => s,
            },
            None => {}
        }
        rest = &rest[a + b + 1..];
    }
    out += rest;
    out.replace("()", "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Schnittwerte in mm und mm/min
#[derive(Default, Clone)]
struct Cut {
    feed: Option<f64>,
    plunge: Option<f64>,
    rpm: Option<f64>,
    step: Option<f64>,
    material: String,
}

/// Reihenfolge und Gruppen wie in der Liste von Vectric: (Werkzeug, eigener Name, Gruppe)
fn order(tree: &[Row]) -> Vec<(String, Option<String>, String)> {
    let mut kids: HashMap<String, Vec<&Row>> = HashMap::new();
    for r in tree {
        kids.entry(text(r, "parent_group_id").unwrap_or_default()).or_default().push(r);
    }
    for l in kids.values_mut() {
        l.sort_by(|a, b| num(a, "sibling_order").unwrap_or(0.0).total_cmp(&num(b, "sibling_order").unwrap_or(0.0)));
    }
    let ids: HashSet<String> = tree.iter().filter_map(|r| text(r, "id")).collect();
    // oben steht, was keine Gruppe hat – oder eine, die es nicht gibt
    let mut roots: Vec<&String> = kids.keys().filter(|k| !ids.contains(*k)).collect();
    roots.sort();
    let mut todo: Vec<(&Row, String)> = roots.iter().flat_map(|k| kids[*k].iter().map(|r| (*r, String::new()))).rev().collect();
    let (mut out, mut seen) = (vec![], HashSet::new());
    while let Some((r, group)) = todo.pop() {
        let id = text(r, "id").unwrap_or_default();
        if !seen.insert(id.clone()) {
            continue;
        }
        let name = text(r, "name");
        match text(r, "tool_geometry_id") {
            Some(g) => out.push((g, name, group)),
            None => {
                let path = [group.as_str(), name.as_deref().unwrap_or("")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" / ");
                for k in kids.get(&id).filter(|_| !id.is_empty()).into_iter().flatten().rev() {
                    todo.push((k, path.clone()));
                }
            }
        }
    }
    out
}

/// Alle Werkzeuge der Datei: (Werkzeuge, übersprungen). None = keine Vectric-Datei oder beschädigt
pub fn read(bytes: &[u8], material: &str) -> Option<(Vec<Value>, usize)> {
    let db = Db::open(bytes)?;
    let geo = db.rows("tool_geometry")?;
    let names = |t: &str| -> HashMap<String, String> { db.rows(t).unwrap_or_default().iter().filter_map(|r| Some((text(r, "id")?, text(r, "name")?))).collect() };
    let (mats, data) = (names("material"), db.rows("tool_cutting_data").unwrap_or_default());
    let data: HashMap<String, &Row> = data.iter().filter_map(|r| Some((text(r, "id")?, r))).collect();
    let mut cuts: HashMap<String, Vec<Cut>> = HashMap::new();
    let mut numbers: HashMap<String, f64> = HashMap::new();
    for e in db.rows("tool_entity").unwrap_or_default() {
        let (Some(g), Some(d)) = (text(&e, "tool_geometry_id"), text(&e, "tool_cutting_data_id").and_then(|i| data.get(&i))) else { continue };
        if let Some(n) = num(d, "tool_number").filter(|n| *n > 0.0) {
            numbers.entry(g.clone()).or_insert(n);
        }
        let pos = |k: &str| num(d, k).filter(|v| *v > 0.0);
        let k = num(d, "rate_units").and_then(rate);
        let len = if num(d, "length_units") == Some(1.0) { 25.4 } else { 1.0 };
        let c = Cut {
            feed: pos("feed_rate").zip(k).map(|(v, k)| v * k),
            plunge: pos("plunge_rate").zip(k).map(|(v, k)| v * k),
            rpm: pos("spindle_speed"),
            step: pos("stepdown").map(|v| v * len),
            material: text(&e, "material_id").and_then(|m| mats.get(&m).cloned()).unwrap_or_default(),
        };
        if c.feed.is_some() || c.rpm.is_some() || c.step.is_some() {
            cuts.entry(g).or_default().push(c);
        }
    }
    let by_id: HashMap<String, &Row> = geo.iter().filter_map(|r| Some((text(r, "id")?, r))).collect();
    let list = match db.rows("tool_tree_entry") {
        Some(t) if !t.is_empty() => order(&t),
        _ => geo.iter().filter_map(|r| Some((text(r, "id")?, None, String::new()))).collect(),
    };
    let (mut out, mut skipped) = (vec![], 0);
    for (id, own, group) in list {
        let Some(g) = by_id.get(&id) else { continue };
        let inch = num(g, "units") == Some(1.0);
        let k = if inch { 25.4 } else { 1.0 };
        let pos = |f: &str| num(g, f).filter(|v| *v > 0.0);
        let (Some((ty, word)), Some(dia)) = (num(g, "tool_type").and_then(kind), pos("diameter").map(|d| d * k)) else {
            skipped += 1;
            continue;
        };
        let raw_angle = pos("included_angle").filter(|a| *a < 180.0);
        let per_side = matches!(word, "Engraving" | "Tapered Ball Nose");
        let angle = raw_angle.map(|a| if per_side { a * 2.0 } else { a }).filter(|a| *a < 180.0);
        // ohne Winkel ist ein kegeliger Fräser nicht zu gebrauchen
        if matches!(ty, "vbit" | "taper") && angle.is_none() {
            skipped += 1;
            continue;
        }
        let none = vec![];
        let sets = cuts.get(&id).unwrap_or(&none);
        let c = sets.iter().find(|c| crate::fusiontools::material_fits(&c.material, material)).or(sets.first()).cloned().unwrap_or_default();
        let name = own.unwrap_or_else(|| {
            fill(&text(g, "name_format").unwrap_or_default(), |n| {
                let of = |f: &str| num(g, f).map(Ok);
                let s = |t: &str| Some(Err(t.to_string()));
                let back = |v: Option<f64>, u: f64| v.map(|v| Ok(v / u));
                match n {
                    "Tool Type" => s(word),
                    "Units" | "Length Units" => s(if inch { "inches" } else { "mm" }),
                    "Units Short" | "Length Units Short" => s(if inch { "\"" } else { "mm" }),
                    "Diameter" => of("diameter"),
                    "Included Angle" => angle.map(Ok),
                    "Side Angle" => angle.map(|a| Ok(a / 2.0)),
                    "Tip Radius" => of("tip_radius"),
                    "Flat Diameter" => of("flat_diameter"),
                    "Num Flutes" => of("num_flutes"),
                    "Pass Depth" => back(c.step, k),
                    "Spindle Speed" => back(c.rpm, 1.0),
                    "Move Speed" => back(c.feed, if inch { 25.4 } else { 1.0 }),
                    "Plunge Rate" => back(c.plunge, if inch { 25.4 } else { 1.0 }),
                    "Rate Units" => s(RATE_NAMES[if inch { 4 } else { 1 }]),
                    "Tool Number" => numbers.get(&id).map(|v| Ok(*v)),
                    "Material Name" => s(&c.material),
                    _ => None,
                }
            })
        });
        let mut t = Map::new();
        t.insert("id".into(), json!(format!("v-{id}")));
        t.insert("name".into(), json!(if name.is_empty() { format!("{word} Ø{}", js_num(round4(dia))) } else { name }));
        t.insert("type".into(), json!(ty));
        t.insert("diameter".into(), json!(round4(dia)));
        // der Schaft steht nicht in der Datei: bei dünnen Fräsern die üblichen 1/8″, V-Fräser sind oben dünner als unten
        let shank = if inch { 6.35 } else { 6.0 };
        t.insert("shankDia".into(), json!(round4(if ty == "vbit" { dia.min(shank) } else { dia.max(3.175) })));
        let mut put = |k: &str, v: Option<f64>| {
            if let Some(v) = v {
                t.insert(k.into(), json!(v));
            }
        };
        put("fluteLen", pos("flute_length").map(|v| round4(v * k)));
        put("flutes", pos("num_flutes"));
        match ty {
            "bullnose" => put("cornerR", Some(pos("tip_radius").map_or(0.0, |v| round4(v * k)))),
            "vbit" => {
                put("angle", angle);
                put("tipDia", Some(pos("flat_diameter").map_or(0.0, |v| round4(v * k))));
            }
            "taper" => {
                put("angle", angle);
                put("tipDia", Some(pos("tip_radius").map_or(0.0, |v| round4(v * k * 2.0))));
            }
            "drill" => put("angle", angle),
            _ => {}
        }
        put("rpm", c.rpm.map(js_round));
        put("feedrate", c.feed.map(js_round));
        put("plungeFeed", c.plunge.map(js_round));
        put("stepZ", c.step.map(round4));
        let mut notes: Vec<String> = vec![group];
        notes.extend(numbers.get(&id).map(|n| format!("T{}", js_num(*n))));
        for c in sets.iter().take(12) {
            if let (Some(f), Some(s)) = (c.feed, c.rpm) {
                let v = format!("S{} F{}", js_num(js_round(s)), js_num(js_round(f)));
                notes.push(if c.material.is_empty() { v } else { format!("{}: {v}", c.material.chars().take(40).collect::<String>()) });
            }
        }
        notes.extend(text(g, "notes"));
        let notes = notes.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        t.insert("notes".into(), json!(format!("Vectric: {notes}").chars().take(500).collect::<String>()));
        out.push(Value::Object(t));
    }
    Some((out, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(n: &str) -> Vec<u8> {
        std::fs::read(format!("{}/tests/fixtures/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    /// Beispiel mit erfundenen Werkzeugen (tests/fixtures/vectric.py): Gruppen, Zoll und mm, zwei Materialien, Überlauf-Seiten
    #[test]
    fn tools_with_sizes_and_values() {
        let (l, skipped) = read(&file("vectric.vtdb"), "hardwood").unwrap();
        // Formfräser, Diamant, Laser und ein V-Fräser ohne Winkel
        assert_eq!(skipped, 4);
        let names: Vec<&str> = l.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(&names[..8], ["End Mill (0.25\")", "Upcut 1/4 END MILL", "6mm Schaftfräser", "Ball Nose 1/8\"", "V-Bit (60° 12.7mm)", "Engraving 15 deg", "Tapered Ball Nose R0.50", "Drill 3.0 mm"]);
        assert_eq!(l.len(), 8 + 1 + 120);
        let em = &l[0];
        assert_eq!((&em["type"], &em["diameter"], &em["flutes"], &em["fluteLen"], &em["stepZ"]), (&json!("endmill"), &json!(6.35), &json!(2.0), &json!(25.4), &json!(3.175)));
        // Hartholz passt zum Material: 100 inch/min; Vorschub des ersten Materials wäre 200
        assert_eq!((&em["feedrate"], &em["plungeFeed"], &em["rpm"]), (&json!(2540.0), &json!(762.0), &json!(18000.0)));
        let note = em["notes"].as_str().unwrap();
        assert!(note.starts_with("Vectric: Router / Flat · T5 · MDF: S18000 F5080 · Hard Wood: S18000 F2540"), "{note}");
        // mm/s, m/min
        assert_eq!((&l[2]["feedrate"], &l[2]["diameter"], &l[2]["stepZ"]), (&json!(1500.0), &json!(6.0), &json!(2.0)));
        assert_eq!(l[3]["feedrate"], json!(2400.0));
        // Winkel immer ganz: V-Fräser wie in der Datei, Gravur und konisch doppelt
        assert_eq!((&l[4]["angle"], &l[4]["tipDia"], &l[4]["shankDia"]), (&json!(60.0), &json!(0.0), &json!(6.0)));
        assert_eq!((&l[5]["angle"], &l[5]["tipDia"]), (&json!(30.0), &json!(0.2)));
        assert_eq!((&l[6]["type"], &l[6]["angle"], &l[6]["tipDia"]), (&json!("taper"), &json!(10.0), &json!(1.0)));
        assert_eq!((&l[7]["type"], &l[7]["angle"]), (&json!("drill"), &json!(118.0)));
        // Bullnose; keine Schnittwerte in der Datei: dann stehen auch keine am Werkzeug
        assert_eq!((&l[8]["type"], &l[8]["cornerR"], l[8].get("feedrate")), (&json!("bullnose"), &json!(1.0), None));
        // anderes Material: MDF
        assert_eq!(read(&file("vectric.vtdb"), "mdf").unwrap().0[0]["feedrate"], json!(5080.0));
        // was aus der Datei kommt, übersteht die Prüfung der Bibliothek ohne Änderung an Maßen und Winkeln
        for t in &l {
            let s = crate::cutdata::sanitize_tool(t);
            for k in ["type", "diameter", "angle", "tipDia", "cornerR"] {
                assert!(t.get(k).is_none_or(|v| v.as_f64() == s[k].as_f64() && v.as_str() == s[k].as_str()), "{k}: {t} {s}");
            }
        }
    }

    #[test]
    fn names_from_patterns() {
        let v = |n: &str| match n {
            "D" => Some(Ok(6.35)),
            "I" => Some(Ok(0.4375)),
            "T" => Some(Err("End Mill".to_string())),
            _ => None,
        };
        assert_eq!(fill("{T|U} {D|0.0} {D|000.00} {D} {I|F} ({X}) {Y|0}", v), "END MILL 6.3 006.35 6.35 7/16");
        assert_eq!(fill("{I|.00}", v), ".44");
        assert_eq!(fill("plain {T", v), "plain {T");
        assert_eq!((masked(1.5, "F"), masked(2.0, "F"), masked(0.3, "F")), ("1 1/2".into(), "2".into(), "0.3".into()));
    }

    /// Jede Verstümmelung gibt einen Fehler oder eine Liste, nie einen Absturz oder ein Hängen
    #[test]
    fn damaged_files() {
        let b = file("vectric.vtdb");
        assert!(read(b"", "mdf").is_none() && read(b"SQLite format 3\0", "mdf").is_none());
        for n in [100, 511, 512, 1024, 5000, b.len() / 2, b.len() - 1] {
            let _ = read(&b[..n], "mdf");
        }
        let mut x = 12345u64;
        let mut next = || {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 33) as usize
        };
        for _ in 0..400 {
            let mut c = b.clone();
            for _ in 0..1 + next() % 8 {
                let i = next() % c.len();
                c[i] = next() as u8;
            }
            let _ = read(&c, "mdf");
        }
    }
}
