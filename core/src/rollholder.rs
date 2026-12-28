//! ROLLENHALTER für Klebeband, Geschenkband und Garn: zwei Seiten, dazwischen Rundhölzer, auf denen sich die Rollen drehen.
//! „steps" steht auf dem Tisch, jede Reihe höher und weiter hinten; „wall" hängt an der Wand, die Reihen liegen übereinander,
//! „kitchen" ist dasselbe mit den Maßen einer Küchenrolle. „upright": Fuß mit stehendem Rundholz, `rows` Rollen übereinander.
//! Welt: x nach rechts, y nach hinten, z nach oben; die Mitte ist x = 0, vorn ist y = 0.
use crate::flatkit::{area_of, circle, rect, round_rect, soften, tidy, union, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::polyclip::Multi;

pub const KINDS: [&str; 4] = ["steps", "wall", "kitchen", "upright"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub rows: usize,
    /// Platz zwischen den Seiten; „upright": Höhe aller Rollen übereinander
    pub w: f64,
    /// Rolle: Ø außen und Ø des Lochs
    pub dia: f64,
    pub core: f64,
    /// Rundholz
    pub rod: f64,
    /// Luft zwischen zwei Rollen
    pub air: f64,
    /// Wand: Schraube (Ø des Kopfs) für die Schlüssellöcher
    pub head: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Holder {
    pub pieces: Vec<Piece>,
    /// Teil und Feld für den Text
    pub text: Option<(usize, [f64; 4])>,
    /// Mitte jedes Rundholzes (y, z) und seine Länge
    pub rods: Vec<XY>,
    pub rod_len: f64,
    pub size: V3,
}
impl Holder {
    /// Mitte der Rolle: sie hängt mit dem Loch auf dem Rundholz
    pub fn roll(o: &Opts, rod: XY) -> XY {
        [rod[0], rod[1] - (o.core - o.rod) / 2.0]
    }
}

/// so steil steigen die Reihen auf dem Tisch
const RISE: f64 = 40.0;
/// Spiel des Rundholzes in der Kerbe
const LOOSE: f64 = 0.6;

fn small<T>() -> Result<T, String> {
    Err("small".into())
}
/// Wand vor und über dem Rundholz
fn wood(t: f64) -> f64 {
    (1.3 * t).max(7.0)
}

pub fn holder(o: &Opts) -> Result<Holder, String> {
    if o.core < o.rod + 0.5 || o.dia < o.core + 4.0 || o.w < 40.0 || o.rows < 1 {
        return small();
    }
    match o.kind.as_str() {
        "wall" | "kitchen" => wall(o),
        "upright" => upright(o),
        _ => stepped(o),
    }
}
/// Fuß aus zwei Scheiben, das Rundholz steckt in der oberen und in den beiden kleinen Scheiben des Knaufs
fn upright(o: &Opts) -> Result<Holder, String> {
    let (t, r) = (o.t, o.dia / 2.0 + o.air + 3.0);
    let bore = area_of(circle([0.0; 2], o.rod / 2.0));
    // der Knauf geht durch das Loch der Rolle, darunter bleibt überall Holz um den Stab
    let knob = (0.5 * o.core - 1.5).min(0.5 * o.rod + 12.0);
    if knob < 0.5 * o.rod + 2.5 || o.w < 40.0 {
        return small();
    }
    let disc = |r: f64| area_of(circle([0.0; 2], r));
    let stick = o.w + 6.0;
    let top = 2.0 * t + stick;
    let pieces = vec![
        Piece::new("rolFoot", plate(disc(r), std::slice::from_ref(&bore))?, vec![Place::flat([0.0, 0.0, t])]),
        Piece::new("rolBase", disc(r), vec![Place::flat([0.0; 3])]),
        Piece::new("rolKnob", plate(disc(knob), &[bore])?, vec![Place::flat([0.0, 0.0, top]), Place::flat([0.0, 0.0, top + t])]),
    ];
    // Name auf dem Rand gibt es nicht, dort steht die Rolle
    Ok(Holder { pieces, text: None, rods: vec![], rod_len: 3.0 * t + stick, size: [2.0 * r, 2.0 * r, top + 2.0 * t] })
}
/// Seitenwand rechts und links: dieselbe Platte, y nach hinten
fn sides(o: &Opts) -> Vec<Place> {
    vec![Place::side([-o.w / 2.0 - o.t, 0.0, 0.0]), Place::side([o.w / 2.0, 0.0, 0.0])]
}
/// Platte zwischen den Seiten mit Zapfen links und rechts, die Mitte ist x = 0
fn between(o: &Opts, h: f64, at: &[XY]) -> Result<Multi, String> {
    let r = o.w / 2.0;
    let mut q = tenons([r, 0.0], [r, h], at, o.t);
    q.extend(tenons([-r, h], [-r, 0.0], &at.iter().map(|q| [h - q[1], h - q[0]]).collect::<Vec<_>>(), o.t));
    with_tenons(rect(-r, 0.0, r, h), &q, o.tool)
}
fn rod_len(o: &Opts) -> f64 {
    o.w + 2.0 * o.t + 8.0
}

fn stepped(o: &Opts) -> Result<Holder, String> {
    let (t, tool, r) = (o.t, o.tool, o.dia / 2.0);
    let (s, c) = RISE.to_radians().sin_cos();
    let pitch = o.dia + o.air;
    let rail = (0.36 * o.dia).clamp(20.0, 45.0);
    // Boden über dem Tisch: die Seiten sind die Füße; die Rolle hängt tiefer als das Rundholz
    let edge = (0.8 * t).max(5.0);
    let foot = 3.0 + edge;
    let y0 = edge + t + o.air + r;
    let z0 = foot + t + o.air + r + (o.core - o.rod) / 2.0;
    let rods: Vec<XY> = (0..o.rows).map(|i| [y0 + i as f64 * pitch * c, z0 + i as f64 * pitch * s]).collect();
    let last = rods[o.rows - 1];
    let d = last[0] + r + o.air + t + edge;
    let up = o.rod / 2.0 + wood(t);
    let top = last[1] + up;
    // Umriss: eine Treppe, jedes Rundholz hat vorn und hinten gleich viel Holz
    let web = (o.rod + LOOSE) / 2.0;
    let front = web + wood(t);
    let mut ring = vec![[0.0, 0.0], [d, 0.0], [d, top]];
    for (i, q) in rods.iter().enumerate().rev() {
        let below = if i > 0 { rods[i - 1][1] + up } else { foot + rail + edge };
        ring.push([q[0] - front, q[1] + up]);
        ring.push([q[0] - front, below.min(q[1] + up)]);
    }
    ring.push([0.0, foot + rail + edge]);
    let ring = tidy(soften(&ring, 5.0f64.min(wood(t) * 0.7), 6.0));
    // unten ein flacher Bogen: vier Füße stehen auch auf einem krummen Tisch
    let arch = rect(22.0, -5.0, d - 22.0, 3.0);
    let mut holes: Vec<Multi> = if d > 80.0 { vec![arch] } else { vec![] };
    for q in &rods {
        // Kerbe von oben: der Zug nach vorn hebt das Rundholz nicht heraus
        holes.push(area_of(circle(*q, web.max(tool / 2.0))));
        holes.push(rect(q[0] - web, q[1], q[0] + web, q[1] + up + o.dia));
    }
    let floor_y = [edge + t, d - edge - t];
    let deep = floor_y[1] - floor_y[0];
    let back = (top - foot - 10.0).min(last[1] - foot);
    let (fr, bk, fl) = (tabs(rail, 60.0, t), tabs(back, 60.0, t), tabs(deep, 60.0, t));
    holes.extend(mortises([edge + t / 2.0, foot], true, &fr, t, o.play, tool));
    holes.extend(mortises([d - edge - t / 2.0, foot], true, &bk, t, o.play, tool));
    holes.extend(mortises([floor_y[0], foot + t / 2.0], false, &fl, t, o.play, tool));
    let side = clean(plate(area_of(ring), &holes)?)?;
    // der Boden stößt vorn und hinten an die stehenden Platten
    let pieces = vec![
        Piece::new("rolSide", side, sides(o)),
        Piece::new("rolFront", between(o, rail, &fr)?, vec![Place::front([0.0, edge + t, foot])]),
        Piece::new("rolBack", between(o, back, &bk)?, vec![Place::front([0.0, d - edge, foot])]),
        Piece::new("rolFloor", between(o, deep, &fl)?, vec![Place::flat([0.0, floor_y[0], foot])]),
    ];
    let k = o.w / 2.0 - 8.0;
    Ok(Holder { pieces, text: Some((1, [-k, 4.0, k, rail - 4.0])), rods, rod_len: rod_len(o), size: [o.w + 2.0 * t, d, top] })
}
/// durch die offenen Kerben entstehen nie lose Stücke; das größte zählt
fn clean(m: Multi) -> Result<Multi, String> {
    if m.len() == 1 { Ok(m) } else { small() }
}

fn wall(o: &Opts) -> Result<Holder, String> {
    let (t, tool, r) = (o.t, o.tool, o.dia / 2.0);
    let pitch = (o.dia + o.air).max(2.6 * o.rod + 2.0 * wood(t));
    // unten eine Ablage, die Rückwand liegt an der Wand an: y = d − t … d
    let edge = (0.8 * t).max(5.0);
    let web = (o.rod + LOOSE) / 2.0;
    let front = web + wood(t);
    let d = front + r + o.air + t;
    let y0 = front;
    let z0 = edge + t + o.air + r + (o.core - o.rod) / 2.0;
    let rods: Vec<XY> = (0..o.rows).map(|i| [y0, z0 + i as f64 * pitch]).collect();
    let last = rods[o.rows - 1];
    // Kerbe: von vorn hinein, dann nach unten; so weit liegt der Eingang höher
    let drop = 1.25 * o.rod;
    let sh = last[1] + drop + web + wood(t);
    let head = (0.3 * o.dia).clamp(24.0, 50.0);
    // die Rückwand ist so breit wie das Ganze: die Seiten stecken von vorn darin
    let ring = tidy(soften(&[[0.0, 0.0], [d - t, 0.0], [d - t, sh], [0.0, sh]], 6.0f64.min(d / 4.0), 0.0));
    let ring = union(area_of(ring), &[rect(d - t - 10.0, 0.0, d - t, sh)])?;
    let up = tabs(sh, 80.0, t);
    let body = with_tenons(ring, &tenons([d - t, 0.0], [d - t, sh], &up, t), tool)?;
    let mut holes: Vec<Multi> = vec![];
    for q in &rods {
        let hi = [q[0], q[1] + drop];
        holes.push(area_of(circle(*q, web)));
        holes.push(area_of(circle(hi, web)));
        holes.push(rect(q[0] - web, q[1], q[0] + web, hi[1]));
        holes.push(rect(-5.0, hi[1] - web, hi[0], hi[1] + web));
    }
    let deep = d - t;
    let fl = tabs(deep, 60.0, t);
    holes.extend(mortises([0.0, edge + t / 2.0], false, &fl, t, o.play, tool));
    let side = clean(plate(body, &holes)?)?;
    let w = o.w + 2.0 * t + 2.0 * edge;
    let h = sh + head;
    let mut slots = vec![];
    for x in [-o.w / 2.0 - t / 2.0, o.w / 2.0 + t / 2.0] {
        slots.extend(mortises([x, 0.0], true, &up, t, o.play, tool));
    }
    // die Ablage steckt auch in der Rückwand
    let bl = tabs(o.w, 70.0, t);
    slots.extend(mortises([-o.w / 2.0, edge + t / 2.0], false, &bl, t, o.play, tool));
    // Schlüssellöcher: unten geht der Kopf durch, oben hängt der Hals
    let (big, neck) = ((o.head + 1.0) / 2.0, (0.55 * o.head).max(tool) / 2.0);
    let kx = w / 2.0 - edge - big - 4.0;
    let kz = sh + head / 2.0 - 0.5 * big;
    if kx < 2.0 * big + 4.0 || head < 4.0 * big {
        return small();
    }
    for x in [-kx, kx] {
        slots.push(union(area_of(circle([x, kz], big)), &[rect(x - neck, kz, x + neck, kz + big + neck), area_of(circle([x, kz + big + neck], neck))])?);
    }
    let back = plate(area_of(round_rect(-w / 2.0, 0.0, w / 2.0, h, 10.0)), &slots)?;
    let floor = between(o, deep, &fl)?;
    let floor = with_tenons(floor, &tenons([o.w / 2.0, deep], [-o.w / 2.0, deep], &bl.iter().map(|q| [o.w - q[1], o.w - q[0]]).collect::<Vec<_>>(), t), tool)?;
    let pieces = vec![
        Piece::new("rolSide", side, sides(o)),
        Piece::new("rolBack", back, vec![Place::front([0.0, d, 0.0])]),
        Piece::new("rolFloor", floor, vec![Place::flat([0.0, 0.0, edge])]),
    ];
    let k = kx - big - 6.0;
    Ok(Holder { pieces, text: Some((1, [-k, sh + 4.0, k, h - 5.0])), rods, rod_len: rod_len(o), size: [w, d, h] })
}

/// Vorlage
pub fn defaults(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), rows: 3, w: 200.0, dia: 60.0, core: 26.0, rod: 12.0, air: 5.0, head: 8.0, t: 5.0, play: 0.1, tool: 0.0 };
    match kind {
        "kitchen" => Opts { rows: 1, w: 240.0, dia: 130.0, core: 40.0, rod: 25.0, ..o },
        "upright" => Opts { rows: 1, w: 230.0, dia: 130.0, core: 40.0, rod: 20.0, ..o },
        _ => o,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::{clash, inside};

    #[test]
    fn every_holder_goes_together_and_the_rolls_turn() {
        for kind in ["steps", "wall", "kitchen"] {
            for (rows, dia, core, rod, t, tool) in [(3, 60.0, 26.0, 12.0, 5.0, 0.0), (1, 130.0, 76.0, 20.0, 6.0, 3.0), (5, 45.0, 25.4, 8.0, 3.0, 0.0), (2, 130.0, 76.0, 20.0, 18.0, 6.0), (6, 30.0, 10.0, 6.0, 4.0, 3.0), (4, 200.0, 30.0, 15.0, 9.0, 3.0)] {
                let o = Opts { rows, dia, core, rod, t, tool, ..defaults(kind) };
                let name = format!("{kind} {rows} {dia} {t} {tool}");
                let s = holder(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                for p in &s.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                    assert!(th.0 > (0.5 * t).min(3.0), "{name} {}: {th:?}", p.name);
                }
                let (i, q) = s.text.unwrap();
                assert!((0..=20).all(|k| (0..=5).all(|j| inside(&s.pieces[i].area, q[0] + (q[2] - q[0]) * k as f64 / 20.0, q[1] + (q[3] - q[1]) * j as f64 / 5.0))), "{name}: {q:?}");
                // die Rollen berühren weder einander noch eine Platte zwischen den Seiten
                let rolls: Vec<XY> = s.rods.iter().map(|q| Holder::roll(&o, *q)).collect();
                for (i, a) in rolls.iter().enumerate() {
                    assert!(rolls[..i].iter().all(|b| (a[0] - b[0]).hypot(a[1] - b[1]) >= dia + o.air - 1e-6), "{name}");
                    for p in s.pieces.iter().filter(|p| p.name != "rolSide") {
                        for at in &p.at {
                            for ring in p.area.iter().flatten() {
                                for q in ring {
                                    for s in [0.0, t] {
                                        let v = at.at(q[0], q[1], s);
                                        assert!((v[1] - a[0]).hypot(v[2] - a[1]) >= dia / 2.0 + o.air - 0.01, "{name}: roll {i} touches {} at {v:?}", p.name);
                                    }
                                }
                            }
                        }
                    }
                    // das Rundholz liegt auf: darunter Holz, darüber frei
                    let side = &s.pieces[0].area;
                    let q = s.rods[i];
                    assert!(!inside(side, q[0], q[1]) && inside(side, q[0], q[1] - rod / 2.0 - 1.0), "{name}");
                    assert!(!inside(side, q[0], q[1] + rod), "{name}");
                    if kind != "steps" {
                        // vor dem Rundholz steht Holz, der Eingang liegt höher
                        assert!(inside(side, q[0] - rod / 2.0 - 2.0, q[1]) && !inside(side, 0.5, q[1] + 1.25 * rod), "{name}");
                    }
                }
                // steht: der Schwerpunkt der Rollen liegt über dem Boden
                let mid = rolls.iter().map(|q| q[0]).sum::<f64>() / rolls.len() as f64;
                assert!(kind != "steps" || mid > 0.25 * s.size[1] && mid < 0.75 * s.size[1], "{name}");
                assert!(s.rod_len > o.w + 2.0 * t);
            }
        }
        assert!(holder(&Opts { core: 12.0, ..defaults("steps") }).is_err());
        assert!(holder(&Opts { dia: 28.0, ..defaults("steps") }).is_err());
        assert!(holder(&Opts { head: 20.0, ..defaults("wall") }).is_err());
    }

    /// von Hand: Küchenrolle 230 hoch, Platten 5: Fuß 10, 6 Luft, Knauf 10, der Stab steckt 5 im Fuß
    #[test]
    fn an_upright_holder() {
        for (w, dia, core, rod, t) in [(230.0, 130.0, 40.0, 20.0, 5.0), (400.0, 110.0, 38.0, 12.0, 3.0), (120.0, 60.0, 26.0, 18.0, 9.0)] {
            let o = Opts { w, dia, core, rod, t, ..defaults("upright") };
            let s = holder(&o).unwrap();
            assert_eq!(clash(&s.pieces, t, 0.03), None);
            assert!((s.rod_len - (w + 6.0 + 3.0 * t)).abs() < 1e-9 && (s.size[2] - (w + 6.0 + 4.0 * t)).abs() < 1e-9);
            // die Rolle geht über den Knauf, der Fuß steht rundum vor
            let b = crate::flatkit::span(&s.pieces[2].area);
            assert!(b[2] - b[0] < core - 2.0 && s.size[0] > dia + 6.0 && thinnest(&s.pieces[2].area).unwrap().0 > 2.4);
        }
        assert!(holder(&Opts { rod: 36.0, ..defaults("upright") }).is_err());
    }

    /// von Hand: Rolle 60, Loch 26, Rundholz 12, Luft 5, Platten 5 mm
    #[test]
    fn heights_by_hand() {
        let s = holder(&defaults("steps")).unwrap();
        // Boden bei 8, darauf 5 mm Platte und 5 mm Luft: Rollenmitte bei 48, das Rundholz 7 mm höher
        assert!((s.rods[0][1] - 55.0).abs() < 1e-9 && (s.rods[0][0] - 45.0).abs() < 1e-9, "{:?}", s.rods);
        assert_eq!(s.rod_len, 218.0);
        let w = holder(&defaults("wall")).unwrap();
        assert!((w.rods[1][1] - w.rods[0][1] - 65.0).abs() < 1e-9);
    }
}
