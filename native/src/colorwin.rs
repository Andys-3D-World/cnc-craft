//! BILD FARBIG NACHZEICHNEN – Fenster zur Rechnung colortrace.rs: Anzahl der Farben, welche davon Formen werden, nebeneinander
//! (passen lückenlos zusammen) oder als Schichten übereinander. Gerechnet wird im Hintergrund. Jede Farbe kommt auf Wunsch auf
//! ihre eigene Zeichen-Ebene (drawlayers.rs), so lässt sie sich einzeln ausblenden und fertigen.
use crate::colortrace::{self as ct, Labels, Net, Prep};
use crate::drawlayers as dl;
use crate::imgwin::TRACE_SIDE;
use crate::jsmath::to_fixed;
use crate::theme::MUTED;
use crate::{picture, App};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Stroke};
use std::sync::{mpsc, Arc};

/// Abstand der Farben, wenn sie getrennt nebeneinander liegen
const GAP: f64 = 6.0;
/// ab so vielen Punkten wird gewarnt (Foto statt Logo)
const MANY: usize = 40_000;

type Rings = Vec<(usize, Vec<(Vec<crate::importplt::Pt>, bool)>)>;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    /// None = Vorschlag des Programms
    n: Option<usize>,
    min: f64,
    smooth: f64,
}

struct Done {
    key: Key,
    prep: Arc<Prep>,
    labels: Labels,
    net: Net,
}

pub struct ColorWin {
    name: String,
    img: Arc<picture::Rgba>,
    prep: Option<Arc<Prep>>,
    key: Key,
    width: f64,
    on: Vec<bool>,
    stacked: bool,
    apart: bool,
    layers: bool,
    done: Option<Done>,
    rx: Option<mpsc::Receiver<Done>>,
    /// Umrisse zur Wahl der Farben
    rings: Option<(Vec<bool>, bool, Arc<Rings>)>,
    tex: Option<egui::TextureHandle>,
    orig: Option<egui::TextureHandle>,
}

impl ColorWin {
    pub fn new(name: String, img: &picture::Rgba) -> Self {
        let k = 1f64.min(TRACE_SIDE / img.w.max(img.h) as f64);
        let side = |v: u32| 1f64.max((v as f64 * k).round()) as u32;
        let img = picture::resize(img, side(img.w), side(img.h));
        let width = (img.w as f64 / 10.0).clamp(20.0, 200.0).round();
        ColorWin {
            name,
            img: Arc::new(img),
            prep: None,
            key: Key { n: None, min: 30.0, smooth: 1.0 },
            width,
            on: vec![],
            stacked: false,
            apart: false,
            layers: true,
            done: None,
            rx: None,
            rings: None,
            tex: None,
            orig: None,
        }
    }

    /// Werte für ein Bild (lookscene.rs)
    pub fn look(&mut self, s: &serde_json::Value) {
        self.stacked = s["stacked"] == true;
        self.apart = s["apart"] == true;
        self.key.n = s["n"].as_u64().map(|n| n as usize);
        self.take(calc(&self.img, None, self.key));
    }

    /// Ergebnis abholen; hat sich etwas geändert, neu rechnen (immer nur eine Rechnung zugleich)
    fn step(&mut self, ctx: &egui::Context) {
        if let Some(d) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.rx = None;
            self.take(d);
        }
        if self.rx.is_none() && self.done.as_ref().is_none_or(|d| d.key != self.key) {
            let (tx, rx) = mpsc::channel();
            let (img, prep, key, ctx) = (self.img.clone(), self.prep.clone(), self.key, ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(calc(&img, prep, key));
                ctx.request_repaint();
            });
            self.rx = Some(rx);
        }
    }

    fn take(&mut self, d: Done) {
        // andere Anzahl = andere Farben: der Hintergrund bleibt weg, alles andere wird eine Form
        if self.done.as_ref().is_none_or(|o| o.key.n != d.key.n) {
            let l = &d.labels;
            self.on = (0..l.colors.len()).map(|i| l.colors.len() == 1 || Some(i) != l.background).collect();
        }
        self.prep = Some(d.prep.clone());
        self.done = Some(d);
        self.rings = None;
        self.tex = None;
    }

    fn rings(&mut self) -> Arc<Rings> {
        if let Some((on, st, r)) = &self.rings {
            if *on == self.on && *st == self.stacked {
                return r.clone();
            }
        }
        let r = Arc::new(self.done.as_ref().map(|d| ct::layers(&d.labels, &d.net, &self.on, self.stacked)).unwrap_or_default());
        self.rings = Some((self.on.clone(), self.stacked, r.clone()));
        self.tex = None;
        r
    }

    fn ready(&self) -> bool {
        self.done.as_ref().is_some_and(|d| d.key == self.key)
    }

    /// Umrisse in mm, Y nach oben; getrennt = jede Farbe für sich in Reihen aufs Bett
    fn to_mm(&self, r: &Rings, bed: [f64; 2]) -> Vec<Vec<(Vec<[f64; 2]>, bool)>> {
        let Some(d) = &self.done else { return vec![] };
        let s = self.width.max(1.0) / d.labels.w as f64;
        let h = d.labels.h as f64;
        let mut out: Vec<Vec<(Vec<[f64; 2]>, bool)>> = r.iter().map(|(_, l)| l.iter().map(|(p, hole)| (p.iter().map(|q| [q.x * s, (h - q.y) * s]).collect(), *hole)).collect()).collect();
        if self.apart {
            let boxes: Vec<[f64; 4]> = out
                .iter()
                .map(|l| l.iter().flat_map(|q| &q.0).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]))
                .collect();
            let sizes: Vec<(f64, f64)> = boxes.iter().map(|b| (b[2] - b[0], b[3] - b[1])).collect();
            let (at, ..) = crate::slotparts::layout_parts(&sizes, bed[0] - 2.0 * GAP, GAP);
            for ((l, b), a) in out.iter_mut().zip(&boxes).zip(&at) {
                for q in l.iter_mut().flat_map(|q| &mut q.0) {
                    *q = [q[0] - b[0] + a[0] + GAP, q[1] - b[1] + a[1] + GAP];
                }
            }
        }
        out
    }
}

fn calc(img: &picture::Rgba, prep: Option<Arc<Prep>>, key: Key) -> Done {
    let (w, h) = (img.w as usize, img.h as usize);
    let prep = prep.unwrap_or_else(|| Arc::new(ct::prepare(&img.px, w, h)));
    let mut labels = ct::segment(&prep, key.n.unwrap_or(prep.auto), key.min as usize);
    let fine = ct::fine_steps(w, h);
    if fine > 1 {
        labels = ct::refine(&prep, &labels, fine);
    }
    let net = Net::new(&labels, key.smooth, fine);
    Done { key, prep, labels, net }
}

pub fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Vorschau: jede Fläche in ihrer Farbe, was keine Form wird, nur angedeutet
fn result_image(l: &Labels, on: &[bool]) -> egui::ColorImage {
    let paper = [0xf4u8; 3];
    let pal: Vec<Color32> = l
        .colors
        .iter()
        .zip(on)
        .map(|(c, on)| {
            let q = [0, 1, 2].map(|i| if *on { c.rgb[i] } else { ((c.rgb[i] as u32 + paper[i] as u32 * 5) / 6) as u8 });
            Color32::from_rgb(q[0], q[1], q[2])
        })
        .collect();
    // höchstens etwa 1000 Punkte breit: feiner zeigt es das Fenster nicht
    let k = l.w.max(l.h).div_ceil(1000).max(1);
    let (w, h) = (l.w.div_ceil(k), l.h.div_ceil(k));
    let px = (0..w * h).map(|i| pal.get(l.of[(i / w * k) * l.w + i % w * k] as usize).copied().unwrap_or(Color32::TRANSPARENT)).collect();
    egui::ColorImage::new([w, h], px)
}

impl App {
    pub(crate) fn open_colors(&mut self, name: String, bytes: &[u8]) {
        match picture::decode(bytes) {
            Ok(img) => self.iw.colors = Some(ColorWin::new(name, &img)),
            Err(f) => self.image_fail(&name, &f),
        }
    }

    pub(crate) fn colors_window(&mut self, ctx: &egui::Context) {
        let Some(cw) = self.iw.colors.as_mut() else { return };
        cw.step(ctx);
        let rings = cw.rings();
        if cw.tex.is_none() {
            if let Some(d) = &cw.done {
                cw.tex = Some(ctx.load_texture("colors-img", result_image(&d.labels, &cw.on), egui::TextureOptions::LINEAR));
            }
        }
        if cw.orig.is_none() {
            let i = &cw.img;
            cw.orig = Some(ctx.load_texture("colors-orig", egui::ColorImage::from_rgba_unmultiplied([i.w as usize, i.h as usize], &i.px), egui::TextureOptions::LINEAR));
        }
        let tx = &self.tx;
        let (mut open, mut done, mut cancel) = (true, false, false);
        let count: usize = rings.iter().map(|q| q.1.len()).sum();
        let points: usize = rings.iter().flat_map(|q| &q.1).map(|r| r.0.len()).sum();
        let title = format!("{} – {} · {} × {} px", tx.t("col.title"), crate::simtab::clean_line(&cw.name), cw.img.w, cw.img.h);
        crate::theme::window(title).id(egui::Id::unique("img-colors")).open(&mut open).collapsible(false).resizable(false).default_width(840.0).show(ctx, |ui| {
            let size = crate::theme::fit(ctx, vec2(520.0, 440.0), vec2(370.0, 220.0));
            let high = crate::theme::room(ctx).height() - 198.0;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(size.x);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
                    let p = ui.painter_at(rect);
                    p.rect_filled(rect, 8, Color32::from_rgb(0xf4, 0xf4, 0xf4));
                    let (w, h) = (cw.img.w as f32, cw.img.h as f32);
                    let s = ((rect.width() - 12.0) / w).min((rect.height() - 12.0) / h);
                    let o = rect.min + vec2((rect.width() - w * s) / 2.0, (rect.height() - h * s) / 2.0);
                    // gedrückt halten = das Bild, wie es war
                    let before = resp.is_pointer_button_down_on() || cw.done.is_none();
                    if let Some(t) = if before { &cw.orig } else { &cw.tex } {
                        p.image(t.id(), Rect::from_min_size(o, vec2(w * s, h * s)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    if let (false, Some(d)) = (before, &cw.done) {
                        let k = w * s / d.labels.w as f32;
                        for (r, _) in rings.iter().flat_map(|q| &q.1) {
                            let mut pts: Vec<Pos2> = r.iter().map(|q| o + vec2(q.x as f32 * k, q.y as f32 * k)).collect();
                            pts.extend(pts.first().copied());
                            p.add(egui::Shape::line(pts, Stroke::new(1.2, Color32::from_rgb(0x20, 0x20, 0x28))));
                        }
                    }
                    if !cw.ready() {
                        egui::Spinner::new().paint_at(ui, Rect::from_center_size(rect.right_top() + vec2(-22.0, 22.0), vec2(20.0, 20.0)));
                    }
                    ui.label(egui::RichText::new(tx.t("col.hold")).color(MUTED));
                });
                ui.add_space(8.0);
                crate::theme::column(ui, 290.0, high, |ui| {
                    let slider = |ui: &mut egui::Ui, key: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, step: f64, dec: usize| {
                        ui.label(egui::RichText::new(format!("{}  {}", tx.t(key), to_fixed(*v, dec))).color(MUTED));
                        ui.add(egui::Slider::new(v, range).step_by(step).show_value(false)).changed()
                    };
                    let mut n = cw.key.n.or(cw.prep.as_ref().map(|p| p.auto)).unwrap_or(4) as f64;
                    if slider(ui, "col.count", &mut n, 1.0..=ct::MAX_COLORS as f64, 1.0, 0) {
                        cw.key.n = Some(n as usize);
                    }
                    ui.add_space(4.0);
                    if let Some(d) = &cw.done {
                        egui::ScrollArea::vertical().id_salt("col-list").max_height(205.0).auto_shrink([false, true]).show(ui, |ui| {
                            for (i, (c, on)) in d.labels.colors.iter().zip(cw.on.iter_mut()).enumerate() {
                                ui.horizontal(|ui| {
                                    crate::controls::check(ui, on, "");
                                    let (r, _) = ui.allocate_exact_size(vec2(26.0, 16.0), Sense::hover());
                                    ui.painter().rect(r, 4, Color32::from_rgb(c.rgb[0], c.rgb[1], c.rgb[2]), Stroke::new(1.0, Color32::from_gray(120)), egui::StrokeKind::Inside);
                                    let back = if d.labels.background == Some(i) { format!(" · {}", tx.t("col.back")) } else { String::new() };
                                    ui.label(format!("{} · {} %{back}", hex(c.rgb), to_fixed(c.share * 100.0, 1)));
                                });
                            }
                        });
                    }
                    ui.add_space(4.0);
                    slider(ui, "trace.smooth", &mut cw.key.smooth, 0.0..=4.0, 0.1, 1);
                    slider(ui, "trace.minArea", &mut cw.key.min, 0.0..=500.0, 5.0, 0);
                    ui.add_space(6.0);
                    crate::controls::radio_value(ui, &mut cw.stacked, false, tx.t("col.beside")).on_hover_text(tx.t("col.besideTip"));
                    crate::controls::radio_value(ui, &mut cw.stacked, true, tx.t("col.stack")).on_hover_text(tx.t("col.stackTip"));
                    ui.add_space(4.0);
                    crate::controls::check(ui, &mut cw.apart, tx.t("col.apart")).on_hover_text(tx.t("col.apartTip"));
                    crate::controls::check(ui, &mut cw.layers, tx.t("col.layers")).on_hover_text(tx.t("col.layersTip"));
                    ui.horizontal(|ui| {
                        ui.label(tx.t("trace.width"));
                        ui.add(crate::calcnum::dv(egui::DragValue::new(&mut cw.width)).range(1.0..=10000.0).speed(1.0).suffix(" mm"));
                    });
                });
            });
            let high = cw.width.max(1.0) * cw.img.h as f64 / cw.img.w as f64;
            ui.label(egui::RichText::new(tx.tv("trace.stats", &[("n", count.to_string()), ("pts", points.to_string()), ("w", to_fixed(cw.width.max(1.0), 1)), ("h", to_fixed(high, 1))])).color(MUTED).monospace());
            if !cw.apart && rings.len() > 1 {
                ui.label(egui::RichText::new(tx.t("col.over")).color(MUTED));
            }
            if points > MANY {
                ui.label(egui::RichText::new(tx.t("col.many")).color(crate::theme::WARNING));
            }
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t("dlg.insert")), cw.ready() && count > 0, |_| {});
            cancel = c;
            done = k;
        });
        if !open || cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.iw.colors = None;
        } else if done {
            self.insert_colors();
        }
    }

    pub(crate) fn insert_colors(&mut self) {
        let Some(mut cw) = self.iw.colors.take() else { return };
        let rings = cw.rings();
        let Some(d) = &cw.done else { return };
        let mut made = crate::import::from_colors(&cw.to_mm(&rings, self.project.bed), &cw.name, &mut self.seed);
        let mut list = None;
        if cw.layers {
            let mut l = dl::of(&self.project);
            if l.is_empty() && self.project.beds.iter().any(|b| !b.is_empty()) {
                l.push(dl::Layer::new(crate::edit::new_id(&mut self.seed), self.layer_nth(1)));
            }
            for (i, ((k, _), shapes)) in rings.iter().zip(&mut made).enumerate() {
                if l.len() >= dl::MAX {
                    break;
                }
                let id = crate::edit::new_id(&mut self.seed);
                l.push(dl::Layer::new(id.clone(), self.tx.tv("col.layerName", &[("n", (i + 1).to_string()), ("c", hex(d.labels.colors[*k].rgb))])));
                shapes.iter_mut().for_each(|s| s[dl::ID] = id.clone().into());
            }
            list = Some(l);
        }
        let new: Vec<_> = made.into_iter().flatten().collect();
        let m = self.tx.tv("col.done", &[("n", rings.len().to_string()), ("s", new.len().to_string()), ("w", to_fixed(cw.width.max(1.0), 1))]);
        self.ed.insert_set(&mut self.project, new, [0.0; 2], None, list.as_deref());
        self.refresh(false);
        self.log(m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mug() -> ColorWin {
        let img = picture::Rgba { w: 200, h: 200, px: crate::samplepics::render("mug", 200) };
        let mut w = ColorWin::new("mug.png".into(), &img);
        let d = calc(&w.img, None, w.key);
        w.take(d);
        w
    }

    #[test]
    fn colours_become_parts_with_holes() {
        let mut w = mug();
        assert_eq!((w.on.len(), w.on.iter().filter(|o| **o).count()), (7, 6));
        w.width = 100.0;
        let r = w.rings();
        let mm = w.to_mm(&r, [400.0, 400.0]);
        assert!(mm.iter().flatten().flat_map(|q| &q.0).all(|q| (0.0..=100.0).contains(&q[0]) && (0.0..=100.0).contains(&q[1])));
        let made = crate::import::from_colors(&mm, "mug.png", &mut 1);
        assert_eq!(made.len(), 6);
        // die rote Tasse hat das Herz als Loch: ein Teil aus zwei Umrissen
        let red = &made[0];
        assert_eq!(red.len(), 2);
        assert_eq!(red.iter().filter(|s| s["millingMode"] == "inside").count(), 1);
        assert!(red[0]["groupId"].is_string() && red[0]["groupId"] == red[1]["groupId"]);
    }

    #[test]
    fn apart_means_no_overlap() {
        let mut w = mug();
        w.width = 100.0;
        w.apart = true;
        let r = w.rings();
        let b: Vec<[f64; 4]> = w.to_mm(&r, [150.0, 400.0]).iter().map(|l| l.iter().flat_map(|q| &q.0).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])).collect();
        for (i, p) in b.iter().enumerate() {
            assert!(p[0] > GAP - 1e-6 && p[1] > GAP - 1e-6 && p[2] <= 150.0);
            assert!(b[i + 1..].iter().all(|q| p[2] <= q[0] || q[2] <= p[0] || p[3] <= q[1] || q[3] <= p[1]));
        }
    }

    #[test]
    fn choice_of_colours_survives_other_settings() {
        let mut w = mug();
        w.on[2] = false;
        w.key.smooth = 2.0;
        let d = calc(&w.img, w.prep.clone(), w.key);
        w.take(d);
        assert!(!w.on[2]);
        w.key.n = Some(3);
        let d = calc(&w.img, w.prep.clone(), w.key);
        w.take(d);
        assert_eq!(w.on.len(), 3);
    }

    #[test]
    fn all_texts_exist() {
        let keys = ["title", "count", "hold", "back", "beside", "besideTip", "stack", "stackTip", "apart", "apartTip", "layers", "layersTip", "layerName", "many", "over", "done"];
        let mut keys: Vec<String> = keys.iter().map(|k| format!("col.{k}")).collect();
        keys.extend(["img.colors", "img.colorsD"].map(String::from));
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
