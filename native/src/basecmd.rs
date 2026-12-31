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
        let n = self.project.beds.len();
        if self.ed.beds_on_way(to).into_iter().any(|i| i < n && self.bed_blocked(i)) || self.beds_back_blocked(to) {
            return;
        }
        let was = self.ed.pos;
        if self.ed.moves_beds(to) {
            self.plate_wait();
        }
        // Schritt für Schritt: jeder kann Betten anlegen oder löschen, dann haben sie andere Nummern
        let mut moved = false;
        while self.ed.pos != to {
            let at = self.ed.pos;
            let back = to < at;
            let next = if back { at - 1 } else { at + 1 };
            self.ed.keep = self.beds_to_keep(next);
            self.ed.jump(&mut self.project, next);
            self.ed.keep = 0;
            if self.ed.pos == at {
                break;
            }
            moved |= self.plates_follow(at.min(next), back);
        }
        if self.ed.pos == was {
            return;
        }
        // „Großes Teil teilen“ ist offen: mit dem jetzigen Stand rechnen
        self.edw.seam.dirty = true;
        if self.cur_mode() != before {
            self.mode_taken();
            self.bed_fit_note();
        }
        let other = moved || self.project.beds.len() != n;
        if other {
            // Betten kamen dazu oder verschwanden: offene Fragen dazu weg, alle zeigen
            self.bed_ask_drop();
            crate::rpanel::reload();
        }
        self.refresh(other);
    }

    /// Wiederholen legt Betten wieder an: während eines Auftrags nicht, wenn eins für eine andere Maschinen-Art ist
    fn beds_back_blocked(&mut self, to: usize) -> bool {
        if !self.link.has_job() && !self.plot.sending() {
            return false;
        }
        let mode = self.cur_mode();
        let other = self.ed.beds_back(to).map(|(i, e)| (i, e["name"].as_str().unwrap_or("").to_string(), e["mode"].as_str().unwrap_or("").to_string())).find(|e| e.2 != mode);
        let Some((i, name, m)) = other else { return false };
        let name = if name.is_empty() { self.tx.tv("bed.name", &[("n", (i + 1).to_string())]) } else { name };
        self.log(self.tx.tv("bed.switchBlocked", &[("name", name), ("mode", self.tx.t(&format!("mode.{m}")))]));
        true
    }

    /// So viele Betten bleiben beim Zurücknehmen stehen, auch wenn sie leer werden: alle, solange ein Auftrag läuft oder
    /// seine Platte noch eingetragen wird (er merkt sich die Nummer des Bettes), sonst bis zum letzten mit eigener oder
    /// schon benutzter Platte
    fn beds_to_keep(&self, to: usize) -> usize {
        let Some(first) = self.ed.beds_going(to) else { return 0 };
        if self.link.has_job() || self.plot.sending() || self.rest.plate.open() {
            return usize::MAX;
        }
        let st = crate::settings::Settings::load();
        (first..self.project.beds.len()).rev().find(|&i| crate::bedtools::has_plate(&st, i, self.project.bed)).map_or(0, |i| i + 1)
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
    use serde_json::json;

    /// drei Teile, zwei davon passen nur auf eigene Betten
    fn spread(app: &mut crate::App) {
        app.project = crate::project::Project::empty();
        app.project.bed = [200.0, 150.0];
        app.project.data.insert("machineMode".into(), json!("mill"));
        let k = crate::project::MM_TO_PX;
        let list = (0..3).map(|i| crate::edit::polyline(&mut 7u64.wrapping_add(i), &crate::shapes::make_rect_points(i as f64 * 400.0 * k, 0.0, (i as f64 * 400.0 + 150.0) * k, 100.0 * k, 0.0), true, "outside")).collect();
        app.ed.reset();
        app.ed.add(&mut app.project, list);
        app.ed.sel.clear();
        app.nest_run(crate::nestwin::Opts { overflow: true, ..Default::default() }, false);
        assert_eq!(counts(app), [1, 1, 1]);
    }
    fn counts(app: &crate::App) -> Vec<usize> {
        app.project.beds.iter().map(Vec::len).collect()
    }

    #[test]
    fn spreading_over_beds_can_be_undone() {
        let mut t = crate::slots::tests::app();
        spread(&mut t.app);
        let after = t.app.project.beds.clone();
        t.app.step(true);
        assert_eq!((counts(&t.app), t.app.project.active, t.app.view.fit), (vec![3], 0, true));
        t.app.step(true);
        assert_eq!(counts(&t.app), [0]);
        t.app.history_to(2);
        assert_eq!(t.app.project.beds, after);
        // auf Bett 3 weitergezeichnet: erst das, dann die Verteilung
        t.app.project.set_active(2);
        let c = crate::edit::circle(&mut 3, 50.0, 50.0, 5.0);
        t.app.ed.add(&mut t.app.project, vec![c]);
        t.app.step(true);
        assert_eq!((counts(&t.app), t.app.project.active), (vec![1, 1, 1], 2));
        t.app.step(true);
        assert_eq!((counts(&t.app), t.app.project.active), (vec![3], 0));
        t.app.history_to(3);
        assert_eq!((counts(&t.app), t.app.project.active), (vec![1, 1, 2], 2));
        // die Platte auf Bett 2 ist schon benutzt: es bleibt stehen, Bett 3 geht
        let mut p = crate::stockplate::Plate::blank(200.0, 150.0).unwrap();
        p.used[0] = 1;
        let mut own = crate::natstore::Store::load();
        own.set(&crate::stockplate::key("mill", 1), p.to_text());
        own.save().unwrap();
        t.app.history_to(1);
        assert_eq!(counts(&t.app), [3, 0]);
    }

    #[test]
    fn a_running_job_keeps_its_bed() {
        let mut t = crate::slots::tests::app();
        let _b = t.connect("/dev/cu.beds");
        spread(&mut t.app);
        t.app.project.set_bed_field(2, "mode", Some(json!("laser")));
        t.app.step(true);
        assert_eq!(counts(&t.app), [3]);
        t.job(crate::slots::tests::LONG);
        // ein Bett für den Laser käme wieder: mitten im Fräsen nicht
        t.app.history_to(2);
        assert_eq!((counts(&t.app), t.app.ed.pos), (vec![3], 1));
        assert!(t.app.st.log.iter().any(|l| l.contains("Bed 3")), "{:?}", t.app.st.log.last());
        // verteilen geht; zurückgenommen bleiben die leeren Betten, solange der Auftrag läuft
        t.app.nest_run(crate::nestwin::Opts { overflow: true, ..Default::default() }, false);
        t.app.step(true);
        assert_eq!(counts(&t.app), [3, 0, 0]);
        t.app.link.stop().unwrap();
    }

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
