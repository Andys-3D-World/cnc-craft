//! KLEINE TEILE – Zwilling von `src/smallParts.ts`: Etikett (runde Ecken, 0–2 Löcher), Schlüsselanhänger (Pille, rund,
//! eckig, mit Öse) und Fotorahmen in drei Lagen (glatt, rund, gewellt; Aufhänger). Die Einstellungen kommen so aus dem
//! Fenster, wie `build` in smallPartsGen.ts sie liest. Nur Vergleich beim Einfügen; eingefügt wird weiter, was das
//! Fenster gerechnet hat. Fälle: `tests/fixtures/smallparts-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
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

fn keychain_part(v: &Value) -> Result<Value, String> {
    let shape = v["shape"].as_str().unwrap_or("");
    let (width, height, hole_d, ring) = (num(v, "width"), num(v, "height"), num(v, "holeD"), num(v, "ring"));
    let mut warnings: Vec<&str> = Vec::new();
    let w = width / 2.0;
    let h = (if shape == "round" { width } else { height }) / 2.0;
    let r = hole_d / 2.0;
    let body = if shape == "round" { circle_ring(0.0, 0.0, w) } else { rounded_rect(-w, -h, w, h, if shape == "pill" { h } else { mn(w, h) * 0.2 }) };
    let eye_r = r + ring;
    let eye_x = -w - r * 0.3;
    let outer = polyclip::run(Op::Union, &[vec![vec![close(&body)]], vec![vec![close(&circle_ring(eye_x, 0.0, eye_r))]]])?;
    if ring < 2.0 {
        warnings.push("part.warn.ringThin");
    }
    let hole = close(&circle_ring(eye_x, 0.0, r));
    let m = if shape == "round" { w * 0.72 } else { w - mn(w, h) * 0.3 };
    let hb = if shape == "round" { w * 0.42 } else { h * 0.68 };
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
    let tb = [-m + mx(0.0, eye_x + eye_r + 1.0 + m), -hb, m, hb];
    Ok(json!({ "parts": [part("keychain", &cut, Some(tb))], "warnings": warnings }))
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

fn frame_part(v: &Value) -> Result<Value, String> {
    let (photo_w, photo_h, border, overlap, clear) = (num(v, "photoW"), num(v, "photoH"), num(v, "border"), num(v, "overlap"), num(v, "clear"));
    let style = v["style"].as_str().unwrap_or("");
    let hanger = match &v["hanger"] {
        Value::Bool(b) => *b,
        Value::Null => false,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    };
    let mut warnings: Vec<&str> = Vec::new();
    let (pw, ph) = (photo_w / 2.0 + clear, photo_h / 2.0 + clear);
    let (ow, oh) = (photo_w / 2.0 + border, photo_h / 2.0 + border);
    let (wx, wy) = (photo_w / 2.0 - overlap, photo_h / 2.0 - overlap);
    if border - clear < 5.0 {
        warnings.push("part.warn.borderThin");
    }
    let outline = if style == "scallop" {
        scallop_rect(ow - border * 0.15, oh - border * 0.15, border * 0.15)
    } else {
        rounded_rect(-ow, -oh, ow, oh, if style == "rounded" { border * 0.8 } else { 0.0 })
    };
    let win_r = if style == "rounded" { mn(mn(border * 0.5, wx), wy) } else { 0.0 };
    let hangers: Vec<Vec<XY>> = if hanger {
        vec![close(&circle_ring(-ow * 0.5, oh - border / 2.0, 2.0)), close(&circle_ring(ow * 0.5, oh - border / 2.0, 2.0))]
    } else {
        Vec::new()
    };
    let front: Multi = vec![vec![close(&outline), close(&rounded_rect(-wx, -wy, wx, wy, win_r))]];
    let middle = polyclip::run(Op::Difference, &[vec![vec![close(&outline)]], vec![vec![close(&[[-pw, -ph], [pw, -ph], [pw, oh + 5.0], [-pw, oh + 5.0]])]]])?;
    let mut back_rings = vec![close(&outline)];
    back_rings.extend(hangers);
    let back: Multi = vec![back_rings];
    Ok(json!({ "warnings": warnings, "parts": [part("front", &front, None), part("middle", &middle, None), part("back", &back, None)] }))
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
}
