//! SEITE „PROGRAMM“ IM REITER „EINRICHTEN“ – die Einstellungen des Programms an einer Stelle.
//!
//! Die App hat dafür keine eigene Seite: Sprache (oben rechts, `cnc_craft_language`), Einheit (oben rechts und
//! „Arbeitsfläche“, `cnc_craft_unit`), Hell/Dunkel (`cnc_craft_theme`), Verlaufsleiste (×, `cnc_craft_hist_bar`),
//! Rasterfang (Werkzeugleiste, `cnc_craft_editor_options`), Startseite, Updates, Verbinden (Bett lesen, Referenzfahrt),
//! Nullpunkt und gewählte Maschine (rechte Seite, `cnc_craft_machine_profile_<art>`) stehen dort verstreut. Hier stehen
//! sie zusammen, mit denselben Schlüsseln und Werten; gespeichert wird nur in der Datei des Probestücks (natstore.rs)
//! und beim Start über Settings::load wieder gelesen. Einheit (unitfld.rs), hell/dunkel (lighttheme.rs) und die
//! Startseite (startpage.rs) gehen, ebenso Bett lesen / Referenzfahrt beim Verbinden (connauto.rs). Updates bleiben
//! absichtlich grau (nat.prog.noUpdates): das Probestück installiert nie etwas.
//! Die $$-Werte der Steuerung gehören nicht hierher (Firmware der Maschine).
use crate::machprof::{self, ORIGINS};
use crate::rpanel::{jn, store_keys};
use crate::settings::Settings;
use crate::texts::{Texts, LANGS};
use crate::theme::{self, W};
use crate::theme::{MUTED, TEXT};
use crate::App;
use eframe::egui::{self, vec2, Rect, RichText, UiBuilder};
use serde_json::{json, Map, Value};

pub const KEY_LANG: &str = "cnc_craft_language";
pub const KEY_HIST: &str = "cnc_craft_hist_bar";
pub const KEY_EDITOR: &str = "cnc_craft_editor_options";

/// Sprache beim Start: gespeichert (Probestück über App), sonst None
pub fn start_lang() -> Option<String> {
    Settings::load().get(KEY_LANG).filter(|l| LANGS.iter().any(|(c, _)| c == l))
}

/// Rasterfang aus den Editor-Einstellungen (Standard aus, 1 mm – options in editorState.ts)
pub fn grid_of(st: &Settings) -> (bool, f64) {
    let o = st.json(KEY_EDITOR).unwrap_or(Value::Null);
    let on = o.get("snapGrid").and_then(Value::as_bool).unwrap_or(false);
    let step = o.get("gridStep").and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1.0);
    (on, step)
}
/// Verlaufsleiste: an, außer „0“ (histbar.rs)
pub fn hist_of(st: &Settings) -> bool {
    st.get(KEY_HIST).is_none_or(|v| v != "0")
}
/// Editor-Einstellungen mit neuem Rasterfang (andere Felder bleiben, wie Object.assign + saveOptions)
pub fn editor_text(st: &Settings, on: bool, step: f64) -> String {
    let mut o = match st.json(KEY_EDITOR) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    o.insert("snapGrid".into(), json!(on));
    o.insert("gridStep".into(), jn(step));
    Value::Object(o).to_string()
}

impl App {
    /// Beim Start: Rasterfang und Verlaufsleiste wie gespeichert
    pub fn prog_load(&mut self) {
        let st = Settings::load();
        let (on, step) = grid_of(&st);
        self.st.snap_grid = on;
        self.st.grid_step = step;
        self.st.hist_shown = hist_of(&st);
        self.mset.grid = Some((on, step));
        self.mset.hist = Some(self.st.hist_shown);
    }

    /// Sprache gewechselt (oben rechts oder hier): merken
    pub fn store_lang(&mut self) {
        let l = self.tx.lang.clone();
        store_keys(self, &[(KEY_LANG, l)]);
    }

    /// Jedes Bild: Änderungen an Rasterfang (Werkzeugleiste) und Verlaufsleiste merken – erst wenn die Maus los ist
    pub(crate) fn prog_frame(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let g = (self.st.snap_grid, self.st.grid_step);
        if self.mset.grid.is_some_and(|x| x != g) {
            self.mset.grid = Some(g);
            let t = editor_text(&Settings::load(), g.0, g.1);
            store_keys(self, &[(KEY_EDITOR, t)]);
        }
        let h = self.st.hist_shown;
        if self.mset.hist.is_some_and(|x| x != h) {
            self.mset.hist = Some(h);
            store_keys(self, &[(KEY_HIST, if h { "1" } else { "0" }.into())]);
        }
    }

    /// Die Seite
    pub fn prog_page(&mut self, ui: &mut egui::Ui, r: Rect) {
        // liegt auf der Karte der Seite (pagelook::page_card in setuptab.rs) – kein eigener Kasten mehr
        let inner = r;
        let mut open_wiz = false;
        let mut origin = None;
        let mut lang = None;
        let mut unit = None;
        let mut light = self.a2.light;
        let mut at_start = Settings::load().get(crate::startpage::START_KEY).as_deref() != Some("0");
        let start_was = at_start;
        let mut auto = crate::connauto::load(&Settings::load());
        let auto_was = auto;
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
            egui::ScrollArea::vertical().id_salt("prog-page").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(inner.width().min(720.0));
                let tx = &self.tx;
                crate::pagelook::h2(ui, &mut self.icons, Some("sliders"), &tx.t("nat.prog.tab"));
                ui.add_space(8.0);
                crate::pagelook::box_note(ui, crate::pagelook::Note::Warn, &tx.t("nat.prog.note"));
                ui.add_space(10.0);
                h3(ui, &tx.t("nat.prog.app"));
                let lw = 230.0;
                // Sprache
                row(ui, &tx.t("nat.lang"), "", lw, |ui| {
                    let mut l = tx.lang.clone();
                    let shown = LANGS.iter().find(|x| x.0 == l).map(|x| x.1).unwrap_or("English");
                    egui::ComboBox::from_id_salt("prog-lang").selected_text(shown).width(170.0).show_ui(ui, |ui| {
                        for (c, name) in LANGS {
                            ui.selectable_value(&mut l, c.to_string(), name);
                        }
                    });
                    if l != tx.lang {
                        lang = Some(l);
                    }
                });
                // Einheit (nur Anzeige und Eingabe), hell/dunkel
                row(ui, &tx.t("unit.select"), &tx.t("unit.selectTip"), lw, |ui| {
                    let mut inch = crate::unitfld::inch();
                    egui::ComboBox::from_id_salt("prog-unit").selected_text(tx.t(if inch { "unit.in" } else { "unit.mm" })).width(170.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut inch, false, tx.t("unit.mm"));
                        ui.selectable_value(&mut inch, true, tx.t("unit.in"));
                    });
                    if inch != crate::unitfld::inch() {
                        unit = Some(inch);
                    }
                });
                row(ui, &tx.t("theme.tip"), "", lw, |ui| {
                    ui.checkbox(&mut light, "");
                });
                // Verlaufsleiste, Rasterfang
                row(ui, &tx.t("nat.prog.hist"), &tx.t("hist.bar"), lw, |ui| {
                    ui.checkbox(&mut self.st.hist_shown, "");
                });
                row(ui, &tx.t("nat.prog.grid"), &tx.t("tip.snapGrid"), lw, |ui| {
                    ui.checkbox(&mut self.st.snap_grid, "");
                });
                row(ui, &tx.t("nat.prog.gridStep"), &tx.t("tip.snapGrid"), lw, |ui| {
                    crate::unitfld::drag_len(ui, &mut self.st.grid_step, 0.1, 500.0, 0.1, 2, crate::unitfld::Kind::Mm, true);
                });
                row(ui, &tx.t("start.atStart"), "", lw, |ui| {
                    ui.checkbox(&mut at_start, "");
                });
                // Updates: absichtlich grau – das Probestück installiert nie etwas (nur die App aktualisiert sich)
                greyed(ui, tx, &tx.t("upd.auto"), lw);
                greyed(ui, tx, &tx.t("upd.betas"), lw);
                // beim Verbinden (connauto.rs): Bett lesen, Referenzfahrt nur nach Rückfrage
                row(ui, &tx.t("conn.autoBed"), &tx.t("conn.autoBedTip"), lw, |ui| {
                    ui.checkbox(&mut auto.0, "").on_hover_text(tx.t("conn.autoBedTip"));
                });
                row(ui, &tx.t("conn.autoHome"), &tx.t("conn.autoHomeTip"), lw, |ui| {
                    ui.checkbox(&mut auto.1, "").on_hover_text(tx.t("conn.autoHomeTip"));
                });

                ui.add_space(14.0);
                h3(ui, &tx.t("nat.prog.machine"));
                let saved = self.mset.saved.clone();
                ui.label(RichText::new(machprof::line(tx, saved.as_ref())).color(TEXT));
                ui.add_space(4.0);
                if ui.button(tx.t("mw.open")).on_hover_text(tx.t("mw.openTip")).clicked() {
                    open_wiz = true;
                }
                ui.add_space(8.0);
                row(ui, &tx.t("rp.origin"), "", lw, |ui| {
                    let cur = saved.as_ref().and_then(|s| s.get("origin")).and_then(Value::as_str).unwrap_or("bottom-left").to_string();
                    ui.add_enabled_ui(saved.is_some(), |ui| {
                        ui.vertical(|ui| {
                            for o in ORIGINS {
                                if ui.radio(cur == o, tx.t(machprof::origin_key(o))).clicked() && cur != o {
                                    origin = Some(o);
                                }
                            }
                        });
                    })
                    .response
                    .on_disabled_hover_text(tx.t("mw.none"));
                });
                ui.add_space(8.0);
                ui.label(RichText::new(tx.t("nat.setup.hwTip")).color(MUTED).font(theme::font(9.4, W::Regular)));
            });
        });
        if let Some(l) = lang {
            self.tx = Texts::new(&l);
            self.store_lang();
        }
        if let Some(u) = unit {
            self.unit_choose(u);
        }
        if light != self.a2.light {
            self.toggle_theme();
        }
        if at_start != start_was {
            store_keys(self, &[(crate::startpage::START_KEY, if at_start { "1" } else { "0" }.into())]);
        }
        if auto != auto_was {
            store_keys(self, &[(crate::connauto::AUTO_KEY, crate::connauto::stored(auto.0, auto.1))]);
        }
        if let Some(o) = origin {
            self.mw_set_origin(o);
        }
        if open_wiz {
            self.mw_open(false);
        }
    }
}

/// Abschnitt wie .sp-card h3 (0,92 rem fett) mit Linie darüber
fn h3(ui: &mut egui::Ui, s: &str) {
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);
    ui.label(RichText::new(s).font(theme::font(12.0, W::Bold)).color(TEXT));
    ui.add_space(6.0);
}
/// Zeile wie .te-row der App: Text links (0,82 rem), Feld dahinter
fn row(ui: &mut egui::Ui, text: &str, tip: &str, w: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let r = ui
            .allocate_ui_with_layout(vec2(w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_size(vec2(w, 24.0));
                ui.add(egui::Label::new(RichText::new(text).color(TEXT).font(theme::font(10.66, W::Regular))).truncate())
            })
            .inner;
        if !tip.is_empty() {
            r.on_hover_text(tip);
        }
        add(ui);
    });
}
fn greyed(ui: &mut egui::Ui, tx: &Texts, text: &str, w: f32) {
    row(ui, text, "", w, |ui| {
        let mut off = false;
        ui.add_enabled(false, egui::Checkbox::new(&mut off, "")).on_disabled_hover_text(tx.t("nat.prog.noUpdates"));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn st(pairs: &[(&str, &str)]) -> Settings {
        Settings::from_map(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>())
    }

    #[test]
    fn program_values_like_the_app() {
        assert_eq!(grid_of(&st(&[])), (false, 1.0));
        assert!(hist_of(&st(&[])) && !hist_of(&st(&[(KEY_HIST, "0")])) && hist_of(&st(&[(KEY_HIST, "1")])));
        let s = st(&[(KEY_EDITOR, r#"{"snapObjects":false,"gridStep":5,"snapGrid":true,"polygonSides":8}"#)]);
        assert_eq!(grid_of(&s), (true, 5.0));
        // andere Felder bleiben, Reihenfolge wie vorher
        assert_eq!(editor_text(&s, false, 2.5), r#"{"snapObjects":false,"gridStep":2.5,"snapGrid":false,"polygonSides":8}"#);
        assert_eq!(editor_text(&st(&[(KEY_EDITOR, "x")]), true, 1.0), r#"{"snapGrid":true,"gridStep":1}"#);
    }

    #[test]
    fn page_texts_exist_in_every_language() {
        for (l, _) in LANGS {
            let tx = Texts::new(l);
            for k in ["nat.lang", "unit.select", "unit.selectTip", "unit.mm", "theme.tip", "hist.bar", "tip.snapGrid", "start.atStart", "upd.auto", "upd.betas", "conn.autoBed", "conn.autoHome", "nat.prog.noUpdates", "rp.origin", "mw.open", "mw.openTip"] {
                assert!(tx.has(k), "{l}: {k}");
            }
        }
    }
}
