//! OVERRIDES UND THC VON HAND IM PROBESTÜCK (Maschine → Werkzeug, unter Spindel/Laser/Brenner) – wie src-ui/spindlew.rs
//! (Override-Schieberegler, THC-Knöpfe), src/ui/spindlePanel.ts (thcLines), src/machine.ts (setOverride, RT) und
//! src-ui/machinfo.rs (override_bytes, hier abgeschrieben: die App rechnet es im Fenster).
//!
//! Vorschub, Spindel bzw. Laserleistung 10–200 % als Regler (Doppelklick = 100 %), dazu −/100 %/+ und Eilgang
//! 25/50/100 %. Wirkt sofort, auch mitten im Job. GRBL kennt nur die Echtzeit-Bytes 100 %, ±10 %, ±1 % (0x90–0x9D):
//! der Regler schickt die kürzeste Folge. Marlin bekommt wie in der App nur den Vorschub (marlin.rs macht daraus M220),
//! Ruida und K40 gar nichts – rohe GRBL-Bytes gehen nie an eine andere Steuerung.
//! Plasma: THC von Hand frei/sperren (externe Box: Ausgang M7/M8 bzw. M9; grblHAL: M65 P2 / M64 P2).
//! Nicht an einer echten Maschine ausprobiert.
use crate::jsmath::js_num;
use crate::protos::Conn;
use crate::theme::{self, Btn, Slot, W};
use crate::theme::MUTED;
use crate::App;
use eframe::egui::{self, vec2, RichText};
use serde_json::Value;
use std::time::{Duration, Instant};

/// Override-Grenzen von GRBL (unter 10 % geht nicht – „aus“ ist M5 bzw. Spindel-Stopp)
pub const OV_MIN: f64 = 10.0;
pub const OV_MAX: f64 = 200.0;
/// RT in src/machine.ts
pub const FEED: [u8; 5] = [0x90, 0x91, 0x92, 0x93, 0x94]; // 100 %, +10, −10, +1, −1
pub const SPINDLE: [u8; 5] = [0x99, 0x9a, 0x9b, 0x9c, 0x9d];
pub const RAPID100: u8 = 0x95;
pub const RAPID50: u8 = 0x96;
pub const RAPID25: u8 = 0x97;
/// so lange nach dem letzten Ziehen, bis der Regler schickt (setTimeout 150 im Fenster)
const SETTLE: Duration = Duration::from_millis(150);

/// `Math.round` von JS (halbe nach oben)
fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// Echtzeit-Bytes, um einen Override von `cur` auf `target` % zu bringen – override_bytes in src-ui/machinfo.rs:
/// kürzeste Folge (Breitensuche über 10 … 200, mit dem Abschneiden an den Grenzen wie GRBL). Kein gültiger Wert: nichts.
pub fn override_bytes(kind: &str, cur: f64, target: f64) -> Vec<u8> {
    let c = if kind == "feed" { FEED } else { SPINDLE };
    let clamp = |v: f64| OV_MIN.max(OV_MAX.min(js_round(v)));
    let (from, tgt) = (clamp(cur), clamp(target));
    if !from.is_finite() || !tgt.is_finite() || from == tgt {
        return vec![];
    }
    let step = |k: usize, v: f64| match k {
        0 => 100.0,
        1 => clamp(v + 10.0),
        2 => clamp(v - 10.0),
        3 => clamp(v + 1.0),
        _ => clamp(v - 1.0),
    };
    let key = |v: f64| v as i64;
    let mut prev: std::collections::HashMap<i64, (f64, usize)> = std::collections::HashMap::new();
    prev.insert(key(from), (from, usize::MAX));
    let mut q = vec![from];
    let mut i = 0;
    while i < q.len() {
        let v = q[i];
        i += 1;
        for k in 0..5 {
            let n = step(k, v);
            if prev.contains_key(&key(n)) {
                continue;
            }
            prev.insert(key(n), (v, k));
            if n == tgt {
                let mut out = vec![];
                let mut x = n;
                while x != from {
                    let (p, b) = prev[&key(x)];
                    out.insert(0, c[b]);
                    x = p;
                }
                return out;
            }
            q.push(n);
        }
    }
    vec![]
}

/// thcLines (spindlePanel.ts): Befehl, um die THC frei- (true) oder zu sperren; None = keine THC eingestellt
pub fn thc_lines(thc: &str, out: &str, on: bool) -> Option<String> {
    match thc {
        "external" => Some(if on { out.to_string() } else { "M9".into() }),
        "grblhal" => Some(if on { "M65 P2" } else { "M64 P2" }.into()),
        _ => None,
    }
}

/// Ist die THC frei? Externe Box an GRBL: aus dem gemeldeten Kühlmittel-Zustand (A:M bei M7, A:F bei M8);
/// sonst, was zuletzt von Hand geschaltet wurde (thc_active in spindlew.rs)
pub fn thc_active(thc: &str, out: &str, acc: Option<&str>, grbl: bool, manual: Option<bool>) -> Option<bool> {
    if thc == "external" && grbl {
        if let Some(a) = acc {
            return Some(a.contains(if out == "M7" { 'M' } else { 'F' }));
        }
    }
    manual
}

/// Byte an die Steuerung, das zu ihr passt: GRBL-Familie roh, Marlin nur Vorschub (übersetzt), Ruida/K40 nie
pub fn override_allowed(protocol: &str, b: u8) -> bool {
    match protocol {
        "grbl" => (0x90..=0x9D).contains(&b),
        "marlin" => (0x90..=0x94).contains(&b),
        _ => false,
    }
}

/// ein Regler (Vorschub = ov[0], Spindel = ov[2])
#[derive(Default)]
struct Slider {
    value: f64,
    /// wird gerade gezogen
    busy: bool,
    /// geändert, noch nicht geschickt (seit)
    pending: Option<Instant>,
}

#[derive(Default)]
pub struct OvUi {
    sliders: [Slider; 2],
    /// THC zuletzt von Hand (falls die Steuerung nichts meldet)
    thc_manual: Option<bool>,
    was_connected: bool,
}

impl OvUi {
    /// Andere Maschine (slots.rs): ein noch nicht geschickter Regler-Wert galt der alten und verfällt
    pub fn switch(&mut self, connected: bool) {
        *self = OvUi { was_connected: connected, ..OvUi::default() };
    }
}

/// Name links in einer Override-Zeile (.m-ov-row)
fn ov_label(ui: &mut egui::Ui, width: f32, text: &str) {
    ui.allocate_ui_with_layout(vec2(width, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(width);
        ui.add(egui::Label::new(RichText::new(text).font(theme::font(9.75, W::Regular)).color(MUTED)).truncate());
    });
}

impl App {
    /// ein Override-Byte senden (Klick auf −/100 %/+ oder Eilgang)
    fn ov_byte(&mut self, b: u8) -> bool {
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return false;
        }
        if !override_allowed(self.link.protocol(), b) {
            return false;
        }
        match self.link.override_byte(b) {
            Ok(()) => true,
            Err(e) => {
                self.err_line(e);
                false
            }
        }
    }

    /// Regler loslassen oder kurz ruhig: auf den Wert bringen (setOverride)
    fn ov_apply(&mut self, i: usize) {
        let (kind, idx) = if i == 0 { ("feed", 0) } else { ("spindle", 2) };
        self.b3.ov.sliders[i].pending = None;
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            self.b3.ov.sliders[i].value = self.link.ov[idx];
            return;
        }
        let target = self.b3.ov.sliders[i].value;
        self.ov_set(kind, target);
    }

    /// Override auf `target` % bringen (setOverride der App; auch die Knöpfe beim Bearbeiten in der Simulation).
    /// Nur verbunden, nur passende Bytes; Fehler in die Konsole
    pub(crate) fn ov_set(&mut self, kind: &str, target: f64) {
        let idx = if kind == "feed" { 0 } else { 2 };
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        for b in override_bytes(kind, self.link.ov[idx], target) {
            if !override_allowed(self.link.protocol(), b) {
                return;
            }
            if let Err(e) = self.link.override_byte(b) {
                self.log(format!("{} {e}", self.tx.t("log.error")));
                return;
            }
        }
        // bis der nächste Statusbericht kommt, gilt der neue Wert
        self.link.ov[idx] = OV_MIN.max(OV_MAX.min(js_round(target)));
    }

    /// jedes Bild: Verbinden/Trennen merken, wartende Regler schicken
    pub fn ov_poll(&mut self, ctx: &egui::Context) {
        let conn = self.link.connected();
        if conn != self.b3.ov.was_connected {
            self.b3.ov.was_connected = conn;
            self.b3.ov.thc_manual = None;
        }
        for i in 0..2 {
            if let Some(t) = self.b3.ov.sliders[i].pending {
                if t.elapsed() >= SETTLE {
                    self.ov_apply(i);
                } else {
                    ctx.request_repaint_after(SETTLE);
                }
            }
        }
    }

    fn ov_row(&mut self, ui: &mut egui::Ui, label: &str, bytes: [u8; 3], idx: usize) {
        let w = ui.available_width();
        let mut click = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ov_label(ui, w - 3.0 * 4.0 - 26.0 * 2.0 - 54.0, label);
            let shown = format!("{}%", js_num(self.b3.ov.sliders[if idx == 0 { 0 } else { 1 }].value));
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(26.0, 22.0)), None, "−", true).clicked() {
                click = Some(bytes[0]);
            }
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(54.0, 22.0)), None, &shown, true).on_hover_text(self.tx.t("m.ovResetTip")).clicked() {
                click = Some(bytes[1]);
            }
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(26.0, 22.0)), None, "+", true).clicked() {
                click = Some(bytes[2]);
            }
        });
        if let Some(b) = click {
            self.ov_byte(b);
        }
    }

    fn ov_slider(&mut self, ui: &mut egui::Ui, i: usize, idx: usize) {
        let conn = self.link.connected();
        let s = &mut self.b3.ov.sliders[i];
        // dem Board folgen (außer während man zieht oder ein Wert noch unterwegs ist)
        if !s.busy && s.pending.is_none() {
            s.value = self.link.ov[idx];
        }
        let w = ui.available_width();
        let mut v = s.value;
        let r = ui
            .scope(|ui| {
                crate::rpsect::slider_look(ui, w);
                ui.add_enabled(conn, egui::Slider::new(&mut v, OV_MIN..=OV_MAX).step_by(1.0).show_value(false).trailing_fill(true))
            })
            .inner;
        let s = &mut self.b3.ov.sliders[i];
        s.busy = r.dragged();
        if r.double_clicked() {
            s.value = 100.0;
            self.ov_apply(i);
            return;
        }
        if r.changed() {
            s.value = v;
            s.pending = Some(Instant::now());
        }
        if r.drag_stopped() {
            s.busy = false;
            self.ov_apply(i);
        }
    }

    /// Abschnitt „Overrides (live)“ (nicht bei Ruida/K40, wie in der App)
    pub fn override_section(&mut self, ui: &mut egui::Ui) {
        if matches!(self.link.protocol(), "ruida" | "k40") {
            return;
        }
        let mode = self.project.bed_mode(self.project.active).to_string();
        let marlin = self.link.protocol() == "marlin";
        crate::rpsect::ov_title(ui, &self.tx.t("m.overrides"));
        let feed = self.tx.t("m.ovFeed");
        self.ov_row(ui, &feed, [FEED[2], FEED[0], FEED[1]], 0);
        self.ov_slider(ui, 0, 0);
        if mode != "plasma" && !marlin {
            let label = self.tx.t(if mode == "laser" { "sp.ovPower" } else { "sp.ovSpindle" });
            self.ov_row(ui, &label, [SPINDLE[2], SPINDLE[0], SPINDLE[1]], 2);
            self.ov_slider(ui, 1, 2);
        }
        if !marlin {
            let w = ui.available_width();
            let rapid = format!("{}%", js_num(self.link.ov[1]));
            let mut click = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ov_label(ui, w - 3.0 * 48.0 - 12.0, &self.tx.t("m.ovRapid"));
                for (b, l) in [(RAPID25, "25%"), (RAPID50, "50%"), (RAPID100, "100%")] {
                    let kind = if l == rapid { Btn::Primary } else { Btn::Secondary };
                    if theme::text_button(ui, &mut self.icons, kind, Slot::Flow(vec2(48.0, 22.0)), None, l, true).clicked() {
                        click = Some(b);
                    }
                }
            });
            if let Some(b) = click {
                self.ov_byte(b);
            }
        }
        ui.add(egui::Label::new(RichText::new(self.tx.t("sp.ovHint")).font(theme::font(9.4, W::Regular)).color(MUTED)).wrap());
        // nach dem Auftrag fragen, ob die Werte bleiben sollen (livewin.rs)
        let key = crate::livewin::KEY;
        let mut ask = crate::settings::Settings::load().get(key).as_deref() != Some("off");
        if crate::controls::check(ui, &mut ask, self.tx.t("lv.ask")).on_hover_text(self.tx.t("lv.askTip")).changed() {
            crate::rpanel::store_keys(self, &[(key, if ask { "on" } else { "off" }.to_string())]);
        }
    }

    /// Plasma-Einstellungen der Höhenregelung (thc, thcOut)
    fn thc_set(&self) -> (String, String) {
        let st = crate::settings::Settings::load();
        let s = st.json("cnc_craft_plasma_settings").unwrap_or(Value::Null);
        let thc = s["thc"].as_str().unwrap_or("none").to_string();
        let out = s["thcOut"].as_str().unwrap_or("M8").to_string();
        (thc, out)
    }

    fn thc_switch(&mut self, on: bool) {
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        let (thc, out) = self.thc_set();
        let Some(line) = thc_lines(&thc, &out, on) else {
            self.log(self.tx.t("thc.manualNone"));
            return;
        };
        if self.link.has_job() || self.probe.busy() || self.runner.busy() || self.b3.mac.running() {
            self.log(self.tx.t("sp.jobRunning"));
            return;
        }
        self.b3.ov.thc_manual = Some(on);
        if let Err(e) = self.link.send(&line) {
            self.err_line(e);
        }
    }

    /// THC von Hand (Plasma, über dem Brenner-Test)
    pub fn thc_block(&mut self, ui: &mut egui::Ui) {
        let conn = self.link.connected();
        let (thc, out) = self.thc_set();
        let grbl = self.link.is_grbl();
        let acc = self.link.watch.snap().acc;
        let act = if conn { thc_active(&thc, &out, acc.as_deref(), grbl, self.b3.ov.thc_manual) } else { None };
        let text = if thc == "none" {
            self.tx.t("thc.stateNone")
        } else {
            match act {
                Some(true) => self.tx.t("thc.stateOn"),
                Some(false) => self.tx.t("thc.stateOff"),
                None => self.tx.t("thc.stateUnknown"),
            }
        };
        crate::rpsect::badge(ui, &text, act == Some(true));
        let can = conn && thc != "none" && !self.link.has_job() && !self.probe.busy() && !self.runner.busy() && !self.b3.mac.running();
        let w = ui.available_width();
        let mut click = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let bw = (w - 4.0) / 2.0;
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(bw, 24.0)), None, &self.tx.t("thc.on"), can).on_hover_text(self.tx.t("thc.onTip")).clicked() {
                click = Some(true);
            }
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(bw, 24.0)), None, &self.tx.t("thc.off"), can).on_hover_text(self.tx.t("thc.offTip")).clicked() {
                click = Some(false);
            }
        });
        if let Some(on) = click {
            self.thc_switch(on);
        }
        let hint = self.tx.tv(&format!("thc.manual.{thc}"), &[("out", out)]);
        ui.add(egui::Label::new(RichText::new(hint).font(theme::font(9.4, W::Regular)).color(MUTED)).wrap());
    }
}

/// für mach.rs: Override-Byte an die Verbindung (GRBL roh, Marlin übersetzt den Vorschub selbst)
pub fn send_override(c: &Conn, b: u8) -> Result<(), String> {
    match c {
        Conn::Grbl(m) if override_allowed("grbl", b) => m.realtime(b),
        Conn::Marlin(_) if override_allowed("marlin", b) => c.ctl().realtime(b),
        _ => Err("not-grbl".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::Board;
    use crate::mach::Link;
    use crate::machine::RT_STATUS;
    use crate::texts::{Texts, LANGS};

    /// Fälle wie mi_override_bytes der App (Breitensuche, Grenzen 10/200, Abschneiden wird genutzt)
    #[test]
    fn override_bytes_like_the_app() {
        assert_eq!(override_bytes("feed", 100.0, 100.0), Vec::<u8>::new());
        assert_eq!(override_bytes("feed", 100.0, 110.0), vec![0x91]);
        assert_eq!(override_bytes("feed", 100.0, 120.0), vec![0x91, 0x91]);
        assert_eq!(override_bytes("feed", 100.0, 99.0), vec![0x94]);
        assert_eq!(override_bytes("feed", 100.0, 125.0), vec![0x91, 0x91, 0x93, 0x93, 0x93, 0x93, 0x93]);
        assert_eq!(override_bytes("feed", 150.0, 100.0), vec![0x90]);
        // 200 nach 10: 100 %, dann 9 × −10
        assert_eq!(override_bytes("spindle", 200.0, 10.0), [vec![0x99], vec![0x9b; 9]].concat());
        // Abschneiden an 10: von 15 auf 10 ein Schritt −10
        assert_eq!(override_bytes("feed", 15.0, 10.0), vec![0x92]);
        assert_eq!(override_bytes("feed", 15.0, 5.0), vec![0x92]);
        assert_eq!(override_bytes("spindle", 195.0, 250.0), vec![0x9a]);
        // halbe Werte wie Math.round
        assert_eq!(override_bytes("feed", 100.0, 100.5), vec![0x93]);
        // wie machinfo.rs (f64::max): ein unbekannter Wert zählt als 10 %
        assert_eq!(override_bytes("feed", f64::NAN, 120.0), vec![0x90, 0x91, 0x91]);
    }

    #[test]
    fn thc_lines_and_state_like_the_app() {
        assert_eq!(thc_lines("external", "M8", true).as_deref(), Some("M8"));
        assert_eq!(thc_lines("external", "M7", false).as_deref(), Some("M9"));
        assert_eq!(thc_lines("grblhal", "M8", true).as_deref(), Some("M65 P2"));
        assert_eq!(thc_lines("grblhal", "M8", false).as_deref(), Some("M64 P2"));
        assert_eq!(thc_lines("none", "M8", true), None);
        assert_eq!(thc_active("external", "M8", Some("SF"), true, None), Some(true));
        assert_eq!(thc_active("external", "M7", Some("SF"), true, Some(true)), Some(false));
        assert_eq!(thc_active("external", "M8", None, true, Some(true)), Some(true));
        assert_eq!(thc_active("grblhal", "M8", Some("F"), true, None), None);
    }

    #[test]
    fn raw_bytes_only_for_grbl() {
        for b in 0x90..=0x9D {
            assert!(override_allowed("grbl", b));
            assert!(!override_allowed("ruida", b));
            assert!(!override_allowed("k40", b));
            assert!(!override_allowed("", b));
        }
        assert!(override_allowed("marlin", 0x91));
        assert!(!override_allowed("marlin", 0x96));
        assert!(!override_allowed("marlin", 0x9a));
        assert!(!override_allowed("grbl", 0x85));
        assert!(!override_allowed("grbl", 0x18));
    }

    /// gegen das Schein-GRBL: genau die Bytes, die die App schickt, und der gemeldete Wert kommt zurück
    #[test]
    fn bytes_reach_the_fake_board_and_ov_follows() {
        let none: crate::fakegrbl::Contact = Box::new(|_| false);
        let (b, rd, wr) = Board::start([0.0; 3], [0.0; 3], none);
        let mut link = Link::default();
        link.attach(rd, wr);
        let h = link.handle().unwrap();
        let t0 = Instant::now();
        let tx = Texts::new("en");
        while link.last_status.is_none() && t0.elapsed() < Duration::from_secs(3) {
            let _ = h.realtime(RT_STATUS);
            std::thread::sleep(Duration::from_millis(20));
            link.poll(&tx);
        }
        assert_eq!(link.ov, [100.0, 100.0, 100.0]);
        for byte in override_bytes("feed", link.ov[0], 125.0) {
            link.override_byte(byte).unwrap();
        }
        link.override_byte(RAPID25).unwrap();
        for byte in override_bytes("spindle", link.ov[2], 80.0) {
            link.override_byte(byte).unwrap();
        }
        let t0 = Instant::now();
        while link.ov != [125.0, 25.0, 80.0] && t0.elapsed() < Duration::from_secs(3) {
            let _ = h.realtime(RT_STATUS);
            std::thread::sleep(Duration::from_millis(20));
            link.poll(&tx);
        }
        assert_eq!(link.ov, [125.0, 25.0, 80.0]);
        let sent: Vec<String> = b.lines().into_iter().filter(|l| l.starts_with("<0x9")).collect();
        assert_eq!(sent, ["<0x91>", "<0x91>", "<0x93>", "<0x93>", "<0x93>", "<0x93>", "<0x93>", "<0x97>", "<0x9b>", "<0x9b>"]);
        // eine Steuerung, die keine Overrides kennt, bekommt nichts
        assert!(link.override_byte(0x85).is_err());
    }

    #[test]
    fn override_texts_exist_in_every_language() {
        let keys = [
            "m.overrides", "m.ovFeed", "m.ovRapid", "m.ovResetTip", "sp.ovSpindle", "sp.ovPower", "sp.ovHint", "thc.on", "thc.onTip", "thc.off",
            "thc.offTip", "thc.stateNone", "thc.stateOn", "thc.stateOff", "thc.stateUnknown", "thc.manualNone", "thc.manual.none",
            "thc.manual.external", "thc.manual.grblhal",
        ];
        for (lang, _) in LANGS {
            let tx = Texts::new(lang);
            for k in keys {
                assert!(tx.has(k), "{lang}: {k} fehlt");
            }
        }
    }
}
