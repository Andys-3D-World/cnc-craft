//! FENSTER „WLAN EINRICHTEN“ IM PROBESTÜCK – wie src-ui/wifih.rs (Ablauf) mit wifiplan.rs (src-wasm, was wird wie
//! geschickt) und camfetch::web_command (Weg über die Weboberfläche des Boards, esp_web_command in lib.rs).
//!
//! Passwörter: über die Leitung immer still geschickt (nicht in die Konsole), im Protokoll steht statt der Zeile
//! „wifi.logSecret“, in der Befehlsliste ist der geheime Teil verdeckt (mask). Fehlertexte des Boards werden
//! zusätzlich von einem enthaltenen Passwort gereinigt.
//!
//! Anders als die App: keine WLAN-Suche ([ESP410]) und keine Erst-Einrichtungs-Anleitung über das Board-WLAN;
//! Board-Erkennung aus Firmware-Meldung, $$-Werten und einer stillen $I-Abfrage beim Öffnen.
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
const BOARD_AP_IP: &str = "192.168.4.1";
const HIDDEN: &str = "••••••••";

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
fn ci_at(s: &[char], i: usize, p: &str) -> bool {
    let p: Vec<char> = p.chars().collect();
    i + p.len() <= s.len() && s[i..i + p.len()].iter().zip(&p).all(|(a, b)| a.eq_ignore_ascii_case(b))
}
fn cs_at(s: &[char], i: usize, p: &str) -> bool {
    let p: Vec<char> = p.chars().collect();
    i + p.len() <= s.len() && s[i..i + p.len()] == p[..]
}
fn ip_at(s: &[char], i: usize) -> Option<usize> {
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
            if io.stopped() {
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
                io.log(tx.tv("wifi.joinedAt", &[("ssid", f.ssid.clone()), ("ip", found.clone())]));
            }
            joined = Some(if found.is_empty() { Err(()) } else { Ok(found) });
        }
        return Outcome::Switched { key, joined };
    }
    Outcome::Done { restart: (!plan.restart.is_empty()).then(|| (plan.route.to_string(), plan.restart.clone(), f.host.trim().to_string())) }
}

enum Work {
    Info(JoinHandle<Vec<String>>),
    Send(JoinHandle<Outcome>, Receiver<String>),
    Restart(JoinHandle<()>),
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
        let Some(w) = &self.wf.work else { return };
        ctx.request_repaint_after(Duration::from_millis(100));
        let done = match w {
            Work::Info(h) => h.is_finished(),
            Work::Restart(h) => h.is_finished(),
            Work::Send(h, _) => h.is_finished(),
        };
        let lines: Vec<String> = match w {
            Work::Send(_, rx) => rx.try_iter().collect(),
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
        let mut open = true;
        let mut act: Option<&str> = None;
        let mut new_choice: Option<String> = None;
        egui::Window::new(tx.t("wifi.title")).id(egui::Id::unique("wifi-win")).open(&mut open).collapsible(false).default_width(480.0).show(ctx, |ui| {
            let fw_name = self.link.firmware.clone().unwrap_or_else(|| "?".into());
            ui.label(RichText::new(tx.tv("wifi.board", &[("fw", fw_name)])).color(crate::theme::MUTED));
            ui.horizontal(|ui| {
                ui.label(tx.t("wifi.b.label"));
                let label = |b: &str| if b == "auto" { tx.tv("wifi.b.auto", &[("b", tx.t(&format!("wifi.b.{detected}")))]) } else { tx.t(&format!("wifi.b.{b}")) };
                egui::ComboBox::from_id_salt("wifi-board").selected_text(label(&self.wf.choice)).width(300.0).show_ui(ui, |ui| {
                    for b in BOARD_CHOICES {
                        if ui.selectable_label(self.wf.choice == b, label(b)).clicked() {
                            new_choice = Some(b.to_string());
                        }
                    }
                })
                .response
                .on_hover_text(tx.t("wifi.b.tip"));
            });
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.wf.form.sta, true, tx.t("wifi.sta"));
                ui.radio_value(&mut self.wf.form.sta, false, tx.t("wifi.ap"));
            });
            egui::Grid::new("wifi-grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label(tx.t("wifi.ssid"));
                ui.add(egui::TextEdit::singleline(&mut self.wf.form.ssid).desired_width(260.0).char_limit(64));
                ui.end_row();
                ui.label(tx.t("wifi.pw"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.wf.form.pw).password(!self.wf.show_pw).desired_width(230.0).char_limit(80));
                    if ui.selectable_label(self.wf.show_pw, "●").on_hover_text(tx.t("wifi.showPw")).clicked() {
                        self.wf.show_pw = !self.wf.show_pw;
                    }
                });
                ui.end_row();
                ui.label(tx.t("wifi.name"));
                ui.add(egui::TextEdit::singleline(&mut self.wf.form.name).hint_text(tx.t("wifi.namePh")).desired_width(260.0).char_limit(64)).on_hover_text(tx.t("wifi.nameTip"));
                ui.end_row();
                if plan.route == "web" && plan.error.is_empty() {
                    ui.label(tx.t("wifi.host"));
                    ui.add(egui::TextEdit::singleline(&mut self.wf.form.host).desired_width(160.0).char_limit(64));
                    ui.end_row();
                }
            });
            if !slug.is_empty() {
                let pre = if slug != self.wf.form.name.trim() { format!("{} ", tx.tv("wifi.nameAs", &[("h", slug.clone())])) } else { String::new() };
                ui.label(RichText::new(format!("{pre}{}", tx.tv("wifi.nameLocal", &[("h", slug.clone())]))).color(crate::theme::MUTED));
            }
            // Zeichen-Prüfung
            let f = &self.wf.form;
            if !f.ssid.is_empty() || !f.pw.is_empty() {
                let r = wifiplan::analyze(&format!("{}{}", f.ssid, f.pw));
                let mut chips = vec![];
                if !r.realtime.is_empty() {
                    chips.push((true, format!("{} – {}", r.realtime.join(" "), tx.t("wifi.c.realtime"))));
                }
                if !r.non_ascii.is_empty() {
                    chips.push((true, format!("{} – {}", r.non_ascii.join(" "), tx.t("wifi.c.nonAscii"))));
                }
                if !r.comment.is_empty() {
                    chips.push((false, format!("{} – {}", r.comment.join(" "), tx.t("wifi.c.comment"))));
                }
                if r.space {
                    chips.push((false, format!("· – {}", tx.t("wifi.c.space"))));
                }
                if chips.is_empty() {
                    ui.label(RichText::new(tx.t("wifi.c.allOk")).color(crate::theme::SUCCESS));
                }
                for (warn, c) in chips {
                    ui.label(RichText::new(c).color(if warn { crate::theme::WARNING } else { crate::theme::MUTED }));
                }
            }
            if !self.wf.form.ssid.is_empty() {
                if !plan.error.is_empty() {
                    ui.label(RichText::new(format!("× {}", tx.t(plan.error))).color(crate::theme::DANGER));
                } else {
                    ui.label(RichText::new(format!("✓ {}", tx.t(if plan.route == "web" { "wifi.route.web" } else { "wifi.route.serial" }))).color(crate::theme::SUCCESS));
                }
            }
            for n in &plan.notes {
                ui.label(RichText::new(tx.t(n)).color(crate::theme::MUTED));
            }
            egui::CollapsingHeader::new(tx.t("wifi.cmds")).id_salt("wifi-cmds").default_open(false).show(ui, |ui| {
                let mut s = shown_lines(&plan).join("\n");
                if plan.route == "web" {
                    let h = self.wf.form.host.trim();
                    s.push_str(&format!("\n(→ http://{}/command?plain=…)", if h.is_empty() { "IP" } else { h }));
                }
                ui.label(RichText::new(s).font(crate::theme::mono(10.0)));
            });
            ui.separator();
            let need_host = plan.route == "web" && self.wf.form.host.trim().is_empty();
            let send_off = busy || !plan.error.is_empty() || (self.wf.form.ssid.is_empty() && !name_only) || need_host || fw == "none" || !self.link.connected();
            ui.horizontal(|ui| {
                if ui.button(tx.t("dlg.cancel")).clicked() {
                    act = Some("close");
                }
                if ui.add_enabled(!send_off, egui::Button::new(tx.t("wifi.send"))).on_hover_text(tx.t("wifi.btnTip")).clicked() {
                    act = Some("send");
                }
                if self.wf.restart.is_some() && ui.add_enabled(!busy, egui::Button::new(format!("↻ {}", tx.t("wifi.restart")))).clicked() {
                    self.wf.ask_restart = true;
                }
            });
            if let Some((ok, t)) = &self.wf.result {
                ui.label(RichText::new(t).color(if *ok { crate::theme::TEXT } else { crate::theme::DANGER }));
            }
        });
        if let Some(c) = new_choice {
            crate::rpanel::store_keys(self, &[(KEY_BOARD, c.clone())]);
            self.wf.choice = c;
        }
        if self.wf.ask_restart {
            let mut answer = None;
            egui::Modal::new(egui::Id::unique("wifi-restart")).show(ctx, |ui| {
                ui.label(tx.t("wifi.restartConfirm"));
                ui.horizontal(|ui| {
                    if ui.button(RichText::new(tx.t("dlg.cancel")).strong()).clicked() {
                        answer = Some(false);
                    }
                    if ui.button(tx.t("wifi.restart")).clicked() {
                        answer = Some(true);
                    }
                });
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
            _ => {}
        }
        if !open {
            // Passwort nicht im Speicher liegen lassen
            self.wf.form.pw.clear();
            self.wf.open = false;
        }
    }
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
