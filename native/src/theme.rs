//! AUSSEHEN WIE DIE APP (dunkles Thema aus src/styles.css): Farben, Rundungen, Schrift und ein paar gemalte Knöpfe.
//! Maße in Punkten = CSS-Pixel der App (Grundschrift 13 px, die meisten Texte 0,78 rem ≈ 10 px; `readable` hebt sie an).
//! Schrift: uifont.rs, Schalter und Listen: controls.rs, Größe je Bildschirm: uiscale.rs.
use crate::icons::Icons;
use eframe::egui::{self, Color32, CornerRadius, FontDefinitions, FontFamily, FontId, Rect, Response, Sense, Stroke, StrokeKind, Vec2};
use std::sync::Arc;

pub const BG_APP: Color32 = Color32::from_rgb(0x17, 0x17, 0x1c);
pub const BG_INPUT: Color32 = Color32::from_rgb(0x19, 0x19, 0x20);
pub const BG_PANEL: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x26);
pub const BG_PANEL2: Color32 = Color32::from_rgb(0x26, 0x26, 0x2f);
pub const BORDER: Color32 = Color32::from_rgb(0x3c, 0x3c, 0x48);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x32);
pub const ACCENT: Color32 = Color32::from_rgb(0x6d, 0x4a, 0xff);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x85, 0x4a, 0xff);
/// rgba(109, 74, 255, 0.35)
pub const ACCENT_GLOW: Color32 = Color32::from_rgba_unmultiplied_const(109, 74, 255, 89);
pub const DANGER: Color32 = Color32::from_rgb(0xff, 0x57, 0x57);
pub const WARNING: Color32 = Color32::from_rgb(0xff, 0xc0, 0x43);
pub const SUCCESS: Color32 = Color32::from_rgb(0x34, 0xd1, 0x7b);
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xee);
pub const MUTED: Color32 = Color32::from_rgb(0xa3, 0xa3, 0xb2);
pub const DIM: Color32 = Color32::from_rgb(0x80, 0x80, 0x90);
/// Schiene der Schieber, Rollbalken
pub const RAIL: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x46);
/// Knopf, über dem die Maus steht
pub const RAISED: Color32 = Color32::from_rgb(0x30, 0x30, 0x3b);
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

/// Kleine Schrift etwas größer als angegeben: die Maße stammen aus der alten App und waren schwer zu lesen
/// (9 → 10,2 · 10,2 → 10,9 · 11 → 11,4 · ab 12 unverändert)
pub fn readable(size: f32) -> f32 {
    if size < 12.0 { size + (12.0 - size) * 0.4 } else { size }
}
pub fn font(size: f32, w: W) -> FontId {
    let size = readable(size);
    match w {
        W::Regular => FontId::proportional(size),
        W::Semi => FontId::new(size, FontFamily::Name("semi".into())),
        W::Bold => FontId::new(size, FontFamily::Name("bold".into())),
    }
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(readable(size))
}

/// Einmal beim Start: Schrift, Farben, Abstände
pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    // auf jedem System dieselben Schriften (uifont.rs); egui hat dahinter noch Pfeile und Emojis
    let own = crate::uifont::fonts();
    for (k, d) in own.data {
        fonts.font_data.insert(k.to_string(), Arc::new(d));
    }
    let base = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let base_mono = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let chain = |first: &[&str], then: &[String]| first.iter().map(|s| s.to_string()).chain(then.iter().cloned()).collect::<Vec<_>>();
    // Pfeile stehen nur in der festbreiten Schrift von egui: überall ganz hinten dazu
    let base: Vec<String> = base.iter().chain(base_mono.iter().filter(|f| !base.contains(f))).cloned().collect();
    fonts.families.insert(FontFamily::Proportional, chain(&[own.regular, own.symbols], &base));
    fonts.families.insert(FontFamily::Name("semi".into()), chain(&[own.semi, own.symbols, own.regular], &base));
    fonts.families.insert(FontFamily::Name("bold".into()), chain(&[own.bold, own.symbols, own.regular], &base));
    fonts.families.insert(FontFamily::Monospace, chain(&[own.mono, own.symbols, own.regular], &base_mono));
    // Chinesisch zuletzt: die Schrift hat auch Pfeile, doppelt so breit – die sollen in keiner Sprache von dort kommen
    if let Some([regular, semi, bold]) = own.cjk {
        for (family, name) in [
            (FontFamily::Proportional, regular),
            (FontFamily::Name("semi".into()), semi),
            (FontFamily::Name("bold".into()), bold),
            (FontFamily::Monospace, regular),
        ] {
            fonts.families.entry(family).or_default().push(name.into());
        }
    }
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
        s.spacing.slider_rail_height = 5.0;
        s.spacing.interact_size.y = 24.0;
        s.spacing.window_margin = egui::Margin::same(14);
        s.spacing.menu_margin = egui::Margin::same(5);
        // Rollbalken immer zeigen, nicht erst unter der Maus: sonst merkt niemand, dass darunter noch Felder kommen
        s.spacing.scroll.floating_width = 4.0;
        s.spacing.scroll.dormant_handle_opacity = 0.35;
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
        // Schieber: gefüllt bis zum Griff, damit man den Wert auch ohne Zahl sieht
        v.slider_trailing_fill = true;
        v.handle_shape = egui::style::HandleShape::Circle;
        v.error_fg_color = DANGER;
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = BG_PANEL;
        w.noninteractive.weak_bg_fill = BG_PANEL;
        w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        w.noninteractive.corner_radius = CornerRadius::same(5);
        // Knöpfe (weak_bg_fill) wie .btn-secondary der App: Fläche bg-panel-2, beim Darüberfahren Rand in Akzentfarbe.
        // bg_fill malt Schiene und Griff der Schieber und Rollbalken: hell genug, dass man sie sieht
        for (wv, fill, button, stroke, fg) in [
            (&mut w.inactive, RAIL, BG_PANEL2, BORDER, TEXT),
            (&mut w.hovered, MUTED, RAISED, ACCENT, TEXT),
            (&mut w.active, ACCENT_HOVER, ACCENT_GLOW, ACCENT, TEXT),
            (&mut w.open, BG_PANEL2, BG_PANEL2, ACCENT, TEXT),
        ] {
            wv.bg_fill = fill;
            wv.weak_bg_fill = button;
            wv.bg_stroke = Stroke::new(1.0, stroke);
            wv.fg_stroke = Stroke::new(1.0, fg);
            wv.corner_radius = CornerRadius::same(7);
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
        Look::Strip => (if hover { RAISED } else { BG_PANEL2 }, if hover { MUTED } else { BORDER }, 8),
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

/// Knopf der linken Leiste: Symbol mit Namen darunter (leer = nur das Symbol). Ohne Rand, nur der gewählte hat Farbe
pub fn nav_button(ui: &mut egui::Ui, icons: &mut Icons, rect: Rect, icon: &str, name: &str, on: bool, enabled: bool) -> Response {
    let (rect, resp) = alloc(ui, Slot::At(rect), enabled);
    let hot = enabled && (resp.hovered() || resp.has_focus());
    let p = ui.painter();
    let r = if resp.is_pointer_button_down_on() && enabled { rect.shrink(1.0) } else { rect };
    p.rect_filled(r, 9, if on { ACCENT_GLOW } else if hot { RAISED } else { Color32::TRANSPARENT });
    if on {
        p.rect_stroke(r, 9, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
    }
    let a = if enabled { 1.0 } else { 0.35 };
    let mut mid = r.center();
    if !name.is_empty() {
        // lange Wörter (Französisch, Polnisch) etwas kleiner, damit sie nie abgeschnitten sind
        let mut size = 9.2;
        let fit = |s: f32| p.layout_no_wrap(name.to_string(), font(s, W::Regular), TEXT);
        let mut g = fit(size);
        while g.size().x > r.width() - 2.0 && size > 6.0 {
            size -= 0.4;
            g = fit(size);
        }
        mid.y = r.min.y + 15.5;
        let col = if on || hot { TEXT } else { MUTED };
        p.galley_with_override_text_color(egui::pos2(r.center().x - g.size().x / 2.0, r.max.y - 4.0 - g.size().y), g, col.gamma_multiply(a));
    }
    icons.paint(ui.ctx(), p, icon, Rect::from_center_size(mid, Vec2::splat(20.0)), if on { ACCENT_HOVER } else { TEXT }.gamma_multiply(a));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, name));
    resp
}

/// Dreieck eines Knopfs der linken Leiste: neben dem Symbol, damit es keinen Namen verdeckt
pub fn nav_tri(ui: &egui::Ui, r: Rect, names: bool) {
    let y = if names { r.min.y + 27.5 } else { r.center().y + 12.0 };
    fly_tri(ui, Rect::from_min_max(r.min, egui::pos2(r.center().x + 21.0, y)));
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
        Btn::Secondary => (if hover { RAISED } else { BG_PANEL2 }, BORDER, TEXT),
        Btn::Danger => (BG_PANEL2, DANGER, DANGER),
    };
    if !enabled {
        // button:disabled { opacity: 0.4 } – der ganze Knopf verblasst, auch Fläche und Rand
        (fill, stroke, fg) = (fill.gamma_multiply(0.45), stroke.gamma_multiply(0.45), fg.gamma_multiply(0.45));
    }
    p.rect_filled(rect, 7, fill);
    if stroke != Color32::TRANSPARENT {
        p.rect_stroke(rect, 7, Stroke::new(1.0, stroke), StrokeKind::Inside);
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

/// Überschrift eines Abschnitts in einem Fenster (controls.rs), mit Abstand darüber und darunter
pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(8.0);
    crate::controls::heading(ui, text);
    ui.add_space(3.0);
}

thread_local! {
    /// wo Fenster hin dürfen (unter der Kopfleiste) und wo sie aufgehen (Mitte der Zeichenfläche); jedes Bild gesetzt
    static ROOM: std::cell::Cell<Option<(Rect, egui::Pos2)>> = const { std::cell::Cell::new(None) };
}
/// `room` = Platz für Fenster, `middle` = hier gehen sie auf (nicht über dem rechten Feld mit Start und Stopp)
pub fn set_room(room: Rect, middle: egui::Pos2) {
    ROOM.with(|m| m.set(Some((room, middle))));
}
/// Platz für Fenster: alles unter der Kopfleiste. Damit rechnen, nicht mit `content_rect`, sonst ragt ein Fenster hinaus
pub fn room(ctx: &egui::Context) -> Rect {
    ROOM.with(std::cell::Cell::get).map_or_else(|| ctx.content_rect(), |r| r.0)
}
/// Fenster, überall gleich: geht über der Zeichenfläche auf, lässt sich danach verschieben, bleibt aber unter der
/// Kopfleiste und im Programmfenster. Symbole im Titel fallen weg. Links bleibt Platz für das „?“ (winhelp.rs)
pub fn window<'a>(title: impl Into<String>) -> egui::Window<'a> {
    let w = egui::Window::new((egui::Atom::custom(egui::IdSalt::new("win-help"), Vec2::splat(crate::winhelp::SIZE)), crate::imgwin::no_icons(&title.into()))).pivot(egui::Align2::CENTER_CENTER);
    match ROOM.with(std::cell::Cell::get) {
        Some((room, middle)) => w.default_pos(middle).constrain_to(room),
        None => w,
    }
}

/// Größe eines Bildes in einem Fenster: `ideal`, in einem kleinen Programmfenster so viel kleiner, dass daneben und
/// darunter noch `rest` Platz hat (Rand, Titel, Felder, Fußleiste)
pub fn fit(ctx: &egui::Context, ideal: Vec2, rest: Vec2) -> Vec2 {
    let free = room(ctx).size() - rest;
    Vec2::new(ideal.x.min(free.x.max(220.0)), ideal.y.min(free.y.max(160.0))).floor()
}
/// Platz rechts neben dem Inhalt für den Rollbalken, damit er auf nichts liegt
pub const BAR: f32 = 8.0;
/// Höhe für einen Teil eines Fensters, der sich rollen lässt: `ideal`, in einem kleinen Programmfenster so viel weniger,
/// dass Titel, Rand und Fußleiste (zusammen 150) und dazu noch `rest` Platz haben
pub fn tall(ctx: &egui::Context, ideal: f32, rest: f32) -> f32 {
    ideal.min((room(ctx).height() - 150.0 - rest).max(100.0)).floor()
}
/// Rollbereich, höchstens `h` hoch; der Balken bekommt eigenen Platz (`BAR`) und liegt so auf keinem Feld
pub fn roll_area(ui: &mut egui::Ui, id: &str, h: f32) -> egui::ScrollArea {
    ui.spacing_mut().scroll.floating_allocated_width = BAR;
    egui::ScrollArea::vertical().id_salt(id).max_height(h).min_scrolled_height(h).auto_shrink([false, true])
}
/// Spalte mit Feldern neben einem Bild: höchstens `h` hoch, was darunter läge, lässt sich rollen
pub fn column<R>(ui: &mut egui::Ui, w: f32, h: f32, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.vertical(|ui| {
        // zuerst die Breite: sonst nimmt sich der Rollbereich allen freien Platz und das Fenster wächst
        ui.set_width(w + BAR);
        egui::ScrollArea::vertical().id_salt("fields").max_height(h).min_scrolled_height(h).auto_shrink([false, true]).show(ui, |ui| {
            ui.set_width(w);
            body(ui)
        }).inner
    }).inner
}

/// Rückfrage oder kleines Fenster, das zuerst eine Antwort braucht: überall derselbe Rahmen, dahinter abgedunkelt
pub fn modal(id: impl std::hash::Hash + std::fmt::Debug) -> egui::Modal {
    let frame = egui::Frame::new().fill(BG_PANEL).stroke(Stroke::new(1.0, BORDER)).corner_radius(12).inner_margin(18);
    egui::Modal::new(egui::Id::unique(id)).frame(frame).backdrop_color(Color32::from_black_alpha(153))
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
    /// leeres Kästchen (so war es mit „✔“). Geprüft gegen die eigenen Schriften und die eingebauten Ersatzschriften von egui.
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

    /// A picture with a column of fields: the window is as wide as both and no higher than the program window, however long
    /// the column is
    #[test]
    fn a_window_with_a_column_stays_inside() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(980.0, 600.0));
        let mut size = Vec2::ZERO;
        for _ in 0..4 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                let pic = fit(ui.ctx(), Vec2::new(520.0, 640.0), Vec2::new(370.0, 220.0));
                assert_eq!(pic, Vec2::new(520.0, 380.0));
                let w = window("x").collapsible(false).resizable(false).show(ui.ctx(), |ui| {
                    ui.horizontal_top(|ui| {
                        ui.allocate_exact_size(pic, egui::Sense::hover());
                        column(ui, 290.0, pic.y, |ui| (0..60).for_each(|i| drop(ui.label(format!("field {i}")))));
                    });
                });
                size = w.unwrap().response.rect.size();
            });
        }
        assert!((810.0..900.0).contains(&size.x) && size.y < 600.0, "{size:?}");
    }

    #[test]
    fn ui_symbols_have_a_glyph() {
        let mut all: Vec<Vec<u8>> = crate::uifont::fonts().data.iter().map(|(_, d)| (*d.font).as_ref().to_vec()).collect();
        all.extend(FontDefinitions::default().font_data.values().map(|d| (*d.font).as_ref().to_vec()));
        let faces: Vec<ttf_parser::Face> = all.iter().filter_map(|b| ttf_parser::Face::parse(b, 0).ok()).collect();
        assert!(!faces.is_empty());
        for c in ['✓', '↖', '↗', '↙', '↘', '■', '−', '▾', '▴', '⚠', '·', '…', '→', '×', '•', 'Ø', 'κ', 'ε', '↻', '↺', '⊕', '÷', '–', '▦', '●', '↑', '←', '↓', '∘', '◎', '°', '⌂', '⌥', '⏎', '③', '⑳', 'ⓘ'] {
            assert!(faces.iter().any(|f| f.glyph_index(c).is_some()), "no glyph for {c:?} (U+{:04X})", c as u32);
        }
    }
}
