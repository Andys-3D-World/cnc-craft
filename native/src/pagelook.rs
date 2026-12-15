//! AUSSEHEN DER SEITEN „Bibliothek“ und „Einrichten“ wie in der App (src/styles.css): Karte `.workshop-panel`,
//! Überschrift `h2`, Beschreibung `.panel-desc`, Unterreiter `.setup-tab`, Knöpfe `.btn-primary`/`.btn-secondary`,
//! Kästen `.sp-card`, Hinweise `.wr-note`/`.wr-warn`/`.wr-test`, Plaketten `.wr-chip`, Umschalter `.wr-level`.
//! Maße in Punkten = CSS-Pixel der App. Nur für diese Seiten – das Thema für alles (theme.rs) bleibt unverändert.
//!
//! Zum Vergleichen mit Bildern der App: Umgebungsvariable `CNC_NATIVE_SHOW` öffnet beim Start eine Seite
//! (`lib`, `setup.cal`, `setup.flash`, `setup.wiring`, `setup.prog`, `job.0`…`job.2`, `mach.0`…`mach.3`).
use crate::theme::{self, W, ACCENT, ACCENT_HOVER, BG_APP, BG_INPUT, BG_PANEL, BG_PANEL2, BORDER, DANGER, MUTED, SUCCESS, TEXT};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Rect, Response, RichText, Sense, Stroke, StrokeKind};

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
    ui.add(egui::Label::new(RichText::new(crate::texts::plain(text)).font(theme::font(13.0, W::Regular)).color(MUTED)).wrap());
}

/// Zwischen-Überschrift in einem Kasten (.sp-card h3: 0,92 rem fett)
pub fn h3(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::font(12.0, W::Bold)).color(TEXT));
}

/// Knopf der App im Fluss: `primary` = .btn-primary (Akzent, weiß, halbfett), sonst .btn-secondary (Fläche, Rand).
/// `danger` färbt Text und Rand rot (.btn-danger-outline / .sp-factory)
pub fn button(ui: &mut egui::Ui, text: &str, primary: bool, danger: bool, enabled: bool) -> Response {
    let f = theme::font(if primary { 11.0 } else { 10.4 }, if primary { W::Semi } else { W::Regular });
    let g = ui.painter().layout_no_wrap(text.to_string(), f, TEXT);
    let (padx, h) = if primary { (12.0, 30.0) } else { (10.0, 27.0) };
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 2.0 * padx, h), if enabled { Sense::click() } else { Sense::hover() });
    let hover = enabled && resp.hovered();
    let r = if enabled && resp.is_pointer_button_down_on() { rect.shrink2(rect.size() * 0.015) } else { rect };
    let p = ui.painter();
    let a = if enabled { 1.0 } else { 0.4 };
    let fg = if primary {
        p.rect_filled(r, 8, if hover { ACCENT_HOVER } else { ACCENT }.gamma_multiply(a));
        Color32::WHITE
    } else {
        p.rect_filled(r, 8, if hover { BG_INPUT } else if enabled { BG_PANEL2 } else { BG_PANEL2.gamma_multiply(0.5) });
        let edge = if danger { DANGER } else if hover { ACCENT } else { BORDER };
        p.rect_stroke(r, 8, Stroke::new(1.0, edge.gamma_multiply(a)), StrokeKind::Inside);
        if danger { DANGER } else { TEXT }
    };
    p.galley(pos2(r.center().x - g.size().x / 2.0, r.center().y - g.size().y / 2.0), g, fg.gamma_multiply(a));
    resp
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
}

fn note_col(k: Note) -> Color32 {
    match k {
        Note::Warn => Color32::from_rgb(0xff, 0xb0, 0x20),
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
            ui.add(egui::Label::new(RichText::new(crate::texts::plain(text)).color(TEXT).font(theme::font(11.0, W::Regular))).wrap());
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
            ui.add(egui::Label::new(RichText::new(crate::texts::plain(text)).color(TEXT).font(theme::font(10.4, W::Regular))).wrap());
        });
}

/// Plakette wie .wr-chip: Rundung 16, Rand, beim Überfahren/gewählt in der Farbe `cc`, gewählt 15 % Fläche.
/// `dot` = farbiges Kästchen davor (Bauteil-Farbe der App)
pub fn chip(ui: &mut egui::Ui, text: &str, cc: Color32, dot: Option<Color32>, on: bool, dim: bool) -> Response {
    let f = theme::font(10.4, W::Regular);
    let g = ui.painter().layout_no_wrap(text.to_string(), f, TEXT);
    let dw = if dot.is_some() { 14.0 } else { 0.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 22.0 + dw, 26.0), Sense::click());
    let p = ui.painter();
    let a = if dim { 0.5 } else { 1.0 };
    let fill = if on { Color32::from_rgba_unmultiplied(cc.r(), cc.g(), cc.b(), 38) } else { BG_PANEL };
    p.rect_filled(r, 13, fill);
    let edge = if on || resp.hovered() { cc } else { BORDER };
    p.rect_stroke(r, 13, Stroke::new(if on { 2.0 } else { 1.0 }, edge.gamma_multiply(a)), StrokeKind::Inside);
    if let Some(d) = dot {
        let dr = Rect::from_center_size(pos2(r.min.x + 11.0 + 4.0, r.center().y), vec2(9.0, 9.0));
        p.rect_stroke(dr, 2, Stroke::new(1.5, d.gamma_multiply(a)), StrokeKind::Inside);
    }
    p.galley(pos2(r.min.x + 11.0 + dw, r.center().y - g.size().y / 2.0), g, TEXT.gamma_multiply(a));
    resp
}

/// Umschalter wie .wr-level: Rahmen Rundung 10, gewählter Teil Akzent mit weißer Schrift, sonst gedämpft.
/// Gibt den angeklickten Eintrag zurück
pub fn segmented(ui: &mut egui::Ui, items: &[(String, bool)]) -> Option<usize> {
    let f = theme::font(10.4, W::Semi);
    let ws: Vec<f32> = items.iter().map(|(t, _)| ui.painter().layout_no_wrap(t.clone(), f.clone(), TEXT).size().x + 28.0).collect();
    let (r, _) = ui.allocate_exact_size(vec2(ws.iter().sum(), 32.0), Sense::hover());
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
        ui.painter().text(br.center(), Align2::CENTER_CENTER, t, f.clone(), col);
        if resp.clicked() {
            hit = Some(i);
        }
        x += w;
    }
    ui.painter().rect_stroke(r, 10, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    hit
}

/// Unterreiter von „Einrichten“ wie .setup-tab: kleine Knöpfe, gewählt mit Fläche bg-panel-2 und Rand
pub fn setup_tab(ui: &egui::Ui, at: egui::Pos2, text: &str, on: bool) -> (Response, f32) {
    let f = theme::font(10.14, W::Semi);
    let g = ui.painter().layout_no_wrap(text.to_string(), f, TEXT);
    let r = Rect::from_min_size(at, vec2(g.size().x + 20.0, 24.0));
    let resp = ui.interact(r, ui.scope_id().with(("setup-tab", text)), Sense::click());
    let p = ui.painter();
    if on {
        p.rect_filled(r, 6, BG_PANEL2);
        p.rect_stroke(r, 6, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    }
    let col = if on || resp.hovered() { TEXT } else { MUTED };
    p.galley(pos2(r.center().x - g.size().x / 2.0, r.center().y - g.size().y / 2.0), g, col);
    (resp, r.width())
}

/// Leerer Kasten mit gestricheltem Rand (.sp-empty / .dummy-placeholder): Text mittig, gedämpft
pub fn empty_box(ui: &mut egui::Ui, text: &str) {
    let w = ui.available_width();
    let g = ui.painter().layout(crate::texts::plain(text), theme::font(11.4, W::Regular), MUTED, w - 20.0);
    let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y + 60.0), Sense::hover());
    let p = ui.painter();
    for (a, b) in [(r.left_top(), r.right_top()), (r.right_top(), r.right_bottom()), (r.right_bottom(), r.left_bottom()), (r.left_bottom(), r.left_top())] {
        p.extend(egui::Shape::dashed_line(&[a, b], Stroke::new(1.0, BORDER), 4.0, 3.0));
    }
    p.galley(pos2(r.center().x - g.size().x / 2.0, r.center().y - g.size().y / 2.0), g, MUTED);
}

impl App {
    /// `CNC_NATIVE_SHOW`: beim Start eine Seite öffnen (nur zum Vergleichen mit Bildern der App)
    pub fn look_show(&mut self) {
        let Ok(v) = std::env::var("CNC_NATIVE_SHOW") else { return };
        let (a, b) = v.split_once('.').unwrap_or((v.as_str(), ""));
        let n: usize = b.parse().unwrap_or(0);
        match a {
            "lib" => self.st.page = crate::shell::Page::Library,
            "setup" => {
                self.st.page = crate::shell::Page::Setup;
                self.setup.sub = match b {
                    "cal" => crate::setuptab::Sub::Calibrate,
                    "flash" => crate::setuptab::Sub::Flash,
                    "prog" => crate::setuptab::Sub::Program,
                    _ => crate::setuptab::Sub::Wiring,
                };
            }
            "job" => {
                self.st.rp_tab = 1;
                self.st.rp_sub[1] = n.min(2);
            }
            "mach" => {
                self.st.rp_tab = 2;
                self.st.rp_sub[2] = n.min(3);
            }
            _ => {}
        }
    }
}
