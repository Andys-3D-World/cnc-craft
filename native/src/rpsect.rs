//! BAUSTEINE DES RECHTEN FELDS WIE IN DER APP: auf- und zuklappbare Abschnitte (src-ui/sections.rs, .menu-trigger), der
//! dunkle Kasten darunter (.menu-body.rp-box) und die Zeilen darin (.prop-row, Haken rechts, .btn-step, Auswahllisten,
//! Regler). Maße aus src/styles.css (Grundschrift 13 px).
//!
//! Offen/zu wird je Abschnitt gemerkt (`cnc_craft_sections`, Schlüssel = erster Sprach-Schlüssel der Überschrift, wie in
//! der App) – nur in der Datei des Probestücks (natstore.rs). Selten gebrauchte Abschnitte starten zugeklappt.
//! Nur Anzeige: ein zugeklappter Abschnitt hält nichts an und startet nichts. Stopp steht nie in einem Abschnitt allein,
//! sondern immer in der Job-Leiste darüber.
use crate::icons::Icons;
use crate::theme::{self, W};
use crate::theme::{ACCENT, ACCENT_GLOW, BG_INPUT, BG_PANEL2, BORDER, BORDER_SUBTLE, DIM, MUTED, TEXT};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Layout, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Vec2};
use serde_json::{Map, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

pub const KEY: &str = "cnc_craft_sections";
/// zu Beginn zugeklappt, bis man sie einmal öffnet (START_CLOSED in sections.rs)
pub const START_CLOSED: [&str; 8] = ["rot.title", "stock.title", "pr.title", "ws.title", "gp.title", "vfd.title", "watch.title", "rem.title"];

/// Schrift .prop-row (0,78 rem) und Felder
pub const ROW: f32 = 10.14;
/// Höhe eines Felds
pub const FIELD_H: f32 = 24.0;

// ------------------------------------------------------------------ offen/zu

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Sections {
    saved: Map<String, Value>,
    /// nur für jetzt (per Programm geöffnet, nicht gemerkt); gilt bis zum nächsten Klick
    now: HashMap<String, bool>,
}

impl Sections {
    /// JSON.parse(… || "{}") || {} – etwas anderes als ein Objekt zählt als leer
    pub fn parse(raw: Option<&str>) -> Self {
        let saved = raw.filter(|t| !t.is_empty()).and_then(|t| serde_json::from_str::<Value>(t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        Sections { saved, now: HashMap::new() }
    }
    /// state[key] ?? !START_CLOSED.has(key)
    pub fn is_open(&self, key: &str) -> bool {
        if let Some(o) = self.now.get(key) {
            return *o;
        }
        match self.saved.get(key) {
            None | Some(Value::Null) => !START_CLOSED.contains(&key),
            Some(v) => crate::gcode::truthy(Some(v)),
        }
    }
    /// section_open(key, open, remember)
    pub fn set(&mut self, key: &str, open: bool, remember: bool) {
        if remember {
            self.now.remove(key);
            self.saved.insert(key.to_string(), Value::Bool(open));
        } else {
            self.now.insert(key.to_string(), open);
        }
    }
    pub fn text(&self) -> String {
        Value::Object(self.saved.clone()).to_string()
    }
}

thread_local! {
    static STATE: RefCell<Option<Sections>> = const { RefCell::new(None) };
    /// schon ein Abschnitt auf dieser Seite? (Linie nur zwischen Abschnitten)
    static SEEN: Cell<bool> = const { Cell::new(false) };
    static WAS_CONNECTED: Cell<bool> = const { Cell::new(false) };
}

fn with<R>(f: impl FnOnce(&mut Sections) -> R) -> R {
    STATE.with(|s| f(s.borrow_mut().get_or_insert_with(|| Sections::parse(crate::settings::Settings::load().get(KEY).as_deref()))))
}

/// Per Programm auf- oder zuklappen; remember = Zustand merken
pub fn set_open(key: &str, open: bool, remember: bool) {
    let text = with(|s| {
        s.set(key, open, remember);
        s.text()
    });
    if remember {
        let mut own = crate::natstore::Store::load();
        own.set(KEY, text);
        // nur Anzeige: geht das Schreiben nicht, gilt der Zustand bis zum Beenden (wie local_set der App)
        let _ = own.save();
    }
}

/// Anfang einer Seite des rechten Felds
pub fn begin_page() {
    SEEN.with(|s| s.set(false));
}

/// „Verbindung“ auf der Simulations-Seite (simmach.rs): eigener Zustand, dort ist weniger Platz
pub const SIM_CONN: &str = "sim.sec.conn";

/// Nach dem Trennen „Verbindung“ aufklappen, nicht gemerkt (rpwire.rs); jedes Bild gefragt. In der Simulation klappt sie
/// nach dem Verbinden zu: dann braucht man die Pfeile
pub fn conn_seen(connected: bool) {
    let was = WAS_CONNECTED.with(|w| w.replace(connected));
    if was && !connected {
        set_open("rp.connection", true, false);
    }
    if was != connected {
        set_open(SIM_CONN, !connected, false);
    }
}

/// Ist dieser Abschnitt offen?
pub fn is_open(key: &str) -> bool {
    with(|s| s.is_open(key))
}

// ------------------------------------------------------------------ Abschnitt

/// Kleines Dreieck „▾“ vor der Überschrift, zu = nach rechts
pub(crate) fn arrow(p: &egui::Painter, c: Pos2, k: f32, open: bool, col: Color32) {
    let pts = if open { [vec2(-3.4, -2.0), vec2(3.4, -2.0), vec2(0.0, 2.2)] } else { [vec2(-2.0, -3.4), vec2(2.2, 0.0), vec2(-2.0, 3.4)] };
    p.add(egui::Shape::convex_polygon(pts.iter().map(|v| c + *v * k).collect(), col, Stroke::NONE));
}

/// Überschrift; gibt zurück, ob der Abschnitt offen ist
fn head(ui: &mut egui::Ui, key: &str, title: &str) -> bool {
    let w = ui.available_width();
    let first = !SEEN.with(|s| s.replace(true));
    let open = with(|s| s.is_open(key));
    let (r, _) = ui.allocate_exact_size(vec2(w, 43.0), Sense::hover());
    // klickbar ist die Überschrift selbst (Polster 8/6/6/6), nicht ihr Außenabstand
    let hit = Rect::from_min_max(pos2(r.min.x, r.min.y + 9.0), pos2(r.max.x, r.max.y - 8.0));
    let resp = ui.interact(hit, ui.scope_id().with(("rp-section", key)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let text = title.to_uppercase();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, title));
    let col = if resp.hovered() || resp.has_focus() { MUTED } else { DIM };
    let p = ui.painter();
    if !first {
        p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, BORDER_SUBTLE));
    }
    let y = r.min.y + 23.0;
    arrow(p, pos2(r.min.x + 10.0, y), 1.0, open, col);
    let mut job = egui::text::LayoutJob::single_section(text, egui::TextFormat { font_id: theme::font(9.36, W::Bold), color: col, extra_letter_spacing: 0.6, ..Default::default() });
    job.wrap = egui::text::TextWrapping::truncate_at_width(w - 40.0);
    let g = p.layout_job(job);
    let gx = r.min.x + 20.0;
    p.galley(pos2(gx, y - g.size().y / 2.0), g, col);
    if resp.clicked() {
        set_open(key, !open, true);
        return !open;
    }
    open
}

/// Abschnitt mit Überschrift; `boxed` = Felder im dunklen Kasten (.rp-box), sonst frei untereinander (.menu-body).
/// `key` = erster Sprach-Schlüssel der Überschrift (so heißt der gemerkte Zustand auch in der App)
pub fn show<R>(ui: &mut egui::Ui, key: &str, title: &str, boxed: bool, body: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    ui.spacing_mut().item_spacing.y = 0.0;
    if !head(ui, key, title) {
        return None;
    }
    let out = if boxed {
        card(ui, body)
    } else {
        ui.scope(|ui| {
            look(ui);
            body(ui)
        })
        .inner
    };
    // Polster unter .menu-body und Abstand der Seite
    ui.add_space(8.0);
    Some(out)
}

/// Kasten .rp-box: bg-input, Rand 8, Polster 8, Abstand 6
pub fn card<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(BG_INPUT)
        .corner_radius(8)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            look(ui);
            body(ui)
        })
        .inner
}

/// Abstände und Schrift der Felder in einem Abschnitt
pub(crate) fn look(ui: &mut egui::Ui) {
    let s = ui.style_mut();
    s.spacing.item_spacing = vec2(6.0, 6.0);
    s.text_styles.insert(egui::TextStyle::Body, theme::font(ROW, W::Regular));
    s.text_styles.insert(egui::TextStyle::Button, theme::font(9.75, W::Regular));
}

/// Zwischen-Überschrift .pr-sub
pub fn sub(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    let job = egui::text::LayoutJob::single_section(text.to_uppercase(), egui::TextFormat { font_id: theme::font(9.62, W::Bold), color: MUTED, extra_letter_spacing: 0.4, ..Default::default() });
    ui.add(egui::Label::new(job).wrap());
}

/// Aufklapper in einem Kasten (<details>): „▸ Mehr …“, zu Beginn zu, nicht gemerkt
pub fn more<R>(ui: &mut egui::Ui, name: &str, text: &str, body: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let id = egui::Id::unique(("rp-more", name));
    // „Erweitert“ (Fräse) wird wie in der App gemerkt (ADV_KEY in rpwire.rs)
    let keep = name == "rp-adv-mill";
    let open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_else(|| {
        let open = keep && crate::settings::Settings::load().get(crate::remember::KEY_ADV).as_deref() == Some("1");
        ui.data_mut(|d| d.insert_temp(id, open));
        open
    });
    let g = ui.painter().layout(text.to_string(), theme::font(9.75, W::Semi), Color32::PLACEHOLDER, (ui.available_width() - 14.0).max(40.0));
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y.max(18.0)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, text));
    let col = if resp.hovered() { TEXT } else { MUTED };
    arrow(ui.painter(), pos2(r.min.x + 5.0, r.center().y), 0.9, open, col);
    ui.painter().galley(pos2(r.min.x + 13.0, r.center().y - g.size().y / 2.0), g, col);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        ui.data_mut(|d| d.insert_temp(id, !open));
        if keep {
            let mut own = crate::natstore::Store::load();
            own.set(crate::remember::KEY_ADV, if open { "0" } else { "1" }.into());
            let _ = own.save();
        }
    }
    open.then(|| body(ui))
}

/// Überschrift „Overrides (live)“ im Kasten (.sp-ov-title)
pub fn ov_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(theme::font(9.36, W::Bold)).extra_letter_spacing(0.4).color(MUTED));
}

/// Linie unter einem Block (.sp-block)
pub fn rule(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, BORDER_SUBTLE));
}

/// Hinweiszeile .tool-scope
pub fn hint(ui: &mut egui::Ui, text: &str, col: Color32) {
    let (t, f) = (crate::texts::plain(text), theme::font(9.1, W::Regular));
    // Emojis hat die Schrift nicht (📡 im Hinweis zum Netzwerk): als Symbol malen
    if t.chars().any(|c| c >= '\u{1f000}') {
        crate::emotext::label(ui, &t, f, col);
        return;
    }
    ui.add(egui::Label::new(RichText::new(t).font(f).color(col)).wrap());
}

// ------------------------------------------------------------------ Zeilen

/// Zeile .prop-row: Beschriftung links (bricht um), Feld rechts. Steht eine Einheit in der Beschriftung, gilt sie für das
/// Feld (unitfld.rs)
pub fn row<R>(ui: &mut egui::Ui, text: &str, tip: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let shown = crate::unitfld::row_begin(text);
    let out = plain_row(ui, &shown, tip, add);
    crate::unitfld::row_end();
    out
}

/// wie `row`, ohne Zoll-Umstellung (data-unit-scope="none")
pub fn plain_row<R>(ui: &mut egui::Ui, text: &str, tip: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let w = ui.available_width();
    // Breite des Felds vom letzten Bild: daraus der Platz für die Beschriftung und die Höhe der Zeile
    let id = ui.auto_id_with("rp-row");
    let field = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(72.0);
    let lw = (w - field - 6.0).max(30.0);
    let g = ui.painter().layout(text.to_string(), theme::font(ROW, W::Regular), TEXT, lw);
    let h = FIELD_H.max(g.size().y);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::right_to_left(Align::Center)));
    child.spacing_mut().item_spacing.x = 4.0;
    let out = add(&mut child);
    let used = rect.max.x - child.min_rect().min.x.max(rect.min.x);
    let used = if child.min_rect().width() <= 0.0 { 0.0 } else { used };
    if (used - field).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, used));
        ui.ctx().request_repaint();
    }
    let lr = Rect::from_min_size(pos2(rect.min.x, rect.center().y - g.size().y / 2.0), g.size());
    let l = ui.interact(lr, id.with("label"), Sense::hover());
    l.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    ui.painter().galley(lr.min, g, TEXT);
    if !tip.is_empty() {
        l.on_hover_text(crate::texts::plain(tip));
    }
    out
}

/// Haken-Zeile der App: Text links, Kästchen rechts, die ganze Zeile ist klickbar
pub fn check(ui: &mut egui::Ui, text: &str, on: &mut bool, enabled: bool) -> Response {
    check_in(ui, None, text, on, enabled)
}

/// dasselbe mit einem Symbol davor (die App stellt ein Emoji davor, hier ihr Linien-Symbol)
pub fn check_icon(ui: &mut egui::Ui, icons: &mut Icons, icon: &str, text: &str, on: &mut bool, enabled: bool) -> Response {
    check_in(ui, Some((icons, icon)), text, on, enabled)
}

fn check_in(ui: &mut egui::Ui, icon: Option<(&mut Icons, &str)>, text: &str, on: &mut bool, enabled: bool) -> Response {
    let enabled = enabled && ui.is_enabled();
    let w = ui.available_width();
    let a = if enabled { 1.0 } else { 0.45 };
    let x = if icon.is_some() { 17.0 } else { 0.0 };
    let g = ui.painter().layout(text.to_string(), theme::font(ROW, W::Regular), TEXT.gamma_multiply(a), (w - x - 21.0).max(30.0));
    let (r, mut resp) = ui.allocate_exact_size(vec2(w, g.size().y.max(17.0)), if enabled { Sense::click() } else { Sense::hover() });
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let v = *on;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, v, text));
    let p = ui.painter();
    if let Some((icons, name)) = icon {
        icons.paint(ui.ctx(), p, name, Rect::from_center_size(pos2(r.min.x + 6.0, r.center().y), Vec2::splat(12.0)), TEXT.gamma_multiply(a));
    }
    p.galley(pos2(r.min.x + x, r.center().y - g.size().y / 2.0), g, TEXT);
    let b = Rect::from_center_size(pos2(r.max.x - 8.5, r.center().y), Vec2::splat(13.0));
    crate::chrome::checkbox(p, b, *on, enabled && resp.hovered(), a);
    if resp.has_focus() {
        p.rect_stroke(b.expand(2.0), 5, Stroke::new(1.0, ACCENT), StrokeKind::Outside);
    }
    resp
}

/// Rundes Auswahlfeld mit Text dahinter, so breit wie `width`
pub fn radio(ui: &mut egui::Ui, width: f32, text: &str, on: bool) -> Response {
    let enabled = ui.is_enabled();
    let a = if enabled { 1.0 } else { 0.45 };
    let g = ui.painter().layout(text.to_string(), theme::font(ROW, W::Regular), TEXT.gamma_multiply(a), (width - 21.0).max(20.0));
    let (r, resp) = ui.allocate_exact_size(vec2(width, g.size().y.max(17.0)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, on, text));
    let p = ui.painter();
    let c = pos2(r.min.x + 9.0, r.center().y);
    if on {
        p.circle_filled(c, 6.5, ACCENT.gamma_multiply(a));
        p.circle_filled(c, 2.4, Color32::WHITE.gamma_multiply(a));
    } else {
        p.circle_filled(c, 6.5, Color32::from_rgb(0x26, 0x26, 0x2c));
        p.circle_stroke(c, 5.9, Stroke::new(1.3, if resp.hovered() { TEXT } else { Color32::from_rgb(0x80, 0x80, 0x8a) }.gamma_multiply(a)));
    }
    p.galley(pos2(r.min.x + 21.0, r.center().y - g.size().y / 2.0), g, TEXT);
    resp
}

/// Zahlen-/Textfeld .prop-input: 24 hoch, Schrift mono, mittig (Breite 72, wenn nichts anderes dasteht)
pub fn field(buf: &mut String) -> egui::TextEdit<'_> {
    field_w(buf, 72.0)
}
pub fn field_w(buf: &mut String, width: f32) -> egui::TextEdit<'_> {
    crate::theme::line(buf).desired_width(width).min_size(vec2(0.0, FIELD_H)).font(theme::mono(ROW)).align(Align2::CENTER_CENTER).margin(vec2(6.0, 4.0))
}
/// Textfeld links ausgerichtet (Adresse, Name)
pub fn text_w(buf: &mut String, width: f32) -> egui::TextEdit<'_> {
    crate::theme::line(buf).desired_width(width).min_size(vec2(0.0, FIELD_H)).font(theme::mono(ROW)).align(Align2::LEFT_CENTER).margin(vec2(6.0, 4.0))
}

/// Auswahlliste mit dem Doppelpfeil der App statt des egui-Dreiecks; zu langer Text wird abgeschnitten
pub fn combo(id: impl egui::AsIdSalt) -> Combo {
    let inner = egui::ComboBox::from_id_salt(id).truncate().icon(|ui, r, v, _| crate::chrome::select_arrows(ui.painter(), r.center(), v.fg_stroke.color));
    Combo { inner, width: None }
}

/// Wie `egui::ComboBox`, bleibt aber bei langem Text in der angegebenen Breite (egui nähme sonst die ganze Zeile,
/// und die Knöpfe daneben rutschten aus dem Kasten)
pub struct Combo {
    inner: egui::ComboBox<'static>,
    width: Option<f32>,
}

impl Combo {
    pub fn width(self, w: f32) -> Combo {
        Combo { inner: self.inner.width(w), width: Some(w) }
    }
    pub fn selected_text(self, t: impl Into<egui::WidgetText>) -> Combo {
        Combo { inner: self.inner.selected_text(t), ..self }
    }
    pub fn show_ui<R>(self, ui: &mut egui::Ui, menu: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<Option<R>> {
        let Combo { inner, width } = self;
        ui.scope(|ui| {
            if let Some(w) = width {
                ui.set_max_width(w.min(ui.available_width()));
            }
            inner.show_ui(ui, menu)
        })
        .inner
    }
}
/// Text der gewählten Zeile
pub fn combo_text(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).font(theme::mono(9.75))
}

/// Kompakter Knopf .btn-step (Schritte, Tempo-Stufen): so breit wie sein Text
pub fn chip(ui: &mut egui::Ui, text: &str, on: bool, alpha: f32) -> Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), theme::mono(9.36), if on { TEXT } else { MUTED }.gamma_multiply(alpha));
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 18.0, 22.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, text));
    let p = ui.painter();
    p.rect_filled(r, 5, BG_PANEL2.gamma_multiply(alpha));
    if on {
        p.rect_filled(r, 5, ACCENT_GLOW.gamma_multiply(alpha));
    }
    let edge = if on { ACCENT } else if resp.hovered() { MUTED } else { BORDER };
    p.rect_stroke(r, 5, Stroke::new(1.0, edge.gamma_multiply(alpha)), StrokeKind::Inside);
    p.galley(r.center() - g.size() / 2.0, g, TEXT);
    resp
}

/// Knopf über die ganze Breite (im Kasten der App werden alle Knöpfe so breit)
pub fn wide(ui: &mut egui::Ui, icons: &mut Icons, icon: Option<&str>, text: &str, enabled: bool) -> Response {
    let w = ui.available_width();
    theme::text_button(ui, icons, theme::Btn::Secondary, theme::Slot::Flow(vec2(w, FIELD_H)), icon, text, enabled)
}

/// dasselbe in der Akzentfarbe (.btn-primary)
pub fn wide_primary(ui: &mut egui::Ui, icons: &mut Icons, icon: Option<&str>, text: &str, enabled: bool) -> Response {
    let w = ui.available_width();
    theme::text_button(ui, icons, theme::Btn::Primary, theme::Slot::Flow(vec2(w, 26.0)), icon, text, enabled)
}

/// Knopf mit rotem Rand und roter Schrift (.sp-stop, 5 px Eckrundung wie die anderen Knöpfe im Kasten)
pub fn stop_button(ui: &mut egui::Ui, icons: &mut Icons, size: Vec2, text: &str, enabled: bool) -> Response {
    theme::text_button(ui, icons, theme::Btn::Danger, theme::Slot::Flow(size), Some("stop"), text, enabled)
}

/// Schild .sp-state („Spindel aus“): runder Rand, gedämpft; läuft etwas = grün
pub fn badge(ui: &mut egui::Ui, text: &str, on: bool) {
    let col = if on { theme::SUCCESS } else { MUTED };
    let g = ui.painter().layout(text.to_string(), theme::font(9.36, W::Bold), col, (ui.available_width() - 18.0).max(40.0));
    let (r, resp) = ui.allocate_exact_size(g.size() + vec2(18.0, 6.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    let p = ui.painter();
    if on {
        p.rect_filled(r, 10, col.gamma_multiply(0.1));
    }
    p.rect_stroke(r, 10, Stroke::new(1.0, if on { col } else { BORDER }), StrokeKind::Inside);
    p.galley(r.center() - g.size() / 2.0, g, col);
}

/// Aussehen der Schieberegler (accent-color): Spur bis zum Griff in der Akzentfarbe. Danach `.trailing_fill(true)`
pub fn slider_look(ui: &mut egui::Ui, width: f32) {
    let s = ui.style_mut();
    s.spacing.slider_width = width.max(40.0);
    s.spacing.slider_rail_height = 4.0;
    s.spacing.interact_size.y = 16.0;
    s.visuals.selection.bg_fill = ACCENT;
    for v in [&mut s.visuals.widgets.inactive, &mut s.visuals.widgets.hovered, &mut s.visuals.widgets.active] {
        v.bg_fill = Color32::from_rgb(0x3a, 0x3a, 0x44);
        // ohne Rand am Griff; die Farbe ist die der Zahl daneben (muss im hellen Thema mit umgefärbt werden)
        v.fg_stroke = Stroke::new(0.0, theme::TEXT);
    }
    s.visuals.widgets.inactive.bg_fill = Color32::from_rgb(0x9a, 0x9a, 0xa6);
    s.visuals.widgets.hovered.bg_fill = Color32::from_rgb(0xc4, 0xc4, 0xce);
    s.visuals.widgets.active.bg_fill = Color32::WHITE;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eine lange Werkzeug-Bezeichnung schiebt die Knöpfe daneben nicht aus dem Kasten
    #[test]
    fn a_long_choice_keeps_its_width() {
        let ctx = egui::Context::default();
        let mut got = vec![];
        for text in ["kurz", "T64 · Ø4 · VHM Einschneider für Aluminium, sehr lange Bezeichnung, noch länger"] {
            let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 200.0))), ..Default::default() }, |ui| {
                ui.horizontal(|ui| got.push(combo(("test", text)).width(150.0).selected_text(text).show_ui(ui, |_| ()).response.rect.width()));
            });
        }
        assert!(got.iter().all(|w| (w - 150.0).abs() < 1.0), "{got:?}");
    }

    #[test]
    fn sections_like_the_app() {
        let mut s = Sections::parse(None);
        assert!(s.is_open("rp.connection") && s.is_open("tool.section"));
        for k in START_CLOSED {
            assert!(!s.is_open(k), "{k}");
        }
        // kaputt, kein Objekt: leer
        assert_eq!(Sections::parse(Some("{")), Sections::default());
        assert_eq!(Sections::parse(Some("[1]")), Sections::default());
        // gemerkt, auch die Werte der App; null zählt wie nicht gemerkt, 0 wie zu
        let a = Sections::parse(Some(r#"{"stock.title":true,"rp.jog":false,"rot.title":null,"rp.gcode":0}"#));
        assert!(a.is_open("stock.title") && !a.is_open("rp.jog") && !a.is_open("rot.title") && !a.is_open("rp.gcode"));
        // nur für jetzt: steht nicht in der Datei, der nächste Klick gilt wieder
        s.set("rp.connection", false, true);
        s.set("rp.connection", true, false);
        assert!(s.is_open("rp.connection"));
        assert_eq!(s.text(), r#"{"rp.connection":false}"#);
        s.set("rp.connection", false, true);
        assert!(!s.is_open("rp.connection"));
        assert_eq!(Sections::parse(Some(&s.text())), s);
    }

    /// Überschriften: jeder Schlüssel ist ein Text in allen Sprachen
    #[test]
    fn section_titles_exist() {
        for (lang, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(lang);
            for k in START_CLOSED {
                assert!(tx.has(k), "{lang}: {k}");
            }
        }
    }

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, f: &mut dyn FnMut(&mut egui::Ui)) {
        let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 400.0))), ..Default::default() };
        let _ = ctx.run_ui(input, |ui| f(ui));
    }
    fn click(at: Pos2) -> [Vec<egui::Event>; 3] {
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        [vec![egui::Event::PointerMoved(at)], vec![press(true)], vec![press(false)]]
    }

    /// Haken-Zeile: ein Klick auf den Text links schaltet genau einmal um, gesperrt gar nicht
    #[test]
    fn the_whole_check_row_is_clickable() {
        let ctx = egui::Context::default();
        let (mut on, mut n, mut locked) = (false, 0, false);
        for ev in click(egui::pos2(30.0, 9.0)).into_iter().chain(click(egui::pos2(30.0, 30.0))).chain([vec![]]) {
            frame(&ctx, ev, &mut |ui| {
                ui.put(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 18.0)), |ui: &mut egui::Ui| {
                    let r = check(ui, "Text", &mut on, true);
                    n += usize::from(r.changed());
                    r
                });
                ui.put(Rect::from_min_size(pos2(0.0, 20.0), vec2(200.0, 18.0)), |ui: &mut egui::Ui| check(ui, "Aus", &mut locked, false));
            });
        }
        assert!(on && !locked);
        assert_eq!(n, 1);
    }
}
