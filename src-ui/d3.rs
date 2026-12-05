//! ENTWURF IN 3D, gezeichnet von Rust (Schalter „Rust“; wie editor/design3dGl.ts + Teile von editor/design3d.ts).
//! Eigene WebGL2-Fläche im 3D-Bild des Entwurfs: Bett (Platte, Raster, Rand), Rohteil-Block, Wände der Formen mit
//! Kanten, Schraubstock-Backen und Werkzeug-Reihe rechnet Rust selbst aus wenigen Angaben; das Fräsergebnis und den
//! 3D-Körper (Netze, die das Fenster schon für das Fenster „3D-Ansicht“ baut) bekommt es fertig. Die Zeichnung liegt
//! als durchsichtiges Bild auf der Oberseite. Kamera-Matrix wie design3dMath.ts matrix(). Nur Anzeige.

use super::*;
use serde::Deserialize;
use std::f64::consts::PI;

const VS: &str = r#"#version 300 es
in vec3 aPos; in vec3 aNrm; in vec2 aUv;
uniform mat4 uMvp; uniform vec3 uOff;
out vec3 vN; out vec2 vUv; out vec3 vP;
void main() { vN = aNrm; vUv = aUv; vP = aPos; gl_Position = uMvp * vec4(aPos + uOff, 1.0); }"#;
/// wie bisher; Netze mit Material-Aussehen (look.rs) wie die Simulation
fn fs() -> String {
    format!(
        r#"#version 300 es
precision highp float;
in vec3 vN; in vec2 vUv; in vec3 vP;
uniform sampler2D uTex; uniform bool uUseTex; uniform bool uFlat; uniform vec4 uColor;
out vec4 o;
{}
void main() {{
  if (uLook && !uFlat) {{
    vec3 c = look_surface(vP, vUv);
    o = vec4(look_light(c, normalize(vN)) * uColor.a, uColor.a);
    return;
  }}
  vec4 base = uUseTex ? texture(uTex, vUv) : uColor;
  if (uFlat) {{ o = base; return; }}
  vec3 n = normalize(vN);
  float d = abs(dot(n, normalize(vec3(-0.35, -0.45, 0.82))));
  o = vec4(base.rgb * (0.45 + 0.6 * d), base.a);
}}"#,
        look::LOOK_GLSL
    )
}

/// Ebenen in Zeichen-Reihenfolge (wie die Reihenfolge, in der design3d.ts sie zuerst anlegt)
const ORDER: [&str; 5] = ["bed", "carve", "block", "walls", "body"];
/// mehr Wände zeichnet der Entwurf nicht (wie MAX_POINTS in design3d.ts)
const MAX_SEGS: usize = 150_000;

/// Netz auf der Grafikkarte
struct Gpu {
    vao: WebGlVertexArrayObject,
    buf: WebGlBuffer,
    ibuf: Option<WebGlBuffer>,
    n: i32,
    tex: Option<u32>,
    color: [f32; 3],
    alpha: f32,
    lines: bool,
    flat: bool,
    off: [f32; 3],
    /// Material-Aussehen (Fräsergebnis)
    look: Option<look::Look>,
}

/// Netz beim Bauen: Ecken (je 8 Werte: Lage, Normale, Bild)
#[derive(Default)]
struct Mesh {
    data: Vec<f32>,
    color: [f32; 3],
    alpha: f32,
    lines: bool,
}

impl Mesh {
    fn new(color: [f32; 3], alpha: f32, lines: bool) -> Self {
        Mesh {
            data: vec![],
            color,
            alpha,
            lines,
        }
    }
    fn v(&mut self, p: [f64; 3], n: [f64; 3]) {
        self.data.extend_from_slice(&[
            p[0] as f32,
            p[1] as f32,
            p[2] as f32,
            n[0] as f32,
            n[1] as f32,
            n[2] as f32,
            0.0,
            0.0,
        ]);
    }
    fn quad(&mut self, p: [[f64; 3]; 4], n: [f64; 3]) {
        for i in [0, 1, 2, 0, 2, 3] {
            self.v(p[i], n);
        }
    }
    fn line(&mut self, a: [f64; 3], b: [f64; 3]) {
        self.v(a, [0.0, 0.0, 1.0]);
        self.v(b, [0.0, 0.0, 1.0]);
    }
}

/// Quader (wie box() in design3d.ts)
fn cuboid(r: [f64; 4], z0: f64, z1: f64, color: [f32; 3], alpha: f32) -> Mesh {
    let mut m = Mesh::new(color, alpha, false);
    let [x0, y0, x1, y1] = r;
    m.quad(
        [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
        [0.0, 0.0, 1.0],
    );
    m.quad(
        [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]],
        [0.0, 0.0, -1.0],
    );
    m.quad(
        [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
        [0.0, -1.0, 0.0],
    );
    m.quad(
        [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]],
        [0.0, 1.0, 0.0],
    );
    m.quad(
        [[x0, y0, z0], [x0, y1, z0], [x0, y1, z1], [x0, y0, z1]],
        [-1.0, 0.0, 0.0],
    );
    m.quad(
        [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
        [1.0, 0.0, 0.0],
    );
    m
}

/// Zylinder mit Deckel (wie cylinder() in design3d.ts)
fn cylinder(x: f64, y: f64, r: f64, z0: f64, z1: f64, color: [f32; 3]) -> Mesh {
    let mut m = Mesh::new(color, 1.0, false);
    let n = 24;
    for i in 0..n {
        let (a, b) = (
            i as f64 / n as f64 * 2.0 * PI,
            (i + 1) as f64 / n as f64 * 2.0 * PI,
        );
        let (c0, s0, c1, s1) = (a.cos(), a.sin(), b.cos(), b.sin());
        let p = |c: f64, q: f64, z: f64| [x + c * r, y + q * r, z];
        m.v(p(c0, s0, z0), [c0, s0, 0.0]);
        m.v(p(c1, s1, z0), [c1, s1, 0.0]);
        m.v(p(c1, s1, z1), [c1, s1, 0.0]);
        m.v(p(c0, s0, z0), [c0, s0, 0.0]);
        m.v(p(c1, s1, z1), [c1, s1, 0.0]);
        m.v(p(c0, s0, z1), [c0, s0, 0.0]);
        m.v([x, y, z1], [0.0, 0.0, 1.0]);
        m.v(p(c0, s0, z1), [0.0, 0.0, 1.0]);
        m.v(p(c1, s1, z1), [0.0, 0.0, 1.0]);
    }
    m
}

/// Rand des Rohteils um das gerechnete Stück (wie frameRects in design3dMath.ts)
fn frame_rects(o: [f64; 4], i: [f64; 4]) -> Vec<[f64; 4]> {
    let i = [
        o[0].max(i[0]),
        o[1].max(i[1]),
        o[2].min(i[2]),
        o[3].min(i[3]),
    ];
    if !(i[2] > i[0] && i[3] > i[1]) {
        return vec![o];
    }
    [
        [o[0], o[1], o[2], i[1]],
        [o[0], i[3], o[2], o[3]],
        [o[0], i[1], i[0], i[3]],
        [i[2], i[1], o[2], i[3]],
    ]
    .into_iter()
    .filter(|r| r[2] - r[0] > 1e-6 && r[3] - r[1] > 1e-6)
    .collect()
}

fn rgb(hex: &str) -> [f32; 3] {
    let c = css(hex);
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
    ]
}

/// Kamera wie design3dMath.ts (Cam): Zielpunkt, Abstand, Drehung, Höhe
#[derive(Clone, Copy)]
struct Cam {
    tx: f64,
    ty: f64,
    dist: f64,
    yaw: f64,
    el: f64,
}

const FOV: f64 = 0.6;

type M4 = [f64; 16];
fn ident() -> M4 {
    let mut m = [0.0; 16];
    m[0] = 1.0;
    m[5] = 1.0;
    m[10] = 1.0;
    m[15] = 1.0;
    m
}
fn mul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}
fn trans(x: f64, y: f64, z: f64) -> M4 {
    let mut m = ident();
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}
fn rot_x(a: f64) -> M4 {
    let mut m = ident();
    let (c, s) = (a.cos(), a.sin());
    m[5] = c;
    m[6] = s;
    m[9] = -s;
    m[10] = c;
    m
}
fn rot_z(a: f64) -> M4 {
    let mut m = ident();
    let (c, s) = (a.cos(), a.sin());
    m[0] = c;
    m[1] = s;
    m[4] = -s;
    m[5] = c;
    m
}

/// Welt → Bildschirm (size = Größe der Szene, damit nichts abgeschnitten wird)
fn matrix(c: Cam, w: f64, h: f64, size: f64) -> M4 {
    let view = mul(
        &trans(0.0, 0.0, -c.dist),
        &mul(
            &rot_x(-(PI / 2.0 - c.el)),
            &mul(&rot_z(c.yaw), &trans(-c.tx, -c.ty, 0.0)),
        ),
    );
    let near = (c.dist * 0.02).max(0.5);
    let far = c.dist + size * 4.0 + 1000.0;
    let f = 1.0 / (FOV / 2.0).tan();
    let mut p = [0.0; 16];
    p[0] = f / (w / h);
    p[5] = f;
    p[10] = (far + near) / (near - far);
    p[11] = -1.0;
    p[14] = (2.0 * far * near) / (near - far);
    mul(&p, &view)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct WallShape {
    /// Form (wie die 2D-Ansicht sie bekommt: type, x, y, w, h, midX, midY, closed, points)
    g: Value,
    /// Farbe der Wand
    c: String,
    /// Sperrzone (Wand bis zur Höhe zt, Kante auch oben)
    ko: bool,
    zt: f64,
    z: f64,
    /// Bohrung oder offene Form: senkrechter Strich in der Mitte
    drill: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RackPart {
    x: f64,
    y: f64,
    size: f64,
    color: String,
    top: f64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct WallsJson {
    t: f64,
    shapes: Vec<WallShape>,
    /// Schraubstock-Backen (mm: x, y, w, h) und ihre Höhe
    jaws: Vec<[f64; 4]>,
    jaw_z: f64,
    rack: Vec<RackPart>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct BlockJson {
    r: Option<[f64; 4]>,
    t: f64,
    c: [f32; 3],
    a: f32,
    /// gerechnetes Stück: nur der Rand des Rohteils drumherum
    inner: Option<[f64; 4]>,
    /// Material-Aussehen (Kachel aus put_tile), nur bei undurchsichtigem Rohteil
    look: Option<look::Look>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct MeshMeta {
    /// Ecken, Nummern (0 = ohne Nummernliste)
    n: u32,
    ni: u32,
    color: Option<[f32; 3]>,
    alpha: Option<f32>,
    lines: bool,
    flat: bool,
    offset: Option<[f32; 3]>,
    /// Bild (Schlüssel aus put_texture)
    tex: Option<u32>,
    /// Material-Aussehen (Kachel aus put_tile)
    look: Option<look::Look>,
}

#[wasm_bindgen]
pub struct Design3d {
    gl: GL,
    prog: WebGlProgram,
    u: [WebGlUniformLocation; 6],
    layers: HashMap<String, Vec<Gpu>>,
    textures: HashMap<u32, WebGlTexture>,
    sheet: Option<(WebGlTexture, WebGlVertexArrayObject, WebGlBuffer)>,
    tiles: HashMap<u32, WebGlTexture>,
    lloc: look::LookLoc,
}

fn upload_tex(gl: &GL, tex: &WebGlTexture, src: &HtmlCanvasElement) -> Result<(), JsValue> {
    gl.bind_texture(GL::TEXTURE_2D, Some(tex));
    gl.pixel_storei(GL::UNPACK_PREMULTIPLY_ALPHA_WEBGL, 1);
    gl.tex_image_2d_with_u32_and_u32_and_html_canvas_element(
        GL::TEXTURE_2D,
        0,
        GL::RGBA as i32,
        GL::RGBA,
        GL::UNSIGNED_BYTE,
        src,
    )?;
    for (k, v) in [
        (GL::TEXTURE_MIN_FILTER, GL::LINEAR),
        (GL::TEXTURE_MAG_FILTER, GL::LINEAR),
        (GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE),
        (GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE),
    ] {
        gl.tex_parameteri(GL::TEXTURE_2D, k, v as i32);
    }
    gl.pixel_storei(GL::UNPACK_PREMULTIPLY_ALPHA_WEBGL, 0);
    gl.bind_texture(GL::TEXTURE_2D, None);
    Ok(())
}

#[wasm_bindgen]
impl Design3d {
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: HtmlCanvasElement) -> Result<Design3d, JsValue> {
        let opts = js_sys::Object::new();
        js_sys::Reflect::set(&opts, &"antialias".into(), &true.into())?;
        let gl: GL = canvas
            .get_context_with_context_options("webgl2", &opts)?
            .ok_or("no WebGL2")?
            .dyn_into()?;
        let prog = program(&gl, VS, &fs())?;
        let lloc = look::LookLoc::new(&gl, &prog);
        let uni = |n: &str| {
            gl.get_uniform_location(&prog, n)
                .ok_or_else(|| JsValue::from_str(n))
        };
        let u = [
            uni("uMvp")?,
            uni("uOff")?,
            uni("uTex")?,
            uni("uUseTex")?,
            uni("uFlat")?,
            uni("uColor")?,
        ];
        Ok(Design3d {
            gl,
            prog,
            u,
            layers: HashMap::new(),
            textures: HashMap::new(),
            sheet: None,
            tiles: HashMap::new(),
            lloc,
        })
    }

    fn vao_for(&self, buf: &WebGlBuffer) -> Result<WebGlVertexArrayObject, JsValue> {
        let gl = &self.gl;
        let vao = gl.create_vertex_array().ok_or("vao")?;
        gl.bind_vertex_array(Some(&vao));
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(buf));
        for (name, size, off) in [("aPos", 3, 0), ("aNrm", 3, 12), ("aUv", 2, 24)] {
            let a = gl.get_attrib_location(&self.prog, name);
            if a >= 0 {
                gl.enable_vertex_attrib_array(a as u32);
                gl.vertex_attrib_pointer_with_i32(a as u32, size, GL::FLOAT, false, 32, off);
            }
        }
        Ok(vao)
    }

    fn drop_layer(&mut self, name: &str) {
        if let Some(list) = self.layers.remove(name) {
            for g in list {
                self.gl.delete_buffer(Some(&g.buf));
                if let Some(b) = &g.ibuf {
                    self.gl.delete_buffer(Some(b));
                }
                self.gl.delete_vertex_array(Some(&g.vao));
            }
        }
    }

    /// Ein Netz hochladen (Ecken je 8 Werte, Nummern optional)
    #[allow(clippy::too_many_arguments)]
    fn gpu(
        &self,
        data: &[f32],
        index: Option<&[u32]>,
        color: [f32; 3],
        alpha: f32,
        lines: bool,
        flat: bool,
        off: [f32; 3],
        tex: Option<u32>,
    ) -> Result<Option<Gpu>, JsValue> {
        let n = data.len() / 8;
        if n == 0 {
            return Ok(None);
        }
        let gl = &self.gl;
        let buf = gl.create_buffer().ok_or("buffer")?;
        gl.bind_buffer(GL::ARRAY_BUFFER, Some(&buf));
        // SAFETY: die Ansicht lebt nur bis zum nächsten Speicher-Wachstum; buffer_data kopiert sofort
        unsafe {
            gl.buffer_data_with_array_buffer_view(
                GL::ARRAY_BUFFER,
                &js_sys::Float32Array::view(data),
                GL::STATIC_DRAW,
            )
        };
        let vao = self.vao_for(&buf)?;
        let mut count = n as i32;
        let ibuf = match index {
            Some(ix) if !ix.is_empty() => {
                let b = gl.create_buffer().ok_or("buffer")?;
                gl.bind_buffer(GL::ELEMENT_ARRAY_BUFFER, Some(&b));
                unsafe {
                    gl.buffer_data_with_array_buffer_view(
                        GL::ELEMENT_ARRAY_BUFFER,
                        &js_sys::Uint32Array::view(ix),
                        GL::STATIC_DRAW,
                    )
                };
                count = ix.len() as i32;
                Some(b)
            }
            _ => None,
        };
        gl.bind_vertex_array(None);
        Ok(Some(Gpu {
            vao,
            buf,
            ibuf,
            n: count,
            tex,
            color,
            alpha,
            lines,
            flat,
            off,
            look: None,
        }))
    }

    fn set_built(&mut self, name: &str, meshes: Vec<Mesh>) -> Result<(), JsValue> {
        self.drop_layer(name);
        let mut list = vec![];
        for m in meshes {
            if let Some(g) = self.gpu(
                &m.data, None, m.color, m.alpha, m.lines, false, [0.0; 3], None,
            )? {
                list.push(g);
            }
        }
        self.layers.insert(name.to_string(), list);
        Ok(())
    }

    /// Bett: Platte, Raster und roter Rand unter dem Material (Breite, Höhe in mm, Dicke des Materials)
    pub fn bed(&mut self, w: f64, h: f64, t: f64, light: bool) -> Result<(), JsValue> {
        let step = if w.max(h) > 2500.0 {
            100.0
        } else if w.max(h) > 800.0 {
            50.0
        } else {
            10.0
        };
        let z = -t - 0.05;
        let mut grid = Mesh::new(
            if light {
                [0.78, 0.78, 0.82]
            } else {
                [0.2, 0.2, 0.25]
            },
            1.0,
            true,
        );
        let mut edge = Mesh::new([1.0, 0.3, 0.3], 1.0, true);
        let mut x = step;
        while x < w {
            grid.line([x, 0.0, z], [x, h, z]);
            x += step;
        }
        let mut y = step;
        while y < h {
            grid.line([0.0, y, z], [w, y, z]);
            y += step;
        }
        edge.line([0.0, 0.0, z], [w, 0.0, z]);
        edge.line([w, 0.0, z], [w, h, z]);
        edge.line([w, h, z], [0.0, h, z]);
        edge.line([0.0, h, z], [0.0, 0.0, z]);
        let plate = cuboid(
            [0.0, 0.0, w, h],
            z - 1.0,
            z - 0.05,
            if light {
                [0.93, 0.93, 0.95]
            } else {
                [0.1, 0.1, 0.12]
            },
            1.0,
        );
        self.set_built("bed", vec![plate, grid, edge])
    }

    /// Rohteil-Block: ganz, oder (mit gerechnetem Fräsergebnis) nur der Rand drumherum
    pub fn block(&mut self, json: &str) -> Result<(), JsValue> {
        let b: BlockJson =
            serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let Some(r) = b.r else {
            return self.set_built("block", vec![]);
        };
        let list = match b.inner {
            Some(i) => frame_rects(r, i)
                .into_iter()
                .map(|f| cuboid(f, -b.t, 0.0, b.c, 1.0))
                .collect(),
            None => vec![cuboid(r, -b.t, -0.02, b.c, b.a)],
        };
        self.set_built("block", list)?;
        if let (Some(l), true) = (b.look, b.a >= 1.0) {
            for g in self.layers.get_mut("block").into_iter().flatten() {
                g.look = Some(l);
            }
        }
        Ok(())
    }

    /// Wände der Formen (durchscheinend, je Farbe ein Netz) mit Kanten, Schraubstock-Backen, Werkzeug-Reihe
    pub fn walls(&mut self, json: &str) -> Result<(), JsValue> {
        let v: WallsJson =
            serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let mut out: Vec<Mesh> = vec![];
        let mut by: HashMap<String, (usize, usize)> = HashMap::new();
        let mut segs = 0usize;
        for s in &v.shapes {
            let key = format!("{}|{}", s.c, s.ko);
            let (wi, li) = *by.entry(key).or_insert_with(|| {
                out.push(Mesh::new(rgb(&s.c), if s.ko { 0.3 } else { 0.28 }, false));
                out.push(Mesh::new(rgb(&s.c), 0.95, true));
                (out.len() - 2, out.len() - 1)
            });
            let g = geo_of(&s.g);
            let (z, zt) = (s.z, s.zt);
            for sg in &g.segs[0] {
                segs += 1;
                if segs > MAX_SEGS {
                    break;
                }
                let [ax, ay, bx, by] = sg.map(|c| c as f64 / MM_TO_PIXEL);
                let l = hypot(bx - ax, by - ay);
                let l = if l > 0.0 { l } else { 1.0 };
                let n = [(by - ay) / l, -(bx - ax) / l, 0.0];
                let w = &mut out[wi];
                for p in [
                    [ax, ay, z],
                    [bx, by, z],
                    [bx, by, zt],
                    [ax, ay, z],
                    [bx, by, zt],
                    [ax, ay, zt],
                ] {
                    w.v(p, n);
                }
                let ln = &mut out[li];
                ln.line([ax, ay, z], [bx, by, z]);
                if s.ko {
                    ln.line([ax, ay, zt], [bx, by, zt]);
                }
            }
            if s.drill && g.bbox[0] <= g.bbox[2] {
                let (x, y) = (
                    (g.bbox[0] + g.bbox[2]) / 2.0 / MM_TO_PIXEL,
                    (g.bbox[1] + g.bbox[3]) / 2.0 / MM_TO_PIXEL,
                );
                out[li].line([x, y, 0.0], [x, y, z]);
            }
        }
        out.retain(|m| !m.data.is_empty());
        for j in &v.jaws {
            out.push(cuboid(
                [j[0], j[1], j[0] + j[2], j[1] + j[3]],
                -v.t,
                v.jaw_z,
                [0.5, 0.53, 0.58],
                0.8,
            ));
        }
        for p in &v.rack {
            let r = p.size / 2.0;
            out.push(cuboid(
                [p.x - r, p.y - r, p.x + r, p.y + r],
                -v.t,
                -0.05,
                [0.36, 0.39, 0.44],
                1.0,
            ));
            if !p.color.is_empty() {
                out.push(cylinder(
                    p.x,
                    p.y,
                    r * 0.62,
                    0.0,
                    p.top * 0.3,
                    rgb(&p.color),
                ));
                out.push(cylinder(p.x, p.y, r * 0.45, 0.0, p.top, [0.66, 0.69, 0.74]));
            }
        }
        self.set_built("walls", out)
    }

    /// Fertige Netze einer Ebene ("carve", "body"): Ecken je 8 Werte hintereinander, Nummern hintereinander
    /// (je Netz ab seiner ersten Ecke gezählt), meta = Liste je Netz (n, ni, color, alpha, lines, flat, offset, tex)
    pub fn meshes(
        &mut self,
        layer: &str,
        data: &[f32],
        index: &[u32],
        meta: &str,
    ) -> Result<(), JsValue> {
        let list: Vec<MeshMeta> =
            serde_json::from_str(meta).map_err(|e| JsValue::from_str(&e.to_string()))?;
        self.drop_layer(layer);
        let (mut at, mut ai) = (0usize, 0usize);
        let mut out = vec![];
        for m in &list {
            let (n, ni) = (m.n as usize * 8, m.ni as usize);
            if at + n > data.len() || ai + ni > index.len() {
                break;
            }
            let ix = (ni > 0).then(|| &index[ai..ai + ni]);
            let g = self.gpu(
                &data[at..at + n],
                ix,
                m.color.unwrap_or([0.7, 0.7, 0.7]),
                m.alpha.unwrap_or(1.0),
                m.lines,
                m.flat,
                m.offset.unwrap_or([0.0; 3]),
                m.tex,
            )?;
            if let Some(mut g) = g {
                g.look = m.look;
                out.push(g);
            }
            at += n;
            ai += ni;
        }
        self.layers.insert(layer.to_string(), out);
        Ok(())
    }

    /// Bild für Netze (z. B. die Oberfläche des Fräsergebnisses); gleicher Schlüssel = ersetzen
    pub fn put_texture(&mut self, key: u32, canvas: &HtmlCanvasElement) -> Result<(), JsValue> {
        let tex = match self.textures.get(&key) {
            Some(t) => t.clone(),
            None => self.gl.create_texture().ok_or("texture")?,
        };
        upload_tex(&self.gl, &tex, canvas)?;
        self.textures.insert(key, tex);
        Ok(())
    }

    /// Material-Kachel (gleicher Schlüssel = ersetzen)
    pub fn put_tile(&mut self, key: u32, canvas: &HtmlCanvasElement) -> Result<(), JsValue> {
        let t = look::upload_tile(&self.gl, self.tiles.remove(&key), canvas)?;
        self.tiles.insert(key, t);
        Ok(())
    }

    /// Bilder, die kein Netz mehr braucht, freigeben
    pub fn keep_textures(&mut self, keys: &[u32]) {
        let dead: Vec<u32> = self
            .textures
            .keys()
            .copied()
            .filter(|k| !keys.contains(k))
            .collect();
        for k in dead {
            if let Some(t) = self.textures.remove(&k) {
                self.gl.delete_texture(Some(&t));
            }
        }
    }

    /// Die Zeichnung als durchsichtiges Bild auf der Oberseite (z); Bereich in mm
    pub fn sheet(
        &mut self,
        canvas: &HtmlCanvasElement,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        z: f64,
    ) -> Result<(), JsValue> {
        if self.sheet.is_none() {
            let tex = self.gl.create_texture().ok_or("texture")?;
            let buf = self.gl.create_buffer().ok_or("buffer")?;
            let vao = self.vao_for(&buf)?;
            self.gl.bind_vertex_array(None);
            self.sheet = Some((tex, vao, buf));
        }
        let (tex, _, buf) = self.sheet.as_ref().ok_or("sheet")?;
        upload_tex(&self.gl, tex, canvas)?;
        let v = |x: f64, y: f64, u: f64, w: f64| {
            [
                x as f32, y as f32, z as f32, 0.0, 0.0, 1.0, u as f32, w as f32,
            ]
        };
        let q: Vec<f32> = [
            v(x0, y0, 0.0, 1.0),
            v(x1, y0, 1.0, 1.0),
            v(x1, y1, 1.0, 0.0),
            v(x0, y0, 0.0, 1.0),
            v(x1, y1, 1.0, 0.0),
            v(x0, y1, 0.0, 0.0),
        ]
        .concat();
        self.gl.bind_buffer(GL::ARRAY_BUFFER, Some(buf));
        unsafe {
            self.gl.buffer_data_with_array_buffer_view(
                GL::ARRAY_BUFFER,
                &js_sys::Float32Array::view(&q),
                GL::DYNAMIC_DRAW,
            )
        };
        Ok(())
    }

    /// Ein Bild: Bildpunkte, Kamera (Ziel mm, Abstand, Drehung, Höhe), Größe der Szene, Hintergrund
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        w: u32,
        h: u32,
        tx: f64,
        ty: f64,
        dist: f64,
        yaw: f64,
        el: f64,
        size: f64,
        r: f32,
        g: f32,
        b: f32,
    ) {
        let gl = &self.gl;
        let m = matrix(
            Cam {
                tx,
                ty,
                dist,
                yaw,
                el,
            },
            w as f64,
            h.max(1) as f64,
            size,
        );
        let mf: Vec<f32> = m.iter().map(|v| *v as f32).collect();
        gl.viewport(0, 0, w as i32, h as i32);
        gl.clear_color(r, g, b, 1.0);
        gl.clear(GL::COLOR_BUFFER_BIT | GL::DEPTH_BUFFER_BIT);
        gl.enable(GL::DEPTH_TEST);
        gl.use_program(Some(&self.prog));
        gl.uniform_matrix4fv_with_f32_array(Some(&self.u[0]), false, &mf);
        gl.uniform1i(Some(&self.u[2]), 0);
        self.lloc
            .view(gl, look::view_dir(-(PI / 2.0 - el), yaw));
        let one = |g: &Gpu| {
            gl.bind_vertex_array(Some(&g.vao));
            let tile = g.look.as_ref().and_then(|l| self.tiles.get(&l.tile));
            self.lloc.set(gl, g.look.as_ref(), tile);
            gl.uniform3f(Some(&self.u[1]), g.off[0], g.off[1], g.off[2]);
            gl.uniform1i(Some(&self.u[4]), (g.lines || g.flat) as i32);
            let tex = g.tex.and_then(|k| self.textures.get(&k));
            gl.uniform1i(Some(&self.u[3]), tex.is_some() as i32);
            let (c, a) = (g.color, g.alpha);
            gl.uniform4f(Some(&self.u[5]), c[0] * a, c[1] * a, c[2] * a, a);
            if let Some(t) = tex {
                gl.active_texture(GL::TEXTURE0);
                gl.bind_texture(GL::TEXTURE_2D, Some(t));
            }
            let mode = if g.lines { GL::LINES } else { GL::TRIANGLES };
            if g.ibuf.is_some() {
                gl.draw_elements_with_i32(mode, g.n, GL::UNSIGNED_INT, 0);
            } else {
                gl.draw_arrays(mode, 0, g.n);
            }
        };
        let all: Vec<&Gpu> = ORDER
            .iter()
            .filter_map(|n| self.layers.get(*n))
            .flatten()
            .collect();
        gl.disable(GL::BLEND);
        gl.depth_mask(true);
        all.iter().filter(|g| g.alpha >= 1.0).for_each(|g| one(g));
        gl.enable(GL::BLEND);
        gl.blend_func(GL::ONE, GL::ONE_MINUS_SRC_ALPHA);
        gl.depth_mask(false);
        all.iter().filter(|g| g.alpha < 1.0).for_each(|g| one(g));
        if let Some((tex, vao, _)) = &self.sheet {
            self.lloc.set(gl, None, None);
            gl.bind_vertex_array(Some(vao));
            gl.uniform3f(Some(&self.u[1]), 0.0, 0.0, 0.0);
            gl.uniform1i(Some(&self.u[4]), 1);
            gl.uniform1i(Some(&self.u[3]), 1);
            gl.active_texture(GL::TEXTURE0);
            gl.bind_texture(GL::TEXTURE_2D, Some(tex));
            gl.draw_arrays(GL::TRIANGLES, 0, 6);
        }
        gl.bind_vertex_array(None);
        gl.depth_mask(true);
    }

    /// Alles freigeben (Entwurf in 3D aus)
    pub fn destroy(&mut self) {
        for n in ORDER {
            self.drop_layer(n);
        }
        self.keep_textures(&[]);
        for (_, t) in self.tiles.drain() {
            self.gl.delete_texture(Some(&t));
        }
        if let Some((t, v, b)) = self.sheet.take() {
            self.gl.delete_texture(Some(&t));
            self.gl.delete_vertex_array(Some(&v));
            self.gl.delete_buffer(Some(&b));
        }
        if let Ok(Some(ext)) = self.gl.get_extension("WEBGL_lose_context") {
            if let Ok(f) = js_sys::Reflect::get(&ext, &"loseContext".into()) {
                if let Ok(f) = f.dyn_into::<js_sys::Function>() {
                    let _ = f.call0(&ext);
                }
            }
        }
    }
}
