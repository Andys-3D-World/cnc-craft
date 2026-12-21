//! 3D-ANSICHT DER SIMULATION AUF DER GRAFIKKARTE (wgpu) – wie SimView (src/sim/simView.ts) mit den Bahnen aus
//! src-ui/simpaths.rs und der Szene aus src-ui/simscene.rs.
//!
//! Jede Bewegung liegt einmal im Speicher der Grafikkarte (Anfang, Ende, Art, Tiefe); hochgeladen wird nur, wenn ein neues
//! Programm kommt. Ein Bild kostet danach nur ein paar Werte (Kamera, aktuelle Bewegung) und vier Zeichen-Aufrufe:
//! erst die kommenden Bahnen (blass), dann die gefahrenen (kräftig), je Teil erst Eilgänge/Leerfahrten (gestrichelt),
//! dann Schnitte (nach Tiefe gefärbt: hell = flach, dunkel = tief). Bett, Raster, Achsen, die halb gefahrene Bewegung,
//! die gewählte Zeile und das Werkzeug zeichnet egui darüber bzw. darunter (wenige Linien).
//!
//! Maus wie in der App: links ziehen = drehen, rechts/mittel ziehen oder Shift + links = verschieben, Rad = Zoom,
//! Klick (ohne Ziehen) = nächste Bahn wählen. Nur Anzeige – nichts hiervon geht an eine Maschine.
use crate::gcodesim::{Program, MOVE_CUT};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use eframe::egui_wgpu::{self, wgpu};
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

/// Farben wie simView.ts (DEPTH_COLORS, RAPID_COLOR, TRAVEL_COLOR) und simscene.rs
pub const DEPTH_COLORS: [Color32; 8] = [
    Color32::from_rgb(0x7f, 0xf3, 0xff),
    Color32::from_rgb(0x4f, 0xd8, 0xff),
    Color32::from_rgb(0x36, 0xb3, 0xff),
    Color32::from_rgb(0x3b, 0x8c, 0xff),
    Color32::from_rgb(0x5a, 0x68, 0xff),
    Color32::from_rgb(0x7a, 0x4d, 0xff),
    Color32::from_rgb(0x9b, 0x3d, 0xff),
    Color32::from_rgb(0xc0, 0x3c, 0xe0),
];
pub const RAPID_COLOR: Color32 = Color32::from_rgb(0xff, 0x9a, 0x3c);
pub const TRAVEL_COLOR: Color32 = Color32::from_rgb(0x9a, 0xa0, 0xb4);
pub const HILITE_COLOR: Color32 = Color32::from_rgb(0xff, 0xd2, 0x3c);
/// Hintergrund der Ansicht (#0e0e12)
pub const BG: Color32 = Color32::from_rgb(0x0e, 0x0e, 0x12);
/// so nah (Punkte) muss ein Klick an einer Bahn liegen
const PICK_PX: f32 = 8.0;
/// so viele Stücke der gewählten Zeile werden höchstens hervorgehoben (ein Bogen hat viele)
const HILITE_MAX: usize = 5000;
/// Raster nur, wenn es nicht mehr Linien als das werden
const GRID_MAX: f32 = 4000.0;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Inst {
    p0: [f32; 3],
    p1: [f32; 3],
    kind: u32,
    depth: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    canvas: [f32; 2],
    origin: [f32; 2],
    center: [f32; 4],
    /// cos/sin Drehung (yaw), cos/sin Neigung (pitch)
    rot: [f32; 4],
    scale: f32,
    ppp: f32,
    _unused: u32,
    /// 1 = gestartet, 2 = Eilgänge zeigen
    flags: u32,
    /// Tiefen-Bereich der Schnitte (cutMinZ, cutMaxZ)
    zr: [f32; 2],
    _pad: [f32; 2],
    colors: [[f32; 4]; 8],
    rapid: [f32; 4],
    travel: [f32; 4],
}

const SHADER: &str = r#"
struct U {
  canvas: vec2<f32>, origin: vec2<f32>, center: vec4<f32>, rot: vec4<f32>,
  scale: f32, ppp: f32, unused: u32, flags: u32, zr: vec2<f32>, pad: vec2<f32>,
  colors: array<vec4<f32>, 8>, rapid: vec4<f32>, travel: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
struct VOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) col: vec4<f32>,
  @location(1) side: f32,
  @location(2) hw: f32,
  @location(3) along: f32,
  @location(4) dash: f32,
};
fn proj(p: vec3<f32>) -> vec2<f32> {
  let d = p - u.center.xyz;
  let x = d.x * u.rot.x - d.y * u.rot.y;
  let y = (d.x * u.rot.y + d.y * u.rot.x) * u.rot.z + d.z * u.rot.w;
  return vec2<f32>(u.origin.x + x * u.scale, u.origin.y - y * u.scale);
}
// Ecken 0..5 = Eilgänge/Leerfahrten, 6..11 = Schnitte, 12..23 dasselbe für schon Gefahrenes (so reicht ein Satz Werte)
@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) p0: vec3<f32>, @location(1) p1: vec3<f32>,
      @location(2) kind: u32, @location(3) depth: f32) -> VOut {
  var o: VOut;
  let cut = kind == 1u;
  let cut_pass = vi % 12u >= 6u;
  let rapids = (u.flags & 2u) != 0u;
  if (cut != cut_pass || (!cut && !rapids)) {
    o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    o.col = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    o.side = 0.0;
    o.hw = 0.0;
    o.along = 0.0;
    o.dash = 0.0;
    return o;
  }
  let done = vi >= 12u;
  let started = (u.flags & 1u) != 0u;
  var alpha = 1.0;
  if (!done) { alpha = select(0.9, 0.28, started); }
  var width = 1.0;
  var col = u.travel.rgb;
  var dash = 1.0;
  if (cut) {
    width = select(1.4, 1.8, done);
    let span = u.zr.y - u.zr.x;
    var bucket = 2;
    if (span >= 1e-6) { bucket = clamp(i32(floor((u.zr.y - depth) / span * 8.0)), 0, 7); }
    col = u.colors[bucket].rgb;
    dash = 0.0;
  } else {
    alpha = alpha * 0.7;
    if (kind == 0u) { col = u.rapid.rgb; }
  }
  let a = proj(p0);
  let b = proj(p1);
  let dv = b - a;
  let l = length(dv);
  var t = vec2<f32>(1.0, 0.0);
  if (l > 1e-4) { t = dv / l; }
  let n = vec2<f32>(-t.y, t.x);
  let k = vi % 6u;
  var alongs = array<f32, 6>(0.0, 1.0, 0.0, 0.0, 1.0, 1.0);
  var sides = array<f32, 6>(-1.0, -1.0, 1.0, 1.0, -1.0, 1.0);
  let al = alongs[k];
  let sd = sides[k];
  let hw = width * u.ppp * 0.5;
  let e = hw + 1.0;
  let p = mix(a, b, al) + n * sd * e + t * (al * 2.0 - 1.0) * hw;
  o.pos = vec4<f32>(p.x / u.canvas.x * 2.0 - 1.0, 1.0 - p.y / u.canvas.y * 2.0, 0.0, 1.0);
  o.col = vec4<f32>(col, alpha);
  o.side = sd * e;
  o.hw = hw;
  o.along = al * l;
  o.dash = dash;
  return o;
}
@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
  if (i.dash > 0.5 && (i.along % (8.0 * u.ppp)) >= 4.0 * u.ppp) { discard; }
  let c = clamp(i.hw + 0.5 - abs(i.side), 0.0, 1.0);
  if (c <= 0.0) { discard; }
  let a = i.col.a * c;
  return vec4<f32>(i.col.rgb * a, a);
}
"#;

/// Was auf der Grafikkarte liegt (in den callback_resources von egui-wgpu)
struct Gpu {
    pipeline: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    bind: wgpu::BindGroup,
    /// Bewegungen in Stücken zu `chunk` (das letzte kürzer): ein Puffer fasst nicht beliebig viel
    inst: Vec<(wgpu::Buffer, u32)>,
    chunk: u32,
    version: u64,
}

/// beim Start einmal: Shader und Puffer anlegen
pub fn init(rs: &egui_wgpu::RenderState) {
    let device = &rs.device;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sim3d"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sim3d"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("sim3d"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
    let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Uint32, 3 => Float32];
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sim3d"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Inst>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attrs,
            })],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: crate::gpu::stencil_off(),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: rs.target_format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sim3d uniforms"),
        size: std::mem::size_of::<Uniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sim3d"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
    });
    rs.renderer.write().callback_resources.insert(Gpu { pipeline, ubuf, bind, inst: Vec::new(), chunk: CHUNK as u32, version: u64::MAX });
}

/// so viele Bewegungen liegen höchstens in einem Puffer (128 MB; große Fotos haben viele Millionen)
const CHUNK: usize = 4 << 20;

/// Bewegungen `from`.. für die Grafikkarte (höchstens `max`): Anfang, Ende, Art, Tiefe (tiefster Punkt der Bewegung)
fn instances(p: &Program, from: usize, max: usize) -> Vec<Inst> {
    let n = p.x0.len().min(p.x1.len()).min(p.y0.len()).min(p.y1.len()).min(p.z0.len()).min(p.z1.len()).min(p.kind.len());
    (from.min(n)..n.min(from.saturating_add(max)))
        .map(|i| Inst { p0: [p.x0[i], p.y0[i], p.z0[i]], p1: [p.x1[i], p.y1[i], p.z1[i]], kind: p.kind[i] as u32, depth: p.z0[i].min(p.z1[i]) })
        .collect()
}

/// Teil von `from..to`, der in das Stück ab `start` mit `count` Bewegungen fällt, gezählt ab dessen Anfang
fn part(from: u32, to: u32, start: u32, count: u32) -> Option<(u32, u32)> {
    let (a, b) = (from.max(start), to.min(start.saturating_add(count)));
    (a < b).then(|| (a - start, b - start))
}

/// Ein Bild: das Programm (hochgeladen nur, wenn es neu ist), die Lage und welche Bewegungen gefahren sind
struct Paint {
    prog: Option<Arc<Program>>,
    version: u64,
    u: Uniforms,
    /// [kommende, gefahrene] als Bereiche von Bewegungen
    ranges: [(u32, u32); 2],
}

impl egui_wgpu::CallbackTrait for Paint {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _sd: &egui_wgpu::ScreenDescriptor,
        _enc: &mut wgpu::CommandEncoder,
        res: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(g) = res.get_mut::<Gpu>() else { return Vec::new() };
        if g.version != self.version {
            // neues Programm: einmal hochladen, in Stücken, die in einen Puffer passen
            let chunk = ((device.limits().max_buffer_size / std::mem::size_of::<Inst>() as u64) as usize).clamp(1, CHUNK);
            g.inst.clear();
            g.chunk = chunk as u32;
            while let Some(data) = self.prog.as_deref().map(|p| instances(p, g.inst.len() * chunk, chunk)).filter(|d| !d.is_empty()) {
                let buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("sim3d moves"),
                    size: (data.len() * std::mem::size_of::<Inst>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX,
                    // gleich hineinschreiben: write_buffer hielte eine zweite Kopie
                    mapped_at_creation: true,
                });
                buf.slice(..).get_mapped_range_mut().map(|mut m| m.copy_from_slice(bytemuck::cast_slice(&data))).ok();
                buf.unmap();
                g.inst.push((buf, data.len() as u32));
            }
            g.version = self.version;
        }
        queue.write_buffer(&g.ubuf, 0, bytemuck::bytes_of(&self.u));
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        let Some(g) = res.get::<Gpu>() else { return };
        pass.set_pipeline(&g.pipeline);
        pass.set_bind_group(0, &g.bind, &[]);
        // erst alles Kommende, dann alles Gefahrene; je Teil erst Eilgänge, dann Schnitte
        for (first, (from, to)) in [0, 12].into_iter().zip(self.ranges) {
            for corner in [first, first + 6] {
                for (k, (buf, count)) in g.inst.iter().enumerate() {
                    if let Some((a, b)) = part(from, to, k as u32 * g.chunk, *count) {
                        pass.set_vertex_buffer(0, buf.slice(..));
                        pass.draw(corner..corner + 6, a..b);
                    }
                }
            }
        }
    }
}

/// Ansicht von oben, schräg (3D) oder von vorne – wie setView() in simView.ts
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Preset {
    Top,
    Iso,
    Front,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Top, Preset::Iso, Preset::Front];

    pub fn key(self) -> &'static str {
        match self {
            Preset::Top => "top",
            Preset::Iso => "iso",
            Preset::Front => "front",
        }
    }

    pub fn from_key(s: &str) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| p.key() == s)
    }

    /// (yaw, pitch)
    pub fn angles(self) -> (f32, f32) {
        match self {
            Preset::Top => (0.0, 0.0),
            Preset::Front => (0.0, FRAC_PI_2),
            Preset::Iso => (-0.6, 0.95),
        }
    }
}

/// Kamera: drehen um die Mitte, neigen, Zoom (Punkte je mm) und Verschiebung (Punkte) – wie projection() in simView.ts
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam {
    pub yaw: f32,
    pub pitch: f32,
    pub scale: f32,
    pub pan: Vec2,
    pub center: [f32; 3],
}

/// fertig gerechnete Werte einer Kamera für viele Punkte
#[derive(Clone, Copy)]
pub struct Proj {
    ox: f32,
    oy: f32,
    s: f32,
    cy: f32,
    sy: f32,
    cp: f32,
    sp: f32,
    c: [f32; 3],
}

impl Proj {
    /// Welt (mm) → Punkt in der Fläche (0,0 = oben links)
    pub fn at(&self, p: [f32; 3]) -> Pos2 {
        let (dx, dy, dz) = (p[0] - self.c[0], p[1] - self.c[1], p[2] - self.c[2]);
        let x = dx * self.cy - dy * self.sy;
        let y = (dx * self.sy + dy * self.cy) * self.cp + dz * self.sp;
        pos2(self.ox + x * self.s, self.oy - y * self.s)
    }
}

impl Cam {
    pub fn new(p: Preset) -> Self {
        let (yaw, pitch) = p.angles();
        Cam { yaw, pitch, scale: 1.0, pan: Vec2::ZERO, center: [150.0, 150.0, 0.0] }
    }

    pub fn proj(&self, size: Vec2) -> Proj {
        Proj {
            ox: size.x / 2.0 + self.pan.x,
            oy: size.y / 2.0 + self.pan.y,
            s: self.scale,
            cy: self.yaw.cos(),
            sy: self.yaw.sin(),
            cp: self.pitch.cos(),
            sp: self.pitch.sin(),
            c: self.center,
        }
    }

    /// Drehung um die Mitte ohne Zoom (x nach rechts, y nach oben)
    fn rot(&self, x: f32, y: f32, z: f32) -> (f32, f32) {
        let (dx, dy, dz) = (x - self.center[0], y - self.center[1], z - self.center[2]);
        let x1 = dx * self.yaw.cos() - dy * self.yaw.sin();
        let y1 = dx * self.yaw.sin() + dy * self.yaw.cos();
        (x1, y1 * self.pitch.cos() + dz * self.pitch.sin())
    }

    /// Alles einpassen: mit Programm die Bahnen (Bett dann teils außerhalb), sonst das Bett – wie fit() in simView.ts.
    /// `b` = minX, minY, minZ, maxX, maxY, maxZ der Bahnen
    pub fn fit(&mut self, size: Vec2, b: Option<[f64; 6]>, bed: [f32; 2]) {
        let (mut min_x, mut max_x, mut min_y, mut max_y, mut min_z, mut max_z) = (0.0, bed[0], 0.0, bed[1], 0.0f32, 0.0f32);
        if let Some(b) = b.filter(|b| b.iter().all(|v| v.is_finite())) {
            let b = b.map(|v| v as f32);
            let pad = 5f32.max(0.05 * (b[3] - b[0]).max(b[4] - b[1]));
            (min_x, max_x, min_y, max_y) = (b[0] - pad, b[3] + pad, b[1] - pad, b[4] + pad);
            (min_z, max_z) = (b[2].min(0.0), b[5].max(0.0));
        }
        self.center = [(min_x + max_x) / 2.0, (min_y + max_y) / 2.0, (min_z + max_z) / 2.0];
        let (mut sx0, mut sx1, mut sy0, mut sy1) = (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY);
        for x in [min_x, max_x] {
            for y in [min_y, max_y] {
                for z in [min_z, max_z] {
                    let (px, py) = self.rot(x, y, z);
                    sx0 = sx0.min(px);
                    sx1 = sx1.max(px);
                    sy0 = sy0.min(py);
                    sy1 = sy1.max(py);
                }
            }
        }
        let (w, h) = (if size.x > 1.0 { size.x } else { 600.0 }, if size.y > 1.0 { size.y } else { 400.0 });
        let s = 0.88 * (w / (sx1 - sx0).max(1.0)).min(h / (sy1 - sy0).max(1.0));
        if s.is_finite() && s > 0.0 {
            self.scale = s;
            self.pan = vec2(-((sx0 + sx1) / 2.0) * s, ((sy0 + sy1) / 2.0) * s);
        }
    }
}

/// Rasterweite in mm wie gridStep() (simscene.rs): erste Stufe mit mindestens 18 Punkten Abstand
pub fn grid_step(px_per_mm: f32) -> f32 {
    [1.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0].into_iter().find(|st| st * px_per_mm >= 18.0).unwrap_or(1000.0)
}

/// Welche Bewegung liegt am Punkt (Punkte in der Fläche)? Nächstes Stück im Bildschirm-Abstand; bei Gleichstand gewinnt
/// der Schnitt. Ohne Eilgänge zählen nur Schnitte – wie pick() in simView.ts
pub fn pick(p: &Program, pr: &Proj, at: Pos2, show_rapids: bool) -> Option<usize> {
    let n = p.x0.len().min(p.kind.len());
    let mut best: Option<usize> = None;
    let mut best_d = PICK_PX * PICK_PX;
    for i in 0..n {
        let cut = p.kind[i] == MOVE_CUT;
        if !show_rapids && !cut {
            continue;
        }
        let a = pr.at([p.x0[i], p.y0[i], p.z0[i]]);
        let b = pr.at([p.x1[i], p.y1[i], p.z1[i]]);
        let d = b - a;
        let l2 = d.length_sq();
        let u = if l2 > 1e-9 { ((at - a).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let e = a + d * u - at;
        let dist = e.length_sq();
        if dist < best_d || (dist == best_d && best.is_some_and(|k| cut && p.kind[k] != MOVE_CUT)) {
            best_d = dist;
            best = Some(i);
        }
    }
    best
}

/// Was in diesem Bild zu zeigen ist
pub struct Scene {
    /// aktuelle Bewegung; None = noch nicht gestartet (alles kräftig, kein Werkzeug)
    pub cur: Option<usize>,
    /// Lage des Werkzeugs (mm)
    pub tool: [f32; 3],
    /// hervorgehobene G-Code-Zeile (0-basiert)
    pub hi_line: Option<u32>,
    /// Material statt der Bahnen (simmatview.rs)
    pub material: Option<Arc<crate::simmatview::Mesh>>,
    /// Drehachse mit Material: das Teil dreht sich mit (Spin)
    pub spin: Option<Spin>,
    /// Maschine und Werkzeug in der Material-Ansicht (simrig.rs; nur auf der Grafikkarte)
    pub rig: Vec<(Arc<crate::mesh3d::GpuMesh>, Vec<crate::mesh3d::Style>)>,
}

/// Drehachse in der Materialansicht (simmat.rs): Bezugsradius, Lage und beim eckigen Teil der Winkel der Bewegung
#[derive(Clone, Copy, Debug)]
pub struct Spin {
    pub r: f32,
    pub along_y: bool,
    /// eckiges Teil: Winkel (rad) an der aktuellen Stelle; rund = None (die Arbeitsstelle kommt nach oben)
    pub theta: Option<f32>,
}

impl Spin {
    /// Winkel, um den das Teil gedreht wird, damit die Arbeitsstelle (Werkzeug bei `tool`) oben liegt (simmat.rs)
    pub fn angle(&self, tool: [f32; 3]) -> f32 {
        match self.theta {
            Some(t) => t,
            None => {
                let q = if self.along_y { -tool[0] } else { tool[1] };
                q.atan2(tool[2] + self.r)
            }
        }
    }

    /// Punkt (Welt) um die Achse drehen wie das Teil: quer q, Höhe über der Achse zr → (q cos s − zr sin s, q sin s + zr cos s)
    pub fn turn(&self, s: f32, p: [f32; 3]) -> [f32; 3] {
        let q = if self.along_y { -p[0] } else { p[1] };
        let zr = p[2] + self.r;
        let (cs, sn) = (s.cos(), s.sin());
        let (q2, z2) = (q * cs - zr * sn, q * sn + zr * cs);
        if self.along_y {
            [-q2, p[1], z2 - self.r]
        } else {
            [p[0], q2, z2 - self.r]
        }
    }

    /// Richtung (ohne Achsen-Versatz) zurückdrehen: Blickrichtung im Teil
    fn back(&self, s: f32, v: [f32; 3]) -> [f32; 3] {
        let q = if self.along_y { -v[0] } else { v[1] };
        let (cs, sn) = (s.cos(), s.sin());
        let (q2, z2) = (q * cs + v[2] * sn, -q * sn + v[2] * cs);
        if self.along_y {
            [-q2, v[1], z2]
        } else {
            [v[0], q2, z2]
        }
    }
}

/// Klick in die Ansicht
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Click {
    None,
    /// daneben (keine Bahn in der Nähe)
    Miss,
    Move(usize),
    /// Messen: Klick an dieser Stelle (Punkte in der Fläche, 0,0 = oben links)
    At(Pos2),
}

pub struct View3d {
    pub cam: Cam,
    /// zuletzt gewählte Ansicht (wird gespeichert)
    pub preset: Preset,
    pub show_rapids: bool,
    fit_pending: bool,
    prog: Option<Arc<Program>>,
    version: u64,
    /// Bett in mm
    bed: [f32; 2],
    /// Nummer der Ansicht für das Material auf der Grafikkarte (mesh3d.rs)
    gid: u64,
    /// Rohteil (x0 y0 z0 x1 y1 z1): wird beim Einpassen mit eingerechnet (fit in simView.ts)
    stock: Option<[f64; 6]>,
    /// Messen: Klick gibt die Stelle zurück statt eine Bahn zu wählen
    pub measuring: bool,
    /// Mauszeiger über der Fläche (Punkte in der Fläche) im letzten Bild
    pub hover: Option<Pos2>,
    /// Größe der Fläche im letzten Bild
    pub size: Vec2,
}

impl Drop for View3d {
    fn drop(&mut self) {
        crate::mesh3d::forget(self.gid);
    }
}

/// Zoom der Test-Bilder (pagelook.rs): Faktor, Lage der neuen Mitte als Anteil der Fläche
pub fn look_zoom() -> Option<[f32; 3]> {
    static Z: std::sync::OnceLock<Option<[f32; 3]>> = std::sync::OnceLock::new();
    *Z.get_or_init(|| {
        let v: Vec<f32> = std::env::var("CNC_NATIVE_ZOOM").ok()?.split(',').filter_map(|x| x.parse().ok()).collect();
        <[f32; 3]>::try_from(v).ok()
    })
}

fn rgba(c: Color32) -> [f32; 4] {
    [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, 1.0]
}

impl View3d {
    pub fn new(preset: Preset, show_rapids: bool) -> Self {
        View3d {
            cam: Cam::new(preset),
            preset,
            show_rapids,
            fit_pending: true,
            prog: None,
            version: 0,
            bed: [300.0, 300.0],
            gid: crate::mesh3d::new_id(),
            stock: None,
            measuring: false,
            hover: None,
            size: Vec2::ZERO,
        }
    }

    /// neues Programm (oder keins): einmal hochladen, Ansicht einpassen
    pub fn set_program(&mut self, p: Option<Arc<Program>>) {
        self.prog = p;
        self.version += 1;
        self.fit_pending = true;
        self.stock = None;
    }

    /// Rohteil des Programms; beim ersten Mal (neues Programm) wird neu eingepasst
    pub fn set_stock(&mut self, b: Option<[f64; 6]>) {
        if self.stock.is_none() && b.is_some() {
            self.fit_pending = true;
        }
        self.stock = b;
    }

    pub fn set_bed(&mut self, bed_mm: [f64; 2]) {
        self.bed = [bed_mm[0] as f32, bed_mm[1] as f32];
    }

    pub fn set_preset(&mut self, p: Preset) {
        self.preset = p;
        (self.cam.yaw, self.cam.pitch) = p.angles();
        self.fit_pending = true;
    }

    pub fn fit(&mut self) {
        self.fit_pending = true;
    }

    fn bounds(&self) -> Option<[f64; 6]> {
        let b = self.prog.as_ref().filter(|p| !p.x0.is_empty()).map(|p| p.bounds);
        match (b, self.stock) {
            (Some(b), Some(s)) => Some(std::array::from_fn(|k| if k < 3 { b[k].min(s[k]) } else { b[k].max(s[k]) })),
            (b, s) => b.or(s),
        }
    }

    /// Fläche mit Maus-Bedienung und Bild; gibt einen Klick auf eine Bahn zurück
    pub fn ui(&mut self, ui: &mut egui::Ui, sc: &Scene) -> Click {
        let (r, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let size = r.size();
        if self.fit_pending && size.x > 10.0 && size.y > 10.0 {
            let b = self.bounds();
            self.cam.fit(size, b, self.bed);
            self.fit_pending = false;
            // nur zum Ansehen: `CNC_NATIVE_ZOOM=4,0.2,-0.1` = 4-fach, Mitte um 20 % der Breite nach rechts und 10 % nach oben
            if let Some([k, fx, fy]) = look_zoom() {
                self.cam.pan = (self.cam.pan - vec2(fx * size.x, fy * size.y)) * k;
                self.cam.scale *= k;
            }
        }
        // drehen / verschieben
        if resp.dragged() {
            let d = resp.drag_delta();
            let shift = ui.input(|i| i.modifiers.shift);
            if shift || resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) {
                self.cam.pan += d;
            } else if resp.dragged_by(egui::PointerButton::Primary) {
                self.cam.yaw -= d.x * 0.008;
                self.cam.pitch = (self.cam.pitch - d.y * 0.008).clamp(0.0, FRAC_PI_2);
            }
        }
        // Zoom um den Mauszeiger (Rad oder zwei Finger)
        if let Some(c) = resp.hover_pos() {
            let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
            let mut f = zoom;
            if zoom == 1.0 && scroll.y != 0.0 {
                f = (scroll.y * 0.0025).exp();
            }
            if f != 1.0 {
                let new = (self.cam.scale * f).clamp(1e-4, 1e5);
                let k = new / self.cam.scale;
                let rel = c - r.min - size / 2.0 - self.cam.pan;
                self.cam.pan -= rel * (k - 1.0);
                self.cam.scale = new;
            }
            let icon = if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab };
            ui.ctx().set_cursor_icon(icon);
        }
        let pr = self.cam.proj(size);
        let mut click = Click::None;
        self.size = size;
        self.hover = resp.hover_pos().map(|p| (p - r.min).to_pos2());
        if self.measuring && resp.hovered() && !resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if resp.clicked() && self.measuring {
            click = resp.interact_pointer_pos().map_or(Click::None, |pos| Click::At((pos - r.min).to_pos2()));
        } else if resp.clicked() {
            if let (Some(pos), Some(p)) = (resp.interact_pointer_pos(), self.prog.as_deref()) {
                click = match pick(p, &pr, (pos - r.min).to_pos2(), self.show_rapids) {
                    Some(i) => Click::Move(i),
                    None => Click::Miss,
                };
            } else {
                click = Click::Miss;
            }
        }
        self.paint(ui, r, &pr, sc);
        // Würfel zum Drehen; das neue Bild kommt gleich danach
        let now = (self.cam.yaw, self.cam.pitch);
        if let Some(a) = crate::viewcube::show(ui, r, r.right_top() + vec2(-8.0, 8.0), now, (0.0, FRAC_PI_2), resp.dragged()) {
            (self.cam.yaw, self.cam.pitch) = a;
            ui.ctx().request_repaint();
        }
        click
    }

    fn paint(&self, ui: &egui::Ui, r: Rect, pr: &Proj, sc: &Scene) {
        let p = ui.painter_at(r);
        let at = |q: [f32; 3]| pr.at(q) + r.min.to_vec2();
        // Drehachse mit Material: Teil, Bahn und Werkzeug drehen sich mit (Werkzeug bleibt über der Arbeitsstelle)
        let spin = sc.spin.filter(|_| sc.material.is_some()).map(|sp| (sp, sp.angle(sc.tool)));
        let xf = |q: [f32; 3]| match spin {
            Some((sp, a)) => sp.turn(a, q),
            None => q,
        };
        let at_m = |q: [f32; 3]| at(xf(q));
        p.rect_filled(r, 0.0, BG);
        // ---- unten: Bett mit Raster, Achsen am Nullpunkt ----
        let [bw, bh] = self.bed;
        let step = grid_step(self.cam.scale);
        if bw / step + bh / step <= GRID_MAX {
            let st = Stroke::new(1.0, Color32::from_white_alpha(13));
            let mut x = 0.0;
            while x <= bw + 1e-3 {
                p.line_segment([at([x, 0.0, 0.0]), at([x, bh, 0.0])], st);
                x += step;
            }
            let mut y = 0.0;
            while y <= bh + 1e-3 {
                p.line_segment([at([0.0, y, 0.0]), at([bw, y, 0.0])], st);
                y += step;
            }
        }
        let edge = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 77, 77, 179));
        let corners = [at([0.0, 0.0, 0.0]), at([bw, 0.0, 0.0]), at([bw, bh, 0.0]), at([0.0, bh, 0.0])];
        for k in 0..4 {
            p.line_segment([corners[k], corners[(k + 1) % 4]], edge);
        }
        let ax = 10f32.max(step * 2.0);
        let axes = || {
            for (k, col) in crate::viewcube::AXIS_COLORS.into_iter().enumerate() {
                let mut d = [0.0; 3];
                d[k] = ax;
                let (o, tip) = (at([0.0; 3]), at(d));
                p.line_segment([o, tip], Stroke::new(2.0, col));
                // Buchstabe hinter der Spitze, nur wenn der Strich auf dem Bildschirm lang genug ist
                let v = tip - o;
                if v.length() > 8.0 {
                    p.text(tip + v / v.length() * 8.0, egui::Align2::CENTER_CENTER, ["X", "Y", "Z"][k], crate::theme::font(12.0, crate::theme::W::Bold), col);
                }
            }
        };
        // mit Material liegen sie darüber: Platte und Maschine deckten sie sonst zu, und nur einzelne Buchstaben blieben stehen
        if sc.material.is_none() {
            axes();
        }
        let Some(prog) = self.prog.as_ref().filter(|p| !p.x0.is_empty()) else { return };
        let n = prog.x0.len();
        // ---- die Bahnen: auf der Grafikkarte ----
        let ppp = ui.ctx().pixels_per_point();
        let size = r.size();
        let cur = sc.cur.map_or(n, |c| c.min(n)) as u32;
        let mut colors = [[0.0f32; 4]; 8];
        for (k, c) in DEPTH_COLORS.iter().enumerate() {
            colors[k] = rgba(*c);
        }
        let u = Uniforms {
            canvas: [size.x * ppp, size.y * ppp],
            origin: [(size.x / 2.0 + self.cam.pan.x) * ppp, (size.y / 2.0 + self.cam.pan.y) * ppp],
            center: [self.cam.center[0], self.cam.center[1], self.cam.center[2], 0.0],
            rot: [self.cam.yaw.cos(), self.cam.yaw.sin(), self.cam.pitch.cos(), self.cam.pitch.sin()],
            scale: self.cam.scale * ppp,
            ppp,
            _unused: 0,
            flags: u32::from(sc.cur.is_some()) | if self.show_rapids { 2 } else { 0 },
            zr: [prog.cut_min_z as f32, prog.cut_max_z as f32],
            _pad: [0.0; 2],
            colors,
            rapid: rgba(RAPID_COLOR),
            travel: rgba(TRAVEL_COLOR),
        };
        let n32 = n.min(u32::MAX as usize) as u32;
        let ranges = if sc.cur.is_some() { [(cur, n32), (0, cur)] } else { [(0, 0), (0, n32)] };
        if let Some(m) = &sc.material {
            // Material statt der Bahnen: von hinten nach vorn (Tiefe wie project() in simmat.rs)
            let (cy, sy, cp, sp) = (self.cam.yaw.cos(), self.cam.yaw.sin(), self.cam.pitch.cos(), self.cam.pitch.sin());
            let c = self.cam.center;
            let depth = |q: [f32; 3]| {
                let q = xf(q);
                let (dx, dy, dz) = (q[0] - c[0], q[1] - c[1], q[2] - c[2]);
                dz * cp - (dx * sy + dy * cy) * sp
            };
            let view = [-sp * sy, -sp * cy, cp];
            let view = spin.map_or(view, |(s2, a)| s2.back(a, view));
            match m.gpu() {
                // Grafikkarte: Tiefenpuffer, Farbe × Maserung des Materials, das Teil dreht sich über die Matrix mit
                Some((g, st, b)) => {
                    let model = crate::matlook::affine(xf);
                    // Tiefenbereich: Material und Maschine (Portal, Spindel)
                    let mut bb = *b;
                    if !sc.rig.is_empty() {
                        bb = [bb[0].min(0.0), bb[1].min(0.0), bb[2] - 30.0, bb[3].max(self.bed[0] as f64), bb[4].max(self.bed[1] as f64), bb[5] + 200.0];
                    }
                    let f = crate::mesh3d::Frame { cam: &self.cam, bounds: Some(bb), model, eye: view };
                    let mut items = vec![(g.clone(), st.to_vec())];
                    items.extend(sc.rig.iter().cloned());
                    crate::mesh3d::paint_many(&p, r, self.gid, &items, &f);
                }
                None => m.paint(&p, &at_m, view, &depth, r),
            }
            axes();
        } else {
            p.add(egui_wgpu::Callback::new_paint_callback(r, Paint { prog: Some(prog.clone()), version: self.version, u, ranges }));
        }
        // ---- oben: halb gefahrene Bewegung, gewählte Zeile, Werkzeug ----
        if let Some(i) = sc.cur.filter(|&i| i < n) {
            let col = if prog.kind[i] == MOVE_CUT { Color32::WHITE } else { RAPID_COLOR };
            p.line_segment([at_m([prog.x0[i], prog.y0[i], prog.z0[i]]), at_m(sc.tool)], Stroke::new(2.0, col));
        }
        if let Some(line) = sc.hi_line {
            let lo = prog.line.partition_point(|&l| l < line);
            if lo < n && prog.line[lo] == line {
                let st = Stroke::new(4.0, HILITE_COLOR);
                let mut i = lo;
                while i < n && prog.line[i] == line && i - lo < HILITE_MAX {
                    p.line_segment([at_m([prog.x0[i], prog.y0[i], prog.z0[i]]), at_m([prog.x1[i], prog.y1[i], prog.z1[i]])], st);
                    i += 1;
                }
                p.circle_filled(at_m([prog.x0[lo], prog.y0[lo], prog.z0[lo]]), 3.5, HILITE_COLOR);
            }
        }
        let rig_drawn = !sc.rig.is_empty() && sc.material.as_ref().is_some_and(|m| m.gpu().is_some());
        if sc.cur.is_some() && !rig_drawn {
            let [tx, ty, tz] = xf(sc.tool);
            let len = 8f32.max(25.0 / self.cam.scale.max(0.2));
            let s = at([tx, ty, tz]);
            p.line_segment([s, at([tx, ty, tz + len])], Stroke::new(3.0, Color32::from_white_alpha(217)));
            p.circle_filled(s, 5.0, Color32::from_rgb(0xff, 0x4d, 0x4d));
            p.circle_stroke(s, 5.0, Stroke::new(1.5, BG));
            // Schatten auf dem Bett (Hilfe für die Tiefe)
            if self.cam.pitch > 0.05 {
                p.extend(egui::Shape::dashed_line(&[s, at([tx, ty, 0.0])], Stroke::new(1.0, Color32::from_white_alpha(64)), 2.0, 3.0));
            }
        }
    }
}

/// Legende unten links (wie .sim-legend): Schnitt (drei Tiefenfarben), Eilgang, Leerfahrt
pub fn legend(ui: &egui::Ui, r: Rect, cut: &str, rapid: &str, travel: &str) {
    let p = ui.painter_at(r);
    let f = theme::font(9.4, theme::W::Regular);
    let items: [(&str, u8); 3] = [(cut, 0), (rapid, 1), (travel, 2)];
    let gal: Vec<_> = items.iter().map(|(t, _)| p.layout_no_wrap(t.to_string(), f.clone(), theme::MUTED)).collect();
    let sw = [3.0 * 12.0 + 3.0, 19.0, 19.0];
    let w: f32 = gal.iter().zip(sw).map(|(g, s)| s + g.size().x).sum::<f32>() + 14.0 * 2.0 + 16.0;
    let h = 22.0;
    let box_r = Rect::from_min_size(pos2(r.min.x + 12.0, r.max.y - 10.0 - h), vec2(w.min(r.width() - 24.0), h));
    if box_r.width() < 40.0 {
        return;
    }
    p.rect_filled(box_r, 6.0, Color32::from_rgba_unmultiplied(14, 14, 18, 204));
    let clip = p.with_clip_rect(box_r);
    let cy = box_r.center().y;
    let mut x = box_r.min.x + 8.0;
    for ((_, kind), g) in items.iter().zip(gal) {
        match kind {
            0 => {
                for c in [DEPTH_COLORS[0], DEPTH_COLORS[3], DEPTH_COLORS[7]] {
                    clip.rect_filled(Rect::from_min_size(pos2(x, cy - 2.0), vec2(10.0, 4.0)), 2.0, c);
                    x += 12.0;
                }
                x += 3.0;
            }
            k => {
                let col = if *k == 1 { RAPID_COLOR } else { TRAVEL_COLOR };
                clip.extend(egui::Shape::dashed_line(&[pos2(x, cy), pos2(x + 16.0, cy)], Stroke::new(2.0, col), 4.0, 3.0));
                x += 19.0;
            }
        }
        let gw = g.size().x;
        clip.galley(pos2(x, cy - g.size().y / 2.0), g, theme::MUTED);
        x += gw + 14.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gcodesim;

    #[test]
    fn rotary_part_turns_the_work_spot_to_the_top() {
        // rund: das Werkzeug an der Seite des Teils (R 20, 3 mm tief) kommt nach oben, 3 mm unter die Oberkante
        for along_y in [false, true] {
            let sp = Spin { r: 20.0, along_y, theta: None };
            let a = 0.6f32;
            let (q, z) = (17.0 * a.sin(), 17.0 * a.cos() - 20.0);
            let tool = if along_y { [-q, 30.0, z] } else { [30.0, q, z] };
            let s = sp.angle(tool);
            assert!((s - a).abs() < 1e-5);
            let t = sp.turn(s, tool);
            let lat = if along_y { t[0] } else { t[1] };
            assert!(lat.abs() < 1e-4 && (t[2] + 3.0).abs() < 1e-4 && (if along_y { t[1] } else { t[0] } - 30.0).abs() < 1e-6);
            // Blickrichtung zurückgedreht und wieder vorwärts = dieselbe
            let v = [0.3, -0.4, 0.866];
            let b = sp.back(s, v);
            let f = sp.turn(s, [b[0], b[1], b[2] - 20.0]);
            assert!((f[0] - v[0]).abs() < 1e-5 && (f[1] - v[1]).abs() < 1e-5 && (f[2] + 20.0 - v[2]).abs() < 1e-5);
        }
        // eckig: fester Winkel der Bewegung
        assert_eq!(Spin { r: 10.0, along_y: false, theta: Some(1.25) }.angle([0.0, 5.0, 0.0]), 1.25);
    }

    #[test]
    fn layouts_match_the_shader() {
        // p0 (3 × f32), p1 (3 × f32), Art (u32), Tiefe (f32)
        assert_eq!(std::mem::size_of::<Inst>(), 32);
        // so liegt die Struktur U im Shader (vec4 auf 16 Byte ausgerichtet, Farben ab Byte 80)
        assert_eq!(std::mem::size_of::<Uniforms>(), 240);
        assert_eq!(std::mem::offset_of!(Uniforms, zr), 64);
        assert_eq!(std::mem::offset_of!(Uniforms, colors), 80);
        assert_eq!(std::mem::offset_of!(Uniforms, travel), 224);
    }

    #[test]
    fn shader_is_valid_wgsl() {
        // sonst bricht das Programm erst beim Start auf der Grafikkarte ab
        use eframe::egui_wgpu::wgpu::naga;
        let m = naga::front::wgsl::parse_str(SHADER).unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::default()).validate(&m).unwrap_or_else(|e| panic!("{e:?}"));
    }

    #[test]
    fn views_like_the_app() {
        assert_eq!(Preset::Top.angles(), (0.0, 0.0));
        assert_eq!(Preset::Front.angles(), (0.0, FRAC_PI_2));
        assert_eq!(Preset::Iso.angles(), (-0.6, 0.95));
        for p in Preset::ALL {
            assert_eq!(Preset::from_key(p.key()), Some(p));
        }
        assert_eq!(Preset::from_key("side"), None);
        // von oben: X nach rechts, Y nach oben; von vorne: Z nach oben
        let mut c = Cam::new(Preset::Top);
        c.center = [0.0; 3];
        c.scale = 2.0;
        let pr = c.proj(vec2(100.0, 100.0));
        assert_eq!(pr.at([10.0, 0.0, 0.0]), pos2(70.0, 50.0));
        assert_eq!(pr.at([0.0, 10.0, 0.0]), pos2(50.0, 30.0));
        let mut f = Cam::new(Preset::Front);
        f.center = [0.0; 3];
        let pf = f.proj(vec2(100.0, 100.0));
        let q = pf.at([0.0, 0.0, 10.0]);
        assert!((q.x - 50.0).abs() < 1e-4 && (q.y - 40.0).abs() < 1e-4);
    }

    #[test]
    fn fit_puts_the_paths_in_the_middle() {
        let p = gcodesim::parse("G0 X0 Y0\nG1 X100 Y50 F1000\n", &Default::default());
        let mut c = Cam::new(Preset::Top);
        let size = vec2(800.0, 600.0);
        c.fit(size, Some(p.bounds), [300.0, 300.0]);
        let pr = c.proj(size);
        let a = pr.at([0.0, 0.0, 0.0]);
        let b = pr.at([100.0, 50.0, 0.0]);
        let mid = (a.to_vec2() + b.to_vec2()) / 2.0;
        assert!((mid.x - 400.0).abs() < 0.5 && (mid.y - 300.0).abs() < 0.5, "{mid:?}");
        // alles im Bild, 12 % Rand
        assert!(a.x > 0.0 && b.x < 800.0 && b.y > 0.0 && a.y < 600.0);
        // ohne Programm: das ganze Bett
        let mut e = Cam::new(Preset::Top);
        e.fit(size, None, [300.0, 200.0]);
        let pe = e.proj(size);
        let (o, t) = (pe.at([0.0, 0.0, 0.0]), pe.at([300.0, 200.0, 0.0]));
        assert!(o.x >= 0.0 && t.x <= 800.0 && t.y >= 0.0 && o.y <= 600.0);
        assert!(((o.x + t.x) / 2.0 - 400.0).abs() < 0.5);
    }

    #[test]
    fn grid_like_the_app() {
        assert_eq!(grid_step(4.0), 5.0);
        assert_eq!(grid_step(20.0), 1.0);
        assert_eq!(grid_step(0.001), 1000.0);
    }

    #[test]
    fn picking_prefers_cuts_and_skips_hidden_rapids() {
        // Eilgang und Schnitt liegen übereinander: der Schnitt gewinnt
        let p = gcodesim::parse("G0 X50 Y0\nM3 S1000\nG1 X0 Y0 F500\nG0 X0 Y40\n", &Default::default());
        let mut c = Cam::new(Preset::Top);
        c.center = [25.0, 20.0, 0.0];
        c.scale = 4.0;
        let size = vec2(400.0, 300.0);
        let pr = c.proj(size);
        let on_line = pr.at([25.0, 0.0, 0.0]);
        let hit = pick(&p, &pr, on_line, true).unwrap();
        assert_eq!(p.kind[hit], MOVE_CUT);
        // nur am Eilgang nach oben: mit Eilgängen getroffen, ohne nicht
        let up = pr.at([0.0, 30.0, 0.0]);
        assert!(pick(&p, &pr, up, true).is_some_and(|i| p.kind[i] != MOVE_CUT));
        assert_eq!(pick(&p, &pr, up, false), None);
        // weit daneben
        assert_eq!(pick(&p, &pr, pos2(2.0, 2.0), true), None);
    }

    #[test]
    fn upload_takes_every_move_once_with_its_depth() {
        let p = gcodesim::parse("G0 Z5\nG1 Z-2 F100\nG1 X10\n", &Default::default());
        let v = instances(&p, 0, usize::MAX);
        assert_eq!(v.len(), p.x0.len());
        let last = v.last().unwrap();
        assert_eq!((last.p1[0], last.depth), (10.0, -2.0));
        assert_eq!(instances(&p, 0, 1).len(), 1);
        // in Stücken geht keine Bewegung verloren und keine kommt doppelt
        let parts: Vec<Inst> = (0..).map(|k| instances(&p, k * 2, 2)).take_while(|c| !c.is_empty()).flatten().collect();
        assert_eq!(bytemuck::cast_slice::<Inst, u8>(&parts), bytemuck::cast_slice::<Inst, u8>(&v));
        assert_eq!((part(3, 9, 0, 4), part(3, 9, 4, 4), part(3, 9, 8, 4), part(3, 9, 12, 4)), (Some((3, 4)), Some((0, 4)), Some((0, 1)), None));
    }
}
