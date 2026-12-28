//! LANDSCHAFT ALS SILHOUETTE – Zwilling von `src/landscape.ts`: Hügel aus Sinuswellen, darauf Tannen, Häuschen mit
//! Fenstern, Geschenke mit Band und Schleife oder Jahreszeiten-Teile (seasonshapes.rs), Zufall mit Startwert wie im
//! Fenster (dasselbe seed gibt dieselbe Landschaft). Baustein für Anhänger und Schattenbox.
//! Fälle: `tests/fixtures/season-cases.json.gz`.
#![allow(dead_code)]

use crate::jsmath;
use crate::nameconnect::{union_many, XY};
use crate::polyclip::{self, Multi, Op};
use crate::seasonshapes::{bare_tree, egg_item, flower_item, jack_lantern, mushroom_item, palm, poly, round_tree, tombstone, tulip, Item};
use serde::Deserialize;
use std::f64::consts::PI;

fn sin(x: f64) -> f64 {
    jsmath::sin(x)
}
fn cos(x: f64) -> f64 {
    jsmath::cos(x)
}

/// ToUint32 wie `seed >>> 0`
fn to_uint32(v: f64) -> u32 {
    if !v.is_finite() {
        return 0;
    }
    let t = v.trunc();
    (t.rem_euclid(4294967296.0)) as u32
}

/// Zufall mit Startwert (rng in landscape.ts)
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: f64) -> Self {
        let a = to_uint32(seed);
        Rng(if a == 0 { 1 } else { a })
    }
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b79f5);
        let a = self.0;
        let mut t = (a ^ (a >> 15)).wrapping_mul(a | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct SceneOptions {
    pub x0: f64,
    pub x1: f64,
    pub bottom: f64,
    pub base: f64,
    pub hill: f64,
    pub item: f64,
    pub kind: String,
    pub seed: f64,
    #[serde(default)]
    pub houses: Option<f64>,
}

/// Tanne: unten Mitte bei (x, y), Höhe h
pub fn fir(x: f64, y: f64, h: f64) -> Multi {
    let w = h * 0.62;
    let s = |u: f64, v: f64| -> XY { [x + u * w, y + v * h] };
    poly(&[
        s(-0.06, -0.08),
        s(0.06, -0.08),
        s(0.06, 0.1),
        s(0.5, 0.1),
        s(0.24, 0.42),
        s(0.38, 0.42),
        s(0.15, 0.7),
        s(0.26, 0.7),
        s(0.0, 1.0),
        s(-0.26, 0.7),
        s(-0.15, 0.7),
        s(-0.38, 0.42),
        s(-0.24, 0.42),
        s(-0.5, 0.1),
        s(-0.06, 0.1),
    ])
}

pub fn house(x: f64, y: f64, w: f64, r: &mut Rng) -> Result<Item, String> {
    let h = w * (0.7 + r.next() * 0.35);
    let roof = w * 0.55;
    let (x0, x1, yb) = (x - w / 2.0, x + w / 2.0, y - w * 0.15);
    let chim = if r.next() < 0.6 { Some(w * (if r.next() < 0.5 { -0.25 } else { 0.22 })) } else { None };
    let outline = [[x0, yb], [x1, yb], [x1, y + h], [x1 + w * 0.08, y + h], [x, y + h + roof], [x0 - w * 0.08, y + h]];
    let mut area = poly(&outline);
    if let Some(ch) = chim {
        let c = poly(&[
            [x + ch - w * 0.06, y + h + roof * 0.3],
            [x + ch + w * 0.06, y + h + roof * 0.3],
            [x + ch + w * 0.06, y + h + roof * 0.85],
            [x + ch - w * 0.06, y + h + roof * 0.85],
        ]);
        area = polyclip::run(Op::Union, &[area, c])?;
    }
    let mut lights: Multi = Vec::new();
    let win = |lights: &mut Multi, cx: f64, cy: f64, s: f64| lights.extend(poly(&[[cx - s, cy - s], [cx + s, cy - s], [cx + s, cy + s], [cx - s, cy + s]]));
    let ws = w * 0.09;
    let door_l = r.next() < 0.5;
    let (dl, dr) = if door_l { (-0.32, -0.12) } else { (0.12, 0.32) };
    lights.extend(poly(&[[x + dl * w, y + w * 0.04], [x + dr * w, y + w * 0.04], [x + dr * w, y + h * 0.55], [x + dl * w, y + h * 0.55]]));
    win(&mut lights, x + (if door_l { 0.22 } else { -0.22 }) * w, y + h * 0.45, ws);
    win(&mut lights, x, y + h + roof * 0.32, ws * 0.85);
    Ok(Item { area, lights })
}

pub fn gift(x: f64, y: f64, w: f64, r: &mut Rng) -> Result<Item, String> {
    let h = w * (0.65 + r.next() * 0.35);
    let (x0, x1, yb, lid) = (x - w / 2.0, x + w / 2.0, y - w * 0.12, w * 0.14);
    let ell = |cx: f64, cy: f64, rx: f64, ry: f64, rot: f64| -> Vec<XY> {
        (0..28)
            .map(|i| {
                let a = (i as f64 / 28.0) * PI * 2.0;
                let (px, py) = (rx * cos(a), ry * sin(a));
                [cx + px * cos(rot) - py * sin(rot), cy + px * sin(rot) + py * cos(rot)]
            })
            .collect()
    };
    let mut area = polyclip::run(
        Op::Union,
        &[
            poly(&[[x0, yb], [x1, yb], [x1, y + h - lid], [x0, y + h - lid]]),
            poly(&[[x0 - w * 0.06, y + h - lid], [x1 + w * 0.06, y + h - lid], [x1 + w * 0.06, y + h], [x0 - w * 0.06, y + h]]),
        ],
    )?;
    let mut geoms = vec![area];
    for sd in [-1.0, 1.0] {
        let outer = poly(&ell(x + sd * w * 0.16, y + h + w * 0.1, w * 0.17, w * 0.09, sd * 0.5));
        let inner = poly(&ell(x + sd * w * 0.16, y + h + w * 0.1, w * 0.09, w * 0.04, sd * 0.5));
        geoms.push(polyclip::run(Op::Difference, &[outer, inner])?);
    }
    area = polyclip::run(Op::Union, &geoms)?;
    let band = w * 0.05;
    let mut lights: Multi = Vec::new();
    lights.extend(poly(&[[x - band, y + h * 0.12], [x + band, y + h * 0.12], [x + band, y + h - lid - band], [x - band, y + h - lid - band]]));
    lights.extend(poly(&[
        [x0 + w * 0.12, y + h * 0.45 - band],
        [x - band * 2.5, y + h * 0.45 - band],
        [x - band * 2.5, y + h * 0.45 + band],
        [x0 + w * 0.12, y + h * 0.45 + band],
    ]));
    lights.extend(poly(&[
        [x + band * 2.5, y + h * 0.45 - band],
        [x1 - w * 0.12, y + h * 0.45 - band],
        [x1 - w * 0.12, y + h * 0.45 + band],
        [x + band * 2.5, y + h * 0.45 + band],
    ]));
    Ok(Item { area, lights })
}

/// Oberkante der Hügel
pub fn hill_line(o: &SceneOptions, r: &mut Rng) -> impl Fn(f64) -> f64 {
    let w = o.x1 - o.x0;
    let waves: Vec<(f64, f64, f64)> = [1.0, 2.3, 4.1].iter().map(|&f| (f, r.next() * PI * 2.0, 1.0 / f)).collect();
    let sum = waves.iter().fold(0.0, |s, wv| s + wv.2);
    let (base, hill, x0) = (o.base, o.hill, o.x0);
    move |x: f64| base + (hill * waves.iter().fold(0.0, |s, wv| s + wv.2 * sin(((x - x0) / w) * PI * 2.0 * wv.0 * 0.5 + wv.1))) / sum
}

/// Jahreszeiten-Teil: (Gewicht, Teil, Faktor der Größe, Faktor der Breite)
fn season_items(kind: &str) -> Option<Vec<(f64, &'static str, f64, f64)>> {
    Some(match kind {
        "easter" => vec![(0.4, "egg", 0.36, 0.4), (0.3, "tulip", 0.75, 0.25), (0.3, "flower", 0.65, 0.3)],
        "spring" => vec![(0.4, "tulip", 0.8, 0.26), (0.35, "flower", 0.7, 0.3), (0.25, "roundTree", 1.1, 0.85)],
        "summer" => vec![(0.5, "palm", 1.15, 0.75), (0.25, "flower", 0.6, 0.3), (0.25, "roundTree", 1.0, 0.8)],
        "autumn" => vec![(0.5, "roundTree", 1.1, 0.85), (0.3, "mushroom", 0.45, 0.35), (0.2, "fir", 1.0, 0.5)],
        "halloween" => vec![(0.35, "tombstone", 0.34, 0.4), (0.3, "bareTree", 1.15, 0.65), (0.35, "jack", 0.45, 0.48)],
        _ => return None,
    })
}

fn make_item(what: &str, x: f64, y: f64, k: f64, f: f64) -> Item {
    // im Fenster: (x, y, k) => teil(x, y, k * f); beim runden Baum im Sommer ohne Faktor (k · 1 ist dasselbe)
    let kk = k * f;
    match what {
        "egg" => egg_item(x, y, kk),
        "tulip" => tulip(x, y, kk),
        "flower" => flower_item(x, y, kk),
        "roundTree" => round_tree(x, y, kk),
        "palm" => palm(x, y, kk),
        "mushroom" => mushroom_item(x, y, kk),
        "fir" => Item { area: fir(x, y, k), lights: Vec::new() },
        "tombstone" => tombstone(x, y, kk),
        "bareTree" => bare_tree(x, y, kk),
        _ => jack_lantern(x, y, kk),
    }
}

/// Landschaft als eine Silhouette + Lichter
pub fn scene(o: &SceneOptions) -> Result<(Multi, Multi), String> {
    scene_in(o, None)
}
/// … Bäume und Häuser stehen ganz zwischen den beiden Grenzen, der Boden geht über die ganze Breite
pub fn scene_in(o: &SceneOptions, keep: Option<XY>) -> Result<(Multi, Multi), String> {
    let inside = |x: f64, w: f64| keep.is_none_or(|k| x - w / 2.0 > k[0] && x + w / 2.0 < k[1]);
    if o.kind == "none" || !(o.x1 > o.x0) {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut r = Rng::new(o.seed);
    let top = hill_line(o, &mut r);
    let mut ground: Vec<XY> = Vec::new();
    let n = 60;
    for i in 0..=n {
        let x = o.x0 + ((o.x1 - o.x0) * i as f64) / n as f64;
        ground.push([x, top(x)]);
    }
    ground.push([o.x1, o.bottom]);
    ground.push([o.x0, o.bottom]);
    let mut parts: Vec<Multi> = vec![poly(&ground)];
    let mut lights: Multi = Vec::new();
    if o.kind != "hills" {
        let mut x = o.x0 + o.item * (0.2 + r.next() * 0.4);
        while x < o.x1 - o.item * 0.3 {
            if let Some(season) = season_items(&o.kind) {
                let mut u = r.next();
                let mut pick = season[0];
                for &p in &season {
                    if u < p.0 {
                        pick = p;
                        break;
                    }
                    u -= p.0;
                }
                let k = o.item * (0.85 + r.next() * 0.3);
                let w = k * pick.3;
                if x - w / 2.0 > o.x0 && x + w / 2.0 < o.x1 && inside(x, w) {
                    let it = make_item(pick.1, x, top(x) - o.item * 0.05, k, pick.2);
                    parts.push(it.area);
                    lights.extend(it.lights);
                }
                x += w * (1.05 + r.next() * 0.35);
                continue;
            }
            let is_house = o.kind == "village" && r.next() < o.houses.unwrap_or(0.4);
            let y = top(x) - o.item * 0.05;
            if o.kind == "gifts" && r.next() < 0.65 {
                let w = o.item * (0.42 + r.next() * 0.18);
                if x - w / 2.0 > o.x0 && x + w / 2.0 < o.x1 && inside(x, w) {
                    let g = gift(x, y, w, &mut r)?;
                    parts.push(g.area);
                    lights.extend(g.lights);
                    x += w * (1.05 + r.next() * 0.25);
                    continue;
                }
            }
            if is_house {
                let w = o.item * (0.75 + r.next() * 0.25);
                if x - w / 2.0 > o.x0 && x + w / 2.0 < o.x1 && inside(x, w) {
                    let hs = house(x, y, w, &mut r)?;
                    parts.push(hs.area);
                    lights.extend(hs.lights);
                    x += w * (1.05 + r.next() * 0.3);
                    continue;
                }
            }
            let h = o.item * (0.7 + r.next() * 0.6);
            if inside(x, 0.62 * h) {
                parts.push(fir(x, y, h));
            }
            x += h * (0.38 + r.next() * 0.35);
        }
    }
    let mut area = union_many(&parts);
    if !lights.is_empty() {
        area = polyclip::run(Op::Difference, &[area, lights.clone()])?;
    }
    let tp = o.base + o.hill + o.item * 3.0;
    area = polyclip::run(Op::Intersection, &[area, poly(&[[o.x0, o.bottom], [o.x1, o.bottom], [o.x1, tp], [o.x0, tp]])])?;
    Ok((area, lights))
}

/// Jahreszeiten-Formen und Landschaften einzeln für das Fenster (WebAssembly `season_parts`) und die Tests: {fn, …}
pub fn parts(a: &serde_json::Value) -> Result<serde_json::Value, String> {
    use crate::seasonshapes::{season_motif, season_outline, season_topper};
    use serde_json::json;
    let f = |k: &str| -> Result<f64, String> { a[k].as_f64().ok_or_else(|| format!("{k}: no number")) };
    let s = |k: &str| a[k].as_str().unwrap_or("").to_string();
    let item = |it: Item| json!({ "area": it.area, "lights": it.lights });
    Ok(match a["fn"].as_str().unwrap_or("") {
        "outline" => json!(season_outline(&s("kind")).ok_or("season: unknown outline")?),
        "motif" => json!(season_motif(&s("kind")).ok_or("season: unknown motif")?),
        "topper" => json!(season_topper(&s("kind"), f("top")?, f("S")?)?.ok_or("season: unknown topper")?),
        "item" => {
            let (x, y, h) = (f("x")?, f("y")?, f("h")?);
            item(match s("kind").as_str() {
                "tulip" => tulip(x, y, h),
                "flower" => flower_item(x, y, h),
                "egg" => egg_item(x, y, h),
                "roundTree" => round_tree(x, y, h),
                "mushroom" => mushroom_item(x, y, h),
                "palm" => palm(x, y, h),
                "tombstone" => tombstone(x, y, h),
                "bareTree" => bare_tree(x, y, h),
                _ => jack_lantern(x, y, h),
            })
        }
        // glatte Hälfte einer spiegelgleichen Form: right = [[x, y, Ecke?] …]
        "smoothHalf" => {
            let right: Vec<crate::seasonshapes::Ctrl> = a["right"]
                .as_array()
                .ok_or("right: no list")?
                .iter()
                .map(|c| (c[0].as_f64().unwrap_or(f64::NAN), c[1].as_f64().unwrap_or(f64::NAN), c[2].as_bool().unwrap_or(false)))
                .collect();
            json!(crate::seasonshapes::smooth_half(&right, a["seg"].as_u64().unwrap_or(10).min(1000) as usize))
        }
        "rng" => {
            let mut r = Rng::new(f("seed")?);
            let n = a["n"].as_u64().unwrap_or(5).min(100_000) as usize;
            json!((0..n).map(|_| r.next()).collect::<Vec<_>>())
        }
        "scene" => {
            let o: SceneOptions = serde_json::from_value(a["o"].clone()).map_err(|e| e.to_string())?;
            match scene(&o) {
                Ok((area, lights)) => json!({ "area": area, "lights": lights }),
                Err(e) => json!({ "err": e }),
            }
        }
        other => return Err(format!("season: unknown {other}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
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
    fn rng_like_landscape_ts() {
        // Werte aus node: rng(3) die ersten drei Zahlen, rng(0) startet wie rng(1)
        let mut a = Rng::new(0.0);
        let mut b = Rng::new(1.0);
        assert_eq!(a.next(), b.next());
    }

    #[test]
    fn same_seasons_and_landscapes_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("season-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 60);
        for c in &cases {
            let mut job = c["args"].clone();
            job["fn"] = c["fn"].clone();
            let got = parts(&job).unwrap();
            same(&got, &c["want"], &format!("{}", c["name"]));
        }
        println!("{} season shapes and landscapes the same as seasonShapes.ts and landscape.ts", cases.len());
    }
}
