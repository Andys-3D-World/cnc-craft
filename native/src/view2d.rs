//! 2D-ANSICHT AUF DER GRAFIKKARTE (wgpu): Jedes Linienstück liegt einmal im Speicher der Grafikkarte (Anfang, Ende,
//! Farbe); bei jedem Bild ändern sich nur Zoom und Verschiebung. Der Shader macht aus jedem Stück ein schmales Viereck mit
//! weicher Kante – wie die WebGL2-Ansicht der App (View2d in src-ui/lib.rs: Welt-Pixel, Y nach oben, Bett-Höhe oben).
//! Bett, Raster und Rahmen zeichnet egui selbst (wenige Linien).
use crate::project::Seg;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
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
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    canvas: [f32; 2],
    off: [f32; 2],
    scale: f32,
    bed_h: f32,
    width: f32,
    _pad: f32,
}

const SHADER: &str = r#"
struct U { canvas: vec2<f32>, off: vec2<f32>, scale: f32, bedh: f32, width: f32, pad: f32 };
@group(0) @binding(0) var<uniform> u: U;
struct VOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) col: vec4<f32>,
  @location(1) side: f32,
  @location(2) hw: f32,
};
fn scr(p: vec2<f32>) -> vec2<f32> { return vec2<f32>(p.x * u.scale + u.off.x, (u.bedh - p.y) * u.scale + u.off.y); }
@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) p0: vec2<f32>, @location(1) p1: vec2<f32>, @location(2) col: vec4<f32>) -> VOut {
  let s0 = scr(p0);
  let s1 = scr(p1);
  let d = s1 - s0;
  let l = length(d);
  var t = vec2<f32>(1.0, 0.0);
  if (l > 1e-6) { t = d / l; }
  let n = vec2<f32>(-t.y, t.x);
  let hw = u.width * 0.5;
  let e = hw + 1.0;
  var along = array<f32, 6>(0.0, 1.0, 0.0, 0.0, 1.0, 1.0);
  var side = array<f32, 6>(-1.0, -1.0, 1.0, 1.0, -1.0, 1.0);
  let a = along[vi];
  let sd = side[vi];
  let p = mix(s0, s1, a) + n * sd * e + t * (a * 2.0 - 1.0) * hw;
  var o: VOut;
  o.pos = vec4<f32>(p.x / u.canvas.x * 2.0 - 1.0, 1.0 - p.y / u.canvas.y * 2.0, 0.0, 1.0);
  o.col = col;
  o.side = sd * e;
  o.hw = hw;
  return o;
}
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
    let attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4];
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("view2d"),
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
        depth_stencil: None,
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
    rs.renderer.write().callback_resources.insert(Gpu { pipeline, ubuf, bind, inst: None, count: 0, version: u64::MAX });
}

/// Ein Bild: neue Linien (nur wenn sich die Zeichnung geändert hat) und die Lage
struct Paint {
    lines: Arc<Vec<Inst>>,
    version: u64,
    u: Uniforms,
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
            g.inst = (!self.lines.is_empty()).then(|| {
                let buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("view2d lines"),
                    size: (self.lines.len() * std::mem::size_of::<Inst>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                queue.write_buffer(&buf, 0, bytemuck::cast_slice(&self.lines));
                buf
            });
            g.count = self.lines.len() as u32;
            g.version = self.version;
        }
        queue.write_buffer(&g.ubuf, 0, bytemuck::bytes_of(&self.u));
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        let Some(g) = res.get::<Gpu>() else { return };
        let Some(inst) = &g.inst else { return };
        pass.set_pipeline(&g.pipeline);
        pass.set_bind_group(0, &g.bind, &[]);
        pass.set_vertex_buffer(0, inst.slice(..));
        pass.draw(0..6, 0..g.count);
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
    /// Bett in Welt-Pixeln
    bed: [f32; 2],
    /// Mauszeiger in mm (für die Statuszeile)
    pub cursor_mm: Option<[f32; 2]>,
}

impl View {
    pub fn new() -> Self {
        View { scale: 1.0, off: Vec2::ZERO, fit: true, lines: Arc::new(Vec::new()), version: 0, bed: [600.0, 600.0], cursor_mm: None }
    }

    /// neue Zeichnung (bed in mm)
    pub fn set(&mut self, segs: &[Seg], bed_mm: [f64; 2], fit: bool) {
        self.lines = Arc::new(segs.iter().map(|s| Inst { a: s.a, b: s.b, rgba: s.rgba }).collect());
        self.version += 1;
        self.bed = [(bed_mm[0] * crate::project::MM_TO_PX) as f32, (bed_mm[1] * crate::project::MM_TO_PX) as f32];
        self.fit |= fit;
    }

    pub fn segments(&self) -> usize {
        self.lines.len()
    }

    fn to_screen(&self, r: Rect, x: f32, y: f32) -> Pos2 {
        Pos2::new(r.min.x + x * self.scale + self.off.x, r.min.y + (self.bed[1] - y) * self.scale + self.off.y)
    }

    fn fit_to(&mut self, r: Rect) {
        let s = (r.width() / self.bed[0]).min(r.height() / self.bed[1]) * 0.92;
        if s.is_finite() && s > 0.0 {
            self.scale = s;
            self.off = Vec2::new((r.width() - self.bed[0] * s) / 2.0, (r.height() - self.bed[1] * s) / 2.0);
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let (r, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if self.fit {
            self.fit_to(r);
            self.fit = false;
        }
        // Verschieben: ziehen (jede Maustaste); Zoomen: Mausrad oder zwei Finger, um den Mauszeiger
        if resp.dragged() {
            self.off += resp.drag_delta();
        }
        if resp.double_clicked() {
            self.fit_to(r);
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
            let w = (c - r.min - self.off) / self.scale;
            self.cursor_mm = Some([w.x / 2.0, (self.bed[1] - w.y) / 2.0]);
        } else {
            self.cursor_mm = None;
        }

        let p = ui.painter_at(r);
        p.rect_filled(r, 0.0, Color32::from_rgb(0x14, 0x16, 0x1c));
        let b0 = self.to_screen(r, 0.0, self.bed[1]);
        let b1 = self.to_screen(r, self.bed[0], 0.0);
        let bed = Rect::from_min_max(b0, b1);
        p.rect_filled(bed, 0.0, Color32::from_rgb(0x1b, 0x1e, 0x26));
        // Raster: 10 mm, jede 5. Linie kräftiger; zu dicht (unter 6 Punkte) → nur die kräftigen bzw. keine
        for (step_mm, col) in [(10.0f32, Color32::from_rgb(0x26, 0x2a, 0x34)), (50.0, Color32::from_rgb(0x33, 0x38, 0x45))] {
            let step = step_mm * 2.0;
            if step * self.scale < 6.0 {
                continue;
            }
            let mut x = 0.0;
            while x <= self.bed[0] + 0.01 {
                let sx = self.to_screen(r, x, 0.0).x;
                if sx >= r.min.x && sx <= r.max.x {
                    p.line_segment([Pos2::new(sx, bed.min.y), Pos2::new(sx, bed.max.y)], Stroke::new(1.0, col));
                }
                x += step;
            }
            let mut y = 0.0;
            while y <= self.bed[1] + 0.01 {
                let sy = self.to_screen(r, 0.0, y).y;
                if sy >= r.min.y && sy <= r.max.y {
                    p.line_segment([Pos2::new(bed.min.x, sy), Pos2::new(bed.max.x, sy)], Stroke::new(1.0, col));
                }
                y += step;
            }
        }
        p.rect_stroke(bed, 0.0, Stroke::new(1.5, Color32::from_rgb(0xd0, 0x40, 0x40)), egui::StrokeKind::Middle);

        // die Linien der Zeichnung: auf der Grafikkarte
        let ppp = ui.ctx().pixels_per_point();
        let u = Uniforms {
            canvas: [r.width() * ppp, r.height() * ppp],
            off: [self.off.x * ppp, self.off.y * ppp],
            scale: self.scale * ppp,
            bed_h: self.bed[1],
            width: LINE_W * ppp,
            _pad: 0.0,
        };
        p.add(egui_wgpu::Callback::new_paint_callback(r, Paint { lines: self.lines.clone(), version: self.version, u }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_layout_matches_the_shader() {
        // a (2 × f32), b (2 × f32), Farbe (4 × u8) – so liest der Shader die Stücke
        assert_eq!(std::mem::size_of::<Inst>(), 20);
        assert_eq!(std::mem::size_of::<Uniforms>(), 32);
    }

    #[test]
    fn fit_shows_the_whole_bed_and_screen_matches_the_app() {
        let mut v = View::new();
        v.set(&[], [300.0, 200.0], true);
        let r = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(700.0, 500.0));
        v.fit_to(r);
        // Bett 600 × 400 Welt-Pixel, Platz 700 × 500 → durch die Breite begrenzt, 8 % Rand
        assert!((v.scale - 700.0 / 600.0 * 0.92).abs() < 1e-5);
        let a = v.to_screen(r, 0.0, 0.0);
        let b = v.to_screen(r, 600.0, 400.0);
        // Nullpunkt unten links, Mitte des Betts in der Mitte
        assert!(a.y > b.y && a.x < b.x);
        assert!((((a.x + b.x) / 2.0) - r.center().x).abs() < 1e-3 && (((a.y + b.y) / 2.0) - r.center().y).abs() < 1e-3);
    }
}
