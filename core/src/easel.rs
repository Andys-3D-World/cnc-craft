//! BUCHSTÄNDER, TELLERSTÄNDER UND STAFFELEI: etwas steht schräg auf einer Leiste und lehnt nach hinten.
//! * „book“: Rückwand, Ablage und Vorderleiste auf zwei Rippen, für Kochbuch oder Tablet, mit ausgeschnittenem Motiv.
//! * „plate“: zwei Rippen mit Haken und zwei Querleisten, für Teller, Bilder und Brettchen.
//! * „easel“: eine Platte in A-Form mit Ablage, hinten steht ein Bein.
//! Alles ist um denselben Winkel geneigt, deshalb treffen sich die Teile rechtwinklig und brauchen keine schrägen Schnitte.
//! Welt: x nach rechts, y nach hinten, z nach oben, der Tisch ist z = 0. Rippen: u = nach vorn, z. Schräge Ebene: n = nach vorn aus
//! der Lehne heraus, s = an der Lehne nach oben.
use crate::flatkit::{area_of, circle, cut, filleted, rect, round_rect, slot, soften, tidy, tidy_by, union, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::polyclip::Multi;

pub const KINDS: [&str; 3] = ["book", "plate", "easel"];
pub const TOPS: [&str; 3] = ["arch", "house", "flat"];
pub const MOTIFS: [&str; 7] = ["cutlery", "heart", "star", "leaf", "flower", "fish", "none"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub w: f64,
    /// Höhe der Lehne, an der Schräge gemessen
    pub h: f64,
    /// Neigung nach hinten in Grad (0 = senkrecht)
    pub lean: f64,
    /// Platz auf der Ablage von vorn nach hinten, Höhe der Leiste davor
    pub deep: f64,
    pub lip: f64,
    pub top: String,
    pub motif: String,
    pub size: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Stand {
    pub pieces: Vec<Piece>,
    /// Teil und Feld für den Namen
    pub text: Option<(usize, [f64; 4])>,
    /// Breite, Tiefe, Höhe
    pub size: V3,
    /// das Motiv passt nicht in die Lehne
    pub no_motif: bool,
}

fn small<T>() -> Result<T, String> {
    Err("small".into())
}
/// Die schräge Ebene: Ursprung unten an der Lehne in der Höhe `z0`
#[derive(Clone, Copy)]
struct Lean {
    c: f64,
    s: f64,
    z0: f64,
}
impl Lean {
    /// Punkt der Schräge in der Ebene der Rippen (nach vorn, nach oben)
    fn rib(&self, n: f64, s: f64) -> XY {
        [n * self.c - s * self.s, self.z0 + n * self.s + s * self.c]
    }
    fn world(&self, n: f64, s: f64) -> V3 {
        let q = self.rib(n, s);
        [0.0, -q[0], q[1]]
    }
    fn up(&self) -> V3 {
        [0.0, self.s, self.c]
    }
    /// Platte parallel zur Lehne: x nach rechts, y an der Schräge nach oben, die Dicke von `n` nach vorn
    fn wall(&self, n: f64, s: f64) -> Place {
        Place { o: self.world(n, s), u: [1.0, 0.0, 0.0], v: self.up() }
    }
    /// Platte quer zur Lehne: y von `n` aus nach hinten, die Dicke von `s` an der Schräge nach oben
    fn floor(&self, n: f64, s: f64) -> Place {
        Place { o: self.world(n, s), u: [1.0, 0.0, 0.0], v: [0.0, self.c, -self.s] }
    }
    /// Umriss aus der Schräge in die Ebene der Rippen
    fn ring(&self, r: Vec<XY>) -> Multi {
        area_of(r.into_iter().map(|q| self.rib(q[0], q[1])).collect())
    }
}
/// Zapfen auf einer kurzen Kante: an beiden Enden bleibt genug Holz neben dem Schlitz, auch mit Ecken für den Fräser
fn short(len: f64, t: f64, tool: f64) -> Result<Vec<XY>, String> {
    let q = tabs(len, 60.0, t);
    let end = (0.24 * len).max(0.45 * t + 0.35 * tool + 1.0);
    if q[0][0] >= end {
        return Ok(q);
    }
    if len - 2.0 * end < 0.9 * t.max(3.0) { small() } else { Ok(vec![[end, len - end]]) }
}
/// Rippe oder Bein: die Mitte der Dicke liegt bei `x`
fn upright(x: f64, t: f64) -> Place {
    Place { o: [x + t / 2.0, 0.0, 0.0], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }
}

/// Motiv zum Durchschneiden, größte Ausdehnung `s`, Mitte bei `at`. Zwischen den Zinken der Gabel bleibt Holz stehen, das oben hängt
pub fn motif(id: &str, at: XY, s: f64, tool: f64) -> Multi {
    if id != "cutlery" {
        return crate::boxpattern::tile(id).map(|t| area_of(tidy(soften(&crate::motifs::put(&t, at, s, 0.0), tool / 2.0, (0.025 * s).max(0.6))))).unwrap_or_default();
    }
    let p = |x: f64, y: f64| [at[0] + x * s, at[1] + y * s];
    let bar = |x: f64, w: f64, y0: f64, y1: f64, r: f64| {
        let (a, b) = (p(x - w / 2.0, y0), p(x + w / 2.0, y1));
        area_of(round_rect(a[0], a[1], b[0], b[1], r * s))
    };
    let one = |m: Result<Multi, String>, r: f64| -> Multi { m.ok().and_then(|m| m.into_iter().next()).and_then(|p| p.into_iter().next()).map(|r0| area_of(tidy(soften(&r0, tool / 2.0, r * s)))).unwrap_or_default() };
    // Gabel links, Löffel rechts
    let (xf, xs) = (-0.19, 0.19);
    let head = bar(xf, 0.27, 0.06, 0.44, 0.1);
    let fork = one(union(head, &[bar(xf, 0.08, -0.5, 0.2, 0.039)]), 0.02);
    let bowl = area_of(crate::seasonshapes::ellipse(at[0] + xs * s, at[1] + 0.29 * s, 0.135 * s, 0.2 * s, 0.0, 64));
    let mut out = one(union(bowl, &[bar(xs, 0.08, -0.5, 0.2, 0.039)]), 0.03);
    // zwei Stege machen aus dem Kopf drei Zinken, wenn sie breit genug sind und der Fräser zwischen sie passt
    let web = 0.04_f64.max(1.6 / s);
    let prong = (0.27 - 2.0 * web) / 3.0;
    if prong * s < tool.max(1.0) {
        out.extend(fork);
        return out;
    }
    let gaps: Vec<Multi> = [-1.0, 1.0].iter().map(|k| bar(xf + k * (prong + web) / 2.0, web, 0.2, 0.6, 0.499 * web)).collect();
    out.extend(cut(fork, &gaps).unwrap_or_default());
    out
}

pub fn stand(o: &Opts) -> Result<Stand, String> {
    let a = o.lean.to_radians();
    if !(o.t > 0.0) || o.deep < 6.0 || o.lip < 3.0 {
        return small();
    }
    match o.kind.as_str() {
        "easel" => easel(o, a),
        _ => ribs(o, a),
    }
}

/// Rippen für „book“ und „plate“
fn ribs(o: &Opts, a: f64) -> Result<Stand, String> {
    let (t, tool, book) = (o.t, o.tool, o.kind != "plate");
    let web = (0.9 * t).max(5.0);
    let arm = (4.0 * t).max(18.0);
    let l = Lean { c: a.cos(), s: a.sin(), z0: arm * a.cos() + 0.25 * arm };
    // so weit reicht der Arm vor die Lehne, so hoch reicht die Rippe an ihr hinauf, so breit ist sie dort
    let reach = if book { t + o.deep } else { o.deep };
    let high = if book { 0.58 * o.h } else { o.h };
    let thick = if book { (3.2 * t).max(18.0) } else { 2.0 * web + t };
    if high < 6.0 * t || high < 40.0 || o.w < 8.0 * t || o.w < 50.0 {
        return small();
    }
    let (toe, end, back) = (l.rib(reach, -arm), l.rib(0.0, high), l.rib(-thick, high));
    // hinten steht die Rippe weiter hinaus, als etwas Angelehntes seinen Schwerpunkt hat
    let rear = (0.85 * o.h * l.s + 12.0).max(-back[0] + 0.12 * high);
    let toe_z = l.rib(if book { reach + t } else { reach }, -arm)[1];
    if toe_z < 1.0 {
        return small();
    }
    let hook = (1.8 * t).max(9.0);
    let front = if book { toe[0] } else { l.rib(reach + hook, -arm)[0] };
    let run = front + rear;
    let (foot, arch) = ((0.17 * run).max(2.0 * t).min(0.3 * run), (0.45 * l.z0).min(0.06 * run + 4.0));
    let mut ring = vec![([-rear, 0.0], 1.5), ([foot - rear, 0.0], 0.0), ([foot - rear + arch, arch], arch), ([front - foot - arch, arch], arch), ([front - foot, 0.0], 0.0), ([front, 0.0], 1.5)];
    if book {
        ring.extend([(toe, 0.0), (l.rib(reach, 0.0), 0.0)]);
    } else {
        ring.extend([(l.rib(reach + hook, -arm), 0.35 * arm), (l.rib(reach + hook, o.lip), 0.48 * hook), (l.rib(reach, o.lip), 0.3 * hook), (l.rib(reach, 0.0), 2.0_f64.max(tool / 2.0).min(0.3 * o.deep))]);
    }
    ring.extend([(l.rib(0.0, 0.0), if book { 0.0 } else { 2.0_f64.max(tool / 2.0).min(0.3 * o.deep) }), (end, if book { 0.0 } else { 0.35 * thick }), (back, 0.45 * thick), ([-rear, 0.3 * arm], 4.0)]);
    let ring = filleted(&ring);
    let mut out = Stand { size: [o.w, 0.0, 0.0], ..Default::default() };
    let x = if book { 0.32 * o.w } else { (o.w - t) / 2.0 };
    let two = |t: f64| vec![upright(-x, t), upright(x, t)];
    if !book {
        // --- Querleisten: eine steht hinten unten, eine liegt schräg hinter der Lehne
        let inner = o.w - 2.0 * t;
        let between = |h: f64, at: &[XY]| -> Result<Multi, String> {
            let r = inner / 2.0;
            let mut q = tenons([r, 0.0], [r, h], at, t);
            q.extend(tenons([-r, h], [-r, 0.0], at, t));
            with_tenons(rect(-r, 0.0, r, h), &q, tool)
        };
        let (low, up) = ((2.6 * t).max(16.0).min(0.3 * high), (0.28 * high).max(3.0 * t).max(18.0));
        let at = tabs(up, 60.0, t);
        let p = o.play / 2.0;
        let s0 = 0.9 * high - up;
        let mut holes: Vec<Multi> = at.iter().map(|q| l.ring(slot(-web - t - p, s0 + q[0] - p, -web + p, s0 + q[1] + p, tool, [true; 4]))).collect();
        // die untere Leiste steht über dem hinteren Fuß, vor und hinter ihr bleibt Holz
        let z = arch + web;
        let side = t / 2.0 + p + web;
        let front = -(z + low - l.z0).max(0.0) * a.tan() - side;
        let u = (foot + arch + 0.6 * t - rear).min(front);
        let slope = (rear + back[0]) / (back[1] - 0.3 * arm);
        if u - side < -rear + (z + low - 0.3 * arm).max(0.0) * slope {
            return small();
        }
        let lt = tabs(low, 60.0, t);
        holes.extend(mortises([u, z], true, &lt, t, o.play, tool));
        let rib = plate(area_of(ring), &holes)?;
        out.pieces = vec![Piece::new("eslRib", rib, two(t)), Piece::new("eslRail", between(up, &at)?, vec![l.wall(-web - t, s0)]), Piece::new("eslRail", between(low, &lt)?, vec![Place::front([0.0, -u + t / 2.0, z])])];
    } else {
        // --- Zapfen an drei Kanten: Vorderleiste, Ablage, Lehne
        let (ta, tf) = (short(reach, t, tool)?, [[0.22 * arm, 0.74 * arm]]);
        let tb: Vec<XY> = tabs(high - t, 70.0, t).iter().map(|q| [q[0] + t, q[1] + t]).collect();
        let mut q = tenons(toe, l.rib(reach, 0.0), &tf, t);
        q.extend(tenons(l.rib(reach, 0.0), l.rib(0.0, 0.0), &ta, t));
        q.extend(tenons(l.rib(0.0, 0.0), end, &tb, t));
        let wide = (3.0 * t).max(15.0);
        let hole = crate::polyoffset::offset_polygon(&ring, -wide, 0.02).into_iter().filter(|r| crate::polyoffset::polygon_area(r).abs() > 500.0).map(|r| area_of(tidy_by(soften(&r, 6.0_f64.max(tool / 2.0), 0.0), 0.6))).collect::<Vec<_>>();
        let rib = plate(with_tenons(area_of(ring), &q, tool)?, &hole)?;
        // --- Lehne mit Motiv zwischen den Rippen
        let tall = o.h - t;
        let outline: Vec<XY> = crate::motifs::panel(&o.top, o.w, tall).into_iter().map(|q| [q[0], q[1] + t]).collect();
        let mut holes: Vec<Multi> = [-x, x].iter().flat_map(|x| mortises([*x, 0.0], true, &tb, t, o.play, tool)).collect();
        // die Schlitze brauchen ringsum Holz
        let room = holes.iter().flatten().flatten().flatten().map(|q| crate::motifs::gap(&outline, *q)).fold(f64::MAX, f64::min);
        if room < 0.8 * t {
            return small();
        }
        if o.motif != "none" {
            let free = 2.0 * (x - t / 2.0 - web - tool);
            let m = motif(&o.motif, [0.0, t + 0.53 * tall], o.size, tool);
            let fits = o.size >= 15.0 && !m.is_empty() && m.iter().flatten().flatten().all(|q| q[0].abs() < free / 2.0 && crate::motifs::gap(&outline, *q) > 1.6 * web);
            if fits {
                holes.push(m);
            }
            out.no_motif = !fits;
        }
        let wall = plate(area_of(outline), &holes)?;
        // --- Ablage und Vorderleiste
        let floor: Vec<Multi> = [-x, x].iter().flat_map(|x| mortises([*x, 0.0], true, &ta, t, o.play, tool)).collect();
        let floor = plate(rect(-o.w / 2.0, 0.0, o.w / 2.0, reach), &floor)?;
        let lh = arm + t + o.lip;
        let bar: Vec<Multi> = [-x, x].iter().flat_map(|x| mortises([*x, 0.0], true, &tf, t, o.play, tool)).collect();
        let bar = plate(area_of(round_rect(-o.w / 2.0, 0.0, o.w / 2.0, lh, 8.0_f64.min(0.3 * lh))), &bar)?;
        out.text = Some((3, [-x + t / 2.0 + web + tool, 0.14 * lh, x - t / 2.0 - web - tool, 0.86 * lh]));
        out.pieces = vec![Piece::new("eslRib", rib, two(t)), Piece::new("eslBack", wall, vec![l.wall(0.0, 0.0)]), Piece::new("eslShelf", floor, vec![l.floor(reach, 0.0)]), Piece::new("eslLip", bar, vec![l.wall(reach, -arm)])];
    }
    finish(out, t)
}

/// halbe Breite der A-Form in der Höhe `s`
fn half(o: &Opts, s: f64) -> f64 {
    let (b, t) = (o.w / 2.0, (0.09 * o.w).max(2.4 * o.t));
    b - (b - t) * (s / o.h).clamp(0.0, 1.0)
}
fn easel(o: &Opts, a: f64) -> Result<Stand, String> {
    let (t, tool, h) = (o.t, o.tool, o.h);
    let l = Lean { c: a.cos(), s: a.sin(), z0: 0.0 };
    let web = (0.9 * t).max(5.0);
    let post = (4.2 * t).max(18.0);
    let leg = (3.4 * t).max(0.09 * o.w).max(12.0);
    // --- Höhen an der Schräge: Band mit der Ablage, darüber zwei Fenster neben dem Mittelholm
    let bracket = (4.0 * t).max(18.0);
    let shelf = (0.27 * h).max(bracket + web + 10.0);
    let (b0, b1) = (shelf - bracket - web, shelf + t + 1.2 * web);
    let crown = (1.4 * leg).max(20.0);
    if b0 < 8.0 || b1 + crown + 30.0 > h || o.w < 12.0 * t || o.w < 70.0 || half(o, h) * 2.0 + 1.0 > o.w {
        return small();
    }
    // innere Kante der Beine: um `leg` senkrecht zur Schräge nach innen
    let slope = (half(o, 0.0) - half(o, h)) / h;
    let inner = |s: f64| half(o, s) - leg * (1.0 + slope * slope).sqrt();
    let r = 5.0_f64.max(tool / 2.0);
    let mut holes: Vec<Multi> = vec![];
    if inner(b0) < 1.5 * leg {
        return small();
    }
    // Fenster: oben dort zu Ende, wo es zu schmal wird
    let narrow = 6.0_f64.max(tool + 1.0);
    let edge = post / 2.0;
    let top = (h - crown).min((inner(0.0) - edge - narrow) / slope);
    if top > b1 + 20.0 && inner(b1) > edge + 12.0 {
        for k in [1.0, -1.0] {
            let q = [([k * edge, b1], r), ([k * inner(b1), b1], r), ([k * inner(top), top], 0.45 * narrow), ([k * edge, top], 0.45 * narrow)];
            let mut q = filleted(&q);
            if k < 0.0 {
                q.reverse();
            }
            holes.push(area_of(q));
        }
    }
    // --- Bein hinten: steckt mit seiner Kante im Mittelholm
    let (sb, st) = (b1 + 0.08 * h, h - 0.55 * crown);
    let len = st - sb;
    if len < 6.0 * t {
        return small();
    }
    let bt: Vec<XY> = tabs(len, 70.0, t).iter().map(|q| [q[0] + sb, q[1] + sb]).collect();
    holes.extend(mortises([0.0, 0.0], true, &bt, t, o.play, tool));
    let rear = 0.36 * h + st * l.s;
    let foot = (4.0 * t).max(20.0).min(0.3 * rear);
    let (p0, p1) = (l.rib(0.0, sb), l.rib(0.0, st));
    let ring = filleted(&[([-rear, 0.0], 2.0), ([foot - rear, 0.0], 2.0), (p0, 0.0), (p1, 0.0), ([-rear, 0.18 * foot + 4.0], 4.0)]);
    let back = with_tenons(area_of(ring), &tenons(p0, p1, &bt.iter().map(|q| [q[0] - sb, q[1] - sb]).collect::<Vec<_>>(), t), tool)?;
    // --- Ablage: hinten Zapfen in die Platte, vorn in die Leiste, zwei Winkel darunter
    let wide = 2.0 * half(o, shelf) * 1.04;
    let d = o.deep;
    let k = (0.055 * o.w).max(1.6 * t).min(0.06 * wide + t);
    let ends: Vec<XY> = [-0.36, 0.0, 0.36].iter().map(|c| [c * wide - k, c * wide + k]).collect();
    let gx = 0.18 * wide;
    if gx - t / 2.0 - k < web || half(o, shelf + t) - 0.36 * wide - k < 0.6 * web {
        return small();
    }
    let shift = |at: &[XY]| at.iter().map(|q| [q[0] + wide / 2.0, q[1] + wide / 2.0]).collect::<Vec<XY>>();
    let mut q = tenons([-wide / 2.0, 0.0], [wide / 2.0, 0.0], &shift(&ends), t);
    q.extend(tenons([wide / 2.0, d], [-wide / 2.0, d], &shift(&ends), t));
    let gl = 0.8 * d;
    // eine kurze Ablage braucht keine Winkel
    let props: &[f64] = if gl < (3.6 * t).max(16.0) { &[] } else { &[-1.0, 1.0] };
    let gt = tabs(gl, 80.0, t.min(0.28 * gl));
    let mut floor = with_tenons(rect(-wide / 2.0, 0.0, wide / 2.0, d), &q, tool)?;
    // die Winkel stecken von unten in der Ablage und hinten in der Platte
    let under: Vec<Multi> = props.iter().flat_map(|x| mortises([x * gx, d - gl], true, &gt, t, o.play, tool)).collect();
    floor = plate(floor, &under)?;
    let gb = [[0.24 * bracket, 0.24 * bracket + (0.5 * bracket).max(2.0 * t)]];
    let tri = filleted(&[([0.0, 0.0], 1.0), ([gl, bracket - 0.3 * bracket], 1.5), ([gl, bracket], 0.0), ([0.0, bracket], 0.0)]);
    let mut q = tenons([gl, bracket], [0.0, bracket], &gt, t);
    q.extend(tenons([0.0, bracket], [0.0, 0.0], &gb.map(|q| [bracket - q[1], bracket - q[0]]), t));
    let tri = with_tenons(area_of(tri), &q, tool)?;
    holes.extend(props.iter().flat_map(|x| mortises([x * gx, shelf - bracket], true, &gb, t, o.play, tool)));
    holes.extend(mortises([0.0, shelf + t / 2.0], false, &ends, t, o.play, tool));
    // Umriss mit den beiden Beinen; unten sind die Ecken etwas gebrochen
    let (b, i0, i1, top) = (half(o, 0.0), inner(0.0), inner(b0), half(o, h));
    let body = [([-b, 0.0], 2.0), ([-i0, 0.0], 0.0), ([-i1, b0], 2.0 * r), ([i1, b0], 2.0 * r), ([i0, 0.0], 0.0), ([b, 0.0], 2.0), ([top, h], 0.6 * top), ([-top, h], 0.6 * top)];
    let mut wall = plate(area_of(filleted(&body)), &holes)?;
    if wall.len() != 1 {
        return small();
    }
    // ein Loch in der Spitze, wenn Platz ist
    if crown - 0.55 * crown > 0.0 && half(o, h) > 3.0 * web {
        wall = cut(wall, &[area_of(circle([0.0, h - 0.27 * crown], 0.1 * crown))])?;
    }
    // --- Leiste vorn
    let low = 1.3 * web;
    let lh = low + t + o.lip;
    let bar = plate(area_of(round_rect(-wide / 2.0, 0.0, wide / 2.0, lh, 0.25 * lh)), &mortises([0.0, low + t / 2.0], false, &ends, t, o.play, tool))?;
    if l.world(t + d, shelf - low)[2] < 2.0 {
        return small();
    }
    let mut out = Stand { size: [o.w, 0.0, 0.0], ..Default::default() };
    if o.lip > 9.0 {
        out.text = Some((3, [-0.46 * wide, low + t + 2.0, 0.46 * wide, lh - 2.0]));
    }
    // Winkel: x nach vorn aus der Platte heraus, y an der Schräge nach oben
    let corner = |x: f64| Place { o: { let q = l.world(t, shelf - bracket); [x + t / 2.0, q[1], q[2]] }, u: [0.0, -l.c, l.s], v: l.up() };
    out.pieces = vec![
        Piece::new("eslBack", wall, vec![l.wall(0.0, 0.0)]),
        Piece::new("eslLeg", back, vec![upright(0.0, t)]),
        Piece::new("eslShelf", floor, vec![l.floor(t + d, shelf)]),
        Piece::new("eslLip", bar, vec![l.wall(t + d, shelf - low)]),
    ];
    if !props.is_empty() {
        out.pieces.push(Piece::new("eslBracket", tri, props.iter().map(|x| corner(x * gx)).collect()));
    }
    finish(out, t)
}

/// alle Teile aus einem Stück? Dazu Breite, Tiefe und Höhe des fertigen Ständers
fn finish(mut out: Stand, t: f64) -> Result<Stand, String> {
    if out.pieces.iter().any(|p| p.area.len() != 1) {
        return small();
    }
    let mut b = [f64::MAX, f64::MIN, f64::MIN];
    for p in &out.pieces {
        for a in &p.at {
            let n = a.n();
            for q in p.area.iter().flatten().flatten() {
                for s in [0.0, t] {
                    let w = [1, 2].map(|k| a.o[k] + a.u[k] * q[0] + a.v[k] * q[1] + n[k] * s);
                    b = [b[0].min(w[0]), b[1].max(w[0]), b[2].max(w[1])];
                }
            }
        }
    }
    (out.size[1], out.size[2]) = (b[1] - b[0], b[2]);
    Ok(out)
}

pub fn preset(kind: &str) -> Opts {
    let (w, h, lean, deep, lip) = match kind {
        "plate" => (100.0, 120.0, 18.0, 14.0, 16.0),
        "easel" => (190.0, 280.0, 14.0, 30.0, 14.0),
        _ => (260.0, 210.0, 24.0, 32.0, 14.0),
    };
    Opts { kind: kind.into(), w, h, lean, deep, lip, top: "flat".into(), motif: "cutlery".into(), size: 90.0, t: 4.0, play: 0.15, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{sheet, thinnest};
    use crate::kit::{clash, inside};

    #[test]
    fn every_stand_goes_together_and_stands() {
        for kind in KINDS {
            for (k, lean, t, tool, deep, i) in [(1.0, 0.0, 4.0, 0.0, 0.0, 0), (1.0, 12.0, 3.0, 1.0, 5.0, 1), (1.4, 30.0, 6.0, 3.0, 20.0, 2), (2.0, 20.0, 9.0, 6.0, 30.0, 0), (1.0, 38.0, 4.0, 3.0, 0.0, 1)] {
                let p = preset(kind);
                let o = Opts { w: p.w * k, h: p.h * k, lean: if lean > 0.0 { lean } else { p.lean }, deep: p.deep + deep, t, tool, top: TOPS[i].into(), size: 70.0 * k, ..p };
                let name = format!("{kind} {k} {lean} {t} {tool}");
                let s = stand(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                let mut low = [f64::MAX; 2];
                for q in &s.pieces {
                    assert_eq!(q.area.len(), 1, "{name} {}", q.name);
                    let th = thinnest(&q.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > (0.38 * t).max(1.4), "{name} {}: {th:?}", q.name);
                    for a in &q.at {
                        for v in q.area.iter().flatten().flatten() {
                            for d in [0.0, t] {
                                let w = a.at(v[0], v[1], d);
                                assert!(w[2] > -1e-6, "{name} {} unter dem Tisch: {w:?}", q.name);
                                // hinten und vorn steht je etwas auf dem Tisch
                                if w[2] < 0.01 {
                                    low = [low[0].min(-w[1]), low[1].min(w[1])];
                                }
                            }
                        }
                    }
                }
                // Schwerpunkt der Teile und eines Buchs an der Lehne: zwischen den Füßen
                let lean = Lean { c: o.lean.to_radians().cos(), s: o.lean.to_radians().sin(), z0: 0.0 };
                let load = lean.rib(t + 8.0, 0.75 * o.h)[0];
                assert!(low[0] < load - 5.0 && -low[1] > lean.rib(0.0, 0.0)[0] - 1e-6, "{name}: {low:?} {load}");
                if let Some((i, b)) = s.text {
                    assert!((0..=40).all(|k| (0..=6).all(|j| inside(&s.pieces[i].area, b[0] + (b[2] - b[0]) * k as f64 / 40.0, b[1] + (b[3] - b[1]) * j as f64 / 6.0))), "{name}: {b:?}");
                }
                assert!(!s.no_motif, "{name}");
            }
        }
        assert!(stand(&Opts { h: 30.0, ..preset("book") }).is_err());
        assert!(stand(&Opts { w: 40.0, ..preset("easel") }).is_err());
        assert!(stand(&Opts { size: 300.0, ..preset("book") }).unwrap().no_motif);
    }
    /// von Hand: bei 30 Grad liegt ein Punkt 100 mm oben an der Lehne 50 mm weiter hinten und 86,6 mm höher
    #[test]
    fn the_lean_by_hand() {
        let l = Lean { c: 30f64.to_radians().cos(), s: 0.5, z0: 7.0 };
        let q = l.rib(0.0, 100.0);
        assert!((q[0] + 50.0).abs() < 1e-9 && (q[1] - 93.6025).abs() < 1e-3);
        // die Dicke der Lehne geht nach vorn, die der Ablage nach oben
        let near = |a: V3, b: V3| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9);
        assert!(near(l.wall(0.0, 0.0).at(5.0, 0.0, 4.0), { let w = l.world(4.0, 0.0); [5.0, w[1], w[2]] }));
        assert!(near(l.floor(30.0, 0.0).at(5.0, 10.0, 4.0), { let w = l.world(20.0, 4.0); [5.0, w[1], w[2]] }));
        let n = |k: &str| stand(&preset(k)).unwrap().pieces.iter().map(|p| p.at.len()).sum::<usize>();
        assert_eq!(KINDS.map(n), [5, 4, 6]);
    }

    #[test]
    #[ignore = "zeichnet alle Teile zum Anschauen"]
    fn draw() {
        let l: Vec<_> = KINDS.iter().flat_map(|k| stand(&preset(k)).unwrap().pieces).map(|p| (p.area, p.marks)).collect();
        sheet("look.svg", &l);
    }
}
