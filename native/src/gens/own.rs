//! TEILE UND EIGENE GENERATOREN – Fenster und „Aufs Bett“ wie src-ui/ownw.rs: die eingebauten Teile (Lochkreis,
//! Riemenform … = `src-tauri/src/parts/*.txt`) und eigene Vorlagen laufen alle durch `parttpl::run`. Regler kommen aus der
//! Vorlage. Eigene Vorlagen liegen hier im gespeicherten Wert des Generators (Anzahl und Länge begrenzt wie in der App).
//! „Aus Datei …“ / „Als Datei …“ wie openOwnDialog in src/editor/ventGen.ts (.ccpart, reiner Text).
use super::{Ctx, Generator, Layout, Line, Out, Part};
use crate::jsmath::to_fixed;
use crate::parttpl::{self, Slider, PARTS};
use crate::texts::Texts;
use eframe::egui;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

const MAX_OWN: usize = 60;
const MAX_NAME: usize = 60;
/// Vorlage zum Anfangen („Neue Vorlage“)
const STARTER: &str = "title \"\"\nslider w = 100, 10, 500, 1, \"W\"\nslider h = 60, 10, 500, 1, \"H\"\nslider d = 5, 1, 50, 0.1, \"D\"\n\noutside rect 0, 0, w, h, 4\nfor x = -1 to 1 step 2\n  inside circle x * (w / 2 - 10), 0, d\nend\n";

pub struct Own {
    /// gewählt: „b:kennung“, „o:name“ oder „“ (neue, noch nicht gesicherte Vorlage)
    sel: String,
    src: String,
    name: String,
    vals: HashMap<String, f64>,
    /// eigene Vorlagen (Name, Text)
    owns: Vec<(String, String)>,
    /// nur Oberfläche
    edit: bool,
    msg: String,
    /// Regler der Vorlage zum Text + Werten (die Felder werden jedes Bild gezeichnet, die Vorlage soll nicht jedes Mal laufen)
    sliders: Option<(String, Vec<Slider>)>,
}

fn builtin(id: &str) -> Option<&'static str> {
    PARTS.iter().find(|p| p.0 == id).map(|p| p.1)
}
fn short(s: &str) -> String {
    s.trim().chars().take(MAX_NAME).collect()
}

impl Default for Own {
    fn default() -> Self {
        Own { sel: format!("b:{}", PARTS[0].0), src: PARTS[0].1.to_string(), name: String::new(), vals: HashMap::new(), owns: Vec::new(), edit: false, msg: String::new(), sliders: None }
    }
}

/// Beschriftung aus einer Vorlage: "@tpl.…" ist ein übersetzter Text, alles andere steht so da.
/// "@tpl.key|a=84|i=6" setzt Zahlen aus der Vorlage in den Text ein
fn label(tx: &Texts, s: &str) -> String {
    match s.strip_prefix('@') {
        Some(k) if k.starts_with("tpl.") => {
            let mut parts = k.split('|');
            let key = parts.next().unwrap_or_default();
            let vars: Vec<(&str, String)> = parts.take(8).filter_map(|p| p.split_once('=')).map(|(n, v)| (n, v.chars().take(24).collect())).collect();
            tx.tv(key, &vars)
        }
        _ => s.to_string(),
    }
}

/// Name in einer Auswahlliste; "@tpl.o.fan 40 mm" = übersetztes Wort und der Rest
fn option(tx: &Texts, s: &str) -> String {
    match s.split_once(' ') {
        Some((k, rest)) if k.starts_with('@') => format!("{} {rest}", label(tx, k)),
        _ => label(tx, s),
    }
}

/// Vorschlag für den Dateinamen wie savePart in ventGen.ts: nur Buchstaben, Ziffern, Leerzeichen, „_“ und „-“
fn file_name(name: &str) -> String {
    let s: String = name.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-')).collect();
    let s = s.trim();
    format!("{}.ccpart", if s.is_empty() { "part" } else { s })
}

/// Vorlage aus einer Datei wie openPart in ventGen.ts: Name = Dateiname ohne Endung, Text als UTF-8.
/// Zu lang (mehr als `MAX_TEXT` Bytes) = `Ok(None)` – dann gilt „tpl.tooLong“
fn read_part(path: &std::path::Path) -> Result<Option<(String, String)>, String> {
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > parttpl::MAX_TEXT as u64 {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    if text.len() > parttpl::MAX_TEXT {
        return Ok(None);
    }
    let file = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    let name = match file.rfind('.') {
        Some(i) => file[..i].to_string(),
        None => file,
    };
    Ok(Some((name, text)))
}

impl Own {
    /// Vorlage aus der gewählten Datei übernehmen (neue, noch nicht gesicherte Vorlage)
    fn from_file(&mut self, tx: &Texts, path: &std::path::Path) {
        match read_part(path) {
            Ok(Some((name, text))) => self.take(String::new(), text, short(&name)),
            Ok(None) => self.msg = tx.t("tpl.tooLong"),
            Err(e) => self.msg = tx.tv("tpl.fileBad", &[("e", e)]),
        }
    }
    /// Vorlage als Datei schreiben
    fn to_file(&mut self, tx: &Texts, path: &std::path::Path) {
        self.msg = match std::fs::write(path, self.src.as_bytes()) {
            Ok(()) => tx.tv("tpl.fileSaved", &[("f", path.display().to_string())]),
            Err(e) => tx.tv("tpl.fileBad", &[("e", e.to_string())]),
        };
    }
    /// Name für „Als Datei …“: eigener Name, sonst der Titel der Vorlage
    fn file_suggestion(&self, tx: &Texts) -> String {
        let n = short(&self.name);
        file_name(&if n.is_empty() { label(tx, &self.run().title) } else { n })
    }
    fn run(&self) -> parttpl::Out {
        parttpl::run(&self.src, &self.vals, &parttpl::line_font)
    }
    fn take(&mut self, sel: String, src: String, name: String) {
        self.vals.clear();
        self.name = name;
        self.src = src;
        self.sel = sel;
        self.msg.clear();
    }
    /// Auswahlliste umgestellt
    fn choice(&mut self, name: &str, value: f64, old: &[Slider]) {
        self.vals.insert(name.to_string(), value);
        for s in self.run().sliders {
            if s.name != name && old.iter().any(|o| o.name == s.name && o.def != s.def) {
                self.vals.remove(&s.name);
            }
        }
    }
    fn choose(&mut self, key: &str) {
        if let Some(s) = key.strip_prefix("b:").and_then(builtin) {
            self.take(key.to_string(), s.to_string(), String::new());
        } else if let Some((n, s)) = key.strip_prefix("o:").and_then(|n| self.owns.iter().find(|o| o.0 == n).cloned()) {
            self.take(key.to_string(), s, n);
        }
    }
    fn save_own(&mut self, tx: &Texts) {
        let n = short(&self.name);
        if n.is_empty() {
            self.msg = tx.t("tpl.needName");
            return;
        }
        if self.src.len() > parttpl::MAX_TEXT {
            self.msg = tx.t("tpl.tooLong");
            return;
        }
        match self.owns.iter().position(|o| o.0 == n) {
            Some(i) => self.owns[i].1 = self.src.clone(),
            None if self.owns.len() >= MAX_OWN => {
                self.msg = tx.t("tpl.full");
                return;
            }
            None => self.owns.push((n.clone(), self.src.clone())),
        }
        self.sel = format!("o:{n}");
        self.msg = tx.tv("tpl.saved", &[("n", n)]);
    }
}

impl Generator for Own {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie ownw.rs der App: grau, Gravur bernstein
        super::look::Look::metal()
    }
    fn key(&self) -> &'static str {
        "own"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_parttpl"
    }
    fn title_key(&self) -> &'static str {
        "tpl.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("tpl.desc")
    }
    fn preset(&mut self, what: &str) {
        self.choose(what);
    }
    fn place_key(&self) -> &'static str {
        "vent.place"
    }
    fn reset(&mut self) {
        let owns = std::mem::take(&mut self.owns);
        *self = Own::default();
        self.owns = owns;
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        // eigene Vorlagen: Name nicht leer, Text nicht zu lang, höchstens 60
        let owns: Vec<(String, String)> = s["owns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| Some((short(o["name"].as_str()?), o["src"].as_str()?.to_string())))
            .filter(|o| !o.0.is_empty() && o.1.len() <= parttpl::MAX_TEXT)
            .take(MAX_OWN)
            .collect();
        let id = s["id"].as_str().unwrap_or("");
        let name = short(s["name"].as_str().unwrap_or(""));
        let lines: String = s["lines"].as_array().into_iter().flatten().filter_map(|l| l.as_str()).collect::<Vec<_>>().join("\n");
        self.owns = owns;
        if let Some(t) = builtin(id) {
            self.take(format!("b:{id}"), t.to_string(), String::new());
        } else if !lines.trim().is_empty() && lines.len() <= parttpl::MAX_TEXT {
            let sel = if self.owns.iter().any(|o| o.1.trim_end() == lines.trim_end() && o.0 == name) { format!("o:{name}") } else { String::new() };
            self.take(sel, lines, name);
        }
        // Reglerwerte: nur endliche Zahlen
        if let Some(v) = s["v"].as_object() {
            self.vals = v.iter().filter_map(|(k, x)| x.as_f64().filter(|x| x.is_finite()).map(|x| (k.clone(), x))).collect();
        }
    }
    fn save(&self) -> String {
        let id = self.sel.strip_prefix("b:").filter(|id| builtin(id) == Some(self.src.as_str())).unwrap_or_default();
        let lines: Vec<&str> = if id.is_empty() { self.src.lines().collect() } else { Vec::new() };
        let v: BTreeMap<&String, f64> = self.vals.iter().map(|(k, x)| (k, *x)).collect();
        let owns: Vec<Value> = self.owns.iter().map(|o| json!({ "name": o.0, "src": o.1 })).collect();
        json!({ "id": id, "name": self.name, "lines": lines, "v": v, "owns": owns }).to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, c.tx, "template");
        // Auswahl: eingebaute Teile, eigene, die neue (noch nicht gesicherte) Vorlage
        ui.label(tx.t("tpl.which"));
        let shown = match self.sel.split_once(':') {
            Some(("b", id)) => tx.t(&format!("tpl.part.{id}")),
            Some(("o", n)) => n.to_string(),
            _ if self.name.is_empty() => tx.t("tpl.unsaved"),
            _ => self.name.clone(),
        };
        let mut chosen: Option<String> = None;
        egui::ComboBox::from_id_salt("own-sel").selected_text(shown).width(super::form::COL).show_ui(ui, |ui| {
            ui.label(egui::RichText::new(tx.t("tpl.builtin")).weak());
            for (id, _) in PARTS.iter() {
                let k = format!("b:{id}");
                if ui.selectable_label(self.sel == k, tx.t(&format!("tpl.part.{id}"))).clicked() {
                    chosen = Some(k);
                }
            }
            ui.label(egui::RichText::new(tx.t("tpl.own")).weak());
            for (n, _) in &self.owns {
                let k = format!("o:{n}");
                if ui.selectable_label(self.sel == k, n).clicked() {
                    chosen = Some(k);
                }
            }
        });
        ui.end_row();
        if let Some(k) = chosen {
            self.choose(&k);
        }
        // Regler aus der Vorlage (ändert sich mit dem Text; bei einem Fehler bleibt die Liste leer)
        let key = format!("{}\u{0}{}", self.src, self.save());
        if self.sliders.as_ref().map(|c| c.0 != key).unwrap_or(true) {
            self.sliders = Some((key, self.run().sliders));
        }
        let sliders: Vec<Slider> = self.sliders.as_ref().map(|c| c.1.clone()).unwrap_or_default();
        if !sliders.is_empty() {
            super::form::card(ui, c.tx, "size");
        }
        for s in &sliders {
            let cap = label(tx, &s.label);
            if !s.options.is_empty() {
                // Auswahlliste: Regler, deren Vorgabe dabei wechselt, nehmen die neue Vorgabe
                ui.label(cap);
                let mut k = s.value as usize;
                let name = |i: usize| s.options.get(i.wrapping_sub(1)).map(|o| option(tx, o)).unwrap_or_default();
                egui::ComboBox::from_id_salt(("own-choice", &s.name)).selected_text(name(k)).width(super::form::COL).height(520.0).show_ui(ui, |ui| {
                    for i in 1..=s.options.len() {
                        ui.selectable_value(&mut k, i, name(i));
                    }
                });
                ui.end_row();
                if k != s.value as usize {
                    self.choice(&s.name, k as f64, &sliders);
                }
            } else if s.switch {
                let mut on = s.value != 0.0;
                super::check(ui, cap, &mut on);
                if on != (s.value != 0.0) {
                    self.vals.insert(s.name.clone(), if on { 1.0 } else { 0.0 });
                }
            } else {
                let mut x = s.value;
                let step = if s.step > 0.0 { s.step } else { 1.0 };
                if super::num(ui, cap, &mut x, s.min, s.max, step, "") && x != s.value && x.is_finite() {
                    self.vals.insert(s.name.clone(), x);
                }
            }
        }
        super::form::card(ui, c.tx, "options");
        // Knöpfe: Vorlage zeigen / neue Vorlage
        super::form::wide(ui, "buttons", |ui| ui.horizontal_wrapped(|ui| {
            if ui.button(tx.t(if self.edit { "tpl.editHide" } else { "tpl.edit" })).clicked() {
                self.edit = !self.edit;
            }
            if ui.button(tx.t("tpl.new")).clicked() {
                self.take(String::new(), STARTER.to_string(), String::new());
                self.edit = true;
            }
            if ui.button(tx.t("tpl.fileOpen")).clicked() {
                if let Some(p) = crate::filedlg::FileDialog::new().add_filter("CNC Craft", &["ccpart", "txt"]).pick_file() {
                    self.from_file(tx, &p);
                }
            }
        }));
        if self.edit {
            super::form::wide(ui, "source", |ui| ui.add(egui::TextEdit::multiline(&mut self.src).code_editor().desired_rows(14).desired_width(super::form::FULL)));
            self.src = self.src.chars().take(parttpl::MAX_TEXT).collect();
            super::form::wide(ui, "files", |ui| ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.name).hint_text(tx.t("tpl.name")).char_limit(MAX_NAME).desired_width(110.0));
                if ui.button(tx.t("tpl.save")).clicked() {
                    self.save_own(tx);
                }
                if ui.button(tx.t("tpl.fileSave")).clicked() {
                    if let Some(p) = crate::filedlg::FileDialog::new().add_filter("CNC Craft", &["ccpart", "txt"]).set_file_name(self.file_suggestion(tx)).save_file() {
                        self.to_file(tx, &p);
                    }
                }
                if self.sel.starts_with("o:") && ui.button(tx.t("tpl.delete")).clicked() {
                    if let Some(n) = self.sel.strip_prefix("o:").map(String::from) {
                        self.owns.retain(|o| o.0 != n);
                    }
                    self.choose(&format!("b:{}", PARTS[0].0));
                }
            }));
            super::form::wide(ui, "help", |ui| ui.collapsing(tx.t("tpl.help"), |ui| {
                ui.label(egui::RichText::new(tx.t("tpl.helpText")).monospace().size(11.0));
            }));
        }
        if !self.msg.is_empty() {
            super::form::note(ui, self.msg.clone(), crate::theme::MUTED, false);
        }
    }
    fn build(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        let o = self.run();
        let title: String = [label(tx, &o.title), self.name.trim().to_string()].into_iter().find(|x| !x.trim().is_empty()).unwrap_or_else(|| tx.t("tpl.title")).chars().take(40).collect();
        let mut warn: Vec<String> = o.warnings.iter().map(|w| label(tx, w)).collect();
        if let Some(f) = &o.fault {
            let what = tx.tv(&format!("tpl.err.{}", f.code), &[("w", f.what.clone())]);
            warn.push(tx.tv("tpl.err", &[("n", f.line.to_string()), ("e", what)]));
        }
        if o.fault.is_some() || o.shapes.is_empty() {
            return Out { warn, ..Default::default() };
        }
        // erst gravieren, dann die Löcher, dann die Umrisse – sonst fällt das Teil heraus, bevor es fertig ist
        let rank = |m: &str| match m {
            "engrave" => 0,
            "outside" => 2,
            _ => 1,
        };
        let mut shapes: Vec<&parttpl::Shape> = o.shapes.iter().collect();
        shapes.sort_by_key(|s| rank(s.mode));
        let lines: Vec<Line> = shapes.iter().map(|s| Line { pts: s.pts.clone(), closed: s.closed, mode: s.mode }).collect();
        let b = parttpl::bounds(&o.shapes).unwrap_or_default();
        let n = o.shapes.len();
        Out {
            parts: vec![Part { lines, label: title.clone() }],
            layout: Layout::Keep,
            info: vec![tx.tv("tpl.info", &[("w", to_fixed(b[2] - b[0], 1)), ("h", to_fixed(b[3] - b[1], 1)), ("n", n.to_string())])],
            warn,
            done: tx.tv("tpl.done", &[("n", n.to_string()), ("name", title)]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [300.0, 300.0], mode: "laser", tool_d: None }
    }

    #[test]
    fn first_part_is_the_bolt_circle_with_holes_before_the_disc() {
        let tx = Texts::new("en");
        let o = Own::default().build(&ctx(&tx));
        let lines = &o.parts[0].lines;
        // Mittelloch, 6 Löcher, Scheibe (wie parttpl-Test bolt_circle_positions)
        assert_eq!(lines.len(), 8);
        assert!(lines[..7].iter().all(|l| l.mode == "inside") && lines[7].mode == "outside");
        assert_eq!(o.layout, Layout::Keep);
        assert!(o.done.contains("8 paths"), "{}", o.done);
    }

    /// Knopf „Lochbilder“; ein anderes Gerät bringt seine eigenen Löcher mit, der eigene Rand bleibt
    #[test]
    fn hole_patterns_have_their_own_button() {
        let tx = Texts::new("de");
        let mut g = Own::default();
        g.preset("b:mounts");
        g.vals.insert("hole".into(), 9.0);
        g.vals.insert("rim".into(), 7.0);
        let old = g.run().sliders;
        g.choice("dev", 13.0, &old);
        let now = g.run().sliders;
        let of = |n: &str| now.iter().find(|s| s.name == n).unwrap().value;
        assert_eq!((of("dev"), of("hole"), of("rim")), (13.0, 4.5, 7.0));
        assert_eq!(option(&tx, &now[0].options[12]), "Lüfter 120 mm");
        assert_eq!(option(&tx, &now[0].options[0]), "NEMA 14");
        let warn = g.build(&ctx(&tx)).warn;
        assert!(warn[0].contains("105 × 105"), "{warn:?}");
    }

    #[test]
    fn every_builtin_part_builds_and_own_templates_survive_saving() {
        let tx = Texts::new("en");
        let mut g = Own::default();
        for (id, _) in PARTS.iter() {
            g.choose(&format!("b:{id}"));
            assert!(g.build(&ctx(&tx)).ok(), "{id}");
        }
        g.take(String::new(), STARTER.to_string(), "Mein Teil".into());
        g.save_own(&tx);
        assert_eq!(g.sel, "o:Mein Teil");
        g.vals.insert("w".into(), 120.0);
        let s = g.save();
        let mut h = Own::default();
        h.load(&s);
        assert_eq!((h.sel.as_str(), h.owns.len(), h.vals.get("w").copied()), ("o:Mein Teil", 1, Some(120.0)));
        // Platte 120 breit: Umriss ist die letzte Linie
        let o = h.build(&ctx(&tx));
        let x = o.parts[0].lines.last().unwrap().pts.iter().map(|p| p[0]).fold([f64::MAX, f64::MIN], |b, x| [b[0].min(x), b[1].max(x)]);
        assert!((x[1] - x[0] - 120.0).abs() < 1e-9, "{x:?}");
    }

    #[test]
    fn templates_go_to_a_file_and_come_back() {
        let tx = Texts::new("en");
        assert_eq!(file_name("Mein Teil: v2/a"), "Mein Teil v2a.ccpart");
        assert_eq!(file_name(" ?! "), "part.ccpart");
        assert_eq!(file_name("Größe_1-b"), "Größe_1-b.ccpart");
        let dir = std::env::temp_dir().join(format!("cnc-native-own-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut g = Own::default();
        g.take(String::new(), STARTER.to_string(), "Platte".into());
        assert_eq!(g.file_suggestion(&tx), "Platte.ccpart");
        let p = dir.join("Platte.v1.ccpart");
        g.to_file(&tx, &p);
        assert!(g.msg.starts_with("Saved: "), "{}", g.msg);
        let mut h = Own::default();
        h.from_file(&tx, &p);
        assert_eq!((h.sel.as_str(), h.name.as_str(), h.src.as_str()), ("", "Platte.v1", STARTER));
        assert!(h.build(&ctx(&tx)).ok());
        // zu lang: Hinweis, nichts übernommen
        let big = dir.join("big.ccpart");
        std::fs::write(&big, "x".repeat(parttpl::MAX_TEXT + 1)).unwrap();
        h.from_file(&tx, &big);
        assert_eq!((h.msg.as_str(), h.name.as_str()), (tx.t("tpl.tooLong").as_str(), "Platte.v1"));
        // fehlt: Fehlermeldung
        h.from_file(&tx, &dir.join("gone.ccpart"));
        assert!(h.msg.starts_with("The file didn't work"), "{}", h.msg);
        // eingebautes Teil ohne Namen: Titel der Vorlage
        assert!(Own::default().file_suggestion(&tx).ends_with(".ccpart"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_template_gives_a_message_and_nothing_to_place() {
        let tx = Texts::new("en");
        let mut g = Own::default();
        g.take(String::new(), "outside rect 1, 2".into(), String::new());
        let o = g.build(&ctx(&tx));
        assert!(!o.ok() && o.warn.len() == 1 && o.warn[0].contains("Line 1"), "{:?}", o.warn);
    }
}
