//! TEILE UND GEWINDE FÜR DIE 3D-ANSICHT – wie partsScene()/extrude() in src/view3d/scenes.ts und threadMeshes() in
//! src/view3d/threadMesh.ts, jetzt in Rust: die Schnittkonturen nach Gerade/Ungerade (polyclip.rs = polygon-clipping),
//! jede Fläche als Körper (Deckel und Boden mit earcut.rs, Seitenwände), die Restplatte drumherum; dazu die Flanken
//! jedes gefrästen Gewindes. Zahlen wie im Fenster; Punkte als f32 (so gehen sie ohnehin an die Grafikkarte). Nur Rechnen.

use crate::earcut::earcut;
use crate::gcodesim::{hypot2, hypot3};
use crate::jsmath::{cos, sin, tan};
pub use crate::polyclip::Ring;
use crate::polyclip::{self, Multi, Op};
use std::f64::consts::PI;

/// ein Körper: Deckel (x, y, z + Bild u, v), Boden (x, y, z), Seiten (x, y, z) mit Licht (x, y, 0 je Ecke)
#[derive(Default)]
pub struct Body {
    pub top: Vec<f32>,
    pub uv: Vec<f32>,
    pub bottom: Vec<f32>,
    pub side: Vec<f32>,
    pub side_n: Vec<f32>,
}

#[derive(Clone, Copy)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

fn push3(o: &mut Vec<f32>, x: f64, y: f64, z: f64) {
    o.extend([x as f32, y as f32, z as f32]);
}

/// Fläche (Polygone mit Löchern) zu einem Körper von z0 bis z1; b = Bereich des Bildes auf dem Deckel
pub fn extrude(mp: &Multi, z0: f64, z1: f64, b: Rect) -> Body {
    let mut o = Body::default();
    let (bw, bh) = (b.x1 - b.x0, b.y1 - b.y0);
    for poly in mp {
        let (mut flat, mut holes) = (Vec::<f64>::new(), Vec::<usize>::new());
        for (ri, ring) in poly.iter().enumerate() {
            let closed = ring.len() > 1 && ring[0] == ring[ring.len() - 1];
            let r = if closed { &ring[..ring.len() - 1] } else { &ring[..] };
            if ri > 0 {
                holes.push(flat.len() / 2);
            }
            for p in r {
                flat.extend([p[0], p[1]]);
            }
            // Seitenwände
            for i in 0..r.len() {
                let ([ax, ay], [bx, by]) = (r[i], r[(i + 1) % r.len()]);
                let l = hypot2(bx - ax, by - ay);
                if l < 1e-9 {
                    continue;
                }
                let (nx, ny) = ((by - ay) / l, -(bx - ax) / l);
                for (x, y, z) in [(ax, ay, z0), (bx, by, z0), (bx, by, z1), (ax, ay, z0), (bx, by, z1), (ax, ay, z1)] {
                    push3(&mut o.side, x, y, z);
                    push3(&mut o.side_n, nx, ny, 0.0);
                }
            }
        }
        for i in earcut(&flat, &holes, 2) {
            let (x, y) = (flat[i * 2], flat[i * 2 + 1]);
            push3(&mut o.top, x, y, z1);
            o.uv.extend([((x - b.x0) / bw) as f32, ((b.y1 - y) / bh) as f32]);
            push3(&mut o.bottom, x, y, z0);
        }
    }
    o
}

/// Rundes Teil (Achse entlang x, Länge len, Radius r) aus 160 Streifen; shift = Drehung (die Mitte der Zeichnung zeigt
/// nach vorn, −y). Mantel: Punkte, Licht, Bild u/v (Bildzeile oben = großes y der Zeichnung); dann die Stirnseiten (Punkte,
/// erst links, dann rechts). Früher cylinderScene in src/view3d/scenes.ts
pub fn cylinder(len: f64, r: f64, shift: f64) -> [Vec<f32>; 4] {
    const N: usize = 160;
    let (mut pos, mut nrm, mut uv, mut caps) = (vec![], vec![], vec![], vec![]);
    let n = N as f64;
    let t = |j: usize| (j as f64 / n) * PI * 2.0;
    let p = |x: f64, th: f64| [x, -r * cos(th - shift), r * sin(th - shift)];
    for j in 0..N {
        let (t0, t1) = (t(j), t(j + 1));
        let (v0, v1) = (1.0 - j as f64 / n, 1.0 - (j + 1) as f64 / n);
        for (x, th, u, v) in [(0.0, t0, 0.0, v0), (len, t0, 1.0, v0), (len, t1, 1.0, v1), (0.0, t0, 0.0, v0), (len, t1, 1.0, v1), (0.0, t1, 0.0, v1)] {
            let q = p(x, th);
            push3(&mut pos, q[0], q[1], q[2]);
            push3(&mut nrm, 0.0, -cos(th - shift), sin(th - shift));
            uv.extend([u as f32, v as f32]);
        }
    }
    for x in [0.0, len] {
        for j in 0..N {
            push3(&mut caps, x, 0.0, 0.0);
            for th in [t(j), t(j + 1)] {
                let q = p(x, th);
                push3(&mut caps, q[0], q[1], q[2]);
            }
        }
    }
    [pos, nrm, uv, caps]
}

/// Höhenraster um 90° drehen (Drehachse entlang Y der Zeichnung): Zeile j, Spalte i ← Spalte (nx − 1 − j), Zeile i
pub fn turn_grid(h: &[f32], nx: usize, ny: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(nx * ny);
    for j in 0..nx {
        for i in 0..ny {
            out.push(h[i * nx + (nx - 1 - j)]);
        }
    }
    out
}

/// Teile (und Restplatte) aus den geschlossenen Schnittkonturen (mm). Antwort: Anzahl Teile und die Körper:
/// keine Teile = nur die Platte; sonst die Teile, bei sheet dazu die Restplatte (falls etwas übrig bleibt)
pub fn parts(rings: Vec<Ring>, b: Rect, t: f64, sheet: bool) -> Result<(usize, Vec<Body>), String> {
    let rect: Multi = vec![vec![vec![[b.x0, b.y0], [b.x1, b.y0], [b.x1, b.y1], [b.x0, b.y1]]]];
    let parts: Multi = match rings.len() {
        0 => vec![],
        1 => vec![vec![rings.into_iter().next().unwrap()]],
        _ => polyclip::run(Op::Xor, &rings.into_iter().map(|r| vec![vec![r]]).collect::<Vec<_>>())?,
    };
    let t = t.max(0.2);
    if parts.is_empty() {
        return Ok((0, vec![extrude(&rect, 0.0, t, b)]));
    }
    let mut out = vec![extrude(&parts, 0.0, t, b)];
    if sheet {
        let rest = polyclip::run(Op::Difference, &[rect, parts.clone()])?;
        if !rest.is_empty() {
            out.push(extrude(&rest, 0.0, t, b));
        }
    }
    Ok((parts.len(), out))
}

/// gefrästes Gewinde (cam.ts → lastThreads): Mitte, Steigung, Länge, Durchmesser außen/innen
#[derive(Clone, Copy)]
pub struct Thread {
    pub cx: f64,
    pub cy: f64,
    pub p: f64,
    pub length: f64,
    pub major_d: f64,
    pub minor_d: f64,
    pub internal: bool,
    pub left: bool,
}

/// Radius der Gewindefläche bei Höhe z (≤ 0) und Winkel a (60°-Flanken, ISO-Profil)
pub fn thread_radius(t: &Thread, z: f64, a: f64) -> f64 {
    let slope = tan((60.0 * PI) / 180.0);
    let (rmaj, rmin) = (t.major_d / 2.0, t.minor_d / 2.0);
    let mut u = z / t.p - (if t.left { -1.0 } else { 1.0 }) * a / (2.0 * PI);
    u -= u.floor();
    let d = 0f64.max((u - 0.5).abs() * t.p - t.p / 16.0) * slope;
    if t.internal {
        rmin.max(rmaj - d)
    } else {
        rmaj.min(rmin + d)
    }
}

const MAX_TRIS: f64 = 400_000.0;

/// je Gewinde: Flanken (Punkte + Licht) und Ringe oben/unten (Punkte; Licht ±z, erst oben, dann unten)
pub fn threads(list: &[Thread], top: f64) -> Vec<(Vec<f32>, Vec<f32>, Vec<f32>)> {
    let mut out = vec![];
    let mut budget = MAX_TRIS;
    const NA: usize = 72;
    for t in list {
        if !(t.p > 0.0 && t.length > 0.0 && t.major_d > t.minor_d) {
            continue;
        }
        let nz = 8f64.max(4000f64.min((t.length / t.p * 24.0).ceil()).min((budget / (NA * 2) as f64).floor()));
        if nz < 8.0 {
            break;
        }
        budget -= NA as f64 * nz * 2.0;
        let nzu = nz as usize;
        let pt = |a: f64, z: f64| {
            let r = thread_radius(t, z, a);
            [t.cx + r * cos(a), t.cy + r * sin(a), top + z]
        };
        // Normale aus zwei Richtungen (Winkel, Höhe); innen zur Achse hin, außen von ihr weg
        let normal = |a: f64, z: f64| {
            let e = 1e-3;
            let (p0, pa, pz) = (pt(a, z), pt(a + e, z), pt(a, z + e));
            let ta = [pa[0] - p0[0], pa[1] - p0[1], pa[2] - p0[2]];
            let tz = [pz[0] - p0[0], pz[1] - p0[1], pz[2] - p0[2]];
            let mut n = [
                ta[1] * tz[2] - ta[2] * tz[1],
                ta[2] * tz[0] - ta[0] * tz[2],
                ta[0] * tz[1] - ta[1] * tz[0],
            ];
            let o = n[0] * cos(a) + n[1] * sin(a);
            if (t.internal && o > 0.0) || (!t.internal && o < 0.0) {
                n = n.map(|v| -v);
            }
            let l = hypot3(n[0], n[1], n[2]);
            let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
            n.map(|v| v / l)
        };
        let aa = |i: usize| (i as f64 / NA as f64) * PI * 2.0;
        let zz = |j: usize| -t.length + (j as f64 / nz) * t.length;
        let (mut wall, mut wall_n, mut caps) = (vec![], vec![], vec![]);
        for j in 0..nzu {
            for i in 0..NA {
                let q = [(aa(i), zz(j)), (aa(i + 1), zz(j)), (aa(i + 1), zz(j + 1)), (aa(i), zz(j + 1))];
                for k in [0, 1, 2, 0, 2, 3] {
                    let (p, n) = (pt(q[k].0, q[k].1), normal(q[k].0, q[k].1));
                    push3(&mut wall, p[0], p[1], p[2]);
                    push3(&mut wall_n, n[0], n[1], n[2]);
                }
            }
        }
        // Ringe oben (Werkstück-Oberkante) und unten: zwischen Gewindefläche und glatter Wand des Höhenrasters
        let edge_r = if t.internal {
            t.major_d / 2.0 + 0.02
        } else {
            t.minor_d / 2.0 - 0.02
        };
        for z in [0.0, -t.length] {
            for i in 0..NA {
                let (a0, a1) = (aa(i), aa(i + 1));
                let (p0, p1) = (pt(a0, z), pt(a1, z));
                let e0 = [t.cx + edge_r * cos(a0), t.cy + edge_r * sin(a0), top + z];
                let e1 = [t.cx + edge_r * cos(a1), t.cy + edge_r * sin(a1), top + z];
                for p in [p0, e0, e1, p0, e1, p1] {
                    push3(&mut caps, p[0], p[1], p[2]);
                }
            }
        }
        out.push((wall, wall_n, caps));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_part_and_turned_grid() {
        let [pos, nrm, uv, caps] = cylinder(50.0, 10.0, 0.0);
        assert_eq!([pos.len(), nrm.len(), uv.len(), caps.len()], [160 * 18, 160 * 18, 160 * 12, 2 * 160 * 9]);
        // erste Ecke: vorne (−y), Bildzeile oben
        assert_eq!((&pos[..3], &nrm[..3], &uv[..2]), (&[0.0f32, -10.0, 0.0][..], &[0.0f32, -1.0, 0.0][..], &[0.0f32, 1.0][..]));
        for p in pos.chunks_exact(3) {
            assert!((hypot2(p[1] as f64, p[2] as f64) - 10.0).abs() < 1e-5 && (p[0] == 0.0 || p[0] == 50.0));
        }
        // 3 × 2 Zellen: 1 2 3 / 4 5 6 → 2 × 3
        assert_eq!(turn_grid(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], 3, 2), [3.0, 6.0, 2.0, 5.0, 1.0, 4.0]);
    }

    const B: Rect = Rect {
        x0: -10.0,
        y0: -10.0,
        x1: 60.0,
        y1: 60.0,
    };

    fn square(x: f64, y: f64, s: f64) -> Ring {
        vec![[x, y], [x + s, y], [x + s, y + s], [x, y + s]]
    }

    #[test]
    fn square_with_hole_becomes_a_frame_and_the_rest_of_the_sheet() {
        let (n, bodies) = parts(vec![square(0.0, 0.0, 50.0), square(10.0, 10.0, 30.0)], B, 4.0, true).unwrap();
        assert_eq!(n, 1);
        assert_eq!(bodies.len(), 2);
        let frame = &bodies[0];
        // Rahmen: 8 Dreiecke Deckel/Boden, 8 Wände (außen + Loch)
        assert_eq!(frame.top.len(), 8 * 9);
        assert_eq!(frame.bottom.len(), frame.top.len());
        assert_eq!(frame.uv.len(), frame.top.len() / 3 * 2);
        assert_eq!(frame.side.len(), 8 * 18);
        // Fläche des Deckels = 50² − 30²
        let mut area = 0.0;
        for t in frame.top.chunks_exact(9) {
            area += ((t[3] - t[0]) as f64 * (t[7] - t[1]) as f64 - (t[6] - t[0]) as f64 * (t[4] - t[1]) as f64).abs() / 2.0;
        }
        assert!((area - 1600.0).abs() < 1e-6, "{area}");
        // Wände stehen von 0 bis 4, Licht waagrecht und Länge 1
        assert!(frame.side.chunks_exact(3).all(|p| p[2] == 0.0 || p[2] == 4.0));
        assert!(frame
            .side_n
            .chunks_exact(3)
            .all(|n| n[2] == 0.0 && ((n[0] * n[0] + n[1] * n[1]) - 1.0).abs() < 1e-6));
    }

    #[test]
    fn nothing_cut_gives_the_plain_sheet_and_thickness_has_a_minimum() {
        let (n, bodies) = parts(vec![], B, 0.0, true).unwrap();
        assert_eq!((n, bodies.len()), (0, 1));
        assert_eq!(bodies[0].top.len(), 2 * 9);
        assert!(bodies[0].top.chunks_exact(3).all(|p| (p[2] - 0.2).abs() < 1e-7));
        // ohne Restplatte: nur die Teile
        let (n, bodies) = parts(vec![square(0.0, 0.0, 5.0), square(20.0, 0.0, 5.0)], B, 3.0, false).unwrap();
        assert_eq!((n, bodies.len()), (2, 1));
    }

    #[test]
    fn thread_radius_reaches_both_diameters_and_rises_with_the_angle() {
        // früher in tests/threadMill.test.ts (TypeScript-Rechnung): M8 innen, Kernloch 6,8
        let t = Thread { cx: 0.0, cy: 0.0, p: 1.25, length: 10.0, major_d: 8.0, minor_d: 6.8, internal: true, left: false };
        let rs: Vec<f64> = (0..200).map(|i| thread_radius(&t, -(i as f64) * 0.05, 0.0)).collect();
        assert!(rs.iter().all(|&v| v >= 3.4 - 1e-9 && v <= 4.0 + 1e-9));
        assert!(rs.iter().any(|&v| (v - 4.0).abs() < 1e-6) && rs.iter().any(|&v| (v - 3.4).abs() < 1e-6));
        // eine Viertelumdrehung weiter liegt derselbe Gang P/4 höher (Rechtsgewinde)
        assert!((thread_radius(&t, -5.0, 0.0) - thread_radius(&t, -5.0 + t.p / 4.0, PI / 2.0)).abs() < 1e-9);
    }

    #[test]
    fn thread_flanks_stay_between_core_and_nominal_diameter() {
        let t = Thread {
            cx: 5.0,
            cy: 5.0,
            p: 1.5,
            length: 6.0,
            major_d: 10.0,
            minor_d: 8.4,
            internal: true,
            left: false,
        };
        let m = threads(&[t], 3.0);
        assert_eq!(m.len(), 1);
        let (wall, wall_n, caps) = &m[0];
        // 72 Winkel × 96 Höhen × 2 Dreiecke
        assert_eq!(wall.len(), 72 * 96 * 18);
        assert_eq!(wall_n.len(), wall.len());
        assert_eq!(caps.len(), 2 * 72 * 18);
        for p in wall.chunks_exact(3) {
            let r = (((p[0] - 5.0) as f64).powi(2) + ((p[1] - 5.0) as f64).powi(2)).sqrt();
            assert!(r > 4.2 - 1e-4 && r < 5.0 + 1e-4, "{r}");
            assert!(p[2] >= -3.0 - 1e-5 && p[2] <= 3.0 + 1e-5);
        }
        // innen: Licht zeigt zur Achse
        let (p, n) = (&wall[0..3], &wall_n[0..3]);
        assert!((n[0] * (p[0] - 5.0) + n[1] * (p[1] - 5.0)) < 0.0);
        // unbrauchbare Gewinde fallen weg
        let bad = Thread { major_d: 8.0, ..t };
        assert!(threads(&[bad], 0.0).is_empty());
    }
}
