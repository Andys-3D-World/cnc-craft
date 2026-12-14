//! ÜBERWACHTER ORDNER IM PROBESTÜCK (Maschine → Extras) – wie src-ui/extras.rs (watch_show, watch_list, watch_load) mit
//! src-tauri/src/watchdir.rs unverändert eingebunden: Liste der G-Code-Dateien eines Ordners, neueste zuerst, alle 4 s neu.
//! Ein Klick lädt die Datei als Job (wie „G-Code laden“) – es startet nichts. Dateien werden nur gelesen, nie geändert.
//!
//! Anders als die App: der Ordner steht in trial-settings.json (Schlüssel KEY), nicht in watch.json der App.
use crate::theme::{MUTED, WARNING};
use crate::watchdir;
use crate::App;
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

pub const KEY: &str = "nat_watch_dir";
const POLL: Duration = Duration::from_millis(4000);
const SHOW: usize = 10;

#[derive(Default)]
pub struct WatchUi {
    dir: Option<PathBuf>,
    loaded: bool,
    files: Vec<watchdir::File>,
    error: Option<String>,
    at: Option<Instant>,
    /// neueste Änderung beim letzten Lesen (None = noch nicht gelesen / anderer Ordner)
    newest: Option<u64>,
    fresh: Vec<String>,
}

/// Neue Dateien seit dem letzten Lesen, älteste zuerst (watch_show)
pub fn fresh_names(files: &[watchdir::File], old: Option<u64>) -> Vec<String> {
    let Some(old) = old else { return vec![] };
    files.iter().rev().filter(|f| f.changed > old).map(|f| f.name.clone()).collect()
}

impl App {
    fn watch_refresh(&mut self) {
        let w = &mut self.watch;
        w.at = Some(Instant::now());
        let Some(dir) = w.dir.clone() else {
            w.files.clear();
            w.error = None;
            w.newest = None;
            return;
        };
        let (files, error) = match watchdir::list(&dir, SystemTime::now()) {
            Ok(f) => (f, None),
            Err(e) => (vec![], Some(e)),
        };
        let newest = files.iter().map(|f| f.changed).max().unwrap_or(0);
        let new = fresh_names(&files, w.newest);
        w.newest = Some(newest);
        w.files = files;
        w.error = error;
        for n in new {
            self.watch.fresh.retain(|x| *x != n);
            self.watch.fresh.push(n.clone());
            self.log(self.tx.tv("watch.new", &[("name", n)]));
        }
    }

    fn watch_set(&mut self, dir: Option<PathBuf>) {
        let v = dir.as_ref().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        crate::rpanel::store_keys(self, &[(KEY, v)]);
        self.watch.dir = dir;
        // anderer Ordner: seine Dateien sind nicht „neu“
        self.watch.newest = None;
        self.watch.fresh.clear();
        self.watch_refresh();
    }

    /// Abschnitt „Überwachter Ordner“
    pub(crate) fn watch_section(&mut self, ui: &mut egui::Ui) {
        if !self.watch.loaded {
            self.watch.loaded = true;
            self.watch.dir = crate::settings::Settings::load().get(KEY).filter(|s| !s.is_empty()).map(PathBuf::from);
        }
        if self.watch.dir.is_some() && self.watch.at.is_none_or(|t| t.elapsed() >= POLL) {
            self.watch_refresh();
        }
        if self.watch.dir.is_some() {
            ui.ctx().request_repaint_after(POLL);
        }
        let tx = &self.tx;
        let (mut choose, mut clear, mut load) = (false, false, None);
        egui::CollapsingHeader::new(tx.t("watch.title")).id_salt("nat-watch").default_open(false).show(ui, |ui| {
            ui.label(RichText::new(tx.t("watch.intro")).color(MUTED).small());
            let w = &self.watch;
            if let Some(d) = &w.dir {
                let ds = d.to_string_lossy().into_owned();
                match &w.error {
                    Some(e) => ui.add(egui::Label::new(RichText::new(tx.tv("watch.err", &[("dir", ds), ("e", e.clone())])).color(WARNING).small()).wrap()),
                    None => ui.add(egui::Label::new(RichText::new(ds).color(MUTED).small()).wrap()),
                };
                if w.files.is_empty() {
                    ui.label(RichText::new(tx.t("watch.empty")).color(MUTED).small());
                }
                for f in w.files.iter().take(SHOW) {
                    let fresh = w.fresh.contains(&f.name);
                    let t = RichText::new(f.name.clone());
                    let r = ui.add_sized([ui.available_width(), 22.0], egui::Button::new(if fresh { t.strong() } else { t }));
                    if r.on_hover_text(tx.t("watch.loadTip")).clicked() {
                        load = Some(f.name.clone());
                    }
                }
            }
            ui.horizontal(|ui| {
                choose = ui.button(tx.t("watch.choose")).clicked();
                if w.dir.is_some() {
                    clear = ui.button(tx.t("watch.clear")).clicked();
                }
            });
        });
        if choose {
            if let Some(p) = rfd::FileDialog::new().set_title(self.tx.t("watch.choose")).pick_folder() {
                self.watch_set(Some(p));
            }
        }
        if clear {
            self.watch_set(None);
        }
        if let (Some(name), Some(dir)) = (load, self.watch.dir.clone()) {
            match watchdir::read(&dir, &name) {
                Ok(text) => {
                    if self.load_gcode_bytes(&name, text.as_bytes()) {
                        self.watch.fresh.retain(|x| *x != name);
                    }
                }
                Err(e) => self.log(self.tx.tv("watch.readErr", &[("name", name), ("e", e)])),
            }
        }
    }

    /// Reiter Maschine → Extras (m-extra der App: Makros, Werkstatt-Geräte, überwachter Ordner)
    pub(crate) fn machine_extra_tab(&mut self, ui: &mut egui::Ui) {
        self.workshop_section(ui);
        self.watch_section(ui);
        // Makros der App (macroPanel) fehlen im Probestück noch
        self.note_box(ui, &self.tx.t("nat.notYet"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_files_oldest_first_and_none_on_first_read() {
        let f = |n: &str, c: u64| watchdir::File { name: n.into(), size: 1, changed: c };
        let files = vec![f("c.nc", 30), f("b.nc", 20), f("a.nc", 10)];
        assert!(fresh_names(&files, None).is_empty());
        assert_eq!(fresh_names(&files, Some(15)), vec!["b.nc", "c.nc"]);
        assert!(fresh_names(&files, Some(30)).is_empty());
    }

    #[test]
    fn watch_texts_exist_in_every_language() {
        for (lang, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(lang);
            for k in ["watch.title", "watch.intro", "watch.choose", "watch.clear", "watch.empty", "watch.loadTip", "watch.new", "watch.err", "watch.readErr", "rp.sub.extra"] {
                assert!(tx.has(k), "{lang}: {k}");
            }
        }
    }
}
