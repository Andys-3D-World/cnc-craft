//! SCHNITT UND LICHT-KARTEN FÜR DAS MATERIAL DER SIMULATION:
//! - `Field`: Laser/Plasma – Abstand jedes Punkts zum Rand des Schnittspalts (mm, über 0 = Material). Aus den echten
//!   Schnittlinien gerechnet statt aus schwarz/weißen Zellen, darum liegt die Kante zwischen den Rasterpunkten genau richtig
//!   und ist rund statt treppig. Ob der Laser durch ist, sagt weiter die Dosis aus simcarve.rs.
//! - `Map`: Bild über die ganze Platte für den Shader (mesh3d.rs) im feinen Raster von simcarve.rs: Fräse = Richtung der
//!   Oberfläche, Schatten und dunkle Ecken der Taschen; Laser = Brand und Rauchrand; Plasma = Abstand zum Schnitt (Anlauffarben).
//! Nur Anzeige – nichts geht an die Maschine.
use crate::simcarve::{Live, Prog};

/// so viele Punkte hat das Abstands-Raster höchstens je Seite
const FIELD_MAX: f64 = 1000.0;
/// so weit neben dem Schnitt wird der Abstand noch gerechnet (Anlauffarben), mm
pub const BAND: f64 = 4.0;
/// größte Seite einer Karte (Grafikkarte)
const MAP_MAX: usize = 4096;

#[derive(Clone)]
pub struct Field {
    /// Punkte je Richtung; Punkt (i, j) liegt bei x0 + i·cell, y0 + j·cell (bis zum Rand der Platte)
    pub nx: usize,
    pub ny: usize,
    pub x0: f64,
    pub y0: f64,
    pub cell: [f64; 2],
    /// halbe Breite des Spalts
    r: f64,
    band: f64,
    pub d: Vec<f32>,
}

impl Field {
    pub fn new(l: &Live, plasma: bool, spot: f64) -> Field {
        let (w, h) = (l.nx as f64 * l.cell, l.ny as f64 * l.cell);
        let c = (w.max(h) / FIELD_MAX).max(l.cell);
        let (nx, ny) = ((w / c).ceil() as usize + 1, (h / c).ceil() as usize + 1);
        let cell = [w / (nx - 1) as f64, h / (ny - 1) as f64];
        // schmaler als das Raster ginge der Spalt verloren
        let r = spot.max(0.75 * c);
        let band = if plasma { BAND } else { 2.0 * c };
        Field { nx, ny, x0: l.x0, y0: l.y0, cell, r, band, d: vec![band as f32; nx * ny] }
    }

    /// leere Platte für Tests
    #[cfg(test)]
    pub fn flat(nx: usize, ny: usize, cell: f64, r: f64) -> Field {
        Field { nx, ny, x0: 0.0, y0: 0.0, cell: [cell, cell], r, band: BAND, d: vec![BAND as f32; nx * ny] }
    }

    pub fn clear(&mut self) {
        self.d.fill(self.band as f32);
    }

    /// Schnittlinie von a nach b (runde Enden)
    pub fn line(&mut self, a: [f64; 2], b: [f64; 2]) {
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let reach = self.r + self.band;
        // lange schräge Linien in Stücken, sonst wird das Rechteck darum riesig
        let n = (len / (4.0 * reach)).ceil().max(1.0) as usize;
        for k in 0..n {
            let at = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            self.piece(at(k as f64 / n as f64), at((k + 1) as f64 / n as f64), reach);
        }
    }

    fn piece(&mut self, a: [f64; 2], b: [f64; 2], reach: f64) {
        let span = |o: f64, c: f64, n: usize, p: f64, q: f64| {
            let lo = ((p.min(q) - reach - o) / c).ceil().max(0.0) as usize;
            let hi = ((p.max(q) + reach - o) / c).floor();
            (lo, if hi < 0.0 { 0 } else { (hi as usize + 1).min(n) })
        };
        let (i0, i1) = span(self.x0, self.cell[0], self.nx, a[0], b[0]);
        let (j0, j1) = span(self.y0, self.cell[1], self.ny, a[1], b[1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        for j in j0..j1 {
            let py = self.y0 + j as f64 * self.cell[1] - a[1];
            for i in i0..i1 {
                let px = self.x0 + i as f64 * self.cell[0] - a[0];
                let t = if l2 > 1e-12 { ((px * dx + py * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                let d = ((px - dx * t).hypot(py - dy * t) - self.r) as f32;
                let q = &mut self.d[j * self.nx + i];
                if d < *q {
                    *q = d;
                }
            }
        }
    }

    /// Bewegungen von Stelle `from` bis `to` (Bewegung, Anteil) eintragen; Laser nur, wo die Dosis durch ist
    pub fn advance(&mut self, l: &Live, p: &Prog, plasma: bool, from: (usize, f64), to: (usize, f64)) {
        let last = if to.1 > 0.0 { to.0 + 1 } else { to.0 };
        for m in from.0..last.min(p.n) {
            if p.kind[m] != crate::gcodesim::MOVE_CUT {
                continue;
            }
            let ua = if m == from.0 { from.1 } else { 0.0 };
            let ub = if m == to.0 { to.1 } else { 1.0 };
            let (ax, ay) = (p.x0[m] as f64, p.y0[m] as f64);
            let (dx, dy) = (p.x1[m] as f64 - ax, p.y1[m] as f64 - ay);
            let at = |u: f64| [ax + dx * u, ay + dy * u];
            if plasma {
                self.line(at(ua), at(ub));
                continue;
            }
            let n = (dx.hypot(dy) * (ub - ua) / 0.5).ceil().max(1.0) as usize;
            let mut open: Option<f64> = None;
            for k in 0..n {
                let u = |x: f64| ua + (ub - ua) * x / n as f64;
                let c = at(u(k as f64 + 0.5));
                let (i, j) = (((c[0] - l.x0) / l.cell).floor(), ((c[1] - l.y0) / l.cell).floor());
                let through = i >= 0.0 && j >= 0.0 && (i as usize) < l.nx && (j as usize) < l.ny && l.h[j as usize * l.nx + i as usize] as f64 >= l.cut_dose;
                match (through, open) {
                    (true, None) => open = Some(u(k as f64)),
                    (false, Some(s)) => {
                        self.line(at(s), at(u(k as f64)));
                        open = None;
                    }
                    _ => {}
                }
            }
            if let Some(s) = open {
                self.line(at(s), at(ub));
            }
        }
    }
}

/// Bild über die Platte, RGBA; `rect` = x0, y0, 1/Breite, 1/Höhe (mm)
pub struct Map {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
    pub rect: [f32; 4],
    /// halbierte Stufen (Breite, Höhe, Bildpunkte), schon im Rechen-Faden gerechnet
    pub mips: Vec<(usize, usize, Vec<u8>)>,
}

impl Map {
    fn of(w: usize, h: usize, px: Vec<u8>, rect: [f32; 4]) -> Map {
        let mips = crate::matlook::mips_any(&px, w, h);
        Map { w, h, px, rect, mips }
    }
}

fn byte(v: f32) -> u8 {
    (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// Mittel in einem Fenster von (2r + 1)² Punkten; außerhalb gilt der Rand
fn blur(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let k = 1.0 / (2 * r + 1) as f32;
    let mut tmp = vec![0f32; w * h];
    for (row, out) in src.chunks_exact(w).zip(tmp.chunks_exact_mut(w)) {
        let at = |i: i64| row[i.clamp(0, w as i64 - 1) as usize];
        let mut s: f32 = (-(r as i64)..=r as i64).map(at).sum();
        for i in 0..w as i64 {
            out[i as usize] = s * k;
            s += at(i + r as i64 + 1) - at(i - r as i64);
        }
    }
    let mut out = vec![0f32; w * h];
    let line = |j: i64| j.clamp(0, h as i64 - 1) as usize * w;
    let mut s = vec![0f32; w];
    for j in -(r as i64)..=r as i64 {
        let o = line(j);
        for i in 0..w {
            s[i] += tmp[o + i];
        }
    }
    for j in 0..h as i64 {
        let (a, b) = (line(j + r as i64 + 1), line(j - r as i64));
        for i in 0..w {
            out[j as usize * w + i] = s[i] * k;
            s[i] += tmp[a + i] - tmp[b + i];
        }
    }
    out
}

/// Schatten: je Punkt, wie hoch (mm) der Schatten der Nachbarn zum Licht hin (links vorn, 45° hoch) über ihm liegt
fn shadow(h: &[f32], w: usize, rows: usize, cell: f32) -> Vec<f32> {
    let mut out = vec![0f32; w * rows];
    // eine Reihe weiter = 0,75 Punkte nach rechts; Weg 1,25 Zellen, so viel sinkt der Schatten bei 45°
    let (dx, drop) = (0.75f32, 1.25 * cell);
    let mut prev: Vec<f32> = h[..w].to_vec();
    for j in 1..rows {
        let row = &h[j * w..(j + 1) * w];
        let mut cur = vec![0f32; w];
        for i in 0..w {
            let (a, b) = (prev[i], prev[i.saturating_sub(1)]);
            let s = a + (b - a) * dx - drop;
            out[j * w + i] = (s - row[i]).max(0.0);
            cur[i] = row[i].max(s);
        }
        prev = cur;
    }
    out
}

/// Fräse: Richtung der Oberfläche (r, g), Licht in Ecken (b), Schatten (a)
pub fn mill_map(l: &Live) -> Map {
    let d = l.nx.max(l.ny).div_ceil(MAP_MAX).max(1);
    let (w, h) = (l.nx.div_ceil(d), l.ny.div_ceil(d));
    let cell = (l.cell * d as f64) as f32;
    let floor = -(l.t as f32);
    let mut z = vec![0f32; w * h];
    for j in 0..h {
        for i in 0..w {
            z[j * w + i] = l.h[(j * d).min(l.ny - 1) * l.nx + (i * d).min(l.nx - 1)].max(floor);
        }
    }
    let px = |mm: f32| ((mm / cell).round() as usize).clamp(1, w.min(h).max(2) / 2);
    let (near, far) = (blur(&z, w, h, px(1.2)), blur(&z, w, h, px(4.0)));
    let sh = shadow(&z, w, h, cell);
    // 1 = im Licht
    let lit: Vec<f32> = sh.iter().map(|s| 1.0 - (s / (0.3 + 0.12 * s)).clamp(0.0, 1.0)).collect();
    let soft = px(0.35).min(4);
    let mut out = vec![0u8; w * h * 4];
    // steiler als das ist eine Wand: zählt nicht zur Neigung der Fläche daneben
    let wall = 3.0 * cell;
    let rows = h.div_ceil(std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8));
    std::thread::scope(|s| {
        for (b, part) in out.chunks_mut(rows * w * 4).enumerate() {
            let (z, near, far, lit) = (&z, &near, &far, &lit);
            s.spawn(move || {
                for (k, q) in part.chunks_exact_mut(4).enumerate() {
                    let (i, j) = (k % w, b * rows + k / w);
                    let id = j * w + i;
                    let z0 = z[id];
                    let side = |a: usize, b: usize| {
                        let pick = |o: usize| if (z[o] - z0).abs() > wall { None } else { Some(z[o]) };
                        match (pick(a), pick(b)) {
                            (Some(a), Some(b)) => (b - a) / (2.0 * cell),
                            (Some(a), None) => (z0 - a) / cell,
                            (None, Some(b)) => (b - z0) / cell,
                            _ => 0.0,
                        }
                    };
                    let gx = side(id - usize::from(i > 0), id + usize::from(i + 1 < w));
                    let gy = side(if j > 0 { id - w } else { id }, if j + 1 < h { id + w } else { id });
                    let n = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
                    let ao = 1.0 - 0.34 * ((near[id] - z0) / 1.2).clamp(0.0, 1.0) - 0.36 * ((far[id] - z0) / 5.0).clamp(0.0, 1.0);
                    // Rand des Schattens weich, nur auf derselben Fläche (sonst bliebe die Treppe des Rasters stehen)
                    let (i0, i1) = (i.saturating_sub(soft), (i + soft).min(w - 1));
                    let (j0, j1) = (j.saturating_sub(soft), (j + soft).min(h - 1));
                    let l0 = lit[id];
                    let same = [j0 * w + i0, j0 * w + i, j0 * w + i1, j * w + i0, j * w + i1, j1 * w + i0, j1 * w + i, j1 * w + i1].iter().all(|&o| (lit[o] - l0).abs() < 0.01);
                    let lit = if same {
                        l0
                    } else {
                        let (mut s, mut n) = (0f32, 0f32);
                        for b in j0..=j1 {
                            for o in b * w + i0..=b * w + i1 {
                                if (z[o] - z0).abs() <= wall {
                                    s += lit[o];
                                    n += 1.0;
                                }
                            }
                        }
                        s / n.max(1.0)
                    };
                    q[0] = byte(0.5 - 0.5 * gx * n);
                    q[1] = byte(0.5 - 0.5 * gy * n);
                    q[2] = byte(ao);
                    q[3] = byte(lit);
                }
            });
        }
    });
    Map::of(w, h, out, rect(l))
}

fn rect(l: &Live) -> [f32; 4] {
    [l.x0 as f32, l.y0 as f32, (1.0 / (l.nx as f64 * l.cell)) as f32, (1.0 / (l.ny as f64 * l.cell)) as f32]
}

/// Laser: Brand (r) und Rauch daneben (g)
pub fn laser_map(l: &Live) -> Map {
    let d = l.nx.max(l.ny).div_ceil(MAP_MAX).max(1);
    let (w, h) = (l.nx.div_ceil(d), l.ny.div_ceil(d));
    let mut v = vec![0f32; w * h];
    for j in 0..h {
        for i in 0..w {
            let (mut s, mut n) = (0f32, 0f32);
            for jj in j * d..((j + 1) * d).min(l.ny) {
                for ii in i * d..((i + 1) * d).min(l.nx) {
                    let q = l.h[jj * l.nx + ii];
                    s += if q > 0.0 { 1.0 - (-6.0 * q).exp() } else { 0.0 };
                    n += 1.0;
                }
            }
            v[j * w + i] = s / n.max(1.0);
        }
    }
    let cell = l.cell * d as f64;
    let r = ((0.6 / cell).round() as usize).clamp(1, w.min(h).max(2) / 2);
    let smoke = blur(&blur(&v, w, h, r), w, h, r);
    let mut px = Vec::with_capacity(w * h * 4);
    for k in 0..w * h {
        px.extend_from_slice(&[byte(v[k]), byte(smoke[k]), 255, 255]);
    }
    Map::of(w, h, px, rect(l))
}

/// Plasma: Abstand zum Schnitt (r = 0…BAND mm, als Wurzel: nah am Schnitt feiner)
pub fn plasma_map(f: &Field) -> Map {
    let mut px = Vec::with_capacity(f.d.len() * 4);
    for &d in &f.d {
        px.extend_from_slice(&[byte((d.max(0.0) / BAND as f32).sqrt()), 0, 255, 255]);
    }
    // Punkte liegen auf dem Rand, Bildpunkte in der Mitte: das Bild ist einen halben Punkt größer
    let (sx, sy) = (f.nx as f64 * f.cell[0], f.ny as f64 * f.cell[1]);
    Map::of(f.nx, f.ny, px, [(f.x0 - 0.5 * f.cell[0]) as f32, (f.y0 - 0.5 * f.cell[1]) as f32, (1.0 / sx) as f32, (1.0 / sy) as f32])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field() -> Field {
        Field::flat(201, 101, 0.25, 0.75)
    }

    /// der Rand liegt überall genau eine halbe Spaltbreite neben der Linie, auch an einer schrägen
    #[test]
    fn distance_to_a_slanted_cut_is_exact() {
        let mut f = field();
        let (a, b) = ([5.0, 4.0], [41.0, 19.0]);
        f.line(a, b);
        let l = (36.0f64).hypot(15.0);
        for (i, j) in [(80, 40), (60, 44), (120, 50), (100, 60)] {
            let (x, y) = (i as f64 * 0.25, j as f64 * 0.25);
            let want = (((x - a[0]) * 15.0 - (y - a[1]) * 36.0) / l).abs() - 0.75;
            assert!((f.d[j * f.nx + i] as f64 - want.min(BAND)).abs() < 1e-4, "{i} {j}");
        }
        // außerhalb der Reichweite unverändert, nach dem Zurücksetzen überall
        assert_eq!(f.d[0], BAND as f32);
        f.clear();
        assert!(f.d.iter().all(|d| *d == BAND as f32));
    }

    #[test]
    fn blur_keeps_a_constant_and_shadow_falls_away_from_the_light() {
        assert!(blur(&vec![2.5; 300], 20, 15, 3).iter().all(|v| (v - 2.5).abs() < 1e-4));
        // Tasche 5 mm tief: die Wand links vorn wirft Schatten auf den Boden, die Mitte bleibt hell
        let (w, h) = (100, 100);
        let z: Vec<f32> = (0..w * h).map(|k| if (20..80).contains(&(k % w)) && (20..80).contains(&(k / w)) { -5.0 } else { 0.0 }).collect();
        let s = shadow(&z, w, h, 0.5);
        assert!(s[22 * w + 50] > 3.0);
        assert_eq!(s[60 * w + 60], 0.0);
        assert_eq!(s[10 * w + 10], 0.0);
    }
}
