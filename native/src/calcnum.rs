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

/// Zahlenfeld (DragValue), in dem man rechnen kann; übernommen wird erst bei Enter oder beim Verlassen
pub fn dv(d: egui::DragValue<'_>) -> egui::DragValue<'_> {
    d.custom_parser(eval).update_while_editing(false)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
