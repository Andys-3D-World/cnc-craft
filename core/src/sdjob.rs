//! JOB FROM THE SD CARD: put the finished G-code on the board's card and run it from there. A break in the WLAN then
//! no longer stops the work, because the board reads the file itself.
//!
//! Two separate steps, so that nothing starts by itself: `upload` writes the file and reads it back, and only a click of
//! its own starts it (machine.rs, `run_card`). It works over the web interface the ESP32 boards have anyway (/upload), so
//! only with a machine connected over the network.
//!
//! Sources: Grbl_ESP32 as Makerbase ships it (MKS-DLC32-FIRMWARE: WebServer.cpp, WebSettings.cpp, Protocol.cpp),
//! FluidNC (WebUIServer.cpp, FileCommands.cpp) and grblHAL (Plugin_WebUI, Plugin_SD_card).
use crate::grbl::{clean_line, is_tool_change};
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

/// Always the same file: it is ours, so it may be overwritten, and the card does not fill up
pub const FILE: &str = "/cnccraft.nc";
const BOUNDARY: &str = "----CNCCraftJob7d1f0c";
/// Nothing moves for so long: the board is gone
const SILENCE: Duration = Duration::from_secs(20);
/// The longest answer read (the file coming back)
const MAX_ANSWER: usize = 64 * 1024 * 1024;

/// What lands on the card: the same cleaned lines a normal job sends. Err = "empty" or "toolchange:<line number>"
pub fn file_text(lines: &[String]) -> Result<(String, usize), String> {
    let (mut out, mut n) = (String::new(), 0);
    for (i, l) in lines.iter().enumerate() {
        let Some(c) = clean_line(l) else { continue };
        // the computer is needed to change the tool (and may not be there any more)
        if is_tool_change(&c) { return Err(format!("toolchange:{}", i + 1)); }
        out.push_str(&c);
        out.push('\n');
        n += 1;
    }
    if n == 0 { return Err("empty".into()); }
    Ok((out, n))
}

/// The line that starts our file, for the firmware the board reported
#[allow(dead_code)] // the native program starts files with other names too (run_line_of)
pub fn run_line(firmware: &str) -> String {
    run_line_of(firmware, FILE)
}

/// The line that starts the file `path` ("/name.nc", only names sdfiles.rs `startable` lets through)
pub fn run_line_of(firmware: &str, path: &str) -> String {
    let f = firmware.to_lowercase();
    if f.contains("grblhal") { format!("$F={path}") }
    else if f.contains("fluidnc") { format!("$SD/Run={path}") }
    else { format!("[ESP220]{path}") } // Grbl_ESP32 and the MKS boards
}

/// Host of a network target ("tcp://192.168.1.20:23" -> "192.168.1.20"); None for a USB port
pub fn host_of(target: &str) -> Option<String> {
    let a = target.strip_prefix("tcp://")?.trim();
    let h = match a.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() => h,
        _ => a,
    };
    (!h.is_empty()).then(|| h.to_string())
}

/// The form the web interfaces of all three firmwares send: directory, size and file
fn form(file: &str, body: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(body.len() + 600);
    let mut field = |name: &str, value: &str| {
        o.extend_from_slice(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
    };
    field("path", match file.rfind('/') { Some(i) if i > 0 => &file[..i], _ => "/" });
    // the board compares this size with what has arrived on the card
    field(&format!("{file}S"), &body.len().to_string());
    o.extend_from_slice(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"myfile[]\"; filename=\"{file}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
    o.extend_from_slice(body);
    o.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    o
}

pub struct Answer {
    pub code: u16,
    pub body: Vec<u8>,
    /// everything the board announced has arrived (false = the line broke in the middle)
    #[allow(dead_code)] // the native program (sdfiles.rs)
    pub whole: bool,
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Take "Transfer-Encoding: chunked" apart
fn dechunk(data: &[u8]) -> Vec<u8> {
    let (mut out, mut rest) = (Vec::new(), data);
    while let Some(e) = find(rest, b"\r\n") {
        let Ok(n) = usize::from_str_radix(String::from_utf8_lossy(&rest[..e]).split(';').next().unwrap_or("").trim(), 16) else { break };
        let from = e + 2;
        if n == 0 || from >= rest.len() { break; }
        let to = (from + n).min(rest.len());
        out.extend_from_slice(&rest[from..to]);
        rest = rest.get(to + 2..).unwrap_or(&[]);
    }
    out
}

/// One request to the board's web interface. `sent` hears the bytes sent, `got` (arrived, announced), and `cancel` is asked
/// at least five times a second: true ends it at once with "cancelled" (the connection is closed).
#[allow(clippy::too_many_arguments)]
pub fn request(host: &str, port: u16, head: &str, body: &[u8], wait: Duration, sent_fn: &dyn Fn(usize), got: &dyn Fn(usize, usize), cancel: &dyn Fn() -> bool) -> Result<Answer, String> {
    let addr = (host, port).to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("bad-url")?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).map_err(|e| e.to_string())?;
    let _ = s.set_nodelay(true);
    let _ = s.set_write_timeout(Some(Duration::from_millis(200)));
    let _ = s.set_read_timeout(Some(Duration::from_millis(200)));
    let waiting = |e: &std::io::Error| matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted);
    s.write_all(head.as_bytes()).map_err(|e| e.to_string())?;
    let (mut sent, mut last) = (0, Instant::now());
    while sent < body.len() {
        if cancel() { return Err("cancelled".into()); }
        match s.write(&body[sent..(sent + 4096).min(body.len())]) {
            Ok(n) if n > 0 => {
                sent += n;
                last = Instant::now();
                sent_fn(sent);
            }
            Err(e) if waiting(&e) => {
                if last.elapsed() > SILENCE { return Err("no-answer".into()); }
            }
            // a board that refuses the file closes the line in the middle: its answer is read below
            _ => break,
        }
    }
    let (mut buf, mut chunk) = (Vec::new(), [0u8; 16384]);
    last = Instant::now();
    let mut want: Option<(usize, usize)> = None; // (start of the body, its length)
    loop {
        if cancel() { return Err("cancelled".into()); }
        match s.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => { buf.extend_from_slice(&chunk[..n]); last = Instant::now(); }
            Err(e) if waiting(&e) => {
                if last.elapsed() > wait { break; }
            }
            Err(_) => break,
        }
        if want.is_none() {
            if let Some(h) = find(&buf, b"\r\n\r\n") {
                let t = String::from_utf8_lossy(&buf[..h]).to_lowercase();
                let len = t.lines().find_map(|l| l.strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()));
                want = Some((h + 4, len.unwrap_or(usize::MAX)));
            }
        }
        if let Some((h, n)) = want {
            got(buf.len() - h, if n == usize::MAX { 0 } else { n });
            if n != usize::MAX && buf.len() >= h.saturating_add(n) { break; }
        }
        if buf.len() > MAX_ANSWER { break; }
    }
    let (h, n) = want.ok_or(if sent < body.len() { "broken" } else { "no-answer" })?;
    let head = String::from_utf8_lossy(&buf[..h]).to_string();
    let code = head.lines().next().and_then(|l| l.split_whitespace().nth(1)).and_then(|c| c.parse().ok()).unwrap_or(0);
    let raw = &buf[h..buf.len().min(h.saturating_add(n))];
    let chunked = head.to_lowercase().lines().any(|l| l.starts_with("transfer-encoding:") && l.contains("chunked"));
    let whole = if chunked { raw.ends_with(b"0\r\n\r\n") } else { n == usize::MAX || raw.len() == n };
    Ok(Answer { code, body: if chunked { dechunk(raw) } else { raw.to_vec() }, whole })
}

/// A path for an address: every part percent-encoded, the slashes stay
pub fn enc_path(path: &str) -> String {
    path.split('/').map(crate::camfetch::url_encode).collect::<Vec<_>>().join("/")
}

/// GET without a body
pub fn get(host: &str, port: u16, path: &str, got: &dyn Fn(usize, usize), cancel: &dyn Fn() -> bool) -> Result<Answer, String> {
    let head = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: CNC-Craft\r\nAccept: */*\r\nConnection: close\r\n\r\n");
    request(host, port, &head, &[], SILENCE, &|_| {}, got, cancel)
}

/// Write the text to the card. Ok(true) = read back and identical, Ok(false) = the board took it but does not let it be read back.
#[allow(dead_code)] // the native program writes other names too (upload_as)
pub fn upload(host: &str, port: u16, text: &str, progress: &dyn Fn(usize, usize)) -> Result<bool, String> {
    upload_as(host, port, FILE, text.as_bytes(), progress, &|| false)
}

/// The same with a name of its own ("/folder/name.nc", no characters that mean something in a form or an address:
/// sdfiles.rs `new_name`). `cancel` ends it at once; what is then left on the card is up to the firmware.
pub fn upload_as(host: &str, port: u16, file: &str, text: &[u8], progress: &dyn Fn(usize, usize), cancel: &dyn Fn() -> bool) -> Result<bool, String> {
    let body = form(file, text);
    let head = format!(
        "POST /upload HTTP/1.1\r\nHost: {host}\r\nUser-Agent: CNC-Craft\r\nAccept: */*\r\nConnection: close\r\nContent-Type: multipart/form-data; boundary={BOUNDARY}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    // the board answers with a list of the card, which takes a while with many files
    let a = request(host, port, &head, &body, SILENCE, &|n| progress(n, body.len()), &|_, _| {}, cancel)?;
    match a.code {
        200..=299 => {}
        401 | 403 => return Err("auth".into()),
        404 => return Err("no-card-web".into()),
        c => return Err(format!("http-{c}")),
    }
    // {"files":[…],"status":"Ok"} – "Upload failed", "No SD Card" and the like in the status line
    let reply = String::from_utf8_lossy(&a.body).to_lowercase();
    let status = reply.split("\"status\"").nth(1).and_then(|r| r.split('"').nth(1)).unwrap_or("");
    if ["fail", "error", "no sd", "not present", "busy", "cancel"].iter().any(|w| status.contains(w)) {
        return Err(format!("board:{}", status.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(60).collect::<String>()));
    }
    // read it back: Grbl_ESP32 and the MKS boards call the card /SD/, FluidNC and grblHAL /sd/
    for dir in ["/SD", "/sd"] {
        let a = match get(host, port, &format!("{dir}{}", enc_path(file)), &|_, _| {}, cancel) {
            Ok(a) => a,
            Err(e) if e == "cancelled" => return Err(e),
            Err(_) => continue,
        };
        if a.code != 200 { continue; }
        if a.body == text { return Ok(true); }
        // a page ("not found", sign-in) instead of the file says nothing about the file
        if a.body.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<') { continue; }
        return Err("verify".into());
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    fn lines(s: &str) -> Vec<String> {
        s.lines().map(String::from).collect()
    }

    #[test]
    fn the_file_holds_the_cleaned_lines() {
        let (t, n) = file_text(&lines("(Kopf)\nG21 (mm)\n\n  g90 \nG1 X1 Y2 F500 ; hin\nM5\nM30")).unwrap();
        assert_eq!(n, 5);
        assert!(t.starts_with("G21\n") && t.ends_with("M30\n") && !t.contains('(') && !t.contains(';'), "{t}");
    }

    #[test]
    fn a_job_with_a_tool_change_stays_on_the_computer() {
        assert_eq!(file_text(&lines("G21\nG0 X1\nM6 T2\nG0 X2")), Err("toolchange:3".into()));
        assert_eq!(file_text(&lines("G21\nM0 (Fraeser wechseln)")), Err("toolchange:2".into()));
        assert_eq!(file_text(&lines("(nichts)\n")), Err("empty".into()));
    }

    #[test]
    fn every_firmware_gets_its_own_start_line() {
        assert_eq!(run_line("Grbl_ESP32"), "[ESP220]/cnccraft.nc");
        assert_eq!(run_line("GRBL MKS"), "[ESP220]/cnccraft.nc");
        assert_eq!(run_line("FluidNC"), "$SD/Run=/cnccraft.nc");
        assert_eq!(run_line("grblHAL"), "$F=/cnccraft.nc");
    }

    #[test]
    fn only_a_network_target_has_a_host() {
        assert_eq!(host_of("tcp://192.168.1.20:23").as_deref(), Some("192.168.1.20"));
        assert_eq!(host_of("tcp://cnc-fraese.local").as_deref(), Some("cnc-fraese.local"));
        assert_eq!(host_of("/dev/cu.usbserial-10"), None);
        assert_eq!(host_of("tcp://"), None);
    }

    /// A board's web interface: keeps the uploaded file and gives it back at `dir`. `spoil` loses the end of the file.
    fn board(dir: &'static str, status: &'static str, spoil: bool) -> (u16, Arc<Mutex<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let file = Arc::new(Mutex::new(String::new()));
        let f2 = file.clone();
        thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { break };
                let (mut buf, mut chunk) = (Vec::new(), [0u8; 4096]);
                let (h, n) = loop {
                    let k = s.read(&mut chunk).unwrap_or(0);
                    buf.extend_from_slice(&chunk[..k]);
                    if let Some(h) = find(&buf, b"\r\n\r\n") {
                        let t = String::from_utf8_lossy(&buf[..h]).to_string();
                        break (h + 4, t.lines().find_map(|l| l.strip_prefix("Content-Length: ").and_then(|v| v.parse::<usize>().ok())).unwrap_or(0));
                    }
                    if k == 0 { break (0, 0); }
                };
                while buf.len() < h + n {
                    let k = s.read(&mut chunk).unwrap_or(0);
                    if k == 0 { break; }
                    buf.extend_from_slice(&chunk[..k]);
                }
                let text = String::from_utf8_lossy(&buf).to_string();
                let reply = if text.starts_with("POST /upload") {
                    let b = &text[h..];
                    let size: usize = b.split("name=\"/cnccraft.ncS\"\r\n\r\n").nth(1).and_then(|x| x.split("\r\n").next()).and_then(|x| x.parse().ok()).unwrap_or(0);
                    let c = b.split("application/octet-stream\r\n\r\n").nth(1).and_then(|x| x.split("\r\n--").next()).unwrap_or("");
                    assert_eq!(size, c.len());
                    *f2.lock().unwrap() = if spoil { c[..c.len() / 2].to_string() } else { c.to_string() };
                    let j = format!("{{\"files\":[],\"path\":\"/\",\"status\":\"{status}\"}}");
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{j}", j.len())
                } else if text.starts_with(&format!("GET {dir}/cnccraft.nc ")) {
                    let c = f2.lock().unwrap().clone();
                    // chunked, as FluidNC sends it
                    let (a, b) = c.split_at(c.len() / 3);
                    format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{a}\r\n{:x}\r\n{b}\r\n0\r\n\r\n", a.len(), b.len())
                } else {
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_string()
                };
                let _ = s.write_all(reply.as_bytes());
            }
        });
        (port, file)
    }

    fn job() -> String {
        file_text(&(0..3000).map(|i| format!("G1 X{i}.5 Y2 F900")).collect::<Vec<_>>()).unwrap().0
    }

    #[test]
    fn upload_is_read_back_and_compared() {
        for dir in ["/SD", "/sd"] {
            let (port, file) = board(dir, "Ok", false);
            let last = Mutex::new((0, 0));
            assert_eq!(upload("127.0.0.1", port, &job(), &|a, b| *last.lock().unwrap() = (a, b)), Ok(true), "{dir}");
            assert_eq!(*file.lock().unwrap(), job());
            let (a, b) = *last.lock().unwrap();
            assert!(a == b && a > job().len());
        }
    }

    #[test]
    fn a_spoiled_or_refused_file_is_noticed() {
        let (port, _) = board("/SD", "Ok", true);
        assert_eq!(upload("127.0.0.1", port, &job(), &|_, _| {}), Err("verify".into()));
        let (port, _) = board("/SD", "Upload failed", false);
        assert_eq!(upload("127.0.0.1", port, &job(), &|_, _| {}), Err("board:upload failed".into()));
        // a board that hands nothing back: taken, but not proven
        let (port, _) = board("/nowhere", "Ok", false);
        assert_eq!(upload("127.0.0.1", port, &job(), &|_, _| {}), Ok(false));
    }
}
