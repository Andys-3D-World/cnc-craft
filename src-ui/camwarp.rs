//! KAMERABILD ENTZERREN IN RUST (WebGL, schnell genug für das Live-Bild) – dieselben Shader und Schritte wie
//! src/camera/cameraWarp.ts (dort bleibt die alte Fassung als Ersatz und für Ausrichten/Material).
//! "lens": nur die Linsen-Verzeichnung herausrechnen (Form des Kamerabilds);
//! "bed": Bild genau aufs Bett (Linse + Perspektive), links unten = Nullpunkt.
//! Für jeden Ausgabe-Pixel wird zurückgerechnet, wo er im Kamerabild liegt; Drehen und Spiegeln beim Lesen.
use js_sys::{Array, Function, Reflect};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    HtmlCanvasElement, WebGlProgram, WebGlRenderingContext as Gl, WebGlTexture,
    WebGlUniformLocation,
};

const VS: &str = "
attribute vec2 p;
void main() { gl_Position = vec4(p, 0.0, 1.0); }";

const FS: &str = "
precision highp float;
uniform sampler2D tex;
uniform vec2 outSize;
uniform int mode;          // 0 = Linse, 1 = Bett
uniform mat3 H;            // Bett-mm -> unverzerrt normiert (nur mode 1)
uniform vec2 bed;          // Bett in mm
uniform float k1;
uniform float ar;          // Breite/Höhe des Kamerabilds
uniform float rot;         // 1 = 180° gedreht
uniform float mir;         // 1 = gespiegelt
void main() {
  vec2 f = gl_FragCoord.xy / outSize;            // 0..1, y unten = 0
  vec2 n;
  if (mode == 0) {
    vec2 uv = vec2(f.x, 1.0 - f.y);              // Bildkoordinate (oben = 0)
    n = vec2((uv.x - 0.5) * 2.0 * ar, (uv.y - 0.5) * 2.0);
  } else {
    vec3 c = H * vec3(f.x * bed.x, f.y * bed.y, 1.0);
    if (c.z <= 0.0) { gl_FragColor = vec4(0.0); return; }
    n = c.xy / c.z;
  }
  float r2 = dot(n, n);
  vec2 d = n * (1.0 + k1 * r2);                  // Linsen-Verzeichnung anwenden
  vec2 uv = vec2(d.x / (2.0 * ar) + 0.5, d.y / 2.0 + 0.5);
  if (rot > 0.5) uv = 1.0 - uv;
  if (mir > 0.5) uv.x = 1.0 - uv.x;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x > 1.0 || uv.y > 1.0) { gl_FragColor = vec4(0.0); return; }
  gl_FragColor = texture2D(tex, uv);
}";

/// Was umgerechnet wird (wie WarpOptions in cameraWarp.ts)
pub struct WarpOptions {
    pub bed: bool,
    pub k1: f64,
    pub rot180: bool,
    pub mirror: bool,
    /// Bett-mm → unverzerrt normiert, zeilenweise (nur "bed"; None = Einheitsmatrix)
    pub h: Option<[f64; 9]>,
    pub bed_w: f64,
    pub bed_h: f64,
    pub out_w: u32,
    pub out_h: u32,
}

pub struct Warper {
    pub canvas: HtmlCanvasElement,
    gl: Option<Gl>,
    prog: Option<WebGlProgram>,
    tex: Option<WebGlTexture>,
    loc: HashMap<&'static str, Option<WebGlUniformLocation>>,
}

impl Warper {
    pub fn new() -> Result<Warper, JsValue> {
        let doc = web_sys::window()
            .ok_or("window")?
            .document()
            .ok_or("document")?;
        let canvas: HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
        let opts = js_sys::Object::new();
        Reflect::set(&opts, &"premultipliedAlpha".into(), &false.into())?;
        Reflect::set(&opts, &"preserveDrawingBuffer".into(), &true.into())?;
        let gl = canvas
            .get_context_with_context_options("webgl", &opts)
            .ok()
            .flatten()
            .and_then(|g| g.dyn_into::<Gl>().ok());
        let mut w = Warper {
            canvas,
            gl: None,
            prog: None,
            tex: None,
            loc: HashMap::new(),
        };
        if let Some(gl) = gl {
            w.setup(&gl);
            w.gl = Some(gl);
        }
        Ok(w)
    }

    fn setup(&mut self, gl: &Gl) {
        let sh = |ty: u32, src: &str| {
            let s = gl.create_shader(ty)?;
            gl.shader_source(&s, src);
            gl.compile_shader(&s);
            if !gl
                .get_shader_parameter(&s, Gl::COMPILE_STATUS)
                .as_bool()
                .unwrap_or(false)
            {
                web_sys::console::warn_1(&gl.get_shader_info_log(&s).unwrap_or_default().into());
                return None;
            }
            Some(s)
        };
        let (Some(vs), Some(fs)) = (sh(Gl::VERTEX_SHADER, VS), sh(Gl::FRAGMENT_SHADER, FS)) else {
            return;
        };
        let Some(p) = gl.create_program() else { return };
        gl.attach_shader(&p, &vs);
        gl.attach_shader(&p, &fs);
        gl.link_program(&p);
        if !gl
            .get_program_parameter(&p, Gl::LINK_STATUS)
            .as_bool()
            .unwrap_or(false)
        {
            web_sys::console::warn_1(&gl.get_program_info_log(&p).unwrap_or_default().into());
            return;
        }
        gl.use_program(Some(&p));
        let buf = gl.create_buffer();
        gl.bind_buffer(Gl::ARRAY_BUFFER, buf.as_ref());
        let pts = js_sys::Float32Array::from(&[-1.0f32, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0][..]);
        gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &pts, Gl::STATIC_DRAW);
        let a = gl.get_attrib_location(&p, "p");
        gl.enable_vertex_attrib_array(a as u32);
        gl.vertex_attrib_pointer_with_i32(a as u32, 2, Gl::FLOAT, false, 0, 0);
        self.tex = gl.create_texture();
        gl.bind_texture(Gl::TEXTURE_2D, self.tex.as_ref());
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_S, Gl::CLAMP_TO_EDGE as i32);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_T, Gl::CLAMP_TO_EDGE as i32);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MIN_FILTER, Gl::LINEAR as i32);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MAG_FILTER, Gl::LINEAR as i32);
        for n in [
            "tex", "outSize", "mode", "H", "bed", "k1", "ar", "rot", "mir",
        ] {
            self.loc.insert(n, gl.get_uniform_location(&p, n));
        }
        self.prog = Some(p);
    }

    /// Bildquelle (Video, Bild, ImageBitmap, Zeichenfläche) umrechnen. src_w/src_h = echte Größe der Quelle.
    pub fn render(&self, src: &JsValue, src_w: f64, src_h: f64, o: &WarpOptions) -> bool {
        let (Some(gl), Some(_)) = (&self.gl, &self.prog) else {
            return false;
        };
        if !(src_w > 0.0) || !(src_h > 0.0) {
            return false;
        }
        let h = o.h.unwrap_or([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        let bed_w = if o.bed_w != 0.0 && !o.bed_w.is_nan() {
            o.bed_w
        } else {
            1.0
        };
        let bed_h = if o.bed_h != 0.0 && !o.bed_h.is_nan() {
            o.bed_h
        } else {
            1.0
        };
        // WebGL nimmt keine NaN/Unendlich als einzelne Zahl (das Fenster hätte hier einen Fehler geworfen)
        if ![o.k1, src_w / src_h, bed_w, bed_h]
            .iter()
            .all(|v| v.is_finite())
        {
            return false;
        }
        if self.canvas.width() != o.out_w {
            self.canvas.set_width(o.out_w);
        }
        if self.canvas.height() != o.out_h {
            self.canvas.set_height(o.out_h);
        }
        gl.viewport(0, 0, o.out_w as i32, o.out_h as i32);
        gl.bind_texture(Gl::TEXTURE_2D, self.tex.as_ref());
        gl.pixel_storei(Gl::UNPACK_FLIP_Y_WEBGL, 0);
        // texImage2D(target, level, internalformat, format, type, quelle) – jede Art Quelle, Fehler (fremdes Bild) abfangen
        let up = Reflect::get(gl, &"texImage2D".into())
            .and_then(|f| f.dyn_into::<Function>().map_err(JsValue::from))
            .and_then(|f| {
                let args: Array = [
                    JsValue::from(Gl::TEXTURE_2D),
                    0.into(),
                    JsValue::from(Gl::RGBA),
                    JsValue::from(Gl::RGBA),
                    JsValue::from(Gl::UNSIGNED_BYTE),
                    src.clone(),
                ]
                .iter()
                .collect();
                f.apply(gl, &args)
            });
        if let Err(e) = up {
            web_sys::console::warn_2(&"Kamerabild nicht lesbar".into(), &e);
            return false;
        }
        let l = |n: &str| self.loc.get(n).and_then(|x| x.as_ref());
        gl.uniform1i(l("tex"), 0);
        gl.uniform2f(l("outSize"), o.out_w as f32, o.out_h as f32);
        gl.uniform1i(l("mode"), if o.bed { 1 } else { 0 });
        // WebGL erwartet die Matrix spaltenweise
        let m = [h[0], h[3], h[6], h[1], h[4], h[7], h[2], h[5], h[8]].map(|v| v as f32);
        gl.uniform_matrix3fv_with_f32_array(l("H"), false, &m);
        gl.uniform2f(l("bed"), bed_w as f32, bed_h as f32);
        gl.uniform1f(l("k1"), o.k1 as f32);
        gl.uniform1f(l("ar"), (src_w / src_h) as f32);
        gl.uniform1f(l("rot"), if o.rot180 { 1.0 } else { 0.0 });
        gl.uniform1f(l("mir"), if o.mirror { 1.0 } else { 0.0 });
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(Gl::COLOR_BUFFER_BIT);
        gl.draw_arrays(Gl::TRIANGLE_STRIP, 0, 4);
        true
    }
}
