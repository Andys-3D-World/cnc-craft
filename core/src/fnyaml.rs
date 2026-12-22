//! FLUIDNC config.yaml: EINZELNE WERTE LESEN UND ÄNDERN, OHNE DEN REST ANZUFASSEN.
//!
//! Für die einfache Ansicht der $$-Seite (native/src/fncfgsimple.rs). FluidNC-Dateien sind einfaches Block-YAML:
//! `schlüssel: wert` und `abschnitt:` mit eingerückten Kindern, Kommentare mit `#`. Geändert wird immer nur der Wert in
//! seiner Zeile; Einrückung, Kommentare, Leerzeilen und unbekannte Einträge bleiben, wie sie sind. Fehlt ein Eintrag,
//! kommt er (mit fehlenden Abschnitten) ans Ende seines Abschnitts, eingerückt wie seine Nachbarn.
//! Schlüssel vergleicht FluidNC ohne Groß-/Kleinschreibung („Laser“ = „laser“) – hier auch.

/// Ein Eintrag der Datei
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Pfad in Kleinbuchstaben, mit `/` getrennt (`axes/x/steps_per_mm`)
    pub path: String,
    /// Schlüssel wie in der Datei
    pub key: String,
    /// Wert ohne Kommentar ("" bei Abschnitten)
    pub value: String,
    /// Zeile (ab 0)
    pub line: usize,
    pub indent: usize,
    /// Byte-Bereich des Werts in der Zeile (leer: Ende des Schlüssels + `:`)
    span: (usize, usize),
}

/// Schlüssel und Wert einer Zeile: (Einrückung, Schlüssel, Wert-Bereich)
fn split_line(l: &str) -> Option<(usize, &str, (usize, usize))> {
    let indent = l.len() - l.trim_start_matches(' ').len();
    let rest = &l[indent..];
    if rest.is_empty() || rest.starts_with('#') || rest.starts_with('-') {
        return None;
    }
    // Doppelpunkt, dem ein Leerzeichen oder das Zeilenende folgt
    let b = rest.as_bytes();
    let colon = (0..b.len()).find(|&i| b[i] == b':' && (i + 1 == b.len() || b[i + 1] == b' ' || b[i + 1] == b'\t'))?;
    let key = rest[..colon].trim_end();
    if key.is_empty() || key.contains('#') {
        return None;
    }
    let vstart = indent + colon + 1;
    let after = &l[vstart..];
    // Kommentar: `#` am Anfang des Werts oder nach Leerraum
    let ab = after.as_bytes();
    let hash = (0..ab.len()).find(|&i| ab[i] == b'#' && (i == 0 || ab[i - 1] == b' ' || ab[i - 1] == b'\t')).unwrap_or(ab.len());
    let raw = &after[..hash];
    let lead = raw.len() - raw.trim_start().len();
    let s = vstart + lead;
    let e = (vstart + raw.trim_end().len()).max(s);
    Some((indent, key, (s, e)))
}

/// Alle Einträge in Reihenfolge der Datei
pub fn parse(text: &str) -> Vec<Node> {
    let mut out = vec![];
    // offene Abschnitte: (Einrückung, Pfad)
    let mut stack: Vec<(usize, String)> = vec![];
    for (i, l) in text.split('\n').enumerate() {
        let l = l.trim_end_matches('\r');
        let Some((indent, key, span)) = split_line(l) else { continue };
        while stack.last().is_some_and(|(ind, _)| *ind >= indent) {
            stack.pop();
        }
        let k = key.to_ascii_lowercase();
        let path = match stack.last() {
            Some((_, p)) => format!("{p}/{k}"),
            None => k,
        };
        let value = l[span.0..span.1].to_string();
        stack.push((indent, path.clone()));
        out.push(Node { path, key: key.to_string(), value, line: i, indent, span });
    }
    out
}

fn norm(path: &str) -> String {
    path.trim_matches('/').to_ascii_lowercase()
}

/// Wert eines Eintrags (ohne Anführungszeichen); None = gibt es nicht
pub fn get(text: &str, path: &str) -> Option<String> {
    let p = norm(path);
    parse(text).into_iter().find(|n| n.path == p).map(|n| unquote(&n.value))
}

/// gibt es den Eintrag (auch als Abschnitt)?
pub fn has(text: &str, path: &str) -> bool {
    let p = norm(path);
    parse(text).iter().any(|n| n.path == p)
}

/// Schlüssel der direkten Kinder (wie in der Datei geschrieben, in ihrer Reihenfolge)
pub fn children(text: &str, path: &str) -> Vec<String> {
    let p = norm(path);
    let pre = if p.is_empty() { String::new() } else { format!("{p}/") };
    parse(text)
        .into_iter()
        .filter(|n| n.path.strip_prefix(&pre).is_some_and(|r| !r.is_empty() && !r.contains('/')) && (!p.is_empty() || !n.path.contains('/')))
        .map(|n| n.key)
        .collect()
}

fn unquote(v: &str) -> String {
    let t = v.trim();
    for q in ['"', '\''] {
        if t.len() >= 2 && t.starts_with(q) && t.ends_with(q) {
            return t[1..t.len() - 1].to_string();
        }
    }
    t.to_string()
}

/// Wert so, dass er in eine Zeile passt (keine Zeilenumbrüche, kein Kommentarzeichen als Anfang)
fn clean(v: &str) -> String {
    // `#` braucht kein FluidNC-Wert; in der Zeile machte es den Rest zum Kommentar
    let v: String = v.chars().filter(|c| !matches!(c, '\n' | '\r' | '#')).collect();
    let v = v.trim().to_string();
    let special = v.starts_with(['\'', '"', '[', '{', '&', '*', '!', '|', '>', '%', '@', '`']);
    if special {
        format!("\"{}\"", v.replace('"', ""))
    } else {
        v
    }
}

/// Wert setzen. Der Rest der Datei bleibt Zeichen für Zeichen gleich
pub fn set(text: &str, path: &str, value: &str) -> String {
    let p = norm(path);
    let value = clean(value);
    let nodes = parse(text);
    let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
    if let Some(n) = nodes.iter().find(|n| n.path == p) {
        // Abschnitt mit Kindern: der hat keinen eigenen Wert
        let pre = format!("{p}/");
        if nodes.iter().any(|m| m.path.starts_with(&pre)) {
            return text.to_string();
        }
        if n.value == value {
            return text.to_string();
        }
        let l = &lines[n.line];
        let cr = l.ends_with('\r');
        let body = l.trim_end_matches('\r');
        let (s, e) = n.span;
        let new = if s == e && body[..s].ends_with(':') {
            format!("{} {value}{}", &body[..s], &body[e..])
        } else {
            format!("{}{value}{}", &body[..s], &body[e..])
        };
        lines[n.line] = if cr { format!("{new}\r") } else { new };
        return lines.join("\n");
    }
    // fehlt: beim tiefsten vorhandenen Abschnitt einfügen
    let segs: Vec<&str> = p.split('/').collect();
    let mut have = 0;
    for k in 1..segs.len() {
        if nodes.iter().any(|n| n.path == segs[..k].join("/")) {
            have = k;
        } else {
            break;
        }
    }
    let (at, base_indent) = if have == 0 {
        // ans Ende der Datei
        let last = lines.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |i| i + 1);
        (last, 0)
    } else {
        let parent = segs[..have].join("/");
        let pn = nodes.iter().find(|n| n.path == parent).expect("parent");
        let pre = format!("{parent}/");
        let kids: Vec<&Node> = nodes.iter().filter(|n| n.path.starts_with(&pre)).collect();
        let child_indent = kids.iter().filter(|n| !n.path[pre.len()..].contains('/')).map(|n| n.indent).next().unwrap_or(pn.indent + 2);
        let last = kids.iter().map(|n| n.line).max().unwrap_or(pn.line);
        (last + 1, child_indent)
    };
    let step = 2;
    let mut add = vec![];
    for (j, seg) in segs[have..].iter().enumerate() {
        let ind = " ".repeat(base_indent + j * step);
        if have + j + 1 == segs.len() {
            add.push(format!("{ind}{seg}: {value}"));
        } else {
            add.push(format!("{ind}{seg}:"));
        }
    }
    let cr = lines.first().is_some_and(|l| l.ends_with('\r'));
    for (j, a) in add.into_iter().enumerate() {
        lines.insert(at + j, if cr { format!("{a}\r") } else { a });
    }
    let mut out = lines.join("\n");
    if !out.ends_with('\n') && text.ends_with('\n') {
        out.push('\n');
    }
    out
}

// ------------------------------------------------------------------ Achse als zweiter Motor

/// letzte Zeile eines Eintrags samt seiner Kinder
fn block_end(nodes: &[Node], n: &Node) -> usize {
    let pre = format!("{}/", n.path);
    nodes.iter().filter(|m| m.path.starts_with(&pre)).map(|m| m.line).max().unwrap_or(n.line)
}

/// Motoren einer Achse (`motor0`, `motor1` …)
fn motors_of(nodes: &[Node], axis: &str) -> Vec<Node> {
    let pre = format!("axes/{axis}/");
    nodes.iter().filter(|n| n.path.strip_prefix(&pre).is_some_and(|r| r.starts_with("motor") && !r.contains('/'))).cloned().collect()
}

/// Kann Achse `from` (z. B. a) zweiter Motor von `to` (z. B. y) werden? `from` hat genau einen Motor, `to` genau einen
pub fn can_be_motor_of(text: &str, from: &str, to: &str) -> bool {
    let (f, t) = (from.to_ascii_lowercase(), to.to_ascii_lowercase());
    if f == t {
        return false;
    }
    let nodes = parse(text);
    let one = |ax: &str| {
        let m = motors_of(&nodes, ax);
        m.len() == 1 && m[0].path.ends_with("/motor0")
    };
    one(&f) && one(&t)
}

/// Achse `from` auflösen und ihren Motor (mit Treiber und Endschaltern) als `motor1` unter Achse `to` einsetzen –
/// z. B. A wird Y2. Der Abschnitt der alten Achse fällt weg, sonst steuerte FluidNC dieselben Anschlüsse zweimal.
/// Alles andere bleibt Zeichen für Zeichen. None = geht nicht (siehe can_be_motor_of)
pub fn axis_to_motor(text: &str, from: &str, to: &str) -> Option<String> {
    if !can_be_motor_of(text, from, to) {
        return None;
    }
    let (f, t) = (from.to_ascii_lowercase(), to.to_ascii_lowercase());
    let nodes = parse(text);
    let fa = nodes.iter().find(|n| n.path == format!("axes/{f}"))?;
    let fm = motors_of(&nodes, &f).remove(0);
    let tm = motors_of(&nodes, &t).remove(0);
    let lines: Vec<&str> = text.split('\n').collect();
    // Motor-Block neu einrücken und umbenennen
    let (ms, me) = (fm.line, block_end(&nodes, &fm));
    let mut moved: Vec<String> = vec![];
    for (j, l) in lines[ms..=me].iter().enumerate() {
        let ind = l.len() - l.trim_start_matches(' ').len();
        if l.trim().is_empty() {
            moved.push(l.to_string());
            continue;
        }
        let ni = (ind + tm.indent).saturating_sub(fm.indent);
        let mut nl = format!("{}{}", " ".repeat(ni), &l[ind..]);
        if j == 0 {
            nl = format!("{}motor1{}", " ".repeat(ni), &l[ind + fm.key.len()..]);
        }
        moved.push(nl);
    }
    let at = block_end(&nodes, &tm) + 1;
    let (as_, ae) = (fa.line, block_end(&nodes, fa));
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    // erst den hinteren Teil ändern, damit die vorderen Zeilennummern gelten
    if at > ae {
        out.splice(at..at, moved);
        out.drain(as_..=ae);
    } else {
        out.drain(as_..=ae);
        out.splice(at..at, moved);
    }
    Some(out.join("\n"))
}

// ------------------------------------------------------------------ Anschlüsse (Pins)

/// Ein Anschluss wie `gpio.36:low:pu`
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pin {
    /// `gpio.36`, `i2so.1`, `NO_PIN`
    pub base: String,
    /// umgekehrt (`:low`)
    pub low: bool,
    /// Pull-up (`:pu`)
    pub pu: bool,
    /// Pull-down (`:pd`)
    pub pd: bool,
    /// andere Zusätze, unverändert behalten
    pub other: Vec<String>,
}

impl Pin {
    pub fn parse(v: &str) -> Pin {
        let mut it = v.trim().split(':');
        let mut p = Pin { base: it.next().unwrap_or("").trim().to_string(), ..Default::default() };
        for a in it {
            match a.trim().to_ascii_lowercase().as_str() {
                "low" => p.low = true,
                "high" => {}
                "pu" => p.pu = true,
                "pd" => p.pd = true,
                "" => {}
                _ => p.other.push(a.trim().to_string()),
            }
        }
        p
    }
    /// kein Anschluss
    pub fn none(&self) -> bool {
        self.base.is_empty() || self.base.eq_ignore_ascii_case("no_pin")
    }
    pub fn text(&self) -> String {
        if self.none() {
            return "NO_PIN".into();
        }
        let mut s = self.base.clone();
        if self.low {
            s.push_str(":low");
        }
        if self.pu {
            s.push_str(":pu");
        }
        if self.pd {
            s.push_str(":pd");
        }
        for o in &self.other {
            s.push(':');
            s.push_str(o);
        }
        s
    }
    /// Pull-up/-down gibt es nur an echten Eingängen des Chips (gpio), nicht an Schieberegistern (i2so)
    pub fn can_pull(&self) -> bool {
        self.base.to_ascii_lowercase().starts_with("gpio.")
    }
}

/// Bekannte Anschlussnamen von FluidNC prüfen (gpio.N, i2so.N, NO_PIN, uart-Erweiterungen)
pub fn pin_ok(base: &str) -> bool {
    let b = base.trim().to_ascii_lowercase();
    if b == "no_pin" {
        return true;
    }
    let Some((kind, n)) = b.split_once('.') else { return false };
    !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && ["gpio", "i2so", "uart_channel1", "uart_channel2", "uart_channel3", "pinext0", "pinext1"].contains(&kind)
}

/// Zahl, wie FluidNC sie liest
pub fn num_ok(v: &str) -> bool {
    v.trim().parse::<f64>().is_ok_and(f64::is_finite)
}

/// Motor-Treiber unter `axes/x/motor0`: der Abschnitt, der `direction_pin` hat (standard_stepper, stepstick, tmc_2209 …)
pub fn driver_of(text: &str, motor: &str) -> Option<String> {
    let m = norm(motor);
    children(text, &m).into_iter().find(|k| has(text, &format!("{m}/{}/direction_pin", k.to_ascii_lowercase()))).map(|k| format!("{m}/{}", k.to_ascii_lowercase()))
}

/// Spindel- und Laser-Abschnitte, die FluidNC kennt (Namen wie in FluidNC/src/Spindles, Stand v4.0.3, dazu ältere)
pub const SPINDLES: [&str; 24] = [
    "pwm", "laser", "10v", "relay", "besc", "dac", "hbridge", "modbusvfd", "huanyang", "h2a", "h100", "yl620", "nowforever", "siemens_v20",
    "danfoss", "dummy", "onoff", "siemensv20", "danfossvlt2800", "deltams300", "folinnbd600", "mollomg70", "plasmaspindle", "nospindle",
];

/// vorhandene Spindel-Abschnitte (Schlüssel wie in der Datei)
pub fn spindles(text: &str) -> Vec<String> {
    children(text, "").into_iter().filter(|k| SPINDLES.contains(&k.to_ascii_lowercase().as_str())).collect()
}

// ------------------------------------------------------------------ Was ist nach dem Einschalten aktiv?

/// Werkzeugnummer eines Spindel-Abschnitts (fehlt sie, gilt bei FluidNC 0)
fn tool_num(text: &str, key: &str) -> u32 {
    get(text, &format!("{key}/tool_num")).and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

/// Spindel bzw. Laser, den FluidNC nach dem Einschalten benutzt: die kleinste Werkzeugnummer (FluidNC macht 0 daraus).
/// None = keiner da oder mehrere mit derselben Nummer (welche dann gewinnt, ist nicht festgelegt)
pub fn active_spindle(text: &str) -> Option<String> {
    let all: Vec<(u32, String)> = spindles(text).into_iter().map(|k| (tool_num(text, &k), k)).collect();
    let low = all.iter().map(|a| a.0).min()?;
    let mut hit = all.into_iter().filter(|a| a.0 == low);
    let first = hit.next()?;
    hit.next().is_none().then_some(first.1)
}

/// `key` nach dem Einschalten aktiv machen: er bekommt Werkzeugnummer 0, jeder andere eine eigene. Wer schon eine
/// eigene Nummer hat, behält sie; wer 0 oder eine doppelte hatte, bekommt die alte Nummer von `key` oder die nächste freie.
/// None = den Abschnitt gibt es nicht
pub fn activate(text: &str, key: &str) -> Option<String> {
    let all = spindles(text);
    let me = all.iter().find(|k| k.eq_ignore_ascii_case(key))?.clone();
    let mine = tool_num(text, &me);
    let mut used = vec![0];
    let mut need = vec![];
    for k in all.iter().filter(|k| **k != me) {
        let n = tool_num(text, k);
        if used.contains(&n) {
            need.push(k);
        } else {
            used.push(n);
        }
    }
    let mut out = set(text, &format!("{me}/tool_num"), "0");
    for k in need {
        let n = if used.contains(&mine) { (1..).find(|n| !used.contains(n))? } else { mine };
        used.push(n);
        out = set(&out, &format!("{k}/tool_num"), &n.to_string());
    }
    Some(out)
}

/// Ist der Abschnitt ein Laser? Nur für ihn meldet FluidNC $32=1
pub fn is_laser(key: &str) -> bool {
    key.eq_ignore_ascii_case("laser")
}

/// Einträge einer speed_map: (S, Prozent wie geschrieben)
fn map_entries(map: &str) -> Option<Vec<(f64, String)>> {
    let v: Option<Vec<_>> = map
        .split_whitespace()
        .map(|e| {
            let (s, p) = e.split_once('=')?;
            p.trim_end_matches('%').parse::<f64>().ok()?;
            Some((s.parse::<f64>().ok().filter(|s| s.is_finite() && *s >= 0.0)?, p.to_string()))
        })
        .collect();
    v.filter(|v| !v.is_empty())
}

/// höchster S-Wert des Lasers, wie FluidNC ihn als $30 meldet (ohne speed_map: 255). None = nicht lesbar
pub fn laser_top(text: &str, key: &str) -> Option<f64> {
    match get(text, &format!("{key}/speed_map")).filter(|m| !m.is_empty()) {
        Some(m) => map_entries(&m)?.iter().map(|e| e.0).reduce(f64::max).filter(|t| *t > 0.0),
        None => Some(255.0),
    }
}

/// speed_map des Lasers so umrechnen, dass der höchste S-Wert `s_max` ist. Die Prozentwerte bleiben, wie sie sind –
/// eine Begrenzung (z. B. höchstens 60 %) bleibt also erhalten. None = nicht lesbar oder kein brauchbarer Wert
pub fn fit_laser(text: &str, key: &str, s_max: f64) -> Option<String> {
    let want = s_max.round();
    if !(want.is_finite() && want >= 1.0) || !has(text, key) {
        return None;
    }
    let top = laser_top(text, key)?;
    let path = format!("{key}/speed_map");
    let map = match get(text, &path).filter(|m| !m.is_empty()) {
        Some(m) => map_entries(&m)?.iter().map(|(s, p)| format!("{}={p}", (s * want / top).round())).collect::<Vec<_>>().join(" "),
        None => format!("0=0.000% {want}=100.000%"),
    };
    Some(set(text, &path, &map))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "board: PiBot V588\nname:  PiBot V588 IO Test YAML\n# comment\n\ni2c0:\n   scl_pin: gpio.13\nprobe:\n  pin: gpio.47:low   # touch plate\n  check_mode_start: true\naxes:\n  shared_stepper_disable_pin: NO_PIN\n  x:\n    steps_per_mm: 800.000\n    homing:\n      cycle: 2\n    motor0:\n      limit_neg_pin: gpio.42:low\n      standard_stepper:\n        step_pin: I2SO.2\n        direction_pin: I2SO.1\n  y:\n    steps_per_mm: 800.000\nLaser:\n  pwm_hz: 5000\n  speed_map: 0=0.000% 255=100.000%\n";

    const TWO: &str = "axes:\n  x:\n    motor0:\n      limit_neg_pin: gpio.42:low\n  y:\n    steps_per_mm: 80\n    motor0:\n      limit_neg_pin: gpio.41:low\n      tmc_2209:\n        direction_pin: I2SO.4\n  z:\n    motor0:\n      limit_neg_pin: gpio.40\n  # A axis\n  a:\n    steps_per_mm: 80\n    motor0:\n      limit_neg_pin: gpio.37:low\n      standard_stepper:\n        step_pin: I2SO.13\n        direction_pin: I2SO.12\nprobe:\n  pin: gpio.47\n";

    #[test]
    fn axis_a_becomes_second_y_motor() {
        assert!(can_be_motor_of(TWO, "a", "Y"));
        assert!(!can_be_motor_of(TWO, "a", "a"));
        let out = axis_to_motor(TWO, "a", "y").unwrap();
        assert!(!has(&out, "axes/a"));
        assert_eq!(get(&out, "axes/y/motor1/limit_neg_pin").as_deref(), Some("gpio.37:low"));
        assert_eq!(get(&out, "axes/y/motor1/standard_stepper/step_pin").as_deref(), Some("I2SO.13"));
        assert_eq!(get(&out, "axes/y/motor0/tmc_2209/direction_pin").as_deref(), Some("I2SO.4"));
        assert_eq!(get(&out, "axes/z/motor0/limit_neg_pin").as_deref(), Some("gpio.40"));
        assert_eq!(get(&out, "probe/pin").as_deref(), Some("gpio.47"));
        assert!(out.contains("      tmc_2209:\n        direction_pin: I2SO.4\n    motor1:\n      limit_neg_pin: gpio.37:low\n"), "{out}");
        assert!(out.contains("# A axis"), "comments stay");
        // now Y has two motors: no second move
        assert!(!can_be_motor_of(&out, "z", "y"));
        assert!(axis_to_motor(&out, "z", "y").is_none());
    }

    #[test]
    fn axis_before_target_and_other_indent() {
        // moving X (above) into Z, and a target with 3-space steps
        let t = "axes:\n   x:\n      motor0:\n         pulloff_mm: 1\n   z:\n      motor0:\n         pulloff_mm: 2\n";
        let out = axis_to_motor(t, "x", "z").unwrap();
        assert_eq!(out, "axes:\n   z:\n      motor0:\n         pulloff_mm: 2\n      motor1:\n         pulloff_mm: 1\n");
        // CRLF stays
        let crlf = t.replace('\n', "\r\n");
        let o2 = axis_to_motor(&crlf, "x", "z").unwrap();
        assert_eq!(o2, out.replace('\n', "\r\n"));
    }

    #[test]
    fn reads_values_paths_and_children() {
        assert_eq!(get(CFG, "name").as_deref(), Some("PiBot V588 IO Test YAML"));
        assert_eq!(get(CFG, "probe/pin").as_deref(), Some("gpio.47:low"));
        assert_eq!(get(CFG, "i2c0/scl_pin").as_deref(), Some("gpio.13"), "3-space indent");
        assert_eq!(get(CFG, "axes/x/homing/cycle").as_deref(), Some("2"));
        assert_eq!(get(CFG, "laser/speed_map").as_deref(), Some("0=0.000% 255=100.000%"), "keys ignore case");
        assert_eq!(get(CFG, "axes/x").as_deref(), Some(""));
        assert_eq!(get(CFG, "axes/z/steps_per_mm"), None);
        assert_eq!(children(CFG, "axes"), ["shared_stepper_disable_pin", "x", "y"]);
        assert_eq!(children(CFG, "")[..3], ["board", "name", "i2c0"]);
        assert_eq!(driver_of(CFG, "axes/x/motor0").as_deref(), Some("axes/x/motor0/standard_stepper"));
        assert_eq!(spindles(CFG), ["Laser"]);
    }

    #[test]
    fn changes_only_the_value() {
        let t = set(CFG, "probe/pin", "gpio.47");
        assert!(t.contains("  pin: gpio.47   # touch plate\n"), "comment kept");
        assert_eq!(t.lines().count(), CFG.lines().count());
        let t = set(CFG, "axes/y/steps_per_mm", "1600");
        assert!(t.contains("  y:\n    steps_per_mm: 1600\n"));
        // everything else is byte for byte the same
        assert_eq!(t.replace("    steps_per_mm: 1600\nLaser", "    steps_per_mm: 800.000\nLaser"), CFG);
        // a section with children keeps its children
        assert_eq!(set(CFG, "axes/x", "1"), CFG);
        // CRLF files stay CRLF
        let crlf = CFG.replace('\n', "\r\n");
        assert_eq!(set(&crlf, "board", "X"), crlf.replacen("board: PiBot V588\r\n", "board: X\r\n", 1));
    }

    #[test]
    fn adds_missing_entries_next_to_their_siblings() {
        let t = set(CFG, "axes/x/homing/positive_direction", "true");
        assert!(t.contains("    homing:\n      cycle: 2\n      positive_direction: true\n    motor0:"));
        let t = set(CFG, "axes/y/homing/cycle", "1");
        assert!(t.contains("  y:\n    steps_per_mm: 800.000\n    homing:\n      cycle: 1\nLaser:"));
        let t = set(CFG, "start/must_home", "false");
        assert!(t.ends_with("  speed_map: 0=0.000% 255=100.000%\nstart:\n  must_home: false\n"));
        let t = set(CFG, "i2c0/sda_pin", "gpio.14");
        assert!(t.contains("i2c0:\n   scl_pin: gpio.13\n   sda_pin: gpio.14\nprobe:"), "uses the siblings' indent");
        assert_eq!(get(&t, "i2c0/sda_pin").as_deref(), Some("gpio.14"));
    }

    #[test]
    fn values_stay_on_their_line() {
        let t = set(CFG, "name", "My # machine\nboard: evil");
        assert_eq!(get(&t, "name").as_deref(), Some("My  machineboard: evil"));
        assert_eq!(get(&t, "board").as_deref(), Some("PiBot V588"));
        assert_eq!(t.lines().count(), CFG.lines().count());
    }

    /// By hand with a real file: `CNC_FNYAML_FILE=config.yaml cargo test fnyaml -- --ignored`.
    /// Setting every value to itself changes nothing
    #[test]
    #[ignore]
    fn real_file_round_trip() {
        let Ok(f) = std::env::var("CNC_FNYAML_FILE") else { return };
        let t = std::fs::read_to_string(f).unwrap();
        let nodes = parse(&t);
        assert!(nodes.len() > 10);
        for n in &nodes {
            assert_eq!(set(&t, &n.path, &n.value), t, "{}", n.path);
        }
    }

    #[test]
    fn pins() {
        let p = Pin::parse("gpio.38:low:pu");
        assert_eq!((p.base.as_str(), p.low, p.pu, p.pd), ("gpio.38", true, true, false));
        assert_eq!(Pin { low: false, ..p.clone() }.text(), "gpio.38:pu");
        assert_eq!(Pin::parse("I2SO.1").text(), "I2SO.1");
        assert_eq!(Pin::parse("I2SO.1:low").text(), "I2SO.1:low");
        assert!(Pin::parse("NO_PIN").none());
        assert_eq!(Pin::parse("gpio.4:low:od").text(), "gpio.4:low:od");
        assert!(!Pin::parse("i2so.3").can_pull());
        assert!(pin_ok("gpio.36") && pin_ok("I2SO.12") && pin_ok("NO_PIN"));
        assert!(!pin_ok("gpio") && !pin_ok("gpio.3a") && !pin_ok("pin 3"));
        assert!(num_ok("800.000") && num_ok("-5") && !num_ok("8o0") && !num_ok(""));
    }

    #[test]
    fn works_on_the_real_pibot_file_shape() {
        // shape of the PiBot V5.88 file read on 20.12.2026 (cut down): every axis a–c, spindles at top level
        let mut t = String::from("board: PiBot V588\naxes:\n");
        for a in ["x", "y", "z", "a", "b", "c"] {
            t.push_str(&format!("  {a}:\n    steps_per_mm: 800.000\n    motor0:\n      limit_neg_pin: gpio.37:low\n      standard_stepper:\n        direction_pin: I2SO.12\n"));
        }
        t.push_str("pwm:\n  pwm_hz: 5000\nLaser:\n  tool_num: 1\n10V:\n  spinup_ms: 0\nModbusVFD:\n  spinup_ms: 6000\nuart1:\n  baud: 9600\n");
        assert_eq!(children(&t, "axes").len(), 6);
        assert_eq!(spindles(&t), ["pwm", "Laser", "10V", "ModbusVFD"]);
        let t2 = set(&t, "axes/c/motor0/standard_stepper/direction_pin", "I2SO.12:low");
        assert_eq!(get(&t2, "axes/c/motor0/standard_stepper/direction_pin").as_deref(), Some("I2SO.12:low"));
        assert_eq!(get(&t2, "axes/b/motor0/standard_stepper/direction_pin").as_deref(), Some("I2SO.12"));
    }

    /// like Andreas' PiBot V588: four outputs, PWM active, the laser is tool 1 with 255 = 100 %
    const FOUR: &str = "name: t\npwm:\n  tool_num: 0   # router\n  speed_map: 0=0.000% 10000=100.000%\nLaser:\n  tool_num: 1\n  speed_map: 0=0.000% 255=100.000%\n10V:\n  tool_num: 2\nModbusVFD:\n  tool_num: 3\n";

    #[test]
    fn laser_becomes_active_and_the_numbers_swap() {
        assert_eq!(active_spindle(FOUR).as_deref(), Some("pwm"));
        let t = activate(FOUR, "laser").unwrap();
        assert_eq!(t, FOUR.replace("tool_num: 1", "tool_num: X").replace("tool_num: 0 ", "tool_num: 1 ").replace("tool_num: X", "tool_num: 0"));
        assert_eq!(active_spindle(&t).as_deref(), Some("Laser"));
        // and back again: the same file as before
        assert_eq!(activate(&t, "pwm").unwrap(), FOUR);
        assert_eq!(activate(FOUR, "pwm").unwrap(), FOUR, "already active: nothing changes");
        assert_eq!(activate(FOUR, "huanyang"), None);
        assert_eq!(activate("name: x\n", "laser"), None);
    }

    #[test]
    fn missing_and_double_numbers_become_unique() {
        // no numbers at all: FluidNC counts them all as 0, so nobody can tell which one wins
        let t = "pwm:\n  pwm_hz: 5000\nLaser:\n  pwm_hz: 5000\nPlasmaSpindle:\n  output_pin: gpio.4\n10V:\n  tool_num: 2\n";
        assert_eq!(active_spindle(t), None);
        let a = activate(t, "Laser").unwrap();
        assert_eq!(active_spindle(&a).as_deref(), Some("Laser"));
        let nums: Vec<u32> = spindles(&a).iter().map(|k| tool_num(&a, k)).collect();
        assert_eq!(nums, [1, 0, 3, 2]);
        // two others share a number: only the second one moves
        let d = activate("pwm:\n  tool_num: 5\nrelay:\n  tool_num: 5\nlaser:\n  tool_num: 7\n", "laser").unwrap();
        assert_eq!(d, "pwm:\n  tool_num: 5\nrelay:\n  tool_num: 7\nlaser:\n  tool_num: 0\n");
        // the smallest number is active even without a 0
        assert_eq!(active_spindle("pwm:\n  tool_num: 5\nlaser:\n  tool_num: 7\n").as_deref(), Some("pwm"));
    }

    #[test]
    fn laser_map_fits_the_s_value_and_keeps_a_power_limit() {
        assert_eq!(laser_top(FOUR, "laser"), Some(255.0));
        let t = fit_laser(FOUR, "laser", 1000.0).unwrap();
        assert_eq!(get(&t, "laser/speed_map").as_deref(), Some("0=0.000% 1000=100.000%"));
        assert_eq!(get(&t, "pwm/speed_map").as_deref(), Some("0=0.000% 10000=100.000%"), "only the laser");
        // a limit of 60 % and a point in between stay
        let l = "laser:\n  speed_map: 0=0% 50=10.5% 200=60%\n";
        assert_eq!(get(&fit_laser(l, "laser", 1000.0).unwrap(), "laser/speed_map").as_deref(), Some("0=0% 250=10.5% 1000=60%"));
        // without an entry FluidNC uses 255
        let n = "laser:\n  pwm_hz: 5000\n";
        assert_eq!(laser_top(n, "laser"), Some(255.0));
        assert_eq!(get(&fit_laser(n, "laser", 1000.0).unwrap(), "laser/speed_map").as_deref(), Some("0=0.000% 1000=100.000%"));
        // not readable or useless: hands off
        for bad in ["laser:\n  speed_map: abc\n", "laser:\n  speed_map: 0=0%\n", "laser:\n  speed_map: 0=0% 255\n"] {
            assert_eq!(fit_laser(bad, "laser", 1000.0), None, "{bad}");
        }
        assert_eq!(fit_laser(FOUR, "laser", 0.0), None);
        assert_eq!(fit_laser(FOUR, "laser", f64::NAN), None);
        assert_eq!(fit_laser("name: x\n", "laser", 1000.0), None);
    }
}
