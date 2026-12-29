//! SCHRIFT DER OBERFLÄCHE: auf jedem System dieselbe. Früher kam sie vom Computer (San Francisco, Segoe UI, DejaVu) – Texte
//! waren dann je nach System anders breit, und manche Zeichen fehlten. Jetzt stecken Open Sans und Roboto Mono (beide OFL,
//! Lizenz in public/fonts/…) fest im Programm. Open Sans steht etwas schmaler (Achse „wdth“): so breit wie früher die
//! Schrift am Mac, aber mit größeren Kleinbuchstaben.
//! Chinesische Zeichen kommen aus Noto Sans SC (auch OFL). Die Datei ist 18 MB groß und liegt ohnehin im Schriften-Ordner des
//! Programms (fontlib.rs), darum wird sie von dort gelesen und nicht noch einmal eingebaut.
//!
//! Zeichen, die weder diese Schriften noch die Ersatzschriften von egui haben (✓, ⌂, ③ …), sind hier als Striche
//! beschrieben; `symbols` macht daraus beim Start eine kleine Schrift.
use eframe::egui::epaint::text::{FontTweak, VariationCoords};
use eframe::egui::FontData;
use std::sync::OnceLock;

pub const SANS: &[u8] = include_bytes!("../../public/fonts/opensans/OpenSans-Variable.ttf");
const MONO: &[u8] = include_bytes!("../../public/fonts/robotomono/RobotoMono-Variable.ttf");
/// Breite von Open Sans (75–100)
const WIDTH: f32 = 88.0;
/// Platz über und unter der Grundlinie, in Schriftgrößen (Open Sans selbst: 1,07 und 0,29 – das zieht alle Zeilen auseinander)
const UP: f32 = 0.967;
const DOWN: f32 = 0.211;

/// Schriften für egui: Name und Daten
pub struct Fonts {
    pub data: Vec<(&'static str, FontData)>,
    pub regular: &'static str,
    pub semi: &'static str,
    pub bold: &'static str,
    pub mono: &'static str,
    /// gleich hinter der eigentlichen Schrift
    pub symbols: &'static str,
    /// für chinesische Zeichen, ganz hinten in der Reihe: normal, halbfett, fett (None = Datei fehlt)
    pub cjk: Option<[&'static str; 3]>,
}

/// Noto Sans SC aus dem Schriften-Ordner (einmal gelesen; die Schnitte teilen sich die Daten)
fn cjk() -> Option<&'static FontData> {
    static F: OnceLock<Option<FontData>> = OnceLock::new();
    F.get_or_init(|| {
        let b = std::fs::read(crate::fontlib::root()?.join(crate::fontlib::CJK_FILE)).ok()?;
        // eine kaputte Datei würde egui beim Start abbrechen lassen
        ttf_parser::Face::parse(&b, 0).ok()?;
        Some(FontData::from_owned(row_height(&b)))
    })
    .as_ref()
}

pub fn fonts() -> Fonts {
    static SETS: OnceLock<[Vec<u8>; 3]> = OnceLock::new();
    let [sans, mono, symbols] = SETS.get_or_init(|| [row_height(SANS), row_height(MONO), build_symbols()]);
    let weight = |w: f32| FontTweak { coords: VariationCoords::new([(b"wght", w), (b"wdth", WIDTH)]), ..Default::default() };
    let mut data = vec![
        ("ui", FontData::from_static(sans).tweak(weight(400.0))),
        ("ui-semi", FontData::from_static(sans).tweak(weight(600.0))),
        ("ui-bold", FontData::from_static(sans).tweak(weight(720.0))),
        ("mono", FontData::from_static(mono)),
        ("ui-symbols", FontData::from_static(symbols)),
    ];
    let cjk = cjk().map(|f| {
        [("cjk", 400.0), ("cjk-semi", 600.0), ("cjk-bold", 720.0)].map(|(name, w)| {
            data.push((name, f.clone().tweak(FontTweak { coords: VariationCoords::new([(b"wght", w)]), ..Default::default() })));
            name
        })
    });
    Fonts {
        data,
        regular: "ui",
        semi: "ui-semi",
        bold: "ui-bold",
        mono: "mono",
        symbols: "ui-symbols",
        cjk,
    }
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}
fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}
/// Anfang einer Tabelle in der Schriftdatei
fn table(b: &[u8], tag: &[u8; 4]) -> Option<usize> {
    (0..u16_at(b, 4) as usize).map(|i| 12 + 16 * i).find(|r| &b[*r..*r + 4] == tag).map(|r| u32_at(b, r + 8))
}
/// Dieselbe Schrift mit der Zeilenhöhe `UP` + `DOWN` (nur im Speicher)
fn row_height(font: &[u8]) -> Vec<u8> {
    let mut b = font.to_vec();
    let (Some(head), Some(hhea)) = (table(&b, b"head"), table(&b, b"hhea")) else { return b };
    let em = u16_at(&b, head + 18) as f32;
    let (up, down) = ((UP * em).round() as i16, (DOWN * em).round() as i16);
    let mut put = |at: usize, v: i16| b[at..at + 2].copy_from_slice(&v.to_be_bytes());
    put(hhea + 4, up);
    put(hhea + 6, -down);
    put(hhea + 8, 0);
    if let Some(os2) = table(font, b"OS/2") {
        for (at, v) in [(68, up), (70, -down), (72, 0), (74, up), (76, down)] {
            put(os2 + at, v);
        }
    }
    b
}

// ---------- eigene Zeichen ----------

type P = [f32; 2];
/// Bild eines Zeichens in einem Feld 24 × 24 (y nach unten), wie die Symbole in core/src/icons.rs
#[derive(Default)]
struct Sign {
    lines: Vec<Vec<P>>,
    rings: Vec<(P, f32)>,
}
/// Strichbreite im Feld
const PEN: f32 = 2.0;

fn signs() -> Vec<(char, Sign)> {
    let l = |lines: &[&[P]]| Sign { lines: lines.iter().map(|l| l.to_vec()).collect(), rings: vec![] };
    let wave = |x0: f32, x1: f32| (0..=24).map(|i| i as f32 / 24.0).map(|t| [x0 + (x1 - x0) * t, 12.0 - 5.0 * (t * std::f32::consts::TAU).sin()]).collect::<Vec<P>>();
    let around = |r: f32, from: f32, to: f32| (0..=28).map(|i| (from + (to - from) * i as f32 / 28.0).to_radians()).map(|a| [12.0 + r * a.cos(), 12.0 + r * a.sin()]).collect::<Vec<P>>();
    // Stern: Umriss und innen ein kleinerer, damit er gefüllt aussieht
    let star_of = |r: f32| (0..=10).map(|i| (if i % 2 == 0 { r } else { r * 0.45 }, (i as f32 * 36.0 - 90.0).to_radians())).map(|(r, a)| [12.0 + r * a.cos(), 12.8 + r * a.sin()]).collect::<Vec<P>>();
    let (star, inner) = (star_of(9.4), star_of(5.0));
    let mut v = vec![
        ('✓', l(&[&[[4.5, 12.5], [10.0, 18.0], [20.0, 6.5]]])),
        ('✖', l(&[&[[6.0, 6.0], [18.0, 18.0]], &[[18.0, 6.0], [6.0, 18.0]]])),
        ('⚠', l(&[&[[12.0, 3.5], [21.5, 20.0], [2.5, 20.0], [12.0, 3.5]], &[[12.0, 9.5], [12.0, 14.0]], &[[12.0, 17.0], [12.0, 17.1]]])),
        ('⟳', Sign { lines: vec![around(8.5, -20.0, 280.0), vec![[10.8, 0.8], [13.6, 3.7], [10.4, 6.4]]], rings: vec![] }),
        ('⌘', Sign {
            lines: vec![vec![[8.5, 5.5], [8.5, 18.5]], vec![[15.5, 5.5], [15.5, 18.5]], vec![[5.5, 8.5], [18.5, 8.5]], vec![[5.5, 15.5], [18.5, 15.5]]],
            rings: vec![([5.5, 5.5], 3.0), ([18.5, 5.5], 3.0), ([5.5, 18.5], 3.0), ([18.5, 18.5], 3.0)],
        }),
        ('★', l(&[&star, &inner, &[[12.0, 12.7], [12.0, 12.9]]])),
        ('✕', l(&[&[[6.0, 6.0], [18.0, 18.0]], &[[18.0, 6.0], [6.0, 18.0]]])),
        ('✗', l(&[&[[6.0, 6.0], [18.0, 18.0]], &[[18.0, 6.0], [6.0, 18.0]]])),
        ('＋', l(&[&[[12.0, 5.0], [12.0, 19.0]], &[[5.0, 12.0], [19.0, 12.0]]])),
        ('⌂', l(&[&[[3.0, 11.5], [12.0, 3.5], [21.0, 11.5]], &[[6.0, 9.5], [6.0, 20.0], [18.0, 20.0], [18.0, 9.5]]])),
        ('⌃', l(&[&[[6.0, 15.0], [12.0, 8.5], [18.0, 15.0]]])),
        ('⌥', l(&[&[[3.0, 6.0], [9.0, 6.0], [15.0, 18.0], [21.0, 18.0]], &[[14.0, 6.0], [21.0, 6.0]]])),
        ('⏎', l(&[&[[20.0, 6.0], [20.0, 14.0], [4.0, 14.0]], &[[8.5, 9.5], [4.0, 14.0], [8.5, 18.5]]])),
        ('⏚', l(&[&[[12.0, 3.0], [12.0, 11.0]], &[[4.0, 11.0], [20.0, 11.0]], &[[7.0, 15.5], [17.0, 15.5]], &[[10.0, 20.0], [14.0, 20.0]]])),
        ('∥', l(&[&[[8.5, 4.0], [8.5, 20.0]], &[[15.5, 4.0], [15.5, 20.0]]])),
        ('⊥', l(&[&[[12.0, 4.0], [12.0, 19.0]], &[[4.0, 19.0], [20.0, 19.0]]])),
        ('⋈', l(&[&[[4.0, 6.0], [4.0, 18.0], [20.0, 6.0], [20.0, 18.0], [4.0, 6.0]]])),
        ('⎍', l(&[&[[3.0, 18.0], [8.0, 18.0], [8.0, 6.0], [16.0, 6.0], [16.0, 18.0], [21.0, 18.0]]])),
        ('⎓', l(&[&[[3.0, 9.0], [21.0, 9.0]], &[[3.0, 15.0], [7.0, 15.0]], &[[10.0, 15.0], [14.0, 15.0]], &[[17.0, 15.0], [21.0, 15.0]]])),
        ('⤢', l(&[&[[14.0, 4.0], [20.0, 4.0], [20.0, 10.0]], &[[10.0, 20.0], [4.0, 20.0], [4.0, 14.0]], &[[20.0, 4.0], [4.0, 20.0]]])),
        ('⤨', l(&[&[[4.0, 19.0], [20.0, 5.0], [13.5, 5.0]], &[[20.0, 5.0], [20.0, 11.0]], &[[4.0, 5.0], [20.0, 19.0], [13.5, 19.0]], &[[20.0, 19.0], [20.0, 13.0]]])),
        ('✎', l(&[&[[4.5, 19.5], [5.5, 15.0], [16.0, 4.5], [19.5, 8.0], [9.0, 18.5], [4.5, 19.5]]])),
        ('⧉', l(&[&[[9.0, 9.0], [20.0, 9.0], [20.0, 20.0], [9.0, 20.0], [9.0, 9.0]], &[[5.5, 15.0], [4.0, 15.0], [4.0, 4.0], [15.0, 4.0], [15.0, 5.5]]])),
        ('⬡', l(&[&[[12.0, 3.0], [19.8, 7.5], [19.8, 16.5], [12.0, 21.0], [4.2, 16.5], [4.2, 7.5], [12.0, 3.0]]])),
        ('✥', l(&[&[[12.0, 3.0], [12.0, 21.0]], &[[3.0, 12.0], [21.0, 12.0]], &[[9.0, 6.0], [12.0, 3.0], [15.0, 6.0]], &[[9.0, 18.0], [12.0, 21.0], [15.0, 18.0]], &[[6.0, 9.0], [3.0, 12.0], [6.0, 15.0]], &[[18.0, 9.0], [21.0, 12.0], [18.0, 15.0]]])),
        ('⌇', l(&[&[[12.0, 3.0], [9.0, 6.0], [15.0, 10.5], [9.0, 15.0], [12.0, 21.0]]])),
        ('∿', Sign { lines: vec![wave(3.0, 21.0)], rings: vec![] }),
        ('〜', Sign { lines: vec![wave(3.0, 21.0)], rings: vec![] }),
        ('⏻', Sign { lines: vec![around(8.5, -50.0, 230.0), vec![[12.0, 3.0], [12.0, 12.0]]], rings: vec![] }),
        ('⌀', Sign { lines: vec![vec![[4.0, 20.0], [20.0, 4.0]]], rings: vec![([12.0, 12.0], 7.5)] }),
        ('ⓘ', Sign { lines: vec![vec![[12.0, 11.0], [12.0, 17.0]], vec![[12.0, 7.4], [12.0, 7.6]]], rings: vec![([12.0, 12.0], 10.0)] }),
        ('❂', Sign { lines: vec![vec![[12.0, 11.9], [12.0, 12.1]]], rings: vec![([12.0, 12.0], 9.0), ([12.0, 12.0], 5.0)] }),
        ('✺', Sign { lines: (0..8).map(|i| (i as f32 * 45.0).to_radians()).map(|a| vec![[12.0 + 3.0 * a.cos(), 12.0 + 3.0 * a.sin()], [12.0 + 9.5 * a.cos(), 12.0 + 9.5 * a.sin()]]).collect(), rings: vec![] }),
    ];
    // Zahlen im Kreis (Anschlusspläne)
    for n in 1..=20u32 {
        let (w, h, gap) = if n < 10 { (5.6, 10.4, 0.0) } else { (3.9, 9.0, 2.6) };
        let text = n.to_string();
        let all = text.len() as f32 * w + (text.len() - 1) as f32 * gap;
        let mut s = Sign { lines: vec![], rings: vec![([12.0, 12.0], 10.6)] };
        for (i, d) in text.bytes().enumerate() {
            let x = 12.0 - all / 2.0 + i as f32 * (w + gap);
            s.lines.push(digit(d - b'0').iter().map(|p| [x + p[0] * w, 12.0 + (p[1] / 2.0 - 0.5) * h]).collect());
        }
        v.push((char::from_u32(0x2460 + n - 1).unwrap_or('?'), s));
    }
    v
}
/// Ziffer als Strich in einem Feld 1 × 2
fn digit(d: u8) -> Vec<P> {
    match d {
        0 => vec![[0.5, 0.0], [0.15, 0.2], [0.0, 0.7], [0.0, 1.3], [0.15, 1.8], [0.5, 2.0], [0.85, 1.8], [1.0, 1.3], [1.0, 0.7], [0.85, 0.2], [0.5, 0.0]],
        1 => vec![[0.1, 0.45], [0.62, 0.0], [0.62, 2.0]],
        2 => vec![[0.0, 0.45], [0.15, 0.12], [0.5, 0.0], [0.85, 0.14], [0.97, 0.5], [0.85, 0.9], [0.0, 2.0], [1.0, 2.0]],
        3 => vec![[0.03, 0.2], [0.48, 0.0], [0.85, 0.14], [0.95, 0.5], [0.8, 0.82], [0.35, 0.95], [0.82, 1.08], [1.0, 1.45], [0.86, 1.83], [0.48, 2.0], [0.0, 1.82]],
        4 => vec![[0.75, 2.0], [0.75, 0.0], [0.0, 1.4], [1.05, 1.4]],
        5 => vec![[0.92, 0.0], [0.15, 0.0], [0.08, 0.9], [0.5, 0.77], [0.88, 0.95], [1.0, 1.36], [0.86, 1.82], [0.48, 2.0], [0.0, 1.85]],
        6 => six(),
        7 => vec![[0.0, 0.0], [1.0, 0.0], [0.35, 2.0]],
        8 => vec![[0.5, 0.93], [0.15, 0.78], [0.05, 0.45], [0.2, 0.1], [0.5, 0.0], [0.8, 0.1], [0.95, 0.45], [0.85, 0.78], [0.5, 0.93], [0.12, 1.12], [0.0, 1.48], [0.15, 1.86], [0.5, 2.0], [0.85, 1.86], [1.0, 1.48], [0.88, 1.12], [0.5, 0.93]],
        _ => six().iter().map(|p| [1.0 - p[0], 2.0 - p[1]]).collect(),
    }
}
fn six() -> Vec<P> {
    vec![[0.88, 0.13], [0.55, 0.0], [0.18, 0.25], [0.02, 0.85], [0.0, 1.35], [0.15, 1.84], [0.5, 2.0], [0.85, 1.84], [1.0, 1.4], [0.85, 0.98], [0.5, 0.82], [0.15, 1.0], [0.0, 1.35]]
}

/// Einheiten je Schriftgröße; das Feld 24 × 24 ist 0,92 groß und sitzt mittig zu den Großbuchstaben
const EM: f32 = 1000.0;
const FIELD: f32 = 0.92 * EM;
const MIDDLE: f32 = 0.357 * EM;
/// Platz links und rechts
const SIDE: f32 = 0.04 * EM;

/// Umrisse eines Zeichens: Rechteck je Strich, Kreis je Ecke, alle in derselben Drehrichtung (Überdeckung zählt als voll)
fn outlines(s: &Sign) -> Vec<Vec<[i16; 2]>> {
    let k = FIELD / 24.0;
    let to = |p: P| [p[0] * k + SIDE, MIDDLE - (p[1] - 12.0) * k];
    let half = PEN * k / 2.0;
    let round = |c: P, r: f32, n: usize| (0..n).map(|i| -(i as f32) * std::f32::consts::TAU / n as f32).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]).collect::<Vec<P>>();
    let mut out: Vec<Vec<P>> = vec![];
    for line in &s.lines {
        let q: Vec<P> = line.iter().map(|p| to(*p)).collect();
        out.extend(q.iter().map(|c| round(*c, half, 12)));
        for w in q.windows(2) {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let len = d[0].hypot(d[1]);
            if len > 0.5 {
                let n = [-d[1] / len * half, d[0] / len * half];
                out.push(vec![[w[0][0] + n[0], w[0][1] + n[1]], [w[1][0] + n[0], w[1][1] + n[1]], [w[1][0] - n[0], w[1][1] - n[1]], [w[0][0] - n[0], w[0][1] - n[1]]]);
            }
        }
    }
    for (c, r) in &s.rings {
        // dünner als die Striche darin
        let (c, r, t) = (to(*c), r * k, half * 0.75);
        out.push(round(c, r + t, 40));
        out.push(round(c, r - t, 40).into_iter().rev().collect());
    }
    out.iter().map(|c| c.iter().map(|p| [p[0].round() as i16, p[1].round() as i16]).collect()).collect()
}

/// Kleine TrueType-Schrift aus den Zeichen oben
fn build_symbols() -> Vec<u8> {
    let mut all = signs();
    all.sort_by_key(|(c, _)| *c as u32);
    let be = |v: &mut Vec<u8>, x: i32, n: usize| v.extend_from_slice(&x.to_be_bytes()[4 - n..]);
    let (mut glyf, mut loca, mut hmtx, mut groups) = (vec![], vec![], vec![], vec![]);
    let wide = (FIELD + 2.0 * SIDE) as i32;
    let (mut most_points, mut most_contours) = (0, 0);
    // Zeichen 0 (fehlend) ist leer
    be(&mut loca, 0, 4);
    be(&mut loca, 0, 4);
    be(&mut hmtx, wide, 2);
    be(&mut hmtx, 0, 2);
    for (i, (c, s)) in all.iter().enumerate() {
        let o = outlines(s);
        let pts: Vec<[i16; 2]> = o.iter().flatten().copied().collect();
        let (min, max) = pts.iter().fold(([i16::MAX; 2], [i16::MIN; 2]), |(a, b), p| ([a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])]));
        be(&mut glyf, o.len() as i32, 2);
        for v in [min[0], min[1], max[0], max[1]] {
            be(&mut glyf, v as i32, 2);
        }
        let mut n = 0;
        for c in &o {
            n += c.len() as i32;
            be(&mut glyf, n - 1, 2);
        }
        be(&mut glyf, 0, 2);
        // jeder Punkt liegt auf dem Umriss, Abstände als 16-Bit-Zahlen
        glyf.extend(std::iter::repeat_n(1u8, pts.len()));
        for axis in 0..2 {
            let mut last = 0;
            for p in &pts {
                be(&mut glyf, p[axis] as i32 - last, 2);
                last = p[axis] as i32;
            }
        }
        while glyf.len() % 4 != 0 {
            glyf.push(0);
        }
        be(&mut loca, glyf.len() as i32, 4);
        be(&mut hmtx, wide, 2);
        be(&mut hmtx, min[0] as i32, 2);
        for v in [*c as i32, *c as i32, i as i32 + 1] {
            be(&mut groups, v, 4);
        }
        (most_points, most_contours) = (most_points.max(pts.len()), most_contours.max(o.len()));
    }
    let count = all.len() as i32 + 1;
    let (up, down) = ((UP * EM) as i32, (DOWN * EM) as i32);
    let words = |list: &[i32]| {
        let mut v = vec![];
        list.iter().for_each(|x| be(&mut v, *x, 2));
        v
    };
    let mut cmap = words(&[0, 1, 3, 10, 0, 12, 12, 0]);
    for v in [16 + groups.len() as i32, 0, groups.len() as i32 / 12] {
        be(&mut cmap, v, 4);
    }
    cmap.extend(&groups);
    // Fassung, Prüfzahl, Kennung, Schalter, Einheiten, Zeiten, Rahmen, Stil, kleinste Größe, Richtung, lange `loca`
    let mut head = words(&[1, 0, 1, 0, 0, 0, 0x5f0f, 0x3cf5, 3, EM as i32]);
    head.extend([0; 16]);
    head.extend(words(&[0, -down, wide, up, 0, 8, 2, 1, 0]));
    let mut hhea = words(&[1, 0, up, -down, 0, wide, 0, 0, wide, 1, 0, 0]);
    hhea.extend(words(&[0, 0, 0, 0, 0, count]));
    let maxp = words(&[1, 0, count, most_points as i32, most_contours as i32, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    let tables: [(&[u8; 4], Vec<u8>); 7] = [(b"cmap", cmap), (b"glyf", glyf), (b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"loca", loca), (b"maxp", maxp)];
    let mut out = words(&[1, 0, 7, 64, 2, 48]);
    let mut at = out.len() + 16 * tables.len();
    for (tag, t) in &tables {
        out.extend(*tag);
        for v in [0, at as i32, t.len() as i32] {
            be(&mut out, v, 4);
        }
        at += t.len().next_multiple_of(4);
    }
    for (_, mut t) in tables {
        t.resize(t.len().next_multiple_of(4), 0);
        out.extend(t);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self};

    /// Every sign of every text in every language can be drawn, thin and bold, with nothing from the computer
    #[test]
    fn every_text_can_be_drawn_without_system_fonts() {
        use crate::theme::{font, mono, W};
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut missing = std::collections::BTreeMap::new();
        let _ = ctx.run_ui(Default::default(), |ui| {
            for (l, _) in crate::texts::LANGS {
                let tx = crate::texts::Texts::new(l);
                let mut all = std::collections::BTreeMap::new();
                for k in tx.en_keys() {
                    for q in crate::emotext::split(&tx.raw(k)) {
                        let crate::emotext::Piece::Text(t, _) = q else { continue };
                        for c in t.chars().filter(|c| !c.is_whitespace() && !matches!(*c, '\u{200b}' | '\u{fe0f}')) {
                            all.entry(c).or_insert(k.to_string());
                        }
                    }
                }
                for (c, k) in all {
                    for f in [font(10.0, W::Regular), font(10.0, W::Semi), font(10.0, W::Bold), mono(10.0)] {
                        if !ui.ctx().fonts_mut(|x| x.has_glyph(&f, c)) {
                            missing.entry(c).or_insert(format!("{l} {k} {f:?}"));
                        }
                    }
                }
            }
        });
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// The own signs can be read as a font, have a shape inside their field and one width
    #[test]
    fn own_signs_are_a_valid_font() {
        let b = build_symbols();
        let f = ttf_parser::Face::parse(&b, 0).unwrap();
        for (c, _) in signs() {
            let g = f.glyph_index(c).unwrap_or_else(|| panic!("{c}"));
            struct Count(usize);
            impl ttf_parser::OutlineBuilder for Count {
                fn move_to(&mut self, _: f32, _: f32) {
                    self.0 += 1;
                }
                fn line_to(&mut self, _: f32, _: f32) {}
                fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
                fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
                fn close(&mut self) {}
            }
            let mut n = Count(0);
            let r = f.outline_glyph(g, &mut n).unwrap_or_else(|| panic!("{c}"));
            assert!(n.0 >= 2, "{c}");
            assert!(r.x_min >= 0 && r.x_max <= 1000 && r.y_min > -200 && r.y_max < 900, "{c} {r:?}");
            assert_eq!(f.glyph_hor_advance(g), Some(1000), "{c}");
        }
    }

    /// Rows stay as high as with the old fonts, text is not wider than its field was made for
    #[test]
    fn rows_and_widths_stay_as_the_windows_expect() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            for f in [egui::FontId::proportional(10.0), egui::FontId::monospace(10.0)] {
                let h = ui.fonts_mut(|x| x.row_height(&f));
                assert!((h - 11.78).abs() < 0.1, "{h}");
            }
            // San Francisco: 209,6 Punkte
            let w = ui.painter().layout_no_wrap("Nebeneinander liegende Teile mit Stegen festhalten".into(), egui::FontId::proportional(10.0), egui::Color32::WHITE).size().x;
            assert!(w > 200.0 && w < 245.0, "{w}");
        });
    }
}
