//! PINSEL IM FENSTER „RELIEF ZUSAMMENSETZEN“ – Bedienung (Rechnung und Speichern: reliefbrush.rs, Fenster: reliefmixwin.rs)
//! Links Werkzeuge und Werte, rechts die Fläche von oben: malen, mit dem Mausrad zoomen, mit der rechten Taste verschieben.
//! Gemalt wird auf einem feineren Raster als in der übrigen Vorschau (`CELLS`); fertige Striche stehen in `Mix::brush`.
use crate::gens::form;
use crate::reliefbrush::{self as rb, Ground, Run, Stroke, Tool};
use crate::reliefmix::{self as rm, Cache, Mix};
use crate::reliefwin::num_row;
use crate::texts::Texts;
use crate::theme::{self, ACCENT, ACCENT_HOVER, MUTED, TEXT, WARNING, W};
use crate::relief;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, PointerButton, Pos2, Rect, RichText, Sense, StrokeKind, TextureHandle, Vec2};
use std::sync::Arc;

/// Zellen auf der längsten Seite beim Malen
pub const CELLS: f64 = 480.0;
/// so viele Zwischenstände bleiben für „Rückgängig“ gerechnet
const SNAPS: usize = 20;
const STEPS: usize = 200;
const ZOOM: (f64, f64) = (1.0, 24.0);

type List = Vec<Arc<Stroke>>;

/// Fläche beim Malen
struct Board {
    /// Teile und Maße, zu denen `g` gehört
    parts: String,
    g: Ground,
    z: Vec<f32>,
    /// Kennung des letzten Strichs in `z`, 0 = keiner
    at: u64,
    snaps: Vec<(u64, Vec<f32>)>,
}

impl Board {
    fn keep(&mut self) {
        self.snaps.push((self.at, self.z.clone()));
        if self.snaps.len() > SNAPS {
            self.snaps.remove(0);
        }
    }
    /// auf den Stand dieser Striche bringen, vom letzten passenden Zwischenstand aus
    fn sync(&mut self, l: &[Arc<Stroke>]) {
        let id = |n: usize| if n == 0 { 0 } else { l[n - 1].id };
        if self.at == id(l.len()) {
            return;
        }
        let from = (1..=l.len()).rev().find_map(|n| self.snaps.iter().find(|s| s.0 == id(n)).map(|s| (n, s.1.clone())));
        let (n, z) = from.unwrap_or_else(|| (0, self.g.z.clone()));
        self.z = z;
        for s in &l[n..] {
            rb::draw(&self.g, &mut self.z, s);
        }
        self.at = id(l.len());
        self.keep();
    }
}

pub struct Brush {
    pub tool: Tool,
    /// Breite (mm), weicher Rand (%), Höhe je Strich (mm), Stärke (%)
    pub d: f64,
    soft: f64,
    height: f64,
    power: f64,
    bound: bool,
    board: Option<Board>,
    /// Strich, der gerade gemalt wird
    now: Option<(Stroke, Run)>,
    undo: Vec<List>,
    redo: Vec<List>,
    /// das Bild muss neu
    fresh: bool,
    zoom: f64,
    /// Stelle in der Mitte (mm)
    mid: [f64; 2],
    /// Maus über dem Fenster: dann gilt Strg+Z hier
    pub over: bool,
    /// Pinsel an dieser Stelle zeigen (Bilder fürs Handbuch)
    pub look: Option<[f64; 2]>,
}

impl Brush {
    pub fn new(m: &Mix) -> Self {
        Brush {
            tool: Tool::Raise,
            d: (m.w.max(m.h) / 10.0).round().clamp(1.0, 60.0),
            soft: 80.0,
            height: 0.3,
            power: 50.0,
            bound: false,
            board: None,
            now: None,
            undo: vec![],
            redo: vec![],
            fresh: false,
            zoom: 1.0,
            mid: [m.w / 2.0, m.h / 2.0],
            over: false,
            look: None,
        }
    }

    /// Hat sich seit dem letzten Bild etwas geändert?
    pub fn take_fresh(&mut self) -> bool {
        std::mem::take(&mut self.fresh)
    }

    /// Fläche mit allen Strichen, auch dem laufenden. `parts` = alles, wovon die Fläche ohne Pinsel abhängt
    pub fn field(&mut self, m: &Mix, parts: &str, cache: &mut Cache) -> Option<rm::Done> {
        if self.board.as_ref().is_none_or(|b| b.parts != parts) {
            let (a, z) = rm::ground(m, CELLS, cache);
            self.now = None;
            self.board = Some(Board { parts: parts.into(), z: z.clone(), g: Ground::new(a, z), at: 0, snaps: vec![] });
        }
        let b = self.board.as_mut()?;
        if self.now.is_none() {
            b.sync(&m.brush);
        }
        rm::done(b.g.a, b.z.clone())
    }

    fn set(&mut self, m: &mut Mix, l: List) {
        self.undo.push(std::mem::replace(&mut m.brush, l));
        if self.undo.len() > STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.fresh = true;
    }
    fn can(&self, m: &Mix, back: bool) -> bool {
        self.now.is_none() && if back { !self.undo.is_empty() || !m.brush.is_empty() } else { !self.redo.is_empty() }
    }
    /// ein Schritt zurück oder vor
    pub fn step(&mut self, m: &mut Mix, back: bool) {
        if !self.can(m, back) {
            return;
        }
        let to = if back {
            // nach dem Öffnen ist der Verlauf leer: dann Strich für Strich zurück
            self.undo.pop().unwrap_or_else(|| m.brush[..m.brush.len() - 1].to_vec())
        } else {
            self.redo.pop().unwrap_or_default()
        };
        let old = std::mem::replace(&mut m.brush, to);
        if back { &mut self.redo } else { &mut self.undo }.push(old);
        self.fresh = true;
    }

    /// Maustaste gedrückt: neuer Strich. `shift` = glätten, egal welches Werkzeug gewählt ist
    fn press(&mut self, p: [f64; 2], shift: bool) {
        let Some(b) = &mut self.board else { return };
        let tool = if shift { Tool::Smooth } else { self.tool };
        let amount = if tool.is_height() { self.height } else { self.power / 100.0 };
        let mut s = Stroke::new(tool, self.d / 2.0, self.soft / 100.0, amount, self.bound);
        if s.push(p) {
            let mut run = Run::live(&b.g, &b.z, &s);
            run.go(&b.g, &mut b.z, &s);
            self.now = Some((s, run));
            self.fresh = true;
        }
    }
    fn drag(&mut self, l: &[[f64; 2]]) {
        let (Some(b), Some((s, run))) = (&mut self.board, &mut self.now) else { return };
        let n = l.iter().filter(|p| s.push(**p)).count();
        if n > 0 {
            run.go(&b.g, &mut b.z, s);
            self.fresh = true;
        }
    }
    /// losgelassen: der Strich gehört zum Relief, wenn er etwas geändert hat
    pub fn release(&mut self, m: &mut Mix) {
        let (Some(b), Some((s, run))) = (&mut self.board, self.now.take()) else { return };
        if run.changed(&b.z) {
            b.at = s.id;
            b.keep();
            let mut l = m.brush.clone();
            l.push(Arc::new(s));
            self.set(m, l);
        }
        self.fresh = true;
    }

    /// linke Seite: Werkzeuge, Werte, Verlauf
    pub fn panel(&mut self, ui: &mut egui::Ui, tx: &Texts, m: &mut Mix, note: Option<&str>) {
        let small = |ui: &mut egui::Ui, t: String| drop(ui.add(egui::Label::new(RichText::new(t).font(theme::font(9.6, W::Regular)).color(MUTED)).wrap()));
        theme::section(ui, &tx.t("rbr.tool"));
        if let Some(n) = note {
            ui.add(egui::Label::new(RichText::new(n).color(WARNING)).wrap());
        }
        let w = ((ui.available_width() - 12.0) / 3.0).floor();
        for row in rb::TOOLS.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (t, k) in row {
                    if tile(ui, *t, &tx.t(&format!("rbr.{k}")), self.tool == *t, w).clicked() {
                        self.tool = *t;
                    }
                }
            });
        }
        small(ui, tx.t(&format!("rbr.{}Tip", self.tool.key())));
        theme::section(ui, &tx.t("rbr.brush"));
        let long = m.w.max(m.h);
        let row = |ui: &mut egui::Ui, key: &str, v: &mut f64, (lo, hi): (f64, f64), step: f64, unit: &str| {
            if let Some(x) = num_row(ui, &tx.t(key), &tx.t(&format!("{key}Tip")), *v, step, unit) {
                *v = x.clamp(lo, hi);
            }
            let width = ui.available_width() - 8.0;
            form::slider(ui, egui::Id::unique(("rbr", key)), v, lo, hi, step, width);
        };
        row(ui, "rbr.width", &mut self.d, (0.5, long.max(1.0)), 0.5, "mm");
        row(ui, "rbr.soft", &mut self.soft, (rb::SOFT.0 * 100.0, 100.0), 5.0, "%");
        if self.tool.is_height() {
            row(ui, "rbr.height", &mut self.height, (rb::HEIGHT.0, 20.0), 0.05, "mm");
            crate::controls::check(ui, &mut self.bound, tx.t("rbr.bound")).on_hover_text(tx.t("rbr.boundTip"));
        } else {
            row(ui, "rbr.power", &mut self.power, (rb::POWER.0 * 100.0, 100.0), 5.0, "%");
        }
        theme::section(ui, &tx.t("rbr.strokes"));
        ui.horizontal_wrapped(|ui| {
            for (back, k) in [(true, "rbr.undo"), (false, "rbr.redo")] {
                if ui.add_enabled(self.can(m, back), egui::Button::new(tx.t(k))).clicked() {
                    self.step(m, back);
                }
            }
            if ui.add_enabled(!m.brush.is_empty(), egui::Button::new(tx.t("rbr.clear"))).on_hover_text(tx.t("rbr.clearTip")).clicked() {
                self.set(m, vec![]);
            }
        });
        small(ui, tx.tv("rbr.count", &[("n", m.brush.len().to_string())]));
        ui.add_space(6.0);
        small(ui, tx.t("rbr.keys"));
    }

    pub fn zoomed(&self) -> bool {
        self.zoom > 1.0
    }
    pub fn fit(&mut self) {
        self.zoom = 1.0;
    }

    /// rechte Seite. `f` = Fläche der Vorschau (Oberkante 0), `range` = ihre Tiefe. true = es passen keine Striche mehr dazu
    pub fn stage(&mut self, ui: &mut egui::Ui, tx: &Texts, m: &mut Mix, size: Vec2, busy: bool, tex: Option<&TextureHandle>, f: Option<(&relief::HeightField, f64)>) -> bool {
        let (r, resp) = ui.allocate_exact_size(size, if busy { Sense::hover() } else { Sense::drag() });
        let p = ui.painter_at(r);
        p.rect_filled(r, 10.0, theme::BG_INPUT);
        let fit = ((r.width() - 40.0) as f64 / m.w).min((r.height() - 40.0) as f64 / m.h);
        // zoomen um die Maus, verschieben mit der rechten oder mittleren Taste
        let hover = resp.hover_pos().filter(|_| !busy);
        if let Some(q) = hover {
            let by = ui.input(|i| (i.smooth_scroll_delta.y as f64 * 0.004).exp() * i.zoom_delta() as f64);
            let to = (self.zoom * by).clamp(ZOOM.0, ZOOM.1);
            if to != self.zoom {
                let k = 1.0 / (fit * self.zoom) - 1.0 / (fit * to);
                self.mid[0] += (q.x - r.center().x) as f64 * k;
                self.mid[1] -= (q.y - r.center().y) as f64 * k;
                self.zoom = to;
            }
        }
        let k = fit * self.zoom;
        if [PointerButton::Secondary, PointerButton::Middle].iter().any(|b| resp.dragged_by(*b)) {
            let d = resp.drag_delta();
            self.mid[0] -= d.x as f64 / k;
            self.mid[1] += d.y as f64 / k;
        }
        // so weit, dass die Fläche das Feld füllt; passt sie ganz hinein, steht sie mittig
        for (c, (len, view)) in self.mid.iter_mut().zip([(m.w, r.width()), (m.h, r.height())]) {
            let half = (view as f64 - 40.0) / k / 2.0;
            *c = if len <= 2.0 * half + 1e-9 { len / 2.0 } else { c.clamp(half, len - half) };
        }
        let mid = self.mid;
        let scr = |q: [f64; 2]| r.center() + vec2(((q[0] - mid[0]) * k) as f32, ((mid[1] - q[1]) * k) as f32);
        let mm = |q: Pos2| [mid[0] + (q.x - r.center().x) as f64 / k, mid[1] - (q.y - r.center().y) as f64 / k];

        // malen
        let mut full = false;
        if resp.drag_started_by(PointerButton::Primary) {
            if let Some(q) = ui.input(|i| i.pointer.press_origin()) {
                full = !rb::room(&m.brush, m.w.max(m.h));
                if !full {
                    self.press(mm(q), ui.input(|i| i.modifiers.shift));
                }
            }
        }
        if self.now.is_some() {
            let l: Vec<[f64; 2]> = ui.input(|i| i.events.iter().filter_map(|e| if let egui::Event::PointerMoved(q) = e { Some(mm(*q)) } else { None }).collect());
            self.drag(&l);
            if !resp.dragged_by(PointerButton::Primary) {
                self.release(m);
            }
            ui.ctx().request_repaint();
        }

        let area = Rect::from_two_pos(scr([0.0, 0.0]), scr([m.w, m.h]));
        match tex {
            Some(t) => drop(p.image(t.id(), area, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE)),
            None => drop(p.rect_filled(area, 0.0, Color32::from_rgb(180, 144, 100))),
        }
        p.rect_stroke(area, 0.0, egui::Stroke::new(1.0, theme::BORDER), StrokeKind::Outside);

        if let Some(q) = self.look.map(scr).or(hover) {
            let rad = (self.d / 2.0 * k) as f32;
            let ring = |r: f32, a: u8| {
                p.circle_stroke(q, r, egui::Stroke::new(2.6, Color32::from_black_alpha(a / 2)));
                p.circle_stroke(q, r, egui::Stroke::new(1.3, Color32::from_white_alpha(a)));
            };
            ring(rad.max(1.5), 255);
            // bis hierher wirkt der Pinsel voll
            if self.soft < 99.0 && rad > 12.0 {
                ring(rad * (1.0 - self.soft / 100.0) as f32, 110);
            }
            if self.look.is_none() {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            let [x, y] = mm(q);
            if let Some((f, range)) = f.filter(|_| (0.0..=m.w).contains(&x) && (0.0..=m.h).contains(&y)) {
                let z = rb::Area { nx: f.nx, ny: f.ny, w: f.w, h: f.h }.at(&f.z, x, y) + range;
                let g = p.layout_no_wrap(tx.tv("rbr.here", &[("z", crate::jsmath::to_fixed(z, 2))]), theme::font(10.4, W::Semi), Color32::WHITE);
                let b = Rect::from_min_size(r.left_bottom() + vec2(8.0, -10.0 - g.size().y - 8.0), g.size() + vec2(16.0, 8.0));
                // kein reines Schwarz: das macht das helle Thema halb durchsichtig (`lighttheme::map`), die Schrift bliebe weiß
                p.rect_filled(b, 6.0, Color32::from_rgba_unmultiplied(28, 22, 20, 215));
                p.galley(b.min + vec2(8.0, 4.0), g, Color32::WHITE);
            }
        }
        full
    }
}

/// Knopf eines Werkzeugs: Schnitt durch das Material, davor (dünn) und danach
fn tile(ui: &mut egui::Ui, t: Tool, name: &str, on: bool, w: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 66.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
    let p = ui.painter_at(r);
    let edge = if on { ACCENT } else if resp.hovered() || resp.has_focus() { ACCENT_HOVER } else { theme::BORDER };
    p.rect(r, 8.0, if on { ACCENT.gamma_multiply(0.18) } else { theme::BG_INPUT }, egui::Stroke::new(if on { 1.8 } else { 1.0 }, edge), StrokeKind::Inside);
    let pic = Rect::from_min_max(r.min + vec2(9.0, 7.0), pos2(r.max.x - 9.0, r.min.y + 43.0));
    let at = |x: f32, y: f32| pos2(egui::lerp(pic.x_range(), x), egui::lerp(pic.max.y..=pic.min.y, y));
    let bump = |x: f32, c: f32, w: f32| (-((x - c) / w).powi(2)).exp();
    let rough = |x: f32| 0.5 + 0.13 * (x * 40.0).sin() + 0.1 * (x * 23.0).cos();
    // (davor, danach) an der Stelle x
    let cut = |x: f32| -> (f32, f32) {
        let mid = 1.0 / (1.0 + ((x - 0.5).abs() * 22.0 - 7.0).exp());
        match t {
            Tool::Raise => (0.4, 0.4 + 0.5 * bump(x, 0.5, 0.2)),
            Tool::Lower => (0.72, 0.72 - 0.5 * bump(x, 0.5, 0.2)),
            Tool::Smooth => (rough(x), rough(x) + (0.5 - rough(x)) * mid),
            Tool::Level => (0.3 + 0.5 * x, 0.3 + 0.5 * x + (0.55 - 0.3 - 0.5 * x) * mid),
            Tool::Smudge => (0.3 + 0.5 * bump(x, 0.3, 0.13), 0.3 + 0.42 * bump(x, 0.68, if x < 0.68 { 0.34 } else { 0.1 })),
            Tool::Reset => (0.4 + 0.5 * bump(x, 0.5, 0.2), 0.4),
        }
    };
    let xs: Vec<f32> = (0..=40).map(|i| i as f32 / 40.0).collect();
    let mut mesh = egui::Mesh::default();
    let wood = Color32::from_rgb(205, 164, 114);
    for x in &xs {
        mesh.colored_vertex(at(*x, cut(*x).1), wood);
        mesh.colored_vertex(at(*x, 0.0), wood);
        let n = mesh.vertices.len() as u32;
        if n > 2 {
            mesh.add_triangle(n - 4, n - 3, n - 2);
            mesh.add_triangle(n - 3, n - 2, n - 1);
        }
    }
    p.add(mesh);
    let line = |f: &dyn Fn(f32) -> f32| xs.iter().map(|x| at(*x, f(*x))).collect::<Vec<_>>();
    p.extend(egui::Shape::dashed_line(&line(&|x| cut(x).0), egui::Stroke::new(1.0, MUTED), 3.0, 2.5));
    p.add(egui::Shape::line(line(&|x| cut(x).1), egui::Stroke::new(1.8, ACCENT)));
    p.text(pos2(r.center().x, r.max.y - 12.0), Align2::CENTER_CENTER, name, theme::font(9.6, W::Semi), TEXT);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reliefmix::{Part, Src};

    fn mix() -> Mix {
        let mut p = Part::new("p".into(), Src::Rect, 60.0, 60.0);
        (p.x, p.y, p.edge) = (75.0, 50.0, 0.0);
        Mix { parts: vec![p], ..Mix::default() }
    }
    fn line(b: &mut Brush, m: &mut Mix, y: f64) {
        let mut c = Cache::default();
        b.field(m, "p", &mut c);
        b.press([20.0, y], false);
        b.drag(&(0..40).map(|i| [20.0 + i as f64 * 2.0, y]).collect::<Vec<_>>());
        b.release(m);
    }

    #[test]
    fn undo_redo_and_clear() {
        let (mut m, mut c) = (mix(), Cache::default());
        let mut b = Brush::new(&m);
        let z = |b: &mut Brush, m: &Mix, c: &mut Cache| b.field(m, "p", c).unwrap().field.z;
        let start = z(&mut b, &m, &mut c);
        let mut all = vec![start.clone()];
        for i in 0..30 {
            line(&mut b, &mut m, 10.0 + i as f64);
            all.push(z(&mut b, &m, &mut c));
        }
        assert_eq!(m.brush.len(), 30);
        // zurück, auch weiter als die Zwischenstände reichen, und wieder vor
        for i in (0..30).rev() {
            b.step(&mut m, true);
            assert_eq!(z(&mut b, &m, &mut c), all[i], "{i}");
        }
        assert!(!b.can(&m, true));
        for a in &all[1..] {
            b.step(&mut m, false);
            assert_eq!(z(&mut b, &m, &mut c), *a);
        }
        b.set(&mut m, vec![]);
        assert_eq!((m.brush.len(), z(&mut b, &m, &mut c)), (0, start.clone()));
        b.step(&mut m, true);
        assert_eq!((m.brush.len(), z(&mut b, &m, &mut c)), (30, all[30].clone()));
        // frisch geöffnetes Fenster: der Verlauf ist leer, die Striche lassen sich trotzdem zurücknehmen
        let mut b = Brush::new(&m);
        b.step(&mut m, true);
        assert_eq!((m.brush.len(), z(&mut b, &m, &mut c)), (29, all[29].clone()));
    }

    /// mit der Maus: malen, daneben klicken, zoomen, verschieben
    #[test]
    fn painting_with_the_mouse() {
        use egui::{Event, Modifiers, RawInput};
        let (ctx, tx) = (egui::Context::default(), Texts::new("de"));
        theme::apply(&ctx);
        let (mut m, mut c) = (mix(), Cache::default());
        let mut b = Brush::new(&m);
        let size = vec2(560.0, 470.0);
        let mut rect = Rect::NOTHING;
        let mut frame = |b: &mut Brush, m: &mut Mix, events: Vec<Event>| {
            b.field(m, "p", &mut c);
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))), events, ..Default::default() };
            ctx.run_ui(input, |ui| {
                rect = Rect::from_min_size(ui.cursor().min, size);
                assert!(!b.stage(ui, &tx, m, size, false, None, None));
            })
            .textures_delta
            .clear();
            rect
        };
        let r = frame(&mut b, &mut m, vec![]);
        let at = |x: f64, y: f64| r.center() + vec2(((x - 75.0) * 520.0 / 150.0) as f32, ((50.0 - y) * 520.0 / 150.0) as f32);
        let key = |pos: Pos2, button: PointerButton, pressed: bool| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        frame(&mut b, &mut m, vec![Event::PointerMoved(at(20.0, 20.0))]);
        frame(&mut b, &mut m, vec![key(at(20.0, 20.0), PointerButton::Primary, true)]);
        assert!(b.now.is_some() && m.brush.is_empty());
        // zwei Punkte in einem Bild: beide zählen
        frame(&mut b, &mut m, vec![Event::PointerMoved(at(40.0, 20.0)), Event::PointerMoved(at(40.0, 60.0))]);
        frame(&mut b, &mut m, vec![key(at(40.0, 60.0), PointerButton::Primary, false)]);
        assert_eq!(m.brush.len(), 1);
        let p = &m.brush[0].pts;
        assert_eq!(p.len(), 3);
        for (q, w) in p.iter().zip([[20.0, 20.0], [40.0, 20.0], [40.0, 60.0]]) {
            assert!((q[0] - w[0]).abs() < 0.2 && (q[1] - w[1]).abs() < 0.2, "{q:?} {w:?}");
        }
        // die rechte Taste malt nicht
        for e in [key(at(75.0, 50.0), PointerButton::Secondary, true), Event::PointerMoved(at(95.0, 50.0)), key(at(95.0, 50.0), PointerButton::Secondary, false)] {
            frame(&mut b, &mut m, vec![e]);
        }
        assert_eq!((m.brush.len(), b.mid), (1, [75.0, 50.0]));
        // zoomen: die Stelle unter der Maus bleibt stehen
        frame(&mut b, &mut m, vec![Event::PointerMoved(at(100.0, 50.0)), Event::Zoom(4.0)]);
        frame(&mut b, &mut m, vec![]);
        assert!(b.zoomed() && (b.zoom - 4.0).abs() < 1e-3, "{}", b.zoom);
        assert!((b.mid[0] - 93.75).abs() < 0.2, "{:?}", b.mid);
        b.fit();
        frame(&mut b, &mut m, vec![]);
        assert_eq!(b.mid, [75.0, 50.0]);
    }

    #[test]
    fn what_is_painted_is_what_gets_built() {
        let (mut m, mut c) = (mix(), Cache::default());
        let mut b = Brush::new(&m);
        for (i, (t, _)) in rb::TOOLS.into_iter().enumerate() {
            b.tool = t;
            line(&mut b, &mut m, 25.0 + 8.0 * i as f64);
        }
        assert_eq!(m.brush.len(), 6);
        assert_eq!(b.field(&m, "p", &mut c).unwrap().field.z, rm::build(&m, CELLS, &mut c).unwrap().field.z);
        // ein Strich neben der Fläche zählt nicht
        b.press([-200.0, -200.0], false);
        b.release(&mut m);
        assert_eq!(m.brush.len(), 6);
        // Umschalt glättet, egal welches Werkzeug gewählt ist
        b.press([45.0, 50.0], true);
        b.release(&mut m);
        assert_eq!(m.brush.last().map(|s| s.tool), Some(Tool::Smooth));
    }
}

#[cfg(test)]
mod speed {
    use super::*;

    /// cargo test --release brush_speed -- --ignored --nocapture
    #[test]
    #[ignore]
    fn brush_speed() {
        let t = |name: &str, n: u32, f: &mut dyn FnMut()| {
            let s = std::time::Instant::now();
            (0..n).for_each(|_| f());
            println!("{name}: {:.2} ms", s.elapsed().as_secs_f64() * 1000.0 / n as f64);
        };
        let mut m = Mix::default();
        for i in 0..300 {
            let mut s = Stroke::new(rb::TOOLS[i % 6].0, 5.0 + (i % 7) as f64, 0.8, 0.4, false);
            (0..60).for_each(|k| { s.push([20.0 + k as f64 * 1.8, 50.0 + 40.0 * (k as f64 * 0.1 + i as f64).sin()]); });
            m.brush.push(Arc::new(s));
        }
        let mut c = Cache::default();
        for long in [240.0, 480.0, 600.0, 1000.0] {
            t(&format!("300 strokes, {long} cells"), 2, &mut || drop(rm::build(&m, long, &mut c)));
        }
        let mut b = Brush::new(&m);
        b.field(&m, "p", &mut c);
        for (tool, k) in rb::TOOLS {
            (b.tool, b.d) = (tool, 40.0);
            b.press([10.0, 50.0], false);
            let mut x = 10.0;
            t(&format!("one frame of {k}, 40 mm wide"), 40, &mut || {
                x += 3.0;
                b.drag(&[[x, 50.0]]);
                b.field(&m, "p", &mut c);
            });
            b.release(&mut m);
        }
    }
}
