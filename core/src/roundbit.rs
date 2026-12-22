//! ABRUNDFRÄSER (Issue #37): die Form der Schneide aus Ø, Radius, Ø der flachen Spitze und (wenn eingetragen) der Höhe. Die Schneide ist ein nach innen
//! gewölbter Bogen, im Holz bleibt eine runde Kante stehen. Der Mittelpunkt des Bogens liegt um den Radius unter dem oberen
//! Ende, ohne eingetragene Höhe genau am äußeren Rand – oben läuft die Rundung also glatt in die Oberfläche aus.
//!
//! Zwei Bauarten, dieselbe Rechnung:
//! - flache Spitze (Ø − 2 × Radius): der übliche Abrundfräser, die Rundung ist ein ganzer Viertelkreis
//! - spitz (Radius ab halbem Ø): fräst Zierrillen; ist der Radius größer als der halbe Ø, ist der Bogen kürzer als ein Viertel
//!
//! Auf der Packung steht oft ein Radius von genau dem halben Ø, die Rundung ist aber niedriger (Ø 12,7, R 6,35, nur 4 hoch).
//! Dafür gibt es die Höhe. Sie gilt immer genau, der Bogen läuft oben immer waagrecht aus:
//! - er passt mit dem Radius zwischen Spitze und Rand: außen bleibt ein schmaler waagrechter Rand
//! - er wäre breiter als der Platz: der Radius wird passend gemacht, damit der Bogen von der Spitze bis zum Rand reicht
//! - höher als breit: das geht mit keinem Kreis, der Viertelkreis wird in der Höhe gestreckt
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
    /// Radius der Rundung, wie eingetragen
    pub cr: f64,
    /// Höhe der Rundung über der Spitze = Tiefe beim Abrunden
    pub h: f64,
    /// hier endet der Bogen (Abstand von der Mitte); bis zum Rand ist die Schneide waagrecht
    end: f64,
    /// halbe Breite und halbe Höhe der Ellipse, zu der der Bogen gehört; bei einem Kreis beide gleich
    a: f64,
    v: f64,
}

impl RoundBit {
    /// Eine zu kleine Spitze wird passend gemacht: bei Ø 12 und Radius 3 bleiben innen 6 mm flach.
    /// `round_h` = Höhe der Rundung, 0 = aus dem Radius gerechnet
    pub fn new(diameter: f64, tip_dia: f64, corner_r: f64, round_h: f64) -> RoundBit {
        let r = (diameter / 2.0).max(0.05);
        let cr = corner_r.max(0.0);
        let tip = (tip_dia / 2.0).max(0.0).max(r - cr).min(r);
        let w = r - tip;
        let b = RoundBit { r, tip, cr, h: cr - (cr * cr - w * w).max(0.0).sqrt(), end: r, a: cr, v: cr };
        let h = round_h.max(0.0);
        if !(h > 0.01 && h.is_finite() && w > 1e-6 && cr > 0.0) {
            return b;
        }
        // so breit wird ein Bogen mit dem eingetragenen Radius, bis er diese Höhe hat
        let s = (2.0 * cr * h - h * h).max(0.0).sqrt();
        if h <= cr && s <= w {
            RoundBit { h, end: tip + s, ..b }
        } else if h <= w {
            let a = (w * w + h * h) / (2.0 * h);
            RoundBit { h, a, v: a, ..b }
        } else {
            RoundBit { h, a: w, v: h, ..b }
        }
    }

    /// aus einem Werkzeug der Bibliothek; None = anderer Fräser oder ohne Rundung
    pub fn of(t: &Value) -> Option<RoundBit> {
        let n = |k: &str| t.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        if t.get("type").and_then(Value::as_str) != Some(KIND) {
            return None;
        }
        let b = RoundBit::new(n("diameter"), n("tipDia"), n("cornerR"), n("roundH"));
        (b.h > 0.01 && b.h.is_finite()).then_some(b)
    }

    /// Breite der Rundung von oben gesehen
    pub fn w(&self) -> f64 {
        self.end - self.tip
    }

    /// Punkte auf dem Bogen vom Rand der Spitze bis nach oben, in gleichen Winkelschritten (Abstand von der Mitte, Höhe)
    pub fn arc(&self, n: usize) -> Vec<[f64; 2]> {
        let a0 = (self.w() / self.a.max(1e-9)).min(1.0).asin();
        (1..=n)
            .map(|i| {
                let x = if i == n { self.end } else { self.end - self.a * crate::jsmath::sin(a0 * (1.0 - i as f64 / n as f64)) };
                [x, self.height(x)]
            })
            .collect()
    }

    /// Höhe der Schneide über der Spitze im Abstand d von der Mitte
    pub fn height(&self, d: f64) -> f64 {
        if d <= self.tip {
            return 0.0;
        }
        if d >= self.end {
            return self.h;
        }
        let x = self.end - d;
        (self.h - self.v + self.v / self.a * (self.a * self.a - x * x).max(0.0).sqrt()).max(0.0)
    }

    /// Radius der Spur auf der Höhe `up` über der Spitze (Umkehrung von `height`)
    pub fn radius(&self, up: f64) -> f64 {
        if up >= self.h {
            return self.r;
        }
        let z = up - self.h + self.v;
        (self.end - self.a / self.v * (self.v * self.v - z * z).max(0.0).sqrt()).clamp(self.tip, self.end)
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
            let b = RoundBit::new(12.0, tip, 3.0, 0.0);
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
        let q = RoundBit::new(12.0, 0.0, 6.0, 0.0);
        assert_eq!((q.tip, q.h), (0.0, 6.0));
        // Radius größer als der halbe Ø: flacher, in der Spitze ein Knick
        let b = RoundBit::new(12.0, 0.0, 6.6, 0.0);
        assert!((b.h - (6.6 - (6.6f64 * 6.6 - 36.0).sqrt())).abs() < 1e-12 && b.h < 4.0, "{b:?}");
        assert!(b.height(1e-9) < 1e-6 && (b.height(6.0) - b.h).abs() < 1e-12);
        // oben läuft die Rundung waagrecht aus
        assert!((b.height(6.0) - b.height(5.99)) / 0.01 < 0.01);
    }

    /// Die vier Fräser auf dem Bild im Issue: Ø, Radius, Höhe der Rundung (ganze Höhe ohne das gerade Stück)
    const PACK: [(f64, f64, f64); 4] = [(12.7, 6.35, 4.0), (15.9, 8.0, 4.0), (19.05, 9.52, 4.65), (22.2, 11.0, 12.7)];

    #[test]
    fn the_sizes_on_the_package_give_the_height_on_the_package() {
        for (i, (d, r, h)) in PACK.into_iter().enumerate() {
            let b = RoundBit::new(d, 0.0, r, h);
            assert!(b.h == h && b.height(d / 2.0) == h && b.r == d / 2.0, "{b:?}");
            assert!(b.tip < 0.11 && b.height(b.tip) == 0.0 && b.height(b.tip + 0.01) > 0.01, "pointed: {b:?}");
            // oben läuft der Bogen waagrecht aus
            assert!((b.height(b.end) - b.height(b.end - 0.01)) / 0.01 < 0.01, "{b:?}");
            if i < 3 {
                // der Radius von der Packung gilt: jeder Punkt des Bogens liegt auf diesem Kreis
                for p in b.arc(12) {
                    assert!(((b.end - p[0]).hypot(p[1] - h + r) - r).abs() < 1e-9, "{b:?} {p:?}");
                }
                assert!(b.r - b.end < 1.4 && b.r > b.end, "{b:?}");
            } else {
                assert!(b.end == b.r && (b.a, b.v) == (11.0, 12.7), "{b:?}");
            }
        }
    }

    #[test]
    fn the_height_changes_the_shape_without_a_jump() {
        // Ø 12, Spitze Ø 2, R 8: Platz 5 mm, von selbst 1,755 hoch
        let auto = RoundBit::new(12.0, 2.0, 8.0, 0.0);
        let mut last = RoundBit::new(12.0, 2.0, 8.0, 0.05);
        for i in 6..=900 {
            let h = i as f64 / 100.0;
            let b = RoundBit::new(12.0, 2.0, 8.0, h);
            for x in [1.5, 2.5, 4.0, 5.5, 6.0] {
                assert!((b.height(x) - last.height(x)).abs() < 0.05, "{h} {x} {} {}", b.height(x), last.height(x));
            }
            last = b;
        }
        // die Höhe eingetragen, die sich sowieso ergibt: dieselbe Form
        let same = RoundBit::new(12.0, 2.0, 8.0, auto.h);
        assert!((0..=60).all(|i| (same.height(i as f64 / 10.0) - auto.height(i as f64 / 10.0)).abs() < 1e-9), "{same:?} {auto:?}");
        // ohne Höhe bleibt alles wie vorher, auch bei einem ganzen Viertelkreis mit Höhe = Radius
        let (q, p) = (RoundBit::new(12.0, 0.0, 3.0, 0.0), RoundBit::new(12.0, 0.0, 3.0, 3.0));
        assert!((q.tip, q.h, q.w()) == (3.0, 3.0, 3.0) && (p.tip, p.h) == (3.0, 3.0) && (p.w() - 3.0).abs() < 1e-12);
    }

    #[test]
    fn radius_is_the_inverse_of_height() {
        let plain = [(12.0, 0.0, 3.0, 0.0), (12.0, 0.0, 6.0, 0.0), (12.0, 0.0, 8.0, 0.0), (20.0, 4.0, 9.0, 0.0), (6.0, 1.0, 40.0, 0.0), (12.0, 2.0, 8.0, 4.0), (12.0, 0.0, 3.0, 1.0)];
        for (d, t, r, h) in plain.into_iter().chain(PACK.map(|(d, r, h)| (d, 0.0, r, h))) {
            let b = RoundBit::new(d, t, r, h);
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
        for (d, t, r) in [(f64::NAN, 0.0, 3.0), (12.0, f64::NAN, f64::NAN), (12.0, 99.0, 3.0), (0.0, 0.0, 0.0), (12.0, 0.0, -4.0), (12.0, 0.0, 6.0)] {
            for h in [0.0, f64::NAN, f64::INFINITY, -2.0, 1e-9, 5.0, 1e6] {
                let b = RoundBit::new(d, t, r, h);
                assert!([b.r, b.tip, b.cr, b.h, b.w(), b.height(1.0), b.radius(0.5)].iter().chain(b.arc(12).iter().flatten()).all(|v| v.is_finite()), "{h} {b:?}");
            }
        }
        assert!(RoundBit::of(&json!({ "type": "roundover", "diameter": 12, "cornerR": 0 })).is_none());
        assert!(RoundBit::of(&json!({ "type": "vbit", "diameter": 12, "cornerR": 3 })).is_none());
        assert_eq!(RoundBit::of(&json!({ "type": "roundover", "diameter": 12, "cornerR": 3 })).map(|b| b.h), Some(3.0));
        assert_eq!(RoundBit::of(&json!({ "type": "roundover", "diameter": 12.7, "cornerR": 6.35, "roundH": 4 })).map(|b| b.h), Some(4.0));
    }
}
