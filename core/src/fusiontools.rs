//! WERKZEUG-BIBLIOTHEKEN AUS FUSION 360 – Zwilling von `isFusionLibrary` und `fusionToTools` in `src/fusionTools.ts` (mit
//! `coatingFromText` aus `src/toolCoating.ts`): Art, Maße in mm, Schneiden, Steigung, Schnittwerte passend zum Material,
//! Notiz und Beschichtung aus dem Namen. Werte, die JavaScript als Text nimmt (`String(x)`), werden genauso umgewandelt.
//!
//! Nur Vergleich beim Einlesen (libraryBackup.ts); übernommen werden weiter die Werkzeuge des Fensters, danach prüft
//! toolLibrary.sanitize wie bei jedem Import. (Fusion 360 ist eine Marke von Autodesk; gelesen wird nur das Dateiformat.)
//! Fälle: `tests/fixtures/fusiontools-cases.json.gz`.

use crate::jsmath::{js_num, js_round};
use crate::twosided::js_string;
use serde::Deserialize;
use serde_json::{json, Map, Value};

const TYPE_MAP: [(&str, &str); 10] = [
    ("flat end mill", "endmill"),
    ("ball end mill", "ball"),
    ("bull nose end mill", "bullnose"),
    ("chamfer mill", "chamfer"),
    ("face mill", "facemill"),
    ("drill", "drill"),
    ("spot drill", "spotdrill"),
    ("reamer", "reamer"),
    ("counter sink", "countersink"),
    ("thread mill", "threadmill"),
];

/// Material-Stichwörter in Vorlagen-Namen (MAT_WORDS); `?` = das Zeichen davor darf fehlen (nur „fr-?4“)
const MAT_WORDS: [(&[&str], &[&str]); 12] = [
    (&["alu"], &["alu"]),
    (&["messing", "brass", "bronze", "kupfer", "copper"], &["brass"]),
    (&["stahl", "steel", "eisen", "iron"], &["steel"]),
    (&["pom", "delrin", "acetal"], &["pom"]),
    (&["hdpe", "polyethylen", "polyethylene"], &["hdpe"]),
    (&["schaum", "foam", "xps"], &["foam"]),
    (&["kunststoff", "plast", "acryl", "pmma", "polymer"], &["acrylic", "softplastic", "pom", "hdpe"]),
    (&["mdf"], &["mdf"]),
    (&["sperrholz", "plywood"], &["plywood"]),
    (&["hartholz", "hardwood"], &["hardwood"]),
    (&["holz", "wood"], &["softwood", "hardwood", "plywood"]),
    (&["platine", "pcb", "fr4", "fr-4"], &["pcb"]),
];

/// JavaScript-Wahrheit (`x || …`)
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
/// `String(v || "")`
fn s_or(v: Option<&Value>) -> String {
    if truthy(v) {
        js_string(v.unwrap())
    } else {
        String::new()
    }
}
/// `num(v)`: nur echte, endliche Zahlen
fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(|x| if x.is_number() { x.as_f64() } else { None }).filter(|x| x.is_finite())
}
/// `obj?.[k]` – nur Objekte (bei Listen die Stelle) haben Felder
fn get<'a>(v: Option<&'a Value>, k: &str) -> Option<&'a Value> {
    match v? {
        Value::Object(o) => o.get(k),
        Value::Array(a) => k.parse::<usize>().ok().and_then(|i| a.get(i)),
        _ => None,
    }
}
/// `s.slice(0, n)` in UTF-16-Einheiten (ein Zeichen über der Grenze fällt ganz weg)
fn slice16(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut len = 0;
    for c in s.chars() {
        len += c.len_utf16();
        if len > n {
            break;
        }
        out.push(c);
    }
    out
}
/// Kleinbuchstaben nur für A–Z (wie `/…/i` ohne `u` bei rein ASCII-Mustern)
fn ascii_lower(s: &str) -> String {
    s.chars().map(|c| c.to_ascii_lowercase()).collect()
}
fn word(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// coatingFromText: `/\b(TiAlN|AlTiN|AlCrN|TiN|CrN|ZrN|DLC)\b/i`
pub fn coating_from_text(s: &str) -> Option<String> {
    const ALTS: [&str; 7] = ["tialn", "altin", "alcrn", "tin", "crn", "zrn", "dlc"];
    let c: Vec<char> = s.chars().collect();
    let low: Vec<char> = c.iter().map(|ch| ch.to_ascii_lowercase()).collect();
    for i in 0..c.len() {
        if word(if i > 0 { Some(c[i - 1]) } else { None }) {
            continue;
        }
        for a in ALTS {
            let n = a.chars().count();
            if i + n <= c.len() && low[i..i + n].iter().copied().eq(a.chars()) && !word(c.get(i + n).copied()) {
                return Some(a.to_string());
            }
        }
    }
    None
}

/// Nennt der Name eines Materials oder einer Vorlage unser Material? (auch für vectrictools.rs)
pub fn material_fits(name: &str, material: &str) -> bool {
    let n = ascii_lower(name);
    MAT_WORDS.iter().any(|(words, mats)| words.iter().any(|w| n.contains(w)) && mats.contains(&material))
}

/// isFusionLibrary
pub fn is_fusion_library(data: &Value) -> bool {
    data.get("data").and_then(|d| d.as_array()).is_some_and(|l| l.iter().any(|x| x.is_object() && x.get("type").is_some_and(|t| t.is_string()) && truthy(x.get("geometry"))))
}

/// fusionToTools: (Werkzeuge, übersprungen)
pub fn fusion_to_tools(data: &Value, material: &str) -> (Vec<Value>, usize) {
    let mut out: Vec<Value> = Vec::new();
    let mut skipped = 0;
    let empty = Vec::new();
    let list = get(Some(data), "data").and_then(|d| d.as_array()).unwrap_or(&empty);
    for x in list {
        let xs = Some(x);
        let tname = s_or(get(xs, "type")).to_lowercase();
        let ty = TYPE_MAP.iter().find(|(k, _)| *k == tname).map(|(_, v)| *v);
        let g = get(xs, "geometry");
        let (Some(ty), Some(g)) = (ty, g.filter(|g| truthy(Some(g)) && g.is_object())) else {
            skipped += 1;
            continue;
        };
        if !(num(g.get("DC")).unwrap_or(f64::NAN) > 0.0) {
            skipped += 1;
            continue;
        }
        let k = if s_or(get(xs, "unit")).to_lowercase().starts_with("inch") { 25.4 } else { 1.0 };
        let mm = |v: Option<&Value>| num(v).map(|v| js_round(v * k * 10000.0) / 10000.0);
        let mut t = Map::new();
        let id_src = if truthy(get(xs, "guid")) {
            js_string(get(xs, "guid").unwrap())
        } else if truthy(get(xs, "product-id")) {
            js_string(get(xs, "product-id").unwrap())
        } else {
            js_num((out.len() + 1) as f64)
        };
        t.insert("id".into(), json!(format!("f-{id_src}")));
        let desc = s_or(get(xs, "description"));
        let trimmed = crate::gcodelint::js_trim(&desc).to_string();
        let name = if trimmed.is_empty() {
            // `${x.type} Ø${mm(g.DC)}`
            format!("{} Ø{}", js_string(get(xs, "type").unwrap()), mm(g.get("DC")).map(js_num).unwrap_or_else(|| "undefined".into()))
        } else {
            trimmed
        };
        t.insert("name".into(), json!(name));
        t.insert("type".into(), json!(ty));
        let put = |t: &mut Map<String, Value>, k: &str, v: Option<f64>| {
            if let Some(v) = v {
                t.insert(k.into(), json!(v));
            }
        };
        put(&mut t, "diameter", mm(g.get("DC")));
        put(&mut t, "shankDia", mm(g.get("SFDM")));
        put(&mut t, "fluteLen", mm(g.get("LCF")));
        put(&mut t, "length", mm(g.get("OAL")));
        put(&mut t, "flutes", num(g.get("NOF")));
        t.insert("toolMat".into(), json!(if s_or(get(xs, "BMC")).to_lowercase() == "hss" { "hss" } else { "carbide" }));
        if let Some(c) = coating_from_text(&format!("{} {}", s_or(get(xs, "description")), s_or(get(xs, "GRADE")))) {
            t.insert("coating".into(), json!(c));
        }
        if ty == "bullnose" {
            put(&mut t, "cornerR", mm(g.get("RE")));
        }
        if ty == "chamfer" {
            // TA = Winkel zur Achse (halber Spitzenwinkel)
            put(&mut t, "angle", num(g.get("TA")).map(|a| a * 2.0));
            t.insert("tipDia".into(), json!(mm(g.get("tip-diameter")).unwrap_or(0.0)));
        }
        if ty == "drill" || ty == "spotdrill" || ty == "countersink" {
            put(&mut t, "angle", num(g.get("SIG")));
        }
        if ty == "threadmill" {
            put(&mut t, "pitch", mm(g.get("TP")));
            t.insert("angle".into(), json!(num(g.get("thread-profile-angle")).unwrap_or(60.0)));
            let single = num(g.get("NT")) == Some(1.0);
            t.insert("threadSingle".into(), json!(single));
            if single {
                if let Some(v) = mm(g.get("shoulder-length")) {
                    t.insert("fluteLen".into(), json!(v));
                }
                let neck = mm(get(get(get(xs, "shaft"), "segments"), "0").and_then(|s| get(Some(s), "lower-diameter")));
                let dia = t.get("diameter").and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
                if let Some(nk) = neck.filter(|&n| n != 0.0 && n < dia) {
                    t.insert("neckDia".into(), json!(nk));
                }
            }
        }
        // Schnittwerte: Vorlage zum eingestellten Material, sonst die erste
        let presets: &[Value] = get(get(xs, "start-values"), "presets").and_then(|p| p.as_array()).map(|a| a.as_slice()).unwrap_or(&[]);
        let fits = |p: &Value| material_fits(&s_or(get(Some(p), "name")), material);
        let p = presets.iter().find(|p| fits(p)).or(presets.first()).filter(|p| truthy(Some(p)));
        if let Some(p) = p {
            let pv = |k: &str| num(get(Some(p), k)).filter(|&v| v != 0.0);
            if let Some(n) = pv("n") {
                t.insert("rpm".into(), json!(js_round(n)));
            }
            if let Some(f) = pv("v_f") {
                t.insert("feedrate".into(), json!(js_round(f * k)));
            }
            if let Some(f) = pv("v_f_plunge") {
                t.insert("plungeFeed".into(), json!(js_round(f * k)));
            }
            if truthy(get(Some(p), "use-stepdown")) {
                if let Some(sd) = pv("stepdown") {
                    t.insert("stepZ".into(), json!(sd * k));
                }
            }
        }
        let mut notes: Vec<String> = Vec::new();
        for key in ["product-id", "product-link"] {
            if truthy(get(xs, key)) {
                notes.push(js_string(get(xs, key).unwrap()));
            }
        }
        for q in presets {
            let (n, vf) = (num(get(Some(q), "n")).filter(|&v| v != 0.0), num(get(Some(q), "v_f")).filter(|&v| v != 0.0));
            if let (Some(n), Some(vf)) = (n, vf) {
                notes.push(format!("{}: S{} F{}", slice16(&s_or(get(Some(q), "name")), 40), js_num(js_round(n)), js_num(js_round(vf * k))));
            }
        }
        let notes: Vec<String> = notes.into_iter().filter(|s| !s.is_empty()).collect();
        t.insert("notes".into(), json!(slice16(&format!("Fusion 360: {}", notes.join(" · ")), 500)));
        out.push(Value::Object(t));
    }
    (out, skipped)
}

#[derive(Deserialize)]
pub struct Job {
    pub data: Value,
    pub material: String,
}

pub fn run(job: &Job) -> Value {
    let (tools, skipped) = fusion_to_tools(&job.data, &job.material);
    json!({ "isLibrary": is_fusion_library(&job.data), "tools": tools, "skipped": skipped })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Job,
        want: Value,
    }

    #[test]
    fn coating_words() {
        let c = |s: &str| coating_from_text(s);
        assert_eq!((c("Fräser TiAlN 6mm"), c("xTiN"), c("ALTIN-coated"), c("dlc_x"), c("")), (Some("tialn".into()), None, Some("altin".into()), None, None));
    }

    #[test]
    fn same_tools_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/fusiontools-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 10, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            if let Some(d) = exact_diff(&run(&c.job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
