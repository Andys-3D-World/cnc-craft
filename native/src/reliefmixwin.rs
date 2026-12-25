//! FENSTER „RELIEF ZUSAMMENSETZEN“ (Rechnung und Speichern: reliefmix.rs)
//! Links Fläche, Teile-Liste und die Werte des gewählten Teils, rechts die schattierte Fläche von oben (Teile mit der Maus
//! schieben, an der Ecke größer ziehen), der Pinsel zum Nacharbeiten (reliefbrushui.rs) oder die 3D-Vorschau. „Weiter“ rechnet das volle Raster im Hintergrund und öffnet
//! das Fenster 3D-Fräsen wie beim einfachen Relief. Gespeichert wird im Projekt; es startet nichts an der Maschine.
use crate::meshview::MeshView;
use crate::reliefbrushui::Brush;
use crate::reliefcam::{self as rc, Preset};
use crate::reliefform::{self as rf, Kind};
use crate::reliefmix::{self as rm, Cache, Gray, Mix, Mode, Part, Src};
use crate::reliefwin::{num_row, relief_scene};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{self, ACCENT, MUTED, TEXT, WARNING, W};
use crate::view3dwin::Built;
use crate::{relief, App};
use eframe::egui::{self, pos2, vec2, Color32, ColorImage, CursorIcon, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, TextureOptions};
use serde_json::Value;
use std::sync::mpsc;

/// Breite einer neuen Leiste (mm)
const BAND: f64 = 10.0;
const STAGE: egui::Vec2 = vec2(560.0, 470.0);

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    /// Griff im Teil (mm von der Mitte)
    Move(usize, [f64; 2]),
    /// Ecke ziehen: Maße und Abstand am Anfang
    Size(usize, [f64; 3]),
}

/// was rechts zu sehen ist
#[derive(Clone, Copy, PartialEq)]
enum Show {
    Top,
    Brush,
    Three,
}

pub struct MixWin {
    m: Mix,
    sel: Option<usize>,
    show: Show,
    brush: Brush,
    cache: Cache,
    /// Stand der Vorschau: Text der Werte, Feld, flach
    prev: Option<(String, Option<(relief::HeightField, bool)>)>,
    tex: Option<TextureHandle>,
    scene: Option<Built>,
    view: MeshView,
    mat: String,
    drag: Option<Drag>,
    note: Option<String>,
    /// im Projekt steht dieser Stand
    saved: String,
    busy: Option<mpsc::Receiver<Option<(Preset, Vec<f32>)>>>,
}

enum Act {
    None,
    Close,
    Next,
    File,
    Selection,
    Form(Kind),
}

/// Werte als Text, ohne die großen Bilder (nur Vergleich)
fn key(m: &Mix) -> String {
    use std::fmt::Write;
    let mut s = parts_key(m);
    for q in &m.brush {
        let _ = write!(s, "~{}", q.id);
    }
    s
}

/// dasselbe ohne die Pinselstriche
fn parts_key(m: &Mix) -> String {
    use std::fmt::Write;
    let mut s = format!("{} {} {} {}", m.w, m.h, m.base, m.detail);
    for p in &m.parts {
        let _ = write!(s, "|{} {} {} {:?} {:?}", p.name, p.src.kind(), p.src.at(), p.form, (p.on, p.mode, [p.x, p.y, p.w, p.h, p.rot, p.height, p.lift], [p.smooth, p.cutoff, p.fade, p.edge, p.band], p.mirror, p.keep, p.invert, &p.profile));
    }
    s
}

/// schattiert wie beim Oberflächenmuster: Holzfarbe, Licht von links oben. `gain` = Neigungen stärker zeigen
fn shaded(f: &relief::HeightField, gain: f64) -> ColorImage {
    let range = relief::field_range(f).max(1e-6);
    let (sx, sy) = (f.w / (f.nx - 1) as f64, f.h / (f.ny - 1) as f64);
    let at = |i: usize, j: usize| f.z[j.min(f.ny - 1) * f.nx + i.min(f.nx - 1)] as f64;
    let mut px = Vec::with_capacity(f.nx * f.ny);
    for j in (0..f.ny).rev() {
        for i in 0..f.nx {
            let dx = (at(i + 1, j) - at(i.saturating_sub(1), j)) / (2.0 * sx) * gain;
            let dy = (at(i, j + 1) - at(i, j.saturating_sub(1))) / (2.0 * sy) * gain;
            let light = ((dx - dy + 1.4) / ((dx * dx + dy * dy + 1.0).sqrt() * 1.99)).clamp(0.0, 1.0);
            let k = 0.35 + 0.65 * light * (0.7 + 0.3 * (1.0 + at(i, j) / range));
            px.push(Color32::from_rgb((222.0 * k) as u8, (178.0 * k) as u8, (124.0 * k) as u8));
        }
    }
    ColorImage::new([f.nx, f.ny], px)
}

impl MixWin {
    fn new(stored: Option<&Value>) -> (Self, usize) {
        let (m, lost) = stored.and_then(rm::load).unwrap_or_default();
        let w = MixWin {
            saved: key(&m),
            brush: Brush::new(&m),
            sel: (!m.parts.is_empty()).then(|| m.parts.len() - 1),
            m,
            show: Show::Top,
            cache: Cache::default(),
            prev: None,
            tex: None,
            scene: None,
            view: MeshView::default(),
            mat: crate::modelwin::view_mat(&Settings::load()),
            drag: None,
            note: None,
            busy: None,
        };
        (w, lost)
    }

    /// neues Teil in die Mitte, höchstens so groß wie die Fläche
    fn add(&mut self, mut p: Part, tx: &Texts) -> bool {
        if self.m.parts.len() >= rm::MAX_PARTS {
            self.note = Some(tx.tv("rmx.full", &[("n", rm::MAX_PARTS.to_string())]));
            return false;
        }
        let k = (self.m.w / p.w).min(self.m.h / p.h).min(1.0);
        if k < 1.0 {
            // passt nicht auf die Fläche: verkleinern, die Höhe geht bei Modellen mit (dort ist sie ein echtes Maß)
            (p.w, p.h) = ((p.w * k * 100.0).round() / 100.0, (p.h * k * 100.0).round() / 100.0);
            if p.src.is_gray() && p.smooth == 0.0 {
                p.height = (p.height * k * 100.0).round() / 100.0;
            }
            if matches!(p.src, Src::Form(_)) {
                p.height = (p.height * k * 100.0).round() / 100.0;
                p.band = (p.band * k).max(0.5);
                p.form.pitch = (p.form.pitch * k).max(0.5);
            }
            p.height = p.height.clamp(rm::HEIGHT.0, rm::HEIGHT.1);
        }
        (p.x, p.y) = (self.m.w / 2.0, self.m.h / 2.0);
        self.m.parts.push(p);
        self.sel = Some(self.m.parts.len() - 1);
        self.note = None;
        true
    }

    fn preview(&mut self, ctx: &egui::Context) {
        let brush = self.show == Show::Brush;
        let mut k = key(&self.m);
        if brush {
            k.push('#');
        }
        if !(brush && self.brush.take_fresh()) && self.prev.as_ref().is_some_and(|p| p.0 == k) {
            return;
        }
        // beim Malen feiner und mit kräftigerem Schatten, damit man kleine Unebenheiten sieht
        let r = if brush { self.brush.field(&self.m, &parts_key(&self.m), &mut self.cache) } else { rm::build(&self.m, rc::PREVIEW_CELLS, &mut self.cache) };
        let r = r.map(|d| (d.field, d.flat));
        let img = r.as_ref().map(|(f, _)| shaded(f, if brush { 2.0 } else { 1.0 }));
        match (img, &mut self.tex) {
            (Some(i), Some(t)) => t.set(i, TextureOptions::LINEAR),
            (i, t) => *t = i.map(|i| ctx.load_texture("relief-mix", i, TextureOptions::LINEAR)),
        }
        self.scene = None;
        self.prev = Some((k, r));
    }

    fn field(&self) -> Option<&(relief::HeightField, bool)> {
        self.prev.as_ref().and_then(|p| p.1.as_ref())
    }

    fn start(&mut self, ctx: &egui::Context) {
        let (m, ctx2, (txc, rx)) = (self.m.clone(), ctx.clone(), mpsc::channel());
        std::thread::spawn(move || {
            let _ = txc.send(full(&m));
            ctx2.request_repaint();
        });
        self.busy = Some(rx);
    }

    fn ui(&mut self, ctx: &egui::Context, tx: &Texts, n_sel: usize) -> Act {
        self.preview(ctx);
        let mut act = Act::None;
        let mut open = true;
        let busy = self.busy.is_some();
        let win = theme::window(tx.t("rmx.title")).id(egui::Id::unique("relief-mix")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            let stage = theme::fit(ctx, STAGE, vec2(400.0, 280.0));
            ui.set_width(330.0 + 14.0 + stage.x);
            ui.add(egui::Label::new(RichText::new(tx.t("rmx.hint")).color(MUTED)).wrap());
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(330.0);
                    ui.add_enabled_ui(!busy, |ui| theme::roll_area(ui, "rmx-left", theme::tall(ctx, 520.0, 50.0)).show(ui, |ui| {
                        ui.set_width(316.0);
                        if self.show == Show::Brush {
                            self.brush.panel(ui, tx, &mut self.m, self.note.as_deref());
                        } else {
                            self.left(ui, tx, n_sel, &mut act);
                        }
                    }));
                });
                ui.add_space(14.0);
                ui.vertical(|ui| self.stage(ui, tx, busy, stage));
            });
            let ok = !busy && self.field().is_some_and(|f| !f.1);
            let label = if busy { tx.t("rlf.building") } else { crate::imgwin::no_icons(&tx.t("rlf.next")) };
            let (c, n) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &label, ok, |_| {});
            if c {
                act = Act::Close;
            }
            if n {
                act = Act::Next;
            }
        });
        self.brush.over = win.is_some_and(|w| ctx.input(|i| i.pointer.latest_pos()).is_some_and(|p| w.response.rect.contains(p)));
        if !open {
            act = Act::Close;
        }
        if !matches!(act, Act::None) {
            self.brush.release(&mut self.m);
        }
        act
    }

    fn left(&mut self, ui: &mut egui::Ui, tx: &Texts, n_sel: usize, act: &mut Act) {
        theme::section(ui, &tx.t("rmx.area"));
        for (k, wide) in [("rlf.width", true), ("rlf.height", false)] {
            let v = if wide { self.m.w } else { self.m.h };
            if let Some(v) = num_row(ui, &tx.t(k), "", v, 1.0, "mm") {
                let v = v.clamp(rm::SIZE.0, rm::SIZE.1);
                *(if wide { &mut self.m.w } else { &mut self.m.h }) = v;
            }
        }
        if let Some(v) = num_row(ui, &tx.t("rlf.base"), &tx.t("rlf.baseTip"), self.m.base, 0.5, "mm") {
            self.m.base = v.clamp(0.0, 500.0);
        }
        choice(ui, tx, "detail", "rlf.detail", &mut self.m.detail, &[("low", "rlf.detail.low"), ("mid", "rlf.detail.mid"), ("high", "rlf.detail.high")]);

        theme::section(ui, &tx.t("rmx.parts"));
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("+ {}", tx.t("rmx.file"))).on_hover_text(tx.t("rmx.fileTip")).clicked() {
                *act = Act::File;
            }
            if ui.add_enabled(n_sel > 0, egui::Button::new(format!("+ {}", tx.t("rmx.sel")))).on_hover_text(tx.t("rmx.selTip")).on_disabled_hover_text(tx.t("rlf.noClosed")).clicked() {
                *act = Act::Selection;
            }
            for (src, k) in [(Src::Rect, "rmx.rect"), (Src::Oval, "rmx.oval"), (Src::Frame, "rmx.frame")] {
                if ui.button(format!("+ {}", tx.t(k))).clicked() {
                    let frame = matches!(src, Src::Frame);
                    let s = if frame { [self.m.w, self.m.h] } else { [(self.m.w * 0.4).round().max(1.0), (self.m.h * 0.4).round().max(1.0)] };
                    let mut p = Part::new(tx.t(k), src, s[0], s[1]);
                    p.keep = false;
                    if frame {
                        p.band = (s[0].min(s[1]) * 0.08).round().max(1.0);
                    }
                    self.add(p, tx);
                }
            }
            ui.menu_button(format!("+ {}", tx.t("rmx.form")), |ui| {
                for (k, n) in rf::KINDS {
                    if ui.button(tx.t(&format!("rmx.f.{n}"))).on_hover_text(tx.t(&format!("rmx.f.{n}Tip"))).clicked() {
                        *act = Act::Form(k);
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(tx.t("rmx.formTip"));
        });
        if let Some(n) = &self.note {
            ui.add(egui::Label::new(RichText::new(n).color(WARNING)).wrap());
        }
        ui.add_space(4.0);
        self.list(ui, tx);
        if let Some(i) = self.sel.filter(|i| *i < self.m.parts.len()) {
            values(ui, tx, &mut self.m.parts[i]);
        }
    }

    /// oben in der Liste = zuletzt daraufgesetzt
    fn list(&mut self, ui: &mut egui::Ui, tx: &Texts) {
        let n = self.m.parts.len();
        if n == 0 {
            ui.label(RichText::new(tx.t("rmx.none")).color(MUTED));
            return;
        }
        let (mut swap, mut gone, mut twin) = (None, None, None);
        for i in (0..n).rev() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let p = &mut self.m.parts[i];
                    crate::controls::check(ui, &mut p.on, "").on_hover_text(tx.t("rmx.on"));
                    let name = if p.name.is_empty() { tx.t("rmx.part") } else { p.name.clone() };
                    let text = egui::Button::new(RichText::new(name).color(if p.on { TEXT } else { MUTED })).selected(self.sel == Some(i)).truncate();
                    if ui.add_sized(vec2(164.0, 24.0), text).clicked() {
                        self.sel = if self.sel == Some(i) { None } else { Some(i) };
                    }
                    if ui.add_enabled(i + 1 < n, egui::Button::new("▲")).on_hover_text(tx.t("rmx.up")).clicked() {
                        swap = Some((i, i + 1));
                    }
                    if ui.add_enabled(i > 0, egui::Button::new("▼")).on_hover_text(tx.t("rmx.down")).clicked() {
                        swap = Some((i, i - 1));
                    }
                    if ui.add_enabled(n < rm::MAX_PARTS, egui::Button::new("+")).on_hover_text(tx.t("rmx.copy")).clicked() {
                        twin = Some(i);
                    }
                    if ui.button("×").on_hover_text(tx.t("rmx.del")).clicked() {
                        gone = Some(i);
                    }
                });
            });
        }
        if let Some((a, b)) = swap {
            self.m.parts.swap(a, b);
            self.sel = Some(b);
        }
        if let Some(i) = twin {
            let mut p = self.m.parts[i].clone();
            p.x += 5.0;
            p.y -= 5.0;
            self.m.parts.insert(i + 1, p);
            self.sel = Some(i + 1);
        }
        if let Some(i) = gone {
            self.m.parts.remove(i);
            self.sel = self.sel.filter(|s| *s != i).map(|s| if s > i { s - 1 } else { s });
        }
    }

    fn stage(&mut self, ui: &mut egui::Ui, tx: &Texts, busy: bool, size: egui::Vec2) {
        let views = [(Show::Top, tx.t("rmx.top")), (Show::Brush, tx.t("rbr.brush")), (Show::Three, "3D".into())];
        ui.horizontal(|ui| {
            let items: Vec<(String, bool)> = views.iter().map(|(v, t)| (t.clone(), self.show == *v)).collect();
            if let Some(k) = crate::pagelook::segmented_pad(ui, &items, 14.0, 26.0).filter(|_| !busy) {
                self.brush.release(&mut self.m);
                self.show = views[k].0;
            }
            if self.show == Show::Brush && self.brush.zoomed() && ui.button(tx.t("cm.zoomFit")).clicked() {
                self.brush.fit();
            }
        });
        ui.add_space(6.0);
        if self.show == Show::Three {
            if self.scene.is_none() {
                let (base, mat) = (self.m.base, self.mat.clone());
                self.scene = Some(self.field().map(|(f, _)| relief_scene(f, relief::field_range(f) + base, &mat)).unwrap_or_default());
            }
            let items = self.scene.as_ref().map(|s| s.items()).unwrap_or_default();
            self.view.ui(ui, size, &items, &[]);
        } else if self.show == Show::Brush {
            let f = self.prev.as_ref().and_then(|p| p.1.as_ref()).map(|(f, _)| (f, relief::field_range(f)));
            let n = self.m.brush.len();
            if self.brush.stage(ui, tx, &mut self.m, size, busy, self.tex.as_ref(), f) {
                self.note = Some(tx.t("rbr.full"));
            } else if self.m.brush.len() != n {
                self.note = None;
            }
        } else {
            self.top(ui, busy, size);
        }
        match self.field() {
            Some((f, flat)) => {
                let d = relief::field_range(f);
                let (nx, ny) = relief::grid_for(self.m.w, self.m.h, rc::detail_cells(&self.m.detail).unwrap_or(600.0));
                let n = |v: f64, k: usize| crate::jsmath::to_fixed(v, k);
                let v = [("w", n(self.m.w, 1)), ("h", n(self.m.h, 1)), ("d", n(d, 2)), ("t", n(d + self.m.base, 2)), ("nx", nx.to_string()), ("ny", ny.to_string())];
                ui.label(RichText::new(tx.tv("rlf.sizeInfo", &v)).color(TEXT));
                if *flat {
                    ui.label(RichText::new(tx.t("rmx.flat")).color(WARNING));
                }
            }
            None if self.show == Show::Brush => drop(ui.label(RichText::new(tx.t("rbr.empty")).color(MUTED))),
            None if !self.m.parts.is_empty() => drop(ui.label(RichText::new(tx.t("rmx.flat")).color(WARNING))),
            None => drop(ui.label(RichText::new(tx.t("rmx.dragHint")).color(MUTED))),
        }
    }

    /// Fläche von oben mit den Rahmen der Teile
    fn top(&mut self, ui: &mut egui::Ui, busy: bool, size: egui::Vec2) {
        let (r, resp) = ui.allocate_exact_size(size, if busy { Sense::hover() } else { Sense::click_and_drag() });
        let p = ui.painter_at(r);
        p.rect_filled(r, 10.0, theme::BG_INPUT);
        let k = ((r.width() - 40.0) as f64 / self.m.w).min((r.height() - 40.0) as f64 / self.m.h);
        let size = vec2((self.m.w * k) as f32, (self.m.h * k) as f32);
        let area = Rect::from_center_size(r.center(), size);
        let scr = |(x, y): (f64, f64)| pos2(area.min.x + (x * k) as f32, area.max.y - (y * k) as f32);
        let mm = |q: Pos2| ((q.x - area.min.x) as f64 / k, (area.max.y - q.y) as f64 / k);
        match &self.tex {
            Some(t) => drop(p.image(t.id(), area, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE)),
            None => drop(p.rect_filled(area, 0.0, Color32::from_rgb(180, 144, 100))),
        }
        p.rect_stroke(area, 0.0, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Outside);
        let handle = |q: &Part| scr(q.world(q.w / 2.0, -q.h / 2.0));

        if resp.drag_started_by(egui::PointerButton::Primary) || resp.clicked() {
            if let Some(q) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
                let (x, y) = mm(q);
                let grip = self.sel.filter(|&i| self.m.parts.get(i).is_some_and(|q2| q2.on && handle(q2).distance(q) < 12.0));
                self.drag = match grip {
                    Some(i) => {
                        let q = &self.m.parts[i];
                        Some(Drag::Size(i, [q.w, q.h, (x - q.x).hypot(y - q.y)]))
                    }
                    None => {
                        // liegt das gewählte Teil unter der Maus, bleibt es gewählt (sonst käme man an verdeckte nicht heran)
                        let keep = self.sel.filter(|&i| resp.dragged() && inside(&self.m.parts, i, x, y));
                        self.sel = keep.or_else(|| rm::pick(&self.m, x, y));
                        self.sel.map(|i| Drag::Move(i, [x - self.m.parts[i].x, y - self.m.parts[i].y]))
                    }
                };
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            if let (Some(d), Some(q)) = (self.drag, resp.interact_pointer_pos()) {
                let (x, y) = mm(q);
                drag_to(&mut self.m, d, x, y);
            }
        } else {
            self.drag = None;
        }

        let hot = resp.hover_pos().filter(|_| !busy);
        for (i, q) in self.m.parts.iter().enumerate().filter(|(_, q)| q.on) {
            let on = self.sel == Some(i);
            let (a, b) = (q.w / 2.0, q.h / 2.0);
            let c = [(-a, -b), (a, -b), (a, b), (-a, b)].map(|(u, v)| scr(q.world(u, v)));
            if on {
                p.add(egui::Shape::closed_line(c.to_vec(), Stroke::new(3.0, Color32::from_black_alpha(110))));
                p.add(egui::Shape::closed_line(c.to_vec(), Stroke::new(1.6, ACCENT)));
                p.circle(handle(q), 5.5, Color32::WHITE, Stroke::new(2.0, ACCENT));
            } else if hot.is_some_and(|h| { let (x, y) = mm(h); rm::pick(&self.m, x, y) == Some(i) }) {
                p.add(egui::Shape::closed_line(c.to_vec(), Stroke::new(1.0, Color32::from_white_alpha(170))));
            }
        }
        if let Some(h) = hot {
            let (x, y) = mm(h);
            if self.sel.and_then(|i| self.m.parts.get(i)).is_some_and(|q| q.on && handle(q).distance(h) < 12.0) {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe);
            } else if rm::pick(&self.m, x, y).is_some() {
                ui.ctx().set_cursor_icon(if self.drag.is_some() { CursorIcon::Grabbing } else { CursorIcon::Grab });
            }
        }
    }
}

fn inside(parts: &[Part], i: usize, x: f64, y: f64) -> bool {
    parts.get(i).filter(|p| p.on).is_some_and(|p| {
        let (u, v) = p.local(x, y);
        u.abs() <= p.w / 2.0 && v.abs() <= p.h / 2.0
    })
}

/// Maus an der Stelle x, y (mm): Teil schieben (auf 0,1 mm) oder von der Mitte aus größer ziehen
fn drag_to(m: &mut Mix, d: Drag, x: f64, y: f64) {
    let r = |v: f64| (v * 10.0).round() / 10.0;
    match d {
        Drag::Move(i, [ax, ay]) => {
            let (w, h) = (m.w, m.h);
            if let Some(p) = m.parts.get_mut(i) {
                // die Mitte bleibt auf der Fläche, so geht kein Teil verloren
                (p.x, p.y) = (r((x - ax).clamp(0.0, w)), r((y - ay).clamp(0.0, h)));
            }
        }
        Drag::Size(i, [w, h, far]) => {
            if let Some(p) = m.parts.get_mut(i).filter(|_| far > 1e-6) {
                let k = ((x - p.x).hypot(y - p.y) / far).clamp((rm::SIZE.0 / w.min(h)).min(1.0), (rm::SIZE.1 / w.max(h)).max(1.0));
                (p.w, p.h) = (r(w * k).max(rm::SIZE.0), r(h * k).max(rm::SIZE.0));
            }
        }
    }
}

/// volles Raster mit Netz für das Fenster 3D-Fräsen; None = nichts zu fräsen
fn full(m: &Mix) -> Option<(Preset, Vec<f32>)> {
    let d = rm::build(m, rc::detail_cells(&m.detail)?, &mut Cache::default()).filter(|d| !d.flat)?;
    let thick = (relief::field_range(&d.field) + m.base) * 100.0;
    let thick = thick.round() / 100.0;
    let small = rm::build(m, rc::PREVIEW_CELLS, &mut Cache::default()).map(|d| relief::preview_tris(&d.field, -thick)).unwrap_or_default();
    Some((Preset { x0: None, y0: None, thick, pos: relief::field_to_mesh(&d.field), field: d.field }, small))
}

fn choice(ui: &mut egui::Ui, tx: &Texts, id: &str, label: &str, now: &mut String, opts: &[(&str, &str)]) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(tx.t(label)).color(TEXT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let shown = opts.iter().find(|o| o.0 == now).map_or(String::new(), |o| tx.t(o.1));
            crate::controls::combo(("rmx", id)).selected_text(shown).show_ui(ui, |ui| {
                for (v, k) in opts {
                    if ui.selectable_label(now == v, tx.t(k)).clicked() {
                        *now = (*v).into();
                    }
                }
            });
        });
    });
}

/// Werte des gewählten Teils
fn values(ui: &mut egui::Ui, tx: &Texts, p: &mut Part) {
    theme::section(ui, &tx.t("rmx.part"));
    ui.add(theme::line(&mut p.name).char_limit(60).desired_width(f32::INFINITY));
    ui.add_space(4.0);
    let items: Vec<(String, bool)> = rm::MODES.iter().map(|(m, k)| (tx.t(&format!("rmx.mode.{k}")), p.mode == *m)).collect();
    if let Some(i) = crate::pagelook::segmented_pad(ui, &items, 9.0, 28.0) {
        p.mode = rm::MODES[i].0;
    }
    let k = rm::MODES.iter().find(|m| m.0 == p.mode).map_or("add", |m| m.1);
    ui.add(egui::Label::new(RichText::new(tx.t(&format!("rmx.mode.{k}Tip"))).font(theme::font(9.6, W::Regular)).color(MUTED)).wrap());
    ui.add_space(2.0);
    let row = |ui: &mut egui::Ui, key: &str, tip: &str, v: &mut f64, lo: f64, hi: f64, step: f64, unit: &str| {
        let tip = if tip.is_empty() { String::new() } else { tx.t(tip) };
        if let Some(x) = num_row(ui, &tx.t(key), &tip, *v, step, unit) {
            *v = x.clamp(lo, hi);
        }
    };
    row(ui, if p.mode == Mode::Cut { "rmx.depth" } else { "rmx.height" }, "", &mut p.height, rm::HEIGHT.0, rm::HEIGHT.1, 0.1, "mm");
    if p.mode == Mode::Max {
        row(ui, "rmx.lift", "rmx.liftTip", &mut p.lift, -200.0, 200.0, 0.1, "mm");
    }
    if p.src.is_gray() {
        crate::controls::check(ui, &mut p.invert, tx.t("rlf.invert"));
        row(ui, "rlf.smooth", "rlf.smoothTip", &mut p.smooth, 0.0, 50.0, 0.1, "mm");
        row(ui, "rlf.cutoff", "rlf.cutoffTip", &mut p.cutoff, 0.0, 0.95, 0.05, "");
        row(ui, "rmx.fade", "rmx.fadeTip", &mut p.fade, 0.0, 500.0, 0.5, "mm");
    } else if let Src::Form(f) = &p.src {
        let f = f.clone();
        let o = &mut p.form;
        let list = |ui: &mut egui::Ui, id: &str, v: &mut String, l: &[&str]| {
            let k: Vec<String> = l.iter().map(|n| format!("rmx.f.{id}.{n}")).collect();
            let l: Vec<(&str, &str)> = l.iter().zip(&k).map(|(a, b)| (*a, b.as_str())).collect();
            choice(ui, tx, id, &format!("rmx.f.{id}"), v, &l);
        };
        let rail = matches!(f.kind, Kind::Rail | Kind::Two);
        if rail && o.pattern != "braid" {
            list(ui, "section", &mut o.section, &rf::SECTIONS[..if f.has_own() { 6 } else { 5 }]);
        }
        if f.kind == Kind::Rail {
            // die Linie bleibt, wo sie ist: das Teil wächst mit
            let old = p.band;
            row(ui, "rmx.band", "", &mut p.band, 0.5, 500.0, 0.5, "mm");
            p.w = (p.w + p.band - old).clamp(rm::SIZE.0, rm::SIZE.1);
            p.h = (p.h + p.band - old).clamp(rm::SIZE.0, rm::SIZE.1);
        }
        if rail && f.has_ends() {
            list(ui, "ends", &mut o.ends, &rf::ENDS);
        }
        if f.kind != Kind::Bowl {
            list(ui, "pattern", &mut o.pattern, &rf::PATTERNS[..if rail { 3 } else { 2 }]);
            if o.pattern != "none" {
                row(ui, "rmx.f.pitch", "rmx.f.pitchTip", &mut o.pitch, 0.5, 5000.0, 1.0, "mm");
            }
        }
        if f.kind == Kind::Two {
            crate::controls::check(ui, &mut o.follow, tx.t("rmx.f.follow")).on_hover_text(tx.t("rmx.f.followTip"));
        }
        crate::controls::check(ui, &mut o.swap, tx.t("rmx.f.swap")).on_hover_text(tx.t("rmx.f.swapTip"));
        row(ui, "rlf.smooth", "rlf.vSmoothTip", &mut p.smooth, 0.0, 50.0, 0.1, "mm");
    } else {
        choice(ui, tx, "profile", "rlf.profile", &mut p.profile, &[("round", "rlf.profile.round"), ("slope", "rlf.profile.slope"), ("dome", "rlf.profile.dome")]);
        row(ui, "rlf.vWidth", "rlf.vWidthTip", &mut p.edge, 0.0, 500.0, 0.1, "mm");
        row(ui, "rlf.smooth", "rlf.vSmoothTip", &mut p.smooth, 0.0, 50.0, 0.1, "mm");
        if matches!(p.src, Src::Frame) {
            row(ui, "rmx.band", "", &mut p.band, 0.5, 500.0, 0.5, "mm");
        }
    }
    theme::section(ui, &tx.t("rmx.place"));
    row(ui, "rmx.x", "rmx.xyTip", &mut p.x, -10000.0, 10000.0, 0.5, "mm");
    row(ui, "rmx.y", "rmx.xyTip", &mut p.y, -10000.0, 10000.0, 0.5, "mm");
    row(ui, "rmx.rot", "", &mut p.rot, -360.0, 360.0, 1.0, "°");
    for (k, wide) in [("rlf.width", true), ("rlf.height", false)] {
        if let Some(v) = num_row(ui, &tx.t(k), "", if wide { p.w } else { p.h }, 0.5, "mm") {
            p.resize(wide, v);
        }
    }
    crate::controls::check(ui, &mut p.keep, tx.t("rlf.keep"));
    crate::controls::check(ui, &mut p.mirror, tx.t("rmx.mirror"));
}

/// Datei → Teil: Bild (Breite 60 mm) oder 3D-Modell (echte Maße, von oben gesehen)
fn part_of_file(tx: &Texts, name: &str, bytes: &[u8]) -> Result<Part, String> {
    let title = crate::reliefwin::strip_ext(name).to_string();
    if crate::modelcore::is_model(name) {
        let (m, _) = crate::modelcore::read(tx, name, bytes)?;
        let pos = crate::modelcore::view_positions(&m.welded, "top")?;
        let (px, w, h, size) = relief::mesh_top_gray(&pos, rm::SIDE).ok_or_else(|| tx.t("rlf.modelFlat"))?;
        let g = Gray::new(px, w, h, true).ok_or_else(|| tx.t("rlf.modelFlat"))?;
        let mut p = Part::new(title, Src::Gray(g), size[0], size[1]);
        (p.height, p.smooth) = (((size[2] * 100.0).round() / 100.0).clamp(rm::HEIGHT.0, rm::HEIGHT.1), 0.0);
        return Ok(p);
    }
    let d = crate::depthimg::read(bytes).map_err(|e| e.text(tx))?;
    let (w, h) = (d.w as f64, d.h as f64);
    let g = Gray::new(d.gray, d.w, d.h, d.fine).ok_or_else(|| tx.t("rmx.badImage"))?;
    Ok(Part::new(title, Src::Gray(g), 60.0, (6000.0 * h / w).round() / 100.0))
}

impl App {
    /// Befehl „Relief zusammensetzen“ (nur Fräse). true = das Fenster ist offen
    pub(crate) fn mix_open(&mut self) -> bool {
        if self.project.bed_mode(self.project.active) != "mill" {
            self.log(self.tx.t("rlf.onlyMill"));
            return false;
        }
        if self.iw.mix.is_none() {
            let (w, lost) = MixWin::new(self.project.data.get(rm::KEY));
            if lost > 0 {
                self.log(self.tx.tv("rmx.lost", &[("n", lost.to_string())]));
            }
            self.iw.mix = Some(w);
        }
        true
    }

    /// Knopf im Relief-Fenster: das Relief so, wie es dort steht, wird ein Teil der Zusammenstellung
    pub(crate) fn mix_take(&mut self, name: &str, f: &relief::HeightField) -> bool {
        let range = relief::field_range(f);
        if range <= 0.0 || !self.mix_open() {
            return false;
        }
        // Bild: Zeile 0 oben
        let px = (0..f.ny).rev().flat_map(|j| f.z[j * f.nx..(j + 1) * f.nx].iter()).map(|z| (1.0 + *z as f64 / range) as f32).collect();
        let Some(g) = Gray::new(px, f.nx, f.ny, true) else { return false };
        let mut p = Part::new(crate::reliefwin::strip_ext(name).into(), Src::Gray(g), f.w, f.h);
        (p.height, p.smooth) = (((range * 100.0).round() / 100.0).clamp(rm::HEIGHT.0, rm::HEIGHT.1), 0.0);
        self.iw.mix.as_mut().is_some_and(|w| w.add(p, &self.tx))
    }

    /// Knopf „Mit dem Pinsel nacharbeiten“ im Relief-Fenster: das Relief wird ein Teil, der Pinsel liegt bereit. Ist die
    /// Zusammenstellung noch leer, bekommt sie Maße und Material vom Relief
    pub(crate) fn mix_brush(&mut self, name: &str, f: &relief::HeightField, base: f64, detail: &str) -> bool {
        if !self.mix_open() {
            return false;
        }
        let Some(w) = &mut self.iw.mix else { return false };
        let empty = w.m.is_empty();
        if empty {
            (w.m.w, w.m.h) = (f.w.clamp(rm::SIZE.0, rm::SIZE.1), f.h.clamp(rm::SIZE.0, rm::SIZE.1));
            w.m.base = base.clamp(0.0, 500.0);
            w.m.detail = detail.into();
            w.brush = Brush::new(&w.m);
        }
        if !self.mix_take(name, f) {
            return false;
        }
        if let Some(w) = &mut self.iw.mix {
            w.show = Show::Brush;
            w.note = (!empty).then(|| self.tx.t("rbr.joined"));
        }
        true
    }

    /// Strg+Z und Strg+Y, solange der Pinsel offen ist und die Maus über dem Fenster steht. false = nicht von hier
    pub(crate) fn mix_step(&mut self, back: bool) -> bool {
        let Some(w) = self.iw.mix.as_mut().filter(|w| w.show == Show::Brush && w.brush.over && w.busy.is_none()) else { return false };
        w.brush.step(&mut w.m, back);
        true
    }

    fn mix_files(&mut self, w: &mut MixWin) {
        let image: Vec<String> = crate::import::dialog_exts(&crate::import::IMAGE);
        // STEP rechnet lange und im Hintergrund: geht über das Import-Fenster und „Als Teil übernehmen“
        let model: Vec<String> = crate::import::dialog_exts(&crate::modelcore::EXTS.into_iter().filter(|e| !e.starts_with("st") || *e == "stl").collect::<Vec<_>>());
        let all: Vec<&str> = image.iter().chain(&model).map(String::as_str).collect();
        let files = crate::filedlg::FileDialog::new().set_title(self.tx.t("rmx.fileTip")).add_filter(self.tx.t("rmx.file"), &all).pick_files();
        for f in files.unwrap_or_default() {
            self.mix_file(w, &f);
        }
    }

    fn mix_file(&mut self, w: &mut MixWin, f: &std::path::Path) {
        let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let r = match std::fs::metadata(f).map(|m| m.len()) {
            Ok(n) if n > crate::import::MAX_FILE => Err(self.tx.t("svg.errTooBig")),
            _ => std::fs::read(f).map_err(|e| e.to_string()).and_then(|b| part_of_file(&self.tx, &name, &b)),
        };
        match r {
            Ok(p) => drop(w.add(p, &self.tx)),
            Err(e) => w.note = Some(crate::simtab::clean_line(&format!("{name}: {e}"))),
        }
    }

    fn mix_selection(&mut self, w: &mut MixWin) {
        let shapes = self.ed.selected(&self.project);
        let (loops, open) = rc::selection_loops(&shapes);
        match Src::loops(&loops) {
            Some((src, [a, b])) => {
                w.add(Part::new(self.tx.t("rmx.shapes"), src, a, b), &self.tx);
                if open > 0 {
                    self.log(self.tx.tv("rlf.openSkipped", &[("n", open.to_string())]));
                }
            }
            None => w.note = Some(self.tx.t("rlf.noClosed")),
        }
    }

    /// Die in der Zeichnung gewählten Linien werden eine 3D-Form
    fn mix_form(&mut self, w: &mut MixWin, kind: Kind) {
        let mut lines = vec![];
        for s in self.ed.selected(&self.project).iter().filter(|s| s["type"] != "image") {
            let closed = crate::shapes::is_closed_shape(s);
            for p in crate::shapes::shape_to_paths(s) {
                let k = crate::project::MM_TO_PX;
                lines.push(rf::Line { pts: p.pts.iter().map(|q| relief::VPt { x: q.x / k, y: q.y / k }).collect(), closed: closed || p.closed });
            }
        }
        match rf::make(kind, &lines, BAND) {
            Ok(m) => {
                let own = m.form.has_own();
                let n = rf::KINDS.iter().find(|k| k.0 == kind).map_or("rail", |k| k.1);
                let mut p = Part::new(self.tx.t(&format!("rmx.f.{n}Name")), Src::Form(std::sync::Arc::new(m.form)), m.w, m.h);
                (p.band, p.rot, p.height) = (BAND, (m.rot * 100.0).round() / 100.0, m.height.unwrap_or(4.0));
                p.form.pitch = if kind == Kind::Column { (m.w / 6.0).round().max(1.0) } else { 2.0 * BAND };
                if own {
                    p.form.section = "own".into();
                }
                w.add(p, &self.tx);
            }
            Err(k) => w.note = Some(self.tx.t(k)),
        }
    }

    /// jedes Bild
    pub(crate) fn mix_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.iw.mix.take() else { return };
        if let Some(rx) = &w.busy {
            match rx.try_recv() {
                Ok(Some((p, small))) => {
                    self.mix_keep(&mut w);
                    let name = self.tx.t("rmx.name");
                    return self.open_relief_cam(name, p, small);
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                    w.busy = None;
                    w.note = Some(self.tx.tv("rlf.error", &[("e", "-".into())]));
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            }
        }
        let n_sel = self.ed.sel.len();
        let act = w.ui(ctx, &self.tx, n_sel);
        // erst nach dem Loslassen: beim Ziehen nicht für jeden Schritt die Bilder ins Projekt schreiben
        if !ctx.input(|i| i.pointer.any_down()) || matches!(act, Act::Close) {
            self.mix_keep(&mut w);
        }
        match act {
            Act::None => {}
            Act::Close => return,
            Act::Next => {
                w.note = None;
                w.start(ctx);
            }
            Act::File => self.mix_files(&mut w),
            Act::Selection => self.mix_selection(&mut w),
            Act::Form(k) => self.mix_form(&mut w, k),
        }
        self.iw.mix = Some(w);
    }

    /// Stand ins Projekt; ohne Teile steht dort nichts
    fn mix_keep(&mut self, w: &mut MixWin) {
        let k = key(&w.m);
        if k == w.saved {
            return;
        }
        w.saved = k;
        if w.m.is_empty() {
            self.project.data.shift_remove(rm::KEY);
        } else {
            self.project.data.insert(rm::KEY.into(), rm::save(&w.m));
        }
    }

    /// Bild fürs Handbuch und zur Prüfung (lookscene.rs): Stand als JSON, Dateien dazu, 3D
    pub(crate) fn mix_scene(&mut self, s: &Value) {
        if s["mix"].is_object() {
            self.project.data.insert(rm::KEY.into(), s["mix"].clone());
        }
        if !self.mix_open() {
            return;
        }
        let Some(mut w) = self.iw.mix.take() else { return };
        for f in s["files"].as_array().into_iter().flatten() {
            self.mix_file(&mut w, std::path::Path::new(f["path"].as_str().unwrap_or("")));
            if let Some(p) = w.m.parts.last_mut() {
                for (k, v) in [("x", &mut p.x), ("y", &mut p.y), ("w", &mut p.w), ("h", &mut p.h), ("height", &mut p.height), ("cutoff", &mut p.cutoff)] {
                    *v = f[k].as_f64().unwrap_or(*v);
                }
            }
        }
        if s["selection"] == true {
            self.mix_selection(&mut w);
        }
        if let Some(k) = rf::KINDS.iter().find(|k| s["form"] == k.1) {
            self.mix_form(&mut w, k.0);
            if let (Some(p), Some(o)) = (w.m.parts.last_mut(), s["opts"].as_object()) {
                for (k, v) in [("section", &mut p.form.section), ("ends", &mut p.form.ends), ("pattern", &mut p.form.pattern)] {
                    if let Some(t) = o.get(k).and_then(Value::as_str) {
                        *v = t.into();
                    }
                }
            }
        }
        w.show = if s["three"] == true { Show::Three } else if s["brush"].is_object() { Show::Brush } else { Show::Top };
        if let Some(t) = crate::reliefbrush::TOOLS.iter().find(|t| s["brush"]["tool"] == t.1) {
            w.brush.tool = t.0;
        }
        w.brush.d = s["brush"]["d"].as_f64().unwrap_or(w.brush.d);
        if let (Some(x), Some(y)) = (s["brush"]["at"][0].as_f64(), s["brush"]["at"][1].as_f64()) {
            w.brush.look = Some([x, y]);
        }
        w.sel = s["sel"].as_u64().map(|i| i as usize).or(w.sel);
        if s["next"] == true {
            w.start(&egui::Context::default());
        }
        self.iw.mix = Some(w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win() -> MixWin {
        MixWin::new(None).0
    }

    #[test]
    fn parts_come_in_the_middle_and_fit() {
        let tx = Texts::new("en");
        let mut w = win();
        assert!(w.add(Part::new("a".into(), Src::Rect, 400.0, 100.0), &tx));
        let p = &w.m.parts[0];
        assert_eq!((p.x, p.y, p.w, p.h, w.sel), (75.0, 50.0, 150.0, 37.5, Some(0)));
        for _ in 0..40 {
            w.add(Part::new("b".into(), Src::Oval, 10.0, 10.0), &tx);
        }
        assert_eq!(w.m.parts.len(), rm::MAX_PARTS);
        assert!(w.note.is_some());
    }

    #[test]
    fn dragging_moves_and_resizes() {
        let tx = Texts::new("en");
        let mut w = win();
        w.add(Part::new("a".into(), Src::Rect, 40.0, 20.0), &tx);
        drag_to(&mut w.m, Drag::Move(0, [5.0, 0.0]), 45.04, 30.0);
        assert_eq!((w.m.parts[0].x, w.m.parts[0].y), (40.0, 30.0));
        // weit daneben: die Mitte bleibt auf der Fläche
        drag_to(&mut w.m, Drag::Move(0, [0.0, 0.0]), 900.0, -900.0);
        assert_eq!((w.m.parts[0].x, w.m.parts[0].y), (150.0, 0.0));
        drag_to(&mut w.m, Drag::Size(0, [40.0, 20.0, 10.0]), 150.0, 20.0);
        assert_eq!((w.m.parts[0].w, w.m.parts[0].h), (80.0, 40.0));
        drag_to(&mut w.m, Drag::Size(0, [40.0, 20.0, 10.0]), 150.0, 0.0);
        assert!(w.m.parts[0].h >= rm::SIZE.0);
        drag_to(&mut w.m, Drag::Move(9, [0.0, 0.0]), 1.0, 1.0);
    }

    #[test]
    fn a_model_keeps_its_real_size() {
        // Pyramide 20 × 20, 8 hoch
        let c = [[0.0, 0.0, 0.0], [20.0, 0.0, 0.0], [20.0, 20.0, 0.0], [0.0, 20.0, 0.0]];
        let mut s = String::from("solid p\n");
        for i in 0..4 {
            s += "facet normal 0 0 1\nouter loop\n";
            for v in [c[i], c[(i + 1) % 4], [10.0, 10.0, 8.0]] {
                s += &format!("vertex {} {} {}\n", v[0], v[1], v[2]);
            }
            s += "endloop\nendfacet\n";
        }
        s += "endsolid p\n";
        let p = part_of_file(&Texts::new("en"), "berg.stl", s.as_bytes()).unwrap();
        assert_eq!((p.name.as_str(), p.w, p.h, p.height), ("berg", 20.0, 20.0, 8.0));
        let mut w = win();
        w.add(p, &Texts::new("en"));
        let (pre, small) = full(&w.m).unwrap();
        assert!((pre.thick - 11.0).abs() < 0.1, "{}", pre.thick);
        assert!(!small.is_empty() && pre.pos.len() == (pre.field.nx - 1) * (pre.field.ny - 1) * 18);
        assert!(part_of_file(&Texts::new("en"), "x.png", b"nonsense").is_err());
    }

    #[test]
    fn the_window_draws() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let tx = Texts::new("de");
        let mut w = win();
        w.add(Part::new("a".into(), Src::Frame, 150.0, 100.0), &tx);
        for show in [Show::Top, Show::Brush, Show::Three] {
            w.show = show;
            for _ in 0..2 {
                ctx.run_ui(Default::default(), |ui| drop(w.ui(&ui.ctx().clone(), &tx, 0))).textures_delta.clear();
            }
        }
        assert!(w.field().is_some_and(|f| !f.1) && w.scene.is_some());
        assert_eq!(shaded(&w.field().unwrap().0, 1.0).pixels().len(), w.field().unwrap().0.z.len());
    }
}
