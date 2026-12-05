//! MATERIAL-NETZ IN KACHELN (Simulation, Schalter „Rust“): wie ChunkGrid in src/sim/carveChunks.ts, jetzt in Rust.
//! Jeder Rasterpunkt ist ein Eckpunkt, die Dreiecke stehen in einer Nummernliste. Die Fläche ist in Kacheln (64 × 64
//! Zellen) geteilt; eine ganz ebene Kachel braucht nur zwei Dreiecke, eine durchgefräste gar keine. Geändert wird nur,
//! was der Fräser gerade berührt hat (samt Nachbar-Kacheln). In den übrigen Kacheln wird jedes Viereck an der Diagonale
//! geteilt, deren Ecken ähnlich hoch sind (glatte Wände statt Sägezahn). Nur Rechnen (Tests laufen ohne Grafikkarte).

pub const CHUNK: usize = 64;

pub struct ChunkGrid {
    pub nx: usize,
    pub ny: usize,
    pub wrap: bool,
    pub simplify: bool,
    /// tiefer gilt als durchgefräst (Drehachse/Laser: −∞)
    pub floor: f64,
    pub cols: usize,
    pub rows: usize,
    pub ncx: usize,
    pub ncy: usize,
    /// Platz in der Nummernliste je Kachel (Anfang, in Nummern) und belegte Anzahl
    pub start: Vec<u32>,
    pub count: Vec<u32>,
    pub total: usize,
}

impl ChunkGrid {
    /// wrap = rundherum (Drehachse): letzte Zeile schließt an die erste; simplify = ebene Kacheln zusammenfassen
    pub fn new(nx: usize, ny: usize, wrap: bool, simplify: bool, floor: f64) -> ChunkGrid {
        let cols = nx.saturating_sub(1);
        let rows = if wrap { ny } else { ny.saturating_sub(1) };
        let (ncx, ncy) = (cols.div_ceil(CHUNK), rows.div_ceil(CHUNK));
        let mut start = vec![0u32; ncx * ncy];
        let mut o = 0usize;
        for cj in 0..ncy {
            for ci in 0..ncx {
                start[cj * ncx + ci] = o as u32;
                o += (cols.min((ci + 1) * CHUNK) - ci * CHUNK) * (rows.min((cj + 1) * CHUNK) - cj * CHUNK) * 6;
            }
        }
        ChunkGrid {
            nx,
            ny,
            wrap,
            simplify,
            floor,
            cols,
            rows,
            ncx,
            ncy,
            start,
            count: vec![0; ncx * ncy],
            total: o,
        }
    }

    /// Nummern von Kachel k nach out (vorher geleert; Eckpunkt = Zeile × nx + Spalte, rundherum ist Zeile ny = Zeile 0)
    pub fn build(&mut self, k: usize, h: &[f32], out: &mut Vec<u32>) -> usize {
        out.clear();
        let (nx, ny) = (self.nx, self.ny);
        if k >= self.count.len() || h.len() < nx * ny {
            return 0;
        }
        let (ci, cj) = (k % self.ncx, k / self.ncx);
        let (i0, j0) = (ci * CHUNK, cj * CHUNK);
        let (i1, j1) = (self.cols.min(i0 + CHUNK), self.rows.min(j0 + CHUNK));
        let at = |k: usize| self.floor.max(h[k] as f64);
        if self.simplify {
            // eben = alle Punkte samt einem Ring außen gleich hoch (der Ring zählt für die Normale am Rand)
            let v = at(j0 * nx + i0);
            let (ja, jb) = (j0.saturating_sub(1), (ny - 1).min(j1 + 1));
            let (ia, ib) = (i0.saturating_sub(1), (nx - 1).min(i1 + 1));
            let flat = (ja..=jb).all(|j| (ia..=ib).all(|i| at(j * nx + i) == v));
            if flat {
                if v <= self.floor {
                    self.count[k] = 0; // ganz durchgefräst
                    return 0;
                }
                let (a, b, c, d) = (j0 * nx + i0, j0 * nx + i1, j1 * nx + i0, j1 * nx + i1);
                out.extend([a, b, d, a, d, c].map(|x| x as u32));
                self.count[k] = 6;
                return 6;
            }
        }
        for j in j0..j1 {
            let up = if self.wrap && j + 1 == ny { 0 } else { j + 1 };
            for i in i0..i1 {
                let (a, b, c) = (j * nx + i, j * nx + i + 1, (j + 1) * nx + i);
                let d = c + 1;
                let (ha, hb, hc, hd) = (h[a] as f64, h[b] as f64, h[up * nx + i] as f64, h[up * nx + i + 1] as f64);
                if (ha - hd).abs() <= (hb - hc).abs() {
                    out.extend([a, b, d, a, d, c].map(|x| x as u32));
                } else {
                    out.extend([a, b, c, b, d, c].map(|x| x as u32));
                }
            }
        }
        self.count[k] = out.len() as u32;
        out.len()
    }

    /// Kacheln, die neu müssen: die berührten (Nummer ci | cj << 16) und ihre Nachbarn, aufsteigend, jede einmal
    pub fn around(&self, touched: &[u32]) -> Vec<usize> {
        let mut want = vec![false; self.count.len()];
        for &key in touched {
            let (ci, cj) = ((key & 65535) as usize, (key >> 16) as usize);
            for b in cj.saturating_sub(1)..=(self.ncy.saturating_sub(1)).min(cj + 1) {
                for a in ci.saturating_sub(1)..=(self.ncx.saturating_sub(1)).min(ci + 1) {
                    want[b * self.ncx + a] = true;
                }
            }
        }
        (0..want.len()).filter(|&k| want[k]).collect()
    }

    /// Zeichen-Abschnitte: aneinanderstoßende Kacheln werden ein Aufruf. [Anfang, Anzahl, …]
    pub fn ranges(&self) -> Vec<u32> {
        let mut out = vec![];
        let (mut s, mut e) = (-1i64, -1i64);
        for k in 0..self.count.len() {
            let c = self.count[k] as i64;
            if c == 0 {
                continue;
            }
            if self.start[k] as i64 == e {
                e += c;
            } else {
                if s >= 0 {
                    out.extend([s as u32, (e - s) as u32]);
                }
                s = self.start[k] as i64;
                e = s + c;
            }
        }
        if s >= 0 {
            out.extend([s as u32, (e - s) as u32]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(g: &mut ChunkGrid, h: &[f32]) -> Vec<Vec<u32>> {
        let mut out = vec![];
        (0..g.count.len())
            .map(|k| {
                g.build(k, h, &mut out);
                out.clone()
            })
            .collect()
    }

    #[test]
    fn flat_plate_two_triangles_per_chunk_and_one_range() {
        let (nx, ny) = (130, 70); // 129 × 69 Zellen = 3 × 2 Kacheln
        let h = vec![0.0f32; nx * ny];
        let mut g = ChunkGrid::new(nx, ny, false, true, -3.0);
        assert_eq!((g.ncx, g.ncy), (3, 2));
        assert_eq!(g.total, 129 * 69 * 6);
        let t = all(&mut g, &h);
        assert!(t.iter().all(|x| x.len() == 6));
        assert_eq!(t[0], vec![0, 64, 64 * nx as u32 + 64, 0, 64 * nx as u32 + 64, 64 * nx as u32]);
        // Kacheln liegen nicht lückenlos (Platz für alle Zellen): jede ein eigener Abschnitt
        assert_eq!(g.ranges().len(), 12);
    }

    #[test]
    fn milled_through_chunk_is_empty_and_step_splits_along_the_wall() {
        let (nx, ny) = (10, 10);
        let mut h = vec![-3.0f32; nx * ny];
        let mut g = ChunkGrid::new(nx, ny, false, true, -3.0);
        assert_eq!(all(&mut g, &h)[0].len(), 0);
        assert!(g.ranges().is_empty());
        // Stufe: diagonale Kante – jedes Viereck an der Diagonale mit ähnlich hohen Ecken
        for j in 0..ny {
            for i in 0..nx {
                h[j * nx + i] = if i + j < 9 { 0.0 } else { -2.0 };
            }
        }
        let t = all(&mut g, &h);
        assert_eq!(t[0].len(), 9 * 9 * 6);
        // Zelle (0, 8): Ecken a = 0, b = −2 (i+j=9), c = −2, d = −2 → |a−d| = 2 > |b−c| = 0 → Diagonale b–c
        let a = (8 * nx) as u32;
        let cell = &t[0][(8 * 9) * 6..(8 * 9) * 6 + 6];
        assert_eq!(cell, &[a, a + 1, a + nx as u32, a + 1, a + nx as u32 + 1, a + nx as u32]);
    }

    #[test]
    fn rotary_wraps_last_row_to_first_and_never_merges() {
        let (nx, ny) = (5, 4);
        let mut h = vec![0.0f32; nx * ny];
        let mut g = ChunkGrid::new(nx, ny, true, false, f64::NEG_INFINITY);
        assert_eq!(g.rows, 4);
        let t = all(&mut g, &h);
        assert_eq!(t[0].len(), 4 * 4 * 6);
        // letzte Zeile: Höhen der Zeile 0 entscheiden die Diagonale
        h[1] = -5.0; // Zeile 0, Spalte 1 = „c“ der Zelle (0, 3) rundherum
        let t = all(&mut g, &h);
        let a = (3 * nx) as u32;
        // Zelle (0, 3): a = 0, b = 0, c (Zeile 0, i = 0) = 0, d (Zeile 0, i = 1) = −5 → |a−d| = 5 > |b−c| = 0 → b–c
        assert_eq!(
            &t[0][(3 * 4) * 6..(3 * 4) * 6 + 6],
            &[a, a + 1, a + nx as u32, a + 1, a + nx as u32 + 1, a + nx as u32]
        );
    }

    #[test]
    fn touched_chunk_brings_its_neighbours() {
        let g = ChunkGrid::new(64 * 3 + 1, 64 * 3 + 1, false, true, -1.0);
        assert_eq!(g.around(&[1 | (1 << 16)]), (0..9).collect::<Vec<_>>());
        assert_eq!(g.around(&[0]), vec![0, 1, 3, 4]);
        assert_eq!(g.around(&[2 | (2 << 16), 2 | (2 << 16)]), vec![4, 5, 7, 8]);
    }

    #[test]
    fn neighbouring_chunks_join_into_one_range() {
        // eine Kachel breit: Kacheln liegen lückenlos untereinander → ein Abschnitt
        let (nx, ny) = (65, 129);
        let h = vec![0.0f32; nx * ny];
        let mut g = ChunkGrid::new(nx, ny, false, false, -3.0);
        all(&mut g, &h);
        assert_eq!(g.ranges(), vec![0, (64 * 128 * 6) as u32]);
    }
}
