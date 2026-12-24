//! BILD FREISTELLEN – Fenster zur Rechnung cutout.rs: Zauberstab, Lasso und Pinsel nehmen den Hintergrund weg oder holen
//! etwas zurück. Aufgerufen aus „Bild einfügen“ (danach geht es dort weiter) und aus dem Objekt-Reiter eines Bildes.
use crate::cutout::{Cut, P};
use crate::picture::{self, Rgba};
use crate::reliefwin::num_row;
use crate::texts::Texts;
use crate::theme::{self, ACCENT, MUTED, WARNING, W};
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, CursorIcon, Key, PointerButton, Pos2, Rect, RichText, Sense, Stroke, StrokeKind};
use std::sync::Arc;

/// größer wird nicht gerechnet (das Nachzeichnen nimmt auch höchstens 2000 Punkte)
const SIDE: f64 = 2000.0;
const ZOOM: (f64, f64) = (1.0, 16.0);
const VIEW: egui::Vec2 = egui::Vec2::new(620.0, 500.0);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Wand,
    Lasso,
    Brush,
}
const TOOLS: [(Tool, &str); 3] = [(Tool::Wand, "wand"), (Tool::Lasso, "lasso"), (Tool::Brush, "brush")];

/// wohin das Ergebnis geht
#[derive(Clone, PartialEq, Debug)]
pub enum To {
    /// zurück zur Frage „Bild einfügen“
    Choose,
    /// in die Bild-Form mit dieser Kennung
    Shape(String),
}

#[derive(PartialEq)]
enum Fresh {
    No,
    Part([usize; 4]),
    All,
}

pub struct CutWin {
    name: String,
    /// die Datei, wie sie kam (für „Abbrechen“)
    bytes: Arc<Vec<u8>>,
    img: Rgba,
    cut: Cut,
    to: To,
    tool: Tool,
    back: bool,
    tol: f64,
    joined: bool,
    outside: bool,
    /// Breite des Pinsels in Prozent der langen Seite
    size: f64,
    soft: bool,
    tex: Option<egui::TextureHandle>,
    fresh: Fresh,
    zoom: f64,
    mid: P,
    ring: Vec<P>,
    /// Ecken schon vor dem laufenden Ziehen gesetzt
    corners: bool,
    last: Option<P>,
    over: bool,
}

/// Punkt fürs Zeigen: Was weg ist, liegt blass auf einem Schachbrett
fn shown(p: &[u8], keep: bool, dark: bool) -> Color32 {
    let a = p[3] as u32;
    let white = |v: u8| (v as u32 * a + 255 * (255 - a)) / 255;
    let c = [white(p[0]), white(p[1]), white(p[2])];
    let c = if keep {
        c
    } else {
        let b = if dark { 176 } else { 222 };
        c.map(|v| (v * 16 + b * 84) / 100)
    };
    Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8)
}

impl CutWin {
    pub fn new(name: String, bytes: Arc<Vec<u8>>, img: Rgba, to: To) -> CutWin {
        let k = (SIDE / img.w.max(img.h) as f64).min(1.0);
        let small = |v: u32| ((v as f64 * k).round() as u32).max(1);
        let img = picture::resize(&img, small(img.w), small(img.h));
        let cut = Cut::new(&img.px, img.w as usize, img.h as usize);
        CutWin {
            name,
            bytes,
            mid: [img.w as f64 / 2.0, img.h as f64 / 2.0],
            img,
            cut,
            to,
            tool: Tool::Wand,
            back: false,
            tol: 15.0,
            joined: true,
            outside: true,
            size: 4.0,
            soft: false,
            tex: None,
            fresh: Fresh::All,
            zoom: 1.0,
            ring: vec![],
            corners: false,
            last: None,
            over: false,
        }
    }

    /// Szene für Bilder (lookscene.rs): Hintergrund weg, Werkzeug, Lasso-Linie
    pub fn look(&mut self, tool: &str, auto: bool) {
        if let Some(t) = TOOLS.iter().find(|t| t.1 == tool) {
            self.tool = t.0;
        }
        if auto {
            self.cut.step();
            self.cut.background(self.tol);
            self.fresh = Fresh::All;
        }
        if self.tool == Tool::Lasso {
            let (w, h) = (self.img.w as f64, self.img.h as f64);
            self.ring = (0..34).map(|i| (i as f64 * 0.17).sin_cos()).map(|(s, c)| [w * (0.5 + 0.42 * c), h * (0.5 + 0.42 * s)]).collect();
        }
    }

    fn image(&self, r: [usize; 4]) -> egui::ColorImage {
        let (w, block) = (self.cut.w, (self.cut.w.max(self.cut.h) / 70).max(1));
        let mut px = Vec::with_capacity((r[2] - r[0]) * (r[3] - r[1]));
        for y in r[1]..r[3] {
            for x in r[0]..r[2] {
                let i = y * w + x;
                px.push(shown(&self.img.px[i * 4..i * 4 + 4], self.cut.mask[i] > 0, (x / block + y / block) % 2 == 0));
            }
        }
        egui::ColorImage::new([r[2] - r[0], r[3] - r[1]], px)
    }

    fn paint(&mut self, ctx: &egui::Context) {
        let o = egui::TextureOptions::LINEAR;
        let all = [0, 0, self.cut.w, self.cut.h];
        match (std::mem::replace(&mut self.fresh, Fresh::No), &mut self.tex) {
            (Fresh::No, Some(_)) => {}
            (Fresh::Part(r), Some(_)) => {
                let i = self.image(r);
                if let Some(t) = self.tex.as_mut().filter(|_| r[2] > r[0] && r[3] > r[1]) {
                    t.set_partial([r[0], r[1]], i, o);
                }
            }
            _ => self.tex = Some(ctx.load_texture("cut-out", self.image(all), o)),
        }
    }

    pub fn step(&mut self, back: bool) {
        if back {
            self.cut.back();
        } else {
            self.cut.forth();
        }
        self.fresh = Fresh::All;
    }

    /// eine Änderung mit Schritt im Verlauf; ändert sie nichts, bleibt der Verlauf, wie er war
    fn act(&mut self, f: impl FnOnce(&mut Cut) -> usize) {
        let before = self.cut.mask.clone();
        if f(&mut self.cut) > 0 {
            let now = std::mem::replace(&mut self.cut.mask, before);
            self.cut.step();
            self.cut.mask = now;
            self.fresh = Fresh::All;
        }
    }

    fn close_ring(&mut self, back: bool) {
        let ring = std::mem::take(&mut self.ring);
        self.corners = false;
        let outside = self.outside && !back;
        self.act(|c| c.lasso(&ring, outside, back));
    }

    fn stage(&mut self, ui: &mut egui::Ui, size: egui::Vec2) {
        let (r, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.over = resp.hovered();
        let p = ui.painter_at(r);
        p.rect_filled(r, 10.0, theme::BG_INPUT);
        let (w, h) = (self.cut.w as f64, self.cut.h as f64);
        let fit = ((r.width() - 24.0) as f64 / w).min((r.height() - 24.0) as f64 / h);
        // Mausrad zoomt um die Maus, rechte oder mittlere Taste schiebt
        let hover = resp.hover_pos();
        if let Some(q) = hover {
            let by = ui.input(|i| (i.smooth_scroll_delta.y as f64 * 0.004).exp() * i.zoom_delta() as f64);
            let to = (self.zoom * by).clamp(ZOOM.0, ZOOM.1);
            if to != self.zoom {
                let k = 1.0 / (fit * self.zoom) - 1.0 / (fit * to);
                self.mid[0] += (q.x - r.center().x) as f64 * k;
                self.mid[1] += (q.y - r.center().y) as f64 * k;
                self.zoom = to;
            }
        }
        let k = fit * self.zoom;
        if [PointerButton::Secondary, PointerButton::Middle].iter().any(|b| resp.dragged_by(*b)) {
            let d = resp.drag_delta();
            self.mid[0] -= d.x as f64 / k;
            self.mid[1] -= d.y as f64 / k;
        }
        for (c, (len, view)) in self.mid.iter_mut().zip([(w, r.width()), (h, r.height())]) {
            let half = (view as f64 - 24.0) / k / 2.0;
            *c = if len <= 2.0 * half + 1e-9 { len / 2.0 } else { c.clamp(half, len - half) };
        }
        let mid = self.mid;
        let scr = |q: P| r.center() + vec2(((q[0] - mid[0]) * k) as f32, ((q[1] - mid[1]) * k) as f32);
        let px = |q: Pos2| [mid[0] + (q.x - r.center().x) as f64 / k, mid[1] + (q.y - r.center().y) as f64 / k];

        // Umschalt dreht um: wegnehmen ↔ zurückholen
        let back = self.back != ui.input(|i| i.modifiers.shift);
        let rad = self.size / 200.0 * w.max(h);
        let moved = || ui.input(|i| i.events.iter().filter_map(|e| if let egui::Event::PointerMoved(q) = e { Some(px(*q)) } else { None }).collect::<Vec<P>>());
        let origin = || ui.input(|i| i.pointer.press_origin()).map(px);
        let left = PointerButton::Primary;
        match self.tool {
            Tool::Wand => {
                if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.clicked()).map(px) {
                    if q[0] >= 0.0 && q[1] >= 0.0 && q[0] < w && q[1] < h {
                        let (tol, joined) = (self.tol, self.joined);
                        self.act(|c| c.wand(q[0] as usize, q[1] as usize, tol, joined, back));
                    }
                }
            }
            Tool::Lasso => {
                if resp.drag_started_by(left) {
                    self.corners = !self.ring.is_empty();
                    self.ring.extend(origin());
                }
                if resp.dragged_by(left) {
                    for q in moved() {
                        if self.ring.last().is_none_or(|l| (l[0] - q[0]).hypot(l[1] - q[1]) * k > 2.0) {
                            self.ring.push(q);
                        }
                    }
                }
                if resp.drag_stopped_by(left) && !self.corners {
                    self.close_ring(back);
                }
                if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.clicked()).map(px) {
                    let near = self.ring.len() > 2 && (self.ring[0][0] - q[0]).hypot(self.ring[0][1] - q[1]) * k < 10.0;
                    if near || resp.double_clicked() {
                        self.close_ring(back);
                    } else {
                        self.ring.push(q);
                    }
                }
            }
            Tool::Brush => {
                if resp.drag_started_by(left) || (resp.clicked() && self.last.is_none()) {
                    if let Some(q) = origin().or(resp.interact_pointer_pos().map(px)) {
                        self.cut.step();
                        let part = self.cut.brush(q, q, rad, back);
                        self.touch(part);
                        self.last = Some(q);
                    }
                }
                if let Some(mut a) = self.last {
                    for q in moved() {
                        let part = self.cut.brush(a, q, rad, back);
                        self.touch(part);
                        a = q;
                    }
                    self.last = resp.dragged_by(left).then_some(a);
                }
            }
        }
        self.paint(ui.ctx());

        let area = Rect::from_two_pos(scr([0.0, 0.0]), scr([w, h]));
        if let Some(t) = &self.tex {
            p.image(t.id(), area, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        p.rect_stroke(area, 0.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Outside);
        if !self.ring.is_empty() {
            let mut l: Vec<Pos2> = self.ring.iter().map(|q| scr(*q)).collect();
            if !resp.dragged_by(left) {
                l.extend(hover);
            }
            p.add(egui::Shape::line(l.clone(), Stroke::new(3.0, Color32::from_white_alpha(200))));
            p.add(egui::Shape::line(l, Stroke::new(1.5, ACCENT)));
            p.circle(scr(self.ring[0]), 4.0, Color32::WHITE, Stroke::new(1.5, ACCENT));
        }
        if let Some(q) = hover {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            if self.tool == Tool::Brush {
                let rad = ((rad * k) as f32).max(1.5);
                p.circle_stroke(q, rad, Stroke::new(2.6, Color32::from_black_alpha(130)));
                p.circle_stroke(q, rad, Stroke::new(1.3, Color32::WHITE));
            }
        }
    }

    /// geändertes Stück fürs Zeigen merken
    fn touch(&mut self, r: [usize; 4]) {
        self.fresh = match self.fresh {
            Fresh::All => Fresh::All,
            Fresh::No => Fresh::Part(r),
            Fresh::Part(o) => Fresh::Part([o[0].min(r[0]), o[1].min(r[1]), o[2].max(r[2]), o[3].max(r[3])]),
        };
    }

    fn panel(&mut self, ui: &mut egui::Ui, tx: &Texts) {
        let small = |ui: &mut egui::Ui, t: String| drop(ui.add(egui::Label::new(RichText::new(t).font(theme::font(10.0, W::Regular)).color(MUTED)).wrap()));
        if ui.add(egui::Button::new(tx.t("eng.bg")).min_size(vec2(ui.available_width(), 28.0))).on_hover_text(tx.t("cot.autoTip")).clicked() {
            let tol = self.tol;
            self.act(|c| c.background(tol));
        }
        ui.add_space(6.0);
        for (t, k) in TOOLS {
            if crate::controls::radio_value(ui, &mut self.tool, t, tx.t(&format!("cot.{k}"))).on_hover_text(tx.t(&format!("cot.{k}Tip"))).clicked() {
                self.ring.clear();
            }
        }
        ui.add_space(4.0);
        small(ui, tx.t(&format!("cot.{}Tip", TOOLS.iter().find(|t| t.0 == self.tool).map_or("wand", |t| t.1))));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (v, k) in [(false, "cot.take"), (true, "cot.back")] {
                ui.selectable_value(&mut self.back, v, tx.t(k)).on_hover_text(tx.t("cot.actTip"));
            }
        });
        ui.add_space(6.0);
        let num = |ui: &mut egui::Ui, key: &str, v: &mut f64, (lo, hi): (f64, f64), unit: &str| {
            if let Some(x) = num_row(ui, &tx.t(key), &tx.t(&format!("{key}Tip")), *v, 1.0, unit) {
                *v = x.clamp(lo, hi);
            }
        };
        match self.tool {
            Tool::Brush => num(ui, "cot.size", &mut self.size, (0.5, 40.0), "%"),
            _ => num(ui, "cot.tol", &mut self.tol, (1.0, 100.0), ""),
        }
        match self.tool {
            Tool::Wand => drop(crate::controls::check(ui, &mut self.joined, tx.t("cot.joined")).on_hover_text(tx.t("cot.joinedTip"))),
            Tool::Lasso => drop(ui.add_enabled(!self.back, crate::controls::Check::new(&mut self.outside, tx.t("cot.outside"))).on_hover_text(tx.t("cot.outsideTip"))),
            Tool::Brush => {}
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let can = self.cut.can();
            for (back, on, k) in [(true, can.0, "rbr.undo"), (false, can.1, "rbr.redo")] {
                if ui.add_enabled(on, egui::Button::new(tx.t(k))).clicked() {
                    self.step(back);
                }
            }
            if ui.button(tx.t("cot.tidy")).on_hover_text(tx.t("cot.tidyTip")).clicked() {
                let min = (self.cut.w * self.cut.h / 2000).max(9);
                self.act(|c| c.tidy(min));
            }
            if ui.button(tx.t("cot.invert")).on_hover_text(tx.t("cot.invertTip")).clicked() {
                self.act(|c| {
                    c.invert();
                    1
                });
            }
        });
        ui.add_space(4.0);
        crate::controls::check(ui, &mut self.soft, tx.t("cot.soft")).on_hover_text(tx.t("cot.softTip"));
        ui.add_space(6.0);
        small(ui, tx.t("cot.keys"));
    }

    /// Ergebnis: Bild mit Durchsichtigkeit; None = nichts übrig
    pub fn finish(&self) -> Option<Rgba> {
        let soft = if self.soft { (self.cut.w.max(self.cut.h) / 300).max(1) } else { 0 };
        let (px, w, h) = self.cut.finish(&self.img.px, soft, self.to == To::Choose)?;
        Some(Rgba { w: w as u32, h: h as u32, px })
    }
}

/// PNG mit Durchsichtigkeit
pub fn png(img: &Rgba) -> Vec<u8> {
    use image::ImageEncoder;
    let mut buf = Vec::new();
    let _ = image::codecs::png::PngEncoder::new(&mut buf).write_image(&img.px, img.w, img.h, image::ExtendedColorType::Rgba8);
    buf
}

/// auf schwarzen Grund: Beim Relief liegt Schwarz ganz unten, der entfernte Hintergrund soll nicht hoch stehen
pub fn on_black(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut img = picture::decode(bytes).ok()?;
    for p in img.px.chunks_exact_mut(4) {
        let a = p[3] as u32;
        (0..3).for_each(|k| p[k] = (p[k] as u32 * a / 255) as u8);
        p[3] = 255;
    }
    Some(png(&img))
}

impl App {
    pub(crate) fn open_cut_out(&mut self, name: String, bytes: Arc<Vec<u8>>, to: To) {
        match picture::decode(&bytes) {
            Ok(img) => self.iw.cut = Some(CutWin::new(name, bytes, img, to)),
            Err(f) => {
                self.image_fail(&name, &f);
                if to == To::Choose {
                    self.iw.ask_again(name, bytes, false);
                }
            }
        }
    }

    /// Bild-Form an Stelle `i` freistellen
    pub(crate) fn cut_out_shape(&mut self, i: usize) {
        let Some(s) = self.project.shapes().get(i) else { return };
        let (id, name) = (s["id"].as_str().unwrap_or("").to_string(), s["source"].as_str().unwrap_or("").to_string());
        match picture::src_bytes(s["img"]["src"].as_str().unwrap_or("")) {
            Ok(b) => self.open_cut_out(name, Arc::new(b), To::Shape(id)),
            Err(f) => self.image_fail(&name, &f),
        }
    }

    /// Strg+Z und Strg+Y im Fenster „Freistellen“. false = nicht von hier
    pub(crate) fn cut_step(&mut self, back: bool) -> bool {
        self.iw.cut.as_mut().filter(|w| w.over).map(|w| w.step(back)).is_some()
    }

    pub(crate) fn cut_out_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.iw.cut.take() else { return };
        let tx = &self.tx;
        let (mut open, mut cancel, mut done) = (true, false, false);
        let title = format!("{} – {}", tx.t("cot.title"), crate::simtab::clean_line(&w.name));
        crate::theme::window(title).id(egui::Id::unique("cut-out")).open(&mut open).collapsible(false).resizable(false).default_width(930.0).show(ctx, |ui| {
            let size = theme::fit(ctx, VIEW, egui::vec2(350.0, 180.0));
            ui.horizontal_top(|ui| {
                w.stage(ui, size);
                ui.add_space(8.0);
                theme::column(ui, 270.0, theme::room(ctx).height() - 180.0, |ui| w.panel(ui, tx));
            });
            let share = w.cut.share();
            let (t, col) = if share == 0.0 { (tx.t("cot.none"), WARNING) } else { (tx.tv("cot.left", &[("p", crate::jsmath::to_fixed((share * 100.0).max(1.0), 0))]), MUTED) };
            ui.label(RichText::new(t).color(col));
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t("eng.apply")), share > 0.0, |_| {});
            cancel = c;
            done = k;
        });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            // erst die angefangene Lasso-Linie, dann das Fenster
            if w.ring.is_empty() {
                cancel = true;
            } else {
                w.ring.clear();
            }
        }
        if !open || cancel {
            if w.to == To::Choose {
                self.iw.ask_again(w.name, w.bytes, false);
            }
        } else if done {
            self.cut_out_done(w);
        } else {
            self.iw.cut = Some(w);
        }
    }

    fn cut_out_done(&mut self, w: CutWin) {
        let Some(img) = w.finish() else { return };
        match &w.to {
            To::Choose => self.iw.ask_again(w.name, Arc::new(png(&img)), true),
            To::Shape(id) => {
                if self.put_cut_out(id, &img) {
                    let m = self.tx.t("cot.done");
                    self.log(m);
                }
            }
        }
    }

    /// Bild einer Form ersetzen, ein Schritt im Verlauf. false = die Form gibt es nicht mehr
    fn put_cut_out(&mut self, id: &str, img: &Rgba) -> bool {
        let Some(i) = self.project.shapes().iter().position(|s| picture::is_image(s) && s["id"].as_str() == Some(id)) else { return false };
        let flat = picture::over_white(img);
        let src = picture::data_url(&flat);
        if src.is_empty() {
            return false;
        }
        self.imgs.prime(&src, picture::Source::of(&flat));
        let before = self.project.shapes().to_vec();
        if let Some(s) = self.project.shapes_mut().get_mut(i) {
            s["img"]["src"] = src.into();
            s["img"]["pw"] = img.w.into();
            s["img"]["ph"] = img.h.into();
        }
        self.ed.record_since(&mut self.project, before);
        self.refresh(false);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mug() -> CutWin {
        let b = crate::samplewin::png("mug");
        let img = picture::decode(&b).unwrap();
        CutWin::new("mug.png".into(), Arc::new(b), img, To::Choose)
    }

    #[test]
    fn background_goes_and_the_rest_is_cropped() {
        let mut w = mug();
        let (iw, ih) = (w.img.w, w.img.h);
        w.look("wand", true);
        let share = w.cut.share();
        assert!(share > 0.05 && share < 0.9, "{share}");
        let r = w.finish().unwrap();
        assert!(r.w <= iw && r.h <= ih && r.px.chunks_exact(4).any(|p| p[3] == 0) && r.px.chunks_exact(4).any(|p| p[3] == 255));
        // der Weg über die PNG-Datei behält die Durchsichtigkeit; beim Relief wird sie schwarz
        let again = picture::decode(&png(&r)).unwrap();
        assert_eq!(again, r);
        let i = r.px.chunks_exact(4).position(|p| p[3] == 0).unwrap();
        assert_eq!(picture::decode(&on_black(&png(&r)).unwrap()).unwrap().px[i * 4..i * 4 + 4], [0, 0, 0, 255]);
        // in einer Form bleibt die Größe, sonst stimmte ihr Platz nicht mehr
        w.to = To::Shape("a".into());
        let r = w.finish().unwrap();
        assert_eq!((r.w, r.h), (iw, ih));
    }

    #[test]
    fn nothing_changed_is_no_step() {
        let mut w = mug();
        w.act(|c| c.lasso(&[], false, false));
        assert_eq!(w.cut.can(), (false, false));
        w.outside = false;
        w.ring = vec![[10.0, 10.0], [60.0, 10.0], [60.0, 60.0]];
        w.close_ring(false);
        assert_eq!(w.cut.can(), (true, false));
        assert!(w.ring.is_empty() && w.cut.mask[20 * w.cut.w + 40] == 0);
        w.step(true);
        assert!((w.cut.share() - 1.0).abs() < 1e-9 && w.cut.can() == (false, true));
        // zurückholen heißt immer: was in der Linie liegt
        w.cut.mask.fill(0);
        w.outside = true;
        w.ring = vec![[10.0, 10.0], [60.0, 10.0], [60.0, 60.0]];
        w.close_ring(true);
        assert!(w.cut.mask[20 * w.cut.w + 40] == 255 && w.cut.mask[0] == 0);
    }

    #[test]
    fn touched_parts_grow_together() {
        let mut w = mug();
        w.touch([1, 2, 3, 4]);
        assert!(w.fresh == Fresh::All);
        w.fresh = Fresh::No;
        w.touch([5, 6, 9, 9]);
        w.touch([2, 7, 6, 12]);
        assert!(w.fresh == Fresh::Part([2, 6, 9, 12]));
    }

    #[test]
    fn all_texts_exist() {
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for k in ["title", "open", "openTip", "ready", "wand", "wandTip", "lasso", "lassoTip", "brush", "brushTip", "take", "back", "actTip", "tol", "tolTip", "joined", "joinedTip", "outside", "outsideTip", "size", "sizeTip", "autoTip", "tidy", "tidyTip", "invert", "invertTip", "soft", "softTip", "keys", "left", "none", "done"] {
                let k = format!("cot.{k}");
                assert_ne!(tx.t(&k), k, "{l}");
            }
        }
    }
}
