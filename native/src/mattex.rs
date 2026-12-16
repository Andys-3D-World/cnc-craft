//! OBERFLÄCHEN DER MATERIALIEN FÜR DIE 3D-ANSICHTEN – feine, nahtlos wiederholbare Kacheln aus Rauschen gerechnet:
//! Holz mit Jahresringen, Fasern und Poren, Kork aus Körnern, gebürstetes und gewalztes Metall, Granit, Leder …
//! Eine Kachel ist 2048 × 2048 Punkte = 200 mm (0,1 mm je Punkt); rgb = Farbe, a = Höhe der Oberfläche (0,5 = eben) für
//! das Licht. Im Mittel hat jede Kachel genau die Grundfarbe des Materials (src-wasm/mattable.rs), damit Farben und
//! gefräste Stellen stimmen. Nur Anzeige – nichts geht an die Maschine.
use crate::matlook::MatInfo;

/// Punkte je Seite
pub const SIDE: usize = 2048;
/// Seite der Kachel in mm
#[allow(dead_code)]
pub const MM: f64 = 200.0;

/// Licht-Verhalten einer Materialart: Metall (0…1), Rauheit (0 = Spiegel, 1 = matt), Höhe der Oberfläche (mm)
pub fn surface(kind: &str) -> [f32; 3] {
    match kind {
        "wood" | "plywood" => [0.0, 0.62, 0.05],
        "mdf" => [0.0, 0.88, 0.02],
        "cork" => [0.0, 0.95, 0.12],
        "acrylic" => [0.0, 0.06, 0.0],
        "laminate" => [0.0, 0.3, 0.004],
        "plastic" => [0.0, 0.4, 0.006],
        "foam" => [0.0, 0.95, 0.06],
        "brushed" => [1.0, 0.34, 0.008],
        "anodized" => [0.65, 0.5, 0.006],
        "metal" => [0.8, 0.5, 0.014],
        "pcb" => [0.9, 0.36, 0.004],
        "leather" => [0.0, 0.55, 0.22],
        "slate" => [0.0, 0.78, 0.14],
        "stone" => [0.0, 0.2, 0.0],
        "card" => [0.0, 0.95, 0.03],
        _ => [0.0, 0.6, 0.0],
    }
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.0
}

/// weiches Rauschen 0…1 an (u, v) in 0…1, nahtlos, mit px × py Rasterfeldern
fn noise(u: f32, v: f32, px: i32, py: i32, seed: u32) -> f32 {
    let (x, y) = (u * px as f32, v * py as f32);
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (x0, y0) = ((xi as i32).rem_euclid(px), (yi as i32).rem_euclid(py));
    let (x1, y1) = ((x0 + 1) % px, (y0 + 1) % py);
    let a = hash(x0, y0, seed) * (1.0 - sx) + hash(x1, y0, seed) * sx;
    let b = hash(x0, y1, seed) * (1.0 - sx) + hash(x1, y1, seed) * sx;
    a * (1.0 - sy) + b * sy
}

/// mehrere Lagen Rauschen, −1…1 um 0
fn fbm(u: f32, v: f32, px: i32, py: i32, oct: u32, seed: u32) -> f32 {
    let (mut s, mut a, mut t) = (0.0, 1.0, 0.0);
    for o in 0..oct {
        s += a * (noise(u, v, px << o, py << o, seed + o * 17) * 2.0 - 1.0);
        t += a;
        a *= 0.5;
    }
    s / t
}

/// Körner: Abstand zum nächsten und zweitnächsten Kern (in Feldern) und Zufallszahl des Korns
fn grains(u: f32, v: f32, px: i32, py: i32, seed: u32) -> (f32, f32, f32) {
    let (x, y) = (u * px as f32, v * py as f32);
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (mut d1, mut d2, mut id) = (9.0f32, 9.0f32, 0.0);
    for j in -1..=1 {
        for i in -1..=1 {
            let (cx, cy) = ((xi + i).rem_euclid(px), (yi + j).rem_euclid(py));
            let (ox, oy) = (hash(cx, cy, seed), hash(cx, cy, seed + 1));
            let d = ((xi + i) as f32 + ox - x).hypot((yi + j) as f32 + oy - y);
            if d < d1 {
                d2 = d1;
                d1 = d;
                id = hash(cx, cy, seed + 2);
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1, d2, id)
}

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Holzart: Jahresringe je 200 mm, Verwerfung, Stärke der Ringe, der Fasern und der Poren
struct Wood {
    rings: i32,
    warp: f32,
    ring: f32,
    fibre: f32,
    pore: f32,
}

fn wood_of(id: &str) -> Wood {
    match id {
        "beech" => Wood { rings: 22, warp: 1.6, ring: 0.1, fibre: 0.07, pore: 0.16 },
        "oak" => Wood { rings: 26, warp: 2.6, ring: 0.17, fibre: 0.12, pore: 0.26 },
        "walnut" => Wood { rings: 18, warp: 3.2, ring: 0.2, fibre: 0.13, pore: 0.24 },
        "plywood" => Wood { rings: 11, warp: 2.4, ring: 0.085, fibre: 0.07, pore: 0.05 },
        _ => Wood { rings: 15, warp: 1.8, ring: 0.085, fibre: 0.06, pore: 0.04 },
    }
}

/// Faktor je Farbe und Höhe (um 0) an einer Stelle der Kachel
fn texel(id: &str, kind: &str, u: f32, v: f32) -> ([f32; 3], f32) {
    let g = |t: f32| [t; 3];
    match kind {
        "wood" | "plywood" => {
            let w = wood_of(id);
            // Ringe laufen entlang x; die Verwerfung macht Bögen und Fladern daraus
            let at = v * w.rings as f32 + w.warp * fbm(u, v, 2, 3, 3, 11) + 0.35 * fbm(u, v, 5, 24, 2, 23);
            let n = at.floor();
            let r = at - n;
            let own = hash((n as i32).rem_euclid(w.rings), 5, 31);
            let late = step(0.2, 0.82, r) * (1.0 - step(0.84, 1.0, r));
            let fibre = fbm(u, v, 12, 620, 2, 41);
            let band = fbm(u, v, 2, 34, 2, 53);
            let p = noise(u, v, 46, 900, 61);
            let pore = step(0.7, 0.9, p) * (0.35 + 0.65 * (1.0 - late)) * w.pore;
            let t = 1.0 - w.ring * late * (0.45 + 0.55 * own) + w.fibre * fibre + 0.5 * w.ring * band - pore;
            let t = t.max(0.15);
            ([t, t.powf(1.1), t.powf(1.25)], 0.5 * fibre - 2.2 * pore - 0.25 * late)
        }
        "mdf" => {
            let a = fbm(u, v, 420, 420, 2, 3) * 0.08 + fbm(u, v, 60, 60, 2, 9) * 0.035;
            let s = step(0.86, 0.97, noise(u, v, 300, 520, 19));
            let t = 1.0 + a - 0.16 * s;
            ([t, t, t], a * 4.0)
        }
        "cork" => {
            let (wu, wv) = (u + 0.004 * fbm(u, v, 40, 40, 2, 5), v + 0.004 * fbm(u, v, 40, 40, 2, 6));
            let (d1, d2, id) = grains(wu.rem_euclid(1.0), wv.rem_euclid(1.0), 120, 120, 7);
            let gap = 1.0 - step(0.02, 0.2, d2 - d1);
            let dark = if id > 0.86 { 0.34 } else { 0.0 };
            let t = 1.0 + (id - 0.5) * 0.2 - 0.08 * gap - dark + 0.07 * fbm(u, v, 260, 260, 2, 13);
            ([t, t.max(0.05).powf(1.12), t.max(0.05).powf(1.25)], -gap + 0.3 * (id - 0.5))
        }
        "stone" => {
            let (_, _, a) = grains(u, v, 260, 260, 3);
            let (d1, d2, b) = grains(u, v, 150, 150, 21);
            let base = 0.78 + 0.5 * a;
            let t = if b > 0.74 { 1.45 + 0.3 * a } else if b < 0.24 { 0.5 } else { base };
            let edge = step(0.0, 0.16, d2 - d1 + 0.04 - 0.02 * d1);
            let t = base + (t - base) * edge + 0.12 * fbm(u, v, 500, 500, 2, 33);
            ([t, t * 0.995, t * 0.985], 0.0)
        }
        "foam" => {
            let (d1, _, id) = grains(u, v, 330, 330, 9);
            let pit = 1.0 - step(0.1, 0.55, d1);
            (g(1.0 - 0.05 * pit + 0.03 * (id - 0.5)), -pit)
        }
        "acrylic" => (g(1.0), 0.0),
        "plastic" | "laminate" => {
            let a = fbm(u, v, 300, 300, 2, 4);
            (g(1.0 + 0.012 * a), a)
        }
        "brushed" => {
            // lange, feine Schleifspuren entlang x
            let a = 0.6 * fbm(u, v, 3, 900, 1, 5) + 0.45 * fbm(u, v, 9, 400, 2, 15) + 0.25 * fbm(u, v, 2, 90, 2, 25);
            (g(1.0 + 0.075 * a), a)
        }
        "anodized" => {
            let a = fbm(u, v, 520, 520, 1, 5) * 0.6 + fbm(u, v, 14, 700, 1, 8) * 0.5;
            (g(1.0 + 0.035 * a), a)
        }
        "metal" => {
            // Walzblech: Zunder in Wolken, feines Korn, schwache Walzspuren, einzelne Kratzer
            let cloud = fbm(u, v, 5, 8, 5, 5);
            let fine = fbm(u, v, 420, 420, 2, 15);
            let roll = fbm(u, v, 4, 260, 2, 25);
            let sc = noise(u + 0.02 * v, v, 7, 640, 35);
            let scratch = step(0.93, 0.985, sc);
            let blue = fbm(u, v, 7, 5, 3, 45);
            let t = 1.0 + 0.085 * cloud + 0.05 * fine + 0.04 * roll + 0.16 * scratch;
            ([t * (1.0 - 0.02 * blue), t, t * (1.0 + 0.035 * blue)], 0.6 * fine + 0.35 * roll - 1.2 * scratch)
        }
        "pcb" => {
            let a = fbm(u, v, 6, 700, 2, 5) * 0.5 + fbm(u, v, 300, 300, 2, 9) * 0.4;
            (g(1.0 + 0.045 * a), a)
        }
        "leather" => {
            let (d1, d2, id) = grains(u, v, 150, 150, 7);
            let crease = 1.0 - step(0.0, 0.26, d2 - d1);
            let t = 1.0 - 0.3 * crease + 0.08 * (id - 0.5) + 0.12 * fbm(u, v, 6, 6, 3, 17);
            ([t, t.max(0.05).powf(1.08), t.max(0.05).powf(1.15)], 0.5 - crease - 0.5 * d1)
        }
        "slate" => {
            let a = fbm(u, v, 4, 9, 6, 7);
            let b = fbm(u, v, 90, 130, 3, 17);
            let ridge = 1.0 - (fbm(u, v, 3, 12, 4, 27)).abs() * 2.0;
            (g(1.0 + 0.16 * a + 0.12 * b + 0.12 * ridge), a + 0.5 * b + 0.8 * ridge)
        }
        "card" => {
            let f = fbm(u, v, 160, 420, 2, 5) * 0.06 + fbm(u, v, 30, 30, 3, 15) * 0.05;
            let speck = step(0.9, 0.97, noise(u, v, 260, 420, 25));
            // leichte Wellen der Wellpappe
            let wave = (v * 32.0 * std::f32::consts::TAU).sin();
            (g(1.0 + f - 0.14 * speck + 0.012 * wave), 0.5 * wave + f * 4.0)
        }
        _ => (g(1.0 + 0.03 * fbm(u, v, 6, 6, 3, 5)), 0.0),
    }
}

/// Kachel RGBA (a = Höhe), Seite `side`; auf mehrere Kerne verteilt
pub fn tile(id: &str, kind: &str, base: [f64; 3], side: usize) -> Vec<u8> {
    let rows = side.div_ceil(std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16));
    let mut raw = vec![[0f32; 4]; side * side];
    std::thread::scope(|s| {
        for (b, part) in raw.chunks_mut(rows * side).enumerate() {
            s.spawn(move || {
                for (k, q) in part.iter_mut().enumerate() {
                    let (x, y) = (k % side, b * rows + k / side);
                    let (c, h) = texel(id, kind, (x as f32 + 0.5) / side as f32, (y as f32 + 0.5) / side as f32);
                    *q = [c[0], c[1], c[2], h];
                }
            });
        }
    });
    let mut sum = [0f64; 4];
    for q in &raw {
        for k in 0..4 {
            sum[k] += q[k] as f64;
        }
    }
    let mean = sum.map(|v| v / raw.len() as f64);
    let k: [f32; 3] = std::array::from_fn(|c| (base[c] / mean[c].max(1e-6)) as f32);
    let mut out = Vec::with_capacity(raw.len() * 4);
    for q in &raw {
        for c in 0..3 {
            out.push((q[c] * k[c]).round().clamp(0.0, 255.0) as u8);
        }
        out.push((127.5 + (q[3] - mean[3] as f32) * 64.0).round().clamp(0.0, 255.0) as u8);
    }
    out
}

/// Kachel eines Materials in voller Größe
pub fn tile_of(m: &MatInfo) -> Vec<u8> {
    tile(&m.id, &m.kind, m.base, SIDE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// jedes Material: Mittel = Grundfarbe, Ränder passen zusammen (keine Naht), gleiche Kachel bei jedem Aufruf
    #[test]
    fn tiles_keep_the_base_color_and_have_no_seam() {
        let n = 512;
        let mut k = 0;
        while let Some(m) = crate::matlook::mat_at(k) {
            k += 1;
            let t = tile(&m.id, &m.kind, m.base, n);
            for c in 0..3 {
                let mean = t.chunks_exact(4).map(|p| p[c] as f64).sum::<f64>() / (n * n) as f64;
                assert!((mean - m.base[c]).abs() < 4.0, "{} {c}: {mean} {}", m.id, m.base[c]);
            }
            // Sprung über den Rand nicht größer als zwischen zwei Nachbarn mitten im Bild
            let at = |x: usize, y: usize| t[(y * n + x) * 4 + 1] as f64;
            let jump = |a: usize, b: usize| (0..n).map(|y| (at(a, y) - at(b, y)).abs()).sum::<f64>() / n as f64;
            let jump_y = |a: usize, b: usize| (0..n).map(|x| (at(x, a) - at(x, b)).abs()).sum::<f64>() / n as f64;
            let inner = (0..8).map(|i| jump(i * 60 + 7, i * 60 + 8)).fold(0.0, f64::max);
            let inner_y = (0..8).map(|i| jump_y(i * 60 + 7, i * 60 + 8)).fold(0.0, f64::max);
            assert!(jump(n - 1, 0) <= inner * 1.8 + 1.0, "{}: x {} {inner}", m.id, jump(n - 1, 0));
            assert!(jump_y(n - 1, 0) <= inner_y * 1.8 + 1.0, "{}: y {} {inner_y}", m.id, jump_y(n - 1, 0));
            assert_eq!(t, tile(&m.id, &m.kind, m.base, n), "{}", m.id);
            let s = surface(&m.kind);
            assert!((0.0..=1.0).contains(&s[0]) && (0.04..=1.0).contains(&s[1]), "{}", m.id);
        }
        assert!(k > 20);
    }
}
