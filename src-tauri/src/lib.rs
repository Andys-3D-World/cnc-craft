//! CNC CRAFT – Rust-Teil (Tauri)
//!
//! Module:
//!   grbl.rs    – GRBL-Protokoll (Antworten verstehen, Puffer zählen) – reine Logik mit Tests
//!   machine.rs – Verbindung zur GRBL-Maschine: Lesen, Status, Job senden, Pause/Stopp, Werkzeugwechsel
//!   k40.rs     – K40 mit Original-Board (M2 Nano …): EGV-Sprache, Pakete, Status – testbar ohne Hardware
//!   usb_k40.rs – USB-Zugriff auf das K40-Board (CH341 über libusb)
//!   marlin.rs  – Marlin-Maschinen (Creality, Anycubic, MPCNC …): Ping-Pong-Senden, M114-Position
//!   ruida.rs   – CO₂-Laser mit Ruida-Steuerung: RD-Auftrag bauen, Netzwerk (UDP) / USB, Status
//!   serial.rs  – Ports auflisten (mit Chip-Erkennung) und öffnen
//!   elfimg.rs  – .elf-Programme in flashbare ESP-Abbilder umwandeln (wie esptool elf2image)
//!   flash.rs   – Firmware flashen: ESP32/ESP32-S3 (MKS DLC32 …) und Arduino (GRBL) – ohne Zusatzprogramm
//!   fonts.rs   – Systemschriften für das Text-Werkzeug auflisten und laden
//!   workshop.rs – Werkstatt-Geräte (Absaugung, Kompressor …) per HTTP/MQTT mit dem Job schalten
//!   cycles.rs  – Bohrzyklen (G81/G83/G84 …) vor dem Senden in G0/G1 umwandeln (GRBL kennt sie nicht)
//!   controller.rs – gemeinsame Schnittstelle aller Steuerungen (MachineController)
//!   modbus.rs  – Modbus TCP/RTU (async, Zeitlimit + Wiederholen) – Rahmen/CRC mit Tests
//!   remote.rs  – Handy-Ansicht im Heimnetz (Stand, Pause, Stopp)
//!   watchdir.rs – überwachter Ordner (G-Code-Dateien anderer Programme)
//!   vfd.rs     – Frequenzumrichter (Spindel) per Modbus: Drehzahl, Richtung, Störung – Profile (Befehle: vfdcmd.rs)
//!
//! Die Oberfläche ruft die Befehle unten per invoke(...) auf und bekommt Ereignisse:
//!   machine-welcome, machine-status, machine-line, machine-alarm, machine-disconnected,
//!   machine-job-progress, machine-job-error, machine-job-toolchange, machine-job-done,
//!   flash-progress, workshop-action, remote-stop, remote-pause
//! GRBL und Ruida melden dieselben Ereignisse – die Oberfläche muss kaum unterscheiden.

mod awake;
mod cam3d;
// Werkzeug-Netze und -Bilder rechnen im Fenster (src-wasm, src-ui); hier nur die Tests
#[allow(dead_code)]
mod toolmesh;
mod gcodesim;
mod carvesim;
mod cutorder;
mod jsmath;
// CNC Craft's own window calls it through the WebAssembly; here it is only tested
#[cfg(test)]
mod joinstrips;
mod polyoffset;
mod vcarve;
mod vcarveline;
mod imgraster;
mod pocket;
mod pocketlink;
mod arcfit;
mod gcodefinish;
#[allow(dead_code)] // nur das Probestück (native/src/fncfgui.rs) liest und schreibt die FluidNC-Datei
mod fncfg;
#[allow(dead_code)] // nur das Probestück (native/src/fncfgsimple.rs)
mod fnyaml;
#[allow(dead_code)] // KEY und fix_resume_pre braucht nur das Fenster (src-ui/spindlew.rs)
mod spindlestart;
#[allow(dead_code)]
mod gcodelines;
mod milllead;
mod dragknife;
mod millgcode;
mod startheight;
mod sdjob;
mod feedadapt;
mod keepout;
mod lasergcode;
mod lathe;
mod plasmagcode;
#[allow(dead_code)] // Auftrag wird im Fenster gebaut (WebAssembly), hier nur die Tests
mod plasmajob;
#[allow(dead_code)]
mod laserjob;
#[allow(dead_code)]
mod milljob;
#[allow(dead_code)]
mod twosidedjob;
#[allow(dead_code)]
mod toolgroups;
#[allow(dead_code)]
mod jobtext;
mod plotter;
mod plotsend;
mod importplt;
mod importdxf;
mod importsvg;
mod importpdf;
mod imagetrace;
mod stlslice;
// im Fenster gerechnet (src-ui/stllayw.rs) – hier nur für die Tests
#[allow(dead_code)]
mod meshlayers;
// im Fenster gerechnet (src-ui/mesheditw.rs) – hier nur für die Tests
#[allow(dead_code)]
mod meshfix;
#[allow(dead_code)]
mod twoside3d;
// im 3D-Fenster gerechnet (src-ui/c3dh.rs) – hier nur für die Tests
#[allow(dead_code)]
mod undercut;
#[allow(dead_code)]
mod facepick;
mod meshimport;
mod cutplan;
mod deco;
mod pcbiso;
mod pcbparse;
mod postproc;
mod pathcheck;
mod softlimits;
mod qrencode;
mod vexport;
mod longboard;
mod magazine;
mod twosided;
/// Machine type per bed (beds.ts) – runs as WebAssembly in the window; here for cargo test
#[allow(dead_code)]
mod bedmode;
mod sketchsolve;
mod offsetopen;
mod trim;
mod generators;
mod photovcarve;
mod relief;
mod birdhouse;
mod birthletter;
mod boxgen;
mod boxpattern;
mod rotarywrap;
mod controller;
mod cycles;
mod editops;
mod pathops;
mod layoutops;
mod calcops;
mod cameramath;
mod editmath;
mod gcodelint;
mod barcode;
mod materialdetect;
mod body3d;
mod inputs;
/// Reststücke (Material-Platten): nur das Fenster (src-ui) nutzt es, hier für cargo test
#[allow(dead_code)]
mod remnants;
mod splitpieces;
mod earcut;
mod solid;
#[allow(dead_code)] // Knoten rechnet das Fenster (WebAssembly), hier nur die Tests
mod nodegraph;
mod singleline;
mod textwrap;
#[allow(dead_code)] // field rechnet nur im Fenster (src-ui/calcfld.rs)
mod calc;
#[allow(dead_code)] // rechnet im Fenster (WebAssembly)
mod parttpl;
mod places;
mod fusiontools;
mod halinfo;
mod cutdata;
mod layercuts;
mod reimportapply;
mod units;
mod genrun;
mod setupsheet;
mod sheetpage;
mod heightmap;
mod jobresume;
mod cameraoffset;
mod jogrules;
mod rules;
mod onionskin;
mod pcbjob;
mod plasmaspot;
mod genresult;
mod nest;
mod splitbeam;
mod elfimg;
mod flash;
mod fonts;
mod user_fonts;
mod fwzip;
mod gamepad;
mod grbl;
mod checkmode;
// "one file per tool" when saving milling G-code: only the window calls it (WebAssembly, src-wasm) and the tests
#[allow(dead_code)]
mod toolsplit;
mod k40;
mod libsync;
mod machine;
mod marlin;
mod modbus;
mod netscan;
mod portscan;
mod recent;
mod reimport;
mod camfetch;
mod candyholder;
mod lathesim;
mod linkedcopies;
mod rotary3d;
mod familydeco;
mod foldbox;
mod geargen;
mod joints;
mod landscape;
mod lettertopper;
mod nameconnect;
mod ornament;
// Deko-Aufsteller: Rechnung für das native Programm (hier nur die Tests)
#[allow(dead_code)]
mod standee;
mod slotparts;
mod smallparts;
mod stencilbridge;
mod wordtiles;
mod polyclip;
mod puzzle;
mod rotarysim;
mod seamsplit;
mod seasonshapes;
mod shadowbox;
// Schicht-Anhänger: rechnet im Fenster des eigenständigen Programms (native/), hier nur die Tests
#[cfg(test)]
mod layerorn;
#[cfg(test)]
mod layerscene;
#[cfg(test)]
mod centreline;
mod shapebox;
mod shapeops;
mod rotarystock;
mod ruida;
mod serial;
mod shapes;
mod simcarve;
mod snapgeom;
mod stockgrid;
mod store;
mod testcard;
mod update;
mod updatefiles;
mod usb_k40;
mod vfd;
mod vfdcmd;
mod workshop;
mod remote;
mod watchdir;
#[allow(dead_code)] // gefahren wird im Fenster (src-ui/xyph.rs), hier nur die Tests
mod xyprobe;

use controller::MachineController;
use machine::{Emit, Machine};
use k40::{K40Options, K40};
use marlin::Marlin;
use ruida::{Origin, RdOptions, Ruida};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

/// Eine Verbindung: GRBL-Familie oder Ruida
#[derive(Clone)]
enum Conn {
    Grbl(Machine),
    Marlin(Marlin),
    Ruida(Ruida),
    K40(K40),
}

/// Ruft dieselbe Methode auf allen Verbindungsarten auf
macro_rules! each {
    ($s:expr, $c:ident => $e:expr) => {
        match $s { Conn::Grbl($c) => $e, Conn::Marlin($c) => $e, Conn::Ruida($c) => $e, Conn::K40($c) => $e }
    };
}

impl Conn {
    /// Gemeinsame Schnittstelle der Steuerung (controller.rs)
    fn ctl(&self) -> &dyn MachineController { each!(self, c => c) }
    fn is_alive(&self) -> bool { self.ctl().is_alive() }
    fn shutdown(&self) { self.ctl().shutdown() }
    fn send_line(&self, l: &str) -> Result<u64, String> { self.ctl().send_line(l) }
    fn realtime(&self, b: u8) -> Result<(), String> { self.ctl().realtime(b) }
    fn start_job(&self, lines: Vec<String>) -> Result<usize, String> { self.ctl().start_job(lines) }
    fn pause_job(&self) -> Result<(), String> { self.ctl().pause_job() }
    fn resume_job(&self) -> Result<(), String> { self.ctl().resume_job() }
    fn stop_job(&self) -> Result<(), String> { self.ctl().stop_job() }
    /// Live-Bearbeitung nur bei GRBL (Zeilen werden einzeln gesendet; Ruida/K40 bekommen die Datei als Ganzes)
    fn patch_job(&self, from: usize, delete: usize, insert: Vec<String>, expect_total: usize) -> Result<usize, String> {
        self.ctl().patch_job(from, delete, insert, expect_total)
    }

    /// Vor dem Trennen/Beenden: laufenden Job sicher anhalten, damit die Maschine nicht mit
    /// gepuffertem G-Code weiterfährt und Laser/Spindel danach nicht eingeschaltet bleiben.
    /// Gibt zurück, wie lange gewartet werden muss, bis der Halt beim Board angekommen ist.
    fn stop_for_close(&self) -> std::time::Duration {
        use std::time::Duration;
        match self {
            // GRBL: Vorschub-Halt, abbremsen lassen, dann Soft-Reset (schaltet Spindel/Laser ab) – max. 2,5 s
            Conn::Grbl(m) if m.has_job() => { let _ = m.stop_job(); Duration::from_millis(2700) }
            Conn::Marlin(m) if m.has_job() => { let _ = m.stop_job(); Duration::from_millis(300) }
            // Ruida/K40 melden keinen Job-Zustand nach außen: Stopp schadet im Leerlauf nicht
            Conn::Ruida(m) => { let _ = m.stop_job(); Duration::from_millis(400) }
            Conn::K40(m) => { let _ = m.stop_job(); Duration::from_millis(400) }
            _ => Duration::ZERO,
        }
    }
}

/// Eine Verbindung mit ihrer Kennung (vergibt die Oberfläche, z. B. "m2") und ihrem Ziel (Port, IP …)
struct Slot {
    id: String,
    target: String,
    conn: Conn,
}

/// Alle Verbindungen – mehrere Maschinen gleichzeitig. Befehle gehen an die ausgewählte (ACTIVE),
/// die anderen laufen im Hintergrund weiter (Jobs, Statusberichte).
static MACHINES: Mutex<Vec<Slot>> = Mutex::new(Vec::new());
static ACTIVE: Mutex<String> = Mutex::new(String::new());

const DEFAULT_ID: &str = "m1";

fn active_id() -> String {
    ACTIVE.lock().map(|a| if a.is_empty() { DEFAULT_ID.to_string() } else { a.clone() }).unwrap_or_else(|_| DEFAULT_ID.to_string())
}

fn set_active(id: &str) {
    if let Ok(mut a) = ACTIVE.lock() { *a = id.to_string(); }
}

/// Die ausgewählte Verbindung
fn current() -> Result<Conn, String> {
    let id = active_id();
    let guard = MACHINES.lock().map_err(|_| "lock".to_string())?;
    match guard.iter().find(|s| s.id == id) {
        Some(s) if s.conn.is_alive() => Ok(s.conn.clone()),
        _ => Err("not connected".into()),
    }
}

/// Verbindungen sicher beenden: laufende Jobs vorher anhalten (Laser/Spindel aus), dann trennen.
/// Erst aus der Sperre nehmen, dann außerhalb anhalten – das Warten soll nichts blockieren.
fn close_slots(taken: Vec<Slot>) {
    let mut wait = std::time::Duration::ZERO;
    for s in &taken {
        if s.conn.is_alive() { wait = wait.max(s.conn.stop_for_close()); }
    }
    if !wait.is_zero() { std::thread::sleep(wait); }
    for s in taken {
        s.conn.shutdown();
        workshop::job_ended(&s.id); // Werkstatt-Geräte: Nachlauf starten (falls ein Job lief)
    }
}

fn close_id(id: &str) {
    let taken: Vec<Slot> = match MACHINES.lock() {
        Ok(mut g) => { let (out, keep): (Vec<Slot>, Vec<Slot>) = g.drain(..).partition(|s| s.id == id); *g = keep; out }
        Err(_) => Vec::new(),
    };
    close_slots(taken);
}

/// Ausgewählte Verbindung trennen
fn close_current() {
    close_id(&active_id());
}

/// Alle Verbindungen trennen (Programm wird geschlossen / startet nach einem Update neu)
pub(crate) fn close_all() {
    // a plotter being sent to: stop after the current piece and lift the knife (plotsend.rs)
    plotsend::stop_and_wait(std::time::Duration::from_secs(3));
    let taken: Vec<Slot> = MACHINES.lock().map(|mut g| g.drain(..).collect()).unwrap_or_default();
    close_slots(taken);
}

/// Vor dem Verbinden: dieselbe Kennung neu belegen (alte Verbindung schließen) und prüfen,
/// dass das Ziel nicht schon von einer anderen Verbindung benutzt wird
fn prepare_slot(id: &str, target: &str) -> Result<(), String> {
    close_id(id);
    let others: Vec<String> = MACHINES.lock().map_err(|_| "lock".to_string())?
        .iter().filter(|s| s.conn.is_alive()).map(|s| s.target.clone()).collect();
    if others.iter().any(|t| t == target) { return Err("already-connected".into()); }
    // the port is busy sending a file to a plotter
    if plotsend::busy_port().as_deref() == Some(target) { return Err("already-connected".into()); }
    // Netzwerk: dieselbe Maschine unter anderem Namen (cnc-fraese.local vs. IP) erkennen
    let mine = tcp_addrs(target);
    if !mine.is_empty() && others.iter().any(|t| tcp_addrs(t).iter().any(|a| mine.contains(a))) {
        return Err("already-connected".into());
    }
    Ok(())
}

/// "tcp://host:port" -> Adressen (leer bei USB-Ports und wenn der Name nicht aufgelöst werden kann)
fn tcp_addrs(target: &str) -> Vec<std::net::SocketAddr> {
    use std::net::ToSocketAddrs;
    match target.strip_prefix("tcp://") {
        Some(hp) => hp.to_socket_addrs().map(|i| i.collect()).unwrap_or_default(),
        None => Vec::new(),
    }
}

fn add_slot(id: String, target: String, conn: Conn) -> Result<(), String> {
    let mut g = MACHINES.lock().map_err(|_| "lock".to_string())?;
    g.retain(|s| s.id != id && s.conn.is_alive());
    g.push(Slot { id: id.clone(), target, conn });
    drop(g);
    set_active(&id);
    Ok(())
}

fn slot_id(conn: Option<String>) -> String {
    conn.filter(|c| !c.is_empty() && c.len() <= 32 && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'))
        .unwrap_or_else(|| DEFAULT_ID.to_string())
}

/// Ereignisse einer Verbindung tragen deren Kennung ("conn"), damit die Oberfläche sie zuordnen kann
fn emitter(app: &AppHandle, id: &str) -> Emit {
    let app2 = app.clone();
    let id = id.to_string();
    Arc::new(move |name: &str, json: String| {
        // Job zu Ende (fertig/abgebrochen) oder Verbindung weg: Werkstatt-Geräte nach dem Nachlauf aus
        if name == "machine-job-done" || name == "machine-disconnected" { workshop::job_ended(&id); }
        // beim Entwickeln: was an der Maschine passiert, steht im Terminal (Spur, wenn ein Job stehen bleibt)
        if cfg!(debug_assertions) && matches!(name, "machine-job-done" | "machine-job-error" | "machine-alarm" | "machine-disconnected" | "machine-job-paused") {
            eprintln!("machine {id}: {name} {}", json.chars().take(200).collect::<String>());
        }
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap_or(serde_json::Value::Null);
        if let serde_json::Value::Object(map) = &mut value {
            map.insert("conn".into(), serde_json::Value::String(id.clone()));
        }
        remote::note(&id, name, &value);
        let _ = app2.emit(name, value);
    })
}

#[derive(Serialize)]
struct PortJson {
    name: String,
    vid: Option<u16>,
    pid: Option<u16>,
    chip: String,
    product: String,
    manufacturer: String,
}

/// Ruhezustand verhindern, solange ein Job läuft (awake.rs)
#[tauri::command]
fn keep_awake(on: bool) -> bool {
    awake::set(on)
}

#[tauri::command]
async fn list_ports() -> Vec<PortJson> {
    serial::list_ports()
        .into_iter()
        .map(|p| PortJson { name: p.name, vid: p.vid, pid: p.pid, chip: p.chip, product: p.product, manufacturer: p.manufacturer })
        .collect()
}

#[tauri::command]
async fn machine_connect(app: AppHandle, port: String, baud: u32, conn: Option<String>) -> Result<(), String> {
    let id = slot_id(conn);
    prepare_slot(&id, &port)?; // gleiche Kennung: alte Verbindung sauber beenden
    // "tcp://host:port" = GRBL über Netzwerk (FluidNC, grblHAL, ESP32-Boards per WLAN, xTool F1)
    let m = if let Some(addr) = port.strip_prefix("tcp://") {
        let addr = addr.to_string();
        let emit = emitter(&app, &id);
        tauri::async_runtime::spawn_blocking(move || serial::open_machine_tcp(&addr, emit)).await.map_err(|e| e.to_string())??
    } else {
        serial::open_machine(&port, baud, emitter(&app, &id))?
    };
    add_slot(id, port, Conn::Grbl(m))
}

/// Läuft auf irgendeiner Verbindung gerade ein Job?
fn any_job_running() -> bool {
    MACHINES.lock().map(|g| g.iter().any(|s| match &s.conn {
        Conn::Grbl(m) => m.has_job(),
        Conn::Marlin(m) => m.has_job(),
        // Ruida/K40 melden keinen Job-Zustand: lieber nichts anfassen
        Conn::Ruida(_) | Conn::K40(_) => true,
    })).unwrap_or(true)
}

/// USB-Suche (nur auf Knopfdruck): meldet jeden Port, auf dem GRBL antwortet. Öffnet nichts, was schon verbunden ist,
/// startet nicht und hört auf, wenn ein Job läuft. Danach sind alle Ports wieder zu: verbunden wird normal.
#[tauri::command]
async fn port_scan(app: AppHandle, bauds: Vec<u32>) -> Result<Vec<portscan::Found>, String> {
    use portscan::{BUSY, CANCEL};
    use std::time::Duration;
    if BUSY.swap(true, Ordering::SeqCst) { return Err("scan-busy".into()); }
    CANCEL.store(false, Ordering::SeqCst);
    let res = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<portscan::Found>, String> {
        let mut found = Vec::new();
        let ports = serial::list_ports();
        let total = ports.len();
        for (i, p) in ports.into_iter().enumerate() {
            if CANCEL.load(Ordering::SeqCst) { break; }
            // also skip the port a plotter file is being sent to (plotsend.rs): GRBL questions would land in the cut
            let taken = MACHINES.lock().map(|g| g.iter().any(|s| s.target == p.name)).unwrap_or(true)
                || plotsend::busy_port().as_deref() == Some(p.name.as_str());
            let _ = app.emit("port-scan", serde_json::json!({ "port": p.name, "index": i, "total": total, "skipped": taken }));
            if taken { continue; }
            for (k, &baud) in bauds.iter().enumerate() {
                if CANCEL.load(Ordering::SeqCst) { break; }
                if any_job_running() { return Err("job-running".into()); }
                let Ok(mut port) = serialport::new(&p.name, baud).timeout(Duration::from_millis(50)).open() else { break };
                let _ = port.write_data_terminal_ready(false);
                let _ = port.write_request_to_send(false);
                // Erste Baudrate länger: das Board startet evtl. gerade neu
                let window = Duration::from_millis(if k == 0 { 3000 } else { 2000 });
                if let Some(firmware) = portscan::probe(&mut port, window, Duration::from_millis(400), &CANCEL) {
                    let hit = portscan::Found { port: p.name.clone(), baud, firmware };
                    let _ = app.emit("port-scan-found", &hit);
                    found.push(hit);
                    break;
                }
            }
        }
        Ok(found)
    }).await.map_err(|e| e.to_string());
    BUSY.store(false, Ordering::SeqCst);
    res?
}

#[tauri::command]
fn port_scan_cancel() {
    portscan::CANCEL.store(true, Ordering::SeqCst);
}

/// Marlin-Maschine verbinden (Creality, Anycubic, MPCNC …). laser = bei Pause Laser aus
#[tauri::command]
async fn marlin_connect(app: AppHandle, port: String, baud: u32, laser: bool, conn: Option<String>) -> Result<(), String> {
    let id = slot_id(conn);
    prepare_slot(&id, &port)?;
    let m = serial::open_marlin(&port, baud, laser, emitter(&app, &id))?;
    add_slot(id, port, Conn::Marlin(m))
}

fn k40_options(bed_w: f64, bed_h: f64, board: &str, s_max: f64) -> K40Options {
    let board = match board { "M2" | "M3" | "M1" | "M" | "B2" | "B1" | "B" | "A" => board, _ => "M2" };
    K40Options {
        bed_w: if bed_w > 0.0 { bed_w } else { 300.0 },
        bed_h: if bed_h > 0.0 { bed_h } else { 200.0 },
        board: board.to_string(),
        s_max: if s_max > 0.0 { s_max } else { 1000.0 },
    }
}

/// Wie viele K40-Boards (USB 1a86:5512) hängen am Rechner?
#[tauri::command]
async fn k40_count() -> usize {
    tauri::async_runtime::spawn_blocking(usb_k40::count).await.unwrap_or(0)
}

/// K40 mit Original-Board verbinden (board = "M2", "M3", "B2" …)
#[tauri::command]
async fn k40_connect(app: AppHandle, index: usize, bed_w: f64, bed_h: f64, board: String, s_max: f64, conn: Option<String>) -> Result<(), String> {
    let id = slot_id(conn);
    let target = format!("k40:{}", index);
    prepare_slot(&id, &target)?;
    let opt = k40_options(bed_w, bed_h, &board, s_max);
    let emit = emitter(&app, &id);
    let k = tauri::async_runtime::spawn_blocking(move || -> Result<K40, String> {
        std::thread::sleep(std::time::Duration::from_millis(150));
        let usb = usb_k40::open(index)?;
        K40::start(Box::new(usb), opt, emit)
    })
    .await
    .map_err(|e| e.to_string())??;
    add_slot(id, target, Conn::K40(k))
}

#[tauri::command]
async fn k40_set_options(bed_w: f64, bed_h: f64, board: String, s_max: f64) -> Result<(), String> {
    if let Conn::K40(k) = current()? { k.set_options(k40_options(bed_w, bed_h, &board, s_max)); }
    Ok(())
}

fn rd_options(bed_w: f64, bed_h: f64, origin: &str, s_max: f64, magic: u8, min_power: f64) -> RdOptions {
    RdOptions {
        bed_w: if bed_w > 0.0 { bed_w } else { 600.0 },
        bed_h: if bed_h > 0.0 { bed_h } else { 400.0 },
        origin: Origin::parse(origin),
        s_max: if s_max > 0.0 { s_max } else { 1000.0 },
        magic: if magic == 0 { 0x88 } else { magic },
        min_power: min_power.clamp(0.0, 100.0),
    }
}

/// Ruida verbinden. target = IP-Adresse (Netzwerk) oder Port-Name (USB)
#[tauri::command]
async fn ruida_connect(app: AppHandle, target: String, bed_w: f64, bed_h: f64, origin: String, s_max: f64, magic: u8, min_power: f64, conn: Option<String>) -> Result<(), String> {
    let id = slot_id(conn);
    let key = target.trim().to_string();
    prepare_slot(&id, &key)?;
    let opt = rd_options(bed_w, bed_h, &origin, s_max, magic, min_power);
    let emit = emitter(&app, &id);
    let r = tauri::async_runtime::spawn_blocking(move || -> Result<Ruida, String> {
        // kurz warten, falls eine alte Verbindung den UDP-Port / USB-Port noch hält
        std::thread::sleep(std::time::Duration::from_millis(150));
        let t = target.trim();
        let link: Box<dyn ruida::Link> = if t.starts_with("/dev/") || t.to_ascii_uppercase().starts_with("COM") {
            Box::new(serial::open_ruida(t)?)
        } else {
            Box::new(ruida::UdpLink::open(t)?)
        };
        Ruida::start(link, opt, emit)
    })
    .await
    .map_err(|e| e.to_string())??;
    add_slot(id, key, Conn::Ruida(r))
}

/// Bettgröße / Nullpunkt / S-Max ändern, während Ruida verbunden ist
#[tauri::command]
async fn ruida_set_options(bed_w: f64, bed_h: f64, origin: String, s_max: f64, min_power: f64) -> Result<(), String> {
    if let Conn::Ruida(r) = current()? {
        r.set_options(rd_options(bed_w, bed_h, &origin, s_max, 0, min_power));
    }
    Ok(())
}

/// G-Code als .rd-Datei speichern (für USB-Stick / RDWorks / LightBurn)
#[derive(Serialize)]
struct RdInfo {
    bytes: usize,
    parts: usize,
    cuts: usize,
    w: f64, // Größe des Auftrags in mm
    h: f64,
}

/// Zusätzliche Sicherung: nur .rd-Dateien schreiben, oder eine NEUE Datei ohne Endung (Linux hängt sie im
/// Dialog nicht immer an). So kann diese Funktion nie eine bestehende fremde Datei überschreiben.
fn rd_path_ok(p: &std::path::Path) -> bool {
    match p.extension() {
        Some(e) => e.eq_ignore_ascii_case("rd"),
        None => !p.exists() && !p.file_name().map(|n| n.to_string_lossy().starts_with('.')).unwrap_or(true),
    }
}

#[tauri::command]
async fn ruida_export(lines: Vec<String>, path: String, bed_w: f64, bed_h: f64, origin: String, s_max: f64, magic: u8, min_power: f64) -> Result<RdInfo, String> {
    let opt = rd_options(bed_w, bed_h, &origin, s_max, magic, min_power);
    let segs = ruida::parse_gcode(&lines, opt.s_max);
    let job = ruida::build_rd(&segs, &opt)?;
    if job.outside { return Err("outside".into()); }
    let data = job.file(opt.magic);
    if !rd_path_ok(std::path::Path::new(&path)) { return Err("bad-path".into()); }
    std::fs::write(&path, &data).map_err(|e| e.to_string())?;
    Ok(RdInfo {
        bytes: data.len(),
        parts: job.parts,
        cuts: job.cuts,
        w: (job.max.0 - job.min.0) as f64 / 1000.0,
        h: (job.max.1 - job.min.1) as f64 / 1000.0,
    })
}

#[tauri::command]
async fn machine_disconnect(conn: Option<String>) -> Result<(), String> {
    match conn { Some(c) => close_id(&slot_id(Some(c))), None => close_current() }
    Ok(())
}

/// Maschine auswählen: ab jetzt gehen Befehle und Jobs an diese Verbindung
#[tauri::command]
async fn machine_select(conn: String) -> Result<(), String> {
    set_active(&slot_id(Some(conn)));
    Ok(())
}

/// Not-Halt für alle: laufende Jobs auf allen Maschinen sicher anhalten (Laser/Spindel aus).
/// Rückgabe: Zahl der Verbindungen, an die der Halt ging
#[tauri::command]
async fn machine_stop_all() -> usize {
    let all: Vec<Conn> = MACHINES.lock().map(|g| g.iter().filter(|s| s.conn.is_alive()).map(|s| s.conn.clone()).collect()).unwrap_or_default();
    for c in &all {
        let _ = c.stop_for_close();
        // GRBL ohne Job: Jog-Fahrt abbrechen (schadet im Stillstand nicht)
        if let Conn::Grbl(m) = c { let _ = m.realtime(0x85); }
    }
    all.len()
}

#[tauri::command]
async fn machine_is_connected() -> bool {
    current().is_ok()
}

#[tauri::command]
async fn machine_send(line: String) -> Result<u64, String> {
    current()?.send_line(&line)
}

/// Echtzeit-Befehl als Zahl (z. B. 0x18 Reset, 0x85 Joggen abbrechen, 0x90… Overrides)
#[tauri::command]
async fn machine_realtime(code: u8) -> Result<(), String> {
    current()?.realtime(code)
}

/// Zustand des ersten Gamepads (gamepad.rs, Abfrage aus src/gamepad.ts)
#[tauri::command]
async fn gamepad_read() -> Option<gamepad::PadSnapshot> {
    gamepad::read()
}

/// Programm im Prüfmodus der Steuerung prüfen (`$C`, nur GRBL-Familie – checkmode.rs). Wartet höchstens 2 s auf die
/// Bestätigung des Prüfmodus, darum nicht im Haupt-Thread. Werkstatt-Geräte bleiben aus: es fährt und fräst nichts.
#[tauri::command]
async fn machine_check_start(lines: Vec<String>) -> Result<usize, String> {
    let Conn::Grbl(m) = current()? else { return Err("not-grbl".into()) };
    tauri::async_runtime::spawn_blocking(move || m.check_job(lines)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn machine_job_start(lines: Vec<String>) -> Result<usize, String> {
    let id = active_id();
    let n = current()?.start_job(lines)?;
    workshop::job_started(&id); // Werkstatt-Geräte ein (eigene Threads, blockiert den Job nicht)
    Ok(n)
}

// ---------------------------------------------------------------- job from the SD card (sdjob.rs)

/// The file last written to a card: (connection target, checksum, lines). Only this one can be started.
static CARD_FILE: Mutex<Option<(String, u64, usize)>> = Mutex::new(None);

fn checksum(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// The selected machine, if it speaks GRBL over the network: (connection, target, host)
fn card_machine() -> Result<(machine::Machine, String, String), String> {
    let id = active_id();
    let guard = MACHINES.lock().map_err(|_| "lock".to_string())?;
    let slot = guard.iter().find(|s| s.id == id && s.conn.is_alive()).ok_or("not connected")?;
    let Conn::Grbl(m) = &slot.conn else { return Err("no-wifi".into()) };
    let host = sdjob::host_of(&slot.target).ok_or("no-wifi")?;
    Ok((m.clone(), slot.target.clone(), host))
}

/// Write the job to the board's SD card. Starts nothing. true = read back and identical
#[tauri::command]
async fn card_upload(lines: Vec<String>) -> Result<bool, String> {
    let (m, target, host) = card_machine()?;
    let (text, n) = sdjob::file_text(&lines)?;
    if let Ok(mut f) = CARD_FILE.lock() { *f = None; }
    m.begin_upload()?;
    let sum = checksum(&text);
    let done = tauri::async_runtime::spawn_blocking(move || sdjob::upload(&host, 80, &text, &|_, _| {})).await;
    m.end_upload();
    let proven = done.map_err(|e| e.to_string())??;
    if let Ok(mut f) = CARD_FILE.lock() { *f = Some((target, sum, n)); }
    Ok(proven)
}

/// Start the file on the card – only if it is exactly this job. "changed" = it has to be written again
#[tauri::command]
async fn card_run(lines: Vec<String>, firmware: String) -> Result<usize, String> {
    let (m, target, _) = card_machine()?;
    let (text, n) = sdjob::file_text(&lines)?;
    let there = CARD_FILE.lock().ok().and_then(|f| f.clone());
    if there != Some((target, checksum(&text), n)) { return Err("changed".into()); }
    m.run_card(&sdjob::run_line(&firmware), n)?;
    workshop::job_started(&active_id());
    Ok(n)
}

// ---------------------------------------------------------------- phone view (remote.rs)

/// Switch the phone view on (or give it the texts in another language)
#[tauri::command]
async fn remote_start(app: AppHandle, texts: remote::Texts) -> Result<remote::Info, String> {
    tauri::async_runtime::spawn_blocking(move || remote::start(texts, Box::new(move |a| remote_act(&app, a)))).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn remote_stop() {
    remote::stop();
}

#[tauri::command]
async fn remote_info() -> Option<remote::Info> {
    remote::info()
}

/// Pause or Stop was pressed on the phone. Pause: every running job. Stop: every machine, also without a job – here first,
/// so it works even when the window hangs; then the window ends whatever it was doing (macro, probing, tool change …).
fn remote_act(app: &AppHandle, act: remote::Act) {
    let all: Vec<(String, Conn)> = MACHINES.lock().map(|g| g.iter().filter(|s| s.conn.is_alive()).map(|s| (s.id.clone(), s.conn.clone())).collect()).unwrap_or_default();
    for (id, c) in all {
        match act {
            remote::Act::Pause => { let _ = c.pause_job(); }
            remote::Act::Stop => remote_halt(&id, &c),
        }
    }
    if act == remote::Act::Stop { plotsend::request_stop(); }
    let _ = app.emit(if act == remote::Act::Stop { "remote-stop" } else { "remote-pause" }, ());
}

/// Like the Stop button: a job is ended properly, any other move braked and then cleared (src/stopPlan.ts)
fn remote_halt(id: &str, c: &Conn) {
    let Conn::Grbl(m) = c else {
        // Marlin, Ruida and K40 know no state from here: ending the job does no harm when nothing runs
        let _ = c.stop_job();
        return;
    };
    if m.has_job() {
        let _ = m.stop_job();
        return;
    }
    match remote::state_of(id).as_str() {
        "Run" => {
            let _ = m.realtime(0x21);
            let (m, id) = (m.clone(), id.to_string());
            std::thread::spawn(move || {
                let t0 = std::time::Instant::now();
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    // "Hold" also while braking: give it the time a job stop gets, at most
                    let s = remote::state_of(&id);
                    if (s != "Run" && s != "Hold") || t0.elapsed() > std::time::Duration::from_millis(2500) { break; }
                }
                let _ = m.realtime(0x18);
            });
        }
        "Hold" | "Home" => { let _ = m.realtime(0x18); }
        "Jog" => { let _ = m.realtime(0x85); }
        _ => {}
    }
}

// ---------------------------------------------------------------- watched folder (watchdir.rs)

#[derive(Serialize)]
struct WatchState {
    /// name of the folder, only to show it
    dir: Option<String>,
    files: Vec<watchdir::File>,
    error: Option<String>,
}

fn watch_state_of(app: &AppHandle) -> Result<WatchState, String> {
    let Some(dir) = watchdir::load(&store_dir(app)?) else { return Ok(WatchState { dir: None, files: vec![], error: None }) };
    let (files, error) = match watchdir::list(&dir, std::time::SystemTime::now()) {
        Ok(f) => (f, None),
        Err(e) => (vec![], Some(e)),
    };
    Ok(WatchState { dir: Some(dir.to_string_lossy().into_owned()), files, error })
}

#[tauri::command]
async fn watch_state(app: AppHandle) -> Result<WatchState, String> {
    watch_state_of(&app)
}

/// Choose the folder in a dialog (cancelled: nothing changes)
#[tauri::command]
async fn watch_choose(app: AppHandle) -> Result<WatchState, String> {
    use tauri_plugin_dialog::DialogExt;
    let a2 = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || a2.dialog().file().blocking_pick_folder()).await.map_err(|e| e.to_string())?;
    if let Some(p) = picked.and_then(|p| p.into_path().ok()) {
        watchdir::save(&store_dir(&app)?, Some(p))?;
    }
    watch_state_of(&app)
}

#[tauri::command]
async fn watch_clear(app: AppHandle) -> Result<WatchState, String> {
    watchdir::save(&store_dir(&app)?, None)?;
    watch_state_of(&app)
}

#[tauri::command]
async fn watch_read(app: AppHandle, name: String) -> Result<String, String> {
    let dir = watchdir::load(&store_dir(&app)?).ok_or("no folder")?;
    tauri::async_runtime::spawn_blocking(move || watchdir::read(&dir, &name)).await.map_err(|e| e.to_string())?
}

/// Werkstatt-Geräte aus den Einstellungen übernehmen
#[tauri::command]
async fn workshop_set_devices(devices: Vec<workshop::Device>) {
    if let Some(w) = workshop::global() { w.set_devices(devices); }
}

/// „Test Ein/Aus“ für ein Gerät (auch nicht aktivierte)
#[tauri::command]
async fn workshop_test(device: workshop::Device, on: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || workshop::send_real(&device, on)).await.map_err(|e| e.to_string())?
}

/// Laufenden Job ändern (nur noch nicht gesendete Zeilen, siehe Machine::patch_job)
#[tauri::command]
async fn machine_job_patch(from: usize, delete: usize, insert: Vec<String>, expect_total: usize) -> Result<usize, String> {
    current()?.patch_job(from, delete, insert, expect_total)
}

#[tauri::command]
async fn machine_job_pause() -> Result<(), String> {
    current()?.pause_job()
}

#[tauri::command]
async fn machine_job_resume() -> Result<(), String> {
    current()?.resume_job()
}

#[tauri::command]
async fn machine_job_stop() -> Result<(), String> {
    current()?.stop_job()
}

/// Mitgelieferte Firmware: GRBL 1.1h für Arduino UNO/Nano (GPLv3, unverändert von github.com/gnea/grbl)
const GRBL_HEX: &str = include_str!("../firmware/grbl_v1.1h.20190825.hex");

/// Programm-Version (aus tauri.conf.json) und System – für die Update-Prüfung
#[derive(Serialize)]
struct AppInfo {
    version: String,
    os: String,   // "macos", "windows", "linux"
    arch: String, // "aarch64", "x86_64"
}

#[tauri::command]
fn app_info(app: tauri::AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
    }
}

/// Ergebnis der Netzwerk-Suche (netscan.rs)
#[derive(Serialize)]
struct NetDevice {
    ip: String,
    port: u16,
    kind: String,
    firmware: String,
    name: String,
    host: String,
}
#[derive(Serialize)]
struct NetScan {
    own: String,
    devices: Vec<NetDevice>,
}

/// Netzwerk nach GRBL-Maschinen absuchen (FluidNC, grblHAL, MKS DLC32 per WLAN …), dauert ein paar Sekunden.
/// hints = zuletzt benutzte/gefundene Adressen (werden zuerst und gründlich geprüft)
#[tauri::command]
async fn net_scan(hints: Option<Vec<String>>) -> Result<NetScan, String> {
    let hints = hints.unwrap_or_default();
    // verbundene Netzwerk-Maschinen nicht anklopfen (ESP32-Boards würden die Verbindung sonst trennen)
    let busy_targets: Vec<String> = MACHINES.lock().map(|g| g.iter().filter(|s| s.conn.is_alive()).map(|s| s.target.clone()).collect()).unwrap_or_default();
    let (own, found) = tauri::async_runtime::spawn_blocking(move || {
        let busy: Vec<std::net::SocketAddr> = busy_targets.iter().flat_map(|t| tcp_addrs(t)).collect();
        netscan::scan_network(&hints, &busy)
    }).await.map_err(|e| e.to_string())?;
    Ok(NetScan {
        own: own.map(|ip| ip.to_string()).unwrap_or_default(),
        devices: found
            .into_iter()
            .map(|f| NetDevice { ip: f.ip, port: f.port, kind: f.kind, firmware: f.firmware, name: f.name, host: f.host })
            .collect(),
    })
}

/// Ein Bild von einer IP-Kamera holen (camfetch.rs) – JPEG-Bytes direkt als ArrayBuffer
#[tauri::command]
async fn camera_snapshot(url: String) -> Result<tauri::ipc::Response, String> {
    let bytes = tauri::async_runtime::spawn_blocking(move || camfetch::fetch_frame(&url, std::time::Duration::from_secs(4)))
        .await
        .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Alle installierten Schriften auflisten (fonts.rs) – für die Schriftauswahl im Text-Werkzeug
#[tauri::command]
async fn system_fonts() -> Result<Vec<fonts::SysFont>, String> {
    tauri::async_runtime::spawn_blocking(fonts::list).await.map_err(|e| e.to_string())
}

/// Eine Systemschrift als Datei holen (nur Schriften aus der Liste oben) – Bytes direkt als ArrayBuffer
#[tauri::command]
async fn system_font_data(path: String, index: u32) -> Result<tauri::ipc::Response, String> {
    let bytes = tauri::async_runtime::spawn_blocking(move || fonts::data(&path, index))
        .await
        .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Eigene Schriften (user_fonts.rs): auflisten, speichern (Bytes roh, Name im Kopf), lesen, löschen
#[tauri::command]
async fn user_fonts(app: AppHandle) -> Result<Vec<user_fonts::UserFont>, String> {
    let dir = store_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || user_fonts::list(&dir)).await.map_err(|e| e.to_string())
}
#[tauri::command]
async fn user_font_add(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<user_fonts::UserFont, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("no-font".into()) };
    let head = |k: &str| request.headers().get(k).and_then(|v| v.to_str().ok()).map(percent_decode).unwrap_or_default();
    let (name, alias, data, dir) = (head("font-name"), head("font-alias"), data.clone(), store_dir(&app)?);
    tauri::async_runtime::spawn_blocking(move || user_fonts::add(&dir, &name, &alias, &data)).await.map_err(|e| e.to_string())?
}
#[tauri::command]
async fn user_font_data(app: AppHandle, id: String) -> Result<tauri::ipc::Response, String> {
    let dir = store_dir(&app)?;
    let bytes = tauri::async_runtime::spawn_blocking(move || user_fonts::read(&dir, &id)).await.map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}
#[tauri::command]
async fn user_font_remove(app: AppHandle, id: String) -> Result<(), String> {
    let dir = store_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || user_fonts::remove(&dir, &id)).await.map_err(|e| e.to_string())?
}
/// %XX in Kopfzeilen (encodeURIComponent der Oberfläche)
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 3 <= b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) { out.push(v); i += 3; continue; }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Befehl über die Weboberfläche eines ESP32-Boards schicken (für WLAN-Passwörter mit ! ? ~ oder Umlauten)
#[tauri::command]
async fn esp_web_command(host: String, command: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || camfetch::web_command(&host, &command, std::time::Duration::from_secs(5)))
        .await
        .map_err(|e| e.to_string())?
}

/// Einstellungen-Datei (store.rs): Ordner + gespeicherter Stand
#[derive(Serialize)]
struct StoreRead {
    dir: String,
    main: Option<String>,
    backups: Vec<String>,
}

fn store_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}

/// Gespeicherte Einstellungen lesen (beim Start, falls der Speicher der Oberfläche leer ist)
#[tauri::command]
async fn settings_store_read(app: AppHandle) -> Result<StoreRead, String> {
    let dir = store_dir(&app)?;
    let s = store::read_settings(&dir);
    Ok(StoreRead { dir: dir.to_string_lossy().to_string(), main: s.main, backups: s.backups })
}

/// Einstellungen in die Datei schreiben (+ Tages-Sicherung)
#[tauri::command]
async fn settings_store_write(app: AppHandle, data: String) -> Result<(), String> {
    let dir = store_dir(&app)?;
    store::write_settings(&dir, &data).map_err(|e| e.to_string())
}

/// Wiederherstellen nach Absturz (store.rs): ungespeichertes Projekt im App-Datenordner sichern
#[tauri::command]
async fn recovery_write(app: AppHandle, data: String) -> Result<(), String> {
    let dir = store_dir(&app)?;
    // große Projekte (Bilder) nicht im Haupt-Thread schreiben
    tauri::async_runtime::spawn_blocking(move || store::write_recovery(&dir, &data))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct RecoveryRead {
    data: String,
    saved: u64,
}

/// Gesichertes Projekt vom letzten (abgestürzten) Lauf, falls vorhanden
#[tauri::command]
async fn recovery_read(app: AppHandle) -> Result<Option<RecoveryRead>, String> {
    let dir = store_dir(&app)?;
    Ok(store::read_recovery(&dir).map(|(data, saved)| RecoveryRead { data, saved }))
}

#[tauri::command]
async fn recovery_clear(app: AppHandle) -> Result<(), String> {
    store::clear_recovery(&store_dir(&app)?);
    Ok(())
}

#[derive(Serialize)]
struct RecentItem {
    path: String,
    name: String,
    folder: String,
    used: u64,
    thumb: String,
    exists: bool,
}

/// Zuletzt benutzte Projekte (recent.rs) für die Startseite
#[tauri::command]
async fn recent_list(app: AppHandle) -> Result<Vec<RecentItem>, String> {
    Ok(recent::read(&store_dir(&app)?)
        .into_iter()
        .map(|r| {
            let p = std::path::Path::new(&r.path);
            RecentItem {
                name: p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
                folder: p.parent().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
                exists: p.is_file(),
                used: r.used,
                thumb: r.thumb,
                path: r.path.clone(),
            }
        })
        .collect())
}

/// Merken – nur, wenn die Oberfläche diese Datei gerade benutzen darf (im Dialog gewählt oder schon aus der Liste geöffnet)
#[tauri::command]
async fn recent_add(app: AppHandle, path: String, thumb: String) -> Result<(), String> {
    use tauri_plugin_fs::FsExt;
    if !app.fs_scope().is_allowed(&path) {
        return Err("not allowed".into());
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    recent::add(&store_dir(&app)?, &path, now, &thumb)
}

/// Wieder freigeben – nur ein Pfad aus der eigenen Liste und nur diese eine Datei
#[tauri::command]
async fn recent_open(app: AppHandle, path: String) -> Result<(), String> {
    use tauri_plugin_fs::FsExt;
    if !recent::contains(&store_dir(&app)?, &path) {
        return Err("not in list".into());
    }
    // ein Verweis (Symlink) auf eine andere Dateiart wird nicht freigegeben
    let real = std::fs::canonicalize(&path).map_err(|e| e.to_string())?;
    if !real.is_file() || !recent::valid_path(&real.to_string_lossy()) {
        return Err("not a project".into());
    }
    app.fs_scope().allow_file(&path).map_err(|e| e.to_string())
}

#[tauri::command]
async fn recent_remove(app: AppHandle, path: Option<String>) -> Result<(), String> {
    recent::remove(&store_dir(&app)?, path.as_deref())
}

/// Werkstatt-Sync (libsync.rs): eine Bibliothek mit dem gemeinsamen Ordner abgleichen
#[tauri::command]
async fn libsync_sync(folder: String, kind: String, local: String, device: String, device_name: String, now: u64) -> Result<libsync::SyncResult, String> {
    // Netzlaufwerk kann langsam sein + Sperre wartet kurz -> nicht im Haupt-Thread
    tauri::async_runtime::spawn_blocking(move || {
        libsync::sync_kind(std::path::Path::new(&folder), &kind, &local, &device, &device_name, now).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Werkstatt-Sync: Sicherung der Bibliotheken, bevor der Abgleich lokal etwas ändert
#[tauri::command]
async fn libsync_backup(app: AppHandle, data: String) -> Result<String, String> {
    let dir = store_dir(&app)?;
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    libsync::write_backup(&dir, &data, secs).map(|p| p.to_string_lossy().to_string()).map_err(|e| e.to_string())
}

/// Text einer mitgelieferten Firmware (zum Anzeigen/Prüfen in der Oberfläche)
#[tauri::command]
async fn bundled_firmware(name: String) -> Result<String, String> {
    match name.as_str() {
        "grbl" => Ok(GRBL_HEX.to_string()),
        _ => Err("unknown firmware".into()),
    }
}

#[derive(Serialize)]
struct ElfInfo {
    chip: String,
    chip_id: u16,
    size: usize,
    segments: usize,
    project: String,
    version: String,
    idf: String,
    date: String,
}

/// .elf-Datei prüfen (für welchen Chip, welches Programm, wie groß nach dem Umwandeln)
#[tauri::command]
async fn elf_inspect(path: String) -> Result<ElfInfo, String> {
    let data = std::fs::read(&path).map_err(|e| e.to_string())?;
    let img = elfimg::elf_to_image(&data, 0x20)?;
    let app = img.app.unwrap_or_default();
    Ok(ElfInfo {
        chip: img.chip.name().into(),
        chip_id: img.chip.image_id(),
        size: img.image.len(),
        segments: img.segments,
        project: app.project,
        version: app.version,
        idf: app.idf,
        date: app.date,
    })
}

/// Flash-Größe in Bytes -> Kennung im Firmware-Kopf
fn flash_size_code(bytes: u32) -> u8 {
    match bytes / (1024 * 1024) { 0 | 1 => 0x00, 2 => 0x10, 4 => 0x20, 8 => 0x30, 16 => 0x40, 32 => 0x50, 64 => 0x60, _ => 0x70 }
}

/// Abbruch-Schalter für das Flashen
static FLASH_CANCEL: AtomicBool = AtomicBool::new(false);

/// Firmware flashen. kind = "esp" (ESP32-Familie, .bin) oder "avr" (Arduino, .hex).
/// Trennt vorher die Maschinen-Verbindung (der Port muss frei sein).
#[tauri::command]
async fn flash_firmware(app: AppHandle, port: String, path: String, kind: String, offset: u32, baud: u32, usb_jtag: bool, flash_size: u32) -> Result<String, String> {
    close_port(&port);
    FLASH_CANCEL.store(false, Ordering::SeqCst);
    // "bundled:grbl" = mitgelieferte GRBL-Datei
    let data = if path == "bundled:grbl" { GRBL_HEX.as_bytes().to_vec() } else { std::fs::read(&path).map_err(|e| e.to_string())? };
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        // den Lese-Threads der alten Verbindung Zeit geben, den Port loszulassen
        std::thread::sleep(std::time::Duration::from_millis(400));
        let mut p = serial::open_flash_port(&port)?;
        let prog = move |name: &str, json: String| {
            let value: serde_json::Value = serde_json::from_str(&json).unwrap_or(serde_json::Value::Null);
            let _ = app2.emit(name, value);
        };
        if kind == "elf" {
            // .elf erst in ein ESP-Abbild umwandeln, dann wie eine .bin flashen
            let img = elfimg::elf_to_image(&data, flash_size_code(flash_size))?;
            let opt = flash::EspOptions { offset, baud, usb_jtag, flash_size };
            return flash::flash_esp(&mut p, &img.image, &opt, &prog, &FLASH_CANCEL);
        }
        if kind == "avr" {
            let text = String::from_utf8_lossy(&data).to_string();
            flash::flash_avr(&mut p, &text, &prog, &FLASH_CANCEL)
        } else {
            let opt = flash::EspOptions { offset, baud, usb_jtag, flash_size };
            flash::flash_esp(&mut p, &data, &opt, &prog, &FLASH_CANCEL)
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Verbindung(en) auf genau diesem Port trennen (Flashen braucht den Port; andere Maschinen bleiben verbunden).
/// A plotter file being sent on this port is stopped first (knife up), so flashing never writes into a running cut.
fn close_port(port: &str) {
    if plotsend::busy_port().as_deref() == Some(port) { plotsend::stop_and_wait(std::time::Duration::from_secs(3)); }
    let ids: Vec<String> = MACHINES.lock().map(|g| g.iter().filter(|s| s.target == port).map(|s| s.id.clone()).collect()).unwrap_or_default();
    for id in ids { close_id(&id); }
}

/// Firmware-ZIP (grblHAL Web Builder) prüfen: Teile mit Adressen, Chip, nötige Flash-Größe, Version,
/// und ob der erwartete Board-Name (z. B. "MKS DLC32 MAX") in der Firmware steht
#[derive(Serialize)]
struct ZipPartInfo { name: String, role: String, offset: u32, size: usize }
#[derive(Serialize)]
struct ZipInfo { parts: Vec<ZipPartInfo>, chip_id: Option<u16>, chip: String, needs_flash: u32, version: String, board_ok: Option<bool> }

#[tauri::command]
async fn fw_zip_inspect(path: String, expect: Option<String>) -> Result<ZipInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        let fw = fwzip::firmware_from_zip(&bytes)?;
        let app = fw.parts.iter().find(|p| p.role == "app").map(|p| p.data.as_slice()).unwrap_or(&[]);
        Ok(ZipInfo {
            parts: fw.parts.iter().map(|p| ZipPartInfo { name: p.name.clone(), role: p.role.into(), offset: p.offset, size: p.data.len() }).collect(),
            chip_id: fw.chip_id,
            chip: fw.chip_id.map(|c| flash::chip_name_from_image_id(c).to_string()).unwrap_or_else(|| "?".into()),
            needs_flash: fw.needs_flash,
            version: fwzip::find_version(app),
            board_ok: expect.filter(|e| !e.is_empty()).map(|e| fwzip::contains_text(app, &e)),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Alle Teile einer Firmware-ZIP in einer Sitzung flashen
#[tauri::command]
async fn flash_zip(app: AppHandle, port: String, path: String, baud: u32, usb_jtag: bool, flash_size: u32) -> Result<String, String> {
    close_port(&port);
    FLASH_CANCEL.store(false, Ordering::SeqCst);
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    let fw = fwzip::firmware_from_zip(&bytes)?;
    if fw.needs_flash > flash_size { return Err(format!("too large: needs {} MB flash", fw.needs_flash >> 20)); }
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        let mut p = serial::open_flash_port(&port)?;
        let prog = move |name: &str, json: String| {
            let value: serde_json::Value = serde_json::from_str(&json).unwrap_or(serde_json::Value::Null);
            let _ = app2.emit(name, value);
        };
        let parts: Vec<(u32, &[u8])> = fw.parts.iter().map(|p| (p.offset, p.data.as_slice())).collect();
        let opt = flash::EspOptions { offset: 0, baud, usb_jtag, flash_size };
        flash::flash_esp_parts(&mut p, &parts, &opt, &prog, &FLASH_CANCEL)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---- G-Code für die Simulation lesen (gcodesim.rs) ----

/// G-Code-Text (Bytes) lesen: Bewegungen, Zeiten, Hinweise. Einstellungen als JSON im Kopf "opts".
/// Antwort: Bytes (Aufbau siehe gcodesim::encode)
#[tauri::command]
async fn gcodesim_parse(request: tauri::ipc::Request<'_>) -> Result<tauri::ipc::Response, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("expected G-code text".into()) };
    let opts: gcodesim::Options = match request.headers().get("opts") {
        Some(h) => serde_json::from_slice(h.as_bytes()).map_err(|e| e.to_string())?,
        None => Default::default(),
    };
    let data = data.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let start = std::time::Instant::now();
        let prog = gcodesim::parse(&String::from_utf8_lossy(&data), &opts);
        // nur beim Entwickeln: im Terminal sehen, dass Rust gelesen hat
        if cfg!(debug_assertions) {
            eprintln!("gcodesim: {} moves in {:.0} ms", prog.kind.len(), start.elapsed().as_secs_f64() * 1000.0);
        }
        gcodesim::encode(&prog)
    })
        .await
        .map(tauri::ipc::Response::new)
        .map_err(|e| e.to_string())
}

// ---- Fräsergebnis für die 3D-Ansicht (carvesim.rs) ----

/// Kennung der Rechnung, die abgebrochen werden soll (0 = keine)
static CARVESIM_CANCEL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Materialabtrag aus G-Code-Text (Bytes). Kopf "job": JSON mit Fräsern und Zellenzahl, Kopf "id": Kennung der Rechnung.
/// Fortschritt: Ereignis "carvesim-progress" { id, p }. Antwort: Bytes (Aufbau siehe carvesim::encode), leer = nichts gefräst
#[tauri::command]
async fn carvesim_run(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<tauri::ipc::Response, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("expected G-code text".into()) };
    let head = |name: &str| request.headers().get(name).map(|h| h.as_bytes().to_vec());
    let job: carvesim::Job = serde_json::from_slice(&head("job").ok_or("no job")?).map_err(|e| e.to_string())?;
    let id: u64 = head("id").and_then(|h| String::from_utf8(h).ok()).and_then(|s| s.parse().ok()).ok_or("no id")?;
    let data = data.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut prog = |p: f64| {
            let _ = app.emit("carvesim-progress", serde_json::json!({ "id": id, "p": p }));
            CARVESIM_CANCEL.load(Ordering::SeqCst) != id
        };
        if CARVESIM_CANCEL.load(Ordering::SeqCst) == id {
            return Err("cancelled".to_string());
        }
        let start = std::time::Instant::now();
        let res = carvesim::carve(&String::from_utf8_lossy(&data), &job, &mut prog);
        // nur beim Entwickeln: im Terminal sehen, dass Rust gerechnet hat
        if cfg!(debug_assertions) {
            eprintln!("carvesim: {} cells in {:.0} ms", res.as_ref().map_or(0, |r| r.h.len()), start.elapsed().as_secs_f64() * 1000.0);
        }
        if CARVESIM_CANCEL.load(Ordering::SeqCst) == id {
            return Err("cancelled".to_string());
        }
        Ok(tauri::ipc::Response::new(res.map(|r| carvesim::encode(&r)).unwrap_or_default()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Materialabtrag abbrechen (die Rechnung mit dieser Kennung hört beim nächsten Fortschritt auf)
#[tauri::command]
fn carvesim_cancel(id: u64) {
    CARVESIM_CANCEL.store(id, Ordering::SeqCst);
}

// ---- Bildgravur rechnen (imgraster.rs) ----

/// Graustufen des Quellbilds (32-Bit-Zahlen als Bytes) auf das Gravur-Raster umrechnen, verbessern und rastern.
/// Kopf "job": JSON mit Größen und Einstellungen. Antwort: Bytes (Aufbau siehe imgraster::encode)
#[tauri::command]
async fn imgraster_run(request: tauri::ipc::Request<'_>) -> Result<tauri::ipc::Response, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("expected image data".into()) };
    let job: imgraster::Job = serde_json::from_slice(request.headers().get("job").ok_or("no job")?.as_bytes()).map_err(|e| e.to_string())?;
    let data = data.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let start = std::time::Instant::now();
        let burn = imgraster::run(&imgraster::floats(&data), &job)?;
        // nur beim Entwickeln: im Terminal sehen, dass Rust gerechnet hat
        if cfg!(debug_assertions) {
            eprintln!("imgraster: {} x {} ({}) in {:.0} ms", job.gw, job.gh, job.raster.method, start.elapsed().as_secs_f64() * 1000.0);
        }
        Ok(tauri::ipc::Response::new(imgraster::encode(&burn, job.gw, job.gh)))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Nur beim Entwickeln: eine Zeile des Fensters im Terminal zeigen (Zeiten der geprüften Schritte, camPost.ts).
/// In der fertigen App tut der Befehl nichts.
#[tauri::command]
fn dev_log(text: String) {
    if cfg!(debug_assertions) {
        // nur druckbare Zeichen, eine Zeile, begrenzte Länge
        let line: String = text.chars().filter(|c| !c.is_control()).take(300).collect();
        eprintln!("{line}");
    }
}

/// SCHRITTE NACH DEM G-CODE (gcodefinish.rs): Bogen-Glättung, Sperrzonen, Drehachse, passt es ins Rohteil?
#[tauri::command(async)]
fn gcode_finish(gcode: String, steps: gcodefinish::Steps) -> serde_json::Value {
    let start = std::time::Instant::now();
    let n = gcode.len();
    let r = gcodefinish::finish(gcode, &steps);
    if cfg!(debug_assertions) {
        eprintln!("gcode finish: {n} bytes ({:.1} ms)", start.elapsed().as_secs_f64() * 1000.0);
    }
    r
}

/// LASER-G-CODE (lasergcode.rs) aus dem Auftrag des Fensters (laserJob.ts). Rohdaten: 4 Bytes Länge des Auftrags
/// (little endian), der Auftrag als JSON, danach die Bildpunkte aller Bilder (Bildgravur). Das Fenster vergleicht die
/// Antwort mit dem G-Code aus laserCam.ts (checkPost in camPost.ts).
#[tauri::command]
async fn laser_generate(request: tauri::ipc::Request<'_>) -> Result<lasergcode::Output, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the job as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (job, data) = lasergcode::split_body(&body)?;
        let start = std::time::Instant::now();
        let out = lasergcode::generate(&job, data)?;
        if cfg!(debug_assertions) {
            eprintln!("lasergcode: {} layer(s), {} image(s), {} lines, {} warning(s) ({:.1} ms)", job.layers.len(), job.layers.iter().map(|l| l.images.len()).sum::<usize>(), out.gcode.split('\n').count(), out.warnings.len(), start.elapsed().as_secs_f64() * 1000.0);
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// PLASMA-G-CODE (plasmagcode.rs) aus dem Auftrag des Fensters (plasmaJob.ts). Das Fenster vergleicht die Antwort mit
/// dem G-Code aus plasmaCam.ts (checkPost in camPost.ts).
#[tauri::command(async)]
fn plasma_generate(job: plasmagcode::Job) -> Result<plasmagcode::Output, String> {
    let start = std::time::Instant::now();
    let out = plasmagcode::generate(&job)?;
    if cfg!(debug_assertions) {
        eprintln!("plasmagcode: {} cut setting(s), {} lines, {} warning(s) ({:.1} ms)", job.cuts.len(), out.gcode.as_ref().map_or(0, |g| g.split('\n').count()), out.warnings.len(), start.elapsed().as_secs_f64() * 1000.0);
    }
    Ok(out)
}

/// PLOTTER (plotter.rs): pen and cutting plotters – order, drag-knife offset, overcut, HPGL or G-code. Only in the app,
/// the window has no twin (plotterJob.ts, ui/plotterPanel.ts).
#[tauri::command(async)]
fn plotter_generate(job: plotter::Job) -> Result<plotter::Output, String> {
    let start = std::time::Instant::now();
    let out = plotter::generate(&job)?;
    if cfg!(debug_assertions) {
        eprintln!("plotter: {} path(s) in, {} out, {} warning(s) ({:.1} ms)", job.paths.len(), out.stats.paths, out.warnings.len(), start.elapsed().as_secs_f64() * 1000.0);
    }
    Ok(out)
}

/// PLOTTER SENDING (plotsend.rs): our own HPGL file to a cutting plotter on a serial port. Returns when the port is
/// open; sending runs in the background with events "plotter-send" ({sent,total,waiting}, at the end {done} / {stopped,
/// penUp} / {error}). Never on a port a machine connection uses. NOT tried on a real plotter yet.
#[tauri::command]
async fn plotter_send(app: AppHandle, port: String, baud: u32, flow: String, text: String) -> Result<(), String> {
    plotsend::check_hpgl(&text)?;
    let flow = plotsend::Flow::parse(&flow)?;
    let usb = plotsend::is_usb_id(&port);
    // a USB printer has no baud rate and USB itself makes us wait (no XON/XOFF, no CTS)
    let flow = if usb { plotsend::Flow::None } else { flow };
    if !usb && !(1200..=921_600).contains(&baud) {
        return Err(format!("baud rate {baud}"));
    }
    let used = MACHINES.lock().map(|g| g.iter().any(|s| s.target == port && s.conn.is_alive())).unwrap_or(false);
    if used {
        return Err("already-connected".into());
    }
    plotsend::begin(&port)?;
    let mut dev = match tauri::async_runtime::spawn_blocking({
        let port = port.clone();
        move || -> Result<Box<dyn plotsend::PlotPort + Send>, String> {
            if usb {
                Ok(Box::new(plotsend::UsbPlot::open(&port, plotsend::stop_flag())?))
            } else {
                Ok(Box::new(plotsend::SerialPlot::open(&port, baud)?))
            }
        }
    })
    .await
    {
        Ok(Ok(d)) => d,
        Ok(Err(e)) => { plotsend::end(); return Err(e); }
        Err(e) => { plotsend::end(); return Err(e.to_string()); }
    };
    std::thread::spawn(move || {
        let mut last = std::time::Instant::now();
        let mut was_waiting = false;
        let app2 = app.clone();
        let mut report = |p: plotsend::Progress| {
            // at most every 150 ms, but always when waiting starts or ends
            if p.waiting != was_waiting || last.elapsed() >= std::time::Duration::from_millis(150) || p.sent == p.total {
                was_waiting = p.waiting;
                last = std::time::Instant::now();
                let _ = app2.emit("plotter-send", serde_json::json!({ "sent": p.sent, "total": p.total, "waiting": p.waiting }));
            }
        };
        let r = plotsend::send(&mut *dev, &text, flow, plotsend::stop_flag(), std::time::Duration::from_millis(10), &mut report);
        drop(dev);
        plotsend::end();
        let msg = match r {
            Ok(plotsend::Outcome::Done) => serde_json::json!({ "done": true }),
            Ok(plotsend::Outcome::Stopped { pen_up }) => serde_json::json!({ "stopped": true, "penUp": pen_up }),
            Err(e) => serde_json::json!({ "error": e.to_string() }),
        };
        let _ = app.emit("plotter-send", msg);
    });
    Ok(())
}

/// Plotters that show up as a USB printer (no serial port, e.g. the VEVOR cutter); ids "usb:VVVV:PPPP:bus-address"
#[tauri::command(async)]
fn plotter_usb_list() -> Vec<plotsend::UsbPrinter> {
    plotsend::usb_printers()
}

/// Stop sending to the plotter (after the current piece, then `PU;`)
#[tauri::command]
fn plotter_send_stop() -> bool {
    let busy = plotsend::busy();
    plotsend::request_stop();
    busy
}

/// HPGL/PLT- UND G-CODE-IMPORT (importplt.rs): liest den Text der Datei. Eingefügt wird, was Rust gelesen hat; plotParse.ts
/// liest nur, wenn Rust fehlt oder scheitert (importRust.ts, readInRust).
#[tauri::command(async)]
fn import_plt(kind: String, text: String) -> importplt::Parsed {
    let start = std::time::Instant::now();
    let out = if kind == "hpgl" { importplt::parse_hpgl(&text) } else { importplt::parse_gcode(&text) };
    if cfg!(debug_assertions) {
        let pts: usize = out.paths.iter().map(|p| p.pts.len()).sum();
        eprintln!("importplt: {kind}, {} path(s), {pts} point(s), {} circle(s) ({:.1} ms)", out.paths.len(), out.circles.len(), start.elapsed().as_secs_f64() * 1000.0);
    }
    out
}

/// DXF-IMPORT (importdxf.rs): liest den Text der Datei. Eingefügt wird, was Rust gelesen hat; dxfParse.ts liest nur,
/// wenn Rust fehlt oder scheitert (importRust.ts, readInRust).
#[tauri::command(async)]
fn import_dxf(text: String) -> Result<importdxf::Parsed, String> {
    let start = std::time::Instant::now();
    let out = importdxf::parse_dxf(&text)?;
    if cfg!(debug_assertions) {
        let pts: usize = out.paths.iter().map(|p| p.pts.len()).sum();
        eprintln!("importdxf: {} path(s), {pts} point(s), {} circle(s), {} text(s) ({:.1} ms)", out.paths.len(), out.circles.len(), out.texts.len(), start.elapsed().as_secs_f64() * 1000.0);
    }
    Ok(out)
}

/// SVG-PFADE (importsvg.rs): Pfad-Daten und transform-Angaben, die svgImport.ts beim Lesen einer SVG gesammelt hat. Das
/// Fenster vergleicht die Antwort mit dem, was svgPath.ts daraus gemacht hat (importRust.ts); eingefügt wird weiter das TypeScript.
#[tauri::command(async)]
fn import_svg(paths: Vec<(String, f64)>, transforms: Vec<String>) -> importsvg::Output {
    let start = std::time::Instant::now();
    let job = importsvg::Job { paths, transforms };
    let out = importsvg::run(&job);
    if cfg!(debug_assertions) {
        let pts: usize = out.paths.iter().flatten().map(|s| s.pts.len()).sum();
        eprintln!("importsvg: {} path(s), {pts} point(s), {} transform(s) ({:.1} ms)", job.paths.len(), job.transforms.len(), start.elapsed().as_secs_f64() * 1000.0);
    }
    out
}

/// PDF/AI-IMPORT (importpdf.rs): liest die Datei (als Rohdaten). Eingefügt wird, was Rust gelesen hat; pdfParse.ts liest
/// nur, wenn Rust fehlt oder scheitert (importRust.ts, readInRust).
#[tauri::command]
async fn import_pdf(request: tauri::ipc::Request<'_>) -> Result<importpdf::Parsed, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the file as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let start = std::time::Instant::now();
        let out = importpdf::parse_pdf(&body);
        if cfg!(debug_assertions) {
            let pts: usize = out.paths.iter().map(|p| p.pts.len()).sum();
            eprintln!("importpdf: {} content stream(s), {} path(s), {pts} point(s) ({:.1} ms)", out.contents, out.paths.len(), start.elapsed().as_secs_f64() * 1000.0);
        }
        out
    })
    .await
    .map_err(|e| e.to_string())
}

/// BILD NACHZEICHNEN (imagetrace.rs): Der Dialog schickt das Graustufenbild einmal als Rohdaten (traceBody in traceCalc.ts)
/// und bekommt eine Kennung; je Änderung der Regler rechnet trace_run mit den neuen Einstellungen. Eingefügt wird, was Rust
/// gerechnet hat; traceCalc.ts rechnet nur, wenn Rust fehlt oder scheitert (traceRust.ts).
#[tauri::command]
async fn trace_open(request: tauri::ipc::Request<'_>) -> Result<u32, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the image as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || imagetrace::session_open(&body)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn trace_run(id: u32, opts: imagetrace::Opts) -> Result<imagetrace::Output, String> {
    let img = imagetrace::session_image(id).ok_or("trace: no such image (dialog closed?)")?;
    tauri::async_runtime::spawn_blocking(move || {
        let start = std::time::Instant::now();
        let out = imagetrace::session_run(&img, &opts)?;
        if cfg!(debug_assertions) {
            let pts: usize = out.paths.iter().map(|p| p.pts.len()).sum();
            eprintln!("imagetrace: {} x {} px, {} path(s), {pts} point(s) ({:.1} ms)", opts.w, opts.h, out.paths.len(), start.elapsed().as_secs_f64() * 1000.0);
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn trace_close(id: u32) {
    imagetrace::session_close(id);
}

/// STL EINLESEN UND SCHNEIDEN (stlslice.rs): Datei bzw. Dreiecksliste, Ansicht und Höhe als Rohdaten (stlBody in
/// stlMesh.ts). Das Fenster vergleicht die Antwort mit seinem Schnitt (importRust.ts); eingefügt wird weiter das TypeScript.
/// STL-ERKENNUNG (stlslice.rs, recognize_features): derselbe Körper wie bei import_stl; Rust erkennt Außenkontur, Löcher
/// und Taschen. Das Fenster vergleicht (stlInteraction.ts); eingefügt wird sein Ergebnis.
#[tauri::command]
async fn import_stl_features(request: tauri::ipc::Request<'_>) -> Result<serde_json::Value, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the model as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (head, data) = stlslice::split_body(&body)?;
        stlslice::run_features(&head, data)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn import_stl(request: tauri::ipc::Request<'_>) -> Result<stlslice::Output, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the model as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (head, data) = stlslice::split_body(&body)?;
        let start = std::time::Instant::now();
        let out = stlslice::run(&head, data)?;
        if cfg!(debug_assertions) {
            eprintln!("stlslice: {} triangle(s), {} vertices, {} loop(s), best height {:.3} ({:.1} ms)", out.triangles, out.vertices, out.slice.loops.len(), out.best, start.elapsed().as_secs_f64() * 1000.0);
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 3MF- UND OBJ-IMPORT FÜR DAS FENSTER (meshimport.rs): Datei als Rohdaten wie import_mesh; Antwort: die Dreiecke als
/// Rohdaten (f32, 9 Werte je Dreieck). Das Fenster öffnet das Modell, das Rust gelesen hat (importers/meshRust.ts);
/// scheitert Rust, liest das Fenster selbst (mit seinen übersetzten Fehlermeldungen).
#[tauri::command(async)]
async fn import_mesh_data(request: tauri::ipc::Request<'_>) -> Result<tauri::ipc::Response, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the model as raw data".into()) };
    let body = body.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let (head, data) = meshimport::split_body(&body)?;
        meshimport::positions_raw(&head, data)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

/// 3MF- UND OBJ-IMPORT (meshimport.rs): Datei als Rohdaten (meshBody in stlMesh.ts). Das Fenster vergleicht Anzahl,
/// Größe und Prüfsumme der Dreiecke mit dem, was meshImport.ts gelesen hat (importRust.ts).
#[tauri::command]
async fn import_mesh(request: tauri::ipc::Request<'_>) -> Result<meshimport::Summary, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the model as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (head, data) = meshimport::split_body(&body)?;
        let start = std::time::Instant::now();
        let out = meshimport::run(&head, data)?;
        if cfg!(debug_assertions) {
            eprintln!("meshimport: {}, {} triangle(s) ({:.1} ms)", head.kind, out.triangles, start.elapsed().as_secs_f64() * 1000.0);
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// PLANUNG JE FORM (cutplan.rs): was plasmaCam.ts/laserCam.ts beim Erzeugen des G-Codes geplant haben (Start, Richtung,
/// Anfahrt, Haltestege, Überlauf). Das Fenster vergleicht die Antwort (planRust.ts); verwendet wird weiter das TypeScript.
#[tauri::command(async)]
fn plan_check(job: cutplan::Job) -> cutplan::Output {
    let start = std::time::Instant::now();
    let out = cutplan::run(&job);
    if cfg!(debug_assertions) {
        eprintln!("cutplan: {} plasma shape(s), {} laser layer(s) ({:.1} ms)", job.plasma.len(), job.laser.len(), start.elapsed().as_secs_f64() * 1000.0);
    }
    out
}

/// ISOLATIONSBAHNEN (pcbiso.rs): dieselbe Rechnung wie der Hintergrund-Thread des Platinen-Dialogs (field.ts). Das
/// Fenster vergleicht die Antwort (importRust.ts); verwendet wird weiter das Ergebnis aus dem TypeScript.
#[tauri::command(async)]
fn pcb_isolate(job: pcbiso::IsoJob) -> pcbiso::IsoResult {
    let start = std::time::Instant::now();
    let out = pcbiso::isolate(&job);
    if cfg!(debug_assertions) {
        eprintln!("pcbiso: {} object(s), {} line(s), {} net(s), grid {:.3} mm ({:.1} ms)", job.objs.len(), out.lines.len(), out.nets, out.h, start.elapsed().as_secs_f64() * 1000.0);
    }
    out
}

/// GERBER/EXCELLON LESEN (pcbparse.rs): Text einer Platinen-Datei. Das Fenster vergleicht die Antwort mit dem, was
/// gerber.ts/excellon.ts gelesen haben (importRust.ts); verwendet wird weiter das TypeScript.
#[tauri::command(async)]
fn pcb_parse(kind: String, text: String) -> Result<serde_json::Value, String> {
    let start = std::time::Instant::now();
    let out = if kind == "gerber" { serde_json::to_value(pcbparse::parse_gerber(&text)?) } else { serde_json::to_value(pcbparse::parse_excellon(&text)?) }.map_err(|e| e.to_string())?;
    if cfg!(debug_assertions) {
        eprintln!("pcbparse: {kind}, {} bytes ({:.1} ms)", text.len(), start.elapsed().as_secs_f64() * 1000.0);
    }
    Ok(out)
}

/// POSTPROZESSOR (postproc.rs): neutrales Programm + Steuerung (posts.ts) + Optionen; ohne Fehler auch die Rückprüfung
/// (pathcheck.rs, wie samePath). Das Fenster vergleicht die Antwort mit dem, was postProcess.ts und pathCompare.ts
/// ergeben haben (postExport.ts); gespeichert wird weiter das TypeScript.
#[tauri::command(async)]
fn post_process(neutral: String, def: postproc::PostDef, o: postproc::PostOptions) -> postproc::PostResult {
    let start = std::time::Instant::now();
    let mut out = postproc::post_process(&neutral, &def, &o);
    if out.error.is_none() {
        out.check = Some(pathcheck::same_path(&neutral, &out.gcode, o.inch, 0.02));
    }
    if cfg!(debug_assertions) {
        eprintln!("postproc: {} bytes in, {} bytes out ({:.1} ms)", neutral.len(), out.gcode.len(), start.elapsed().as_secs_f64() * 1000.0);
    }
    out
}

/// MASCHINENGRENZEN (softlimits.rs): Job-Zeilen (mit \n verbunden), Startlage und Maschinenzustand beim Start. Das
/// Fenster vergleicht die Antwort mit softLimits.ts (limitGuard.ts); ob gestartet werden darf, entscheidet weiter das Fenster.
#[tauri::command(async)]
fn soft_limits(text: String, start: softlimits::ScanStart, env: softlimits::LimitEnv) -> serde_json::Value {
    let t0 = std::time::Instant::now();
    let lines: Vec<String> = text.split('\n').map(String::from).collect();
    let ext = softlimits::scan_job_extents(&lines, &start);
    let res = softlimits::check_limits(&ext, &env);
    if cfg!(debug_assertions) {
        eprintln!("softlimits: {} line(s), {} over ({:.1} ms)", lines.len(), res.over.len(), t0.elapsed().as_secs_f64() * 1000.0);
    }
    serde_json::json!({ "ext": ext, "res": res })
}

/// BOHRZYKLEN (cycles.rs): vor dem Job-Start in G0/G1 umwandeln. Fehler: "Zeilenindex:Grund". Der Befehl steht hier,
/// damit cycles.rs ohne Tauri auch im nativen Probestück läuft (native/)
#[tauri::command]
async fn gcode_expand_cycles(lines: Vec<String>) -> Result<cycles::Expanded, String> {
    tauri::async_runtime::spawn_blocking(move || cycles::expand(&lines)).await.map_err(|e| e.to_string())?
}

/// QR-CODE (qrencode.rs): Text und Fehlerkorrektur. Der Dialog und die Seriennummern nehmen den Code aus Rust (qrTool.ts);
/// null = Text zu lang.
#[tauri::command(async)]
fn qr_encode(text: String, ecc: String) -> serde_json::Value {
    match qrencode::encode_qr(&text, &ecc) {
        None => serde_json::Value::Null,
        Some(q) => {
            let outlines = qrencode::qr_outlines(&q.modules);
            serde_json::json!({ "version": q.version, "size": q.size, "modules": q.modules, "outlines": outlines })
        }
    }
}

/// VEKTOR-EXPORT (vexport.rs): neutrale Elemente (mm, Y oben) und Format (svg, dxf, pdf, plt). Das Fenster vergleicht die
/// Antwort mit vectorExport.ts (exportMenu.ts); gespeichert wird weiter das TypeScript.
#[tauri::command(async)]
fn vector_export(items: Vec<vexport::Item>, format: String) -> Result<vexport::ExpResult, String> {
    vexport::export(&items, &format).ok_or_else(|| format!("unknown format {format}"))
}

/// LANGE PLATTE (longboard.rs): ganzes Programm, Einstellungen und Stifte des Dialogs. Das Fenster vergleicht die Antwort
/// mit longBoard.ts (longBoardDialog.ts); welche Abschnitte die Maschine bekommt, bestimmt weiter das Fenster.
#[tauri::command(async)]
fn long_board(job: longboard::Job) -> serde_json::Value {
    longboard::run(&job)
}

/// WERKZEUGMAGAZIN (magazine.rs): gespeichertes Magazin bereinigen bzw. die Schritte für Holen/Ablegen/Anfahren eines
/// Platzes. Das Fenster vergleicht die Antwort mit magazine.ts; gefahren werden weiter die Schritte des Fensters.
#[tauri::command(async)]
fn magazine_clean(raw: serde_json::Value) -> magazine::Magazine {
    magazine::clean_magazine(&raw)
}
#[tauri::command(async)]
fn magazine_check(m: magazine::Magazine, slot: magazine::Slot, what: String, env: magazine::RackEnv) -> serde_json::Value {
    let need = magazine::needs_steps(&m, &slot, if what == "put" { "put" } else { "get" });
    serde_json::json!({ "steps": magazine::steps(&m, &slot, &what), "blocked": magazine::rack_blocked(&m, &env), "need": need, "runs": magazine::runs_on(&m, &slot) })
}
#[tauri::command(async)]
fn magazine_forget(prev: magazine::Magazine, raw: serde_json::Value) -> magazine::Magazine {
    magazine::forget_tests(&prev, &magazine::clean_magazine(&raw))
}
#[tauri::command(async)]
fn magazine_start(m: magazine::Magazine, text: String, first: String, ids: Vec<String>) -> serde_json::Value {
    let lines: Vec<String> = text.split('\n').map(String::from).collect();
    let nums = magazine::tool_numbers_in(&lines);
    let at = |id: &str| magazine::slot_for_tool(&m, id).map(|s| s.n);
    let slots: Vec<Option<f64>> = nums.iter().map(|&n| at(if n >= 1.0 { ids.get(n as usize - 1).map_or("", |s| s.as_str()) } else { "" })).collect();
    serde_json::json!({ "nums": nums, "first": if first.is_empty() { None } else { at(&first) }, "slots": slots })
}

/// ZWEISEITIG (twosided.rs): Einrichtung, Hindernisse, Schnitte beider Seiten. Das Fenster vergleicht die Antwort mit
/// twoSided.ts (twoSidedJob.ts); Warnungen und Tiefen kommen weiter aus dem Fenster.
#[tauri::command(async)]
fn two_sided(job: twosided::Job) -> serde_json::Value {
    twosided::run(&job)
}
#[tauri::command(async)]
fn two_sided_clean(raw: serde_json::Value) -> Option<twosided::Setup> {
    twosided::clean_setup(&raw)
}

/// SKIZZEN-BEDINGUNGEN (sketchsolve.rs): Formen, Bedingungen, Gewichte. Das Fenster vergleicht die Antwort mit
/// sketchSolve.ts (constrainTool.ts); in die Zeichnung geschrieben wird weiter das Ergebnis des Fensters.
#[tauri::command(async)]
fn sketch_solve(shapes: sketchsolve::Shapes, cons: Vec<sketchsolve::GCon>, weights: std::collections::HashMap<String, Vec<f64>>) -> sketchsolve::SolveResult {
    sketchsolve::solve(&shapes, &cons, &weights, 60)
}
#[tauri::command(async)]
fn sketch_freedom(shapes: sketchsolve::Shapes, cons: Vec<sketchsolve::GCon>, circles: Vec<String>) -> usize {
    sketchsolve::freedom(&shapes, &cons, &circles)
}

/// VERSATZ OFFENER LINIEN (offsetopen.rs): Punkte, Abstand, Toleranz, angeklickte Stelle. Das Fenster vergleicht die
/// Antwort mit offsetOpen.ts (commands.ts); erzeugt wird weiter das Ergebnis des Fensters.
#[tauri::command(async)]
fn offset_open(pts: Vec<offsetopen::P>, d: f64, tol: f64, at: Option<offsetopen::P>) -> serde_json::Value {
    serde_json::json!({ "lines": offsetopen::offset_open_path(&pts, d, tol), "side": at.map(|p| offsetopen::side_of(&pts, p)) })
}

/// TRIMMEN (trim.rs): Kontur, schneidende Konturen, Klickpunkt. Das Fenster vergleicht die Antwort mit trim.ts
/// (trimTool.ts); was in die Zeichnung kommt, bestimmt weiter das Fenster.
#[tauri::command(async)]
fn trim_check(path: trim::Path, cutters: Vec<trim::Path>, at: trim::Pt) -> serde_json::Value {
    trim::check(&path, &cutters, at)
}

/// KLEINE GENERATOREN (generators.rs): Biegescharnier, Lüftungsgitter, Skalen, Mandala. Der Dialog zeigt und fügt ein,
/// was Rust rechnet (dialogCalc.ts); das TypeScript rechnet nur, wenn Rust fehlt oder scheitert.
#[tauri::command(async)]
fn gen_check(job: generators::Job) -> Result<serde_json::Value, String> {
    generators::run(&job)
}

/// FOTO MIT DEM V-STICHEL (photovcarve.rs): Einstellungen + aufbereitetes Raster als Rohdaten. Das Fenster vergleicht
/// die Antwort mit photoVcarve.ts (photoVcarveDialog.ts); geladen bzw. gespeichert wird weiter der G-Code des Fensters.
#[tauri::command]
async fn photo_check(request: tauri::ipc::Request<'_>) -> Result<serde_json::Value, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the grid as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (head, g) = photovcarve::split_body(&body)?;
        Ok(photovcarve::run(&head, &g))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// RELIEF (relief.rs): Auftrag des Relief-Dialogs als Rohdaten (Kopf als JSON, Grauwerte als f32). Das Fenster vergleicht
/// die Zusammenfassung mit reliefBuild.ts (reliefDialog.ts); in den 3D-Dialog geht weiter das Relief des Fensters.
#[tauri::command]
async fn relief_check(request: tauri::ipc::Request<'_>) -> Result<Option<relief::Summary>, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the job as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (head, gray) = relief::split_body(&body)?;
        relief::build(&head, &gray)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// RELIEF FÜR DAS FENSTER (relief.rs): derselbe Auftrag wie relief_check, Antwort als Rohdaten (Kopf, Höhenfeld, Netz) –
/// das Fenster übernimmt das Relief (reliefRust.ts); leer = kein Relief
#[tauri::command(async)]
async fn relief_build(request: tauri::ipc::Request<'_>) -> Result<tauri::ipc::Response, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the job as raw data".into()) };
    let body = body.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let (head, gray) = relief::split_body(&body)?;
        relief::build_raw(&head, &gray)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

/// BOX-GENERATOR (boxgen.rs): Einstellungen des Dialogs. Der Dialog zeigt (auch in 3D) und fügt die Platten ein, die Rust
/// rechnet (boxGen.ts, dialogCalc.ts).
#[tauri::command(async)]
fn box_check(o: boxgen::BoxOptions) -> Vec<boxgen::Panel> {
    boxgen::box_panels(&o)
}

/// LASER-TESTKARTE (testcard.rs): Einstellungen und übersetzte Texte (Schlüssel → Text) des Dialogs. Das Fenster
/// vergleicht die Antwort mit testCard.ts (testCardGen.ts); eingefügt wird weiter die Karte des Fensters.
#[tauri::command(async)]
fn test_card(o: testcard::CardOptions, tr: std::collections::HashMap<String, String>) -> testcard::CardResult {
    testcard::build_card(&o, &tr)
}

/// FANGPUNKTE, ECKE, VERLÄNGERN (snapgeom.rs): Auftrag des Fensters mit den Bausteinen der Formen nahe der Maus. Das
/// Fenster vergleicht die Antwort mit snapGeom.ts/cornerOps.ts (cornerTool.ts, snap.ts); es fängt und ändert weiter selbst.
#[tauri::command(async)]
fn snap_check(job: snapgeom::Job) -> serde_json::Value {
    snapgeom::run(&job)
}

/// DREHACHSE + 3D-MODELL (rotary3d.rs): Auftrag des 3D-Dialogs als Rohdaten (Kopf als JSON, Modell oder Höhenfelder als
/// f32). Das Fenster vergleicht die Zusammenfassung mit rotary3d.ts (cam3dDialog.ts); Bahnen und G-Code bleiben die des Fensters.
#[tauri::command]
async fn rotary3d_check(request: tauri::ipc::Request<'_>) -> Result<serde_json::Value, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the job as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (head, data) = rotary3d::split_body(&body)?;
        rotary3d::run(&head, &data)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// DREHACHSE + 3D-MODELL FÜR DAS FENSTER (rotary3d.rs): derselbe Auftrag wie rotary3d_check, die Antwort mit den ganzen
/// Ergebnissen als Rohdaten (Kopf + f32) – das Fenster übernimmt Modell, gedrehte Seiten, Bahnen und Vorschau (rotary3dRust.ts)
#[tauri::command(async)]
async fn rotary3d_run(request: tauri::ipc::Request<'_>) -> Result<tauri::ipc::Response, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the job as raw data".into()) };
    let body = body.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let (head, data) = rotary3d::split_body(&body)?;
        rotary3d::run_raw(&head, &data)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

/// SIMULATION MIT DREHACHSE (rotarysim.rs): das gelesene Programm als Rohdaten (rotarySimRust.ts). Das Fenster vergleicht
/// die Zusammenfassung mit rotarySim.ts (simulation.ts); angezeigt wird weiter das Ergebnis des Fensters.
#[tauri::command]
async fn rotary_sim_check(request: tauri::ipc::Request<'_>) -> Result<serde_json::Value, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the program as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (head, p) = rotarysim::split_body(&body)?;
        Ok(rotarysim::run(&head, &p))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// FORMEN (shapes.rs): eine Änderung (verschieben, spiegeln, drehen, scheren, umwandeln) an Formen des Fensters. Das Fenster
/// vergleicht die Antwort mit shapeTransform.ts (commands.ts); geändert werden die Formen weiter im Fenster.
#[tauri::command(async)]
fn shape_check(job: serde_json::Value) -> Result<serde_json::Value, String> {
    shapes::run(&job)
}

/// VERKNÜPFTE KOPIEN (linkedcopies.rs): Abgleich nach einer Aktion, Auffrischen, Generator neu, Projektdatei säubern. Das
/// Fenster vergleicht die Antwort mit linkedCopies.ts (linked.ts, beds.ts); die Kopien baut weiter das Fenster.
#[tauri::command(async)]
fn link_check(job: serde_json::Value) -> Result<serde_json::Value, String> {
    linkedcopies::run(&job)
}

/// ZEICHNUNG NEU EINLESEN (reimport.rs): Plan (gleich, geändert, neu, weg …) und Herkunfts-Notizen. Das Fenster vergleicht
/// die Antwort mit reimportMatch.ts (reimportPanel.ts); verwendet wird weiter der Plan des Fensters.
#[tauri::command(async)]
fn reimport_check(job: serde_json::Value) -> Result<serde_json::Value, String> {
    reimport::run(&job)
}

/// DREHEN SIMULIEREN (lathesim.rs): Bewegungen, Werkzeuge und Rohteil der Dreh-Ansicht. Das Fenster vergleicht die
/// Zusammenfassung mit latheSim.ts (latheView.ts); angezeigt wird weiter die Simulation des Fensters.
#[tauri::command(async)]
fn lathe_sim_check(job: lathesim::Job) -> serde_json::Value {
    lathesim::run(&job)
}

/// ZAHNRAD-GENERATOR (geargen.rs): Stirnrad, Zahnstange, Riemenscheibe, Kettenrad aus den Einstellungen des Fensters.
/// Antwort: alle Zahlen eines Laufs wie gearFacts.ts (Teile, kleinste Zahnlücke, Maße, Nut, Hinweise, Merker); der Dialog
/// zeigt und fügt sie ein und macht daraus die Texte (gearGen.ts, dialogCalc.ts). { err } = gescheitert.
#[tauri::command(async)]
fn gear_check(o: geargen::Opts) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || geargen::build(&o).or_else(|e| Ok(serde_json::json!({ "err": e }))))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "gear stopped".to_string())?
}

/// HOLZVERBINDUNGEN (joints.rs): Fingerzinken und Schwalbenschwanz aus den Einstellungen des Fensters. Der Dialog zeigt
/// und fügt ein, was Rust rechnet (jointGen.ts, dialogCalc.ts); { err } = gescheitert, dann rechnet das Fenster.
#[tauri::command(async)]
fn joint_check(o: joints::JointOptions) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || joints::joint(&o).or_else(|e| Ok(serde_json::json!({ "err": e }))))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "joint stopped".to_string())?
}

/// STECKREGAL und FACHTEILER (slotparts.rs) aus den Einstellungen des Fensters. Der Dialog zeigt und fügt ein, was Rust
/// rechnet (shelfGen.ts, dividerGen.ts, dialogCalc.ts); { err } = gescheitert, dann rechnet das Fenster.
#[tauri::command(async)]
fn shelf_check(o: slotparts::ShelfOptions) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || slotparts::shelf(&o).or_else(|e| Ok(serde_json::json!({ "err": e }))))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "shelf stopped".to_string())?
}

#[tauri::command(async)]
fn divider_check(o: slotparts::DividerOptions) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || slotparts::divider(&o).or_else(|e| Ok(serde_json::json!({ "err": e }))))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "divider stopped".to_string())?
}

/// SCHABLONEN-STEGE (stencilbridge.rs): Konturen und Einstellungen des Fensters. Vorschau und Übernehmen nehmen Stege und
/// neue Ausschnitte aus Rust (stencilTool.ts, dialogCalc.ts).
#[tauri::command(async)]
fn stencil_check(job: stencilbridge::Job) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || stencilbridge::bridge_islands(&job.loops, &job.o))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "stencil stopped".to_string())
}

/// ANHÄNGER (ornament.rs): Einstellungen und die fertig gelesene Schrift. Ohne want: das Ergebnis (der Dialog zeigt und
/// fügt es ein, ornamentGen.ts; { err } = gescheitert). Mit want (Ergebnis des Fensters): Rust rechnet selbst und
/// vergleicht (zwei Schichten mit Toleranz, siehe ornament::compare); Antwort null = gleich, sonst die Stelle.
#[tauri::command(async)]
fn ornament_check(job: ornament::Job, want: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || Ok(match want {
            Some(w) => ornament::check(&job, &w),
            None => ornament::ornament(&job.o, &job.text).unwrap_or_else(|e| serde_json::json!({ "err": e })),
        }))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "ornament stopped".to_string())?
}

/// 3D-STECKANHÄNGER (slot_ornament in ornament.rs): beide Teile aus den Einstellungen des Fensters. Der Dialog zeigt und
/// fügt ein, was Rust rechnet (slotOrnamentGen.ts, dialogCalc.ts); { err } = gescheitert, dann rechnet das Fenster.
#[tauri::command(async)]
fn slot_ornament_check(o: ornament::SlotOptions) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || ornament::slot_ornament(&o).or_else(|e| Ok(serde_json::json!({ "err": e }))))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "slot ornament stopped".to_string())?
}

/// BUCHSTABEN-STECKER (lettertopper.rs): Einstellungen und fertig gelesene Zeichen. Ohne want: das Ergebnis (der Dialog
/// zeigt und fügt es ein, letterTopperGen.ts; { err } = gescheitert). Mit want (Ergebnis des Fensters): Rust rechnet
/// selbst und vergleicht (runde Rahmen mit Toleranz); Antwort null = gleich, sonst die Stelle.
#[tauri::command(async)]
fn letter_topper_check(job: lettertopper::Job, want: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || match want {
            Some(w) => lettertopper::check(&job, &w),
            None => lettertopper::run(&job).unwrap_or_else(|e| serde_json::json!({ "err": e })),
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "letter topper stopped".to_string())
}

/// KLEINE TEILE (smallparts.rs): Etikett, Schlüsselanhänger, Fotorahmen aus den Einstellungen des Fensters. Der Dialog
/// zeigt und fügt ein, was Rust rechnet (smallPartsGen.ts, dialogCalc.ts); die Schrift liest das Fenster.
#[tauri::command(async)]
fn small_parts_check(job: smallparts::Job) -> Result<serde_json::Value, String> {
    smallparts::build(&job).or_else(|e| Ok(serde_json::json!({ "err": e })))
}

/// PUZZLE (puzzle.rs): Umriss und Schnittlinien aus den Einstellungen des Fensters. Der Dialog zeigt und fügt ein, was
/// Rust rechnet (puzzleGen.ts, dialogCalc.ts).
#[tauri::command(async)]
fn puzzle_check(o: puzzle::PuzzleOptions) -> serde_json::Value {
    puzzle::puzzle(&o)
}

/// WORTPLÄTTCHEN (wordtiles.rs): Einstellungen und Startwert. Ohne want: Anordnung und Platten (der Dialog nimmt sie,
/// wordTilesGen.ts; { err } = gescheitert). Mit want (Ergebnis des Fensters): Rust rechnet selbst und vergleicht; Antwort
/// null = gleich, sonst die Stelle.
#[tauri::command(async)]
fn word_tiles_check(job: wordtiles::Job, want: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || match want {
            Some(w) => wordtiles::check(&job, &w),
            None => wordtiles::run(&job).unwrap_or_else(|e| serde_json::json!({ "err": e })),
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "word tiles stopped".to_string())
}

/// FALTSCHACHTEL (foldbox.rs) aus den Einstellungen des Fensters. Der Dialog zeigt und fügt ein, was Rust rechnet
/// (foldBoxGen.ts, dialogCalc.ts); { err } = gescheitert, dann rechnet das Fenster.
#[tauri::command(async)]
fn fold_box_check(o: foldbox::FoldBoxOptions) -> Result<serde_json::Value, String> {
    foldbox::fold_box(&o).or_else(|e| Ok(serde_json::json!({ "err": e })))
}

/// SCHATTENBOX (shadowbox.rs): Einstellungen und fertig gelesene Schrift. Ohne want: das Ergebnis (der Dialog zeigt und
/// fügt es ein, shadowBoxGen.ts; { err } = gescheitert). Mit want (Ergebnis des Fensters): Rust rechnet selbst und
/// vergleicht (Flächen nach Teilen, Ringen und Fläche); Antwort null = gleich, sonst die Stelle.
#[tauri::command(async)]
fn shadow_box_check(job: shadowbox::Job, want: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || match want {
            Some(w) => shadowbox::check(&job, &w),
            None => shadowbox::shadow_box(&job.o, &job.text).unwrap_or_else(|e| serde_json::json!({ "err": e })),
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "shadow box stopped".to_string())
}

/// MATERIAL-PLATTE (stockgrid.rs): Raster vorher, G-Code, Schnittbreite wie beim Markieren im Fenster. Das Fenster
/// vergleicht das Raster danach (stock.ts); gespeichert wird weiter seins.
#[tauri::command(async)]
fn stock_mark_check(job: stockgrid::MarkJob) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || stockgrid::mark(&job))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "plate mark stopped".to_string())
}

/// FREIE STELLE AUF DER PLATTE (stockgrid.rs): Raster, Auswahl und andere Formen mit ihrem Rand. Das Fenster vergleicht
/// die Verschiebung (stock.ts); verschoben wird weiter nach seinem Ergebnis.
#[tauri::command(async)]
fn free_spot_check(job: stockgrid::SpotJob) -> serde_json::Value {
    stockgrid::spot(&job)
}

/// DOGBONES (editops.rs): dieselben Formen und Einstellungen wie im Fenster. full = die ganzen geänderten Formen (der
/// Dialog zeigt und übernimmt sie, editor/dogbone.ts); sonst je Form nur Pfade und Kennung (für Vergleiche).
#[tauri::command(async)]
fn dogbone_check(src: Vec<serde_json::Value>, o: editops::BoneOptions, full: Option<bool>) -> serde_json::Value {
    editops::add_dogbones(&src, &o, full.unwrap_or(false))
}

/// MATERIALSTÄRKE ANPASSEN (editops.rs): wie dogbone_check, dazu der Vorschlag für die gezeichnete Stärke
#[tauri::command(async)]
fn thickness_check(src: Vec<serde_json::Value>, o: editops::ThickOptions, full: Option<bool>) -> serde_json::Value {
    serde_json::json!({ "result": editops::adjust_thickness(&src, &o, full.unwrap_or(false)), "guess": editops::guess_thickness(&src) })
}

/// PFAD-WERKZEUGE (pathops.rs): Doppelte entfernen, Vereinfachen, Perforieren, Verteilen auf einer Strecke, Verbinden,
/// Auflösen, Strecken, Vektoren schließen. Das Fenster vergleicht die Antwort (editor/pathOpsRust.ts); was in die
/// Zeichnung kommt, bestimmt weiter das Fenster.
#[tauri::command(async)]
fn path_op_check(job: pathops::Job) -> serde_json::Value {
    pathops::run(&job)
}

/// PLATZIEREN (layoutops.rs): Text auf Pfad, Anordnen im Raster und im Kreis. Das Fenster vergleicht die Antwort
/// (editor/layoutOpsRust.ts); was in die Zeichnung kommt, bestimmt weiter das Fenster.
#[tauri::command(async)]
fn layout_check(job: layoutops::Job) -> serde_json::Value {
    layoutops::run(&job)
}

/// KLEINE RECHNUNGEN (calcops.rs): passt der Fräser in die Schrift, Belastung des Fräsers, Kosten eines Auftrags.
/// Das Fenster vergleicht die Antwort (calcOpsRust.ts); angezeigt wird weiter sein Ergebnis.
#[tauri::command(async)]
fn calc_check(job: calcops::Job) -> serde_json::Value {
    calcops::run(&job)
}

/// KAMERA AUSRICHTEN (cameramath.rs): Homographie aus 4 Punktpaaren, Viereck-Prüfung, Kreuze zum Brennen, Linse.
/// Das Fenster vergleicht die Antwort (camera/cameraRust.ts); gespeichert und gebrannt wird weiter sein Ergebnis.
#[tauri::command(async)]
fn camera_check(job: cameramath::Job) -> serde_json::Value {
    cameramath::run(&job)
}

/// BEARBEITEN-RECHNUNGEN (editmath.rs): Bézier-Knoten → Punkte, gleichmäßig verteilen. Das Fenster vergleicht die
/// Antwort (editor/editMathRust.ts); was in die Zeichnung kommt, bestimmt weiter das Fenster.
#[tauri::command(async)]
fn edit_math_check(job: editmath::Job) -> serde_json::Value {
    editmath::run(&job)
}

/// G-CODE-PRÜFER (gcodelint.rs): derselbe G-Code und dieselben Einstellungen wie im Fenster. Das Fenster vergleicht die
/// Meldungen (gcodeLintRust.ts); gewarnt wird weiter mit seinem Ergebnis.
#[tauri::command(async)]
fn gcode_lint_check(job: gcodelint::Job) -> serde_json::Value {
    gcodelint::run(&job)
}

/// Dasselbe mit dem G-Code als Rohtext (Einstellungen als JSON im Kopf "opts"): ein Programm mit einer halben Million
/// Zeilen als JSON-Zeichenkette über die Brücke hielt das Fenster 0,4 s an (gemessen 2.12.2026), als Rohtext kaum etwas
#[tauri::command]
async fn gcode_lint_raw(request: tauri::ipc::Request<'_>) -> Result<serde_json::Value, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("expected G-code text".into()) };
    let o: gcodelint::LintOptions = serde_json::from_slice(request.headers().get("opts").ok_or("opts missing")?.as_bytes()).map_err(|e| e.to_string())?;
    let data = data.clone();
    tauri::async_runtime::spawn_blocking(move || gcodelint::lint_gcode(&String::from_utf8_lossy(&data), &o))
        .await
        .map_err(|e| e.to_string())
}

/// BARCODES (barcode.rs): Code 128 und EAN-13. Der Dialog und die Seriennummern nehmen die Striche aus Rust (qrTool.ts).
#[tauri::command(async)]
fn barcode_check(job: barcode::Job) -> serde_json::Value {
    barcode::run(&job)
}

/// MATERIAL ERKENNEN (materialdetect.rs): rohe RGBA-Bytes (Bild mit Material, dann das leere Bett), Auftrag im Kopf
/// „job“. Das Fenster vergleicht Platte, Löcher, Ecken und Schwelle (camera/materialRust.ts); übernommen wird sein Ergebnis.
#[tauri::command]
async fn material_detect_check(request: tauri::ipc::Request<'_>) -> Result<serde_json::Value, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("expected image data".into()) };
    let job: materialdetect::Job = serde_json::from_slice(request.headers().get("job").ok_or("no job")?.as_bytes()).map_err(|e| e.to_string())?;
    let data = data.clone();
    tauri::async_runtime::spawn_blocking(move || materialdetect::run(&data, &job)).await.map_err(|e| e.to_string())
}

/// 3D-KÖRPER (body3d.rs): die Schritte des Körpers wie im Fenster. Das Fenster vergleicht Scheiben, Rauminhalt, Oberkante
/// und Fräsplan (editor/body3dRust.ts); angezeigt und gefräst wird weiter sein Ergebnis.
#[tauri::command(async)]
fn body3d_check(job: body3d::Job) -> serde_json::Value {
    body3d::run(&job)
}

/// EINGABEN UND KLEINE FORMEN (inputs.rs): Befehlszeile, getippte Maße, Stern/Langloch/Ring/Bogen, Rohteil, Bildgröße,
/// Wählrad. Das Fenster vergleicht die Antwort (inputsRust.ts); was gilt, rechnet weiter das Fenster.
#[tauri::command(async)]
fn inputs_check(job: inputs::Job) -> serde_json::Value {
    inputs::run(&job)
}

/// STÜCKE (splitpieces.rs): die Zeichnung an den Fugen teilen wie das Fenster. Das Fenster vergleicht Stücke, Formen,
/// Meldungen (splitJob.ts); erzeugt werden weiter seine Stücke.
#[tauri::command(async)]
fn split_pieces_check(job: splitpieces::Job) -> serde_json::Value {
    splitpieces::split(&job)
}

/// KÖRPER FÜR DEN 3D-DRUCK (solid.rs, earcut.rs): Gruppen von Formen bzw. die Schritte des 3D-Körpers. Das Fenster
/// vergleicht die Dreiecke (view3d/solidRust.ts); exportiert wird weiter sein Ergebnis.
#[tauri::command(async)]
fn solid_check(job: solid::Job) -> serde_json::Value {
    solid::run(&job)
}

/// EINZELLINIEN-SCHRIFT (singleline.rs): Text in offene Linien wie singleLine.ts. Das Fenster vergleicht (nur Vergleich).
#[tauri::command(async)]
fn single_line_check(p: singleline::TextParams) -> serde_json::Value {
    singleline::traced_json(&singleline::trace(&p))
}

/// SPANNPLÄTZE (places.rs): gespeicherte Liste prüfen bzw. Nullpunkt, G10-Text, Backen und Sperrgrund rechnen wie
/// places.ts. Das Fenster vergleicht (placesRust.ts); gesendet wird nur, was das Fenster schreibt.
#[tauri::command(async)]
fn places_check(job: places::Job) -> serde_json::Value {
    places::run(&job)
}

/// FUSION-360-WERKZEUGE (fusiontools.rs): dieselbe Liste lesen wie fusionTools.ts. Das Fenster vergleicht; übernommen
/// werden seine Werkzeuge.
#[tauri::command(async)]
fn fusion_tools_check(job: fusiontools::Job) -> serde_json::Value {
    fusiontools::run(&job)
}

/// grblHAL-EINSTELLUNGEN (halinfo.rs): dieselben Antwortzeilen von $EG/$ES/$ESG lesen wie grblhalInfo.ts. Das Fenster
/// vergleicht; benutzt wird, was das Fenster gelesen hat.
#[tauri::command(async)]
fn hal_info_check(job: halinfo::Job) -> serde_json::Value {
    halinfo::run(&job)
}

/// SCHNITTWERTE (cutdata.rs): Werkzeuge, Materialien, Profile prüfen, Schnittwerte vorschlagen, begrenzen und für den
/// G-Code auflösen wie toolLibrary.ts/millProfiles.ts. Das Fenster vergleicht; benutzt werden seine Werte.
#[tauri::command(async)]
fn cut_data_check(job: cutdata::Job) -> serde_json::Value {
    cutdata::run(&job)
}

/// LASER-EBENEN UND PLASMA-SCHNITTE (layercuts.rs): Listen prüfen und effectiveLayer wie laserLayers.ts/plasmaCuts.ts.
/// Das Fenster vergleicht; benutzt wird sein Ergebnis.
#[tauri::command(async)]
fn layer_cuts_check(job: layercuts::Job) -> serde_json::Value {
    layercuts::run(&job)
}

/// MATERIAL-TESTRASTER (testcard.rs, singleline.rs): Felder und Beschriftung wie testShapes in materialTest.ts. Das Fenster
/// vergleicht; eingefügt wird sein Raster.
#[tauri::command(async)]
fn material_test_check(o: testcard::MaterialTestOptions) -> serde_json::Value {
    testcard::material_test(&o)
}

/// NEU EINLESEN ANWENDEN (reimportapply.rs): den Plan ausführen wie applyPlan in reimportApply.ts, mit den Kennungen, die
/// das Fenster benutzt hat. Das Fenster vergleicht; übernommen wird sein Ergebnis.
#[tauri::command(async)]
fn reimport_apply_check(job: reimportapply::Job) -> serde_json::Value {
    reimportapply::apply_plan(&job)
}

/// LÄNGEN UND EINHEITEN (units.rs): Aufrufe [Name, Argumente …] wie in units.ts. Das Fenster vergleicht (Zoll-Felder).
#[tauri::command(async)]
fn units_check(calls: Vec<Vec<serde_json::Value>>) -> Vec<serde_json::Value> {
    calls.iter().map(|c| units::call(c)).collect()
}

/// GENERATOR NOCHMAL BEARBEITEN (genrun.rs): kennzeichnen, prüfen, übertragen und ersetzen wie genRun.ts. Das Fenster
/// vergleicht; benutzt wird sein Ergebnis.
#[tauri::command(async)]
fn gen_run_check(job: genrun::Job) -> serde_json::Value {
    genrun::run(&job)
}

/// EINRICHTEBLATT (setupsheet.rs): Bearbeitungen/Werkzeugwechsel aus dem G-Code und Lage des Nullpunkts wie setupSheet.ts.
/// Das Fenster vergleicht; das Blatt macht das Fenster.
#[tauri::command(async)]
fn setup_sheet_check(job: setupsheet::Job) -> serde_json::Value {
    setupsheet::run(&job)
}

/// HÖHENKARTE (heightmap.rs): Z an die gemessene Oberfläche anpassen wie compensate in heightMap.ts. Nur Vergleich, und erst
/// nach dem Job (heightMapRust.ts); gesendet wird, was das Fenster umgerechnet hat. Schickt nichts an die Maschine.
#[tauri::command(async)]
fn height_map_check(job: heightmap::Job) -> serde_json::Value {
    heightmap::run(&job)
}

/// JOB FORTSETZEN (jobresume.rs): Vorspann und Sprungmarken wie buildResume/resumeMarks in jobResume.ts. Nur Vergleich,
/// wenn kein Job läuft (Fortsetzen-Fenster, Laden); gestartet wird mit dem Vorspann des Fensters. Schickt nichts.
#[tauri::command(async)]
fn job_resume_check(job: jobresume::Job) -> serde_json::Value {
    jobresume::run(&job)
}

/// KAMERA-OFFSET (cameraoffset.rs): Aufrufe [Name, Argumente …] wie cameraOffset.ts (Fahrt-Plan zum Fadenkreuz, Nullpunkt,
/// Ankunft, Fadenkreuz im Bild). Nur Vergleich; gefahren wird nach dem Plan des Fensters. Schickt nichts.
#[tauri::command(async)]
fn camera_offset_check(calls: Vec<Vec<serde_json::Value>>) -> Vec<serde_json::Value> {
    calls.iter().map(|c| cameraoffset::call(c)).collect()
}

/// GAMEPAD UND GEDRÜCKT HALTEN (jogrules.rs): Aufrufe [Name, Argumente …] wie gamepadLogic.ts/holdJogLogic.ts. Nur
/// Vergleich, erst wenn nicht mehr gefahren wird (jogRulesRust.ts); gefahren wird mit den Schritten des Fensters.
#[tauri::command(async)]
fn jog_rules_check(calls: Vec<Vec<serde_json::Value>>) -> Vec<serde_json::Value> {
    calls.iter().map(|c| jogrules::call(c)).collect()
}

/// KLEINE REGELN (rules.rs): Stopp ohne Job, M3/M4-Tausch, „Auftrag hier starten“, Halt in der Simulation, Ähnliches
/// auswählen, Plasma-Zündungen. Nur Vergleich, erst nach der Handlung (ruleCheckRust.ts). Schickt nichts.
#[tauri::command(async)]
fn rules_check(calls: Vec<Vec<serde_json::Value>>) -> Vec<serde_json::Value> {
    calls.iter().map(|c| rules::call(c)).collect()
}

/// ZWIEBELHAUT (onionskin.rs): Angaben, Rolle des Schnitts, Zustellungen. Schickt nichts
#[tauri::command(async)]
fn skin_check(calls: Vec<Vec<serde_json::Value>>) -> Vec<serde_json::Value> {
    calls.iter().map(|c| onionskin::call(c)).collect()
}

/// PLATINE → FORMEN (pcbjob.rs): Rollen, Kontur, Platine, Löcher, Formen. Schickt nichts
/// PLASMA ANKÖRNEN (plasmaspot.rs): schneiden, ankörnen oder auslassen. Schickt nichts
/// PRÜFUNG NACH DEM GENERATOR (genresult.rs): Punkte säubern, dünnster Steg, über das Bett. Schickt nichts
#[tauri::command(async)]
fn gen_result_check(calls: Vec<Vec<serde_json::Value>>) -> Vec<serde_json::Value> {
    calls.iter().map(|c| genresult::call(c)).collect()
}

#[tauri::command(async)]
fn plasma_spot_check(calls: Vec<Vec<serde_json::Value>>) -> Vec<serde_json::Value> {
    calls.iter().map(|c| plasmaspot::call(c)).collect()
}

#[tauri::command(async)]
fn pcb_job_check(calls: Vec<Vec<serde_json::Value>>) -> Vec<serde_json::Value> {
    calls.iter().map(|c| pcbjob::call(c)).collect()
}

/// VERSCHACHTELN (nest.rs): die Platzsuche auf den Rastern, die das Fenster gezeichnet hat (nestRust.ts). Nur Vergleich;
/// benutzt wird, was das Fenster gefunden hat.
#[tauri::command(async)]
fn nest_check(job: nest::Job) -> serde_json::Value {
    nest::run(&job)
}

/// TEILEN FÜR LASER UND PLASMA (splitbeam.rs): Schneid-Ebenen, Werte je Form und Fingerabdruck wie splitBeam.ts.
/// Nur Vergleich (splitBeamRust.ts).
#[tauri::command(async)]
fn split_beam_check(job: splitbeam::Job) -> serde_json::Value {
    splitbeam::run(&job)
}

/// FUGEN AUSLEGEN (seamsplit.rs): das Teil (mm), die Fugen, Fräser-Ø bzw. Schnittspalt, Art und Verschiebung der Kante wie
/// beim Teilen im Fenster. Das Fenster vergleicht die Fugen und ihre Meldungen (splitJob.ts); erzeugt werden weiter seine Stücke.
#[tauri::command(async)]
fn seam_layout_check(job: seamsplit::Job) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || seamsplit::seam_layouts(&job).or_else(|e| Ok(serde_json::json!({ "err": e }))))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "seam layout stopped".to_string())?
}

/// FLÄCHENMUSTER (deco.rs): Konturen (mm) und Einstellungen wie im Fenster. Das Fenster vergleicht Linien und Punkte
/// (decoDialogs.ts); eingefügt wird weiter sein Ergebnis.
#[tauri::command(async)]
fn texture_check(loops: Vec<Vec<deco::Pt>>, o: deco::TextureOpts) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || deco::make_texture(&loops, &o).map(|t| serde_json::json!(t)).or_else(|e| Ok(serde_json::json!({ "err": e }))))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "texture stopped".to_string())?
}

/// PROFILLEISTE (deco.rs): Bahnen, Querschnitt, Fräser und Vorschübe wie im Fenster. Das Fenster vergleicht die G-Code-Zeilen
/// und Längen (decoDialogs.ts); geladen oder gespeichert wird weiter sein G-Code.
#[tauri::command(async)]
fn mould_check(job: deco::MouldJob) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || deco::mould_lines(&job))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "moulding stopped".to_string())
}

/// ERHABENE SCHRIFT MIT GRAT (deco.rs): Verschachtelung, größter Innenabstand und Tiefenplan zum Vergleich im Fenster
#[tauri::command(async)]
fn ridge_check(loops: Vec<Vec<deco::Pt>>, o: deco::RidgeOpts) -> serde_json::Value {
    deco::ridge_plan(&loops, &o)
}

/// VOGELHAUS (birdhouse.rs): dieselben Einstellungen wie im Fenster. Der Dialog zeigt (auch in 3D) und fügt ein, was Rust
/// rechnet: Platten, Größe, Problem und die Höhe des Einfluglochs (birdhouseGen.ts, dialogCalc.ts).
#[tauri::command(async)]
fn birdhouse_check(o: birdhouse::BirdhouseOptions) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || birdhouse::birdhouse(&o).or_else(|e| Ok(serde_json::json!({ "err": e }))))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "birdhouse stopped".to_string())?
}

/// PRALINEN-HALTER (candyholder.rs): Einstellungen und fertig gelesener Text. Ohne want: das Ergebnis (der Dialog zeigt
/// und fügt es ein, candyHolderGen.ts; { err } = gescheitert). Mit want (Ergebnis des Fensters): Rust rechnet selbst und
/// vergleicht; Antwort null = gleich, sonst die Stelle.
#[tauri::command(async)]
fn candy_holder_check(job: candyholder::Job, want: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || match want {
            Some(w) => candyholder::check(&job, &w),
            None => candyholder::candy_holder(&job.o, &job.text).unwrap_or_else(|e| serde_json::json!({ "err": e })),
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "candy holder stopped".to_string())
}

/// GEBURTSBUCHSTABE (birthletter.rs): dieselbe Eingabe wie layoutBirth im Fenster (Buchstabe, Seitenverhältnisse, Größen).
/// Der Dialog nimmt die Aufteilung aus Rust (birthLetterGen.ts, readInRust); die Schrift liest weiter das Fenster.
#[tauri::command(async)]
fn birth_layout_check(inp: birthletter::LayoutInput) -> serde_json::Value {
    birthletter::layout_birth(&inp)
}

/// FAMILIEN-DEKO (familydeco.rs): Einstellungen und fertig gelesene Namen. Ohne want: das Ergebnis (der Dialog zeigt und
/// fügt es ein, familyGen.ts; { err } = gescheitert). Mit want (Ergebnis des Fensters): Rust rechnet selbst und vergleicht
/// (Punkt für Punkt, sonst Teile, Ringe, Flächen und Linien); Antwort null = gleich, sonst die Stelle.
#[tauri::command(async)]
fn family_deco_check(job: familydeco::Job, want: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || match want {
            Some(w) => familydeco::check(&job, &w),
            None => familydeco::family_deco(&job.o, &job.family, &job.names).unwrap_or_else(|e| serde_json::json!({ "err": e })),
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "family decoration stopped".to_string())
}

/// FORMBOX (shapebox.rs): dieselben Einstellungen und dieselbe Form wie im Fenster. Ohne want: das Ergebnis (der Dialog
/// zeigt und fügt es ein, shapeBoxGen.ts). Mit want (Ergebnis des Fensters): Rust rechnet selbst und vergleicht (Platten,
/// Wände, Maße, Meldungen; locker, wo Sinus/Kosinus die Wandlinie verschieben); Antwort null = gleich, sonst die Stelle.
#[tauri::command(async)]
fn shape_box_check(job: shapebox::Job, want: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || match want {
            Some(w) => shapebox::check(&job, &w),
            None => shapebox::shape_box(&job.o),
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "shape box stopped".to_string())
}

/// FORMEN KOMBINIEREN / ZERSCHNEIDEN (shapeops.rs): Auswahl und Art aus dem Editor. Das Fenster vergleicht, was entsteht
/// (commands.ts); übernommen wird weiter sein Ergebnis.
#[tauri::command(async)]
fn shape_ops_check(job: shapeops::Job) -> Result<serde_json::Value, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || shapeops::run(&job).or_else(|e| Ok(serde_json::json!({ "err": e }))))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "shape ops stopped".to_string())?
}

/// POLYGONE VERKNÜPFEN (polyclip.rs): eine Stichprobe der Aufrufe von polygon-clipping als Rohdaten (polyClipRust.ts).
/// Das Fenster vergleicht mit dem Ergebnis der Bibliothek (polyClipCheck.ts); die Generatoren rechnen weiter im Fenster.
#[tauri::command]
async fn polyclip_check(request: tauri::ipc::Request<'_>) -> Result<serde_json::Value, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the shapes as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || {
        // eigener Faden mit großem Stapel: die Suche nach dem umschließenden Ring geht wie in JavaScript in die Tiefe
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(move || polyclip::run_body(&body))
            .map_err(|e| e.to_string())?
            .join()
            .map_err(|_| "polyclip stopped".to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}

/// MATERIALABTRAG LIVE (simcarve.rs): das gelesene Programm als Rohdaten (simCarveRust.ts). Das Fenster vergleicht die
/// Zusammenfassung mit simCarve.ts (simulation.ts), wenn es von vorn bis zum Ende durchgerechnet hat.
#[tauri::command]
async fn live_carve_check(request: tauri::ipc::Request<'_>) -> Result<serde_json::Value, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the program as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (head, p) = simcarve::split_body(&body)?;
        Ok(simcarve::run(&head, p))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// SIMULATION AUS RUST (simcarve.rs): Sitzung öffnen – das Programm als Rohdaten wie bei live_carve_check. Danach rechnet
/// der Materialabtrag in Rust; das Fenster holt je Bild einen Schritt (live_carve_step) und zeichnet nur noch
#[tauri::command]
async fn live_carve_open(request: tauri::ipc::Request<'_>) -> Result<serde_json::Value, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("expected the program as raw data".into()) };
    let body = body.clone();
    tauri::async_runtime::spawn_blocking(move || simcarve::session_open(&body)).await.map_err(|e| e.to_string())?
}

/// Einen Schritt der Simulation rechnen (höchstens ms Millisekunden); Antwort: Kopf und die geänderten Zeilen (Rohdaten)
#[tauri::command]
async fn live_carve_step(id: u32, i: f64, u: f64, ms: f64) -> Result<tauri::ipc::Response, String> {
    let out = tauri::async_runtime::spawn_blocking(move || simcarve::session_step(id, i, u, ms)).await.map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(out))
}

#[tauri::command]
fn live_carve_close(id: u32) {
    simcarve::session_close(id);
}

/// DREHBANK (lathe.rs): Bahnen und G-Code aus dem Auftrag des Fensters (latheRust.ts). Das Fenster vergleicht die Antwort
/// mit dem Ergebnis aus turn.ts (checkPost in camPost.ts).
#[tauri::command(async)]
fn lathe_generate(job: lathe::Job) -> Result<lathe::Output, String> {
    let start = std::time::Instant::now();
    let out = lathe::generate(&job)?;
    if cfg!(debug_assertions) {
        eprintln!("lathe: {} run(s), {} lines, {} message(s) ({:.1} ms)", out.runs, out.gcode.as_ref().map_or(0, |g| g.split('\n').count()), out.issues.len(), start.elapsed().as_secs_f64() * 1000.0);
    }
    Ok(out)
}

/// FRÄS-G-CODE NUR AUS RUST („nur Rust“, Schritt 3): rechnet den Auftrag (millJob in camJob.ts) ohne Vergleich. Antwort:
/// G-Code, Hinweise (Schlüssel + Werte), Gewinde, Werkzeug je Abschnitt. Fehler = Rust kann den Auftrag nicht → das
/// Fenster rechnet selbst (gcodeRust.ts, innerInRust in cam.ts).
#[tauri::command(async)]
fn millgcode_make(job: millgcode::Job) -> Result<serde_json::Value, String> {
    let start = std::time::Instant::now();
    let full = millgcode::generate_full(&job)?;
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    if cfg!(debug_assertions) {
        eprintln!("millgcode: G-code from Rust only, {} shapes, {} lines, {} warning(s) ({ms:.1} ms)", job.shapes.len(), full.gcode.split('\n').count(), full.warnings.len());
    }
    Ok(serde_json::json!({ "gcode": full.gcode, "warnings": full.warnings, "threads": full.threads, "sectionTools": full.section_tools, "ms": ms }))
}

// ---- 3D-Fräsen (cam3d.rs) ----

/// zuletzt übergebenes 3D-Modell (Dreiecke in den Maßen der Datei)
static CAM3D_MODEL: Mutex<Option<Arc<Vec<cam3d::Tri>>>> = Mutex::new(None);
/// Abbruch-Schalter für die 3D-Berechnung
static CAM3D_CANCEL: AtomicBool = AtomicBool::new(false);

/// 3D-Fräsen: Modell als STL-Bytes (binär oder Text) übernehmen. Antwort: Anzahl Dreiecke
#[tauri::command]
async fn cam3d_load(request: tauri::ipc::Request<'_>) -> Result<usize, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else { return Err("expected STL bytes".into()) };
    let data = data.clone();
    let tris = tauri::async_runtime::spawn_blocking(move || cam3d::parse_stl(&data)).await.map_err(|e| e.to_string())??;
    let n = tris.len();
    *CAM3D_MODEL.lock().unwrap() = Some(Arc::new(tris));
    Ok(n)
}

/// 3D-Fräsen: Schrupp- und Schlicht-Bahnen rechnen (Fortschritt: Ereignis "cam3d-progress").
/// Antwort: Bahnen als Bytes (Aufbau siehe cam3d::encode)
#[tauri::command]
async fn cam3d_compute(app: AppHandle, job: cam3d::Job) -> Result<tauri::ipc::Response, String> {
    let tris = CAM3D_MODEL.lock().unwrap().clone().ok_or("no model loaded")?;
    CAM3D_CANCEL.store(false, Ordering::SeqCst);
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let last = Mutex::new(-1.0f64);
        let prog = |f: f64, stage: &str| {
            let mut l = last.lock().unwrap();
            // höchstens alle 1 % melden
            if f - *l >= 0.01 || f >= 1.0 {
                *l = f;
                let _ = app.emit("cam3d-progress", serde_json::json!({ "p": f, "stage": stage }));
            }
        };
        cam3d::compute(&tris, &job, &CAM3D_CANCEL, &prog).map(|p| cam3d::encode(&p))
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Drehachse rundum: Höhenfeld (Radius der Fräserspitze je Winkel und X-Stelle) als f32-Bytes
#[tauri::command]
async fn cam3d_rotary(app: AppHandle, job: cam3d::RotaryJob) -> Result<tauri::ipc::Response, String> {
    let tris = CAM3D_MODEL.lock().unwrap().clone().ok_or("no model loaded")?;
    CAM3D_CANCEL.store(false, Ordering::SeqCst);
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let last = Mutex::new(-1.0f64);
        let prog = |f: f64, stage: &str| {
            let mut l = last.lock().unwrap();
            if f - *l >= 0.01 || f >= 1.0 {
                *l = f;
                let _ = app.emit("cam3d-progress", serde_json::json!({ "p": f, "stage": stage }));
            }
        };
        cam3d::rotary_field(&tris, &job, &CAM3D_CANCEL, &prog).map(|v| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>())
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
fn cam3d_cancel() {
    CAM3D_CANCEL.store(true, Ordering::SeqCst);
}

#[tauri::command]
async fn flash_cancel() {
    FLASH_CANCEL.store(true, Ordering::SeqCst);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            // Werkstatt: Ergebnisse als Ereignis an die Oberfläche (Konsole) – ohne Adressen/Passwörter
            let handle = app.handle().clone();
            workshop::init(Arc::new(move |d: &workshop::Device, on: bool, why: &str, err: Option<String>| {
                let _ = handle.emit("workshop-action", serde_json::json!({ "id": d.id, "name": d.name, "on": on, "why": why, "error": err }));
            }));
            // macOS: "Beenden" (Cmd+Q) schließt sonst sofort, ohne die Oberfläche zu fragen.
            // Darum eigener Menüpunkt: er schließt das Fenster -> Frage "Speichern?" wie beim roten Knopf
            #[cfg(target_os = "macos")]
            {
                use tauri::menu::{Menu, MenuItem, MenuItemKind};
                let menu = Menu::default(app.handle())?;
                if let Some(MenuItemKind::Submenu(sub)) = menu.items()?.into_iter().next() {
                    if let Some(quit) = sub.items()?.pop() { sub.remove(&quit)?; } // Standard-"Beenden" ist der letzte Punkt
                    sub.append(&MenuItem::with_id(app.handle(), "app-quit", "Quit CNC Craft", true, Some("CmdOrCtrl+Q"))?)?;
                }
                app.set_menu(menu)?;
                app.on_menu_event(|app, ev| {
                    if ev.id() == "app-quit" {
                        match app.get_webview_window("main") { Some(w) => { let _ = w.close(); } None => app.exit(0) }
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            gcodesim_parse,
            carvesim_run,
            carvesim_cancel,
            imgraster_run,
            millgcode_make,
            dev_log,
            gcode_finish,
            laser_generate,
            plasma_generate,
            plotter_generate,
            plotter_send,
            plotter_send_stop,
            plotter_usb_list,
            import_plt,
            import_dxf,
            import_svg,
            import_pdf,
            trace_open,
            trace_run,
            trace_close,
            import_stl,
            import_mesh,
            import_mesh_data,
            plan_check,
            pcb_isolate,
            pcb_parse,
            post_process,
            soft_limits,
            qr_encode,
            vector_export,
            long_board,
            magazine_clean,
            magazine_check,
            magazine_forget,
            magazine_start,
            two_sided,
            two_sided_clean,
            sketch_solve,
            sketch_freedom,
            offset_open,
            trim_check,
            gen_check,
            photo_check,
            relief_check,
            box_check,
            test_card,
            snap_check,
            rotary3d_check,
            rotary_sim_check,
            shape_check,
            link_check,
            reimport_check,
            lathe_sim_check,
            live_carve_check,
            live_carve_open,
            live_carve_step,
            live_carve_close,
            polyclip_check,
            gear_check,
            joint_check,
            shelf_check,
            divider_check,
            stencil_check,
            ornament_check,
            slot_ornament_check,
            letter_topper_check,
            small_parts_check,
            puzzle_check,
            word_tiles_check,
            fold_box_check,
            shadow_box_check,
            shape_ops_check,
            relief_build,
            rotary3d_run,
            shape_box_check,
            family_deco_check,
            birth_layout_check,
            candy_holder_check,
            birdhouse_check,
            texture_check,
            ridge_check,
            mould_check,
            seam_layout_check,
            dogbone_check,
            thickness_check,
            path_op_check,
            layout_check,
            calc_check,
            camera_check,
            edit_math_check,
            gcode_lint_check,
            gcode_lint_raw,
            barcode_check,
            material_detect_check,
            import_stl_features,
            body3d_check,
            inputs_check,
            split_pieces_check,
            solid_check,
            single_line_check,
            places_check,
            skin_check,
            pcb_job_check,
            plasma_spot_check,
            gen_result_check,
            fusion_tools_check,
            hal_info_check,
            cut_data_check,
            layer_cuts_check,
            material_test_check,
            reimport_apply_check,
            units_check,
            gen_run_check,
            setup_sheet_check,
            height_map_check,
            job_resume_check,
            camera_offset_check,
            jog_rules_check,
            rules_check,
            nest_check,
            split_beam_check,
            stock_mark_check,
            free_spot_check,
            lathe_generate,
            gamepad_read,
            list_ports,
            port_scan,
            port_scan_cancel,
            keep_awake,
            machine_connect,
            marlin_connect,
            k40_count,
            k40_connect,
            k40_set_options,
            ruida_connect,
            ruida_set_options,
            ruida_export,
            machine_disconnect,
            machine_select,
            machine_stop_all,
            machine_is_connected,
            machine_send,
            machine_realtime,
            machine_job_start,
            machine_check_start,
            card_upload,
            card_run,
            machine_job_patch,
            machine_job_pause,
            machine_job_resume,
            machine_job_stop,
            flash_firmware,
            bundled_firmware,
            elf_inspect,
            flash_cancel,
            fw_zip_inspect,
            flash_zip,
            app_info,
            settings_store_read,
            settings_store_write,
            recovery_write,
            recovery_read,
            recovery_clear,
            recent_list,
            recent_add,
            recent_open,
            recent_remove,
            libsync_sync,
            libsync_backup,
            net_scan,
            camera_snapshot,
            system_fonts,
            system_font_data,
            user_fonts,
            user_font_add,
            user_font_data,
            user_font_remove,
            esp_web_command,
            cam3d_load,
            cam3d_compute,
            cam3d_rotary,
            cam3d_cancel,
            workshop_set_devices,
            workshop_test,
            remote_start,
            remote_stop,
            remote_info,
            watch_state,
            watch_choose,
            watch_clear,
            watch_read,
            gcode_expand_cycles,
            vfdcmd::vfd_profiles,
            vfdcmd::vfd_connect,
            vfdcmd::vfd_disconnect,
            vfdcmd::vfd_set_speed,
            vfdcmd::vfd_set_direction,
            vfdcmd::vfd_status,
            update::update_install,
            update::update_restart
        ])
        // Fenster wird geschlossen: laufenden Job vorher sicher anhalten (Laser/Spindel aus).
        // Erst bei "Destroyed": "CloseRequested" kommt auch, wenn man bei "Speichern?" Abbrechen wählt
        .on_window_event(|_window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                close_all();
                vfdcmd::stop_blocking(); // Spindel am Umrichter (Modbus) ebenfalls anhalten
            }
        })
        .build(tauri::generate_context!())
        .expect("error while running CNC Craft")
        // Programm endet auf anderem Weg (z. B. Abmelden am Rechner): trotzdem sicher anhalten
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                close_all();
                vfdcmd::stop_blocking();
            }
        });
}

#[cfg(test)]
mod multi_tests {
    use super::{rd_path_ok, slot_id, tcp_addrs};

    #[test]
    fn rd_export_only_writes_rd_or_new_files() {
        let dir = std::env::temp_dir();
        assert!(rd_path_ok(&dir.join("job.rd")));
        assert!(rd_path_ok(&dir.join("job.RD")));
        assert!(!rd_path_ok(&dir.join("job.plist")));
        assert!(!rd_path_ok(&dir.join(".zshrc")));
        assert!(rd_path_ok(&dir.join("cnc-craft-new-file-without-ending-4711")));
        // vorhandene Datei ohne Endung: nie überschreiben
        let existing = dir.join("cnc-craft-existing-4711");
        std::fs::write(&existing, b"x").unwrap();
        assert!(!rd_path_ok(&existing));
        let _ = std::fs::remove_file(&existing);
    }

    #[test]
    fn tcp_addrs_only_for_network_targets() {
        let a = tcp_addrs("tcp://127.0.0.1:8080");
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].port(), 8080);
        assert!(tcp_addrs("/dev/cu.usbserial-110").is_empty());
        assert!(tcp_addrs("k40:0").is_empty());
    }

    #[test]
    fn slot_id_accepts_simple_ids() {
        assert_eq!(slot_id(Some("m2".into())), "m2");
        assert_eq!(slot_id(Some("laser_1-a".into())), "laser_1-a");
    }

    #[test]
    fn slot_id_falls_back_for_bad_ids() {
        assert_eq!(slot_id(None), "m1");
        assert_eq!(slot_id(Some("".into())), "m1");
        assert_eq!(slot_id(Some("<script>".into())), "m1");
        assert_eq!(slot_id(Some("x".repeat(40))), "m1");
    }
}
