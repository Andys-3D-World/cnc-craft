//! AUSSEHEN DER SEITEN „Bibliothek“ und „Einrichten“ wie in der App (src/styles.css): Karte `.workshop-panel`,
//! Überschrift `h2`, Beschreibung `.panel-desc`, Unterreiter `.setup-tab`, Knöpfe `.btn-primary`/`.btn-secondary`,
//! Kästen `.sp-card`, Hinweise `.wr-note`/`.wr-warn`/`.wr-test`, Plaketten `.wr-chip`, Umschalter `.wr-level`.
//! Maße in Punkten = CSS-Pixel der App. Nur für diese Seiten – das Thema für alles (theme.rs) bleibt unverändert.
//!
//! Zum Vergleichen mit Bildern der App: Umgebungsvariable `CNC_NATIVE_SHOW` öffnet beim Start eine Seite
//! (`lib`, `setup.cal`, `setup.flash`, `setup.wiring`, `setup.prog`, `job.0`…`job.2`, `mach.0`…`mach.3`).
use crate::emotext;
use crate::theme::{self, W, ACCENT, ACCENT_HOVER, BG_APP, BG_INPUT, BG_PANEL, BG_PANEL2, BORDER, DANGER, MUTED, SUCCESS, TEXT};
use crate::App;
use eframe::egui::{self, epaint, pos2, vec2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind};

/// Karte der Seite (.workshop-panel): Hintergrund der App, mittig, höchstens `max_w` breit, Rand, Rundung 12.
/// Gibt die Innenfläche (ohne `pad`) zurück. `top` = Abstand oben/unten (margin 30 bzw. 16)
pub fn page_card(ui: &egui::Ui, area: Rect, max_w: f32, top: f32, pad: f32) -> Rect {
    let p = ui.painter();
    p.rect_filled(area, 0.0, BG_APP);
    let side = 14.0;
    let w = (area.width() - 2.0 * side).min(max_w).max(200.0);
    let x0 = area.center().x - w / 2.0;
    let card = Rect::from_min_max(pos2(x0, area.min.y + top), pos2(x0 + w, (area.max.y - top).max(area.min.y + top + 40.0)));
    p.rect_filled(card, 12, BG_PANEL);
    p.rect_stroke(card, 12, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    card.shrink(pad)
}

/// Karte wie `page_card`, aber so hoch wie ihr Inhalt; gerollt wird die ganze Seite (.tab-content der App) – nicht der
/// Inhalt in einer festen Karte
pub fn scroll_card(ui: &mut egui::Ui, area: Rect, id: &str, max_w: f32, top: f32, pad: f32, body: impl FnOnce(&mut egui::Ui)) {
    ui.painter().rect_filled(area, 0.0, BG_APP);
    let w = (area.width() - 28.0).min(max_w).max(200.0);
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.set_clip_rect(area.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
            let at = pos2(area.center().x - w / 2.0, ui.cursor().min.y + top);
            let bg = ui.painter().add(egui::Shape::Noop);
            let inner = Rect::from_min_size(at + vec2(pad, pad), vec2(w - 2.0 * pad, f32::INFINITY));
            let out = ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                ui.set_width(w - 2.0 * pad);
                body(ui);
            });
            let card = Rect::from_min_max(at, pos2(at.x + w, out.response.rect.max.y + pad));
            ui.painter().set(bg, epaint::RectShape::new(card, 12, BG_PANEL, Stroke::new(1.0, BORDER), StrokeKind::Inside));
            ui.allocate_rect(Rect::from_min_max(card.min, card.max + vec2(0.0, top)), Sense::hover());
        });
    });
}

/// Seiten-Überschrift (.workshop-panel h2: 1,15 rem fett); `icon` = Symbol davor wie das Emoji der App
pub fn h2(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, icon: Option<&str>, text: &str) {
    let f = theme::font(15.0, W::Bold);
    let g = ui.painter().layout_no_wrap(text.to_string(), f, TEXT);
    let iw = if icon.is_some() { 22.0 } else { 0.0 };
    let (r, _) = ui.allocate_exact_size(vec2(iw + g.size().x, g.size().y.max(18.0)), Sense::hover());
    if let Some(i) = icon {
        icons.paint(ui.ctx(), ui.painter(), i, Rect::from_center_size(pos2(r.min.x + 8.0, r.center().y), egui::Vec2::splat(15.0)), TEXT);
    }
    ui.painter().galley(pos2(r.min.x + iw, r.center().y - g.size().y / 2.0), g, TEXT);
}

/// Beschreibung unter der Überschrift (.panel-desc: gedämpft, 13 px, Zeilenhöhe 1,5)
pub fn desc(ui: &mut egui::Ui, text: &str) {
    emotext::label(ui, text, theme::font(13.0, W::Regular), MUTED);
}

/// Zwischen-Überschrift in einem Kasten (.sp-card h3: 0,92 rem fett)
pub fn h3(ui: &mut egui::Ui, text: &str) {
    emotext::label(ui, text, theme::font(12.0, W::Bold), TEXT);
}

/// Knopf der App im Fluss: `primary` = .btn-primary (Akzent, weiß, halbfett), sonst .btn-secondary (Fläche, Rand).
/// `danger` färbt Text und Rand rot (.btn-danger-outline / .sp-factory)
pub fn button(ui: &mut egui::Ui, text: &str, primary: bool, danger: bool, enabled: bool) -> Response {
    button_tone(ui, text, if primary { Tone::Primary } else if danger { Tone::Danger } else { Tone::Plain }, enabled)
}

/// Farbe eines Knopfs
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    Primary,
    /// rot
    Danger,
    /// bernstein, nur die Schrift (.sp-factory)
    Amber,
    /// rote Fläche, weiße Schrift (.sp-rst-go) – der Knopf, der wirklich löscht
    DangerFill,
}
/// Bernstein der App (.sp-factory)
pub const AMBER: Color32 = Color32::from_rgb(0xff, 0xb5, 0x47);

/// Bernstein für geänderte Werte (.sp-changed)
pub const CHANGED: Color32 = Color32::from_rgb(0xff, 0xb0, 0x20);

/// Höhe einer Knopf-Reihe (der große Knopf)
pub const BTN_H: f32 = 30.0;

/// Rückfrage wie .dlg-box der App: 18 px Rand, `width` samt Rand, dahinter abgedunkelt
pub fn modal<R>(ctx: &egui::Context, id: &str, width: f32, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    theme::modal(("look-modal", id))
        .show(ctx, |ui| {
            ui.set_width(width - 38.0);
            body(ui)
        })
        .inner
}

pub fn button_tone(ui: &mut egui::Ui, text: &str, tone: Tone, enabled: bool) -> Response {
    button_w(ui, text, tone, enabled, 0.0)
}
/// Knopf, mindestens `min_w` breit (in Fenstern: flex 1)
pub fn button_w(ui: &mut egui::Ui, text: &str, tone: Tone, enabled: bool, min_w: f32) -> Response {
    let primary = matches!(tone, Tone::Primary | Tone::DangerFill);
    let f = theme::font(if primary { 11.0 } else { 10.4 }, if primary { W::Semi } else { W::Regular });
    let g = emotext::layout(ui.painter(), text, &f, Color32::PLACEHOLDER, f32::INFINITY, None);
    let (padx, h) = if primary { (12.0, BTN_H) } else { (10.0, 27.0) };
    // nebeneinander in Fenstern gleich hoch (flex: stretch)
    let h = if min_w > 60.0 { BTN_H } else { h };
    let (rect, resp) = ui.allocate_exact_size(vec2((g.size().x + 2.0 * padx).max(min_w), h), if enabled { Sense::click() } else { Sense::hover() });
    let hover = enabled && resp.hovered();
    let r = if enabled && resp.is_pointer_button_down_on() { rect.shrink2(rect.size() * 0.015) } else { rect };
    let p = ui.painter();
    let a = if enabled { 1.0 } else { 0.4 };
    let edge_col = match tone {
        Tone::Danger => Some(DANGER),
        Tone::Amber => Some(AMBER),
        _ => None,
    };
    let fg = if primary {
        let (n, h) = if tone == Tone::DangerFill { (Color32::from_rgb(0xc0, 0x39, 0x2b), Color32::from_rgb(0xd3, 0x45, 0x36)) } else { (ACCENT, ACCENT_HOVER) };
        p.rect_filled(r, 7, if hover { h } else { n }.gamma_multiply(a));
        Color32::WHITE
    } else {
        p.rect_filled(r, 7, if hover { theme::RAISED } else if enabled { BG_PANEL2 } else { BG_PANEL2.gamma_multiply(0.5) });
        let edge = edge_col.filter(|_| tone == Tone::Danger).unwrap_or(if hover { ACCENT } else { BORDER });
        p.rect_stroke(r, 7, Stroke::new(1.0, edge.gamma_multiply(a)), StrokeKind::Inside);
        edge_col.unwrap_or(TEXT)
    };
    if resp.has_focus() {
        p.rect_stroke(r.expand(2.0), 9, Stroke::new(1.5, ACCENT_HOVER), StrokeKind::Outside);
    }
    g.paint_center(ui.ctx(), p, r, fg.gamma_multiply(a));
    resp
}

/// FENSTER-BAUSTEINE (für alle Fenster, nicht nur die Seiten)
///
/// Auswahl-Kachel: Symbol, Name, kurze Erklärung; Rand und Symbol in Akzentfarbe beim Darüberfahren.
/// `w` = Breite, die Höhe ergibt sich aus dem Text (mindestens `min_h`)
pub fn choice_tile(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, icon: &str, title: &str, desc: &str, w: f32, min_h: f32) -> Response {
    let pad = 10.0;
    let p = ui.painter().clone();
    let tg = p.layout(title.to_string(), theme::font(12.0, W::Semi), TEXT, w - 2.0 * pad - 26.0);
    let dg = p.layout(desc.to_string(), theme::font(10.5, W::Regular), MUTED, w - 2.0 * pad);
    let head = tg.size().y.max(20.0);
    let h = (pad + head + if desc.is_empty() { 0.0 } else { 6.0 + dg.size().y } + pad).max(min_h);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let hover = resp.hovered();
    let r = if resp.is_pointer_button_down_on() { rect.shrink(1.0) } else { rect };
    p.rect_filled(r, 8, if hover { BG_PANEL2 } else { BG_INPUT });
    p.rect_stroke(r, 8, Stroke::new(1.0, if hover { ACCENT } else { BORDER }), StrokeKind::Inside);
    let ir = Rect::from_min_size(r.min + vec2(pad, pad), vec2(20.0, 20.0));
    icons.paint(ui.ctx(), &p, icon, ir, if hover { ACCENT_HOVER } else { TEXT });
    // einzeilig mittig neben dem Symbol, mehrzeilig oben bündig; die Erklärung beginnt darunter
    let ty = if tg.size().y > 20.0 { ir.min.y - 1.0 } else { ir.center().y - tg.size().y / 2.0 };
    let below = (ty + tg.size().y).max(ir.max.y) + 6.0;
    p.galley(pos2(ir.max.x + 6.0, ty), tg, TEXT);
    if !desc.is_empty() {
        p.galley(pos2(r.min.x + pad, below), dg, MUTED);
    }
    if hover {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Kacheln in Spalten (so viele, wie bei `min_w` nebeneinander passen). `items`: (Symbol, Name, Erklärung).
/// Antwort: die angeklickte Nummer
pub fn choice_grid(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, items: &[(&str, String, String)], min_w: f32) -> Option<usize> {
    let gap = 8.0;
    let full = ui.available_width();
    let n = items.len().max(1);
    let cols = (((full + gap) / (min_w + gap)).floor() as usize).clamp(1, n);
    let tw = ((full - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let mut hit = None;
    for (row, chunk) in items.chunks(cols).enumerate() {
        if row > 0 {
            ui.add_space(gap);
        }
        // eine Reihe gleich hoch: die höchste Kachel bestimmt
        let p = ui.painter();
        let tall = chunk
            .iter()
            .map(|(_, t, d)| {
                let a = p.layout(t.clone(), theme::font(12.0, W::Semi), TEXT, tw - 46.0).size().y.max(20.0);
                let b = if d.is_empty() { 0.0 } else { 6.0 + p.layout(d.clone(), theme::font(10.5, W::Regular), MUTED, tw - 20.0).size().y };
                20.0 + a + b
            })
            .fold(0.0, f32::max);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (k, (icon, title, desc)) in chunk.iter().enumerate() {
                if choice_tile(ui, icons, icon, title, desc, tw, tall).clicked() {
                    hit = Some(row * cols + k);
                }
            }
        });
    }
    hit
}

/// Fußleiste eines Fensters: Trennlinie, `cancel` links (leer = keiner), Hauptknopf `ok` rechts in Akzentfarbe
/// (leer = keiner). `extra` kommt links neben den Hauptknopf (weitere Knöpfe). Antwort: (Abbrechen, Hauptknopf)
pub fn footer(ui: &mut egui::Ui, cancel: &str, ok: &str, ok_enabled: bool, extra: impl FnOnce(&mut egui::Ui)) -> (bool, bool) {
    footer_full(ui, cancel, ok, Tone::Primary, ok_enabled, |_| {}, extra)
}
/// dasselbe mit einem Hauptknopf in anderer Farbe (rot = löscht oder schaltet etwas Gefährliches ein)
pub fn footer_tone(ui: &mut egui::Ui, cancel: &str, ok: &str, tone: Tone, ok_enabled: bool, extra: impl FnOnce(&mut egui::Ui)) -> (bool, bool) {
    footer_full(ui, cancel, ok, tone, ok_enabled, |_| {}, extra)
}
/// Höhe der Fußleiste samt Trennlinie
pub const FOOT_H: f32 = 20.0 + BTN_H;
/// Rückfrage, bevor die Maschine etwas tut: „Abbrechen“ ist hervorgehoben und beim Öffnen vorgewählt (Enter bricht ab)
pub fn footer_ask(ui: &mut egui::Ui, cancel: &str, ok: &str, first: bool) -> (bool, bool) {
    foot_line(ui);
    ui.horizontal(|ui| {
        let c = button_w(ui, cancel, Tone::Primary, true, 130.0);
        if first {
            c.request_focus();
        }
        let o = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| button_w(ui, ok, Tone::Plain, true, 130.0).clicked()).inner;
        (c.clicked(), o)
    })
    .inner
}
/// Trennlinie über der Fußleiste
fn foot_line(ui: &mut egui::Ui) {
    ui.add_space(10.0);
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.min.y, Stroke::new(1.0, theme::BORDER_SUBTLE));
    ui.add_space(10.0);
}
/// alles: `left` kommt neben Abbrechen, `extra` neben den Hauptknopf
pub fn footer_full(ui: &mut egui::Ui, cancel: &str, ok: &str, tone: Tone, ok_enabled: bool, left: impl FnOnce(&mut egui::Ui), extra: impl FnOnce(&mut egui::Ui)) -> (bool, bool) {
    foot_line(ui);
    let (mut c, mut o) = (false, false);
    ui.horizontal(|ui| {
        if !cancel.is_empty() {
            c = button_w(ui, cancel, Tone::Plain, true, 100.0).clicked();
        }
        left(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !ok.is_empty() {
                o = button_w(ui, ok, tone, ok_enabled, 130.0).clicked();
            }
            extra(ui);
        });
    });
    (c, o)
}

/// Datei für ein Bild des Fensters (`CNC_NATIVE_SHOT`), sonst nichts
pub fn shot_path() -> Option<&'static std::ffi::OsString> {
    static PATH: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| std::env::var_os("CNC_NATIVE_SHOT")).as_ref()
}

/// Kasten wie .sp-card: Fläche bg-input, Rand, Rundung 8, Innenabstand 12/14, Überschrift h3
pub fn card<R>(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let out = egui::Frame::new()
        .fill(BG_INPUT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                h3(ui, title);
                ui.add_space(4.0);
            }
            body(ui)
        })
        .inner;
    ui.add_space(12.0);
    out
}

/// Art eines Hinweis-Kastens
#[derive(Clone, Copy, PartialEq)]
pub enum Note {
    /// .wr-note / .sp-warn: gelb
    Warn,
    /// .wr-warn / .fl-err: rot
    Danger,
    /// .wr-test / .fl-ok: grün
    Ok,
    /// .sp-hal-note: Akzent
    Info,
}

fn note_col(k: Note) -> Color32 {
    match k {
        Note::Warn => CHANGED,
        Note::Info => ACCENT,
        Note::Danger => DANGER,
        Note::Ok => SUCCESS,
    }
}

/// Hinweis mit farbigem Strich links (.wr-note/.wr-warn/.wr-test): Fläche 10 % der Farbe, Rundung 6
pub fn bar_note(ui: &mut egui::Ui, kind: Note, text: &str) {
    let c = note_col(kind);
    let fill = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 26);
    let resp = egui::Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin { left: 13, right: 10, top: 7, bottom: 7 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            emotext::label_lh(ui, text, theme::font(11.0, W::Regular), TEXT, 1.4);
        })
        .response;
    let r = resp.rect;
    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 }, c);
}

/// Hinweis mit Rand rundum (.sp-warn / .fl-ok / .fl-err / .fl-block): Fläche 12 %, Rand 40 %, Rundung 8
pub fn box_note(ui: &mut egui::Ui, kind: Note, text: &str) {
    let c = note_col(kind);
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 31))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 102)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            emotext::label_lh(ui, text, theme::font(10.4, W::Regular), TEXT, 1.4);
        });
}

/// Plakette wie .wr-chip: Rundung 16, Rand, beim Überfahren/gewählt in der Farbe `cc`, gewählt 15 % Fläche.
/// `text` darf mit einem Emoji anfangen (Bauteil-Symbol der App); `dim` = halb durchsichtig (nicht verfügbar)
pub fn chip(ui: &mut egui::Ui, text: &str, cc: Color32, on: bool, dim: bool) -> Response {
    let a = if dim { 0.5 } else { 1.0 };
    let g = emotext::layout(ui.painter(), text, &theme::font(10.4, W::Regular), Color32::PLACEHOLDER, f32::INFINITY, None);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 22.0, 26.0), Sense::click());
    let p = ui.painter();
    let fill = if on { Color32::from_rgba_unmultiplied(cc.r(), cc.g(), cc.b(), 38) } else { BG_PANEL };
    p.rect_filled(r, 13, fill);
    let edge = if on || resp.hovered() { cc } else { BORDER };
    p.rect_stroke(r, 13, Stroke::new(if on { 2.0 } else { 1.0 }, edge.gamma_multiply(a)), StrokeKind::Inside);
    g.paint_center(ui.ctx(), p, r, TEXT.gamma_multiply(a));
    resp
}

/// Umschalter wie .wr-level: Rahmen Rundung 10, gewählter Teil Akzent mit weißer Schrift, sonst gedämpft.
/// Gibt den angeklickten Eintrag zurück
pub fn segmented(ui: &mut egui::Ui, items: &[(String, bool)]) -> Option<usize> {
    segmented_pad(ui, items, 14.0, 32.0)
}
/// wie `segmented` mit eigenem Innenabstand und eigener Höhe (.wr-sen ist kleiner)
pub fn segmented_pad(ui: &mut egui::Ui, items: &[(String, bool)], pad: f32, h: f32) -> Option<usize> {
    let f = theme::font(10.4, W::Semi);
    let gs: Vec<emotext::Rich> = items.iter().map(|(t, _)| emotext::layout(ui.painter(), t, &f, Color32::PLACEHOLDER, f32::INFINITY, None)).collect();
    let ws: Vec<f32> = gs.iter().map(|g| g.size().x + 2.0 * pad).collect();
    let (r, _) = ui.allocate_exact_size(vec2(ws.iter().sum(), h), Sense::hover());
    let mut hit = None;
    let mut x = r.min.x;
    let n = items.len();
    for (i, ((t, on), w)) in items.iter().zip(&ws).enumerate() {
        let br = Rect::from_min_size(pos2(x, r.min.y), vec2(*w, r.height()));
        let resp = ui.interact(br, ui.scope_id().with(("seg", t.as_str(), i)), Sense::click());
        if *on {
            let cr = CornerRadius { nw: if i == 0 { 10 } else { 0 }, sw: if i == 0 { 10 } else { 0 }, ne: if i + 1 == n { 10 } else { 0 }, se: if i + 1 == n { 10 } else { 0 } };
            ui.painter().rect_filled(br, cr, ACCENT);
        }
        let col = if *on { Color32::WHITE } else if resp.hovered() { TEXT } else { MUTED };
        gs[i].paint_center(ui.ctx(), ui.painter(), br, col);
        if resp.clicked() {
            hit = Some(i);
        }
        x += w;
    }
    ui.painter().rect_stroke(r, 10, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    hit
}

/// Schrift der Reiter in einer Schalter-Gruppe (Seiten-Reiter der Kopfleiste, Unterreiter von „Einrichten“)
pub fn seg_font() -> egui::FontId {
    theme::font(11.05, W::Semi)
}

/// Breite eines Reiters in der Schalter-Gruppe: Innenabstand, Symbol (wenn `icon`), Schrift
pub fn seg_w(text_w: f32, icon: bool) -> f32 {
    14.0 + if icon { 13.0 + 6.0 } else { 0.0 } + text_w + 14.0
}

/// Mulde einer Schalter-Gruppe (dunkel, Rundung 10)
pub fn seg_well(p: &egui::Painter, r: Rect, fill: Color32) {
    p.rect_filled(r, 10, fill);
    p.rect_stroke(r, 10, Stroke::new(1.0, theme::BORDER_SUBTLE), StrokeKind::Inside);
}

/// Ein Reiter in der Mulde (24 hoch): gewählt mit Akzent-Fläche und Akzent-Symbol, überfahren mit einem Hauch
pub fn seg_tab(ui: &egui::Ui, icons: &mut crate::icons::Icons, tr: Rect, id: egui::Id, icon: Option<&str>, text: &str, on: bool) -> Response {
    let resp = ui.interact(tr, id, Sense::click());
    let p = ui.painter();
    if on {
        p.rect_filled(tr, 7, ACCENT.gamma_multiply(0.2));
        p.rect_stroke(tr, 7, Stroke::new(1.0, ACCENT.gamma_multiply(0.6)), StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(tr, 7, Color32::from_white_alpha(10));
    }
    let col = if on || resp.hovered() { TEXT } else { MUTED };
    let mut x = tr.min.x + 14.0;
    if let Some(i) = icon {
        let icol = if on { accent_text() } else { col };
        icons.paint(ui.ctx(), p, i, Rect::from_min_size(pos2(x, tr.center().y - 6.5), vec2(13.0, 13.0)), icol);
        x += 13.0 + 6.0;
    }
    p.text(pos2(x, tr.center().y), egui::Align2::LEFT_CENTER, text, seg_font(), col);
    if resp.hovered() && !on {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// helles Akzent-Violett für Symbole und Ziffern auf Akzent-Fläche
pub fn accent_text() -> Color32 {
    theme::ACCENT_GLOW.to_opaque().lerp_to_gamma(ACCENT, 0.4)
}

/// Kasten wie `card`, aber mit Nummer im Kreis vor dem Titel (Schritt 1, 2, 3 …)
pub fn step_card<R>(ui: &mut egui::Ui, n: &str, title: &str, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    card(ui, "", |ui| {
        let tw = (ui.available_width() - 30.0).max(60.0);
        let g = emotext::layout(ui.painter(), title, &theme::font(12.0, W::Bold), TEXT, tw, None);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y.max(22.0)), Sense::hover());
        let c = pos2(r.min.x + 11.0, r.min.y + 11.0);
        let p = ui.painter();
        p.circle_filled(c, 11.0, ACCENT.gamma_multiply(0.2));
        p.circle_stroke(c, 10.5, Stroke::new(1.0, ACCENT.gamma_multiply(0.6)));
        p.text(c, egui::Align2::CENTER_CENTER, n, theme::font(10.5, W::Bold), accent_text());
        g.paint(ui.ctx(), p, pos2(r.min.x + 30.0, c.y - g.size().y.min(22.0) / 2.0), TEXT);
        ui.add_space(8.0);
        body(ui)
    })
}

/// Abschnitt einer Einstellungs-Seite: Kasten mit Symbol und Überschrift, darin Zeilen (`set_row`)
pub fn section<R>(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, icon: &str, title: &str, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let out = egui::Frame::new()
        .fill(BG_INPUT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin { left: 16, right: 16, top: 12, bottom: 8 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
            let ib = Rect::from_min_size(pos2(r.min.x, r.center().y - 11.0), vec2(22.0, 22.0));
            ui.painter().rect_filled(ib, 6, ACCENT.gamma_multiply(0.2));
            icons.paint(ui.ctx(), ui.painter(), icon, ib.shrink(4.5), accent_text());
            ui.painter().text(pos2(ib.max.x + 9.0, r.center().y), egui::Align2::LEFT_CENTER, title, theme::font(12.5, W::Bold), TEXT);
            ui.add_space(6.0);
            body(ui)
        })
        .inner;
    ui.add_space(14.0);
    out
}

/// Zeile in einem Abschnitt: Name (und gedämpfte Erklärung darunter) links, das Feld rechts (`ctrl_w` breit, mittig).
/// Über jeder Zeile eine feine Linie
pub fn set_row<R>(ui: &mut egui::Ui, label: &str, hint: &str, ctrl_w: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let w = ui.available_width();
    let (line, _) = ui.allocate_exact_size(vec2(w, 9.0), Sense::hover());
    ui.painter().hline(line.x_range(), line.center().y, Stroke::new(1.0, theme::BORDER_SUBTLE));
    let tw = (w - ctrl_w - 20.0).max(120.0);
    let lg = emotext::layout(ui.painter(), label, &theme::font(11.5, W::Regular), TEXT, tw, None);
    let hg = (!hint.is_empty()).then(|| emotext::layout(ui.painter(), hint, &theme::font(10.2, W::Regular), MUTED, tw, None));
    let text_h = lg.size().y + hg.as_ref().map_or(0.0, |g| 3.0 + g.size().y);
    let (r, _) = ui.allocate_exact_size(vec2(w, text_h.max(28.0) + 6.0), Sense::hover());
    let mut y = r.center().y - text_h / 2.0;
    let lh = lg.size().y;
    lg.paint(ui.ctx(), ui.painter(), pos2(r.min.x, y), TEXT);
    y += lh + 3.0;
    if let Some(g) = hg {
        g.paint(ui.ctx(), ui.painter(), pos2(r.min.x, y), MUTED);
    }
    let cr = Rect::from_min_max(pos2(r.max.x - ctrl_w, r.min.y), r.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(cr).layout(egui::Layout::right_to_left(egui::Align::Center)), add).inner
}

/// Schalter an/aus (statt Häkchen): Akzent mit Knopf rechts = an
pub fn toggle(ui: &mut egui::Ui, on: &mut bool) -> Response {
    crate::controls::check(ui, on, "")
}

/// Inhalt an eine Stelle setzen, die von seiner eigenen Größe abhängt (rechtsbündig, senkrecht mittig …): die Größe wird
/// vom letzten Bild gemerkt; ändert sie sich, kommt gleich noch ein Bild. `place` bekommt die Größe, gibt die Ecke oben links
pub fn placed<R>(ui: &mut egui::Ui, id: egui::Id, guess: egui::Vec2, max_w: f32, place: impl FnOnce(egui::Vec2) -> egui::Pos2, body: impl FnOnce(&mut egui::Ui) -> R) -> (R, Rect) {
    let old: egui::Vec2 = ui.data(|d| d.get_temp(id)).unwrap_or(guess);
    let at = place(old);
    let max = Rect::from_min_size(at, vec2(max_w, old.y));
    let out = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(max).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let mut child = out;
    let r = body(&mut child);
    let size = child.min_rect().size();
    if (size - old).abs().max_elem() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, size));
        ui.ctx().request_repaint();
    }
    (r, child.min_rect())
}

/// Felder „Name klein gedämpft, Wert fett darunter“ in Spalten ab 190 Breite (.fl-info); `wide` = über alle Spalten
pub fn info_grid(ui: &mut egui::Ui, items: &[(String, String, bool)]) {
    let (w, gap) = (ui.available_width(), vec2(14.0, 6.0));
    let cols = columns(w, 190.0, gap.x);
    let cw = (w - gap.x * (cols as f32 - 1.0)) / cols as f32;
    let at = ui.cursor().min;
    let (mut x, mut y, mut h) = (0usize, at.y, 0.0f32);
    for (l, v, wide) in items {
        if x > 0 && (*wide || x >= cols) {
            (x, y, h) = (0, y + h + gap.y, 0.0);
        }
        let iw = if *wide { w } else { cw };
        let max = Rect::from_min_size(pos2(at.x + x as f32 * (cw + gap.x), y), vec2(iw, f32::INFINITY));
        let r = ui.scope_builder(egui::UiBuilder::new().max_rect(max).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
            ui.set_max_width(iw);
            ui.spacing_mut().item_spacing.y = 2.0;
            emotext::label(ui, l, theme::font(9.1, W::Regular), MUTED);
            emotext::label(ui, v, theme::font(10.14, W::Bold), TEXT);
        });
        h = h.max(r.response.rect.height());
        x = if *wide { cols } else { x + 1 };
    }
    ui.allocate_rect(Rect::from_min_max(at, pos2(at.x + w, (y + h).max(at.y))), Sense::hover());
}

/// Spalten eines Rasters `repeat(auto-fill, minmax(min, 1fr))`
pub fn columns(w: f32, min: f32, gap: f32) -> usize {
    ((w + gap) / (min + gap)).floor().max(1.0) as usize
}

/// Wahl als Kasten mit Rand (.sp-rst-opt): Knopf oder Haken links, Name fett, Code, Erklärung klein darunter
pub fn option_box(ui: &mut egui::Ui, on: bool, enabled: bool, round: bool, text: &str, code: &str, small: &str) -> bool {
    let w = ui.available_width();
    let resp = egui::Frame::new()
        .fill(if on { Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 26) } else { Color32::TRANSPARENT })
        .stroke(Stroke::new(1.0, if on { ACCENT } else { BORDER }))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(w - 22.0);
            ui.horizontal_top(|ui| {
                // nur gemalt: der Klick gilt für den ganzen Kasten
                ui.add_enabled_ui(enabled, |ui| {
                    let mut v = on;
                    if round {
                        let _ = crate::controls::radio(ui, v, "");
                    } else {
                        let _ = crate::controls::check(ui, &mut v, "");
                    }
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal_wrapped(|ui| {
                        if code.is_empty() {
                            emotext::label(ui, text, theme::font(10.9, W::Regular), if enabled { TEXT } else { MUTED });
                        } else {
                            emotext::line(ui, text, theme::font(10.9, W::Bold), TEXT);
                            ui.label(egui::RichText::new(code).font(theme::mono(10.4)).color(MUTED));
                        }
                    });
                    if !small.is_empty() {
                        emotext::label(ui, small, theme::font(9.6, W::Regular), MUTED);
                    }
                });
            });
        })
        .response;
    let hit = ui.interact(resp.rect, ui.scope_id().with(("opt", text, code)), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && hit.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    hit.clicked()
}

/// Leerer Kasten mit gestricheltem Rand (.sp-empty / .dummy-placeholder): Text mittig, gedämpft
pub fn empty_box(ui: &mut egui::Ui, text: &str) {
    let w = ui.available_width();
    let g = emotext::layout(ui.painter(), text, &theme::font(11.4, W::Regular), MUTED, w - 20.0, None);
    let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y + 60.0), Sense::hover());
    let p = ui.painter();
    for (a, b) in [(r.left_top(), r.right_top()), (r.right_top(), r.right_bottom()), (r.right_bottom(), r.left_bottom()), (r.left_bottom(), r.left_top())] {
        p.extend(egui::Shape::dashed_line(&[a, b], Stroke::new(1.0, BORDER), 4.0, 3.0));
    }
    g.paint_center(ui.ctx(), p, r, MUTED);
}

/// Texte dieses Bildes, in denen ein Zeichen in keiner Schrift vorkommt (im Fenster ein Ersatz-Kästchen)
fn missing_glyphs(ctx: &egui::Context) -> std::collections::BTreeSet<String> {
    fn walk(s: &egui::Shape, f: &mut impl FnMut(&egui::Galley)) {
        match s {
            egui::Shape::Text(t) => f(&t.galley),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, f)),
            _ => {}
        }
    }
    let mut texts: Vec<(egui::FontId, String)> = vec![];
    let layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
    ctx.graphics(|g| {
        for c in layers.iter().filter_map(|l| g.get(*l)).flat_map(|l| l.all_entries()) {
            walk(&c.shape, &mut |g| {
                for sec in &g.job.sections {
                    texts.push((sec.format.font_id.clone(), g.job.text[sec.byte_range.start.0..sec.byte_range.end.0].to_string()));
                }
            });
        }
    });
    let mut out = std::collections::BTreeSet::new();
    for (f, t) in texts {
        for c in t.chars().filter(|c| !c.is_ascii() && !c.is_whitespace() && !matches!(*c as u32, 0xFE0F | 0x200B..=0x200D)) {
            if !ctx.fonts_mut(|x| x.has_glyph(&f, c)) {
                out.insert(format!("U+{:04X} {t}", c as u32));
            }
        }
    }
    out
}

impl App {
    /// `CNC_NATIVE_SHOW`: beim Start eine Seite öffnen (nur zum Vergleichen mit Bildern der App)
    pub fn look_show(&mut self) {
        let Ok(v) = std::env::var("CNC_NATIVE_SHOW") else { return };
        let (a, b) = v.split_once('.').unwrap_or((v.as_str(), ""));
        let n: usize = b.parse().unwrap_or(0);
        match a {
            // „lib.alu“: dazu das Fenster „Gängige Fräser“ für dieses Material
            "lib" => {
                self.st.page = crate::shell::Page::Library;
                // Werkzeugliste einlesen: Pfad in CNC_NATIVE_FILE
                if b == "import" {
                    return self.lib_import_file(vec![crate::libdata::Kind::Tools], &std::path::PathBuf::from(std::env::var_os("CNC_NATIVE_FILE").unwrap_or_default()));
                }
                self.lib.look_catalog(b);
            }
            "setup" => {
                self.st.page = crate::shell::Page::Setup;
                self.setup.sub = match b {
                    "cal" => crate::setuptab::Sub::Calibrate,
                    // Karte config.yaml mit der Datei aus CNC_NATIVE_YAML (ohne Board)
                    "fnc" => {
                        self.fc_look();
                        crate::setuptab::Sub::Calibrate
                    }
                    "flash" => crate::setuptab::Sub::Flash,
                    // die Seite nach dem Flashen, mit dem Hinweis zum Startbereich (nur zum Ansehen)
                    "flashed" | "flashunsure" => {
                        self.fl_look(b == "flashunsure");
                        crate::setuptab::Sub::Flash
                    }
                    // „mcp“: die Karte KI-Zugriff unten auf der Seite (mcp.rs rollt hin)
                    "prog" | "mcp" => crate::setuptab::Sub::Program,
                    _ => crate::setuptab::Sub::Wiring,
                };
            }
            "job" => {
                self.st.rp_tab = 1;
                self.st.rp_sub[1] = n.min(2);
            }
            // alles ausgewählt, Reiter „Objekt“ (Zahl = Unterreiter)
            "obj" => {
                self.ed.sel = (0..self.project.shapes().len()).collect();
                self.st.rp_tab = 0;
                self.st.rp_sub[0] = n.min(3);
            }
            "mach" => {
                self.st.rp_tab = 2;
                self.st.rp_sub[2] = n.min(3);
            }
            // Entwurf in 3D (Knopf „3D“)
            "d3" => self.d3_toggle(),
            "about" => self.a2.about = true,
            // Fenster „3D-Fräsen“ mit dem STL aus CNC_NATIVE_MODEL; „cut“: gleich mit Ausschneiden rechnen,
            // „form“: unterste Felder zeigen, „outline“: Umriss in die Zeichnung und Fenster zu
            "cam3d" => self.look_cam3d(b),
            // Fenster „3D-Modell in Schichten“ mit dem STL aus CNC_NATIVE_MODEL (Bauart wie zuletzt gemerkt)
            "layers3d" => self.look_layers(),
            // gedrehter Stab; „mill“ = im 3D-Fräsen gerechnet
            "twist" => self.look_twist(b),
            // Kantholz rund fräsen; Zahl = nach so vielen Durchgängen, „along“, „sim“
            "round" => self.look_round(b),
            // rechten Winkel prüfen: „back“, „front“, „ok“ = Beispiel-Messungen
            "square" => self.look_square(b),
            // Teil liegt schief: Zahl = Hundertstel Grad, „tab150“ = nur der Hinweis im Reiter Maschine
            "turn" => self.look_turn(b),
            // Schablone abfahren: „part“ oder „circle“
            "trace" => self.look_trace(b),
            // Fenster „Job fortsetzen“ für den Entwurf, ab Zeile „resume.120“ (lädt nur, schickt nichts)
            "resume" => {
                self.to_machine();
                self.resume_click();
                if let Some(d) = self.runner.resume.as_mut().filter(|_| n > 0) {
                    (d.line, d.buf) = (n - 1, n.to_string());
                }
            }
            // Spindel warmlaufen lassen; Zahl = läuft seit so vielen Sekunden
            "warm" => self.look_warm(b),
            // Wartung und Laufzeiten mit Beispielwerten: „0“–„2“ = Reiter
            "upkeep" => self.look_upkeep(b),
            // Ansicht für Touch-Bildschirme (touchwin.rs)
            "touch" => self.look_touch(),
            // Fenster eines Befehls (nur Öffnen; verbunden ist beim Start nichts)
            "cmd" if !b.is_empty() => self.command(b),
            // „sim.iso“/„sim.top“: Blickrichtung; CNC_NATIVE_MACHINE=0: ohne Maschine; CNC_NATIVE_MATERIAL=0: nur Bahnen; CNC_NATIVE_TIME=Sekunden: Stelle des Ablaufs
            "sim" => {
                if !self.project.shapes().is_empty() {
                    for (_, l) in self.simulate_gcode().lines {
                        eprintln!("{l}");
                    }
                }
                self.st.page = crate::shell::Page::Sim;
                self.sim.look_start(b);
            }
            // Fenster „Teil vom Foto“ mit dem Bild aus CNC_NATIVE_PHOTO
            "scan" => {
                self.scan_open();
                if let Some(b) = std::env::var("CNC_NATIVE_PHOTO").ok().and_then(|p| std::fs::read(p).ok()) {
                    self.scan_photo("teil.png".into(), &b);
                }
            }
            "machines" => self.mw_open(false),
            // Material-Datenbank und eigene Fräs-Profile
            "matdb" => crate::matdbwin::open(),
            // 3D-Modell bearbeiten mit dem STL aus CNC_NATIVE_MODEL
            "mesh" => {
                let tris = std::env::var("CNC_NATIVE_MODEL").ok().and_then(|p| std::fs::read(p).ok()).and_then(|b| crate::cam3d::parse_stl(&b).ok());
                let pos: Vec<f32> = tris.iter().flatten().flatten().flatten().map(|v| *v as f32).collect();
                self.mesh_edit_open("test.stl", &pos);
            }
            "img" => self.look_image(b),
            // Fenster, die nur über einen Knopf in einem Reiter aufgehen
            "win" => match b {
                "two" => self.two_open(),
                "mag" => self.mag_open(),
                "mat" => self.mat_open(),
                "sync" => self.sync_open(),
                "sheet" => self.sheet_open(),
                "wifi" => self.wifi_open(),
                "align" => self.cam_align_open(),
                "macros" => self.macro_edit(),
                "ok" | "okbad" | "okask" | "okasksim" => self.ok_look(b),
                _ => {}
            },
            // ein Beispielprojekt geöffnet, z. B. „ex.sign“; „ex.sign.top“: gleich in der Simulation
            "ex" => {
                let (id, sim) = b.split_once('.').unwrap_or((b, ""));
                if let Some(e) = crate::examples::get(id) {
                    self.open_example(e.id);
                    if !sim.is_empty() {
                        for (_, l) in self.simulate_gcode().lines {
                            eprintln!("{l}");
                        }
                        self.st.page = crate::shell::Page::Sim;
                        self.sim.look_start(sim);
                    }
                }
            }
            // eine Datei wie hineingezogen: Pfad in CNC_NATIVE_FILE
            "file" => {
                if let Some(p) = std::env::var_os("CNC_NATIVE_FILE") {
                    self.import_path(p.into());
                }
            }
            _ => {}
        }
    }

    /// `CNC_NATIVE_FRAMES=200`: so viele Bilder ohne Pause zeichnen, dann melden, wie lange sie gebraucht haben, und enden.
    /// Zusammen mit `CNC_NATIVE_SHOW` und einer Datei: wie schwer ist diese Seite mit diesem Projekt?
    pub fn look_frames(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        type Seen = (Vec<f32>, Option<f32>);
        static WANT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        static SEEN: std::sync::Mutex<Seen> = std::sync::Mutex::new((Vec::new(), None));
        let want = *WANT.get_or_init(|| std::env::var("CNC_NATIVE_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(0));
        if want == 0 {
            return;
        }
        ctx.request_repaint();
        let mut s = SEEN.lock().unwrap();
        let up = crate::START.get().map_or(0.0, |t| t.elapsed().as_secs_f32() * 1000.0);
        s.1.get_or_insert(up);
        if let Some(c) = frame.info().cpu_usage {
            s.0.push(c * 1000.0);
        }
        // die ersten Bilder (Schriften, Symbole) zählen einzeln
        const WARM: usize = 40;
        if s.0.len() >= want + WARM {
            let first = s.0[..WARM].iter().copied().fold(0.0, f32::max);
            let mut v = s.0.split_off(WARM);
            v.sort_by(f32::total_cmp);
            let at = |q: f32| v[((v.len() - 1) as f32 * q) as usize];
            println!("frames: first ui {:.0} ms after start, slowest at start {first:.1} ms, then median {:.2} ms, 95 % {:.2} ms, max {:.2} ms", s.1.unwrap_or(0.0), at(0.5), at(0.95), at(1.0));
            std::process::exit(0);
        }
    }

    /// `CNC_NATIVE_SHOT=bild.png`: nach einer Sekunde das eigene Fenster als Bild schreiben und enden (zum Ansehen ohne Maus)
    pub fn look_shot(&mut self, ctx: &egui::Context) {
        // `CNC_NATIVE_WHY`: jede Sekunde melden, wie oft gezeichnet wurde und wer es wollte (Leerlauf suchen)
        static WHY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *WHY.get_or_init(|| std::env::var_os("CNC_NATIVE_WHY").is_some()) {
            type Causes = std::collections::BTreeMap<String, u32>;
            static N: std::sync::Mutex<(f64, Causes)> = std::sync::Mutex::new((0.0, Causes::new()));
            let (t, mut n) = (ctx.input(|i| i.time), N.lock().unwrap());
            for c in ctx.repaint_causes() {
                *n.1.entry(c.to_string()).or_default() += 1;
            }
            if t - n.0 > 1.0 {
                eprintln!("{t:.1} s: {:?}", n.1);
                *n = (t, Causes::new());
            }
        }
        let Some(path) = shot_path() else { return };
        ctx.request_repaint();
        let wait = std::env::var("CNC_NATIVE_SHOT_AFTER").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
        static ONCE: std::sync::Once = std::sync::Once::new();
        if ctx.input(|i| i.time) > wait {
            ONCE.call_once(|| {
                let room = crate::theme::room(ctx).expand(1.0);
                for r in ctx.memory(|m| m.layer_ids().filter(|l| l.order == egui::Order::Middle && m.areas().is_visible(l)).filter_map(|l| m.area_rect(l.id)).collect::<Vec<_>>()) {
                    if !room.contains_rect(r) {
                        eprintln!("too big: {:.0} x {:.0} in {:.0} x {:.0}", r.width(), r.height(), room.width(), room.height());
                    }
                }
                for t in missing_glyphs(ctx) {
                    eprintln!("no glyph: {t}");
                }
                ctx.request_screenshot(move |im| {
                    let px: Vec<u8> = im.pixels().iter().flat_map(|c| c.to_array()).collect();
                    if let Err(e) = image::save_buffer(path, &px, im.resolution()[0] as u32, im.resolution()[1] as u32, image::ColorType::Rgba8) {
                        eprintln!("{e}");
                    }
                    std::process::exit(0);
                })
            });
        }
    }
}
