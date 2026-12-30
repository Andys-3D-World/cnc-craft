//! SPORT-MOTIVE: eigene, einfache Bildzeichen aus Kreisen und Strichen, Mitte (0, 0), größte Seite 1. Läufer, Rad, Schwimmer, Ball,
//! Hantel, Berg, Pokal, Medaille.
use crate::flatkit::{area_of, closed, cut, round_rect, span, tidy, union, XY};
use crate::letterstencil::wider;
use crate::polyclip::Multi;
use crate::seasonshapes::{ellipse, star_points};
use std::f64::consts::PI;

pub const SPORTS: [&str; 20] = [
    "run", "bike", "swim", "ball", "gym", "climb", "cup", "medal", "star", "racket", "bowling", "target", "knight", "pawn", "horseshoe", "car", "plane", "note", "crown", "flame",
];

/// Strich mit runden Enden, fein genug für 300 mm große Zeichen
fn stroke(a: XY, b: XY, w: f64) -> Multi {
    const N: usize = 24;
    let t = (b[1] - a[1]).atan2(b[0] - a[0]) - PI / 2.0;
    let end = |c: XY, from: f64| (0..=N).map(move |i| from + PI * i as f64 / N as f64).map(move |k| [c[0] + w / 2.0 * k.cos(), c[1] + w / 2.0 * k.sin()]);
    area_of(end(b, t).chain(end(a, t + PI)).collect())
}
fn line(p: &[XY], w: f64) -> Vec<Multi> {
    p.windows(2).map(|q| stroke(q[0], q[1], w)).collect()
}
fn dot(c: XY, r: f64) -> Multi {
    area_of(ellipse(c[0], c[1], r, r, 0.0, 96))
}
fn all(list: Vec<Multi>) -> Result<Multi, String> {
    let mut it = list.into_iter();
    let a = it.next().unwrap_or_default();
    union(a, &it.collect::<Vec<_>>())
}

pub fn sport(id: &str) -> Result<Multi, String> {
    draw(id, 0.0)
}
/// `web` > 0: zum Durchschneiden, so breit sollen Stege mindestens sein (im Maß des Zeichens)
fn draw(id: &str, web: f64) -> Result<Multi, String> {
    let through = web > 0.0;
    let m = match id {
        "run" => {
            // läuft nach rechts
            let mut p = vec![dot([0.20, 0.40], 0.095)];
            p.extend(line(&[[0.08, 0.24], [-0.04, -0.04]], 0.13));
            p.extend(line(&[[0.08, 0.23], [0.22, 0.09], [0.34, 0.17]], 0.075));
            p.extend(line(&[[0.08, 0.23], [-0.12, 0.23], [-0.21, 0.10]], 0.075));
            p.extend(line(&[[-0.03, -0.04], [0.16, -0.12], [0.11, -0.36], [0.19, -0.37]], 0.09));
            p.extend(line(&[[-0.04, -0.04], [-0.12, -0.25], [-0.35, -0.29], [-0.36, -0.21]], 0.09));
            all(p)?
        }
        "bike" => {
            let wheel = |x: f64| cut(dot([x, -0.14], 0.2), &[dot([x, -0.14], 0.145)]);
            let (a, b, seat, bar, foot) = ([-0.29, -0.14], [0.29, -0.14], [-0.10, 0.12], [0.18, 0.12], [-0.03, -0.14]);
            let mut p = vec![wheel(a[0])?, wheel(b[0])?];
            p.extend(line(&[a, seat, foot, a], 0.045));
            p.extend(line(&[seat, bar, foot], 0.045));
            p.extend(line(&[b, [0.155, 0.23], [0.25, 0.25]], 0.045));
            p.extend(line(&[seat, [-0.125, 0.19]], 0.045));
            p.push(stroke([-0.18, 0.2], [-0.07, 0.2], 0.05));
            let m = all(p)?;
            // durchgeschnitten bleiben die Räder innen frei vom Rahmen, sonst sind die Stücke zu klein
            if through { cut(m, &[dot([a[0], a[1]], 0.145), dot([b[0], b[1]], 0.145)])? } else { m }
        }
        "swim" => {
            // Kopf, Arm und Rücken über zwei Wellen
            let wave = |y: f64| -> Vec<Multi> { line(&(0..=72).map(|i| i as f64 / 72.0).map(|k| [-0.46 + 0.92 * k, y + 0.045 * (k * 6.0 * PI).sin()]).collect::<Vec<_>>(), 0.07) };
            let mut p = vec![dot([0.24, 0.13], 0.095)];
            p.extend(line(&[[-0.36, 0.0], [0.02, 0.13], [-0.06, 0.32], [0.18, 0.35]], 0.085));
            let mut p = vec![all(p)?];
            p.extend([all(wave(-0.2))?, all(wave(-0.39))?]);
            p.concat()
        }
        "ball" => {
            // Fünfeck in der Mitte, fünf angeschnittene am Rand, dazwischen Nähte
            let c = dot([0.0, 0.0], 0.5);
            let at = |r: f64, a: f64| [r * a.sin(), r * a.cos()];
            let k = |i: usize| i as f64 * 2.0 * PI / 5.0;
            let mut off = vec![area_of((0..5).rev().map(|i| at(0.17, k(i))).collect())];
            for i in 0..5 {
                let a = k(i);
                off.extend([stroke(at(0.14, a), at(0.36, a), (1.03 * web).max(0.035))]);
                let edge = |d: f64, r: f64| at(r, a + d);
                // durchgeschnitten hängen die Fünfecke am Rand an der Platte: So braucht der Ball keinen Steg
                let rim = if through { [edge(0.36, 0.53), edge(0.0, 0.56), edge(-0.36, 0.53)] } else { [edge(0.18, 0.452), edge(0.0, 0.457), edge(-0.18, 0.452)] };
                off.push(area_of([[edge(-0.36, 0.435), edge(-0.24, 0.345), edge(0.24, 0.345), edge(0.36, 0.435)].to_vec(), rim.to_vec()].concat()));
            }
            cut(c, &[all(off)?])?
        }
        "gym" => {
            let mut p = vec![stroke([-0.3, 0.0], [0.3, 0.0], 0.09)];
            for s in [-1.0, 1.0] {
                let r = |a: f64, b: f64, h: f64| area_of(round_rect((s * a).min(s * b), -h, (s * a).max(s * b), h, 0.03));
                p.extend([r(0.17, 0.28, 0.25), r(0.32, 0.41, 0.17), r(0.40, 0.5, 0.045)]);
            }
            all(p)?
        }
        "climb" => {
            // zwei Gipfel mit Schnee
            let hill = area_of(vec![[-0.5, -0.33], [0.5, -0.33], [0.27, 0.10], [0.16, -0.04], [-0.10, 0.36]]);
            let snow = area_of(vec![[-0.10, 0.36 - 0.10], [-0.22, 0.03], [-0.155, 0.08], [-0.105, 0.0], [-0.05, 0.08], [0.02, 0.03]]);
            cut(hill, &[snow])?
        }
        "cup" => {
            let bowl = area_of(vec![[-0.24, 0.42], [-0.22, 0.12], [-0.12, -0.02], [-0.04, -0.07], [-0.04, -0.2], [0.04, -0.2], [0.04, -0.07], [0.12, -0.02], [0.22, 0.12], [0.24, 0.42]].into_iter().rev().collect());
            let ear = |s: f64| line(&[[s * 0.22, 0.37], [s * 0.36, 0.37], [s * 0.36, 0.2], [s * 0.28, 0.1], [s * 0.17, 0.07]], 0.05);
            let mut p = vec![bowl, area_of(round_rect(-0.27, 0.38, 0.27, 0.45, 0.02)), area_of(round_rect(-0.13, -0.27, 0.13, -0.18, 0.02)), area_of(round_rect(-0.21, -0.45, 0.21, -0.26, 0.02))];
            p.extend(ear(1.0));
            p.extend(ear(-1.0));
            cut(all(p)?, &[area_of(star_points(0.0, 0.2, 5, 0.1, 0.045))])?
        }
        "medal" => {
            let band = |s: f64| area_of(vec![[s * 0.02, 0.0], [s * 0.15, 0.0], [s * 0.33, 0.5], [s * 0.16, 0.5]]);
            let disc = cut(dot([0.0, -0.2], 0.29), &[area_of(star_points(0.0, -0.2, 5, 0.17, 0.075))])?;
            // Spalt zwischen Band und Scheibe
            let ribbon = cut(all(vec![band(1.0), band(-1.0)])?, &[dot([0.0, -0.2], 0.33)])?;
            [disc, ribbon].concat()
        }
        id if crate::symbols::known(id) => crate::symbols::area(id),
        _ => area_of(star_points(0.0, 0.0, 5, 0.5, 0.22)),
    };
    // Mitte auf (0, 0), größte Seite genau 1
    let b = span(&m);
    let k = (b[2] - b[0]).max(b[3] - b[1]).max(1e-9);
    Ok(m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [(q[0] - (b[0] + b[2]) / 2.0) / k, (q[1] - (b[1] + b[3]) / 2.0) / k]).collect()).collect()).collect())
}

/// Zeichen `size` mm groß zum Durchschneiden. Innenteile, die schmaler sind als vier Stege, fallen weg: Dort sähe man fast nur
/// Stege. Spalte, in denen weniger als `bridge` Material stünde, gehen zu
pub fn cut_sign(id: &str, size: f64, bridge: f64) -> Result<Multi, String> {
    let m: Multi = draw(id, bridge / size.max(1.0))?.iter().map(|p| p.iter().map(|r| closed(tidy(r.iter().map(|q| [q[0] * size, q[1] * size]).collect()))).collect()).collect();
    let plain = |m: Multi| -> Multi { m.into_iter().map(|p| p.into_iter().enumerate().filter(|(i, r)| *i == 0 || crate::motifs::widest(r).1 >= 2.0 * bridge).map(|(_, r)| r).collect()).collect() };
    let m = plain(m);
    let d = bridge / 2.0 + 0.03;
    let wide = wider(&wider(&m, d)?, -d)?;
    // zusammen mit der Zeichnung selbst, dann fehlt nie etwas; wo zwei Teile zusammenwachsen, können neue kleine Innenteile entstehen
    Ok(plain(union(m, &[wide])?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{material, rect, thinnest};

    /// aus einer Platte geschnitten bleibt überall so viel stehen, wie die Stege breit sind
    #[test]
    fn a_cut_sign_leaves_enough_material() {
        for id in SPORTS {
            for (size, bridge) in [(50.0, 2.0), (55.0, 4.0), (90.0, 3.0)] {
                let board = cut(rect(-60.0, -60.0, 60.0, 60.0), &[cut_sign(id, size, bridge).unwrap()]).unwrap();
                let sign = cut_sign(id, size, bridge).unwrap();
                let (b, whole) = (span(&sign), material(&sign));
                // größte Seite bleibt, und beim Schließen der Spalte ging nichts verloren
                assert!((b[2] - b[0]).max(b[3] - b[1]) > 0.97 * size && whole > 0.1 * size * size, "{id} {size}: {b:?} {whole}");
                let (board, _, loose) = crate::letterstencil::hold(board, bridge, true, size).unwrap();
                let th = thinnest(&board).map_or(99.0, |t| t.0);
                assert!(board.len() == 1 && loose == 0 && th > bridge - 0.05, "{id} {size} {bridge}: {loose} {th}");
            }
        }
    }

    /// auch 30 mm groß bleibt jede Linie über 1 mm breit, und jedes Zeichen füllt sein Feld
    #[test]
    fn every_sign_is_clear() {
        for id in SPORTS {
            let m = sport(id).unwrap();
            let b = span(&m);
            assert!(((b[2] - b[0]).max(b[3] - b[1]) - 1.0).abs() < 1e-9 && (b[2] - b[0]).min(b[3] - b[1]) > 0.45, "{id}: {b:?}");
            let big: Multi = m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] * 30.0, q[1] * 30.0]).collect()).collect()).collect();
            let th = thinnest(&big).unwrap_or((9.0, [0.0; 2]));
            assert!(th.0 > 0.9, "{id}: {th:?}");
        }
    }
}
