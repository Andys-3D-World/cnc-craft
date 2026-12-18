//! WÜRFEL ZUM DREHEN der 3D-Ansichten (oben rechts): Klick auf eine Seite, Kante oder Ecke schaut von dort, Ziehen dreht.
//! Gilt für alle Ansichten gleich: Entwurf in 3D (design3d.rs), Simulation (sim3d.rs) und die kleinen Betrachter
//! (meshview.rs). Winkel wie in sim3d.rs: `yaw` um die Hochachse, `tilt` 0 = von oben, 90° = von vorne, 180° = von unten.
//! Eine Seite hat 3 × 3 Felder: Mitte = Seite, Rand = Kante, Ecke = Ecke. Die Schrift liegt auf den Seiten und kippt mit.
use crate::theme;
use eframe::egui::{self, epaint, pos2, vec2, Color32, Id, Mesh, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

type V3 = [f32; 3];

/// halbe Kantenlänge (Punkte) und Fläche für den Würfel
const HALF: f32 = 23.0;
pub const SIZE: f32 = 84.0;
/// ab diesem Anteil einer Seite beginnen Kante und Ecke
const RIM: f32 = 0.56;
/// Dauer des Schwenks (s) und Drehen je Punkt beim Ziehen
const TURN: f64 = 0.22;
const DRAG: f32 = 0.016;

/// Seiten: Richtung nach außen, auf der Seite nach rechts und nach oben (so ist die Schrift lesbar)
const FACES: [(V3, V3, V3); 6] = [
    ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ([0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
    ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
    ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
    ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
    ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
];
/// Texte der Seiten in derselben Reihenfolge, danach der Hinweis
const KEYS: [&str; 7] = ["vc.top", "vc.bottom", "vc.front", "vc.back", "vc.left", "vc.right", "vc.tip"];

#[derive(Clone)]
struct Labels {
    lang: String,
    t: Arc<[String; 7]>,
}

/// Beschriftung für dieses Bild bereitlegen (die kleinen Betrachter kennen die Texte nicht)
pub fn set_labels(ctx: &egui::Context, tx: &crate::texts::Texts) {
    let id = Id::unique("viewcube-labels");
    if ctx.data(|d| d.get_temp::<Labels>(id)).is_some_and(|l| l.lang == tx.lang) {
        return;
    }
    let l = Labels { lang: tx.lang.clone(), t: Arc::new(KEYS.map(|k| tx.t(k))) };
    ctx.data_mut(|d| d.insert_temp(id, l));
}

/// Drehung des Blicks: Welt → rechts, oben, zum Betrachter
#[derive(Clone, Copy)]
struct Rot {
    cy: f32,
    sy: f32,
    cp: f32,
    sp: f32,
}

impl Rot {
    fn new(yaw: f32, tilt: f32) -> Self {
        Rot { cy: yaw.cos(), sy: yaw.sin(), cp: tilt.cos(), sp: tilt.sin() }
    }
    fn at(&self, v: V3) -> V3 {
        let (x, y) = (v[0] * self.cy - v[1] * self.sy, v[0] * self.sy + v[1] * self.cy);
        [x, y * self.cp + v[2] * self.sp, -y * self.sp + v[2] * self.cp]
    }
    /// auf den Bildschirm (nach unten = größer), Würfel mit Kante 2 um 0
    fn px(&self, v: V3) -> Vec2 {
        let q = self.at(v);
        vec2(q[0], -q[1]) * HALF
    }
}

/// Punkt auf einer Seite: a nach rechts, b nach oben (−1 … 1)
fn on_face(f: usize, a: f32, b: f32) -> V3 {
    let (n, u, v) = FACES[f];
    std::array::from_fn(|k| n[k] + a * u[k] + b * v[k])
}

fn visible(r: &Rot, f: usize) -> bool {
    r.at(FACES[f].0)[2] > 0.02
}

fn cell(a: f32) -> i8 {
    if a > RIM {
        1
    } else if a < -RIM {
        -1
    } else {
        0
    }
}

/// Richtung (je Achse −1, 0, 1), aus der ein Feld der Seite schaut
fn dir_of(f: usize, i: i8, j: i8) -> [i8; 3] {
    on_face(f, i as f32, j as f32).map(|x| x.round() as i8)
}

/// Welche Richtung liegt unter diesem Punkt (von der Mitte des Würfels aus)?
fn hit(r: &Rot, q: Vec2) -> Option<[i8; 3]> {
    (0..6).filter(|&f| visible(r, f)).find_map(|f| {
        let (n, u, v) = FACES[f];
        let (c, eu, ev) = (r.px(n), r.px(u), r.px(v));
        let det = eu.x * ev.y - eu.y * ev.x;
        let d = q - c;
        let (a, b) = ((d.x * ev.y - d.y * ev.x) / det, (eu.x * d.y - eu.y * d.x) / det);
        (a.abs() <= 1.0 && b.abs() <= 1.0).then(|| dir_of(f, cell(a), cell(b)))
    })
}

/// Winkel, um aus dieser Richtung zu schauen; von oben und unten immer mit X nach rechts
fn angles(d: [i8; 3], max_tilt: f32) -> (f32, f32) {
    let mut v = d.map(|x| x as f32);
    // Ansicht, die nicht unter das Material kann: die Unterkante zählt wie die Seite darüber
    if max_tilt <= FRAC_PI_2 + 1e-3 && (v[0] != 0.0 || v[1] != 0.0) {
        v[2] = v[2].max(0.0);
    }
    let flat = v[0].hypot(v[1]);
    let yaw = if flat == 0.0 { 0.0 } else { (-v[0]).atan2(-v[1]) };
    (yaw, flat.atan2(v[2]).min(max_tilt))
}

/// kürzester Weg von a nach b
fn short_way(a: f32, b: f32) -> f32 {
    (b - a + PI).rem_euclid(TAU) - PI
}

#[derive(Clone, Copy)]
struct Swing {
    from: (f32, f32),
    to: (f32, f32),
    start: f64,
}

impl Swing {
    /// Stand nach `t` Sekunden: schnell los, sanft an; None = angekommen
    fn at(&self, t: f64) -> Option<(f32, f32)> {
        if !(0.0..TURN).contains(&t) {
            return None;
        }
        let k = 1.0 - (1.0 - (t / TURN) as f32).powi(3);
        Some((self.from.0 + short_way(self.from.0, self.to.0) * k, self.from.1 + (self.to.1 - self.from.1) * k))
    }
}

/// Würfel mit der rechten oberen Ecke bei `corner` zeigen. `tilt` = erlaubter Bereich der Neigung.
/// Gibt die neuen Winkel (yaw, tilt) zurück, wenn der Blick sich durch den Würfel ändert. `busy` = die Ansicht wird gerade
/// selbst gedreht: ein laufender Schwenk hört dann auf
pub fn show(ui: &mut egui::Ui, area: Rect, corner: Pos2, now: (f32, f32), tilt: (f32, f32), busy: bool) -> Option<(f32, f32)> {
    if area.width() < 260.0 || area.height() < 200.0 {
        return None;
    }
    let id = ui.scope_id().with("viewcube");
    let r = Rect::from_min_size(pos2(corner.x - SIZE, corner.y), Vec2::splat(SIZE));
    let labels = ui.ctx().data(|d| d.get_temp::<Labels>(Id::unique("viewcube-labels")));
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let time = ui.input(|i| i.time);
    let mut new = None;
    let rot = Rot::new(now.0, now.1);
    let over = |p: Option<Pos2>| p.and_then(|p| hit(&rot, p - r.center()));
    let hot = if resp.dragged() { None } else { over(resp.hover_pos()) };

    let mut swing = ui.ctx().data(|d| d.get_temp::<Swing>(id)).filter(|_| !busy);
    if resp.dragged() {
        swing = None;
        let d = resp.drag_delta();
        if d != Vec2::ZERO {
            new = Some((now.0 + d.x * DRAG, (now.1 - d.y * DRAG).clamp(tilt.0, tilt.1)));
        }
    } else if resp.clicked() {
        if let Some(d) = over(resp.interact_pointer_pos()) {
            let to = angles(d, tilt.1);
            swing = Some(Swing { from: now, to: (to.0, to.1.max(tilt.0)), start: time });
        }
    }
    if let Some(s) = swing {
        match s.at(time - s.start) {
            Some(a) => {
                new = Some(a);
                ui.ctx().request_repaint();
            }
            None => {
                new = Some(s.to);
                swing = None;
            }
        }
    }
    ui.ctx().data_mut(|d| match swing {
        Some(s) => {
            d.insert_temp(id, s);
        }
        None => d.remove::<Swing>(id),
    });

    // ---- Bild (mit dem neuen Blick, sonst hinkt der Würfel nach)
    let rot = new.map_or(rot, |a| Rot::new(a.0, a.1));
    let p = ui.painter_at(area);
    let at = |v: V3| r.center() + rot.px(v);
    for f in (0..6).filter(|&f| visible(&rot, f)) {
        let quad = |a0: f32, a1: f32, b0: f32, b1: f32| vec![at(on_face(f, a0, b0)), at(on_face(f, a1, b0)), at(on_face(f, a1, b1)), at(on_face(f, a0, b1))];
        // oben am hellsten, links/rechts am dunkelsten
        let g = [0x3a, 0x24, 0x30, 0x30, 0x2a, 0x2a][f];
        let fill = Color32::from_rgb(g, g, g + 9);
        p.add(Shape::convex_polygon(quad(-1.0, 1.0, -1.0, 1.0), fill, Stroke::NONE));
        if let Some(h) = hot {
            for i in -1..=1i8 {
                for j in -1..=1i8 {
                    if dir_of(f, i, j) == h {
                        let span = |k: i8| [(-1.0, -RIM), (-RIM, RIM), (RIM, 1.0)][(k + 1) as usize];
                        let ((a0, a1), (b0, b1)) = (span(i), span(j));
                        p.add(Shape::convex_polygon(quad(a0, a1, b0, b1), theme::ACCENT.gamma_multiply(0.6), Stroke::NONE));
                    }
                }
            }
        }
        p.add(Shape::closed_line(quad(-1.0, 1.0, -1.0, 1.0), Stroke::new(1.0, theme::LABEL)));
        if let Some(l) = &labels {
            let c = at(on_face(f, 0.0, 0.0));
            face_text(ui, &p, &l.t[f], c, rot.px(FACES[f].1), rot.px(FACES[f].2));
        }
    }
    triad(&p, &rot, pos2(r.center().x, r.max.y + TRIAD_GAP));
    if hot.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    } else if resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if let Some(l) = labels {
        resp.on_hover_text(&l.t[6]);
    }
    new
}

/// Achsenkreuz unter dem Würfel: Abstand zum Würfel, Länge eines Pfeils (Punkte)
const TRIAD_GAP: f32 = 34.0;
const TRIAD_LEN: f32 = 24.0;
/// Farben wie die Achsen am Nullpunkt der Simulation (sim3d.rs)
pub const AXIS_COLORS: [Color32; 3] = [Color32::from_rgb(0xff, 0x57, 0x57), Color32::from_rgb(0x34, 0xd1, 0x7b), Color32::from_rgb(0x37, 0xa6, 0xff)];

/// Pfeile der Achsen auf dem Bildschirm (Punkte, nach unten = größer) und wie weit sie zum Betrachter zeigen
fn triad_dirs(rot: &Rot) -> [(Vec2, f32); 3] {
    std::array::from_fn(|k| {
        let mut v = [0.0; 3];
        v[k] = 1.0;
        let q = rot.at(v);
        (vec2(q[0], -q[1]) * TRIAD_LEN, q[2])
    })
}

/// X, Y, Z als farbige Pfeile mit Buchstaben; was vom Betrachter weg zeigt, kommt zuerst und blasser
fn triad(p: &egui::Painter, rot: &Rot, c: Pos2) {
    let dirs = triad_dirs(rot);
    let mut order = [0usize, 1, 2];
    order.sort_by(|a, b| dirs[*a].1.total_cmp(&dirs[*b].1));
    for k in order {
        let (d, depth) = dirs[k];
        let col = if depth < -0.05 { AXIS_COLORS[k].gamma_multiply(0.55) } else { AXIS_COLORS[k] };
        let len = d.length();
        if len > 3.0 {
            p.line_segment([c, c + d], Stroke::new(2.0, col));
            let (u, n) = (d / len, d.rot90() / len);
            let tip = c + d;
            p.add(Shape::convex_polygon(vec![tip + u * 3.0, tip - u * 4.0 + n * 3.5, tip - u * 4.0 - n * 3.5], col, Stroke::NONE));
        }
        // Buchstabe hinter der Spitze; zeigt die Achse genau auf den Betrachter, steht er neben dem Punkt
        let at = if len > 3.0 { c + d + d / len * 9.0 } else { c + vec2(9.0, -9.0) };
        p.text(at, egui::Align2::CENTER_CENTER, ["X", "Y", "Z"][k], theme::font(13.0, theme::W::Bold), col);
    }
    p.circle_filled(c, 2.5, theme::LABEL);
}

/// Schrift flach auf eine Seite legen: `u`/`v` = halbe Seite nach rechts und nach oben auf dem Bildschirm
fn face_text(ui: &egui::Ui, p: &egui::Painter, text: &str, c: Pos2, u: Vec2, v: Vec2) {
    // doppelt so groß setzen und verkleinern: bleibt auch schräg scharf
    let g = p.layout_no_wrap(text.to_string(), theme::font(22.0, theme::W::Bold), theme::TEXT);
    let size = g.size();
    if size.x < 1.0 {
        return;
    }
    // Punkte der Schrift → Anteil der halben Seite; lange Wörter werden kleiner
    let k = (0.5f32).min(1.72 * HALF / size.x) / HALF;
    let [w, h] = ui.ctx().fonts(|f| f.font_image_resolution());
    let uv = vec2(1.0 / w as f32, 1.0 / h as f32);
    let mut m = Mesh::default();
    for row in &g.rows {
        let src = &row.row.visuals.mesh;
        let i0 = m.vertices.len() as u32;
        m.indices.extend(src.indices.iter().map(|i| i + i0));
        m.vertices.extend(src.vertices.iter().map(|q| {
            let d = (q.pos + row.pos.to_vec2() - size / 2.0).to_vec2() * k;
            epaint::Vertex { pos: c + u * d.x - v * d.y, uv: (q.uv.to_vec2() * uv).to_pos2(), color: theme::TEXT }
        }));
    }
    p.add(Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// from above X points right and Y up the screen, Z at the viewer; from the front Z points up
    #[test]
    fn axis_cross_follows_the_view() {
        let top = triad_dirs(&Rot::new(0.0, 0.0));
        assert!(top[0].0.x > 20.0 && top[0].0.y.abs() < 1e-3);
        assert!(top[1].0.y < -20.0 && top[1].0.x.abs() < 1e-3);
        assert!(top[2].0.length() < 1e-3 && top[2].1 > 0.99);
        let front = triad_dirs(&Rot::new(0.0, FRAC_PI_2));
        assert!(front[2].0.y < -20.0, "Z up");
        assert!(front[1].1 < -0.99, "Y away from the viewer");
    }

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} / {b}");
    }

    #[test]
    fn turns_like_the_views() {
        // gleiche Rechnung wie die Kamera der Simulation
        let mut cam = crate::sim3d::Cam::new(crate::sim3d::Preset::Iso);
        (cam.yaw, cam.pitch, cam.center, cam.scale) = (0.7, 1.1, [0.0; 3], HALF);
        let (pr, r) = (cam.proj(Vec2::ZERO), Rot::new(0.7, 1.1));
        for v in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.3, -0.8, 1.0]] {
            let (a, b) = (pr.at(v), r.px(v));
            near(a.x, b.x);
            near(a.y, b.y);
        }
        // und wie der Entwurf in 3D (Höhe über der Ebene = 90° − Neigung)
        let c = crate::design3d::Cam { tx: 0.0, ty: 0.0, dist: 100.0, yaw: 0.7, el: (FRAC_PI_2 - 1.1) as f64 };
        let (q, w) = (crate::design3d::cam_space(c, [0.3, -0.8, 1.0]), r.at([0.3, -0.8, 1.0]));
        near(q[0] as f32, w[0]);
        near(q[1] as f32, w[1]);
        near(q[2] as f32 + 100.0, w[2]);
    }

    #[test]
    fn faces_read_the_right_way() {
        for (n, u, v) in FACES {
            let x = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            assert_eq!(x.map(|k| k + 0.0), n, "rechts × oben zeigt nach außen");
        }
    }

    #[test]
    fn looking_from_a_place_shows_that_place_in_the_middle() {
        for x in -1..=1i8 {
            for y in -1..=1i8 {
                for z in -1..=1i8 {
                    if (x, y, z) == (0, 0, 0) {
                        continue;
                    }
                    let (yaw, tilt) = angles([x, y, z], PI);
                    let r = Rot::new(yaw, tilt);
                    let q = r.at([x as f32, y as f32, z as f32]);
                    near(q[0], 0.0);
                    near(q[1], 0.0);
                    assert!(q[2] > 0.9);
                    // ein zweiter Klick in die Mitte bleibt dort (Seiten genau, Kanten und Ecken liegen auf der Grenze)
                    if x.abs() + y.abs() + z.abs() == 1 {
                        assert_eq!(hit(&r, Vec2::ZERO), Some([x, y, z]));
                    }
                }
            }
        }
    }

    #[test]
    fn known_views() {
        let f = |d| angles(d, PI);
        assert_eq!(f([0, 0, 1]), (0.0, 0.0));
        near(f([0, -1, 0]).1, FRAC_PI_2);
        near(f([0, -1, 0]).0, 0.0);
        near(f([1, 0, 0]).0, -FRAC_PI_2);
        // vorne rechts oben, wie die schräge Ansicht: negative Drehung
        near(f([1, -1, 1]).0, -PI / 4.0);
        near(f([0, 0, -1]).1, PI);
    }

    #[test]
    fn never_below_the_material_when_the_view_cannot() {
        let (yaw, tilt) = angles([1, -1, -1], FRAC_PI_2);
        near(yaw, -PI / 4.0);
        near(tilt, FRAC_PI_2);
        assert!(angles([0, -1, 0], 1.43).1 <= 1.43);
    }

    #[test]
    fn clicks_find_face_edge_and_corner() {
        let r = Rot::new(-0.6, 0.95);
        let at = |v: V3| hit(&r, r.px(v));
        assert_eq!(at([0.0, 0.0, 1.0]), Some([0, 0, 1]));
        assert_eq!(at([0.1, -1.0, 0.1]), Some([0, -1, 0]));
        assert_eq!(at([0.0, -0.97, 1.0]), Some([0, -1, 1]));
        assert_eq!(at([0.0, -1.0, 0.97]), Some([0, -1, 1]));
        assert_eq!(at([0.95, -0.95, 1.0]), Some([1, -1, 1]));
        assert_eq!(hit(&r, vec2(HALF * 2.0, 0.0)), None);
        // verdeckte Seiten trifft man nie
        for f in 0..6 {
            if !visible(&r, f) {
                assert_ne!(at(FACES[f].0), Some(dir_of(f, 0, 0)));
            }
        }
    }

    #[test]
    fn swing_takes_the_short_way() {
        near(short_way(3.0, -3.0), TAU - 6.0);
        let s = Swing { from: (3.0, 0.0), to: (-3.0, 1.0), start: 0.0 };
        let half = s.at(TURN / 2.0).unwrap();
        assert!(half.0 > 3.0 && half.0 < 3.3 && half.1 > 0.5);
        assert!(s.at(TURN).is_none() && s.at(0.0) == Some((3.0, 0.0)));
    }
}
