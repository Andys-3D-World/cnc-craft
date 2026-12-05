//! Weitere Betten blass neben dem aktiven (beds.ts drawOtherBeds): Fläche, Rand, die Formen als dünne Linien und der
//! Name über jedem Bett. Das Fenster liefert Lage, Farben, Texte und die Formen (otherBedsLook); Rust zeichnet. Nur Anzeige.

use super::*;
use deco::{Frame, Text};
use serde::Deserialize;

/// Ein anderes Bett: Fläche (Welt-Pixel, y nach oben), Farben, Verschiebung seiner Formen und die Formen selbst
#[derive(Deserialize, Default)]
#[serde(default)]
struct BedJson {
    r: [f64; 4],
    fill: String,
    edge: String,
    line: String,
    sx: f64,
    sy: f64,
    shapes: Vec<Value>,
}

/// Name über einem Bett: Text, Farbe, linke obere Ecke des Bettes (Welt-Pixel)
#[derive(Deserialize, Default)]
#[serde(default)]
struct LabelJson {
    t: String,
    c: String,
    x: f64,
    y: f64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct BedsJson {
    beds: Vec<BedJson>,
    labels: Vec<LabelJson>,
}

pub(crate) struct BedState {
    /// Flächen der anderen Betten (mm) und ihre Farbe
    rects: Vec<([f64; 4], [f32; 4])>,
    labels: Vec<LabelJson>,
    /// Rand und Formen je Feinheits-Stufe (wie die Formen des aktiven Bettes)
    levels: Vec<Layer>,
}

impl BedState {
    pub(crate) fn new(gl: &GL, prog: &WebGlProgram) -> Result<Self, JsValue> {
        Ok(BedState {
            rects: vec![],
            labels: vec![],
            levels: (0..TOL.len())
                .map(|_| layer(gl, prog))
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
}

fn rgba_f(c: Rgba) -> [f32; 4] {
    c.map(|v| v as f32 / 255.0)
}

impl View2d {
    /// Neue Betten-Daten (JSON von otherBedsLook; leer = nur ein Bett): Linien einmal für die Grafikkarte aufbereiten
    pub(crate) fn set_beds_json(&mut self, json: &str) -> Result<(), JsValue> {
        let v: BedsJson = if json.is_empty() {
            BedsJson::default()
        } else {
            serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?
        };
        let mut batches: Vec<Batch> = (0..TOL.len()).map(|_| Batch::default()).collect();
        let mut rects = vec![];
        for b in &v.beds {
            let mm = b.r.map(|x| x / MM_TO_PIXEL);
            rects.push((mm, rgba_f(css(&b.fill))));
            let (line, edge) = (css(&b.line), css(&b.edge));
            let (dx, dy) = (b.sx as f32, b.sy as f32);
            for s in &b.shapes {
                let g = geo_of(s);
                for (lvl, out) in batches.iter_mut().enumerate() {
                    for sg in &g.segs[lvl] {
                        out.line([sg[0] + dx, sg[1] + dy, sg[2] + dx, sg[3] + dy], 1.0, line);
                    }
                }
            }
            // Rand wie strokeRect: oben, rechts, unten, links
            let r = b.r.map(|x| x as f32);
            for out in batches.iter_mut() {
                for sg in [
                    [r[0], r[3], r[2], r[3]],
                    [r[2], r[3], r[2], r[1]],
                    [r[2], r[1], r[0], r[1]],
                    [r[0], r[1], r[0], r[3]],
                ] {
                    out.line(sg, 1.2, edge);
                }
            }
        }
        for (lvl, b) in batches.iter().enumerate() {
            upload(&self.gl, &mut self.beds.levels[lvl], b, GL::STATIC_DRAW);
        }
        self.beds.rects = rects;
        self.beds.labels = v.labels;
        Ok(())
    }

    /// Flächen, Ränder und Formen der anderen Betten (unter dem aktiven Bett und seinen Formen)
    pub(crate) fn draw_beds(&mut self, fr: &Frame, lvl: usize) {
        if self.beds.rects.is_empty() {
            return;
        }
        self.draw_rects(fr, &self.beds.rects);
        let gl = &self.gl;
        gl.use_program(Some(&self.line));
        gl.uniform1f(Some(&self.u_hard), 0.0);
        gl.uniform2f(Some(&self.u_line[0]), fr.w as f32, fr.h as f32);
        gl.uniform1f(Some(&self.u_line[1]), fr.scale as f32);
        gl.uniform2f(Some(&self.u_line[2]), fr.ox as f32, fr.oy as f32);
        gl.uniform1f(Some(&self.u_line[3]), fr.bedh as f32);
        let lay = &self.beds.levels[lvl.min(self.beds.levels.len() - 1)];
        if lay.n > 0 {
            draw_layer(gl, &self.locs, lay, None);
        }
    }

    /// Namen über den Betten (über allem, wie im Fenster: links an der oberen Kante, 8 Pixel darüber)
    pub(crate) fn draw_bed_labels(&mut self, fr: &Frame) {
        if self.beds.labels.is_empty() {
            return;
        }
        let labels = std::mem::take(&mut self.beds.labels);
        let mut list = vec![];
        for l in &labels {
            let t = Text {
                font: "600 12px system-ui, sans-serif".into(),
                size: 12.0,
                fill: &l.c,
                halo: None,
                base: "alphabetic",
            };
            let x = l.x * fr.scale + fr.ox;
            let y = (fr.bedh - l.y) * fr.scale + fr.oy - 8.0 * fr.k;
            self.text_at(fr, &mut list, &l.t, &t, x, y, -1);
        }
        self.draw_sprites(fr, &list);
        self.beds.labels = labels;
    }
}
