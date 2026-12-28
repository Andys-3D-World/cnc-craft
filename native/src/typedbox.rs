//! MASSE TIPPEN BEIM ZEICHNEN WIE IN DER APP (src-ui/typedw.rs, start_typing/commit_typed in src-ui/drawtools.rs):
//! eine Ziffer während des Zeichnens öffnet Felder an der Maus – Länge/Winkel, Breite/Höhe oder Ø/Winkel. Leere Felder
//! folgen der Maus, Tab = nächstes Feld, Enter = setzen, Esc = Felder zu (die Zeichnung läuft weiter). Gerechnet wird mit
//! inputs.rs (typed_len, typed_angle, lock_point) – dieselben Rechnungen wie in der App, auch mit Einheit und Zoll.
use crate::edit::Tool;
use crate::inputs::{typed_angle, typed_len};
use crate::project::MM_TO_PX;
use crate::theme::{self, W};
use crate::App;
use eframe::egui::{self, pos2, vec2, Key, RichText};
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Len,
    Angle,
}

/// Felder je Werkzeug (fields_for): Text-Schlüssel und Art; None = kein Tippen möglich
pub fn fields_for(tool: Tool) -> Option<&'static [(&'static str, Kind)]> {
    Some(match tool {
        Tool::Line | Tool::Arrow => &[("typed.len", Kind::Len), ("typed.angle", Kind::Angle)],
        Tool::Rect | Tool::Ellipse | Tool::Slot => &[("typed.w", Kind::Len), ("typed.h", Kind::Len)],
        Tool::Polygon | Tool::Star | Tool::Ring | Tool::Spiral => &[("typed.dia", Kind::Len), ("typed.angle", Kind::Angle)],
        Tool::Circle => &[("typed.dia", Kind::Len)],
        _ => return None,
    })
}

/// Darf ein Feld mit diesem Zeichen aufgehen?
pub fn starts(c: char) -> bool {
    c.is_ascii_digit() || ".,+-(".contains(c)
}

/// offene Felder
pub struct Typed {
    kinds: Vec<Kind>,
    caps: Vec<&'static str>,
    pub text: Vec<String>,
    /// Feld, das im nächsten Bild den Fokus bekommt
    focus: Option<usize>,
    cur: usize,
}

impl Typed {
    pub fn new(tool: Tool, first: &str, focus: usize) -> Option<Self> {
        let f = fields_for(tool)?;
        let at = focus.min(f.len() - 1);
        let mut text = vec![String::new(); f.len()];
        text[at] = first.to_string();
        Some(Typed { kinds: f.iter().map(|x| x.1).collect(), caps: f.iter().map(|x| x.0).collect(), text, focus: Some(at), cur: at })
    }
    /// Wert eines Felds: None = leer, NaN = falsch; Längen in Welt-Pixeln, Winkel in Grad
    fn value(&self, i: usize, inch: bool) -> Option<f64> {
        let t = self.text.get(i)?;
        if t.trim().is_empty() {
            return None;
        }
        Some(if self.kinds[i] == Kind::Len { typed_len(t, inch) * MM_TO_PX } else { typed_angle(t) })
    }
    fn any(&self) -> bool {
        self.text.iter().any(|t| !t.trim().is_empty())
    }
    /// Der Punkt, den die Maus mit den getippten Werten ergibt (lockPoint); ohne gültigen Wert None
    pub fn lock(&self, tool: Tool, from: [f64; 2], mouse: [f64; 2], from_center: bool, inch: bool) -> Option<[f64; 2]> {
        let ok = |i: usize| self.value(i, inch).filter(|v| v.is_finite());
        let (a, b) = (ok(0), ok(1));
        if a.is_none() && b.is_none() {
            return None;
        }
        let p = |q: [f64; 2]| json!({ "x": q[0], "y": q[1] });
        // gleiche Felder, gleiche Rechnung
        let like = match tool {
            Tool::Arrow => Tool::Line,
            Tool::Spiral => Tool::Polygon,
            t => t,
        };
        let job = json!({ "op": "lock", "tool": like.name(), "from": p(from), "mouse": p(mouse), "a": a, "b": b, "fromCenter": from_center });
        let job: crate::inputs::Job = serde_json::from_value(job).ok()?;
        let v = crate::inputs::run(&job);
        let n = |k: &str| v.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
        Some([n("x")?, n("y")?])
    }
}

impl App {
    /// Bezugspunkt der laufenden Zeichnung (draw_from): letzter Linienpunkt bzw. Startpunkt
    pub(crate) fn draw_from(&self) -> Option<[f64; 2]> {
        fields_for(self.ed.tool)?;
        if self.ed.tool == Tool::Line {
            return self.ed.line.last().copied();
        }
        self.dt.drag_start
    }

    /// Ziffer (oder Tab) während des Zeichnens: Felder öffnen (start_typing)
    pub(crate) fn typed_start(&mut self, ctx: &egui::Context) {
        if self.dt.typed.is_some() {
            if self.draw_from().is_none() {
                self.dt.typed = None;
            }
            return;
        }
        // Textfeld offen, Befehlszeile, Ausklapp-Liste oder Dialog: die Tasten gehören dorthin
        if self.draw_from().is_none() || self.pick.is_open() || ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) || ctx.memory(|m| m.top_modal_layer().is_some()) {
            return;
        }
        let (text, tab, shift, hot) = ctx.input_mut(|i| {
            let mut text = String::new();
            for e in &i.events {
                if let egui::Event::Text(t) = e {
                    text.push_str(t);
                }
            }
            let shift = i.modifiers.shift;
            let tab = text.is_empty() && i.modifiers.command == false && !i.modifiers.alt && i.key_pressed(Key::Tab);
            (text, tab, shift, i.modifiers.ctrl || i.modifiers.command || i.modifiers.alt)
        });
        if hot || !(tab || text.chars().next().is_some_and(starts)) {
            return;
        }
        // Tab = gleich ins zweite Feld (Winkel/Höhe)
        self.dt.typed = Typed::new(self.ed.tool, &text, if tab && !shift { 1 } else { 0 });
    }

    /// Felder neben der Maus zeichnen und Tasten auswerten
    pub(crate) fn typed_box(&mut self, ctx: &egui::Context) {
        let Some(mut ty) = self.dt.typed.take() else { return };
        let inch = crate::unitfld::inch();
        let screen = ctx.content_rect();
        let size = vec2(170.0, 14.0 + 26.0 * ty.kinds.len() as f32);
        let m = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(screen.center());
        let at = pos2((m.x + 18.0).min(screen.max.x - size.x - 6.0).max(4.0), (m.y + 18.0).min(screen.max.y - size.y - 6.0).max(4.0));
        let id = |i: usize| egui::Id::unique(("typed-box", i));
        // Tab selbst weiterschalten: egui ginge sonst zum nächsten Knopf des Fensters
        let (tab, back, enter, esc) = ctx.input_mut(|i| {
            let back = i.consume_key(egui::Modifiers::SHIFT, Key::Tab);
            (i.consume_key(egui::Modifiers::NONE, Key::Tab), back, i.key_pressed(Key::Enter), i.key_pressed(Key::Escape))
        });
        let n = ty.kinds.len();
        let opening = ty.focus.is_some() && !ctx.memory(|mm| (0..n).any(|i| mm.has_focus(id(i))));
        if (tab || back) && !opening {
            ty.focus = Some((ty.cur + if back { n - 1 } else { 1 }) % n);
        }
        let tip = self.tx.t("typed.tip");
        egui::Area::new(egui::Id::unique("typed-box")).order(egui::Order::Foreground).fixed_pos(at).interactable(true).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(6).show(ui, |ui| {
                for i in 0..n {
                    ui.horizontal(|ui| {
                        ui.add_sized(vec2(52.0, 20.0), egui::Label::new(RichText::new(self.tx.t(ty.caps[i])).font(theme::font(10.0, W::Regular)).color(theme::MUTED)));
                        let bad = ty.value(i, inch).is_some_and(|v| !v.is_finite());
                        let mut te = crate::theme::line(&mut ty.text[i]).id(id(i)).desired_width(70.0).font(theme::mono(11.0)).lock_focus(true);
                        if bad {
                            te = te.text_color(theme::DANGER);
                        }
                        let r = ui.add(te).on_hover_text(&tip);
                        if ty.focus == Some(i) {
                            r.request_focus();
                            let len = ty.text[i].chars().count();
                            let mut st = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
                            // gleich nach dem ersten Zeichen weiter; beim Wechsel mit Tab alles markieren
                            let from = if opening { len } else { 0 };
                            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(from), egui::text::CCursor::new(len))));
                            st.store(ui.ctx(), r.id);
                            ty.cur = i;
                            ty.focus = None;
                        } else if r.has_focus() {
                            ty.cur = i;
                        }
                        ui.label(RichText::new(if ty.kinds[i] == Kind::Len { crate::unitfld::unit() } else { "°" }).color(theme::MUTED));
                    });
                }
            });
        });
        ctx.request_repaint();
        if esc {
            return; // Felder zu, die Zeichnung läuft weiter
        }
        if enter && !opening {
            if ty.any() {
                self.dt.typed = Some(ty);
                self.typed_lock();
                self.typed_commit();
                self.dt.typed = None;
            } else if self.ed.tool == Tool::Line && self.ed.line.len() >= 2 {
                self.finish_line(false);
            }
            return;
        }
        // Fokus weg (Klick ins Fenster daneben): zurückholen, damit weitergetippt werden kann
        if !ctx.egui_wants_keyboard_input() && ty.focus.is_none() {
            ty.focus = Some(ty.cur);
        }
        self.dt.typed = Some(ty);
    }

    /// getippte Maße gelten statt der Maus (Ende von update_snap)
    pub(crate) fn typed_lock(&mut self) {
        let (Some(ty), Some(from)) = (&self.dt.typed, self.draw_from()) else { return };
        let mid = crate::drawtools::from_center(self.ed.tool, self.dt.ctrl_alt);
        if let Some(w) = ty.lock(self.ed.tool, from, self.dt.world, mid, crate::unitfld::inch()) {
            self.dt.world = w;
            self.dt.snap_kind = None;
        }
    }

    /// Enter in den Feldern: Punkt bzw. Form mit den getippten Werten setzen (commit_typed)
    fn typed_commit(&mut self) {
        if self.ed.tool == Tool::Line {
            let w = self.dt.world;
            self.line_point(w);
        } else if self.dt.drag_start.is_some() {
            self.dt.click_draw = false;
            self.finish_drag_draw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ty(tool: Tool, a: &str, b: &str) -> Typed {
        let mut t = Typed::new(tool, a, 0).unwrap();
        if t.text.len() > 1 {
            t.text[1] = b.into();
        }
        t
    }

    #[test]
    fn typed_values_lock_the_mouse_point() {
        // Linie 50 mm (= 100 Welt-Pixel) unter 90°
        let p = ty(Tool::Line, "50", "90").lock(Tool::Line, [10.0, 10.0], [30.0, 12.0], false, false).unwrap();
        assert!((p[0] - 10.0).abs() < 1e-9 && (p[1] - 110.0).abs() < 1e-9, "{p:?}");
        // nur Länge: Richtung der Maus; gerechnet und mit Einheit
        assert_eq!(ty(Tool::Line, "10+2cm", "").lock(Tool::Line, [0.0, 0.0], [5.0, 0.0], false, false), Some([240.0, 0.0]));
        assert_eq!(ty(Tool::Line, "(1+2)cm", "").lock(Tool::Line, [0.0, 0.0], [5.0, 0.0], false, false), Some([60.0, 0.0]));
        // Rechteck nach links unten, Höhe folgt der Maus; von der Mitte aus die Hälfte
        assert_eq!(ty(Tool::Rect, "30", "").lock(Tool::Rect, [0.0, 0.0], [-5.0, -8.0], false, false), Some([-60.0, -8.0]));
        assert_eq!(ty(Tool::Rect, "30", "20").lock(Tool::Rect, [0.0, 0.0], [5.0, 8.0], true, false), Some([30.0, 20.0]));
        // Kreis: Durchmesser; Zoll
        assert_eq!(ty(Tool::Circle, "20", "").lock(Tool::Circle, [0.0, 0.0], [3.0, 0.0], false, false), Some([20.0, 0.0]));
        let p = ty(Tool::Circle, "1", "").lock(Tool::Circle, [0.0, 0.0], [3.0, 0.0], false, true).unwrap();
        assert!((p[0] - 25.4).abs() < 1e-9);
        // Pfeil wie die Linie, Spirale wie das Vieleck (Ø und Winkel)
        assert_eq!(ty(Tool::Arrow, "50", "0").lock(Tool::Arrow, [0.0, 0.0], [5.0, 3.0], false, false), Some([100.0, 0.0]));
        assert_eq!(ty(Tool::Spiral, "50", "0").lock(Tool::Spiral, [0.0, 0.0], [5.0, 3.0], false, false), Some([50.0, 0.0]));
        // Unfug sperrt nichts
        assert_eq!(ty(Tool::Rect, "abc", "").lock(Tool::Rect, [0.0, 0.0], [5.0, 8.0], false, false), None);
    }

    #[test]
    fn which_tools_and_keys() {
        for t in [Tool::Select, Tool::Arc, Tool::ArcCenter, Tool::Measure, Tool::Text, Tool::Pen, Tool::Free, Tool::Rect3, Tool::Circle3] {
            assert!(fields_for(t).is_none(), "{t:?}");
        }
        assert_eq!(fields_for(Tool::Circle).unwrap().len(), 1);
        assert!("0.,+-(".chars().all(starts) && !starts('a') && !starts(')'));
        // Tab öffnet das zweite Feld, beim Kreis gibt es nur eins
        assert_eq!(Typed::new(Tool::Rect, "", 1).unwrap().cur, 1);
        assert_eq!(Typed::new(Tool::Circle, "", 1).unwrap().cur, 0);
        for (lang, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(lang);
            for k in ["typed.len", "typed.angle", "typed.w", "typed.h", "typed.dia", "typed.tip", "hint.typed"] {
                assert!(tx.has(k), "{lang}: {k}");
            }
        }
    }
}
