//! ZEICHENFLÄCHE DER GENERATOR-FENSTER: großes Feld mit Raster in mm, Maßlinien am Teil, Legende der Linien-Arten, Zoom mit
//! dem Rad und Verschieben mit der Maus. Jede flache Vorschau (`look::Scene`) gibt es auch in 3D als Platte.
use super::box3d::Cam;
use super::look::{even_odd, outline, Item, Leg, MapMm, Scene, BOX_FILL, WOOD};
use super::XY;
use crate::theme;
use crate::Texts;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};

/// Blick von schräg oben auf die liegende Platte
const FLAT_CAM: Cam = Cam { yaw: -0.45, elev: 0.95, zoom: 1.0 };

/// Zoom, Verschieben und 3D-Blick eines Fensters (bei jedem Öffnen zurück)
#[derive(Clone, Copy, Debug)]
pub struct View {
    zoom: f64,
    pan: Vec2,
    cam: Cam,
}
impl Default for View {
    fn default() -> Self {
        View { zoom: 1.0, pan: Vec2::ZERO, cam: FLAT_CAM }
    }
}

/// Platz um das Teil: oben der Umschalter, rechts und unten die Maße, ganz unten die Legende
fn inner(rect: Rect) -> Rect {
    let r = Rect::from_min_max(rect.min + Vec2::new(40.0, 48.0), rect.max - Vec2::new(86.0, 74.0));
    if r.width() > 60.0 && r.height() > 60.0 { r } else { rect.shrink(8.0) }
}

impl View {
    /// Umrechnung mm ↔ Bildschirm mit Zoom und Verschiebung
    pub fn map(&self, sc: &Scene, rect: Rect) -> Option<MapMm> {
        let area = inner(rect);
        sc.map(area).map(|m| m.moved(self.zoom, area.center(), self.pan))
    }
    /// Rad = zoomen (der Punkt unter der Maus bleibt), ziehen = verschieben, Doppelklick = alles zeigen.
    /// `busy`: die Maus zieht gerade etwas anderes
    pub fn input(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect, busy: bool) {
        if resp.dragged() && !busy {
            self.pan += resp.drag_delta();
        }
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if let Some(at) = resp.hover_pos().filter(|_| dy != 0.0) {
            let z = (self.zoom * (dy as f64 * 0.004).exp()).clamp(0.3, 20.0);
            let from = at - inner(rect).center();
            self.pan = from - (from - self.pan) * (z / self.zoom) as f32;
            self.zoom = z;
        }
        if resp.double_clicked() && !busy {
            *self = View { cam: self.cam, ..View::default() };
        }
    }
}

/// runde Fläche, in der alles liegt
pub fn field(p: &egui::Painter, rect: Rect) {
    p.rect(rect, 12, theme::CANVAS_BG, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
}

/// kleinster Raster-Abstand (1, 2, 5, 10 … mm), der mindestens `px` Punkte breit ist
fn grid_step(s: f64, px: f64) -> f64 {
    let raw = (px / s.max(1e-9)).max(1e-6);
    let ten = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|k| k * ten).find(|v| *v >= raw).unwrap_or(10.0 * ten)
}

/// Raster hinter dem Teil, jede fünfte Linie kräftiger
pub fn grid(p: &egui::Painter, rect: Rect, m: &MapMm) {
    let step = grid_step(m.s, 20.0);
    let (a, b) = (m.mm(rect.left_bottom()), m.mm(rect.right_top()));
    let col = |i: i64| if i % 5 == 0 { theme::GRID_MAJOR } else { theme::GRID_MINOR };
    for i in (a[0] / step).ceil() as i64..=(b[0] / step).floor() as i64 {
        p.vline(m.to([i as f64 * step, 0.0]).x, rect.y_range(), Stroke::new(1.0, col(i)));
    }
    for i in (a[1] / step).ceil() as i64..=(b[1] / step).floor() as i64 {
        p.hline(rect.x_range(), m.to([0.0, i as f64 * step]).y, Stroke::new(1.0, col(i)));
    }
}

/// Länge in der eingestellten Einheit
fn len_text(v: f64) -> String {
    if crate::unitfld::inch() { format!("{:.3} in", v / crate::units::MM_PER_IN) } else { format!("{v:.1} mm") }
}

/// Maßlinien unter und rechts neben dem Teil
pub fn dims(p: &egui::Painter, m: &MapMm, b: [f64; 4], outer: [f64; 4]) {
    let (a, z) = (m.to([b[0], b[1]]), m.to([b[2], b[3]]));
    let far = m.to([outer[2], outer[1]]);
    let st = Stroke::new(1.0, theme::MUTED);
    let font = FontId::proportional(12.0);
    let label = |at: Pos2, anchor: Align2, text: String| {
        let g = p.layout_no_wrap(text, font.clone(), theme::TEXT);
        let r = anchor.anchor_size(at, g.size());
        p.rect_filled(r.expand2(Vec2::new(5.0, 1.0)), 4, theme::CANVAS_BG);
        p.galley(r.min, g, theme::TEXT);
    };
    let y = far.y + 18.0;
    p.hline(a.x..=z.x, y, st);
    for x in [a.x, z.x] {
        p.vline(x, y - 5.0..=y + 5.0, st);
    }
    label(Pos2::new((a.x + z.x) / 2.0, y), Align2::CENTER_CENTER, len_text(b[2] - b[0]));
    let x = far.x + 18.0;
    p.vline(x, z.y..=a.y, st);
    for y in [a.y, z.y] {
        p.hline(x - 5.0..=x + 5.0, y, st);
    }
    label(Pos2::new(x + 8.0, (a.y + z.y) / 2.0), Align2::LEFT_CENTER, len_text(b[3] - b[1]));
}

/// Legende unten links: welche Farbe geschnitten, graviert oder gefaltet wird
pub fn legend(p: &egui::Painter, rect: Rect, sc: &Scene, tx: &Texts) {
    let mut at = rect.left_bottom() + Vec2::new(12.0, -12.0);
    for (kind, col) in &sc.legend {
        let key = match kind {
            Leg::Cut => "gen.leg.cut",
            Leg::Score => "gen.leg.score",
            Leg::Area => "gen.leg.area",
            Leg::Fold => "gen.leg.fold",
        };
        let g = p.layout_no_wrap(tx.t(key), FontId::proportional(11.0), theme::TEXT);
        let r = Rect::from_min_max(at - Vec2::new(0.0, 24.0), at + Vec2::new(g.size().x + 42.0, 0.0));
        p.rect(r, 12, theme::BG_PANEL, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
        let mid = r.left_center() + Vec2::new(10.0, 0.0);
        // mit Rand, damit man auch dunkle Farben sieht
        p.rect(Rect::from_min_size(mid - Vec2::new(0.0, 4.0), Vec2::new(16.0, 8.0)), 2, *col, Stroke::new(1.0, theme::MUTED), egui::StrokeKind::Outside);
        p.galley(Pos2::new(mid.x + 23.0, r.center().y - g.size().y / 2.0), g, theme::TEXT);
        at.x = r.right() + 6.0;
    }
}

/// Umschalter oben in der Mitte (2D | 3D); `true` bei einem Wechsel
pub fn switch(ui: &mut egui::Ui, rect: Rect, names: [String; 2], on: &mut bool) -> bool {
    switch_at(ui, rect, names, on).0
}
/// Platz für ein Feld rechts oben, `w` breit: neben dem Schalter (Ende bei `x`); ist es dort zu eng, schmaler oder darunter
pub fn beside(rect: Rect, x: f32, w: f32) -> Rect {
    let room = rect.right() - 10.0 - (x + 8.0);
    let (w, y) = if room >= 150.0 { (w.min(room), 10.0) } else { (w.min(rect.width() - 20.0), 48.0) };
    Rect::from_min_size(Pos2::new(rect.right() - 10.0 - w, rect.top() + y), Vec2::new(w, 28.0))
}
/// dasselbe, dazu das rechte Ende des Schalters
pub fn switch_at(ui: &mut egui::Ui, rect: Rect, names: [String; 2], on: &mut bool) -> (bool, f32) {
    let font = FontId::proportional(12.5);
    let gal = names.map(|n| ui.painter().layout_no_wrap(n, font.clone(), Color32::PLACEHOLDER));
    let w = gal.iter().map(|g| g.size().x).fold(34.0, f32::max) + 30.0;
    let all = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 26.0), Vec2::new(2.0 * w + 6.0, 32.0));
    ui.painter().rect(all, 9, theme::BG_PANEL, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    let before = *on;
    for (k, g) in gal.into_iter().enumerate() {
        let r = Rect::from_min_size(all.min + Vec2::new(3.0 + k as f32 * w, 3.0), Vec2::new(w, 26.0));
        let resp = ui.interact(r, ui.scope_id().with(("stage-switch", k)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let mine = before == (k == 1);
        if mine || resp.hovered() {
            ui.painter().rect_filled(r, 7, if mine { theme::ACCENT } else { theme::BG_PANEL2 });
        }
        ui.painter().galley(r.center() - g.size() / 2.0, g, if mine { Color32::WHITE } else { theme::MUTED });
        if resp.clicked() {
            *on = k == 1;
        }
    }
    (*on != before, all.right())
}

/// Angaben, Hinweise (bernstein) und der Bedien-Tipp unter der Zeichenfläche
pub struct Notes {
    rows: Vec<(std::sync::Arc<egui::Galley>, Color32)>,
    height: f32,
}
const NOTE_GAP: f32 = 4.0;
impl Notes {
    pub fn new(ui: &egui::Ui, info: &[String], warn: &[String], tip: String) -> Self {
        let w = ui.available_width() - 16.0;
        let all = info.iter().map(|s| (s.clone(), theme::TEXT)).chain(warn.iter().map(|s| (s.clone(), theme::WARNING))).chain([(tip, theme::MUTED)]);
        let rows: Vec<_> = all.map(|(s, c)| (ui.painter().layout(s, FontId::proportional(12.0), c, w), c)).collect();
        let sum: f32 = rows.iter().map(|(g, _)| g.size().y + NOTE_GAP).sum::<f32>() + 4.0;
        Notes { rows, height: sum.min(ui.available_height() * 0.35) }
    }
    /// Platz der Zeichenfläche darüber
    pub fn stage(&self, ui: &mut egui::Ui) -> (Rect, egui::Response) {
        ui.allocate_exact_size(Vec2::new(ui.available_width(), self.room(ui)), egui::Sense::click_and_drag())
    }
    /// … nur seine Höhe
    pub fn room(&self, ui: &egui::Ui) -> f32 {
        (ui.available_height() - self.height - 10.0).max(80.0)
    }
    pub fn show(self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("gen-info").max_height(self.height).auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = NOTE_GAP;
            for (g, col) in self.rows {
                let (r, _) = ui.allocate_exact_size(g.size(), egui::Sense::hover());
                ui.painter().galley(r.min, g, col);
            }
        });
    }
}

/// flache Ansicht: Raster, Teil, Maße
pub fn flat(p: &egui::Painter, rect: Rect, sc: &Scene, view: &View, pics: impl FnOnce(&dyn Fn(XY) -> Pos2)) -> Option<MapMm> {
    let m = view.map(sc, rect)?;
    grid(p, rect, &m);
    sc.paint(p, &m, pics);
    if let Some(b) = sc.bounds.filter(|_| sc.real) {
        // Maß des Teils, aber außerhalb der hellen Unterlage (QR-Code)
        let o = sc.walls.iter().flat_map(|w| &w.0).fold(b, |o, q| [o[0].min(q[0]), o[1].min(q[1]), o[2].max(q[0]), o[3].max(q[1])]);
        dims(p, &m, b, o);
    }
    Some(m)
}

// ------------------------------------------------------------------ flache Teile in 3D

/// Dicke der gezeigten Platte: 3 mm, bei großen Teilen mehr, damit man sie sieht
fn plate(b: [f64; 4]) -> f64 {
    ((b[2] - b[0]).max(b[3] - b[1]) * 0.02).max(3.0)
}

/// dieselbe Farbe, `k` < 1 dunkler
/// Farbe heller (k > 1) oder dunkler (k < 1), Deckkraft bleibt
fn shade(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (v as f32 * k).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_premultiplied(f(c.r()), f(c.g()), f(c.b()), c.a())
}

/// eine Strecke als Viereck in das Netz
fn seg(m: &mut egui::Mesh, a: Pos2, b: Pos2, s: Stroke) {
    let d = b - a;
    let l = d.length();
    if !(l > 1e-3) {
        return;
    }
    let k = egui::vec2(-d.y, d.x) / l * (s.width / 2.0);
    let base = m.vertices.len() as u32;
    for q in [a + k, b + k, b - k, a - k] {
        m.colored_vertex(q, s.color);
    }
    m.add_triangle(base, base + 1, base + 2);
    m.add_triangle(base, base + 2, base + 3);
}

fn dim(c: Color32, k: f64) -> Color32 {
    let f = |v: u8| (v as f64 * k).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}
/// durchscheinende Flächen der Kisten-Vorschau sind in 3D Holz
fn solid(c: Color32) -> Color32 {
    if c == BOX_FILL { WOOD } else { c }
}

/// Teil als liegende Platte, von oben gesehen: erst die Wände von hinten nach vorne, dann die Oberseite – sie deckt alle
/// Wände ab, die man nicht sehen kann. `pics` malt Bilder auf die Oberseite
/// `surf`: Material mit Oberfläche (Fläche des Materials bekommt die Textur, Kanten seine Schnittfarbe)
pub fn flat3d(ui: &egui::Ui, p: &egui::Painter, rect: Rect, resp: &egui::Response, sc: &Scene, view: &mut View, surf: Option<&super::box3d::Surf>, pics: impl FnOnce(&dyn Fn(XY) -> Pos2)) {
    let Some(b) = sc.bounds else { return };
    view.cam.input(resp, ui);
    if resp.double_clicked() {
        view.cam = FLAT_CAM;
    }
    view.cam.elev = view.cam.elev.clamp(0.2, std::f64::consts::FRAC_PI_2);
    let (cam, t) = (view.cam, plate(b));
    let (cy, sy, ce, se) = (cam.yaw.cos(), cam.yaw.sin(), cam.elev.cos(), cam.elev.sin());
    let mid = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let radius = (b[2] - b[0]).hypot(b[3] - b[1]) / 2.0;
    let area = inner(rect);
    let s = (area.width() as f64 / (2.0 * radius)).min(area.height() as f64 / (2.0 * radius * se.max(0.75))) * cam.zoom;
    let c = area.center();
    let to = |q: XY, z: f64| -> Pos2 {
        let (x, y) = (q[0] - mid[0], q[1] - mid[1]);
        let (xr, yr) = (x * cy - y * sy, x * sy + y * cy);
        Pos2::new(c.x + (xr * s) as f32, c.y - ((yr * se + (z - t / 2.0) * ce) * s) as f32)
    };
    let far = |q: XY| (q[0] - mid[0]) * sy + (q[1] - mid[1]) * cy;
    // Boden-Raster: zum Rand hin ausgeblendet (je Linie kurze Stücke)
    let step = grid_step(s, 20.0);
    let reach = radius * 1.5;
    let n = (reach / step).ceil() as i64;
    let e = n as f64 * step;
    let mut gm = egui::Mesh::default();
    for i in -n..=n {
        let k = i as f64 * step;
        let base = if i % 5 == 0 { theme::GRID_MAJOR } else { theme::GRID_MINOR };
        for j in 0..16 {
            let (a, z) = (-e + 2.0 * e * j as f64 / 16.0, -e + 2.0 * e * (j + 1) as f64 / 16.0);
            let m2 = (k * k + ((a + z) / 2.0).powi(2)) / (e * e);
            let fade = (1.0 - m2).max(0.0) as f32;
            if fade <= 0.0 {
                continue;
            }
            let col = base.gamma_multiply(fade);
            for (p0, p1) in [([mid[0] + k, mid[1] + a], [mid[0] + k, mid[1] + z]), ([mid[0] + a, mid[1] + k], [mid[0] + z, mid[1] + k])] {
                seg(&mut gm, to(p0, 0.0), to(p1, 0.0), Stroke::new(1.0, col));
            }
        }
    }
    p.add(egui::Shape::mesh(gm));
    // weicher Schatten unter dem Teil: Umriss-Rechteck, nach außen schwächer
    let mut sh = egui::Mesh::default();
    let g = radius * 0.04;
    for i in 0..6 {
        let d = g * (5 - i) as f64 - g;
        let base = sh.vertices.len() as u32;
        for q in [[b[0] - d, b[1] - d], [b[2] + d, b[1] - d], [b[2] + d, b[3] + d], [b[0] - d, b[3] + d]] {
            sh.colored_vertex(to(q, 0.0), Color32::from_black_alpha(22));
        }
        sh.add_triangle(base, base + 1, base + 2);
        sh.add_triangle(base, base + 2, base + 3);
    }
    p.add(egui::Shape::mesh(sh));
    // Wände
    let mut walls: Vec<(f64, [XY; 2], Color32)> = Vec::new();
    let mut ring = |r: &[XY], col: Color32| {
        for i in 0..r.len() {
            let (a, z) = (r[i], r[(i + 1) % r.len()]);
            let (dx, dy) = (z[0] - a[0], z[1] - a[1]);
            let l = dx.hypot(dy);
            if l > 1e-9 {
                // Licht von links vorne, Farbe der gelaserten Kante
                let light = ((dy * cy + dx * sy) / l * 0.6 + (dx * cy - dy * sy) / l * 0.4).abs();
                let c = match surf {
                    Some(m) if solid(col) == m.face => shade(m.cut, (0.75 + 0.4 * light) as f32),
                    _ => dim(solid(col), 0.34 + 0.26 * light),
                };
                walls.push((far([(a[0] + z[0]) / 2.0, (a[1] + z[1]) / 2.0]), [a, z], c));
            }
        }
    };
    for (r, col) in &sc.walls {
        ring(r, *col);
    }
    walls.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut m = egui::Mesh::default();
    for (_, [a, z], col) in &walls {
        let base = m.vertices.len() as u32;
        for q in [to(*a, 0.0), to(*z, 0.0), to(*z, t), to(*a, t)] {
            m.colored_vertex(q, *col);
        }
        m.add_triangle(base, base + 1, base + 2);
        m.add_triangle(base, base + 2, base + 3);
    }
    p.add(egui::Shape::mesh(m));
    // Oberseite
    for it in &sc.items {
        let (tris, col) = match it {
            Item::Fill(tris, c) => (tris.clone(), solid(*c)),
            Item::Rect(r, c) => (even_odd(&[&[[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]]]), *c),
            _ => continue,
        };
        // Fläche des Materials: Oberfläche als Textur (Kachel = 200 mm), sonst Farbe
        let tex = surf.filter(|m| col == m.face).and_then(|m| m.level(s));
        let mut m = match tex {
            Some(t) => egui::Mesh::with_texture(t),
            None => egui::Mesh::default(),
        };
        let (top, h) = (area.min.y, area.height().max(1.0));
        for q in tris.iter().flatten() {
            // Licht von oben: oben im Bild etwas heller, unten etwas dunkler
            let at = to(*q, t);
            let k = 1.06 - 0.14 * ((at.y - top) / h).clamp(0.0, 1.0);
            match tex {
                Some(_) => {
                    let uv = egui::pos2((q[0] / super::box3d::TILE_MM) as f32, (q[1] / super::box3d::TILE_MM) as f32);
                    m.vertices.push(egui::epaint::Vertex { pos: at, uv, color: super::box3d::gray(k) });
                }
                None => m.colored_vertex(at, shade(col, k)),
            }
        }
        m.indices = (0..m.vertices.len() as u32).collect();
        p.add(egui::Shape::mesh(m));
    }
    pics(&|q| to(q, t));
    for it in &sc.items {
        if let Item::Stroke { pts, closed, color, width, dash } = it {
            let v: Vec<Pos2> = pts.iter().map(|q| to(*q, t)).collect();
            let st = Stroke::new(*width, *color);
            if *dash {
                p.extend(egui::Shape::dashed_line(&v, st, 5.0, 3.0));
            } else {
                p.extend(outline(&v, *closed, st));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::look::Look;
    use super::super::{Line, Part};
    use super::*;

    fn plate_with_hole() -> Scene {
        let sq = |x: f64, a: f64| vec![[x, x], [x + a, x], [x + a, x + a], [x, x + a]];
        let p = Part { lines: vec![Line::closed(sq(0.0, 100.0), "outside"), Line::closed(sq(40.0, 20.0), "inside"), Line::open(vec![[5.0, 5.0], [20.0, 5.0]], "engrave")], label: "A".into() };
        Scene::of(&[p], &Look::wood())
    }

    #[test]
    fn grid_lines_stay_readable_at_every_zoom() {
        for s in [0.01, 0.3, 1.0, 4.7, 60.0] {
            let px = grid_step(s, 20.0) * s;
            assert!((20.0 - 1e-6..=50.0 + 1e-6).contains(&px), "{s} {px}");
        }
    }

    /// der Punkt unter der Maus bleibt beim Zoomen, Einpassen nutzt die Fläche ohne Umschalter und Legende
    #[test]
    fn zoomed_map_keeps_its_centre_and_moves_with_the_mouse() {
        let (sc, rect) = (plate_with_hole(), Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)));
        let v = View::default();
        let m = v.map(&sc, rect).unwrap();
        let mid = m.to([50.0, 50.0]);
        assert!((mid - inner(rect).center()).length() < 0.01);
        let z = View { zoom: 2.0, pan: Vec2::new(10.0, -5.0), ..v };
        let n = z.map(&sc, rect).unwrap();
        assert!((n.s - 2.0 * m.s).abs() < 1e-9 && (n.to([50.0, 50.0]) - mid - z.pan).length() < 0.01);
        let q = n.mm(n.to([12.0, 34.0]));
        assert!((q[0] - 12.0).abs() < 1e-3 && (q[1] - 34.0).abs() < 1e-3);
    }

    /// Wände gibt es für Umriss und Loch, Legende für jede Linien-Art einmal
    #[test]
    fn a_flat_part_has_walls_and_a_legend() {
        let sc = plate_with_hole();
        assert_eq!(sc.walls.len(), 2);
        assert_eq!(sc.legend.iter().map(|l| l.0).collect::<Vec<_>>(), [Leg::Cut, Leg::Score]);
        assert!(sc.real);
    }

    /// a hole pattern without a plate is drawn as lines, not as discs
    #[test]
    fn holes_without_a_plate_have_no_body() {
        let hole = |x: f64| Line::closed(vec![[x, 0.0], [x + 5.0, 0.0], [x + 5.0, 5.0], [x, 5.0]], "inside");
        let sc = Scene::of(&[Part { lines: vec![hole(0.0), hole(20.0)], label: String::new() }], &Look::metal());
        assert!(sc.walls.is_empty() && !sc.items.iter().any(|i| matches!(i, Item::Fill(..))));
    }

    /// a spike (line runs out and straight back) splits the outline instead of growing an endless mitre
    #[test]
    fn spikes_split_the_outline() {
        let st = Stroke::new(1.0, Color32::WHITE);
        let pt = |x: f32, y: f32| Pos2::new(x, y);
        let sq = [pt(0.0, 0.0), pt(50.0, 0.0), pt(50.0, 50.0), pt(0.0, 50.0)];
        assert_eq!(outline(&sq, true, st).len(), 1);
        let spike = [pt(0.0, 0.0), pt(50.0, 0.0), pt(25.0, 0.5), pt(25.0, 50.0)];
        let out = outline(&spike, true, st);
        assert!(out.iter().all(|s| !matches!(s, egui::Shape::Path(p) if p.closed)) && !out.is_empty());
        assert_eq!(outline(&spike, false, st).len(), 2);
        assert!(outline(&[pt(1.0, 1.0), pt(1.1, 1.0)], true, st).is_empty());
    }

    /// the material field never covers the switch: next to it, narrower next to it, or below it
    #[test]
    fn a_field_beside_the_switch_never_covers_it() {
        let rect = |w: f32| Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(w, 400.0));
        for (w, end, wide, top) in [(900.0, 640.0, 190.0, 60.0), (560.0, 470.0, 172.0, 60.0), (425.0, 398.0, 190.0, 98.0), (150.0, 240.0, 130.0, 98.0)] {
            let r = beside(rect(w), end, 190.0);
            assert_eq!((r.width(), r.top(), r.right()), (wide, top, 90.0 + w), "{w}");
            // the switch ends 42 below the top edge
            assert!(r.left() >= end + 8.0 || r.top() >= rect(w).top() + 42.0, "{w}: {r:?}");
        }
    }

    /// wheel zoom in a real frame: the point under the mouse stays where it is, double click shows everything again
    #[test]
    fn the_wheel_zooms_at_the_mouse() {
        let sc = plate_with_hole();
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let at = Pos2::new(500.0, 200.0);
        let mut v = View::default();
        let before = v.map(&sc, rect).unwrap().mm(at);
        for i in 0..8 {
            let mut events = vec![egui::Event::PointerMoved(at)];
            if i == 2 {
                events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, 120.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Default::default() });
            }
            let raw = egui::RawInput { screen_rect: Some(rect), events, time: Some(i as f64 * 0.1), ..Default::default() };
            let _ = ctx.run_ui(raw, |ui| {
                let resp = ui.interact(rect, egui::Id::unique("stage"), egui::Sense::click_and_drag());
                v.input(ui, &resp, rect, false);
            });
        }
        assert!(v.zoom > 1.2, "{}", v.zoom);
        let after = v.map(&sc, rect).unwrap().mm(at);
        assert!((before[0] - after[0]).abs() < 0.05 && (before[1] - after[1]).abs() < 0.05, "{before:?} {after:?}");
    }
}
