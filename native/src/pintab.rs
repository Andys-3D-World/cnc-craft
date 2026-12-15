//! EINGÄNGE IM REITER MASCHINE → FAHREN („Status & Position“) – wie src-ui/pinh.rs der App:
//! Lämpchen je Eingang (Feld „Pn:“ im GRBL-Statusbericht, bei Marlin die Antwort auf M119), Wechsel in der Konsole,
//! Hinweis „alle Endschalter rot“, Endschalter testen ($21 kurz aus, nach einem Abbruch beim nächsten Verbinden zurück)
//! und 🔍 M119 bei Marlin. Gesendet wird dieselbe Folge wie in der App; die Zeilen mit Antwort-Warten laufen wie die
//! Antast-Abläufe im eigenen Faden (probeio.rs `Pio`): ein Stopp, Reset oder Trennen beendet sie.
//!
//! Sicherheit (.claude/skills/machine-safety, nichts an einer echten Maschine ausprobiert): Testen schaltet nur die
//! harten Endschalter ($21) aus – erst nach der Rückfrage `pin.testConfirm`, nie während eines Jobs; „Test beenden“
//! schaltet sie wieder ein; bricht die Verbindung im Test ab, merkt sich das Probestück den Anschluss (eigene Datei,
//! Schlüssel wie in der App) und schaltet $21 beim nächsten Verbinden wieder ein. Fahren ist im Test nicht gesperrt
//! (wie in der App) – der Warnhinweis `pin.testActive` steht solange über dem Knopf.
use crate::probeio::Pio;
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{DANGER, MUTED, SUCCESS, WARNING};
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, RichText, Sense, Stroke};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// Anschluss, an dem $21 für den Test ausgeschaltet ist (wie localStorage der App)
pub const KEY_TEST: &str = "cnc_craft_limit_test";
const AXES: [&str; 9] = ["X", "Y", "Z", "A", "B", "C", "U", "V", "W"];
const CTRL: [&str; 5] = ["D", "H", "S", "R", "E"];
const EXTRA: [&str; 3] = ["O", "M", "F"];

type Pins = Vec<String>;

/// Nachricht aus dem Faden
enum Msg {
    Log(String),
    /// `$$` gelesen: Wert von $21 (None = gibt es nicht)
    Have21(Option<String>),
    /// $21=0 angenommen: Test läuft ab jetzt
    Armed,
    /// $21=1 angenommen nach „Test beenden“
    Ended,
    /// $21=1 angenommen nach dem Wiederverbinden
    Restored,
    Done,
}

/// was die M119-Uhr tut, wenn sie abläuft
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tick {
    /// Abfrage fertig: Gesammeltes gilt
    Finish,
    /// nach der letzten Zeile: Sammeln beenden
    Drop,
}

#[derive(Default)]
pub struct PinUi {
    seen: Pins,
    last: Option<Pins>,
    marlin_pins: Option<Pins>,
    marlin_collect: Option<Pins>,
    timer: Option<(Instant, Tick)>,
    pub testing: bool,
    /// Rückfrage vor dem Test offen
    confirm: bool,
    /// Faden läuft
    rx: Option<Receiver<Msg>>,
    connected: bool,
    welcomes: u64,
    restore_at: Option<Instant>,
}

impl PinUi {
    /// Test läuft, wird vorbereitet oder gefragt ($21 ist am Board dann vielleicht aus)
    pub fn busy(&self) -> bool {
        self.testing || self.confirm || self.rx.is_some()
    }
}

fn add(set: &mut Pins, p: &str) {
    if !set.iter().any(|x| x == p) {
        set.push(p.to_string());
    }
}
fn has(set: &[String], p: &str) -> bool {
    set.iter().any(|x| x == p)
}

/// Pn-Feld → ausgelöste Eingänge (nur Großbuchstaben, ohne doppelte)
pub fn pins_of(raw: &str) -> Pins {
    let mut out = Pins::new();
    for ch in raw.to_uppercase().chars().filter(|ch| ch.is_ascii_uppercase()) {
        add(&mut out, &ch.to_string());
    }
    out
}

fn ci_starts(s: &str, p: &str) -> bool {
    s.len() >= p.len() && s.is_char_boundary(p.len()) && s[..p.len()].eq_ignore_ascii_case(p)
}
/// Rest nach dem Namen: `\s*:\s*(TRIGGERED|open)` (Groß/klein egal) – Some(true) = TRIGGERED
fn tail_state(rest: &str) -> Option<bool> {
    let r = rest.trim_start_matches(crate::wifiplan::js_ws);
    let r = r.strip_prefix(':')?;
    let r = r.trim_start_matches(crate::wifiplan::js_ws);
    if ci_starts(r, "triggered") {
        Some(true)
    } else if ci_starts(r, "open") {
        Some(false)
    } else {
        None
    }
}
/// `^([xyzijkuvw])\d?_(min|max)\s*:\s*(TRIGGERED|open)`/i → (Achse, ausgelöst)
pub fn match_axis(s: &str) -> Option<(char, bool)> {
    let a = s.chars().next()?;
    if !a.is_ascii() || !"xyzijkuvw".contains(a.to_ascii_lowercase()) {
        return None;
    }
    let mut rest = &s[1..];
    if rest.starts_with(|ch: char| ch.is_ascii_digit()) && rest[1..].starts_with('_') {
        rest = &rest[1..];
    }
    let rest = rest.strip_prefix('_')?;
    if !(ci_starts(rest, "min") || ci_starts(rest, "max")) {
        return None;
    }
    Some((a, tail_state(&rest[3..])?))
}
/// `^(z_probe|probe|z_min_probe|bltouch)\s*:\s*(TRIGGERED|open)`/i → ausgelöst
pub fn match_probe(s: &str) -> Option<bool> {
    for alt in ["z_probe", "probe", "z_min_probe", "bltouch"] {
        if ci_starts(s, alt) {
            if let Some(v) = tail_state(&s[alt.len()..]) {
                return Some(v);
            }
        }
    }
    None
}

/// `a.code > 0 ? errorText(a.code) : String(a.code)`
fn err_of(tx: &Texts, code: i64) -> String {
    if code > 0 {
        let k = format!("grbl.err.{code}");
        return if tx.has_key(&k) { tx.t(&k) } else { tx.t("grbl.errUnknown") };
    }
    code.to_string()
}

/// $21 setzen und auf die Antwort warten (set_hard in pinh.rs); bei Fehler eine Zeile in die Konsole
fn set_hard(io: &Pio, on: bool) -> bool {
    let a = io.send_and_wait(&format!("$21={}", if on { 1 } else { 0 }), 5000.0, false);
    if !a.ok {
        io.log(io.tx.tv("pin.testFail", &[("e", err_of(&io.tx, a.code))]));
        return false;
    }
    true
}

/// `$21` still lesen (`$$`, wie sendAndWait(…, quiet) der App)
pub fn read21(io: &Pio) -> Option<String> {
    if io.stopped() {
        return None;
    }
    io.send_and_wait("$$", 5000.0, true);
    io.w.setting("$21")
}

/// Test an: `$21=0`; steht noch ein Alarm vom letzten Druck, ohne harte Endschalter entsperren (`$X`). `armed` meldet,
/// sobald $21 aus ist. false = $21 nicht angenommen (dann geht nichts weiter hinaus)
pub fn arm(io: &Pio, armed: impl FnOnce()) -> bool {
    if io.stopped() || !set_hard(io, false) {
        return false;
    }
    armed();
    if io.state() == "Alarm" && !io.stopped() {
        io.send_and_wait("$X", 5000.0, false);
    }
    true
}

/// Test aus (oder nach dem Wiederverbinden): `$21=1`
pub fn disarm(io: &Pio) -> bool {
    set_hard(io, true)
}

/// Number(v) == 0 (JavaScript)
fn is_zero(v: &str) -> bool {
    let t = v.trim();
    t.is_empty() || t.parse::<f64>().is_ok_and(|n| n == 0.0)
}

impl App {
    /// Protokoll für die Anzeige: verbunden das der Verbindung, sonst das der gewählten Maschine
    fn pin_proto(&self) -> &'static str {
        if self.link.connected() {
            self.link.protocol()
        } else {
            self.saved_proto()
        }
    }

    /// aktueller Zustand: None = unbekannt (current in pinh.rs)
    fn pin_current(&self) -> Option<Pins> {
        if !self.link.connected() {
            return None;
        }
        match self.link.protocol() {
            "marlin" => self.pins.marlin_pins.clone(),
            "grbl" if !self.link.state.is_empty() => Some(pins_of(&self.link.watch.snap().pins)),
            _ => None,
        }
    }

    fn pin_hal(&self) -> bool {
        let f = self.link.firmware.as_deref().unwrap_or("").to_ascii_lowercase();
        f.contains("grblhal") || f.contains("fluidnc")
    }

    fn pin_label(&self, p: &str) -> String {
        if AXES.contains(&p) {
            return p.to_string();
        }
        self.tx.t(&format!("pin.name.{p}"))
    }
    fn pin_long(&self, p: &str) -> String {
        if AXES.contains(&p) {
            self.tx.tv("pin.axisName", &[("a", p.to_string())])
        } else {
            self.tx.t(&format!("pin.long.{p}"))
        }
    }

    fn pin_spawn(&mut self, ctx: &egui::Context, f: impl FnOnce(&Pio, &Sender<Msg>) + Send + 'static) -> bool {
        let Some(m) = self.link.handle() else {
            self.log(self.tx.t("conn.connectFirst"));
            return false;
        };
        let (tx, rx) = channel::<Msg>();
        let (t2, c) = (tx.clone(), ctx.clone());
        let io = Pio::new(m, self.link.watch.clone(), self.link.stop_counter(), Texts::new(&self.tx.lang), Box::new(move |s| {
            let _ = t2.send(Msg::Log(s));
            c.request_repaint();
        }));
        let c = ctx.clone();
        std::thread::spawn(move || {
            f(&io, &tx);
            let _ = tx.send(Msg::Done);
            c.request_repaint();
        });
        self.pins.rx = Some(rx);
        true
    }

    fn pin_store(&self, port: Option<String>) {
        let mut own = crate::natstore::Store::load();
        match port {
            Some(p) => own.set(KEY_TEST, p),
            None => own.remove(KEY_TEST),
        }
        let _ = own.save();
    }

    /// jedes Bild: Antworten des Fadens, Verbinden/Trennen, M119-Uhr, $21 nach dem Wiederverbinden, Wechsel melden
    pub fn pin_poll(&mut self, ctx: &egui::Context) {
        let msgs: Vec<Msg> = match &self.pins.rx {
            Some(rx) => rx.try_iter().collect(),
            None => vec![],
        };
        for m in msgs {
            match m {
                Msg::Log(s) => self.log(s),
                Msg::Have21(v) => self.pin_check21(v),
                Msg::Armed => {
                    self.pins.testing = true;
                    let t = self.link.target.clone();
                    self.pin_store(Some(if t.is_empty() { "?".into() } else { t }));
                }
                Msg::Ended => {
                    self.pins.testing = false;
                    self.pin_store(None);
                    self.log(self.tx.t("pin.testOff"));
                }
                Msg::Restored => {
                    self.pin_store(None);
                    self.log(self.tx.t("pin.testRestored"));
                }
                Msg::Done => self.pins.rx = None,
            }
        }
        // Verbinden/Trennen
        let conn = self.link.connected();
        if conn != self.pins.connected {
            self.pins.connected = conn;
            self.pins.seen.clear();
            self.pins.marlin_pins = None;
            self.pins.last = None;
            // Verbindung weg im Test: $21 bleibt am Board aus → beim nächsten Verbinden zurücksetzen (Schlüssel bleibt)
            if !conn {
                self.pins.testing = false;
                self.pins.confirm = false;
                self.pins.restore_at = None;
            }
        }
        if self.link.welcomes != self.pins.welcomes {
            self.pins.welcomes = self.link.welcomes;
            if conn {
                self.pins.restore_at = Some(Instant::now() + Duration::from_millis(1500));
            }
        }
        if let Some(t) = self.pins.restore_at {
            if Instant::now() >= t {
                self.pins.restore_at = None;
                self.pin_restore(ctx);
            } else {
                ctx.request_repaint_after(t - Instant::now());
            }
        }
        // M119: Uhr
        if let Some((t, what)) = self.pins.timer {
            if Instant::now() >= t {
                self.pins.timer = None;
                match what {
                    Tick::Finish => {
                        if let Some(col) = self.pins.marlin_collect.take() {
                            self.pins.marlin_pins = Some(col);
                        }
                    }
                    Tick::Drop => self.pins.marlin_collect = None,
                }
            } else {
                ctx.request_repaint_after(t - Instant::now());
            }
        }
        // Wechsel in der Konsole
        let st = self.pin_current();
        if let Some(s) = &st {
            for p in s {
                add(&mut self.pins.seen, p);
            }
        }
        if let (Some(s), Some(l)) = (&st, &self.pins.last) {
            let nm = |p: &str| if AXES.contains(&p) { self.pin_long(p) } else { self.pin_label(p) };
            let mut lines = vec![];
            for p in s {
                if !has(l, p) {
                    lines.push(self.tx.tv("pin.logHit", &[("name", nm(p))]));
                }
            }
            for p in l {
                if !has(s, p) {
                    lines.push(self.tx.tv("pin.logFree", &[("name", nm(p))]));
                }
            }
            for l in lines {
                self.log(l);
            }
        }
        self.pins.last = st;
    }

    /// eine Textzeile von Marlin (Antwort auf M119)
    pub fn pin_marlin_line(&mut self, text: &str) {
        if self.link.protocol() != "marlin" {
            return;
        }
        let s = text.trim_matches(crate::wifiplan::js_ws);
        if s.to_ascii_lowercase().contains("reporting endstop status") {
            self.pins.marlin_collect = Some(Pins::new());
            return;
        }
        let ma = match_axis(s);
        let pr = match_probe(s);
        if ma.is_none() && pr.is_none() {
            return;
        }
        let b = &mut self.pins;
        if b.marlin_collect.is_none() {
            b.marlin_collect = Some(b.marlin_pins.clone().unwrap_or_default());
        }
        let col = b.marlin_collect.as_mut().expect("eben gesetzt");
        if let Some((a, hit)) = ma {
            let a = match a.to_ascii_uppercase() {
                'I' => 'A',
                'J' => 'B',
                'K' => 'C',
                x => x,
            };
            if hit {
                add(col, &a.to_string());
            }
        }
        if pr == Some(true) {
            add(col, "P");
        }
        // sofort anzeigen (Zwischenstand), endgültig nach der Pause
        b.marlin_pins = b.marlin_collect.clone();
        b.timer = Some((Instant::now() + Duration::from_millis(800), Tick::Drop));
    }

    fn pin_m119(&mut self) {
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        self.pins.marlin_collect = Some(Pins::new());
        // Antwortzeilen kommen kurz nacheinander; nach einer Pause gilt die Abfrage als fertig
        self.pins.timer = Some((Instant::now() + Duration::from_millis(1500), Tick::Finish));
        if let Err(e) = self.link.send("M119") {
            self.err_line(e);
        }
    }

    /// Knopf „Endschalter testen“ / „Test beenden“ (test_click in pinh.rs)
    fn pin_test_click(&mut self, ctx: &egui::Context) {
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        if !self.link.is_grbl() || self.pins.rx.is_some() {
            return;
        }
        if self.pins.testing {
            self.pin_spawn(ctx, |io, tx| {
                if disarm(io) {
                    let _ = tx.send(Msg::Ended);
                }
            });
            return;
        }
        if self.link.has_job() {
            self.log(self.tx.t("sp.jobRunning"));
            return;
        }
        if self.link.settings.contains_key("$21") {
            let v = self.link.settings.get("$21").cloned();
            self.pin_check21(v);
            return;
        }
        // $21 noch unbekannt: still `$$` lesen
        self.pin_spawn(ctx, |io, tx| {
            let _ = tx.send(Msg::Have21(read21(io)));
        });
    }

    fn pin_check21(&mut self, v: Option<String>) {
        match v {
            None => self.log(self.tx.t("pin.testNoSetting")),
            Some(v) if is_zero(&v) => self.log(self.tx.t("pin.testAlreadyOff")),
            Some(_) => self.pins.confirm = true,
        }
    }

    /// nach „OK“ in der Rückfrage: $21=0; steht noch ein Alarm (letzter Druck), ohne harte Endschalter entsperren
    fn pin_test_go(&mut self, ctx: &egui::Context) {
        if !self.link.connected() || !self.link.is_grbl() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        if self.link.has_job() {
            self.log(self.tx.t("sp.jobRunning"));
            return;
        }
        let on = self.tx.t("pin.testOn");
        self.pin_spawn(ctx, move |io, tx| {
            if arm(io, || {
                let _ = tx.send(Msg::Armed);
            }) {
                let _ = tx.send(Msg::Log(on));
            }
        });
    }

    /// Nach einem Abbruch im Test: $21 beim nächsten Verbinden wieder einschalten (restore_after_reconnect)
    fn pin_restore(&mut self, ctx: &egui::Context) {
        let own = crate::natstore::Store::load();
        let Some(port) = own.get(KEY_TEST).filter(|p| !p.is_empty()).map(str::to_string) else { return };
        if !self.link.connected() || !self.link.is_grbl() || self.pins.testing || self.pins.rx.is_some() {
            return;
        }
        if port != "?" && !self.link.target.is_empty() && port != self.link.target {
            return;
        }
        self.pin_spawn(ctx, |io, tx| {
            if disarm(io) {
                let _ = tx.send(Msg::Restored);
            }
        });
    }

    /// Lämpchen, Hinweise und Knöpfe unter der Lage (pinLeds in panels.rs) – nicht bei Ruida/K40
    pub fn pin_section(&mut self, ui: &mut egui::Ui) {
        let proto = self.pin_proto();
        if proto == "ruida" || proto == "k40" {
            return;
        }
        let st = self.pin_current();
        let seen = self.pins.seen.clone();
        let axes: Vec<&str> = ["X", "Y", "Z"].into_iter().chain(AXES[3..].iter().copied().filter(|a| has(&seen, a))).collect();
        let marlin = proto == "marlin";
        let ctrl: Vec<&str> = if marlin { vec![] } else { CTRL.iter().copied().filter(|x| *x != "E" || self.pin_hal() || has(&seen, x)).collect() };
        let extra: Vec<&str> = EXTRA.iter().copied().filter(|x| *x != "O" && has(&seen, x)).collect();
        // Zeile 1: Achsen | Taster (Tür-Ausgang O nur, wenn schon gesehen)
        let mut main: Vec<(&str, bool)> = axes.iter().map(|a| (*a, false)).collect();
        main.push(("|", false));
        main.push(("P", false));
        if has(&seen, "O") {
            main.push(("O", true));
        }
        self.pin_row(ui, &main, &st);
        let mut row2: Vec<(&str, bool)> = ctrl.iter().map(|x| (*x, false)).collect();
        row2.extend(extra.iter().map(|x| (*x, *x == "M")));
        if !row2.is_empty() {
            self.pin_row(ui, &row2, &st);
        }
        // alle Endschalter gleichzeitig rot → meist Öffner mit falscher Invertierung
        let all_hit = st.as_ref().is_some_and(|s| self.link.is_grbl() && ["X", "Y", "Z"].iter().all(|a| has(s, a)) && !self.link.state.starts_with("Home"));
        if all_hit {
            ui.add(egui::Label::new(RichText::new(self.tx.t("pin.allHit")).font(theme::font(9.2, W::Regular)).color(WARNING)).wrap());
        }
        let w = ui.available_width();
        let ctx = ui.ctx().clone();
        if marlin {
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 24.0)), Some("search"), &self.tx.t("pin.m119"), true).on_hover_text(self.tx.t("pin.m119Tip")).clicked() {
                self.pin_m119();
            }
        } else {
            if self.pins.testing {
                ui.add(egui::Label::new(RichText::new(self.tx.t("pin.testActive")).font(theme::font(9.4, W::Semi)).color(WARNING)).wrap());
            }
            let (icon, text, kind) = if self.pins.testing { ("check", self.tx.t("pin.testEnd"), Btn::Primary) } else { ("flask", self.tx.t("pin.test"), Btn::Secondary) };
            if theme::text_button(ui, &mut self.icons, kind, Slot::Flow(vec2(w, 24.0)), Some(icon), &text, self.pins.rx.is_none()).on_hover_text(self.tx.t("pin.testTip")).clicked() {
                self.pin_test_click(&ctx);
            }
        }
        if self.pins.confirm {
            let mut close = false;
            egui::Modal::new(egui::Id::unique("pin-test-confirm")).show(&ctx, |ui| {
                ui.set_max_width(440.0);
                ui.add(egui::Label::new(self.tx.t("pin.testConfirm")).wrap());
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(self.tx.t("dlg.cancel")).clicked() {
                        close = true;
                    }
                    if ui.button(RichText::new(self.tx.t("nat.ok")).strong()).clicked() {
                        close = true;
                        self.pin_test_go(&ctx);
                    }
                });
            });
            if close {
                self.pins.confirm = false;
            }
        }
    }

    /// eine Zeile Lämpchen (`warn` = ausgelöst nur gelb, z. B. M = Nebel); "|" = Trennstrich
    fn pin_row(&self, ui: &mut egui::Ui, items: &[(&str, bool)], st: &Option<Pins>) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
            for (p, warn_only) in items {
                if *p == "|" {
                    let (r, _) = ui.allocate_exact_size(vec2(1.0, 18.0), Sense::hover());
                    ui.painter().line_segment([r.center_top(), r.center_bottom()], Stroke::new(1.0, theme::BORDER));
                    continue;
                }
                let on = st.as_ref().is_some_and(|s| has(s, p));
                let (col, key) = match st {
                    None => (Color32::from_gray(0x55), "pin.unknown"),
                    Some(_) if on => (if *warn_only { WARNING } else { DANGER }, "pin.triggered"),
                    Some(_) => (SUCCESS, "pin.free"),
                };
                let label = self.pin_label(p);
                let g = ui.painter().layout_no_wrap(label, theme::font(9.0, W::Semi), MUTED);
                let (r, resp) = ui.allocate_exact_size(vec2(14.0 + g.size().x, 18.0), Sense::hover());
                let pt = ui.painter();
                pt.circle_filled(pos2(r.min.x + 5.0, r.center().y), 4.5, col);
                pt.galley(pos2(r.min.x + 13.0, r.center().y - g.size().y / 2.0), g, MUTED);
                resp.on_hover_text(format!("{}: {}", self.pin_long(p), self.tx.t(key)));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::LANGS;

    #[test]
    fn pins_and_marlin_lines_like_the_app() {
        assert_eq!(pins_of("XzP"), vec!["X", "Z", "P"]);
        assert_eq!(pins_of(""), Pins::new());
        assert_eq!(match_axis("x_min: TRIGGERED"), Some(('x', true)));
        assert_eq!(match_axis("Z2_max : open"), Some(('Z', false)));
        assert_eq!(match_axis("i_min: triggered"), Some(('i', true)));
        assert_eq!(match_axis("q_min: open"), None);
        assert_eq!(match_axis("x_mid: open"), None);
        assert_eq!(match_probe("z_probe: TRIGGERED"), Some(true));
        assert_eq!(match_probe("bltouch: open"), Some(false));
        assert_eq!(match_probe("filament: open"), None);
        assert!(is_zero("0") && is_zero("0.000") && !is_zero("1"));
    }

    /// Schein-Board: genau die Zeilen der App – `$$` (still), `$21=0`, im Alarm `$X`; beenden `$21=1`. Ohne $21 am
    /// Board (error:3) kommt die Fehlermeldung und sonst nichts
    #[test]
    fn test_mode_sends_what_the_app_sends() {
        use crate::fakegrbl::{Board, DEFAULT_SETTINGS};
        use crate::mach::Link;
        use crate::machine::RT_STATUS;
        use std::sync::{Arc, Mutex};
        let (b, rd, wr) = Board::start([0.0; 3], [0.0; 3], Box::new(|_| false));
        b.sim.lock().unwrap().settings = format!("{DEFAULT_SETTINGS}$21=1\r\n");
        let mut link = Link::default();
        link.attach(rd, wr);
        let h = link.handle().unwrap();
        let t0 = Instant::now();
        while link.watch.snap().reports == 0 {
            let _ = h.realtime(RT_STATUS);
            assert!(t0.elapsed() < Duration::from_secs(3), "no status");
            std::thread::sleep(Duration::from_millis(10));
        }
        let out = Arc::new(Mutex::new(vec![]));
        let o = out.clone();
        let io = Pio::new(h, link.watch.clone(), link.stop_counter(), Texts::new("en"), Box::new(move |s| o.lock().unwrap().push(s)));
        assert_eq!(read21(&io).as_deref(), Some("1"));
        b.sim.lock().unwrap().state = "Alarm";
        // warten, bis der Status den Alarm meldet
        let t0 = Instant::now();
        while io.state() != "Alarm" {
            let _ = io.realtime(RT_STATUS);
            assert!(t0.elapsed() < Duration::from_secs(3), "no alarm");
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut armed = false;
        assert!(arm(&io, || armed = true));
        assert!(armed);
        assert!(disarm(&io));
        assert_eq!(b.log.lock().unwrap().clone(), ["$$", "$21=0", "$X", "$21=1"]);
        // Board ohne $21: Fehler 3, kein $X, Test nicht an
        b.log.lock().unwrap().clear();
        b.sim.lock().unwrap().settings = DEFAULT_SETTINGS.into();
        let mut armed = false;
        assert!(!arm(&io, || armed = true));
        assert!(!armed);
        assert_eq!(b.log.lock().unwrap().clone(), ["$21=0"]);
        let en = Texts::new("en");
        assert!(out.lock().unwrap().contains(&en.tv("pin.testFail", &[("e", err_of(&en, 3))])));
        // nach einem Stopp geht nichts mehr hinaus
        b.log.lock().unwrap().clear();
        link.stop().unwrap();
        assert!(!arm(&io, || {}));
        assert!(b.log.lock().unwrap().iter().all(|l| l.starts_with('<')));
    }

    #[test]
    fn pin_texts_exist_in_every_language() {
        for (lang, _) in LANGS {
            let t = Texts::new(lang);
            for k in ["pin.test", "pin.testTip", "pin.testEnd", "pin.testActive", "pin.testConfirm", "nat.ok", "pin.testFail", "pin.testOff", "pin.testOn", "pin.testRestored", "pin.testNoSetting", "pin.testAlreadyOff", "pin.m119", "pin.m119Tip", "pin.allHit", "pin.logHit", "pin.logFree", "pin.unknown", "pin.triggered", "pin.free", "pin.axisName"] {
                assert!(t.has(k), "{lang}: {k}");
            }
            for p in ["P", "D", "H", "S", "R", "E", "O", "M", "F"] {
                assert!(t.has(&format!("pin.name.{p}")) && t.has(&format!("pin.long.{p}")), "{lang}: {p}");
            }
        }
    }
}
