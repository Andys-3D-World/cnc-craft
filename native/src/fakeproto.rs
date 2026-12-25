//! SCHEIN-STEUERUNGEN FÜR TESTS (wie fakegrbl.rs): Marlin (Zeilen mit „ok“), Ruida (UDP-Pakete, verschlüsselt, mit
//! Prüfsumme und ACK) und K40 (CH341-Pakete mit CRC und Status). Sie merken sich genau, was ankam, damit die Tests es
//! mit dem vergleichen können, was die Module der App (marlin.rs, ruida.rs, k40.rs) dafür bauen. Keine echte Maschine.
use crate::k40::{self, Ch341, STATUS_BUSY, STATUS_ERROR, STATUS_FINISH, STATUS_OK};
use crate::ruida::{self, enc35, Lut, ACK, MEM_CARD_ID, MEM_STATUS, MEM_X, MEM_Y};
use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

// ------------------------------------------------------------------ Marlin

/// Marlin-Board: antwortet auf jede Zeile mit „ok“ (M114 mit Lage, M115 mit Namen). Solange `hold` an ist, bleibt das
/// „ok“ auf Fahrten (G0/G1/G28) aus – so, als liefe die Fahrt noch. Alle Bytes kommen roh in `bytes`.
pub struct FakeMarlin {
    pub lines: Arc<Mutex<Vec<String>>>,
    pub bytes: Arc<Mutex<Vec<u8>>>,
    pub hold: Arc<AtomicBool>,
}

struct MReader(Receiver<u8>);
impl Read for MReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.0.recv_timeout(Duration::from_millis(20)) {
            Ok(b) => {
                buf[0] = b;
                let mut n = 1;
                while n < buf.len() {
                    match self.0.try_recv() {
                        Ok(b) => {
                            buf[n] = b;
                            n += 1;
                        }
                        Err(_) => break,
                    }
                }
                Ok(n)
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(io::Error::new(ErrorKind::TimedOut, "timeout")),
            Err(_) => Err(io::Error::new(ErrorKind::BrokenPipe, "gone")),
        }
    }
}
struct MWriter(Sender<u8>);
impl Write for MWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        for &b in buf {
            let _ = self.0.send(b);
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl FakeMarlin {
    /// startet das Board; gibt Leser und Schreiber für `Marlin::start`
    pub fn start() -> (FakeMarlin, Box<dyn Read + Send>, Box<dyn Write + Send>) {
        let (to_board, board_in) = channel::<u8>();
        let (board_out, from_board) = channel::<u8>();
        let f = FakeMarlin { lines: Arc::new(Mutex::new(vec![])), bytes: Arc::new(Mutex::new(vec![])), hold: Arc::new(AtomicBool::new(false)) };
        let (lines, bytes, hold) = (f.lines.clone(), f.bytes.clone(), f.hold.clone());
        std::thread::spawn(move || {
            let send = |s: &str| {
                for b in s.bytes() {
                    let _ = board_out.send(b);
                }
            };
            send("start\nFIRMWARE_NAME:Marlin 2.1.2.1 (Jun 1 2023) SOURCE_CODE_URL:x\n");
            let mut line = Vec::new();
            let mut waiting: VecDeque<String> = VecDeque::new();
            loop {
                // gehaltene Fahrten bestätigen, sobald `hold` aus ist
                if !hold.load(Ordering::SeqCst) {
                    while waiting.pop_front().is_some() {
                        send("ok\n");
                    }
                }
                match board_in.recv_timeout(Duration::from_millis(2)) {
                    Ok(b'\n') => {
                        let l = String::from_utf8_lossy(&line).trim().to_string();
                        line.clear();
                        lines.lock().unwrap().push(l.clone());
                        let head = l.split_whitespace().next().unwrap_or("").to_string();
                        if head == "M114" {
                            send("X:1.00 Y:2.00 Z:0.00 E:0.00 Count X:0 Y:0 Z:0\nok\n");
                        } else if head == "M115" {
                            send("FIRMWARE_NAME:Marlin 2.1.2.1 (Jun 1 2023)\nok\n");
                        } else if matches!(head.as_str(), "G0" | "G1" | "G28") && hold.load(Ordering::SeqCst) {
                            waiting.push_back(l);
                        } else {
                            send("ok\n");
                        }
                    }
                    Ok(b) => {
                        bytes.lock().unwrap().push(b);
                        line.push(b);
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(_) => {}
                }
            }
        });
        (f, Box::new(MReader(from_board)), Box::new(MWriter(to_board)))
    }

    /// angekommene Zeilen ohne die Lage-Abfragen (M114 schickt marlin.rs zwischendurch selbst)
    pub fn sent(&self) -> Vec<String> {
        self.lines.lock().unwrap().iter().filter(|l| *l != "M114" && *l != "M115").cloned().collect()
    }
}

// ------------------------------------------------------------------ Ruida

/// Ruida-Steuerung über UDP (wie FakeCtl in ruida.rs): prüft die Prüfsumme, schickt ACK, beantwortet Speicher-Abfragen.
/// `status` ist der gemeldete Zustand (ST_JOB_RUNNING = Job läuft noch). `got` = jedes Paket entschlüsselt
pub struct FakeRuida {
    magic: u8,
    inbox: VecDeque<Vec<u8>>,
    pub got: Arc<Mutex<Vec<Vec<u8>>>>,
    pub status: Arc<AtomicI64>,
}

impl FakeRuida {
    pub fn new() -> FakeRuida {
        FakeRuida { magic: 0x88, inbox: VecDeque::new(), got: Arc::new(Mutex::new(vec![])), status: Arc::new(AtomicI64::new(0)) }
    }
}

impl ruida::Link for FakeRuida {
    fn send(&mut self, data: &[u8]) -> io::Result<()> {
        let l = Lut::new(self.magic);
        let sum: u32 = data[2..].iter().map(|&b| b as u32).sum();
        assert_eq!((((sum >> 8) & 0xFF) as u8, (sum & 0xFF) as u8), (data[0], data[1]), "checksum");
        let body = l.unswizzle(&data[2..]);
        self.got.lock().unwrap().push(body.clone());
        self.inbox.push_back(l.swizzle(&[ACK]));
        if body.len() >= 4 && body[0] == 0xDA && body[1] == 0x00 {
            let v = match [body[2], body[3]] {
                MEM_STATUS => self.status.load(Ordering::SeqCst),
                MEM_X => 100_000,
                MEM_Y => 50_000,
                MEM_CARD_ID => 0x6510_6510,
                _ => 0,
            };
            let mut r = vec![0xDA, 0x01, body[2], body[3]];
            r.extend_from_slice(&enc35(v));
            r.extend_from_slice(&enc35(v));
            self.inbox.push_back(l.swizzle(&r));
        }
        Ok(())
    }
    fn recv(&mut self, _want: usize, t: Duration) -> io::Result<Option<Vec<u8>>> {
        match self.inbox.pop_front() {
            Some(d) => Ok(Some(d)),
            None => {
                std::thread::sleep(t.min(Duration::from_millis(5)));
                Ok(None)
            }
        }
    }
    fn is_udp(&self) -> bool {
        true
    }
    fn describe(&self) -> String {
        "fake".into()
    }
}

// ------------------------------------------------------------------ K40

/// K40-Board (wie FakeBoard in k40.rs): prüft CRC und Rahmen, merkt sich jedes Paket (30 Zeichen). Solange `hold` an
/// ist, meldet es „beschäftigt“ – ein Paket wartet dann (so läuft ein Job lange genug für einen Stopp).
pub struct FakeK40 {
    pub got: Arc<Mutex<Vec<Vec<u8>>>>,
    pub hold: Arc<AtomicBool>,
    /// after this many packets the board goes on moving (busy) although it has taken everything
    pub busy_after: Arc<std::sync::atomic::AtomicUsize>,
    seq: VecDeque<u8>,
}

impl FakeK40 {
    pub fn new() -> FakeK40 {
        FakeK40 { got: Arc::new(Mutex::new(vec![])), hold: Arc::new(AtomicBool::new(false)), busy_after: Arc::new(usize::MAX.into()), seq: VecDeque::new() }
    }
}

impl Ch341 for FakeK40 {
    fn bulk_write(&mut self, data: &[u8]) -> Result<(), String> {
        if data == [0xA0] {
            return Ok(());
        }
        assert_eq!(data.len(), 34);
        assert_eq!((data[0], data[1], data[32]), (0xA6, 0x00, 0xA6), "EPP frame");
        let payload: Vec<u8> = data[2..32].to_vec();
        assert_eq!(data[33], k40::crc(&payload), "CRC");
        self.got.lock().unwrap().push(payload);
        self.seq.push_back(STATUS_BUSY);
        self.seq.push_back(STATUS_OK);
        Ok(())
    }
    fn bulk_read(&mut self, _n: usize) -> Result<Vec<u8>, String> {
        let s = if self.hold.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(2));
            STATUS_BUSY
        } else {
            let busy = self.got.lock().unwrap().len() >= self.busy_after.load(Ordering::SeqCst);
            self.seq.pop_front().unwrap_or(if busy { STATUS_BUSY } else { STATUS_FINISH })
        };
        let _ = STATUS_ERROR;
        Ok(vec![0xFF, s, 0, 0, 0, 0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grbl::clean_line;
    use crate::mach::Link;
    use crate::marlin::{job_lines, Marlin};
    use crate::protos::{self, Conn, ConnOpts};
    use crate::texts::Texts;
    use std::time::Instant;

    fn en() -> Texts {
        Texts::new("en")
    }

    fn wait(link: &mut Link, what: &str, ok: &dyn Fn(&Link) -> bool) -> Vec<String> {
        let tx = en();
        let mut out = vec![];
        let t0 = Instant::now();
        while !ok(link) {
            assert!(t0.elapsed() < Duration::from_secs(8), "timeout: {what} {out:?}");
            out.extend(link.poll(&tx));
            std::thread::sleep(Duration::from_millis(5));
        }
        out
    }

    fn until(what: &str, ok: &dyn Fn() -> bool) {
        let t0 = Instant::now();
        while !ok() {
            assert!(t0.elapsed() < Duration::from_secs(8), "timeout: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn lines(s: &str) -> Vec<String> {
        s.lines().map(str::to_string).collect()
    }

    const JOB: &str = "G21 G90 (Anfang)\nM3 S500\nG0 X10 Y10\nG1 X20 F600\nX30 Y5\nG4 P0.5\nT2\nM5\nM30";

    fn marlin(laser: bool) -> (Link, FakeMarlin) {
        let (f, rd, wr) = FakeMarlin::start();
        let mut link = Link::default();
        link.attach_with(|emit| Conn::Marlin(Marlin::start(rd, wr, laser, emit)));
        wait(&mut link, "welcome", &|l| l.firmware.is_some());
        (link, f)
    }

    /// GRBL-Echtzeit-Bytes gehen nie roh an Marlin
    fn no_realtime(f: &FakeMarlin) {
        let b = f.bytes.lock().unwrap();
        assert!(!b.iter().any(|&c| c == b'!' || c == b'~' || c == b'?' || c == 0x18 || c >= 0x80), "{:?}", String::from_utf8_lossy(&b));
    }

    /// Job: genau die Zeilen, die marlin.rs daraus macht (job_lines), dann M400; das Ende meldet die App wie GRBL
    #[test]
    fn marlin_job_sends_exactly_the_app_lines() {
        let (mut link, f) = marlin(false);
        assert_eq!(link.protocol(), "marlin");
        assert!(link.firmware.as_deref().is_some_and(|f| f.starts_with("Marlin")), "{:?}", link.firmware);
        let job = lines(JOB);
        let mut motion = 0u8;
        let mut want: Vec<String> = job.iter().filter_map(|l| clean_line(l)).flat_map(|c| job_lines(&c, &mut motion)).collect();
        want.push("M400".into());
        assert_eq!(link.start_job(job.clone()).unwrap(), 9);
        assert!(link.has_job());
        let out = wait(&mut link, "done", &|l| l.last_done.is_some());
        assert!(!link.has_job() && !link.last_aborted, "{out:?}");
        assert_eq!(f.sent(), want);
        assert_eq!(want, vec!["G21", "G90", "M3 S500", "G0 X10 Y10", "G1 X20 F600", "G1 X30 Y5", "G4 S0.5", "M5", "M400"]);
        no_realtime(&f);
        link.close_blocking();
    }

    /// Stopp mitten in einer Fahrt: nach dem „ok“ der laufenden Zeile kommt sofort M410 + M5, keine Job-Zeile mehr
    /// (marlin.rs: Ping-Pong, nichts unterbricht die laufende Zeile). Auch Stopp ohne Job tut etwas: M410 + M5
    #[test]
    fn marlin_stop_mid_job_and_without_job() {
        let (mut link, f) = marlin(true);
        f.hold.store(true, Ordering::SeqCst);
        link.start_job(lines("M3 S500\nG1 X10 F600\nG1 X20\nG1 X30\nM5")).unwrap();
        until("first move", &|| f.sent().iter().any(|l| l == "G1 X10 F600"));
        link.stop().unwrap();
        // sofort, an der laufenden Fahrt vorbei: ihr „ok“ steht noch aus
        until("M410 while the move still runs", &|| f.sent().ends_with(&["M410".to_string(), "M5".to_string()]));
        f.hold.store(false, Ordering::SeqCst);
        let out = wait(&mut link, "aborted", &|l| l.last_done.is_some());
        assert!(link.last_aborted, "{out:?}");
        until("M5", &|| f.sent().ends_with(&["M410".to_string(), "M5".to_string()]));
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(f.sent(), vec!["M3 S500", "G1 X10 F600", "M410", "M5"]);
        // ohne Job: Stopp, Reset und Jog-Abbruch halten an (M410 + M5), Pause schickt nichts
        let n = f.sent().len();
        // (marlin.rs leert bei jedem Schnellstopp die Warteschlange – daher einzeln abwarten)
        link.stop().unwrap();
        until("quickstop", &|| f.sent().len() == n + 2);
        link.jog_cancel().unwrap();
        until("quickstop 2", &|| f.sent().len() == n + 4);
        link.reset().unwrap();
        until("quickstop 3", &|| f.sent().len() == n + 6);
        link.pause().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(f.sent()[n..], ["M410", "M5", "M410", "M5", "M410", "M5"]);
        no_realtime(&f);
        link.close_blocking();
    }

    /// Handy-Ansicht: Pause und Stopp gehen auch an Marlin, mit und ohne Job, nie als GRBL-Byte
    #[test]
    fn marlin_from_the_phone() {
        use crate::{phonewin::act_on, remote::Act};
        let (mut link, f) = marlin(true);
        let conn = link.any_handle().unwrap();
        f.hold.store(true, Ordering::SeqCst);
        link.start_job(lines("M3 S500\nG1 X10 F600\nG1 X20\nM5")).unwrap();
        until("first move", &|| f.sent().iter().any(|l| l == "G1 X10 F600"));
        act_on(Act::Pause, "m", &conn);
        f.hold.store(false, Ordering::SeqCst);
        until("laser off", &|| f.sent().ends_with(&["M5".to_string()]));
        assert!(!f.sent().iter().any(|l| l == "G1 X20"), "{:?}", f.sent());
        act_on(Act::Stop, "m", &conn);
        let _ = wait(&mut link, "aborted", &|l| l.last_done.is_some());
        until("stopped", &|| f.sent().ends_with(&["M410".to_string(), "M5".to_string()]));
        let n = f.sent().len();
        act_on(Act::Stop, "m", &conn);
        until("quickstop without a job", &|| f.sent().len() == n + 2);
        assert_eq!(f.sent()[n..], ["M410", "M5"]);
        assert!(!f.sent().iter().any(|l| l == "G1 X20"));
        no_realtime(&f);
        link.close_blocking();
    }

    /// Pause (Laser): Job-Zeilen bleiben aus, M5 geht raus; Weiter schaltet den Laser wieder ein und macht weiter
    #[test]
    fn marlin_pause_and_resume() {
        let (mut link, f) = marlin(true);
        f.hold.store(true, Ordering::SeqCst);
        link.start_job(lines("M3 S500\nG1 X10 F600\nG1 X20\nM5")).unwrap();
        until("first move", &|| f.sent().iter().any(|l| l == "G1 X10 F600"));
        link.pause().unwrap();
        f.hold.store(false, Ordering::SeqCst);
        until("M5", &|| f.sent().last().map(String::as_str) == Some("M5"));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(f.sent(), vec!["M3 S500", "G1 X10 F600", "M5"]);
        link.resume().unwrap();
        wait(&mut link, "done", &|l| l.last_done.is_some());
        assert_eq!(f.sent(), vec!["M3 S500", "G1 X10 F600", "M5", "M3 S500", "G1 X20", "M5", "M400"]);
        assert!(!link.last_aborted);
        link.close_blocking();
    }

    /// Pause and Resume while a line is still on its way: the M5 of the pause must not come out after the M3
    #[test]
    fn marlin_a_quick_resume_leaves_the_laser_on() {
        let (mut link, f) = marlin(true);
        f.hold.store(true, Ordering::SeqCst);
        link.start_job(lines("M3 S500\nG1 X10 F600\nG1 X20\nM5")).unwrap();
        until("first move", &|| f.sent().iter().any(|l| l == "G1 X10 F600"));
        link.pause().unwrap();
        link.resume().unwrap();
        f.hold.store(false, Ordering::SeqCst);
        wait(&mut link, "done", &|l| l.last_done.is_some());
        assert_eq!(f.sent(), vec!["M3 S500", "G1 X10 F600", "M5", "M3 S500", "G1 X20", "M5", "M400"]);
        link.close_blocking();
    }

    /// Jogging at a tool change sends G21, G91, its own feed and G90: the program goes on with its own ones
    #[test]
    fn marlin_a_hand_move_does_not_change_the_program() {
        let (mut link, f) = marlin(false);
        link.start_job(lines("G20\nG91\nG1 X1 F30\nM0 (TOOL CHANGE 2)\nG1 X2\nG1 X1")).unwrap();
        wait(&mut link, "tool change", &|l| l.tool_change.is_some());
        link.send(&crate::mach::jog_line([10.0, 0.0, 0.0], 1000.0).unwrap()).unwrap();
        until("jogged", &|| f.sent().last().map(String::as_str) == Some("G90"));
        let n = f.sent().len();
        link.resume().unwrap();
        wait(&mut link, "done", &|l| l.last_done.is_some());
        assert_eq!(f.sent()[n..n + 5], ["G20", "G91", "G1 F30", "G1 X2", "G1 X1"], "{:?}", f.sent());
        link.close_blocking();
    }

    /// Trennen während eines Jobs hält vorher an (stop_for_close: M410 + M5, dann zu)
    #[test]
    fn marlin_disconnect_during_job_stops_first() {
        let (mut link, f) = marlin(false);
        f.hold.store(true, Ordering::SeqCst);
        link.start_job(lines("G1 X10 F600\nG1 X20\nG1 X30")).unwrap();
        until("first move", &|| f.sent().iter().any(|l| l == "G1 X10 F600"));
        let stops = link.stops();
        link.close();
        assert!(!link.connected() && link.stops() > stops);
        f.hold.store(false, Ordering::SeqCst);
        until("M5", &|| f.sent().ends_with(&["M410".to_string(), "M5".to_string()]));
        assert_eq!(f.sent(), vec!["G1 X10 F600", "M410", "M5"]);
    }

    /// Handzeilen wie in der App übersetzt (marlin.rs): $H → G28, Jog → G91/G0/G90, $X → M999
    #[test]
    fn marlin_manual_lines_translated() {
        let (mut link, f) = marlin(false);
        link.send("$H").unwrap();
        link.send(&crate::mach::jog_line([10.0, 0.0, 0.0], 1000.0).unwrap()).unwrap();
        link.unlock().unwrap();
        until("all", &|| f.sent().len() >= 6);
        assert_eq!(f.sent(), vec!["G28", "G21", "G91", "G0 X10.000 F1000", "G90", "M999"]);
        assert!(link.read_settings().is_err());
        no_realtime(&f);
        link.close_blocking();
    }

    /// Rahmen (jobtools.rs): jede Ecke einmal, in Reihenfolge, ohne M5; nach einem Stopp geht keine Ecke mehr hinaus
    #[test]
    fn marlin_frame_corner_by_corner_and_stop() {
        use crate::jobtools::{frame_lines, frame_seq_other, Bounds};
        let (mut link, f) = marlin(true);
        let pts = frame_lines(&Bounds { x0: 1.0, y0: 2.0, x1: 3.0, y1: 4.0 }, false, false, 0.0);
        let conn = link.any_handle().unwrap();
        assert!(link.handle().is_none());
        assert!(frame_seq_other(&conn, &link.watch, &|| false, &pts));
        let moves = |f: &FakeMarlin| f.sent().iter().filter(|l| l.contains('X')).cloned().collect::<Vec<_>>();
        let got = moves(&f);
        assert_eq!(got.len(), 5, "{got:?}");
        for (g, (x, y)) in got.iter().zip([("X1.00", "Y2.00"), ("X3.00", "Y2.00"), ("X3.00", "Y4.00"), ("X1.00", "Y4.00"), ("X1.00", "Y2.00")]) {
            assert!(g.contains("G0") && g.contains(x) && g.contains(y), "{g}");
        }
        assert!(!f.sent().iter().any(|l| l.starts_with("M3") || l.starts_with("M4")));
        // erste Ecke läuft noch, dann Stopp: M410, keine zweite Ecke
        f.lines.lock().unwrap().clear();
        f.hold.store(true, Ordering::SeqCst);
        let (stops, watch) = (link.stop_counter(), link.watch.clone());
        let s0 = stops.load(Ordering::SeqCst);
        let t = std::thread::spawn(move || frame_seq_other(&conn, &watch, &|| stops.load(Ordering::SeqCst) != s0, &pts));
        until("first corner", &|| !moves(&f).is_empty());
        assert_eq!(moves(&f).len(), 1, "{:?}", f.sent());
        link.stop().unwrap();
        assert!(!t.join().unwrap());
        f.hold.store(false, Ordering::SeqCst);
        until("stop arrives", &|| f.sent().iter().any(|l| l == "M410"));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(moves(&f).len(), 1, "{:?}", f.sent());
        link.close_blocking();
    }

    /// Stopp zu beliebigen Zeitpunkten, während der Rahmen schnell durchläuft: nach M410 kommt nie mehr eine Fahrt
    #[test]
    fn marlin_frame_nothing_after_stop_at_any_moment() {
        use crate::jobtools::{frame_lines, frame_seq_other, Bounds};
        let (mut link, f) = marlin(true);
        let pts = frame_lines(&Bounds { x0: 1.0, y0: 2.0, x1: 3.0, y1: 4.0 }, false, false, 0.0);
        let pts: Vec<String> = pts.iter().cycle().take(200).cloned().collect();
        for k in 0..60u64 {
            f.lines.lock().unwrap().clear();
            let (conn, stops, watch, pts) = (link.any_handle().unwrap(), link.stop_counter(), link.watch.clone(), pts.clone());
            let s0 = stops.load(Ordering::SeqCst);
            let t = std::thread::spawn(move || frame_seq_other(&conn, &watch, &|| stops.load(Ordering::SeqCst) != s0, &pts));
            std::thread::sleep(Duration::from_micros(k * 337));
            link.stop().unwrap();
            assert!(!t.join().unwrap());
            until("M5", &|| f.sent().iter().any(|l| l == "M5"));
            std::thread::sleep(Duration::from_millis(5));
            let sent = f.sent();
            let at = sent.iter().position(|l| l == "M410").unwrap();
            assert_eq!(sent[at..], ["M410", "M5"], "{k}: {sent:?}");
        }
        link.close_blocking();
    }

    /// Makros laufen wie in der App auch mit Marlin; Stopp beendet sie und hält die Maschine an
    #[test]
    fn marlin_runs_macros() {
        use crate::macrocalc::Vars;
        use crate::macros::{run, Ran};
        use crate::probeio::Pio;
        let (mut link, f) = marlin(false);
        let vars = Mutex::new(Vars::default());
        let io = |link: &Link| Pio::new(link.any_handle().unwrap(), link.watch.clone(), link.stop_counter(), en(), Box::new(|_| {}));
        wait(&mut link, "status", &|l| l.watch.snap().reports > 0);
        assert_eq!(run(&io(&link), "t", &lines("G21\nG90\nG0 X5\nM5"), &vars), Ran::Done);
        assert!(f.sent().iter().any(|l| l.starts_with("G0 X5")), "{:?}", f.sent());
        let p = io(&link);
        link.stop().unwrap();
        f.lines.lock().unwrap().clear();
        assert_eq!(run(&p, "t", &lines("G0 X9"), &vars), Ran::Cancelled);
        assert!(!f.sent().iter().any(|l| l.contains("X9")));
        until("M410", &|| f.bytes.lock().unwrap().windows(4).any(|w| w == b"M410"));
        link.close_blocking();
    }

    /// Rahmen bei Ruida und K40: jede Ecke wird bestätigt; gestoppt geht nichts hinaus
    #[test]
    fn laser_controllers_trace_the_frame() {
        use crate::jobtools::{frame_lines, frame_seq_other, Bounds};
        let pts = frame_lines(&Bounds { x0: 10.0, y0: 20.0, x1: 30.0, y1: 40.0 }, false, false, 0.0);
        for (mut link, got) in [{ let (l, g, _) = ruida(); (l, g) }, { let (l, g, _) = k40(); (l, g) }] {
            let conn = link.any_handle().unwrap();
            let real = |g: &Arc<Mutex<Vec<Vec<u8>>>>| g.lock().unwrap().iter().filter(|b| b.first() != Some(&0xDA)).count();
            let n = real(&got);
            assert!(!frame_seq_other(&conn, &link.watch, &|| true, &pts));
            assert_eq!(real(&got), n);
            assert!(frame_seq_other(&conn, &link.watch, &|| false, &pts), "{}", link.protocol());
            assert!(real(&got) >= n + 4, "{}", link.protocol());
            link.close_blocking();
        }
    }

    // ---- Ruida

    fn opts() -> ConnOpts {
        protos::conn_opts([600.0, 400.0], None, 1000.0)
    }

    fn ruida() -> (Link, Arc<Mutex<Vec<Vec<u8>>>>, Arc<AtomicI64>) {
        let f = FakeRuida::new();
        let (got, status) = (f.got.clone(), f.status.clone());
        let mut link = Link::default();
        let o = opts();
        link.attach_with(move |emit| Conn::Ruida(crate::ruida::Ruida::start(Box::new(f), protos::rd_options(&o), emit).unwrap()));
        wait(&mut link, "welcome", &|l| l.firmware.is_some());
        (link, got, status)
    }

    const LASER: &str = "G21 G90\nM4 S0\nG0 X10 Y10\nG1 X50 F1200 S500\nG1 Y50\nG1 X10\nG1 Y10\nM5";

    /// Auftrag: genau die Pakete, die ruida.rs aus dem G-Code baut (build_rd → packets), in dieser Reihenfolge
    #[test]
    fn ruida_job_uploads_exactly_the_app_packets() {
        let (mut link, got, status) = ruida();
        assert_eq!(link.protocol(), "ruida");
        let job = lines(LASER);
        let o = protos::rd_options(&opts());
        let want: Vec<Vec<u8>> = ruida::build_rd(&ruida::parse_gcode(&job, o.s_max), &o).unwrap().packets().into_iter().map(|p| p.0).collect();
        status.store(ruida::ST_JOB_RUNNING, Ordering::SeqCst);
        let before = got.lock().unwrap().len();
        assert_eq!(link.start_job(job).unwrap(), 8);
        assert!(link.has_job());
        until("upload", &|| {
            let g = got.lock().unwrap();
            g[before..].iter().filter(|b| b.first() != Some(&0xDA)).count() >= want.len()
        });
        let up: Vec<Vec<u8>> = got.lock().unwrap()[before..].iter().filter(|b| b.first() != Some(&0xDA)).cloned().collect();
        assert_eq!(up, want);
        // fertig, sobald die Steuerung nicht mehr läuft
        status.store(0, Ordering::SeqCst);
        wait(&mut link, "done", &|l| l.last_done.is_some());
        assert!(!link.has_job() && !link.last_aborted);
        link.close_blocking();
    }

    /// Stopp mitten im Job: D8 01, Job abgebrochen; Pause/Weiter: D8 02 / D8 03; Stopp ohne Job hält trotzdem an
    #[test]
    fn ruida_pause_stop_and_stop_without_job() {
        let (mut link, got, status) = ruida();
        status.store(ruida::ST_JOB_RUNNING, Ordering::SeqCst);
        link.start_job(lines(LASER)).unwrap();
        let has = |cmd: &[u8]| got.lock().unwrap().iter().any(|b| b.as_slice() == cmd);
        until("uploaded", &|| has(&[0xD7]) || got.lock().unwrap().iter().any(|b| b.last() == Some(&0xD7)));
        link.pause().unwrap();
        until("pause", &|| has(&[0xD8, 0x02]));
        // the window hears about it (the same button resumes), also when everything is uploaded already
        wait(&mut link, "shown as paused", &|l| l.job.as_ref().is_some_and(|j| j.paused));
        link.resume().unwrap();
        until("resume", &|| has(&[0xD8, 0x03]));
        wait(&mut link, "shown as running", &|l| l.job.as_ref().is_some_and(|j| !j.paused));
        link.stop().unwrap();
        until("stop", &|| has(&[0xD8, 0x01]));
        let out = wait(&mut link, "aborted", &|l| l.last_done.is_some());
        assert!(link.last_aborted && !link.has_job(), "{out:?}");
        // ohne Job
        got.lock().unwrap().clear();
        status.store(0, Ordering::SeqCst);
        link.stop().unwrap();
        until("stop again", &|| has(&[0xD8, 0x01]));
        // Pause ohne Job schickt nichts (die App pausiert nur einen Job)
        link.pause().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(!has(&[0xD8, 0x02]));
        link.close_blocking();
    }

    /// Trennen während eines Jobs: erst Stopp (D8 01), dann zu
    #[test]
    fn ruida_disconnect_during_job_stops_first() {
        let (mut link, got, status) = ruida();
        status.store(ruida::ST_JOB_RUNNING, Ordering::SeqCst);
        link.start_job(lines(LASER)).unwrap();
        until("uploaded", &|| got.lock().unwrap().iter().any(|b| b.last() == Some(&0xD7)));
        link.close();
        assert!(!link.connected());
        until("stop", &|| got.lock().unwrap().iter().any(|b| b.as_slice() == [0xD8, 0x01]));
    }

    /// Bett, Nullpunkt, S-Max gehen vor dem Job an die Steuerung (syncRuidaOptions): derselbe Job außerhalb des
    /// kleineren Betts wird abgelehnt
    #[test]
    fn ruida_options_follow_the_bed() {
        let (mut link, _got, _status) = ruida();
        let small = ConnOpts { bed_w: 30.0, bed_h: 30.0, ..opts() };
        link.sync_options(&small);
        assert_eq!(link.start_job(lines(LASER)).unwrap_err(), "outside");
        assert!(!link.has_job());
        link.sync_options(&opts());
        assert!(link.start_job(lines(LASER)).is_ok());
        link.close_blocking();
    }

    /// Verbinden im eigenen Faden: ein Stopp solange verwirft die Verbindung (nichts wird danach eingetragen)
    #[test]
    fn stop_while_connecting_drops_the_connection() {
        let mut link = Link::default();
        let o = opts();
        let alive = Arc::new(Mutex::new(None::<crate::ruida::Ruida>));
        let a2 = alive.clone();
        link.attach_later(move |emit| {
            std::thread::sleep(Duration::from_millis(150));
            let r = crate::ruida::Ruida::start(Box::new(FakeRuida::new()), protos::rd_options(&o), emit)?;
            *a2.lock().unwrap() = Some(r.clone());
            Ok(Conn::Ruida(r))
        });
        assert!(link.connecting() && !link.connected());
        let _ = link.stop();
        let tx = en();
        until("answer", &|| alive.lock().unwrap().is_some());
        std::thread::sleep(Duration::from_millis(50));
        let _ = link.poll(&tx);
        assert!(!link.connecting() && !link.connected());
        assert!(!alive.lock().unwrap().as_ref().unwrap().is_alive());
        // ohne Stopp wird sie eingetragen
        let o = opts();
        link.attach_later(move |emit| crate::ruida::Ruida::start(Box::new(FakeRuida::new()), protos::rd_options(&o), emit).map(Conn::Ruida));
        wait(&mut link, "connected", &|l| l.connected());
        assert_eq!(link.protocol(), "ruida");
        // ein Fehler kommt als Meldung
        link.attach_later(|_| Err("ruida: timeout".into()));
        let out = wait(&mut link, "failed", &|l| !l.connecting());
        assert!(out.iter().any(|l| l.contains("ruida: timeout")), "{out:?}");
        assert!(!link.connected());
        link.close_blocking();
    }

    // ---- K40

    fn k40() -> (Link, Arc<Mutex<Vec<Vec<u8>>>>, Arc<AtomicBool>) {
        let f = FakeK40::new();
        let (got, hold) = (f.got.clone(), f.hold.clone());
        let mut link = Link::default();
        let o = opts();
        link.attach_with(move |emit| Conn::K40(crate::k40::K40::start(Box::new(f), protos::k40_options(&o), emit).unwrap()));
        wait(&mut link, "welcome", &|l| l.firmware.is_some());
        (link, got, hold)
    }

    /// Everything is sent, the machine still moves: Pause shows up in the window and Resume works; Stop is an aborted job,
    /// not a finished one; and without a job neither of them reaches the board (its pause command only toggles)
    #[test]
    fn k40_pause_and_stop_in_the_last_movement() {
        let o = protos::k40_options(&opts());
        let n = k40::packets(&k40::build_egv(&ruida::parse_gcode(&lines(LASER), o.s_max), &o).unwrap().egv).len();
        let f = FakeK40::new();
        let (got, busy) = (f.got.clone(), f.busy_after.clone());
        let mut link = Link::default();
        link.attach_with(move |emit| Conn::K40(crate::k40::K40::start(Box::new(f), protos::k40_options(&opts()), emit).unwrap()));
        wait(&mut link, "welcome", &|l| l.firmware.is_some());
        let pn = |v: &Vec<Vec<u8>>| v.iter().filter(|p| p.starts_with(b"PN")).count();
        got.lock().unwrap().clear();
        busy.store(n, Ordering::SeqCst);
        link.start_job(lines(LASER)).unwrap();
        until("all sent", &|| got.lock().unwrap().len() == n);
        std::thread::sleep(Duration::from_millis(100));
        assert!(link.has_job());
        // „PN“ needs a free board: let it breathe for the pause, then it goes on moving
        busy.store(usize::MAX, Ordering::SeqCst);
        link.pause().unwrap();
        wait(&mut link, "shown as paused", &|l| l.job.as_ref().is_some_and(|j| j.paused));
        assert!(link.has_job() && pn(&got.lock().unwrap()) == 1);
        busy.store(0, Ordering::SeqCst);
        link.stop().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        busy.store(usize::MAX, Ordering::SeqCst);
        let out = wait(&mut link, "ended", &|l| l.last_done.is_some());
        assert!(link.last_aborted, "{out:?}");
        until("I", &|| got.lock().unwrap().iter().any(|p| *p == i_packet()));
        let k = pn(&got.lock().unwrap());
        let _ = link.any_handle().unwrap().ctl().resume_job();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(pn(&got.lock().unwrap()), k);
        link.close_blocking();
    }

    fn i_packet() -> Vec<u8> {
        let mut d = b"I".to_vec();
        d.resize(30, b'F');
        d
    }

    /// Job: genau die Pakete, die k40.rs aus dem G-Code baut (build_egv → packets)
    #[test]
    fn k40_job_sends_exactly_the_app_packets() {
        let (mut link, got, _hold) = k40();
        assert_eq!(link.protocol(), "k40");
        let job = lines(LASER);
        let o = protos::k40_options(&opts());
        let want: Vec<Vec<u8>> = k40::packets(&k40::build_egv(&ruida::parse_gcode(&job, o.s_max), &o).unwrap().egv).into_iter().map(|p| p.data).collect();
        got.lock().unwrap().clear();
        link.start_job(job).unwrap();
        assert!(link.has_job());
        wait(&mut link, "done", &|l| l.last_done.is_some());
        assert!(!link.last_aborted && !link.has_job());
        assert_eq!(*got.lock().unwrap(), want);
        link.close_blocking();
    }

    /// Stopp mitten im Job (das Board ist beschäftigt, das nächste Paket wartet): kein weiteres Job-Paket, dann „I“
    /// (Board anhalten); Trennen während des Jobs ebenso
    #[test]
    fn k40_stop_and_disconnect_mid_job() {
        for close in [false, true] {
            let (mut link, got, hold) = k40();
            got.lock().unwrap().clear();
            hold.store(true, Ordering::SeqCst);
            link.start_job(lines(LASER)).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            assert!(link.has_job());
            let n = got.lock().unwrap().len();
            if close {
                link.close();
            } else {
                link.stop().unwrap();
            }
            std::thread::sleep(Duration::from_millis(100));
            hold.store(false, Ordering::SeqCst);
            until("I", &|| got.lock().unwrap().last() == Some(&i_packet()));
            let after: Vec<Vec<u8>> = got.lock().unwrap()[n..].to_vec();
            assert!(after.iter().all(|p| *p == i_packet()), "{:?}", after.iter().map(|p| String::from_utf8_lossy(p).to_string()).collect::<Vec<_>>());
            if !close {
                let out = wait(&mut link, "aborted", &|l| l.last_done.is_some());
                assert!(link.last_aborted, "{out:?}");
                link.close_blocking();
            }
        }
    }
}
