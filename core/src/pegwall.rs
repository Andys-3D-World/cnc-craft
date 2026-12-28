//! LOCHWAND MIT HAKEN: Platte mit senkrechten Schlitzen in einem Raster, dazu Haken, Ablage und Halter für Werkzeug aus
//! derselben Platte. Alles wird durch die Schlitze gesteckt und sinkt dann um `drop` nach unten: Die Nasen greifen hinter
//! die Platte. Distanzscheiben halten sie so weit von der Wand weg, dass die Nasen Platz haben. Eigenes Raster und eigene
//! Form, zu keiner gekauften Lochwand passend. Traglasten werden nicht berechnet.
use crate::flatkit::{area_of, circle, cut, rect, round_rect, slot, soften, union, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons};
use crate::polyclip::Multi;

pub const GRIDS: [&str; 2] = ["straight", "offset"];
/// so viel Holz bleibt mindestens zwischen zwei Schlitzen (oder die Dicke der Platte)
pub const MIN_WEB: f64 = 5.0;
/// Luft in der Höhe beim Einstecken
const EASY: f64 = 0.5;
/// Luft zwischen Nase und Wand
const WALL_AIR: f64 = 2.0;
/// Überstand von Ablage und Halter über die Träger
const OVER: f64 = 12.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub w: f64,
    pub h: f64,
    pub t: f64,
    pub play: f64,
    pub grid: String,
    /// Abstand der Schlitze nebeneinander und übereinander, Höhe eines Schlitzes
    pub px: f64,
    pub py: f64,
    pub slot: f64,
    /// Rand ohne Schlitze, Ecken-Radius, Schraubenloch
    pub edge: f64,
    pub radius: f64,
    pub screw: f64,
    /// Haken: Anzahl, Ausladung, Höhe der Spitze
    pub hooks: usize,
    pub hook_l: f64,
    pub hook_tip: f64,
    /// Ablagen und Werkzeug-Halter: Anzahl, Breite in Schlitz-Abständen, Tiefe
    pub shelves: usize,
    pub racks: usize,
    pub cols: usize,
    pub depth: f64,
    /// Löcher im Halter, nach vorn offen
    pub hole: f64,
    pub open: bool,
    /// Kisten: Anzahl und Höhe vorn; Breite und Tiefe wie bei den Ablagen
    pub bins: usize,
    pub front: f64,
    /// Rundstäbe für Rollen auf zwei Armen: Anzahl, Ø, Mitte des Stabs vor der Platte
    pub bars: usize,
    pub rod: f64,
    pub out: f64,
    /// Fräser-Ø für die Ecken (0 = Laser)
    pub tool: f64,
}

#[derive(Clone, Debug)]
pub struct Piece {
    /// board, hook, bracket, shelf, rack, spacer, binSide, binFloor, binFront, arm
    pub name: &'static str,
    pub area: Multi,
    pub n: usize,
}
/// ein Teil an seinem Platz: x = linke untere Ecke des Schlitz-Paars (Mitte des Schlitzes, untere Kante)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hung {
    pub name: &'static str,
    pub at: XY,
}
#[derive(Clone, Debug, Default)]
pub struct Wall {
    pub pieces: Vec<Piece>,
    pub hung: Vec<Hung>,
    /// wie viele Haken, Ablagen und Halter keinen Platz mehr an der Platte haben
    pub no_room: usize,
    /// Mitte und untere Kante jedes Schlitzes
    pub slots: Vec<XY>,
    pub screws: Vec<XY>,
    /// Scheiben je Schraube, Höhe des Halses, wie tief die Nase greift
    pub discs: usize,
    pub neck: f64,
    pub drop: f64,
    /// Oberkante der Träger über der unteren Kante des unteren Schlitzes
    pub top: f64,
    /// Löcher im Halter
    pub rack_holes: usize,
    /// Kiste: Unterkante des Bodens und Hinterkante der Vorderwand
    pub bin: Option<XY>,
    /// Höhe der Mitte des Rundstabs
    pub rod_at: f64,
}

impl Opts {
    /// zwei Schlitze übereinander, in die ein Teil greift
    pub fn pair(&self) -> f64 {
        if self.grid == "offset" { 2.0 * self.py } else { self.py }
    }
    fn slot_w(&self) -> f64 {
        self.t + self.play
    }
    /// wie weit die Nase hinter der Platte nach unten reicht
    pub fn drop(&self) -> f64 {
        (self.slot * 0.38).clamp(3.0, 12.0)
    }
    fn neck(&self) -> f64 {
        self.slot - self.drop() - EASY
    }
    fn lip(&self) -> f64 {
        self.t.max(4.0)
    }
    /// Dicke des Rückens und der Arme
    fn back(&self) -> f64 {
        (2.0 * self.t).clamp(9.0, 24.0)
    }
}

/// Mitte und untere Kante aller Schlitze, mittig auf der Platte
fn slots_of(o: &Opts) -> Vec<XY> {
    let count = |len: f64, own: f64, pitch: f64| if len < own { 0 } else { ((len - own) / pitch + 1e-9).floor() as usize + 1 };
    let (nx, ny) = (count(o.w - 2.0 * o.edge, o.slot_w(), o.px), count(o.h - 2.0 * o.edge, o.slot, o.py));
    if nx == 0 || ny == 0 {
        return vec![];
    }
    let x0 = (o.w - (nx - 1) as f64 * o.px) / 2.0;
    let y0 = (o.h - (ny - 1) as f64 * o.py - o.slot) / 2.0;
    let mut out = vec![];
    for j in 0..ny {
        // versetzt: jede zweite Reihe einen halben Abstand weiter und mit einem Schlitz weniger
        let odd = o.grid == "offset" && j % 2 == 1;
        for i in 0..nx - usize::from(odd) {
            out.push([x0 + (i as f64 + if odd { 0.5 } else { 0.0 }) * o.px, y0 + j as f64 * o.py]);
        }
    }
    out
}

/// Nase für einen Schlitz mit der unteren Kante bei `y`: Hals durch die Platte, Lippe dahinter nach unten
fn tab(o: &Opts, y: f64) -> Multi {
    let (g, b) = (o.slot_w(), o.lip());
    // ein Stück in den Rücken hinein, damit beide sicher eine Fläche werden
    area_of(vec![[1.0, y], [1.0, y + o.neck()], [-g - b, y + o.neck()], [-g - b, y - o.drop()], [-g, y - o.drop()], [-g, y]])
}
/// Rücken mit Nasen: x = 0 ist die Vorderseite der Platte, y = 0 die untere Kante des unteren Schlitzes
fn with_tabs(o: &Opts, body: Vec<XY>) -> Result<Multi, String> {
    let v = o.pair();
    let m = union(area_of(body), &[tab(o, 0.0), tab(o, v)])?;
    if o.tool <= 0.0 {
        return Ok(m);
    }
    // die Platte steckt zwischen Lippe und Rücken: oben in beiden Ecken Platz für den runden Fräser
    let gap = |y: f64| area_of(slot(-o.slot_w(), y - o.drop() - 1.0, 0.0, y, o.tool, [false, false, true, true]));
    cut(m, &[gap(0.0), gap(v)])
}
fn hook(o: &Opts) -> Result<Multi, String> {
    let (b, top) = (o.back(), o.pair() + o.neck() + 3.0);
    let (lo, arm, l) = (-3.0, (o.t * 2.0).clamp(8.0, 20.0), o.hook_l + b);
    let tip = (arm * 0.8).max(6.0);
    let ring = [[0.0, lo], [l, lo], [l, lo + arm + o.hook_tip], [l - tip, lo + arm + o.hook_tip], [l - tip, lo + arm], [b, lo + arm], [b, top], [0.0, top]];
    let r = (arm / 3.0).min(5.0);
    let mut s = soften(&ring, r, r.max(o.tool / 2.0));
    flat_back(&mut s, lo, top);
    with_tabs(o, s)
}
/// Rundungen hinten wegnehmen: Der Rücken liegt gerade an der Platte an
fn flat_back(s: &mut Vec<XY>, lo: f64, top: f64) {
    if let Ok(m) = union(area_of(s.clone()), &[rect(0.0, lo + 1.0, 4.0, top - 1.0)]) {
        if let Some(r) = m.first().and_then(|p| p.first()) {
            *s = r.clone();
        }
    }
}
/// Zapfen eines Trägers: Mitte und Breite entlang der Tiefe
fn pegs(o: &Opts) -> Vec<XY> {
    let w = (o.depth * 0.18).clamp(8.0, 25.0);
    if o.depth < 60.0 { vec![[o.depth * 0.5, w]] } else { vec![[o.depth * 0.25, w], [o.depth * 0.75, w]] }
}
fn bracket(o: &Opts) -> Result<Multi, String> {
    let (b, top) = (o.back(), o.top());
    let (lo, l) = (-3.0, o.depth - 3.0);
    let arm = b.min((top - lo) * 0.4);
    let mut s = soften(&[[0.0, lo], [b, lo], [l, top - arm], [l, top], [0.0, top]], 2.0, 0.0);
    // hinten und oben gerade: dort liegen Platte und Brett an
    if let Ok(m) = union(area_of(s.clone()), &[rect(0.0, lo + 1.0, 4.0, top), rect(0.0, top - 3.0, l - 3.0, top)]) {
        if let Some(r) = m.first().and_then(|p| p.first()) {
            s = r.clone();
        }
    }
    let mut m = with_tabs(o, s)?;
    let up: Vec<Multi> = pegs(o).iter().map(|p| rect(p[0] - p[1] / 2.0, top - 1.0, p[0] + p[1] / 2.0, top + o.t)).collect();
    m = union(m, &up)?;
    // Dreieck innen herausnehmen, wenn rundherum genug Holz bleibt
    let tri = [[b, lo + b * 1.4], [b, top - arm], [l - arm * 1.6, top - arm]];
    let hole = soften(&tri, (b / 4.0).max(o.tool / 2.0 + 0.1), 0.0);
    if tri[2][0] - b > 15.0 && tri[1][1] - tri[0][1] > 15.0 && crate::polyoffset::polygon_area(&hole).abs() > 120.0 {
        m = cut(m, &[area_of(hole)])?;
    }
    Ok(m)
}
/// Brett auf zwei Trägern: x von links, y = 0 hinten (an der Platte), nach vorn
fn board_on(o: &Opts, rack: bool) -> Result<(Multi, usize), String> {
    let (w, d) = (o.cols as f64 * o.px + 2.0 * OVER + o.t, o.depth);
    let x0 = OVER + o.t / 2.0;
    let body = round_rect(0.0, 0.0, w, d, (d / 6.0).min(8.0));
    // hinten gerade
    let body = union(area_of(body), &[rect(0.0, 0.0, w, d / 2.0)])?;
    let g = o.slot_w();
    let mut holes: Vec<Multi> = vec![];
    for x in [x0, x0 + o.cols as f64 * o.px] {
        holes.extend(pegs(o).iter().map(|p| area_of(slot(x - g / 2.0, p[0] - (p[1] + o.play) / 2.0, x + g / 2.0, p[0] + (p[1] + o.play) / 2.0, o.tool, [true; 4]))));
    }
    let mut n = 0;
    if rack {
        // zwischen den Trägern, nicht über ihnen
        let web = MIN_WEB.max(o.t);
        let free = o.cols as f64 * o.px - g - 2.0 * web;
        n = ((free + web) / (o.hole + web) + 1e-9).floor().max(0.0) as usize;
        if o.hole + 2.0 * web > d {
            n = 0;
        }
        let step = free / n.max(1) as f64;
        for i in 0..n {
            let c = [x0 + g / 2.0 + web + (i as f64 + 0.5) * step, d / 2.0];
            holes.push(area_of(circle(c, o.hole / 2.0)));
            if o.open {
                let s = o.hole * 0.35;
                holes.push(rect(c[0] - s, c[1], c[0] + s, d + 1.0));
            }
        }
    }
    Ok((cut(body, &holes)?, n))
}

/// Unterkante der Kisten-Seite (alles unter der unteren Kante des unteren Schlitzes ist kleiner als 0)
const BIN_LOW: f64 = -3.0;
/// Kiste ohne Rückwand: zwei Seiten mit Nasen, dazwischen Boden und Vorderwand. Maße in der Seite: x nach vorn, y nach oben
fn bin(o: &Opts) -> Result<([Multi; 3], XY), String> {
    let (t, d, top) = (o.t, o.depth, o.top());
    let e = (0.9 * t).max(4.0);
    let (z, f) = (BIN_LOW + e, d - e - t);
    let high = o.front.clamp(e + t + 8.0, top - BIN_LOW);
    let inner = o.cols as f64 * o.px - t;
    if f < 15.0 || inner < 15.0 {
        return Err("small".into());
    }
    // Boden von der Platte bis zur Vorderwand, die Vorderwand steht auf ihm
    let (kf, kv) = (tabs(f - 1.0, 70.0, t), tabs(high - e - t, 70.0, t));
    let both = |w: f64, len: f64, k: &[XY]| -> Vec<Multi> { tenons([w, 0.0], [w, len], k, t).into_iter().chain(tenons([0.0, len], [0.0, 0.0], k, t)).collect() };
    let floor = with_tenons(rect(0.0, 0.0, inner, f - 1.0 + t), &both(inner, f - 1.0, &kf), o.tool)?;
    let front = with_tenons(rect(0.0, 0.0, inner, high - e - t), &both(inner, high - e - t, &kv), o.tool)?;
    let mut s = soften(&[[0.0, BIN_LOW], [d, BIN_LOW], [d, BIN_LOW + high], [(0.55 * d).max(o.back()), top], [0.0, top]], 3.0, 3.0_f64.max(o.tool / 2.0));
    flat_back(&mut s, BIN_LOW, top);
    let mut holes = mortises([1.0, z + t / 2.0], false, &kf, t, o.play, o.tool);
    holes.extend(mortises([f + t / 2.0, z + t], true, &kv, t, o.play, o.tool));
    Ok(([plate(with_tabs(o, s)?, &holes)?, floor, front], [f, z]))
}
/// so weit liegt die Mitte des Rundstabs vor der Platte
pub fn arm_out(o: &Opts) -> f64 {
    o.out.max(o.back() + (1.5 * o.t).clamp(6.0, 14.0) + o.rod / 2.0 + 0.25)
}
/// Arm mit einer Mulde, in die der Rundstab von oben gelegt wird; dazu die Höhe seiner Mitte
fn arm_for_rod(o: &Opts) -> Result<(Multi, f64), String> {
    let (b, top, r) = (o.back(), o.top(), o.rod / 2.0 + 0.25);
    let web = (1.5 * o.t).clamp(6.0, 14.0);
    let (lo, x) = (-3.0, arm_out(o));
    let (mid, end) = (lo + web + r, x + r + web);
    // vorn höher als die Mitte des Stabs, damit er nicht herausrollt
    let tip = mid + 0.9 * r + 4.0;
    let mut s = soften(&[[0.0, lo], [end, lo], [end, tip], [b, tip], [b, top], [0.0, top]], 3.0, 3.0_f64.max(o.tool / 2.0));
    flat_back(&mut s, lo, top);
    let m = with_tabs(o, s)?;
    Ok((cut(m, &[union(area_of(circle([x, mid], r)), &[rect(x - r, mid, x + r, tip + 1.0)])?])?, mid))
}

impl Opts {
    fn top(&self) -> f64 {
        self.pair() + self.neck() + 3.0
    }
}

pub fn wall(o: &Opts) -> Result<Wall, String> {
    let slots = slots_of(o);
    let g = o.slot_w();
    let mut screws = vec![];
    let e = o.edge / 2.0;
    let line = |len: f64| if len > 450.0 { vec![e, len / 2.0, len - e] } else { vec![e, len - e] };
    for x in line(o.w) {
        for y in line(o.h) {
            // Schrauben nur am Rand, in der Mitte sind die Schlitze
            if x == e || x == o.w - e || y == e || y == o.h - e {
                screws.push([x, y]);
            }
        }
    }
    let mut holes: Vec<Vec<XY>> = slots.iter().map(|s| slot(s[0] - g / 2.0, s[1], s[0] + g / 2.0, s[1] + o.slot, o.tool, [true; 4])).collect();
    holes.extend(screws.iter().map(|s| circle(*s, o.screw / 2.0)));
    // Löcher berühren sich nicht: ohne Flächen-Rechnung einsetzen
    let mut poly = vec![crate::flatkit::closed(round_rect(0.0, 0.0, o.w, o.h, o.radius))];
    poly.extend(holes.into_iter().map(crate::flatkit::closed));
    let mut out = Wall { discs: ((o.lip() + WALL_AIR) / o.t).ceil() as usize, neck: o.neck(), drop: o.drop(), top: o.top(), ..Default::default() };
    out.pieces.push(Piece { name: "board", area: vec![poly], n: 1 });
    if o.hooks > 0 {
        out.pieces.push(Piece { name: "hook", area: hook(o)?, n: o.hooks });
    }
    if o.shelves + o.racks > 0 {
        out.pieces.push(Piece { name: "bracket", area: bracket(o)?, n: 2 * (o.shelves + o.racks) });
    }
    for (name, n) in [("shelf", o.shelves), ("rack", o.racks)] {
        if n > 0 {
            let (area, k) = board_on(o, name == "rack")?;
            out.rack_holes = out.rack_holes.max(k);
            out.pieces.push(Piece { name, area, n });
        }
    }
    if o.bins > 0 {
        let ([side, floor, front], at) = bin(o)?;
        out.pieces.push(Piece { name: "binSide", area: side, n: 2 * o.bins });
        out.pieces.push(Piece { name: "binFloor", area: floor, n: o.bins });
        out.pieces.push(Piece { name: "binFront", area: front, n: o.bins });
        out.bin = Some(at);
    }
    if o.bars > 0 {
        let (area, mid) = arm_for_rod(o)?;
        out.pieces.push(Piece { name: "arm", area, n: 2 * o.bars });
        out.rod_at = mid;
    }
    let disc = vec![vec![crate::flatkit::closed(circle([0.0, 0.0], (o.screw / 2.0 + 4.0).max(7.0))), crate::flatkit::closed(circle([0.0, 0.0], o.screw / 2.0))]];
    out.pieces.push(Piece { name: "spacer", area: disc, n: screws.len() * out.discs });

    // von oben nach unten aufhängen: Ablagen, Halter, Kisten, Stangen, Haken
    let mut free: Vec<bool> = vec![true; slots.len()];
    let find = |q: XY| slots.iter().position(|s| (s[0] - q[0]).abs() < 1e-6 && (s[1] - q[1]).abs() < 1e-6);
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by(|a, b| slots[*b][1].total_cmp(&slots[*a][1]).then(slots[*a][0].total_cmp(&slots[*b][0])));
    let v = o.pair();
    let jobs = std::iter::repeat_n(("shelf", o.cols), o.shelves).chain(std::iter::repeat_n(("rack", o.cols), o.racks)).chain(std::iter::repeat_n(("bin", o.cols), o.bins)).chain(std::iter::repeat_n(("bar", o.cols), o.bars)).chain(std::iter::repeat_n(("hook", 0), o.hooks));
    for (name, cols) in jobs {
        let hit = order.iter().copied().find_map(|i| {
            let s = slots[i];
            // Ablagen und Halter belegen auch die Schlitze zwischen ihren Trägern
            let need: Option<Vec<usize>> = if cols == 0 { [0.0, v].iter().map(|d| find([s[0], s[1] + d])).collect() } else { (0..=cols).flat_map(|c| [0.0, v].map(|d| [s[0] + c as f64 * o.px, s[1] + d])).map(find).collect() };
            need.filter(|n| n.iter().all(|k| free[*k])).map(|n| (i, n))
        });
        match hit {
            Some((i, need)) => {
                need.iter().for_each(|k| free[*k] = false);
                // was dazwischen liegt (versetztes Raster), ist auch verdeckt
                let (a, b) = (slots[i], [slots[i][0] + cols as f64 * o.px, slots[i][1] + v]);
                slots.iter().enumerate().filter(|(_, s)| s[0] > a[0] - 1e-6 && s[0] < b[0] + 1e-6 && s[1] > a[1] - 1e-6 && s[1] < b[1] + 1e-6).for_each(|(k, _)| free[k] = false);
                out.hung.push(Hung { name, at: slots[i] });
            }
            None => out.no_room += 1,
        }
    }
    (out.slots, out.screws) = (slots, screws);
    Ok(out)
}

#[cfg(test)]
pub(crate) fn defaults() -> Opts {
    Opts { w: 280.0, h: 280.0, t: 4.0, play: 0.2, grid: "straight".into(), px: 35.0, py: 35.0, slot: 16.0, edge: 20.0, radius: 8.0, screw: 4.5, hooks: 4, hook_l: 30.0, hook_tip: 10.0, shelves: 1, racks: 1, cols: 3, depth: 60.0, hole: 16.0, open: false, bins: 0, front: 32.0, bars: 0, rod: 12.0, out: 45.0, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{moved, span, wood};
    use crate::polyclip::{run, Op};

    fn piece<'a>(w: &'a Wall, n: &str) -> &'a Piece {
        w.pieces.iter().find(|p| p.name == n).unwrap()
    }

    /// Boden und Vorderwand sitzen in den Seiten, nichts steckt im anderen, und der Rundstab liegt in seiner Mulde
    #[test]
    fn bins_and_bars_go_together() {
        use crate::kit::{clash, Piece as K, Place};
        for (tool, t, cols, depth, front) in [(0.0, 4.0, 3, 60.0, 32.0), (3.0, 6.0, 4, 90.0, 60.0), (2.0, 3.0, 1, 40.0, 10.0), (0.0, 4.0, 2, 120.0, 45.0)] {
            let o = Opts { tool, t, cols, depth, front, bins: 1, bars: 1, shelves: 0, racks: 0, hooks: 0, ..defaults() };
            let w = wall(&o).unwrap();
            assert_eq!((w.no_room, w.hung.len()), (0, 2));
            let [f, z] = w.bin.unwrap();
            // Seiten senkrecht zur Platte, x nach rechts, y nach vorn
            let at = |x: f64| Place { o: [x, 0.0, 0.0], u: [0.0, 1.0, 0.0], v: [0.0, 0.0, 1.0] };
            let inner = cols as f64 * o.px - t;
            let kit = vec![
                K::new("s", piece(&w, "binSide").area.clone(), vec![at(0.0), at(inner + t)]),
                K::new("f", piece(&w, "binFloor").area.clone(), vec![Place { o: [t, 1.0, z], u: [1.0, 0.0, 0.0], v: [0.0, 1.0, 0.0] }]),
                K::new("v", piece(&w, "binFront").area.clone(), vec![Place { o: [t, f + t, z + t], u: [1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] }]),
            ];
            assert_eq!(clash(&kit, t, 0.02), None, "{tool} {t}");
            for p in &w.pieces {
                assert_eq!(p.area.len(), 1, "{} ein Stück", p.name);
                let th = crate::flatkit::thinnest(&p.area).map_or(9.0, |t| t.0);
                assert!(th > 2.4, "{} {tool} {t}: {th}", p.name);
            }
            // der Stab liegt auf Holz und wird vorn gehalten
            let a = &piece(&w, "arm").area;
            let x = arm_out(&o);
            assert!(!inside(a, x, w.rod_at) && inside(a, x, w.rod_at - 6.5) && inside(a, x + 7.0, w.rod_at + 2.0));
        }
        fn inside(m: &Multi, x: f64, y: f64) -> bool {
            m.iter().flatten().filter(|r| crate::polyoffset::point_in_poly(x, y, r)).count() % 2 == 1
        }
        // ohne Kisten und Stangen bleibt alles wie vorher
        let w = wall(&defaults()).unwrap();
        assert!(w.bin.is_none() && w.pieces.iter().all(|p| !p.name.starts_with("bin") && p.name != "arm"));
    }

    #[test]
    fn slots_stand_in_the_middle_of_the_board() {
        let o = defaults();
        let w = wall(&o).unwrap();
        // (280 − 40 − 4,2) / 35 = 6,7 → 7 nebeneinander; (240 − 16) / 35 = 6,4 → 7 übereinander
        assert_eq!(w.slots.len(), 49);
        assert_eq!((w.slots[0], w.slots[48]), ([35.0, 27.0], [245.0, 237.0]));
        assert_eq!(w.screws.len(), 4);
        // Fläche: Platte ohne Ecken, Schlitze und Schrauben-Löcher
        let q = std::f64::consts::PI;
        let want = 280.0 * 280.0 - 64.0 * (4.0 - q) - 49.0 * 4.2 * 16.0 - 4.0 * q * 2.25 * 2.25;
        assert!((wood(&piece(&w, "board").area) - want).abs() < 2.0);
        let w = wall(&Opts { grid: "offset".into(), ..o }).unwrap();
        assert_eq!(w.slots.len(), 4 * 7 + 3 * 6);
        assert_eq!(w.slots[7], [52.5, 62.0]);
    }

    /// Der Haken geht durch die Schlitze und hält dahinter: gerechnet mit der Platte von der Seite
    #[test]
    fn a_hook_goes_in_and_holds() {
        for (grid, tool) in [("straight", 0.0), ("offset", 0.0), ("straight", 3.0)] {
            let o = Opts { grid: grid.into(), tool, ..defaults() };
            let v = o.pair();
            // Holz der Platte in der Ebene des Hakens: alles außer den beiden Schlitzen, x von −4 bis 0
            let plate = cut(rect(-o.t, -100.0, 0.0, 300.0), &[rect(-9.0, 0.0, 9.0, o.slot), rect(-9.0, v, 9.0, v + o.slot)]).unwrap();
            let w = wall(&o).unwrap();
            for name in ["hook", "bracket"] {
                let m = &piece(&w, name).area;
                assert_eq!(m.len(), 1, "{name} ein Stück");
                let hit = |d: XY| run(Op::Intersection, &[moved(m, d), plate.clone()]).map_or(0.0, |x| wood(&x));
                // eingesetzt: nichts steckt im Holz
                assert!(hit([0.0, 0.0]) < 1e-3, "{grid} {name} {}", hit([0.0, 0.0]));
                // angehoben um die Nase: lässt sich bis nach vorn herausziehen
                for x in [0.0, 2.0, 5.0, 9.0, 14.0] {
                    assert!(hit([x, w.drop]) < 1e-3, "{grid} {name} {x}: {}", hit([x, w.drop]));
                }
                // ohne Anheben hält die Nase dahinter: Breite des Wegs mal Höhe der beiden Nasen
                assert!(hit([2.0, 0.0]) > 2.0 * 1.5 * w.drop, "{grid} {name}");
                // und tiefer geht es nicht: der Hals liegt auf
                assert!(hit([0.0, -0.5]) > 1.0);
            }
        }
    }

    #[test]
    fn shelf_and_brackets_fit_together() {
        for tool in [0.0, 3.0] {
            let o = Opts { tool, ..defaults() };
            let w = wall(&o).unwrap();
            let b = span(&piece(&w, "bracket").area);
            // Zapfen so hoch wie das Brett dick
            assert!((b[3] - w.top - o.t).abs() < 1e-6);
            // drei Abstände, zwei Überstände, eine Trägerdicke
            let s = span(&piece(&w, "shelf").area);
            assert!((s[2] - (3.0 * 35.0 + 24.0 + 4.0)).abs() < 1e-6 && (s[3] - 60.0).abs() < 1e-6, "{s:?}");
            assert_eq!(piece(&w, "shelf").area[0].len(), 1 + 4);
            // Halter: frei sind 105 − 4,2 − 10 = 90,8 mm; (90,8 + 5) / 21 = 4,56
            assert_eq!(w.rack_holes, 4);
            assert_eq!(piece(&w, "rack").area[0].len(), 1 + 4 + 4);
            assert_eq!((piece(&w, "bracket").n, piece(&w, "hook").n), (4, 4));
        }
        // nach vorn offen: keine Löcher mehr, aber weiter ein Stück
        let w = wall(&Opts { open: true, ..defaults() }).unwrap();
        assert_eq!((piece(&w, "rack").area.len(), piece(&w, "rack").area[0].len()), (1, 5));
    }

    #[test]
    fn everything_hangs_without_sharing_a_slot() {
        for grid in GRIDS {
            let o = Opts { grid: grid.into(), ..defaults() };
            let w = wall(&o).unwrap();
            assert_eq!((w.hung.len() + w.no_room, w.no_room), (6, 0), "{grid}");
            for (i, a) in w.hung.iter().enumerate() {
                assert!(w.hung[..i].iter().all(|b| a.at != b.at));
                assert!(w.slots.contains(&[a.at[0], a.at[1] + o.pair()]));
            }
        }
        let w = wall(&Opts { hooks: 40, ..defaults() }).unwrap();
        assert!(w.no_room > 0);
        // Platz hinter der Platte: Nase 4 mm und 2 mm Luft = 2 Scheiben zu 4 mm
        assert_eq!((w.discs, piece(&w, "spacer").n), (2, 8));
        // zu kleine Platte: keine Schlitze, kein Absturz
        assert!(wall(&Opts { w: 30.0, h: 30.0, ..defaults() }).unwrap().slots.is_empty());
    }
}
