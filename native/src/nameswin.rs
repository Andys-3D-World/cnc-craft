//! MASSNAMEN im Probestück (Extras → „Maßnamen“) – Liste, Hinzufügen, Ändern, Löschen wie open_names in
//! src-ui/calcfld.rs (dort Rust, hier dieselben Schritte). Gerechnet wird mit calc.rs aus der App (unverändert
//! eingebunden). Gespeichert wird im Probestück (trial-settings.json), Schlüssel wie in der App.
use crate::calc;
use crate::texts::Texts;
use crate::theme;
use eframe::egui::{self, RichText};
use std::collections::BTreeMap;

pub const KEY: &str = "cnc_craft_names";
const MAX_NAMES: usize = 100;

/// gespeicherte Namen, geprüft (names() in calcfld.rs)
pub fn parse(raw: &str) -> BTreeMap<String, f64> {
    let m: serde_json::Map<String, serde_json::Value> = serde_json::from_str(raw).unwrap_or_default();
    m.into_iter().filter_map(|(k, v)| Some((k, v.as_f64()?))).filter(|(k, _)| calc::name_ok(k)).take(MAX_NAMES).collect()
}
pub fn text(m: &BTreeMap<String, f64>) -> String {
    serde_json::to_string(m).unwrap_or_else(|_| "{}".into())
}
/// remember(): voll = false
pub fn remember(m: &mut BTreeMap<String, f64>, name: &str, v: f64) -> bool {
    if m.len() >= MAX_NAMES && !m.contains_key(name) {
        return false;
    }
    m.insert(name.to_string(), v);
    true
}
fn why(e: &calc::Err, tx: &Texts) -> String {
    match e {
        calc::Err::Unknown(n) => tx.tv("calc.unknown", &[("n", n.clone())]),
        calc::Err::Math => tx.t("calc.math"),
        calc::Err::Syntax => tx.t("calc.syntax"),
    }
}
/// „+ Hinzufügen“ (add in open_names): Ok = gemerkt, Err = Meldung
pub fn add(m: &mut BTreeMap<String, f64>, name: &str, value: &str, tx: &Texts) -> Result<(), String> {
    let n = name.trim().to_lowercase();
    if !calc::name_ok(&n) {
        return Err(tx.t("calc.badName"));
    }
    let look = m.clone();
    match calc::field(value, &|k| look.get(k).copied()) {
        Ok((None, v)) => {
            if remember(m, &n, v) {
                Ok(())
            } else {
                Err(tx.t("calc.full"))
            }
        }
        Ok(_) => Err(tx.t("calc.syntax")),
        Err(e) => Err(why(&e, tx)),
    }
}

pub struct NamesWin {
    pub list: BTreeMap<String, f64>,
    edit: BTreeMap<String, String>,
    name: String,
    value: String,
    msg: String,
}

impl NamesWin {
    pub fn new(raw: Option<&str>) -> Self {
        let list = parse(raw.unwrap_or(""));
        let edit = list.iter().map(|(k, v)| (k.clone(), calc::field_text(*v))).collect();
        NamesWin { list, edit, name: String::new(), value: String::new(), msg: String::new() }
    }

    /// (offen, geänderte Liste zum Speichern)
    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> (bool, bool) {
        let (mut open, mut close, mut changed) = (true, false, false);
        crate::theme::window(tx.t("calc.names")).id(egui::Id::unique("dim-names")).open(&mut open).collapsible(false).resizable(false).default_width(440.0).show(ctx, |ui| {
            ui.add(egui::Label::new(RichText::new(tx.t("calc.namesHint")).color(theme::MUTED)).wrap());
            ui.add_space(4.0);
            let mut remove = None;
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                egui::Grid::new("names-grid").num_columns(3).spacing([10.0, 4.0]).show(ui, |ui| {
                    let keys: Vec<String> = self.list.keys().cloned().collect();
                    for k in keys {
                        ui.label(&k);
                        let e = self.edit.entry(k.clone()).or_default();
                        let r = ui.add(egui::TextEdit::singleline(e).desired_width(110.0));
                        // wie „change“ am Zahlenfeld: beim Verlassen übernehmen, wenn es eine Zahl ist
                        if r.lost_focus() {
                            if let Some(v) = crate::calcnum::work(e, &self.list).filter(|w| w.0.is_none()).map(|w| w.1) {
                                *e = crate::calc::field_text(v);
                                if remember(&mut self.list, &k, v) {
                                    changed = true;
                                }
                            }
                        }
                        if ui.button("✕").on_hover_text(tx.t("calc.remove")).clicked() {
                            remove = Some(k.clone());
                        }
                        ui.end_row();
                    }
                });
            });
            if let Some(k) = remove {
                self.list.remove(&k);
                self.edit.remove(&k);
                changed = true;
            }
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.name).char_limit(24).hint_text(tx.t("calc.name")).desired_width(120.0));
                ui.label("=");
                let r = ui.add(egui::TextEdit::singleline(&mut self.value).char_limit(60).hint_text(tx.t("calc.value")).desired_width(140.0));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button(format!("+ {}", tx.t("calc.add"))).clicked() || enter {
                    match add(&mut self.list, &self.name, &self.value, tx) {
                        Ok(()) => {
                            self.edit = self.list.iter().map(|(k, v)| (k.clone(), calc::field_text(*v))).collect();
                            self.name.clear();
                            self.value.clear();
                            self.msg.clear();
                            changed = true;
                        }
                        Err(m) => self.msg = m,
                    }
                }
            });
            if !self.msg.is_empty() {
                ui.label(RichText::new(&self.msg).color(theme::WARNING));
            }
            ui.separator();
            if ui.button(tx.t("dlg.close")).clicked() {
                close = true;
            }
        });
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        (open, changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_like_the_app() {
        let tx = Texts::new("en");
        // fremde Datei: nur gültige Namen mit Zahlen
        let mut m = parse(r#"{"dicke": 3, "1x": 4, "b": "x", "breite": 12.5}"#);
        assert_eq!(text(&m), r#"{"breite":12.5,"dicke":3.0}"#);
        assert!(add(&mut m, " Höhe ", "dicke*2", &tx).is_ok());
        assert_eq!(m.get("höhe"), Some(&6.0));
        assert_eq!(add(&mut m, "9a", "1", &tx), Err(tx.t("calc.badName")));
        assert_eq!(add(&mut m, "x", "a=2", &tx), Err(tx.t("calc.syntax")));
        assert_eq!(add(&mut m, "x", "nope+1", &tx), Err(tx.tv("calc.unknown", &[("n", "nope".into())])));
        assert_eq!(parse("kaputt"), BTreeMap::new());
        let mut full: BTreeMap<String, f64> = (0..100).map(|i| (format!("n{i}"), i as f64)).collect();
        assert_eq!(add(&mut full, "neu", "1", &tx), Err(tx.t("calc.full")));
        assert!(add(&mut full, "n5", "7", &tx).is_ok());
        for l in ["de", "en", "fr", "es", "it", "nl", "pl"] {
            let t = Texts::new(l);
            for k in ["calc.names", "calc.namesHint", "calc.remove", "calc.name", "calc.value", "calc.add", "calc.badName", "calc.full", "calc.syntax", "calc.math", "calc.unknown"] {
                assert!(t.has(k), "{l}: {k}");
            }
        }
    }
}
