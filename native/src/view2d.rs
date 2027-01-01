//! 2D-ANSICHT AUF DER GRAFIKKARTE (wgpu): Jedes Linienstück liegt einmal im Speicher der Grafikkarte (Anfang, Ende,
//! Farbe); bei jedem Bild ändern sich nur Zoom und Verschiebung. Der Shader macht aus jedem Stück ein schmales Viereck mit
//! weicher Kante – wie die WebGL2-Ansicht der App (View2d in src-ui/lib.rs: Welt-Pixel, Y nach oben, Bett-Höhe oben).
//! Bett, Raster und Rahmen zeichnet egui selbst (wenige Linien).
use crate::linelook::Fills;
use crate::project::Seg;
use crate::theme;
use eframe::egui::{self, Pos2, Rect, Sense, Stroke, Vec2};
use eframe::egui_wgpu::{self, wgpu};
use std::sync::Arc;

/// Linienbreite in Bildschirm-Punkten
const LINE_W: f32 = 1.2;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Inst {
    a: [f32; 2],
    b: [f32; 2],
    rgba: [u8; 4],
    /// eigene Breite (Materialansicht): Welt-Pixel und Mindestbreite in Bildschirm-Punkten; 0 = Standardbreite
    w: [f32; 2],
}

/// Linie irgendwo im Raum (mm, z nach oben), nur schräg: der Grund der Fräsungen im Entwurf in 3D (design3d.rs)
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Deep {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub rgba: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    canvas: [f32; 2],
    off: [f32; 2],
    scale: f32,
    bed_h: f32,
    width: f32,
    /// Bildschirm-Pixel je Punkt
    ppp: f32,
    /// 1 = schräg (Entwurf in 3D, design3d.rs): Punkte über die Matrix `m` (mm, Spalten wie WebGL), sonst scale/off
    persp: f32,
    /// Füllung: die Matrix beginnt bei 48 Bytes (16er-Grenze wie in WGSL)
    pad: [f32; 3],
    m: [[f32; 4]; 4],
}

const SHADER: &str = r#"
struct U { canvas: vec2<f32>, off: vec2<f32>, scale: f32, bedh: f32, width: f32, ppp: f32, persp: f32, p0: f32, p1: f32, p2: f32, m: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: U;
struct VOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) col: vec4<f32>,
  @location(1) side: f32,
  @location(2) hw: f32,
};
// z = 0: Punkt liegt hinter der Kamera (nur schräg)
fn scr(p: vec2<f32>) -> vec3<f32> {
  if (u.persp > 0.5) {
    let c = u.m * vec4<f32>(p.x * 0.5, p.y * 0.5, 0.0, 1.0);
    if (c.w < 1e-3) { return vec3<f32>(0.0, 0.0, 0.0); }
    let n = c.xy / c.w;
    return vec3<f32>((n.x + 1.0) * 0.5 * u.canvas.x, (1.0 - n.y) * 0.5 * u.canvas.y, 1.0);
  }
  return vec3<f32>(p.x * u.scale + u.off.x, (u.bedh - p.y) * u.scale + u.off.y, 1.0);
}
@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) p0: vec2<f32>, @location(1) p1: vec2<f32>, @location(2) col: vec4<f32>, @location(3) w: vec2<f32>) -> VOut {
  let q0 = scr(p0);
  let q1 = scr(p1);
  if (q0.z < 0.5 || q1.z < 0.5) { return nothing(); }
  return strip(vi, q0.xy, q1.xy, col, w);
}
fn nothing() -> VOut {
  var z: VOut;
  z.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
  z.col = vec4<f32>(0.0, 0.0, 0.0, 0.0);
  z.side = 0.0;
  z.hw = 0.0;
  return z;
}
// Linie im Raum: was hinter der Kamera liegt, wird abgeschnitten
@vertex
fn vs_deep(@builtin(vertex_index) vi: u32, @location(0) p0: vec3<f32>, @location(1) p1: vec3<f32>, @location(2) col: vec4<f32>) -> VOut {
  let near = 0.5;
  var c0 = u.m * vec4<f32>(p0, 1.0);
  var c1 = u.m * vec4<f32>(p1, 1.0);
  if (c0.w < near && c1.w < near) { return nothing(); }
  if (c0.w < near) { c0 = mix(c0, c1, (near - c0.w) / (c1.w - c0.w)); }
  if (c1.w < near) { c1 = mix(c1, c0, (near - c1.w) / (c0.w - c1.w)); }
  let n0 = c0.xy / c0.w;
  let n1 = c1.xy / c1.w;
  let s0 = vec2<f32>((n0.x + 1.0) * 0.5 * u.canvas.x, (1.0 - n0.y) * 0.5 * u.canvas.y);
  let s1 = vec2<f32>((n1.x + 1.0) * 0.5 * u.canvas.x, (1.0 - n1.y) * 0.5 * u.canvas.y);
  return strip(vi, s0, s1, col, vec2<f32>(0.0, 0.0));
}
// ein schmales Viereck mit weicher Kante zwischen zwei Punkten des Bildschirms
fn strip(vi: u32, s0: vec2<f32>, s1: vec2<f32>, col: vec4<f32>, w: vec2<f32>) -> VOut {
  let d = s1 - s0;
  let l = length(d);
  var t = vec2<f32>(1.0, 0.0);
  if (l > 1e-6) { t = d / l; }
  let n = vec2<f32>(-t.y, t.x);
  var width = u.width;
  if (w.x > 0.0) { width = max(w.x * u.scale, w.y * u.ppp); }
  let hw = width * 0.5;
  let e = hw + 1.0;
  var along = array<f32, 6>(0.0, 1.0, 0.0, 0.0, 1.0, 1.0);
  var side = array<f32, 6>(-1.0, -1.0, 1.0, 1.0, -1.0, 1.0);
  let a = along[vi];
  let sd = side[vi];
  // Kappe an beiden Enden, damit Ecken geschlossen sind. Durchscheinend läge sie doppelt: ein blasser Kreis bestünde aus Punkten
  let cap = select(hw, 0.0, col.a < 0.99 && w.x <= 0.0);
  let p = mix(s0, s1, a) + n * sd * e + t * (a * 2.0 - 1.0) * cap;
  var o: VOut;
  o.pos = vec4<f32>(p.x / u.canvas.x * 2.0 - 1.0, 1.0 - p.y / u.canvas.y * 2.0, 0.0, 1.0);
  o.col = col;
  o.side = sd * e;
  o.hw = hw;
  return o;
}
struct FOut { @builtin(position) pos: vec4<f32>, @location(0) col: vec4<f32> };
// Füllung, 1. Schritt: Dreiecke nur in die Schablone (jede Überdeckung dreht um: gerade/ungerade)
@vertex
fn vs_fan(@location(0) p: vec2<f32>) -> FOut {
  var o: FOut;
  o.col = vec4<f32>(0.0, 0.0, 0.0, 0.0);
  if (u.persp > 0.5) {
    let c = u.m * vec4<f32>(p.x * 0.5, p.y * 0.5, 0.0, 1.0);
    o.pos = vec4<f32>(c.xy, 0.0, c.w);
    return o;
  }
  let s = scr(p).xy;
  o.pos = vec4<f32>(s.x / u.canvas.x * 2.0 - 1.0, 1.0 - s.y / u.canvas.y * 2.0, 0.0, 1.0);
  return o;
}
// 2. Schritt: ganze Fläche in der Farbe der Ebene, wo die Schablone steht
@vertex
fn vs_cover(@builtin(vertex_index) vi: u32, @location(0) col: vec4<f32>) -> FOut {
  var o: FOut;
  o.pos = vec4<f32>(f32(vi & 1u) * 2.0 - 1.0, f32(vi >> 1u) * 2.0 - 1.0, 0.0, 1.0);
  o.col = vec4<f32>(col.rgb * col.a, col.a);
  return o;
}
@fragment
fn fs_flat(i: FOut) -> @location(0) vec4<f32> { return i.col; }
@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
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
    inst: Option<wgpu::Buffer>,
    count: u32,
    version: u64,
    /// Linien der anderen Betten
    oinst: Option<wgpu::Buffer>,
    ocount: u32,
    oversion: u64,
    /// Linien der Auswahl
    sinst: Option<wgpu::Buffer>,
    scount: u32,
    sversion: u64,
    /// Linien in der Tiefe (Entwurf in 3D)
    deep_pipe: wgpu::RenderPipeline,
    deep: Option<wgpu::Buffer>,
    dversion: u64,
    /// Füllung der Laser-Ebenen: Dreiecke, Farben je Ebene (Zahl der Punkte je Ebene kommt mit dem Bild)
    fan_pipe: wgpu::RenderPipeline,
    cover_pipe: wgpu::RenderPipeline,
    fan: Option<wgpu::Buffer>,
    cover: Option<wgpu::Buffer>,
    fversion: u64,
}

/// beim Start einmal: Shader und Puffer anlegen
pub fn init(rs: &egui_wgpu::RenderState) {
    let device = &rs.device;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("view2d"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("view2d"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("view2d"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
    let attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4, 3 => Float32x2];
    let deep_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4];
    let strips = |vs: &str, size: usize, attributes: &[wgpu::VertexAttribute]| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("view2d"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout { array_stride: size as u64, step_mode: wgpu::VertexStepMode::Instance, attributes })],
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
    let pipeline = strips("vs", std::mem::size_of::<Inst>(), &attrs);
    let deep_pipe = strips("vs_deep", std::mem::size_of::<Deep>(), &deep_attrs);
    // Füllung gerade/ungerade über die Schablone (wie View2d in src-ui/lib.rs): erst umdrehen, dann färben und löschen
    let flat = |label: &str, vs: &str, buf: wgpu::VertexBufferLayout<'_>, topo: wgpu::PrimitiveTopology, face: wgpu::StencilFaceState, mask: wgpu::ColorWrites| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[Some(buf)] },
            primitive: wgpu::PrimitiveState { topology: topo, ..Default::default() },
            depth_stencil: crate::gpu::stencil(face),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_flat"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: rs.target_format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: mask })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let face = |compare, pass_op| wgpu::StencilFaceState { compare, fail_op: wgpu::StencilOperation::Keep, depth_fail_op: wgpu::StencilOperation::Keep, pass_op };
    let fan_attrs = wgpu::vertex_attr_array![0 => Float32x2];
    let fan_buf = wgpu::VertexBufferLayout { array_stride: 8, step_mode: wgpu::VertexStepMode::Vertex, attributes: &fan_attrs };
    let fan_pipe = flat("view2d fan", "vs_fan", fan_buf, wgpu::PrimitiveTopology::TriangleList, face(wgpu::CompareFunction::Always, wgpu::StencilOperation::Invert), wgpu::ColorWrites::empty());
    let cover_attrs = wgpu::vertex_attr_array![0 => Unorm8x4];
    let cover_buf = wgpu::VertexBufferLayout { array_stride: 4, step_mode: wgpu::VertexStepMode::Instance, attributes: &cover_attrs };
    let cover_pipe = flat("view2d cover", "vs_cover", cover_buf, wgpu::PrimitiveTopology::TriangleStrip, face(wgpu::CompareFunction::NotEqual, wgpu::StencilOperation::Zero), wgpu::ColorWrites::ALL);
    let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("view2d uniforms"),
        size: std::mem::size_of::<Uniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("view2d"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
    });
    rs.renderer.write().callback_resources.insert(Gpu { pipeline, ubuf, bind, inst: None, count: 0, version: u64::MAX, oinst: None, ocount: 0, oversion: u64::MAX, sinst: None, scount: 0, sversion: u64::MAX, deep_pipe, deep: None, dversion: u64::MAX, fan_pipe, cover_pipe, fan: None, cover: None, fversion: u64::MAX });
}

/// Ein Bild: neue Linien (nur wenn sich die Zeichnung geändert hat) und die Lage
struct Paint {
    lines: Arc<Vec<Inst>>,
    version: u64,
    /// Linien der anderen Betten (bedgrid.rs; im Entwurf in 3D keine), unter den eigenen gezeichnet
    others: Option<(Arc<Vec<Inst>>, u64)>,
    /// Füllung der Laser-Ebenen unter allen Linien
    fills: (Arc<Fills>, u64),
    u: Uniforms,
}

/// neuen Puffer anlegen und füllen (leer = keiner)
fn upload<T: bytemuck::Pod>(device: &wgpu::Device, queue: &wgpu::Queue, lines: &[T]) -> Option<wgpu::Buffer> {
    (!lines.is_empty()).then(|| {
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view2d lines"),
            size: std::mem::size_of_val(lines) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buf, 0, bytemuck::cast_slice(lines));
        buf
    })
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
            // Zeichnung geändert: alles einmal hochladen
            g.inst = upload(device, queue, &self.lines);
            g.count = self.lines.len() as u32;
            g.version = self.version;
        }
        // andere Betten: nur wenn sich dort etwas geändert hat
        if let Some((o, v)) = &self.others {
            if g.oversion != *v {
                g.oinst = upload(device, queue, o);
                g.ocount = o.len() as u32;
                g.oversion = *v;
            }
        }
        let (f, v) = &self.fills;
        if g.fversion != *v {
            g.fan = upload(device, queue, &f.pts);
            g.cover = upload(device, queue, &f.groups.iter().map(|x| x.1).collect::<Vec<_>>());
            g.fversion = *v;
        }
        queue.write_buffer(&g.ubuf, 0, bytemuck::bytes_of(&self.u));
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        let Some(g) = res.get::<Gpu>() else { return };
        pass.set_bind_group(0, &g.bind, &[]);
        if let (Some(fan), Some(cover)) = (&g.fan, &g.cover) {
            pass.set_stencil_reference(0);
            let mut at = 0;
            for (i, (n, _)) in (0u32..).zip(&self.fills.0.groups) {
                pass.set_pipeline(&g.fan_pipe);
                pass.set_vertex_buffer(0, fan.slice(..));
                pass.draw(at..at + n, 0..1);
                at += n;
                pass.set_pipeline(&g.cover_pipe);
                pass.set_vertex_buffer(0, cover.slice(..));
                pass.draw(0..4, i..i + 1);
            }
        }
        pass.set_pipeline(&g.pipeline);
        if let (Some(_), Some(o)) = (&self.others, &g.oinst) {
            pass.set_vertex_buffer(0, o.slice(..));
            pass.draw(0..6, 0..g.ocount);
        }
        let Some(inst) = &g.inst else { return };
        pass.set_vertex_buffer(0, inst.slice(..));
        pass.draw(0..6, 0..g.count);
    }
}

/// Die Auswahl über allem: eigene Linien, dieselbe Lage wie die Zeichnung (die Lage hat `Paint` schon geschrieben)
struct PaintSel {
    lines: Arc<Vec<Inst>>,
    version: u64,
}
impl egui_wgpu::CallbackTrait for PaintSel {
    fn prepare(&self, device: &wgpu::Device, queue: &wgpu::Queue, _sd: &egui_wgpu::ScreenDescriptor, _enc: &mut wgpu::CommandEncoder, res: &mut egui_wgpu::CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let Some(g) = res.get_mut::<Gpu>() else { return Vec::new() };
        if g.sversion != self.version {
            g.sinst = upload(device, queue, &self.lines);
            g.scount = self.lines.len() as u32;
            g.sversion = self.version;
        }
        Vec::new()
    }
    fn paint(&self, _info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        let Some(g) = res.get::<Gpu>() else { return };
        let Some(inst) = &g.sinst else { return };
        pass.set_bind_group(0, &g.bind, &[]);
        pass.set_pipeline(&g.pipeline);
        pass.set_vertex_buffer(0, inst.slice(..));
        pass.draw(0..6, 0..g.scount);
    }
}

/// Linien in der Tiefe unter der Zeichnung; die Lage schreibt `Paint` im selben Bild (`paint_lines` mit Matrix)
struct PaintDeep {
    lines: Arc<Vec<Deep>>,
    version: u64,
}
impl egui_wgpu::CallbackTrait for PaintDeep {
    fn prepare(&self, device: &wgpu::Device, queue: &wgpu::Queue, _sd: &egui_wgpu::ScreenDescriptor, _enc: &mut wgpu::CommandEncoder, res: &mut egui_wgpu::CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let Some(g) = res.get_mut::<Gpu>() else { return Vec::new() };
        if g.dversion != self.version {
            g.deep = upload(device, queue, &self.lines);
            g.dversion = self.version;
        }
        Vec::new()
    }
    fn paint(&self, _info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        let Some(g) = res.get::<Gpu>() else { return };
        let Some(inst) = &g.deep else { return };
        pass.set_bind_group(0, &g.bind, &[]);
        pass.set_pipeline(&g.deep_pipe);
        pass.set_vertex_buffer(0, inst.slice(..));
        pass.draw(0..6, 0..self.lines.len() as u32);
    }
}
pub(crate) fn paint_deep(p: &egui::Painter, r: Rect, lines: &Arc<Vec<Deep>>, version: u64) {
    if !lines.is_empty() {
        p.add(egui_wgpu::Callback::new_paint_callback(r, PaintDeep { lines: lines.clone(), version }));
    }
}

/// Lage der Ansicht: Bildschirm-Punkt = Welt-Pixel × scale + off (Y gespiegelt um die Bett-Höhe)
pub struct View {
    pub scale: f32,
    pub off: Vec2,
    /// beim nächsten Bild das ganze Bett zeigen
    pub fit: bool,
    lines: Arc<Vec<Inst>>,
    version: u64,
    /// Linien der Auswahl (shell.rs setzt sie, wenn sich Auswahl oder Formen ändern)
    sel: Arc<Vec<Inst>>,
    sel_version: u64,
    /// Bett in Welt-Pixeln
    pub(crate) bed: [f32; 2],
    /// Mauszeiger in mm (für die Statuszeile)
    pub cursor_mm: Option<[f32; 2]>,
    /// Fläche des letzten Bilds
    pub rect: Rect,
    /// Bilder unter den Linien (imgview.rs, vor jedem Bild gesetzt)
    pub images: Vec<crate::imgview::Draw>,
    /// Sperrzonen (project::keep_zones, bei jeder neuen Zeichnung gesetzt): leicht rot gefüllt, rot gestrichelt
    pub zones: Vec<crate::project::Zone>,
    /// Kamerabild unter der Zeichnung (camunder.rs, vor jedem Bild gesetzt): Textur fürs ganze Bett und Deckkraft
    pub camera: Option<(egui::TextureId, f32)>,
    /// Materialansicht (matview.rs): Oberflächen-Kachel je Stufe (Textur, Breite; vor jedem Bild gesetzt, leer = aus)
    /// und die Füllungen (Brandfläche, Tasche) in Welt-Pixeln (bei jeder neuen Zeichnung gesetzt)
    pub mat_tiles: Vec<(egui::TextureId, usize)>,
    pub mat_fills: Vec<crate::matview::Fill>,
    /// Entwurf in 3D (design3d.rs): an = dieselbe Zeichnung schräg; to_screen/to_world rechnen dann über die Kamera
    pub d3: Option<Box<crate::design3d::D3>>,
    /// die anderen Betten des Projekts blass daneben (bedgrid.rs): Linien, Flächen, Merker für den Zwischenspeicher
    others: Arc<Vec<Inst>>,
    others_version: u64,
    /// Füllung der Laser-Ebenen (linelook.rs)
    fills: Arc<Fills>,
    fills_version: u64,
    pub(crate) grid: crate::bedgrid::GridCache,
    /// „Alles zeigen“: diese Fläche (Welt-Pixel x0, y0, x1, y1) statt nur des Bettes, oben `fit_top` Punkte mehr Platz
    pub(crate) fit_box: Option<[f32; 4]>,
    pub(crate) fit_top: f32,
    /// Lineal am Rand (guides.rs): die Zahlen am Bett fallen weg
    pub(crate) rulers: bool,
}

/// Ein anderes Bett: Fläche in Welt-Pixeln (x0, y0, x1, y1), Füllung und Rand
#[derive(Clone, Debug, PartialEq)]
pub struct OtherBed {
    pub r: [f32; 4],
    pub fill: egui::Color32,
    pub edge: egui::Color32,
}

/// gestrichelter Umriss einer Sperrzone in Bildschirm-Punkten (Farbe, Breite, Striche wie Style::Keep der App)
pub fn zone_dashes(pts: &[Pos2]) -> Vec<egui::Shape> {
    let c = crate::project::KEEP_LINE;
    let st = Stroke::new(crate::project::KEEP_LINE_W, egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]));
    let [on, off] = crate::project::KEEP_DASH;
    egui::Shape::dashed_line(pts, st, on, off)
}

/// Raster-Abstände in mm (grid_steps in src-ui/lib.rs): fein ab 8 Punkten, grob ≥ 5 × fein und ≥ 50 Punkte
pub fn grid_steps(px_per_mm: f64) -> (f64, f64) {
    let steps = [0.1, 0.5, 1.0, 5.0, 10.0, 50.0, 100.0, 500.0];
    let minor = steps.iter().copied().find(|s| s * px_per_mm >= 8.0).unwrap_or(steps[7]);
    let major = steps.iter().copied().find(|&s| s >= minor * 5.0 && s * px_per_mm >= 50.0).unwrap_or(minor * 10.0);
    (minor, major)
}

/// Zahl wie dlg::fix: höchstens `d` Nachkommastellen, ohne Nullen am Ende
pub fn fix(v: f64, d: usize) -> String {
    let s = format!("{v:.d$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if s == "-0" { "0".into() } else { s }
}

impl View {
    /// ein Bild als Viereck mit Textur (passende Stufe zur Größe auf dem Bildschirm); lädt es noch: helle Fläche
    fn paint_image(&self, p: &egui::Painter, r: Rect, d: &crate::imgview::Draw, ppp: f32) {
        let s = |c: [f32; 2]| self.to_screen(r, c[0], c[1]);
        let (p0, p1, p3) = (s(d.corners[0]), s(d.corners[1]), s(d.corners[3]));
        // schräg (3D): die vierte Ecke selbst abbilden (in der Perspektive ist es kein Parallelogramm mehr)
        let c = d.corners;
        let tr = if self.d3.is_some() { s([c[3][0] + c[1][0] - c[0][0], c[3][1] + c[1][1] - c[0][1]]) } else { p3 + (p1 - p0) };
        let (tl, br, bl) = (p3, p1, p0);
        if d.levels.is_empty() {
            p.add(egui::Shape::convex_polygon(vec![tl, tr, br, bl], egui::Color32::from_rgba_unmultiplied(236, 222, 196, (64.0 * d.alpha) as u8), Stroke::NONE));
            return;
        }
        let widths: Vec<usize> = d.levels.iter().map(|l| l.1).collect();
        let lv = crate::imgview::pick_level(&widths, (tr - tl).length() * ppp);
        let mut m = egui::Mesh::with_texture(d.levels[lv].0);
        let color = egui::Color32::WHITE.gamma_multiply(d.alpha);
        for (pos, uv) in [(tl, [0.0, 0.0]), (tr, [1.0, 0.0]), (br, [1.0, 1.0]), (bl, [0.0, 1.0])] {
            m.vertices.push(egui::epaint::Vertex { pos, uv: Pos2::new(uv[0], uv[1]), color });
        }
        m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        p.add(egui::Shape::mesh(m));
    }

    /// Materialansicht: Oberfläche als Kachel im echten Maßstab (200 mm) übers Bett (draw_material_bed in src-ui/images.rs:
    /// Bild-Zeile 0 oben, v = −y / Kachel), dazu die Plattenkante 2 Punkte, 1 Punkt nach innen
    fn paint_material_bed(&self, p: &egui::Painter, r: Rect, bed: Rect, ppp: f32) {
        let vis = bed.intersect(r);
        if vis.is_positive() {
            let widths: Vec<usize> = self.mat_tiles.iter().map(|l| l.1).collect();
            let k = crate::matview::TILE_WORLD as f32;
            let lv = crate::imgview::pick_level(&widths, k * self.scale * ppp);
            let mut m = egui::Mesh::with_texture(self.mat_tiles[lv].0);
            for q in [vis.left_top(), vis.right_top(), vis.right_bottom(), vis.left_bottom()] {
                let w = self.to_world(r, q);
                let uv = Pos2::new(w[0] as f32 / k, -(w[1] as f32) / k);
                m.vertices.push(egui::epaint::Vertex { pos: q, uv, color: egui::Color32::WHITE });
            }
            m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
            p.add(egui::Shape::mesh(m));
        }
        p.rect_stroke(bed.shrink(1.0), 0.0, Stroke::new(2.0, egui::Color32::from_black_alpha(115)), egui::StrokeKind::Middle);
    }

    /// Füllung der Materialansicht (Dreiecke in Welt-Pixeln → Bildschirm)
    fn paint_mat_fill(&self, p: &egui::Painter, r: Rect, f: &crate::matview::Fill) {
        let c = f.rgba;
        let col = egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
        let mut m = egui::Mesh::default();
        for (i, q) in f.tris.iter().enumerate() {
            m.colored_vertex(self.to_screen(r, q[0], q[1]), col);
            m.indices.push(i as u32);
        }
        p.add(egui::Shape::mesh(m));
    }

    /// Füllung einer Sperrzone (Dreiecke in Welt-Pixeln → Bildschirm)
    fn paint_zone_fill(&self, p: &egui::Painter, r: Rect, z: &crate::project::Zone) {
        if z.tris.is_empty() {
            return;
        }
        let c = crate::project::KEEP_FILL;
        let col = egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
        let mut m = egui::Mesh::default();
        for (i, q) in z.tris.iter().enumerate() {
            m.colored_vertex(self.to_screen(r, q[0], q[1]), col);
            m.indices.push(i as u32);
        }
        p.add(egui::Shape::mesh(m));
    }

    pub fn new() -> Self {
        View { scale: 1.0, off: Vec2::ZERO, fit: true, lines: Arc::new(Vec::new()), version: 0, sel: Arc::new(Vec::new()), sel_version: 0, bed: [600.0, 600.0], cursor_mm: None, rect: Rect::NOTHING, images: Vec::new(), zones: Vec::new(), camera: None, mat_tiles: Vec::new(), mat_fills: Vec::new(), d3: None, others: Arc::new(Vec::new()), others_version: 0, fills: Arc::default(), fills_version: 0, grid: Default::default(), fit_box: None, fit_top: 0.0, rulers: false }
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// die Linien der Zeichnung auf der Grafikkarte; `persp` = Matrix der schrägen Ansicht (Entwurf in 3D)
    pub(crate) fn paint_lines(&self, p: &egui::Painter, r: Rect, ppp: f32, persp: Option<[[f32; 4]; 4]>) {
        let u = Uniforms {
            canvas: [r.width() * ppp, r.height() * ppp],
            off: [self.off.x * ppp, self.off.y * ppp],
            scale: self.scale * ppp,
            bed_h: self.bed[1],
            width: LINE_W * ppp,
            ppp,
            persp: if persp.is_some() { 1.0 } else { 0.0 },
            pad: [0.0; 3],
            m: persp.unwrap_or([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]),
        };
        // die anderen Betten nur in 2D (der 3D-Entwurf der App zeigt sie nicht)
        let others = persp.is_none().then(|| (self.others.clone(), self.others_version));
        p.add(egui_wgpu::Callback::new_paint_callback(r, Paint { lines: self.lines.clone(), version: self.version, others, fills: (self.fills.clone(), self.fills_version), u }));
    }

    /// Linien der Auswahl, `width` in Bildschirm-Punkten
    pub(crate) fn set_sel(&mut self, segs: &[Seg], width: f32) {
        self.sel = Arc::new(segs.iter().map(|s| Inst { a: s.a, b: s.b, rgba: s.rgba, w: [1e-9, width] }).collect());
        self.sel_version += 1;
    }
    /// zeichnet die Auswahl auf der Grafikkarte (nach `paint_lines` im selben Bild)
    pub(crate) fn paint_sel(&self, p: &egui::Painter, r: Rect) {
        if !self.sel.is_empty() {
            p.add(egui_wgpu::Callback::new_paint_callback(r, PaintSel { lines: self.sel.clone(), version: self.sel_version }));
        }
    }

    /// Füllung der Laser-Ebenen (leer = keine)
    pub(crate) fn set_fills(&mut self, f: Fills) {
        if *self.fills != f {
            self.fills = Arc::new(f);
            self.fills_version += 1;
        }
    }

    /// Linien der anderen Betten (Welt-Pixel, schon an ihre Stelle im Raster geschoben) – nur wenn sie sich änderten
    pub(crate) fn set_others(&mut self, segs: &[Seg]) {
        self.others = Arc::new(segs.iter().map(|s| Inst { a: s.a, b: s.b, rgba: s.rgba, w: [0.0; 2] }).collect());
        self.others_version += 1;
    }


    /// Bilder und Sperrzonen-Füllung unter den Linien (2D und schräg gleich: über to_screen)
    pub(crate) fn paint_under(&self, p: &egui::Painter, r: Rect, ppp: f32) {
        for d in &self.images {
            self.paint_image(p, r, d, ppp);
        }
        // Materialansicht: Brandflächen und Taschen unter den Linien
        for f in &self.mat_fills {
            self.paint_mat_fill(p, r, f);
        }
        for z in &self.zones {
            self.paint_zone_fill(p, r, z);
        }
    }

    /// gestrichelter Umriss der Sperrzonen über den Linien
    pub(crate) fn paint_zone_lines(&self, p: &egui::Painter, r: Rect) {
        for z in &self.zones {
            for l in &z.lines {
                let pts: Vec<Pos2> = l.iter().map(|q| self.to_screen(r, q[0], q[1])).collect();
                p.extend(zone_dashes(&pts));
            }
        }
    }

    /// neue Zeichnung (bed in mm)
    pub fn set(&mut self, segs: &[Seg], bed_mm: [f64; 2], fit: bool) {
        self.set_wide(segs, &[], bed_mm, fit);
    }

    /// neue Zeichnung mit eigener Breite je Stück (Materialansicht: [Welt-Pixel, Mindestbreite in Punkten]; fehlt = Standard)
    pub fn set_wide(&mut self, segs: &[Seg], widths: &[[f32; 2]], bed_mm: [f64; 2], fit: bool) {
        self.lines = Arc::new(segs.iter().enumerate().map(|(i, s)| Inst { a: s.a, b: s.b, rgba: s.rgba, w: widths.get(i).copied().unwrap_or([0.0; 2]) }).collect());
        self.version += 1;
        self.bed = [(bed_mm[0] * crate::project::MM_TO_PX) as f32, (bed_mm[1] * crate::project::MM_TO_PX) as f32];
        self.fit |= fit;
    }

    pub fn segments(&self) -> usize {
        self.lines.len()
    }

    /// Welt-Pixel → Bildschirm
    pub fn to_screen(&self, r: Rect, x: f32, y: f32) -> Pos2 {
        if let Some(d) = &self.d3 {
            return d.screen(r, x as f64 / crate::project::MM_TO_PX, y as f64 / crate::project::MM_TO_PX, 0.0);
        }
        Pos2::new(r.min.x + x * self.scale + self.off.x, r.min.y + (self.bed[1] - y) * self.scale + self.off.y)
    }

    /// Bildschirm → Welt-Pixel
    pub fn to_world(&self, r: Rect, p: Pos2) -> [f64; 2] {
        if let Some(d) = &self.d3 {
            let w = d.plane(r, p);
            return [w.0 * crate::project::MM_TO_PX, w.1 * crate::project::MM_TO_PX];
        }
        let w = (p - r.min - self.off) / self.scale;
        [w.x as f64, (self.bed[1] - w.y) as f64]
    }

    /// ganzes Bett zeigen; Platz lassen für die Lineal-Zahlen (links, unten) und die Statuszeile (unten)
    /// Mit `fit_box` (mehrere Betten, Formen außerhalb) diese Fläche statt des Bettes, wie zoom_fit der App
    pub(crate) fn fit_to(&mut self, r: Rect) {
        let (left, right, top, bottom) = (46.0, 24.0, 22.0 + self.fit_top + if self.rulers { 10.0 } else { 0.0 }, 54.0);
        let (w, h) = ((r.width() - left - right).max(40.0), (r.height() - top - bottom).max(40.0));
        let [x0, y0, x1, y1] = self.fit_box.unwrap_or([0.0, 0.0, self.bed[0], self.bed[1]]);
        let (bw, bh) = (x1 - x0, y1 - y0);
        let s = (w / bw).min(h / bh);
        if s.is_finite() && s > 0.0 {
            self.scale = s;
            self.off = Vec2::new(left + (w - bw * s) / 2.0 - x0 * s, top + (h - bh * s) / 2.0 - (self.bed[1] - y1) * s);
        }
    }

    /// eine Stelle (mm) in die Mitte holen, rundherum etwa `mm` Millimeter zeigen
    pub(crate) fn look_at(&mut self, at: [f64; 2], mm: f64) {
        let k = crate::project::MM_TO_PX;
        let r = self.rect.size();
        if self.d3.is_some() || !(r.x > 50.0 && r.y > 50.0) || !at.iter().all(|v| v.is_finite()) {
            return;
        }
        self.scale = r.x.min(r.y) / (mm.max(1.0) * k) as f32;
        self.off = r / 2.0 - Vec2::new((at[0] * k) as f32, self.bed[1] - (at[1] * k) as f32) * self.scale;
        self.fit = false;
    }

    /// Zeichenfläche: Mausrad/zwei Finger zoomen um den Mauszeiger; Ziehen verschiebt die Ansicht, wenn `pan`
    /// (Hand-Werkzeug) oder mit der mittleren Taste. Gibt die Antwort für Auswählen und Zeichnen zurück.
    pub fn ui(&mut self, ui: &mut egui::Ui, pan: bool) -> egui::Response {
        if self.d3.is_some() {
            return crate::design3d::ui(self, ui, pan);
        }
        let (r, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.rect = r;
        if self.fit {
            self.fit_to(r);
            self.fit = false;
        }
        let middle = ui.input(|i| i.pointer.middle_down());
        if resp.dragged() && (pan || middle) {
            self.off += resp.drag_delta();
        }
        let hover = resp.hover_pos();
        if let Some(c) = hover {
            let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
            let mut f = zoom;
            if zoom == 1.0 && scroll.y != 0.0 {
                f = (scroll.y * 0.0025).exp();
            } else if zoom == 1.0 && scroll.x != 0.0 {
                self.off.x += scroll.x;
            }
            if f != 1.0 {
                let new = (self.scale * f).clamp(0.01, 400.0);
                let k = new / self.scale;
                let rel = c - r.min;
                self.off = rel - (rel - self.off) * k;
                self.scale = new;
            }
            let w = self.to_world(r, c);
            self.cursor_mm = Some([(w[0] / 2.0) as f32, (w[1] / 2.0) as f32]);
        } else {
            self.cursor_mm = None;
        }

        let p = ui.painter_at(r);
        p.rect_filled(r, 5, theme::CANVAS_BG);
        // die anderen Betten: Fläche und Rand (ihre Formen zeichnet die Grafikkarte mit den Linien)
        for o in &self.grid.beds {
            let q = Rect::from_two_pos(self.to_screen(r, o.r[0], o.r[1]), self.to_screen(r, o.r[2], o.r[3]));
            p.rect_filled(q.intersect(r), 0.0, o.fill);
            p.rect_stroke(q, 0.0, Stroke::new(1.2, o.edge), egui::StrokeKind::Middle);
        }
        let b0 = self.to_screen(r, 0.0, self.bed[1]);
        let b1 = self.to_screen(r, self.bed[0], 0.0);
        let bed = Rect::from_min_max(b0, b1);
        let ppp = ui.ctx().pixels_per_point();
        if !self.mat_tiles.is_empty() {
            // Materialansicht: Oberfläche statt Raster, Kamerabild, Bett-Rand und Lineal (wie die App)
            self.paint_material_bed(&p, r, bed, ppp);
        } else {
            p.rect_filled(bed.intersect(r), 0.0, theme::CANVAS_BED);
            // Kamerabild ins Bett-Rechteck, unter Raster und Zeichnung (draw_camera in src-ui/images.rs; Bild-Zeile 0 = hinten)
            if let Some((tex, a)) = self.camera {
                let tint = egui::Color32::from_white_alpha((a.clamp(0.0, 1.0) * 255.0).round() as u8);
                p.with_clip_rect(bed.intersect(r)).image(tex, bed, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
            }
            // Raster wie die App: Abstand passt sich dem Zoom an, nur im Bett
            let px_per_mm = (self.scale * 2.0) as f64;
            let (minor, major) = grid_steps(px_per_mm);
            let (bw, bh) = (self.bed[0] as f64 / 2.0, self.bed[1] as f64 / 2.0);
            let vis = |a: f32, b: f32, max: f64| -> (f64, f64) { ((a as f64).max(0.0), (b as f64).min(max)) };
            let wx = vis(((r.min.x - bed.min.x) / px_per_mm as f32).max(0.0), (r.max.x - bed.min.x) / px_per_mm as f32, bw);
            let wy = vis(((bed.max.y - r.max.y) / px_per_mm as f32).max(0.0), (bed.max.y - r.min.y) / px_per_mm as f32, bh);
            let clip = p.with_clip_rect(bed.intersect(r));
            for (step, col) in [(minor, theme::GRID_MINOR), (major, theme::GRID_MAJOR)] {
                let mut mm = (wx.0 / step).ceil() * step;
                while mm <= wx.1 + 1e-9 {
                    let sx = self.to_screen(r, (mm * 2.0) as f32, 0.0).x;
                    clip.line_segment([Pos2::new(sx, bed.min.y), Pos2::new(sx, bed.max.y)], Stroke::new(1.0, col));
                    mm += step;
                }
                let mut mm = (wy.0 / step).ceil() * step;
                while mm <= wy.1 + 1e-9 {
                    let sy = self.to_screen(r, 0.0, (mm * 2.0) as f32).y;
                    clip.line_segment([Pos2::new(bed.min.x, sy), Pos2::new(bed.max.x, sy)], Stroke::new(1.0, col));
                    mm += step;
                }
            }
            p.rect_stroke(bed, 0.0, Stroke::new(1.5, theme::BED_EDGE), egui::StrokeKind::Middle);
            // Lineal-Zahlen unten und links am Bett (wie die App: mittig unter der Linie bzw. rechtsbündig daneben)
            let f = theme::mono(9.5);
            let mut mm = (wx.0 / major).ceil() * major;
            while !self.rulers && mm <= wx.1 + 1e-9 {
                let sx = self.to_screen(r, (mm * 2.0) as f32, 0.0).x;
                p.text(Pos2::new(sx, bed.max.y + 6.0), egui::Align2::CENTER_TOP, fix(mm, 1), f.clone(), theme::LABEL);
                mm += major;
            }
            let mut mm = (wy.0 / major).ceil() * major;
            while !self.rulers && mm <= wy.1 + 1e-9 {
                let sy = self.to_screen(r, 0.0, (mm * 2.0) as f32).y;
                p.text(Pos2::new(bed.min.x - 6.0, sy), egui::Align2::RIGHT_CENTER, fix(mm, 1), f.clone(), theme::LABEL);
                mm += major;
            }
        }

        // Bilder unter den Linien (wie drawImageShape: Bildpunkt (u, v) liegt bei p0 + u·(p1 − p0) + v·(p3 − p0)),
        // Sperrzonen: Füllung unter den Linien (wie View2d: Style::Keep)
        let ppp = ui.ctx().pixels_per_point();
        self.paint_under(&p, r, ppp);
        // die Linien der Zeichnung: auf der Grafikkarte
        self.paint_lines(&p, r, ppp, None);
        // Sperrzonen: gestrichelter Umriss darüber (Striche in Bildschirm-Punkten, wie die App)
        self.paint_zone_lines(&p, r);
        // Nullpunkt-Marke (das rote Fadenkreuz ist die Maschine, headmark.rs)
        let o = self.to_screen(r, 0.0, 0.0);
        if r.contains(o) {
            crate::headmark::zero_mark(&p, o);
        }
        resp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_is_valid_wgsl() {
        // sonst bricht das Programm erst beim Start auf der Grafikkarte ab
        use eframe::egui_wgpu::wgpu::naga;
        let m = naga::front::wgsl::parse_str(SHADER).unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::default()).validate(&m).unwrap_or_else(|e| panic!("{e:?}"));
    }

    #[test]
    fn instance_layout_matches_the_shader() {
        // a (2 × f32), b (2 × f32), Farbe (4 × u8), Breite (2 × f32) – so liest der Shader die Stücke
        assert_eq!(std::mem::size_of::<Inst>(), 28);
        assert_eq!(std::mem::size_of::<Uniforms>(), 112);
    }

    /// gestrichelter Umriss: rot #ff4d4d, 1,5 Punkte, 6 an / 4 aus (ein 30 Punkte langes Stück = 3 Striche)
    #[test]
    fn keep_out_dashes_like_the_app() {
        let d = zone_dashes(&[Pos2::new(0.0, 0.0), Pos2::new(30.0, 0.0)]);
        assert_eq!(d.len(), 3);
        for (i, s) in d.iter().enumerate() {
            let egui::Shape::LineSegment { points, stroke } = s else { panic!("{s:?}") };
            assert_eq!((points[0].x, points[1].x), (i as f32 * 10.0, i as f32 * 10.0 + 6.0));
            assert_eq!((stroke.width, stroke.color), (1.5, egui::Color32::from_rgb(0xff, 0x4d, 0x4d)));
        }
    }

    #[test]
    fn line_shader_compiles() {
        use wgpu::naga;
        let m = naga::front::wgsl::parse_str(SHADER).unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&m).unwrap_or_else(|e| panic!("{e:?}"));
    }

    #[test]
    fn grid_and_labels_like_the_app() {
        // 2 Punkte je mm: fein 5 mm (10 Punkte), grob 50 mm (100 Punkte)
        assert_eq!(grid_steps(2.0), (5.0, 50.0));
        assert_eq!(grid_steps(10.0), (1.0, 5.0));
        assert_eq!((fix(50.0, 1), fix(2.5, 1), fix(-0.04, 1)), ("50".to_string(), "2.5".to_string(), "0".to_string()));
    }

    #[test]
    fn fit_shows_the_whole_bed_and_screen_matches_the_app() {
        let mut v = View::new();
        v.set(&[], [300.0, 200.0], true);
        let r = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(700.0, 500.0));
        v.fit_to(r);
        // Bett 600 × 400 Welt-Pixel, Platz 700 × 500 ohne Ränder (46 + 24, 22 + 54) = 630 × 424 → Breite begrenzt
        assert!((v.scale - 630.0 / 600.0).abs() < 1e-5);
        let a = v.to_screen(r, 0.0, 0.0);
        let b = v.to_screen(r, 600.0, 400.0);
        // Nullpunkt unten links, ganzes Bett innerhalb der Ränder, unten Platz für Zahlen und Statuszeile
        assert!(a.y > b.y && a.x < b.x);
        assert!((a.x - (r.min.x + 46.0)).abs() < 1e-3 && (b.x - (r.max.x - 24.0)).abs() < 1e-3);
        assert!(b.y >= r.min.y + 22.0 - 1e-3 && a.y <= r.max.y - 54.0 + 1e-3);
        let w = v.to_world(r, b);
        assert!((w[0] - 600.0).abs() < 1e-3 && (w[1] - 400.0).abs() < 1e-3);
    }
}
