//! FENSTER „WERKZEUGMAGAZIN“ IM PROBESTÜCK – wie src-ui/magw.rs (Fenster) und src-ui/maghx.rs (Bedienung) der App:
//! Art (aus / von Hand mit Platznummern / feste Reihe), Plätze mit Werkzeug und – bei der Reihe – Maschinen-X/Y/Z
//! (📍 = Lage von jetzt), geprüft holen/ablegen, Anfahren, Holen, Ablegen, „In der Spindel“, Spannzangen-Befehle
//! (nur M64/M65 P0–99), Wartezeiten, Einfahrt (oben/Gabel), freie Höhe und Vorschübe. Jede Änderung geht sofort in den
//! eigenen Speicher (tcmag.rs → trial-settings.json); geänderte Werte verlangen neue Prüfung (forget_tests).
//! Das Fenster ist nicht modal: Stopp bleibt immer erreichbar; vor einer Fahrt schließt es sich wie in der App.
//! Anzeige der Reihe in der Zeichnung und „Als Sperrzone einfügen“: rackview.rs.
//! Nicht an einer echten Maschine ausprobiert.
use crate::jsmath::{js_num, to_fixed};
use crate::magazine::{self, Magazine, Slot};
use crate::settings::Settings;
use crate::theme::{MUTED, SUCCESS, WARNING};
use crate::App;
use eframe::egui::{self, RichText};

/// offene Frage „Was steckt in der Spindel?“ vor Holen/Ablegen (confirmSpindle)
#[derive(Clone, Debug, PartialEq)]
pub struct SureAsk {
    pub what: String,
    pub n: f64,
}

/// Getippte Stelle eines Platzes: None, solange nicht alle drei Zahlen da sind
fn place_of(bufs: &std::collections::HashMap<String, String>, n: f64) -> Option<[f64; 3]> {
    let v = [0, 1, 2].map(|i| bufs.get(&format!("s{n}-{i}")).map_or(f64::NAN, |b| crate::calcnum::typed(b)));
    v.iter().all(|x| x.is_finite()).then_some(v)
}

impl App {
    pub fn mag_open(&mut self) {
        self.mag_now();
        self.tc.mag_bufs.clear();
        self.tc.mag_open = true;
    }

    /// spindleKnown: gleiche Verbindung, gleicher Inhalt = bestätigt
    fn mag_sure_key(&self) -> String {
        let n = self.tc.mag.as_ref().map(|m| m.get().in_spindle).unwrap_or(-1.0);
        format!("{}|{}", self.link.target, js_num(n))
    }
    pub fn mag_sure(&self) -> bool {
        self.tc.mag_sure.as_deref() == Some(self.mag_sure_key().as_str())
    }
    fn mag_known(&mut self) {
        self.tc.mag_sure = Some(self.mag_sure_key());
    }

    /// spindleText
    pub(crate) fn mag_spindle_text(&self, m: &Magazine) -> String {
        let n = m.in_spindle;
        if n < 0.0 {
            return self.tx.t("mag.spUnknown");
        }
        if n == 0.0 {
            return self.tx.t("mag.spEmpty");
        }
        let mut s = self.tx.tv("mag.slotN", &[("n", js_num(n))]);
        if let Some(name) = magazine::slot_of(m, n).and_then(|sl| self.mag_tool_name(&sl.tool_id)) {
            s.push_str(&format!(" · {name}"));
        }
        s
    }

    fn mag_tools(&self) -> Vec<(String, String)> {
        let st = Settings::load();
        crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }
            .tools_now()
            .iter()
            .filter_map(|t| {
                let id = t["id"].as_str()?.to_string();
                Some((id, t["name"].as_str().unwrap_or("").to_string()))
            })
            .collect()
    }
    fn mag_tool_name(&self, id: &str) -> Option<String> {
        (!id.is_empty()).then(|| self.mag_tools().into_iter().find(|(i, _)| i == id).map(|(_, n)| n)).flatten()
    }

    /// neuen Stand speichern; was den Ablauf ändert, verlangt neue Prüfung (magazine_forget)
    fn mag_put(&mut self, next: Magazine) {
        let io = self.mag_now();
        let prev = io.get();
        let clean = magazine::clean_magazine(&serde_json::to_value(&next).unwrap_or_default());
        let fresh = magazine::forget_tests(&prev, &clean);
        io.update(|m| *m = fresh);
    }

    /// 📍: Lage von jetzt als Platz (here in maghx.rs)
    fn mag_here(&mut self, n: f64) {
        let homed = crate::placeswin::homed(&self.link.settings, self.link.home_state());
        let inches = self.link.settings.get("$13").is_some_and(|s| !s.trim().is_empty() && crate::importdxf::parse_float(s.trim()) == 1.0);
        let why = if !self.link.connected() || !self.link.is_grbl() {
            "grbl"
        } else if !homed {
            "home"
        } else if inches {
            "inch"
        } else {
            ""
        };
        if !why.is_empty() {
            self.log(self.tx.tv(&format!("mag.why.{why}"), &[("n", js_num(n))]));
            return;
        }
        let snap = self.link.watch.snap();
        if snap.state != "Idle" || self.tc.busy() {
            self.log(self.tx.tv("m.jogNotIdle", &[("s", snap.state)]));
            return;
        }
        let v = snap.mpos.map(|p| crate::importdxf::parse_float(&to_fixed(p, 3)));
        let mut m = self.mag_now().get();
        for s in m.slots.iter_mut().filter(|s| s.n == n) {
            (s.x, s.y, s.z, s.set) = (v[0], v[1], v[2], true);
        }
        self.mag_put(m);
        self.log(self.tx.tv("mag.hereDone", &[("n", js_num(n)), ("x", js_num(v[0])), ("y", js_num(v[1])), ("z", js_num(v[2]))]));
    }

    /// Anfahren / Holen / Ablegen ohne Job (do_move in maghx.rs + tcf_atc_manual)
    fn mag_move(&mut self, what: &str, n: f64, ctx: &egui::Context) {
        if what != "look" {
            let m = self.mag_now().get();
            let env = self.rack_env();
            let b = magazine::rack_blocked(&m, &env);
            if !b.why.is_empty() {
                self.log(crate::tcmag::why_text(&self.tx, &b));
                return;
            }
            if !self.mag_sure() {
                self.tc.mag_ask = Some(SureAsk { what: what.into(), n });
                return;
            }
        }
        // oben muss „Stopp“ frei sein, solange sich etwas bewegt
        self.tc.mag_open = false;
        self.atc_manual(what, n, ctx);
    }

    /// tcf_atc_manual: alle Prüfungen, dann der Ablauf im eigenen Faden. Danach startet nichts von selbst
    pub fn atc_manual(&mut self, what: &str, n: f64, ctx: &egui::Context) {
        let m = self.mag_now().get();
        if m.kind != "rack" {
            return;
        }
        if self.tc.busy() || self.link.has_job() || self.link.job.is_some() || self.probe.busy() || self.b3.mac.running() {
            self.log(self.tx.t("sp.jobRunning"));
            return;
        }
        let env = self.rack_env();
        let b = magazine::rack_blocked(&m, &env);
        // zum Anfahren muss niemand wissen, was in der Spindel steckt
        if !b.why.is_empty() && !(what == "look" && matches!(b.why.as_str(), "spindle" | "sensor" | "outputs")) {
            self.log(crate::tcmag::why_text(&self.tx, &b));
            return;
        }
        let state = self.link.watch.snap().state;
        if state != "Idle" {
            self.log(self.tx.tv("m.jogNotIdle", &[("s", state)]));
            return;
        }
        let slot = magazine::slot_of(&m, n).cloned();
        if what != "put" && !slot.as_ref().is_some_and(|s| s.set) {
            return;
        }
        if what == "get" && m.in_spindle == n {
            self.log(self.tx.tv("mag.log.same", &[("n", js_num(n))]));
            return;
        }
        if what == "put" && m.in_spindle <= 0.0 {
            self.log(self.tx.t("mag.log.empty"));
            return;
        }
        let mut name = self.tx.tv("mag.slotN", &[("n", js_num(n))]);
        let tool = slot.as_ref().filter(|_| what != "put").and_then(|s| {
            let st = Settings::load();
            crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_now().into_iter().find(|t| t["id"].as_str() == Some(s.tool_id.as_str()))
        });
        if let Some(t) = &tool {
            name.push_str(&format!(" · {}", t["name"].as_str().unwrap_or("")));
        }
        let d = tool.as_ref().and_then(|t| t["diameter"].as_f64());
        let Some(f) = self.tc_flow(ctx) else { return };
        f.sh.lock().tool = crate::tcio::Tool { num: None, name, d };
        let known = what != "look";
        self.tc.h = Some(crate::tcmag::spawn_manual(f, what.to_string(), slot));
        if known {
            self.tc.mag_after_known = true;
        }
    }

    fn mag_num(&mut self, ui: &mut egui::Ui, key: &str, label: &str, tip: Option<&str>, cur: f64, apply: impl FnOnce(&mut Magazine, f64)) -> bool {
        // label und tip sind schon übersetzt (self.tx ist während des Fensters ausgeliehen)
        let id = egui::Id::unique(("mag-num", key.to_string()));
        let mut commit = None;
        ui.horizontal(|ui| {
            let l = ui.label(RichText::new(label).color(MUTED));
            if let Some(t) = tip {
                l.on_hover_text(t);
            }
            let focused = crate::calcnum::typing(ui, id);
            let b = self.tc.mag_bufs.entry(key.to_string()).or_default();
            if !focused {
                *b = js_num(cur);
            }
            let r = ui.add(crate::theme::line(b).id(id).desired_width(80.0));
            if r.lost_focus() {
                commit = Some(b.clone());
            }
        });
        let Some(text) = commit else { return false };
        let v = crate::calcnum::typed(&text);
        if !v.is_finite() {
            return false;
        }
        let mut m = self.mag_now().get();
        apply(&mut m, v);
        self.mag_put(m);
        true
    }

    /// das Fenster (jedes Bild, nur wenn offen)
    pub fn mag_window(&mut self, ctx: &egui::Context) {
        // nach Holen/Ablegen aus dem Fenster: der Nutzer hat den Inhalt bestätigt (spindleKnown)
        if self.tc.mag_after_known && !self.tc.busy() {
            self.tc.mag_after_known = false;
            if self.tc.sh.lock().state == "idle" {
                self.mag_known();
            }
        }
        self.mag_ask_window(ctx);
        if !self.tc.mag_open {
            return;
        }
        let m = self.mag_now().get();
        let busy = self.tc.busy() || self.link.has_job();
        let tools = self.mag_tools();
        let mut open = true;
        let mut next: Option<Magazine> = None;
        let mut act: Option<(&'static str, f64)> = None;
        // Texte für die Dauer des Fensters ausleihen (self wird darin gebraucht)
        let what = self.mag_spindle_text(&m);
        let shown = m.kind == "rack" && self.drawing_zero(&Settings::load()).is_some();
        let tx = std::mem::replace(&mut self.tx, crate::texts::Texts::empty());
        let t = |k: &str| tx.t(k);
        crate::theme::window(t("mag.title"))
            .id(egui::Id::unique("nat-magazine"))
            .open(&mut open)
            .collapsible(false)
            .default_width(720.0)
            .resizable(true)
            .vscroll(true)
            .show(ctx, |ui| {
                // Art
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("mag.kind")).color(MUTED));
                    let mut kind = m.kind.clone();
                    crate::controls::combo("mag-kind").selected_text(t(&format!("mag.kind.{kind}"))).show_ui(ui, |ui| {
                        for k in ["off", "hand", "rack"] {
                            ui.selectable_value(&mut kind, k.to_string(), t(&format!("mag.kind.{k}")));
                        }
                    });
                    if kind != m.kind && !busy {
                        next = Some(Magazine { kind, ..m.clone() });
                    }
                });
                ui.label(RichText::new(t(&format!("mag.hint.{}", m.kind))).color(MUTED));
                let rack = m.kind == "rack";
                if rack {
                    ui.label(RichText::new(format!("⚠ {}", t("mag.warn"))).color(WARNING));
                }
                if m.kind == "off" {
                    return;
                }
                // Plätze
                egui::Grid::new("mag-slots").striped(true).spacing(egui::vec2(8.0, 4.0)).show(ui, |ui| {
                    ui.label(RichText::new(t("mag.slot")).strong());
                    ui.label(RichText::new(t("mag.tool")).strong());
                    if rack {
                        for h in ["X", "Y", "Z", ""] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.label(RichText::new(t("mag.tested")).strong()).on_hover_text(t("mag.testedTip"));
                        ui.label("");
                    }
                    ui.label("");
                    ui.end_row();
                    for s in &m.slots {
                        ui.label(RichText::new(js_num(s.n)).strong());
                        let mut tool = s.tool_id.clone();
                        let shown = tools.iter().find(|(id, _)| *id == tool).map(|(_, n)| n.clone()).unwrap_or_else(|| t("mag.empty"));
                        crate::controls::combo(("mag-tool", s.n as i64)).selected_text(shown).width(160.0).show_ui(ui, |ui| {
                            ui.selectable_value(&mut tool, String::new(), t("mag.empty"));
                            for (id, name) in &tools {
                                ui.selectable_value(&mut tool, id.clone(), name);
                            }
                        });
                        if tool != s.tool_id && !busy {
                            let mut nm = m.clone();
                            for x in nm.slots.iter_mut().filter(|x| x.n == s.n) {
                                x.tool_id = tool.clone();
                            }
                            next = Some(nm);
                        }
                        if rack {
                            for (i, v) in [s.x, s.y, s.z].into_iter().enumerate() {
                                let key = format!("s{}-{i}", s.n);
                                let id = egui::Id::unique(("mag-pos", key.clone()));
                                let focused = crate::calcnum::typing(ui, id);
                                let b = self.tc.mag_bufs.entry(key).or_default();
                                // noch kein gültiger Platz: was schon getippt ist, bleibt stehen
                                if !focused && s.set {
                                    *b = js_num(v);
                                }
                                let r = ui.add(crate::theme::line(b).id(id).desired_width(70.0));
                                if r.lost_focus() && !busy {
                                    // eine Stelle gilt erst, wenn alle drei Zahlen da sind (sonst stünde ein leeres X als 0 da)
                                    if let Some(p) = place_of(&self.tc.mag_bufs, s.n) {
                                        let mut nm = m.clone();
                                        for x in nm.slots.iter_mut().filter(|x| x.n == s.n) {
                                            (x.x, x.y, x.z, x.set) = (p[0], p[1], p[2], true);
                                        }
                                        next = Some(nm);
                                    }
                                }
                            }
                            if ui.add_enabled(!busy, egui::Button::new("⊕")).on_hover_text(t("mag.hereTip")).clicked() {
                                act = Some(("here", s.n));
                            }
                            ui.label(format!("{} / {}", if s.ok_get { "✓" } else { "–" }, if s.ok_put { "✓" } else { "–" })).on_hover_text(t("mag.testedTip"));
                            ui.horizontal(|ui| {
                                let off = busy || !s.set;
                                if ui.add_enabled(!off, egui::Button::new(t("mag.look"))).on_hover_text(t("mag.lookTip")).clicked() {
                                    act = Some(("look", s.n));
                                }
                                if ui.add_enabled(!off, egui::Button::new(t("mag.get"))).clicked() {
                                    act = Some(("get", s.n));
                                }
                            });
                        }
                        if ui.add_enabled(!busy, egui::Button::new("×")).on_hover_text(t("rem.delete")).clicked() {
                            act = Some(("del", s.n));
                        }
                        ui.end_row();
                    }
                });
                if ui.add_enabled(m.slots.len() < magazine::MAX_SLOTS && !busy, egui::Button::new(format!("+ {}", t("mag.add")))).clicked() {
                    let n = m.slots.iter().map(|s| s.n).fold(0.0, f64::max) + 1.0;
                    let mut nm = m.clone();
                    nm.slots.push(Slot { n, tool_id: String::new(), x: 0.0, y: 0.0, z: 0.0, set: false, ok_get: false, ok_put: false });
                    next = Some(nm);
                }
                if !rack {
                    return;
                }
                ui.separator();
                // In der Spindel
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("mag.inSpindle")).color(MUTED));
                    let mut ins = m.in_spindle;
                    let label = |n: f64| -> String {
                        if n < 0.0 {
                            t("mag.spUnknown")
                        } else if n == 0.0 {
                            t("mag.spEmpty")
                        } else {
                            tx.tv("mag.slotN", &[("n", js_num(n))])
                        }
                    };
                    ui.add_enabled_ui(!busy, |ui| {
                        crate::controls::combo("mag-spindle").selected_text(label(ins)).show_ui(ui, |ui| {
                            ui.selectable_value(&mut ins, -1.0, label(-1.0));
                            ui.selectable_value(&mut ins, 0.0, label(0.0));
                            for s in &m.slots {
                                ui.selectable_value(&mut ins, s.n, label(s.n));
                            }
                        });
                    });
                    if ins != m.in_spindle && !busy {
                        act = Some(("spindle", ins));
                    }
                    if ui.add_enabled(!busy && m.in_spindle > 0.0, egui::Button::new(t("mag.put"))).clicked() {
                        act = Some(("put", m.in_spindle));
                    }
                });
                // Spannzange
                for (key, label, cur) in [("open", "mag.open", m.open.clone()), ("close", "mag.close", m.close.clone())] {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t(label)).color(MUTED)).on_hover_text(t("mag.outTip"));
                        let id = egui::Id::unique(("mag-out", key));
                        let focused = crate::calcnum::typing(ui, id);
                        let b = self.tc.mag_bufs.entry(key.to_string()).or_default();
                        if !focused {
                            *b = cur.clone();
                        }
                        let r = ui.add(crate::theme::line(b).id(id).hint_text(if key == "open" { "M64 P0" } else { "M65 P0" }).desired_width(110.0));
                        if r.lost_focus() && !busy {
                            let cl = magazine::clean_output(Some(&serde_json::json!(b.clone())));
                            if !b.trim().is_empty() && cl.is_empty() {
                                act = Some(("badOut", 0.0));
                            }
                            let mut nm = m.clone();
                            if key == "open" {
                                nm.open = cl;
                            } else {
                                nm.close = cl;
                            }
                            next = Some(nm);
                        }
                    });
                }
                for (key, on) in [("always", m.always), ("auto", m.auto)] {
                    let mut v = on;
                    if ui.add_enabled(!busy, crate::controls::Check::new(&mut v, t(&format!("mag.{key}")))).on_hover_text(t(&format!("mag.{key}Tip"))).changed() {
                        let mut nm = m.clone();
                        if key == "always" {
                            nm.always = v;
                        } else {
                            nm.auto = v;
                        }
                        next = Some(nm);
                    }
                }
                // Einfahrt
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("mag.entry")).color(MUTED));
                    let mut e = m.entry.clone();
                    crate::controls::combo("mag-entry").selected_text(t(&format!("mag.entry.{e}"))).show_ui(ui, |ui| {
                        ui.selectable_value(&mut e, "top".to_string(), t("mag.entry.top"));
                        ui.selectable_value(&mut e, "fork".to_string(), t("mag.entry.fork"));
                    });
                    if e != m.entry && !busy {
                        next = Some(Magazine { entry: e, ..m.clone() });
                    }
                });
                if m.entry == "fork" {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t("mag.dir")).color(MUTED)).on_hover_text(t("mag.dirTip"));
                        let mut d = m.dir.clone();
                        crate::controls::combo("mag-dir").selected_text(d.replace('-', "−").to_uppercase()).show_ui(ui, |ui| {
                            for k in ["x+", "x-", "y+", "y-"] {
                                ui.selectable_value(&mut d, k.to_string(), k.replace('-', "−").to_uppercase());
                            }
                        });
                        if d != m.dir && !busy {
                            next = Some(Magazine { dir: d, ..m.clone() });
                        }
                    });
                }
                ui.add_enabled_ui(!busy, |ui| {
                    if m.entry == "fork" {
                        self.mag_num(ui, "slide", &t("mag.slide"), None, m.slide, |m, v| m.slide = v);
                    }
                    self.mag_num(ui, "zClear", &t("mag.zClear"), Some(&t("mag.zClearTip")), m.z_clear, |m, v| m.z_clear = v);
                    self.mag_num(ui, "approach", &t("mag.approach"), Some(&t("mag.approachTip")), m.approach, |m, v| m.approach = v);
                    self.mag_num(ui, "feedXY", &t("mag.feedXY"), None, m.feed_xy, |m, v| m.feed_xy = v);
                    self.mag_num(ui, "feedZ", &t("mag.feedZ"), None, m.feed_z, |m, v| m.feed_z = v);
                    self.mag_num(ui, "slow", &t("mag.slow"), None, m.slow, |m, v| m.slow = v);
                    self.mag_num(ui, "openS", &t("mag.openS"), None, m.open_s, |m, v| m.open_s = v);
                    self.mag_num(ui, "spinS", &t("mag.spinS"), Some(&t("mag.spinTip")), m.spin_s, |m, v| m.spin_s = v);
                    self.mag_num(ui, "size", &t("mag.size"), Some(&t("mag.sizeTip")), m.size, |m, v| m.size = v);
                    self.mag_num(ui, "top", &t("mag.top"), Some(&t("mag.topTip")), m.top, |m, v| m.top = v);
                    ui.separator();
                    // Reihe in der Zeichnung (rackview.rs)
                    let set = m.slots.iter().any(|s| s.set);
                    if ui.add_enabled(set, egui::Button::new(t("mag.zone"))).on_hover_text(t("mag.zoneTip")).clicked() {
                        act = Some(("zone", 0.0));
                    }
                    ui.add(egui::Label::new(RichText::new(t(if shown { "mag.shown" } else { "mag.notShown" })).color(MUTED)).wrap());
                    ui.separator();
                    let env = self.rack_env();
                    let p = magazine::rack_problem(&m);
                    let b = magazine::rack_blocked(&m, &env);
                    let (warn, text) = if !p.why.is_empty() {
                        (true, format!("⚠ {}", crate::tcmag::why_text(&tx, &p)))
                    } else if !b.why.is_empty() {
                        (true, format!("⚠ {}", crate::tcmag::why_text(&tx, &b)))
                    } else {
                        (false, format!("✓ {}", tx.t("mag.ready")))
                    };
                    ui.add(egui::Label::new(RichText::new(text).color(if warn { WARNING } else { SUCCESS })).wrap());
                    ui.add(egui::Label::new(RichText::new(tx.t("mag.order")).color(MUTED)).wrap());
                    // was steckt in der Spindel – bestätigen (spindleKnown)
                    let what = what.clone();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{}: {what}", tx.t("mag.inSpindle"))).color(MUTED));
                        if self.mag_sure() {
                            ui.label(RichText::new("✓").color(SUCCESS));
                        } else if ui.add_enabled(!busy && m.in_spindle >= 0.0, egui::Button::new(tx.t("mag.sureYes"))).clicked() {
                            self.mag_known();
                        }
                    });
                });
            });
        self.tx = tx;
        if !open {
            self.tc.mag_open = false;
        }
        if let Some(nm) = next {
            self.mag_put(nm);
        }
        match act {
            Some(("here", n)) => self.mag_here(n),
            Some(("del", n)) => {
                (0..3).for_each(|i| drop(self.tc.mag_bufs.remove(&format!("s{n}-{i}"))));
                let mut nm = self.mag_now().get();
                nm.slots.retain(|s| s.n != n);
                self.mag_put(nm);
            }
            Some(("spindle", n)) => {
                self.mag_now().set_in_spindle(n);
                if n >= 0.0 {
                    self.mag_known();
                }
            }
            Some(("zone", _)) => self.rack_zone(),
            Some(("badOut", _)) => self.log(self.tx.t("mag.badOut")),
            Some((what @ ("look" | "get" | "put"), n)) => self.mag_move(what, n, ctx),
            _ => {}
        }
    }

    /// „Was steckt in der Spindel?“ (confirmSpindle): Nein = unbekannt, Ja = bestätigt und weiter
    fn mag_ask_window(&mut self, ctx: &egui::Context) {
        let Some(a) = self.tc.mag_ask.clone() else { return };
        let m = self.mag_now().get();
        let what = self.mag_spindle_text(&m);
        let (mut yes, mut no) = (false, false);
        crate::theme::modal("nat-mag-sure").show(ctx, |ui| {
            ui.set_max_width(420.0);
            crate::controls::heading(ui, &self.tx.t("mag.sureTitle"));
            ui.add_space(4.0);
            ui.label(crate::texts::plain(&self.tx.tv("mag.sureText", &[("what", what)])));
            (no, yes) = crate::pagelook::footer(ui, &self.tx.t("mag.sureNo"), &self.tx.t("mag.sureYes"), true, |_| {});
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            no = true;
        }
        if no {
            self.tc.mag_ask = None;
            self.mag_now().set_in_spindle(-1.0);
        } else if yes {
            self.tc.mag_ask = None;
            self.mag_known();
            self.mag_move(&a.what, a.n, ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A place counts only with all three numbers
    #[test]
    fn a_place_needs_three_numbers() {
        let mut b = std::collections::HashMap::new();
        b.insert("s3-2".to_string(), "-40".to_string());
        assert_eq!(place_of(&b, 3.0), None);
        b.insert("s3-0".to_string(), "10,5".to_string());
        b.insert("s3-1".to_string(), " ".to_string());
        assert_eq!(place_of(&b, 3.0), None);
        b.insert("s3-1".to_string(), "20".to_string());
        assert_eq!(place_of(&b, 3.0), Some([10.5, 20.0, -40.0]));
        assert_eq!(place_of(&b, 4.0), None);
    }
}
