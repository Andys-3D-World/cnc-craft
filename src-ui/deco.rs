//! Spannplatz, Werkzeug-Reihe und Werkzeug-Marken der 2D-Ansicht (wie placesView.ts, rackView.ts und
//! drawToolBadges in toolView.ts). Das Fenster schickt nur, was wo liegt (mm bzw. Welt-Pixel) und die Farben; Rust zeichnet.
//! Schrift, Werkzeug-Köpfe und Marken werden einmal mit der Schrift des Fensters in ein kleines Bild gemalt
//! (Bildchen, nach Inhalt gemerkt) und dann 1:1 auf die Grafikkarte gelegt. Nur Anzeige.

use super::*;
use crate::toolmesh::flute_section;
use serde::Deserialize;
use std::collections::HashMap;
use std::f64::consts::PI;
use web_sys::CanvasRenderingContext2d as Ctx;

/// Werkzeug-Marke: Text („T2“), Farbe, linke und obere Kante der Form (Welt-Pixel)
#[derive(Deserialize, Default)]
#[serde(default)]
struct Badge {
    t: String,
    c: String,
    x: f64,
    y: f64,
}

/// Backe eines Schraubstocks (mm), feste Backe durchgezogen, bewegliche gestrichelt
#[derive(Deserialize, Default)]
#[serde(default)]
struct Jaw {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    fixed: bool,
}

/// Spannplatz: Backen, feste Ecke (mm), Richtung nach außen (Bildschirm), Name, Farben
#[derive(Deserialize, Default)]
#[serde(default)]
struct Place {
    jaws: Vec<Jaw>,
    cx: f64,
    cy: f64,
    ox: f64,
    oy: f64,
    name: String,
    line: String,
    jaw: String,
}

/// Platz in der Werkzeug-Reihe (mm); arrow = Einfahrt bei der Gabel
#[derive(Deserialize, Default)]
#[serde(default)]
struct Slot {
    n: u32,
    x: f64,
    y: f64,
    size: f64,
    dia: f64,
    color: String,
    flutes: f64,
    arrow: Option<[f64; 2]>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Sensor {
    x: f64,
    y: f64,
    label: String,
}

/// Werkzeug-Reihe: Rahmen (mm), Rahmen mit Einfahrt, Plätze, Überschrift, Längensensor, Farben
#[derive(Deserialize, Default)]
#[serde(default)]
struct Rack {
    #[serde(rename = "box")]
    bx: [f64; 4],
    wide: Option<[f64; 4]>,
    parts: Vec<Slot>,
    title: String,
    sensor: Option<Sensor>,
    line: String,
    num: String,
    halo: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct Deco {
    badges: Vec<Badge>,
    place: Option<Place>,
    rack: Option<Rack>,
}

/// Gemaltes Bildchen: Bild, Größe (Bildschirm-Pixel), Anfang des Texts darin (CSS-Pixel) und Textbreite
struct Sprite {
    tex: WebGlTexture,
    w: f64,
    h: f64,
    ox: f64,
    oy: f64,
    tw: f64,
}

pub(crate) struct DecoState {
    deco: Deco,
    sprites: HashMap<String, Sprite>,
    /// Bildschirm-Faktor, für den die Bildchen gemalt sind
    k: f64,
    canvas: Option<HtmlCanvasElement>,
}

impl DecoState {
    pub(crate) fn new() -> Self {
        DecoState {
            deco: Deco::default(),
            sprites: HashMap::new(),
            k: 0.0,
            canvas: None,
        }
    }
}

/// Lage eines Bildes: Bildschirm-Pixel (mal Faktor), Verschiebung und Bett-Höhe (Welt-Pixel)
pub(crate) struct Frame {
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    pub ox: f64,
    pub oy: f64,
    pub bedh: f64,
    pub k: f64,
}

impl Frame {
    /// mm → Bildschirm-Pixel
    fn x(&self, mm: f64) -> f64 {
        mm * MM_TO_PIXEL * self.scale + self.ox
    }
    fn y(&self, mm: f64) -> f64 {
        (self.bedh - mm * MM_TO_PIXEL) * self.scale + self.oy
    }
    /// CSS-Pixel je mm
    fn px_mm(&self) -> f64 {
        MM_TO_PIXEL * self.scale / self.k
    }
}

/// Text: Schrift, Größe (px), Farbe, Rand (Farbe, Breite) und Grundlinie wie im Fenster
pub(crate) struct Text<'a> {
    pub font: String,
    pub size: f64,
    pub fill: &'a str,
    pub halo: Option<(&'a str, f64)>,
    pub base: &'a str,
}

/// Rechteck wie ctx.rect (mm): Ecken auf dem Bildschirm oben links, oben rechts, unten rechts, unten links – so beginnt
/// auch das Strichel-Muster des Fensters
fn rect_lines(b: &mut Batch, r: [f64; 4], w: f32, c: Rgba, dash: (f32, f32)) {
    let p = |x: f64, y: f64| ((x * MM_TO_PIXEL) as f32, (y * MM_TO_PIXEL) as f32);
    let (tl, tr, br, bl) = (p(r[0], r[3]), p(r[2], r[3]), p(r[2], r[1]), p(r[0], r[1]));
    let mut d = 0.0f32;
    for (a, e) in [(tl, tr), (tr, br), (br, bl), (bl, tl)] {
        // durchgehend: erste Zahl ist die Mindestbreite (0), nicht der Weg
        b.dline(
            [a.0, a.1, e.0, e.1],
            w,
            c,
            if dash.0 > 0.0 { d } else { 0.0 },
            dash.0,
            dash.1,
        );
        d += ((e.0 - a.0).powi(2) + (e.1 - a.1).powi(2)).sqrt();
    }
}

fn round_rect(ctx: &Ctx, x: f64, y: f64, w: f64, h: f64, r: f64) -> Result<(), JsValue> {
    ctx.move_to(x + r, y);
    ctx.arc_to(x + w, y, x + w, y + h, r)?;
    ctx.arc_to(x + w, y + h, x, y + h, r)?;
    ctx.arc_to(x, y + h, x, y, r)?;
    ctx.arc_to(x, y, x + w, y, r)?;
    ctx.close_path();
    Ok(())
}

fn dash(ctx: &Ctx, d: &[f64]) -> Result<(), JsValue> {
    let a = js_sys::Array::new();
    for v in d {
        a.push(&JsValue::from_f64(*v));
    }
    ctx.set_line_dash(&a)
}

/// Fräser von oben (rackView.ts drawCutterEnd): Querschnitt mit Spannuten, Metall-Verlauf
fn cutter_end(ctx: &Ctx, x: f64, y: f64, r: f64, flutes: f64) -> Result<(), JsValue> {
    let n = flutes.round().clamp(1.0, 8.0);
    ctx.begin_path();
    if r < 3.0 {
        ctx.arc(x, y, r, 0.0, 2.0 * PI)?;
    } else {
        let core = (0.445 + 0.056 * n).min(0.74);
        for i in 0..=72 {
            let a = i as f64 / 72.0 * 2.0 * PI;
            let q = r * flute_section(a / (2.0 * PI / n), core);
            if i > 0 {
                ctx.line_to(x + q * a.cos(), y - q * a.sin());
            } else {
                ctx.move_to(x + q, y);
            }
        }
    }
    ctx.close_path();
    let g = ctx.create_linear_gradient(x - r, y - r, x + r, y + r);
    g.add_color_stop(0.0, "#f4f6f8")?;
    g.add_color_stop(0.5, "#aab2bd")?;
    g.add_color_stop(1.0, "#6a727e")?;
    ctx.set_fill_style_str("rgba(15,17,21,0.55)");
    ctx.fill();
    ctx.set_fill_style_canvas_gradient(&g);
    ctx.fill();
    ctx.set_stroke_style_str("rgba(20,22,26,0.7)");
    ctx.set_line_width(0.8);
    ctx.stroke();
    Ok(())
}

impl View2d {
    pub(crate) fn set_deco_json(&mut self, json: &str) -> Result<(), JsValue> {
        self.deco.deco =
            serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(())
    }

    fn scratch(&mut self) -> Result<HtmlCanvasElement, JsValue> {
        if let Some(c) = &self.deco.canvas {
            return Ok(c.clone());
        }
        let doc = web_sys::window()
            .and_then(|w| w.document())
            .ok_or("document")?;
        let c: HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
        self.deco.canvas = Some(c.clone());
        Ok(c)
    }

    fn measure(&mut self, font: &str, text: &str) -> f64 {
        let Ok(c) = self.scratch() else { return 0.0 };
        let Ok(Some(ctx)) = c.get_context("2d") else {
            return 0.0;
        };
        let Ok(ctx) = ctx.dyn_into::<Ctx>() else {
            return 0.0;
        };
        ctx.set_font(font);
        ctx.measure_text(text).map(|m| m.width()).unwrap_or(0.0)
    }

    /// Bildchen holen oder malen (Größe in CSS-Pixeln; gemalt mit dem Bildschirm-Faktor)
    fn sprite(
        &mut self,
        key: &str,
        w: f64,
        h: f64,
        ox: f64,
        oy: f64,
        tw: f64,
        paint: &dyn Fn(&Ctx) -> Result<(), JsValue>,
    ) -> bool {
        if self.deco.sprites.contains_key(key) {
            return true;
        }
        // beim Zoomen entstehen neue Größen: nicht endlos sammeln
        if self.deco.sprites.len() > 300 {
            for (_, s) in self.deco.sprites.drain() {
                self.gl.delete_texture(Some(&s.tex));
            }
        }
        let k = self.deco.k;
        let Ok(c) = self.scratch() else { return false };
        let made = (|| -> Result<Sprite, JsValue> {
            let (pw, ph) = (
                (w * k).ceil().max(1.0) as u32,
                (h * k).ceil().max(1.0) as u32,
            );
            // neue Größe setzt auch den Zeichen-Zustand zurück und leert das Bild
            c.set_width(pw);
            c.set_height(ph);
            let ctx: Ctx = c.get_context("2d")?.ok_or("2d")?.dyn_into()?;
            ctx.scale(k, k)?;
            paint(&ctx)?;
            let gl = &self.gl;
            let tex = gl.create_texture().ok_or("texture")?;
            gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
            gl.pixel_storei(GL::UNPACK_PREMULTIPLY_ALPHA_WEBGL, 0);
            gl.tex_image_2d_with_u32_and_u32_and_html_canvas_element(
                GL::TEXTURE_2D,
                0,
                GL::RGBA as i32,
                GL::RGBA,
                GL::UNSIGNED_BYTE,
                &c,
            )?;
            for (p, v) in [
                (GL::TEXTURE_MIN_FILTER, GL::NEAREST),
                (GL::TEXTURE_MAG_FILTER, GL::NEAREST),
                (GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE),
                (GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameteri(GL::TEXTURE_2D, p, v as i32);
            }
            gl.bind_texture(GL::TEXTURE_2D, None);
            Ok(Sprite {
                tex,
                w: pw as f64,
                h: ph as f64,
                ox,
                oy,
                tw,
            })
        })();
        match made {
            Ok(s) => {
                self.deco.sprites.insert(key.to_string(), s);
                true
            }
            Err(_) => false,
        }
    }

    /// Text-Bildchen; Antwort: Schlüssel. Ausrichtung beim Zeichnen (links, Mitte, rechts)
    fn text_sprite(&mut self, text: &str, t: &Text) -> Option<String> {
        let key = format!("txt|{}|{}|{:?}|{}|{}", t.font, t.fill, t.halo, t.base, text);
        if self.deco.sprites.contains_key(&key) {
            return Some(key);
        }
        let tw = self.measure(&t.font, text);
        let pad = 3.0;
        let hh = (t.size * 1.5).ceil();
        let oy = pad
            + match t.base {
                "top" => 0.0,
                "bottom" => hh,
                _ => hh / 2.0,
            };
        let (font, fill, halo, base, s) = (
            t.font.clone(),
            t.fill.to_string(),
            t.halo.map(|(c, w)| (c.to_string(), w)),
            t.base.to_string(),
            text.to_string(),
        );
        let ok = self.sprite(
            &key,
            tw.ceil() + 2.0 * pad,
            hh + 2.0 * pad,
            pad,
            oy,
            tw,
            &|ctx| {
                ctx.set_font(&font);
                ctx.set_text_align("left");
                ctx.set_text_baseline(&base);
                if let Some((c, w)) = &halo {
                    ctx.set_line_width(*w);
                    ctx.set_line_join("round");
                    ctx.set_stroke_style_str(c);
                    ctx.stroke_text(&s, pad, oy)?;
                }
                ctx.set_fill_style_str(&fill);
                ctx.fill_text(&s, pad, oy)
            },
        );
        ok.then_some(key)
    }

    /// Bildchen an Stellen zeichnen: Schlüssel, linke und obere Kante (Bildschirm-Pixel)
    pub(crate) fn draw_sprites(&self, fr: &Frame, list: &[(String, f64, f64)]) {
        if list.is_empty() {
            return;
        }
        let gl = &self.gl;
        gl.use_program(Some(&self.tex));
        gl.uniform2f(Some(&self.u_tex[0]), fr.w as f32, fr.h as f32);
        gl.uniform1f(Some(&self.u_tex[1]), 1.0);
        gl.uniform2f(Some(&self.u_tex[2]), 0.0, 0.0);
        gl.uniform1f(Some(&self.u_tex[3]), 0.0);
        gl.uniform1i(Some(&self.u_tex[4]), 0);
        gl.uniform4f(Some(&self.u_tex[5]), 1.0, 1.0, 1.0, 1.0);
        gl.active_texture(GL::TEXTURE0);
        gl.bind_vertex_array(Some(&self.tex_vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&self.tex_buf));
        for (key, l, t) in list {
            let Some(s) = self.deco.sprites.get(key) else {
                continue;
            };
            let (l, t) = (l.round() as f32, t.round() as f32);
            let (r, b) = (l + s.w as f32, t + s.h as f32);
            // Bildschirm-Lage: Maßstab 1, keine Verschiebung, y umgedreht (der Shader rechnet bedh − y)
            let q = [
                l, -t, 0.0, 0.0, r, -t, 1.0, 0.0, l, -b, 0.0, 1.0, r, -b, 1.0, 1.0,
            ];
            gl.bind_texture(GL::TEXTURE_2D, Some(&s.tex));
            // SAFETY: wie upload – buffer_data kopiert sofort
            unsafe {
                gl.buffer_data_with_array_buffer_view(
                    GL::ARRAY_BUFFER,
                    &js_sys::Float32Array::view(&q),
                    GL::STREAM_DRAW,
                )
            };
            gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);
        }
        gl.bind_vertex_array(None);
        gl.bind_texture(GL::TEXTURE_2D, None);
    }

    /// Text zeichnen: Anker (Bildschirm-Pixel), Ausrichtung -1 links, 0 Mitte, 1 rechts
    pub(crate) fn text_at(
        &mut self,
        fr: &Frame,
        out: &mut Vec<(String, f64, f64)>,
        text: &str,
        t: &Text,
        x: f64,
        y: f64,
        align: i32,
    ) {
        if text.is_empty() {
            return;
        }
        let Some(key) = self.text_sprite(text, t) else {
            return;
        };
        let s = &self.deco.sprites[&key];
        let shift = match align {
            -1 => 0.0,
            0 => s.tw / 2.0,
            _ => s.tw,
        };
        out.push((key, x - (s.ox + shift) * fr.k, y - s.oy * fr.k));
    }

    /// Text-Bildchen für einen Anker: Schlüssel, linke obere Ecke relativ zum Anker (Bildschirm-Pixel, ungedreht) und
    /// Größe des Bildchens (Bildschirm-Pixel); Ausrichtung -1 links, 0 Mitte, 1 rechts
    pub(crate) fn text_box(
        &mut self,
        fr: &Frame,
        text: &str,
        t: &Text,
        align: i32,
    ) -> Option<(String, f64, f64, f64, f64)> {
        if text.is_empty() {
            return None;
        }
        let key = self.text_sprite(text, t)?;
        let s = &self.deco.sprites[&key];
        let shift = match align {
            -1 => 0.0,
            0 => s.tw / 2.0,
            _ => s.tw,
        };
        let (l, top, w, h) = (-(s.ox + shift) * fr.k, -s.oy * fr.k, s.w, s.h);
        Some((key, l, top, w, h))
    }

    /// Bildchen als Vierecke: Ecken oben links, oben rechts, unten links, unten rechts (Bildschirm-Pixel), Deckkraft
    pub(crate) fn draw_sprite_quads(&self, fr: &Frame, list: &[(String, [f64; 8], f32)]) {
        if list.is_empty() {
            return;
        }
        let gl = &self.gl;
        gl.use_program(Some(&self.tex));
        gl.uniform2f(Some(&self.u_tex[0]), fr.w as f32, fr.h as f32);
        gl.uniform1f(Some(&self.u_tex[1]), 1.0);
        gl.uniform2f(Some(&self.u_tex[2]), 0.0, 0.0);
        gl.uniform1f(Some(&self.u_tex[3]), 0.0);
        gl.uniform1i(Some(&self.u_tex[4]), 0);
        gl.active_texture(GL::TEXTURE0);
        gl.bind_vertex_array(Some(&self.tex_vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&self.tex_buf));
        for (key, c, a) in list {
            let Some(s) = self.deco.sprites.get(key) else {
                continue;
            };
            gl.uniform4f(Some(&self.u_tex[5]), 1.0, 1.0, 1.0, *a);
            // y umgedreht wie in draw_sprites (der Shader rechnet bedh − y)
            let q = [
                c[0] as f32,
                -c[1] as f32,
                0.0,
                0.0,
                c[2] as f32,
                -c[3] as f32,
                1.0,
                0.0,
                c[4] as f32,
                -c[5] as f32,
                0.0,
                1.0,
                c[6] as f32,
                -c[7] as f32,
                1.0,
                1.0,
            ];
            gl.bind_texture(GL::TEXTURE_2D, Some(&s.tex));
            // SAFETY: wie upload – buffer_data kopiert sofort
            unsafe {
                gl.buffer_data_with_array_buffer_view(
                    GL::ARRAY_BUFFER,
                    &js_sys::Float32Array::view(&q),
                    GL::STREAM_DRAW,
                )
            };
            gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);
        }
        gl.bind_vertex_array(None);
        gl.bind_texture(GL::TEXTURE_2D, None);
    }

    /// Flächen (mm-Rechtecke) in einer Farbe
    pub(crate) fn draw_rects(&self, fr: &Frame, list: &[([f64; 4], [f32; 4])]) {
        if list.is_empty() {
            return;
        }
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
        gl.bind_texture(GL::TEXTURE_2D, Some(&self.white));
        for (r, c) in list {
            let m = |v: f64| (v * MM_TO_PIXEL) as f32;
            let (a, b, cc, d) = (m(r[0]), m(r[1]), m(r[2]), m(r[3]));
            let q = [
                a, b, 0.0, 0.0, cc, b, 1.0, 0.0, a, d, 0.0, 1.0, cc, d, 1.0, 1.0,
            ];
            gl.uniform4f(Some(&self.u_tex[5]), c[0], c[1], c[2], c[3]);
            // SAFETY: wie upload – buffer_data kopiert sofort
            unsafe {
                gl.buffer_data_with_array_buffer_view(
                    GL::ARRAY_BUFFER,
                    &js_sys::Float32Array::view(&q),
                    GL::STREAM_DRAW,
                )
            };
            gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);
        }
        gl.bind_vertex_array(None);
        gl.bind_texture(GL::TEXTURE_2D, None);
    }

    /// Linien zeichnen: Welt-Lage (Punkte in Welt-Pixeln) oder Bildschirm-Lage (Punkte in Bildschirm-Pixeln, y negativ)
    pub(crate) fn draw_lines(&mut self, fr: &Frame, b: &Batch, screen: bool) {
        if b.len() == 0 {
            return;
        }
        let gl = &self.gl;
        gl.use_program(Some(&self.line));
        gl.uniform1f(Some(&self.u_hard), 0.0);
        gl.uniform2f(Some(&self.u_line[0]), fr.w as f32, fr.h as f32);
        if screen {
            gl.uniform1f(Some(&self.u_line[1]), 1.0);
            gl.uniform2f(Some(&self.u_line[2]), 0.0, 0.0);
            gl.uniform1f(Some(&self.u_line[3]), 0.0);
        } else {
            gl.uniform1f(Some(&self.u_line[1]), fr.scale as f32);
            gl.uniform2f(Some(&self.u_line[2]), fr.ox as f32, fr.oy as f32);
            gl.uniform1f(Some(&self.u_line[3]), fr.bedh as f32);
        }
        upload(gl, &mut self.ovl, b, GL::STREAM_DRAW);
        draw_layer(gl, &self.locs, &self.ovl, None);
    }

    /// gefüllte Kreise in Bildschirm-Pixeln
    fn draw_discs(&self, fr: &Frame, list: &[(f64, f64, f64, Rgba)]) {
        if list.is_empty() {
            return;
        }
        let gl = &self.gl;
        gl.use_program(Some(&self.fill));
        gl.uniform2f(Some(&self.u_fill[0]), fr.w as f32, fr.h as f32);
        gl.uniform1f(Some(&self.u_fill[1]), 1.0);
        gl.uniform2f(Some(&self.u_fill[2]), 0.0, 0.0);
        gl.uniform1f(Some(&self.u_fill[3]), 0.0);
        gl.bind_vertex_array(Some(&self.mark_vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&self.mark_buf));
        for (x, y, r, c) in list {
            let n = 32;
            let v: Vec<f32> = (0..n)
                .flat_map(|i| {
                    let (a0, a1) = (
                        i as f64 / n as f64 * 2.0 * PI,
                        (i + 1) as f64 / n as f64 * 2.0 * PI,
                    );
                    [
                        *x,
                        -*y,
                        x + r * a0.cos(),
                        -(y + r * a0.sin()),
                        x + r * a1.cos(),
                        -(y + r * a1.sin()),
                    ]
                    .map(|v| v as f32)
                })
                .collect();
            gl.uniform4f(
                Some(&self.u_fill[4]),
                c[0] as f32 / 255.0,
                c[1] as f32 / 255.0,
                c[2] as f32 / 255.0,
                c[3] as f32 / 255.0,
            );
            // SAFETY: wie upload – buffer_data kopiert sofort
            unsafe {
                gl.buffer_data_with_array_buffer_view(
                    GL::ARRAY_BUFFER,
                    &js_sys::Float32Array::view(&v),
                    GL::STREAM_DRAW,
                )
            };
            gl.draw_arrays(GL::TRIANGLES, 0, (v.len() / 2) as i32);
        }
        gl.bind_vertex_array(None);
    }

    /// Bildschirm-Faktor der Bildchen (Texte, Marken): neuer Faktor = alle neu malen
    pub(crate) fn sprite_k(&mut self, k: f64) {
        if k != self.deco.k {
            for (_, s) in self.deco.sprites.drain() {
                self.gl.delete_texture(Some(&s.tex));
            }
            self.deco.k = k;
        }
    }

    /// Spannplatz und Werkzeug-Reihe (unter den Formen, wie im Fenster nach der Platte)
    pub(crate) fn draw_deco_under(&mut self, fr: &Frame) {
        self.sprite_k(fr.k);
        let k = fr.k;
        let place = self.deco.deco.place.take();
        if let Some(p) = &place {
            // Backen: feste kräftiger, bewegliche gestrichelt
            let rects: Vec<([f64; 4], [f32; 4])> = p
                .jaws
                .iter()
                .map(|j| {
                    (
                        [j.x, j.y, j.x + j.w, j.y + j.h],
                        [
                            120.0 / 255.0,
                            130.0 / 255.0,
                            145.0 / 255.0,
                            if j.fixed { 0.45 } else { 0.22 },
                        ],
                    )
                })
                .collect();
            self.draw_rects(fr, &rects);
            let mut b = Batch::default();
            for j in &p.jaws {
                rect_lines(
                    &mut b,
                    [j.x, j.y, j.x + j.w, j.y + j.h],
                    1.2,
                    css(&p.jaw),
                    if j.fixed { (0.0, 0.0) } else { (5.0, 4.0) },
                );
            }
            self.draw_lines(fr, &b, false);
            // feste Ecke: Anschlag-Winkel nach außen (flache Enden, spitze Ecke), Punkt und Name
            let (cx, cy) = (fr.x(p.cx), fr.y(p.cy));
            let (ox, oy) = (p.ox * k, p.oy * k);
            let col = css(&p.line);
            let hw = 1.25 * k;
            let (ax, ay) = (cx + ox * 4.0, cy + oy * 4.0);
            let sx = ox.signum();
            let sy = oy.signum();
            let mut a = Batch::default();
            // waagrecht: vom Ende bis zur Ecke (um die halbe Breite weiter), senkrecht: von der Ecke (ab der halben Breite)
            a.dline(
                [
                    (ax - ox * 26.0) as f32,
                    -ay as f32,
                    (ax + sx * hw) as f32,
                    -ay as f32,
                ],
                2.5,
                col,
                0.0,
                0.0,
                3.0,
            );
            a.dline(
                [
                    ax as f32,
                    -(ay + sy * hw) as f32,
                    ax as f32,
                    -(ay - oy * 26.0) as f32,
                ],
                2.5,
                col,
                0.0,
                0.0,
                3.0,
            );
            self.draw_lines(fr, &a, true);
            self.draw_discs(fr, &[(cx, cy, 4.0 * k, col)]);
            let t = Text {
                font: "600 12px sans-serif".into(),
                size: 12.0,
                fill: &p.line,
                halo: None,
                base: if p.oy < 0.0 { "bottom" } else { "top" },
            };
            let mut sp = vec![];
            // zur Mitte hin ausgerichtet, damit der Name im Bild bleibt
            self.text_at(
                fr,
                &mut sp,
                &p.name,
                &t,
                cx,
                cy + oy * 10.0,
                if p.ox > 0.0 { 1 } else { -1 },
            );
            self.draw_sprites(fr, &sp);
        }
        self.deco.deco.place = place;

        let rack = self.deco.deco.rack.take();
        if let Some(r) = &rack {
            let line = css(&r.line);
            let pm = fr.px_mm();
            self.draw_rects(
                fr,
                &[(r.bx, [120.0 / 255.0, 130.0 / 255.0, 145.0 / 255.0, 0.18])],
            );
            let mut b = Batch::default();
            if let Some(w) = r.wide {
                rect_lines(&mut b, w, 1.2, line, (4.0, 4.0));
            }
            rect_lines(&mut b, r.bx, 1.2, line, (0.0, 0.0));
            self.draw_lines(fr, &b, false);
            // Plätze: belegt = Spannmutter (Metall, Ring in Werkzeugfarbe, Fräser von oben), leer = gestrichelter Kreis
            let mut heads = vec![];
            let mut nums = vec![];
            let mut arrows = Batch::default();
            for p in &r.parts {
                let (x, y) = (fr.x(p.x), fr.y(p.y));
                let rr = (p.size / 2.0 * pm * 0.8).max(3.0);
                let rc = (rr * 0.7).min((p.dia / 2.0 * pm).max(1.0));
                let pad = 3.0;
                let s = 2.0 * (rr + pad);
                let key = format!(
                    "slot|{:.2}|{}|{:.2}|{}|{}|{}",
                    rr,
                    p.color,
                    if p.dia > 0.0 { rc } else { 0.0 },
                    p.flutes,
                    r.line,
                    p.dia > 0.0
                );
                let (color, line_s, dia, flutes) =
                    (p.color.clone(), r.line.clone(), p.dia, p.flutes);
                let c = rr + pad;
                let ok = self.sprite(&key, s, s, c, c, 0.0, &|ctx| {
                    ctx.begin_path();
                    ctx.arc(c, c, rr, 0.0, 2.0 * PI)?;
                    if !color.is_empty() {
                        let g = ctx.create_radial_gradient(
                            c - rr * 0.35,
                            c - rr * 0.4,
                            rr * 0.1,
                            c,
                            c,
                            rr,
                        )?;
                        g.add_color_stop(0.0, "#e3e7ec")?;
                        g.add_color_stop(0.55, "#8a93a1")?;
                        g.add_color_stop(1.0, "#4b525d")?;
                        ctx.set_fill_style_canvas_gradient(&g);
                        ctx.fill();
                        ctx.set_stroke_style_str(&color);
                        ctx.set_line_width(2.0);
                        ctx.stroke();
                        ctx.begin_path();
                        ctx.arc(c, c, rr * 0.78, 0.0, 2.0 * PI)?;
                        ctx.set_stroke_style_str("rgba(20,22,26,0.45)");
                        ctx.set_line_width(1.0);
                        ctx.stroke();
                        if dia > 0.0 {
                            cutter_end(ctx, c, c, rc, if flutes > 0.0 { flutes } else { 2.0 })?;
                        }
                    } else {
                        ctx.set_fill_style_str("rgba(120,130,145,0.15)");
                        ctx.fill();
                        ctx.set_stroke_style_str(&line_s);
                        ctx.set_line_width(1.6);
                        dash(ctx, &[3.0, 3.0])?;
                        ctx.stroke();
                    }
                    Ok(())
                });
                if ok {
                    heads.push((key, x - c * k, y - c * k));
                }
                if let Some(o) = p.arrow {
                    // Pfeil: von hier fährt die Spindel ein (über dem Kopf, unter der Nummer)
                    arrows.dline(
                        [
                            (o[0] * MM_TO_PIXEL) as f32,
                            (o[1] * MM_TO_PIXEL) as f32,
                            (p.x * MM_TO_PIXEL) as f32,
                            (p.y * MM_TO_PIXEL) as f32,
                        ],
                        1.0,
                        line,
                        0.0,
                        2.0,
                        4.0,
                    );
                }
                let fs = (rr * 0.8).clamp(9.0, 15.0);
                let halo = (!p.color.is_empty()).then_some((r.halo.as_str(), 3.0));
                let t = Text {
                    font: format!("700 {}px sans-serif", fs),
                    size: fs,
                    fill: &r.num,
                    halo,
                    base: "middle",
                };
                self.text_at(fr, &mut nums, &p.n.to_string(), &t, x, y, 0);
            }
            self.draw_sprites(fr, &heads);
            self.draw_lines(fr, &arrows, false);
            self.draw_sprites(fr, &nums);
            let mut labels = vec![];
            let t = Text {
                font: "600 12px sans-serif".into(),
                size: 12.0,
                fill: &r.line,
                halo: None,
                base: "bottom",
            };
            self.text_at(
                fr,
                &mut labels,
                &r.title,
                &t,
                fr.x(r.bx[0]),
                fr.y(r.bx[3]) - 4.0 * k,
                -1,
            );
            // fester Längensensor: Kreis mit Kreuz, Name darunter
            if let Some(s) = &r.sensor {
                let (x, y) = (fr.x(s.x), fr.y(s.y));
                let rr = (8.0 * pm).max(4.0) * k;
                let col = css("#ffb020");
                let mut b = Batch::default();
                let n = 48;
                for i in 0..n {
                    let (a0, a1) = (
                        i as f64 / n as f64 * 2.0 * PI,
                        (i + 1) as f64 / n as f64 * 2.0 * PI,
                    );
                    b.dline(
                        [
                            (x + rr * a0.cos()) as f32,
                            -(y + rr * a0.sin()) as f32,
                            (x + rr * a1.cos()) as f32,
                            -(y + rr * a1.sin()) as f32,
                        ],
                        1.6,
                        col,
                        0.0,
                        0.0,
                        0.0,
                    );
                }
                b.dline(
                    [
                        (x - rr * 1.4) as f32,
                        -y as f32,
                        (x + rr * 1.4) as f32,
                        -y as f32,
                    ],
                    1.6,
                    col,
                    0.0,
                    0.0,
                    3.0,
                );
                b.dline(
                    [
                        x as f32,
                        -(y - rr * 1.4) as f32,
                        x as f32,
                        -(y + rr * 1.4) as f32,
                    ],
                    1.6,
                    col,
                    0.0,
                    0.0,
                    3.0,
                );
                self.draw_lines(fr, &b, true);
                let t = Text {
                    font: "600 12px sans-serif".into(),
                    size: 12.0,
                    fill: "#ffb020",
                    halo: None,
                    base: "top",
                };
                self.text_at(fr, &mut labels, &s.label, &t, x, y + rr * 1.5, 0);
            }
            self.draw_sprites(fr, &labels);
        }
        self.deco.deco.rack = rack;
    }

    /// Werkzeug-Marken T1, T2 … über den Formen (nur bei mehr als einem Werkzeug; das Fenster schickt sie dann)
    pub(crate) fn draw_badges(&mut self, fr: &Frame) {
        let badges = std::mem::take(&mut self.deco.deco.badges);
        let k = fr.k;
        let mut placed: Vec<(f64, f64)> = vec![];
        let mut list = vec![];
        for b in &badges {
            let key = format!("badge|{}|{}", b.t, b.c);
            if !self.deco.sprites.contains_key(&key) {
                let w = (self.measure("bold 10px sans-serif", &b.t) + 8.0).max(20.0);
                let (label, col) = (b.t.clone(), b.c.clone());
                self.sprite(&key, w + 2.0, 16.0, 1.0, 1.0, w, &|ctx| {
                    ctx.set_font("bold 10px sans-serif");
                    ctx.set_text_baseline("middle");
                    ctx.set_text_align("center");
                    ctx.set_fill_style_str("rgba(16,16,20,0.85)");
                    ctx.set_stroke_style_str(&col);
                    ctx.set_line_width(1.2);
                    ctx.begin_path();
                    round_rect(ctx, 1.0, 1.0, w, 14.0, 4.0)?;
                    ctx.fill();
                    ctx.stroke();
                    ctx.set_fill_style_str(&col);
                    ctx.fill_text(&label, 1.0 + w / 2.0, 1.0 + 7.5)
                });
            }
            let Some(s) = self.deco.sprites.get(&key) else {
                continue;
            };
            let (w, h) = (s.tw, 14.0);
            // CSS-Pixel wie im Fenster: links an der Form, darüber; nicht genau übereinander stapeln
            let mut x = (b.x * fr.scale + fr.ox) / k - 2.0;
            let y = ((fr.bedh - b.y) * fr.scale + fr.oy) / k - h - 3.0;
            while placed
                .iter()
                .any(|p| (p.0 - x).abs() < w && (p.1 - y).abs() < h)
            {
                x += w + 2.0;
            }
            placed.push((x, y));
            list.push((key, (x - 1.0) * k, (y - 1.0) * k));
        }
        self.draw_sprites(fr, &list);
        self.deco.deco.badges = badges;
    }
}
