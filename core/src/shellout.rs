//! KÖRPER AUS DREIECKEN FÜR ANZEIGE UND DATEI (früher shellMeshes, shellBounds und stlBinary in src/view3d/solid.ts):
//! Normale je Dreieck, Größe aller Körper und die binäre STL-Datei. Die Dreiecke kommen als f64 herein, 9 Zahlen je
//! Dreieck (gegen den Uhrzeigersinn von außen gesehen).

use crate::gcodesim::{hypot3, mn, mx};

fn tri_normal(t: &[f64]) -> [f64; 3] {
    let (ux, uy, uz) = (t[3] - t[0], t[4] - t[1], t[5] - t[2]);
    let (vx, vy, vz) = (t[6] - t[0], t[7] - t[1], t[8] - t[2]);
    let (nx, ny, nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
    let l = hypot3(nx, ny, nz);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [nx / l, ny / l, nz / l]
}

/// Normale je Ecke (für den Betrachter, als f32)
pub fn normals(tris: &[f64]) -> Vec<f32> {
    let mut out = Vec::with_capacity(tris.len());
    for t in tris.chunks_exact(9) {
        let n = tri_normal(t);
        for _ in 0..3 {
            out.extend(n.iter().map(|v| *v as f32));
        }
    }
    out
}

/// Größe aller Dreiecke [x0, y0, z0, x1, y1, z1]; None = keine
pub fn bounds(tris: &[f64]) -> Option<[f64; 6]> {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in tris.chunks_exact(3) {
        for k in 0..3 {
            lo[k] = mn(lo[k], p[k]);
            hi[k] = mx(hi[k], p[k]);
        }
    }
    lo[0].is_finite().then_some([lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]])
}

/// Binäres STL: 80 Byte Kopf, Anzahl, je Dreieck Normale + 3 Ecken (f32) + 2 Byte
pub fn stl(tris: &[f64], header: &str) -> Vec<u8> {
    let n = tris.len() / 9;
    let mut out = vec![0u8; 80];
    for (i, u) in header.encode_utf16().take(80).enumerate() {
        out[i] = (u & 0x7f) as u8;
    }
    out.reserve(4 + n * 50);
    out.extend((n as u32).to_le_bytes());
    for t in tris.chunks_exact(9) {
        for v in tri_normal(t).iter().chain(t) {
            out.extend((*v as f32).to_le_bytes());
        }
        out.extend([0, 0]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_triangle_worked_by_hand() {
        // in der Ebene z = 2, gegen den Uhrzeigersinn: Normale nach oben
        let t = [0.0, 0.0, 2.0, 4.0, 0.0, 2.0, 0.0, 3.0, 2.0];
        assert_eq!(normals(&t), [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
        assert_eq!(bounds(&t), Some([0.0, 0.0, 2.0, 4.0, 3.0, 2.0]));
        assert_eq!(bounds(&[]), None);
        let s = stl(&t, "Test");
        assert_eq!(s.len(), 84 + 50);
        assert_eq!((&s[..5], &s[80..84]), (&b"Test\0"[..], &[1u8, 0, 0, 0][..]));
        let f = |i: usize| f32::from_le_bytes(s[84 + i * 4..88 + i * 4].try_into().unwrap());
        assert_eq!([f(0), f(1), f(2), f(3), f(4), f(5), f(6)], [0.0, 0.0, 1.0, 0.0, 0.0, 2.0, 4.0]);
        // Dreieck ohne Fläche: keine Normale, aber auch kein NaN
        assert_eq!(normals(&[1.0; 9]), [0.0f32; 9]);
    }
}
