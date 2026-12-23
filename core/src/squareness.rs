//! RECHTER WINKEL: steht X wirklich senkrecht auf Y? Rechnung zum Fenster native/src/squarewin.rs.
//!
//! Die Maschine setzt drei Punkte: 1 = Ecke, 2 = ein Stück weiter in X, 3 = ein Stück weiter in Y. Gemessen werden die drei
//! Abstände. Aus drei Seiten folgt der Winkel bei Punkt 1 (Kosinus-Satz) – ganz ohne Anschlagwinkel und auch dann richtig,
//! wenn die Schritte/mm nicht stimmen. Daraus folgt, um wie viel eine Seite des Portals zu weit vorn oder hinten steht.
//! Vorzeichen: Y ist die feste Richtung (die Schienen), das Portal liegt schief. Plus = die Seite von Punkt 2 ist zu weit in Y+.

/// was im Fenster steht (mm)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    /// gefahrene Abstände 1–2 (X) und 1–3 (Y)
    pub w: f64,
    pub l: f64,
    /// gemessene Abstände 1–2, 1–3 und 2–3; 0 = noch nicht gemessen
    pub a: f64,
    pub b: f64,
    pub d: f64,
    /// Abstand der beiden Seiten des Portals (Schienen oder Motoren)
    pub rails: f64,
    /// so genau wurde gemessen (±)
    pub acc: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bad {
    /// es fehlt noch eine Messung
    Missing,
    /// aus diesen Maßen wird kein Dreieck, oder es ist um mehr als 10° schief: verschrieben oder vertauscht
    Wrong,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    /// Winkel zwischen X und Y in Grad
    pub angle: f64,
    /// Versatz auf 1000 mm (Betrag)
    pub per_m: f64,
    /// so weit steht die Seite von Punkt 2 zu weit in Y+ (minus = Y−)
    pub shift: f64,
    /// so viel davon kann vom Messen kommen (±)
    pub unsure: f64,
    /// Länge 2–3 bei genau 90°
    pub ideal: f64,
    /// X und Y fahren falsch weit: Abweichung in Prozent, None = im Rahmen
    pub scale: [Option<f64>; 2],
}

impl Found {
    /// Abweichung kleiner als das, was das Messen hergibt
    pub fn fine(&self) -> bool {
        self.shift.abs() <= self.unsure
    }
}

/// schiefer als 10° ist keine Maschine
const MOST: f64 = 10.0;

pub fn check(i: &Input) -> Result<Found, Bad> {
    let ok = |v: f64| v.is_finite() && v > 0.0;
    if ![i.a, i.b, i.d].into_iter().all(ok) {
        return Err(Bad::Missing);
    }
    let cos = (i.a * i.a + i.b * i.b - i.d * i.d) / (2.0 * i.a * i.b);
    if !(cos.abs() < 1.0) {
        return Err(Bad::Wrong);
    }
    let lean = cos.asin();
    if lean.to_degrees().abs() > MOST {
        return Err(Bad::Wrong);
    }
    let (rails, acc) = (i.rails.max(0.0), i.acc.max(0.0));
    let ideal = i.a.hypot(i.b);
    // jede der drei Messungen darf um `acc` daneben liegen: Wirkung auf den Winkel, quadratisch zusammengezählt
    let angle_err = acc * ((ideal / (i.a * i.b)).powi(2) + (1.0 / i.a).powi(2) + (1.0 / i.b).powi(2)).sqrt();
    let scale = |real: f64, want: f64| {
        let off = real - want;
        (ok(want) && off.abs() > acc + want * 0.001).then(|| off / want * 100.0)
    };
    Ok(Found { angle: 90.0 - lean.to_degrees(), per_m: 1000.0 * lean.tan().abs(), shift: rails * lean.sin(), unsure: rails * angle_err, ideal, scale: [scale(i.a, i.w), scale(i.b, i.l)] })
}

/// Abstände für die drei Punkte: möglichst groß (je weiter auseinander, desto genauer), auf 10 mm gerundet
pub fn start(bed: [f64; 2]) -> [f64; 2] {
    bed.map(|v| if v.is_finite() { ((v * 0.8) / 10.0).floor().max(3.0) * 10.0 } else { 300.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// so stehen die Punkte wirklich, wenn das Portal um `lean` Grad schief liegt und X, Y falsch weit fahren
    fn measured(w: f64, l: f64, lean: f64, sx: f64, sy: f64) -> Input {
        let (s, c) = lean.to_radians().sin_cos();
        let (p2, p3) = ([w * sx * c, w * sx * s], [0.0, l * sy]);
        Input { w, l, a: p2[0].hypot(p2[1]), b: p3[1], d: (p2[0] - p3[0]).hypot(p2[1] - p3[1]), rails: 700.0, acc: 0.5 }
    }

    #[test]
    fn a_square_machine_is_fine() {
        // 3-4-5
        let f = check(&Input { w: 400.0, l: 300.0, a: 400.0, b: 300.0, d: 500.0, rails: 600.0, acc: 0.5 }).unwrap();
        assert!((f.angle - 90.0).abs() < 1e-9 && f.shift.abs() < 1e-9 && f.fine());
        assert_eq!((f.ideal, f.scale), (500.0, [None, None]));
    }

    #[test]
    fn the_lean_comes_back_with_its_side() {
        for lean in [-2.0, -0.3, -0.05, 0.05, 0.4, 3.0] {
            for (sx, sy) in [(1.0, 1.0), (1.02, 0.97)] {
                let f = check(&measured(500.0, 350.0, lean, sx, sy)).unwrap();
                assert!((f.angle - (90.0 - lean)).abs() < 1e-6, "{lean}: {}", f.angle);
                // die Seite von Punkt 2 steht auf 700 mm um so viel zu weit in Y+
                assert!((f.shift - 700.0 * lean.to_radians().sin()).abs() < 1e-6, "{lean}: {}", f.shift);
                assert_eq!(f.scale[0].is_some(), sx != 1.0);
                if sx != 1.0 {
                    assert!((f.scale[0].unwrap() - 2.0).abs() < 1e-9 && (f.scale[1].unwrap() + 3.0).abs() < 1e-9);
                }
            }
        }
    }

    #[test]
    fn small_differences_are_not_blamed_on_the_machine() {
        // 0,3 mm in der Diagonale sind mit dem Maßband nicht sicher zu messen
        let f = check(&Input { w: 400.0, l: 300.0, a: 400.0, b: 300.0, d: 500.3, rails: 600.0, acc: 0.5 }).unwrap();
        assert!(f.angle > 90.0 && f.shift < 0.0 && f.fine(), "{f:?}");
        // genauer gemessen zählt es
        assert!(!check(&Input { w: 400.0, l: 300.0, a: 400.0, b: 300.0, d: 500.3, rails: 600.0, acc: 0.05 }).unwrap().fine());
        // der Messfehler trifft auch wirklich ein: jede Messung um 0,5 mm daneben bleibt unter dem doppelten Wert
        for e in [[0.5, 0.0, 0.0], [0.0, -0.5, 0.0], [0.0, 0.0, 0.5], [0.5, 0.5, -0.5]] {
            let f = check(&Input { w: 400.0, l: 300.0, a: 400.0 + e[0], b: 300.0 + e[1], d: 500.0 + e[2], rails: 600.0, acc: 0.5 }).unwrap();
            assert!(f.shift.abs() < 2.0 * f.unsure, "{e:?} {f:?}");
        }
    }

    #[test]
    fn missing_and_mixed_up_values() {
        let i = Input { w: 400.0, l: 300.0, a: 400.0, b: 300.0, d: 0.0, rails: 600.0, acc: 0.5 };
        assert_eq!(check(&i), Err(Bad::Missing));
        assert_eq!(check(&Input { d: f64::NAN, ..i }), Err(Bad::Missing));
        // Diagonale mit einer Seite vertauscht, und gar kein Dreieck
        assert_eq!(check(&Input { a: 500.0, d: 400.0, ..i }), Err(Bad::Wrong));
        assert_eq!(check(&Input { d: 800.0, ..i }), Err(Bad::Wrong));
    }

    #[test]
    fn points_fit_on_the_bed() {
        assert_eq!(start([300.0, 180.0]), [240.0, 140.0]);
        assert_eq!(start([20.0, f64::NAN]), [30.0, 300.0]);
    }
}
