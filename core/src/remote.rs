//! PHONE VIEW: a small web page in the home network that shows position and progress and has two buttons, Pause and Stop.
//! Starting, resuming and jogging stay at the computer. Stop here is no emergency stop: it needs Wi-Fi and this computer.
//!
//! Off by default, and off again after every program start. The page is made here completely and needs no JavaScript.
//!
//! What keeps strangers out:
//!   * only senders with a private address (home network) are answered
//!   * a six-digit code, new each time; five wrong ones lock the login for a minute, then longer
//!   * the address must be a number (Host check), so a web page elsewhere cannot reach in by a made-up name (DNS rebinding)
//!   * buttons only count with the session cookie and a secret of the page (no request from another web page)
//!   * short limits for size, time and number of connections
//! The connection is not encrypted – meant for the own network, never for a port opened to the internet.
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PORT: u16 = 8470;
const PORT_TRIES: u16 = 10;
const CONN_MAX: usize = 24;
const HEAD_MAX: usize = 8 * 1024;
const BODY_MAX: usize = 512;
const IO_TIME: Duration = Duration::from_secs(5);
const SESSIONS_MAX: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    Pause,
    Stop,
}

// ---------------------------------------------------------------- what the machines report

#[derive(Debug, Clone, Default)]
pub struct Shown {
    pub id: String,
    pub state: String,
    pub wpos: [f64; 3],
    pub feed: f64,
    pub spindle: f64,
    /// (confirmed lines, all lines, paused, waiting for a tool)
    pub job: Option<(u64, u64, bool, bool)>,
    /// last job: Some(true) = finished, Some(false) = stopped
    pub ended: Option<bool>,
    pub seen: Option<Instant>,
}

static BOARD: Mutex<Vec<Shown>> = Mutex::new(Vec::new());

/// Every event of a machine comes by here (lib.rs, emitter)
pub fn note(id: &str, name: &str, v: &Value) {
    if let Ok(mut b) = BOARD.lock() {
        note_in(&mut b, id, name, v);
    }
}

fn note_in(b: &mut Vec<Shown>, id: &str, name: &str, v: &Value) {
    if name == "machine-disconnected" {
        b.retain(|m| m.id != id);
        return;
    }
    if !matches!(name, "machine-status" | "machine-job-progress" | "machine-job-done" | "machine-job-error" | "machine-job-toolchange") {
        return;
    }
    let i = match b.iter().position(|m| m.id == id) {
        Some(i) => i,
        None => {
            b.push(Shown { id: id.into(), ..Shown::default() });
            b.len() - 1
        }
    };
    let m = &mut b[i];
    m.seen = Some(Instant::now());
    let n = |k: &str| v[k].as_u64().unwrap_or(0);
    match name {
        "machine-status" => {
            m.state = v["state"].as_str().unwrap_or("").chars().take(12).collect();
            for (k, p) in m.wpos.iter_mut().enumerate() {
                if let Some(x) = v["wpos"][k].as_f64() {
                    *p = x;
                }
            }
            m.feed = v["feed"].as_f64().unwrap_or(0.0);
            m.spindle = v["spindle"].as_f64().unwrap_or(0.0);
        }
        "machine-job-progress" => {
            m.job = Some((n("acked"), n("total"), v["paused"] == true, v["toolChange"] == true));
            m.ended = None;
        }
        "machine-job-done" => {
            m.job = None;
            m.ended = Some(v["aborted"] != true);
        }
        _ => {
            if let Some(j) = &mut m.job {
                j.2 = true;
                j.3 |= name == "machine-job-toolchange";
            }
        }
    }
}

/// A progress report came in after the end of its job (mach.rs, `late_progress`): the phone must not show the job again
pub fn job_over(id: &str, aborted: bool) {
    if let Ok(mut b) = BOARD.lock() {
        over_in(&mut b, id, aborted);
    }
}

fn over_in(b: &mut [Shown], id: &str, aborted: bool) {
    if let Some(m) = b.iter_mut().find(|m| m.id == id && m.job.is_some()) {
        (m.job, m.ended) = (None, Some(!aborted));
    }
}

pub fn board() -> Vec<Shown> {
    BOARD.lock().map(|b| b.clone()).unwrap_or_default()
}
/// Last reported state of a machine ("" = unknown)
pub fn state_of(id: &str) -> String {
    board().into_iter().find(|m| m.id == id).map(|m| m.state).unwrap_or_default()
}

// ---------------------------------------------------------------- server

pub type Texts = HashMap<String, String>;

#[derive(Serialize, Clone)]
pub struct Info {
    pub url: String,
    pub code: String,
    /// QR code of the address as an SVG path, one unit per square
    pub qr: String,
    pub qr_size: usize,
}

struct Srv {
    code: String,
    texts: Mutex<Texts>,
    /// (cookie, secret in the buttons)
    sessions: Mutex<Vec<(String, String)>>,
    lock: Mutex<Lock>,
    off: AtomicBool,
    act: Box<dyn Fn(Act) + Send + Sync>,
}

/// Wrong codes: five tries, then a break that doubles every time
#[derive(Default)]
struct Lock {
    fails: u32,
    rounds: u32,
    until: Option<Instant>,
}
impl Lock {
    fn closed(&self, now: Instant) -> bool {
        self.until.is_some_and(|t| now < t)
    }
    fn wrong(&mut self, now: Instant) {
        self.fails += 1;
        if self.fails >= 5 {
            self.fails = 0;
            self.until = Some(now + Duration::from_secs(60 << self.rounds.min(6)));
            self.rounds += 1;
        }
    }
}

static RUNNING: Mutex<Option<(Arc<Srv>, Info)>> = Mutex::new(None);

fn random_hex() -> Result<String, String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}
fn random_code() -> Result<String, String> {
    loop {
        let mut b = [0u8; 4];
        getrandom::fill(&mut b).map_err(|e| e.to_string())?;
        let v = u32::from_le_bytes(b);
        // the rest of the division would make some codes more likely
        if v < 4_294_000_000 {
            return Ok(format!("{:06}", v % 1_000_000));
        }
    }
}

pub fn info() -> Option<Info> {
    RUNNING.lock().ok()?.as_ref().map(|r| r.1.clone())
}

/// Switch on. Already on: only take over the texts (other language).
pub fn start(texts: Texts, act: Box<dyn Fn(Act) + Send + Sync>) -> Result<Info, String> {
    let mut run = RUNNING.lock().map_err(|_| "lock".to_string())?;
    if let Some((s, i)) = run.as_ref() {
        if let Ok(mut t) = s.texts.lock() {
            *t = texts;
        }
        return Ok(i.clone());
    }
    let ip = crate::netscan::local_ipv4().filter(|ip| home(IpAddr::V4(*ip))).ok_or("no-network")?;
    let l = (PORT..PORT + PORT_TRIES).find_map(|p| TcpListener::bind((Ipv4Addr::UNSPECIFIED, p)).ok()).ok_or("no-port")?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    let url = format!("http://{ip}:{port}/");
    let (qr, qr_size) = qr_path(&url);
    let srv = Arc::new(Srv { code: random_code()?, texts: Mutex::new(texts), sessions: Mutex::default(), lock: Mutex::default(), off: AtomicBool::new(false), act });
    let i = Info { url, code: srv.code.clone(), qr, qr_size };
    serve(l, srv.clone())?;
    *run = Some((srv, i.clone()));
    Ok(i)
}

pub fn stop() {
    if let Some((s, _)) = RUNNING.lock().ok().and_then(|mut r| r.take()) {
        s.off.store(true, Ordering::SeqCst);
    }
}

fn qr_path(url: &str) -> (String, usize) {
    let Some(q) = crate::qrencode::encode_qr(url, "M") else { return (String::new(), 0) };
    let mut d = String::new();
    for (y, row) in q.modules.iter().enumerate() {
        for (x, _) in row.iter().enumerate().filter(|(_, on)| **on) {
            d.push_str(&format!("M{x} {y}h1v1h-1z"));
        }
    }
    (d, q.size)
}

fn serve(l: TcpListener, srv: Arc<Srv>) -> Result<(), String> {
    l.set_nonblocking(true).map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let open = Arc::new(AtomicUsize::new(0));
        while !srv.off.load(Ordering::SeqCst) {
            let Ok((c, from)) = l.accept() else {
                std::thread::sleep(Duration::from_millis(60));
                continue;
            };
            if !home(from.ip()) || open.load(Ordering::SeqCst) >= CONN_MAX {
                continue; // dropped = closed
            }
            open.fetch_add(1, Ordering::SeqCst);
            let (srv, open) = (srv.clone(), open.clone());
            std::thread::spawn(move || {
                let _ = talk(c, &srv);
                open.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    Ok(())
}

/// Home network or this computer
fn home(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_private() || a.is_loopback() || a.is_link_local(),
        IpAddr::V6(_) => false,
    }
}

struct Req {
    method: String,
    path: String,
    head: HashMap<String, String>,
    body: String,
}

fn talk(mut c: TcpStream, srv: &Srv) -> std::io::Result<()> {
    c.set_nonblocking(false)?;
    c.set_write_timeout(Some(IO_TIME))?;
    let out = match read_req(&mut c) {
        Some(r) => answer(srv, &r, &board()),
        None => reply("400 Bad Request", "", "", ""),
    };
    c.write_all(out.as_bytes())?;
    c.shutdown(Shutdown::Both)
}

fn read_req(c: &mut TcpStream) -> Option<Req> {
    let end = Instant::now() + IO_TIME;
    let mut buf: Vec<u8> = Vec::new();
    let mut part = [0u8; 1024];
    let mut more = |buf: &mut Vec<u8>| -> Option<()> {
        let left = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())?;
        c.set_read_timeout(Some(left)).ok()?;
        let n = c.read(&mut part).ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&part[..n]);
        Some(())
    };
    let cut = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > HEAD_MAX {
            return None;
        }
        more(&mut buf)?;
    };
    let mut r = parse_head(std::str::from_utf8(&buf[..cut]).ok()?)?;
    let want = match r.head.get("content-length") {
        Some(l) => l.parse::<usize>().ok().filter(|n| *n <= BODY_MAX)?,
        None => 0,
    };
    while buf.len() < cut + 4 + want {
        more(&mut buf)?;
    }
    r.body = String::from_utf8(buf[cut + 4..cut + 4 + want].to_vec()).ok()?;
    Some(r)
}

fn parse_head(s: &str) -> Option<Req> {
    let mut lines = s.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_string(), first.next()?.to_string());
    if !first.next()?.starts_with("HTTP/1.") || first.next().is_some() {
        return None;
    }
    let mut head = HashMap::new();
    for l in lines {
        let (k, v) = l.split_once(':')?;
        // twice the same field: ambiguous, nobody honest sends that for the ones read here
        if head.insert(k.trim().to_ascii_lowercase(), v.trim().to_string()).is_some() && matches!(k.to_ascii_lowercase().as_str(), "host" | "content-length") {
            return None;
        }
    }
    Some(Req { method, path, head, body: String::new() })
}

fn field<'a>(body: &'a str, name: &str) -> &'a str {
    body.split('&').find_map(|p| p.split_once('=').filter(|(k, _)| *k == name)).map(|x| x.1).unwrap_or("")
}

fn answer(srv: &Srv, r: &Req, machines: &[Shown]) -> String {
    let host = r.head.get("host").map(String::as_str).unwrap_or("");
    let name = host.rsplit_once(':').map_or(host, |x| x.0);
    let known = name == "localhost" || name.parse::<Ipv4Addr>().is_ok_and(|ip| home(IpAddr::V4(ip)));
    if !known || srv.off.load(Ordering::SeqCst) {
        return reply("403 Forbidden", "", "", "");
    }
    let foreign = r.head.get("origin").is_some_and(|o| *o != format!("http://{host}"))
        || r.head.get("sec-fetch-site").is_some_and(|s| s != "same-origin" && s != "none");
    let path = r.path.split('?').next().unwrap_or("");
    let cookie = r.head.get("cookie").map(String::as_str).unwrap_or("");
    let cookie = cookie.split(';').find_map(|c| c.trim().strip_prefix("cnccraft=")).unwrap_or("");
    let secret = srv.sessions.lock().ok().and_then(|s| s.iter().find(|x| !cookie.is_empty() && x.0 == cookie).map(|x| x.1.clone()));
    let tx = srv.texts.lock().map(|t| t.clone()).unwrap_or_default();
    match (r.method.as_str(), path) {
        ("POST", _) if foreign => reply("403 Forbidden", "", "", ""),
        ("POST", "/login") => login(srv, &tx, field(&r.body, "code")),
        ("GET", "/") => match secret {
            Some(s) => html(&page(&tx, &s, r.path.split_once("?s=").map_or("", |x| x.1))),
            None => html(&login_page(&tx, "")),
        },
        ("GET", "/status") if secret.is_some() => html(&status_page(&tx, machines)),
        ("POST", "/pause" | "/stop") => match secret {
            Some(s) if s == field(&r.body, "key") => {
                let (a, n) = if path == "/stop" { (Act::Stop, "stop") } else { (Act::Pause, "pause") };
                (srv.act)(a);
                reply("303 See Other", &format!("Location: /?s={n}\r\n"), "", "")
            }
            Some(_) => reply("403 Forbidden", "", "", ""),
            // logged out (server was off in between): say so instead of silently doing nothing
            None => html(&login_page(&tx, "expired")),
        },
        _ => reply("404 Not Found", "", "", ""),
    }
}

fn login(srv: &Srv, tx: &Texts, code: &str) -> String {
    let now = Instant::now();
    let Ok(mut lock) = srv.lock.lock() else { return reply("500 Internal Server Error", "", "", "") };
    if lock.closed(now) {
        return html(&login_page(tx, "locked"));
    }
    if code != srv.code {
        lock.wrong(now);
        return html(&login_page(tx, "wrong"));
    }
    *lock = Lock::default();
    drop(lock);
    let (Ok(id), Ok(key)) = (random_hex(), random_hex()) else { return reply("500 Internal Server Error", "", "", "") };
    if let Ok(mut s) = srv.sessions.lock() {
        if s.len() >= SESSIONS_MAX {
            s.remove(0);
        }
        s.push((id.clone(), key));
    }
    reply("303 See Other", &format!("Set-Cookie: cnccraft={id}; HttpOnly; SameSite=Strict; Path=/\r\nLocation: /\r\n"), "", "")
}

fn reply(status: &str, extra: &str, kind: &str, body: &str) -> String {
    let kind = if kind.is_empty() { "text/plain; charset=utf-8" } else { kind };
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: same-origin\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'self'\r\n{extra}\r\n{body}",
        body.len()
    )
}
fn html(body: &str) -> String {
    reply("200 OK", "", "text/html; charset=utf-8", body)
}

// ---------------------------------------------------------------- pages

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}
fn t(tx: &Texts, k: &str) -> String {
    esc(tx.get(k).map(String::as_str).unwrap_or(k))
}

const CSS: &str = "html{background:#16181d;color:#e8e8ea;font:17px/1.4 system-ui,sans-serif}body{margin:0 auto;padding:14px;max-width:520px}\
h1{font-size:1.1rem;margin:0 0 12px}iframe{border:0;width:100%;height:62vh;background:#16181d}form{margin:0 0 12px}\
button,input{font:inherit;width:100%;box-sizing:border-box;padding:16px;border-radius:12px;border:1px solid #444;background:#2a2e37;color:#fff}\
input{text-align:center;font-size:1.6rem;letter-spacing:.3em;margin-bottom:12px}button.stop{background:#c62828;border-color:#c62828;font-size:1.5rem;font-weight:700;padding:26px}\
.hint{color:#a5a9b3;font-size:.85rem}.note{background:#2b4a2f;border-radius:10px;padding:10px;margin-bottom:12px}.bad{background:#5a2b2b}\
.box{background:#21252d;border-radius:12px;padding:12px;margin-bottom:10px}.st{font-weight:700;font-size:1.2rem}\
.xyz{display:flex;gap:8px;font-family:ui-monospace,monospace;margin:8px 0}.xyz div{flex:1;background:#16181d;border-radius:8px;padding:8px;text-align:center}\
progress{width:100%;height:18px}body.status{padding:0}";

fn doc(title: &str, head: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">{head}<title>{title}</title><style>{CSS}</style></head><body>{body}</body></html>"
    )
}

fn login_page(tx: &Texts, why: &str) -> String {
    let note = if why.is_empty() { String::new() } else { format!("<div class=\"note bad\">{}</div>", t(tx, why)) };
    doc(
        "CNC Craft",
        "",
        &format!(
            "<h1>CNC Craft</h1>{note}<form method=\"post\" action=\"/login\" target=\"_top\"><input name=\"code\" inputmode=\"numeric\" pattern=\"[0-9]*\" maxlength=\"6\" autocomplete=\"off\" autofocus aria-label=\"{0}\" placeholder=\"······\"><button>{1}</button></form><p class=\"hint\">{0}</p>",
            t(tx, "code"),
            t(tx, "login")
        ),
    )
}

fn page(tx: &Texts, key: &str, said: &str) -> String {
    let note = match said {
        "stop" => format!("<div class=\"note\">{}</div>", t(tx, "stopped")),
        "pause" => format!("<div class=\"note\">{}</div>", t(tx, "paused")),
        _ => String::new(),
    };
    let btn = |path: &str, class: &str, text: String| {
        format!("<form method=\"post\" action=\"{path}\"><input type=\"hidden\" name=\"key\" value=\"{key}\"><button class=\"{class}\">{text}</button></form>")
    };
    doc(
        "CNC Craft",
        "",
        &format!(
            "<h1>CNC Craft</h1>{note}{}{}<iframe src=\"/status\" title=\"{}\"></iframe><p class=\"hint\">{}</p>",
            btn("/stop", "stop", t(tx, "stop")),
            btn("/pause", "", t(tx, "pause")),
            t(tx, "status"),
            t(tx, "noEstop")
        ),
    )
}

fn status_page(tx: &Texts, machines: &[Shown]) -> String {
    let mut b = String::new();
    for (i, m) in machines.iter().enumerate() {
        let quiet = m.seen.is_none_or(|s| s.elapsed() > Duration::from_secs(5));
        let state = if quiet {
            t(tx, "quiet")
        } else {
            let k = format!("state.{}", m.state);
            if tx.contains_key(&k) { t(tx, &k) } else { esc(&m.state) }
        };
        let name = if machines.len() > 1 { format!("{} {} · ", t(tx, "machine"), i + 1) } else { String::new() };
        b.push_str(&format!("<div class=\"box\"><div class=\"st\">{name}{state}</div><div class=\"xyz\">"));
        for (a, v) in ["X", "Y", "Z"].iter().zip(m.wpos) {
            b.push_str(&format!("<div>{a}<br>{v:.2}</div>"));
        }
        b.push_str(&format!("</div><div class=\"hint\">F {:.0} · S {:.0}</div>", m.feed, m.spindle));
        if let Some((done, all, paused, tool)) = m.job {
            let pct = if all > 0 { done as f64 * 100.0 / all as f64 } else { 0.0 };
            let more = if tool { t(tx, "tool") } else if paused { t(tx, "state.Hold") } else { String::new() };
            b.push_str(&format!("<p><progress max=\"{all}\" value=\"{done}\"></progress><br>{pct:.0} % · {done} / {all} {more}</p>"));
        } else if let Some(ok) = m.ended {
            b.push_str(&format!("<p>{}</p>", t(tx, if ok { "done" } else { "aborted" })));
        }
        b.push_str("</div>");
    }
    if machines.is_empty() {
        b = format!("<div class=\"box\">{}</div>", t(tx, "none"));
    }
    doc("CNC Craft", "<meta http-equiv=\"refresh\" content=\"1\">", &b).replace("<body>", "<body class=\"status\">")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn srv() -> (Srv, Arc<Mutex<Vec<Act>>>) {
        let log = Arc::new(Mutex::new(vec![]));
        let l2 = log.clone();
        let s = Srv {
            code: "123456".into(),
            texts: Mutex::new(HashMap::from([("stop".into(), "<b>STOP</b>".into())])),
            sessions: Mutex::default(),
            lock: Mutex::default(),
            off: AtomicBool::new(false),
            act: Box::new(move |a| l2.lock().unwrap().push(a)),
        };
        (s, log)
    }
    fn req(m: &str, path: &str, head: &[(&str, &str)], body: &str) -> Req {
        let mut h = HashMap::from([("host".to_string(), "192.168.1.5:8470".to_string())]);
        for (k, v) in head {
            h.insert(k.to_string(), v.to_string());
        }
        Req { method: m.into(), path: path.into(), head: h, body: body.into() }
    }
    /// logged in: (cookie header, secret)
    fn logged_in(s: &Srv) -> (String, String) {
        let a = answer(s, &req("POST", "/login", &[], "code=123456"), &[]);
        let id = a.split("cnccraft=").nth(1).unwrap().split(';').next().unwrap().to_string();
        let key = s.sessions.lock().unwrap().last().unwrap().1.clone();
        (format!("a=b; cnccraft={id}"), key)
    }

    #[test]
    fn without_the_code_nothing_is_shown_or_done() {
        let (s, log) = srv();
        assert!(answer(&s, &req("GET", "/", &[], ""), &[]).contains("action=\"/login\""));
        assert!(answer(&s, &req("GET", "/status", &[], ""), &[]).starts_with("HTTP/1.1 404"));
        for c in ["", "cnccraft=", "cnccraft=abc"] {
            answer(&s, &req("POST", "/stop", &[("cookie", c)], "key="), &[]);
            answer(&s, &req("POST", "/pause", &[("cookie", c)], "key=x"), &[]);
        }
        assert!(log.lock().unwrap().is_empty());
        assert!(answer(&s, &req("POST", "/login", &[], "code=000000"), &[]).contains("note bad"));
        assert!(s.sessions.lock().unwrap().is_empty());
    }

    #[test]
    fn buttons_work_after_the_login() {
        let (s, log) = srv();
        let (c, key) = logged_in(&s);
        let p = answer(&s, &req("GET", "/", &[("cookie", &c)], ""), &[]);
        assert!(p.contains(&key) && p.contains("&lt;b&gt;STOP") && !p.contains("<b>STOP"));
        // without the secret of the page: no
        assert!(answer(&s, &req("POST", "/stop", &[("cookie", &c)], "key=falsch"), &[]).starts_with("HTTP/1.1 403"));
        assert!(log.lock().unwrap().is_empty());
        let body = format!("key={key}");
        assert!(answer(&s, &req("POST", "/stop", &[("cookie", &c), ("origin", "http://192.168.1.5:8470")], &body), &[]).starts_with("HTTP/1.1 303"));
        answer(&s, &req("POST", "/pause", &[("cookie", &c)], &body), &[]);
        assert_eq!(*log.lock().unwrap(), [Act::Stop, Act::Pause]);
        // a GET never does anything
        assert!(answer(&s, &req("GET", "/stop", &[("cookie", &c)], &body), &[]).starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn other_web_pages_cannot_press_the_buttons() {
        let (s, log) = srv();
        let (c, key) = logged_in(&s);
        let body = format!("key={key}");
        for h in [("origin", "http://evil.example"), ("origin", "null"), ("sec-fetch-site", "cross-site")] {
            assert!(answer(&s, &req("POST", "/stop", &[("cookie", &c), h], &body), &[]).starts_with("HTTP/1.1 403"), "{h:?}");
        }
        // a made-up name that points here (DNS rebinding), or a public address
        for h in ["evil.example", "evil.example:8470", "8.8.8.8:8470", "", "cnc.local"] {
            assert!(answer(&s, &req("GET", "/", &[("host", h), ("cookie", &c)], ""), &[]).starts_with("HTTP/1.1 403"), "{h}");
        }
        assert!(log.lock().unwrap().is_empty());
    }

    #[test]
    fn guessing_locks_the_login() {
        let (s, _) = srv();
        for _ in 0..5 {
            answer(&s, &req("POST", "/login", &[], "code=000000"), &[]);
        }
        // now even the right code does not help
        assert!(answer(&s, &req("POST", "/login", &[], "code=123456"), &[]).contains("locked"));
        assert!(s.sessions.lock().unwrap().is_empty());
        let now = Instant::now();
        let mut l = Lock::default();
        for _ in 0..5 { l.wrong(now); }
        assert!(l.closed(now + Duration::from_secs(59)) && !l.closed(now + Duration::from_secs(61)));
        for _ in 0..5 { l.wrong(now); }
        assert!(l.closed(now + Duration::from_secs(119)));
        for _ in 0..500 { l.wrong(now); } // never overflows
    }

    #[test]
    fn switched_off_answers_nothing() {
        let (s, log) = srv();
        let (c, key) = logged_in(&s);
        s.off.store(true, Ordering::SeqCst);
        assert!(answer(&s, &req("POST", "/stop", &[("cookie", &c)], &format!("key={key}")), &[]).starts_with("HTTP/1.1 403"));
        assert!(log.lock().unwrap().is_empty());
    }

    #[test]
    fn only_the_home_network() {
        for a in ["192.168.0.7", "10.1.2.3", "172.16.0.1", "169.254.1.1", "127.0.0.1"] {
            assert!(home(a.parse().unwrap()), "{a}");
        }
        for a in ["8.8.8.8", "172.32.0.1", "100.64.0.1", "::1", "2001:db8::1"] {
            assert!(!home(a.parse().unwrap()), "{a}");
        }
    }

    #[test]
    fn heads() {
        assert!(parse_head("GET / HTTP/1.1\r\nHost: a\r\nX: y").is_some());
        for h in ["", "GET /", "GET / HTTP/2", "GET / x HTTP/1.1", "GET / HTTP/1.1\r\nkaputt", "GET / HTTP/1.1\r\nHost: a\r\nhost: b"] {
            assert!(parse_head(h).is_none(), "{h}");
        }
        assert_eq!(field("a=1&code=77&x", "code"), "77");
        assert_eq!(field("", "code"), "");
    }

    #[test]
    fn shows_what_the_machine_reports() {
        let mut b = vec![];
        note_in(&mut b, "m1", "machine-line", &json!({}));
        assert!(b.is_empty());
        note_in(&mut b, "m1", "machine-status", &json!({"state": "<Run>", "wpos": [1.5, -2, null], "feed": 800, "spindle": 1000}));
        note_in(&mut b, "m1", "machine-job-progress", &json!({"acked": 25, "total": 100, "paused": false, "toolChange": false}));
        let tx = Texts::new();
        let p = status_page(&tx, &b);
        assert!(p.contains("25 %") && p.contains("1.50") && p.contains("-2.00") && p.contains("&lt;Run&gt;") && !p.contains("<Run>"));
        note_in(&mut b, "m1", "machine-job-error", &json!({}));
        assert_eq!(b[0].job, Some((25, 100, true, false)));
        note_in(&mut b, "m1", "machine-job-done", &json!({"aborted": true}));
        assert!(status_page(&tx, &b).contains("aborted"));
        // a report of the job that is already over: gone again, and how it ended is still known
        note_in(&mut b, "m1", "machine-job-progress", &json!({"acked": 26, "total": 100, "paused": true}));
        over_in(&mut b, "m1", true);
        assert_eq!((b[0].job, b[0].ended), (None, Some(false)));
        note_in(&mut b, "m1", "machine-disconnected", &json!({}));
        assert!(status_page(&tx, &b).contains("none"));
    }

    #[test]
    fn over_the_real_network() {
        let (s, log) = srv();
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let s = Arc::new(s);
        serve(l, s.clone()).unwrap();
        let ask = |text: String| {
            let mut c = TcpStream::connect(addr).unwrap();
            c.write_all(text.as_bytes()).unwrap();
            let mut out = String::new();
            c.read_to_string(&mut out).unwrap();
            out
        };
        let h = format!("Host: {addr}\r\n");
        assert!(ask(format!("GET / HTTP/1.1\r\n{h}\r\n")).contains("CNC Craft"));
        assert!(ask(format!("POST /login HTTP/1.1\r\n{h}Content-Length: 99999\r\n\r\n")).starts_with("HTTP/1.1 400"));
        assert!(ask("kaputt\r\n\r\n".into()).starts_with("HTTP/1.1 400"));
        let a = ask(format!("POST /login HTTP/1.1\r\n{h}Content-Length: 11\r\n\r\ncode=123456"));
        let id = a.split("cnccraft=").nth(1).unwrap().split(';').next().unwrap();
        let key = s.sessions.lock().unwrap()[0].1.clone();
        let body = format!("key={key}");
        ask(format!("POST /stop HTTP/1.1\r\n{h}Cookie: cnccraft={id}\r\nContent-Length: {}\r\n\r\n{body}", body.len()));
        assert_eq!(*log.lock().unwrap(), [Act::Stop]);
        s.off.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(300));
        assert!(TcpStream::connect(addr).is_err());
    }

    #[test]
    fn codes_are_random() {
        let c: Vec<String> = (0..20).map(|_| random_code().unwrap()).collect();
        assert!(c.iter().all(|x| x.len() == 6 && x.chars().all(|d| d.is_ascii_digit())));
        assert!(c.iter().any(|x| *x != c[0]));
        assert_ne!(random_hex().unwrap(), random_hex().unwrap());
        let (d, n) = qr_path("http://192.168.1.5:8470/");
        assert!(d.starts_with('M') && n >= 21);
    }
}
