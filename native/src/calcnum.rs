//! RECHNEN IN ZAHLENFELDERN im Probestück – wie src-ui/calcfld.rs der App: „100/3“, „(40+5)*2“, „dicke*2“ werden beim
//! Übernehmen (Enter oder Feld verlassen) ausgerechnet, „dicke=3“ merkt sich den Namen (Liste „Maßnamen“, nameswin.rs).
//! Gerechnet wird mit calc.rs aus der App (unverändert eingebunden). Bis zum Übernehmen wirkt nichts (kein halbes „100/“).
//! Namen werden nur im Probestück gespeichert (trial-settings.json, Schlüssel wie in der App).
use crate::calc;
use crate::nameswin;
use crate::settings::Settings;
use eframe::egui;
use std::collections::BTreeMap;

/// gemerkte Maßnamen (App-Einstellungen, darüber die des Probestücks)
pub fn names() -> BTreeMap<String, f64> {
    nameswin::parse(Settings::load().get(nameswin::KEY).as_deref().unwrap_or(""))
}

/// Getipptes ohne Speichern: (neuer Name, Wert) oder None (nicht lesbar)
pub fn work(text: &str, names: &BTreeMap<String, f64>) -> Option<(Option<String>, f64)> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    // reine Zahl (auch mit Komma) wie bisher
    if let Ok(v) = t.replace(',', ".").parse::<f64>() {
        return v.is_finite().then_some((None, v));
    }
    calc::field(t, &|k| names.get(k).copied()).ok()
}

/// Zahl aus einem Zahlenfeld: Zahl, Rechnung oder „name=…“ (merkt den Namen, wie remember() in calcfld.rs)
pub fn eval(text: &str) -> Option<f64> {
    let t = text.trim();
    if let Ok(v) = t.replace(',', ".").parse::<f64>() {
        return v.is_finite().then_some(v);
    }
    let mut m = names();
    // dazu die Variablen des offenen Projekts (gehen vor); in diesen Feldern rechnet es nur einmal (livevars.rs)
    let mut all = m.clone();
    all.extend(crate::livevars::open_values());
    let (name, v) = work(t, &all)?;
    if let Some(n) = name {
        // volle Liste: der Wert gilt trotzdem, nur der Name wird nicht gemerkt (wie die App)
        if nameswin::remember(&mut m, &n, v) {
            let mut own = crate::natstore::Store::load();
            own.set(nameswin::KEY, nameswin::text(&m));
            let _ = own.save();
        }
    }
    Some(v)
}

/// Text eines Textfelds beim Übernehmen: Rechnung → ausgerechnete Zahl (wie die App sie ins Feld schreibt), sonst unverändert
pub fn resolve(text: &str) -> String {
    let t = text.trim();
    if t.is_empty() || t.replace(',', ".").parse::<f64>().is_ok() {
        return text.to_string();
    }
    match eval(t) {
        Some(v) => calc::field_text(v),
        None => text.to_string(),
    }
}

/// Wird gerade gerechnet (statt eine Zahl getippt)? Angefangene Zahlen („-“, „1.“, „1e“) zählen nicht
pub fn is_calc(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.replace(',', ".").parse::<f64>().is_ok() {
        return false;
    }
    t.char_indices().any(|(at, c)| {
        "*/()^%=<>".contains(c) || ((c == '-' || c == '+') && at > 0 && !t[..at].ends_with(['e', 'E'])) || (c.is_alphabetic() && c != 'e' && c != 'E')
    })
}

/// Zahl aus einem Textfeld (`parseFloat`), auch mit Komma: „10,5“ ist 10,5 und nicht 10. NaN = keine Zahl
pub fn typed(text: &str) -> f64 {
    crate::importdxf::parse_float(&text.trim().replacen(',', ".", 1))
}

/// Textfeld mit Änderung bei jedem Tippen: Some(Text) = übernehmen. Eine Rechnung wirkt erst beim Verlassen (ausgerechnet)
pub fn live(buf: &mut String, r: &egui::Response) -> Option<String> {
    if is_calc(buf) {
        if r.lost_focus() {
            *buf = resolve(buf);
            return Some(buf.clone());
        }
        return None;
    }
    r.changed().then(|| buf.clone())
}

/// Textfeld, das erst später gelesen wird: beim Verlassen eine Rechnung ausrechnen (wie calcfld.rs in der App)
pub fn leave(buf: &mut String, r: &egui::Response) -> egui::Response {
    if r.lost_focus() {
        *buf = resolve(buf);
    }
    r.clone()
}

/// Wird das Feld bearbeitet? Auch noch in dem Bild, in dem es den Fokus gerade abgegeben hat: Umschalt+Tab oder ein Klick
/// in ein Feld weiter oben geben ihn ab, BEVOR dieses Feld an der Reihe ist. Wer den Puffer dann schon neu füllt, verliert
/// das Getippte
pub fn typing(ui: &egui::Ui, id: egui::Id) -> bool {
    ui.memory(|m| m.has_focus(id) || m.had_focus_last_frame(id))
}

/// einmal je Bild: kommt man mit Tab in ein Textfeld, ist der Inhalt markiert und die nächste Zahl ersetzt ihn
/// (sonst wird aus „60“ und getippter „50“ ein „6050“). Mehrzeilige Felder bleiben, wie sie sind
pub fn tab_selects(ctx: &egui::Context) {
    use egui::text::{CCursor, CCursorRange};
    let key = egui::Id::unique("tab-selects");
    let (now, via) = ctx.memory(|m| (m.focused(), m.focused_via()));
    let old: Option<egui::Id> = ctx.data(|d| d.get_temp(key)).flatten();
    if now == old {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(key, now));
    let Some(id) = now.filter(|_| matches!(via, Some(egui::FocusDirection::Next | egui::FocusDirection::Previous))) else { return };
    if ctx.read_response(id).is_none_or(|r| r.rect.height() > 40.0) {
        return;
    }
    if let Some(mut st) = egui::TextEdit::load_state(ctx, id) {
        st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(100_000))));
        st.store(ctx, id);
    }
}

/// Zahlenfeld (DragValue), in dem man rechnen kann; übernommen wird erst bei Enter oder beim Verlassen
pub fn dv(d: egui::DragValue<'_>) -> egui::DragValue<'_> {
    d.custom_parser(eval).update_while_editing(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A decimal comma counts in the plain text fields too
    #[test]
    fn typed_numbers_with_a_comma() {
        assert_eq!([" 10,5", "10.5", "-0,25 mm", "7"].map(typed), [10.5, 10.5, -0.25, 7.0]);
        assert!(typed("").is_nan() && typed(",").is_nan());
    }

    #[test]
    fn fields_calculate_like_the_app() {
        let m: BTreeMap<String, f64> = [("dicke".to_string(), 3.0)].into_iter().collect();
        assert_eq!(work("12,5", &m), Some((None, 12.5)));
        assert_eq!(work("100/4", &m), Some((None, 25.0)));
        assert_eq!(work("(40+5)*2", &m), Some((None, 90.0)));
        assert_eq!(work("dicke*2", &m), Some((None, 6.0)));
        assert_eq!(work("Breite = dicke+1", &m), Some((Some("breite".into()), 4.0)));
        assert_eq!(work("100/", &m), None);
        assert_eq!(work("nope+1", &m), None);
        assert_eq!(work("1/0", &m), None);
        assert_eq!(work("", &m), None);
        assert_eq!(resolve("  "), "  ");
        assert_eq!(resolve("7.5"), "7.5");
        assert_eq!(resolve("10/3"), "3.3333");
        assert_eq!(resolve("kaputt("), "kaputt(");
        for t in ["", "-", "1.", "12,5", "1e", "1e-3", "-4"] {
            assert!(!is_calc(t), "{t}");
        }
        for t in ["100/", "4-1", "dicke", "(2", "a=3", "2*3"] {
            assert!(is_calc(t), "{t}");
        }
    }

    /// Drei Felder: ins mittlere „42“ tippen, es auf `how` verlassen („tab“, „back“, „click“ = Feld darüber) und dort „7“ tippen
    fn leave_field(how: &str) -> [String; 3] {
        use egui::{Event, Key, Modifiers, PointerButton};
        let ctx = egui::Context::default();
        let mut v = ["10", "20", "30"].map(String::from);
        let mut buf: [String; 3] = Default::default();
        let mut rects = [egui::Rect::NOTHING; 3];
        for step in 0..20 {
            let mouse = |r: egui::Rect, pressed: bool| vec![Event::PointerMoved(r.center()), Event::PointerButton { pos: r.center(), button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
            let key = |key: Key, modifiers: Modifiers| vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }];
            let events = match (step, how) {
                (2, _) => mouse(rects[1], true),
                (3, _) => mouse(rects[1], false),
                (5, _) => key(Key::A, Modifiers::COMMAND),
                (6, _) => vec![Event::Text("42".into())],
                (8, "tab") => key(Key::Tab, Modifiers::NONE),
                (8, "back") => key(Key::Tab, Modifiers::SHIFT),
                (8, "click") => mouse(rects[0], true),
                (9, "click") => mouse(rects[0], false),
                (12, "tab" | "back") => vec![Event::Text("7".into())],
                (14, _) => key(Key::Enter, Modifiers::NONE),
                _ => vec![],
            };
            let input = egui::RawInput { events, time: Some(step as f64 * 0.05), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                tab_selects(ui.ctx());
                for i in 0..3 {
                    let id = egui::Id::unique(("leave-field", i));
                    if !typing(ui, id) {
                        buf[i] = v[i].clone();
                    }
                    let r = ui.add(crate::theme::line(&mut buf[i]).id(id));
                    rects[i] = r.rect;
                    if r.lost_focus() {
                        v[i] = buf[i].clone();
                    }
                }
            });
        }
        v
    }

    #[test]
    fn leaving_a_field_keeps_the_number_and_tab_replaces_the_next() {
        assert_eq!(leave_field("tab"), ["10", "42", "7"]);
        assert_eq!(leave_field("back"), ["7", "42", "30"]);
        assert_eq!(leave_field("click"), ["10", "42", "30"]);
    }
}
