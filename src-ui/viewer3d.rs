//! KLEINER 3D-BETRACHTER, gezeichnet von Rust (Schalter „Rust“; wie view3d/viewer3d.ts). Gebraucht in den Fenstern
//! STL-Export, 3D-Körper, 3D-Ansicht, Relief, 3D-Fräsen und Drehbank. Rust hält die Netze auf der Grafikkarte,
//! packt Lage/Normale/Bild-Koordinaten zusammen, misst den Umriss und rechnet Kamera und Bild. Maus und Kamera-Werte
//! bleiben im Fenster (viewer3d.ts). Gleiche Shader und gleiche Rechnung in 32-Bit-Zahlen wie bisher, damit das Bild
//! gleich bleibt. Nur Anzeige.

use super::*;

const VS: &str = r#"#version 300 es
in vec3 aPos; in vec3 aNrm; in vec2 aUv;
uniform mat4 uMvp; uniform vec3 uOff; uniform vec2 uRot;
out vec3 vN; out vec2 vUv; out vec3 vP;
vec3 turn(vec3 p) { return vec3(p.x, p.y * uRot.x - p.z * uRot.y, p.y * uRot.y + p.z * uRot.x); }
void main() { vN = turn(aNrm); vUv = aUv; vP = aPos; gl_Position = uMvp * vec4(turn(aPos) + uOff, 1.0); }"#;

/// Bild und Licht wie bisher; mit Material-Aussehen (look.rs) wie die Simulation, ein Bild (Gravur) liegt dann darüber
fn fs() -> String {
    format!(
        r#"#version 300 es
precision highp float;
in vec3 vN; in vec2 vUv; in vec3 vP;
uniform sampler2D uTex; uniform bool uUseTex; uniform bool uFlat; uniform vec3 uColor; uniform vec3 uLight;
out vec4 o;
{}
void main() {{
  if (uLook && !uFlat) {{
    vec3 c = look_surface(vP, vUv);
    if (uUseTex) {{ vec4 e = texture(uTex, vUv); c = mix(c, e.rgb, e.a); }}
    o = vec4(look_light(c, normalize(vN)), 1.0);
    return;
  }}
  vec3 base = uUseTex ? texture(uTex, vUv).rgb : uColor;
  if (uFlat) {{ o = vec4(base, 1.0); return; }}
  vec3 n = normalize(vN);
  float d = abs(dot(n, uLight));                 // beidseitig beleuchtet
  float rim = 0.12 * abs(dot(n, vec3(-0.4, 0.6, 0.2)));
  o = vec4(base * (0.42 + 0.62 * d + rim), 1.0);
}}"#,
        look::LOOK_GLSL
    )
}

/// 4×4-Matrix in Spalten wie im Fenster (Float32Array)
type M4 = [f32; 16];

fn ident() -> M4 {
    let mut m = [0.0; 16];
    m[0] = 1.0;
    m[5] = 1.0;
    m[10] = 1.0;
    m[15] = 1.0;
    m
}

/// wie mul in viewer3d.ts: Summe in 64 Bit, Ergebnis in 32 Bit
fn mul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            let mut s = 0.0f64;
            for k in 0..4 {
                s += a[k * 4 + r] as f64 * b[c * 4 + k] as f64;
            }
            o[c * 4 + r] = s as f32;
        }
    }
    o
}

fn trans(x: f64, y: f64, z: f64) -> M4 {
    let mut m = ident();
    m[12] = x as f32;
    m[13] = y as f32;
    m[14] = z as f32;
    m
}

fn rot_x(a: f64) -> M4 {
    let mut m = ident();
    let (c, s) = (a.cos() as f32, a.sin() as f32);
    m[5] = c;
    m[6] = s;
    m[9] = -s;
    m[10] = c;
    m
}

fn rot_z(a: f64) -> M4 {
    let mut m = ident();
    let (c, s) = (a.cos() as f32, a.sin() as f32);
    m[0] = c;
    m[1] = s;
    m[4] = -s;
    m[5] = c;
    m
}

fn persp(fov: f64, asp: f64, near: f64, far: f64) -> M4 {
    let f = 1.0 / (fov / 2.0).tan();
    let mut m = [0.0f32; 16];
    m[0] = (f / asp) as f32;
    m[5] = f as f32;
    m[10] = ((far + near) / (near - far)) as f32;
    m[11] = -1.0;
    m[14] = ((2.0 * far * near) / (near - far)) as f32;
    m
}

/// Lage, Normale und Bild-Koordinaten je Ecke zu 8 Werten packen (fehlende Bild-Koordinaten = 0)
fn pack(pos: &[f64], nrm: &[f32], uv: &[f32]) -> Vec<f32> {
    let n = pos.len() / 3;
    let mut d = Vec::with_capacity(n * 8);
    for i in 0..n {
        d.extend(pos[i * 3..i * 3 + 3].iter().map(|v| *v as f32));
        for k in 0..3 {
            d.push(nrm.get(i * 3 + k).copied().unwrap_or(0.0));
        }
        d.push(uv.get(i * 2).copied().unwrap_or(0.0));
        d.push(uv.get(i * 2 + 1).copied().unwrap_or(0.0));
    }
    d
}

/// Umriss gepackter Ecken (mit Verschiebung) – [x0, y0, z0, x1, y1, z1]
fn bounds(pts: impl Iterator<Item = [f64; 3]>, off: [f64; 3]) -> [f64; 6] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::INFINITY,
        -f64::INFINITY,
        -f64::INFINITY,
        -f64::INFINITY,
    ];
    for p in pts {
        for k in 0..3 {
            let v = p[k] + off[k];
            b[k] = b[k].min(v);
            b[k + 3] = b[k + 3].max(v);
        }
    }
    b
}

struct GpuMesh {
    buf: WebGlBuffer,
    ibuf: Option<WebGlBuffer>,
    count: i32,
    tex: Option<u32>,
    color: [f32; 3],
    off: [f32; 3],
    rot: f64,
    lines: bool,
    /// Material-Aussehen (None = Farbe/Bild wie bisher)
    look: Option<look::Look>,
}

#[wasm_bindgen]
pub struct Viewer3dGl {
    gl: GL,
    prog: WebGlProgram,
    meshes: Vec<GpuMesh>,
    /// Bilder je Nummer (gleiches Bild für mehrere Netze nur einmal)
    textures: HashMap<u32, WebGlTexture>,
    loc: Vec<Option<WebGlUniformLocation>>,
    attr: [i32; 3],
    /// Material-Kacheln je Nummer (bleiben über clear hinaus)
    tiles: HashMap<u32, WebGlTexture>,
    lloc: look::LookLoc,
}

const UNIFORMS: [&str; 8] = [
    "uMvp", "uLight", "uOff", "uRot", "uFlat", "uUseTex", "uColor", "uTex",
];

#[wasm_bindgen]
impl Viewer3dGl {
    /// Fläche des Fensters (bisher WebGL 1 mit Kantenglättung; WebGL 2 versteht dieselben Shader)
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: HtmlCanvasElement) -> Result<Viewer3dGl, JsValue> {
        let opts = js_sys::Object::new();
        js_sys::Reflect::set(&opts, &"antialias".into(), &true.into())?;
        let gl: GL = canvas
            .get_context_with_context_options("webgl2", &opts)?
            .ok_or("no WebGL2")?
            .dyn_into()?;
        let prog = program(&gl, VS, &fs())?;
        let loc = UNIFORMS
            .iter()
            .map(|n| gl.get_uniform_location(&prog, n))
            .collect();
        let lloc = look::LookLoc::new(&gl, &prog);
        let attr = [
            gl.get_attrib_location(&prog, "aPos"),
            gl.get_attrib_location(&prog, "aNrm"),
            gl.get_attrib_location(&prog, "aUv"),
        ];
        Ok(Viewer3dGl {
            gl,
            prog,
            meshes: vec![],
            textures: HashMap::new(),
            loc,
            attr,
            tiles: HashMap::new(),
            lloc,
        })
    }

    /// alle Netze und Bilder weg (vor einer neuen Szene)
    pub fn clear(&mut self) {
        for m in self.meshes.drain(..) {
            self.gl.delete_buffer(Some(&m.buf));
            if let Some(b) = &m.ibuf {
                self.gl.delete_buffer(Some(b));
            }
        }
        for (_, t) in self.textures.drain() {
            self.gl.delete_texture(Some(&t));
        }
    }

    /// Bild unter einer Nummer hochladen (nur einmal je Nummer)
    pub fn texture(&mut self, id: u32, src: &HtmlCanvasElement) -> Result<(), JsValue> {
        if self.textures.contains_key(&id) {
            return Ok(());
        }
        let gl = &self.gl;
        let tex = gl.create_texture().ok_or("texture")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
        gl.tex_image_2d_with_u32_and_u32_and_html_canvas_element(
            GL::TEXTURE_2D,
            0,
            GL::RGBA as i32,
            GL::RGBA,
            GL::UNSIGNED_BYTE,
            src,
        )?;
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::LINEAR as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::LINEAR as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE as i32);
        self.textures.insert(id, tex);
        Ok(())
    }

    /// Netz anhängen: gepackt (data, je 8 Werte) oder aus pos/nrm/uv; index leer = ohne Nummernliste;
    /// tex = Nummer eines hochgeladenen Bildes (-1 = Farbe). Liefert den Umriss mit Verschiebung (leer = kein Netz)
    #[allow(clippy::too_many_arguments)]
    pub fn add(
        &mut self,
        data: &[f32],
        pos: &[f64],
        nrm: &[f32],
        uv: &[f32],
        index: &[u32],
        tex: i32,
        color: &[f32],
        off: &[f64],
        lines: bool,
    ) -> Vec<f64> {
        let packed;
        let d: &[f32] = if data.is_empty() {
            packed = pack(pos, nrm, uv);
            &packed
        } else {
            data
        };
        let n = d.len() / 8;
        if n == 0 {
            return vec![];
        }
        // Umriss wie bisher: aus den genauen Ecken (pos) bzw. den gepackten, Verschiebung genau
        let o = [
            off.first().copied().unwrap_or(0.0),
            off.get(1).copied().unwrap_or(0.0),
            off.get(2).copied().unwrap_or(0.0),
        ];
        let gl = &self.gl;
        let Some(buf) = gl.create_buffer() else {
            return vec![];
        };
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&buf));
        // SAFETY: die Ansicht lebt nur für diesen Aufruf, buffer_data kopiert sofort
        unsafe {
            gl.buffer_data_with_array_buffer_view(
                GL::ARRAY_BUFFER,
                &js_sys::Float32Array::view(d),
                GL::STATIC_DRAW,
            )
        };
        let ibuf = if index.is_empty() {
            None
        } else {
            let b = gl.create_buffer();
            gl.bind_buffer(GL::ELEMENT_ARRAY_BUFFER, b.as_ref());
            // SAFETY: wie oben
            unsafe {
                gl.buffer_data_with_array_buffer_view(
                    GL::ELEMENT_ARRAY_BUFFER,
                    &js_sys::Uint32Array::view(index),
                    GL::STATIC_DRAW,
                )
            };
            b
        };
        let col = [
            color.first().copied().unwrap_or(0.7),
            color.get(1).copied().unwrap_or(0.7),
            color.get(2).copied().unwrap_or(0.7),
        ];
        let count = if index.is_empty() {
            n as i32
        } else {
            index.len() as i32
        };
        self.meshes.push(GpuMesh {
            buf,
            ibuf,
            count,
            tex: if tex >= 0 { Some(tex as u32) } else { None },
            color: col,
            off: [o[0] as f32, o[1] as f32, o[2] as f32],
            rot: 0.0,
            lines,
            look: None,
        });
        if data.is_empty() {
            bounds(pos.chunks_exact(3).map(|p| [p[0], p[1], p[2]]), o).to_vec()
        } else {
            bounds(
                data.chunks_exact(8)
                    .map(|p| [p[0] as f64, p[1] as f64, p[2] as f64]),
                o,
            )
            .to_vec()
        }
    }

    /// Netz verschieben (has_off) und/oder um die x-Achse drehen (has_rot)
    #[allow(clippy::too_many_arguments)]
    pub fn place(
        &mut self,
        i: usize,
        has_off: bool,
        x: f32,
        y: f32,
        z: f32,
        has_rot: bool,
        rot: f64,
    ) {
        let Some(m) = self.meshes.get_mut(i) else {
            return;
        };
        if has_off {
            m.off = [x, y, z];
        }
        if has_rot {
            m.rot = rot;
        }
    }

    /// Material-Kachel unter einer Nummer hochladen (gleiche Nummer = ersetzen)
    pub fn tile(&mut self, id: u32, src: &HtmlCanvasElement) -> Result<(), JsValue> {
        let t = look::upload_tile(&self.gl, self.tiles.remove(&id), src)?;
        self.tiles.insert(id, t);
        Ok(())
    }

    /// Material-Aussehen eines Netzes (JSON wie view3d/look.ts; leer = keins)
    pub fn look(&mut self, i: usize, json: &str) {
        if let Some(m) = self.meshes.get_mut(i) {
            m.look = look::Look::parse(json);
        }
    }

    /// Ecken und Nummernliste eines Netzes ersetzen (Farbe und Lage bleiben)
    pub fn replace(&mut self, i: usize, data: &[f32], index: &[u32]) {
        let gl = self.gl.clone();
        let Some(m) = self.meshes.get_mut(i) else {
            return;
        };
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&m.buf));
        // SAFETY: wie in add
        unsafe {
            gl.buffer_data_with_array_buffer_view(
                GL::ARRAY_BUFFER,
                &js_sys::Float32Array::view(data),
                GL::DYNAMIC_DRAW,
            )
        };
        if m.ibuf.is_none() {
            m.ibuf = gl.create_buffer();
        }
        gl.bind_buffer(GL::ELEMENT_ARRAY_BUFFER, m.ibuf.as_ref());
        // SAFETY: wie in add
        unsafe {
            gl.buffer_data_with_array_buffer_view(
                GL::ELEMENT_ARRAY_BUFFER,
                &js_sys::Uint32Array::view(index),
                GL::DYNAMIC_DRAW,
            )
        };
        m.count = index.len() as i32;
    }

    /// Bild zeichnen: Bildpunkte w×h, Kamera wie in viewer3d.ts (Drehung, Neigung, Abstand, Verschiebung, Mitte, Größe)
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        w: u32,
        h: u32,
        yaw: f64,
        pitch: f64,
        dist: f64,
        pan_x: f64,
        pan_y: f64,
        cx: f64,
        cy: f64,
        cz: f64,
        radius: f64,
    ) {
        let gl = &self.gl;
        gl.viewport(0, 0, w as i32, h as i32);
        gl.clear_color(0.06, 0.055, 0.085, 1.0);
        gl.clear(GL::COLOR_BUFFER_BIT | GL::DEPTH_BUFFER_BIT);
        gl.enable(GL::DEPTH_TEST);
        gl.use_program(Some(&self.prog));
        let view = mul(
            &trans(pan_x, pan_y, -dist),
            &mul(&rot_x(pitch), &mul(&rot_z(yaw), &trans(-cx, -cy, -cz))),
        );
        let proj = persp(
            0.6,
            w as f64 / h as f64,
            (dist - radius * 4.0).max(0.5),
            dist + radius * 6.0,
        );
        let u = |i: usize| self.loc[i].as_ref();
        gl.uniform_matrix4fv_with_f32_array(u(0), false, &mul(&proj, &view));
        // Licht von vorn oben links (Weltrichtung)
        let l = [-0.35f64, -0.45, 0.82];
        let ln = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
        gl.uniform3f(
            u(1),
            (l[0] / ln) as f32,
            (l[1] / ln) as f32,
            (l[2] / ln) as f32,
        );
        self.lloc.view(&self.gl, look::view_dir(pitch, yaw));
        let [a_pos, a_nrm, a_uv] = self.attr;
        for m in &self.meshes {
            gl.bind_buffer(GL::ARRAY_BUFFER, Some(&m.buf));
            if a_pos >= 0 {
                gl.enable_vertex_attrib_array(a_pos as u32);
                gl.vertex_attrib_pointer_with_i32(a_pos as u32, 3, GL::FLOAT, false, 32, 0);
            }
            if a_nrm >= 0 {
                gl.enable_vertex_attrib_array(a_nrm as u32);
                gl.vertex_attrib_pointer_with_i32(a_nrm as u32, 3, GL::FLOAT, false, 32, 12);
            }
            if a_uv >= 0 {
                gl.enable_vertex_attrib_array(a_uv as u32);
                gl.vertex_attrib_pointer_with_i32(a_uv as u32, 2, GL::FLOAT, false, 32, 24);
            }
            gl.uniform3f(u(2), m.off[0], m.off[1], m.off[2]);
            if m.count == 0 {
                continue;
            }
            gl.uniform2f(u(3), m.rot.cos() as f32, m.rot.sin() as f32);
            gl.uniform1i(u(4), m.lines as i32);
            let tex = m.tex.and_then(|t| self.textures.get(&t));
            gl.uniform1i(u(5), tex.is_some() as i32);
            gl.uniform3f(u(6), m.color[0], m.color[1], m.color[2]);
            let tile = m.look.as_ref().and_then(|l| self.tiles.get(&l.tile));
            self.lloc.set(gl, m.look.as_ref(), tile);
            if let Some(t) = tex {
                gl.active_texture(GL::TEXTURE0);
                gl.bind_texture(GL::TEXTURE_2D, Some(t));
                gl.uniform1i(u(7), 0);
            }
            let mode = if m.lines { GL::LINES } else { GL::TRIANGLES };
            if let Some(ib) = &m.ibuf {
                gl.bind_buffer(GL::ELEMENT_ARRAY_BUFFER, Some(ib));
                gl.draw_elements_with_i32(mode, m.count, GL::UNSIGNED_INT, 0);
            } else {
                gl.draw_arrays(mode, 0, m.count);
            }
        }
    }

    pub fn destroy(&mut self) {
        self.clear();
        for (_, t) in self.tiles.drain() {
            self.gl.delete_texture(Some(&t));
        }
        self.gl.delete_program(Some(&self.prog));
    }
}
