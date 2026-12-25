//! ZAHNRAD-GENERATOR – Zwilling von `src/gear.ts` (Stirnrad mit Evolvente, Bohrung rund / Passfedernut / D-Welle,
//! Erleichterungslöcher, Gegenrad) und `src/drives.ts` (Zahnstange mit Ritzel, Zahnriemenscheibe mit Bordscheiben,
//! Kettenrad), so zusammengesetzt wie `build` in `src/editor/gearGen.ts`: die Teile (Fläche und Lage) und die kleinste
//! Zahnlücke für die Fräser-Warnung. Flächen verknüpft `polyclip.rs` (Zwilling von polygon-clipping).
//!
//! Nur Vergleich beim Einfügen; eingefügt wird weiter, was das Fenster gerechnet hat. Sinus und Kosinus können in der
//! letzten Stelle abweichen (siehe jsmath.rs), deshalb wird mit kleiner Toleranz verglichen.
//! Fälle: `tests/fixtures/gear-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::polyclip::{self, Multi, Op, Ring};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::f64::consts::PI;

type XY = [f64; 2];
const TYPE_ERROR: &str = "TypeError";

fn sin(x: f64) -> f64 {
    jsmath::sin(x)
}
fn cos(x: f64) -> f64 {
    jsmath::cos(x)
}
fn tan(x: f64) -> f64 {
    jsmath::tan(x)
}

pub(crate) fn clip(op: Op, geoms: &[Multi]) -> Result<Multi, String> {
    polyclip::run(op, geoms)
}

/// Einstellungen des Fensters (Opts in gearGen.ts)
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Opts {
    pub kind: String,
    pub teeth: f64,
    pub module: f64,
    pub pressure_angle: f64,
    pub backlash: f64,
    pub shift: f64,
    pub bore: String,
    pub bore_d: f64,
    pub key_auto: bool,
    pub key_w: f64,
    pub key_depth: f64,
    pub flat: f64,
    pub holes: f64,
    pub pair: bool,
    pub teeth2: f64,
    pub rack_back: f64,
    pub belt: String,
    pub flanges: bool,
    pub chain: String,
    /// Hohlrad: Holz außerhalb der Zähne (mm), Schraubenlöcher darin (Anzahl in `holes`), Zahl der Planeten – ringgear.rs
    #[serde(default)]
    pub rim: f64,
    #[serde(default)]
    pub ring_hole: f64,
    #[serde(default)]
    pub planets: f64,
}

// ---------- Passfeder (DIN 6885-1) ----------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeySize {
    pub d_min: f64,
    pub d_max: f64,
    pub b: f64,
    /// Höhe der Passfeder (nur für den Hinweis im Fenster)
    pub h: f64,
    pub t2: f64,
}

/// Wellen-Ø von–bis, Breite b, Höhe h, Nuttiefe in der Nabe t2 (wie DIN6885 in gear.ts)
const DIN6885: [(f64, f64, f64, f64, f64); 15] = [
    (6.0, 8.0, 2.0, 2.0, 1.0),
    (8.0, 10.0, 3.0, 3.0, 1.4),
    (10.0, 12.0, 4.0, 4.0, 1.8),
    (12.0, 17.0, 5.0, 5.0, 2.3),
    (17.0, 22.0, 6.0, 6.0, 2.8),
    (22.0, 30.0, 8.0, 7.0, 3.3),
    (30.0, 38.0, 10.0, 8.0, 3.3),
    (38.0, 44.0, 12.0, 8.0, 3.3),
    (44.0, 50.0, 14.0, 9.0, 3.8),
    (50.0, 58.0, 16.0, 10.0, 4.3),
    (58.0, 65.0, 18.0, 11.0, 4.4),
    (65.0, 75.0, 20.0, 12.0, 4.9),
    (75.0, 85.0, 22.0, 14.0, 5.4),
    (85.0, 95.0, 25.0, 14.0, 5.4),
    (95.0, 110.0, 28.0, 16.0, 6.4),
];

/// Passfeder für einen Wellen-Ø (keyFor in gear.ts), None außerhalb der Tabelle
pub fn key_for(d: f64) -> Option<KeySize> {
    if d < DIN6885[0].0 {
        return None;
    }
    DIN6885.iter().find(|k| d <= k.1).map(|&(d_min, d_max, b, h, t2)| KeySize { d_min, d_max, b, h, t2 })
}

// ---------- Stirnrad (gear.ts) ----------

pub(crate) fn inv(a: f64) -> f64 {
    tan(a) - a
}
pub(crate) fn rad(deg: f64) -> f64 {
    deg * PI / 180.0
}

pub(crate) struct Dims {
    db: f64,
    pub(crate) da: f64,
    df: f64,
}

pub(crate) fn gear_dims(z: f64, m: f64, alpha: f64, x: f64) -> Dims {
    let d = m * z;
    Dims { db: d * cos(rad(alpha)), da: d + 2.0 * m * (1.0 + x), df: d - 2.0 * m * (1.25 - x) }
}

pub(crate) fn tooth_half_angle(z: f64, m: f64, alpha: f64, backlash: f64, x: f64, r_at: f64) -> f64 {
    let a = rad(alpha);
    let r = m * z / 2.0;
    let rb = r * cos(a);
    let s = PI * m / 2.0 + 2.0 * x * m * tan(a) - backlash / 2.0;
    let phi = jsmath::acos(mn(1.0, rb / mx(r_at, rb)));
    s / (2.0 * r) + inv(a) - inv(phi)
}

pub(crate) struct Outline {
    pub(crate) pts: Ring,
    pub(crate) root_gap: f64,
    /// Zähne wären spitz → Kopfkreis gekürzt
    pointed: bool,
}

fn pol(r: f64, ang: f64) -> XY {
    [r * cos(ang), r * sin(ang)]
}

pub(crate) fn gear_outline(z: f64, m: f64, alpha: f64, backlash: f64, x: f64, rot: f64) -> Result<Outline, String> {
    let dm = gear_dims(z, m, alpha, x);
    let (rb, rf) = (dm.db / 2.0, dm.df / 2.0);
    let mut ra = dm.da / 2.0;
    let half = |r: f64| tooth_half_angle(z, m, alpha, backlash, x, r);
    let min_tip = 0.02 * m;
    let mut pointed = false;
    if half(ra) * ra < min_tip {
        pointed = true;
        let (mut lo, mut hi) = (mx(rb, rf), ra);
        for _ in 0..60 {
            let mid = (lo + hi) / 2.0;
            if half(mid) * mid < min_tip {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        ra = lo;
    }
    let r0 = mx(rb, rf);
    let th0 = half(r0);
    let pitch = 2.0 * PI / z;
    let gap = mx(0.0, pitch - 2.0 * th0);
    let root_gap = 2.0 * rf * sin(gap / 2.0);
    let u0 = mx(0.0, jsmath::pow(r0 / rb, 2.0) - 1.0).sqrt();
    let u1 = mx(0.0, jsmath::pow(ra / rb, 2.0) - 1.0).sqrt();
    let n = 14.0;
    let mut flank: Vec<(f64, f64)> = Vec::new();
    if rf < rb {
        flank.push((rf, half(rb)));
    }
    for i in 0..=14 {
        let u = u0 + (u1 - u0) * i as f64 / n;
        let r = rb * (1.0 + u * u).sqrt();
        flank.push((r, half(r)));
    }
    let arc = |r: f64, a0: f64, a1: f64, out: &mut Ring| {
        let n = mx(1.0, ((a1 - a0).abs() * r / mx(0.15, m * 0.15)).ceil());
        let mut i = 1.0;
        while i < n {
            out.push(pol(r, a0 + (a1 - a0) * i / n));
            i += 1.0;
        }
    };
    let mut pts: Ring = Vec::new();
    let mut k = 0.0;
    while k < z {
        let c = rot + k * pitch;
        for &(r, th) in &flank {
            pts.push(pol(r, c - th));
        }
        let tip = half(ra);
        arc(ra, c - tip, c + tip, &mut pts);
        for &(r, th) in flank.iter().rev() {
            pts.push(pol(r, c + th));
        }
        if gap > 0.0 {
            arc(rf, c + th0, c + pitch - th0, &mut pts);
        }
        k += 1.0;
    }
    let first = *pts.first().ok_or(TYPE_ERROR)?;
    pts.push(first);
    Ok(Outline { pts, root_gap, pointed })
}

pub(crate) fn circle(cx: f64, cy: f64, r: f64) -> Result<Ring, String> {
    let n = 4.0 * (mx(48.0, mn(360.0, 2.0 * PI * r / 0.3)) / 4.0).ceil();
    let mut out: Ring = Vec::new();
    let mut i = 0.0;
    while i < n {
        out.push([cx + r * cos(2.0 * PI * i / n), cy + r * sin(2.0 * PI * i / n)]);
        i += 1.0;
    }
    let first = *out.first().ok_or(TYPE_ERROR)?;
    out.push(first);
    Ok(out)
}

/// Bohrungs-Fläche und wie weit sie höchstens von der Mitte reicht
pub(crate) fn bore_area(o: &Opts) -> Result<(Multi, f64), String> {
    let r = o.bore_d / 2.0;
    if o.bore == "none" || !(r > 0.0) {
        return Ok((Vec::new(), 0.0));
    }
    let c = vec![circle(0.0, 0.0, r)?];
    if o.bore == "round" {
        return Ok((vec![c], r));
    }
    if o.bore == "dflat" {
        let top = mn(r * 0.98, mx(-r * 0.5, o.flat - r));
        let rect = vec![vec![[-r - 1.0, -r - 1.0], [r + 1.0, -r - 1.0], [r + 1.0, top], [-r - 1.0, top], [-r - 1.0, -r - 1.0]]];
        return Ok((clip(Op::Intersection, &[vec![c], vec![rect]])?, r));
    }
    let din = key_for(o.bore_d);
    let key = match din {
        Some(k) if o.key_auto => k,
        _ => KeySize { d_min: 0.0, d_max: 0.0, b: o.key_w, h: 0.0, t2: o.key_depth },
    };
    let _ = (key.d_min, key.d_max);
    let b = mn(key.b, o.bore_d * 0.9);
    let top = r + mx(0.0, key.t2);
    if !(b > 0.0) || top <= r {
        return Ok((vec![c], r));
    }
    let slot = vec![vec![[-b / 2.0, 0.0], [b / 2.0, 0.0], [b / 2.0, top], [-b / 2.0, top], [-b / 2.0, 0.0]]];
    Ok((clip(Op::Union, &[vec![c], vec![slot]])?, hypot2(b / 2.0, top)))
}

/// Nutmaße wie `key` von boreArea im Fenster: Breite (höchstens 0,9 × Bohrung) und Nabentiefe t2; None ohne Nut
pub(crate) fn bore_key(o: &Opts) -> Option<(f64, f64)> {
    let r = o.bore_d / 2.0;
    if o.bore != "key" || !(r > 0.0) {
        return None;
    }
    let key = match key_for(o.bore_d) {
        Some(k) if o.key_auto => k,
        _ => KeySize { d_min: 0.0, d_max: 0.0, b: o.key_w, h: 0.0, t2: o.key_depth },
    };
    let b = mn(key.b, o.bore_d * 0.9);
    let top = r + mx(0.0, key.t2);
    if !(b > 0.0) || top <= r {
        return None;
    }
    Some((b, key.t2))
}

/// Erleichterungslöcher zwischen Nabe und Kranz
fn lighten_holes(area: Multi, rim0: f64, reach: f64, count: f64, m: f64) -> Result<(Multi, f64), String> {
    let n = js_round(count);
    if n < 3.0 {
        return Ok((area, 0.0));
    }
    let rim = rim0 - mx(2.0 * m, 2.5);
    let hub = mx(reach, 0.0) + mx(2.0 * m, 3.0);
    let web = mx(2.0 * m, 2.5);
    let mid = (rim + hub) / 2.0;
    let hr = mn((rim - hub) / 2.0, mid * sin(PI / n) - web / 2.0);
    if hr < 1.0 {
        return Ok((area, 0.0));
    }
    let mut geoms = vec![area];
    let mut i = 0.0;
    while i < n {
        let a = PI / 2.0 + PI / n + 2.0 * PI * i / n;
        geoms.push(vec![vec![circle(mid * cos(a), mid * sin(a), hr)?]]);
        i += 1.0;
    }
    Ok((clip(Op::Difference, &geoms)?, n))
}

pub(crate) struct Part {
    pub(crate) area: Multi,
    pub(crate) root_gap: f64,
    pointed: bool,
    /// wirklich gesetzte Erleichterungslöcher
    holes: f64,
    z: f64,
    da: f64,
    pub(crate) df: f64,
}

pub(crate) fn one_part(z: f64, x: f64, rot: f64, o: &Opts, bore: &Multi, reach: f64) -> Result<Part, String> {
    let dims = gear_dims(z, o.module, o.pressure_angle, x);
    let ol = gear_outline(z, o.module, o.pressure_angle, o.backlash, x, rot)?;
    let mut area: Multi = vec![vec![ol.pts]];
    if !bore.is_empty() {
        area = clip(Op::Difference, &[area, bore.clone()])?;
    }
    let (area, holes) = lighten_holes(area, dims.df / 2.0, reach, o.holes, o.module)?;
    Ok(Part { area, root_gap: ol.root_gap, pointed: ol.pointed, holes, z, da: dims.da, df: dims.df })
}

/// gear(o): ein oder zwei Räder mit ihrer Lage im Eingriff
fn gear(o: &Opts) -> Result<(Vec<Part>, Vec<XY>), String> {
    let z1 = js_round(o.teeth);
    let z2 = js_round(o.teeth2);
    let (bore, reach) = bore_area(o)?;
    let mut gears = vec![one_part(z1, o.shift, 0.0, o, &bore, reach)?];
    let mut mesh = vec![[0.0, 0.0]];
    if o.pair && z2 >= 6.0 {
        let center = o.module * (z1 + z2) / 2.0;
        gears.push(one_part(z2, -o.shift, PI + PI / z2, o, &bore, reach)?);
        mesh.push([center, 0.0]);
    }
    Ok((gears, mesh))
}

/// noUndercutShift: Profilverschiebung, ab der kein Unterschnitt mehr entsteht
pub(crate) fn no_undercut_shift(z: f64, alpha_deg: f64) -> f64 {
    1.0 - z * jsmath::pow(sin(rad(alpha_deg)), 2.0) / 2.0
}

/// gear() wie in gear.ts für den Knoten „Zahnrad“: Fläche des ersten Rads (mm) und die Hinweise (Übersetzungs-Schlüssel)
pub(crate) fn gear_with_warnings(o: &Opts) -> Result<(Multi, Vec<String>), String> {
    let (mut gears, _) = gear(o)?;
    let w = spur_warnings(o, &gears)?;
    Ok((gears.swap_remove(0).area, w))
}

/// Hinweise wie `warnings` von gear() im Fenster (Übersetzungs-Schlüssel)
fn spur_warnings(o: &Opts, gears: &[Part]) -> Result<Vec<String>, String> {
    let z1 = js_round(o.teeth);
    let z2 = js_round(o.teeth2);
    let (_, reach) = bore_area(o)?;
    let mut w: Vec<String> = Vec::new();
    if o.shift < no_undercut_shift(z1, o.pressure_angle) - 1e-9 {
        w.push("gear.warnUndercut".into());
    }
    if gears.iter().any(|g| g.pointed) {
        w.push("gear.warnPointed".into());
    }
    if o.pair && gears.len() > 1 && -o.shift < no_undercut_shift(z2, o.pressure_angle) - 1e-9 {
        w.push("gear.warnUndercut2".into());
    }
    if reach > 0.0 && gears.iter().any(|g| reach > g.df / 2.0 - o.module) {
        w.push("gear.warnBore".into());
    }
    if o.bore == "key" && o.key_auto && key_for(o.bore_d).is_none() {
        w.push("gear.warnNoDin".into());
    }
    if js_round(o.holes) >= 3.0 && gears.iter().any(|g| g.holes == 0.0) {
        w.push("gear.warnHoles".into());
    }
    Ok(w)
}

// ---------- Zahnstange, Riemenscheibe, Kettenrad (drives.ts) ----------

struct Rack {
    pts: Ring,
    root_gap: f64,
    length: f64,
    height: f64,
}

fn rack_outline(module: f64, pressure_angle: f64, backlash: f64, teeth: f64, back: f64) -> Rack {
    let m = module;
    let p = PI * m;
    let ta = tan(pressure_angle * PI / 180.0);
    let s = p / 2.0 - backlash / 2.0;
    let n = mx(1.0, js_round(teeth));
    let (ha, hf) = (m, 1.25 * m);
    let tip_half = mx(0.01 * m, s / 2.0 - ha * ta);
    let root_half = s / 2.0 + hf * ta;
    let bottom = -hf - mx(0.5, back);
    let x0 = -p / 2.0;
    let x1 = (n - 1.0) * p + p / 2.0;
    let mut pts: Ring = vec![[x0, bottom], [x1, bottom], [x1, -hf]];
    let mut k = n - 1.0;
    while k >= 0.0 {
        let c = k * p;
        pts.extend_from_slice(&[[c + root_half, -hf], [c + tip_half, ha], [c - tip_half, ha], [c - root_half, -hf]]);
        k -= 1.0;
    }
    pts.extend_from_slice(&[[x0, -hf], [x0, bottom]]);
    Rack { pts, root_gap: p - 2.0 * root_half, length: x1 - x0, height: ha - bottom }
}

/// Teilung, 2u, Rillentiefe, halbe Breite oben/unten, Rundung im Grund
struct Belt {
    pitch: f64,
    pld2: f64,
    depth: f64,
    w_top: f64,
    w_bot: f64,
    r: f64,
}

fn belt(profile: &str) -> Option<Belt> {
    let (pitch, pld2, depth, w_top, w_bot, r) = match profile {
        "gt2" => (2.0, 0.508, 0.76, 0.68, 0.555, 0.555),
        "htd3m" => (3.0, 0.762, 1.2, 1.0, 0.86, 0.86),
        "htd5m" => (5.0, 1.143, 2.1, 1.7, 1.5, 1.5),
        "t5" => (5.0, 0.85, 1.25, 1.45, 1.0, 0.3),
        _ => return None,
    };
    Some(Belt { pitch, pld2, depth, w_top, w_bot, r })
}

/// Die Antriebs-Tabellen fürs Fenster (früher src/drives.ts): Riemenprofile, ihre Maße und die Rollenketten.
/// Riemen: Teilung P, 2u (Außen-Ø = Teilkreis − 2u, u = Abstand Teillinie–Riemen-Unterseite), Rillentiefe h, halbe Breite
/// oben/unten, Rundung im Grund. Die Rillen sind eine Näherung des Riemenprofils (Flanken + gerundeter Grund) – für
/// Lasern/Fräsen genau genug, vorher eine Probe mit dem eigenen Riemen machen. Auf Wunsch zwei Bordscheiben (Ø + 4 mm).
/// Kettenrad (Rollenkette nach ISO 606): Teilkreis D = p / sin(180°/z), Rollenbett-Radius ri = 0,505·d1 + 0,069·∛d1,
/// Kopfkreis ≈ p·(0,6 + cot(180°/z)); Zahnflanken: Kreis um die Nachbarrolle mit Radius p − ri.
#[allow(dead_code)] // nur das Fenster (Befehl `table`) fragt danach
pub fn drives_table() -> Value {
    let mut belts = serde_json::Map::new();
    for name in BELT_PROFILES {
        let b = belt(name).expect("Riemenprofil");
        belts.insert(
            name.to_string(),
            json!({ "pitch": b.pitch, "pld2": b.pld2, "depth": b.depth, "wTop": b.w_top, "wBot": b.w_bot, "r": b.r }),
        );
    }
    let chains: Vec<Value> = CHAINS.iter().map(|c| json!({ "id": c.0, "p": c.1, "d1": c.2 })).collect();
    json!({ "beltProfiles": BELT_PROFILES, "belts": belts, "chains": chains })
}

/// Riemenprofile in der Reihenfolge der Liste im Fenster
pub const BELT_PROFILES: [&str; 4] = ["gt2", "htd3m", "htd5m", "t5"];

/// Riementeilung eines Profils (für den Hinweis im Fenster)
#[allow(dead_code)] // nur das Fenster (src-ui/gear.rs) fragt danach
pub fn belt_pitch(profile: &str) -> Option<f64> {
    belt(profile).map(|b| b.pitch)
}

fn pulley_od(b: &Belt, z: f64) -> f64 {
    z * b.pitch / PI - b.pld2
}

fn groove(r_out: f64, b: &Belt, ang: f64) -> Ring {
    let mut loc: Vec<XY> = Vec::new();
    let cr = r_out - b.depth + b.r;
    let ct = mx(0.0, b.w_bot - b.r);
    loc.push([r_out + 1.0, -b.w_top]);
    loc.push([r_out, -b.w_top]);
    for i in 0..=6 {
        let f = i as f64 / 6.0 * PI / 2.0;
        loc.push([cr - b.r * sin(f), -ct - b.r * cos(f)]);
    }
    for i in 0..=6 {
        let f = i as f64 / 6.0 * PI / 2.0;
        loc.push([cr - b.r * cos(f), ct + b.r * sin(f)]);
    }
    loc.push([r_out, b.w_top]);
    loc.push([r_out + 1.0, b.w_top]);
    let (c, s) = (cos(ang), sin(ang));
    let mut out: Ring = loc.iter().map(|&[r, t]| [r * c - t * s, r * s + t * c]).collect();
    out.push(out[0]);
    out
}

fn pulley_area(b: &Belt, z: f64) -> Result<Multi, String> {
    let r = pulley_od(b, z) / 2.0;
    let mut geoms: Vec<Multi> = vec![vec![vec![circle(0.0, 0.0, r)?]]];
    let mut k = 0.0;
    while k < z {
        geoms.push(vec![vec![groove(r, b, 2.0 * PI * k / z)]]);
        k += 1.0;
    }
    clip(Op::Difference, &geoms)
}

/// Kette: Kennung, Teilung p, Rollen-Ø d1 – gängige Rollenketten (ISO 606 / DIN 8187/8188), früher src/drives.ts
pub const CHAINS: [(&str, f64, f64); 10] = [
    ("04C", 6.35, 3.3),
    ("05B", 8.0, 5.0),
    ("06C", 9.525, 5.08),
    ("06B", 9.525, 6.35),
    ("08A", 12.7, 7.92),
    ("08B", 12.7, 8.51),
    ("bike", 12.7, 7.75),
    ("10A", 15.875, 10.16),
    ("10B", 15.875, 10.16),
    ("12B", 19.05, 12.07),
];

struct Sprocket {
    ri: f64,
    d: f64,
    da: f64,
    df: f64,
}

fn sprocket_dims(p: f64, d1: f64, z: f64) -> Sprocket {
    let ri = 0.505 * d1 + 0.069 * libm::cbrt(d1);
    let d = p / sin(PI / z);
    let da = p * (0.6 + 1.0 / tan(PI / z));
    Sprocket { ri, d, da, df: d - 2.0 * ri }
}

fn sprocket_area(p: f64, d1: f64, z: f64) -> Result<Multi, String> {
    let sd = sprocket_dims(p, d1, z);
    let pk = |k: f64| -> XY { [sd.d / 2.0 * cos(2.0 * PI * k / z), sd.d / 2.0 * sin(2.0 * PI * k / z)] };
    let tip_disc = vec![circle(0.0, 0.0, sd.da / 2.0)?];
    let mut body_in: Vec<Multi> = vec![vec![vec![circle(0.0, 0.0, sd.d / 2.0)?]]];
    let mut k = 0.0;
    while k < z {
        let (a, b) = (pk(k), pk(k + 1.0));
        let tooth = clip(
            Op::Intersection,
            &[vec![tip_disc.clone()], vec![vec![circle(a[0], a[1], p - sd.ri)?]], vec![vec![circle(b[0], b[1], p - sd.ri)?]]],
        )?;
        body_in.push(tooth);
        k += 1.0;
    }
    let body = clip(Op::Union, &body_in)?;
    let mut geoms = vec![body];
    let mut k = 0.0;
    while k < z {
        let c = pk(k);
        geoms.push(vec![vec![circle(c[0], c[1], sd.ri)?]]);
        k += 1.0;
    }
    clip(Op::Difference, &geoms)
}

/// Bohrung abziehen, Erleichterungslöcher setzen – mit der Zahl der wirklich gesetzten Löcher
pub(crate) fn finish_wheel(area: Multi, bore: &Multi, reach: f64, rim: f64, holes: f64, unit: f64) -> Result<(Multi, f64), String> {
    let a = if bore.is_empty() { area } else { clip(Op::Difference, &[area, bore.clone()])? };
    lighten_holes(a, rim, reach, holes, unit)
}

// ---------- build in gearGen.ts ----------

pub(crate) fn part_json(area: &Multi, at: XY) -> Value {
    json!({ "area": area, "at": at })
}

/// Alle Zahlen eines Laufs wie gearFacts() im Fenster (src/gearFacts.ts): Teile (Fläche + Lage), kleinste Zahnlücke und
/// Einzelteile für die Tests und die WebAssembly-Datei (die App braucht sie nicht): "outline" (Zahnkontur), "dims",
/// "halfAngle", "key" (Nut nach DIN 6885), "bore", "undercut" (Verschiebung ohne Unterschnitt), "gear" (ein oder zwei Räder
/// wie gear() früher im Fenster: Teile mit Maßen, Achsabstand, Lage, Hinweise)
#[allow(dead_code)]
pub fn parts(a: &Value) -> Result<Value, String> {
    let f = |k: &str| a.get(k).and_then(|v| v.as_f64()).ok_or_else(|| k.to_string());
    let opts = || -> Result<Opts, String> {
        let mut o = a.get("o").cloned().ok_or("o")?;
        if let Some(m) = o.as_object_mut() {
            for (k, v) in [("kind", json!("spur")), ("rackBack", json!(6)), ("belt", json!("gt2")), ("flanges", json!(false)), ("chain", json!("08B"))] {
                m.entry(k).or_insert(v);
            }
        }
        serde_json::from_value(o).map_err(|e| e.to_string())
    };
    let dims_json = |z: f64, m: f64, alpha: f64, x: f64| {
        let d = gear_dims(z, m, alpha, x);
        json!({ "z": z, "m": m, "x": x, "d": m * z, "db": d.db, "da": d.da, "df": d.df, "p": PI * m })
    };
    match a.get("op").and_then(|v| v.as_str()) {
        Some("outline") => {
            let o = gear_outline(f("z")?, f("m")?, f("alpha")?, f("backlash")?, f("x")?, f("rot").unwrap_or(0.0))?;
            Ok(json!({ "pts": o.pts, "rootGap": o.root_gap, "pointed": o.pointed }))
        }
        Some("dims") => Ok(dims_json(f("z")?, f("m")?, f("alpha")?, f("x").unwrap_or(0.0))),
        Some("halfAngle") => Ok(json!(tooth_half_angle(f("z")?, f("m")?, f("alpha")?, f("backlash")?, f("x")?, f("rAt")?))),
        Some("key") => Ok(json!({ "key": key_for(f("d")?).map(|k| json!({ "dMin": k.d_min, "dMax": k.d_max, "b": k.b, "t2": k.t2 })) })),
        Some("undercut") => Ok(json!(no_undercut_shift(f("z")?, f("alpha")?))),
        Some("rack") => {
            let r = rack_outline(f("module")?, f("pressureAngle")?, f("backlash")?, f("teeth")?, f("back")?);
            Ok(json!({ "pts": r.pts, "rootGap": r.root_gap, "length": r.length, "height": r.height }))
        }
        Some(op @ ("pulleyOD" | "pulleyArea")) => {
            let b = belt(a.get("profile").and_then(|v| v.as_str()).unwrap_or("")).ok_or("profile")?;
            if op == "pulleyOD" { Ok(json!(pulley_od(&b, f("z")?))) } else { Ok(json!(pulley_area(&b, f("z")?)?)) }
        }
        Some("sprocketDims") => {
            let d = sprocket_dims(f("p")?, f("d1")?, f("z")?);
            Ok(json!({ "ri": d.ri, "D": d.d, "da": d.da, "df": d.df }))
        }
        Some("sprocketArea") => Ok(json!(sprocket_area(f("p")?, f("d1")?, f("z")?)?)),
        Some("bore") => {
            let o = opts()?;
            let (area, reach) = bore_area(&o)?;
            Ok(json!({ "area": area, "reach": reach, "key": bore_key(&o).map(|(b, t2)| json!({ "b": b, "t2": t2 })) }))
        }
        Some("gear") => {
            let o = opts()?;
            let (gears, mesh) = gear(&o)?;
            let warnings = spur_warnings(&o, &gears)?;
            let xs = [o.shift, -o.shift];
            let list: Vec<Value> = gears
                .iter()
                .enumerate()
                .map(|(i, g)| json!({ "dims": dims_json(g.z, o.module, o.pressure_angle, xs[i.min(1)]), "area": g.area, "rootGap": g.root_gap, "pointed": g.pointed, "holes": g.holes }))
                .collect();
            let center = if gears.len() > 1 { o.module * (js_round(o.teeth) + js_round(o.teeth2)) / 2.0 } else { 0.0 };
            Ok(json!({ "gears": list, "centerDist": center, "mesh": mesh, "warnings": warnings, "undercutX": no_undercut_shift(js_round(o.teeth), o.pressure_angle) }))
        }
        _ => Err("op".into()),
    }
}

/// die Maße, Nut, Hinweise und Merker, aus denen das Fenster Info, Hinweise und Teilenamen macht
pub fn build(o: &Opts) -> Result<Value, String> {
    if matches!(o.kind.as_str(), "ring" | "planet") {
        return crate::ringgear::build(o);
    }
    let key_json = |k: Option<(f64, f64)>, out: &mut serde_json::Map<String, Value>| {
        if let Some((b, t2)) = k {
            out.insert("key".into(), json!({ "b": b, "t2": t2 }));
        }
    };
    if o.kind == "spur" {
        let (gears, mesh) = gear(o)?;
        let parts: Vec<Value> = gears.iter().zip(&mesh).map(|(g, &at)| part_json(&g.area, at)).collect();
        let min_gap = gears.iter().map(|g| g.root_gap).fold(f64::INFINITY, mn);
        let center = if gears.len() > 1 { mesh[1][0] } else { 0.0 };
        let dims: Vec<Value> = gears
            .iter()
            .map(|g| json!({ "z": g.z, "m": o.module, "d": o.module * g.z, "da": g.da, "df": g.df, "p": PI * o.module }))
            .collect();
        let mut out = serde_json::Map::new();
        out.insert("parts".into(), json!(parts));
        out.insert("minGap".into(), json!(min_gap));
        key_json(bore_key(o), &mut out);
        out.insert("boreTooClose".into(), json!(false));
        out.insert("holesMissing".into(), json!(false));
        out.insert("spur".into(), json!({ "dims": dims, "centerDist": center, "warnings": spur_warnings(o, &gears)?,
            "undercutX": no_undercut_shift(js_round(o.teeth), o.pressure_angle) }));
        return Ok(Value::Object(out));
    }
    let (bore, reach) = bore_area(o)?;
    let too_close = |rim: f64| reach > 0.0 && reach > rim - 1.0;
    let missing = |holes: f64| js_round(o.holes) >= 3.0 && holes == 0.0;
    let z = mx(if o.kind == "pulley" { 8.0 } else { 6.0 }, js_round(o.teeth));
    let mut out = serde_json::Map::new();
    if o.kind == "rack" {
        let r = rack_outline(o.module, o.pressure_angle, o.backlash, z, o.rack_back);
        let mut parts = vec![part_json(&vec![vec![r.pts]], [0.0, 0.0])];
        if !(o.pair && o.teeth2 >= 6.0) {
            out.insert("parts".into(), json!(parts));
            out.insert("minGap".into(), json!(r.root_gap));
            out.insert("boreTooClose".into(), json!(false));
            out.insert("holesMissing".into(), json!(false));
            out.insert("rack".into(), json!({ "length": r.length, "height": r.height }));
            return Ok(Value::Object(out));
        }
        let z2 = js_round(o.teeth2);
        // rackPinion
        let n = mx(1.0, js_round(z));
        let ol = gear_outline(z2, o.module, o.pressure_angle, o.backlash, 0.0, -PI / 2.0 + PI / z2)?;
        let at = [((n - 1.0) / 2.0).floor() * PI * o.module, o.module * z2 / 2.0];
        let rim = o.module * z2 / 2.0 - 1.25 * o.module;
        let (w, holes) = finish_wheel(vec![vec![ol.pts]], &bore, reach, rim, o.holes, o.module)?;
        parts.push(part_json(&w, at));
        // Lücke eines Stirnrads mit den Grundwerten des Fensters (20°, Spiel 0,1, ohne Verschiebung)
        let guess = gear_outline(js_round(z2), o.module, 20.0, 0.1, 0.0, 0.0)?.root_gap;
        out.insert("parts".into(), json!(parts));
        out.insert("minGap".into(), json!(mn(r.root_gap, guess)));
        key_json(bore_key(o), &mut out);
        out.insert("boreTooClose".into(), json!(too_close(rim)));
        out.insert("holesMissing".into(), json!(missing(holes)));
        out.insert("rack".into(), json!({ "length": r.length, "height": r.height, "pinion": { "z": z2, "h": at[1] } }));
        return Ok(Value::Object(out));
    }
    if o.kind == "pulley" {
        let b = belt(&o.belt).ok_or(TYPE_ERROR)?;
        let od = pulley_od(&b, z);
        let rim = od / 2.0 - b.depth;
        let (w, holes) = finish_wheel(pulley_area(&b, z)?, &bore, reach, rim, o.holes, 1.0)?;
        let mut parts = vec![part_json(&w, [0.0, 0.0])];
        if o.flanges {
            for i in 0..2 {
                let disc = vec![vec![circle(0.0, 0.0, od / 2.0 + 2.0)?]];
                let (a, _) = finish_wheel(disc, &bore, reach, 0.0, 0.0, 1.0)?;
                parts.push(part_json(&a, [od + 8.0 + i as f64 * (od + 8.0), 0.0]));
            }
        }
        out.insert("parts".into(), json!(parts));
        out.insert("minGap".into(), json!(2.0 * b.w_bot));
        key_json(bore_key(o), &mut out);
        out.insert("boreTooClose".into(), json!(too_close(rim)));
        out.insert("holesMissing".into(), json!(missing(holes)));
        out.insert("pulley".into(), json!({ "od": od, "d": z * b.pitch / PI, "z": z }));
        return Ok(Value::Object(out));
    }
    let ch = CHAINS.iter().find(|c| c.0 == o.chain).unwrap_or(&CHAINS[0]);
    let d = sprocket_dims(ch.1, ch.2, z);
    let (w, holes) = finish_wheel(sprocket_area(ch.1, ch.2, z)?, &bore, reach, d.df / 2.0, o.holes, ch.1 / 4.0)?;
    out.insert("parts".into(), json!([part_json(&w, [0.0, 0.0])]));
    out.insert("minGap".into(), json!(2.0 * d.ri));
    key_json(bore_key(o), &mut out);
    out.insert("boreTooClose".into(), json!(too_close(d.df / 2.0)));
    out.insert("holesMissing".into(), json!(missing(holes)));
    out.insert("sprocket".into(), json!({ "D": d.d, "da": d.da, "df": d.df, "z": z }));
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    /// Passfeder-Tabelle wie DIN6885 in gear.ts (Bereich „über dMin bis dMax“, Höhe für den Hinweis im Fenster)
    #[test]
    fn key_table_like_gear_ts() {
        assert!(super::key_for(5.9).is_none());
        let k = super::key_for(20.0).unwrap();
        assert_eq!((k.b, k.h, k.t2), (6.0, 6.0, 2.8));
        let k = super::key_for(22.0).unwrap();
        assert_eq!((k.b, k.h, k.t2), (6.0, 6.0, 2.8));
        let k = super::key_for(22.5).unwrap();
        assert_eq!((k.b, k.h, k.t2), (8.0, 7.0, 3.3));
        assert!(super::key_for(110.5).is_none());
        assert_eq!(super::belt_pitch("htd5m"), Some(5.0));
    }
    use super::*;
    use std::io::Read;

    fn same(a: &Value, b: &Value, at: &str) {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{at}: {x} vs {y}");
            }
            (Value::Array(x), Value::Array(y)) => {
                assert_eq!(x.len(), y.len(), "{at}: length");
                for (k, (p, q)) in x.iter().zip(y).enumerate() {
                    same(p, q, &format!("{at}[{k}]"));
                }
            }
            (Value::Object(x), Value::Object(y)) => {
                let (mut kx, mut ky): (Vec<_>, Vec<_>) = (x.keys().collect(), y.keys().collect());
                kx.sort();
                ky.sort();
                assert_eq!(kx, ky, "{at}: keys");
                for (k, p) in x {
                    same(p, &y[k], &format!("{at}.{k}"));
                }
            }
            _ => assert_eq!(a, b, "{at}"),
        }
    }

    #[test]
    fn parts_give_the_pieces_of_a_gear() {
        let d = parts(&json!({ "op": "dims", "z": 24, "m": 1.5, "alpha": 20 })).unwrap();
        assert_eq!((d["d"].as_f64(), d["da"].as_f64(), d["df"].as_f64()), (Some(36.0), Some(39.0), Some(32.25)));
        assert_eq!(parts(&json!({ "op": "key", "d": 8 })).unwrap()["key"]["b"], json!(2.0));
        assert_eq!(parts(&json!({ "op": "key", "d": 5 })).unwrap()["key"], Value::Null);
        let base = json!({ "teeth": 12, "module": 2, "pressureAngle": 20, "backlash": 0.1, "shift": 0.3, "bore": "round", "boreD": 8,
            "keyAuto": true, "keyW": 3, "keyDepth": 1.4, "flat": 4.5, "holes": 0, "pair": true, "teeth2": 40 });
        let g = parts(&json!({ "op": "gear", "o": base })).unwrap();
        assert_eq!(g["centerDist"], json!(52.0));
        assert_eq!(g["gears"][1]["dims"]["x"], json!(-0.3));
        assert!(parts(&json!({ "op": "outline", "z": 20, "m": 2, "alpha": 20, "backlash": 0.1, "x": 0 })).unwrap()["pts"].as_array().unwrap().len() > 40);
    }
    #[test]
    fn same_gears_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("gear-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 40);
        for c in &cases {
            let o: Opts = serde_json::from_value(c["o"].clone()).unwrap();
            let got = match build(&o) {
                Ok(v) => v,
                Err(e) => json!({ "err": e }),
            };
            same(&got, &c["want"], &format!("{}", c["name"]));
        }
        println!("{} gear generator results the same as gearGen.ts", cases.len());
    }
}
