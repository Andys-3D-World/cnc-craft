//! MATERIAL-AUSSEHEN DER 3D-ANSICHTEN (Schalter „Rust“): dieselbe Rechnung wie das Rohteil der Simulation
//! (STOCK_FS in simmat.rs). Die Maserung kommt aus der Material-Kachel (materialView.ts, 80 mm je Kachel), gefräste
//! Stellen zeigen die Kernfarbe und werden nach Tiefe dunkler, Sperrholz zeigt seine Lagen, Metall und Acryl glänzen.
//! Gebraucht vom kleinen 3D-Betrachter (viewer3d.rs) und vom Entwurf in 3D (d3.rs). Nur Anzeige.

use super::*;
use serde::Deserialize;

/// GLSL-Teil (300 es) für beide Betrachter: Farbe der Oberfläche (look_surface) und Licht (look_light)
pub const LOOK_GLSL: &str = r#"
uniform bool uLook; uniform sampler2D uLookTex;
uniform vec3 uBase; uniform vec3 uCore; uniform vec3 uLayers;
uniform vec4 uLk;    // Sperrholz-Lage (mm, 0 = keins), dunkler nach Tiefe, Glanz, Oberkante (z)
uniform vec4 uLk2;   // Tiefe für „ganz dunkel“, Art (0 = nach Höhe, 1 = Schnittfläche, 2 = Oberfläche), Radius (Drehachse), –
uniform vec2 uUvMm;  // Bild-Koordinaten × uUvMm = mm für die Maserung (0 = Lage x, y nehmen)
uniform vec3 uView;  // Richtung zum Betrachter
const vec3 LOOK_LIGHT = normalize(vec3(-0.45, -0.6, 0.75));
vec3 look_surface(vec3 p, vec2 uv) {
  vec2 xy = uUvMm.x > 0.0 ? uv * uUvMm : p.xy;
  // Kachel = 200 mm; in 3D feiner (80 mm) und ruhiger, sonst wirken die Jahresringe wie Wellen (wie die Simulation)
  vec3 t = mix(uBase, texture(uLookTex, xy / 80.0).rgb, 0.65);
  vec3 grain = (t + 0.03) / (uBase + 0.03);
  float z = uLk2.z > 0.0 ? length(p.yz) - uLk2.z : p.z - uLk.w;   // unter der Oberfläche < 0
  bool side = uLk2.y > 0.5 && uLk2.y < 1.5;
  bool cut = side || (uLk2.y < 0.5 && z < -0.004);
  vec3 c = cut ? uCore * grain : t;
  if (uLk.x > 0.0 && cut) {
    float f = -z / uLk.x;
    c *= mod(floor(f), 2.0) < 0.5 ? 1.0 : 0.9;
    if (fract(f) < 0.07 && -z > 0.05) c = uLayers;
  }
  if (cut && !side) c *= 1.0 - uLk.y * (0.1 + 0.2 * clamp(-z / max(uLk2.x, 0.01), 0.0, 1.0));
  if (side) c *= 0.92;
  return c;
}
vec3 look_light(vec3 c, vec3 n) {
  if (dot(n, uView) < 0.0) n = -n;
  float l = 0.4 + 0.62 * max(dot(n, LOOK_LIGHT), 0.0);
  vec3 h = normalize(LOOK_LIGHT + uView);
  float spec = uLk.z * pow(max(dot(n, h), 0.0), 8.0 + 70.0 * uLk.z) * 0.9;
  float sky = clamp(reflect(-uView, n).z * 0.5 + 0.5, 0.0, 1.0);
  c *= mix(1.0, 0.75 + 0.45 * sky, uLk.z * 0.6);
  return c * l + spec * mix(vec3(1.0), c, 0.3);
}
"#;

/// Aussehen eines Netzes (vom Fenster, view3d/look.ts)
#[derive(Deserialize, Clone, Copy, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Look {
    /// Nummer der hochgeladenen Material-Kachel
    pub tile: u32,
    pub base: [f32; 3],
    pub core: [f32; 3],
    pub layers: [f32; 3],
    pub ply: f32,
    pub darken: f32,
    pub gloss: f32,
    /// Oberkante (z) bzw. bei der Drehachse der Radius in `cyl`
    pub top: f32,
    pub deep: f32,
    /// 0 = nach Höhe, 1 = Schnittfläche, 2 = Oberfläche
    pub kind: f32,
    pub cyl: f32,
    pub uvmm: [f32; 2],
}

impl Look {
    pub fn parse(json: &str) -> Option<Look> {
        serde_json::from_str(json).ok()
    }
}

/// Orte der Uniforms im jeweiligen Programm
pub struct LookLoc {
    on: Option<WebGlUniformLocation>,
    tex: Option<WebGlUniformLocation>,
    base: Option<WebGlUniformLocation>,
    core: Option<WebGlUniformLocation>,
    layers: Option<WebGlUniformLocation>,
    lk: Option<WebGlUniformLocation>,
    lk2: Option<WebGlUniformLocation>,
    uvmm: Option<WebGlUniformLocation>,
    view: Option<WebGlUniformLocation>,
}

impl LookLoc {
    pub fn new(gl: &GL, p: &WebGlProgram) -> LookLoc {
        let u = |n: &str| gl.get_uniform_location(p, n);
        LookLoc {
            on: u("uLook"),
            tex: u("uLookTex"),
            base: u("uBase"),
            core: u("uCore"),
            layers: u("uLayers"),
            lk: u("uLk"),
            lk2: u("uLk2"),
            uvmm: u("uUvMm"),
            view: u("uView"),
        }
    }

    /// Richtung zum Betrachter für das ganze Bild
    pub fn view(&self, gl: &GL, v: [f32; 3]) {
        gl.uniform3f(self.view.as_ref(), v[0], v[1], v[2]);
    }

    /// Aussehen für das nächste Netz setzen (None = wie bisher Farbe/Bild); die Kachel liegt dann auf TEXTURE1
    pub fn set(&self, gl: &GL, look: Option<&Look>, tile: Option<&WebGlTexture>) {
        let (Some(l), Some(t)) = (look, tile) else {
            gl.uniform1i(self.on.as_ref(), 0);
            return;
        };
        gl.uniform1i(self.on.as_ref(), 1);
        gl.active_texture(GL::TEXTURE1);
        gl.bind_texture(GL::TEXTURE_2D, Some(t));
        gl.uniform1i(self.tex.as_ref(), 1);
        gl.active_texture(GL::TEXTURE0);
        gl.uniform3f(self.base.as_ref(), l.base[0], l.base[1], l.base[2]);
        gl.uniform3f(self.core.as_ref(), l.core[0], l.core[1], l.core[2]);
        gl.uniform3f(self.layers.as_ref(), l.layers[0], l.layers[1], l.layers[2]);
        gl.uniform4f(self.lk.as_ref(), l.ply, l.darken, l.gloss, l.top);
        gl.uniform4f(self.lk2.as_ref(), l.deep, l.kind, l.cyl, 0.0);
        gl.uniform2f(self.uvmm.as_ref(), l.uvmm[0], l.uvmm[1]);
    }
}

/// Material-Kachel hochladen: wiederholt, mit Mipmaps (wie die Simulation)
pub fn upload_tile(gl: &GL, old: Option<WebGlTexture>, src: &HtmlCanvasElement) -> Result<WebGlTexture, JsValue> {
    let t = match old {
        Some(t) => t,
        None => gl.create_texture().ok_or("texture")?,
    };
    gl.active_texture(GL::TEXTURE1);
    gl.bind_texture(GL::TEXTURE_2D, Some(&t));
    gl.tex_image_2d_with_u32_and_u32_and_html_canvas_element(
        GL::TEXTURE_2D,
        0,
        GL::RGBA as i32,
        GL::RGBA,
        GL::UNSIGNED_BYTE,
        src,
    )?;
    gl.generate_mipmap(GL::TEXTURE_2D);
    for (k, v) in [
        (GL::TEXTURE_MIN_FILTER, GL::LINEAR_MIPMAP_LINEAR),
        (GL::TEXTURE_MAG_FILTER, GL::LINEAR),
        (GL::TEXTURE_WRAP_S, GL::REPEAT),
        (GL::TEXTURE_WRAP_T, GL::REPEAT),
    ] {
        gl.tex_parameteri(GL::TEXTURE_2D, k, v as i32);
    }
    gl.bind_texture(GL::TEXTURE_2D, None);
    gl.active_texture(GL::TEXTURE0);
    Ok(t)
}

/// Richtung zum Betrachter (Welt) für eine Kamera aus rot_x(a) · rot_z(yaw): dritte Zeile dieser Drehung
pub fn view_dir(a: f64, yaw: f64) -> [f32; 3] {
    [
        (a.sin() * yaw.sin()) as f32,
        (a.sin() * yaw.cos()) as f32,
        a.cos() as f32,
    ]
}

