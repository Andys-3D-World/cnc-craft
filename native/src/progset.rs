//! SEITE „PROGRAMM“ IM REITER „EINRICHTEN“ – die Einstellungen des Programms an einer Stelle.
//!
//! Die App hat dafür keine eigene Seite: Sprache (oben rechts, `cnc_craft_language`), Einheit (oben rechts und
//! „Arbeitsfläche“, `cnc_craft_unit`), Hell/Dunkel (`cnc_craft_theme`), Verlaufsleiste (×, `cnc_craft_hist_bar`),
//! Rasterfang (Werkzeugleiste, `cnc_craft_editor_options`), Startseite, Updates, Verbinden (Bett lesen, Referenzfahrt),
//! Nullpunkt und gewählte Maschine (rechte Seite, `cnc_craft_machine_profile_<art>`) stehen dort verstreut. Hier stehen
//! sie zusammen, mit denselben Schlüsseln und Werten; gespeichert wird nur in der Datei des Probestücks (natstore.rs)
//! und beim Start über Settings::load wieder gelesen. Einheit (unitfld.rs), hell/dunkel (lighttheme.rs) und die
//! Startseite (startpage.rs) gehen, ebenso Bett lesen / Referenzfahrt beim Verbinden (connauto.rs). Updates:
//! updater.rs (nur suchen und melden; installiert wird erst auf Klick).
//! Die $$-Werte der Steuerung gehören nicht hierher (Firmware der Maschine).
use crate::machprof::{self, ORIGINS};
use crate::rpanel::{jn, store_keys};
use crate::settings::Settings;
use crate::theme::{self, W};
use crate::theme::TEXT;
use crate::App;
use eframe::egui::{self, vec2, RichText};
use serde_json::{json, Map, Value};

pub const KEY_LANG: &str = "cnc_craft_language";
pub const KEY_HIST: &str = "cnc_craft_hist_bar";
pub const KEY_EDITOR: &str = "cnc_craft_editor_options";

/// Sprache beim Start: gespeichert (Probestück über App), sonst None
pub fn start_lang() -> Option<String> {
    let st = Settings::load();
    crate::langpack::load(&st);
    st.get(KEY_LANG).filter(|l| crate::langpack::known(l))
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
        // der gerade offene Eintrag der Bibliothek: sein mitgelieferter Name zieht mit um (die Listen werden neu gelesen)
        self.lib.draft_lang(&l);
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
    pub fn prog_page(&mut self, ui: &mut egui::Ui) {
        // liegt auf der Karte der Seite (pagelook::scroll_card in setuptab.rs) – kein eigener Kasten mehr
        let mut open_wiz = false;
        let mut origin = None;
        let mut lang = None;
        let mut unit = None;
        let mut light = self.a2.light;
        let mut size = self.a2.ui_size;
        let mut at_start = Settings::load().get(crate::startpage::START_KEY).as_deref() != Some("0");
        let start_was = at_start;
        let mut auto = crate::connauto::load(&Settings::load());
        let auto_was = auto;
        let mut upd = crate::updater::prefs(&Settings::load());
        let upd_was = upd;
        let mut sys = crate::winsys::load(&Settings::load());
        let sys_was = sys;
        {
            let tx = &self.tx;
            use crate::pagelook::{self as look, section, set_row, toggle};
            look::h2(ui, &mut self.icons, Some("sliders"), &tx.t("nat.prog.tab"));
            ui.add_space(6.0);
            look::desc(ui, &tx.t("nat.prog.desc"));
            ui.add_space(14.0);
            // Aussehen: Sprache, Einheit (nur Anzeige und Eingabe), hell/dunkel
            section(ui, &mut self.icons, "palette", &tx.t("nat.prog.sec.look"), |ui| {
                set_row(ui, &tx.t("nat.lang"), "", 180.0, |ui| {
                    lang = crate::langpack::combo(ui, tx, "prog-lang", 170.0, None);
                });
                set_row(ui, &tx.t("unit.select"), &tx.t("unit.selectTip"), 180.0, |ui| {
                    let mut inch = crate::unitfld::inch();
                    crate::controls::combo("prog-unit").selected_text(tx.t(if inch { "unit.in" } else { "unit.mm" })).width(170.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut inch, false, tx.t("unit.mm"));
                        ui.selectable_value(&mut inch, true, tx.t("unit.in"));
                    });
                    if inch != crate::unitfld::inch() {
                        unit = Some(inch);
                    }
                });
                set_row(ui, &tx.t("nat.prog.size"), &tx.t("nat.prog.sizeHint"), 180.0, |ui| {
                    let name = |p: u32| if p == 0 { tx.t("nat.prog.sizeAuto") } else { format!("{p} %") };
                    crate::controls::combo("prog-size").selected_text(name(size)).width(170.0).show_ui(ui, |ui| {
                        for p in std::iter::once(0).chain(crate::uiscale::STEPS) {
                            ui.selectable_value(&mut size, p, name(p));
                        }
                    });
                });
                set_row(ui, &tx.t("nat.prog.light"), &tx.t("nat.prog.lightHint"), 40.0, |ui| toggle(ui, &mut light));
            });
            // Zeichnen: Verlaufsleiste, Rasterfang
            section(ui, &mut self.icons, "grid", &tx.t("nat.prog.sec.draw"), |ui| {
                set_row(ui, &tx.t("nat.prog.hist"), &tx.t("hist.bar"), 40.0, |ui| toggle(ui, &mut self.st.hist_shown));
                set_row(ui, &tx.t("nat.prog.grid"), &tx.t("tip.snapGrid"), 40.0, |ui| toggle(ui, &mut self.st.snap_grid));
                set_row(ui, &tx.t("nat.prog.gridStep"), "", 120.0, |ui| {
                    crate::unitfld::drag_len(ui, &mut self.st.grid_step, 0.1, 500.0, 0.1, 2, crate::unitfld::Kind::Mm, true);
                });
            });
            // Start und Updates (updater.rs): nur suchen und melden, installiert wird immer erst auf Klick
            section(ui, &mut self.icons, "rocket", &tx.t("nat.prog.sec.start"), |ui| {
                set_row(ui, &tx.t("start.atStart"), &tx.t("nat.prog.startHint"), 40.0, |ui| toggle(ui, &mut at_start));
                set_row(ui, &tx.t("upd.auto"), "", 40.0, |ui| toggle(ui, &mut upd.auto));
                set_row(ui, &tx.t("upd.betas"), "", 40.0, |ui| toggle(ui, &mut upd.betas));
                // nur Linux: Wayland oder X11 (winsys.rs)
                if crate::winsys::here() {
                    let name = |s: crate::winsys::Sys| if s == crate::winsys::Sys::Auto { tx.t("nat.prog.winAuto") } else { s.name().to_string() };
                    let hint = tx.tv("nat.prog.winSysHint", &[("name", crate::winsys::now().name().to_string())]);
                    set_row(ui, &tx.t("nat.prog.winSys"), &hint, 180.0, |ui| {
                        crate::controls::combo("prog-winsys").selected_text(name(sys)).width(170.0).show_ui(ui, |ui| {
                            for s in crate::winsys::ALL {
                                ui.selectable_value(&mut sys, s, name(s));
                            }
                        });
                    });
                }
            });
            // beim Verbinden (connauto.rs): Bett lesen, Referenzfahrt nur nach Rückfrage
            section(ui, &mut self.icons, "plug", &tx.t("nat.prog.sec.conn"), |ui| {
                set_row(ui, &tx.t("conn.autoBed"), &tx.t("conn.autoBedTip"), 40.0, |ui| toggle(ui, &mut auto.0));
                set_row(ui, &tx.t("conn.autoHome"), &tx.t("conn.autoHomeTip"), 40.0, |ui| toggle(ui, &mut auto.1));
            });
            // Maschine: gewählte Maschine, Nullpunkt als Ecke eines kleinen Betts
            let saved = self.mset.saved.clone();
            section(ui, &mut self.icons, "endmill", &tx.t("nat.prog.machine"), |ui| {
                set_row(ui, &machprof::line(tx, saved.as_ref()), "", 170.0, |ui| {
                    if look::button(ui, &tx.t("mw.open"), false, false, true).on_hover_text(tx.t("mw.openTip")).clicked() {
                        open_wiz = true;
                    }
                });
                let cur = saved.as_ref().and_then(|s| s.get("origin")).and_then(Value::as_str).unwrap_or("bottom-left").to_string();
                let hint = if saved.is_some() { tx.t("nat.prog.originHint") } else { tx.t("mw.none") };
                set_row(ui, &tx.t("rp.origin"), &hint, 200.0, |ui| {
                    origin = origin_pick(ui, tx, &cur, saved.is_some());
                    if saved.is_some() {
                        ui.add_space(4.0);
                        ui.label(RichText::new(tx.t(machprof::origin_key(&cur))).color(TEXT).font(theme::font(11.0, W::Semi)));
                    }
                });
            });
        }
        // Zugriff für Claude auf den Entwurf, ab Werk aus (mcp.rs)
        self.mcp_section(ui);
        if let Some(l) = lang {
            self.lang_pick(l);
        }
        if let Some(u) = unit {
            self.unit_choose(u);
        }
        if size != self.a2.ui_size {
            self.ui_size_set(size);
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
        if upd.auto != upd_was.auto {
            crate::updater::save_pref("auto", upd.auto.into());
        }
        if sys != sys_was {
            store_keys(self, &[(crate::winsys::KEY, sys.id().into())]);
        }
        if upd.betas != upd_was.betas {
            crate::updater::save_pref("betas", upd.betas.into());
        }
        if let Some(o) = origin {
            self.mw_set_origin(o);
        }
        if open_wiz {
            self.mw_open(false);
        }
    }
}

/// Nullpunkt wählen: kleines Bett mit vier Ecken, die gewählte in Akzentfarbe (ORIGINS in machprof.rs)
fn origin_pick(ui: &mut egui::Ui, tx: &crate::texts::Texts, cur: &str, enabled: bool) -> Option<&'static str> {
    let (r, _) = ui.allocate_exact_size(vec2(84.0, 54.0), egui::Sense::hover());
    let p = ui.painter().clone();
    let a = if enabled { 1.0 } else { 0.4 };
    let bed = r.shrink(9.0);
    p.rect_filled(bed, 4, theme::BG_PANEL2.gamma_multiply(a));
    p.rect_stroke(bed, 4, egui::Stroke::new(1.0, theme::BORDER.gamma_multiply(a)), egui::StrokeKind::Inside);
    let mut pick = None;
    for o in ORIGINS {
        let c = match o {
            "bottom-left" => bed.left_bottom(),
            "bottom-right" => bed.right_bottom(),
            "top-left" => bed.left_top(),
            _ => bed.right_top(),
        };
        let name = tx.t(machprof::origin_key(o));
        let resp = ui.interact(egui::Rect::from_center_size(c, vec2(18.0, 18.0)), egui::Id::unique(("prog-origin", o)), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
        let on = cur == o;
        let hover = enabled && resp.hovered();
        if on {
            p.circle_filled(c, 8.5, theme::ACCENT.gamma_multiply(0.25 * a));
            p.circle_filled(c, 5.5, theme::ACCENT.gamma_multiply(a));
        } else {
            p.circle_filled(c, 5.0, theme::BG_INPUT);
            p.circle_stroke(c, 5.0, egui::Stroke::new(1.3, if hover { theme::ACCENT } else { theme::MUTED }.gamma_multiply(a)));
        }
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, on, &name));
        if hover {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.on_hover_text(&name).clicked() && enabled && !on {
            pick = Some(o);
        }
    }
    pick
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::{Texts, LANGS};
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
            for k in ["nat.lang", "unit.select", "unit.selectTip", "unit.mm", "theme.tip", "hist.bar", "tip.snapGrid", "start.atStart", "upd.auto", "upd.betas", "conn.autoBed", "conn.autoHome", "rp.origin", "mw.open", "mw.openTip", "nat.prog.desc", "nat.prog.sec.look", "nat.prog.sec.draw", "nat.prog.sec.start", "nat.prog.sec.conn", "nat.prog.light", "nat.prog.lightHint", "nat.prog.size", "nat.prog.sizeHint", "nat.prog.sizeAuto", "nat.prog.startHint", "nat.prog.originHint", "sp.title", "surf.title"] {
                assert!(tx.has(k), "{l}: {k}");
            }
        }
    }
}
