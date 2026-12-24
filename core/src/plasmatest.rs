//! TESTSCHNITTE FÜR PLASMA: vier kleine Tests, die Schnittspalt, Geschwindigkeit, Einstechzeit und kleine Löcher für das eigene
//! Gerät und Blech finden. Jede Form trägt die Werte ihres Tests bei sich (`plasmaTest`, siehe plasmajob.rs); der Schnitt in der
//! Bibliothek ändert sich erst, wenn das Ergebnis übernommen wird. Alles in mm.
use crate::shapes::Pt;
use serde_json::{json, Value};

pub const TESTS: [&str; 4] = ["kerf", "speed", "pierce", "holes"];
/// Quadrat für den Schnittspalt
pub const SQUARE: f64 = 50.0;
const LINE: f64 = 60.0;
const SHORT: f64 = 30.0;
/// so viel länger ist die erste Linie: daran sieht man auch auf dem gewendeten Blech, wo Nummer 1 liegt
const FIRST: f64 = 15.0;
const GAP: f64 = 15.0;

/// Was der Schnitt und die Einstellungen jetzt sagen
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Now {
    pub speed: f64,
    pub pierce: f64,
    pub kerf: f64,
    /// eigener Schnittspalt kleiner Löcher (0 = wie sonst)
    pub hole_kerf: f64,
    pub small_hole: f64,
    /// Prozent
    pub hole_speed: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Vals {
    pub test: String,
    pub from: f64,
    pub to: f64,
    pub n: f64,
    /// Durchmesser der Löcher
    pub dia: f64,
    /// gewählte Nummer, ab 1
    pub best: f64,
    pub measured: f64,
}

/// eine Form des Tests
#[derive(Clone, PartialEq, Debug)]
pub enum Piece {
    Square { x: f64, y: f64, w: f64 },
    Line { a: Pt, b: Pt },
    Hole { x: f64, y: f64, d: f64 },
}

impl Vals {
    /// Vorschlag rund um die Werte von jetzt
    pub fn start(test: &str, now: &Now) -> Vals {
        let round = |v: f64, s: f64| (v / s).round() * s;
        let (from, to, n) = match test {
            "speed" => (round(now.speed * 0.6, 50.0).max(50.0), round(now.speed * 1.4, 50.0).max(100.0), 7.0),
            "pierce" => (0.0, round((now.pierce * 2.0).max(0.6), 0.1), 7.0),
            "holes" => (40.0, 80.0, 5.0),
            _ => (0.0, 0.0, 1.0),
        };
        let dia = if now.small_hole > 0.0 { now.small_hole.min(12.0) } else { 12.0 };
        Vals { test: test.into(), from, to, n, dia, best: ((n + 1.0) / 2.0).round(), measured: 0.0 }
    }
    /// Werte der Reihe, links nach rechts
    pub fn row(&self) -> Vec<f64> {
        let n = (self.n.round() as usize).clamp(2, 12);
        let digits = if self.test == "pierce" { 100.0 } else { 1.0 };
        (0..n).map(|i| ((self.from + (self.to - self.from) * i as f64 / (n - 1) as f64) * digits).round() / digits).collect()
    }
    /// Formen mit ihren Werten, unten links bei (0, 0); die Größe des Ganzen steht in `size`
    pub fn pieces(&self, now: &Now) -> Vec<(Piece, Value)> {
        let (own, hole) = (now.kerf, if now.hole_kerf > 0.0 { now.hole_kerf } else { now.kerf });
        match self.test.as_str() {
            "kerf" => vec![(Piece::Square { x: 0.0, y: 0.0, w: SQUARE }, json!({ "kerf": own }))],
            "holes" => self
                .row()
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    // kleine Löcher bremst die Einstellung selbst: so umgerechnet, dass am Ende genau dieser Anteil herauskommt
                    let small = now.small_hole > 0.0 && self.dia <= now.small_hole && now.hole_speed > 0.0;
                    let v = now.speed * p / if small { now.hole_speed } else { 100.0 };
                    let x = self.dia / 2.0 + i as f64 * (self.dia + GAP);
                    (Piece::Hole { x, y: self.dia / 2.0, d: self.dia }, json!({ "speed": v, "holeKerf": hole, "kerf": hole }))
                })
                .collect(),
            t => self
                .row()
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let l = if t == "speed" { LINE } else { SHORT } + if i == 0 { FIRST } else { 0.0 };
                    let x = i as f64 * GAP;
                    (Piece::Line { a: Pt { x, y: 0.0 }, b: Pt { x, y: l } }, if t == "speed" { json!({ "speed": v }) } else { json!({ "pierceDelay": v }) })
                })
                .collect(),
        }
    }
    /// Breite und Höhe der Formen
    pub fn size(&self) -> [f64; 2] {
        let n = self.row().len() as f64;
        match self.test.as_str() {
            "kerf" => [SQUARE, SQUARE],
            "holes" => [n * self.dia + (n - 1.0) * GAP, self.dia],
            t => [(n - 1.0) * GAP, if t == "speed" { LINE } else { SHORT } + FIRST],
        }
    }
    /// Ergebnis: (Werte für den Schnitt, Werte für die Einstellungen). None = der Messwert fehlt oder kann nicht stimmen
    pub fn found(&self, now: &Now) -> Option<(Value, Value)> {
        let row = self.row();
        let pick = row.get((self.best.round() as usize).clamp(1, row.len()) - 1).copied()?;
        let ok = |k: f64| (0.2..=8.0).contains(&k).then(|| (k * 100.0).round() / 100.0);
        Some(match self.test.as_str() {
            // Teil kleiner als gewollt: die Fuge ist breiter als eingestellt
            "kerf" => (json!({ "kerf": ok(now.kerf + SQUARE - self.measured).filter(|_| self.measured > 0.0)? }), json!({})),
            "speed" => (json!({ "speed": pick }), json!({})),
            "pierce" => (json!({ "pierceDelay": pick }), json!({})),
            // Loch größer als gewollt: die Fuge ist breiter
            _ => {
                let hk = if now.hole_kerf > 0.0 { now.hole_kerf } else { now.kerf };
                let mut c = json!({});
                if self.measured > 0.0 {
                    c["holeKerf"] = json!(ok(hk + self.measured - self.dia)?);
                }
                (c, json!({ "holeSpeed": pick, "smallHole": now.small_hole.max(self.dia) }))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Now = Now { speed: 2000.0, pierce: 0.5, kerf: 1.5, hole_kerf: 0.0, small_hole: 25.0, hole_speed: 60.0 };

    #[test]
    fn rows_run_from_first_to_last() {
        let v = Vals::start("speed", &NOW);
        assert_eq!(v.row(), [1200.0, 1467.0, 1733.0, 2000.0, 2267.0, 2533.0, 2800.0]);
        assert_eq!(Vals::start("pierce", &NOW).row(), [0.0, 0.17, 0.33, 0.5, 0.67, 0.83, 1.0]);
        let p = v.pieces(&NOW);
        assert_eq!(p[1].1, json!({ "speed": 1467.0 }));
        assert_eq!(p[0].0, Piece::Line { a: Pt { x: 0.0, y: 0.0 }, b: Pt { x: 0.0, y: 75.0 } });
        assert_eq!(v.size(), [90.0, 75.0]);
    }

    /// 40 % von 2000 = 800: kleine Löcher bremst die Einstellung auf 60 %, also steht 1333 an der Form
    #[test]
    fn holes_run_at_the_share_that_is_shown() {
        let v = Vals::start("holes", &NOW);
        let p = v.pieces(&NOW);
        assert_eq!(p.len(), 5);
        for (i, want) in [800.0, 1000.0, 1200.0, 1400.0, 1600.0].iter().enumerate() {
            assert!((p[i].1["speed"].as_f64().unwrap() * 0.6 - want).abs() < 1e-9);
            assert_eq!(p[i].1["holeKerf"], 1.5);
        }
        // ohne „kleine Löcher“ gilt der Anteil direkt
        let off = Now { small_hole: 0.0, ..NOW };
        assert_eq!(v.pieces(&off)[0].1["speed"], 800.0);
    }

    #[test]
    fn results_worked_out_by_hand() {
        // Teil 49,6 statt 50 bei 1,5 eingestelltem Spalt → 1,9
        let k = Vals { measured: 49.6, ..Vals::start("kerf", &NOW) };
        assert_eq!(k.found(&NOW), Some((json!({ "kerf": 1.9 }), json!({}))));
        assert_eq!(Vals { measured: 0.0, ..k.clone() }.found(&NOW), None);
        assert_eq!(Vals { measured: 60.0, ..k }.found(&NOW), None);
        let s = Vals { best: 2.0, ..Vals::start("speed", &NOW) };
        assert_eq!(s.found(&NOW), Some((json!({ "speed": 1467.0 }), json!({}))));
        // Loch 12,3 statt 12 → Spalt 1,8; ohne Messung nur die Geschwindigkeit
        let h = Vals { best: 2.0, measured: 12.3, ..Vals::start("holes", &NOW) };
        assert_eq!(h.found(&NOW), Some((json!({ "holeKerf": 1.8 }), json!({ "holeSpeed": 50.0, "smallHole": 25.0 }))));
        assert_eq!(Vals { measured: 0.0, ..h }.found(&NOW), Some((json!({}), json!({ "holeSpeed": 50.0, "smallHole": 25.0 }))));
    }
}
