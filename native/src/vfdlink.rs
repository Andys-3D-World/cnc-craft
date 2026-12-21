//! FREQUENZUMRICHTER IM PROBESTÜCK – die Verbindung. Die Arbeit macht vfd.rs der App (hier mit #[path] eingebunden,
//! dieselben Funktionen, die dort die Tauri-Befehle vfd_connect/…/vfd_status rufen). Wie in Tauri laufen sie auf tokio:
//! ein eigener Faden mit einer kleinen Laufzeit; jeder Befehl ist eine eigene Aufgabe (wie jedes invoke der App), die
//! Antwort kommt über einen Kanal zurück und weckt das Fenster.
//!
//! Sicherheit (.claude/skills/machine-safety, nichts an einem echten Umrichter ausprobiert): Stopp geht immer sofort als
//! eigene Aufgabe hinaus, Trennen schickt vorher Stopp (vfd::disconnect), beim Schließen des Programms ebenfalls
//! (`stop_on_exit`, höchstens 2 s). Von selbst startet nichts: vorwärts/rückwärts gehen nur auf Knopfdruck.
use crate::vfd::{self, VfdProfile, VfdStatus};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;
use std::time::Duration;

/// was an den Umrichter geht
pub enum Cmd {
    Connect { target: String, baud: u32, parity: String, unit: u8, profile: String, custom: Option<VfdProfile>, max_rpm: f64, max_hz: f64 },
    Disconnect,
    Speed(f64),
    /// "fwd", "rev" oder "stop"
    Dir(&'static str),
    Status,
}

/// Antwort (wie das Ergebnis von invoke: Wert oder Fehlertext)
#[derive(Debug)]
pub enum Reply {
    Connected(Result<VfdStatus, String>),
    Disconnected,
    Speed(f64, Result<(), String>),
    Dir(&'static str, Result<(), String>),
    Status(Result<VfdStatus, String>),
}

type Job = (Cmd, Sender<Reply>, Box<dyn Fn() + Send>);

/// Faden mit der Laufzeit (einmal je Programm)
fn worker() -> &'static tokio::sync::mpsc::UnboundedSender<Job> {
    static W: OnceLock<tokio::sync::mpsc::UnboundedSender<Job>> = OnceLock::new();
    W.get_or_init(|| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Job>();
        std::thread::Builder::new()
            .name("vfd".into())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
                rt.block_on(async move {
                    while let Some((cmd, back, wake)) = rx.recv().await {
                        tokio::spawn(async move {
                            let r = run(cmd).await;
                            let _ = back.send(r);
                            wake();
                        });
                    }
                });
            })
            .expect("vfd thread");
        tx
    })
}

async fn run(cmd: Cmd) -> Reply {
    match cmd {
        Cmd::Connect { target, baud, parity, unit, profile, custom, max_rpm, max_hz } => Reply::Connected(vfd::connect(target, baud, parity, unit, profile, custom, max_rpm, max_hz).await),
        Cmd::Disconnect => {
            let _ = vfd::disconnect().await; // war schon weg
            Reply::Disconnected
        }
        Cmd::Speed(rpm) => Reply::Speed(rpm, vfd::set_speed(rpm).await),
        Cmd::Dir(d) => Reply::Dir(d, vfd::set_direction(d).await),
        Cmd::Status => Reply::Status(vfd::status().await),
    }
}

/// Briefkasten des Abschnitts: Befehle hinaus, Antworten herein
pub struct VfdLink {
    tx: Sender<Reply>,
    pub rx: Receiver<Reply>,
}

impl Default for VfdLink {
    fn default() -> Self {
        let (tx, rx) = channel();
        VfdLink { tx, rx }
    }
}

impl VfdLink {
    /// Befehl abschicken; `wake` weckt das Fenster, wenn die Antwort da ist
    pub fn send(&self, cmd: Cmd, wake: Box<dyn Fn() + Send>) {
        let _ = worker().send((cmd, self.tx.clone(), wake));
    }
}

/// Programm wird geschlossen: Spindel anhalten (höchstens ~2 s), wie vfd::stop_blocking der App. Ohne Verbindung
/// passiert nichts; der Faden wird dafür nicht erst gestartet, wenn er nie lief.
pub fn stop_on_exit(used: bool) {
    if !used {
        return;
    }
    let (tx, rx) = channel();
    let _ = worker().send((Cmd::Disconnect, tx, Box::new(|| {})));
    let _ = rx.recv_timeout(Duration::from_secs(2));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modbus::fake::Device;
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};

    fn wait(l: &VfdLink) -> Reply {
        l.rx.recv_timeout(Duration::from_secs(5)).expect("answer")
    }

    /// Modbus-TCP-Gerät im eigenen Faden (fake::Device der App beantwortet die Anfragen)
    fn fake_device() -> (String, Arc<Mutex<Device>>) {
        let dev = Arc::new(Mutex::new(Device::default()));
        {
            let mut d = dev.lock().unwrap();
            d.regs.insert(0x2103, 30000); // 300,00 Hz
            d.regs.insert(0x2100, 0);
        }
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let d2 = dev.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { break };
                loop {
                    let mut head = [0u8; 7];
                    if s.read_exact(&mut head).is_err() {
                        break;
                    }
                    let len = u16::from_be_bytes([head[4], head[5]]) as usize;
                    let mut pdu = vec![0u8; len - 1];
                    if s.read_exact(&mut pdu).is_err() {
                        break;
                    }
                    let tid = u16::from_be_bytes([head[0], head[1]]);
                    let ans = d2.lock().unwrap().answer(&pdu);
                    let _ = s.write_all(&crate::modbus::tcp_frame(tid, head[6], &ans));
                }
            }
        });
        (addr, dev)
    }

    /// Ein Ablauf nacheinander (der Umrichter ist einer je Programm, wie in der App): ohne Verbindung „not connected“,
    /// falsche Adresse vor jeder Leitung abgelehnt; mit dem Test-Gerät genau die Register der App (Delta), Trennen
    /// schickt Stopp
    #[test]
    fn commands_reach_the_registers_like_the_app() {
        let l = VfdLink::default();
        l.send(Cmd::Dir("stop"), Box::new(|| {}));
        match wait(&l) {
            Reply::Dir("stop", Err(e)) => assert_eq!(e, "not connected"),
            r => panic!("{r:?}"),
        }
        l.send(Cmd::Connect { target: "tcp://127.0.0.1:1".into(), baud: 9600, parity: "N".into(), unit: 0, profile: "delta".into(), custom: None, max_rpm: 24000.0, max_hz: 400.0 }, Box::new(|| {}));
        match wait(&l) {
            Reply::Connected(Err(e)) => assert_eq!(e, "vfd-unit"),
            r => panic!("{r:?}"),
        }
        let (addr, dev) = fake_device();
        l.send(Cmd::Connect { target: format!("tcp://{addr}"), baud: 9600, parity: "N".into(), unit: 1, profile: "delta".into(), custom: None, max_rpm: 24000.0, max_hz: 400.0 }, Box::new(|| {}));
        match wait(&l) {
            Reply::Connected(Ok(st)) => assert_eq!((st.hz, st.rpm, st.fault), (Some(300.0), Some(18000.0), Some(0))),
            r => panic!("{r:?}"),
        }
        // Verbinden schreibt nichts: die Spindel startet nicht von selbst
        assert!(dev.lock().unwrap().writes.is_empty());
        l.send(Cmd::Speed(12000.0), Box::new(|| {}));
        assert!(matches!(wait(&l), Reply::Speed(_, Ok(()))));
        l.send(Cmd::Dir("fwd"), Box::new(|| {}));
        assert!(matches!(wait(&l), Reply::Dir("fwd", Ok(()))));
        l.send(Cmd::Dir("stop"), Box::new(|| {}));
        assert!(matches!(wait(&l), Reply::Dir("stop", Ok(()))));
        l.send(Cmd::Status, Box::new(|| {}));
        assert!(matches!(wait(&l), Reply::Status(Ok(_))));
        // der große Stopp hält den Umrichter mit an, auch wenn keine Steuerung verbunden ist
        l.send(Cmd::Dir("fwd"), Box::new(|| {}));
        assert!(matches!(wait(&l), Reply::Dir("fwd", Ok(()))));
        let mut t = crate::slots::tests::app();
        t.app.vfd.connected = true;
        t.app.machine_stop();
        let t0 = std::time::Instant::now();
        while dev.lock().unwrap().writes.last() != Some(&(0x2000, 0x01)) {
            assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", dev.lock().unwrap().writes);
            std::thread::sleep(Duration::from_millis(5));
        }
        t.app.vfd.connected = false;
        l.send(Cmd::Disconnect, Box::new(|| {}));
        assert!(matches!(wait(&l), Reply::Disconnected));
        assert_eq!(dev.lock().unwrap().writes, vec![(0x2001, 20000), (0x2000, 0x12), (0x2000, 0x01), (0x2000, 0x12), (0x2000, 0x01), (0x2000, 0x01)]);
        // danach wieder ohne Verbindung
        l.send(Cmd::Speed(1000.0), Box::new(|| {}));
        assert!(matches!(wait(&l), Reply::Speed(_, Err(_))));
        // Schließen ohne Verbindung wartet nicht
        stop_on_exit(true);
    }
}
