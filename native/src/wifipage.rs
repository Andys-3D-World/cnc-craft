//! FENSTER „WLAN EINRICHTEN“ IM PROBESTÜCK – wie src-ui/wifih.rs (Ablauf) mit wifiplan.rs (src-wasm, was wird wie
//! geschickt) und camfetch::web_command (Weg über die Weboberfläche des Boards, esp_web_command in lib.rs).
//!
//! Passwörter: über die Leitung immer still geschickt (nicht in die Konsole), im Protokoll steht statt der Zeile
//! „wifi.logSecret“, in der Befehlsliste ist der geheime Teil verdeckt (mask). Fehlertexte des Boards werden
//! zusätzlich von einem enthaltenen Passwort gereinigt.
//!
//! WLAN-Liste vom Board (📶): wifiscan.rs. Anders als die App: Board-Erkennung aus Firmware-Meldung, $$-Werten und einer stillen $I-Abfrage beim Öffnen.
use crate::probeio::Pio;
use crate::texts::Texts;
use crate::wifiplan::{self, Plan};
use crate::App;
use eframe::egui::{self, RichText};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver};
use std::thread::JoinHandle;
use std::time::Duration;

const KEY_HOST: &str = "cnc_craft_wifi_web_host";
const KEY_BOARD: &str = "cnc_craft_wifi_board";
pub const BOARD_CHOICES: [&str; 5] = ["auto", "mks", "esp32", "fluidnc", "grblhal"];
pub(crate) const BOARD_AP_IP: &str = "192.168.4.1";
const HIDDEN: &str = "••••••••";

pub(crate) fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
pub(crate) fn ci_at(s: &[char], i: usize, p: &str) -> bool {
    let p: Vec<char> = p.chars().collect();
    i + p.len() <= s.len() && s[i..i + p.len()].iter().zip(&p).all(|(a, b)| a.eq_ignore_ascii_case(b))
}
fn cs_at(s: &[char], i: usize, p: &str) -> bool {
    let p: Vec<char> = p.chars().collect();
    i + p.len() <= s.len() && s[i..i + p.len()] == p[..]
}
pub(crate) fn ip_at(s: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    for k in 0..4 {
        if k > 0 {
            if j < s.len() && s[j] == '.' {
                j += 1;
            } else {
                return None;
            }
        }
        let st = j;
        while j < s.len() && j - st < 3 && s[j].is_ascii_digit() {
            j += 1;
        }
        if j == st {
            return None;
        }
    }
    Some(j)
}
fn line_term(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `l.replace(/(Password=|\]|=)(.*)$/, a + "••••••••")` – Geheimnis nie zeigen (mask in wifih.rs)
pub fn mask(l: &str) -> String {
    let s: Vec<char> = l.chars().collect();
    for i in 0..s.len() {
        for alt in ["Password=", "]", "="] {
            if cs_at(&s, i, alt) {
                let after = i + alt.chars().count();
                if !s[after..].iter().any(|c| line_term(*c)) {
                    return format!("{}{}{HIDDEN}", s[..i].iter().collect::<String>(), alt);
                }
            }
        }
    }
    l.to_string()
}

/// Fehlertext für Protokoll/Fenster: Passwort (auch URL-kodiert) nie zeigen
pub fn scrub(e: &str, pw: &str) -> String {
    let mut out = crate::mach::mask_secrets(e);
    if !pw.is_empty() {
        out = out.replace(pw, HIDDEN);
        let enc = crate::camfetch::url_encode(pw);
        if !enc.is_empty() {
            out = out.replace(&enc, HIDDEN);
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct BoardWifi {
    pub mode: String,
    pub ip: String,
    pub ap_name: String,
}

/// Was macht das WLAN des Boards gerade? ($I: [MSG:Mode=STA:SSID=…:Status=Connected:IP=…]) – wie parse_wifi_info
pub fn parse_wifi_info(lines: &[String]) -> Option<BoardWifi> {
    let mut res: Option<BoardWifi> = None;
    for l in lines {
        let s: Vec<char> = l.chars().collect();
        let mut m: Option<(String, Vec<char>)> = None;
        for i in 0..s.len() {
            if !ci_at(&s, i, "Mode=") {
                continue;
            }
            let j = i + 5;
            let alt = if ci_at(&s, j, "STA") && (j + 3 >= s.len() || !is_word(s[j + 3])) {
                Some(3)
            } else if ci_at(&s, j, "AP") && (j + 2 >= s.len() || !is_word(s[j + 2])) {
                Some(2)
            } else {
                None
            };
            if let Some(n) = alt {
                let rest: Vec<char> = s[j + n..].iter().copied().take_while(|c| !line_term(*c)).collect();
                m = Some((s[j..j + n].iter().collect::<String>().to_uppercase(), rest));
                break;
            }
        }
        let Some((mode, r)) = m else { continue };
        let mut ip = String::new();
        for i in 0..r.len() {
            if cs_at(&r, i, "IP=") {
                if let Some(e) = ip_at(&r, i + 3) {
                    ip = r[i + 3..e].iter().collect();
                    break;
                }
            }
        }
        let mut name = String::new();
        for i in 0..r.len() {
            if ci_at(&r, i, ":SS") && i + 5 < r.len() && "DIdi".contains(r[i + 3]) && "DIdi".contains(r[i + 4]) && r[i + 5] == '=' {
                name = r[i + 6..].iter().take_while(|c| **c != ':' && **c != ']').collect();
                break;
            }
        }
        let connected = !(0..r.len()).any(|i| ci_at(&r, i, "Status=Not"));
        if mode == "STA" && connected && !ip.is_empty() && ip != "0.0.0.0" {
            return Some(BoardWifi { mode, ip, ap_name: res.map(|x| x.ap_name).unwrap_or_default() });
        }
        if mode == "AP" {
            res = Some(BoardWifi { mode, ip: if ip.is_empty() { BOARD_AP_IP.into() } else { ip }, ap_name: name });
        } else if res.is_none() {
            res = Some(BoardWifi { mode, ip: String::new(), ap_name: String::new() });
        }
    }
    res
}

/// Host einer Netz-Verbindung ("tcp://host:port" → host), sonst ""
pub fn tcp_host(target: &str) -> String {
    let Some(rest) = target.strip_prefix("tcp://") else { return String::new() };
    if let Some(i) = rest.rfind(':') {
        let tail = &rest[i + 1..];
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            return rest[..i].to_string();
        }
    }
    rest.to_string()
}

/// Was die Erkennung braucht (wifiFirmware / isMksWifi in src/ui/wifiSetup.ts)
pub struct Board<'a> {
    pub connected: bool,
    /// "Grbl 1.1h", "grblHAL 1.1f", "FluidNC v3.7" … (Willkommensmeldung); Ruida/Marlin melden sich anders
    pub firmware: &'a str,
    pub settings: &'a HashMap<String, String>,
    /// Antwort auf $I (still gefragt)
    pub info: &'a [String],
    pub target: &'a str,
}
fn has_ci(hay: &str, needle: &str) -> bool {
    hay.to_lowercase().contains(&needle.to_lowercase())
}
/// wifiFirmware: none / fluidnc / grblhal / esp32
pub fn wifi_firmware(b: &Board) -> &'static str {
    let fam = b.firmware.split_whitespace().next().unwrap_or("");
    if !b.connected || !(fam == "Grbl" || fam == "grblHAL" || fam == "FluidNC" || fam == "Grbl_ESP32") {
        return "none";
    }
    if fam == "FluidNC" {
        return "fluidnc";
    }
    if fam == "grblHAL" {
        return "grblhal";
    }
    let all = format!("{} {}", b.firmware, b.info.join(" "));
    if fam == "Grbl_ESP32" || has_ci(&all, "MKS") || has_ci(&all, "DLC32") || has_ci(&all, "ESP32") {
        return "esp32";
    }
    if b.target.starts_with("tcp://") {
        return "esp32";
    }
    "none"
}
/// isMksWifi: $53 da oder „DLC32 MAX“ in der Meldung
pub fn is_mks_wifi(b: &Board) -> bool {
    if b.settings.contains_key("$53") {
        return true;
    }
    let all = format!("{} {}", b.firmware, b.info.join(" ")).to_lowercase();
    all.match_indices("dlc32").any(|(i, _)| all[i + 5..].trim_start().starts_with("max"))
}
/// erkanntes Board (detect)
pub fn detect(b: &Board) -> &'static str {
    match wifi_firmware(b) {
        "esp32" if is_mks_wifi(b) => "mks",
        f => f,
    }
}
/// Wahl → (Firmware für planWifi, MKS?) (resolve)
pub fn resolve(choice: &str, b: &Board) -> (String, bool) {
    if !b.connected {
        return ("none".into(), false);
    }
    let x = if choice == "auto" { detect(b).to_string() } else { choice.to_string() };
    match x.as_str() {
        "none" => ("none".into(), false),
        "mks" => ("esp32".into(), true),
        _ => (x, false),
    }
}

/// Eingaben im Fenster
#[derive(Clone, Default)]
pub struct Form {
    pub sta: bool,
    pub ssid: String,
    pub pw: String,
    pub name: String,
    pub host: String,
}

/// was geschickt würde (refresh in wifih.rs)
pub fn make_plan(fw: &str, mks: bool, f: &Form, settings: &HashMap<String, String>, old_host: &str) -> (Plan, bool, String) {
    let slug = wifiplan::host_slug(&f.name);
    let new_host = if !slug.is_empty() && slug != old_host && slug != wifiplan::host_slug(old_host) { slug.clone() } else { String::new() };
    let hal_key = if settings.contains_key("$320") {
        "$320"
    } else if settings.contains_key("$300") {
        "$300"
    } else {
        "$320"
    };
    let s39 = settings.get("$39").map(String::as_str);
    let s70 = settings.get("$70").map(String::as_str);
    let mut plan = wifiplan::plan(fw, f.sta, &f.ssid, &f.pw, true, s39, mks, &new_host, s70, hal_key);
    let name_only = f.ssid.is_empty() && !new_host.is_empty() && fw != "none";
    if name_only {
        let line = wifiplan::host_line(fw, &new_host, hal_key);
        let restart = match fw {
            "fluidnc" => "$Bye",
            "esp32" => "[ESP444]RESTART",
            "grblhal" => "$REBOOT",
            _ => "",
        };
        plan = Plan { route: "serial", lines: vec![line], secret: vec![], restart: restart.into(), notes: vec!["wifi.note.nameOnly"], error: "", switch_last: false };
    }
    (plan, name_only, slug)
}
fn secret_has(p: &Plan, i: usize) -> bool {
    p.secret.contains(&(i as i64))
}
/// Befehle zum Anzeigen: Geheimes verdeckt
pub fn shown_lines(p: &Plan) -> Vec<String> {
    p.lines.iter().enumerate().map(|(i, l)| if secret_has(p, i) { mask(l) } else { l.clone() }).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Failed(String),
    /// gesichert; Neustart über diesen Weg/Befehl/Host möglich
    Done { restart: Option<(String, String, String)> },
    /// MKS: schaltet sofort (Text-Schlüssel), danach evtl. IP aus $I
    Switched { key: &'static str, joined: Option<Result<String, ()>> },
    /// Board antwortet nicht unter der IP (Weg Weboberfläche)
    NoAnswer(String),
}

/// über die Weboberfläche schicken (für Tests austauschbar)
pub type Web<'a> = &'a dyn Fn(&str, &str) -> Result<String, String>;

/// Senden (send_run in wifih.rs): `ask` fragt still und liefert Text-Antworten (für $I nach dem Umschalten)
pub fn run_send(io: &Pio, plan: &Plan, f: &Form, web: Web, ask: &dyn Fn(&str) -> Vec<String>, check_join: bool) -> Outcome {
    let tx = &io.tx;
    let lines = &plan.lines;
    let shown_of = |i: usize| if secret_has(plan, i) { tx.t("wifi.logSecret") } else { lines[i].clone() };
    let mut switched = false;
    if plan.route == "web" {
        let host = f.host.trim();
        if web(host, "[ESP800]").is_err() {
            let k = if host == BOARD_AP_IP { "wifi.pingFailAp" } else { "wifi.pingFail" };
            return Outcome::NoAnswer(tx.tv(k, &[("ip", host.into()), ("ap", "MKS_DLC".into())]));
        }
        for i in 0..lines.len() {
            if io.stopped() {
                return Outcome::Failed(tx.t("fl.err.cancelled"));
            }
            let shown = shown_of(i);
            if let Err(e) = web(host, &lines[i]) {
                if plan.switch_last && i == lines.len() - 1 && !e.starts_with("http-") {
                    io.log(tx.tv("wifi.logSent", &[("line", shown), ("via", "Web".into())]));
                    switched = true;
                    break;
                }
                return Outcome::Failed(tx.tv("wifi.err.webRejected", &[("line", shown), ("e", scrub(&e, &f.pw))]));
            }
            io.log(tx.tv("wifi.logSent", &[("line", shown), ("via", "Web".into())]));
        }
    } else {
        for i in 0..lines.len() {
            // beim Abbrechen auch: `$39` nicht auf 0 stehen lassen (der Befehl selbst bewegt nichts)
            if io.stopped() {
                if let Some(l) = lines.last().filter(|l| i > 0 && lines[0] == "$39=0" && l.starts_with("$39=")) {
                    io.send_and_wait(l, 6000.0, true);
                }
                return Outcome::Failed(tx.t("fl.err.cancelled"));
            }
            // quiet: Passwort nicht in die Konsole
            let a = io.send_and_wait(&lines[i], 6000.0, true);
            io.log(tx.tv("wifi.logSent", &[("line", shown_of(i)), ("via", "GRBL".into())]));
            if !a.ok && plan.switch_last && i == lines.len() - 1 && a.code <= 0 {
                switched = true;
                break;
            }
            if !a.ok {
                // druckbare Echtzeit-Zeichen wieder einschalten: sonst täten ?, ! und ~ am Board nichts mehr
                if let Some(l) = lines.last().filter(|l| i > 0 && i + 1 < lines.len() && lines[0] == "$39=0" && l.starts_with("$39=")) {
                    io.send_and_wait(l, 6000.0, true);
                }
                return Outcome::Failed(tx.tv("wifi.err.rejected", &[("line", shown_of(i)), ("e", a.code.to_string())]));
            }
        }
    }
    if plan.switch_last {
        let key = if f.sta {
            if switched {
                "wifi.switchedNoAnswer"
            } else {
                "wifi.switched"
            }
        } else {
            "wifi.switchedAp"
        };
        let mut joined = None;
        if f.sta && check_join {
            // per USB nachsehen, ob das Board drin ist und welche IP es bekommen hat
            let mut found = String::new();
            let mut n = 0;
            while n < 6 && found.is_empty() && !io.stopped() && io.connected() {
                io.sleep(2500.0);
                if let Some(st) = parse_wifi_info(&ask("$I")) {
                    if st.mode == "STA" && !st.ip.is_empty() && st.ip != BOARD_AP_IP {
                        found = st.ip;
                    }
                }
                n += 1;
            }
            if !found.is_empty() {
                // ohne den Namen des WLANs: die Konsole kommt in Fehlerberichte (im Fenster steht er)
                io.log(tx.tv("wifi.joinedAt", &[("ssid", "•••".into()), ("ip", found.clone())]));
            }
            joined = Some(if found.is_empty() { Err(()) } else { Ok(found) });
        }
        return Outcome::Switched { key, joined };
    }
    Outcome::Done { restart: (!plan.restart.is_empty()).then(|| (plan.route.to_string(), plan.restart.clone(), f.host.trim().to_string())) }
}

enum Work {
    Info(JoinHandle<Vec<String>>),
    /// WLAN-Zustand des Boards für die Anleitung (read_board_wifi)
    State(JoinHandle<BoardWifi>),
    /// eigenes WLAN des Boards einschalten (ap_on_click)
    ApOn(JoinHandle<()>, Receiver<String>),
    Send(JoinHandle<Outcome>, Receiver<String>),
    Restart(JoinHandle<()>),
    /// WLANs in der Nähe (wifiscan.rs)
    Scan(JoinHandle<Result<Vec<crate::wifiscan::Ap>, &'static str>>),
}

#[derive(Default)]
pub struct WifiPage {
    pub open: bool,
    choice: String,
    form: Form,
    show_pw: bool,
    info: Vec<String>,
    asked: bool,
    work: Option<Work>,
    result: Option<(bool, String)>,
    restart: Option<(String, String, String)>,
    ask_restart: bool,
    /// Anleitung „Erst-Einrichtung“ (wifi.g.*): WLAN-Zustand des Boards (None = wird gelesen), sein WLAN-Name, schon gefragt
    board: Option<BoardWifi>,
    ap_name: String,
    state_asked: bool,
    ap_confirm: bool,
    /// Ergebnis von 🔎: (Art 0 = läuft, 1 = antwortet, 2 = antwortet nicht, Text); läuft gerade: Faden und ob still
    ping: Option<(u8, String)>,
    ping_job: Option<(JoinHandle<bool>, String, bool)>,
    last_watch: Option<std::time::Instant>,
    aps: crate::wifiscan::Aps,
    /// nach der Wahl aus der Liste: Schreibmarke ins Passwort-Feld
    focus_pw: bool,
}

impl WifiPage {
    /// spricht gerade mit dem Board
    pub fn busy(&self) -> bool {
        self.work.is_some()
    }
}

/// `/(?:ESP110|Radio\/Mode|WiFi\/Mode)\s*=\s*(\S+)/i` → Gruppe 1 (pick_mode in src-ui/wifih.rs)
pub fn pick_mode(lines: &[String]) -> String {
    let skip_ws = |s: &[char], mut j: usize| {
        while j < s.len() && s[j].is_whitespace() {
            j += 1;
        }
        j
    };
    for l in lines {
        let s: Vec<char> = l.chars().collect();
        for i in 0..s.len() {
            for alt in ["ESP110", "Radio/Mode", "WiFi/Mode"] {
                if !ci_at(&s, i, alt) {
                    continue;
                }
                let mut j = skip_ws(&s, i + alt.chars().count());
                if j < s.len() && s[j] == '=' {
                    j = skip_ws(&s, j + 1);
                    let v: String = s[j..].iter().take_while(|c| !c.is_whitespace()).collect();
                    if !v.is_empty() {
                        return v.trim().to_string();
                    }
                }
            }
        }
    }
    String::new()
}

/// `/^(?:IP:?\s*)?(\d{1,3}(?:\.\d{1,3}){3})$/` → Gruppe 1 (pick_ip in src-ui/wifih.rs)
pub fn pick_ip(lines: &[String]) -> String {
    for l in lines {
        let s: Vec<char> = l.chars().collect();
        let mut starts = vec![];
        if cs_at(&s, 0, "IP") {
            let mut j = 2;
            if j < s.len() && s[j] == ':' {
                j += 1;
            }
            while j < s.len() && s[j].is_whitespace() {
                j += 1;
            }
            starts.push(j);
        }
        starts.push(0);
        for st in starts {
            if let Some(e) = ip_at(&s, st) {
                if e == s.len() {
                    return s[st..e].iter().collect();
                }
            }
        }
    }
    String::new()
}

/// Befehle „eigenes WLAN des Boards einschalten“ je Firmware (ap_on_click)
pub fn ap_on_lines(fw: &str, mks: bool) -> &'static [&'static str] {
    if fw == "fluidnc" {
        &["$WiFi/Mode=AP", "$Bye"]
    } else if fw == "grblhal" {
        &["$73=2"]
    } else if mks {
        &["[ESP110]AP", "$50=1", "[ESP444]RESTART"]
    } else {
        &["[ESP110]AP", "[ESP444]RESTART"]
    }
}

/// Zeile „so steht es gerade“ der Anleitung (show_guide): (Art 0 = neutral, 1 = gut, 2 = Achtung, Text) und ob die
/// ganze Anleitung (Titel + Schritte) gezeigt wird. name = WLAN-Name des Boards
pub fn guide_now(tx: &Texts, state: Option<&BoardWifi>, name: &str) -> (u8, String, bool) {
    let in_home = state.is_some_and(|s| !s.ip.is_empty() && s.ip != BOARD_AP_IP && s.mode != "AP");
    let ap_on = state.is_some_and(|s| s.mode == "AP" || s.ip == BOARD_AP_IP);
    let (k, t) = match state {
        None => (0, tx.t("wifi.g.reading")),
        Some(s) if in_home => (2, tx.tv("wifi.g.nowHome", &[("ip", s.ip.clone())])),
        Some(_) if ap_on => (1, tx.tv("wifi.g.nowAp", &[("ap", name.to_string())])),
        Some(_) => (0, tx.t("wifi.g.nowUnknown")),
    };
    (k, t, !in_home)
}

impl App {
    /// Fenster öffnen (Knopf auf der $$-Seite)
    pub fn wifi_open(&mut self) {
        let st = crate::settings::Settings::load();
        let c = st.get(KEY_BOARD).filter(|c| BOARD_CHOICES.contains(&c.as_str())).unwrap_or_else(|| "auto".into());
        let host = tcp_host(&self.link.target);
        self.wf = WifiPage {
            open: true,
            choice: c,
            form: Form { sta: true, host: if host.is_empty() { st.get(KEY_HOST).filter(|h| !h.is_empty()).unwrap_or_else(|| BOARD_AP_IP.into()) } else { host }, ..Default::default() },
            ..Default::default()
        };
    }

    /// Knopf „WLAN einrichten“ unter Maschine → Verbinden: nur bei Boards mit WLAN (sync_wifi_btn in connw.rs)
    pub(crate) fn wifi_possible(&self) -> bool {
        let b = Board { connected: self.link.connected(), firmware: self.link.firmware.as_deref().unwrap_or(""), settings: &self.link.settings, info: &self.wf.info, target: &self.link.target };
        wifi_firmware(&b) != "none"
    }

    fn wf_board_info(&self) -> (String, bool, &'static str) {
        let b = Board { connected: self.link.connected(), firmware: self.link.firmware.as_deref().unwrap_or(""), settings: &self.link.settings, info: &self.wf.info, target: &self.link.target };
        let (fw, mks) = resolve(&self.wf.choice, &b);
        (fw, mks, detect(&b))
    }

    fn wf_spawn<T: Send + 'static>(&mut self, f: impl FnOnce(&Pio) -> T + Send + 'static) -> Option<(JoinHandle<T>, Receiver<String>)> {
        if !self.sp_free() || self.wf.work.is_some() {
            return None;
        }
        let h = self.link.handle()?;
        let (tx, rx) = channel::<String>();
        let io = Pio::new(h, self.link.watch.clone(), self.link.stop_counter(), Texts::new(&self.tx.lang), Box::new(move |s| {
            let _ = tx.send(s);
        }));
        Some((std::thread::spawn(move || f(&io)), rx))
    }

    pub fn wf_poll(&mut self, ctx: &egui::Context) {
        if !self.wf.open {
            return;
        }
        // einmal still $I fragen (Board-Name für die Erkennung), nur verbunden und frei
        if !self.wf.asked && self.link.connected() && self.sp_free() && self.wf.work.is_none() {
            self.wf.asked = true;
            let w = self.link.watch.clone();
            if let Some((h, _)) = self.wf_spawn(move |io| {
                w.tap(true);
                if io.send_and_wait("$I", 3000.0, true).ok {
                    io.sleep(150.0);
                }
                w.tap(false)
            }) {
                self.wf.work = Some(Work::Info(h));
            }
        }
        // 🔎: Antwort des Boards
        if self.wf.ping_job.as_ref().is_some_and(|j| j.0.is_finished()) {
            if let Some((h, host, quiet)) = self.wf.ping_job.take() {
                let ok = h.join().unwrap_or(false);
                let tx = &self.tx;
                if ok {
                    self.wf.ping = Some((1, format!("✓ {}", tx.tv("wifi.pingOk", &[("ip", host)]))));
                } else if !quiet || self.wf.ping.as_ref().is_none_or(|p| p.0 != 1) {
                    let k = if host == BOARD_AP_IP { "wifi.pingFailAp" } else { "wifi.pingFail" };
                    let ap = if self.wf.ap_name.is_empty() { "MKS_DLC".to_string() } else { self.wf.ap_name.clone() };
                    self.wf.ping = Some((2, format!("✗ {}", tx.tv(k, &[("ip", host), ("ap", ap)]))));
                }
            }
        }
        if self.wf.ping_job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        let Some(w) = &self.wf.work else { return };
        ctx.request_repaint_after(Duration::from_millis(100));
        let done = match w {
            Work::Info(h) => h.is_finished(),
            Work::State(h) => h.is_finished(),
            Work::ApOn(h, _) => h.is_finished(),
            Work::Restart(h) => h.is_finished(),
            Work::Scan(h) => h.is_finished(),
            Work::Send(h, _) => h.is_finished(),
        };
        let lines: Vec<String> = match w {
            Work::Send(_, rx) | Work::ApOn(_, rx) => rx.try_iter().collect(),
            _ => vec![],
        };
        for l in lines {
            self.log(l);
        }
        if !done {
            return;
        }
        match self.wf.work.take() {
            Some(Work::Info(h)) => self.wf.info = h.join().unwrap_or_default(),
            Some(Work::State(h)) => {
                let st = h.join().unwrap_or_default();
                if !st.ap_name.is_empty() {
                    self.wf.ap_name = st.ap_name.clone();
                }
                // Board ist schon in einem Netz: dessen IP vorschlagen (geht, wenn der Rechner im selben Netz ist)
                if !st.ip.is_empty() {
                    self.wf.form.host = st.ip.clone();
                }
                self.wf.board = Some(st);
            }
            Some(Work::ApOn(h, rx)) => {
                let _ = h.join();
                for l in rx.try_iter().collect::<Vec<_>>() {
                    self.log(l);
                }
                let (fw, _, _) = self.wf_board_info();
                let k = if fw == "grblhal" { "wifi.g.apOnHal" } else { "wifi.g.apOnDone" };
                self.log(self.tx.t(k));
                self.wf.ping = Some((0, self.tx.t(k)));
                // ab jetzt gilt die feste Adresse im WLAN des Boards
                self.wf.board = Some(BoardWifi { mode: "AP".into(), ip: BOARD_AP_IP.into(), ap_name: self.wf.ap_name.clone() });
                self.wf.form.host = BOARD_AP_IP.into();
            }
            Some(Work::Scan(h)) => self.wf.aps = crate::wifiscan::Aps::from(h.join().unwrap_or(Err("wifi.scanFailed"))),
            Some(Work::Restart(h)) => {
                let _ = h.join();
                self.log(self.tx.t("wifi.restarted"));
                self.wf.open = false;
            }
            Some(Work::Send(h, rx)) => {
                for l in rx.try_iter().collect::<Vec<_>>() {
                    self.log(l);
                }
                let out = h.join().unwrap_or(Outcome::Failed("thread".into()));
                self.wf_finish(out);
            }
            None => {}
        }
    }

    fn wf_finish(&mut self, out: Outcome) {
        let tx = Texts::new(&self.tx.lang);
        let ssid = self.wf.form.ssid.clone();
        self.wf.restart = None;
        self.wf.result = Some(match out {
            Outcome::Failed(e) => (false, format!("× {}", tx.tv("wifi.failed", &[("e", e)]))),
            Outcome::NoAnswer(t) => (false, format!("× {t}")),
            Outcome::Done { restart } => {
                let has = restart.is_some();
                self.wf.restart = restart;
                (true, if has { format!("✓ {}", tx.t("wifi.done")) } else { format!("✓ {} {}", tx.t("wifi.done"), tx.t("wifi.powerCycle")) })
            }
            Outcome::Switched { key, joined } => {
                let mut t = format!("✓ {}", tx.tv(key, &[("ssid", ssid.clone())]));
                match joined {
                    Some(Ok(ip)) => {
                        t.push_str(&format!("\n✓ {}", tx.tv("wifi.joinedAt", &[("ssid", ssid.clone()), ("ip", ip.clone())])));
                        crate::rpanel::store_keys(self, &[(KEY_HOST, ip)]);
                    }
                    Some(Err(())) => t.push_str(&format!("\n× {}", tx.tv("wifi.joinFailed", &[("ssid", ssid.clone())]))),
                    None => {}
                }
                (true, t)
            }
        });
    }

    fn wf_send(&mut self, plan: Plan) {
        if !plan.error.is_empty() {
            return;
        }
        let form = self.wf.form.clone();
        if plan.route == "web" {
            crate::rpanel::store_keys(self, &[(KEY_HOST, form.host.trim().to_string())]);
        }
        let check_join = self.link.connected() && tcp_host(&self.link.target).is_empty();
        let w = self.link.watch.clone();
        let r = self.wf_spawn(move |io| {
            let web = |h: &str, c: &str| crate::camfetch::web_command(h, c, Duration::from_secs(5));
            let ask = |c: &str| {
                w.tap(true);
                if io.send_and_wait(c, 3000.0, true).ok {
                    io.sleep(150.0);
                }
                w.tap(false)
            };
            run_send(io, &plan, &form, &web, &ask, check_join)
        });
        match r {
            Some((h, rx)) => {
                self.wf.result = Some((true, self.tx.t("wifi.sending")));
                self.wf.work = Some(Work::Send(h, rx));
            }
            None => {
                if self.link.has_job() {
                    self.log(self.tx.t("m.why.job running"));
                }
            }
        }
    }

    /// WLAN-Zustand des Boards einmal lesen (read_board_wifi): ESP32 über $I, sonst [ESP110] und [ESP111]
    fn wf_read_state(&mut self, fw: &str) {
        let fw = fw.to_string();
        let w = self.link.watch.clone();
        if let Some((h, _)) = self.wf_spawn(move |io| {
            let ask = |c: &str| {
                w.tap(true);
                if io.send_and_wait(c, 3000.0, true).ok {
                    io.sleep(150.0);
                }
                w.tap(false)
            };
            if fw == "esp32" {
                if let Some(r) = parse_wifi_info(&ask("$I")) {
                    return r;
                }
            }
            let mode = pick_mode(&ask("[ESP110]"));
            let ip = pick_ip(&ask("[ESP111]"));
            BoardWifi { mode: mode.to_uppercase(), ip: if ip == "0.0.0.0" { String::new() } else { ip }, ap_name: String::new() }
        }) {
            self.wf.work = Some(Work::State(h));
        }
    }

    /// eigenes WLAN des Boards einschalten und neu starten (nach der Rückfrage)
    fn wf_ap_on(&mut self, fw: &str, mks: bool) {
        let lines = ap_on_lines(fw, mks);
        if let Some((h, rx)) = self.wf_spawn(move |io| {
            for c in lines {
                if io.send_and_wait(c, 3000.0, true).ok {
                    io.log(io.tx.tv("wifi.logSent", &[("line", (*c).to_string()), ("via", "GRBL".into())]));
                }
            }
        }) {
            self.wf.work = Some(Work::ApOn(h, rx));
        } else if self.link.has_job() {
            self.log(self.tx.t("m.why.job running"));
        }
    }

    /// 🔎: antwortet das Board unter dieser Adresse? ([ESP800] über die Weboberfläche); quiet = Prüfung im Hintergrund
    fn wf_ping(&mut self, quiet: bool) {
        let host = self.wf.form.host.trim().to_string();
        if host.is_empty() || self.wf.ping_job.is_some() {
            return;
        }
        if !quiet {
            self.wf.ping = Some((0, self.tx.tv("wifi.pinging", &[("ip", host.clone())])));
        }
        let h2 = host.clone();
        let h = std::thread::spawn(move || crate::camfetch::web_command(&h2, "[ESP800]", Duration::from_secs(4)).is_ok());
        self.wf.ping_job = Some((h, host, quiet));
    }

    /// 📶: das Board nach WLANs in der Nähe suchen lassen
    fn wf_scan(&mut self, fw: &str) {
        let fw = fw.to_string();
        let w = self.link.watch.clone();
        let target = self.link.target.clone();
        if let Some((h, _)) = self.wf_spawn(move |io| crate::wifiscan::scan(io, &w, &fw, &target, &crate::wifiscan::web, 2500.0)) {
            self.wf.work = Some(Work::Scan(h));
        } else if self.link.has_job() {
            self.log(self.tx.t("m.why.job running"));
        }
    }

    fn wf_restart(&mut self) {
        let Some((route, cmd, host)) = self.wf.restart.clone() else { return };
        // Board startet neu – Verbindung bricht ab: Fehler sind hier normal
        if route == "web" {
            let h = std::thread::spawn(move || {
                let _ = crate::camfetch::web_command(&host, &cmd, Duration::from_secs(5));
            });
            self.wf.work = Some(Work::Restart(h));
        } else if let Some((h, _)) = self.wf_spawn(move |io| {
            io.send_and_wait(&cmd, 3000.0, true);
        }) {
            self.wf.work = Some(Work::Restart(h));
        }
    }

    /// Fenster zeichnen
    pub fn wifi_window(&mut self, ctx: &egui::Context) {
        if !self.wf.open {
            return;
        }
        let tx = Texts::new(&self.tx.lang);
        let (fw, mks, detected) = self.wf_board_info();
        let (plan, name_only, slug) = make_plan(&fw, mks, &self.wf.form, &self.link.settings, "");
        let busy = self.wf.work.is_some();
        let guide = plan.route == "web" && plan.error.is_empty() && tcp_host(&self.link.target).is_empty();
        if guide && !self.wf.state_asked && self.link.connected() && fw != "grblhal" && !busy && self.sp_free() {
            self.wf.state_asked = true;
            self.wf_read_state(&fw);
        }
        if !guide {
            self.wf.board = None;
            self.wf.state_asked = false;
        }
        // Adresse alle 4 s prüfen, solange das Board noch nicht antwortet und nicht gesendet wird (start_watch)
        if plan.route == "web" && plan.error.is_empty() && guide && !busy && self.wf.ping.as_ref().is_none_or(|p| p.0 != 1) {
            if self.wf.last_watch.is_none_or(|t| t.elapsed() >= Duration::from_secs(4)) {
                self.wf.last_watch = Some(std::time::Instant::now());
                self.wf_ping(true);
            }
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        let mut open = true;
        let mut act: Option<&str> = None;
        let mut new_choice: Option<String> = None;
        crate::theme::window(tx.t("wifi.title")).id(egui::Id::unique("wifi-win")).open(&mut open).collapsible(false).default_width(440.0).show(ctx, |ui| {
            use crate::emotext::{label, label_lh};
            use crate::pagelook::{self as look, button_w, Tone};
            use crate::theme::{self, W, ACCENT, BORDER, DANGER, MUTED, SUCCESS, TEXT, WARNING};
            ui.set_width(ui.available_width().max(400.0));
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 9.0);
            let f = theme::font(10.9, W::Regular);
            let small = theme::font(9.4, W::Regular);
            let mono = theme::mono(10.4);
            // .dlg-row: Name links, Feld rechts 230 breit
            let row = |ui: &mut egui::Ui, text: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(egui::vec2((ui.available_width() - 236.0).max(80.0), 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.add(egui::Label::new(RichText::new(text).font(f.clone()).color(TEXT)).truncate()).on_hover_text(text);
                    });
                    ui.spacing_mut().item_spacing.x = 4.0;
                    add(ui);
                });
            };
            let fw_name = self.link.firmware.clone().unwrap_or_else(|| "?".into());
            label(ui, &tx.tv("wifi.board", &[("fw", fw_name)]), small.clone(), MUTED);
            row(ui, &tx.t("wifi.b.label"), &mut |ui| {
                let label = |b: &str| if b == "auto" { tx.tv("wifi.b.auto", &[("b", tx.t(&format!("wifi.b.{detected}")))]) } else { tx.t(&format!("wifi.b.{b}")) };
                crate::controls::combo("wifi-board")
                    .selected_text(RichText::new(label(&self.wf.choice)).font(mono.clone()))
                    .width(230.0)
                    .truncate()
                    .show_ui(ui, |ui| {
                        for b in BOARD_CHOICES {
                            if ui.selectable_label(self.wf.choice == b, label(b)).clicked() {
                                new_choice = Some(b.to_string());
                            }
                        }
                    })
                    .response
                    .on_hover_text(tx.t("wifi.b.tip"));
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                crate::controls::radio_value(ui, &mut self.wf.form.sta, true, RichText::new(tx.t("wifi.sta")).font(theme::font(10.66, W::Regular)));
                crate::controls::radio_value(ui, &mut self.wf.form.sta, false, RichText::new(tx.t("wifi.ap")).font(theme::font(10.66, W::Regular)));
            });
            row(ui, &tx.t("wifi.ssid"), &mut |ui| {
                ui.add(crate::theme::line(&mut self.wf.form.ssid).desired_width(184.0).font(mono.clone()).char_limit(64));
                if button_w(ui, "📶", Tone::Plain, !busy && fw != "none" && self.link.connected(), 34.0).on_hover_text(tx.t("wifi.scanTip")).clicked() {
                    act = Some("scan");
                }
            });
            if let Some(name) = self.wf.aps.show(ui, &tx, matches!(self.wf.work, Some(Work::Scan(_)))) {
                self.wf.form.ssid = name;
                self.wf.aps.shown = false;
                self.wf.focus_pw = true;
            }
            row(ui, &tx.t("wifi.pw"), &mut |ui| {
                let r = ui.add(crate::theme::line(&mut self.wf.form.pw).password(!self.wf.show_pw).desired_width(184.0).font(mono.clone()).char_limit(80));
                if std::mem::take(&mut self.wf.focus_pw) {
                    r.request_focus();
                }
                let tone = if self.wf.show_pw { Tone::Primary } else { Tone::Plain };
                if button_w(ui, "👁", tone, true, 34.0).on_hover_text(tx.t("wifi.showPw")).clicked() {
                    self.wf.show_pw = !self.wf.show_pw;
                }
            });
            // Zeichen-Prüfung (.wifi-chips)
            let form = &self.wf.form;
            if !form.ssid.is_empty() || !form.pw.is_empty() {
                let r = wifiplan::analyze(&format!("{}{}", form.ssid, form.pw));
                let mut chips: Vec<(egui::Color32, String)> = vec![];
                if !r.realtime.is_empty() {
                    chips.push((look::AMBER, format!("{} – {}", r.realtime.join(" "), tx.t("wifi.c.realtime"))));
                }
                if !r.non_ascii.is_empty() {
                    chips.push((look::AMBER, format!("{} – {}", r.non_ascii.join(" "), tx.t("wifi.c.nonAscii"))));
                }
                if !r.comment.is_empty() {
                    chips.push((BORDER, format!("{} – {}", r.comment.join(" "), tx.t("wifi.c.comment"))));
                }
                if r.space {
                    chips.push((BORDER, format!("· – {}", tx.t("wifi.c.space"))));
                }
                if chips.is_empty() {
                    chips.push((SUCCESS, tx.t("wifi.c.allOk")));
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    for (c, t) in chips {
                        let col = if c == BORDER { TEXT } else { c };
                        let w = (ui.max_rect().width() - 18.0).max(60.0);
                        egui::Frame::new().fill(crate::theme::BG_INPUT).stroke(egui::Stroke::new(1.0, c)).corner_radius(10).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                            ui.set_max_width(w);
                            ui.add(egui::Label::new(RichText::new(t).font(theme::font(9.1, W::Regular)).color(col)));
                        });
                    }
                });
            }
            if !self.wf.form.ssid.is_empty() {
                if plan.error.is_empty() {
                    label(ui, &format!("✓ {}", tx.t(if plan.route == "web" { "wifi.route.web" } else { "wifi.route.serial" })), theme::font(9.9, W::Regular), SUCCESS);
                } else {
                    label(ui, &format!("✕ {}", tx.t(plan.error)), theme::font(9.9, W::Regular), DANGER);
                }
            }
            for n in &plan.notes {
                label(ui, &tx.t(n), small.clone(), MUTED);
            }
            row(ui, &tx.t("wifi.name"), &mut |ui| {
                ui.add(crate::theme::line(&mut self.wf.form.name).hint_text(tx.t("wifi.namePh")).desired_width(222.0).font(mono.clone()).char_limit(64)).on_hover_text(tx.t("wifi.nameTip"));
            });
            if !slug.is_empty() {
                let pre = if slug != self.wf.form.name.trim() { format!("{} ", tx.tv("wifi.nameAs", &[("h", slug.clone())])) } else { String::new() };
                label(ui, &format!("{pre}{}", tx.tv("wifi.nameLocal", &[("h", slug.clone())])), small.clone(), MUTED);
            }
            // Erst-Einrichtung über das eigene WLAN des Boards (.wifi-guide): nur über USB, wenn über die Weboberfläche gesendet wird
            if guide {
                let name = if !self.wf.ap_name.is_empty() {
                    self.wf.ap_name.clone()
                } else if fw == "grblhal" {
                    String::new()
                } else {
                    "MKS_DLC".into()
                };
                let (kind, now, full) = guide_now(&tx, self.wf.board.as_ref(), &name);
                let gf = theme::font(9.9, W::Regular);
                egui::Frame::new().fill(ACCENT.gamma_multiply(0.08)).stroke(egui::Stroke::new(1.0, ACCENT.gamma_multiply(0.5))).corner_radius(8).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if full {
                        label(ui, &tx.t("wifi.g.title"), theme::font(9.9, W::Bold), TEXT);
                    }
                    let col = match kind {
                        1 => SUCCESS,
                        2 => WARNING,
                        _ => TEXT,
                    };
                    let edge = if kind == 1 || kind == 2 { egui::Stroke::new(1.0, col.gamma_multiply(0.5)) } else { egui::Stroke::NONE };
                    egui::Frame::new().fill(crate::theme::BG_INPUT).stroke(edge).corner_radius(6).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        label_lh(ui, &now, theme::font(9.6, W::Regular), col, 1.4);
                    });
                    if full {
                        let ap = if name.is_empty() { "?".to_string() } else { name.clone() };
                        let steps = [tx.tv("wifi.g.s1", &[("ap", ap)]), tx.tv("wifi.g.s2", &[("ip", BOARD_AP_IP.into())]), tx.t("wifi.g.s3")];
                        for (i, st) in steps.iter().enumerate() {
                            label_lh(ui, &format!("{}. {st}", i + 1), gf.clone(), TEXT, 1.4);
                        }
                    }
                    if look::button(ui, &format!("📡 {}", tx.t("wifi.g.apOn")), false, false, !busy && self.link.connected()).on_hover_text(tx.t("wifi.g.apOnTip")).clicked() {
                        self.wf.ap_confirm = true;
                    }
                });
            }
            if plan.route == "web" && plan.error.is_empty() {
                row(ui, &tx.t("wifi.host"), &mut |ui| {
                    ui.add(crate::theme::line(&mut self.wf.form.host).hint_text(BOARD_AP_IP).desired_width(184.0).font(mono.clone()).char_limit(64));
                    if button_w(ui, "🔎", Tone::Plain, self.wf.ping_job.is_none(), 34.0).on_hover_text(tx.t("wifi.pingTip")).clicked() {
                        act = Some("ping");
                    }
                });
                if let Some((k, t)) = &self.wf.ping {
                    let col = match k {
                        1 => SUCCESS,
                        2 => DANGER,
                        _ => MUTED,
                    };
                    label(ui, t, small.clone(), col);
                }
            }
            egui::CollapsingHeader::new(RichText::new(tx.t("wifi.cmds")).font(small.clone()).color(MUTED)).id_salt("wifi-cmds").default_open(false).show(ui, |ui| {
                let mut s = shown_lines(&plan).join("\n");
                if plan.route == "web" {
                    let h = self.wf.form.host.trim();
                    s.push_str(&format!("\n(→ http://{}/command?plain=…)", if h.is_empty() { "IP" } else { h }));
                }
                egui::Frame::new().fill(crate::theme::BG_INPUT).corner_radius(6).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(s).font(theme::mono(9.4))).wrap());
                });
            });
            if let Some((ok, t)) = &self.wf.result {
                label_lh(ui, t, theme::font(10.14, W::Regular), if *ok { SUCCESS } else { DANGER }, 1.45);
            }
            if self.wf.restart.is_some() && look::button(ui, &format!("↻ {}", tx.t("wifi.restart")), false, false, !busy).clicked() {
                self.wf.ask_restart = true;
            }
            let need_host = plan.route == "web" && self.wf.form.host.trim().is_empty();
            let send_off = busy || !plan.error.is_empty() || (self.wf.form.ssid.is_empty() && !name_only) || need_host || fw == "none" || !self.link.connected();
            // .dlg-buttons: Abbrechen 1 Teil, Senden 2 Teile breit
            let third = (ui.available_width() - 8.0) / 3.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if button_w(ui, &tx.t("dlg.cancel"), Tone::Plain, true, third).clicked() {
                    act = Some("close");
                }
                if button_w(ui, &tx.t("wifi.send"), Tone::Primary, !send_off, 2.0 * third).on_hover_text(tx.t("wifi.btnTip")).clicked() {
                    act = Some("send");
                }
            });
        });
        if let Some(c) = new_choice {
            crate::rpanel::store_keys(self, &[(KEY_BOARD, c.clone())]);
            self.wf.choice = c;
        }
        if self.wf.ap_confirm {
            let mut answer = None;
            crate::pagelook::modal(ctx, "wifi-ap-on", 420.0, |ui| {
                answer = ask_box(ui, &tx.t("wifi.g.apOnConfirm"), &tx.t("dlg.cancel"), &format!("📡 {}", tx.t("wifi.g.apOn")));
            });
            if let Some(a) = answer {
                self.wf.ap_confirm = false;
                if a {
                    self.wf_ap_on(&fw, mks);
                }
            }
        }
        if self.wf.ask_restart {
            let mut answer = None;
            crate::pagelook::modal(ctx, "wifi-restart", 420.0, |ui| {
                answer = ask_box(ui, &tx.t("wifi.restartConfirm"), &tx.t("dlg.cancel"), &tx.t("wifi.restart"));
            });
            if let Some(a) = answer {
                self.wf.ask_restart = false;
                if a {
                    self.wf_restart();
                }
            }
        }
        match act {
            Some("close") => open = false,
            Some("send") => self.wf_send(plan),
            Some("ping") => self.wf_ping(false),
            Some("scan") => self.wf_scan(&fw),
            _ => {}
        }
        if !open {
            // Passwort nicht im Speicher liegen lassen
            self.wf.form.pw.clear();
            self.wf.open = false;
        }
    }
}

/// Rückfrage: Text, Abbrechen links, Ja rechts
fn ask_box(ui: &mut egui::Ui, text: &str, no: &str, yes: &str) -> Option<bool> {
    use crate::pagelook::{button_w, Tone};
    crate::emotext::label_lh(ui, text, crate::theme::font(11.4, crate::theme::W::Regular), crate::theme::TEXT, 1.4);
    ui.add_space(8.0);
    let half = (ui.available_width() - 8.0) / 2.0;
    let mut answer = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if button_w(ui, no, Tone::Plain, true, half).clicked() {
            answer = Some(false);
        }
        if button_w(ui, yes, Tone::Primary, true, half).clicked() {
            answer = Some(true);
        }
    });
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl;
    use crate::mach::Link;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    fn fake() -> (Link, fakegrbl::Board) {
        let (b, r, w) = fakegrbl::Board::start([0.0; 3], [0.0; 3], Box::new(|_| false));
        let mut link = Link::default();
        link.attach(r, w);
        let t0 = Instant::now();
        while link.welcomes == 0 && t0.elapsed().as_secs() < 3 {
            link.poll(&Texts::new("en"));
            std::thread::sleep(Duration::from_millis(5));
        }
        (link, b)
    }

    fn board<'a>(fw: &'a str, s: &'a HashMap<String, String>, info: &'a [String], target: &'a str) -> Board<'a> {
        Board { connected: true, firmware: fw, settings: s, info, target }
    }

    #[test]
    fn guide_reads_the_board_like_the_app() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(pick_mode(&l(&["ok", "[ESP110] esp110 = sta  "])), "sta");
        assert_eq!(pick_mode(&l(&["$WiFi/Mode=AP"])), "AP");
        assert_eq!(pick_mode(&l(&["Radio/Mode =", "nothing"])), "");
        assert_eq!(pick_ip(&l(&["IP: 192.168.1.40"])), "192.168.1.40");
        assert_eq!(pick_ip(&l(&["IP:192.168.4.1"])), "192.168.4.1");
        assert_eq!(pick_ip(&l(&["10.0.0.7"])), "10.0.0.7");
        assert_eq!(pick_ip(&l(&["ip 10.0.0.7", "The IP 1.2.3.4", "1.2.3.4x"])), "");
        assert_eq!(ap_on_lines("fluidnc", false), &["$WiFi/Mode=AP", "$Bye"]);
        assert_eq!(ap_on_lines("grblhal", true), &["$73=2"]);
        assert_eq!(ap_on_lines("esp32", true), &["[ESP110]AP", "$50=1", "[ESP444]RESTART"]);
        assert_eq!(ap_on_lines("esp32", false), &["[ESP110]AP", "[ESP444]RESTART"]);
        let tx = Texts::new("en");
        let home = BoardWifi { mode: "STA".into(), ip: "192.168.1.40".into(), ap_name: String::new() };
        let (k, t, full) = guide_now(&tx, Some(&home), "MKS_DLC");
        assert_eq!((k, full), (2, false));
        assert!(t.contains("192.168.1.40"));
        let ap = BoardWifi { mode: "AP".into(), ip: BOARD_AP_IP.into(), ap_name: String::new() };
        let (k, t, full) = guide_now(&tx, Some(&ap), "MKS_DLC32");
        assert_eq!((k, full), (1, true));
        assert!(t.contains("MKS_DLC32"));
        assert_eq!(guide_now(&tx, None, "x").1, tx.t("wifi.g.reading"));
        assert_eq!(guide_now(&tx, Some(&BoardWifi::default()), "x").1, tx.t("wifi.g.nowUnknown"));
        for k in ["wifi.g.title", "wifi.g.s1", "wifi.g.s2", "wifi.g.s3", "wifi.g.apOn", "wifi.g.apOnTip", "wifi.g.apOnConfirm", "wifi.g.apOnDone", "wifi.g.apOnHal",
            "wifi.pingTip", "wifi.pinging", "wifi.pingOk", "wifi.pingFail", "wifi.pingFailAp"] {
            for (lang, _) in crate::texts::LANGS {
                assert!(Texts::new(lang).has_key(k), "{lang}: {k}");
            }
        }
    }

    #[test]
    fn detection_like_the_app() {
        let none = HashMap::new();
        let mut s53 = HashMap::new();
        s53.insert("$53".to_string(), "x".to_string());
        let i_max = vec!["[VER:1.1h.MKS DLC32 MAX V1.0.10:]".to_string()];
        assert_eq!(detect(&board("Grbl 1.1h", &none, &[], "/dev/tty.usb")), "none");
        assert_eq!(detect(&board("Grbl 1.1h", &none, &[], "tcp://10.0.0.5:8080")), "esp32");
        assert_eq!(detect(&board("Grbl 1.1h", &none, &i_max, "/dev/x")), "mks");
        assert_eq!(detect(&board("Grbl 1.1h", &s53, &[], "tcp://h")), "mks");
        assert_eq!(detect(&board("FluidNC v3.7.12", &none, &[], "/dev/x")), "fluidnc");
        assert_eq!(detect(&board("grblHAL 1.1f", &none, &[], "/dev/x")), "grblhal");
        assert_eq!(detect(&board("Marlin 2.1", &none, &[], "/dev/x")), "none");
        assert_eq!(resolve("mks", &board("Grbl 1.1h", &none, &[], "/dev/x")), ("esp32".into(), true));
        let mut off = board("FluidNC", &none, &[], "");
        off.connected = false;
        assert_eq!(resolve("fluidnc", &off), ("none".into(), false));
    }

    #[test]
    fn mask_and_scrub_hide_passwords() {
        assert_eq!(mask("$Sta/Password=geheim!1"), format!("$Sta/Password={HIDDEN}"));
        assert_eq!(mask("[ESP101]geheim"), format!("[ESP101]{HIDDEN}"));
        assert_eq!(mask("$54=geheim"), format!("$54={HIDDEN}"));
        assert_eq!(scrub("http-500: Error: bad value geh eim", "geh eim"), format!("http-500: Error: bad value {HIDDEN}"));
        assert_eq!(scrub("x geh%20eim", "geh eim"), format!("x {HIDDEN}"));
        let w = parse_wifi_info(&["[MSG:Mode=STA:SSID=Home:Status=Connected:IP=192.168.1.40]".into()]).unwrap();
        assert_eq!((w.mode.as_str(), w.ip.as_str()), ("STA", "192.168.1.40"));
        assert_eq!(tcp_host("tcp://mks.local:8080"), "mks.local");
    }

    /// MKS DLC32 MAX über USB: genau die Zeilen der App ans (Schein-)Board, Passwort nie im Protokoll
    #[test]
    fn mks_serial_send_never_logs_the_password() {
        let pw = "Sup3rGeheim";
        let form = Form { sta: true, ssid: "Werkstatt".into(), pw: pw.into(), name: String::new(), host: BOARD_AP_IP.into() };
        let (plan, _, _) = make_plan("esp32", true, &form, &HashMap::new(), "");
        assert_eq!(plan.route, "serial");
        let want = wifiplan::plan("esp32", true, "Werkstatt", pw, true, None, true, "", None, "$320");
        assert_eq!(plan.lines, want.lines);
        assert!(plan.lines.iter().any(|l| l.contains(pw)));
        assert!(shown_lines(&plan).iter().all(|l| !l.contains(pw)));

        let (link, b) = fake();
        let logs = Arc::new(Mutex::new(Vec::<String>::new()));
        let l2 = logs.clone();
        let io = Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), Texts::new("en"), Box::new(move |s| l2.lock().unwrap().push(s)));
        let web = |_: &str, _: &str| -> Result<String, String> { panic!("no web") };
        let ask = |_: &str| vec![];
        let out = run_send(&io, &plan, &form, &web, &ask, false);
        assert!(matches!(out, Outcome::Switched { .. } | Outcome::Failed(_)), "{out:?}");
        // was das Board bekam: genau die Zeilen des Plans (die Schein-Steuerung kennt $5x nicht: Fehler, Abbruch)
        let got = b.lines();
        assert_eq!(got.first(), plan.lines.first());
        let all = logs.lock().unwrap().join("\n");
        assert!(!all.contains(pw), "{all}");
        assert!(all.contains(&Texts::new("en").t("wifi.logSecret")) || !plan.secret.is_empty());
    }

    /// Weboberfläche: erst [ESP800], dann alle Zeilen; Fehlertext ohne Passwort
    #[test]
    fn web_route_sends_all_lines_and_scrubs_errors() {
        let pw = "pa!ss?wort";
        let form = Form { sta: true, ssid: "Home".into(), pw: pw.into(), name: String::new(), host: "192.168.4.1".into() };
        let (plan, _, _) = make_plan("esp32", false, &form, &HashMap::new(), "");
        assert_eq!(plan.route, "web");
        let (link, _b) = fake();
        let logs = Arc::new(Mutex::new(Vec::<String>::new()));
        let l2 = logs.clone();
        let io = Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), Texts::new("en"), Box::new(move |s| l2.lock().unwrap().push(s)));
        let sent = Arc::new(Mutex::new(Vec::<String>::new()));
        let s2 = sent.clone();
        let web = move |h: &str, c: &str| -> Result<String, String> {
            assert_eq!(h, "192.168.4.1");
            s2.lock().unwrap().push(c.to_string());
            Ok("ok".into())
        };
        let out = run_send(&io, &plan, &form, &web, &|_| vec![], false);
        assert!(matches!(out, Outcome::Done { .. }), "{out:?}");
        let mut want = vec!["[ESP800]".to_string()];
        want.extend(plan.lines.iter().cloned());
        assert_eq!(*sent.lock().unwrap(), want);
        assert!(!logs.lock().unwrap().join("\n").contains(pw));
        // Board lehnt ab und wiederholt das Passwort: nicht in der Meldung
        let bad = move |_: &str, c: &str| -> Result<String, String> { if c == "[ESP800]" { Ok(String::new()) } else { Err(format!("http-500: Invalid value {c}")) } };
        let Outcome::Failed(e) = run_send(&io, &plan, &form, &bad, &|_| vec![], false) else { panic!() };
        assert!(!e.contains(pw), "{e}");
        assert!(!logs.lock().unwrap().join("\n").contains(pw));
    }

    #[test]
    fn texts_exist_in_every_language() {
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for k in [
                "wifi.title", "wifi.board", "wifi.b.label", "wifi.b.tip", "wifi.b.auto", "wifi.b.mks", "wifi.b.esp32", "wifi.b.fluidnc", "wifi.b.grblhal", "wifi.b.none",
                "wifi.sta", "wifi.ap", "wifi.ssid", "wifi.pw", "wifi.showPw", "wifi.name", "wifi.namePh", "wifi.nameTip", "wifi.host", "wifi.nameAs", "wifi.nameLocal",
                "wifi.c.realtime", "wifi.c.nonAscii", "wifi.c.comment", "wifi.c.space", "wifi.c.allOk", "wifi.route.web", "wifi.route.serial", "wifi.cmds", "wifi.send",
                "wifi.btnTip", "wifi.restart", "wifi.restartConfirm", "wifi.restarted", "wifi.sending", "wifi.failed", "wifi.done", "wifi.powerCycle", "wifi.switched",
                "wifi.switchedAp", "wifi.switchedNoAnswer", "wifi.joinedAt", "wifi.joinFailed", "wifi.logSent", "wifi.logSecret", "wifi.err.rejected",
                "wifi.err.webRejected", "wifi.pingFail", "wifi.pingFailAp", "wifi.note.nameOnly", "fl.err.cancelled",
            ] {
                assert!(tx.has(k), "{l}: {k}");
            }
        }
    }
}
