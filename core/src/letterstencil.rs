//! SCHRIFTSCHABLONE: Platte, aus der die Buchstaben herausfallen, zum Sprühen, Malen oder Spachteln. Was mitten im Buchstaben
//! stehen bleiben muss (O, A, 8), hängt an Stegen: senkrecht vom breitesten Stück seiner Kante zum nächsten Material.
//! Auf Wunsch eine Platte je Zeichen, alle gleich hoch und mit Kerben zum Aneinanderlegen.
use crate::flatkit::{area_of, circle, cut, moved, round_rect, span, thinnest, tidy, union, XY};
use crate::onesign::link;
use crate::polyclip::Multi;
use crate::polyoffset::{offset_polygon, simplify_polygon};

pub const HOLES: [&str; 3] = ["0", "2", "4"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Rand um die Schrift, Ecken-Radius
    pub margin: f64,
    pub radius: f64,
    /// Breite der Stege; `both` = oben und unten statt nur an einer Seite
    pub link: f64,
    pub both: bool,
    /// Löcher zum Festmachen
    pub holes: String,
    pub hole: f64,
    /// Kerben am Rand: Mitte der Platte und Schriftlinie
    pub marks: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Stencil {
    pub area: Multi,
    pub links: usize,
    /// Stücke, die trotz der Stege herausfallen
    pub loose: usize,
    /// dünnste Stelle der Platte
    pub thin: Option<(f64, XY)>,
}

/// `text` = Flächen der Schrift in mm; `line` = Schriftlinie und Höhe des Feldes (unten, oben), sonst nach der Schrift
pub fn stencil(o: &Opts, text: &Multi, field: Option<[f64; 2]>) -> Result<Stencil, String> {
    let b = if text.is_empty() { [0.0, 0.0, 60.0, 30.0] } else { span(text) };
    let (y0, y1) = field.map_or((b[1], b[3]), |f| (f[0].min(b[1]), f[1].max(b[3])));
    let m = o.margin;
    let (l, d, r, u) = (b[0] - m, y0 - m, b[2] + m, y1 + m);
    let body = area_of(round_rect(l, d, r, u, o.radius));
    let mut area = if text.is_empty() { body } else { cut(body, std::slice::from_ref(text))? };
    let mut out = Stencil::default();
    let high = (b[3] - b[1]).max(1.0);
    (area, out.links, out.loose) = hold(area, o.link, o.both, high)?;
    // Löcher und Kerben erst zum Schluss, sie liegen im Rand
    let mut holes: Vec<Multi> = vec![];
    let c = m / 2.0;
    if o.hole > 0.0 && o.hole + 4.0 <= m {
        let at: Vec<XY> = match o.holes.as_str() {
            "2" => vec![[l + c, (d + u) / 2.0], [r - c, (d + u) / 2.0]],
            "4" => vec![[l + c, d + c], [r - c, d + c], [r - c, u - c], [l + c, u - c]],
            _ => vec![],
        };
        holes.extend(at.into_iter().map(|q| area_of(circle(q, o.hole / 2.0))));
    }
    if o.marks {
        let k = (m * 0.3).clamp(1.5, 5.0);
        let tri = |a: XY, x: XY, n: XY| area_of(vec![[a[0] - x[0] * k * 0.6 - n[0], a[1] - x[1] * k * 0.6 - n[1]], [a[0] + x[0] * k * 0.6 - n[0], a[1] + x[1] * k * 0.6 - n[1]], [a[0] + n[0] * k, a[1] + n[1] * k]]);
        let mid = (b[0] + b[2]) / 2.0;
        holes.extend([tri([mid, d], [1.0, 0.0], [0.0, 1.0]), tri([mid, u], [1.0, 0.0], [0.0, -1.0])]);
        // Schriftlinie links und rechts: da wird die nächste Zeile oder Platte angelegt
        holes.extend([tri([l, y0], [0.0, 1.0], [1.0, 0.0]), tri([r, y0], [0.0, 1.0], [-1.0, 0.0])]);
    }
    area = cut(area, &holes)?;
    out.thin = thinnest(&area);
    out.area = moved(&area, [-l, -d]);
    Ok(out)
}
/// Stege für alles, was sonst herausfällt: jedes lose Stück hängt oben (`both`: auch unten) am nächsten Material, bei einer 8 auch
/// Mittelstück an Mittelstück. `high` = Höhe der Schrift, weiter wird nicht gesucht. Zurück: Fläche, Zahl der Stege, lose Stücke
pub fn hold(area: Multi, width: f64, both: bool, high: f64) -> Result<(Multi, usize, usize), String> {
    let big = area.iter().map(size).fold(0.0, f64::max);
    let mut stays: Vec<Multi> = vec![];
    for p in area.iter().filter(|p| size(p) < big) {
        let piece = vec![p.clone()];
        let mut own: Vec<Multi> = vec![];
        for up in [true, false] {
            if own.is_empty() || both {
                own.extend(link(&area, &piece, up, width, high));
            }
        }
        for s in own {
            // derselbe Steg von der anderen Seite zählt nicht doppelt
            let (a, mid) = (span(&s), |q: [f64; 4]| [(q[0] + q[2]) / 2.0, (q[1] + q[3]) / 2.0]);
            if !stays.iter().map(span).any(|b| (mid(a)[0] - mid(b)[0]).abs() < width && a[1] < mid(b)[1] && a[3] > mid(b)[1]) {
                stays.push(s);
            }
        }
    }
    let area = union(area, &stays)?;
    let loose = area.len().saturating_sub(1);
    Ok((area, stays.len(), loose))
}
/// Fläche um `d` größer (oder kleiner). Vorher und nachher ohne winzige Schritte, daran scheitert sonst die Rechnung mit Flächen
pub fn wider(m: &Multi, d: f64) -> Result<Multi, String> {
    let mut out: Multi = vec![];
    for p in m {
        let rings = |r: &[XY], d: f64| -> Vec<Multi> {
            let r = simplify_polygon(&tidy(r[..r.len().saturating_sub(1)].to_vec()), 0.01);
            offset_polygon(&r, d, 0.01).into_iter().map(|q| simplify_polygon(&tidy(q), 0.005)).filter(|q| q.len() > 2).map(area_of).collect()
        };
        let mut body: Multi = vec![];
        for q in rings(&p[0], d) {
            body = if body.is_empty() { q } else { union(body, &[q])? };
        }
        for h in &p[1..] {
            for q in rings(h, -d) {
                body = cut(body, &[q])?;
            }
        }
        out = if out.is_empty() { body } else if body.is_empty() { out } else { union(out, &[body])? };
    }
    Ok(out)
}
/// Ist irgendwo ein Steg schmaler als `min`? Dann ungefähr seine Breite. Dafür wird das Material rundum schmaler gemacht: An einem
/// Steg wachsen dabei zwei Öffnungen zusammen, eine Spitze (im M) wird nur kürzer und zählt nicht
pub fn web(area: &Multi, min: f64) -> Option<f64> {
    let kind = |m: &Multi| (m.len(), m.iter().map(Vec::len).sum::<usize>());
    let fine = |w: f64| wider(area, -w / 2.0).is_ok_and(|m| kind(&m) == kind(area));
    if fine(min - 0.1) {
        return None;
    }
    let (mut lo, mut hi) = (0.0, min);
    for _ in 0..6 {
        let w = (lo + hi) / 2.0;
        if fine(w) {
            lo = w;
        } else {
            hi = w;
        }
    }
    Some((lo + hi) / 2.0)
}
fn size(p: &Vec<Vec<XY>>) -> f64 {
    crate::flatkit::material(&vec![p.clone()])
}

#[cfg(test)]
pub(crate) fn defaults() -> Opts {
    Opts { margin: 20.0, radius: 4.0, link: 3.0, both: true, holes: "4".into(), hole: 4.0, marks: true }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::rect;
    use crate::flatkit::material;

    fn o(x: f64) -> Multi {
        cut(area_of(circle([x, 25.0], 25.0)), &[area_of(circle([x, 25.0], 15.0))]).unwrap()
    }
    /// eckige 8: zwei Öffnungen übereinander
    fn eight(x: f64) -> Multi {
        cut(rect(x, 0.0, x + 30.0, 50.0), &[rect(x + 8.0, 8.0, x + 22.0, 21.0), rect(x + 8.0, 29.0, x + 22.0, 42.0)]).unwrap()
    }
    #[test]
    fn nothing_falls_out() {
        let text = [o(25.0), eight(60.0)].concat();
        for (both, links) in [(true, 5), (false, 3)] {
            let s = stencil(&Opts { both, ..defaults() }, &text, None).unwrap();
            assert_eq!((s.area.len(), s.loose, s.links), (1, 0, links), "{both}");
            assert!((s.thin.unwrap().0 - 3.0).abs() < 0.02, "{:?}", s.thin);
        }
        // von Hand: Platte 130 × 90 ohne Ecken, Löcher, Kerben; Buchstaben minus Stege
        let s = stencil(&Opts { radius: 0.0, holes: "0".into(), marks: false, ..defaults() }, &o(25.0), None).unwrap();
        let q = std::f64::consts::PI;
        let want = 90.0 * 90.0 - q * (625.0 - 225.0) + 2.0 * 3.0 * 10.0;
        assert!((material(&s.area) - want).abs() < 2.0, "{} {want}", material(&s.area));
    }
    /// das Dreieck im A: Der Steg sitzt nicht auf der Spitze, sondern dort, wo es so breit ist wie er
    #[test]
    fn a_bridge_reaches_the_wide_part_of_a_pointed_piece() {
        let a = cut(area_of(vec![[0.0, 0.0], [20.0, 60.0], [30.0, 60.0], [50.0, 0.0]]), &[area_of(vec![[15.0, 20.0], [35.0, 20.0], [25.0, 50.0]])]).unwrap();
        for both in [true, false] {
            let s = stencil(&Opts { both, ..defaults() }, &a, None).unwrap();
            assert_eq!((s.area.len(), s.loose), (1, 0));
            assert!(s.thin.unwrap().0 > defaults().link - 0.2, "{both}: {:?}", s.thin);
        }
    }
    /// Öffnungen 1,5 mm auseinander sind ein Steg, die Spitze zwischen den Strichen eines steilen M ist keiner
    #[test]
    fn a_pointed_end_is_no_web() {
        let board = rect(-20.0, -20.0, 60.0, 60.0);
        let two = cut(board.clone(), &[rect(0.0, 0.0, 10.0, 30.0), rect(11.5, 0.0, 25.0, 30.0)]).unwrap();
        let w = web(&two, 4.0).unwrap();
        assert!((w - 1.5).abs() < 0.05, "{w}");
        assert_eq!(web(&two, 1.5), None);
        // Strich senkrecht, daneben einer mit 12° Neigung, oben zusammen
        let m = area_of(vec![[0.0, 0.0], [8.0, 0.0], [8.0, 36.0], [15.7, 0.0], [23.0, 0.0], [14.0, 42.0], [0.0, 42.0]]);
        let m = cut(board, &[m]).unwrap();
        assert!(crate::flatkit::thinnest(&m).unwrap().0 < 1.0);
        assert_eq!(web(&m, 4.0), None);
        // gleicher Abstand zum Rand der Platte
        let edge = cut(rect(0.0, 0.0, 50.0, 50.0), &[rect(2.0, 10.0, 20.0, 40.0)]).unwrap();
        assert!((web(&edge, 3.0).unwrap() - 2.0).abs() < 0.05);
    }
    #[test]
    fn plates_of_single_letters_line_up() {
        // Punkt unten und ein hoher Buchstabe: mit gleichem Feld gleich hoch
        let f = Some([0.0, 50.0]);
        let (a, b) = (stencil(&defaults(), &rect(0.0, 0.0, 6.0, 6.0), f).unwrap(), stencil(&defaults(), &eight(0.0), f).unwrap());
        assert_eq!((span(&a.area)[3], span(&b.area)[3]), (90.0, 90.0));
        // Unterlänge macht das Feld größer
        assert_eq!(span(&stencil(&defaults(), &rect(0.0, -12.0, 6.0, 30.0), f).unwrap().area)[3], 102.0);
        assert_eq!(stencil(&defaults(), &vec![], None).unwrap().area.len(), 1);
    }
}
