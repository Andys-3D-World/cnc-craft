//! VORLAGEN IN JEDEM GENERATOR-FENSTER – wie die Leiste „Vorlagen“ in src-ui/gendlgw.rs (genPresets.ts): häufige Werte
//! unter einem Namen speichern, wieder wählen, löschen. Je Generator höchstens 30, Name höchstens 40 Zeichen (Leerraum
//! zusammengefasst), gleicher Name (Groß/klein egal) ersetzt, Liste nach Namen sortiert.
//! Anders als die App: die App merkt sich die Felder des Fensters (Kennung -> Text); das Probestück hat keine Felder mit
//! Kennung und merkt sich die gespeicherten Werte des Generators (`Generator::save`). Darum ein eigener Schlüssel und
//! nicht `cnc_craft_gen_presets` der App. Namen kommen nur als Text ins Fenster.
use crate::texts::Texts;
use eframe::egui;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub const STORE_KEY: &str = "nat_gen_presets";
const MAX_PRESETS: usize = 30;
const MAX_NAME: usize = 40;
/// gespeicherte Werte eines Generators – größer wird keiner
const MAX_VALUES: usize = 256 * 1024;

/// `s.replace(/\s+/g, " ").trim().slice(0, 40)`
fn clean_name(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NAME).collect::<String>().trim().to_string()
}

#[derive(Default)]
pub struct Presets {
    /// Generator (`key`) -> (Name, gespeicherte Werte)
    all: BTreeMap<String, Vec<(String, String)>>,
    /// Fenster: zu welchem Generator die Auswahl gehört, gewählter Name, Namensfeld offen, getippter Name
    kind: String,
    picked: String,
    naming: bool,
    name: String,
}

impl Presets {
    /// eingelesene Liste prüfen (die Datei kann von Hand geändert sein)
    pub fn load(text: Option<String>) -> Self {
        let mut p = Presets::default();
        let Some(v) = text.and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return p };
        for (kind, list) in v.as_object().into_iter().flatten() {
            let mut out: Vec<(String, String)> = Vec::new();
            for e in list.as_array().into_iter().flatten() {
                let (Some(n), Some(vals)) = (e["name"].as_str(), e["values"].as_str()) else { continue };
                let n = clean_name(n);
                if n.is_empty() || vals.len() > MAX_VALUES || out.iter().any(|(m, _)| m.to_lowercase() == n.to_lowercase()) {
                    continue;
                }
                out.push((n, vals.to_string()));
            }
            out.truncate(MAX_PRESETS);
            if !out.is_empty() {
                p.all.insert(kind.chars().take(60).collect(), out);
            }
        }
        p
    }

    pub fn to_text(&self) -> String {
        let m: Map<String, Value> = self.all.iter().map(|(k, l)| (k.clone(), Value::Array(l.iter().map(|(n, v)| json!({ "name": n, "values": v })).collect()))).collect();
        Value::Object(m).to_string()
    }

    pub fn list(&self, kind: &str) -> &[(String, String)] {
        self.all.get(kind).map(|l| l.as_slice()).unwrap_or(&[])
    }

    /// speichern; gleicher Name ersetzt. Ergebnis: der gespeicherte Name (None = leer oder Liste voll)
    pub fn add(&mut self, kind: &str, name: &str, values: String) -> Option<String> {
        let n = clean_name(name);
        if n.is_empty() || values.len() > MAX_VALUES {
            return None;
        }
        let low = n.to_lowercase();
        let mut rest: Vec<(String, String)> = self.list(kind).iter().filter(|(m, _)| m.to_lowercase() != low).cloned().collect();
        if rest.len() >= MAX_PRESETS {
            return None;
        }
        rest.push((n.clone(), values));
        // localeCompare der App: hier Groß/klein egal, bei Gleichstand nach dem Text
        rest.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()).then_with(|| a.0.cmp(&b.0)));
        self.all.insert(kind.to_string(), rest);
        Some(n)
    }

    pub fn remove(&mut self, kind: &str, name: &str) {
        if let Some(l) = self.all.get_mut(kind) {
            l.retain(|(n, _)| n != name);
            if l.is_empty() {
                self.all.remove(kind);
            }
        }
    }

    /// Leiste unten links. `current` = gespeicherte Werte des Generators jetzt.
    /// Ergebnis: (Werte zum Übernehmen, Liste geändert)
    pub fn bar(&mut self, ui: &mut egui::Ui, tx: &Texts, kind: &str, current: &str) -> (Option<String>, bool) {
        if self.kind != kind {
            self.kind = kind.to_string();
            self.picked.clear();
            self.naming = false;
            self.name.clear();
        }
        let (mut apply, mut changed) = (None, false);
        let list = self.list(kind).to_vec();
        if !list.is_empty() {
            let shown = if self.picked.is_empty() { tx.t("gen.preset.pick") } else { self.picked.clone() };
            let mut chosen = None;
            egui::ComboBox::from_id_salt(("gen-preset", kind)).selected_text(shown).width(150.0).show_ui(ui, |ui| {
                for (n, v) in &list {
                    if ui.selectable_label(self.picked == *n, n.as_str()).clicked() {
                        chosen = Some((n.clone(), v.clone()));
                    }
                }
            });
            if let Some((n, v)) = chosen {
                self.picked = n;
                apply = Some(v);
            }
        }
        let mut store = false;
        if self.naming {
            let r = ui.add(egui::TextEdit::singleline(&mut self.name).hint_text(tx.t("gen.preset.name")).char_limit(MAX_NAME).desired_width(120.0));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                store = true;
            }
            // Esc schließt nur das Namensfeld, nicht das Fenster
            if r.has_focus() || r.lost_focus() {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                    self.naming = false;
                }
            }
        }
        if ui.button(tx.t("gen.preset.save")).clicked() {
            if self.naming {
                store = true;
            } else {
                self.naming = true;
                self.name = self.picked.clone();
            }
        }
        if store {
            if let Some(n) = self.add(kind, &self.name.clone(), current.to_string()) {
                self.picked = n;
                changed = true;
            }
            self.naming = false;
            self.name.clear();
        }
        if !self.picked.is_empty() && ui.button("✕").on_hover_text(tx.t("gen.preset.delete")).clicked() {
            let n = std::mem::take(&mut self.picked);
            self.remove(kind, &n);
            changed = true;
        }
        (apply, changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleaned_replaced_sorted_and_limited() {
        let mut p = Presets::default();
        assert_eq!(clean_name("  Kiste \t  groß\n "), "Kiste groß");
        assert_eq!(clean_name(&"x".repeat(50)).len(), 40);
        assert_eq!(p.add("vent", "   ", "{}".into()), None);
        assert_eq!(p.add("vent", "b  klein", r#"{"w":1}"#.into()).as_deref(), Some("b klein"));
        p.add("vent", "Apfel", r#"{"w":2}"#.into());
        // gleicher Name, andere Schreibweise: ersetzt
        p.add("vent", "B KLEIN", r#"{"w":3}"#.into());
        assert_eq!(p.list("vent"), &[("Apfel".to_string(), r#"{"w":2}"#.to_string()), ("B KLEIN".to_string(), r#"{"w":3}"#.to_string())]);
        assert!(p.list("boxgen").is_empty());
        for i in 0..40 {
            p.add("boxgen", &format!("n{i:02}"), "{}".into());
        }
        assert_eq!(p.list("boxgen").len(), 30);
        // voll: neuer Name geht nicht, vorhandener wird ersetzt
        assert_eq!(p.add("boxgen", "neu", "{}".into()), None);
        assert!(p.add("boxgen", "n05", "{\"a\":1}".into()).is_some());
        p.remove("vent", "Apfel");
        assert_eq!(p.list("vent").len(), 1);
        // gespeichert und gelesen = gleich; kaputte Einträge fallen weg
        let q = Presets::load(Some(p.to_text()));
        assert_eq!(q.to_text(), p.to_text());
        let bad = Presets::load(Some(r#"{"vent":[{"name":"  a  b ","values":"{}"},{"name":"A B","values":"{}"},{"name":"","values":"{}"},{"name":"x","values":5},7],"shelf":3}"#.into()));
        assert_eq!(bad.list("vent"), &[("a b".to_string(), "{}".to_string())]);
        assert!(Presets::load(Some("kaputt".into())).all.is_empty());
    }

    /// die Leiste ohne Bildschirm: speichern, wählen (Werte kommen zurück), löschen
    #[test]
    fn the_bar_saves_picks_and_deletes() {
        let tx = Texts::new("en");
        let ctx = egui::Context::default();
        let mut p = Presets::default();
        let run = |p: &mut Presets| {
            let mut r = (None, false);
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(800.0, 600.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| r = p.bar(ui, &tx, "vent", r#"{"w":9}"#));
            r
        };
        assert_eq!(run(&mut p), (None, false));
        p.add("vent", "Klein", r#"{"w":1}"#.into());
        p.picked = "Klein".into();
        assert_eq!(run(&mut p), (None, false));
        // anderer Generator: Auswahl leer
        let input = egui::RawInput::default();
        let _ = ctx.run_ui(input, |ui| { p.bar(ui, &tx, "shelf", "{}"); });
        assert!(p.picked.is_empty() && p.kind == "shelf");
    }
}
