//! DEKO-AUFSTELLER – eine stehende Silhouette für jeden Anlass: ein Rahmen (Herz, Kreis, Stern, Bogen …) mit offener
//! Mitte und davor eine Figur (Teddy, Hase, Schneemann, Torte …), alles ein Stück. Unten sitzt eine Lasche, die in den
//! Schlitz eines Sockels aus ein oder zwei abgerundeten Platten gesteckt wird. Die Figur bekommt ihre Einzelheiten
//! (Augen, Nase, Schleife, Pfoten …) als Gravur, kleine Herzen/Sterne sitzen auf dem Rahmen. Wahlweise hält der Rahmen
//! ein Foto: hinten aufgeklebt (Rückwand) oder von oben eingeschoben (Zwischenlage mit Tasche + Rückwand).
//!
//! Alle Motive sind eigene Zeichnungen aus Kreisen, Ellipsen und Bändern. Gerechnet wird in mm, Y nach oben; die
//! Figuren werden zuerst in Einheiten (Höhe 1) gebaut und dann auf ihre Größe gebracht.

use crate::contours::{join, ALL};
use crate::nameconnect::{bounds, clip_lines, edge_dist, grow, in_region, outline_lines, union, Bounds, ScoreLine, XY};
use crate::ornament::{biggest, capsule, fit_text, line_baselines, motif, OrnamentText};
use crate::polyclip::{self, Multi, Op};
use std::f64::consts::PI;

/// Anlässe – jeder setzt Rahmen, Figur und Verzierung (danach frei änderbar)
pub const OCCASIONS: [&str; 14] = [
    "valentine", "wedding", "birthday", "christmas", "easter", "mother", "father", "baby", "school", "halloween", "home", "anniversary", "thanks", "neutral",
];
pub const FRAMES: [&str; ALL.len() - 1] = join(&["heart", "circle", "oval", "arch", "star", "tree", "egg", "cloud", "house", "flower"], &["heart", "arch", "star", "tree", "egg", "cloud", "house", "flower", "sun", "bell", "butterfly"]);
/// davon hier gezeichnet, der Rest kommt aus contours.rs
const OWN: usize = 10;
pub const FIGURES: [&str; 14] = ["none", "teddy", "bunny", "snowman", "cake", "rings", "pram", "flowers", "mug", "cone", "pumpkin", "key", "glasses", "gift"];
pub const DECOS: [&str; 6] = ["none", "hearts", "stars", "flakes", "flowers", "eggs"];
/// Foto im Rahmen: keins, hinten aufkleben (Rückwand), von oben einschieben (Zwischenlage + Rückwand)
pub const PHOTOS: [&str; 3] = ["none", "glue", "slide"];
/// Name: auf dem Sockel graviert oder als verbundene Schrift im Rahmen ausgeschnitten
pub const TEXT_AT: [&str; 2] = ["base", "frame"];

/// Rahmen, Figur, Verzierung eines Anlasses
pub fn preset(occasion: &str) -> (&'static str, &'static str, &'static str) {
    match occasion {
        "wedding" => ("arch", "rings", "hearts"),
        "birthday" => ("star", "cake", "stars"),
        "christmas" => ("tree", "snowman", "flakes"),
        "easter" => ("egg", "bunny", "flowers"),
        "mother" => ("heart", "flowers", "hearts"),
        "father" => ("oval", "mug", "stars"),
        "baby" => ("cloud", "pram", "stars"),
        "school" => ("arch", "cone", "stars"),
        "halloween" => ("circle", "pumpkin", "stars"),
        "home" => ("house", "key", "hearts"),
        "anniversary" => ("heart", "glasses", "hearts"),
        "thanks" => ("flower", "gift", "hearts"),
        "neutral" => ("circle", "none", "none"),
        _ => ("heart", "teddy", "hearts"),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StandeeOptions {
    pub frame: String,
    pub figure: String,
    /// zweite Figur auf der anderen Seite ("none" = keine)
    pub figure2: String,
    pub deco: String,
    /// Höhe des Rahmens in mm
    pub size: f64,
    /// Breite des Rahmen-Bands in mm
    pub frame_w: f64,
    /// Materialstärke in mm
    pub t: f64,
    /// Spiel im Schlitz in mm (Schlitz = Lagen · Stärke + Spiel)
    pub play: f64,
    pub photo: String,
    /// Sockel aus 1 oder 2 Platten
    pub base_layers: u8,
    /// Figur rechts statt links
    pub mirror: bool,
    pub text_at: String,
    /// Fräsen: Ecken der Schlitze frei bohren (Radius in mm), 0 = aus
    pub dogbone: f64,
    /// Loch für ein LED-Teelicht hinter dem Rahmen (Durchmesser in mm), 0 = keins
    pub light: f64,
}

impl Default for StandeeOptions {
    fn default() -> Self {
        StandeeOptions {
            frame: "heart".into(),
            figure: "teddy".into(),
            figure2: "none".into(),
            deco: "hearts".into(),
            size: 150.0,
            frame_w: 8.0,
            t: 3.0,
            play: 0.1,
            photo: "none".into(),
            base_layers: 2,
            mirror: false,
            text_at: "base".into(),
            dogbone: 0.0,
            light: 0.0,
        }
    }
}

/// ein flaches Teil: Schnitt (außen + Löcher), Einzelheiten der Figur und Verzierung (Gravur nach Wahl),
/// gravierter Name, Ritzlinien
#[derive(Clone, Debug, Default)]
pub struct Piece {
    pub name: &'static str,
    pub cut: Multi,
    pub detail: Multi,
    pub text: Multi,
    pub lines: Vec<ScoreLine>,
}

#[derive(Clone, Debug, Default)]
pub struct Standee {
    /// vorne, (Zwischenlage), (Rückwand) – gleicher Umriss, gleiche Laschen
    pub layers: Vec<Piece>,
    /// Sockel: untere Platte (bei zwei Lagen), obere Platte mit Schlitz
    pub base: Vec<Piece>,
    /// Breite und Höhe der Silhouette samt Lasche
    pub w: f64,
    pub h: f64,
    /// Standlinie (Unterkante ohne Lasche)
    pub floor: f64,
    /// Laschen (x von, x bis) – nur die Tests lesen sie
    #[cfg_attr(not(test), allow(dead_code))]
    pub tabs: Vec<[f64; 2]>,
    /// Breite und Länge-Zugabe der Schlitze
    pub slot_w: f64,
    /// Größe des Fotos (Breite, Höhe), wenn eins hineinkommt
    pub photo: Option<[f64; 2]>,
    /// Teile der vorderen Lage (1 = alles hängt zusammen)
    pub pieces: usize,
    /// lose Stücke des ausgeschnittenen Namens, die wegfallen
    pub dropped: usize,
    /// Sockel: Länge, Tiefe
    pub base_l: f64,
    pub base_d: f64,
    /// Rahmen-Band zu schmal für das Foto (Überlappung verkleinert)
    pub photo_tight: bool,
    /// Name sollte in den Rahmen, passte dort aber nicht: liegt auf dem Sockel
    pub text_moved: bool,
    /// Teelicht-Loch (Mitte, Durchmesser) in der oberen Sockel-Platte
    pub light: Option<(XY, f64)>,
}

// ------------------------------------------------------------------ kleine Helfer

fn closed(mut r: Vec<XY>) -> Vec<XY> {
    if let Some(&f) = r.first() {
        r.push(f);
    }
    r
}
fn poly(r: Vec<XY>) -> Multi {
    vec![vec![closed(r)]]
}
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Multi {
    poly(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}
fn run(op: Op, a: &Multi, b: &Multi) -> Multi {
    if a.is_empty() {
        return if op == Op::Union { b.clone() } else { Vec::new() };
    }
    if b.is_empty() {
        return if op == Op::Intersection { Vec::new() } else { a.clone() };
    }
    polyclip::run(op, &[a.clone(), b.clone()]).unwrap_or_else(|_| if op == Op::Intersection { Vec::new() } else { a.clone() })
}
fn diff(a: &Multi, b: &Multi) -> Multi {
    run(Op::Difference, a, b)
}
fn inter(a: &Multi, b: &Multi) -> Multi {
    run(Op::Intersection, a, b)
}
fn un(list: &[Multi]) -> Multi {
    union(list).unwrap_or_else(|_| list.iter().fold(Vec::new(), |acc, m| run(Op::Union, &acc, m)))
}
fn map(m: &Multi, f: &dyn Fn(XY) -> XY) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|&q| f(q)).collect()).collect()).collect()
}
fn ring_area(r: &[XY]) -> f64 {
    let n = r.len();
    (0..n).map(|i| r[i][0] * r[(i + 1) % n][1] - r[(i + 1) % n][0] * r[i][1]).sum::<f64>() / 2.0
}
/// Fläche (Löcher abgezogen)
pub fn area(m: &Multi) -> f64 {
    m.iter().map(|p| p.iter().enumerate().map(|(i, r)| if i == 0 { ring_area(r).abs() } else { -ring_area(r).abs() }).sum::<f64>()).sum()
}
/// nur die Außenringe
fn solid(m: &Multi) -> Multi {
    un(&m.iter().filter_map(|p| p.first().map(|r| vec![vec![r.clone()]])).collect::<Vec<_>>())
}
/// Fläche um d nach innen (wie inset_area im Anhänger)
pub fn inset(m: &Multi, d: f64) -> Multi {
    if m.is_empty() || !(d > 0.0) {
        return m.clone();
    }
    let b = bounds(m);
    let around = diff(&rect(b.x0 - 5.0, b.y0 - 5.0, b.x1 + 5.0, b.y1 + 5.0), m);
    diff(m, &grow(&around, d, true))
}
/// kleine Stücke (unter `min` mm²) weg
fn drop_small(m: Multi, min: f64) -> Multi {
    m.into_iter().filter(|p| p.first().is_some_and(|r| ring_area(r).abs() >= min)).collect()
}

/// Löcher unter 2 mm² schließen
fn no_specks(m: Multi) -> Multi {
    m.into_iter().map(|p| p.into_iter().enumerate().filter(|(i, r)| *i == 0 || ring_area(r).abs() >= 2.0).map(|(_, r)| r).collect()).collect()
}

/// Punkte je Kreis: etwa alle 0,8 mm einer, mindestens 16
fn seg(r_mm: f64) -> usize {
    ((2.0 * PI * r_mm / 0.8).ceil() as usize).clamp(16, 1440)
}

/// Zeichenstift in Einheiten; `k` = mm je Einheit (nur für die Punktzahl)
struct Pen {
    k: f64,
}
impl Pen {
    fn ellipse(&self, cx: f64, cy: f64, rx: f64, ry: f64, rot: f64) -> Multi {
        let n = seg(rx.max(ry) * self.k);
        let (c, s) = (rot.cos(), rot.sin());
        poly((0..n).map(|i| {
            let a = i as f64 / n as f64 * 2.0 * PI;
            let (x, y) = (rx * a.cos(), ry * a.sin());
            [cx + x * c - y * s, cy + x * s + y * c]
        })
        .collect())
    }
    fn disk(&self, cx: f64, cy: f64, r: f64) -> Multi {
        self.ellipse(cx, cy, r, r, 0.0)
    }
    /// Herz, Breite `s`, Mitte des Rahmens bei (cx, cy)
    fn heart(&self, cx: f64, cy: f64, s: f64) -> Multi {
        let n = seg(s * self.k * 0.6);
        let raw: Vec<XY> = (0..n)
            .map(|i| {
                let t = i as f64 / n as f64 * 2.0 * PI;
                [16.0 * t.sin().powi(3), 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos()]
            })
            .collect();
        let m = poly(raw);
        let b = bounds(&m);
        let k = s / (b.x1 - b.x0);
        let (mx, my) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
        map(&m, &|[x, y]| [cx + (x - mx) * k, cy + (y - my) * k])
    }
    /// breite Linie mit runden Enden durch die Punkte
    fn band(&self, pts: &[XY], w: f64) -> Multi {
        un(&pts.windows(2).map(|p| capsule(p[0], p[1], w)).collect::<Vec<_>>())
    }
    /// Bogen (Winkel in Grad) als breite Linie
    fn arc(&self, cx: f64, cy: f64, r: f64, a0: f64, a1: f64, w: f64) -> Multi {
        let n = ((seg(r * self.k) as f64 * (a1 - a0).abs() / 360.0).ceil() as usize).max(6);
        let pts: Vec<XY> = (0..=n)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f64 / n as f64).to_radians();
                [cx + r * a.cos(), cy + r * a.sin()]
            })
            .collect();
        self.band(&pts, w)
    }
    /// Ring einer Form: Form ohne die um `k` verkleinerte Form (um ihre Mitte)
    fn ring(&self, m: &Multi, k: f64) -> Multi {
        let b = bounds(m);
        let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
        diff(m, &map(m, &|[x, y]| [cx + (x - cx) * k, cy + (y - cy) * k]))
    }
}

fn mirror_x(m: &Multi) -> Multi {
    map(m, &|[x, y]| [-x, y])
}
fn both(m: Multi) -> Multi {
    un(&[mirror_x(&m), m])
}

// ------------------------------------------------------------------ Rahmen (Höhe 1, Mitte x = 0, unten y = 0)

fn frame_raw(kind: &str, p: &Pen) -> Multi {
    let m = match kind {
        "circle" => p.disk(0.0, 0.5, 0.5),
        "oval" => p.ellipse(0.0, 0.5, 0.37, 0.5, 0.0),
        "arch" => {
            let n = seg(0.4 * p.k) / 2;
            let mut pts = vec![[-0.4, 0.0], [0.4, 0.0]];
            pts.extend((0..=n).map(|i| {
                let a = PI * i as f64 / n as f64;
                [0.4 * a.cos(), 0.6 + 0.4 * a.sin()]
            }));
            poly(pts)
        }
        "star" => {
            // fünf runde Zacken: Spitzen leicht abgerundet, damit das Band nicht spitz zuläuft
            let ro = 1.0 / (1.0 + (54f64).to_radians().sin());
            let cy = ro * (54f64).to_radians().sin();
            let ri = ro * 0.52;
            let pts: Vec<XY> = (0..10)
                .map(|i| {
                    let a = PI / 2.0 + i as f64 * PI / 5.0;
                    let r = if i % 2 == 1 { ri } else { ro };
                    [r * a.cos(), cy + r * a.sin()]
                })
                .collect();
            poly(pts)
        }
        "tree" => {
            let right = [[0.0, 1.0], [0.17, 0.75], [0.1, 0.75], [0.29, 0.47], [0.18, 0.47], [0.4, 0.14], [0.09, 0.14], [0.09, 0.0]];
            let mut pts: Vec<XY> = right.to_vec();
            pts.extend(right[1..].iter().rev().map(|&[x, y]| [-x, y]));
            poly(pts)
        }
        "egg" => {
            let n = seg(0.5 * p.k);
            poly((0..n)
                .map(|i| {
                    let t = i as f64 / n as f64 * 2.0 * PI;
                    // unten breiter als oben
                    [0.38 * t.sin() * (1.0 + 0.13 * t.cos()), 0.5 - 0.5 * t.cos()]
                })
                .collect())
        }
        "cloud" => un(&[
            p.disk(-0.52, 0.3, 0.22),
            p.disk(0.52, 0.3, 0.22),
            rect(-0.52, 0.08, 0.52, 0.48),
            p.disk(-0.22, 0.6, 0.32),
            p.disk(0.24, 0.66, 0.34),
            p.disk(-0.55, 0.44, 0.16),
        ]),
        // Haus mit Satteldach und Schornstein
        "house" => un(&[poly(vec![[-0.42, 0.0], [0.42, 0.0], [0.42, 0.58], [0.0, 1.0], [-0.42, 0.58]]), rect(0.2, 0.7, 0.32, 0.93)]),
        // Blüte aus fünf runden Blättern
        "flower" => {
            let mut parts = vec![p.disk(0.0, 0.5, 0.3)];
            for i in 0..5 {
                let a = (90.0 + 72.0 * i as f64).to_radians();
                parts.push(p.disk(0.29 * a.cos(), 0.5 + 0.29 * a.sin(), 0.21));
            }
            un(&parts)
        }
        // Größe in mm: danach richtet sich die Zahl der Punkte
        _ => crate::contours::contour(kind, p.k).map_or_else(|| p.heart(0.0, 0.5, 1.0), poly),
    };
    to_unit(&m)
}

/// Umriss einer Rahmen-Form (oder „rect“ mit runden Ecken) genau w × h groß, linke untere Ecke auf 0,0
pub fn outline(kind: &str, w: f64, h: f64) -> Multi {
    if kind == "rect" {
        return round_box(0.0, 0.0, w, h, w.min(h) * 0.05);
    }
    if !FRAMES[..OWN].contains(&kind) {
        if let Some(r) = crate::contours::sized(kind, w, h) {
            return poly(r);
        }
    }
    let m = frame_raw(kind, &Pen { k: w.max(h) });
    let b = bounds(&m);
    map(&m, &|[x, y]| [(x - b.x0) / (b.x1 - b.x0) * w, (y - b.y0) / (b.y1 - b.y0) * h])
}

/// auf Höhe 1, unten y = 0, Mitte x = 0
fn to_unit(m: &Multi) -> Multi {
    let b = bounds(m);
    let k = 1.0 / (b.y1 - b.y0);
    let mx = (b.x0 + b.x1) / 2.0;
    map(m, &|[x, y]| [(x - mx) * k, (y - b.y0) * k])
}

// ------------------------------------------------------------------ Figuren (Körper, Einzelheiten), Höhe ~1

fn figure_raw(kind: &str, p: &Pen) -> (Multi, Multi) {
    match kind {
        "teddy" => teddy(p),
        "bunny" => bunny(p),
        "snowman" => snowman(p),
        "cake" => cake(p),
        "rings" => rings(p),
        "pram" => pram(p),
        "flowers" => flowers(p),
        "mug" => mug(p),
        "cone" => cone(p),
        "pumpkin" => pumpkin(p),
        "key" => key(p),
        "glasses" => glasses(p),
        "gift" => gift(p),
        _ => (Vec::new(), Vec::new()),
    }
}

/// sitzender Teddy mit Herz im Arm
fn teddy(p: &Pen) -> (Multi, Multi) {
    let heart = p.heart(0.03, 0.3, 0.28);
    let body = un(&[
        p.disk(0.0, 0.7, 0.22),
        both(p.disk(0.17, 0.87, 0.09)),
        p.ellipse(0.0, 0.34, 0.25, 0.27, 0.0),
        both(p.ellipse(0.23, 0.42, 0.085, 0.14, 0.6)),
        both(p.disk(0.17, 0.11, 0.12)),
        heart.clone(),
    ]);
    let toes = |cx: f64| un(&[p.disk(cx - 0.055, 0.165, 0.022), p.disk(cx, 0.185, 0.022), p.disk(cx + 0.055, 0.165, 0.022), p.disk(cx, 0.09, 0.05)]);
    let wing = poly(vec![[0.0, 0.49], [-0.1, 0.535], [-0.1, 0.445]]);
    let detail = un(&[
        both(p.disk(0.17, 0.875, 0.05)),
        both(p.disk(0.075, 0.75, 0.026)),
        p.ellipse(0.0, 0.66, 0.038, 0.026, 0.0),
        p.arc(0.0, 0.645, 0.06, 210.0, 330.0, 0.014),
        p.band(&[[0.0, 0.645], [0.0, 0.59]], 0.014),
        both(wing),
        p.disk(0.0, 0.49, 0.026),
        p.ring(&heart, 0.84),
        toes(-0.17),
        toes(0.17),
        both(p.arc(0.17, 0.11, 0.12, 40.0, 150.0, 0.014)),
    ]);
    (body, detail)
}

/// Hase mit Osterei
fn bunny(p: &Pen) -> (Multi, Multi) {
    let egg = p.ellipse(0.0, 0.25, 0.13, 0.16, 0.0);
    let body = un(&[
        p.disk(0.0, 0.56, 0.19),
        both(p.ellipse(0.085, 0.84, 0.065, 0.19, -0.18)),
        p.ellipse(0.0, 0.27, 0.23, 0.25, 0.0),
        both(p.ellipse(0.15, 0.05, 0.12, 0.055, 0.0)),
        both(p.ellipse(0.22, 0.3, 0.06, 0.1, 0.5)),
        egg.clone(),
    ]);
    let zig: Vec<XY> = (0..=8).map(|i| [-0.12 + 0.03 * i as f64, if i % 2 == 0 { 0.25 } else { 0.29 }]).collect();
    let detail = un(&[
        both(p.ellipse(0.085, 0.84, 0.03, 0.14, -0.18)),
        both(p.disk(0.07, 0.6, 0.024)),
        p.heart(0.0, 0.53, 0.05),
        both(p.band(&[[0.04, 0.515], [0.14, 0.535]], 0.011)),
        both(p.band(&[[0.04, 0.5], [0.14, 0.49]], 0.011)),
        p.band(&zig, 0.016),
        p.disk(-0.05, 0.34, 0.014),
        p.disk(0.05, 0.34, 0.014),
        p.disk(0.0, 0.17, 0.016),
        p.ring(&egg, 0.86),
        both(p.ellipse(0.15, 0.05, 0.06, 0.022, 0.0)),
    ]);
    (body, detail)
}

/// Schneemann mit Hut und Schal
fn snowman(p: &Pen) -> (Multi, Multi) {
    let body = un(&[
        p.disk(0.0, 0.2, 0.2),
        p.disk(0.0, 0.51, 0.15),
        p.disk(0.0, 0.75, 0.11),
        rect(-0.14, 0.835, 0.14, 0.865),
        rect(-0.085, 0.85, 0.085, 1.0),
        both(p.band(&[[0.12, 0.55], [0.3, 0.68], [0.34, 0.74]], 0.028)),
        both(p.band(&[[0.3, 0.68], [0.37, 0.69]], 0.022)),
        p.band(&[[-0.12, 0.655], [0.12, 0.655]], 0.05),
        p.band(&[[0.06, 0.655], [0.11, 0.52]], 0.05),
    ]);
    let detail = un(&[
        both(p.disk(0.04, 0.78, 0.017)),
        poly(vec![[0.0, 0.745], [0.1, 0.73], [0.0, 0.725]]),
        p.arc(0.0, 0.75, 0.055, 220.0, 320.0, 0.012),
        p.disk(0.0, 0.54, 0.02),
        p.disk(0.0, 0.46, 0.02),
        p.disk(0.0, 0.28, 0.022),
        p.disk(0.0, 0.18, 0.022),
        rect(-0.085, 0.87, 0.085, 0.9),
        p.band(&[[-0.06, 0.67], [-0.06, 0.64]], 0.014),
        p.band(&[[0.0, 0.67], [0.0, 0.64]], 0.014),
        p.band(&[[0.08, 0.6], [0.1, 0.56]], 0.014),
    ]);
    (body, detail)
}

/// Torte mit drei Kerzen
fn cake(p: &Pen) -> (Multi, Multi) {
    let flame = |x: f64| un(&[p.disk(x, 0.79, 0.032), poly(vec![[x - 0.03, 0.8], [x, 0.9], [x + 0.03, 0.8]])]);
    let body = un(&[
        p.band(&[[-0.41, 0.035], [0.41, 0.035]], 0.07),
        rect(-0.37, 0.03, 0.37, 0.33),
        rect(-0.26, 0.3, 0.26, 0.55),
        rect(-0.145, 0.54, -0.105, 0.77),
        rect(-0.02, 0.54, 0.02, 0.77),
        rect(0.105, 0.54, 0.145, 0.77),
        flame(-0.125),
        flame(0.0),
        flame(0.125),
    ]);
    let wave = |x0: f64, x1: f64, y: f64, n: usize| -> Vec<XY> {
        (0..=n * 4)
            .map(|i| {
                let t = i as f64 / (n * 4) as f64;
                [x0 + (x1 - x0) * t, y - 0.025 * (1.0 - (t * n as f64 * 2.0 * PI).cos()) / 2.0 * 2.0]
            })
            .collect()
    };
    let detail = un(&[
        p.band(&wave(-0.33, 0.33, 0.29, 6), 0.016),
        p.band(&wave(-0.22, 0.22, 0.51, 4), 0.016),
        p.disk(-0.22, 0.15, 0.02),
        p.disk(0.0, 0.15, 0.02),
        p.disk(0.22, 0.15, 0.02),
        p.heart(-0.11, 0.38, 0.06),
        p.heart(0.11, 0.38, 0.06),
        p.disk(-0.125, 0.79, 0.013),
        p.disk(0.0, 0.79, 0.013),
        p.disk(0.125, 0.79, 0.013),
        p.band(&[[-0.145, 0.6], [-0.105, 0.64]], 0.01),
        p.band(&[[-0.02, 0.6], [0.02, 0.64]], 0.01),
        p.band(&[[0.105, 0.6], [0.145, 0.64]], 0.01),
    ]);
    (body, detail)
}

/// zwei verschlungene Ringe mit Stein
fn rings(p: &Pen) -> (Multi, Multi) {
    let ring = |cx: f64| diff(&p.disk(cx, 0.36, 0.3), &p.disk(cx, 0.36, 0.235));
    let gem = poly(vec![[0.13, 0.66], [0.25, 0.66], [0.29, 0.72], [0.19, 0.84], [0.09, 0.72]]);
    let body = un(&[ring(-0.15), ring(0.15), gem, rect(0.16, 0.63, 0.22, 0.67)]);
    let detail = un(&[
        p.arc(-0.15, 0.36, 0.268, 110.0, 160.0, 0.012),
        p.arc(0.15, 0.36, 0.268, 20.0, 70.0, 0.012),
        p.band(&[[0.09, 0.72], [0.29, 0.72]], 0.01),
        p.band(&[[0.19, 0.84], [0.16, 0.72], [0.19, 0.66]], 0.01),
        p.band(&[[0.19, 0.84], [0.22, 0.72], [0.19, 0.66]], 0.01),
    ]);
    (body, detail)
}

/// Kinderwagen
fn pram(p: &Pen) -> (Multi, Multi) {
    let n = seg(0.36 * p.k) / 2;
    let half = |a0: f64, a1: f64| -> Multi {
        let mut pts = vec![[0.0, 0.5]];
        pts.extend((0..=n).map(|i| {
            let a = (a0 + (a1 - a0) * i as f64 / n as f64).to_radians();
            [0.36 * a.cos(), 0.5 + 0.36 * a.sin()]
        }));
        poly(pts)
    };
    let tub = half(180.0, 360.0);
    let hood = map(&half(90.0, 180.0), &|[x, y]| [x - 0.015, y + 0.015]);
    let wheel = |x: f64| p.disk(x, 0.1, 0.1);
    let body = un(&[
        tub.clone(),
        hood.clone(),
        wheel(-0.2),
        wheel(0.2),
        rect(-0.23, 0.12, -0.17, 0.2),
        rect(0.17, 0.12, 0.23, 0.2),
        p.band(&[[0.33, 0.5], [0.46, 0.76]], 0.04),
        p.band(&[[0.42, 0.78], [0.52, 0.74]], 0.05),
    ]);
    let spokes = |x: f64| un(&[diff(&p.disk(x, 0.1, 0.075), &p.disk(x, 0.1, 0.058)), p.disk(x, 0.1, 0.022)]);
    let detail = un(&[
        spokes(-0.2),
        spokes(0.2),
        p.arc(-0.015, 0.515, 0.25, 100.0, 170.0, 0.014),
        p.band(&[[-0.015, 0.515], [-0.27, 0.77]], 0.014),
        p.band(&[[-0.015, 0.515], [-0.13, 0.84]], 0.014),
        p.band(&[[-0.32, 0.46], [0.32, 0.46]], 0.014),
        p.heart(0.04, 0.32, 0.12),
    ]);
    (body, detail)
}

/// Topf mit drei Tulpen
fn flowers(p: &Pen) -> (Multi, Multi) {
    let tulip = |cx: f64, cy: f64, s: f64| -> Multi {
        let cup = p.ellipse(cx, cy, 0.55 * s, 0.5 * s, 0.0);
        let tips = poly(vec![[cx - 0.55 * s, cy], [cx - 0.5 * s, cy + 0.85 * s], [cx - 0.18 * s, cy + 0.42 * s], [cx, cy + 0.9 * s], [cx + 0.18 * s, cy + 0.42 * s], [cx + 0.5 * s, cy + 0.85 * s], [cx + 0.55 * s, cy]]);
        un(&[cup, tips])
    };
    let tops = [[-0.2, 0.72], [0.0, 0.83], [0.2, 0.68]];
    let mut parts = vec![
        poly(vec![[-0.2, 0.0], [0.2, 0.0], [0.25, 0.3], [-0.25, 0.3]]),
        rect(-0.29, 0.28, 0.29, 0.37),
        both(p.ellipse(0.1, 0.48, 0.035, 0.11, -0.7)),
        p.ellipse(-0.05, 0.55, 0.03, 0.1, 0.5),
    ];
    for t in tops {
        parts.push(p.band(&[[t[0] * 0.4, 0.35], [t[0], t[1]]], 0.028));
        parts.push(tulip(t[0], t[1], 0.13));
    }
    let body = un(&parts);
    let mut det = vec![p.heart(0.0, 0.16, 0.13), p.band(&[[-0.27, 0.3], [0.27, 0.3]], 0.012)];
    for t in tops {
        det.push(p.band(&[[t[0], t[1] - 0.04], [t[0], t[1] + 0.07]], 0.012));
    }
    det.push(both(p.band(&[[0.06, 0.41], [0.12, 0.53]], 0.01)));
    (body, un(&det))
}

/// Tasse mit Dampf
fn mug(p: &Pen) -> (Multi, Multi) {
    let handle = diff(&p.disk(0.2, 0.3, 0.16), &p.disk(0.2, 0.3, 0.095));
    let steam = |x: f64| -> Multi {
        let pts: Vec<XY> = (0..=12).map(|i| {
            let t = i as f64 / 12.0;
            [x + 0.035 * (t * 2.0 * PI).sin(), 0.52 + 0.34 * t]
        })
        .collect();
        p.band(&pts, 0.04)
    };
    let body = un(&[
        poly(vec![[-0.26, 0.04], [-0.22, 0.0], [0.17, 0.0], [0.21, 0.04], [0.21, 0.56], [-0.26, 0.56]]),
        handle,
        steam(-0.13),
        steam(-0.02),
        steam(0.09),
    ]);
    let detail = un(&[
        p.heart(-0.025, 0.27, 0.22),
        p.band(&[[-0.24, 0.5], [0.19, 0.5]], 0.014),
        p.band(&[[-0.24, 0.07], [0.19, 0.07]], 0.014),
    ]);
    (body, detail)
}

/// kleiner fünfzackiger Stern (Mitte, Außenradius)
fn star5(cx: f64, cy: f64, r: f64) -> Multi {
    poly((0..10)
        .map(|i| {
            let a = PI / 2.0 + i as f64 * PI / 5.0;
            let rr = if i % 2 == 0 { r } else { r * 0.45 };
            [cx + rr * a.cos(), cy + rr * a.sin()]
        })
        .collect())
}
/// um (cx, cy) drehen (Winkel im Bogenmaß)
fn rotate(m: &Multi, cx: f64, cy: f64, a: f64) -> Multi {
    let (c, s) = (a.cos(), a.sin());
    map(m, &|[x, y]| [cx + (x - cx) * c - (y - cy) * s, cy + (x - cx) * s + (y - cy) * c])
}

/// Schultüte mit Krepp-Abschluss und Schleife
fn cone(p: &Pen) -> (Multi, Multi) {
    let body = un(&[
        poly(vec![[-0.03, 0.0], [0.03, 0.0], [0.25, 0.74], [-0.25, 0.74]]),
        // Krepp oben: läuft zum Band zusammen, darüber ein Zipfel, am Band eine Schleife
        poly(vec![[-0.26, 0.73], [0.26, 0.73], [0.07, 0.93], [-0.07, 0.93]]),
        poly(vec![[-0.06, 0.92], [0.06, 0.92], [0.12, 1.0], [-0.12, 1.0]]),
        p.ellipse(-0.1, 0.93, 0.09, 0.035, 0.35),
        p.ellipse(0.1, 0.93, 0.09, 0.035, -0.35),
    ]);
    let detail = un(&[
        p.band(&[[-0.25, 0.74], [0.25, 0.74]], 0.02),
        // „ABC“ aus Strichen
        p.band(&[[-0.15, 0.5], [-0.115, 0.62], [-0.08, 0.5]], 0.018),
        p.band(&[[-0.135, 0.55], [-0.095, 0.55]], 0.016),
        p.band(&[[-0.04, 0.5], [-0.04, 0.62]], 0.018),
        p.arc(-0.04, 0.59, 0.03, -90.0, 90.0, 0.016),
        p.arc(-0.04, 0.53, 0.032, -90.0, 90.0, 0.016),
        p.arc(0.085, 0.56, 0.055, 50.0, 310.0, 0.018),
        p.band(&[[-0.12, 0.34], [0.14, 0.44]], 0.018),
        star5(0.01, 0.24, 0.045),
        p.disk(0.0, 0.93, 0.03),
    ]);
    (body, detail)
}

/// Kürbis mit Gesicht (Halloween)
fn pumpkin(p: &Pen) -> (Multi, Multi) {
    let body = un(&[
        p.ellipse(-0.17, 0.35, 0.21, 0.33, 0.0),
        p.ellipse(0.17, 0.35, 0.21, 0.33, 0.0),
        p.ellipse(0.0, 0.36, 0.22, 0.36, 0.0),
        p.band(&[[0.0, 0.66], [0.05, 0.84]], 0.08),
        p.ellipse(0.14, 0.76, 0.09, 0.04, 0.45),
    ]);
    // unten gerade, damit er steht
    let body = diff(&body, &rect(-1.0, -1.0, 1.0, 0.035));
    let detail = un(&[
        poly(vec![[-0.2, 0.42], [-0.08, 0.42], [-0.14, 0.53]]),
        poly(vec![[0.08, 0.42], [0.2, 0.42], [0.14, 0.53]]),
        poly(vec![[-0.035, 0.32], [0.035, 0.32], [0.0, 0.38]]),
        poly(vec![[-0.24, 0.24], [-0.16, 0.16], [-0.1, 0.2], [-0.04, 0.13], [0.02, 0.19], [0.08, 0.13], [0.14, 0.2], [0.2, 0.15], [0.25, 0.24], [0.14, 0.19], [0.08, 0.22], [0.02, 0.2], [-0.04, 0.22], [-0.1, 0.24], [-0.16, 0.21]]),
        p.arc(-0.2, 0.35, 0.24, 120.0, 240.0, 0.012),
        p.arc(0.2, 0.35, 0.24, -60.0, 60.0, 0.012),
    ]);
    (body, detail)
}

/// Schlüssel mit Herz im Griff (neues Zuhause)
fn key(p: &Pen) -> (Multi, Multi) {
    let bow = diff(&p.disk(0.0, 0.79, 0.21), &p.heart(0.0, 0.79, 0.2));
    let body = un(&[
        bow,
        rect(-0.05, 0.0, 0.05, 0.62),
        rect(0.04, 0.03, 0.17, 0.1),
        rect(0.04, 0.17, 0.14, 0.24),
        rect(-0.09, 0.56, 0.09, 0.61),
    ]);
    let detail = un(&[p.band(&[[0.0, 0.1], [0.0, 0.5]], 0.014), p.arc(0.0, 0.79, 0.185, 200.0, 340.0, 0.012)]);
    (body, detail)
}

/// zwei Sektgläser, die anstoßen (Jahrestag)
fn glasses(p: &Pen) -> (Multi, Multi) {
    let glass = |dx: f64, a: f64| -> (Multi, Multi) {
        let b = un(&[
            poly(vec![[-0.1, 0.42], [0.1, 0.42], [0.13, 0.98], [-0.13, 0.98]]),
            p.ellipse(0.0, 0.42, 0.1, 0.07, 0.0),
            rect(-0.03, 0.05, 0.03, 0.4),
            p.ellipse(0.0, 0.05, 0.14, 0.04, 0.0),
            rect(-0.14, 0.0, 0.14, 0.05),
        ]);
        let d = un(&[
            p.band(&[[-0.11, 0.84], [0.11, 0.84]], 0.014),
            p.disk(-0.03, 0.6, 0.016),
            p.disk(0.03, 0.68, 0.014),
            p.disk(-0.01, 0.76, 0.012),
        ]);
        let m = |x: &Multi| map(&rotate(x, 0.0, 0.0, a), &|[x, y]| [x + dx, y]);
        (m(&b), m(&d))
    };
    // oben berühren sich die Kelche (Anstoßen), unten stehen die Füße auseinander
    let (l, ld) = glass(-0.21, -0.15);
    let (r, rd) = glass(0.21, 0.15);
    // Funkeln über den Gläsern
    let spark = star5(0.0, 1.0, 0.085);
    let body = un(&[l, r, spark]);
    (body, un(&[ld, rd]))
}

/// Geschenk mit Schleife (Danke)
fn gift(p: &Pen) -> (Multi, Multi) {
    let body = un(&[
        rect(-0.3, 0.0, 0.3, 0.56),
        rect(-0.34, 0.55, 0.34, 0.69),
        p.ellipse(-0.13, 0.79, 0.14, 0.075, 0.45),
        p.ellipse(0.13, 0.79, 0.14, 0.075, -0.45),
        p.disk(0.0, 0.72, 0.055),
    ]);
    let detail = un(&[
        rect(-0.045, 0.0, 0.045, 0.69),
        p.band(&[[-0.34, 0.55], [0.34, 0.55]], 0.014),
        p.ellipse(-0.14, 0.8, 0.07, 0.03, 0.45),
        p.ellipse(0.14, 0.8, 0.07, 0.03, -0.45),
    ]);
    (body, detail)
}

/// Figur in Einheiten auf Höhe 1 (unten 0, Mitte 0) – Körper und Einzelheiten gleich bewegt
fn figure_unit(kind: &str, p: &Pen) -> (Multi, Multi) {
    let (b, d) = figure_raw(kind, p);
    if b.is_empty() {
        return (b, d);
    }
    let bb = bounds(&b);
    let k = 1.0 / (bb.y1 - bb.y0);
    let mx = (bb.x0 + bb.x1) / 2.0;
    let f = |[x, y]: XY| [(x - mx) * k, (y - bb.y0) * k];
    (map(&b, &f), map(&d, &f))
}

// ------------------------------------------------------------------ Sockel

/// abgerundetes Rechteck mit genug Punkten für große Radien
fn round_box(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Multi {
    let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    let n = (seg(r) / 4).max(4);
    let mut pts = Vec::new();
    for (cx, cy, a0) in [(x1 - r, y0 + r, -90.0f64), (x1 - r, y1 - r, 0.0), (x0 + r, y1 - r, 90.0), (x0 + r, y0 + r, 180.0)] {
        for k in 0..=n {
            let a = (a0 + 90.0 * k as f64 / n as f64).to_radians();
            pts.push([cx + r * a.cos(), cy + r * a.sin()]);
        }
    }
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
    poly(pts)
}

/// Schlitz mit frei gebohrten Ecken (Fräsen), Radius `r`
fn slot(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Multi {
    let s = rect(x0, y0, x1, y1);
    if !(r > 0.0) {
        return s;
    }
    let p = Pen { k: 1.0 };
    let d = r / std::f64::consts::SQRT_2;
    un(&[s, p.disk(x0 + d, y0 + d, r), p.disk(x1 - d, y0 + d, r), p.disk(x1 - d, y1 - d, r), p.disk(x0 + d, y1 - d, r)])
}

// ------------------------------------------------------------------ Rechnung

/// Wo die Verzierung sitzt: Punkte auf der Mittellinie des Bands oben auf der Seite gegenüber der Figur
fn deco_spots(frame: &Multi, w: f64, right: bool, s: f64) -> Vec<XY> {
    let mid = inset(frame, w / 2.0);
    let Some(ring) = biggest_ring(&mid) else { return Vec::new() };
    let b = bounds(frame);
    let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
    let ang = |q: XY| (q[1] - cy).atan2(q[0] - cx).to_degrees();
    let want = if right { 42.0 } else { 138.0 };
    let i0 = (0..ring.len()).min_by(|&a, &c| (ang(ring[a]) - want).abs().total_cmp(&(ang(ring[c]) - want).abs())).unwrap_or(0);
    // Länge entlang des Rings
    let n = ring.len();
    let walk = |dir: isize, dist: f64| -> XY {
        let mut i = i0 as isize;
        let mut left = dist;
        loop {
            let j = (i + dir).rem_euclid(n as isize);
            let (a, c) = (ring[i as usize], ring[j as usize]);
            let l = (c[0] - a[0]).hypot(c[1] - a[1]);
            if l >= left {
                let t = if l > 0.0 { left / l } else { 0.0 };
                return [a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t];
            }
            left -= l;
            i = j;
            if i as usize == i0 {
                return ring[i0];
            }
        }
    };
    let gap = s * 1.7;
    let (a, c) = (walk(1, gap), walk(-1, gap));
    // der zweite Fleck geht zur Seite hin (weg von oben)
    let second = if right == (ang(a) < ang(c)) { a } else { c };
    vec![ring[i0], second]
}

fn biggest_ring(m: &Multi) -> Option<Vec<XY>> {
    let p = m.iter().max_by(|a, b| ring_area(&a[0]).abs().total_cmp(&ring_area(&b[0]).abs()))?;
    let mut r = p.first()?.clone();
    if r.len() > 1 && r[0] == r[r.len() - 1] {
        r.pop();
    }
    (r.len() >= 3).then_some(r)
}

/// Alles, was `m` auf dem Weg senkrecht nach oben bis `top` überstreicht (Weg des Fotos beim Einschieben)
fn sweep_up(m: &Multi, top: f64) -> Multi {
    let b = bounds(m);
    if m.is_empty() || !(b.x1 > b.x0) {
        return Vec::new();
    }
    let n = (((b.x1 - b.x0) / 0.3).ceil() as usize).clamp(8, 4000);
    // tiefster Punkt jeder senkrechten Linie (None = dort keine Fläche)
    let low: Vec<(f64, Option<f64>)> = (0..=n)
        .map(|i| {
            let x = b.x0 + (b.x1 - b.x0) * i as f64 / n as f64;
            let mut y_min: Option<f64> = None;
            for r in m.iter().flat_map(|p| p.first()) {
                for k in 0..r.len() {
                    let (p, q) = (r[k], r[(k + 1) % r.len()]);
                    if (p[0] - x) * (q[0] - x) <= 0.0 && p[0] != q[0] {
                        let y = p[1] + (q[1] - p[1]) * (x - p[0]) / (q[0] - p[0]);
                        y_min = Some(y_min.map_or(y, |v: f64| v.min(y)));
                    }
                }
            }
            (x, y_min)
        })
        .collect();
    let mut parts = vec![m.clone()];
    let mut cur: Vec<XY> = Vec::new();
    for (i, &(x, y)) in low.iter().enumerate() {
        if let Some(y) = y {
            cur.push([x, y]);
        }
        if (y.is_none() || i == low.len() - 1) && cur.len() >= 2 {
            let (x0, x1) = (cur[0][0], cur[cur.len() - 1][0]);
            cur.push([x1, top]);
            cur.push([x0, top]);
            parts.push(poly(std::mem::take(&mut cur)));
        } else if y.is_none() {
            cur.clear();
        }
    }
    un(&parts)
}
fn pts_of(m: &Multi) -> impl Iterator<Item = &XY> {
    m.iter().flat_map(|p| p.iter().flat_map(|r| r.iter()))
}

/// alles rechnen. `text` = Schrift, wie sie aus dem Fenster kommt (Größe egal, wird eingepasst)
/// `sub` = zweite Zeile (Datum, Gruß …), immer klein vorne auf dem Sockel
pub fn standee(o: &StandeeOptions, text: &OrnamentText, sub: &OrnamentText) -> Standee {
    let h_frame = o.size.clamp(40.0, 1000.0);
    let w = o.frame_w.clamp(2.0, h_frame / 4.0);
    let t = o.t.clamp(0.5, 20.0);
    let pen = Pen { k: h_frame };
    // Rahmen in mm
    let fk = h_frame;
    let frame = map(&frame_raw(&o.frame, &pen), &|[x, y]| [x * fk, y * fk]);
    let fb = bounds(&frame);
    let fw = fb.x1 - fb.x0;
    let opening = drop_small(inset(&frame, w), w * w);
    let band = diff(&frame, &opening);
    // Figur: Höhe 62 % des Rahmens, unten auf der Standlinie, vorne links (oder rechts);
    // eine zweite Figur (etwas kleiner) steht auf der anderen Seite
    let mut fig: Multi = Vec::new();
    let mut fig_d: Multi = Vec::new();
    let mut front = band.clone();
    for (kind, left, hk) in [(o.figure.as_str(), !o.mirror, 0.62), (o.figure2.as_str(), o.mirror, 0.56)] {
        let fig_h = h_frame * hk;
        let (ub, ud) = figure_unit(kind, &Pen { k: fig_h });
        if ub.is_empty() {
            continue;
        }
        let (ub, ud) = if left { (ub, ud) } else { (mirror_x(&ub), mirror_x(&ud)) };
        let fig_wmm = { let b = bounds(&ub); b.x1 - b.x0 } * fig_h;
        let side = if left { 1.0 } else { -1.0 };
        let mut cx = if left { fb.x0 + fig_wmm * 0.42 } else { fb.x1 - fig_wmm * 0.42 };
        let before = front.clone();
        let (mut one, mut one_d) = (Vec::new(), Vec::new());
        for _ in 0..14 {
            let at = |[x, y]: XY| [cx + x * fig_h, fb.y0 + y * fig_h];
            one = map(&ub, &at);
            one_d = map(&ud, &at);
            front = un(&[before.clone(), one.clone()]);
            if front.len() <= 1 {
                break;
            }
            // noch nicht mit dem Rahmen verbunden: zur Mitte schieben
            cx += side * fw * 0.035;
        }
        fig = un(&[fig, one]);
        fig_d = un(&[fig_d, one_d]);
    }
    // winzige Löcher zwischen Figur und Rahmen schließen: da käme nur ein Brandfleck heraus
    front = no_specks(front);
    // Einzelheiten nur innen in der Figur (0,8 mm vom Rand)
    let detail_fig = if fig.is_empty() { Vec::new() } else { inter(&fig_d, &inset(&fig, 0.8)) };
    // Umriss der Figur, wo sie vor dem Rahmen-Band liegt, als Ritzlinie
    // (nur über dem Band, nicht auf dessen Kanten)
    let lines: Vec<ScoreLine> = if fig.is_empty() { Vec::new() } else { clip_lines(&outline_lines(&fig), &inset(&band, 0.4), 0.0) };
    // Verzierung oben auf dem Band, gegenüber der Figur
    let mut deco = Vec::new();
    if o.deco != "none" {
        // so groß wie es ins Band passt (0,5 mm Rand), sonst etwas kleiner
        let s = (w - 1.2).max(2.0);
        let fig_grown = if fig.is_empty() { Vec::new() } else { grow(&fig, 1.0, false) };
        for q in deco_spots(&frame, w, !o.mirror, s) {
            for k in [1.0, 0.88, 0.76, 0.64] {
                let m = motif(&o.deco, q[0], q[1], s * k);
                let fits = pts_of(&m).all(|r| in_region(&band, r[0], r[1]) && edge_dist(&band, r[0], r[1]) >= 0.5 && (fig_grown.is_empty() || !in_region(&fig_grown, r[0], r[1])));
                if fits && !m.is_empty() {
                    deco.push(m);
                    break;
                }
            }
        }
    }
    let deco = un(&deco);
    // Name als verbundene Schrift im Rahmen (Steg an der Grundlinie, von Rand zu Rand)
    let mut dropped = 0;
    let has_text = !text.area.is_empty() || !text.lines.is_empty();
    let mut text_cut_lines = Vec::new();
    // passt der Name nirgends in den Rahmen, kommt er auf den Sockel (statt zu verschwinden)
    let mut on_frame = false;
    if has_text && o.text_at == "frame" {
        let ob = bounds(&opening);
        let th = (h_frame * 0.13).max(8.0);
        // Seitenverhältnis des Textes: welche Höhe gibt die größte Schrift?
        let tb = bounds(&text.area);
        let aspect = if text.area.is_empty() || !(tb.y1 > tb.y0) { 4.0 } else { (tb.x1 - tb.x0) / (tb.y1 - tb.y0) };
        let fig_grown = if fig.is_empty() { Vec::new() } else { grow(&fig, 2.0, false) };
        // Platz für die Schrift: Öffnung mit etwas Rand, ohne die Figur
        let room = diff(&inset(&opening, 1.5), &fig_grown);
        // Teile von `m` außerhalb des Platzes (Spitzen der Figur, Ausbuchtungen des Rahmens):
        // Kasten auf der jeweiligen Seite davon wegrücken
        let push = |bx: &mut Bounds, m: &Multi| -> bool {
            let out: Multi = diff(m, &room).into_iter().filter(|p| ring_area(&p[0]).abs() > 0.3).collect();
            let cx = (bx.x0 + bx.x1) / 2.0;
            for p in &out {
                let b = bounds(&vec![p.clone()]);
                if b.x0 + b.x1 < 2.0 * cx {
                    bx.x0 = bx.x0.max(b.x1) + 0.5;
                } else {
                    bx.x1 = bx.x1.min(b.x0) - 0.5;
                }
            }
            !out.is_empty()
        };
        let clear = |bx: &mut Bounds| {
            for _ in 0..4 {
                if bx.x1 <= bx.x0 || !push(bx, &rect(bx.x0, bx.y0, bx.x1, bx.y1)) {
                    break;
                }
            }
        };
        // mehrere Höhen probieren, die mit der größten Schrift nehmen (unten bevorzugt)
        let mut best: Option<(f64, Bounds)> = None;
        for k in [0.42, 0.5, 0.58, 0.66, 0.74] {
            let y_mid = ob.y0 + (ob.y1 - ob.y0) * k;
            let strip = inter(&rect(ob.x0 - 1.0, y_mid - th / 2.0, ob.x1 + 1.0, y_mid + th / 2.0), &opening);
            let free = if fig.is_empty() { strip } else { diff(&strip, &fig_grown) };
            let Some(p) = free.iter().max_by(|a, b| ring_area(&a[0]).abs().total_cmp(&ring_area(&b[0]).abs())) else { continue };
            let fbx = bounds(&vec![p.clone()]);
            let mut bx = Bounds { x0: fbx.x0 + 2.5, y0: y_mid - th / 2.0, x1: fbx.x1 - 2.5, y1: y_mid + th / 2.0 };
            clear(&mut bx);
            // Schrifthöhe, die in diesen Kasten passt
            let size = ((bx.x1 - bx.x0) / aspect).min(th);
            if best.as_ref().is_none_or(|(s0, _)| size > s0 * 1.15) {
                best = Some((size, bx));
            }
        }
        // zu kleine Schrift lässt sich nicht schneiden: dann lieber auf den Sockel
        if let Some((_, mut bx)) = best.filter(|(size, _)| *size >= (th * 0.45).max(5.0)) {
            // nach dem Einpassen prüfen, ob Buchstaben anstoßen (schräge Griffe …)
            for _ in 0..6 {
                let letters = fit_text(text, bx, 100.0).area;
                if !push(&mut bx, &letters) {
                    break;
                }
            }
            let ft = fit_text(text, bx, 100.0);
            if !ft.area.is_empty() {
                text_cut_lines = ft.lines.clone();
                let bar = (h_frame * 0.02).max(1.8);
                let bars: Vec<Multi> = line_baselines(&ft.area, 1.0)
                    .into_iter()
                    .filter(|b| b.is_finite())
                    .map(|base| inter(&rect(ob.x0 - w, base - bar * 0.6, ob.x1 + w, base + bar * 0.4), &frame))
                    .collect();
                let mut joined = un(&[front.clone(), ft.area.clone(), un(&bars)]);
                if joined.len() > 1 {
                    dropped = joined.len() - 1;
                    joined = biggest(&joined);
                }
                front = joined;
                on_frame = true;
            }
        }
    }
    // Standlinie: etwas über dem tiefsten Punkt, damit unten eine gerade Kante entsteht
    let flat = (h_frame * 0.015).max(1.5);
    let floor = fb.y0 + flat;
    let all_b = bounds(&front);
    front = inter(&front, &rect(all_b.x0 - 10.0, floor, all_b.x1 + 10.0, all_b.y1 + 10.0));
    // Laschen unter jeder breiten Auflage
    let touch = inter(&front, &rect(all_b.x0 - 10.0, floor, all_b.x1 + 10.0, floor + 0.4));
    let mut spans: Vec<[f64; 2]> = touch.iter().map(|p| { let b = bounds(&vec![p.clone()]); [b.x0, b.x1] }).collect();
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut merged: Vec<[f64; 2]> = Vec::new();
    for s in spans {
        match merged.last_mut() {
            Some(m) if s[0] <= m[1] + 0.5 => m[1] = m[1].max(s[1]),
            _ => merged.push(s),
        }
    }
    let mut tabs: Vec<[f64; 2]> = merged
        .iter()
        .filter(|s| s[1] - s[0] >= 8.0)
        .map(|s| {
            let e = ((s[1] - s[0]) * 0.12).clamp(1.5, 6.0);
            [s[0] + e, s[1] - e]
        })
        .collect();
    if tabs.is_empty() {
        if let Some(s) = merged.iter().max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0]))) {
            tabs.push(*s);
        }
    }
    let tab_area = un(&tabs.iter().map(|s| rect(s[0], floor - t, s[1], floor + 0.3)).collect::<Vec<_>>());
    front = no_specks(un(&[front, tab_area]));
    let pieces = front.len();
    // was nach dem Abschneiden der Standlinie noch auf dem Teil liegt
    let keep_on = |m: &Multi| inter(m, &front);
    let detail = un(&[keep_on(&detail_fig), keep_on(&deco)]);
    let lines: Vec<ScoreLine> = clip_lines(&lines, &front, 0.0);
    let text_cut_lines = clip_lines(&text_cut_lines, &front, 0.0);
    // Foto: Umriss etwas größer als die Öffnung, Tasche noch 0,5 mm mehr
    let mut layers = Vec::new();
    let outer = solid(&front);
    let mut photo = None;
    let mut photo_tight = false;
    let n_layers = match o.photo.as_str() {
        "glue" => 2,
        "slide" => 3,
        _ => 1,
    };
    let mut front_lines = lines;
    front_lines.extend(text_cut_lines);
    layers.push(Piece { name: "front", cut: front.clone(), detail, text: Vec::new(), lines: front_lines });
    if n_layers > 1 && !opening.is_empty() {
        let lap = ((w - 2.5) / 2.0).clamp(1.0, 3.0);
        photo_tight = (w - 2.5) / 2.0 < 2.0;
        // Fenster fürs Foto: Öffnung des Rahmens und größere Löcher der Figur (z. B. in den Ringen),
        // damit das Foto überall durchscheint; Abstand zum Außenrand bleibt
        let min_hole = (area(&opening) * 0.01).max(40.0);
        let holes: Multi = diff(&outer, &front).into_iter().filter(|p| ring_area(&p[0]).abs() >= min_hole).collect();
        let window = un(&[opening.clone(), holes]);
        let pic = inter(&grow(&window, lap, false), &inset(&outer, 2.5));
        let pb = bounds(&pic);
        photo = Some([pb.x1 - pb.x0, pb.y1 - pb.y0]);
        if n_layers == 3 {
            let pocket = inter(&grow(&window, lap + 0.5, false), &inset(&outer, 2.0));
            // alles, was das Foto beim Einschieben von oben überstreicht, ist frei
            let mut middle = diff(&outer, &sweep_up(&pocket, all_b.y1 + 20.0));
            // Reste neben Stufen (Tannenbaum, Wolke): nur ordentliche Stücke bleiben (werden mit verleimt)
            let big = middle.iter().map(|p| ring_area(&p[0]).abs()).fold(0.0, f64::max);
            middle.retain(|p| ring_area(&p[0]).abs() >= big * 0.25);
            layers.push(Piece { name: "middle", cut: middle, ..Default::default() });
        }
        layers.push(Piece { name: "back", cut: outer.clone(), lines: outline_lines(&pic), ..Default::default() });
    }
    // Sockel
    let ab = bounds(&outer);
    let play = o.play.clamp(0.0, 2.0);
    let slot_w = n_layers as f64 * t + play;
    let margin = (h_frame * 0.08).max(10.0);
    let step = (h_frame * 0.025).max(3.0);
    let base_text = has_text && !on_frame;
    let has_sub = !sub.area.is_empty() || !sub.lines.is_empty();
    let th = (h_frame * 0.075).max(7.0);
    // zweite Zeile kleiner als der Name
    let th2 = (th * 0.6).max(5.0);
    let mut d = (h_frame * 0.3).max(40.0);
    let front_h = match (base_text, has_sub) {
        (true, true) => th + 1.5 + th2,
        (true, false) => th,
        (false, true) => th2,
        _ => 0.0,
    };
    if front_h > 0.0 {
        d = d.max(2.0 * (slot_w / 2.0 + front_h + 6.0 + step));
    }
    // Teelicht hinter dem Rahmen: Platz hinter dem Schlitz (3 mm Rand zum Schlitz und zur Kante)
    let light_d = if o.light > 0.0 { o.light.clamp(10.0, 120.0) } else { 0.0 };
    if light_d > 0.0 {
        d = d.max(2.0 * (slot_w / 2.0 + light_d + 6.0 + step));
    }
    let l = (ab.x1 - ab.x0) + 2.0 * margin;
    let xc = (ab.x0 + ab.x1) / 2.0;
    let slots = un(&tabs.iter().map(|s| slot(s[0] - play / 2.0, -slot_w / 2.0, s[1] + play / 2.0, slot_w / 2.0, o.dogbone)).collect::<Vec<_>>());
    let two = o.base_layers >= 2;
    let (tl, td) = if two { (l - 2.0 * step, d - 2.0 * step) } else { (l, d) };
    let top_plate = diff(&round_box(xc - tl / 2.0, -td / 2.0, xc + tl / 2.0, td / 2.0, td * 0.45), &slots);
    let mut top = Piece { name: "baseTop", cut: top_plate, ..Default::default() };
    if front_h > 0.0 {
        let r = td * 0.45;
        let bx = Bounds { x0: xc - tl / 2.0 + r * 0.7, y0: -td / 2.0 + 3.0, x1: xc + tl / 2.0 - r * 0.7, y1: -slot_w / 2.0 - 3.0 };
        if bx.x1 > bx.x0 && bx.y1 > bx.y0 {
            // Name oben, zweite Zeile darunter im gleichen Verhältnis wie geplant
            let k = (bx.y1 - bx.y0) / front_h;
            let split = if base_text && has_sub { bx.y1 - th * k } else { bx.y0 };
            let mut area = Vec::new();
            let mut lines = Vec::new();
            if base_text {
                let ft = fit_text(text, Bounds { y0: split, ..bx }, 100.0);
                area.push(ft.area);
                lines.extend(ft.lines);
            }
            if has_sub {
                let y1 = if base_text { split - 1.5 * k } else { bx.y1 };
                // allein darf die zweite Zeile nicht höher als th2 werden (sonst riesiges Datum)
                let mid = (bx.y0 + y1) / 2.0;
                let half = ((y1 - bx.y0) / 2.0).min(th2 / 2.0);
                let ft = fit_text(sub, Bounds { y0: mid - half, y1: mid + half, ..bx }, 100.0);
                area.push(ft.area);
                lines.extend(ft.lines);
            }
            top.text = un(&area);
            top.lines = lines;
        }
    }
    // Teelicht-Loch in der oberen Platte, hinter dem Rahmen mittig unter der Öffnung
    let mut light = None;
    if light_d > 0.0 {
        let rr = light_d / 2.0;
        let ob = if opening.is_empty() { ab } else { bounds(&opening) };
        let (lo, hi) = (xc - tl / 2.0 + td * 0.45 + rr, xc + tl / 2.0 - td * 0.45 - rr);
        let cx = if lo < hi { ((ob.x0 + ob.x1) / 2.0).clamp(lo, hi) } else { xc };
        let cy = slot_w / 2.0 + 3.0 + rr;
        let hole = Pen { k: light_d }.disk(cx, cy, rr);
        top.cut = diff(&top.cut, &hole);
        light = Some(([cx, cy], light_d));
    }
    let mut base = Vec::new();
    if two {
        base.push(Piece { name: "baseBottom", cut: round_box(xc - l / 2.0, -d / 2.0, xc + l / 2.0, d / 2.0, d * 0.45), ..Default::default() });
    }
    base.push(top);
    let fb2 = bounds(&front);
    Standee {
        layers,
        base,
        w: fb2.x1 - fb2.x0,
        h: fb2.y1 - fb2.y0,
        floor,
        tabs,
        slot_w,
        photo,
        pieces,
        dropped,
        base_l: l,
        base_d: d,
        photo_tight,
        text_moved: has_text && o.text_at == "frame" && !on_frame,
        light,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// most tests have no second line
    fn standee(o: &StandeeOptions, text: &OrnamentText) -> Standee {
        super::standee(o, text, &OrnamentText::default())
    }

    fn is_closed(m: &Multi) -> bool {
        m.iter().all(|p| p.iter().all(|r| r.len() >= 4 && r[0] == r[r.len() - 1]))
    }
    fn all_inside(inner: &Multi, outer: &Multi) -> bool {
        // every point of the engraving lies on the part (a hair of rounding allowed)
        area(&diff(inner, outer)) < 0.05
    }
    fn opts(frame: &str, figure: &str, deco: &str) -> StandeeOptions {
        StandeeOptions { frame: frame.into(), figure: figure.into(), deco: deco.into(), ..Default::default() }
    }

    /// every occasion: one closed piece, details on the part, tabs below the floor line, slots fit the tabs
    #[test]
    fn every_occasion_gives_one_piece_that_stands_in_its_base() {
        for occ in OCCASIONS {
            let (f, g, d) = preset(occ);
            let o = opts(f, g, d);
            let r = standee(&o, &OrnamentText::default());
            let front = &r.layers[0];
            assert_eq!(front.cut.len(), 1, "{occ}: frame and figure must be one piece");
            assert_eq!(r.pieces, 1, "{occ}");
            assert!(is_closed(&front.cut), "{occ}: closed outlines");
            assert!(all_inside(&front.detail, &front.cut), "{occ}: details lie on the part");
            if g != "none" {
                assert!(area(&front.detail) > 20.0, "{occ}: the figure has engraved details");
            }
            if d != "none" {
                // decorations sit on the band, not in the opening
                assert!(area(&front.detail) > 0.0, "{occ}");
            }
            assert!(!r.tabs.is_empty(), "{occ}: at least one tab");
            let b = bounds(&front.cut);
            assert!((b.y0 - (r.floor - o.t)).abs() < 1e-6, "{occ}: tab goes one material thickness below the floor");
            // slot: one per tab, as long as the tab + play, as wide as the material + play
            let top = r.base.last().unwrap();
            assert_eq!(top.cut[0].len() - 1, r.tabs.len(), "{occ}: one slot hole per tab");
            assert!((r.slot_w - (o.t + o.play)).abs() < 1e-9);
            for (hole, tab) in top.cut[0][1..].iter().zip(&r.tabs) {
                let hb = bounds(&vec![vec![hole.clone()]]);
                assert!(((hb.x1 - hb.x0) - (tab[1] - tab[0] + o.play)).abs() < 1e-6, "{occ}: slot length");
                assert!(((hb.y1 - hb.y0) - r.slot_w).abs() < 1e-6, "{occ}: slot width");
                assert!(hb.x0 < tab[0] && hb.x1 > tab[1], "{occ}: tab sits inside its slot");
            }
            // the top plate lies on the bottom plate
            assert_eq!(r.base.len(), 2);
            assert!(all_inside(&solid(&r.base[1].cut), &r.base[0].cut), "{occ}");
        }
    }

    #[test]
    fn every_frame_and_figure_builds_and_joins() {
        for f in FRAMES {
            for g in FIGURES {
                let r = standee(&opts(f, g, "stars"), &OrnamentText::default());
                assert_eq!(r.layers[0].cut.len(), 1, "{f} + {g}");
                assert!(is_closed(&r.layers[0].cut), "{f} + {g}");
                assert!(all_inside(&r.layers[0].detail, &r.layers[0].cut), "{f} + {g}");
            }
        }
    }

    #[test]
    fn no_specks_between_figure_and_frame() {
        for f in FRAMES {
            for g in FIGURES {
                let r = standee(&opts(f, g, "none"), &OrnamentText::default());
                let small = r.layers[0].cut.iter().flat_map(|p| &p[1..]).map(|h| ring_area(h).abs()).fold(f64::MAX, f64::min);
                assert!(small > 1.99, "{f} + {g}: {small}");
            }
        }
    }

    #[test]
    fn mirrored_figure_sits_on_the_right() {
        let left = standee(&opts("heart", "teddy", "none"), &OrnamentText::default());
        let mut o = opts("heart", "teddy", "none");
        o.mirror = true;
        let right = standee(&o, &OrnamentText::default());
        let c = |r: &Standee| { let b = bounds(&r.layers[0].detail); (b.x0 + b.x1) / 2.0 };
        assert!(c(&left) < 0.0 && c(&right) > 0.0, "{} {}", c(&left), c(&right));
    }

    /// photo behind (glue: two layers) and slid in from the top (three layers): slot as wide as all layers,
    /// the middle layer is one U-shaped piece open at the top, the photo is bigger than the window
    #[test]
    fn photo_layers_and_slot_width() {
        for f in FRAMES {
            let mut o = opts(f, "teddy", "hearts");
            o.photo = "slide".into();
            let r = standee(&o, &OrnamentText::default());
            assert_eq!(r.layers.len(), 3, "{f}");
            assert!((r.slot_w - (3.0 * o.t + o.play)).abs() < 1e-9);
            let mid = &r.layers[1];
            assert_eq!(mid.cut.len(), 1, "{f}: middle layer in one piece");
            assert_eq!(mid.cut[0].len(), 1, "{f}: pocket open at the top (no hole)");
            let ph = r.photo.unwrap();
            let ob = bounds(&inset(&solid(&r.layers[0].cut), 0.0));
            assert!(ph[0] > 10.0 && ph[0] < ob.x1 - ob.x0, "{f}: {ph:?}");
            // every layer has the same tabs: same lowest line
            for l in &r.layers {
                assert!((bounds(&l.cut).y0 - (r.floor - o.t)).abs() < 1e-6, "{f}");
            }
            // the photo outline is marked on the back
            assert!(!r.layers[2].lines.is_empty());
            o.photo = "glue".into();
            let r = standee(&o, &OrnamentText::default());
            assert_eq!(r.layers.len(), 2);
            assert!((r.slot_w - (2.0 * o.t + o.play)).abs() < 1e-9);
        }
    }

    /// rings sticking out past the heart: the photo also shows inside the rings (not bare wood),
    /// the photo still slides in from the top and stays inside the outline
    #[test]
    fn photo_reaches_into_the_figure() {
        let photo_of = |fig: &str| {
            let mut o = opts("heart", fig, "none");
            o.photo = "slide".into();
            let r = standee(&o, &OrnamentText::default());
            assert!(r.layers[1].cut.iter().all(|p| p.len() == 1), "{fig}: middle pieces open at the top");
            let outer = solid(&r.layers[0].cut);
            assert!(r.layers[2].lines.iter().flat_map(|l| &l.pts).all(|q| in_region(&outer, q[0], q[1])));
            r.photo.unwrap()
        };
        let plain = photo_of("none");
        let rings = photo_of("rings");
        assert!(rings[0] > plain[0] + 5.0, "{rings:?} {plain:?}");
    }

    #[test]
    fn one_base_layer_and_dogbones() {
        let mut o = opts("arch", "none", "none");
        o.base_layers = 1;
        o.dogbone = 1.5;
        let r = standee(&o, &OrnamentText::default());
        assert_eq!(r.base.len(), 1);
        // the arch stands on its whole width: one long tab
        assert_eq!(r.tabs.len(), 1);
        assert!(r.tabs[0][1] - r.tabs[0][0] > 80.0, "{:?}", r.tabs);
        // dogbones make the slot bigger than the plain rectangle
        let hole = &r.base[0].cut[0][1];
        let plain = (r.tabs[0][1] - r.tabs[0][0] + o.play) * r.slot_w;
        assert!(ring_area(hole).abs() > plain + 1.0);
    }

    /// cut letters are joined to the frame by a bar; base text is engraved in front of the slot
    #[test]
    fn text_in_frame_and_on_base() {
        // a fake word: three separate blocks standing on one line
        let word: Multi = [0.0, 6.0, 12.0].iter().flat_map(|x| rect(*x, 0.0, x + 4.0, 8.0)).collect();
        let text = OrnamentText { area: word, lines: Vec::new() };
        let mut o = opts("circle", "teddy", "none");
        o.text_at = "frame".into();
        let r = standee(&o, &text);
        assert_eq!(r.layers[0].cut.len(), 1, "letters joined to the frame");
        let plain = standee(&opts("circle", "teddy", "none"), &OrnamentText::default());
        assert!(area(&r.layers[0].cut) > area(&plain.layers[0].cut) + 50.0);
        // the rings fill the lower half: the name goes higher up, still into the frame
        let long: Multi = (0..10).flat_map(|i| rect(i as f64 * 6.0, 0.0, i as f64 * 6.0 + 4.0, 8.0)).collect();
        let mut w = opts("arch", "rings", "none");
        w.text_at = "frame".into();
        let r = standee(&w, &OrnamentText { area: long, lines: Vec::new() });
        assert!(r.base.last().unwrap().text.is_empty() && !r.text_moved, "not moved to the base");
        assert!(area(&r.layers[0].cut) > area(&standee(&opts("arch", "rings", "none"), &OrnamentText::default()).layers[0].cut) + 100.0);
        // far too long for the narrow tree: rather on the base than letters too small to cut
        let very_long: Multi = (0..40).flat_map(|i| rect(i as f64 * 6.0, 0.0, i as f64 * 6.0 + 4.0, 8.0)).collect();
        let mut t = opts("tree", "snowman", "none");
        t.text_at = "frame".into();
        let r = standee(&t, &OrnamentText { area: very_long, lines: Vec::new() });
        assert!(r.text_moved && !r.base.last().unwrap().text.is_empty());
        o.text_at = "base".into();
        let r = standee(&o, &text);
        let top = r.base.last().unwrap();
        assert!(!top.text.is_empty());
        assert!(all_inside(&top.text, &top.cut));
        // in front of the slot (negative y = front)
        assert!(bounds(&top.text).y1 < -r.slot_w / 2.0);
    }

    /// a second figure stands on the other side, still one piece with the frame
    #[test]
    fn second_figure_on_the_other_side() {
        let one = standee(&opts("heart", "teddy", "none"), &OrnamentText::default());
        for g2 in FIGURES {
            let mut o = opts("heart", "teddy", "none");
            o.figure2 = g2.into();
            let r = standee(&o, &OrnamentText::default());
            assert_eq!(r.layers[0].cut.len(), 1, "teddy + {g2}");
            assert!(all_inside(&r.layers[0].detail, &r.layers[0].cut), "teddy + {g2}");
            if g2 != "none" {
                // the details of the second figure lie right of the middle
                let right: Multi = inter(&r.layers[0].detail, &rect(0.0, -1e3, 1e3, 1e3));
                let before: Multi = inter(&one.layers[0].detail, &rect(0.0, -1e3, 1e3, 1e3));
                assert!(area(&right) > area(&before) + 10.0, "teddy + {g2}");
            }
        }
    }

    /// LED tea light: a round hole behind the slot in the top plate, the bottom plate stays closed
    #[test]
    fn tea_light_hole_behind_the_frame() {
        for f in FRAMES {
            let mut o = opts(f, "teddy", "hearts");
            o.light = 39.0;
            let r = standee(&o, &OrnamentText::default());
            let ([cx, cy], d) = r.light.expect("hole");
            assert_eq!(d, 39.0);
            let top = r.base.last().unwrap();
            assert_eq!(top.cut[0].len() - 1, r.tabs.len() + 1, "{f}: slots + one hole");
            // behind the slot with 3 mm wood in between, and fully inside the plate
            assert!(cy - d / 2.0 >= r.slot_w / 2.0 + 2.9, "{f}");
            let disk = Pen { k: d }.disk(cx, cy, d / 2.0 + 2.0);
            assert!(all_inside(&disk, &solid(&top.cut)), "{f}: hole stays inside the plate");
            assert!(area(&inter(&disk, &top.cut)) < area(&disk) * 0.6, "{f}: hole is really cut");
            assert_eq!(r.base[0].cut[0].len(), 1, "{f}: bottom plate without holes");
        }
    }

    /// second line (date): small, under the name, in front of the slot
    #[test]
    fn second_line_on_the_base() {
        let word: Multi = (0..5).flat_map(|i| rect(i as f64 * 6.0, 0.0, i as f64 * 6.0 + 4.0, 8.0)).collect();
        let date: Multi = (0..10).flat_map(|i| rect(i as f64 * 6.0, 0.0, i as f64 * 6.0 + 4.0, 8.0)).collect();
        let name = OrnamentText { area: word, lines: Vec::new() };
        let sub = OrnamentText { area: date, lines: Vec::new() };
        let o = opts("circle", "teddy", "none");
        // only the date: at most the small line height
        let r = super::standee(&o, &OrnamentText::default(), &sub);
        let top = r.base.last().unwrap();
        let b = bounds(&top.text);
        assert!(!top.text.is_empty() && b.y1 - b.y0 <= (150.0 * 0.075 * 0.6) + 1e-6, "{}", b.y1 - b.y0);
        assert!(all_inside(&top.text, &top.cut) && b.y1 < -r.slot_w / 2.0);
        // name and date: both on the base, the name above and bigger
        let both = super::standee(&o, &name, &sub);
        let top = both.base.last().unwrap();
        let only_name = standee(&o, &name);
        assert!(area(&top.text) > area(&only_name.base.last().unwrap().text), "date added");
        assert!(all_inside(&top.text, &top.cut) && bounds(&top.text).y1 < -both.slot_w / 2.0);
        assert!(both.base_d > only_name.base_d, "deeper base for two lines");
        // name cut into the frame: the date still goes onto the base
        let mut f = o.clone();
        f.text_at = "frame".into();
        let r = super::standee(&f, &name, &sub);
        assert!(!r.text_moved && !r.base.last().unwrap().text.is_empty());
    }

    #[test]
    fn point_count_follows_the_size() {
        let small = standee(&opts("circle", "none", "none"), &OrnamentText::default());
        let mut o = opts("circle", "none", "none");
        o.size = 600.0;
        let big = standee(&o, &OrnamentText::default());
        let n = |r: &Standee| r.layers[0].cut[0][0].len();
        assert!(n(&big) > n(&small) * 2, "{} {}", n(&big), n(&small));
    }
}
