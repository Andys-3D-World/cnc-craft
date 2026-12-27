//! SCHEIN-GRBL FÜR DIE TESTS DER ABLÄUFE (probeio.rs): fährt wirklich (in der Zeit, schneller als echt), meldet den
//! Taster (Pn:P) nach einer Form, kennt Jog ($J=), G0/G53/G90/G91, G10 L20 P0, G54–G59, $G, $H, $X, Halt, Jog-Abbruch und
//! Reset (Alarm bei Reset während einer Fahrt), Overrides 0x90–0x9D (Ov: im Status nach dem ersten). Jede Zeile und jedes
//! Echtzeit-Byte außer „?“ steht in `log` ("<!>", "<~>", "<0x85>", "<0x18>", "<0x91>"). Keine echte Maschine.
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct FakeReader(pub Receiver<u8>);
impl Read for FakeReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut n = 0;
        if let Ok(b) = self.0.recv_timeout(Duration::from_millis(5)) {
            buf[0] = b;
            n = 1;
            while n < buf.len() {
                match self.0.try_recv() {
                    Ok(b) => {
                        buf[n] = b;
                        n += 1;
                    }
                    Err(_) => break,
                }
            }
        }
        Ok(n)
    }
}
pub struct FakeWriter(pub Sender<u8>);
impl Write for FakeWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        for b in buf {
            self.0.send(*b).map_err(|_| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "board gone"))?;
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
struct Mv {
    to: [f64; 3],
    feed: f64,
    jog: bool,
}

/// Einstellungen des Schein-Boards nach dem Start ($$)
pub const DEFAULT_SETTINGS: &str = "$22=1\r\n$23=0\r\n$27=1.000\r\n$32=0\r\n$130=300.000\r\n$131=200.000\r\n$132=80.000\r\n";

pub type Contact = Box<dyn Fn([f64; 3]) -> bool + Send>;

pub struct Sim {
    pub pos: [f64; 3],
    pub wco: [[f64; 3]; 6],
    pub wcs: usize,
    pub abs: bool,
    /// G20: Achswerte in Zoll, bis G21 kommt
    pub inch: bool,
    /// "Idle", "Jog", "Run", "Hold", "Alarm", "Home", "Check"
    pub state: &'static str,
    queue: VecDeque<Mv>,
    cur: Option<(Mv, [f64; 3], Instant)>,
    /// so viel schneller als echt
    pub speed: f64,
    pub contact: Contact,
    /// fester Körper: eine Fahrt, die in den Kontakt hineinfährt, bleibt genau an der Berührung stehen (wie ein Fräser auf
    /// der Platte), bis Jog-Abbruch, Halt oder Reset sie beendet. So hängt die gemessene Höhe nicht davon ab, wie schnell
    /// der Testrechner gerade die Statusberichte abholt. Fahrten, die schon im Kontakt beginnen, sind frei (Wegfahren)
    pub solid: bool,
    /// die laufende Fahrt steht an der Berührung (nur mit `solid`)
    stuck: bool,
    /// Z-Richtung falsch ($3): Z− fährt nach oben
    pub invert_z: bool,
    pub settings: String,
    homing: Option<Instant>,
    /// so lange dauert eine Referenzfahrt
    pub home_ms: u64,
    /// klassisches GRBL: während der Referenzfahrt kommt auf „?“ nichts
    pub home_silent: bool,
    /// bis dahin kommt auf „?“ nichts (langsame Verbindung)
    pub quiet: Option<Instant>,
    out: Vec<String>,
    /// Programm-Zustand für $G: Spindel ("M5", "M3", "M4"), Drehzahl, Kühlung an (M8)
    spin: (&'static str, f64, bool),
    /// Overrides Vorschub, Eilgang, Spindel (%); im Status erst nach dem ersten Override-Byte (Ov:…)
    pub ov: [i32; 3],
    ov_seen: bool,
    /// feste Antworten auf ganze Befehle (z. B. grblHAL `$ES`), vor allem anderen geprüft
    pub canned: Vec<(String, String)>,
}

impl Sim {
    fn end_pos(&self) -> [f64; 3] {
        self.queue.back().map(|m| m.to).or(self.cur.map(|c| c.0.to)).unwrap_or(self.pos)
    }
    fn moving(&self) -> bool {
        matches!(self.state, "Jog" | "Run" | "Home")
    }
    fn status(&self) -> String {
        let st = if self.state == "Hold" { "Hold:0" } else { self.state };
        let f = |a: [f64; 3]| format!("{:.3},{:.3},{:.3}", a[0], a[1], a[2]);
        let pn = if (self.contact)(self.pos) { "|Pn:P" } else { "" };
        let ov = if self.ov_seen { format!("|Ov:{},{},{}", self.ov[0], self.ov[1], self.ov[2]) } else { String::new() };
        format!("<{st}|MPos:{}|FS:0,0{pn}|WCO:{}{ov}>\r\n", f(self.pos), f(self.wco[self.wcs]))
    }
    /// Bewegung weiterrechnen
    fn advance(&mut self) {
        if let Some(t) = self.homing {
            if t.elapsed() > Duration::from_millis(self.home_ms) {
                self.homing = None;
                self.pos = [0.0, 0.0, 0.0];
                self.state = "Idle";
                self.out.push("ok\r\n".into());
            }
            return;
        }
        if self.state == "Hold" || self.state == "Alarm" {
            return;
        }
        loop {
            if self.stuck && self.cur.is_some() {
                return;
            }
            self.stuck = false;
            if self.cur.is_none() {
                match self.queue.pop_front() {
                    Some(m) => self.cur = Some((m, self.pos, Instant::now())),
                    None => {
                        if self.moving() {
                            self.state = "Idle";
                        }
                        return;
                    }
                }
            }
            let (m, from, t0) = self.cur.unwrap();
            self.state = if m.jog { "Jog" } else { "Run" };
            let d = ((m.to[0] - from[0]).powi(2) + (m.to[1] - from[1]).powi(2) + (m.to[2] - from[2]).powi(2)).sqrt();
            let v = (m.feed / 60.0 * self.speed).max(1e-6);
            let s = t0.elapsed().as_secs_f64() * v;
            let done = s >= d;
            let k = if done { 1.0 } else { s / d };
            let next = [from[0] + (m.to[0] - from[0]) * k, from[1] + (m.to[1] - from[1]) * k, from[2] + (m.to[2] - from[2]) * k];
            if self.solid && !(self.contact)(self.pos) && (self.contact)(next) {
                self.pos = self.first_touch(self.pos, next);
                self.stuck = true;
                return;
            }
            self.pos = next;
            if done {
                self.cur = None;
                continue;
            }
            return;
        }
    }
    /// erste Stelle mit Kontakt auf der Strecke a → b (a ohne, b mit Kontakt), durch Halbieren
    fn first_touch(&self, a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        let (mut lo, mut hi) = (0.0, 1.0);
        let at = |k: f64| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
        for _ in 0..60 {
            let mid = (lo + hi) / 2.0;
            if (self.contact)(at(mid)) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        at(hi)
    }
    /// Fahrt sofort anhalten (Abbremsen vernachlässigt)
    fn halt(&mut self) {
        self.advance();
        self.cur = None;
        self.stuck = false;
        self.queue.clear();
    }
    fn line(&mut self, l: &str) -> String {
        let up = l.to_uppercase();
        if let Some((_, r)) = self.canned.iter().find(|(k, _)| k.eq_ignore_ascii_case(l.trim())) {
            return r.clone();
        }
        if self.state == "Alarm" && !up.starts_with('$') {
            return "error:9\r\n".into();
        }
        if self.homing.is_some() {
            return "error:9\r\n".into();
        }
        // Prüfmodus ($C): Zeilen nur beantworten, nichts fährt; „G999“ steht hier für eine Zeile, die GRBL ablehnt. Das zweite
        // $C startet die Steuerung neu
        if up == "$C" {
            if self.state == "Check" {
                (self.state, self.wcs, self.abs) = ("Idle", 0, true);
                return "[MSG:Disabled]\r\nok\r\n\r\nGrbl 1.1h ['$' for help]\r\n".into();
            }
            if self.state != "Idle" {
                return "error:8\r\n".into();
            }
            self.state = "Check";
            return "[MSG:Enabled]\r\nok\r\n".into();
        }
        if self.state == "Check" {
            return if up.contains("G999") { "error:20\r\n" } else { "ok\r\n" }.into();
        }
        // Einstellung schreiben ($n=v): nur bekannte Nummern (sonst error:3 wie GRBL); $RST=… setzt auf die Startwerte
        if let Some((k, v)) = l.split_once('=') {
            let k = k.trim().to_uppercase();
            let k = k.as_str();
            if k == "$RST" {
                if v == "$" || v == "*" {
                    self.settings = DEFAULT_SETTINGS.into();
                }
                return "ok\r\n".into();
            }
            if k.len() > 1 && k.starts_with('$') && k[1..].bytes().all(|b| b.is_ascii_digit()) {
                let head = format!("{k}=");
                let mut found = false;
                let lines: Vec<String> = self
                    .settings
                    .split("\r\n")
                    .filter(|l| !l.is_empty())
                    .map(|l| {
                        if l.starts_with(&head) {
                            found = true;
                            format!("{head}{}", v.trim())
                        } else {
                            l.to_string()
                        }
                    })
                    .collect();
                if !found {
                    return "error:3\r\n".into();
                }
                self.settings = lines.iter().map(|l| format!("{l}\r\n")).collect();
                return "ok\r\n".into();
            }
        }
        match up.as_str() {
            "$$" => return format!("{}ok\r\n", self.settings),
            "$I" => return "[VER:1.1h.20190825:]\r\n[OPT:VNMZL,15,128]\r\nok\r\n".into(),
            "$G" => {
                let d = if self.abs { "G90" } else { "G91" };
                let (m, sp, cool) = self.spin;
                let c = if cool { "M8" } else { "M9" };
                let u = if self.inch { "G20" } else { "G21" };
                return format!("[GC:G0 G5{} G17 {u} {d} G94 {m} {c} T0 F0 S{sp}]\r\nok\r\n", 4 + self.wcs);
            }
            "$X" => {
                if self.state == "Alarm" {
                    self.state = "Idle";
                }
                return "[MSG:Caution: Unlocked]\r\nok\r\n".into();
            }
            "$H" | "$HX" | "$HY" | "$HZ" => {
                self.state = "Home";
                self.homing = Some(Instant::now());
                return String::new();
            }
            _ => {}
        }
        let (jog, body) = match up.strip_prefix("$J=") {
            Some(b) => (true, b.to_string()),
            None => (false, up.clone()),
        };
        let words: Vec<(char, f64)> = body
            .split_whitespace()
            .filter_map(|w| {
                let mut c = w.chars();
                let a = c.next()?;
                Some((a, c.as_str().parse::<f64>().ok()?))
            })
            .collect();
        let g = |n: f64| words.iter().any(|(a, v)| *a == 'G' && (*v - n).abs() < 1e-9);
        let mw = |n: f64| words.iter().any(|(a, v)| *a == 'M' && (*v - n).abs() < 1e-9);
        if let Some((_, v)) = words.iter().find(|(a, _)| *a == 'S') {
            self.spin.1 = *v;
        }
        for (n, m) in [(3.0, "M3"), (4.0, "M4"), (5.0, "M5")] {
            if mw(n) {
                self.spin.0 = m;
            }
        }
        if mw(8.0) {
            self.spin.2 = true;
        }
        if mw(9.0) {
            self.spin.2 = false;
        }
        if let Some(w) = (54..=59).find(|n| g(*n as f64)) {
            self.wcs = w - 54;
        }
        let mut rel = !self.abs;
        if g(90.0) {
            rel = false;
        }
        if g(91.0) {
            rel = true;
        }
        if !jog {
            if g(90.0) {
                self.abs = true;
            }
            if g(91.0) {
                self.abs = false;
            }
        }
        let inch = if g(20.0) { true } else { self.inch && !g(21.0) };
        if !jog {
            self.inch = inch;
        }
        let axis = |c: char| words.iter().find(|(a, _)| *a == c).map(|(_, v)| if inch { *v * 25.4 } else { *v });
        if g(10.0) {
            for (i, c) in ['X', 'Y', 'Z'].iter().enumerate() {
                if let Some(v) = axis(*c) {
                    self.wco[self.wcs][i] = self.pos[i] - v;
                }
            }
            return "ok\r\n".into();
        }
        let has_axes = ['X', 'Y', 'Z'].iter().any(|c| axis(*c).is_some());
        if !has_axes {
            return "ok\r\n".into();
        }
        let mut to = self.end_pos();
        let wco = self.wco[self.wcs];
        for (i, c) in ['X', 'Y', 'Z'].iter().enumerate() {
            if let Some(mut v) = axis(*c) {
                if i == 2 && self.invert_z && rel {
                    v = -v;
                }
                to[i] = if g(53.0) { v } else if rel { to[i] + v } else { wco[i] + v };
            }
        }
        let feed = if jog { axis('F').unwrap_or(100.0) } else if g(0.0) { 3000.0 } else { axis('F').unwrap_or(500.0) };
        self.queue.push_back(Mv { to, feed, jog });
        if self.state == "Idle" {
            self.state = if jog { "Jog" } else { "Run" };
        }
        "ok\r\n".into()
    }
}

/// Das Schein-Board: `log` = was ankam, `sim` = Lage und Zustand (die Tests dürfen hineingreifen)
pub struct Board {
    pub log: Arc<Mutex<Vec<String>>>,
    pub sim: Arc<Mutex<Sim>>,
    alarm: Sender<i32>,
}

impl Board {
    /// startet das Board; gibt Leser und Schreiber für `Link::attach`
    pub fn start(pos: [f64; 3], wco: [f64; 3], contact: Contact) -> (Board, Box<dyn Read + Send>, Box<dyn Write + Send>) {
        let (to_board, board_in) = channel::<u8>();
        let (board_out, from_board) = channel::<u8>();
        let (alarm_tx, alarm_rx) = channel::<i32>();
        let log = Arc::new(Mutex::new(Vec::new()));
        let sim = Arc::new(Mutex::new(Sim {
            pos,
            wco: [wco; 6],
            wcs: 0,
            abs: true,
            inch: false,
            state: "Idle",
            queue: VecDeque::new(),
            cur: None,
            // der Rechner bei GitHub (Windows) kommt bei zehnfachem Tempo mit dem Anhalten nicht nach
            speed: if cfg!(windows) { 2.0 } else { 10.0 },
            contact,
            solid: false,
            stuck: false,
            invert_z: false,
            settings: DEFAULT_SETTINGS.into(),
            homing: None,
            home_ms: 300,
            home_silent: false,
            quiet: None,
            out: vec![],
            spin: ("M5", 0.0, false),
            ov: [100; 3],
            ov_seen: false,
            canned: vec![],
        }));
        let (lg, sm) = (log.clone(), sim.clone());
        std::thread::spawn(move || {
            let send = |s: &str| {
                for b in s.bytes() {
                    if board_out.send(b).is_err() {
                        return false;
                    }
                }
                true
            };
            send("Grbl 1.1h ['$' for help]\r\n");
            let mut line = Vec::new();
            loop {
                let r = board_in.recv_timeout(Duration::from_millis(1));
                let mut out = String::new();
                {
                    let mut s = sm.lock().unwrap();
                    s.advance();
                    if let Ok(code) = alarm_rx.try_recv() {
                        s.halt();
                        s.state = "Alarm";
                        out.push_str(&format!("ALARM:{code}\r\n"));
                    }
                    match r {
                        Ok(b'?') if s.homing.is_some() && s.home_silent => {}
                        Ok(b'?') if s.quiet.is_some_and(|t| Instant::now() < t) => {}
                        Ok(b'?') => out.push_str(&s.status()),
                        Ok(b'!') => {
                            lg.lock().unwrap().push("<!>".into());
                            if s.state == "Jog" {
                                s.halt();
                                s.state = "Idle";
                            } else if s.state == "Run" {
                                s.advance();
                                if let Some((m, _, _)) = s.cur.take() {
                                    s.queue.push_front(m);
                                }
                                s.state = "Hold";
                            }
                        }
                        Ok(b'~') => {
                            lg.lock().unwrap().push("<~>".into());
                            if s.state == "Hold" {
                                s.state = "Run";
                            }
                        }
                        Ok(0x85) => {
                            lg.lock().unwrap().push("<0x85>".into());
                            if s.state == "Jog" {
                                s.halt();
                                s.state = "Idle";
                            }
                        }
                        Ok(0x18) => {
                            lg.lock().unwrap().push("<0x18>".into());
                            let alarm = s.moving() || s.state == "Hold";
                            s.halt();
                            s.homing = None;
                            s.abs = true;
                            s.wcs = 0;
                            if alarm {
                                s.state = "Alarm";
                                out.push_str("ALARM:3\r\n");
                            } else if s.state != "Alarm" {
                                s.state = "Idle";
                            }
                            out.push_str("Grbl 1.1h ['$' for help]\r\n");
                        }
                        Ok(b'\n') => {
                            let l = String::from_utf8_lossy(&line).trim().to_string();
                            line.clear();
                            lg.lock().unwrap().push(l.clone());
                            let a = s.line(&l);
                            out.push_str(&a);
                        }
                        // Overrides (0x90–0x9D): wie GRBL 1.1 – 100 %, ±10, ±1, Eilgang 100/50/25, Grenzen 10 … 200
                        Ok(b @ 0x90..=0x9D) => {
                            lg.lock().unwrap().push(format!("<0x{b:x}>"));
                            s.ov_seen = true;
                            let lim = |v: i32| v.clamp(10, 200);
                            match b {
                                0x90 => s.ov[0] = 100,
                                0x91 => s.ov[0] = lim(s.ov[0] + 10),
                                0x92 => s.ov[0] = lim(s.ov[0] - 10),
                                0x93 => s.ov[0] = lim(s.ov[0] + 1),
                                0x94 => s.ov[0] = lim(s.ov[0] - 1),
                                0x95 => s.ov[1] = 100,
                                0x96 => s.ov[1] = 50,
                                0x97 => s.ov[1] = 25,
                                0x99 => s.ov[2] = 100,
                                0x9a => s.ov[2] = lim(s.ov[2] + 10),
                                0x9b => s.ov[2] = lim(s.ov[2] - 10),
                                0x9c => s.ov[2] = lim(s.ov[2] + 1),
                                0x9d => s.ov[2] = lim(s.ov[2] - 1),
                                _ => {}
                            }
                        }
                        Ok(b) if b >= 0x80 => {}
                        Ok(b) => line.push(b),
                        Err(RecvTimeoutError::Disconnected) => break,
                        Err(_) => {}
                    }
                    for o in s.out.drain(..) {
                        out.push_str(&o);
                    }
                }
                if !out.is_empty() && !send(&out) {
                    break;
                }
            }
        });
        (Board { log, sim, alarm: alarm_tx }, Box::new(FakeReader(from_board)), Box::new(FakeWriter(to_board)))
    }

    /// Alarm auslösen (z. B. Endschalter): Fahrt weg, ALARM:n
    pub fn raise_alarm(&self, code: i32) {
        let _ = self.alarm.send(code);
    }

    pub fn lines(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    pub fn pos(&self) -> [f64; 3] {
        self.sim.lock().unwrap().pos
    }
    pub fn wco(&self) -> [f64; 3] {
        let s = self.sim.lock().unwrap();
        s.wco[s.wcs]
    }
}
