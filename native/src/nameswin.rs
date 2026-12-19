//! MASSNAMEN im Probestück (Extras → „Maßnamen“) – Liste, Hinzufügen, Ändern, Löschen wie open_names in
//! src-ui/calcfld.rs (dort Rust, hier dieselben Schritte). Gerechnet wird mit calc.rs aus der App (unverändert
//! eingebunden). Gespeichert wird im Probestück (trial-settings.json), Schlüssel wie in der App.
use crate::calc;
use crate::livevars::{self, Vars};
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

/// Was das Fenster am Projekt ändern will: neue Liste der Variablen, gelöschter Name
pub struct VarsChange {
    pub list: Vec<livevars::Var>,
    pub gone: Option<String>,
}

pub struct NamesWin {
    /// Felder der Projekt-Variablen, solange sie bearbeitet werden
    vedit: BTreeMap<String, String>,
    vname: String,
    vexpr: String,
    /// Meldung und der Name, zu dem sie gehört (leer = neue Variable)
    vmsg: Option<(String, String)>,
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
        NamesWin { vedit: BTreeMap::new(), vname: String::new(), vexpr: String::new(), vmsg: None, list, edit, name: String::new(), value: String::new(), msg: String::new() }
    }

    /// Variablen des Projekts: Name = Rechnung, Wert, wie oft benutzt
    fn vars_ui(&mut self, ui: &mut egui::Ui, tx: &Texts, vars: &Vars, uses: &dyn Fn(&str) -> usize) -> Option<VarsChange> {
        let mut out = None;
        ui.label(RichText::new(tx.t("nat.var.project")).font(theme::font(11.0, theme::W::Bold)));
        ui.add(egui::Label::new(RichText::new(tx.t("nat.var.hint")).color(theme::MUTED)).wrap());
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt("vars-scroll").max_height(240.0).show(ui, |ui| {
            egui::Grid::new("vars-grid").num_columns(5).spacing([10.0, 4.0]).show(ui, |ui| {
                for v in &vars.list {
                    ui.label(&v.name);
                    let id = egui::Id::unique(("var-expr", v.name.as_str()));
                    let mut buf = if livevars::editing(ui, id) { self.vedit.get(&v.name).cloned().unwrap_or_default() } else { v.expr.clone() };
                    let r = ui.add(egui::TextEdit::singleline(&mut buf).id(id).char_limit(200).desired_width(170.0).min_size(egui::vec2(190.0, 0.0)));
                    livevars::note_editing(ui, id, &r);
                    if r.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) && buf.trim() != v.expr {
                        match livevars::put_var(&vars.list, &v.name, &buf) {
                            Ok(list) => {
                                self.vmsg = None;
                                out = Some(VarsChange { list, gone: None });
                            }
                            Err(e) => self.vmsg = Some((v.name.clone(), format!("{}: {}", v.name, e.text(tx)))),
                        }
                    }
                    self.vedit.insert(v.name.clone(), buf);
                    match vars.value(&v.name) {
                        Some(Ok(x)) => ui.label(format!("= {}", calc::field_text(*x))),
                        Some(Err(e)) => ui.label(RichText::new("!").strong().color(theme::DANGER)).on_hover_text(e.text(tx)),
                        None => ui.label(""),
                    };
                    let n = uses(&v.name);
                    ui.label(RichText::new(if n > 0 { tx.tv("nat.var.used", &[("n", n.to_string())]) } else { String::new() }).color(theme::MUTED));
                    let tip = tx.t(if n > 0 { "nat.var.removeUsed" } else { "calc.remove" });
                    if ui.button("×").on_hover_text(tip).clicked() {
                        let list = vars.list.iter().filter(|q| q.name != v.name).cloned().collect();
                        out = Some(VarsChange { list, gone: Some(v.name.clone()) });
                    }
                    ui.end_row();
                }
            });
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.vname).char_limit(24).hint_text(tx.t("nat.var.name")).desired_width(120.0));
            ui.label("=");
            let r = ui.add(egui::TextEdit::singleline(&mut self.vexpr).char_limit(200).hint_text(tx.t("nat.var.expr")).desired_width(170.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button(format!("+ {}", tx.t("calc.add"))).clicked() || enter {
                match new_var(&vars.list, &self.vname, &self.vexpr, tx) {
                    Ok(list) => {
                        self.vname.clear();
                        self.vexpr.clear();
                        self.vmsg = None;
                        out = Some(VarsChange { list, gone: None });
                    }
                    Err(m) => self.vmsg = Some((String::new(), m)),
                }
            }
        });
        if let Some((_, m)) = &self.vmsg {
            ui.add(egui::Label::new(RichText::new(m).color(theme::WARNING)).wrap());
        }
        out
    }

    /// (offen, geänderte Maßnamen zum Speichern, Änderung an den Variablen des Projekts)
    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts, vars: &Vars, uses: &dyn Fn(&str) -> usize) -> (bool, bool, Option<VarsChange>) {
        let (mut open, mut close, mut changed) = (true, false, false);
        let mut vch = None;
        crate::theme::window(tx.t("calc.names")).id(egui::Id::unique("dim-names")).open(&mut open).collapsible(false).resizable(false).default_width(500.0).show(ctx, |ui| {
            vch = self.vars_ui(ui, tx, vars, uses);
            ui.add_space(6.0);
            ui.separator();
            ui.label(RichText::new(tx.t("nat.var.all")).font(theme::font(11.0, theme::W::Bold)));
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
                        if ui.button("×").on_hover_text(tx.t("calc.remove")).clicked() {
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
            if crate::pagelook::footer(ui, &tx.t("dlg.close"), "", false, |_| {}).0 {
                close = true;
            }
        });
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        (open, changed, vch)
    }
}

/// Neue Variable prüfen: gültiger Name, noch frei, lässt sich ausrechnen
fn new_var(list: &[livevars::Var], name: &str, expr: &str, tx: &Texts) -> Result<Vec<livevars::Var>, String> {
    let n = name.trim().to_lowercase();
    if !calc::name_ok(&n) {
        return Err(tx.t("calc.badName"));
    }
    if list.iter().any(|v| v.name == n) {
        return Err(tx.tv("nat.var.exists", &[("n", n)]));
    }
    if list.len() >= livevars::MAX_VARS {
        return Err(tx.t("calc.full"));
    }
    livevars::put_var(list, &n, expr).map_err(|e| e.text(tx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_variables_are_checked() {
        let tx = Texts::new("en");
        let l = new_var(&[], " Breite ", "=100", &tx).unwrap();
        assert_eq!((l[0].name.as_str(), l[0].expr.as_str()), ("breite", "100"));
        assert_eq!(new_var(&l, "breite", "5", &tx), Err(tx.tv("nat.var.exists", &[("n", "breite".into())])));
        assert_eq!(new_var(&l, "2x", "5", &tx), Err(tx.t("calc.badName")));
        assert_eq!(new_var(&l, "x1", "x1+1", &tx), Err(tx.t("nat.var.circle")));
        assert_eq!(new_var(&l, "x1", "breite/2", &tx).unwrap().len(), 2);
    }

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
            for k in ["nat.var.circle", "nat.var.dep", "nat.var.range", "nat.var.released", "nat.var.once", "nat.var.cannot", "nat.var.project", "nat.var.hint", "nat.var.all", "nat.var.name", "nat.var.expr", "nat.var.used", "nat.var.removeUsed", "nat.var.exists", "calc.names", "calc.namesHint", "calc.remove", "calc.name", "calc.value", "calc.add", "calc.badName", "calc.full", "calc.syntax", "calc.math", "calc.unknown"] {
                assert!(t.has(k), "{l}: {k}");
            }
        }
    }
}
