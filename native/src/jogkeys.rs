//! FAHREN MIT DER TASTATUR UND ACHSEN A–C IM PROBESTÜCK (Maschine → Fahren) – wie src-ui/keyjog.rs und src-ui/extax.rs.
//!
//! Tastatur: Pfeile = X/Y, Bild auf/ab = Z. Eine Taste macht dasselbe wie der Pfeil-Knopf (ein Schritt, gleiche Prüfungen
//! und Bettgrenzen, machtab.rs) – oder mit „Fahren, solange gedrückt“ fährt sie, bis sie losgelassen wird (holdjog.rs).
//! Ab jedem Start aus, aus beim Trennen. Tasten zählen nur, solange die Pfeile zu sehen sind, das Fenster den Fokus hat,
//! kein Dialog offen ist und kein Eingabefeld die Tasten will; sonst wird sofort angehalten. Tasten-Wiederholung und
//! Tasten mit Umschalt/Strg/Alt/Befehl fahren nie; jede zweite Taste, während eine gehalten wird, hält an, und die
//! erste fährt erst nach neuem Drücken wieder (wie key_down in src-ui/keyjog.rs).
//! Achsen A–C: meldet die Steuerung mehr als drei Achsen, stehen sie unter den Pfeilen – Lage, ein Schritt zurück, vor,
//! auf 0 setzen. Wie weit eine Achse drehen darf, entscheidet die Steuerung (wie in der App).
//! Nicht an einer echten Maschine ausprobiert.
use crate::jsmath::{js_num, to_fixed};
use crate::theme::{self, Btn, Slot, W};
use crate::theme::TEXT;
use crate::App;
use eframe::egui::{self, vec2, Key, RichText};
use serde_json::Value;

#[derive(Default)]
pub struct KeyJog {
    pub on: bool,
    /// Bild, in dem die Pfeile zuletzt gezeichnet wurden
    pad_pass: u64,
    was_connected: bool,
}

impl KeyJog {
    /// Andere Maschine (slots.rs): Fahren mit der Tastatur ist erst nach einem neuen Haken wieder an
    pub fn switch(&mut self, connected: bool) {
        (self.on, self.was_connected) = (false, connected);
    }
}

/// Welche Taste welcher Pfeil ist (X, Y, Z)
pub fn key_dir(k: Key) -> Option<[f64; 3]> {
    Some(match k {
        Key::ArrowLeft => [-1.0, 0.0, 0.0],
        Key::ArrowRight => [1.0, 0.0, 0.0],
        Key::ArrowUp => [0.0, 1.0, 0.0],
        Key::ArrowDown => [0.0, -1.0, 0.0],
        Key::PageUp => [0.0, 0.0, 1.0],
        Key::PageDown => [0.0, 0.0, -1.0],
        _ => return None,
    })
}

/// Namen der Achsen nach Z aus dem Statusbericht (nur Großbuchstaben, höchstens drei)
pub fn ext_names(ext: &Value) -> String {
    ext["names"].as_str().unwrap_or("").chars().filter(|c| c.is_ascii_uppercase()).take(3).collect()
}

/// Jog-Zeile für eine Zusatzachse wie extax.rs: `$J=G21 G91 A1.000 F1000`; None ohne Weg
pub fn ext_jog_line(axis: char, step: f64, sign: f64, feed: f64) -> Option<String> {
    let d = step * sign;
    (d.is_finite() && d != 0.0).then(|| format!("$J=G21 G91 {axis}{} F{}", to_fixed(d, 3), js_num(feed)))
}

impl App {
    /// jedes Bild vor dem Zeichnen: Tasten an die Pfeile (nur wenn sie im letzten Bild zu sehen waren)
    pub fn keyjog_poll(&mut self, ctx: &egui::Context) {
        let conn = self.link.connected();
        if self.b3.keys.was_connected && !conn {
            // Verbindung weg: aus
            self.b3.keys.on = false;
        }
        self.b3.keys.was_connected = conn;
        let pass = ctx.cumulative_pass_nr();
        let visible = self.b3.keys.pad_pass + 1 >= pass;
        let focused = ctx.input(|i| i.viewport().focused) != Some(false) && ctx.input(|i| i.viewport().minimized) != Some(true);
        // offener Dialog (Modal im letzten Bild, eigenes Fenster) oder ein Textfeld will die Tasten
        let dialog = ctx.memory(|m| m.top_modal_layer().is_some()) || ctx.text_edit_focused() || self.b3.mac.dialog_open();
        if !(self.b3.keys.on && visible && conn && focused && !dialog) {
            // Fokus weg, Dialog, Textfeld, Reiter gewechselt, Haken aus: eine gehaltene Taste hält sofort an
            if self.b3.hold.key.take().is_some() {
                self.hold_release(ctx);
            }
            return;
        }
        // Tasten herausnehmen, damit sie nicht zusätzlich die Zeichnung verschieben
        let held = self.b3.hold.key;
        let (mut press, mut up, mut other) = (None::<(Key, [f64; 3])>, false, false);
        // Taste in demselben Bild gedrückt und schon wieder losgelassen (langsames Bild): ein Tipp, kein Halten
        let mut tap = false;
        ctx.input_mut(|i| {
            // zur Sicherheit: die gehaltene Taste ist gar nicht mehr unten (das Loslassen kam nicht an)
            up = held.is_some_and(|k| !i.key_down(k));
            i.events.retain(|e| match e {
                egui::Event::Key { key, pressed, repeat, modifiers, .. } => {
                    if *pressed && held.is_some_and(|h| h != *key) {
                        other = true; // eine zweite Taste
                    }
                    if !*pressed && held == Some(*key) {
                        up = true;
                    }
                    if !*pressed && press.is_some_and(|p| p.0 == *key) {
                        tap = true;
                    }
                    match key_dir(*key) {
                        Some(d) if modifiers.is_none() => {
                            if *pressed && !*repeat && press.is_none() {
                                press = Some((*key, d));
                            }
                            false
                        }
                        _ => true,
                    }
                }
                _ => true,
            });
        });
        if up {
            self.b3.hold.key = None;
            self.hold_release(ctx);
            return;
        }
        if other {
            // anhalten; die erste Taste bleibt „gehalten“, bis sie losgelassen und neu gedrückt wird
            self.hold_release(ctx);
            return;
        }
        if held.is_some() {
            return;
        }
        if let Some((k, d)) = press {
            if tap {
                // „solange gedrückt“ ist schon vorbei: nicht losfahren, es käme kein Loslassen mehr
                if !self.mui.hold {
                    self.jog(d);
                }
                return;
            }
            self.b3.hold.key = Some(k);
            if self.mui.hold {
                self.hold_press(d, ctx);
            } else {
                self.jog(d);
            }
        }
    }

    /// Haken „Mit der Tastatur fahren“ (über den Pfeilen)
    pub fn keyjog_toggle(&mut self, ui: &mut egui::Ui) {
        self.b3.keys.pad_pass = ui.ctx().cumulative_pass_nr();
        let mut on = self.b3.keys.on;
        let r = crate::rpsect::check(ui, &self.tx.t("hj.keys"), &mut on, true).on_hover_text(self.tx.t("hj.keysTip"));
        if r.changed() {
            self.b3.keys.on = on;
            // der Haken behält keine Tasten
            r.surrender_focus();
            if on {
                self.log(self.tx.t("hj.keysOn"));
            }
        }
    }

    /// Achsen A–C unter den Pfeilen (nichts bei drei Achsen)
    pub fn ext_axes(&mut self, ui: &mut egui::Ui) {
        let ext = self.link.ext.clone();
        let names = ext_names(&ext);
        if names.is_empty() || !self.link.connected() {
            return;
        }
        let w = ui.available_width();
        let mut act: Option<(char, f64)> = None;
        let mut zero: Option<char> = None;
        for (i, c) in names.chars().enumerate() {
            let v = |k: &str| ext[k][i].as_f64().map(|x| to_fixed(x, 3)).unwrap_or_else(|| "NaN".into());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_sized(vec2(w * 0.34, 22.0), egui::Label::new(RichText::new(format!("{c} {}", v("wpos"))).font(theme::font(10.0, W::Bold)).color(TEXT)))
                    .on_hover_text(self.tx.tv("m.extPos", &[("axis", c.to_string()), ("v", v("mpos"))]));
                let bw = (w * 0.66 - 12.0) / 3.0;
                for (label, sign) in [(format!("{c}−"), -1.0), (format!("{c}+"), 1.0)] {
                    if crate::press::tap(&theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(bw, 22.0)), None, &label, true).on_hover_text(self.tx.t("m.extJogTip"))) {
                        act = Some((c, sign));
                    }
                }
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(bw, 22.0)), None, &format!("{c}=0"), true).on_hover_text(self.tx.t("m.extZeroTip")).clicked() {
                    zero = Some(c);
                }
            });
        }
        if let Some((c, sign)) = act {
            self.ext_jog(c, sign);
        }
        if let Some(c) = zero {
            if self.probe.busy() || self.b3.mac.running() {
                self.log(self.tx.t("pr.running"));
            } else if let Err(e) = self.link.send(&crate::rules::zero_command(&c.to_string())) {
                self.err_line(e);
            }
        }
    }

    /// Gleiche Prüfungen wie ein Klick auf einen Pfeil (jog in extax.rs)
    fn ext_jog(&mut self, c: char, sign: f64) {
        if !self.link.connected() {
            return;
        }
        if self.link.has_job() {
            self.log(self.tx.t("m.why.job running"));
            return;
        }
        if self.probe.busy() || self.b3.mac.running() {
            self.log(self.tx.t("pr.running"));
            return;
        }
        let state = self.link.watch.snap().state;
        if state == "Alarm" {
            self.log(self.tx.t("m.unlockFirst"));
            return;
        }
        if state != "Idle" && state != "Jog" {
            self.log(self.tx.tv("m.jogNotIdle", &[("s", state)]));
            return;
        }
        let Some(line) = ext_jog_line(c, self.mui.step_now(), sign, self.mui.feed()) else { return };
        if let Err(e) = self.link.send(&line) {
            self.log(format!("{} {e}", self.tx.t("log.error")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::Board;
    use crate::mach::Link;
    use crate::texts::{Texts, LANGS};
    use serde_json::json;

    #[test]
    fn keys_like_the_app() {
        assert_eq!(key_dir(Key::ArrowLeft), Some([-1.0, 0.0, 0.0]));
        assert_eq!(key_dir(Key::ArrowUp), Some([0.0, 1.0, 0.0]));
        assert_eq!(key_dir(Key::PageDown), Some([0.0, 0.0, -1.0]));
        for k in [Key::A, Key::Enter, Key::Space, Key::Escape, Key::Home, Key::End] {
            assert_eq!(key_dir(k), None);
        }
    }

    #[test]
    fn ext_lines_like_the_app() {
        assert_eq!(ext_names(&json!({"names": "AB", "mpos": [1, 2], "wpos": [0, 0]})), "AB");
        assert_eq!(ext_names(&json!({"names": "a<b>CDEF"})), "CDE");
        assert_eq!(ext_names(&Value::Null), "");
        assert_eq!(ext_jog_line('A', 1.0, -1.0, 1000.0).as_deref(), Some("$J=G21 G91 A-1.000 F1000"));
        assert_eq!(ext_jog_line('C', 0.1, 1.0, 250.0).as_deref(), Some("$J=G21 G91 C0.100 F250"));
        assert_eq!(ext_jog_line('B', 0.0, 1.0, 250.0), None);
        assert_eq!(crate::rules::zero_command("A"), "G10 L20 P0 A0");
    }

    /// Statusbericht mit vier Achsen kommt bis in Link.ext und in den Stand der Abläufe
    #[test]
    fn four_axis_report_reaches_the_link() {
        let (_b, r, w) = Board::start([0.0; 3], [0.0; 3], Box::new(|_| false));
        let mut l = Link::default();
        l.attach(r, w);
        let emit = |name: &str, v: Value| l.watch.on_event(name, &v);
        emit("machine-status", json!({"state": "Idle", "mpos": [0, 0, 0], "wpos": [0, 0, 0], "ext": {"names": "A", "mpos": [90.5], "wpos": [0.5]}}));
        let s = l.watch.snap();
        assert_eq!((s.ext_mpos.clone(), s.ext_wpos.clone()), (vec![90.5], vec![0.5]));
        let _ = l.poll(&Texts::new("en"));
    }

    fn key(k: Key, pressed: bool) -> egui::Event {
        egui::Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE }
    }

    /// A tap shorter than one (slow) frame: press and release arrive together. Hold-to-jog must not start, a normal step
    /// is one step – and the next press works again
    #[test]
    fn a_tap_within_one_frame_never_keeps_driving() {
        let mut t = crate::slots::tests::app();
        let b = t.connect("/dev/cu.a");
        t.app.b3.keys.on = true;
        t.app.b3.keys.was_connected = true;
        let ctx = t.ctx.clone();
        let frame = |app: &mut crate::App, ev: Vec<egui::Event>| {
            let input = egui::RawInput { events: ev, focused: true, ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                app.b3.keys.pad_pass = ui.ctx().cumulative_pass_nr();
                app.keyjog_poll(&ctx);
                app.holdjog_poll(&ctx);
            });
        };
        let jogs = || b.lines().iter().filter(|l| l.starts_with("$J=")).count();
        t.app.mui.hold = true;
        frame(&mut t.app, vec![key(Key::ArrowRight, true), key(Key::ArrowRight, false)]);
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert_eq!((jogs(), t.app.b3.hold.key), (0, None));
        // held over several frames it drives; once the key is up (even if the release got lost) it stops
        frame(&mut t.app, vec![key(Key::ArrowRight, true)]);
        assert_eq!(t.app.b3.hold.key, Some(Key::ArrowRight));
        frame(&mut t.app, vec![key(Key::ArrowRight, false)]);
        assert_eq!(t.app.b3.hold.key, None);
        t.run_for(300);
        let before = jogs();
        t.app.mui.hold = false;
        for _ in 0..2 {
            frame(&mut t.app, vec![key(Key::ArrowRight, true), key(Key::ArrowRight, false)]);
            t.run_for(200);
        }
        assert_eq!(jogs(), before + 2, "{:?}", b.lines());
    }

    #[test]
    fn jog_texts_exist_in_every_language() {
        for (lang, _) in LANGS {
            let tx = Texts::new(lang);
            for k in ["hj.keys", "hj.keysTip", "hj.keysOn", "m.extPos", "m.extJogTip", "m.extZeroTip", "m.why.job running", "pr.running"] {
                assert!(tx.has(k), "{lang}: {k}");
            }
        }
    }
}
