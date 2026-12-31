//! KLEINE TEILE – Zwilling von `src/smallParts.ts`: Etikett (runde Ecken, 0–2 Löcher), Schlüsselanhänger (Pille, rund,
//! eckig, mit Öse) und Fotorahmen in drei Lagen (glatt, rund, gewellt; Aufhänger). Die Einstellungen kommen so aus dem
//! Fenster, wie `build` in smallPartsGen.ts sie liest. Nur Vergleich beim Einfügen; eingefügt wird weiter, was das
//! Fenster gerechnet hat. Fälle: `tests/fixtures/smallparts-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::photoshape as photo;
use crate::polyclip::{self, Multi, Op};
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::PI;

type XY = [f64; 2];

fn close(r: &[XY]) -> Vec<XY> {
    let mut v = r.to_vec();
    if let Some(&f) = r.first() {
        v.push(f);
    }
    v
}

fn rounded_rect(x0: f64, y0: f64, x1: f64, y1: f64, r_in: f64) -> Vec<XY> {
    let r = mx(0.0, mn(mn(r_in, (x1 - x0) / 2.0), (y1 - y0) / 2.0));
    if r < 1e-6 {
        return vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    }
    let n = mx(6.0, (r * 2.0).ceil());
    let mut out = Vec::new();
    for (cx, cy, a0) in [(x1 - r, y0 + r, -90.0), (x1 - r, y1 - r, 0.0), (x0 + r, y1 - r, 90.0), (x0 + r, y0 + r, 180.0)] {
        let mut i = 0.0;
        while i <= n {
            let a = ((a0 + (90.0 * i) / n) * PI) / 180.0;
            out.push([cx + r * jsmath::cos(a), cy + r * jsmath::sin(a)]);
            i += 1.0;
        }
    }
    out
}

fn circle_ring(cx: f64, cy: f64, r: f64) -> Vec<XY> {
    let n = mx(24.0, mn(96.0, (r * 8.0).ceil()));
    let mut out = Vec::new();
    let mut i = 0.0;
    while i < n {
        let a = (i / n) * PI * 2.0;
        out.push([cx + r * jsmath::cos(a), cy + r * jsmath::sin(a)]);
        i += 1.0;
    }
    out
}

fn part(key: &str, cut: &Multi, text_box: Option<[f64; 4]>) -> Value {
    json!({ "key": key, "cut": cut, "textBox": text_box.map(|b| json!({ "x0": b[0], "y0": b[1], "x1": b[2], "y1": b[3] })) })
}

#[derive(Deserialize, Clone, Debug)]
pub struct Job {
    pub kind: String,
    pub v: Value,
}

fn num(v: &Value, k: &str) -> f64 {
    match &v[k] {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => s.trim().parse().unwrap_or(if s.trim().is_empty() { 0.0 } else { f64::NAN }),
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Null => 0.0,
        _ => f64::NAN,
    }
}

fn label_part(v: &Value) -> Value {
    let (width, height, radius, hole_d, holes) = (num(v, "width"), num(v, "height"), num(v, "radius"), num(v, "holeD"), num(v, "holes"));
    let shape = v["shape"].as_str().unwrap_or("rect");
    if let Some(p) = crate::signshape::outline(shape, width, height, radius) {
        return shaped_label(shape, p, hole_d, holes);
    }
    let (w, h, r) = (width / 2.0, height / 2.0, hole_d / 2.0);
    let mut warnings: Vec<&str> = Vec::new();
    let edge = mx(2.0, hole_d * 0.75);
    let inset = edge + r;
    let spots: Vec<XY> = if holes == 0.0 || !(hole_d > 0.0) {
        Vec::new()
    } else if holes == 1.0 {
        vec![[-w + inset, 0.0]]
    } else {
        vec![[-w + inset, 0.0], [w - inset, 0.0]]
    };
    if !spots.is_empty() && (2.0 * inset >= height + hole_d * 0.5 || inset * (if holes == 2.0 { 2.0 } else { 1.0 }) >= width * 0.6) {
        warnings.push("part.warn.holeBig");
    }
    let b = [
        -w + if spots.is_empty() { edge } else { inset + r + 1.0 },
        -h + edge,
        w - if holes == 2.0 && !spots.is_empty() { inset + r + 1.0 } else { edge },
        h - edge,
    ];
    let mut rings = vec![close(&rounded_rect(-w, -h, w, h, radius))];
    rings.extend(spots.iter().map(|&[x, y]| close(&circle_ring(x, y, r))));
    let tb = if b[2] > b[0] && b[3] > b[1] { Some(b) } else { None };
    json!({ "parts": [part("label", &vec![rings], tb)], "warnings": warnings })
}

/// Etikett in einer anderen Form als dem Rechteck. Passen die Löcher nicht mit dem üblichen Abstand zum Rand, dann mit 1 mm und Warnung
fn shaped_label(shape: &str, p: Vec<XY>, hole_d: f64, holes: f64) -> Value {
    use crate::signshape as sign;
    let (edge, r) = (mx(2.0, hole_d * 0.75), hole_d / 2.0);
    let n = if hole_d > 0.0 { holes.clamp(0.0, 2.0) as usize } else { 0 };
    let mut warnings: Vec<&str> = Vec::new();
    let mut spots = sign::holes(shape, &p, n, edge + r);
    if spots.len() < n {
        spots = sign::holes(shape, &p, n, r + 1.0);
        warnings.push("part.warn.holeBig");
    }
    let tb = sign::text_field(shape, &p, &spots, r, edge);
    let mut rings = vec![close(&p)];
    rings.extend(spots.iter().map(|&[x, y]| close(&circle_ring(x, y, r))));
    json!({ "parts": [part("label", &vec![rings], tb)], "warnings": warnings })
}

fn keychain_part(v: &Value) -> Result<Value, String> {
    let shape = v["shape"].as_str().unwrap_or("");
    let (width, height, hole_d, ring) = (num(v, "width"), num(v, "height"), num(v, "holeD"), num(v, "ring"));
    let mut warnings: Vec<&str> = Vec::new();
    let w = width / 2.0;
    let h = (if shape == "round" { width } else { height }) / 2.0;
    let r = hole_d / 2.0;
    let heart = shape == "heart";
    let own = if heart { None } else { crate::contours::contour(shape, width) };
    let body = if let Some(r) = &own {
        r.clone()
    } else if shape == "round" {
        circle_ring(0.0, 0.0, w)
    } else if heart {
        // Herz so breit wie eingestellt (Höhe ergibt sich); Öse oben in der Mitte in der Kerbe
        heart_in(w, w)
    } else {
        rounded_rect(-w, -h, w, h, if shape == "pill" { h } else { mn(w, h) * 0.2 })
    };
    let eye_r = r + ring;
    let (eye_x, eye_y) = if heart {
        let dip = body.iter().filter(|q| q[0].abs() < w * 0.03).fold(f64::NEG_INFINITY, |a, q| a.max(q[1]));
        (0.0, dip + r * 0.6)
    } else if let Some(b) = &own {
        eye(b, r, eye_r)
    } else {
        (-w - r * 0.3, 0.0)
    };
    let outer = polyclip::run(Op::Union, &[vec![vec![close(&body)]], vec![vec![close(&circle_ring(eye_x, eye_y, eye_r))]]])?;
    if ring < 2.0 {
        warnings.push("part.warn.ringThin");
    }
    let hole = close(&circle_ring(eye_x, eye_y, r));
    let m = if shape == "round" { w * 0.72 } else if heart { w * 0.5 } else { w - mn(w, h) * 0.3 };
    let hb = if shape == "round" { w * 0.42 } else if heart { w * 0.22 } else { h * 0.68 };
    let cut: Multi = outer
        .into_iter()
        .enumerate()
        .map(|(i, mut p)| {
            if i == 0 {
                p.push(hole.clone());
            }
            p
        })
        .collect();
    let tb = if let Some(b) = &own {
        crate::contours::field(b, 2.4, 1.5).unwrap_or([-m, -hb, m, hb])
    } else if heart { [-m, -hb * 0.6, m, hb * 1.4] } else { [-m + mx(0.0, eye_x + eye_r + 1.0 + m), -hb, m, hb] };
    Ok(json!({ "parts": [part("keychain", &cut, Some(tb))], "warnings": warnings }))
}

/// Mitte der Öse oben auf einer Form: in der Kerbe zwischen Ohren, an einer Spitze so weit unten, dass genug Holz daran hängt
fn eye(body: &[XY], r: f64, eye_r: f64) -> (f64, f64) {
    let top = crate::contours::top(body);
    let wide = |y: f64| [-1.0, 1.0].iter().all(|s| crate::motifs::gap(body, [s * 0.7 * eye_r, y]) >= 0.0);
    let mut y = top + r * 0.6;
    while y > top - 2.0 * eye_r && !wide(y - 0.8 * eye_r) {
        y -= 0.1;
    }
    (0.0, y)
}

fn scallop_rect(w: f64, h: f64, d: f64) -> Vec<XY> {
    let side = |ax: f64, ay: f64, bx: f64, by: f64, nx: f64, ny: f64| -> Vec<XY> {
        let l = hypot2(bx - ax, by - ay);
        let bumps = mx(2.0, js_round(l / (d * 4.0)));
        let steps = bumps * 10.0;
        let mut out = Vec::new();
        let mut i = 0.0;
        while i < steps {
            let u = i / steps;
            let k = jsmath::sin(u * bumps * PI).abs() * d;
            out.push([ax + (bx - ax) * u + nx * k, ay + (by - ay) * u + ny * k]);
            i += 1.0;
        }
        out
    };
    let mut out = side(-w, -h, w, -h, 0.0, -1.0);
    out.extend(side(w, -h, w, h, 1.0, 0.0));
    out.extend(side(w, h, -w, h, 0.0, 1.0));
    out.extend(side(-w, h, -w, -h, -1.0, 0.0));
    out
}

/// Rand aus lauter gleichen Bögen (Wellenrand verallgemeinert): `prof(f)` = Höhe 0 … 1 über einem Bogen (f = 0 … 1),
/// `len` = Länge eines Bogens. Die Ecken des Rechtecks (±w, ±h) liegen innen, die Bögen gehen um `d` nach außen
pub fn bump_rect(w: f64, h: f64, d: f64, len: f64, prof: fn(f64) -> f64) -> Vec<XY> {
    let side = |ax: f64, ay: f64, bx: f64, by: f64, nx: f64, ny: f64| -> Vec<XY> {
        let l = hypot2(bx - ax, by - ay);
        let bumps = mx(2.0, js_round(l / len));
        let steps = bumps * 16.0;
        (0..steps as usize)
            .map(|i| {
                let u = i as f64 / steps;
                let k = prof((u * bumps).fract()) * d;
                [ax + (bx - ax) * u + nx * k, ay + (by - ay) * u + ny * k]
            })
            .collect()
    };
    let mut out = side(-w, -h, w, -h, 0.0, -1.0);
    out.extend(side(w, -h, w, h, 1.0, 0.0));
    out.extend(side(w, h, -w, h, 0.0, 1.0));
    out.extend(side(-w, h, -w, -h, -1.0, 0.0));
    out
}

/// Blüten (Frühling): halbe Kreise
pub fn prof_petal(f: f64) -> f64 {
    (1.0 - (2.0 * f - 1.0).powi(2)).max(0.0).sqrt()
}
/// Sonnenstrahlen (Sommer): spitze Zacken
fn prof_sun(f: f64) -> f64 {
    1.0 - (2.0 * f - 1.0).abs()
}
/// Blätter (Herbst): bauchig mit Spitze
fn prof_leaf(f: f64) -> f64 {
    (1.0 - (2.0 * f - 1.0).abs()).powf(0.55)
}

/// Zufall 0 … 1, immer gleich für gleiches i (Schneehaube soll nicht bei jedem Öffnen anders sein)
fn wobble(i: usize) -> f64 {
    let x = ((i as f64 + 1.0) * 12.9898).sin() * 43758.5453;
    x - x.floor()
}

/// Winter: Rahmen mit runden Ecken und einer Schneehaube oben, die etwas über die Seiten hängt
fn snow_rect(ow: f64, oh: f64, border: f64) -> Result<Vec<XY>, String> {
    let base = rounded_rect(-ow, -oh, ow, oh, border * 0.5);
    let d = border * 0.45;
    let (x0, x1) = (-ow - d * 0.35, ow + d * 0.35);
    let bumps = mx(3.0, js_round((x1 - x0) / (border * 1.1))) as usize;
    let mut cap: Vec<XY> = vec![[x1, oh - border * 0.35]];
    let steps = bumps * 14;
    for i in 0..=steps {
        let u = i as f64 / steps as f64;
        let b = ((u * bumps as f64) as usize).min(bumps - 1);
        let f = u * bumps as f64 - b as f64;
        let k = d * (0.45 + 0.55 * wobble(b)) * (std::f64::consts::PI * f).sin().powf(0.7);
        cap.push([x1 + (x0 - x1) * u, oh + k]);
    }
    cap.push([x0, oh - border * 0.35]);
    let u = polyclip::run(Op::Union, &[vec![vec![close(&base)]], vec![vec![close(&cap)]]])?;
    let mut ring = u.into_iter().next().and_then(|p| p.into_iter().next()).ok_or("snow")?;
    ring.pop();
    Ok(ring)
}

/// Punkt in einem Ring (gerade/ungerade)
#[cfg(test)]
fn in_ring(p: XY, r: &[XY]) -> bool {
    let mut inside = false;
    let n = r.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (r[i], r[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Rechteck (am Rand entlang abgetastet) liegt ganz im Ring
#[cfg(test)]
fn rect_in(r: &[XY], x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
    (0..=12).all(|i| {
        let t = i as f64 / 12.0;
        [[x0 + (x1 - x0) * t, y0], [x0 + (x1 - x0) * t, y1], [x0, y0 + (y1 - y0) * t], [x1, y0 + (y1 - y0) * t]].iter().all(|&p| in_ring(p, r))
    })
}

/// Liebe/Valentinstag: Herz, das genau in das Rechteck (±w, ±h) passt (so breit oder so hoch wie möglich, mittig)
fn heart_in(w: f64, h: f64) -> Vec<XY> {
    let unit: Vec<XY> = (0..160)
        .map(|i| {
            let t = i as f64 / 160.0 * PI * 2.0;
            let s = jsmath::sin(t);
            [16.0 * s * s * s, 13.0 * jsmath::cos(t) - 5.0 * jsmath::cos(2.0 * t) - 2.0 * jsmath::cos(3.0 * t) - jsmath::cos(4.0 * t)]
        })
        .collect();
    let (y0, y1) = unit.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q[1]), b.max(q[1])));
    let k = mn(2.0 * w / 32.0, 2.0 * h / (y1 - y0));
    let c = -(y0 + y1) / 2.0 * k;
    unit.iter().map(|q| [q[0] * k, q[1] * k + c]).collect()
}

/// Feld für einen Text auf der Vorderseite unter (`bottom`) oder über (`top`) dem Fenster, ganz im Umriss
fn text_box(outline: &[XY], wx: f64, wy: f64, at: &str) -> Option<[f64; 4]> {
    let (ymin, ymax) = outline.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q[1]), b.max(q[1])));
    let m = 1.5;
    let (mut y0, mut y1) = if at == "top" { (wy + m, ymax - m) } else { (ymin + m, -wy - m) };
    let mut hw = wx;
    for _ in 0..80 {
        if y1 - y0 < 3.0 || hw < 5.0 {
            return None;
        }
        // überall 1 mm vom Rand, auch zwischen zwei Bögen
        let free = |t: f64| [[-hw + 2.0 * hw * t, y0], [-hw + 2.0 * hw * t, y1], [-hw, y0 + (y1 - y0) * t], [hw, y0 + (y1 - y0) * t]].iter().all(|q| crate::motifs::side(outline, *q, 1.0) == Some(true));
        if (0..=60).all(|i| free(i as f64 / 60.0)) {
            return Some([-hw, y0, hw, y1]);
        }
        hw *= 0.94;
        if at == "top" { y1 -= (y1 - y0) * 0.04 } else { y0 += (y1 - y0) * 0.04 }
    }
    None
}

/// Fuß zum Hinstellen: steht hochkant, der Rahmen steckt im schrägen Schlitz (lehnt 12° nach hinten).
/// `thick` = Dicke aller Lagen zusammen; `oh` = halbe Höhe des Rahmens (für die Länge des Fußes)
fn foot(thick: f64, oh: f64) -> Result<Multi, String> {
    let l = mn(130.0, mx(50.0, oh * 0.9));
    let h = mx(18.0, thick * 2.2);
    let depth = mx(8.0, h * 0.55);
    let a = 12f64.to_radians();
    let ws = thick + 0.3;
    let (dx, dy) = (jsmath::sin(a), jsmath::cos(a));
    let (nx, ny) = (dy, -dx);
    let b = [-l * 0.12, h - depth];
    let far = depth + 8.0;
    let slot = vec![
        [b[0] - nx * ws / 2.0, b[1] - ny * ws / 2.0],
        [b[0] + nx * ws / 2.0, b[1] + ny * ws / 2.0],
        [b[0] + nx * ws / 2.0 + dx * far, b[1] + ny * ws / 2.0 + dy * far],
        [b[0] - nx * ws / 2.0 + dx * far, b[1] - ny * ws / 2.0 + dy * far],
    ];
    let body = rounded_rect(-l / 2.0, 0.0, l / 2.0, h, h * 0.6);
    polyclip::run(Op::Difference, &[vec![vec![close(&body)]], vec![vec![close(&slot)]]])
}

fn frame_part(v: &Value) -> Result<Value, String> {
    let (photo_w, photo_h, border, overlap, clear) = (num(v, "photoW"), num(v, "photoH"), num(v, "border"), num(v, "overlap"), num(v, "clear"));
    let style = v["style"].as_str().unwrap_or("");
    let flag = |k: &str| match &v[k] {
        Value::Bool(b) => *b,
        Value::Null => false,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    };
    let hanger = flag("hanger");
    let mut warnings: Vec<&str> = Vec::new();
    let (pw, ph) = (photo_w / 2.0 + clear, photo_h / 2.0 + clear);
    let (ow, oh) = (photo_w / 2.0 + border, photo_h / 2.0 + border);
    let (wx, wy) = (photo_w / 2.0 - overlap, photo_h / 2.0 - overlap);
    if border - clear < 5.0 {
        warnings.push("part.warn.borderThin");
    }
    // neue Stile (Jahreszeiten, Herz): nach außen gewölbt, der Einschub muss bis über den höchsten Punkt reichen
    let figure = photo::is_figure(style);
    let new_style = figure || matches!(style, "petals" | "sun" | "leaves" | "snow" | "heart");
    let mut outline = match style {
        "scallop" => scallop_rect(ow - border * 0.15, oh - border * 0.15, border * 0.15),
        "petals" => bump_rect(ow - border * 0.25, oh - border * 0.25, border * 0.25, border * 0.62, prof_petal),
        "sun" => bump_rect(ow - border * 0.3, oh - border * 0.3, border * 0.3, border * 0.45, prof_sun),
        "leaves" => bump_rect(ow - border * 0.3, oh - border * 0.3, border * 0.3, border * 0.8, prof_leaf),
        "snow" => snow_rect(ow, oh, border)?,
        "heart" => heart_in(ow, oh),
        _ => match photo::outline(style, [pw, ph], [ow, oh], border) {
            Some(p) => p,
            None => rounded_rect(-ow, -oh, ow, oh, if style == "rounded" { border * 0.8 } else { 0.0 }),
        },
    };
    if flag("stand") {
        // Figuren haben unten oft keine gerade Kante: so viel abschneiden, dass sie auf den Füßen steht
        if figure {
            outline = photo::stand_flat(outline, mx(50.0, photo_w * 0.7), -ph - 5.0);
        } else if style == "heart" {
            warnings.push("part.warn.standTip");
        }
    }
    let win_r = if figure || matches!(style, "rounded" | "petals" | "snow" | "heart" | "waves") { mn(mn(border * 0.5, wx), wy) } else { 0.0 };
    let hangers: Vec<Vec<XY>> = if hanger && style == "heart" {
        // Herz: je ein Loch mitten in den Bögen oben, eine halbe Rahmenbreite unter dem Rand
        let half = outline.iter().fold(0.0, |a: f64, q| a.max(q[0].abs()));
        let hx = half * 0.5;
        let near = |x: f64| outline.iter().filter(|q| q[1] > 0.0).min_by(|a, b| (a[0] - x).abs().total_cmp(&(b[0] - x).abs())).map_or(oh, |q| q[1]);
        vec![close(&circle_ring(-hx, near(-hx) - border / 2.0, 2.0)), close(&circle_ring(hx, near(hx) - border / 2.0, 2.0))]
    } else if hanger && (figure || photo::EDGES.contains(&style)) {
        let two = [6.0, 5.0, 4.2, 3.5].iter().find_map(|near| photo::hang_pair(&outline, [pw, ph], *near));
        if two.is_none() {
            warnings.push("part.warn.noHanger");
        }
        two.into_iter().flatten().map(|q| close(&circle_ring(q[0], q[1], 2.0))).collect()
    } else if hanger {
        vec![close(&circle_ring(-ow * 0.5, oh - border / 2.0, 2.0)), close(&circle_ring(ow * 0.5, oh - border / 2.0, 2.0))]
    } else {
        Vec::new()
    };
    let top = if new_style { outline.iter().fold(oh, |a, q| a.max(q[1])) + 5.0 } else { oh + 5.0 };
    // Herz: Fenster und Einschub sind auch Herzen (das Foto wird in Herzform zugeschnitten); der Einschub ist oben so
    // breit wie das Foto-Herz offen, damit es hineingleitet
    let (window, slot) = if style == "heart" {
        let ph_heart = heart_in(pw, ph);
        let half = ph_heart.iter().fold(0.0, |a: f64, q| a.max(q[0].abs()));
        let mid_y = ph_heart.iter().fold(f64::NEG_INFINITY, |a, q| if q[0].abs() >= half - 1e-6 { a.max(q[1]) } else { a });
        let open = polyclip::run(Op::Union, &[vec![vec![close(&ph_heart)]], vec![vec![close(&[[-half, mid_y], [half, mid_y], [half, top], [-half, top]])]]])?;
        warnings.push("part.warn.heartPhoto");
        (heart_in(wx, wy), open)
    } else if style == "oval" {
        let oval: Vec<XY> = circle_ring(0.0, 0.0, mx(wx, wy)).iter().map(|q| [q[0] * wx / mx(wx, wy), q[1] * wy / mx(wx, wy)]).collect();
        (oval, vec![vec![close(&[[-pw, -ph], [pw, -ph], [pw, top], [-pw, top]])]])
    } else {
        (rounded_rect(-wx, -wy, wx, wy, win_r), vec![vec![close(&[[-pw, -ph], [pw, -ph], [pw, top], [-pw, top]])]])
    };
    let mut front: Multi = vec![vec![close(&outline), close(&window)]];
    if style == "film" {
        front[0].extend(photo::film_holes(ow, oh, border).iter().map(|h| close(h)));
    }
    let mut middle = polyclip::run(Op::Difference, &[vec![vec![close(&outline)]], slot])?;
    if figure {
        middle = photo::one_piece(middle);
    } else if photo::EDGES.contains(&style) {
        middle = photo::flare(middle, [pw, ph], top)?;
    }
    let mut back_rings = vec![close(&outline)];
    back_rings.extend(hangers);
    if figure {
        back_rings.push(close(&photo::thumb_slot([pw, ph])));
    }
    let back: Multi = vec![back_rings];
    // Text auf der Vorderseite nur, wenn das Fenster es will (`textAt`); alte Aufrufe bleiben ohne Feld
    let tb = match v["textAt"].as_str() {
        Some(at @ ("bottom" | "top")) => {
            let b = if figure { photo::text_spot(&outline, wy, at) } else { text_box(&outline, wx, wy, at) };
            if b.is_none() {
                warnings.push("part.warn.noTextRoom");
            }
            b
        }
        _ => None,
    };
    let mut parts = vec![part("front", &front, tb), part("middle", &middle, None), part("back", &back, None)];
    if flag("stand") {
        let high = if figure { outline.iter().fold(f64::NEG_INFINITY, |a, q| a.max(q[1])) - outline.iter().fold(f64::INFINITY, |a, q| a.min(q[1])) } else { 2.0 * oh };
        let f = foot(num(v, "thick"), high / 2.0)?;
        parts.push(part("foot", &f, None));
        parts.push(part("foot", &f, None));
    }
    Ok(json!({ "warnings": warnings, "parts": parts }))
}

/// build(kind, v) wie in smallPartsGen.ts
pub fn build(job: &Job) -> Result<Value, String> {
    match job.kind.as_str() {
        "label" => Ok(label_part(&job.v)),
        "keychain" => keychain_part(&job.v),
        _ => frame_part(&job.v),
    }
}

/// Teile aufs Bett legen: nebeneinander, mittig. Ist die Reihe breiter als das Bett, in weitere Reihen umbrechen (erste
/// Reihe oben). Teile als [x0, y0, x1, y1]; Antwort: linke untere Ecke je Teil in mm. Passt alles in eine Reihe, liegt jedes
/// Teil mittig in der Höhe. Früher rowLayout in smallParts.ts
#[allow(dead_code)] // die App braucht es nicht (WebAssembly, Tests)
pub fn row_layout(parts: &[[f64; 4]], bed_w: f64, bed_h: f64, gap: f64, margin: f64) -> Vec<XY> {
    struct Row {
        items: Vec<usize>,
        w: f64,
        h: f64,
    }
    let mut rows: Vec<Row> = Vec::new();
    for (i, b) in parts.iter().enumerate() {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        match rows.last_mut() {
            Some(row) if row.w + gap + w <= bed_w - 2.0 * margin => {
                row.items.push(i);
                row.w += gap + w;
                row.h = mx(row.h, h);
            }
            _ => rows.push(Row { items: vec![i], w, h }),
        }
    }
    let total = rows.iter().fold(0.0, |s, r| s + r.h) + gap * mx(0.0, rows.len() as f64 - 1.0);
    let mut top = if total <= bed_h - 2.0 * margin { (bed_h + total) / 2.0 } else { margin + total };
    let mut out = vec![[f64::NAN, f64::NAN]; parts.len()];
    for row in &rows {
        let mut x = mx(margin, (bed_w - row.w) / 2.0);
        for &i in &row.items {
            let b = parts[i];
            let h = b[3] - b[1];
            out[i] = [x, top - row.h + (row.h - h) / 2.0];
            x += b[2] - b[0] + gap;
        }
        top -= row.h + gap;
    }
    out
}

#[cfg(test)]
mod tests {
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
    fn same_small_parts_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("smallparts-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 25);
        for c in &cases {
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            same(&build(&job).unwrap_or_else(|e| json!({ "err": e })), &c["want"], &format!("{}", c["name"]));
        }
        println!("{} small parts the same as smallParts.ts", cases.len());
    }

    /// every new style gives three closed layers; the window fits in the outline with room to spare and the slot of the
    /// middle layer opens at the top; text and stand only when asked for
    #[test]
    fn frame_styles_text_and_stand() {
        for st in ["petals", "sun", "leaves", "snow", "heart"] {
            let v = json!({ "photoW": 100, "photoH": 150, "border": 20, "overlap": 4, "clear": 0.5, "style": st, "hanger": true, "textAt": "bottom" });
            let r = frame_part(&v).unwrap();
            let parts = r["parts"].as_array().unwrap();
            assert_eq!(parts.len(), 3, "{st}");
            let ring: Vec<XY> = serde_json::from_value(parts[0]["cut"][0][0].clone()).unwrap();
            // window plus 5 mm all round inside the outline
            if st != "heart" {
                assert!(rect_in(&ring, -51.0, -76.0, 51.0, 76.0), "{st}: window");
            }
            // middle layer: one piece shaped like a U (slot open at the top)
            assert_eq!(parts[1]["cut"].as_array().unwrap().len(), 1, "{st}: middle");
            assert_eq!(parts[1]["cut"][0].as_array().unwrap().len(), 1, "{st}: slot is open");
            if st == "heart" {
                // heart: the window heart lies inside the outline, the hanger holes too; text below the window may not fit
                let win: Vec<XY> = serde_json::from_value(parts[0]["cut"][0][1].clone()).unwrap();
                assert!(win.iter().all(|&q| in_ring(q, &ring)));
                for h in parts[2]["cut"][0].as_array().unwrap().iter().skip(1) {
                    let h: Vec<XY> = serde_json::from_value(h.clone()).unwrap();
                    assert!(h.iter().all(|&q| in_ring(q, &ring)), "hanger");
                }
                continue;
            }
            let b = &parts[0]["textBox"];
            assert!(b["y1"].as_f64().unwrap() <= -71.0 && b["x1"].as_f64().unwrap() > 15.0, "{st}: text box {b}");
        }
        let old = json!({ "photoW": 100, "photoH": 150, "border": 20, "overlap": 4, "clear": 0.5, "style": "rounded", "hanger": true });
        let r = frame_part(&old).unwrap();
        assert!(r["parts"][0]["textBox"].is_null() && r["parts"].as_array().unwrap().len() == 3);
        let mut st = old.clone();
        st["stand"] = json!(true);
        st["thick"] = json!(9);
        let r = frame_part(&st).unwrap();
        let p = r["parts"].as_array().unwrap();
        assert_eq!((p.len(), p[3]["key"].as_str(), p[4]["key"].as_str()), (5, Some("foot"), Some("foot")));
        // the foot keeps one outline with the slot cut in from the top (no loose piece)
        assert_eq!(p[3]["cut"].as_array().unwrap().len(), 1);
    }

    /// heart key ring: one outline with the eyelet hole at the top, the text box inside the heart
    #[test]
    fn heart_key_ring() {
        let r = keychain_part(&json!({ "shape": "heart", "width": 50, "height": 30, "holeD": 5, "ring": 3 })).unwrap();
        let cut: Multi = serde_json::from_value(r["parts"][0]["cut"].clone()).unwrap();
        assert_eq!((cut.len(), cut[0].len()), (1, 2));
        let hole = &cut[0][1];
        assert!(hole.iter().all(|q| q[1] > 5.0), "eyelet at the top");
        let b = &r["parts"][0]["textBox"];
        let outline = &cut[0][0];
        for (x, y) in [("x0", "y0"), ("x1", "y0"), ("x0", "y1"), ("x1", "y1")] {
            assert!(in_ring([b[x].as_f64().unwrap(), b[y].as_f64().unwrap()], outline), "text box corner {x} {y}");
        }
    }

    #[test]
    fn parts_on_the_bed_in_rows() {
        let b = |w: f64, h: f64| [0.0, 0.0, w, h];
        // passt in eine Reihe: mittig, jedes Teil mittig in der Höhe
        assert_eq!(row_layout(&[b(80.0, 30.0), b(40.0, 20.0)], 300.0, 300.0, 5.0, 5.0), vec![[87.5, 135.0], [172.5, 140.0]]);
        // drei Teile je 140 mm auf 300 mm: zwei oben, eins darunter, alles auf dem Bett
        let three = row_layout(&[b(140.0, 100.0); 3], 300.0, 300.0, 5.0, 5.0);
        assert_eq!(three[0][1], three[1][1]);
        assert!(three[2][1] < three[0][1] - 100.0 + 1e-9);
        for p in &three {
            assert!(p[0] >= 5.0 && p[0] + 140.0 <= 295.0 && p[1] >= 5.0 && p[1] + 100.0 <= 295.0);
        }
        // breiter als das Bett: eigene Reihe, links am Rand
        assert_eq!(row_layout(&[b(400.0, 50.0)], 300.0, 300.0, 5.0, 5.0), vec![[5.0, 125.0]]);
        assert!(row_layout(&[], 300.0, 300.0, 5.0, 5.0).is_empty());
    }
    /// one piece with one hole, the ring for the key is thick enough and the text stays on it
    #[test]
    fn key_tags_in_every_other_shape() {
        for shape in crate::contours::ALL.iter().filter(|s| **s != "heart") {
            for (width, hole) in [(40.0, 4.0), (60.0, 5.0)] {
                let r = keychain_part(&json!({ "shape": shape, "width": width, "height": 22.0, "holeD": hole, "ring": 3.0 })).unwrap();
                let p = &r["parts"][0];
                let cut: Multi = serde_json::from_value(p["cut"].clone()).unwrap();
                assert_eq!((cut.len(), cut[0].len()), (1, 2), "{shape} {width}");
                let th = crate::flatkit::thinnest(&cut).unwrap_or((9.0, [0.0; 2]));
                assert!(th.0 > 2.5, "{shape} {width}: {th:?}");
            }
        }
    }
}
