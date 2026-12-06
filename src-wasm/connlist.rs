//! LISTEN BEIM VERBINDEN als HTML – wie die *Ts-Fassungen in src/ui/connListHtml.ts bisher (vorher direkt in
//! src/connection.ts), Zeichen für Zeichen (tests/connListRust.test.ts vergleicht beide).
//!
//! Befehle: net_find (📡-Suche), k40_opts und port_opts (Port-Auswahl), m_slots (Maschinen-Plätze mit „Alle stoppen“).
//! NUR DAS HTML: Suchen, Verbinden, Auswählen und Stoppen bleiben in connection.ts. Namen von Geräten und Ports
//! kommen von außen und werden immer maskiert. SICHERHEIT: Das Fenster prüft, dass „Alle stoppen“ im Ergebnis
//! steht, wenn es da sein soll – sonst baut es die Liste selbst.

use crate::jsmath::js_num;
use crate::rightpanel::{esc5, esc_attr};
use serde_json::{json, Value};

fn s<'a>(a: &'a Value, k: &str, cmd: &str) -> Result<&'a str, String> {
    a.get(k)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{cmd}: {k}"))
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

fn html(h: String) -> Value {
    json!({ "html": h })
}

/// Befehl "net_find": {head, closeTip, none, dup, devs: [{ip, port, kind, host, label, hint, use}]} → Liste der 📡-Suche
pub fn net_find(a: &Value) -> Result<Value, String> {
    const C: &str = "net_find";
    let devs = list(a, "devs", C)?;
    let mut o = format!(
        r#"
        <div class="net-find-head"><span>{}</span>
          <button class="net-find-x" data-tip="{}">✕</button></div>
        "#,
        esc_attr(s(a, "head", C)?),
        esc_attr(s(a, "closeTip", C)?)
    );
    if devs.is_empty() {
        o.push_str(&format!(
            r#"<div class="net-find-none">{}</div>"#,
            esc_attr(s(a, "none", C)?)
        ));
    }
    for d in devs {
        let (ip, kind, host) = (s(d, "ip", C)?, s(d, "kind", C)?, s(d, "host", C)?);
        let port = js_num(num(d, "port", C)?);
        let busy = kind == "connected";
        let txt = if host.is_empty() {
            format!("<b>{}<em>:{port}</em></b>", esc_attr(ip))
        } else {
            format!(
                r#"<b><span class="net-host">{}</span><span class="net-ipline">{}:{port}</span></b>"#,
                esc_attr(host),
                esc_attr(ip)
            )
        };
        let hint = s(d, "hint", C)?;
        o.push_str(&format!(
            r#"
          <button class="net-find-item{}{}" data-addr="{}"{}>
            <span class="net-find-dot"></span>
            <span class="net-find-txt">{txt}<small>{}{}</small></span>
            <span class="net-find-use">{}</span>
          </button>"#,
            if kind == "grbl" { " grbl" } else { "" },
            if busy { " busy" } else { "" },
            esc_attr(&format!("{ip}:{port}")),
            if busy { " disabled" } else { "" },
            esc_attr(s(d, "label", C)?),
            if hint.is_empty() {
                String::new()
            } else {
                format!(" · {hint}")
            },
            esc_attr(s(d, "use", C)?)
        ));
    }
    o.push_str("\n        ");
    let dup = s(a, "dup", C)?;
    if !dup.is_empty() {
        o.push_str(&format!(
            r#"<div class="net-find-dup">{}</div>"#,
            esc_attr(dup)
        ));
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

/// Befehl "port_opts": {ruida, net, netVal, ports: [{name, extra, hint}], ruidaNet, ruidaUsbNone, noPorts}
/// → Port-Auswahl (USB/seriell, dazu „Netzwerk“)
pub fn port_opts(a: &Value) -> Result<Value, String> {
    const C: &str = "port_opts";
    let ruida = flag(a, "ruida", C)?;
    let mut o = String::new();
    if flag(a, "net", C)? {
        o.push_str(&format!(
            r#"<option value="{}">🌐 {}</option>"#,
            s(a, "netVal", C)?,
            s(a, "ruidaNet", C)?
        ));
    }
    let ports = list(a, "ports", C)?;
    for p in ports {
        let (name, extra, hint) = (s(p, "name", C)?, s(p, "extra", C)?, s(p, "hint", C)?);
        o.push_str(&format!(
            r#"<option value="{}" title="{}">{}{}{}{}</option>"#,
            esc5(name),
            esc5(hint),
            if ruida { "🔌 USB: " } else { "" },
            esc5(name),
            if extra.is_empty() {
                String::new()
            } else {
                format!(" – {}", esc5(extra))
            },
            if hint.is_empty() {
                String::new()
            } else {
                format!(" ({})", esc5(hint))
            }
        ));
    }
    if ports.is_empty() {
        if ruida {
            o.push_str(&format!(
                r#"<option value="" disabled>🔌 USB: {}</option>"#,
                esc5(s(a, "ruidaUsbNone", C)?)
            ));
        } else {
            o.push_str(&format!(
                r#"<option value="">{}</option>"#,
                s(a, "noPorts", C)?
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

/// Befehl "m_slots": {title, selectTip, rows: [{id, active, state, mode, name, modeText, sub, job}], add, stopAll}
/// → Maschinen-Plätze. add null = kein ➕, stopAll null = kein ⛔ (sonst {label, tip})
pub fn m_slots(a: &Value) -> Result<Value, String> {
    const C: &str = "m_slots";
    let tip = esc5(s(a, "selectTip", C)?);
    let mut o = format!(
        r#"<div class="m-slots-title">{}</div>"#,
        esc5(s(a, "title", C)?)
    );
    for r in list(a, "rows", C)? {
        let job = match r.get("job") {
            None | Some(Value::Null) => String::new(),
            Some(j) => format!(
                r#"<span class="m-slot-job">{} %{}</span>"#,
                js_num(num(j, "pct", C)?),
                if flag(j, "paused", C)? { " ⏸" } else { "" }
            ),
        };
        o.push_str(&format!(
            r#"<button type="button" class="m-slot{}" data-id="{}" data-tip="{tip}">
          <span class="m-slot-dot {}"></span>
          <span class="m-slot-text"><b>{} {} · {}</b>
            <small>{}</small></span>
          {job}
        </button>"#,
            if flag(r, "active", C)? { " active" } else { "" },
            esc5(s(r, "id", C)?),
            state_class(s(r, "state", C)?),
            mode_icon(s(r, "mode", C)?),
            esc5(s(r, "name", C)?),
            esc5(s(r, "modeText", C)?),
            esc5(s(r, "sub", C)?)
        ));
    }
    let add = match a.get("add") {
        None | Some(Value::Null) => String::new(),
        Some(v) => format!(
            r#"<button type="button" id="m-slot-add" class="btn-secondary btn-compact">➕ {}</button>"#,
            esc5(v.as_str().ok_or("m_slots: add")?)
        ),
    };
    let stop = match a.get("stopAll") {
        None | Some(Value::Null) => String::new(),
        Some(v) => format!(
            r#"<button type="button" id="m-stop-all" class="btn-secondary btn-compact btn-danger-outline" data-tip="{}">⛔ {}</button>"#,
            esc5(s(v, "tip", C)?),
            esc5(s(v, "label", C)?)
        ),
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

    #[test]
    fn stop_all_is_there_when_asked() {
        let a = json!({ "title": "M", "selectTip": "t", "rows": [], "add": null, "stopAll": { "label": "Stop", "tip": "x" } });
        let h = m_slots(&a).unwrap();
        assert!(h["html"]
            .as_str()
            .unwrap()
            .contains(r#"<button type="button" id="m-stop-all""#));
        let a = json!({ "title": "M", "selectTip": "t", "rows": [], "add": null, "stopAll": null });
        assert!(!m_slots(&a).unwrap()["html"]
            .as_str()
            .unwrap()
            .contains("m-stop-all"));
        // kaputte Eingaben: Fehler (das Fenster baut dann selbst), nie ohne Knopf
        assert!(m_slots(
            &json!({ "title": "M", "selectTip": "t", "rows": [], "stopAll": { "label": 1 } })
        )
        .is_err());
        assert!(k40_opts(&json!({ "n": 1.5, "usb": "", "notFound": "" })).is_err());
        assert_eq!(state_class("Jog"), "m-state-run");
    }
}
