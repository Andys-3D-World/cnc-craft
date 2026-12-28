//! HANDY- UND TABLET-HALTER zum Zusammenstecken: zwei Rippen tragen eine schräge Lehne, einen Sitz und eine Lippe davor. Die
//! Rippen haben Zapfen, die durch Schlitze in den drei Platten gehen und vorn bündig sind. Ein Gerät darf breiter sein als der
//! Halter: nichts steht neben ihm hoch. Kabel von unten durch ein Fenster im Sitz, Ladescheibe in einem runden Loch der Lehne.
//! `cross` ist die Ausführung zum Mitnehmen: zwei gleiche Platten, die sich kreuzen, ohne Leim.
//!
//! Rechnung in der Ebene der Lehne: p = nach vorn (weg von der Lehne), s = an der Lehne hoch, beide ab der Innenkante von
//! Sitz und Lehne. Der Platz des Geräts ist p > 0 und s > 0.
use crate::flatkit::{area_of, circle, cut, rect, round_rect, soften, XY};
use crate::kit::{mortises, plate, tabs, with_tenons, Piece, Place};
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Breite des Halters, Höhe der Lehne über dem Sitz
    pub w: f64,
    pub h: f64,
    /// Gerät: Höhe (wie es steht) und Dicke mit Hülle
    pub dev_h: f64,
    pub dev_t: f64,
    /// Neigung der Lehne gegen den Tisch, Grad
    pub angle: f64,
    /// Lippe über dem Sitz, freier Platz unter dem Sitz
    pub lip: f64,
    pub lift: f64,
    pub t: f64,
    pub play: f64,
    /// Fenster für das Kabel im Sitz und Loch für die Ladescheibe (0 = ohne)
    pub cable: f64,
    pub puck: f64,
    /// Rippen mit Fenster, runde Ecken der Platten
    pub light: bool,
    pub radius: f64,
    /// Fräser-Ø (0 = Laser)
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Stand {
    pub pieces: Vec<Piece>,
    /// Tiefe der Standfläche; so weit liegt der Schwerpunkt des Geräts vor deren hinterem Ende (unter 0: es kippt)
    pub depth: f64,
    pub safe: f64,
    /// Fenster im Sitz (Breite, Tiefe) und ob das Loch für die Ladescheibe passt
    pub window: Option<XY>,
    pub puck_fits: bool,
    /// freie Mitte von Lippe und Lehne für die Schrift: x0, y0, x1, y1 auf der Platte
    pub lip_box: [f64; 4],
    pub rest_box: [f64; 4],
    /// nur gekreuzt: So weit stehen die beiden Haken auseinander (außen), breiter muss das Gerät sein
    pub apart: f64,
}

pub fn stand(o: &Opts) -> Result<Stand, String> {
    let (t, a) = (o.t, o.angle.to_radians());
    let (sin, cos) = a.sin_cos();
    // (p, s) → (y, z); der Sitz ist mindestens `lift` über dem Tisch, seine tiefste Ecke liegt hinten
    let bar = (3.0 * t).max(12.0);
    let z0 = (o.lift + t * sin).max((t + bar) * sin + 0.01);
    let yz = |p: f64, s: f64| [-p * sin + s * cos, z0 + p * cos + s * sin];
    let d = o.dev_t;

    // --- Rippe: hinter der Lehne und unter dem Sitz bis zum Tisch
    let up = o.h * 0.86;
    let (f1, f2) = (yz(d, -t), yz(d, -t - bar));
    let (top, behind) = (yz(-t, up), yz(-t - bar, up - bar * 0.4));
    let c = [-t, -t];
    // Standfläche: vorn unter der Lippe, hinten hinter dem Schwerpunkt des Geräts
    let y_c = yz(d / 2.0, o.dev_h / 2.0)[0];
    let y0 = f2[0];
    let y1 = (y_c + (o.dev_h * 0.12).max(12.0)).max(behind[0] * 0.75).max(y0 + 3.0 * bar);
    let mut ring = vec![[y0, 0.0], [y1, 0.0]];
    // die Rückseite steigt vom Fuß zur Spitze; liegt die Spitze weiter hinten, geht sie erst senkrecht hoch
    ring.push([y1, bar * 0.6]);
    ring.extend([behind, top, yz(c[0], c[1]), f1, f2]);
    if f2[1] < 1.0 {
        ring.pop();
    }
    let body = area_of(ring.clone());
    // Zapfen: an der Lehne nach vorn, am Sitz nach oben, vorn an der Lippe
    let on_rest: Vec<XY> = tabs(up, 70.0, t).into_iter().map(|q| [q[0].max(t), q[1].max(t + 2.0 * t)]).collect();
    let on_seat = tabs(d, 200.0, (d * 0.2).min(t));
    let on_lip = [[-t - bar + t.max(3.5), -t - 1.0]];
    let quad = |p0: f64, s0: f64, p1: f64, s1: f64| area_of(vec![yz(p0, s0), yz(p1, s0), yz(p1, s1), yz(p0, s1)]);
    let mut tn: Vec<Multi> = on_rest.iter().map(|q| quad(-t - 0.5, q[0], 0.0, q[1])).collect();
    tn.extend(on_seat.iter().map(|q| quad(q[0], -t - 0.5, q[1], 0.0)));
    tn.extend(on_lip.iter().map(|q| quad(d - 0.5, q[0], d + t, q[1])));
    let mut rib = with_tenons(body, &tn, o.tool)?;
    if o.light {
        // Fenster in der Rippe: rundherum bleibt ein breiter Rand
        let hole = crate::polyoffset::offset_polygon(&ring, -(bar * 1.05), 0.01).into_iter().max_by(|a, b| crate::polyoffset::polygon_area(a).abs().total_cmp(&crate::polyoffset::polygon_area(b).abs()));
        if let Some(h) = hole.map(|h| soften(&h, (bar * 0.4).max(o.tool / 2.0 + 0.1), 0.0)).filter(|h| h.len() > 3 && crate::polyoffset::polygon_area(h).abs() > 150.0) {
            rib = cut(rib, &[area_of(h)])?;
        }
    }

    // --- Platten: x von links, Rippen ein Stück vom Rand
    // mit Ladescheibe stehen sie weiter außen, damit das Loch dazwischen passt
    let edge = if o.puck > 0.0 { 1.8 * t } else { (o.w * 0.14).clamp(1.8 * t, 40.0) }.min(o.w / 2.0 - t);
    let ribs = [edge, o.w - edge];
    let r = o.radius.min(o.w / 4.0);
    let rounded = |y0: f64, y1: f64, top: bool| -> Multi {
        // nur die freie Kante ist rund, an der anderen liegt ein Teil an
        let q = round_rect(0.0, y0, o.w, y1 + if top { 0.0 } else { 2.0 * r }, r);
        if top { crate::flatkit::union(area_of(q), &[rect(0.0, y0, o.w, (y0 + y1) / 2.0)]).unwrap_or_default() } else { area_of(q) }
    };
    let mut holes: Vec<Multi> = ribs.iter().flat_map(|x| mortises([*x, 0.0], true, &on_rest, t, o.play, o.tool)).collect();
    let mut out = Stand { depth: y1 - y0, safe: y1 - y_c, puck_fits: true, ..Default::default() };
    let free = [ribs[0] + t / 2.0 + 3.0, ribs[1] - t / 2.0 - 3.0];
    let mut rest_top = o.h - 4.0;
    if o.puck > 0.0 {
        // die Scheibe sitzt in der Mitte des Geräts, soweit die Lehne reicht
        let y = (o.dev_h / 2.0).min(o.h - o.puck / 2.0 - 6.0);
        let r = o.puck / 2.0;
        // Holz bis zu den Schlitzen und bis zum Rand
        let slots = on_rest.iter().map(|q| (o.w / 2.0 - ribs[0] - (t + o.play) / 2.0).hypot((q[0] - y).max(y - q[1]).max(0.0)) - r).fold(f64::MAX, f64::min);
        out.puck_fits = slots >= 2.5 && r + 5.0 <= o.w / 2.0 && y - r >= 3.0;
        if out.puck_fits {
            holes.push(area_of(circle([o.w / 2.0, y], o.puck / 2.0)));
            rest_top = y - o.puck / 2.0 - 4.0;
        }
    }
    let rest = plate(rounded(-t, o.h, true), &holes)?;
    let mut holes: Vec<Multi> = ribs.iter().flat_map(|x| mortises([*x, -d], true, &on_seat.iter().map(|q| [d - q[1], d - q[0]]).collect::<Vec<_>>(), t, o.play, o.tool)).collect();
    if o.cable > 0.0 {
        let web = (0.5 * t).max(2.0).max(o.tool / 2.0);
        let (cw, cd) = (o.cable.min(free[1] - free[0]), d - 2.0 * web);
        if cd >= o.tool.max(3.0) && cw > cd * 0.5 {
            holes.push(area_of(round_rect(o.w / 2.0 - cw / 2.0, -d + web, o.w / 2.0 + cw / 2.0, -web, cd.min(cw) / 2.0)));
            out.window = Some([cw, cd]);
        }
    }
    let seat = plate(rect(0.0, -d, o.w, 0.0), &holes)?;
    let holes: Vec<Multi> = ribs.iter().flat_map(|x| mortises([*x, 0.0], true, &on_lip, t, o.play, o.tool)).collect();
    let low = -t - bar;
    let lip = plate(area_of(round_rect(0.0, low, o.w, o.lip, r.min((o.lip - low) / 2.2))), &holes)?;
    out.lip_box = [free[0], low + 2.0, free[1], o.lip - 2.0];
    out.rest_box = [free[0], o.lip + 4.0, free[1], rest_top];

    // --- Lagen
    let (u, along, fwd) = ([1.0, 0.0, 0.0], [0.0, cos, sin], [0.0, sin, -cos]);
    let o3 = |q: XY| [0.0, q[0], q[1]];
    out.pieces = vec![
        Piece::new("standRib", rib, ribs.iter().map(|x| Place::side([x - t / 2.0, 0.0, 0.0])).collect()),
        Piece::new("standRest", rest, vec![Place { o: o3(yz(-t, 0.0)), u, v: along }]),
        Piece::new("standSeat", seat, vec![Place { o: o3(yz(0.0, -t)), u, v: fwd }]),
        Piece::new("standLip", lip, vec![Place { o: o3(yz(d, 0.0)), u, v: along }]),
    ];
    Ok(out)
}

/// So hoch liegt das Gerät beim gekreuzten Halter mindestens
pub const LOW: f64 = 24.0;
/// Zwei Platten über Kreuz. Jede steht schräg zum Gerät, deshalb ist die Nut um die Schräge ihrer Dicke weiter. Gebraucht werden
/// Breite, Höhe der Lehne, Gerät, Neigung, Leiste und der Platz unter dem Gerät; das Kabel kommt von unten zwischen den Haken.
pub fn cross(o: &Opts) -> Result<Stand, String> {
    let (t, a, tool) = (o.t, o.angle.to_radians(), o.tool);
    let (sin, cos) = a.sin_cos();
    let (bar, nose) = ((3.0 * t).max(12.0), (2.0 * t).max(8.0));
    // so hoch liegt das Gerät mindestens: Beide Schlitze brauchen genug Holz
    let lift = o.lift.max(bar).max(LOW);
    // Tiefe und Schräge hängen voneinander ab: ein paar Schritte reichen
    let (mut depth, mut found) = (o.w, None);
    // Breite des Schlitzes: Die andere Platte geht schräg hindurch
    let gap = |depth: f64| {
        let th = 2.0 * depth.atan2(o.w);
        t * (1.0 + th.cos().abs()) / th.sin() + o.play
    };
    let relief = (tool / 2.0).max(0.8);
    for _ in 0..40 {
        let skew = t / 2.0 * o.w / o.w.hypot(depth);
        let (ep, es) = (skew * sin, skew * cos);
        let z0 = lift + es * sin;
        let yz = move |p: f64, s: f64| [-p * sin + s * cos, z0 + p * cos + s * sin];
        let out = o.dev_t + ep + nose;
        let yf = yz(out, -es)[0];
        let (top, behind) = (yz(-ep, o.h), yz(-ep - bar, o.h - bar * 0.4));
        let y_c = yz(o.dev_t / 2.0, o.dev_h / 2.0)[0];
        let yb = (y_c + (o.dev_h * 0.12).max(12.0)).max(behind[0] * 0.75).max(yf + 4.0 * bar);
        // der Schlitz in der Mitte liegt ein Stück hinter der Ecke der Nut
        let yb = yb.max(2.0 * (yz(-ep, -es)[0] + relief + 4.0 + gap(depth) / 2.0) - yf);
        depth = yb - yf;
        let ring = vec![[yf, 0.0], [yb, 0.0], [yb, bar * 0.6], behind, top, yz(-ep, -es), yz(o.dev_t + ep, -es), yz(o.dev_t + ep, o.lip), yz(out, o.lip), yz(out, -es)];
        found = Some((ring, yf, yb - y_c));
    }
    let (ring, yf, safe) = found.ok_or("small")?;
    let k = o.w.hypot(depth);
    let wide = k / depth;
    let ring: Vec<XY> = ring.iter().map(|q| [(q[0] - yf) * wide, q[1]]).collect();
    // außen rund; in den Ecken der Nut ist Luft für den Fräser und für die Kante des Geräts
    let mut cuts = vec![area_of(circle(ring[5], relief)), area_of(circle(ring[6], relief))];
    // Schlitz in der Mitte. Oberkante links und rechts davon: Dort steigt die Lehne an
    let gap = gap(depth);
    let (l, r) = (k / 2.0 - gap / 2.0, k / 2.0 + gap / 2.0);
    let line = |x: f64| ring[5][1] + ((x - ring[5][0]) / wide * sin / cos).max(0.0);
    let hr = line(r);
    // Vor dem oberen Schlitz bliebe eine Spitze stehen: sie wird gekappt, sobald sie schmaler als 4 mm ist
    let tooth = line(l - 4.0);
    // unten offen: vier Füße statt zweier langer Kanten
    let (foot, arch) = ((0.2 * k).max(3.0 * t).max(14.0), (lift - 1.3 * bar).min(tooth - 22.0));
    let low = if arch > 6.0 && k > 3.0 * foot { arch } else { 0.0 };
    if low > 0.0 {
        let q = [[foot, -9.0], [k - foot, -9.0], [k - foot - 0.4 * low, low], [foot + 0.4 * low, low]];
        cuts.push(area_of(soften(&q, (0.4 * low).max(tool / 2.0 + 0.1), 0.0)));
    }
    let body = cut(area_of(soften(&ring, 2.5, 0.0)), &cuts)?;
    let half = (tooth + low) / 2.0;
    if tooth - low < 20.0 || l < ring[5][0] + relief + 3.0 || r + 2.0 * t > k || ring[4][1] < hr + 10.0 || ring[7][0] > l - 2.0 {
        return Err("small".into());
    }
    let tip = area_of(vec![[l - 4.0, tooth], [r - 0.01, tooth], [r - 0.01, hr + 1.0], [l - 4.0, tooth + 1.0]]);
    let upper = cut(body.clone(), &[area_of(crate::flatkit::slot(l, half - o.play / 2.0, r, hr + 1.0, tool, [true, true, false, false])), tip])?;
    let lower = cut(body, &[area_of(crate::flatkit::slot(l, low - 9.0, r, half + o.play / 2.0, tool, [false, false, true, true]))])?;
    if upper.len() != 1 || lower.len() != 1 {
        return Err("small".into());
    }
    let (ux, uy) = (o.w / k, depth / k);
    let at = |x: f64, nx: f64, ny: f64, ux: f64| vec![Place { o: [x - nx * t / 2.0, yf - ny * t / 2.0, 0.0], u: [ux, uy, 0.0], v: [0.0, 0.0, 1.0] }];
    let pieces = vec![Piece::new("lapCross", upper, at(0.0, uy, -ux, ux)), Piece::new("lapCross", lower, at(o.w, uy, ux, -ux))];
    // Mitte der Nut in der Tiefe: dort stehen die Platten so weit auseinander
    let y = (-o.dev_t / 2.0 * sin - yf) / depth;
    Ok(Stand { pieces, depth, safe, puck_fits: true, apart: o.w * (1.0 - 2.0 * y).abs() + t / uy, ..Default::default() })
}

#[cfg(test)]
pub(crate) fn defaults() -> Opts {
    Opts { w: 80.0, h: 110.0, dev_h: 160.0, dev_t: 14.0, angle: 68.0, lip: 12.0, lift: 32.0, t: 4.0, play: 0.15, cable: 16.0, puck: 0.0, light: true, radius: 6.0, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;

    #[test]
    fn everything_fits_together_at_every_size() {
        for (w, h, dev_h, dev_t) in [(80.0, 110.0, 160.0, 14.0), (60.0, 60.0, 90.0, 10.0), (200.0, 170.0, 250.0, 12.0), (260.0, 220.0, 300.0, 25.0)] {
            for angle in [50.0, 60.0, 68.0, 80.0] {
                for t in [3.0, 4.0, 6.0, 12.0] {
                    for (tool, lift, puck) in [(0.0, 32.0, 0.0), (0.0, 0.0, 56.0), (3.0, 32.0, 0.0)] {
                        let o = Opts { w, h, dev_h, dev_t, angle, t, tool, lift, puck, ..defaults() };
                        let s = stand(&o).unwrap();
                        let name = format!("{w} {h} {dev_t} {angle}° t{t} tool{tool} lift{lift} {puck}");
                        for p in &s.pieces {
                            assert_eq!(p.area.len(), 1, "{name}: {} has {} pieces", p.name, p.area.len());
                        }
                        assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                        // die Rippe steht auf dem Tisch, nichts reicht darunter
                        let low = s.pieces.iter().flat_map(|p| p.at.iter().flat_map(move |a| p.area.iter().flatten().flatten().map(move |q| a.at(q[0], q[1], 0.0)[2].min(a.at(q[0], q[1], t)[2])))).fold(f64::MAX, f64::min);
                        assert!(low > -1e-6, "{name}: {low}");
                        assert!(s.safe >= 11.9, "{name}: {}", s.safe);
                        let thin = s.pieces.iter().filter_map(|p| thinnest(&p.area).map(|t| (t.0, p.name, t.1))).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
                        assert!(thin.0 >= 1.9f64.min(t * 0.5), "{name}: {thin:?}");
                    }
                }
            }
        }
    }
    /// von Hand: 60°, Sitz 40 mm über dem Tisch, Gerät 20 mm dick
    #[test]
    fn sizes_worked_out_by_hand() {
        let o = Opts { angle: 60.0, lift: 40.0, dev_t: 20.0, t: 4.0, ..defaults() };
        let s = stand(&o).unwrap();
        let (sin, cos) = (3f64.sqrt() / 2.0, 0.5);
        let rest = s.pieces[1].at[0];
        // Innenkante: 40 mm Luft + schräge Dicke des Sitzes
        let p = rest.at(0.0, 0.0, 4.0);
        assert!((p[1]).abs() < 1e-9 && (p[2] - (40.0 + 4.0 * sin)).abs() < 1e-9, "{p:?}");
        // Lehne 110 hoch: oben 110·cos hinten und 110·sin höher
        let q = rest.at(0.0, 110.0, 4.0);
        assert!((q[1] - 55.0).abs() < 1e-9 && (q[2] - p[2] - 110.0 * sin).abs() < 1e-9);
        // Lippe steht 20 mm davor
        let l = s.pieces[3].at[0].at(0.0, 0.0, 0.0);
        assert!((l[1] + 20.0 * sin).abs() < 1e-9 && (l[2] - p[2] - 20.0 * cos).abs() < 1e-9);
        // Fenster: 16 breit, Sitz 20 minus zwei Stege von 2 mm
        assert_eq!(s.window, Some([16.0, 16.0]));
        assert_eq!(span(&s.pieces[2].area), [0.0, -20.0, 80.0, 0.0]);
        // zu wenig Platz für die Ladescheibe
        assert!(stand(&Opts { puck: 60.0, w: 70.0, ..defaults() }).unwrap().puck_fits == false);
        assert!(stand(&Opts { puck: 56.0, w: 100.0, ..defaults() }).unwrap().puck_fits);
    }
    #[test]
    fn two_crossed_plates_hold_the_phone() {
        for (w, h, dev_h, dev_t) in [(80.0, 110.0, 150.0, 13.0), (85.0, 120.0, 170.0, 15.0), (170.0, 160.0, 250.0, 14.0), (70.0, 80.0, 140.0, 9.0)] {
            for angle in [50.0, 60.0, 68.0, 75.0] {
                for (t, tool, lift) in [(3.0, 0.0, 32.0), (4.0, 0.0, 0.0), (5.0, 3.0, 40.0), (6.0, 3.0, 20.0)] {
                    let o = Opts { w, h, dev_h, dev_t, angle, t, tool, lift, ..defaults() };
                    let name = format!("{w} {h} {dev_t} {angle}° t{t} tool{tool} lift{lift}");
                    let s = cross(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                    for p in &s.pieces {
                        assert_eq!(p.area.len(), 1, "{name}");
                        let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                        assert!(th.0 > 2.9, "{name}: {th:?}");
                    }
                    assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                    assert!(s.safe >= 12.0, "{name}: {}", s.safe);
                    // das Gerät (0 < p < Dicke, s > 0) berührt an beiden Seiten der Platte kein Holz, liegt aber hinten und unten an
                    let (sin, cos) = angle.to_radians().sin_cos();
                    let k = w.hypot(s.depth);
                    let skew = t / 2.0 * w / k;
                    let z0 = lift.max((3.0 * t).max(12.0)).max(LOW) + skew * cos * sin;
                    let yf = s.pieces[0].at[0].o[1] - w / k * t / 2.0;
                    for p in &s.pieces {
                        let wood = |f: f64, pp: f64, ss: f64| {
                            let y = -pp * sin + ss * cos + f * skew;
                            crate::kit::inside(&p.area, (y - yf) * k / s.depth, z0 + pp * cos + ss * sin)
                        };
                        for f in [-1.0, 0.0, 1.0] {
                            for i in 0..=20 {
                                for j in 0..=20 {
                                    let (pp, ss) = (0.1 + (dev_t - 0.2) * i as f64 / 20.0, 0.1 + (dev_h - 0.2) * j as f64 / 20.0);
                                    assert!(!wood(f, pp, ss), "{name}: {f} {pp} {ss}");
                                }
                            }
                        }
                        let touch = |pp: f64, ss: f64| [-1.0, 1.0].iter().any(|f| wood(*f, pp, ss));
                        assert!(touch(-0.3, h * 0.9), "{name}: rest");
                        assert!(touch(dev_t / 2.0, -0.3), "{name}: seat");
                        assert!(touch(dev_t + 0.3, o.lip * 0.5), "{name}: lip");
                    }
                }
            }
        }
        // an den Grenzen der Felder: entweder passt es oder es wird abgelehnt
        let mut good = 0;
        for w in [50.0, 120.0, 400.0] {
            for h in [40.0, 100.0, 350.0] {
                for (dev_h, dev_t) in [(60.0, 8.0), (450.0, 40.0)] {
                    for angle in [45.0, 64.0, 82.0] {
                        for (t, lift) in [(2.5, 0.0), (12.0, 120.0)] {
                            let o = Opts { w, h, dev_h, dev_t, angle, t, lift, lip: 40.0, ..defaults() };
                            let Ok(s) = cross(&o) else { continue };
                            good += 1;
                            assert_eq!(clash(&s.pieces, t, 0.05), None, "{w} {h} {dev_h} {angle} {t}");
                            assert!(s.pieces.iter().all(|p| p.area.len() == 1 && thinnest(&p.area).unwrap_or((9.0, [0.0; 2])).0 > 1.9), "{w} {h} {dev_h} {angle} {t}");
                        }
                    }
                }
            }
        }
        assert!(good > 40, "{good}");
        assert!(cross(&Opts { h: 40.0, dev_h: 450.0, angle: 45.0, ..defaults() }).is_err());
    }
}
