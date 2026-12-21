//! VERBINDUNGSARTEN IM PROBESTÜCK: GRBL-Familie, Marlin, Ruida, K40 – wie `Conn` in src-tauri/src/lib.rs.
//! Die Steuerungen selbst sind die Module der App (machine.rs, marlin.rs, ruida.rs, k40.rs, über controller.rs
//! aufgerufen); hier steht nur, was lib.rs dazwischen tut: Optionen für Ruida/K40 (`rd_options`, `k40_options`),
//! der Halt vor dem Trennen (`stop_for_close`) und welches Protokoll die gewählte Maschine spricht.
//!
//! Sicherheit (.claude/skills/machine-safety): GRBL-Echtzeit-Bytes gehen nur an GRBL. Marlin, Ruida und K40 bekommen
//! sie nie roh – ihre Module übersetzen sie selbst (Marlin: 0x18/0x85 → M410 + M5, Ruida: 0x18 → Stopp D8 01, K40:
//! 0x18 → „I“). Nichts davon ist an einer echten Maschine ausprobiert.
use crate::controller::MachineController;
use crate::k40::{K40Options, K40};
use crate::machine::Machine;
use crate::marlin::Marlin;
use crate::ruida::{Origin, RdOptions, Ruida};
use serde_json::Value;
use std::time::Duration;

/// Eine Verbindung: GRBL-Familie, Marlin, Ruida oder K40 (Conn in lib.rs)
#[derive(Clone)]
pub enum Conn {
    Grbl(Machine),
    Marlin(Marlin),
    Ruida(Ruida),
    K40(K40),
}

impl From<Machine> for Conn {
    fn from(m: Machine) -> Self {
        Conn::Grbl(m)
    }
}

impl Conn {
    /// Gemeinsame Schnittstelle der Steuerung (controller.rs)
    pub fn ctl(&self) -> &dyn MachineController {
        match self {
            Conn::Grbl(c) => c,
            Conn::Marlin(c) => c,
            Conn::Ruida(c) => c,
            Conn::K40(c) => c,
        }
    }

    /// "grbl", "marlin", "ruida", "k40" (machine.protocol der App)
    pub fn protocol(&self) -> &'static str {
        match self {
            Conn::Grbl(_) => "grbl",
            Conn::Marlin(_) => "marlin",
            Conn::Ruida(_) => "ruida",
            Conn::K40(_) => "k40",
        }
    }

    pub fn is_alive(&self) -> bool {
        self.ctl().is_alive()
    }

    pub fn shutdown(&self) {
        self.ctl().shutdown()
    }

    /// Job nach dem Wissen der Steuerung selbst (nur GRBL und Marlin wissen es; Ruida/K40 melden es nicht nach außen)
    pub fn own_job(&self) -> Option<bool> {
        match self {
            Conn::Grbl(m) => Some(m.has_job()),
            Conn::Marlin(m) => Some(m.has_job()),
            Conn::Ruida(_) | Conn::K40(_) => None,
        }
    }

    /// Job nach dem Wissen der Steuerung; Ruida/K40 wissen es nicht (false) – dort zählt `Link::has_job`
    pub fn has_job(&self) -> bool {
        self.own_job().unwrap_or(false)
    }
    pub fn send_line(&self, line: &str) -> Result<u64, String> {
        self.ctl().send_line(line)
    }
    /// Zeile eines Ablaufs (Rahmen, Makro): nach einem Stopp (`stopped`, wird in `Link::stop` vor dem Halt gesetzt) geht
    /// nichts mehr hinaus. Marlin prüft es unter der Sperre der Warteschlange; bei Ruida und K40 folgt auf eine Zeile,
    /// die sich mit dem Stopp überschnitten hat, noch ein Stopp
    pub fn send_line_unless(&self, line: &str, stopped: &dyn Fn() -> bool) -> Result<u64, String> {
        if let Conn::Marlin(m) = self {
            return m.send_line_unless(line, stopped);
        }
        if stopped() {
            return Err("stopped".into());
        }
        let id = self.send_line(line)?;
        if matches!(self, Conn::Ruida(_) | Conn::K40(_)) && stopped() {
            let _ = self.ctl().stop_job();
            return Err("stopped".into());
        }
        Ok(id)
    }
    /// GRBL-Echtzeit-Byte; die anderen Module übersetzen es selbst, es geht nie roh hinaus
    pub fn realtime(&self, b: u8) -> Result<(), String> {
        self.ctl().realtime(b)
    }
    pub fn resume_job(&self) -> Result<(), String> {
        self.ctl().resume_job()
    }

    /// Ist der Stopp vor dem Trennen schon bei der Maschine? GRBL und K40 sagen es nicht: dort gilt die ganze Wartezeit
    pub fn stop_arrived(&self) -> bool {
        match self {
            Conn::Marlin(m) => !m.stop_pending(),
            Conn::Ruida(m) => !m.stop_pending(),
            _ => false,
        }
    }

    /// Vor dem Trennen/Beenden: laufenden Job sicher anhalten (stop_for_close in lib.rs). Gibt zurück, wie lange
    /// höchstens gewartet werden muss, bis der Halt angekommen ist (`Link::shut`, eher fertig mit `stop_arrived`).
    pub fn stop_for_close(&self) -> Duration {
        match self {
            // GRBL: Vorschub-Halt, abbremsen lassen, dann Soft-Reset – max. 2,5 s
            Conn::Grbl(m) if m.has_job() => {
                let _ = m.stop_job();
                Duration::from_millis(2700)
            }
            Conn::Marlin(m) if m.has_job() => {
                let _ = m.stop_job();
                STOP_WAIT
            }
            // Ruida/K40 melden keinen Job-Zustand nach außen: Stopp schadet im Leerlauf nicht
            Conn::Ruida(m) => {
                let _ = m.stop_job();
                STOP_WAIT
            }
            Conn::K40(m) => {
                let _ = m.stop_job();
                Duration::from_millis(400)
            }
            _ => Duration::ZERO,
        }
    }
}

/// So lange wartet das Trennen höchstens, bis Marlin oder Ruida den Stopp bestätigt haben
pub const STOP_WAIT: Duration = Duration::from_secs(5);

/// Werte für die Ruida-/K40-Umrechnung (ruidaOptions der App, Anbieter in src/ui/machineWizard.ts):
/// Bett aus den Feldern (sonst der gemerkten Maschine, sonst 600 × 400), Nullpunkt der gemerkten Maschine
/// (sonst "top-right"), S-Max aus den Laser-Einstellungen (sonst 1000), Schlüssel 0x88, Mindestleistung 0, Board "M2"
#[derive(Clone, Debug, PartialEq)]
pub struct ConnOpts {
    pub bed_w: f64,
    pub bed_h: f64,
    pub origin: String,
    pub s_max: f64,
    pub magic: u8,
    pub min_power: f64,
    pub board: String,
}

/// `parseFloat(field) || saved.w || 600` – eine 0 oder NaN zählt wie in JavaScript als „nichts“
fn or_js(v: f64, saved: Option<f64>, d: f64) -> f64 {
    let ok = |x: f64| x.is_finite() && x != 0.0;
    if ok(v) {
        v
    } else {
        saved.filter(|x| ok(*x)).unwrap_or(d)
    }
}

pub fn conn_opts(bed: [f64; 2], saved: Option<&Value>, s_max: f64) -> ConnOpts {
    let num = |k: &str| saved.and_then(|s| s.get(k)).and_then(Value::as_f64);
    let text = |k: &str| saved.and_then(|s| s.get(k)).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    ConnOpts {
        bed_w: or_js(bed[0], num("w"), 600.0),
        bed_h: or_js(bed[1], num("h"), 400.0),
        origin: text("origin").unwrap_or_else(|| "top-right".into()),
        s_max: if s_max.is_finite() && s_max != 0.0 { s_max } else { 1000.0 },
        magic: 0x88,
        min_power: 0.0,
        board: text("board").unwrap_or_else(|| "M2".into()),
    }
}

/// rd_options in lib.rs
pub fn rd_options(o: &ConnOpts) -> RdOptions {
    RdOptions {
        bed_w: if o.bed_w > 0.0 { o.bed_w } else { 600.0 },
        bed_h: if o.bed_h > 0.0 { o.bed_h } else { 400.0 },
        origin: Origin::parse(&o.origin),
        s_max: if o.s_max > 0.0 { o.s_max } else { 1000.0 },
        magic: if o.magic == 0 { 0x88 } else { o.magic },
        min_power: o.min_power.clamp(0.0, 100.0),
    }
}

/// k40_options in lib.rs
pub fn k40_options(o: &ConnOpts) -> K40Options {
    let board = match o.board.as_str() {
        "M2" | "M3" | "M1" | "M" | "B2" | "B1" | "B" | "A" => o.board.as_str(),
        _ => "M2",
    };
    K40Options {
        bed_w: if o.bed_w > 0.0 { o.bed_w } else { 300.0 },
        bed_h: if o.bed_h > 0.0 { o.bed_h } else { 200.0 },
        board: board.to_string(),
        s_max: if o.s_max > 0.0 { o.s_max } else { 1000.0 },
    }
}

/// Protokoll der gewählten Maschine (isRuidaMachine/isMarlinMachine/isK40Machine): "grbl" ohne gemerkte Maschine
pub fn saved_protocol(saved: Option<&Value>) -> &'static str {
    match saved.and_then(|s| s.get("protocol")).and_then(Value::as_str) {
        Some("ruida") => "ruida",
        Some("marlin") => "marlin",
        Some("k40") => "k40",
        _ => "grbl",
    }
}

/// Ruida über USB? (lib.rs: "/dev/…" oder "COM…" ist ein Port, sonst eine IP-Adresse)
pub fn ruida_is_port(target: &str) -> bool {
    let t = target.trim();
    t.starts_with("/dev/") || t.to_ascii_uppercase().starts_with("COM")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn options_like_the_app() {
        // Felder vor der gemerkten Maschine, 0 zählt nicht
        let sv = json!({ "w": 900, "h": 600, "origin": "bottom-left", "protocol": "ruida", "board": "B2" });
        let o = conn_opts([0.0, 500.0], Some(&sv), 255.0);
        assert_eq!((o.bed_w, o.bed_h, o.origin.as_str(), o.s_max, o.magic, o.board.as_str()), (900.0, 500.0, "bottom-left", 255.0, 0x88, "B2"));
        let d = conn_opts([f64::NAN, 0.0], None, 0.0);
        assert_eq!((d.bed_w, d.bed_h, d.origin.as_str(), d.s_max, d.board.as_str()), (600.0, 400.0, "top-right", 1000.0, "M2"));
        // lib.rs: unbekanntes K40-Board → M2, Mindestleistung 0…100
        let k = k40_options(&ConnOpts { board: "X9".into(), ..d.clone() });
        assert_eq!((k.board.as_str(), k.bed_w, k.s_max), ("M2", 600.0, 1000.0));
        let r = rd_options(&ConnOpts { min_power: 140.0, magic: 0, ..d });
        assert_eq!((r.magic, r.min_power), (0x88, 100.0));
        assert_eq!(saved_protocol(Some(&sv)), "ruida");
        assert_eq!(saved_protocol(Some(&json!({ "protocol": "x" }))), "grbl");
        assert_eq!(saved_protocol(None), "grbl");
        assert!(ruida_is_port("/dev/ttyUSB0") && ruida_is_port("com3") && !ruida_is_port("192.168.1.100"));
    }
}
