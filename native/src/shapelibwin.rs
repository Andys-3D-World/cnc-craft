//! FORMEN-BIBLIOTHEK im Probestück – wie src-ui/slw.rs (Fenster) und src/editor/shapeLibrary.ts (Einfügen, Größe merken).
//! Reiter wählen, Form anklicken = einfügen (in gewählter Breite mitten aufs Bett). Formen, Vorschaubilder und die
//! SVG-Datei zum Einfügen kommen unverändert aus core/src/shapelib.rs; eingelesen wird die Datei wie jeder SVG-Import
//! (import.rs). Nichts geht an die Maschine.
use crate::shapelib::{self, Shape, CATS};
use crate::texts::Texts;
use crate::theme;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, Sense, TextureHandle, TextureOptions, Vec2};

/// gemerkte Breite (wie localStorage der App)
pub const KEY_SIZE: &str = "cnc_craft_shape_lib_size";

pub struct SlWin {
    shapes: Vec<Shape>,
    cat: &'static str,
    size: f64,
    tex: Vec<(&'static str, Option<TextureHandle>)>,
}

/// gemerkte Breite lesen: > 0, sonst 50 (savedSize der App)
pub fn saved_size(v: Option<&str>) -> f64 {
    v.and_then(|s| s.trim().parse::<f64>().ok()).filter(|v| *v > 0.0).unwrap_or(50.0)
}

/// Vorschaubild (weiß, wird beim Zeichnen eingefärbt)
fn raster(d: &str, px: u32) -> Option<ColorImage> {
    let svg = shapelib::shape_svg(d, px as f64).replace("<svg ", "<svg xmlns=\"http://www.w3.org/2000/svg\" ").replace("currentColor", "#ffffff");
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).ok()?;
    let mut pm = resvg::tiny_skia::Pixmap::new(px, px)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut pm.as_mut());
    Some(ColorImage::from_rgba_premultiplied([px as usize, px as usize], pm.data()))
}

/// Was nach einem Klick eingefügt wird: Dateiname, SVG-Text, Name, Breite
pub struct Insert {
    pub file: String,
    pub svg: String,
    pub name: String,
    pub size: f64,
}

/// Datei zum Einfügen wie `pick` in slw.rs
pub fn insert_of(tx: &Texts, s: &Shape, size: f64, bed: [f64; 2]) -> Insert {
    let name = tx.t(&format!("sl.{}", s.id));
    Insert { file: shapelib::file_name(&name), svg: shapelib::shape_file(&s.d, size, bed[0], bed[1]), name, size }
}

impl SlWin {
    pub fn new(size: f64) -> Self {
        SlWin { shapes: shapelib::shapes(), cat: CATS[0], size, tex: Vec::new() }
    }

    /// Fenster; Rückgabe: (offen bleiben, angeklickte Form, neue Breite zum Merken)
    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts, bed: [f64; 2]) -> (bool, Option<Insert>, Option<f64>) {
        let (mut open, mut close) = (true, false);
        let (mut pick, mut keep) = (None, None);
        crate::theme::window(format!("🔷 {}", tx.t("sl.title"))).id(egui::Id::unique("shape-lib")).open(&mut open).collapsible(false).resizable(false).default_width(560.0).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for c in CATS {
                    if ui.selectable_label(self.cat == c, tx.t(&format!("sl.cat.{c}"))).clicked() {
                        self.cat = c;
                    }
                }
            });
            ui.add_space(6.0);
            let px = (46.0 * ctx.pixels_per_point()).round() as u32;
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                    for i in 0..self.shapes.len() {
                        if self.shapes[i].cat != self.cat {
                            continue;
                        }
                        let (id, name) = (self.shapes[i].id, tx.t(&format!("sl.{}", self.shapes[i].id)));
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(98.0, 84.0), Sense::click());
                        let p = ui.painter();
                        let hover = resp.hovered();
                        p.rect_filled(rect, 6, if hover { theme::BG_PANEL2 } else { theme::BG_INPUT });
                        p.rect_stroke(rect, 6, egui::Stroke::new(1.0, if hover { theme::ACCENT } else { theme::BORDER }), egui::StrokeKind::Inside);
                        let tex = match self.tex.iter().position(|(k, _)| *k == id) {
                            Some(k) => self.tex[k].1.clone(),
                            None => {
                                let t = raster(&self.shapes[i].d, px).map(|img| ctx.load_texture(format!("sl-{id}"), img, TextureOptions::LINEAR));
                                self.tex.push((id, t.clone()));
                                t
                            }
                        };
                        if let Some(t) = tex {
                            let r = Rect::from_center_size(Pos2::new(rect.center().x, rect.min.y + 29.0), Vec2::splat(46.0));
                            p.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), if hover { theme::ACCENT } else { theme::TEXT });
                        }
                        let g = {
                            // lange Namen brauchen zwei Zeilen
                            let mut job = egui::text::LayoutJob::simple(name.clone(), theme::font(9.4, theme::W::Regular), theme::MUTED, 92.0);
                            job.halign = egui::Align::Center;
                            p.layout_job(job)
                        };
                        p.galley(Pos2::new(rect.center().x, rect.max.y - 15.0 - g.size().y / 2.0), g, Color32::WHITE);
                        if resp.on_hover_text(name).clicked() {
                            pick = Some(i);
                        }
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(tx.t("sl.size"));
                let mut v = self.size;
                if ui.add(crate::calcnum::dv(egui::DragValue::new(&mut v)).range(1.0..=100000.0).speed(1.0)).changed() && v > 0.0 {
                    self.size = v;
                    keep = Some(v);
                }
            });
            ui.label(egui::RichText::new(tx.t("sl.hint")).color(theme::MUTED));
            if crate::pagelook::footer(ui, &tx.t("dlg.close"), "", false, |_| {}).0 {
                close = true;
            }
        });
        let ins = pick.map(|i| insert_of(tx, &self.shapes[i], self.size, bed));
        if ins.is_some() || close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        (open, ins, keep)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_and_file_like_the_app() {
        assert_eq!(saved_size(None), 50.0);
        assert_eq!(saved_size(Some("0")), 50.0);
        assert_eq!(saved_size(Some("-3")), 50.0);
        assert_eq!(saved_size(Some("80.5")), 80.5);
        let tx = Texts::new("en");
        let all = shapelib::shapes();
        let s = all.iter().find(|s| s.cat == "basic").unwrap();
        let ins = insert_of(&tx, s, 40.0, [400.0, 300.0]);
        assert_eq!(ins.svg, shapelib::shape_file(&s.d, 40.0, 400.0, 300.0));
        assert!(ins.file.ends_with(".svg"));
        // die Datei liest der SVG-Import wie jede andere: eine Form, 40 mm breit, mitten auf dem Bett
        let mut seed = 3u64;
        let out = crate::import::import(&tx, &ins.file, ins.svg.as_bytes(), [400.0, 300.0], &mut seed).unwrap();
        assert!(!out.shapes.is_empty());
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for sh in &out.shapes {
            for q in sh["points"].as_array().into_iter().flatten() {
                let x = q["x"].as_f64().unwrap() / 2.0;
                lo = lo.min(x);
                hi = hi.max(x);
            }
        }
        assert!((hi - lo - 40.0).abs() < 0.5, "{lo} {hi}");
        assert!(((hi + lo) / 2.0 - 200.0).abs() < 0.5);
        // jedes Vorschaubild lässt sich zeichnen
        for s in &all {
            assert!(raster(&s.d, 46).is_some(), "{}", s.id);
        }
        // Texte in allen Sprachen
        for l in ["de", "en", "fr", "es", "it", "nl", "pl", "zh"] {
            let t = Texts::new(l);
            for s in &all {
                assert!(t.has(&format!("sl.{}", s.id)), "{l}: sl.{}", s.id);
            }
        }
    }
}
