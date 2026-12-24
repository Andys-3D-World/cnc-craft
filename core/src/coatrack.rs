//! GARDEROBE UND SCHLÜSSELBRETT: Rückbrett mit Haken aus derselben Platte. Jeder Haken steckt mit zwei Zapfen im Brett. Auf Wunsch
//! oben eine Ablage auf zwei Stützen. Wie viel die Haken tragen, hängt von Holz, Faser und Leim ab und wird nicht berechnet.
//!
//! Lage: x nach rechts, z nach oben, die Wand ist y = 0, vorn ist y < 0.
use crate::flatkit::{area_of, circle, cut, rect, round_rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub w: f64,
    pub h: f64,
    pub t: f64,
    pub play: f64,
    pub radius: f64,
    /// Haken: Anzahl, Abstand der Spitze vom Brett, Höhe
    pub hooks: usize,
    pub reach: f64,
    pub hook_h: f64,
    /// Tiefe der Ablage (0 = ohne)
    pub shelf: f64,
    /// Schraubenlöcher (0 = ohne)
    pub screw: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Rack {
    pub pieces: Vec<Piece>,
    /// Platz für den Namen auf dem Brett
    pub text: [f64; 4],
    /// Dicke des Hakens an der dünnsten Stelle, Abstand der Haken
    pub arm: f64,
    pub pitch: f64,
    /// Haken und Stützen stehen sich im Weg oder das Brett ist zu niedrig
    pub tight: bool,
}

/// Haken von der Seite: Brett links bei 0, Spitze rechts oben. `a` = Dicke des Arms
fn hook(d: f64, h: f64, a: f64, tool: f64) -> Multi {
    let ring = [[0.0, 0.0], [d * 0.62, 0.0], [d, h * 0.3], [d, h * 0.78], [d - a, h * 0.78], [d - a, a + h * 0.16], [d * 0.5, a], [a * 0.95, a * 1.15], [a * 0.75, h], [0.0, h]];
    let r = (a * 0.5).max(1.0);
    let m = area_of(soften(&ring, a * 0.33, r.max(tool / 2.0 + 0.1)));
    // die Seite am Brett bleibt gerade
    crate::flatkit::union(m, &[rect(0.0, 0.0, a * 0.4, h)]).unwrap_or_default()
}

pub fn rack(o: &Opts) -> Result<Rack, String> {
    let (w, h, t) = (o.w, o.h, o.t);
    let n = o.hooks.max(1);
    let low = (h * 0.1).max(6.0);
    let hh = o.hook_h.min(h - low - 4.0).max(10.0);
    let a = (hh * 0.3).min(o.reach * 0.36);
    let mut out = Rack { arm: a, pitch: w / n as f64, ..Default::default() };

    // --- Haken; in der Zeichnung ist vorn rechts, im Raum zeigt x nach vorn
    let at = tabs(hh, hh / 2.0, t.min(hh * 0.14));
    let shape = with_tenons(hook(o.reach, hh, a, o.tool), &tenons([0.0, hh], [0.0, 0.0], &at, t).into_iter().collect::<Vec<_>>(), o.tool)?;
    let xs: Vec<f64> = (0..n).map(|i| (i as f64 + 0.5) * out.pitch).collect();
    let mut holes: Vec<Multi> = xs.iter().flat_map(|x| mortises([*x, low], true, &at, t, o.play, o.tool)).collect();
    // zählt `tenons` von oben, liegen die Zapfen gespiegelt; `tabs` ist um die Mitte gleich, also passt es
    let front = |x: f64, z: f64| Place { o: [x + t / 2.0, -t, z], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] };
    let hook_piece = Piece::new("rackHook", shape, xs.iter().map(|x| front(*x, low)).collect());

    // --- Ablage: Zapfen hinten ins Brett, darunter zwei Stützen
    let mut rest: Vec<Piece> = vec![];
    let mut brackets: Vec<f64> = vec![];
    let above = low + hh;
    let e = (o.screw * 1.5 + 6.0).max(t * 0.8);
    let mut screw_y = h - e;
    let mut text_top = h - low.min(12.0);
    if o.shelf > 0.0 {
        let z = h - 2.6 * t;
        let s = o.shelf;
        let bh = (z - above - 0.3 * t).min(s * 0.85);
        out.tight = bh < 3.0 * t.max(6.0);
        let bh = bh.max(3.0 * t.max(6.0));
        // zwischen dem ersten und zweiten Haken, sonst am Rand
        let x0 = if n >= 3 { out.pitch } else { (w * 0.12).max(2.0 * t) };
        brackets = vec![x0, w - x0];
        let back = tabs(w, 120.0_f64.min(w / 2.0), t);
        let clear: Vec<XY> = back.iter().copied().filter(|q| brackets.iter().all(|x| q[1] < x - 1.5 * t || q[0] > x + 1.5 * t)).collect();
        holes.extend(mortises([0.0, z + t / 2.0], false, &clear, t, o.play, o.tool));
        // Stütze: Dreieck mit hohler Schräge, Zapfen ins Brett und nach oben in die Ablage
        let d = s * 0.8;
        let nose = (0.2 * bh).max(1.5 * t).min(bh * 0.5);
        let foot = (0.2 * d).max(1.5 * t).min(d * 0.5);
        let mut p = vec![[0.0, 0.0], [foot, 0.0]];
        let (cx, cy) = (d, 0.0);
        for i in 0..=16 {
            let q = std::f64::consts::PI - std::f64::consts::FRAC_PI_2 * i as f64 / 16.0;
            p.push([cx + (d - foot) * q.cos(), cy + (bh - nose) * q.sin()]);
        }
        p.extend([[d, bh], [0.0, bh]]);
        let (side, up) = (tabs(bh, 90.0, t), tabs(d, 90.0, t));
        let mut tn = tenons([0.0, bh], [0.0, 0.0], &side, t);
        tn.extend(tenons([d, bh], [0.0, bh], &up, t));
        let bracket = with_tenons(area_of(p), &tn, o.tool)?;
        holes.extend(brackets.iter().flat_map(|x| mortises([*x, z - bh], true, &side, t, o.play, o.tool)));
        rest.push(Piece::new("rackBracket", bracket, brackets.iter().map(|x| front(*x, z - bh)).collect()));
        // Ablage von oben gesehen: hinten ist y = 0
        let body = crate::polyclip::run(crate::polyclip::Op::Intersection, &[area_of(round_rect(0.0, -s, w, o.radius.min(s / 2.5) * 2.0, o.radius.min(s / 2.5))), rect(-1.0, -s - 1.0, w + 1.0, 0.0)])?;
        let body = with_tenons(body, &tenons([w, 0.0], [0.0, 0.0], &clear.iter().map(|q| [w - q[1], w - q[0]]).collect::<Vec<_>>(), t), o.tool)?;
        let cuts: Vec<Multi> = brackets.iter().flat_map(|x| mortises([*x, -d], true, &up.iter().map(|q| [d - q[1], d - q[0]]).collect::<Vec<_>>(), t, o.play, o.tool)).collect();
        rest.push(Piece::new("rackShelf", plate(body, &cuts)?, vec![Place::flat([0.0, -t, z])]));
        screw_y = z - e;
        text_top = z - 4.0;
    }
    // --- Schrauben: oben links und rechts, bei langen Brettern auch unten
    if o.screw > 0.0 {
        let r = o.screw / 2.0;
        let mut spots: Vec<XY> = vec![[e, screw_y], [w - e, screw_y]];
        if w >= 450.0 {
            spots.extend([[e, e], [w - e, e]]);
        }
        // nie in einen Schlitz und nicht hinter einen Haken oder eine Stütze
        let near = |q: &XY, x: f64| (q[0] - x).abs() < t / 2.0 + r + 3.0;
        spots.retain(|q| !xs.iter().any(|x| near(q, *x) && q[1] > low - r - 3.0 && q[1] < above + r + 3.0) && !brackets.iter().any(|x| near(q, *x) && q[1] > above - r - 3.0));
        out.tight |= spots.len() < 2;
        holes.extend(spots.iter().map(|q| area_of(circle(*q, r.max(o.tool / 2.0)))));
    }
    let board = cut(area_of(round_rect(0.0, 0.0, w, h, o.radius.min(h / 2.2))), &holes)?;
    out.pieces = vec![Piece::new("rackBoard", board, vec![Place::front([0.0; 3])]), hook_piece];
    out.pieces.extend(rest);
    let side = if brackets.is_empty() { if o.screw > 0.0 { e + o.screw / 2.0 + 6.0 } else { low } } else { brackets[0] + t / 2.0 + 6.0 };
    out.text = [side.min(w * 0.4), above + 4.0, w - side.min(w * 0.4), text_top];
    out.tight |= h - low - 4.0 < o.hook_h;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::{clash, inside};

    fn coat() -> Opts {
        Opts { w: 600.0, h: 180.0, t: 18.0, play: 0.2, radius: 12.0, hooks: 5, reach: 70.0, hook_h: 90.0, shelf: 0.0, screw: 5.0, tool: 6.0 }
    }
    fn keys() -> Opts {
        Opts { w: 240.0, h: 95.0, t: 4.0, play: 0.15, radius: 8.0, hooks: 5, reach: 24.0, hook_h: 36.0, shelf: 0.0, screw: 4.0, tool: 0.0 }
    }
    #[test]
    fn hooks_sit_in_the_board() {
        for (name, base) in [("coat", coat()), ("keys", keys())] {
            for hooks in [1, 2, 3, 6] {
                for shelf in [0.0, if name == "coat" { 180.0 } else { 60.0 }] {
                    let o = Opts { hooks, shelf, h: if shelf > 0.0 { base.h * 1.9 } else { base.h }, ..base.clone() };
                    let r = rack(&o).unwrap();
                    let name = format!("{name} {hooks} {shelf}");
                    assert!(!r.tight, "{name}");
                    for p in &r.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        assert!(thinnest(&p.area).map_or(99.0, |x| x.0) > o.t * 0.6, "{name} {} {:?}", p.name, thinnest(&p.area));
                    }
                    assert_eq!(clash(&r.pieces, o.t, 0.03), None, "{name}");
                    // im Feld für den Namen ist kein Loch
                    let b = r.text;
                    assert!(b[2] > b[0] + 20.0 && b[3] > b[1] + 10.0, "{name} {b:?}");
                    for i in 0..=20 {
                        for k in 0..=8 {
                            let q = [b[0] + (b[2] - b[0]) * i as f64 / 20.0, b[1] + (b[3] - b[1]) * k as f64 / 8.0];
                            assert!(inside(&r.pieces[0].area, q[0], q[1]), "{name} {q:?}");
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn a_board_that_is_too_small_is_reported() {
        assert!(rack(&Opts { h: 70.0, ..coat() }).unwrap().tight);
        assert!(rack(&Opts { shelf: 180.0, ..coat() }).unwrap().tight);
        assert_eq!(rack(&keys()).unwrap().pitch, 48.0);
    }
}
