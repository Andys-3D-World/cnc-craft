//! SCHILD AUS EINEM STÜCK: Buchstaben, die mit einem Rahmen, zwei Leisten, einem Ring oder einer Fußleiste verwachsen sind,
//! damit beim Schneiden nichts herausfällt. Gemacht für Blech, geht auch in Holz.
//!
//! Buchstaben reichen ein Stück in die Leisten hinein. Was danach noch frei steht (Punkt auf dem i, kurze Buchstaben), hält
//! ein Steg: senkrecht vom breitesten Stück seiner Kante bis zum nächsten Material.
use crate::flatkit::{area_of, circle, cut, round_rect, thinnest, union, XY};
use crate::nameconnect::{bounds, scale_area};
use crate::polyoffset::{offset_polygon, polygon_area};
use crate::polyclip::Multi;

pub const STYLES: [&str; 5] = ["frame", "rails", "ring", "form", "base"];
pub const HOLES: [&str; 4] = ["0", "1", "2", "4"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub style: String,
    /// Umriss bei „form“, Name aus contours.rs
    pub form: String,
    /// lichte Höhe zwischen den Leisten (Ring: Innen-Ø, Form: größtes Maß außen)
    pub h: f64,
    pub size: f64,
    /// Breite von Rahmen, Leiste, Ring
    pub bar: f64,
    /// Platz neben der Schrift
    pub side: f64,
    pub radius: f64,
    /// Buchstaben ringsum dicker
    pub fat: f64,
    /// Breite der Stege; `both` = jeden Buchstaben oben und unten halten
    pub link: f64,
    pub both: bool,
    pub holes: String,
    pub hole: f64,
}

#[derive(Default, Debug)]
pub struct Sign {
    pub area: Multi,
    /// Teile, die trotzdem nicht festhängen
    pub loose: usize,
    pub links: usize,
    /// dünnste Stelle
    pub thin: Option<(f64, XY)>,
}

/// senkrechte Strecken des Materials bei `x` (von, bis), von unten nach oben
fn column(m: &Multi, x: f64) -> Vec<[f64; 2]> {
    let mut y: Vec<f64> = m.iter().flatten().flat_map(|r| r.windows(2)).filter(|w| (w[0][0] > x) != (w[1][0] > x)).map(|w| w[0][1] + (x - w[0][0]) / (w[1][0] - w[0][0]) * (w[1][1] - w[0][1])).collect();
    y.sort_by(f64::total_cmp);
    y.chunks_exact(2).map(|c| [c[0], c[1]]).collect()
}
/// breitestes Stück der Kante: Mitte in x; `y` liegt knapp unter der Oberkante (oder über der Unterkante)
fn widest(piece: &Multi, y: f64) -> Option<f64> {
    column(&turned(piece), y).into_iter().max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0]))).map(|c| (c[0] + c[1]) / 2.0)
}
fn turned(m: &Multi) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[1], q[0]]).collect()).collect()).collect()
}
/// so tief muss ein Steg ins Stück hinein, damit er auf ganzer Breite sitzt: Das Dreieck im A läuft oben spitz zu, dort hinge
/// alles an einer dünnen Stelle. Höchstens bis kurz vor das andere Ende
fn footing(piece: &Multi, x: f64, y: f64, end: f64, w: f64) -> f64 {
    let t = turned(piece);
    let wide = |y: f64| column(&t, y).into_iter().find(|c| c[0] <= x && x <= c[1]).map_or(0.0, |c| c[1] - c[0]);
    let mut best = (wide(y), y);
    for i in 1..=40 {
        if best.0 >= w {
            break;
        }
        let q = y + (end - y) * 0.85 * i as f64 / 40.0;
        let v = wide(q);
        if v > best.0 + 1e-6 {
            best = (v, q);
        }
    }
    best.1
}
/// Steg vom Stück nach oben oder unten bis zum nächsten Material; None = da ist keins oder es hängt schon
pub(crate) fn link(all: &Multi, piece: &Multi, up: bool, w: f64, h: f64) -> Option<Multi> {
    link_into(all, piece, up, w, h, w / 2.0)
}
/// … `deep` = so weit in das Material hinein; an einem schrägen Rand braucht es mehr
fn link_into(all: &Multi, piece: &Multi, up: bool, w: f64, h: f64, deep: f64) -> Option<Multi> {
    let b = bounds(piece);
    let y = if up { b.y1 - (h * 0.02).min((b.y1 - b.y0) / 3.0) } else { b.y0 + (h * 0.02).min((b.y1 - b.y0) / 3.0) };
    let x = widest(piece, y)? + 1.3e-4;
    let c = column(all, x);
    let i = c.iter().position(|c| c[0] <= y && y <= c[1])?;
    let next = if up { c.get(i + 1)? } else { c.get(i.checked_sub(1)?)? };
    let into = deep.min((next[1] - next[0]) * 0.6);
    let foot = footing(piece, x, y, if up { b.y0 } else { b.y1 }, w);
    let (from, to) = if up { (foot, next[0] + into) } else { (next[1] - into, foot) };
    Some(crate::flatkit::rect(x - w / 2.0, from, x + w / 2.0, to))
}

/// Buchstaben ringsum `d` dicker, mit runden Ecken und glatten Kanten (Öffnungen schrumpfen mit)
fn fatter(m: &Multi, d: f64) -> Result<Multi, String> {
    let ring = |r: &[XY], d: f64| -> Vec<Multi> {
        let r = if r.len() > 1 && r.first() == r.last() { &r[..r.len() - 1] } else { r };
        offset_polygon(r, d, 0.02).into_iter().filter(|r| r.len() > 2).map(area_of).collect()
    };
    let mut out: Vec<Multi> = vec![];
    for p in m {
        let mut outer = ring(&p[0], d);
        if outer.is_empty() {
            outer = vec![vec![vec![p[0].clone()]]];
        }
        let holes: Vec<Multi> = p[1..].iter().flat_map(|h| ring(h, -d)).collect();
        for o in outer {
            out.push(if holes.is_empty() { o } else { cut(o, &holes)? });
        }
    }
    if out.is_empty() {
        return Ok(out.concat());
    }
    let first = out.remove(0);
    union(first, &out)
}

/// `text` = Flächen der Schrift in beliebiger Größe, Y nach oben
pub fn sign(o: &Opts, text: &Multi) -> Result<Sign, String> {
    let form = if o.style == "form" { crate::contours::contour(&o.form, o.size) } else { None };
    // um die Schrift herum: Buchstaben berühren den Rand nur an wenigen Stellen
    let ring = o.style == "ring" || form.is_some();
    let grab = (o.bar * 0.55).min(o.h * 0.08);
    // Schrift auf Größe: sie steht in beide Leisten hinein, bei der Fußleiste nur unten, im Ring mit den Ecken
    let b = bounds(text);
    let (bw, bh) = (b.x1 - b.x0, b.y1 - b.y0);
    let some = !text.is_empty() && bw > 0.0 && bh > 0.0;
    // Aufhängung: so weit ragen die Ohren unter den Rand
    let ear = o.hole / 2.0 + (o.bar * 0.5).max(3.0);
    let clear = o.link * 0.7 + if o.holes == "0" { o.bar } else { o.bar.max(o.bar / 2.0 + ear) };
    let room = form.as_ref().filter(|_| some).map(|f| crate::contours::field(f, bw / bh, clear).ok_or("small")).transpose()?;
    let high = match o.style.as_str() {
        "base" => o.h + grab,
        "form" => room.map_or(o.size * 0.3, |r| r[3] - r[1]),
        "ring" => (o.size + 2.0 * grab.min(o.size * 0.03)) * bh / bw.hypot(bh).max(1e-9),
        _ => o.h + 2.0 * grab,
    };
    let fat = o.fat.min(high / 6.0).max(0.0);
    let mut letters: Multi = vec![];
    if some {
        letters = scale_area(text, (high - 2.0 * fat) / bh);
        if fat > 0.0 {
            letters = fatter(&letters, fat)?;
        }
        let b = bounds(&letters);
        let c = room.map_or([0.0; 2], |r| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]);
        let d = if ring { [c[0] - (b.x0 + b.x1) / 2.0, c[1] - (b.y0 + b.y1) / 2.0] } else { [-b.x0, -grab - b.y0] };
        letters = crate::flatkit::moved(&letters, d);
    }
    let b = bounds(&letters);
    let wide = if some { b.x1 - b.x0 } else { o.h };
    let (l, r, bar) = (-o.side, wide + o.side, o.bar);
    let bow = o.radius.min(bar / 2.0);
    let top = area_of(round_rect(l, o.h, r, o.h + bar, bow));
    let foot = area_of(round_rect(l, -bar, r, 0.0, bow));
    let frame: Vec<Multi> = match o.style.as_str() {
        "frame" => vec![cut(area_of(round_rect(l - bar, -bar, r + bar, o.h + bar, o.radius)), &[area_of(round_rect(l, 0.0, r, o.h, (o.radius - bar).max(0.0)))])?],
        "rails" => vec![foot, top],
        "form" => {
            let f = area_of(form.clone().ok_or("form")?);
            vec![cut(f.clone(), &[crate::flatkit::shifted(&f, -bar)?])?]
        }
        "ring" => vec![cut(area_of(circle([0.0; 2], o.size / 2.0 + bar)), &[area_of(circle([0.0; 2], o.size / 2.0))])?],
        _ => vec![foot],
    };
    // Ohren an den Enden der Leisten, im Ring auf dem Ring
    let (xl, xr) = if o.style == "frame" { (l - bar / 2.0, r + bar / 2.0) } else { (l + ear.min(o.side) * 0.5, r - ear.min(o.side) * 0.5) };
    let (yt, yb) = (o.h + bar / 2.0, -bar / 2.0);
    let at = |deg: f64| { let (s, c) = deg.to_radians().sin_cos(); [(o.size + bar) / 2.0 * c, (o.size + bar) / 2.0 * s] };
    // Form: mitten im Rand über oder unter der Stelle x
    let rim = |x: f64, up: bool| {
        let c = form.as_ref().map(|f| column(&area_of(f.clone()), x + 1.7e-4)).unwrap_or_default();
        if up { c.last().map(|c| [x, c[1] - bar / 2.0]) } else { c.first().map(|c| [x, c[0] + bar / 2.0]) }
    };
    let xf = form.as_ref().map_or(0.0, |f| f.iter().map(|q| q[0]).fold(0.0, f64::max) * 0.5);
    let spots: Vec<XY> = match (o.holes.as_str(), o.style.as_str()) {
        ("0", _) => vec![],
        ("1", "form") => rim(0.0, true).into_iter().collect(),
        ("2", "form") => [-xf, xf].into_iter().filter_map(|x| rim(x, true)).collect(),
        (_, "form") => [(-xf, true), (xf, true), (-xf, false), (xf, false)].into_iter().filter_map(|(x, up)| rim(x, up)).collect(),
        ("1", "ring") => vec![at(90.0)],
        ("2", "ring") => vec![at(135.0), at(45.0)],
        (_, "ring") => vec![at(135.0), at(45.0), at(225.0), at(315.0)],
        ("1", "base") => vec![[(l + r) / 2.0, yb]],
        (_, "base") => vec![[xl, yb], [xr, yb]],
        ("1", _) => vec![[(l + r) / 2.0, yt]],
        ("2", _) => vec![[xl, yt], [xr, yt]],
        _ => vec![[xl, yt], [xr, yt], [xl, yb], [xr, yb]],
    };
    let mut hard: Vec<Multi> = frame;
    hard.extend(spots.iter().map(|c| area_of(circle(*c, ear))));
    let first = hard.remove(0);
    let base = union(first, &hard)?;
    let mut area = if some { union(base, &letters.iter().map(|p| vec![p.clone()]).collect::<Vec<_>>())? } else { base };
    // Stege: jeder Buchstabe oben und unten, sonst nur, was noch frei steht
    let pieces: Vec<Multi> = letters.iter().map(|p| vec![p.clone()]).collect();
    let mut links = 0;
    let mut add = |area: &mut Multi, list: Vec<Multi>| -> Result<(), String> {
        links += list.len();
        *area = union(std::mem::take(area), &list)?;
        Ok(())
    };
    // im Ring berühren Buchstaben ihn oft nur an einer Ecke: dort immer
    if o.both || ring {
        let l = pieces.iter().flat_map(|p| [true, false].map(|up| link_into(&area, p, up, o.link, high, if o.style == "form" { 1.5 * o.link } else { o.link / 2.0 }))).flatten().collect();
        add(&mut area, l)?;
    }
    for _ in 0..3 {
        if area.len() < 2 {
            break;
        }
        // das Stück mit der unteren Leiste (dem Ring) ist der Halt, alles andere muss daran
        let main = area.iter().enumerate().max_by(|a, b| size(a.1).total_cmp(&size(b.1))).map_or(0, |m| m.0);
        let l: Vec<Multi> = area.iter().enumerate().filter(|(i, _)| *i != main).filter_map(|(_, p)| {
            let p = vec![p.clone()];
            let (u, d) = (link(&area, &p, true, o.link, high), link(&area, &p, false, o.link, high));
            let len = |m: &Option<Multi>| m.as_ref().map_or(f64::MAX, |m| { let b = bounds(m); b.y1 - b.y0 });
            if len(&u) < len(&d) { u } else { d }
        }).collect();
        if l.is_empty() {
            break;
        }
        add(&mut area, l)?;
    }
    // Splitter, die beim Verbinden zwischen Buchstabe und Steg entstehen, füllt das Material
    let tiny = (o.link * o.link * 1.5).min((high * 0.06).powi(2));
    for p in &mut area {
        let mut i = 0;
        p.retain(|r| { i += 1; i == 1 || polygon_area(r).abs() > tiny });
    }
    // erst danach: auch kleine Schraubenlöcher bleiben
    if !spots.is_empty() {
        area = cut(area, &spots.iter().map(|c| area_of(circle(*c, o.hole / 2.0))).collect::<Vec<_>>())?;
    }
    Ok(Sign { loose: area.len().saturating_sub(1), thin: thinnest(&area), links, area })
}
fn size(p: &[Vec<XY>]) -> f64 {
    let b = bounds(&vec![p.to_vec()]);
    (b.x1 - b.x0) * (b.y1 - b.y0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{rect, span};

    fn opts(style: &str) -> Opts {
        Opts { style: style.into(), form: "heart".into(), h: 100.0, size: 160.0, bar: 12.0, side: 15.0, radius: 6.0, fat: 0.0, link: 4.0, both: false, holes: "0".into(), hole: 6.0 }
    }
    /// „li“ aus Rechtecken: hoher Strich, kurzer Strich mit Punkt
    fn text() -> Multi {
        [rect(0.0, 0.0, 2.0, 10.0), rect(5.0, 0.0, 7.0, 6.0), rect(5.0, 7.5, 7.0, 9.0)].concat()
    }

    #[test]
    fn everything_hangs_together_in_every_style() {
        for style in STYLES {
            for both in [false, true] {
                for holes in HOLES {
                    let o = Opts { both, holes: holes.into(), ..opts(style) };
                    let s = sign(&o, &text()).unwrap();
                    assert_eq!((s.loose, s.area.len()), (0, 1), "{style} {both} {holes}");
                    let n: usize = holes.parse().unwrap();
                    let round = s.area[0].iter().skip(1).filter(|r| (crate::polyoffset::polygon_area(r).abs() - 9.0 * std::f64::consts::PI).abs() < 0.3).count();
                    assert_eq!(round, if style == "base" { n.min(2) } else { n }, "{style} {holes}");
                    assert!(s.thin.unwrap().0 >= 2.9, "{style} {both} {holes}: {:?}", s.thin);
                }
            }
        }
    }

    #[test]
    fn every_outline_holds_the_letters() {
        for form in crate::contours::ALL {
            for holes in HOLES {
                let o = Opts { form: form.into(), size: 300.0, holes: holes.into(), ..opts("form") };
                let s = sign(&o, &text()).unwrap();
                assert_eq!((s.loose, s.area.len()), (0, 1), "{form} {holes}");
                assert!(s.thin.unwrap().0 >= 2.9, "{form} {holes}: {:?}", s.thin);
                let round = s.area[0].iter().skip(1).filter(|r| (polygon_area(r).abs() - 9.0 * std::f64::consts::PI).abs() < 0.3).count();
                assert_eq!(round.to_string(), holes, "{form}");
                let b = span(&s.area);
                assert!((b[2] - b[0]).max(b[3] - b[1]) >= 300.0 - 1e-6 && (b[2] - b[0]).max(b[3] - b[1]) < 312.0, "{form} {b:?}");
            }
        }
        // ohne Schrift nur der Rand
        assert_eq!(sign(&opts("form"), &vec![]).unwrap().area[0].len(), 2);
    }

    #[test]
    fn links_only_where_they_are_needed() {
        // Leisten: l verbindet beide, das i steht unten, nur der Punkt braucht einen Steg
        let s = sign(&opts("rails"), &text()).unwrap();
        assert_eq!(s.links, 1);
        // die Höhe zwischen den Leisten stimmt, die Schrift reicht hinein
        let b = span(&s.area);
        assert!((b[3] - b[1] - 124.0).abs() < 1e-6 && (b[2] - b[0] - 30.0 - 0.7 * 113.2).abs() < 0.5, "{b:?}");
        // jeder Buchstabe oben und unten: i–Punkt, Punkt–Leiste (von beiden Seiten gezählt)
        assert_eq!(sign(&Opts { both: true, ..opts("rails") }, &text()).unwrap().links, 3);
        // Fußleiste: der Punkt hängt am i, nach oben ist nichts
        assert_eq!(sign(&opts("base"), &text()).unwrap().links, 1);
    }

    #[test]
    fn small_screw_holes_stay_open() {
        for style in STYLES {
            let s = sign(&Opts { holes: "2".into(), hole: 2.0, link: 6.0, ..opts(style) }, &text()).unwrap();
            let n = s.area[0].iter().skip(1).filter(|r| (crate::polyoffset::polygon_area(r).abs() - std::f64::consts::PI).abs() < 0.1).count();
            assert_eq!(n, 2, "{style}");
        }
    }

    #[test]
    fn thicker_letters_have_smooth_edges() {
        // Ring als „o“: außen und innen genau 1 mm mehr, keine Zacken
        let o = cut(area_of(circle([0.0; 2], 30.0)), &[area_of(circle([0.0; 2], 18.0))]).unwrap();
        let f = fatter(&o, 1.0).unwrap();
        assert_eq!((f.len(), f[0].len()), (1, 2));
        for (r, want) in f[0].iter().zip([31.0, 17.0]) {
            assert!(r.iter().all(|q| (q[0].hypot(q[1]) - want).abs() < 0.03), "{want}");
        }
        // zwei Buchstaben, die sich danach berühren, werden eins
        assert_eq!(fatter(&[rect(0.0, 0.0, 4.0, 10.0), rect(5.0, 0.0, 9.0, 10.0)].concat(), 0.8).unwrap().len(), 1);
    }

    #[test]
    fn letters_can_be_made_thicker() {
        let wall = |fat: f64| crate::flatkit::material(&sign(&Opts { fat, ..opts("frame") }, &text()).unwrap().area);
        assert!(wall(2.0) > wall(0.0) + 200.0);
        // ohne Schrift hält ein Steg die beiden Leisten zusammen
        let s = sign(&opts("rails"), &vec![]).unwrap();
        assert_eq!((s.loose, s.links, sign(&opts("frame"), &vec![]).unwrap().links), (0, 1, 0));
    }
}
