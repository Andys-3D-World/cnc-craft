//! MAKRO-KNÖPFE IM REITER „MASCHINE → EXTRAS“ (wie src-ui/macroh.rs, macrow.rs, macroev.rs der App): Knöpfe, Rückfrage
//! beim ersten Mal und nach jeder Änderung, Fenster „Makros bearbeiten“ (prüfen, speichern, sichern, einlesen) und Makros
//! nach Ereignissen. Rechnung und Ablauf: macros.rs. Gespeichert wird nur im Probestück (natstore.rs, gleiche Schlüssel).
//!
//! Sicherheit: Ein laufendes Makro bricht man mit seinem Knopf oder mit Stopp ab – beides hält an und setzt zurück
//! (Flag `probing` in mach.rs). Nach einem Ereignis läuft nur ein harmloses Makro ohne Frage; die Frage hat „Abbrechen“
//! vorn. Nicht an einer echten Maschine ausprobiert.
use crate::macros::{self, Macro, Ran};
use crate::macrocalc::Vars;
use crate::mach::Home;
use crate::probeio::Pio;
use crate::spindle::SpUi;
use crate::jogkeys::KeyJog;
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{MUTED, TEXT, WARNING};
use crate::App;
use eframe::egui::{self, vec2, RichText};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

/// Zustand von Paket B3 (Makros, Spindel/Laser, Tastatur) – ein Feld im App
#[derive(Default)]
pub struct B3 {
    pub mac: MacroUi,
    pub sp: SpUi,
    pub keys: KeyJog,
    pub ov: crate::ovpanel::OvUi,
    pub hold: crate::holdjog::HoldUi,
}

struct Running {
    id: String,
    rx: Receiver<String>,
    h: JoinHandle<Ran>,
}

/// Frage vor dem Ausführen: Kennung, Ereignis (None = Klick)
#[derive(Clone)]
struct Ask {
    id: String,
    ev: Option<usize>,
}

struct Pending {
    which: usize,
    id: String,
    t0: Instant,
}

#[derive(Clone)]
struct Row {
    id: String,
    name: String,
    gcode: String,
    icon: String,
}

struct Editor {
    rows: Vec<Row>,
    before: Vec<Macro>,
    error: String,
}

#[derive(Default)]
pub struct MacroUi {
    loaded: bool,
    list: Vec<Macro>,
    ev: Value,
    vars: Arc<Mutex<Vars>>,
    running: Option<Running>,
    ask: Option<Ask>,
    pending: Option<Pending>,
    seen: macros::EvSeen,
    welcomes: u64,
    editor: Option<Editor>,
}

/// Was bei den Makros nur zu EINER Maschine gehört (slots.rs)
#[derive(Default)]
pub struct MacMach {
    vars: Arc<Mutex<Vars>>,
    welcomes: u64,
}

impl MacroUi {
    /// Andere Maschine: gemerkte Positionen tauschen. Ereignisse (verbunden, referenziert, Job fertig) zählen erst ab jetzt –
    /// vom Auswählen startet nie ein Makro, auch nicht für einen Job, der im Hintergrund fertig wurde
    pub fn swap_mach(&mut self, m: &mut MacMach, link: &crate::mach::Link) {
        std::mem::swap(&mut self.vars, &mut m.vars);
        std::mem::swap(&mut self.welcomes, &mut m.welcomes);
        (self.ask, self.pending) = (None, None);
        self.seen = macros::EvSeen { connected: link.connected(), homed: link.home_state() == Home::Homed, finished: link.finished };
    }
    fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let st = crate::settings::Settings::load();
        self.list = macros::sanitize(&st.json(macros::KEY).unwrap_or(Value::Null), false, &mut macros::new_id);
        self.ev = st.json(macros::KEY_EV).filter(Value::is_object).unwrap_or_else(|| json!({}));
    }
    /// Frage oder Bearbeiten-Fenster offen?
    pub fn dialog_open(&self) -> bool {
        self.ask.is_some() || self.editor.is_some()
    }
    /// läuft gerade ein Makro?
    pub fn running(&self) -> bool {
        self.running.is_some()
    }
    fn find(&self, id: &str) -> Option<&Macro> {
        (!id.is_empty()).then(|| self.list.iter().find(|m| m.id == id)).flatten()
    }
    fn save(&self) -> Result<(), String> {
        let mut own = crate::natstore::Store::load();
        own.set(macros::KEY, Value::Array(self.list.iter().map(Macro::to_json).collect()).to_string());
        own.set(macros::KEY_EV, self.ev.to_string());
        own.save()
    }
}

/// Zeilen aus dem Fenster → Makros; anderer Inhalt = beim nächsten Mal wieder fragen (collect_rows in macroh.rs)
fn collect_rows(rows: &[Row], before: &[Macro]) -> Vec<Macro> {
    rows.iter()
        .map(|r| {
            let gcode = r.gcode.replace("\r\n", "\n");
            let confirmed = before.iter().find(|m| m.id == r.id).is_some_and(|m| m.confirmed && m.gcode == gcode);
            let icon = if macros::MACRO_ICONS.contains(&r.icon.as_str()) { r.icon.clone() } else { String::new() };
            Macro { id: r.id.clone(), name: r.name.trim().to_string(), gcode, confirmed, icon }
        })
        .collect()
}

/// Fehlertext fürs Speichern (save_error in macroh.rs)
fn save_error(list: &[Macro], tx: &Texts) -> Option<String> {
    for m in list {
        if m.name.is_empty() {
            return Some(tx.t("macro.err.noName"));
        }
        let (p, line) = macros::macro_problem(&m.gcode);
        if !p.is_empty() {
            return Some(tx.tv(&format!("macro.err.{p}"), &[("line", line), ("name", m.name.clone())]));
        }
        if let Some(l) = macros::calc_problem(&m.gcode) {
            return Some(tx.tv("macro.err.calc", &[("line", l), ("name", m.name.clone())]));
        }
    }
    None
}

impl App {
    /// warum gerade kein Makro laufen darf ("" = darf)
    fn macro_blocked(&self) -> &'static str {
        let busy = self.probe.busy() || self.runner.busy();
        macros::macro_block(self.link.connected(), self.link.watch.snap().state.as_str(), self.link.has_job(), busy)
    }

    /// jedes Bild: Meldungen, Ende, gemerkte Werte vergessen, Ereignisse
    pub fn macro_poll(&mut self, ctx: &egui::Context) {
        self.b3.mac.load();
        if let Some(r) = &self.b3.mac.running {
            let lines: Vec<String> = r.rx.try_iter().collect();
            for l in lines {
                self.log(l);
            }
        }
        if self.b3.mac.running.as_ref().is_some_and(|r| r.h.is_finished()) {
            let r = self.b3.mac.running.take().unwrap();
            for l in r.rx.try_iter() {
                self.log(l);
            }
            self.link.probing.store(false, Ordering::SeqCst);
            if let Ok(Ran::Cancelled) = r.h.join() {
                self.log(self.tx.t("macro.cancelled"));
            }
        } else if self.b3.mac.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        // Verbindung weg oder Board neu gestartet: gemerkte Positionen gelten nicht mehr
        let conn = self.link.connected();
        if !conn || self.link.welcomes != self.b3.mac.welcomes {
            self.b3.mac.welcomes = self.link.welcomes;
            if let Ok(mut v) = self.b3.mac.vars.lock() {
                v.clear();
            }
        }
        // Ereignisse
        let now = macros::EvSeen { connected: conn, homed: self.link.home_state() == Home::Homed, finished: self.link.finished };
        let fired = macros::events_between(&self.b3.mac.seen, &now);
        self.b3.mac.seen = now;
        if !conn {
            self.b3.mac.pending = None;
        }
        for which in fired {
            let id = macros::chosen(Some(&self.b3.mac.ev), macros::EVENTS[which].0);
            if self.b3.mac.find(&id).is_some() {
                // ein neueres Ereignis ersetzt ein wartendes
                self.b3.mac.pending = Some(Pending { which, id, t0: Instant::now() });
            }
        }
        if let Some(p) = &self.b3.mac.pending {
            let dialog = self.b3.mac.ask.is_some() || self.b3.mac.editor.is_some();
            let blocked = !self.macro_blocked().is_empty() || self.b3.mac.running();
            match macros::event_ready(p.t0.elapsed(), &self.link.watch.snap().state, blocked, dialog) {
                None => self.b3.mac.pending = None,
                Some(false) => ctx.request_repaint_after(std::time::Duration::from_millis(300)),
                Some(true) => {
                    let (which, id) = (p.which, p.id.clone());
                    self.b3.mac.pending = None;
                    match self.b3.mac.find(&id) {
                        Some(m) if macros::harmless(&m.gcode) => self.macro_start(&id),
                        Some(_) => self.b3.mac.ask = Some(Ask { id, ev: Some(which) }),
                        None => {}
                    }
                }
            }
        }
        self.macro_dialogs(ctx);
    }

    /// Makro im eigenen Faden starten (Prüfungen sind gemacht)
    fn macro_start(&mut self, id: &str) {
        let Some(m) = self.b3.mac.find(id).cloned() else { return };
        let Some(h) = self.link.any_handle() else {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        };
        let (tx, rx) = channel::<String>();
        let io = Pio::new(h, self.link.watch.clone(), self.link.stop_counter(), Texts::new(&self.tx.lang), Box::new(move |s| {
            let _ = tx.send(s);
        }));
        // Stopp hält jetzt an und setzt danach zurück (cancelMacro der App)
        self.link.probing.store(true, Ordering::SeqCst);
        let vars = self.b3.mac.vars.clone();
        let lines = macros::macro_lines(&m.gcode);
        let name = m.name.clone();
        let h = std::thread::spawn(move || macros::run(&io, &name, &lines, &vars));
        self.b3.mac.running = Some(Running { id: m.id, rx, h });
    }

    /// Klick auf einen Makro-Knopf (click in macroh.rs)
    fn macro_click(&mut self, id: &str) {
        if let Some(r) = &self.b3.mac.running {
            if r.id == id {
                // abbrechen: Halt, dann Reset (mach.rs, Flag probing); der Ablauf schickt danach nichts mehr
                if let Err(e) = self.link.stop() {
                    self.err_line(e);
                }
            }
            return;
        }
        let why = self.macro_blocked();
        if !why.is_empty() {
            self.log(self.tx.t(&format!("macro.block.{why}")));
            return;
        }
        let Some(m) = self.b3.mac.find(id).cloned() else { return };
        let (p, line) = macros::macro_problem(&m.gcode);
        if !p.is_empty() {
            self.log(self.tx.tv(&format!("macro.err.{p}"), &[("line", line), ("name", m.name)]));
            return;
        }
        if let Some(l) = macros::calc_problem(&m.gcode) {
            self.log(self.tx.tv("macro.err.calc", &[("line", l), ("name", m.name)]));
            return;
        }
        if !m.confirmed {
            self.b3.mac.ask = Some(Ask { id: id.to_string(), ev: None });
            return;
        }
        self.macro_start(id);
    }

    /// Rückfrage (Klick: einmal je Inhalt; Ereignis: jedes Mal) und das Bearbeiten-Fenster
    fn macro_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(ask) = self.b3.mac.ask.clone() {
            let Some(m) = self.b3.mac.find(&ask.id).cloned() else {
                self.b3.mac.ask = None;
                return;
            };
            let lines = macros::macro_lines(&m.gcode).join("\n");
            let text = match ask.ev {
                None => self.tx.t("macro.confirmText"),
                Some(w) => self.tx.tv("macro.ev.ask", &[("when", self.tx.t(macros::EVENTS[w].1))]),
            };
            let mut answer: Option<bool> = None;
            egui::Modal::new(egui::Id::unique("macro-ask")).show(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label(RichText::new(self.tx.tv("macro.confirmTitle", &[("name", m.name.clone())])).font(theme::font(11.5, W::Bold)).color(TEXT));
                ui.add_space(6.0);
                ui.add(egui::Label::new(text).wrap());
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                    ui.label(RichText::new(lines).monospace());
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    // Abbrechen zuerst: Enter startet nie etwas
                    if ui.button(RichText::new(self.tx.t("dlg.cancel")).strong()).clicked() {
                        answer = Some(false);
                    }
                    if ui.button(self.tx.t("macro.confirmRun")).clicked() {
                        answer = Some(true);
                    }
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
            });
            match answer {
                Some(false) => self.b3.mac.ask = None,
                Some(true) => {
                    self.b3.mac.ask = None;
                    // während die Frage offen war, kann sich alles geändert haben
                    let why = self.macro_blocked();
                    if !why.is_empty() || self.b3.mac.running() {
                        let k = if why.is_empty() { "busy" } else { why };
                        self.log(self.tx.t(&format!("macro.block.{k}")));
                    } else {
                        if ask.ev.is_none() {
                            if let Some(x) = self.b3.mac.list.iter_mut().find(|x| x.id == ask.id) {
                                x.confirmed = true;
                            }
                            if let Err(e) = self.b3.mac.save() {
                                self.log(self.tx.tv("nat.errSave", &[("e", e)]));
                            }
                        }
                        self.macro_start(&ask.id);
                    }
                }
                None => {}
            }
        }
        self.macro_editor(ctx);
    }

    /// Maschine → Extras
    pub fn machine_extra_tab(&mut self, ui: &mut egui::Ui) {
        self.b3.mac.load();
        // not-ruida not-k40
        if !matches!(self.proto_now(), "ruida" | "k40") || self.b3.mac.running() {
            let t = self.tx.t("macro.section");
            crate::rpsect::show(ui, "macro.section", &t, true, |ui| self.macro_body(ui));
        }
        // darunter Werkstatt-Geräte und überwachter Ordner (watchwin.rs)
        self.machine_extra_rest(ui);
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new(self.tx.t("nat.machUntested")).font(theme::font(9.1, W::Regular)).color(WARNING)).wrap());
    }

    fn macro_body(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        let running = self.b3.mac.running.as_ref().map(|r| r.id.clone());
        let blocked = !self.macro_blocked().is_empty();
        let list = self.b3.mac.list.clone();
        let mut clicked: Option<String> = None;
        for pair in list.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let bw = (w - 4.0) / 2.0;
                for m in pair {
                    let mine = running.as_deref() == Some(m.id.as_str());
                    let on = if running.is_some() { mine } else { !blocked };
                    let label = if mine { format!("■ {}", m.name) } else { m.name.clone() };
                    let kind = if mine { Btn::Danger } else { Btn::Secondary };
                    let icon = (!mine && !m.icon.is_empty()).then_some(m.icon.as_str());
                    let r = theme::text_button(ui, &mut self.icons, kind, Slot::Flow(vec2(bw, 26.0)), icon, &label, on);
                    // zeigt immer, was der Knopf schickt
                    if r.on_hover_text(macros::macro_lines(&m.gcode).join("\n")).clicked() {
                        clicked = Some(m.id.clone());
                    }
                }
            });
        }
        if list.is_empty() {
            ui.add(egui::Label::new(RichText::new(self.tx.t("macro.empty")).font(theme::font(9.6, W::Regular)).color(MUTED)).wrap());
        }
        let label = self.tx.t("macro.edit");
        if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 24.0)), Some("pencil"), &label, running.is_none()).on_hover_text(self.tx.t("macro.editTip")).clicked() {
            let before = self.b3.mac.list.clone();
            let rows = before.iter().map(|m| Row { id: m.id.clone(), name: m.name.clone(), gcode: m.gcode.clone(), icon: m.icon.clone() }).collect();
            self.b3.mac.editor = Some(Editor { rows, before, error: String::new() });
        }
        if let Some(id) = clicked {
            self.macro_click(&id);
        }
        // Makro nach einem Ereignis
        if !list.is_empty() {
            crate::rpsect::sub(ui, &self.tx.t("macro.ev.title"));
            let mut changed = false;
            for (ev, key) in macros::EVENTS {
                let cur = macros::chosen(Some(&self.b3.mac.ev), ev);
                let cur = if self.b3.mac.find(&cur).is_some() { cur } else { String::new() };
                let mut sel = cur.clone();
                let shown = self.b3.mac.find(&cur).map(|m| m.name.clone()).unwrap_or_else(|| self.tx.t("macro.ev.none"));
                crate::rpsect::plain_row(ui, &self.tx.t(key), &self.tx.t("macro.ev.tip"), |ui| {
                    crate::rpsect::combo(("macro-ev", ev)).selected_text(crate::rpsect::combo_text(shown)).width(120.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut sel, String::new(), self.tx.t("macro.ev.none"));
                        for m in &list {
                            ui.selectable_value(&mut sel, m.id.clone(), m.name.clone());
                        }
                    });
                });
                if sel != cur {
                    self.b3.mac.ev[ev] = json!(sel);
                    changed = true;
                }
            }
            if changed {
                if let Err(e) = self.b3.mac.save() {
                    self.log(self.tx.tv("nat.errSave", &[("e", e)]));
                }
            }
        }
    }

    /// Fenster „Makros bearbeiten“ (macrow.rs der App)
    fn macro_editor(&mut self, ctx: &egui::Context) {
        let Some(mut ed) = self.b3.mac.editor.take() else { return };
        let mut open = true;
        let mut close = false;
        let mut save = false;
        let mut export = false;
        let mut import = false;
        let tx = &self.tx;
        let icons = &mut self.icons;
        crate::theme::window(tx.t("macro.edit")).id(egui::Id::unique("macro-editor")).open(&mut open).collapsible(false).default_width(520.0).show(ctx, |ui| {
            ui.add(egui::Label::new(RichText::new(tx.t("macro.editHint")).color(MUTED)).wrap());
            ui.add_space(4.0);
            ui.label(RichText::new(tx.t("macro.calcTitle")).strong());
            ui.add(egui::Label::new(RichText::new(crate::texts::plain(&tx.t("macro.calcHint"))).color(MUTED)).wrap());
            ui.add_space(6.0);
            let mut up: Option<usize> = None;
            let mut remove: Option<usize> = None;
            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                for (i, r) in ed.rows.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut r.name).char_limit(macros::MACRO_NAME_MAX).hint_text(tx.t("macro.namePh")).desired_width(220.0));
                        // Symbol wählen: Raster aus Symbolen, der gewählte steht im Feld
                        let shown = if r.icon.is_empty() { tx.t("macro.iconNone") } else { String::new() };
                        let combo = egui::ComboBox::from_id_salt(("macro-icon", i)).selected_text(shown).width(60.0).show_ui(ui, |ui| {
                            ui.set_min_width(7.0 * 28.0);
                            ui.selectable_value(&mut r.icon, String::new(), tx.t("macro.iconNone"));
                            ui.horizontal_wrapped(|ui| {
                                ui.set_max_width(7.0 * 28.0);
                                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                for n in macros::MACRO_ICONS {
                                    let (rect, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::click());
                                    if r.icon == n || resp.hovered() {
                                        ui.painter().rect_filled(rect, 4.0, theme::BG_PANEL2);
                                    }
                                    icons.paint(ui.ctx(), ui.painter(), n, rect.shrink(3.0), if r.icon == n { theme::ACCENT } else { TEXT });
                                    if resp.clicked() {
                                        r.icon = n.to_string();
                                        ui.close();
                                    }
                                }
                            });
                        });
                        if !r.icon.is_empty() {
                            let rr = combo.response.rect;
                            let at = egui::Rect::from_center_size(egui::pos2(rr.left() + 16.0, rr.center().y), vec2(16.0, 16.0));
                            icons.paint(ui.ctx(), ui.painter(), &r.icon, at, TEXT);
                        }
                        combo.response.on_hover_text(tx.t("macro.iconTip"));
                        if ui.add_enabled(i > 0, egui::Button::new("↑")).on_hover_text(tx.t("macro.up")).clicked() {
                            up = Some(i);
                        }
                        if ui.button("×").on_hover_text(tx.t("macro.remove")).clicked() {
                            remove = Some(i);
                        }
                    });
                    ui.add(egui::TextEdit::multiline(&mut r.gcode).code_editor().desired_rows(3).desired_width(f32::INFINITY).char_limit(macros::MACRO_GCODE_MAX));
                    ui.add_space(6.0);
                }
            });
            if let Some(i) = up {
                ed.rows.swap(i, i - 1);
            }
            if let Some(i) = remove {
                ed.rows.remove(i);
            }
            if !ed.error.is_empty() {
                ui.label(RichText::new(&ed.error).color(theme::DANGER));
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(ed.rows.len() < macros::MACRO_MAX, egui::Button::new(format!("+ {}", tx.t("macro.add")))).clicked() {
                    ed.rows.push(Row { id: macros::new_id(), name: String::new(), gcode: String::new(), icon: String::new() });
                }
                if ui.button(tx.t("macro.import")).clicked() {
                    import = true;
                }
                if ui.button(tx.t("macro.export")).clicked() {
                    export = true;
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(tx.t("dlg.cancel")).clicked() {
                    close = true;
                }
                if ui.button(RichText::new(tx.t("macro.save")).strong()).clicked() {
                    save = true;
                }
            });
        });
        if !open || close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        if save {
            let list = collect_rows(&ed.rows, &ed.before);
            if let Some(e) = save_error(&list, &self.tx) {
                ed.error = e;
            } else {
                self.b3.mac.list = list;
                match self.b3.mac.save() {
                    Ok(()) => return,
                    Err(e) => ed.error = self.tx.tv("nat.errSave", &[("e", e)]),
                }
            }
        }
        if export {
            let list = collect_rows(&ed.rows, &ed.before);
            if let Some(p) = crate::filedlg::FileDialog::new().add_filter("JSON", &["json"]).set_file_name("cnc-craft-macros.json").save_file() {
                match std::fs::write(&p, macros::build_file(&list, "CNC Craft")) {
                    Ok(()) => self.log(self.tx.tv("macro.exported", &[("n", list.len().to_string())])),
                    Err(e) => ed.error = e.to_string(),
                }
            }
        }
        if import {
            if let Some(p) = crate::filedlg::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                let text = std::fs::read_to_string(&p).unwrap_or_default();
                match macros::parse_file(&text, &mut macros::new_id) {
                    Ok(add) => {
                        let room = macros::MACRO_MAX.saturating_sub(ed.rows.len());
                        let n = add.len().min(room);
                        ed.rows.extend(add.into_iter().take(room).map(|m| Row { id: m.id, name: m.name, gcode: m.gcode, icon: m.icon }));
                        self.log(self.tx.tv("macro.imported", &[("n", n.to_string())]));
                        ed.error.clear();
                    }
                    Err(_) => ed.error = self.tx.t("macro.err.file"),
                }
            }
        }
        self.b3.mac.editor = Some(ed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::LANGS;

    #[test]
    fn rows_keep_confirmation_only_for_the_same_content() {
        let before = vec![
            Macro { id: "a".into(), name: "A".into(), gcode: "G0 X0".into(), confirmed: true, icon: String::new() },
            Macro { id: "b".into(), name: "B".into(), gcode: "G0 X1".into(), confirmed: true, icon: String::new() },
        ];
        let rows = vec![
            Row { id: "a".into(), name: " A ".into(), gcode: "G0 X0".into(), icon: String::new() },
            Row { id: "b".into(), name: "B".into(), gcode: "G0 X2".into(), icon: String::new() },
            Row { id: "c".into(), name: "C".into(), gcode: "M5".into(), icon: String::new() },
        ];
        let got = collect_rows(&rows, &before);
        assert_eq!(got.iter().map(|m| (m.name.as_str(), m.confirmed)).collect::<Vec<_>>(), [("A", true), ("B", false), ("C", false)]);
        let tx = Texts::new("en");
        assert!(save_error(&got, &tx).is_none());
        let bad = vec![Macro { id: "x".into(), name: "X".into(), gcode: "G0 X1 ?".into(), confirmed: false, icon: String::new() }];
        assert!(save_error(&bad, &tx).unwrap().contains("swallows"));
        let calc = vec![Macro { id: "x".into(), name: "X".into(), gcode: "G0 X[1 +".into(), confirmed: false, icon: String::new() }];
        assert!(save_error(&calc, &tx).unwrap().contains("square"));
    }

    #[test]
    fn macro_texts_exist_in_every_language() {
        let keys = [
            "macro.section", "macro.empty", "macro.edit", "macro.editTip", "macro.editHint", "macro.add", "macro.import", "macro.export", "macro.save",
            "macro.namePh", "macro.up", "macro.remove", "macro.confirmTitle", "macro.confirmText", "macro.confirmRun", "macro.start", "macro.done",
            "macro.stopped", "macro.cancelled", "macro.exported", "macro.imported", "macro.block.noConn", "macro.block.job", "macro.block.alarm",
            "macro.block.busy", "macro.block.state", "macro.err.noName", "macro.err.empty", "macro.err.chars", "macro.err.long", "macro.err.size",
            "macro.err.file", "macro.err.calc", "macro.calcErr", "macro.calc.syntax", "macro.calc.unknown", "macro.calc.math", "macro.calc.long",
            "macro.calcTitle", "macro.calcHint", "macro.ev.title", "macro.ev.tip", "macro.ev.connect", "macro.ev.homed", "macro.ev.done", "macro.ev.none",
            "macro.ev.ask", "dlg.cancel", "nat.errSave",
        ];
        for (lang, _) in LANGS {
            let tx = Texts::new(lang);
            for k in keys {
                assert!(tx.has(k), "{lang}: {k}");
            }
        }
    }
}
