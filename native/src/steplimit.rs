//! EIN PFEIL-SCHRITT BIS ZUR GRENZE (jog in src-ui/connw.rs): erst das Bett (nur ohne eigenen Nullpunkt), dann – wenn die
//! Maschine referenziert ist – die Verfahrwege $130–$132 samt Z. Rechnungen aus jogrules.rs, dieselben wie beim Halten.
use crate::importdxf::parse_float;
use crate::jogrules;
use serde_json::{json, Value};
use std::collections::HashMap;

/// Was für die Grenzen nötig ist
pub struct Env<'a> {
    pub settings: &'a HashMap<String, String>,
    pub mpos: Option<[f64; 3]>,
    pub wpos: Option<[f64; 3]>,
    pub bed: [f64; 2],
    /// seit der Referenzfahrt ein Alarm (oder Reset während der Fahrt)
    pub home_lost: bool,
    /// Referenz nur vermutet (FluidNC startet ohne Alarm)
    pub unsure: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub delta: [f64; 3],
    /// Meldungen: (Text-Schlüssel, Werte)
    pub notes: Vec<(&'static str, Vec<(&'static str, String)>)>,
}

fn jv(p: Option<[f64; 3]>) -> Vec<Value> {
    p.map_or(vec![], |a| a.iter().map(|v| json!(v)).collect())
}

/// Schritt `want` ab `from` (Werkstück-Lage bzw. Ziel des laufenden Schritts) kürzen
pub fn limit(from: [f64; 3], want: [f64; 3], e: &Env) -> Step {
    let num = |k: &str| e.settings.get(k).map_or(f64::NAN, |s| parse_float(s.trim()));
    let f = |v: f64| if v.is_finite() { json!(v) } else { Value::Null };
    let (mpos, wpos) = (jv(e.mpos), jv(e.wpos));
    let env = json!({
        "travel": [f(num("$130")), f(num("$131")), f(num("$132"))],
        "homeDirMask": crate::gcodesim::to_int32(num("$23")),
        "pulloff": f(num("$27")),
        "homed": (crate::gcodesim::to_int32(num("$22")) & 1) == 1 && !e.home_lost && e.mpos.is_some() && e.wpos.is_some(),
        "unsure": e.unsure,
        "mpos": mpos, "wpos": wpos,
    });
    let boxes = jogrules::travel_box(&env);
    let boxj: Vec<Value> = boxes.iter().map(|r| r.map(|(a, b)| json!([a, b])).unwrap_or(Value::Null)).collect();
    let (bw, bh) = jogrules::jog_bed(e.bed[0], e.bed[1], &mpos, &wpos, &boxj);
    let (mut delta, clamped) = crate::mach::clamp_jog(from, want, bw, bh);
    let axis = |i: usize| ["X", "Y", "Z"][i].to_string();
    let mut notes = vec![];
    for i in clamped {
        let key = if delta[i] != 0.0 { "jog.toEdge" } else { "jog.atEdge" };
        notes.push((key, vec![("axis", axis(i)), ("b", crate::jsmath::js_num(if i == 1 { bh } else { bw }))]));
    }
    for (i, r) in boxes.iter().enumerate().take(3) {
        let Some((lo, hi)) = r else { continue };
        if delta[i] == 0.0 {
            continue;
        }
        let d = jogrules::clamp_axis(from[i], delta[i], *lo, *hi);
        if d != delta[i] {
            delta[i] = d;
            notes.push(("hj.travelEdge", vec![("axis", axis(i))]));
        }
    }
    Step { delta, notes }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(kv: &[(&str, &str)]) -> HashMap<String, String> {
        kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn z_and_xy_stop_at_the_travel_when_homed() {
        let s = set(&[("$22", "1"), ("$23", "0"), ("$27", "1"), ("$130", "300"), ("$131", "200"), ("$132", "80")]);
        // referenziert (Null oben rechts, Wege negativ), eigener Nullpunkt bei −100/−100/−40
        let e = |lost: bool| Env { settings: &s, mpos: Some([-100.0, -100.0, -40.0]), wpos: Some([0.0; 3]), bed: [300.0, 200.0], home_lost: lost, unsure: false };
        // Z: nach unten sind es noch 40 bis zum Ende des Wegs
        let r = limit([0.0; 3], [0.0, 0.0, -100.0], &e(false));
        assert!(r.delta[2] < -35.0 && r.delta[2] >= -40.0, "{r:?}");
        assert_eq!(r.notes, vec![("hj.travelEdge", vec![("axis", "Z".to_string())])]);
        // Z nach oben höchstens bis kurz unter die Schalter
        let r = limit([0.0; 3], [0.0, 0.0, 100.0], &e(false));
        assert!(r.delta[2] > 35.0 && r.delta[2] <= 40.0, "{r:?}");
        // X nach links: 200 übrig, rechts 100
        let r = limit([0.0; 3], [-500.0, 0.0, 0.0], &e(false));
        assert!(r.delta[0] >= -200.0 && r.delta[0] < -190.0, "{r:?}");
        // kleiner Schritt mittendrin: unverändert, keine Meldung
        assert_eq!(limit([0.0; 3], [10.0, -10.0, -1.0], &e(false)), Step { delta: [10.0, -10.0, -1.0], notes: vec![] });
        // Lage unbekannt nach einem Alarm: keine Verfahrweg-Grenze (wie die App)
        assert_eq!(limit([0.0; 3], [0.0, 0.0, -100.0], &e(true)).delta[2], -100.0);
    }

    #[test]
    fn bed_limit_as_before_without_homing() {
        let s = set(&[("$22", "0"), ("$130", "300"), ("$131", "200"), ("$132", "80")]);
        let e = Env { settings: &s, mpos: Some([295.0, 10.0, 0.0]), wpos: Some([295.0, 10.0, 0.0]), bed: [300.0, 200.0], home_lost: false, unsure: false };
        let r = limit([295.0, 10.0, 0.0], [10.0, -20.0, 5.0], &e);
        assert_eq!(r.delta, [5.0, -10.0, 5.0]);
        assert_eq!(r.notes.iter().map(|n| n.0).collect::<Vec<_>>(), vec!["jog.toEdge", "jog.toEdge"]);
    }
}
