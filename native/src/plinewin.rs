//! FOTO ALS LINIEN – Fenster zur Rechnung photolines.rs: Wellen, Kreise, Spirale oder eine einzige Linie. Das Ergebnis sind
//! normale Linien auf dem Bett, für Laser, Fräse (z. B. V-Stichel mit fester Tiefe) und Stift. Gerechnet wird im Hintergrund.
use crate::jsmath::to_fixed;
use crate::photolines::{self as pl, Kind, Lines};
use crate::project::MM_TO_PX;
use crate::reliefwin::num_row;
use crate::settings::Settings;
use crate::shapes::Pt;
use crate::theme::{MUTED, TEXT, WARNING};
use crate::{edit, picture, App};
use eframe::egui::{self, vec2, Color32, Sense};
use serde_json::{json, Value};
use std::sync::{mpsc, Arc};

pub const KEY: &str = "cnc_craft_photo_lines";
const KINDS: [(Kind, &str); 4] = [(Kind::Waves, "waves"), (Kind::Circles, "circles"), (Kind::Spiral, "spiral"), (Kind::Single, "single")];
/// so breit (oder hoch) ist die Vorschau in Bildpunkten
const VIEW: usize = 1040;
/// ab so viel Weg (m) wird auf die Zeit hingewiesen
const LONG: f64 = 60.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub o: pl::Opts,
    pub invert: bool,
    /// −1 dunkler … 1 heller
    pub light: f64,
    /// Schwarz und Weiß des Bildes voll ausnutzen
    pub auto: bool,
    /// helle Stellen frei lassen
    pub empty: bool,
    pub depth: f64,
}

impl Set {
    fn new(gw: usize, gh: usize) -> Self {
        let w = 100.0;
        let o = pl::Opts { kind: Kind::Waves, w, h: w * gh as f64 / gw as f64, gap: 1.6, pen: 0.2, wave: 1.4, angle: 0.0, dots: 4000, white: 0.1, round: false };
        Set { o, invert: false, light: 0.0, auto: true, empty: true, depth: 0.5 }
    }

    fn json(&self) -> Value {
        let kind = KINDS.iter().find(|k| k.0 == self.o.kind).map_or("waves", |k| k.1);
        json!({ "kind": kind, "w": self.o.w, "gap": self.o.gap, "pen": self.o.pen, "wave": self.o.wave, "angle": self.o.angle, "dots": self.o.dots,
                "white": self.o.white, "round": self.o.round, "light": self.light, "auto": self.auto, "empty": self.empty, "depth": self.depth })
    }

    /// gemerkte Werte; die Höhe kommt immer aus dem Bild, Umkehren gilt nur für dieses eine
    fn load(&mut self, v: &Value) {
        let ratio = self.o.h / self.o.w;
        let n = |k: &str, to: &mut f64, lo: f64, hi: f64| {
            if let Some(x) = v[k].as_f64().filter(|x| x.is_finite()) {
                *to = x.clamp(lo, hi);
            }
        };
        n("w", &mut self.o.w, 5.0, 3000.0);
        n("gap", &mut self.o.gap, 0.2, 20.0);
        n("pen", &mut self.o.pen, 0.05, 10.0);
        n("wave", &mut self.o.wave, 0.2, 20.0);
        n("angle", &mut self.o.angle, -90.0, 90.0);
        n("white", &mut self.o.white, 0.02, 0.9);
        n("light", &mut self.light, -1.0, 1.0);
        n("depth", &mut self.depth, 0.05, 20.0);
        let mut dots = self.o.dots as f64;
        n("dots", &mut dots, 100.0, pl::MAX_DOTS as f64);
        self.o.dots = dots as usize;
        self.o.h = self.o.w * ratio;
        for (k, b) in [("round", &mut self.o.round), ("auto", &mut self.auto), ("empty", &mut self.empty)] {
            if let Some(x) = v[k].as_bool() {
                *b = x;
            }
        }
        if let Some(k) = KINDS.iter().find(|k| v["kind"] == k.1) {
            self.o.kind = k.0;
        }
    }
}

/// Dunkelheit 0…1 je Bildpunkt aus dem Graubild (0 = schwarz, 255 = weiß)
fn darkness(gray: &[f32], s: &Set) -> Vec<f32> {
    let (mut lo, mut hi) = (0.0f32, 255.0f32);
    if s.auto {
        let mut n = [0usize; 256];
        gray.iter().for_each(|g| n[g.clamp(0.0, 255.0) as usize] += 1);
        let edge = gray.len() / 100;
        let find = |up: bool| {
            let mut sum = 0;
            (0..256).map(|i| if up { i } else { 255 - i }).find(|&i| {
                sum += n[i];
                sum > edge
            })
        };
        let (a, b) = (find(true).unwrap_or(0) as f32, find(false).unwrap_or(255) as f32);
        // ein fast einfarbiges Bild nicht aufblasen
        if b - a > 20.0 {
            (lo, hi) = (a, b);
        }
    }
    let gamma = 2f32.powf(s.light as f32 * 1.5);
    gray.iter()
        .map(|g| {
            let v = ((g - lo) / (hi - lo)).clamp(0.0, 1.0);
            (if s.invert { v } else { 1.0 - v }).powf(gamma)
        })
        .collect()
}

pub struct Done {
    set: Set,
    lines: Lines,
    pic: egui::ColorImage,
}

fn calc(gray: &[f32], gw: usize, gh: usize, s: &Set) -> Done {
    let d = darkness(gray, s);
    let mut o = s.o.clone();
    if !s.empty {
        o.white = 0.0;
    }
    let lines = pl::run(&pl::sampler(&d, gw, gh, o.w, o.h), &o);
    let pic = paint(&lines, &o);
    Done { set: s.clone(), lines, pic }
}

/// Linien in echter Strichbreite (mindestens ein Bildpunkt) als Bild
fn paint(l: &Lines, o: &pl::Opts) -> egui::ColorImage {
    let k = VIEW as f64 / o.w.max(o.h);
    let (w, h) = (((o.w * k) as usize).max(1), ((o.h * k) as usize).max(1));
    let r = (o.pen * k / 2.0).max(0.55);
    let mut ink = vec![0u8; w * h];
    let mut seg = |a: [f64; 2], b: [f64; 2]| {
        let [a, b] = [a, b].map(|p| [p[0] * k, (o.h - p[1]) * k]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let span = |p: f64, q: f64, n: usize| ((p.min(q) - r - 1.0).max(0.0) as usize, ((p.max(q) + r + 2.0).max(0.0) as usize).min(n));
        let ((x0, x1), (y0, y1)) = (span(a[0], b[0], w), span(a[1], b[1], h));
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f64 + 0.5 - a[0], y as f64 + 0.5 - a[1]);
                let t = if l2 > 0.0 { ((px * dx + py * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                let d = (px - dx * t).hypot(py - dy * t);
                let v = ((r + 0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
                let c = &mut ink[y * w + x];
                *c = (*c).max(v);
            }
        }
    };
    for (p, closed) in &l.paths {
        p.windows(2).for_each(|q| seg(q[0], q[1]));
        if *closed {
            seg(p[p.len() - 1], p[0]);
        }
    }
    let px = ink.iter().map(|&v| Color32::from_gray(0xf6 - ((0xf6 - 0x18) as u32 * v as u32 / 255) as u8)).collect();
    egui::ColorImage::new([w, h], px)
}

/// Laser-Ebene mit Linien, die am wenigsten einbrennt; None = keine ist deutlich schwächer als die eingestellte
fn soft_layer(layers: &[Value], active: Option<usize>) -> Option<&Value> {
    let force = crate::drawlook::force;
    let now = active.and_then(|i| layers.get(i)).map_or(f64::MAX, force);
    layers.iter().filter(|l| l["mode"] == "line" && force(l) > 0.0).min_by(|a, b| force(a).total_cmp(&force(b))).filter(|l| force(l) * 4.0 <= now)
}

pub struct LineWin {
    name: String,
    gray: Arc<Vec<f32>>,
    gw: usize,
    gh: usize,
    s: Set,
    done: Option<Done>,
    rx: Option<mpsc::Receiver<Done>>,
    tex: Option<egui::TextureHandle>,
}

impl LineWin {
    pub fn new(name: String, img: &picture::Rgba, kept: Option<&Value>) -> Self {
        let (gray, gw, gh, _) = crate::imgwin::trace_gray(img);
        let mut s = Set::new(gw, gh);
        if let Some(v) = kept {
            s.load(v);
        }
        LineWin { name, gray: Arc::new(gray), gw, gh, s, done: None, rx: None, tex: None }
    }

    /// Werte für ein Bild (lookscene.rs), gleich gerechnet
    pub fn look(&mut self, v: &Value) {
        self.s.load(v);
        self.done = Some(calc(&self.gray, self.gw, self.gh, &self.s));
    }

    fn step(&mut self, ctx: &egui::Context) {
        if let Some(d) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            (self.rx, self.tex, self.done) = (None, None, Some(d));
        }
        if self.rx.is_none() && self.done.as_ref().is_none_or(|d| d.set != self.s) {
            let (tx, rx) = mpsc::channel();
            let (gray, gw, gh, s, ctx) = (self.gray.clone(), self.gw, self.gh, self.s.clone(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(calc(&gray, gw, gh, &s));
                ctx.request_repaint();
            });
            self.rx = Some(rx);
        }
    }

    fn ready(&self) -> bool {
        self.done.as_ref().is_some_and(|d| d.set.o == self.s.o && d.set == Set { depth: d.set.depth, ..self.s.clone() } && !d.lines.paths.is_empty())
    }

    fn keep(&self) {
        let mut st = crate::natstore::Store::load();
        st.set(KEY, self.s.json().to_string());
        let _ = st.save();
    }

    /// Formen fürs Bett: alle Linien eine Gruppe, 10 mm vom Rand
    fn shapes(&self, seed: &mut u64) -> Vec<Value> {
        let Some(d) = &self.done else { return vec![] };
        let source: String = self.name.chars().take(120).collect();
        let group = (d.lines.paths.len() > 1).then(|| format!("grp-{}", edit::new_id(seed)));
        d.lines
            .paths
            .iter()
            .map(|(p, closed)| {
                let px: Vec<Pt> = p.iter().map(|q| Pt { x: (q[0] + 10.0) * MM_TO_PX, y: (q[1] + 10.0) * MM_TO_PX }).collect();
                let mut s = edit::polyline(seed, &px, *closed, "on-line");
                s["source"] = source.clone().into();
                s["millingDepth"] = json!(-self.s.depth);
                if let Some(g) = &group {
                    s["groupId"] = g.clone().into();
                }
                s
            })
            .collect()
    }
}

impl App {
    pub(crate) fn open_photo_lines(&mut self, name: String, bytes: &[u8]) {
        match picture::decode(bytes) {
            Ok(img) => self.iw.lines = Some(LineWin::new(name, &img, Settings::load().json(KEY).as_ref())),
            Err(f) => self.image_fail(&name, &f),
        }
    }

    pub(crate) fn photo_lines_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.iw.lines.take() else { return };
        w.step(ctx);
        if let (None, Some(d)) = (&w.tex, &w.done) {
            w.tex = Some(ctx.load_texture("photo-lines", d.pic.clone(), egui::TextureOptions::LINEAR));
        }
        let tx = &self.tx;
        let mode = self.project.bed_mode(self.project.active).to_string();
        let bed = self.project.bed;
        let (mut open, mut done, mut cancel) = (true, false, false);
        let title = format!("{} – {}", tx.t("pln.title"), crate::simtab::clean_line(&w.name));
        crate::theme::window(title).id(egui::Id::unique("photo-lines")).open(&mut open).collapsible(false).resizable(false).default_width(850.0).show(ctx, |ui| {
            let size = crate::theme::fit(ctx, vec2(520.0, 470.0), vec2(380.0, 210.0));
            let high = crate::theme::room(ctx).height() - 210.0;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(size.x);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    let p = ui.painter_at(rect);
                    p.rect_filled(rect, 8, Color32::from_gray(0xf6));
                    if let Some(t) = &w.tex {
                        let s = t.resolution_vec2();
                        let k = ((rect.width() - 12.0) / s.x).min((rect.height() - 12.0) / s.y);
                        let to = egui::Rect::from_center_size(rect.center(), s * k);
                        p.image(t.id(), to, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    if w.rx.is_some() {
                        egui::Spinner::new().paint_at(ui, egui::Rect::from_center_size(rect.right_top() + vec2(-22.0, 22.0), vec2(20.0, 20.0)));
                    }
                });
                ui.add_space(8.0);
                crate::theme::column(ui, 300.0, high, |ui| {
                    for (k, key) in KINDS {
                        crate::controls::radio_value(ui, &mut w.s.o.kind, k, tx.t(&format!("pln.{key}"))).on_hover_text(tx.t(&format!("pln.{key}Tip")));
                    }
                    ui.add_space(6.0);
                    let single = w.s.o.kind == Kind::Single;
                    let num = |ui: &mut egui::Ui, key: &str, v: &mut f64, lo: f64, hi: f64, step: f64, unit: &str| {
                        if let Some(x) = num_row(ui, &tx.t(&format!("pln.{key}")), &tx.t(&format!("pln.{key}Tip")), *v, step, unit) {
                            *v = x.clamp(lo, hi);
                        }
                    };
                    let ratio = w.gh as f64 / w.gw as f64;
                    num(ui, "w", &mut w.s.o.w, 5.0, 3000.0, 1.0, "mm");
                    w.s.o.h = w.s.o.w * ratio;
                    if single {
                        let mut n = w.s.o.dots as f64;
                        num(ui, "dots", &mut n, 100.0, pl::MAX_DOTS as f64, 100.0, "");
                        w.s.o.dots = n.round() as usize;
                    } else {
                        num(ui, "gap", &mut w.s.o.gap, 0.2, 20.0, 0.1, "mm");
                        num(ui, "wave", &mut w.s.o.wave, 0.2, 20.0, 0.1, "mm");
                    }
                    num(ui, "pen", &mut w.s.o.pen, 0.05, 10.0, 0.05, "mm");
                    if w.s.o.kind == Kind::Waves {
                        num(ui, "angle", &mut w.s.o.angle, -90.0, 90.0, 5.0, "°");
                    }
                    if mode == "mill" {
                        num(ui, "depth", &mut w.s.depth, 0.05, 20.0, 0.1, "mm");
                    }
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(tx.t("pln.light")).color(TEXT));
                    ui.spacing_mut().slider_width = 260.0;
                    ui.add(egui::Slider::new(&mut w.s.light, -1.0..=1.0).step_by(0.05).show_value(false));
                    crate::controls::check(ui, &mut w.s.auto, tx.t("pln.auto")).on_hover_text(tx.t("pln.autoTip"));
                    crate::controls::check(ui, &mut w.s.invert, tx.t("pln.invert")).on_hover_text(tx.t("pln.invertTip"));
                    crate::controls::check(ui, &mut w.s.empty, tx.t("pln.empty")).on_hover_text(tx.t("pln.emptyTip"));
                    if w.s.empty {
                        let mut v = w.s.o.white * 100.0;
                        num(ui, "white", &mut v, 2.0, 90.0, 1.0, "%");
                        w.s.o.white = v / 100.0;
                    }
                    crate::controls::check(ui, &mut w.s.o.round, tx.t("pln.round"));
                });
            });
            if let Some(d) = &w.done {
                let m = d.lines.length / 1000.0;
                let info = [("n", d.lines.paths.len().to_string()), ("m", to_fixed(m, 1)), ("w", to_fixed(d.set.o.w, 0)), ("h", to_fixed(d.set.o.h, 0))];
                ui.label(egui::RichText::new(tx.tv("pln.info", &info)).color(MUTED));
                let mut warn = vec![];
                if d.lines.paths.is_empty() {
                    warn.push(tx.t("pln.none"));
                }
                if d.lines.cut_off {
                    warn.push(tx.t("pln.cutOff"));
                }
                if w.s.o.kind != Kind::Single && pl::swing(&w.s.o) < w.s.o.gap * 0.15 {
                    warn.push(tx.t("pln.thick"));
                }
                if d.set.o.w + 10.0 > bed[0] || d.set.o.h + 10.0 > bed[1] {
                    warn.push(tx.t("imp.tooLarge"));
                }
                if m > LONG {
                    warn.push(tx.tv("pln.long", &[("m", to_fixed(m, 0))]));
                }
                for t in warn {
                    ui.label(egui::RichText::new(t).color(WARNING));
                }
            }
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t("dlg.insert")), w.ready(), |_| {});
            cancel = c;
            done = k;
        });
        if !open || cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            w.keep();
        } else if done {
            w.keep();
            self.iw.lines = Some(w);
            self.insert_photo_lines();
        } else {
            self.iw.lines = Some(w);
        }
    }

    pub(crate) fn insert_photo_lines(&mut self) {
        let Some(w) = self.iw.lines.take() else { return };
        let mut new = w.shapes(&mut self.seed);
        let laser = self.project.bed_mode(self.project.active) == "laser";
        if laser {
            // sonst lägen sie auf der eingestellten Ebene, und das ist ab Werk „Schneiden“
            let st = Settings::load();
            let lib = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.libraries();
            if let Some(l) = soft_layer(&lib.layers, lib.layer) {
                new.iter_mut().for_each(|s| s["laserLayerId"] = l["id"].clone());
            }
        }
        let Some(d) = &w.done else { return };
        let m = self.tx.tv("pln.done", &[("n", new.len().to_string()), ("m", to_fixed(d.lines.length / 1000.0, 1))]);
        self.ed.insert_set(&mut self.project, new, [0.0; 2], None, None);
        self.refresh(false);
        self.log(m);
        if laser {
            self.log(self.tx.t("pln.laser"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mug() -> LineWin {
        let img = picture::Rgba { w: 200, h: 200, px: crate::samplepics::render("mug", 200) };
        LineWin::new("mug.png".into(), &img, None)
    }

    #[test]
    fn every_kind_gives_lines_on_the_bed() {
        let mut w = mug();
        for (_, key) in KINDS {
            w.look(&json!({ "kind": key, "w": 80, "dots": 900, "depth": 0.4 }));
            assert!(w.ready(), "{key}");
            let s = w.shapes(&mut 3);
            let b = crate::shapes::group_bounds(&s).unwrap();
            assert!(b.min_x >= 20.0 - 1e-6 && b.min_y >= 20.0 - 1e-6 && b.max_x <= 180.0 + 1e-6 && b.max_y <= 180.0 + 1e-6, "{key}");
            assert!(s.iter().all(|x| x["millingMode"] == "on-line" && x["millingDepth"] == -0.4));
            assert!(key != "single" || s.len() == 1);
            assert!(w.done.as_ref().unwrap().pic.pixels().iter().any(|p| p.r() < 60), "{key}");
        }
    }

    #[test]
    fn the_laser_gets_the_weak_layer() {
        let l = |id: &str, mode: &str, p: f64, s: f64| json!({ "id": id, "mode": mode, "power": p, "speed": s, "passes": 1 });
        let all = [l("L2", "fill", 5.0, 3000.0), l("L3", "line", 30.0, 1500.0), l("L1", "line", 100.0, 300.0)];
        assert_eq!(soft_layer(&all, Some(2)).unwrap()["id"], "L3");
        // die eingestellte ist schon schwach, oder es gibt keine andere
        assert!(soft_layer(&all, Some(1)).is_none() && soft_layer(&all[2..], Some(0)).is_none());
    }

    #[test]
    fn values_come_back_and_odd_ones_are_kept_out() {
        let mut w = mug();
        w.s.o.kind = Kind::Spiral;
        (w.s.o.gap, w.s.light, w.s.empty, w.s.o.dots) = (2.5, -0.4, false, 777);
        let mut b = Set::new(200, 100);
        b.load(&w.s.json());
        assert_eq!((b.o.kind, b.o.gap, b.light, b.empty, b.o.dots, b.o.h), (Kind::Spiral, 2.5, -0.4, false, 777, 50.0));
        b.load(&json!({ "gap": -4, "w": 1e99, "dots": 1e9, "kind": "x", "white": "a" }));
        assert_eq!((b.o.gap, b.o.w, b.o.dots, b.o.kind), (0.2, 3000.0, pl::MAX_DOTS, Kind::Spiral));
    }

    #[test]
    fn dark_and_light_and_turned_round() {
        let g = [0.0f32, 128.0, 255.0];
        let mut s = Set::new(3, 1);
        s.auto = false;
        let d = darkness(&g, &s);
        assert!(d[0] == 1.0 && (d[1] - 0.498).abs() < 0.001 && d[2] == 0.0);
        s.invert = true;
        assert_eq!(darkness(&g, &s)[2], 1.0);
        (s.invert, s.light) = (false, 0.5);
        assert!(darkness(&g, &s)[1] < d[1]);
        // blasses Bild: Schwarz und Weiß werden ausgenutzt
        s = Set::new(3, 1);
        assert_eq!(darkness(&[100.0, 150.0, 200.0], &s), [1.0, 0.5, 0.0]);
    }

    #[test]
    fn all_texts_exist() {
        let mut keys: Vec<String> = KINDS.iter().flat_map(|k| [format!("pln.{}", k.1), format!("pln.{}Tip", k.1)]).collect();
        for k in ["w", "dots", "gap", "wave", "pen", "angle", "depth", "white"] {
            keys.extend([format!("pln.{k}"), format!("pln.{k}Tip")]);
        }
        keys.extend(["title", "light", "auto", "autoTip", "invert", "invertTip", "empty", "emptyTip", "round", "info", "none", "cutOff", "thick", "long", "done", "laser"].map(|k| format!("pln.{k}")));
        keys.extend(["img.lines", "img.linesD"].map(String::from));
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
