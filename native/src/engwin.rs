//! FENSTER „BILDGRAVUR“ IM PROBESTÜCK – wie src-ui/engw.rs (engrave_open):
//! - links die Vorschau: rechts vom Trennstrich das gerasterte Ergebnis (was gelasert wird), links das Original (bei
//!   „Umkehren“ umgekehrt); Strich ziehen, bei Zoom das Bild verschieben; Ansicht „ganzes Bild“, 100 / 200 / 400 %
//! - darunter Rastergröße, Maße, Zeit und der Hinweis; rechts die Regler (imgwin::controls)
//! - gerechnet wird mit einer Vorschau-Form (gleiche Ecken, Einstellungen des Fensters) im Hintergrund, immer nur eine
//!   Rechnung zugleich, danach der neueste Stand
//! - „Übernehmen“ schreibt die Einstellungen in die Form (ein Schritt im Verlauf), „Abbrechen“/Esc/Schließen ändert nichts
use crate::imgwin::{self, CtlCache, Small};
use crate::picture::{self, Burn, Rgba, Source};
use crate::texts::Texts;
use crate::theme::{self, MUTED};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{json, Value};
use std::sync::{mpsc, Arc};

/// Größe der Vorschau (Punkte)
const VIEW: Vec2 = Vec2::new(520.0, 400.0);
/// längste Seite des Originals in der Vorschau
const ORIG_SIDE: u32 = 1600;
/// Ansichten wie die Auswahl „eng-zoom“: 0 = ganzes Bild
const ZOOMS: [u8; 4] = [0, 1, 2, 4];

/// Lage des Bilds in der Vorschau wie draw() in engw.rs: `k` Bildschirm-Punkte je Rasterpunkt (Zoom) oder eingepasst
/// mit 8 Punkten Rand; mittig, verschoben um `pan` (nur so weit, wie das Bild übersteht). Gibt Bild-Fläche (relativ zur
/// Vorschau) und die begrenzte Verschiebung
pub fn place(cw: f32, ch: f32, gw: usize, gh: usize, k: f32, pan: Vec2) -> (Rect, Vec2) {
    let (gw, gh) = (gw as f32, gh as f32);
    let fit = k <= 0.0 || k.is_nan();
    let k = if fit { ((cw - 16.0) / gw).min((ch - 16.0) / gh) } else { k };
    let (w, h) = (gw * k, gh * k);
    let pan = if fit { Vec2::ZERO } else { pan };
    let (ax, ay) = (0f32.max((w - cw) / 2.0), 0f32.max((h - ch) / 2.0));
    let pan = vec2((-ax).max(ax.min(pan.x)), (-ay).max(ay.min(pan.y)));
    (Rect::from_min_size(pos2((cw - w) / 2.0 + pan.x, (ch - h) / 2.0 + pan.y), vec2(w, h)), pan)
}

/// Vorher/Nachher: [links vom Strich das Original, rechts das Ergebnis] – je Bildschirm-Fläche (im sichtbaren Teil)
/// und der passende Ausschnitt der Textur (0…1); None = von dieser Seite ist nichts zu sehen
pub fn split_parts(img: Rect, view: Rect, sx: f32) -> [Option<(Rect, Rect)>; 2] {
    let part = |r: Rect| -> Option<(Rect, Rect)> {
        let r = r.intersect(img).intersect(view);
        if !(r.width() > 0.0 && r.height() > 0.0) {
            return None;
        }
        let uv = |p: Pos2| pos2((p.x - img.min.x) / img.width(), (p.y - img.min.y) / img.height());
        Some((r, Rect::from_min_max(uv(r.min), uv(r.max))))
    };
    let (lo, hi) = (view.min.x.min(img.min.x), view.max.x.max(img.max.x));
    let left = Rect::from_min_max(pos2(lo, view.min.y.min(img.min.y)), pos2(sx, view.max.y.max(img.max.y)));
    let right = Rect::from_min_max(pos2(sx, view.min.y.min(img.min.y)), pos2(hi, view.max.y.max(img.max.y)));
    [part(left), part(right)]
}

/// Original umkehren wie der Filter `invert(1)` (Deckung bleibt)
pub fn invert_px(px: &[u8]) -> Vec<u8> {
    px.chunks_exact(4).flat_map(|p| [255 - p[0], 255 - p[1], 255 - p[2], p[3]]).collect()
}

/// fertige Rechnung: Schlüssel, Ergebnis, Vorschau-Punkte (Breite, Höhe, RGBA)
type Done = (String, Option<(Arc<Burn>, usize, usize, Vec<u8>)>);

pub struct EngWin {
    /// Kennung der Form
    pub id: String,
    /// Dateiname (Titel)
    pub file: String,
    /// Form ohne Bild (Kennung, Ecken, Ebene) für Rastergröße und Zeit
    pub shape: Value,
    /// Einstellungen im Fenster (ohne `src`)
    pub img: Value,
    /// Laser-Ebene des Bildes (Leistung, Geschwindigkeit, Füll-Einstellungen)
    pub layer: Option<Value>,
    source: Arc<Source>,
    small: Small,
    pub split: f32,
    pub zoom: u8,
    pan: Vec2,
    /// 0 nichts, 1 Trennstrich, 2 verschieben
    drag: u8,
    cache: CtlCache,
    orig_rx: Option<mpsc::Receiver<Option<Rgba>>>,
    /// Original und umgekehrt
    orig: Option<(egui::TextureHandle, egui::TextureHandle)>,
    /// gezeigtes Ergebnis: Schlüssel, Rechnung, Textur
    res: Option<(String, Arc<Burn>, egui::TextureHandle)>,
    running: Option<(String, mpsc::Receiver<Done>)>,
    /// Regler so weit nach unten gerollt (nur für Bilder, lookscene.rs)
    pub down: Option<f32>,
}

impl EngWin {
    /// `src` wird nur zum Lesen des Originals (im Hintergrund) gebraucht
    pub fn new(shape: Value, img: Value, file: String, layer: Option<Value>, source: Arc<Source>, src: &str) -> Self {
        let (g, w, h) = picture::small(&source);
        let (tx, rx) = mpsc::channel();
        let src = src.to_string();
        std::thread::spawn(move || {
            let r = picture::src_bytes(&src).ok().and_then(|b| picture::decode(&b).ok()).map(|i| {
                let k = 1f64.min(ORIG_SIDE as f64 / i.w.max(i.h) as f64);
                if k < 1.0 {
                    picture::resize(&i, 1f64.max((i.w as f64 * k).round()) as u32, 1f64.max((i.h as f64 * k).round()) as u32)
                } else {
                    i
                }
            });
            let _ = tx.send(r);
        });
        let id = shape.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        EngWin {
            id,
            file,
            shape,
            img,
            layer,
            source,
            small: Small { g, w, h },
            split: 0.5,
            zoom: 0,
            pan: Vec2::ZERO,
            drag: 0,
            cache: CtlCache::default(),
            orig_rx: Some(rx),
            orig: None,
            res: None,
            running: None,
            down: None,
        }
    }

    /// Vorschau-Form (`__engrave_preview`: gleiche Ecken, Einstellungen des Fensters)
    fn preview(&self) -> Value {
        let mut img = self.img.clone();
        img["interval"] = picture::jn(self.interval());
        json!({ "id": "__engrave_preview", "type": "image", "points": self.shape["points"].clone(), "img": img })
    }

    /// Linienabstand der Rechnung: der eigene oder der der Ebene
    fn interval(&self) -> f64 {
        picture::interval_of(&self.shape, &self.img, self.layer.as_ref())
    }

    fn key(&self) -> Option<String> {
        let (gw, gh, _) = picture::grid_at(&self.shape, self.interval())?;
        Some(crate::imgview::result_key(&self.img, gw, gh, 0))
    }

    /// Ergebnisse abholen, neue Rechnung starten, wenn sich die Einstellungen geändert haben
    fn step(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.orig_rx {
            if let Ok(r) = rx.try_recv() {
                self.orig_rx = None;
                if let Some(i) = r {
                    let size = [i.w as usize, i.h as usize];
                    let a = ctx.load_texture("eng-orig", egui::ColorImage::from_rgba_unmultiplied(size, &i.px), egui::TextureOptions::LINEAR);
                    let b = ctx.load_texture("eng-orig-inv", egui::ColorImage::from_rgba_unmultiplied(size, &invert_px(&i.px)), egui::TextureOptions::LINEAR);
                    self.orig = Some((a, b));
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(30));
            }
        }
        if let Some((_, rx)) = &self.running {
            if let Ok((k, r)) = rx.try_recv() {
                self.running = None;
                if let Some((burn, w, h, px)) = r {
                    let opt = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, minification: egui::TextureFilter::Linear, ..Default::default() };
                    let tex = ctx.load_texture("eng-result", egui::ColorImage::from_rgba_unmultiplied([w, h], &px), opt);
                    self.res = Some((k, burn, tex));
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(30));
            }
        }
        let Some(k) = self.key() else { return };
        if self.running.is_some() || self.res.as_ref().is_some_and(|r| r.0 == k) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (source, shape, ctx2, k2) = (self.source.clone(), self.preview(), ctx.clone(), k.clone());
        let max_side = ctx.input(|i| i.max_texture_side).clamp(256, 8192);
        std::thread::spawn(move || {
            let r = picture::burn_with(&source, &shape).ok().map(|b| {
                let mut lv = crate::imgview::levels(picture::preview_pixels(&b), b.gw, b.gh, max_side);
                let (w, h, px) = lv.swap_remove(0);
                (Arc::new(b), w, h, px)
            });
            let _ = tx.send((k2, r));
            ctx2.request_repaint();
        });
        self.running = Some((k, rx));
    }

    /// das gezeigte Ergebnis (zum Zählen der Zeilen für die Zeit)
    pub fn shown(&self) -> Option<&Burn> {
        self.res.as_ref().map(|r| r.1.as_ref())
    }

    /// Vorschau mit Trennstrich zeichnen und bedienen
    fn preview_ui(&mut self, ui: &mut egui::Ui, tx: &Texts) {
        let (r, resp) = ui.allocate_exact_size(VIEW, Sense::click_and_drag());
        let p = ui.painter_at(r);
        p.rect_filled(r, 4, Color32::from_rgb(0x0d, 0x0d, 0x12));
        let ppp = ui.ctx().pixels_per_point();
        // Ziehen: am Strich (oder eingepasst) den Strich, sonst das Bild
        let sx_now = r.min.x + self.split * r.width();
        if resp.drag_started() || resp.clicked() {
            if let Some(q) = resp.interact_pointer_pos() {
                self.drag = if (q.x - sx_now).abs() < 14.0 || self.zoom == 0 { 1 } else { 2 };
            }
        }
        if self.drag == 1 && (resp.dragged() || resp.drag_started() || resp.clicked()) {
            if let Some(q) = resp.interact_pointer_pos() {
                self.split = ((q.x - r.min.x) / r.width()).clamp(0.0, 1.0);
            }
        } else if self.drag == 2 && resp.dragged() {
            self.pan += resp.drag_delta();
        }
        if resp.drag_stopped() || resp.clicked() || !ui.input(|i| i.pointer.any_down()) {
            self.drag = 0;
        }
        if let Some((_, burn, tex)) = &self.res {
            let (rel, pan) = place(r.width(), r.height(), burn.gw, burn.gh, self.zoom as f32 / ppp, self.pan);
            self.pan = pan;
            let img_r = rel.translate(r.min.to_vec2());
            let sx = r.min.x + self.split * r.width();
            let [left, right] = split_parts(img_r, r, sx);
            if let Some((sr, uv)) = right {
                p.image(tex.id(), sr, uv, Color32::WHITE);
            }
            if let (Some((sr, uv)), Some((a, b))) = (left, &self.orig) {
                let inv = imgwin::adjust_full(&self.img).get("invert").is_some_and(|v| crate::shapes::truthy(Some(v)));
                p.image(if inv { b.id() } else { a.id() }, sr, uv, Color32::WHITE);
            }
            // Trennstrich mit Griff
            p.line_segment([pos2(sx, r.min.y), pos2(sx, r.max.y)], Stroke::new(2.0, Color32::WHITE));
            let c = pos2(sx, r.center().y);
            p.circle_filled(c, 9.0, theme::ACCENT);
            for d in [-1.0f32, 1.0] {
                let tip = c + vec2(5.5 * d, 0.0);
                p.add(egui::Shape::convex_polygon(vec![tip, c + vec2(1.5 * d, -3.5), c + vec2(1.5 * d, 3.5)], Color32::WHITE, Stroke::NONE));
            }
            let f = theme::font(11.0, theme::W::Bold);
            let tag = |s: String, x: f32, left: bool| {
                let g = p.layout_no_wrap(s, f.clone(), Color32::WHITE);
                let w = g.size().x + 12.0;
                let bx = if left { x } else { x - w };
                p.rect_filled(Rect::from_min_size(pos2(bx, r.min.y + 8.0), vec2(w, 20.0)), 0.0, Color32::from_black_alpha(153));
                p.galley(pos2(bx + 6.0, r.min.y + 18.0 - g.size().y / 2.0), g, Color32::WHITE);
            };
            tag(tx.t("eng.orig"), r.min.x + 8.0, true);
            tag(tx.t("eng.result"), r.max.x - 8.0, false);
        }
        if self.running.is_some() || self.res.is_none() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
        }
    }
}

/// Fenster zeichnen. Gibt Some(true) = Übernehmen, Some(false) = Abbrechen/Schließen und Meldungen zurück
pub fn eng_ui(ctx: &egui::Context, tx: &Texts, w: &mut EngWin) -> (Option<bool>, Vec<String>) {
    w.step(ctx);
    let (mut open, mut act, mut logs) = (true, None, Vec::new());
    let file = crate::simtab::clean_line(&w.file);
    let title = if file.is_empty() { imgwin::no_icons(&tx.t("eng.title")) } else { format!("{} – {file}", imgwin::no_icons(&tx.t("eng.title"))) };
    crate::theme::window(title).id(egui::Id::unique("eng-window")).open(&mut open).collapsible(false).resizable(false).default_width(900.0).show(ctx, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(VIEW.x);
                w.preview_ui(ui, tx);
                ui.horizontal(|ui| {
                    ui.label(tx.t("eng.zoom"));
                    let name = |z: u8| if z == 0 { tx.t("eng.zFit") } else { format!("{} %", z as u32 * 100) };
                    crate::controls::combo("eng-zoom").selected_text(name(w.zoom)).show_ui(ui, |ui| {
                        for z in ZOOMS {
                            ui.selectable_value(&mut w.zoom, z, name(z));
                        }
                    });
                });
                let layer = w.layer.clone();
                if let Some(s) = imgwin::info_text(tx, &w.shape, &w.img, layer.as_ref(), w.shown()) {
                    ui.label(egui::RichText::new(s).color(MUTED).size(10.0));
                }
                ui.label(egui::RichText::new(tx.t("eng.hint")).color(MUTED).size(10.0));
            });
            let line = theme::column_gap(ui);
            ui.vertical(|ui| {
                ui.set_width(340.0);
                let mut area = egui::ScrollArea::vertical().id_salt("eng-right").max_height(VIEW.y + 70.0);
                if let Some(y) = w.down {
                    area = area.vertical_scroll_offset(y);
                }
                area.show(ui, |ui| {
                    let (new, log) = imgwin::controls(ui, tx, &w.img, w.layer.as_ref(), &w.small, &mut w.cache);
                    if let Some(n) = new {
                        w.img = n;
                    }
                    logs.extend(log);
                });
            });
            theme::column_line(ui, line);
        });
        let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("eng.apply"), true, |_| {});
        if k {
            act = Some(true);
        }
        if c {
            act = Some(false);
        }
    });
    if !open || (act.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input()) {
        act = Some(false);
    }
    (act, logs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;

    #[test]
    fn preview_is_placed_like_the_app() {
        // eingepasst: 8 Punkte Rand, Breite begrenzt, Verschiebung immer 0
        let (r, pan) = place(520.0, 400.0, 252, 100, 0.0, vec2(30.0, 30.0));
        assert_eq!((r, pan), (Rect::from_min_size(pos2(8.0, 100.0), vec2(504.0, 200.0)), Vec2::ZERO));
        // 200 %: 1000 × 500 Punkte, Verschiebung höchstens so weit, wie das Bild übersteht (240 / 50)
        let (r, pan) = place(520.0, 400.0, 500, 250, 2.0, vec2(-999.0, 20.0));
        assert_eq!(pan, vec2(-240.0, 20.0));
        assert_eq!(r, Rect::from_min_size(pos2(-480.0, -30.0), vec2(1000.0, 500.0)));
        // kleiner als die Vorschau: mittig, nicht verschiebbar
        let (r, pan) = place(520.0, 400.0, 100, 50, 1.0, vec2(10.0, 10.0));
        assert_eq!((r.min, pan), (pos2(210.0, 175.0), Vec2::ZERO));
    }

    /// Vorher/Nachher genau: links das Original bis zum Strich, rechts das Ergebnis, Textur-Ausschnitte passend; bei
    /// Zoom nur der sichtbare Teil; Strich am Rand = nur eine Seite
    #[test]
    fn split_preview_composition_is_exact() {
        let view = Rect::from_min_max(pos2(0.0, 0.0), pos2(300.0, 200.0));
        let img = Rect::from_min_max(pos2(10.0, 20.0), pos2(210.0, 120.0));
        let [l, r] = split_parts(img, view, 60.0);
        assert_eq!(l, Some((Rect::from_min_max(pos2(10.0, 20.0), pos2(60.0, 120.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(0.25, 1.0)))));
        assert_eq!(r, Some((Rect::from_min_max(pos2(60.0, 20.0), pos2(210.0, 120.0)), Rect::from_min_max(pos2(0.25, 0.0), pos2(1.0, 1.0)))));
        // Strich links vom Bild: nur das Ergebnis; rechts davon: nur das Original
        assert_eq!(split_parts(img, view, 0.0)[0], None);
        assert_eq!(split_parts(img, view, 0.0)[1].map(|p| p.1), Some(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))));
        assert_eq!(split_parts(img, view, 300.0)[1], None);
        // vergrößert (Bild 1000 × 500, nur die Mitte sichtbar)
        let big = Rect::from_min_size(pos2(-350.0, -150.0), vec2(1000.0, 500.0));
        let [l, r] = split_parts(big, view, 150.0);
        assert_eq!(l, Some((Rect::from_min_max(pos2(0.0, 0.0), pos2(150.0, 200.0)), Rect::from_min_max(pos2(0.35, 0.3), pos2(0.5, 0.7)))));
        assert_eq!(r, Some((Rect::from_min_max(pos2(150.0, 0.0), pos2(300.0, 200.0)), Rect::from_min_max(pos2(0.5, 0.3), pos2(0.65, 0.7)))));
        assert_eq!(invert_px(&[0, 10, 255, 128]), vec![255, 245, 0, 128]);
    }

    /// Bild-Projekt aus einem kleinen Testbild (eingefügt wie „gravieren“)
    fn image_project() -> (Project, Arc<Source>, String) {
        let mut px = Vec::new();
        for y in 0..20u32 {
            for x in 0..40u32 {
                px.extend_from_slice(&[(x * 6) as u8, (y * 12) as u8, 90, 255]);
            }
        }
        let l = picture::Loaded { img: Rgba { w: 40, h: 20, px } };
        let mut seed = 5;
        let (shape, source) = picture::create_shape("a.png", &l, 20.0, 10.0, 10.0, &mut seed).unwrap();
        let src = shape["img"]["src"].as_str().unwrap().to_string();
        let text = serde_json::to_string(&json!({ "format": "cnc-craft-project", "version": 1, "bed": { "w": 300, "h": 200 },
            "shapes": [{ "id": "r", "type": "rect", "x": 0, "y": 0, "w": 10, "h": 10 }, shape] })).unwrap();
        (Project::parse(&text).ok().unwrap(), Arc::new(source), src)
    }

    fn open(p: &Project, source: &Arc<Source>, src: &str) -> EngWin {
        let (shape, img) = imgwin::lite_of(&p.shapes()[1]);
        EngWin::new(shape, img, "a.png".into(), None, source.clone(), src)
    }

    fn frames(ctx: &egui::Context, tx: &Texts, w: &mut EngWin, n: usize) -> (Option<bool>, Vec<String>) {
        let mut out = (None, vec![]);
        for _ in 0..n {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 900.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| out = eng_ui(ui.ctx(), tx, w));
        }
        out
    }

    /// ohne Bildschirm: Fenster zeichnet, Ergebnis und Original kommen aus dem Hintergrund, Regler ändern nur das Fenster
    #[test]
    fn the_window_draws_and_computes_without_a_screen() {
        let tx = Texts::new("de");
        let (p, source, src) = image_project();
        let mut w = open(&p, &source, &src);
        let ctx = egui::Context::default();
        for _ in 0..400 {
            assert_eq!(frames(&ctx, &tx, &mut w, 1).0, None);
            if w.res.is_some() && w.orig.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let (gw, gh, _) = picture::grid(&w.shape, &w.img).unwrap();
        assert_eq!(w.shown().map(|b| (b.gw, b.gh)), Some((gw, gh)));
        assert!(w.orig.is_some());
        // Titel und Knöpfe passen ins Programm-Fenster (die Trennlinie zog es früher auf die volle Höhe)
        let r = ctx.memory(|m| m.area_rect(egui::Id::unique("eng-window"))).unwrap();
        assert!(r.height() > VIEW.y && r.height() < 640.0, "{r:?}");
        // Ergebnis gleich der Rechnung der Ansicht auf dem Bett (gleiche Form, gleiche Einstellungen)
        assert_eq!(w.shown().unwrap().burn, picture::burn_with(&source, &p.shapes()[1]).unwrap().burn);
        // Haken „Füll-Einstellungen der Laser-Ebene“: das Raster folgt der Ebene, auch wenn sie sich ändert
        w.img[crate::imgscan::KEY] = true.into();
        for (iv, n) in [(0.5, 1.0), (0.25, 2.0)] {
            w.layer = Some(serde_json::json!({ "id": "a", "name": "Foto", "mode": "fill", "interval": iv, "angle": 45, "fillKind": "cross", "speed": 3000, "passes": 1 }));
            let (mw, _) = picture::size_mm(&w.shape).unwrap();
            let k = w.key().unwrap();
            assert!(k.contains(&format!("{}", (mw * 2.0 * n).round())), "{k}");
            frames(&ctx, &tx, &mut w, 2);
        }
        w.layer = None;
        // andere Einstellung: neu gerechnet
        w.img = imgwin::apply_fx(&w.img, "waves", 6.0);
        let k = w.key();
        for _ in 0..400 {
            frames(&ctx, &tx, &mut w, 1);
            if w.res.as_ref().map(|r| Some(r.0.clone())) == Some(k.clone()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(w.res.as_ref().map(|r| Some(r.0.clone())), Some(k));
        // ganz zoomen und Strich: zeichnet weiter ohne Fehler
        w.zoom = 4;
        w.split = 0.0;
        frames(&ctx, &tx, &mut w, 2);
    }

    /// Übernehmen = genau ein Schritt im Verlauf (Bild bleibt); Abbrechen lässt das Projekt Byte für Byte gleich
    #[test]
    fn apply_is_one_undo_step_and_cancel_changes_nothing() {
        let tx = Texts::new("de");
        let (mut p, source, src) = image_project();
        let text = |p: &Project| serde_json::to_string(p.shapes()).unwrap();
        let start = text(&p);
        let mut ed = crate::edit::Editor::new(3);
        // Abbrechen: Regler im Fenster geändert, Fenster weg
        let mut w = open(&p, &source, &src);
        let ctx = egui::Context::default();
        frames(&ctx, &tx, &mut w, 2);
        w.img = imgwin::read(&w.img, &imgwin::Ctl { br: 40.0, inv: true, ..imgwin::fill(&w.img) });
        assert_ne!(w.img, imgwin::lite_of(&p.shapes()[1]).1);
        frames(&ctx, &tx, &mut w, 2);
        drop(w);
        assert_eq!(text(&p), start);
        assert_eq!(ed.steps().len(), 0);
        // Übernehmen
        let mut w = open(&p, &source, &src);
        w.img = imgwin::apply_preset(&w.img, "bw", &w.small.g);
        assert!(imgwin::apply_engrave(&mut p, &mut ed, &w.id, w.img.clone()));
        assert_eq!(ed.steps().len(), 1);
        let s = &p.shapes()[1];
        assert_eq!((s["img"]["preset"].clone(), s["img"]["src"].as_str()), (json!("bw"), Some(src.as_str())));
        assert_eq!(imgwin::type_name(&tx, &s["img"]), tx.t("eng.p.bw"));
        // ohne Änderung übernommen: kein Schritt; zurücknehmen = wie vorher
        let (_, same) = imgwin::lite_of(&p.shapes()[1]);
        assert!(imgwin::apply_engrave(&mut p, &mut ed, &w.id, same));
        assert_eq!(ed.steps().len(), 1);
        assert!(ed.undo(&mut p));
        assert_eq!(text(&p), start);
        // Form gelöscht, während das Fenster offen war
        assert!(!imgwin::apply_engrave(&mut p, &mut ed, "nope", w.img.clone()));
    }
}
