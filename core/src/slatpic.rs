//! EIGENES MOTIV FÜR DIE LAMELLEN-WAND – ein kleines Tiefen-Bild (0 = ganz hinten … 63 = ganz vorne), aus einem Foto
//! (hell = vorne) oder aus geschlossenen Formen einer Zeichnung (innen = vorne). Es steht als Text in den Einstellungen
//! (`slatPic`) und liegt so im Projekt; die Datei selbst wird danach nicht mehr gebraucht.
//!
//! Zum Rechnen wird es weich gemacht (`Map`): Sprünge würden zu dünnen Zacken in den Lamellen.

type XY = [f64; 2];

/// so viele Bildpunkte höchstens, und so viele je Seite
const MAX: usize = 10_000;
const SIDE: f64 = 160.0;
const TOP: f64 = 63.0;
const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Tiefen-Bild, Zeile 0 = oben
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tones {
    pub w: usize,
    pub h: usize,
    px: Vec<u8>,
}

/// Größe des kleinen Bildes zu Seiten `w` × `h`
fn small(w: f64, h: f64, max: f64) -> (usize, usize) {
    let k = (MAX as f64 / (w * h)).sqrt().min(SIDE / w.max(h)).min(max);
    (((w * k) as usize).max(1), ((h * k) as usize).max(1))
}

impl Tones {
    pub fn is_empty(&self) -> bool {
        self.px.is_empty()
    }

    /// Bild (RGBA, 8 Bit): hell = vorne, Helligkeit gestreckt (dunkelstes Hundertstel = hinten, hellstes = vorne). Hat das
    /// Bild einen durchsichtigen Hintergrund, liegt der hinten und das Motiv auch an dunklen Stellen davor
    pub fn from_rgba(w: usize, h: usize, rgba: &[u8]) -> Option<Tones> {
        if w == 0 || h == 0 || rgba.len() < w.checked_mul(h)?.checked_mul(4)? {
            return None;
        }
        let (nw, nh) = small(w as f64, h as f64, 1.0);
        // Helligkeit mal Deckkraft, Deckkraft, Anzahl
        let mut sum = vec![[0.0f64; 3]; nw * nh];
        for y in 0..h {
            let row = y * nh / h * nw;
            for x in 0..w {
                let p = &rgba[(y * w + x) * 4..][..4];
                let a = p[3] as f64 / 255.0;
                let t = &mut sum[row + x * nw / w];
                t[0] += (0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64) * a;
                t[1] += a;
                t[2] += 1.0;
            }
        }
        let cover: Vec<f64> = sum.iter().map(|t| t[1] / f64::max(t[2], 1.0)).collect();
        let light: Vec<f64> = sum.iter().map(|t| if t[1] > 1e-9 { t[0] / t[1] } else { 0.0 }).collect();
        let mut seen: Vec<f64> = light.iter().zip(&cover).filter(|(_, c)| **c > 0.5).map(|(l, _)| *l).collect();
        if seen.is_empty() {
            return None;
        }
        seen.sort_by(f64::total_cmp);
        let at = |q: f64| seen[((seen.len() - 1) as f64 * q).round() as usize];
        let (mut lo, mut hi) = (at(0.01), at(0.99));
        // ein Strich in einem fast leeren Bild kann weniger als ein Hundertstel sein
        if hi - lo < 24.0 {
            (lo, hi) = (seen[0], seen[seen.len() - 1]);
        }
        let flat = hi - lo < 8.0;
        let clear = cover.iter().filter(|c| **c < 0.5).count() * 50 > cover.len();
        if flat && !clear {
            return None;
        }
        let px = light.iter().zip(&cover).map(|(l, c)| {
            let t = if flat { 1.0 } else { ((l - lo) / (hi - lo)).clamp(0.0, 1.0) };
            ((if clear { c * (0.35 + 0.65 * t) } else { t }) * TOP).round() as u8
        });
        Some(Tones { w: nw, h: nh, px: px.collect() })
    }

    /// geschlossene Formen (y nach oben): innen vorne, Löcher und Umgebung hinten (gerade/ungerade über alle Ringe)
    pub fn from_rings(rings: &[Vec<XY>]) -> Option<Tones> {
        let good: Vec<&Vec<XY>> = rings.iter().filter(|r| r.len() >= 3 && r.iter().flatten().all(|v| v.is_finite())).collect();
        let b = good.iter().flat_map(|r| r.iter()).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        if good.is_empty() || w <= 1e-9 || h <= 1e-9 || w.max(h) > 1e4 * w.min(h) {
            return None;
        }
        // ringsum ein leerer Bildpunkt: außen geht es mit dem Rand des Bildes weiter, also hinten
        let (iw, ih) = small(w, h, f64::MAX);
        let (nw, nh) = (iw + 2, ih + 2);
        const SUB: usize = 4;
        let mut cover = vec![0.0; nw * nh];
        for s in 0..ih * SUB {
            let y = b[3] - (s as f64 + 0.5) / SUB as f64 * h / ih as f64;
            let mut cut: Vec<f64> = Vec::new();
            for r in &good {
                for i in 0..r.len() {
                    let (p, q) = (r[i], r[(i + 1) % r.len()]);
                    if (p[1] > y) != (q[1] > y) {
                        cut.push((p[0] + (q[0] - p[0]) * (y - p[1]) / (q[1] - p[1]) - b[0]) / w * iw as f64);
                    }
                }
            }
            cut.sort_by(f64::total_cmp);
            for c in cut.chunks_exact(2) {
                for x in (c[0].max(0.0) as usize)..(c[1].ceil() as usize).min(iw) {
                    cover[(s / SUB + 1) * nw + x + 1] += (c[1].min(x as f64 + 1.0) - c[0].max(x as f64)).max(0.0) / SUB as f64;
                }
            }
        }
        if cover.iter().all(|c| *c < 0.02) {
            return None;
        }
        Some(Tones { w: nw, h: nh, px: cover.iter().map(|c: &f64| (c.min(1.0) * TOP).round() as u8).collect() })
    }

    /// Text für die Einstellungen: „Breite x Höhe : Punkte“
    pub fn text(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        format!("{}x{}:{}", self.w, self.h, self.px.iter().map(|p| ABC[(*p & 63) as usize] as char).collect::<String>())
    }
    /// zurück aus dem Text; alles, was nicht genau passt, ergibt kein Bild
    pub fn parse(s: &str) -> Option<Tones> {
        let (size, data) = s.split_once(':')?;
        let (w, h) = size.split_once('x')?;
        let (w, h): (usize, usize) = (w.parse().ok()?, h.parse().ok()?);
        // etwas mehr als MAX: der leere Rand um Formen kommt dazu
        w.checked_mul(h).filter(|n| *n > 0 && *n <= 2 * MAX && *n == data.len())?;
        let px: Option<Vec<u8>> = data.bytes().map(|c| ABC.iter().position(|a| *a == c).map(|i| i as u8)).collect();
        Some(Tones { w, h, px: px? })
    }
}

/// weich gemachtes Bild, auf eine Wand gelegt
pub struct Map {
    w: usize,
    h: usize,
    v: Vec<f64>,
    /// mm je Bildpunkt, Mitte der Wand
    k: f64,
    mid: XY,
}

impl Map {
    /// `size` = 1: das ganze Bild passt gerade auf die Wand (`wall`, mm); `soft` = so breit werden die Übergänge (mm)
    pub fn new(p: &Tones, wall: XY, size: f64, soft: f64) -> Option<Map> {
        if p.is_empty() {
            return None;
        }
        let k = (wall[0] / p.w as f64).min(wall[1] / p.h as f64) * size.clamp(0.05, 10.0);
        let s = (soft / 2.0 / k).min(p.w.max(p.h) as f64 / 4.0);
        // ringsum Platz für den weichen Rand: sonst endete er am Bildrand, und die ganze Umgebung stünde auf halber Höhe
        let r = (3.0 * s).ceil() as usize;
        let (w, h) = (p.w + 2 * r, p.h + 2 * r);
        let old = |i: usize, n: usize| i.saturating_sub(r).min(n - 1);
        let v = (0..w * h).map(|i| p.px[old(i / w, p.h) * p.w + old(i % w, p.w)] as f64 / TOP).collect();
        let mut m = Map { w, h, v, k, mid: [wall[0] / 2.0, wall[1] / 2.0] };
        m.blur(s);
        Some(m)
    }

    /// Glockenkurve über `s` Bildpunkte, erst waagrecht, dann senkrecht; am Rand geht es mit dem Randwert weiter
    fn blur(&mut self, s: f64) {
        if s < 0.2 {
            return;
        }
        let r = (3.0 * s).ceil() as i64;
        let bell: Vec<f64> = (-r..=r).map(|i| (-0.5 * (i as f64 / s).powi(2)).exp()).collect();
        let all: f64 = bell.iter().sum();
        for (n, len, step, line) in [(self.h, self.w, 1, self.w), (self.w, self.h, self.w, 1)] {
            for i in 0..n {
                let old: Vec<f64> = (0..len).map(|j| self.v[i * line + j * step]).collect();
                for j in 0..len {
                    let sum: f64 = bell.iter().enumerate().map(|(b, f)| f * old[(j as i64 + b as i64 - r).clamp(0, len as i64 - 1) as usize]).sum();
                    self.v[i * line + j * step] = sum / all;
                }
            }
        }
    }

    /// Tiefe 0 … 1 an der Stelle (x, y) der Wand; glatt und ohne Überschwingen (quadratischer B-Spline)
    pub fn at(&self, x: f64, y: f64) -> f64 {
        let near = |c: f64, n: usize| -> [(usize, f64); 3] {
            let i = c.round();
            let t = c - i;
            let g = |d: i64| (i as i64 + d).clamp(0, n as i64 - 1) as usize;
            [(g(-1), 0.5 * (0.5 - t).powi(2)), (g(0), 0.75 - t * t), (g(1), 0.5 * (0.5 + t).powi(2))]
        };
        let us = near((x - self.mid[0]) / self.k + self.w as f64 / 2.0 - 0.5, self.w);
        let vs = near((self.mid[1] - y) / self.k + self.h as f64 / 2.0 - 0.5, self.h);
        vs.iter().map(|(j, b)| b * us.iter().map(|(i, a)| a * self.v[j * self.w + i]).sum::<f64>()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(q: &[(f64, f64)]) -> Vec<XY> {
        q.iter().map(|p| [p.0, p.1]).collect()
    }

    #[test]
    fn shapes_stand_in_front_the_right_way_up() {
        // an L: tall on the left, foot at the bottom right, with a hole at the lower left
        let l = ring(&[(0.0, 0.0), (60.0, 0.0), (60.0, 20.0), (20.0, 20.0), (20.0, 80.0), (0.0, 80.0)]);
        let hole = ring(&[(5.0, 5.0), (15.0, 5.0), (15.0, 15.0), (5.0, 15.0)]);
        let t = Tones::from_rings(&[l, hole]).unwrap();
        // the wall fits the picture: 60 × 80 mm without the empty border
        let k = 80.0 / (t.h - 2) as f64;
        let m = Map::new(&t, [t.w as f64 * k, t.h as f64 * k], 1.0, 0.0).unwrap();
        let at = |x: f64, y: f64| m.at(x + k, y + k);
        for (x, y, want) in [(10.0, 70.0, 1.0), (50.0, 10.0, 1.0), (50.0, 60.0, 0.0), (10.0, 10.0, 0.0), (10.0, 30.0, 1.0)] {
            assert!((at(x, y) - want).abs() < 0.02, "{x} {y}: {}", at(x, y));
        }
        // outside everything stays at the back
        assert!(at(-40.0, 40.0) < 0.02 && at(200.0, 200.0) < 0.02);
    }

    #[test]
    fn photos_bright_in_front_and_clear_background_at_the_back() {
        let png = |f: &dyn Fn(usize) -> [u8; 4]| (0..40 * 20).flat_map(|i| f(i % 40)).collect::<Vec<u8>>();
        // dark on the left, bright on the right, only between 60 and 180: stretched to the full depth
        let t = Tones::from_rgba(40, 20, &png(&|x| [60 + (x * 120 / 39) as u8, 60 + (x * 120 / 39) as u8, 60 + (x * 120 / 39) as u8, 255])).unwrap();
        assert_eq!((t.w, t.h, t.px[0], t.px[39]), (40, 20, 0, 63));
        // a black figure without background: in front
        let t = Tones::from_rgba(40, 20, &png(&|x| [0, 0, 0, if (10..30).contains(&x) { 255 } else { 0 }])).unwrap();
        assert_eq!((t.px[0], t.px[20], t.px[39]), (0, 63, 0));
        // nothing to see
        assert!(Tones::from_rgba(40, 20, &png(&|_| [90, 90, 90, 255])).is_none());
        assert!(Tones::from_rgba(40, 20, &png(&|_| [0, 0, 0, 0])).is_none());
        assert!(Tones::from_rgba(40, 20, &[0; 10]).is_none() && Tones::from_rgba(0, 0, &[]).is_none());
        // large pictures get small
        let t = Tones::from_rgba(1000, 500, &(0..500_000).flat_map(|i| [(i % 1000 / 4) as u8, 0, 0, 255]).collect::<Vec<u8>>()).unwrap();
        assert!(t.w * t.h <= MAX && t.w <= 160 && (t.w as f64 / t.h as f64 - 2.0).abs() < 0.05, "{} {}", t.w, t.h);
    }

    #[test]
    fn text_goes_there_and_back_and_rubbish_gives_nothing() {
        let t = Tones::from_rings(&[ring(&[(0.0, 0.0), (30.0, 0.0), (15.0, 40.0)])]).unwrap();
        assert_eq!(Tones::parse(&t.text()), Some(t));
        for s in ["", "3x3:AAA", "0x0:", "2x2:AB C", "99999x99999:AA", "x:", "18446744073709551615x2:AA"] {
            assert!(Tones::parse(s).is_none(), "{s}");
        }
        assert!(Tones::from_rings(&[]).is_none());
        assert!(Tones::from_rings(&[ring(&[(0.0, 0.0), (9.0, 0.0), (5.0, 0.0)])]).is_none(), "no area");
        assert!(Tones::from_rings(&[ring(&[(0.0, 0.0), (f64::NAN, 0.0), (5.0, 9.0)])]).is_none());
    }

    #[test]
    fn soft_edges_have_the_width_asked_for() {
        // a wide bar: the left edge is a step, made 20 mm soft
        let t = Tones::from_rings(&[ring(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)])]).unwrap();
        let k = 400.0 / t.w as f64;
        let m = Map::new(&t, [400.0, 400.0], 1.0, 20.0).unwrap();
        // soft = two sigma of the bell: from 16 % to 84 %
        let find = |v: f64| (0..4000).map(|i| i as f64 * 0.05 - 60.0).find(|x| m.at(*x, 200.0) >= v).unwrap();
        let wide = find(0.84) - find(0.16);
        assert!((wide - 20.0).abs() < 0.5 * k, "{wide} {k}");
        // very soft edges run out completely: around the picture the wall is right at the back
        let m = Map::new(&t, [400.0, 400.0], 0.5, 60.0).unwrap();
        assert!(m.at(5.0, 200.0) < 0.01 && (m.at(100.0, 200.0) - 0.5).abs() < 0.06 && m.at(200.0, 200.0) > 0.98, "{} {} {}", m.at(5.0, 200.0), m.at(100.0, 200.0), m.at(200.0, 200.0));
        // never beyond the limits, even with hard edges
        let m = Map::new(&t, [400.0, 400.0], 0.5, 0.0).unwrap();
        assert!((0..400).flat_map(|x| (0..400).map(move |y| (x, y))).all(|(x, y)| (-1e-9..=1.0 + 1e-9).contains(&m.at(x as f64, y as f64))));
    }
}
