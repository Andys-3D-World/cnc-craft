//! DAUERKALENDER, zwei Bauarten:
//! * Würfel: zwei Würfel mit den Ziffern 0–5 und 0, 1, 2, 6, 7, 8 (die 6 steht auch für die 9), davor drei Leisten mit je vier
//!   Monaten, alles in einem offenen Halter. Würfel und Leisten sind geschlossene Kästchen mit Fingern.
//! * Schieber: Tafel mit Reihen für Monat, Tag und Wochentag, darunter je ein Schlitz mit einem Zeiger. Vorderplatte,
//!   Rahmen als Abstand und Rückwand; jeder Zeiger ist aus drei Teilen: vorn, Stück im Schlitz und hinten.
//!
//! Die Schrift kommt als Flächen herein (`Glyphs`), damit die Rechnung ohne Schriften-Dateien auskommt.
use crate::flatkit::{area_of, circle, cut, moved, rect, round_rect, soften, span, XY};
use crate::kit::{closed_box, mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::nameconnect::scale_area;
use crate::polyclip::Multi;

/// Fläche eines kurzen Textes in beliebiger Größe, Schriftlinie bei y = 0
pub type Glyphs<'a> = &'a dyn Fn(&str) -> Multi;

/// Ziffern der beiden Würfel, reihum vorn, rechts, hinten, links, oben, unten
pub const CUBES: [[&str; 6]; 2] = [["2", "0", "7", "1", "8", "6"], ["4", "0", "3", "1", "5", "2"]];

/// Texte gleich groß und auf einer Linie: jeder Text mittig um (0, 0), alle zusammen höchstens `w` breit und `h` hoch
pub fn same_size(g: Glyphs, labels: &[String], w: f64, h: f64) -> Vec<Multi> {
    let raw: Vec<Multi> = labels.iter().map(|l| g(l)).collect();
    let some = || raw.iter().filter(|m| !m.is_empty()).map(span);
    let (y0, y1) = some().fold((f64::MAX, f64::MIN), |a, b| (a.0.min(b[1]), a.1.max(b[3])));
    let wide = some().map(|b| b[2] - b[0]).fold(0.0, f64::max);
    if y1 <= y0 || wide <= 0.0 {
        return raw.iter().map(|_| vec![]).collect();
    }
    let k = (h / (y1 - y0)).min(w / wide);
    raw.into_iter()
        .map(|m| {
            if m.is_empty() {
                return m;
            }
            let b = span(&m);
            moved(&scale_area(&m, k), [-(b[0] + b[2]) / 2.0 * k, -(y0 + y1) / 2.0 * k])
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cubes {
    /// Kante eines Würfels
    pub size: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Built {
    pub pieces: Vec<Piece>,
    /// Kante der Monats-Leisten (Würfel) oder Abstand der Tage (Schieber)
    pub pitch: f64,
    /// Breite, Höhe, Tiefe im Ganzen
    pub size: [f64; 3],
}

pub fn cubes(o: &Cubes, g: Glyphs, months: &[String], line: &str) -> Result<Built, String> {
    let (s, t, tool) = (o.size, o.t, o.tool);
    let (gap, air) = (2.0, 1.5);
    let bar = s / 3.0;
    let long = 2.0 * s + gap;
    let (wi, di) = (long + air, s + air);
    let finger = (s / 5.0).max(2.5 * t);
    let mut out = Built { pitch: bar, ..Default::default() };
    // steht vorn mit der Dicke t: Rückseite bei y, Welt-Lage der Kiste dazu
    let put = |list: Vec<(Multi, XY, Place)>, name: &'static str, marks: Vec<Multi>, d: [f64; 3], out: &mut Built| {
        for ((area, size, at), m) in list.into_iter().zip(marks) {
            let m = moved(&m, [size[0] / 2.0, size[1] / 2.0]);
            out.pieces.push(Piece { marks: m, ..Piece::new(name, area, vec![at.plus(d)]) });
        }
    };
    let digits: Vec<String> = (0..9).map(|i| i.to_string()).collect();
    let art = same_size(g, &digits, s * 0.66, s * 0.66);
    for (i, name) in ["calCubeA", "calCubeB"].into_iter().enumerate() {
        let marks = CUBES[i].iter().map(|d| art[d.parse::<usize>().unwrap_or(0)].clone()).collect();
        put(closed_box(s, s, s, t, finger, o.play, tool)?, name, marks, [air / 2.0 + i as f64 * (s + gap), air / 2.0, bar], &mut out);
    }
    // Leisten: die vier langen Seiten tragen je einen Monat; vorn liegt die mit dem letzten Monat
    let names = same_size(g, months, long - 2.0 * t - 4.0, (bar - 2.0 * t).max(bar * 0.45) * 0.85);
    for i in 0..3 {
        let m = |k: usize| names.get(11 - (i * 4 + k)).cloned().unwrap_or_default();
        // reihum gedreht: vorn, oben, hinten (von hinten lesbar), unten; die Enden bleiben leer
        let marks = vec![m(0), vec![], m(2), vec![], m(1), m(3)];
        put(closed_box(long, bar, bar, t, finger, o.play, tool)?, "calBar", marks, [air / 2.0, air / 2.0 + i as f64 * bar, 0.0], &mut out);
    }
    // Halter: Boden, zwei Seiten, Rückwand; vorn eine flache Leiste gegen das Herausrutschen
    let e = t.max(5.0);
    let (hs, text) = (bar + s * 0.4, g(line));
    let hb = if text.is_empty() { bar + s * 0.6 } else { bar + s * 1.45 };
    let (down, back) = (tabs(di, 60.0, t), tabs(hs - t, 45.0, t));
    let r = (s * 0.12).max(tool / 2.0 + 0.2);
    let side = {
        // Seite: x nach hinten, y nach oben, vorn oben rund
        let b = soften(&[[0.0, -r * 2.0], [di + r * 2.0, -r * 2.0], [di + r * 2.0, hs], [0.0, hs]], r, 0.0);
        let b = crate::polyclip::run(crate::polyclip::Op::Intersection, &[area_of(b), rect(-1.0, 0.0, di, hs + 1.0)])?;
        let mut tn = tenons([0.0, 0.0], [di, 0.0], &down, t);
        tn.extend(tenons([di, 0.0], [di, hs], &back, t));
        with_tenons(b, &tn, tool)?
    };
    let down_back = tabs(wi, 70.0, t);
    let wall = {
        let (x0, x1) = (-t - e, wi + t + e);
        let b = area_of(soften(&[[x0, -3.0 * r], [x1, -3.0 * r], [x1, hb], [x0, hb]], r, 0.0));
        let b = crate::polyclip::run(crate::polyclip::Op::Intersection, &[b, rect(x0 - 1.0, 0.0, x1 + 1.0, hb + 1.0)])?;
        let mut h = mortises([-t / 2.0, 0.0], true, &back, t, o.play, tool);
        h.extend(mortises([wi + t / 2.0, 0.0], true, &back, t, o.play, tool));
        with_tenons(plate(b, &h)?, &tenons([0.0, 0.0], [wi, 0.0], &down_back, t), 0.0)?
    };
    let lip = t.max(4.0) + 1.0;
    let base = {
        let b = area_of(round_rect(-t - e, -lip - e, wi + t + e, di + t + e, r));
        let mut h = mortises([-t / 2.0, 0.0], true, &down, t, o.play, tool);
        h.extend(mortises([wi + t / 2.0, 0.0], true, &down, t, o.play, tool));
        h.extend(mortises([0.0, di + t / 2.0], false, &down_back, t, o.play, tool));
        plate(b, &h)?
    };
    let marks = match text.is_empty() {
        true => vec![],
        // über den Würfeln, auf der Vorderseite der Rückwand
        false => {
            let m = same_size(&|_| text.clone(), &[String::new()], wi * 0.92, s * 0.26).remove(0);
            moved(&m, [wi / 2.0, bar + s * 1.21])
        }
    };
    out.pieces.push(Piece { marks, ..Piece::new("calBack", wall, vec![Place::front([0.0, di + t, 0.0])]) });
    out.pieces.push(Piece::new("calSide", side, vec![Place::side([-t, 0.0, 0.0]), Place::side([wi, 0.0, 0.0])]));
    out.pieces.push(Piece::new("calBase", base, vec![Place::flat([0.0, 0.0, -t])]));
    out.pieces.push(Piece::new("calLip", area_of(round_rect(0.0, -lip, wi, -1.0, 0.0)), vec![Place::flat([0.0, 0.0, 0.0])]));
    out.size = [wi + 2.0 * (t + e), hb.max(bar + s) + t, di + lip + t + 2.0 * e];
    Ok(out)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slider {
    /// Breite der Tafel, Höhe der Schlitze
    pub w: f64,
    pub slot: f64,
    pub t: f64,
    /// Luft des Zeigers im Schlitz
    pub play: f64,
    pub radius: f64,
    /// Löcher zum Aufhängen (0 = ohne)
    pub hole: f64,
    pub tool: f64,
}

pub fn slider(o: &Slider, g: Glyphs, months: &[String], days: &[String], line: &str) -> Result<Built, String> {
    let (w, t) = (o.w, o.t);
    let rim = (3.0 * t).max(12.0).max(o.hole + 7.0);
    let slot = o.slot.max(o.tool);
    // so weit greifen die Zeiger vorn und hinten über den Schlitz
    let lap = (slot * 0.5).clamp(3.0, 8.0);
    let field = [rim + 4.0, w - rim - 4.0];
    let nums: Vec<String> = (1..=31).map(|i| i.to_string()).collect();
    let rows: [(&[String], usize); 3] = [(months, 11), (&nums, 23), (days, 3)];
    let mut out = Built { pitch: (field[1] - field[0]) / 31.0, ..Default::default() };
    // Reihe: Schrift, darunter der Platz für die Spitze des Zeigers und der Schlitz
    let tip = lap + 4.0;
    let (mut marks, mut cuts, mut at): (Vec<Multi>, Vec<Multi>, Vec<(XY, f64)>) = (vec![], vec![], vec![]);
    let mut y = rim + 2.0;
    // von unten nach oben: Wochentag, Tag, Monat
    for (labels, today) in rows.iter().rev() {
        let n = labels.len().max(1) as f64;
        let pitch = (field[1] - field[0]) / n;
        let high = (pitch * 0.62).clamp(4.0, slot * 1.6 + 3.0);
        let pw = (pitch * 0.8).min(slot * 1.8 + 4.0).max(6.0);
        let mid = (pw * 0.7).max(o.tool);
        let x = |i: f64| field[0] + (i + 0.5) * pitch;
        let c = y + lap + slot / 2.0;
        cuts.push(area_of(round_rect(x(0.0) - mid / 2.0 - o.play, c - slot / 2.0, x(n - 1.0) + mid / 2.0 + o.play, c + slot / 2.0, (slot / 2.0).min(mid / 2.0) * 0.9)));
        let line_y = c + slot / 2.0 + tip + high / 2.0;
        for (i, m) in same_size(g, labels, pitch * 0.82, high).into_iter().enumerate() {
            marks.push(moved(&m, [x(i as f64), line_y]));
        }
        at.push(([x(*today as f64), c], pw));
        y = line_y + high / 2.0 + 9.0;
    }
    let title = g(line);
    if !title.is_empty() {
        let h = (w * 0.07).clamp(8.0, 26.0);
        let m = same_size(&|_| title.clone(), &[String::new()], field[1] - field[0], h).remove(0);
        marks.push(moved(&m, [w / 2.0, y + h / 2.0]));
        y += h + 6.0;
    }
    let h = y - 7.0 + rim;
    let c = rim / 2.0;
    let holes: Vec<Multi> = if o.hole > 0.0 { [[c, h - c], [w - c, h - c], [c, c], [w - c, c]].iter().map(|q| area_of(circle(*q, o.hole / 2.0))).collect() } else { vec![] };
    let body = area_of(round_rect(0.0, 0.0, w, h, o.radius));
    let with = |a: &[Multi], b: &[Multi]| -> Vec<Multi> { a.iter().chain(b).cloned().collect() };
    let front = plate(body.clone(), &with(&holes, &cuts))?;
    let inner = area_of(round_rect(rim, rim, w - rim, h - rim, (o.radius - rim).max(o.tool / 2.0 + 0.2)));
    let frame = cut(body.clone(), &with(&holes, &[inner]))?;
    let back = plate(body, &holes)?;
    let stand = |y: f64| Place::front([0.0, y, 0.0]);
    out.pieces.push(Piece { marks: marks.into_iter().flatten().collect(), ..Piece::new("calFront", front, vec![stand(t)]) });
    out.pieces.push(Piece::new("calFrame", frame, vec![stand(2.0 * t)]));
    out.pieces.push(Piece::new("calRear", back, vec![stand(3.0 * t)]));
    for (q, pw) in at {
        let (a, b) = (pw / 2.0, slot / 2.0 + lap);
        // vorn ein Schild mit Spitze nach oben, im Schlitz ein rundes Stück mit Luft, hinten ein Rechteck
        let arrow = area_of(soften(&[[-a, -b], [a, -b], [a, slot / 2.0], [0.0, b + 3.0], [-a, slot / 2.0]], 0.8, 0.0));
        let hh = (slot - o.play) / 2.0;
        let mw = (pw * 0.7).max(o.tool) / 2.0;
        let mid = area_of(round_rect(-mw, -hh, mw, hh, hh.min(mw) * 0.999));
        let rear = area_of(round_rect(-a, -b, a, b, 1.0));
        for (name, m, y) in [("calPointer", arrow, 0.0), ("calPeg", mid, t), ("calRearPart", rear, 2.0 * t)] {
            // in der Ansicht dunkler als die Tafel, sonst sieht man die Zeiger kaum
            out.pieces.push(Piece { tint: Some([0x7a, 0x3b, 0x1e]), ..Piece::new(name, m, vec![Place::front([q[0], y, q[1]])]) });
        }
    }
    out.size = [w, h, 3.0 * t];
    Ok(out)
}

#[cfg(test)]
pub(crate) mod test_text {
    use super::*;
    /// Ersatz für Schrift: je Zeichen ein Rechteck mit Loch, 7 breit und 10 hoch
    pub fn blocks(s: &str) -> Multi {
        s.chars().enumerate().flat_map(|(i, _)| cut(rect(i as f64 * 9.0, 0.0, i as f64 * 9.0 + 7.0, 10.0), &[rect(i as f64 * 9.0 + 2.0, 2.0, i as f64 * 9.0 + 5.0, 8.0)]).unwrap()).collect()
    }
    pub fn names(n: usize, len: usize) -> Vec<String> {
        (0..n).map(|_| "M".repeat(len)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::test_text::{blocks, names};
    use super::*;
    use crate::kit::{clash, inside};

    fn on_plate(p: &Piece) -> bool {
        p.marks.iter().flatten().flatten().all(|q| inside(&p.area, q[0], q[1]))
    }
    #[test]
    fn every_day_of_the_year_can_be_shown() {
        for day in 1..=31 {
            let (a, b) = ((day / 10).to_string(), (day % 10).to_string());
            let has = |c: usize, d: &str| CUBES[c].contains(&if d == "9" { "6" } else { d });
            assert!((has(0, &a) && has(1, &b)) || (has(1, &a) && has(0, &b)), "{day}");
        }
    }
    #[test]
    fn cubes_stand_in_their_holder() {
        for (size, t, tool) in [(60.0, 3.0, 0.0), (50.0, 4.0, 0.0), (90.0, 6.0, 0.0), (90.0, 6.0, 3.0), (40.0, 3.0, 0.0)] {
            for line in ["", "Familie"] {
                let b = cubes(&Cubes { size, t, play: 0.1, tool }, &blocks, &names(12, 9), line).unwrap();
                let name = format!("{size} t{t} tool{tool} {line}");
                assert_eq!(b.pieces.iter().map(|p| p.at.len()).sum::<usize>(), 12 + 18 + 5, "{name}");
                assert!(b.pieces.iter().all(|p| p.area.len() == 1), "{name}");
                assert!(b.pieces.iter().all(on_plate), "{name}: engraving beside a plate");
                assert_eq!(clash(&b.pieces, t, 0.03), None, "{name}");
                // zwölf Monate, zwölf Ziffern
                assert_eq!(b.pieces.iter().filter(|p| p.name == "calBar" && !p.marks.is_empty()).count(), 12);
                assert_eq!(b.pieces.iter().filter(|p| p.name.starts_with("calCube") && !p.marks.is_empty()).count(), 12);
            }
        }
    }
    #[test]
    fn pointers_reach_every_label() {
        for (w, slot, t, tool) in [(320.0, 8.0, 3.0, 0.0), (250.0, 6.0, 3.0, 0.0), (420.0, 10.0, 6.0, 3.0)] {
            for line in ["", "Kalender"] {
                let o = Slider { w, slot, t, play: 0.4, radius: 6.0, hole: 4.0, tool };
                let b = slider(&o, &blocks, &names(12, 3), &names(7, 2), line).unwrap();
                assert_eq!(b.pieces.len(), 3 + 9);
                assert!(b.pieces.iter().all(|p| p.area.len() == 1));
                assert!(on_plate(&b.pieces[0]));
                assert_eq!(clash(&b.pieces, t, 0.03), None, "{w}");
                // an beiden Enden: jeder Zeiger ganz nach links und rechts
                for k in 0..3 {
                    let i = 3 + 3 * k;
                    for end in [0.0, 1.0] {
                        let mut p = b.pieces.clone();
                        let n = [7.0, 31.0, 12.0][k];
                        let rim = 12.0f64.max(3.0 * t).max(11.0) + 4.0;
                        let pitch = (w - 2.0 * rim) / n;
                        let x = rim + pitch / 2.0 + end * (n - 1.0) * pitch;
                        p[i..i + 3].iter_mut().for_each(|p| p.at[0].o[0] = x);
                        assert_eq!(clash(&p, t, 0.03), None, "{w} row {k} end {end}");
                    }
                }
            }
        }
    }
}
