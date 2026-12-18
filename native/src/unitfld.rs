//! MILLIMETER ODER ZOLL – wie src-ui/unitset.rs (Einstellung) und src-ui/unitfld.rs (Zahlenfelder) der App.
//!
//! Gemerkt unter `cnc_craft_unit` ("mm" | "in", Standard mm). Gilt nur für Anzeige und Eingabe: Formen, Projektdateien,
//! G-Code und alles für die Maschine bleibt in mm. Im mm-Modus ist diese Schicht ganz aus (Felder unverändert).
//! Rechnen und Lesen getippter Zoll-Texte ("1/4", "1 1/2", "0.25in", "6mm") macht units.rs der App.
//!
//! Welche Felder? Wie in der App: Felder, deren Zeile genau eine Einheit nennt ("(mm)", "(mm/min)", "mm") – die
//! Zeilen-Helfer melden sie über `row_kind` – oder ausdrücklich als Länge markierte (`Kind` am Feld). Beschriftung und
//! Feld werden zusammen umgestellt oder gar nicht. Ein unverändert verlassenes Feld behält seinen mm-Wert (ECHO_MM).
use crate::settings::Settings;
use crate::units;
use eframe::egui;
use serde_json::json;
use std::cell::Cell;

pub const KEY: &str = "cnc_craft_unit";
/// So nah dran gilt ein zurückgeschriebener Wert als „derselbe, nur gerundet“ (0,005 mm ≈ 0,0002 in)
const ECHO_MM: f64 = 0.00501;

thread_local! {
    /// Zoll gewählt (die Oberfläche läuft in einem Faden; Tests haben so je Faden ihre eigene Einheit)
    static INCH: Cell<bool> = const { Cell::new(false) };
    /// Einheit der Zeile, die gerade gezeichnet wird (Zeilen-Helfer setzen sie, Felder lesen sie)
    static ROW: Cell<Option<Kind>> = const { Cell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Mm,
    MmMin,
    MmS,
}

impl Kind {
    pub fn name(self, inch: bool) -> &'static str {
        match (self, inch) {
            (Kind::Mm, false) => "mm",
            (Kind::MmMin, false) => "mm/min",
            (Kind::MmS, false) => "mm/s",
            (Kind::Mm, true) => "in",
            (Kind::MmMin, true) => "in/min",
            (Kind::MmS, true) => "in/s",
        }
    }
    fn of(suffix: &str) -> Kind {
        match suffix {
            "/min" => Kind::MmMin,
            "/s" => Kind::MmS,
            _ => Kind::Mm,
        }
    }
    /// aus dem Einheiten-Text eines Felds ("mm", "mm/min" …)
    pub fn parse(u: &str) -> Option<Kind> {
        match u {
            "mm" => Some(Kind::Mm),
            "mm/min" => Some(Kind::MmMin),
            "mm/s" => Some(Kind::MmS),
            _ => None,
        }
    }
}

/// gespeicherte Einheit (bei Fehler mm)
pub fn read(st: &Settings) -> bool {
    st.get(KEY).as_deref() == Some("in")
}
pub fn load(st: &Settings) {
    INCH.with(|c| c.set(read(st)));
}
pub fn inch() -> bool {
    INCH.with(|c| c.get())
}
pub fn set(inch: bool) {
    INCH.with(|c| c.set(inch));
}
/// "mm" / "in"
pub fn unit() -> &'static str {
    if inch() {
        "in"
    } else {
        "mm"
    }
}

// ------------------------------------------------------------------ Beschriftungen (unitLabel / labelKind in units.ts)

/// ganze Beschriftung nur eine Einheit: ^(\s*)mm(/min|/s)?(\s*)$
fn whole(text: &str) -> Option<(&str, &str, &str)> {
    let t = text.trim_start();
    let lead = &text[..text.len() - t.len()];
    let core = t.trim_end();
    let trail = &t[core.len()..];
    let rest = core.strip_prefix("mm")?;
    matches!(rest, "" | "/min" | "/s").then_some((lead, rest, trail))
}

/// Stellen von [(\[]mm(/min|/s)?(?=[)\],;]): (Anfang der Klammer, Länge bis vor das Zeichen danach, Einheit)
fn marks(text: &str) -> Vec<(usize, usize, &'static str)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    for i in 0..b.len() {
        if b[i] != b'(' && b[i] != b'[' {
            continue;
        }
        if !text[i + 1..].starts_with("mm") {
            continue;
        }
        let after = &text[i + 3..];
        for suf in ["/min", "/s", ""] {
            if let Some(r) = after.strip_prefix(suf) {
                if r.starts_with([')', ']', ',', ';']) {
                    out.push((i, 3 + suf.len(), suf_static(suf)));
                    break;
                }
            }
        }
    }
    out
}
fn suf_static(s: &str) -> &'static str {
    match s {
        "/min" => "/min",
        "/s" => "/s",
        _ => "",
    }
}

/// Beschriftung für die gewählte Einheit: "Breite (mm)" → "Breite (in)"; None = keine Einheit darin
pub fn unit_label(text: &str, inch: bool) -> Option<String> {
    if let Some((lead, suf, trail)) = whole(text) {
        return Some(if inch { format!("{lead}in{suf}{trail}") } else { text.to_string() });
    }
    let m = marks(text);
    if m.is_empty() {
        return None;
    }
    if !inch {
        return Some(text.to_string());
    }
    let mut out = String::new();
    let mut at = 0;
    for (i, n, suf) in m {
        out.push_str(&text[at..=i]);
        out.push_str("in");
        out.push_str(suf);
        at = i + n;
    }
    out.push_str(&text[at..]);
    Some(out)
}

/// Welche Größe eine Beschriftung nennt; None = keine oder mehrere verschiedene
pub fn label_kind(text: &str) -> Option<Kind> {
    let mut found: Vec<Kind> = Vec::new();
    if let Some((_, suf, _)) = whole(text) {
        found.push(Kind::of(suf));
    }
    for (_, _, suf) in marks(text) {
        let k = Kind::of(suf);
        if !found.contains(&k) {
            found.push(k);
        }
    }
    (found.len() == 1).then(|| found[0])
}

/// Beschriftung für die Anzeige (in mm unverändert)
pub fn label(text: &str) -> String {
    if !inch() {
        return text.to_string();
    }
    unit_label(text, true).unwrap_or_else(|| text.to_string())
}

// ------------------------------------------------------------------ Zeilen

/// Zeile beginnt: ihre Einheit (aus der Beschriftung) gilt für das Feld darin; gibt die angezeigte Beschriftung zurück
pub fn row_begin(text: &str) -> String {
    ROW.with(|r| r.set(label_kind(text)));
    label(text)
}
pub fn row_end() {
    ROW.with(|r| r.set(None));
}
/// Einheit der Zeile, die gerade gezeichnet wird
pub fn row_kind() -> Option<Kind> {
    ROW.with(|r| r.get())
}

// ------------------------------------------------------------------ Felder

/// Inhalt eines mm-Felds → angezeigter Text (mmToField)
pub fn to_field(mm_text: &str) -> String {
    if !inch() {
        return mm_text.to_string();
    }
    match units::mm_to_field(&json!(mm_text), true) {
        serde_json::Value::String(s) => s,
        v => v.to_string(),
    }
}

/// Getippter Text → mm-Text, wie das Feld ihn speichert. prev = bisheriger mm-Text (bleibt, wenn nur gerundet)
pub fn from_field(text: &str, prev: &str) -> String {
    if !inch() {
        return text.to_string();
    }
    let mm = units::parse_len(&json!(text), true);
    if !mm.is_finite() {
        return text.to_string();
    }
    let p: f64 = prev.trim().parse().unwrap_or(f64::NAN);
    if p.is_finite() && (mm - p).abs() < ECHO_MM {
        return prev.to_string();
    }
    units::mm_text(mm)
}

/// Textfeld für einen mm-Text (buf bleibt mm). kind None = keine Länge, dann wie ein normales Feld.
/// true = übernehmen (Enter oder Feld verlassen, nicht mit Escape)
pub fn text_field(ui: &mut egui::Ui, id: egui::Id, buf: &mut String, kind: Option<Kind>, te: impl FnOnce(&mut String) -> egui::TextEdit<'_>, enabled: bool) -> bool {
    let conv = inch() && kind.is_some();
    if !conv {
        let r = ui.add_enabled(enabled, te(buf).id(id));
        return r.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape));
    }
    let did = id.with("unit-shown");
    let focused = crate::calcnum::typing(ui, id);
    let mut shown: String = ui.data(|d| d.get_temp(did)).filter(|_| focused).unwrap_or_else(|| to_field(buf));
    let r = ui.add_enabled(enabled, te(&mut shown).id(id));
    ui.data_mut(|d| d.insert_temp(did, shown.clone()));
    let take = r.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape));
    if take {
        *buf = from_field(&shown, buf);
    }
    take
}

/// Zahlenfeld zum Ziehen für eine Länge in mm (zeigt bei Zoll Zoll mit „ in“); true = geändert
pub fn drag_len(ui: &mut egui::Ui, v: &mut f64, min: f64, max: f64, speed_mm: f64, decimals: usize, kind: Kind, suffix: bool) -> egui::Response {
    if !inch() {
        let mut d = crate::calcnum::dv(egui::DragValue::new(v)).range(min..=max).speed(speed_mm).max_decimals(decimals);
        if suffix {
            d = d.suffix(format!(" {}", kind.name(false)));
        }
        return ui.add(d);
    }
    let k = units::MM_PER_IN;
    let mut shown = *v / k;
    let step = units::inch_step(speed_mm.max(1e-6));
    let mut d = egui::DragValue::new(&mut shown).range(min / k..=max / k).speed(step).max_decimals(units::inch_decimals(decimals as f64) as usize).min_decimals(0);
    d = d.custom_parser(|t| {
        let mm = units::parse_len(&json!(t), true);
        // sonst eine Rechnung in der gezeigten Einheit (Zoll), wie calcfld.rs
        if mm.is_finite() { Some(mm / k) } else { crate::calcnum::eval(t) }
    });
    if suffix {
        d = d.suffix(format!(" {}", kind.name(true)));
    }
    let r = ui.add(d);
    if r.changed() {
        let mm = units::mm_text(shown * k).parse::<f64>().unwrap_or(shown * k);
        if (mm - *v).abs() >= ECHO_MM {
            *v = mm.clamp(min, max);
        }
    }
    r
}

/// Zahlenfeld (DragValue) für einen mm-Wert der Art `kind` (mm, mm/min …), wie in den Bibliotheken: bei Zoll zeigt und liest
/// es Zoll, gespeichert bleibt mm (Issue #29). `kind` None oder mm-Modus: das Feld wie bisher. `look` formt das Feld
/// (Format, Stellen), `size` ist seine Größe. Ein unverändert verlassenes Feld behält seinen mm-Wert. true = geändert
pub fn drag_mm(ui: &mut egui::Ui, v: &mut f64, speed_mm: f64, range: Option<(f64, f64)>, kind: Option<Kind>, size: Option<[f32; 2]>, look: impl for<'a> FnOnce(egui::DragValue<'a>) -> egui::DragValue<'a>) -> bool {
    if kind.is_none() || !inch() {
        let mut d = look(crate::calcnum::dv(egui::DragValue::new(v)).speed(speed_mm));
        if let Some((lo, hi)) = range {
            // Werte außerhalb (aus einer Datei) bleiben beim Anzeigen stehen, nur die Eingabe hält sich an den Bereich
            d = d.range(lo..=hi).clamp_existing_to_range(false);
        }
        return add(ui, size, d).changed();
    }
    let k = units::MM_PER_IN;
    let mut shown = *v / k;
    let mut d = look(egui::DragValue::new(&mut shown).speed(units::inch_step(speed_mm.max(1e-6))));
    d = d.custom_parser(|t| {
        let mm = units::parse_len(&json!(t), true);
        if mm.is_finite() { Some(mm / k) } else { crate::calcnum::eval(t) }
    });
    if let Some((lo, hi)) = range {
        d = d.range(lo / k..=hi / k).clamp_existing_to_range(false);
    }
    let changed = add(ui, size, d).changed();
    if changed {
        let mm = units::mm_text(shown * k).parse::<f64>().unwrap_or(shown * k);
        if (mm - *v).abs() >= ECHO_MM {
            *v = range.map_or(mm, |(lo, hi)| mm.clamp(lo, hi));
            return true;
        }
    }
    false
}
fn add(ui: &mut egui::Ui, size: Option<[f32; 2]>, d: egui::DragValue<'_>) -> egui::Response {
    match size {
        Some(s) => ui.add_sized(s, d),
        None => ui.add(d),
    }
}
/// Einheit eines Felds zum Anzeigen: "mm" → "in" bei Zoll, alles andere ("°", "W", "s") bleibt
pub fn shown_unit(u: &str) -> String {
    match Kind::parse(u) {
        Some(k) if inch() => k.name(true).to_string(),
        _ => u.to_string(),
    }
}

/// Länge als Text mit Einheit: "12.70 mm" / "0.5000 in"
pub fn fmt_len_u(mm: f64, decimals: f64) -> String {
    format!("{} {}", units::fmt_len(mm, decimals, inch()), unit())
}
/// Länge als Zahl ohne Einheit
pub fn fmt_len(mm: f64, decimals: f64) -> String {
    units::fmt_len(mm, decimals, inch())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_like_units_ts() {
        assert_eq!(unit_label("Breite (mm)", true).as_deref(), Some("Breite (in)"));
        assert_eq!(unit_label("Vorschub (mm/min)", true).as_deref(), Some("Vorschub (in/min)"));
        assert_eq!(unit_label(" mm ", true).as_deref(), Some(" in "));
        assert_eq!(unit_label("mm/s", true).as_deref(), Some("in/s"));
        assert_eq!(unit_label("z. B. 0,2 mm", true), None);
        assert_eq!(unit_label("Fläche (mm²)", true), None);
        assert_eq!(unit_label("Breite (mm)", false).as_deref(), Some("Breite (mm)"));
        assert_eq!(unit_label("A [mm], B (mm/min)", true).as_deref(), Some("A [in], B (in/min)"));
        assert_eq!(label_kind("Breite (mm)"), Some(Kind::Mm));
        assert_eq!(label_kind("Feed for it (mm/min)"), Some(Kind::MmMin));
        assert_eq!(label_kind("A (mm), B (mm/min)"), None);
        assert_eq!(label_kind("Holding tabs (count)"), None);
        assert_eq!(label_kind("Type, length/radius (mm)"), Some(Kind::Mm));
    }

    /// Zahlenfeld der Bibliotheken (Issue #29): bei Zoll wird Zoll getippt, gespeichert bleibt mm
    fn type_into(inch_on: bool, start: f64, typed: &str) -> (f64, bool) {
        use egui::{Event, Key, Modifiers, PointerButton};
        set(inch_on);
        let ctx = egui::Context::default();
        let (mut v, mut any) = (start, false);
        let mut rect = egui::Rect::NOTHING;
        for step in 0..14 {
            let events = match step {
                2 => vec![Event::PointerMoved(rect.center()), Event::PointerButton { pos: rect.center(), button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }],
                3 => vec![Event::PointerButton { pos: rect.center(), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }],
                5 => vec![Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }],
                6 => vec![Event::Text(typed.into())],
                8 => vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
                _ => vec![],
            };
            let input = egui::RawInput { events, time: Some(step as f64 * 0.05), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                let r = ui.allocate_ui(egui::vec2(120.0, 24.0), |ui| drag_mm(ui, &mut v, 0.1, Some((0.0, 500.0)), Some(Kind::Mm), Some([90.0, 20.0]), |d| d.max_decimals(4)));
                rect = r.response.rect;
                any |= r.inner;
            });
        }
        set(false);
        (v, any)
    }

    #[test]
    fn library_fields_take_inches() {
        assert_eq!(shown_unit("mm/min"), "mm/min");
        set(true);
        assert_eq!((shown_unit("mm"), shown_unit("mm/min"), shown_unit("°"), shown_unit("W")), ("in".into(), "in/min".into(), "°".into(), "W".into()));
        set(false);
        // ½ Zoll getippt: 12,7 mm gespeichert; „6mm“ geht auch
        assert_eq!(type_into(true, 3.0, "0.5"), (12.7, true));
        assert_eq!(type_into(true, 3.0, "6mm"), (6.0, true));
        // in mm wie bisher
        assert_eq!(type_into(false, 3.0, "6"), (6.0, true));
    }

    #[test]
    fn fields_keep_mm() {
        set(false);
        assert_eq!(to_field("12.7"), "12.7");
        assert_eq!(from_field("abc", "1"), "abc");
        set(true);
        assert_eq!(to_field("12.7"), "0.5");
        assert_eq!(to_field("3"), "0.1181");
        // unverändert verlassen: mm-Wert bleibt
        assert_eq!(from_field("0.1181", "3"), "3");
        assert_eq!(from_field("1/4", "3"), "6.35");
        assert_eq!(from_field("6mm", "3"), "6");
        assert_eq!(from_field("1 1/2", ""), "38.1");
        assert_eq!(from_field("", "3"), "");
        set(false);
    }
}
