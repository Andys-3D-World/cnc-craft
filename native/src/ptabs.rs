//! MEHRERE PROJEKTE GLEICHZEITIG OFFEN: Reiter über den Betten, sobald es mehr als eines gibt.
//!
//! Aufbau wie bei den Maschinen (slots.rs): Das Programm kennt weiter genau EIN Projekt – es steht in den Feldern, die es immer
//! gab (`project`, `path`, `ed` …). Jedes weitere wartet als Ganzes (`Parked`) mit seinem Verlauf. Wechseln tauscht nur.
//!  - Die Zwischenablage gilt für alle: in einem kopieren, im anderen einfügen.
//!  - Öffnen und „Neues Projekt“ legen einen Reiter an, außer das offene Projekt ist leer und unberührt.
//!  - Wer wartet und Änderungen hat, ist gesichert (projsafe.rs, eigener Ordner je Projekt) und wird beim Beenden gefragt.
//!  - Die Bibliothek gehört allen. Ist inzwischen etwas gelöscht, das ein wartendes Projekt braucht, bringt es das wieder mit.
//! An der Maschine ändert ein Wechsel nichts: Der geladene Auftrag bleibt, wie er ist, und nichts startet.
use crate::edit::Editor;
use crate::projlib::Carry;
use crate::project::Project;
use crate::projsafe::{leaf, Next, Part};
use crate::theme::{self, ACCENT, BG_PANEL, BORDER, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::path::{Path, PathBuf};

pub const MOST: usize = 8;
/// Höhe der Leiste
pub const HIGH: f32 = 29.0;

/// Ein Projekt, das gerade nicht gezeigt wird
pub struct Parked {
    pub part: Part,
    project: Project,
    path: Option<PathBuf>,
    ed: Editor,
    mix: Option<crate::reliefmixwin::MixWin>,
    /// Vergrößerung, Verschiebung, „ganzes Bett zeigen“
    view: (f32, Vec2, bool),
    lists: Carry,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Show(usize),
    Close(usize),
    New,
}

pub struct Tabs {
    /// Kennungen in der Reihenfolge der Reiter, auch die des gezeigten
    pub order: Vec<usize>,
    pub parked: Vec<Parked>,
    /// beim Beenden schon beantwortet mit „Nicht speichern“
    pub let_go: Vec<usize>,
    /// Klick: erst im nächsten Bild, damit ein Feld, das gerade verlassen wird, noch ins alte Projekt schreibt
    want: Option<(u8, Act)>,
}
impl Default for Tabs {
    fn default() -> Self {
        Tabs { order: vec![0], parked: vec![], let_go: vec![], want: None }
    }
}

/// kleinste freie Kennung
pub fn free_key(used: &[usize]) -> usize {
    (0..).find(|k| !used.contains(k)).unwrap_or(0)
}
/// Reihenfolge ohne `key` und der Nachbar, der dann gezeigt wird (rechts, am Ende links)
fn without(order: &[usize], key: usize) -> (Vec<usize>, Option<usize>) {
    let i = order.iter().position(|k| *k == key).unwrap_or(0);
    let rest: Vec<usize> = order.iter().copied().filter(|k| *k != key).collect();
    let next = rest.get(i.min(rest.len().saturating_sub(1))).copied();
    (rest, next)
}
/// Name am Reiter: Datei ohne Endung
fn label(path: Option<&Path>, untitled: &str) -> String {
    let n = path.map(leaf).unwrap_or_default();
    let n = n.strip_suffix(".cncc").unwrap_or(&n);
    if n.is_empty() { untitled.to_string() } else { n.to_string() }
}

impl Tabs {
    pub fn many(&self) -> bool {
        self.order.len() > 1
    }
}

impl App {
    /// das offene Projekt wegpacken; danach steht hier ein leeres
    fn tab_take(&mut self) -> Parked {
        self.dt_cancel();
        // angefangene Bedingung: ihre Formen gehören zu diesem Projekt
        self.con_tool_changed();
        self.edw.seam.open = false; // seine Teile auch
        self.bed_ask_drop();
        self.dirty_now();
        self.backup_now();
        let lists = self.lists_park();
        let mut empty = Project::empty();
        empty.bed = self.project.bed;
        // auch die Maschine bleibt: sonst wäre ein neues Projekt am Laser eins für die Fräse
        empty.data.insert("machineMode".into(), serde_json::json!(self.cur_mode()));
        Parked {
            project: std::mem::replace(&mut self.project, empty),
            path: self.path.take(),
            ed: self.ed.park(),
            mix: self.iw.mix.take(),
            view: (self.view.scale, self.view.off, self.view.fit),
            part: std::mem::replace(&mut self.safe.p, Part::new(free_key(&self.tabs.order))),
            lists,
        }
    }
    fn tab_put(&mut self, p: Parked) {
        self.read_stop();
        self.work_stop();
        self.rest.fit = None;
        let before = self.cur_mode();
        self.project = p.project;
        self.path = p.path;
        self.ed.unpark(p.ed);
        self.iw.mix = p.mix;
        self.safe.p = p.part;
        self.lists_return(p.lists);
        self.mode_of_project(&before);
        self.refresh(false);
        (self.view.scale, self.view.off, self.view.fit) = p.view;
        self.a2.start.open = false;
        self.dirty_now();
    }

    /// Platz für ein weiteres Projekt machen: das offene wartet, außer es ist leer und unberührt. false = geht gerade nicht
    pub(crate) fn tab_room(&mut self) -> bool {
        if self.path.is_none() && self.safe.p.suggested.is_none() && !self.dirty_now() {
            return true;
        }
        if self.tab_busy() {
            return false;
        }
        if self.tabs.order.len() >= MOST {
            self.log(self.tx.tv("ptab.full", &[("n", MOST.to_string())]));
            return false;
        }
        self.tab_add();
        true
    }
    /// neuer, leerer Reiter am Ende
    pub(crate) fn tab_add(&mut self) {
        let p = self.tab_take();
        self.tabs.parked.push(p);
        self.tabs.order.push(self.safe.p.key);
    }
    /// ein Start wird gerade vorbereitet: solange bleibt das Projekt stehen
    fn tab_busy(&mut self) -> bool {
        let busy = self.runner.busy();
        if busy {
            self.log(self.tx.t("ptab.busy"));
        }
        busy
    }

    /// wartet dieses Projekt schon in einem Reiter?
    pub(crate) fn tab_of(&self, p: &Path) -> Option<usize> {
        self.tabs.parked.iter().find(|x| x.path.as_deref() == Some(p)).map(|x| x.part.key)
    }
    pub(crate) fn tab_show(&mut self, key: usize) {
        let Some(i) = self.tabs.parked.iter().position(|p| p.part.key == key) else { return };
        let now = self.tab_take();
        let p = std::mem::replace(&mut self.tabs.parked[i], now);
        self.tab_put(p);
    }

    fn tab_close(&mut self, key: usize) {
        let waits = self.tabs.parked.iter().position(|p| p.part.key == key);
        if let Some(i) = waits.filter(|&i| !self.tabs.parked[i].part.dirty) {
            let mut p = self.tabs.parked.remove(i);
            p.part.clear_backup(Self::safe_dir().as_deref());
            self.tabs.order = without(&self.tabs.order, key).0;
            return;
        }
        self.tab_show(key);
        if self.dirty_now() {
            self.safe.ask = Some(Next::Tab);
        } else {
            self.tab_drop();
        }
    }
    /// das gezeigte Projekt schließen (gefragt ist schon)
    pub(crate) fn tab_drop(&mut self) {
        let (order, next) = without(&self.tabs.order, self.safe.p.key);
        let Some(i) = next.and_then(|k| self.tabs.parked.iter().position(|p| p.part.key == k)) else { return self.take_new() };
        self.clear_backup();
        self.dt_cancel();
        self.bed_ask_drop();
        self.tabs.order = order;
        let p = self.tabs.parked.remove(i);
        self.tab_put(p);
    }

    /// Beenden: das nächste Projekt mit offenen Änderungen, nach dem noch nicht gefragt wurde (das gezeigte zuerst)
    pub(crate) fn tab_unsaved(&mut self) -> Option<usize> {
        let mine = self.safe.p.key;
        if self.dirty_now() && !self.tabs.let_go.contains(&mine) {
            return Some(mine);
        }
        let open = |k: &&usize| self.tabs.parked.iter().any(|p| p.part.key == **k && p.part.dirty) && !self.tabs.let_go.contains(k);
        self.tabs.order.iter().find(open).copied()
    }
    pub(crate) fn tabs_clear_backups(&mut self) {
        self.clear_backup();
        let dir = Self::safe_dir();
        self.tabs.parked.iter_mut().for_each(|p| p.part.clear_backup(dir.as_deref()));
    }

    /// Ende eines Bildes: ein Klick aus dem Bild davor
    pub(crate) fn tab_frame(&mut self, ctx: &egui::Context) {
        let Some((wait, act)) = self.tabs.want.take() else { return };
        if wait > 0 {
            self.tabs.want = Some((wait - 1, act));
            return ctx.request_repaint();
        }
        // in der Zwischenzeit kam eine Frage: die geht vor
        if self.safe_asking() || self.tab_busy() {
            return;
        }
        match act {
            Act::Show(k) => self.tab_show(k),
            Act::Close(k) => self.tab_close(k),
            Act::New => self.new_project(),
        }
    }

    pub(crate) fn tab_bar(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, BORDER));
        let untitled = self.tx.t("proj.untitled");
        let mine = self.safe.p.key;
        let tabs: Vec<(usize, String, String, bool)> = self
            .tabs
            .order
            .iter()
            .filter_map(|&k| {
                let (path, part) = if k == mine { (&self.path, &self.safe.p) } else { self.tabs.parked.iter().find(|p| p.part.key == k).map(|p| (&p.path, &p.part))? };
                let shown = path.as_deref().or(part.suggested.as_deref());
                Some((k, label(shown, &untitled), path.as_ref().map_or_else(String::new, |p| p.display().to_string()), part.dirty))
            })
            .collect();
        let font = theme::font(10.4, W::Regular);
        let w = ((r.width() - 16.0 - 30.0) / tabs.len().max(1) as f32 - 4.0).clamp(60.0, 190.0);
        let mut act = None;
        let mut x = r.min.x + 8.0;
        for (k, name, path, dirty) in &tabs {
            let on = *k == mine;
            let tr = Rect::from_min_max(pos2(x, r.min.y + 4.0), pos2(x + w, r.max.y));
            let resp = ui.interact(tr, egui::Id::unique(("ptab", *k)), Sense::click());
            let col = if on || resp.hovered() { TEXT } else { MUTED };
            let round = egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 };
            if on {
                p.rect_filled(tr, round, ACCENT.gamma_multiply(0.12));
            }
            p.rect_stroke(tr, round, Stroke::new(1.0, if on { ACCENT } else { BORDER }), StrokeKind::Inside);
            let mut left = tr.min.x + 9.0;
            if *dirty {
                p.circle_filled(pos2(left + 2.0, tr.center().y), 2.6, theme::WARNING);
                left += 10.0;
            }
            let mut job = egui::text::LayoutJob::simple_singleline(name.clone(), font.clone(), col);
            job.wrap = egui::text::TextWrapping::truncate_at_width((tr.max.x - 24.0 - left).max(10.0));
            let g = p.layout_job(job);
            p.galley(pos2(left, tr.center().y - g.size().y / 2.0), g, col);
            let cross = Rect::from_center_size(pos2(tr.max.x - 13.0, tr.center().y), Vec2::splat(16.0));
            let shut = ui.interact(cross, egui::Id::unique(("ptab-x", *k)), Sense::click());
            if shut.hovered() {
                p.rect_filled(cross, 4, Color32::from_white_alpha(24));
            }
            p.text(cross.center(), Align2::CENTER_CENTER, "×", theme::font(12.0, W::Regular), if shut.hovered() { TEXT } else { MUTED });
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
            shut.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, self.tx.t("ptab.close")));
            let mut tip = if path.is_empty() { name.clone() } else { path.clone() };
            if *dirty {
                tip = format!("{tip}\n{}", self.tx.t("ptab.unsaved"));
            }
            let middle = resp.middle_clicked();
            if resp.on_hover_text(tip).clicked() && !on {
                act = Some(Act::Show(*k));
            }
            if shut.on_hover_text(self.tx.t("ptab.close")).clicked() || middle {
                act = Some(Act::Close(*k));
            }
            x += w + 4.0;
        }
        let plus = Rect::from_min_size(pos2(x + 2.0, r.min.y + 5.0), vec2(24.0, 20.0));
        let resp = ui.interact(plus, egui::Id::unique("ptab-new"), Sense::click());
        p.rect_stroke(plus, 6, Stroke::new(1.0, if resp.hovered() { ACCENT } else { BORDER }), StrokeKind::Inside);
        p.text(plus.center(), Align2::CENTER_CENTER, "+", theme::font(12.0, W::Regular), if resp.hovered() { TEXT } else { MUTED });
        if resp.on_hover_text(self.tx.t("tip.cmd.newProject")).clicked() {
            act = Some(Act::New);
        }
        if let Some(a) = act {
            self.tabs.want = Some((1, a));
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_shows_the_neighbour() {
        assert_eq!(without(&[3, 0, 5], 0), (vec![3, 5], Some(5)));
        assert_eq!(without(&[3, 0, 5], 5), (vec![3, 0], Some(0)));
        assert_eq!(without(&[3, 0, 5], 3), (vec![0, 5], Some(0)));
        assert_eq!(without(&[4], 4), (vec![], None));
        assert_eq!(free_key(&[0, 1, 3]), 2);
        assert_eq!(free_key(&[1]), 0);
    }

    #[test]
    fn names_on_the_tabs() {
        assert_eq!(label(Some(Path::new("/a/Schild.cncc")), "Unbenannt"), "Schild");
        assert_eq!(label(None, "Unbenannt"), "Unbenannt");
        // andere Endungen bleiben stehen
        assert_eq!(label(Some(Path::new("/a/plan.v2")), "Unbenannt"), "plan.v2");
    }

    /// Der Verlauf wartet mit dem Projekt, die Zwischenablage gilt für beide
    #[test]
    fn history_waits_and_the_clipboard_is_shared() {
        let load = |id: &str, w: i32| Project::parse(&format!(r#"{{"format":"cnc-craft-project","shapes":[{{"id":"{id}","type":"rect","x":0,"y":0,"w":{w},"h":10}}]}}"#)).ok().unwrap();
        let (mut a, mut b) = (load("a", 10), load("b", 77));
        let mut ed = Editor::new(5);
        ed.select_all(&a);
        ed.copy(&a);
        ed.delete(&mut a);
        assert_eq!((a.shapes().len(), ed.pos), (0, 1));
        let waits = ed.park();
        assert_eq!((ed.pos, ed.sel.len()), (0, 0));
        // im zweiten Projekt einfügen
        assert_eq!(ed.paste(&mut b), 1);
        assert_eq!((b.shapes().len(), b.shapes()[1]["w"].as_f64()), (2, Some(10.0)));
        ed.select_all(&b);
        ed.copy(&b);
        ed.unpark(waits);
        assert_eq!(ed.pos, 1);
        ed.undo(&mut a);
        assert_eq!((a.shapes().len(), a.shapes()[0]["id"].as_str()), (1, Some("a")));
        // was zuletzt im zweiten kopiert wurde
        assert_eq!(ed.paste(&mut a), 2);
    }

    /// The machine follows the project: a laser project in one tab, a router project in the other. Bed sizes stay those of the
    /// files, a new project is for the machine that is set, and the file of another tab is never overwritten
    #[test]
    fn the_machine_follows_the_project() {
        let mut t = crate::slots::tests::app();
        let load = |mode: &str, w: i32| Project::parse(&format!(r#"{{"format":"cnc-craft-project","machineMode":"{mode}","bed":{{"w":{w},"h":222}},"shapes":[{{"id":"a","type":"rect","x":0,"y":0,"w":9,"h":10}}]}}"#)).ok().unwrap();
        let dir = std::env::temp_dir().join(format!("cnc-ptabs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (n, m, w) in [("laser", "laser", 111), ("mill", "mill", 333)] {
            std::fs::write(dir.join(format!("{n}.cncc")), load(m, w).to_text()).unwrap();
        }
        let kind = |t: &crate::slots::tests::T| (t.app.cur_mode(), crate::settings::Settings::load().get(crate::machprof::MODE_KEY).unwrap_or_default(), t.app.project.bed);
        t.app.open_path(dir.join("laser.cncc"));
        assert_eq!(kind(&t), ("laser".into(), "laser".into(), [111.0, 222.0]));
        let laser = t.app.safe.p.key;
        t.app.new_project();
        assert_eq!(t.app.cur_mode(), "laser", "a new drawing on the laser is for the laser");
        t.app.open_path(dir.join("mill.cncc"));
        assert_eq!(kind(&t), ("mill".into(), "mill".into(), [333.0, 222.0]));
        t.app.tab_show(laser);
        assert_eq!(kind(&t), ("laser".into(), "laser".into(), [111.0, 222.0]));
        assert!(!t.app.dirty_now(), "changing tabs changes no project");
        assert!(t.app.tab_of(&dir.join("mill.cncc")).is_some());
        t.app.close_all_blocking();
    }
}
