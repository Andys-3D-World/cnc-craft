//! EIGENE LANDSCHAFTEN DES SCHICHT-ANHÄNGERS – weitere Silhouetten neben denen aus landscape.rs (dort sind sie Zwilling der
//! alten App und bleiben unverändert): Schneemänner, Laternen, Kerzen, Schlitten, Dorf mit Zaun, Hasen, Gruselhäuser,
//! Strand mit Sonnenschirmen, Ernte mit Kürbissen. Alles eigene, einfache Formen aus Kreisen, Ellipsen und Vielecken.
//! Wie landscape.rs: Hügel aus Sinuswellen, darauf die Teile nebeneinander, Zufall mit Startwert (gleiches seed = gleiche
//! Landschaft). Jedes Teil steht etwas im Boden, so hängt die Silhouette zusammen.

use crate::landscape::{fir, hill_line, house, scene_in, Rng, SceneOptions};
use crate::nameconnect::{union_many, XY};
use crate::polyclip::{self, Multi, Op};
use crate::seasonshapes::{bare_tree, egg_item, ellipse, mushroom_item, palm, poly, round_tree, stroke, tombstone, tulip, Item};
use std::f64::consts::PI;

/// Landschaften dieses Moduls (alle anderen rechnet landscape.rs)
pub const KINDS: [&str; 9] = ["snowmen", "lanterns", "candles", "sleigh", "fence", "bunnies", "spooky", "beach", "harvest"];

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Multi {
    poly(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

fn circle(cx: f64, cy: f64, r: f64) -> Multi {
    poly(&ellipse(cx, cy, r, r, 0.0, 40))
}

fn join(parts: Vec<Multi>) -> Multi {
    union_many(&parts)
}

/// Schneemann: drei Kugeln, Hut; unten Mitte bei (x, y), Höhe etwa k
pub fn snowman(x: f64, y: f64, k: f64) -> Item {
    let c1 = y + k * 0.17;
    let c2 = c1 + k * 0.29;
    let c3 = c2 + k * 0.21;
    let area = join(vec![
        circle(x, c1, k * 0.2),
        circle(x, c2, k * 0.15),
        circle(x, c3, k * 0.11),
        rect(x - k * 0.15, c3 + k * 0.07, x + k * 0.15, c3 + k * 0.11),
        rect(x - k * 0.09, c3 + k * 0.1, x + k * 0.09, c3 + k * 0.27),
        // Nase als kleiner Keil nach rechts
        poly(&[[x + k * 0.08, c3 - k * 0.02], [x + k * 0.22, c3 - k * 0.005], [x + k * 0.08, c3 + k * 0.02]]),
    ]);
    Item { area, lights: Vec::new() }
}

/// Straßenlaterne: Mast, Fuß, Kopf mit Fenster (Licht)
pub fn lamp(x: f64, y: f64, k: f64) -> Item {
    let area = join(vec![
        rect(x - k * 0.035, y - k * 0.05, x + k * 0.035, y + k * 0.82),
        rect(x - k * 0.08, y - k * 0.05, x + k * 0.08, y + k * 0.08),
        poly(&[[x - k * 0.07, y + k * 0.8], [x + k * 0.07, y + k * 0.8], [x + k * 0.12, y + k * 0.98], [x - k * 0.12, y + k * 0.98]]),
        poly(&[[x - k * 0.15, y + k * 0.97], [x + k * 0.15, y + k * 0.97], [x, y + k * 1.08]]),
    ]);
    let lights = rect(x - k * 0.05, y + k * 0.84, x + k * 0.05, y + k * 0.94);
    Item { area, lights }
}

/// Kerze mit Flamme (die Flamme steht etwas im Docht, so bleibt sie dran)
pub fn candle(x: f64, y: f64, k: f64) -> Item {
    let top = y + k * 0.62;
    let area = join(vec![
        rect(x - k * 0.1, y - k * 0.05, x + k * 0.1, top),
        // Wachstropfen am Rand
        poly(&ellipse(x - k * 0.08, top - k * 0.08, k * 0.035, k * 0.08, 0.0, 20)),
        poly(&ellipse(x, top + k * 0.1, k * 0.06, k * 0.13, 0.0, 28)),
    ]);
    Item { area, lights: Vec::new() }
}

/// Schlitten mit Kufe und einem Geschenk, Breite w (zeigt nach rechts)
pub fn sleigh(x: f64, y: f64, w: f64) -> Item {
    let k = w / 1.1;
    let area = join(vec![
        // Kufe mit Bogen vorn
        stroke([x - 0.5 * w, y - k * 0.02], [x + 0.42 * w, y - k * 0.02], k * 0.06),
        stroke([x + 0.42 * w, y - k * 0.02], [x + 0.53 * w, y + k * 0.14], k * 0.06),
        // Streben
        stroke([x - 0.32 * w, y], [x - 0.32 * w, y + k * 0.14], k * 0.05),
        stroke([x + 0.22 * w, y], [x + 0.22 * w, y + k * 0.14], k * 0.05),
        // Kasten mit hoher Lehne hinten
        poly(&[
            [x - 0.42 * w, y + k * 0.12],
            [x + 0.32 * w, y + k * 0.12],
            [x + 0.45 * w, y + k * 0.34],
            [x + 0.36 * w, y + k * 0.37],
            [x + 0.27 * w, y + k * 0.26],
            [x - 0.3 * w, y + k * 0.26],
            [x - 0.38 * w, y + k * 0.5],
            [x - 0.48 * w, y + k * 0.5],
        ]),
        // Geschenk im Schlitten
        rect(x - 0.22 * w, y + k * 0.24, x + 0.04 * w, y + k * 0.46),
        rect(x - 0.25 * w, y + k * 0.44, x + 0.07 * w, y + k * 0.5),
    ]);
    Item { area, lights: Vec::new() }
}

/// sitzender Hase (schaut nach rechts)
pub fn bunny(x: f64, y: f64, k: f64) -> Item {
    let area = join(vec![
        poly(&ellipse(x, y + k * 0.16, k * 0.22, k * 0.18, 0.0, 36)),
        circle(x + k * 0.17, y + k * 0.36, k * 0.11),
        poly(&ellipse(x + k * 0.12, y + k * 0.55, k * 0.04, k * 0.15, 0.25, 24)),
        poly(&ellipse(x + k * 0.22, y + k * 0.54, k * 0.04, k * 0.14, -0.15, 24)),
        circle(x - k * 0.22, y + k * 0.2, k * 0.06),
    ]);
    Item { area, lights: Vec::new() }
}

/// schiefes Gruselhaus mit hellen Fenstern, Breite w
pub fn crooked(x: f64, y: f64, w: f64) -> Item {
    let area = poly(&[
        [x - 0.3 * w, y - 0.05 * w],
        [x + 0.3 * w, y - 0.05 * w],
        [x + 0.33 * w, y + 0.7 * w],
        [x + 0.42 * w, y + 0.72 * w],
        [x + 0.06 * w, y + 1.18 * w],
        [x - 0.4 * w, y + 0.8 * w],
        [x - 0.31 * w, y + 0.76 * w],
    ]);
    let mut lights = poly(&[[x - 0.18 * w, y + 0.38 * w], [x - 0.04 * w, y + 0.4 * w], [x - 0.05 * w, y + 0.55 * w], [x - 0.19 * w, y + 0.53 * w]]);
    lights.extend(poly(&[[x + 0.06 * w, y + 0.02 * w], [x + 0.2 * w, y + 0.02 * w], [x + 0.2 * w, y + 0.3 * w], [x + 0.06 * w, y + 0.3 * w]]));
    Item { area, lights }
}

/// Sonnenschirm: Stange und gewölbtes Dach
pub fn parasol(x: f64, y: f64, k: f64) -> Item {
    let (cx, cy, r) = (x + k * 0.04, y + k * 0.72, k * 0.36);
    let mut roof: Vec<XY> = (0..=24).map(|i| {
        let a = PI * i as f64 / 24.0;
        [cx + r * a.cos(), cy + r * 0.55 * a.sin()]
    }).collect();
    // Unterkante (von links nach rechts) mit drei Bögen nach unten
    for i in 0..3 {
        roof.push([cx - r + 2.0 * r * (i as f64 + 0.5) / 3.0, cy - r * 0.1]);
        if i < 2 {
            roof.push([cx - r + 2.0 * r * (i + 1) as f64 / 3.0, cy]);
        }
    }
    let area = join(vec![stroke([x, y - k * 0.05], [cx, cy + r * 0.3], k * 0.045), poly(&roof)]);
    Item { area, lights: Vec::new() }
}

/// Kürbis aus drei Ellipsen mit Stiel, Breite w
pub fn pumpkin(x: f64, y: f64, w: f64) -> Item {
    let cy = y + w * 0.27;
    let area = join(vec![
        poly(&ellipse(x - w * 0.18, cy, w * 0.24, w * 0.29, 0.0, 32)),
        poly(&ellipse(x + w * 0.18, cy, w * 0.24, w * 0.29, 0.0, 32)),
        poly(&ellipse(x, cy + w * 0.01, w * 0.3, w * 0.31, 0.0, 32)),
        poly(&[[x - w * 0.04, cy + w * 0.25], [x + w * 0.05, cy + w * 0.25], [x + w * 0.09, cy + w * 0.46], [x + w * 0.01, cy + w * 0.46]]),
    ]);
    Item { area, lights: Vec::new() }
}

/// Teile je Landschaft: (Gewicht, Teil, Faktor der Größe, Faktor der Breite)
fn items_of(kind: &str) -> Vec<(f64, &'static str, f64, f64)> {
    match kind {
        "snowmen" => vec![(0.45, "snowman", 0.95, 0.44), (0.55, "fir", 1.0, 0.5)],
        "lanterns" => vec![(0.35, "lamp", 1.1, 0.34), (0.3, "house", 0.85, 0.85), (0.35, "fir", 1.0, 0.5)],
        "candles" => vec![(0.75, "candle", 0.85, 0.26), (0.25, "fir", 0.9, 0.5)],
        "sleigh" | "fence" => vec![(0.4, "house", 0.85, 0.85), (0.6, "fir", 1.0, 0.5)],
        "bunnies" => vec![(0.45, "bunny", 0.6, 0.52), (0.3, "tulip", 0.75, 0.25), (0.25, "egg", 0.36, 0.4)],
        "spooky" => vec![(0.35, "crooked", 0.7, 0.85), (0.35, "bareTree", 1.15, 0.65), (0.3, "tombstone", 0.34, 0.4)],
        "beach" => vec![(0.45, "parasol", 0.95, 0.76), (0.55, "palm", 1.15, 0.75)],
        _ => vec![(0.45, "pumpkin", 0.5, 0.55), (0.3, "roundTree", 1.1, 0.85), (0.25, "mushroom", 0.45, 0.35)],
    }
}

fn make(what: &str, x: f64, y: f64, kk: f64, r: &mut Rng) -> Result<Item, String> {
    Ok(match what {
        "snowman" => snowman(x, y, kk),
        "lamp" => lamp(x, y, kk),
        "candle" => candle(x, y, kk),
        "house" => house(x, y, kk, r)?,
        "fir" => Item { area: fir(x, y, kk), lights: Vec::new() },
        "bunny" => bunny(x, y, kk),
        "tulip" => tulip(x, y, kk),
        "egg" => egg_item(x, y, kk),
        "crooked" => crooked(x, y, kk),
        "bareTree" => bare_tree(x, y, kk),
        "tombstone" => tombstone(x, y, kk),
        "parasol" => parasol(x, y, kk),
        "palm" => palm(x, y, kk),
        "pumpkin" => pumpkin(x, y, kk),
        "roundTree" => round_tree(x, y, kk),
        _ => mushroom_item(x, y, kk),
    })
}

/// Zaun über die ganze Breite: Latten mit Spitze, zwei Querlatten entlang der Hügel
fn fence(o: &SceneOptions, top: &dyn Fn(f64) -> f64) -> Multi {
    let h = o.item * 0.3;
    let lw = mx(0.6, o.item * 0.055);
    let step = o.item * 0.14;
    let mut parts = Vec::new();
    let mut x = o.x0 + step * 0.5;
    while x < o.x1 {
        let y = top(x) - o.item * 0.04;
        parts.push(poly(&[[x - lw / 2.0, y], [x + lw / 2.0, y], [x + lw / 2.0, y + h], [x, y + h + lw * 0.7], [x - lw / 2.0, y + h]]));
        x += step;
    }
    for (a, b) in [(0.3, 0.42), (0.68, 0.8)] {
        let n = 40;
        let xs: Vec<f64> = (0..=n).map(|i| o.x0 + (o.x1 - o.x0) * i as f64 / n as f64).collect();
        let mut band: Vec<XY> = xs.iter().map(|&x| [x, top(x) - o.item * 0.04 + h * a]).collect();
        band.extend(xs.iter().rev().map(|&x| [x, top(x) - o.item * 0.04 + h * b]));
        parts.push(poly(&band));
    }
    join(parts)
}

fn mx(a: f64, b: f64) -> f64 {
    if a > b { a } else { b }
}

/// Landschaft als eine Silhouette + Lichter: eigene Arten hier, alle übrigen aus landscape.rs
pub fn layer_scene(o: &SceneOptions) -> Result<(Multi, Multi), String> {
    layer_scene_in(o, None)
}
/// … die Teile stehen ganz zwischen den beiden Grenzen, der Boden geht über die ganze Breite
pub fn layer_scene_in(o: &SceneOptions, keep: Option<XY>) -> Result<(Multi, Multi), String> {
    if !KINDS.contains(&o.kind.as_str()) {
        return scene_in(o, keep);
    }
    if !(o.x1 > o.x0) {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut r = Rng::new(o.seed);
    let top = hill_line(o, &mut r);
    let n = 60;
    let mut ground: Vec<XY> = (0..=n).map(|i| {
        let x = o.x0 + (o.x1 - o.x0) * i as f64 / n as f64;
        [x, top(x)]
    }).collect();
    ground.push([o.x1, o.bottom]);
    ground.push([o.x0, o.bottom]);
    let mut parts: Vec<Multi> = vec![poly(&ground)];
    let mut lights: Multi = Vec::new();
    // Schlitten: einer in der Mitte, die übrigen Teile lassen ihm Platz
    let mut keep_free: Option<(f64, f64)> = None;
    if o.kind == "sleigh" {
        let w = o.item * 1.25;
        let cx = (o.x0 + o.x1) / 2.0 + (r.next() - 0.5) * o.item * 0.4;
        if cx - w / 2.0 > o.x0 && cx + w / 2.0 < o.x1 {
            let it = sleigh(cx, top(cx), w);
            parts.push(it.area);
            keep_free = Some((cx - w * 0.6, cx + w * 0.65));
        }
    }
    let list = items_of(&o.kind);
    let mut x = o.x0 + o.item * (0.2 + r.next() * 0.4);
    while x < o.x1 - o.item * 0.3 {
        let mut u = r.next();
        let mut pick = list[0];
        for &p in &list {
            if u < p.0 {
                pick = p;
                break;
            }
            u -= p.0;
        }
        let k = o.item * (0.85 + r.next() * 0.3);
        let w = k * pick.3;
        let free = keep_free.is_none_or(|(a, b)| x + w / 2.0 < a || x - w / 2.0 > b);
        let inside = keep.is_none_or(|k| x - w / 2.0 > k[0] && x + w / 2.0 < k[1]);
        if free && inside && x - w / 2.0 > o.x0 && x + w / 2.0 < o.x1 {
            let it = make(pick.1, x, top(x) - o.item * 0.05, k * pick.2, &mut r)?;
            parts.push(it.area);
            lights.extend(it.lights);
        }
        x += w * (1.05 + r.next() * 0.35);
    }
    if o.kind == "fence" {
        parts.push(fence(o, &top));
    }
    let mut area = union_many(&parts);
    if !lights.is_empty() {
        area = polyclip::run(Op::Difference, &[area, lights.clone()])?;
    }
    let tp = o.base + o.hill + o.item * 3.0;
    area = polyclip::run(Op::Intersection, &[area, rect(o.x0, o.bottom, o.x1, tp)])?;
    Ok((area, lights))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nameconnect::bounds;

    fn opts(kind: &str, seed: f64) -> SceneOptions {
        SceneOptions { x0: -30.0, x1: 30.0, bottom: -5.0, base: 5.0, hill: 2.0, item: 18.0, kind: kind.into(), seed, houses: None }
    }

    #[test]
    fn every_own_scene_is_one_piece_inside_its_box() {
        for kind in KINDS {
            for seed in [1.0, 5.0, 99.0] {
                let (a, _) = layer_scene(&opts(kind, seed)).unwrap();
                assert!(!a.is_empty(), "{kind} {seed}");
                // the silhouette hangs together (items stand in the ground)
                assert_eq!(a.len(), 1, "{kind} seed {seed}: {} pieces", a.len());
                let b = bounds(&a);
                assert!(b.x0 >= -30.0 - 1e-6 && b.x1 <= 30.0 + 1e-6 && b.y0 >= -5.0 - 1e-6, "{kind} {b:?}");
                // something stands up above the hills
                assert!(b.y1 > 5.0 + 2.0 + 18.0 * 0.25, "{kind} seed {seed}: only {b:?}");
            }
        }
    }

    #[test]
    fn same_seed_same_scene_and_old_kinds_go_to_landscape() {
        assert_eq!(layer_scene(&opts("snowmen", 3.0)).unwrap(), layer_scene(&opts("snowmen", 3.0)).unwrap());
        assert_ne!(layer_scene(&opts("snowmen", 3.0)).unwrap(), layer_scene(&opts("snowmen", 4.0)).unwrap());
        assert_eq!(layer_scene(&opts("village", 3.0)).unwrap(), crate::landscape::scene(&opts("village", 3.0)).unwrap());
        // mit Grenzen: Die Bäume stehen nur in der Mitte, der Boden geht bis zum Rand
        for kind in ["trees", "snowmen", "summer", "village"] {
            let (a, _) = layer_scene_in(&opts(kind, 3.0), Some([-15.0, 15.0])).unwrap();
            let high = a.iter().flatten().flatten().filter(|q| q[1] > 7.5);
            assert!(high.clone().count() > 3 && high.clone().all(|q| q[0].abs() <= 15.2), "{kind}: {:?}", high.map(|q| q[0]).fold(0.0, |m: f64, x| m.max(x.abs())));
            assert!((bounds(&a).x1 - 30.0).abs() < 1e-6);
        }
    }
}
