//! FREQUENZUMRICHTER (Modbus) IM REITER MASCHINE → WERKZEUG – wie src-ui/vfdw.rs der App (nur Fräse):
//! Einstellungen laden/merken (`cnc_craft_vfd`, gelesen aus der App + eigene Werte, geschrieben nur in die Datei des
//! Probestücks), Registerkarte (eigenes Profil bearbeitbar), Felder prüfen, Ports, Verbinden/Trennen, Ist-Drehzahl und
//! Störung jede Sekunde. Felder, Fehlertexte und Anzeige rechnet src-wasm/vfdui.rs (wie in der App), die Verbindung
//! vfd.rs der App über vfdlink.rs.
//!
//! Sicherheit (nichts an einem echten Umrichter ausprobiert): Verbinden schreibt kein Register; vorwärts/rückwärts nur
//! auf Knopfdruck; Stopp ist immer bedienbar, solange verbunden; Trennen und Schließen schicken vorher Stopp.
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{DANGER, MUTED, SUCCESS, TEXT};
use crate::vfd::{builtin_profiles, VfdProfile};
use crate::vfdlink::{Cmd, Reply, VfdLink};
use crate::vfdui;
use crate::App;
use eframe::egui::{self, vec2, RichText};
use serde_json::{json, Map, Value};
use std::time::{Duration, Instant};

pub const KEY: &str = "cnc_craft_vfd";
const CUSTOM: &str = "custom";
const UNITS: [&str; 4] = ["hz100", "hz10", "rpm", "percent100"];
/// defaults() der App (src-ui/vfdw.rs)
const DEFAULTS: &str = r#"{"link":"rtu","port":"","baud":9600,"parity":"N","host":"","unit":1,"profile":"delta","maxRpm":24000,"maxHz":400,"rpm":12000,"custom":{"id":"custom","name":"","controlReg":8192,"cmdFwd":18,"cmdRev":34,"cmdStop":1,"speedReg":8193,"speedUnit":"hz100","actual":{"reg":8451,"read":"holding"},"actualUnit":"hz100","fault":{"reg":8448,"read":"holding"}}}"#;
const BAUDS: [u32; 6] = [4800, 9600, 19200, 38400, 57600, 115200];

/// Anzeige von Ist-Drehzahl und Störung (statusView)
#[derive(Clone, Default)]
struct View {
    state: String,
    on: bool,
    fault: String,
    danger: bool,
}

pub struct VfdUi {
    /// Einstellungen wie das JavaScript-Objekt der App
    s: Value,
    loaded: bool,
    profiles: Vec<VfdProfile>,
    pub connected: bool,
    /// Verbinden/Trennen unterwegs (Knopf gesperrt wie `disabled` in der App)
    busy: bool,
    polling: bool,
    fail: u32,
    next_poll: Option<Instant>,
    ports: Vec<crate::serial::PortEntry>,
    scanned: bool,
    /// Text der Eingabefelder (Zahlen, Adresse, Register)
    buf: Map<String, Value>,
    map_open: bool,
    view: View,
    link: VfdLink,
}

impl Default for VfdUi {
    fn default() -> Self {
        VfdUi {
            s: defaults(),
            loaded: false,
            profiles: Vec::new(),
            connected: false,
            busy: false,
            polling: false,
            fail: 0,
            next_poll: None,
            ports: Vec::new(),
            scanned: false,
            buf: Map::new(),
            map_open: false,
            view: View::default(),
            link: VfdLink::default(),
        }
    }
}

fn defaults() -> Value {
    serde_json::from_str(DEFAULTS).unwrap_or(Value::Null)
}

/// {...a, ...b} (Object.assign) – nur Objekte, wie in der App
fn assign(parts: &[&Value]) -> Value {
    let mut out = Map::new();
    for p in parts {
        if let Some(o) = p.as_object() {
            for (k, v) in o {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    Value::Object(out)
}

/// Einstellungen aus dem gespeicherten Text (load() der App): kaputt oder kein Objekt = Standard
pub fn load_text(raw: Option<&str>) -> Value {
    let d = defaults();
    let Some(o) = raw.filter(|r| !r.is_empty()).and_then(|r| serde_json::from_str::<Value>(r).ok()).filter(Value::is_object) else { return d };
    let custom = assign(&[&d["custom"], o.get("custom").filter(|c| c.is_object()).unwrap_or(&json!({})), &json!({ "id": CUSTOM })]);
    assign(&[&d, &o, &json!({ "custom": custom })])
}

/// Zahl wie JSON.stringify (9600, nicht 9600.0)
fn num(v: f64) -> Value {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 9.0e15 {
        json!(v as i64)
    } else if v.is_finite() {
        json!(v)
    } else {
        Value::Null
    }
}

/// String(v) wie in JavaScript für die Werte hier (Zahlen, Text)
fn js_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => crate::jsmath::js_num(n.as_f64().unwrap_or(f64::NAN)),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

/// "0x" + n.toString(16).toUpperCase().padStart(4, "0")
pub fn hex(v: &Value) -> Option<String> {
    let n = v.as_f64()?;
    if n.fract() != 0.0 || n < 0.0 {
        return Some(js_str(v));
    }
    let s = format!("{:X}", n as u64);
    Some(format!("0x{}{s}", "0".repeat(4usize.saturating_sub(s.len()))))
}

/// Fehler → Text (errText der App über vfdui::err)
pub fn err_text(tx: &crate::texts::Texts, e: &str) -> String {
    let r = vfdui::err(e);
    if let Some(raw) = r.get("raw").and_then(Value::as_str) {
        return raw.to_string();
    }
    key_text(tx, &r)
}

/// {k, p} → übersetzter Text
fn key_text(tx: &crate::texts::Texts, kt: &Value) -> String {
    let k = kt["k"].as_str().unwrap_or("");
    let vars: Vec<(&str, String)> = kt.get("p").and_then(Value::as_object).map(|p| p.iter().map(|(k, v)| (k.as_str(), js_str(v))).collect()).unwrap_or_default();
    tx.tv(k, &vars)
}

impl VfdUi {
    fn sv(&self, k: &str) -> &Value {
        &self.s[k]
    }
    fn sset(&mut self, k: &str, v: Value) {
        if let Some(o) = self.s.as_object_mut() {
            o.insert(k.into(), v);
        }
    }
    fn is_custom(&self) -> bool {
        self.sv("profile").as_str() == Some(CUSTOM)
    }
    /// gewähltes Profil als Daten (eingebaut oder eigenes)
    fn profile(&self) -> Option<Value> {
        if self.is_custom() {
            return Some(self.sv("custom").clone()).filter(Value::is_object);
        }
        let want = self.sv("profile").as_str().unwrap_or("");
        self.profiles.iter().find(|p| p.id == want).and_then(|p| serde_json::to_value(p).ok())
    }
    fn save(&self) {
        let mut own = crate::natstore::Store::load();
        own.set(KEY, self.s.to_string());
        let _ = own.save();
    }

    fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let st = crate::settings::Settings::load();
        self.s = load_text(st.get(KEY).as_deref());
        self.profiles = builtin_profiles();
        // gespeichertes Profil gibt es nicht (mehr): das erste
        let want = self.sv("profile").as_str().unwrap_or("").to_string();
        if want != CUSTOM && !self.profiles.iter().any(|p| p.id == want) {
            let first = self.profiles.first().map(|p| p.id.clone()).unwrap_or_else(|| CUSTOM.into());
            self.sset("profile", json!(first));
        }
        self.fill_bufs();
        self.fill_map();
        self.scan_ports();
    }

    /// Felder aus den Einstellungen (fill)
    fn fill_bufs(&mut self) {
        for k in ["host", "unit", "maxRpm", "maxHz", "rpm"] {
            let v = js_str(self.sv(k));
            self.buf.insert(k.into(), json!(v));
        }
    }

    /// Registerkarte anzeigen (fill_map): Werte des Profils in die Felder
    fn fill_map(&mut self) {
        let Some(p) = self.profile() else { return };
        let reg = |r: &Value| if r.is_object() { hex(&r["reg"]).unwrap_or_default() } else { String::new() };
        let vals = [
            ("controlReg", hex(&p["controlReg"]).unwrap_or_default()),
            ("speedReg", hex(&p["speedReg"]).unwrap_or_default()),
            ("cmdFwd", hex(&p["cmdFwd"]).unwrap_or_default()),
            ("cmdRev", hex(&p["cmdRev"]).unwrap_or_default()),
            ("cmdStop", hex(&p["cmdStop"]).unwrap_or_default()),
            ("speedUnit", js_str(&p["speedUnit"])),
            ("actualReg", reg(&p["actual"])),
            ("actualRead", p["actual"]["read"].as_str().unwrap_or("holding").to_string()),
            ("actualUnit", js_str(&p["actualUnit"])),
            ("faultReg", reg(&p["fault"])),
            ("faultRead", p["fault"]["read"].as_str().unwrap_or("holding").to_string()),
        ];
        for (k, v) in vals {
            self.buf.insert(format!("r.{k}"), json!(v));
        }
        if self.is_custom() {
            self.map_open = true;
        }
    }

    fn b(&self, k: &str) -> String {
        self.buf.get(k).and_then(Value::as_str).unwrap_or("").to_string()
    }

    /// Eingaben des eigenen Profils übernehmen (read_map). false = Pflichtfeld fehlt/ungültig
    fn read_map(&mut self, tx: &crate::texts::Texts) -> bool {
        if !self.is_custom() {
            return true;
        }
        let v = |k: &str| self.b(&format!("r.{k}"));
        let reg = |s: String| vfdui::reg(&s).map(num);
        let need: Vec<Option<Value>> = ["controlReg", "speedReg", "cmdFwd", "cmdRev", "cmdStop"].iter().map(|k| reg(v(k))).collect();
        let unit = |x: String| json!(if UNITS.contains(&x.as_str()) { x } else { "hz100".into() });
        let rd = |x: String| json!(if x == "input" { "input" } else { "holding" });
        let pair = |n: Option<Value>, read: &str| match n {
            None => Value::Null,
            Some(n) => json!({ "reg": n, "read": rd(v(read)) }),
        };
        let mut c = self.sv("custom").as_object().cloned().unwrap_or_default();
        c.insert("speedUnit".into(), unit(v("speedUnit")));
        c.insert("actualUnit".into(), unit(v("actualUnit")));
        c.insert("actual".into(), pair(reg(v("actualReg")), "actualRead"));
        c.insert("fault".into(), pair(reg(v("faultReg")), "faultRead"));
        let ok = need.iter().all(Option::is_some);
        if ok {
            for (k, n) in ["controlReg", "speedReg", "cmdFwd", "cmdRev", "cmdStop"].iter().zip(need) {
                c.insert((*k).into(), n.unwrap_or(Value::Null));
            }
            c.insert("name".into(), json!(tx.t("vfd.custom")));
        }
        self.sset("custom", Value::Object(c));
        ok
    }

    fn scan_ports(&mut self) {
        self.ports = crate::mach::Link::ports();
        self.scanned = true;
    }

    /// statusView der App (st = None: keine Antwort, Störungszeile bleibt)
    fn show_status(&mut self, tx: &crate::texts::Texts, st: Option<&crate::vfd::VfdStatus>) {
        let v = vfdui::status(&st.and_then(|s| serde_json::to_value(s).ok()).unwrap_or(Value::Null));
        self.view.state = key_text(tx, &v["state"]);
        self.view.on = v["on"].as_bool() == Some(true);
        match v.get("fault") {
            None => {}
            Some(Value::Null) => self.view.fault.clear(),
            Some(fv) => self.view.fault = key_text(tx, fv),
        }
        self.view.danger = v["danger"].as_bool() == Some(true);
    }
}

impl App {
    fn vfd_wake(&self, ctx: &egui::Context) -> Box<dyn Fn() + Send> {
        let c = ctx.clone();
        Box::new(move || c.request_repaint())
    }

    /// Antworten abholen, jede Sekunde den Zustand lesen (startPoll der App)
    pub fn vfd_poll(&mut self, ctx: &egui::Context) {
        while let Ok(r) = self.vfd.link.rx.try_recv() {
            match r {
                Reply::Connected(res) => {
                    self.vfd.busy = false;
                    match res {
                        Ok(st) => {
                            self.vfd.connected = true;
                            let name = self.vfd.profile().map(|p| js_str(&p["name"])).unwrap_or_default();
                            self.log(self.tx.tv("vfd.log.connected", &[("name", name)]));
                            self.vfd.show_status(&self.tx, Some(&st));
                            self.vfd.fail = 0;
                            self.vfd.next_poll = Some(Instant::now() + Duration::from_secs(1));
                        }
                        Err(e) => {
                            self.log(self.tx.tv("vfd.log.failed", &[("e", err_text(&self.tx, &e))]));
                            self.log(self.tx.t("vfd.log.help"));
                        }
                    }
                }
                Reply::Disconnected => {
                    self.vfd.busy = false;
                    self.vfd.connected = false;
                    self.log(self.tx.t("vfd.log.disconnected"));
                }
                Reply::Speed(rpm, res) => self.vfd_cmd_done(res, "vfd.log.speed", &[("rpm", crate::jsmath::js_num(rpm))]),
                Reply::Dir(d, res) => {
                    let k = match d {
                        "fwd" => "vfd.log.fwd",
                        "rev" => "vfd.log.rev",
                        _ => "vfd.log.stop",
                    };
                    self.vfd_cmd_done(res, k, &[]);
                }
                Reply::Status(res) => {
                    self.vfd.polling = false;
                    if !self.vfd.connected {
                        continue;
                    }
                    match res {
                        Ok(st) => {
                            self.vfd.show_status(&self.tx, Some(&st));
                            self.vfd.fail = 0;
                        }
                        Err(e) => {
                            // einmal melden, nicht jede Sekunde
                            self.vfd.fail += 1;
                            if self.vfd.fail == 3 {
                                self.log(self.tx.tv("vfd.log.lost", &[("e", err_text(&self.tx, &e))]));
                            }
                            if self.vfd.fail >= 3 {
                                self.vfd.show_status(&self.tx, None);
                            }
                        }
                    }
                }
            }
        }
        if self.vfd.connected {
            let now = Instant::now();
            if self.vfd.next_poll.is_none_or(|t| now >= t) {
                self.vfd.next_poll = Some(now + Duration::from_secs(1));
                if !self.vfd.polling {
                    self.vfd.polling = true;
                    let w = self.vfd_wake(ctx);
                    self.vfd.link.send(Cmd::Status, w);
                }
            }
            ctx.request_repaint_after(Duration::from_millis(1000));
        }
    }

    fn vfd_cmd_done(&mut self, res: Result<(), String>, ok_key: &str, vars: &[(&str, String)]) {
        match res {
            Ok(()) => self.log(self.tx.tv(ok_key, vars)),
            Err(e) => self.log(self.tx.tv("vfd.log.cmdFailed", &[("e", err_text(&self.tx, &e))])),
        }
    }

    /// Verbinden (do_connect der App)
    fn vfd_connect(&mut self, ctx: &egui::Context) {
        let tcp = self.vfd.sv("link").as_str() == Some("tcp");
        let host = crate::wifiplan::js_trim(&js_str(self.vfd.sv("host"))).to_string();
        let port = js_str(self.vfd.sv("port"));
        let target = if tcp { format!("tcp://{}", host.strip_prefix("tcp://").unwrap_or(&host)) } else { port.clone() };
        if if tcp { host.is_empty() } else { port.is_empty() } {
            self.log(self.tx.t("vfd.log.noTarget"));
            return;
        }
        if !self.vfd.read_map(&self.tx) {
            self.log(self.tx.t("vfd.err.custom"));
            return;
        }
        self.vfd.save();
        if self.vfd.profile().is_none() {
            self.log(self.tx.t("vfd.err.profile"));
            return;
        }
        let custom = if self.vfd.is_custom() {
            match serde_json::from_value::<VfdProfile>(self.vfd.sv("custom").clone()) {
                Ok(p) => Some(p),
                Err(e) => {
                    self.log(self.tx.tv("vfd.log.failed", &[("e", e.to_string())]));
                    return;
                }
            }
        } else {
            None
        };
        self.log(self.tx.tv("vfd.log.connecting", &[("target", target.clone())]));
        let s = &self.vfd.s;
        let cmd = Cmd::Connect {
            target,
            baud: f(&s["baud"]).clamp(0.0, u32::MAX as f64) as u32,
            parity: js_str(&s["parity"]),
            unit: f(&s["unit"]).clamp(0.0, 255.0) as u8,
            profile: js_str(&s["profile"]),
            custom,
            max_rpm: f(&s["maxRpm"]),
            max_hz: f(&s["maxHz"]),
        };
        self.vfd.busy = true;
        let w = self.vfd_wake(ctx);
        self.vfd.link.send(cmd, w);
    }

    fn vfd_disconnect(&mut self, ctx: &egui::Context) {
        self.vfd.next_poll = None;
        self.vfd.busy = true;
        let w = self.vfd_wake(ctx);
        self.vfd.link.send(Cmd::Disconnect, w);
    }

    /// Programm wird geschlossen (on_exit): Spindel am Umrichter anhalten
    pub fn vfd_on_exit(&mut self) {
        crate::vfdlink::stop_on_exit(self.vfd.connected || self.vfd.busy);
    }

    /// Der große Stopp hält auch die Spindel am Umrichter an – sie hängt an keiner Leitung der Steuerung, deren Reset sie
    /// sonst ausschaltet
    pub(crate) fn vfd_halt(&self) {
        if self.vfd.connected {
            self.vfd.link.send(Cmd::Dir("stop"), Box::new(|| {}));
        }
    }

    /// Abschnitt „Frequenzumrichter (Modbus)“ – nur Fräse (only-mill); solange er verbunden ist, bleibt sein Stopp überall
    pub fn vfd_section(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.project.bed_mode(self.project.active) != "mill" && !self.vfd.connected {
            return;
        }
        let t = self.tx.t("vfd.title");
        crate::rpsect::show(ui, "vfd.title", &t, true, |ui| self.vfd_body(ui, ctx));
    }

    fn vfd_body(&mut self, ui: &mut egui::Ui, ctx: egui::Context) {
        self.vfd.ensure_loaded();
        small(ui, &self.tx.t("vfd.intro"), MUTED);
        let tx = std::mem::replace(&mut self.tx, crate::texts::Texts::empty());
        let locked = self.vfd.connected;
        let mut changed = false;
        let w = ui.available_width();
        // Verbindung
        let link = js_str(self.vfd.sv("link"));
        let mut pick = link.clone();
        label(ui, &tx.t("vfd.link"), &tx.t("vfd.linkTip"));
        ui.add_enabled_ui(!locked, |ui| {
            crate::rpsect::combo("vfd-link").width(w - 8.0).selected_text(tx.t(if link == "tcp" { "vfd.linkTcp" } else { "vfd.linkRtu" })).show_ui(ui, |ui| {
                ui.selectable_value(&mut pick, "rtu".to_string(), tx.t("vfd.linkRtu"));
                ui.selectable_value(&mut pick, "tcp".to_string(), tx.t("vfd.linkTcp"));
            });
        });
        if pick != link {
            self.vfd.sset("link", json!(if pick == "tcp" { "tcp" } else { "rtu" }));
            changed = true;
        }
        if pick != "tcp" {
            // Port + Suchen
            label(ui, &tx.t("vfd.port"), &tx.t("vfd.portTip"));
            ui.horizontal(|ui| {
                let port = js_str(self.vfd.sv("port"));
                let mut sel = port.clone();
                let shown = if self.vfd.ports.iter().any(|p| p.name == port) { port.clone() } else { String::new() };
                ui.add_enabled_ui(!locked, |ui| {
                    let r = crate::rpsect::combo("vfd-port").width(w - 48.0).selected_text(if shown.is_empty() && self.vfd.ports.is_empty() { tx.t("m.noPorts") } else { shown }).show_ui(ui, |ui| {
                        // Namen kommen vom USB-Gerät: egui zeigt sie nur als Text
                        for p in &self.vfd.ports {
                            let label = if p.chip.is_empty() { p.name.clone() } else { format!("{} – {}", p.name, p.chip) };
                            ui.selectable_value(&mut sel, p.name.clone(), label);
                        }
                    });
                    r.response.on_hover_text(tx.t("vfd.portTip"));
                });
                if sel != port {
                    self.vfd.sset("port", json!(sel));
                    changed = true;
                }
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(30.0, 22.0)), Some("refresh"), "", !locked).on_hover_text(tx.t("vfd.scanTip")).clicked() {
                    self.vfd.scan_ports();
                }
            });
            ui.columns(2, |c| {
                label(&mut c[0], &tx.t("vfd.baud"), "");
                let baud = f(self.vfd.sv("baud"));
                let mut b = baud;
                c[0].add_enabled_ui(!locked, |ui| {
                    crate::rpsect::combo("vfd-baud").width(ui.available_width()).selected_text(crate::jsmath::js_num(baud)).show_ui(ui, |ui| {
                        for x in BAUDS {
                            ui.selectable_value(&mut b, x as f64, x.to_string());
                        }
                    });
                });
                if b != baud {
                    let v = vfdui::field("vfd-baud", &crate::jsmath::js_num(b), f(self.vfd.sv("maxRpm")));
                    self.vfd.sset("baud", num(v));
                    changed = true;
                }
                label(&mut c[1], &tx.t("vfd.parity"), &tx.t("vfd.parityTip"));
                let par = js_str(self.vfd.sv("parity"));
                let mut p = par.clone();
                c[1].add_enabled_ui(!locked, |ui| {
                    crate::rpsect::combo("vfd-parity").width(ui.available_width()).selected_text(tx.t(&format!("vfd.parity{par}"))).show_ui(ui, |ui| {
                        for x in ["N", "E", "O"] {
                            ui.selectable_value(&mut p, x.to_string(), tx.t(&format!("vfd.parity{x}")));
                        }
                    });
                });
                if p != par {
                    self.vfd.sset("parity", json!(match p.as_str() {
                        "E" => "E",
                        "O" => "O",
                        _ => "N",
                    }));
                    changed = true;
                }
            });
        } else {
            label(ui, &tx.t("vfd.host"), &tx.t("vfd.hostTip"));
            let mut h = self.vfd.b("host");
            let r = ui.add_enabled(!locked, crate::theme::line(&mut h).hint_text("192.168.1.60:502").desired_width(w - 8.0)).on_hover_text(tx.t("vfd.hostTip"));
            self.vfd.buf.insert("host".into(), json!(h));
            if r.lost_focus() {
                let v = crate::wifiplan::js_trim(&h).to_string();
                self.vfd.buf.insert("host".into(), json!(v));
                self.vfd.sset("host", json!(v));
                changed = true;
            }
        }
        // Geräteadresse + Profil
        ui.columns(2, |c| {
            changed |= self.vfd_num(&mut c[0], &tx, "unit", "vfd-unit", "vfd.unitAddr", "vfd.unitTip", locked);
            label(&mut c[1], &tx.t("vfd.profile"), &tx.t("vfd.profileTip"));
            let cur = js_str(self.vfd.sv("profile"));
            let mut sel = cur.clone();
            let name = if cur == CUSTOM { tx.t("vfd.custom") } else { self.vfd.profiles.iter().find(|p| p.id == cur).map(|p| p.name.clone()).unwrap_or_default() };
            c[1].add_enabled_ui(!locked, |ui| {
                crate::rpsect::combo("vfd-profile").width(ui.available_width()).selected_text(name).show_ui(ui, |ui| {
                    for p in &self.vfd.profiles {
                        ui.selectable_value(&mut sel, p.id.clone(), &p.name);
                    }
                    ui.selectable_value(&mut sel, CUSTOM.to_string(), tx.t("vfd.custom"));
                });
            });
            if sel != cur {
                self.vfd.sset("profile", json!(sel));
                self.vfd.fill_map();
                changed = true;
            }
        });
        ui.columns(2, |c| {
            changed |= self.vfd_num(&mut c[0], &tx, "maxRpm", "vfd-max-rpm", "vfd.maxRpm", "vfd.maxRpmTip", locked);
            changed |= self.vfd_num(&mut c[1], &tx, "maxHz", "vfd-max-hz", "vfd.maxHz", "vfd.maxHzTip", locked);
        });
        // Registerkarte
        changed |= self.vfd_map(ui, &tx);
        // Verbinden / Trennen
        let (icon, text, kind) = if self.vfd.connected { ("eject", tx.t("vfd.disconnect"), Btn::Danger) } else { ("plug", tx.t("vfd.connect"), Btn::Primary) };
        if theme::text_button(ui, &mut self.icons, kind, Slot::Flow(vec2(w, 26.0)), Some(icon), &text, !self.vfd.busy).clicked() {
            if self.vfd.connected {
                self.vfd_disconnect(&ctx);
            } else {
                self.tx = tx;
                self.vfd_connect(&ctx);
                return;
            }
        }
        if self.vfd.connected {
            ui.label(RichText::new(&self.vfd.view.state).font(theme::font(10.0, W::Semi)).color(if self.vfd.view.on { SUCCESS } else { MUTED }));
            if !self.vfd.view.fault.is_empty() {
                small(ui, &self.vfd.view.fault, if self.vfd.view.danger { DANGER } else { MUTED });
            }
            let mut set = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new(tx.t("vfd.rpm")).font(theme::font(9.6, W::Regular)).color(TEXT)).on_hover_text(tx.t("vfd.rpmTip"));
                let mut v = self.vfd.b("rpm");
                let r = ui.add(crate::theme::line(&mut v).desired_width(80.0)).on_hover_text(tx.t("vfd.rpmTip"));
                self.vfd.buf.insert("rpm".into(), json!(v));
                if r.lost_focus() {
                    let n = vfdui::field("vfd-rpm", &v, f(self.vfd.sv("maxRpm")));
                    self.vfd.sset("rpm", num(n));
                    self.vfd.buf.insert("rpm".into(), json!(crate::jsmath::js_num(n)));
                    changed = true;
                }
                set = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(70.0, 22.0)), None, &tx.t("vfd.set"), true).clicked();
            });
            if set {
                let rpm = vfdui::set_rpm(&self.vfd.b("rpm"), f(self.vfd.sv("maxRpm")));
                self.vfd.sset("rpm", num(rpm));
                self.vfd.buf.insert("rpm".into(), json!(crate::jsmath::js_num(rpm)));
                changed = true;
                let wk = self.vfd_wake(&ctx);
                self.vfd.link.send(Cmd::Speed(rpm), wk);
            }
            let mut dir: Option<&'static str> = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let bw = (w - 4.0) / 2.0;
                if theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(bw, 26.0)), None, &format!("↻ {}", tx.t("vfd.fwd")), true).on_hover_text(tx.t("vfd.fwdTip")).clicked() {
                    dir = Some("fwd");
                }
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(bw, 26.0)), None, &format!("↺ {}", tx.t("vfd.rev")), true).on_hover_text(tx.t("vfd.revTip")).clicked() {
                    dir = Some("rev");
                }
            });
            // Stopp: immer bedienbar
            if theme::text_button(ui, &mut self.icons, Btn::Danger, Slot::Flow(vec2(w, 28.0)), None, &format!("■ {}", tx.t("vfd.stop")), true).on_hover_text(tx.t("vfd.stopTip")).clicked() {
                dir = Some("stop");
            }
            if let Some(d) = dir {
                let wk = self.vfd_wake(&ctx);
                self.vfd.link.send(Cmd::Dir(d), wk);
            }
        }
        self.tx = tx;
        if changed {
            self.vfd.save();
        }
    }

    /// Zahlenfeld (unit, maxRpm, maxHz): beim Verlassen durch vfdui::field
    #[allow(clippy::too_many_arguments)]
    fn vfd_num(&mut self, ui: &mut egui::Ui, tx: &crate::texts::Texts, k: &str, id: &str, lk: &str, tip: &str, locked: bool) -> bool {
        label(ui, &tx.t(lk), &tx.t(tip));
        let mut v = self.vfd.b(k);
        let r = ui.add_enabled(!locked, crate::theme::line(&mut v).desired_width(ui.available_width())).on_hover_text(tx.t(tip));
        self.vfd.buf.insert(k.into(), json!(v));
        if r.lost_focus() {
            let n = vfdui::field(id, &v, f(self.vfd.sv("maxRpm")));
            self.vfd.sset(k, num(n));
            self.vfd.buf.insert(k.into(), json!(crate::jsmath::js_num(n)));
            return true;
        }
        false
    }

    /// Registerkarte (details#vfd-map): eingebaute Profile nur lesen, eigenes bearbeitbar; „Kopieren“ macht ein eigenes daraus
    fn vfd_map(&mut self, ui: &mut egui::Ui, tx: &crate::texts::Texts) -> bool {
        let mut changed = false;
        let edit = self.vfd.is_custom() && !self.vfd.connected;
        let open = self.vfd.map_open;
        let r = egui::CollapsingHeader::new(RichText::new(tx.t("vfd.map")).font(theme::font(9.8, W::Semi)).color(TEXT)).id_salt("vfd-map").open(Some(open)).show(ui, |ui| {
            small(ui, &tx.t("vfd.mapHint"), MUTED);
            let labels: [(&str, &str, &str); 7] = [
                ("controlReg", "vfd.r.control", "vfd.r.controlTip"),
                ("speedReg", "vfd.r.speed", "vfd.r.speedTip"),
                ("cmdFwd", "vfd.r.fwd", "vfd.r.fwdTip"),
                ("cmdRev", "vfd.r.rev", "vfd.r.revTip"),
                ("cmdStop", "vfd.r.stop", "vfd.r.stopTip"),
                ("actualReg", "vfd.r.actual", "vfd.r.actualTip"),
                ("faultReg", "vfd.r.fault", "vfd.r.faultTip"),
            ];
            let mut text_field = |ui: &mut egui::Ui, k: &str, lk: &str, tip: &str| {
                label(ui, &tx.t(lk), &tx.t(tip));
                let key = format!("r.{k}");
                let mut v = self.vfd.b(&key);
                let r = ui.add_enabled(edit, crate::theme::line(&mut v).hint_text(if k.ends_with("Reg") && (k == "actualReg" || k == "faultReg") { "–" } else { "" }).desired_width(ui.available_width())).on_hover_text(tx.t(tip));
                self.vfd.buf.insert(key, json!(v));
                if r.lost_focus() {
                    changed = true;
                }
            };
            let find = |k: &str| labels.iter().find(|l| l.0 == k).copied().unwrap_or(("", "", ""));
            ui.columns(2, |c| {
                for (i, k) in ["controlReg", "speedReg"].iter().enumerate() {
                    let (k, l, t) = find(k);
                    text_field(&mut c[i], k, l, t);
                }
            });
            ui.columns(3, |c| {
                for (i, k) in ["cmdFwd", "cmdRev", "cmdStop"].iter().enumerate() {
                    let (k, l, t) = find(k);
                    text_field(&mut c[i], k, l, t);
                }
            });
            drop(text_field);
            changed |= self.vfd_unit_pick(ui, tx, "speedUnit", "vfd.r.speedUnit", edit);
            changed |= self.vfd_reg_row(ui, tx, "actualReg", "vfd.r.actual", "vfd.r.actualTip", "actualRead", edit);
            changed |= self.vfd_unit_pick(ui, tx, "actualUnit", "vfd.r.actualUnit", edit);
            changed |= self.vfd_reg_row(ui, tx, "faultReg", "vfd.r.fault", "vfd.r.faultTip", "faultRead", edit);
            if !self.vfd.is_custom() {
                let w = ui.available_width();
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 24.0)), Some("copy"), &tx.t("vfd.copy"), true).on_hover_text(tx.t("vfd.copyTip")).clicked() {
                    if let Some(p) = self.vfd.profile() {
                        let c = assign(&[&p, &json!({ "id": CUSTOM, "name": tx.t("vfd.custom") })]);
                        self.vfd.sset("custom", c);
                        self.vfd.sset("profile", json!(CUSTOM));
                        self.vfd.fill_map();
                        changed = true;
                    }
                }
            }
        });
        if r.header_response.clicked() {
            self.vfd.map_open = !open;
        }
        if changed {
            self.vfd.read_map(tx);
        }
        changed
    }

    fn vfd_unit_pick(&mut self, ui: &mut egui::Ui, tx: &crate::texts::Texts, k: &str, lk: &str, edit: bool) -> bool {
        label(ui, &tx.t(lk), "");
        let key = format!("r.{k}");
        let cur = self.vfd.b(&key);
        let mut sel = cur.clone();
        ui.add_enabled_ui(edit, |ui| {
            crate::rpsect::combo(("vfd-unit", k)).width(ui.available_width() - 8.0).selected_text(tx.t(&format!("vfd.unit.{cur}"))).show_ui(ui, |ui| {
                for u in UNITS {
                    ui.selectable_value(&mut sel, u.to_string(), tx.t(&format!("vfd.unit.{u}")));
                }
            });
        });
        if sel != cur {
            self.vfd.buf.insert(key, json!(sel));
            return true;
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn vfd_reg_row(&mut self, ui: &mut egui::Ui, tx: &crate::texts::Texts, k: &str, lk: &str, tip: &str, read: &str, edit: bool) -> bool {
        let mut changed = false;
        ui.columns(2, |c| {
            label(&mut c[0], &tx.t(lk), &tx.t(tip));
            let key = format!("r.{k}");
            let mut v = self.vfd.b(&key);
            let r = c[0].add_enabled(edit, crate::theme::line(&mut v).hint_text("–").desired_width(c[0].available_width())).on_hover_text(tx.t(tip));
            self.vfd.buf.insert(key, json!(v));
            changed |= r.lost_focus();
            label(&mut c[1], &tx.t("vfd.r.read"), &tx.t("vfd.r.readTip"));
            let rk = format!("r.{read}");
            let cur = self.vfd.b(&rk);
            let mut sel = cur.clone();
            c[1].add_enabled_ui(edit, |ui| {
                crate::rpsect::combo(("vfd-read", read)).width(ui.available_width() - 8.0).selected_text(if cur == "input" { "04" } else { "03" }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut sel, "holding".to_string(), "03");
                    ui.selectable_value(&mut sel, "input".to_string(), "04");
                });
            });
            if sel != cur {
                self.vfd.buf.insert(rk, json!(sel));
                changed = true;
            }
        });
        changed
    }
}

fn small(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::font(9.2, W::Regular)).color(color)).wrap());
}

/// Feldname über dem Feld (.ws-field span)
fn label(ui: &mut egui::Ui, text: &str, tip: &str) {
    let r = ui.label(RichText::new(text).font(theme::font(9.0, W::Semi)).color(MUTED));
    if !tip.is_empty() {
        r.on_hover_text(tip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::{Texts, LANGS};

    #[test]
    fn settings_load_like_the_app() {
        // nichts gespeichert / kaputt: Standard
        assert_eq!(load_text(None), defaults());
        assert_eq!(load_text(Some("{kaputt")), defaults());
        // teilweise gespeichert: der Rest vom Standard, eigenes Profil behält immer id "custom"
        let s = load_text(Some(r#"{"link":"tcp","host":"10.0.0.5","custom":{"id":"x","cmdFwd":1}}"#));
        assert_eq!(s["link"], json!("tcp"));
        assert_eq!(s["baud"], json!(9600));
        assert_eq!(s["custom"]["id"], json!("custom"));
        assert_eq!(s["custom"]["cmdFwd"], json!(1));
        assert_eq!(s["custom"]["speedReg"], json!(8193));
        // gespeichert wird wie JSON.stringify (ganze Zahlen ohne .0)
        assert_eq!(num(9600.0).to_string(), "9600");
        assert_eq!(num(2.5).to_string(), "2.5");
    }

    #[test]
    fn hex_and_errors_like_the_app() {
        assert_eq!(hex(&json!(8192)).as_deref(), Some("0x2000"));
        assert_eq!(hex(&json!(18)).as_deref(), Some("0x0012"));
        assert_eq!(hex(&json!(65535)).as_deref(), Some("0xFFFF"));
        let en = Texts::new("en");
        assert_eq!(err_text(&en, "not connected"), en.t("vfd.err.notConnected"));
        assert_eq!(err_text(&en, "modbus-exception: 2"), en.tv("vfd.err.exception", &[("code", "2".into())]));
        assert_eq!(err_text(&en, "something odd"), "something odd");
    }

    #[test]
    fn custom_profile_is_read_from_the_fields() {
        let en = Texts::new("en");
        let mut v = VfdUi { profiles: builtin_profiles(), ..Default::default() };
        v.sset("profile", json!(CUSTOM));
        v.fill_map();
        // Standard des eigenen Profils: Delta-Register
        assert_eq!(v.b("r.controlReg"), "0x2000");
        assert!(v.read_map(&en));
        let p: VfdProfile = serde_json::from_value(v.sv("custom").clone()).unwrap();
        assert_eq!((p.control_reg, p.cmd_fwd, p.cmd_rev, p.cmd_stop, p.speed_reg), (0x2000, 0x12, 0x22, 0x01, 0x2001));
        // „2000h“ und dezimal gehen auch; leere Ist-Drehzahl = null; Pflichtfeld leer = nicht verbinden
        v.buf.insert("r.speedReg".into(), json!("1000h"));
        v.buf.insert("r.actualReg".into(), json!(""));
        v.buf.insert("r.actualRead".into(), json!("input"));
        assert!(v.read_map(&en));
        assert_eq!(v.sv("custom")["speedReg"], json!(4096));
        assert_eq!(v.sv("custom")["actual"], Value::Null);
        v.buf.insert("r.cmdStop".into(), json!(""));
        assert!(!v.read_map(&en));
    }

    #[test]
    fn vfd_texts_exist_in_every_language() {
        let keys = vfdui::panel(&json!({ "keys": true })).unwrap();
        for (lang, _) in LANGS {
            let t = Texts::new(lang);
            for k in keys["keys"].as_array().unwrap() {
                let k = k.as_str().unwrap();
                assert!(t.has(k), "{lang}: {k}");
            }
            for k in ["vfd.log.cmdFailed", "vfd.log.connected", "vfd.log.connecting", "vfd.log.disconnected", "vfd.log.failed", "vfd.log.fwd", "vfd.log.help", "vfd.log.lost", "vfd.log.noTarget", "vfd.log.rev", "vfd.log.speed", "vfd.log.stop", "vfd.noActual", "vfd.noAnswer", "vfd.actual", "vfd.fault", "vfd.faultNone", "vfd.err.custom"] {
                assert!(t.has(k), "{lang}: {k}");
            }
        }
    }
}
