//! GÄNGIGE FRÄSER zum Übernehmen in die Bibliothek (Fenster: catalogwin.rs), nach Material geordnet.
//!
//! Maße und Schnittdaten: Tabellen des Anbieters HC-Maschinentechnik (hc-maschinentechnik.de, Produktseiten, gelesen am
//! 22.12.2026). Übernommen sind nur Zahlen, je Durchmesser eine übliche Länge; keine Texte, Namen oder Bilder.
//! Der Anbieter nennt Schnittgeschwindigkeit und Zahnvorschub, zum Teil ausdrücklich als Höchstwerte, aber nie eine
//! Zustellung. Darum gilt hier immer der vorsichtigere Wert aus Tabelle und eigenem Rechner (`start_values`), und die
//! Zustellung kommt aus dem Rechner. Wo keine Tabelle steht, gilt nur der Rechner; geraten ist nichts.
//!
//! Nicht dabei: Schwalbenschwanz-/Zinkenfräser (die Simulation kennt keine Hinterschnitte), Fräser mit Kugellager (für die
//! Oberfräse von Hand) und der konische Carving-Fräser (der Anbieter sagt nicht, ob der Winkel ganz oder je Seite gilt).

use crate::cutdata::{calc_cut_data, Limits};
use crate::jsmath::js_num;
use serde_json::{json, Value};

/// Tabelle Zahnvorschub: ab Ø (mm) → mm je Zahn; es gilt die letzte Zeile, die nicht größer als der Fräser ist
type Fz = &'static [(f64, f64)];

const WOOD_SOFT: Fz = &[(1.0, 0.016), (2.0, 0.022), (3.0, 0.032), (4.0, 0.045), (5.0, 0.053), (6.0, 0.071), (8.0, 0.108), (10.0, 0.16), (12.0, 0.22)];
const WOOD_HARD: Fz = &[(1.0, 0.014), (2.0, 0.02), (3.0, 0.03), (4.0, 0.04), (5.0, 0.048), (6.0, 0.062), (8.0, 0.092), (10.0, 0.125), (12.0, 0.182)];
const PLASTIC_1: Fz = &[(1.0, 0.015), (2.0, 0.02), (3.0, 0.03), (4.0, 0.04), (5.0, 0.05), (6.0, 0.06), (8.0, 0.07), (10.0, 0.08), (12.0, 0.1)];
const PLASTIC_N: Fz = &[(1.0, 0.015), (3.0, 0.025), (4.0, 0.035), (5.0, 0.05), (6.0, 0.06), (8.0, 0.08), (10.0, 0.1)];
const ALU_1: Fz = &[(1.0, 0.01), (3.0, 0.025), (4.0, 0.035), (5.0, 0.045), (6.0, 0.06), (8.0, 0.09), (10.0, 0.14)];
const ALU_N: Fz = &[(1.0, 0.008), (3.0, 0.01), (4.0, 0.015), (5.0, 0.02), (6.0, 0.023), (8.0, 0.028), (10.0, 0.038)];
const STEEL: Fz = &[(1.0, 0.01), (4.0, 0.015), (6.0, 0.03), (8.0, 0.04), (10.0, 0.05), (12.0, 0.06)];
const STAINLESS: Fz = &[(1.0, 0.005), (4.0, 0.01), (6.0, 0.018), (8.0, 0.022), (10.0, 0.025), (12.0, 0.035)];

/// Höchster Zahnvorschub des Anbieters für den Rechner (cutdata.rs), nur Holz und Kunststoff; None = keine Angabe.
/// Unter und über der Tabelle im gleichen Verhältnis zum Ø weiter. Alu, Messing und Stahl: dort rechnet der Rechner
/// ohnehin vorsichtig, für Schaum, Platinen und Verbundstoff nennt der Anbieter nichts
pub fn max_fz(material: &str, flutes: f64, d: f64) -> Option<f64> {
    let t = match material {
        "softwood" | "mdf" => WOOD_SOFT,
        "hardwood" | "plywood" => WOOD_HARD,
        "acrylic" | "softplastic" | "pom" | "hdpe" if flutes < 2.0 => PLASTIC_1,
        "acrylic" | "softplastic" | "pom" | "hdpe" => PLASTIC_N,
        _ => return None,
    };
    let (first, last) = (t[0], t[t.len() - 1]);
    let r = if d < first.0 { first } else { *t.iter().rev().find(|r| r.0 <= d + 1e-9)? };
    Some(if d < first.0 || d > last.0 { r.1 * d / r.0 } else { r.1 })
}

/// Welche Tabelle zu welchem Fräser gehört
#[derive(Clone, Copy, PartialEq, Debug)]
enum Data {
    /// keine Angabe des Anbieters
    None,
    Wood,
    Plastic1,
    Alu1,
    /// Zwei- und Dreischneider für Alu, Messing, Kunststoff
    AluN,
    Steel,
    SteelBall,
    /// Planfräser: nur Schnittgeschwindigkeiten
    Face,
}
impl Data {
    /// Schnittgeschwindigkeit (m/min) und Zahnvorschub-Tabelle für ein Material des Rechners
    fn row(self, material: &str) -> Option<(f64, Option<Fz>)> {
        Some(match (self, material) {
            (Data::Wood, "softwood" | "mdf") => (400.0, Some(WOOD_SOFT)),
            (Data::Wood, "hardwood" | "plywood") => (400.0, Some(WOOD_HARD)),
            (Data::Plastic1, "acrylic") => (200.0, Some(PLASTIC_1)),
            (Data::Plastic1, "pom" | "hdpe") => (160.0, Some(PLASTIC_1)),
            (Data::Alu1, "alu") => (400.0, Some(ALU_1)),
            (Data::Alu1, "brass" | "copper") => (280.0, Some(ALU_1)),
            (Data::AluN, "alu") => (200.0, Some(ALU_N)),
            (Data::AluN, "brass" | "copper") => (140.0, Some(ALU_N)),
            (Data::AluN, "acrylic" | "softplastic" | "pom" | "hdpe") => (300.0, Some(PLASTIC_N)),
            // unlegierter Stahl bis 850 N/mm² und rostfreier bis 900 N/mm²
            (Data::Steel, "steel") => (110.0, Some(STEEL)),
            (Data::Steel, "stainless") => (75.0, Some(STAINLESS)),
            (Data::SteelBall, "steel") => (100.0, Some(STEEL)),
            (Data::SteelBall, "stainless") => (65.0, Some(STAINLESS)),
            (Data::Face, "softwood" | "hardwood" | "mdf" | "plywood") => (600.0, None),
            // jeweils das untere Ende der Spanne (Alu 200–400, Kunststoff 150–300)
            (Data::Face, "alu") => (200.0, None),
            (Data::Face, "acrylic" | "softplastic" | "pom" | "hdpe") => (150.0, None),
            _ => return None,
        })
    }
}

/// Eine Größe: Beschriftung und Maße wie in der Bibliothek
#[derive(Clone, Debug)]
pub struct Size {
    pub label: String,
    pub geo: Value,
}

pub struct Line {
    /// Texte: tl.cat.<id> (Name) und tl.cat.<id>.for (wofür)
    pub id: &'static str,
    pub mats: &'static [&'static str],
    ty: &'static str,
    helix: &'static str,
    coating: &'static str,
    data: Data,
    pub sizes: Vec<Size>,
}
impl Line {
    /// Ist `tool` aus der Bibliothek dieser Fräser? Verglichen werden Art und Maße, nicht Name und Schnittwerte; was
    /// erkennbar für ein ganz anderes Material ist (Haken oder Vorschlag aus toolmats.rs), ist es nicht
    pub fn is(&self, size: &Size, tool: &Value) -> bool {
        let near = |k: &str, v: &Value| v.as_f64().is_some_and(|v| (v - tool[k].as_f64().unwrap_or(0.0)).abs() < 1e-6);
        // die Materialien zuletzt: der Vorschlag aus dem Namen ist teuer, und das Fenster fragt in jedem Bild für alle Größen
        tool["type"] == self.ty
            && tool["helix"] == self.helix
            && tool["coating"] == self.coating
            && ["diameter", "flutes", "fluteLen", "angle", "tipDia", "cornerR"].iter().all(|k| size.geo.get(k).is_none_or(|v| near(k, v)))
            && {
                let mats = Some(crate::toolmats::clean(tool.get("mats"))).filter(|m| !m.is_empty()).unwrap_or_else(|| crate::toolmats::suggest(tool));
                mats.is_empty() || mats.iter().any(|m| self.mats.contains(m))
            }
    }
    /// Maße für das Bild: die mittlere Größe mit gekürztem Schaft, damit die Schneide groß genug zu sehen ist
    pub fn picture(&self) -> Value {
        let mut t = self.sizes[self.sizes.len() / 2].geo.clone();
        let n = |k: &str| t[k].as_f64().unwrap_or(0.0);
        let short = (n("fluteLen") * 1.7).max(n("shankDia") * 2.4).min(n("length"));
        t["length"] = json!(short);
        (t["type"], t["helix"], t["coating"]) = (json!(self.ty), json!(self.helix), json!(self.coating));
        t
    }
}

/// Größe eines runden Fräsers: Ø, Schaft, Schneidenlänge, Länge, Schneiden
fn round(d: f64, shank: f64, flute: f64, length: f64, z: f64) -> Size {
    Size { label: format!("{} mm", js_num(d)), geo: json!({ "diameter": d, "shankDia": shank, "fluteLen": flute, "length": length, "flutes": z }) }
}
fn rounds(z: f64, list: &[(f64, f64, f64, f64)]) -> Vec<Size> {
    list.iter().map(|s| round(s.0, s.1, s.2, s.3, z)).collect()
}
/// Zusätzliche Maße und eine eigene Beschriftung
fn with(mut s: Size, label: String, extra: Value) -> Size {
    s.label = label;
    for (k, v) in extra.as_object().into_iter().flatten() {
        s.geo[k] = v.clone();
    }
    s
}

pub fn lines() -> Vec<Line> {
    let l = |id, mats, ty, helix, coating, data, sizes| Line { id, mats, ty, helix, coating, data, sizes };
    const W: &[&str] = &["wood"];
    const P: &[&str] = &["plastic"];
    const S: &[&str] = &["steel"];
    const WP: &[&str] = &["wood", "plastic"];
    const AB: &[&str] = &["alu", "brass"];
    const PAB: &[&str] = &["plastic", "alu", "brass"];
    const WPAB: &[&str] = &["wood", "plastic", "alu", "brass"];
    const PABS: &[&str] = &["plastic", "alu", "brass", "steel"];
    const ALL: &[&str] = &crate::toolmats::GROUPS;
    let long = [(4.0, 4.0, 20.0, 60.0), (5.0, 5.0, 20.0, 60.0), (6.0, 6.0, 25.0, 60.0), (8.0, 8.0, 32.0, 75.0), (10.0, 10.0, 32.0, 75.0), (12.0, 12.0, 42.0, 85.0)];
    let alu_n = [(1.0, 4.0, 3.0, 50.0), (2.0, 4.0, 6.0, 50.0), (3.0, 4.0, 8.0, 50.0), (4.0, 4.0, 11.0, 50.0), (5.0, 5.0, 13.0, 50.0), (6.0, 6.0, 15.0, 50.0), (8.0, 8.0, 20.0, 60.0)];
    let steel4 = [(1.0, 4.0, 3.0, 50.0), (2.0, 4.0, 6.0, 50.0), (3.0, 4.0, 8.0, 50.0), (4.0, 4.0, 11.0, 50.0), (5.0, 5.0, 13.0, 50.0), (6.0, 6.0, 15.0, 50.0), (8.0, 8.0, 20.0, 60.0), (10.0, 10.0, 25.0, 75.0)];
    // Einzahn-Gewindefräser 60°: Gewinde, Ø, Hals, Schulterlänge, Länge, Schaft
    let threads = [("M3", 2.35, 1.7, 9.0, 50.0, 4.0), ("M4", 3.15, 2.26, 12.0, 50.0, 4.0), ("M5", 4.0, 2.85, 15.0, 50.0, 6.0), ("M6", 4.8, 3.35, 18.0, 50.0, 6.0), ("M8", 6.5, 4.7, 24.0, 60.0, 8.0), ("M10", 8.2, 5.85, 30.0, 75.0, 10.0)];
    let up: Vec<_> = [(1.0, 3.0, 3.0, 38.0), (2.0, 3.0, 8.0, 38.0), (3.0, 3.0, 12.0, 38.0)].into_iter().chain(long).collect();
    let down: Vec<_> = up[1..].to_vec();
    vec![
        // Holz
        l("up", W, "endmill", "up", "none", Data::Wood, rounds(2.0, &up)),
        l("down", W, "endmill", "down", "none", Data::Wood, rounds(2.0, &down)),
        l("comp", W, "endmill", "compression", "none", Data::Wood, rounds(2.0, &[(4.0, 4.0, 20.0, 60.0), (6.0, 6.0, 20.0, 60.0), (8.0, 8.0, 25.0, 75.0), (10.0, 10.0, 32.0, 75.0), (12.0, 12.0, 32.0, 80.0)])),
        l("straight", W, "endmill", "straight", "none", Data::Wood, rounds(3.0, &[(6.0, 6.0, 20.0, 60.0), (8.0, 8.0, 25.0, 70.0), (10.0, 10.0, 32.0, 80.0), (12.0, 12.0, 32.0, 80.0)])),
        l("vgroove", WP, "vbit", "straight", "none", Data::None, [60.0, 90.0].iter().map(|a| with(round(12.0, 6.0, 0.0, 51.0, 2.0), format!("{}° · 12 mm", js_num(*a)), json!({ "angle": a, "tipDia": 0 }))).collect()),
        l("cove", W, "ball", "straight", "none", Data::None, vec![with(round(22.0, 8.0, 16.0, 48.0, 2.0), "R11 · 22 mm".into(), json!({}))]),
        // Kunststoff
        l("plastic1", P, "endmill", "up", "none", Data::Plastic1, rounds(1.0, &[(1.0, 3.175, 3.0, 38.0), (2.0, 3.175, 8.0, 38.0), (3.0, 3.0, 12.0, 38.0), (3.175, 3.175, 12.0, 38.0), (4.0, 4.0, 15.0, 45.0), (5.0, 5.0, 17.0, 45.0), (6.0, 6.0, 22.0, 50.0), (8.0, 8.0, 25.0, 50.0), (10.0, 10.0, 32.0, 75.0)])),
        // fein verzahnt: keine Schneidenzahl im üblichen Sinn, mit 1 bleibt der Vorschub vorsichtig
        l("burr", P, "endmill", "up", "none", Data::None, rounds(1.0, &[(1.0, 3.175, 8.0, 38.0), (2.0, 3.175, 10.5, 38.0), (3.175, 3.175, 12.0, 38.0), (4.0, 4.0, 12.0, 50.0), (6.0, 6.0, 22.0, 50.0), (8.0, 8.0, 25.0, 75.0)])),
        // Alu und Messing
        l("alu1", AB, "endmill", "up", "none", Data::Alu1, rounds(1.0, &[(1.0, 3.175, 3.0, 38.0), (2.0, 3.175, 6.0, 38.0), (3.0, 3.0, 12.0, 38.0), (3.175, 3.175, 12.0, 38.0), (4.0, 4.0, 12.0, 45.0), (5.0, 5.0, 15.0, 50.0), (6.0, 6.0, 17.0, 50.0), (8.0, 8.0, 22.0, 60.0), (10.0, 10.0, 25.0, 75.0)])),
        l("alu2", PAB, "endmill", "up", "none", Data::AluN, rounds(2.0, &alu_n)),
        l("alu3", PAB, "endmill", "up", "none", Data::AluN, rounds(3.0, &alu_n)),
        l("alurough", AB, "endmill", "up", "none", Data::None, rounds(3.0, &[(4.0, 4.0, 12.0, 45.0), (5.0, 5.0, 12.0, 50.0), (6.0, 6.0, 17.0, 50.0), (8.0, 8.0, 22.0, 60.0)])),
        l("micro", PAB, "endmill", "up", "none", Data::None, rounds(2.0, &[(0.3, 4.0, 0.6, 50.0), (0.5, 4.0, 1.0, 50.0), (0.8, 4.0, 1.5, 50.0)])),
        // Stahl
        l("steel4", S, "endmill", "up", "tialn", Data::Steel, rounds(4.0, &steel4)),
        l("steel2", S, "endmill", "up", "tialn", Data::Steel, rounds(2.0, &[(1.0, 4.0, 3.0, 50.0), (2.0, 4.0, 6.0, 50.0), (3.0, 4.0, 8.0, 50.0), (4.0, 4.0, 11.0, 50.0), (5.0, 6.0, 13.0, 50.0), (6.0, 6.0, 15.0, 50.0), (8.0, 8.0, 20.0, 60.0)])),
        l("steelrough", S, "endmill", "up", "tialn", Data::None, rounds(4.0, &[(4.0, 4.0, 10.0, 50.0), (5.0, 5.0, 13.0, 50.0), (6.0, 6.0, 15.0, 50.0), (8.0, 8.0, 20.0, 60.0), (10.0, 10.0, 25.0, 75.0)])),
        l("steelball", S, "ball", "up", "tialn", Data::SteelBall, rounds(2.0, &[(2.0, 4.0, 4.0, 50.0), (3.0, 4.0, 6.0, 50.0), (4.0, 4.0, 8.0, 50.0), (6.0, 6.0, 12.0, 50.0), (8.0, 8.0, 16.0, 60.0)])),
        // für mehrere Materialien
        l("ball", WPAB, "ball", "up", "none", Data::None, rounds(2.0, &[(1.0, 4.0, 2.0, 50.0), (2.0, 4.0, 4.0, 50.0), (3.0, 4.0, 5.0, 50.0), (4.0, 4.0, 8.0, 50.0), (6.0, 6.0, 12.0, 50.0), (8.0, 8.0, 16.0, 60.0), (10.0, 10.0, 20.0, 75.0)])),
        // Länge nennt der Anbieter nicht: 38 mm wie bei seinen anderen Fräsern mit 3,175er Schaft
        l("engrave", WPAB, "vbit", "straight", "none", Data::None, [20.0, 30.0, 60.0, 90.0].iter().map(|a| with(round(3.175, 3.175, 0.0, 38.0, 1.0), format!("{}° · 0.1 mm", js_num(*a)), json!({ "angle": a, "tipDia": 0.1 }))).collect()),
        l("chamfer", ALL, "chamfer", "straight", "none", Data::None, [(4.0, 50.0), (6.0, 50.0), (8.0, 60.0), (10.0, 75.0)].iter().map(|s| with(round(s.0, s.0, 0.0, s.1, 3.0), format!("90° · {} mm", js_num(s.0)), json!({ "angle": 90, "tipDia": 0 }))).collect()),
        l("round", ALL, "roundover", "straight", "none", Data::None, [(1.0, 4.0), (2.0, 6.0), (3.0, 8.0), (4.0, 10.0), (5.0, 12.0)].iter().map(|s| with(round(s.1, s.1, 0.0, 50.0, 4.0), format!("R{}", js_num(s.0)), json!({ "cornerR": s.0, "tipDia": 2 }))).collect()),
        l("face", WPAB, "facemill", "straight", "none", Data::Face, vec![round(16.0, 8.0, 8.0, 50.0, 2.0), round(20.0, 8.0, 8.0, 50.0, 2.0), round(25.0, 8.0, 8.0, 50.0, 3.0), round(32.0, 8.0, 8.0, 50.0, 3.0)]),
        l("thread", PABS, "threadmill", "straight", "none", Data::None, threads.iter().map(|t| with(round(t.1, t.5, t.3, t.4, 3.0), t.0.into(), json!({ "neckDia": t.2, "threadSingle": true, "angle": 60 }))).collect()),
    ]
}

/// Startwerte und ob eine Angabe des Anbieters mitgezählt hat: { rpm, feedrate, plungeFeed, stepZ, fz, limited }
fn start_values(data: Data, tool: &Value, materials: &[Value], material: &str, st: &Limits) -> (Value, bool) {
    let mut list = materials.to_vec();
    let d = tool["diameter"].as_f64().unwrap_or(1.0);
    let mut used = false;
    if let (Some(m), Some((vc, fz))) = (list.iter_mut().find(|m| m["id"] == material), data.row(material)) {
        let n = |m: &Value, k: &str| m[k].as_f64().unwrap_or(0.0);
        m["vc"] = json!(n(m, "vc").min(vc));
        if let Some(t) = fz.and_then(|t| t.iter().rev().find(|r| r.0 <= d + 1e-9)) {
            let own = n(m, "fzMax").min((n(m, "fzK") * d).max(0.005));
            m["fzK"] = json!(own.min(t.1) / d);
        }
        used = true;
    }
    (calc_cut_data(tool, &list, &json!(material), st), used)
}

/// Fertiges Werkzeug für die Bibliothek (ohne Namen, Notiz und Kennung) und ob Werte des Anbieters darin stecken
pub fn tool(line: &Line, size: &Size, materials: &[Value], material: &str, st: &Limits, ramp: f64) -> (Value, bool) {
    let mut t = size.geo.clone();
    for (k, v) in [("type", json!(line.ty)), ("helix", json!(line.helix)), ("coating", json!(line.coating)), ("toolMat", json!("carbide")), ("mats", json!(line.mats)), ("rampAngle", json!(ramp))] {
        t[k] = v;
    }
    let (c, used) = start_values(line.data, &t, materials, material, st);
    for k in ["rpm", "feedrate", "plungeFeed", "stepZ"] {
        t[k] = c[k].clone();
    }
    (t, used)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutdata::{load_materials, sanitize_tool};
    use crate::toolmats::{group_of, GROUPS};

    fn limits(max_rpm: f64, max_feed: f64) -> Limits {
        serde_json::from_value(json!({ "minRpm": 0, "maxRpm": max_rpm, "maxFeed": max_feed, "rigid": "normal" })).unwrap()
    }
    fn get<'a>(all: &'a [Line], id: &str) -> &'a Line {
        all.iter().find(|l| l.id == id).unwrap()
    }
    fn size<'a>(l: &'a Line, label: &str) -> &'a Size {
        l.sizes.iter().find(|s| s.label == label).unwrap()
    }

    /// Der Katalog übersteht die Prüfung der Bibliothek unverändert: kein Maß wird begrenzt, keines fehlt
    #[test]
    fn every_cutter_is_a_clean_tool() {
        let (all, mats) = (lines(), load_materials(&Value::Null));
        for g in GROUPS {
            assert!(all.iter().filter(|l| l.mats.contains(&g)).count() >= 4, "{g}");
        }
        for (i, l) in all.iter().enumerate() {
            assert!(!all[..i].iter().any(|x| x.id == l.id), "{} zweimal", l.id);
            for s in &l.sizes {
                let mat = mats.iter().find(|m| group_of(m["id"].as_str().unwrap()) == Some(l.mats[0])).unwrap()["id"].as_str().unwrap().to_string();
                let (mut t, _) = tool(l, s, &mats, &mat, &limits(24000.0, 3000.0), 3.0);
                (t["id"], t["name"]) = (json!("a"), json!("A"));
                let c = sanitize_tool(&t);
                for (k, v) in t.as_object().unwrap() {
                    let same = match (v.as_f64(), c[k].as_f64()) {
                        (Some(a), Some(b)) => (a - b).abs() < 1e-9,
                        _ => *v == c[k],
                    };
                    assert!(same, "{} {}: {k} {v} → {}", l.id, s.label, c[k]);
                }
                assert!(c["length"].as_f64() > c["fluteLen"].as_f64(), "{} {}", l.id, s.label);
            }
        }
    }

    /// Nie schneller als der Anbieter erlaubt und nie schneller als der eigene Rechner
    #[test]
    fn start_values_take_the_careful_side() {
        let mats = load_materials(&Value::Null);
        // ohne Grenzen der Maschine, damit nur die Tabellen zählen
        let st = limits(1e6, 1e6);
        let mut compared = 0;
        for l in lines() {
            for s in &l.sizes {
                for m in &mats {
                    let id = m["id"].as_str().unwrap();
                    if !l.mats.contains(&group_of(id).unwrap()) {
                        continue;
                    }
                    let (t, used) = tool(&l, s, &mats, id, &st, 3.0);
                    let own = calc_cut_data(&t, &mats, &json!(id), &st);
                    let n = |v: &Value, k: &str| v[k].as_f64().unwrap();
                    assert!(n(&t, "rpm") <= n(&own, "rpm") && n(&t, "feedrate") <= n(&own, "feedrate"), "{} {} {id}", l.id, s.label);
                    assert_eq!(t["stepZ"], own["stepZ"]);
                    let row = l.data.row(id);
                    assert_eq!(used, row.is_some());
                    if let Some((vc, fz)) = row {
                        let d = n(&t, "diameter");
                        assert!(n(&t, "rpm") <= vc * 1000.0 / (std::f64::consts::PI * d) + 51.0);
                        if let Some(r) = fz.and_then(|f| f.iter().rev().find(|r| r.0 <= d)) {
                            let got = n(&t, "feedrate") / n(&t, "rpm") / n(&t, "flutes");
                            assert!(got <= r.1 * 1.02 + 1e-4, "{} {} {id}: {got} > {}", l.id, s.label, r.1);
                            compared += 1;
                        }
                    }
                }
            }
        }
        assert!(compared > 100, "{compared}");
    }

    /// Von Hand nachgerechnet
    #[test]
    fn known_values() {
        let (all, mats) = (lines(), load_materials(&Value::Null));
        let st = limits(24000.0, 3000.0);
        let v = |id: &str, s: &str, m: &str| {
            let l = get(&all, id);
            let (t, used) = tool(l, size(l, s), &mats, m, &st, 3.0);
            (t["rpm"].as_f64().unwrap(), t["feedrate"].as_f64().unwrap(), t["stepZ"].as_f64().unwrap(), used)
        };
        // Hartholz, Ø 6, 2 Schneiden: 400 m/min → 21221 U/min; 0,062 mm je Zahn (Rechner: 0,108); Zustellung 0,5 × Ø
        assert_eq!(v("up", "6 mm", "hardwood"), (21200.0, 2630.0, 3.0, true));
        // Alu, Ø 6, 1 Schneide: Rechner (250 m/min, 0,036) ist vorsichtiger als der Anbieter (400, 0,060)
        assert_eq!(v("alu1", "6 mm", "alu"), (13300.0, 480.0, 1.2, true));
        // Fasenfräser: keine Angabe, nur der Rechner
        assert!(!v("chamfer", "90° · 6 mm", "alu").3);
    }

    /// Der Vorschlag für Haken widerspricht dem Katalog nie: er lässt kein Material weg, für das der Fräser gedacht ist
    #[test]
    fn suggested_ticks_agree_with_the_catalogue() {
        let mats = load_materials(&Value::Null);
        for l in lines() {
            for s in &l.sizes {
                let (t, _) = tool(&l, s, &mats, "alu", &limits(24000.0, 3000.0), 3.0);
                let got = crate::toolmats::suggest(&t);
                assert!(got.is_empty() || l.mats.iter().all(|m| got.contains(m)), "{}: {got:?}", l.id);
            }
        }
    }

    #[test]
    fn shapes_of_the_special_ones() {
        let all = lines();
        // Abrundfräser: Ø = Zapfen + 2 × Radius
        for s in &get(&all, "round").sizes {
            let n = |k: &str| s.geo[k].as_f64().unwrap();
            assert_eq!(n("diameter"), n("tipDia") + 2.0 * n("cornerR"), "{}", s.label);
        }
        // Gewindefräser: Ø kleiner als das Kernloch-Gewinde, Hals dünner als die Schneide
        for s in &get(&all, "thread").sizes {
            let m: f64 = s.label[1..].parse().unwrap();
            assert!(s.geo["diameter"].as_f64().unwrap() < m && s.geo["neckDia"].as_f64() < s.geo["diameter"].as_f64());
        }
    }
}
