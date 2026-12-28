//! LICHTERHÄUSER UND MODELLHÄUSER: zwei Giebelplatten, dazwischen Boden, Seiten und zwei Dachbretter, alles mit Zapfen.
//! * „house", „timber" (Fachwerk graviert) und „stable" (vorn offen): das Dach sitzt auf den Giebeln und steht über.
//! * „cabin" (Blockhaus) und „barn" (Scheune) sind Häuser mit geritzten Balken oder Brettern.
//! * „town" (Treppengiebel), „church" (Turm in der Front) und „mill" (Bockwindmühle): die Front ist höher als das Dach, die Bretter
//!   stecken mit Zapfen in schrägen Schlitzen der beiden Platten. Die Flügel der Mühle drehen sich auf einem Rundholz.
//! * „castle": ein Turm mit Zinnen, statt des Dachs liegt oben eine Plattform.
//! Am First stoßen die Bretter mit geraden Kanten aneinander: das linke ist um die Dicke länger. Das geht ab 45 Grad Neigung.
//!
//! Lage: Breite = x, Tiefe = y (vorn 0), Höhe = z, Platten in mm.
use crate::flatkit::{area_of, circle, cut, rect, ribbon, slot, soften, span, turned, union, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::nameconnect::ScoreLine;
use crate::polyclip::{run, Multi, Op};
use std::f64::consts::PI;

pub const KINDS: [&str; 9] = ["house", "cabin", "timber", "town", "church", "mill", "barn", "stable", "castle"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Breite der Front, Tiefe innen zwischen den Giebeln, Höhe bis zur Traufe
    pub w: f64,
    pub d: f64,
    pub h: f64,
    /// Neigung des Dachs in Grad, 45 bis 65
    pub pitch: f64,
    /// Stockwerke, Fenster je Stockwerk vorn und an der Seite
    pub floors: usize,
    pub cols: usize,
    pub side: usize,
    pub bars: bool,
    pub door: bool,
    /// auch hinten Fenster (im Erdgeschoss nie)
    pub back: bool,
    pub chimney: bool,
    /// Dachziegel ritzen
    pub tiles: bool,
    /// Ø der Öffnung im Boden für ein Licht, 0 = geschlossen
    pub light: f64,
    /// Loch für ein Kabel hinten
    pub cable: bool,
    /// Rundholz für die Flügel der Mühle
    pub rod: f64,
    /// Platz für einen Schriftzug über den Fenstern
    pub sign: bool,
    pub eave: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct House {
    pub pieces: Vec<Piece>,
    /// Teil und Feld für den Schriftzug
    pub text: Option<(usize, [f64; 4])>,
    pub size: V3,
    /// Öffnung im Boden, wie sie wirklich wird
    pub light: f64,
    /// Höhe der Tür (0 = ohne)
    pub door: f64,
    pub windows: usize,
    /// Fenster fehlen, weil der Fräser nicht hineinpasst; Sprossen fehlen, weil die Scheiben zu klein würden
    pub lost: bool,
    pub no_bars: bool,
    /// Rundholz der Mühle: vorderes Ende und Länge nach hinten
    pub rods: Vec<(V3, f64)>,
}

/// alles, was sich Front, Rückseite und Seiten teilen
struct Plan {
    mid: f64,
    tan: f64,
    sin: f64,
    cos: f64,
    /// Seitenwand und Boden liegen so weit innen
    inset: f64,
    /// Oberkante Boden
    z0: f64,
    lip: f64,
    /// Feld für Fenster zwischen den Seiten
    xl: f64,
    xr: f64,
    /// Höhe eines Stockwerks, Fenster breit und hoch
    fh: f64,
    win: XY,
    band: f64,
    /// Holz über den Schlitzen der Dachbretter
    web: f64,
    tall: bool,
}
impl Plan {
    fn new(o: &Opts) -> Result<Plan, String> {
        let a = o.pitch.to_radians();
        let inset = 1.2 * o.t;
        let z0 = inset + o.t;
        let lip = (0.7 * o.t).max(2.0);
        let (xl, xr) = (inset + o.t + lip, o.w - inset - o.t - lip);
        let floors = if matches!(o.kind.as_str(), "church" | "stable" | "mill" | "barn") { 1 } else { o.floors.max(1) };
        let fh = (o.h - z0) / floors as f64;
        let cw = (xr - xl) / o.cols.max(1) as f64;
        if cw < 5.0 || fh < 9.0 || o.d < 6.0 * o.t || !(44.9..=66.0).contains(&o.pitch) {
            return Err("small".into());
        }
        let ww = (0.52 * cw).min(0.7 * fh);
        let band = if o.sign { (0.12 * o.w).clamp(5.0, 26.0) } else { 0.0 };
        Ok(Plan { mid: o.w / 2.0, tan: a.tan(), sin: a.sin(), cos: a.cos(), inset, z0, lip, xl, xr, fh, win: [ww, (1.35 * ww).min(0.55 * fh)], band, web: (0.9 * o.t).max(2.5), tall: matches!(o.kind.as_str(), "town" | "church" | "mill") })
    }
    /// Höhe des Giebels und Länge der Schräge
    fn rise(&self) -> f64 {
        self.mid * self.tan
    }
    fn slope(&self) -> f64 {
        self.mid / self.cos
    }
    /// halbe Breite, die in der Höhe `z` über der Traufe unter dem Dach frei ist (`edge` senkrecht zum Dach)
    fn half(&self, z: f64, edge: f64) -> f64 {
        self.mid - z / self.tan - edge / self.sin
    }
}

fn small<T>() -> Result<T, String> {
    Err("small".into())
}
/// Fenster in x0, z0, x1, z1: gerade, oben rund oder ganz rund, auf Wunsch mit einem Kreuz aus Sprossen
fn window(b: [f64; 4], shape: u8, bars: f64) -> Result<Multi, String> {
    let (w, cx) = (b[2] - b[0], (b[0] + b[2]) / 2.0);
    let ring = match shape {
        1 => {
            let r = w / 2.0;
            let zc = (b[3] - r).max(b[1]);
            let mut p = vec![[b[0], b[1]], [b[2], b[1]]];
            p.extend((0..=32).map(|i| PI * i as f64 / 32.0).map(|a| [cx + r * a.cos(), zc + r * a.sin()]));
            p
        }
        2 => circle([cx, (b[1] + b[3]) / 2.0], w / 2.0),
        _ => vec![[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]],
    };
    let m = area_of(ring);
    if bars <= 0.0 {
        return Ok(m);
    }
    // bei runden Bögen liegt die Querleiste dort, wo der Bogen anfängt
    let z = if shape == 1 { (b[3] - w / 2.0).max(b[1] + 0.4 * (b[3] - b[1])) } else { (b[1] + b[3]) / 2.0 };
    cut(m, &[rect(cx - bars / 2.0, b[1] - 1.0, cx + bars / 2.0, b[3] + 1.0), rect(b[0] - 1.0, z - bars / 2.0, b[2] + 1.0, z + bars / 2.0)])
}
/// Sprossen dieser Breite, 0 = dafür sind die Scheiben zu klein
fn bar(o: &Opts, w: f64, h: f64) -> f64 {
    let b = (0.09 * w).max(if o.tool > 0.0 { 2.0 } else { 1.4 }).min(5.0);
    if o.bars && (w - b) / 2.0 >= (o.tool * 1.05).max(2.0) && (h - b) / 2.0 >= (o.tool * 1.05).max(2.0) { b } else { 0.0 }
}

/// Öffnungen einer Wand, dazu die Rechtecke, die Gravuren frei lassen
#[derive(Default)]
struct Holes {
    cuts: Vec<Multi>,
    n: usize,
    lost: bool,
    no_bars: bool,
    door: f64,
}
impl Holes {
    fn add(&mut self, o: &Opts, b: [f64; 4], shape: u8) -> Result<(), String> {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        if w.min(h) < (o.tool * 1.05).max(1.5) {
            self.lost = true;
            return Ok(());
        }
        let s = bar(o, w, h);
        self.no_bars |= o.bars && s == 0.0;
        self.cuts.push(window(b, shape, s)?);
        self.n += 1;
        Ok(())
    }
}

/// Fenster eines Stockwerk-Rasters; `skip` = (Spalte, Stockwerk) bleibt frei
fn grid(o: &Opts, h: &mut Holes, x: XY, z0: f64, fh: f64, n: XY, win: XY, skip: &dyn Fn(usize, usize) -> bool, shape: u8) -> Result<(), String> {
    let cw = (x[1] - x[0]) / n[0].max(1.0);
    let ww = win[0].min(0.62 * cw);
    for k in 0..n[1] as usize {
        for i in 0..n[0] as usize {
            if skip(i, k) {
                continue;
            }
            let (cx, cz) = (x[0] + (i as f64 + 0.5) * cw, z0 + (k as f64 + 0.55) * fh);
            h.add(o, [cx - ww / 2.0, cz - win[1] / 2.0, cx + ww / 2.0, cz + win[1] / 2.0], shape)?;
        }
    }
    Ok(())
}

/// Umriss der Giebelplatte: Front oder Rückseite
fn outline(o: &Opts, p: &Plan, front: bool) -> Result<Multi, String> {
    let (w, h, mid) = (o.w, o.h, p.mid);
    let off = (o.t + p.web) / p.cos;
    let mirror = |right: Vec<XY>| {
        let mut r = right.clone();
        r.extend(right.iter().rev().map(|q| [w - q[0], q[1]]));
        r.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9);
        area_of(r)
    };
    Ok(match (o.kind.as_str(), front) {
        ("town", _) => {
            // Treppe: jede Stufe liegt über dem höchsten Punkt des Dachs in ihrem Bereich
            let n = 4;
            let cap = (0.09 * w).max(1.5 * p.web);
            let step = (mid - cap) / n as f64;
            let mut r = vec![[w, 0.0]];
            for i in 0..n {
                let z = h + (i + 1) as f64 * step * p.tan + off;
                r.push([w - i as f64 * step, z]);
                r.push([w - (i + 1) as f64 * step, z]);
            }
            r.push([mid + cap, h + p.rise() + off + 0.35 * step * p.tan]);
            mirror(r)
        }
        ("church", true) => {
            let (tw, top) = (tower(o), bells(o, p)[3] + p.web);
            let x = mid + tw / 2.0;
            let c = (0.055 * o.w).max(1.1 * o.t).max(3.0);
            let peak = top + tw / 2.0 * 62f64.to_radians().tan();
            // auf der Spitze ein Kreuz: die Spitze ist dort so breit wie sein Balken
            let foot = peak - c / 2.0 * 62f64.to_radians().tan();
            let r = vec![
                [w, 0.0], [w, h + off], [x, h + (w - x) * p.tan + off], [x, top], [mid + c / 2.0, foot], [mid + c / 2.0, foot + 2.4 * c], [mid + 2.0 * c, foot + 2.4 * c], [mid + 2.0 * c, foot + 3.4 * c],
                [mid + c / 2.0, foot + 3.4 * c], [mid + c / 2.0, foot + 5.2 * c],
            ];
            mirror(r)
        }
        ("church", false) | ("mill", _) => mirror(vec![[w, 0.0], [w, h + off], [mid, h + p.rise() + off]]),
        _ => mirror(vec![[w, 0.0], [w, h], [mid, h + p.rise()]]),
    })
}
/// Breite des Kirchturms
fn tower(o: &Opts) -> f64 {
    0.44 * o.w
}
/// Schallöffnung über dem First
fn bells(o: &Opts, p: &Plan) -> [f64; 4] {
    let (tw, z) = (tower(o), o.h + p.rise() + (o.t + p.web) / p.cos + 0.5 * p.web);
    [p.mid - 0.24 * tw, z, p.mid + 0.24 * tw, z + 0.72 * tw]
}

/// Höhe der Flügelachse einer Mühle
fn hub(o: &Opts, p: &Plan) -> f64 {
    o.h + p.band + (0.24 * p.rise()).max(o.rod / 2.0 + p.lip + 1.0)
}
/// Flügel der Mühle um den Ursprung: vier Arme, an jedem auf einer Seite ein Gitter
fn sails(o: &Opts, r: f64) -> Result<Multi, String> {
    let spar = (0.05 * r).max(1.4 * o.t).max(3.0);
    let web = (0.45 * spar).max(0.6 * o.t).max(2.0);
    let (from, wide) = (0.3 * r, 0.24 * r);
    let (mut wood, mut cuts) = (vec![], vec![area_of(circle([0.0, 0.0], o.rod / 2.0))]);
    let n = 4;
    let cell = [(r - from - web) / n as f64 - web, wide - web];
    for k in 0..4 {
        let put = |a: XY, b: XY| turned(vec![[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]]], PI / 2.0 * k as f64, [0.0, 0.0]);
        wood.push(area_of(put([0.0, -spar / 2.0], [r, spar / 2.0])));
        wood.push(area_of(put([from, 0.0], [r, spar / 2.0 + wide])));
        if cell[0].min(cell[1]) >= (1.05 * o.tool).max(2.0) {
            for i in 0..n {
                let x = from + web + i as f64 * (cell[0] + web);
                cuts.push(area_of(soften(&put([x, spar / 2.0], [x + cell[0], spar / 2.0 + cell[1]]), o.tool / 2.0, 0.0)));
            }
        }
    }
    plate(union(area_of(circle([0.0, 0.0], (o.rod / 2.0 + (1.2 * o.t).max(3.5)).max(0.9 * spar))), &wood)?, &cuts)
}

/// Öffnungen in Front oder Rückseite
fn openings(o: &Opts, p: &Plan, front: bool) -> Result<Holes, String> {
    let mut f = Holes::default();
    let (kind, mid, lip) = (o.kind.as_str(), p.mid, p.lip);
    // so viel Holz bleibt zwischen den Schlitzen des Bodens und der Tür
    let sill = (0.5 * lip).max(1.7) + 0.15 * o.tool;
    if kind == "stable" {
        if front {
            // Tor zwischen den Pfosten, oben mit schrägen Ecken; darüber das offene Dreieck
            let post = (0.045 * o.w).max(1.5 * o.t);
            let (a, b, z1) = (p.xl - lip + post, p.xr + lip - post, o.h - post);
            let k = 0.18 * (b - a);
            if b - a < 15.0 || z1 - p.z0 < 15.0 {
                return small();
            }
            f.cuts.push(area_of(vec![[a, p.z0 + sill], [b, p.z0 + sill], [b, z1 - k], [b - k, z1], [a + k, z1], [a, z1 - k]]));
            let z = o.h + p.band.max(0.4 * post);
            let half = p.half(z - o.h, 1.4 * post);
            if half > 0.12 * o.w {
                f.cuts.push(area_of(vec![[mid - half, z], [mid + half, z], [mid, z + half * p.tan]]));
            }
        } else if let Some(star) = crate::boxpattern::tile("star") {
            let r = ((p.rise() * p.cos - 2.0 * o.t) / (1.0 + p.cos)).min(0.16 * o.w);
            if r > 4.0 {
                f.cuts.push(area_of(crate::motifs::put(&star, [mid, o.h + r], 2.0 * r, 0.0)));
            }
        }
    } else if kind == "barn" {
        // im Giebel vorn die Luke fürs Heu, hinten ein rundes Fenster
        let (z, e) = (o.h + p.band + 1.5 * lip, 1.6 * o.t);
        if front {
            let a = (2.0 * p.half(z - o.h, e) / (1.0 + 2.0 / p.tan)).min(0.24 * o.w);
            if a >= (1.05 * o.tool).max(4.0) {
                f.cuts.push(rect(mid - a / 2.0, z, mid + a / 2.0, z + a));
            }
        } else if o.back {
            let r = (((p.rise() - (z - o.h)) * p.cos - e) / (1.0 + p.cos)).min(0.13 * o.w);
            if r > 2.5 {
                f.add(o, [mid - r, z, mid + r, z + 2.0 * r], 2)?;
            }
        }
    } else if kind == "mill" {
        if front {
            if o.door {
                let dw = (0.26 * o.w).min(0.42 * p.fh);
                f.door = (1.8 * dw).min(0.7 * p.fh);
                f.cuts.push(window([mid - dw / 2.0, p.z0 + sill, mid + dw / 2.0, p.z0 + sill + f.door], 1, 0.0)?);
            }
            // das Rundholz dreht sich in der Front
            let z = hub(o, p);
            if p.half(z - o.h, 1.5 * o.t + o.rod / 2.0) < 0.5 {
                return small();
            }
            f.cuts.push(area_of(circle([mid, z], ((o.rod + 0.8) / 2.0).max(o.tool / 2.0))));
        } else if o.back {
            let ww = (0.24 * o.w).min(0.4 * p.fh);
            f.add(o, [mid - ww / 2.0, p.z0 + 0.42 * p.fh, mid + ww / 2.0, p.z0 + 0.42 * p.fh + 1.3 * ww], 0)?;
        }
    } else if kind == "church" {
        if front {
            let tw = tower(o);
            if o.door {
                let (dw, dh) = (0.5 * tw, (0.95 * tw).min(0.72 * p.fh));
                f.door = dh;
                f.cuts.push(window([mid - dw / 2.0, p.z0 + sill, mid + dw / 2.0, p.z0 + sill + dh], 1, 0.0)?);
            }
            f.add(o, bells(o, p), 1)?;
            let ww = (0.6 * (mid - tw / 2.0 - p.xl)).min(0.3 * tw);
            if ww > 3.0 {
                for x in [(p.xl + mid - tw / 2.0) / 2.0, (p.xr + mid + tw / 2.0) / 2.0] {
                    f.add(o, [x - ww / 2.0, p.z0 + 0.3 * p.fh, x + ww / 2.0, p.z0 + 0.3 * p.fh + (2.6 * ww).min(0.5 * p.fh)], 1)?;
                }
            }
        }
        // Rosette unter dem First
        let room = p.rise() - p.band - lip;
        let r = ((room * p.cos - 1.4 * o.t) / (1.0 + p.cos)).min(0.17 * o.w);
        if (front || o.back) && r > 2.5 {
            let z = o.h + p.band + lip + r;
            f.add(o, [mid - r, z - r, mid + r, z + r], 2)?;
        }
    } else {
        let (cols, floors) = (o.cols.max(1), o.floors.max(1));
        let cw = (p.xr - p.xl) / cols as f64;
        if front || o.back {
            // die Tür steht in der Mitte, bei gerader Zahl rechts davon
            let dc = cols / 2;
            grid(o, &mut f, [p.xl, p.xr], p.z0, p.fh, [cols as f64, floors as f64], p.win, &|i, k| k == 0 && (!front || o.door && i == dc), 0)?;
            if front && o.door {
                let (dw, dh) = ((1.05 * p.win[0]).min(0.66 * cw), (0.72 * p.fh).min(2.0 * 1.05 * p.win[0]));
                let x = p.xl + (dc as f64 + 0.5) * cw;
                f.door = dh;
                f.cuts.push(rect(x - dw / 2.0, p.z0 + sill, x + dw / 2.0, p.z0 + sill + dh));
            }
            // unter dem Dach so viele, wie Platz haben
            for k in 0..6 {
                let z = p.band + lip + k as f64 * 0.9 * p.fh;
                let half = p.half(z + p.win[1], 1.4 * o.t);
                if half < p.win[0] / 2.0 {
                    let r = (((p.rise() - z) * p.cos - 1.4 * o.t) / (1.0 + p.cos)).min(p.win[0] / 2.0);
                    if k == 0 && r > 2.5 {
                        f.add(o, [p.mid - r, o.h + z, p.mid + r, o.h + z + 2.0 * r], 2)?;
                    }
                    break;
                }
                let n = (((2.0 * half - p.win[0]) / cw).floor() as usize + 1).min(cols.saturating_sub(k + 1).max(1));
                for i in 0..n {
                    let x = p.mid + (i as f64 - (n - 1) as f64 / 2.0) * cw;
                    f.add(o, [x - p.win[0] / 2.0, o.h + z, x + p.win[0] / 2.0, o.h + z + p.win[1]], 0)?;
                }
            }
        }
    }
    if !front && o.cable {
        let r = 4.0f64.max(o.tool / 2.0 + 0.1);
        if p.fh > 4.0 * r {
            f.cuts.push(area_of(circle([p.mid, p.z0 + lip + r], r)));
        }
    }
    Ok(f)
}

/// Balken eines Fachwerks: nur auf dem Holz und mit Abstand zu allen Öffnungen
fn on_wood(beams: Vec<Multi>, body: &Multi, holes: &[Multi]) -> Result<Multi, String> {
    let Some((first, rest)) = beams.split_first() else { return Ok(vec![]) };
    let all = union(first.clone(), rest)?;
    let inner: Multi = body.iter().filter_map(|q| q.first()).flat_map(|r| crate::polyoffset::offset_polygon(&r[..r.len() - 1], -0.6, 0.005)).map(|r| vec![crate::flatkit::closed(r)]).collect();
    let m = run(Op::Intersection, &[all, inner])?;
    let wide: Vec<Multi> = holes.iter().map(|h| crate::letterstencil::wider(h, 0.6)).collect::<Result<_, _>>()?;
    // Splitter, die beim Abziehen übrig bleiben, sieht niemand
    Ok(cut(m, &wide)?.into_iter().filter(|q| crate::flatkit::material(&vec![q.clone()]) > 1.5).collect())
}
fn beam_width(o: &Opts) -> f64 {
    (0.042 * o.w).clamp(2.0, 9.0)
}
/// Ständer, Riegel und Streben einer geraden Wand: x von `x[0]` bis `x[1]`, Stockwerke ab `z0`; `low` = unter Fenstern nur kurze Streben
fn frame(b: f64, x: XY, z0: f64, fh: f64, floors: usize, cols: usize, low: bool) -> Vec<Multi> {
    let mut l = vec![];
    let cw = (x[1] - x[0]) / cols.max(1) as f64;
    let top = z0 + fh * floors as f64;
    // Mitte der Riegel: unten und oben liegen sie ganz auf der Wand
    let rail = |k: usize| (z0 + k as f64 * fh).clamp(z0 + b / 2.0 + 0.6, top - b / 2.0);
    for k in 0..=floors {
        let z = rail(k);
        l.push(ribbon(&[[x[0] - 50.0, z], [x[1] + 50.0, z]], b));
    }
    for i in 0..=cols {
        let q = (x[0] + i as f64 * cw).clamp(x[0] + b / 2.0, x[1] - b / 2.0);
        l.push(ribbon(&[[q, rail(0)], [q, rail(floors)]], b));
        // Streben stützen jeden Ständer nach beiden Seiten ab
        let (up, out) = if low { (0.34 * fh, 0.3 * cw) } else { (0.78 * fh, 0.44 * cw) };
        for k in 0..floors {
            let z = rail(k);
            for s in [-1.0, 1.0] {
                let e = q + s * out;
                if e > x[0] && e < x[1] {
                    l.push(ribbon(&[[q, z + up], [e, z]], 0.8 * b));
                }
            }
        }
    }
    l
}
/// Fachwerk im Giebel
fn gable_frame(o: &Opts, p: &Plan, b: f64) -> Vec<Multi> {
    let mut l = vec![];
    // mit Schriftzug fangen Streben und Mittelsäule erst darüber an
    let (e, top, low) = (0.6 + b / 2.0, o.h + p.rise(), if p.band > 0.0 { p.band + b / 2.0 } else { 0.0 });
    for s in [-1.0, 1.0] {
        // Sparren gleich weit vom Rand
        let n = [-s * p.sin * e, -p.cos * e];
        l.push(ribbon(&[[p.mid + n[0], top + n[1]], [p.mid + s * p.mid + n[0], o.h + n[1]]], b));
        let lean = 0.62 * (1.0 - low / p.rise());
        l.push(ribbon(&[[p.mid + s * lean * p.mid, o.h + low], [p.mid + s * 0.2 * p.mid, o.h + 0.62 * p.rise()]], 0.8 * b));
    }
    if p.band > 0.0 {
        l.push(ribbon(&[[0.0, o.h + p.band + b / 2.0], [o.w, o.h + p.band + b / 2.0]], b));
    }
    let z = o.h + 0.66 * p.rise();
    l.push(ribbon(&[[0.0, z], [o.w, z]], b));
    l.push(ribbon(&[[p.mid, o.h + low], [p.mid, top]], b));
    l
}
/// Linie in kurze Stücke teilen und dort unterbrechen, wo `free` nein sagt
fn broken(pts: &[XY], free: &dyn Fn(XY) -> bool) -> Vec<ScoreLine> {
    let mut out = vec![];
    let mut now: Vec<XY> = vec![];
    for q in pts {
        if free(*q) {
            now.push(*q);
        } else if now.len() > 1 {
            out.push(ScoreLine { pts: std::mem::take(&mut now), closed: false });
        } else {
            now.clear();
        }
    }
    if now.len() > 1 {
        out.push(ScoreLine { pts: now, closed: false });
    }
    out
}
/// Dachziegel: Reihen aus Bögen, jede zweite um einen halben Ziegel versetzt. `y` = vom First zur Traufe
fn shingles(b: [f64; 4], keep: &[[f64; 4]]) -> Vec<ScoreLine> {
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let rows = (h / (h / 8.0).clamp(4.0, 16.0)).round().max(2.0);
    let step = h / rows;
    let n = (w / (1.15 * step)).round().max(2.0);
    let s = w / n;
    let free = |q: XY| keep.iter().all(|k| q[0] < k[0] - 0.8 || q[0] > k[2] + 0.8 || q[1] < k[1] - 0.8 || q[1] > k[3] + 0.8);
    let mut out = vec![];
    for j in 1..rows as usize {
        let (y, odd) = (b[1] + j as f64 * step, j % 2);
        let mut p: Vec<XY> = vec![];
        for i in 0..n as usize - odd {
            let x = b[0] + (i as f64 + 0.5 * odd as f64) * s;
            p.extend((if i == 0 { 0 } else { 1 }..=12).map(|k| PI * k as f64 / 12.0).map(|a| [x + s / 2.0 - s / 2.0 * a.cos(), y - 0.45 * step + 0.45 * step * a.sin()]));
        }
        out.extend(broken(&p, &free));
    }
    out
}
/// waagerechte Balken eines Blockhauses: `half` = halbe Breite des Holzes in dieser Höhe um `mid`
fn logs(mid: f64, z: XY, half: &dyn Fn(f64) -> f64, holes: &[Multi]) -> Vec<ScoreLine> {
    let n = ((z[1] - z[0]) / ((z[1] - z[0]) / 14.0).clamp(4.5, 14.0)).round().max(2.0);
    let boxes: Vec<[f64; 4]> = holes.iter().map(span).collect();
    let free = |q: XY| boxes.iter().all(|k| q[0] < k[0] - 0.8 || q[0] > k[2] + 0.8 || q[1] < k[1] - 0.8 || q[1] > k[3] + 0.8);
    (1..n as usize)
        .flat_map(|i| {
            let v = z[0] + (z[1] - z[0]) * i as f64 / n;
            let r = half(v);
            if r < 2.0 {
                return vec![];
            }
            let m = (2.0 * r / 0.5).ceil();
            broken(&(0..=m as usize).map(|k| [mid - r + 2.0 * r * k as f64 / m, v]).collect::<Vec<_>>(), &free)
        })
        .collect()
}
/// Mauersteine: Reihen mit versetzten Fugen
fn stones(b: [f64; 4], keep: &[[f64; 4]]) -> Vec<ScoreLine> {
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let rows = (h / (h / 16.0).clamp(5.0, 16.0)).round().max(2.0);
    let step = h / rows;
    let n = (w / (2.1 * step)).round().max(2.0);
    let free = |q: XY| keep.iter().all(|k| q[0] < k[0] - 0.8 || q[0] > k[2] + 0.8 || q[1] < k[1] - 0.8 || q[1] > k[3] + 0.8);
    let line = |a: XY, b: XY| {
        let m = ((b[0] - a[0]).hypot(b[1] - a[1]) / 0.5).ceil().max(1.0);
        broken(&(0..=m as usize).map(|k| k as f64 / m).map(|k| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]).collect::<Vec<_>>(), &free)
    };
    let mut out = vec![];
    for j in 0..rows as usize {
        let z = b[1] + j as f64 * step;
        if j > 0 {
            out.extend(line([b[0], z], [b[2], z]));
        }
        for i in 0..n as usize {
            let x = b[0] + (i as f64 + if j % 2 == 0 { 1.0 } else { 0.5 }) * w / n;
            if x < b[2] - 1.0 {
                out.extend(line([x, z + 0.4], [x, z + step - 0.4]));
            }
        }
    }
    out
}
/// Tor der Scheune: Feld und Balken (Rahmen, Mitte und in jedem Flügel ein Kreuz)
fn barn_door(o: &Opts, p: &Plan) -> ([f64; 4], Vec<Multi>) {
    let b = (0.5 * beam_width(o)).max(2.0);
    let (dw, dh) = (0.5 * o.w, (0.76 * p.fh).min(0.5 * o.w));
    let (x0, x1, z0, z1) = (p.mid - dw / 2.0, p.mid + dw / 2.0, p.z0 + 0.3 * p.lip + b / 2.0, p.z0 + 0.3 * p.lip + dh);
    let mut l = vec![ribbon(&[[x0, z0], [x1, z0]], b), ribbon(&[[x0, z1], [x1, z1]], b)];
    for x in [x0, p.mid, x1] {
        l.push(ribbon(&[[x, z0], [x, z1]], b));
    }
    for (a, c) in [(x0, p.mid), (p.mid, x1)] {
        l.push(ribbon(&[[a, z0], [c, z1]], 0.8 * b));
        l.push(ribbon(&[[a, z1], [c, z0]], 0.8 * b));
    }
    ([x0 - b / 2.0, z0 - b / 2.0, x1 + b / 2.0, z1 + b / 2.0], l)
}
/// senkrechte Bretter für Stall, Scheune und Mühle
fn boards(x: XY, z0: f64, top: &dyn Fn(f64) -> f64, holes: &[Multi]) -> Vec<ScoreLine> {
    let n = ((x[1] - x[0]) / 9.0).round().max(2.0);
    let boxes: Vec<[f64; 4]> = holes.iter().map(span).collect();
    let free = |q: XY| boxes.iter().all(|k| q[0] < k[0] - 0.8 || q[0] > k[2] + 0.8 || q[1] < k[1] - 0.8 || q[1] > k[3] + 0.8);
    (1..n as usize)
        .flat_map(|i| {
            let q = x[0] + (x[1] - x[0]) * i as f64 / n;
            let z1 = top(q);
            let m = ((z1 - z0) / 0.5).ceil().max(1.0);
            broken(&(0..=m as usize).map(|k| [q, z0 + (z1 - z0) * k as f64 / m]).collect::<Vec<_>>(), &free)
        })
        .collect()
}

pub fn house(o: &Opts) -> Result<House, String> {
    if o.kind == "castle" {
        return castle(o);
    }
    let p = Plan::new(o)?;
    let (w, d, h, t) = (o.w, o.d, o.h, o.t);
    let (rise, slope) = (p.rise(), p.slope());
    let along = |l: f64| tabs(l, 45.0, t);
    let ridge = [p.mid, h + rise];
    let mut out = House::default();
    // --- Boden und Seiten: Zapfen vorn und hinten
    let fl = w - 2.0 * p.inset;
    let wall = h + p.inset * p.tan - 0.4 - p.z0;
    let (ft, wt, mut rt) = (along(fl), along(wall), along(slope));
    if p.tall {
        // steiles Dach: am First bleibt Holz zwischen dem linken und dem rechten Schlitz stehen, an der Traufe bis zum Rand
        let low = (0.6 * t + 0.3 * o.tool) / p.cos;
        let high = (p.mid - t - 0.3 * o.tool) / p.cos - p.tan * t;
        let room = rt.get(1).map_or(high, |q| q[0] - t) - rt[0][1];
        let by = (low - rt[0][0]).min(room).max(0.0);
        rt[0] = rt[0].map(|v| v + by);
        let k = rt.len() - 1;
        let room = rt[k][0] - if k > 0 { rt[k - 1][1] + t } else { low };
        let by = (rt[k][1] - high).min(room).max(0.0);
        rt[k] = rt[k].map(|v| v - by);
    }
    // --- Giebelplatten
    let mut slots = mortises([p.inset, p.inset + t / 2.0], false, &ft, t, o.play, o.tool);
    for x in [p.inset, w - p.inset - t] {
        slots.extend(mortises([x + t / 2.0, p.z0], true, &wt, t, o.play, o.tool));
    }
    let mut on_roof = vec![];
    if p.tall {
        // schräge Schlitze: vom First s nach unten, n nach außen; das Brett liegt auf der Dachlinie
        for s in [1.0, -1.0] {
            for q in &rt {
                let e = o.play / 2.0;
                let mut r: Vec<XY> = slot(q[0] - e, -e, q[1] + e, t + e, o.tool, [true; 4]).into_iter().map(|v| [ridge[0] + s * (p.cos * v[0] + p.sin * v[1]), ridge[1] - p.sin * v[0] + p.cos * v[1]]).collect();
                if s < 0.0 {
                    r.reverse();
                }
                slots.push(area_of(r));
            }
        }
    } else {
        on_roof.extend(tenons([w, h], ridge, &rt, t));
        on_roof.extend(tenons(ridge, [0.0, h], &rt, t));
    }
    let text = [p.xl.max(p.mid - p.half(p.band, 1.6 * t)), h + 0.16 * p.band, 0.0, h + 0.94 * p.band];
    let text = [text[0], text[1], w - text[0], text[3]];
    let b = beam_width(o);
    for front in [true, false] {
        let body = with_tenons(outline(o, &p, front)?, &on_roof, o.tool)?;
        let f = openings(o, &p, front)?;
        let mut holes = slots.clone();
        holes.extend(f.cuts.iter().cloned());
        let area = plate(body.clone(), &holes)?;
        if area.len() != 1 {
            return small();
        }
        let mut q = Piece::new(if front { "vilFront" } else { "vilBack" }, area, vec![if front { Place::front([0.0, t, 0.0]) } else { Place { o: [w, t + d, 0.0], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] } }]);
        if o.kind == "timber" {
            let mut l = frame(b, [p.xl - p.lip + 0.6, p.xr + p.lip - 0.6], p.z0, p.fh, o.floors.max(1), o.cols.max(1), front || o.back);
            l.extend(gable_frame(o, &p, b));
            // Sprossen sollen nicht graviert werden: das ganze Fenster bleibt frei
            let mut keep: Vec<Multi> = slots.clone();
            keep.extend(f.cuts.iter().map(|m| { let s = span(m); rect(s[0], s[1], s[2], s[3]) }));
            if front && o.sign {
                keep.push(rect(text[0] - 0.5, text[1] - 0.4, text[2] + 0.5, text[3] + 0.2));
            }
            q.marks = on_wood(l, &outline(o, &p, front)?, &keep)?;
        }
        if o.kind == "stable" && !front {
            q.lines = boards([p.xl, p.xr], p.z0 + 1.0, &|x| h + (p.mid - (x - p.mid).abs()) * p.tan - 2.0 * t, &f.cuts);
        }
        let mut keep = f.cuts.clone();
        if front && o.sign {
            keep.push(rect(text[0], text[1], text[2], text[3]));
        }
        let under = |x: f64| h + (p.mid - (x - p.mid).abs()) * p.tan - 2.0 * t;
        match o.kind.as_str() {
            "barn" => {
                if front {
                    let (door, beams) = barn_door(o, &p);
                    q.marks = on_wood(beams, &outline(o, &p, true)?, &slots)?;
                    keep.push(rect(door[0], door[1], door[2], door[3]));
                }
                q.lines = boards([p.xl, p.xr], p.z0 + 1.0, &under, &keep);
            }
            "mill" => q.lines = boards([p.xl, p.xr], p.z0 + 1.0, &under, &keep),
            "cabin" => {
                keep.extend(slots.iter().cloned());
                q.lines = logs(p.mid, [0.0, h + rise], &|z| if z < h { p.mid - 1.0 } else { p.half(z - h, 1.2 * t) }, &keep);
            }
            _ => {}
        }
        if front {
            out.door = f.door;
            let s = span(&q.area);
            out.size = [w, d + 2.0 * t, s[3]];
        }
        (out.windows, out.lost, out.no_bars) = (out.windows + f.n, out.lost || f.lost, out.no_bars || f.no_bars);
        out.pieces.push(q);
    }
    if o.sign && text[2] - text[0] > 12.0 {
        out.text = Some((0, text));
    }
    // --- Seiten: links gespiegelt, damit die Gravur außen liegt
    let mut side = Holes::default();
    if o.side > 0 && o.kind != "stable" {
        let floors = if matches!(o.kind.as_str(), "church" | "barn" | "mill") { 1 } else { o.floors.max(1) };
        let (x, church) = ([p.lip, d - p.lip], o.kind == "church");
        let cw = (x[1] - x[0]) / o.side as f64;
        let win = match o.kind.as_str() {
            "church" => [(0.45 * cw).min(0.3 * p.fh), 0.58 * p.fh],
            "barn" | "mill" => [(0.4 * cw).min(0.32 * p.fh), 0.3 * p.fh],
            _ => [p.win[0].min(0.52 * cw), p.win[1]],
        };
        grid(o, &mut side, x, 0.0, p.fh, [o.side as f64, floors as f64], win, &|_, _| false, u8::from(church))?;
    }
    let mut tn = tenons([0.0, wall], [0.0, 0.0], &wt, t);
    tn.extend(tenons([d, 0.0], [d, wall], &wt, t));
    let area = plate(with_tenons(rect(0.0, 0.0, d, wall), &tn, o.tool)?, &side.cuts)?;
    if area.len() != 1 {
        return small();
    }
    let mut q = Piece::new("vilSide", area, vec![Place::side([w - p.inset - t, t, p.z0]), Place { o: [p.inset + t, t + d, p.z0], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }]);
    if o.kind == "timber" {
        let keep: Vec<Multi> = side.cuts.iter().map(|m| { let s = span(m); rect(s[0], s[1], s[2], s[3]) }).collect();
        q.marks = on_wood(frame(b, [0.6, d - 0.6], 0.0, p.fh, o.floors.max(1), o.side.max(2), o.side > 0), &rect(0.0, 0.0, d, wall), &keep)?;
    }
    match o.kind.as_str() {
        "stable" | "barn" | "mill" => q.lines = boards([0.0, d], 1.0, &|_| wall - 1.0, &side.cuts),
        "cabin" => q.lines = logs(d / 2.0, [0.0, wall], &|_| d / 2.0 - 1.0, &side.cuts),
        _ => {}
    }
    (out.windows, out.lost, out.no_bars) = (out.windows + 2 * side.n, out.lost || side.lost, out.no_bars || side.no_bars);
    out.pieces.push(q);
    // --- Boden, auf Wunsch mit Öffnung für ein Licht
    let mut tn = tenons([0.0, 0.0], [fl, 0.0], &ft, t);
    tn.extend(tenons([fl, d], [0.0, d], &ft, t));
    out.light = o.light.min(fl - 2.0 * t - 2.0 * p.lip).min(d - 2.0 * p.lip);
    if out.light < 10.0_f64.max(o.tool * 1.1) {
        out.light = 0.0;
    }
    let mut area = with_tenons(rect(0.0, 0.0, fl, d), &tn, o.tool)?;
    if out.light > 0.0 {
        area = cut(area, &[area_of(circle([fl / 2.0, d / 2.0], out.light / 2.0))])?;
    }
    out.pieces.push(Piece::new("vilFloor", area, vec![Place::flat([p.inset, t, p.inset])]));
    // --- Dach
    let eave = if p.tall { 0.0 } else { o.eave };
    let len = if p.tall { d } else { d + 2.0 * t + 2.0 * eave };
    let low = slope + eave;
    // Schornstein: gleiche Platten nebeneinander, unten schräg, mit einem Zapfen im rechten Brett
    let n = 2;
    let (cw, xb) = ((0.13 * w).max(3.2 * t), (0.36 * len).max(eave + 2.5 * t + n as f64 * t / 2.0));
    let s0 = 0.22 * slope;
    let ct = [0.25 * cw / p.cos, 0.75 * cw / p.cos];
    let chimney = o.chimney && matches!(o.kind.as_str(), "house" | "cabin" | "timber" | "town") && s0 + cw / p.cos + t < slope && xb + n as f64 * t < len - eave - 2.0 * t;
    let line = o.tiles;
    for right in [true, false] {
        let extra = if right { 0.0 } else { t };
        let mut body = rect(0.0, -extra, len, low);
        let mut m = vec![];
        if p.tall {
            // diese Kante läuft von der Traufe zum First
            let up: Vec<XY> = rt.iter().rev().map(|q| [slope - q[1], slope - q[0]]).collect();
            let mut tn = tenons([0.0, slope], [0.0, 0.0], &up, t);
            tn.extend(tenons([len, 0.0], [len, slope], &rt, t));
            body = with_tenons(body, &tn, o.tool)?;
        } else {
            for y in [eave + t / 2.0, eave + 1.5 * t + d] {
                m.extend(mortises([y, 0.0], true, &rt, t, o.play, o.tool));
            }
        }
        if right && chimney {
            m.extend(mortises([xb, s0], true, &[ct], n as f64 * t, o.play, o.tool));
        }
        let mut keep: Vec<[f64; 4]> = m.iter().map(span).collect();
        if right && chimney {
            keep.push([xb - n as f64 * t / 2.0, s0, xb + n as f64 * t / 2.0, s0 + cw / p.cos]);
        }
        // rechts läuft x von hinten nach vorn, links von vorn nach hinten
        let y = if right { t + d + if p.tall { 0.0 } else { t + eave } } else if p.tall { t } else { -eave };
        let at = if right { Place { o: [ridge[0], y, ridge[1]], u: [0.0, -1.0, 0.0], v: [p.cos, 0.0, -p.sin] } } else { Place { o: [ridge[0], y, ridge[1]], u: [0.0, 1.0, 0.0], v: [-p.cos, 0.0, -p.sin] } };
        let mut q = Piece::new(if right { "vilRoofA" } else { "vilRoofB" }, plate(body, &m)?, vec![at]);
        if line {
            q.lines = shingles([1.0, -extra + 0.8, len - 1.0, low - 0.8], &keep);
        }
        out.pieces.push(q);
    }
    if chimney {
        let on = |s: f64| [ridge[0] + p.cos * s + p.sin * t, ridge[1] - p.sin * s + p.cos * t];
        let (a, e) = (on(s0), on(s0 + cw / p.cos));
        let top = ridge[1] + t / p.cos + 0.11 * w;
        let c = with_tenons(area_of(vec![a, e, [e[0], top], [a[0], top]]), &tenons(a, e, &[ct], t), o.tool)?;
        let y = t + d + if p.tall { 0.0 } else { t + eave } - xb + n as f64 * t / 2.0;
        out.pieces.push(Piece::new("vilChimney", c, (0..n).map(|i| Place::front([0.0, y - i as f64 * t, 0.0])).collect()));
        out.size[2] = out.size[2].max(top);
    }
    if o.kind == "mill" {
        // Flügel vor der Front, davor und dahinter je eine Scheibe auf dem Rundholz
        let z = hub(o, &p);
        let r = z - (0.05 * w).max(2.0);
        let ring = plate(area_of(circle([0.0, 0.0], o.rod / 2.0 + (1.2 * t).max(3.0))), &[area_of(circle([0.0, 0.0], o.rod / 2.0))])?;
        out.pieces.push(Piece::new("vilWasher", ring, vec![Place::front([p.mid, 0.0, z]), Place::front([p.mid, 2.0 * t, z])]));
        let (s, c) = (PI / 7.0).sin_cos();
        out.pieces.push(Piece::new("vilSails", sails(o, r)?, vec![Place { o: [p.mid, -t, z], u: [c, 0.0, s], v: [-s, 0.0, c] }]));
        out.rods.push(([p.mid, -2.0 * t - 1.0, z], 4.0 * t + 2.0));
        out.size[2] = out.size[2].max(z + r);
    }
    out.size[0] = w + 2.0 * (eave * p.cos + t * p.sin);
    out.size[1] = len.max(d + 2.0 * t);
    out.size[2] = out.size[2].max(ridge[1] + t / p.cos);
    Ok(out)
}

/// ein Turm mit Zinnen: vier Wände, unten der Boden, oben eine Plattform hinter den Zinnen
fn castle(o: &Opts) -> Result<House, String> {
    let o = &Opts { bars: false, ..o.clone() };
    let (w, d, h, t, tool) = (o.w, o.d, o.h, o.t, o.tool);
    let inset = 1.2 * t;
    let (z0, lip) = (inset + t, (0.7 * t).max(2.0));
    let (xl, xr) = (inset + t + lip, w - inset - t - lip);
    // Zinnen: außen steht immer eine, sie ist breiter als die Ecke mit dem Schlitz der Seitenwand
    let least = (0.1 * w).max(inset + t + 1.5 * lip).max(1.05 * tool);
    let odd = |l: f64| ((((l / least) as usize).max(1) - 1) / 2 * 2 + 1).max(1);
    let up = (0.1 * w).max(1.6 * t).max(4.0);
    // Oberkante der Plattform liegt etwas unter den Lücken
    let deck = h - t - (0.8 * t).max(2.5);
    let band = if o.sign { (0.12 * w).clamp(5.0, 26.0) } else { 0.0 };
    let floors = o.floors.max(1);
    let (fh, cols) = ((deck - lip - band - z0) / floors as f64, o.cols.max(1));
    let cw = (xr - xl) / cols as f64;
    if odd(w) < 3 || odd(d) < 3 || cw < 5.0 || fh < 10.0 {
        return small();
    }
    // von rechts nach links über die Zinnen
    let crown = |l: f64, z: f64| -> Vec<XY> {
        let n = odd(l);
        (0..n).flat_map(|i| [l * (n - i) as f64 / n as f64, l * (n - i - 1) as f64 / n as f64].map(|x| [x, if i % 2 == 0 { z + up } else { z }])).collect()
    };
    let along = |l: f64| tabs(l, 45.0, t);
    let (fl, dl, wall) = (w - 2.0 * inset, w - 2.0 * (inset + t) - 0.4, h - z0);
    let (ft, dt, wt) = (along(fl), along(dl), along(wall));
    let mut slots = mortises([inset, inset + t / 2.0], false, &ft, t, o.play, tool);
    slots.extend(mortises([inset + t + 0.2, deck + t / 2.0], false, &dt, t, o.play, tool));
    for x in [inset, w - inset - t] {
        slots.extend(mortises([x + t / 2.0, z0], true, &wt, t, o.play, tool));
    }
    // schmale Fenster wie Schießscharten
    let slit = |cw: f64| [(0.2 * cw).max(2.4).max(1.1 * tool), 0.5 * fh];
    let mut out = House { size: [w, d + 2.0 * t, h + up], ..Default::default() };
    let boxes = |m: &[Multi]| m.iter().map(span).collect::<Vec<_>>();
    let text = [xl, deck - lip - 0.92 * band, xr, deck - lip];
    for front in [true, false] {
        let mut f = Holes::default();
        let dc = cols / 2;
        if front || o.back {
            grid(o, &mut f, [xl, xr], z0, fh, [cols as f64, floors as f64], slit(cw), &|i, k| k == 0 && (!front || o.door && (i == dc || cols % 2 == 0 && i + 1 == dc)), 1)?;
        }
        if front && o.door {
            let dw = (0.3 * w).min(0.6 * fh / 0.75);
            f.door = (1.3 * dw).min(0.75 * fh);
            let sill = (0.5 * lip).max(1.7) + 0.15 * tool;
            f.cuts.push(window([w / 2.0 - dw / 2.0, z0 + sill, w / 2.0 + dw / 2.0, z0 + sill + f.door], 1, 0.0)?);
        }
        if !front && o.cable {
            let r = 4.0f64.max(tool / 2.0 + 0.1);
            if fh > 4.0 * r {
                f.cuts.push(area_of(circle([w / 2.0, z0 + lip + r], r)));
            }
        }
        let mut ring = vec![[0.0, 0.0], [w, 0.0]];
        ring.extend(crown(w, h));
        ring.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9);
        let mut holes = slots.clone();
        holes.extend(f.cuts.iter().cloned());
        let area = plate(area_of(ring), &holes)?;
        if area.len() != 1 {
            return small();
        }
        let at = if front { Place::front([0.0, t, 0.0]) } else { Place { o: [w, t + d, 0.0], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] } };
        let mut q = Piece::new(if front { "vilFront" } else { "vilBack" }, area, vec![at]);
        if o.tiles {
            let mut keep = boxes(&holes);
            if front && o.sign {
                keep.push(text);
            }
            q.lines = stones([1.0, 0.0, w - 1.0, h - 1.0], &keep);
        }
        if front {
            out.door = f.door;
        }
        (out.windows, out.lost) = (out.windows + f.n, out.lost || f.lost);
        out.pieces.push(q);
    }
    if o.sign && text[2] - text[0] > 12.0 {
        out.text = Some((0, text));
    }
    let mut side = Holes::default();
    if o.side > 0 {
        let cw = (d - 2.0 * lip) / o.side as f64;
        grid(o, &mut side, [lip, d - lip], 0.0, fh, [o.side as f64, floors as f64], slit(cw), &|_, _| false, 1)?;
    }
    let mut ring = vec![[0.0, 0.0], [d, 0.0]];
    ring.extend(crown(d, wall));
    ring.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9);
    let mut tn = tenons([0.0, wall], [0.0, 0.0], &wt, t);
    tn.extend(tenons([d, 0.0], [d, wall], &wt, t));
    let area = plate(with_tenons(area_of(ring), &tn, tool)?, &side.cuts)?;
    if area.len() != 1 {
        return small();
    }
    let mut q = Piece::new("vilSide", area, vec![Place::side([w - inset - t, t, z0]), Place { o: [inset + t, t + d, z0], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }]);
    if o.tiles {
        q.lines = stones([1.0, 0.0, d - 1.0, wall - 1.0], &boxes(&side.cuts));
    }
    (out.windows, out.lost) = (out.windows + 2 * side.n, out.lost || side.lost);
    out.pieces.push(q);
    let slab = |l: f64, at: &[XY]| -> Result<Multi, String> {
        let mut tn = tenons([0.0, 0.0], [l, 0.0], at, t);
        tn.extend(tenons([l, d], [0.0, d], &at.iter().map(|q| [l - q[1], l - q[0]]).collect::<Vec<_>>(), t));
        with_tenons(rect(0.0, 0.0, l, d), &tn, tool)
    };
    out.light = o.light.min(fl - 2.0 * t - 2.0 * lip).min(d - 2.0 * lip);
    if out.light < 10.0_f64.max(tool * 1.1) {
        out.light = 0.0;
    }
    let mut floor = slab(fl, &ft)?;
    if out.light > 0.0 {
        floor = cut(floor, &[area_of(circle([fl / 2.0, d / 2.0], out.light / 2.0))])?;
    }
    out.pieces.push(Piece::new("vilFloor", floor, vec![Place::flat([inset, t, inset])]));
    out.pieces.push(Piece::new("vilDeck", slab(dl, &dt)?, vec![Place::flat([inset + t + 0.2, t, deck])]));
    Ok(out)
}

pub fn preset(kind: &str) -> Opts {
    let (w, d, h, pitch, floors, cols, side) = match kind {
        "cabin" => (110.0, 90.0, 52.0, 45.0, 1, 3, 2),
        "mill" => (72.0, 80.0, 88.0, 60.0, 1, 1, 1),
        "barn" => (120.0, 130.0, 70.0, 48.0, 1, 1, 3),
        "castle" => (96.0, 90.0, 130.0, 50.0, 3, 3, 3),
        "timber" => (100.0, 100.0, 78.0, 52.0, 2, 3, 3),
        "town" => (84.0, 90.0, 110.0, 55.0, 3, 3, 2),
        "church" => (90.0, 130.0, 72.0, 55.0, 1, 1, 4),
        "stable" => (160.0, 90.0, 80.0, 45.0, 1, 1, 0),
        _ => (90.0, 90.0, 70.0, 50.0, 2, 3, 3),
    };
    let stable = kind == "stable";
    Opts { kind: kind.into(), w, d, h, pitch, floors, cols, side, bars: true, door: true, back: false, chimney: true, tiles: true, light: if stable { 0.0 } else { 42.0 }, cable: !stable, rod: 5.0, sign: false, eave: 8.0, t: 3.0, play: 0.1, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::{clash, inside};

    #[test]
    fn every_house_goes_together() {
        for kind in KINDS {
            for (k, t, tool, pitch, sign) in [(1.0, 3.0, 0.0, 0.0, false), (1.0, 3.0, 0.0, 45.0, true), (2.0, 6.0, 3.0, 60.0, true), (0.7, 2.0, 0.0, 65.0, false), (3.0, 4.0, 3.0, 50.0, true)] {
                let p = preset(kind);
                let o = Opts { w: p.w * k, d: p.d * k, h: p.h * k, t, tool, pitch: if pitch > 0.0 { pitch } else { p.pitch }, sign, back: sign, eave: 8.0 * k, ..p };
                let name = format!("{kind} {k} {t} {tool} {pitch}");
                let s = house(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                for q in &s.pieces {
                    assert_eq!(q.area.len(), 1, "{name} {}", q.name);
                    let th = thinnest(&q.area).unwrap_or((9.0, [0.0; 2]));
                    assert!(th.0 > 1.35, "{name} {}: {th:?}", q.name);
                    assert!(q.marks.iter().flatten().flatten().all(|v| inside(&q.area, v[0], v[1])), "{name} {}", q.name);
                    // geritzt wird nur auf dem Holz
                    for v in q.lines.iter().flat_map(|l| &l.pts) {
                        assert!(inside(&q.area, v[0], v[1]), "{name} {}: {v:?}", q.name);
                    }
                }
                assert_eq!(s.text.is_some(), sign, "{name}");
                if let Some((i, b)) = s.text {
                    assert!((0..=30).all(|k| (0..=4).all(|j| inside(&s.pieces[i].area, b[0] + (b[2] - b[0]) * k as f64 / 30.0, b[1] + (b[3] - b[1]) * j as f64 / 4.0))), "{name}: {b:?}");
                }
                assert!(!s.lost, "{name}");
                assert_eq!(s.marks(), kind == "timber" || kind == "barn", "{name}");
                assert_eq!(s.pieces.iter().any(|q| q.name == "vilChimney"), ["house", "cabin", "timber", "town"].contains(&kind), "{name}");
                assert_eq!(s.rods.len(), usize::from(kind == "mill"), "{name}");
            }
        }
        assert!(house(&Opts { w: 20.0, ..preset("house") }).is_err());
        assert!(house(&Opts { h: 12.0, ..preset("town") }).is_err());
        assert!(house(&Opts { pitch: 30.0, ..preset("house") }).is_err());
    }
    impl House {
        fn marks(&self) -> bool {
            self.pieces.iter().any(|q| !q.marks.is_empty())
        }
    }

    /// Kirche und Stadthaus mit steilem Dach: am First und bis zum Rand bleibt etwa die Dicke der Platte stehen
    #[test]
    fn steep_roofs_keep_wood_around_their_slots() {
        for kind in ["church", "town", "mill"] {
            for w in (90..260).step_by(7) {
                for (t, tool) in [(3.0, 0.0), (4.0, 1.0), (6.0, 2.0)] {
                    for pitch in [55.0, 64.0, 65.0] {
                        let mid = w as f64 / 2.0;
                        let o = Opts { w: w as f64, h: 0.6 * w as f64 + 20.0, d: 0.7 * w as f64 + 30.0, pitch, t, tool, ..preset(kind) };
                        let s = house(&o).unwrap();
                        let back = s.pieces.iter().find(|q| q.name == "vilBack").unwrap();
                        // schräge Schlitze: keine ihrer langen Seiten steht senkrecht oder waagerecht
                        let slots: Vec<_> = back.area[0][1..].iter().filter(|r| r.windows(2).any(|e| { let d = [(e[1][0] - e[0][0]).abs(), (e[1][1] - e[0][1]).abs()]; d[0].hypot(d[1]) > 1.5 * t && d[0].min(d[1]) > 0.3 * d[0].max(d[1]) })).collect();
                        assert!(slots.len() >= 2, "{kind} {w} {t} {pitch}");
                        let x = slots.iter().flat_map(|r| r.iter()).map(|q| (q[0] - mid).abs());
                        let (near, far) = x.fold((f64::MAX, 0.0_f64), |b, v| (b.0.min(v), b.1.max(v)));
                        assert!(near > 0.5 * t && far < mid - 0.8 * t, "{kind} {w} {t} {pitch}: {near} {far} {mid}");
                    }
                }
            }
        }
    }
    /// von Hand: 90 breit, Traufe 70, 45 Grad, Platten 3: der First liegt innen bei 115, das Dach ist senkrecht 3 · √2 dick
    #[test]
    fn sizes_by_hand() {
        let o = Opts { pitch: 45.0, chimney: false, ..preset("house") };
        let s = house(&o).unwrap();
        assert!((s.size[2] - (115.0 + 3.0 * 2f64.sqrt())).abs() < 1e-9, "{:?}", s.size);
        // 90 + 2 · 3 + 2 · 8 tief
        assert!((s.size[1] - 112.0).abs() < 1e-9);
        // zwei Stockwerke mit je drei Fenstern, unten statt des mittleren die Tür; darüber eins oder zwei, an jeder Seite sechs
        let gable = s.windows - 5 - 12;
        assert!((1..=2).contains(&gable), "{}", s.windows);
        assert_eq!(s.light, 42.0);
        assert!(s.door > 18.0 && s.door < 32.0, "{}", s.door);
        // ein kleines Haus bekommt eine kleinere Öffnung oder keine
        let n = house(&Opts { w: 50.0, d: 40.0, h: 40.0, ..o.clone() }).unwrap();
        assert!(n.light > 20.0 && n.light < 40.0, "{}", n.light);
        // mit einem dicken Fräser fallen Sprossen und dann die Fenster weg
        let m = house(&Opts { tool: 6.0, ..o.clone() }).unwrap();
        assert!(m.no_bars && !m.lost);
        assert!(house(&Opts { tool: 14.0, ..o }).unwrap().lost);
    }

    #[test]
    #[ignore = "zeichnet alle Teile zum Anschauen"]
    fn draw() {
        let mut s = String::new();
        let mut y = 0.0;
        for kind in KINDS {
            let mut x = 0.0;
            let mut high: f64 = 0.0;
            for q in house(&Opts { sign: kind == "timber", ..preset(kind) }).unwrap().pieces {
                let b = span(&q.area);
                let g = |r: &Vec<XY>| r.iter().map(|v| format!("{:.2},{:.2}", x + v[0] - b[0], y + b[3] - v[1])).collect::<Vec<_>>().join(" L");
                for (m, c) in [(&q.area, "#e7c793"), (&q.marks, "#7a4a22")] {
                    let d: String = m.iter().flatten().map(|r| format!("M{}Z", g(r))).collect();
                    s += &format!(r##"<path d="{d}" fill="{c}" fill-rule="evenodd" stroke="#333" stroke-width=".3"/>"##);
                }
                for l in &q.lines {
                    s += &format!(r##"<path d="M{}" fill="none" stroke="#7a4a22" stroke-width=".4"/>"##, g(&l.pts));
                }
                x += b[2] - b[0] + 8.0;
                high = high.max(b[3] - b[1]);
            }
            y += high + 10.0;
        }
        std::fs::write("look.svg", format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-5 -5 1000 {}"><rect x="-5" y="-5" width="1000" height="{}" fill="white"/>{s}</svg>"##, y + 10.0, y + 10.0)).unwrap();
    }
}
