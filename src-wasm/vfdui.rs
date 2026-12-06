//! FREQUENZUMRICHTER-FENSTER (VFD): Oberfläche und kleine Entscheidungen – wie die *Ts-Fassungen in src/ui/vfdUi.ts
//! bisher (vorher direkt in src/ui/vfdPanel.ts), Zeichen für Zeichen (tests/vfdUiRust.test.ts vergleicht beide).
//!
//! Der Abschnitt steht im Reiter „Maschine“ (Teil des Gerüsts aus rightpanel.rs); die Knöpfe bindet weiterhin
//! vfdPanel.ts über ihre ids, die Verbindung zum Umrichter läuft in der App (src-tauri/src/vfd.rs, modbus.rs).
//! Zahlen lesen wie JavaScript: Number(), parseInt(…, 16), Math.round/min/max, toFixed – auch bei Unsinn gleich.

use crate::jsmath;
use crate::rightpanel;
use crate::wifiplan::{js_trim, js_ws};
use serde_json::{json, Map, Value};

/// Vorlage – aus vfdPanel.ts übernommen (Schleifen ausgeschrieben), Platzhalter wie in rightpanel.rs
const TPL: &str = r#"
    <div class="menu-section-unified only-mill" id="vfd-section">
      <h3 class="menu-trigger">{T:vfd.title}</h3>
      <div class="menu-body rp-box">
        <div class="tool-scope">{T:vfd.intro}</div>

        <label class="ws-field" {tip:vfd.linkTip}><span>{T:vfd.link}</span><select id="vfd-link">
          <option value="rtu" data-i18n="vfd.linkRtu">{e:vfd.linkRtu}</option>
          <option value="tcp" data-i18n="vfd.linkTcp">{e:vfd.linkTcp}</option>
        </select></label>
        <div id="vfd-rtu">
          <div style="display:flex; gap:6px; align-items:flex-end;">
            <label class="ws-field" style="flex:1; min-width:0;" {tip:vfd.portTip}><span>{T:vfd.port}</span><select id="vfd-port"></select></label>
            <button id="vfd-scan" class="btn-secondary btn-compact" style="flex:0 0 auto;" {tip:vfd.scanTip}>🔄</button>
          </div>
          <div class="ws-hostport">
            <label class="ws-field"><span>{T:vfd.baud}</span><select id="vfd-baud">
              <option value="4800">4800</option><option value="9600">9600</option><option value="19200">19200</option><option value="38400">38400</option><option value="57600">57600</option><option value="115200">115200</option>
            </select></label>
            <label class="ws-field" {tip:vfd.parityTip}><span>{T:vfd.parity}</span><select id="vfd-parity">
              <option value="N" data-i18n="vfd.parityN">{e:vfd.parityN}</option>
              <option value="E" data-i18n="vfd.parityE">{e:vfd.parityE}</option>
              <option value="O" data-i18n="vfd.parityO">{e:vfd.parityO}</option>
            </select></label>
          </div>
        </div>
        <label class="ws-field" id="vfd-tcp" {tip:vfd.hostTip}><span>{T:vfd.host}</span><input type="text" id="vfd-host" placeholder="192.168.1.60:502" spellcheck="false"></label>
        <div class="ws-hostport">
          <label class="ws-field" {tip:vfd.unitTip}><span>{T:vfd.unitAddr}</span><input type="number" id="vfd-unit" min="1" max="247" step="1"></label>
          <label class="ws-field" {tip:vfd.profileTip}><span>{T:vfd.profile}</span><select id="vfd-profile"></select></label>
        </div>
        <div class="ws-hostport">
          <label class="ws-field" {tip:vfd.maxRpmTip}><span>{T:vfd.maxRpm}</span><input type="number" id="vfd-max-rpm" min="1" step="1000"></label>
          <label class="ws-field" {tip:vfd.maxHzTip}><span>{T:vfd.maxHz}</span><input type="number" id="vfd-max-hz" min="1" step="10"></label>
        </div>

        <details id="vfd-map" class="vfd-map">
          <summary>{T:vfd.map}</summary>
          <div class="tool-scope">{T:vfd.mapHint}</div>
          <div class="ws-hostport"><label class="ws-field" {tip:vfd.r.controlTip}><span>{T:vfd.r.control}</span><input type="text" data-r="controlReg" spellcheck="false" ></label><label class="ws-field" {tip:vfd.r.speedTip}><span>{T:vfd.r.speed}</span><input type="text" data-r="speedReg" spellcheck="false" ></label></div>
          <div class="ws-hostport"><label class="ws-field" {tip:vfd.r.fwdTip}><span>{T:vfd.r.fwd}</span><input type="text" data-r="cmdFwd" spellcheck="false" ></label><label class="ws-field" {tip:vfd.r.revTip}><span>{T:vfd.r.rev}</span><input type="text" data-r="cmdRev" spellcheck="false" ></label><label class="ws-field" {tip:vfd.r.stopTip}><span>{T:vfd.r.stop}</span><input type="text" data-r="cmdStop" spellcheck="false" ></label></div>
          <label class="ws-field"><span>{T:vfd.r.speedUnit}</span><select data-r="speedUnit"><option value="hz100" data-i18n="vfd.unit.hz100">{e:vfd.unit.hz100}</option><option value="hz10" data-i18n="vfd.unit.hz10">{e:vfd.unit.hz10}</option><option value="rpm" data-i18n="vfd.unit.rpm">{e:vfd.unit.rpm}</option><option value="percent100" data-i18n="vfd.unit.percent100">{e:vfd.unit.percent100}</option></select></label>
          <div class="ws-hostport"><label class="ws-field" {tip:vfd.r.actualTip}><span>{T:vfd.r.actual}</span><input type="text" data-r="actualReg" spellcheck="false" placeholder="–"></label>
            <label class="ws-field" {tip:vfd.r.readTip}><span>{T:vfd.r.read}</span><select data-r="actualRead"><option value="holding">03</option><option value="input">04</option></select></label></div>
          <label class="ws-field"><span>{T:vfd.r.actualUnit}</span><select data-r="actualUnit"><option value="hz100" data-i18n="vfd.unit.hz100">{e:vfd.unit.hz100}</option><option value="hz10" data-i18n="vfd.unit.hz10">{e:vfd.unit.hz10}</option><option value="rpm" data-i18n="vfd.unit.rpm">{e:vfd.unit.rpm}</option><option value="percent100" data-i18n="vfd.unit.percent100">{e:vfd.unit.percent100}</option></select></label>
          <div class="ws-hostport"><label class="ws-field" {tip:vfd.r.faultTip}><span>{T:vfd.r.fault}</span><input type="text" data-r="faultReg" spellcheck="false" placeholder="–"></label>
            <label class="ws-field" {tip:vfd.r.readTip}><span>{T:vfd.r.read}</span><select data-r="faultRead"><option value="holding">03</option><option value="input">04</option></select></label></div>
          <button id="vfd-copy" class="btn-secondary btn-compact" {tip:vfd.copyTip}>⧉ {T:vfd.copy}</button>
        </details>

        <button id="vfd-connect" class="btn-primary"></button>

        <div id="vfd-live" style="display:none;">
          <div class="sp-state-row"><span id="vfd-state" class="sp-state sp-off"></span></div>
          <div id="vfd-fault" class="tool-scope"></div>
          <div class="prop-row" {tip:vfd.rpmTip}>{T:vfd.rpm}<input type="number" id="vfd-rpm" min="0" step="100" class="prop-input">
            <button id="vfd-set" class="btn-secondary btn-compact">{T:vfd.set}</button></div>
          <div class="sp-btns">
            <button id="vfd-fwd" class="btn-primary" {tip:vfd.fwdTip}>↻ {T:vfd.fwd}</button>
            <button id="vfd-rev" class="btn-secondary" {tip:vfd.revTip}>↺ {T:vfd.rev}</button>
          </div>
          <button id="vfd-stop" class="btn-secondary sp-stop" {tip:vfd.stopTip}>■ {T:vfd.stop}</button>
        </div>
      </div>
    </div>"#;

/// Zahl aus Bits (höchstes zuerst, ohne führende Nullen) – auf die nächste f64 gerundet (Hälfte: gerade)
fn bits_to_f64(bits: &[bool]) -> f64 {
    let n = bits.len();
    if n == 0 {
        return 0.0;
    }
    let take = n.min(53);
    let mut m: u64 = 0;
    for &b in &bits[..take] {
        m = (m << 1) | b as u64;
    }
    let mut e = n - take;
    if n > 53 {
        let r = bits[53];
        let sticky = bits[54..].iter().any(|&b| b);
        if r && (sticky || m & 1 == 1) {
            m += 1;
            if m == 1 << 53 {
                m >>= 1;
                e += 1;
            }
        }
    }
    if e + 53 > 1024 {
        return f64::INFINITY;
    }
    m as f64 * 2f64.powi(e as i32)
}

/// Ziffern zur Basis 2, 8 oder 16 → Zahl (None = eine Ziffer passt nicht)
fn radix_value(d: &str, radix: u32) -> Option<f64> {
    let per = match radix {
        2 => 1,
        8 => 3,
        _ => 4,
    };
    let mut bits = vec![];
    for c in d.chars() {
        let v = c.to_digit(radix)?;
        for i in (0..per).rev() {
            bits.push(v >> i & 1 == 1);
        }
    }
    let first = bits.iter().position(|&b| b).unwrap_or(bits.len());
    Some(bits_to_f64(&bits[first..]))
}

/// Number(s) in JavaScript (NaN = keine Zahl)
pub fn js_number(s: &str) -> f64 {
    let x = js_trim(s);
    if x.is_empty() {
        return 0.0;
    }
    let b = x.as_bytes();
    if b.len() >= 2 && b[0] == b'0' {
        let radix = match b[1] {
            b'x' | b'X' => 16,
            b'o' | b'O' => 8,
            b'b' | b'B' => 2,
            _ => 0,
        };
        if radix > 0 {
            return if x.len() == 2 {
                f64::NAN
            } else {
                radix_value(&x[2..], radix).unwrap_or(f64::NAN)
            };
        }
    }
    let (neg, rest) = match b[0] {
        b'-' => (true, &x[1..]),
        b'+' => (false, &x[1..]),
        _ => (false, x),
    };
    let sign = |v: f64| if neg { -v } else { v };
    if rest == "Infinity" {
        return sign(f64::INFINITY);
    }
    let r = rest.as_bytes();
    let digits = |mut i: usize| {
        while i < r.len() && r[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    let i_end = digits(0);
    let (f_start, f_end) = if i_end < r.len() && r[i_end] == b'.' {
        (i_end + 1, digits(i_end + 1))
    } else {
        (i_end, i_end)
    };
    if i_end == 0 && f_end == f_start {
        return f64::NAN;
    }
    let mut exp = String::from("0");
    let mut i = f_end;
    if i < r.len() && (r[i] == b'e' || r[i] == b'E') {
        i += 1;
        let mut es = String::new();
        if i < r.len() && (r[i] == b'+' || r[i] == b'-') {
            if r[i] == b'-' {
                es.push('-');
            }
            i += 1;
        }
        let e_end = digits(i);
        if e_end == i {
            return f64::NAN;
        }
        let ed = rest[i..e_end].trim_start_matches('0');
        es.push_str(if ed.is_empty() { "0" } else { ed });
        exp = es;
        i = e_end;
    }
    if i != r.len() {
        return f64::NAN;
    }
    let int = if i_end == 0 { "0" } else { &rest[..i_end] };
    let frac = if f_end == f_start { "0" } else { &rest[f_start..f_end] };
    sign(format!("{int}.{frac}e{exp}").parse::<f64>().unwrap_or(f64::NAN))
}

/// parseInt(s, 16) in JavaScript – nur bis 2^64 genau (mehr braucht hier niemand: alles über 65535 ist ungültig)
fn parse_int16(s: &str) -> f64 {
    let x = s.trim_start_matches(js_ws);
    let (neg, rest) = if let Some(r) = x.strip_prefix('-') {
        (true, r)
    } else {
        (false, x.strip_prefix('+').unwrap_or(x))
    };
    let rest = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")).unwrap_or(rest);
    let mut v: u64 = 0;
    let mut any = false;
    for c in rest.chars() {
        let Some(d) = c.to_digit(16) else { break };
        any = true;
        v = v.saturating_mul(16).saturating_add(d as u64);
    }
    if !any {
        return f64::NAN;
    }
    if neg {
        -(v as f64)
    } else {
        v as f64
    }
}

/// Math.round in JavaScript (auch -0 wie dort)
fn js_round(x: f64) -> f64 {
    let r = jsmath::js_round(x);
    if r == 0.0 && x.is_sign_negative() {
        -0.0
    } else {
        r
    }
}

/// Math.min in JavaScript (NaN gewinnt, -0 kleiner als +0)
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a.is_sign_negative() {
            a
        } else {
            b
        }
    } else {
        a.min(b)
    }
}

/// Math.max in JavaScript (NaN gewinnt, +0 größer als -0)
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a.is_sign_negative() {
            b
        } else {
            a
        }
    } else {
        a.max(b)
    }
}

/// Register-Eingabe "0x2000", "2000h" oder dezimal → 0 … 65535 (None = leer/ungültig)
pub fn reg(v: &str) -> Option<f64> {
    let x = js_trim(v).to_lowercase();
    if x.is_empty() {
        return None;
    }
    let n = if let Some(h) = x.strip_prefix("0x") {
        parse_int16(h)
    } else if let Some(h) = x.strip_suffix('h') {
        parse_int16(h)
    } else {
        js_number(&x)
    };
    (n.is_finite() && n.fract() == 0.0 && (0.0..=65535.0).contains(&n)).then_some(n)
}

/// Fehler aus der App → Text-Schlüssel ({raw} = Meldung unverändert)
pub fn err(m: &str) -> Value {
    let k = |k: &str| json!({ "k": k });
    if m.starts_with("modbus-timeout") {
        return k("vfd.err.timeout");
    }
    if m.starts_with("modbus-crc") {
        return k("vfd.err.crc");
    }
    if m.starts_with("modbus-exception") {
        let code = m.split(':').nth(1).map(js_trim).filter(|c| !c.is_empty()).unwrap_or("?");
        return json!({ "k": "vfd.err.exception", "p": { "code": code } });
    }
    if m.starts_with("modbus-frame") {
        return k("vfd.err.frame");
    }
    if m.starts_with("modbus-io") {
        let e = m.find(':').map(|i| &m[i + 1..]).unwrap_or(m);
        return json!({ "k": "vfd.err.io", "p": { "e": js_trim(e) } });
    }
    match m {
        "vfd-unit" => k("vfd.err.unit"),
        "vfd-range" => k("vfd.err.range"),
        "vfd-profile" => k("vfd.err.profile"),
        "not connected" => k("vfd.err.notConnected"),
        _ => json!({ "raw": m }),
    }
}

/// Anzeige von Ist-Drehzahl und Störung (st null = keine Antwort: Störungszeile bleibt)
pub fn status(st: &Value) -> Value {
    if !st.is_object() {
        return json!({ "state": { "k": "vfd.noAnswer" }, "on": false });
    }
    let num = |k: &str| st.get(k).and_then(|v| v.as_f64());
    let hz = num("hz").unwrap_or(0.0);
    let state = match num("rpm") {
        None => json!({ "k": "vfd.noActual" }),
        Some(rpm) => {
            let hzt = if hz.abs() >= 1e21 {
                jsmath::js_num(hz)
            } else {
                jsmath::to_fixed(hz, 1)
            };
            json!({ "k": "vfd.actual", "p": { "rpm": js_round(rpm), "hz": hzt } })
        }
    };
    let (fault, danger) = match num("fault") {
        None => (Value::Null, false),
        Some(f) if f == 0.0 => (json!({ "k": "vfd.faultNone" }), false),
        Some(f) => (json!({ "k": "vfd.fault", "p": { "code": f } }), true),
    };
    json!({ "state": state, "on": hz > 0.05, "fault": fault, "danger": danger })
}

/// Zahlenfeld: Eingabe → Wert (ungültig/zu klein = Standard, zu groß = Grenze)
pub fn field(id: &str, v: &str, max_rpm: f64) -> f64 {
    let n = |min: f64, max: f64, def: f64| {
        let x = js_number(v);
        if x.is_finite() && x >= min {
            js_min(max, x)
        } else {
            def
        }
    };
    match id {
        "vfd-rpm" => n(0.0, max_rpm, 0.0),
        "vfd-baud" => n(1200.0, 921600.0, 9600.0),
        "vfd-unit" => js_round(n(1.0, 247.0, 1.0)),
        "vfd-max-rpm" => n(1.0, 100000.0, 24000.0),
        "vfd-max-hz" => n(1.0, 3000.0, 400.0),
        _ => n(0.0, 0.0, 0.0),
    }
}

/// Drehzahl für „Setzen“: 0 … maxRpm, Unsinn = 0
pub fn set_rpm(v: &str, max_rpm: f64) -> f64 {
    let x = js_number(v);
    let x = if x.is_nan() || x == 0.0 { 0.0 } else { x };
    js_max(0.0, js_min(max_rpm, x))
}

/// Befehl "vfd_panel": {keys: true} → {keys}; {tx} → {html}
pub fn panel(a: &Value) -> Result<Value, String> {
    if a.get("keys").and_then(|v| v.as_bool()) == Some(true) {
        return Ok(json!({ "keys": rightpanel::keys_of(TPL) }));
    }
    let empty = Map::new();
    let tx = a.get("tx").and_then(|v| v.as_object()).unwrap_or(&empty);
    Ok(json!({ "html": rightpanel::expand("vfd_panel", TPL, tx, &empty)? }))
}

/// Befehl "vfd_ui": {op: reg | err | status | field | setRpm, …}
pub fn run(a: &Value) -> Result<Value, String> {
    let s = |k: &str| a.get(k).and_then(|v| v.as_str()).ok_or_else(|| format!("vfd_ui: {k}"));
    let max_rpm = || a.get("maxRpm").and_then(|v| v.as_f64()).ok_or("vfd_ui: maxRpm");
    Ok(match a.get("op").and_then(|v| v.as_str()).unwrap_or("") {
        "reg" => json!({ "n": reg(s("v")?) }),
        "err" => err(s("m")?),
        "status" => status(a.get("st").unwrap_or(&Value::Null)),
        "field" => json!({ "v": field(s("id")?, s("v")?, max_rpm()?) }),
        "setRpm" => json!({ "v": set_rpm(s("v")?, max_rpm()?) }),
        _ => return Err("vfd_ui: op".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_like_javascript() {
        assert_eq!(js_number(""), 0.0);
        assert_eq!(js_number(" 0x1F "), 31.0);
        assert_eq!(js_number("0b101"), 5.0);
        assert_eq!(js_number("1.e2"), 100.0);
        assert_eq!(js_number(".5"), 0.5);
        assert!(js_number("+0x1").is_nan() && js_number("inf").is_nan() && js_number("1e").is_nan() && js_number(".").is_nan());
        assert_eq!(js_number("-Infinity"), f64::NEG_INFINITY);
        assert_eq!(reg("0x2000"), Some(8192.0));
        assert_eq!(reg("2000h"), Some(8192.0));
        assert_eq!(reg("0x 12"), Some(18.0));
        assert_eq!(reg("12zz"), None);
        assert_eq!(reg("0x12zz"), Some(18.0));
        assert_eq!(reg("65536"), None);
        assert_eq!(field("vfd-unit", "3.5", 0.0), 4.0);
        assert_eq!(set_rpm("abc", 24000.0), 0.0);
        assert_eq!(set_rpm("99999", 24000.0), 24000.0);
    }

    #[test]
    fn stop_button_is_in_the_panel() {
        let h = panel(&json!({ "tx": {} })).unwrap();
        assert!(h["html"]
            .as_str()
            .unwrap()
            .contains(r#"<button id="vfd-stop" class="btn-secondary sp-stop" data-i18n-tip="vfd.stopTip""#));
    }
}
