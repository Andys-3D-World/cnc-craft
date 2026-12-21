//! FENSTER „BEISPIELBILD AUSPROBIEREN“ (Extras → Vorbereiten, Befehlssuche): vier selbst gezeichnete Bilder
//! (samplepics.rs) als Bildkarten. Ein Klick gibt das Bild wie ein geöffnetes Bild in die Wahl
//! „Was soll mit dem Bild geschehen?“ (nachzeichnen, Kanten finden, gravieren, Relief, V-Stichel).
use crate::samplepics::{self, SAMPLES};
use crate::texts::Texts;
use crate::theme::{self, ACCENT, BORDER, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, vec2, Color32, ColorImage, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions};

/// Größe des Bildes, das in die Wahl geht (Punkte je Seite)
const SIZE: u32 = 800;
const THUMB: u32 = 140;

#[derive(Default)]
pub struct SampleWin {
    thumbs: Vec<TextureHandle>,
}

/// Bild als PNG-Datei (wie eine geöffnete Datei)
pub fn png(kind: &str) -> Vec<u8> {
    use image::ImageEncoder;
    let px = samplepics::render(kind, SIZE);
    let mut buf = Vec::new();
    let _ = image::codecs::png::PngEncoder::new(&mut buf).write_image(&px, SIZE, SIZE, image::ExtendedColorType::Rgba8);
    buf
}

impl SampleWin {
    /// None = offen lassen, Some("") = schließen, Some(art) = dieses Bild nehmen
    fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> Option<&'static str> {
        if self.thumbs.is_empty() {
            self.thumbs = SAMPLES
                .iter()
                .map(|k| {
                    let px = samplepics::render(k, THUMB);
                    ctx.load_texture(format!("sample-{k}"), ColorImage::from_rgba_unmultiplied([THUMB as usize, THUMB as usize], &px), TextureOptions::LINEAR)
                })
                .collect();
        }
        let mut pick = None;
        let mut open = true;
        crate::theme::window(tx.t("smp.title")).id(egui::Id::unique("samplepics")).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.label(RichText::new(tx.t("smp.intro")).color(MUTED));
            ui.add_space(8.0);
            ui.horizontal_top(|ui| {
                for (n, k) in SAMPLES.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(170.0, 236.0), Sense::click());
                    let p = ui.painter();
                    let hot = resp.hovered();
                    p.rect_filled(r, 8, theme::BG_INPUT);
                    p.rect_stroke(r, 8, Stroke::new(if hot { 2.0 } else { 1.0 }, if hot { ACCENT } else { BORDER }), StrokeKind::Inside);
                    let img = egui::Rect::from_min_size(r.min + vec2(15.0, 12.0), vec2(140.0, 140.0));
                    p.image(self.thumbs[n].id(), img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                    p.text(egui::pos2(r.min.x + 12.0, r.min.y + 162.0), egui::Align2::LEFT_TOP, tx.t(&format!("smp.{k}")), theme::font(11.5, W::Bold), TEXT);
                    let g = p.layout(tx.t(&format!("smp.{k}For")), theme::font(9.8, W::Regular), MUTED, 146.0);
                    p.galley(egui::pos2(r.min.x + 12.0, r.min.y + 182.0), g, MUTED);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        pick = Some(*k);
                    }
                }
            });
        });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return Some("");
        }
        pick
    }
}

impl App {
    pub(crate) fn samples_open(&mut self) {
        self.ex.samples = Some(SampleWin::default());
    }

    pub(crate) fn samples_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.samples.take() else { return };
        match w.ui(ctx, &self.tx) {
            None => self.ex.samples = Some(w),
            Some("") => {}
            Some(k) => {
                let name = format!("{}.png", self.tx.t(&format!("smp.{k}")));
                self.import_image(name, png(k));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::{Texts, LANGS};

    #[test]
    fn png_opens_as_a_picture() {
        for k in SAMPLES {
            let img = crate::picture::decode(&png(k)).unwrap();
            assert_eq!((img.w, img.h), (SIZE, SIZE), "{k}");
        }
    }

    #[test]
    fn texts_exist_in_every_language() {
        for (l, _) in LANGS {
            let tx = Texts::new(l);
            let mut keys = vec!["smp.title".to_string(), "smp.intro".into(), "tip.cmd.samplePics".into(), "trace.edges".into(), "trace.edgesTip".into(),
                "trace.edgeLo".into(), "trace.edgeHi".into(), "img.edges".into(), "img.edgesD".into(), "cam.use".into(), "cam.useTip".into()];
            for k in SAMPLES {
                keys.push(format!("smp.{k}"));
                keys.push(format!("smp.{k}For"));
            }
            for k in keys {
                assert!(tx.has(&k), "{l}: {k}");
            }
        }
    }
}
