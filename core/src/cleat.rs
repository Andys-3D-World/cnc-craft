//! WERKZEUGHALTER ZUM EINHÄNGEN: eine Schiene an der Wand, Halter mit zwei Seiten hängen daran und lassen sich umstecken.
//! * Schiene „step“: zwei Leisten aus demselben Material, die hintere niedriger. Der Haken der Seiten greift hinter die vordere.
//! * Schiene „french“: eine selbst gesägte Leiste mit 45-Grad-Kante oben, die hohe Kante zeigt nach vorn.
//! Halter: Löcher (Schraubendreher), Schlitze (Zangen), vorn offene Schlitze (Akkuschrauber, Hämmer, Schraubenschlüssel), Dosen mit
//! Boden, Schale mit Fächern, ein Rundstab für eine Rolle Papier.
//!
//! Welt: x nach rechts, die Wand ist y = 0, nach vorn wird y kleiner, z nach oben. Seiten: u = Abstand von der Wand, z.
use crate::flatkit::{area_of, circle, cut, rect, round_rect, slot, soften, tidy, union, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::polyclip::Multi;

pub const KINDS: [&str; 8] = ["drivers", "pliers", "spanners", "hammers", "drills", "cans", "tray", "roll"];
pub const RAILS: [&str; 2] = ["step", "french"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub rail: String,
    /// Plätze nebeneinander und hintereinander (nur Löcher)
    pub n: usize,
    pub rows: usize,
    /// Ø der Löcher oder Breite der Schlitze, Länge der Schlitze nach hinten
    pub hole: f64,
    pub long: f64,
    /// Holz zwischen zwei Plätzen
    pub gap: f64,
    /// offene Schlitze und Schale: Breite je Platz, Tiefe des Bodens. Rolle: ihre Länge und ihr Durchmesser, `hole` = Rundstab
    pub cell: f64,
    pub deep: f64,
    pub h: f64,
    /// Schale: Höhe vorn
    pub lip: f64,
    /// zweiter Boden: Führung unter den Löchern, Ablage über den Akkuschraubern
    pub second: bool,
    /// Leisten der Schiene mitschneiden (nur „step“), ihre Länge
    pub with_rail: bool,
    pub len: f64,
    /// Dicke der gesägten Leiste („french“)
    pub thick: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Holder {
    pub pieces: Vec<Piece>,
    pub text: Option<(usize, [f64; 4])>,
    /// Breite, Tiefe ab der Wand, Höhe
    pub size: V3,
    /// die gesägte Leiste als Querschnitt mit Lage und Länge, nur zum Anschauen
    pub wall: Option<(Multi, Place, f64)>,
    /// so hoch ist die Schiene
    pub rail: f64,
    /// Loch oder Schlitz ist schmaler als der Fräser
    pub thin: bool,
    /// Rundstab der Rolle: linkes Ende und Länge
    pub rod: Option<(V3, f64)>,
}

pub fn holder(o: &Opts) -> Result<Holder, String> {
    let (t, tool, n) = (o.t, o.tool, o.n.max(1));
    let kind = o.kind.as_str();
    // vorn offene Schlitze
    let open = matches!(kind, "drills" | "hammers" | "spanners");
    let roll = kind == "roll";
    let rows = if kind == "drivers" { o.rows.max(1) } else { 1 };
    let step = o.rail == "step";
    let c = 0.3 + o.play;
    // --- Maße der Schiene: Haken, untere und ganze Höhe, Abstand der Seiten von der Wand
    let hook = if step { (1.6 * t).clamp(14.0, 26.0) } else { o.thick };
    let rail = if step { hook + (2.2 * t).max(26.0) } else { (3.2 * o.thick).max(50.0) };
    let ub = if step { 2.0 * t } else { o.thick } + c;
    let over = (1.5 * t).max(12.0);
    let web = (0.8 * t).max(4.0);
    // --- Breite innen und Tiefe des Bodens
    let pitch = if open || kind == "tray" { o.cell } else { o.hole + o.gap };
    let inner = match kind {
        "drills" | "hammers" | "spanners" => n as f64 * o.cell,
        // 4 mm Luft neben der Rolle
        "roll" => o.cell + 8.0,
        "tray" => n as f64 * o.cell + (n - 1) as f64 * t,
        _ => n as f64 * pitch + o.gap,
    };
    // vor und über dem Rundstab
    let wood = (0.8 * t).max(8.0);
    let deep = match kind {
        "drills" | "hammers" | "spanners" | "tray" => o.deep,
        "roll" => 6.0 + (o.deep + o.hole) / 2.0 + wood,
        "pliers" => o.long + 2.0 * o.gap.max(web),
        _ => rows as f64 * pitch + o.gap,
    };
    let (back, w) = (ub + web, inner + 2.0 * t);
    let front = back + t + deep + if kind == "tray" { t + web } else { 0.0 };
    let h = o.h;
    if h < over + hook + 4.0 * t || h < 40.0 || deep < 2.5 * t || inner < 3.0 * t || (open && o.cell < o.hole + 2.0 * t) || (roll && o.deep < o.hole + 10.0) {
        return Err("small".into());
    }
    let mut out = Holder { size: [w, front, h], rail, thin: kind != "tray" && o.hole < tool * 1.05, ..Default::default() };
    // --- Böden: Unterkante, dazu wie weit die Seiten vorn hinunter und hinauf gehen
    let second = o.second && matches!(kind, "drivers" | "pliers" | "drills");
    let low = 1.0 * t;
    let main = match kind {
        "tray" => low,
        "drills" => 0.3 * h,
        "roll" => low,
        "cans" => (0.5 * h).max(low + 3.0 * t),
        _ if second => (0.55 * h).max(low + 3.0 * t),
        _ => 0.42 * h,
    };
    let deck = h - 2.1 * t;
    let down = matches!(kind, "tray" | "cans") || (second && kind != "drills");
    let high = second && kind == "drills";
    let top = match kind {
        "tray" => main + o.lip + 0.5 * t,
        // die Kerbe für den Rundstab ist 1,3 Stäbe tief, darunter bleibt ein breiter Arm
        "roll" => (0.72 * h).min(h - over),
        _ => main + 2.4 * t,
    };
    let rod = [front - wood - o.hole / 2.0, top - 1.3 * o.hole];
    if roll && rod[1] - o.hole / 2.0 < 0.5 * wood + 0.25 * h {
        return Err("small".into());
    }
    if top > h - 0.3 * t || (high && deck < main + 4.0 * t) || (kind == "tray" && o.lip < 3.0 * t) {
        return Err("small".into());
    }
    let neck = back + t + web;
    // --- Seite: erst der Umriss, dann der Ausschnitt für die Schiene
    let mut ring = vec![[0.0, 0.0]];
    if down {
        ring.push([front, 0.0]);
    } else if roll {
        ring.extend([[back + t + web, 0.0], [front, rod[1] - o.hole / 2.0 - wood]]);
    } else {
        ring.extend([[back + 0.35 * deep, 0.0], [front, main - 1.2 * t]]);
    }
    if high {
        ring.push([front, h]);
    } else {
        ring.push([front, top]);
        if roll {
            // hinter der Rolle geht es wieder bis oben
            ring.extend([[neck + 0.25 * (front - neck), top], [neck, h]]);
        } else if front - neck > 2.0 {
            ring.push([neck.max(front - 1.2 * (h - top)), h]);
        } else {
            ring.push([front, h]);
        }
    }
    ring.push([0.0, h]);
    let r = (0.8 * t).min(8.0);
    let body = area_of(tidy(soften(&ring, r, r)));
    let (rt, rb) = (h - over - c, h - over - c - rail);
    // zum Einhängen hebt man den Halter um den Haken an: so viel Luft muss unter der Schiene sein
    let foot = rb - hook - 5.0;
    let bottom = if foot > 1.5 * t + 6.0 { foot } else { -1.0 };
    let gone = if step {
        let strip = area_of(slot(t - c, bottom, 2.0 * t + c, rt + c, tool, [false, false, true, true]));
        union(strip, &[rect(-1.0, bottom, 2.0 * t + c, rt - hook + c)])?
    } else {
        // hier liegt die schräge Kante des Halters auf der schrägen Kante der Leiste
        let wedge = area_of(vec![[-1.0, bottom], [ub, bottom], [ub, rt + c], [-1.0, rt + c - ub - 1.0]]);
        // die Spitze der Leiste bekommt Luft
        union(wedge, &[area_of(circle([ub, rt + c], (0.5 * tool + 0.1).max(1.2)))])?
    };
    // --- Böden und Platten zwischen den Seiten
    let along = |l: f64| tabs(l, 70.0, t);
    let between = |a: Multi, l: f64, at: &[XY]| -> Result<Multi, String> {
        let mut q = tenons([inner, 0.0], [inner, l], at, t);
        q.extend(tenons([0.0, l], [0.0, 0.0], at, t));
        with_tenons(a, &q, tool)
    };
    let mut slots = vec![];
    let start = back + t;
    let floor_end = if kind == "tray" { front - web - t } else { front };
    let run = floor_end - start;
    let at = along(run);
    let mut shelf = |z: f64, name: &'static str, holes: &[Multi]| -> Result<Piece, String> {
        slots.extend(mortises([start, z + t / 2.0], false, &at, t, o.play, tool));
        let a = between(rect(0.0, 0.0, inner, run), run, &at)?;
        Ok(Piece::new(name, plate(a, holes)?, vec![Place::flat([t, -floor_end, z])]))
    };
    let mid = |i: usize| match kind {
        "drills" | "hammers" | "spanners" => (i as f64 + 0.5) * o.cell,
        _ => o.gap + o.hole / 2.0 + i as f64 * pitch,
    };
    let rounds = |d: f64| -> Vec<Multi> { (0..n).flat_map(|i| (0..rows).map(move |j| (i, j))).map(|(i, j)| area_of(circle([mid(i), o.gap + o.hole / 2.0 + j as f64 * pitch], d / 2.0))).collect() };
    let long = |x: f64, y0: f64, y1: f64| area_of(round_rect(x - o.hole / 2.0, y0, x + o.hole / 2.0, y1, (0.499 * o.hole).min(0.499 * (y1 - y0))));
    let mut list = vec![];
    match kind {
        "drivers" => {
            list.push(shelf(main, "cltShelf", &rounds(o.hole))?);
            if second {
                list.push(shelf(low, "cltGuide", &rounds(o.hole))?);
            }
        }
        "pliers" => {
            let cuts: Vec<Multi> = (0..n).map(|i| long(mid(i), (run - o.long) / 2.0, (run + o.long) / 2.0)).collect();
            list.push(shelf(main, "cltShelf", &cuts)?);
            if second {
                list.push(shelf(low, "cltGuide", &cuts)?);
            }
        }
        "drills" | "hammers" | "spanners" => {
            // vorn offen, die Ecken am Eingang sind rund
            let end = (run - 2.0 * web).min(o.long);
            if end < 0.6 * o.hole {
                return Err("small".into());
            }
            let mut p = shelf(main, "cltShelf", &[])?;
            let f = (0.4 * (o.cell - o.hole)).min(10.0);
            for i in 0..n {
                let (x, r) = (mid(i), o.hole / 2.0);
                let mouth: Vec<XY> = (0..=12).map(|k| std::f64::consts::FRAC_PI_2 * k as f64 / 12.0).map(|a| [x + r + f - f * a.sin(), f - f * a.cos()]).collect();
                let mut ring = vec![[x + r + f, -1.0]];
                ring.extend(mouth.iter().copied());
                ring.extend(mouth.iter().rev().map(|q| [2.0 * x - q[0], q[1]]));
                ring.push([x - r - f, -1.0]);
                p.area = cut(p.area, &[area_of(ring), long(x, -r - 1.0, end)])?;
            }
            list.push(p);
            if second {
                list.push(shelf(deck, "cltDeck", &[])?);
            }
        }
        "cans" => {
            list.push(shelf(main, "cltShelf", &rounds(o.hole))?);
            list.push(shelf(low, "cltFloor", &[])?);
        }
        "roll" => {}
        _ => list.push(shelf(low, "cltFloor", &[])?),
    }
    // --- Rückwand: beginnt unten am Boden, der Boden stößt an sie
    let wall_top = h - 1.1 * t;
    let bh = if kind == "tray" || roll { wall_top - main } else { (0.45 * h).max(4.0 * t).min(if high { deck } else { wall_top } - main) };
    let bt = along(bh);
    slots.extend(mortises([back + t / 2.0, main], true, &bt, t, o.play, tool));
    let mut rear = between(rect(0.0, 0.0, inner, bh), bh, &bt)?;
    let mut face = None;
    if kind == "tray" {
        let ft = along(o.lip);
        slots.extend(mortises([floor_end + t / 2.0, main], true, &ft, t, o.play, tool));
        let mut f = between(rect(0.0, 0.0, inner, o.lip), o.lip, &ft)?;
        // Trennwände stehen auf dem Boden und stecken vorn und hinten
        let dh = (o.lip - t).min(bh - t) - 0.5 * t;
        if n > 1 && dh > 2.0 * t {
            let dt = along(dh);
            let mut q = tenons([run, 0.0], [run, dh], &dt, t);
            q.extend(tenons([0.0, dh], [0.0, 0.0], &dt, t));
            let d = with_tenons(rect(0.0, 0.0, run, dh), &q, tool)?;
            let xs: Vec<f64> = (1..n).map(|i| i as f64 * (o.cell + t) - t).collect();
            let m: Vec<Multi> = xs.iter().flat_map(|x| mortises([x + t / 2.0, t], true, &dt, t, o.play, tool)).collect();
            (rear, f) = (plate(rear, &m)?, plate(f, &m)?);
            list.push(Piece::new("cltDivider", d, xs.iter().map(|x| Place::side([t + x, -floor_end, main + t])).collect()));
        }
        face = Some(Piece::new("cltFront", f, vec![Place::front([t, -floor_end, main])]));
    }
    slots.push(gone);
    if roll {
        // oben offen: der Stab wird mit der Rolle hineingelegt
        let r = (o.hole + 0.6) / 2.0;
        slots.push(area_of(circle(rod, r.max(tool / 2.0))));
        slots.push(rect(rod[0] - r, rod[1], rod[0] + r, h + 1.0));
        let len = w + 10.0;
        out.rod = Some(([-5.0, -rod[0], rod[1]], len));
    }
    let side = plate(body, &slots)?;
    let mut all = vec![Piece::new("cltSide", side, [t, w].iter().map(|x| Place { o: [*x, 0.0, 0.0], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }).collect())];
    all.extend(list);
    all.push(Piece::new("cltBack", rear, vec![Place::front([t, -back, main])]));
    if !roll {
        // hinter der Rolle sähe man den Text nicht
        out.text = Some((all.len() - 1, [0.06 * inner, t + 0.16 * (bh - t), 0.94 * inner, bh - 0.16 * (bh - t)]));
    }
    if let Some(f) = face {
        out.text = Some((all.len(), [0.06 * inner, 0.18 * o.lip, 0.94 * inner, 0.82 * o.lip]));
        // die Zapfen der Trennwände stecken im Feld: dann steht der Name im breitesten Fach, bei einem Fach überall
        if n > 1 {
            let k = (n - 1) / 2;
            let x = k as f64 * (o.cell + t);
            out.text = Some((all.len(), [x + 0.05 * o.cell + 2.0, 0.18 * o.lip, x + 0.95 * o.cell - 2.0, 0.82 * o.lip]));
        }
        all.push(f);
    }
    // --- Schiene
    let x0 = (w - o.len) / 2.0;
    if step && o.with_rail {
        let holes = |z: f64| -> Vec<Multi> {
            let m = (o.len - 40.0).max(0.0);
            let k = (m / 160.0).ceil().max(1.0) as usize;
            (0..=k).map(|i| area_of(circle([20.0 + m * i as f64 / k as f64, z], 2.5_f64.max(0.51 * tool)))).collect()
        };
        let z = (rail - hook) / 2.0;
        all.push(Piece::new("cltSpacer", plate(rect(0.0, 0.0, o.len, rail - hook), &holes(z))?, vec![Place::front([x0, 0.0, rb])]));
        all.push(Piece::new("cltRail", plate(rect(0.0, 0.0, o.len, rail), &holes(z))?, vec![Place::front([x0, -t, rb])]));
    }
    if !step {
        let k = o.thick;
        out.wall = Some((area_of(vec![[0.0, rb], [k, rb], [k, rt], [0.0, rt - k]]), Place { o: [x0 + o.len, 0.0, 0.0], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }, o.len));
    }
    if all.iter().any(|p| p.area.len() != 1) {
        return Err("small".into());
    }
    out.pieces = all;
    Ok(out)
}

pub fn preset(kind: &str) -> Opts {
    // die Schiene ist nie kürzer als der Halter, sonst greifen die Haken daneben
    let (n, rows, hole, long, gap, h, len) = match kind {
        "pliers" => (4, 1, 22.0, 45.0, 20.0, 120.0, 260.0),
        "drills" => (3, 1, 42.0, 110.0, 15.0, 190.0, 280.0),
        "hammers" => (2, 1, 40.0, 55.0, 15.0, 110.0, 280.0),
        "spanners" => (6, 1, 12.0, 35.0, 15.0, 100.0, 250.0),
        "roll" => (1, 1, 25.0, 40.0, 15.0, 130.0, 290.0),
        "cans" => (3, 1, 68.0, 40.0, 10.0, 130.0, 270.0),
        "tray" => (3, 1, 20.0, 40.0, 10.0, 120.0, 300.0),
        _ => (6, 1, 14.0, 40.0, 16.0, 120.0, 260.0),
    };
    let (cell, deep) = match kind {
        "hammers" => (125.0, 75.0),
        "spanners" => (36.0, 55.0),
        "roll" => (240.0, 130.0),
        _ => (85.0, 110.0),
    };
    Opts { kind: kind.into(), rail: "step".into(), n, rows, hole, long, gap, cell, deep, h, lip: 55.0, second: matches!(kind, "drivers" | "drills"), with_rail: true, len, thick: 18.0, t: 9.0, play: 0.1, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    #[test]
    fn every_start_hangs_on_its_own_rail() {
        for kind in KINDS {
            for rail in RAILS {
                let o = Opts { rail: rail.into(), ..preset(kind) };
                let w = holder(&o).unwrap().size[0];
                assert!(o.len >= w, "{kind} {rail}: {} {w}", o.len);
            }
        }
    }
    #[test]
    fn every_holder_goes_together_and_hangs() {
        for kind in KINDS {
            for rail in RAILS {
                for second in [false, true] {
                    for (t, tool, n, more) in [(9.0, 0.0, 0, 0.0), (6.0, 3.0, 1, 0.0), (12.0, 6.0, 2, 90.0), (18.0, 6.0, 4, 160.0)] {
                        let p = preset(kind);
                        let o = Opts { rail: rail.into(), second, t, tool, n: if n > 0 { n } else { p.n }, rows: 1 + n % 3, h: p.h + more, gap: p.gap.max(t), lip: 55.0_f64.max(3.5 * t), cell: 85.0_f64.max(p.hole + 3.0 * t), deep: p.deep, ..p };
                        let name = format!("{kind} {rail} {second} {t} {n}");
                        let s = holder(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                        assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                        for q in &s.pieces {
                            assert_eq!(q.area.len(), 1, "{name} {}", q.name);
                            let th = thinnest(&q.area).unwrap_or((99.0, [0.0; 2]));
                            assert!(th.0 > 0.38 * t, "{name} {}: {th:?}", q.name);
                        }
                        let side = &s.pieces[0].area;
                        let rt = o.h - (1.5 * t).max(12.0) - 0.3 - o.play;
                        if let Some((m, _, _)) = &s.wall {
                            // die Leiste liegt frei im Ausschnitt, dicht darüber ist Holz
                            let b = span(m);
                            let z = (b[1] + b[3]) / 2.0;
                            assert!(m.iter().flatten().flatten().all(|q| !inside(side, q[0] + 0.01, q[1] + 0.02 * (z - q[1]).signum())), "{name}");
                            assert!(inside(side, 0.5 * o.thick, rt - 0.5 * o.thick + 0.2), "{name}");
                        } else {
                            // der Haken steckt hinter der vorderen Leiste
                            assert!(inside(side, 0.4 * t, rt - 5.0) && !inside(side, 1.5 * t, rt - 5.0), "{name}");
                        }
                        // zum Einhängen angehoben: der Haken kommt über die Leiste, unten stößt nichts an
                        let up = if rail == "step" { (1.6 * t).clamp(14.0, 26.0) } else { o.thick } + 2.0;
                        let rb = rt - s.rail - 0.5;
                        assert!((0..20).all(|k| !inside(side, 0.5 * t, rb - up + 0.2 * k as f64)), "{name}");
                        if let Some((i, b)) = s.text {
                            assert!((0..=30).all(|k| (0..=4).all(|j| inside(&s.pieces[i].area, b[0] + (b[2] - b[0]) * k as f64 / 30.0, b[1] + (b[3] - b[1]) * j as f64 / 4.0))), "{name}: {b:?}");
                        }
                        assert!(!s.thin);
                        // der Rundstab liegt unten auf Holz und kommt nach oben frei heraus, vor ihm steht Holz
                        assert_eq!(s.rod.is_some(), kind == "roll", "{name}");
                        if let Some((at, len)) = s.rod {
                            let q = [-at[1], at[2]];
                            assert!(len > s.size[0] && !inside(side, q[0], q[1]) && !inside(side, q[0], o.h - 0.5), "{name}");
                            assert!(inside(side, q[0], q[1] - o.hole / 2.0 - 2.0) && inside(side, q[0] + o.hole / 2.0 + 3.0, q[1]), "{name}");
                            // Rolle und Rückwand berühren sich nicht: 6 mm Luft
                            let back = s.pieces.iter().find(|p| p.name == "cltBack").unwrap().at[0].o[1];
                            assert!((back - at[1] - o.deep / 2.0 - t - 6.0).abs() < t + 1e-6, "{name}: {back} {at:?}");
                        }
                    }
                }
            }
        }
        assert!(holder(&Opts { h: 45.0, ..preset("drivers") }).is_err());
        assert!(holder(&Opts { cell: 40.0, ..preset("drills") }).is_err());
        assert!(holder(&Opts { lip: 200.0, ..preset("tray") }).is_err());
        assert!(holder(&Opts { tool: 16.0, ..preset("drivers") }).unwrap().thin);
    }
    /// von Hand: 6 Löcher Ø 14 mit 16 Holz: 6 · 30 + 16 + 2 · 9 = 214 breit
    #[test]
    fn sizes_by_hand() {
        let s = holder(&preset("drivers")).unwrap();
        assert!((s.size[0] - 214.0).abs() < 1e-9);
        // Wand, zwei Leisten 18 + 0,4 Luft, Steg 7,2, Rückwand 9, Boden 14 + 2 · 16
        assert!((s.size[1] - (18.4 + 7.2 + 9.0 + 46.0)).abs() < 1e-9, "{:?}", s.size);
        let b = span(&s.pieces[0].area);
        assert!((b[3] - b[1] - 120.0).abs() < 1e-6);
        // zwei Seiten, zwei Böden, Rückwand, zwei Leisten
        assert_eq!(s.pieces.iter().map(|p| p.at.len()).sum::<usize>(), 7);
        assert_eq!(holder(&Opts { rail: "french".into(), ..preset("tray") }).unwrap().pieces.iter().map(|p| p.at.len()).sum::<usize>(), 7);
    }

    #[test]
    #[ignore = "zeichnet alle Teile zum Anschauen"]
    fn draw() {
        let mut s = String::new();
        let mut y = 0.0;
        for (i, kind) in KINDS.iter().enumerate() {
            let mut x = 0.0;
            let mut high: f64 = 0.0;
            for q in holder(&Opts { rail: RAILS[i % 2].into(), ..preset(kind) }).unwrap().pieces {
                let b = span(&q.area);
                let d: String = q.area.iter().flatten().map(|r| format!("M{}Z", r.iter().map(|v| format!("{:.2},{:.2}", x + v[0] - b[0], y + b[3] - v[1])).collect::<Vec<_>>().join(" L"))).collect();
                s += &format!(r##"<path d="{d}" fill="#e7c793" fill-rule="evenodd" stroke="#333" stroke-width=".6"/>"##);
                x += b[2] - b[0] + 12.0;
                high = high.max(b[3] - b[1]);
            }
            y += high + 14.0;
        }
        std::fs::write("look.svg", format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-5 -5 1500 {}"><rect x="-5" y="-5" width="1500" height="{}" fill="white"/>{s}</svg>"##, y + 10.0, y + 10.0)).unwrap();
    }
}
