//! GAMEPAD-ABSCHNITT IM PROBESTÜCK (Maschine → Verbinden) – wie src-ui/gamepadw.rs + src-wasm/gamepadui.rs (ein/aus,
//! Zustand, Live-Anzeige, Totmann, Tempo, Totzone, Belegung) und die Teile von src/gamepad.ts, die im Fenster bleiben
//! (stopNow, confirmStart, Befehle der Knöpfe). Gefahren wird im Faden von gpadio.rs.
//!
//! Einstellungen wie die App unter `cnc_craft_gamepad` (gelesen aus den App-Einstellungen, geschrieben nur in
//! trial-settings.json). Der Gamepad-Name kommt vom Gerät: nur als Text gezeigt.
//! NICHT an einer echten Maschine ausprobiert.
use crate::rpsect;
use crate::gpadio::{self, Ctx, Out, Shared, View};
use crate::jogrules::{self, ACTIONS, SPEED_LEVELS};
use crate::settings::Settings;
use crate::theme::{MUTED, SUCCESS, WARNING};
use crate::App;
use eframe::egui::{self, RichText};
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct GpadUi {
    sh: Arc<Shared>,
    rx: Option<Receiver<Out>>,
    started: bool,
    cfg: Option<Value>,
    /// Abschnitt zuletzt gezeigt (offen) – dann auch bei „aus“ lesen
    shown: Option<Instant>,
    confirming: bool,
    fields: [String; 3],
}

impl Default for GpadUi {
    fn default() -> Self {
        GpadUi { sh: Arc::new(Shared::default()), rx: None, started: false, cfg: None, shown: None, confirming: false, fields: Default::default() }
    }
}

impl Drop for GpadUi {
    fn drop(&mut self) {
        self.sh.quit.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Zustandszeile (gpView in gamepadui.rs): Schlüssel und ob grün
pub fn status_key(v: &View, enabled: bool) -> (String, bool) {
    if v.pad.is_none() {
        ("gp.st.noPad".into(), false)
    } else if !enabled {
        ("gp.st.off".into(), false)
    } else if let Some(r) = v.reason {
        (format!("gp.why.{r}"), false)
    } else if v.driving {
        ("gp.st.driving".into(), true)
    } else {
        ("gp.st.ready".into(), true)
    }
}

/// button_label der App ohne die PlayStation-Zeichen (✕ ○ □ △ haben in den Schriften des Probestücks kein Zeichen)
pub fn label(i: f64) -> String {
    let l = jogrules::button_label(i);
    match l.split_once(" / ") {
        Some((a, b)) if b.chars().any(|c| "✕○□△".contains(c)) => a.to_string(),
        _ => l,
    }
}

impl App {
    fn gpad_cfg(&mut self) -> Value {
        if self.gp.cfg.is_none() {
            self.gp.cfg = Some(jogrules::normalize_config(Settings::load().json(gpadio::KEY).as_ref()));
        }
        self.gp.cfg.clone().unwrap_or_else(jogrules::default_config)
    }
    fn gpad_set_cfg(&mut self, next: Value) {
        let c = jogrules::normalize_config(Some(&next));
        self.gp.cfg = Some(c.clone());
        crate::rpanel::store_keys(self, &[(gpadio::KEY, c.to_string())]);
    }

    /// Lage für den Takt (context() der App)
    fn gpad_ctx(&mut self, ctx: &egui::Context) -> Ctx {
        let cfg = self.gpad_cfg();
        let connected = self.link.connected();
        let grbl = connected && crate::run::grbl_family(self.link.firmware.as_deref(), self.link.last_status.is_some());
        let job = self.link.job.is_some() || self.link.has_job();
        let home = self.link.home_state();
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false) && i.viewport().minimized != Some(true));
        let dialog = self.gp.confirming || ctx.memory(|m| m.top_modal_layer().is_some()) || self.runner.busy();
        Ctx {
            cfg,
            wanted: self.gp.shown.is_some_and(|t| t.elapsed() < Duration::from_millis(500)),
            connected,
            protocol: if grbl { "grbl".into() } else { "other".into() },
            job_active: job,
            job_paused: self.link.job.as_ref().is_some_and(|j| j.paused),
            job_loaded: self.runner.job.as_ref().is_some_and(|j| !j.lines.is_empty()),
            busy: self.tc.busy() || self.probe.busy() || self.places.busy(),
            dialog,
            focused,
            bed: (self.project.bed[0], self.project.bed[1]),
            homed: !matches!(home, crate::mach::Home::Lost),
            unsure: self.link.firmware.as_deref() == Some("FluidNC") && !matches!(home, crate::mach::Home::Homed),
            at: Instant::now(),
        }
    }

    /// Verbindung der ausgewählten Maschine an den Takt geben
    fn gpad_conn(&mut self) {
        if let Ok(mut s) = self.gp.sh.conn.lock() {
            *s = self.link.handle().map(|m| (m, self.link.watch.clone(), self.link.stop_counter()));
        }
    }

    /// Andere Maschine ausgewählt (slots.rs): gedrückte Knöpfe und die offene Rückfrage galten der alten
    pub(crate) fn gpad_switch(&mut self) {
        self.gp.confirming = false;
        self.gpad_conn();
        if let Some(r) = &self.gp.rx {
            r.try_iter().for_each(drop);
        }
    }

    /// jedes Bild: Lage an den Faden, Meldungen und Befehle von ihm, Rückfrage „Job starten?“
    pub(crate) fn gpad_frame(&mut self, ctx: &egui::Context) {
        let c = self.gpad_ctx(ctx);
        let enabled = c.cfg["enabled"] == json!(true);
        if (enabled || c.wanted) && !self.gp.started {
            let (tx, rx) = channel();
            let cx = ctx.clone();
            gpadio::spawn(self.gp.sh.clone(), tx, Box::new(move || cx.request_repaint()));
            self.gp.rx = Some(rx);
            self.gp.started = true;
        }
        if !self.gp.started {
            return;
        }
        self.gpad_conn();
        if let Ok(mut s) = self.gp.sh.ctx.lock() {
            *s = Some(c.clone());
        }
        // der Takt braucht einen frischen Stand (sonst gilt das Fenster als „nicht vorn“ und die Fahrt hält an)
        // ohne verbundene Maschine fährt nichts: dann keine Bilder nur dafür (der Faden weckt das Fenster selbst)
        if c.wanted || (enabled && self.link.connected()) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let outs: Vec<Out> = self.gp.rx.as_ref().map(|r| r.try_iter().collect()).unwrap_or_default();
        for o in outs {
            match o {
                Out::Log(s) => {
                    let p: Vec<&str> = s.split('|').collect();
                    let v = |i: usize| p.get(i).copied().unwrap_or("").to_string();
                    let m = match p[0] {
                        "gp.speedLog" => self.tx.tv("gp.speedLog", &[("p", v(1)), ("f", v(2))]),
                        "hj.travelEdge" => self.tx.tv("hj.travelEdge", &[("axis", v(1))]),
                        "jog.atEdge" | "jog.toEdge" => self.tx.tv(p[0], &[("axis", v(1)), ("b", v(2))]),
                        k => self.tx.t(k),
                    };
                    self.log(m);
                }
                // inzwischen eine andere Maschine ausgewählt: der Knopf galt der alten – nie der neuen schicken
                Out::Action(a, w) => {
                    let mine = match &w {
                        Some(w) => Arc::ptr_eq(w, &self.link.watch),
                        None => self.link.handle().is_none(),
                    };
                    if mine {
                        self.gpad_action(&a, &c);
                    }
                }
            }
        }
        self.gpad_confirm(ctx);
    }

    fn gpad_action(&mut self, a: &str, c: &Ctx) {
        let r = match a {
            // stopNow: Werkzeugwechsel/Antasten abbrechen, Job anhalten, sonst Jog-Abbruch bzw. Halt
            "hold" => {
                if c.job_active && !(self.tc.busy() || self.probe.busy()) {
                    if c.job_paused { Ok(()) } else { self.link.pause() }
                } else {
                    // ohne Job wie der Stopp-Knopf (link.stop): Referenzfahrt nur mit Reset, Fahrt/Makro Halt und Reset,
                    // Jog-Abbruch beim Jog; Werkzeugwechsel/Antasten brechen ab. Früher: bei „Home“ gar nichts, bei „Run“
                    // nur ein Halt, nach dem ein Makro weiterlief
                    self.machine_stop();
                    Ok(())
                }
            }
            "pause" | "resume" => {
                if c.job_active {
                    if c.job_paused { self.link.resume() } else { self.link.pause() }
                } else {
                    self.link.resume()
                }
            }
            "start" => {
                self.gp.confirming = true;
                Ok(())
            }
            "home" => self.link.send("$H"),
            "zeroXY" => {
                if self.project.bed_mode(self.project.active) == "lathe" {
                    self.log(self.tx.t("lathe.noMove"));
                    Ok(())
                } else {
                    self.link.note_zero([true, true, false]);
                    self.link.send("G10 L20 P0 X0 Y0")
                }
            }
            "zeroZ" => {
                self.link.note_zero([false, false, true]);
                self.link.send("G10 L20 P0 Z0")
            }
            _ => Ok(()),
        };
        if let Err(e) = r {
            self.err_line(e);
        }
    }

    /// Job-Start nur nach Bestätigung auf dem Bildschirm (confirmStart der App)
    fn gpad_confirm(&mut self, ctx: &egui::Context) {
        if !self.gp.confirming {
            return;
        }
        let n = self.runner.job.as_ref().map(|j| j.lines.len()).unwrap_or(0);
        let tx = &self.tx;
        let mut res = None;
        egui::Modal::new(egui::Id::unique("gp-start")).show(ctx, |ui| {
            ui.set_max_width(400.0);
            ui.label(RichText::new(tx.t("gp.startTitle")).strong());
            ui.add_space(6.0);
            ui.add(egui::Label::new(tx.tv("gp.startText", &[("n", n.to_string())])).wrap());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(tx.t("dlg.cancel")).clicked() {
                    res = Some(false);
                }
                if ui.button(RichText::new(tx.t("rp.start")).strong()).clicked() {
                    res = Some(true);
                }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            res = Some(false);
        }
        let Some(go) = res else { return };
        self.gp.confirming = false;
        if !go {
            return;
        }
        // während das Fenster offen war, kann sich alles geändert haben
        let c = self.gpad_ctx(ctx);
        let state = self.link.state.split(':').next().unwrap_or("").to_string();
        let cj = json!({ "connected": c.connected, "protocol": c.protocol, "state": state, "jobActive": c.job_active,
            "jobPaused": c.job_paused, "jobLoaded": c.job_loaded, "busy": c.busy, "dialog": false, "focused": true });
        if jogrules::resolve_action("startPause", &cj, true).as_deref() != Some("start") {
            self.log(self.tx.t("gp.startGone"));
            return;
        }
        // der gewöhnliche Start (Prüfungen, $$, Nullpunkt, Grenzen, Checkliste) – nichts wird übersprungen
        self.start_click();
    }

    /// Abschnitt „Gamepad“ (Maschine → Verbinden)
    pub(crate) fn gpad_section(&mut self, ui: &mut egui::Ui) {
        let mut cfg = self.gpad_cfg();
        let view = self.gp.sh.view.lock().map(|v| v.clone()).unwrap_or_default();
        let mut next: Option<Value> = None;
        let tx = &self.tx;
        let r = rpsect::show(ui, "gp.title", &tx.t("gp.title"), true, |ui| {
            rpsect::hint(ui, &tx.t("gp.intro"), MUTED);
            let mut on = cfg["enabled"] == json!(true);
            if rpsect::check(ui, &tx.t("gp.enable"), &mut on, true).changed() {
                cfg["enabled"] = json!(on);
                next = Some(cfg.clone());
            }
            let (key, good) = status_key(&view, on);
            let text = if key == "gp.st.ready" { tx.tv(&key, &[("b", label(cfg["deadman"].as_f64().unwrap_or(4.0)))]) } else { tx.t(&key) };
            ui.add(egui::Label::new(RichText::new(text).color(if good { SUCCESS } else { WARNING })).wrap());
            if let Some(p) = &view.pad {
                ui.label(RichText::new(p.id.clone()).color(MUTED).small());
                // Live: gedrückte Knöpfe hell, Achsen als Balken
                ui.horizontal_wrapped(|ui| {
                    for (i, b) in p.buttons.iter().enumerate() {
                        let t = RichText::new(i.to_string()).monospace();
                        ui.label(if *b { t.strong().color(SUCCESS) } else { t.color(MUTED) });
                    }
                });
                for a in &p.axes {
                    let a = if a.is_finite() { a.clamp(-1.0, 1.0) } else { 0.0 };
                    ui.add(egui::ProgressBar::new((a + 1.0) / 2.0).desired_height(6.0));
                }
                if !p.standard {
                    ui.add(egui::Label::new(RichText::new(tx.t("gp.nonStandard")).color(MUTED).small()).wrap());
                }
            }
            rpsect::sub(ui, &tx.t("gp.moveHead"));
            let pick = |ui: &mut egui::Ui, id: &str, cur: f64, none: bool| -> Option<f64> {
                let mut v = cur;
                let shown = if cur < 0.0 { "–".to_string() } else { label(cur) };
                rpsect::combo(("gp-btn", id)).width(110.0).selected_text(rpsect::combo_text(shown)).show_ui(ui, |ui| {
                    if none {
                        ui.selectable_value(&mut v, -1.0, "–");
                    }
                    for i in 0..20 {
                        ui.selectable_value(&mut v, i as f64, label(i as f64));
                    }
                });
                (v != cur).then_some(v)
            };
            rpsect::plain_row(ui, &tx.t("gp.deadman"), &tx.t("gp.deadmanTip"), |ui| {
                if let Some(b) = pick(ui, "deadman", cfg["deadman"].as_f64().unwrap_or(4.0), false) {
                    next = Some(jogrules::assign_button(&cfg, "deadman", b));
                }
            });
            let fields = [("gp.maxFeed", "gp.maxFeedTip", "maxFeed", 1.0), ("gp.maxFeedZ", "gp.maxFeedZTip", "maxFeedZ", 1.0), ("gp.deadzone", "gp.deadzoneTip", "deadzone", 100.0)];
            for (i, (label, tip, key, k)) in fields.iter().enumerate() {
                rpsect::plain_row(ui, &tx.t(label), &tx.t(tip), |ui| {
                    let cur = crate::jsmath::js_num(crate::jsmath::js_round(cfg[*key].as_f64().unwrap_or(0.0) * k * 1000.0) / 1000.0);
                    let id = egui::Id::unique(("gp-field", i));
                    let focused = crate::calcnum::typing(ui, id);
                    if !focused {
                        self.gp.fields[i] = cur.clone();
                    }
                    let r = ui.add(rpsect::field(&mut self.gp.fields[i]).id(id));
                    if r.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        let v = crate::importdxf::parse_float(self.gp.fields[i].trim());
                        if v.is_finite() {
                            let mut c = cfg.clone();
                            c[*key] = json!(v / k);
                            next = Some(c);
                        }
                    }
                });
            }
            let f = SPEED_LEVELS[view.level.min(SPEED_LEVELS.len() - 1)];
            let r = |x: f64| crate::jsmath::js_num(crate::jsmath::js_round(x));
            ui.label(RichText::new(tx.tv("gp.speed", &[("p", crate::jsmath::js_num(f * 100.0)), ("f", r(f * cfg["maxFeed"].as_f64().unwrap_or(0.0))), ("z", r(f * cfg["maxFeedZ"].as_f64().unwrap_or(0.0)))])).color(MUTED).small());
            rpsect::sub(ui, &tx.t("gp.buttonsHead"));
            for a in ACTIONS {
                rpsect::plain_row(ui, &tx.t(&format!("gp.act.{a}")), "", |ui| {
                    if let Some(b) = pick(ui, a, cfg["buttons"][a].as_f64().unwrap_or(-1.0), true) {
                        next = Some(jogrules::assign_button(&cfg, a, b));
                    }
                });
            }
            rpsect::hint(ui, &tx.t("gp.safety"), MUTED);
        });
        if r.is_some() {
            self.gp.shown = Some(Instant::now());
        }
        if let Some(n) = next {
            self.gpad_set_cfg(n);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn labels_without_missing_glyphs() {
        assert_eq!(super::label(0.0), "0 · A");
        assert_eq!(super::label(4.0), "4 · LB / L1");
        assert_eq!(super::label(12.0), "12 · ↑");
        assert_eq!(super::label(19.0), "19");
    }
}
