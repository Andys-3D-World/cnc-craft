//! SCHATTIERTES 3D-BILD FÜR DEN STL-DIALOG – früher project() und rasterize() in src/stlPreview.ts (gelöscht); das Fenster
//! (src-ui/stlw.rs) ruft es direkt auf:
//! schräg von oben gesehen, eigener Tiefenpuffer (z-Buffer) in doppelter Auflösung, je Dreieck ein Grauton aus dem
//! Licht. Kein Sortieren: auch Millionen Dreiecke dauern nur Sekundenbruchteile. Das Verkleinern (glatte Kanten) macht
//! das Fenster. Zahlen wie im Fenster: Bildschirm-Lage und Tiefenpuffer als f32 (dort Float32Array).

use crate::gcodesim::hypot3;
use crate::jsmath::{cos, sin};
use crate::stlslice::{View, Welded};

/// Einpassung ins Bild (das Fenster zeichnet damit die roten Schnittlinien darüber)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub scale: f64,
    pub cx: f64,
    pub cy: f64,
    pub cu: f64,
    pub cv: f64,
    pub cw: f64,
}

const SS: usize = 2;

fn angles() -> (f64, f64, f64, f64) {
    let az = (-35.0 * std::f64::consts::PI) / 180.0; // Drehung um die Hochachse
    let el = (35.0 * std::f64::consts::PI) / 180.0; // Blick schräg von oben
    (cos(az), sin(az), cos(el), sin(el))
}

/// Bild w × h (Leinwand); Antwort: Einpassung und RGBA in doppelter Größe (2w × 2h)
pub fn shade(m: &Welded, vc: &View, w: usize, h: usize) -> (Fit, Vec<u8>) {
    let n = vc.u.len();
    let (mut min_u, mut max_u, mut min_v, mut max_v) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..n {
        if vc.u[i] < min_u {
            min_u = vc.u[i];
        }
        if vc.u[i] > max_u {
            max_u = vc.u[i];
        }
        if vc.v[i] < min_v {
            min_v = vc.v[i];
        }
        if vc.v[i] > max_v {
            max_v = vc.v[i];
        }
    }
    let (cu, cv, cw) = ((min_u + max_u) / 2.0, (min_v + max_v) / 2.0, (vc.min_w + vc.max_w) / 2.0);
    // Projektion
    let (ca, sa, ce, se) = angles();
    let (mut sx, mut sy, mut depth) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    for i in 0..n {
        let (u, v, ww) = (vc.u[i] - cu, vc.v[i] - cv, vc.w[i] - cw);
        let u1 = u * ca - v * sa;
        let v1 = u * sa + v * ca;
        sx[i] = u1;
        sy[i] = ww * ce + v1 * se; // nach oben auf dem Bildschirm
        depth[i] = -v1 * ce + ww * se; // größer = näher am Betrachter
    }
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..n {
        if sx[i] < min_x {
            min_x = sx[i];
        }
        if sx[i] > max_x {
            max_x = sx[i];
        }
        if sy[i] < min_y {
            min_y = sy[i];
        }
        if sy[i] > max_y {
            max_y = sy[i];
        }
    }
    let (wf, hf) = (w as f64, h as f64);
    let scale = 0.85 * (wf / (max_x - min_x).max(1e-6)).min(hf / (max_y - min_y).max(1e-6));
    let fit = Fit {
        scale,
        cx: wf / 2.0 - ((min_x + max_x) / 2.0) * scale,
        cy: hf / 2.0 + ((min_y + max_y) / 2.0) * scale,
        cu,
        cv,
        cw,
    };

    // Rastern
    let (bw, bh) = (w * SS, h * SS);
    let k = scale * SS as f64;
    let (ox, oy) = (fit.cx * SS as f64, fit.cy * SS as f64);
    let xs: Vec<f64> = sx.iter().map(|&s| (ox + s * k) as f32 as f64).collect();
    let ys: Vec<f64> = sy.iter().map(|&s| (oy - s * k) as f32 as f64).collect();
    let mut zbuf = vec![f32::NEG_INFINITY; bw * bh];
    let mut px = vec![0u8; bw * bh * 4];
    for p in px.chunks_exact_mut(4) {
        p.copy_from_slice(&[0x12, 0x12, 0x16, 0xff]); // #121216
    }
    if bw == 0 || bh == 0 {
        return (fit, px);
    }
    let (wmax, hmax) = ((bw - 1) as f64, (bh - 1) as f64);
    for t in m.tris.chunks_exact(3) {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        if a >= n || b >= n || c >= n {
            continue;
        }
        let (x0, y0, x1, y1, x2, y2) = (xs[a], ys[a], xs[b], ys[b], xs[c], ys[c]);
        // doppelte Fläche (Bildschirm); 0 = Dreieck von der Kante gesehen
        let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
        if area == 0.0 || area.is_nan() {
            continue;
        }
        let min_px = 0f64.max((x0.min(x1).min(x2) - 0.5).ceil());
        let max_px = wmax.min((x0.max(x1).max(x2) - 0.5).floor());
        let min_py = 0f64.max((y0.min(y1).min(y2) - 0.5).ceil());
        let max_py = hmax.min((y0.max(y1).max(y2) - 0.5).floor());
        if min_px > max_px || min_py > max_py {
            continue;
        }
        // Licht: Normale im Bildschirm-Raum
        let (ux, uy, uz) = (sx[b] - sx[a], sy[b] - sy[a], depth[b] - depth[a]);
        let (vx, vy, vz) = (sx[c] - sx[a], sy[c] - sy[a], depth[c] - depth[a]);
        let (nx, ny, nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
        let len = hypot3(nx, ny, nz);
        let len = if len == 0.0 || len.is_nan() { 1.0 } else { len };
        let light = ((nx * 0.35 + ny * 0.6 + nz * 0.72) / len).abs();
        let g = (60.0 + 150.0 * light).round();
        let col = [(g * 0.62).round() as u8, (g * 0.55).round() as u8, g as u8, 0xff];
        let inv = 1.0 / area;
        let (d0, d1, d2) = (depth[a], depth[b], depth[c]);
        for py in (min_py as usize)..=(max_py as usize) {
            let fy = py as f64 + 0.5;
            for pxi in (min_px as usize)..=(max_px as usize) {
                let fx = pxi as f64 + 0.5;
                // Schwerpunkt-Koordinaten: alle >= 0 -> Pixelmitte liegt im Dreieck
                let l1 = ((fx - x0) * (y2 - y0) - (x2 - x0) * (fy - y0)) * inv;
                let l2 = ((x1 - x0) * (fy - y0) - (fx - x0) * (y1 - y0)) * inv;
                let l0 = 1.0 - l1 - l2;
                if l0 < 0.0 || l1 < 0.0 || l2 < 0.0 {
                    continue;
                }
                let z = l0 * d0 + l1 * d1 + l2 * d2;
                let o = py * bw + pxi;
                if z > zbuf[o] as f64 {
                    zbuf[o] = z as f32;
                    px[o * 4..o * 4 + 4].copy_from_slice(&col);
                }
            }
        }
    }
    (fit, px)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stlslice::view_coords;

    fn cube() -> Welded {
        // Würfel 10 mm, 8 Ecken, 12 Dreiecke (außen gegen den Uhrzeigersinn)
        let x = vec![0., 10., 10., 0., 0., 10., 10., 0.];
        let y = vec![0., 0., 10., 10., 0., 0., 10., 10.];
        let z = vec![0., 0., 0., 0., 10., 10., 10., 10.];
        let tris = vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7,
        ];
        Welded { x, y, z, tris, ..Default::default() }
    }

    #[test]
    fn cube_fills_the_middle_and_leaves_the_corners_dark() {
        let m = cube();
        let vc = view_coords(&m, "top").unwrap();
        let (fit, px) = shade(&m, &vc, 100, 80);
        assert_eq!(px.len(), 200 * 160 * 4);
        assert_eq!((fit.cu, fit.cv, fit.cw), (5.0, 5.0, 5.0));
        // Ecke: Hintergrund; Mitte: Würfel in Bronze-Grau (Rot > Grün, Blau am hellsten)
        assert_eq!(&px[0..4], &[0x12, 0x12, 0x16, 0xff]);
        let mid = (80 * 200 + 100) * 4;
        let p = &px[mid..mid + 4];
        assert!(p[2] >= 60 && p[0] > p[1] && p[2] > p[0], "{p:?}");
        // Würfel passt mit Rand ins Bild: 85 % der knapperen Seite
        let inked = px.chunks_exact(4).filter(|p| p[0] != 0x12).count();
        assert!(inked > 200 * 160 / 6 && inked < 200 * 160 * 3 / 4, "{inked}");
    }

    #[test]
    fn nearer_face_wins_and_empty_mesh_is_background() {
        let m = cube();
        let vc = view_coords(&m, "front").unwrap();
        let (_, a) = shade(&m, &vc, 60, 60);
        // gleiche Dreiecke rückwärts: der Tiefenpuffer gibt dasselbe Bild (Reihenfolge egal, bis auf gleich tiefe Kanten)
        let mut r = cube();
        let t: Vec<u32> = r.tris.chunks_exact(3).rev().flatten().copied().collect();
        r.tris = t;
        let (_, b) = shade(&r, &vc, 60, 60);
        let diff = a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| p != q).count();
        assert!(diff < 60, "{diff}");
        let e = Welded {
            x: vec![],
            y: vec![],
            z: vec![],
            tris: vec![],
            ..Default::default()
        };
        let ve = view_coords(&e, "top").unwrap();
        let (_, px) = shade(&e, &ve, 4, 3);
        assert!(px.chunks_exact(4).all(|p| p == [0x12, 0x12, 0x16, 0xff]));
    }
}
