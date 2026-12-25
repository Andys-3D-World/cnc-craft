//! STECKTIERE: ein Körper von der Seite, quer dazu Beine, Ohren, Geweih oder Gesicht. Zwei Teile kreuzen sich immer so, dass jedes bis
//! zur Mitte geschlitzt ist: Der Körper sitzt von oben auf den Beinen, Kopfteile sitzen von oben auf dem Körper. Es hält ohne Kleber,
//! weil das Gewicht die Teile zusammendrückt. Welt: x zum Kopf, y nach hinten, z nach oben, das Tier steht auf z = 0.
use crate::animalshapes::{Animal, Cross, ANIMALS};
use crate::flatkit::{area_of, circle, cut, round_rect, slot, soften, span, thinnest, tidy, turned, XY};
use crate::kit::{Piece, Place};
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;
use crate::polyoffset::polygon_area;
use crate::seasonshapes::{smooth_half, smooth_loop, Ctrl};

/// kleinstes Stück Holz zwischen Schlitz und Rand
pub fn least_wood(t: f64) -> f64 {
    (0.5 * t).max(1.5)
}
/// ein Jungtier ist so groß wie dieser Teil des großen
pub const YOUNG: f64 = 0.6;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// größtes Maß des fertigen Tiers
    pub size: f64,
    /// so viele gleiche Tiere, dazu Jungtiere
    pub n: usize,
    pub young: usize,
    /// Gravuren wie Schnurrhaare und Flecken
    pub detail: bool,
    /// auf dem Körper steht ein Name: Linien an dieser Stelle fallen weg
    pub named: bool,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Zoo {
    pub pieces: Vec<Piece>,
    /// Nummer des Körpers in `pieces` und das Feld für den Namen
    pub text: Option<(usize, [f64; 4])>,
    /// ein großes Tier: lang, breit, hoch
    pub size: [f64; 3],
    /// auch die Jungtiere sind groß genug für dieses Material
    pub young_ok: bool,
}
pub fn animal(id: &str) -> &'static Animal {
    ANIMALS.iter().find(|a| a.id == id).unwrap_or(&ANIMALS[0])
}
pub const KINDS: [&str; ANIMALS.len()] = {
    let mut k = [""; ANIMALS.len()];
    let mut i = 0;
    while i < k.len() {
        k[i] = ANIMALS[i].id;
        i += 1;
    }
    k
};

fn ctrl(s: &str) -> Vec<Ctrl> {
    s.trim_end_matches('z')
        .split(';')
        .filter_map(|q| {
            let corner = q.trim_start().starts_with('k');
            let mut v = q.trim().trim_start_matches('k').split_whitespace().filter_map(|n| n.parse().ok());
            Some((v.next()?, v.next()?, corner))
        })
        .collect()
}
/// offene, weiche Linie durch die Punkte: hin und auf demselben Weg zurück wäre geschlossen, davon die erste Hälfte
fn open_line(c: &[Ctrl], seg: usize) -> Vec<XY> {
    let n = c.len();
    let mut l: Vec<Ctrl> = c.to_vec();
    l[0].2 = true;
    l[n - 1].2 = true;
    l.extend(c[1..n - 1].iter().rev());
    let mut p = smooth_loop(&l, seg);
    p.truncate((n - 1) * seg + 1);
    p
}
fn line(s: &str, u: f64, mirror: bool) -> ScoreLine {
    let (c, closed) = (ctrl(s), s.ends_with('z'));
    let p = if closed { smooth_loop(&c, 6) } else { open_line(&c, 8) };
    ScoreLine { closed, pts: p.iter().map(|q| [if mirror { -q[0] } else { q[0] } * u, q[1] * u]).collect() }
}
fn scaled(p: Vec<XY>, u: f64) -> Vec<XY> {
    p.into_iter().map(|q| [q[0] * u, q[1] * u]).collect()
}
/// Ecken runden. Das Versetzen des Randes kann bei einzelnen Maßen ein Stück verlieren: dann mit etwas anderem Radius
fn rounded(r: &[XY], inner: f64) -> Vec<XY> {
    let have = polygon_area(r).abs();
    for k in 0..6 {
        let d = 1.0 - 0.07 * k as f64;
        let q = tidy(soften(r, 0.6 * d, inner * (2.0 - d)));
        let b = [span(&area_of(r.to_vec())), span(&area_of(q.clone()))];
        // Rundungen nehmen und geben nur an Ecken etwas, größer als vorher wird die Form nie
        if (polygon_area(&q).abs() / have - 1.0).abs() < 0.12 && b[1][2] - b[1][0] > 0.9 * (b[0][2] - b[0][0]) {
            return q;
        }
    }
    r.to_vec()
}
fn seg(u: f64) -> usize {
    ((4.0 * u).ceil() as usize).clamp(6, 24)
}

/// wo die Gerade durch `at` in Richtung `e` im Umriss liegt: Anfang und Ende je Stück
fn inside_along(ring: &[XY], at: XY, e: XY) -> Vec<XY> {
    let n = ring.len();
    let mut s: Vec<f64> = (0..n)
        .filter_map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let side = |q: XY| (q[0] - at[0]) * e[1] - (q[1] - at[1]) * e[0];
            let (p, q) = (side(a), side(b));
            ((p > 1e-9) != (q > 1e-9)).then(|| { let k = p / (p - q); (a[0] + (b[0] - a[0]) * k - at[0]) * e[0] + (a[1] + (b[1] - a[1]) * k - at[1]) * e[1] })
        })
        .collect();
    s.sort_by(f64::total_cmp);
    s.chunks_exact(2).map(|c| [c[0], c[1]]).collect()
}
/// Schlitz der Breite 2·g um die Gerade durch `at`, von `mid` bis aus dem Umriss hinaus (`up`: in Richtung `e`)
fn notch(ring: &[XY], at: XY, a: f64, g: f64, mid: f64, up: bool, tool: f64) -> Multi {
    let (e, n) = ([a.sin(), a.cos()], [a.cos(), -a.sin()]);
    // der Rand kann schräg sein: an der weitesten Stelle der Breite ganz hinaus
    let end = (-4..=4)
        .filter_map(|i| {
            let d = g * i as f64 / 4.0;
            let r = inside_along(ring, [at[0] + n[0] * d, at[1] + n[1] * d], e);
            r.iter().find(|q| q[0] <= mid && mid <= q[1]).map(|q| if up { q[1] } else { -q[0] })
        })
        .fold(if up { mid } else { -mid }, f64::max);
    let r = if up { slot(-g, mid, g, end + 1.0, tool, [true, true, false, false]) } else { slot(-g, -end - 1.0, g, mid, tool, [false, false, true, true]) };
    area_of(turned(r, -a, at))
}
/// Überlappung zweier Teile auf ihrer gemeinsamen Geraden
fn shared(a: &[XY], b: &[XY]) -> Option<XY> {
    a.iter().flat_map(|p| b.iter().map(|q| [p[0].max(q[0]), p[1].min(q[1])])).max_by(|p, q| (p[1] - p[0]).total_cmp(&(q[1] - q[0]))).filter(|p| p[1] > p[0])
}

/// ein Tier im Maßstab `u`; Name des Teils `anmBody` zuerst
fn cross_cut(a: &Animal, u: f64, o: &Opts) -> Result<Vec<Piece>, String> {
    let (t, tool, g) = (o.t, o.tool, (o.t + o.play) / 2.0);
    let small = || "small".to_string();
    let smooth = |r: Vec<XY>| outline(r, u, tool);
    let body = smooth(smooth_loop(&ctrl(a.body), seg(u)));
    let mut cuts: Vec<Multi> = vec![];
    let hole = |e: [f64; 3]| area_of(circle([e[0] * u, e[1] * u], (e[2] * u).max(0.8).max(tool / 2.0 + 0.05)));
    cuts.extend(a.eye.map(hole));
    let mut out = vec![];
    for c in a.cross {
        let Cross { x, z, tilt, .. } = c;
        let (at, tilt) = ([x * u, z * u], tilt.to_radians());
        let ring = smooth(smooth_half(&ctrl(c.half), seg(u)));
        let r = shared(&inside_along(&body, at, [tilt.sin(), tilt.cos()]), &inside_along(&ring, [0.0, 0.0], [0.0, 1.0])).ok_or_else(small)?;
        if r[1] - r[0] < 2.0 * t {
            return Err(small());
        }
        let mid = (r[0] + r[1]) / 2.0;
        // die Beine sind unten: Der Körper ist von unten geschlitzt, Kopfteile kommen von oben
        let legs = matches!(c.name, "anmBack" | "anmFront");
        cuts.push(notch(&body, at, tilt, g, if legs { mid + o.play / 2.0 } else { mid - o.play / 2.0 }, !legs, tool));
        let mut q = vec![notch(&ring, [0.0, 0.0], 0.0, g, if legs { mid - o.play / 2.0 } else { mid + o.play / 2.0 }, legs, tool)];
        q.extend(c.eyes.iter().flat_map(|e| [hole(*e), hole([-e[0], e[1], e[2]])]));
        let half = t / 2.0;
        let mut p = Piece::new(c.name, cut(area_of(ring), &q)?, vec![Place { o: [at[0] - tilt.cos() * half, 0.0, at[1] + tilt.sin() * half], u: [0.0, 1.0, 0.0], v: [tilt.sin(), 0.0, tilt.cos()] }]);
        if o.detail {
            p.lines = c.lines.iter().flat_map(|l| [line(l, u, false), line(l, u, true)]).collect();
        }
        out.push(p);
    }
    if let Some(b) = &a.beside {
        // Beine auf zwei Stegen: Der Körper sitzt auf den Stegen, die Stege sitzen in den Beinen
        let far = (b.far * u).max(2.0 * t + 2.0);
        let (z, end) = (b.z.map(|z| z * u), far + t / 2.0 + (1.5 * t).max(4.0 * u));
        let mid = (z[0] + z[1]) / 2.0;
        if z[1] - z[0] < 2.0 * t {
            return Err(small());
        }
        let leg = smooth(smooth_loop(&ctrl(b.leg), seg(u)));
        let bar = round_rect(-end, z[0], end, z[1], 2.0f64.min(0.2 * (z[1] - z[0])));
        let mut q = vec![notch(&bar, [0.0, 0.0], 0.0, g, mid - o.play / 2.0, true, tool)];
        q.extend([-far, far].map(|y| notch(&bar, [y, 0.0], 0.0, g, mid + o.play / 2.0, false, tool)));
        cuts.extend(b.bars.map(|x| notch(&body, [x * u, 0.0], 0.0, g, mid + o.play / 2.0, false, tool)));
        let slots = b.bars.map(|x| notch(&leg, [x * u, 0.0], 0.0, g, mid - o.play / 2.0, true, tool));
        out.push(Piece::new("anmBar", cut(area_of(bar), &q)?, b.bars.map(|x| Place::side([x * u - t / 2.0, 0.0, 0.0])).to_vec()));
        out.push(Piece::new("anmLeg", cut(area_of(leg), &slots)?, [-far, far].map(|y| Place::front([0.0, y + t / 2.0, 0.0])).to_vec()));
    }
    let mut p = Piece::new("anmBody", cut(area_of(body), &cuts)?, vec![Place::front([0.0, t / 2.0, 0.0])]);
    if o.detail {
        let f = a.text.map(|v| v * u);
        p.lines = a.lines.iter().map(|l| line(l, u, false)).filter(|l| !o.named || !l.pts.iter().any(|q| q[0] > f[0] && q[0] < f[2] && q[1] > f[1] && q[1] < f[3])).collect();
    }
    out.insert(0, p);
    Ok(out)
}
/// wie `cross_cut`; ein Schlitz darf kein Teil zerschneiden und keinen dünnen Steg stehen lassen
fn build(a: &Animal, u: f64, o: &Opts) -> Result<Vec<Piece>, String> {
    let list = cross_cut(a, u, o)?;
    let need = least_wood(o.t);
    if list.iter().any(|p| p.area.len() != 1 || thinnest(&p.area).is_some_and(|w| w.0 < need)) {
        return Err("small".into());
    }
    Ok(list)
}
/// Ausmaße der Teile in der Welt: kleinster und größter Wert je Achse
pub fn extent(list: &[Piece], t: f64) -> [[f64; 2]; 3] {
    let mut r = [[f64::MAX, f64::MIN]; 3];
    for p in list {
        for a in &p.at {
            let n = a.n();
            for q in p.area.iter().flatten().flatten() {
                for s in [0.0, t] {
                    for (k, r) in r.iter_mut().enumerate() {
                        let v = a.o[k] + a.u[k] * q[0] + a.v[k] * q[1] + n[k] * s;
                        *r = [r[0].min(v), r[1].max(v)];
                    }
                }
            }
        }
    }
    r
}
/// größtes Maß in mm beim Maßstab `u`: Länge des Körpers oder Höhe mit allem, was darauf sitzt. Gemessen an den gerundeten Formen,
/// weil die Rundung lange Spitzen (Schwanz des T-Rex) etwas kürzt
fn reach(a: &Animal, u: f64, tool: f64) -> f64 {
    let b = span(&area_of(outline(smooth_loop(&ctrl(a.body), seg(u)), u, tool)));
    let top = |c: &Cross| c.z * u + span(&area_of(outline(smooth_half(&ctrl(c.half), seg(u)), u, tool)))[3] * c.tilt.to_radians().cos();
    (b[2] - b[0]).max(a.cross.iter().map(top).fold(b[3], f64::max))
}
/// Maßstab, bei dem das größte Maß stimmt
fn scale(a: &Animal, o: &Opts) -> f64 {
    // die Zeichnungen sind etwa 100 groß
    let near = o.size / 100.0;
    let near = near * o.size / reach(a, near, o.tool);
    near * o.size / reach(a, near, o.tool)
}
fn outline(r: Vec<XY>, u: f64, tool: f64) -> Vec<XY> {
    rounded(&scaled(r, u), 0.6f64.max(tool / 2.0))
}

pub fn zoo(o: &Opts) -> Result<Zoo, String> {
    let a = animal(&o.kind);
    let u = scale(a, o);
    let one = build(a, u, o)?;
    let e = extent(&one, o.t);
    let size = e.map(|q| q[1] - q[0]);
    let gap = (0.12 * o.size).max(15.0);
    let mut z = Zoo { size, young_ok: true, ..Default::default() };
    // die Tiere stehen nebeneinander, die Jungen davor
    let step = size[1] + gap;
    let herd = |list: Vec<Piece>, n: usize, first: [f64; 2], step: f64| -> Vec<Piece> {
        list.into_iter().map(|mut p| { p.at = (0..n).flat_map(|i| p.at.iter().map(move |q| q.plus([first[0], first[1] + i as f64 * step, 0.0])).collect::<Vec<_>>()).collect(); p }).collect()
    };
    z.pieces = herd(one, o.n.max(1), [0.0, 0.0], step);
    z.text = Some((0, { let (f, m) = (a.text.map(|v| v * u), o.t / 2.0 + 2.0); [f[0] + m, f[1], f[2] - m, f[3]] }));
    if o.young > 0 {
        match build(a, u * YOUNG, &Opts { named: false, ..o.clone() }) {
            Ok(list) => {
                let y = extent(&list, o.t).map(|q| q[1] - q[0]);
                z.pieces.extend(herd(list, o.young, [0.0, -(size[1] + y[1]) / 2.0 - gap - (o.young - 1) as f64 * (y[1] + 0.6 * gap)], y[1] + 0.6 * gap));
            }
            Err(_) => z.young_ok = false,
        }
    }
    Ok(z)
}
/// kleinste Größe für dieses Material (auf 5 mm), höchstens 1500
pub fn least_size(o: &Opts) -> f64 {
    let a = animal(&o.kind);
    let k = if o.young > 0 { YOUNG } else { 1.0 };
    let ok = |s: f64| build(a, k * scale(a, &Opts { size: s, ..o.clone() }), &Opts { detail: false, ..o.clone() }).is_ok();
    let (mut lo, mut hi) = (6.0, 300.0);
    if !ok(5.0 * hi) {
        return 1500.0;
    }
    while hi - lo > 1.0 {
        let m = ((lo + hi) / 2.0_f64).round();
        if ok(5.0 * m) { hi = m } else { lo = m }
    }
    5.0 * hi
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::material;
    use crate::kit::{clash, inside};

    fn opts(kind: &str) -> Opts {
        Opts { kind: kind.into(), size: animal(kind).size, n: 1, young: 0, detail: true, named: false, t: 4.0, play: 0.15, tool: 0.0 }
    }
    /// Schwerpunkt aller Teile (gleiches Material überall)
    fn weight(list: &[Piece], t: f64) -> [f64; 3] {
        let (mut sum, mut all) = ([0.0; 3], 0.0);
        for p in list {
            let (mut c, mut a) = ([0.0; 2], 0.0);
            for r in p.area.iter().flatten() {
                for w in r.windows(2) {
                    let k = (w[0][0] * w[1][1] - w[1][0] * w[0][1]) / 2.0;
                    a += k;
                    c = [c[0] + k * (w[0][0] + w[1][0]) / 3.0, c[1] + k * (w[0][1] + w[1][1]) / 3.0];
                }
            }
            for q in &p.at {
                let g = q.at(c[0] / a, c[1] / a, t / 2.0);
                sum = [0, 1, 2].map(|k| sum[k] + g[k] * a.abs());
                all += a.abs();
            }
        }
        sum.map(|v| v / all)
    }
    #[test]
    fn every_animal_fits_together_and_holds() {
        for id in KINDS {
            for (size, t, tool, play) in [(animal(id).size, 4.0, 0.0, 0.0), (animal(id).size, 3.0, 0.0, 0.2), (400.0, 6.0, 3.0, 0.2), (600.0, 12.0, 6.0, 0.3)] {
                let name = format!("{id} {size} {t} {tool}");
                let o = Opts { size, t, tool, play, ..opts(id) };
                let z = zoo(&o).unwrap_or_else(|e| panic!("{name}: {e}, mindestens {}", least_size(&o)));
                assert_eq!(clash(&z.pieces, t, 0.03), None, "{name}");
                // das größte Maß ist, was eingestellt ist; das Tier steht auf dem Boden
                assert!((z.size[0].max(z.size[2]) / size - 1.0).abs() < 0.02, "{name}: {:?}", z.size);
                assert!(extent(&z.pieces, t)[2][0].abs() < 0.02, "{name}: {:?}", extent(&z.pieces, t));
                assert!(z.pieces.iter().all(|p| p.area.len() == 1 && material(&p.area) > 0.0), "{name}");
            }
        }
    }
    /// Der Schwerpunkt liegt zwischen den Füßen, und zur Seite kippt das Tier erst ab gut 8°
    #[test]
    fn every_animal_stands() {
        for id in KINDS {
            for (size, t) in [(animal(id).size, 4.0), (400.0, 6.0)] {
                let z = zoo(&Opts { size, t, ..opts(id) }).unwrap();
                // das eingestellte Maß ist auch das fertige
                let big = z.size[0].max(z.size[2]);
                assert!((big - size).abs() < 0.4 + 0.004 * size, "{id}: {big} statt {size}");
                let g = weight(&z.pieces, t);
                let mut f = [[f64::MAX, f64::MIN]; 2];
                for p in &z.pieces {
                    for a in &p.at {
                        for q in p.area.iter().flatten().flatten() {
                            for s in [0.0, t] {
                                let w = a.at(q[0], q[1], s);
                                if w[2] < 0.3 {
                                    f = [[f[0][0].min(w[0]), f[0][1].max(w[0])], [f[1][0].min(w[1]), f[1][1].max(w[1])]];
                                }
                            }
                        }
                    }
                }
                let (back, front) = (g[0] - f[0][0], f[0][1] - g[0]);
                let side = (f[1][1].min(-f[1][0]) / g[2]).atan().to_degrees();
                println!("{id} {size}: hinten {:.0} vorn {:.0} mm, seitlich {side:.0}°", back, front);
                assert!(back.min(front) > 0.04 * size && g[1].abs() < 0.01, "{id}: {g:?} {f:?}");
                assert!(side > 8.0, "{id}: {side}");
            }
        }
    }
    /// alle Linien liegen im Holz, das Feld für den Namen auch, und ein Name ersetzt die Linien darunter
    #[test]
    fn engraving_stays_on_the_wood() {
        for id in KINDS {
            for (size, t, tool) in [(animal(id).size, 4.0, 0.0), (500.0, 9.0, 4.0)] {
                let o = Opts { size, t, tool, young: 1, ..opts(id) };
                let z = zoo(&o).unwrap();
                for p in &z.pieces {
                    for q in p.lines.iter().flat_map(|l| &l.pts) {
                        assert!(inside(&p.area, q[0], q[1]), "{id} {} {size}: {q:?} im Maßstab {:?}", p.name, q.map(|v| v * 100.0 / size));
                    }
                }
                let (i, f) = z.text.unwrap();
                assert_eq!(z.pieces[i].name, "anmBody");
                assert!(f[2] - f[0] > 0.1 * size && f[3] - f[1] > 0.03 * size, "{id}: {f:?}");
                for k in 0..=200 {
                    let p = [f[0] + (f[2] - f[0]) * (k % 21) as f64 / 20.0, f[1] + (f[3] - f[1]) * (k / 21) as f64 / 9.0];
                    assert!(inside(&z.pieces[i].area, p[0], p[1]), "{id} {size}: Name bei {:?}", p.map(|v| v * 100.0 / size));
                }
                let n = zoo(&Opts { named: true, ..o.clone() }).unwrap();
                assert!(!n.pieces[0].lines.iter().flat_map(|l| &l.pts).any(|q| q[0] > f[0] && q[0] < f[2] && q[1] > f[1] && q[1] < f[3]), "{id}");
                assert!(zoo(&Opts { detail: false, ..o }).unwrap().pieces.iter().all(|p| p.lines.is_empty()));
            }
        }
    }
    #[test]
    fn a_herd_stands_side_by_side_and_too_small_is_noticed() {
        for id in ["elephant", "trex", "reindeer"] {
            let o = Opts { n: 3, young: 2, ..opts(id) };
            let z = zoo(&o).unwrap();
            assert!(z.young_ok);
            let one = zoo(&opts(id)).unwrap();
            let count = |z: &Zoo| z.pieces.iter().map(|p| p.at.len()).sum::<usize>();
            assert_eq!(count(&z), 5 * count(&one), "{id}");
            assert_eq!(clash(&z.pieces, o.t, 0.03), None, "{id}");
        }
        for id in KINDS {
            let o = opts(id);
            let s = least_size(&o);
            println!("{id}: ab {s} mm bei 4 mm, mit Jungtier ab {}", least_size(&Opts { young: 1, ..o.clone() }));
            assert!(s < o.size, "{id}: {s}");
            assert!(zoo(&Opts { size: s, ..o.clone() }).is_ok() && zoo(&Opts { size: s - 5.0, ..o.clone() }).is_err(), "{id} {s}");
        }
        // zu klein für ein Jungtier: das große kommt trotzdem
        let z = zoo(&Opts { size: 80.0, t: 3.0, young: 1, ..opts("rabbit") }).unwrap();
        assert!(!z.young_ok && z.pieces.iter().all(|p| p.at.len() == 1));
    }
}
