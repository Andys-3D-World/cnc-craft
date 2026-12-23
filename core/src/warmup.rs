//! SPINDEL WARMLAUFEN LASSEN: Drehzahl in Stufen von langsam nach schnell, jede eine Weile. Hier nur die Rechnung und die
//! gespeicherten Werte; der Ablauf mit Stopp steht in native/src/warmwin.rs. Fährt nie, schaltet nur die Spindel.
use serde_json::{json, Map, Value};

/// Speicher: je Maschine ein Eintrag
pub const KEY: &str = "cnc_craft_spindle_warmup";
pub const STEPS_MAX: f64 = 10.0;
/// Minuten je Stufe
pub const MIN: (f64, f64) = (0.5, 60.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warm {
    pub from: f64,
    pub to: f64,
    pub steps: f64,
    /// Minuten je Stufe
    pub min: f64,
    /// vor dem ersten Fräsauftrag des Tages daran erinnern
    pub remind: bool,
    /// Tag, an dem zuletzt alle Stufen liefen (Tage seit 1970, Ortszeit), 0 = noch nie
    pub last: i64,
}

/// glatte Drehzahl, nie über `max`
fn round(v: f64, max: f64) -> f64 {
    let k = if max >= 2000.0 { 100.0 } else { 10.0 };
    ((v / k).round() * k).clamp(1.0, max.max(1.0))
}

impl Warm {
    /// gespeicherte Werte; was fehlt oder nicht stimmt, wird zur Vorgabe: ab 40 % bis zur höchsten Drehzahl, 4 × 2 Minuten
    pub fn read(v: Option<&Value>, max: f64) -> Warm {
        let max = if max.is_finite() && max >= 1.0 { max } else { 1000.0 };
        let n = |k: &str, d: f64, lo: f64, hi: f64| v.and_then(|v| v[k].as_f64()).filter(|x| x.is_finite()).unwrap_or(d).clamp(lo, hi);
        Warm {
            from: n("from", round(max * 0.4, max), 1.0, max),
            to: n("to", max, 1.0, max),
            steps: n("steps", 4.0, 1.0, STEPS_MAX).round(),
            min: n("min", 2.0, MIN.0, MIN.1),
            remind: v.is_some_and(|v| v["remind"] == true),
            last: v.and_then(|v| v["last"].as_i64()).unwrap_or(0),
        }
    }
    pub fn to_json(self) -> Value {
        json!({ "from": self.from, "to": self.to, "steps": self.steps, "min": self.min, "remind": self.remind, "last": self.last })
    }

    /// Stufen: Drehzahl und Sekunden, immer von langsam nach schnell; eine Stufe allein läuft mit der höheren Drehzahl
    pub fn plan(&self, max: f64) -> Vec<(f64, f64)> {
        let (a, b) = (self.from.min(self.to), self.from.max(self.to));
        let n = self.steps.round().clamp(1.0, STEPS_MAX) as usize;
        let sec = self.min.clamp(MIN.0, MIN.1) * 60.0;
        let mut out: Vec<(f64, f64)> = vec![];
        for i in 0..n {
            let t = if n == 1 { 1.0 } else { i as f64 / (n - 1) as f64 };
            // Anfang und Ende genau wie eingetragen
            let v = a + (b - a) * t;
            let v = if i == 0 && n > 1 { a } else if i == n - 1 { b } else { round(v, max) };
            out.push((v.min(max).max(1.0), sec));
        }
        out
    }
}

/// Speicher mit dem neuen Eintrag für die Maschine `key`; die anderen bleiben
pub fn with(all: Option<Value>, key: &str, w: &Warm) -> Value {
    let mut m: Map<String, Value> = all.and_then(|v| v.as_object().cloned()).unwrap_or_default();
    m.insert(key.into(), w.to_json());
    Value::Object(m)
}

/// Dauer als „mm:ss“
pub fn clock(sec: f64) -> String {
    let s = if sec.is_finite() { sec.max(0.0).ceil() as u64 } else { 0 };
    format!("{}:{:02}", s / 60, s % 60)
}

/// Zeilen für eine Stufe. Nur die erste schaltet ein (beim Umrichter über M8 mit M8), die anderen ändern die Drehzahl
pub fn lines(code: &str, rpm: f64, first: bool, m8: bool) -> Vec<String> {
    let mut out = vec![format!("{code} S{}", crate::jsmath::js_num(rpm))];
    if first && m8 {
        out.push("M8".into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_from_slow_to_fast() {
        let w = Warm::read(None, 24000.0);
        assert_eq!((w.from, w.to, w.steps, w.min, w.remind, w.last), (9600.0, 24000.0, 4.0, 2.0, false, 0));
        // 9600 → 24000 in 4 Stufen: Abstand 4800
        assert_eq!(w.plan(24000.0), [(9600.0, 120.0), (14400.0, 120.0), (19200.0, 120.0), (24000.0, 120.0)]);
        // vertauscht eingetragen: trotzdem von langsam nach schnell
        let back = Warm { from: 24000.0, to: 20000.0, steps: 3.0, ..w };
        assert_eq!(back.plan(24000.0).iter().map(|p| p.0).collect::<Vec<_>>(), [20000.0, 22000.0, 24000.0]);
        // eine Stufe: gleich die obere Drehzahl; Board mit kleinerem $30: nie darüber
        assert_eq!(Warm { steps: 1.0, min: 5.0, ..w }.plan(24000.0), [(24000.0, 300.0)]);
        assert!(w.plan(12000.0).iter().all(|p| p.0 <= 12000.0));
        // Zwischenstufen glatt: 1000 … 24000 in 4 Stufen = 8666,7 und 16333,3
        assert_eq!(Warm { from: 1000.0, ..w }.plan(24000.0).iter().map(|p| p.0).collect::<Vec<_>>(), [1000.0, 8700.0, 16300.0, 24000.0]);
    }

    #[test]
    fn stored_values_are_checked() {
        let v = json!({ "from": -5, "to": 99999, "steps": 40, "min": 0, "remind": true, "last": 20000 });
        let w = Warm::read(Some(&v), 18000.0);
        assert_eq!((w.from, w.to, w.steps, w.min, w.remind, w.last), (1.0, 18000.0, 10.0, 0.5, true, 20000));
        assert_eq!(Warm::read(Some(&json!("x")), f64::NAN), Warm::read(None, 1000.0));
        let all = with(Some(json!({ "a": { "from": 1 } })), "b", &w);
        assert_eq!((all["a"]["from"].as_f64(), Warm::read(Some(&all["b"]), 18000.0)), (Some(1.0), w));
        assert_eq!((clock(0.0), clock(59.2), clock(605.0), clock(-3.0)), ("0:00".into(), "1:00".into(), "10:05".into(), "0:00".into()));
        assert_eq!(lines("M4", 8000.0, true, true), ["M4 S8000", "M8"]);
        assert_eq!(lines("M3", 12000.0, false, true), ["M3 S12000"]);
    }
}
