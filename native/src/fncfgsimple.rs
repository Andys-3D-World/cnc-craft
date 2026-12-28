//! Einfache Ansicht der FluidNC-Einstellungsdatei: die wichtigsten Werte als Felder, Schalter und Knöpfe mit Erklärung.
//! Jede Änderung ändert nur den Wert in seiner Zeile (fnyaml.rs); alles andere bleibt in der Datei, wie es war.
//! Aufs Board kommt erst etwas mit „Aufs Board schreiben“ (fncfgui.rs).
use crate::fnyaml::{self as y, Pin};
use crate::pagelook::{self as look};
use crate::texts::Texts;
use crate::theme::{self, ACCENT, DANGER, MUTED, TEXT, W};
use eframe::egui::{self, vec2, Color32, Sense, Stroke, StrokeKind};
use std::collections::HashMap;

#[derive(Default)]
pub struct Simple {
    /// gewählte Achse (Schlüssel wie in der Datei)
    pub axis: String,
    /// Eingaben, solange das Feld bearbeitet wird
    bufs: HashMap<String, String>,
}

/// Achsen-Schlüssel unter `axes` (x, y, z, a, b, c …)
pub fn axes(text: &str) -> Vec<String> {
    y::children(text, "axes").into_iter().filter(|k| k.len() == 1 && "xyzabcuvw".contains(k.to_ascii_lowercase().as_str())).collect()
}

/// Kopf eines Teils innerhalb einer Karte
fn sub(ui: &mut egui::Ui, text: &str) {
    ui.add_space(12.0);
    crate::emotext::label(ui, text, theme::font(11.5, W::Semi), ACCENT_TEXT());
    ui.add_space(2.0);
}
#[allow(non_snake_case)]
fn ACCENT_TEXT() -> Color32 {
    look::accent_text()
}

/// kleiner Knopf einer Auswahl
pub(crate) fn chip(ui: &mut egui::Ui, text: &str, on: bool, enabled: bool) -> egui::Response {
    let f = theme::font(10.6, if on { W::Semi } else { W::Regular });
    let g = ui.painter().layout_no_wrap(text.to_string(), f, TEXT);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 18.0, 24.0), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let hover = enabled && resp.hovered();
    let fill = if on { ACCENT.gamma_multiply(0.25) } else if hover { Color32::from_white_alpha(14) } else { Color32::from_white_alpha(6) };
    p.rect_filled(r, 7, fill);
    p.rect_stroke(r, 7, Stroke::new(1.0, if on { ACCENT.gamma_multiply(0.7) } else { theme::BORDER_SUBTLE }), StrokeKind::Inside);
    let c = if !enabled { MUTED } else if on { Color32::WHITE } else { TEXT };
    p.galley(r.center() - g.size() / 2.0, g, c);
    if hover {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, on, text));
    resp
}

struct Ctx<'a> {
    tx: &'a Texts,
    text: &'a mut String,
    st: &'a mut Simple,
    on: bool,
}

impl Ctx<'_> {
    fn get(&self, path: &str) -> Option<String> {
        y::get(self.text, path)
    }
    fn set(&mut self, path: &str, v: &str) {
        *self.text = y::set(self.text, path, v);
    }

    /// Textfeld mit Prüfung: geschrieben wird nur, was gültig ist
    fn field(&mut self, ui: &mut egui::Ui, path: &str, w: f32, mono: bool, ok: fn(&str) -> bool) {
        let cur = self.get(path).unwrap_or_default();
        let mut buf = self.st.bufs.get(path).cloned().unwrap_or_else(|| cur.clone());
        let bad = !ok(&buf);
        let font = if mono { theme::mono(11.0) } else { theme::font(11.0, W::Regular) };
        let mut te = crate::theme::line(&mut buf).id_salt(("fs", path)).desired_width(w).font(font);
        if bad {
            te = te.text_color(DANGER);
        }
        let r = ui.add_enabled(self.on, te);
        if r.changed() {
            if ok(&buf) {
                self.set(path, buf.trim());
            }
            self.st.bufs.insert(path.to_string(), buf);
        } else if !r.has_focus() {
            self.st.bufs.remove(path);
        }
        if bad {
            r.on_hover_text(self.tx.t("fs.bad"));
        }
    }

    /// Zahl mit Einheit
    fn num_row(&mut self, ui: &mut egui::Ui, path: &str, label: &str, unit: &str) {
        if self.get(path).is_none() {
            return;
        }
        let (l, h) = (self.tx.t(label), self.tx.t(&format!("{label}Hint")));
        look::set_row(ui, &l, &h, 170.0, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_sized([52.0, 20.0], egui::Label::new(egui::RichText::new(unit).color(MUTED).size(10.5)));
            self.field(ui, path, 90.0, false, y::num_ok);
        });
    }

    /// Text (Name, Zuordnung)
    fn text_row(&mut self, ui: &mut egui::Ui, path: &str, label: &str, w: f32) {
        if self.get(path).is_none() {
            return;
        }
        let (l, h) = (self.tx.t(label), self.tx.t(&format!("{label}Hint")));
        look::set_row(ui, &l, &h, w + 8.0, |ui| self.field(ui, path, w, false, |v| !v.trim().is_empty()));
    }

    /// Schalter an/aus (`true`/`false`); `always`: auch zeigen, wenn der Eintrag fehlt (wird dann angelegt)
    fn flag_row(&mut self, ui: &mut egui::Ui, path: &str, label: &str, always: bool) {
        let cur = self.get(path);
        if cur.is_none() && !always {
            return;
        }
        let mut v = cur.is_some_and(|c| c.eq_ignore_ascii_case("true"));
        let (l, h) = (self.tx.t(label), self.tx.t(&format!("{label}Hint")));
        let changed = look::set_row(ui, &l, &h, 40.0, |ui| ui.add_enabled_ui(self.on, |ui| look::toggle(ui, &mut v).changed()).inner);
        if changed {
            self.set(path, if v { "true" } else { "false" });
        }
    }

    /// Anschluss: Name (gpio.36 …) plus Schalter „umgekehrt“ und „Pull-up“
    fn pin_row(&mut self, ui: &mut egui::Ui, path: &str, label: &str, hint: &str) {
        let Some(cur) = self.get(path) else { return };
        let pin = Pin::parse(&cur);
        let (l, h) = (self.tx.t(label), self.tx.t(hint));
        let (inv, pu) = (self.tx.t("fs.inv"), self.tx.t("fs.pu"));
        let mut new: Option<Pin> = None;
        look::set_row(ui, &l, &h, 330.0, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if !pin.none() {
                if pin.can_pull() {
                    if chip(ui, &pu, pin.pu, self.on).on_hover_text(self.tx.t("fs.puTip")).clicked() {
                        new = Some(Pin { pu: !pin.pu, pd: false, ..pin.clone() });
                    }
                }
                if chip(ui, &inv, pin.low, self.on).on_hover_text(self.tx.t("fs.invTip")).clicked() {
                    new = Some(Pin { low: !pin.low, ..pin.clone() });
                }
            }
            // Name des Anschlusses: nur gültige Namen (gpio.N, i2so.N, NO_PIN) werden übernommen
            let key = format!("{path}#base");
            let mut buf = self.st.bufs.get(&key).cloned().unwrap_or_else(|| if pin.none() { "NO_PIN".into() } else { pin.base.clone() });
            let bad = !y::pin_ok(&buf);
            let mut te = crate::theme::line(&mut buf).id_salt(("fs", &key)).desired_width(96.0).font(theme::mono(11.0));
            if bad {
                te = te.text_color(DANGER);
            }
            let r = ui.add_enabled(self.on, te).on_hover_text(self.tx.t("fs.pinTip"));
            if r.changed() {
                if y::pin_ok(&buf) {
                    new = Some(Pin { base: buf.trim().to_string(), ..pin.clone() });
                }
                self.st.bufs.insert(key, buf);
            } else if !r.has_focus() {
                self.st.bufs.remove(&key);
            }
        });
        if let Some(p) = new {
            self.set(path, &p.text());
        }
    }

    /// Auswahl aus festen Werten als Knöpfe
    /// `default`: so verhält sich FluidNC, wenn der Eintrag fehlt (wird dann als gewählt gezeigt)
    fn choice_row(&mut self, ui: &mut egui::Ui, path: &str, label: &str, opts: &[(String, String)], always: bool, default: Option<&str>) {
        let cur = self.get(path);
        if cur.is_none() && !always {
            return;
        }
        let cur = cur.or(default.map(String::from)).unwrap_or_default();
        let (l, h) = (self.tx.t(label), self.tx.t(&format!("{label}Hint")));
        let w: f32 = opts.iter().map(|(_, t)| t.chars().count() as f32 * 6.6 + 24.0).sum::<f32>() + 10.0;
        let mut pick = None;
        look::set_row(ui, &l, &h, w.min(420.0), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            // rechts nach links: in umgekehrter Reihenfolge hinzufügen
            for (v, t) in opts.iter().rev() {
                let on = cur.trim().parse::<f64>().ok().zip(v.parse::<f64>().ok()).map_or(cur.trim().eq_ignore_ascii_case(v), |(a, b)| a == b);
                if chip(ui, t, on, self.on).clicked() && !on {
                    pick = Some(v.clone());
                }
            }
        });
        if let Some(v) = pick {
            self.set(path, &v);
        }
    }
}

/// `key` nach dem Einschalten aktiv machen; ein Laser bekommt dabei gleich den S-Wert von CNC Craft als 100 %
fn choose_active(text: &str, key: &str, s_max: f64) -> Option<String> {
    let t = y::activate(text, key)?;
    if y::is_laser(key) {
        // nicht lesbare Zuordnung: bleibt stehen, der Start eines Jobs prüft $30 ohnehin
        return Some(y::fit_laser(&t, key, s_max).unwrap_or(t));
    }
    Some(t)
}

/// Die einfache Ansicht zeichnen. `on`: Felder bedienbar (nicht während Lesen/Schreiben)
/// `s_max`: S-Wert, den CNC Craft beim Laser als 100 % rechnet
pub fn show(ui: &mut egui::Ui, tx: &Texts, text: &mut String, st: &mut Simple, on: bool, s_max: f64) {
    let mut c = Ctx { tx, text, st, on };
    ui.spacing_mut().item_spacing.y = 0.0;

    // ---- Maschine
    sub(ui, &tx.t("fs.sec.machine"));
    c.text_row(ui, "name", "fs.name", 240.0);
    c.flag_row(ui, "start/must_home", "fs.mustHome", true);
    c.flag_row(ui, "start/check_limits", "fs.checkLimits", false);

    // ---- Achsen
    let list = axes(c.text);
    if !list.is_empty() {
        if !list.iter().any(|a| *a == c.st.axis) {
            c.st.axis = list[0].clone();
        }
        sub(ui, &tx.t("fs.sec.axes"));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for a in &list {
                let on = *a == c.st.axis;
                if chip(ui, &format!("  {}  ", a.to_ascii_uppercase()), on, true).clicked() {
                    c.st.axis = a.clone();
                }
            }
        });
        ui.add_space(6.0);
        let ax = format!("axes/{}", c.st.axis.to_ascii_lowercase());
        c.num_row(ui, &format!("{ax}/steps_per_mm"), "fs.steps", "");
        c.num_row(ui, &format!("{ax}/max_rate_mm_per_min"), "fs.rate", "mm/min");
        c.num_row(ui, &format!("{ax}/acceleration_mm_per_sec2"), "fs.acc", "mm/s²");
        c.num_row(ui, &format!("{ax}/max_travel_mm"), "fs.travel", "mm");
        c.flag_row(ui, &format!("{ax}/soft_limits"), "fs.soft", false);

        // diese Achse als zweiten Motor einer anderen Achse nutzen (z. B. A → Y2), Endschalter zieht mit um
        let me = c.st.axis.clone();
        // nur zu X, Y, Z – und nicht von X oder Y aus (dort wäre der Knopf eher ein Versehen)
        let xyz = |k: &str| matches!(k.to_ascii_lowercase().as_str(), "x" | "y" | "z");
        let from_ok = !matches!(me.to_ascii_lowercase().as_str(), "x" | "y");
        let targets: Vec<String> = list.iter().filter(|t| from_ok && xyz(t) && y::can_be_motor_of(c.text, &me, t)).cloned().collect();
        if !targets.is_empty() {
            let (l, h) = (tx.t("fs.asMotor"), tx.tv("fs.asMotorHint", &[("axis", me.to_ascii_uppercase())]));
            let w = targets.len() as f32 * 44.0 + 10.0;
            let mut pick = None;
            look::set_row(ui, &l, &h, w, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for t in targets.iter().rev() {
                    if chip(ui, &format!("→ {}2", t.to_ascii_uppercase()), false, on).on_hover_text(tx.tv("fs.asMotorTip", &[("from", me.to_ascii_uppercase()), ("to", t.to_ascii_uppercase())])).clicked() {
                        pick = Some(t.clone());
                    }
                }
            });
            if let Some(t) = pick {
                if let Some(n) = y::axis_to_motor(c.text, &me, &t) {
                    *c.text = n;
                    c.st.bufs.clear();
                    c.st.axis = t;
                }
            }
        }

        // Referenzfahrt
        sub(ui, &tx.t("fs.home"));
        let mut cyc: Vec<(String, String)> = vec![("0".into(), tx.t("fs.off"))];
        cyc.extend((1..=6).map(|n| (n.to_string(), n.to_string())));
        c.choice_row(ui, &format!("{ax}/homing/cycle"), "fs.cycle", &cyc, true, (!y::has(c.text, &format!("{ax}/homing"))).then_some("0"));
        if y::has(c.text, &format!("{ax}/homing")) {
            let dir = [("false".to_string(), tx.t("fs.minus")), ("true".to_string(), tx.t("fs.plus"))];
            c.choice_row(ui, &format!("{ax}/homing/positive_direction"), "fs.dir", &dir, true, Some("false"));
            c.num_row(ui, &format!("{ax}/homing/mpos_mm"), "fs.mpos", "mm");
            c.num_row(ui, &format!("{ax}/homing/seek_mm_per_min"), "fs.seek", "mm/min");
            c.num_row(ui, &format!("{ax}/homing/feed_mm_per_min"), "fs.feed", "mm/min");
        }

        // Motoren
        let motors: Vec<String> = y::children(c.text, &ax).into_iter().filter(|k| k.to_ascii_lowercase().starts_with("motor")).collect();
        let many = motors.len() > 1;
        for (i, m) in motors.iter().enumerate() {
            let mp = format!("{ax}/{}", m.to_ascii_lowercase());
            let title = if many { tx.tv("fs.motorN", &[("n", (i + 1).to_string())]) } else { tx.t("fs.motor") };
            sub(ui, &title);
            if let Some(d) = y::driver_of(c.text, &mp) {
                let dp = format!("{d}/direction_pin");
                if let Some(v) = c.get(&dp) {
                    let pin = Pin::parse(&v);
                    let mut rev = pin.low;
                    let ch = look::set_row(ui, &tx.t("fs.reverse"), &tx.t("fs.reverseHint"), 40.0, |ui| ui.add_enabled_ui(on, |ui| look::toggle(ui, &mut rev).changed()).inner);
                    if ch {
                        c.set(&dp, &Pin { low: rev, ..pin }.text());
                    }
                }
                c.num_row(ui, &format!("{d}/run_amps"), "fs.runAmps", "A");
                c.num_row(ui, &format!("{d}/hold_amps"), "fs.holdAmps", "A");
                let ms: Vec<(String, String)> = [1, 2, 4, 8, 16, 32, 64, 128, 256].iter().map(|n| (n.to_string(), n.to_string())).collect();
                c.choice_row(ui, &format!("{d}/microsteps"), "fs.micro", &ms, false, None);
            }
            c.pin_row(ui, &format!("{mp}/limit_neg_pin"), "fs.limNeg", "fs.limHint");
            c.pin_row(ui, &format!("{mp}/limit_pos_pin"), "fs.limPos", "fs.limHint");
            c.pin_row(ui, &format!("{mp}/limit_all_pin"), "fs.limAll", "fs.limHint");
            c.flag_row(ui, &format!("{mp}/hard_limits"), "fs.hard", false);
            c.num_row(ui, &format!("{mp}/pulloff_mm"), "fs.pulloff", "mm");
        }
    }

    // ---- Taster
    if y::has(c.text, "probe") {
        sub(ui, &tx.t("fs.sec.probe"));
        c.pin_row(ui, "probe/pin", "fs.probePin", "fs.probePinHint");
        c.pin_row(ui, "probe/toolsetter_pin", "fs.toolsetter", "fs.toolsetterHint");
        c.flag_row(ui, "probe/check_mode_start", "fs.checkStart", false);
        c.flag_row(ui, "probe/hard_stop", "fs.hardStop", false);
    }

    // ---- Welche Spindel bzw. welcher Laser gilt nach dem Einschalten? (Werkzeugnummer 0)
    let spindles = y::spindles(c.text);
    if spindles.len() > 1 {
        sub(ui, &tx.t("fs.active"));
        // nur für Bilder der Karte (pagelook::look_show)
        if std::env::var("CNC_NATIVE_SHOW").is_ok_and(|v| v == "setup.fnc") {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        let now = y::active_spindle(c.text);
        let mut pick = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for s in &spindles {
                let is = now.as_ref() == Some(s);
                if chip(ui, s, is, on).clicked() && !is {
                    pick = Some(s.clone());
                }
            }
        });
        ui.add_space(6.0);
        crate::emotext::label_lh(ui, &tx.t("fs.activeHint"), theme::font(10.2, W::Regular), MUTED, 1.45);
        ui.add_space(6.0);
        if now.is_none() {
            look::bar_note(ui, look::Note::Warn, &tx.t("fs.activeUnclear"));
        } else if now.as_deref().is_some_and(y::is_laser) {
            look::bar_note(ui, look::Note::Warn, &tx.t("fs.activeLaser"));
        }
        if let Some(t) = pick.and_then(|k| choose_active(c.text, &k, s_max)) {
            *c.text = t;
            c.st.bufs.clear();
        }
    }

    // ---- Spindel und Laser
    for s in spindles {
        let sp = s.to_ascii_lowercase();
        sub(ui, &tx.tv("fs.sec.spindle", &[("name", s.clone())]));
        c.num_row(ui, &format!("{sp}/tool_num"), "fs.tool", "");
        c.num_row(ui, &format!("{sp}/spinup_ms"), "fs.spinup", "ms");
        c.num_row(ui, &format!("{sp}/spindown_ms"), "fs.spindown", "ms");
        c.num_row(ui, &format!("{sp}/pwm_hz"), "fs.pwmHz", "Hz");
        c.flag_row(ui, &format!("{sp}/off_on_alarm"), "fs.offAlarm", false);
        c.text_row(ui, &format!("{sp}/speed_map"), "fs.speedMap", 240.0);
        // Laser: 100 % am Board und in CNC Craft bei verschiedenen S-Werten → umrechnen anbieten
        if let Some(top) = y::laser_top(c.text, &sp).filter(|t| y::is_laser(&s) && (t - s_max).abs() > 0.5) {
            let n = crate::jsmath::js_num;
            ui.add_space(6.0);
            look::bar_note(ui, look::Note::Warn, &tx.tv("fs.fitHint", &[("board", n(top)), ("smax", n(s_max))]));
            ui.add_space(6.0);
            if look::button_tone(ui, &tx.tv("fs.fit", &[("smax", n(s_max))]), look::Tone::Plain, on).clicked() {
                if let Some(t) = y::fit_laser(c.text, &sp, s_max) {
                    *c.text = t;
                    c.st.bufs.clear();
                }
            }
            ui.add_space(4.0);
        }
    }

    // ---- Kühlmittel
    if y::has(c.text, "coolant") {
        sub(ui, &tx.t("fs.sec.coolant"));
        c.pin_row(ui, "coolant/flood_pin", "fs.flood", "fs.coolHint");
        c.pin_row(ui, "coolant/mist_pin", "fs.mist", "fs.coolHint");
        c.num_row(ui, "coolant/delay_ms", "fs.coolDelay", "ms");
    }
    ui.add_space(12.0);
    crate::emotext::label_lh(ui, &tx.t("fs.more"), theme::font(10.4, W::Regular), MUTED, 1.45);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_axes_but_not_other_keys() {
        let t = "axes:\n  shared_stepper_disable_pin: NO_PIN\n  x:\n    steps_per_mm: 80\n  Y:\n    steps_per_mm: 80\n  a:\n    steps_per_mm: 1\n";
        assert_eq!(axes(t), ["x", "Y", "a"]);
    }

    #[test]
    fn choosing_the_laser_also_sets_its_s_value() {
        let t = "pwm:\n  tool_num: 0\n  speed_map: 0=0% 10000=100%\nLaser:\n  tool_num: 1\n  speed_map: 0=0% 255=100%\n";
        let l = choose_active(t, "Laser", 1000.0).unwrap();
        assert_eq!(l, "pwm:\n  tool_num: 1\n  speed_map: 0=0% 10000=100%\nLaser:\n  tool_num: 0\n  speed_map: 0=0% 1000=100%\n");
        // back to the router spindle: its own speed map is never touched
        assert_eq!(choose_active(&l, "pwm", 1000.0).unwrap(), l.replace("tool_num: 1", "tool_num: X").replace("tool_num: 0", "tool_num: 1").replace("tool_num: X", "tool_num: 0"));
        // a map nobody can read stays, but the laser becomes active
        let b = choose_active(&t.replace("0=0% 255=100%", "abc"), "Laser", 1000.0).unwrap();
        assert!(b.contains("speed_map: abc") && y::active_spindle(&b).as_deref() == Some("Laser"));
    }

    #[test]
    fn texts_in_all_languages() {
        let keys = [
            "fs.view.simple", "fs.view.text", "fs.sec.machine", "fs.name", "fs.nameHint", "fs.mustHome", "fs.mustHomeHint", "fs.checkLimits",
            "fs.checkLimitsHint", "fs.asMotor", "fs.asMotorHint", "fs.asMotorTip", "fs.sec.axes", "fs.steps", "fs.stepsHint", "fs.rate", "fs.rateHint", "fs.acc", "fs.accHint", "fs.travel",
            "fs.travelHint", "fs.soft", "fs.softHint", "fs.home", "fs.cycle", "fs.cycleHint", "fs.off", "fs.dir", "fs.dirHint", "fs.minus", "fs.plus",
            "fs.mpos", "fs.mposHint", "fs.seek", "fs.seekHint", "fs.feed", "fs.feedHint", "fs.motor", "fs.motorN", "fs.reverse", "fs.reverseHint",
            "fs.runAmps", "fs.runAmpsHint", "fs.holdAmps", "fs.holdAmpsHint", "fs.micro", "fs.microHint", "fs.limNeg", "fs.limPos", "fs.limAll",
            "fs.limHint", "fs.inv", "fs.invTip", "fs.pu", "fs.puTip", "fs.pinTip", "fs.hard", "fs.hardHint", "fs.pulloff", "fs.pulloffHint",
            "fs.sec.probe", "fs.probePin", "fs.probePinHint", "fs.toolsetter", "fs.toolsetterHint", "fs.checkStart", "fs.checkStartHint",
            "fs.hardStop", "fs.hardStopHint", "fs.sec.spindle", "fs.tool", "fs.toolHint", "fs.spinup", "fs.spinupHint", "fs.spindown",
            "fs.spindownHint", "fs.pwmHz", "fs.pwmHzHint", "fs.offAlarm", "fs.offAlarmHint", "fs.speedMap", "fs.speedMapHint", "fs.sec.coolant",
            "fs.active", "fs.activeHint", "fs.activeUnclear", "fs.activeLaser", "fs.fit", "fs.fitHint", "fs.roHint", "fs.flood", "fs.mist", "fs.coolHint", "fs.coolDelay", "fs.coolDelayHint", "fs.more", "fs.bad",
        ];
        for lang in ["de", "en", "fr", "es", "it", "nl", "pl", "zh"] {
            let p = format!("{}/../src/i18n/lang/{lang}.json", env!("CARGO_MANIFEST_DIR"));
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            for k in keys {
                assert!(v[k].as_str().is_some_and(|s| !s.trim().is_empty()), "{lang}: {k}");
            }
        }
    }
}
