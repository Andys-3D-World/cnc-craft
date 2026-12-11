//! STARTHÖHE – eine Bearbeitung fängt nicht oben am Material an, sondern tiefer: am Boden einer Tasche oder bei einer
//! eigenen Tiefe (Angabe `millStart` an der Form: "pocket" oder eine Zahl in mm unter der Oberseite; ohne Angabe oben).
//!
//! Drei Aufgaben:
//!  1. `resolve`: wie tief fängt jede Form an, und was muss vorher gefräst sein (Stufe)?
//!  2. `by_stage`: Reihenfolge – erst die Taschen, dann was auf ihrem Boden liegt, ausgeschnitten wird zuletzt
//!  3. `sink`: den fertigen G-Code einer Form tiefer setzen. Die Form selbst wird gerechnet wie immer (Z0 = wo sie anfängt).
//!
//! SICHERHEIT: Im Eilgang geht es nie unter die Oberseite des Materials, außer an eine Stelle, die der Fräser selbst schon
//! tiefer gefräst hat. Ob die Tasche wirklich da ist, weiß nur die Maschine – darum taucht der Fräser mit dem langsamen
//! Eintauch-Vorschub hinunter.
use crate::jsmath::{js_num, to_fixed};
use crate::milllead::dist_to_path;
use crate::polyoffset::{point_in_poly, polygon_area, P};

/// so hoch über der Oberseite endet der Eilgang
const ABOVE: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Start {
    #[default]
    Top,
    /// mm unter der Oberseite
    At(f64),
    /// Boden der Tasche darunter
    Pocket,
}

#[derive(Clone, Debug, Default)]
pub struct Item {
    /// Umriss oder Linie in mm
    pub pts: Vec<P>,
    pub closed: bool,
    pub pocket: bool,
    /// Frästiefe in mm (positiv), ab der Starthöhe
    pub depth: f64,
    pub start: Start,
    /// bleibt in einer Tasche als Insel stehen
    pub island: bool,
    /// weitere Bearbeitung der Form mit dieser Nummer
    pub base: Option<usize>,
    /// so weit reicht der Fräser über die Form hinaus (auf der Linie: Radius, außen: Durchmesser)
    pub reach: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Found {
    /// so tief unter der Oberseite fängt die Form an (mm)
    pub start: f64,
    /// 0 = kann zuerst gefräst werden; sonst nach allen Formen mit kleinerer Stufe
    pub stage: usize,
    /// „Boden der Tasche“, aber da ist keine (oder sie reicht nicht ganz darunter) – die Form fängt oben an
    pub missing: bool,
    /// der Fräser kommt der Taschenwand zu nahe
    pub wall: bool,
}

/// Punkte der Form, höchstens `step` auseinander
fn dense(it: &Item) -> Vec<P> {
    let n = it.pts.len();
    if n < 2 {
        return it.pts.clone();
    }
    let segs = if it.closed { n } else { n - 1 };
    let len: f64 = (0..segs).map(|i| dist(it.pts[i], it.pts[(i + 1) % n])).sum();
    let step = (len / 300.0).max(1.0);
    let mut out = Vec::new();
    for i in 0..segs {
        let (a, b) = (it.pts[i], it.pts[(i + 1) % n]);
        let k = (dist(a, b) / step).ceil().clamp(1.0, 400.0) as usize;
        out.extend((0..k).map(|j| {
            let f = j as f64 / k as f64;
            [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
        }));
    }
    if !it.closed {
        out.push(it.pts[n - 1]);
    }
    out
}
fn dist(a: P, b: P) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}
/// liegt alles in der Form (der Rand zählt mit)?
fn inside(pts: &[P], outer: &[P]) -> bool {
    !pts.is_empty() && pts.iter().all(|p| point_in_poly(p[0], p[1], outer) || dist_to_path(*p, outer, true) < 0.01)
}

pub fn resolve(items: &[Item]) -> Vec<Found> {
    if items.iter().all(|i| i.start == Start::Top) {
        return vec![Found::default(); items.len()];
    }
    let fine: Vec<Vec<P>> = items.iter().map(dense).collect();
    let area: Vec<f64> = items.iter().map(|i| if i.closed { polygon_area(&i.pts).abs() } else { 0.0 }).collect();
    // Taschen, deren Boden ganz unter der Form liegt
    let floors = |i: usize| -> Vec<usize> {
        (0..items.len())
            .filter(|&j| {
                let t = &items[j];
                j != i && t.pocket && t.closed && t.pts.len() > 2 && t.depth > 0.0 && items[i].base != Some(j) && area[j] > area[i] + 1e-6 && inside(&fine[i], &t.pts)
            })
            .filter(|&j| {
                // steht dazwischen etwas als Insel, ist da kein Boden
                !(0..items.len()).any(|k| {
                    k != i && k != j && items[k].island && items[k].closed && area[k] < area[j] && items[i].base != Some(k) && inside(&fine[k], &items[j].pts) && inside(&fine[i], &items[k].pts)
                })
            })
            .collect()
    };
    // große Formen zuerst: was darunter liegt, ist dann schon ausgerechnet
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| area[b].total_cmp(&area[a]).then(a.cmp(&b)));
    let mut out = vec![Found::default(); items.len()];
    for i in order {
        if items[i].start == Start::Top {
            continue;
        }
        let under = floors(i);
        let stage = under.iter().map(|&j| out[j].stage + 1).max();
        match items[i].start {
            Start::At(d) if d > 0.0 && d.is_finite() => out[i] = Found { start: d, stage: stage.unwrap_or(1), ..Default::default() },
            Start::Pocket => {
                let deep = under.iter().copied().max_by(|&a, &b| (out[a].start + items[a].depth).total_cmp(&(out[b].start + items[b].depth)));
                out[i] = match deep {
                    Some(j) => Found {
                        start: out[j].start + items[j].depth,
                        stage: stage.unwrap_or(1),
                        missing: false,
                        wall: items[i].reach > 0.0 && fine[i].iter().any(|p| dist_to_path(*p, &items[j].pts, true) < items[i].reach - 0.01),
                    },
                    None => Found { missing: true, ..Default::default() },
                };
            }
            _ => {}
        }
    }
    out
}

/// Formen nach Stufen aufteilen (Nummern in `modes`). Ohne Starthöhen eine Stufe mit allem – dann bleibt alles wie immer.
/// Ausgeschnitten (außen) wird ganz am Ende, sonst läge das Teil schon lose, wenn auf seinem Taschenboden graviert wird.
pub fn by_stage(found: &[Found], outside: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
    let top = found.iter().map(|f| f.stage).max().unwrap_or(0);
    let all = 0..found.len();
    if top == 0 {
        return vec![all.collect()];
    }
    let mut out: Vec<Vec<usize>> = (0..=top).map(|s| all.clone().filter(|&i| !outside(i) && found[i].stage == s).collect()).collect();
    out.push(all.filter(|&i| outside(i)).collect());
    out.retain(|l: &Vec<usize>| !l.is_empty());
    out
}

/// G-Code einer Form um `down` mm tiefer setzen. `plunge` = Eintauch-Vorschub, `feed` = Vorschub, der gerade gilt,
/// `safe` = sichere Höhe (die bleibt, wo sie ist)
pub fn sink(gcode: &str, down: f64, plunge: f64, mut feed: f64, safe: f64) -> String {
    if !(down > 0.0) {
        return gcode.to_string();
    }
    let mut out = String::with_capacity(gcode.len() + gcode.len() / 8);
    let (mut x, mut y) = (String::new(), String::new());
    // Höhe jetzt (None = noch unbekannt, dann zählt sie als oben); tiefste Stelle, an der der Fräser hier schon war
    let mut z = safe;
    let mut been: std::collections::HashMap<(String, String), f64> = std::collections::HashMap::new();
    for line in gcode.split_inclusive('\n') {
        let end = if line.ends_with('\n') { "\n" } else { "" };
        let body = line.strip_suffix('\n').unwrap_or(line);
        let cut = body.find(['(', ';']).unwrap_or(body.len());
        let (code, note) = body.split_at(cut);
        let words: Vec<&str> = code.split_whitespace().collect();
        let rapid = matches!(words.first(), Some(&"G0"));
        let moves = rapid || matches!(words.first(), Some(&("G1" | "G2" | "G3")));
        let val = |l: char| words.iter().find_map(|w| w.strip_prefix(l)).and_then(|v| v.parse::<f64>().ok());
        let new_z = val('Z').map(|v| if v >= safe - 1e-9 { v } else { v - down });
        let (nx, ny) = (words.iter().find(|w| w.starts_with('X')), words.iter().find(|w| w.starts_with('Y')));
        if !rapid {
            if let Some(f) = val('F') {
                feed = f;
            }
        }
        if !moves {
            out.push_str(line);
            continue;
        }
        // Eilgang zur Seite unter der Oberseite gibt es nicht: erst ganz nach oben
        if rapid && (nx.is_some() || ny.is_some()) {
            if let Some(a) = nx {
                x = a.to_string();
            }
            if let Some(a) = ny {
                y = a.to_string();
            }
            if z < 0.0 {
                out.push_str(&format!("G0 Z{}\n", to_fixed(safe, 2)));
                let back = z;
                out.push_str(line);
                let (f, p) = (js_num(feed), js_num(plunge));
                out.push_str(&format!("G0 Z{}\nG1 Z{} F{p}\nG1 F{f}\n", to_fixed(ABOVE, 2), to_fixed(back, 3)));
                continue;
            }
        }
        match new_z {
            Some(t) if rapid => {
                let known = been.get(&(x.clone(), y.clone())).is_some_and(|d| t >= *d - 1e-9);
                if t >= ABOVE - 1e-9 || t >= z || known {
                    push_with_z(&mut out, &words, t, note, end);
                } else {
                    if z > ABOVE {
                        out.push_str(&format!("G0 Z{}\n", to_fixed(ABOVE, 2)));
                    }
                    out.push_str(&format!("G1 Z{} F{}{}{note}{end}", to_fixed(t, 3), js_num(plunge), if note.is_empty() { "" } else { " " }));
                    out.push_str(&format!("G1 F{}\n", js_num(feed)));
                }
                z = t;
            }
            Some(t) => {
                push_with_z(&mut out, &words, t, note, end);
                z = t;
            }
            None => out.push_str(line),
        }
        if let Some(a) = nx {
            x = a.to_string();
        }
        if let Some(a) = ny {
            y = a.to_string();
        }
        if z < 0.0 {
            let e = been.entry((x.clone(), y.clone())).or_insert(z);
            *e = e.min(z);
        }
    }
    out
}
fn push_with_z(out: &mut String, words: &[&str], z: f64, note: &str, end: &str) {
    for (i, w) in words.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        match w.strip_prefix('Z') {
            Some(v) => {
                let digits = v.split('.').nth(1).map_or(0, str::len).clamp(2, 4);
                out.push('Z');
                out.push_str(&to_fixed(z, digits));
            }
            None => out.push_str(w),
        }
    }
    if !note.is_empty() {
        out.push(' ');
        out.push_str(note);
    }
    out.push_str(end);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sq(x: f64, y: f64, a: f64) -> Vec<P> {
        vec![[x, y], [x + a, y], [x + a, y + a], [x, y + a]]
    }
    fn pocket(x: f64, y: f64, a: f64, depth: f64) -> Item {
        Item { pts: sq(x, y, a), closed: true, pocket: true, depth, island: true, ..Default::default() }
    }

    #[test]
    fn floors_of_pockets() {
        let mut letter = Item { pts: sq(30.0, 30.0, 10.0), closed: true, depth: 1.0, start: Start::Pocket, ..Default::default() };
        // in der Tasche 50×50, 3 mm tief
        let r = resolve(&[pocket(10.0, 10.0, 50.0, 3.0), letter.clone()]);
        assert_eq!(r[1], Found { start: 3.0, stage: 1, missing: false, wall: false });
        assert_eq!(r[0], Found::default());
        // ragt heraus: fängt oben an
        letter.pts = sq(55.0, 30.0, 10.0);
        assert!(resolve(&[pocket(10.0, 10.0, 50.0, 3.0), letter.clone()])[1].missing);
        // Tasche in der Tasche: die innere fängt auf dem Boden der äußeren an
        letter.pts = sq(30.0, 30.0, 10.0);
        let mut inner = pocket(20.0, 20.0, 30.0, 2.0);
        inner.start = Start::Pocket;
        inner.island = false;
        let r = resolve(&[letter.clone(), inner.clone(), pocket(10.0, 10.0, 50.0, 3.0)]);
        assert_eq!((r[1].start, r[1].stage, r[0].start, r[0].stage), (3.0, 1, 5.0, 2));
        // die innere ohne Starthöhe ist für die äußere eine Insel: ihr eigener Boden zählt (2 mm)
        inner.start = Start::Top;
        inner.island = true;
        let r = resolve(&[letter.clone(), inner, pocket(10.0, 10.0, 50.0, 3.0)]);
        assert_eq!((r[0].start, r[0].stage), (2.0, 1));
        // eine Insel ohne Tasche darunter: kein Boden
        let island = Item { pts: sq(25.0, 25.0, 20.0), closed: true, island: true, ..Default::default() };
        assert!(resolve(&[letter.clone(), island, pocket(10.0, 10.0, 50.0, 3.0)])[0].missing);
        // eigene Tiefe geht immer, und kommt nach der Tasche
        letter.start = Start::At(4.0);
        assert_eq!(resolve(&[letter.clone()])[0], Found { start: 4.0, stage: 1, ..Default::default() });
        // zu nah an der Wand (Schnitt auf der Linie mit einem 6-mm-Fräser)
        letter.start = Start::Pocket;
        letter.reach = 3.0;
        assert!(!resolve(&[pocket(10.0, 10.0, 50.0, 3.0), letter.clone()])[1].wall);
        letter.pts = sq(11.0, 30.0, 10.0);
        assert!(resolve(&[pocket(10.0, 10.0, 50.0, 3.0), letter])[1].wall);
    }

    #[test]
    fn stages_and_cutting_out_last() {
        let f = |stage| Found { stage, ..Default::default() };
        assert_eq!(by_stage(&[f(0), f(0)], |_| false), vec![vec![0, 1]]);
        // 0 außen, 1 Tasche, 2 Gravur im Taschenboden
        assert_eq!(by_stage(&[f(0), f(0), f(1)], |i| i == 0), vec![vec![1], vec![2], vec![0]]);
    }

    #[test]
    fn sinking_never_dives_fast() {
        let g = "\n(--- shape ---)\nG0 Z5.00\nG0 X1.000 Y2.000\nG0 Z1.00\nG1 Z-1.000 F300\nG0 Z1.00 (peck)\nG0 Z-0.700\nG1 Z-2.000 F300\nG0 Z5.00\nG0 X9.000 Y2.000\nG1 Z-1.500 F672\nG1 F840\nG2 X9.500 Y2.500 Z-1.600 I0 J1\nG1 X1.000 Y1.000\nG0 Z5.00\n";
        let s = sink(g, 3.0, 200.0, 840.0, 5.0);
        assert_eq!(s, "\n(--- shape ---)\nG0 Z5.00\nG0 X1.000 Y2.000\nG0 Z0.50\nG1 Z-2.000 F200\nG1 F840\nG1 Z-4.000 F300\nG0 Z-2.00 (peck)\nG0 Z-3.700\nG1 Z-5.000 F300\nG0 Z5.00\nG0 X9.000 Y2.000\nG1 Z-4.500 F672\nG1 F840\nG2 X9.500 Y2.500 Z-4.600 I0 J1\nG1 X1.000 Y1.000\nG0 Z5.00\n");
        // ohne Starthöhe bleibt jede Zeile, wie sie ist
        assert_eq!(sink(g, 0.0, 200.0, 840.0, 5.0), g);
    }
}
