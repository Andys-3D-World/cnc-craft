//! Überlagerung der 2D-Ansicht: was bisher über die Formen gemalt wurde (Auswahlrahmen, Griffe, Fangpunkte,
//! Zeichen-Vorschau, Maße, Drehachse, verknüpfte Kopien, Zweiseitig fräsen, Teilen, Neu einlesen, Plotter-Weg,
//! Statuszeile). Das Fenster nimmt seine Zeichen-Befehle auf (overlayRec.ts) und schickt sie als Zahlenfolge; Rust
//! baut daraus Pfade (Bögen, Ellipsen, abgerundete Rechtecke, Drehen und Verschieben), Striche (auch gestrichelt),
//! Flächen (nonzero / evenodd) und Texte und zeichnet sie über das fertige Bild. Nur Anzeige.

use super::*;
use deco::{Frame, Text};
use std::f64::consts::PI;
use web_sys::WebGlFramebuffer;

/// Befehle der Zahlenfolge (gleiche Nummern wie overlayRec.ts)
const BEGIN: u32 = 1;
const MOVE: u32 = 2;
const LINE: u32 = 3;
const CLOSE: u32 = 4;
const ARC: u32 = 5;
const ELLIPSE: u32 = 6;
const RECT: u32 = 7;
const RRECT: u32 = 8;
const MATRIX: u32 = 10;
const STROKE: u32 = 20;
const FILL: u32 = 21;
const TEXT: u32 = 22;
const FILL_RECT: u32 = 23;
const STROKE_RECT: u32 = 24;

/// Hilfsbild für durchscheinende Striche (Bildpuffer, Bild, Breite, Höhe)
#[derive(Default)]
pub(crate) struct OvlState {
    fbo: Option<(WebGlFramebuffer, WebGlTexture, i32, i32)>,
}

/// Teilweg: Punkte (CSS-Pixel, schon mit der Lage-Matrix gerechnet), geschlossen?
struct Sub {
    pts: Vec<[f64; 2]>,
    closed: bool,
}

/// Weg wie im Fenster: moveTo, lineTo, closePath, Bögen …
#[derive(Default)]
struct Path {
    subs: Vec<Sub>,
}

impl Path {
    fn move_to(&mut self, p: [f64; 2]) {
        self.subs.push(Sub {
            pts: vec![p],
            closed: false,
        });
    }
    fn line_to(&mut self, p: [f64; 2]) {
        match self.subs.last_mut() {
            Some(s) if !s.closed => s.pts.push(p),
            // nach closePath beginnt der nächste Teilweg am Anfang des geschlossenen
            Some(s) => {
                let a = s.pts[0];
                self.subs.push(Sub {
                    pts: vec![a, p],
                    closed: false,
                });
            }
            None => self.move_to(p),
        }
    }
    fn close(&mut self) {
        if let Some(s) = self.subs.last_mut() {
            if !s.pts.is_empty() {
                s.closed = true;
            }
        }
    }
    /// Rand-Box (CSS-Pixel)
    fn bbox(&self) -> Option<[f64; 4]> {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for s in &self.subs {
            for p in &s.pts {
                b = [
                    b[0].min(p[0]),
                    b[1].min(p[1]),
                    b[2].max(p[0]),
                    b[3].max(p[1]),
                ];
            }
        }
        (b[0] <= b[2]).then_some(b)
    }
}

/// Lage-Matrix des Fensters (a b c d e f) auf einen Punkt
fn apply(m: &[f64; 6], x: f64, y: f64) -> [f64; 2] {
    [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
}

/// Bogen-Schritte: Abweichung höchstens etwa eine Viertel-Pixel
fn arc_steps(sweep: f64, r_px: f64) -> usize {
    let r = r_px.max(0.5);
    let step = 2.0 * (1.0 - (0.25 / r).min(1.0)).acos();
    let n = if step > 1e-6 {
        (sweep.abs() / step).ceil()
    } else {
        4.0
    };
    (n as usize).clamp(4, 512)
}

/// Überstrichener Winkel wie ctx.arc / ctx.ellipse
fn sweep_of(a0: f64, a1: f64, ccw: bool) -> f64 {
    let tau = 2.0 * PI;
    if !ccw {
        if a1 - a0 >= tau {
            tau
        } else {
            (a1 - a0).rem_euclid(tau)
        }
    } else if a0 - a1 >= tau {
        -tau
    } else {
        -(a0 - a1).rem_euclid(tau)
    }
}

/// Bogen einer (gedrehten) Ellipse als Punkte (vor der Lage-Matrix)
#[allow(clippy::too_many_arguments)]
fn ellipse_pts(
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    rot: f64,
    a0: f64,
    a1: f64,
    ccw: bool,
    px: f64,
) -> Vec<[f64; 2]> {
    let sw = sweep_of(a0, a1, ccw);
    let n = arc_steps(sw, rx.abs().max(ry.abs()) * px);
    let (cr, sr) = (rot.cos(), rot.sin());
    (0..=n)
        .map(|i| {
            let a = a0 + sw * i as f64 / n as f64;
            let (x, y) = (rx * a.cos(), ry * a.sin());
            [cx + x * cr - y * sr, cy + x * sr + y * cr]
        })
        .collect()
}

/// Strichel-Muster wie setLineDash: ungerade Anzahl wird verdoppelt, nur Nullen = durchgehend
fn dash_list(d: &[f64]) -> Vec<f64> {
    let mut v: Vec<f64> = d.iter().map(|x| x.max(0.0)).collect();
    if v.len() % 2 == 1 {
        v.extend(v.clone());
    }
    if v.iter().sum::<f64>() <= 0.0 {
        v.clear();
    }
    v
}

/// Linienstücke eines Wegs (Bildschirm-Lage: Bildschirm-Pixel, y negativ). cap: 0 flach, 1 rund, 2 eckig
fn stroke_batch(path: &Path, k: f64, w: f32, col: Rgba, cap: u32, dash: &[f64]) -> Batch {
    let mut b = Batch::default();
    let period: f64 = dash.iter().sum();
    for s in &path.subs {
        let mut pts: Vec<[f64; 2]> = s.pts.iter().map(|p| [p[0] * k, p[1] * k]).collect();
        if s.closed && pts.len() >= 2 {
            let (a, z) = (pts[0], pts[pts.len() - 1]);
            if (a[0] - z[0]).abs() > 1e-9 || (a[1] - z[1]).abs() > 1e-9 {
                pts.push(a);
            }
        }
        if pts.len() < 2 {
            continue;
        }
        let n = pts.len() - 1;
        let mut dist = 0.0;
        for i in 0..n {
            let (p, q) = (pts[i], pts[i + 1]);
            let len = hypot(q[0] - p[0], q[1] - p[1]);
            let seg = [p[0] as f32, -p[1] as f32, q[0] as f32, -q[1] as f32];
            if dash.is_empty() {
                // flache Enden nur an den Enden offener Wege; innen runde Ecken (wie lineJoin round)
                let caps = if cap == 0 && !s.closed {
                    (if i == 0 { 1 } else { 0 }) | (if i == n - 1 { 2 } else { 0 })
                } else {
                    0
                };
                b.dline(seg, w, col, 0.0, 0.0, caps as f32);
            } else {
                // je Strich des Musters ein Stück mit eigenem Anfang: sichtbar, wo (Weg − Anfang) mod Periode < Strich
                let mut at = 0.0;
                for j in (0..dash.len()).step_by(2) {
                    let on = dash[j];
                    if on > 0.0 {
                        let d0 = (dist - at * k).rem_euclid(period * k);
                        b.dline(seg, w, col, d0 as f32, on as f32, (period - on) as f32);
                    }
                    at += dash[j] + dash[j + 1];
                }
            }
            dist += len;
        }
    }
    b
}

pub(crate) fn rgba_f(c: Rgba, alpha: f64) -> (f32, f32, f32, f32) {
    (
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        (c[3] as f64 / 255.0 * alpha) as f32,
    )
}

/// Schriftgröße aus einer CSS-Schrift („600 12px system-ui“)
fn font_px(font: &str) -> f64 {
    font.split_whitespace()
        .find_map(|w| w.strip_suffix("px").and_then(|n| n.parse::<f64>().ok()))
        .unwrap_or(10.0)
}

impl View2d {
    /// Überlagerung zeichnen (über das zuletzt gezeichnete Bild): Zahlenfolge und Texte (getrennt durch \u{1})
    pub(crate) fn draw_overlay(&mut self, nums: &[f64], strs: &str) {
        let Some((w, h, k)) = self.ovl_frame else {
            return;
        };
        if nums.is_empty() {
            return;
        }
        let fr = Frame {
            w,
            h,
            scale: 1.0,
            ox: 0.0,
            oy: 0.0,
            bedh: 0.0,
            k,
        };
        let strs: Vec<&str> = strs.split('\u{1}').collect();
        let s_at = |v: f64| strs.get(v as usize).copied().unwrap_or("");
        let gl = self.gl.clone();
        gl.viewport(0, 0, w as i32, h as i32);
        gl.disable(GL::SCISSOR_TEST);
        gl.enable(GL::BLEND);
        gl.blend_func(GL::ONE, GL::ONE_MINUS_SRC_ALPHA);
        gl.stencil_mask(0xff);
        gl.clear_stencil(0);
        gl.clear(GL::STENCIL_BUFFER_BIT);
        gl.use_program(Some(&self.line));
        gl.uniform1f(Some(&self.u_dpr), k as f32);

        let mut m = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let mut path = Path::default();
        let mut i = 0;
        // Zahlen lesen; fehlt etwas (abgeschnittene Folge), endet die Überlagerung still
        macro_rules! take {
            ($n:expr) => {{
                if i + $n > nums.len() {
                    break;
                }
                let s = &nums[i..i + $n];
                i += $n;
                s
            }};
        }
        while i < nums.len() {
            let op = nums[i] as u32;
            i += 1;
            match op {
                BEGIN => path = Path::default(),
                MOVE => {
                    let a = take!(2);
                    path.move_to(apply(&m, a[0], a[1]));
                }
                LINE => {
                    let a = take!(2);
                    path.line_to(apply(&m, a[0], a[1]));
                }
                CLOSE => path.close(),
                ARC | ELLIPSE => {
                    let a = if op == ARC {
                        let a = take!(6);
                        [a[0], a[1], a[2], a[2], 0.0, a[3], a[4], a[5]]
                    } else {
                        let a = take!(8);
                        [a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]]
                    };
                    if a[2] < 0.0 || a[3] < 0.0 {
                        continue;
                    }
                    let pts = ellipse_pts(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7] != 0.0, k);
                    for p in pts {
                        path.line_to(apply(&m, p[0], p[1]));
                    }
                }
                RECT | RRECT => {
                    let a = if op == RECT {
                        let a = take!(4);
                        [a[0], a[1], a[2], a[3], 0.0]
                    } else {
                        let a = take!(5);
                        [a[0], a[1], a[2], a[3], a[4]]
                    };
                    let (x, y, rw, rh) = (a[0], a[1], a[2], a[3]);
                    let r = a[4].max(0.0).min(rw.abs() / 2.0).min(rh.abs() / 2.0);
                    if r <= 0.0 {
                        path.move_to(apply(&m, x, y));
                        path.line_to(apply(&m, x + rw, y));
                        path.line_to(apply(&m, x + rw, y + rh));
                        path.line_to(apply(&m, x, y + rh));
                    } else {
                        // Ecken im Uhrzeigersinn (Bildschirm), je Viertelbogen
                        let (sx, sy) = (rw.signum(), rh.signum());
                        let (x0, y0, x1, y1) = (x, y, x + rw, y + rh);
                        let corners = [
                            (x1 - sx * r, y0 + sy * r, -PI / 2.0),
                            (x1 - sx * r, y1 - sy * r, 0.0),
                            (x0 + sx * r, y1 - sy * r, PI / 2.0),
                            (x0 + sx * r, y0 + sy * r, PI),
                        ];
                        path.move_to(apply(&m, x0 + sx * r, y0));
                        for (cx, cy, a0) in corners {
                            for p in ellipse_pts(cx, cy, r, r, 0.0, a0, a0 + PI / 2.0, false, k) {
                                path.line_to(apply(&m, p[0], p[1]));
                            }
                        }
                    }
                    path.close();
                }
                MATRIX => {
                    let a = take!(6);
                    m = [a[0], a[1], a[2], a[3], a[4], a[5]];
                }
                STROKE | STROKE_RECT => {
                    let rect = if op == STROKE_RECT {
                        let a = take!(4);
                        Some([a[0], a[1], a[2], a[3]])
                    } else {
                        None
                    };
                    let a = take!(5);
                    let (col, alpha, lw, cap, nd) =
                        (s_at(a[0]), a[1], a[2], a[3] as u32, a[4] as usize);
                    let d = take!(nd).to_vec();
                    let dash = dash_list(&d);
                    if let Some(r) = rect {
                        let mut p = Path::default();
                        p.move_to(apply(&m, r[0], r[1]));
                        p.line_to(apply(&m, r[0] + r[2], r[1]));
                        p.line_to(apply(&m, r[0] + r[2], r[1] + r[3]));
                        p.line_to(apply(&m, r[0], r[1] + r[3]));
                        p.close();
                        self.ovl_stroke(&fr, &p, col, alpha, lw, cap, &dash);
                    } else {
                        self.ovl_stroke(&fr, &path, col, alpha, lw, cap, &dash);
                    }
                }
                FILL | FILL_RECT => {
                    let rect = if op == FILL_RECT {
                        let a = take!(4);
                        Some([a[0], a[1], a[2], a[3]])
                    } else {
                        None
                    };
                    let a = take!(3);
                    let (col, alpha, evenodd) = (s_at(a[0]), a[1], a[2] != 0.0);
                    if let Some(r) = rect {
                        let mut p = Path::default();
                        p.move_to(apply(&m, r[0], r[1]));
                        p.line_to(apply(&m, r[0] + r[2], r[1]));
                        p.line_to(apply(&m, r[0] + r[2], r[1] + r[3]));
                        p.line_to(apply(&m, r[0], r[1] + r[3]));
                        p.close();
                        self.ovl_fill(&fr, &p, col, alpha, evenodd);
                    } else {
                        self.ovl_fill(&fr, &path, col, alpha, evenodd);
                    }
                }
                TEXT => {
                    let a = take!(8);
                    let (text, font, col, alpha) = (s_at(a[0]), s_at(a[1]), s_at(a[2]), a[3]);
                    let base = match a[7] as u32 {
                        1 => "top",
                        2 => "middle",
                        3 => "bottom",
                        _ => "alphabetic",
                    };
                    let t = Text {
                        font: font.to_string(),
                        size: font_px(font),
                        fill: col,
                        halo: None,
                        base,
                    };
                    let anchor = apply(&m, a[4], a[5]);
                    let (ax, ay) = (anchor[0] * k, anchor[1] * k);
                    let Some((key, l, top, sw, sh)) = self.text_box(&fr, text, &t, a[6] as i32)
                    else {
                        continue;
                    };
                    let ang = m[1].atan2(m[0]);
                    let c = if ang.abs() < 1e-9 {
                        // ungedreht: ganze Pixel (scharf wie im Fenster)
                        let (l, t) = ((ax + l).round(), (ay + top).round());
                        [l, t, l + sw, t, l, t + sh, l + sw, t + sh]
                    } else {
                        let (co, si) = (ang.cos(), ang.sin());
                        let r = |x: f64, y: f64| [ax + x * co - y * si, ay + x * si + y * co];
                        let (p0, p1, p2, p3) = (
                            r(l, top),
                            r(l + sw, top),
                            r(l, top + sh),
                            r(l + sw, top + sh),
                        );
                        [p0[0], p0[1], p1[0], p1[1], p2[0], p2[1], p3[0], p3[1]]
                    };
                    self.draw_sprite_quads(&fr, &[(key, c, alpha as f32)]);
                }
                _ => break,
            }
        }
        gl.disable(GL::STENCIL_TEST);
        gl.stencil_mask(0xff);
        gl.color_mask(true, true, true, true);
    }

    /// Strich: deckend direkt; durchscheinend erst in ein Hilfsbild (weiß), dann einmal in der Farbe darüber –
    /// so wird jedes Pixel nur einmal getönt wie im Fenster (sonst dunkle Perlen an jeder Ecke)
    #[allow(clippy::too_many_arguments)]
    fn ovl_stroke(
        &mut self,
        fr: &Frame,
        path: &Path,
        col: &str,
        alpha: f64,
        lw: f64,
        cap: u32,
        dash: &[f64],
    ) {
        let c = css(col);
        let (r, g, b, a) = rgba_f(c, alpha);
        if a <= 0.0 || !(lw > 0.0) {
            return;
        }
        let w = lw as f32;
        if a >= 0.999 {
            let bt = stroke_batch(path, fr.k, w, c, cap, dash);
            self.draw_lines(fr, &bt, true);
            return;
        }
        let bt = stroke_batch(path, fr.k, w, [255, 255, 255, 255], cap, dash);
        if bt.len() == 0 {
            return;
        }
        let Some((fbo, tex)) = self.ovl_target(fr.w as i32, fr.h as i32) else {
            // ohne Hilfsbild: direkt (Ecken etwas dunkler)
            let bt = stroke_batch(path, fr.k, w, c, cap, dash);
            self.draw_lines(fr, &bt, true);
            return;
        };
        let gl = self.gl.clone();
        gl.bind_framebuffer(GL::FRAMEBUFFER, Some(&fbo));
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(GL::COLOR_BUFFER_BIT);
        self.draw_lines(fr, &bt, true);
        gl.bind_framebuffer(GL::FRAMEBUFFER, None);
        // Hilfsbild in der Farbe auflegen (Deckkraft = Abdeckung mal Farbe)
        gl.use_program(Some(&self.text));
        gl.uniform2f(Some(&self.u_text[0]), fr.w as f32, fr.h as f32);
        gl.uniform4f(Some(&self.u_text[1]), r, g, b, a);
        gl.uniform1i(Some(&self.u_text[2]), 0);
        gl.active_texture(GL::TEXTURE0);
        gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
        let (x1, y1) = (fr.w as f32, fr.h as f32);
        // Bildschirm oben = Bild oben (v = 1)
        let q: [f32; 24] = [
            0.0, 0.0, 0.0, 1.0, x1, 0.0, 1.0, 1.0, 0.0, y1, 0.0, 0.0, 0.0, y1, 0.0, 0.0, x1, 0.0,
            1.0, 1.0, x1, y1, 1.0, 0.0,
        ];
        gl.bind_vertex_array(Some(&self.text_vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&self.text_buf));
        // SAFETY: wie upload – buffer_data kopiert sofort
        unsafe {
            gl.buffer_data_with_array_buffer_view(
                GL::ARRAY_BUFFER,
                &js_sys::Float32Array::view(&q),
                GL::STREAM_DRAW,
            )
        };
        gl.draw_arrays(GL::TRIANGLES, 0, 6);
        gl.bind_vertex_array(None);
        gl.bind_texture(GL::TEXTURE_2D, None);
    }

    /// Hilfsbild in Größe der Fläche (einmal anlegen, bei neuer Größe neu)
    fn ovl_target(&mut self, w: i32, h: i32) -> Option<(WebGlFramebuffer, WebGlTexture)> {
        if let Some((f, t, fw, fh)) = &self.overlay.fbo {
            if *fw == w && *fh == h {
                return Some((f.clone(), t.clone()));
            }
        }
        let gl = &self.gl;
        if let Some((f, t, _, _)) = self.overlay.fbo.take() {
            gl.delete_framebuffer(Some(&f));
            gl.delete_texture(Some(&t));
        }
        let tex = gl.create_texture()?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
        gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            0,
            GL::RGBA as i32,
            w,
            h,
            0,
            GL::RGBA,
            GL::UNSIGNED_BYTE,
            None,
        )
        .ok()?;
        for (p, v) in [
            (GL::TEXTURE_MIN_FILTER, GL::NEAREST),
            (GL::TEXTURE_MAG_FILTER, GL::NEAREST),
            (GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE),
            (GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameteri(GL::TEXTURE_2D, p, v as i32);
        }
        gl.bind_texture(GL::TEXTURE_2D, None);
        let fbo = gl.create_framebuffer()?;
        gl.bind_framebuffer(GL::FRAMEBUFFER, Some(&fbo));
        gl.framebuffer_texture_2d(
            GL::FRAMEBUFFER,
            GL::COLOR_ATTACHMENT0,
            GL::TEXTURE_2D,
            Some(&tex),
            0,
        );
        let ok = gl.check_framebuffer_status(GL::FRAMEBUFFER) == GL::FRAMEBUFFER_COMPLETE;
        gl.bind_framebuffer(GL::FRAMEBUFFER, None);
        if !ok {
            gl.delete_framebuffer(Some(&fbo));
            gl.delete_texture(Some(&tex));
            return None;
        }
        self.overlay.fbo = Some((fbo.clone(), tex.clone(), w, h));
        Some((fbo, tex))
    }

    /// Fläche über die Schablone: Fächer je Teilweg (nonzero zählt hoch/runter, evenodd kippt ein Bit), dann ein
    /// Deckel über die Rand-Box dort, wo die Schablone nicht 0 ist (färbt jedes Pixel einmal)
    fn ovl_fill(&mut self, fr: &Frame, path: &Path, col: &str, alpha: f64, evenodd: bool) {
        let (r, g, b, a) = rgba_f(css(col), alpha);
        if a <= 0.0 {
            return;
        }
        let Some(bb) = path.bbox() else { return };
        let k = fr.k;
        let mut v: Vec<f32> = vec![];
        let mut fans = vec![];
        for s in &path.subs {
            if s.pts.len() < 3 {
                continue;
            }
            let start = (v.len() / 2) as i32;
            for p in &s.pts {
                v.extend_from_slice(&[(p[0] * k) as f32, -(p[1] * k) as f32]);
            }
            fans.push((start, s.pts.len() as i32));
        }
        if fans.is_empty() {
            return;
        }
        let cover = (v.len() / 2) as i32;
        let (x0, y0, x1, y1) = (
            (bb[0] * k - 1.0) as f32,
            -(bb[1] * k - 1.0) as f32,
            (bb[2] * k + 1.0) as f32,
            -(bb[3] * k + 1.0) as f32,
        );
        v.extend_from_slice(&[x0, y0, x1, y0, x0, y1, x1, y1]);
        let gl = &self.gl;
        gl.use_program(Some(&self.fill));
        gl.uniform2f(Some(&self.u_fill[0]), fr.w as f32, fr.h as f32);
        gl.uniform1f(Some(&self.u_fill[1]), 1.0);
        gl.uniform2f(Some(&self.u_fill[2]), 0.0, 0.0);
        gl.uniform1f(Some(&self.u_fill[3]), 0.0);
        gl.bind_vertex_array(Some(&self.mark_vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&self.mark_buf));
        // SAFETY: wie upload – buffer_data kopiert sofort
        unsafe {
            gl.buffer_data_with_array_buffer_view(
                GL::ARRAY_BUFFER,
                &js_sys::Float32Array::view(&v),
                GL::STREAM_DRAW,
            )
        };
        gl.enable(GL::STENCIL_TEST);
        gl.color_mask(false, false, false, false);
        gl.stencil_func(GL::ALWAYS, 0, 0xff);
        if evenodd {
            gl.stencil_mask(1);
            gl.stencil_op(GL::KEEP, GL::KEEP, GL::INVERT);
        } else {
            gl.stencil_mask(0xff);
            gl.stencil_op_separate(GL::FRONT, GL::KEEP, GL::KEEP, GL::INCR_WRAP);
            gl.stencil_op_separate(GL::BACK, GL::KEEP, GL::KEEP, GL::DECR_WRAP);
        }
        for (s, n) in fans {
            gl.draw_arrays(GL::TRIANGLE_FAN, s, n);
        }
        gl.color_mask(true, true, true, true);
        gl.stencil_mask(0xff);
        gl.stencil_func(GL::NOTEQUAL, 0, 0xff);
        gl.stencil_op(GL::ZERO, GL::ZERO, GL::ZERO);
        gl.uniform4f(Some(&self.u_fill[4]), r, g, b, a);
        gl.draw_arrays(GL::TRIANGLE_STRIP, cover, 4);
        gl.disable(GL::STENCIL_TEST);
        gl.bind_vertex_array(None);
    }
}
