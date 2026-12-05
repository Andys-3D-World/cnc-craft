//! FRÄSBAHNEN DER SIMULATION, gezeichnet von Rust (Schalter „Rust“; wie sim/simGl.ts).
//! Alle Bewegungen werden einmal hochgeladen (je Bewegung Anfang, Ende, Art, Tiefe); ein Bild kostet danach nur ein
//! paar Werte (Kamera, aktuelle Bewegung). Jede Bewegung ist ein schmales Rechteck (zwei Dreiecke). Schnitte nach
//! Tiefe gefärbt, Eilgänge und Leerfahrten gestrichelt; gefahrene Bahnen kräftig, kommende blass. Nur Anzeige: das
//! Bild landet auf einer eigenen Fläche, die simView.ts in sein Bild legt.

use super::*;

const VS: &str = r#"#version 300 es
precision highp float;
in vec3 a_p0; in vec3 a_p1; in float a_type; in float a_depth;
uniform vec2 u_size;
uniform vec2 u_origin;
uniform vec3 u_center;
uniform vec4 u_rot;
uniform float u_scale;
uniform float u_width;
uniform float u_cap;
uniform float u_kind;
uniform vec2 u_zRange;
uniform vec3 u_colors[8];
uniform vec3 u_kindColor;
out vec4 v_color; out float v_along; out float v_dashed;
uniform float u_alpha;
vec2 proj(vec3 p) {
  vec3 d = p - u_center;
  float x = d.x * u_rot.x - d.y * u_rot.y;
  float y = (d.x * u_rot.y + d.y * u_rot.x) * u_rot.z + d.z * u_rot.w;
  return vec2(u_origin.x + x * u_scale, u_origin.y - y * u_scale);
}
void main() {
  if (abs(a_type - u_kind) > 0.5) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); return; }
  vec2 a = proj(a_p0), b = proj(a_p1);
  vec2 dir = b - a; float len = length(dir);
  vec2 t = len > 1e-4 ? dir / len : vec2(1.0, 0.0);
  vec2 n = vec2(-t.y, t.x);
  int k = gl_VertexID;
  float along = (k == 0 || k == 1 || k == 3) ? 0.0 : 1.0;
  float side = (k == 0 || k == 2 || k == 4) ? -1.0 : 1.0;
  float hw = u_width * 0.5;
  vec2 p = mix(a, b, along) + n * side * hw + t * (along * 2.0 - 1.0) * hw * u_cap;
  gl_Position = vec4(p.x / u_size.x * 2.0 - 1.0, 1.0 - p.y / u_size.y * 2.0, 0.0, 1.0);
  v_along = along * len;
  v_dashed = a_type > 0.5 && a_type < 1.5 ? 0.0 : 1.0;
  vec3 c = u_kindColor;
  if (v_dashed < 0.5) {
    float z = a_depth;
    float span = u_zRange.y - u_zRange.x;
    int i = span < 1e-6 ? 2 : clamp(int(floor((u_zRange.y - z) / span * 8.0)), 0, 7);
    c = u_colors[i];
  }
  v_color = vec4(c, u_alpha);
}"#;

const FS: &str = r#"#version 300 es
precision highp float;
in vec4 v_color; in float v_along; in float v_dashed;
out vec4 o;
void main() {
  if (v_dashed > 0.5 && mod(v_along, 8.0) >= 4.0) discard;
  o = vec4(v_color.rgb * v_color.a, v_color.a);
}"#;

/// Arten wie in gcodeParser.ts (MOVE_RAPID, MOVE_CUT, MOVE_TRAVEL)
const RAPID: f32 = 0.0;
const CUT: f32 = 1.0;
const TRAVEL: f32 = 2.0;

const UNIFORMS: [&str; 12] = [
    "u_size",
    "u_origin",
    "u_center",
    "u_rot",
    "u_scale",
    "u_width",
    "u_kind",
    "u_zRange",
    "u_colors",
    "u_kindColor",
    "u_alpha",
    "u_cap",
];

#[wasm_bindgen]
pub struct SimPaths {
    gl: GL,
    canvas: HtmlCanvasElement,
    prog: WebGlProgram,
    buf: WebGlBuffer,
    vao: WebGlVertexArrayObject,
    n: i32,
    loc: Vec<Option<WebGlUniformLocation>>,
    attr: [u32; 4],
}

#[wasm_bindgen]
impl SimPaths {
    /// eigene Fläche (nicht im Fenster eingehängt); null/Fehler = WebGL2 geht nicht
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: HtmlCanvasElement) -> Result<SimPaths, JsValue> {
        let opts = js_sys::Object::new();
        for (k, v) in [
            ("antialias", true),
            ("premultipliedAlpha", true),
            ("alpha", true),
            ("preserveDrawingBuffer", true),
        ] {
            js_sys::Reflect::set(&opts, &k.into(), &v.into())?;
        }
        let gl: GL = canvas
            .get_context_with_context_options("webgl2", &opts)?
            .ok_or("no WebGL2")?
            .dyn_into()?;
        let prog = program(&gl, VS, FS)?;
        let loc = UNIFORMS
            .iter()
            .map(|n| gl.get_uniform_location(&prog, n))
            .collect();
        let at = |n: &str| -> Result<u32, JsValue> {
            let a = gl.get_attrib_location(&prog, n);
            if a < 0 {
                Err(JsValue::from_str(n))
            } else {
                Ok(a as u32)
            }
        };
        let attr = [at("a_p0")?, at("a_p1")?, at("a_type")?, at("a_depth")?];
        let buf = gl.create_buffer().ok_or("buffer")?;
        let vao = gl.create_vertex_array().ok_or("vao")?;
        Ok(SimPaths {
            gl,
            canvas,
            prog,
            buf,
            vao,
            n: 0,
            loc,
            attr,
        })
    }

    /// Bewegungen hochladen (nur wenn sich das Programm geändert hat). depth leer = tiefster Punkt der Bewegung
    #[allow(clippy::too_many_arguments)]
    pub fn upload(
        &mut self,
        x0: &[f32],
        y0: &[f32],
        z0: &[f32],
        x1: &[f32],
        y1: &[f32],
        z1: &[f32],
        ty: &[u8],
        depth: &[f32],
    ) {
        let n = x0
            .len()
            .min(y0.len())
            .min(z0.len())
            .min(x1.len())
            .min(y1.len())
            .min(z1.len())
            .min(ty.len());
        let mut data = vec![0f32; n * 8];
        for i in 0..n {
            let o = i * 8;
            data[o] = x0[i];
            data[o + 1] = y0[i];
            data[o + 2] = z0[i];
            data[o + 3] = x1[i];
            data[o + 4] = y1[i];
            data[o + 5] = z1[i];
            data[o + 6] = ty[i] as f32;
            data[o + 7] = if depth.len() > i {
                depth[i]
            } else {
                z0[i].min(z1[i])
            };
        }
        let gl = &self.gl;
        gl.bind_vertex_array(Some(&self.vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&self.buf));
        // SAFETY: die Ansicht lebt nur für den Aufruf, dazwischen wird kein Speicher angelegt
        unsafe {
            let view = js_sys::Float32Array::view(&data);
            gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &view, GL::STATIC_DRAW);
        }
        self.n = n as i32;
    }

    /// Zeiger auf die Bewegungen ab „from“ (WebGL2 kann nicht ab einer bestimmten Instanz zeichnen)
    fn point_at(&self, from: i32) {
        let gl = &self.gl;
        let stride = 32;
        let off = from * stride;
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&self.buf));
        for (k, (size, at)) in [(3, 0), (3, 12), (1, 24), (1, 28)].iter().enumerate() {
            let a = self.attr[k];
            gl.enable_vertex_attrib_array(a);
            gl.vertex_attrib_pointer_with_i32(a, *size, GL::FLOAT, false, stride, off + at);
            gl.vertex_attrib_divisor(a, 1);
        }
    }

    fn u(&self, i: usize) -> Option<&WebGlUniformLocation> {
        self.loc[i].as_ref()
    }

    /// Bahnen zeichnen. colors: 8 Tiefenfarben (24 Zahlen 0..1), rapid/travel: je 3 Zahlen.
    /// cur = bis hierher gefahren (-1 = noch nicht gestartet); false = Fehler (simView zeichnet dann selbst)
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        w: u32,
        h: u32,
        origin_x: f64,
        origin_y: f64,
        cx: f64,
        cy: f64,
        cz: f64,
        yaw: f64,
        pitch: f64,
        scale: f64,
        z_lo: f64,
        z_hi: f64,
        cur: i32,
        started: bool,
        show_rapids: bool,
        colors: &[f32],
        rapid: &[f32],
        travel: &[f32],
    ) -> bool {
        if self.gl.is_context_lost() || colors.len() < 24 || rapid.len() < 3 || travel.len() < 3 {
            return false;
        }
        if self.canvas.width() != w || self.canvas.height() != h {
            self.canvas.set_width(w);
            self.canvas.set_height(h);
        }
        let gl = &self.gl;
        gl.viewport(0, 0, w as i32, h as i32);
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(GL::COLOR_BUFFER_BIT);
        gl.enable(GL::BLEND);
        gl.blend_func(GL::ONE, GL::ONE_MINUS_SRC_ALPHA);
        gl.use_program(Some(&self.prog));
        gl.bind_vertex_array(Some(&self.vao));
        gl.uniform2f(self.u(0), w as f32, h as f32);
        gl.uniform2f(self.u(1), origin_x as f32, origin_y as f32);
        gl.uniform3f(self.u(2), cx as f32, cy as f32, cz as f32);
        gl.uniform4f(
            self.u(3),
            yaw.cos() as f32,
            yaw.sin() as f32,
            pitch.cos() as f32,
            pitch.sin() as f32,
        );
        gl.uniform1f(self.u(4), scale as f32);
        gl.uniform2f(self.u(7), z_lo as f32, z_hi as f32);
        gl.uniform3fv_with_f32_array(self.u(8), &colors[..24]);

        // wie simGl.ts: erst die kommenden (blass), dann die gefahrenen (kräftig); je Teil erst Eilgänge, dann Schnitte
        let n = self.n;
        for done in [false, true] {
            let from = if done { 0 } else { cur.max(0) };
            let to = if done { n.min(cur) } else { n };
            if to <= from {
                continue;
            }
            let alpha: f32 = if done {
                1.0
            } else if started {
                0.28
            } else {
                0.9
            };
            gl.uniform1f(self.u(11), if alpha >= 0.99 { 1.0 } else { 0.0 });
            self.point_at(from);
            if show_rapids {
                for (kind, col) in [(RAPID, rapid), (TRAVEL, travel)] {
                    gl.uniform1f(self.u(6), kind);
                    gl.uniform3fv_with_f32_array(self.u(9), &col[..3]);
                    gl.uniform1f(self.u(10), alpha * 0.7);
                    gl.uniform1f(self.u(5), 1.0);
                    gl.draw_arrays_instanced(GL::TRIANGLES, 0, 6, to - from);
                }
            }
            gl.uniform1f(self.u(6), CUT);
            gl.uniform1f(self.u(10), alpha);
            gl.uniform1f(self.u(5), if done { 1.8 } else { 1.4 });
            gl.draw_arrays_instanced(GL::TRIANGLES, 0, 6, to - from);
        }
        true
    }

    /// Grafikkarten-Speicher freigeben (Simulation zu)
    pub fn destroy(&mut self) {
        self.gl.delete_buffer(Some(&self.buf));
        self.gl.delete_vertex_array(Some(&self.vao));
        self.gl.delete_program(Some(&self.prog));
        self.n = 0;
        if let Ok(Some(ext)) = self.gl.get_extension("WEBGL_lose_context") {
            if let Ok(f) = js_sys::Reflect::get(&ext, &"loseContext".into()) {
                if let Ok(f) = f.dyn_into::<js_sys::Function>() {
                    let _ = f.call0(&ext);
                }
            }
        }
    }
}
