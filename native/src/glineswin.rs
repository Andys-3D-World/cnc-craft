//! EIGENE G-CODE-ZEILEN im Probestück – wie das Fenster src-ui/ownlines.rs der App: Zeilen am Anfang, zwischen zwei
//! Arbeitsgängen und am Ende, je Maschinen-Art gemerkt (`cnc_craft_gcode_lines`, im Speicher des Probestücks). Prüfen
//! und Einsetzen macht gcodelines.rs der App (unverändert); gcode.rs liest die Einstellung beim nächsten G-Code.
use crate::gcodelines::{check, has_between, MAX_LEN, MAX_LINES};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{MUTED, WARNING};
use crate::App;
use eframe::egui::{self, RichText};
use serde_json::{json, Value};

pub const KEY: &str = "cnc_craft_gcode_lines";

/// Maschinen-Art des Fensters (mode() in ownlines.rs: nur Laser, Plasma, Drehbank, sonst Fräse)
pub fn mode_of(bed_mode: &str) -> &'static str {
    ["laser", "plasma", "lathe"].into_iter().find(|m| *m == bed_mode).unwrap_or("mill")
}

/// Felder des Fensters: (Stelle, Beschriftung, Erklärung)
pub fn places(mode: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut v = vec![("start", "glines.start", "glines.startTip")];
    if has_between(mode) {
        v.push(if mode == "laser" { ("between", "glines.layers", "glines.layersTip") } else { ("between", "glines.between", "glines.betweenTip") });
    }
    v.push(("end", "glines.end", "glines.endTip"));
    v
}

/// Was nicht geht (rot) und was sich bewegt (Hinweis), als Sätze
pub fn found(tx: &Texts, mode: &str, texts: &[(&str, &str, String)]) -> (Vec<String>, Vec<String>) {
    let (mut bad, mut moves) = (vec![], vec![]);
    for (p, label, text) in texts {
        let (b, m) = check(mode, p, text);
        let line = |n: usize, why: String| tx.tv("glines.line", &[("place", tx.t(label)), ("n", n.to_string()), ("why", why)]);
        bad.extend(b.iter().map(|x| {
            let max = if x.why == "many" { MAX_LINES } else { MAX_LEN };
            line(x.line, tx.tv(&format!("glines.err.{}", x.why), &[("max", max.to_string())]))
        }));
        moves.extend(m.iter().map(|n| line(*n, tx.t("glines.moves"))));
    }
    (bad, moves)
}

/// Neuer gespeicherter Wert (save in ownlines.rs): leere Felder fallen weg, ganz leer = Maschinen-Art entfernen.
/// Alles leer: "{}" (im Probestück heißt das „keine eigenen Zeilen“, auch wenn die App welche hat)
pub fn saved_text(old: Option<&str>, mode: &str, texts: &[(&str, String)]) -> String {
    let mut all = old.and_then(|t| serde_json::from_str::<Value>(t).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}));
    let mut o = serde_json::Map::new();
    for (p, v) in texts {
        if !v.trim().is_empty() {
            o.insert((*p).into(), json!(v));
        }
    }
    if o.is_empty() {
        if let Some(m) = all.as_object_mut() {
            m.remove(mode);
        }
    } else {
        all[mode] = Value::Object(o);
    }
    all.to_string()
}

pub struct GlinesWin {
    mode: &'static str,
    texts: Vec<(&'static str, &'static str, &'static str, String)>,
}

impl App {
    pub(crate) fn glines_open(&mut self) {
        let mode = mode_of(self.project.bed_mode(self.project.active));
        let all = Settings::load().json(KEY).filter(Value::is_object).unwrap_or_else(|| json!({}));
        let texts = places(mode).into_iter().map(|(p, l, h)| (p, l, h, all[mode][p].as_str().unwrap_or("").to_string())).collect();
        self.jw.glines = Some(GlinesWin { mode, texts });
    }

    pub(crate) fn glines_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.jw.glines.take() else { return };
        let tx = &self.tx;
        let mut open = true;
        let (mut save, mut cancel) = (false, false);
        let list: Vec<(&str, &str, String)> = w.texts.iter().map(|(p, l, _, s)| (*p, *l, s.clone())).collect();
        let (bad, moves) = found(tx, w.mode, &list);
        crate::theme::window(tx.t("glines.title")).id(egui::Id::unique("nat-glines")).open(&mut open).collapsible(false).default_width(600.0).show(ctx, |ui| {
            ui.label(RichText::new(tx.tv("glines.hint", &[("m", tx.t(&format!("mode.{}", w.mode)))])).color(MUTED));
            for (_, label, tip, text) in &mut w.texts {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tx.t(label)).strong());
                    ui.label(RichText::new(tx.t(tip)).color(MUTED));
                });
                ui.add(egui::TextEdit::multiline(text).code_editor().desired_rows(4).desired_width(f32::INFINITY));
            }
            for l in bad.iter().take(8) {
                ui.label(RichText::new(l).color(crate::theme::DANGER));
            }
            for l in moves.iter().take(8) {
                ui.label(RichText::new(l).color(WARNING));
            }
            ui.label(RichText::new(tx.t("glines.test")).color(MUTED));
            ui.horizontal(|ui| {
                save = ui.add_enabled(bad.is_empty(), egui::Button::new(tx.t("glines.save"))).clicked();
                cancel = ui.button(tx.t("dlg.cancel")).clicked();
            });
        });
        if save && bad.is_empty() {
            let old = Settings::load().get(KEY);
            let vals: Vec<(&str, String)> = w.texts.iter().map(|(p, _, _, s)| (*p, s.clone())).collect();
            let mut s = crate::natstore::Store::load();
            s.set(KEY, saved_text(old.as_deref(), w.mode, &vals));
            if let Err(e) = s.save() {
                self.log(self.tx.tv("nat.errSave", &[("e", e)]));
            }
            return;
        }
        if open && !cancel {
            self.jw.glines = Some(w);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_per_machine_type() {
        let t = saved_text(Some(r#"{"laser":{"start":"M8"}}"#), "mill", &[("start", "M7".into()), ("end", "  ".into())]);
        assert_eq!(t, r#"{"laser":{"start":"M8"},"mill":{"start":"M7"}}"#);
        assert_eq!(saved_text(Some(&t), "laser", &[("start", "".into())]), r#"{"mill":{"start":"M7"}}"#);
        assert_eq!(saved_text(None, "mill", &[]), "{}");
        assert_eq!(mode_of("plotter"), "mill");
        assert_eq!(places("plasma").len(), 2);
        let tx = Texts::new("en");
        let (bad, _) = found(&tx, "mill", &[("start", "glines.start", "M30".into())]);
        assert_eq!(bad, vec![tx.tv("glines.line", &[("place", tx.t("glines.start")), ("n", "1".into()), ("why", tx.t("glines.err.end"))])]);
    }
}
