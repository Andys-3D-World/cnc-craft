//! SUCHEN IM VERBINDEN-BEREICH: 📡 Netzwerk-Suche (netscan.rs der App) und USB-Suche (portscan.rs der App), beide im
//! eigenen Faden. Was die App drumherum tut, steht hier ohne Fenster (src-ui/connw.rs: hints, remember_found,
//! Neu-Suche nach einer nicht erreichbaren Adresse; lib.rs: port_scan).
//!
//! Sicherheit: die USB-Suche schickt nur `?` an freie Ports, überspringt den verbundenen Port und den Port, an den ein
//! Plotter gerade schneidet, und hört auf, sobald ein Job läuft (lib.rs: any_job_running). Die Netzwerk-Suche klopft
//! an verbundenen Netzwerk-Maschinen nicht an (ESP32-Boards würden sonst trennen). Starten oder fahren tut keine.
use crate::netscan;
use crate::portscan;
use crate::serial;
use crate::wifiplan::is_default_host;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

/// Gerät aus der Netzwerk-Suche (NetDevice der App)
#[derive(Clone, Debug, PartialEq)]
pub struct NetDev {
    pub ip: String,
    pub port: u16,
    pub kind: String,
    pub firmware: String,
    pub name: String,
    pub host: String,
}

impl NetDev {
    pub fn addr(&self) -> String {
        format!("{}:{}", self.ip, self.port)
    }

    pub fn to_json(&self) -> Value {
        json!({ "ip": self.ip, "port": self.port, "kind": self.kind, "firmware": self.firmware, "name": self.name, "host": self.host })
    }

    pub fn from_json(v: &Value) -> Option<NetDev> {
        let s = |k: &str| v[k].as_str().unwrap_or("").chars().take(200).collect::<String>();
        Some(NetDev { ip: v["ip"].as_str()?.chars().take(64).collect(), port: v["port"].as_u64()?.min(65535) as u16, kind: s("kind"), firmware: s("firmware"), name: s("name"), host: s("host") })
    }
}

/// Ergebnis der Netzwerk-Suche: eigene Adresse und Geräte
pub type NetResult = (String, Vec<NetDev>);

/// Suche im eigenen Faden (net_scan in lib.rs). `busy` = verbundene Netzwerk-Ziele ("tcp://host:port")
pub fn start_net(hints: Vec<String>, busy: Vec<String>) -> Receiver<NetResult> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let addrs: Vec<SocketAddr> = busy.iter().flat_map(|t| tcp_addrs(t)).collect();
        let (own, found) = netscan::scan_network(&hints, &addrs);
        let devs = found.into_iter().map(|f| NetDev { ip: f.ip, port: f.port, kind: f.kind, firmware: f.firmware, name: f.name, host: f.host }).collect();
        let _ = tx.send((own.map(|ip| ip.to_string()).unwrap_or_default(), devs));
    });
    rx
}

/// "tcp://host:port" → Adressen (tcp_addrs in lib.rs)
pub fn tcp_addrs(target: &str) -> Vec<SocketAddr> {
    use std::net::ToSocketAddrs;
    match target.strip_prefix("tcp://") {
        Some(hp) => hp.to_socket_addrs().map(|i| i.collect()).unwrap_or_default(),
        None => Vec::new(),
    }
}

/// Adressen, die die Suche zuerst und gründlich prüft (hints in connw.rs): Feld, zuletzt benutzt, zuletzt gefunden –
/// getrimmt, ohne leere und doppelte
pub fn hints(field: &str, last: &str, known: &[NetDev]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let all = [field.to_string(), last.to_string()].into_iter().chain(known.iter().map(NetDev::addr));
    for h in all.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        if !out.contains(&h) {
            out.push(h);
        }
    }
    out
}

pub fn grbl_of(devs: &[NetDev]) -> Vec<NetDev> {
    devs.iter().filter(|d| d.kind == "grbl").cloned().collect()
}

/// Ruida-Steuerungen unter den Funden
pub fn ruida_of(devs: &[NetDev]) -> Vec<&NetDev> {
    devs.iter().filter(|d| d.kind == "ruida").collect()
}

/// Spricht der Fund das Protokoll der gewählten Maschine?
pub fn fits(d: &NetDev, proto: &str) -> bool {
    (d.kind == "ruida") == (proto == "ruida")
}

/// Neue GRBL-Funde vorne, alte (diesmal nicht da) dahinter, höchstens 8 (remember_found in connw.rs). None = nichts
/// Neues (die Liste bleibt, wie sie ist)
pub fn remember_found(devs: &[NetDev], known: &[NetDev]) -> Option<Vec<NetDev>> {
    let grbl = grbl_of(devs);
    if grbl.is_empty() {
        return None;
    }
    let mut merged = grbl.clone();
    for o in known {
        if !grbl.iter().any(|n| n.ip == o.ip && n.port == o.port) {
            merged.push(o.clone());
        }
    }
    merged.truncate(8);
    Some(merged)
}

/// Nach einer nicht erreichbaren Netzwerk-Adresse (connect_click in connw.rs): welche Maschine ist es jetzt?
/// Ok = diese Adresse nehmen, Err = Text-Schlüssel (net.autoNone, net.autoMany)
pub fn auto_pick(devs: &[NetDev], old_addr: &str, known: &[NetDev]) -> Result<NetDev, &'static str> {
    let grbl: Vec<NetDev> = grbl_of(devs).into_iter().filter(|d| d.addr() != old_addr).collect();
    let before = known.iter().find(|d| d.addr() == old_addr || d.ip == old_addr);
    // hat die Maschine einen eigenen Namen, zählt NUR der
    let named = before.map(|b| b.host.as_str()).filter(|h| !h.is_empty() && !is_default_host(h)).unwrap_or("");
    let same: Vec<&NetDev> = if !named.is_empty() {
        grbl.iter().filter(|d| d.host == named).collect()
    } else if let Some(b) = before {
        grbl.iter().filter(|d| (!d.firmware.is_empty() && d.firmware == b.firmware) || (!d.name.is_empty() && d.name == b.name)).collect()
    } else {
        vec![]
    };
    if same.len() == 1 {
        Ok(same[0].clone())
    } else if named.is_empty() && grbl.len() == 1 {
        Ok(grbl[0].clone())
    } else if grbl.is_empty() {
        Err("net.autoNone")
    } else {
        Err("net.autoMany")
    }
}

/// Netz der eigenen Adresse für die Überschrift (192.168.1.23 → 192.168.1.x), wie net_find in src-wasm/connlist.rs
pub fn own_net(own: &str) -> String {
    match own.rfind('.') {
        Some(i) if i + 1 < own.len() && own[i + 1..].bytes().all(|b| b.is_ascii_digit()) => format!("{}.x", &own[..i]),
        _ => own.to_string(),
    }
}

/// Beschriftung eines Funds (net_find in connlist.rs): Firmware · Name · Standard-Name, sonst die Art (Text-Schlüssel)
pub fn dev_label(d: &NetDev) -> Result<String, &'static str> {
    let std_host = if !d.host.is_empty() && is_default_host(&d.host) { d.host.as_str() } else { "" };
    let parts: Vec<&str> = [d.firmware.as_str(), d.name.as_str(), std_host].into_iter().filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        Err(match d.kind.as_str() {
            "grbl" => "net.grblUnknown",
            "ruida" => "net.ruida",
            "connected" => "net.connectedShort",
            _ => "net.openPort",
        })
    } else {
        Ok(parts.join(" · "))
    }
}

/// Zusatz zum Port (Telnet, MKS, xTool)
pub fn port_hint(port: u16) -> &'static str {
    match port {
        23 => "Telnet",
        8080 => "MKS",
        8780 => "xTool",
        _ => "",
    }
}

// ------------------------------------------------------------------ USB-Suche

/// Was die USB-Suche meldet (Ereignisse port-scan / port-scan-found und das Ergebnis von port_scan)
#[derive(Clone, Debug, PartialEq)]
pub enum UsbEv {
    /// dieser Port wird geprüft (i ab 0) oder übersprungen
    Trying { port: String, i: usize, n: usize, skipped: bool },
    Found(portscan::Found),
    /// fertig: alle Funde oder ein Grund ("job-running")
    Done(Result<Vec<portscan::Found>, String>),
}

pub struct UsbScan {
    pub rx: Receiver<UsbEv>,
    pub cancel: Arc<AtomicBool>,
}

/// Wo und wie oft gefragt wird – im Programm der echte Port, im Test ein Schein-Board
pub trait Prober: Send + 'static {
    fn ports(&self) -> Vec<String>;
    /// Port öffnen und fragen (None = nicht zu öffnen → nächster Port; Some(None) = keine GRBL-Antwort)
    fn probe(&mut self, port: &str, baud: u32, first: bool, cancel: &AtomicBool) -> Option<Option<String>>;
}

/// Die echten seriellen Ports (port_scan in lib.rs: DTR/RTS aus, erste Baudrate 3 s, sonst 2 s, alle 400 ms ein `?`)
pub struct RealPorts;

impl Prober for RealPorts {
    fn ports(&self) -> Vec<String> {
        serial::list_ports().into_iter().map(|p| p.name).collect()
    }
    fn probe(&mut self, port: &str, baud: u32, first: bool, cancel: &AtomicBool) -> Option<Option<String>> {
        let mut p = serialport::new(port, baud).timeout(Duration::from_millis(50)).open().ok()?;
        let _ = p.write_data_terminal_ready(false);
        let _ = p.write_request_to_send(false);
        let window = Duration::from_millis(if first { 3000 } else { 2000 });
        Some(portscan::probe(&mut p, window, Duration::from_millis(400), cancel))
    }
}

/// USB-Suche im eigenen Faden. `taken` = Ports, die nicht angefasst werden (verbunden, Plotter);
/// `job` = läuft irgendwo ein Job? (wird vor jeder Baudrate gefragt)
pub fn start_usb(mut pr: impl Prober, bauds: Vec<u32>, taken: Vec<String>, job: Arc<AtomicBool>) -> UsbScan {
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    std::thread::spawn(move || {
        let res = (|| {
            let mut found = Vec::new();
            let ports = pr.ports();
            let n = ports.len();
            for (i, p) in ports.into_iter().enumerate() {
                if c2.load(Ordering::SeqCst) {
                    break;
                }
                let skip = taken.contains(&p) || crate::plotsend::busy_port().as_deref() == Some(p.as_str());
                let _ = tx.send(UsbEv::Trying { port: p.clone(), i, n, skipped: skip });
                if skip {
                    continue;
                }
                for (k, &baud) in bauds.iter().enumerate() {
                    if c2.load(Ordering::SeqCst) {
                        break;
                    }
                    if job.load(Ordering::SeqCst) {
                        return Err("job-running".to_string());
                    }
                    let Some(hit) = pr.probe(&p, baud, k == 0, &c2) else { break };
                    if let Some(firmware) = hit {
                        let f = portscan::Found { port: p.clone(), baud, firmware };
                        let _ = tx.send(UsbEv::Found(f.clone()));
                        found.push(f);
                        break;
                    }
                }
            }
            Ok(found)
        })();
        let _ = tx.send(UsbEv::Done(res));
    });
    UsbScan { rx, cancel }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(ip: &str, port: u16, kind: &str, fw: &str, name: &str, host: &str) -> NetDev {
        NetDev { ip: ip.into(), port, kind: kind.into(), firmware: fw.into(), name: name.into(), host: host.into() }
    }

    #[test]
    fn hints_and_memory_like_the_app() {
        let known = vec![dev("192.168.1.5", 23, "grbl", "FluidNC", "", ""), dev("192.168.1.9", 8080, "grbl", "", "", "")];
        assert_eq!(hints(" 192.168.1.5:23 ", "", &known), vec!["192.168.1.5:23", "192.168.1.9:8080"]);
        assert_eq!(hints("", "10.0.0.2", &[]), vec!["10.0.0.2"]);
        // neue Funde vorne, „open“ zählt nicht, höchstens 8
        let now = vec![dev("192.168.1.9", 8080, "grbl", "Grbl 1.1h", "MKS", ""), dev("192.168.1.7", 80, "open", "", "", "")];
        let m = remember_found(&now, &known).unwrap();
        assert_eq!(m.iter().map(NetDev::addr).collect::<Vec<_>>(), vec!["192.168.1.9:8080", "192.168.1.5:23"]);
        assert_eq!(remember_found(&[dev("1.1.1.1", 80, "open", "", "", "")], &known), None);
        let many: Vec<NetDev> = (0..12).map(|i| dev(&format!("10.0.0.{i}"), 23, "grbl", "", "", "")).collect();
        assert_eq!(remember_found(&many, &known).unwrap().len(), 8);
        assert_eq!(NetDev::from_json(&now[0].to_json()), Some(now[0].clone()));
    }

    #[test]
    fn auto_pick_like_the_app() {
        let old = "192.168.1.5:23";
        let known = vec![dev("192.168.1.5", 23, "grbl", "FluidNC v3.9", "", "laser-garage")];
        // eigener Name: nur der zählt
        let devs = vec![dev("192.168.1.8", 23, "grbl", "FluidNC v3.9", "", "fraese"), dev("192.168.1.12", 23, "grbl", "", "", "laser-garage")];
        assert_eq!(auto_pick(&devs, old, &known).unwrap().ip, "192.168.1.12");
        assert_eq!(auto_pick(&devs[..1], old, &known), Err("net.autoMany"));
        // Standard-Name: gleiche Firmware genügt, sonst eine einzige Maschine
        let known2 = vec![dev("192.168.1.5", 23, "grbl", "Grbl 1.1h", "MKS DLC32", "mks_grbl")];
        let d2 = vec![dev("192.168.1.30", 8080, "grbl", "", "MKS DLC32", ""), dev("192.168.1.31", 23, "grbl", "FluidNC", "", "")];
        assert_eq!(auto_pick(&d2, old, &known2).unwrap().ip, "192.168.1.30");
        assert_eq!(auto_pick(&d2[1..], old, &[]).unwrap().ip, "192.168.1.31");
        assert_eq!(auto_pick(&d2, old, &[]), Err("net.autoMany"));
        assert_eq!(auto_pick(&[dev("192.168.1.5", 23, "grbl", "", "", "")], old, &[]), Err("net.autoNone"));
        assert_eq!(own_net("192.168.1.23"), "192.168.1.x");
        assert_eq!(dev_label(&dev("1.2.3.4", 23, "grbl", "", "", "")), Err("net.grblUnknown"));
        assert_eq!(dev_label(&dev("1.2.3.4", 23, "grbl", "Grbl 1.1h", "MKS DLC32", "mks_grbl")).unwrap(), "Grbl 1.1h · MKS DLC32 · mks_grbl");
        assert_eq!(dev_label(&dev("1.2.3.4", 23, "grbl", "FluidNC", "", "garage")).unwrap(), "FluidNC");
    }

    #[test]
    fn ruida_finds_are_kept_apart_from_grbl() {
        let devs = vec![dev("192.168.1.5", 23, "grbl", "", "", ""), dev("192.168.1.100", 50200, "ruida", "", "", "")];
        assert_eq!(ruida_of(&devs).iter().map(|d| d.ip.as_str()).collect::<Vec<_>>(), ["192.168.1.100"]);
        assert_eq!(grbl_of(&devs).len(), 1);
        // eine Ruida wird nie als GRBL-Adresse gemerkt oder von der Neu-Suche genommen
        assert_eq!(remember_found(&devs[1..], &[]), None);
        assert_eq!(auto_pick(&devs[1..], "192.168.1.9:23", &[]), Err("net.autoNone"));
        assert!(fits(&devs[0], "grbl") && fits(&devs[1], "ruida"));
        assert!(!fits(&devs[0], "ruida") && !fits(&devs[1], "grbl"));
        assert_eq!(dev_label(&devs[1]), Err("net.ruida"));
        for (l, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(l);
            for k in ["net.ruida", "net.isGrbl", "net.isRuida", "usb.ruidaFound", "usb.ruidaNone", "m.ruidaOther"] {
                assert!(tx.has(k), "{l}: {k}");
            }
        }
    }

    /// Schein-Ports: was wo antwortet und was gefragt wurde
    struct Fake {
        list: Vec<String>,
        grbl_at: (String, u32),
        asked: Arc<std::sync::Mutex<Vec<(String, u32)>>>,
    }
    impl Prober for Fake {
        fn ports(&self) -> Vec<String> {
            self.list.clone()
        }
        fn probe(&mut self, port: &str, baud: u32, _first: bool, _c: &AtomicBool) -> Option<Option<String>> {
            self.asked.lock().unwrap().push((port.into(), baud));
            if port == "/dev/gone" {
                return None;
            }
            Some(((port.to_string(), baud) == self.grbl_at).then(|| "GRBL".to_string()))
        }
    }

    fn run(scan: UsbScan) -> Vec<UsbEv> {
        let mut out = vec![];
        while let Ok(e) = scan.rx.recv_timeout(Duration::from_secs(5)) {
            let done = matches!(e, UsbEv::Done(_));
            out.push(e);
            if done {
                break;
            }
        }
        out
    }

    #[test]
    fn usb_scan_skips_the_connected_port_and_stops_for_a_job() {
        let asked = Arc::new(std::sync::Mutex::new(vec![]));
        let fake = Fake { list: vec!["/dev/a".into(), "/dev/busy".into(), "/dev/gone".into(), "/dev/b".into()], grbl_at: ("/dev/b".into(), 57600), asked: asked.clone() };
        let ev = run(start_usb(fake, vec![115200, 57600], vec!["/dev/busy".into()], Arc::new(AtomicBool::new(false))));
        let hit = portscan::Found { port: "/dev/b".into(), baud: 57600, firmware: "GRBL".into() };
        assert_eq!(ev.last(), Some(&UsbEv::Done(Ok(vec![hit.clone()]))));
        assert!(ev.contains(&UsbEv::Trying { port: "/dev/busy".into(), i: 1, n: 4, skipped: true }));
        // der verbundene Port wird nie gefragt; ein Port, der nicht aufgeht, nur einmal; nach dem Fund keine Baudrate mehr
        let a = asked.lock().unwrap().clone();
        assert_eq!(a, vec![("/dev/a".into(), 115200), ("/dev/a".into(), 57600), ("/dev/gone".into(), 115200), ("/dev/b".into(), 115200), ("/dev/b".into(), 57600)]);
        // ein Job läuft: sofort Schluss, nichts gefragt
        let asked2 = Arc::new(std::sync::Mutex::new(vec![]));
        let fake = Fake { list: vec!["/dev/a".into()], grbl_at: ("x".into(), 0), asked: asked2.clone() };
        let ev = run(start_usb(fake, vec![115200], vec![], Arc::new(AtomicBool::new(true))));
        assert_eq!(ev.last(), Some(&UsbEv::Done(Err("job-running".into()))));
        assert!(asked2.lock().unwrap().is_empty());
    }
}
