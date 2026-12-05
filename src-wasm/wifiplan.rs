//! WLAN-ZUGANGSDATEN SICHER ANS BOARD SCHICKEN – welche Befehle in welcher Reihenfolge, wie planWifi / analyze /
//! fluidEncode / hostSlug / hostLine / isDefaultHost / parseApList in src/wifiCodec.ts bisher (tests/wifiRust.test.ts
//! vergleicht mit der TypeScript-Fassung). Warum es das braucht, steht oben in wifiCodec.ts: GRBL fängt ! ? ~ und alle
//! Bytes ab 0x80 unterwegs ab, ( ) ; und Leerzeichen sind je nach Firmware unsicher.
//!
//! WICHTIG: Das Passwort steht in den Zeilen des Plans – es darf nie in eine Fehlermeldung oder ins Protokoll.
//! Deshalb liest der Befehl seine Werte nur nachsichtig (fehlt etwas: leer) und meldet nie einen Wert zurück.

use crate::gcodesim::{mn, mx};
use serde_json::{json, Value};
use unicode_normalization::UnicodeNormalization;

/// Leerraum wie `\s` / trim() in JavaScript (ohne U+0085, mit U+FEFF)
pub fn js_ws(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(js_ws)
}

#[derive(Default)]
pub struct Report {
    pub realtime: Vec<String>,
    pub non_ascii: Vec<String>,
    pub comment: Vec<String>,
    pub space: bool,
    pub percent: bool,
    pub control: bool,
}

impl Report {
    pub fn json(&self) -> Value {
        json!({ "realtime": self.realtime, "nonAscii": self.non_ascii, "comment": self.comment, "space": self.space,
            "percent": self.percent, "control": self.control })
    }
}

/// welche Zeichen unterwegs verloren gehen könnten
pub fn analyze(s: &str) -> Report {
    let mut r = Report::default();
    fn add(list: &mut Vec<String>, c: char) {
        let c = c.to_string();
        if !list.contains(&c) {
            list.push(c);
        }
    }
    for c in s.chars() {
        let code = c as u32;
        if c == '!' || c == '?' || c == '~' {
            add(&mut r.realtime, c);
        } else if code > 126 {
            add(&mut r.non_ascii, c);
        } else if code < 32 || code == 127 {
            r.control = true;
        } else if c == '(' || c == ')' || c == ';' {
            add(&mut r.comment, c);
        } else if c == ' ' {
            r.space = true;
        } else if c == '%' {
            r.percent = true;
        }
    }
    r
}

/// Für FluidNC: Zeichen, die unterwegs verloren gehen könnten, als %HH (UTF-8-Bytes einzeln)
pub fn fluid_encode(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        let code = c as u32;
        if code > 126 || "!?~%();= \t".contains(c) || code < 32 {
            let mut b = [0u8; 4];
            for x in c.encode_utf8(&mut b).bytes() {
                o.push_str(&format!("%{x:02X}"));
            }
        } else {
            o.push(c);
        }
    }
    o
}

/// Name der Maschine im Netzwerk: nur a–z, 0–9 und „-“, höchstens 32 Zeichen („Laser Garage“ → „laser-garage“)
pub fn host_slug(name: &str) -> String {
    let low = js_trim(name)
        .to_lowercase()
        .replace('ä', "ae")
        .replace('ö', "oe")
        .replace('ü', "ue")
        .replace('ß', "ss");
    let plain: String = low.nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect();
    let mut s = String::new();
    for c in plain.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' {
            s.push(c);
        } else {
            // jedes andere Zeichen wird „-“ (Folgen werden unten zu einem zusammengelegt)
            s.push('-');
        }
    }
    // -+ → -, Rand-„-“ weg, auf 32 kürzen, Schluss-„-“ weg
    let mut t = String::new();
    for c in s.chars() {
        if !(c == '-' && t.ends_with('-')) {
            t.push(c);
        }
    }
    let t = t.strip_prefix('-').unwrap_or(&t);
    let t = t.strip_suffix('-').unwrap_or(t);
    let cut: String = t.chars().take(32).collect();
    cut.strip_suffix('-').unwrap_or(&cut).to_string()
}

/// Befehl für den Namen je Firmware (halKey: $320 Heimnetz bei ESP32, $300 bei Ethernet)
pub fn host_line(fw: &str, host: &str, hal_key: &str) -> String {
    if host.is_empty() {
        return String::new();
    }
    match fw {
        "fluidnc" => format!("$Hostname={host}"),
        "grblhal" => format!("{hal_key}={host}"),
        "esp32" => format!("[ESP112]{host}"),
        _ => String::new(),
    }
}

/// Standard-Namen ab Werk: /^(mks[_-]?(grbl|dlc32?)?|grblesp|grbl|fluidnc|grblhal|esp3d|espressif|esp32[-_a-z0-9]*)$/i
/// (/i ohne u-Schalter faltet nur ASCII-Buchstaben)
pub fn is_default_host(h: &str) -> bool {
    let s = js_trim(h).to_ascii_lowercase();
    if ["grblesp", "grbl", "fluidnc", "grblhal", "esp3d", "espressif"].contains(&s.as_str()) {
        return true;
    }
    if let Some(rest) = s.strip_prefix("esp32") {
        return rest
            .chars()
            .all(|c| c == '-' || c == '_' || c.is_ascii_lowercase() || c.is_ascii_digit());
    }
    if let Some(rest) = s.strip_prefix("mks") {
        let rest = rest.strip_prefix(['_', '-']).unwrap_or(rest);
        return ["", "grbl", "dlc3", "dlc32"].contains(&rest);
    }
    false
}

pub struct Plan {
    pub route: &'static str,
    pub lines: Vec<String>,
    pub secret: Vec<i64>,
    pub restart: String,
    pub notes: Vec<&'static str>,
    pub error: &'static str,
    pub switch_last: bool,
}

impl Plan {
    pub fn json(&self) -> Value {
        let mut v = json!({ "route": self.route, "lines": self.lines, "secret": self.secret, "restart": self.restart,
            "notes": self.notes, "error": self.error });
        if self.switch_last {
            v["switchLast"] = json!(true);
        }
        v
    }
}

/// parseInt(s, 10) wie in JavaScript: Leerraum, Vorzeichen, Ziffern bis zum ersten anderen Zeichen; sonst NaN
fn js_parse_int(s: &str) -> f64 {
    let t = s.trim_start_matches(js_ws);
    let (neg, t) = match t.chars().next() {
        Some('-') => (true, &t[1..]),
        Some('+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    let v: f64 = digits.parse().unwrap_or(f64::NAN);
    if neg {
        -v
    } else {
        v
    }
}

/// ToInt32 wie bei `v & 1` / `v | 1` in JavaScript
fn to_int32(v: f64) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    let m = v.trunc().rem_euclid(4294967296.0);
    (if m >= 2147483648.0 { m - 4294967296.0 } else { m }) as i32
}

/// Was wird wie geschickt? can_web = Weboberfläche erreichbar; hal39/hal70 = aktuelle Werte bei grblHAL (None = unbekannt)
#[allow(clippy::too_many_arguments)]
pub fn plan(
    fw: &str,
    sta: bool,
    ssid: &str,
    pw: &str,
    can_web: bool,
    hal39: Option<&str>,
    mks: bool,
    host: &str,
    hal70: Option<&str>,
    hal_host_key: &str,
) -> Plan {
    let mut plan = plan_core(fw, sta, ssid, pw, can_web, hal39, mks);
    // grblHAL: CNC Craft verbindet per Telnet ($70 Bit 0). Ist Telnet aus, mit einschalten; danach $REBOOT
    if fw == "grblhal" && plan.error.is_empty() && !plan.lines.is_empty() {
        let v = hal70.map_or(f64::NAN, js_parse_int);
        if v.is_finite() && to_int32(v) & 1 == 0 {
            plan.lines.push(format!("$70={}", to_int32(v) | 1));
            plan.notes.push("wifi.note.halTelnet");
        } else if !v.is_finite() {
            plan.notes.push("wifi.note.halNoTelnet");
        }
        plan.restart = "$REBOOT".into();
    }
    let hl = host_line(fw, host, hal_host_key);
    if !hl.is_empty() && plan.error.is_empty() && !plan.lines.is_empty() {
        // gleich hinter das Passwort, vor das Umschalten
        let at = (plan.secret.iter().copied().max().unwrap_or(1).max(1) + 1) as usize;
        plan.lines.insert(at.min(plan.lines.len()), hl);
    }
    plan
}

fn plan_core(fw: &str, sta: bool, ssid: &str, pw: &str, can_web: bool, hal39: Option<&str>, mks: bool) -> Plan {
    let mut plan = Plan {
        route: "serial",
        lines: vec![],
        secret: vec![],
        restart: String::new(),
        notes: vec![],
        error: "",
        switch_last: false,
    };
    let both = format!("{ssid}{pw}");
    let r = analyze(&both);
    let fail = |mut p: Plan, e: &'static str| {
        p.route = "none";
        p.error = e;
        p
    };
    // Grundregeln von WLAN selbst
    if fw == "none" {
        return fail(plan, "wifi.err.noWifi");
    }
    if js_trim(ssid).is_empty() || ssid.len() > 32 {
        return fail(plan, "wifi.err.ssid");
    }
    if !pw.is_empty() && (pw.len() < 8 || pw.len() > 63) {
        return fail(plan, "wifi.err.pwLen");
    }
    if r.control {
        return fail(plan, "wifi.err.control");
    }
    let risky = !r.realtime.is_empty() || !r.non_ascii.is_empty();
    let unsafe_ = !r.comment.is_empty() || r.space;

    if fw == "fluidnc" {
        let pre = if sta { "$Sta" } else { "$AP" };
        plan.lines = vec![
            format!("{pre}/SSID={}", fluid_encode(ssid)),
            format!("{pre}/Password={}", fluid_encode(pw)),
            format!("$WiFi/Mode={}", if sta { "STA>AP" } else { "AP" }),
        ];
        plan.secret = vec![1];
        plan.restart = "$Bye".into();
        if risky || unsafe_ || r.percent {
            plan.notes.push("wifi.note.fluidEnc");
        }
        if sta {
            plan.notes.push("wifi.note.fluidFallback");
        }
        return plan;
    }

    if fw == "grblhal" {
        // $73 WLAN-Art (1 = Heimnetz, 2 = eigenes WLAN), $74/$75 Heimnetz, $76/$77 eigenes WLAN
        let (s_id, p_id, m) = if sta { (74, 75, 1) } else { (76, 77, 2) };
        if !r.non_ascii.is_empty() {
            if !can_web {
                return fail(plan, "wifi.err.halUmlaut");
            }
            plan.route = "web";
            plan.notes.push("wifi.note.web");
        }
        plan.lines = vec![format!("${s_id}={ssid}"), format!("${p_id}={pw}"), format!("$73={m}")];
        plan.secret = vec![1];
        if !r.realtime.is_empty() && plan.route == "serial" {
            // druckbare Echtzeit-Zeichen kurz ausschalten, danach alten Wert zurück
            let mut l = vec!["$39=0".to_string()];
            l.append(&mut plan.lines);
            l.push(format!("$39={}", hal39.unwrap_or("1")));
            plan.lines = l;
            plan.secret = vec![2];
            plan.notes.push("wifi.note.hal39");
        }
        if unsafe_ {
            plan.notes.push("wifi.note.halComment");
        }
        return plan;
    }

    if mks {
        return plan_mks(plan, sta, ssid, pw, can_web, risky, unsafe_);
    }

    // Grbl_ESP32 / MKS DLC32: [ESP100] Heimnetz-Name, [ESP101] Passwort, [ESP110] Funk-Art
    plan.lines = if sta {
        vec![format!("[ESP100]{ssid}"), format!("[ESP101]{pw}"), "[ESP110]STA".into()]
    } else {
        vec![format!("[ESP105]{ssid}"), format!("[ESP106]{pw}"), "[ESP110]AP".into()]
    };
    plan.secret = vec![1];
    plan.restart = "[ESP444]RESTART".into();
    // „]“ trennt bei [ESP…]-Befehlen Befehl und Wert – im Wert geht es nicht
    if both.contains(']') {
        return fail(plan, "wifi.err.bracket");
    }
    if risky {
        if !can_web {
            return fail(plan, "wifi.err.espNeedWeb");
        }
        plan.route = "web";
        plan.notes.push("wifi.note.web");
    } else if unsafe_ && can_web {
        plan.route = "web";
        plan.notes.push("wifi.note.webSafer");
    } else if unsafe_ {
        plan.notes.push("wifi.note.espComment");
    }
    plan
}

/// MKS DLC32 MAX: $50–$54 (über die Leitung) bzw. [ESP401] (über die Weboberfläche); $50 zuletzt (schaltet sofort um)
fn plan_mks(mut plan: Plan, sta: bool, ssid: &str, pw: &str, can_web: bool, risky: bool, unsafe_: bool) -> Plan {
    let (s_id, p_id, m) = if sta { (53, 54, 2) } else { (51, 52, 1) };
    plan.switch_last = true;
    plan.restart = "[ESP444]RESTART".into();
    plan.secret = vec![1];
    let radio = if sta { "[ESP110]STA" } else { "[ESP110]AP" };
    if risky || (unsafe_ && can_web) {
        if !can_web {
            plan.route = "none";
            plan.error = "wifi.err.espNeedWeb";
            return plan;
        }
        // [ESP401] zerlegt „P=… T=… V=…“ an „=“ und das Ende an „]“ – diese beiden gehen dort nicht
        if format!("{ssid}{pw}").contains(['=', ']']) {
            plan.route = "none";
            plan.error = "wifi.err.mksWebChars";
            return plan;
        }
        plan.route = "web";
        let w = |n: i32, v: &str| format!("[ESP401]P={n} T={} V={v}", if n == 50 { "B" } else { "S" });
        plan.lines = vec![w(s_id, ssid), w(p_id, pw), radio.into(), w(50, &m.to_string())];
        plan.notes.push(if risky { "wifi.note.web" } else { "wifi.note.webSafer" });
        return plan;
    }
    plan.lines = vec![format!("${s_id}={ssid}"), format!("${p_id}={pw}"), radio.into(), format!("$50={m}")];
    if unsafe_ {
        plan.notes.push("wifi.note.espComment");
    }
    plan
}

/// Antwort auf [ESP410] auswerten: {"AP_LIST":[{"SSID":"…","SIGNAL":"80","IS_PROTECTED":"1"}, …]} – wie parseApList,
/// aber ohne das Sortieren (das macht das Fenster mit localeCompare): gleiche Namen nur einmal (stärkstes Signal, an der
/// Stelle des ersten), versteckte Netze weg. Rückgabe: (ssid, signal 0…100, geschützt)
pub fn ap_list(text: &str) -> Vec<(String, f64, bool)> {
    let c: Vec<char> = text.chars().collect();
    let mut out: Vec<(String, f64, bool)> = vec![];
    let mut i = 0;
    while i < c.len() {
        if c[i] != '{' {
            i += 1;
            continue;
        }
        match ap_object(&c, i) {
            Some((end, raw)) => {
                let body: String = c[i..end].iter().collect();
                ap_add(&mut out, &raw, &body);
                i = end;
            }
            None => i += 1,
        }
    }
    out
}

/// /\{[^{}]*?"SSID"\s*:\s*"((?:[^"\\]|\\.)*)"[^{}]*\}/ ab c[at] = '{': Ende (nach '}') und der rohe Name
fn ap_object(c: &[char], at: usize) -> Option<(usize, String)> {
    let key: Vec<char> = "\"SSID\"".chars().collect();
    let mut k = at + 1;
    // der faule Anfang [^{}]*? endet an der ersten Stelle, ab der der Rest passt
    loop {
        if k > c.len() {
            return None;
        }
        if let Some(r) = ap_rest(c, k, &key) {
            return Some(r);
        }
        if k >= c.len() || c[k] == '{' || c[k] == '}' {
            return None;
        }
        k += 1;
    }
}

fn ap_rest(c: &[char], mut k: usize, key: &[char]) -> Option<(usize, String)> {
    if c.len() < k + key.len() || c[k..k + key.len()] != *key {
        return None;
    }
    k += key.len();
    while k < c.len() && js_ws(c[k]) {
        k += 1;
    }
    if c.get(k) != Some(&':') {
        return None;
    }
    k += 1;
    while k < c.len() && js_ws(c[k]) {
        k += 1;
    }
    if c.get(k) != Some(&'"') {
        return None;
    }
    k += 1;
    let start = k;
    loop {
        match c.get(k) {
            None => return None,
            Some('"') => break,
            Some('\\') => {
                // \\. – „.“ ist jedes Zeichen außer Zeilenende
                match c.get(k + 1) {
                    Some(&n) if !matches!(n, '\n' | '\r' | '\u{2028}' | '\u{2029}') => k += 2,
                    _ => return None,
                }
            }
            Some(_) => k += 1,
        }
    }
    let raw: String = c[start..k].iter().collect();
    k += 1;
    while k < c.len() && c[k] != '{' && c[k] != '}' {
        k += 1;
    }
    if c.get(k) == Some(&'}') {
        Some((k + 1, raw))
    } else {
        None
    }
}

/// steht bei body[s] das Muster /"NAME"\s*:\s*"?/ (Name bei /i ohne Groß/klein)? Dann der Anfang des Werts
fn value_at(body: &[char], s: usize, name: &str, nocase: bool) -> Option<usize> {
    let key: Vec<char> = format!("\"{name}\"").chars().collect();
    if body.len() < s + key.len()
        || !body[s..s + key.len()]
            .iter()
            .zip(&key)
            .all(|(a, b)| if nocase { a.eq_ignore_ascii_case(b) } else { a == b })
    {
        return None;
    }
    let mut k = s + key.len();
    while k < body.len() && js_ws(body[k]) {
        k += 1;
    }
    if body.get(k) != Some(&':') {
        return None;
    }
    k += 1;
    while k < body.len() && js_ws(body[k]) {
        k += 1;
    }
    if body.get(k) == Some(&'"') {
        k += 1;
    }
    Some(k)
}

fn ap_add(out: &mut Vec<(String, f64, bool)>, raw: &str, body: &str) {
    let ssid = serde_json::from_str::<String>(&format!("\"{raw}\"")).unwrap_or_else(|_| raw.to_string());
    if js_trim(&ssid).is_empty() {
        return;
    }
    let b: Vec<char> = body.chars().collect();
    // /"SIGNAL"\s*:\s*"?(-?\d+)/ – erste Stelle, an der das ganze Muster passt (ohne „"“ zu nehmen hilft nie)
    let signal = (0..b.len()).find_map(|s| {
        let k = value_at(&b, s, "SIGNAL", false)?;
        let neg = b.get(k) == Some(&'-');
        let d: String = b[k + neg as usize..].iter().take_while(|c| c.is_ascii_digit()).collect();
        let v: f64 = d.parse().ok()?;
        Some(if neg { -v } else { v })
    });
    let mut signal = signal.unwrap_or(0.0);
    if signal < 0.0 {
        signal = mx(0.0, mn(100.0, 2.0 * (signal + 100.0))); // dBm → %
    }
    // + 0.0: aus −0 wird 0 wie bei Math.max(0, −0)
    let signal = mx(0.0, mn(100.0, signal)) + 0.0;
    // /"IS_PROTECTED"\s*:\s*"?(true|false|1|0)/i
    let secure = (0..b.len())
        .find_map(|s| {
            let k = value_at(&b, s, "IS_PROTECTED", true)?;
            let rest: String = b[k..].iter().take(5).collect::<String>().to_ascii_lowercase();
            if rest.starts_with("true") || rest.starts_with('1') {
                Some(true)
            } else if rest.starts_with("false") || rest.starts_with('0') {
                Some(false)
            } else {
                None
            }
        })
        .unwrap_or(true);
    if let Some(old) = out.iter_mut().find(|o| o.0 == ssid) {
        if old.1 < signal {
            *old = (ssid, signal, secure);
        }
    } else {
        out.push((ssid, signal, secure));
    }
}

/// Befehl „wifi“: { op, … } – nie mit Werten in einer Fehlermeldung
pub fn run(a: &Value) -> Value {
    let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("");
    let opt = |k: &str| a.get(k).and_then(|v| v.as_str());
    match s("op") {
        "plan" => plan(
            s("fw"),
            s("mode") == "sta",
            s("ssid"),
            s("pw"),
            a.get("canWeb").and_then(|v| v.as_bool()).unwrap_or(false),
            opt("hal39"),
            a.get("mks").and_then(|v| v.as_bool()).unwrap_or(false),
            s("host"),
            opt("hal70"),
            opt("halHostKey").unwrap_or("$320"),
        )
        .json(),
        "analyze" => analyze(s("s")).json(),
        "fluidEncode" => json!(fluid_encode(s("s"))),
        "hostSlug" => json!(host_slug(s("s"))),
        "hostLine" => json!(host_line(s("fw"), s("host"), opt("halHostKey").unwrap_or("$320"))),
        "isDefaultHost" => json!(is_default_host(s("s"))),
        "apList" => {
            let text = a
                .get("lines")
                .and_then(|v| v.as_array())
                .map(|l| l.iter().map(|x| x.as_str().unwrap_or("")).collect::<Vec<_>>().join("\n"));
            json!(ap_list(&text.unwrap_or_default())
                .into_iter()
                .map(|(ssid, signal, secure)| json!({ "ssid": ssid, "signal": signal, "secure": secure }))
                .collect::<Vec<_>>())
        }
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_per_firmware() {
        let p = plan("fluidnc", true, "Haus Netz", "pa!ss?wörd", false, None, false, "", None, "$320");
        assert_eq!(
            p.lines,
            vec!["$Sta/SSID=Haus%20Netz", "$Sta/Password=pa%21ss%3Fw%C3%B6rd", "$WiFi/Mode=STA>AP"]
        );
        assert_eq!(p.notes, vec!["wifi.note.fluidEnc", "wifi.note.fluidFallback"]);
        let p = plan(
            "grblhal",
            true,
            "net",
            "pass!word",
            false,
            Some("1"),
            false,
            "laser",
            Some("6"),
            "$320",
        );
        assert_eq!(
            p.lines,
            vec!["$39=0", "$74=net", "$75=pass!word", "$320=laser", "$73=1", "$39=1", "$70=7"]
        );
        assert_eq!(p.restart, "$REBOOT");
        let p = plan("esp32", true, "net", "pass]word", true, None, false, "", None, "$320");
        assert_eq!(p.error, "wifi.err.bracket");
        let p = plan("esp32", true, "net", "passwörd", true, None, true, "", None, "$320");
        assert_eq!(
            p.lines,
            vec![
                "[ESP401]P=53 T=S V=net",
                "[ESP401]P=54 T=S V=passwörd",
                "[ESP110]STA",
                "[ESP401]P=50 T=B V=2"
            ]
        );
        assert!(p.switch_last);
        assert_eq!(
            plan("esp32", true, "net", "short", true, None, false, "", None, "$320").error,
            "wifi.err.pwLen"
        );
    }

    #[test]
    fn names_and_scan_list() {
        assert_eq!(host_slug("  Laser Garage!! Ü "), "laser-garage-ue");
        assert_eq!(host_slug("---"), "");
        assert!(is_default_host("MKS_DLC32") && is_default_host("esp32-abc_1") && is_default_host("mks"));
        assert!(!is_default_host("laser-garage") && !is_default_host("mks-x"));
        let l = ap_list(
            r#"{"AP_LIST":[{"SSID":"A","SIGNAL":"80","IS_PROTECTED":"0"},{"SSID":"B","SIGNAL":-60},{"SSID":"A","SIGNAL":"90"},{"SSID":" "}]}"#,
        );
        assert_eq!(l, vec![("A".to_string(), 90.0, true), ("B".to_string(), 80.0, true)]);
    }
}
