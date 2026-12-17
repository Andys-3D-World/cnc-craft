//! FENSTER „TEIL VOM FOTO“ (Extras → Teil vom Foto, oder beim Einfügen eines Bildes): Blatt als PDF speichern und öffnen,
//! Foto laden (oder Kamerabild nehmen), erkannte Umrisse in echter Größe einfügen. Gerechnet wird in sheetscan.rs, im
//! Hintergrund; an die Maschine geht nichts.
use crate::picture::{self, Rgba};
use crate::polyoffset::point_in_poly;
use crate::settings::Settings;
use crate::sheetscan::{self as sc, Fail, Flat, Loop, Opts, Paper, PAPERS};
use crate::theme::{ACCENT, DANGER, MUTED, SUCCESS, TEXT, WARNING};
use crate::unitfld::{drag_len, Kind};
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, RichText, Sense, Stroke};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::{mpsc, Arc};

pub const KEY: &str = "cnc_craft_photo_scan";

type Read = Result<Arc<Flat>, Fail>;

pub struct ScanWin {
    paper: usize,
    o: Opts,
    name: String,
    /// Foto wird gelesen
    reading: Option<mpsc::Receiver<Read>>,
    flat: Option<Arc<Flat>>,
    fail: Option<Fail>,
    tex: Option<egui::TextureHandle>,
    /// Umrisse und die Werte, mit denen sie gerechnet wurden
    loops: Option<(Opts, Arc<Vec<Loop>>)>,
    work: Option<(Opts, mpsc::Receiver<Vec<Loop>>)>,
    /// abgewählte Umrisse (Nummer)
    off: BTreeSet<usize>,
}

fn paper_of(v: Option<&Value>) -> usize {
    v.and_then(|v| v["paper"].as_str()).and_then(|k| PAPERS.iter().position(|p| p.key == k)).unwrap_or(0)
}

impl ScanWin {
    pub fn new(stored: Option<&Value>) -> ScanWin {
        let mut o = Opts::default();
        let put = |k: &str, v: &mut f64, lo: f64, hi: f64| {
            if let Some(x) = stored.and_then(|s| s[k].as_f64()).filter(|x| (lo..=hi).contains(x)) {
                *v = x;
            }
        };
        put("smooth", &mut o.smooth, 0.02, 2.0);
        put("minArea", &mut o.min_area, 0.0, 5000.0);
        put("grow", &mut o.grow, -20.0, 20.0);
        put("dist", &mut o.dist, 100.0, 5000.0);
        put("line", &mut o.line, 50.0, 150.0);
        o.holes = stored.and_then(|s| s["holes"].as_bool()).unwrap_or(true);
        ScanWin { paper: paper_of(stored), o, name: String::new(), reading: None, flat: None, fail: None, tex: None, loops: None, work: None, off: BTreeSet::new() }
    }
    fn stored(&self) -> String {
        let o = &self.o;
        json!({ "paper": PAPERS[self.paper].key, "smooth": o.smooth, "minArea": o.min_area, "holes": o.holes, "grow": o.grow, "dist": o.dist, "line": o.line }).to_string()
    }

    /// Foto lesen: Marken suchen und entzerren, im eigenen Faden
    pub fn photo(&mut self, name: String, img: Rgba) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(sc::find(&img).map(|f| Arc::new(f.flatten())));
        });
        (self.name, self.reading) = (name, Some(rx));
        (self.flat, self.fail, self.tex, self.loops, self.work) = (None, None, None, None, None);
        self.off.clear();
    }

    fn step(&mut self, ctx: &egui::Context) {
        if let Some(r) = self.reading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.reading = None;
            match r {
                Ok(f) => {
                    self.o.threshold = f.auto;
                    let img = egui::ColorImage::from_rgba_unmultiplied([f.w, f.h], &f.rgba);
                    self.tex = Some(ctx.load_texture("scan-sheet", img, egui::TextureOptions::LINEAR));
                    self.flat = Some(f);
                }
                Err(e) => self.fail = Some(e),
            }
        }
        if let Some((o, l)) = self.work.as_ref().and_then(|(o, rx)| rx.try_recv().ok().map(|l| (o.clone(), l))) {
            // andere Umrisse als vorher: die Abwahl passt nicht mehr
            if self.loops.as_ref().is_some_and(|(_, w)| w.len() != l.len()) {
                self.off.clear();
            }
            self.work = None;
            self.loops = Some((o, Arc::new(l)));
        }
        let Some(f) = &self.flat else { return };
        if self.work.is_none() && self.loops.as_ref().is_none_or(|(o, _)| *o != self.o) {
            let (tx, rx) = mpsc::channel();
            let (f, o, ctx) = (f.clone(), self.o.clone(), ctx.clone());
            self.work = Some((o.clone(), rx));
            std::thread::spawn(move || {
                let _ = tx.send(sc::outline(&f, &o));
                ctx.request_repaint();
            });
        }
    }
    fn ready(&self) -> Option<&Arc<Vec<Loop>>> {
        self.loops.as_ref().filter(|(o, _)| *o == self.o).map(|(_, l)| l)
    }
    /// fertige Konturen der gewählten Umrisse (mm)
    fn chosen(&self) -> Vec<(Vec<[f64; 2]>, bool)> {
        let on = |i: &usize| !self.off.contains(i);
        self.ready().into_iter().flat_map(|l| l.iter().enumerate()).filter(|(i, _)| on(i)).flat_map(|(_, l)| l.out.iter().map(|p| (p.clone(), true))).collect()
    }
}

/// Größe eines Umrisses in mm
fn size(l: &Loop) -> Option<[f64; 2]> {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for q in l.out.iter().flatten() {
        b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])];
    }
    (b[2] > b[0]).then(|| [b[2] - b[0], b[3] - b[1]])
}

enum Act {
    None,
    Close,
    Pdf,
    Open,
    Camera,
    Insert,
}

impl App {
    pub(crate) fn scan_open(&mut self) {
        self.iw.scan = Some(ScanWin::new(Settings::load().json(KEY).as_ref()));
    }
    /// Bild aus der Frage „Bild einfügen“ oder aus dem Dialog
    pub(crate) fn scan_photo(&mut self, name: String, bytes: &[u8]) {
        match picture::decode(bytes) {
            Ok(img) => {
                if self.iw.scan.is_none() {
                    self.scan_open();
                }
                if let Some(w) = self.iw.scan.as_mut() {
                    w.photo(name, img);
                }
            }
            Err(f) => self.log(format!("{} {}: {}", self.tx.t("imp.error"), name, f.text(&self.tx))),
        }
    }

    fn scan_pdf(&mut self, p: &Paper) {
        let Some(path) = crate::filedlg::FileDialog::new().set_title(self.tx.t("nat.scan.pdf")).add_filter("PDF", &["pdf"]).set_file_name(format!("cnc-craft-{}.pdf", p.key.to_lowercase())).save_file() else { return };
        let r = std::fs::write(&path, sc::pdf(p, &self.tx.t("nat.scan.print"))).map_err(|e| e.to_string()).and_then(|_| crate::sheetwin::open_in_browser(&path));
        self.log(match r {
            Ok(()) => self.tx.tv("nat.scan.saved", &[("p", path.display().to_string())]),
            Err(e) => self.tx.tv("gcw.saveError", &[("e", e)]),
        });
    }

    pub(crate) fn scan_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.iw.scan.take() else { return };
        w.step(ctx);
        let camera = self.probe.camv.feed.frame.clone();
        let tx = &self.tx;
        let (mut act, mut open) = (Act::None, true);
        crate::theme::window(tx.t("nat.scan.title")).id(egui::Id::unique("photo-scan")).open(&mut open).collapsible(false).resizable(false).default_width(760.0).show(ctx, |ui| {
            let note = |ui: &mut egui::Ui, t: String, c: Color32| ui.add(egui::Label::new(RichText::new(t).color(c)).wrap());
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(310.0);
                    ui.label(RichText::new(tx.t("nat.scan.step1")).strong().color(TEXT));
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("scan-paper").width(80.0).selected_text(PAPERS[w.paper].key).show_ui(ui, |ui| {
                            for (i, p) in PAPERS.iter().enumerate() {
                                ui.selectable_value(&mut w.paper, i, p.key);
                            }
                        });
                        if ui.button(tx.t("nat.scan.pdf")).clicked() {
                            act = Act::Pdf;
                        }
                    });
                    note(ui, tx.t("nat.scan.print"), MUTED);
                    ui.add_space(8.0);
                    ui.label(RichText::new(tx.t("nat.scan.step2")).strong().color(TEXT));
                    note(ui, tx.t("nat.scan.how"), MUTED);
                    ui.horizontal(|ui| {
                        if ui.button(tx.t("nat.scan.open")).clicked() {
                            act = Act::Open;
                        }
                        if camera.is_some() && ui.button(tx.t("nat.scan.camera")).clicked() {
                            act = Act::Camera;
                        }
                    });
                    match w.fail {
                        Some(Fail::Marks(n)) => drop(note(ui, tx.tv("nat.scan.errMarks", &[("n", n.to_string())]), DANGER)),
                        Some(Fail::NoFit) => drop(note(ui, tx.t("nat.scan.errFit"), DANGER)),
                        None => {}
                    }
                    let Some(f) = w.flat.clone() else { return };
                    let err = crate::unitfld::fmt_len_u(f.err, 2.0);
                    note(ui, tx.tv("nat.scan.found", &[("p", f.paper.key.to_string()), ("e", err)]), if f.err < 0.3 { SUCCESS } else { WARNING });
                    ui.add_space(8.0);
                    ui.label(RichText::new(tx.t("nat.scan.step3")).strong().color(TEXT));
                    ui.horizontal(|ui| {
                        ui.label(tx.t("trace.threshold"));
                        ui.add(egui::Slider::new(&mut w.o.threshold, 20.0..=250.0).step_by(1.0).show_value(false)).on_hover_text(tx.t("nat.scan.thresholdTip"));
                        if ui.button(tx.t("nat.scan.auto")).clicked() {
                            w.o.threshold = f.auto;
                        }
                    });
                    egui::Grid::new("scan-grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        let mut row = |key: &str, v: &mut f64, lo: f64, hi: f64, speed: f64, dec: usize| {
                            let tip = tx.t(&format!("nat.scan.{key}Tip"));
                            ui.label(tx.t(&format!("nat.scan.{key}"))).on_hover_text(&tip);
                            drag_len(ui, v, lo, hi, speed, dec, Kind::Mm, true).on_hover_text(&tip);
                            ui.end_row();
                        };
                        row("grow", &mut w.o.grow, -20.0, 20.0, 0.05, 2);
                        row("smooth", &mut w.o.smooth, 0.02, 2.0, 0.01, 2);
                        row("thick", &mut w.o.thick, 0.0, 200.0, 0.1, 1);
                        if w.o.thick > 0.0 {
                            row("dist", &mut w.o.dist, 100.0, 5000.0, 5.0, 0);
                        }
                        row("line", &mut w.o.line, 50.0, 150.0, 0.05, 2);
                        ui.label(tx.t("nat.scan.minArea"));
                        ui.add(crate::calcnum::dv(egui::DragValue::new(&mut w.o.min_area)).range(0.0..=5000.0).speed(1.0).suffix(" mm²"));
                        ui.end_row();
                    });
                    ui.checkbox(&mut w.o.holes, tx.t("nat.scan.holes"));
                });
                ui.vertical(|ui| preview(ui, &mut w, tx));
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(tx.t("dlg.close")).clicked() {
                    act = Act::Close;
                }
                let n = w.chosen().len();
                if ui.add_enabled(n > 0, egui::Button::new(RichText::new(tx.t("dlg.insert")).strong())).clicked() {
                    act = Act::Insert;
                }
            });
        });
        if !open {
            act = Act::Close;
        }
        match act {
            Act::None => {}
            Act::Close => return self.scan_keep(&w),
            Act::Pdf => self.scan_pdf(&PAPERS[w.paper]),
            Act::Open => {
                let exts = crate::import::dialog_exts(&["png", "jpg", "jpeg", "webp", "bmp"]);
                if let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("nat.scan.open")).add_filter(self.tx.t("nat.scan.open"), &exts).pick_file() {
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.iw.scan = Some(w);
                    return match std::fs::read(&p) {
                        Ok(b) => self.scan_photo(name, &b),
                        Err(e) => self.log(format!("{} {name}: {e}", self.tx.t("imp.error"))),
                    };
                }
            }
            Act::Camera => {
                if let Some(f) = camera {
                    w.photo(self.tx.t("nat.scan.camera"), Rgba { w: f.w as u32, h: f.h as u32, px: f.rgba.clone() });
                }
            }
            Act::Insert => {
                self.scan_keep(&w);
                let list = w.chosen();
                let info = self.tx.tv("nat.scan.info", &[("n", list.len().to_string())]);
                let out = crate::import::from_trace(&self.tx, list, info, &w.name, self.project.bed, &mut self.seed);
                if !out.shapes.is_empty() {
                    self.ed.add(&mut self.project, out.shapes);
                    self.refresh(false);
                }
                for l in out.lines {
                    self.log(l);
                }
                return;
            }
        }
        self.iw.scan = Some(w);
    }

    fn scan_keep(&mut self, w: &ScanWin) {
        let mut s = crate::natstore::Store::load();
        s.set(KEY, w.stored());
        if let Err(e) = s.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
    }
}

/// Blatt von oben mit den Umrissen; Klick auf einen Umriss nimmt ihn heraus oder wieder dazu
fn preview(ui: &mut egui::Ui, w: &mut ScanWin, tx: &crate::texts::Texts) {
    // auf kleinen Bildschirmen niedriger, damit die Knöpfe unten sichtbar bleiben
    let tall = (ui.ctx().content_rect().height() - 260.0).clamp(300.0, 540.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(420.0, tall), Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 8, Color32::from_rgb(0x2a, 0x2b, 0x32));
    let (Some(f), Some(t)) = (w.flat.clone(), &w.tex) else {
        let text = if w.reading.is_some() { tx.t("nat.scan.reading") } else { tx.t("nat.scan.empty") };
        sketch(&p, rect, &PAPERS[w.paper]);
        p.text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(13.0), MUTED);
        if w.reading.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        return;
    };
    let s = ((rect.width() - 12.0) / f.paper.w as f32).min((rect.height() - 12.0) / f.paper.h as f32);
    let o = rect.center() - vec2(f.paper.w as f32, f.paper.h as f32) * s / 2.0;
    p.image(t.id(), Rect::from_min_size(o, vec2(f.paper.w as f32, f.paper.h as f32) * s), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    let at = |q: &[f64; 2]| -> Pos2 { o + vec2(q[0] as f32, (f.paper.h - q[1]) as f32) * s };
    let Some(loops) = w.loops.as_ref().map(|(_, l)| l.clone()) else { return };
    let mouse = resp.hover_pos().map(|m| [((m.x - o.x) / s) as f64, f.paper.h - ((m.y - o.y) / s) as f64]);
    // der kleinste Umriss unter der Maus
    let area = |i: usize| crate::polyoffset::polygon_area(&loops[i].seen).abs();
    let hit = mouse.and_then(|m| (0..loops.len()).filter(|&i| point_in_poly(m[0], m[1], &loops[i].seen)).min_by(|&a, &b| area(a).total_cmp(&area(b))));
    if let Some(i) = hit.filter(|_| resp.clicked()) {
        if !w.off.remove(&i) {
            w.off.insert(i);
        }
    }
    for (i, l) in loops.iter().enumerate() {
        let off = w.off.contains(&i);
        let col = if off { Color32::from_gray(150) } else if l.cut { DANGER } else if l.hole { Color32::from_rgb(0x1e, 0x9a, 0xd6) } else { ACCENT };
        let mut pts: Vec<Pos2> = l.seen.iter().map(at).collect();
        pts.push(pts[0]);
        let st = Stroke::new(if hit == Some(i) { 3.2 } else { 2.0 }, col);
        if off {
            p.extend(egui::Shape::dashed_line(&pts, st, 4.0, 4.0));
        } else {
            p.add(egui::Shape::line(pts, st));
        }
    }
    let Some(list) = w.ready() else {
        ui.label(RichText::new(tx.t("rlf.building")).color(MUTED));
        return;
    };
    let show = |i: usize| size(&list[i]).map(|[a, b]| format!("{} × {}", crate::unitfld::fmt_len(a, 1.0), crate::unitfld::fmt_len_u(b, 1.0)));
    let text = match hit.filter(|&i| i < list.len()).and_then(show) {
        Some(t) => t,
        None if list.is_empty() => tx.t("nat.scan.none"),
        None => tx.tv("nat.scan.count", &[("n", w.chosen().len().to_string())]),
    };
    let cut = list.iter().enumerate().any(|(i, l)| l.cut && !w.off.contains(&i));
    ui.label(RichText::new(text).color(if list.is_empty() { WARNING } else { TEXT }));
    if cut {
        ui.add(egui::Label::new(RichText::new(tx.t("nat.scan.cut")).color(DANGER)).wrap());
    }
}

/// kleines Bild des Blatts, solange noch kein Foto da ist
fn sketch(p: &egui::Painter, rect: Rect, paper: &Paper) {
    let s = ((rect.width() - 60.0) / paper.w as f32).min((rect.height() - 60.0) / paper.h as f32);
    let r = Rect::from_center_size(rect.center(), vec2(paper.w as f32, paper.h as f32) * s);
    let white = Color32::from_white_alpha(22);
    p.rect_filled(r, 2, white);
    let d = 18.0 * s;
    for (i, c) in [pos2(r.min.x + d, r.max.y - d), pos2(r.max.x - d, r.max.y - d), pos2(r.max.x - d, r.min.y + d), pos2(r.min.x + d, r.min.y + d)].into_iter().enumerate() {
        p.rect_stroke(Rect::from_center_size(c, vec2(12.0, 12.0) * s), 0, Stroke::new(4.0 * s, Color32::from_white_alpha(90)), egui::StrokeKind::Middle);
        if i == 0 {
            p.rect_filled(Rect::from_center_size(c, vec2(4.0, 4.0) * s), 0, Color32::from_white_alpha(90));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_kept_and_checked() {
        let mut w = ScanWin::new(None);
        (w.paper, w.o.grow, w.o.holes, w.o.thick) = (1, 0.4, false, 12.0);
        let v: Value = serde_json::from_str(&w.stored()).unwrap();
        let b = ScanWin::new(Some(&v));
        assert_eq!((b.paper, b.o.grow, b.o.holes, b.o.thick), (1, 0.4, false, 0.0));
        let bad = json!({ "paper": "B9", "grow": 1e9, "line": 0, "dist": "x" });
        assert_eq!(ScanWin::new(Some(&bad)).o, Opts::default());
    }

    #[test]
    fn a_photo_becomes_chosen_outlines() {
        let ctx = egui::Context::default();
        let mut w = ScanWin::new(None);
        w.photo("x".into(), sc::tests::photo(&PAPERS[0], [[0.14, 0.93], [0.86, 0.93], [0.86, 0.07], [0.14, 0.07]], 0.0, 1200, 1600, &sc::tests::parts));
        for _ in 0..600 {
            w.step(&ctx);
            if w.ready().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(w.chosen().len(), 3);
        w.off.insert(1);
        assert_eq!(w.chosen().len(), 2);
    }

    #[test]
    fn texts_in_all_languages() {
        for l in ["de", "en", "fr", "es", "it", "nl", "pl"] {
            let t = crate::texts::Texts::new(l);
            for k in ["title", "step1", "step2", "step3", "pdf", "print", "saved", "how", "open", "camera", "errMarks", "errFit", "found", "thresholdTip", "auto", "grow", "growTip", "smooth", "smoothTip", "thick", "thickTip", "dist", "distTip",
                "line", "lineTip", "minArea", "holes", "reading", "empty", "none", "count", "cut", "info", "use", "useD"]
            {
                assert!(t.has(&format!("nat.scan.{k}")), "{l}: {k}");
            }
        }
    }
}
