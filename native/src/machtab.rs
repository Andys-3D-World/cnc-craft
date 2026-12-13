//! MASCHINE-REITER IM PROBESTÜCK: Verbinden (USB oder Netz), Fahren, Status & Position – GRBL-Familie.
//! Aufbau wie in der App (src-wasm/rightpanel.rs, src-ui/connw.rs). Die Verbindung selbst ist mach.rs.
//!
//! Sicherheit (.claude/skills/machine-safety): Stopp steht in der Job-Leiste über den Reitern und ist immer sichtbar.
//! Fahren nur, wenn die Maschine steht oder schon joggt, X/Y höchstens bis zum Bettrand (ohne eigenen Nullpunkt).
//! Während eines Jobs gehen nur Pause und Stopp. Nichts davon ist an einer echten Maschine ausprobiert.
use crate::mach::{self, Link};
use crate::run;
use crate::serial::PortEntry;
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{ACCENT, BG_INPUT, BORDER, DANGER, MUTED, SUCCESS, TEXT, WARNING};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind};
use serde_json::{json, Value};
use std::sync::Arc;

/// Eintrag „Netzwerk (IP-Adresse)“ in der Port-Liste
pub const NET: &str = "net";
const BAUDS: [u32; 5] = [115200, 250000, 230400, 57600, 9600];
/// Schritte der Pfeile in mm (jogStepsMm in src/units.ts)
const STEPS: [(f64, &str); 4] = [(0.1, "0.1"), (1.0, "1mm"), (10.0, "10mm"), (100.0, "100")];
const LEVELS: [&str; 3] = ["slow", "medium", "fast"];
/// Tempo-Stufen ab Werk (default_prefs in jogrules.rs), Regler 50 … 5000 mm/min
const FEEDS: [f64; 3] = [200.0, 1000.0, 3000.0];
const FEED_MIN: f64 = 50.0;
const FEED_MAX: f64 = 5000.0;
pub const STORE_KEY: &str = "machine";

/// was der Reiter sich merkt (Port, Baud, IP, Schritt, Tempo)
pub struct MachUi {
    pub ports: Vec<PortEntry>,
    pub scanned: bool,
    pub port: String,
    pub ip: String,
    pub baud: u32,
    pub step: f64,
    pub level: usize,
    pub feeds: [f64; 3],
    /// Ziel des laufenden Jog-Schritts (die gemeldete Lage hinkt hinterher)
    jog_end: Option<[f64; 3]>,
}

impl Default for MachUi {
    fn default() -> Self {
        MachUi { ports: Vec::new(), scanned: false, port: String::new(), ip: String::new(), baud: 115200, step: 1.0, level: 1, feeds: FEEDS, jog_end: None }
    }
}

fn clamp_feed(v: f64) -> f64 {
    if v.is_finite() {
        v.round().clamp(FEED_MIN, FEED_MAX)
    } else {
        FEEDS[1]
    }
}

impl MachUi {
    pub fn load(raw: Option<String>) -> Self {
        let mut m = MachUi::default();
        let Some(v) = raw.and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { return m };
        if let Some(p) = v["port"].as_str() {
            m.port = p.chars().take(200).collect();
        }
        if let Some(ip) = v["ip"].as_str() {
            m.ip = ip.chars().take(200).collect();
        }
        if let Some(b) = v["baud"].as_u64().filter(|b| BAUDS.contains(&(*b as u32))) {
            m.baud = b as u32;
        }
        if let Some(s) = v["step"].as_f64().filter(|s| STEPS.iter().any(|(x, _)| x == s)) {
            m.step = s;
        }
        if let Some(l) = v["level"].as_u64().filter(|l| (*l as usize) < LEVELS.len()) {
            m.level = l as usize;
        }
        if let Some(f) = v["feeds"].as_array() {
            for (i, x) in f.iter().take(3).enumerate() {
                if let Some(n) = x.as_f64() {
                    m.feeds[i] = clamp_feed(n);
                }
            }
        }
        m
    }

    pub fn to_json(&self) -> String {
        json!({ "port": self.port, "ip": self.ip, "baud": self.baud, "step": self.step, "level": self.level, "feeds": self.feeds }).to_string()
    }

    pub(crate) fn feed(&self) -> f64 {
        self.feeds[self.level.min(2)]
    }

    /// wohin verbunden wird: USB-Port oder "tcp://IP"
    pub fn target(&self) -> Option<String> {
        if self.port == NET {
            let ip = self.ip.trim();
            (!ip.is_empty()).then(|| format!("tcp://{ip}"))
        } else {
            (!self.port.is_empty()).then(|| self.port.clone())
        }
    }
}

/// Port so, wie die Liste ihn zeigt: Name und (Chip)
fn port_label(p: &PortEntry) -> String {
    let name = p.name.strip_prefix("/dev/").unwrap_or(&p.name);
    if p.chip.is_empty() {
        name.to_string()
    } else {
        format!("{name} ({})", p.chip)
    }
}

/// Kopf des Zustands („Hold:0“ → „Hold“)
fn head(state: &str) -> &str {
    state.split(':').next().unwrap_or("")
}

/// Farbe des Zustands-Schilds
pub fn state_color(state: &str) -> Color32 {
    match head(state) {
        "Idle" => SUCCESS,
        "Run" | "Jog" | "Home" => ACCENT,
        "Hold" | "Door" | "Check" | "ToolChange" | "Sleep" => WARNING,
        "Alarm" => DANGER,
        _ => MUTED,
    }
}

fn fmt_mm(v: f64) -> String {
    format!("{v:.2}")
}

impl App {
    /// jedes Bild: Nachrichten der Maschine in die Konsole
    pub fn machine_poll(&mut self) {
        let had_done = self.link.last_done.is_some();
        for l in self.link.poll(&self.tx) {
            if !l.is_empty() {
                self.log(l);
            }
        }
        // Job zu Ende: Plasma-Einstiche zählen (a11b.rs)
        if let (false, Some((acked, total))) = (had_done, self.link.last_done) {
            self.pierces_after_job(acked, total);
        }
        if self.link.job.is_none() || !self.link.connected() {
            // nach dem Job (oder ohne Verbindung) gibt es keinen offenen Jog-Schritt mehr
            if !self.link.state.starts_with("Jog") {
                self.mui.jog_end = None;
            }
        }
    }

    /// Text des Zustands-Schilds
    pub fn state_text(&self) -> String {
        if !self.link.connected() {
            return self.tx.t("m.state.Offline");
        }
        let h = head(&self.link.state);
        if h.is_empty() {
            return "…".into();
        }
        let k = format!("m.state.{h}");
        if self.tx.has_key(&k) {
            self.tx.t(&k)
        } else {
            h.to_string()
        }
    }

    pub(crate) fn err_line(&mut self, e: String) {
        let text = match e.as_str() {
            "not connected" => self.tx.t("conn.connectFirst"),
            "job" => self.tx.t("sp.jobRunning"),
            _ => format!("{} {e}", self.tx.t("log.error")),
        };
        self.log(text);
    }

    /// Stopp (Job-Leiste): tut immer etwas, was zum Zustand passt
    pub fn machine_stop(&mut self) {
        self.tc_on_stop();
        let job = self.link.has_job();
        match self.link.stop() {
            Ok(()) => {
                let k = if job { "m.stopping" } else { "m.stopNoJob" };
                self.log(self.tx.t(k));
            }
            Err(e) => self.err_line(e),
        }
        self.mui.jog_end = None;
    }

    /// Pause / Weiter (Job-Leiste)
    pub fn machine_pause(&mut self) {
        if self.tc_blocks_pause() {
            return;
        }
        let paused = self.link.job.as_ref().is_some_and(|j| j.paused) || (self.link.job.is_none() && head(&self.link.state) == "Hold");
        let r = if paused { self.link.resume() } else { self.link.pause() };
        if let Err(e) = r {
            self.err_line(e);
        }
    }

    /// Lage X/Y/Z (Werkstück) oben auf jeder Maschinen-Seite (.dro)
    fn dro(&self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 7, BG_INPUT);
        p.rect_stroke(r, 7, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        let pos = self.link.wpos;
        let cols = [Color32::from_rgb(0xff, 0x57, 0x57), Color32::from_rgb(0x34, 0xd1, 0x7b), Color32::from_rgb(0xff, 0xc0, 0x43)];
        let cw = (w - 30.0) / 3.0;
        for (i, a) in ["X", "Y", "Z"].iter().enumerate() {
            let v = pos.map_or("–".to_string(), |p| fmt_mm(p[i]));
            p.text(pos2(r.min.x + 10.0 + i as f32 * cw, r.center().y), Align2::LEFT_CENTER, format!("{a} {v}"), theme::font(11.5, W::Bold), cols[i]);
        }
        p.text(pos2(r.max.x - 8.0, r.center().y), Align2::RIGHT_CENTER, "mm", theme::font(9.0, W::Regular), MUTED);
        ui.add_space(4.0);
    }

    /// Maschine → Verbinden
    pub fn machine_connect_tab(&mut self, ui: &mut egui::Ui) {
        self.dro(ui);
        theme::section(ui, &self.tx.t("rp.connection"));
        let w = ui.available_width();
        if self.link.connected() {
            let port = self.link.target.strip_prefix("tcp://").unwrap_or(&self.link.target).to_string();
            let info = match &self.link.firmware {
                Some(fw) => {
                    let (name, v) = fw.split_once(' ').unwrap_or((fw.as_str(), ""));
                    self.tx.tv("m.infoConnected", &[("fw", name.to_string()), ("v", v.to_string()), ("port", port)])
                }
                None => self.tx.tv("m.infoWaiting", &[("port", port)]),
            };
            ui.label(egui::RichText::new(info).font(theme::font(10.0, W::Regular)).color(TEXT));
            ui.add_space(4.0);
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), None, &self.tx.t("m.disconnect"), true).clicked() {
                self.link.close();
                self.log(self.tx.t("m.disconnected"));
            }
        } else {
            if !self.mui.scanned {
                self.mui.ports = Link::ports();
                self.mui.scanned = true;
            }
            let selected = if self.mui.port == NET {
                self.tx.t("m.ruidaNet")
            } else if self.mui.port.is_empty() {
                self.tx.t(if self.mui.ports.is_empty() { "m.noPorts" } else { "rp.scanPorts" })
            } else {
                self.mui.ports.iter().find(|p| p.name == self.mui.port).map(port_label).unwrap_or_else(|| self.mui.port.clone())
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let cw = ui.available_width() - 34.0;
                egui::ComboBox::from_id_salt("m-port")
                    .selected_text(selected)
                    .width(cw)
                    .show_ui(ui, |ui| {
                        for p in &self.mui.ports {
                            ui.selectable_value(&mut self.mui.port, p.name.clone(), port_label(p));
                        }
                        ui.selectable_value(&mut self.mui.port, NET.to_string(), self.tx.t("m.ruidaNet"));
                    })
                    .response
                    .on_hover_text(self.tx.t("m.portTip"));
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(30.0, 22.0)), Some("search"), "", true).on_hover_text(self.tx.t("m.scanTip")).clicked() {
                    self.mui.ports = Link::ports();
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let half = (ui.available_width() - 4.0) / 2.0;
                if self.mui.port == NET {
                    ui.add(egui::TextEdit::singleline(&mut self.mui.ip).hint_text("192.168.1.100").desired_width(half - 8.0)).on_hover_text(self.tx.t("m.netIpTip"));
                } else {
                    egui::ComboBox::from_id_salt("m-baud")
                        .selected_text(format!("{} Baud", self.mui.baud))
                        .width(half - 8.0)
                        .show_ui(ui, |ui| {
                            for b in BAUDS {
                                ui.selectable_value(&mut self.mui.baud, b, format!("{b} Baud"));
                            }
                        })
                        .response
                        .on_hover_text(self.tx.t("m.baudTip"));
                }
                let label = self.tx.t("rp.connect");
                if theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(half, 24.0)), Some("plug"), &label, true).clicked() {
                    self.connect(ui.ctx().clone());
                }
            });
        }
        ui.add_space(8.0);
        self.note_untested(ui);
        self.workshop_section(ui);
    }

    fn note_untested(&self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        let g = ui.painter().layout(self.tx.t("nat.machUntested"), theme::font(9.8, W::Regular), WARNING, w - 20.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y + 16.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 7, WARNING.gamma_multiply(0.08));
        p.rect_stroke(r, 7, Stroke::new(1.0, WARNING.gamma_multiply(0.5)), StrokeKind::Inside);
        p.galley(pos2(r.min.x + 10.0, r.min.y + 8.0), g, WARNING);
    }

    fn connect(&mut self, ctx: egui::Context) {
        let Some(target) = self.mui.target() else {
            self.log(self.tx.t("m.choosePort"));
            return;
        };
        let shown = target.strip_prefix("tcp://").unwrap_or(&target).to_string();
        self.log(self.tx.tv("m.connecting", &[("port", shown), ("baud", self.mui.baud.to_string())]));
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(move || ctx.request_repaint());
        // Netz: kann einige Sekunden dauern (serial.rs probiert Port 23, dann 8080)
        if let Err(e) = self.link.connect(&target, self.mui.baud, repaint) {
            self.err_line(e);
        }
        self.mui.jog_end = None;
    }

    /// Maschine → Fahren
    pub fn machine_move_tab(&mut self, ui: &mut egui::Ui) {
        self.dro(ui);
        theme::section(ui, &self.tx.t("rp.jog"));
        let w = ui.available_width();
        // Schritte
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let bw = (w - 12.0) / 4.0;
            for (v, label) in STEPS {
                let on = self.mui.step == v;
                if self.chip(ui, vec2(bw, 22.0), label, on).clicked() {
                    self.mui.step = v;
                }
            }
        });
        ui.add_space(6.0);
        self.keyjog_toggle(ui);
        // Pfeile (3 × 3) und Z
        let mut jog: Option<[f64; 3]> = None;
        let mut cancel = false;
        ui.horizontal(|ui| {
            let pad = 140.0f32.min(w - 70.0);
            ui.add_space(((w - pad - 70.0) / 2.0).max(0.0));
            ui.vertical(|ui| {
                ui.set_width(pad);
                let cell = (pad - 8.0) / 3.0;
                let rows: [[(&str, [f64; 3]); 3]; 3] = [
                    [("↖", [-1.0, 1.0, 0.0]), ("Y+", [0.0, 1.0, 0.0]), ("↗", [1.0, 1.0, 0.0])],
                    [("X−", [-1.0, 0.0, 0.0]), ("■", [0.0; 3]), ("X+", [1.0, 0.0, 0.0])],
                    [("↙", [-1.0, -1.0, 0.0]), ("Y−", [0.0, -1.0, 0.0]), ("↘", [1.0, -1.0, 0.0])],
                ];
                for row in rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (label, dir) in row {
                            if label == "■" {
                                let r = self.jog_key(ui, vec2(cell, 34.0), label, true);
                                if r.on_hover_text(self.tx.t("m.jogStopTip")).clicked() {
                                    cancel = true;
                                }
                            } else if self.jog_key(ui, vec2(cell, 34.0), label, false).clicked() {
                                jog = Some(dir);
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            });
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                if self.jog_key(ui, vec2(50.0, 46.0), "Z+", false).clicked() {
                    jog = Some([0.0, 0.0, 1.0]);
                }
                ui.add_space(8.0);
                if self.jog_key(ui, vec2(50.0, 46.0), "Z−", false).clicked() {
                    jog = Some([0.0, 0.0, -1.0]);
                }
            });
        });
        if cancel {
            match self.link.jog_cancel() {
                Ok(()) => self.log(self.tx.t("m.jogCancelled")),
                Err(e) => self.err_line(e),
            }
            self.mui.jog_end = None;
        }
        if let Some(dir) = jog {
            self.jog(dir);
        }
        ui.add_space(4.0);
        self.ext_axes(ui);
        // Tempo-Stufen und Regler
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let bw = (w - 8.0) / 3.0;
            for (i, l) in LEVELS.iter().enumerate() {
                let on = self.mui.level == i;
                let t = self.tx.t(&format!("hj.{l}"));
                if self.chip(ui, vec2(bw, 22.0), &t, on).on_hover_text(self.tx.t("hj.levelTip")).clicked() {
                    self.mui.level = i;
                }
            }
        });
        ui.horizontal(|ui| {
            let i = self.mui.level.min(2);
            ui.spacing_mut().slider_width = (w - 100.0).max(60.0);
            let mut f = self.mui.feeds[i];
            if ui.add(egui::Slider::new(&mut f, FEED_MIN..=FEED_MAX).step_by(50.0).show_value(false)).changed() {
                self.mui.feeds[i] = clamp_feed(f);
            }
            ui.label(egui::RichText::new(format!("{} mm/min", self.mui.feeds[i])).font(theme::font(9.4, W::Regular)).color(MUTED));
        });
        // Status & Position
        theme::section(ui, &self.tx.t("m.statusSection"));
        if let Some(m) = self.link.mpos {
            ui.label(egui::RichText::new(self.tx.tv("m.mpos", &[("x", fmt_mm(m[0])), ("y", fmt_mm(m[1])), ("z", fmt_mm(m[2]))])).font(theme::font(9.6, W::Regular)).color(MUTED));
        }
        let gw = (w - 8.0) / 3.0;
        let mut clicked: Option<&str> = None;
        // (Kennung, Symbol, Text, Hinweis) – Symbole aus src-wasm/icons.rs statt der Emojis der App (die Schrift hat keine)
        let rows: [[(&str, &str, String, &str); 3]; 2] = [
            [("unlock", "unlock", self.tx.t("m.unlock"), "m.unlockTip"), ("home", "home", self.tx.t("m.home"), "m.homeTip"), ("reset", "refresh", self.tx.t("m.reset"), "m.resetTip")],
            [("zeroXY", "target", "XY=0".into(), "m.zeroXYTip"), ("zeroZ", "triangleDown", "Z=0".into(), "m.zeroZTip"), ("gotoZero", "pin", "0,0".into(), "m.gotoZeroTip")],
        ];
        for row in rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (id, icon, label, tip) in row {
                    let r = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(gw, 26.0)), Some(icon), &label, true);
                    if r.on_hover_text(self.tx.t(tip)).clicked() {
                        clicked = Some(id);
                    }
                }
            });
            ui.add_space(4.0);
        }
        if let Some(id) = clicked {
            self.machine_button(id);
        }
        ui.add_space(4.0);
        self.machine_zero_parts(ui);
        self.note_untested(ui);
    }

    /// Knöpfe unter „Status & Position“ (wie src-ui/connw.rs)
    fn machine_button(&mut self, id: &str) {
        let r = match id {
            "unlock" => self.link.unlock().map(|_| self.log(self.tx.t("rel.start"))),
            "home" => self.link.send("$H").map(|_| self.log(self.tx.t("conn.homingStarted"))),
            "reset" => self.link.reset().map(|_| self.log("> Ctrl-X (Reset)".into())),
            "zeroXY" => self.link.send("G10 L20 P0 X0 Y0"),
            "zeroZ" => self.link.send("G10 L20 P0 Z0"),
            // erst Z hoch (falls Z unter 5 mm steht), dann XY auf 0 – Z fährt nie von selbst nach unten
            "gotoZero" => {
                let low = self.link.wpos.is_none_or(|p| p[2] < 5.0);
                let up = if low { self.link.send("G21 G90 G0 Z5") } else { Ok(()) };
                up.and_then(|_| self.link.send("G21 G90 G0 X0 Y0"))
            }
            _ => Ok(()),
        };
        if let Err(e) = r {
            self.err_line(e);
        }
    }

    /// ein Pfeil-Schritt: nur im Stand (oder beim Joggen), X/Y höchstens bis zum Bettrand
    pub(crate) fn jog(&mut self, dir: [f64; 3]) {
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        if self.link.has_job() {
            self.log(self.tx.t("sp.jobRunning"));
            return;
        }
        if self.b3.mac.running() {
            self.log(self.tx.t("macro.block.busy"));
            return;
        }
        let st = head(&self.link.state).to_string();
        if st != "Idle" && st != "Jog" {
            let s = self.state_text();
            self.log(self.tx.tv("m.jogNotIdle", &[("s", s)]));
            return;
        }
        let want = dir.map(|d| d * self.mui.step);
        let from = if st == "Jog" { self.mui.jog_end.or(self.link.wpos) } else { self.link.wpos };
        let Some(from) = from else {
            // ohne gemeldete Lage keine Grenze möglich: nicht fahren
            self.log(self.tx.t("m.infoWaiting").replace("{port}", &self.link.target));
            return;
        };
        let [bw, bh] = self.project.bed;
        let (bw, bh) = mach::jog_bed(bw, bh, self.link.mpos, self.link.wpos);
        let (delta, clamped) = mach::clamp_jog(from, want, bw, bh);
        for i in clamped {
            let key = if delta[i] != 0.0 { "jog.toEdge" } else { "jog.atEdge" };
            let b = if i == 1 { bh } else { bw };
            let axis = ["X", "Y", "Z"][i].to_string();
            self.log(self.tx.tv(key, &[("axis", axis), ("b", crate::jsmath::js_num(b))]));
        }
        let Some(line) = mach::jog_line(delta, self.mui.feed()) else { return };
        match self.link.send(&line) {
            Ok(()) => self.mui.jog_end = Some([from[0] + delta[0], from[1] + delta[1], from[2] + delta[2]]),
            Err(e) => {
                self.mui.jog_end = None;
                self.err_line(e);
            }
        }
    }

    /// Schritt-/Stufen-Knopf (.btn-step)
    fn chip(&mut self, ui: &mut egui::Ui, size: egui::Vec2, text: &str, on: bool) -> egui::Response {
        let (r, resp) = ui.allocate_exact_size(size, Sense::click());
        let p = ui.painter();
        p.rect_filled(r, 6, if on { ACCENT } else if resp.hovered() { Color32::from_rgb(0x2e, 0x2e, 0x39) } else { BG_INPUT });
        if !on {
            p.rect_stroke(r, 6, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        }
        p.text(r.center(), Align2::CENTER_CENTER, text, theme::font(9.6, W::Semi), if on { Color32::WHITE } else { MUTED });
        resp
    }

    /// Pfeil-Knopf (.btn-jog); `stop` = roter Abbruch in der Mitte
    fn jog_key(&mut self, ui: &mut egui::Ui, size: egui::Vec2, text: &str, stop: bool) -> egui::Response {
        let (r, resp) = ui.allocate_exact_size(size, Sense::click());
        let r2 = if resp.is_pointer_button_down_on() { r.shrink(1.0) } else { r };
        let p = ui.painter();
        let fill = if resp.hovered() { Color32::from_rgb(0x2e, 0x2e, 0x39) } else { theme::BG_PANEL2 };
        p.rect_filled(r2, 8, fill);
        p.rect_stroke(r2, 8, Stroke::new(1.0, if stop { DANGER } else { BORDER }), StrokeKind::Inside);
        p.text(r2.center(), Align2::CENTER_CENTER, text, theme::font(11.0, W::Bold), if stop { DANGER } else { TEXT });
        resp
    }

    /// Fortschritt des Jobs für die Job-Leiste (0 … 1)
    pub fn job_progress(&self) -> Option<f32> {
        run::progress_share(self.runner.numbers(&self.link))
    }

    /// Zeile neben dem Schild in der Job-Leiste: geladener, laufender oder zuletzt beendeter Job
    pub fn job_line(&self) -> String {
        run::progress_text(self.runner.numbers(&self.link), &self.tx)
    }
}

/// Größe eines Rechtecks für das Zustands-Schild (Job-Leiste)
pub fn pill(ui: &egui::Ui, at: egui::Pos2, text: &str, color: Color32) -> Rect {
    let f = theme::font(10.14, W::Bold);
    let g = ui.painter().layout_no_wrap(text.to_string(), f.clone(), color);
    let r = Rect::from_min_size(at, vec2(g.size().x + 20.0, 20.0));
    ui.painter().rect_filled(r, 10, color.gamma_multiply(0.16));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, f, color);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::{Texts, LANGS};

    #[test]
    fn settings_survive_a_restart_and_bad_values_fall_back() {
        let mut m = MachUi::default();
        m.port = NET.into();
        m.ip = "192.168.4.1".into();
        m.baud = 250000;
        m.step = 10.0;
        m.level = 2;
        m.feeds = [100.0, 900.0, 4000.0];
        let back = MachUi::load(Some(m.to_json()));
        assert_eq!((back.port.as_str(), back.ip.as_str(), back.baud, back.step, back.level, back.feeds), (NET, "192.168.4.1", 250000, 10.0, 2, [100.0, 900.0, 4000.0]));
        assert_eq!(back.target().as_deref(), Some("tcp://192.168.4.1"));
        let bad = MachUi::load(Some(r#"{"baud":12,"step":7,"level":9,"feeds":[1,99999,"x"]}"#.into()));
        assert_eq!((bad.baud, bad.step, bad.level, bad.feeds), (115200, 1.0, 1, [50.0, 5000.0, 3000.0]));
        assert_eq!(MachUi::default().target(), None);
    }

    #[test]
    fn machine_texts_exist_in_every_language() {
        let keys = [
            "rp.connection", "rp.scanPorts", "m.portTip", "m.scanTip", "m.baudTip", "rp.connect", "m.disconnect", "m.disconnected", "m.infoConnected", "m.infoWaiting",
            "m.noPorts", "m.ruidaNet", "m.netIpTip", "m.choosePort", "m.connecting", "rp.jog", "m.jogStopTip", "m.jogCancelled", "m.jogNotIdle", "hj.slow", "hj.medium",
            "hj.fast", "hj.levelTip", "m.statusSection", "m.mpos", "m.unlock", "m.unlockTip", "m.home", "m.homeTip", "m.reset", "m.resetTip", "m.zeroXYTip", "m.zeroZTip",
            "m.gotoZeroTip", "rel.start", "conn.homingStarted", "conn.connectFirst", "sp.jobRunning", "log.error", "jog.toEdge", "jog.atEdge", "m.stopping", "m.stopNoJob",
            "m.error", "m.jobError", "m.jobDone", "m.jobAborted", "m.lost", "grbl.errUnknown", "grbl.alarmUnknown", "m.reason.stopped", "m.reason.alarm", "m.reason.reset",
            "nat.machUntested", "m.state.Idle", "m.state.Run", "m.state.Hold", "m.state.Jog", "m.state.Alarm", "m.state.Home", "m.state.Door", "m.state.Check",
        ];
        for (lang, _) in LANGS {
            let tx = Texts::new(lang);
            for k in keys {
                assert!(tx.has(k), "{lang}: {k} fehlt");
            }
        }
    }

    #[test]
    fn state_colors() {
        assert_eq!(state_color("Idle"), SUCCESS);
        assert_eq!(state_color("Hold:0"), WARNING);
        assert_eq!(state_color("Alarm:1"), DANGER);
        assert_eq!(state_color(""), MUTED);
    }
}
