//! BEDIENELEMENTE, ÜBERALL GLEICH: Schalter, Auswahlpunkt, Auswahlliste und Überschrift. Fenster, rechtes Feld, Seiten und
//! Generatoren malten sie früher jeder für sich (fast unsichtbare Haken, Dreieck oder Doppelpfeil, drei Arten Überschrift).
//! Neue Fenster nehmen `check`, `radio`, `combo` und `heading` von hier, nicht die von egui.
//! Nur Anzeige und Eingabe; was ein Schalter bewirkt, steht beim Aufrufer. Stopp-Knöpfe gehören nicht hierher (press.rs).
use crate::theme::{self, ACCENT, ACCENT_HOVER, BORDER, MUTED, TEXT, W};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Vec2};

/// Größe des Schalters
pub const SWITCH: Vec2 = vec2(28.0, 16.0);
/// ausgeschaltete Schalter und Auswahlpunkte: hell genug, dass man sie auf jedem Feld sieht
const OFF: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x58);

/// Schalter malen. An trägt er einen Haken: Hinweise und Handbuch sagen „Haken setzen“, und an/aus ist nicht nur an der
/// Farbe zu sehen. `t` = 0 aus … 1 an, `strong` = Maus darüber oder mit der Tastatur gewählt, `a` = Deckkraft (gesperrt blass)
pub fn switch(p: &egui::Painter, r: Rect, t: f32, strong: bool, a: f32) {
    let rad = r.height() / 2.0;
    let on = if strong { ACCENT_HOVER } else { ACCENT };
    let off = if strong { MUTED } else { OFF };
    let track = if t <= 0.0 { off } else if t >= 1.0 { on } else { off.lerp_to_gamma(on, t) };
    p.rect_filled(r, rad, track.gamma_multiply(a));
    let x = egui::lerp((r.left() + rad)..=(r.right() - rad), t);
    let c = pos2(x, r.center().y);
    p.circle_filled(c, rad - 2.0, theme::ON_ACCENT.gamma_multiply(a));
    if t > 0.5 {
        let k = (rad - 2.0) / 6.0;
        let q = |x: f32, y: f32| c + vec2(x, y) * k;
        p.add(egui::Shape::line(vec![q(-2.7, 0.2), q(-0.8, 2.1), q(2.8, -1.9)], Stroke::new(1.6 * k, on.gamma_multiply(a))));
    }
}

/// Auswahlpunkt malen (einer von mehreren)
pub fn dot(p: &egui::Painter, c: Pos2, on: bool, strong: bool, a: f32) {
    if on {
        p.circle_filled(c, 7.0, if strong { ACCENT_HOVER } else { ACCENT }.gamma_multiply(a));
        p.circle_filled(c, 2.8, theme::ON_ACCENT.gamma_multiply(a));
    } else {
        p.circle_stroke(c, 6.3, Stroke::new(1.5, if strong { TEXT } else { MUTED }.gamma_multiply(a)));
    }
}

/// Pfeil nach unten: hier klappt eine Liste auf
pub fn chevron(p: &egui::Painter, c: Pos2, col: Color32) {
    p.add(egui::Shape::line(vec![c + vec2(-3.6, -1.8), c + vec2(0.0, 1.9), c + vec2(3.6, -1.8)], Stroke::new(1.5, col)));
}

/// Feld einer Auswahlliste malen (für Stellen, die ihre Liste selbst öffnen)
pub fn select_box(ui: &egui::Ui, r: Rect, text: &str, size: f32, hover: bool, enabled: bool) {
    let p = ui.painter();
    p.rect(r, 7, theme::BG_INPUT, Stroke::new(1.0, if hover && enabled { ACCENT } else { BORDER }), StrokeKind::Inside);
    let col = if enabled { TEXT } else { MUTED.gamma_multiply(0.7) };
    let g = p.layout_no_wrap(text.to_string(), theme::font(size, W::Regular), col);
    let room = Rect::from_min_max(pos2(r.min.x + 7.0, r.min.y), pos2(r.max.x - 17.0, r.max.y));
    p.with_clip_rect(room).galley(pos2(room.min.x, r.center().y - g.size().y / 2.0), g, col);
    chevron(p, pos2(r.max.x - 10.0, r.center().y), MUTED);
}

/// Auswahlliste mit dem Pfeil von oben; sonst wie `egui::ComboBox`
pub fn combo(id: impl egui::AsIdSalt) -> egui::ComboBox<'static> {
    egui::ComboBox::from_id_salt(id).icon(|ui, r, v, _| chevron(ui.painter(), r.center(), if ui.is_enabled() { v.fg_stroke.color } else { MUTED }))
}

/// Schalter mit Text rechts daneben
pub fn check(ui: &mut egui::Ui, on: &mut bool, text: impl Into<egui::WidgetText>) -> Response {
    ui.add(Check::new(on, text))
}
/// dasselbe für `add_enabled`
pub struct Check<'a> {
    on: &'a mut bool,
    text: egui::WidgetText,
}
impl<'a> Check<'a> {
    pub fn new(on: &'a mut bool, text: impl Into<egui::WidgetText>) -> Self {
        Check { on, text: text.into() }
    }
    pub fn without_text(on: &'a mut bool) -> Self {
        Check::new(on, "")
    }
}
impl egui::Widget for Check<'_> {
    fn ui(self, ui: &mut egui::Ui) -> Response {
        let name = self.text.text().to_string();
        let (mut resp, at) = row(ui, self.text, SWITCH.x, SWITCH.y);
        if resp.clicked() {
            *self.on = !*self.on;
            resp.mark_changed();
        }
        let (on, live) = (*self.on, ui.is_enabled());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, live, on, &name));
        let t = ui.ctx().animate_bool_with_time(resp.id.with("switch"), on, 0.12);
        switch(ui.painter(), Rect::from_min_size(at, SWITCH), t, resp.hovered() || resp.has_focus(), if live { 1.0 } else { 0.55 });
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// Auswahlpunkt mit Text; ein Klick wählt `mine`
pub fn radio_value<V: PartialEq>(ui: &mut egui::Ui, value: &mut V, mine: V, text: impl Into<egui::WidgetText>) -> Response {
    let mut resp = radio(ui, *value == mine, text);
    if resp.clicked() && *value != mine {
        *value = mine;
        resp.mark_changed();
    }
    resp
}
pub fn radio(ui: &mut egui::Ui, on: bool, text: impl Into<egui::WidgetText>) -> Response {
    let text = text.into();
    let name = text.text().to_string();
    let (resp, at) = row(ui, text, 14.0, 14.0);
    let live = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, live, on, &name));
    dot(ui.painter(), at + vec2(7.0, 7.0), on, resp.hovered() || resp.has_focus(), if live { 1.0 } else { 0.55 });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Zeile aus Zeichen und Text: die ganze Zeile ist klickbar, langer Text bricht um. Gibt die Ecke des Zeichens zurück.
/// Bei mehreren Zeilen steht es neben der ersten
fn row(ui: &mut egui::Ui, text: egui::WidgetText, w: f32, h: f32) -> (Response, Pos2) {
    let gap = if text.is_empty() { 0.0 } else { 7.0 };
    let room = (ui.available_width() - w - gap).max(40.0);
    let g = text.into_galley(ui, None, room, egui::TextStyle::Button);
    let size = if gap > 0.0 { g.size() } else { Vec2::ZERO };
    let tall = ui.spacing().interact_size.y.max(size.y + 4.0).max(h);
    let (r, resp) = ui.allocate_exact_size(vec2(w + gap + size.x, tall), Sense::click());
    let top = r.center().y - size.y / 2.0;
    let line = g.rows.first().map_or(h, |l| l.rect().height());
    let mid = if g.rows.len() > 1 { top + line / 2.0 } else { r.center().y };
    if gap > 0.0 {
        let col = if resp.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
        ui.painter().galley(pos2(r.min.x + w + gap, top), g, col);
    }
    (resp, pos2(r.min.x, mid - h / 2.0))
}

/// Überschrift eines Abschnitts in einem Fenster: Strich in der Akzentfarbe, dahinter der Text
pub fn heading(ui: &mut egui::Ui, text: &str) -> Response {
    let g = egui::WidgetText::from(RichText::new(text).font(theme::font(HEAD, W::Semi))).into_galley(ui, None, (ui.available_width() - 10.0).max(60.0), egui::TextStyle::Body);
    let (r, resp) = ui.allocate_exact_size(g.size() + vec2(10.0, 0.0), Sense::hover());
    ui.painter().rect_filled(Rect::from_min_max(r.min + vec2(0.0, 1.5), pos2(r.min.x + 3.0, r.max.y - 1.0)), 1.5, ACCENT);
    ui.painter().galley(pos2(r.min.x + 10.0, r.min.y), g, TEXT);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Heading, true, text));
    resp
}
/// Schriftgröße aller Überschriften in Fenstern und im rechten Feld
pub const HEAD: f32 = 11.6;

#[cfg(test)]
mod tests {
    use super::*;

    fn run(ctx: &egui::Context, events: Vec<egui::Event>, mut add: impl FnMut(&mut egui::Ui)) {
        let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0))), ..Default::default() };
        let _ = ctx.run_ui(input, |ui| add(ui));
    }

    /// A click anywhere on the row flips the switch once, a locked one stays
    #[test]
    fn a_click_on_the_text_flips_the_switch() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let (mut v, mut locked, mut changed) = (false, false, 0);
        let mut at = [Rect::NOTHING; 2];
        let mut frame = |events| {
            run(&ctx, events, |ui| {
                let r = check(ui, &mut v, "keep inner parts");
                changed += r.changed() as u32;
                at = [r.rect, ui.add_enabled(false, Check::new(&mut locked, "locked")).rect];
            });
            at
        };
        let [a, b] = frame(vec![]);
        assert!(a.width() > SWITCH.x + 60.0 && a.height() >= 24.0, "{a:?}");
        for r in [a, b] {
            let p = pos2(r.max.x - 5.0, r.center().y);
            let press = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            frame(vec![egui::Event::PointerMoved(p)]);
            frame(vec![press(true)]);
            frame(vec![press(false)]);
            frame(vec![]);
        }
        assert_eq!((v, locked, changed), (true, false, 1));
    }

    /// Long texts wrap inside narrow windows, the switch stays beside the first line
    #[test]
    fn long_texts_wrap() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut r = Rect::NOTHING;
        for _ in 0..2 {
            run(&ctx, vec![], |ui| {
                ui.set_max_width(160.0);
                let mut v = true;
                r = check(ui, &mut v, "a very long text beside a switch that needs more than one line").rect;
            });
        }
        assert!(r.width() <= 161.0 && r.height() > 36.0, "{r:?}");
    }
}
