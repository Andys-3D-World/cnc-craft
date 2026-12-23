//! T-NUT UND SCHLÜSSELLOCH: ein Fräser mit breitem Kopf und dünnem Hals fräst eine Nut, die unten breiter ist als oben.
//!
//! Der Kopf darf nie mitten in der Nut nach oben: er risse das Material über sich heraus. Darum gibt es eine eigene
//! Bearbeitung mit genau drei Wegen, und bei allen dreien geht der Fräser nur dort hoch, wo er auch herunterkam oder
//! schon neben dem Material steht:
//! - `Hole`: am Anfang der Linie eintauchen (rundes Loch so breit wie der Kopf), hin und denselben Weg zurück
//! - `Edge`: neben der Kante eintauchen, hin und denselben Weg zurück
//! - `Through`: neben der Kante eintauchen und am anderen Ende neben dem Material wieder heraus
//!
//! Immer in einem Durchgang: in halber Tiefe läge der Kopf höher und nähme das Material weg, das oben stehen bleiben soll.
//!
//! Gebraucht von milljob.rs, millgcode.rs, Simulation (carvesim.rs, simcarve.rs), Werkzeugbild (toolprofile.rs).
use crate::polyoffset::point_in_poly;
use serde::Deserialize;
use serde_json::Value;

/// Werkzeugart und Bearbeitung heißen gleich
pub const KIND: &str = "tslot";
/// so viel Material bleibt über dem Kopf mindestens stehen (mm)
pub const MIN_LIP: f64 = 1.0;
/// so weit neben dem Material steht der Rand des Kopfs beim Eintauchen von der Kante (mm)
pub const AIR: f64 = 2.0;

type P = [f64; 2];

/// Wo der Fräser hinein- und hinauskommt
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Way {
    #[default]
    Hole,
    Edge,
    Through,
}
impl Way {
    pub const ALL: [(&'static str, Way); 3] = [("hole", Way::Hole), ("edge", Way::Edge), ("through", Way::Through)];
    /// Angabe an der Form (`slotIn`); fehlt sie oder ist sie unbekannt, gilt das Loch
    pub fn read(v: Option<&Value>) -> &'static str {
        let t = v.and_then(Value::as_str).unwrap_or("");
        Way::ALL.iter().find(|w| w.0 == t).map_or("hole", |w| w.0)
    }
}

/// Maße des Fräsers in mm
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Bit {
    /// Ø des Kopfs
    pub head: f64,
    /// Ø des Halses
    pub neck: f64,
    /// Höhe des Kopfs
    pub h: f64,
    /// von der Spitze bis zum Schaft: tiefer geht es nicht (0 = nicht angegeben)
    pub reach: f64,
    /// der Hals schneidet mit (Schlüsselloch-Fräser für Holz); sonst muss die Nut für den Hals schon da sein
    pub cuts: bool,
}

impl Bit {
    /// aus einem Werkzeug der Bibliothek; None = andere Art oder Maße, die nicht passen
    pub fn of(t: &Value) -> Option<Bit> {
        if t.get("type").and_then(Value::as_str) != Some(KIND) {
            return None;
        }
        let n = |k: &str| t.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(0.0);
        let b = Bit { head: n("diameter"), neck: n("neckDia"), h: n("headH"), reach: n("fluteLen").max(0.0), cuts: t.get("neckCuts") == Some(&Value::Bool(true)) };
        (b.neck > 0.0 && b.head > b.neck + 1e-6 && b.h > 0.0).then_some(b)
    }
    /// Material, das über dem Kopf stehen bleibt
    pub fn lip(&self, depth: f64) -> f64 {
        depth.abs() - self.h
    }
    /// Warum diese Tiefe nicht geht (Ende eines Textschlüssels `gcw.slot…`)
    pub fn problem(&self, depth: f64) -> Option<&'static str> {
        let d = depth.abs();
        if self.lip(d) < MIN_LIP - 1e-6 {
            Some("Shallow")
        } else if self.reach > 0.0 && d > self.reach + 1e-6 {
            Some("Deep")
        } else {
            None
        }
    }
}

fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
/// `by` mm über `a` hinaus, von `b` weg
fn beyond(a: P, b: P, by: f64) -> P {
    let l = dist(a, b);
    [a[0] + (a[0] - b[0]) / l * by, a[1] + (a[1] - b[1]) / l * by]
}

/// Der ganze Weg in einem Zug: eintauchen am ersten Punkt, hochfahren am letzten. None = keine Linie.
/// Eine geschlossene Form läuft einmal herum und hört am Loch auf, eine Kante hat sie nicht.
pub fn path(pts: &[P], closed: bool, way: Way, head_r: f64) -> Option<Vec<P>> {
    let mut l: Vec<P> = Vec::with_capacity(pts.len() * 2 + 1);
    for p in pts.iter().filter(|p| p[0].is_finite() && p[1].is_finite()) {
        if l.last().is_none_or(|q| dist(*q, *p) > 1e-6) {
            l.push(*p);
        }
    }
    if closed && l.len() > 2 && dist(l[0], l[l.len() - 1]) <= 1e-6 {
        l.pop();
    }
    if l.len() < 2 {
        return None;
    }
    if closed && l.len() > 2 {
        l.push(l[0]);
        return Some(l);
    }
    let out = head_r.max(0.0) + AIR;
    if way != Way::Hole {
        l.insert(0, beyond(l[0], l[1], out));
    }
    if way == Way::Through {
        let n = l.len();
        l.push(beyond(l[n - 1], l[n - 2], out));
        return Some(l);
    }
    let back: Vec<P> = l.iter().rev().skip(1).copied().collect();
    l.extend(back);
    Some(l)
}

/// Was vor der T-Nut schon gefräst ist, für die Frage, ob Hals und Kopf Platz haben
#[derive(Clone, Debug)]
pub struct Before {
    /// `Line`: Bahn, `Hole`: nur die Mitte, `Area`: Rand einer Tasche (mm)
    pub pts: Vec<P>,
    pub kind: Cleared,
    /// so breit ist die Nut bzw. das Loch (bei einer Tasche ohne Bedeutung)
    pub width: f64,
    pub depth: f64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cleared {
    Line,
    Hole,
    Area,
}

fn seg_dist(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    dist(p, [a[0] + dx * t, a[1] + dy * t])
}

impl Before {
    /// passt an der Stelle `p` ein Kreis mit Radius `r` hinein? (0,05 mm Spiel für gerundete Punkte)
    fn room(&self, p: P, r: f64) -> bool {
        const PLAY: f64 = 0.05;
        let n = self.pts.len();
        match self.kind {
            Cleared::Hole => self.pts.first().is_some_and(|c| dist(*c, p) + r <= self.width / 2.0 + PLAY),
            Cleared::Line => self.pts.windows(2).any(|w| seg_dist(p, w[0], w[1]) + r <= self.width / 2.0 + PLAY),
            Cleared::Area => n > 2 && point_in_poly(p[0], p[1], &self.pts) && (0..n).all(|i| seg_dist(p, self.pts[i], self.pts[(i + 1) % n]) + PLAY >= r),
        }
    }
}

/// Was dem Fräser im Weg ist, wenn sein Hals nicht schneidet: "Plunge" = kein Loch für den Kopf, "Pre" = keine Nut für den Hals
pub fn missing(b: &Bit, line: &[P], way: Way, depth: f64, before: &[Before]) -> Vec<&'static str> {
    let mut out = vec![];
    if b.cuts || line.is_empty() {
        return out;
    }
    let d = depth.abs();
    if way == Way::Hole && !before.iter().any(|x| x.depth >= d - 1e-6 && x.room(line[0], b.head / 2.0)) {
        out.push("Plunge");
    }
    // jeder Punkt der Linie (auch die Mitten) muss frei sein, so tief wie der Hals reicht
    let need = b.lip(d);
    let open = |p: P| before.iter().any(|x| x.depth >= need - 1e-6 && x.room(p, b.neck / 2.0));
    let mids = line.windows(2).map(|w| [(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0]);
    if !line.iter().copied().chain(mids).all(open) {
        out.push("Pre");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bit(cuts: bool) -> Bit {
        Bit { head: 10.0, neck: 5.0, h: 4.0, reach: 12.0, cuts }
    }

    /// the tool never goes up inside the slot: the last point is the first one, or it is beside the material
    #[test]
    fn it_leaves_where_it_came_in_or_beside_the_material() {
        let l = [[10.0, 20.0], [30.0, 20.0], [30.0, 50.0]];
        assert_eq!(path(&l, false, Way::Hole, 5.0).unwrap(), vec![[10.0, 20.0], [30.0, 20.0], [30.0, 50.0], [30.0, 20.0], [10.0, 20.0]]);
        // Kante: 5 mm Kopfradius + 2 mm Luft vor dem Anfang
        assert_eq!(path(&l, false, Way::Edge, 5.0).unwrap(), vec![[3.0, 20.0], [10.0, 20.0], [30.0, 20.0], [30.0, 50.0], [30.0, 20.0], [10.0, 20.0], [3.0, 20.0]]);
        assert_eq!(path(&l, false, Way::Through, 5.0).unwrap(), vec![[3.0, 20.0], [10.0, 20.0], [30.0, 20.0], [30.0, 50.0], [30.0, 57.0]]);
    }

    #[test]
    fn a_closed_shape_runs_once_around_and_ends_at_its_hole() {
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        for way in [Way::Hole, Way::Edge, Way::Through] {
            assert_eq!(path(&sq, true, way, 5.0).unwrap(), vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [0.0, 0.0]]);
        }
        // der letzte Punkt steht schon auf dem ersten: nicht doppelt
        let mut again = sq.to_vec();
        again.push([0.0, 0.0]);
        assert_eq!(path(&again, true, Way::Hole, 5.0).unwrap().len(), 5);
    }

    #[test]
    fn points_on_top_of_each_other_and_single_points_are_no_line() {
        assert_eq!(path(&[[1.0, 1.0], [1.0, 1.0]], false, Way::Edge, 5.0), None);
        assert_eq!(path(&[], false, Way::Hole, 5.0), None);
        assert_eq!(path(&[[0.0, 0.0], [0.0, 0.0], [4.0, 0.0]], false, Way::Through, 1.0).unwrap(), vec![[-3.0, 0.0], [0.0, 0.0], [4.0, 0.0], [7.0, 0.0]]);
    }

    #[test]
    fn the_head_stays_under_the_surface_and_the_shank_above_it() {
        let b = bit(true);
        // Kopf 4 hoch: bei 5 bleibt genau 1 mm darüber stehen
        assert_eq!((b.problem(-4.9), b.problem(-5.0), b.problem(-12.0), b.problem(-12.1)), (Some("Shallow"), None, None, Some("Deep")));
        assert_eq!(b.lip(-8.0), 4.0);
        assert_eq!(Bit { reach: 0.0, ..b }.problem(-40.0), None);
    }

    #[test]
    fn a_tool_needs_a_head_wider_than_its_neck() {
        let t = |d: f64, n: f64, h: f64| json!({ "type": "tslot", "diameter": d, "neckDia": n, "headH": h, "fluteLen": 12, "neckCuts": true });
        assert_eq!(Bit::of(&t(10.0, 5.0, 4.0)), Some(bit(true)));
        assert_eq!((Bit::of(&t(5.0, 5.0, 4.0)), Bit::of(&t(10.0, 0.0, 4.0)), Bit::of(&t(10.0, 5.0, 0.0))), (None, None, None));
        assert_eq!(Bit::of(&json!({ "type": "endmill", "diameter": 10, "neckDia": 5, "headH": 4 })), None);
    }

    /// a neck without cutting edges needs a groove, and the head a hole
    #[test]
    fn a_plain_neck_needs_the_groove_first() {
        let l = [[0.0, 0.0], [50.0, 0.0]];
        let groove = |w: f64, d: f64| Before { pts: vec![[0.0, 0.0], [50.0, 0.0]], kind: Cleared::Line, width: w, depth: d };
        let hole = |w: f64, d: f64| Before { pts: vec![[0.0, 0.0]], kind: Cleared::Hole, width: w, depth: d };
        assert_eq!(missing(&bit(true), &l, Way::Hole, -8.0, &[]), Vec::<&str>::new());
        assert_eq!(missing(&bit(false), &l, Way::Hole, -8.0, &[]), ["Plunge", "Pre"]);
        assert_eq!(missing(&bit(false), &l, Way::Edge, -8.0, &[]), ["Pre"]);
        // Tiefe 8, Kopf 4: die Nut für den Hals muss 4 tief sein, das Loch für den Kopf 8
        assert!(missing(&bit(false), &l, Way::Edge, -8.0, &[groove(5.0, 4.0)]).is_empty());
        assert_eq!(missing(&bit(false), &l, Way::Edge, -8.0, &[groove(4.0, 8.0)]), ["Pre"]);
        assert_eq!(missing(&bit(false), &l, Way::Edge, -8.0, &[groove(6.0, 3.0)]), ["Pre"]);
        assert!(missing(&bit(false), &l, Way::Hole, -8.0, &[groove(6.0, 8.0), hole(10.0, 8.0)]).is_empty());
        assert_eq!(missing(&bit(false), &l, Way::Hole, -8.0, &[groove(6.0, 8.0), hole(10.0, 7.0)]), ["Plunge"]);
        // nur die halbe Strecke vorgefräst
        assert_eq!(missing(&bit(false), &l, Way::Edge, -8.0, &[Before { pts: vec![[0.0, 0.0], [25.0, 0.0]], ..groove(6.0, 8.0) }]), ["Pre"]);
        // eine Tasche rund um die Linie: 6 breit reicht für den Hals (5), für den Kopf (10) nicht
        let area = |h: f64| Before { pts: vec![[-h, -h], [50.0 + h, -h], [50.0 + h, h], [-h, h]], kind: Cleared::Area, width: 0.0, depth: 8.0 };
        assert_eq!(missing(&bit(false), &l, Way::Hole, -8.0, &[area(3.0)]), ["Plunge"]);
        assert!(missing(&bit(false), &l, Way::Hole, -8.0, &[area(5.0)]).is_empty());
    }

    #[test]
    fn unknown_ways_are_the_hole() {
        assert_eq!((Way::read(None), Way::read(Some(&json!("edge"))), Way::read(Some(&json!(3)))), ("hole", "edge", "hole"));
        assert_eq!(serde_json::from_value::<Way>(json!("through")).unwrap(), Way::Through);
    }
}
