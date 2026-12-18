//! TEIL VOM FOTO – DIE RECHNUNG (Fenster in scanwin.rs):
//! Auf einem ausgedruckten Blatt sitzen vier Marken in den Ecken. Das Teil kommt auf das Blatt, ein Foto von oben reicht:
//! - Marken finden (dunkle Rahmen mit hellem Loch, die unten links zusätzlich mit Punkt), ihre 16 Ecken auf Bruchteile eines
//!   Bildpunkts genau bestimmen, daraus Perspektive und Linse rechnen (kleinste Quadrate). Blattgröße wird erkannt
//! - Blatt entzerren (feste Zahl Bildpunkte je mm), Beleuchtung und Papierfarbe herausrechnen
//! - Umrisse nachfahren (imagetrace.rs), Löcher erkennen, Zugabe, Korrektur für die Dicke des Teils und für den Ausdruck
//! Koordinaten des Blatts: mm, Nullpunkt unten links, Y nach oben. Es wird nur gerechnet, nichts geht an die Maschine.
//! Geprüft mit gerechneten Fotos (Tests unten), nicht mit einer echten Kamera.
use crate::cameramath::{distort, from_norm, good_quad, solve, to_norm, undistort};
use crate::importplt::Pt;
use crate::picture::{self, Rgba};
use crate::polyoffset::{offset_polygon, point_in_poly, polygon_area};
use crate::imagetrace;
use rayon::prelude::*;

pub type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    pub key: &'static str,
    pub w: f64,
    pub h: f64,
}
pub const PAPERS: [Paper; 3] = [Paper { key: "A4", w: 210.0, h: 297.0 }, Paper { key: "A3", w: 297.0, h: 420.0 }, Paper { key: "Letter", w: 215.9, h: 279.4 }];

/// Abstand der Marken vom Blattrand, Seite einer Marke, Loch, Punkt der Marke unten links (mm)
const EDGE: f64 = 10.0;
const MARK: f64 = 16.0;
const HOLE: f64 = 8.0;
const DOT: f64 = 4.0;
/// Prüflinie auf dem Blatt (mm) und ihre Höhe über dem unteren Rand
pub const LINE: f64 = 100.0;
const LINE_Y: f64 = 21.0;
/// das Foto wird auf höchstens so viele Punkte verkleinert
const SIDE: f64 = 3000.0;
/// schlechter dürfen die Marken nicht passen (mm)
const MAX_ERR: f64 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fail {
    /// so viele Marken gefunden
    Marks(usize),
    /// Marken gefunden, aber sie passen zu keinem Blatt
    NoFit,
}

impl Paper {
    /// Mitten der Marken: unten links, unten rechts, oben rechts, oben links
    fn centers(&self) -> [P; 4] {
        let d = EDGE + MARK / 2.0;
        [[d, d], [self.w - d, d], [self.w - d, self.h - d], [d, self.h - d]]
    }
}
fn corners(c: P) -> [P; 4] {
    let r = MARK / 2.0;
    [[c[0] - r, c[1] - r], [c[0] + r, c[1] - r], [c[0] + r, c[1] + r], [c[0] - r, c[1] + r]]
}

// ------------------------------------------------------------------ Blatt zum Ausdrucken

/// Blatt als PDF (eine Seite, 1:1). `note` = eine Zeile in der Sprache des Programms
pub fn pdf(p: &Paper, note: &str) -> Vec<u8> {
    let k = 72.0 / 25.4;
    let mut c = String::from("0 g\n");
    let sq = |c: &mut String, m: P, s: f64| c.push_str(&format!("{:.3} {:.3} {:.3} {:.3} re\n", (m[0] - s / 2.0) * k, (m[1] - s / 2.0) * k, s * k, s * k));
    for (i, &m) in p.centers().iter().enumerate() {
        sq(&mut c, m, MARK);
        sq(&mut c, m, HOLE);
        if i == 0 {
            sq(&mut c, m, DOT);
        }
        // gerade-ungerade gefüllt: das Loch bleibt weiß, der Punkt darin schwarz
        c.push_str("f*\n");
    }
    let x0 = (p.w - LINE) / 2.0;
    let seg = |c: &mut String, a: P, b: P| c.push_str(&format!("{:.3} {:.3} m {:.3} {:.3} l S\n", a[0] * k, a[1] * k, b[0] * k, b[1] * k));
    c.push_str(&format!("0 G {:.3} w\n", 0.25 * k));
    seg(&mut c, [x0, LINE_Y], [x0 + LINE, LINE_Y]);
    for i in 0..=10 {
        let x = x0 + i as f64 * 10.0;
        let h = if i % 5 == 0 { 2.5 } else { 1.2 };
        seg(&mut c, [x, LINE_Y - h], [x, LINE_Y + h]);
    }
    let text = |c: &mut String, y: f64, size: f64, s: &str| {
        // Standardschrift ohne eingebettete Datei: nur einfache Zeichen; Klammern fallen in ascii() weg
        let s = crate::jobtext::ascii(s).replace('\\', "/");
        c.push_str(&format!("BT /F1 {size} Tf {:.3} {:.3} Td ({s}) Tj ET\n", x0 * k, y * k));
    };
    text(&mut c, 15.2, 8.0, &format!("CNC Craft - {} - {LINE} mm", p.key));
    text(&mut c, 11.6, 6.5, note);
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R /ViewerPreferences << /PrintScaling /None >> >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>", p.w * k, p.h * k),
        format!("<< /Length {} >>\nstream\n{c}endstream", c.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut at = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        at.push(out.len());
        out.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
    }
    let x = out.len();
    out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
    for a in at {
        out.push_str(&format!("{a:010} 00000 n \n"));
    }
    out.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n", objs.len() + 1));
    out.into_bytes()
}

// ------------------------------------------------------------------ Marken finden

struct Gray {
    w: usize,
    h: usize,
    v: Vec<f32>,
}
impl Gray {
    /// Helligkeit an einer Stelle (Punktmitten bei ganzen Zahlen), linear dazwischen
    fn at(&self, x: f64, y: f64) -> f64 {
        let (x, y) = (x.clamp(0.0, self.w as f64 - 1.001), y.clamp(0.0, self.h as f64 - 1.001));
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x - i as f64, y - j as f64);
        let g = |a: usize, b: usize| self.v[b.min(self.h - 1) * self.w + a.min(self.w - 1)] as f64;
        (g(i, j) * (1.0 - fx) + g(i + 1, j) * fx) * (1.0 - fy) + (g(i, j + 1) * (1.0 - fx) + g(i + 1, j + 1) * fx) * fy
    }
}

/// dunkler als die Umgebung? (Mittelwert eines Fensters von etwa 1/7 der Bildseite)
fn dark_mask(g: &Gray) -> Vec<bool> {
    let (w, h) = (g.w, g.h);
    let mut sum = vec![0f64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0.0;
        for x in 0..w {
            row += g.v[y * w + x] as f64;
            sum[(y + 1) * (w + 1) + x + 1] = sum[y * (w + 1) + x + 1] + row;
        }
    }
    let r = (w.max(h) / 14).max(8);
    (0..w * h)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let (x0, x1, y0, y1) = (x.saturating_sub(r), (x + r + 1).min(w), y.saturating_sub(r), (y + r + 1).min(h));
            let s = |a: usize, b: usize| sum[b * (w + 1) + a];
            let mean = (s(x1, y1) - s(x0, y1) - s(x1, y0) + s(x0, y0)) / ((x1 - x0) * (y1 - y0)) as f64;
            (g.v[i] as f64) < mean * 0.72
        })
        .collect()
}

struct Mark {
    c: P,
    /// Ecken in Bildpunkten, der Reihe nach
    q: [P; 4],
    dot: bool,
}

fn quad_area(q: &[P; 4]) -> f64 {
    polygon_area(q).abs()
}
fn line_cross(a: (P, P), b: (P, P)) -> Option<P> {
    let d = a.1[0] * b.1[1] - a.1[1] * b.1[0];
    if d.abs() < 1e-9 {
        return None;
    }
    let t = ((b.0[0] - a.0[0]) * b.1[1] - (b.0[1] - a.0[1]) * b.1[0]) / d;
    Some([a.0[0] + a.1[0] * t, a.0[1] + a.1[1] * t])
}
/// Ausgleichsgerade: Punkt und Richtung
fn fit_line(p: &[P]) -> Option<(P, P)> {
    let n = p.len() as f64;
    if n < 4.0 {
        return None;
    }
    let m = [p.iter().map(|q| q[0]).sum::<f64>() / n, p.iter().map(|q| q[1]).sum::<f64>() / n];
    let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
    for q in p {
        let (x, y) = (q[0] - m[0], q[1] - m[1]);
        a += x * x;
        b += x * y;
        c += y * y;
    }
    let t = 0.5 * (2.0 * b).atan2(a - c);
    Some((m, [t.cos(), t.sin()]))
}

/// Ecken genau bestimmen: an jeder Kante den Übergang dunkel → hell suchen, Geraden legen, schneiden
fn refine(g: &Gray, q: &[P; 4]) -> Option<[P; 4]> {
    let c = [q.iter().map(|p| p[0]).sum::<f64>() / 4.0, q.iter().map(|p| p[1]).sum::<f64>() / 4.0];
    let mut lines = Vec::new();
    for i in 0..4 {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len < 6.0 {
            return None;
        }
        let mut n = [dy / len, -dx / len];
        if (c[0] - a[0]) * n[0] + (c[1] - a[1]) * n[1] > 0.0 {
            n = [-n[0], -n[1]];
        }
        let r = (len * 0.13).clamp(1.5, 8.0);
        let mut pts: Vec<P> = Vec::new();
        for k in 0..=30 {
            let t = 0.1 + 0.8 * k as f64 / 30.0;
            let m = [a[0] + dx * t, a[1] + dy * t];
            let v = |s: f64| g.at(m[0] + n[0] * s, m[1] + n[1] * s);
            let (dark, light) = (v(-r), v(r));
            if light - dark < 20.0 {
                continue;
            }
            let mid = (dark + light) / 2.0;
            let mut s = -r;
            while s < r {
                let (v0, v1) = (v(s), v(s + 0.25));
                if v0 < mid && v1 >= mid {
                    let s = s + 0.25 * (mid - v0) / (v1 - v0);
                    pts.push([m[0] + n[0] * s, m[1] + n[1] * s]);
                    break;
                }
                s += 0.25;
            }
        }
        let off = |l: &(P, P), p: &P| ((p[0] - l.0[0]) * l.1[1] - (p[1] - l.0[1]) * l.1[0]).abs();
        let first = fit_line(&pts)?;
        let mut d: Vec<f64> = pts.iter().map(|p| off(&first, p)).collect();
        d.sort_by(f64::total_cmp);
        let lim = (d[d.len() / 2] * 3.0).max(0.15);
        pts.retain(|p| off(&first, p) <= lim);
        lines.push(fit_line(&pts)?);
    }
    let mut out = [[0.0; 2]; 4];
    for i in 0..4 {
        // Ecke i liegt zwischen Kante i−1 und Kante i
        out[i] = line_cross(lines[(i + 3) % 4], lines[i])?;
        if (out[i][0] - q[i][0]).hypot(out[i][1] - q[i][1]) > 10.0 {
            return None;
        }
    }
    Some(out)
}

fn marks(g: &Gray) -> Vec<Mark> {
    let (w, h) = (g.w, g.h);
    let dark = dark_mask(g);
    let mut lab = vec![0u32; w * h];
    let mut out = Vec::new();
    let mut n = 0u32;
    let mut stack: Vec<usize> = Vec::new();
    let big = w.max(h) / 3;
    for s in 0..w * h {
        if !dark[s] || lab[s] != 0 {
            continue;
        }
        n += 1;
        lab[s] = n;
        stack.push(s);
        let mut px: Vec<u32> = Vec::new();
        let (mut x0, mut x1, mut y0, mut y1) = (w, 0, h, 0);
        while let Some(i) = stack.pop() {
            px.push(i as u32);
            let (x, y) = (i % w, i / w);
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
            let mut go = |j: usize| {
                if dark[j] && lab[j] == 0 {
                    lab[j] = n;
                    stack.push(j);
                }
            };
            if x > 0 {
                go(i - 1);
            }
            if x + 1 < w {
                go(i + 1);
            }
            if y > 0 {
                go(i - w);
            }
            if y + 1 < h {
                go(i + w);
            }
        }
        let (bw, bh) = (x1 + 1 - x0, y1 + 1 - y0);
        if bw < 14 || bh < 14 || bw > big || bh > big || bw > bh * 3 || bh > bw * 3 || x0 == 0 || y0 == 0 || x1 + 1 == w || y1 + 1 == h {
            continue;
        }
        out.extend(one_mark(g, &dark, &lab, n, &px, (x0, y0, bw, bh)));
    }
    out
}

/// Ist dieser dunkle Fleck eine Marke?
fn one_mark(g: &Gray, dark: &[bool], lab: &[u32], n: u32, px: &[u32], (x0, y0, bw, bh): (usize, usize, usize, usize)) -> Option<Mark> {
    let w = g.w;
    // von außen fluten: was innen übrig bleibt, ist das Loch
    let (fw, fh) = (bw + 2, bh + 2);
    let own = |fx: usize, fy: usize| fx > 0 && fy > 0 && fx <= bw && fy <= bh && lab[(y0 + fy - 1) * w + x0 + fx - 1] == n;
    let mut seen = vec![false; fw * fh];
    let mut st = vec![0usize];
    seen[0] = true;
    while let Some(i) = st.pop() {
        let (x, y) = (i % fw, i / fw);
        let mut go = |x: usize, y: usize| {
            let j = y * fw + x;
            if !seen[j] && !own(x, y) {
                seen[j] = true;
                st.push(j);
            }
        };
        if x > 0 {
            go(x - 1, y);
        }
        if x + 1 < fw {
            go(x + 1, y);
        }
        if y > 0 {
            go(x, y - 1);
        }
        if y + 1 < fh {
            go(x, y + 1);
        }
    }
    let (mut hole, mut spot, mut hx, mut hy) = (0.0, 0.0, 0.0, 0.0);
    for fy in 1..=bh {
        for fx in 1..=bw {
            if seen[fy * fw + fx] || own(fx, fy) {
                continue;
            }
            let (x, y) = (x0 + fx - 1, y0 + fy - 1);
            hole += 1.0;
            hx += x as f64;
            hy += y as f64;
            if dark[y * w + x] {
                spot += 1.0;
            }
        }
    }
    let all = hole + px.len() as f64;
    if !(0.12..0.42).contains(&(hole / all)) {
        return None;
    }
    let dot = match spot / hole {
        s if s < 0.05 => false,
        s if (0.1..0.5).contains(&s) => true,
        _ => return None,
    };
    let p = |i: u32| [(i as usize % w) as f64, (i as usize / w) as f64];
    let far = |from: P| px.iter().map(|&i| p(i)).max_by(|a, b| (a[0] - from[0]).hypot(a[1] - from[1]).total_cmp(&(b[0] - from[0]).hypot(b[1] - from[1])));
    let m = [x0 as f64 + bw as f64 / 2.0, y0 as f64 + bh as f64 / 2.0];
    let a = far(m)?;
    let c = far(a)?;
    let side = |q: P| (c[0] - a[0]) * (q[1] - a[1]) - (c[1] - a[1]) * (q[0] - a[0]);
    let b = px.iter().map(|&i| p(i)).max_by(|s, t| side(*s).total_cmp(&side(*t)))?;
    let d = px.iter().map(|&i| p(i)).min_by(|s, t| side(*s).total_cmp(&side(*t)))?;
    let q = [a, b, c, d];
    if !good_quad(&q) || !(0.75..1.15).contains(&(quad_area(&q) / all)) {
        return None;
    }
    let q = refine(g, &q)?;
    let c = line_cross((q[0], [q[2][0] - q[0][0], q[2][1] - q[0][1]]), (q[1], [q[3][0] - q[1][0], q[3][1] - q[1][1]]))?;
    // das Loch sitzt in der Mitte
    let size = quad_area(&q).sqrt();
    ((hx / hole - c[0]).hypot(hy / hole - c[1]) < size * 0.12).then_some(Mark { c, q, dot })
}

// ------------------------------------------------------------------ Perspektive

type H = [f64; 9];

fn apply(h: &H, x: f64, y: f64) -> P {
    let w = h[6] * x + h[7] * y + h[8];
    [(h[0] * x + h[1] * y + h[2]) / w, (h[3] * x + h[4] * y + h[5]) / w]
}
fn inverse(m: &H) -> Option<H> {
    let c = [m[4] * m[8] - m[5] * m[7], m[2] * m[7] - m[1] * m[8], m[1] * m[5] - m[2] * m[4], m[5] * m[6] - m[3] * m[8], m[0] * m[8] - m[2] * m[6], m[2] * m[3] - m[0] * m[5], m[3] * m[7] - m[4] * m[6], m[1] * m[6] - m[0] * m[7], m[0] * m[4] - m[1] * m[3]];
    let d = m[0] * c[0] + m[1] * c[3] + m[2] * c[6];
    (d.abs() > 1e-15).then(|| c.map(|v| v / d))
}
/// Homographie aus vier oder mehr Punktpaaren (kleinste Quadrate); Blatt in mm → Bild normiert
fn fit_h(src: &[P], dst: &[P]) -> Option<H> {
    let (mut a, mut b) = (vec![vec![0.0; 8]; 8], vec![0.0; 8]);
    for (s, d) in src.iter().zip(dst) {
        // Blatt in dm: alle Zahlen etwa 1
        let (x, y) = (s[0] / 100.0, s[1] / 100.0);
        for (row, v) in [([x, y, 1.0, 0.0, 0.0, 0.0, -d[0] * x, -d[0] * y], d[0]), ([0.0, 0.0, 0.0, x, y, 1.0, -d[1] * x, -d[1] * y], d[1])] {
            for i in 0..8 {
                for j in 0..8 {
                    a[i][j] += row[i] * row[j];
                }
                b[i] += row[i] * v;
            }
        }
    }
    let h = solve(&a, &b)?;
    let h = [h[0] / 100.0, h[1] / 100.0, h[2], h[3] / 100.0, h[4] / 100.0, h[5], h[6] / 100.0, h[7] / 100.0, 1.0];
    h.iter().all(|v| v.is_finite()).then_some(h)
}
/// mittlerer Fehler auf dem Blatt (mm)
fn error_mm(h: &H, src: &[P], dst: &[P]) -> f64 {
    let Some(i) = inverse(h) else { return f64::INFINITY };
    let s: f64 = src.iter().zip(dst).map(|(s, d)| { let q = apply(&i, d[0], d[1]); (q[0] - s[0]).powi(2) + (q[1] - s[1]).powi(2) }).sum();
    let e = (s / src.len() as f64).sqrt();
    if e.is_finite() { e } else { f64::INFINITY }
}

pub struct Found {
    pub paper: Paper,
    /// Blatt (mm) → Bild (normiert, ohne Linsenfehler)
    h: H,
    k1: f64,
    /// so genau passen die 16 Ecken (mm)
    pub err: f64,
    img: Rgba,
}

/// Marken suchen und das Blatt erkennen
pub fn find(photo: &Rgba) -> Result<Found, Fail> {
    let s = 1f64.min(SIDE / photo.w.max(photo.h) as f64);
    let (w, h) = (((photo.w as f64 * s).round() as u32).max(1), ((photo.h as f64 * s).round() as u32).max(1));
    let img = picture::resize(&picture::over_white(photo), w, h);
    let g = Gray { w: w as usize, h: h as usize, v: img.px.chunks_exact(4).map(|d| 0.299 * d[0] as f32 + 0.587 * d[1] as f32 + 0.114 * d[2] as f32).collect() };
    let mut m = marks(&g);
    m.sort_by(|a, b| quad_area(&b.q).total_cmp(&quad_area(&a.q)));
    m.truncate(16);
    if m.len() < 4 || !m.iter().any(|q| q.dot) {
        return Err(Fail::Marks(m.len().min(3)));
    }
    let ar = w as f64 / h as f64;
    let norm = |p: P| to_norm((p[0] + 0.5) / w as f64, (p[1] + 0.5) / h as f64, ar);
    let mut best: Option<(f64, Paper, Vec<P>, Vec<P>)> = None;
    let rest: Vec<usize> = (0..m.len()).filter(|&i| !m[i].dot).collect();
    for d in (0..m.len()).filter(|&i| m[i].dot) {
        for a in 0..rest.len() {
            for b in a + 1..rest.len() {
                for c in b + 1..rest.len() {
                    let mut four = [d, rest[a], rest[b], rest[c]];
                    let mid = [four.iter().map(|&i| m[i].c[0]).sum::<f64>() / 4.0, four.iter().map(|&i| m[i].c[1]).sum::<f64>() / 4.0];
                    // gegen den Uhrzeigersinn, wie man es sieht, ab der Marke mit Punkt
                    let ang = |i: usize| (mid[1] - m[i].c[1]).atan2(m[i].c[0] - mid[0]);
                    let turn = |i: usize| (ang(i) - ang(d)).rem_euclid(std::f64::consts::TAU);
                    four[1..].sort_by(|&x, &y| turn(x).total_cmp(&turn(y)));
                    let cs = four.map(|i| norm(m[i].c));
                    if !good_quad(&cs) {
                        continue;
                    }
                    for p in PAPERS {
                        let Some((src, dst)) = pairs(&p, &cs, &four.map(|i| m[i].q.map(norm))) else { continue };
                        let Some(h) = fit_h(&src, &dst) else { continue };
                        let e = error_mm(&h, &src, &dst);
                        if best.as_ref().is_none_or(|b| e < b.0) {
                            best = Some((e, p, src, dst));
                        }
                    }
                }
            }
        }
    }
    let Some((e0, paper, src, dst)) = best else { return Err(Fail::NoFit) };
    // Linse: nur, wenn es deutlich besser passt
    let try_k = |k: f64| {
        let d: Vec<P> = dst.iter().map(|p| undistort(p[0], p[1], k)).collect();
        fit_h(&src, &d).map_or((f64::INFINITY, None), |h| (error_mm(&h, &src, &d), Some(h)))
    };
    let (mut k, mut step) = (0.0, 0.04);
    for _ in 0..12 {
        for _ in 0..6 {
            let (l, m, r) = (try_k(k - step).0, try_k(k).0, try_k(k + step).0);
            if l < m && l <= r && k - step > -0.3 {
                k -= step;
            } else if r < m && k + step < 0.3 {
                k += step;
            } else {
                break;
            }
        }
        step /= 2.0;
    }
    if try_k(k).0 > e0 * 0.6 {
        k = 0.0;
    }
    let (err, h) = try_k(k);
    match h {
        Some(h) if err <= MAX_ERR => Ok(Found { paper, h, k1: k, err, img }),
        _ => Err(Fail::NoFit),
    }
}

/// Ecken der vier Marken den Ecken auf dem Blatt zuordnen
fn pairs(p: &Paper, centers: &[P; 4], quads: &[[P; 4]; 4]) -> Option<(Vec<P>, Vec<P>)> {
    let sheet = p.centers();
    let h = fit_h(&sheet, centers)?;
    let (mut src, mut dst) = (Vec::new(), Vec::new());
    for (c, q) in sheet.iter().zip(quads) {
        let mut used = [false; 4];
        for s in corners(*c) {
            let e = apply(&h, s[0], s[1]);
            let d = |i: usize| (q[i][0] - e[0]).hypot(q[i][1] - e[1]);
            let i = (0..4).min_by(|&a, &b| d(a).total_cmp(&d(b)))?;
            if std::mem::replace(&mut used[i], true) {
                return None;
            }
            src.push(s);
            dst.push(q[i]);
        }
    }
    Some((src, dst))
}

// ------------------------------------------------------------------ Blatt entzerren

/// Das Blatt von oben: Farbbild für die Vorschau und „wie viel heller als das Teil ist das Papier“ (255 = Papier)
pub struct Flat {
    pub paper: Paper,
    pub w: usize,
    pub h: usize,
    /// Bildpunkte je mm
    pub ppm: f64,
    pub rgba: Vec<u8>,
    pub v: Vec<f32>,
    /// Schwelle, die das Programm vorschlägt
    pub auto: f64,
    pub err: f64,
    /// Stelle auf dem Blatt unter der Bildmitte (für die Dicke)
    pub foot: P,
}

/// Stellen, an denen kein Teil gesucht wird: Rand, Marken, Streifen mit der Prüflinie
fn blocked(p: &Paper, x: f64, y: f64) -> bool {
    let m = EDGE + MARK + 1.5;
    x < 5.0 || y < m || x > p.w - 5.0 || y > p.h - 5.0 || y > p.h - m && (x < m || x > p.w - m)
}

impl Found {
    fn pixel(&self, x: f64, y: f64) -> P {
        let n = apply(&self.h, x, y);
        let n = distort(n[0], n[1], self.k1);
        let uv = from_norm(n[0], n[1], self.img.w as f64 / self.img.h as f64);
        [uv[0] * self.img.w as f64 - 0.5, uv[1] * self.img.h as f64 - 0.5]
    }

    pub fn flatten(&self) -> Flat {
        let p = self.paper;
        let ppm = if p.w > 250.0 { 4.5 } else { 6.0 };
        let (w, h) = ((p.w * ppm).round() as usize, (p.h * ppm).round() as usize);
        let (iw, ih) = (self.img.w as usize, self.img.h as usize);
        let mm = |x: usize, y: usize| [(x as f64 + 0.5) / ppm, p.h - (y as f64 + 0.5) / ppm];
        let mut rgba = vec![255u8; w * h * 4];
        rgba.par_chunks_exact_mut(w * 4).enumerate().for_each(|(y, row)| {
            for x in 0..w {
                let q = mm(x, y);
                let s = self.pixel(q[0], q[1]);
                if !(s[0] >= 0.0 && s[1] >= 0.0 && s[0] < iw as f64 - 1.0 && s[1] < ih as f64 - 1.0) {
                    continue;
                }
                let (i, j) = (s[0] as usize, s[1] as usize);
                let (fx, fy) = (s[0] - i as f64, s[1] - j as f64);
                for c in 0..3 {
                    let g = |a: usize, b: usize| self.img.px[(b * iw + a) * 4 + c] as f64;
                    let v = (g(i, j) * (1.0 - fx) + g(i + 1, j) * fx) * (1.0 - fy) + (g(i, j + 1) * (1.0 - fx) + g(i + 1, j + 1) * fx) * fy;
                    row[x * 4 + c] = v.round() as u8;
                }
            }
        });
        let light = paper_light(&p, &rgba, w, h, ppm);
        let v: Vec<f32> = (0..w * h)
            .into_par_iter()
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let q = mm(x, y);
                if blocked(&p, q[0], q[1]) {
                    return 255.0;
                }
                let b = basis(&p, q);
                let l = (0..3).map(|c| rgba[i * 4 + c] as f64 / light[c].iter().zip(b).map(|(a, b)| a * b).sum::<f64>().max(20.0)).fold(1.0, f64::min);
                (l * 255.0) as f32
            })
            .collect();
        let inside: Vec<f32> = (0..w * h).filter(|&i| { let q = mm(i % w, i / w); !blocked(&p, q[0], q[1]) }).map(|i| v[i]).collect();
        let auto = imagetrace::otsu(&inside).clamp(60.0, 225.0);
        let foot = inverse(&self.h).map_or([p.w / 2.0, p.h / 2.0], |i| apply(&i, 0.0, 0.0));
        Flat { paper: p, w, h, ppm, rgba, v, auto, err: self.err, foot }
    }
}

fn basis(p: &Paper, q: P) -> [f64; 6] {
    let (x, y) = (q[0] / p.w * 2.0 - 1.0, q[1] / p.h * 2.0 - 1.0);
    [1.0, x, y, x * x, x * y, y * y]
}

/// Farbe des leeren Papiers als weiche Fläche je Farbkanal: erst aus dem Blattrand, dann aus allem, was dazu passt
fn paper_light(p: &Paper, rgba: &[u8], w: usize, h: usize, ppm: f64) -> [[f64; 6]; 3] {
    let mut pts: Vec<(P, [f64; 3], bool)> = Vec::new();
    let step = (ppm * 2.0) as usize;
    for y in (step / 2..h).step_by(step) {
        for x in (step / 2..w).step_by(step) {
            let q = [(x as f64 + 0.5) / ppm, p.h - (y as f64 + 0.5) / ppm];
            let edge = q[0].min(q[1]).min(p.w - q[0]).min(p.h - q[1]);
            let rim = (3.0..EDGE - 1.5).contains(&edge);
            if rim || !blocked(p, q[0], q[1]) {
                let i = (y * w + x) * 4;
                pts.push((q, [rgba[i] as f64, rgba[i + 1] as f64, rgba[i + 2] as f64], rim));
            }
        }
    }
    // Ausreißer am Rand (Finger, Tischkante): nur die helle Hälfte zählt
    let sum = |c: &[f64; 3]| c[0] + c[1] + c[2];
    let mut rim: Vec<f64> = pts.iter().filter(|q| q.2).map(|q| sum(&q.1)).collect();
    rim.sort_by(f64::total_cmp);
    let mid = rim.get(rim.len() / 2).copied().unwrap_or(600.0);
    let mut use_: Vec<bool> = pts.iter().map(|q| q.2 && sum(&q.1) > mid * 0.7).collect();
    let mut out = [[200.0, 0.0, 0.0, 0.0, 0.0, 0.0]; 3];
    for round in 0..6 {
        let (mut a, mut b) = (vec![vec![0.0; 6]; 6], [[0.0; 6]; 3]);
        for (q, _) in pts.iter().zip(&use_).filter(|(_, u)| **u) {
            let f = basis(p, q.0);
            for i in 0..6 {
                for j in 0..6 {
                    a[i][j] += f[i] * f[j];
                }
                for c in 0..3 {
                    b[c][i] += f[i] * q.1[c];
                }
            }
        }
        for c in 0..3 {
            if let Some(s) = solve(&a, &b[c]) {
                out[c].copy_from_slice(&s);
            }
        }
        // Runde für Runde enger
        let tol = if round < 2 { 0.12 } else { 0.07 };
        for (q, u) in pts.iter().zip(&mut use_) {
            let f = basis(p, q.0);
            *u = (0..3).all(|c| { let l: f64 = out[c].iter().zip(f).map(|(a, b)| a * b).sum(); (q.1[c] - l).abs() < tol * l.max(20.0) });
        }
        if use_.iter().filter(|u| **u).count() < 30 {
            break;
        }
    }
    out
}

// ------------------------------------------------------------------ Umrisse

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub threshold: f64,
    /// Linien vereinfachen (mm)
    pub smooth: f64,
    /// kleinere Flecken fallen weg (mm²)
    pub min_area: f64,
    pub holes: bool,
    /// Zugabe rundum (mm, − = kleiner); Löcher werden entsprechend kleiner
    pub grow: f64,
    /// Dicke des Teils und Abstand der Kamera vom Blatt (mm)
    pub thick: f64,
    pub dist: f64,
    /// gemessene Länge der Prüflinie (mm)
    pub line: f64,
}
impl Default for Opts {
    fn default() -> Self {
        Opts { threshold: 128.0, smooth: 0.1, min_area: 20.0, holes: true, grow: 0.0, thick: 0.0, dist: 600.0, line: LINE }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    /// Blatt-mm, wie im Foto (für die Vorschau)
    pub seen: Vec<P>,
    /// fertige Kontur in mm (Dicke, Ausdruck und Zugabe eingerechnet); kann leer sein, wenn die Zugabe alles schluckt
    pub out: Vec<Vec<P>>,
    pub hole: bool,
    /// reicht an den Rand des nutzbaren Bereichs
    pub cut: bool,
}

pub fn outline(f: &Flat, o: &Opts) -> Vec<Loop> {
    let t = imagetrace::Opts { w: f.w, h: f.h, threshold: o.threshold, invert: false, blur: 1, smooth: (o.smooth * f.ppm).max(0.05), min_area: o.min_area * f.ppm * f.ppm, center: false, edges: false, edge_lo: imagetrace::EDGE_LO, edge_hi: imagetrace::EDGE_HI };
    let mm = |q: &Pt| [q.x / f.ppm, f.paper.h - q.y / f.ppm];
    let loops: Vec<Vec<P>> = imagetrace::trace_all(&f.v, &t).iter().map(|l| l.pts.iter().map(mm).collect()).filter(|l: &Vec<P>| l.len() > 2).collect();
    let depth: Vec<usize> = loops.iter().enumerate().map(|(i, l)| loops.iter().enumerate().filter(|(j, m)| *j != i && polygon_area(m).abs() > polygon_area(l).abs() && point_in_poly(l[0][0], l[0][1], m)).count()).collect();
    // Dicke: die Oberkante ist näher an der Kamera und erscheint größer, vom Punkt unter der Kamera aus
    let near = if o.thick > 0.0 && o.dist > o.thick { (o.dist - o.thick) / o.dist } else { 1.0 };
    let scale = if o.line > 0.0 { o.line / LINE } else { 1.0 };
    loops
        .into_iter()
        .zip(depth)
        .filter(|(_, d)| o.holes || *d == 0)
        .map(|(seen, d)| {
            let hole = d % 2 == 1;
            let real: Vec<P> = seen.iter().map(|q| [0, 1].map(|i| (f.foot[i] + (q[i] - f.foot[i]) * near) * scale)).collect();
            let out = if o.grow.abs() < 1e-6 { vec![real] } else { offset_polygon(&real, if hole { -o.grow } else { o.grow }, 0.01) };
            let r = 0.6;
            let cut = seen.iter().any(|q| [[r, 0.0], [-r, 0.0], [0.0, r], [0.0, -r]].iter().any(|d| blocked(&f.paper, q[0] + d[0], q[1] + d[1])));
            Loop { seen, out, hole, cut }
        })
        .collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Was auf dem Blatt liegt: Farbe an einer Stelle (mm)
    pub type Thing = dyn Fn(f64, f64) -> Option<[f64; 3]> + Sync;

    /// Farbe des Ausdrucks
    fn printed(p: &Paper, x: f64, y: f64) -> f64 {
        for (i, c) in p.centers().iter().enumerate() {
            let d = (x - c[0]).abs().max((y - c[1]).abs());
            if d < MARK / 2.0 {
                return if d > HOLE / 2.0 || i == 0 && d < DOT / 2.0 { 35.0 } else { 235.0 };
            }
        }
        if (y - LINE_Y).abs() < 0.13 && (x - p.w / 2.0).abs() < LINE / 2.0 {
            return 35.0;
        }
        235.0
    }

    /// Gerechnetes Foto: Blatt auf dunklem Tisch, schräg von oben, mit Linse, Lichtverlauf und Rauschen
    pub fn photo(p: &Paper, quad: [P; 4], k1: f64, w: usize, h: usize, thing: &Thing) -> Rgba {
        let ar = w as f64 / h as f64;
        let src = [[0.0, 0.0], [p.w, 0.0], [p.w, p.h], [0.0, p.h]];
        let dst = quad.map(|q| to_norm(q[0], q[1], ar));
        let inv = inverse(&fit_h(&src, &dst).unwrap()).unwrap();
        let px: Vec<u8> = (0..w * h)
            .into_par_iter()
            .flat_map_iter(|i| {
                let (x, y) = ((i % w) as f64, (i / w) as f64);
                let mut sum = [0.0; 3];
                // 3 × 3 Punkte je Bildpunkt: weiche Kanten wie bei einer Kamera
                for s in 0..9 {
                    let n = to_norm((x + (s % 3) as f64 / 3.0 + 1.0 / 6.0) / w as f64, (y + (s / 3) as f64 / 3.0 + 1.0 / 6.0) / h as f64, ar);
                    let n = undistort(n[0], n[1], k1);
                    let q = apply(&inv, n[0], n[1]);
                    let c = if q[0] < 0.0 || q[1] < 0.0 || q[0] > p.w || q[1] > p.h { [70.0, 55.0, 45.0] } else { thing(q[0], q[1]).unwrap_or([printed(p, q[0], q[1]); 3]) };
                    for (a, b) in sum.iter_mut().zip(c) {
                        *a += b / 9.0;
                    }
                }
                // Licht von links oben, gelbliche Lampe, etwas Rauschen (fest, nicht zufällig)
                let light = 1.05 - 0.3 * x / w as f64 - 0.15 * y / h as f64;
                let noise = (((i as u64).wrapping_mul(2654435761) >> 7) % 13) as f64 - 6.0;
                let c = |v: f64, f: f64| (v * light * f + noise).clamp(0.0, 255.0) as u8;
                [c(sum[0], 1.0), c(sum[1], 0.97), c(sum[2], 0.86), 255]
            })
            .collect();
        Rgba { w: w as u32, h: h as u32, px }
    }
    /// Quadrat 60 mm mit Loch Ø 20 und Kreis Ø 40 daneben
    pub fn parts(x: f64, y: f64) -> Option<[f64; 3]> {
        let sq = (x - 70.0).abs() < 30.0 && (y - 170.0).abs() < 30.0 && (x - 70.0).hypot(y - 170.0) > 10.0;
        let round = (x - 150.0).hypot(y - 90.0) < 20.0;
        if sq { Some([60.0, 60.0, 65.0]) } else { round.then_some([225.0, 190.0, 60.0]) }
    }
    const STRAIGHT: [P; 4] = [[0.14, 0.93], [0.86, 0.93], [0.86, 0.07], [0.14, 0.07]];
    const TILTED: [P; 4] = [[0.08, 0.88], [0.9, 0.95], [0.82, 0.12], [0.2, 0.06]];

    fn size(l: &[P]) -> P {
        let f = |i: usize| l.iter().map(|q| q[i]).fold(f64::MIN, f64::max) - l.iter().map(|q| q[i]).fold(f64::MAX, f64::min);
        [f(0), f(1)]
    }
    fn check(f: &Flat, tol: f64) {
        let l = outline(f, &Opts { threshold: f.auto, ..Default::default() });
        assert_eq!(l.len(), 3, "{:?}", l.iter().map(|q| size(&q.seen)).collect::<Vec<_>>());
        let get = |want: f64| l.iter().find(|q| (size(&q.seen)[0] - want).abs() < 2.0).unwrap_or_else(|| panic!("{want}"));
        for (want, hole) in [(60.0, false), (20.0, true), (40.0, false)] {
            let q = get(want);
            let s = size(&q.out[0]);
            assert!((s[0] - want).abs() < tol && (s[1] - want).abs() < tol, "{want}: {s:?}");
            assert_eq!((q.hole, q.cut), (hole, false));
        }
        let c = &get(60.0).seen;
        let (x0, y1) = (c.iter().map(|q| q[0]).fold(f64::MAX, f64::min), c.iter().map(|q| q[1]).fold(f64::MIN, f64::max));
        assert!((x0 - 40.0).abs() < tol && (y1 - 200.0).abs() < tol, "{x0} {y1}");
    }

    #[test]
    fn straight_tilted_turned_and_bent() {
        // Blatt auf dem Kopf: die Marke mit Punkt ist dann oben rechts
        let upside = [STRAIGHT[2], STRAIGHT[3], STRAIGHT[0], STRAIGHT[1]];
        for (name, q, k1, tol) in [("gerade", STRAIGHT, 0.0, 0.2), ("schräg", TILTED, 0.0, 0.25), ("gedreht", upside, 0.0, 0.2), ("Linse", TILTED, -0.06, 0.35)] {
            let f = find(&photo(&PAPERS[0], q, k1, 1500, 2000, &parts)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert_eq!(f.paper.key, "A4", "{name}");
            assert!(f.err < 0.15, "{name}: {}", f.err);
            check(&f.flatten(), tol);
        }
    }

    #[test]
    fn paper_size_is_recognised() {
        for p in PAPERS {
            let f = find(&photo(&p, STRAIGHT, 0.0, 1500, 2000, &|_, _| None)).unwrap();
            assert_eq!(f.paper, p);
            let f = f.flatten();
            assert!(outline(&f, &Opts { threshold: f.auto, ..Default::default() }).is_empty(), "leeres Blatt");
        }
    }

    #[test]
    fn missing_marks_are_reported() {
        let cover = |x: f64, y: f64| (x < 40.0 && y > 250.0).then_some([70.0, 55.0, 45.0]);
        assert_eq!(find(&photo(&PAPERS[0], STRAIGHT, 0.0, 900, 1200, &cover)).err(), Some(Fail::Marks(3)));
        let gray = Rgba { w: 300, h: 200, px: vec![128; 300 * 200 * 4] };
        assert_eq!(find(&gray).err(), Some(Fail::Marks(0)));
        assert!(find(&Rgba { w: 1, h: 1, px: vec![0; 4] }).is_err());
    }

    #[test]
    fn allowance_thickness_and_print_scale() {
        let f = find(&photo(&PAPERS[0], STRAIGHT, 0.0, 1500, 2000, &parts)).unwrap().flatten();
        let o = Opts { threshold: f.auto, ..Default::default() };
        let w = |o: &Opts, hole: bool| { let l = outline(&f, o); let m = l.iter().filter(|q| q.hole == hole).max_by(|a, b| polygon_area(&a.seen).abs().total_cmp(&polygon_area(&b.seen).abs())).unwrap(); size(&m.out[0])[0] };
        let (a, b) = (w(&o, false), w(&o, true));
        let g = Opts { grow: 0.5, ..o.clone() };
        assert!((w(&g, false) - a - 1.0).abs() < 0.03 && (b - w(&g, true) - 1.0).abs() < 0.05);
        assert!((w(&Opts { thick: 30.0, ..o.clone() }, false) / a - 0.95).abs() < 1e-6);
        assert!((w(&Opts { line: 97.0, ..o.clone() }, false) / a - 0.97).abs() < 1e-6);
        assert_eq!(outline(&f, &Opts { holes: false, ..o.clone() }).len(), 2);
        // Teil liegt über den Rand hinaus
        let over = find(&photo(&PAPERS[0], STRAIGHT, 0.0, 1500, 2000, &|x, y| ((y - 150.0).abs() < 20.0 && x > 120.0).then_some([50.0; 3]))).unwrap().flatten();
        assert!(outline(&over, &Opts { threshold: over.auto, ..Default::default() })[0].cut);
    }

    #[test]
    fn sheet_is_a_real_size_pdf() {
        for p in PAPERS {
            let b = pdf(&p, "Größe (100 %) drucken");
            let t = String::from_utf8(b).unwrap();
            assert!(t.starts_with("%PDF-1.4") && t.ends_with("%%EOF\n") && t.contains("/PrintScaling /None"));
            assert!(t.contains(&format!("/MediaBox [0 0 {:.3} {:.3}]", p.w * 72.0 / 25.4, p.h * 72.0 / 25.4)));
            let at: usize = t.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
            assert!(t[at..].starts_with("xref"));
        }
    }

    /// Bilder zum Ausprobieren im Programm: SCAN_OUT=Ordner cargo test --release scan_files -- --ignored
    #[test]
    #[ignore = "schreibt Dateien"]
    fn scan_files() {
        let dir = std::path::PathBuf::from(std::env::var("SCAN_OUT").unwrap());
        let i = photo(&PAPERS[0], TILTED, -0.03, 2250, 3000, &parts);
        image::RgbaImage::from_raw(i.w, i.h, i.px).unwrap().save(dir.join("teil.png")).unwrap();
        std::fs::write(dir.join("blatt.pdf"), pdf(&PAPERS[0], "Bei 100 % drucken, nicht an die Seite anpassen")).unwrap();
    }
}
