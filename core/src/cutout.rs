//! BILD FREISTELLEN: welche Bildpunkte bleiben, mit Zauberstab, Lasso und Pinsel – nur die Rechnung, das Fenster ist
//! cutoutwin.rs. Das Bild selbst wird nie geändert: Es gibt eine Maske (255 = bleibt, 0 = weg), die am Ende die
//! Durchsichtigkeit bestimmt. Koordinaten in Bildpunkten, Zeile 0 oben.
use std::collections::VecDeque;

pub type P = [f64; 2];

pub struct Cut {
    pub w: usize,
    pub h: usize,
    /// Farbe je Punkt (Lab, Abstand etwa so, wie das Auge ihn sieht)
    lab: Vec<[f32; 3]>,
    pub mask: Vec<u8>,
    undo: VecDeque<Vec<u8>>,
    redo: Vec<Vec<u8>>,
}

/// so viele Schritte gehen zurück
const STEPS: usize = 30;

fn lab(p: &[u8]) -> [f32; 3] {
    // durchsichtig zählt als weiß
    let a = p[3] as f32 / 255.0;
    let lin = |v: u8| {
        let v = (v as f32 * a + 255.0 * (1.0 - a)) / 255.0;
        if v > 0.04045 {
            ((v + 0.055) / 1.055).powf(2.4)
        } else {
            v / 12.92
        }
    };
    let (r, g, b) = (lin(p[0]), lin(p[1]), lin(p[2]));
    let f = |v: f32| if v > 0.008856 { v.cbrt() } else { 7.787 * v + 16.0 / 116.0 };
    let (x, y, z) = (f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047), f(0.2126 * r + 0.7152 * g + 0.0722 * b), f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883));
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

impl Cut {
    /// RGBA, je Punkt vier Bytes; schon durchsichtige Punkte sind weg
    pub fn new(px: &[u8], w: usize, h: usize) -> Cut {
        assert_eq!(px.len(), w * h * 4);
        Cut { w, h, lab: px.chunks_exact(4).map(lab).collect(), mask: px.chunks_exact(4).map(|p| if p[3] < 128 { 0 } else { 255 }).collect(), undo: VecDeque::new(), redo: vec![] }
    }

    /// vor jeder Änderung: der Stand für „Rückgängig“
    pub fn step(&mut self) {
        self.undo.push_back(self.mask.clone());
        if self.undo.len() > STEPS {
            self.undo.pop_front();
        }
        self.redo.clear();
    }
    pub fn can(&self) -> (bool, bool) {
        (!self.undo.is_empty(), !self.redo.is_empty())
    }
    pub fn back(&mut self) {
        if let Some(m) = self.undo.pop_back() {
            self.redo.push(std::mem::replace(&mut self.mask, m));
        }
    }
    pub fn forth(&mut self) {
        if let Some(m) = self.redo.pop() {
            self.undo.push_back(std::mem::replace(&mut self.mask, m));
        }
    }

    fn like(&self, i: usize, c: [f32; 3], tol: f32) -> bool {
        let l = self.lab[i];
        // Helligkeit zählt weniger: Schatten auf dem Hintergrund gehören dazu
        let d = [(l[0] - c[0]) * 0.7, l[1] - c[1], l[2] - c[2]];
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= tol * tol
    }

    /// Fläche ähnlicher Farbe ab diesen Punkten
    fn spread(&self, from: &[usize], c: [f32; 3], tol: f32) -> Vec<bool> {
        let mut hit = vec![false; self.w * self.h];
        let mut todo: Vec<usize> = from.iter().copied().filter(|&i| self.like(i, c, tol)).collect();
        todo.iter().for_each(|&i| hit[i] = true);
        while let Some(i) = todo.pop() {
            let (x, y) = (i % self.w, i / self.w);
            let mut go = |j: usize| {
                if !hit[j] && self.like(j, c, tol) {
                    hit[j] = true;
                    todo.push(j);
                }
            };
            if x > 0 {
                go(i - 1);
            }
            if x + 1 < self.w {
                go(i + 1);
            }
            if y > 0 {
                go(i - self.w);
            }
            if y + 1 < self.h {
                go(i + self.w);
            }
        }
        hit
    }

    /// Zauberstab: ähnliche Farben wie am Punkt weg (oder zurück); `joined` = nur die zusammenhängende Fläche.
    /// Toleranz 0 … 100. Antwort: so viele Punkte sind anders
    pub fn wand(&mut self, x: usize, y: usize, tol: f64, joined: bool, keep: bool) -> usize {
        if x >= self.w || y >= self.h {
            return 0;
        }
        let at = y * self.w + x;
        // Mittel aus 3 × 3: ein einzelner verrauschter Punkt entscheidet nicht
        let (mut c, mut n) = ([0f32; 3], 0f32);
        for (i, j) in (y.saturating_sub(1)..=(y + 1).min(self.h - 1)).flat_map(|j| (x.saturating_sub(1)..=(x + 1).min(self.w - 1)).map(move |i| (i, j))) {
            let l = self.lab[j * self.w + i];
            if self.like(j * self.w + i, self.lab[at], 12.0) {
                (0..3).for_each(|k| c[k] += l[k]);
                n += 1.0;
            }
        }
        let c = c.map(|v| v / n.max(1.0));
        let tol = tol as f32 + 0.5;
        let to = if keep { 255 } else { 0 };
        let hit = if joined { self.spread(&[at], c, tol) } else { (0..self.mask.len()).map(|i| self.like(i, c, tol)).collect() };
        self.paint(&hit, to)
    }

    fn paint(&mut self, hit: &[bool], to: u8) -> usize {
        let mut n = 0;
        for (m, h) in self.mask.iter_mut().zip(hit) {
            if *h && *m != to {
                *m = to;
                n += 1;
            }
        }
        n
    }

    /// Hintergrund: alles, was vom Rand her zusammenhängt und den Farben am Rand gleicht
    pub fn background(&mut self, tol: f64) -> usize {
        let (w, h) = (self.w, self.h);
        let edge: Vec<usize> = (0..w).chain((0..w).map(|x| (h - 1) * w + x)).chain((0..h).map(|y| y * w)).chain((0..h).map(|y| y * w + w - 1)).collect();
        let mut n = 0;
        let mut left: Vec<usize> = edge.clone();
        // höchstens vier Farben: Himmel, Wand, Tisch …; ein kleiner Rest am Rand gehört zum Motiv
        for _ in 0..4 {
            if left.len() * 8 < edge.len() {
                break;
            }
            let best = left.iter().step_by((left.len() / 40).max(1)).map(|&i| (left.iter().filter(|&&j| self.like(j, self.lab[i], tol as f32)).count(), i)).max_by_key(|b| b.0);
            let Some((count, i)) = best else { break };
            if count * 8 < edge.len() {
                break;
            }
            let c = self.lab[i];
            let hit = self.spread(&edge, c, tol as f32 + 0.5);
            n += self.paint(&hit, 0);
            left.retain(|&j| !hit[j]);
        }
        n
    }

    /// Lasso: innen weg (oder zurück). `outside` = alles außerhalb statt innen
    pub fn lasso(&mut self, ring: &[P], outside: bool, keep: bool) -> usize {
        if ring.len() < 3 {
            return 0;
        }
        let mut hit = vec![outside; self.w * self.h];
        let mut xs: Vec<f64> = vec![];
        for y in 0..self.h {
            let cy = y as f64 + 0.5;
            xs.clear();
            for (k, a) in ring.iter().enumerate() {
                let b = ring[(k + 1) % ring.len()];
                if (a[1] > cy) != (b[1] > cy) {
                    xs.push(a[0] + (cy - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                }
            }
            xs.sort_by(f64::total_cmp);
            for p in xs.chunks_exact(2) {
                let (from, to) = ((p[0] - 0.5).ceil().max(0.0) as usize, (p[1] - 0.5).ceil().clamp(0.0, self.w as f64) as usize);
                for x in from..to {
                    hit[y * self.w + x] = !outside;
                }
            }
        }
        self.paint(&hit, if keep { 255 } else { 0 })
    }

    /// Pinselstrich mit Halbmesser `r` von a nach b. Antwort: das geänderte Rechteck (x0, y0, x1, y1), Ende nicht dabei
    pub fn brush(&mut self, a: P, b: P, r: f64, keep: bool) -> [usize; 4] {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0] * d[0] + d[1] * d[1];
        let span = |p: f64, q: f64, n: usize| ((p.min(q) - r).floor().max(0.0) as usize, ((p.max(q) + r).ceil() + 1.0).clamp(0.0, n as f64) as usize);
        let ((x0, x1), (y0, y1)) = (span(a[0], b[0], self.w), span(a[1], b[1], self.h));
        for y in y0..y1 {
            for x in x0..x1 {
                let q = [x as f64 + 0.5 - a[0], y as f64 + 0.5 - a[1]];
                let t = if l > 0.0 { ((q[0] * d[0] + q[1] * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
                if (q[0] - d[0] * t).hypot(q[1] - d[1] * t) <= r {
                    self.mask[y * self.w + x] = if keep { 255 } else { 0 };
                }
            }
        }
        [x0, y0, x1.max(x0), y1.max(y0)]
    }

    pub fn invert(&mut self) {
        self.mask.iter_mut().for_each(|m| *m = 255 - *m);
    }

    /// Krümel: Inseln und Löcher unter `min` Punkten verschwinden
    pub fn tidy(&mut self, min: usize) -> usize {
        let mut seen = vec![false; self.mask.len()];
        let mut n = 0;
        for s in 0..self.mask.len() {
            if seen[s] {
                continue;
            }
            let v = self.mask[s];
            let mut part = vec![s];
            seen[s] = true;
            let mut k = 0;
            while k < part.len() {
                let i = part[k];
                k += 1;
                let (x, y) = (i % self.w, i / self.w);
                let near = [(x > 0).then(|| i - 1), (x + 1 < self.w).then_some(i + 1), (y > 0).then(|| i.wrapping_sub(self.w)), (y + 1 < self.h).then_some(i + self.w)];
                for j in near.into_iter().flatten() {
                    if !seen[j] && self.mask[j] == v {
                        seen[j] = true;
                        part.push(j);
                    }
                }
            }
            if part.len() < min {
                n += part.len();
                part.iter().for_each(|&i| self.mask[i] = 255 - v);
            }
        }
        n
    }

    /// Anteil, der bleibt, 0 … 1
    pub fn share(&self) -> f64 {
        self.mask.iter().filter(|m| **m > 0).count() as f64 / self.mask.len().max(1) as f64
    }

    /// fertiges Bild: Weg = durchsichtig, Rand `soft` Punkte weich, auf das Übrige zugeschnitten. None = nichts übrig
    pub fn finish(&self, px: &[u8], soft: usize, crop: bool) -> Option<(Vec<u8>, usize, usize)> {
        let (w, h) = (self.w, self.h);
        let mut b = [w, h, 0, 0];
        for (i, _) in self.mask.iter().enumerate().filter(|m| *m.1 > 0) {
            let (x, y) = (i % w, i / w);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
        }
        if b[2] == 0 {
            return None;
        }
        if !crop {
            b = [0, 0, w, h];
        }
        let mut m: Vec<f32> = self.mask.iter().map(|v| *v as f32).collect();
        if soft > 0 {
            for across in [true, false] {
                m = blur(&m, w, h, soft, across);
            }
        }
        let mut out = Vec::with_capacity((b[2] - b[0]) * (b[3] - b[1]) * 4);
        for y in b[1]..b[3] {
            for x in b[0]..b[2] {
                let i = y * w + x;
                // weich nur nach innen: vom Hintergrund kommt nichts zurück
                let a = if self.mask[i] == 0 { 0.0 } else if soft > 0 { ((m[i] / 255.0 - 0.5) * 2.0).clamp(0.0, 1.0) } else { 1.0 };
                let p = &px[i * 4..i * 4 + 4];
                out.extend([p[0], p[1], p[2], (p[3] as f32 * a).round() as u8]);
            }
        }
        Some((out, b[2] - b[0], b[3] - b[1]))
    }
}

/// gleitendes Mittel über 2·r+1 Punkte; am Bildrand zählt der Randpunkt weiter
fn blur(m: &[f32], w: usize, h: usize, r: usize, across: bool) -> Vec<f32> {
    let mut out = vec![0.0; m.len()];
    let (lines, n, step, next) = if across { (h, w, 1, w) } else { (w, h, w, 1) };
    let d = (2 * r + 1) as f32;
    for l in 0..lines {
        let at = |k: isize| m[l * next + k.clamp(0, n as isize - 1) as usize * step];
        let mut sum: f32 = (-(r as isize)..=r as isize).map(at).sum();
        for k in 0..n {
            out[l * next + k * step] = sum / d;
            sum += at(k as isize + r as isize + 1) - at(k as isize - r as isize);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 40 × 30, blauer Grund mit leichtem Verlauf, rotes Quadrat 10 … 20, darin ein blaues Loch 14 … 16
    fn pic() -> Vec<u8> {
        (0..40 * 30)
            .flat_map(|i| {
                let (x, y) = (i % 40, i / 40);
                let inside = |a: usize, b: usize| (a..b).contains(&x) && (a..b).contains(&y);
                if inside(10, 20) && !inside(14, 16) {
                    [220, 30, 30, 255]
                } else {
                    [40 + x as u8 / 4, 60, 200 + y as u8 / 3, 255]
                }
            })
            .collect()
    }
    fn count(c: &Cut) -> usize {
        c.mask.iter().filter(|m| **m > 0).count()
    }

    #[test]
    fn the_wand_takes_similar_colours() {
        let mut c = Cut::new(&pic(), 40, 30);
        // der Grund hängt zusammen: übrig bleiben Quadrat und Loch (100 Punkte)
        assert_eq!(c.wand(0, 0, 15.0, true, false), 1100);
        assert_eq!(count(&c), 100);
        // überall im Bild: auch das Loch (4 Punkte)
        assert_eq!(c.wand(0, 0, 15.0, false, false), 4);
        assert_eq!(count(&c), 96);
        // zurückholen und außerhalb klicken
        assert_eq!(c.wand(12, 12, 15.0, true, true), 0);
        assert_eq!(c.wand(99, 0, 15.0, true, false), 0);
        assert_eq!(c.wand(14, 14, 15.0, true, true), 4);
    }

    #[test]
    fn background_by_itself_and_back_again() {
        let mut c = Cut::new(&pic(), 40, 30);
        c.step();
        assert_eq!(c.background(15.0), 1100);
        assert_eq!(c.can(), (true, false));
        c.back();
        assert_eq!((count(&c), c.can()), (1200, (false, true)));
        c.forth();
        assert_eq!(count(&c), 100);
        c.invert();
        assert_eq!(count(&c), 1100);
        assert!((c.share() - 1100.0 / 1200.0).abs() < 1e-9);
    }

    #[test]
    fn lasso_and_brush() {
        let mut c = Cut::new(&pic(), 40, 30);
        // Rechteck 5 … 15 × 5 … 25: 200 Punkte
        let r = [[5.0, 5.0], [15.0, 5.0], [15.0, 25.0], [5.0, 25.0]];
        assert_eq!(c.lasso(&r, true, false), 1000);
        assert_eq!(count(&c), 200);
        assert_eq!(c.lasso(&r, false, false), 200);
        assert_eq!(c.lasso(&r[..2], false, true), 0);
        // Strich 20 lang, Halbmesser 3: etwa 20 · 6 + π · 9 = 148
        c.brush([10.0, 15.0], [30.0, 15.0], 3.0, true);
        assert!((count(&c) as i32 - 148).abs() < 8, "{}", count(&c));
        let e = c.brush([-50.0, -50.0], [-40.0, -40.0], 3.0, true);
        assert_eq!((e[2] - e[0]) * (e[3] - e[1]), 0);
    }

    #[test]
    fn crumbs_go_and_the_picture_is_cropped() {
        let p = pic();
        let mut c = Cut::new(&p, 40, 30);
        c.background(15.0);
        c.mask[25 * 40 + 35] = 255;
        // Krümel (1 Punkt) weg, Loch im Motiv ist noch da und bleibt (Farbe blau, aber Maske „bleibt“)
        assert_eq!(c.tidy(5), 1);
        let (o, w, h) = c.finish(&p, 0, true).unwrap();
        assert_eq!((w, h, o.len()), (10, 10, 400));
        assert!(o.chunks_exact(4).all(|q| q[3] == 255));
        // weicher Rand: an der Kante halb, in der Mitte voll, außen nichts
        let (o, w, h) = c.finish(&p, 2, false).unwrap();
        let a = |x: usize, y: usize| o[(y * 40 + x) * 4 + 3];
        assert_eq!((w, h, a(9, 15), a(15, 15)), (40, 30, 0, 255));
        assert!(a(10, 15) > 20 && a(10, 15) < 120, "{}", a(10, 15));
        c.mask.fill(0);
        assert!(c.finish(&p, 0, true).is_none());
    }

    #[test]
    fn transparent_stays_away() {
        let mut p = pic();
        p[3] = 0;
        let c = Cut::new(&p, 40, 30);
        assert_eq!(c.mask[0], 0);
        assert_eq!(count(&c), 1199);
    }
}
