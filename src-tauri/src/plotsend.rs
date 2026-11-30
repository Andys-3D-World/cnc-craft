//! PLOTTER SENDING – an HPGL file (from plotter.rs) straight to a cutting plotter over USB/serial.
//!
//! Sent in small pieces that always end after a `;`, so a piece never cuts a command in half. After every piece the
//! port is drained (the bytes have left the computer) and the stop flag is checked: Stop takes effect after at most
//! one piece (64 bytes ≈ 70 ms at 9600 baud). After a stop only `PU;` follows (knife up).
//! What the plotter already holds in its own memory it still cuts – that is the plotter's business (its pause key).
//!
//! Flow control is done here, not by the driver (the driver would hold bytes back where Stop cannot reach them):
//!   "software" = XON/XOFF: the plotter sends 0x13 when its memory is full and 0x11 when it can take more
//!   "hardware" = RTS/CTS: send only while the plotter sets CTS
//!   "none"     = just send (the plotter must keep up by itself)
//! NOT tried on a real plotter yet (made for a VEVOR cutter; user reports say it reads HPGL over serial).

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// bytes per piece
pub const PIECE: usize = 64;
const XOFF: u8 = 0x13;
const XON: u8 = 0x11;
/// after a stop: how long `PU;` may wait for the plotter to be ready
const PU_WAIT: Duration = Duration::from_secs(2);

/// The port as the sender needs it (a real serial port or a fake one in the tests)
pub trait PlotPort {
    /// write all bytes and wait until they have left the computer
    fn send(&mut self, b: &[u8]) -> std::io::Result<()>;
    /// bytes from the plotter that are already there (never waits long)
    fn incoming(&mut self, buf: &mut [u8]) -> usize;
    /// CTS line (hardware flow control)
    fn cts(&mut self) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flow {
    None,
    Software,
    Hardware,
}

impl Flow {
    pub fn parse(s: &str) -> Result<Flow, String> {
        match s {
            "none" => Ok(Flow::None),
            "software" => Ok(Flow::Software),
            "hardware" => Ok(Flow::Hardware),
            _ => Err(format!("unknown flow control {s}")),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Done,
    /// stopped by the user; `pen_up` = `PU;` could be sent afterwards
    Stopped { pen_up: bool },
}

/// Only our own HPGL goes out: starts with `IN;`, plain commands (letters, digits, `,;.-` and spaces / line breaks)
pub fn check_hpgl(text: &str) -> Result<(), String> {
    if !text.starts_with("IN;") {
        return Err("not an HPGL file from CNC Craft".into());
    }
    if let Some(c) = text.chars().find(|c| !(c.is_ascii_alphanumeric() || matches!(c, ',' | ';' | '.' | '-' | ' ' | '\n' | '\r'))) {
        return Err(format!("character {c:?} not allowed in HPGL"));
    }
    if text.len() > 200_000_000 {
        return Err("file too large".into());
    }
    Ok(())
}

/// Pieces of at most PIECE bytes, each ending right after a `;` (a single command longer than PIECE stays whole)
pub fn pieces(text: &str) -> Vec<&str> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    while start < b.len() {
        let end_max = (start + PIECE).min(b.len());
        // last `;` inside the window
        let mut end = (start..end_max).rev().find(|&i| b[i] == b';').map(|i| i + 1);
        if end.is_none() {
            // one long command: up to its `;` (or the end)
            end = Some((end_max..b.len()).find(|&i| b[i] == b';').map_or(b.len(), |i| i + 1));
        }
        let e = end.unwrap();
        out.push(&text[start..e]);
        start = e;
    }
    out
}

/// What the window is told during sending
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub sent: usize,
    pub total: usize,
    /// the plotter asked to wait (XOFF / no CTS)
    pub waiting: bool,
}

struct FlowState {
    flow: Flow,
    xoff: bool,
}

impl FlowState {
    fn ready(&mut self, port: &mut dyn PlotPort) -> bool {
        let mut buf = [0u8; 256];
        loop {
            let n = port.incoming(&mut buf);
            if n == 0 {
                break;
            }
            if self.flow == Flow::Software {
                for &c in &buf[..n] {
                    if c == XOFF {
                        self.xoff = true;
                    } else if c == XON {
                        self.xoff = false;
                    }
                }
            }
            if n < buf.len() {
                break;
            }
        }
        match self.flow {
            Flow::None => true,
            Flow::Software => !self.xoff,
            Flow::Hardware => port.cts(),
        }
    }
}

/// Send `text` (checked with check_hpgl before). `stop` is looked at before every piece; `report` gets the progress.
/// `pause` = how long to wait between looks while the plotter is not ready.
pub fn send(port: &mut dyn PlotPort, text: &str, flow: Flow, stop: &AtomicBool, pause: Duration, report: &mut dyn FnMut(Progress)) -> std::io::Result<Outcome> {
    let total = text.len();
    let mut st = FlowState { flow, xoff: false };
    let mut sent = 0;
    let mut waiting = false;
    report(Progress { sent, total, waiting });
    for piece in pieces(text) {
        loop {
            if stop.load(Ordering::SeqCst) {
                return Ok(Outcome::Stopped { pen_up: pen_up(port, &mut st, pause) });
            }
            if st.ready(port) {
                break;
            }
            if !waiting {
                waiting = true;
                report(Progress { sent, total, waiting });
            }
            std::thread::sleep(pause);
        }
        port.send(piece.as_bytes())?;
        sent += piece.len();
        waiting = false;
        report(Progress { sent, total, waiting });
    }
    Ok(Outcome::Done)
}

/// After a stop: knife up, if the plotter takes it within PU_WAIT
fn pen_up(port: &mut dyn PlotPort, st: &mut FlowState, pause: Duration) -> bool {
    let t0 = Instant::now();
    loop {
        if st.ready(port) {
            return port.send(b"PU;").is_ok();
        }
        if t0.elapsed() >= PU_WAIT {
            return false;
        }
        std::thread::sleep(pause);
    }
}

// ---------------------------------------------------------------- the one sending job of the program

static STOP: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
/// port of the running send (to refuse a machine connection on it)
static PORT: Mutex<String> = Mutex::new(String::new());

pub fn busy() -> bool {
    BUSY.load(Ordering::SeqCst)
}

pub fn busy_port() -> Option<String> {
    if !busy() {
        return None;
    }
    PORT.lock().ok().map(|p| p.clone())
}

pub fn request_stop() {
    STOP.store(true, Ordering::SeqCst);
}

/// Program closes: stop and wait a moment, so the last piece is complete and `PU;` goes out
pub fn stop_and_wait(max: Duration) {
    if !busy() {
        return;
    }
    request_stop();
    let t0 = Instant::now();
    while busy() && t0.elapsed() < max {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Take the sending job; Err when one runs already
pub fn begin(port: &str) -> Result<(), String> {
    if BUSY.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return Err("plotter-busy".into());
    }
    STOP.store(false, Ordering::SeqCst);
    if let Ok(mut p) = PORT.lock() {
        *p = port.to_string();
    }
    Ok(())
}

pub fn end() {
    BUSY.store(false, Ordering::SeqCst);
}

pub fn stop_flag() -> &'static AtomicBool {
    &STOP
}

/// A real serial port: no driver flow control (done in `send`), DTR and RTS on (the plotter sees a ready computer)
pub struct SerialPlot(pub Box<dyn serialport::SerialPort>);

impl SerialPlot {
    pub fn open(name: &str, baud: u32) -> Result<SerialPlot, String> {
        let mut port = serialport::new(name, baud)
            .timeout(Duration::from_millis(20))
            .flow_control(serialport::FlowControl::None)
            .open()
            .map_err(|e| e.to_string())?;
        let _ = port.write_data_terminal_ready(true);
        let _ = port.write_request_to_send(true);
        Ok(SerialPlot(port))
    }
}

impl PlotPort for SerialPlot {
    fn send(&mut self, b: &[u8]) -> std::io::Result<()> {
        self.0.write_all(b)?;
        self.0.flush()
    }
    fn incoming(&mut self, buf: &mut [u8]) -> usize {
        match self.0.bytes_to_read() {
            Ok(0) | Err(_) => 0,
            Ok(_) => self.0.read(buf).unwrap_or(0),
        }
    }
    fn cts(&mut self) -> bool {
        self.0.read_clear_to_send().unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Fake plotter: records what arrives; `script` gives bytes it sends back before piece n; `cts` per look
    struct Fake {
        got: Vec<u8>,
        pieces: usize,
        replies: VecDeque<(usize, Vec<u8>)>,
        cts: VecDeque<bool>,
        cts_default: bool,
        stop_after: Option<(usize, &'static AtomicBool)>,
        looks: usize,
    }

    impl Fake {
        fn new() -> Fake {
            Fake { got: Vec::new(), pieces: 0, replies: VecDeque::new(), cts: VecDeque::new(), cts_default: true, stop_after: None, looks: 0 }
        }
    }

    impl PlotPort for Fake {
        fn send(&mut self, b: &[u8]) -> std::io::Result<()> {
            self.got.extend_from_slice(b);
            self.pieces += 1;
            if let Some((n, flag)) = self.stop_after {
                if self.pieces == n {
                    flag.store(true, Ordering::SeqCst);
                }
            }
            Ok(())
        }
        fn incoming(&mut self, buf: &mut [u8]) -> usize {
            self.looks += 1;
            match self.replies.front() {
                Some((at, _)) if *at <= self.pieces => {
                    let (_, r) = self.replies.pop_front().unwrap();
                    buf[..r.len()].copy_from_slice(&r);
                    r.len()
                }
                _ => 0,
            }
        }
        fn cts(&mut self) -> bool {
            self.cts.pop_front().unwrap_or(self.cts_default)
        }
    }

    fn job(n: usize) -> String {
        let mut s = String::from("IN;SP1;");
        for i in 0..n {
            s += &format!("PU{},{};PD{},{};", i * 40, 0, i * 40 + 400, 400);
        }
        s + "PU;"
    }

    const P: Duration = Duration::from_millis(0);

    #[test]
    fn pieces_end_after_a_command() {
        let t = job(30);
        let ps = pieces(&t);
        assert_eq!(ps.concat(), t);
        for p in &ps {
            assert!(p.len() <= PIECE, "{p}");
            assert!(p.ends_with(';'), "{p}");
        }
        // a command longer than one piece stays whole
        let long = format!("IN;PD{};PU;", (0..40).map(|i| format!("{i},{i}")).collect::<Vec<_>>().join(","));
        let ps = pieces(&long);
        assert_eq!(ps.concat(), long);
        assert!(ps.iter().all(|p| p.ends_with(';')));
        assert!(ps.iter().any(|p| p.len() > PIECE));
        assert_eq!(pieces(""), Vec::<&str>::new());
        assert_eq!(pieces("IN;PU"), vec!["IN;", "PU"]);
    }

    #[test]
    fn sends_everything_and_reports() {
        let t = job(20);
        let mut f = Fake::new();
        let stop = AtomicBool::new(false);
        let mut seen = Vec::new();
        let r = send(&mut f, &t, Flow::None, &stop, P, &mut |p| seen.push(p)).unwrap();
        assert_eq!(r, Outcome::Done);
        assert_eq!(f.got, t.as_bytes());
        assert_eq!(seen.first().unwrap().sent, 0);
        assert_eq!(seen.last().unwrap().sent, t.len());
        assert!(seen.windows(2).all(|w| w[1].sent >= w[0].sent));
    }

    #[test]
    fn stop_ends_after_a_whole_command_and_lifts_the_knife() {
        let t = job(50);
        let stop: &'static AtomicBool = Box::leak(Box::new(AtomicBool::new(false)));
        let mut f = Fake::new();
        f.stop_after = Some((3, stop));
        let r = send(&mut f, &t, Flow::None, stop, P, &mut |_| {}).unwrap();
        assert_eq!(r, Outcome::Stopped { pen_up: true });
        let got = String::from_utf8(f.got.clone()).unwrap();
        // three pieces, then PU; – nothing more of the file
        let three: String = pieces(&t)[..3].concat();
        assert_eq!(got, three + "PU;");
        assert!(got.len() < t.len());
    }

    #[test]
    fn stop_before_the_first_piece_sends_only_pen_up() {
        let stop = AtomicBool::new(true);
        let mut f = Fake::new();
        let r = send(&mut f, &job(5), Flow::Software, &stop, P, &mut |_| {}).unwrap();
        assert_eq!(r, Outcome::Stopped { pen_up: true });
        assert_eq!(f.got, b"PU;");
    }

    #[test]
    fn xoff_waits_until_xon() {
        let t = job(20);
        let mut f = Fake::new();
        // after piece 2 the plotter says XOFF, a bit later XON
        f.replies.push_back((2, vec![XOFF]));
        f.replies.push_back((2, vec![b'x']));
        f.replies.push_back((2, vec![XON]));
        let stop = AtomicBool::new(false);
        let mut seen = Vec::new();
        let r = send(&mut f, &t, Flow::Software, &stop, P, &mut |p| seen.push(p)).unwrap();
        assert_eq!(r, Outcome::Done);
        assert_eq!(f.got, t.as_bytes());
        // it waited at 2 pieces
        let at2: usize = pieces(&t)[..2].iter().map(|p| p.len()).sum();
        assert!(seen.iter().any(|p| p.waiting && p.sent == at2), "{seen:?}");
    }

    #[test]
    fn xoff_is_ignored_without_software_flow() {
        let t = job(10);
        let mut f = Fake::new();
        f.replies.push_back((1, vec![XOFF]));
        let stop = AtomicBool::new(false);
        let r = send(&mut f, &t, Flow::None, &stop, P, &mut |_| {}).unwrap();
        assert_eq!(r, Outcome::Done);
        assert_eq!(f.got, t.as_bytes());
    }

    #[test]
    fn stop_works_while_the_plotter_says_wait() {
        // XOFF and never XON: Stop must still end it; PU; cannot go out (plotter not ready) – reported as such
        let t = job(20);
        let stop: &'static AtomicBool = Box::leak(Box::new(AtomicBool::new(false)));
        let mut f = Fake::new();
        f.replies.push_back((1, vec![XOFF]));
        let handle = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            stop.store(true, Ordering::SeqCst);
        });
        let r = send(&mut f, &t, Flow::Software, stop, Duration::from_millis(1), &mut |_| {}).unwrap();
        handle.join().unwrap();
        assert_eq!(r, Outcome::Stopped { pen_up: false });
        assert_eq!(f.got, pieces(&t)[0].as_bytes());
    }

    #[test]
    fn hardware_flow_waits_for_cts() {
        let t = job(5);
        let mut f = Fake::new();
        f.cts = VecDeque::from(vec![false, false, false, true]);
        let stop = AtomicBool::new(false);
        let mut seen = Vec::new();
        let r = send(&mut f, &t, Flow::Hardware, &stop, P, &mut |p| seen.push(p)).unwrap();
        assert_eq!(r, Outcome::Done);
        assert_eq!(f.got, t.as_bytes());
        assert!(seen[1].waiting && seen[1].sent == 0);
    }

    #[test]
    fn only_our_hpgl_goes_out() {
        assert!(check_hpgl("IN;SP1;PU0,0;PD400,-40;PU;").is_ok());
        assert!(check_hpgl("IN;\r\nPU;").is_ok());
        assert!(check_hpgl("G21\nG0 X0").is_err());
        assert!(check_hpgl("IN;LBhello\u{3};").is_err());
        assert!(check_hpgl("IN;PU0,0;ESC\u{1b}").is_err());
        assert!(check_hpgl("IN;(x)").is_err());
        assert_eq!(Flow::parse("software"), Ok(Flow::Software));
        assert!(Flow::parse("x").is_err());
    }

    #[test]
    fn one_send_at_a_time() {
        // (only this test touches the global job)
        assert!(begin("/dev/fake").is_ok());
        assert_eq!(busy_port().as_deref(), Some("/dev/fake"));
        assert!(begin("/dev/other").is_err());
        request_stop();
        assert!(stop_flag().load(Ordering::SeqCst));
        end();
        assert!(!busy());
        assert!(begin("/dev/fake").is_ok());
        // a new send starts with the stop flag cleared
        assert!(!stop_flag().load(Ordering::SeqCst));
        end();
        stop_and_wait(Duration::from_millis(10));
    }
}
