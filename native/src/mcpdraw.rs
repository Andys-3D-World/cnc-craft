//! BILD DER ZEICHNUNG für Claude (Werkzeug `view_drawing`, mcptools.rs): Bett mit Raster und alle Linien in der Farbe ihrer
//! Bahn-Art bzw. Laser-Ebene, als PNG. Eigenes kleines Zeichnen statt eines Fotos vom Fenster: es geht auch bei verdecktem
//! Fenster, zeigt immer das ganze Bett und nie etwas anderes vom Bildschirm.
use crate::project::{shape_segments, Seg, MM_TO_PX};
use crate::shapes;
use base64::Engine;
use resvg::tiny_skia::{Color, Paint, PathBuilder, Pixmap, Stroke, Transform};
use serde_json::Value;

/// Ausschnitt in mm: links, unten, Breite, Höhe
pub type Area = [f64; 4];

/// Formen mit Farbe → PNG (base64); None = Größe passt nicht
pub fn png(list: &[(&Value, [u8; 4])], bed: [f64; 2], area: Area, width: u32) -> Option<String> {
    let [x0, y0, w, h] = area;
    let k = width as f64 / w;
    let height = (h * k).round().clamp(1.0, width as f64 * 3.0) as u32;
    let mut pm = Pixmap::new(width, height)?;
    pm.fill(Color::from_rgba8(0x16, 0x18, 0x1d, 255));
    let to = |x: f64, y: f64| (((x - x0) * k) as f32, ((y0 + h - y) * k) as f32);
    let mut draw = |segs: &[([f64; 2], [f64; 2])], rgba: [u8; 4], width: f32| {
        let mut pb = PathBuilder::new();
        let mut last = None;
        for &(a, b) in segs {
            let (p, q) = (to(a[0], a[1]), to(b[0], b[1]));
            if last != Some(p) {
                pb.move_to(p.0, p.1);
            }
            pb.line_to(q.0, q.1);
            last = Some(q);
        }
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color(Color::from_rgba8(rgba[0], rgba[1], rgba[2], rgba[3]));
        if let Some(path) = pb.finish() {
            pm.stroke_path(&path, &paint, &Stroke { width, ..Default::default() }, Transform::identity(), None);
        }
    };
    // Raster: 10 mm oder gröber, sodass die Linien nicht zusammenlaufen
    let step = [10.0, 50.0, 100.0, 500.0].into_iter().find(|s| s * k >= 14.0).unwrap_or(1000.0);
    let lines = |max: f64| (0..=(max / step).floor() as usize).map(move |i| i as f64 * step);
    let grid: Vec<_> = lines(bed[0]).map(|x| ([x, 0.0], [x, bed[1]])).chain(lines(bed[1]).map(|y| ([0.0, y], [bed[0], y]))).collect();
    draw(&grid, [0x2a, 0x2e, 0x37, 255], 1.0);
    let (bw, bh) = (bed[0], bed[1]);
    draw(&[([0.0, 0.0], [bw, 0.0]), ([bw, 0.0], [bw, bh]), ([bw, bh], [0.0, bh]), ([0.0, bh], [0.0, 0.0])], [0x8a, 0x90, 0x9c, 255], 2.0);
    for (s, rgba) in list {
        let mut segs: Vec<Seg> = Vec::new();
        shape_segments(s, *rgba, &mut segs);
        let mm = |p: [f32; 2]| [p[0] as f64 / MM_TO_PX, p[1] as f64 / MM_TO_PX];
        let col = segs.first().map_or(*rgba, |s| s.rgba);
        draw(&segs.iter().map(|s| (mm(s.a), mm(s.b))).collect::<Vec<_>>(), col, 1.6);
    }
    Some(base64::engine::general_purpose::STANDARD.encode(pm.encode_png().ok()?))
}

/// Ausschnitt um Formen mit etwas Rand; None = nichts da
pub fn around(list: &[Value]) -> Option<Area> {
    let b = shapes::group_bounds(list)?;
    let (x, y, w, h) = (b.min_x / MM_TO_PX, b.min_y / MM_TO_PX, (b.max_x - b.min_x) / MM_TO_PX, (b.max_y - b.min_y) / MM_TO_PX);
    let pad = (w.max(h) * 0.05).max(2.0);
    Some([x - pad, y - pad, w + 2.0 * pad, h + 2.0 * pad])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_a_line_where_it_is() {
        let s = serde_json::json!({ "type": "line", "x": 20.0, "y": 20.0, "w": 160.0, "h": 0.0 });
        let t = png(&[(&s, [255, 0, 0, 255])], [100.0, 50.0], [0.0, 0.0, 100.0, 50.0], 200).unwrap();
        let pm = Pixmap::decode_png(&base64::engine::general_purpose::STANDARD.decode(t).unwrap()).unwrap();
        assert_eq!((pm.width(), pm.height()), (200, 100));
        let red = |x: u32, y: u32| pm.pixel(x, y).unwrap().red();
        // 10 mm up from the bottom edge = 80 pixels from the top, from x = 20 to 180
        assert!(red(100, 80) > 150 && red(100, 60) < 80 && red(10, 80) < 80);
        let a = around(&[s]).unwrap();
        assert!((a[0] - 6.0).abs() < 1e-9 && (a[2] - 88.0).abs() < 1e-9);
    }
}
