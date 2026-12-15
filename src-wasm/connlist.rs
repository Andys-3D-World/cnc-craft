//! LISTEN BEIM VERBINDEN – wie die *Ts-Fassungen in src/ui/connListHtml.ts bisher (vorher direkt in src/connection.ts),
//! Zeichen für Zeichen (tests/connListRust.test.ts vergleicht beide und den alten Code aus connection.ts).
//!
//! Befehle: net_find (📡-Suche), k40_opts und port_opts (Port-Auswahl), m_slots (Maschinen-Plätze mit „Alle stoppen“).
//! Rust rechnet auch die Beschriftung: Gerätename, Telnet/MKS/xTool, Doppel-Hinweis, welche Maschine schon verbunden ist,
//! Chip-Hinweis, Zeile unter jeder Maschine (Name, kurzer Port), Fortschritt in %.
//! NUR DIE LISTEN: Suchen, Verbinden, Auswählen und Stoppen bleiben in connection.ts. Namen von Geräten und Ports
//! kommen von außen und werden immer maskiert. SICHERHEIT: Das Fenster prüft, dass „Alle stoppen“ im Ergebnis
//! steht, wenn es da sein soll – sonst baut es die Liste selbst.

use crate::jsmath::{js_num, js_round};
use crate::rightpanel::{esc5, esc_attr};
use crate::wifiplan::is_default_host;
use serde_json::{json, Map, Value};

fn s<'a>(a: &'a Value, k: &str, cmd: &str) -> Result<&'a str, String> {
    a.get(k)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{cmd}: {k}"))
}

/// Text, der fehlen darf (wie undefined im Fenster): fehlt → ""; etwas anderes als Text → Fehler
fn opt<'a>(a: &'a Value, k: &str, cmd: &str) -> Result<&'a str, String> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(""),
        Some(Value::String(x)) => Ok(x),
        _ => Err(format!("{cmd}: {k}")),
    }
}

fn num(a: &Value, k: &str, cmd: &str) -> Result<f64, String> {
    a.get(k)
        .and_then(|v| v.as_f64())
        .ok_or_else(|| format!("{cmd}: {k}"))
}

fn flag(a: &Value, k: &str, cmd: &str) -> Result<bool, String> {
    a.get(k)
        .and_then(|v| v.as_bool())
        .ok_or_else(|| format!("{cmd}: {k}"))
}

fn list<'a>(a: &'a Value, k: &str, cmd: &str) -> Result<&'a Vec<Value>, String> {
    a.get(k)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{cmd}: {k}"))
}

fn tx<'a>(a: &'a Value, cmd: &str) -> Result<&'a Map<String, Value>, String> {
    a.get("tx")
        .and_then(|v| v.as_object())
        .ok_or_else(|| format!("{cmd}: tx"))
}

/// Text wie t(key) im Fenster (fehlt er: der Schlüssel)
fn t(tx: &Map<String, Value>, k: &str) -> String {
    tx.get(k).and_then(|v| v.as_str()).unwrap_or(k).to_string()
}

/// Text mit Platzhaltern wie t(key, {a, b}) in mm: der Reihe nach jedes {name} ersetzen
fn tv(tx: &Map<String, Value>, k: &str, vars: &[(&str, String)]) -> String {
    let mut o = t(tx, k);
    for (n, v) in vars {
        o = o.replace(&format!("{{{n}}}"), v);
    }
    o
}

fn html(h: String) -> Value {
    json!({ "html": h })
}

/// Befehl "net_find": {own, devs: [{ip, port, kind, host?, firmware?, name?}], slots: [{connected, port}], tx}
/// → Liste der 📡-Suche
pub fn net_find(a: &Value) -> Result<Value, String> {
    const C: &str = "net_find";
    let tx = tx(a, C)?;
    struct Dev<'a> {
        ip: &'a str,
        port: f64,
        kind: &'a str,
        host: &'a str,
        firmware: &'a str,
        name: &'a str,
    }
    let mut devs = Vec::new();
    for d in list(a, "devs", C)? {
        devs.push(Dev {
            ip: s(d, "ip", C)?,
            port: num(d, "port", C)?,
            kind: s(d, "kind", C)?,
            host: opt(d, "host", C)?,
            firmware: opt(d, "firmware", C)?,
            name: opt(d, "name", C)?,
        });
    }
    let mut slots = Vec::new();
    for m in list(a, "slots", C)? {
        slots.push((flag(m, "connected", C)?, s(m, "port", C)?));
    }
    // eigenes Netz: letzte Zahl der Adresse durch x ersetzen (192.168.1.23 → 192.168.1.x)
    let own = s(a, "own", C)?;
    let net = if own.is_empty() {
        String::new()
    } else {
        match own.rfind('.') {
            Some(i) if i + 1 < own.len() && own[i + 1..].bytes().all(|b| b.is_ascii_digit()) => {
                format!("{}.x", &own[..i])
            }
            _ => own.to_string(),
        }
    };
    let n = devs.len().to_string();
    let head = if net.is_empty() {
        tv(tx, "net.found", &[("n", n)])
    } else {
        tv(tx, "net.foundIn", &[("net", net), ("n", n)])
    };
    let mut o = format!(
        r#"
        <div class="net-find-head"><span>{}</span>
          <button class="net-find-x" data-tip="{}">✕</button></div>
        "#,
        esc_attr(&head),
        esc_attr(&t(tx, "upd.close"))
    );
    if devs.is_empty() {
        o.push_str(&format!(
            r#"<div class="net-find-none">{}</div>"#,
            esc_attr(&t(tx, "net.none"))
        ));
    }
    for d in &devs {
        let port = js_num(d.port);
        let busy = d.kind == "connected";
        let own_name = !d.host.is_empty() && !is_default_host(d.host);
        let txt = if own_name {
            format!(
                r#"<b><span class="net-host">{}</span><span class="net-ipline">{}:{port}</span></b>"#,
                esc_attr(d.host),
                esc_attr(d.ip)
            )
        } else {
            format!("<b>{}<em>:{port}</em></b>", esc_attr(d.ip))
        };
        // Beschriftung: Firmware · Name · Standard-Name, sonst die Art
        let std_host = if !d.host.is_empty() && is_default_host(d.host) {
            d.host
        } else {
            ""
        };
        let parts: Vec<&str> = [d.firmware, d.name, std_host]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect();
        let label = if parts.is_empty() {
            t(
                tx,
                match d.kind {
                    "grbl" => "net.grblUnknown",
                    "ruida" => "net.ruida",
                    "connected" => "net.connectedShort",
                    _ => "net.openPort",
                },
            )
        } else {
            parts.join(" · ")
        };
        let hint = if d.port == 23.0 {
            "Telnet"
        } else if d.port == 8080.0 {
            "MKS"
        } else if d.port == 8780.0 {
            "xTool"
        } else {
            ""
        };
        // schon verbunden (die Suche hat dort nicht angeklopft): welche Maschine ist es?
        let use_text = if busy {
            match slots.iter().position(|(c, p)| *c && p.contains(d.ip)) {
                Some(i) => tv(tx, "net.connectedAs", &[("n", (i + 1).to_string())]),
                None => t(tx, "net.connectedShort"),
            }
        } else {
            t(tx, "net.use")
        };
        o.push_str(&format!(
            r#"
          <button class="net-find-item{}{}" data-addr="{}"{}>
            <span class="net-find-dot"></span>
            <span class="net-find-txt">{txt}<small>{}{}</small></span>
            <span class="net-find-use">{}</span>
          </button>"#,
            if d.kind == "grbl" || d.kind == "ruida" { " grbl" } else { "" },
            if busy { " busy" } else { "" },
            esc_attr(&format!("{}:{port}", d.ip)),
            if busy { " disabled" } else { "" },
            esc_attr(&label),
            if hint.is_empty() {
                String::new()
            } else {
                format!(" · {hint}")
            },
            esc_attr(&use_text)
        ));
    }
    o.push_str("\n        ");
    // mehrere Maschinen, die man nicht auseinanderhalten kann (gleicher oder Standard-Name)?
    let grbl: Vec<&Dev> = devs.iter().filter(|d| d.kind == "grbl").collect();
    let mut ips: Vec<&str> = Vec::new();
    for d in &grbl {
        if !ips.contains(&d.ip) {
            ips.push(d.ip);
        }
    }
    if ips.len() >= 2 {
        let names: Vec<&str> = ips
            .iter()
            .map(|ip| {
                grbl.iter()
                    .find(|d| d.ip == *ip)
                    .map(|d| d.host)
                    .unwrap_or("")
            })
            .collect();
        let mut uniq: Vec<&str> = Vec::new();
        for n in &names {
            if !uniq.contains(n) {
                uniq.push(n);
            }
        }
        let unclear =
            names.iter().any(|n| n.is_empty() || is_default_host(n)) || uniq.len() < names.len();
        if unclear {
            o.push_str(&format!(
                r#"<div class="net-find-dup">{}</div>"#,
                esc_attr(&t(tx, "net.dupHint"))
            ));
        }
    }
    Ok(html(o))
}

/// Befehl "k40_opts": {n, usb, notFound} → Port-Auswahl für das K40-Original-Board (Texte roh wie bisher)
pub fn k40_opts(a: &Value) -> Result<Value, String> {
    const C: &str = "k40_opts";
    let n = num(a, "n", C)?;
    if !(0.0..=1000.0).contains(&n) || n.fract() != 0.0 {
        return Err("k40_opts: n".into());
    }
    let (usb, not_found) = (s(a, "usb", C)?, s(a, "notFound", C)?);
    let n = n as usize;
    if n == 0 {
        return Ok(html(format!(
            r#"<option value="k40:0">🔌 {usb} – {not_found}</option>"#
        )));
    }
    let mut o = String::new();
    for i in 0..n {
        let num = if n > 1 {
            format!(" {}", i + 1)
        } else {
            String::new()
        };
        o.push_str(&format!(
            r#"<option value="k40:{i}">🔌 {usb}{num}</option>"#
        ));
    }
    Ok(html(o))
}

/// Hinweis zum USB-Chip (Treiber, Board-Art) – Schlüssel des Textes
fn chip_hint(chip: &str) -> Option<&'static str> {
    Some(match chip {
        "CH340" | "CH341" => "m.hint.ch340",
        "CH9102" | "CH343" | "CP210x" => "m.hint.esp32",
        "ESP32-S3/C3 USB" | "ESP32 USB" => "m.hint.esp32s3",
        "Arduino" => "m.hint.arduino",
        "STM32 USB" => "m.hint.stm32",
        "FTDI" => "m.hint.ftdi",
        _ => return None,
    })
}

/// Befehl "port_opts": {ruida, net, netVal, ports: [{name, chip?, product?}], tx} → Port-Auswahl (USB/seriell, „Netzwerk“)
pub fn port_opts(a: &Value) -> Result<Value, String> {
    const C: &str = "port_opts";
    let tx = tx(a, C)?;
    let ruida = flag(a, "ruida", C)?;
    let mut o = String::new();
    if flag(a, "net", C)? {
        o.push_str(&format!(
            r#"<option value="{}">🌐 {}</option>"#,
            s(a, "netVal", C)?,
            t(tx, "m.ruidaNet")
        ));
    }
    let ports = list(a, "ports", C)?;
    for p in ports {
        let (name, chip, product) = (s(p, "name", C)?, opt(p, "chip", C)?, opt(p, "product", C)?);
        let extra: Vec<&str> = [chip, product]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect();
        let extra = extra.join(" · ");
        let hint = if ruida {
            String::new()
        } else {
            chip_hint(chip).map(|k| t(tx, k)).unwrap_or_default()
        };
        o.push_str(&format!(
            r#"<option value="{}" title="{}">{}{}{}{}</option>"#,
            esc5(name),
            esc5(&hint),
            if ruida { "🔌 USB: " } else { "" },
            esc5(name),
            if extra.is_empty() {
                String::new()
            } else {
                format!(" – {}", esc5(&extra))
            },
            if hint.is_empty() {
                String::new()
            } else {
                format!(" ({})", esc5(&hint))
            }
        ));
    }
    if ports.is_empty() {
        if ruida {
            o.push_str(&format!(
                r#"<option value="" disabled>🔌 USB: {}</option>"#,
                esc5(&t(tx, "m.ruidaUsbNone"))
            ));
        } else {
            o.push_str(&format!(
                r#"<option value="">{}</option>"#,
                t(tx, "m.noPorts")
            ));
        }
    }
    Ok(html(o))
}

/// Farbe des Punkts (wie slotStateClass in connListHtml.ts)
fn state_class(st: &str) -> &'static str {
    match st {
        "Idle" => "m-state-idle",
        "Run" | "Jog" | "Home" => "m-state-run",
        "Hold" | "Door" | "Check" | "Sleep" => "m-state-hold",
        "Alarm" => "m-state-alarm",
        _ => "m-state-off",
    }
}

fn mode_icon(m: &str) -> &'static str {
    match m {
        "mill" => "🛠️",
        "laser" => "🔦",
        "plasma" => "🔥",
        _ => "",
    }
}

/// Port kurz: ohne tcp:// und /dev/cu. bzw. /dev/tty (wie shortPort in connListHtml.ts)
pub fn short_port(p: &str) -> String {
    let p = p.strip_prefix("tcp://").unwrap_or(p);
    match p.strip_prefix("/dev/") {
        Some(r) => {
            if let Some(x) = r.strip_prefix("cu.") {
                x.to_string()
            } else if let Some(x) = r.strip_prefix("tty") {
                x.strip_prefix('.').unwrap_or(x).to_string()
            } else {
                r.to_string()
            }
        }
        None => p.to_string(),
    }
}

/// Befehl "m_slots": {slots: [{id, active, connected, state, mode, port, firmware, info: {host?, name?},
/// job: {active, acked, total, paused}}], canAdd, tx} → Maschinen-Plätze. ⛔ „Alle stoppen“ genau dann, wenn zwei oder
/// mehr verbunden sind; ➕ wenn canAdd
pub fn m_slots(a: &Value) -> Result<Value, String> {
    const C: &str = "m_slots";
    let tx = tx(a, C)?;
    let tip = esc5(&t(tx, "ms.selectTip"));
    let slots = list(a, "slots", C)?;
    let mut connected = 0;
    let mut o = format!(
        r#"<div class="m-slots-title">{}</div>"#,
        esc5(&t(tx, "ms.title"))
    );
    for (i, r) in slots.iter().enumerate() {
        let on = flag(r, "connected", C)?;
        if on {
            connected += 1;
        }
        let state = s(r, "state", C)?;
        let st = if !on {
            "Offline"
        } else if state.is_empty() {
            "Idle"
        } else {
            state
        };
        let mode = s(r, "mode", C)?;
        let info = r
            .get("info")
            .filter(|v| v.is_object())
            .ok_or("m_slots: info")?;
        let sub = if on {
            let who = [
                opt(info, "host", C)?,
                opt(info, "name", C)?,
                s(r, "firmware", C)?,
            ]
            .into_iter()
            .find(|x| !x.is_empty())
            .unwrap_or("");
            let sp = short_port(s(r, "port", C)?);
            let parts: Vec<&str> = [who, sp.as_str()]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect();
            parts.join(" · ")
        } else {
            t(tx, "ms.notConnected")
        };
        let job = r
            .get("job")
            .filter(|v| v.is_object())
            .ok_or("m_slots: job")?;
        let (acked, total) = (num(job, "acked", C)?, num(job, "total", C)?);
        let paused = flag(job, "paused", C)?;
        let job_html = if flag(job, "active", C)? {
            let pct = if total != 0.0 {
                js_round((acked / total) * 100.0)
            } else {
                0.0
            };
            format!(
                r#"<span class="m-slot-job">{} %{}</span>"#,
                js_num(pct),
                if paused { " ⏸" } else { "" }
            )
        } else {
            String::new()
        };
        o.push_str(&format!(
            r#"<button type="button" class="m-slot{}" data-id="{}" data-tip="{tip}">
          <span class="m-slot-dot {}"></span>
          <span class="m-slot-text"><b>{} {} · {}</b>
            <small>{}</small></span>
          {job_html}
        </button>"#,
            if flag(r, "active", C)? { " active" } else { "" },
            esc5(s(r, "id", C)?),
            state_class(st),
            mode_icon(mode),
            esc5(&tv(tx, "ms.machineN", &[("n", (i + 1).to_string())])),
            esc5(&t(tx, &format!("mode.{mode}"))),
            esc5(&sub)
        ));
    }
    let add = if flag(a, "canAdd", C)? {
        format!(
            r#"<button type="button" id="m-slot-add" class="btn-secondary btn-compact">➕ {}</button>"#,
            esc5(&t(tx, "ms.add"))
        )
    } else {
        String::new()
    };
    let stop = if connected >= 2 {
        format!(
            r#"<button type="button" id="m-stop-all" class="btn-secondary btn-compact btn-danger-outline" data-tip="{}">⛔ {}</button>"#,
            esc5(&t(tx, "ms.stopAllTip")),
            esc5(&t(tx, "ms.stopAll"))
        )
    } else {
        String::new()
    };
    o.push_str(&format!(
        r#"
      <div class="m-slots-btns">
        {add}
        {stop}
      </div>"#
    ));
    Ok(html(o))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(connected: bool) -> Value {
        json!({ "id": "a", "active": false, "connected": connected, "state": "Run", "mode": "laser", "port": "/dev/cu.usb1",
                "firmware": "", "info": {}, "job": { "active": true, "acked": 1, "total": 3, "paused": false } })
    }

    #[test]
    fn stop_all_when_two_are_connected() {
        let h = |sl: Vec<Value>| {
            m_slots(&json!({ "slots": sl, "canAdd": false, "tx": {} })).unwrap()["html"]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert!(
            h(vec![slot(true), slot(true)]).contains(r#"<button type="button" id="m-stop-all""#)
        );
        assert!(!h(vec![slot(true), slot(false)]).contains("m-stop-all"));
        assert!(h(vec![slot(true)]).contains(r#"<span class="m-slot-job">33 %</span>"#));
        assert!(h(vec![slot(true)]).contains("<small>usb1</small>"));
        // kaputte Eingaben: Fehler (das Fenster baut dann selbst), nie eine Liste ohne Knopf
        assert!(
            m_slots(&json!({ "slots": [slot(true), { "id": 1 }], "canAdd": false, "tx": {} }))
                .is_err()
        );
        assert!(k40_opts(&json!({ "n": 1.5, "usb": "", "notFound": "" })).is_err());
        assert_eq!(state_class("Jog"), "m-state-run");
        assert_eq!(short_port("/dev/ttyUSB0"), "USB0");
        assert_eq!(short_port("/dev/tty.usbserial"), "usbserial");
        assert_eq!(short_port("tcp://192.168.1.5:23"), "192.168.1.5:23");
    }
}
