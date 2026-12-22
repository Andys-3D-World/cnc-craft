//! FORMEN-BIBLIOTHEK (Rechnung): die fertigen Formen als SVG-Pfade in einem 100 × 100-Feld (y nach unten), das kleine
//! Vorschaubild, der genaue Umriss eines Pfads und die SVG-Datei zum Einfügen (Form in gewählter Breite mitten aufs Bett).
//! Pfade Zeichen für Zeichen wie SHAPES in src/editor/shapeLibrary.ts (tests/shapeLibRust.test.ts vergleicht).
//! Den Umriss hat bisher der Browser gemessen (getBBox); hier wird er genau gerechnet (Linien, Bögen, Bézier-Kurven) –
//! Unterschied nur in den letzten Stellen (der Browser rechnet mit 32-Bit-Zahlen).
//! Alle Formen sind hier selbst gezeichnet oder berechnet – keine fremden Grafiken.

use crate::jsmath::{cos, js_num, js_round, sin};
use std::f64::consts::PI;

/// Eine Form: Kennung (Text „sl.<id>“), Gruppe, Pfad
pub struct Shape {
    pub id: &'static str,
    pub cat: &'static str,
    pub d: String,
}

/// Gruppen in der Reihenfolge der Reiter
pub const CATS: [&str; 4] = ["basic", "stars", "symbols", "maker"];

/// Zahl auf zwei Stellen wie String(Math.round(v * 100) / 100)
fn f(v: f64) -> String {
    js_num(js_round(v * 100.0) / 100.0)
}

fn poly(p: &[[f64; 2]]) -> String {
    let parts: Vec<String> = p
        .iter()
        .map(|q| format!("{} {}", f(q[0]), f(q[1])))
        .collect();
    format!("M{} Z", parts.join(" L"))
}

fn circle(cx: f64, cy: f64, r: f64) -> String {
    format!(
        "M{} {} A{} {} 0 1 0 {} {} A{} {} 0 1 0 {} {} Z",
        f(cx - r),
        f(cy),
        f(r),
        f(r),
        f(cx + r),
        f(cy),
        f(r),
        f(r),
        f(cx - r),
        f(cy)
    )
}

fn ngon(n: usize, r: f64, rot: f64) -> String {
    let p: Vec<[f64; 2]> = (0..n)
        .map(|i| {
            let a = (rot + (i as f64 * 360.0) / n as f64) * PI / 180.0;
            [50.0 + r * cos(a), 50.0 + r * sin(a)]
        })
        .collect();
    poly(&p)
}

fn star(n: usize, r1: f64, r2: f64) -> String {
    let p: Vec<[f64; 2]> = (0..n * 2)
        .map(|i| {
            let a = (-90.0 + (i as f64 * 180.0) / n as f64) * PI / 180.0;
            let r = if i % 2 == 1 { r2 } else { r1 };
            [50.0 + r * cos(a), 50.0 + r * sin(a)]
        })
        .collect();
    poly(&p)
}

/// Kurve in Polarform r(θ)
fn polar(r: impl Fn(f64) -> f64, steps: usize) -> String {
    let p: Vec<[f64; 2]> = (0..steps)
        .map(|i| {
            let a = (i as f64 / steps as f64) * PI * 2.0;
            [50.0 + r(a) * cos(a), 50.0 + r(a) * sin(a)]
        })
        .collect();
    poly(&p)
}

fn round_rect(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> String {
    let (fr, a) = (f(r), |x: f64, y: f64| format!("{} {}", f(x), f(y)));
    format!(
        "M{} L{} A{fr} {fr} 0 0 1 {} L{} A{fr} {fr} 0 0 1 {} L{} A{fr} {fr} 0 0 1 {} L{} A{fr} {fr} 0 0 1 {} Z",
        a(x0 + r, y0),
        a(x1 - r, y0),
        a(x1, y0 + r),
        a(x1, y1 - r),
        a(x1 - r, y1),
        a(x0 + r, y1),
        a(x0, y1 - r),
        a(x0, y0 + r),
        a(x0 + r, y0)
    )
}

fn gear(teeth: usize, ro: f64, ri: f64, hole: f64) -> String {
    let mut pts = Vec::new();
    for i in 0..teeth {
        let a = (i as f64 / teeth as f64) * PI * 2.0;
        let w = (PI * 2.0) / teeth as f64;
        for (da, r) in [(0.0, ri), (0.18, ri), (0.3, ro), (0.62, ro), (0.74, ri)] {
            let b = a + da * w;
            pts.push([50.0 + r * cos(b), 50.0 + r * sin(b)]);
        }
    }
    poly(&pts) + " " + &circle(50.0, 50.0, hole)
}

fn sh(id: &'static str, cat: &'static str, d: String) -> Shape {
    Shape { id, cat, d }
}

/// Alle Formen in der Reihenfolge der Bibliothek
pub fn shapes() -> Vec<Shape> {
    let s = |v: &str| v.to_string();
    vec![
        // ---- Grundformen ----
        sh("circle", "basic", circle(50.0, 50.0, 46.0)),
        sh("square", "basic", poly(&[[6.0, 6.0], [94.0, 6.0], [94.0, 94.0], [6.0, 94.0]])),
        sh("roundSquare", "basic", round_rect(6.0, 6.0, 94.0, 94.0, 16.0)),
        sh("triangle", "basic", poly(&[[50.0, 6.0], [96.0, 88.0], [4.0, 88.0]])),
        sh("pentagon", "basic", ngon(5, 47.0, -90.0)),
        sh("hexagon", "basic", ngon(6, 47.0, 0.0)),
        sh("octagon", "basic", ngon(8, 47.0, 22.5)),
        sh("diamond", "basic", poly(&[[50.0, 4.0], [86.0, 50.0], [50.0, 96.0], [14.0, 50.0]])),
        sh("ring", "basic", circle(50.0, 50.0, 46.0) + " " + &circle(50.0, 50.0, 28.0)),
        sh("semicircle", "basic", s("M4 72 A46 46 0 0 1 96 72 Z")),
        sh(
            "plus",
            "basic",
            poly(&[
                [36.0, 6.0],
                [64.0, 6.0],
                [64.0, 36.0],
                [94.0, 36.0],
                [94.0, 64.0],
                [64.0, 64.0],
                [64.0, 94.0],
                [36.0, 94.0],
                [36.0, 64.0],
                [6.0, 64.0],
                [6.0, 36.0],
                [36.0, 36.0],
            ]),
        ),
        sh("frame", "basic", round_rect(4.0, 4.0, 96.0, 96.0, 10.0) + " " + &round_rect(18.0, 18.0, 82.0, 82.0, 5.0)),
        // ---- Sterne & Abzeichen ----
        sh("star5", "stars", star(5, 48.0, 19.0)),
        sh("star6", "stars", star(6, 48.0, 26.0)),
        sh("star8", "stars", star(8, 48.0, 30.0)),
        sh("star12", "stars", star(12, 48.0, 16.0)),
        sh("burst", "stars", star(16, 48.0, 37.0)),
        sh("seal", "stars", polar(|a| 43.0 + 5.0 * cos(24.0 * a), 480)),
        sh("shield", "stars", s("M50 4 L92 16 L92 46 C92 72 72 88 50 96 C28 88 8 72 8 46 L8 16 Z")),
        sh(
            "banner",
            "stars",
            poly(&[
                [2.0, 30.0],
                [20.0, 30.0],
                [20.0, 22.0],
                [80.0, 22.0],
                [80.0, 30.0],
                [98.0, 30.0],
                [88.0, 48.0],
                [98.0, 66.0],
                [80.0, 66.0],
                [80.0, 74.0],
                [20.0, 74.0],
                [20.0, 66.0],
                [2.0, 66.0],
                [12.0, 48.0],
            ]),
        ),
        // ---- Symbole ----
        sh(
            "heart",
            "symbols",
            s("M50 90 C20 68 4 52 4 31 C4 15 16 5 30 5 C40 5 47 11 50 19 C53 11 60 5 70 5 C84 5 96 15 96 31 C96 52 80 68 50 90 Z"),
        ),
        sh("arrow", "symbols", poly(&[[4.0, 38.0], [58.0, 38.0], [58.0, 16.0], [96.0, 50.0], [58.0, 84.0], [58.0, 62.0], [4.0, 62.0]])),
        sh(
            "arrow2",
            "symbols",
            poly(&[
                [4.0, 50.0],
                [28.0, 22.0],
                [28.0, 38.0],
                [72.0, 38.0],
                [72.0, 22.0],
                [96.0, 50.0],
                [72.0, 78.0],
                [72.0, 62.0],
                [28.0, 62.0],
                [28.0, 78.0],
            ]),
        ),
        sh("chevron", "symbols", poly(&[[20.0, 4.0], [50.0, 4.0], [86.0, 50.0], [50.0, 96.0], [20.0, 96.0], [56.0, 50.0]])),
        sh("check", "symbols", poly(&[[6.0, 52.0], [20.0, 38.0], [40.0, 58.0], [80.0, 18.0], [94.0, 32.0], [40.0, 86.0]])),
        sh("bolt", "symbols", poly(&[[60.0, 2.0], [18.0, 56.0], [46.0, 56.0], [38.0, 98.0], [82.0, 40.0], [54.0, 40.0], [68.0, 2.0]])),
        sh("drop", "symbols", s("M50 4 C50 4 16 46 16 64 A34 34 0 0 0 84 64 C84 46 50 4 50 4 Z")),
        sh("moon", "symbols", s("M58 6 A44 44 0 1 0 94 72 A36 36 0 1 1 58 6 Z")),
        sh("cloud", "symbols", s("M26 80 A18 18 0 0 1 22 44 A22 22 0 0 1 60 28 A20 20 0 0 1 92 52 A15 15 0 0 1 80 80 Z")),
        sh(
            "bubble",
            "symbols",
            s("M14 10 L86 10 A10 10 0 0 1 96 20 L96 62 A10 10 0 0 1 86 72 L42 72 L22 92 L26 72 L14 72 A10 10 0 0 1 4 62 L4 20 A10 10 0 0 1 14 10 Z"),
        ),
        sh(
            "house",
            "symbols",
            poly(&[[50.0, 4.0], [96.0, 44.0], [84.0, 44.0], [84.0, 96.0], [16.0, 96.0], [16.0, 44.0], [4.0, 44.0]])
                + " "
                + &poly(&[[42.0, 54.0], [58.0, 54.0], [58.0, 70.0], [42.0, 70.0]]),
        ),
        sh("gear", "symbols", gear(12, 48.0, 39.0, 13.0)),
        sh(
            "flower",
            "symbols",
            polar(|a| 22.0 + 26.0 * (cos(2.5 * a + PI / 4.0)).abs(), 360) + " " + &circle(50.0, 50.0, 8.0),
        ),
        sh("leaf", "symbols", s("M8 92 C8 40 40 8 92 8 C92 60 60 92 8 92 Z")),
        sh(
            "paw",
            "symbols",
            s("M50 50 C68 50 82 70 78 84 C75 94 62 90 50 90 C38 90 25 94 22 84 C18 70 32 50 50 50 Z ")
                + &circle(22.0, 40.0, 10.0)
                + " "
                + &circle(40.0, 22.0, 10.0)
                + " "
                + &circle(60.0, 22.0, 10.0)
                + " "
                + &circle(78.0, 40.0, 10.0),
        ),
        sh(
            "tree",
            "symbols",
            poly(&[
                [50.0, 2.0],
                [80.0, 34.0],
                [66.0, 34.0],
                [88.0, 62.0],
                [70.0, 62.0],
                [94.0, 86.0],
                [58.0, 86.0],
                [58.0, 98.0],
                [42.0, 98.0],
                [42.0, 86.0],
                [6.0, 86.0],
                [30.0, 62.0],
                [12.0, 62.0],
                [34.0, 34.0],
                [20.0, 34.0],
            ]),
        ),
        // ---- Maker-Teile ----
        sh("tag", "maker", poly(&[[30.0, 14.0], [96.0, 14.0], [96.0, 86.0], [30.0, 86.0], [4.0, 50.0]]) + " " + &circle(26.0, 50.0, 6.0)),
        sh("keychain", "maker", round_rect(4.0, 24.0, 96.0, 76.0, 26.0) + " " + &circle(22.0, 50.0, 7.0)),
        sh("coaster", "maker", polar(|a| 46.0 + 3.5 * cos(16.0 * a), 480)),
        sh(
            "puzzle",
            "maker",
            s("M20 20 L42 20 A10 10 0 1 1 58 20 L80 20 L80 42 A10 10 0 1 1 80 58 L80 80 L58 80 A10 10 0 1 0 42 80 L20 80 L20 58 A10 10 0 1 0 20 42 Z"),
        ),
        sh(
            "plate",
            "maker",
            round_rect(4.0, 14.0, 96.0, 86.0, 8.0)
                + " "
                + &circle(14.0, 24.0, 3.5)
                + " "
                + &circle(86.0, 24.0, 3.5)
                + " "
                + &circle(14.0, 76.0, 3.5)
                + " "
                + &circle(86.0, 76.0, 3.5),
        ),
        sh(
            "bracket",
            "maker",
            poly(&[[6.0, 6.0], [30.0, 6.0], [30.0, 70.0], [94.0, 70.0], [94.0, 94.0], [6.0, 94.0]])
                + " "
                + &circle(18.0, 24.0, 5.0)
                + " "
                + &circle(76.0, 82.0, 5.0),
        ),
    ]
}

/// Kleines Vorschaubild (eigene Pfade, keine fremden Daten)
pub fn shape_svg(d: &str, size: f64) -> String {
    format!(
        r#"<svg viewBox="-2 -2 104 104" width="{s}" height="{s}"><path d="{d}" fill="currentColor" fill-opacity="0.18" fill-rule="evenodd" stroke="currentColor" stroke-width="2.5"/></svg>"#,
        s = js_num(size)
    )
}

/// Umriss (x, y, Breite, Höhe) eines SVG-Pfads mit absoluten Befehlen M L C A Z – genau, ohne Kontrollpunkte
pub fn path_box(d: &str) -> Option<[f64; 4]> {
    let mut toks: Vec<Tok> = Vec::new();
    let b = d.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_alphabetic() {
            toks.push(Tok::Cmd(c));
            i += 1;
        } else if c == b'-' || c == b'.' || c.is_ascii_digit() {
            let st = i;
            i += 1;
            while i < b.len()
                && (b[i].is_ascii_digit()
                    || b[i] == b'.'
                    || b[i] == b'e'
                    || ((b[i] == b'-' || b[i] == b'+') && b[i - 1] == b'e'))
            {
                i += 1;
            }
            toks.push(Tok::Num(d[st..i].parse().ok()?));
        } else {
            i += 1;
        }
    }
    let mut bb = Bounds::default();
    let (mut cur, mut start) = ([0.0, 0.0], [0.0, 0.0]);
    let mut k = 0;
    let mut cmd = 0u8;
    let num = |k: &mut usize| -> Option<f64> {
        match toks.get(*k) {
            Some(Tok::Num(v)) => {
                *k += 1;
                Some(*v)
            }
            _ => None,
        }
    };
    while k < toks.len() {
        if let Tok::Cmd(c) = toks[k] {
            cmd = c;
            k += 1;
            if c == b'Z' || c == b'z' {
                cur = start;
                continue;
            }
        }
        match cmd {
            b'M' => {
                cur = [num(&mut k)?, num(&mut k)?];
                start = cur;
                bb.add(cur);
                cmd = b'L';
            }
            b'L' => {
                cur = [num(&mut k)?, num(&mut k)?];
                bb.add(cur);
            }
            b'C' => {
                let p1 = [num(&mut k)?, num(&mut k)?];
                let p2 = [num(&mut k)?, num(&mut k)?];
                let p3 = [num(&mut k)?, num(&mut k)?];
                cubic(&mut bb, cur, p1, p2, p3);
                cur = p3;
            }
            b'A' => {
                let (rx, ry, rot) = (num(&mut k)?, num(&mut k)?, num(&mut k)?);
                let (large, sweep) = (num(&mut k)? != 0.0, num(&mut k)? != 0.0);
                let to = [num(&mut k)?, num(&mut k)?];
                arc(&mut bb, cur, rx, ry, rot, large, sweep, to);
                cur = to;
            }
            _ => return None,
        }
    }
    bb.ok.then(|| [bb.x0, bb.y0, bb.x1 - bb.x0, bb.y1 - bb.y0])
}

enum Tok {
    Cmd(u8),
    Num(f64),
}

#[derive(Default)]
struct Bounds {
    ok: bool,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

impl Bounds {
    fn add(&mut self, p: [f64; 2]) {
        if !self.ok {
            (self.x0, self.y0, self.x1, self.y1, self.ok) = (p[0], p[1], p[0], p[1], true);
        }
        self.x0 = self.x0.min(p[0]);
        self.y0 = self.y0.min(p[1]);
        self.x1 = self.x1.max(p[0]);
        self.y1 = self.y1.max(p[1]);
    }
}

fn cubic(bb: &mut Bounds, p0: [f64; 2], p1: [f64; 2], p2: [f64; 2], p3: [f64; 2]) {
    bb.add(p3);
    let at = |t: f64, j: usize| {
        let u = 1.0 - t;
        u * u * u * p0[j] + 3.0 * u * u * t * p1[j] + 3.0 * u * t * t * p2[j] + t * t * t * p3[j]
    };
    for j in 0..2 {
        // Ableitung = a t² + b t + c
        let a = -p0[j] + 3.0 * p1[j] - 3.0 * p2[j] + p3[j];
        let b = 2.0 * (p0[j] - 2.0 * p1[j] + p2[j]);
        let c = p1[j] - p0[j];
        let mut ts = Vec::new();
        if a.abs() < 1e-12 {
            if b.abs() > 1e-12 {
                ts.push(-c / b);
            }
        } else {
            let disc = b * b - 4.0 * a * c;
            if disc >= 0.0 {
                let r = disc.sqrt();
                ts.push((-b + r) / (2.0 * a));
                ts.push((-b - r) / (2.0 * a));
            }
        }
        for t in ts {
            if t > 0.0 && t < 1.0 {
                bb.add([at(t, 0), at(t, 1)]);
            }
        }
    }
}

/// Bogen nach SVG (Endpunkt-Form → Mittelpunkt-Form, SVG 1.1 Anhang F.6.5), Extrempunkte im überstrichenen Winkel
#[allow(clippy::too_many_arguments)]
fn arc(
    bb: &mut Bounds,
    p0: [f64; 2],
    rx: f64,
    ry: f64,
    rot_deg: f64,
    large: bool,
    sweep: bool,
    p1: [f64; 2],
) {
    bb.add(p1);
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || (p0[0] == p1[0] && p0[1] == p1[1]) {
        return;
    }
    let phi = rot_deg.to_radians();
    let (cp, sp) = (phi.cos(), phi.sin());
    let dx = (p0[0] - p1[0]) / 2.0;
    let dy = (p0[1] - p1[1]) / 2.0;
    let x1 = cp * dx + sp * dy;
    let y1 = -sp * dx + cp * dy;
    let lam = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lam > 1.0 {
        rx *= lam.sqrt();
        ry *= lam.sqrt();
    }
    let num = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = (num / den).sqrt();
    if large == sweep {
        co = -co;
    }
    let cxp = co * rx * y1 / ry;
    let cyp = -co * ry * x1 / rx;
    let cx = cp * cxp - sp * cyp + (p0[0] + p1[0]) / 2.0;
    let cy = sp * cxp + cp * cyp + (p0[1] + p1[1]) / 2.0;
    let ang = |ux: f64, uy: f64| uy.atan2(ux);
    let t1 = ang((x1 - cxp) / rx, (y1 - cyp) / ry);
    let mut dt = ang((-x1 - cxp) / rx, (-y1 - cyp) / ry) - t1;
    if sweep && dt < 0.0 {
        dt += 2.0 * PI;
    } else if !sweep && dt > 0.0 {
        dt -= 2.0 * PI;
    }
    let pt = |t: f64| {
        [
            cx + rx * cp * t.cos() - ry * sp * t.sin(),
            cy + rx * sp * t.cos() + ry * cp * t.sin(),
        ]
    };
    // Winkel, an denen x bzw. y am größten/kleinsten ist
    let tx = (-ry * sp).atan2(rx * cp);
    let ty = (ry * cp).atan2(rx * sp);
    for base in [tx, tx + PI, ty, ty + PI] {
        // liegt der Winkel im überstrichenen Bereich t1 … t1 + dt?
        let rel = (base - t1).rem_euclid(2.0 * PI);
        let inside = if dt >= 0.0 {
            rel <= dt
        } else {
            rel == 0.0 || rel - 2.0 * PI >= dt
        };
        if inside {
            bb.add(pt(base));
        }
    }
}

/// SVG-Datei: Form mit size mm Breite mitten auf dem Bett (bed_w × bed_h mm)
pub fn shape_file(d: &str, size: f64, bed_w: f64, bed_h: f64) -> String {
    let [x, y, w, h] = path_box(d)
        .filter(|b| b[2] > 0.0)
        .unwrap_or([0.0, 0.0, 100.0, 100.0]);
    let k = size / w;
    let tx = bed_w / 2.0 - (x + w / 2.0) * k;
    let ty = bed_h / 2.0 - (y + h / 2.0) * k;
    let (bw, bh) = (js_num(bed_w), js_num(bed_h));
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{bw}mm" height="{bh}mm" viewBox="0 0 {bw} {bh}"><path transform="translate({} {}) scale({})" d="{d}" fill="none" stroke="black"/></svg>"#,
        f(tx),
        f(ty),
        js_num(k)
    )
}

/// Dateiname aus dem Namen der Form: nur Buchstaben, Ziffern, Leerzeichen, _ und - (wie /[^\p{L}\p{N} _-]/gu)
pub fn file_name(name: &str) -> String {
    let mut o: String = name
        .chars()
        .filter(|c| c.is_alphabetic() || c.is_numeric() || matches!(c, ' ' | '_' | '-'))
        .collect();
    o.push_str(".svg");
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_boxes() {
        let all = shapes();
        assert_eq!(all.len(), 42);
        let bx = |id: &str| path_box(&all.iter().find(|s| s.id == id).unwrap().d).unwrap();
        let near = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
        assert!(
            near(bx("circle"), [4.0, 4.0, 92.0, 92.0]),
            "{:?}",
            bx("circle")
        );
        assert!(near(bx("square"), [6.0, 6.0, 88.0, 88.0]));
        assert!(
            near(bx("roundSquare"), [6.0, 6.0, 88.0, 88.0]),
            "{:?}",
            bx("roundSquare")
        );
        assert!(
            near(bx("semicircle"), [4.0, 26.0, 92.0, 46.0]),
            "{:?}",
            bx("semicircle")
        );
        // Herz: die Kurven gehen nicht bis zu den Kontrollpunkten
        let h = bx("heart");
        assert!(
            h[1] > 5.0 - 1e-9 && h[1] < 6.0 && (h[3] + h[1] - 90.0).abs() < 1e-9,
            "{h:?}"
        );
        // Mond: großer Bogen um (55,9 | 50), reicht links bis 11,9
        let m = bx("moon");
        assert!(
            m[0] > 11.9 && m[0] < 12.0 && (m[3] - 88.0).abs() < 1e-9,
            "{m:?}"
        );
        assert!(shape_file("M0 0 L10 0 L10 5 Z", 20.0, 300.0, 200.0)
            .contains(r#"translate(140 95) scale(2)"#));
        assert_eq!(file_name("Stern (5) ä/ö"), "Stern 5 äö.svg");
    }
}

/// Befehl "shape_lib": {} → {shapes: [{id, cat, d}], cats}; {d} → {box: [x, y, w, h] | null};
/// {d, size, bedW, bedH} → {svg} (Datei zum Einfügen)
pub fn run(a: &serde_json::Value) -> Result<serde_json::Value, String> {
    use serde_json::json;
    let n = |k: &str| a.get(k).and_then(|v| v.as_f64());
    if let Some(d) = a.get("d").and_then(|v| v.as_str()) {
        if let (Some(size), Some(bw), Some(bh)) = (n("size"), n("bedW"), n("bedH")) {
            return Ok(json!({ "svg": shape_file(d, size, bw, bh) }));
        }
        return Ok(json!({ "box": path_box(d) }));
    }
    let list: Vec<_> = shapes()
        .into_iter()
        .map(|s| json!({ "id": s.id, "cat": s.cat, "d": s.d }))
        .collect();
    Ok(json!({ "shapes": list, "cats": CATS }))
}
