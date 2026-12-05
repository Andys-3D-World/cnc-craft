//! Bilder der 2D-Ansicht: Bild-Formen (Bildgravur, imageShape.ts drawImageShape) und das Kamerabild unter der Zeichnung
//! (cameraOverlay.ts). Das Fenster rastert die Bilder wie bisher und reicht nur die fertige Zeichenfläche weiter; Rust
//! legt sie als Bild auf die Grafikkarte. Nur Anzeige.

use super::*;
use serde::Deserialize;
use std::collections::HashMap;

/// Bild-Form: Schlüssel der Zeichenfläche (0 = lädt noch), Ecken unten links, unten rechts, oben links (Welt-Pixel),
/// Breite in Bildpunkten (für scharfe Punkte beim starken Vergrößern)
#[derive(Deserialize, Default)]
#[serde(default)]
struct Pic {
    key: u32,
    p: [f64; 6],
    gw: f64,
}

pub(crate) struct ImageState {
    pics: Vec<Pic>,
    tex: HashMap<u32, WebGlTexture>,
    pub(crate) camera: Option<(WebGlTexture, f32)>,
    /// Materialansicht: Material und seine Kachel (200 mm, wiederholt)
    pub(crate) material: Option<(String, WebGlTexture)>,
}

impl ImageState {
    pub(crate) fn new() -> Self {
        ImageState {
            pics: vec![],
            tex: HashMap::new(),
            camera: None,
            material: None,
        }
    }
}

fn upload_canvas(
    gl: &GL,
    tex: &WebGlTexture,
    c: &HtmlCanvasElement,
    mip: bool,
) -> Result<(), JsValue> {
    gl.bind_texture(GL::TEXTURE_2D, Some(tex));
    gl.pixel_storei(GL::UNPACK_PREMULTIPLY_ALPHA_WEBGL, 0);
    gl.tex_image_2d_with_u32_and_u32_and_html_canvas_element(
        GL::TEXTURE_2D,
        0,
        GL::RGBA as i32,
        GL::RGBA,
        GL::UNSIGNED_BYTE,
        c,
    )?;
    if mip {
        gl.generate_mipmap(GL::TEXTURE_2D);
    }
    let min = if mip {
        GL::LINEAR_MIPMAP_LINEAR
    } else {
        GL::LINEAR
    };
    for (p, v) in [
        (GL::TEXTURE_MIN_FILTER, min),
        (GL::TEXTURE_MAG_FILTER, GL::LINEAR),
        (GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE),
        (GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE),
    ] {
        gl.tex_parameteri(GL::TEXTURE_2D, p, v as i32);
    }
    gl.bind_texture(GL::TEXTURE_2D, None);
    Ok(())
}

impl View2d {
    /// Bild-Formen dieses Bildes (JSON-Liste); Bilder, die nicht mehr vorkommen, werden freigegeben
    pub(crate) fn set_images_json(&mut self, json: &str) -> Result<(), JsValue> {
        let pics: Vec<Pic> =
            serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let keep: HashSet<u32> = pics.iter().map(|p| p.key).collect();
        let gone: Vec<u32> = self
            .images
            .tex
            .keys()
            .filter(|k| !keep.contains(k))
            .copied()
            .collect();
        for k in gone {
            if let Some(t) = self.images.tex.remove(&k) {
                self.gl.delete_texture(Some(&t));
            }
        }
        self.images.pics = pics;
        Ok(())
    }

    pub(crate) fn has_image_key(&self, key: u32) -> bool {
        self.images.tex.contains_key(&key)
    }

    /// fertig gerastertes Bild einer Bild-Form (bleibt gleich, solange der Schlüssel gleich bleibt)
    pub(crate) fn put_image_canvas(
        &mut self,
        key: u32,
        c: &HtmlCanvasElement,
    ) -> Result<(), JsValue> {
        let tex = self.gl.create_texture().ok_or("texture")?;
        // ohne Zwischenstufen (Mipmaps): verkleinert wie drawImage im Fenster – das Rastermuster bleibt sichtbar
        upload_canvas(&self.gl, &tex, c, false)?;
        if let Some(old) = self.images.tex.insert(key, tex) {
            self.gl.delete_texture(Some(&old));
        }
        Ok(())
    }

    /// Materialansicht an (Schlüssel + Kachel, nur bei neuem Schlüssel hochgeladen) oder aus (leerer Schlüssel)
    pub(crate) fn set_material_tile(
        &mut self,
        key: &str,
        tile: Option<&HtmlCanvasElement>,
    ) -> Result<(), JsValue> {
        if self.images.material.as_ref().is_some_and(|m| m.0 == key) {
            return Ok(());
        }
        if let Some((_, t)) = self.images.material.take() {
            self.gl.delete_texture(Some(&t));
        }
        let Some(c) = tile.filter(|_| !key.is_empty()) else {
            return Ok(());
        };
        let tex = self.gl.create_texture().ok_or("texture")?;
        upload_canvas(&self.gl, &tex, c, false)?;
        // Muster: nahtlos wiederholen
        self.gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
        self.gl
            .tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_S, GL::REPEAT as i32);
        self.gl
            .tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_T, GL::REPEAT as i32);
        self.gl.bind_texture(GL::TEXTURE_2D, None);
        self.images.material = Some((key.to_string(), tex));
        Ok(())
    }

    /// Bett mit Material-Oberfläche (drawMaterialBed): Kachel = 200 mm, Ursprung unten links; Plattenkante dunkel
    pub(crate) fn draw_material_bed(&mut self, fr: &deco::Frame, bed_w: f64) {
        let Some((_, t)) = &self.images.material else {
            return;
        };
        self.tex_world(fr);
        let gl = &self.gl;
        gl.bind_texture(GL::TEXTURE_2D, Some(t));
        gl.uniform4f(Some(&self.u_tex[5]), 1.0, 1.0, 1.0, 1.0);
        let (w, h) = ((bed_w * MM_TO_PIXEL) as f32, fr.bedh as f32);
        let k = (200.0 * MM_TO_PIXEL) as f32;
        // Bild-Zeile 0 oben: v wächst nach unten (Welt-y nach oben)
        self.quad(&[
            0.0,
            0.0,
            0.0,
            0.0,
            w,
            0.0,
            w / k,
            0.0,
            0.0,
            h,
            0.0,
            -h / k,
            w,
            h,
            w / k,
            -h / k,
        ]);
        gl.bind_vertex_array(None);
        gl.bind_texture(GL::TEXTURE_2D, None);
        // Plattenkante: 2 px, 1 px nach innen (strokeRect(x + 1, y + 1, w − 2, h − 2))
        let (x0, x1) = (fr.ox + fr.k, w as f64 * fr.scale + fr.ox - fr.k);
        let (y0, y1) = (fr.oy + fr.k, fr.bedh * fr.scale + fr.oy - fr.k);
        let c = css("rgba(0,0,0,0.45)");
        let mut b = Batch::default();
        let p = |x: f64, y: f64| [x as f32, -y as f32];
        let (tl, tr, br, bl) = (p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1));
        for (a, e) in [(tl, tr), (tr, br), (br, bl), (bl, tl)] {
            b.dline([a[0], a[1], e[0], e[1]], 2.0, c, 0.0, 0.0, 0.0);
        }
        self.draw_lines(fr, &b, true);
    }

    /// Kamerabild (jedes Bild neu, es ist ein Live-Bild) und Deckkraft; None = aus
    pub(crate) fn set_camera_canvas(
        &mut self,
        c: Option<&HtmlCanvasElement>,
        opacity: f64,
    ) -> Result<(), JsValue> {
        let Some(c) = c.filter(|c| c.width() > 0 && c.height() > 0) else {
            if let Some((t, _)) = self.images.camera.take() {
                self.gl.delete_texture(Some(&t));
            }
            return Ok(());
        };
        let tex = match self.images.camera.take() {
            Some((t, _)) => t,
            None => self.gl.create_texture().ok_or("texture")?,
        };
        upload_canvas(&self.gl, &tex, c, false)?;
        self.images.camera = Some((tex, opacity.clamp(0.05, 1.0) as f32));
        Ok(())
    }

    fn tex_world(&self, fr: &deco::Frame) {
        let gl = &self.gl;
        gl.use_program(Some(&self.tex));
        gl.uniform2f(Some(&self.u_tex[0]), fr.w as f32, fr.h as f32);
        gl.uniform1f(Some(&self.u_tex[1]), fr.scale as f32);
        gl.uniform2f(Some(&self.u_tex[2]), fr.ox as f32, fr.oy as f32);
        gl.uniform1f(Some(&self.u_tex[3]), fr.bedh as f32);
        gl.uniform1i(Some(&self.u_tex[4]), 0);
        gl.active_texture(GL::TEXTURE0);
        gl.bind_vertex_array(Some(&self.tex_vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&self.tex_buf));
    }

    fn quad(&self, q: &[f32; 16]) {
        // SAFETY: wie upload – buffer_data kopiert sofort
        unsafe {
            self.gl.buffer_data_with_array_buffer_view(
                GL::ARRAY_BUFFER,
                &js_sys::Float32Array::view(q),
                GL::STREAM_DRAW,
            )
        };
        self.gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);
    }

    /// Kamerabild ins Bett-Rechteck (unter Raster und Zeichnung)
    pub(crate) fn draw_camera(&self, fr: &deco::Frame, bed_w: f64) {
        let Some((t, a)) = &self.images.camera else {
            return;
        };
        self.tex_world(fr);
        let gl = &self.gl;
        gl.bind_texture(GL::TEXTURE_2D, Some(t));
        gl.uniform4f(Some(&self.u_tex[5]), 1.0, 1.0, 1.0, *a);
        let (w, h) = ((bed_w * MM_TO_PIXEL) as f32, fr.bedh as f32);
        self.quad(&[
            0.0, 0.0, 0.0, 1.0, w, 0.0, 1.0, 1.0, 0.0, h, 0.0, 0.0, w, h, 1.0, 0.0,
        ]);
        gl.bind_vertex_array(None);
        gl.bind_texture(GL::TEXTURE_2D, None);
    }

    /// Bild-Formen (unter allen Konturen); beim starken Vergrößern Bildpunkte scharf wie im Fenster
    pub(crate) fn draw_images(&self, fr: &deco::Frame) {
        if self.images.pics.is_empty() {
            return;
        }
        self.tex_world(fr);
        let gl = &self.gl;
        for p in &self.images.pics {
            let [x0, y0, x1, y1, x3, y3] = p.p.map(|v| v as f32);
            // Ecken: oben links, oben rechts, unten links, unten rechts (Bild-Zeile 0 = oben)
            let (x2, y2) = (x3 + x1 - x0, y3 + y1 - y0);
            let q = [
                x3, y3, 0.0, 0.0, x2, y2, 1.0, 0.0, x0, y0, 0.0, 1.0, x1, y1, 1.0, 1.0,
            ];
            match self.images.tex.get(&p.key).filter(|_| p.key != 0) {
                Some(t) => {
                    gl.bind_texture(GL::TEXTURE_2D, Some(t));
                    let screen_w = ((x2 - x3) as f64).hypot((y2 - y3) as f64) * fr.scale / fr.k;
                    let sharp = p.gw > 0.0 && screen_w / p.gw >= 2.0;
                    gl.tex_parameteri(
                        GL::TEXTURE_2D,
                        GL::TEXTURE_MAG_FILTER,
                        if sharp { GL::NEAREST } else { GL::LINEAR } as i32,
                    );
                    gl.uniform4f(Some(&self.u_tex[5]), 1.0, 1.0, 1.0, 1.0);
                }
                None => {
                    // lädt noch: helle Fläche
                    gl.bind_texture(GL::TEXTURE_2D, Some(&self.white));
                    gl.uniform4f(
                        Some(&self.u_tex[5]),
                        236.0 / 255.0,
                        222.0 / 255.0,
                        196.0 / 255.0,
                        0.25,
                    );
                }
            }
            self.quad(&q);
        }
        gl.bind_vertex_array(None);
        gl.bind_texture(GL::TEXTURE_2D, None);
    }
}
