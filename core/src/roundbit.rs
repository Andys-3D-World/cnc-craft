//! ABRUNDFRÄSER (Issue #37): die Form der Schneide aus Ø, Radius und Ø der flachen Spitze. Die Schneide ist ein nach innen
//! gewölbter Bogen, im Holz bleibt eine runde Kante stehen. Der Mittelpunkt des Bogens liegt um den Radius unter dem oberen
//! Ende, genau am äußeren Rand – oben läuft die Rundung also glatt in die Oberfläche aus.
//!
//! Zwei Bauarten, dieselbe Rechnung:
//! - flache Spitze (Ø − 2 × Radius): der übliche Abrundfräser, die Rundung ist ein ganzer Viertelkreis
//! - spitz (Radius ab halbem Ø): fräst Zierrillen; ist der Radius größer als der halbe Ø, ist der Bogen kürzer als ein Viertel
//!
//! Gebraucht von Simulation (carvesim.rs), Werkzeugbild (toolprofile.rs) und „Kante abrunden“ (milljob.rs, millgcode.rs).

use serde_json::Value;

/// Werkzeugart und Bearbeitung heißen gleich
pub const KIND: &str = "roundover";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundBit {
    /// halber Ø
    pub r: f64,
    /// Radius der flachen Spitze (0 = spitz)
    pub tip: f64,
    /// Radius der Rundung
    pub cr: f64,
    /// Höhe der Rundung über der Spitze = Tiefe beim Abrunden
    pub h: f64,
}

impl RoundBit {
    /// Eine zu kleine Spitze wird passend gemacht: bei Ø 12 und Radius 3 bleiben innen 6 mm flach
    pub fn new(diameter: f64, tip_dia: f64, corner_r: f64) -> RoundBit {
        let r = (diameter / 2.0).max(0.05);
        let cr = corner_r.max(0.0);
        let tip = (tip_dia / 2.0).max(0.0).max(r - cr).min(r);
        let w = r - tip;
        RoundBit { r, tip, cr, h: cr - (cr * cr - w * w).max(0.0).sqrt() }
    }

    /// aus einem Werkzeug der Bibliothek; None = anderer Fräser oder ohne Rundung
    pub fn of(t: &Value) -> Option<RoundBit> {
        let n = |k: &str| t.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        if t.get("type").and_then(Value::as_str) != Some(KIND) {
            return None;
        }
        let b = RoundBit::new(n("diameter"), n("tipDia"), n("cornerR"));
        (b.h > 0.01 && b.h.is_finite()).then_some(b)
    }

    /// Breite der Rundung von oben gesehen
    pub fn w(&self) -> f64 {
        self.r - self.tip
    }

    /// Höhe der Schneide über der Spitze im Abstand d von der Mitte
    pub fn height(&self, d: f64) -> f64 {
        if d <= self.tip {
            return 0.0;
        }
        let x = self.r - d;
        (self.h - self.cr + (self.cr * self.cr - x * x).max(0.0).sqrt()).max(0.0)
    }

    /// Radius der Spur auf der Höhe `up` über der Spitze (Umkehrung von `height`)
    pub fn radius(&self, up: f64) -> f64 {
        if up >= self.h {
            return self.r;
        }
        let z = up - self.h + self.cr;
        (self.r - (self.cr * self.cr - z * z).max(0.0).sqrt()).clamp(self.tip, self.r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_flat_tipped_bit_makes_a_quarter_circle() {
        // Ø 12, R 3: innen 6 mm flach, Rundung 3 × 3 – auch wenn die Spitze nicht eingetragen ist
        for tip in [0.0, 6.0] {
            let b = RoundBit::new(12.0, tip, 3.0);
            assert_eq!((b.tip, b.w(), b.h), (3.0, 3.0, 3.0));
            assert_eq!((b.height(0.0), b.height(3.0), b.height(6.0)), (0.0, 0.0, 3.0));
            // Punkt auf dem Viertelkreis: Mittelpunkt (6, 0)
            for d in [3.2f64, 4.0, 5.5] {
                assert!(((6.0 - d).hypot(b.height(d)) - 3.0).abs() < 1e-12, "{d}");
            }
        }
    }

    #[test]
    fn a_pointed_bit_like_in_the_issue() {
        // spitz, Radius = halber Ø: Viertelkreis bis in die Spitze
        let q = RoundBit::new(12.0, 0.0, 6.0);
        assert_eq!((q.tip, q.h), (0.0, 6.0));
        // Radius größer als der halbe Ø: flacher, in der Spitze ein Knick
        let b = RoundBit::new(12.0, 0.0, 6.6);
        assert!((b.h - (6.6 - (6.6f64 * 6.6 - 36.0).sqrt())).abs() < 1e-12 && b.h < 4.0, "{b:?}");
        assert!(b.height(1e-9) < 1e-6 && (b.height(6.0) - b.h).abs() < 1e-12);
        // oben läuft die Rundung waagrecht aus
        assert!((b.height(6.0) - b.height(5.99)) / 0.01 < 0.01);
    }

    #[test]
    fn radius_is_the_inverse_of_height() {
        for (d, t, r) in [(12.0, 0.0, 3.0), (12.0, 0.0, 6.0), (12.0, 0.0, 8.0), (20.0, 4.0, 9.0), (6.0, 1.0, 40.0)] {
            let b = RoundBit::new(d, t, r);
            let mut last = 0.0;
            for i in 0..=50 {
                let x = b.tip + b.w() * i as f64 / 50.0;
                let z = b.height(x);
                assert!(z >= last - 1e-12, "{b:?} {x}");
                last = z;
                if i > 0 && i < 50 {
                    assert!((b.radius(z) - x).abs() < 1e-6, "{b:?} {x} {}", b.radius(z));
                }
            }
            assert!(b.radius(b.h + 1.0) == b.r && (b.radius(0.0) - b.tip).abs() < 1e-9, "{b:?}");
        }
    }

    #[test]
    fn broken_sizes_do_not_break_anything() {
        for (d, t, r) in [(f64::NAN, 0.0, 3.0), (12.0, f64::NAN, f64::NAN), (12.0, 99.0, 3.0), (0.0, 0.0, 0.0), (12.0, 0.0, -4.0)] {
            let b = RoundBit::new(d, t, r);
            assert!([b.r, b.tip, b.cr, b.h, b.height(1.0), b.radius(0.5)].iter().all(|v| v.is_finite()), "{b:?}");
        }
        assert!(RoundBit::of(&json!({ "type": "roundover", "diameter": 12, "cornerR": 0 })).is_none());
        assert!(RoundBit::of(&json!({ "type": "vbit", "diameter": 12, "cornerR": 3 })).is_none());
        assert_eq!(RoundBit::of(&json!({ "type": "roundover", "diameter": 12, "cornerR": 3 })).map(|b| b.h), Some(3.0));
    }
}
