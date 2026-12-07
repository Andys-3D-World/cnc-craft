//! ENTWURF IN 3D: kleine WebGL-Ausgabe IN RUST – vorher die Klasse Design3dGl in src/editor/design3dGl.ts.
//!
//! Der Weg ohne Schalter „Rust“ (bzw. wenn d3.rs nicht starten kann): Netze mit Farbe oder Bild, durchsichtige Netze
//! zuletzt, Linien, dazu die Zeichnung als durchsichtiges Bild auf der Oberseite. Gleiche Shader, gleiche Reihenfolge.
//! Nur Anzeige.
use crate::edcmd::jnum;
use crate::fixw::get;
use crate::gglue::*;
use js_sys::{Array, Float32Array, Float64Array, Function, Object, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, WebGlBuffer, WebGlProgram, WebGlRenderingContext as GL, WebGlTexture};

const VS: &str = "
attribute vec3 aPos; attribute vec3 aNrm; attribute vec2 aUv;
uniform mat4 uMvp; uniform vec3 uOff;
varying vec3 vN; varying vec2 vUv;
void main() { vN = aNrm; vUv = aUv; gl_Position = uMvp * vec4(aPos + uOff, 1.0); }";
const FS: &str = "
precision mediump float;
varying vec3 vN; varying vec2 vUv;
uniform sampler2D uTex; uniform bool uUseTex; uniform bool uFlat; uniform vec4 uColor;
void main() {
  vec4 base = uUseTex ? texture2D(uTex, vUv) : uColor;
  if (uFlat) { gl_FragColor = base; return; }
  vec3 n = normalize(vN);
  float d = abs(dot(n, normalize(vec3(-0.35, -0.45, 0.82))));
  gl_FragColor = vec4(base.rgb * (0.45 + 0.6 * d), base.a);
}";

/// was das Malen von einem Netz noch braucht (Werte beim Einsetzen, wie `{ ...m }` vorher)
struct Gpu {
    buf: WebGlBuffer,
    ibuf: Option<WebGlBuffer>,
    n: i32,
    tex: Option<WebGlTexture>,
    offset: JsValue,
    color: JsValue,
    alpha: JsValue,
    lines: bool,
    flat: bool,
}
impl Gpu {
    fn alpha(&self) -> f64 {
        if self.alpha.is_null() || self.alpha.is_undefined() {
            1.0
        } else {
            jnum(&self.alpha)
        }
    }
}

#[wasm_bindgen]
pub struct D3Gl1 {
    gl: Option<GL>,
    prog: Option<WebGlProgram>,
    ok: bool,
    /// Ebenen in der Reihenfolge, in der sie zuerst kamen (wie Map)
    layers: Vec<(String, Vec<Gpu>)>,
    sheet_tex: Option<WebGlTexture>,
    sheet_buf: Option<WebGlBuffer>,
    sheet_on: bool,
}

fn nums(v: &JsValue) -> Vec<f64> {
    if v.is_null() || v.is_undefined() {
        return vec![];
    }
    Float64Array::new(v).to_vec()
}
fn at(v: &[f64], i: usize, def: Option<f64>) -> f64 {
    match v.get(i) {
        Some(x) => *x,
        None => def.unwrap_or(f64::NAN),
    }
}

#[wasm_bindgen]
impl D3Gl1 {
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: HtmlCanvasElement) -> D3Gl1 {
        let mut me = D3Gl1 { gl: None, prog: None, ok: false, layers: Vec::new(), sheet_tex: None, sheet_buf: None, sheet_on: false };
        let opts = Object::new();
        let _ = Reflect::set(&opts, &"antialias".into(), &true.into());
        let Ok(Some(ctx)) = canvas.get_context_with_context_options("webgl", &opts) else {
            return me;
        };
        let Ok(gl) = ctx.dyn_into::<GL>() else {
            return me;
        };
        let _ = gl.get_extension("OES_element_index_uint");
        let sh = |ty: u32, src: &str| {
            let s = gl.create_shader(ty)?;
            gl.shader_source(&s, src);
            gl.compile_shader(&s);
            Some(s)
        };
        if let Some(p) = gl.create_program() {
            if let Some(v) = sh(GL::VERTEX_SHADER, VS) {
                gl.attach_shader(&p, &v);
            }
            if let Some(f) = sh(GL::FRAGMENT_SHADER, FS) {
                gl.attach_shader(&p, &f);
            }
            gl.link_program(&p);
            me.ok = gl.get_program_parameter(&p, GL::LINK_STATUS).is_truthy();
            me.prog = Some(p);
        }
        me.gl = Some(gl);
        me
    }

    #[wasm_bindgen(getter)]
    pub fn ok(&self) -> bool {
        self.ok
    }

    fn tex(&self, src: &HtmlCanvasElement, old: Option<WebGlTexture>) -> Option<WebGlTexture> {
        let gl = self.gl.as_ref()?;
        let x = old.or_else(|| gl.create_texture())?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&x));
        gl.pixel_storei(GL::UNPACK_PREMULTIPLY_ALPHA_WEBGL, 1);
        let _ = gl.tex_image_2d_with_u32_and_u32_and_canvas(GL::TEXTURE_2D, 0, GL::RGBA as i32, GL::RGBA, GL::UNSIGNED_BYTE, src);
        for (k, v) in [
            (GL::TEXTURE_MIN_FILTER, GL::LINEAR),
            (GL::TEXTURE_MAG_FILTER, GL::LINEAR),
            (GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE),
            (GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameteri(GL::TEXTURE_2D, k, v as i32);
        }
        Some(x)
    }

    fn drop_list(&self, list: &[Gpu]) {
        let Some(gl) = self.gl.as_ref() else {
            return;
        };
        for g in list {
            gl.delete_buffer(Some(&g.buf));
            if let Some(b) = &g.ibuf {
                gl.delete_buffer(Some(b));
            }
            if let Some(t) = &g.tex {
                gl.delete_texture(Some(t));
            }
        }
    }

    /// Eine Ebene der Szene ersetzen (z. B. "block", "walls", "bed")
    pub fn set(&mut self, layer: String, meshes: JsValue) -> Result<(), JsValue> {
        if self.gl.is_none() || !self.ok {
            return Ok(());
        }
        let gl = self.gl.clone().unwrap();
        if let Some(i) = self.layers.iter().position(|l| l.0 == layer) {
            let old = std::mem::take(&mut self.layers[i].1);
            self.drop_list(&old);
        }
        let f32ctor: Function = Reflect::get(&js_sys::global(), &"Float32Array".into())?.dyn_into()?;
        let mut list = Vec::new();
        for m in items(&meshes)?.iter() {
            let given = pget(&m, "data")?;
            let n = if given.is_truthy() { jnum(&pget(&given, "length")?) / 8.0 } else { jnum(&pget(&pget(&m, "pos")?, "length")?) / 3.0 };
            if n == 0.0 || n.is_nan() {
                continue;
            }
            let data: JsValue = if given.is_truthy() {
                given
            } else {
                let d: Float32Array = Reflect::construct(&f32ctor, &Array::of1(&(n * 8.0).into()))?.unchecked_into();
                let (pos, nrm) = (nums(&pget(&m, "pos")?), nums(&pget(&m, "nrm")?));
                let uv = pget(&m, "uv")?;
                let uv = if uv.is_null() || uv.is_undefined() { None } else { Some(nums(&uv)) };
                let mut i = 0usize;
                while (i as f64) < n {
                    let u = |k: usize| uv.as_ref().map(|v| at(v, i * 2 + k, Some(0.0))).unwrap_or(0.0);
                    let row = [
                        at(&pos, i * 3, None),
                        at(&pos, i * 3 + 1, None),
                        at(&pos, i * 3 + 2, None),
                        at(&nrm, i * 3, Some(0.0)),
                        at(&nrm, i * 3 + 1, Some(0.0)),
                        at(&nrm, i * 3 + 2, Some(1.0)),
                        u(0),
                        u(1),
                    ];
                    for (k, v) in row.iter().enumerate() {
                        d.set_index((i * 8 + k) as u32, *v as f32);
                    }
                    i += 1;
                }
                d.into()
            };
            let Some(buf) = gl.create_buffer() else {
                continue;
            };
            gl.bind_buffer(GL::ARRAY_BUFFER, Some(&buf));
            gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, data.unchecked_ref(), GL::STATIC_DRAW);
            let index = pget(&m, "index")?;
            let mut ibuf = None;
            if index.is_truthy() {
                if let Some(ib) = gl.create_buffer() {
                    gl.bind_buffer(GL::ELEMENT_ARRAY_BUFFER, Some(&ib));
                    gl.buffer_data_with_array_buffer_view(GL::ELEMENT_ARRAY_BUFFER, index.unchecked_ref(), GL::STATIC_DRAW);
                    ibuf = Some(ib);
                }
            }
            let count = if index.is_truthy() { jnum(&pget(&index, "length")?) } else { n };
            let tex = pget(&m, "tex")?;
            let tex = if tex.is_truthy() { self.tex(tex.unchecked_ref(), None) } else { None };
            list.push(Gpu {
                buf,
                ibuf,
                n: count as i32,
                tex,
                offset: pget(&m, "offset")?,
                color: pget(&m, "color")?,
                alpha: pget(&m, "alpha")?,
                lines: pget(&m, "lines")?.is_truthy(),
                flat: pget(&m, "flat")?.is_truthy(),
            });
        }
        match self.layers.iter().position(|l| l.0 == layer) {
            Some(i) => self.layers[i].1 = list,
            None => self.layers.push((layer, list)),
        }
        Ok(())
    }

    /// Die Zeichnung als durchsichtiges Bild auf der Oberseite (z); b = Bereich in mm
    pub fn sheet(&mut self, src: HtmlCanvasElement, b: JsValue, z: f64) {
        let Some(gl) = self.gl.clone() else {
            return;
        };
        if !self.ok {
            return;
        }
        let old = self.sheet_tex.take();
        self.sheet_tex = self.tex(&src, old);
        if self.sheet_buf.is_none() {
            self.sheet_buf = gl.create_buffer();
        }
        let k = |s: &str| jnum(&get(&b, s));
        let (x0, y0, x1, y1) = (k("x0"), k("y0"), k("x1"), k("y1"));
        let v = |x: f64, y: f64, u: f64, w: f64| [x, y, z, 0.0, 0.0, 1.0, u, w];
        let q: Vec<f32> =
            [v(x0, y0, 0.0, 1.0), v(x1, y0, 1.0, 1.0), v(x1, y1, 1.0, 0.0), v(x0, y0, 0.0, 1.0), v(x1, y1, 1.0, 0.0), v(x0, y1, 0.0, 0.0)]
                .iter()
                .flatten()
                .map(|x| *x as f32)
                .collect();
        gl.bind_buffer(GL::ARRAY_BUFFER, self.sheet_buf.as_ref());
        gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &Float32Array::from(&q[..]), GL::DYNAMIC_DRAW);
        self.sheet_on = true;
    }

    pub fn draw(&self, w: i32, h: i32, mvp: JsValue, bg: JsValue) {
        let (Some(gl), Some(p)) = (self.gl.as_ref(), self.prog.as_ref()) else {
            return;
        };
        if !self.ok {
            return;
        }
        let bgv = nums(&bg);
        gl.viewport(0, 0, w, h);
        gl.clear_color(at(&bgv, 0, None) as f32, at(&bgv, 1, None) as f32, at(&bgv, 2, None) as f32, 1.0);
        gl.clear(GL::COLOR_BUFFER_BIT | GL::DEPTH_BUFFER_BIT);
        gl.enable(GL::DEPTH_TEST);
        gl.use_program(Some(p));
        let u = |n: &str| gl.get_uniform_location(p, n);
        let m: Vec<f32> = nums(&mvp).iter().map(|x| *x as f32).collect();
        gl.uniform_matrix4fv_with_f32_array(u("uMvp").as_ref(), false, &m);
        let bind = |buf: &WebGlBuffer| {
            gl.bind_buffer(GL::ARRAY_BUFFER, Some(buf));
            for (name, size, off) in [("aPos", 3, 0), ("aNrm", 3, 12), ("aUv", 2, 24)] {
                let a = gl.get_attrib_location(p, name);
                if a >= 0 {
                    gl.enable_vertex_attrib_array(a as u32);
                    gl.vertex_attrib_pointer_with_i32(a as u32, size, GL::FLOAT, false, 32, off);
                }
            }
        };
        let one = |g: &Gpu| {
            bind(&g.buf);
            let o = if g.offset.is_truthy() { nums(&g.offset) } else { vec![0.0, 0.0, 0.0] };
            let c = if g.color.is_truthy() { nums(&g.color) } else { vec![0.7, 0.7, 0.7] };
            let al = g.alpha();
            gl.uniform3f(u("uOff").as_ref(), at(&o, 0, None) as f32, at(&o, 1, None) as f32, at(&o, 2, None) as f32);
            gl.uniform1i(u("uFlat").as_ref(), if g.lines || g.flat { 1 } else { 0 });
            gl.uniform1i(u("uUseTex").as_ref(), if g.tex.is_some() { 1 } else { 0 });
            gl.uniform4f(
                u("uColor").as_ref(),
                (at(&c, 0, None) * al) as f32,
                (at(&c, 1, None) * al) as f32,
                (at(&c, 2, None) * al) as f32,
                al as f32,
            );
            if let Some(t) = &g.tex {
                gl.active_texture(GL::TEXTURE0);
                gl.bind_texture(GL::TEXTURE_2D, Some(t));
                gl.uniform1i(u("uTex").as_ref(), 0);
            }
            let mode = if g.lines { GL::LINES } else { GL::TRIANGLES };
            if let Some(ib) = &g.ibuf {
                gl.bind_buffer(GL::ELEMENT_ARRAY_BUFFER, Some(ib));
                gl.draw_elements_with_i32(mode, g.n, GL::UNSIGNED_INT, 0);
            } else {
                gl.draw_arrays(mode, 0, g.n);
            }
        };
        let all: Vec<&Gpu> = self.layers.iter().flat_map(|l| l.1.iter()).collect();
        gl.disable(GL::BLEND);
        gl.depth_mask(true);
        for g in all.iter().filter(|g| g.alpha() >= 1.0) {
            one(g);
        }
        gl.enable(GL::BLEND);
        gl.blend_func(GL::ONE, GL::ONE_MINUS_SRC_ALPHA);
        gl.depth_mask(false);
        for g in all.iter().filter(|g| g.alpha() < 1.0) {
            one(g);
        }
        if self.sheet_on {
            if let Some(b) = &self.sheet_buf {
                bind(b);
            }
            gl.uniform3f(u("uOff").as_ref(), 0.0, 0.0, 0.0);
            gl.uniform1i(u("uFlat").as_ref(), 1);
            gl.uniform1i(u("uUseTex").as_ref(), 1);
            gl.active_texture(GL::TEXTURE0);
            gl.bind_texture(GL::TEXTURE_2D, self.sheet_tex.as_ref());
            gl.uniform1i(u("uTex").as_ref(), 0);
            gl.draw_arrays(GL::TRIANGLES, 0, 6);
        }
        gl.depth_mask(true);
    }

    pub fn destroy(&mut self) {
        let Some(gl) = self.gl.clone() else {
            return;
        };
        let layers = std::mem::take(&mut self.layers);
        for l in &layers {
            self.drop_list(&l.1);
        }
        if let Some(t) = &self.sheet_tex {
            gl.delete_texture(Some(t));
        }
        if let Some(b) = &self.sheet_buf {
            gl.delete_buffer(Some(b));
        }
        if let Ok(Some(ext)) = gl.get_extension("WEBGL_lose_context") {
            if let Ok(f) = get(&ext, "loseContext").dyn_into::<Function>() {
                let _ = f.call0(&ext);
            }
        }
    }
}
