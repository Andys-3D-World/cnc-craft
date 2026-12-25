//! GRUNDBEFEHLE UND TASTEN wie src-ui/edcmd.rs (run, Tastatur) und ctxh.rs (layer_entries, export_entries): Befehle, die es
//! schon gab, aber in Rechtsklick-Menü, Suche und Befehlszeile grau waren (Rückgängig, Kopieren …), „In Pfad umwandeln“,
//! „Speichern unter“ und die Untermenüs „Laser-Ebene“, „Fräsart“ und „Exportieren“ (Befehle mit Anhängsel:
//! `layer:Kennung`, `pathmode:part`, `export:sel:svg`). Tasten gelten nur mit genau diesen Zusatztasten – Strg+Umschalt+S
//! ist nicht Strg+S.
use crate::ctxmenu::Entry;
use crate::editcmd::Msg;
use crate::shapes::convert_to_polyline;
use crate::{exportwin, rpanel, App};
use eframe::egui::{Event, InputState, Key, Modifiers};
use serde_json::{json, Value};

/// Befehle ohne Fenster, die immer gehen (ohne Auswahl tun sie nichts)
const WORKS: [&str; 12] = ["undo", "redo", "copy", "paste", "delete", "selectAll", "group", "ungroup", "zoomFit", "ortho", "toPath", "saveProjectAs"];
/// Knöpfe „Bahn-Korrektur“ in der Reihenfolge des Menüs
const PATHS: [&str; 8] = ["part", "hole", "engrave", "pocket", "vcarve", "drill", "face", "tslot"];

pub fn works(name: &str) -> bool {
    WORKS.contains(&name) || ["layer:", "dlayer:", "pathmode:", "export:"].iter().any(|p| name.starts_with(p))
}

/// Taste mit genau diesen Zusatztasten gedrückt? Nimmt das Ereignis heraus (`consume_key` lässt zusätzliche Umschalt- und
/// Alt-Tasten durchgehen)
pub fn take_key(i: &mut InputState, m: Modifiers, k: Key) -> bool {
    let mut hit = false;
    i.events.retain(|e| {
        let is = matches!(e, Event::Key { key, pressed: true, modifiers, .. } if *key == k && modifiers.matches_exact(m));
        hit |= is;
        !is
    });
    hit
}

/// Tasten mit Strg/⌘ der Entwurfs-Seite, in der Reihenfolge, in der sie gelten
pub fn shortcuts(i: &mut InputState) -> Vec<&'static str> {
    let cmd = Modifiers::COMMAND;
    let shift = cmd | Modifiers::SHIFT;
    [
        (shift, Key::Z, "redo"),
        (cmd, Key::Y, "redo"),
        (cmd, Key::Z, "undo"),
        (cmd, Key::A, "selectAll"),
        (cmd, Key::I, "importFile"),
        (cmd, Key::E, "exportVector"),
        (cmd, Key::O, "openProject"),
        (cmd, Key::N, "newProject"),
        (cmd, Key::S, "saveProject"),
        (shift, Key::S, "saveProjectAs"),
        (cmd, Key::G, "group"),
        (cmd, Key::U, "ungroup"),
        (shift, Key::U, "splitParts"),
    ]
    .into_iter()
    .filter(|(m, k, _)| take_key(i, *m, *k))
    .map(|x| x.2)
    .collect()
}

/// „In Pfad umwandeln“ (toPath): ausgewählte Formen außer Linienzügen und Bildern. Gibt die Anzahl
pub fn to_path<'a>(shapes: &mut [Value], sel: impl IntoIterator<Item = &'a usize>) -> usize {
    let mut n = 0;
    for &i in sel {
        if let Some(s) = shapes.get_mut(i).filter(|s| !matches!(s["type"].as_str(), Some("polyline" | "image"))) {
            convert_to_polyline(s);
            n += 1;
        }
    }
    n
}

impl App {
    /// false = nicht von hier
    pub(crate) fn base_command(&mut self, name: &str) -> bool {
        if let Some(id) = name.strip_prefix("layer:") {
            self.edit_run(|s, sel, _| {
                rpanel::set_id(s, sel, "laserLayerId", Some(id));
                Vec::new()
            });
            return true;
        }
        if let Some(m) = name.strip_prefix("pathmode:").filter(|m| PATHS.contains(m)) {
            self.rp_set_path_mode(m);
            return true;
        }
        if let Some((what, f)) = name.strip_prefix("export:").and_then(|x| x.split_once(':')) {
            if exportwin::FORMATS.contains(&f) {
                self.export_drawing(f, what == "all");
            }
            return true;
        }
        match name {
            "undo" | "redo" => self.step(name == "undo"),
            "ortho" => {
                self.dt.opts.ortho = !self.dt.opts.ortho;
                self.dt_save();
            }
            "toPath" => {
                if self.ed.sel.is_empty() {
                    return true;
                }
                self.edit_run(|s, sel, _| match to_path(s, sel.iter()) {
                    0 => vec![],
                    n => vec![Msg::new("cm.toPathDone").var("n", n.to_string())],
                });
            }
            "saveProjectAs" => {
                self.save_project(true);
            }
            _ => return false,
        }
        true
    }

    /// ein Schritt zurück oder vor
    fn step(&mut self, back: bool) {
        let to = if back { self.ed.pos.saturating_sub(1) } else { self.ed.pos + 1 };
        self.history_to(to);
    }

    /// Verlauf bis zu diesem Stand. Ein Schritt kann auf ein anderes Bett springen: während eines Auftrags nicht auf eins
    /// mit anderem Maschinen-Typ (wie beim Bettwechsel)
    pub(crate) fn history_to(&mut self, to: usize) {
        // mitten im Ziehen von Formen oder Punkten: das Loslassen trüge sonst den alten Stand als neuen Schritt ein
        if self.ed.is_moving() || self.cv.node.dragging() {
            return;
        }
        let before = self.cur_mode();
        if self.ed.beds_on_way(to).into_iter().any(|i| self.bed_blocked(i)) {
            return;
        }
        let was = self.ed.pos;
        self.ed.jump(&mut self.project, to);
        if self.ed.pos == was {
            return;
        }
        if self.cur_mode() != before {
            self.mode_taken();
        }
        self.refresh(false);
    }

    /// Untermenü „Laser-Ebene“ bzw. „Fräsart“ (layer_entries); Plasma und andere: nichts
    pub(crate) fn layer_entries(&self, sel: &[&Value]) -> Option<Entry> {
        let mode = self.project.bed_mode(self.project.active);
        if mode == "laser" {
            let (layers, active) = self.rp_layers();
            // Ebene einer Form: eigene, sonst Standard, sonst die erste (layerForShape)
            let of = |s: &Value| s["laserLayerId"].as_str().and_then(|id| layers.iter().position(|l| l["id"] == json!(id))).or(active).or(Some(0));
            let used: std::collections::BTreeSet<_> = sel.iter().map(|s| of(s)).collect();
            let list = layers
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let mark = if used.len() == 1 && used.contains(&Some(i)) { "  ✓" } else { "" };
                    let t = |k: &str| l[k].as_str().unwrap_or("").to_string();
                    Entry::Color(format!("{}{mark}", t("name")), format!("layer:{}", t("id")), t("color"))
                })
                .collect();
            return Some(Entry::Sub(self.tx.t("cm.layer"), list, false));
        }
        if mode == "mill" {
            let list = PATHS.iter().map(|m| Entry::Item(self.tx.t(&format!("mode.{m}")), format!("pathmode:{m}").into(), None, false)).collect();
            return Some(Entry::Sub(self.tx.t("cm.milling"), list, false));
        }
        None
    }

    /// Untermenü „Auswahl exportieren“ / „Alles exportieren“: die Formate
    pub(crate) fn export_entries(&self, all: bool, title: String, off: bool) -> Entry {
        let what = if all { "all" } else { "sel" };
        let list = exportwin::FORMATS.iter().map(|f| Entry::Item(self.tx.t(&format!("exp.{f}")), format!("export:{what}:{f}").into(), None, false)).collect();
        Entry::Sub(title, list, off)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::RawInput;

    fn press(m: Modifiers, k: Key) -> Vec<&'static str> {
        let mut i = InputState::default();
        let ev = Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m };
        i.events = RawInput { events: vec![ev], ..Default::default() }.events;
        shortcuts(&mut i)
    }

    #[test]
    fn modifiers_must_match_exactly() {
        // so meldet egui Strg bzw. ⌘
        let cmd = if cfg!(target_os = "macos") { Modifiers { command: true, mac_cmd: true, ..Default::default() } } else { Modifiers { command: true, ctrl: true, ..Default::default() } };
        let shift = Modifiers { shift: true, ..cmd };
        let alt = Modifiers { alt: true, ..cmd };
        for (k, plain, with_shift) in [
            (Key::S, Some("saveProject"), Some("saveProjectAs")),
            (Key::U, Some("ungroup"), Some("splitParts")),
            (Key::Z, Some("undo"), Some("redo")),
            (Key::I, Some("importFile"), None),
            (Key::E, Some("exportVector"), None),
            (Key::O, Some("openProject"), None),
            (Key::N, Some("newProject"), None),
        ] {
            assert_eq!(press(cmd, k).first().copied(), plain, "{k:?}");
            assert_eq!(press(shift, k).first().copied(), with_shift, "shift {k:?}");
            assert!(press(alt, k).is_empty() && press(Modifiers::NONE, k).is_empty(), "{k:?}");
        }
    }

    #[test]
    fn to_path_leaves_lines_and_images() {
        let mut s = vec![
            json!({ "id": "r", "type": "rect", "x": 0, "y": 0, "w": 10, "h": 20, "millingMode": "inside" }),
            json!({ "id": "p", "type": "polyline", "points": [{ "x": 0, "y": 0 }, { "x": 1, "y": 0 }], "closed": false }),
            json!({ "id": "i", "type": "image" }),
            json!({ "id": "c", "type": "circle", "x": 5, "y": 5, "w": 3, "h": 3 }),
        ];
        let was = s.clone();
        assert_eq!(to_path(&mut s, &[0, 1, 2]), 1);
        assert_eq!((&s[0]["type"], &s[0]["closed"], &s[0]["millingMode"]), (&json!("polyline"), &json!(true), &json!("inside")));
        assert_eq!(s[0]["points"].as_array().unwrap().len(), 4);
        assert_eq!(s[1..], was[1..]);
        assert_eq!(to_path(&mut s, &[0, 9]), 0);
    }

    #[test]
    fn base_commands_are_not_grey() {
        for n in ["undo", "redo", "copy", "paste", "delete", "selectAll", "group", "ungroup", "zoomFit", "ortho", "toPath", "layer:L1", "export:all:svg"] {
            assert!(works(n), "{n}");
        }
        assert!(!works("exportSel"));
    }
}
