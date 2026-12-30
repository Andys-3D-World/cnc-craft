//! NAPFSTÄNDER für Futter und Wasser: eine Platte mit Löchern, in denen die Näpfe an ihrem Rand hängen.
//! * „low" und „high": zwei Seiten, vorn und hinten eine Leiste; ein hoher Ständer bekommt unten noch eine Strebe.
//! * „round": eine runde Platte für einen Napf auf zwei Bügeln, die sich unter dem Napf kreuzen.
//! Welt: x nach rechts, y nach hinten, z nach oben; die Mitte der Platte ist x = 0, y = 0.
use crate::contours::{join, ALL};
use crate::flatkit::{area_of, circle, cut, rect, round_rect, soften, tidy, tidy_by, union, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::polyclip::Multi;

pub const KINDS: [&str; 3] = ["low", "high", "round"];
pub const TOPS: [&str; 2] = ["plain", "bone"];
pub const MOTIFS: [&str; ALL.len() + 2] = join(&["paw", "bone", "none"], &["bunny"]);

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub n: usize,
    /// Ø des Napfs unter seinem Rand (das Loch) und wie tief er hängt
    pub hole: f64,
    pub deep: f64,
    /// ganze Höhe, Holz um die Löcher, Abstand zwischen zwei Löchern
    pub h: f64,
    pub rim: f64,
    pub gap: f64,
    pub top: String,
    pub motif: String,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Stand {
    pub pieces: Vec<Piece>,
    /// Teil und Feld für den Namen
    pub text: Option<(usize, [f64; 4])>,
    /// Mitte jedes Napfs
    pub bowls: Vec<XY>,
    pub size: V3,
    /// so viel Luft bleibt unter dem Napf (negativ: er stößt an)
    pub air: f64,
    /// das Motiv passt nicht oder der Fräser passt nicht hinein
    pub no_motif: bool,
}

fn small<T>() -> Result<T, String> {
    Err("small".into())
}
/// Motiv mit der größten Ausdehnung `s`, die Mitte bei `at`
pub fn motif(id: &str, at: XY, s: f64) -> Multi {
    let e = |x: f64, y: f64, rx: f64, ry: f64, rot: f64| area_of(crate::seasonshapes::ellipse(at[0] + x * s, at[1] + y * s, rx * s, ry * s, rot, 48));
    match id {
        "paw" => {
            // Ballen aus drei Kreisen, darüber vier Zehen
            let pad = union(e(0.0, -0.15, 0.2, 0.17, 0.0), &[e(-0.14, -0.24, 0.13, 0.12, 0.0), e(0.14, -0.24, 0.13, 0.12, 0.0)]).unwrap_or_default();
            let ring = pad.first().and_then(|p| p.first()).cloned().unwrap_or_default();
            let mut m = area_of(tidy(soften(&ring, 0.0, 0.12 * s)));
            for (x, y, r) in [(0.36, 0.05, -0.45), (0.14, 0.27, -0.12)] {
                m.extend(e(-x, y, 0.09, 0.135, -r));
                m.extend(e(x, y, 0.09, 0.135, r));
            }
            m
        }
        "bone" => bone(at, s, 0.42 * s, 0.2 * s, 0.122 * s),
        _ => crate::boxpattern::tile(id).map(|t| area_of(tidy(soften(&crate::motifs::put(&t, at, s, 0.0), 0.0, (0.025 * s).max(0.6))))).unwrap_or_default(),
    }
}
/// Knochen `w` × `h`: ein Steg, `bar` hoch, und an jedem Ende zwei Kugeln mit dem Halbmesser `r`
fn bone(at: XY, w: f64, h: f64, bar: f64, r: f64) -> Multi {
    let ball = |x: f64, y: f64| area_of(circle([at[0] + x * (w / 2.0 - r), at[1] + y * (h / 2.0 - r)], r));
    let bar = rect(at[0] - w / 2.0 + r, at[1] - bar / 2.0, at[0] + w / 2.0 - r, at[1] + bar / 2.0);
    let m = union(bar, &[ball(-1.0, 1.0), ball(-1.0, -1.0), ball(1.0, 1.0), ball(1.0, -1.0)]).unwrap_or_default();
    let ring = m.first().and_then(|p| p.first()).cloned().unwrap_or_default();
    // die Platte ist groß, da bleiben beim Abrunden auch etwas größere Haken übrig
    area_of(tidy_by(soften(&ring, 0.0, 0.3 * r), 0.6))
}
/// schmalste Stelle eines Motivs der Größe 1, dort muss der Fräser hindurch
fn slim(id: &str) -> f64 {
    match id {
        "paw" => 0.18,
        "bone" => 0.2,
        "fish" => 0.12,
        _ => 0.3,
    }
}

pub fn stand(o: &Opts) -> Result<Stand, String> {
    // Seiten und Leisten stehen unter der Platte zwischen ihrem Rand und dem Napf
    let over = ((o.rim - o.t) / 2.0).min(14.0);
    if over < 4.0 || o.hole < 30.0 || o.gap < 6.0 || o.h < o.t + 25.0 {
        return small();
    }
    if o.kind == "round" { round(o, over) } else { table(o, over) }
}

fn table(o: &Opts, over: f64) -> Result<Stand, String> {
    let (t, tool, n) = (o.t, o.tool, o.n.max(1));
    let (w, d) = (n as f64 * o.hole + (n - 1) as f64 * o.gap + 2.0 * o.rim, o.hole + 2.0 * o.rim);
    let bowls: Vec<XY> = (0..n).map(|i| [-w / 2.0 + o.rim + o.hole / 2.0 + i as f64 * (o.hole + o.gap), 0.0]).collect();
    let high = o.h - t;
    // --- Seiten: unten ein Bogen, vier Füße stehen auch auf einem krummen Boden
    let deep = d - 2.0 * over;
    let foot = (0.18 * deep).max(2.5 * t);
    let arch = (0.16 * high).clamp(6.0, 45.0);
    if deep - 2.0 * foot < 20.0 {
        return small();
    }
    let mut ring = vec![[-deep / 2.0, 0.0], [-deep / 2.0 + foot, 0.0]];
    ring.extend((0..=24).map(|i| std::f64::consts::PI * (1.0 - i as f64 / 24.0)).map(|a| [(deep / 2.0 - foot) * a.cos(), arch * a.sin()]).skip(1));
    ring.extend([[deep / 2.0, 0.0], [deep / 2.0, high], [-deep / 2.0, high]]);
    ring.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9);
    let up = tabs(deep, 90.0, t);
    let side = with_tenons(area_of(ring), &tenons([deep / 2.0, high], [-deep / 2.0, high], &up, t), tool)?;
    // --- Leisten vorn und hinten, bündig unter der Platte
    let inner = w - 2.0 * over - 2.0 * t;
    let rail = (0.42 * high).min(90.0).max(3.0 * t).min(high - arch);
    let rt = tabs(rail, 60.0, t);
    let between = |l: f64, h: f64, at: &[XY]| -> Result<Multi, String> {
        let r = l / 2.0;
        let mut q = tenons([r, 0.0], [r, h], at, t);
        q.extend(tenons([-r, h], [-r, 0.0], at, t));
        with_tenons(rect(-r, 0.0, r, h), &q, tool)
    };
    let mut holes = vec![];
    let setback = 0.6 * t + 2.0;
    let y = deep / 2.0 - setback - t / 2.0;
    for s in [-1.0, 1.0] {
        holes.extend(mortises([s * y, high - rail], true, &rt, t, o.play, tool));
    }
    // ein hoher Ständer wackelt sonst: Strebe in der Mitte über dem Bogen
    let low = high - rail - arch;
    let strut = (low > 90.0).then(|| (0.22 * high).clamp(35.0, 80.0));
    let st = strut.map(|h| tabs(h, 60.0, t));
    let z = arch + 0.12 * high;
    if let Some(st) = &st {
        holes.extend(mortises([0.0, z], true, st, t, o.play, tool));
    }
    let mut out = Stand { bowls, size: [w, d, o.h], air: o.h - o.deep, ..Default::default() };
    // Motiv in den Seiten: zwischen Strebe und Oberkante, sonst über dem Bogen, seitlich neben den Zapfen der Leisten
    let field = [-(y - t / 2.0 - 0.8 * t - 3.0), strut.map_or(arch, |h| z + h) + 1.2 * t + 3.0, y - t / 2.0 - 0.8 * t - 3.0, high - 1.2 * t - 3.0];
    let side = open_motif(o, side, field, &mut out)?;
    let side = plate(side, &holes)?;
    // --- Platte
    let mut slots: Vec<Multi> = out.bowls.iter().map(|c| area_of(circle(*c, o.hole / 2.0))).collect();
    let x = w / 2.0 - over - t / 2.0;
    for s in [-1.0, 1.0] {
        slots.extend(mortises([s * x, -deep / 2.0], true, &up, t, o.play, tool));
    }
    let body = if o.top == "bone" { bone([0.0; 2], w + 0.68 * d, 1.2 * d, d, 0.32 * d) } else { area_of(round_rect(-w / 2.0, -d / 2.0, w / 2.0, d / 2.0, (0.16 * d).min(40.0))) };
    if o.top == "bone" {
        (out.size[0], out.size[1]) = (w + 0.68 * d, 1.2 * d);
    }
    let top = plate(body, &slots)?;
    let r = between(inner, rail, &rt)?;
    out.pieces.insert(0, Piece::new("bwlTop", top, vec![Place::flat([0.0, 0.0, high])]));
    out.pieces.push(Piece::new("bwlSide", side, vec![Place::side([-x - t / 2.0, 0.0, 0.0]), Place::side([x - t / 2.0, 0.0, 0.0])]));
    // vorn mit Namen, hinten ohne
    out.pieces.push(Piece::new("bwlFront", r.clone(), vec![Place::front([0.0, -y + t / 2.0, high - rail])]));
    out.pieces.push(Piece::new("bwlBack", r, vec![Place::front([0.0, y + t / 2.0, high - rail])]));
    if let (Some(h), Some(st)) = (strut, st) {
        out.pieces.push(Piece::new("bwlStrut", between(inner, h, &st)?, vec![Place::front([0.0, t / 2.0, z])]));
    }
    let m = 0.14 * rail;
    out.text = Some((2, [-inner / 2.0 + m + 2.0, m, inner / 2.0 - m - 2.0, rail - m]));
    if out.pieces.iter().any(|p| p.area.len() != 1) {
        return small();
    }
    Ok(out)
}
/// Motiv als Öffnung in ein Feld schneiden, so groß es geht
fn open_motif(o: &Opts, body: Multi, b: [f64; 4], out: &mut Stand) -> Result<Multi, String> {
    if o.motif == "none" {
        return Ok(body);
    }
    let s = (b[2] - b[0]).min((b[3] - b[1]) / if o.motif == "bone" { 0.42 } else if o.motif == "fish" { 0.6 } else { 0.9 }).min(130.0);
    // Stege zwischen den Zehen: ein Zehntel der Größe, mindestens 2 mm
    if s < 22.0 || s * slim(&o.motif) < o.tool * 1.05 {
        out.no_motif = true;
        return Ok(body);
    }
    cut(body, &[motif(&o.motif, [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], 0.96 * s)])
}

fn round(o: &Opts, over: f64) -> Result<Stand, String> {
    let (t, tool) = (o.t, o.tool);
    let r = o.hole / 2.0;
    let big = r + o.rim;
    let high = o.h - t;
    // Bügel: zwei Ständer neben dem Napf, unten ein Balken; die Füße gehen weiter hinaus als die Platte
    let (x0, x1) = (r + 4.0, big - over * 0.5);
    let post = x1 - x0;
    let bar = (0.16 * high).min(45.0).max(3.2 * t).max(20.0);
    let lift = 4.0;
    if post < 2.2 * t || high < bar + 15.0 {
        return small();
    }
    let out_x = x1 + 0.25 * o.rim;
    let foot = (0.35 * out_x).min(1.6 * post);
    let half = vec![
        [out_x - foot, 0.0], [out_x, 0.0], [out_x, 0.35 * bar], [x1, 1.6 * bar], [x1, high], [x0, high], [x0, bar],
    ];
    let mut ring: Vec<XY> = vec![[0.0, lift], [out_x - foot - lift, lift]];
    ring.extend(half.iter().copied());
    let mut left: Vec<XY> = ring.iter().rev().map(|q| [-q[0], q[1]]).collect();
    left.pop();
    ring.extend(left);
    let fillet = (0.35 * bar).min(12.0).max(tool / 2.0 + 0.1);
    let ring = tidy(soften(&ring, 0.0, fillet));
    let one = |a: f64| -> XY { let w = (0.6 * post).max(2.0 * t).min(post - 0.5); [a + (post - w) / 2.0, a + (post + w) / 2.0] };
    // die Oberkante läuft von rechts nach links
    let mut tn = tenons([x1, high], [x0, high], &[one(0.0)], t);
    tn.extend(tenons([-x0, high], [-x1, high], &[one(0.0)], t));
    let body = with_tenons(area_of(ring), &tn, tool)?;
    // Überblattung: der eine Schlitz von oben, der andere von unten bis zur Mitte
    let (h, e, mid) = ((t + o.play) / 2.0, 1.0, (lift + bar) / 2.0);
    let lap = |up: bool| {
        let s = if up { crate::flatkit::slot(-h, mid, h, bar + e, tool, [true, true, false, false]) } else { crate::flatkit::slot(-h, -e, h, mid, tool, [false, false, true, true]) };
        area_of(s)
    };
    let (a, b) = (cut(body.clone(), &[lap(true)])?, cut(body, &[lap(false)])?);
    // Platte: Loch und vier Schlitze. Die Bügel stehen über Eck, dann ist der Rand vorn frei für den Namen
    let mut slots = vec![area_of(circle([0.0; 2], r))];
    let q = one(x0);
    let quarter = std::f64::consts::FRAC_PI_4;
    for k in 0..4 {
        let a = quarter * (2 * k + 1) as f64;
        slots.extend(mortises([0.0; 2], false, &[q], t, o.play, tool).into_iter().flatten().flatten().map(|ring| area_of(crate::flatkit::turned(ring, a, [0.0; 2]))));
    }
    let top = plate(area_of(circle([0.0; 2], big)), &slots)?;
    let c = std::f64::consts::FRAC_1_SQRT_2;
    let leg = |u: V3| { let n = crate::kit::cross(u, [0.0, 0.0, 1.0]); Place { o: n.map(|v| -v * t / 2.0), u, v: [0.0, 0.0, 1.0] } };
    let mut lid = Piece::new("bwlTop", top, vec![Place::flat([0.0, 0.0, high])]);
    // Motive auf dem Rand: rechts, hinten und links
    let s = 0.78 * (o.rim - 6.0);
    if o.motif != "none" && s > 10.0 {
        let m = r + o.rim / 2.0;
        lid.marks = [[m, 0.0], [0.0, m], [-m, 0.0]].iter().flat_map(|q| motif(&o.motif, *q, s)).collect();
    }
    // Name: ein Kasten, der ganz im Ring liegt
    let hh = 0.6 * (o.rim - 7.0);
    let half = ((big - 4.0).powi(2) - (r + 3.0 + hh).powi(2)).max(0.0).sqrt().min(0.6 * r);
    let pieces = vec![lid, Piece::new("bwlLeg", a, vec![leg([c, -c, 0.0])]), Piece::new("bwlLeg", b, vec![leg([c, c, 0.0])])];
    if pieces.iter().any(|p| p.area.len() != 1) {
        return small();
    }
    let wide = 2.0 * big.max(out_x * c + t);
    Ok(Stand { pieces, text: Some((0, [-half, -(r + 3.0 + hh), half, -(r + 3.0)])), bowls: vec![[0.0; 2]], size: [wide, wide, o.h], air: o.h - o.deep - bar - fillet, ..Default::default() })
}

pub fn preset(kind: &str) -> Opts {
    let (n, hole, deep, h, rim, gap) = match kind {
        "high" => (2, 190.0, 65.0, 250.0, 34.0, 30.0),
        "round" => (1, 150.0, 55.0, 130.0, 34.0, 25.0),
        _ => (2, 110.0, 40.0, 90.0, 26.0, 20.0),
    };
    let t = if kind == "low" { 6.0 } else { 9.0 };
    Opts { kind: kind.into(), n, hole, deep, h, rim, gap, top: "plain".into(), motif: if kind == "low" { "fish" } else { "paw" }.into(), t, play: 0.1, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{moved, span, thinnest};
    use crate::kit::{clash, inside};

    #[test]
    fn every_stand_goes_together_and_the_bowls_hang_free() {
        for kind in KINDS {
            for top in TOPS {
                for (i, motif) in MOTIFS.iter().enumerate() {
                    for (n, k, t, tool) in [(1, 1.0, 6.0, 0.0), (2, 1.0, 9.0, 3.0), (3, 0.8, 4.0, 0.0), (2, 1.5, 18.0, 6.0)] {
                        let p = preset(kind);
                        let o = Opts { n, hole: p.hole * k, h: p.h * k, rim: (p.rim * k).max(t + 14.0).max(2.7 * t), top: top.into(), motif: (*motif).into(), t, tool, ..p };
                        let name = format!("{kind} {top} {motif} {n} {t} {tool}");
                        let s = stand(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                        if i < 2 {
                            assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                        }
                        for q in &s.pieces {
                            assert_eq!(q.area.len(), 1, "{name} {}", q.name);
                            assert!(q.marks.iter().flatten().flatten().all(|v| inside(&q.area, v[0], v[1])), "{name}");
                            let th = thinnest(&q.area).unwrap_or((9.0, [0.0; 2]));
                            assert!(th.0 > (0.45 * t).min(3.0).max(1.9), "{name} {}: {th:?}", q.name);
                        }
                        assert_eq!(s.bowls.len(), if kind == "round" { 1 } else { n });
                        // unter und neben dem Napf ist nichts im Weg
                        for q in s.pieces.iter().filter(|q| q.name != "bwlTop") {
                            for at in &q.at {
                                for v in q.area.iter().flatten().flatten() {
                                    for z in [0.0, t] {
                                        let g = at.at(v[0], v[1], z);
                                        let near = s.bowls.iter().any(|c| (g[0] - c[0]).hypot(g[1] - c[1]) < o.hole / 2.0 + 0.9);
                                        assert!(!near || g[2] <= o.h - o.deep - s.air + 0.01 || (kind != "round" && q.name == "bwlStrut" && g[2] < o.h - o.deep), "{name}: {} at {g:?}", q.name);
                                    }
                                }
                            }
                        }
                        if let Some((i, b)) = s.text {
                            assert!((0..=30).all(|k| (0..=4).all(|j| inside(&s.pieces[i].area, b[0] + (b[2] - b[0]) * k as f64 / 30.0, b[1] + (b[3] - b[1]) * j as f64 / 4.0))), "{name}: {b:?}");
                        }
                    }
                }
            }
        }
        assert!(stand(&Opts { rim: 10.0, ..preset("low") }).is_err());
        assert!(stand(&Opts { h: 30.0, ..preset("round") }).is_err());
    }
    /// beim Abrunden blieben bei jeder achten Größe winzige Haken in der Knochen-Platte
    #[test]
    fn bone_plates_have_no_hooks() {
        for hole in (60..260).step_by(9) {
            for rim in [22.0, 26.0, 34.0, 41.0] {
                let (hole, d) = (hole as f64, hole as f64 + 2.0 * rim);
                let b = bone([0.0; 2], hole + 2.0 * rim + 0.68 * d, 1.2 * d, d, 0.32 * d);
                let th = thinnest(&b).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 5.0, "{hole} {rim}: {th:?}");
            }
        }
    }
    /// jede Größe, die das Fenster erlaubt, einmal grob durchprobieren
    #[test]
    #[ignore = "dauert länger, zum Suchen"]
    fn sweep() {
        let (mut all, mut bad) = (0, 0);
        for kind in KINDS {
            for (i, motif) in MOTIFS.iter().enumerate() {
                for hole in (70..300).step_by(11) {
                    for (rim, t, tool) in [(22.0, 4.0, 0.0), (26.0, 6.0, 3.0), (34.0, 9.0, 3.0), (45.0, 12.0, 6.0)] {
                        let n = 1 + (hole as usize + i) % 3;
                        let o = Opts { n, hole: hole as f64, h: 80.0 + 0.7 * hole as f64, rim, motif: (*motif).into(), t, tool, top: TOPS[hole as usize % 2].into(), ..preset(kind) };
                        let Ok(s) = stand(&o) else { continue };
                        for q in &s.pieces {
                            all += 1;
                            let th = thinnest(&q.area).unwrap_or((99.0, [0.0; 2]));
                            if th.0 < (0.45 * t).min(3.0).max(1.8) {
                                bad += 1;
                                if bad < 15 {
                                    println!("{kind} {motif} n{n} hole {hole} rim {rim} t {t} {}: {th:?}", q.name);
                                }
                            }
                        }
                    }
                }
            }
        }
        println!("sweep: {bad} of {all}");
    }
    /// von Hand: 2 · 110 + 20 + 2 · 26 = 292 breit, 162 tief, die Näpfe bei ±65
    #[test]
    fn sizes_by_hand() {
        let s = stand(&preset("low")).unwrap();
        assert_eq!(s.size, [292.0, 162.0, 90.0]);
        assert_eq!(s.bowls, vec![[-65.0, 0.0], [65.0, 0.0]]);
        assert_eq!(s.air, 50.0);
        let b = span(&s.pieces[0].area);
        assert!((b[2] - b[0] - 292.0).abs() < 1e-9 && (b[3] - b[1] - 162.0).abs() < 1e-9);
        // hoch: unten eine Strebe
        assert!(stand(&preset("high")).unwrap().pieces.iter().any(|p| p.name == "bwlStrut"));
        // rund: der Napf hängt über dem Kreuz der Bügel
        let r = stand(&preset("round")).unwrap();
        assert!(r.air > 20.0 && r.air < 50.0, "{}", r.air);
    }
    /// die Teile eines Motivs berühren sich nicht
    #[test]
    fn motifs_keep_wood_between_their_parts() {
        for id in MOTIFS.iter().filter(|m| **m != "none") {
            let m = motif(id, [0.0; 2], 60.0);
            let b = span(&m);
            assert!((b[2] - b[0]).max(b[3] - b[1]) < 61.0 && (b[2] - b[0]).max(b[3] - b[1]) > 45.0, "{id} {b:?}");
            let left = cut(rect(-40.0, -40.0, 40.0, 40.0), &[m]).unwrap();
            assert_eq!(left.len(), 1, "{id}");
            assert!(thinnest(&left).unwrap().0 > 3.0, "{id}: {:?}", thinnest(&left));
        }
        assert_eq!(motif("paw", [0.0; 2], 60.0).len(), 5);
        assert_eq!(moved(&motif("bone", [0.0; 2], 60.0), [1.0, 0.0]).len(), 1);
    }

    #[test]
    #[ignore = "zeichnet alle Teile zum Anschauen"]
    fn draw() {
        let mut s = String::new();
        let mut y = 0.0;
        for (kind, top) in [("low", "plain"), ("high", "bone"), ("round", "plain")] {
            let mut x = 0.0;
            let mut high: f64 = 0.0;
            for q in stand(&Opts { top: top.into(), ..preset(kind) }).unwrap().pieces {
                let b = span(&q.area);
                let d: String = q.area.iter().flatten().map(|r| format!("M{}Z", r.iter().map(|v| format!("{:.2},{:.2}", x + v[0] - b[0], y + b[3] - v[1])).collect::<Vec<_>>().join(" L"))).collect();
                s += &format!(r##"<path d="{d}" fill="#e7c793" fill-rule="evenodd" stroke="#333" stroke-width=".6"/>"##);
                x += b[2] - b[0] + 12.0;
                high = high.max(b[3] - b[1]);
            }
            y += high + 14.0;
        }
        std::fs::write("look.svg", format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-5 -5 2000 {}"><rect x="-5" y="-5" width="2000" height="{}" fill="white"/>{s}</svg>"##, y + 10.0, y + 10.0)).unwrap();
    }
}
