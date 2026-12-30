//! TON ALS BILD UND ALS SCHALLPLATTE: Tondatei (WAV) einlesen, daraus Balken, eine Welle oder einen Kranz aus Balken machen –
//! oder eine Rille für eine Platte zum Ausprobieren. Eigener Leser für WAV (PCM 8 bis 32 Bit und Fließkomma); andere
//! Formate muss man vorher umwandeln.
use crate::contours::contour;
use crate::flatkit::{area_of, circle, closed, ribbon, round_rect, shifted, union, XY};
use crate::motifs::bounds;
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const STYLES: [&str; 5] = ["bars", "wave", "circle", "form", "record"];
/// Umrisse, durch die jede senkrechte Linie nur einmal geht: so wird jeder Balken ein Stück
pub const FORMS: [&str; 18] = ["heart", "cloud", "drop", "egg", "shield", "hexagon", "leaf", "house", "cat", "octagon", "arch", "gem", "bell", "ghost", "tulip", "dog", "fox", "fish"];
pub const MAKES: [&str; 3] = ["piece", "cutout", "engrave"];
/// so viele Werte kommen für die Bilder ins Projekt
pub const VALUES: usize = 600;
/// höchstens so viele Punkte bekommt eine Rille
pub const MAX_POINTS: usize = 100_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    pub rate: f64,
    /// Mono, −1 … 1
    pub data: Vec<f32>,
}
impl Sound {
    pub fn seconds(&self) -> f64 {
        self.data.len() as f64 / self.rate.max(1.0)
    }
}

/// WAV-Datei lesen, mehrere Kanäle werden gemischt. None = keine oder eine unbekannte WAV-Datei
pub fn parse_wav(b: &[u8]) -> Option<Sound> {
    let u16_at = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?));
    let u32_at = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut at = 12;
    let mut fmt: Option<(u16, usize, f64, usize)> = None;
    while let (Some(id), Some(len)) = (b.get(at..at + 4), u32_at(at + 4)) {
        let from = at + 8;
        // manche Programme schreiben die Länge erst am Ende, dann steht hier 0 oder zu viel
        let to = if id == b"data" && len == 0 { b.len() } else { from.saturating_add(len as usize).min(b.len()) };
        if id == b"fmt " {
            let mut kind = u16_at(from)?;
            if kind == 0xFFFE {
                kind = u16_at(from + 24)?;
            }
            fmt = Some((kind, u16_at(from + 2)? as usize, u32_at(from + 4)? as f64, u16_at(from + 14)? as usize));
        } else if id == b"data" {
            let (kind, ch, rate, bits) = fmt?;
            if !(1..=16).contains(&ch) || !(1000.0..=800_000.0).contains(&rate) {
                return None;
            }
            let one: fn(&[u8]) -> f32 = match (kind, bits) {
                (1, 8) => |s| (s[0] as f32 - 128.0) / 128.0,
                (1, 16) => |s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
                (1, 24) => |s| (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0,
                (1, 32) => |s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
                (3, 32) => |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                (3, 64) => |s| f64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]) as f32,
                _ => return None,
            };
            let w = bits / 8;
            let data: Vec<f32> = b[from..to].chunks_exact(w * ch).map(|f| f.chunks_exact(w).map(one).filter(|v| v.is_finite()).sum::<f32>() / ch as f32).collect();
            return (!data.is_empty()).then_some(Sound { rate, data });
        }
        // Blöcke liegen auf geraden Adressen
        at = from.checked_add(len as usize)?.checked_add(len as usize % 2)?;
    }
    None
}

/// Lautstärke in `n` gleich langen Abschnitten, der lauteste = 1
pub fn loudness(s: &Sound, n: usize) -> Vec<f64> {
    let len = s.data.len();
    let n = n.min(len).max(1);
    let v: Vec<f64> = (0..n)
        .map(|i| {
            let p = &s.data[i * len / n..((i + 1) * len / n).max(i * len / n + 1).min(len)];
            (p.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / p.len().max(1) as f64).sqrt()
        })
        .collect();
    level(v)
}
fn level(v: Vec<f64>) -> Vec<f64> {
    let top = v.iter().copied().fold(0.0, f64::max);
    if top > 1e-6 { v.iter().map(|x| x / top).collect() } else { vec![0.0; v.len()] }
}
/// auf `n` Werte zusammenfassen (Mittel) oder strecken
pub fn squeeze(v: &[f64], n: usize) -> Vec<f64> {
    if v.is_empty() || n == 0 {
        return vec![];
    }
    let k = v.len() as f64 / n as f64;
    level(
        (0..n)
            .map(|i| {
                let (a, b) = ((i as f64 * k) as usize, (((i + 1) as f64 * k) as usize).min(v.len()));
                if b > a + 1 { v[a..b].iter().sum::<f64>() / (b - a) as f64 } else { v[a.min(v.len() - 1)] }
            })
            .collect(),
    )
}
/// Beispiel, solange keine Datei gewählt ist
pub fn sample() -> Vec<f64> {
    level((0..VALUES).map(|i| i as f64 / VALUES as f64).map(|x| (0.25 + 0.75 * (PI * x).sin()) * (0.35 + 0.65 * ((x * 41.0).sin() * (x * 17.0).cos()).abs())).collect())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub style: String,
    pub make: String,
    pub w: f64,
    pub h: f64,
    /// Zahl der Balken und ihre Breite in % des Abstands
    pub n: usize,
    pub fill: f64,
    /// Steg, der alles zusammenhält
    pub spine: f64,
    /// Rand der Platte
    pub margin: f64,
    pub radius: f64,
    /// Umriss bei „form“; `h` ist dann sein größeres Maß
    pub form: String,
}
#[derive(Clone, Debug, Default)]
pub struct Art {
    /// Umriss des Teils: Platte oder das Stück selbst
    pub body: Multi,
    /// Balken oder Welle für Ausschnitt oder Gravur
    pub marks: Vec<Vec<XY>>,
    /// schmalste Stelle: Balken, Lücke dazwischen
    pub bar: f64,
    pub gap: f64,
}

/// Balken um eine Mittellinie, Enden rund
fn bars(v: &[f64], o: &Opts) -> (Vec<Vec<XY>>, f64, f64) {
    let p = o.w / v.len() as f64;
    let b = p * o.fill / 100.0;
    let low = (o.spine / 2.0).max(b / 2.0);
    (v.iter().enumerate().map(|(i, x)| ((i as f64 + 0.5) * p, (x * o.h / 2.0).max(low))).map(|(x, h)| round_rect(x - b / 2.0, -h, x + b / 2.0, h, b / 2.0)).collect(), b, p - b)
}
/// Kranz: Balken von einem Kreis nach außen
fn rays(v: &[f64], o: &Opts) -> (Vec<Vec<XY>>, f64, f64, f64) {
    let r1 = o.w.min(o.h) / 2.0;
    let r0 = r1 * 0.45;
    let p = 2.0 * r0 * (PI / v.len() as f64).sin();
    let b = p * o.fill / 100.0;
    let out = v
        .iter()
        .enumerate()
        .map(|(i, x)| {
            // oben anfangen, im Uhrzeigersinn
            let (s, c) = (PI / 2.0 - 2.0 * PI * i as f64 / v.len() as f64).sin_cos();
            let len = (x * (r1 - r0)).max(b).max(o.spine * 0.5 + b / 2.0);
            round_rect(0.0, -b / 2.0, len, b / 2.0, b / 2.0).iter().map(|q| [(r0 + q[0]) * c - q[1] * s, (r0 + q[0]) * s + q[1] * c]).collect()
        })
        .collect();
    (out, b, p - b, r0)
}
/// tiefster und höchster Punkt des Umrisses an der Stelle x
fn chord(ring: &[XY], x: f64) -> Option<[f64; 2]> {
    let cuts = ring.iter().zip(ring.iter().cycle().skip(1)).filter(|(a, b)| (a[0] > x) != (b[0] > x)).map(|(a, b)| a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]));
    cuts.fold(None, |r: Option<[f64; 2]>, y| Some(r.map_or([y, y], |r| [r[0].min(y), r[1].max(y)])))
}
/// Balken, die zusammen eine Form ergeben: laute Stellen reichen bis an ihren Rand, leise knapp halb so weit. Dazu die Mitten
fn filled(v: &[f64], ring: &[XY], o: &Opts) -> (Vec<Vec<XY>>, f64, f64, Vec<XY>) {
    let b = bounds(ring);
    let p = (b[2] - b[0]) / v.len() as f64;
    let w = p * o.fill / 100.0;
    let (list, mids) = v
        .iter()
        .enumerate()
        .filter_map(|(i, x)| {
            let at = b[0] + (i as f64 + 0.5) * p;
            let [lo, hi] = chord(ring, at)?;
            let (m, h) = ((lo + hi) / 2.0, ((hi - lo) / 2.0 * (0.45 + 0.55 * x)).max(o.spine / 2.0).max(w / 2.0));
            Some((round_rect(at - w / 2.0, m - h, at + w / 2.0, m + h, w / 2.0), [at, m]))
        })
        .unzip();
    (list, w, p - w, mids)
}
/// Welle, oben und unten gleich
fn wave(v: &[f64], o: &Opts) -> Vec<XY> {
    let low = o.spine.max(0.6) / 2.0;
    let h: Vec<f64> = v.iter().map(|x| (x * o.h / 2.0).max(low)).collect();
    let n = h.len();
    let fine = 6;
    let mut up = vec![];
    for i in 0..n.saturating_sub(1) {
        for k in 0..fine {
            // weich von Wert zu Wert, ohne über sie hinauszuschießen
            let t = k as f64 / fine as f64;
            up.push([(i as f64 + t) * o.w / (n - 1) as f64, h[i] + (h[i + 1] - h[i]) * (1.0 - (PI * t).cos()) / 2.0]);
        }
    }
    up.push([o.w, h[n - 1]]);
    let mut out: Vec<XY> = up.iter().map(|q| [q[0], -q[1]]).collect();
    out.extend(up.iter().rev());
    out
}

/// Bild aus der Lautstärke (`v` = Werte 0 … 1)
pub fn art(v: &[f64], o: &Opts) -> Result<Art, String> {
    let v = squeeze(v, o.n.clamp(3, VALUES));
    if v.is_empty() {
        return Ok(Art::default());
    }
    if o.style == "form" {
        let ring = contour(&o.form, o.h.max(10.0)).ok_or("form")?;
        let (marks, bar, gap, mids) = filled(&v, &ring, o);
        if o.make == "piece" {
            let list: Vec<Multi> = marks.into_iter().map(area_of).collect();
            return Ok(Art { body: union(ribbon(&mids, o.spine), &list)?, marks: vec![], bar: bar.min(o.spine), gap });
        }
        return Ok(Art { body: shifted(&area_of(ring), o.margin)?, marks, bar, gap });
    }
    let round = o.style == "circle";
    let (marks, bar, gap, r0) = match o.style.as_str() {
        "circle" => rays(&v, o),
        "wave" => (vec![wave(&v, o)], o.spine, f64::MAX, 0.0),
        _ => {
            let (m, b, g) = bars(&v, o);
            (m, b, g, 0.0)
        }
    };
    if o.make == "piece" {
        let list: Vec<Multi> = marks.iter().map(|m| area_of(m.clone())).collect();
        let body = if round {
            // Ring, an dem die Balken sitzen
            let s = o.spine.max(1.0);
            union(vec![vec![closed(circle([0.0, 0.0], r0 + s / 2.0)), closed(circle([0.0, 0.0], r0 - s / 2.0))]], &list)?
        } else if o.style == "wave" {
            list[0].clone()
        } else {
            let p = o.w / v.len() as f64;
            union(crate::flatkit::rect(p / 2.0, -o.spine / 2.0, o.w - p / 2.0, o.spine / 2.0), &list)?
        };
        return Ok(Art { body, marks: vec![], bar: bar.min(o.spine), gap });
    }
    let m = o.margin;
    let body = if round { area_of(circle([0.0, 0.0], o.w.min(o.h) / 2.0 + m)) } else { area_of(round_rect(-m, -o.h / 2.0 - m, o.w + m, o.h / 2.0 + m, o.radius)) };
    Ok(Art { body, marks, bar, gap })
}

// ------------------------------------------------------------------ Schallplatte

#[derive(Clone, Debug, PartialEq)]
pub struct Disc {
    pub size: f64,
    pub hole: f64,
    pub rpm: f64,
    /// Abstand der Rillen, Ausschlag zur Seite
    pub pitch: f64,
    pub amp: f64,
    /// Rand außen, kleinster Radius der Rille
    pub edge: f64,
    pub inner: f64,
    /// ab hier und so lange (Sekunden)
    pub from: f64,
    pub len: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Groove {
    pub pts: Vec<XY>,
    pub seconds: f64,
    /// Werte je Sekunde: höhere Töne als die Hälfte gehen verloren
    pub rate: f64,
}

/// Rille von außen nach innen. Die Platte dreht im Uhrzeigersinn, die Nadel läuft auf ihr also dagegen
pub fn groove(s: &Sound, d: &Disc) -> Groove {
    let (r0, turn) = (d.size / 2.0 - d.edge, d.rpm / 60.0);
    let room = ((r0 - d.inner) / d.pitch).max(0.0) / turn;
    let secs = d.len.min(room).min(s.seconds() - d.from);
    if secs <= 0.05 {
        return Groove::default();
    }
    // innen läuft die Rille am langsamsten: enger als 0,05 mm brennt kein Laser getrennte Punkte
    let slow = 2.0 * PI * (r0 - secs * turn * d.pitch) * turn;
    let rate = (MAX_POINTS as f64 / secs).min(slow / 0.05).min(s.rate).max(200.0);
    let n = ((secs * rate) as usize).min(MAX_POINTS);
    let k = s.rate / rate;
    let from = d.from * s.rate;
    // zusammenfassen statt Werte auslassen, sonst pfeift es
    let mut x: Vec<f64> = (0..n)
        .map(|i| {
            let a = (from + i as f64 * k) as usize;
            let b = ((from + (i + 1) as f64 * k) as usize).clamp(a + 1, s.data.len().max(a + 1));
            s.data.get(a..b.min(s.data.len())).map_or(0.0, |p| p.iter().map(|v| *v as f64).sum::<f64>() / p.len().max(1) as f64)
        })
        .collect();
    // Schneidkennlinie: der Verstärker hebt die Tiefen und senkt die Höhen (75 und 318 Mikrosekunden), hier das Gegenteil;
    // dazu ein Hochpass bei 60 Hz, damit die Rille nicht wandert
    let (a, b) = (2.0 * rate * 75e-6, 2.0 * rate * 318e-6);
    let hp = 1.0 / (1.0 + 2.0 * PI * 60.0 / rate);
    let (mut px, mut py, mut hx, mut hy) = (0.0, 0.0, 0.0, 0.0);
    for v in &mut x {
        hy = hp * (hy + *v - hx);
        hx = *v;
        let y = ((1.0 + a) * hy + (1.0 - a) * px - (1.0 - b) * py) / (1.0 + b);
        (px, py) = (hy, y);
        *v = y;
    }
    let top = x.iter().fold(0.0f64, |m, v| m.max(v.abs())).max(1e-6);
    let pts = x
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let t = i as f64 / rate * turn;
            let r = r0 - t * d.pitch + v / top * d.amp;
            let a = 2.0 * PI * t;
            [r * a.cos(), r * a.sin()]
        })
        .collect();
    Groove { pts, seconds: secs, rate }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, wood};

    fn wav(kind: u16, bits: u16, ch: u16, rate: u32, data: &[u8]) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0".to_vec();
        for v in [kind, ch] {
            b.extend(v.to_le_bytes());
        }
        b.extend(rate.to_le_bytes());
        b.extend((rate * (ch * bits / 8) as u32).to_le_bytes());
        b.extend((ch * bits / 8).to_le_bytes());
        b.extend(bits.to_le_bytes());
        // ein fremder Block mit ungerader Länge davor
        b.extend(b"LIST\x03\0\0\0abc\0data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    }

    #[test]
    fn wav_files_of_every_kind() {
        let s = parse_wav(&wav(1, 16, 1, 8000, &[0, 0, 0, 64, 0, 192])).unwrap();
        assert_eq!((s.rate, s.data), (8000.0, vec![0.0, 0.5, -0.5]));
        assert_eq!(parse_wav(&wav(1, 8, 1, 8000, &[128, 192, 64])).unwrap().data, [0.0, 0.5, -0.5]);
        assert_eq!(parse_wav(&wav(1, 24, 1, 8000, &[0, 0, 64, 0, 0, 192])).unwrap().data, [0.5, -0.5]);
        assert_eq!(parse_wav(&wav(3, 32, 1, 8000, &0.25f32.to_le_bytes())).unwrap().data, [0.25]);
        // zwei Kanäle: 0,5 und 0 → 0,25
        assert_eq!(parse_wav(&wav(1, 16, 2, 8000, &[0, 64, 0, 0])).unwrap().data, [0.25]);
        // kaputt, fremd oder abgeschnitten: nichts, kein Absturz
        for b in [b"RIFF".to_vec(), b"ID3 hello".to_vec(), wav(85, 16, 1, 8000, &[0; 4]), wav(1, 16, 0, 8000, &[0; 4]), wav(1, 16, 1, 8000, &[])] {
            assert!(parse_wav(&b).is_none());
        }
        let w = wav(1, 16, 1, 8000, &[0, 64, 0, 64]);
        for k in 0..w.len() {
            let _ = parse_wav(&w[..k]);
        }
    }

    #[test]
    fn loud_and_quiet_parts() {
        let s = Sound { rate: 1000.0, data: (0..1000).map(|i| if i < 500 { 0.2 } else { 0.8 }).collect() };
        let l = loudness(&s, 4);
        assert!(l.iter().zip([0.25, 0.25, 1.0, 1.0]).all(|(a, b)| (a - b).abs() < 1e-6), "{l:?}");
        assert_eq!(squeeze(&[0.5, 0.5, 1.0, 1.0], 2), [0.5, 1.0]);
        assert_eq!(squeeze(&[0.5, 1.0], 4), [0.5, 0.5, 1.0, 1.0]);
        assert_eq!(loudness(&Sound { rate: 10.0, data: vec![0.0; 5] }, 3), [0.0; 3]);
    }

    fn opts(style: &str, make: &str) -> Opts {
        Opts { style: style.into(), make: make.into(), w: 200.0, h: 60.0, n: 40, fill: 60.0, spine: 4.0, margin: 10.0, radius: 5.0, form: "heart".into() }
    }

    /// Form aus Balken: ein Stück, so groß wie eingestellt, und bei gleicher Lautstärke überall so breit wie der Umriss
    #[test]
    fn bars_fill_a_shape() {
        for form in FORMS {
            let ring = contour(form, 160.0).unwrap();
            let b = bounds(&ring);
            for i in 0..200 {
                let x = b[0] + (b[2] - b[0]) * (i as f64 + 0.5) / 200.0;
                let n = ring.iter().zip(ring.iter().cycle().skip(1)).filter(|(a, b)| (a[0] > x) != (b[0] > x)).count();
                assert_eq!(n, 2, "{form} at {x}");
            }
            let o = Opts { form: form.into(), h: 160.0, ..opts("form", "piece") };
            let a = art(&sample(), &o).unwrap();
            let s = span(&a.body);
            assert_eq!((a.body.len(), a.marks.len()), (1, 0), "{form}");
            assert!((s[2] - s[0]).max(s[3] - s[1]) < 164.1 && (s[2] - s[0]).max(s[3] - s[1]) > 110.0, "{form} {s:?}");
            // alles gleich laut: die Balken füllen 60 % der Form
            let full = art(&[1.0; 40], &o).unwrap();
            let share = wood(&full.body) / wood(&area_of(ring.clone()));
            assert!((0.58..0.68).contains(&share), "{form} {share}");
            // aus einer Platte: rundum 10 mm Rand
            let p = art(&sample(), &Opts { make: "cutout".into(), ..o }).unwrap();
            let q = span(&p.body);
            assert!(p.marks.len() == 40 && p.body.len() == 1 && (q[2] - q[0] - (b[2] - b[0]) - 20.0).abs() < 0.2, "{form} {q:?}");
        }
    }

    #[test]
    fn every_picture_is_one_piece_of_the_right_size() {
        for style in &STYLES[..3] {
            let a = art(&sample(), &opts(style, "piece")).unwrap();
            assert_eq!((a.body.len(), a.marks.len()), (1, 0), "{style}");
            let b = span(&a.body);
            if *style == "circle" {
                // der lauteste Balken reicht bis zum Rand
                let r = a.body[0][0].iter().map(|q| q[0].hypot(q[1])).fold(0.0, f64::max);
                assert!((r - 30.0).abs() < 0.02, "{r}");
            } else {
                assert!(b[2] - b[0] <= 200.0 + 1e-6 && b[2] - b[0] > 160.0 && b[3] - b[1] <= 60.0 + 1e-6 && b[3] - b[1] > 50.0, "{style} {b:?}");
            }
            let a = art(&sample(), &opts(style, "cutout")).unwrap();
            assert_eq!(a.marks.len(), if *style == "wave" { 1 } else { 40 });
            let b = span(&a.body);
            assert!((b[3] - b[1] - 80.0).abs() < 1e-6);
        }
        // Balken 5 mm Abstand: 3 breit, 2 dazwischen
        let a = art(&sample(), &opts("bars", "engrave")).unwrap();
        assert!((a.bar - 3.0).abs() < 1e-9 && (a.gap - 2.0).abs() < 1e-9);
        // alles gleich laut: Fläche der Balken von Hand
        let a = art(&[1.0; 40], &opts("bars", "piece")).unwrap();
        let one = 3.0 * 57.0 + PI * 2.25;
        assert!((wood(&a.body) - (40.0 * one + 39.0 * 2.0 * 4.0)).abs() < 4.0, "{}", wood(&a.body));
    }

    #[test]
    fn the_groove_winds_inwards_and_carries_the_tone() {
        // 300 Hz, 4 Sekunden
        let s = Sound { rate: 8000.0, data: (0..32000).map(|i| (i as f32 / 8000.0 * 300.0 * std::f32::consts::TAU).sin()).collect() };
        let d = Disc { size: 178.0, hole: 7.2, rpm: 45.0, pitch: 0.4, amp: 0.1, edge: 6.0, inner: 45.0, from: 1.0, len: 2.0 };
        let g = groove(&s, &d);
        assert!((g.seconds - 2.0).abs() < 1e-9 && g.pts.len() <= MAX_POINTS);
        let r: Vec<f64> = g.pts.iter().map(|q| q[0].hypot(q[1])).collect();
        // 1,5 Umdrehungen: von 83 auf 82,4
        assert!((r[0] - 83.0).abs() < 0.11 && (r[r.len() - 1] - 82.4).abs() < 0.11);
        // gegen den Uhrzeiger
        assert!(g.pts[5][1] > 0.0);
        // Ausschlag höchstens 0,1; so viele Schwingungen wie Töne: 600 in 2 Sekunden
        let x: Vec<f64> = r.iter().enumerate().map(|(i, r)| r - (83.0 - i as f64 / g.rate * 0.75 * 0.4)).collect();
        assert!(x.iter().all(|v| v.abs() < 0.1 + 1e-9) && x.iter().any(|v| v.abs() > 0.09));
        let up = x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((598..=602).contains(&up), "{up}");
        // zu lang für die Platte: hört am inneren Rand auf (38 / 0,4 = 95 Umdrehungen = 126,7 s)
        let long = Sound { rate: 1000.0, data: vec![0.1; 400_000] };
        let g = groove(&long, &Disc { from: 0.0, len: 999.0, ..d.clone() });
        assert!((g.seconds - 126.67).abs() < 0.01 && g.pts.len() <= MAX_POINTS);
        assert!(groove(&s, &Disc { from: 9.0, ..d }).pts.is_empty());
    }
}
