//! ÜBERWACHTER ORDNER IM PROBESTÜCK (Maschine → Extras) – wie src-ui/extras.rs (watch_show, watch_list, watch_load) mit
//! core/src/watchdir.rs unverändert eingebunden: Liste der G-Code-Dateien eines Ordners, neueste zuerst, alle 4 s neu.
//! Ein Klick lädt die Datei als Job (wie „G-Code laden“) – es startet nichts. Dateien werden nur gelesen, nie geändert.
//!
//! Anders als die App: der Ordner steht in trial-settings.json (Schlüssel KEY), nicht in watch.json der App.
use crate::rpsect;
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
    /// liest gerade im eigenen Faden (ein Netzlaufwerk kann lange nicht antworten – das Fenster und Stopp warten nie darauf)
    job: Option<std::sync::mpsc::Receiver<(PathBuf, Listed)>>,
}
type Listed = Result<Vec<watchdir::File>, String>;

/// Neue Dateien seit dem letzten Lesen, älteste zuerst (watch_show)
pub fn fresh_names(files: &[watchdir::File], old: Option<u64>) -> Vec<String> {
    let Some(old) = old else { return vec![] };
    files.iter().rev().filter(|f| f.changed > old).map(|f| f.name.clone()).collect()
}

impl WatchUi {
    /// Liste übernehmen; zurück kommen die Namen der neuen Dateien. War der Ordner gerade nicht lesbar, bleibt der Stand
    /// davor die Grenze für „neu“
    fn take(&mut self, r: Listed) -> Vec<String> {
        let (files, error) = match r {
            Ok(f) => (f, None),
            Err(e) => (vec![], Some(e)),
        };
        let new = fresh_names(&files, self.newest);
        if error.is_none() {
            self.newest = Some(files.iter().map(|f| f.changed).max().unwrap_or(0));
        }
        self.files = files;
        self.error = error;
        for n in &new {
            self.fresh.retain(|x| x != n);
            self.fresh.push(n.clone());
        }
        new
    }
}

impl App {
    fn watch_refresh(&mut self, ctx: &egui::Context) {
        let w = &mut self.watch;
        w.at = Some(Instant::now());
        let Some(dir) = w.dir.clone() else {
            w.files.clear();
            w.error = None;
            w.newest = None;
            return;
        };
        if w.job.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        w.job = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = watchdir::list(&dir, SystemTime::now());
            let _ = tx.send((dir, r));
            ctx.request_repaint();
        });
    }

    /// fertig gelesene Liste übernehmen
    fn watch_take(&mut self) {
        let Some(rx) = &self.watch.job else { return };
        let got = match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            r => r.ok(),
        };
        self.watch.job = None;
        // inzwischen einen anderen Ordner gewählt: gleich neu lesen
        let Some((_, r)) = got.filter(|(d, _)| self.watch.dir.as_ref() == Some(d)) else {
            self.watch.at = None;
            return;
        };
        for n in self.watch.take(r) {
            self.log(self.tx.tv("watch.new", &[("name", n)]));
        }
    }

    fn watch_set(&mut self, ctx: &egui::Context, dir: Option<PathBuf>) {
        let v = dir.as_ref().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        crate::rpanel::store_keys(self, &[(KEY, v)]);
        self.watch.dir = dir;
        // anderer Ordner: seine Dateien sind nicht „neu“
        self.watch.newest = None;
        self.watch.fresh.clear();
        self.watch.files.clear();
        self.watch.error = None;
        self.watch_refresh(ctx);
    }

    /// Abschnitt „Überwachter Ordner“
    pub(crate) fn watch_section(&mut self, ui: &mut egui::Ui) {
        if !self.watch.loaded {
            self.watch.loaded = true;
            self.watch.dir = crate::settings::Settings::load().get(KEY).filter(|s| !s.is_empty()).map(PathBuf::from);
        }
        self.watch_take();
        if self.watch.dir.is_some() && self.watch.at.is_none_or(|t| t.elapsed() >= POLL) {
            self.watch_refresh(ui.ctx());
        }
        if self.watch.dir.is_some() {
            ui.ctx().request_repaint_after(POLL);
        }
        let tx = &self.tx;
        let icons = &mut self.icons;
        let (mut choose, mut clear, mut load) = (false, false, None);
        rpsect::show(ui, "watch.title", &tx.t("watch.title"), true, |ui| {
            rpsect::hint(ui, &tx.t("watch.intro"), MUTED);
            let w = &self.watch;
            if let Some(d) = &w.dir {
                let ds = d.to_string_lossy().into_owned();
                match &w.error {
                    Some(e) => ui.add(egui::Label::new(RichText::new(tx.tv("watch.err", &[("dir", ds), ("e", e.clone())])).color(WARNING).small()).wrap()),
                    None => ui.add(egui::Label::new(RichText::new(ds).color(MUTED).small()).wrap()),
                };
                if w.files.is_empty() && w.error.is_none() && w.newest.is_some() {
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
            choose = rpsect::wide(ui, icons, Some("open"), &tx.t("watch.choose"), true).clicked();
            if w.dir.is_some() {
                clear = rpsect::wide(ui, icons, None, &tx.t("watch.clear"), true).clicked();
            }
        });
        if choose {
            if let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("watch.choose")).pick_folder() {
                self.watch_set(ui.ctx(), Some(p));
            }
        }
        if clear {
            self.watch_set(ui.ctx(), None);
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

    /// unterer Teil von Maschine → Extras (m-extra der App): Werkstatt-Geräte, überwachter Ordner – die Makros
    /// stehen darüber (macrotab.rs)
    pub(crate) fn machine_extra_rest(&mut self, ui: &mut egui::Ui) {
        self.workshop_section(ui);
        self.watch_section(ui);
        self.upkeep_section(ui);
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
        // the folder is gone for a moment (USB stick, network drive): old files are not new afterwards
        let mut w = WatchUi::default();
        assert!(w.take(Ok(files.clone())).is_empty());
        assert!(w.take(Err("gone".into())).is_empty() && w.files.is_empty() && w.error.is_some());
        assert!(w.take(Ok(files.clone())).is_empty() && w.error.is_none());
        assert_eq!(w.take(Ok(vec![f("d.nc", 40), f("c.nc", 30)])), ["d.nc"]);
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
