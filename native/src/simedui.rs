//! G-CODE-KASTEN DER SIMULATION IM PROBESTÜCK (Teil von simtab.rs) – wie .sim-code-box in src-ui/simw.rs:
//! Liste der Zeilen (nur die sichtbaren), Haltepunkte an der Zeilennummer, Erklärung zum Wort beim Zeigen darauf (wie
//! lineHtml/refTip der App), 📚 G-Code nachschlagen (grefwin.rs) und ✏️ Bearbeiten mit Leiste (↶ ↷ ✎ 🗑 ＋ ✓ ✕),
//! Hinweis, Meldung und Overrides während eines laufenden Jobs. Die Rechnung steht in simedit.rs.
//!
//! Sicherheit wie in der App: Bearbeiten startet nie etwas. „Übernehmen“ lädt den Text als Job (Start bleibt ein eigener
//! Klick). Läuft der Job, dürfen nur Zeilen geändert werden, die die Maschine noch nicht hat (🔒 davor), und erst nach
//! einer Rückfrage; die Maschine prüft die Grenze beim Einsetzen noch einmal (machine.rs `patch_job`). Startet ein Job,
//! während etwas bearbeitet wird, das ihn nicht live ändert, wird der Entwurf verworfen (sim.ed.discardedStart).
//! Nicht an einer echten Maschine ausprobiert.
use super::*;
use crate::simedit::{self, Editor, Insert, Msg, LOCKED_ALL};

/// kleiner Knopf (Kopfzeile, Leiste): Symbol, Text dahinter optional
fn small_btn(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, icon: &str, text: Option<&str>, on: bool, enabled: bool) -> Response {
    let f = theme::font(9.4, W::Semi);
    let tw = text.map_or(0.0, |t| ui.painter().layout_no_wrap(t.to_string(), f.clone(), TEXT).size().x + 5.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0 + tw, 22.0), if enabled { Sense::click() } else { Sense::hover() });
    let hover = enabled && resp.hovered();
    let (fill, stroke, mut fg) = if on { (ACCENT, ACCENT, Color32::WHITE) } else { (BG_PANEL2, if hover { ACCENT } else { BORDER }, TEXT) };
    if !enabled {
        fg = fg.gamma_multiply(0.4);
    }
    let p = ui.painter();
    p.rect_filled(rect, 5, if enabled { fill } else { fill.gamma_multiply(0.4) });
    p.rect_stroke(rect, 5, Stroke::new(1.0, stroke), StrokeKind::Inside);
    let ir = Rect::from_min_size(pos2(rect.min.x + 6.0, rect.center().y - 7.0), egui::Vec2::splat(14.0));
    icons.paint(ui.ctx(), p, icon, ir, fg);
    if let Some(t) = text {
        p.text(pos2(ir.max.x + 5.0, rect.center().y), Align2::LEFT_CENTER, t, f, fg);
    }
    resp
}

/// Zeilen eines Texts wie die Liste (an \n geteilt, \r am Ende weg)
fn text_lines(text: &str) -> Vec<String> {
    text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_string()).collect()
}

/// Was im G-Code-Kasten angeklickt wurde
enum Act {
    Ref,
    Toggle,
    Undo,
    Redo,
    Change,
    Delete,
    Insert(String),
    Apply,
    Cancel,
    Ov(&'static str, f64),
}

impl App {
    fn sim_running(&self) -> bool {
        self.link.job.is_some() || self.link.has_job()
    }

    /// die Simulation zeigt den laufenden Job (is_live_job)
    fn sim_is_live_job(&self) -> bool {
        self.sim.data.as_ref().is_some_and(|d| d.source == Source::Job) && self.sim_running()
    }

    /// erste änderbare Zeile der Liste (laufender Job: alles davor ist gesendet oder zu nah dran); LOCKED_ALL = nichts
    fn sim_ed_floor(&self) -> usize {
        match &self.sim.ed {
            Some(ed) if ed.live => simedit::sim_floor(&ed.draft, self.runner.live_floor(&self.link)),
            _ => 0,
        }
    }

    /// Meldung unter der Leiste (show_edit_msg)
    pub(super) fn sim_ed_say(&mut self, m: String) {
        self.sim.ed_msg = m;
    }

    /// Bearbeitung zu, ohne neu zu lesen (close_edit)
    pub(super) fn sim_ed_close(&mut self) {
        let s = &mut self.sim;
        (s.ed, s.ed_input, s.ed_confirm) = (None, None, None);
    }

    fn sim_ed_msg(&mut self, m: Msg) {
        let k = match m {
            Msg::Locked => "sim.ed.err.locked",
            Msg::FeedHint => "sim.ed.feedHint",
        };
        self.sim.ed_msg = self.tx.t(k);
    }

    fn sim_ed_enter(&mut self) {
        if self.sim.ed.is_some() || self.sim.prog().is_none() {
            return;
        }
        let live = self.sim_is_live_job();
        if live && self.runner.live_floor(&self.link).is_none() {
            let m = self.tx.t("sim.ed.err.unsupported");
            self.sim.ed_msg = m.clone();
            self.log(m);
            return;
        }
        let Some(d) = self.sim.data.as_ref() else { return };
        let lines = text_lines(&d.text);
        let s = &mut self.sim;
        s.playing = false;
        let sel = s.hi_line.or_else(|| s.cur_line()).map(|l| l as usize);
        s.ed = Some(Editor::new(lines, sel, live));
        s.ed_msg.clear();
    }

    /// Bearbeitung beenden; discard = Änderungen verwerfen (Anzeige zurück auf den Ausgangstext)
    fn sim_ed_leave(&mut self, discard: bool) {
        let Some(ed) = self.sim.ed.take() else { return };
        self.sim_ed_close();
        if discard && ed.changed() {
            self.sim_ed_reparse(&ed.base);
        }
    }

    /// Text neu lesen, Stelle bleibt (set_draft / Verwerfen / cnc-job-patched)
    fn sim_ed_reparse(&mut self, lines: &[String]) {
        let Some(d) = self.sim.data.as_ref() else { return };
        let (name, source) = (d.name.clone(), d.source);
        self.sim_start_parse(&name, Arc::new(lines.join("\n")), source, true);
    }

    /// nach jeder Änderung: Auswahl hervorheben, neu lesen und zeichnen, Meldung weg
    fn sim_ed_changed(&mut self) {
        let Some(ed) = self.sim.ed.as_ref() else { return };
        let (draft, sel) = (ed.draft.clone(), ed.sel);
        self.sim.hi_line = sel.map(|l| l as u32);
        self.sim.ed_msg.clear();
        self.sim_ed_reparse(&draft);
    }

    /// Zeile wählen (select_line): Bahn hervorheben, beim Bearbeiten auch die Auswahl
    fn sim_select(&mut self, line: usize, jump: bool) {
        if let Some(ed) = self.sim.ed.as_mut() {
            ed.sel = Some(line);
        }
        if jump {
            self.sim.jump_to_line(line as u32, false);
        } else {
            self.sim.hi_line = Some(line as u32);
        }
    }

    fn sim_ed_undo(&mut self, back: bool) {
        self.sim_ed_commit(false);
        let floor = self.sim_ed_floor();
        let Some(ed) = self.sim.ed.as_mut() else { return };
        match ed.undo_redo(back, floor) {
            Ok(true) => self.sim_ed_changed(),
            Ok(false) => {}
            Err(m) => self.sim_ed_msg(m),
        }
    }

    fn sim_ed_delete(&mut self) {
        let floor = self.sim_ed_floor();
        let Some(ed) = self.sim.ed.as_mut() else { return };
        match ed.delete_selected(floor) {
            Ok(true) => {
                self.sim.ed_input = None;
                self.sim_ed_changed();
            }
            Ok(false) => {}
            Err(m) => self.sim_ed_msg(m),
        }
    }

    /// Zeile nach der ausgewählten einfügen (Auswahl der Liste „＋ Einfügen…“)
    fn sim_ed_insert(&mut self, kind: &str) {
        if self.sim.ed.is_none() {
            return;
        }
        self.sim_ed_commit(true);
        let floor = self.sim_ed_floor();
        let pause = crate::jobtext::ascii(&self.tx.raw("sim.ed.insPause"));
        let k = match kind {
            "blank" => Insert::Blank,
            "M0" => Insert::Pause(&pause),
            "F" => Insert::Feed,
            "G4" => Insert::Dwell,
            _ => match kind.strip_prefix("sn:") {
                Some(id) => Insert::Snippet(id),
                None => return,
            },
        };
        let Some(ed) = self.sim.ed.as_mut() else { return };
        match ed.insert(k, floor) {
            Ok((at, open)) => {
                self.sim_ed_changed();
                self.sim.scroll_to = Some(at);
                if open {
                    self.sim_ed_open(at);
                }
            }
            Err(m) => self.sim_ed_msg(m),
        }
    }

    /// Eingabefeld an dieser Zeile öffnen (open_input)
    fn sim_ed_open(&mut self, line: usize) {
        let floor = self.sim_ed_floor();
        let Some(ed) = self.sim.ed.as_ref() else { return };
        if line >= ed.draft.len() {
            return;
        }
        if let Err(m) = ed.check(line, floor) {
            return self.sim_ed_msg(m);
        }
        self.sim_ed_commit(true);
        let Some(ed) = self.sim.ed.as_mut() else { return };
        let Some(text) = ed.draft.get(line).cloned() else { return };
        ed.sel = Some(line);
        self.sim.hi_line = Some(line as u32);
        self.sim.ed_input = Some((line, text, true));
        self.sim.scroll_to = Some(line);
    }

    /// Eingabefeld schließen; commit = Text übernehmen (leer = Zeile löschen)
    fn sim_ed_commit(&mut self, commit: bool) {
        let Some((row, text, _)) = self.sim.ed_input.take() else { return };
        if !commit {
            return;
        }
        let floor = self.sim_ed_floor();
        let Some(ed) = self.sim.ed.as_mut() else { return };
        let before = ed.rev;
        let msg = ed.commit(row, &text, floor);
        if ed.rev != before {
            self.sim_ed_changed();
        }
        if let Some(m) = msg {
            self.sim_ed_msg(m);
        }
    }

    /// Tasten im Bearbeiten-Modus (Liste ohne Eingabefeld; edit_key). true = verarbeitet
    pub(super) fn sim_ed_keys(&mut self, ctx: &egui::Context) -> bool {
        if self.sim.ed.is_none() || self.sim.ed_input.is_some() {
            return false;
        }
        let cmd = Modifiers::COMMAND;
        let k = ctx.input_mut(|i| {
            [
                i.consume_key(cmd | Modifiers::SHIFT, Key::Z),
                i.consume_key(cmd, Key::Z),
                i.consume_key(cmd, Key::Y),
                i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
            ]
        });
        if k[0] || k[2] {
            self.sim_ed_undo(false);
        } else if k[1] {
            self.sim_ed_undo(true);
        } else if k[3] {
            self.sim_ed_delete();
        } else if k[4] {
            if let Some(l) = self.sim.ed.as_ref().and_then(|e| e.sel) {
                self.sim_ed_open(l);
            }
        } else if k[5] {
            self.sim_ed_leave(true);
        } else if k[6] || k[7] {
            let Some(ed) = self.sim.ed.as_ref() else { return true };
            let n = ed.draft.len();
            if n > 0 {
                let cur = ed.sel.map_or(-1, |s| s as i64);
                let to = (cur + if k[6] { 1 } else { -1 }).clamp(0, n as i64 - 1) as usize;
                self.sim_select(to, false);
                self.sim.scroll_to = Some(to);
            }
        } else {
            return false;
        }
        true
    }

    /// „Übernehmen“ (apply_edit): laufender Job → Rückfrage, dann ändern; sonst den Text als Job laden (startet nichts)
    fn sim_ed_apply(&mut self) {
        if self.sim.ed.is_none() || self.sim.prog().is_none() {
            return;
        }
        self.sim_ed_commit(true);
        let Some(ed) = self.sim.ed.as_ref() else { return };
        if ed.live && self.sim_is_live_job() {
            match simedit::first_diff(&ed.draft, &ed.base) {
                None => self.sim_ed_leave(false),
                Some(d) => self.sim.ed_confirm = Some(d),
            }
            return;
        }
        if self.sim_running() {
            self.sim.ed_msg = self.tx.t("stream.alreadyRunning");
            return;
        }
        let text = ed.draft.join("\n");
        let Some(d) = self.sim.data.as_ref() else { return };
        let label = if d.name.is_empty() { self.tx.t("sim.loadedJob") } else { d.name.clone() };
        // Beispiel oder Datei: fremder G-Code, mit Prüfung (ein Job aus der Zeichnung hat einen Fingerabdruck)
        let check = d.source != Source::Job || self.runner.job.as_ref().is_none_or(|j| j.print.is_empty());
        if self.load_gcode_text(&label, text, check) {
            // das Laden hat die Bearbeitung beendet und den neuen Job angezeigt
            self.log(self.tx.t("sim.ed.applied"));
        }
    }

    /// nach „Ja“ in der Rückfrage: laufenden Job ändern (patchRunningJob)
    fn sim_ed_patch(&mut self, d: usize) {
        let Some(ed) = self.sim.ed.as_ref() else { return };
        let draft = ed.draft.clone();
        let next = crate::run::job_lines(&draft.join("\n"));
        match self.runner.live_patch(&self.link, next) {
            Err(e) => {
                let key = format!("sim.ed.err.{}", e.split_whitespace().collect::<String>());
                let msg = if self.tx.has_key(&key) {
                    self.tx.t(&key)
                } else if e == "cycle" {
                    self.tx.t("nat.simEdCycle")
                } else {
                    self.tx.tv("sim.ed.err.other", &[("e", e)])
                };
                self.sim.ed_msg = msg.clone();
                self.log(msg);
            }
            Ok(_) => {
                self.log(self.tx.tv("sim.ed.patched", &[("n", (d + 1).to_string())]));
                self.sim_ed_close();
                self.sim_ed_reparse(&draft);
            }
        }
    }

    /// Rückfrage vor dem Ändern des laufenden Jobs (sim.ed.confirmLive)
    pub(super) fn sim_ed_confirm_window(&mut self, ctx: &egui::Context) {
        let Some(d) = self.sim.ed_confirm else { return };
        let (mut yes, mut no) = (false, false);
        egui::Modal::new(egui::Id::unique("nat-sim-ed-live")).show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.label(crate::texts::plain(&self.tx.tv("sim.ed.confirmLive", &[("n", (d + 1).to_string())])));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                no = ui.button(self.tx.t("dlg.cancel")).clicked();
                yes = ui.button(self.tx.t("sim.ed.apply")).clicked();
            });
        });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            no = true;
        }
        if no {
            self.sim.ed_confirm = None;
        } else if yes {
            self.sim.ed_confirm = None;
            self.sim_ed_patch(d);
        }
    }

    /// jedes Bild (cnc-job-progress): startet ein Job, während etwas bearbeitet wird, das ihn nicht live ändert, passt
    /// der Entwurf nicht mehr zu dem, was die Maschine fährt; endet der Job, wird weiter bearbeitet und „Übernehmen“
    /// lädt dann neu
    pub(super) fn sim_ed_watch(&mut self) {
        let running = self.sim_running();
        let is_job = self.sim.data.as_ref().is_some_and(|d| d.source == Source::Job);
        let Some(live) = self.sim.ed.as_ref().map(|e| e.live) else { return };
        if running && !live && is_job {
            self.sim_ed_leave(true);
            let m = self.tx.t("sim.ed.discardedStart");
            self.sim.ed_msg = m.clone();
            self.log(m);
        } else if !running && live {
            if let Some(ed) = self.sim.ed.as_mut() {
                ed.live = false;
            }
            self.sim.ed_confirm = None;
        }
    }

    /// Hinweis unter der Leiste (update_edit_ui)
    fn sim_ed_hint(&self, floor: usize) -> String {
        let Some(ed) = &self.sim.ed else { return String::new() };
        if !ed.live {
            return self.tx.t("sim.ed.hint");
        }
        if floor == LOCKED_ALL {
            self.tx.t("sim.ed.err.unsupported")
        } else if floor >= ed.draft.len() {
            self.tx.t("sim.ed.liveAllSent")
        } else {
            self.tx.tv("sim.ed.liveLocked", &[("n", floor.to_string())])
        }
    }

    pub(super) fn sim_code_box(&mut self, ui: &mut egui::Ui) {
        let floor = self.sim_ed_floor();
        let hint = self.sim_ed_hint(floor);
        let show_ov = self.sim.ed.as_ref().is_some_and(|e| e.live) && self.link.connected() && self.sim_running();
        let ov = self.link.ov;
        let has_prog = self.sim.prog().is_some();
        let tx = &self.tx;
        let icons = &mut self.icons;
        let s = &mut self.sim;
        let editing = s.ed.is_some();
        let cur_line = s.cur_line().map(|l| l as usize);
        let started = s.started;
        // Zeilen: beim Bearbeiten der Entwurf, sonst das Programm
        let draft = s.ed.as_ref().map(|e| &e.draft);
        let nlines = match (draft, s.data.as_ref()) {
            (Some(d), _) => d.len(),
            (None, Some(d)) if has_prog => d.starts.len(),
            _ => 0,
        };
        let info = match cur_line {
            Some(l) if nlines > 0 => tx.tv("sim.lineOf", &[("n", (l + 1).to_string()), ("total", nlines.to_string())]),
            _ if nlines > 0 => tx.tv("sim.lines", &[("n", nlines.to_string())]),
            _ => String::new(),
        };
        let hi = s.hi_line.map(|l| l as usize);
        let scroll_to = s.scroll_to.take();
        let breaks = s.breaks.clone();
        let mut visible = s.visible;
        let (undo_ok, redo_ok, apply_ok) = s.ed.as_ref().map_or((false, false, false), |e| (!e.undo.is_empty(), !e.redo.is_empty(), e.can_apply()));
        let sel = s.ed.as_ref().and_then(|e| e.sel);
        let sel_ok = sel.is_some_and(|l| l >= floor);
        let msg = s.ed_msg.clone();
        let mut act: Option<Act> = None;
        let mut clicked = None;
        let mut dbl = None;
        let mut toggle_break = None;
        let mut input_done: Option<bool> = None; // Some(true) = übernehmen, Some(false) = verwerfen
        let mut input_move: Option<i64> = None;
        let data = s.data.as_ref();
        let input = &mut s.ed_input;
        egui::Frame::new().fill(BG_INPUT).corner_radius(8).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Kopfzeile: Titel, Zeile, 📚, ✏️ Bearbeiten
            ui.horizontal(|ui| {
                ui.label(RichText::new(tx.t("sim.code").to_uppercase()).font(theme::font(9.2, W::Bold)).color(DIM));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if small_btn(ui, icons, "pencil", Some(&tx.t("sim.ed.edit")), editing, has_prog).on_hover_text(tx.t("sim.ed.editTip")).clicked() {
                        act = Some(Act::Toggle);
                    }
                    if small_btn(ui, icons, "books", None, false, true).on_hover_text(tx.t("gref.btnTip")).clicked() {
                        act = Some(Act::Ref);
                    }
                    ui.add(egui::Label::new(RichText::new(&info).font(theme::mono(9.4)).color(MUTED)).truncate());
                });
            });
            // Leiste beim Bearbeiten
            if editing {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if small_btn(ui, icons, "undo", None, false, undo_ok).on_hover_text(tx.t("sim.ed.undoTip")).clicked() {
                        act = Some(Act::Undo);
                    }
                    if small_btn(ui, icons, "redo", None, false, redo_ok).on_hover_text(tx.t("sim.ed.redoTip")).clicked() {
                        act = Some(Act::Redo);
                    }
                    if small_btn(ui, icons, "pencil", None, false, sel_ok).on_hover_text(tx.t("sim.ed.changeTip")).clicked() {
                        act = Some(Act::Change);
                    }
                    if small_btn(ui, icons, "delete", None, false, sel_ok).on_hover_text(tx.t("sim.ed.delTip")).clicked() {
                        act = Some(Act::Delete);
                    }
                    let mut pick = String::new();
                    egui::ComboBox::from_id_salt("sim-ed-ins")
                        .selected_text(format!("＋ {}", tx.t("sim.ed.insert")))
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut pick, "blank".into(), tx.t("sim.ed.insBlank"));
                            ui.selectable_value(&mut pick, "M0".into(), format!("M0 – {}", tx.t("sim.ed.insPause")));
                            ui.selectable_value(&mut pick, "F".into(), format!("F… – {}", tx.t("sim.ed.insFeed")));
                            ui.selectable_value(&mut pick, "G4".into(), format!("G4 P1 – {}", tx.t("sim.ed.insDwell")));
                            ui.separator();
                            ui.label(RichText::new(tx.t("sim.snTitle")).font(theme::font(9.2, W::Bold)).color(DIM));
                            for (id, _) in simedit::SNIPPETS {
                                ui.selectable_value(&mut pick, format!("sn:{id}"), tx.t(&format!("sim.sn.{id}")));
                            }
                        })
                        .response
                        .on_hover_text(tx.t("sim.ed.insTip"));
                    if !pick.is_empty() {
                        act = Some(Act::Insert(pick));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if small_btn(ui, icons, "xmark", None, false, true).on_hover_text(tx.t("sim.ed.cancelTip")).clicked() {
                            act = Some(Act::Cancel);
                        }
                        if theme::text_button(ui, icons, theme::Btn::Primary, Slot::Flow(vec2(96.0, 22.0)), Some("check"), &tx.t("sim.ed.apply"), apply_ok).clicked() {
                            act = Some(Act::Apply);
                        }
                    });
                });
            }
            // Hinweis, Meldung, Overrides (.sim-ed-note)
            if editing || !msg.is_empty() {
                ui.add_space(4.0);
                if editing {
                    ui.add(egui::Label::new(RichText::new(&hint).font(theme::font(9.2, W::Regular)).color(MUTED)).wrap());
                }
                if !msg.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&msg).font(theme::font(9.4, W::Semi)).color(WARNING)).wrap());
                }
                if show_ov {
                    ui.add(egui::Label::new(RichText::new(tx.t("sim.ed.ovHint")).font(theme::font(9.2, W::Regular)).color(MUTED)).wrap());
                    for (kind, key, now) in [("feed", "sim.ed.ovFeed", ov[0]), ("spindle", "sim.ed.ovSpindle", ov[2])] {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(RichText::new(tx.t(key)).font(theme::font(9.4, W::Bold)).color(TEXT));
                            for (label, step) in [("−10%", -10.0), ("100%", 100.0), ("+10%", 10.0)] {
                                if theme::text_button(ui, icons, theme::Btn::Secondary, Slot::Flow(vec2(46.0, 20.0)), None, label, true).clicked() {
                                    act = Some(Act::Ov(kind, if step == 100.0 { 100.0 } else { now + step }));
                                }
                            }
                            ui.label(RichText::new(format!("{} %", crate::jsmath::js_num(now))).font(theme::mono(9.4)).italics().color(MUTED));
                        });
                    }
                }
            }
            ui.add_space(2.0);
            let h = ui.available_height().max(60.0);
            let Some(d) = data.filter(|_| nlines > 0) else {
                ui.allocate_space(vec2(ui.available_width(), h));
                return;
            };
            let mut sa = egui::ScrollArea::vertical().id_salt("sim-code").auto_shrink([false, false]).max_height(h);
            if let Some(l) = scroll_to {
                let rows = (h / ROW_H).floor();
                sa = sa.vertical_scroll_offset((l as f32 - rows / 2.0).max(0.0) * ROW_H);
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            sa.show_rows(ui, ROW_H, nlines, |ui, range| {
                visible = (range.start, range.end);
                let w = ui.available_width();
                for i in range {
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
                    let p = ui.painter().clone();
                    let is_cur = started && cur_line == Some(i);
                    let done = started && cur_line.is_some_and(|c| i < c);
                    let is_hi = hi == Some(i);
                    let locked = editing && i < floor;
                    if is_cur {
                        p.rect_filled(rect, 0.0, CUR_BG);
                    } else if resp.hovered() {
                        p.rect_filled(rect, 0.0, Color32::from_white_alpha(10));
                    }
                    if is_hi {
                        p.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, ROW_H)), 0.0, sim3d::HILITE_COLOR);
                    }
                    // Haltepunkt: roter Punkt vor der Nummer (Nummer anklicken schaltet ihn); gesperrt: Schloss
                    let bp = breaks.contains(&(i as f64));
                    if bp {
                        p.circle_filled(pos2(rect.min.x + 9.0, rect.center().y), 3.5, Color32::from_rgb(0xff, 0x4d, 0x4d));
                    }
                    if locked {
                        icons.paint(ui.ctx(), &p, "lock", Rect::from_center_size(pos2(rect.min.x + 38.0, rect.center().y), egui::Vec2::splat(11.0)), DIM);
                    } else {
                        p.text(pos2(rect.min.x + 46.0, rect.center().y), Align2::RIGHT_CENTER, (i + 1).to_string(), theme::mono(9.6), if bp { Color32::from_rgb(0xff, 0x4d, 0x4d) } else { DIM });
                    }
                    // offenes Eingabefeld dieser Zeile
                    if let Some((row, buf, focus)) = input.as_mut().filter(|x| x.0 == i) {
                        let _ = row;
                        let tr = Rect::from_min_max(pos2(rect.min.x + 52.0, rect.min.y), rect.max);
                        let te = crate::theme::line(buf).font(theme::mono(10.2)).desired_width(tr.width()).margin(egui::Margin::symmetric(3, 0));
                        let r = ui.put(tr, te);
                        if *focus {
                            r.request_focus();
                            *focus = false;
                        }
                        if r.has_focus() {
                            let (dn, up) = ui.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp)));
                            if dn || up {
                                input_move = Some(i as i64 + if dn { 1 } else { -1 });
                            }
                        }
                        if r.lost_focus() {
                            input_done = Some(!ui.input(|i| i.key_pressed(Key::Escape)));
                        }
                        continue;
                    }
                    let raw = match draft {
                        Some(dr) => dr.get(i).map_or("", String::as_str),
                        None => line_of(&d.text, &d.starts, i),
                    };
                    let text = clean_line(raw);
                    let base = if is_cur {
                        Color32::WHITE
                    } else if is_hi {
                        HI_TEXT
                    } else if done || locked {
                        DONE_TEXT
                    } else {
                        MUTED
                    };
                    let g = p.layout_job(row_job(&text, base, (done || locked) && !is_cur));
                    let gpos = pos2(rect.min.x + 54.0, rect.center().y - g.size().y / 2.0);
                    // Erklärung zum Wort unter dem Zeiger (data-tip der App)
                    let mut resp = resp;
                    if let Some(at) = resp.hover_pos().filter(|q| q.x >= gpos.x) {
                        let c = g.cursor_from_pos(at - gpos).index.0;
                        let mut start = 0;
                        let tok = tokens(&text).into_iter().find(|(_, t)| {
                            let n = t.chars().count();
                            let hit = c >= start && c < start + n;
                            start += n;
                            hit
                        });
                        if let Some(tip) = tok.and_then(|(_, t)| crate::grefwin::tip_for_token(tx, t)) {
                            resp = resp.on_hover_text(tip);
                        }
                    }
                    p.with_clip_rect(rect.intersect(p.clip_rect())).galley(gpos, g, base);
                    if resp.double_clicked() {
                        dbl = Some(i);
                    } else if resp.clicked() {
                        if !editing && resp.interact_pointer_pos().is_some_and(|q| q.x < rect.min.x + 50.0) {
                            toggle_break = Some(i as f64);
                        } else {
                            clicked = Some(i);
                        }
                    }
                }
            });
        });
        self.sim.visible = visible;
        if let Some(done) = input_done {
            self.sim_ed_commit(done);
        }
        if let Some(to) = input_move {
            self.sim_ed_commit(true);
            let n = self.sim.ed.as_ref().map_or(0, |e| e.draft.len());
            if to >= 0 && (to as usize) < n {
                self.sim_ed_open(to as usize);
            }
        }
        if let Some(b) = toggle_break {
            let br = &mut self.sim.breaks;
            match br.iter().position(|x| *x == b) {
                Some(k) => {
                    br.remove(k);
                }
                None => br.push(b),
            }
        }
        if let Some(i) = clicked {
            self.sim_select(i, true);
        }
        if let Some(i) = dbl {
            if self.sim.ed.is_none() {
                self.sim_ed_enter();
            }
            if self.sim.ed.is_some() {
                self.sim_ed_open(i);
            }
        }
        match act {
            Some(Act::Ref) => self.sim.gref = Some(Default::default()),
            Some(Act::Toggle) => {
                if self.sim.ed.is_some() {
                    self.sim_ed_leave(true);
                } else {
                    self.sim_ed_enter();
                }
            }
            Some(Act::Undo) => self.sim_ed_undo(true),
            Some(Act::Redo) => self.sim_ed_undo(false),
            Some(Act::Change) => {
                if let Some(l) = sel {
                    self.sim_ed_open(l);
                }
            }
            Some(Act::Delete) => self.sim_ed_delete(),
            Some(Act::Insert(k)) => self.sim_ed_insert(&k),
            Some(Act::Apply) => self.sim_ed_apply(),
            Some(Act::Cancel) => self.sim_ed_leave(true),
            Some(Act::Ov(kind, to)) => self.ov_set(kind, to),
            None => {}
        }
    }
}
