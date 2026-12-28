//! BAUKASTEN AUS PLATTEN: Teile mit Fläche, Gravur und ihrer Lage im fertigen Stück. Ein Teil kann mehrfach vorkommen; was
//! geschnitten wird und was die 3D-Ansicht zeigt, kommt so aus einer Rechnung. `clash` prüft, dass kein Teil im anderen steckt.
//! Welt: x nach rechts, y nach hinten, z nach oben, mm. Teile liegen in ihrer Ebene von 0 (Unterseite) bis zur Dicke.
use crate::flatkit::{area_of, cut, slot, union, XY};
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;

pub type V3 = [f64; 3];

/// Punkt (x, y) des Teils liegt bei o + u·x + v·y, die Dicke geht in Richtung u × v
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub o: V3,
    pub u: V3,
    pub v: V3,
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
impl Place {
    /// liegt: x nach rechts, y nach hinten, die Dicke nach oben
    pub fn flat(o: V3) -> Place {
        Place { o, u: [1.0, 0.0, 0.0], v: [0.0, 1.0, 0.0] }
    }
    /// steht quer: x nach rechts, y nach oben; `o` liegt auf der Rückseite, die Dicke kommt nach vorn
    pub fn front(o: V3) -> Place {
        Place { o, u: [1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] }
    }
    /// steht längs: x nach hinten, y nach oben, die Dicke nach rechts
    pub fn side(o: V3) -> Place {
        Place { o, u: [0.0, 1.0, 0.0], v: [0.0, 0.0, 1.0] }
    }
    pub fn n(&self) -> V3 {
        cross(self.u, self.v)
    }
    #[cfg(test)]
    pub fn at(&self, x: f64, y: f64, s: f64) -> V3 {
        let n = self.n();
        [0, 1, 2].map(|k| self.o[k] + self.u[k] * x + self.v[k] * y + n[k] * s)
    }
    #[cfg(test)]
    /// zurück in die Ebene des Teils: x, y und wie weit in der Dicke
    pub fn back(&self, p: V3) -> V3 {
        let d = [0, 1, 2].map(|k| p[k] - self.o[k]);
        [self.u, self.v, self.n()].map(|a| a[0] * d[0] + a[1] * d[1] + a[2] * d[2])
    }
    pub fn plus(mut self, d: V3) -> Place {
        self.o = [0, 1, 2].map(|k| self.o[k] + d[k]);
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct Piece {
    /// Name in der 3D-Ansicht und auf dem Bett: Text `gen.3d.p.<name>`
    pub name: &'static str,
    pub area: Multi,
    /// gravierte Flächen und Ritzlinien (auf der Oberseite)
    pub marks: Multi,
    pub lines: Vec<ScoreLine>,
    /// Taschen für die Fräse
    pub pocket: Multi,
    pub tint: Option<[u8; 3]>,
    /// je Stück eine Lage
    pub at: Vec<Place>,
}
impl Piece {
    pub fn new(name: &'static str, area: Multi, at: Vec<Place>) -> Piece {
        Piece { name, area, at, ..Default::default() }
    }
}

/// Zapfen auf einer Kante der Länge `len`: Anfang und Ende je Zapfen. Etwa alle `pitch` mm einer, jeder ein Drittel seines Feldes
/// lang, aber nie kürzer als zweimal die Dicke `t` (kurze Kante: einer in der Mitte)
pub fn tabs(len: f64, pitch: f64, t: f64) -> Vec<XY> {
    let n = (len / pitch).round().max(1.0);
    let field = len / n;
    let w = (field / 3.0).max(2.0 * t).min(field * 0.6);
    (0..n as usize).map(|i| (i as f64 + 0.5) * field).map(|m| [m - w / 2.0, m + w / 2.0]).collect()
}
/// Zapfen an der Kante von `a` nach `b`, rechts davon `t` weit hinaus (Umriss gegen den Uhrzeiger: rechts ist außen)
pub fn tenons(a: XY, b: XY, at: &[XY], t: f64) -> Vec<Multi> {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    let (u, n) = ([(b[0] - a[0]) / l, (b[1] - a[1]) / l], [(b[1] - a[1]) / l, -(b[0] - a[0]) / l]);
    let p = |s: f64, d: f64| [a[0] + u[0] * s + n[0] * d, a[1] + u[1] * s + n[1] * d];
    at.iter().map(|q| area_of(vec![p(q[0], -0.5), p(q[0], t), p(q[1], t), p(q[1], -0.5)])).collect()
}
/// Schlitze dazu in einem anderen Teil: die Kante läuft dort von `a` in Richtung x (`along_y`: in Richtung y), der Schlitz ist um die
/// Mitte der Dicke `t` breit; `play` ist das ganze Spiel, `tool` macht Platz für den runden Fräser
pub fn mortises(a: XY, along_y: bool, at: &[XY], t: f64, play: f64, tool: f64) -> Vec<Multi> {
    let (h, p) = ((t + play) / 2.0, play / 2.0);
    at.iter()
        .map(|q| {
            let r = if along_y { [a[0] - h, a[1] + q[0] - p, a[0] + h, a[1] + q[1] + p] } else { [a[0] + q[0] - p, a[1] - h, a[0] + q[1] + p, a[1] + h] };
            area_of(slot(r[0], r[1], r[2], r[3], tool, [true; 4]))
        })
        .collect()
}
/// Platte mit Zapfen; mit Fräser bekommen die Ecken neben den Zapfen Platz, damit die Kante ganz anliegt
pub fn with_tenons(body: Multi, t: &[Multi], tool: f64) -> Result<Multi, String> {
    let m = union(body, t)?;
    if tool <= 0.0 { Ok(m) } else { crate::joints::add_bones(m, tool / 2.0, "dogbone").map(|r| r.0) }
}
/// Fläche verbinden und Löcher abziehen in einem
pub fn plate(body: Multi, holes: &[Multi]) -> Result<Multi, String> {
    cut(body, holes)
}

/// Geschlossene Kiste w × d × h (außen) mit Fingern, vordere untere linke Ecke bei (0, 0, 0). Reihenfolge: vorn, rechts, hinten,
/// links, oben, unten; jede Platte liegt mit der Oberseite nach außen und ist von außen lesbar (Größe und Lage je Platte).
/// Vorder- und Rückseite haben die Ecken und den ersten Finger, links und rechts greifen vor Deckel und Boden
pub fn closed_box(w: f64, d: f64, h: f64, t: f64, finger: f64, play: f64, tool: f64) -> Result<Vec<(Multi, XY, Place)>, String> {
    use crate::flatkit::rect;
    // Felder einer Kante zwischen den Ecken: ungerade viele; `mine` = die geraden Felder gehören dieser Platte
    let teeth = |len: f64| -> Vec<XY> {
        let l = (len - 2.0 * t).max(0.1);
        let n = ((((l / finger).round() as usize).max(1)) | 1) as f64;
        (0..n as usize).map(|i| [t + l * i as f64 / n, t + l * (i + 1) as f64 / n]).collect()
    };
    let p = play / 2.0;
    // Platte a × b: was am Rand nicht ihr gehört, wird abgezogen. sides = unten/oben und links/rechts hat sie die geraden Felder
    let face = |a: f64, b: f64, corners: bool, even_h: bool, even_v: bool| -> Result<Multi, String> {
        let mut off: Vec<Multi> = vec![];
        let e = 0.5;
        for (len, across, even, turned) in [(a, b, even_h, false), (b, a, even_v, true)] {
            for (i, q) in teeth(len).iter().enumerate() {
                if (i % 2 == 0) == even {
                    continue;
                }
                // Lücke neben den Ecken: ohne eigene Ecke bis zum Rand
                let n = teeth(len).len();
                let lo = if i == 0 && !corners { -e } else { q[0] - if even { p } else { 0.0 } };
                let hi = if i + 1 == n && !corners { len + e } else { q[1] + if even { p } else { 0.0 } };
                let (lo, hi) = if even || corners { (lo, hi) } else { (if i == 0 { lo } else { lo - p }, if i + 1 == n { hi } else { hi + p }) };
                for (s0, s1) in [(-e, t), (across - t, across + e)] {
                    off.push(if turned { rect(s0, lo, s1, hi) } else { rect(lo, s0, hi, s1) });
                }
            }
            if !corners && even {
                // die Ecken gehören Vorder- und Rückseite
                for (s0, s1) in [(-e, t), (across - t, across + e)] {
                    for (lo, hi) in [(-e, t), (len - t, len + e)] {
                        off.push(if turned { rect(s0, lo, s1, hi) } else { rect(lo, s0, hi, s1) });
                    }
                }
            }
        }
        if !corners {
            for (x0, x1) in [(-e, t), (a - t, a + e)] {
                for (y0, y1) in [(-e, t), (b - t, b + e)] {
                    off.push(rect(x0, y0, x1, y1));
                }
            }
        }
        with_tenons(cut(rect(0.0, 0.0, a, b), &off)?, &[], tool)
    };
    let (fb, lr, tb) = (face(w, h, true, true, true)?, face(d, h, false, true, false)?, face(w, d, false, false, false)?);
    let p = |o: V3, u: V3, v: V3| Place { o, u, v };
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    Ok(vec![
        (fb.clone(), [w, h], p([0.0, t, 0.0], x, z)),
        (lr.clone(), [d, h], p([w - t, 0.0, 0.0], y, z)),
        (fb, [w, h], p([w, d - t, 0.0], [-1.0, 0.0, 0.0], z)),
        (lr, [d, h], p([t, d, 0.0], [0.0, -1.0, 0.0], z)),
        (tb.clone(), [w, d], p([0.0, 0.0, h - t], x, y)),
        (tb, [w, d], p([0.0, d, t], x, [0.0, -1.0, 0.0])),
    ])
}

#[cfg(test)]
pub fn inside(m: &Multi, x: f64, y: f64) -> bool {
    m.iter().flatten().flat_map(|r| r.windows(2)).filter(|w| (w[0][1] > y) != (w[1][1] > y) && x < (w[1][0] - w[0][0]) * (y - w[0][1]) / (w[1][1] - w[0][1]) + w[0][0]).count() % 2 == 1
}
#[cfg(test)]
/// liegt (x, y) im Material und weiter als `d` vom Rand weg?
fn deep(m: &Multi, x: f64, y: f64, d: f64) -> bool {
    inside(m, x, y)
        && m.iter().flatten().flat_map(|r| r.windows(2)).all(|w| {
            let e = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let k = (((x - w[0][0]) * e[0] + (y - w[0][1]) * e[1]) / (e[0] * e[0] + e[1] * e[1]).max(1e-12)).clamp(0.0, 1.0);
            (w[0][0] + e[0] * k - x).hypot(w[0][1] + e[1] * k - y) > d
        })
}
#[cfg(test)]
/// Zwei Teile, die sich durchdringen (mehr als `eps`), mit der Stelle. Abgetastet: Raster und die Umrisse, je in drei Tiefen
pub fn clash(list: &[Piece], t: f64, eps: f64) -> Option<(String, String, V3)> {
    let all: Vec<(&Piece, &Place)> = list.iter().flat_map(|p| p.at.iter().map(move |a| (p, a))).collect();
    let samples: Vec<Vec<XY>> = list
        .iter()
        .map(|p| {
            let b = crate::flatkit::span(&p.area);
            let n = 40.0;
            let step = ((b[2] - b[0]).max(b[3] - b[1]) / n).max(0.7);
            let mut q: Vec<XY> = vec![];
            let (nx, ny) = (((b[2] - b[0]) / step).ceil() as usize, ((b[3] - b[1]) / step).ceil() as usize);
            for i in 0..=nx {
                for j in 0..=ny {
                    q.push([b[0] + (i as f64 + 0.37) * step, b[1] + (j as f64 + 0.41) * step]);
                }
            }
            // knapp innen neben jeder Kante: dort stoßen die Teile aneinander
            for w in p.area.iter().flatten().flat_map(|r| r.windows(2)) {
                let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
                let l = dx.hypot(dy);
                let k = (l / 4.0).ceil().clamp(1.0, 60.0) as usize;
                for i in 0..k {
                    let s = (i as f64 + 0.5) / k as f64;
                    for side in [1.0, -1.0] {
                        q.push([w[0][0] + dx * s - dy / l.max(1e-9) * side * eps * 2.0, w[0][1] + dy * s + dx / l.max(1e-9) * side * eps * 2.0]);
                    }
                }
            }
            q.retain(|q| inside(&p.area, q[0], q[1]));
            q
        })
        .collect();
    let of: Vec<usize> = list.iter().enumerate().flat_map(|(i, p)| p.at.iter().map(move |_| i)).collect();
    // Hüllquader: was sich nicht einmal damit berührt, kann nicht ineinanderstecken
    let boxes: Vec<[V3; 2]> = all
        .iter()
        .map(|(p, at)| {
            let b = crate::flatkit::span(&p.area);
            let mut q = [[f64::MAX; 3], [f64::MIN; 3]];
            for k in 0..8 {
                let c = at.at(b[(k & 1) * 2], b[(k >> 1 & 1) * 2 + 1], if k & 4 == 0 { 0.0 } else { t });
                for i in 0..3 {
                    q[0][i] = q[0][i].min(c[i]);
                    q[1][i] = q[1][i].max(c[i]);
                }
            }
            q
        })
        .collect();
    for (i, (a, pa)) in all.iter().enumerate() {
        for (j, (b, pb)) in all.iter().enumerate() {
            if i == j || (0..3).any(|k| boxes[i][1][k] <= boxes[j][0][k] || boxes[j][1][k] <= boxes[i][0][k]) {
                continue;
            }
            for q in &samples[of[i]] {
                for s in [eps * 2.0, t / 2.0, t - eps * 2.0] {
                    let w = pa.at(q[0], q[1], s);
                    let l = pb.back(w);
                    if l[2] > eps && l[2] < t - eps && deep(&b.area, l[0], l[1], eps) {
                        return Some((a.name.into(), b.name.into(), w));
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::rect;

    #[test]
    fn a_tab_fits_its_slot_and_a_crossing_is_found() {
        // Wand 60 × 30 steht mit zwei Zapfen im Boden 80 × 40, Dicke 4
        let at = tabs(60.0, 30.0, 4.0);
        assert_eq!(at, vec![[10.0, 20.0], [40.0, 50.0]]);
        let wall = with_tenons(rect(0.0, 0.0, 60.0, 30.0), &tenons([0.0, 0.0], [60.0, 0.0], &at, 4.0), 0.0).unwrap();
        let base = plate(rect(-10.0, -20.0, 70.0, 20.0), &mortises([0.0, 0.0], false, &at, 4.0, 0.2, 0.0)).unwrap();
        let mut list = vec![Piece::new("wall", wall, vec![Place::front([0.0, 2.0, 0.0])]), Piece::new("base", base, vec![Place::flat([0.0, 0.0, -4.0])])];
        assert_eq!(crate::flatkit::span(&list[0].area), [0.0, -4.0, 60.0, 30.0]);
        assert_eq!(clash(&list, 4.0, 0.05), None);
        // 1 mm zur Seite: die Zapfen stecken im Holz
        list[0].at[0].o[0] += 1.0;
        assert!(clash(&list, 4.0, 0.05).is_some());
    }
    /// Kisten jeder Größe: nichts steckt ineinander, und zusammen füllen die sechs Platten die ganze Wand (Rechenprobe über das Volumen)
    #[test]
    fn closed_boxes_fit_and_have_no_gaps() {
        for (w, d, h) in [(60.0, 60.0, 60.0), (122.0, 20.0, 20.0), (40.0, 90.0, 25.0)] {
            for t in [3.0, 4.0, 6.0] {
                let list = |play: f64, tool: f64| -> Vec<Piece> { closed_box(w, d, h, t, 10.0, play, tool).unwrap().into_iter().map(|(a, _, p)| Piece::new("wall", a, vec![p])).collect() };
                let l = list(0.0, 0.0);
                assert!(l.iter().all(|p| p.area.len() == 1), "{w} {d} {h} {t}");
                assert_eq!(clash(&l, t, 0.02), None, "{w} {d} {h} {t}");
                let have = l.iter().map(|p| crate::flatkit::material(&p.area)).sum::<f64>() * t;
                let want = w * d * h - (w - 2.0 * t) * (d - 2.0 * t) * (h - 2.0 * t);
                assert!((have - want).abs() < 0.05, "{w} {d} {h} {t}: {have} {want}");
                assert_eq!(clash(&list(0.2, 0.0), t, 0.02), None);
                assert_eq!(clash(&list(0.1, 2.0), t, 0.02), None);
                // die Oberseite zeigt nach außen
                for p in &l {
                    let (c, n) = (p.at[0].at(crate::flatkit::span(&p.area)[2] / 2.0, crate::flatkit::span(&p.area)[3] / 2.0, t), p.at[0].n());
                    assert!((c[0] - w / 2.0) * n[0] + (c[1] - d / 2.0) * n[1] + (c[2] - h / 2.0) * n[2] > 0.0);
                }
            }
        }
    }
    #[test]
    fn places_go_there_and_back() {
        for p in [Place::flat([1.0, 2.0, 3.0]), Place::front([1.0, 2.0, 3.0]), Place::side([1.0, 2.0, 3.0])] {
            let w = p.at(5.0, 7.0, 2.0);
            let b = p.back(w);
            assert!((b[0] - 5.0).abs() < 1e-12 && (b[1] - 7.0).abs() < 1e-12 && (b[2] - 2.0).abs() < 1e-12);
        }
        assert_eq!(Place::front([0.0; 3]).at(1.0, 2.0, 3.0), [1.0, -3.0, 2.0]);
        assert_eq!(Place::side([0.0; 3]).at(1.0, 2.0, 3.0), [3.0, 1.0, 2.0]);
    }
}
