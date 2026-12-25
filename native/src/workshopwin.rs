//! SMARTE WERKSTATT im Probestück (Reiter „Maschine“ → Verbinden, unten): Geräte an smarten Steckdosen (Absaugung,
//! Kompressor …) gehen mit dem Job an und nach dem Nachlauf aus – wie src-ui/workh.rs (Ablauf) und src-ui/wsw.rs (Liste).
//! Geschaltet wird mit core/src/workshop.rs der App, unverändert eingebunden (eigene Threads, kurze Zeitlimits;
//! Fehler stören den Job nie). Job-Start und -Ende liest das Probestück an der Verbindung (mach.rs: Job da / weg),
//! wie die App bei „machine-job-done“ und „machine-disconnected“.
//! Gespeichert wird unter `cnc_craft_workshop_devices` nur in trial-settings.json (natstore.rs). Adressen, Schlüssel
//! und Passwörter stehen nur in den Feldern, nie in einer Meldung.
//! Nichts hier bewegt die Maschine: geschaltet werden nur die eigenen Geräte im Heimnetz.
use crate::rpsect;
use crate::texts::Texts;
use crate::theme::MUTED;
use crate::workshop::{self, Device};
use crate::App;
use eframe::egui::{self, RichText};
use serde_json::{json, Map, Value};
use std::sync::{mpsc, Arc, Mutex};

pub const KEY: &str = "cnc_craft_workshop_devices";
/// Vorlagen (PRESETS in workshopPanel.ts)
pub const PRESETS: [&str; 7] = ["shelly1", "shelly2", "tasmota", "tasmotaMqtt", "haWebhook", "http", "mqtt"];

fn preset(k: &str) -> Value {
    match k {
        "shelly1" => json!({ "kind": "http", "method": "GET", "onUrl": "http://IP/relay/0?turn=on", "offUrl": "http://IP/relay/0?turn=off" }),
        "shelly2" => json!({ "kind": "http", "method": "GET", "onUrl": "http://IP/rpc/Switch.Set?id=0&on=true", "offUrl": "http://IP/rpc/Switch.Set?id=0&on=false" }),
        "tasmota" => json!({ "kind": "http", "method": "GET", "onUrl": "http://IP/cm?cmnd=Power%20On", "offUrl": "http://IP/cm?cmnd=Power%20Off" }),
        "tasmotaMqtt" => json!({ "kind": "mqtt", "host": "IP", "port": 1883, "topic": "cmnd/tasmota/POWER", "onPayload": "ON", "offPayload": "OFF" }),
        "haWebhook" => json!({ "kind": "http", "method": "POST", "onUrl": "http://homeassistant.local:8123/api/webhook/cnc_on", "offUrl": "http://homeassistant.local:8123/api/webhook/cnc_off" }),
        "mqtt" => json!({ "kind": "mqtt", "port": 1883 }),
        _ => json!({ "kind": "http", "method": "GET" }),
    }
}

/// neues Gerät (blank in workh.rs)
pub fn blank(id: String) -> Map<String, Value> {
    let Value::Object(m) = json!({ "id": id, "name": "", "kind": "http", "enabled": true, "delay": 30, "method": "GET", "onUrl": "", "onBody": "",
        "offUrl": "", "offBody": "", "token": "", "host": "", "port": 1883, "user": "", "password": "", "topic": "", "onPayload": "ON", "offPayload": "OFF" }) else {
        unreachable!()
    };
    m
}

/// `{ ...a, ...b }`
fn spread(mut a: Map<String, Value>, b: &Value) -> Map<String, Value> {
    for (k, v) in b.as_object().into_iter().flatten() {
        a.insert(k.clone(), v.clone());
    }
    a
}

/// gespeicherte Liste lesen (load in workh.rs): fehlende Felder wie ein neues Gerät, Art nur http oder mqtt
pub fn load(raw: Option<&str>) -> Vec<Map<String, Value>> {
    let Some(Value::Array(list)) = raw.filter(|s| !s.is_empty()).and_then(|s| serde_json::from_str::<Value>(s).ok()) else { return vec![] };
    list.iter()
        .filter(|d| d.is_object())
        .map(|d| {
            let mut o = spread(blank(String::new()), d);
            let kind = if d.get("kind") == Some(&json!("mqtt")) { "mqtt" } else { "http" };
            o.insert("kind".into(), json!(kind));
            o
        })
        .collect()
}

/// für workshop.rs (die Felder als Device; was nicht passt, wird leer)
pub fn device(d: &Map<String, Value>) -> Device {
    serde_json::from_value(Value::Object(d.clone())).unwrap_or_else(|_| {
        let mut m = d.clone();
        // Zahlen, die keine sind (alte Dateien), nicht das ganze Gerät verwerfen
        m.retain(|_, v| !v.is_null());
        for k in ["delay", "port"] {
            if !m.get(k).is_some_and(Value::is_number) {
                m.remove(k);
            }
        }
        m.retain(|k, v| matches!(k.as_str(), "enabled") && v.is_boolean() || v.is_string() || v.is_number());
        serde_json::from_value(Value::Object(m)).unwrap_or_default()
    })
}

fn label(d: &Map<String, Value>, tx: &Texts) -> String {
    let n = d.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if n.is_empty() {
        tx.t("ws.unnamed")
    } else {
        n
    }
}

/// Fehler lesbar (bekannte Kürzel übersetzt)
fn err_text(e: &str, tx: &Texts) -> String {
    let k = format!("ws.err.{e}");
    if tx.has_key(&k) {
        tx.t(&k)
    } else {
        e.to_string()
    }
}

/// Meldung aus den Threads: Name, ein/aus, Anlass, Fehler
type Note = (String, bool, String, Option<String>);

pub struct Ws {
    devs: Vec<Map<String, Value>>,
    preset: String,
    /// Löschen: erst nachfragen
    ask_del: Option<usize>,
    rx: mpsc::Receiver<Note>,
    tx: Arc<Mutex<mpsc::Sender<Note>>>,
    shop: workshop::Workshop,
    /// Maschinen mit laufendem Job (Kennung „m<Nummer>“)
    running: Vec<String>,
}

impl Ws {
    fn new() -> Ws {
        let own = crate::settings::Settings::load();
        let devs = load(own.get(KEY).as_deref());
        let (s, rx) = mpsc::channel::<Note>();
        let tx = Arc::new(Mutex::new(s));
        let t2 = tx.clone();
        let report: workshop::ReportFn = Arc::new(move |d: &Device, on: bool, why: &str, err: Option<String>| {
            if let Ok(s) = t2.lock() {
                let _ = s.send((d.name.clone(), on, why.to_string(), err));
            }
        });
        let shop = workshop::Workshop::new(Arc::new(workshop::send_real), report);
        let w = Ws { devs, preset: "shelly1".into(), ask_del: None, rx, tx, shop, running: vec![] };
        w.push();
        w
    }
    fn push(&self) {
        self.shop.set_devices(self.devs.iter().map(device).collect());
    }
    fn save(&self, log: &mut Vec<String>, tx: &Texts) {
        let mut own = crate::natstore::Store::load();
        own.set(KEY, Value::Array(self.devs.iter().cloned().map(Value::Object).collect()).to_string());
        if let Err(e) = own.save() {
            log.push(tx.tv("nat.errSave", &[("e", e)]));
        }
        self.push();
    }
    /// Test-Knopf: eigener Faden, Meldung kommt über die Schlange
    fn test(&self, i: usize, on: bool) {
        let Some(d) = self.devs.get(i) else { return };
        let dev = device(d);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let r = workshop::send_real(&dev, on);
            if let Ok(s) = tx.lock() {
                let _ = s.send((dev.name.clone(), on, "test".into(), r.err()));
            }
        });
    }
}

impl App {
    /// Werkstatt einmal laden (beim ersten Bild), danach je Bild: Job-Start/-Ende an workshop.rs, Meldungen ins Protokoll
    pub(crate) fn workshop_tick(&mut self) {
        let ws = self.a9.ws.get_or_insert_with(Ws::new);
        // je Maschine, Kennung wie in der App: aus geht erst, wenn keine mehr arbeitet (workshop.rs)
        let links = std::iter::once((self.slots.n, &self.link)).chain(self.slots.bg.iter().map(|m| (m.n, &m.link)));
        let now: Vec<String> = links.filter(|(_, l)| l.job.is_some() && !l.dry).map(|(n, _)| format!("m{n}")).collect();
        if now != ws.running {
            for k in now.iter().filter(|k| !ws.running.contains(k)) {
                ws.shop.job_started(k);
            }
            for k in ws.running.iter().filter(|k| !now.contains(k)) {
                ws.shop.job_ended(k);
            }
            ws.running = now;
        }
        let notes: Vec<Note> = ws.rx.try_iter().collect();
        for (name, on, why, err) in notes {
            let name = if name.trim().is_empty() { self.tx.t("ws.unnamed") } else { name.trim().to_string() };
            let m = match err {
                Some(e) => self.tx.tv("ws.log.fail", &[("name", name), ("e", err_text(&e, &self.tx))]),
                None if why == "test" => self.tx.tv(if on { "ws.log.testOn" } else { "ws.log.testOff" }, &[("name", name)]),
                None => self.tx.tv(if on { "ws.log.on" } else { "ws.log.off" }, &[("name", name)]),
            };
            self.log(m);
        }
    }

    /// Abschnitt im Reiter „Maschine“
    pub(crate) fn workshop_section(&mut self, ui: &mut egui::Ui) {
        let Some(ws) = self.a9.ws.as_mut() else { return };
        let mut log = vec![];
        rpsect::show(ui, "ws.title", &self.tx.t("ws.title"), true, |ui| {
            workshop_ui(ui, &self.tx, ws, &mut log, &mut self.ed.seed);
        });
        for m in log {
            self.log(m);
        }
    }
}

fn workshop_ui(ui: &mut egui::Ui, tx: &Texts, ws: &mut Ws, log: &mut Vec<String>, seed: &mut u64) {
    rpsect::hint(ui, &tx.t("ws.intro"), MUTED);
    let mut changed = false;
    let mut del = None;
    let mut test = None;
    let n = ws.devs.len();
    if n == 0 {
        ui.label(RichText::new(tx.t("ws.none")).color(MUTED));
    }
    for i in 0..n {
        let d = &mut ws.devs[i];
        ui.separator();
        ui.horizontal(|ui| {
            let mut en = d.get("enabled") == Some(&Value::Bool(true));
            if crate::controls::check(ui, &mut en, "").on_hover_text(tx.t("ws.enabledTip")).changed() {
                d.insert("enabled".into(), json!(en));
                changed = true;
            }
            let mut name = d.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            if ui.add(rpsect::text_w(&mut name, (ui.available_width() - 128.0).max(60.0)).hint_text(tx.t("ws.namePh"))).changed() {
                d.insert("name".into(), json!(name));
                changed = true;
            }
            let mut kind = d.get("kind").and_then(Value::as_str).unwrap_or("http").to_string();
            rpsect::combo(("ws-kind", i)).selected_text(rpsect::combo_text(kind.to_uppercase())).width(70.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut kind, "http".into(), "HTTP");
                ui.selectable_value(&mut kind, "mqtt".into(), "MQTT");
            });
            if Some(kind.as_str()) != d.get("kind").and_then(Value::as_str) {
                d.insert("kind".into(), json!(kind));
                changed = true;
            }
            if ui.button("×").on_hover_text(tx.t("ws.delTip")).clicked() {
                ws.ask_del = Some(i);
            }
        });
        let field = |ui: &mut egui::Ui, d: &mut Map<String, Value>, k: &str, key: &str, secret: bool, hint: &str| -> bool {
            let mut changed = false;
            rpsect::plain_row(ui, &tx.t(key), &tx.t(&format!("{key}Tip")), |ui| {
                let mut v = match d.get(k) {
                    None | Some(Value::Null) => String::new(),
                    Some(Value::String(s)) => s.clone(),
                    Some(x) => crate::jobtext::js_string(x),
                };
                let te = rpsect::text_w(&mut v, 140.0).password(secret).hint_text(hint);
                if ui.add(te).changed() {
                    let val = match k {
                        "port" => {
                            let n = crate::jobtext::js_number(Some(&json!(v.trim())));
                            json!(crate::jsmath::js_round(if n == 0.0 || n.is_nan() { 1883.0 } else { n }).clamp(1.0, 65535.0) as u64)
                        }
                        "delay" => {
                            let n = crate::jobtext::js_number(Some(&json!(v.trim())));
                            crate::picture::jn((if n == 0.0 || n.is_nan() { 0.0 } else { n }).clamp(0.0, 3600.0))
                        }
                        _ => json!(v),
                    };
                    d.insert(k.into(), val);
                    changed = true;
                }
            });
            changed
        };
        if d.get("kind") == Some(&json!("mqtt")) {
            changed |= field(ui, d, "host", "ws.host", false, "192.168.1.10");
            changed |= field(ui, d, "port", "ws.port", false, "");
            changed |= field(ui, d, "user", "ws.user", false, "");
            changed |= field(ui, d, "password", "ws.password", true, "");
            changed |= field(ui, d, "topic", "ws.topic", false, "cmnd/tasmota/POWER");
            changed |= field(ui, d, "onPayload", "ws.onPayload", false, "");
            changed |= field(ui, d, "offPayload", "ws.offPayload", false, "");
        } else {
            rpsect::plain_row(ui, &tx.t("ws.method"), "", |ui| {
                let mut m = d.get("method").and_then(Value::as_str).unwrap_or("GET").to_string();
                rpsect::combo(("ws-method", i)).selected_text(rpsect::combo_text(m.clone())).width(80.0).show_ui(ui, |ui| {
                    for x in ["GET", "POST", "PUT"] {
                        ui.selectable_value(&mut m, x.to_string(), x);
                    }
                });
                if Some(m.as_str()) != d.get("method").and_then(Value::as_str) {
                    d.insert("method".into(), json!(m));
                    changed = true;
                }
            });
            let body = d.get("method").and_then(Value::as_str) != Some("GET");
            changed |= field(ui, d, "onUrl", "ws.onUrl", false, "http://192.168.1.50/relay/0?turn=on");
            if body {
                changed |= field(ui, d, "onBody", "ws.onBody", false, "");
            }
            changed |= field(ui, d, "offUrl", "ws.offUrl", false, "http://192.168.1.50/relay/0?turn=off");
            if body {
                changed |= field(ui, d, "offBody", "ws.offBody", false, "");
            }
            changed |= field(ui, d, "token", "ws.token", true, "");
        }
        changed |= field(ui, d, "delay", "ws.delay", false, "");
        ui.horizontal(|ui| {
            if ui.button(tx.t("ws.testOn")).clicked() {
                test = Some((i, true));
            }
            if ui.button(tx.t("ws.testOff")).clicked() {
                test = Some((i, false));
            }
        });
        if ws.ask_del == Some(i) {
            let name = label(&ws.devs[i], tx);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tx.tv("ws.delConfirm", &[("name", name)])).color(crate::theme::WARNING));
                if crate::pagelook::button(ui, &tx.t("ws.delTip"), false, true, true).clicked() {
                    del = Some(i);
                }
                if crate::pagelook::button(ui, &tx.t("dlg.cancel"), false, false, true).clicked() {
                    ws.ask_del = None;
                }
            });
        }
    }
    ui.separator();
    ui.horizontal(|ui| {
        rpsect::combo("ws-preset").selected_text(rpsect::combo_text(tx.t(&format!("ws.preset.{}", ws.preset)))).width(170.0).show_ui(ui, |ui| {
            for p in PRESETS {
                ui.selectable_value(&mut ws.preset, p.to_string(), tx.t(&format!("ws.preset.{p}")));
            }
        })
        .response
        .on_hover_text(tx.t("ws.presetTip"));
        if ui.button(format!("+ {}", tx.t("ws.add"))).clicked() {
            let id = format!("d{}", crate::edit::new_id(seed));
            let mut d = spread(blank(id), &preset(&ws.preset));
            d.insert("name".into(), json!(tx.t(&format!("ws.preset.{}", ws.preset))));
            ws.devs.push(d);
            changed = true;
        }
    });
    if let Some(i) = del {
        ws.devs.remove(i);
        ws.ask_del = None;
        changed = true;
    }
    if changed || test.is_some() {
        ws.save(log, tx);
    }
    if let Some((i, on)) = test {
        ws.test(i, on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_load_like_the_app() {
        assert!(load(None).is_empty());
        assert!(load(Some("{}")).is_empty());
        let l = load(Some(r#"[{"name":"Dust","kind":"zigbee","onUrl":"http://1.2.3.4/on","delay":12}, 5, null]"#));
        assert_eq!(l.len(), 1);
        assert_eq!((l[0]["kind"].clone(), l[0]["delay"].clone(), l[0]["port"].clone(), l[0]["onPayload"].clone()), (json!("http"), json!(12), json!(1883), json!("ON")));
        // Reihenfolge der Felder wie blank(), gespeicherte Werte an ihrer Stelle
        assert_eq!(l[0].keys().next().map(String::as_str), Some("id"));
        let d = device(&l[0]);
        assert_eq!((d.name.as_str(), d.on_url.as_str(), d.delay, d.port, d.enabled), ("Dust", "http://1.2.3.4/on", 12.0, 1883, true));
        // kaputte Zahl: das Gerät bleibt, nur die Zahl fällt weg
        let mut bad = l[0].clone();
        bad.insert("port".into(), json!("x"));
        assert_eq!(device(&bad).on_url, "http://1.2.3.4/on");
        let p = spread(blank("d1".into()), &preset("tasmotaMqtt"));
        assert_eq!((p["kind"].clone(), p["topic"].clone(), p["host"].clone()), (json!("mqtt"), json!("cmnd/tasmota/POWER"), json!("IP")));
        for k in PRESETS {
            assert!(preset(k).is_object());
        }
    }

    #[test]
    fn workshop_texts_exist() {
        let tx = Texts::new("de");
        for k in ["ws.title", "ws.intro", "ws.none", "ws.add", "ws.presetTip", "ws.delConfirm", "ws.testOn", "ws.testOff", "ws.log.fail", "ws.delay", "ws.delTip"] {
            assert!(tx.has_key(k), "{k}");
        }
        for p in PRESETS {
            assert!(tx.has_key(&format!("ws.preset.{p}")));
        }
        assert_eq!(err_text("no-host", &Texts::new("en")), "no broker/address entered");
        assert_eq!(err_text("odd", &Texts::new("en")), "odd");
    }
}
