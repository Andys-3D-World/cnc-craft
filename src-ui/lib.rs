//! OBERFLÄCHE IN RUST – Probestück (Weg A, 2.12.2026).
//!
//! View2d zeichnet den Arbeitsbereich wie `drawEverything` in src/render.ts, aber über die Grafikkarte (WebGL2):
//! Hintergrund, Bett, Raster, Bett-Rand und die Formen in den Farben der Fräs-Modi, ausgewählte grün.
//! Die Formen werden einmal in Linienstücke zerlegt (shapes.rs, dieselbe Rechnung wie überall) und liegen dann auf der
//! Grafikkarte; Verschieben und Zoomen ändern nur drei Zahlen. Gezeichnet werden nur Formen im Bild, beim Herauszoomen
//! mit weniger Punkten (Stufen, wie das Überspringen in tracePath). Noch nicht dabei: Lineal-Beschriftung, Fräserbreite,
//! Laser-Füllung, Plasma-Anfahrten, Material-Platte, Kamerabild, Fadenkreuz, gestrichelte Sperrzonen.
//! Nur Anzeige – nichts geht an die Maschine.
#[path = "../src-tauri/src/gcodesim.rs"]
#[allow(dead_code, unused_imports)]
mod gcodesim;
#[path = "../src-tauri/src/jsmath.rs"]
#[allow(dead_code, unused_imports)]
mod jsmath;
#[path = "../src-tauri/src/shapes.rs"]
#[allow(dead_code, unused_imports)]
mod shapes;

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use wasm_bindgen::prelude::*;
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext as GL, WebGlBuffer, WebGlProgram, WebGlUniformLocation, WebGlVertexArrayObject};

/// Welt-Pixel je mm (wie MM_TO_PIXEL in render.ts)
const MM_TO_PIXEL: f64 = 2.0;

const VS: &str = r#"#version 300 es
in vec2 a_p0; in vec2 a_p1; in float a_w; in vec4 a_col;
uniform vec2 u_canvas; uniform float u_scale; uniform vec2 u_off; uniform float u_bedh;
out vec4 v_col;
vec2 scr(vec2 p) { return vec2(p.x * u_scale + u_off.x, (u_bedh - p.y) * u_scale + u_off.y); }
void main() {
  vec2 s0 = scr(a_p0), s1 = scr(a_p1), d = s1 - s0;
  float l = length(d);
  vec2 t = l > 1e-6 ? d / l : vec2(1.0, 0.0), n = vec2(-t.y, t.x);
  float along = (gl_VertexID < 2) ? 0.0 : 1.0, side = (gl_VertexID == 0 || gl_VertexID == 2) ? -1.0 : 1.0, hw = a_w * 0.5;
  vec2 p = mix(s0, s1, along) + n * side * hw + t * (along * 2.0 - 1.0) * hw;
  gl_Position = vec4(p.x / u_canvas.x * 2.0 - 1.0, 1.0 - p.y / u_canvas.y * 2.0, 0.0, 1.0);
  v_col = a_col;
}"#;
const FS: &str = r#"#version 300 es
precision mediump float;
in vec4 v_col; out vec4 o;
void main() { o = vec4(v_col.rgb * v_col.a, v_col.a); }"#;

type Rgba = [u8; 4];

/// CSS-Farbe lesen: #rgb, #rrggbb, #rrggbbaa, rgb(…), rgba(…)
fn css(c: &str) -> Rgba {
    let c = c.trim();
    let hex = |s: &str| u8::from_str_radix(s, 16).unwrap_or(0);
    if let Some(h) = c.strip_prefix('#') {
        return match h.len() {
            3 => { let d: Vec<u8> = h.chars().map(|ch| hex(&ch.to_string()) * 17).collect(); [d[0], d[1], d[2], 255] }
            6 => [hex(&h[0..2]), hex(&h[2..4]), hex(&h[4..6]), 255],
            8 => [hex(&h[0..2]), hex(&h[2..4]), hex(&h[4..6]), hex(&h[6..8])],
            _ => [0, 0, 0, 255],
        };
    }
    if let (Some(a), Some(b)) = (c.find('('), c.rfind(')')) {
        let v: Vec<f64> = c[a + 1..b].split(',').filter_map(|s| s.trim().parse().ok()).collect();
        if v.len() >= 3 {
            let al = v.get(3).copied().unwrap_or(1.0);
            return [v[0] as u8, v[1] as u8, v[2] as u8, (al.clamp(0.0, 1.0) * 255.0).round() as u8];
        }
    }
    [0, 0, 0, 255]
}

/// Farbe je Fräs-Modus (modeColor in render.ts)
fn mode_color(mode: &str, light: bool) -> Rgba {
    if light {
        match mode {
            "inside" => return css("#d08a00"),
            "on-line" => return css("#00a383"),
            "drill" => return css("#3c9a00"),
            _ => {}
        }
    }
    css(match mode {
        "inside" => "#ffc107",
        "outside" => "#1e90ff",
        "on-line" => "#00ffcc",
        "pocket" => "#ff4d4d",
        "vcarve" => "#e05cff",
        "vplug" => "#ff9f1c",
        "drill" => "#7CFC00",
        "face" => "#c8a165",
        _ => "#6d4aff",
    })
}

/// Feinheit der Stufen (Welt-Pixel): Punkte, die näher beieinander liegen, fallen weg. Gezeichnet wird die gröbste Stufe,
/// deren Abstand auf dem Bildschirm unter einem halben Pixel bleibt – sieht gleich aus (wie tracePath in render.ts)
const TOL: [f64; 4] = [0.0, 0.5, 2.0, 8.0];

/// Eine Form, schon in Linienstücke zerlegt (Welt-Pixel), je Feinheits-Stufe
struct Geo {
    mode: String,
    bbox: [f64; 4],
    segs: [Vec<[f32; 4]>; 4],
}

fn geo_of(s: &Value) -> Geo {
    let mut segs: [Vec<[f32; 4]>; 4] = Default::default();
    let mut bbox = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in shapes::shape_to_paths(s) {
        let n = p.pts.len();
        if n < 2 {
            continue;
        }
        for q in &p.pts {
            if q.x.is_finite() && q.y.is_finite() {
                bbox = [bbox[0].min(q.x), bbox[1].min(q.y), bbox[2].max(q.x), bbox[3].max(q.y)];
            }
        }
        for (lvl, tol) in TOL.iter().enumerate() {
            // Punkte überspringen, die in beiden Richtungen näher als tol liegen; der letzte bleibt immer
            let mut keep: Vec<&shapes::Pt> = vec![&p.pts[0]];
            for (i, q) in p.pts.iter().enumerate().skip(1) {
                let l = keep[keep.len() - 1];
                if i + 1 < n && (q.x - l.x).abs() < *tol && (q.y - l.y).abs() < *tol {
                    continue;
                }
                keep.push(q);
            }
            if p.closed {
                keep.push(&p.pts[0]);
            }
            for w in keep.windows(2) {
                segs[lvl].push([w[0].x as f32, w[0].y as f32, w[1].x as f32, w[1].y as f32]);
            }
        }
    }
    Geo { mode: s.get("millingMode").and_then(|x| x.as_str()).unwrap_or("").to_string(), bbox, segs }
}

/// Linienstücke für die Grafikkarte: Lage (x0, y0, x1, y1, Breite) und Farbe
#[derive(Default)]
struct Batch {
    geo: Vec<f32>,
    col: Vec<u8>,
}
impl Batch {
    fn line(&mut self, s: [f32; 4], w: f32, c: Rgba) {
        self.geo.extend_from_slice(&[s[0], s[1], s[2], s[3], w]);
        self.col.extend_from_slice(&c);
    }
    fn len(&self) -> i32 {
        (self.col.len() / 4) as i32
    }
}

struct Layer {
    vao: WebGlVertexArrayObject,
    geo: WebGlBuffer,
    col: WebGlBuffer,
    n: i32,
    /// je Form (in Zeichen-Reihenfolge): erstes Stück und Anzahl
    ranges: Vec<(i32, i32)>,
}

#[wasm_bindgen]
pub struct View2d {
    gl: GL,
    prog: WebGlProgram,
    u: [WebGlUniformLocation; 4],
    levels: Vec<Layer>,
    grid: Layer,
    /// Formen nach Kennung; order = Zeichen-Reihenfolge
    geos: HashMap<String, Geo>,
    order: Vec<String>,
    bbox_all: [f64; 4],
    selected: HashSet<String>,
    light: bool,
    bg: Rgba,
    bed: Rgba,
    grid_minor: Rgba,
    grid_major: Rgba,
    /// Lage der Eingänge a_p0, a_p1, a_w, a_col im Programm
    locs: [u32; 4],
    /// gezeichnete Linienstücke und Zeichen-Aufrufe im letzten Bild (zum Messen)
    last: (i32, i32),
}

fn shader(gl: &GL, kind: u32, src: &str) -> Result<web_sys::WebGlShader, JsValue> {
    let s = gl.create_shader(kind).ok_or("shader")?;
    gl.shader_source(&s, src);
    gl.compile_shader(&s);
    if !gl.get_shader_parameter(&s, GL::COMPILE_STATUS).as_bool().unwrap_or(false) {
        return Err(gl.get_shader_info_log(&s).unwrap_or_default().into());
    }
    Ok(s)
}

fn layer(gl: &GL, prog: &WebGlProgram) -> Result<Layer, JsValue> {
    let vao = gl.create_vertex_array().ok_or("vao")?;
    let geo = gl.create_buffer().ok_or("buffer")?;
    let col = gl.create_buffer().ok_or("buffer")?;
    gl.bind_vertex_array(Some(&vao));
    gl.bind_buffer(GL::ARRAY_BUFFER, Some(&geo));
    for (name, size, off) in [("a_p0", 2, 0), ("a_p1", 2, 8), ("a_w", 1, 16)] {
        let loc = gl.get_attrib_location(prog, name) as u32;
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_with_i32(loc, size, GL::FLOAT, false, 20, off);
        gl.vertex_attrib_divisor(loc, 1);
    }
    gl.bind_buffer(GL::ARRAY_BUFFER, Some(&col));
    let loc = gl.get_attrib_location(prog, "a_col") as u32;
    gl.enable_vertex_attrib_array(loc);
    gl.vertex_attrib_pointer_with_i32(loc, 4, GL::UNSIGNED_BYTE, true, 4, 0);
    gl.vertex_attrib_divisor(loc, 1);
    gl.bind_vertex_array(None);
    Ok(Layer { vao, geo, col, n: 0, ranges: vec![] })
}

fn upload(gl: &GL, l: &mut Layer, b: &Batch, usage: u32) {
    gl.bind_buffer(GL::ARRAY_BUFFER, Some(&l.geo));
    // SAFETY: die Ansicht lebt nur bis zum nächsten Speicher-Wachstum; buffer_data kopiert sofort
    unsafe { gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &js_sys::Float32Array::view(&b.geo), usage) };
    gl.bind_buffer(GL::ARRAY_BUFFER, Some(&l.col));
    unsafe { gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &js_sys::Uint8Array::view(&b.col), usage) };
    l.n = b.len();
}

#[wasm_bindgen]
impl View2d {
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: HtmlCanvasElement) -> Result<View2d, JsValue> {
        let gl: GL = canvas.get_context("webgl2")?.ok_or("no WebGL2")?.dyn_into()?;
        let prog = gl.create_program().ok_or("program")?;
        gl.attach_shader(&prog, &shader(&gl, GL::VERTEX_SHADER, VS)?);
        gl.attach_shader(&prog, &shader(&gl, GL::FRAGMENT_SHADER, FS)?);
        gl.link_program(&prog);
        if !gl.get_program_parameter(&prog, GL::LINK_STATUS).as_bool().unwrap_or(false) {
            return Err(gl.get_program_info_log(&prog).unwrap_or_default().into());
        }
        let uni = |n: &str| gl.get_uniform_location(&prog, n).ok_or_else(|| JsValue::from_str(n));
        let u = [uni("u_canvas")?, uni("u_scale")?, uni("u_off")?, uni("u_bedh")?];
        let levels = (0..TOL.len()).map(|_| layer(&gl, &prog)).collect::<Result<Vec<_>, _>>()?;
        let grid = layer(&gl, &prog)?;
        let locs = ["a_p0", "a_p1", "a_w", "a_col"].map(|n| gl.get_attrib_location(&prog, n) as u32);
        Ok(View2d {
            gl, prog, u, levels, grid, locs, geos: HashMap::new(), order: vec![], bbox_all: [0.0; 4], selected: HashSet::new(), light: false,
            bg: css("#1b1d22"), bed: css("#23262d"), grid_minor: css("#2a2e36"), grid_major: css("#363b45"), last: (0, 0),
        })
    }

    /// Farben des Themas (canvasColors in theme.ts): {"bg","bed","gridMinor","gridMajor"} und hell/dunkel
    pub fn set_theme(&mut self, json: &str, light: bool) {
        let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
        let c = |k: &str, d: Rgba| v.get(k).and_then(|x| x.as_str()).map(css).unwrap_or(d);
        self.bg = c("bg", self.bg);
        self.bed = c("bed", self.bed);
        self.grid_minor = c("gridMinor", self.grid_minor);
        self.grid_major = c("gridMajor", self.grid_major);
        if self.light != light {
            self.light = light;
            self.rebuild();
        }
    }

    /// Formen abgleichen: `changed` = Formen (JSON wie state.shapes), die neu oder geändert sind; `order` = alle
    /// Kennungen, die gezeichnet werden, in ihrer Reihenfolge (fehlende fallen weg). Antwort: Linienstücke (feinste Stufe)
    pub fn sync(&mut self, changed: &str, order: &str) -> Result<u32, JsValue> {
        let list: Vec<Value> = serde_json::from_str(changed).map_err(|e| JsValue::from_str(&e.to_string()))?;
        self.order = serde_json::from_str(order).map_err(|e| JsValue::from_str(&e.to_string()))?;
        for s in &list {
            let id = s.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            self.geos.insert(id, geo_of(s));
        }
        let keep: HashSet<&String> = self.order.iter().collect();
        self.geos.retain(|k, _| keep.contains(k));
        self.rebuild();
        Ok(self.levels[0].n as u32)
    }

    /// Ausgewählte Formen (JSON-Liste der Kennungen)
    pub fn set_selected(&mut self, json: &str) {
        self.selected = serde_json::from_str::<Vec<String>>(json).unwrap_or_default().into_iter().collect();
        self.rebuild();
    }

    /// Linienstücke und Zeichen-Aufrufe im letzten Bild
    pub fn last_stats(&self) -> Vec<i32> {
        vec![self.last.0, self.last.1]
    }

    fn rebuild(&mut self) {
        let sel_col = css(if self.light { "#12924f" } else { "#34d17b" });
        let mut bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for lvl in 0..TOL.len() {
            let mut b = Batch::default();
            let mut ranges = Vec::with_capacity(self.order.len());
            for id in &self.order {
                let start = b.len();
                if let Some(g) = self.geos.get(id) {
                    let (c, w) = if self.selected.contains(id) { (sel_col, 2.2) } else { (mode_color(&g.mode, self.light), 1.5) };
                    for s in &g.segs[lvl] {
                        b.line(*s, w, c);
                    }
                    if lvl == 0 && g.bbox[0].is_finite() {
                        bb = [bb[0].min(g.bbox[0]), bb[1].min(g.bbox[1]), bb[2].max(g.bbox[2]), bb[3].max(g.bbox[3])];
                    }
                }
                ranges.push((start, b.len() - start));
            }
            upload(&self.gl, &mut self.levels[lvl], &b, GL::STATIC_DRAW);
            self.levels[lvl].ranges = ranges;
        }
        self.bbox_all = bb;
    }

    /// Ein Bild zeichnen. Verschiebung und Maßstab wie in render.ts; bed_w/bed_h in mm.
    /// finish: auf die Grafikkarte warten (nur zum Messen)
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, width: u32, height: u32, off_x: f64, off_y: f64, scale: f64, bed_w: f64, bed_h: f64, finish: bool) {
        let gl = &self.gl;
        let bed_hpx = bed_h * MM_TO_PIXEL;
        let sx = |x: f64| x * scale + off_x;
        let sy = |y: f64| (bed_hpx - y) * scale + off_y;
        gl.viewport(0, 0, width as i32, height as i32);
        gl.disable(GL::SCISSOR_TEST);
        let f = |c: Rgba| (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
        let (r, g, b) = f(self.bg);
        gl.clear_color(r, g, b, 1.0);
        gl.clear(GL::COLOR_BUFFER_BIT);
        // Bett: als Rechteck auf dem Bildschirm (Schere), Bildschirm-y nach unten, WebGL-y nach oben
        let (bx0, by0, bx1, by1) = (sx(0.0), sy(bed_hpx), sx(bed_w * MM_TO_PIXEL), sy(0.0));
        let (x0, x1) = (bx0.max(0.0).min(width as f64), bx1.max(0.0).min(width as f64));
        let (y0, y1) = (by0.max(0.0).min(height as f64), by1.max(0.0).min(height as f64));
        gl.enable(GL::SCISSOR_TEST);
        gl.scissor(x0.floor() as i32, (height as f64 - y1).floor() as i32, (x1 - x0).ceil() as i32, (y1 - y0).ceil() as i32);
        let (r, g, b) = f(self.bed);
        gl.clear_color(r, g, b, 1.0);
        gl.clear(GL::COLOR_BUFFER_BIT);

        // Raster: Abstand passt sich dem Zoom an (mm; Zoll kommt später). Breite der Linien in Bildschirm-Pixeln
        let px_per_mm = scale * MM_TO_PIXEL;
        let steps = [0.1, 0.5, 1.0, 5.0, 10.0, 50.0, 100.0, 500.0];
        let minor = steps.iter().copied().find(|s| s * px_per_mm >= 8.0).unwrap_or(500.0);
        let major = steps.iter().copied().find(|&s| s >= minor * 5.0 && s * px_per_mm >= 50.0).unwrap_or(minor * 10.0);
        let vis_x0 = (-off_x / px_per_mm).max(0.0);
        let vis_x1 = ((width as f64 - off_x) / px_per_mm).min(bed_w);
        let vis_y1 = ((bed_hpx + off_y / scale) / MM_TO_PIXEL).min(bed_h);
        let vis_y0 = ((bed_hpx - (height as f64 - off_y) / scale) / MM_TO_PIXEL).max(0.0);
        let mut grid = Batch::default();
        for (step, c) in [(minor, self.grid_minor), (major, self.grid_major)] {
            let mut mm = (vis_x0 / step).ceil() * step;
            while mm <= vis_x1 + 1e-9 {
                let x = (mm * MM_TO_PIXEL) as f32;
                grid.line([x, 0.0, x, bed_hpx as f32], 1.0, c);
                mm += step;
            }
            let mut mm = (vis_y0 / step).ceil() * step;
            while mm <= vis_y1 + 1e-9 {
                let y = (mm * MM_TO_PIXEL) as f32;
                grid.line([0.0, y, (bed_w * MM_TO_PIXEL) as f32, y], 1.0, c);
                mm += step;
            }
        }
        gl.use_program(Some(&self.prog));
        gl.uniform2f(Some(&self.u[0]), width as f32, height as f32);
        gl.uniform1f(Some(&self.u[1]), scale as f32);
        gl.uniform2f(Some(&self.u[2]), off_x as f32, off_y as f32);
        gl.uniform1f(Some(&self.u[3]), bed_hpx as f32);
        gl.enable(GL::BLEND);
        gl.blend_func(GL::ONE, GL::ONE_MINUS_SRC_ALPHA);
        upload(gl, &mut self.grid, &grid, GL::STREAM_DRAW);
        gl.bind_vertex_array(Some(&self.grid.vao));
        gl.draw_arrays_instanced(GL::TRIANGLE_STRIP, 0, 4, self.grid.n);
        gl.disable(GL::SCISSOR_TEST);

        // Bett-Rand
        let mut edge = Batch::default();
        let (w, h) = ((bed_w * MM_TO_PIXEL) as f32, bed_hpx as f32);
        let red = css("#ff4d4d");
        for s in [[0.0, 0.0, w, 0.0], [w, 0.0, w, h], [w, h, 0.0, h], [0.0, h, 0.0, 0.0]] {
            edge.line(s, 1.5, red);
        }
        upload(gl, &mut self.grid, &edge, GL::STREAM_DRAW);
        gl.draw_arrays_instanced(GL::TRIANGLE_STRIP, 0, 4, self.grid.n);

        // Formen: gröbste Stufe, die auf dem Bildschirm noch gleich aussieht; nur Formen im Bild
        let lvl = (0..TOL.len()).rev().find(|&k| TOL[k] * scale <= 0.5).unwrap_or(0);
        let m = 40.0 / scale;
        let view = [-off_x / scale - m, bed_hpx - (height as f64 - off_y) / scale - m, (width as f64 - off_x) / scale + m, bed_hpx + off_y / scale + m];
        let inside = |b: &[f64; 4]| b[2] >= view[0] && b[0] <= view[2] && b[3] >= view[1] && b[1] <= view[3];
        let all = self.bbox_all;
        let lay = &self.levels[lvl];
        gl.bind_vertex_array(Some(&lay.vao));
        let (mut segs, mut calls) = (0, 0);
        if all[0] >= view[0] && all[2] <= view[2] && all[1] >= view[1] && all[3] <= view[3] {
            gl.draw_arrays_instanced(GL::TRIANGLE_STRIP, 0, 4, lay.n);
            segs = lay.n;
            calls = 1;
        } else {
            // zusammenhängende Läufe sichtbarer Formen: je Lauf die Zeiger auf seinen Anfang setzen
            let mut run: Option<(i32, i32)> = None;
            let mut flush = |r: (i32, i32)| {
                if r.1 <= 0 {
                    return;
                }
                gl.bind_buffer(GL::ARRAY_BUFFER, Some(&lay.geo));
                for (k, (size, off)) in [(2, 0), (2, 8), (1, 16)].into_iter().enumerate() {
                    gl.vertex_attrib_pointer_with_i32(self.locs[k], size, GL::FLOAT, false, 20, off + r.0 * 20);
                }
                gl.bind_buffer(GL::ARRAY_BUFFER, Some(&lay.col));
                gl.vertex_attrib_pointer_with_i32(self.locs[3], 4, GL::UNSIGNED_BYTE, true, 4, r.0 * 4);
                gl.draw_arrays_instanced(GL::TRIANGLE_STRIP, 0, 4, r.1);
                segs += r.1;
                calls += 1;
            };
            for (k, id) in self.order.iter().enumerate() {
                let (start, n) = lay.ranges[k];
                let vis = n > 0 && self.geos.get(id).map(|g| inside(&g.bbox)).unwrap_or(false);
                match (vis, run) {
                    (true, Some((s, c))) if s + c == start => run = Some((s, c + n)),
                    (true, prev) => {
                        if let Some(p) = prev {
                            flush(p);
                        }
                        run = Some((start, n));
                    }
                    (false, Some(p)) => {
                        flush(p);
                        run = None;
                    }
                    (false, None) => {}
                }
            }
            if let Some(p) = run {
                flush(p);
            }
            // Zeiger wieder auf den Anfang (für das nächste Bild ohne Ausschnitt)
            gl.bind_buffer(GL::ARRAY_BUFFER, Some(&lay.geo));
            for (k, (size, off)) in [(2, 0), (2, 8), (1, 16)].into_iter().enumerate() {
                gl.vertex_attrib_pointer_with_i32(self.locs[k], size, GL::FLOAT, false, 20, off);
            }
            gl.bind_buffer(GL::ARRAY_BUFFER, Some(&lay.col));
            gl.vertex_attrib_pointer_with_i32(self.locs[3], 4, GL::UNSIGNED_BYTE, true, 4, 0);
        }
        self.last = (segs, calls);
        gl.bind_vertex_array(None);
        if finish {
            gl.finish();
        }
    }
}
