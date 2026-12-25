//! AUFTRAGSLISTE im Reiter „Auftrag“: Aufträge aus der Zeichnung und G-Code-Dateien nacheinander abarbeiten
//! (Rechnung: core/src/joblist.rs). „Laden“ geht denselben Weg wie „G-Code für Maschine laden“ und startet nichts – jeden
//! Start drückt der Mensch. Gezählt wird, was wirklich fertig wurde.
//! Eigene Datei `joblist.json` neben den Einstellungen, Kopien der Aufträge aus der Zeichnung im Ordner `joblist`.

use crate::joblist::{Entry, List, Watch, MOST, MOST_TIMES};
use crate::jobwins::GCODE_EXTS;
use crate::theme::{self, Btn, Look, Slot, MUTED, TEXT, W, WARNING};
use crate::{rpsect, App};
use eframe::egui::{self, vec2, RichText, Sense};
use std::path::{Path, PathBuf};

const KEY: &str = "jl.title";

#[derive(Default)]
pub struct JobList {
    /// None = noch nicht gelesen
    list: Option<List>,
    /// je Maschine einer: Auf zweien können zwei Aufträge der Liste laufen
    watch: Vec<Watch>,
    /// letzte Meldung (Warnung?, Text)
    msg: Option<(bool, String)>,
}

fn file() -> Option<PathBuf> {
    crate::natstore::path().map(|p| p.with_file_name("joblist.json"))
}
/// Kopie eines Auftrags aus der Zeichnung
fn own(p: &Path, id: u64) -> PathBuf {
    p.with_file_name("joblist").join(format!("{id}.nc"))
}
/// Eine unlesbare Liste wird nicht überschrieben, sondern beiseite gelegt
fn read_at(p: &Path) -> List {
    let Ok(b) = std::fs::read(p) else { return List::default() };
    let l = std::str::from_utf8(&b).ok().and_then(List::read);
    if l.is_none() {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = std::fs::rename(p, p.with_extension(format!("damaged-{t}.json")));
    }
    l.unwrap_or_default()
}
fn write_at(p: &Path, l: &List) -> Result<(), String> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    crate::projsafe::write_atomic(p, l.text().as_bytes())
}

enum Act {
    Load(u64),
    Up(u64),
    Down(u64),
    Remove(u64),
    Times(u64, u32),
    AddNow,
    AddFiles,
    Clear,
}

impl App {
    /// nur für Bilder (lookscene.rs): eine Liste zeigen, ohne sie zu speichern
    pub(crate) fn look_joblist(&mut self, items: &serde_json::Value) {
        self.jl.list = List::read(&serde_json::json!({ "items": items }).to_string());
        rpsect::set_open(KEY, true, false);
    }
    fn jl(&mut self) -> &mut List {
        self.jl.list.get_or_insert_with(|| file().map(|p| read_at(&p)).unwrap_or_default())
    }
    fn jl_save(&mut self) {
        let Some(p) = file() else { return };
        if let Err(e) = write_at(&p, self.jl()) {
            self.jl.msg = Some((true, self.tx.tv("jl.saveErr", &[("e", e)])));
        }
    }

    /// jedes Bild, auch mit verdecktem Fenster (machine_tick): ist der Auftrag aus der Liste fertig?
    pub(crate) fn jl_tick(&mut self) {
        for i in (0..self.jl.watch.len()).rev() {
            self.jl_look(i);
        }
    }
    fn jl_look(&mut self, i: usize) {
        let mut w = self.jl.watch[i];
        let seen = if w.slot == self.slots.n {
            Some((self.runner.started, self.link.finished))
        } else {
            self.slots.bg.iter().map(|b| b.watch()).find(|b| b.0 == w.slot).map(|b| (b.2.started, b.1.finished))
        };
        // Maschine getrennt und Platz weg: nichts mehr zu zählen
        let Some((started, finished)) = seen else {
            self.jl.watch.remove(i);
            return;
        };
        let done = w.look(started, finished);
        self.jl.watch[i] = w;
        if !done {
            return;
        }
        self.jl().count(w.entry);
        self.jl_save();
        let Some(e) = self.jl().get(w.entry).cloned() else { return };
        let next = self.jl().next().map(|n| n.name.clone());
        let mut t = self.tx.tv("jl.done", &[("name", e.name.clone()), ("a", e.done.to_string()), ("b", e.want.to_string())]);
        t.push(' ');
        t.push_str(&next.map_or_else(|| self.tx.t("jl.all"), |n| self.tx.tv("jl.then", &[("name", n)])));
        self.log(format!("[{}] {t}", self.tx.t(KEY)));
        self.jl.msg = Some((false, t));
    }

    pub(crate) fn joblist_section(&mut self, ui: &mut egui::Ui) {
        let t = self.tx.t(KEY);
        rpsect::show(ui, KEY, &t, false, |ui| self.joblist_body(ui));
    }

    fn joblist_body(&mut self, ui: &mut egui::Ui) {
        rpsect::hint(ui, &self.tx.t("jl.hint"), MUTED);
        let items = self.jl().items.clone();
        let next = self.jl().next().map(|e| e.id);
        let here = self.jl.watch.iter().find(|w| w.slot == self.slots.n && self.runner.job.as_ref().map(|j| j.id) == Some(w.job)).map(|w| w.entry);
        // solange ein Auftrag läuft, lässt sich keiner laden
        let free = !self.link.has_job() && !self.runner.busy();
        let w = ui.available_width();
        let mut act = None;
        let (tx, icons) = (&self.tx, &mut self.icons);
        for (i, e) in items.iter().enumerate() {
            ui.push_id(("jl", e.id), |ui| {
                rpsect::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        let (icon, col) = if !e.open() { ("checkCircle", theme::SUCCESS) } else if here == Some(e.id) { ("play", theme::ACCENT) } else { ("ring", MUTED) };
                        let (ctx, p) = (ui.ctx().clone(), ui.painter().clone());
                        icons.paint(&ctx, &p, icon, r, col);
                        let col = if e.open() { TEXT } else { MUTED };
                        ui.add(egui::Label::new(RichText::new(&e.name).font(theme::font(10.4, if next == Some(e.id) { W::Semi } else { W::Regular })).color(col)).truncate()).on_hover_text(if e.path.is_empty() { &e.name } else { &e.path });
                    });
                    rpsect::plain_row(ui, &tx.tv("jl.of", &[("a", e.done.to_string()), ("b", e.want.to_string())]), "", |ui| {
                        let mut ib = |ui: &mut egui::Ui, icon: &str, on: bool, tip: String| theme::icon_button(ui, icons, Look::Ghost, Slot::Flow(vec2(22.0, 22.0)), icon, 13.0, false, on, None).on_hover_text(tip).clicked();
                        // von rechts nach links
                        if ib(ui, "xmark", true, tx.t("jl.remove")) {
                            act = Some(Act::Remove(e.id));
                        }
                        if ib(ui, "arrowDown", i + 1 < items.len(), tx.t("jl.down")) {
                            act = Some(Act::Down(e.id));
                        }
                        if ib(ui, "arrowUp", i > 0, tx.t("jl.up")) {
                            act = Some(Act::Up(e.id));
                        }
                        if ib(ui, "open", free, tx.t("jl.load")) {
                            act = Some(Act::Load(e.id));
                        }
                        let mut n = e.want;
                        if ui.add(egui::DragValue::new(&mut n).range(e.done.max(1)..=MOST_TIMES).speed(0.05).prefix("× ")).on_hover_text(tx.t("jl.times")).changed() {
                            act = Some(Act::Times(e.id, n));
                        }
                    });
                });
            });
        }
        let mut row = |ui: &mut egui::Ui, look: Btn, icon: &str, text: &str, on: bool| {
            let (r, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
            theme::text_button(ui, icons, look, Slot::At(r), Some(icon), text, on).clicked()
        };
        if let Some(e) = items.iter().find(|e| Some(e.id) == next) {
            let short: String = e.name.chars().take(28).collect();
            if row(ui, Btn::Primary, "open", &tx.tv("jl.next", &[("name", short)]), free && here != next) {
                act = Some(Act::Load(e.id));
            }
        }
        if row(ui, Btn::Secondary, "plus", &tx.t("jl.addNow"), self.runner.job.is_some()) {
            act = Some(Act::AddNow);
        }
        if row(ui, Btn::Secondary, "file", &tx.t("jl.addFile"), true) {
            act = Some(Act::AddFiles);
        }
        if items.iter().any(|e| !e.open()) && row(ui, Btn::Secondary, "clear", &tx.t("jl.clear"), true) {
            act = Some(Act::Clear);
        }
        if let Some((warn, t)) = &self.jl.msg {
            rpsect::hint(ui, t, if *warn { WARNING } else { MUTED });
        }
        if let Some(a) = act {
            self.jl_act(a);
        }
    }

    fn jl_act(&mut self, a: Act) {
        self.jl.msg = None;
        match a {
            Act::Load(id) => return self.jl_load(id),
            Act::AddNow => self.jl_add_now(),
            Act::AddFiles => self.jl_add_files(),
            Act::Up(id) => self.jl().shift(id, true),
            Act::Down(id) => self.jl().shift(id, false),
            Act::Times(id, n) => {
                if let Some(e) = self.jl().get_mut(id) {
                    e.want = n;
                }
            }
            Act::Remove(id) => {
                let e = self.jl().remove(id);
                e.iter().for_each(drop_own);
            }
            Act::Clear => self.jl().clear_done().iter().for_each(drop_own),
        }
        self.jl_save();
    }

    /// den geladenen Auftrag anstellen: mit dem G-Code, wie er gebaut wurde
    fn jl_add_now(&mut self) {
        let Some(j) = &self.runner.job else { return };
        // hier fragt CNC Craft zwischendurch (gewendet? Laser angeschlossen?): das ginge in der Liste verloren
        if j.step != 0 || self.two_active().is_some() {
            return self.jl.msg = Some((true, self.tx.t("jl.only")));
        }
        let text = self.sg.built.as_ref().filter(|b| b.id == j.id).map_or_else(|| j.lines.join("\n"), |b| b.text.to_string());
        let (name, mode) = (j.name.clone(), j.mode.clone());
        let Some(id) = self.jl().add(&name, "", &mode) else { return self.jl_full() };
        let Some(p) = file().map(|p| own(&p, id)) else { return };
        let saved = p.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&p, text.as_bytes()));
        if let Err(e) = saved {
            self.jl().remove(id);
            self.jl.msg = Some((true, self.tx.tv("jl.saveErr", &[("e", e.to_string())])));
        }
    }
    fn jl_full(&mut self) {
        self.jl.msg = Some((true, self.tx.tv("jl.full", &[("n", MOST.to_string())])));
    }

    fn jl_add_files(&mut self) {
        let exts = crate::import::dialog_exts(&GCODE_EXTS);
        let list: Vec<&str> = exts.iter().map(String::as_str).collect();
        let Some(files) = crate::filedlg::FileDialog::new().set_title(self.tx.t("stream.dlgTitle")).add_filter(self.tx.t("stream.dlgFilter"), &list).pick_files() else { return };
        let mode = self.project.bed_mode(self.project.active).to_string();
        for p in files {
            let name = p.file_name().map_or_else(|| "G-Code".into(), |n| n.to_string_lossy().to_string());
            if self.jl().add(&name, &p.display().to_string(), &mode).is_none() {
                return self.jl_full();
            }
        }
    }

    /// für die Maschine bereitlegen, es startet nichts
    fn jl_load(&mut self, id: u64) {
        let Some(e) = self.jl().get(id).cloned() else { return };
        let mode = self.project.bed_mode(self.project.active).to_string();
        if !e.mode.is_empty() && e.mode != mode {
            let n = |m: &str| self.tx.t(&format!("mode.{m}"));
            return self.jl.msg = Some((true, self.tx.tv("jl.mode", &[("name", e.name.clone()), ("a", n(&e.mode)), ("b", n(&mode))])));
        }
        let Some(p) = (if e.path.is_empty() { file().map(|p| own(&p, id)) } else { Some(PathBuf::from(&e.path)) }) else { return };
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(x) => return self.jl.msg = Some((true, self.tx.tv("jl.missing", &[("name", e.name), ("e", x.to_string())]))),
        };
        // fremde Dateien werden geprüft wie bei „G-Code für Maschine laden“
        if self.load_gcode_text(&e.name, crate::import::decode_text(&bytes), !e.path.is_empty()) {
            if let Some(j) = &self.runner.job {
                let w = Watch { entry: id, job: j.id, slot: self.slots.n, finished: self.link.finished };
                self.jl.watch.retain(|o| o.slot != w.slot);
                self.jl.watch.push(w);
            }
        }
    }
}

/// die eigene Kopie löschen; Dateien des Nutzers bleiben
fn drop_own(e: &Entry) {
    if e.path.is_empty() {
        if let Some(p) = file() {
            let _ = std::fs::remove_file(own(&p, e.id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_list_is_kept_aside() {
        let d = std::env::temp_dir().join(format!("cnc-joblist-{}", std::process::id()));
        let p = d.join("joblist.json");
        let mut l = List::default();
        l.add("part.nc", "/x/part.nc", "mill");
        write_at(&p, &l).unwrap();
        assert_eq!(read_at(&p), l);
        std::fs::write(&p, b"\xff{").unwrap();
        assert_eq!(read_at(&p), List::default());
        assert!(!p.exists() && std::fs::read_dir(&d).unwrap().flatten().any(|f| f.file_name().to_string_lossy().contains("damaged")));
        assert_eq!(own(&p, 7), d.join("joblist").join("7.nc"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
