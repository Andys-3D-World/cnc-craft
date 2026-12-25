//! KLEINER 3D-BETRACHTER für Dreiecksnetze im Probestück (wie Viewer3D / viewer3d.rs der App, nur Anzeige):
//! Netze in eigener Farbe, beidseitig beleuchtet wie der Shader der App (0.42 + 0.62·|n·Licht|), dazu Linien (z. B. die
//! Schnittebene). Kamera aus sim3d.rs (drehen um die Mitte, neigen, Zoom um den Mauszeiger, Verschieben mit rechts
//! oder Umschalt), Doppelklick = wieder einpassen. Gezeichnet auf der Grafikkarte mit Tiefenpuffer und dem Aussehen des
//! Materials (mesh3d.rs, Netze mit `look`); geht die Grafikkarte nicht, mit egui von hinten nach vorn sortiert.
use crate::matlook::{self, Look};
use crate::mesh3d;
use crate::sim3d::{Cam, Preset};
use eframe::egui::{self, Color32, Rect, Sense, Stroke, Vec2};
use std::f32::consts::PI;
use std::sync::Arc;

pub type V = [f64; 3];
pub type T = [V; 3];

/// Licht wie uLight im Betrachter der App (schräg von vorn oben)
const LIGHT: [f64; 3] = [-0.35, -0.45, 0.82];
/// so viele Dreiecke werden höchstens beidseitig gezeichnet (darüber nur die Vorderseiten)
const BOTH_MAX: usize = 120_000;

/// ein Netz: Dreiecke, Grundfarbe und (wenn es Material ist) sein Aussehen
pub struct Item<'a> {
    pub tris: &'a [T],
    pub color: [f32; 3],
    pub look: Option<Look>,
}

pub struct MeshView {
    pub cam: Cam,
    fit: bool,
    /// Nummer der Ansicht auf der Grafikkarte und das zuletzt hochgeladene Netz (Fingerabdruck)
    gid: u64,
    gpu: Option<Arc<mesh3d::GpuMesh>>,
    /// Rand der Netze zu diesem Fingerabdruck: nur bei einer Änderung neu messen
    rim: Option<(u64, Option<[f64; 6]>)>,
}

/// Fingerabdruck aller Punkte, der Farbe (sie steckt in den hochgeladenen Punkten) und der Maserung
fn key_of(items: &[Item]) -> u64 {
    items.iter().fold(0xcbf2_9ce4_8422_2325u64, |key, it| {
        let key = matlook::hash_tris(key, it.tris);
        let c = it.color.map(|v| v as f64);
        matlook::hash_tris(key, &[[[it.look.map_or(-1.0, |l| l.round as f64), c[0], c[1]], [c[2], 0.0, 0.0], [0.0; 3]]])
    })
}

impl Default for MeshView {
    fn default() -> Self {
        MeshView { cam: Cam::new(Preset::Iso), fit: true, gid: mesh3d::new_id(), gpu: None, rim: None }
    }
}

impl Drop for MeshView {
    fn drop(&mut self) {
        mesh3d::forget(self.gid);
    }
}

/// Rand aller Netze: x0 y0 z0 x1 y1 z1
pub fn bounds_of(items: &[Item]) -> Option<[f64; 6]> {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for it in items {
        for p in it.tris.iter().flatten() {
            for k in 0..3 {
                b[k] = b[k].min(p[k]);
                b[k + 3] = b[k + 3].max(p[k]);
            }
        }
    }
    b[0].is_finite().then_some(b)
}

fn unit(v: V) -> V {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-12 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn normal(t: &T) -> V {
    let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
    let v = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
    unit([u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]])
}

/// Farbe eines Dreiecks: beidseitig beleuchtet wie der Shader der App
pub fn shade(c: [f32; 3], n: V) -> Color32 {
    let l = unit(LIGHT);
    let d = (n[0] * l[0] + n[1] * l[1] + n[2] * l[2]).abs() as f32;
    let k = 0.42 + 0.62 * d;
    let f = |x: f32| ((x * k).clamp(0.0, 1.0) * 255.0) as u8;
    Color32::from_rgb(f(c[0]), f(c[1]), f(c[2]))
}

impl MeshView {
    /// Fläche mit Bild; Linien = Paare von Punkten mit Farbe
    pub fn ui(&mut self, ui: &mut egui::Ui, size: Vec2, items: &[Item], lines: &[(V, V, Color32)]) {
        self.ui_pick(ui, size, items, lines);
    }

    /// wie `ui`; ein Klick (ohne Ziehen) ins Bild gibt den Sehstrahl zurück: Anfang vor allem und Richtung in die Szene
    pub fn ui_pick(&mut self, ui: &mut egui::Ui, size: Vec2, items: &[Item], lines: &[(V, V, Color32)]) -> Option<(V, V)> {
        let (r, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let ray = if resp.clicked_by(egui::PointerButton::Primary) && !ui.input(|i| i.modifiers.shift) {
            resp.interact_pointer_pos().map(|q| self.ray(r, q))
        } else {
            None
        };
        let key = key_of(items);
        let b = match self.rim {
            Some((k, b)) if k == key => b,
            _ => bounds_of(items),
        };
        self.rim = Some((key, b));
        if resp.double_clicked() {
            self.fit = true;
        }
        // erst einpassen, wenn es etwas zu sehen gibt (das Ergebnis einer langen Rechnung kommt später)
        if self.fit && b.is_some() {
            self.cam.fit(r.size(), b, [0.0, 0.0]);
            if let Some([k, fx, fy]) = crate::sim3d::look_zoom() {
                self.cam.pan = (self.cam.pan - egui::vec2(fx * r.width(), fy * r.height())) * k;
                self.cam.scale *= k;
            }
            self.fit = false;
        }
        if resp.dragged() {
            let d = resp.drag_delta();
            let shift = ui.input(|i| i.modifiers.shift);
            if shift || resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) {
                self.cam.pan += d;
            } else {
                self.cam.yaw -= d.x * 0.008;
                self.cam.pitch = (self.cam.pitch - d.y * 0.008).clamp(0.0, PI);
            }
        }
        if let Some(c) = resp.hover_pos() {
            let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
            let mut f = zoom;
            if zoom == 1.0 && scroll.y != 0.0 {
                f = (scroll.y * 0.0025).exp();
            }
            if f != 1.0 {
                let new = (self.cam.scale * f).clamp(1e-4, 1e5);
                let k = new / self.cam.scale;
                let rel = c - r.min - r.size() / 2.0 - self.cam.pan;
                self.cam.pan -= rel * (k - 1.0);
                self.cam.scale = new;
            }
        }
        let p = ui.painter_at(r);
        p.rect_filled(r, 10.0, crate::theme::BG_INPUT);
        if mesh3d::ready() {
            self.paint_gpu(&p, r, items, b, key);
            self.paint_lines(&p, r, lines);
        } else {
            self.paint(&p, r, items, lines);
        }
        // Würfel zum Drehen; das neue Bild kommt gleich danach
        let now = (self.cam.yaw, self.cam.pitch);
        if let Some(a) = crate::viewcube::show(ui, r, r.right_top() + egui::vec2(-6.0, 6.0), now, (0.0, PI), resp.dragged()) {
            (self.cam.yaw, self.cam.pitch) = a;
            ui.ctx().request_repaint();
        }
        ray
    }

    /// Sehstrahl durch einen Punkt der Fläche (gerade Projektion wie `Proj::at`, umgekehrt)
    pub fn ray(&self, r: Rect, q: egui::Pos2) -> (V, V) {
        let size = r.size();
        let (cy, sy, cp, sp) = (self.cam.yaw.cos() as f64, self.cam.yaw.sin() as f64, self.cam.pitch.cos() as f64, self.cam.pitch.sin() as f64);
        let s = self.cam.scale as f64;
        let x = (q.x - r.min.x - size.x / 2.0 - self.cam.pan.x) as f64 / s;
        let y = (size.y / 2.0 + self.cam.pan.y - (q.y - r.min.y)) as f64 / s;
        let c = self.cam.center.map(|v| v as f64);
        let (ex, ey, e) = ([cy, -sy, 0.0], [sy * cp, cy * cp, sp], [-sp * sy, -sp * cy, cp]);
        // Winkel kommen als f32: Richtung auf Länge 1 bringen, sonst wandert der Strahl weit draußen ab
        let l = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt();
        let eye = e.map(|v| v / l);
        let far = 1e4;
        let o = std::array::from_fn(|k| c[k] + x * ex[k] + y * ey[k] + eye[k] * far);
        (o, eye.map(|v| -v))
    }

    /// Richtung zum Betrachter (Welt)
    fn eye(&self) -> [f32; 3] {
        let (cy, sy, cp, sp) = (self.cam.yaw.cos(), self.cam.yaw.sin(), self.cam.pitch.cos(), self.cam.pitch.sin());
        [-sp * sy, -sp * cy, cp]
    }

    /// auf der Grafikkarte: Netz nur bei einer Änderung neu aufbauen (Fingerabdruck aller Punkte)
    fn paint_gpu(&mut self, p: &egui::Painter, r: Rect, items: &[Item], b: Option<[f64; 6]>, key: u64) {
        if self.gpu.as_ref().is_none_or(|g| g.key != key) {
            let list: Vec<(&[T], [f32; 3], Option<&Look>)> = items.iter().map(|i| (i.tris, i.color, i.look.as_ref())).collect();
            self.gpu = Some(Arc::new(mesh3d::GpuMesh::from_items(key, &list)));
        }
        let Some(mesh) = &self.gpu else { return };
        let styles: Vec<mesh3d::Style> = items.iter().map(|i| i.look.map_or(mesh3d::Style::Plain, mesh3d::Style::Look)).collect();
        let f = mesh3d::Frame { cam: &self.cam, bounds: b, model: matlook::IDENTITY, eye: self.eye() };
        mesh3d::paint(p, r, self.gid, mesh, &styles, &f);
    }

    fn paint_lines(&self, p: &egui::Painter, r: Rect, lines: &[(V, V, Color32)]) {
        let pr = self.cam.proj(r.size());
        let at = |q: V| pr.at([q[0] as f32, q[1] as f32, q[2] as f32]) + r.min.to_vec2();
        for (a, b, c) in lines {
            p.line_segment([at(*a), at(*b)], Stroke::new(1.5, *c));
        }
    }

    fn paint(&self, p: &egui::Painter, r: Rect, items: &[Item], lines: &[(V, V, Color32)]) {
        let pr = self.cam.proj(r.size());
        let at = |q: V| pr.at([q[0] as f32, q[1] as f32, q[2] as f32]) + r.min.to_vec2();
        let (cy, sy, cp, sp) = (self.cam.yaw.cos() as f64, self.cam.yaw.sin() as f64, self.cam.pitch.cos() as f64, self.cam.pitch.sin() as f64);
        let eye = [-sp * sy, -sp * cy, cp];
        let n_all: usize = items.iter().map(|i| i.tris.len()).sum();
        let both = n_all <= BOTH_MAX;
        let mut list: Vec<(f64, [egui::Pos2; 3], Color32)> = Vec::with_capacity(n_all);
        for it in items {
            for t in it.tris {
                let n = normal(t);
                let facing = n[0] * eye[0] + n[1] * eye[1] + n[2] * eye[2];
                if !both && facing < 0.0 {
                    continue;
                }
                let d = (0..3).map(|k| t[k][0] * eye[0] + t[k][1] * eye[1] + t[k][2] * eye[2]).sum::<f64>() / 3.0;
                list.push((d, [at(t[0]), at(t[1]), at(t[2])], shade(it.color, n)));
            }
        }
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        // egui-Netze mit höchstens 65535 Punkten je Stück
        let mut mesh = egui::Mesh::default();
        for (_, q, col) in list {
            if mesh.vertices.len() + 3 > u16::MAX as usize {
                p.add(egui::Shape::mesh(std::mem::take(&mut mesh)));
            }
            let i = mesh.vertices.len() as u32;
            for v in q {
                mesh.colored_vertex(v, col);
            }
            mesh.add_triangle(i, i + 1, i + 2);
        }
        if !mesh.is_empty() {
            p.add(egui::Shape::mesh(mesh));
        }
        self.paint_lines(p, r, lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zeit je Bild für ein großes Netz (nur von Hand: cargo test --release frame_cost -- --ignored --nocapture)
    #[test]
    #[ignore]
    fn frame_cost() {
        let t: Vec<T> = (0..1_000_000).map(|i| [[i as f64, 0.5, 1.0], [2.0, i as f64, 3.0], [1.0, 2.0, 3.0]]).collect();
        let it = [Item { tris: &t, color: [1.0; 3], look: None }];
        for _ in 0..3 {
            let a = std::time::Instant::now();
            let b = std::hint::black_box(bounds_of(&it));
            let m = a.elapsed();
            let h = std::hint::black_box(matlook::hash_tris(1, &t));
            println!("bounds {m:?}, hash {:?} {b:?} {h}", a.elapsed() - m);
        }
    }

    #[test]
    fn bounds_and_shade() {
        let t: Vec<T> = vec![[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 5.0, 2.0]]];
        assert_eq!(bounds_of(&[Item { tris: &t, color: [1.0; 3], look: None }]), Some([0.0, 0.0, 0.0, 10.0, 5.0, 2.0]));
        assert_eq!(bounds_of(&[]), None);
        // gleiche Farbe von beiden Seiten
        assert_eq!(shade([0.5, 0.5, 0.5], [0.0, 0.0, 1.0]), shade([0.5, 0.5, 0.5], [0.0, 0.0, -1.0]));
    }

    #[test]
    fn ray_goes_back_through_the_drawn_point() {
        let mut v = MeshView::default();
        v.cam.yaw = 0.7;
        v.cam.pitch = 0.9;
        v.cam.scale = 3.0;
        v.cam.pan = egui::vec2(12.0, -5.0);
        v.cam.center = [10.0, 20.0, 1.0];
        let r = Rect::from_min_size(egui::pos2(40.0, 30.0), egui::vec2(300.0, 200.0));
        let p: V = [14.0, 18.0, 3.0];
        let q = v.cam.proj(r.size()).at([14.0, 18.0, 3.0]) + r.min.to_vec2();
        let (o, d) = v.ray(r, q);
        // Abstand des Punkts vom Strahl ≈ 0
        let w = [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
        let t = w[0] * d[0] + w[1] * d[1] + w[2] * d[2];
        let miss = (0..3).map(|k| (w[k] - t * d[k]).powi(2)).sum::<f64>().sqrt();
        assert!(t > 0.0 && miss < 1e-3, "{miss}");
    }
}
