//! 3D-NETZE MIT MATERIAL AUF DER GRAFIKKARTE (wgpu) – für den kleinen Betrachter (meshview.rs: 3D-Ansicht, 3D-Fräsen,
//! Drehteil) und das Material der Simulation (simmatview.rs). Wie viewer3d.rs/look.rs bzw. STOCK_FS in simmat.rs der App:
//! eigener Tiefenpuffer, Ecken-Normalen, Licht wie die App und das Aussehen des Materials (Maserung aus der Kachel,
//! Kernfarbe und dunkler nach Tiefe an gefrästen Stellen, Sperrholz-Lagen, Glanz).
//!
//! Gezeichnet wird in ein eigenes Bild (4-fach geglättet, mit Tiefenpuffer) im `prepare` von egui-wgpu; im `paint` wird
//! dieses Bild nur noch in die Fläche gelegt. Die Netze liegen einmal im Speicher der Grafikkarte und werden nur bei einer
//! Änderung neu hochgeladen. Geht die Grafikkarte nicht (init fehlgeschlagen), zeichnen die Ansichten wie bisher mit egui.
//! Rechnungen ohne Grafikkarte (Kachel, Normalen, Maserungs-Koordinaten) stehen in matlook.rs mit Tests; das Zeichnen
//! selbst lässt sich ohne Bildschirm nicht prüfen. Nur Anzeige.
use crate::matlook::{self, Look};
use eframe::egui::{self, Rect};
use eframe::egui_wgpu::{self, wgpu};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static READY: AtomicBool = AtomicBool::new(false);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// Ansichten, die es nicht mehr gibt (ihre Bilder werden beim nächsten Zeichnen freigegeben)
static DEAD: Mutex<Vec<u64>> = Mutex::new(Vec::new());

const MSAA: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Abstand der Netz-Angaben im Puffer (Mindestabstand für dynamische Versätze)
const PART_STRIDE: u64 = 256;
/// so groß wird ein Puffer mit Ecken höchstens (Bytes); feine Reliefs haben über 2 Millionen Dreiecke (300 MB), die
/// Grafikkarte erlaubt oft nur 256 MB am Stück. Darüber wird das Netz in Stücken hochgeladen
const CHUNK_BYTES: u64 = 128 << 20;
/// Knickwinkel: darunter werden Flächen weich verbunden
pub const CREASE_DEG: f64 = 35.0;

/// Läuft die Grafikkarten-Fassung? (sonst zeichnen die Ansichten mit egui)
pub fn ready() -> bool {
    READY.load(Ordering::Relaxed)
}

/// neue Nummer für eine Ansicht
pub fn new_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// Ansicht verschwindet: ihre Bilder freigeben
pub fn forget(id: u64) {
    if let Ok(mut d) = DEAD.lock() {
        d.push(id);
    }
}

/// Ecke: Lage, Normale, Farbe (ohne Licht), Maserung (mm)
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Debug, PartialEq)]
pub struct Vtx {
    pub p: [f32; 3],
    pub n: [f32; 3],
    pub c: [f32; 3],
    pub uv: [f32; 2],
}

/// Wie ein Teil gemalt wird
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    /// Farbe, beidseitig beleuchtet wie der kleine Betrachter (0.42 + 0.62·|n·Licht|)
    Plain,
    /// Material wie look.rs der App (Look)
    Look(Look),
    /// Farbe der Ecke × Maserung des Materials, Licht und Glanz wie das Rohteil der Simulation (STOCK_FS)
    Tinted(Look),
    /// Maschine und Werkzeug (MESH_VS/MESH_FS in simmat.rs): Farbe und Deckkraft (uv.x) je Ecke; Deckkraft über 1 =
    /// blankes Metall, Farbe über 1 = leuchtet. `at` = Lage, `spin` = Drehung um die eigene Achse (rad), `zmap` = z ↦
    /// zmap.0 + z·zmap.1 (Strahl auf Länge ziehen), `ghost` = durchscheinend (ohne Tiefe schreiben, nach den festen Teilen)
    Machine { at: [f32; 3], spin: f32, zmap: [f32; 2], ghost: bool },
}

impl Style {
    fn ghost(&self) -> bool {
        matches!(self, Style::Machine { ghost: true, .. })
    }
}

/// Netz für die Grafikkarte: Ecken (je 3 ein Dreieck) und Teile (Anfang, Anzahl Ecken)
pub struct GpuMesh {
    pub key: u64,
    pub verts: Vec<Vtx>,
    pub parts: Vec<(u32, u32)>,
    /// Karte über die Platte (Licht, Brand, Abstand zum Schnitt – cutfield.rs), für Teile mit `Look::map_kind` > 0
    pub map: Option<Arc<crate::cutfield::Map>>,
}

impl GpuMesh {
    /// aus Dreiecken je Teil: Farbe und Aussehen; Normalen weich bis CREASE_DEG, Maserung flach oder abgewickelt
    pub fn from_items(key: u64, items: &[(&[matlook::T], [f32; 3], Option<&Look>)]) -> GpuMesh {
        let total: usize = items.iter().map(|i| i.0.len() * 3).sum();
        let mut verts = Vec::with_capacity(total);
        let mut parts = Vec::with_capacity(items.len());
        for (tris, color, look) in items {
            let start = verts.len() as u32;
            let ns = matlook::vertex_normals(tris, CREASE_DEG);
            let round = look.map_or(0.0, |l| l.round as f64);
            for (i, t) in tris.iter().enumerate() {
                let uv = matlook::grain_uv(t, round);
                for k in 0..3 {
                    verts.push(Vtx { p: t[k].map(|v| v as f32), n: ns[i * 3 + k], c: *color, uv: uv[k] });
                }
            }
            parts.push((start, verts.len() as u32 - start));
        }
        GpuMesh { key, verts, parts, map: None }
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GU {
    /// Größe der Fläche (Punkte), Mitte + Verschiebung (Punkte)
    size: [f32; 2],
    origin: [f32; 2],
    /// Drehpunkt der Kamera, w = Halbmesser des Tiefenbereichs
    center: [f32; 4],
    /// cos/sin Drehung, cos/sin Neigung
    rot: [f32; 4],
    /// Richtung zum Betrachter im Teil (für Licht), w = Zoom (Punkte je mm)
    eye: [f32; 4],
    /// Lage des Teils (Zeilen einer 3 × 4-Matrix)
    m: [[f32; 4]; 3],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PU {
    /// rgb, w = Art (0 Farbe, 1 Material, 2 Farbe × Maserung)
    base: [f32; 4],
    /// rgb, w = Sperrholz-Lage
    core: [f32; 4],
    /// rgb, w = dunkler nach Tiefe
    layers: [f32; 4],
    /// Glanz, Oberkante, Tiefe „ganz dunkel“, Art der Fläche
    lk: [f32; 4],
    /// Radius Drehachse, Abwickel-Radius, Art der Karte
    lk2: [f32; 4],
    /// Maschine: Lage, Drehung; Material: Lage der Karte (x0, y0, 1/Breite, 1/Höhe)
    mv: [f32; 4],
    /// Maschine: z-Abbildung; Material: Metall, Rauheit, Höhe der Oberfläche (mm)
    mz: [f32; 4],
    /// Brandfarbe, w = wie stark die Schnittfläche verkohlt
    burn: [f32; 4],
    _pad: [[f32; 4]; 8],
}

fn part_u(s: &Style) -> PU {
    let z = [0.0f32; 4];
    let (mode, l) = match s {
        Style::Plain => return PU { base: z, core: z, layers: z, lk: z, lk2: z, mv: z, mz: z, burn: z, _pad: [z; 8] },
        Style::Machine { at, spin, zmap, .. } => {
            return PU { base: [0.0, 0.0, 0.0, 3.0], core: z, layers: z, lk: z, lk2: z, mv: [at[0], at[1], at[2], *spin], mz: [zmap[0], zmap[1], 0.0, 0.0], burn: z, _pad: [z; 8] }
        }
        Style::Look(l) => (1.0, l),
        Style::Tinted(l) => (2.0, l),
    };
    PU {
        base: [l.base[0], l.base[1], l.base[2], mode],
        core: [l.core[0], l.core[1], l.core[2], l.ply],
        layers: [l.layers[0], l.layers[1], l.layers[2], l.darken],
        lk: [l.gloss, l.top, l.deep, l.kind],
        lk2: [l.cyl, l.round, l.map_kind, 0.0],
        mv: l.map,
        mz: [l.surf[0], l.surf[1], l.surf[2], l.core_metal],
        burn: [l.burn[0], l.burn[1], l.burn[2], l.char_],
        _pad: [z; 8],
    }
}

const SHADER: &str = r#"
struct G { size: vec2<f32>, origin: vec2<f32>, center: vec4<f32>, rot: vec4<f32>, eye: vec4<f32>,
  m0: vec4<f32>, m1: vec4<f32>, m2: vec4<f32> };
struct P { base: vec4<f32>, core: vec4<f32>, layers: vec4<f32>, lk: vec4<f32>, lk2: vec4<f32>, mv: vec4<f32>, mz: vec4<f32>, burn: vec4<f32> };
@group(0) @binding(0) var<uniform> g: G;
@group(1) @binding(0) var<uniform> pt: P;
@group(2) @binding(0) var tile: texture_2d<f32>;
@group(2) @binding(1) var samp: sampler;
@group(3) @binding(0) var map: texture_2d<f32>;
@group(3) @binding(1) var msamp: sampler;
struct VOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) p: vec3<f32>,
  @location(1) n: vec3<f32>,
  @location(2) c: vec3<f32>,
  @location(3) uv: vec2<f32>,
  // Lage auf dem Bild (−1…1): Spiegelungen wandern wie bei einem echten Blick über die Fläche
  @location(4) sc: vec2<f32>,
};
@vertex
fn vs(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) c: vec3<f32>, @location(3) uv: vec2<f32>) -> VOut {
  let pp = vec4<f32>(p, 1.0);
  var w = vec3<f32>(dot(g.m0, pp), dot(g.m1, pp), dot(g.m2, pp));
  var nn = n;
  if (pt.base.w > 2.5) {
    // Maschine: um die eigene Achse drehen, z abbilden, an die Stelle legen (ohne Lage des Teils)
    let cs = cos(pt.mv.w); let sn = sin(pt.mv.w);
    w = vec3<f32>(cs * p.x - sn * p.y, sn * p.x + cs * p.y, pt.mz.x + p.z * pt.mz.y) + pt.mv.xyz;
    nn = vec3<f32>(cs * n.x - sn * n.y, sn * n.x + cs * n.y, n.z);
  }
  let d = w - g.center.xyz;
  let cy = g.rot.x; let sy = g.rot.y; let cp = g.rot.z; let sp = g.rot.w;
  let x = d.x * cy - d.y * sy;
  let y = (d.x * sy + d.y * cy) * cp + d.z * sp;
  let sx = g.origin.x + x * g.eye.w;
  let sv = g.origin.y - y * g.eye.w;
  let e = dot(d, vec3<f32>(-sp * sy, -sp * cy, cp));
  var o: VOut;
  o.pos = vec4<f32>(sx / g.size.x * 2.0 - 1.0, 1.0 - sv / g.size.y * 2.0, clamp(0.5 - e / (2.0 * g.center.w), 0.0, 1.0), 1.0);
  o.p = p;
  o.n = nn;
  o.c = c;
  o.uv = uv;
  o.sc = o.pos.xy;
  return o;
}
// Werkstatt-Licht: heller Himmel, große weiche Lampe links vorn, schmale rechts hinten
fn studio(r: vec3<f32>, rough: f32) -> f32 {
  let KEY = normalize(vec3<f32>(-0.5, -0.5, 0.75));
  let RIM = normalize(vec3<f32>(0.8, 0.5, 0.35));
  var e = mix(0.2, 0.82, smoothstep(-0.55 - 0.4 * rough, 0.85 + 0.3 * rough, r.z));
  e += pow(max(dot(r, KEY), 0.0), mix(60.0, 2.5, sqrt(rough))) * mix(1.5, 0.42, sqrt(rough));
  e += pow(max(dot(r, RIM), 0.0), mix(50.0, 5.0, sqrt(rough))) * 0.4 * (1.0 - rough);
  return e;
}
// Licht auf dem Material: c Farbe, n Richtung, metal/rough Art der Fläche, ao dunkle Ecken, lit Schatten (1 = im Licht)
fn light(c: vec3<f32>, n0: vec3<f32>, sc: vec2<f32>, metal: f32, rough0: f32, ao: f32, lit: f32) -> vec3<f32> {
  let L = normalize(vec3<f32>(-0.45, -0.6, 0.75));
  let rough = clamp(rough0, 0.05, 1.0);
  let right = vec3<f32>(g.rot.x, -g.rot.y, 0.0);
  let e0 = normalize(g.eye.xyz);
  let v = normalize(e0 - 0.3 * sc.x * right - 0.3 * sc.y * cross(e0, right));
  var n = n0;
  if (dot(n, e0) < 0.0) { n = -n; }
  let nv = clamp(dot(n, v), 0.0, 1.0);
  let nl = max(dot(n, L), 0.0) * lit;
  let hemi = 0.5 + 0.5 * n.z;
  let h = normalize(L + v);
  let sr = max(rough, 0.2);
  let ex = 2.0 / (sr * sr * sr * sr) - 1.0;
  let spec = (ex + 8.0) * 0.125 * pow(max(dot(n, h), 0.0), ex) * nl;
  let r = reflect(-v, n);
  let env = studio(r, rough);
  let fres = 0.04 + 0.96 * pow(1.0 - nv, 5.0);
  // nicht metallisch: gestreutes Licht, dazu Spiegelung an der glatten Oberfläche
  let diff = (0.24 + 0.32 * hemi) * ao + 0.64 * nl;
  let glaze = min(fres * mix(3.2, 1.0, smoothstep(0.0, 0.35, rough)) * (1.0 - rough) * (1.0 - rough), 1.0);
  let a = c * diff * (1.0 - glaze) + vec3<f32>(min(0.04 * spec, 0.8) + env * glaze * 0.9 * ao);
  // Metall: Farbe = Farbe der Spiegelung
  let m = c * ((0.14 + 0.14 * hemi) * ao + 0.2 * nl + env * 0.72 * ao * (0.72 + 0.28 * lit))
    + mix(c, vec3<f32>(1.0), 0.35) * min(0.07 * spec, 0.3);
  return mix(a, m, metal);
}
fn machine(rgb: vec3<f32>, al: f32, n0: vec3<f32>) -> vec4<f32> {
  // MESH_FS der App
  let LIGHT = normalize(vec3<f32>(-0.45, -0.6, 0.75));
  let KEY = normalize(vec3<f32>(-0.55, -0.75, 0.2));
  let RIM = normalize(vec3<f32>(0.85, 0.35, 0.1));
  var n = n0;
  if (rgb.r > 1.0) { return vec4<f32>((rgb - vec3<f32>(1.0)) * al, al); }
  if (al > 1.0) {
    let a = al - 1.0;
    let v = normalize(g.eye.xyz);
    if (dot(n, v) < 0.0) { n = -n; }
    let r = reflect(-v, n);
    let rh = normalize(vec3<f32>(r.xy, r.z * 0.4));
    let key = pow(max(dot(rh, KEY), 0.0), 3.0);
    let rim = pow(max(dot(rh, RIM), 0.0), 14.0);
    let sky = smoothstep(-0.95, 0.7, r.z);
    let diff = 0.5 + 0.5 * max(dot(n, LIGHT), 0.0);
    let fres = pow(1.0 - max(dot(n, v), 0.0), 3.0);
    let c = rgb * (0.22 + 0.34 * diff + 0.4 * sky + 0.75 * key) + vec3<f32>(pow(key, 3.0) * 0.5 + rim * 0.45 + fres * 0.15);
    return vec4<f32>(clamp(c * a, vec3<f32>(0.0), vec3<f32>(1.0)), a);
  }
  let l = 0.45 + 0.55 * abs(dot(n, LIGHT));
  let spec = pow(max(dot(reflect(-LIGHT, n), vec3<f32>(0.0, 0.0, 1.0)), 0.0), 18.0) * 0.35;
  return vec4<f32>(clamp((rgb * l + vec3<f32>(spec)) * al, vec3<f32>(0.0), vec3<f32>(1.0)), al);
}
// Anlauffarben neben einem Plasmaschnitt: d = Abstand (mm)
fn temper(c: vec3<f32>, d: f32) -> vec3<f32> {
  let l = dot(c, vec3<f32>(0.33, 0.4, 0.27));
  let straw = vec3<f32>(1.25, 1.02, 0.68) * l;
  let purple = vec3<f32>(0.82, 0.62, 0.86) * l;
  let blue = vec3<f32>(0.55, 0.68, 1.0) * l;
  let scale = vec3<f32>(0.42, 0.43, 0.47) * l;
  var o = mix(straw, c, smoothstep(0.9, 1.9, d));
  o = mix(purple, o, smoothstep(0.6, 1.05, d));
  o = mix(blue, o, smoothstep(0.3, 0.7, d));
  o = mix(scale, o, smoothstep(0.08, 0.4, d));
  return mix(o, c, 0.45);
}
@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
  let dx = dpdx(i.p); let dy = dpdy(i.p);
  let ux = dpdx(i.uv); let uy = dpdy(i.uv);
  let mode = pt.base.w;
  var n = i.n;
  let ln = length(n);
  if (ln > 1e-8) { n = n / ln; } else { n = vec3<f32>(0.0, 0.0, 1.0); }
  if (mode > 2.5) { return machine(i.c, i.uv.x, n); }
  if (mode < 0.5) {
    return vec4<f32>(clamp(light(i.c, n, i.sc, 0.0, 0.42, 1.0, 1.0), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
  }
  let cyl = pt.lk2.x;
  // ---- Maserung: Stelle auf der Kachel (mm), dazu die Richtungen t, b im Raum
  var uv = i.uv; var gx = ux; var gy = uy;
  var t = vec3<f32>(1.0, 0.0, 0.0);
  var b = cross(n, t);
  if (length(b) < 1e-3) { b = vec3<f32>(0.0, 1.0, 0.0); } else { b = normalize(b); }
  var end = 0.0;
  // runde Wand: zwischen Längsholz (uv) und Hirnholz (uw) weich überblenden statt umspringen
  var uw = uv; var wx = gx; var wy = gy;
  var swap = 0.0;
  if (mode < 1.5 && pt.lk2.y <= 0.0) {
    if (cyl > 0.0) {
      // Drehteil: Drehspuren laufen um die Achse
      let r2 = max(dot(i.p.yz, i.p.yz), 1e-6);
      let r = sqrt(r2);
      uv = vec2<f32>(atan2(i.p.z, i.p.y) * cyl, i.p.x + r);
      gx = vec2<f32>((i.p.y * dx.z - i.p.z * dx.y) / r2 * cyl, dx.x + dot(i.p.yz, dx.yz) / r);
      gy = vec2<f32>((i.p.y * dy.z - i.p.z * dy.y) / r2 * cyl, dy.x + dot(i.p.yz, dy.yz) / r);
      t = vec3<f32>(0.0, -i.p.z / r, i.p.y / r);
      b = normalize(cross(n, t));
    } else if (abs(n.z) < 0.44) {
      // steil wie eine Wand. Die Grenze liegt zwischen den üblichen V-Fräsern: 60 Grad gibt genau 0,5, 45 Grad 0,38
      let f = smoothstep(-0.35, 0.35, abs(n.y) - abs(n.x));
      end = 1.0 - f;
      swap = min(f, 1.0 - f);
      if (abs(n.y) >= abs(n.x)) {
        uv = i.p.xz; gx = dx.xz; gy = dy.xz;
        uw = vec2<f32>(i.p.z * 4.0, i.p.y); wx = vec2<f32>(dx.z * 4.0, dx.y); wy = vec2<f32>(dy.z * 4.0, dy.y);
        b = vec3<f32>(0.0, 0.0, 1.0);
      } else {
        // quer zur Faser: Hirnholz
        uv = vec2<f32>(i.p.z * 4.0, i.p.y); gx = vec2<f32>(dx.z * 4.0, dx.y); gy = vec2<f32>(dy.z * 4.0, dy.y);
        uw = i.p.xz; wx = dx.xz; wy = dy.xz;
        t = vec3<f32>(0.0, 0.0, 1.0); b = vec3<f32>(0.0, 1.0, 0.0);
      }
    }
  }
  let K = 1.0 / 200.0;
  let s0 = textureSampleGrad(tile, samp, uv * K, gx * K, gy * K);
  // zweite, grobe Lage: große Flächen sehen nicht wie gefliest aus
  var s1 = textureSampleGrad(tile, samp, uv * K * 0.23 + vec2<f32>(0.37, 0.61), gx * K * 0.23, gy * K * 0.23).rgb;
  var sc0 = s0.rgb;
  if (swap > 0.0) {
    sc0 = mix(sc0, textureSampleGrad(tile, samp, uw * K, wx * K, wy * K).rgb, swap);
    s1 = mix(s1, textureSampleGrad(tile, samp, uw * K * 0.23 + vec2<f32>(0.37, 0.61), wx * K * 0.23, wy * K * 0.23).rgb, swap);
  }
  let foot = max(0.1, 0.7 * max(length(gx), length(gy)));
  let hu = textureSampleGrad(tile, samp, (uv + vec2<f32>(foot, 0.0)) * K, gx * K, gy * K).a;
  let hv = textureSampleGrad(tile, samp, (uv + vec2<f32>(0.0, foot)) * K, gx * K, gy * K).a;
  let base = pt.base.rgb;
  let W = vec3<f32>(0.33, 0.4, 0.27);
  let broad = mix(1.0, (dot(s1, W) + 0.03) / (dot(base, W) + 0.03), 0.2);
  var grain = (sc0 + 0.03) / (base + 0.03) * broad;
  var metal = pt.mz.x;
  var rough = pt.mz.y;
  var bump = pt.mz.z * (1.0 - 2.0 * swap);
  var ao = 1.0;
  var lit = 1.0;
  let mk = pt.lk2.z;
  // ---- Karte über die Platte
  // gefräst: an der Kante auf der eigenen Seite lesen (Weg steht im Platz der Farbe), an der Wand davor
  let own = select(vec2<f32>(0.0), i.c.xy, mode < 1.5 && mk > 0.5 && mk < 1.5);
  // steile Schräge (V- oder Abrundfräser): bei sich selbst lesen, davor liegt oft schon das Loch mit seinem Schatten
  let ahead = mix(n.xy * 0.5, own, select(0.0, smoothstep(0.1, 0.3, abs(n.z)), mode < 1.5 && mk > 0.5 && mk < 1.5));
  let q = (i.p.xy + select(own, ahead, abs(n.z) < 0.68) - pt.mv.xy) * pt.mv.zw;
  let md = fwidth(i.p.xy) * pt.mv.zw;
  let m0 = textureSampleGrad(map, msamp, q, vec2<f32>(md.x, 0.0), vec2<f32>(0.0, md.y));
  if (mk > 0.5 && mk < 1.5) {
    ao = m0.b;
    lit = m0.a;
    // 90-Grad-Fräser: 0,707 – nicht genau auf die Grenze legen, sonst flimmert die Schräge
    if (abs(n.z) > 0.68) {
      let a = (m0.rg - 0.50196) * 2.0;
      // am Rand einer Schräge zählt die Richtung des Netzes (steht hinter dem Weg im Platz der Farbe)
      let keep = select(0.0, clamp(i.c.z, 0.0, 1.0), mode < 1.5);
      n = normalize(mix(normalize(vec3<f32>(a, sqrt(max(1.0 - dot(a, a), 0.04)))), n, keep));
    } else {
      // Wand: oben so hell wie die Kante, nach unten dunkler
      let down = pt.lk.y - i.p.z;
      ao = mix(1.0, ao, 0.75 * smoothstep(0.0, 6.0, down));
      lit = mix(1.0, lit, 0.8 * smoothstep(0.0, 4.0, down));
    }
  }
  var c: vec3<f32>;
  if (mode > 1.5) {
    c = i.c * grain;
  } else {
    // look_surface (look.rs der App)
    var z = i.p.z - pt.lk.y;
    if (cyl > 0.0) { z = length(i.p.yz) - cyl; }
    let kind = pt.lk.w;
    let side = kind > 0.5 && kind < 1.5;
    // rund: die geraden Stücke des Netzes liegen etwas unter dem Radius
    let cut = side || (kind < 0.5 && z < select(-0.004, -0.05, cyl > 0.0));
    if (kind > 2.5) {
      // Schnittwand von Laser und Plasma: senkrechte Riefen, unten dunkler
      let depth = clamp(-z / max(pt.lk.z, 0.01), 0.0, 1.0);
      let along = select(i.p.y, i.p.x, abs(n.y) > abs(n.x));
      let su = along + 0.3 * depth * pt.lk.z * step(2.5, mk);
      let fine = clamp(0.12 / max(max(abs(dx.x) + abs(dx.y), abs(dy.x) + abs(dy.y)), 1e-5), 0.0, 1.0);
      let stria = (sin(su * 8.3) + 0.8 * sin(su * 13.7 + 1.7) + 0.6 * sin(su * 23.9 + 0.6)) * 0.4 * fine;
      if (mk > 2.5) {
        c = pt.base.rgb * vec3<f32>(0.52, 0.53, 0.57) * (1.0 + 0.16 * stria) * (1.0 - 0.3 * depth);
        c = mix(c, pt.base.rgb * 1.15, 1.0 - smoothstep(0.0, 0.09, depth));
        metal = 0.6; rough = 0.55;
      } else {
        c = mix(pt.core.rgb, pt.burn.rgb * 1.25, pt.burn.w) * (1.0 + 0.1 * stria * pt.burn.w) * (1.0 - 0.2 * depth * pt.burn.w);
        rough = mix(max(rough, 0.2), 0.9, pt.burn.w);
        metal = metal * (1.0 - pt.burn.w);
      }
      bump = 0.0;
    } else {
      c = pt.base.rgb * grain;
      if (cut) {
        // frisch zerspantes Metall ist blank, ohne die Walzhaut
        grain = mix(grain, vec3<f32>(1.0), 0.6 * step(0.5, metal));
        rough = mix(max(rough, 0.45), rough, max(pt.mz.w, step(metal, 0.5)));
        metal = pt.mz.w;
        c = pt.core.rgb * grain;
      }
      let ply = pt.core.w;
      if (ply > 0.0 && cut) {
        let f = -z / ply;
        if (floor(f) - 2.0 * floor(floor(f) / 2.0) >= 0.5) { c = c * 0.86; }
        if (fract(f) < 0.07 && -z > 0.05) { c = pt.layers.rgb; }
      }
      if (cut && !side) { c = c * (1.0 - pt.layers.w * (0.06 + 0.12 * clamp(-z / max(pt.lk.z, 0.01), 0.0, 1.0))); }
      if (side) { c = c * 0.95; }
      c = c * (1.0 - 0.1 * end * pt.layers.w);
    }
    if (kind < 0.5 && mk > 1.5 && mk < 2.5) {
      // Laser: Brand, Rauchrand und die leichte Vertiefung
      let burn = m0.r;
      c = mix(c, pt.burn.rgb * (0.82 + 0.18 * grain), burn);
      c = mix(c, c * mix(vec3<f32>(1.0), pt.burn.rgb + 0.35, 0.5), clamp(m0.g * 1.6, 0.0, 1.0) * (1.0 - burn) * pt.burn.w);
      rough = mix(rough, 0.88, burn);
      metal = metal * (1.0 - 0.7 * burn);
      bump = bump * (1.0 - 0.6 * burn);
      let e = 0.12;
      let bx = textureSampleGrad(map, msamp, q + vec2<f32>(e, 0.0) * pt.mv.zw, vec2<f32>(md.x, 0.0), vec2<f32>(0.0, md.y)).r;
      let by = textureSampleGrad(map, msamp, q + vec2<f32>(0.0, e) * pt.mv.zw, vec2<f32>(md.x, 0.0), vec2<f32>(0.0, md.y)).r;
      n = normalize(n + vec3<f32>(bx - burn, by - burn, 0.0) * 0.7);
    }
    if (kind < 0.5 && mk > 2.5 && i.n.z > 0.5) {
      let d = m0.r * m0.r * 4.0;
      c = temper(c, d);
      rough = mix(0.38, rough, smoothstep(0.2, 1.6, d));
    }
  }
  n = normalize(n - (t * (hu - s0.a) + b * (hv - s0.a)) * (3.984 * bump / foot));
  return vec4<f32>(clamp(light(c, n, i.sc, metal, rough, ao, lit), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

const BLIT: &str = r#"
struct B { rect: vec4<f32> };
@group(0) @binding(0) var<uniform> b: B;
@group(0) @binding(1) var img: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
struct VOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex
fn vs(@builtin(vertex_index) vi: u32) -> VOut {
  var c = array<vec2<f32>, 6>(vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0));
  let q = c[vi];
  var o: VOut;
  o.pos = vec4<f32>(mix(b.rect.x, b.rect.z, q.x), mix(b.rect.y, b.rect.w, q.y), 0.0, 1.0);
  o.uv = q;
  return o;
}
@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
  return textureSample(img, samp, i.uv);
}
"#;

/// Ecken je Stück, wenn ein Puffer höchstens `limit` Bytes haben darf: immer ganze Dreiecke
fn chunk_verts(limit: u64) -> u32 {
    let n = (limit.min(CHUNK_BYTES) / std::mem::size_of::<Vtx>() as u64) as u32;
    (n - n % 3).max(3)
}

/// Wo liegen die Ecken `start` .. `start + count` eines Teils? Je Stück mit `chunk` Ecken: Nummer und Bereich darin
fn draws(start: u32, count: u32, chunk: u32) -> impl Iterator<Item = (usize, std::ops::Range<u32>)> {
    let end = start + count;
    (start / chunk..end.div_ceil(chunk)).filter(move |_| count > 0).map(move |k| {
        let a = k * chunk;
        (k as usize, start.max(a) - a..(end - a).min(chunk))
    })
}

struct ViewRes {
    /// Ecken je Netz (Schlüssel des Netzes), in Stücken zu `chunk_verts` Ecken
    bufs: HashMap<u64, Vec<wgpu::Buffer>>,
    /// Karten je Netz
    maps: HashMap<u64, wgpu::BindGroup>,
    gbuf: wgpu::Buffer,
    gbind: wgpu::BindGroup,
    pbuf: wgpu::Buffer,
    pbind: wgpu::BindGroup,
    pcap: usize,
    size: [u32; 2],
    ms: Option<wgpu::TextureView>,
    depth: Option<wgpu::TextureView>,
    resolve: Option<wgpu::TextureView>,
    bbuf: wgpu::Buffer,
    bbind: Option<wgpu::BindGroup>,
}

struct Gpu {
    mesh_pipe: wgpu::RenderPipeline,
    /// durchscheinend: vorgemischt überblenden, Tiefe nur prüfen
    ghost_pipe: wgpu::RenderPipeline,
    blit_pipe: wgpu::RenderPipeline,
    g_bgl: wgpu::BindGroupLayout,
    p_bgl: wgpu::BindGroupLayout,
    t_bgl: wgpu::BindGroupLayout,
    b_bgl: wgpu::BindGroupLayout,
    tile_samp: wgpu::Sampler,
    blit_samp: wgpu::Sampler,
    /// Kachel je Material (Nummer aus mattable.rs); usize::MAX = weiß (ohne Material)
    tiles: HashMap<usize, wgpu::BindGroup>,
    m_bgl: wgpu::BindGroupLayout,
    map_samp: wgpu::Sampler,
    /// leere Karte für alles ohne
    no_map: Option<wgpu::BindGroup>,
    views: HashMap<u64, ViewRes>,
}

fn ubuf(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}

fn uniform_entry(binding: u32, dynamic: bool, vis: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: dynamic, min_binding_size: None },
        count: None,
    }
}
fn tex_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
        count: None,
    }
}
fn samp_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None }
}

/// Bausteine anlegen (einmal beim Start). Schlägt etwas fehl, bleibt die egui-Fassung an.
pub fn init(rs: &egui_wgpu::RenderState) {
    let device = &rs.device;
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let gpu = build(device, rs.target_format);
    let err = pollster::block_on(scope.pop());
    if err.is_none() {
        rs.renderer.write().callback_resources.insert(gpu);
        READY.store(true, Ordering::Relaxed);
    }
}

fn build(device: &wgpu::Device, target: wgpu::TextureFormat) -> Gpu {
    let all = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
    let g_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("mesh3d g"), entries: &[uniform_entry(0, false, all)] });
    let p_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("mesh3d part"), entries: &[uniform_entry(0, true, all)] });
    let t_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("mesh3d tile"), entries: &[tex_entry(0), samp_entry(1)] });
    let m_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("mesh3d map"), entries: &[tex_entry(0), samp_entry(1)] });
    let b_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("mesh3d blit"),
        entries: &[uniform_entry(0, false, wgpu::ShaderStages::VERTEX), tex_entry(1), samp_entry(2)],
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("mesh3d"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("mesh3d"), bind_group_layouts: &[Some(&g_bgl), Some(&p_bgl), Some(&t_bgl), Some(&m_bgl)], immediate_size: 0 });
    let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2];
    let pipe = |ghost: bool| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if ghost { "mesh3d ghost" } else { "mesh3d" }),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vtx>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs })],
        },
        // beidseitig: Rückseiten werden im Shader zum Betrachter gedreht
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(!ghost),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState { count: MSAA, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOR,
                blend: ghost.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    let mesh_pipe = pipe(false);
    let ghost_pipe = pipe(true);
    let blit = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("mesh3d blit"), source: wgpu::ShaderSource::Wgsl(BLIT.into()) });
    let blayout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("mesh3d blit"), bind_group_layouts: &[Some(&b_bgl)], immediate_size: 0 });
    let blit_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("mesh3d blit"),
        layout: Some(&blayout),
        vertex: wgpu::VertexState { module: &blit, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: crate::gpu::stencil_off(),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &blit,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: target, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    });
    let tile_samp = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("mesh3d tile"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        // schräg gesehene Flächen bleiben scharf
        anisotropy_clamp: 8,
        ..Default::default()
    });
    let map_samp = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("mesh3d map"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let blit_samp = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("mesh3d blit"), ..Default::default() });
    Gpu { mesh_pipe, ghost_pipe, blit_pipe, g_bgl, p_bgl, t_bgl, b_bgl, tile_samp, blit_samp, tiles: HashMap::new(), m_bgl, map_samp, no_map: None, views: HashMap::new() }
}

impl Gpu {
    /// Kachel eines Materials (einmal gerechnet und hochgeladen, mit Mipmaps)
    fn tile(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mat: usize) {
        if self.tiles.contains_key(&mat) {
            return;
        }
        let t0 = std::time::Instant::now();
        let (side, px) = match (mat != usize::MAX).then(|| matlook::mat_at(mat)).flatten() {
            Some(m) => (crate::mattex::SIDE, crate::mattex::tile_of(&m)),
            None => (1, vec![255u8; 4]),
        };
        let bind = image(device, queue, &self.t_bgl, &self.tile_samp, &px, side, side, &matlook::mips_any(&px, side, side));
        if std::env::var_os("CNC_NATIVE_TIMES").is_some() {
            eprintln!("tile {mat}: {:.0} ms", t0.elapsed().as_secs_f64() * 1e3);
        }
        self.tiles.insert(mat, bind);
    }

    fn part_bind(&self, device: &wgpu::Device, buf: &wgpu::Buffer) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mesh3d part"),
            layout: &self.p_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: buf, offset: 0, size: wgpu::BufferSize::new(std::mem::size_of::<PU>() as u64) }),
            }],
        })
    }

    fn view(&mut self, device: &wgpu::Device, id: u64) -> &mut ViewRes {
        if !self.views.contains_key(&id) {
            let gbuf = ubuf(device, "mesh3d g", std::mem::size_of::<GU>() as u64);
            let gbind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("mesh3d g"), layout: &self.g_bgl, entries: &[wgpu::BindGroupEntry { binding: 0, resource: gbuf.as_entire_binding() }] });
            let pcap = 16;
            let pbuf = ubuf(device, "mesh3d parts", PART_STRIDE * pcap as u64);
            let pbind = self.part_bind(device, &pbuf);
            let bbuf = ubuf(device, "mesh3d blit", 16);
            self.views.insert(id, ViewRes { bufs: HashMap::new(), maps: HashMap::new(), gbuf, gbind, pbuf, pbind, pcap, size: [0, 0], ms: None, depth: None, resolve: None, bbuf, bbind: None });
        }
        self.views.get_mut(&id).unwrap()
    }
}

fn target(device: &wgpu::Device, label: &str, size: [u32; 2], format: wgpu::TextureFormat, samples: u32, binding: bool) -> wgpu::TextureView {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if binding {
        usage |= wgpu::TextureUsages::TEXTURE_BINDING;
    }
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// Bild mit allen Mipmap-Stufen hochladen
fn image(device: &wgpu::Device, queue: &wgpu::Queue, bgl: &wgpu::BindGroupLayout, samp: &wgpu::Sampler, px: &[u8], w: usize, h: usize, levels: &[(usize, usize, Vec<u8>)]) -> wgpu::BindGroup {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("mesh3d tile"),
        size: wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        mip_level_count: levels.len() as u32 + 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let put = |lv: u32, w: usize, h: usize, data: &[u8]| {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: lv, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w as u32 * 4), rows_per_image: Some(h as u32) },
            wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        );
    };
    put(0, w, h, px);
    for (k, (w, h, d)) in levels.iter().enumerate() {
        put(k as u32 + 1, *w, *h, d);
    }
    let view = tex.create_view(&Default::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("mesh3d tile"),
        layout: bgl,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(samp) }],
    })
}

/// Ein Bild einer Ansicht
struct Paint {
    view: u64,
    meshes: Vec<Arc<GpuMesh>>,
    /// je Teil (über alle Netze der Reihe nach): durchscheinend?
    ghosts: Vec<bool>,
    g: GU,
    parts: Vec<PU>,
    /// Kachel je Teil (usize::MAX = keine)
    tiles: Vec<usize>,
    rect: Rect,
}

impl egui_wgpu::CallbackTrait for Paint {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sd: &egui_wgpu::ScreenDescriptor,
        enc: &mut wgpu::CommandEncoder,
        res: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(gpu) = res.get_mut::<Gpu>() else { return Vec::new() };
        if let Ok(mut d) = DEAD.lock() {
            for id in d.drain(..) {
                gpu.views.remove(&id);
            }
        }
        let ppp = sd.pixels_per_point;
        let size = [((self.rect.width() * ppp).round() as u32).clamp(1, 8192), ((self.rect.height() * ppp).round() as u32).clamp(1, 8192)];
        for &t in &self.tiles {
            gpu.tile(device, queue, t);
        }
        gpu.tile(device, queue, usize::MAX);
        if gpu.no_map.is_none() {
            gpu.no_map = Some(image(device, queue, &gpu.m_bgl, &gpu.map_samp, &[255; 4], 1, 1, &[]));
        }
        let (m_bgl, map_samp) = (gpu.m_bgl.clone(), gpu.map_samp.clone());
        let blit_samp = gpu.blit_samp.clone();
        let b_bgl = gpu.b_bgl.clone();
        let p_needed = self.parts.len().max(1);
        let grow = gpu.views.get(&self.view).is_some_and(|v| v.pcap < p_needed);
        if grow {
            let cap = p_needed.next_power_of_two();
            let pbuf = ubuf(device, "mesh3d parts", PART_STRIDE * cap as u64);
            let pbind = gpu.part_bind(device, &pbuf);
            let v = gpu.views.get_mut(&self.view).unwrap();
            (v.pbuf, v.pbind, v.pcap) = (pbuf, pbind, cap);
        }
        let v = gpu.view(device, self.view);
        if v.pcap < p_needed {
            // gerade erst angelegt: beim nächsten Bild groß genug
            return Vec::new();
        }
        if v.size != size || v.ms.is_none() {
            v.size = size;
            v.ms = Some(target(device, "mesh3d ms", size, COLOR, MSAA, false));
            v.depth = Some(target(device, "mesh3d depth", size, DEPTH, MSAA, false));
            let rv = target(device, "mesh3d image", size, COLOR, 1, true);
            v.bbind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mesh3d blit"),
                layout: &b_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: v.bbuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&rv) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&blit_samp) },
                ],
            }));
            v.resolve = Some(rv);
        }
        // Netze hochladen (nur neue); nicht mehr gezeigte freigeben
        v.bufs.retain(|k, _| self.meshes.iter().any(|m| m.key == *k));
        v.maps.retain(|k, _| self.meshes.iter().any(|m| m.key == *k));
        let t0 = std::time::Instant::now();
        let before = v.bufs.len();
        let chunk = chunk_verts(device.limits().max_buffer_size);
        for m in &self.meshes {
            if m.verts.is_empty() || v.bufs.contains_key(&m.key) {
                continue;
            }
            let list = m.verts.chunks(chunk as usize).map(|part| {
                let b = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("mesh3d verts"),
                    size: std::mem::size_of_val(part) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                queue.write_buffer(&b, 0, bytemuck::cast_slice(part));
                b
            });
            v.bufs.insert(m.key, list.collect());
            if let Some(i) = &m.map {
                v.maps.insert(m.key, image(device, queue, &m_bgl, &map_samp, &i.px, i.w, i.h, &i.mips));
            }
        }
        if v.bufs.len() != before && std::env::var_os("CNC_NATIVE_TIMES").is_some() {
            let n: usize = self.meshes.iter().map(|m| m.verts.len() / 3).sum();
            eprintln!("upload: {:.1} ms, {n} triangles", t0.elapsed().as_secs_f64() * 1e3);
        }
        queue.write_buffer(&v.gbuf, 0, bytemuck::bytes_of(&self.g));
        // Lage des Bilds auf dem ganzen Bildschirm (−1..1)
        let sw = (sd.size_in_pixels[0].max(1) as f32) / ppp;
        let sh = (sd.size_in_pixels[1].max(1) as f32) / ppp;
        let r = self.rect;
        let rect = [r.min.x / sw * 2.0 - 1.0, 1.0 - r.min.y / sh * 2.0, r.max.x / sw * 2.0 - 1.0, 1.0 - r.max.y / sh * 2.0];
        queue.write_buffer(&v.bbuf, 0, bytemuck::cast_slice(&rect));
        for (k, p) in self.parts.iter().enumerate() {
            queue.write_buffer(&v.pbuf, k as u64 * PART_STRIDE, bytemuck::bytes_of(p));
        }
        let gpu = res.get::<Gpu>().unwrap();
        let v = &gpu.views[&self.view];
        let (Some(ms), Some(depth), Some(resolve)) = (&v.ms, &v.depth, &v.resolve) else { return Vec::new() };
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("mesh3d"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: ms,
                    depth_slice: None,
                    resolve_target: Some(resolve),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Discard },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &v.gbind, &[]);
            // erst die festen Teile, dann die durchscheinenden (in der Reihenfolge der Liste)
            for ghost in [false, true] {
                pass.set_pipeline(if ghost { &gpu.ghost_pipe } else { &gpu.mesh_pipe });
                let mut k = 0usize;
                for m in &self.meshes {
                    let Some(bufs) = v.bufs.get(&m.key) else {
                        k += m.parts.len();
                        continue;
                    };
                    let Some(map) = v.maps.get(&m.key).or(gpu.no_map.as_ref()) else { continue };
                    pass.set_bind_group(3, map, &[]);
                    for &(start, count) in &m.parts {
                        let kk = k;
                        k += 1;
                        if count == 0 || kk >= self.parts.len() || self.ghosts[kk] != ghost {
                            continue;
                        }
                        let Some(tb) = gpu.tiles.get(&self.tiles[kk]).or_else(|| gpu.tiles.get(&usize::MAX)) else { continue };
                        pass.set_bind_group(1, &v.pbind, &[(kk as u64 * PART_STRIDE) as u32]);
                        pass.set_bind_group(2, tb, &[]);
                        for (i, range) in draws(start, count, chunk) {
                            let Some(vb) = bufs.get(i) else { break };
                            pass.set_vertex_buffer(0, vb.slice(..));
                            pass.draw(range, 0..1);
                        }
                    }
                }
            }
        }
        Vec::new()
    }

    fn paint(&self, info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        let Some(gpu) = res.get::<Gpu>() else { return };
        let Some(v) = gpu.views.get(&self.view) else { return };
        let Some(bind) = &v.bbind else { return };
        // ganze Fläche (auch der Teil außerhalb des Fensters, den egui wegschneidet)
        let [w, h] = info.screen_size_px;
        if w == 0 || h == 0 {
            return;
        }
        pass.set_viewport(0.0, 0.0, w as f32, h as f32, 0.0, 1.0);
        pass.set_pipeline(&gpu.blit_pipe);
        pass.set_bind_group(0, bind, &[]);
        pass.draw(0..6, 0..1);
    }
}

/// Kamera und Lage für ein Bild
pub struct Frame<'a> {
    pub cam: &'a crate::sim3d::Cam,
    /// Rand aller Netze (für den Tiefenbereich)
    pub bounds: Option<[f64; 6]>,
    /// Lage des Teils (matlook::IDENTITY = keine)
    pub model: [[f32; 4]; 3],
    /// Richtung zum Betrachter im Teil
    pub eye: [f32; 3],
}

/// Netz in die Fläche `r` zeichnen (auf der Grafikkarte). `styles` je Teil des Netzes
pub fn paint(p: &egui::Painter, r: Rect, view: u64, mesh: &Arc<GpuMesh>, styles: &[Style], f: &Frame) {
    paint_many(p, r, view, &[(mesh.clone(), styles.to_vec())], f);
}

/// mehrere Netze in einem Bild (gemeinsamer Tiefenpuffer); je Netz die Aussehen seiner Teile
pub fn paint_many(p: &egui::Painter, r: Rect, view: u64, items: &[(Arc<GpuMesh>, Vec<Style>)], f: &Frame) {
    let cam = f.cam;
    let size = r.size();
    // Rand nach der Lage des Teils (gedrehte Ecken), damit nichts aus dem Tiefenbereich fällt
    let bounds = f.bounds.map(|b| {
        let mut o = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for i in 0..8 {
            let q = [b[if i & 1 == 0 { 0 } else { 3 }], b[if i & 2 == 0 { 1 } else { 4 }], b[if i & 4 == 0 { 2 } else { 5 }]];
            for (k, row) in f.model.iter().enumerate() {
                let v = row[0] as f64 * q[0] + row[1] as f64 * q[1] + row[2] as f64 * q[2] + row[3] as f64;
                o[k] = o[k].min(v);
                o[k + 3] = o[k + 3].max(v);
            }
        }
        o
    });
    let rad = matlook::depth_radius(bounds, cam.center);
    let g = GU {
        size: [size.x.max(1.0), size.y.max(1.0)],
        origin: [size.x / 2.0 + cam.pan.x, size.y / 2.0 + cam.pan.y],
        center: [cam.center[0], cam.center[1], cam.center[2], rad],
        rot: [cam.yaw.cos(), cam.yaw.sin(), cam.pitch.cos(), cam.pitch.sin()],
        eye: [f.eye[0], f.eye[1], f.eye[2], cam.scale],
        m: f.model,
    };
    // je Teil ein Aussehen (fehlt eins, gilt Plain)
    let mut styles: Vec<Style> = Vec::new();
    for (m, st) in items {
        for k in 0..m.parts.len() {
            styles.push(st.get(k).copied().unwrap_or(Style::Plain));
        }
    }
    let parts: Vec<PU> = styles.iter().map(part_u).collect();
    let ghosts = styles.iter().map(Style::ghost).collect();
    let tiles = styles
        .iter()
        .map(|s| match s {
            Style::Plain | Style::Machine { .. } => usize::MAX,
            Style::Look(l) | Style::Tinted(l) => l.mat,
        })
        .collect();
    let meshes = items.iter().map(|i| i.0.clone()).collect();
    p.add(egui_wgpu::Callback::new_paint_callback(r, Paint { view, meshes, ghosts, g, parts, tiles, rect: r }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniforms_fit_the_gpu_layout() {
        // WGSL: G = 7 × vec4, P = 8 × vec4 (Puffer-Abstand 256)
        assert_eq!(std::mem::size_of::<GU>(), 7 * 16);
        assert_eq!(std::mem::size_of::<PU>() as u64, PART_STRIDE);
        assert_eq!(std::mem::size_of::<Vtx>(), 11 * 4);
    }

    #[test]
    fn shaders_compile() {
        // ohne Grafikkarte prüfbar: WGSL lesen und prüfen wie wgpu beim Anlegen
        use wgpu::naga;
        for src in [SHADER, BLIT] {
            let m = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&m).unwrap_or_else(|e| panic!("{e:?}"));
        }
    }

    #[test]
    fn chunks_hold_whole_triangles_and_fit_into_a_buffer() {
        let size = std::mem::size_of::<Vtx>() as u64;
        for limit in [1, 200, 1000, 12_345, 64 << 20, 256 << 20, 1 << 40, u64::MAX] {
            let n = chunk_verts(limit);
            assert!(n >= 3 && n % 3 == 0, "{limit}: {n}");
            assert!(limit < 3 * size || n as u64 * size <= limit.min(CHUNK_BYTES), "{limit}: {n}");
        }
        // das Relief aus dem Absturz: 2,2 Millionen Dreiecke passen nicht in 256 MB, in Stücken schon
        let verts = 289_708_716 / size;
        assert!(verts * size > 256 << 20 && verts.div_ceil(chunk_verts(256 << 20) as u64) == 3);
    }

    #[test]
    fn every_triangle_is_drawn_once_from_its_chunk() {
        // Teile wie bei einem gefrästen Netz: Oberfläche, leer, Seiten, ein einzelnes Dreieck
        let parts = [(0u32, 21u32), (21, 0), (21, 9), (30, 3)];
        let verts: Vec<u32> = (0..33).collect();
        for limit in [200, 400, 800, 1600] {
            let chunk = chunk_verts(limit);
            let bufs: Vec<&[u32]> = verts.chunks(chunk as usize).collect();
            for (start, count) in parts {
                let mut seen = vec![];
                for (i, r) in draws(start, count, chunk) {
                    assert!(!r.is_empty() && r.start % 3 == 0 && r.end % 3 == 0, "{limit}: {r:?}");
                    seen.extend_from_slice(&bufs[i][r.start as usize..r.end as usize]);
                }
                assert_eq!(seen, verts[start as usize..(start + count) as usize], "{limit}: {start} {count}");
            }
        }
        // kleine Netze wie bisher: ein Puffer, ein Aufruf je Teil
        assert_eq!(draws(21, 9, chunk_verts(256 << 20)).collect::<Vec<_>>(), [(0, 21..30)]);
    }

    #[test]
    fn mesh_parts_and_styles() {
        let a: Vec<matlook::T> = vec![[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]; 2];
        let b: Vec<matlook::T> = vec![[[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]]];
        let lk = matlook::look("oak", 2, 0.0, 1.0, 0.0, 0.0).unwrap();
        let m = GpuMesh::from_items(7, &[(&a, [1.0, 0.0, 0.0], None), (&b, [0.0, 1.0, 0.0], Some(&lk))]);
        assert_eq!(m.parts, vec![(0, 6), (6, 3)]);
        assert_eq!(m.verts.len(), 9);
        assert_eq!(m.verts[6].c, [0.0, 1.0, 0.0]);
        assert_eq!(m.verts[7].uv, [1.0, 0.0]);
        let pu = part_u(&Style::Look(lk));
        assert_eq!(pu.base[3], 1.0);
        assert_eq!(pu.lk[3], 2.0);
        assert_eq!(part_u(&Style::Plain).base[3], 0.0);
        assert_eq!(part_u(&Style::Tinted(lk)).base[3], 2.0);
        let m = part_u(&Style::Machine { at: [1.0, 2.0, 3.0], spin: 0.5, zmap: [0.0, 1.0], ghost: true });
        assert_eq!((m.base[3], m.mv, m.mz[1]), (3.0, [1.0, 2.0, 3.0, 0.5], 1.0));
        assert!(Style::Machine { at: [0.0; 3], spin: 0.0, zmap: [0.0, 1.0], ghost: true }.ghost());
    }
}
