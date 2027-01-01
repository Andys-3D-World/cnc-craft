//! SYMBOLE DER APP (core/src/icons.rs, hier unverändert eingebunden): 24 × 24, Linien 1,7, runde Enden – wie `icon()` in
//! src/ui/icons.ts. Jedes Symbol wird einmal je Größe in weiß gerastert (resvg) und beim Zeichnen eingefärbt.
use crate::appicons::ICONS;
#[cfg(test)]
pub use crate::appicons::all;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions};
use std::collections::HashMap;

#[derive(Default)]
pub struct Icons {
    cache: HashMap<(usize, u32), Option<TextureHandle>>,
    /// eigene Zeichen (Verlauf-Leiste, zweite Werkzeugzeile): Name, Größe
    own: HashMap<(&'static str, u32), Option<TextureHandle>>,
}

/// Index eines Namens; unbekannt = „select“ (wie icon() in der App)
pub fn index(name: &str) -> usize {
    ICONS.iter().position(|(n, _)| *n == name).or_else(|| ICONS.iter().position(|(n, _)| *n == "select")).unwrap_or(0)
}

/// Das ganze SVG wie in der App, Farbe weiß (eingefärbt wird beim Zeichnen)
pub fn svg(body: &str, width: f32) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round">{}</svg>"##,
        body.replace("currentColor", "#ffffff")
    )
}

/// Quadrat mit `px` Bildpunkten Kantenlänge
pub fn raster(body: &str, px: u32) -> Option<ColorImage> {
    raster_w(body, px, 1.7)
}

pub fn raster_w(body: &str, px: u32, width: f32) -> Option<ColorImage> {
    raster_svg(&svg(body, width), 24.0, px)
}

/// ganzes SVG mit der Kantenlänge `side` auf `px` Bildpunkte
pub fn raster_svg(svg: &str, side: f32, px: u32) -> Option<ColorImage> {
    raster_rect(svg, side, px, px)
}
/// ganzes SVG mit der Breite `side` auf `w` × `h` Bildpunkte
pub fn raster_rect(svg: &str, side: f32, w: u32, h: u32) -> Option<ColorImage> {
    let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).ok()?;
    let mut pm = resvg::tiny_skia::Pixmap::new(w, h)?;
    let s = w as f32 / side;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(s, s), &mut pm.as_mut());
    Some(ColorImage::from_rgba_premultiplied([w as usize, h as usize], pm.data()))
}

/// SVG so groß wie möglich ins Bild `w` × `h`: Der Inhalt bestimmt den Ausschnitt, `rim` = freier Rand (Anteil der Breite)
pub fn raster_fit(svg: &str, rim: f32, w: u32, h: u32) -> Option<ColorImage> {
    let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).ok()?;
    let mut pm = resvg::tiny_skia::Pixmap::new(w, h)?;
    let b = tree.root().abs_stroke_bounding_box();
    let (w1, h1, rim) = (w as f32, h as f32, rim * w as f32);
    let s = ((w1 - 2.0 * rim) / b.width().max(1e-3)).min((h1 - 2.0 * rim) / b.height().max(1e-3));
    let t = resvg::tiny_skia::Transform::from_scale(s, s).post_translate((w1 - b.width() * s) / 2.0 - b.x() * s, (h1 - b.height() * s) / 2.0 - b.y() * s);
    resvg::render(&tree, t, &mut pm.as_mut());
    Some(ColorImage::from_rgba_premultiplied([w as usize, h as usize], pm.data()))
}

/// Blatt mit vier Marken und einem Teil darauf
const PHOTO_SCAN: &str = r#"<path d="M3 7V3h4M17 3h4v4M21 17v4h-4M7 21H3v-4"/><path d="M8 15.5V10l3-2.5h5v5l-3 3z"/><circle cx="12" cy="11.5" r="1.3"/>"#;

/// Herz mit Textreihen
const TEXT_IN_SHAPE: &str = r#"<path d="M12 21C5.5 16.5 2.5 12.8 2.5 8.8A5 5 0 0 1 12 6.6a5 5 0 0 1 9.5 2.2c0 4-3 7.7-9.5 12.2z"/><path d="M6.5 9.8h11M7.8 13h8.4M10.3 16.2h3.4"/>"#;

/// drei Balken, die einem Bogen folgen, darunter der Bogen
const WARP: &str = r#"<path d="M3 19c4.5-6 13.5-6 18 0"/><path d="M5.6 13.2L2.8 9.6l3.4-2.7 2.7 4M10.2 10.6L9.7 5h4.6l-.5 5.6M15.1 10.9l2.7-4 3.4 2.7-2.8 3.6"/>"#;

/// Platte, mit durchgehenden Schnitten in Teile geteilt
const PANEL_PLAN: &str = r#"<rect x="2.5" y="4" width="19" height="16" rx="1"/><path d="M2.5 12.5h19M10 4v8.5M15.5 12.5V20"/><path d="M5 8.2h2.6M12.8 8.2h5.8M6 16.2h6" stroke-dasharray="1.6 1.4"/>"#;

/// Umriss eines L mit gestrichelter Linie in der Mitte
const CENTRE_LINE: &str = r#"<path d="M4 3h6v12h10v6H4z"/><path d="M7 5v13h11" stroke-dasharray="2.2 2"/>"#;

/// zwei gerade Enden, dazwischen eine geschwungene Kurve
const BLEND: &str = r#"<path d="M3 19h4M17 5h4"/><path d="M7 19c6 0 4-14 10-14" stroke-dasharray="2.6 2.4"/><circle cx="7" cy="19" r="1.6"/><circle cx="17" cy="5" r="1.6"/>"#;

/// drei Scheiben versetzt übereinander mit Aufhängeloch
const LAYER_ORN: &str = r#"<circle cx="12" cy="13.5" r="7.5"/><path d="M7.2 19.3a7.5 7.5 0 0 0 9.6 0"/><path d="M5.6 17a7.5 7.5 0 0 0 12.8 0"/><circle cx="12" cy="13.5" r="4"/><circle cx="12" cy="3.6" r="1.6"/>"#;

/// Relief: zwei Berge und ein Teil, das darauf gesetzt wird
const RELIEF_MIX: &str = r#"<path d="M3 20h18"/><path d="M4 20c1.5-6 3-8 5-8s3 3 4.500 3 2-2 3.500-2 2.500 3 3.500 7"/><rect x="11" y="3" width="6" height="4.500" rx="1"/><path d="M14 7.500v3.500M12.500 9.500l1.500 1.500 1.500-1.500"/>"#;

/// zwei Blätter übereinander und ein Auge
const DRAW_LAYERS: &str = r#"<path d="M12 3l9 4.5-9 4.5-9-4.5z"/><path d="M3 12l5 2.5"/><path d="M9.5 18s2.2-3.6 5.8-3.6S21 18 21 18s-2.2 3.6-5.7 3.6S9.5 18 9.5 18z"/><circle cx="15.3" cy="18" r="1.2"/>"#;

/// Platine mit Leiterbahnen und Lötaugen
const PCB: &str = r#"<rect x="3.5" y="3.5" width="17" height="17" rx="2"/><circle cx="8" cy="8" r="1.4"/><circle cx="16" cy="16" r="1.4"/><circle cx="8" cy="16.5" r="1.4"/><path d="M9.4 8h4l2.6 2.6v4M9.4 16.5h2l2-2"/>"#;

const HOLE_PATTERNS: &str = r#"<rect x="3.5" y="3.5" width="17" height="17" rx="2"/><circle cx="12" cy="12" r="4"/><circle cx="7" cy="7" r="1"/><circle cx="17" cy="7" r="1"/><circle cx="7" cy="17" r="1"/><circle cx="17" cy="17" r="1"/>"#;

impl Icons {
    /// Symbol `name` in `rect` (quadratisch) in der Farbe `tint`
    pub fn paint(&mut self, ctx: &egui::Context, p: &egui::Painter, name: &str, rect: Rect, tint: Color32) {
        // Befehle, die es nur in diesem Programm gibt
        if name == "photoScan" {
            return self.paint_own(ctx, p, "photoScan", PHOTO_SCAN, 1.7, rect, tint);
        }
        if name == "textInShape" {
            return self.paint_own(ctx, p, "textInShape", TEXT_IN_SHAPE, 1.7, rect, tint);
        }
        if name == "warp" {
            return self.paint_own(ctx, p, "warp", WARP, 1.7, rect, tint);
        }
        if name == "panelPlan" {
            return self.paint_own(ctx, p, "panelPlan", PANEL_PLAN, 1.7, rect, tint);
        }
        if name == "centreLine" {
            return self.paint_own(ctx, p, "centreLine", CENTRE_LINE, 1.7, rect, tint);
        }
        if name == "blend" {
            return self.paint_own(ctx, p, "blend", BLEND, 1.7, rect, tint);
        }
        if name == "layerOrnament" {
            return self.paint_own(ctx, p, "layerOrnament", LAYER_ORN, 1.7, rect, tint);
        }
        if name == "reliefMix" {
            return self.paint_own(ctx, p, "reliefMix", RELIEF_MIX, 1.7, rect, tint);
        }
        if name == "drawLayers" {
            return self.paint_own(ctx, p, "drawLayers", DRAW_LAYERS, 1.7, rect, tint);
        }
        if name == "pcb" {
            return self.paint_own(ctx, p, "pcb", PCB, 1.7, rect, tint);
        }
        if name == "holePatterns" {
            return self.paint_own(ctx, p, "holePatterns", HOLE_PATTERNS, 1.7, rect, tint);
        }
        let i = index(name);
        let px = (rect.width().max(rect.height()) * ctx.pixels_per_point()).round().clamp(8.0, 160.0) as u32;
        let tex = self.cache.entry((i, px)).or_insert_with(|| raster(ICONS[i].1, px).map(|img| ctx.load_texture(format!("ico-{}-{px}", ICONS[i].0), img, TextureOptions::LINEAR)));
        if let Some(t) = tex {
            p.image(t.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
        }
    }

    /// eigenes Zeichen (SVG-Inhalt in 24 × 24) mit Strichstärke `width`
    #[allow(clippy::too_many_arguments)]
    pub fn paint_own(&mut self, ctx: &egui::Context, p: &egui::Painter, name: &'static str, body: &'static str, width: f32, rect: Rect, tint: Color32) {
        let px = (rect.width().max(rect.height()) * ctx.pixels_per_point()).round().clamp(8.0, 160.0) as u32;
        let tex = self.own.entry((name, px)).or_insert_with(|| raster_w(body, px, width).map(|img| ctx.load_texture(format!("own-{name}-{px}"), img, TextureOptions::LINEAR)));
        if let Some(t) = tex {
            p.image(t.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_app_icon_draws_something() {
        for (name, body) in ICONS {
            let img = raster(body, 24).unwrap_or_else(|| panic!("{name}: kein Bild"));
            let ink = img.pixels().iter().filter(|c| c.a() > 0).count();
            assert!(ink > 8, "{name}: leer");
        }
        assert_eq!(ICONS[index("gibt-es-nicht")].0, "select");
    }
}
