//! GARDEROBE UND SCHLÜSSELBRETT: Rückbrett mit Haken aus derselben Platte. Jeder Haken steckt mit zwei Zapfen im Brett. Auf Wunsch
//! oben eine Ablage auf zwei Stützen oder ein Fach für Briefe. „towel": zwei Arme mit Rundstäben für Handtücher. Wie viel die Haken tragen, hängt von Holz, Faser und Leim ab und wird nicht berechnet.
//!
//! Lage: x nach rechts, z nach oben, die Wand ist y = 0, vorn ist y < 0.
use crate::flatkit::{area_of, circle, cut, rect, round_rect, soften, span, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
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
    /// Höhe der Front des Brieffachs (0 = Ablage statt Fach)
    pub tray: f64,
    /// Handtuchhalter: Ø der Rundstäbe (0 = Haken); `hooks` = Zahl der Stäbe, `reach` = Abstand von Stab zu Stab
    pub rod: f64,
    /// Schraubenlöcher (0 = ohne)
    pub screw: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Rack {
    pub pieces: Vec<Piece>,
    /// Teil und Platz für den Namen
    pub on: usize,
    pub text: [f64; 4],
    /// Rundstäbe: linkes Ende, dazu ihre Länge
    pub rods: Vec<V3>,
    pub rod_len: f64,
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

/// Handtuchhalter: Brett und zwei Arme, die Stäbe liegen nebeneinander und werden nach vorn etwas tiefer
fn towel(o: &Opts) -> Result<Rack, String> {
    let (w, h, t) = (o.w, o.h, o.t);
    let n = o.hooks.max(1);
    let wood = (0.6 * o.rod).max(8.0).max(0.7 * t);
    let r = o.rod / 2.0;
    let e = o.screw * 1.5 + 6.0;
    // der Arm: am Brett hoch, vorn nur so hoch wie der Stab mit Holz
    let nose = o.rod + 2.0 * wood;
    let deep = o.reach * n as f64 + r + wood;
    let root = (0.55 * deep).max(1.6 * nose);
    let z = (h - root) / 2.0;
    let (xl, xr) = ((0.5 * t + 2.0 * e).max(0.06 * w), w - (0.5 * t + 2.0 * e).max(0.06 * w));
    if z < 4.0 || xr - xl < 4.0 * t || o.reach < o.rod + 2.0 * wood {
        return Err("small".into());
    }
    let mut out = Rack { arm: wood, pitch: o.reach, ..Default::default() };
    let drop = |y: f64| 0.12 * y;
    let low = (root - drop(deep) - nose) / deep;
    let ring = vec![[-2.0 * wood, -2.0 * wood * low], [deep, root - drop(deep) - nose], [deep, root - drop(deep)], [-2.0 * wood, root - drop(-2.0 * wood)]];
    let at = tabs(root, 60.0, t);
    // nur vorn rund: hinten steht der Arm mit scharfen Ecken am Brett
    let body = crate::flatkit::common(area_of(soften(&ring, wood * 0.9, 0.0)), rect(0.0, -1.0, deep + 1.0, root + 1.0))?;
    let spots: Vec<XY> = (1..=n).map(|i| o.reach * i as f64).map(|y| [y, root - drop(y) - wood - r]).collect();
    let bores: Vec<Multi> = spots.iter().map(|q| area_of(circle(*q, r))).collect();
    let arm = plate(with_tenons(body, &tenons([0.0, root], [0.0, 0.0], &at, t), o.tool)?, &bores)?;
    let mut holes: Vec<Multi> = [xl, xr].iter().flat_map(|x| mortises([*x, z], true, &at, t, o.play, o.tool)).collect();
    if o.screw > 0.0 {
        let rs = (o.screw / 2.0).max(o.tool / 2.0);
        let x = (xl - t / 2.0) / 2.0;
        let mut p = vec![[x, h / 2.0], [w - x, h / 2.0]];
        if h > 5.0 * e {
            p = vec![[x, e], [x, h - e], [w - x, e], [w - x, h - e]];
        }
        holes.extend(p.iter().map(|q| area_of(circle(*q, rs))));
    }
    let board = cut(area_of(round_rect(0.0, 0.0, w, h, o.radius.min(h / 2.2))), &holes)?;
    out.pieces = vec![
        Piece::new("rackBoard", board, vec![Place::front([0.0; 3])]),
        Piece::new("rackArm", arm, [xl, xr].iter().map(|x| Place { o: [x + t / 2.0, -t, z], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }).collect()),
    ];
    // die Stäbe stehen außen je 5 mm über
    out.rod_len = xr - xl + t + 10.0;
    out.rods = spots.iter().map(|q| [xl - t / 2.0 - 5.0, -t - q[0], z + q[1]]).collect();
    out.text = [xl + t / 2.0 + 6.0, 0.18 * h, xr - t / 2.0 - 6.0, 0.82 * h];
    Ok(out)
}

pub fn rack(o: &Opts) -> Result<Rack, String> {
    if o.rod > 0.0 {
        return towel(o);
    }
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
    if o.shelf > 0.0 && o.tray > 0.0 {
        // Brieffach: Boden, Front und zwei Wangen, die nach hinten höher werden. Alles steckt im Brett und in der Front
        let (s, x0) = (o.shelf, (2.0 * t).max(6.0));
        let (z, inner) = (above + 6.0, w - 2.0 * x0);
        let rear = (1.3 * o.tray).min(h - z - 2.0 * e - 2.0);
        out.tight = rear < o.tray || o.tray < 4.0 * t || s < 2.0 * t || inner < 40.0;
        if out.tight {
            return Err("small".into());
        }
        let along = |l: f64| tabs(l, 60.0, t);
        let (bt, st, ct, ft) = (along(inner - 2.0 * t), along(s), along(rear - t), along(o.tray - t));
        let flip = |a: &[XY], l: f64| a.iter().map(|q| [l - q[1], l - q[0]]).collect::<Vec<_>>();
        // Boden zwischen den Wangen: Zapfen nach hinten, vorn und zu beiden Seiten
        let fl = inner - 2.0 * t;
        let mut tn = tenons([fl, 0.0], [0.0, 0.0], &flip(&bt, fl), t);
        tn.extend(tenons([0.0, -s], [fl, -s], &bt, t));
        tn.extend(tenons([fl, -s], [fl, 0.0], &st, t));
        tn.extend(tenons([0.0, 0.0], [0.0, -s], &flip(&st, s), t));
        let floor = with_tenons(rect(0.0, -s, fl, 0.0), &tn, o.tool)?;
        // Wange: u nach vorn, v nach oben; der Schlitz für den Boden liegt eine halbe Platte über ihrer Unterkante
        let k = [[0.0, 0.0], [s, 0.0], [s, o.tray + t], [0.0, rear + t]];
        let mut tn = tenons([0.0, rear + t], [0.0, 0.0], &flip(&ct.iter().map(|q| [q[0] + 2.0 * t, q[1] + 2.0 * t]).collect::<Vec<_>>(), rear + t), t);
        tn.extend(tenons([s, 0.0], [s, o.tray + t], &ft.iter().map(|q| [q[0] + 2.0 * t, q[1] + 2.0 * t]).collect::<Vec<_>>(), t));
        let cheek = plate(with_tenons(area_of(k.to_vec()), &tn, o.tool)?, &mortises([0.0, 1.5 * t], false, &st, t, o.play, o.tool))?;
        let zc = z - t;
        for x in [x0 + t / 2.0, w - x0 - t / 2.0] {
            holes.extend(mortises([x, zc + 2.0 * t], true, &ct, t, o.play, o.tool));
        }
        holes.extend(mortises([x0 + t, zc + 1.5 * t], false, &bt, t, o.play, o.tool));
        let mut m: Vec<Multi> = [t / 2.0, inner - t / 2.0].iter().flat_map(|x| mortises([*x + t, 2.0 * t], true, &ft, t, o.play, o.tool)).collect();
        m.extend(mortises([2.0 * t, 1.5 * t], false, &bt, t, o.play, o.tool));
        let front_plate = plate(area_of(round_rect(0.0, 0.0, inner + 2.0 * t, o.tray + t, o.radius.min(0.8 * t).min(6.0))), &m)?;
        rest.push(Piece::new("rackCheek", cheek, [x0, w - x0 - t].iter().map(|x| Place { o: [*x + t, -t, zc], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }).collect()));
        rest.push(Piece::new("rackShelf", floor, vec![Place::flat([x0 + t, -t, zc + t])]));
        rest.push(Piece::new("rackTray", front_plate, vec![Place::front([x0 - t, -t - s, zc])]));
        out.on = 2 + rest.len() - 1;
        text_top = zc + rear;
    } else if o.shelf > 0.0 {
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
    if out.on > 0 {
        // auf der Front des Fachs, zwischen ihren Schlitzen
        let l = span(&out.pieces[out.on].area);
        out.text = [2.6 * t + 3.0, 2.2 * t + 2.0, l[2] - 2.6 * t - 3.0, l[3] - 3.0];
    }
    out.tight |= h - low - 4.0 < o.hook_h;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::{clash, inside};

    fn coat() -> Opts {
        Opts { w: 600.0, h: 180.0, t: 18.0, play: 0.2, radius: 12.0, hooks: 5, reach: 70.0, hook_h: 90.0, shelf: 0.0, tray: 0.0, rod: 0.0, screw: 5.0, tool: 6.0 }
    }
    fn keys() -> Opts {
        Opts { w: 240.0, h: 95.0, t: 4.0, play: 0.15, radius: 8.0, hooks: 5, reach: 24.0, hook_h: 36.0, shelf: 0.0, tray: 0.0, rod: 0.0, screw: 4.0, tool: 0.0 }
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
    fn free(r: &Rack) -> bool {
        let b = r.text;
        b[2] > b[0] + 20.0 && b[3] > b[1] + 8.0 && (0..=30).all(|i| (0..=8).all(|k| inside(&r.pieces[r.on].area, b[0] + (b[2] - b[0]) * i as f64 / 30.0, b[1] + (b[3] - b[1]) * k as f64 / 8.0)))
    }
    #[test]
    fn a_tray_for_letters_above_the_hooks() {
        for (w, h, t, tool, shelf, tray, hooks) in [(260.0, 170.0, 4.0, 0.0, 35.0, 60.0, 5), (400.0, 260.0, 6.0, 3.0, 60.0, 90.0, 4), (180.0, 190.0, 3.0, 0.0, 25.0, 80.0, 1), (500.0, 330.0, 10.0, 6.0, 90.0, 120.0, 6)] {
            let o = Opts { w, h, t, tool, shelf, tray, hooks, hook_h: 9.0 * t, reach: 6.0 * t, ..keys() };
            let r = rack(&o).unwrap();
            assert!(!r.tight && r.on == 4 && r.pieces[4].name == "rackTray", "{w}");
            assert_eq!(clash(&r.pieces, t, 0.03), None, "{w}");
            assert_eq!(r.pieces.iter().map(|p| p.at.len()).sum::<usize>(), hooks + 5);
            for p in &r.pieces {
                assert_eq!(p.area.len(), 1, "{w} {}", p.name);
                assert!(thinnest(&p.area).map_or(99.0, |x| x.0) > 0.45 * t, "{w} {} {:?}", p.name, thinnest(&p.area));
            }
            assert!(free(&r), "{w} {:?}", r.text);
        }
        assert!(rack(&Opts { h: 110.0, shelf: 35.0, tray: 60.0, ..keys() }).is_err());
    }
    /// von Hand: zwei Stäbe im Abstand 70, vorn 12 + 12 Holz: der Arm ist 164 tief
    #[test]
    fn towel_rails_on_two_arms() {
        for (w, h, t, tool, reach, rod, n) in [(500.0, 140.0, 12.0, 0.0, 70.0, 20.0, 2), (600.0, 190.0, 18.0, 6.0, 80.0, 25.0, 3), (300.0, 90.0, 6.0, 3.0, 60.0, 12.0, 1), (450.0, 220.0, 9.0, 3.0, 65.0, 16.0, 4)] {
            let o = Opts { w, h, t, tool, reach, rod, hooks: n, ..coat() };
            let r = rack(&o).unwrap_or_else(|e| panic!("{w}: {e}"));
            assert_eq!((clash(&r.pieces, t, 0.03), r.rods.len()), (None, n), "{w}");
            for p in &r.pieces {
                assert_eq!(p.area.len(), 1, "{w} {}", p.name);
                assert!(thinnest(&p.area).map_or(99.0, |x| x.0) > 0.45 * t, "{w} {} {:?}", p.name, thinnest(&p.area));
            }
            assert!(free(&r), "{w} {:?}", r.text);
            // jeder Stab steckt in beiden Armen
            let (arm, at) = (&r.pieces[1].area, &r.pieces[1].at[0]);
            assert!(r.rods.iter().all(|q| !inside(arm, at.o[1] - q[1], q[2] - at.o[2])));
        }
        let r = rack(&Opts { h: 140.0, t: 12.0, tool: 0.0, rod: 20.0, hooks: 2, ..coat() }).unwrap();
        let b = span(&r.pieces[1].area);
        assert!((b[2] - 162.0).abs() < 0.6, "{b:?}");
        assert!(rack(&Opts { rod: 20.0, reach: 30.0, ..coat() }).is_err());
    }
    #[test]
    fn a_board_that_is_too_small_is_reported() {
        assert!(rack(&Opts { h: 70.0, ..coat() }).unwrap().tight);
        assert!(rack(&Opts { shelf: 180.0, ..coat() }).unwrap().tight);
        assert_eq!(rack(&keys()).unwrap().pitch, 48.0);
    }
}
