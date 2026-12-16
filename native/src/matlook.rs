//! MATERIAL-AUSSEHEN DER 3D-ANSICHTEN IM PROBESTÜCK – die reinen Rechnungen (ohne Grafikkarte) für mesh3d.rs:
//! - Material-Kachel 512 × 512 (= 200 mm) wie tile_pixels in src-ui/mattile.rs (dort mit Math.sin des Fensters, hier
//!   f64::sin – höchstens ein Bit Unterschied in einzelnen Bildpunkten; nur Anzeige), dazu die Mipmap-Stufen,
//! - Angaben je Netz (Look) wie lookJson in src/view3d/look.ts (Kernfarbe, Sperrholz-Lagen, dunkler nach Tiefe, Glanz),
//! - Ecken-Normalen (weich innerhalb eines Knickwinkels, Kanten bleiben scharf),
//! - Maserungs-Koordinaten (mm) je Ecke: flach x/y, auf dem runden Teil abgewickelt (ohne Sprung an der Naht),
//! - Hilfen für die Kamera: Tiefenbereich, Drehung des Teils (Spin) als Matrix, Fingerabdruck der Netze.
//! Nur Anzeige – nichts geht an die Maschine.
use serde_json::Value;

pub type V = [f64; 3];
pub type T = [V; 3];

/// Kachel: Punkte je Seite (200 mm)
#[cfg(test)]
pub const TILE: usize = 512;
/// Rasterweite der Flecken (Kork, Granit)
#[cfg(test)]
const G: usize = 128;
#[cfg(test)]
const M31: f64 = 2147483647.0;

/// wie das Schreiben in ein Uint8ClampedArray: begrenzen, bei genau ,5 zur geraden Zahl runden, NaN = 0
#[cfg(test)]
fn clamp_u8(v: f64) -> u8 {
    if v.is_nan() {
        return 0;
    }
    v.clamp(0.0, 255.0).round_ties_even() as u8
}

/// Bildpunkte der Kachel (RGBA, Zeile 0 = oben) für Kennung, Art und Grundfarbe (tile_pixels in src-ui/mattile.rs)
#[cfg(test)]
pub fn tile_pixels(id: &str, kind: &str, base: [f64; 3]) -> Vec<u8> {
    let n = TILE;
    let nf = n as f64;
    let wave = |x: f64, y: f64, fx: f64, fy: f64, ph: f64| (((x * fx + y * fy) / nf) * 2.0 * std::f64::consts::PI + ph).sin();
    let mut seed = 0.0f64;
    for ch in id.encode_utf16() {
        seed = (seed * 31.0 + ch as f64) % M31;
    }
    if seed == 0.0 {
        seed = 9973.0;
    }
    let mut rnd = || {
        seed = (seed * 16807.0) % M31;
        seed / M31
    };
    let mut rows = vec![0f32; n];
    for r in rows.iter_mut() {
        *r = (rnd() - 0.5) as f32;
    }
    let mut streak = vec![0f32; n];
    for y in 0..n {
        streak[y] = (0.5 * rows[y] as f64 + 0.25 * rows[(y + 1) % n] as f64 + 0.25 * rows[(y + n - 1) % n] as f64) as f32;
    }
    let mut blob = vec![0f32; G * G];
    for b in blob.iter_mut() {
        *b = rnd() as f32;
    }
    let blob_at = |x: usize, y: usize| blob[((y >> 2) % G) * G + ((x >> 2) % G)] as f64;
    let mut out = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (xf, yf) = (x as f64, y as f64);
            let v: f64 = match kind {
                "wood" | "plywood" => {
                    let ring = wave(xf, yf, 0.0, 22.0, 0.9 * wave(xf, yf, 2.0, 1.0, 0.0) + 0.35 * wave(xf, yf, 5.0, 3.0, 1.0));
                    let v = 0.28 * ring * ring.abs() + 0.18 * wave(xf, yf, 1.0, 40.0, 0.5) + 0.06 * (rnd() - 0.5);
                    if kind == "plywood" {
                        v * 0.7
                    } else {
                        v
                    }
                }
                "mdf" => 0.035 * wave(xf, yf, 2.0, 3.0, 0.4) + 0.07 * (rnd() - 0.5),
                "cork" => {
                    let b = blob_at(x, y);
                    (if b > 0.85 {
                        -0.22
                    } else if b < 0.12 {
                        0.12
                    } else {
                        0.0
                    }) + 0.16 * (rnd() - 0.5)
                }
                "stone" => {
                    let b = blob_at(x, y);
                    (if b > 0.8 {
                        0.55
                    } else if b < 0.18 {
                        -0.35
                    } else {
                        0.0
                    }) + 0.2 * (rnd() - 0.5)
                }
                "foam" => 0.05 * wave(xf, yf, 23.0, 37.0, 0.0) * wave(xf, yf, 41.0, 19.0, 2.0) + 0.06 * (rnd() - 0.5),
                "plastic" | "laminate" => 0.02 * wave(xf, yf, 1.0, 2.0, 0.3) + 0.02 * (rnd() - 0.5),
                "brushed" => 0.11 * streak[y] as f64 + 0.03 * (rnd() - 0.5) + 0.03 * wave(xf, yf, 2.0, 1.0, 0.7),
                "anodized" => 0.035 * streak[y] as f64 + 0.035 * (rnd() - 0.5),
                "pcb" => 0.05 * wave(xf, yf, 3.0, 2.0, 0.2) + 0.04 * (rnd() - 0.5),
                "leather" => 0.22 * wave(xf, yf, 31.0, 17.0, 0.0) * wave(xf, yf, 13.0, 29.0, 1.0) + 0.18 * (rnd() - 0.5),
                "slate" => 0.16 * wave(xf, yf, 3.0, 1.0, 0.0) + 0.1 * wave(xf, yf, 1.0, 7.0, 2.0) + 0.12 * (rnd() - 0.5),
                "card" => 0.08 * wave(xf, yf, 0.0, 64.0, 0.0) + 0.14 * (rnd() - 0.5),
                "metal" => 0.07 * wave(xf, yf, 3.0, 2.0, 0.0) * wave(xf, yf, 1.0, 4.0, 1.3) + 0.05 * (rnd() - 0.5),
                _ => 0.05 * wave(xf, yf, 1.0, 1.0, 0.8),
            };
            let k = (y * n + x) * 4;
            for ch in 0..3 {
                out[k + ch] = clamp_u8(base[ch] * (1.0 + v));
            }
            out[k + 3] = 255;
        }
    }
    out
}

/// Mipmap-Stufen einer quadratischen RGBA-Kachel (Seite = Zweierpotenz): je Stufe 2 × 2 Punkte gemittelt (wie
/// generateMipmap in WebGL). Antwort: (Seite, Bildpunkte) ab der vollen Größe bis 1 × 1
pub fn mips(px: &[u8], side: usize) -> Vec<(usize, Vec<u8>)> {
    let mut out = vec![(side, px.to_vec())];
    while out.last().is_some_and(|l| l.0 > 1) {
        let (s, prev) = out.last().unwrap();
        let (s, h) = (*s, *s / 2);
        let mut next = vec![0u8; h * h * 4];
        for y in 0..h {
            for x in 0..h {
                for c in 0..4 {
                    let at = |xx: usize, yy: usize| prev[(yy * s + xx) * 4 + c] as u32;
                    let sum = at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1);
                    next[(y * h + x) * 4 + c] = ((sum + 2) / 4) as u8;
                }
            }
        }
        out.push((h, next));
    }
    out
}

/// Mipmap-Stufen eines beliebig großen RGBA-Bilds: (Breite, Höhe, Bildpunkte) bis 1 × 1
pub fn mips_any(px: &[u8], w: usize, h: usize) -> Vec<(usize, usize, Vec<u8>)> {
    let mut out: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    let (mut w, mut h) = (w, h);
    while w > 1 || h > 1 {
        let prev: &[u8] = out.last().map_or(px, |l| &l.2);
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = Vec::with_capacity(nw * nh * 4);
        for y in 0..nh {
            let (y0, y1) = ((2 * y).min(h - 1) * w, (2 * y + 1).min(h - 1) * w);
            for x in 0..nw {
                let (x0, x1) = ((2 * x).min(w - 1), (2 * x + 1).min(w - 1));
                for c in 0..4 {
                    let s = prev[(y0 + x0) * 4 + c] as u32 + prev[(y0 + x1) * 4 + c] as u32 + prev[(y1 + x0) * 4 + c] as u32 + prev[(y1 + x1) * 4 + c] as u32;
                    next.push(((s + 2) / 4) as u8);
                }
            }
        }
        out.push((nw, nh, next));
        (w, h) = (nw, nh);
    }
    out
}

/// Material aus mattable.rs (Index in der Liste = Nummer der Kachel)
#[derive(Clone, Debug, PartialEq)]
pub struct MatInfo {
    pub index: usize,
    pub id: String,
    pub kind: String,
    pub base: [f64; 3],
    pub burn: [f64; 3],
    pub core: Option<[f64; 3]>,
    pub layers: Option<[f64; 3]>,
    pub gloss: Option<f64>,
}

fn rgb_of(m: &Value, k: &str) -> Option<[f64; 3]> {
    let a = m.get(k)?.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

/// Material nach Kennung; unbekannt = das erste der Liste (Birke) wie mat_of in view3dwin.rs
pub fn mat_info(id: &str) -> Option<MatInfo> {
    let t = crate::mattable::table();
    let list = t.as_array()?;
    let index = list.iter().position(|m| m["id"] == id).unwrap_or(0);
    mat_at(index)
}

/// Material nach Nummer in der Liste
pub fn mat_at(index: usize) -> Option<MatInfo> {
    let t = crate::mattable::table();
    let m = t.as_array()?.get(index)?;
    Some(MatInfo {
        index,
        id: m["id"].as_str().unwrap_or("").into(),
        kind: m["kind"].as_str().unwrap_or("").into(),
        base: rgb_of(m, "base").unwrap_or([200.0; 3]),
        burn: rgb_of(m, "burn").unwrap_or([60.0, 40.0, 30.0]),
        core: rgb_of(m, "core"),
        layers: rgb_of(m, "layers"),
        gloss: m.get("gloss").and_then(Value::as_f64),
    })
}

/// Holz-artig (isWoody in materialView.ts): gefräste Stellen deutlich dunkler
pub fn is_woody(kind: &str) -> bool {
    ["wood", "plywood", "mdf", "cork", "card", "leather"].contains(&kind)
}

/// Kachel eines Materials
#[cfg(test)]
pub fn tile_of(m: &MatInfo) -> Vec<u8> {
    tile_pixels(&m.id, &m.kind, m.base)
}

/// Aussehen eines Netzes (Look in src-ui/look.rs, Werte wie lookJson in look.ts)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Nummer des Materials (= Kachel)
    pub mat: usize,
    pub base: [f32; 3],
    pub core: [f32; 3],
    pub layers: [f32; 3],
    /// Sperrholz: Lagendicke (mm), 0 = keins
    pub ply: f32,
    pub darken: f32,
    pub gloss: f32,
    /// Oberkante (z); bei der Drehachse zählt `cyl`
    pub top: f32,
    /// so tief ist „ganz dunkel“
    pub deep: f32,
    /// 0 = nach Höhe, 1 = Schnittfläche/Seite, 2 = Oberfläche
    pub kind: f32,
    /// Drehachse (entlang x): Radius des Rohteils, Höhe = Abstand von der Achse; 0 = flach
    pub cyl: f32,
    /// Maserung auf dem runden Teil abwickeln (Radius, Achse entlang x); 0 = x/y nehmen
    pub round: f32,
    /// Metall (0…1), Rauheit, Höhe der Oberfläche in mm (mattex.rs)
    pub surf: [f32; 3],
    /// Brandfarbe (Laser) bzw. Farbe der Schnittfläche
    pub burn: [f32; 3],
    /// 1 = auch innen Metall (Leiterplatte: nur die Kupferschicht)
    pub core_metal: f32,
    /// wie stark die Schnittfläche beim Laser verkohlt (0…1)
    pub char_: f32,
    /// Karte über die Platte (cutfield.rs): x0, y0, 1/Breite, 1/Höhe und Art (0 keine, 1 Fräse, 2 Laser, 3 Plasma)
    pub map: [f32; 4],
    pub map_kind: f32,
}

/// Look wie lookJson: kind 0/1/2, top/deep/cyl wie in look.ts (fehlt = 0/1/0); `round` = Abwickel-Radius (uvmm der App)
pub fn look(id: &str, kind: u8, top: f64, deep: f64, cyl: f64, round: f64) -> Option<Look> {
    let m = mat_info(id)?;
    let f = |c: [f64; 3]| c.map(|v| (v / 255.0) as f32);
    Some(Look {
        mat: m.index,
        base: f(m.base),
        core: f(m.core.unwrap_or(m.base)),
        layers: f(m.layers.unwrap_or(m.base)),
        ply: if m.kind == "plywood" { 1.5 } else { 0.0 },
        darken: if m.core.is_some() && !is_woody(&m.kind) { 0.15 } else { 1.0 },
        gloss: m.gloss.unwrap_or(0.0) as f32,
        top: top as f32,
        deep: deep as f32,
        kind: kind as f32,
        cyl: cyl as f32,
        round: round as f32,
        surf: crate::mattex::surface(&m.kind),
        burn: f(m.burn),
        core_metal: if ["brushed", "anodized", "metal"].contains(&m.kind.as_str()) { 1.0 } else { 0.0 },
        char_: if is_woody(&m.kind) { 0.88 } else if ["acrylic", "plastic", "foam"].contains(&m.kind.as_str()) { 0.12 } else { 0.6 },
        map: [0.0; 4],
        map_kind: 0.0,
    })
}

/// Werkstoff der Drehbank → Material der 3D-Ansichten (LOOK_MAT in latheView.ts)
pub fn lathe_mat(material: &str) -> &'static str {
    match material {
        "alu" => "aluRaw",
        "brass" => "brass",
        "stainless" => "stainless",
        "plastic" => "pom",
        _ => "steel",
    }
}

fn unit(v: V) -> V {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-12 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// Flächen-Normale (nicht auf Länge 1: Länge = doppelte Fläche)
fn face(t: &T) -> V {
    let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
    let v = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
}

/// Ecken-Normalen (3 je Dreieck): Flächen, die einen Punkt teilen und höchstens `crease_deg` gegeneinander geneigt
/// sind, werden nach Fläche gemittelt; an schärferen Kanten bleibt jede Fläche flach. Rückseiten (Normale fast
/// entgegengesetzt) zählen wie gleich gerichtet, weil beide Seiten beleuchtet werden.
pub fn vertex_normals(tris: &[T], crease_deg: f64) -> Vec<[f32; 3]> {
    use std::collections::HashMap;
    let fns: Vec<V> = tris.iter().map(face).collect();
    let units: Vec<V> = fns.iter().map(|n| unit(*n)).collect();
    let key = |p: &V| [(p[0] as f32).to_bits(), (p[1] as f32).to_bits(), (p[2] as f32).to_bits()];
    let mut at: HashMap<[u32; 3], Vec<u32>> = HashMap::with_capacity(tris.len() * 3 / 2);
    for (i, t) in tris.iter().enumerate() {
        for p in t {
            at.entry(key(p)).or_default().push(i as u32);
        }
    }
    let lim = crease_deg.to_radians().cos();
    let mut out = Vec::with_capacity(tris.len() * 3);
    for (i, t) in tris.iter().enumerate() {
        let me = units[i];
        for p in t {
            let mut s = [0.0; 3];
            for &j in &at[&key(p)] {
                let o = units[j as usize];
                let d = me[0] * o[0] + me[1] * o[1] + me[2] * o[2];
                if d.abs() >= lim {
                    let w = fns[j as usize];
                    let sg = if d < 0.0 { -1.0 } else { 1.0 };
                    for k in 0..3 {
                        s[k] += w[k] * sg;
                    }
                }
            }
            let n = if s.iter().all(|v| v.abs() < 1e-18) { me } else { unit(s) };
            out.push([n[0] as f32, n[1] as f32, n[2] as f32]);
        }
    }
    out
}

/// Maserungs-Koordinaten (mm) der drei Ecken: flach (round = 0) x/y; auf dem runden Teil (Achse x) entlang x und der
/// Bogen um die Achse (Winkel atan2(z, −y) wie die Zeichnung auf dem Mantel in view3dwin.rs). Die Winkel eines Dreiecks
/// werden zur ersten Ecke hin um ganze Umdrehungen verschoben, damit an der Naht kein Dreieck die ganze Kachel zeigt.
pub fn grain_uv(t: &T, round: f64) -> [[f32; 2]; 3] {
    if round <= 0.0 {
        return t.map(|p| [p[0] as f32, p[1] as f32]);
    }
    let tau = std::f64::consts::TAU;
    let a0 = t[0][2].atan2(-t[0][1]);
    t.map(|p| {
        let mut a = p[2].atan2(-p[1]);
        while a - a0 > std::f64::consts::PI {
            a -= tau;
        }
        while a0 - a > std::f64::consts::PI {
            a += tau;
        }
        [p[0] as f32, (a * round) as f32]
    })
}

/// Halbmesser der Kugel um `c`, in der alles liegt (für den Tiefenbereich der Grafikkarte; nie 0)
pub fn depth_radius(bounds: Option<[f64; 6]>, c: [f32; 3]) -> f32 {
    let Some(b) = bounds.filter(|b| b.iter().all(|v| v.is_finite())) else { return 1.0 };
    let mut r = 0f64;
    for x in [b[0], b[3]] {
        for y in [b[1], b[4]] {
            for z in [b[2], b[5]] {
                let d = [x - c[0] as f64, y - c[1] as f64, z - c[2] as f64];
                r = r.max((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt());
            }
        }
    }
    (r * 1.02 + 1.0) as f32
}

/// Tiefe für die Grafikkarte (0 = vorn, 1 = hinten) – dieselbe Rechnung wie im Shader von mesh3d.rs: Abstand entlang
/// der Blickrichtung `eye` (zum Betrachter) von `c`, auf ±r verteilt
#[cfg(test)]
pub fn ndc_depth(p: [f32; 3], c: [f32; 3], eye: [f32; 3], r: f32) -> f32 {
    let e = (p[0] - c[0]) * eye[0] + (p[1] - c[1]) * eye[1] + (p[2] - c[2]) * eye[2];
    0.5 - e / (2.0 * r)
}

/// Lage-Änderung (z. B. Spin der Drehachse) als 3 × 4-Matrix (Zeilen: x, y, z; letzte Spalte = Verschiebung)
pub fn affine(f: impl Fn([f32; 3]) -> [f32; 3]) -> [[f32; 4]; 3] {
    let o = f([0.0; 3]);
    let ex = f([1.0, 0.0, 0.0]);
    let ey = f([0.0, 1.0, 0.0]);
    let ez = f([0.0, 0.0, 1.0]);
    std::array::from_fn(|r| [ex[r] - o[r], ey[r] - o[r], ez[r] - o[r], o[r]])
}

/// keine Änderung
pub const IDENTITY: [[f32; 4]; 3] = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];

/// Fingerabdruck von Netzen (alle Zahlen): ändert sich ein Punkt oder die Anzahl, ändert er sich auch
/// Läuft bei jedem Bild über das ganze Netz: je Zahl eines Dreiecks eine eigene Spur, die der Prozessor nebeneinander rechnet
pub fn hash_tris(h: u64, tris: &[T]) -> u64 {
    const M: u64 = 0x0100_0000_01b3;
    let mix = |h: u64, v: u64| (h ^ v).wrapping_mul(M).rotate_left(5);
    let mut lane: [u64; 9] = std::array::from_fn(|k| mix(h, 0x9e37_79b9_7f4a_7c15u64.wrapping_mul(k as u64 + 1)));
    for t in tris {
        for (k, p) in t.iter().enumerate() {
            for (c, v) in p.iter().enumerate() {
                lane[k * 3 + c] = mix(lane[k * 3 + c], v.to_bits());
            }
        }
    }
    lane.iter().fold(mix(h, tris.len() as u64), |h, v| mix(h, *v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_is_stable_and_per_material() {
        let birch = mat_info("birch").unwrap();
        let a = tile_of(&birch);
        assert_eq!(a.len(), TILE * TILE * 4);
        assert_eq!(a, tile_of(&birch), "same material, same tile");
        assert!(a.chunks_exact(4).all(|p| p[3] == 255));
        // Holz hat Maserung (Werte streuen), Acryl ist fast glatt
        let spread = |px: &[u8]| {
            let r: Vec<f64> = px.chunks_exact(4).map(|p| p[0] as f64).collect();
            let m = r.iter().sum::<f64>() / r.len() as f64;
            (r.iter().map(|v| (v - m).powi(2)).sum::<f64>() / r.len() as f64).sqrt()
        };
        let acryl = tile_of(&mat_info("acrylWhite").unwrap());
        assert!(spread(&a) > 3.0 * spread(&acryl), "{} {}", spread(&a), spread(&acryl));
        // eine andere Kennung gleicher Art: anderes Korn
        assert_ne!(a, tile_of(&mat_info("beech").unwrap()));
        assert_eq!(clamp_u8(2.5), 2);
        assert_eq!(clamp_u8(3.5), 4);
        assert_eq!(clamp_u8(f64::NAN), 0);
    }

    #[test]
    fn mips_go_down_to_one_pixel() {
        let px: Vec<u8> = (0..4 * 4 * 4).map(|i| if (i / 4) % 2 == 0 { 0 } else { 200 }).collect();
        let m = mips(&px, 4);
        assert_eq!(m.iter().map(|l| l.0).collect::<Vec<_>>(), vec![4, 2, 1]);
        assert_eq!(m[1].1.len(), 2 * 2 * 4);
        assert_eq!(&m[2].1[..], &[100, 100, 100, 100]);
    }

    #[test]
    fn looks_like_look_json() {
        let ply = look("plywood", 0, 6.0, 6.0, 0.0, 0.0).unwrap();
        assert_eq!(ply.ply, 1.5);
        assert_eq!(ply.darken, 1.0);
        assert_eq!(ply.layers, [176.0 / 255.0, 146.0 / 255.0, 98.0 / 255.0].map(|v: f64| v as f32));
        let alu = look("aluRaw", 1, 0.0, 1.0, 0.0, 0.0).unwrap();
        assert_eq!(alu.darken, 0.15);
        assert_eq!(alu.gloss, 0.7);
        assert_eq!(alu.core, [214.0 / 255.0, 218.0 / 255.0, 224.0 / 255.0].map(|v: f64| v as f32));
        // MDF ist Holz-artig: trotz Kernfarbe ganz dunkler
        assert_eq!(look("mdf", 0, 1.0, 1.0, 0.0, 0.0).unwrap().darken, 1.0);
        // unbekannt = Birke
        assert_eq!(look("???", 2, 0.0, 1.0, 0.0, 0.0).unwrap().mat, 0);
        assert_eq!(mat_at(look("steel", 0, 0.0, 1.0, 0.0, 0.0).unwrap().mat).unwrap().id, "steel");
        assert_eq!(lathe_mat("alu"), "aluRaw");
        assert_eq!(lathe_mat("x"), "steel");
    }

    #[test]
    fn normals_smooth_curves_keep_corners() {
        // zwei Dreiecke mit 10° Knick: geglättet; ein Würfel-Eck (90°): flach
        let a: T = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let tilt = 10f64.to_radians();
        let b: T = [[1.0, 0.0, 0.0], [1.0 + tilt.cos(), 0.0, tilt.sin()], [0.0, 1.0, 0.0]];
        let n = vertex_normals(&[a, b], 30.0);
        assert_eq!(n.len(), 6);
        // geteilte Ecke (1,0,0): gemittelt, also nicht mehr genau (0,0,1)
        assert!(n[1][0] < -1e-3 && n[1][2] > 0.99, "{:?}", n[1]);
        assert_eq!(n[1], n[3]);
        // nicht geteilte Ecke bleibt flach
        assert!((n[0][2] - 1.0).abs() < 1e-6);
        let wall: T = [[1.0, 0.0, 0.0], [1.0, 0.0, -1.0], [0.0, 1.0, 0.0]];
        let m = vertex_normals(&[a, wall], 30.0);
        assert!((m[1][2] - 1.0).abs() < 1e-6, "corner stays sharp {:?}", m[1]);
        // umgedrehtes Nachbardreieck zählt gleich (beidseitig beleuchtet)
        let flip: T = [b[0], b[2], b[1]];
        assert_eq!(vertex_normals(&[a, flip], 30.0)[1], n[1]);
    }

    #[test]
    fn grain_is_flat_or_unrolled_without_seam_jump() {
        let t: T = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]];
        assert_eq!(grain_uv(&t, 0.0), [[1.0, 2.0], [4.0, 5.0], [7.0, 8.0]]);
        let r = 10.0;
        let at = |x: f64, a: f64| [x, -r * a.cos(), r * a.sin()];
        // vorn (−y) ist Winkel 0, Bogen = Winkel · Radius
        let uv = grain_uv(&[at(0.0, 0.0), at(5.0, 0.5), at(0.0, 0.5)], r);
        assert!((uv[1][1] - 5.0).abs() < 1e-4 && uv[1][0] == 5.0);
        // über die Naht (π): keine Sprünge um eine ganze Umdrehung
        let pi = std::f64::consts::PI;
        let uv = grain_uv(&[at(0.0, pi - 0.05), at(0.0, pi + 0.05), at(1.0, pi - 0.05)], r);
        assert!((uv[1][1] - uv[0][1]).abs() < 1.01, "{uv:?}");
    }

    #[test]
    fn depth_and_affine() {
        let c = [0.0f32; 3];
        let r = depth_radius(Some([-10.0, -10.0, -10.0, 10.0, 10.0, 10.0]), c);
        assert!(r > 17.3);
        let eye = [0.0, 0.0, 1.0];
        // näher am Betrachter = kleiner, alles im Bereich 0..1
        let top = ndc_depth([10.0, 10.0, 10.0], c, eye, r);
        let bottom = ndc_depth([-10.0, -10.0, -10.0], c, eye, r);
        assert!(top < bottom && top > 0.0 && bottom < 1.0);
        assert_eq!(depth_radius(None, c), 1.0);
        // Drehung um x um 90° mit Versatz: Matrix gibt dasselbe wie die Rechnung
        let f = |p: [f32; 3]| [p[0], -(p[2] + 5.0), p[1] - 5.0 + 0.0];
        let m = affine(f);
        let p = [1.0, 2.0, 3.0];
        let q: Vec<f32> = (0..3).map(|k| m[k][0] * p[0] + m[k][1] * p[1] + m[k][2] * p[2] + m[k][3]).collect();
        assert_eq!(q, f(p).to_vec());
        assert_eq!(affine(|p| p), IDENTITY);
    }

    #[test]
    fn hash_sees_every_change() {
        let a: Vec<T> = vec![[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]];
        let mut b = a.clone();
        b[0][2][1] = 1.0000001;
        assert_eq!(hash_tris(1, &a), hash_tris(1, &a));
        assert_ne!(hash_tris(1, &a), hash_tris(1, &b));
        assert_ne!(hash_tris(1, &a), hash_tris(1, &[]));
    }
}
