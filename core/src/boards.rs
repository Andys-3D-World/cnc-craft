//! ANSCHLUSSPLÄNE – Daten der Boards und was wohin kommt
//!
//! Quellen:
//!   - Arduino UNO + CNC Shield V3 mit GRBL 1.1h: Pin-Belegung aus GRBL cpu_map (ATmega328p,
//!     VARIABLE_SPINDLE an): Endschalter X=D9, Y=D10, Z=D12 (!), Spindel-PWM=D11, Richtung=D13,
//!     Abort=A0, Hold=A1, Resume=A2, Kühlung=A3, Nebel=A4, Taster=A5.
//!     Auf dem Shield heißt D12 noch „SpnEn“ und D11 „Z+/Z−“ (Beschriftung aus GRBL 0.9).
//!   - MKS DLC32 V2.1: Makerbase-Pinplan „MKS DLC32 V2.1_003 PIN“ + MKS-Firmware
//!     (i2s_out_xyz_mks_dlc32.h): Endschalter X=IO36, Y=IO35, Z=IO34, Taster=IO22,
//!     Laser/Spindel=IO32, Kühlung=IO4 (I2C-SCL).
//!   - MKS DLC32 MAX V1.0: Makerbase-Pinplan „MKS DLC32 MAX V1.0_002 PIN“ + „MKS DLC32 MAX Manual“ (Bildschirm RJ11 mit $47,
//!     Sonderfunktionen $41 Summer, $42 Neigung an „Probe“, $43 Flamme, $44 Luft, $45 Rollen-Modus an Z, $48 Tür; Laser über 20 W an
//!     „Laser 2“ MR30, über 50 W eigenes Netzteil).
//!   - MKS DLC32 V2.x: „MKS DLC32 V2 Wiring Manual“ (Endschalter/Probe mit 5-V-Signal, Bildschirm TS24/TS35 an EXP1/EXP2,
//!     Probe mit Laser-Firmware = Flammensensor).
//!   - PiBot FluidNC V4.96 Pro: PiBot-Wiki „Pin Definition Overview“ (wiki.pibot.com) + Test-YAML des Herstellers.
//!   - PiBot Controller V5.88 Ultra: PiBot-Wiki „Pinout Reference“ (Bild „V588 diagram V1“) + Test-YAML des Herstellers.
//!   - 6 Pack CNC Controller: 6-Pack-Wiki (github.com/bdring/6-Pack_CNC_Controller/wiki) – „Socket Pin Number Mapping“,
//!     „4x Switch Input module“, „Relay Module“, „4x 5V Buffered Output Module“, „RS485 Modbus Module“, „Setup“.
//!   - Jackpot CNC Controller (V1 Engineering): FluidNC-Wiki „Jackpot CNC Controller“ (Pinbild, Beispiel-config.yaml,
//!     Eingänge links→rechts gpio.25/33/32/35/34/39/36, 5V-Ausgänge gpio.26/27, MOSFET gpio.2/16) + Foto der Platine.
//!   - Arduino Mega 2560 + RAMPS 1.4 mit grbl-Mega-5X (github.com/fra589/grbl-Mega-5X, cpu_map.h „CPU_MAP_2560_RAMPS_BOARD“,
//!     config.h): Endschalter X D3/D2, Y D14/D15, Z D18/D19; Spindel-PWM D8 (Standard) oder D6 (Servo 2, 0–5 V);
//!     Spindel ein D4, Richtung D5 (Servo-Leiste); Kühlung D10, Nebel D9; Reset/Hold/Start/Tür A9–A12 (AUX-2); Taster A15.
//!     Lage der Stecker nach dem üblichen RAMPS-1.4-Aufbau (vereinfacht).
//!   - BTT SKR Pro V1.2 mit grblHAL: grblHAL STM32F4xx „boards/btt_skr_pro_v1_1_map.h“ (Endschalter X− PB10, Y− PE12,
//!     Z− PG8; Spindel-PWM PA8 EXP1, ein PE5 FAN1, Richtung PE6 FAN2; Kühlung PB1 HEAT0, Nebel PD14 HEAT1; Taster PA1
//!     BLTouch; Tür PG4, Pause PD11, Start PG2, Reset PG6 an EXP1) + BTT „SKR-PRO-V1.2PIN“, Handbuch und Anschlussbild.
//!   - Ruida RDC6445G/S: Ruida „RDC6445G Control System manual V1.2“, Bild der Hauptplatine (3.1) und
//!     Kapitel 4 (CN0 Strom, CN1 Ausgänge, CN2 Eingänge, CN3/CN4 Endschalter, AXIS_X…U, CN5/CN6 Laser).
//!   - BIGTREETECH Rodent V1.0 / V1.1 (FluidNC): github.com/bigtreetech/Rodent – "BIGTREETECH Rodent V1.x User Manual"
//!     (rev. 1.03, pin pictures for V1.0 and V1.1, chapter 3), schematic "BIGTREETECH Rodent V1.0.2-SCH" and rodent.yaml.
//!     Limits X/Y/Z/E0 = gpio.35/34/33/32, E1 = gpio.37 (V1.0) / gpio.39 (V1.1), probe gpio.36, V-MOS gpio.12/2/4,
//!     Sp-Direction gpio.15, Sp-Enable gpio.25, Sp-Feedback gpio.14, RS485 tx/rx/rts gpio.15/16/14, OLED SDA/SCL gpio.27/26.
//!     SP-PWM (0–10 V) = gpio.13 only from the V1.0.2 schematic – V1.1 not confirmed. Not tested on a real board.
//!   - Arduino Nano + CNC Shield V4: Keyestudio KS0152 documentation (pinout picture) + GRBL 1.1h cpu_map.h (Z limit D12, PWM D11).
//!   - OpenBuilds BlackBox X32 (grblHAL): OpenBuilds BlackBox X32 docs + grblHAL ESP32 "boards/BlackBoxX32_map.h".
//!   - OpenBuilds BlackBox 4X (GRBL 1.1, ATmega328P): OpenBuilds BlackBox 4X docs (same case as the X32) + GRBL 1.1 pins.
//!   - Sienci SuperLongBoard (grblHAL): Sienci "SLB Technical Manual", SLB-EXT pinout picture, grblHAL longboard32_map.h.
//!   - Ruida RDC6442G/S: Ruida "RDV6442G Control System manual V1.3" – same RDC644XG-A board and pins as the RDC6445G.
//!   - 6 Pack Integrated ESP32: FluidNC wiki page – same socket/driver pins as the original 6-Pack.
//!   - Jackpot3 (V1 Engineering, FluidNC): docs.v1e.com/electronics/jackpot3 (labelled photo) + V1E's JP3 config.yaml files.
//!   - YY-600D-V1.2.8 (brushless lathe motor drive): seller's connection picture (labels AC IN, U V W, +5V 0V, NC F R COM,
//!     +5V a b c 0V, +5V SV 0V). Other versions (e.g. V1.12) were not seen. No transformer or optocoupler is visible in the
//!     picture, so every terminal is treated as mains potential. Not tested on a real board.
//!   - Tool changer (atc, atcDiy), free outputs for M64/M65: FluidNC "user_outputs" (source Machine/UserOutputs.cpp: 8 digital
//!     outputs, switched off at start and by all_off) and grblHAL board maps "mks_dlc32_max_1_0_map.h" (AUXOUTPUT2 = IO1 air
//!     pump, free when flood coolant is not built in), "btt_skr_pro_v1_1_map.h" (AUXOUTPUT4 = PD14 HEAT1, free without mist).
//!     Checked and left out: BlackBoxX32_map.h (all outputs used), longboard32_map.h (outputs exist, connectors not drawn
//!     here), mks_dlc32_2_0_map.h (only on the display connector). Drawbar: Tormach "Power Drawbar" (springs clamp, air only
//!     releases, back to clamped without air or power, do not press before the spindle has stopped), DWC 4848 ATC reference
//!     (24 V, tool clamp and tool present sensors). Valve type and pressure are the maker's. Not tested on a real machine.
//!
//! Koordinaten: Board-Fläche w × h je Board (Zeichnung in ui/wiringPage.ts).
//!
//! NEUES BOARD HINZUFÜGEN
//!   1. Ein Objekt `const meinBoard: Board = { … }` anlegen (Vorlage: dlcMax unten):
//!        id, name, maker (Hersteller = Gruppe in der Auswahlliste), mcu, volt, w/h,
//!        conns  = Stecker mit Pins (Beschriftung wie auf der Platine, mcu = Controller-Pin, fn = Funktion),
//!        deco   = Treiber-Steckplätze, Chip, USB … (nur Optik)
//!        Damit es wie das echte Board aussieht: pcb (Platinenfarbe), holes (Befestigungslöcher),
//!        je Stecker body (Gehäusefarbe) / style (Schraubklemme, Hohlstecker …). Lage aus dem Pinplan
//!        des Herstellers abmessen (Board 640 Einheiten breit, Höhe im gleichen Verhältnis)
//!        fw / source = i18n-Schlüssel für Firmware und Herkunft der Zeichnung
//!   2. In hookups_for() steht, welches Bauteil an welchen Stecker kommt. Neue Boards brauchen dort
//!      einen eigenen Zweig (wie is_shield / is_max) – Stecker-IDs wie "lx", "probe", "ttl", "spin", "pwr"
//!      wiederzuverwenden spart Arbeit.
//!   3. Unten in BOARDS eintragen. Die Auswahlliste sortiert sich selbst.
//! Stecker: x/y = erster Pin, dir = Reihe (h) oder Spalte (v), Pins im Abstand von 13.
//!
use serde_json::{json, Value};
use std::sync::OnceLock;

/// Alle Bauteile (Reihenfolge der Knöpfe)
pub const COMPS: [&str; 23] = ["psu", "motors", "extdrv", "limits", "dualY", "probe", "laser", "rotary", "spindle", "vevorSp", "vevorTwo", "modbus", "plasma", "air", "estop", "door", "display", "io", "latheAxes", "lathe", "latheHand", "atc", "atcDiy"];
/// "modbus" (Umrichter über RS485), "display" (Bildschirm), "io" (weitere Ein-/Ausgänge) … gibt es nur bei Boards, die es eintragen – sonst erscheint der Knopf nicht
pub const OPTIONAL_COMPS: [&str; 11] = ["dualY", "vevorSp", "vevorTwo", "modbus", "display", "io", "latheAxes", "lathe", "latheHand", "atc", "atcDiy"];

// ---------------------------------------------------------------------------------------------------------------------
// Helfer für die Tabellen
// ---------------------------------------------------------------------------------------------------------------------

/// Objekt mit anderen Werten darüber (wie {...a, ...b})
fn with(mut a: Value, b: Value) -> Value {
    if let (Some(m), Value::Object(n)) = (a.as_object_mut(), b) {
        for (k, v) in n {
            m.insert(k, v);
        }
    }
    a
}
/// Listen hintereinander
fn cat(v: Vec<Value>) -> Value {
    list(v.into_iter().flat_map(|x| if let Value::Array(a) = x { a } else { Vec::new() }))
}
fn list(it: impl Iterator<Item = Value>) -> Value {
    Value::Array(it.collect())
}
fn push(a: &mut Value, x: Value) {
    if let Some(v) = a.as_array_mut() {
        v.push(x);
    }
}
fn items(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn txt<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn or_list(v: &Value) -> Value {
    if v.is_array() { v.clone() } else { json!([]) }
}
/// ["a", "b"] → [{k: "a"}, {k: "b"}]
fn keys(v: &Value) -> Value {
    list(items(v).iter().map(|k| json!({ "k": k })))
}

// ---------------------------------------------------------------------------------------------------------------------

// ---------------------------------------------------------------------------------------------------------------------
// Aufbau der Daten (gelesen in wiringpw.rs)
// ---------------------------------------------------------------------------------------------------------------------
// export interface BPin { k: string; label: string; mcu?: string; fn?: string }
// /**
//  * body  = Farbe des Steckergehäuses wie auf dem echten Board (z. B. farbige XH-Stecker beim MKS MAX)
//  * style = Bauform: Schraubklemme, Hohlstecker-Buchse, XT30, Lötaugen (Schalter), Stiftleiste
//  * pinLbl = false: keine Pin-Beschriftung (steht dann z. B. als Aufdruck daneben), Pins im Tooltip
//  * rot = Stecker-Name senkrecht am Platinenrand (wie der Aufdruck „-VIN+“ auf dem Board)
//  */
// export interface BConn {
//   id: string; label: string; x: number; y: number; dir: "h" | "v"; pins: BPin[]; labelPos?: "above" | "below" | "left" | "right";
//   body?: string; style?: "screw" | "barrel" | "xt" | "pads" | "header"; pinLbl?: boolean; rot?: boolean;
//   pitch?: number;              // Pin-Abstand (Standard 13); echte 2,54-mm-Leisten auf dem Shield sind breiter
//   pinSide?: "left" | "right";  // senkrechte Stecker: Seite der Pin-Beschriftung (sonst nach labelPos)
//   pinRot?: boolean;            // waagerechte Stecker: Pin-Namen senkrecht (lange Namen, wie auf Ruida-Platinen)
// }
//
// /** Bauteil, das gezeichnet und verdrahtet wird */
// export type PartKind = "psu" | "motor" | "switch" | "probe" | "wls" | "laser" | "relay" | "vfd" | "plasma" | "thc" | "pump" | "estop" | "door" | "extdrv" | "lpsu" | "flow" | "foot" | "button" | "lamp" | "inv" | "prox" | "opto" | "flame" | "buzzer" | "pbtn" | "rotary" | "lcd" | "router" | "srel" | "iso" | "yy" | "bldc" | "pot" | "rsw" | "tacho" | "nvr" | "selsw" | "valve" | "psw" | "vfr" | "clamp" | "runc" | "at1" | "spm";
// export interface Wire { from: string; to: string; color: string }   // to = "conn.pin" oder "@teil.pin"
// /** outer: Pins auf der vom Board abgewandten Seite (für Verbindungen zu anderen Bauteilen, z. B. Relais-Kontakt) */
// export interface Part {
//   id: string; kind: PartKind; name: string; side: "left" | "right" | "top" | "bottom"; pins: string[]; wires: Wire[]; outer?: boolean;
//   outerPins?: string[];   // eigene Außenklemmen (z. B. Eingänge des Optokoppler-Moduls)
// }
//
// export interface Step { k: string; p?: Record<string, string> }
// export interface Hookup {
//   comp: CompId;
//   parts: Part[];
//   steps: Step[];        // Einsteiger: Schritt für Schritt
//   notes: Step[];        // Board-eigene Hinweise (Warnung)
//   pro: Step[];          // Profi-Hinweise
//   settings: string[];   // $-Einstellungen
//   unavailable?: string; // Schlüssel: gibt es auf diesem Board nicht
// }
//
// /**
//  * Optik auf der Platine (ohne Funktion):
//  *   driver = einfacher Treiber-Steckplatz, socket = MKS-Treibersockel (grüne Leiste, rote DIP-Schalter),
//  *   chip, esp = Funkmodul (silbern), usb, sd, barrel = Hohlstecker-Buchse, fuse = Sicherung,
//  *   exp = Wannenstecker (Display), rj = Display-Buchse, text = Aufdruck (label, size = Schriftgröße)
//  */
// export interface Deco {
//   x: number; y: number; w: number; h: number; label: string;
//   kind: "driver" | "socket" | "shsock" | "chip" | "esp" | "usb" | "sd" | "barrel" | "fuse" | "exp" | "rj" | "hole" | "text" | "pins" | "button";
//   size?: number;
//   /** pins: Raster ab (x, y) = erster Pin, cols × rows im Abstand gap; oval = Lötaugen der Arduino-Leisten */
//   cols?: number; rows?: number; gap?: number; oval?: boolean;
//   /** text: Ausrichtung (Standard Mitte) und senkrecht */
//   align?: "start" | "end"; rot?: boolean;
// }
//
// export interface Board {
//   id: string;
//   name: string;
//   maker: string;       // Hersteller – Gruppe in der Auswahlliste
//   mcu: string;
//   fw: string;          // i18n-Schlüssel
//   source: string;      // i18n-Schlüssel (Herkunft der Zeichnung)
//   volt: string;
//   w: number; h: number;  // Größe der Board-Fläche in der Zeichnung
//   conns: BConn[];
//   deco: Deco[];
//   /** Aussehen wie das echte Board: Platinenfarbe, Befestigungslöcher */
//   pcb?: { fill: string; edge: string; light?: boolean };   // light: helles Gehäuse → dunkle Schrift
//   outline?: [number, number][];   // Umriss der Platine (sonst Rechteck), z. B. Arduino-Form
//   holes?: { x: number; y: number; r: number }[];
//   /**
//    * Art der Eingänge (Endschalter/Taster) – für induktive Sensoren:
//    *   avr5  = direkt am ATmega (5 V, kein Optokoppler)      esp33 = MKS (ESP32, laut Makerbase 5-V-Signal, kein Optokoppler)
//    *   pb496 / pb588 = PiBot mit SW-VCC-Brücke (5 V oder Vmot, nur NPN)   ruida = Ruida (5/12/24 V, NPN laut Handbuch)
//    *   stm33 = STM32 direkt (3,3 V, 3,3 V am Stecker, kein Optokoppler) – BTT SKR Pro
//    *   jack  = Jackpot (ESP32 direkt, 10 kΩ Pull-up auf dem Board, 5-V-Schiene für Schalter, kein Optokoppler)
//    *   opto5 = 6-Pack-Eingangsmodul (Optokoppler, liefert 5 V; höhere Spannung mit eigenem Netzteil, Minus an ⏚)
//    *   btt   = BTT Rodent: every input has an optocoupler; sensor supply V-Lim / V-Probe set by jumper (+5V, +12V, VCC),
//    *           endstops need the signal pulled to GND (NPN or switch), probe has an extra NPN jumper (pull-up)
//    *   bbx   = OpenBuilds BlackBox X32: optocoupler inputs GND / V+ / SIG, jumper "Limit V+" 5 V or 24 V, NPN only
//    *   bb4x  = OpenBuilds BlackBox 4X: same connectors and jumper, inputs protected for 24 V sensors, NPN only
//    *   slb   = Sienci SuperLongBoard: VCC on the limit terminal is 5 V (24 V only after a solder change), NO/NC switches, NPN
//    */
//   inputs: InputKind;
//   /** kein CNC-Board (z. B. Motorregler): nur die Ansichten zeigen, die es wirklich gibt */
//   only?: boolean;
//   hookups: Partial<Record<CompId, Hookup>>;
// }
// export type InputKind = "avr5" | "esp33" | "pb496" | "pb588" | "ruida" | "opto5" | "jack" | "stm33" | "btt" | "bbx" | "bb4x" | "slb";

// Kabelfarben
const RED: &str = "#e5484d";
const BLACK: &str = "#2b2b2b";
const YEL: &str = "#f5c518";
const GRN: &str = "#30a46c";
const BLU: &str = "#3e7bfa";
const WHT: &str = "#d9d9d9";
const ORG: &str = "#f08c00";
const VIO: &str = "#9b5de5";


/* 3-polig 5V / GND / S (MKS) */
fn vgs(id: &str, label: &str, x: f64, y: f64, mcu: &str, func: &str) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": y, "dir": "v", "labelPos": "above",
  "pins": [{ "k": "5V", "label": "5V" }, { "k": "G", "label": "GND" }, { "k": "S", "label": "S", "mcu": mcu, "fn": func }]
})
}

fn motor_part(axis: &str, conn: &str, side: &str) -> Value {
    json!({
  "id": format!("m{}", axis), "kind": "motor", "name": axis, "side": side, "pins": ["1A", "1B", "2A", "2B"],
  "wires": [{ "from": "2B", "to": format!("{}.2B", conn), "color": BLU }, { "from": "2A", "to": format!("{}.2A", conn), "color": RED }, { "from": "1A", "to": format!("{}.1A", conn), "color": BLACK }, { "from": "1B", "to": format!("{}.1B", conn), "color": GRN }]
})
}

/* Drehachse: wie ein Motor (4 Drähte) */
fn rotary_part(conn: &str, side: &str) -> Value {
    with(motor_part("R", conn, side), json!({ "id": "rot", "kind": "rotary", "name": "" }))
}

/* Drehachse an einem eigenen A-Ausgang (FluidNC / grblHAL) – PiBot */
fn rotary_a(fw: &str, settings: Value, conn: &str, label: &str) -> Value {
  return json!({
    "comp": "rotary",
    "parts": [rotary_part(conn, "bottom")],
    "steps": [{ "k": "wr.s.rot.a", "p": { "conn": label, "fw": fw } }, { "k": "wr.s.rot.app.a" }, { "k": "wr.s.rot.test.a" }],
    "notes": [{ "k": "wr.n.rot.hot" }],
    "pro": [{ "k": "wr.p.rot" }],
    "settings": settings
  });
}
fn switch_part(axis: &str, conn: &str, sig: &str, gnd: &str, side: &str) -> Value {
    json!({
  "id": format!("sw{}", axis), "kind": "switch", "name": axis, "side": side, "pins": ["NO", "C"],
  "wires": [{ "from": "NO", "to": format!("{}.{}", conn, sig), "color": YEL }, { "from": "C", "to": format!("{}.{}", conn, gnd), "color": BLACK }]
})
}


// =====================================================================
// Arduino UNO + CNC Shield V3 (GRBL 1.1h)
// Lage wie Protoneer „CNC Shield V3.00“ (die verbreiteten roten Nachbauten, z. B. Osoyoo), echte 2,54-mm-Abstände
// =====================================================================
const SP: f64 = 23.7;
   // 2,54 mm in Zeichnungs-Einheiten (Shield 68,6 mm = 640)
/* Zweier-Stiftleiste Signal + GND waagerecht, Name links wie auf dem Shield */
fn sg_row(id: &str, label: &str, y: f64, mcu: &str, func: &str) -> Value {
    json!({
  "id": id, "label": label, "x": 592, "y": y, "dir": "h", "labelPos": "left", "pitch": SP, "pinLbl": false, "style": "header", "body": "#1b1b1d",
  "pins": [{ "k": "S", "label": "S", "mcu": mcu, "fn": func }, { "k": "G", "label": "GND" }]
})
}

/* STEP/DIR-Paar der linken Leiste (STEP links, DIR rechts) */
fn sd_row(id: &str, axis: &str, y: f64, step: &str, dir: &str) -> Value {
    json!({
  "id": id, "label": format!("{}.STEP/DIR", axis), "x": 105, "y": y, "dir": "h", "labelPos": "left", "pitch": SP, "pinLbl": false, "style": "header", "body": "#1b1b1d",
  "pins": [{ "k": "S", "label": "STEP", "mcu": step, "fn": "Step" }, { "k": "D", "label": "DIR", "mcu": dir, "fn": "Dir" }]
})
}

/* Motorstecker senkrecht rechts neben dem Treiber (B2 B1 A1 A2 wie aufgedruckt) */
fn sh_mot(id: &str, label: &str, x: f64, y: f64) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": y, "dir": "v", "labelPos": "below", "pinSide": "left", "pitch": SP, "style": "header", "body": "#1b1b1d",
  "pins": [{ "k": "2B", "label": "B2" }, { "k": "2A", "label": "B1" }, { "k": "1A", "label": "A1" }, { "k": "1B", "label": "A2" }]
})
}

fn shield() -> Value {
    json!({
  "id": "cnc-shield-v3",
  "inputs": "avr5",
  "maker": "Arduino",
  "name": "Arduino UNO + CNC Shield V3",
  "mcu": "ATmega328P",
  "fw": "wr.fw.shield",
  "source": "wr.src.shield",
  "volt": "12–36 V",
  "w": 640, "h": 497,
  "pcb": { "fill": "#c3161d", "edge": "#7a0b10" },
  "outline": [[0, 0], [607, 0], [617, 10], [617, 138], [640, 161], [640, 455], [617, 478], [617, 497], [0, 497]],
  "holes": [{ "x": 137, "y": 23, "r": 12 }, { "x": 130, "y": 474, "r": 12 }],
  "conns": [
    { "id": "pwr", "label": "12-36V", "x": 30, "y": 373, "dir": "h", "labelPos": "below", "pitch": 48, "style": "screw", "body": "#2f7fd6",
      "pins": [{ "k": "-", "label": "−" }, { "k": "+", "label": "+" }] },
    sh_mot("mx", "X", 308.0, 102.0), sh_mot("my", "Y", 502.0, 102.0), sh_mot("mz", "Z", 308.0, 329.0), sh_mot("ma", "A", 502.0, 329.0),
    // Z+ und Z− sind auf dem Shield beide D11 (GRBL 1.1: Spindel-/Laser-PWM)
    sg_row("lzp", "Z+", 155.0, "D11", "Spindel/Laser PWM (GRBL 1.1)"),
    sg_row("lz", "Z−", 179.0, "D11", "Spindel/Laser PWM (GRBL 1.1)"),
    sg_row("ly", "Y−", 226.0, "D10", "Y-Limit"),
    sg_row("lx", "X−", 274.0, "D9", "X-Limit"),
    sg_row("spe", "SpnEn", 298.0, "D12", "Z-Limit (GRBL 1.1)"),
    sg_row("spd", "SpnDir", 321.0, "D13", "Spindel-Richtung"),
    sg_row("cool", "CoolEn", 344.0, "A3", "Kühlung M8"),
    sg_row("abort", "Abort", 368.0, "A0", "Reset/Abbruch"),
    sg_row("hold", "Hold", 392.0, "A1", "Feed Hold"),
    sg_row("resume", "Resume", 415.0, "A2", "Cycle Start"),
    with(sg_row("estop", "E-STOP", 440.0, "RESET", "Arduino-Reset"), json!({ "pins": [{ "k": "1", "label": "RST", "mcu": "RESET", "fn": "Arduino-Reset" }, { "k": "2", "label": "GND" }] })),
    { "id": "scl", "label": "", "x": 580, "y": 61, "dir": "v", "pinSide": "right", "pitch": SP, "style": "header", "body": "#1b1b1d",
      "pins": [{ "k": "S", "label": "SCL", "mcu": "A5", "fn": "Taster (Probe)" }, { "k": "SDA", "label": "SDA", "mcu": "A4", "fn": "Nebel M7 (Option)" }, { "k": "G", "label": "GND" }, { "k": "RST", "label": "RST", "mcu": "RESET" }] },
    { "id": "v5", "label": "5V/GND", "x": 105, "y": 211, "dir": "h", "labelPos": "left", "pitch": SP, "pinLbl": false, "style": "header", "body": "#1b1b1d",
      "pins": [{ "k": "5V", "label": "5V" }, { "k": "G", "label": "GND" }] },
    // STEP/DIR-Leiste links (für externe Treiber wie TB6600/DM542)
    { "id": "eng", "label": "EN/GND", "x": 105, "y": 93, "dir": "h", "labelPos": "left", "pitch": SP, "pinLbl": false, "style": "header", "body": "#1b1b1d",
      "pins": [{ "k": "E", "label": "EN", "mcu": "D8", "fn": "Enable" }, { "k": "G", "label": "GND" }] },
    sd_row("xsd", "X", 117.0, "D2", "D5"), sd_row("ysd", "Y", 140.0, "D3", "D6"), sd_row("zsd", "Z", 164.0, "D4", "D7"), sd_row("asd", "A", 187.0, "", "")
  ],
  "deco": [
    { "x": 7, "y": 6, "w": 94, "h": 71, "label": "RST", "kind": "button" },
    // Arduino-Leisten (Lötaugen oben und unten)
    { "x": 226, "y": 23, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 8, "rows": 1, "gap": SP, "oval": true },
    { "x": 427, "y": 23, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 8, "rows": 1, "gap": SP, "oval": true },
    { "x": 310, "y": 478, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 6, "rows": 1, "gap": SP, "oval": true },
    { "x": 475, "y": 478, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 6, "rows": 1, "gap": SP, "oval": true },
    // Treiber-Sockel
    { "x": 143, "y": 42, "w": 142, "h": 190, "label": "", "kind": "shsock" }, { "x": 337, "y": 42, "w": 142, "h": 190, "label": "", "kind": "shsock" },
    { "x": 143, "y": 267, "w": 142, "h": 190, "label": "", "kind": "shsock" }, { "x": 337, "y": 267, "w": 142, "h": 190, "label": "", "kind": "shsock" },
    // Brücken für die A-Achse (klont X, Y oder Z – oder D12/D13)
    { "x": 37, "y": 238, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 4, "rows": 4, "gap": SP },
    { "x": 4, "y": 232, "w": 20, "h": 12, "label": "X", "kind": "text", "size": 10 }, { "x": 4, "y": 256, "w": 20, "h": 12, "label": "Y", "kind": "text", "size": 10 },
    { "x": 4, "y": 279, "w": 20, "h": 12, "label": "Z", "kind": "text", "size": 10 }, { "x": 4, "y": 303, "w": 20, "h": 12, "label": "D12", "kind": "text", "size": 8 },
    { "x": 118, "y": 303, "w": 24, "h": 12, "label": "D13", "kind": "text", "size": 8 },
    { "x": 8, "y": 323, "w": 40, "h": 12, "label": "A.STP", "kind": "text", "size": 9 }, { "x": 98, "y": 323, "w": 40, "h": 12, "label": "A.DIR", "kind": "text", "size": 9 },
    { "x": 170, "y": 238, "w": 134, "h": 23, "label": "FUSE", "kind": "chip" },
    { "x": 333, "y": 242, "w": 167, "h": 14, "label": "VER 3.00", "kind": "text", "size": 10 },
    // UART/I2C-Leiste oben rechts (linke Reihe), Endschalter-Plus-Reihen, Beschriftung
    { "x": 556, "y": 61, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 1, "rows": 4, "gap": SP },
    { "x": 500, "y": 55, "w": 46, "h": 12, "label": "RX", "kind": "text", "size": 9, "align": "end" },
    { "x": 500, "y": 78, "w": 46, "h": 12, "label": "TX", "kind": "text", "size": 9, "align": "end" },
    { "x": 500, "y": 101, "w": 46, "h": 12, "label": "5V", "kind": "text", "size": 9, "align": "end" },
    { "x": 500, "y": 125, "w": 46, "h": 12, "label": "3V3", "kind": "text", "size": 9, "align": "end" },
    { "x": 592, "y": 203, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 2, "rows": 1, "gap": SP },
    { "x": 592, "y": 250, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 2, "rows": 1, "gap": SP },
    { "x": 550, "y": 197, "w": 30, "h": 12, "label": "Y+", "kind": "text", "size": 10, "align": "end" },
    { "x": 550, "y": 244, "w": 30, "h": 12, "label": "X+", "kind": "text", "size": 10, "align": "end" },
    { "x": 548, "y": 160, "w": 0, "h": 100, "label": "END STOPS", "kind": "text", "size": 9, "rot": true },
    { "x": 580, "y": 140, "w": 24, "h": 10, "label": "S", "kind": "text", "size": 8 }, { "x": 604, "y": 140, "w": 24, "h": 10, "label": "GND", "kind": "text", "size": 7 },
    { "x": 140, "y": 470, "w": 180, "h": 18, "label": "CNC SHIELD", "kind": "text", "size": 15 }
  ],
  "hookups": {}
})
}

// =====================================================================
// MKS-Boards: Lage und Farben wie auf dem echten Board
// (Makerbase-Pinpläne „… PIN.pdf“ und Fotos aus den Handbüchern; Board 640 Einheiten breit)
// =====================================================================
fn mks_pcb() -> Value {
    json!({ "fill": "#141619", "edge": "#2d3137" })
}
const XH_BLACK: &str = "#202226";

/* XH-Motorstecker (4-polig), Beschriftung wie auf dem Board darüber */
fn xh_mot(id: &str, label: &str, x: f64, y: f64, body: &str, mcu: &str) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": y, "dir": "h", "labelPos": "above", "body": body,
  "pins": [{ "k": "2B", "label": "2B", "fn": mcu }, { "k": "2A", "label": "2A", "fn": mcu }, { "k": "1A", "label": "1A", "fn": mcu }, { "k": "1B", "label": "1B", "fn": mcu }]
})
}

/* 3-polig 5V / GND / S (MKS-Endschalter, Taster …) */
fn xh3(id: &str, label: &str, x: f64, y: f64, mcu: &str, func: &str, body: &str, label_pos: &str) -> Value {
    with(vgs(id, label, x, y, mcu, func), json!({ "body": body, "labelPos": label_pos }))
}

/* Treiber-Anschluss E S D G unter dem Sockel (nur Optik + Tooltip) */
fn esd_row(axis: &str, x: f64, y: f64, mcu: &str) -> Value {
    with(esd(axis, x, mcu), json!({ "y": y, "label": "E S D G", "pinLbl": false, "style": "header", "body": XH_BLACK }))
}

fn esd(axis: &str, x: f64, mcu: &str) -> Value {
    json!({
  "id": format!("esd_{}", axis.to_lowercase()), "label": format!("{}: E S D G", axis), "x": x, "y": 186, "dir": "h", "labelPos": "below",
  "pins": [{ "k": "E", "label": "E", "mcu": mcu, "fn": "Enable" }, { "k": "S", "label": "S", "fn": "Step" }, { "k": "D", "label": "D", "fn": "Dir" }, { "k": "G", "label": "G" }]
})
}


// ---------------------------------------------------------------------
// MKS DLC32 V2.1 (ESP32, MKS-Firmware / Grbl_ESP32) – schwarze Platine, schwarze Stecker
// ---------------------------------------------------------------------
fn dlc21() -> Value {
    json!({
  "id": "mks-dlc32-v21",
  "inputs": "esp33",
  "maker": "Makerbase (MKS)",
  "name": "MKS DLC32 V2.1",
  "mcu": "ESP32",
  "fw": "wr.fw.dlc32",
  "source": "wr.src.dlc21",
  "volt": "12–24 V",
  "w": 640, "h": 497,
  "pcb": mks_pcb(),
  "holes": [{ "x": 28, "y": 26, "r": 22 }, { "x": 612, "y": 26, "r": 22 }, { "x": 28, "y": 469, "r": 22 }, { "x": 612, "y": 469, "r": 22 }],
  "conns": [
    xh_mot("mx", "X-Motor", 83.0, 30.0, XH_BLACK, ""), xh_mot("my1", "Y1-Motor", 180.0, 30.0, XH_BLACK, ""),
    xh_mot("my2", "Y2-Motor", 277.0, 30.0, XH_BLACK, ""), xh_mot("mz", "Z-Motor", 374.0, 30.0, XH_BLACK, ""),
    { "id": "out", "label": "+12/24V−", "x": 466, "y": 30, "dir": "h", "labelPos": "above", "body": XH_BLACK, "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−" }] },
    { "id": "ttl", "label": "S-TTL-V", "x": 529, "y": 30, "dir": "h", "labelPos": "above", "body": XH_BLACK, "pins": [{ "k": "S", "label": "S", "mcu": "IO32", "fn": "Laser PWM" }, { "k": "G", "label": "G" }, { "k": "V", "label": "V", "fn": "12/24V" }] },
    { "id": "i2c", "label": "I2C", "x": 437, "y": 68, "dir": "v", "labelPos": "below", "style": "header", "body": XH_BLACK, "pins": [{ "k": "3V3", "label": "3V3" }, { "k": "G", "label": "GND" }, { "k": "SDA", "label": "SDA", "mcu": "IO0" }, { "k": "SCL", "label": "SCL", "mcu": "IO4", "fn": "Kühlung M8" }] },
    xh3("probe", "Probe", 478.0, 79.0, "IO22", "Taster", XH_BLACK, "below"),
    xh3("lz", "Z", 524.0, 79.0, "IO34", "Z-Limit", XH_BLACK, "below"),
    xh3("ly", "Y", 569.0, 79.0, "IO35", "Y-Limit", XH_BLACK, "below"),
    xh3("lx", "X", 615.0, 79.0, "IO36", "X-Limit", XH_BLACK, "below"),
    { "id": "vout", "label": "-12/24V+", "x": 33, "y": 120, "dir": "v", "labelPos": "right", "rot": true, "body": XH_BLACK, "pins": [{ "k": "-", "label": "−", "fn": "GND" }, { "k": "+", "label": "+", "fn": "12/24V" }] },
    { "id": "beep", "label": "-BEEPER+", "x": 33, "y": 178, "dir": "v", "labelPos": "right", "rot": true, "body": XH_BLACK, "pins": [{ "k": "-", "label": "−", "fn": "S" }, { "k": "+", "label": "+", "fn": "12/24V" }] },
    { "id": "spin", "label": "-SPINDLE+", "x": 40, "y": 250, "dir": "v", "labelPos": "right", "rot": true, "style": "screw", "pins": [{ "k": "-", "label": "−", "mcu": "IO32", "fn": "Spindel (MOSFET)" }, { "k": "+", "label": "+", "fn": "12/24V" }] },
    { "id": "sw", "label": "SWITCH", "x": 35, "y": 401, "dir": "v", "labelPos": "right", "rot": true, "style": "pads", "pins": [{ "k": "1", "label": "1" }, { "k": "2", "label": "2" }] },
    { "id": "pwr", "label": "POWER 12-24V", "x": 138, "y": 466, "dir": "h", "labelPos": "above", "style": "barrel", "pinLbl": false, "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−" }] },
    { "id": "rst", "label": "RESET", "x": 536, "y": 468, "dir": "h", "labelPos": "above", "body": XH_BLACK, "pins": [{ "k": "G", "label": "G" }, { "k": "S", "label": "S", "mcu": "EN", "fn": "Reset" }] },
    esd_row("X", 95.0, 217.0, ""), esd_row("Y", 209.0, 217.0, ""), esd_row("Z", 324.0, 217.0, ""),
    // Bildschirm-Stecker (Wannenstecker, Optik in deco) – nur ein Anschlusspunkt je Stecker für die Zeichnung
    { "id": "exp1", "label": "", "x": 565, "y": 338, "dir": "h", "style": "pads", "pinLbl": false, "pins": [{ "k": "E", "label": "EXP1", "fn": "TS24/TS35" }] },
    { "id": "exp2", "label": "", "x": 565, "y": 405, "dir": "h", "style": "pads", "pinLbl": false, "pins": [{ "k": "E", "label": "EXP2", "fn": "TS24/TS35" }] }
  ],
  "deco": [
    { "x": 63, "y": 61, "w": 97, "h": 143, "label": "X", "kind": "socket" }, { "x": 177, "y": 61, "w": 97, "h": 143, "label": "Y", "kind": "socket" },
    { "x": 292, "y": 61, "w": 97, "h": 143, "label": "Z", "kind": "socket" },
    { "x": 498, "y": 156, "w": 135, "h": 135, "label": "ESP32", "kind": "esp" },
    { "x": 495, "y": 307, "w": 141, "h": 63, "label": "EXP1", "kind": "exp" }, { "x": 495, "y": 374, "w": 141, "h": 63, "label": "EXP2", "kind": "exp" },
    { "x": 360, "y": 290, "w": 130, "h": 22, "label": "Makerbase", "kind": "text", "size": 17 },
    { "x": 360, "y": 312, "w": 130, "h": 18, "label": "MKS DLC32 V2.1", "kind": "text", "size": 11 },
    { "x": 68, "y": 392, "w": 30, "h": 98, "label": "", "kind": "fuse" },
    { "x": 212, "y": 400, "w": 86, "h": 97, "label": "USB", "kind": "usb" }, { "x": 387, "y": 404, "w": 106, "h": 93, "label": "TF", "kind": "sd" }
  ],
  "hookups": {}
})
}

// ---------------------------------------------------------------------
// MKS DLC32 MAX V1.0 (ESP32-S3) – schwarze Platine, farbige Stecker
// ---------------------------------------------------------------------
const C_RED: &str = "#d9452f";
const C_BLUE: &str = "#2f6fd1";
const C_GREEN: &str = "#2f9e57";
const C_PURPLE: &str = "#94307f";
const C_WHITE: &str = "#e6e6e3";
const C_YEL: &str = "#e8be2a";

fn dlc_max() -> Value {
    json!({
  "id": "mks-dlc32-max",
  "inputs": "esp33",
  "maker": "Makerbase (MKS)",
  "name": "MKS DLC32 MAX V1.0",
  "mcu": "ESP32-S3",
  "fw": "wr.fw.dlcmax",
  "source": "wr.src.dlcmax",
  "volt": "12–24 V",
  "w": 640, "h": 450,
  "pcb": mks_pcb(),
  "holes": [{ "x": 24, "y": 25, "r": 20 }, { "x": 614, "y": 25, "r": 20 }, { "x": 24, "y": 424, "r": 20 }, { "x": 614, "y": 424, "r": 20 }],
  "conns": [
    xh_mot("mx", "X-Motor", 73.0, 28.0, C_RED, "STEP IO16 · DIR IO15"), xh_mot("my1", "Y1-Motor", 156.0, 28.0, C_BLUE, "STEP IO7 · DIR IO6"),
    xh_mot("my2", "Y2-Motor", 239.0, 28.0, C_BLUE, "STEP IO7 · DIR IO6"), xh_mot("mz", "Z-Motor", 322.0, 28.0, C_GREEN, "STEP IO5 · DIR IO4"),
    xh_mot("ma", "A-Motor", 405.0, 28.0, C_PURPLE, "STEP IO20 · DIR IO19"),
    { "id": "air", "label": "+AIR−", "x": 485, "y": 28, "dir": "h", "labelPos": "above", "body": XH_BLACK, "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−", "mcu": "IO1", "fn": "Air (MOSFET)" }] },
    { "id": "beep", "label": "+BEEPER−", "x": 559, "y": 28, "dir": "h", "labelPos": "above", "body": XH_BLACK, "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−", "mcu": "IO42" }] },
    xh3("lz", "Z−", 537.0, 84.0, "IO41", "Z-Limit", C_GREEN, "above"), xh3("ly", "Y−", 578.0, 84.0, "IO40", "Y-Limit", C_BLUE, "above"), xh3("lx", "X−", 618.0, 84.0, "IO39", "X-Limit", C_RED, "above"),
    xh3("door", "Door", 495.0, 162.0, "IO38", "Tür", C_WHITE, "above"), xh3("flame", "Flame", 536.0, 162.0, "IO36", "Flammen-Sensor", C_WHITE, "above"),
    xh3("probe", "Probe", 577.0, 162.0, "IO37", "Taster", C_WHITE, "above"), xh3("la", "A−", 618.0, 162.0, "IO48", "A-Limit", C_PURPLE, "above"),
    { "id": "vout", "label": "-VIN+", "x": 26, "y": 90, "dir": "v", "labelPos": "right", "rot": true, "body": C_RED, "pins": [{ "k": "-", "label": "−", "fn": "GND" }, { "k": "+", "label": "+", "fn": "12-24V" }] },
    { "id": "ttl", "label": "Laser", "x": 26, "y": 140, "dir": "v", "labelPos": "right", "rot": true, "body": C_YEL, "pins": [{ "k": "S", "label": "TTL", "mcu": "IO2", "fn": "Laser PWM" }, { "k": "G", "label": "GND" }, { "k": "V", "label": "VIN" }] },
    { "id": "ttl2", "label": "Laser 2", "x": 26, "y": 215, "dir": "v", "labelPos": "right", "rot": true, "style": "xt", "pins": [{ "k": "S", "label": "TTL", "mcu": "IO2", "fn": "Laser PWM" }, { "k": "G", "label": "GND" }, { "k": "V", "label": "VIN" }] },
    { "id": "spin", "label": "-SPINDLE+", "x": 30, "y": 296, "dir": "v", "labelPos": "right", "rot": true, "style": "screw", "pins": [{ "k": "-", "label": "−", "mcu": "IO35", "fn": "Spindel (MOSFET)" }, { "k": "+", "label": "+" }] },
    { "id": "sw", "label": "SWITCH", "x": 27, "y": 362, "dir": "v", "labelPos": "right", "rot": true, "style": "pads", "pins": [{ "k": "1", "label": "1" }, { "k": "2", "label": "2" }] },
    { "id": "pwr", "label": "POWER 12-24V", "x": 120, "y": 418, "dir": "h", "labelPos": "above", "style": "barrel", "pinLbl": false, "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−" }] },
    { "id": "rst", "label": "RESET", "x": 600, "y": 378, "dir": "h", "labelPos": "above", "body": C_RED, "pins": [{ "k": "G", "label": "G", "fn": "GND" }, { "k": "S", "label": "RST", "fn": "Reset" }] },
    esd_row("X", 84.0, 196.0, "IO8"), esd_row("Y", 187.0, 196.0, "IO8"), esd_row("Z", 290.0, 196.0, "IO8"), esd_row("A", 393.0, 196.0, "IO8"),
    { "id": "lcd", "label": "", "x": 546, "y": 415, "dir": "h", "style": "pads", "pinLbl": false, "pins": [{ "k": "RJ", "label": "LCD (RJ11)", "fn": "TXD1/RXD1" }] }
  ],
  "deco": [
    { "x": 62, "y": 56, "w": 88, "h": 129, "label": "X", "kind": "socket" }, { "x": 165, "y": 56, "w": 88, "h": 129, "label": "Y", "kind": "socket" },
    { "x": 268, "y": 56, "w": 88, "h": 129, "label": "Z", "kind": "socket" }, { "x": 371, "y": 56, "w": 88, "h": 129, "label": "A", "kind": "socket" },
    { "x": 514, "y": 233, "w": 120, "h": 120, "label": "ESP32-S3", "kind": "esp" },
    { "x": 330, "y": 238, "w": 170, "h": 24, "label": "Makerbase", "kind": "text", "size": 17 },
    { "x": 330, "y": 305, "w": 170, "h": 18, "label": "MKS DLC32 MAX V1.0", "kind": "text", "size": 11 },
    { "x": 60, "y": 354, "w": 28, "h": 92, "label": "", "kind": "fuse" },
    { "x": 191, "y": 362, "w": 77, "h": 88, "label": "USB", "kind": "usb" }, { "x": 346, "y": 367, "w": 101, "h": 83, "label": "TF", "kind": "sd" },
    { "x": 514, "y": 380, "w": 64, "h": 70, "label": "LCD", "kind": "rj" }
  ],
  "hookups": {}
})
}

// ---------------------------------------------------------------------
// PiBot FluidNC V4.96 Pro (ESP32, FluidNC vorinstalliert) – schwarze Platine, weiße Eingangs-Stecker,
// grüne Schraubklemmen oben (Ausgänge) und unten (Motoren / externe Treiber), helle Klemmen rechts.
// Lage nach dem PiBot-Pinplan „V4.96 Pro Diagram Overview“ (wiki.pibot.com), Pins nach der Test-YAML
// des Herstellers (FluidNC legt Pins in der config.yaml fest – andere YAML = andere Belegung möglich).
// Unten je Achse EINE Klemme: ohne Brücken 2B 2A 1A 1B (Treiber auf dem Board), mit Brücken EN STP DIR GND.
// ---------------------------------------------------------------------
const PB_WHITE: &str = "#e8e8e4";
const PB_GREEN: &str = "#2f9e57";
const PB_CREAM: &str = "#e6d9a8";

/* 3-polige Eingänge oben: GPIO / GND / SW-VCC */
fn pb_in(id: &str, label: &str, x: f64, gpio: &str, func: &str) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 22, "dir": "h", "labelPos": "below", "body": PB_WHITE, "pinRot": true,
  "pins": [{ "k": "S", "label": gpio.replace("GPIO", "IO"), "mcu": gpio, "fn": func }, { "k": "G", "label": "GND" }, { "k": "V", "label": "SW", "fn": "SW-VCC (5V / Vmot-main)" }]
})
}

/* Achs-Klemme unten: Motor (2B 2A 1A 1B) oder externer Treiber (EN STP DIR GND) */
fn pb_axis(axis: &str, x: f64, en: &str, stp: &str, dir: &str) -> Value {
    json!({
  "id": format!("m{}", axis.to_lowercase()), "label": axis, "x": x, "y": 393, "dir": "h", "labelPos": "above", "pitch": 16, "style": "screw", "body": PB_GREEN,
  "pins": [{ "k": "2B", "label": "2B", "mcu": en, "fn": "EN (ext.)" }, { "k": "2A", "label": "2A", "mcu": stp, "fn": "STP (ext.)" },
    { "k": "1A", "label": "1A", "mcu": dir, "fn": "DIR (ext.)" }, { "k": "1B", "label": "1B", "fn": "GND (ext.)" }]
})
}

/* Klemmen am rechten Rand */
fn pb_right(id: &str, label: &str, y: f64, pins: Value) -> Value {
    json!({
  "id": id, "label": label, "x": 610, "y": y, "dir": "v", "labelPos": "left", "rot": true, "pitch": 19, "style": "screw", "body": PB_CREAM, "pinSide": "right", "pins": pins
})
}

fn pibot() -> Value {
    json!({
  "id": "pibot-v496-pro",
  "inputs": "pb496",
  "maker": "PiBot",
  "name": "PiBot FluidNC V4.96 Pro",
  "mcu": "ESP32",
  "fw": "wr.fw.pibot",
  "source": "wr.src.pibot",
  "volt": "12–24 V",
  "w": 640, "h": 410,
  "pcb": { "fill": "#111215", "edge": "#2d3137" },
  "holes": [{ "x": 16, "y": 16, "r": 13 }, { "x": 624, "y": 16, "r": 13 }, { "x": 16, "y": 394, "r": 13 }, { "x": 624, "y": 394, "r": 13 }],
  "conns": [
    // Eingänge oben (weiße XH-Stecker)
    { "id": "probe", "label": "Probe / IO26", "x": 63, "y": 22, "dir": "h", "labelPos": "below", "body": PB_WHITE, "pinRot": true,
      "pins": [{ "k": "S", "label": "IO2", "mcu": "GPIO2", "fn": "Taster" }, { "k": "G", "label": "GND" },
        { "k": "S2", "label": "IO26", "mcu": "GPIO26", "fn": "Eingang oder Relais (Brücke)" }, { "k": "G2", "label": "GND" }] },
    pb_in("lx", "X", 122.0, "GPIO33", "X-Limit"), pb_in("ly", "Y", 167.0, "GPIO32", "Y-Limit"), pb_in("lz", "Z", 211.0, "GPIO35", "Z-Limit"),
    pb_in("la", "A", 257.0, "GPIO34", "A-Limit"), pb_in("lb", "B", 303.0, "GPIO39", "B-Limit"), pb_in("lc", "C", 348.0, "GPIO36", "C-Limit"),
    // Ausgänge oben (grüne Schraubklemmen)
    { "id": "out", "label": "Outputs 5V", "x": 386, "y": 20, "dir": "h", "labelPos": "below", "pitch": 15, "style": "screw", "body": PB_GREEN, "pinRot": true,
      "pins": [{ "k": "4", "label": "IO4", "mcu": "GPIO4", "fn": "PWM 5V" }, { "k": "12", "label": "IO12", "mcu": "GPIO12", "fn": "Laser PWM" },
        { "k": "14", "label": "IO14", "mcu": "GPIO14" }, { "k": "13", "label": "IO13", "mcu": "GPIO13" }] },
    { "id": "gnd", "label": "", "x": 452, "y": 20, "dir": "h", "labelPos": "below", "style": "screw", "body": PB_GREEN, "pinRot": true, "pins": [{ "k": "G", "label": "GND" }] },
    { "id": "rs485", "label": "RS485", "x": 474, "y": 20, "dir": "h", "labelPos": "below", "style": "screw", "body": PB_GREEN, "pinRot": true,
      "pins": [{ "k": "A", "label": "A", "mcu": "GPIO15/16/14", "fn": "Modbus (VFD)" }, { "k": "B", "label": "B" }] },
    { "id": "v10", "label": "0-10V", "x": 509, "y": 20, "dir": "h", "labelPos": "below", "pitch": 14, "style": "screw", "body": PB_GREEN, "pinRot": true,
      "pins": [{ "k": "F", "label": "O14", "mcu": "GPIO14", "fn": "Optokoppler (Vorwärts)" }, { "k": "R", "label": "O15", "mcu": "GPIO15", "fn": "Optokoppler (Rückwärts)" },
        { "k": "C", "label": "COM", "fn": "OPT-Common" }, { "k": "V", "label": "10V", "mcu": "GPIO13", "fn": "0–10 V" }, { "k": "G", "label": "GND" }] },
    // rechts: Relais, MOSFET, zwei Stromeingänge
    pb_right("relay", "RELAY", 60.0, json!([{ "k": "NC", "label": "NC" }, { "k": "COM", "label": "COM" }, { "k": "NO", "label": "NO", "mcu": "GPIO26", "fn": "Relais (Brücke ⑬)" }])),
    pb_right("mos", "MOSFET", 123.0, json!([{ "k": "12", "label": "io12−", "mcu": "GPIO12", "fn": "MOSFET 1,5 A" }, { "k": "V", "label": "Vmot", "fn": "Vmot-main +" },
      { "k": "4", "label": "io4−", "mcu": "GPIO4", "fn": "MOSFET 1,5 A" }])),
    pb_right("pwr", "VIN", 182.0, json!([{ "k": "-", "label": "GND" }, { "k": "+", "label": "+ Vmot-main" }])),
    pb_right("vdrv", "DRV", 223.0, json!([{ "k": "-", "label": "GND" }, { "k": "+", "label": "+ Vmot-Driver" }])),
    // unten: SPI für externe TMC-Treiber und die sechs Achs-Klemmen
    { "id": "spi", "label": "SPI", "x": 112, "y": 393, "dir": "h", "labelPos": "above", "pitch": 16, "pinLbl": false, "style": "screw", "body": PB_GREEN,
      "pins": [{ "k": "MOSI", "label": "MOSI", "mcu": "GPIO23" }, { "k": "SCK", "label": "SCK", "mcu": "GPIO18" }, { "k": "MISO", "label": "MISO", "mcu": "GPIO19" }, { "k": "CS", "label": "CS", "mcu": "I2SO.3" }] },
    pb_axis("X", 180.0, "I2SO.0", "I2SO.2", "I2SO.1"), pb_axis("Y", 251.0, "I2SO.7", "I2SO.5", "I2SO.4"), pb_axis("Z", 321.0, "I2SO.8", "I2SO.10", "I2SO.9"),
    pb_axis("A", 392.0, "I2SO.15", "I2SO.13", "I2SO.12"), pb_axis("B", 462.0, "I2SO.16", "I2SO.18", "I2SO.17"), pb_axis("C", 533.0, "I2SO.23", "I2SO.21", "I2SO.20"),
    // Stiftleisten: Display (OLED) und Handrad / I/O-Erweiterung (teilen sich IO25/IO27)
    { "id": "oled", "label": "OLED", "x": 337, "y": 121, "dir": "h", "labelPos": "above", "style": "header", "body": XH_BLACK, "pinRot": true,
      "pins": [{ "k": "G", "label": "GND" }, { "k": "3V3", "label": "3V3" }, { "k": "25", "label": "25", "mcu": "GPIO25", "fn": "I2C SCL" }, { "k": "27", "label": "27", "mcu": "GPIO27", "fn": "I2C SDA" }] },
    { "id": "uart", "label": "UART", "x": 156, "y": 283, "dir": "v", "labelPos": "above", "pinSide": "right", "style": "header", "body": XH_BLACK,
      "pins": [{ "k": "G", "label": "GND" }, { "k": "VM", "label": "Vmot" }, { "k": "5V", "label": "5V" }, { "k": "25", "label": "IO25", "mcu": "GPIO25" }, { "k": "27", "label": "IO27", "mcu": "GPIO27" }] }
  ],
  "deco": [
    { "x": 172, "y": 271, "w": 58, "h": 86, "label": "X", "kind": "driver" }, { "x": 243, "y": 271, "w": 58, "h": 86, "label": "Y", "kind": "driver" },
    { "x": 313, "y": 271, "w": 58, "h": 86, "label": "Z", "kind": "driver" }, { "x": 384, "y": 271, "w": 58, "h": 86, "label": "A", "kind": "driver" },
    { "x": 454, "y": 271, "w": 58, "h": 86, "label": "B", "kind": "driver" }, { "x": 525, "y": 271, "w": 58, "h": 86, "label": "C", "kind": "driver" },
    { "x": 24, "y": 210, "w": 89, "h": 118, "label": "ESP32", "kind": "esp" },
    { "x": 10, "y": 112, "w": 57, "h": 72, "label": "TF", "kind": "sd" },
    { "x": 56, "y": 372, "w": 42, "h": 36, "label": "USB", "kind": "usb" },
    { "x": 503, "y": 66, "w": 84, "h": 58, "label": "RELAY", "kind": "chip" },
    { "x": 147, "y": 158, "w": 16, "h": 16, "label": "", "kind": "button" }, { "x": 147, "y": 186, "w": 16, "h": 16, "label": "", "kind": "button" },
    { "x": 118, "y": 160, "w": 28, "h": 12, "label": "RST", "kind": "text", "size": 8, "align": "end" }, { "x": 118, "y": 188, "w": 28, "h": 12, "label": "BOOT", "kind": "text", "size": 8, "align": "end" },
    // Brücken: SW-VCC, Treiber-Logik (VDD), MS1/MS2 für alle Treiber auf dem Board
    { "x": 508, "y": 150, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 3, "rows": 1, "gap": 12 },
    { "x": 508, "y": 172, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 3, "rows": 1, "gap": 12 },
    { "x": 440, "y": 144, "w": 58, "h": 12, "label": "SW-VCC", "kind": "text", "size": 8, "align": "end" },
    { "x": 440, "y": 166, "w": 58, "h": 12, "label": "VDD 5V/3V3", "kind": "text", "size": 8, "align": "end" },
    { "x": 594, "y": 280, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 2, "rows": 5, "gap": 13 },
    { "x": 560, "y": 266, "w": 60, "h": 10, "label": "MS1 MS2 · IO26", "kind": "text", "size": 7 },
    { "x": 200, "y": 196, "w": 150, "h": 24, "label": "PiBot", "kind": "text", "size": 20 },
    { "x": 200, "y": 222, "w": 150, "h": 14, "label": "FluidNC GRBLHAL V4.96 Pro", "kind": "text", "size": 9 }
  ],
  "hookups": {}
})
}

// ---------------------------------------------------------------------
// PiBot Controller V5.88 Ultra (ESP32-S3, FluidNC vorinstalliert) – Lage nach dem PiBot-Pinplan
// „V588 diagram V1“ (wiki.pibot.com, Pinout Reference), Pins nach der Test-YAML des Herstellers.
// 10 Eingänge in zwei Reihen oben, je Achse eine weiße Klemme EN STP DIR GND (externe Treiber, ohne Brücken)
// über dem Sockel und eine grüne Motorklemme unten. Kein Relais; zwei MOSFET-Ausgänge (500 mA).
// ---------------------------------------------------------------------
const PU_BLUE: &str = "#bfe3ee";

fn pu_in(id: &str, label: &str, x: f64, y: f64, gpio: &str, func: &str, body: &str) -> Value {
    with(pb_in(id, label, x, gpio, func), json!({ "y": y, "body": body, "pinRot": true }))
}

fn pu_mot(axis: &str, x: f64) -> Value {
    json!({
  "id": format!("m{}", axis.to_lowercase()), "label": axis, "x": x, "y": 395, "dir": "h", "labelPos": "above", "pitch": 14, "style": "screw", "body": PB_GREEN,
  "pins": [{ "k": "2B", "label": "2B" }, { "k": "2A", "label": "2A" }, { "k": "1A", "label": "1A" }, { "k": "1B", "label": "1B" }]
})
}

fn pu_ext(axis: &str, x: f64, en: &str, stp: &str, dir: &str) -> Value {
    json!({
  "id": format!("e{}", axis.to_lowercase()), "label": "", "x": x, "y": 266, "dir": "h", "labelPos": "below", "pitch": 14, "style": "screw", "body": PU_BLUE, "pinRot": true,
  "pins": [{ "k": "EN", "label": "EN", "mcu": en, "fn": "Enable" }, { "k": "STP", "label": "STP", "mcu": stp, "fn": "Step" }, { "k": "DIR", "label": "DIR", "mcu": dir, "fn": "Dir" }, { "k": "G", "label": "GND" }]
})
}

fn pu_right(id: &str, label: &str, y: f64, pins: Value) -> Value {
    json!({
  "id": id, "label": label, "x": 604, "y": y, "dir": "v", "labelPos": "left", "rot": true, "pitch": 17, "style": "screw", "body": PB_CREAM, "pinSide": "right", "pins": pins
})
}

fn pibot_ultra() -> Value {
    json!({
  "id": "pibot-v588-ultra",
  "inputs": "pb588",
  "maker": "PiBot",
  "name": "PiBot Controller V5.88 Ultra",
  "mcu": "ESP32-S3",
  "fw": "wr.fw.pibot588",
  "source": "wr.src.pibot588",
  "volt": "12–24 V",
  "w": 640, "h": 410,
  "pcb": { "fill": "#111215", "edge": "#2d3137" },
  "holes": [{ "x": 14, "y": 14, "r": 12 }, { "x": 626, "y": 14, "r": 12 }, { "x": 14, "y": 396, "r": 12 }, { "x": 626, "y": 396, "r": 12 }],
  "conns": [
    // Eingänge: obere Reihe (grün) und zweite Reihe (hellblau), je GPIO / GND / SW-VCC
    pu_in("lx", "X−", 114.0, 17.0, "GPIO42", "X-Limit −", PB_GREEN), pu_in("lxp", "X+", 164.0, 17.0, "GPIO41", "X-Limit +", PB_GREEN),
    pu_in("ly", "Y−", 215.0, 17.0, "GPIO40", "Y-Limit −", PB_GREEN), pu_in("lyp", "Y+", 265.0, 17.0, "GPIO39", "Y-Limit +", PB_GREEN),
    pu_in("lz", "Z−", 315.0, 17.0, "GPIO38", "Z-Limit −", PB_GREEN),
    pu_in("la", "A−", 114.0, 86.0, "GPIO37", "A-Limit", PU_BLUE), pu_in("lb", "B−", 164.0, 86.0, "GPIO36", "B-Limit", PU_BLUE),
    pu_in("lc", "C−", 215.0, 86.0, "GPIO48", "C-Limit", PU_BLUE), pu_in("lp", "Probe", 265.0, 86.0, "GPIO47", "Taster", PU_BLUE),
    pu_in("lts", "Tool", 315.0, 86.0, "GPIO3", "Längensensor (Brücke ⑩)", PU_BLUE),
    // Ausgänge oben
    { "id": "pwm", "label": "PWM 5V", "x": 365, "y": 17, "dir": "h", "labelPos": "below", "pitch": 14, "style": "screw", "body": PB_GREEN, "pinRot": true,
      "pins": [{ "k": "4", "label": "IO4", "mcu": "GPIO4", "fn": "Nebel M7 / MOSFET" }, { "k": "5", "label": "IO5", "mcu": "GPIO5", "fn": "Kühlung M8 / MOSFET" },
        { "k": "45", "label": "IO45", "mcu": "GPIO45", "fn": "Spindel PWM" }, { "k": "46", "label": "IO46", "mcu": "GPIO46", "fn": "Laser PWM" }, { "k": "G", "label": "GND" }] },
    { "id": "rs485", "label": "RS485", "x": 435, "y": 17, "dir": "h", "labelPos": "below", "pitch": 14, "style": "screw", "body": PB_GREEN, "pinRot": true,
      "pins": [{ "k": "3V3", "label": "3V3" }, { "k": "5V", "label": "5V" }, { "k": "A", "label": "A", "mcu": "GPIO12/11", "fn": "Modbus (VFD)" }, { "k": "B", "label": "B" }, { "k": "G", "label": "GND" }] },
    { "id": "v10", "label": "0-10V", "x": 506, "y": 17, "dir": "h", "labelPos": "below", "pitch": 14, "style": "screw", "body": PB_GREEN, "pinRot": true,
      "pins": [{ "k": "R", "label": "O2", "mcu": "GPIO8", "fn": "Optokoppler (Rückwärts)" }, { "k": "F", "label": "O1", "mcu": "GPIO7", "fn": "Optokoppler (Vorwärts)" },
        { "k": "C", "label": "COM", "fn": "OUT-Common" }, { "k": "V", "label": "10V", "mcu": "GPIO6", "fn": "0–10 V" }, { "k": "G", "label": "GND" }] },
    // rechts: zwei MOSFET-Ausgänge und zwei Stromeingänge
    pu_right("m4", "MOS4", 132.0, json!([{ "k": "4", "label": "io4−", "mcu": "GPIO4", "fn": "MOSFET 500 mA" }, { "k": "V", "label": "Vmot" }])),
    pu_right("m5", "MOS5", 172.0, json!([{ "k": "5", "label": "io5−", "mcu": "GPIO5", "fn": "MOSFET 500 mA" }, { "k": "V", "label": "Vmot" }])),
    pu_right("pwr", "VIN", 210.0, json!([{ "k": "-", "label": "GND" }, { "k": "+", "label": "+ VIN" }])),
    pu_right("vdrv", "DRV", 251.0, json!([{ "k": "-", "label": "GND" }, { "k": "+", "label": "+ Vmot-Driver" }])),
    // externe Treiber (weiß, über den Sockeln) und Motoren (grün, unten)
    pu_ext("X", 182.0, "I2SO.0", "I2SO.2", "I2SO.1"), pu_ext("Y", 250.0, "I2SO.7", "I2SO.5", "I2SO.4"), pu_ext("Z", 322.0, "I2SO.8", "I2SO.10", "I2SO.9"),
    pu_ext("A", 390.0, "I2SO.15", "I2SO.13", "I2SO.12"), pu_ext("B", 461.0, "I2SO.16", "I2SO.18", "I2SO.17"), pu_ext("C", 529.0, "I2SO.23", "I2SO.21", "I2SO.20"),
    pu_mot("X", 180.0), pu_mot("Y", 248.0), pu_mot("Z", 320.0), pu_mot("A", 390.0), pu_mot("B", 461.0), pu_mot("C", 529.0),
    { "id": "extra", "label": "EXTRA IO", "x": 106, "y": 266, "dir": "h", "labelPos": "below", "pitch": 14, "style": "screw", "body": PU_BLUE, "pinRot": true,
      "pins": [{ "k": "3", "label": "IO3", "mcu": "GPIO3" }, { "k": "10", "label": "IO10", "mcu": "GPIO10", "fn": "M64/M65 P0" }, { "k": "15", "label": "IO15", "mcu": "GPIO15", "fn": "M64/M65 P1" }, { "k": "G", "label": "GND" }] },
    { "id": "spi", "label": "SPI", "x": 113, "y": 392, "dir": "h", "labelPos": "above", "pitch": 14, "pinLbl": false, "style": "screw", "body": PB_GREEN,
      "pins": [{ "k": "MOSI", "label": "MOSI", "mcu": "GPIO1" }, { "k": "SCK", "label": "SCK", "mcu": "GPIO21" }, { "k": "MISO", "label": "MISO", "mcu": "GPIO2" }, { "k": "CS", "label": "CS", "mcu": "I2SO.3" }] },
    { "id": "oled", "label": "OLED", "x": 393, "y": 95, "dir": "h", "labelPos": "above", "style": "header", "body": XH_BLACK, "pinRot": true,
      "pins": [{ "k": "G", "label": "GND" }, { "k": "3V3", "label": "3V3" }, { "k": "13", "label": "13", "mcu": "GPIO13", "fn": "I2C SCL" }, { "k": "14", "label": "14", "mcu": "GPIO14", "fn": "I2C SDA" }] }
  ],
  "deco": [
    { "x": 175, "y": 290, "w": 56, "h": 82, "label": "X", "kind": "driver" }, { "x": 245, "y": 290, "w": 56, "h": 82, "label": "Y", "kind": "driver" },
    { "x": 315, "y": 290, "w": 56, "h": 82, "label": "Z", "kind": "driver" }, { "x": 385, "y": 290, "w": 56, "h": 82, "label": "A", "kind": "driver" },
    { "x": 455, "y": 290, "w": 56, "h": 82, "label": "B", "kind": "driver" }, { "x": 525, "y": 290, "w": 56, "h": 82, "label": "C", "kind": "driver" },
    { "x": 7, "y": 205, "w": 82, "h": 84, "label": "ESP32-S3", "kind": "esp" },
    { "x": 7, "y": 96, "w": 62, "h": 70, "label": "TF", "kind": "sd" },
    { "x": 54, "y": 2, "w": 40, "h": 32, "label": "USB 2", "kind": "usb" }, { "x": 54, "y": 380, "w": 40, "h": 30, "label": "USB", "kind": "usb" },
    { "x": 572, "y": 56, "w": 57, "h": 54, "label": "RJ12", "kind": "rj" },
    { "x": 576, "y": 10, "w": 12, "h": 12, "label": "", "kind": "button" },
    { "x": 120, "y": 168, "w": 14, "h": 14, "label": "", "kind": "button" }, { "x": 120, "y": 198, "w": 14, "h": 14, "label": "", "kind": "button" },
    { "x": 90, "y": 170, "w": 28, "h": 12, "label": "RST", "kind": "text", "size": 8, "align": "end" }, { "x": 90, "y": 200, "w": 28, "h": 12, "label": "BOOT", "kind": "text", "size": 8, "align": "end" },
    { "x": 498, "y": 152, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 3, "rows": 1, "gap": 11 },
    { "x": 498, "y": 174, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 3, "rows": 1, "gap": 11 },
    { "x": 432, "y": 146, "w": 58, "h": 12, "label": "SW-VCC", "kind": "text", "size": 8, "align": "end" },
    { "x": 432, "y": 168, "w": 58, "h": 12, "label": "VDD 5V/3V3", "kind": "text", "size": 8, "align": "end" },
    { "x": 592, "y": 296, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 2, "rows": 6, "gap": 12 },
    { "x": 560, "y": 280, "w": 64, "h": 10, "label": "IO3 · MS · RST · SLP", "kind": "text", "size": 7 },
    { "x": 150, "y": 150, "w": 110, "h": 24, "label": "PiBot", "kind": "text", "size": 20 },
    { "x": 150, "y": 176, "w": 110, "h": 14, "label": "ULTRA · Controller V5.88", "kind": "text", "size": 9 }
  ],
  "hookups": {}
})
}

// =====================================================================
// Ruida RDC6445G / RDC6445S (CO2-Laser-Steuerung, eigene Firmware)
// Lage wie auf dem Bild der Hauptplatine im Ruida-Handbuch: oben CN6/CN5 (Laser 2/1) und AXIS_U…X,
// links CN0 (24 V), unten CN1 (Ausgänge), CN2 (Eingänge), CN3/CN4 (Endschalter), rechts Ethernet/USB.
// Pin 1 liegt oben rechts bzw. unten links (wie aufgedruckt).
// =====================================================================
const RD_GREEN: &str = "#2f7d3c";

fn rd_top(id: &str, label: &str, x: f64, pins: Value) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 24, "dir": "h", "labelPos": "above", "pitch": 18, "style": "screw", "body": RD_GREEN, "pinRot": true, "pins": pins
})
}

fn rd_bottom(id: &str, label: &str, x: f64, pins: Value) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 366, "dir": "h", "labelPos": "below", "pitch": 18.5, "style": "screw", "body": RD_GREEN, "pinRot": true, "pins": pins
})
}

fn rd_axis(id: &str, label: &str, x: f64) -> Value {
    rd_top(id, label, x, json!([
  { "k": "5V", "label": "+5V" }, { "k": "PUL", "label": "PUL−", "fn": "Puls (OC)" }, { "k": "DIR", "label": "DIR−", "fn": "Richtung (OC)" }
]))
}

fn rd_laser(id: &str, label: &str, x: f64, i: f64) -> Value {
    rd_top(id, label, x, json!([
  { "k": "AN", "label": format!("L-AN{}", i), "fn": "Laserleistung analog" }, { "k": "WP", "label": format!("WP{}", i), "fn": "Wasserschutz (24 V)" },
  { "k": "PWM", "label": format!("LPWM{}", i), "fn": "Laserleistung PWM" }, { "k": "ON", "label": format!("L-ON{}", i), "fn": "Laser ein (aktiv low)" }, { "k": "G", "label": "GND" }
]))
}

fn ruida6445() -> Value {
    json!({
  "id": "ruida-rdc6445g",
  "inputs": "ruida",
  "maker": "Ruida",
  "name": "Ruida RDC6445G / RDC6445S",
  "mcu": "Ruida RDC644XG",
  "fw": "wr.fw.ruida",
  "source": "wr.src.ruida",
  "volt": "24 V",
  "w": 640, "h": 392,
  "pcb": { "fill": "#c9ced6", "edge": "#7d848e", "light": true },
  "holes": [{ "x": 14, "y": 14, "r": 6 }, { "x": 626, "y": 14, "r": 6 }, { "x": 14, "y": 378, "r": 6 }, { "x": 626, "y": 378, "r": 6 }],
  "conns": [
    rd_laser("cn6", "CN6", 98.0, 2.0), rd_laser("cn5", "CN5", 205.0, 1.0),
    rd_axis("axu", "AXIS_U", 315.0), rd_axis("axz", "AXIS_Z", 384.0), rd_axis("axy", "AXIS_Y", 453.0), rd_axis("axx", "AXIS_X", 522.0),
    { "id": "cn0", "label": "CN0", "x": 32, "y": 172, "dir": "v", "labelPos": "below", "pitch": 18, "style": "screw", "body": RD_GREEN, "pinSide": "right",
      "pins": [{ "k": "G", "label": "GND" }, { "k": "24", "label": "+24V" }] },
    rd_bottom("cn1", "CN1", 91.0, json!([{ "k": "G", "label": "GND" }, { "k": "O2", "label": "Out2" }, { "k": "O1", "label": "Out1" },
      { "k": "ST", "label": "Status", "fn": "Läuft (OC)" }, { "k": "W", "label": "Wind", "fn": "Luft/Gebläse (OC)" }, { "k": "24", "label": "+24V" }])),
    rd_bottom("cn2", "CN2", 212.0, json!([{ "k": "G", "label": "GND" }, { "k": "FS", "label": "FootSW", "fn": "Fußschalter Start/Pause" },
      { "k": "DR", "label": "DrProt", "fn": "Tür-Schutz" }, { "k": "SH", "label": "Shot", "fn": "Laser von Hand" }, { "k": "I1", "label": "IN1" }, { "k": "24", "label": "+24V" }])),
    rd_bottom("cn3", "CN3", 338.0, json!([{ "k": "G", "label": "GND" }, { "k": "U-", "label": "LmtU−" }, { "k": "U+", "label": "LmtU+" },
      { "k": "Z-", "label": "LmtZ−" }, { "k": "Z+", "label": "LmtZ+" }, { "k": "5V", "label": "Puzu" }])),
    rd_bottom("cn4", "CN4", 459.0, json!([{ "k": "G", "label": "GND" }, { "k": "Y-", "label": "LmtY−" }, { "k": "Y+", "label": "LmtY+" },
      { "k": "X-", "label": "LmtX−" }, { "k": "X+", "label": "LmtX+" }, { "k": "5V", "label": "Puxy" }]))
  ],
  "deco": [
    { "x": 290, "y": 100, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 15, "rows": 1, "gap": 19.6, "oval": true },
    { "x": 268, "y": 168, "w": 170, "h": 52, "label": "RDC644XG", "kind": "chip" },
    { "x": 34, "y": 236, "w": 60, "h": 14, "label": "HMI", "kind": "text", "size": 11 },
    { "x": 590, "y": 140, "w": 44, "h": 34, "label": "", "kind": "rj" }, { "x": 548, "y": 178, "w": 86, "h": 12, "label": "Ethernet", "kind": "text", "size": 10 },
    { "x": 596, "y": 196, "w": 38, "h": 22, "label": "", "kind": "usb" }, { "x": 548, "y": 222, "w": 86, "h": 12, "label": "Udisk", "kind": "text", "size": 10 },
    { "x": 596, "y": 240, "w": 38, "h": 22, "label": "", "kind": "usb" }, { "x": 548, "y": 266, "w": 86, "h": 12, "label": "PC-USB", "kind": "text", "size": 10 }
  ],
  "hookups": {}
})
}

// =====================================================================
// 6 Pack CNC Controller (Bart Dring, FluidNC) – Lage nach dem Foto und der Platinen-Ansicht im 6-Pack-Wiki
// (github.com/bdring/6-Pack_CNC_Controller/wiki). Fünf Steckplätze für CNC-I/O-Module, hier bestückt wie häufig:
// #1 und #2 „4x Input“ (Optokoppler, Klemmen S ⏚ 5), #3 „4x 5V Output“, #4 Relais, #5 frei (nur Ausgänge über
// Schieberegister, kein PWM). Sechs Treibersockel 1–6 mit Motorklemmen, Hauptstrom rechts (Gnd oben, VMot unten).
// Pins nach „Socket Pin Number Mapping“ und den Modul-Seiten des Wikis.
// =====================================================================
const SP_GREEN: &str = "#2f9e57";

/* Eingangsmodul: ein Klemmenblock S ⏚ 5 je Kanal */
fn sp_in(id: &str, label: &str, x: f64, y: f64, gpio: &str, func: &str) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": y, "dir": "h", "labelPos": "below", "pitch": 15, "style": "screw", "body": SP_GREEN,
  "pins": [{ "k": "S", "label": "S", "mcu": gpio, "fn": func }, { "k": "G", "label": "⏚" }, { "k": "5V", "label": "5" }]
})
}

fn sp_mot(n: f64, x: f64) -> Value {
    json!({
  "id": format!("m{}", n), "label": format!("{n}"), "x": x, "y": 598, "dir": "h", "labelPos": "above", "pitch": 15, "style": "screw", "body": SP_GREEN, "pinLbl": false,
  "pins": [{ "k": "1B", "label": "1B" }, { "k": "1A", "label": "1A" }, { "k": "2A", "label": "2A" }, { "k": "2B", "label": "2B" }]
})
}

fn six_pack() -> Value {
    json!({
  "id": "6pack",
  "inputs": "opto5",
  "maker": "FluidNC (Bart Dring)",
  "name": "6 Pack CNC Controller",
  "mcu": "ESP32 (DevKit)",
  "fw": "wr.fw.6p",
  "source": "wr.src.6p",
  "volt": "12–36 V (V1p5)",
  "w": 640, "h": 620,
  "pcb": { "fill": "#121316", "edge": "#2d3137" },
  "holes": [{ "x": 16, "y": 16, "r": 10 }, { "x": 624, "y": 16, "r": 10 }, { "x": 16, "y": 604, "r": 10 }, { "x": 624, "y": 604, "r": 10 }],
  "conns": [
    // #1 4x Input: Kanal 1 hinten links, 2 vorne links, 3 hinten rechts, 4 vorne rechts
    sp_in("i1a", "#1.1", 30.0, 52.0, "GPIO33", "X-Limit"), sp_in("i1c", "#1.3", 98.0, 52.0, "GPIO35", "Z-Limit"),
    sp_in("i1b", "#1.2", 30.0, 124.0, "GPIO32", "Y-Limit"), sp_in("i1d", "#1.4", 98.0, 124.0, "GPIO34", ""),
    sp_in("i2a", "#2.1", 188.0, 52.0, "GPIO2", "GPIO2 (boot)"), sp_in("i2c", "#2.3", 256.0, 52.0, "GPIO39", "TLS"),
    sp_in("i2b", "#2.2", 188.0, 124.0, "GPIO25", "Taster"), sp_in("i2d", "#2.4", 256.0, 124.0, "GPIO36", "Tür"),
    { "id": "o3", "label": "#3 · 5V Output", "x": 356, "y": 78, "dir": "h", "labelPos": "below", "pitch": 16, "style": "screw", "body": SP_GREEN,
      "pins": [{ "k": "1", "label": "1", "mcu": "GPIO26", "fn": "Laser PWM" }, { "k": "2", "label": "2", "mcu": "GPIO4", "fn": "Kühlung M8" },
        { "k": "3", "label": "3", "mcu": "GPIO16" }, { "k": "4", "label": "4", "mcu": "GPIO27" }, { "k": "G", "label": "G" }] },
    { "id": "relay", "label": "#4 · Relay", "x": 520, "y": 78, "dir": "h", "labelPos": "below", "pitch": 22, "style": "screw", "body": SP_GREEN,
      "pins": [{ "k": "NC", "label": "NC" }, { "k": "COM", "label": "COM" }, { "k": "NO", "label": "NO", "mcu": "GPIO14", "fn": "Relay" }] },
    { "id": "pwr", "label": "9-40V", "x": 626, "y": 470, "dir": "v", "labelPos": "left", "rot": true, "pitch": 20, "style": "screw", "body": SP_GREEN, "pinSide": "right",
      "pins": [{ "k": "-", "label": "Gnd" }, { "k": "+", "label": "VMot" }] },
    sp_mot(1.0, 36.0), sp_mot(2.0, 136.0), sp_mot(3.0, 236.0), sp_mot(4.0, 336.0), sp_mot(5.0, 436.0), sp_mot(6.0, 536.0)
  ],
  "deco": [
    { "x": 10, "y": 14, "w": 150, "h": 180, "label": "", "kind": "chip" }, { "x": 168, "y": 14, "w": 150, "h": 180, "label": "", "kind": "chip" },
    { "x": 326, "y": 14, "w": 150, "h": 180, "label": "", "kind": "chip" }, { "x": 484, "y": 14, "w": 146, "h": 180, "label": "", "kind": "chip" },
    { "x": 10, "y": 180, "w": 150, "h": 12, "label": "4x Input (Opto)", "kind": "text", "size": 10 },
    { "x": 168, "y": 180, "w": 150, "h": 12, "label": "4x Input (Opto)", "kind": "text", "size": 10 },
    { "x": 326, "y": 180, "w": 150, "h": 12, "label": "4x 5V Output", "kind": "text", "size": 10 },
    { "x": 484, "y": 180, "w": 146, "h": 12, "label": "Relay", "kind": "text", "size": 10 },
    { "x": 452, "y": 222, "w": 178, "h": 170, "label": "", "kind": "chip" },
    { "x": 452, "y": 296, "w": 178, "h": 16, "label": "#5 (output only)", "kind": "text", "size": 11 },
    { "x": 16, "y": 222, "w": 330, "h": 150, "label": "ESP32 DevKit", "kind": "esp" },
    { "x": 20, "y": 270, "w": 30, "h": 50, "label": "USB", "kind": "usb" },
    { "x": 360, "y": 226, "w": 80, "h": 34, "label": "6-Pack", "kind": "text", "size": 15 },
    { "x": 360, "y": 252, "w": 80, "h": 14, "label": "@buildlog", "kind": "text", "size": 9 },
    { "x": 360, "y": 350, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 3, "rows": 1, "gap": 12 },
    { "x": 340, "y": 368, "w": 70, "h": 12, "label": "Vcc 3.3V / 5V", "kind": "text", "size": 8 },
    { "x": 20, "y": 452, "w": 78, "h": 110, "label": "1", "kind": "driver" }, { "x": 120, "y": 452, "w": 78, "h": 110, "label": "2", "kind": "driver" },
    { "x": 220, "y": 452, "w": 78, "h": 110, "label": "3", "kind": "driver" }, { "x": 320, "y": 452, "w": 78, "h": 110, "label": "4", "kind": "driver" },
    { "x": 420, "y": 452, "w": 78, "h": 110, "label": "5", "kind": "driver" }, { "x": 520, "y": 452, "w": 78, "h": 110, "label": "6", "kind": "driver" },
    { "x": 20, "y": 410, "w": 300, "h": 14, "label": "MS / SPI · TMC5160", "kind": "text", "size": 9, "align": "start" }
  ],
  "hookups": {}
})
}

// =====================================================================
// Jackpot CNC Controller V1 (V1 Engineering, FluidNC) – weiße Platine, Lage nach dem Foto im FluidNC-Wiki.
// Oben: 5V OUT (gpio.27 / gpio.26), 7 Eingänge S/G/5V (X Y Z A B C Probe), MOSFET (gpio.2 / gpio.16);
// rechts Modul-Steckplatz und 9–24 V; unten sechs TMC2209-Sockel X Y Z A B C mit Motorsteckern.
// =====================================================================
const JP_BLACK: &str = "#1b1b1d";
const JP_GREEN: &str = "#2f9e57";

/* Eingang: senkrecht S / G / 5V, Name = GPIO darüber */
fn jp_in(id: &str, gpio: &str, x: f64, func: &str) -> Value {
    json!({
  "id": id, "label": gpio, "x": x, "y": 58, "dir": "v", "labelPos": "above", "pinLbl": false, "style": "header", "body": JP_BLACK,
  "pins": [{ "k": "S", "label": "S", "mcu": format!("GPIO{}", gpio), "fn": func }, { "k": "G", "label": "G" }, { "k": "5V", "label": "5V" }]
})
}

/* Motorstecker: benachbarte Pins = eine Spule */
fn jp_mot(axis: &str, x: f64) -> Value {
    json!({
  "id": format!("m{}", axis.to_lowercase()), "label": axis, "x": x, "y": 508, "dir": "h", "labelPos": "above", "pitch": 12, "body": JP_BLACK, "pinLbl": false,
  "pins": [{ "k": "1A", "label": "1" }, { "k": "1B", "label": "2" }, { "k": "2A", "label": "3" }, { "k": "2B", "label": "4" }]
})
}

fn jackpot() -> Value {
    json!({
  "id": "jackpot",
  "inputs": "jack",
  "maker": "V1 Engineering",
  "name": "Jackpot CNC Controller V1",
  "mcu": "ESP32",
  "fw": "wr.fw.jp",
  "source": "wr.src.jp",
  "volt": "9–24 V",
  "w": 640, "h": 536,
  "pcb": { "fill": "#eceae4", "edge": "#a8a49a", "light": true },
  "holes": [{ "x": 16, "y": 16, "r": 10 }, { "x": 624, "y": 16, "r": 10 }, { "x": 16, "y": 520, "r": 10 }, { "x": 624, "y": 520, "r": 10 }],
  "conns": [
    { "id": "out", "label": "5V OUT", "x": 54, "y": 40, "dir": "h", "labelPos": "above", "pitch": 16, "style": "screw", "body": JP_GREEN, "pinRot": true,
      "pins": [{ "k": "G", "label": "Gnd" }, { "k": "27", "label": "gpio.27", "mcu": "GPIO27", "fn": "Laser PWM" }, { "k": "G2", "label": "Gnd" }, { "k": "26", "label": "gpio.26", "mcu": "GPIO26" }] },
    jp_in("in25", "25", 212.0, "X-Limit"), jp_in("in33", "33", 228.0, "Y-Limit"), jp_in("in32", "32", 244.0, "Z-Limit"),
    jp_in("in35", "35", 260.0, "A-Limit"), jp_in("in34", "34", 276.0, "B-Limit"), jp_in("in39", "39", 292.0, "C-Limit"), jp_in("in36", "36", 308.0, "Taster"),
    { "id": "mos", "label": "MOSFET", "x": 460, "y": 40, "dir": "h", "labelPos": "above", "pitch": 16, "style": "screw", "body": JP_GREEN, "pinRot": true,
      "pins": [{ "k": "2", "label": "gpio.2", "mcu": "GPIO2", "fn": "Kühlung M8" }, { "k": "V1", "label": "VMot" }, { "k": "16", "label": "gpio.16", "mcu": "GPIO16", "fn": "Nebel M7 (Option)" }, { "k": "V2", "label": "VMot" }] },
    { "id": "mod", "label": "MOD1", "x": 398, "y": 108, "dir": "v", "labelPos": "above", "pinSide": "left", "pitch": 16, "style": "header", "body": JP_BLACK,
      "pins": [{ "k": "G", "label": "Gnd" }, { "k": "12", "label": "gpio.12" }, { "k": "15", "label": "gpio.15" }, { "k": "13", "label": "gpio.13" },
        { "k": "14", "label": "gpio.14" }, { "k": "5V", "label": "5V" }, { "k": "VM", "label": "VMot" }] },
    { "id": "pwr", "label": "9-24 VDC", "x": 620, "y": 282, "dir": "v", "labelPos": "above", "pinSide": "left", "pitch": 30, "style": "screw", "body": JP_GREEN,
      "pins": [{ "k": "-", "label": "−" }, { "k": "+", "label": "+" }] },
    jp_mot("X", 64.0), jp_mot("Y", 164.0), jp_mot("Z", 264.0), jp_mot("A", 364.0), jp_mot("B", 464.0), jp_mot("C", 564.0)
  ],
  "deco": [
    { "x": 0, "y": 165, "w": 92, "h": 104, "label": "TF", "kind": "sd" },
    { "x": 0, "y": 118, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 22, "rows": 1, "gap": 14 },
    { "x": 0, "y": 290, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 22, "rows": 1, "gap": 14 },
    { "x": 150, "y": 140, "w": 220, "h": 120, "label": "ESP32", "kind": "esp" },
    { "x": 210, "y": 20, "w": 120, "h": 12, "label": "INPUT", "kind": "text", "size": 10 },
    { "x": 322, "y": 52, "w": 30, "h": 50, "label": "S G 5V", "kind": "text", "size": 8 },
    { "x": 440, "y": 150, "w": 170, "h": 40, "label": "V1 ENGINEERING", "kind": "text", "size": 13 },
    { "x": 150, "y": 314, "w": 260, "h": 14, "label": "Jackpot CNC Controller V1 · FluidNC", "kind": "text", "size": 10 },
    { "x": 0, "y": 342, "w": 96, "h": 140, "label": "X", "kind": "driver" }, { "x": 100, "y": 342, "w": 96, "h": 140, "label": "Y", "kind": "driver" },
    { "x": 200, "y": 342, "w": 96, "h": 140, "label": "Z", "kind": "driver" }, { "x": 300, "y": 342, "w": 96, "h": 140, "label": "A", "kind": "driver" },
    { "x": 400, "y": 342, "w": 96, "h": 140, "label": "B", "kind": "driver" }, { "x": 500, "y": 342, "w": 96, "h": 140, "label": "C", "kind": "driver" }
  ],
  "hookups": {}
})
}

/* Jackpot mit FluidNC – Belegung wie in der Beispiel-config.yaml im FluidNC-Wiki */
fn jackpot_hookups() -> Value {
  let mut h = json!({});
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "pwr.+", "color": RED }, { "from": "-", "to": "pwr.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.psu.1" }, { "k": "wr.s.jp.psu" }, { "k": "wr.s.psu.3", "p": { "volt": "24 V (9–24 V)" } }],
    "notes": [{ "k": "wr.n.jp.psu" }],
    "pro": [],
    "settings": []
  });
  let axes = ["X", "Y", "Z", "A", "B", "C"];
  h["motors"] = json!({
    "comp": "motors",
    "parts": list(axes.iter().map(|&a| motor_part(a, &format!("m{}", a.to_lowercase()), "bottom"))),
    "steps": [{ "k": "wr.s.mot.1" }, { "k": "wr.s.mot.2", "p": { "conns": "X, Y, Z, A, B, C" } }, { "k": "wr.s.jp.mot" }, { "k": "wr.s.mot.3" }],
    "notes": [{ "k": "wr.n.jp.mot" }, { "k": "wr.n.jp.coil" }],
    "pro": [],
    "settings": ["axes/x/motor0/tmc_2209:", "uart_num: 1", "addr: 0", "run_amps: 0.600", "microsteps: 8", "step_pin: I2SO.2", "direction_pin: I2SO.1", "disable_pin: I2SO.0"]
  });
  h["extdrv"] = json!({ "comp": "extdrv", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.jp.ext" });
  let sw = |axis: &str, conn: &str| switch_part(axis, conn, "S", "G", "top");
  h["limits"] = json!({
    "comp": "limits",
    "parts": [sw("X", "in25"), sw("Y", "in33"), sw("Z", "in32")],
    "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "S", "gnd": "G" } }, { "k": "wr.s.lim.2" }, { "k": "wr.s.jp.lim" }],
    "notes": [{ "k": "wr.n.jp.in" }],
    "pro": [{ "k": "wr.p.jp.nc" }],
    "settings": ["x/motor0/limit_neg_pin: gpio.25:low", "y/motor0/limit_neg_pin: gpio.33:low", "z/motor0/limit_neg_pin: gpio.32:low",
      "x/motor1/limit_neg_pin: gpio.35:low", "y/motor1/limit_neg_pin: gpio.34:low"]
  });
  h["probe"] = json!({
    "comp": "probe",
    "parts": [
      { "id": "probe", "kind": "probe", "name": "", "side": "top", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "in36.S", "color": YEL }, { "from": "G", "to": "in36.G", "color": BLACK }] },
      { "id": "wls", "kind": "wls", "name": "", "side": "top", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "in36.S", "color": ORG }, { "from": "G", "to": "in36.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.probe.1", "p": { "sig": "INPUT 36 S", "gnd": "G" } }, { "k": "wr.s.probe.2" }, { "k": "wr.s.probe.3" }],
    "notes": [{ "k": "wr.n.jp.in" }],
    "pro": [{ "k": "wr.p.jp.nc" }],
    "settings": ["probe/pin: gpio.36:low"]
  });
  h["laser"] = json!({
    "comp": "laser",
    "parts": [
      { "id": "laser", "kind": "laser", "name": "", "side": "top", "pins": ["PWM", "GND", "VCC"],
        "wires": [{ "from": "PWM", "to": "out.27", "color": YEL }, { "from": "GND", "to": "out.G", "color": BLACK }, { "from": "VCC", "to": "@psu.+", "color": RED }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "top", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "out.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.laser.1", "p": { "sig": "5V OUT gpio.27", "gnd": "Gnd", "vcc": "12/24 V" } }, { "k": "wr.s.laser.2" }, { "k": "wr.s.jp.laser" }],
    "notes": [{ "k": "wr.n.jp.out" }],
    "pro": [{ "k": "wr.p.pb.laser" }],
    "settings": ["Laser:", "output_pin: gpio.27", "pwm_hz: 5000", "speed_map: 0=0% 1000=100%", "tool_num: 0"]
  });
  h["rotary"] = rotary_a("FluidNC", json!(["axes/a/steps_per_mm", "axes/a/motor0/tmc_2209:", "addr: 3", "cs_pin: i2so.14", "step_pin: I2SO.13", "direction_pin: I2SO.12", "disable_pin: I2SO.15"]), "ma", "A");
  h["spindle"] = json!({
    "comp": "spindle",
    "parts": [{ "id": "ssr", "kind": "relay", "name": "SSR", "side": "top", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "out.27", "color": GRN }, { "from": "-", "to": "out.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.jp.sp.1" }, { "k": "wr.s.jp.sp.2" }],
    "notes": [{ "k": "wr.n.jp.mains" }],
    "pro": [{ "k": "wr.p.jp.vfd" }],
    "settings": ["relay:", "output_pin: gpio.27", "speed_map: 0=0.000% 0=100.000% 1=100%"]
  });
  h["modbus"] = json!({
    "comp": "modbus",
    "parts": [],
    "steps": [{ "k": "wr.s.jp.mb" }, { "k": "wr.s.mb.1" }, { "k": "wr.s.mb.2" }, { "k": "wr.s.mb.4" }],
    "notes": [{ "k": "wr.n.jp.mb" }], "pro": [{ "k": "wr.p.mb" }],
    "settings": ["uart2:", "txd_pin: gpio.14", "rxd_pin: gpio.15", "rts_pin: gpio.13", "baud: 9600", "mode: 8N1", "Huanyang:", "uart_num: 2", "modbus_id: 1"]
  });
  h["plasma"] = json!({
    "comp": "plasma",
    "parts": [
      { "id": "relay", "kind": "relay", "name": "24 V", "side": "top", "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "mos.V1", "color": RED }, { "from": "-", "to": "mos.2", "color": BLACK }] },
      { "id": "plasma", "kind": "plasma", "name": "", "side": "top", "outer": true, "pins": ["T1", "T2"],
        "wires": [{ "from": "T1", "to": "@relay.NO", "color": WHT }, { "from": "T2", "to": "@relay.COM", "color": WHT }] }
    ],
    "steps": [{ "k": "wr.s.jp.pl" }, { "k": "wr.s.pl.2" }, { "k": "wr.s.pl.4" }],
    "notes": [{ "k": "wr.n.plasma.hf" }, { "k": "wr.n.jp.mos" }],
    "pro": [{ "k": "wr.p.arcok" }],
    "settings": ["relay:", "output_pin: gpio.2", "coolant/flood_pin: NO_PIN"]
  });
  h["air"] = json!({
    "comp": "air",
    "parts": [{ "id": "pump", "kind": "pump", "name": "", "side": "top", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "mos.V1", "color": RED }, { "from": "-", "to": "mos.2", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.jp.air" }, { "k": "wr.s.air.2" }],
    "notes": [{ "k": "wr.n.jp.mos" }], "pro": [],
    "settings": ["coolant:", "flood_pin: gpio.2", "mist_pin: gpio.16"]
  });
  h["estop"] = json!({
    "comp": "estop",
    "parts": [
      { "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "pwr.-", "color": BLACK }] },
      { "id": "estop", "kind": "estop", "name": "", "side": "right", "pins": ["1", "2"],
        "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "pwr.+", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.estop.1" }, { "k": "wr.s.estop.2" }],
    "notes": [{ "k": "wr.n.jp.estop" }], "pro": [{ "k": "wr.p.estop" }], "settings": []
  });
  h["door"] = json!({
    "comp": "door",
    "parts": [{ "id": "door", "kind": "door", "name": "", "side": "top", "pins": ["NO", "C"], "wires": [{ "from": "NO", "to": "in39.S", "color": YEL }, { "from": "C", "to": "in39.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.door.1", "p": { "sig": "INPUT 39 S", "gnd": "G" } }, { "k": "wr.s.jp.door" }],
    "notes": [], "pro": [{ "k": "wr.p.jp.nc" }], "settings": ["control/safety_door_pin: gpio.39:low"]
  });
  return h;
}

// =====================================================================
// Arduino Mega 2560 + RAMPS 1.4 (grbl-Mega-5X) – vereinfachte Lage wie auf dem RAMPS 1.4: links Strom und
// MOSFET-Ausgänge D8/D9/D10, unten fünf Treibersockel X Y Z E0 E1 mit Motorsteckern, oben Servo-Leiste,
// rechts oben die Endschalter-Leiste (S − + je Eingang), AUX-2 rechts.
// =====================================================================
const RP_RED: &str = "#b3161b";

/* Endschalter-Stecker: S / − / + (5 V) */
fn rp_lim(id: &str, label: &str, x: f64, pin: &str, func: &str) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 34, "dir": "v", "labelPos": "above", "pinSide": "right", "style": "header", "body": "#1b1b1d",
  "pins": [{ "k": "S", "label": "S", "mcu": pin, "fn": func }, { "k": "G", "label": "−" }, { "k": "5V", "label": "+" }]
})
}

/* Servo-Stecker: S / + (5 V) / − */
fn rp_servo(id: &str, label: &str, x: f64, pin: &str, func: &str) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 34, "dir": "v", "labelPos": "above", "pinSide": "right", "style": "header", "body": "#1b1b1d",
  "pins": [{ "k": "S", "label": "S", "mcu": pin, "fn": func }, { "k": "5V", "label": "+" }, { "k": "G", "label": "−" }]
})
}

fn rp_mot(id: &str, label: &str, x: f64) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 392, "dir": "h", "labelPos": "below", "style": "header", "body": "#1b1b1d",
  "pins": [{ "k": "2B", "label": "2B" }, { "k": "2A", "label": "2A" }, { "k": "1A", "label": "1A" }, { "k": "1B", "label": "1B" }]
})
}

fn ramps() -> Value {
    json!({
  "id": "mega-ramps",
  "inputs": "avr5",
  "maker": "Arduino",
  "name": "Arduino Mega 2560 + RAMPS 1.4",
  "mcu": "ATmega2560",
  "fw": "wr.fw.ramps",
  "source": "wr.src.ramps",
  "volt": "12 V",
  "w": 640, "h": 420,
  "pcb": { "fill": RP_RED, "edge": "#6e0b0e" },
  "holes": [{ "x": 14, "y": 14, "r": 9 }, { "x": 626, "y": 14, "r": 9 }, { "x": 14, "y": 406, "r": 9 }, { "x": 626, "y": 406, "r": 9 }],
  "conns": [
    { "id": "p11", "label": "11A", "x": 34, "y": 60, "dir": "v", "labelPos": "right", "pitch": 22, "style": "screw", "body": "#2f7fd6",
      "pins": [{ "k": "+", "label": "+", "fn": "D8" }, { "k": "-", "label": "−" }] },
    { "id": "pwr", "label": "5A", "x": 34, "y": 120, "dir": "v", "labelPos": "right", "pitch": 22, "style": "screw", "body": "#2f7fd6",
      "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−" }] },
    { "id": "d8", "label": "D8", "x": 34, "y": 190, "dir": "v", "labelPos": "right", "pitch": 22, "style": "screw", "body": "#2f7fd6",
      "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−", "mcu": "D8", "fn": "Spindel/Laser PWM (GRBL 1.1)" }] },
    { "id": "d9", "label": "D9", "x": 34, "y": 245, "dir": "v", "labelPos": "right", "pitch": 22, "style": "screw", "body": "#2f7fd6",
      "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−", "mcu": "D9", "fn": "Nebel M7 (Option)" }] },
    { "id": "d10", "label": "D10", "x": 34, "y": 300, "dir": "v", "labelPos": "right", "pitch": 22, "style": "screw", "body": "#2f7fd6",
      "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−", "mcu": "D10", "fn": "Kühlung M8" }] },
    rp_servo("srv1", "D11", 200.0, "D11", ""), rp_servo("srv2", "D6", 230.0, "D6", "Laser PWM (Option)"),
    rp_servo("srv3", "D5", 260.0, "D5", "Spindel-Richtung"), rp_servo("srv4", "D4", 290.0, "D4", "Spindel ein"),
    rp_lim("lx", "X−", 430.0, "D3", "X-Limit"), rp_lim("lxp", "X+", 456.0, "D2", "X-Limit +"),
    rp_lim("ly", "Y−", 482.0, "D14", "Y-Limit"), rp_lim("lyp", "Y+", 508.0, "D15", "Y-Limit +"),
    rp_lim("lz", "Z−", 534.0, "D18", "Z-Limit"), rp_lim("lzp", "Z+", 560.0, "D19", "Z-Limit +"),
    { "id": "aux2", "label": "AUX-2", "x": 612, "y": 140, "dir": "v", "labelPos": "above", "pinSide": "left", "style": "header", "body": "#1b1b1d",
      "pins": [{ "k": "A9", "label": "A9", "mcu": "A9", "fn": "Reset/Abbruch" }, { "k": "A10", "label": "A10", "mcu": "A10", "fn": "Feed Hold" },
        { "k": "A11", "label": "A11", "mcu": "A11", "fn": "Cycle Start" }, { "k": "A12", "label": "A12", "mcu": "A12", "fn": "Tür" }, { "k": "G", "label": "GND" }] },
    { "id": "a15", "label": "Mega A15", "x": 600, "y": 270, "dir": "v", "labelPos": "above", "pinSide": "left", "style": "pads",
      "pins": [{ "k": "S", "label": "A15", "mcu": "A15", "fn": "Taster" }, { "k": "G", "label": "GND" }] },
    rp_mot("mx", "X", 130.0), rp_mot("my", "Y", 226.0), rp_mot("mz", "Z", 322.0), rp_mot("me0", "E0", 418.0), rp_mot("me1", "E1", 514.0)
  ],
  "deco": [
    { "x": 116, "y": 250, "w": 74, "h": 120, "label": "X", "kind": "driver" }, { "x": 212, "y": 250, "w": 74, "h": 120, "label": "Y", "kind": "driver" },
    { "x": 308, "y": 250, "w": 74, "h": 120, "label": "Z", "kind": "driver" }, { "x": 404, "y": 250, "w": 74, "h": 120, "label": "E0", "kind": "driver" },
    { "x": 500, "y": 250, "w": 74, "h": 120, "label": "E1", "kind": "driver" },
    { "x": 120, "y": 214, "w": 450, "h": 14, "label": "MS1 MS2 MS3", "kind": "text", "size": 9 },
    { "x": 116, "y": 120, "w": 280, "h": 70, "label": "Arduino Mega 2560", "kind": "chip" },
    { "x": 410, "y": 120, "w": 160, "h": 50, "label": "RAMPS 1.4", "kind": "text", "size": 18 },
    { "x": 590, "y": 34, "w": 30, "h": 60, "label": "", "kind": "fuse" }
  ],
  "hookups": {}
})
}

/* Mega + RAMPS mit grbl-Mega-5X – Belegung wie in deren cpu_map.h (RAMPS 1.4) */
fn ramps_hookups() -> Value {
  let mut h = json!({});
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "12 V", "side": "left", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "pwr.+", "color": RED }, { "from": "-", "to": "pwr.-", "color": BLACK }, { "from": "+", "to": "p11.+", "color": RED }, { "from": "-", "to": "p11.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.psu.1" }, { "k": "wr.s.rp.psu" }, { "k": "wr.s.psu.3", "p": { "volt": "12 V" } }],
    "notes": [{ "k": "wr.n.rp.psu" }],
    "pro": [{ "k": "wr.p.vref" }],
    "settings": []
  });
  h["motors"] = json!({
    "comp": "motors",
    "parts": [motor_part("X", "mx", "bottom"), motor_part("Y", "my", "bottom"), motor_part("Z", "mz", "bottom"), motor_part("A", "me0", "bottom")],
    "steps": [{ "k": "wr.s.mot.1" }, { "k": "wr.s.mot.2", "p": { "conns": "X, Y, Z, E0 (A), E1 (B)" } }, { "k": "wr.s.rp.mot" }, { "k": "wr.s.mot.3" }],
    "notes": [{ "k": "wr.n.rp.mot" }],
    "pro": [{ "k": "wr.p.micro" }],
    "settings": ["$100 / $101 / $102 / $103", "$110 / $111 / $112", "$3"]
  });
  h["extdrv"] = json!({ "comp": "extdrv", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.rp.ext" });
  h["limits"] = json!({
    "comp": "limits",
    "parts": [switch_part("X", "lx", "S", "G", "top"), switch_part("Y", "ly", "S", "G", "top"), switch_part("Z", "lz", "S", "G", "top")],
    "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "S", "gnd": "−" } }, { "k": "wr.s.lim.2" }, { "k": "wr.s.lim.3" }],
    "notes": [{ "k": "wr.n.rp.lim" }],
    "pro": [{ "k": "wr.p.nc" }],
    "settings": ["$5", "$21=1", "$22=1", "$23", "$130 / $131 / $132"]
  });
  h["probe"] = json!({
    "comp": "probe",
    "parts": [
      { "id": "probe", "kind": "probe", "name": "", "side": "right", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "a15.S", "color": YEL }, { "from": "G", "to": "a15.G", "color": BLACK }] },
      { "id": "wls", "kind": "wls", "name": "", "side": "right", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "a15.S", "color": ORG }, { "from": "G", "to": "a15.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.probe.1", "p": { "sig": "A15", "gnd": "GND" } }, { "k": "wr.s.probe.2" }, { "k": "wr.s.probe.3" }],
    "notes": [{ "k": "wr.n.rp.probe" }],
    "pro": [{ "k": "wr.p.probe" }],
    "settings": ["$6"]
  });
  h["laser"] = json!({
    "comp": "laser",
    "parts": [
      { "id": "laser", "kind": "laser", "name": "", "side": "top", "pins": ["PWM", "GND", "VCC"],
        "wires": [{ "from": "PWM", "to": "srv2.S", "color": YEL }, { "from": "GND", "to": "srv2.G", "color": BLACK }, { "from": "VCC", "to": "@psu.+", "color": RED }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "top", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "srv2.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.laser.1", "p": { "sig": "Servo D6 S", "gnd": "−", "vcc": "12/24 V" } }, { "k": "wr.s.laser.2" }, { "k": "wr.s.rp.laser" }],
    "notes": [{ "k": "wr.n.rp.laser" }],
    "pro": [{ "k": "wr.p.laser" }],
    "settings": ["$32=1", "$30=1000", "$31=0", "SPINDLE_PWM_ON_D6 (config.h)"]
  });
  h["rotary"] = rotary_a("grbl-Mega-5X", json!(["$103", "$113", "$123"]), "me0", "E0");
  h["spindle"] = json!({
    "comp": "spindle",
    "parts": [{ "id": "spm", "kind": "router", "name": "12 V DC", "side": "left", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "d8.+", "color": RED }, { "from": "-", "to": "d8.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.rp.sp.1" }, { "k": "wr.s.rp.sp.2" }, { "k": "wr.s.sp.2" }],
    "notes": [{ "k": "wr.n.rp.sp" }],
    "pro": [{ "k": "wr.p.vfd" }],
    "settings": ["$32=0", "$30", "$31"]
  });
  h["plasma"] = json!({
    "comp": "plasma",
    "parts": [
      { "id": "relay", "kind": "relay", "name": "", "side": "top", "pins": ["IN", "GND", "VCC"],
        "wires": [{ "from": "IN", "to": "srv4.S", "color": YEL }, { "from": "GND", "to": "srv4.G", "color": BLACK }, { "from": "VCC", "to": "srv4.5V", "color": RED }] },
      { "id": "plasma", "kind": "plasma", "name": "", "side": "top", "outer": true, "pins": ["T1", "T2"],
        "wires": [{ "from": "T1", "to": "@relay.NO", "color": WHT }, { "from": "T2", "to": "@relay.COM", "color": WHT }] }
    ],
    "steps": [{ "k": "wr.s.rp.pl" }, { "k": "wr.s.pl.2" }, { "k": "wr.s.pl.4" }],
    "notes": [{ "k": "wr.n.plasma.hf" }],
    "pro": [{ "k": "wr.p.arcok" }],
    "settings": []
  });
  h["air"] = json!({
    "comp": "air",
    "parts": [{ "id": "pump", "kind": "pump", "name": "12 V", "side": "left", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "d10.+", "color": RED }, { "from": "-", "to": "d10.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.rp.air" }, { "k": "wr.s.air.2" }],
    "notes": [{ "k": "wr.n.rp.air" }], "pro": [], "settings": []
  });
  h["estop"] = json!({
    "comp": "estop",
    "parts": [
      { "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "pwr.-", "color": BLACK }] },
      { "id": "estop", "kind": "estop", "name": "", "side": "left", "pins": ["1", "2"],
        "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "pwr.+", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.estop.1" }, { "k": "wr.s.estop.2" }],
    "notes": [{ "k": "wr.n.rp.estop" }], "pro": [{ "k": "wr.p.estop" }], "settings": []
  });
  h["door"] = json!({
    "comp": "door",
    "parts": [{ "id": "door", "kind": "door", "name": "", "side": "right", "pins": ["NO", "C"], "wires": [{ "from": "NO", "to": "aux2.A12", "color": YEL }, { "from": "C", "to": "aux2.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.door.1", "p": { "sig": "AUX-2 A12", "gnd": "GND" } }],
    "notes": [{ "k": "wr.n.rp.aux" }], "pro": [], "settings": []
  });
  let btn = |id: &str, name: &str, pin: &str| json!({ "id": id, "kind": "pbtn", "name": name, "side": "right", "pins": ["NO", "C"],
    "wires": [{ "from": "NO", "to": format!("aux2.{}", pin), "color": YEL }, { "from": "C", "to": "aux2.G", "color": BLACK }] });
  h["io"] = json!({
    "comp": "io",
    "parts": [btn("abort", "Reset", "A9"), btn("hold", "Hold", "A10"), btn("resume", "Start", "A11")],
    "steps": [{ "k": "wr.s.rp.io" }, { "k": "wr.s.sh.io.2" }, { "k": "wr.s.sh.io.3" }],
    "notes": [{ "k": "wr.n.sh.io" }, { "k": "wr.n.rp.aux" }],
    "pro": [],
    "settings": []
  });
  return h;
}

// =====================================================================
// BTT SKR Pro V1.2 (STM32F407, grblHAL) – Lage nach dem BTT-Pinplan „SKR-PRO-V1.2PIN“: links die gelben Stromklemmen
// (Motor, Board, Heizbett), oben sieben Motorstecker (X Y Z0 Z1 E0 E1 E2) über sechs Treibersockeln, rechts die
// Endschalter (3,3 V / GND / Signal) und EXP1/EXP2, unten HEAT0–2 und FAN0–2.
// =====================================================================
const BT_YEL: &str = "#d9a21b";
const BT_WHITE: &str = "#e8e8e4";

fn bt_mot(id: &str, label: &str, x: f64) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 13, "dir": "h", "labelPos": "above", "body": BT_WHITE, "pinLbl": false,
  "pins": [{ "k": "2B", "label": "2B" }, { "k": "2A", "label": "2A" }, { "k": "1A", "label": "1A" }, { "k": "1B", "label": "1B" }]
})
}

/* Endschalter: 3,3 V / GND / Signal (von oben nach unten) */
fn bt_lim(id: &str, label: &str, x: f64, y: f64, pin: &str, func: &str) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": y, "dir": "v", "labelPos": "below", "pinSide": "left", "body": BT_WHITE, "pinLbl": false,
  "pins": [{ "k": "3V3", "label": "3.3V" }, { "k": "G", "label": "GND" }, { "k": "S", "label": pin, "mcu": pin, "fn": func }]
})
}

/* Ausgang unten (HEATx / FANx): − und + */
fn bt_out(id: &str, label: &str, x: f64, pitch: f64, pin: &str, func: &str) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 388, "dir": "h", "labelPos": "above", "pitch": pitch, "style": "screw", "body": XH_BLACK,
  "pins": [{ "k": "-", "label": "−", "mcu": pin, "fn": func }, { "k": "+", "label": "+" }]
})
}

fn skt_pro() -> Value {
    json!({
  "id": "btt-skr-pro",
  "inputs": "stm33",
  "maker": "BIGTREETECH (BTT)",
  "name": "BTT SKR Pro V1.2",
  "mcu": "STM32F407",
  "fw": "wr.fw.skr",
  "source": "wr.src.skr",
  "volt": "12–24 V",
  "w": 640, "h": 412,
  "pcb": { "fill": "#141619", "edge": "#2d3137" },
  "holes": [{ "x": 18, "y": 18, "r": 11 }, { "x": 622, "y": 18, "r": 11 }, { "x": 18, "y": 394, "r": 11 }, { "x": 622, "y": 394, "r": 11 }],
  "conns": [
    { "id": "mpwr", "label": "MOTOR POWER", "x": 36, "y": 52, "dir": "v", "labelPos": "right", "rot": true, "pitch": 62, "style": "screw", "body": BT_YEL,
      "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−" }] },
    { "id": "pwr", "label": "POWER", "x": 36, "y": 132, "dir": "v", "labelPos": "right", "rot": true, "pitch": 62, "style": "screw", "body": BT_YEL,
      "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−" }] },
    bt_mot("mx", "X", 140.0), bt_mot("my", "Y", 206.0), bt_mot("mz", "Z0", 272.0), bt_mot("mz1", "Z1", 338.0),
    bt_mot("me0", "E0", 404.0), bt_mot("me1", "E1", 466.0), bt_mot("me2", "E2", 528.0),
    bt_lim("le0", "E0", 500.0, 160.0, "PE15", "A-Limit"), bt_lim("le1", "E1", 540.0, 160.0, "PE10", ""), bt_lim("le2", "E2", 580.0, 160.0, "PG5", "B-Limit"),
    bt_lim("lx", "X−", 500.0, 212.0, "PB10", "X-Limit"), bt_lim("ly", "Y−", 540.0, 212.0, "PE12", "Y-Limit"), bt_lim("lz", "Z−", 580.0, 212.0, "PG8", "Z-Limit"),
    { "id": "exp1", "label": "EXP1", "x": 606, "y": 40, "dir": "v", "labelPos": "above", "pinSide": "left", "style": "header", "body": XH_BLACK,
      "pins": [{ "k": "PG4", "label": "PG4", "mcu": "PG4", "fn": "Tür" }, { "k": "PD11", "label": "PD11", "mcu": "PD11", "fn": "Feed Hold" },
        { "k": "PG2", "label": "PG2", "mcu": "PG2", "fn": "Cycle Start" }, { "k": "PG6", "label": "PG6", "mcu": "PG6", "fn": "Reset/Abbruch" }, { "k": "G", "label": "GND" }] },
    { "id": "exp1b", "label": "", "x": 622, "y": 40, "dir": "v", "pinSide": "right", "style": "header", "body": XH_BLACK, "pinLbl": false,
      "pins": [{ "k": "PA8", "label": "PA8", "mcu": "PA8", "fn": "Spindel/Laser PWM (GRBL 1.1)" }, { "k": "PD10", "label": "PD10" }, { "k": "PG3", "label": "PG3" }, { "k": "PG7", "label": "PG7" }, { "k": "5V", "label": "5V" }] },
    { "id": "blt", "label": "BLTouch", "x": 432, "y": 300, "dir": "h", "labelPos": "below", "body": BT_WHITE,
      "pins": [{ "k": "5V", "label": "5V" }, { "k": "S", "label": "PA1", "mcu": "PA1", "fn": "Taster" }, { "k": "G", "label": "GND" }, { "k": "PA2", "label": "PA2" }] },
    bt_out("heat0", "HEAT0", 106.0, 30.0, "PB1", "Kühlung M8"), bt_out("heat1", "HEAT1", 150.0, 30.0, "PD14", "Nebel M7 (Option)"),
    bt_out("heat2", "HEAT2", 194.0, 30.0, "PB0", ""), bt_out("fan0", "FAN0", 240.0, 16.0, "PC8", ""),
    bt_out("fan1", "FAN1", 272.0, 16.0, "PE5", "Spindel ein"), bt_out("fan2", "FAN2", 304.0, 16.0, "PE6", "Spindel-Richtung")
  ],
  "deco": [
    { "x": 30, "y": 216, "w": 12, "h": 160, "label": "", "kind": "fuse" },
    { "x": 130, "y": 26, "w": 60, "h": 122, "label": "X", "kind": "driver" }, { "x": 206, "y": 26, "w": 60, "h": 122, "label": "Y", "kind": "driver" },
    { "x": 282, "y": 26, "w": 60, "h": 122, "label": "Z", "kind": "driver" }, { "x": 358, "y": 26, "w": 60, "h": 122, "label": "E0", "kind": "driver" },
    { "x": 434, "y": 26, "w": 60, "h": 122, "label": "E1", "kind": "driver" }, { "x": 510, "y": 26, "w": 60, "h": 122, "label": "E2", "kind": "driver" },
    { "x": 322, "y": 170, "w": 80, "h": 80, "label": "STM32F407", "kind": "chip" },
    { "x": 420, "y": 170, "w": 50, "h": 110, "label": "SKR-PRO-V1.2", "kind": "text", "size": 12, "rot": true },
    { "x": 340, "y": 360, "w": 52, "h": 52, "label": "USB", "kind": "usb" }, { "x": 482, "y": 336, "w": 72, "h": 70, "label": "TF", "kind": "sd" },
    { "x": 600, "y": 140, "w": 34, "h": 96, "label": "EXP2", "kind": "exp" }
  ],
  "hookups": {}
})
}

/* BTT SKR Pro mit grblHAL – Belegung wie in grblHALs btt_skr_pro_v1_1_map.h */
fn skr_pro_hookups() -> Value {
  let mut h = json!({});
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "pwr.+", "color": RED }, { "from": "-", "to": "pwr.-", "color": BLACK }, { "from": "+", "to": "mpwr.+", "color": RED }, { "from": "-", "to": "mpwr.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.psu.1" }, { "k": "wr.s.skr.psu" }, { "k": "wr.s.psu.3", "p": { "volt": "24 V (12–24 V)" } }],
    "notes": [{ "k": "wr.n.skr.psu" }],
    "pro": [{ "k": "wr.p.vref" }],
    "settings": []
  });
  h["motors"] = json!({
    "comp": "motors",
    "parts": [motor_part("X", "mx", "top"), motor_part("Y", "my", "top"), motor_part("Z", "mz", "top"), motor_part("A", "me0", "top")],
    "steps": [{ "k": "wr.s.mot.1" }, { "k": "wr.s.mot.2", "p": { "conns": "X, Y, Z0 (Z1), E0 (A)" } }, { "k": "wr.s.skr.mot" }, { "k": "wr.s.mot.3" }],
    "notes": [{ "k": "wr.n.skr.mot" }],
    "pro": [{ "k": "wr.p.skr.tmc" }],
    "settings": ["$100 / $101 / $102 / $103", "$110 / $111 / $112", "$3"]
  });
  h["extdrv"] = json!({ "comp": "extdrv", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.skr.ext" });
  h["limits"] = json!({
    "comp": "limits",
    "parts": [switch_part("X", "lx", "S", "G", "right"), switch_part("Y", "ly", "S", "G", "right"), switch_part("Z", "lz", "S", "G", "right")],
    "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "S (PB10 / PE12 / PG8)", "gnd": "GND" } }, { "k": "wr.s.lim.2" }, { "k": "wr.s.lim.3" }],
    "notes": [{ "k": "wr.n.skr.lim" }],
    "pro": [{ "k": "wr.p.nc" }],
    "settings": ["$5", "$21=1", "$22=1", "$23", "$130 / $131 / $132"]
  });
  h["probe"] = json!({
    "comp": "probe",
    "parts": [
      { "id": "probe", "kind": "probe", "name": "", "side": "bottom", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "blt.S", "color": YEL }, { "from": "G", "to": "blt.G", "color": BLACK }] },
      { "id": "wls", "kind": "wls", "name": "", "side": "bottom", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "blt.S", "color": ORG }, { "from": "G", "to": "blt.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.probe.1", "p": { "sig": "BLTouch PA1", "gnd": "GND" } }, { "k": "wr.s.probe.2" }, { "k": "wr.s.probe.3" }],
    "notes": [{ "k": "wr.n.skr.probe" }],
    "pro": [{ "k": "wr.p.probe" }],
    "settings": ["$6"]
  });
  h["laser"] = json!({
    "comp": "laser",
    "parts": [
      { "id": "laser", "kind": "laser", "name": "", "side": "right", "pins": ["PWM", "GND", "VCC"],
        "wires": [{ "from": "PWM", "to": "exp1b.PA8", "color": YEL }, { "from": "GND", "to": "exp1.G", "color": BLACK }, { "from": "VCC", "to": "@psu.+", "color": RED }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "exp1.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.laser.1", "p": { "sig": "EXP1 PA8", "gnd": "EXP1 GND", "vcc": "12/24 V" } }, { "k": "wr.s.laser.2" }, { "k": "wr.s.laser.3" }],
    "notes": [{ "k": "wr.n.skr.laser" }],
    "pro": [{ "k": "wr.p.laser" }],
    "settings": ["$32=1", "$30=1000", "$31=0", "$33 (PWM Hz)"]
  });
  h["rotary"] = rotary_a("grblHAL", json!(["$103", "$113", "$123"]), "me0", "E0");
  h["spindle"] = json!({
    "comp": "spindle",
    "parts": [
      { "id": "relay", "kind": "relay", "name": "24 V", "side": "bottom", "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "fan1.+", "color": RED }, { "from": "-", "to": "fan1.-", "color": BLACK }] },
      { "id": "vfd", "kind": "vfd", "name": "", "side": "right", "pins": ["PWM", "GND"],
        "wires": [{ "from": "PWM", "to": "exp1b.PA8", "color": VIO }, { "from": "GND", "to": "exp1.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.skr.sp.1" }, { "k": "wr.s.skr.sp.2" }, { "k": "wr.s.sp.2" }, { "k": "wr.s.sp.4" }],
    "notes": [{ "k": "wr.n.skr.out" }],
    "pro": [{ "k": "wr.p.vfd" }],
    "settings": ["$32=0", "$30", "$31"]
  });
  h["plasma"] = json!({
    "comp": "plasma",
    "parts": [
      { "id": "relay", "kind": "relay", "name": "24 V", "side": "bottom", "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "fan1.+", "color": RED }, { "from": "-", "to": "fan1.-", "color": BLACK }] },
      { "id": "plasma", "kind": "plasma", "name": "", "side": "bottom", "outer": true, "pins": ["T1", "T2"],
        "wires": [{ "from": "T1", "to": "@relay.NO", "color": WHT }, { "from": "T2", "to": "@relay.COM", "color": WHT }] }
    ],
    "steps": [{ "k": "wr.s.skr.pl" }, { "k": "wr.s.pl.2" }, { "k": "wr.s.pl.4" }],
    "notes": [{ "k": "wr.n.plasma.hf" }, { "k": "wr.n.skr.out" }],
    "pro": [{ "k": "wr.p.arcok" }],
    "settings": []
  });
  h["air"] = json!({
    "comp": "air",
    "parts": [{ "id": "pump", "kind": "pump", "name": "", "side": "bottom", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "heat0.+", "color": RED }, { "from": "-", "to": "heat0.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.skr.air" }, { "k": "wr.s.air.2" }],
    "notes": [{ "k": "wr.n.skr.out" }], "pro": [], "settings": []
  });
  h["estop"] = json!({
    "comp": "estop",
    "parts": [
      { "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "pwr.-", "color": BLACK }, { "from": "-", "to": "mpwr.-", "color": BLACK }] },
      { "id": "estop", "kind": "estop", "name": "", "side": "left", "pins": ["1", "2"],
        "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "pwr.+", "color": RED }, { "from": "2", "to": "mpwr.+", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.estop.1" }, { "k": "wr.s.estop.2" }],
    "notes": [{ "k": "wr.n.skr.estop" }], "pro": [{ "k": "wr.p.estop" }], "settings": []
  });
  h["door"] = json!({
    "comp": "door",
    "parts": [{ "id": "door", "kind": "door", "name": "", "side": "right", "pins": ["NO", "C"], "wires": [{ "from": "NO", "to": "exp1.PG4", "color": YEL }, { "from": "C", "to": "exp1.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.door.1", "p": { "sig": "EXP1 PG4", "gnd": "EXP1 GND" } }],
    "notes": [{ "k": "wr.n.skr.exp1" }], "pro": [], "settings": []
  });
  let btn = |id: &str, name: &str, pin: &str| json!({ "id": id, "kind": "pbtn", "name": name, "side": "right", "pins": ["NO", "C"],
    "wires": [{ "from": "NO", "to": format!("exp1.{}", pin), "color": YEL }, { "from": "C", "to": "exp1.G", "color": BLACK }] });
  h["io"] = json!({
    "comp": "io",
    "parts": [btn("abort", "Reset", "PG6"), btn("hold", "Hold", "PD11"), btn("resume", "Start", "PG2")],
    "steps": [{ "k": "wr.s.skr.io" }, { "k": "wr.s.sh.io.2" }, { "k": "wr.s.sh.io.3" }],
    "notes": [{ "k": "wr.n.skr.exp1" }],
    "pro": [{ "k": "wr.p.skr.estop" }],
    "settings": ["$14"]
  });
  return h;
}

/* 6 Pack mit FluidNC – Belegung wie gezeichnet (Module #1 #2 Eingänge, #3 5V-Ausgang, #4 Relais) */
fn six_pack_hookups() -> Value {
  let mut h = json!({});
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "pwr.+", "color": RED }, { "from": "-", "to": "pwr.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.psu.1" }, { "k": "wr.s.6p.psu" }, { "k": "wr.s.psu.3", "p": { "volt": "24 V (12–36 V)" } }],
    "notes": [{ "k": "wr.n.6p.psu" }],
    "pro": [{ "k": "wr.p.vref" }],
    "settings": []
  });
  let axes = ["X", "Y", "Z", "A", "B", "C"];
  h["motors"] = json!({
    "comp": "motors",
    "parts": list(axes.iter().enumerate().map(|(i, &a)| motor_part(a, &format!("m{}", i + 1), "bottom"))),
    "steps": [{ "k": "wr.s.mot.1" }, { "k": "wr.s.mot.2", "p": { "conns": "1, 2, 3, 4, 5, 6" } }, { "k": "wr.s.6p.mot" }, { "k": "wr.s.mot.3" }],
    "notes": [{ "k": "wr.n.6p.mot" }],
    "pro": [{ "k": "wr.p.6p.micro" }],
    "settings": ["axes/x/motor0/stepstick:", "step_pin: I2SO.2", "direction_pin: I2SO.1", "disable_pin: I2SO.0", "ms3_pin: I2SO.3"]
  });
  h["extdrv"] = json!({ "comp": "extdrv", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.6p.ext" });
  h["limits"] = json!({
    "comp": "limits",
    "parts": [switch_part("X", "i1a", "S", "G", "top"), switch_part("Y", "i1b", "S", "G", "top"), switch_part("Z", "i1c", "S", "G", "top")],
    "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "S", "gnd": "⏚" } }, { "k": "wr.s.lim.2" }, { "k": "wr.s.6p.lim" }],
    "notes": [{ "k": "wr.n.6p.in" }],
    "pro": [{ "k": "wr.p.6p.nc" }],
    "settings": ["x/motor0/limit_neg_pin: gpio.33", "y/motor0/limit_neg_pin: gpio.32", "z/motor0/limit_neg_pin: gpio.35", "hard_limits: true"]
  });
  h["probe"] = json!({
    "comp": "probe",
    "parts": [
      { "id": "probe", "kind": "probe", "name": "", "side": "top", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "i2b.S", "color": YEL }, { "from": "G", "to": "i2b.G", "color": BLACK }] },
      { "id": "wls", "kind": "wls", "name": "", "side": "top", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "i2c.S", "color": ORG }, { "from": "G", "to": "i2c.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.probe.1", "p": { "sig": "#2.2 S (IO25)", "gnd": "⏚" } }, { "k": "wr.s.6p.probe" }, { "k": "wr.s.probe.3" }],
    "notes": [{ "k": "wr.n.6p.gpio2" }],
    "pro": [{ "k": "wr.p.6p.nc" }],
    "settings": ["probe/pin: gpio.25", "probe/toolsetter_pin: gpio.39"]
  });
  h["laser"] = json!({
    "comp": "laser",
    "parts": [
      { "id": "laser", "kind": "laser", "name": "", "side": "top", "pins": ["PWM", "GND", "VCC"],
        "wires": [{ "from": "PWM", "to": "o3.1", "color": YEL }, { "from": "GND", "to": "o3.G", "color": BLACK }, { "from": "VCC", "to": "@psu.+", "color": RED }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "top", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "o3.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.laser.1", "p": { "sig": "#3 · 1 (IO26)", "gnd": "G", "vcc": "12/24 V" } }, { "k": "wr.s.laser.2" }, { "k": "wr.s.6p.laser" }],
    "notes": [{ "k": "wr.n.6p.laser" }],
    "pro": [{ "k": "wr.p.pb.laser" }],
    "settings": ["Laser:", "output_pin: gpio.26", "speed_map: 0=0% 1000=100%", "tool_num: 0"]
  });
  let relay_yaml = json!(["relay:", "output_pin: gpio.14", "speed_map: 0=0.000% 0=100.000% 1=100%"]);
  h["rotary"] = rotary_a("FluidNC", json!(["axes/a/steps_per_mm", "axes/a/motor0/stepstick:", "step_pin: I2SO.13", "direction_pin: I2SO.12", "disable_pin: I2SO.15"]), "m4", "4");
  h["spindle"] = json!({
    "comp": "spindle",
    "parts": [{ "id": "router", "kind": "router", "name": "", "side": "top", "pins": ["L"], "wires": [{ "from": "L", "to": "relay.NO", "color": "#8b5a2b" }] }],
    "steps": [{ "k": "wr.s.6p.sp.1" }, { "k": "wr.s.6p.sp.2" }],
    "notes": [{ "k": "wr.n.6p.mains" }],
    "pro": [{ "k": "wr.p.6p.vfd" }],
    "settings": relay_yaml
  });
  h["modbus"] = json!({
    "comp": "modbus",
    "parts": [],
    "steps": [{ "k": "wr.s.6p.mb" }, { "k": "wr.s.mb.1" }, { "k": "wr.s.mb.2" }, { "k": "wr.s.mb.4" }],
    "notes": [], "pro": [{ "k": "wr.p.mb" }],
    "settings": ["uart1:", "txd_pin: gpio.14", "rxd_pin: gpio.15", "rts_pin: gpio.13", "baud: 9600", "mode: 8N1", "Huanyang:", "uart_num: 1", "modbus_id: 1"]
  });
  h["plasma"] = json!({
    "comp": "plasma",
    "parts": [{ "id": "plasma", "kind": "plasma", "name": "", "side": "top", "pins": ["T1", "T2"],
      "wires": [{ "from": "T1", "to": "relay.NO", "color": WHT }, { "from": "T2", "to": "relay.COM", "color": WHT }] }],
    "steps": [{ "k": "wr.s.6p.pl" }, { "k": "wr.s.pl.2" }, { "k": "wr.s.pl.4" }],
    "notes": [{ "k": "wr.n.plasma.hf" }],
    "pro": [{ "k": "wr.p.arcok" }],
    "settings": relay_yaml
  });
  h["air"] = json!({
    "comp": "air",
    "parts": [{ "id": "ssr", "kind": "relay", "name": "SSR", "side": "top", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "o3.2", "color": GRN }, { "from": "-", "to": "o3.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.6p.air" }, { "k": "wr.s.air.2" }],
    "notes": [{ "k": "wr.n.6p.air" }], "pro": [],
    "settings": ["coolant:", "flood_pin: gpio.4"]
  });
  h["estop"] = json!({
    "comp": "estop",
    "parts": [
      { "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "pwr.-", "color": BLACK }] },
      { "id": "estop", "kind": "estop", "name": "", "side": "right", "pins": ["1", "2"],
        "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "pwr.+", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.estop.1" }, { "k": "wr.s.estop.2" }],
    "notes": [{ "k": "wr.n.6p.estop" }], "pro": [{ "k": "wr.p.estop" }], "settings": []
  });
  h["door"] = json!({
    "comp": "door",
    "parts": [{ "id": "door", "kind": "door", "name": "", "side": "top", "pins": ["NO", "C"], "wires": [{ "from": "NO", "to": "i2d.S", "color": YEL }, { "from": "C", "to": "i2d.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.door.1", "p": { "sig": "#2.4 S (IO36)", "gnd": "⏚" } }],
    "notes": [], "pro": [{ "k": "wr.p.6p.nc" }], "settings": ["control/safety_door_pin: gpio.36"]
  });
  return h;
}

/* Verdrahtung Ruida: externe Treiber (gemeinsame Anode), Endschalter an GND, CO2-Laser-Netzteil an CN5 */
fn ruida_hookups() -> Value {
  let mut h = json!({});
  let drv = |axis: &str, conn: &str| json!({
    "id": format!("drv{}", axis), "kind": "extdrv", "name": axis, "side": "top", "pins": ["PUL+", "PUL−", "DIR+", "DIR−"],
    "wires": [{ "from": "PUL+", "to": format!("{}.5V", conn), "color": RED }, { "from": "PUL−", "to": format!("{}.PUL", conn), "color": YEL },
      { "from": "DIR+", "to": format!("{}.5V", conn), "color": RED }, { "from": "DIR−", "to": format!("{}.DIR", conn), "color": GRN }]
  });
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "cn0.24", "color": RED }, { "from": "-", "to": "cn0.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.rd.psu.1" }, { "k": "wr.s.rd.psu.2" }],
    "notes": [{ "k": "wr.n.rd.psu" }], "pro": [{ "k": "wr.p.rd.psu" }], "settings": []
  });
  h["motors"] = json!({
    "comp": "motors",
    "parts": [drv("X", "axx"), drv("Y", "axy")],
    "steps": list([1, 2, 3, 4].iter().map(|&i| json!({ "k": format!("wr.s.rd.mot.{}", i) }))),
    "notes": [{ "k": "wr.n.rd.mot" }], "pro": [{ "k": "wr.p.rd.mot" }], "settings": []
  });
  h["extdrv"] = json!({
    "comp": "extdrv",
    "parts": [
      with(drv("X", "axx"), json!({ "side": "top" })),
      { "id": "mX", "kind": "motor", "name": "X", "side": "top", "outer": true, "pins": ["1A", "1B", "2A", "2B"],
        "wires": [{ "from": "1A", "to": "@drvX.A+", "color": BLACK }, { "from": "1B", "to": "@drvX.A−", "color": GRN }, { "from": "2A", "to": "@drvX.B+", "color": RED }, { "from": "2B", "to": "@drvX.B−", "color": BLU }] },
      { "id": "psuD", "kind": "psu", "name": "", "side": "top", "outer": true, "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "@drvX.VCC", "color": RED }, { "from": "-", "to": "@drvX.GND", "color": BLACK }] }
    ],
    "steps": list([1, 2, 3, 4].iter().map(|&i| json!({ "k": format!("wr.s.rd.mot.{}", i) }))),
    "notes": [{ "k": "wr.n.rd.mot" }], "pro": [{ "k": "wr.p.rd.mot" }], "settings": []
  });
  h["limits"] = json!({
    "comp": "limits",
    "parts": [switch_part("X", "cn4", "X-", "G", "bottom"), switch_part("Y", "cn4", "Y-", "G", "bottom"), switch_part("Z", "cn3", "Z-", "G", "bottom")],
    "steps": list([1, 2, 3].iter().map(|&i| json!({ "k": format!("wr.s.rd.lim.{}", i) }))),
    "notes": [{ "k": "wr.n.rd.lim" }], "pro": [{ "k": "wr.p.rd.lim" }], "settings": []
  });
  h["laser"] = json!({
    "comp": "laser",
    "parts": [
      { "id": "lpsu", "kind": "lpsu", "name": "", "side": "top", "pins": ["L", "IN", "G"],
        "wires": [{ "from": "L", "to": "cn5.ON", "color": GRN }, { "from": "IN", "to": "cn5.PWM", "color": YEL }, { "from": "G", "to": "cn5.G", "color": BLACK }] },
      { "id": "flow", "kind": "flow", "name": "", "side": "top", "pins": ["NO", "C"],
        "wires": [{ "from": "NO", "to": "cn5.WP", "color": BLU }, { "from": "C", "to": "cn5.G", "color": BLACK }] }
    ],
    "steps": list([1, 2, 3, 4, 5].iter().map(|&i| json!({ "k": format!("wr.s.rd.las.{}", i) }))),
    "notes": [{ "k": "wr.n.rd.laser" }], "pro": [{ "k": "wr.p.rd.laser" }], "settings": []
  });
  // ---- weitere Ein-/Ausgänge (wie im Gesamt-Schaltplan des Handbuchs, Bild 3.3-1) ----
  h["io"] = json!({
    "comp": "io",
    "parts": [
      { "id": "foot", "kind": "foot", "name": "", "side": "bottom", "pins": ["NO", "C"],
        "wires": [{ "from": "NO", "to": "cn2.FS", "color": YEL }, { "from": "C", "to": "cn2.G", "color": BLACK }] },
      { "id": "shot", "kind": "button", "name": "", "side": "bottom", "pins": ["NO", "C"],
        "wires": [{ "from": "NO", "to": "cn2.SH", "color": VIO }, { "from": "C", "to": "cn2.G", "color": BLACK }] },
      { "id": "lamp", "kind": "lamp", "name": "", "side": "bottom", "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "cn1.24", "color": RED }, { "from": "-", "to": "cn1.ST", "color": ORG }] }
    ],
    "steps": list([1, 2, 3].iter().map(|&i| json!({ "k": format!("wr.s.rd.io.{}", i) }))),
    "notes": [{ "k": "wr.n.rd.io" }], "pro": [], "settings": []
  });
  h["air"] = json!({
    "comp": "air",
    "parts": [{ "id": "relay", "kind": "relay", "name": "", "side": "bottom", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "cn1.24", "color": RED }, { "from": "-", "to": "cn1.W", "color": ORG }] },
      { "id": "pump", "kind": "pump", "name": "", "side": "bottom", "outer": true, "pins": ["+", "-"], "wires": [{ "from": "+", "to": "@relay.NO", "color": RED }] }],
    "steps": [{ "k": "wr.s.rd.air.1" }, { "k": "wr.s.rd.air.2" }],
    "notes": [{ "k": "wr.n.rd.air" }], "pro": [], "settings": []
  });
  h["door"] = json!({
    "comp": "door",
    "parts": [{ "id": "door", "kind": "door", "name": "", "side": "bottom", "pins": ["NO", "C"],
      "wires": [{ "from": "NO", "to": "cn2.DR", "color": YEL }, { "from": "C", "to": "cn2.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.rd.door.1" }, { "k": "wr.s.rd.door.2" }],
    "notes": [], "pro": [], "settings": []
  });
  h["estop"] = json!({
    "comp": "estop",
    "parts": [
      { "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "cn0.G", "color": BLACK }] },
      { "id": "estop", "kind": "estop", "name": "", "side": "left", "pins": ["1", "2"],
        "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "cn0.24", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.estop.1" }, { "k": "wr.s.rd.estop.2" }],
    "notes": [{ "k": "wr.n.rd.estop" }], "pro": [{ "k": "wr.p.estop" }], "settings": []
  });
  h["rotary"] = json!({
    "comp": "rotary",
    "parts": [
      drv("U", "axu"),
      { "id": "rot", "kind": "rotary", "name": "", "side": "top", "outer": true, "pins": ["1A", "1B", "2A", "2B"],
        "wires": [{ "from": "1A", "to": "@drvU.A+", "color": BLACK }, { "from": "1B", "to": "@drvU.A−", "color": GRN }, { "from": "2A", "to": "@drvU.B+", "color": RED }, { "from": "2B", "to": "@drvU.B−", "color": BLU }] }
    ],
    "steps": [{ "k": "wr.s.rd.rot.1" }, { "k": "wr.s.rd.rot.2" }],
    "notes": [{ "k": "wr.n.rd.rot" }, { "k": "wr.n.rot.hot" }], "pro": [{ "k": "wr.p.rot" }], "settings": []
  });
  let none = |comp: &str| json!({ "comp": comp, "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.rd" });
  h["probe"] = none("probe"); h["spindle"] = none("spindle"); h["plasma"] = none("plasma");
  return h;
}

// =====================================================================
// Verdrahtung je Board
// =====================================================================

/*
 * PiBot V4.96 Pro mit FluidNC: Pins stehen in der config.yaml – „Einstellungen“ zeigt deshalb YAML-Einträge
 * (Belegung wie in der Test-YAML von PiBot). Die Funktionen teilen sich einige Pins (IO4, IO12, IO14/15, IO26),
 * die Hinweise sagen jeweils, was dann nicht gleichzeitig geht.
 */
fn pibot_hookups() -> Value {
  let mut h = json!({});
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "pwr.+", "color": RED }, { "from": "-", "to": "pwr.-", "color": BLACK }, { "from": "+", "to": "vdrv.+", "color": RED }, { "from": "-", "to": "vdrv.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.psu.1" }, { "k": "wr.s.pb.psu" }, { "k": "wr.s.psu.3", "p": { "volt": "24 V (12–24 V)" } }],
    "notes": [{ "k": "wr.n.pb.psu" }],
    "pro": [{ "k": "wr.p.vref" }],
    "settings": []
  });
  let motors = list(["X", "Y", "Z", "A", "B", "C"].iter().map(|&a| motor_part(a, &format!("m{}", a.to_lowercase()), "bottom")));
  h["motors"] = json!({
    "comp": "motors",
    "parts": motors,
    "steps": [{ "k": "wr.s.mot.1" }, { "k": "wr.s.mot.2", "p": { "conns": "X, Y, Z, A, B, C" } }, { "k": "wr.s.pb.mot.jmp" }, { "k": "wr.s.mot.3" }, { "k": "wr.s.pb.mot.4" }],
    "notes": [{ "k": "wr.n.pb.mot" }],
    "pro": [{ "k": "wr.p.pb.micro" }],
    "settings": ["axes/x/steps_per_mm", "axes/x/motor0/stepstick:", "step_pin: I2SO.2", "direction_pin: I2SO.1", "disable_pin: I2SO.0"]
  });
  // Externer Treiber: dieselbe Klemme wie der Motor, mit Brücken liegen dort EN STP DIR GND
  h["extdrv"] = json!({
    "comp": "extdrv",
    "parts": [
      { "id": "drv", "kind": "extdrv", "name": "X", "side": "bottom", "pins": ["PUL+", "PUL−", "DIR+", "DIR−", "ENA+", "ENA−"],
        "wires": [{ "from": "PUL+", "to": "mx.2A", "color": YEL }, { "from": "PUL−", "to": "mx.1B", "color": BLACK }, { "from": "DIR+", "to": "mx.1A", "color": GRN },
          { "from": "DIR−", "to": "mx.1B", "color": BLACK }, { "from": "ENA+", "to": "mx.2B", "color": VIO }, { "from": "ENA−", "to": "mx.1B", "color": BLACK }] },
      { "id": "mX", "kind": "motor", "name": "X", "side": "left", "outer": true, "pins": ["1A", "1B", "2A", "2B"],
        "wires": [{ "from": "1A", "to": "@drv.A+", "color": BLACK }, { "from": "1B", "to": "@drv.A−", "color": GRN }, { "from": "2A", "to": "@drv.B+", "color": RED }, { "from": "2B", "to": "@drv.B−", "color": BLU }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "left", "outer": true, "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "@drv.VCC", "color": RED }, { "from": "-", "to": "@drv.GND", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.ext.1" }, { "k": "wr.s.pb.ext.2" }, { "k": "wr.s.ext.3" }, { "k": "wr.s.ext.4" }, { "k": "wr.s.pb.ext.5" }, { "k": "wr.s.pb.ext.6" }],
    "notes": [{ "k": "wr.n.pb.ext" }],
    "pro": [{ "k": "wr.p.pb.ext" }],
    "settings": ["axes/x/motor0/standard_stepper:", "step_pin: I2SO.2", "direction_pin: I2SO.1", "disable_pin: I2SO.0", "stepping/pulse_us: 5"]
  });
  h["limits"] = json!({
    "comp": "limits",
    "parts": [switch_part("X", "lx", "S", "G", "right"), switch_part("Y", "ly", "S", "G", "right"), switch_part("Z", "lz", "S", "G", "right")],
    "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "IO33 / IO32 / IO35", "gnd": "GND" } }, { "k": "wr.s.lim.2" }, { "k": "wr.s.pb.lim.3" }],
    "notes": [{ "k": "wr.n.pb.lim" }],
    "pro": [{ "k": "wr.p.pb.nc" }],
    "settings": ["x/motor0/limit_neg_pin: gpio.33:low", "y/motor0/limit_neg_pin: gpio.32:low", "z/motor0/limit_neg_pin: gpio.35:low", "hard_limits: true", "homing/cycle"]
  });
  h["probe"] = json!({
    "comp": "probe",
    "parts": [
      { "id": "probe", "kind": "probe", "name": "", "side": "top", "pins": ["S", "G"],
        "wires": [{ "from": "S", "to": "probe.S", "color": YEL }, { "from": "G", "to": "probe.G", "color": BLACK }] },
      { "id": "wls", "kind": "wls", "name": "", "side": "top", "pins": ["S", "G"],
        "wires": [{ "from": "S", "to": "probe.S2", "color": ORG }, { "from": "G", "to": "probe.G2", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.probe.1", "p": { "sig": "IO2", "gnd": "GND" } }, { "k": "wr.s.pb.probe.2" }, { "k": "wr.s.probe.3" }],
    "notes": [{ "k": "wr.n.pb.probe" }],
    "pro": [{ "k": "wr.p.pb.probe" }],
    "settings": ["probe/pin: gpio.2:pu:low", "probe/toolsetter_pin: gpio.26:low"]
  });
  h["laser"] = json!({
    "comp": "laser",
    "parts": [
      { "id": "laser", "kind": "laser", "name": "", "side": "top", "pins": ["PWM", "GND", "VCC"],
        "wires": [{ "from": "PWM", "to": "out.12", "color": YEL }, { "from": "GND", "to": "gnd.G", "color": BLACK }, { "from": "VCC", "to": "@psu.+", "color": RED }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "top", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "gnd.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.laser.1", "p": { "sig": "Outputs 5V IO12", "gnd": "GND", "vcc": "12/24 V" } }, { "k": "wr.s.laser.2" }, { "k": "wr.s.pb.laser.3" }],
    "notes": [{ "k": "wr.n.pb.laser" }],
    "pro": [{ "k": "wr.p.pb.laser" }],
    "settings": ["Laser:", "output_pin: gpio.12", "speed_map: 0=0% 1000=100%", "tool_num: 0"]
  });
  h["spindle"] = json!({
    "comp": "spindle",
    "parts": [{ "id": "vfd", "kind": "inv", "name": "", "side": "top", "pins": ["FOR", "DCM", "AVI", "ACM"],
      "wires": [{ "from": "FOR", "to": "v10.F", "color": GRN }, { "from": "DCM", "to": "v10.C", "color": BLACK }, { "from": "AVI", "to": "v10.V", "color": VIO }, { "from": "ACM", "to": "v10.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.pb.sp.1" }, { "k": "wr.s.pb.sp.2" }, { "k": "wr.s.pb.sp.3" }, { "k": "wr.s.sp.2" }, { "k": "wr.s.pb.sp.4" }],
    "notes": [{ "k": "wr.n.pb.sp" }],
    "pro": [{ "k": "wr.p.pb.vfd" }],
    "settings": ["10V:", "output_pin: gpio.13", "forward_pin: gpio.14", "reverse_pin: gpio.15", "speed_map: 0=0% 24000=100%"]
  });
  h["plasma"] = json!({
    "comp": "plasma",
    "parts": [{ "id": "plasma", "kind": "plasma", "name": "", "side": "right", "pins": ["T1", "T2"],
      "wires": [{ "from": "T1", "to": "relay.NO", "color": WHT }, { "from": "T2", "to": "relay.COM", "color": WHT }] }],
    "steps": [{ "k": "wr.s.pb.pl.1" }, { "k": "wr.s.pl.2" }, { "k": "wr.s.pl.4" }],
    "notes": [{ "k": "wr.n.plasma.hf" }, { "k": "wr.n.pb.relay" }],
    "pro": [{ "k": "wr.p.arcok" }],
    "settings": ["relay:", "output_pin: gpio.26", "tool_num: 0"]
  });
  h["air"] = json!({
    "comp": "air",
    "parts": [{ "id": "pump", "kind": "pump", "name": "", "side": "right", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "mos.V", "color": RED }, { "from": "-", "to": "mos.4", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.pb.air" }, { "k": "wr.s.air.2" }],
    "notes": [{ "k": "wr.n.pb.air" }], "pro": [], "settings": ["coolant/flood_pin: gpio.4"]
  });
  h["estop"] = json!({
    "comp": "estop",
    "parts": [
      { "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "pwr.-", "color": BLACK }, { "from": "-", "to": "vdrv.-", "color": BLACK }] },
      { "id": "estop", "kind": "estop", "name": "", "side": "right", "pins": ["1", "2"],
        "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "pwr.+", "color": RED }, { "from": "2", "to": "vdrv.+", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.estop.1" }, { "k": "wr.s.estop.2" }],
    "notes": [{ "k": "wr.n.pb.estop" }],
    "pro": [{ "k": "wr.p.estop" }],
    "settings": []
  });
  h["door"] = json!({
    "comp": "door",
    "parts": [{ "id": "door", "kind": "door", "name": "", "side": "top", "pins": ["NO", "C"], "wires": [{ "from": "NO", "to": "probe.S2", "color": YEL }, { "from": "C", "to": "probe.G2", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.door.1", "p": { "sig": "IO26", "gnd": "GND" } }, { "k": "wr.s.pb.door" }],
    "notes": [], "pro": [], "settings": ["control/safety_door_pin: gpio.26:low"]
  });
  h["modbus"] = modbus_hookup(json!([{ "k": "wr.n.pb.mb" }]));
  h["display"] = oled_hookup("25", "27", json!([{ "k": "wr.n.pb.oled" }]));
  h["rotary"] = rotary_a("FluidNC", json!(["axes/a/steps_per_mm", "axes/a/max_rate_mm_per_min", "axes/a/acceleration_mm_per_sec2", "axes/a/motor0/stepstick:"]), "ma", "A");
  return h;
}

/* Umrichter über RS485 (Modbus) – PiBot: Klemme „RS485“ A/B, Pins der UART wie in der YAML-Vorlage von PiBot */
fn modbus_hookup(notes: Value) -> Value {
  return json!({
    "comp": "modbus",
    "parts": [{ "id": "vfd", "kind": "inv", "name": "RS485", "side": "top", "pins": ["RS+", "RS−"],
      "wires": [{ "from": "RS+", "to": "rs485.A", "color": YEL }, { "from": "RS−", "to": "rs485.B", "color": GRN }] }],
    "steps": [{ "k": "wr.s.mb.1" }, { "k": "wr.s.mb.2" }, { "k": "wr.s.mb.3" }, { "k": "wr.s.mb.4" }],
    "notes": notes,
    "pro": [{ "k": "wr.p.mb" }],
    "settings": ["uart1:", "txd_pin / rxd_pin / rts_pin: …", "baud: 9600", "mode: 8N1", "Huanyang:", "uart_num: 1", "modbus_id: 1"]
  });
}

/* OLED (SSD1306, I2C) an der Stiftleiste „OLED“ – FluidNC: Abschnitte i2c0 + oled */
fn oled_hookup(scl: &str, sda: &str, notes: Value) -> Value {
  return json!({
    "comp": "display",
    "parts": [{ "id": "oled", "kind": "lcd", "name": "OLED", "side": "top", "pins": ["GND", "VCC", "SCL", "SDA"],
      "wires": [{ "from": "GND", "to": "oled.G", "color": BLACK }, { "from": "VCC", "to": "oled.3V3", "color": RED }, { "from": "SCL", "to": format!("oled.{}", scl), "color": YEL }, { "from": "SDA", "to": format!("oled.{}", sda), "color": BLU }] }],
    "steps": [{ "k": "wr.s.disp.oled.1", "p": { "scl": format!("IO{}", scl), "sda": format!("IO{}", sda) } }, { "k": "wr.s.disp.oled.2" }],
    "notes": notes,
    "pro": [],
    "settings": ["i2c0:", format!("sda_pin: gpio.{}", sda), format!("scl_pin: gpio.{}", scl), "oled:", "i2c_num: 0", "i2c_address: 60", "width: 128", "height: 64"]
  });
}

/* PiBot V5.88 Ultra mit FluidNC – Belegung wie in der Test-YAML von PiBot (Einstellungen = YAML-Einträge) */
fn pibot_ultra_hookups() -> Value {
  let mut h = json!({});
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "pwr.+", "color": RED }, { "from": "-", "to": "pwr.-", "color": BLACK }, { "from": "+", "to": "vdrv.+", "color": RED }, { "from": "-", "to": "vdrv.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.psu.1" }, { "k": "wr.s.pu.psu" }, { "k": "wr.s.psu.3", "p": { "volt": "24 V (12–24 V)" } }],
    "notes": [{ "k": "wr.n.pu.psu" }],
    "pro": [{ "k": "wr.p.vref" }],
    "settings": []
  });
  let motors = list(["X", "Y", "Z", "A", "B", "C"].iter().map(|&a| motor_part(a, &format!("m{}", a.to_lowercase()), "bottom")));
  h["motors"] = json!({
    "comp": "motors",
    "parts": motors,
    "steps": [{ "k": "wr.s.mot.1" }, { "k": "wr.s.mot.2", "p": { "conns": "X, Y, Z, A, B, C" } }, { "k": "wr.s.pu.mot" }, { "k": "wr.s.mot.3" }, { "k": "wr.s.pb.mot.4" }],
    "notes": [{ "k": "wr.n.pu.mot" }],
    "pro": [{ "k": "wr.p.pu.micro" }],
    "settings": ["axes/x/steps_per_mm", "axes/x/motor0/standard_stepper:", "step_pin: I2SO.2", "direction_pin: I2SO.1", "disable_pin: I2SO.0"]
  });
  h["extdrv"] = json!({
    "comp": "extdrv",
    "parts": [
      { "id": "drv", "kind": "extdrv", "name": "X", "side": "left", "pins": ["PUL+", "PUL−", "DIR+", "DIR−", "ENA+", "ENA−"],
        "wires": [{ "from": "PUL+", "to": "ex.STP", "color": YEL }, { "from": "PUL−", "to": "ex.G", "color": BLACK }, { "from": "DIR+", "to": "ex.DIR", "color": GRN },
          { "from": "DIR−", "to": "ex.G", "color": BLACK }, { "from": "ENA+", "to": "ex.EN", "color": VIO }, { "from": "ENA−", "to": "ex.G", "color": BLACK }] },
      { "id": "mX", "kind": "motor", "name": "X", "side": "left", "outer": true, "pins": ["1A", "1B", "2A", "2B"],
        "wires": [{ "from": "1A", "to": "@drv.A+", "color": BLACK }, { "from": "1B", "to": "@drv.A−", "color": GRN }, { "from": "2A", "to": "@drv.B+", "color": RED }, { "from": "2B", "to": "@drv.B−", "color": BLU }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "left", "outer": true, "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "@drv.VCC", "color": RED }, { "from": "-", "to": "@drv.GND", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.ext.1" }, { "k": "wr.s.pu.ext.2" }, { "k": "wr.s.ext.3" }, { "k": "wr.s.ext.4" }, { "k": "wr.s.pu.ext.5" }, { "k": "wr.s.pu.ext.6" }],
    "notes": [{ "k": "wr.n.pb.ext" }],
    "pro": [{ "k": "wr.p.pu.ext" }],
    "settings": ["axes/x/motor0/standard_stepper:", "step_pin: I2SO.2", "direction_pin: I2SO.1", "disable_pin: I2SO.0", "stepping/pulse_us: 5"]
  });
  h["limits"] = json!({
    "comp": "limits",
    "parts": [switch_part("X", "lx", "S", "G", "right"), switch_part("X+", "lxp", "S", "G", "right"), switch_part("Y", "ly", "S", "G", "right"), switch_part("Y+", "lyp", "S", "G", "right"), switch_part("Z", "lz", "S", "G", "right")],
    "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "IO42 / IO40 / IO38", "gnd": "GND" } }, { "k": "wr.s.lim.2" }, { "k": "wr.s.pu.lim.3" }],
    "notes": [{ "k": "wr.n.pu.lim" }, { "k": "wr.n.pu.lim2" }],
    "pro": [{ "k": "wr.p.pb.nc" }],
    "settings": ["x/motor0/limit_neg_pin: gpio.42:low", "x/motor0/limit_pos_pin: gpio.41:low", "y/motor0/limit_neg_pin: gpio.40:low",
      "y/motor0/limit_pos_pin: gpio.39:low", "z/motor0/limit_neg_pin: gpio.38:low", "hard_limits: true"]
  });
  h["probe"] = json!({
    "comp": "probe",
    "parts": [
      { "id": "probe", "kind": "probe", "name": "", "side": "left", "pins": ["S", "G"],
        "wires": [{ "from": "S", "to": "lp.S", "color": YEL }, { "from": "G", "to": "lp.G", "color": BLACK }] },
      { "id": "wls", "kind": "wls", "name": "", "side": "top", "pins": ["S", "G"],
        "wires": [{ "from": "S", "to": "lts.S", "color": ORG }, { "from": "G", "to": "lts.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.probe.1", "p": { "sig": "Probe IO47", "gnd": "GND" } }, { "k": "wr.s.pu.probe.2" }, { "k": "wr.s.probe.3" }],
    "notes": [{ "k": "wr.n.pu.probe" }],
    "pro": [{ "k": "wr.p.pb.probe" }],
    "settings": ["probe/pin: gpio.47:low", "probe/toolsetter_pin: gpio.3:low"]
  });
  h["laser"] = json!({
    "comp": "laser",
    "parts": [
      { "id": "laser", "kind": "laser", "name": "", "side": "top", "pins": ["PWM", "GND", "VCC"],
        "wires": [{ "from": "PWM", "to": "pwm.46", "color": YEL }, { "from": "GND", "to": "pwm.G", "color": BLACK }, { "from": "VCC", "to": "@psu.+", "color": RED }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "top", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "pwm.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.laser.1", "p": { "sig": "PWM 5V IO46", "gnd": "GND", "vcc": "12/24 V" } }, { "k": "wr.s.laser.2" }, { "k": "wr.s.pu.laser.3" }],
    "notes": [{ "k": "wr.n.pu.laser" }],
    "pro": [{ "k": "wr.p.pb.laser" }],
    "settings": ["Laser:", "output_pin: gpio.46", "speed_map: 0=0% 1000=100%", "tool_num: 1"]
  });
  h["spindle"] = json!({
    "comp": "spindle",
    "parts": [{ "id": "vfd", "kind": "inv", "name": "", "side": "top", "pins": ["REV", "FOR", "DCM", "AVI", "ACM"],
      "wires": [{ "from": "REV", "to": "v10.R", "color": ORG }, { "from": "FOR", "to": "v10.F", "color": GRN }, { "from": "DCM", "to": "v10.C", "color": BLACK },
        { "from": "AVI", "to": "v10.V", "color": VIO }, { "from": "ACM", "to": "v10.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.pu.sp.1" }, { "k": "wr.s.pu.sp.2" }, { "k": "wr.s.pu.sp.3" }, { "k": "wr.s.sp.2" }, { "k": "wr.s.pu.sp.4" }],
    "notes": [{ "k": "wr.n.pu.sp" }],
    "pro": [{ "k": "wr.p.pu.vfd" }],
    "settings": ["10V:", "output_pin: gpio.6", "forward_pin: gpio.7", "reverse_pin: gpio.8", "speed_map: 0=0% 24000=100%"]
  });
  h["plasma"] = json!({
    "comp": "plasma",
    "parts": [
      { "id": "relay", "kind": "relay", "name": "24 V", "side": "right", "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "m4.V", "color": RED }, { "from": "-", "to": "m4.4", "color": BLACK }] },
      { "id": "plasma", "kind": "plasma", "name": "", "side": "right", "outer": true, "pins": ["T1", "T2"],
        "wires": [{ "from": "T1", "to": "@relay.NO", "color": WHT }, { "from": "T2", "to": "@relay.COM", "color": WHT }] }
    ],
    "steps": [{ "k": "wr.s.pu.pl.1" }, { "k": "wr.s.pl.2" }, { "k": "wr.s.pl.4" }],
    "notes": [{ "k": "wr.n.plasma.hf" }, { "k": "wr.n.pu.pl" }],
    "pro": [{ "k": "wr.p.arcok" }],
    "settings": ["relay:", "output_pin: gpio.4", "coolant/mist_pin: NO_PIN"]
  });
  h["air"] = json!({
    "comp": "air",
    "parts": [{ "id": "pump", "kind": "pump", "name": "", "side": "right", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "m5.V", "color": RED }, { "from": "-", "to": "m5.5", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.pu.air" }, { "k": "wr.s.air.2" }],
    "notes": [{ "k": "wr.n.pu.air" }], "pro": [], "settings": ["coolant/flood_pin: gpio.5"]
  });
  h["estop"] = json!({
    "comp": "estop",
    "parts": [
      { "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "pwr.-", "color": BLACK }, { "from": "-", "to": "vdrv.-", "color": BLACK }] },
      { "id": "estop", "kind": "estop", "name": "", "side": "right", "pins": ["1", "2"],
        "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "pwr.+", "color": RED }, { "from": "2", "to": "vdrv.+", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.estop.1" }, { "k": "wr.s.estop.2" }],
    "notes": [{ "k": "wr.n.pb.estop" }],
    "pro": [{ "k": "wr.p.estop" }],
    "settings": []
  });
  h["door"] = json!({
    "comp": "door",
    "parts": [{ "id": "door", "kind": "door", "name": "", "side": "left", "pins": ["NO", "C"], "wires": [{ "from": "NO", "to": "lc.S", "color": YEL }, { "from": "C", "to": "lc.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.door.1", "p": { "sig": "C− IO48", "gnd": "GND" } }, { "k": "wr.s.pu.door" }],
    "notes": [], "pro": [], "settings": ["control/safety_door_pin: gpio.48:low"]
  });
  h["modbus"] = modbus_hookup(json!([{ "k": "wr.n.pu.mb" }]));
  h["display"] = oled_hookup("13", "14", json!([]));
  h["rotary"] = rotary_a("FluidNC", json!(["axes/a/steps_per_mm", "axes/a/max_rate_mm_per_min", "axes/a/acceleration_mm_per_sec2", "axes/a/motor0/standard_stepper:"]), "ma", "A");
  // Zweiter Y-Motor (Y2) am Treiber A, eigener Endschalter an A− (IO37): FluidNC fährt beim Referenzieren jede Seite bis zu
  // ihrem Schalter und richtet so das Portal gerade aus (motor1 unter y, Pins wie A in der Test-YAML von PiBot)
  h["dualY"] = json!({
    "comp": "dualY",
    "parts": [motor_part("Y", "my", "bottom"), motor_part("Y2", "ma", "bottom"), switch_part("Y", "ly", "S", "G", "right"), switch_part("Y2", "la", "S", "G", "right")],
    "steps": [{ "k": "wr.s.y2.mot", "p": { "conn": "A" } }, { "k": "wr.s.y2.lim", "p": { "sig": "A− IO37", "y": "Y− IO40", "gnd": "GND" } },
      { "k": "wr.s.y2.yaml" }, { "k": "wr.s.y2.dir" }, { "k": "wr.s.y2.home" }],
    "notes": [{ "k": "wr.n.y2.rot" }, { "k": "wr.n.pu.lim" }],
    "pro": [{ "k": "wr.p.y2.pull" }],
    "settings": ["axes/a: remove (A pins now drive Y2)", "axes/y/motor0/limit_neg_pin: gpio.40:low", "axes/y/motor1:", "limit_neg_pin: gpio.37:low", "hard_limits: true",
      "pulloff_mm: 1.000", "standard_stepper:", "step_pin: I2SO.13", "direction_pin: I2SO.12", "disable_pin: I2SO.15"]
  });
  // EXTRA IO: IO10 / IO15 als Schaltausgänge (M64/M65 P0/P1 in der Test-YAML) – Relais-Modul
  h["io"] = json!({
    "comp": "io",
    "parts": [{ "id": "relay", "kind": "relay", "name": "IO10", "side": "left", "pins": ["IN", "GND", "VCC"],
      "wires": [{ "from": "IN", "to": "extra.10", "color": YEL }, { "from": "GND", "to": "extra.G", "color": BLACK }, { "from": "VCC", "to": "rs485.5V", "color": RED }] }],
    "steps": [{ "k": "wr.s.pu.io.1" }, { "k": "wr.s.pu.io.2" }, { "k": "wr.s.pu.io.3" }],
    "notes": [{ "k": "wr.n.pu.io" }], "pro": [],
    "settings": ["user_outputs:", "digital0_pin: gpio.10", "digital1_pin: gpio.15", "M64 P0 / M65 P0"]
  });
  return h;
}

// =====================================================================
// BIGTREETECH Rodent V1.0 / V1.1 (ESP32, ships with FluidNC) – drawn landscape like BTT's "Dimensions" picture
// (120 × 66.6 mm, holes 113.3 × 59.6 mm), 640 units = 120 mm. Positions measured from that photo and the pin pictures
// in BTT's manual (chapter 2.2). Pins from the pin pictures, the schematic "Rodent V1.0.2-SCH" and BTT's rodent.yaml.
// Left: power VCC 24–56 V (orange) and three V-MOS outputs (low side MOSFET: P-12 / P-02 / P-04, + is V-MOS).
// Top: V-MOS IN, RS485, SP-PWM (0–10 V), Sp-Direction / Sp-Enable / Sp-Feedback (JST: VCC = 5 V via 100 Ω, GND, signal).
// Middle row: Probe, E1, E0, Z, Y, X (each V / GND / signal, optocoupler inputs). Bottom: motors E, Z, Y.
// Right: OLED and motor X, TF card, USB-C (CH340). Motor pins A1/A2 = coil A, B1/B2 = coil B.
// =====================================================================
const RD_BLACK: &str = "#1b1b1d";
const RD_WHITE: &str = "#e8e8e4";
const RD_ORANGE: &str = "#e0761c";

/* Optocoupler input (JST, middle row): V (jumper block V-Lim or V-Probe) / GND / signal */
fn rd_in(id: &str, label: &str, x: f64, gpio: &str, func: &str, v: &str) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 154, "dir": "h", "labelPos": "above", "body": RD_WHITE,
  "pins": [{ "k": "V", "label": "V", "fn": v }, { "k": "G", "label": "GND" }, { "k": "S", "label": "S", "mcu": gpio, "fn": func }]
})
}

/* Spindle JST on the top edge: VCC (5 V via 100 Ω) / GND / signal (3.3 V from the ESP32 via 100 Ω) */
fn rd_sp(id: &str, label: &str, x: f64, pin: &str, gpio: &str, func: &str) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 22, "dir": "h", "labelPos": "below", "body": RD_WHITE, "pinRot": true,
  "pins": [{ "k": "5V", "label": "VCC" }, { "k": "G", "label": "GND" }, { "k": "S", "label": pin, "mcu": gpio, "fn": func }]
})
}

/* V-MOS output on the left edge: V+ on top, below it the switched minus P-xx (MOSFET) */
fn rd_mos(n: &str, y: f64) -> Value {
    json!({
  "id": format!("mos{}", n), "label": "V-MOS", "x": 16, "y": y, "dir": "v", "labelPos": "left", "rot": true, "pitch": 30, "style": "screw", "body": RD_BLACK, "pinSide": "right",
  "pins": [{ "k": "V", "label": "V+", "fn": "V-MOS +" }, { "k": "S", "label": format!("P-{}", format!("{n:0>2}")), "mcu": format!("GPIO{}", n), "fn": "MOSFET-Ausgang" }]
})
}

/* Motor JST: A2 A1 B2 B1 as printed in BTT's pin picture */
fn rd_mot(axis: &str, x: f64) -> Value {
    json!({
  "id": format!("m{}", axis.to_lowercase()), "label": axis, "x": x, "y": 340, "dir": "h", "labelPos": "above", "body": RD_WHITE,
  "pins": [{ "k": "1B", "label": "A2" }, { "k": "1A", "label": "A1" }, { "k": "2B", "label": "B2" }, { "k": "2A", "label": "B1" }]
})
}

fn rodent() -> Value {
    json!({
  "id": "btt-rodent",
  "inputs": "btt",
  "maker": "BIGTREETECH (BTT)",
  "name": "BIGTREETECH Rodent V1.0 / V1.1",
  "mcu": "ESP32",
  "fw": "wr.fw.rodent",
  "source": "wr.src.rodent",
  "volt": "24–56 V",
  "w": 640, "h": 356,
  "pcb": { "fill": "#111215", "edge": "#2d3137" },
  "holes": [{ "x": 18, "y": 19, "r": 9 }, { "x": 622, "y": 19, "r": 9 }, { "x": 18, "y": 337, "r": 9 }, { "x": 622, "y": 337, "r": 9 }],
  "conns": [
    // left edge: three V-MOS outputs, power at the bottom
    rd_mos("4", 55.0), rd_mos("2", 121.0), rd_mos("12", 186.0),
    { "id": "pwr", "label": "VCC", "x": 16, "y": 257, "dir": "v", "labelPos": "left", "rot": true, "pitch": 44, "style": "screw", "body": RD_ORANGE, "pinSide": "right",
      "pins": [{ "k": "+", "label": "VCC 24-56V" }, { "k": "-", "label": "GND" }] },
    // top edge
    { "id": "vmos", "label": "V-MOS IN", "x": 114, "y": 22, "dir": "h", "labelPos": "below", "pitch": 28, "style": "screw", "body": RD_BLACK, "pinRot": true,
      "pins": [{ "k": "+", "label": "12-36V" }, { "k": "-", "label": "GND" }] },
    { "id": "rs485", "label": "RS485", "x": 181, "y": 22, "dir": "h", "labelPos": "below", "pitch": 28, "style": "screw", "body": RD_BLACK, "pinRot": true,
      "pins": [{ "k": "G", "label": "GND" }, { "k": "B", "label": "485-B" }, { "k": "A", "label": "485-A", "mcu": "GPIO15 / 16 / 14", "fn": "Modbus (VFD)" }] },
    { "id": "pwm", "label": "SP-PWM", "x": 273, "y": 22, "dir": "h", "labelPos": "below", "pitch": 27, "style": "screw", "body": RD_BLACK, "pinRot": true,
      "pins": [{ "k": "G", "label": "GND" }, { "k": "V", "label": "0-10V", "mcu": "GPIO13 (V1.0)", "fn": "0–10 V" }] },
    rd_sp("spdir", "Sp-Dir", 380.0, "P15", "GPIO15", "Spindel-Richtung"),
    rd_sp("spen", "Sp-Enable", 442.0, "P25", "GPIO25", "Spindel ein"),
    rd_sp("spfb", "Sp-FB", 497.0, "P14", "GPIO14", "Spindel-Rückmeldung"),
    // middle row: probe and the five endstop inputs
    rd_in("pr", "Probe 36", 181.0, "GPIO36", "Taster", "V-Probe (5V / 12V / VCC)"),
    rd_in("le1", "E1 37/39", 237.0, "GPIO37 (V1.0) / GPIO39 (V1.1)", "E1-Limit", "V-Lim (5V / 12V / VCC)"),
    rd_in("le0", "E0-MAX 32", 297.0, "GPIO32", "E0-Limit", "V-Lim (5V / 12V / VCC)"),
    rd_in("lz", "Z-MAX 33", 357.0, "GPIO33", "Z-Limit", "V-Lim (5V / 12V / VCC)"),
    rd_in("ly", "Y-MAX 34", 416.0, "GPIO34", "Y-Limit", "V-Lim (5V / 12V / VCC)"),
    rd_in("lx", "X-MAX 35", 476.0, "GPIO35", "X-Limit", "V-Lim (5V / 12V / VCC)"),
    // bottom edge: motors E, Z, Y – right edge: OLED and motor X
    rd_mot("E", 186.0), rd_mot("Z", 258.0), rd_mot("Y", 484.0),
    { "id": "oled", "label": "OLED", "x": 624, "y": 192, "dir": "v", "labelPos": "left", "rot": true, "pinSide": "right", "body": RD_WHITE,
      "pins": [{ "k": "5V", "label": "+5V" }, { "k": "G", "label": "GND" }, { "k": "SCL", "label": "SCL", "mcu": "GPIO26", "fn": "I2C SCL" }, { "k": "SDA", "label": "SDA", "mcu": "GPIO27", "fn": "I2C SDA" }] },
    { "id": "mx", "label": "X", "x": 624, "y": 262, "dir": "v", "labelPos": "left", "rot": true, "pinSide": "right", "body": RD_WHITE,
      "pins": [{ "k": "2A", "label": "B1" }, { "k": "2B", "label": "B2" }, { "k": "1A", "label": "A1" }, { "k": "1B", "label": "A2" }] }
  ],
  "deco": [
    { "x": 176, "y": 184, "w": 362, "h": 124, "label": "TMC2160 ×4", "kind": "chip" },
    { "x": 504, "y": 52, "w": 64, "h": 70, "label": "ESP32", "kind": "esp" },
    { "x": 588, "y": 112, "w": 50, "h": 62, "label": "TF", "kind": "sd" },
    { "x": 598, "y": 34, "w": 42, "h": 46, "label": "USB-C", "kind": "usb" },
    // jumpers: V-Probe and V-Lim (one cap each: +5V / +12V / VCC), NPN (probe pull-up), VUSB (flashing without power)
    { "x": 120, "y": 104, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 3, "rows": 2, "gap": 13 },
    { "x": 108, "y": 128, "w": 50, "h": 10, "label": "V-Probe", "kind": "text", "size": 8 },
    { "x": 202, "y": 62, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 2, "rows": 3, "gap": 13 },
    { "x": 192, "y": 102, "w": 34, "h": 10, "label": "V-Lim", "kind": "text", "size": 8 },
    { "x": 166, "y": 62, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 2, "rows": 1, "gap": 12 },
    { "x": 160, "y": 72, "w": 24, "h": 10, "label": "NPN", "kind": "text", "size": 8 },
    { "x": 606, "y": 92, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 2, "rows": 1, "gap": 12 },
    { "x": 556, "y": 87, "w": 40, "h": 10, "label": "VUSB", "kind": "text", "size": 8, "align": "end" },
    { "x": 322, "y": 50, "w": 18, "h": 18, "label": "", "kind": "button" },
    { "x": 316, "y": 70, "w": 30, "h": 10, "label": "VR", "kind": "text", "size": 8 },
    { "x": 548, "y": 128, "w": 14, "h": 14, "label": "", "kind": "button" },
    { "x": 540, "y": 144, "w": 30, "h": 10, "label": "BOOT", "kind": "text", "size": 7 },
    { "x": 588, "y": 236, "w": 14, "h": 14, "label": "", "kind": "button" },
    { "x": 580, "y": 252, "w": 30, "h": 10, "label": "RES", "kind": "text", "size": 7 },
    { "x": 530, "y": 8, "w": 30, "h": 10, "label": "ANT", "kind": "text", "size": 7 },
    { "x": 250, "y": 92, "w": 230, "h": 20, "label": "BIGTREETECH Rodent", "kind": "text", "size": 14 },
    { "x": 250, "y": 112, "w": 230, "h": 12, "label": "FluidNC · TMC2160 · RS485", "kind": "text", "size": 9 }
  ],
  "hookups": {}
})
}

/* Rodent with FluidNC – pins from BTT's pin pictures, schematic and rodent.yaml ("settings" are YAML entries) */
fn rodent_hookups() -> Value {
  let mut h = json!({});
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "pwr.+", "color": RED }, { "from": "-", "to": "pwr.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.psu.1" }, { "k": "wr.s.rod.psu" }, { "k": "wr.s.psu.3", "p": { "volt": "24–56 V" } }],
    "notes": [{ "k": "wr.n.rod.psu" }, { "k": "wr.n.rod.vusb" }],
    "pro": [],
    "settings": []
  });
  h["motors"] = json!({
    "comp": "motors",
    "parts": [motor_part("X", "mx", "right"), motor_part("Y", "my", "bottom"), motor_part("Z", "mz", "bottom"), with(motor_part("A", "me", "bottom"), json!({ "name": "E (A)" }))],
    "steps": [{ "k": "wr.s.mot.1" }, { "k": "wr.s.rod.mot.2" }, { "k": "wr.s.rod.mot.3" }, { "k": "wr.s.mot.3" }],
    "notes": [{ "k": "wr.n.rod.rsense" }],
    "pro": [],
    "settings": ["axes/x/motor0/tmc_5160:", "cs_pin: gpio.5", "spi_index: 1", "r_sense_ohms: 0.022", "run_amps: 0.5",
      "step_pin: I2SO.2", "direction_pin: I2SO.1", "disable_pin: I2SO.0",
      "y: I2SO.5 / I2SO.4 / I2SO.7 · spi_index: 2", "z: I2SO.10 / I2SO.9 / I2SO.8 · spi_index: 3", "a (E): I2SO.13 / I2SO.12 / I2SO.15 · spi_index: 4",
      "spi: miso gpio.19 · mosi gpio.23 · sck gpio.18", "i2so: bck gpio.22 · data gpio.21 · ws gpio.17"]
  });
  h["extdrv"] = json!({ "comp": "extdrv", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.rod.ext" });
  let sw = |axis: &str, conn: &str| switch_part(axis, conn, "S", "G", "top");
  h["limits"] = json!({
    "comp": "limits",
    "parts": [sw("X", "lx"), sw("Y", "ly"), sw("Z", "lz")],
    "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "S", "gnd": "GND" } }, { "k": "wr.s.rod.lim" }, { "k": "wr.s.lim.2" }],
    "notes": [{ "k": "wr.n.rod.in" }],
    "pro": [{ "k": "wr.p.rod.lim" }],
    "settings": ["x/motor0/limit_pos_pin: gpio.35", "y/motor0/limit_pos_pin: gpio.34", "z/motor0/limit_pos_pin: gpio.33:pu",
      "a/motor0/limit_pos_pin: gpio.32:pu", "E1: gpio.37 (V1.0) / gpio.39 (V1.1)"]
  });
  h["probe"] = json!({
    "comp": "probe",
    "parts": [
      { "id": "probe", "kind": "probe", "name": "", "side": "top", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "pr.S", "color": YEL }, { "from": "G", "to": "pr.G", "color": BLACK }] },
      { "id": "wls", "kind": "wls", "name": "", "side": "top", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "pr.S", "color": ORG }, { "from": "G", "to": "pr.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.probe.1", "p": { "sig": "Probe S", "gnd": "GND" } }, { "k": "wr.s.rod.probe" }, { "k": "wr.s.probe.2" }, { "k": "wr.s.probe.3" }],
    "notes": [{ "k": "wr.n.rod.probe" }],
    "pro": [],
    "settings": ["probe/pin: gpio.36"]
  });
  h["laser"] = json!({ "comp": "laser", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.rod.laser" });
  h["rotary"] = rotary_a("FluidNC", json!(["axes/a/steps_per_mm", "axes/a/motor0/tmc_5160:", "spi_index: 4", "step_pin: I2SO.13", "direction_pin: I2SO.12", "disable_pin: I2SO.15"]), "me", "E");
  h["spindle"] = json!({
    "comp": "spindle",
    "parts": [
      { "id": "relay", "kind": "relay", "name": "", "side": "top", "pins": ["IN", "GND", "VCC"],
        "wires": [{ "from": "IN", "to": "spen.S", "color": GRN }, { "from": "GND", "to": "spen.G", "color": BLACK }, { "from": "VCC", "to": "@psu.+", "color": RED }] },
      { "id": "psu", "kind": "psu", "name": "5 V", "side": "top", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "spen.G", "color": BLACK }] },
      { "id": "vfd", "kind": "inv", "name": "", "side": "top", "pins": ["FOR", "DCM", "AVI", "ACM"],
        "wires": [{ "from": "AVI", "to": "pwm.V", "color": VIO }, { "from": "ACM", "to": "pwm.G", "color": BLACK }, { "from": "FOR", "to": "@relay.NO", "color": WHT }, { "from": "DCM", "to": "@relay.COM", "color": WHT }] }
    ],
    "steps": [{ "k": "wr.s.rod.sp.1" }, { "k": "wr.s.rod.sp.2" }, { "k": "wr.s.rod.sp.3" }, { "k": "wr.s.sp.2" }, { "k": "wr.s.rod.sp.4" }],
    "notes": [{ "k": "wr.n.rod.sp" }, { "k": "wr.n.rod.pwm" }],
    "pro": [{ "k": "wr.p.rod.vfd" }],
    "settings": ["10V:", "output_pin: gpio.13", "enable_pin: gpio.25", "direction_pin: gpio.15", "speed_map: 0=0% 24000=100%"]
  });
  h["modbus"] = json!({
    "comp": "modbus",
    "parts": [{ "id": "vfd", "kind": "inv", "name": "RS485", "side": "top", "pins": ["RS+", "RS−"],
      "wires": [{ "from": "RS+", "to": "rs485.A", "color": YEL }, { "from": "RS−", "to": "rs485.B", "color": GRN }] }],
    "steps": [{ "k": "wr.s.mb.1" }, { "k": "wr.s.mb.2" }, { "k": "wr.s.rod.mb" }, { "k": "wr.s.mb.4" }],
    "notes": [{ "k": "wr.n.rod.mb" }],
    "pro": [{ "k": "wr.p.mb" }],
    "settings": ["uart1:", "txd_pin: gpio.15", "rxd_pin: gpio.16", "rts_pin: gpio.14", "baud: 9600", "mode: 8N1",
      "Huanyang:", "uart_num: 1", "modbus_id: 1", "speed_map: 0=0% 0=25% 6000=25% 24000=100%"]
  });
  // V-MOS needs its own supply (V-MOS IN 12–36 V); the outputs switch the minus side
  let vmos_psu = |side: &str| json!({ "id": "psu", "kind": "psu", "name": "12–24 V", "side": side, "pins": ["+", "-"],
    "wires": [{ "from": "+", "to": "vmos.+", "color": RED }, { "from": "-", "to": "vmos.-", "color": BLACK }] });
  h["plasma"] = json!({
    "comp": "plasma",
    "parts": [
      vmos_psu("left"),
      { "id": "relay", "kind": "relay", "name": "12/24 V", "side": "left", "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "mos4.V", "color": RED }, { "from": "-", "to": "mos4.S", "color": BLACK }] },
      { "id": "plasma", "kind": "plasma", "name": "", "side": "left", "outer": true, "pins": ["T1", "T2"],
        "wires": [{ "from": "T1", "to": "@relay.NO", "color": WHT }, { "from": "T2", "to": "@relay.COM", "color": WHT }] }
    ],
    "steps": [{ "k": "wr.s.rod.pl" }, { "k": "wr.s.pl.2" }, { "k": "wr.s.pl.4" }],
    "notes": [{ "k": "wr.n.plasma.hf" }, { "k": "wr.n.rod.vmos" }],
    "pro": [{ "k": "wr.p.arcok" }],
    "settings": ["relay:", "output_pin: gpio.4", "tool_num: 0"]
  });
  h["air"] = json!({
    "comp": "air",
    "parts": [vmos_psu("left"), { "id": "pump", "kind": "pump", "name": "", "side": "left", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "mos12.V", "color": RED }, { "from": "-", "to": "mos12.S", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.rod.air" }, { "k": "wr.s.air.2" }],
    "notes": [{ "k": "wr.n.rod.vmos" }], "pro": [], "settings": ["coolant:", "flood_pin: gpio.12"]
  });
  h["estop"] = json!({
    "comp": "estop",
    "parts": [
      { "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "pwr.-", "color": BLACK }] },
      { "id": "estop", "kind": "estop", "name": "", "side": "left", "pins": ["1", "2"],
        "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "pwr.+", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.estop.1" }, { "k": "wr.s.estop.2" }],
    "notes": [{ "k": "wr.n.rod.estop" }], "pro": [{ "k": "wr.p.estop" }], "settings": []
  });
  h["door"] = json!({
    "comp": "door",
    "parts": [{ "id": "door", "kind": "door", "name": "", "side": "top", "pins": ["NO", "C"], "wires": [{ "from": "NO", "to": "le1.S", "color": YEL }, { "from": "C", "to": "le1.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.door.1", "p": { "sig": "E1 S", "gnd": "GND" } }, { "k": "wr.s.rod.door" }],
    "notes": [{ "k": "wr.n.rod.in" }], "pro": [{ "k": "wr.p.rod.pol" }],
    "settings": ["control/safety_door_pin: gpio.37 (V1.0)", "control/safety_door_pin: gpio.39 (V1.1)"]
  });
  h["display"] = json!({
    "comp": "display",
    "parts": [{ "id": "oled", "kind": "lcd", "name": "OLED", "side": "right", "pins": ["VCC", "GND", "SCL", "SDA"],
      "wires": [{ "from": "VCC", "to": "oled.5V", "color": RED }, { "from": "GND", "to": "oled.G", "color": BLACK }, { "from": "SCL", "to": "oled.SCL", "color": YEL }, { "from": "SDA", "to": "oled.SDA", "color": BLU }] }],
    "steps": [{ "k": "wr.s.rod.oled" }, { "k": "wr.s.disp.oled.2" }],
    "notes": [], "pro": [],
    "settings": ["i2c0:", "sda_pin: gpio.27", "scl_pin: gpio.26", "oled:", "i2c_num: 0", "i2c_address: 60", "width: 128", "height: 64"]
  });
  return h;
}

// =====================================================================
// Arduino Nano + CNC Shield V4 (GRBL 1.1h) – layout after Keyestudio's KS0152 documentation (pinout picture,
// 72 × 59 mm, 640 units = 72 mm). Keyestudio labels: limits X±=D9, Y±=D10, Z±=D11 (GRBL 0.9 naming!), A0–A3 =
// Abort/Hold/Resume/CoolEn, I2C header GND +5V SDA SCL, DC jack 12 V, STEP D2–D4, DIR D5–D7, EN D8.
// GRBL 1.1h (gnea/grbl cpu_map.h, VARIABLE_SPINDLE on): D11 = spindle/laser PWM, Z limit = D12, D13 = spindle dir,
// A5 = probe (SCL), A4 = mist (SDA), A3 = coolant. The double headers: upper row GND, lower row signals.
// Not documented by Keyestudio: which motor header pins form one coil, the E_STOP header, Mot_VOT_Sel, the Mot_VCC pads.
// =====================================================================
const KY_YEL: &str = "#e5c23a";

fn v4_gnd(id: &str, x: f64, n: f64) -> Value {
    json!({
  "id": id, "label": "", "x": x, "y": 34, "dir": "h", "pitch": 23.5, "style": "header", "body": KY_YEL, "pinLbl": false,
  "pins": list((1..=n as u32).map(|i| json!({ "k": format!("G{i}"), "label": "GND" })))
})
}

fn v4_mot(axis: &str, x: f64) -> Value {
    json!({
  "id": format!("m{}", axis.to_lowercase()), "label": axis, "x": x, "y": 512, "dir": "h", "labelPos": "right", "pitch": 23.5, "style": "header", "body": KY_YEL,
  "pins": [{ "k": "1A", "label": "1" }, { "k": "1B", "label": "2" }, { "k": "2A", "label": "3" }, { "k": "2B", "label": "4" }]
})
}

fn shield_v4() -> Value {
    json!({
  "id": "nano-shield-v4",
  "inputs": "avr5",
  "maker": "Arduino",
  "name": "Arduino Nano + CNC Shield V4",
  "mcu": "ATmega328P",
  "fw": "wr.fw.shield",
  "source": "wr.src.v4",
  "volt": "12 V",
  "w": 640, "h": 531,
  "pcb": { "fill": "#121315", "edge": "#2d3137" },
  "holes": [{ "x": 173, "y": 21, "r": 10 }, { "x": 612, "y": 21, "r": 10 }, { "x": 24, "y": 512, "r": 10 }, { "x": 614, "y": 512, "r": 10 }],
  "conns": [
    { "id": "pwr", "label": "DC 12V", "x": 50, "y": 58, "dir": "h", "labelPos": "below", "pitch": 40, "style": "barrel", "pinLbl": false,
      "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−" }] },
    { "id": "v5", "label": "5V", "x": 236, "y": 34, "dir": "v", "labelPos": "left", "pinSide": "left", "pitch": 24, "style": "header", "body": KY_YEL,
      "pins": [{ "k": "G", "label": "GND" }, { "k": "5V", "label": "5V" }] },
    v4_gnd("ctlg", 305.0, 4.0),
    { "id": "ctl", "label": "", "x": 305, "y": 57, "dir": "h", "labelPos": "above", "pitch": 23.5, "style": "header", "body": KY_YEL, "pinRot": true,
      "pins": [{ "k": "A3", "label": "CoolEn", "mcu": "A3", "fn": "Kühlung M8" }, { "k": "A2", "label": "Resume", "mcu": "A2", "fn": "Cycle Start" },
        { "k": "A1", "label": "Hold", "mcu": "A1", "fn": "Feed Hold" }, { "k": "A0", "label": "Abort", "mcu": "A0", "fn": "Reset/Abbruch" }] },
    v4_gnd("limg", 420.0, 8.0),
    { "id": "lim", "label": "", "x": 420, "y": 57, "dir": "h", "labelPos": "above", "pitch": 23.5, "style": "header", "body": KY_YEL, "pinRot": true,
      "pins": [{ "k": "12", "label": "D12", "mcu": "D12", "fn": "Z-Limit (GRBL 1.1)" }, { "k": "13", "label": "D13", "mcu": "D13", "fn": "Spindel-Richtung" },
        { "k": "XP", "label": "X+", "mcu": "D9", "fn": "X-Limit" }, { "k": "XM", "label": "X−", "mcu": "D9", "fn": "X-Limit" },
        { "k": "YP", "label": "Y+", "mcu": "D10", "fn": "Y-Limit" }, { "k": "YM", "label": "Y−", "mcu": "D10", "fn": "Y-Limit" },
        { "k": "ZP", "label": "Z+", "mcu": "D11", "fn": "Spindel/Laser PWM (GRBL 1.1)" }, { "k": "ZM", "label": "Z−", "mcu": "D11", "fn": "Spindel/Laser PWM (GRBL 1.1)" }] },
    { "id": "i2c", "label": "I2C", "x": 95, "y": 230, "dir": "h", "labelPos": "above", "pitch": 25, "style": "header", "body": KY_YEL, "pinRot": true,
      "pins": [{ "k": "G", "label": "GND" }, { "k": "5V", "label": "+5V" }, { "k": "SDA", "label": "SDA", "mcu": "A4", "fn": "Nebel M7 (Option)" },
        { "k": "SCL", "label": "SCL", "mcu": "A5", "fn": "Taster (Probe)" }] },
    v4_mot("X", 76.0), v4_mot("Y", 282.0), v4_mot("Z", 488.0)
  ],
  "deco": [
    { "x": 210, "y": 124, "w": 390, "h": 160, "label": "Arduino Nano (ATmega328P)", "kind": "chip" },
    { "x": 42, "y": 148, "w": 26, "h": 50, "label": "", "kind": "button" },
    { "x": 26, "y": 200, "w": 56, "h": 10, "label": "RESET", "kind": "text", "size": 7 },
    { "x": 92, "y": 142, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 1, "rows": 2, "gap": 23 },
    { "x": 104, "y": 148, "w": 40, "h": 10, "label": "E_STOP", "kind": "text", "size": 7, "align": "start" },
    { "x": 62, "y": 250, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 1, "rows": 2, "gap": 23 },
    { "x": 14, "y": 290, "w": 96, "h": 10, "label": "Mot_VOT_Sel", "kind": "text", "size": 7, "align": "start" },
    { "x": 95, "y": 300, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 4, "rows": 1, "gap": 25 },
    { "x": 80, "y": 312, "w": 110, "h": 10, "label": "GND 5V TX RX", "kind": "text", "size": 7 },
    { "x": 260, "y": 34, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 1, "rows": 2, "gap": 24 },
    { "x": 236, "y": 82, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 2, "rows": 1, "gap": 24 },
    { "x": 226, "y": 92, "w": 44, "h": 10, "label": "A7  A6", "kind": "text", "size": 7 },
    { "x": 608, "y": 218, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 1, "rows": 2, "gap": 23 },
    { "x": 596, "y": 196, "w": 26, "h": 10, "label": "3V3", "kind": "text", "size": 7 },
    { "x": 8, "y": 330, "w": 194, "h": 140, "label": "X", "kind": "driver" }, { "x": 214, "y": 330, "w": 194, "h": 140, "label": "Y", "kind": "driver" },
    { "x": 432, "y": 330, "w": 194, "h": 140, "label": "Z", "kind": "driver" },
    { "x": 203, "y": 512, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 2, "rows": 1, "gap": 20 },
    { "x": 410, "y": 512, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 2, "rows": 1, "gap": 20 },
    { "x": 190, "y": 484, "w": 60, "h": 10, "label": "Mot_VCC", "kind": "text", "size": 7 },
    { "x": 296, "y": 484, "w": 70, "h": 10, "label": "Max_in 24V", "kind": "text", "size": 7 },
    { "x": 396, "y": 484, "w": 60, "h": 10, "label": "Mot_GND", "kind": "text", "size": 7 },
    { "x": 220, "y": 296, "w": 200, "h": 14, "label": "Control by GRBL", "kind": "text", "size": 10 }
  ],
  "hookups": {}
})
}

/* Nano + CNC Shield V4 with GRBL 1.1h – the double headers: GND row (…g) above the signal row */
fn shield_v4_hookups() -> Value {
  let mut h = json!({});
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "pwr.+", "color": RED }, { "from": "-", "to": "pwr.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.psu.1" }, { "k": "wr.s.v4.psu" }, { "k": "wr.s.psu.3", "p": { "volt": "12 V" } }],
    "notes": [{ "k": "wr.n.v4.psu" }],
    "pro": [{ "k": "wr.p.vref" }],
    "settings": []
  });
  let motors = json!([motor_part("X", "mx", "bottom"), motor_part("Y", "my", "bottom"), motor_part("Z", "mz", "bottom")]);
  h["motors"] = json!({
    "comp": "motors",
    "parts": motors,
    "steps": [{ "k": "wr.s.mot.1" }, { "k": "wr.s.v4.mot" }, { "k": "wr.s.mot.3" }],
    "notes": [{ "k": "wr.n.v4.coil" }],
    "pro": [{ "k": "wr.p.micro" }],
    "settings": ["$100 / $101 / $102", "$110 / $111 / $112"]
  });
  h["extdrv"] = json!({ "comp": "extdrv", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.v4.ext" });
  let sw = |axis: &str, sig: &str, gnd: &str| json!({ "id": format!("sw{}", axis), "kind": "switch", "name": axis, "side": "top", "pins": ["NO", "C"],
    "wires": [{ "from": "NO", "to": format!("lim.{}", sig), "color": YEL }, { "from": "C", "to": format!("limg.{}", gnd), "color": BLACK }] });
  h["limits"] = json!({
    "comp": "limits",
    "parts": [sw("X", "XM", "G4"), sw("Y", "YM", "G6"), sw("Z", "12", "G1")],
    "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "X− / Y− / D12", "gnd": "GND" } }, { "k": "wr.s.v4.lim" }, { "k": "wr.s.lim.2" }],
    "notes": [{ "k": "wr.n.v4.zlim" }],
    "pro": [{ "k": "wr.p.nc" }],
    "settings": ["$5", "$21=1", "$22=1", "$23", "$130 / $131 / $132"]
  });
  h["probe"] = json!({
    "comp": "probe",
    "parts": [
      { "id": "probe", "kind": "probe", "name": "", "side": "left", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "i2c.SCL", "color": YEL }, { "from": "G", "to": "i2c.G", "color": BLACK }] },
      { "id": "wls", "kind": "wls", "name": "", "side": "left", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "i2c.SCL", "color": ORG }, { "from": "G", "to": "i2c.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.probe.1", "p": { "sig": "I2C SCL (A5)", "gnd": "I2C GND" } }, { "k": "wr.s.probe.2" }, { "k": "wr.s.probe.3" }],
    "notes": [{ "k": "wr.n.v4.probe" }],
    "pro": [{ "k": "wr.p.probe" }],
    "settings": ["$6"]
  });
  h["laser"] = json!({
    "comp": "laser",
    "parts": [
      { "id": "laser", "kind": "laser", "name": "", "side": "top", "pins": ["PWM", "GND", "VCC"],
        "wires": [{ "from": "PWM", "to": "lim.ZP", "color": YEL }, { "from": "GND", "to": "limg.G7", "color": BLACK }, { "from": "VCC", "to": "@psu.+", "color": RED }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "top", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "limg.G8", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.laser.1", "p": { "sig": "Z+ (D11)", "gnd": "GND", "vcc": "12/24 V" } }, { "k": "wr.s.laser.2" }, { "k": "wr.s.laser.3" }],
    "notes": [{ "k": "wr.n.v4.laser" }],
    "pro": [{ "k": "wr.p.laser" }],
    "settings": ["$32=1", "$30=1000", "$31=0"]
  });
  h["rotary"] = json!({
    "comp": "rotary",
    "parts": [rotary_part("my", "bottom")],
    "steps": [{ "k": "wr.s.rot.1", "p": { "conn": "Y" } }, { "k": "wr.s.rot.app.y" }, { "k": "wr.s.rot.test.y" }, { "k": "wr.s.rot.back" }],
    "notes": [{ "k": "wr.n.rot.hot" }],
    "pro": [{ "k": "wr.p.rot" }],
    "settings": ["$111", "$121"]
  });
  h["spindle"] = json!({
    "comp": "spindle",
    "parts": [
      { "id": "relay", "kind": "relay", "name": "", "side": "top", "pins": ["IN", "GND", "VCC"],
        "wires": [{ "from": "IN", "to": "lim.ZM", "color": YEL }, { "from": "GND", "to": "limg.G8", "color": BLACK }, { "from": "VCC", "to": "v5.5V", "color": RED }] },
      { "id": "vfd", "kind": "vfd", "name": "", "side": "top", "pins": ["PWM", "GND"],
        "wires": [{ "from": "PWM", "to": "lim.ZP", "color": VIO }, { "from": "GND", "to": "limg.G7", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.sp.1", "p": { "sig": "Z− (D11)", "gnd": "GND", "vcc": "5V" } }, { "k": "wr.s.sp.2" }, { "k": "wr.s.sp.3", "p": { "sig": "Z+ (D11)", "gnd": "GND" } }, { "k": "wr.s.sp.4" }],
    "notes": [{ "k": "wr.n.v4.spindle" }],
    "pro": [{ "k": "wr.p.vfd" }],
    "settings": ["$32=0", "$30", "$31"]
  });
  h["plasma"] = json!({
    "comp": "plasma",
    "parts": [
      { "id": "relay", "kind": "relay", "name": "", "side": "top", "pins": ["IN", "GND", "VCC"],
        "wires": [{ "from": "IN", "to": "lim.ZM", "color": YEL }, { "from": "GND", "to": "limg.G8", "color": BLACK }, { "from": "VCC", "to": "v5.5V", "color": RED }] },
      { "id": "plasma", "kind": "plasma", "name": "", "side": "top", "outer": true, "pins": ["T1", "T2"],
        "wires": [{ "from": "T1", "to": "@relay.NO", "color": WHT }, { "from": "T2", "to": "@relay.COM", "color": WHT }] },
      { "id": "thc", "kind": "thc", "name": "", "side": "top", "pins": ["EN", "GND"],
        "wires": [{ "from": "EN", "to": "ctl.A3", "color": GRN }, { "from": "GND", "to": "ctlg.G1", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.pl.1", "p": { "sig": "Z− (D11)" } }, { "k": "wr.s.pl.2" }, { "k": "wr.s.pl.3", "p": { "thc": "CoolEn (A3)" } }, { "k": "wr.s.pl.4" }],
    "notes": [{ "k": "wr.n.plasma.hf" }],
    "pro": [{ "k": "wr.p.arcok" }],
    "settings": []
  });
  h["air"] = json!({
    "comp": "air",
    "parts": [
      { "id": "relay", "kind": "relay", "name": "", "side": "top", "pins": ["IN", "GND", "VCC"],
        "wires": [{ "from": "IN", "to": "ctl.A3", "color": GRN }, { "from": "GND", "to": "ctlg.G1", "color": BLACK }, { "from": "VCC", "to": "v5.5V", "color": RED }] },
      { "id": "pump", "kind": "pump", "name": "", "side": "top", "outer": true, "pins": ["+", "-"], "wires": [{ "from": "+", "to": "@relay.NO", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.air.1", "p": { "sig": "CoolEn (A3)", "gnd": "GND" } }, { "k": "wr.s.air.2" }],
    "notes": [{ "k": "wr.n.shield.air" }], "pro": [], "settings": []
  });
  h["estop"] = json!({
    "comp": "estop",
    "parts": [
      { "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "pwr.-", "color": BLACK }] },
      { "id": "estop", "kind": "estop", "name": "", "side": "left", "pins": ["1", "2"],
        "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "pwr.+", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.estop.1" }, { "k": "wr.s.estop.2" }],
    "notes": [{ "k": "wr.n.v4.estop" }], "pro": [{ "k": "wr.p.estop" }], "settings": []
  });
  h["door"] = json!({ "comp": "door", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.door.v4" });
  let btn = |id: &str, name: &str, pin: &str, gnd: &str| json!({ "id": id, "kind": "pbtn", "name": name, "side": "top", "pins": ["NO", "C"],
    "wires": [{ "from": "NO", "to": format!("ctl.{}", pin), "color": YEL }, { "from": "C", "to": format!("ctlg.{}", gnd), "color": BLACK }] });
  h["io"] = json!({
    "comp": "io",
    "parts": [btn("abort", "Abort", "A0", "G4"), btn("hold", "Hold", "A1", "G3"), btn("resume", "Resume", "A2", "G2")],
    "steps": [{ "k": "wr.s.v4.io.1" }, { "k": "wr.s.sh.io.2" }, { "k": "wr.s.sh.io.3" }],
    "notes": [{ "k": "wr.n.sh.io" }],
    "pro": [{ "k": "wr.p.sh.io" }],
    "settings": []
  });
  return h;
}

// =====================================================================
// OpenBuilds BlackBox X32 (ESP32, grblHAL) – a closed case, drawn as its two ends like OpenBuilds' "tour" pictures:
// top = USB side (USB, 0-10V trim, AUX1, DOOR, SERVO / RELAY, TOOLHEAD, COOL, FUSE, PSU),
// bottom = motor side (PROBE, Z/Y/X-LIMIT = GND V+ SIG / Z, Y2, Y, X-MOTOR = A+ A− B+ B−).
// Sources: OpenBuilds BlackBox X32 docs (migrated wiki: layout, connect-*, jumper-limitswitchvoltage, firmware, wifi_setup)
// and grblHAL ESP32 "boards/BlackBoxX32_map.h": limits X/Y/Z = GPIO35/34/39, probe GPIO22, door GPIO16, tool PWM GPIO25,
// dir GPIO4, enable GPIO13, coolant GPIO21. Not in the map: servo, relays, 0–10 V. Not tested on a real BlackBox.
// =====================================================================
const BB_TERM: &str = "#2a2c31";

fn bb_in(id: &str, label: &str, x: f64, gpio: &str, func: &str) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 222, "dir": "h", "labelPos": "above", "pitch": 20, "style": "screw", "body": BB_TERM,
  "pins": [{ "k": "G", "label": "GND" }, { "k": "V", "label": "V+", "fn": "Limit V+ (5V / 24V)" }, { "k": "S", "label": "SIG", "mcu": gpio, "fn": func }]
})
}

fn bb_mot(id: &str, label: &str, x: f64) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 288, "dir": "h", "labelPos": "above", "pitch": 22, "style": "screw", "body": BB_TERM,
  "pins": [{ "k": "1A", "label": "A+" }, { "k": "1B", "label": "A−" }, { "k": "2A", "label": "B+" }, { "k": "2B", "label": "B−" }]
})
}

fn bbx32() -> Value {
    json!({
  "id": "openbuilds-bbx32",
  "inputs": "bbx",
  "maker": "OpenBuilds",
  "name": "OpenBuilds BlackBox X32",
  "mcu": "ESP32",
  "fw": "wr.fw.bbx",
  "source": "wr.src.bbx",
  "volt": "24 V",
  "w": 640, "h": 320,
  "pcb": { "fill": "#17181b", "edge": "#3a3d43" },
  "conns": [
    // USB side, upper row
    { "id": "aux", "label": "AUX1", "x": 176, "y": 54, "dir": "h", "labelPos": "above", "pitch": 18, "style": "header", "body": "#1b1b1d",
      "pins": [{ "k": "TX", "label": "TX" }, { "k": "RX", "label": "RX" }, { "k": "G", "label": "GND" }, { "k": "5V", "label": "5V" }] },
    { "id": "door", "label": "DOOR", "x": 290, "y": 54, "dir": "h", "labelPos": "above", "pitch": 22, "style": "screw", "body": BB_TERM,
      "pins": [{ "k": "G", "label": "GND" }, { "k": "S", "label": "SIG", "mcu": "GPIO16", "fn": "Tür" }] },
    { "id": "servo", "label": "SERVO", "x": 370, "y": 54, "dir": "h", "labelPos": "above", "pitch": 18, "style": "header", "body": "#1b1b1d",
      "pins": [{ "k": "G", "label": "GND" }, { "k": "5V", "label": "5V" }, { "k": "S", "label": "SIG" }] },
    // USB side, lower row
    { "id": "relay", "label": "RELAY", "x": 34, "y": 128, "dir": "h", "labelPos": "above", "pitch": 26, "style": "screw", "body": BB_TERM,
      "pins": [{ "k": "COM", "label": "COM" }, { "k": "NO", "label": "NO", "fn": "Spindel ein" }] },
    { "id": "tool", "label": "TOOLHEAD", "x": 116, "y": 128, "dir": "h", "labelPos": "above", "pitch": 26, "style": "screw", "body": BB_TERM,
      "pins": [{ "k": "G", "label": "GND" }, { "k": "PWM", "label": "PWM", "mcu": "GPIO25", "fn": "Laser PWM" },
        { "k": "DIR", "label": "DIR", "mcu": "GPIO4", "fn": "Spindel-Richtung" }, { "k": "V10", "label": "0-10V", "fn": "0–10 V" }] },
    { "id": "cool", "label": "COOL", "x": 240, "y": 128, "dir": "h", "labelPos": "above", "pitch": 26, "style": "screw", "body": BB_TERM,
      "pins": [{ "k": "G", "label": "GND" }, { "k": "V", "label": "24V", "mcu": "GPIO21", "fn": "Kühlung M8" }] },
    { "id": "pwr", "label": "PSU", "x": 470, "y": 128, "dir": "h", "labelPos": "above", "pitch": 32, "style": "screw", "body": BB_TERM,
      "pins": [{ "k": "-", "label": "GND" }, { "k": "+", "label": "24V" }] },
    // motor side
    bb_in("pr", "PROBE", 72.0, "GPIO22", "Taster"), bb_in("lz", "Z-LIMIT", 212.0, "GPIO39", "Z-Limit"),
    bb_in("ly", "Y-LIMIT", 352.0, "GPIO34", "Y-Limit"), bb_in("lx", "X-LIMIT", 492.0, "GPIO35", "X-Limit"),
    bb_mot("mz", "Z-MOTOR", 54.0), bb_mot("my2", "Y2-MOTOR", 194.0), bb_mot("my", "Y-MOTOR", 334.0), bb_mot("mx", "X-MOTOR", 474.0)
  ],
  "deco": [
    { "x": 8, "y": 4, "w": 120, "h": 12, "label": "USB side", "kind": "text", "size": 10, "align": "start" },
    { "x": 20, "y": 30, "w": 52, "h": 46, "label": "USB", "kind": "usb" },
    { "x": 104, "y": 42, "w": 20, "h": 20, "label": "", "kind": "button" },
    { "x": 84, "y": 66, "w": 60, "h": 10, "label": "0-10V FINE TUNE", "kind": "text", "size": 7 },
    { "x": 330, "y": 112, "w": 110, "h": 32, "label": "FUSE", "kind": "chip" },
    { "x": 0, "y": 168, "w": 640, "h": 14, "label": "BlackBox X32 · grblHAL", "kind": "text", "size": 12 },
    { "x": 8, "y": 170, "w": 120, "h": 12, "label": "Motor side", "kind": "text", "size": 10, "align": "start" }
  ],
  "hookups": {}
})
}

/* BlackBox X32 with grblHAL (OpenBuilds firmware) – $ settings as OpenBuilds documents them */
fn bbx32_hookups() -> Value {
  let mut h = json!({});
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "pwr.+", "color": RED }, { "from": "-", "to": "pwr.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.psu.1" }, { "k": "wr.s.bbx.psu" }, { "k": "wr.s.psu.3", "p": { "volt": "24 V" } }],
    "notes": [{ "k": "wr.n.bbx.psu" }],
    "pro": [],
    "settings": []
  });
  h["motors"] = json!({
    "comp": "motors",
    "parts": [motor_part("X", "mx", "bottom"), motor_part("Y", "my", "bottom"), motor_part("Y2", "my2", "bottom"), motor_part("Z", "mz", "bottom")],
    "steps": [{ "k": "wr.s.mot.1" }, { "k": "wr.s.bbx.mot.2" }, { "k": "wr.s.bbx.mot.3" }, { "k": "wr.s.mot.3" }],
    "notes": [{ "k": "wr.n.bbx.mot" }],
    "pro": [],
    "settings": ["$4=1", "$1=255", "$100 / $101 / $102", "$110 / $111 / $112"]
  });
  h["extdrv"] = json!({ "comp": "extdrv", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.bbx.ext" });
  h["limits"] = json!({
    "comp": "limits",
    "parts": [switch_part("X", "lx", "S", "G", "bottom"), switch_part("Y", "ly", "S", "G", "bottom"), switch_part("Z", "lz", "S", "G", "bottom")],
    "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "SIG", "gnd": "GND" } }, { "k": "wr.s.bbx.lim" }, { "k": "wr.s.lim.2" }],
    "notes": [{ "k": "wr.n.bbx.in" }],
    "pro": [{ "k": "wr.p.nc" }],
    "settings": ["$5=7", "$21=1", "$22=1", "$130 / $131 / $132"]
  });
  h["probe"] = json!({
    "comp": "probe",
    "parts": [
      { "id": "probe", "kind": "probe", "name": "", "side": "bottom", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "pr.S", "color": YEL }, { "from": "G", "to": "pr.G", "color": BLACK }] },
      { "id": "wls", "kind": "wls", "name": "", "side": "bottom", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "pr.S", "color": ORG }, { "from": "G", "to": "pr.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.probe.1", "p": { "sig": "PROBE SIG", "gnd": "PROBE GND" } }, { "k": "wr.s.probe.2" }, { "k": "wr.s.probe.3" }],
    "notes": [{ "k": "wr.n.bbx.in" }],
    "pro": [{ "k": "wr.p.probe" }],
    "settings": ["$6=1"]
  });
  h["laser"] = json!({
    "comp": "laser",
    "parts": [
      { "id": "laser", "kind": "laser", "name": "", "side": "top", "pins": ["PWM", "GND", "VCC"],
        "wires": [{ "from": "PWM", "to": "tool.PWM", "color": YEL }, { "from": "GND", "to": "tool.G", "color": BLACK }, { "from": "VCC", "to": "@psu.+", "color": RED }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "top", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "tool.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.laser.1", "p": { "sig": "TOOLHEAD PWM", "gnd": "TOOLHEAD GND", "vcc": "12/24 V" } }, { "k": "wr.s.laser.2" }, { "k": "wr.s.laser.3" }],
    "notes": [{ "k": "wr.n.bbx.laser" }],
    "pro": [{ "k": "wr.p.laser" }],
    "settings": ["$32=1", "$30=1000"]
  });
  h["rotary"] = rotary_a("grblHAL (OpenBuilds: 4 Axes)", json!(["4 Axes firmware (OpenBuilds CONTROL)", "$103 / $113 / $123"]), "my2", "Y2-MOTOR");
  h["spindle"] = json!({
    "comp": "spindle",
    "parts": [{ "id": "vfd", "kind": "inv", "name": "", "side": "top", "pins": ["FOR", "DCM", "AVI", "ACM"],
      "wires": [{ "from": "FOR", "to": "relay.NO", "color": GRN }, { "from": "DCM", "to": "relay.COM", "color": BLACK }, { "from": "AVI", "to": "tool.V10", "color": VIO }, { "from": "ACM", "to": "tool.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.bbx.sp.1" }, { "k": "wr.s.bbx.sp.2" }, { "k": "wr.s.bbx.sp.3" }, { "k": "wr.s.sp.2" }],
    "notes": [{ "k": "wr.n.bbx.sp" }],
    "pro": [],
    "settings": ["$32=0", "$30 / $31"]
  });
  h["plasma"] = json!({
    "comp": "plasma",
    "parts": [{ "id": "plasma", "kind": "plasma", "name": "", "side": "top", "pins": ["T1", "T2"],
      "wires": [{ "from": "T1", "to": "relay.NO", "color": WHT }, { "from": "T2", "to": "relay.COM", "color": WHT }] }],
    "steps": [{ "k": "wr.s.bbx.pl" }, { "k": "wr.s.pl.2" }, { "k": "wr.s.pl.4" }],
    "notes": [{ "k": "wr.n.plasma.hf" }],
    "pro": [{ "k": "wr.p.arcok" }],
    "settings": ["M3 / M5"]
  });
  h["air"] = json!({
    "comp": "air",
    "parts": [{ "id": "pump", "kind": "pump", "name": "", "side": "top", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "cool.V", "color": RED }, { "from": "-", "to": "cool.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.bbx.air" }, { "k": "wr.s.air.2" }],
    "notes": [], "pro": [], "settings": ["M8 / M9"]
  });
  h["estop"] = json!({
    "comp": "estop",
    "parts": [
      { "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "pwr.-", "color": BLACK }] },
      { "id": "estop", "kind": "estop", "name": "", "side": "right", "pins": ["1", "2"],
        "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "pwr.+", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.estop.1" }, { "k": "wr.s.estop.2" }],
    "notes": [{ "k": "wr.n.bbx.estop" }], "pro": [{ "k": "wr.p.estop" }], "settings": []
  });
  h["door"] = json!({
    "comp": "door",
    "parts": [{ "id": "door", "kind": "door", "name": "", "side": "top", "pins": ["NO", "C"], "wires": [{ "from": "NO", "to": "door.S", "color": YEL }, { "from": "C", "to": "door.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.door.1", "p": { "sig": "DOOR SIG", "gnd": "DOOR GND" } }, { "k": "wr.s.bbx.door" }],
    "notes": [], "pro": [],
    "settings": ["Dual-Y with Door Switch firmware", "$41 / $42 / $56–$61 (parking)"]
  });
  return h;
}

// =====================================================================
// OpenBuilds BlackBox 4X (the older BlackBox: ATmega328P with GRBL 1.1, "BlackBox4X v2.x" board) – same case and
// connectors as the X32 (OpenBuilds docs "BlackBox 4X": layout, jumpers, connect-*), so the drawing is reused.
// Signals "straight from Grbl" (OpenBuilds) → GRBL 1.1 pins (gnea/grbl cpu_map.h): PWM D11, DIR D13, coolant A3,
// probe A5, limits X D9 / Y D10 / Z D12. Y2 is a slave driver set to X, Y or Z with jumpers; relay function by jumper
// (M3/M5, M8/M9, off). OpenBuilds' current GRBL files are all "nodoor" – no door input without a custom GRBL.
// =====================================================================
fn bb4x_mcu() -> Value {
    json!({ "tool.PWM": "D11", "tool.DIR": "D13", "cool.V": "A3", "pr.S": "A5", "lz.S": "D12", "ly.S": "D10", "lx.S": "D9" })
}
fn bb4x() -> Value {
    let mut b = with(bbx32(), json!({ "id": "openbuilds-bb4x", "inputs": "bb4x", "name": "OpenBuilds BlackBox 4X", "mcu": "ATmega328P", "fw": "wr.fw.bb4x", "source": "wr.src.bb4x", "hookups": {} }));
    let mcu = bb4x_mcu();
    for c in b["conns"].as_array_mut().into_iter().flatten() {
        let id = txt(c, "id").to_string();
        for p in c["pins"].as_array_mut().into_iter().flatten() {
            let k = txt(p, "k").to_string();
            if let Some(o) = p.as_object_mut() {
                match mcu.get(format!("{id}.{k}")) {
                    Some(m) => o.insert("mcu".into(), m.clone()),
                    None => o.remove("mcu"),
                };
                // door: only with a custom GRBL; relay: function set by jumper – no fixed signal
                if (id == "door" && k == "S") || (id == "relay" && k == "NO") {
                    o.remove("fn");
                }
            }
        }
    }
    for d in b["deco"].as_array_mut().into_iter().flatten() {
        if d["label"] == "BlackBox X32 · grblHAL" {
            d["label"] = json!("BlackBox 4X · GRBL");
        }
    }
    b
}

/* BlackBox 4X with OpenBuilds' GRBL 1.1 files */
fn bb4x_hookups() -> Value {
  let mut h = bbx32_hookups();
  h["motors"] = with(h["motors"].clone(), json!({ "steps": [{ "k": "wr.s.mot.1" }, { "k": "wr.s.bb4x.mot.2" }, { "k": "wr.s.bb4x.mot.3" }, { "k": "wr.s.mot.3" }] }));
  h["extdrv"] = json!({ "comp": "extdrv", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.bb4x.ext" });
  h["limits"] = with(h["limits"].clone(), json!({ "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "SIG", "gnd": "GND" } }, { "k": "wr.s.bb4x.lim" }, { "k": "wr.s.lim.2" }], "notes": [{ "k": "wr.n.bb4x.in" }], "settings": ["$5=0", "$21=1", "$22=1", "$130 / $131 / $132"] }));
  h["probe"] = with(h["probe"].clone(), json!({ "notes": [{ "k": "wr.n.bb4x.in" }], "settings": ["$6"] }));
  h["laser"] = with(h["laser"].clone(), json!({ "steps": cat(vec![json!([h["laser"]["steps"][0], { "k": "wr.s.bb4x.laser" }]), list(items(&h["laser"]["steps"])[1..].iter().cloned())]), "notes": [{ "k": "wr.n.bb4x.laser" }] }));
  h["rotary"] = json!({
    "comp": "rotary",
    "parts": [rotary_part("my", "bottom")],
    "steps": [{ "k": "wr.s.rot.1", "p": { "conn": "Y-MOTOR" } }, { "k": "wr.s.bb4x.rot" }, { "k": "wr.s.rot.app.y" }, { "k": "wr.s.rot.test.y" }, { "k": "wr.s.rot.back" }],
    "notes": [{ "k": "wr.n.rot.hot" }],
    "pro": [{ "k": "wr.p.rot" }],
    "settings": ["$111", "$121"]
  });
  h["spindle"] = with(h["spindle"].clone(), json!({ "steps": [{ "k": "wr.s.bbx.sp.1" }, { "k": "wr.s.bb4x.sp.2" }, { "k": "wr.s.bbx.sp.3" }, { "k": "wr.s.sp.2" }], "notes": [{ "k": "wr.n.bb4x.sp" }] }));
  h["plasma"] = with(h["plasma"].clone(), json!({ "steps": [{ "k": "wr.s.bb4x.pl" }, { "k": "wr.s.pl.2" }, { "k": "wr.s.pl.4" }], "settings": [] }));
  h["estop"] = with(h["estop"].clone(), json!({ "notes": [{ "k": "wr.n.bb4x.estop" }] }));
  h["door"] = json!({ "comp": "door", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.door.bb4x" });
  return h;
}

// =====================================================================
// Sienci SuperLongBoard (SLB, LongMill; STM32F412, grblHAL "sienciHAL") – 210 × 100 mm, 640 units = 210 mm.
// Layout after Sienci's board photo and the SLB-EXT pinout picture (same plugs except the motor outputs);
// pins and settings from Sienci's "SLB Technical Manual" and grblHAL STM32F4xx "boards/longboard32_map.h".
// Top: RS485 (B A 5V GND), SPINDLE (GND PWM DIR EN SPEED, 5 V), LIMITS (VCC X Y1 Y2 Z A GND), FLOOD, SWITCH 1/2,
// AUX POWER 1/2, ADC. Left: LASER (EN PW GND), TLS (+5V TLS GND), POWER IN 24 V. Right: PROBE (GND PROBE),
// E-STOP plug (E-STOP E-STOP VCC ACT1 ACT2 ACT3 GND). Bottom: motor plugs Z, Y2, Y1, X (TMC2660C on the board).
// Not documented by Sienci: coil order of the 4-pin motor plugs. Not tested on a real board.
// =====================================================================
const SL_GRN: &str = "#2f9e57";

fn sl_top(id: &str, label: &str, x: f64, pins: Value, pitch: f64) -> Value {
    json!({
  "id": id, "label": label, "x": x, "y": 22, "dir": "h", "labelPos": "below", "pitch": pitch, "style": "screw", "body": SL_GRN, "pinRot": true, "pins": pins
})
}

fn sl_mot(axis: &str, x: f64) -> Value {
    json!({
  "id": format!("m{}", axis.to_lowercase()), "label": axis, "x": x, "y": 290, "dir": "h", "labelPos": "above", "pitch": 15.5, "style": "screw", "body": SL_GRN,
  "pins": [{ "k": "1A", "label": "1" }, { "k": "1B", "label": "2" }, { "k": "2A", "label": "3" }, { "k": "2B", "label": "4" }]
})
}

fn slb() -> Value {
    json!({
  "id": "sienci-slb",
  "inputs": "slb",
  "maker": "Sienci Labs",
  "name": "Sienci SuperLongBoard",
  "mcu": "STM32F412",
  "fw": "wr.fw.slb",
  "source": "wr.src.slb",
  "volt": "24 V",
  "w": 640, "h": 305,
  "pcb": { "fill": "#15171a", "edge": "#2d3137" },
  "holes": [{ "x": 94, "y": 49, "r": 8 }, { "x": 563, "y": 32, "r": 8 }, { "x": 593, "y": 198, "r": 8 }, { "x": 80, "y": 290, "r": 8 }],
  "conns": [
    sl_top("mb", "RS485", 50.0, json!([{ "k": "B", "label": "B" }, { "k": "A", "label": "A", "mcu": "PD5 / PD6 / PB0", "fn": "Modbus (VFD)" }, { "k": "5V", "label": "5V" }, { "k": "G", "label": "GND" }]), 12.0),
    sl_top("sp", "SPINDLE", 124.0, json!([{ "k": "G", "label": "GND" }, { "k": "PWM", "label": "PWM", "mcu": "PA8", "fn": "Spindel PWM" },
      { "k": "DIR", "label": "DIR", "mcu": "PB1", "fn": "Spindel-Richtung" }, { "k": "EN", "label": "EN", "mcu": "PE13", "fn": "Spindel ein" }, { "k": "SPD", "label": "SPEED", "mcu": "PB8" }]), 12.0),
    sl_top("lim", "LIMITS", 188.0, json!([{ "k": "5V", "label": "VCC" }, { "k": "X", "label": "X", "mcu": "PB5", "fn": "X-Limit" }, { "k": "Y1", "label": "Y1", "mcu": "PB9", "fn": "Y-Limit" },
      { "k": "Y2", "label": "Y2" }, { "k": "Z", "label": "Z", "mcu": "PC13", "fn": "Z-Limit" }, { "k": "A", "label": "A", "mcu": "PE6", "fn": "A-Limit" }, { "k": "G", "label": "GND" }]), 12.0),
    sl_top("flood", "FLOOD", 272.0, json!([{ "k": "+", "label": "+", "mcu": "PB14", "fn": "Kühlung M8" }, { "k": "G", "label": "GND" }]), 12.0),
    sl_top("sw1", "SWT1", 310.0, json!([{ "k": "IN", "label": "IN" }, { "k": "OUT", "label": "OUT" }]), 12.0),
    sl_top("sw2", "SWT2", 348.0, json!([{ "k": "IN", "label": "IN" }, { "k": "OUT", "label": "OUT" }]), 12.0),
    sl_top("pw1", "PWR1", 386.0, json!([{ "k": "+", "label": "+24V" }, { "k": "G", "label": "SW GND" }]), 12.0),
    sl_top("pw2", "PWR2", 424.0, json!([{ "k": "+", "label": "+24V" }, { "k": "G", "label": "SW GND" }]), 12.0),
    // left edge
    { "id": "las", "label": "LASER", "x": 12, "y": 120, "dir": "v", "labelPos": "left", "rot": true, "pinSide": "right", "style": "screw", "body": SL_GRN,
      "pins": [{ "k": "EN", "label": "EN", "mcu": "PC12" }, { "k": "PW", "label": "PW", "mcu": "PC6", "fn": "Laser PWM" }, { "k": "G", "label": "GND" }] },
    { "id": "tls", "label": "TLS", "x": 12, "y": 164, "dir": "v", "labelPos": "left", "rot": true, "pinSide": "right", "style": "screw", "body": SL_GRN,
      "pins": [{ "k": "5V", "label": "+5V" }, { "k": "S", "label": "TLS", "mcu": "PC15", "fn": "TLS" }, { "k": "G", "label": "GND" }] },
    { "id": "pwr", "label": "24VDC", "x": 12, "y": 216, "dir": "v", "labelPos": "left", "rot": true, "pinSide": "right", "pitch": 20, "style": "screw", "body": SL_GRN,
      "pins": [{ "k": "+", "label": "+24V" }, { "k": "-", "label": "GND" }] },
    // right edge
    { "id": "probe", "label": "PROBE", "x": 626, "y": 172, "dir": "v", "labelPos": "left", "rot": true, "pinSide": "right", "style": "screw", "body": SL_GRN,
      "pins": [{ "k": "G", "label": "GND" }, { "k": "S", "label": "PROBE", "mcu": "PC4", "fn": "Taster" }] },
    { "id": "es", "label": "E-STOP", "x": 626, "y": 218, "dir": "v", "labelPos": "left", "rot": true, "pinSide": "right", "pitch": 12, "style": "screw", "body": SL_GRN,
      "pins": [{ "k": "E1", "label": "E-STOP" }, { "k": "E2", "label": "E-STOP", "mcu": "PB12" }, { "k": "V", "label": "VCC" },
        { "k": "A1", "label": "ACT1", "mcu": "PE1" }, { "k": "A2", "label": "ACT2", "mcu": "PE0" }, { "k": "A3", "label": "ACT3", "mcu": "PC11" }, { "k": "G", "label": "GND" }] },
    // A axis: 2×4 header for an external driver (Sienci: step/dir/enable/alarm), limit JST next to it
    { "id": "ax", "label": "A AXIS", "x": 136, "y": 124, "dir": "h", "labelPos": "above", "style": "header", "body": "#1b1b1d", "pinLbl": false,
      "pins": [{ "k": "IDC", "label": "2×4", "mcu": "STEP PE5 · DIR PE10" }] },
    sl_mot("Z", 107.0), sl_mot("Y2", 202.0), sl_mot("Y1", 296.0), sl_mot("X", 392.0)
  ],
  "deco": [
    { "x": 0, "y": 8, "w": 30, "h": 46, "label": "RJ25", "kind": "rj" },
    { "x": 456, "y": 34, "w": 30, "h": 10, "label": "ADC", "kind": "text", "size": 7 },
    { "x": 462, "y": 22, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 2, "rows": 1, "gap": 12 },
    { "x": 4, "y": 62, "w": 18, "h": 40, "label": "", "kind": "button" },
    { "x": 24, "y": 76, "w": 40, "h": 10, "label": "ON/OFF", "kind": "text", "size": 7, "align": "start" },
    { "x": 0, "y": 252, "w": 40, "h": 48, "label": "ETH", "kind": "usb" },
    { "x": 606, "y": 12, "w": 34, "h": 40, "label": "USB-C", "kind": "usb" },
    { "x": 606, "y": 64, "w": 34, "h": 38, "label": "PENDANT", "kind": "rj" },
    { "x": 578, "y": 110, "w": 44, "h": 44, "label": "SD", "kind": "sd" },
    { "x": 455, "y": 41, "w": 60, "h": 60, "label": "STM32F412", "kind": "chip" },
    { "x": 126, "y": 116, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 2, "rows": 4, "gap": 8 },
    { "x": 200, "y": 112, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 1, "rows": 4, "gap": 10 },
    { "x": 206, "y": 100, "w": 30, "h": 10, "label": "DOOR", "kind": "text", "size": 7, "align": "start" },
    { "x": 116, "y": 210, "w": 60, "h": 46, "label": "TMC2660C", "kind": "chip" }, { "x": 210, "y": 210, "w": 60, "h": 46, "label": "TMC2660C", "kind": "chip" },
    { "x": 304, "y": 210, "w": 60, "h": 46, "label": "TMC2660C", "kind": "chip" }, { "x": 400, "y": 210, "w": 60, "h": 46, "label": "TMC2660C", "kind": "chip" },
    { "x": 182, "y": 182, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 1, "rows": 4, "gap": 8 }, { "x": 276, "y": 182, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 1, "rows": 4, "gap": 8 },
    { "x": 370, "y": 182, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 1, "rows": 4, "gap": 8 }, { "x": 466, "y": 182, "w": 0, "h": 0, "label": "", "kind": "pins", "cols": 1, "rows": 4, "gap": 8 },
    { "x": 470, "y": 166, "w": 80, "h": 10, "label": "LIM: VCC GND – SIG", "kind": "text", "size": 7, "align": "start" },
    { "x": 480, "y": 250, "w": 90, "h": 30, "label": "SUPER LONG BOARD", "kind": "text", "size": 10 },
    { "x": 540, "y": 270, "w": 50, "h": 30, "label": "LED PWR", "kind": "text", "size": 7 }
  ],
  "hookups": {}
})
}

/* SuperLongBoard with Sienci's grblHAL – plugs and settings as in Sienci's technical manual */
fn slb_hookups() -> Value {
  let mut h = json!({});
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "pwr.+", "color": RED }, { "from": "-", "to": "pwr.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.psu.1" }, { "k": "wr.s.slb.psu" }, { "k": "wr.s.psu.3", "p": { "volt": "24 V" } }],
    "notes": [], "pro": [], "settings": []
  });
  h["motors"] = json!({
    "comp": "motors",
    "parts": [motor_part("X", "mx", "bottom"), motor_part("Y1", "my1", "bottom"), motor_part("Y2", "my2", "bottom"), motor_part("Z", "mz", "bottom")],
    "steps": [{ "k": "wr.s.mot.1" }, { "k": "wr.s.slb.mot" }, { "k": "wr.s.mot.3" }],
    "notes": [{ "k": "wr.n.slb.coil" }],
    "pro": [],
    "settings": ["$150–$153 (microsteps, 32)", "$37 / $210–$212 (hold current)", "$100 / $101 / $102"]
  });
  h["extdrv"] = json!({ "comp": "extdrv", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.slb.ext" });
  let sw = |axis: &str, pin: &str| json!({ "id": format!("sw{}", axis), "kind": "switch", "name": axis, "side": "top", "pins": ["NO", "C"],
    "wires": [{ "from": "NO", "to": format!("lim.{}", pin), "color": YEL }, { "from": "C", "to": "lim.G", "color": BLACK }] });
  h["limits"] = json!({
    "comp": "limits",
    "parts": [sw("X", "X"), sw("Y", "Y1"), sw("Z", "Z")],
    "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "X / Y1 / Z", "gnd": "GND" } }, { "k": "wr.s.slb.lim" }, { "k": "wr.s.lim.2" }],
    "notes": [{ "k": "wr.n.slb.in" }],
    "pro": [{ "k": "wr.p.nc" }],
    "settings": ["$5", "$21", "$22", "$130 / $131 / $132"]
  });
  h["probe"] = json!({
    "comp": "probe",
    "parts": [
      { "id": "probe", "kind": "probe", "name": "", "side": "right", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "probe.S", "color": YEL }, { "from": "G", "to": "probe.G", "color": BLACK }] },
      { "id": "wls", "kind": "wls", "name": "", "side": "left", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "tls.S", "color": ORG }, { "from": "G", "to": "tls.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.probe.1", "p": { "sig": "PROBE", "gnd": "GND" } }, { "k": "wr.s.slb.tls" }, { "k": "wr.s.probe.3" }],
    "notes": [], "pro": [{ "k": "wr.p.probe" }],
    "settings": ["$6", "$668 (TLS, older firmware)"]
  });
  h["laser"] = json!({
    "comp": "laser",
    "parts": [
      { "id": "laser", "kind": "laser", "name": "", "side": "left", "pins": ["PWM", "GND", "VCC"],
        "wires": [{ "from": "PWM", "to": "las.PW", "color": YEL }, { "from": "GND", "to": "las.G", "color": BLACK }, { "from": "VCC", "to": "@psu.+", "color": RED }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "las.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.laser.1", "p": { "sig": "LASER PW", "gnd": "LASER GND", "vcc": "12/24 V" } }, { "k": "wr.s.slb.laser" }, { "k": "wr.s.laser.2" }],
    "notes": [], "pro": [],
    "settings": ["$709 (PWM2 options, 19)", "$730 / $731 (max / min power)", "$733 (PWM frequency)", "$741 / $742 (laser offset)"]
  });
  h["rotary"] = json!({
    "comp": "rotary",
    "parts": [
      { "id": "drv", "kind": "extdrv", "name": "A", "side": "top", "pins": ["IDC"], "wires": [{ "from": "IDC", "to": "ax.IDC", "color": WHT }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "top", "outer": true, "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "@drv.VCC", "color": RED }, { "from": "-", "to": "@drv.GND", "color": BLACK }] },
      { "id": "rot", "kind": "rotary", "name": "", "side": "top", "outer": true, "pins": ["1A", "1B", "2A", "2B"],
        "wires": [{ "from": "1A", "to": "@drv.A+", "color": BLACK }, { "from": "1B", "to": "@drv.A−", "color": GRN }, { "from": "2A", "to": "@drv.B+", "color": RED }, { "from": "2B", "to": "@drv.B−", "color": BLU }] }
    ],
    "steps": [{ "k": "wr.s.slb.rot.1" }, { "k": "wr.s.slb.rot.2" }],
    "notes": [{ "k": "wr.n.rot.hot" }], "pro": [{ "k": "wr.p.rot" }],
    "settings": ["$103 / $113 / $123"]
  });
  h["spindle"] = json!({
    "comp": "spindle",
    "parts": [{ "id": "vfd", "kind": "inv", "name": "", "side": "top", "pins": ["VI", "ACM"],
      "wires": [{ "from": "VI", "to": "sp.PWM", "color": VIO }, { "from": "ACM", "to": "sp.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.slb.sp.1" }, { "k": "wr.s.slb.sp.2" }, { "k": "wr.s.sp.2" }],
    "notes": [{ "k": "wr.n.slb.sp" }], "pro": [],
    "settings": ["$9", "$16", "$30=24000", "$31=7500", "$33=1000"]
  });
  h["modbus"] = json!({
    "comp": "modbus",
    "parts": [{ "id": "vfd", "kind": "inv", "name": "RS485", "side": "top", "pins": ["RS+", "RS−"],
      "wires": [{ "from": "RS+", "to": "mb.A", "color": YEL }, { "from": "RS−", "to": "mb.B", "color": GRN }] }],
    "steps": [{ "k": "wr.s.mb.1" }, { "k": "wr.s.mb.2" }, { "k": "wr.s.slb.mb" }, { "k": "wr.s.mb.4" }],
    "notes": [], "pro": [],
    "settings": ["$511 = Huanyang v1", "$477 = VFD address"]
  });
  h["plasma"] = json!({ "comp": "plasma", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.slb.pl" });
  h["air"] = json!({
    "comp": "air",
    "parts": [{ "id": "relay", "kind": "relay", "name": "IoT", "side": "top", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "flood.+", "color": GRN }, { "from": "-", "to": "flood.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.slb.air" }, { "k": "wr.s.air.2" }],
    "notes": [], "pro": [], "settings": ["M8 / M9"]
  });
  h["estop"] = json!({
    "comp": "estop",
    "parts": [{ "id": "estop", "kind": "estop", "name": "", "side": "right", "pins": ["1", "2"],
      "wires": [{ "from": "1", "to": "es.E1", "color": RED }, { "from": "2", "to": "es.E2", "color": RED }] }],
    "steps": [{ "k": "wr.s.slb.estop.1" }, { "k": "wr.s.slb.estop.2" }],
    "notes": [], "pro": [{ "k": "wr.p.estop" }], "settings": []
  });
  h["door"] = json!({ "comp": "door", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.door.slb" });
  let act = |n: &str| json!({ "id": format!("act{}", n), "kind": "pbtn", "name": format!("ACT{}", n), "side": "right", "pins": ["NO", "C"],
    "wires": [{ "from": "NO", "to": format!("es.A{}", n), "color": YEL }, { "from": "C", "to": "es.G", "color": BLACK }] });
  h["io"] = json!({
    "comp": "io",
    "parts": [act("1"), act("2"), act("3")],
    "steps": [{ "k": "wr.s.slb.io" }],
    "notes": [], "pro": [], "settings": []
  });
  return h;
}

// Ruida RDC6442G / RDC6442S: Ruida's "RDV6442G Control System manual V1.3" shows the same RDC644XG-A mainboard and the
// same pin tables as the RDC6445G – so the drawing and wiring are shared (hookups by maker "Ruida").
fn ruida6442() -> Value {
    with(ruida6445(), json!({ "id": "ruida-rdc6442g", "name": "Ruida RDC6442G / RDC6442S", "source": "wr.src.rd6442", "hookups": {} }))
}

// 6 Pack Integrated ESP32 (FluidNC wiki "6 Pack Integrated ESP32"): the same sockets, terminals and GPIO/I2SO pins as the
// original 6-Pack; the ESP32-WROOM-32E/32U, USB-C (CP2102, powered from the main supply), SD card and BOOT/RESET are on the
// board (drawn simplified). Power 12–40 V.
fn six_pack_int() -> Value {
    with(six_pack(), json!({ "id": "6pack-int", "name": "6 Pack Integrated ESP32", "mcu": "ESP32-WROOM-32E / 32U", "fw": "wr.fw.6pi", "source": "wr.src.6pi", "volt": "12–40 V", "deco": cat(vec![list(items(&six_pack()["deco"]).iter().filter(|d| d["kind"] != "esp" && d["kind"] != "usb").cloned()), json!([{ "x": 70, "y": 226, "w": 120, "h": 140, "label": "ESP32", "kind": "esp" }, { "x": 14, "y": 250, "w": 40, "h": 44, "label": "USB-C", "kind": "usb" }, { "x": 206, "y": 230, "w": 60, "h": 70, "label": "SD", "kind": "sd" }, { "x": 214, "y": 320, "w": 16, "h": 16, "label": "", "kind": "button" }, { "x": 246, "y": 320, "w": 16, "h": 16, "label": "", "kind": "button" }, { "x": 200, "y": 340, "w": 40, "h": 10, "label": "BOOT", "kind": "text", "size": 7 }, { "x": 236, "y": 340, "w": 40, "h": 10, "label": "RESET", "kind": "text", "size": 7 }])]), "hookups": {} }))
}

// =====================================================================
// Jackpot3 CNC Controller (V1 Engineering, FluidNC, 100 × 80 mm) – layout after V1E's labelled photo (docs.v1e.com/
// electronics/jackpot3), pins from V1E's FluidNC_Configs (JP3_MPCNC / JP3_LR config.yaml). Top: six TMC2226 headers
// C B A Z Y X; left: power 9–24 V; middle: module socket (gpio.12/15/13/14, 5V, VMot, Gnd); right: outputs 2/0/27/26,
// each with a 24 V (VMot) and a 5 V terminal; bottom right: inputs 36 39 34 35 32 33 25. NOT confirmed by V1E:
// which input row is S and which is G, and which motor pins form one coil.
// =====================================================================
fn jp3_mot(axis: &str, x: f64) -> Value {
    json!({
  "id": format!("m{}", axis.to_lowercase()), "label": axis, "x": x, "y": 16, "dir": "h", "labelPos": "below", "pitch": 16, "style": "header", "body": JP_BLACK, "pinLbl": false,
  "pins": [{ "k": "1A", "label": "1" }, { "k": "1B", "label": "2" }, { "k": "2A", "label": "3" }, { "k": "2B", "label": "4" }]
})
}

fn jp3_in(gpio: &str, x: f64, func: &str) -> Value {
    json!({
  "id": format!("in{}", gpio), "label": gpio, "x": x, "y": 450, "dir": "v", "labelPos": "below", "pitch": 20, "style": "header", "body": JP_BLACK, "pinLbl": false,
  "pins": [{ "k": "S", "label": "S", "mcu": format!("GPIO{}", gpio), "fn": func }, { "k": "G", "label": "G" }]
})
}

fn jp3_out(gpio: &str, col: &str, y: f64) -> Value {
    json!({
  "id": format!("o{}{}", gpio, (if col == "24" { "h" } else { "l" })), "label": "", "x": if col == "24" { 564 } else { 610 }, "y": y, "dir": "v", "pitch": 20, "style": "screw",
  "body": if col == "24" { "#2f9e57" } else { "#c0392b" }, "pinLbl": false,
  "pins": [{ "k": "+", "label": "+", "mcu": format!("GPIO{}", gpio), "fn": if col == "24" { "MOSFET-Ausgang" } else { "PWM 5V" } }, { "k": "-", "label": "−" }]
})
}

fn jackpot3() -> Value {
    json!({
  "id": "jackpot3",
  "inputs": "jack",
  "maker": "V1 Engineering",
  "name": "Jackpot3 CNC Controller",
  "mcu": "ESP32",
  "fw": "wr.fw.jp3",
  "source": "wr.src.jp3",
  "volt": "9–24 V",
  "w": 640, "h": 512,
  "pcb": { "fill": "#1d3f8f", "edge": "#122a63" },
  "holes": [{ "x": 21, "y": 13, "r": 9 }, { "x": 610, "y": 13, "r": 9 }, { "x": 21, "y": 461, "r": 9 }, { "x": 623, "y": 457, "r": 9 }],
  "conns": [
    jp3_mot("C", 43.0), jp3_mot("B", 132.0), jp3_mot("A", 229.0), jp3_mot("Z", 323.0), jp3_mot("Y", 418.0), jp3_mot("X", 512.0),
    { "id": "pwr", "label": "VMot 9-24V", "x": 14, "y": 285, "dir": "v", "labelPos": "above", "pinSide": "right", "pitch": 24, "style": "screw", "body": JP_BLACK,
      "pins": [{ "k": "+", "label": "+" }, { "k": "-", "label": "−" }] },
    { "id": "mod", "label": "Module", "x": 270, "y": 240, "dir": "v", "labelPos": "above", "pinSide": "right", "pitch": 17, "style": "header", "body": JP_BLACK,
      "pins": [{ "k": "12", "label": "gpio.12" }, { "k": "15", "label": "gpio.15" }, { "k": "13", "label": "gpio.13" }, { "k": "14", "label": "gpio.14" },
        { "k": "5V", "label": "5V" }, { "k": "VM", "label": "VMot" }, { "k": "G", "label": "Gnd" }] },
    jp3_out("2", "24", 226.0), jp3_out("2", "5", 226.0), jp3_out("0", "24", 274.0), jp3_out("0", "5", 274.0),
    jp3_out("27", "24", 322.0), jp3_out("27", "5", 322.0), jp3_out("26", "24", 370.0), jp3_out("26", "5", 370.0),
    jp3_in("36", 478.0, "Taster"), jp3_in("39", 497.0, ""), jp3_in("34", 516.0, "B-Limit"), jp3_in("35", 535.0, "A-Limit"),
    jp3_in("32", 554.0, "Z-Limit"), jp3_in("33", 573.0, "Y-Limit"), jp3_in("25", 592.0, "X-Limit")
  ],
  "deco": [
    { "x": 47, "y": 80, "w": 40, "h": 40, "label": "", "kind": "chip" }, { "x": 136, "y": 80, "w": 40, "h": 40, "label": "", "kind": "chip" },
    { "x": 233, "y": 80, "w": 40, "h": 40, "label": "", "kind": "chip" }, { "x": 327, "y": 80, "w": 40, "h": 40, "label": "", "kind": "chip" },
    { "x": 422, "y": 80, "w": 40, "h": 40, "label": "", "kind": "chip" }, { "x": 516, "y": 80, "w": 40, "h": 40, "label": "", "kind": "chip" },
    { "x": 60, "y": 146, "w": 200, "h": 20, "label": "JACKPOT3 CNC CONTROLLER", "kind": "text", "size": 12 },
    { "x": 440, "y": 150, "w": 180, "h": 20, "label": "V1 ENGINEERING", "kind": "text", "size": 12 },
    { "x": 550, "y": 196, "w": 30, "h": 12, "label": "24V", "kind": "text", "size": 9 }, { "x": 598, "y": 196, "w": 30, "h": 12, "label": "5V", "kind": "text", "size": 9 },
    { "x": 520, "y": 220, "w": 30, "h": 12, "label": "2", "kind": "text", "size": 9 }, { "x": 520, "y": 268, "w": 30, "h": 12, "label": "0", "kind": "text", "size": 9 },
    { "x": 520, "y": 316, "w": 30, "h": 12, "label": "27", "kind": "text", "size": 9 }, { "x": 520, "y": 364, "w": 30, "h": 12, "label": "26", "kind": "text", "size": 9 },
    { "x": 470, "y": 424, "w": 60, "h": 10, "label": "INPUTS", "kind": "text", "size": 8, "align": "start" },
    { "x": 391, "y": 385, "w": 68, "h": 100, "label": "RJ11", "kind": "rj" },
    { "x": 240, "y": 372, "w": 126, "h": 140, "label": "ESP32", "kind": "esp" },
    { "x": 46, "y": 444, "w": 51, "h": 51, "label": "USB-C", "kind": "usb" },
    { "x": 118, "y": 393, "w": 100, "h": 90, "label": "SD", "kind": "sd" },
    { "x": 14, "y": 352, "w": 16, "h": 16, "label": "", "kind": "button" }, { "x": 102, "y": 352, "w": 16, "h": 16, "label": "", "kind": "button" },
    { "x": 2, "y": 372, "w": 40, "h": 10, "label": "BOOT", "kind": "text", "size": 7 }, { "x": 90, "y": 372, "w": 40, "h": 10, "label": "RESET", "kind": "text", "size": 7 }
  ],
  "hookups": {}
})
}

/* Jackpot3 with FluidNC – pins as in V1E's JP3 config.yaml; which output does what is the user's choice in config.yaml */
fn jackpot3_hookups() -> Value {
  let mut h = json!({});
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "pwr.+", "color": RED }, { "from": "-", "to": "pwr.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.psu.1" }, { "k": "wr.s.jp3.psu" }, { "k": "wr.s.psu.3", "p": { "volt": "24 V (9–24 V)" } }],
    "notes": [], "pro": [], "settings": []
  });
  let axes = ["X", "Y", "Z", "A", "B", "C"];
  h["motors"] = json!({
    "comp": "motors",
    "parts": list(axes.iter().map(|&a| motor_part(a, &format!("m{}", a.to_lowercase()), "top"))),
    "steps": [{ "k": "wr.s.mot.1" }, { "k": "wr.s.mot.2", "p": { "conns": "X, Y, Z, A, B, C" } }, { "k": "wr.s.jp3.mot" }, { "k": "wr.s.mot.3" }],
    "notes": [{ "k": "wr.n.jp3.coil" }],
    "pro": [],
    "settings": ["axes/x/motor0/tmc_2209:", "uart_num: 1", "addr: 0", "step_pin: I2SO.2", "direction_pin: I2SO.1", "disable_pin: I2SO.0",
      "uart1: txd_pin gpio.16 · rxd_pin gpio.4", "y: addr 1 · I2SO.5 / I2SO.4 / I2SO.7", "z: addr 2 · I2SO.10 / I2SO.9 / I2SO.8",
      "a: addr 3 · cs i2so.14 · I2SO.13 / I2SO.12 / I2SO.15", "b: addr 3 · cs i2so.19 · I2SO.18 / I2SO.17 / I2SO.16"]
  });
  h["extdrv"] = json!({ "comp": "extdrv", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.jp3.ext" });
  let sw = |axis: &str, conn: &str| switch_part(axis, conn, "S", "G", "bottom");
  h["limits"] = json!({
    "comp": "limits",
    "parts": [sw("X", "in25"), sw("Y", "in33"), sw("Z", "in32")],
    "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "S", "gnd": "G" } }, { "k": "wr.s.jp3.lim" }, { "k": "wr.s.lim.2" }],
    "notes": [{ "k": "wr.n.jp3.in" }],
    "pro": [],
    "settings": ["x/motor0/limit_neg_pin: gpio.25:high", "y/motor0/limit_neg_pin: gpio.33:high", "z: gpio.32:high (LowRider)", "x/motor1: gpio.35 · y/motor1: gpio.34"]
  });
  h["probe"] = json!({
    "comp": "probe",
    "parts": [
      { "id": "probe", "kind": "probe", "name": "", "side": "bottom", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "in36.S", "color": YEL }, { "from": "G", "to": "in36.G", "color": BLACK }] },
      { "id": "wls", "kind": "wls", "name": "", "side": "bottom", "pins": ["S", "G"], "wires": [{ "from": "S", "to": "in36.S", "color": ORG }, { "from": "G", "to": "in36.G", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.probe.1", "p": { "sig": "36 S", "gnd": "G" } }, { "k": "wr.s.probe.2" }, { "k": "wr.s.probe.3" }],
    "notes": [{ "k": "wr.n.jp3.in" }],
    "pro": [],
    "settings": ["probe/pin: gpio.36:low"]
  });
  h["laser"] = json!({
    "comp": "laser",
    "parts": [
      { "id": "laser", "kind": "laser", "name": "", "side": "right", "pins": ["PWM", "GND", "VCC"],
        "wires": [{ "from": "PWM", "to": "o2l.+", "color": YEL }, { "from": "GND", "to": "o2l.-", "color": BLACK }, { "from": "VCC", "to": "@psu.+", "color": RED }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "o2l.-", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.laser.1", "p": { "sig": "5V 2 (+)", "gnd": "5V 2 (−)", "vcc": "12/24 V" } }, { "k": "wr.s.jp3.laser" }, { "k": "wr.s.laser.2" }],
    "notes": [{ "k": "wr.n.jp3.out" }],
    "pro": [{ "k": "wr.p.pb.laser" }],
    "settings": ["Laser:", "pwm_hz: 5000", "output_pin: gpio.2"]
  });
  h["rotary"] = rotary_a("FluidNC", json!(["axes/a/motor0/tmc_2209:", "addr: 3", "cs_pin: i2so.14", "step_pin: I2SO.13", "direction_pin: I2SO.12", "disable_pin: I2SO.15"]), "ma", "A");
  h["spindle"] = json!({
    "comp": "spindle",
    "parts": [{ "id": "ssr", "kind": "relay", "name": "SSR", "side": "right", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "o0l.+", "color": GRN }, { "from": "-", "to": "o0l.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.jp3.sp" }, { "k": "wr.s.sp.2" }],
    "notes": [{ "k": "wr.n.jp3.out" }], "pro": [],
    "settings": ["PWM:", "output_pin: gpio.0", "direction_pin: gpio.2"]
  });
  h["modbus"] = json!({
    "comp": "modbus",
    "parts": [],
    "steps": [{ "k": "wr.s.jp3.mb" }, { "k": "wr.s.mb.1" }, { "k": "wr.s.mb.2" }, { "k": "wr.s.mb.4" }],
    "notes": [], "pro": [],
    "settings": ["uart2:", "txd_pin: gpio.14", "rxd_pin: gpio.15", "rts_pin: gpio.13", "baud: 9600", "mode: 8N1"]
  });
  h["plasma"] = json!({
    "comp": "plasma",
    "parts": [
      { "id": "relay", "kind": "relay", "name": "24 V", "side": "right", "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "o27h.+", "color": RED }, { "from": "-", "to": "o27h.-", "color": BLACK }] },
      { "id": "plasma", "kind": "plasma", "name": "", "side": "right", "outer": true, "pins": ["T1", "T2"],
        "wires": [{ "from": "T1", "to": "@relay.NO", "color": WHT }, { "from": "T2", "to": "@relay.COM", "color": WHT }] }
    ],
    "steps": [{ "k": "wr.s.jp3.pl" }, { "k": "wr.s.pl.2" }, { "k": "wr.s.pl.4" }],
    "notes": [{ "k": "wr.n.plasma.hf" }, { "k": "wr.n.jp3.out" }], "pro": [{ "k": "wr.p.arcok" }],
    "settings": ["relay:", "output_pin: gpio.27"]
  });
  h["air"] = json!({
    "comp": "air",
    "parts": [{ "id": "pump", "kind": "pump", "name": "", "side": "right", "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "o26h.+", "color": RED }, { "from": "-", "to": "o26h.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.jp3.air" }, { "k": "wr.s.air.2" }],
    "notes": [{ "k": "wr.n.jp3.out" }], "pro": [], "settings": ["coolant:", "flood_pin: gpio.26"]
  });
  h["estop"] = json!({
    "comp": "estop",
    "parts": [
      { "id": "psu", "kind": "psu", "name": "", "side": "left", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "pwr.-", "color": BLACK }] },
      { "id": "estop", "kind": "estop", "name": "", "side": "left", "pins": ["1", "2"],
        "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "pwr.+", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.estop.1" }, { "k": "wr.s.estop.2" }],
    "notes": [{ "k": "wr.n.jp3.estop" }], "pro": [{ "k": "wr.p.estop" }], "settings": []
  });
  h["door"] = json!({
    "comp": "door",
    "parts": [{ "id": "door", "kind": "door", "name": "", "side": "bottom", "pins": ["NO", "C"], "wires": [{ "from": "NO", "to": "in39.S", "color": YEL }, { "from": "C", "to": "in39.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.door.1", "p": { "sig": "39 S", "gnd": "G" } }, { "k": "wr.s.jp3.door" }],
    "notes": [{ "k": "wr.n.jp3.in" }], "pro": [], "settings": ["control/safety_door_pin: gpio.39"]
  });
  return h;
}

fn hookups_for(b: &Value) -> Value {
  let (id, maker) = (txt(b, "id"), txt(b, "maker"));
  if id == "jackpot3" { return jackpot3_hookups(); }
  if id == "6pack-int" {
    let mut h = six_pack_hookups();
    h["psu"] = with(h["psu"].clone(), json!({ "steps": list(items(&h["psu"]["steps"]).iter().map(|st| if st["k"] == "wr.s.6p.psu" { json!({ "k": "wr.s.6pi.psu" }) } else { st.clone() })), "notes": [{ "k": "wr.n.6pi.psu" }] }));
    return h;
  }
  if id == "sienci-slb" { return slb_hookups(); }
  if id == "openbuilds-bb4x" { return bb4x_hookups(); }
  if id == "nano-shield-v4" { return shield_v4_hookups(); }
  if id == "openbuilds-bbx32" { return bbx32_hookups(); }
  if id == "btt-rodent" { return rodent_hookups(); }
  if maker == "Ruida" { return ruida_hookups(); }
  if id == "6pack" { return six_pack_hookups(); }
  if id == "jackpot" { return jackpot_hookups(); }
  if id == "mega-ramps" { return ramps_hookups(); }
  if id == "btt-skr-pro" { return skr_pro_hookups(); }
  if id == "pibot-v588-ultra" { return pibot_ultra_hookups(); }
  if maker == "PiBot" { return pibot_hookups(); }
  let is_shield = id == "cnc-shield-v3";
  let is_max = id == "mks-dlc32-max";
  let mut h = json!({});
  let conn = |c: &str| items(&b["conns"]).iter().find(|x| x["id"] == c).unwrap_or(&Value::Null);
  let pin = |c: &str, p: &str| format!("{} {p}", txt(conn(c), "label")).trim().to_string();

  // ---- Netzteil ----
  h["psu"] = json!({
    "comp": "psu",
    "parts": [{ "id": "psu", "kind": "psu", "name": "", "side": if is_shield { "left" } else { "bottom" }, "pins": ["+", "-"],
      "wires": [{ "from": "+", "to": "pwr.+", "color": RED }, { "from": "-", "to": "pwr.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.psu.1" }, { "k": "wr.s.psu.2", "p": { "plus": pin("pwr", "+"), "minus": pin("pwr", "−") } }, { "k": "wr.s.psu.3", "p": { "volt": b["volt"] } }],
    "notes": if is_shield { json!([{ "k": "wr.n.shield.psu" }]) } else { json!([{ "k": "wr.n.dlc.psu" }]) },
    "pro": [{ "k": "wr.p.vref" }],
    "settings": []
  });

  // ---- Motoren ----
  let motors = if is_shield { json!([motor_part("X", "mx", "top"), motor_part("Y", "my", "top"), motor_part("Z", "mz", "bottom"), motor_part("A", "ma", "bottom")]) } else { if is_max { json!([motor_part("X", "mx", "top"), motor_part("Y1", "my1", "top"), motor_part("Y2", "my2", "top"), motor_part("Z", "mz", "top"), motor_part("A", "ma", "top")]) } else { json!([motor_part("X", "mx", "top"), motor_part("Y1", "my1", "top"), motor_part("Y2", "my2", "top"), motor_part("Z", "mz", "top")]) } };
  let mut motor_pro = json!([{ "k": "wr.p.micro" }]);
  if !is_shield { push(&mut motor_pro, json!({ "k": "wr.p.extdrv" })); }
  h["motors"] = json!({
    "comp": "motors",
    "parts": motors,
    "steps": cat(vec![json!([{ "k": "wr.s.mot.1" }, { "k": "wr.s.mot.2", "p": { "conns": items(&motors).iter().map(|m| txt(conn(txt(&m["wires"][0], "to").split('.').next().unwrap_or("")), "label")).collect::<Vec<_>>().join(", ") } }, { "k": "wr.s.mot.3" }, { "k": "wr.s.mot.4" }]), (if is_shield { list([1, 2, 3, 4].iter().map(|&i| json!({ "k": format!("wr.s.motA.sh.{}", i) }))) } else { if is_max { list([1, 2, 3, 4].iter().map(|&i| json!({ "k": format!("wr.s.motA.max.{}", i) }))) } else { json!([]) } })]),
    "notes": if is_shield { json!([{ "k": "wr.n.shield.motA" }, { "k": "wr.n.shield.motA2" }]) } else { if is_max { json!([{ "k": "wr.n.dlc.y12" }, { "k": "wr.n.max.grblhal" }]) } else { json!([{ "k": "wr.n.dlc.y12" }]) } },
    "pro": if is_shield { cat(vec![motor_pro, json!([{ "k": "wr.p.shield.square" }])]) } else { motor_pro },
    "settings": if is_max { json!(["$3", "$100 / $101 / $102", "$110 / $111 / $112", "$8 (grblHAL)"]) } else { json!(["$3", "$100 / $101 / $102", "$110 / $111 / $112"]) }
  });

  // ---- Externe Treiber (TB6600, DM542 …) – Beispiel X-Achse, gemeinsame Masse (PUL−/DIR−/ENA− an GND) ----
  // Shield: Leiste links (X.STEP/DIR, EN/GND), MKS: Leiste „E S D G“ unter dem Treiber-Steckplatz
  let ex = if is_shield { json!({ "pul": "xsd.S", "dir": "xsd.D", "ena": "eng.E", "gnd": "eng.G" }) } else { json!({ "pul": "esd_x.S", "dir": "esd_x.D", "ena": "esd_x.E", "gnd": "esd_x.G" }) };
  h["extdrv"] = json!({
    "comp": "extdrv",
    "parts": [
      { "id": "drv", "kind": "extdrv", "name": "X", "side": "left", "pins": ["PUL+", "PUL−", "DIR+", "DIR−", "ENA+", "ENA−"],
        "wires": [{ "from": "PUL+", "to": ex["pul"], "color": YEL }, { "from": "PUL−", "to": ex["gnd"], "color": BLACK }, { "from": "DIR+", "to": ex["dir"], "color": GRN },
          { "from": "DIR−", "to": ex["gnd"], "color": BLACK }, { "from": "ENA+", "to": ex["ena"], "color": VIO }, { "from": "ENA−", "to": ex["gnd"], "color": BLACK }] },
      { "id": "mX", "kind": "motor", "name": "X", "side": "left", "outer": true, "pins": ["1A", "1B", "2A", "2B"],
        "wires": [{ "from": "1A", "to": "@drv.A+", "color": BLACK }, { "from": "1B", "to": "@drv.A−", "color": GRN }, { "from": "2A", "to": "@drv.B+", "color": RED }, { "from": "2B", "to": "@drv.B−", "color": BLU }] },
      { "id": "psu", "kind": "psu", "name": "", "side": "left", "outer": true, "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "@drv.VCC", "color": RED }, { "from": "-", "to": "@drv.GND", "color": BLACK }] }
    ],
    "steps": [
      { "k": "wr.s.ext.1" },
      { "k": if is_shield { "wr.s.ext.2.sh" } else { "wr.s.ext.2.mks" } },
      { "k": "wr.s.ext.3" }, { "k": "wr.s.ext.4" }, { "k": "wr.s.ext.5" }, { "k": "wr.s.ext.6" }
    ],
    "notes": if is_shield { json!([{ "k": "wr.n.ext.sh" }]) } else { json!([{ "k": "wr.n.ext.mks" }]) },
    "pro": [{ "k": if is_shield { "wr.p.ext.sh" } else { "wr.p.ext.mks" } }, { "k": "wr.p.ext.anode" }],
    "settings": ["$0=10", "$100 / $101 / $102", "$4"]
  });

  // ---- Endschalter ----
  let lim = if is_shield { json!([switch_part("X", "lx", "S", "G", "right"), switch_part("Y", "ly", "S", "G", "right"), switch_part("Z", "spe", "S", "G", "right")]) } else { if is_max { json!([switch_part("X", "lx", "S", "G", "right"), switch_part("Y", "ly", "S", "G", "right"), switch_part("Z", "lz", "S", "G", "right"), switch_part("A", "la", "S", "G", "right")]) } else { json!([switch_part("X", "lx", "S", "G", "right"), switch_part("Y", "ly", "S", "G", "right"), switch_part("Z", "lz", "S", "G", "right")]) } };
  h["limits"] = json!({
    "comp": "limits",
    "parts": lim,
    "steps": [{ "k": "wr.s.lim.1", "p": { "sig": "S", "gnd": "GND" } }, { "k": "wr.s.lim.2" }, { "k": "wr.s.lim.3" }],
    "notes": if is_shield { json!([{ "k": "wr.n.shield.zlim" }]) } else { json!([{ "k": "wr.n.dlc.3pin" }]) },
    "pro": [{ "k": "wr.p.nc" }],
    "settings": ["$5", "$21=1", "$22=1", "$23", "$130 / $131 / $132"]
  });

  // ---- Taster / Werkzeuglängensensor ----
  let pc = if is_shield { "scl" } else { "probe" };
  h["probe"] = json!({
    "comp": "probe",
    "parts": [
      { "id": "probe", "kind": "probe", "name": "", "side": "right", "pins": ["S", "G"],
        "wires": [{ "from": "S", "to": format!("{}.S", pc), "color": YEL }, { "from": "G", "to": format!("{}.G", pc), "color": BLACK }] },
      { "id": "wls", "kind": "wls", "name": "", "side": "right", "pins": ["S", "G"],
        "wires": [{ "from": "S", "to": format!("{}.S", pc), "color": ORG }, { "from": "G", "to": format!("{}.G", pc), "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.probe.1", "p": if is_shield { json!({ "sig": "SCL (A5)", "gnd": "GND" }) } else { json!({ "sig": pin(pc, "S"), "gnd": pin(pc, "GND") }) } }, { "k": "wr.s.probe.2" }, { "k": "wr.s.probe.3" }],
    "notes": if is_shield { json!([{ "k": "wr.n.shield.probe" }]) } else { json!([{ "k": "wr.n.dlc.3pin" }, { "k": if is_max { "wr.n.max.tilt" } else { "wr.n.dlc21.flame" } }]) },
    "pro": [{ "k": "wr.p.probe" }],
    "settings": ["$6"]
  });

  // ---- Laser ----
  let laser_wires = if is_shield { json!([{ "from": "PWM", "to": "lz.S", "color": YEL }, { "from": "GND", "to": "lz.G", "color": BLACK }, { "from": "VCC", "to": "@psu.+", "color": RED }]) } else { json!([{ "from": "PWM", "to": "ttl.S", "color": YEL }, { "from": "GND", "to": "ttl.G", "color": BLACK }, { "from": "VCC", "to": "ttl.V", "color": RED }]) };
  let mut laser_parts = json!([{ "id": "laser", "kind": "laser", "name": "", "side": if is_shield { "right" } else { if is_max { "left" } else { "top" } }, "pins": ["PWM", "GND", "VCC"], "wires": laser_wires }]);
  if is_shield { push(&mut laser_parts, json!({ "id": "psu", "kind": "psu", "name": "", "side": "right", "pins": ["+", "-"], "wires": [{ "from": "-", "to": "lz.G", "color": BLACK }] })); }
  h["laser"] = json!({
    "comp": "laser",
    "parts": laser_parts,
    "steps": [{ "k": "wr.s.laser.1", "p": { "sig": if is_shield { pin("lz", "S (D11)") } else { pin("ttl", txt(&conn("ttl")["pins"][0], "label")) }, "gnd": "GND", "vcc": if is_shield { "12/24 V".to_string() } else { pin("ttl", txt(&conn("ttl")["pins"][2], "label")) } } },
      { "k": "wr.s.laser.2" }, { "k": "wr.s.laser.3" }],
    "notes": if is_shield { json!([{ "k": "wr.n.shield.laser" }]) } else { if is_max { json!([{ "k": "wr.n.dlc.laser" }, { "k": "wr.n.max.laser" }]) } else { json!([{ "k": "wr.n.dlc.laser" }]) } },
    "pro": [{ "k": "wr.p.laser" }],
    "settings": ["$32=1", "$30=1000", "$31=0"]
  });

  // ---- Drehachse: am Y-Stecker statt des Y-Motors (geht mit jeder Firmware); MAX: A nur mit 4-Achs-Firmware ----
  let rot_conn = if is_shield { "my" } else { "my1" };
  h["rotary"] = json!({
    "comp": "rotary",
    "parts": [rotary_part(rot_conn, "top")],
    "steps": cat(vec![json!([{ "k": "wr.s.rot.1", "p": { "conn": pin(rot_conn, "") } }]), (if is_shield { json!([]) } else { json!([{ "k": "wr.s.rot.y2" }]) }), json!([{ "k": "wr.s.rot.app.y" }, { "k": "wr.s.rot.test.y" }, { "k": "wr.s.rot.back" }])]),
    "notes": cat(vec![json!([{ "k": "wr.n.rot.hot" }]), (if is_shield { json!([{ "k": "wr.n.rot.shield" }]) } else { if is_max { json!([{ "k": "wr.n.rot.max" }, { "k": "wr.n.rot.maxroller" }]) } else { json!([]) } })]),
    "pro": [{ "k": "wr.p.rot" }],
    "settings": if is_max { json!(["$111", "$121", "$103 / $113 / $123 (grblHAL, A)"]) } else { json!(["$111", "$121"]) }
  });

  // ---- Spindel ----
  let sp_parts = if is_shield { json!([{ "id": "relay", "kind": "relay", "name": "", "side": "right", "pins": ["IN", "GND", "VCC"],
        "wires": [{ "from": "IN", "to": "lz.S", "color": YEL }, { "from": "GND", "to": "lz.G", "color": BLACK }, { "from": "VCC", "to": "v5.5V", "color": RED }] },
       // Wandler an Z+ (auch D11) – so liegt er nicht auf demselben Stift wie das Relais
       { "id": "vfd", "kind": "vfd", "name": "", "side": "right", "pins": ["PWM", "GND"],
        "wires": [{ "from": "PWM", "to": "lzp.S", "color": VIO }, { "from": "GND", "to": "lzp.G", "color": BLACK }] }]) } else { json!([{ "id": "relay", "kind": "relay", "name": "", "side": "left", "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "spin.+", "color": RED }, { "from": "-", "to": "spin.-", "color": BLACK }] }]) };
  h["spindle"] = json!({
    "comp": "spindle",
    "parts": sp_parts,
    "steps": if is_shield { json!([{ "k": "wr.s.sp.1", "p": { "sig": pin("lz", "S (D11)"), "gnd": "GND", "vcc": "5V" } }, { "k": "wr.s.sp.2" }, { "k": "wr.s.sp.3", "p": { "sig": pin("lzp", "S (D11)"), "gnd": "GND" } }, { "k": "wr.s.sp.4" }]) } else { json!([{ "k": "wr.s.sp.dlc", "p": { "conn": pin("spin", "") } }, { "k": "wr.s.sp.2" }, { "k": "wr.s.sp.4" }]) },
    "notes": if is_shield { json!([{ "k": "wr.n.shield.spindle" }]) } else { json!([{ "k": "wr.n.dlc.spindle" }]) },
    "pro": [{ "k": "wr.p.vfd" }],
    "settings": ["$32=0", "$30", "$31"]
  });

  // ---- Plasma ----
  let pl_parts = if is_shield { json!([{ "id": "relay", "kind": "relay", "name": "", "side": "right", "pins": ["IN", "GND", "VCC"],
        "wires": [{ "from": "IN", "to": "lz.S", "color": YEL }, { "from": "GND", "to": "lz.G", "color": BLACK }, { "from": "VCC", "to": "v5.5V", "color": RED }] },
       { "id": "plasma", "kind": "plasma", "name": "", "side": "right", "outer": true, "pins": ["T1", "T2"],
        "wires": [{ "from": "T1", "to": "@relay.NO", "color": WHT }, { "from": "T2", "to": "@relay.COM", "color": WHT }] },
       { "id": "thc", "kind": "thc", "name": "", "side": "bottom", "pins": ["EN", "GND"],
        "wires": [{ "from": "EN", "to": "cool.S", "color": GRN }, { "from": "GND", "to": "cool.G", "color": BLACK }] }]) } else { json!([{ "id": "relay", "kind": "relay", "name": "", "side": "left", "pins": ["+", "-"],
        "wires": [{ "from": "+", "to": "spin.+", "color": RED }, { "from": "-", "to": "spin.-", "color": BLACK }] },
       { "id": "plasma", "kind": "plasma", "name": "", "side": "left", "outer": true, "pins": ["T1", "T2"],
        "wires": [{ "from": "T1", "to": "@relay.NO", "color": WHT }, { "from": "T2", "to": "@relay.COM", "color": WHT }] }]) };
  let thc_target = if is_shield { pin("cool", "S (A3)") } else { if is_max { pin("air", "") } else { pin("i2c", "SCL") } };
  h["plasma"] = json!({
    "comp": "plasma",
    "parts": pl_parts,
    "steps": [{ "k": "wr.s.pl.1", "p": { "sig": if is_shield { pin("lz", "S (D11)") } else { pin("spin", "") } } }, { "k": "wr.s.pl.2" }, { "k": "wr.s.pl.3", "p": { "thc": thc_target } }, { "k": "wr.s.pl.4" }],
    "notes": [{ "k": "wr.n.plasma.hf" }],
    "pro": [{ "k": "wr.p.arcok" }],
    "settings": []
  });

  // ---- Luft / Kühlung ----
  h["air"] = if is_shield { json!({
    "comp": "air",
    "parts": [{ "id": "relay", "kind": "relay", "name": "", "side": "bottom", "pins": ["IN", "GND", "VCC"],
      "wires": [{ "from": "IN", "to": "cool.S", "color": GRN }, { "from": "GND", "to": "cool.G", "color": BLACK }, { "from": "VCC", "to": "v5.5V", "color": RED }] },
      { "id": "pump", "kind": "pump", "name": "", "side": "bottom", "outer": true, "pins": ["+", "-"], "wires": [{ "from": "+", "to": "@relay.NO", "color": RED }] }],
    "steps": [{ "k": "wr.s.air.1", "p": { "sig": pin("cool", "S (A3)"), "gnd": "GND" } }, { "k": "wr.s.air.2" }],
    "notes": [{ "k": "wr.n.shield.air" }], "pro": [], "settings": []
  }) } else { if is_max { json!({
    "comp": "air",
    "parts": [{ "id": "pump", "kind": "pump", "name": "", "side": "top", "pins": ["+", "-"], "wires": [{ "from": "+", "to": "air.+", "color": RED }, { "from": "-", "to": "air.-", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.air.max", "p": { "conn": "+AIR−" } }, { "k": "wr.s.air.2" }],
    "notes": [{ "k": "wr.n.max.air" }], "pro": [], "settings": ["$44=1"]
  }) } else { json!({
    "comp": "air",
    "parts": [{ "id": "relay", "kind": "relay", "name": "", "side": "right", "pins": ["IN", "GND", "VCC"],
      "wires": [{ "from": "IN", "to": "i2c.SCL", "color": GRN }, { "from": "GND", "to": "i2c.G", "color": BLACK }, { "from": "VCC", "to": "i2c.3V3", "color": RED }] }],
    "steps": [{ "k": "wr.s.air.1", "p": { "sig": pin("i2c", "SCL"), "gnd": "GND" } }, { "k": "wr.s.air.2" }],
    "notes": [{ "k": "wr.n.dlc.air" }], "pro": [], "settings": []
  }) } };

  // ---- Not-Aus ----
  h["estop"] = json!({
    "comp": "estop",
    "parts": [
      { "id": "psu", "kind": "psu", "name": "", "side": if is_shield { "left" } else { "bottom" }, "pins": ["+", "-"], "wires": [{ "from": "-", "to": "pwr.-", "color": BLACK }] },
      { "id": "estop", "kind": "estop", "name": "", "side": if is_shield { "left" } else { "bottom" }, "pins": ["1", "2"],
        "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "pwr.+", "color": RED }] }
    ],
    "steps": [{ "k": "wr.s.estop.1" }, { "k": "wr.s.estop.2" }],
    "notes": if is_shield { json!([{ "k": "wr.n.shield.estop" }]) } else { json!([{ "k": "wr.n.dlc.estop" }]) },
    "pro": [{ "k": "wr.p.estop" }],
    "settings": []
  });

  // ---- Tür ----
  h["door"] = if is_max { json!({
    "comp": "door",
    "parts": [{ "id": "door", "kind": "door", "name": "", "side": "right", "pins": ["NO", "C"], "wires": [{ "from": "NO", "to": "door.S", "color": YEL }, { "from": "C", "to": "door.G", "color": BLACK }] }],
    "steps": [{ "k": "wr.s.door.1", "p": { "sig": "Door S (IO38)", "gnd": "Door GND" } }, { "k": "wr.s.max.door" }],
    "notes": [], "pro": [], "settings": ["$48=1"]
  }) } else { json!({ "comp": "door", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": if is_shield { "wr.u.door.shield" } else { "wr.u.door.dlc21" } }) };

  // ---- weitere Ein-/Ausgänge ----
  // Shield: Taster an Abort (A0), Hold (A1), Resume (A2) – GRBL-Steuereingänge, Pull-up, Taster nach GND
  let btn = |id: &str, name: &str, conn: &str| json!({ "id": id, "kind": "pbtn", "name": name, "side": "right", "pins": ["NO", "C"],
    "wires": [{ "from": "NO", "to": format!("{}.S", conn), "color": YEL }, { "from": "C", "to": format!("{}.G", conn), "color": BLACK }] });
  if is_shield { h["io"] = json!({
    "comp": "io",
    "parts": [btn("abort", "Abort", "abort"), btn("hold", "Hold", "hold"), btn("resume", "Resume", "resume")],
    "steps": [{ "k": "wr.s.sh.io.1" }, { "k": "wr.s.sh.io.2" }, { "k": "wr.s.sh.io.3" }],
    "notes": [{ "k": "wr.n.sh.io" }],
    "pro": [{ "k": "wr.p.sh.io" }],
    "settings": []
  }); }
  // MKS DLC32 MAX: Flammensensor (Flame, IO36) und Summer (+BEEPER−, IO42)
  if is_max { h["io"] = json!({
    "comp": "io",
    "parts": [
      { "id": "flame", "kind": "flame", "name": "", "side": "right", "pins": ["VCC", "GND", "DO"],
        "wires": [{ "from": "VCC", "to": "flame.5V", "color": RED }, { "from": "GND", "to": "flame.G", "color": BLACK }, { "from": "DO", "to": "flame.S", "color": YEL }] },
      { "id": "buzzer", "kind": "buzzer", "name": "", "side": "top", "pins": ["+", "−"],
        "wires": [{ "from": "+", "to": "beep.+", "color": RED }, { "from": "−", "to": "beep.-", "color": BLACK }] }
    ],
    "steps": [{ "k": "wr.s.max.io.1" }, { "k": "wr.s.max.io.2" }, { "k": "wr.s.max.io.3" }],
    "notes": [{ "k": "wr.n.max.flame" }],
    "pro": [],
    "settings": ["$43=1", "$41=1"]
  }); }

  // ---- Bildschirm ----
  if is_max { h["display"] = json!({
    "comp": "display",
    "parts": [{ "id": "lcd", "kind": "lcd", "name": "TFT35", "side": "bottom", "pins": ["RJ11"], "wires": [{ "from": "RJ11", "to": "lcd.RJ", "color": WHT }] }],
    "steps": [{ "k": "wr.s.disp.rj" }, { "k": "wr.s.disp.47" }],
    "notes": [{ "k": "wr.n.disp.off" }],
    "pro": [{ "k": "wr.p.disp.max" }],
    "settings": ["$47=1"]
  }); } else if !is_shield { h["display"] = json!({
    "comp": "display",
    "parts": [{ "id": "lcd", "kind": "lcd", "name": "TS24 / TS35", "side": "right", "pins": ["EXP1", "EXP2"],
      "wires": [{ "from": "EXP1", "to": "exp1.E", "color": WHT }, { "from": "EXP2", "to": "exp2.E", "color": WHT }] }],
    "steps": [{ "k": "wr.s.disp.exp" }, { "k": "wr.s.disp.fw" }],
    "notes": [{ "k": "wr.n.disp.off" }],
    "pro": [],
    "settings": []
  }); }

  return h;
}


// =====================================================================
// Lathe motor drive YY-600D-V1.2.8 (brushless, AC IN) – layout simplified after the seller's connection picture.
// =====================================================================
fn yy600() -> Value {
    json!({
  "id": "yy-600d", "name": "YY-600D-V1.2.8", "maker": "YY-600D", "mcu": "BLDC", "fw": "wr.fw.yy", "source": "wr.src.yy", "volt": "110 / 220 V AC", "w": 420, "h": 520, "inputs": "avr5", "only": true,
  "pcb": { "fill": "#1f6b45", "edge": "#123f29" },
  "holes": [{ "x": 24, "y": 420, "r": 8 }, { "x": 396, "y": 420, "r": 8 }],
  "conns": [
    { "id": "ac", "label": "AC IN", "x": 26, "y": 214, "dir": "v", "labelPos": "right", "pitch": 26, "style": "screw", "body": "#5aa02c", "pins": [{ "k": "1", "label": "AC" }, { "k": "2", "label": "AC" }] },
    { "id": "mot", "label": "U V W", "x": 290, "y": 180, "dir": "h", "labelPos": "below", "pitch": 30, "style": "screw", "body": "#5aa02c", "pins": [{ "k": "U", "label": "U" }, { "k": "V", "label": "V" }, { "k": "W", "label": "W" }] },
    { "id": "j2", "label": "J2", "x": 60, "y": 478, "dir": "h", "labelPos": "above", "pitch": 22, "body": "#e8e8e4", "pins": [{ "k": "5V", "label": "+5V" }, { "k": "0", "label": "0V" }] },
    { "id": "j3", "label": "J3", "x": 138, "y": 478, "dir": "h", "labelPos": "above", "pitch": 22, "body": "#e8e8e4", "pins": [{ "k": "NC", "label": "NC" }, { "k": "F", "label": "F" }, { "k": "R", "label": "R" }, { "k": "C", "label": "COM" }] },
    { "id": "j1", "label": "J1", "x": 238, "y": 478, "dir": "h", "labelPos": "above", "pitch": 19, "body": "#e8e8e4", "pins": [{ "k": "5V", "label": "+5V" }, { "k": "a", "label": "a" }, { "k": "b", "label": "b" }, { "k": "c", "label": "c" }, { "k": "0", "label": "0V" }] },
    { "id": "sv", "label": "SV", "x": 342, "y": 478, "dir": "h", "labelPos": "above", "pitch": 22, "body": "#e8e8e4", "pins": [{ "k": "5V", "label": "+5V" }, { "k": "SV", "label": "SV" }, { "k": "0", "label": "0V" }] },
  ],
  "deco": [
    { "kind": "chip", "x": 90, "y": 20, "w": 120, "h": 120, "label": "" }, { "kind": "chip", "x": 240, "y": 20, "w": 120, "h": 120, "label": "" },
    { "kind": "chip", "x": 210, "y": 236, "w": 170, "h": 100, "label": "IPM" }, { "kind": "fuse", "x": 120, "y": 212, "w": 60, "h": 28, "label": "" }, { "kind": "chip", "x": 250, "y": 380, "w": 90, "h": 36, "label": "" },
  ],
  "hookups": {}
})
}
fn yy_hookups() -> Value {
  return json!({ "latheHand": {
    "comp": "latheHand",
    "parts": [
      { "id": "nvr", "kind": "nvr", "name": "", "side": "left", "pins": ["1", "2"], "outerPins": ["L", "N"], "wires": [{ "from": "1", "to": "ac.1", "color": "#8b5a2b" }, { "from": "2", "to": "ac.2", "color": BLU }] },
      { "id": "rsw", "kind": "rsw", "name": "", "side": "bottom", "pins": ["COM"], "outerPins": ["F", "R"], "wires": [{ "from": "COM", "to": "j3.C", "color": RED }, { "from": "F", "to": "@sel.H·F", "color": YEL }, { "from": "R", "to": "@sel.H·R", "color": WHT }] },
      { "id": "srel", "kind": "srel", "name": "", "side": "bottom", "pins": ["11"], "outerPins": ["14"], "wires": [{ "from": "11", "to": "j3.C", "color": RED }, { "from": "14", "to": "@sel.CNC·F", "color": YEL }] },
      { "id": "sel", "kind": "selsw", "name": "", "side": "bottom", "pins": ["F", "R", "SV"], "outerPins": ["H·F", "H·R", "CNC·F", "H·SV", "CNC·SV"], "wires": [{ "from": "F", "to": "j3.F", "color": YEL }, { "from": "R", "to": "j3.R", "color": WHT }, { "from": "SV", "to": "sv.SV", "color": VIO }] },
      { "id": "pot", "kind": "pot", "name": "", "side": "bottom", "pins": ["+5V", "0V"], "outerPins": ["S"], "wires": [{ "from": "+5V", "to": "sv.5V", "color": RED }, { "from": "0V", "to": "sv.0", "color": BLACK }, { "from": "S", "to": "@sel.H·SV", "color": VIO }] },
      { "id": "iso", "kind": "iso", "name": "", "side": "bottom", "pins": ["OUT−"], "outerPins": ["OUT+"], "wires": [{ "from": "OUT−", "to": "sv.0", "color": BLACK }, { "from": "OUT+", "to": "@sel.CNC·SV", "color": VIO }] },
    ],
    "steps": list([1, 2, 3, 4, 5, 6, 7].iter().map(|&i| json!({ "k": format!("wr.s.lhd.{}", i) }))),
    "notes": [{ "k": "wr.n.yy.hot" }, { "k": "wr.n.lhd.sw" }, { "k": "wr.n.yy.ver" }, { "k": "wr.n.yy.test" }],
    "pro": [{ "k": "wr.p.lhd" }],
    "settings": []
  }, "lathe": {
    "comp": "lathe",
    "parts": [
      { "id": "nvr", "kind": "nvr", "name": "", "side": "left", "pins": ["1", "2"], "outerPins": ["L", "N"], "wires": [{ "from": "1", "to": "ac.1", "color": "#8b5a2b" }, { "from": "2", "to": "ac.2", "color": BLU }] },
      { "id": "bldc", "kind": "bldc", "name": "", "side": "right", "pins": ["U", "V", "W"], "outerPins": ["PE"], "wires": [{ "from": "U", "to": "mot.U", "color": ORG }, { "from": "V", "to": "mot.V", "color": ORG }, { "from": "W", "to": "mot.W", "color": ORG }] },
      { "id": "tacho", "kind": "tacho", "name": "", "side": "bottom", "pins": ["+5V", "0V"], "wires": [{ "from": "+5V", "to": "j2.5V", "color": RED }, { "from": "0V", "to": "j2.0", "color": BLACK }] },
      { "id": "rsw", "kind": "rsw", "name": "", "side": "bottom", "pins": ["F", "R", "COM"], "wires": [{ "from": "F", "to": "j3.F", "color": YEL }, { "from": "R", "to": "j3.R", "color": WHT }, { "from": "COM", "to": "j3.C", "color": RED }] },
      { "id": "hall", "kind": "bldc", "name": "Hall", "side": "bottom", "pins": ["+5V", "a", "b", "c", "0V"], "wires": [{ "from": "+5V", "to": "j1.5V", "color": RED }, { "from": "a", "to": "j1.a", "color": YEL }, { "from": "b", "to": "j1.b", "color": GRN }, { "from": "c", "to": "j1.c", "color": BLU }, { "from": "0V", "to": "j1.0", "color": BLACK }] },
      { "id": "pot", "kind": "pot", "name": "", "side": "bottom", "pins": ["+5V", "SV", "0V"], "wires": [{ "from": "+5V", "to": "sv.5V", "color": RED }, { "from": "SV", "to": "sv.SV", "color": VIO }, { "from": "0V", "to": "sv.0", "color": BLACK }] },
    ],
    "steps": list([1, 2, 3, 4, 5, 6, 7].iter().map(|&i| json!({ "k": format!("wr.s.yy.{}", i) }))),
    "notes": [{ "k": "wr.n.yy.hot" }, { "k": "wr.n.yy.ver" }, { "k": "wr.n.yy.test" }],
    "pro": [{ "k": "wr.p.yy" }],
    "settings": []
  } });
}

/* Drehbank: Motorregler YY-600D an ein CNC-Board. Nur Boards, bei denen Ein/Aus und Drehzahl getrennte, belegte Ausgänge haben.
 * Die Bedienklemmen des Reglers gelten als Netzpotential: dazwischen immer Koppelrelais und Trennwandler mit sicherer Trennung.
 *   sw   = Spule direkt (coil), Kontakt auf dem Board (contact) oder Logik-Signal für ein Relaismodul (module)
 *   pwm  = Drehzahl: PWM oder 0–10 V
 *   m8   = M3 und S sind hier derselbe Ausgang: Ein/Aus kommt vom Kühlmittel-Ausgang (M8/M9)
 */
fn fnc_pwm(pwm: &str, en: &str) -> Value {
    json!(["PWM:", "pwm_hz: 5000", format!("output_pin: {}", pwm), format!("enable_pin: {}", en), "speed_map: 0=0% 2000=100%"])
}

fn fnc_10v(out: &str, en: &str) -> Value {
    json!(["10V:", format!("output_pin: {}", out), format!("enable_pin: {}", en), "speed_map: 0=0% 2000=100%"])
}

fn grbl_sp() -> Value {
    json!(["$32=0", "$30", "$31=0"])
}

fn lathe_out() -> Value {
    json!({
  "cnc-shield-v3": { "side": "right", "m8": true, "sw": { "a": "cool.S", "b": "cool.G", "how": "module", "vcc": "v5.5V" }, "sig": "lzp.S", "gnd": "lzp.G", "pwm": true, "names": { "sw": "CoolEn (A3)", "sig": "Z+ S (D11)", "gnd": "GND" }, "settings": grbl_sp() },
  "nano-shield-v4": { "side": "top", "m8": true, "sw": { "a": "ctl.A3", "b": "ctlg.G1", "how": "module", "vcc": "v5.5V" }, "sig": "lim.ZP", "gnd": "limg.G7", "pwm": true, "names": { "sw": "CoolEn (A3)", "sig": "Z+ (D11)", "gnd": "GND" }, "settings": grbl_sp() },
  "mks-dlc32-v21": { "side": "right", "m8": true, "sw": { "a": "i2c.SCL", "b": "i2c.G", "how": "module", "vcc": "i2c.3V3" }, "sig": "ttl.S", "gnd": "ttl.G", "pwm": true, "names": { "sw": "I2C SCL (IO4)", "sig": "S-TTL-V S", "gnd": "GND" }, "settings": grbl_sp(), "notes": ["wr.n.dlc.air"] },
  "mks-dlc32-max": { "side": "top", "m8": true, "sw": { "a": "air.+", "b": "air.-", "how": "coil" }, "sig": "ttl.S", "gnd": "ttl.G", "pwm": true, "names": { "sw": "+AIR−", "sig": "Laser TTL", "gnd": "GND" }, "settings": cat(vec![grbl_sp(), json!(["$44=1"])]), "notes": ["wr.n.max.air"] },
  "btt-skr-pro": { "side": "bottom", "sw": { "a": "fan1.+", "b": "fan1.-", "how": "coil" }, "sig": "exp1b.PA8", "gnd": "exp1.G", "pwm": true, "names": { "sw": "FAN1 + / −", "sig": "EXP1 PA8", "gnd": "GND" }, "settings": grbl_sp(), "notes": ["wr.n.skr.out"] },
  "pibot-v496-pro": { "side": "top", "sw": { "a": "relay.COM", "b": "relay.NO", "how": "contact" }, "sig": "v10.V", "gnd": "v10.G", "pwm": false, "names": { "sw": "RELAY COM / NO (⑬)", "sig": "10V", "gnd": "GND" }, "settings": fnc_10v("gpio.13", "gpio.26"), "notes": ["wr.n.atc.pb"] },
  "pibot-v588-ultra": { "side": "top", "sw": { "a": "m4.V", "b": "m4.4", "how": "coil" }, "sig": "v10.V", "gnd": "v10.G", "pwm": false, "names": { "sw": "MOS4 Vmot / io4−", "sig": "10V", "gnd": "GND" }, "settings": cat(vec![fnc_10v("gpio.6", "gpio.4"), json!(["coolant/mist_pin: NO_PIN"])]), "notes": ["wr.n.pu.io4"] },
  "btt-rodent": { "side": "top", "sw": { "a": "mos4.V", "b": "mos4.S", "how": "coil" }, "sig": "pwm.V", "gnd": "pwm.G", "pwm": false, "names": { "sw": "V-MOS V+ / P-04", "sig": "SP-PWM 0-10V", "gnd": "GND" }, "settings": fnc_10v("gpio.13", "gpio.4"), "notes": ["wr.n.rod.pwm", "wr.n.rod.vmos"],
    "extra": [{ "id": "psuv", "kind": "psu", "name": "12–24 V", "side": "left", "pins": ["+", "-"], "wires": [{ "from": "+", "to": "vmos.+", "color": RED }, { "from": "-", "to": "vmos.-", "color": BLACK }] }] },
  "openbuilds-bbx32": { "side": "top", "sw": { "a": "relay.COM", "b": "relay.NO", "how": "contact" }, "sig": "tool.V10", "gnd": "tool.G", "pwm": false, "names": { "sw": "RELAY COM / NO", "sig": "TOOLHEAD 0-10V", "gnd": "GND" }, "settings": grbl_sp() },
  "openbuilds-bb4x": { "side": "top", "sw": { "a": "relay.COM", "b": "relay.NO", "how": "contact" }, "sig": "tool.V10", "gnd": "tool.G", "pwm": false, "names": { "sw": "RELAY COM / NO", "sig": "TOOLHEAD 0-10V", "gnd": "GND" }, "settings": grbl_sp(), "notes": ["wr.n.bb4x.sp"] },
  "6pack": { "side": "top", "sw": { "a": "relay.COM", "b": "relay.NO", "how": "contact" }, "sig": "o3.1", "gnd": "o3.G", "pwm": true, "names": { "sw": "#4 Relay COM / NO", "sig": "#3 · 1 (IO26)", "gnd": "G" }, "settings": fnc_pwm("gpio.26", "gpio.14") },
  "6pack-int": { "side": "top", "sw": { "a": "relay.COM", "b": "relay.NO", "how": "contact" }, "sig": "o3.1", "gnd": "o3.G", "pwm": true, "names": { "sw": "#4 Relay COM / NO", "sig": "#3 · 1 (IO26)", "gnd": "G" }, "settings": fnc_pwm("gpio.26", "gpio.14") },
  "jackpot": { "side": "top", "sw": { "a": "mos.V1", "b": "mos.2", "how": "coil" }, "sig": "out.27", "gnd": "out.G", "pwm": true, "names": { "sw": "MOSFET gpio.2", "sig": "5V OUT gpio.27", "gnd": "Gnd" }, "settings": cat(vec![fnc_pwm("gpio.27", "gpio.2"), json!(["coolant/flood_pin: NO_PIN"])]), "notes": ["wr.n.jp.io2"] },
  "jackpot3": { "side": "right", "sw": { "a": "o27h.+", "b": "o27h.-", "how": "coil" }, "sig": "o2l.+", "gnd": "o2l.-", "pwm": true, "names": { "sw": "24 V 27 (+ / −)", "sig": "5V 2 (+)", "gnd": "5V 2 (−)" }, "settings": fnc_pwm("gpio.2", "gpio.27"), "notes": ["wr.n.jp3.out"] },
  "mega-ramps": { "side": "top", "sw": { "a": "srv4.S", "b": "srv4.G", "how": "module", "vcc": "srv4.5V" }, "sig": "srv2.S", "gnd": "srv2.G", "pwm": true, "names": { "sw": "Servo D4", "sig": "Servo D6 S", "gnd": "−" }, "settings": cat(vec![grbl_sp(), json!(["SPINDLE_PWM_ON_D6 (config.h)"])]) },
  "sienci-slb": { "side": "top", "sw": { "a": "sp.EN", "b": "sp.G", "how": "module" }, "sig": "sp.PWM", "gnd": "sp.G", "pwm": true, "names": { "sw": "SPINDLE EN", "sig": "SPINDLE PWM", "gnd": "GND" }, "settings": cat(vec![grbl_sp(), json!(["$16", "$33=1000"])]) },
})
}

fn lathe_hookup(b: &Value) -> Value {
    let all = lathe_out();
    let o = &all[txt(b, "id")];
    if o.is_null() {
        return json!({ "comp": "lathe", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.lathe" });
    }
    let (s, sw, names) = (&o["side"], &o["sw"], &o["names"]);
    let how = txt(sw, "how");
    let mut parts = relay_and_iso(o);
    push(&mut parts, json!({ "id": "yy", "kind": "yy", "name": "", "side": s, "outer": true, "pins": [], "outerPins": ["COM", "F", "SV", "0V"], "wires": [{ "from": "COM", "to": "@srel.11", "color": ORG }, { "from": "F", "to": "@srel.14", "color": ORG }, { "from": "SV", "to": "@iso.OUT+", "color": ORG }, { "from": "0V", "to": "@iso.OUT−", "color": ORG }] }));
    let m8 = o["m8"] == true;
    let pwm = if o["pwm"] == true { "wr.s.lat.pwm" } else { "wr.s.lat.v10" };
    json!({
        "comp": "lathe", "parts": parts,
        "steps": cat(vec![
            json!([{ "k": "wr.s.lat.1" }, { "k": format!("wr.s.lat.sw.{how}"), "p": { "sw": names["sw"] } }, { "k": "wr.s.lat.contact" }, { "k": pwm, "p": { "sig": names["sig"], "gnd": names["gnd"] } }, { "k": "wr.s.lat.sv" }]),
            if m8 { json!([{ "k": "wr.s.lat.m8" }]) } else { json!([]) },
            json!([{ "k": "wr.s.lat.stop" }, { "k": "wr.s.lat.test" }, { "k": "wr.s.lat.hand" }]),
        ]),
        "notes": cat(vec![json!([{ "k": "wr.n.yy.hot" }, { "k": "wr.n.yy.ver" }, { "k": "wr.n.yy.test" }]), keys(&o["notes"])]),
        "pro": [{ "k": "wr.p.lat" }],
        "settings": if m8 { cat(vec![o["settings"].clone(), json!(["M8 / M9"])]) } else { o["settings"].clone() }
    })
}

/// Koppelrelais (Ein/Aus) und Trennwandler (Drehzahl) an den Ausgängen aus lathe_out(): die Klemmen des Geräts dahinter
/// (Drehbank-Regler, Frequenzumrichter) hängen nur an Relais-Kontakt 11/14 und an OUT+/OUT− des Trennwandlers
fn relay_and_iso(o: &Value) -> Value {
    let (s, sw) = (&o["side"], &o["sw"]);
    let how = txt(sw, "how");
    let mut parts = or_list(&o["extra"]);
    let mut rel = json!({ "id": "srel", "kind": "srel", "name": "", "side": s, "pins": ["A1", "A2"], "outerPins": ["11", "14"], "wires": [] });
    if how == "coil" {
        push(&mut rel["wires"], json!({ "from": "A1", "to": sw["a"], "color": RED }));
        push(&mut rel["wires"], json!({ "from": "A2", "to": sw["b"], "color": BLACK }));
    } else {
        let plus = if how == "contact" { sw["a"].clone() } else { json!("@relay.COM") };
        push(&mut parts, json!({ "id": "psu", "kind": "psu", "name": "24 V", "side": s, "pins": ["+", "-"], "wires": [{ "from": "+", "to": plus, "color": RED }] }));
        if how == "contact" {
            push(&mut rel["wires"], json!({ "from": "A1", "to": sw["b"], "color": RED }));
        } else {
            relay_module(&mut parts, s, sw);
            push(&mut rel["wires"], json!({ "from": "A1", "to": "@relay.NO", "color": RED }));
        }
        push(&mut rel["wires"], json!({ "from": "A2", "to": "@psu.-", "color": BLACK }));
    }
    push(&mut parts, rel);
    if o["pwm"] == true {
        // PWM-Boards: ein Trennverstärker mit verstärkter Isolierung nimmt nur 0–10 V (z. B. Phoenix MINI MCR-2-UI-UI) –
        // davor auf der Board-Seite ein einfacher PWM-zu-0–10-V-Wandler (ohne Trennung), versorgt vom 24-V-Netzteil
        if !items(&parts).iter().any(|p| p["id"] == "psu") {
            push(&mut parts, json!({ "id": "psu", "kind": "psu", "name": "24 V", "side": s, "pins": ["+", "-"], "wires": [] }));
        }
        // Versorgung und PWM zeigen zum Board/Netzteil, der Ausgang nach außen; der Trennverstärker hat Ein- und Ausgang außen,
        // so laufen die Drähte Wandler → Trennverstärker → Gerät kurz über den Teilen statt um sie herum (OUT− links: die beiden
        // Bögen liegen ineinander statt sich zu kreuzen)
        push(&mut parts, json!({ "id": "pwm", "kind": "vfd", "name": "", "side": s, "pins": ["PWM", "GND", "+24V", "0V"], "outerPins": ["OUT−", "OUT+"],
            "wires": [{ "from": "PWM", "to": o["sig"], "color": VIO }, { "from": "GND", "to": o["gnd"], "color": BLACK }, { "from": "+24V", "to": "@psu.+", "color": RED }, { "from": "0V", "to": "@psu.-", "color": BLACK }] }));
        push(&mut parts, json!({ "id": "iso", "kind": "iso", "name": "", "side": s, "pins": [], "outerPins": ["IN+", "IN−", "OUT+", "OUT−"], "wires": [{ "from": "IN+", "to": "@pwm.OUT+", "color": VIO }, { "from": "IN−", "to": "@pwm.OUT−", "color": BLACK }] }));
    } else {
        push(&mut parts, json!({ "id": "iso", "kind": "iso", "name": "", "side": s, "pins": ["IN+", "IN−"], "outerPins": ["OUT+", "OUT−"], "wires": [{ "from": "IN+", "to": o["sig"], "color": VIO }, { "from": "IN−", "to": o["gnd"], "color": BLACK }] }));
    }
    parts
}

/* Frässpindel 2,2 kW (VEVOR, luftgekühlt, ER20) am Frequenzumrichter VEVOR AT1-2200X – an ein CNC-Board.
 * Quellen: VEVOR-Handbuch AT1-2200X (Klemmen S. 4–7, Parameter S. 9–15) und VEVOR-Handbuch der Spindel
 * (JST-JGF-…: Adern 1/2/3 = U/V/W, 4 = Erde; luftgekühlt 24000 U/min nie unter 20000 U/min = 333 Hz).
 * Start nur über X4–COM (ab Werk „Vorwärts“, P53 = 5), Drehzahl über VL1 (0–5/10 V) gegen COM. Ob die Steuerklemmen
 * vom Netz getrennt sind, steht nicht im Handbuch: deshalb wie beim Drehbank-Regler nur über Koppelrelais und Trennwandler.
 * Boards ohne eigenen Ein/Aus-Ausgang (m8 in lathe_out) bekommen keinen Plan: beim Fräsen gibt es kein Ein/Aus über M8.
 */
fn vevor_hookup(b: &Value) -> Value {
    let all = lathe_out();
    let o = &all[txt(b, "id")];
    if o.is_null() {
        return json!({ "comp": "vevorSp", "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": "wr.u.vevor" });
    }
    // Shields und DLC32: Ein/Aus über den Kühlmittel-Ausgang, beim Fräsen mit der Einstellung „Umrichter über M8“ (spindlestart.rs)
    let m8 = o["m8"] == true;
    let (s, sw, names) = (&o["side"], &o["sw"], &o["names"]);
    let mut parts = relay_and_iso(o);
    push(&mut parts, json!({ "id": "at1", "kind": "at1", "name": "", "side": s, "outer": true, "pins": [], "outerPins": ["X4", "COM", "VL1"],
        "wires": [{ "from": "X4", "to": "@srel.14", "color": ORG }, { "from": "COM", "to": "@srel.11", "color": ORG }, { "from": "VL1", "to": "@iso.OUT+", "color": ORG }, { "from": "COM", "to": "@iso.OUT−", "color": ORG }] }));
    let pwm = if o["pwm"] == true { "wr.s.vv.pwm" } else { "wr.s.vv.v10" };
    // Drehzahlen der Spindel statt der Drehbank (2000 U/min) in den Einstellungen des Boards
    let set = list(items(&o["settings"]).iter().filter_map(Value::as_str).map(|x| json!(if x == "$30" { "$30=24000".to_string() } else { x.replace(" 2000=100%", " 24000=100%") })));
    json!({
        "comp": "vevorSp", "parts": parts,
        "steps": cat(vec![
            json!([{ "k": "wr.s.vv.1" }, { "k": format!("wr.s.lat.sw.{}", txt(sw, "how")), "p": { "sw": names["sw"] } }, { "k": "wr.s.vv.contact" },
                { "k": pwm, "p": { "sig": names["sig"], "gnd": names["gnd"] } }, { "k": "wr.s.vv.vl1" }]),
            if m8 { json!([{ "k": "wr.s.vv.m8" }]) } else { json!([]) },
            json!([{ "k": "wr.s.vv.wait" }, { "k": "wr.s.vv.stop" }, { "k": if m8 { "wr.s.vv.testM8" } else { "wr.s.vv.test" } }]),
        ]),
        "notes": cat(vec![json!([{ "k": "wr.n.at1.hot" }, { "k": "wr.n.at1.air" }, { "k": "wr.n.at1.test" }]), keys(&o["notes"])]),
        "pro": [{ "k": "wr.p.at1" }],
        "settings": cat(vec![set, if m8 { json!(["M8 / M9", "P10=2", "P11=2"]) } else { json!(["P10=2", "P11=2"]) }])
    })
}

/* VEVOR-Umrichter ohne Trennverstärker: zwei Drehzahlen aus dem S-Wert, nur mit zwei Koppelrelais (PiBot V5.88 Ultra).
 * Relais 1 (MOS4 = enable_pin) schließt X4–COM = Start. Relais 2 (MOS5 = output_pin) schließt X1–COM = feste Stufe 1 (P27),
 * offen gilt die Hauptfrequenz (P26). „speed_map“ ist eine Treppe: unter S22000 0 %, ab S22000 100 % – FluidNC rechnet zwischen
 * zwei Einträgen gerade, bei ganzen S-Werten gibt es dazwischen also nichts (Spindle.cpp, setupSpeeds/mapSpeed, gelesen 23.12.2026).
 * Der Lüfter der Spindel erlaubt nur 20000–24000 U/min, zwei Stufen decken das ab. Ob die Stufen mit P10 = 0 gehen, sagt das
 * Handbuch nicht (S. 6, 9–14). Nicht an echten Geräten getestet.
 */
fn vevor_two_hookup() -> Value {
    let rel = |id: &str, n: &str, conn: &str, io: &str| {
        json!({ "id": id, "kind": "srel", "name": n, "side": "right", "pins": ["A1", "A2"], "outerPins": ["11", "14"],
            "wires": [{ "from": "A1", "to": format!("{conn}.V"), "color": RED }, { "from": "A2", "to": format!("{conn}.{io}"), "color": BLACK }] })
    };
    json!({
        "comp": "vevorTwo",
        "parts": [
            rel("srel", "1", "m4", "4"), rel("srel2", "2", "m5", "5"),
            { "id": "at1", "kind": "at1", "name": "", "side": "right", "outer": true, "pins": [], "outerPins": ["X4", "COM", "X1"],
                "wires": [{ "from": "X4", "to": "@srel.14", "color": ORG }, { "from": "COM", "to": "@srel.11", "color": ORG },
                    { "from": "COM", "to": "@srel2.11", "color": ORG }, { "from": "X1", "to": "@srel2.14", "color": ORG }] }
        ],
        "steps": [{ "k": "wr.s.vv.1" }, { "k": "wr.s.v2.start", "p": { "sw": "MOS4 (Vmot / io4−)" } }, { "k": "wr.s.v2.speed", "p": { "sw": "MOS5 (Vmot / io5−)" } },
            { "k": "wr.s.v2.relay" }, { "k": "wr.s.v2.par" }, { "k": "wr.s.v2.yaml" }, { "k": "wr.s.vv.wait" }, { "k": "wr.s.vv.stop" }, { "k": "wr.s.v2.test" }],
        "notes": [{ "k": "wr.n.at1.hot" }, { "k": "wr.n.at1.air" }, { "k": "wr.n.v2.steps" }, { "k": "wr.n.v2.test" }, { "k": "wr.n.at1.test" }],
        "pro": [{ "k": "wr.p.v2" }],
        "settings": ["10V:", "output_pin: gpio.5", "enable_pin: gpio.4", "speed_map: 0=0% 21999=0% 22000=100% 24000=100%",
            "coolant/flood_pin: NO_PIN", "coolant/mist_pin: NO_PIN", "P10=0", "P11=2", "P26=333", "P27=400"]
    })
}

// =====================================================================
// Frequenzumrichter VEVOR AT1-2200X (1 × 220–240 V rein, 3 × 220 V raus, 0–400 Hz) mit der VEVOR-Spindel 2,2 kW.
// Klemmen nach dem VEVOR-Handbuch: Netz/Motor „GND L N W V U“ (Bild S. 4), Steuerklemmen in der Reihenfolge der Tabelle S. 5
// (die echte Reihenfolge auf dem Gerät zeigt das Handbuch nicht). Nicht an einem echten Umrichter getestet.
// =====================================================================
fn at1() -> Value {
    json!({
  "id": "vevor-at1-2200x", "name": "VEVOR AT1-2200X (2,2 kW)", "maker": "VEVOR", "mcu": "VFD", "fw": "wr.fw.at1", "source": "wr.src.at1", "volt": "220–240 V AC", "w": 440, "h": 460, "inputs": "avr5", "only": true,
  "pcb": { "fill": "#2a3440", "edge": "#161c23" },
  "holes": [{ "x": 22, "y": 22, "r": 8 }, { "x": 418, "y": 22, "r": 8 }, { "x": 22, "y": 438, "r": 8 }, { "x": 418, "y": 438, "r": 8 }],
  "conns": [
    { "id": "main", "label": "AC IN · MOTOR", "x": 120, "y": 70, "dir": "h", "labelPos": "below", "pitch": 40, "style": "screw", "body": "#5aa02c",
      "pins": [{ "k": "GND", "label": "GND" }, { "k": "L", "label": "L" }, { "k": "N", "label": "N" }, { "k": "W", "label": "W" }, { "k": "V", "label": "V" }, { "k": "U", "label": "U" }] },
    { "id": "ctl", "label": "", "x": 51, "y": 405, "dir": "h", "labelPos": "above", "pitch": 26, "style": "screw", "body": "#5aa02c",
      "pins": [{ "k": "15V", "label": "15V" }, { "k": "X6", "label": "X6" }, { "k": "X5", "label": "X5" }, { "k": "X4", "label": "X4" }, { "k": "X3", "label": "X3" }, { "k": "X2", "label": "X2" }, { "k": "X1", "label": "X1" },
        { "k": "COM", "label": "COM" }, { "k": "VL1", "label": "VL1" }, { "k": "SP1", "label": "SP1" }, { "k": "5V", "label": "5V" }, { "k": "TC", "label": "TC" }, { "k": "TB", "label": "TB" }, { "k": "TA", "label": "TA" }] },
  ],
  "deco": [
    { "kind": "chip", "x": 150, "y": 150, "w": 140, "h": 50, "label": "8.8.8.8" },
    { "kind": "chip", "x": 150, "y": 225, "w": 140, "h": 90, "label": "PRG ▲ ▼ ◀ RUN STOP" },
    { "kind": "text", "x": 135, "y": 120, "w": 170, "h": 20, "label": "VEVOR AT1-2200X", "size": 14 },
  ],
  "hookups": {}
})
}
fn at1_hookups() -> Value {
    json!({ "vevorSp": {
    "comp": "vevorSp",
    "parts": [
      { "id": "nvr", "kind": "nvr", "name": "", "side": "left", "pins": ["1", "2"], "outerPins": ["L", "N"], "wires": [{ "from": "1", "to": "main.L", "color": BRN }, { "from": "2", "to": "main.N", "color": BLU }] },
      { "id": "spm", "kind": "spm", "name": "", "side": "right", "pins": ["1", "2", "3", "4"], "wires": [{ "from": "1", "to": "main.U", "color": ORG }, { "from": "2", "to": "main.V", "color": ORG }, { "from": "3", "to": "main.W", "color": ORG }, { "from": "4", "to": "main.GND", "color": GRN }] },
      { "id": "srel", "kind": "srel", "name": "", "side": "bottom", "pins": ["11", "14"], "outerPins": ["A1", "A2"], "wires": [{ "from": "11", "to": "ctl.COM", "color": ORG }, { "from": "14", "to": "ctl.X4", "color": ORG }] },
      { "id": "iso", "kind": "iso", "name": "", "side": "bottom", "pins": ["OUT+", "OUT−"], "outerPins": ["IN+", "IN−"], "wires": [{ "from": "OUT+", "to": "ctl.VL1", "color": ORG }, { "from": "OUT−", "to": "ctl.COM", "color": ORG }] },
    ],
    "steps": list((1..=6).map(|i| json!({ "k": format!("wr.s.at1.{i}") }))),
    "notes": [{ "k": "wr.n.at1.hot" }, { "k": "wr.n.at1.order" }, { "k": "wr.n.at1.air" }, { "k": "wr.n.at1.test" }],
    "pro": [{ "k": "wr.p.at1" }],
    "settings": ["P00=220", "P01=400", "P02=110", "P03=200", "P06=400", "P07=333", "P10=2", "P11=2", "P21=3000", "P53=5", "P65=1"]
  } })
}

/// Text-Schlüssel „worauf beim Kauf achten“ für ein Bauteil im Plan (Liste „Teile und Einkauf“)
pub fn buy_key(kind: &str, name: &str) -> String {
    match kind {
        "relay" if name == "SSR" => "wr.buy.relay.ssr".to_string(),
        // Teile der Drehbank selbst
        "yy" | "bldc" | "pot" | "rsw" | "tacho" => "wr.buy.have".to_string(),
        _ => format!("wr.buy.{kind}"),
    }
}

/// Kauf-Beispiele: nur Teile, deren Daten beim Hersteller nachgelesen sind (Stand 12.12.2026):
/// - Phoenix Contact PLC-RSC- 24DC/21AU (2966265): „Sichere Trennung zwischen Spulen- und Kontaktseite“, Bemessungsisolationsspannung
///   250 V, Stoßspannung 6 kV, Prüfspannung Wicklung/Kontakt 4 kV AC, Eingang 24 V DC mit Freilauf- und Verpolschutzdiode,
///   Kontakt AgSnO hartvergoldet ab 1 mA (24 V) – für Steuereingänge. PLC-RSC- 24DC/21 (2966171): gleiche Trennung, ohne Gold – für Lasten (Ventil)
/// - Phoenix Contact MINI MCR-2-UI-UI (2902037): 3-Wege-Trennung, verstärkte Isolierung, 300 Veff, Prüfspannung 3 kV AC, IEC/EN 61010-1,
///   Ein-/Ausgang per DIP (u. a. 0–10 V, 0–5 V), Versorgung 24 V DC (9,6–30 V), Spannungseingang > 1000 kΩ, Spannungsausgang ≥ 10 kΩ Last
/// - Mean Well LRS-350-24 (Katalog): 24 V, 0–14,6 A
pub fn buy_examples(kind: &str, name: &str) -> &'static [&'static str] {
    match kind {
        "srel" => &["Phoenix Contact PLC-RSC- 24DC/21AU (2966265)", "Phoenix Contact PLC-RSC- 24DC/21 (2966171)"],
        "iso" => &["Phoenix Contact MINI MCR-2-UI-UI (2902037)"],
        "psu" if name.is_empty() || name.contains("24") => &["Mean Well LRS-350-24 (24 V, 14,6 A)"],
        _ => &[],
    }
}

/// Relaismodul 5 V an einem Logik-Ausgang (Versorgung vom Board oder eigenes 5-V-Netzteil)
fn relay_module(parts: &mut Value, s: &Value, sw: &Value) {
    let own = sw["vcc"].is_null();
    let vcc = if own { json!("@psu5.+") } else { sw["vcc"].clone() };
    push(parts, json!({ "id": "relay", "kind": "relay", "name": "5 V", "side": s, "pins": ["IN", "GND", "VCC"], "wires": [{ "from": "IN", "to": sw["a"], "color": GRN }, { "from": "GND", "to": sw["b"], "color": BLACK }, { "from": "VCC", "to": vcc, "color": RED }] }));
    if own {
        push(parts, json!({ "id": "psu5", "kind": "psu", "name": "5 V", "side": s, "pins": ["+", "-"], "wires": [{ "from": "-", "to": sw["b"], "color": BLACK }] }));
    }
}

/* Werkzeugwechsler: Ventil der Spannzange an einem freien Ausgang (M64/M65). Nur Boards mit belegtem freien Ausgang.
 * Das Ventil hat immer einen eigenen 24-V-Kreis: Druckschalter, Umrichter-Kontakt „Frequenz null“ und Koppelrelais in Reihe.
 * Ohne Strom oder Luft spannen die Federn. Nie über Kühlung oder Spindel-Ausgang.
 */
fn fnc_out(pin: &str) -> Value {
    json!(["user_outputs:", format!("digital0_pin: {}", pin), "M64 P0 / M65 P0"])
}

fn atc_out() -> Value {
    json!({
  "mks-dlc32-max": { "side": "top", "sw": { "a": "air.+", "b": "air.-", "how": "coil" }, "name": "+AIR− (IO1)", "hal": "wr.s.atc.max", "settings": ["$PINS", "M64 P… / M65 P…"], "notes": ["wr.n.atc.max"] },
  "btt-skr-pro": { "side": "bottom", "sw": { "a": "heat1.+", "b": "heat1.-", "how": "coil" }, "name": "HEAT1 (PD14)", "hal": "wr.s.atc.skr", "settings": ["$PINS", "M64 P… / M65 P…"], "notes": ["wr.n.skr.out"] },
  "pibot-v496-pro": { "side": "top", "sw": { "a": "relay.COM", "b": "relay.NO", "how": "contact" }, "name": "RELAY COM / NO (⑬)", "settings": fnc_out("gpio.26"), "notes": ["wr.n.atc.pb"] },
  "pibot-v588-ultra": { "side": "left", "sw": { "a": "extra.10", "b": "extra.G", "how": "module", "vcc": "rs485.5V" }, "name": "EXTRA IO 10", "settings": fnc_out("gpio.10"), "notes": ["wr.n.pu.io"] },
  "btt-rodent": { "side": "top", "sw": { "a": "mos2.V", "b": "mos2.S", "how": "coil" }, "name": "V-MOS V+ / P-02", "settings": fnc_out("gpio.2"), "notes": ["wr.n.rod.vmos"],
    "extra": [{ "id": "psuv", "kind": "psu", "name": "12–24 V", "side": "left", "pins": ["+", "-"], "wires": [{ "from": "+", "to": "vmos.+", "color": RED }, { "from": "-", "to": "vmos.-", "color": BLACK }] }] },
  "6pack": { "side": "top", "sw": { "a": "o3.3", "b": "o3.G", "how": "module" }, "name": "#3 · 3 (IO16)", "settings": fnc_out("gpio.16") },
  "6pack-int": { "side": "top", "sw": { "a": "o3.3", "b": "o3.G", "how": "module" }, "name": "#3 · 3 (IO16)", "settings": fnc_out("gpio.16") },
  "jackpot": { "side": "top", "sw": { "a": "mos.V2", "b": "mos.16", "how": "coil" }, "name": "MOSFET gpio.16", "settings": fnc_out("gpio.16"), "notes": ["wr.n.jp.mos"] },
  "jackpot3": { "side": "right", "sw": { "a": "o27h.+", "b": "o27h.-", "how": "coil" }, "name": "24 V 27 (+ / −)", "settings": fnc_out("gpio.27"), "notes": ["wr.n.jp3.out"] },
})
}

/// Warum es den Plan auf den anderen Boards nicht gibt
fn atc_no(id: &str) -> &'static str {
    match id {
        "openbuilds-bbx32" => "wr.u.atc.bbx",
        "sienci-slb" => "wr.u.atc.slb",
        "mks-dlc32-v21" => "wr.u.atc.dlc",
        _ => "wr.u.atc",
    }
}

fn atc_hookup(b: &Value, diy: bool) -> Value {
    let comp = if diy { "atcDiy" } else { "atc" };
    let all = atc_out();
    let o = &all[txt(b, "id")];
    if o.is_null() {
        return json!({ "comp": comp, "parts": [], "steps": [], "notes": [], "pro": [], "settings": [], "unavailable": atc_no(txt(b, "id")) });
    }
    let (s, sw) = (&o["side"], &o["sw"]);
    let how = txt(sw, "how");
    let mut parts = or_list(&o["extra"]);
    let mut rel = json!({ "id": "srel", "kind": "srel", "name": "", "side": s, "pins": ["A1", "A2"], "outerPins": ["11", "14"], "wires": [] });
    let mut psu = json!({ "id": "psu", "kind": "psu", "name": "24 V", "side": s, "pins": ["+", "-"], "wires": [] });
    if how == "coil" {
        rel["wires"] = json!([{ "from": "A1", "to": sw["a"], "color": RED }, { "from": "A2", "to": sw["b"], "color": BLACK }]);
    } else if how == "contact" {
        psu["wires"] = json!([{ "from": "+", "to": sw["a"], "color": RED }]);
        rel["wires"] = json!([{ "from": "A1", "to": sw["b"], "color": RED }, { "from": "A2", "to": "@psu.-", "color": BLACK }]);
    } else {
        relay_module(&mut parts, s, sw);
        psu["wires"] = json!([{ "from": "+", "to": "@relay.COM", "color": RED }]);
        rel["wires"] = json!([{ "from": "A1", "to": "@relay.NO", "color": RED }, { "from": "A2", "to": "@psu.-", "color": BLACK }]);
    }
    push(&mut parts, psu);
    push(&mut parts, rel);
    // Ventilkreis: 24 V → Druckschalter → „Frequenz null“ → Koppelrelais → Ventil → 0 V
    push(&mut parts, json!({ "id": "psw", "kind": "psw", "name": "", "side": s, "outer": true, "pins": [], "outerPins": ["1", "2"], "wires": [{ "from": "1", "to": "@psu.+", "color": RED }, { "from": "2", "to": "@vfr.C", "color": RED }] }));
    push(&mut parts, json!({ "id": "vfr", "kind": "vfr", "name": "", "side": s, "outer": true, "pins": [], "outerPins": ["C", "NO", "RUN"], "wires": [{ "from": "NO", "to": "@srel.11", "color": RED }] }));
    push(&mut parts, json!({ "id": "valve", "kind": "valve", "name": "24 V", "side": s, "outer": true, "pins": [], "outerPins": ["+", "-"], "wires": [{ "from": "+", "to": "@srel.14", "color": RED }, { "from": "-", "to": "@psu.-", "color": BLACK }] }));
    // Startkreis der Spindel: nur wenn gespannt (Kontakt in Reihe)
    push(&mut parts, json!({ "id": "clamp", "kind": "clamp", "name": "", "side": s, "outer": true, "pins": [], "outerPins": ["1", "2"], "wires": [{ "from": "1", "to": "@vfr.RUN", "color": YEL }, { "from": "2", "to": "@runc.14", "color": YEL }] }));
    push(&mut parts, json!({ "id": "runc", "kind": "runc", "name": "", "side": s, "outer": true, "pins": [], "outerPins": ["14"], "wires": [] }));
    let k = if diy { "wr.s.atd." } else { "wr.s.atc." };
    json!({
        "comp": comp, "parts": parts,
        "steps": [{ "k": "wr.s.atc.1" }, { "k": format!("{k}kind") }, { "k": format!("wr.s.lat.sw.{how}"), "p": { "sw": o["name"] } }, { "k": "wr.s.atc.chain" }, { "k": "wr.s.atc.zero" }, { "k": format!("{k}clamp") }, { "k": format!("{k}valve") },
            { "k": o["hal"].as_str().unwrap_or("wr.s.atc.fnc") }, { "k": "wr.s.atc.app" }, { "k": "wr.s.atc.test" }],
        "notes": cat(vec![json!([{ "k": "wr.n.atc.hot" }, { "k": "wr.n.atc.boot" }, { "k": "wr.n.atc.test" }]), keys(&o["notes"])]),
        "pro": [{ "k": "wr.p.atc.1" }, { "k": "wr.p.atc.2" }],
        "settings": o["settings"]
    })
}

/// Einstellungen der Y- und der Drehachsen sowie Treiber-Busse fallen bei der Drehbank weg
fn lathe_drops(x: &str) -> bool {
    let first_yabc = x.starts_with(['y', 'a', 'b', 'c']) && matches!(x.as_bytes().get(1), Some(b' ' | b':'));
    first_yabc
        || ["axes/y", "axes/a", "axes/b", "axes/c"].iter().any(|p| x.contains(p))
        || ["uart1", "i2so", "spi:"].iter().any(|p| x.starts_with(p))
}

/// Drehbank: X (Planschlitten) und Z (Bettschlitten) mit Endschaltern, Netzteil und Not-Aus – aus den Plänen des Boards zusammengestellt
fn lathe_axes_hookup(b: &Value, h: &Value) -> Value {
    let pick = |comp: &str, kind: &str| list(items(&h[comp]["parts"]).iter().filter(|p| p["kind"] == kind && (p["name"] == "X" || p["name"] == "Z")).cloned());
    let estop = &h["estop"]["parts"];
    let power = if items(estop).iter().any(|p| p["kind"] == "psu") { estop } else { &h["psu"]["parts"] };
    let mset = items(&h["motors"]["settings"]);
    let fnc = mset.iter().any(|x| x.as_str().is_some_and(|x| x.contains("axes/")));
    let first = list(items(&h["limits"]["steps"]).iter().take(1).cloned());
    let keep_lim = |x: &str| x.starts_with("x/motor0") || x.starts_with("z/motor0") || x.starts_with("z:") || x.contains("hard_limits");
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    json!({
        "comp": "latheAxes",
        "parts": cat(vec![or_list(power), pick("motors", "motor"), pick("limits", "switch")]),
        "steps": cat(vec![
            json!([{ "k": "wr.s.psu.1" }, { "k": "wr.s.lax.psu", "p": { "volt": b["volt"] } }, { "k": "wr.s.mot.1" }, { "k": "wr.s.lax.mot" }, { "k": "wr.s.mot.3" }]),
            first,
            json!([{ "k": "wr.s.lax.lim" }, { "k": "wr.s.lim.2" },
                { "k": "wr.s.lax.dir" }, { "k": "wr.s.lax.steps" }, { "k": if fnc { "wr.s.lax.homeF" } else { "wr.s.lax.homeG" } }, { "k": "wr.s.lax.stop" }, { "k": "wr.s.lax.app" }]),
        ]),
        "notes": cat(vec![
            json!([{ "k": if !h["extdrv"].is_null() && h["extdrv"]["unavailable"].is_null() { "wr.n.lax.ext" } else { "wr.n.lax.noext" } }, { "k": "wr.n.lax.emc" }]),
            h["motors"]["notes"].clone(),
            or_list(&h["limits"]["notes"]),
        ]),
        "pro": [{ "k": "wr.p.lax" }],
        "settings": if fnc {
            cat(vec![
                list(mset.iter().filter(|x| !lathe_drops(&text(x))).cloned()),
                json!(["axes/z", "steps_per_mm", "max_rate_mm_per_min", "acceleration_mm_per_sec2"]),
                list(items(&h["limits"]["settings"]).iter().filter(|x| keep_lim(&text(x))).cloned()),
            ])
        } else {
            json!(["$100 / $102", "$110 / $112", "$120 / $122", "$3", "$130 / $132", "$5", "$21=1", "$22=0"])
        }
    })
}

/// Alle Boards mit ihren Plänen (einmal gebaut)
pub fn boards() -> &'static Vec<Value> {
    static ALL: OnceLock<Vec<Value>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = vec![
            shield(), shield_v4(), dlc21(), dlc_max(), pibot(), pibot_ultra(), ruida6445(), ruida6442(), six_pack(), six_pack_int(), jackpot(),
            jackpot3(), ramps(), skt_pro(), rodent(), bb4x(), bbx32(), slb(), yy600(), at1(),
        ];
        for b in all.iter_mut() {
            let only = b["only"] == true;
            let mut h = if !only { hookups_for(b) } else if b["id"] == "yy-600d" { yy_hookups() } else { at1_hookups() };
            if !only && b["maker"] != "Ruida" {
                h["latheAxes"] = lathe_axes_hookup(b, &h);
                h["lathe"] = lathe_hookup(b);
                h["vevorSp"] = vevor_hookup(b);
                if b["id"] == "pibot-v588-ultra" {
                    h["vevorTwo"] = vevor_two_hookup();
                }
                h["atc"] = atc_hookup(b, false);
                h["atcDiy"] = atc_hookup(b, true);
            }
            b["hookups"] = h;
        }
        all
    })
}

/// Board zur Kennung (unbekannt: das erste)
pub fn board(id: &str) -> &'static Value {
    boards().iter().find(|b| b["id"] == id).unwrap_or(&boards()[0])
}

// =====================================================================
// Induktive Sensoren (NPN/PNP, 3 Drähte) statt Schalter bzw. Längensensor
// =====================================================================

const BRN: &str = "#8b5a2b";

struct Chan {
    n: String,
    side: Value,
    sig: String,
    gnd: String,
    sw: String,
    five: String,
}

/// Baut aus der normalen Verdrahtung (erster Draht = Signal, zweiter = GND) die Verdrahtung mit induktiven Sensoren:
///   - direkt: Sensor an den Stecker – PiBot (SW-VCC), Ruida (eigenes Netzteil) oder 5-V-NPN an 5V/GND/S
///   - Modul: Optokoppler-/Pegelmodul (12/24 V → Board) dazwischen; der Ausgang schaltet nach GND,
///     ans Board kommen nur OUT und GND (der Pull-up des Boards liefert HIGH – nie die Sensor-Spannung an S)
/// Bei Endschaltern ersetzt der Sensor die Schalter, beim Taster den Werkzeuglängensensor (Tastplatte bleibt).
pub fn sensor_hookup(b: &Value, base: &Value, typ: &str, volt: f64) -> Value {
    let repl = if base["comp"] == "limits" { "switch" } else { "wls" };
    let src: Vec<&Value> = items(&base["parts"]).iter().filter(|p| p["kind"] == repl).collect();
    if src.is_empty() {
        return base.clone();
    }
    let inp = txt(b, "inputs");
    let npn = typ == "npn";
    // PiBot and Rodent: sensor supply on the connector ("V" pin, voltage set by jumper)
    let bb = inp == "bbx" || inp == "bb4x";
    let pb = inp == "pb496" || inp == "pb588" || inp == "btt" || bb;
    if typ == "pnp" && inp == "ruida" {
        return with(base.clone(), json!({ "parts": [], "unavailable": "wr.sen.u.rdpnp" }));
    }
    let conn = |r: &str| items(&b["conns"]).iter().find(|c| c["id"] == r.split('.').next().unwrap_or(""));
    let has = |c: Option<&Value>, k: &str| c.is_some_and(|c| items(&c["pins"]).iter().any(|x| x["k"] == k));
    let has_conn = |id: &str| conn(id).is_some();
    let five_fallback = if has_conn("v5") { "v5.5V" } else if has_conn("uart") { "uart.5V" } else { "" };
    let ch: Vec<Chan> = src
        .iter()
        .map(|p| {
            let (sig, gnd) = (txt(&p["wires"][0], "to").to_string(), txt(&p["wires"][1], "to").to_string());
            let c = conn(&sig);
            let id = c.map(|c| txt(c, "id")).unwrap_or("");
            let sw = if pb && has(c, "V") { format!("{id}.V") } else { String::new() };
            let five = if has(c, "5V") { format!("{id}.5V") } else { five_fallback.to_string() };
            let name = txt(p, "name");
            Chan { n: if name.is_empty() { "T".into() } else { name.into() }, side: p["side"].clone(), sig, gnd, sw, five }
        })
        .collect();
    let side = src[0]["side"].clone();
    // BlackBox X32: the jumper "Limit V+" only has 5 V and 24 V – 12 V sensors go through the module
    let sw_direct = npn && pb && ch.iter().all(|c| !c.sw.is_empty()) && !(bb && volt == 12.0);
    let five_direct = npn && volt == 5.0 && !sw_direct && inp != "ruida" && ch.iter().all(|c| !c.five.is_empty());
    // eigenes Netzteil für den Sensor, Minus an GND des Eingangs (Ruida, 6-Pack-Eingangsmodul über 5 V)
    let ext_psu = npn && !five_direct && (inp == "ruida" || inp == "opto5");
    let direct = npn && (ext_psu || sw_direct || five_direct);
    let prox = |c: &Chan, wires: Value, outer: bool| json!({ "id": format!("px{}", c.n), "kind": "prox", "name": if c.n == "T" { "" } else { c.n.as_str() }, "side": c.side, "pins": ["BN", "BU", "BK"], "wires": wires, "outer": outer });
    let up = typ.to_uppercase();
    let vtxt = format!("{volt}");

    let mut parts = list(items(&base["parts"]).iter().filter(|p| p["kind"] != repl).cloned());
    if ext_psu {
        for c in &ch {
            push(&mut parts, prox(c, json!([{ "from": "BK", "to": c.sig, "color": BLACK }, { "from": "BU", "to": c.gnd, "color": BLU }, { "from": "BN", "to": "@psu.+", "color": BRN }]), false));
        }
        push(&mut parts, json!({ "id": "psu", "kind": "psu", "name": format!("{vtxt} V"), "side": side, "pins": ["+", "-"], "wires": [{ "from": "-", "to": ch[0].gnd, "color": BLACK }] }));
    } else if direct {
        for c in &ch {
            let v = if sw_direct { &c.sw } else { &c.five };
            push(&mut parts, prox(c, json!([{ "from": "BK", "to": c.sig, "color": BLACK }, { "from": "BU", "to": c.gnd, "color": BLU }, { "from": "BN", "to": v, "color": BRN }]), false));
        }
    } else {
        push(&mut parts, json!({
            "id": "mod", "kind": "opto", "name": up, "side": side,
            "pins": cat(vec![list(ch.iter().map(|c| json!(format!("OUT {}", c.n)))), json!(["GND"])]),
            "outerPins": cat(vec![list(ch.iter().map(|c| json!(format!("IN {}", c.n)))), json!(["+V", "0V"])]),
            "wires": cat(vec![list(ch.iter().map(|c| json!({ "from": format!("OUT {}", c.n), "to": c.sig, "color": YEL }))), json!([{ "from": "GND", "to": ch[0].gnd, "color": BLACK }])])
        }));
        for c in &ch {
            push(&mut parts, prox(c, json!([{ "from": "BK", "to": format!("@mod.IN {}", c.n), "color": BLACK }, { "from": "BN", "to": "@psu.+", "color": BRN }, { "from": "BU", "to": "@psu.-", "color": BLU }]), true));
        }
        push(&mut parts, json!({ "id": "psu", "kind": "psu", "name": format!("{vtxt} V"), "side": side, "outer": true, "pins": ["+", "-"],
            "wires": [{ "from": "+", "to": "@mod.+V", "color": RED }, { "from": "-", "to": "@mod.0V", "color": BLACK }] }));
    }

    let mut steps = json!([{ "k": "wr.sen.s.colors" }]);
    if ext_psu {
        push(&mut steps, json!({ "k": if inp == "ruida" { "wr.s.rd.lim.3" } else { "wr.sen.s.6p" }, "p": { "volt": vtxt } }));
        push(&mut steps, json!({ "k": "wr.sen.s.gnd" }));
    } else if sw_direct && bb {
        push(&mut steps, json!({ "k": if inp == "bbx" { "wr.sen.s.bbx" } else { "wr.sen.s.bb4x" }, "p": { "pos": if volt == 5.0 { "5V" } else { "24V" } } }));
    } else if sw_direct && inp == "btt" {
        push(&mut steps, json!({ "k": "wr.sen.s.btt", "p": { "pos": if volt == 5.0 { "+5V" } else if volt == 12.0 { "+12V" } else { "VCC" } } }));
    } else if sw_direct {
        push(&mut steps, json!({ "k": "wr.sen.s.pb", "p": { "pos": if volt == 5.0 { "5 V" } else { "Vmot" }, "jumper": if inp == "pb588" { "④" } else { "⑦" } } }));
    } else if five_direct {
        let label = conn(&ch[0].five).map(|c| txt(c, "label")).unwrap_or("");
        push(&mut steps, json!({ "k": "wr.sen.s.d5", "p": { "vcc": format!("{label} 5V").trim() } }));
    } else {
        push(&mut steps, json!({ "k": "wr.sen.s.mod.1", "p": { "volt": vtxt } }));
        push(&mut steps, json!({ "k": "wr.sen.s.mod.2" }));
        push(&mut steps, json!({ "k": "wr.sen.s.mod.3", "p": { "type": up } }));
    }
    push(&mut steps, json!({ "k": "wr.sen.s.test" }));
    if let Some(last) = items(&base["steps"]).last() {
        push(&mut steps, last.clone());
    }

    let mut notes = json!([]);
    let mut note = |on: bool, k: &str| {
        if on {
            push(&mut notes, json!({ "k": k }));
        }
    };
    note(inp == "avr5", "wr.sen.n.avr");
    note(inp == "esp33", "wr.sen.n.esp");
    note(inp == "jack", "wr.sen.n.jack");
    note(inp == "stm33", "wr.sen.n.stm");
    note(typ == "pnp", "wr.sen.n.pnp");
    note(direct && volt == 5.0, "wr.sen.n.v5");
    if sw_direct && volt != 5.0 && inp != "btt" && !bb {
        push(&mut notes, json!({ "k": "wr.sen.n.vmot", "p": { "volt": vtxt } }));
    }
    let mut note = |on: bool, k: &str| {
        if on {
            push(&mut notes, json!({ "k": k }));
        }
    };
    note(inp == "btt", "wr.sen.n.btt");
    note(inp == "bbx", "wr.sen.n.bbx");
    note(inp == "bb4x", "wr.sen.n.bb4x");
    note(inp == "btt" && sw_direct && volt == 24.0, "wr.sen.n.btt24");
    let notes = cat(vec![notes, list(items(&base["notes"]).iter().filter(|s| s["k"] != "wr.n.dlc.3pin").cloned())]);

    let diode = !direct && npn && (inp == "avr5" || inp == "esp33" || inp == "jack");
    let pro = cat(vec![base["pro"].clone(), json!([{ "k": "wr.sen.p.nc" }, { "k": "wr.sen.p.dist" }]), if diode { json!([{ "k": "wr.sen.p.diode" }]) } else { json!([]) }]);
    with(base.clone(), json!({ "parts": parts, "steps": steps, "notes": notes, "pro": pro }))
}

// =====================================================================
// STECKBARE SCHRITTMOTOR-TREIBER – Mikroschritt-Einstellung
//
// M0/M1/M2 = Jumper unter dem Treiber (CNC Shield) bzw. DIP-Schalter 1/2/3 (MKS DLC32, ON = gesteckt).
// Quellen: Datenblätter Allegro A4988, TI DRV8825, Trinamic TMC2208/TMC2209 (Standalone, MS1 = M0, MS2 = M1).
// TMC2208/2209: M2 nie stecken (dort liegt PDN/UART) – die Treiber rechnen intern auf 1/256 hoch.
// =====================================================================

pub struct Driver {
    pub id: &'static str,
    pub name: &'static str,
    /// Standard-Teiler
    pub std: u32,
    /// Teiler und Stellung von M0 M1 M2
    pub steps: &'static [(u32, [bool; 3])],
}

const O: bool = false;
const I: bool = true;
pub const DRIVERS: [Driver; 4] = [
    Driver { id: "a4988", name: "A4988", std: 16, steps: &[(1, [O, O, O]), (2, [I, O, O]), (4, [O, I, O]), (8, [I, I, O]), (16, [I, I, I])] },
    Driver { id: "drv8825", name: "DRV8825", std: 32, steps: &[(1, [O, O, O]), (2, [I, O, O]), (4, [O, I, O]), (8, [I, I, O]), (16, [O, O, I]), (32, [I, O, I])] },
    Driver { id: "tmc2208", name: "TMC2208", std: 16, steps: &[(2, [I, O, O]), (4, [O, I, O]), (8, [O, O, O]), (16, [I, I, O])] },
    Driver { id: "tmc2209", name: "TMC2209", std: 16, steps: &[(8, [O, O, O]), (16, [I, I, O]), (32, [I, O, O]), (64, [O, I, O])] },
];

pub fn driver(id: &str) -> &'static Driver {
    DRIVERS.iter().find(|d| d.id == id).unwrap_or(&DRIVERS[0])
}

impl Driver {
    /// Stellung für einen Teiler (gibt es den beim Treiber nicht: dessen Standard)
    pub fn ms(&self, div: f64) -> (u32, [bool; 3]) {
        let find = |d: f64| self.steps.iter().find(|s| f64::from(s.0) == d);
        *find(div).or_else(|| find(f64::from(self.std))).unwrap_or(&self.steps[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet, HashMap};

    const LANGS: [(&str, &str); 11] = [
        ("de", include_str!("../../src/i18n/lang/de.json")),
        ("en", include_str!("../../src/i18n/lang/en.json")),
        ("fr", include_str!("../../src/i18n/lang/fr.json")),
        ("es", include_str!("../../src/i18n/lang/es.json")),
        ("it", include_str!("../../src/i18n/lang/it.json")),
        ("nl", include_str!("../../src/i18n/lang/nl.json")),
        ("pl", include_str!("../../src/i18n/lang/pl.json")),
        ("zh", include_str!("../../src/i18n/lang/zh.json")),
        ("pt", include_str!("../../src/i18n/lang/pt.json")),
        ("cs", include_str!("../../src/i18n/lang/cs.json")),
        ("tr", include_str!("../../src/i18n/lang/tr.json")),
    ];
    fn dict() -> Vec<(&'static str, HashMap<String, String>)> {
        LANGS.iter().map(|(l, s)| (*l, serde_json::from_str(s).unwrap())).collect()
    }
    fn strs(v: &Value) -> Vec<&str> {
        items(v).iter().filter_map(Value::as_str).collect()
    }
    /// Außenklemmen (wie outer_pins in wiringpw.rs)
    fn outer(p: &Value) -> Vec<&str> {
        if p["outerPins"].is_array() {
            return strs(&p["outerPins"]);
        }
        match txt(p, "kind") {
            "relay" => vec!["COM", "NO"],
            "extdrv" => vec!["A+", "A−", "B+", "B−", "VCC", "GND"],
            "vfd" => vec!["+24V", "0V", "AVI", "ACM"],
            "lpsu" => vec!["AC L", "AC N", "Anode", "Kathode"],
            _ => vec![],
        }
    }
    /// alle Verdrahtungen eines Boards, auch mit induktiven Sensoren
    fn variants(b: &Value) -> Vec<(String, Value)> {
        let mut out = Vec::new();
        for c in COMPS {
            let h = &b["hookups"][c];
            if h.is_null() {
                continue;
            }
            out.push((c.to_string(), h.clone()));
            if (c == "limits" || c == "probe") && h["unavailable"].is_null() {
                for t in ["npn", "pnp"] {
                    for v in [5.0, 12.0, 24.0] {
                        out.push((format!("{c}/{t}/{v}"), sensor_hookup(b, h, t, v)));
                    }
                }
            }
        }
        out
    }
    fn of<'a>(h: &'a Value, kind: &str) -> Vec<&'a Value> {
        items(&h["parts"]).iter().filter(|p| p["kind"] == kind).collect()
    }
    fn names(h: &Value, kind: &str) -> Vec<String> {
        let mut v: Vec<String> = of(h, kind).iter().map(|p| txt(p, "name").to_string()).collect();
        v.sort();
        v
    }

    #[test]
    fn every_wire_ends_on_a_pin() {
        for b in boards() {
            for (name, h) in variants(b) {
                for p in items(&h["parts"]) {
                    for w in items(&p["wires"]) {
                        let (from, to) = (txt(w, "from"), txt(w, "to"));
                        let at = format!("{} {name} {}.{from} -> {to}", txt(b, "id"), txt(p, "id"));
                        assert!(strs(&p["pins"]).contains(&from) || outer(p).contains(&from), "start: {at}");
                        if let Some(r) = to.strip_prefix('@') {
                            let (pid, pin) = r.split_once('.').unwrap();
                            let o = items(&h["parts"]).iter().find(|x| x["id"] == pid).unwrap_or_else(|| panic!("part: {at}"));
                            assert!(strs(&o["pins"]).contains(&pin) || outer(o).contains(&pin), "part pin: {at}");
                        } else {
                            let (cid, pin) = to.split_once('.').unwrap();
                            let c = items(&b["conns"]).iter().find(|x| x["id"] == cid).unwrap_or_else(|| panic!("connector: {at}"));
                            assert!(items(&c["pins"]).iter().any(|x| x["k"] == pin), "pin: {at}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn all_text_keys_exist_in_all_languages() {
        let mut keys = BTreeSet::new();
        for b in boards() {
            keys.insert(txt(b, "fw").to_string());
            keys.insert(txt(b, "source").to_string());
            keys.insert(format!("wr.sen.in.{}", txt(b, "inputs")));
            for (_, h) in variants(b) {
                keys.insert(format!("wr.comp.{}", txt(&h, "comp")));
                if !h["unavailable"].is_null() {
                    keys.insert(txt(&h, "unavailable").to_string());
                }
                for k in ["steps", "notes", "pro"] {
                    keys.extend(items(&h[k]).iter().map(|s| txt(s, "k").to_string()));
                }
                keys.extend(items(&h["parts"]).iter().map(|p| format!("wr.part.{}", txt(p, "kind"))));
            }
        }
        for (l, d) in dict() {
            for k in &keys {
                assert!(d.get(k).is_some_and(|x| !x.is_empty()), "{l}: {k}");
            }
        }
    }

    #[test]
    fn placeholders_are_the_same_in_all_languages() {
        let ph = |s: &str| {
            let mut v: Vec<String> = s.split('{').skip(1).filter_map(|x| x.split_once('}')).map(|x| x.0.to_string()).filter(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).collect();
            v.sort();
            v
        };
        let all = dict();
        let en = &all.iter().find(|x| x.0 == "en").unwrap().1;
        for (k, v) in en.iter().filter(|x| x.0.starts_with("wr.")) {
            for (l, d) in &all {
                assert_eq!(ph(d.get(k).map(String::as_str).unwrap_or("")), ph(v), "{l}: {k}");
            }
        }
    }

    /// Drehbank-Motorregler: seine Klemmen hängen nie direkt an einem CNC-Board, immer an Koppelrelais und Trennwandler
    #[test]
    fn lathe_drive_never_touches_the_board() {
        let mut full = 0;
        for b in boards() {
            let h = &b["hookups"]["lathe"];
            if h.is_null() || b["only"] == true || !h["unavailable"].is_null() {
                continue;
            }
            full += 1;
            let id = txt(b, "id");
            let mut to: Vec<&str> = items(&of(h, "yy")[0]["wires"]).iter().map(|w| txt(w, "to")).collect();
            to.sort_unstable();
            assert_eq!(to, ["@iso.OUT+", "@iso.OUT−", "@srel.11", "@srel.14"], "{id}");
            for p in items(&h["parts"]).iter().filter(|p| p["kind"] != "yy") {
                for w in items(&p["wires"]) {
                    let (from, to) = (txt(w, "from"), txt(w, "to"));
                    let bad = ["@yy", "@srel.11", "@srel.14", "@iso.OUT"].iter().any(|x| to.starts_with(x));
                    assert!(!["11", "14", "OUT+", "OUT−"].contains(&from) && !bad, "{id}: {from} -> {to}");
                }
            }
            assert_eq!(h["notes"][0]["k"], "wr.n.yy.hot", "{id}");
            assert!(items(&h["steps"]).iter().any(|s| s["k"] == "wr.s.lat.stop"), "{id}");
        }
        assert_eq!(full, 16);
        let only: Vec<&Value> = boards().iter().filter(|b| b["only"] == true).collect();
        assert_eq!(only.len(), 2);
        assert_eq!(only[0]["id"], "yy-600d");
        assert_eq!(only[1]["id"], "vevor-at1-2200x");
        let keys: BTreeSet<&str> = only[0]["hookups"].as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, BTreeSet::from(["lathe", "latheHand"]));
        assert_eq!(only[0]["hookups"]["lathe"]["notes"][0]["k"], "wr.n.yy.hot");
    }

    /// VEVOR-Umrichter: X4/COM nur am Relais-Kontakt, VL1/COM nur am Trennwandler – nie direkt am CNC-Board.
    /// Ohne eigenen Ein/Aus-Ausgang (Shields, DLC32): Relais am Kühlmittel-Ausgang und der Schritt zur Einstellung „über M8“.
    #[test]
    fn vevor_vfd_never_touches_the_board() {
        let (mut full, mut none) = (Vec::new(), Vec::new());
        for b in boards().iter().filter(|b| b["only"] != true && b["maker"] != "Ruida") {
            let h = &b["hookups"]["vevorSp"];
            let id = txt(b, "id");
            if !h["unavailable"].is_null() {
                assert_eq!(h["unavailable"], "wr.u.vevor", "{id}");
                none.push(id);
                continue;
            }
            full.push(id);
            let mut to: Vec<String> = items(&of(h, "at1")[0]["wires"]).iter().map(|w| format!("{}>{}", txt(w, "from"), txt(w, "to"))).collect();
            to.sort_unstable();
            assert_eq!(to, ["COM>@iso.OUT−", "COM>@srel.11", "VL1>@iso.OUT+", "X4>@srel.14"], "{id}");
            for p in items(&h["parts"]).iter().filter(|p| p["kind"] != "at1") {
                for w in items(&p["wires"]) {
                    let (from, to) = (txt(w, "from"), txt(w, "to"));
                    let bad = ["@at1", "@srel.11", "@srel.14", "@iso.OUT"].iter().any(|x| to.starts_with(x));
                    assert!(!["11", "14", "OUT+", "OUT−"].contains(&from) && !bad, "{id}: {from} -> {to}");
                }
            }
            assert_eq!(h["notes"][0]["k"], "wr.n.at1.hot", "{id}");
            let set = strs(&h["settings"]);
            assert!(set.contains(&"P10=2") && set.contains(&"P11=2"), "{id}");
            assert!(!set.iter().any(|x| x.contains(" 2000=100%") || *x == "$30"), "{id}: {set:?}");
            assert!(set.iter().any(|x| *x == "$30=24000" || x.contains(" 24000=100%")), "{id}: {set:?}");
        }
        assert!(none.is_empty(), "{none:?}");
        assert_eq!(full.len(), 16);
        let mut m8: Vec<String> = boards()
            .iter()
            .filter(|b| items(&b["hookups"]["vevorSp"]["steps"]).iter().any(|s| s["k"] == "wr.s.vv.m8"))
            .map(|b| txt(b, "id").to_string())
            .collect();
        m8.sort_unstable();
        assert_eq!(m8, ["cnc-shield-v3", "mks-dlc32-max", "mks-dlc32-v21", "nano-shield-v4"]);
        // MAX: das Relais schaltet am +AIR−-Ausgang (Kühlung), die Drehzahl kommt vom Laser-TTL
        let max = &board("mks-dlc32-max")["hookups"]["vevorSp"];
        assert!(strs(&max["settings"]).contains(&"M8 / M9"));
        // Gerät selbst: Netz an L/N, Spindel 1/2/3 an U/V/W und 4 an GND, vom Board nur Relais-Kontakt und Trennwandler
        let d = board("vevor-at1-2200x");
        let keys: BTreeSet<&str> = d["hookups"].as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, BTreeSet::from(["vevorSp"]));
        let h = &d["hookups"]["vevorSp"];
        let mut all: Vec<String> = Vec::new();
        for p in items(&h["parts"]) {
            for w in items(&p["wires"]) {
                all.push(format!("{}.{}>{}", txt(p, "id"), txt(w, "from"), txt(w, "to")));
            }
        }
        all.sort_unstable();
        assert_eq!(all, ["iso.OUT+>ctl.VL1", "iso.OUT−>ctl.COM", "nvr.1>main.L", "nvr.2>main.N", "spm.1>main.U", "spm.2>main.V", "spm.3>main.W", "spm.4>main.GND", "srel.11>ctl.COM", "srel.14>ctl.X4"]);
        let set = strs(&h["settings"]);
        for p in ["P01=400", "P06=400", "P07=333", "P10=2", "P11=2", "P65=1"] {
            assert!(set.contains(&p), "{p}");
        }
    }

    /// Zwei Drehzahlen mit zwei Relais: nur Kontakte 11/14 am Umrichter, Spulen an MOS4/MOS5, keine 0–10-V-Leitung
    #[test]
    fn two_speed_plan_uses_relay_contacts_only() {
        let with: Vec<&str> = boards().iter().filter(|b| !b["hookups"]["vevorTwo"].is_null()).map(|b| txt(b, "id")).collect();
        assert_eq!(with, ["pibot-v588-ultra"]);
        let h = &board("pibot-v588-ultra")["hookups"]["vevorTwo"];
        let mut all: Vec<String> = Vec::new();
        for p in items(&h["parts"]) {
            for w in items(&p["wires"]) {
                all.push(format!("{}.{}>{}", txt(p, "id"), txt(w, "from"), txt(w, "to")));
            }
        }
        all.sort_unstable();
        assert_eq!(all, ["at1.COM>@srel.11", "at1.COM>@srel2.11", "at1.X1>@srel2.14", "at1.X4>@srel.14", "srel.A1>m4.V", "srel.A2>m4.4", "srel2.A1>m5.V", "srel2.A2>m5.5"]);
        assert_eq!(h["notes"][0]["k"], "wr.n.at1.hot");
        let set = strs(&h["settings"]);
        for x in ["output_pin: gpio.5", "enable_pin: gpio.4", "coolant/flood_pin: NO_PIN", "coolant/mist_pin: NO_PIN", "P10=0", "P11=2", "P26=333", "P27=400"] {
            assert!(set.contains(&x), "{x}");
        }
        // die Treppe: aufsteigend, S20000 = 0 %, S24000 = 100 %, dazwischen nur ein Sprung von einer Umdrehung
        let map: Vec<(i64, i64)> = set.iter().find_map(|x| x.strip_prefix("speed_map: ")).unwrap().split(' ')
            .map(|e| e.trim_end_matches('%').split_once('=').map(|(s, p)| (s.parse().unwrap(), p.parse().unwrap())).unwrap()).collect();
        assert!(map.windows(2).all(|w| w[0].0 < w[1].0 && (w[0].1 == w[1].1 || w[1].0 - w[0].0 == 1)), "{map:?}");
        let at = |s: i64| map.iter().rev().find(|e| e.0 <= s).unwrap().1;
        assert_eq!((at(0), at(20000), at(21999), at(22000), at(24000)), (0, 0, 0, 100, 100));
    }

    /// Der Relais-Ausgang von Umrichter und Drehbank ist bei manchen Boards ab Werk schon vergeben (Nebel, Kühlung, Eingang):
    /// dann sagen es Hinweis und Einstellungen, sonst liegt derselbe Pin doppelt in der config.yaml
    #[test]
    fn relay_output_is_freed_from_its_factory_job() {
        for (id, note, pin, free) in [
            ("pibot-v588-ultra", "wr.n.pu.io4", "enable_pin: gpio.4", "coolant/mist_pin: NO_PIN"),
            ("jackpot", "wr.n.jp.io2", "enable_pin: gpio.2", "coolant/flood_pin: NO_PIN"),
            ("pibot-v496-pro", "wr.n.atc.pb", "enable_pin: gpio.26", ""),
        ] {
            for c in ["vevorSp", "lathe"] {
                let h = &board(id)["hookups"][c];
                assert!(items(&h["notes"]).iter().any(|n| n["k"] == note), "{id} {c}");
                let set = strs(&h["settings"]);
                assert!(set.contains(&pin) && (free.is_empty() || set.contains(&free)), "{id} {c}: {set:?}");
            }
        }
        // jedes Board: Kühlung aus dem eigenen Plan „Luft“ nie auf demselben Pin wie das Relais, ohne dass es dasteht
        for b in boards() {
            let air = strs(&b["hookups"]["air"]["settings"]);
            for c in ["vevorSp", "lathe"] {
                let set = strs(&b["hookups"][c]["settings"]);
                let Some(en) = set.iter().find_map(|x| x.strip_prefix("enable_pin: ")) else { continue };
                for x in &air {
                    let Some((key, pin)) = x.split_once(": ") else { continue };
                    let key = key.trim_start_matches("coolant/");
                    let freed = format!("coolant/{key}: NO_PIN");
                    assert!(pin != en || set.contains(&freed.as_str()), "{} {c}: {x}", txt(b, "id"));
                }
            }
        }
    }

    /// Trennverstärker mit verstärkter Isolierung nehmen nur 0–10 V: bei PWM-Boards sitzt davor ein PWM-zu-0–10-V-Wandler
    /// auf der Board-Seite (versorgt vom 24-V-Netzteil); der Trennverstärker selbst hat nie einen Draht zum Board
    #[test]
    fn pwm_boards_get_a_converter_before_the_isolator() {
        let all = lathe_out();
        let (mut pwm, mut v10) = (0, 0);
        for b in boards().iter().filter(|b| !all[txt(b, "id")].is_null()) {
            let id = txt(b, "id");
            let o = &all[id];
            for c in ["vevorSp", "lathe"] {
                let h = &b["hookups"][c];
                let iso = of(h, "iso");
                assert_eq!(iso.len(), 1, "{id} {c}");
                let w: Vec<String> = items(&iso[0]["wires"]).iter().map(|w| format!("{}>{}", txt(w, "from"), txt(w, "to"))).collect();
                if o["pwm"] == true {
                    assert_eq!(w, ["IN+>@pwm.OUT+", "IN−>@pwm.OUT−"], "{id} {c}");
                    let conv: Vec<&Value> = items(&h["parts"]).iter().filter(|p| p["id"] == "pwm").collect();
                    assert_eq!(conv.len(), 1, "{id} {c}");
                    assert_eq!(conv[0]["kind"], "vfd");
                    let cw: Vec<String> = items(&conv[0]["wires"]).iter().map(|w| format!("{}>{}", txt(w, "from"), txt(w, "to"))).collect();
                    assert_eq!(cw, [format!("PWM>{}", txt(o, "sig")), format!("GND>{}", txt(o, "gnd")), "+24V>@psu.+".into(), "0V>@psu.-".into()], "{id} {c}");
                    assert_eq!(items(&h["parts"]).iter().filter(|p| p["id"] == "psu").count(), 1, "{id} {c}");
                    pwm += 1;
                } else {
                    assert_eq!(w, [format!("IN+>{}", txt(o, "sig")), format!("IN−>{}", txt(o, "gnd"))], "{id} {c}");
                    assert!(!items(&h["parts"]).iter().any(|p| p["id"] == "pwm"), "{id} {c}");
                    v10 += 1;
                }
            }
        }
        assert_eq!((pwm, v10), (2 * 11, 2 * 5));
    }

    /// Liste „Teile und Einkauf“: jedes Bauteil jedes Plans hat einen Kauf-Hinweis in allen Sprachen; Beispiele nur bei geprüften Teilen
    #[test]
    fn every_part_has_buying_hints() {
        let d = dict();
        let mut kinds = BTreeSet::new();
        for b in boards() {
            for (c, h) in variants(b) {
                for p in items(&h["parts"]) {
                    let key = buy_key(txt(p, "kind"), txt(p, "name"));
                    kinds.insert(txt(p, "kind").to_string());
                    for (l, m) in &d {
                        assert!(m.get(&key).is_some_and(|s| !s.trim().is_empty()), "{l}: {key} ({} {c})", txt(b, "id"));
                    }
                }
            }
        }
        assert!(kinds.len() >= 40, "{kinds:?}");
        for (l, m) in &d {
            for k in ["wr.buy", "wr.buy.intro", "wr.buy.eg"] {
                assert!(m.contains_key(k), "{l}: {k}");
            }
            assert!(m["wr.buy.eg"].contains("{eg}"), "{l}");
        }
        assert_eq!(buy_examples("srel", "").len(), 2);
        assert_eq!(buy_examples("psu", "5 V").len(), 0);
        assert_eq!(buy_examples("psu", "24 V").len(), 1);
        assert_eq!(buy_key("relay", "SSR"), "wr.buy.relay.ssr");
        assert_eq!(buy_key("yy", ""), "wr.buy.have");
    }

    /// Drehbank-Achsen: jedes GRBL-Board hat X und Z mit Endschalter und Netzteil, nie Y
    #[test]
    fn lathe_axes_are_x_and_z_only() {
        let mut n = 0;
        for b in boards() {
            let h = &b["hookups"]["latheAxes"];
            let id = txt(b, "id");
            if b["only"] == true || b["maker"] == "Ruida" {
                assert!(h.is_null(), "{id}");
                continue;
            }
            n += 1;
            assert_eq!(names(h, "motor"), ["X", "Z"], "{id}");
            assert_eq!(names(h, "switch"), ["X", "Z"], "{id}");
            assert_eq!(names(h, "psu").len(), 1, "{id}");
            let ids: BTreeSet<&str> = items(&h["parts"]).iter().map(|p| txt(p, "id")).collect();
            assert_eq!(ids.len(), items(&h["parts"]).len(), "{id}");
            assert!(!strs(&h["settings"]).iter().any(|x| x.contains("$22=1") || x.contains("axes/y") || x.starts_with('y')), "{id}");
        }
        assert_eq!(n, 16);
    }

    /// Hand/CNC: SV, F und R gehen nur über den Wahlschalter, Hand und CNC treffen sich nirgends
    #[test]
    fn hand_and_cnc_never_meet() {
        let h = &board("yy-600d")["hookups"]["latheHand"];
        let to = |pin: &str| {
            let mut v = Vec::new();
            for p in items(&h["parts"]) {
                for w in items(&p["wires"]).iter().filter(|w| w["to"] == pin) {
                    v.push(format!("{}.{}", txt(p, "id"), txt(w, "from")));
                }
            }
            v
        };
        for (pin, from) in [
            ("sv.SV", "sel.SV"),
            ("j3.F", "sel.F"),
            ("j3.R", "sel.R"),
            ("@sel.H·SV", "pot.S"),
            ("@sel.H·F", "rsw.F"),
            ("@sel.H·R", "rsw.R"),
            ("@sel.CNC·F", "srel.14"),
            ("@sel.CNC·SV", "iso.OUT+"),
            ("sv.5V", "pot.+5V"),
        ] {
            assert_eq!(to(pin), [from], "{pin}");
        }
        assert_eq!(h["notes"][0]["k"], "wr.n.yy.hot");
    }

    /// Werkzeugwechsler: Ventil nur im eigenen 24-V-Kreis, nie am Board; jeder Öffner-Weg geht durch Druckschalter,
    /// Frequenz null und Koppelrelais
    #[test]
    fn tool_changer_valve_has_its_own_circuit() {
        let mut full = 0;
        for b in boards() {
            for comp in ["atc", "atcDiy"] {
                let h = &b["hookups"][comp];
                let id = txt(b, "id");
                if b["only"] == true || b["maker"] == "Ruida" {
                    assert!(h.is_null(), "{id}");
                    continue;
                }
                assert!(!h.is_null(), "{id}");
                if !h["unavailable"].is_null() {
                    assert!(items(&h["parts"]).is_empty());
                    continue;
                }
                full += 1;
                let mut wires: BTreeMap<&str, Vec<String>> = BTreeMap::new();
                for k in ["valve", "psw", "vfr", "clamp", "runc", "srel"] {
                    let p = of(h, k);
                    assert_eq!(p.len(), 1, "{id} {k}");
                    let mut w: Vec<String> = items(&p[0]["wires"]).iter().map(|x| format!("{}>{}", txt(x, "from"), txt(x, "to"))).collect();
                    w.sort();
                    wires.insert(k, w);
                }
                assert_eq!(wires["valve"], ["+>@srel.14", "->@psu.-"], "{id}");
                assert_eq!(wires["psw"], ["1>@psu.+", "2>@vfr.C"], "{id}");
                assert_eq!(wires["vfr"], ["NO>@srel.11"], "{id}");
                assert_eq!(wires["clamp"], ["1>@vfr.RUN", "2>@runc.14"], "{id}");
                // Ventilkreis berührt das Board nirgends; Spulenseite und Kontaktseite des Koppelrelais bleiben getrennt
                for p in items(&h["parts"]) {
                    let kind = txt(p, "kind");
                    for x in items(&p["wires"]) {
                        let to = txt(x, "to");
                        if ["valve", "psw", "vfr", "clamp", "runc"].contains(&kind) {
                            assert!(to.starts_with('@'), "{id} {kind}");
                        }
                        if kind != "valve" && kind != "vfr" {
                            assert!(to != "@srel.11" && to != "@srel.14", "{id} {kind}");
                        }
                    }
                }
                assert!(items(&of(h, "srel")[0]["wires"]).iter().all(|x| x["from"] == "A1" || x["from"] == "A2"), "{id}");
                // derselbe Pin wie Kühlung/Spindel darf es nur sein, wenn der Plan das ausdrücklich sagt (grblHAL ohne diese Funktion)
                let out = strs(&h["settings"]).into_iter().find(|x| x.contains("digital0_pin")).and_then(|x| x.split(": ").nth(1));
                if let Some(out) = out {
                    for other in ["air", "spindle"] {
                        let set = strs(&b["hookups"][other]["settings"]);
                        assert!(!set.iter().any(|x| x.contains("pin") && !x.contains("mist_pin") && x.ends_with(out)), "{id} {other} {out}");
                    }
                } else {
                    assert!(items(&h["steps"]).iter().any(|x| x["k"] == "wr.s.atc.max" || x["k"] == "wr.s.atc.skr"), "{id}");
                }
                assert_eq!(h["notes"][0]["k"], "wr.n.atc.hot");
            }
        }
        assert_eq!(full, 18);
    }
}
