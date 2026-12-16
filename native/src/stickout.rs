//! ÜBERSTAND UND SPANNMUTTER: Wie weit schaut der Fräser aus der Spannzange, und wie groß ist die Mutter darüber?
//! Geht eine Bearbeitung tiefer unter die Oberseite des Materials, als der Fräser herausschaut, stößt die Mutter an.
//!
//! - je Werkzeug: Feld `stickout` (mm, von der Unterkante der Mutter bis zur Spitze); fehlt es oder ist es 0, wird nicht
//!   gewarnt und die Simulation schätzt den Überstand wie bisher
//! - je gespeicherter Fräs-Maschine: die Spannmutter (`cnc_craft_collet_nut`, Schlüssel wie beim Werkzeugmagazin);
//!   „auto“ = nach dem Schaft geschätzt wie bisher
//!
//! Maße der ER-Muttern: REGO-FIX, „ER System“, Hi-Q/ER Clamping Nuts (Ø D × Länge L); andere Muttern gibt man selbst ein.
//! Am G-Code ändert sich hier nichts, es gibt nur Hinweise.

use crate::settings::Settings;
use crate::texts::Texts;
use crate::toolsplit;
use serde_json::{json, Value};

pub const KEY: &str = "cnc_craft_collet_nut";
/// so viel Luft soll zwischen Mutter und Material bleiben (mm)
pub const AIR: f64 = 1.0;
/// längster Überstand, den das Feld annimmt (mm)
pub const MAX: f64 = 300.0;

/// Kennung, Ø, Länge (mm)
pub const NUTS: [(&str, f64, f64); 5] = [("ER11", 19.0, 11.3), ("ER16", 28.0, 17.5), ("ER20", 34.0, 19.0), ("ER25", 42.0, 20.0), ("ER32", 50.0, 22.5)];

/// Spannmutter einer Maschine
#[derive(Clone, Debug, PartialEq)]
pub struct Nut {
    /// "auto", "own" oder eine Kennung aus NUTS
    pub id: String,
    /// eigene Maße (nur bei "own" benutzt, bleiben beim Umschalten erhalten)
    pub d: f64,
    pub h: f64,
}
impl Default for Nut {
    fn default() -> Self {
        Nut { id: "auto".into(), d: 22.0, h: 20.0 }
    }
}
impl Nut {
    /// gespeicherter Wert → Mutter; Unbekanntes wird zu „auto“, Maße bleiben in einem sinnvollen Bereich
    pub fn clean(v: Option<&Value>) -> Nut {
        let std = Nut::default();
        let Some(v) = v.filter(|v| v.is_object()) else { return std };
        let id = v["id"].as_str().filter(|i| *i == "own" || NUTS.iter().any(|n| n.0 == *i)).unwrap_or("auto");
        let mm = |k: &str, alt: f64| v[k].as_f64().filter(|x| x.is_finite()).map_or(alt, |x| x.clamp(5.0, 150.0));
        Nut { id: id.into(), d: mm("d", std.d), h: mm("h", std.h) }
    }
    /// Ø und Länge; None = schätzen
    pub fn size(&self) -> Option<(f64, f64)> {
        if self.id == "own" {
            return Some((self.d, self.h));
        }
        NUTS.iter().find(|n| n.0 == self.id).map(|n| (n.1, n.2))
    }
}

pub fn load(st: &Settings) -> Nut {
    let all = st.json(KEY);
    Nut::clean(all.as_ref().and_then(|a| a.get(crate::gcode::magazine_key(st))))
}

/// alle gespeicherten Muttern mit der neuen für die Maschine `key`
fn with(all: Option<Value>, key: &str, n: &Nut) -> Value {
    let mut all = all.filter(Value::is_object).unwrap_or_else(|| json!({}));
    all[key] = json!({ "id": n.id, "d": n.d, "h": n.h });
    all
}

/// Wert für den Speicher (KEY): nur die gewählte Maschine ändert sich
pub fn to_store(st: &Settings, n: &Nut) -> String {
    with(st.json(KEY), &crate::gcode::magazine_key(st), n).to_string()
}

fn num(t: &Value, k: &str) -> f64 {
    t.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(0.0)
}

/// eingetragener Überstand eines Werkzeugs (None = nicht angegeben)
pub fn of(t: &Value) -> Option<f64> {
    Some(num(t, "stickout")).filter(|v| *v > 0.0)
}

/// So weit darf der Fräser höchstens herausschauen: 1,5 × Schaft (mindestens 10 mm) bleiben in der Spannzange.
/// None = Gesamtlänge oder Schaft fehlen
pub fn longest(t: &Value) -> Option<f64> {
    let (l, s) = (num(t, "length"), num(t, "shankDia"));
    (l > 0.0 && s > 0.0).then(|| (l - (s * 1.5).max(10.0)).max(0.0))
}

/// Werkzeug für die Simulation: dazu die Maße der Mutter (`holderDia` liest simcarve.rs, `holderH` simrig.rs)
pub fn with_nut(t: &Value, nut: &Nut) -> Value {
    let mut t = t.clone();
    if let (Some((d, h)), Some(o)) = (nut.size(), t.as_object_mut()) {
        o.insert("holderDia".into(), json!(d));
        o.insert("holderH".into(), json!(h));
    }
    t
}

/// Hinweis, wenn `t` bis `deep` mm unter die Oberseite geht und die Mutter dabei ans Material käme
pub fn warning(t: &Value, deep: f64, tx: &Texts) -> Option<String> {
    let out = of(t)?;
    if !deep.is_finite() || deep <= out - AIR + 1e-6 {
        return None;
    }
    let mm = |v: f64| crate::jsmath::js_num((v * 100.0).round() / 100.0);
    let name = t.get("name").and_then(Value::as_str).unwrap_or("?").to_string();
    let mut s = tx.tv("nat.nut.warn", &[("name", name), ("z", mm(deep)), ("l", mm(out))]);
    if let Some(l) = longest(t).filter(|l| deep > *l - AIR + 1e-6) {
        s.push(' ');
        s.push_str(&tx.tv("nat.nut.warnLong", &[("l", mm(l))]));
    }
    Some(s)
}

/// Tiefster Schnitt (mm unter Z0, nie negativ) je Abschnitt eines fertigen Fräsprogramms. Ein neuer Abschnitt beginnt
/// wie in toolsplit.rs mit einer Pause bei stehender Spindel, nachdem sie schon lief
pub fn depths(gcode: &str) -> Vec<f64> {
    let mut out = vec![0.0f64];
    let (mut on, mut ran, mut rel, mut inch) = (false, false, false, false);
    for l in gcode.lines() {
        let w = toolsplit::words(l);
        if w.is_empty() {
            continue;
        }
        let g = |v: f64| toolsplit::has(&w, 'G', v);
        if toolsplit::pause(&w) && !on && ran {
            out.push(0.0);
        }
        if toolsplit::spindle_on(&w) {
            (on, ran) = (true, true);
        }
        if toolsplit::spindle_off(&w) {
            on = false;
        }
        (rel, inch) = (g(91.0) || rel && !g(90.0), g(20.0) || inch && !g(21.0));
        // Maschinen-Koordinaten, Referenzpunkte und Wege „ab hier“ sagen nichts über die Tiefe
        if rel || g(53.0) || g(28.0) || g(30.0) || !toolsplit::motion(&w) {
            continue;
        }
        if let Some(&(_, z)) = w.iter().find(|x| x.0 == 'Z') {
            let d = -z * if inch { 25.4 } else { 1.0 };
            let last = out.last_mut().unwrap();
            *last = last.max(d);
        }
    }
    out
}

/// Hinweise zum fertigen Auftrag: je Werkzeug einer (mit der tiefsten Stelle). `sections` = Werkzeug je Abschnitt
pub fn job_warnings(gcode: &str, sections: &[Option<&Value>], tx: &Texts) -> Vec<String> {
    if !sections.iter().flatten().any(|t| of(t).is_some()) {
        return vec![];
    }
    let d = depths(gcode);
    if d.len() != sections.len() {
        return vec![];
    }
    let mut worst: Vec<(&Value, f64)> = vec![];
    for (t, z) in sections.iter().zip(d) {
        let Some(t) = *t else { continue };
        match worst.iter_mut().find(|w| std::ptr::eq(w.0, t)) {
            Some(w) => w.1 = w.1.max(z),
            None => worst.push((t, z)),
        }
    }
    worst.into_iter().filter_map(|(t, z)| warning(t, z, tx)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(out: f64) -> Value {
        json!({ "name": "Flat 6", "type": "endmill", "diameter": 6, "shankDia": 6, "fluteLen": 22, "length": 50, "stickout": out })
    }

    #[test]
    fn nut_is_kept_per_machine_and_cleaned() {
        assert_eq!(Nut::clean(None).size(), None);
        assert_eq!(Nut::clean(Some(&json!({ "id": "ER20" }))).size(), Some((34.0, 19.0)));
        assert_eq!(Nut::clean(Some(&json!({ "id": "own", "d": 21.5, "h": 900 }))).size(), Some((21.5, 150.0)));
        assert_eq!(Nut::clean(Some(&json!({ "id": "<b>" }))).id, "auto");
        let a = with(None, "m1|A", &Nut { id: "ER16".into(), ..Nut::default() });
        let b = with(Some(a), "m2|B", &Nut { id: "ER11".into(), ..Nut::default() });
        assert_eq!((b["m1|A"]["id"].clone(), b["m2|B"]["id"].clone()), (json!("ER16"), json!("ER11")));
    }

    #[test]
    fn warns_with_one_mm_air_and_only_when_filled_in() {
        let tx = Texts::new("en");
        assert!(warning(&tool(20.0), 19.0, &tx).is_none());
        let w = warning(&tool(20.0), 19.5, &tx).unwrap();
        assert!(w.contains("Flat 6") && w.contains("19.5") && w.contains("20") && !w.contains("40"), "{w}");
        // 50 mm lang, 10 mm bleiben in der Spannzange: mehr als 40 mm geht mit diesem Fräser nie
        assert_eq!(longest(&tool(20.0)), Some(40.0));
        assert!(warning(&tool(20.0), 45.0, &tx).unwrap().contains("40"));
        assert!(warning(&tool(0.0), 500.0, &tx).is_none() && warning(&json!({ "name": "x" }), 500.0, &tx).is_none());
    }

    #[test]
    fn depth_per_section() {
        let g = "G21\nG90\nG0 Z5\n(T1)\nM3 S1000\nG0 X0 Y0\nG1 Z-3 F100\nM0 (measure)\nG1 Z-12.5\nG0 Z5\nM5\nM0 (tool 2)\nM3 S1000\nG1 X5 Z-2\nG0 Z5\nG53 G0 Z-90\nG91\nG1 Z-70\nG90\nM5\nM30\n";
        // das M0 bei laufender Spindel (Nachmessen) ist kein neuer Abschnitt
        assert_eq!(depths(g), vec![12.5, 2.0]);
        let (a, b) = (tool(12.0), tool(12.0));
        let tx = Texts::new("en");
        assert_eq!(job_warnings(g, &[Some(&a), Some(&b)], &tx).len(), 1);
        assert_eq!(job_warnings(g, &[Some(&a), Some(&a)], &tx).len(), 1);
        // Abschnitte passen nicht zu den Werkzeugen: lieber nichts sagen als etwas Falsches
        assert!(job_warnings(g, &[Some(&a)], &tx).is_empty());
        assert_eq!(depths("G20\nG90\nM3\nG1 Z-1\n"), vec![25.4]);
    }
}
