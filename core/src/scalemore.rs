//! WEITERE SKALEN (zu generators.rs `scale`): Zeichendreiecke mit 45° und mit 30/60°, Skala für einen Drehknopf und Winkelscheibe 360°.
//! Maßstriche beginnen beim Dreieck genau in der rechtwinkligen Ecke, damit man bis in den Winkel messen kann.
use crate::flatkit::{circle, filleted, XY};
use crate::generators::{ruler_ticks, Label, ScaleOptions, ScaleResult};
use crate::jsmath::{cos, js_num, js_round, sin};
use std::f64::consts::PI;

pub const KINDS: [&str; 4] = ["set45", "set60", "dial", "disc"];

fn ring(r: f64) -> Vec<XY> {
    crate::flatkit::closed(circle([0.0, 0.0], r))
}
fn hole(d: f64) -> Vec<Vec<XY>> {
    if d > 0.0 { vec![ring(d / 2.0)] } else { vec![] }
}

fn set_square(o: &ScaleOptions) -> ScaleResult {
    let slope = if o.kind == "set45" { 1.0 } else { 1.0 / 3f64.sqrt() };
    // die Länge steht bei Zoll in Zoll
    let ticks0 = ruler_ticks(&o.unit, o.length.max(if o.unit == "mm" { 20.0 } else { 1.0 }));
    let long = ticks0.last().map_or(0.0, |t| t.0);
    let tick = 6.0;
    let band = tick + 1.0 + o.text_h + 1.5;
    // so lang, dass auch die letzte Zahl noch ganz im spitzen Winkel liegt
    let w = long + band / slope + o.text_h;
    let h = w * slope;
    let max_level = if o.unit == "mm" { 2.0 } else { 4.0 };
    let (mut ticks, mut labels) = (vec![], vec![]);
    for (x, level, label) in ticks0 {
        if x > 1e-9 {
            ticks.push(vec![[x, 0.0], [x, tick * (0.4 + 0.6 * level / max_level)]]);
        }
        if let Some(text) = label.filter(|_| x > 1e-9) {
            labels.push(Label { text, x, y: tick + 1.0 + o.text_h / 2.0, h: o.text_h, angle: 0.0 });
        }
    }
    let outline = crate::flatkit::closed(filleted(&[([0.0, 0.0], 0.0), ([w, 0.0], 1.5), ([0.0, h], 1.5)]));
    // Fenster zum Festhalten: ringsum bleibt ein gleich breiter Rand, unten Platz für die Zahlen
    let rim = (h * 0.13).clamp(8.0, 22.0);
    let low = band.max(rim);
    let mut holes = vec![];
    // die schräge Kante um `rim` nach innen: y = slope · (w − x) − rim · √(1 + slope²)
    let lift = rim * (1.0 + slope * slope).sqrt();
    let right = w - (low + lift) / slope;
    let top = slope * (w - rim) - lift;
    if right - rim > 14.0 && top - low > 10.0 {
        holes.push(crate::flatkit::closed(filleted(&[([rim, low], 3.0), ([right, low], 3.0), ([rim, top], 3.0)])));
    }
    // die Spitzen sind rund, das Teil ist also etwas kleiner als das Dreieck bis zur gedachten Ecke
    let far = outline.iter().fold([0.0f64; 2], |b, q| [b[0].max(q[0]), b[1].max(q[1])]);
    ScaleResult { outline, holes, ticks, labels, w: far[0], h: far[1], warnings: vec![] }
}

/// Skala über 270° für einen Drehknopf: links unten 0, im Uhrzeigersinn bis `to`
fn dial(o: &ScaleOptions) -> ScaleResult {
    let r = (o.diameter / 2.0).max(8.0);
    let steps = js_round(o.steps).clamp(2.0, 20.0) as usize;
    let (edge, major) = (r * 0.05, r * 0.15);
    let (mut ticks, mut labels, mut warnings) = (vec![], vec![], vec![]);
    let turn = |k: f64| PI * 1.25 - 1.5 * PI * k / steps as f64;
    let inner = r - edge - major;
    for k in 0..=steps * 5 {
        let a = turn(k as f64 / 5.0);
        let l = if k % 5 == 0 { major } else { major * 0.5 };
        ticks.push(vec![[(inner + l) * cos(a), (inner + l) * sin(a)], [inner * cos(a), inner * sin(a)]]);
    }
    // die Zahlen stehen innen; ihre halbe Schräge zählt mit, damit sie die Striche nicht berühren
    let text = |k: usize| js_num((o.to * k as f64 / steps as f64 * 100.0).round() / 100.0);
    let widest = (0..=steps).map(|k| text(k).len()).max().unwrap_or(1) as f64 * 0.62 * o.text_h;
    let rr = inner - 1.0 - widest.hypot(o.text_h) / 2.0;
    for k in 0..=steps {
        let a = turn(k as f64);
        labels.push(Label { text: text(k), x: rr * cos(a), y: rr * sin(a), h: o.text_h, angle: 0.0 });
    }
    let gap = 2.0 * rr * sin(0.75 * PI / steps as f64);
    if gap < widest.max(o.text_h) * 1.15 || rr - widest.hypot(o.text_h) / 2.0 < o.center_hole / 2.0 + 0.5 {
        warnings.push("scale.warnBig".into());
    }
    ScaleResult { outline: ring(r), holes: hole(o.center_hole), ticks, labels, w: 2.0 * r, h: 2.0 * r, warnings }
}

/// Winkelscheibe: 0 oben, im Uhrzeigersinn, ein Strich je Grad (kleine Scheiben: alle 5 Grad)
fn disc(o: &ScaleOptions) -> ScaleResult {
    let r = (o.diameter / 2.0).max(15.0);
    let long = (r * 0.12).min(8.0);
    let fine = if r * PI / 180.0 >= 0.6 { 1 } else { 5 };
    let turn = |d: usize| PI / 2.0 - d as f64 * PI / 180.0;
    let (mut ticks, mut labels, mut warnings) = (vec![], vec![], vec![]);
    for d in (0..360).step_by(fine) {
        let l = if d % 10 == 0 { long } else if d % 5 == 0 { long * 0.7 } else { long * 0.4 };
        let (c, s) = (cos(turn(d)), sin(turn(d)));
        ticks.push(vec![[r * c, r * s], [(r - l) * c, (r - l) * s]]);
    }
    let rr = r - long - 1.0 - o.text_h / 2.0;
    // so viele Zahlen, wie nebeneinander passen
    let wide = 3.0 * 0.62 * o.text_h * 1.2;
    let every = [10usize, 30, 45, 90].into_iter().find(|e| (rr - o.text_h / 2.0) * *e as f64 * PI / 180.0 >= wide);
    if every.is_none() || rr - o.text_h / 2.0 < o.center_hole / 2.0 + 0.5 {
        warnings.push("scale.warnBig".into());
    }
    for d in (0..360).step_by(every.unwrap_or(90)) {
        labels.push(Label { text: d.to_string(), x: rr * cos(turn(d)), y: rr * sin(turn(d)), h: o.text_h, angle: turn(d) - PI / 2.0 });
    }
    ScaleResult { outline: ring(r), holes: hole(o.center_hole), ticks, labels, w: 2.0 * r, h: 2.0 * r, warnings }
}

pub fn scale(o: &ScaleOptions) -> ScaleResult {
    match o.kind.as_str() {
        "dial" => dial(o),
        "disc" => disc(o),
        _ => set_square(o),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polyoffset::point_in_poly;

    fn opts(kind: &str) -> ScaleOptions {
        ScaleOptions { kind: kind.into(), unit: "mm".into(), length: 150.0, width: 30.0, hole_d: 0.0, radius: 60.0, diameter: 80.0, numerals: "arabic".into(), center_hole: 7.0, text_h: 3.5, steps: 10.0, to: 10.0 }
    }
    #[test]
    fn set_squares_have_true_angles() {
        for (kind, tan) in [("set45", 1.0), ("set60", 0.577350269)] {
            for (unit, length) in [("mm", 60.0), ("mm", 150.0), ("mm", 400.0), ("inch", 4.0)] {
                let s = scale(&ScaleOptions { unit: unit.into(), length, ..opts(kind) });
                // die längste gerade Kante außer den beiden am rechten Winkel ist die Schräge
                let slant = s.outline.windows(2).map(|e| [e[1][0] - e[0][0], e[1][1] - e[0][1]]).filter(|d| d[0].abs() > 1e-6 && d[1].abs() > 1e-6).max_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1]))).unwrap();
                assert!((slant[1] / slant[0] + tan).abs() < 1e-6, "{kind} {slant:?}");
                // die genannte Größe ist die des Teils mit seinen runden Spitzen
                assert_eq!([s.w, s.h], s.outline.iter().fold([0.0f64; 2], |b, q| [b[0].max(q[0]), b[1].max(q[1])]), "{kind}");
                // rechter Winkel genau in der Ecke, Striche beginnen dort und stehen an der Kante
                assert!(s.outline.iter().any(|q| q[0].abs() < 1e-9 && q[1].abs() < 1e-9));
                assert!(s.ticks.iter().all(|t| t[0][1] == 0.0));
                let far = s.ticks.iter().map(|t| t[0][0]).fold(0.0, f64::max);
                assert!((far - if unit == "mm" { length } else { length * 25.4 }).abs() < 1e-6, "{kind} {unit} {far}");
                // Zahlen und Striche ganz auf dem Dreieck und nicht im Fenster
                for l in &s.labels {
                    let half = l.text.len() as f64 * 0.31 * l.h;
                    for q in [[l.x - half, l.y - l.h / 2.0], [l.x + half, l.y + l.h / 2.0], [l.x + half, l.y - l.h / 2.0]] {
                        assert!(point_in_poly(q[0], q[1], &s.outline) && !s.holes.iter().any(|h| point_in_poly(q[0], q[1], h)), "{kind} {unit} {length} {}", l.text);
                    }
                }
                assert_eq!(s.holes.len(), 1);
                assert!(s.holes[0].iter().all(|q| point_in_poly(q[0], q[1], &s.outline)));
            }
        }
    }
    #[test]
    fn dial_and_disc() {
        let s = scale(&opts("dial"));
        assert_eq!((s.ticks.len(), s.labels.len(), s.warnings.len()), (51, 11, 0));
        // 0 links unten, 5 oben, 10 rechts unten
        assert!(s.labels[0].x < 0.0 && s.labels[0].y < 0.0 && s.labels[5].x.abs() < 1e-9 && s.labels[5].y > 0.0 && (s.labels[10].x + s.labels[0].x).abs() < 1e-9);
        assert_eq!(scale(&ScaleOptions { to: 100.0, steps: 4.0, ..opts("dial") }).labels.iter().map(|l| l.text.clone()).collect::<Vec<_>>(), ["0", "25", "50", "75", "100"]);
        assert_eq!(scale(&ScaleOptions { diameter: 20.0, ..opts("dial") }).warnings.len(), 1);
        let d = scale(&opts("disc"));
        assert_eq!((d.ticks.len(), d.labels.len(), d.warnings.len()), (360, 12, 0));
        // 90 steht rechts
        assert!(d.labels[3].text == "90" && d.labels[3].x > 20.0 && d.labels[3].y.abs() < 1e-9);
        assert_eq!(scale(&ScaleOptions { diameter: 200.0, ..opts("disc") }).labels.len(), 36);
        assert_eq!(scale(&ScaleOptions { diameter: 40.0, text_h: 2.5, center_hole: 3.0, ..opts("disc") }).ticks.len(), 72);
    }
}
