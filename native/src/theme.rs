//! AUSSEHEN WIE DIE APP (dunkles Thema aus src/styles.css): Farben, Rundungen, Schrift und ein paar gemalte Knöpfe.
//! Maße in Punkten = CSS-Pixel der App (Grundschrift 13 px, die meisten Texte 0,78 rem ≈ 10 px).
use crate::icons::Icons;
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Rect, Response, Sense, Stroke, StrokeKind, Vec2};
use std::sync::Arc;

pub const BG_APP: Color32 = Color32::from_rgb(0x17, 0x17, 0x1c);
pub const BG_INPUT: Color32 = Color32::from_rgb(0x19, 0x19, 0x20);
pub const BG_PANEL: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x26);
pub const BG_PANEL2: Color32 = Color32::from_rgb(0x26, 0x26, 0x2f);
pub const BORDER: Color32 = Color32::from_rgb(0x35, 0x35, 0x3f);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x32);
pub const ACCENT: Color32 = Color32::from_rgb(0x6d, 0x4a, 0xff);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x85, 0x4a, 0xff);
/// rgba(109, 74, 255, 0.35)
pub const ACCENT_GLOW: Color32 = Color32::from_rgba_unmultiplied_const(109, 74, 255, 89);
pub const DANGER: Color32 = Color32::from_rgb(0xff, 0x57, 0x57);
pub const WARNING: Color32 = Color32::from_rgb(0xff, 0xc0, 0x43);
pub const SUCCESS: Color32 = Color32::from_rgb(0x34, 0xd1, 0x7b);
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xee);
pub const MUTED: Color32 = Color32::from_rgb(0x8d, 0x8d, 0x9c);
pub const DIM: Color32 = Color32::from_rgb(0x5b, 0x5b, 0x6a);
/// Schrift und Zeichen auf der Akzentfarbe (Ausgewähltes): in beiden Themen weiß. Ein Hauch neben reinem Weiß, damit das helle
/// Thema (lighttheme.rs) den Rand eines aktiven Felds erkennt: egui malt ihn in derselben Farbe
pub const ON_ACCENT: Color32 = Color32::from_rgb(255, 255, 254);
pub const HEART: Color32 = Color32::from_rgb(0xe8, 0x44, 0x5a);
/// Farben der Spalten in den Aufklapp-Tafeln (.fly-col-* in styles.css)
pub const FLY_ORANGE: Color32 = Color32::from_rgb(0xf0, 0x8c, 0x00);
pub const FLY_PINK: Color32 = Color32::from_rgb(0xe8, 0x58, 0x9a);
pub const FLY_TEAL: Color32 = Color32::from_rgb(0x22, 0xa6, 0xb3);

/// Zeichenfläche (canvasColors in src/theme.ts, dunkel)
pub const CANVAS_BG: Color32 = Color32::from_rgb(0x10, 0x10, 0x14);
pub const CANVAS_BED: Color32 = Color32::from_rgb(0x16, 0x16, 0x1c);
pub const GRID_MINOR: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 9);
pub const GRID_MAJOR: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 23);
pub const LABEL: Color32 = Color32::from_rgb(0x6d, 0x6d, 0x7c);
pub const BED_EDGE: Color32 = Color32::from_rgb(0xff, 0x4d, 0x4d);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum W {
    Regular,
    Semi,
    Bold,
}

pub fn font(size: f32, w: W) -> FontId {
    match w {
        W::Regular => FontId::proportional(size),
        W::Semi => FontId::new(size, FontFamily::Name("semi".into())),
        W::Bold => FontId::new(size, FontFamily::Name("bold".into())),
    }
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Schrift des Systems wie in der App (Inter → Segoe UI → -apple-system → Roboto): Mac San Francisco, Windows Segoe UI,
/// Linux DejaVu/Noto. Fehlt sie, bleibt die eingebaute Schrift von egui. Fett über die Achse „wght“ bzw. eigene Dateien.
fn system_fonts() -> (Vec<(String, FontData)>, Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
    let read = |paths: &[&str]| paths.iter().find_map(|p| std::fs::read(p).ok());
    let wght = |w: f32| egui::epaint::text::FontTweak { coords: egui::epaint::text::VariationCoords::new([(b"wght", w)]), ..Default::default() };
    let mut data = Vec::new();
    let (mut reg, mut semi, mut bold, mut mono) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let regular = read(&[
        "/System/Library/Fonts/SFNS.ttf",
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        // Flatpak (Laufzeit von freedesktop.org) und Fedora
        "/usr/share/fonts/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    ]);
    if let Some(bytes) = regular {
        let bytes: Arc<[u8]> = bytes.into();
        let variable = !FontData::from_owned(bytes.to_vec()).variation_axes().is_empty();
        data.push(("ui".to_string(), FontData::from_owned(bytes.to_vec())));
        reg.push("ui".to_string());
        if variable {
            data.push(("ui-semi".to_string(), FontData::from_owned(bytes.to_vec()).tweak(wght(600.0))));
            data.push(("ui-bold".to_string(), FontData::from_owned(bytes.to_vec()).tweak(wght(760.0))));
            semi.push("ui-semi".to_string());
            bold.push("ui-bold".to_string());
        } else {
            if let Some(b) = read(&["C:\\Windows\\Fonts\\seguisb.ttf", "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf", "/usr/share/fonts/noto/NotoSans-SemiBold.ttf"]) {
                data.push(("ui-semi".to_string(), FontData::from_owned(b)));
                semi.push("ui-semi".to_string());
            }
            if let Some(b) = read(&[
                "C:\\Windows\\Fonts\\segoeuib.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
            ]) {
                data.push(("ui-bold".to_string(), FontData::from_owned(b)));
                bold.push("ui-bold".to_string());
            }
            if semi.is_empty() {
                semi = bold.clone();
            }
        }
    }
    if let Some(b) = read(&[
        "/System/Library/Fonts/SFNSMono.ttf",
        "C:\\Windows\\Fonts\\consola.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "/usr/share/fonts/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
    ]) {
        data.push(("mono".to_string(), FontData::from_owned(b)));
        mono.push("mono".to_string());
    }
    // Zeichen wie ✓ ③ ◀, die Segoe UI (Windows) und Noto Sans (Linux) nicht haben: als letzte Reserve eine Symbolschrift.
    // reg steht auch hinter der halbfetten und fetten Schrift (apply)
    if cfg!(not(target_os = "macos")) {
        if let Some(b) = read(&["C:\\Windows\\Fonts\\seguisym.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/TTF/DejaVuSans.ttf", "/usr/share/fonts/dejavu/DejaVuSans.ttf", "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf"]) {
            data.push(("symbols".to_string(), FontData::from_owned(b)));
            reg.push("symbols".to_string());
            mono.push("symbols".to_string());
        }
    }
    (data, reg, semi, bold, mono)
}

/// Einmal beim Start: Schrift, Farben, Abstände
pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let (data, reg, semi, bold, mono_fonts) = system_fonts();
    for (k, d) in data {
        fonts.font_data.insert(k, Arc::new(d));
    }
    let base = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let base_mono = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let chain = |first: &[String], then: &[String]| first.iter().chain(then.iter()).cloned().collect::<Vec<_>>();
    let prop = chain(&reg, &base);
    fonts.families.insert(FontFamily::Proportional, prop.clone());
    fonts.families.insert(FontFamily::Name("semi".into()), chain(&semi, &prop));
    fonts.families.insert(FontFamily::Name("bold".into()), chain(&bold, &prop));
    fonts.families.insert(FontFamily::Monospace, chain(&mono_fonts, &base_mono));
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        use egui::TextStyle as T;
        s.text_styles.insert(T::Small, font(9.0, W::Regular));
        s.text_styles.insert(T::Body, font(10.2, W::Regular));
        s.text_styles.insert(T::Button, font(10.2, W::Regular));
        s.text_styles.insert(T::Heading, font(14.0, W::Bold));
        s.text_styles.insert(T::Monospace, mono(10.2));
        s.spacing.item_spacing = Vec2::new(6.0, 4.0);
        s.spacing.button_padding = Vec2::new(10.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.window_margin = egui::Margin::same(14);
        s.spacing.menu_margin = egui::Margin::same(5);
        let v = &mut s.visuals;
        v.dark_mode = true;
        v.panel_fill = BG_PANEL;
        v.window_fill = BG_PANEL;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(9);
        v.extreme_bg_color = BG_INPUT;
        v.faint_bg_color = BG_PANEL2;
        v.hyperlink_color = ACCENT_HOVER;
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0, ON_ACCENT);
        v.text_cursor.stroke = Stroke::new(1.5, ACCENT_HOVER);
        v.warn_fg_color = WARNING;
        v.error_fg_color = DANGER;
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = BG_PANEL;
        w.noninteractive.weak_bg_fill = BG_PANEL;
        w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        w.noninteractive.corner_radius = CornerRadius::same(5);
        // Knöpfe (weak_bg_fill) wie .btn-secondary der App: Fläche bg-panel-2, beim Darüberfahren Rand in Akzentfarbe;
        // Felder und Haken (bg_fill) bleiben dunkel
        for (wv, fill, button, stroke, fg) in [
            (&mut w.inactive, BG_INPUT, BG_PANEL2, BORDER, TEXT),
            (&mut w.hovered, BG_PANEL2, BG_INPUT, ACCENT, TEXT),
            (&mut w.active, ACCENT_GLOW, ACCENT_GLOW, ACCENT, TEXT),
            (&mut w.open, BG_PANEL2, BG_PANEL2, ACCENT, TEXT),
        ] {
            wv.bg_fill = fill;
            wv.weak_bg_fill = button;
            wv.bg_stroke = Stroke::new(1.0, stroke);
            wv.fg_stroke = Stroke::new(1.0, fg);
            wv.corner_radius = CornerRadius::same(6);
            wv.expansion = 0.0;
        }
    });
}

/// Wie ein Knopf aussieht (Klassen der App)
#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    /// .btn-tool-icon in der linken Leiste: 38 × 38, Fläche bg-panel-2, Rand, Rundung 8
    Strip,
    /// .btn-cmd in der oberen Leiste: ohne Rand, beim Überfahren Fläche
    Cmd,
    /// Symbol in der Knopf-Gruppe der Kopfleiste: rund, ohne Rand; Überfahren = Hauch, an = Akzent-Fläche
    Ghost,
}

/// Wo ein Knopf hinkommt (feste Stelle, wie die Maße der App)
#[derive(Clone, Copy)]
pub enum Slot {
    At(Rect),
    /// im Fluss der Seite (nächste freie Stelle), in dieser Größe
    Flow(Vec2),
}

fn alloc(ui: &mut egui::Ui, slot: Slot, enabled: bool) -> (Rect, Response) {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    match slot {
        Slot::At(r) => (r, ui.allocate_rect(r, sense)),
        Slot::Flow(size) => ui.allocate_exact_size(size, sense),
    }
}

/// Ein Symbol-Knopf; `on` = eingeschaltet (Akzent), `enabled` = sonst grau, Hinweis wie in der App
#[allow(clippy::too_many_arguments)]
pub fn icon_button(ui: &mut egui::Ui, icons: &mut Icons, look: Look, slot: Slot, icon: &str, icon_size: f32, on: bool, enabled: bool, tint: Option<Color32>) -> Response {
    let (rect, resp) = alloc(ui, slot, enabled);
    let size = rect.size();
    let hover = enabled && resp.hovered();
    let p = ui.painter();
    let (fill, stroke, radius) = match look {
        Look::Strip if on => (ACCENT_GLOW, ACCENT, 8),
        Look::Strip => (if hover { Color32::from_rgb(0x2e, 0x2e, 0x39) } else { BG_PANEL2 }, if hover { MUTED } else { BORDER }, 8),
        Look::Cmd if on => (ACCENT_GLOW, ACCENT, 5),
        Look::Cmd => (if hover { BG_PANEL2 } else { Color32::TRANSPARENT }, if hover { BORDER } else { Color32::TRANSPARENT }, 5),
        Look::Ghost if on => (ACCENT_GLOW, Color32::TRANSPARENT, (size.y / 2.0) as u8),
        Look::Ghost => (if hover { Color32::from_white_alpha(16) } else { Color32::TRANSPARENT }, Color32::TRANSPARENT, (size.y / 2.0) as u8),
    };
    let r = if resp.is_pointer_button_down_on() && enabled { rect.shrink(rect.width() * 0.025) } else { rect };
    p.rect_filled(r, radius, fill);
    if stroke != Color32::TRANSPARENT {
        p.rect_stroke(r, radius, Stroke::new(1.0, stroke), StrokeKind::Inside);
    }
    let mut col = tint.unwrap_or(match look {
        Look::Ghost if hover || on => TEXT,
        Look::Ghost => MUTED,
        _ => TEXT,
    });
    if !enabled {
        col = col.gamma_multiply(0.35);
    }
    let ir = Rect::from_center_size(r.center(), Vec2::splat(icon_size));
    icons.paint(ui.ctx(), p, icon, ir, col);
    resp
}

/// Kleines Dreieck unten rechts (.fly-tri): Knopf öffnet eine Liste
pub fn fly_tri(ui: &egui::Ui, rect: Rect) {
    let (x, y) = (rect.max.x - 2.0, rect.max.y - 2.0);
    ui.painter().add(egui::Shape::convex_polygon(vec![egui::pos2(x, y - 4.0), egui::pos2(x, y), egui::pos2(x - 4.0, y)], MUTED, Stroke::NONE));
}

/// Text-Knopf der App: Primär (Akzent-Verlauf), Sekundär (bg-panel-2 mit Rand) oder Stopp (roter Rand)
#[derive(Clone, Copy, PartialEq)]
pub enum Btn {
    Primary,
    Secondary,
    Danger,
}

#[allow(clippy::too_many_arguments)]
pub fn text_button(ui: &mut egui::Ui, icons: &mut Icons, kind: Btn, slot: Slot, icon: Option<&str>, text: &str, enabled: bool) -> Response {
    let (rect, resp) = alloc(ui, slot, enabled);
    let hover = enabled && resp.hovered();
    let p = ui.painter();
    let (mut fill, mut stroke, mut fg) = match kind {
        Btn::Primary => (if hover { ACCENT_HOVER } else { ACCENT }, Color32::TRANSPARENT, Color32::WHITE),
        Btn::Secondary => (if hover { Color32::from_rgb(0x2e, 0x2e, 0x39) } else { BG_PANEL2 }, BORDER, TEXT),
        Btn::Danger => (BG_PANEL2, DANGER, DANGER),
    };
    if !enabled {
        // button:disabled { opacity: 0.4 } – der ganze Knopf verblasst, auch Fläche und Rand
        (fill, stroke, fg) = (fill.gamma_multiply(0.45), stroke.gamma_multiply(0.45), fg.gamma_multiply(0.45));
    }
    p.rect_filled(rect, 8, fill);
    if stroke != Color32::TRANSPARENT {
        p.rect_stroke(rect, 8, Stroke::new(1.0, stroke), StrokeKind::Inside);
    }
    let f = font(9.9, if kind == Btn::Primary { W::Semi } else { W::Regular });
    let galley = p.layout_no_wrap(text.to_string(), f, fg);
    let isz = if icon.is_some() && !text.is_empty() { 12.0 + 5.0 } else if icon.is_some() { 12.0 } else { 0.0 };
    let total = isz + galley.size().x;
    let mut x = rect.center().x - total / 2.0;
    if let Some(i) = icon {
        icons.paint(ui.ctx(), p, i, Rect::from_center_size(egui::pos2(x + 6.0, rect.center().y), Vec2::splat(12.0)), fg);
        x += isz;
    }
    p.galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, fg);
    resp
}

/// Abschnitts-Überschrift (.menu-trigger): klein, fett, Großbuchstaben, gedämpft
pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(format!("·  {}  ·", text.to_uppercase())).font(font(9.4, W::Bold)).color(DIM));
    ui.add_space(2.0);
}

thread_local! {
    /// Mitte des Programmfensters (jedes Bild gesetzt)
    static MIDDLE: std::cell::Cell<egui::Pos2> = const { std::cell::Cell::new(egui::Pos2::ZERO) };
}
pub fn set_middle(ctx: &egui::Context) {
    MIDDLE.with(|m| m.set(ctx.content_rect().center()));
}
/// Fenster wie die der App: geht in der Mitte auf, lässt sich danach verschieben. Symbole im Titel fallen weg
/// (viele fehlen in den Schriften und wären dort ein Ersatz-Zeichen). Links bleibt Platz für das „?“ (winhelp.rs)
pub fn window<'a>(title: impl Into<String>) -> egui::Window<'a> {
    egui::Window::new((egui::Atom::custom(egui::IdSalt::new("win-help"), Vec2::splat(crate::winhelp::SIZE)), crate::imgwin::no_icons(&title.into()))).pivot(egui::Align2::CENTER_CENTER).default_pos(MIDDLE.with(std::cell::Cell::get))
}

/// Platz für die Trennlinie zwischen zwei Spalten in `horizontal_top`; gibt die Lage für [`column_line`] zurück.
/// `ui.separator()` geht dort nicht: es nimmt die ganze freie Höhe und zieht das Fenster über den Rand hinaus
pub fn column_gap(ui: &mut egui::Ui) -> f32 {
    ui.allocate_exact_size(Vec2::new(9.0, 1.0), egui::Sense::hover()).0.center().x
}

/// Trennlinie, so hoch wie die höhere der beiden Spalten – nach beiden Spalten rufen
pub fn column_line(ui: &egui::Ui, x: f32) {
    ui.painter().vline(x, ui.min_rect().y_range(), Stroke::new(1.0, BORDER_SUBTLE));
}

/// Einzeiliges Textfeld, Schrift in der Mitte der Höhe: der Stil von egui 0.38 setzt sie sonst nach oben. Ein eigenes
/// `.align(…)` dahinter gilt weiter
pub fn line(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).align(egui::Align2::LEFT_CENTER)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zeichen, die Knöpfe und Hinweise als Symbol benutzen, müssen in einer der Schriften stehen – sonst zeigt egui ein
    /// leeres Kästchen (so war es mit „✔“). Geprüft gegen die Systemschrift und die eingebauten Ersatzschriften von egui.
    /// Ein Klick wirkt genau einmal: erscheint eine neue Tabelle, rechnet egui das Bild ein zweites Mal – aber ohne die
    /// Eingaben noch einmal zu liefern. Schützt Knöpfe, die etwas an die Maschine schicken
    #[test]
    fn a_click_counts_once_even_when_a_grid_appears() {
        let ctx = egui::Context::default();
        let mut hits = 0;
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(400.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                if ui.put(Rect::from_min_size(egui::pos2(10.0, 10.0), Vec2::new(80.0, 30.0)), egui::Button::new("x")).clicked() {
                    hits += 1;
                    egui::Grid::new(("neu", hits)).show(ui, |ui| ui.label("a"));
                }
            });
        };
        let at = egui::pos2(40.0, 25.0);
        frame(vec![egui::Event::PointerMoved(at)]);
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(vec![press(true)]);
        frame(vec![press(false)]);
        frame(vec![]);
        assert_eq!(hits, 1);
    }

    #[test]
    fn ui_symbols_have_a_glyph() {
        let (data, ..) = system_fonts();
        let mut all: Vec<Vec<u8>> = data.iter().map(|(_, d)| (*d.font).as_ref().to_vec()).collect();
        all.extend(FontDefinitions::default().font_data.values().map(|d| (*d.font).as_ref().to_vec()));
        let faces: Vec<ttf_parser::Face> = all.iter().filter_map(|b| ttf_parser::Face::parse(b, 0).ok()).collect();
        assert!(!faces.is_empty());
        for c in ['✓', '↖', '↗', '↙', '↘', '■', '−', '▾', '▴', '⚠', '·', '…', '→', '×', '•', 'Ø', 'κ', 'ε', '↻', '↺', '⊕', '÷', '–', '▦', '●', '↑', '←', '↓', '∘', '◎', '°'] {
            assert!(faces.iter().any(|f| f.glyph_index(c).is_some()), "no glyph for {c:?} (U+{:04X})", c as u32);
        }
    }
}
