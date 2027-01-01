//! „ZUR MASCHINE“ UND „START“ IM PROBESTÜCK – alle Entscheidungen ohne Fenster, damit sie prüfbar sind (wie
//! `stop_plan_for` in mach.rs). Das Fenster (runui.rs) zeigt nur die Checkliste und schreibt die Zeilen in die Konsole.
//!
//! Laden wie die App (`build_job` in src-ui/jobflow.rs, `jr_load_text` in src-ui/jobrun.rs): Prüfung des G-Codes
//! (gcodelint.rs, Meldung job.lintWarn), Umrichter über M8 (spindlestart.rs), nur Zeilen mit Befehl (src/jobLines.ts).
//! Anders als die App wandelt das Probestück Bohrzyklen schon beim Laden um (cycles.rs); geht das nicht, ist nichts
//! geladen. Laden schickt NIE etwas an die Maschine.
//!
//! Start in der Reihenfolge von `start` in src-ui/jobrun.rs, ohne Höhenkarte und Magazin.
//! Marlin, Ruida, K40 (protocol ≠ "grbl", B5): wie die App ohne `$$`, ohne Koordinatensystem-Abgleich, ohne
//! Laser-Modus-Regel und ohne Maschinengrenzen (limitsAllowStart gibt dort true; Ruida/K40 lehnen einen Job außerhalb
//! des Betts selbst ab, „outside“); vor dem Senden bekommen Ruida/K40 Bett, Nullpunkt und S-Max (syncRuidaOptions).
//! Ablauf für GRBL:
//!  1. Job läuft schon → stream.alreadyRunning
//!  2. nichts geladen → stream.noGcode
//!  3. Zeichnung seit dem Laden geändert → job.staleText (okToStart der App; hier ohne „alte Fassung starten“)
//!  4. nicht verbunden → conn.connectFirst (die App liefe dann als Vorführung; das Probestück nicht)
//!  5. GRBL-Verbindung, aber keine GRBL-Familie → nat.run.grblOnly
//!  6. Alarm → m.unlockFirst
//!  7. nicht im Stillstand → nat.run.notIdle (nur im Probestück: so sind die Einstellungen immer frisch gelesen)
//!     – hier wird `$$` geschickt; weiter geht es in späteren Bildern, sobald das „ok“ da ist (höchstens READ_WAIT) –
//!  7b. Koordinatensystem frisch lesen ($G) und die Wahl des Nutzers wieder einstellen (ensureWcsForJob, wcssync.rs):
//!      gewählt, aber nicht sicher eingestellt → wcs.notSure; anderes als G54 → Hinweis wcs.jobIn (eigener Faden,
//!      wcs_sync in probeio.rs)
//!  8. Laser-Modus ($32=1) an Fräse/Drehbank mit M3/M4 → stream.laserModeMill
//!  8b. Laser-Job an FluidNC: kein Laser aktiv ($32=0) → stream.fncNoLaser; S bei 100 % passt nicht ($30) →
//!      stream.fncSMax / stream.fncSHigh (fluid_laser)
//!  9. A-Achse an einer Steuerung ohne A (Ruida/K40/Marlin; bei GRBL nie) → rot.aBlocked
//! 10. Werkzeugwechsel (M6, M0/M1): der Job hält dort an, tcio.rs/tctab.rs führen durch den Wechsel (wie die App).
//!     Werkzeugmagazin (Reihe, M6 im Job): jedes Werkzeug braucht einen Platz und die Reihe muss fahren dürfen
//!     (grblHAL/FluidNC, referenziert, mm, Sensor, Spindel-Inhalt bekannt) → mag.missing / mag.why.* (tcmag.rs)
//! 11. Maschinengrenzen (softlimits.rs, Eingaben wie src-ui/startchkw.rs): drüber → ⛔ lim.blocked, kein „Trotzdem
//!     starten“; nicht prüfbar → ⚠-Hinweise, Start erlaubt
//! 12. Start-Checkliste (wie src-ui/startlist.rs; Einstellung cnc_craft_start_checklist = "0" → aus)
//! 13. kurz vor dem Senden alles noch einmal, dazu: kein Stopp seit dem Klick, derselbe Job → `Link::start_job`
//! Nichts davon ist an einer echten Maschine ausprobiert.
use crate::gcodelint;
use crate::grbl;
use crate::importdxf::parse_float;
use crate::jsmath::to_fixed;
use crate::mach::Link;
use crate::project::Project;
use crate::softlimits::{self, LimitEnv, LimitOver, ScanStart};
use crate::spindlestart;
use crate::texts::Texts;
use crate::cycles;
use crate::jobresume;
use serde_json::{json, Value};
use std::sync::Arc;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// so lange wartet der Start auf die Antwort auf `$$`; danach gelten fehlende Werte als unbekannt
pub const READ_WAIT: Duration = Duration::from_secs(3);
/// Einstellung der App: "0" = Start-Checkliste aus (src-ui/startlist.rs)
pub const CHECKLIST_KEY: &str = "cnc_craft_start_checklist";

/// Was eine Entscheidung ergibt
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Go,
    /// darf weiter, diese Hinweise vorher in die Konsole
    Warn(Vec<String>),
    /// darf nicht starten: diese Zeilen in die Konsole (die letzte sagt, warum)
    Refuse(Vec<String>),
    /// verlässt die Maschinengrenzen: startet nur nach der ausdrücklichen Antwort „Trotzdem starten“
    Over {
        /// Zeilen für die Konsole
        said: Vec<String>,
        /// was wie weit hinausgeht (für die Frage)
        list: Vec<String>,
    },
}

// ------------------------------------------------------------------ Laden

/// Bleibt ohne Kommentare etwas zum Senden übrig? (hasCommand in src/jobLines.ts)
pub fn has_command(line: &str) -> bool {
    let l = line.trim();
    if l.is_empty() || l.starts_with('%') || l.starts_with(';') {
        return false;
    }
    if !l.starts_with('(') {
        return true;
    }
    // /\([^)]*(?:\)|$)/g weg: eine nicht geschlossene Klammer nimmt den Rest der Zeile mit
    let mut rest = String::new();
    let mut inside = false;
    for c in l.chars() {
        match c {
            ')' if inside => inside = false,
            _ if inside => {}
            '(' => inside = true,
            c => rest.push(c),
        }
    }
    let rest = rest.split(';').next().unwrap_or("");
    !rest.replace('%', "").trim().is_empty()
}

/// Zeilen des Jobs: getrimmt, nur mit Befehl (jobLines in src/jobLines.ts; Text an /\r?\n/ geteilt)
pub fn job_lines(text: &str) -> Vec<String> {
    text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).trim().to_string()).filter(|l| has_command(l)).collect()
}

/// Fingerabdruck der Zeichnung für „passt der Job noch?“ (okToStart): aktives Bett, seine Formen, Bettgröße und die
/// übrigen Angaben der Datei – ohne die Uhrzeit des Speicherns und ohne, was nur die Anzeige betrifft (laserview.rs)
pub fn fingerprint(p: &Project) -> String {
    let mut d = p.data.clone();
    d.remove("saved");
    d.remove(crate::laserview::KEY);
    for l in d.get_mut(crate::drawlayers::KEY).and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
        l.remove("opacity");
    }
    d.insert("shapes".into(), Value::Array(p.shapes().to_vec()));
    d.insert("activeBed".into(), p.active.into());
    d.insert("bedNow".into(), json!(p.bed));
    serde_json::to_string(&Value::Object(d)).unwrap_or_default()
}

/// Ein geladener Job
#[derive(Debug, Clone)]
pub struct Loaded {
    /// Kennung dieses Ladens (jedes Laden eine neue)
    pub id: u64,
    /// Name wie in der App („aktuelle Zeichnung“ oder der Dateiname; das Einrichteblatt zeigt ihn)
    pub name: String,
    /// Maschinen-Art, für die er gemacht ist (mill, laser, plasma)
    pub mode: String,
    /// Zeilen wie geladen (loadedLines der App)
    pub lines: Arc<Vec<String>>,
    /// was gesendet wird: Bohrzyklen in G0/G1 umgewandelt (cycles.rs), sonst dieselben Zeilen (nicht noch einmal kopiert)
    pub send: Arc<Vec<String>>,
    /// Zeichnung beim Laden (fingerprint); leer = aus einer Datei geladen (gehört zu keiner Zeichnung)
    pub print: String,
    /// Umrichter über M8 (Fräse) – Fortsetzen passt den Vorspann daran an (spindlew::resume_pre)
    pub spin: spindlestart::Setting,
    /// Bohrzyklen umgewandelt: zu jeder gesendeten Zeile ihre Original-Zeile (cycles.rs `origin`), sonst None
    pub origin: Option<Vec<usize>>,
    /// Sprungmarken „(--- Name ---)“: (Zeile 0-basiert, Name) – nur Zeilen im Job (resume_marks, jr_load_text)
    /// und die Werkzeugwechsel (tool_stop)
    pub marks: Vec<(usize, String)>,
    /// Werkzeug vor dem ersten Wechsel, wie es im Kopf des Programms steht („6 mm Fräser, Ø 6 mm“); leer = unbekannt
    pub first_tool: String,
    /// alle Kommentare, die einen Fräser nennen: (ab dieser Zeile im Job, Kommentar). Auch die aus reinen
    /// Kommentar-Zeilen, die in `lines` nicht mehr stehen
    pub tools: Vec<(usize, String)>,
    /// S-Wert bei 100 % beim Laden (Laser-Einstellungen); gilt für Jobs aus der Zeichnung
    pub s_max: f64,
    /// Fräsen + Laser (laserstep.rs): 1 = Fräsen, der Laser kommt noch; 2 = Lasern; 0 = ein gewöhnlicher Job
    pub step: u8,
    /// Drehachse an: der Auftrag liegt um ein rundes Teil und lässt sich nicht mitdrehen (turnjob.rs)
    pub rotary: bool,
    /// Punkt im Programm, der auf dem Nullpunkt des Teils liegt (der Laser-Kopf sitzt neben der Spindel)
    pub about: [f64; 2],
    /// Plasma mitten in der Kontur fortsetzen: Stelle und Einstich (Fenster „Job fortsetzen“)
    pub at: crate::plasmaresume::Ask,
}

impl Loaded {
    /// Zeichnung seit dem Laden geändert? Ein Job aus einer Datei ist es nie (okToStart der App prüft nur gebaute Jobs)
    pub fn stale(&self, print: &str) -> bool {
        !self.print.is_empty() && self.print != print
    }

    /// Welche Start-Checkliste (checklist_items)
    pub fn list_kind(&self) -> &str {
        match self.step {
            1 => "millStep",
            2 => "laserStep",
            _ => &self.mode,
        }
    }
}

/// Was zum Laden gehört
pub struct LoadIn<'a> {
    /// der G-Code (aus gcode.rs, wie „G-Code speichern“)
    pub text: &'a str,
    pub name: &'a str,
    pub mode: &'a str,
    pub print: String,
    /// laserSettings.sMax der App (Prüfung des G-Codes)
    pub s_max: f64,
    /// Umrichter über M8 (nur Fräse; Standard = nichts zu tun)
    pub spin: spindlestart::Setting,
    /// Drehachse an: keine Prüfung des G-Codes (Z und Bahnen bedeuten dort etwas anderes, wie warn_if_suspicious)
    pub rotary: bool,
    /// Fräsen + Laser: Loaded::step
    pub step: u8,
}

/// Ein Job, fertig zum Laden: geprüft, Bohrzyklen umgewandelt, Sprungziele gesucht
pub struct Ready {
    /// Hinweis der Prüfung, er steht auch dann da, wenn nicht geladen werden darf
    lint: Option<String>,
    says: Vec<String>,
    /// samt Text, wie er geladen wird; None = geht nicht (Meldung in `says`)
    job: Option<(Loaded, String)>,
}
impl Ready {
    pub fn of(inp: LoadIn, tx: &Texts) -> Ready {
        let lint = if inp.rotary { None } else { lint_warning(inp.text, inp.mode, inp.s_max, tx) };
        let mut says = vec![];
        // Fräse mit Umrichter am Kühlmittel-Ausgang: M8/M9 und Wartezeit auch hier (zweimal angewendet ändert nichts)
        let mut text = inp.text.to_string();
        if inp.mode == "mill" && !inp.spin.is_default() {
            let g = spindlestart::apply(&text, &inp.spin, &tx.gc("gc.vfdOn"), &tx.gc("gc.vfdOff"), &tx.gc("gc.spinUp"));
            if g != text {
                text = g;
                says.push(tx.t("sp.loadAdded"));
            }
        }
        let lines = job_lines(&text);
        let (send, notes) = match expand_cycles(&lines, tx) {
            Ok(x) => x,
            Err(msg) => {
                says.push(msg);
                return Ready { lint, says, job: None };
            }
        };
        let lines = Arc::new(lines);
        let send = send.map_or_else(|| lines.clone(), Arc::new);
        says.push(tx.tv("stream.loaded", &[("n", lines.len().to_string())]));
        says.extend(notes);
        let origin = cycles::expand(&lines).ok().filter(|e| e.changed).map(|e| e.origin);
        let mut marks: Vec<(usize, String)> = jobresume::resume_marks(&text)
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|m| Some((m["line"].as_u64()? as usize, m["label"].as_str()?.to_string())))
                    .filter(|(l, _)| *l < lines.len())
                    .collect()
            })
            .unwrap_or_default();
        // auch die Werkzeugwechsel sind Sprungziele (Issue #26)
        marks.extend(lines.iter().enumerate().filter_map(|(i, l)| Some((i, tool_stop(l)?))));
        marks.sort_by_key(|m| m.0);
        let first_tool = first_tool_of(&text);
        let tools = if inp.mode == "mill" { crate::upkeepwin::tool_notes(&text) } else { vec![] };
        let job = Loaded { tools, id: 0, name: inp.name.to_string(), mode: inp.mode.to_string(), lines, send, print: inp.print, spin: inp.spin, origin, marks, first_tool, s_max: inp.s_max, step: inp.step, rotary: inp.rotary, about: crate::laserstep::note_of(&text).map(|v| 0.0 - v), at: Default::default() };
        Ready { lint, says, job: Some((job, text)) }
    }
}

/// Der Kommentar vor einem Schleppmesser, wie er im G-Code steht: dort ist die Spindel mit Absicht aus (gcodelint.rs)
pub fn knife_text(tx: &Texts) -> String {
    crate::jobtext::ascii(&tx.gc_raw("gc.knife"))
}

/// Prüfung des fertigen G-Codes (warn_if_suspicious in src-ui/jobflow.rs): nur ein Hinweis, nie ein Start
pub fn lint_warning(text: &str, mode: &str, s_max: f64, tx: &Texts) -> Option<String> {
    let o: gcodelint::LintOptions = serde_json::from_value(json!({ "kind": gcodelint::lint_kind_of(mode), "sMax": s_max, "knife": knife_text(tx) })).ok()?;
    let list = gcodelint::lint_gcode(text, &o);
    let all = list.as_array()?;
    let f = all.first()?;
    let s = |k: &str| match &f[k] {
        Value::String(s) => s.clone(),
        v => v.to_string(),
    };
    Some(tx.tv("job.lintWarn", &[("n", all.len().to_string()), ("line", s("line")), ("text", s("text")), ("rule", s("rule"))]))
}

/// Bohrzyklen umwandeln (Start in src-ui/jobrun.rs): Ok(Zeilen zum Senden, Hinweise) oder Err(Meldung)
pub fn expand_cycles(lines: &[String], tx: &Texts) -> Result<(Option<Vec<String>>, Vec<String>), String> {
    match cycles::expand(lines) {
        Ok(e) => {
            let mut notes = vec![];
            if e.changed && e.holes > 0 {
                notes.push(tx.tv("cyc.expanded", &[("n", e.holes.to_string()), ("lines", e.lines.len().to_string())]));
            }
            if e.changed && e.taps > 0 {
                notes.push(tx.tv("cyc.tapWarn", &[("n", e.taps.to_string())]));
            }
            Ok((e.changed.then_some(e.lines), notes))
        }
        Err(es) => {
            // "Zeilenindex:Grund"
            let Some((i, why_raw)) = es.split_once(':').and_then(|(i, w)| Some((i.parse::<usize>().ok()?, w))) else {
                return Err(tx.tv("cyc.refused", &[("n", "?".into()), ("line", String::new()), ("why", es.clone())]));
            };
            let why = if why_raw.starts_with("unsupported") {
                tx.tv("cyc.err.unsupported", &[("code", why_raw.chars().skip(12).collect())])
            } else {
                tx.t(&format!("cyc.err.{why_raw}"))
            };
            let line = lines.get(i).cloned().unwrap_or_default();
            Err(tx.tv("cyc.refused", &[("n", (i + 1).to_string()), ("line", line), ("why", why)]))
        }
    }
}

// ------------------------------------------------------------------ Prüfungen vor dem Start

/// GRBL, grblHAL, FluidNC, Grbl_ESP32 (Name ohne Version). Ohne Startmeldung zählt ein Statusbericht `<…>` als GRBL –
/// so macht es die App auch (src/machine.ts). Marlin, Smoothieware: nein.
pub fn grbl_family(firmware: Option<&str>, status_seen: bool) -> bool {
    match firmware.and_then(|f| f.split_whitespace().next()) {
        Some(f) => matches!(f, "GRBL" | "grblHAL" | "FluidNC" | "Grbl_ESP32"),
        None => status_seen,
    }
}

fn word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// /\bM0?[34]\b/i aus jobrun.rs – wie dort auch in Kommentaren
pub fn has_m3_m4(line: &str) -> bool {
    let c: Vec<char> = line.chars().collect();
    let is = |k: usize, set: &[char]| c.get(k).is_some_and(|x| set.contains(x));
    let end = |k: usize| c.get(k).is_none_or(|x| !word_char(*x));
    (0..c.len()).any(|i| {
        (c[i] == 'M' || c[i] == 'm')
            && (i == 0 || !word_char(c[i - 1]))
            && ((is(i + 1, &['0']) && is(i + 2, &['3', '4']) && end(i + 3)) || (is(i + 1, &['3', '4']) && end(i + 2)))
    })
}

/// Laser-Modus an der Fräse: GRBL schaltet die Spindel bei jeder Eilfahrt ab (jobrun.rs: Fräse oder Drehbank, $32=1,
/// ein M3/M4 im Programm)
pub fn laser_mode_refused(mode: &str, s32: Option<&str>, lines: &[String]) -> bool {
    (mode == "mill" || mode == "lathe") && s32 == Some("1") && lines.iter().any(|l| has_m3_m4(l))
}

/// Kommentare weg wie `l.replace(/\([^)]*\)/g, "").replace(/;.*$/, "")`
pub(crate) fn without_comments(l: &str) -> String {
    let c: Vec<char> = l.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '(' {
            if let Some(p) = c[i + 1..].iter().position(|&x| x == ')') {
                i += p + 2;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out.split(';').next().unwrap_or("").to_string()
}

/// Zahlen hinter einem Buchstaben („M6 T1“, 'M' → 6); Kommentare und $-/[-Zeilen zählen nicht
pub(crate) fn word_values(line: &str, letter: char) -> Vec<f64> {
    let t = without_comments(line).to_ascii_uppercase();
    if t.trim_start().starts_with(['$', '[']) {
        return vec![];
    }
    t.split(letter).skip(1).map(|r| parse_float(r.trim_start())).filter(|v| v.is_finite()).collect()
}

/// Laser-Job an FluidNC: Das Board kann mehrere Spindeln und Laser haben, aktiv ist nach dem Einschalten die mit
/// Werkzeugnummer 0. FluidNC meldet zur aktiven $32 (1 = Laser) und $30 (S bei 100 %, aus speed_map). Schaltet das
/// Programm vor dem ersten M3/M4 selbst um (M6, M61), sagen die Werte nichts. None = in Ordnung oder unbekannt
fn fluid_laser(job: &Loaded, settings: &HashMap<String, String>, tx: &Texts) -> Option<String> {
    let on = job.lines.iter().position(|l| has_m3_m4(&without_comments(l)))?;
    if job.mode != "laser" || job.lines[..=on].iter().any(|l| word_values(l, 'M').iter().any(|&m| m == 6.0 || m == 61.0)) {
        return None;
    }
    let get = |k: &str| settings.get(k).map(|v| parse_float(v)).filter(|v| v.is_finite());
    if get("$32") == Some(0.0) {
        return Some(tx.tv("stream.fncNoLaser", &[("active", tx.t("fs.active"))]));
    }
    let board = get("$30").filter(|v| *v > 0.0)?;
    let say = |k: &str, job: f64| {
        let n = crate::jsmath::js_num;
        Some(tx.tv(k, &[("board", n(board)), ("job", n(job)), ("map", tx.t("fs.speedMap")), ("smax", tx.t("laser.sMax"))]))
    };
    if job.print.is_empty() {
        // aus einer Datei: wofür sie gerechnet ist, weiß niemand – nur Werte, die das Board abschneiden würde
        let top = job.lines.iter().flat_map(|l| word_values(l, 'S')).fold(0.0, f64::max);
        return if top > board + 0.5 { say("stream.fncSHigh", top) } else { None };
    }
    if (job.s_max - board).abs() > 0.5 {
        return say("stream.fncSMax", job.s_max);
    }
    None
}

/// G-Code mit A-Achse an eine Steuerung ohne A? (aAxisRefused in src/rotary.ts: nur Ruida, K40, Marlin) → Name
pub fn a_axis_refused(protocol: &str, lines: &[String]) -> Option<&'static str> {
    let fw = match protocol {
        "ruida" => "Ruida",
        "k40" => "K40",
        "marlin" => "Marlin",
        _ => return None,
    };
    // /\bA-?[\d.]/i
    let hit = |l: &String| {
        let c: Vec<char> = without_comments(l).chars().collect();
        let num = |k: usize| c.get(k).is_some_and(|x| x.is_ascii_digit() || *x == '.');
        (0..c.len()).any(|i| (c[i] == 'A' || c[i] == 'a') && (i == 0 || !word_char(c[i - 1])) && ((c.get(i + 1) == Some(&'-') && num(i + 2)) || num(i + 1)))
    };
    lines.iter().any(hit).then_some(fw)
}

/// Laser-Programm, bei dem Z der Oberfläche folgt (curved.rs), an eine Steuerung, die daraus nur X und Y nimmt → Name.
/// Der Kopf bliebe auf einer Höhe und könnte an der Wölbung anstoßen
pub fn curve_refused(protocol: &str, mode: &str, lines: &[String]) -> Option<&'static str> {
    let fw = match protocol {
        "ruida" => "Ruida",
        "k40" => "K40",
        _ => return None,
    };
    (mode == "laser" && crate::curved::rides(lines)).then_some(fw)
}

/// Erste Zeile, an der machine.rs für einen Werkzeugwechsel anhalten würde (M6 irgendwo, M0/M1 allein; Kommentare
/// zählen nicht – grbl::clean_line/is_tool_change). Die App fragt dort den Wechsel ab und lässt Z neu messen
/// (src-ui/tcflow.rs); das Probestück kann das nicht, also startet es so ein Programm nicht.
#[cfg(test)]
pub fn tool_change_at(lines: &[String]) -> Option<(usize, &str)> {
    lines.iter().enumerate().find(|(_, l)| grbl::clean_line(l).is_some_and(|c| grbl::is_tool_change(&c))).map(|(i, l)| (i, l.as_str()))
}

/// Text zum Zustand („Hold:0“ → „Hold“ in der Sprache der Oberfläche)
fn state_name(state: &str, tx: &Texts) -> String {
    let h = state.split(':').next().unwrap_or("");
    if h.is_empty() {
        return "…".into();
    }
    let k = format!("m.state.{h}");
    if tx.has_key(&k) {
        tx.t(&k)
    } else {
        h.to_string()
    }
}

/// Was die Prüfungen vor den Maschinengrenzen brauchen
pub struct Facts<'a> {
    /// an der Maschine läuft ein Job
    pub running: bool,
    pub job: Option<&'a Loaded>,
    /// Zeichnung seit dem Laden geändert
    pub stale: bool,
    pub connected: bool,
    /// Startmeldung der Steuerung ("GRBL 1.1h" …), None = keine
    pub firmware: Option<&'a str>,
    /// schon ein Statusbericht gekommen
    pub status_seen: bool,
    /// Zustand wie gemeldet ("Idle", "Hold:0" …)
    pub state: &'a str,
    pub alarm: bool,
    /// frisch gelesene Einstellungen; None = noch nicht gelesen → Schritt 8 bis 10 kommen erst danach
    pub settings: Option<&'a HashMap<String, String>>,
    /// "grbl", "marlin", "ruida", "k40" ("" ohne Verbindung)
    pub protocol: &'a str,
}

impl<'a> Facts<'a> {
    pub fn of(link: &'a Link, job: Option<&'a Loaded>, stale: bool, settings: Option<&'a HashMap<String, String>>) -> Self {
        Facts {
            running: link.has_job() || link.job.is_some(),
            job,
            stale,
            connected: link.connected(),
            firmware: link.firmware.as_deref(),
            status_seen: link.last_status.is_some(),
            state: &link.state,
            alarm: link.state.starts_with("Alarm") || link.alarm.is_some(),
            settings,
            protocol: link.protocol(),
        }
    }
}

/// Schritte 1–10 in der Reihenfolge der App (ohne Einstellungen nur 1–7)
pub fn before_limits(f: &Facts, tx: &Texts) -> Verdict {
    let no = |s: String| Verdict::Refuse(vec![s]);
    if f.running {
        return no(tx.t("stream.alreadyRunning"));
    }
    let Some(job) = f.job.filter(|j| !j.lines.is_empty()) else {
        return no(tx.t("stream.noGcode"));
    };
    if f.stale {
        return no(format!("{} {}", tx.t("job.staleText"), tx.t("nat.run.reload")));
    }
    if !f.connected {
        return no(tx.t("conn.connectFirst"));
    }
    let grbl = f.protocol == "grbl";
    if grbl && !grbl_family(f.firmware, f.status_seen) {
        return no(tx.tv("nat.run.grblOnly", &[("fw", f.firmware.unwrap_or("?").chars().take(40).collect())]));
    }
    if f.alarm {
        return no(tx.t("m.unlockFirst"));
    }
    // nur GRBL: die Einstellungen werden im Stillstand frisch gelesen (die App fragt bei Marlin/Ruida/K40 nichts)
    if grbl && f.state.split(':').next() == Some("Hold") {
        // Pause ohne Job (Issue 25): sagen, wie es weitergeht, statt nur „steht nicht“
        return no(tx.t("nat.run.held"));
    }
    if grbl && f.state.split(':').next() != Some("Idle") {
        return no(tx.tv("nat.run.notIdle", &[("s", state_name(f.state, tx))]));
    }
    // Schritt 2 „Lasern“ an der Fräse: nur, wo sich der Laser-Modus prüfen lässt
    if job.step == 2 && !grbl {
        return no(tx.t("lst.no.grbl"));
    }
    // Marlin/Ruida/K40: nichts zu lesen – die Regeln danach gleich (ohne Einstellungen)
    let empty = HashMap::new();
    let settings = match f.settings {
        Some(s) => s,
        None if !grbl => &empty,
        None => return Verdict::Go,
    };
    if grbl && laser_mode_refused(&job.mode, settings.get("$32").map(String::as_str), &job.lines) {
        return no(tx.t("stream.laserModeMill"));
    }
    // Gewinde (G33): die Steuerung muss die Spindel mitlesen. grblHAL meldet die Drehbank mit $32=2; GRBL und FluidNC
    // können G33 nicht und melden nie 2
    if grbl && settings.get("$32").map(|v| parse_float(v)) != Some(2.0) && job.lines.iter().any(|l| word_values(l, 'G').contains(&33.0)) {
        return no(tx.t("lathe.no.sync"));
    }
    if job.step == 2 {
        if let Some((k, board, max)) = crate::laserstep::refused(settings, job.s_max) {
            let n = crate::jsmath::js_num;
            return no(tx.tv(k, &[("board", n(board)), ("job", n(max))]));
        }
    }
    if grbl && f.firmware.is_some_and(|w| w.starts_with("FluidNC")) {
        if let Some(why) = fluid_laser(job, settings, tx) {
            return no(why);
        }
    }
    if let Some(fw) = a_axis_refused(f.protocol, &job.lines) {
        return no(tx.tv("rot.aBlocked", &[("fw", fw.to_string())]));
    }
    if let Some(fw) = curve_refused(f.protocol, &job.mode, &job.lines) {
        return no(tx.tv("curve.errProto", &[("fw", fw.to_string())]));
    }
    Verdict::Go
}

// ------------------------------------------------------------------ Maschinengrenzen (startchkw.rs)

/// Wo die Maschine steht und was sie über sich weiß
pub struct Here<'a> {
    pub settings: &'a HashMap<String, String>,
    pub mpos: Option<[f64; 3]>,
    pub wpos: Option<[f64; 3]>,
    /// nach einem Alarm (homeState "lost")
    pub home_lost: bool,
    /// aktives Koordinatensystem laut $G ("" = unbekannt), wie machine.wcs in startchkw.rs
    pub wcs: String,
}

impl<'a> Here<'a> {
    pub fn of(link: &'a Link) -> Self {
        Here { settings: &link.settings, mpos: link.mpos, wpos: link.wpos, home_lost: link.home_lost(), wcs: link.watch.wcs().0 }
    }
}

/// x | 0 (ToInt32) wie in JavaScript
fn int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4294967296.0);
    (if m >= 2147483648.0 { m - 4294967296.0 } else { m }) as i32
}

/// Eingaben für softlimits.rs wie `inputs` in src-ui/startchkw.rs: parseFloat der Einstellungen (fehlt = NaN), WCO aus
/// Maschinen- minus Werkstück-Lage, referenziert = $22 Bit 0 und kein Alarm seitdem, aktives Koordinatensystem wie
/// zuletzt mit $G gelesen ("" = unbekannt: ein G54…G59 im Job macht die Fahrten danach „nicht geprüft“). Keine Drehachse.
pub fn limit_inputs(h: &Here) -> (ScanStart, LimitEnv) {
    let snum = |k: &str| parse_float(h.settings.get(k).map_or("", String::as_str));
    let three = |p: Option<[f64; 3]>| p.map_or(vec![f64::NAN; 3], |a| a.to_vec());
    let (mpos, wpos) = (three(h.mpos), three(h.wpos));
    let wco: Vec<f64> = (0..3).map(|i| mpos[i] - wpos[i]).collect();
    let start = ScanStart { wpos: h.wpos.map(|w| w.to_vec()), wco: Some(wco), active_wcs: Some(h.wcs.clone()) };
    let env = LimitEnv {
        travel: vec![snum("$130"), snum("$131"), snum("$132")],
        home_dir_mask: int32(snum("$23")) as i64,
        pulloff: snum("$27"),
        homed: (int32(snum("$22")) & 1) == 1 && !h.home_lost,
        mpos,
        wpos,
        skip: Some(vec![]),
    };
    (start, env)
}

fn over_text(o: &LimitOver, tx: &Texts) -> String {
    let by = to_fixed(o.by, 2);
    if o.kind == "span" {
        return tx.tv("lim.span", &[("axis", o.axis.clone()), ("by", by)]);
    }
    let dir = if o.kind == "+" { "+" } else { "−" };
    tx.tv("lim.over", &[("axis", o.axis.clone()), ("by", by), ("dir", dir.into())])
}

/// Schritt 11 (limits_allow in startchkw.rs): genau die Zeilen, die gleich gesendet werden
pub fn limits(lines: &[String], h: &Here, tx: &Texts) -> Verdict {
    let (start, env) = limit_inputs(h);
    let ext = softlimits::scan_job_extents(lines, &start);
    let res = softlimits::check_limits(&ext, &env);
    let mut out = vec![];
    if res.not_homed {
        out.push(format!("⚠ {}", tx.t("lim.notHomed")));
    }
    if !res.no_settings.is_empty() {
        out.push(format!("⚠ {}", tx.tv("lim.noSettings", &[("axes", res.no_settings.join(", "))])));
    }
    if !res.unknown_axes.is_empty() {
        out.push(format!("⚠ {}", tx.tv("lim.unknownPos", &[("axes", res.unknown_axes.join(", "))])));
    }
    for n in &ext.notes {
        out.push(format!("⚠ {}", tx.t(&format!("lim.note.{n}"))));
    }
    let later: Vec<String> = res.z_later_over.iter().map(|o| over_text(o, tx)).collect();
    if !later.is_empty() {
        out.push(format!("⚠ {}", tx.tv("lim.zLater", &[("list", later.join(", "))])));
    }
    let over: Vec<String> = res.over.iter().map(|o| over_text(o, tx)).collect();
    if over.is_empty() {
        return if out.is_empty() { Verdict::Go } else { Verdict::Warn(out) };
    }
    out.push(format!("⛔ {}", tx.tv("lim.blocked", &[("list", over.join(", "))])));
    Verdict::Over { said: out, list: over }
}

// ------------------------------------------------------------------ Start-Checkliste (startlist.rs)

/// Punkte der Liste je Maschinenart (Schlüssel `scl.<art>.<punkt>`, wie `items` in src-ui/startlist.rs)
pub fn checklist_items(kind: &str) -> &'static [&'static str] {
    match kind {
        "mill" => &["clamp", "zero", "tool", "clear", "dust"],
        "laser" => &["focus", "air", "fume", "lid", "material"],
        "plasma" => &["ground", "air", "fire"],
        // Probelauf ohne Werkzeug (dryrun.rs)
        "dry" => &["off", "way", "stop"],
        // Fräsen + Laser: beide Werkzeuge sitzen an der Maschine, das andere muss aus und aus dem Weg sein
        "millStep" => &["laserAway", "clamp", "zero", "tool", "clear", "dust"],
        "laserStep" => &["spindleOff", "goggles", "focus", "air", "fume", "material"],
        _ => &[],
    }
}

/// Text-Schlüssel eines Punkts: Die beiden Schritte haben eigene Punkte und sonst die der Fräse bzw. des Lasers
pub fn checklist_key(kind: &str, item: &str) -> String {
    match (kind, item) {
        (_, "laserAway" | "spindleOff" | "goggles") => format!("scl.step.{item}"),
        ("millStep", _) => format!("scl.mill.{item}"),
        ("laserStep", _) => format!("scl.laser.{item}"),
        _ => format!("scl.{kind}.{item}"),
    }
}

/// Lässt sich die Liste abschalten? Zwischen Fräsen und Lasern nicht: Dort wird jedes Mal umgebaut
pub fn checklist_optional(kind: &str) -> bool {
    !matches!(kind, "millStep" | "laserStep" | "dry")
}

/// Liste zeigen? Nur mit Punkten für diese Art und wenn die Einstellung nicht "0" ist (on_value in startlist.rs)
pub fn checklist(kind: &str, setting: Option<&str>) -> Option<&'static [&'static str]> {
    let items = checklist_items(kind);
    (!items.is_empty() && (setting != Some("0") || !checklist_optional(kind))).then_some(items)
}

// ------------------------------------------------------------------ der Ablauf

/// Wo ein Start gerade steht
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// `$$` ist unterwegs (Nummer der Zeile); weiter, wenn die Antwort da ist oder die Zeit um ist
    Reading { id: u64, until: Instant },
    /// Koordinatensystem wird gelesen (und, falls nötig, wieder eingestellt) – im eigenen Faden
    Wcs,
    /// Start-Checkliste offen: ein Haken je Punkt
    Checklist { kind: String, ticks: Vec<bool> },
    /// Drehbank: die Sicherheitsfrage ist offen (latheStartOk der App) – erst nach „Ja“ wird `$$` gelesen
    LatheAsk,
    /// verlässt die Maschinengrenzen: Frage „Trotzdem starten“ (limits_allow in startchkw.rs) mit der Liste
    LimitAsk { list: Vec<String> },
}

/// Ein Start zwischen dem Klick und dem Senden
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    /// Stopp-Zähler beim Klick
    pub epoch: u64,
    /// welcher Job
    pub job: u64,
    /// Einstellung der App zur Checkliste (beim Klick gelesen)
    pub checklist: Option<String>,
    pub phase: Phase,
    /// Fortsetzen ab dieser Zeile (0-basiert, Zeilen wie geladen); 0 = von vorn
    pub from: usize,
    /// wohin: an die Maschine oder auf die SD-Karte des Boards (sdcard.rs)
    pub to: crate::sdcard::To,
    /// „Trotzdem starten“ für genau diese Überschreitungen; ist es beim Senden etwas anderes, startet nichts
    pub forced: Option<Vec<String>>,
}

#[derive(Debug, PartialEq)]
pub enum Next {
    Wait,
    /// Einstellungen da (oder Zeit um): weiter prüfen
    Go,
    /// gestoppt, getrennt oder anderer Job: nichts mehr senden
    Cancel,
}

impl Pending {
    pub fn tick(&self, now: Instant, stops: u64, job: Option<u64>, connected: bool, answered: bool) -> Next {
        if stops != self.epoch || job != Some(self.job) || !connected {
            return Next::Cancel;
        }
        match &self.phase {
            Phase::Reading { until, .. } if answered || now >= *until => Next::Go,
            Phase::Wcs if answered => Next::Go,
            _ => Next::Wait,
        }
    }
}

/// Text neben dem Schild in der Job-Leiste (update_display in src-ui/jobrun.rs): „12 / 340 (4%)“, pausiert mit „· Pause“
pub fn progress_text(n: Option<(usize, usize, bool)>, tx: &Texts) -> String {
    match n {
        Some((cur, total, paused)) if total > 0 => {
            let p = (cur as f64 / total as f64 * 100.0).round();
            let pause = if paused { format!(" · {}", tx.t("rp.pause")) } else { String::new() };
            format!("{cur} / {total} ({p}%){pause}")
        }
        _ => tx.t("rp.noJob"),
    }
}

/// Anteil für den Balken (0…1)
pub fn progress_share(n: Option<(usize, usize, bool)>) -> Option<f32> {
    n.filter(|(_, t, _)| *t > 0).map(|(c, t, _)| (c as f32 / t as f32).clamp(0.0, 1.0))
}

/// Fehler von machine.rs in Worte (m.why.* der App)
fn why(e: &str, tx: &Texts) -> String {
    let k = format!("m.why.{e}");
    if tx.has_key(&k) {
        tx.t(&k)
    } else {
        e.to_string()
    }
}

/// Winkel mit zwei Nachkommastellen
pub fn deg_text(v: f64) -> String {
    to_fixed(v, 2)
}

/// Koordinatensystem-Abgleich vor dem Start (Faden mit wcs_sync)
struct WcsRun {
    rx: Receiver<String>,
    h: JoinHandle<bool>,
}

/// Vor dem Start (wcs_ensure_for_job): true = System bekannt und passt (oder nie gewählt). (gelesen, gewählt) wie
/// machine.wcs / machine.wcsWanted
pub fn wcs_ensure(have: &str, want: &str, tx: &Texts) -> Result<Option<String>, String> {
    if !want.is_empty() && have != want {
        return Err(tx.tv("wcs.notSure", &[("w", want.to_string())]));
    }
    Ok((!have.is_empty() && have != "G54").then(|| tx.tv("wcs.jobIn", &[("w", have.to_string())])))
}

/// Der geladene Job und ein Start, der vorbereitet wird. Gibt jeweils die Zeilen für die Konsole zurück.
#[derive(Default)]
pub struct Runner {
    pub job: Option<Loaded>,
    pub pending: Option<Pending>,
    /// Kennung des zuletzt gestarteten Jobs (Anzeige danach)
    pub started: Option<u64>,
    /// so oft ist von hier ein Job gestartet worden (auch von der Karte; platejob.rs)
    pub runs: u64,
    next: u64,
    wcs: Option<WcsRun>,
    /// zum laufenden/letzten Job: Original-Zeile jeder gesendeten Zeile (Fortsetzen, Bohrzyklen), sonst None
    sent_origin: Option<Vec<usize>>,
    /// der laufende/letzte Job ging mit Höhenkarte umgerechnet hinaus (dann kein Ändern während des Laufs)
    sent_comp: bool,
    /// Teil liegt schief (turnwin.rs, Antasten): um so viel Grad wird jeder Auftrag beim Start mitgedreht, 0 = gar nicht.
    /// Nur im Speicher: nach dem Programmstart gilt nie ein alter Winkel
    pub turn: f64,
    /// so gedreht ging der laufende/letzte Job hinaus
    sent_turn: f64,
    /// Fenster „Job fortsetzen“ (offen = Some)
    pub resume: Option<ResumeDlg>,
    /// Werkzeugmagazin eingeschaltet (rackOn): Stand beim Klick für die Start-Prüfung (None = aus)
    pub rack_on: Option<crate::tcmag::RackGate>,
    /// Ruida/K40: Bett, Nullpunkt, S-Max – gehen unmittelbar vor dem Senden an die Verbindung (syncRuidaOptions)
    pub conn_opts: Option<crate::protos::ConnOpts>,
    /// Schreiben auf die SD-Karte läuft (Meldung des Fadens, sdcard.rs)
    pub card_rx: Option<Receiver<String>>,
    /// Platz auf der Karte für das nächste Schreiben (None = /cnccraft.nc)
    pub card_dest: Option<crate::sdcard::Dest>,
    /// der Dateimanager arbeitet mit der Karte (sdwin.rs)
    pub card_files: bool,
    /// Anschluss der Weboberfläche, 0 = 80
    pub card_web: u16,
    /// Prüf-Lauf `$C` wird eingeschaltet (chkrun.rs): Antwort des Fadens; dazu die Original-Zeile jeder gesendeten
    pub check_rx: Option<Receiver<Result<usize, String>>>,
    pub check_origin: Vec<usize>,
}

/// Koordinatensystem für den Vorspann beim Fortsetzen: nur GRBL kennt eines (`grbl() ? machine.wcs : ""`)
fn wcs_of(link: &Link) -> String {
    if link.is_grbl() {
        link.watch.wcs().0
    } else {
        String::new()
    }
}

/// Erste Zeile mit M6 (Werkzeugwechsel fürs Magazin), wenn ein Magazin an ist und der Job eine Fräse ist
pub fn rack_refused(job: &Loaded, rack: Option<&crate::tcmag::RackGate>, tx: &Texts) -> Option<String> {
    let g = rack?;
    if job.mode != "mill" {
        return None;
    }
    crate::tcmag::start_refusal(g, &job.send, tx)
}

// ------------------------------------------------------------------ Fenster „Job fortsetzen“ (src-ui/resh.rs)

/// Halt für ein anderes Werkzeug in dieser Zeile (M6, M0, M1): der Hinweis dazu, sonst die Zeile selbst. Der Messpunkt
/// „Werkzeug nachmessen“ ist keiner (das Werkzeug bleibt)
pub fn tool_stop(line: &str) -> Option<String> {
    let c = grbl::clean_line(line).filter(|c| grbl::is_tool_change(c))?;
    let note = grbl::comment_of(line);
    if !grbl::is_m6(&c) && crate::tcio::is_drift_note(&note) {
        return None;
    }
    Some(if note.is_empty() { c } else { note })
}

/// Werkzeug vor dem ersten Wechsel aus dem Kommentar im Kopf („Werkzeug: …“, gc.tool in jeder Sprache)
fn first_tool_of(text: &str) -> String {
    let tpls: Vec<String> = crate::texts::everywhere("gc.tool").iter().map(|s| crate::jobtext::ascii(s)).collect();
    let tpls: Vec<&str> = tpls.iter().map(String::as_str).collect();
    for l in text.lines().take_while(|l| tool_stop(l).is_none()) {
        let note = l.trim().strip_prefix('(').and_then(|l| l.strip_suffix(')'));
        if let Some((name, d)) = note.and_then(|n| crate::toolnote::parse_note(n.trim(), &tpls)) {
            return d.map_or(name.clone(), |d| format!("{name}, Ø {d} mm"));
        }
    }
    String::new()
}

/// Drehzahl, mit der die Spindel zuerst läuft: das erste S über 0, sobald M3/M4 gilt (S davor oder danach); schaltet das
/// Programm nie mit M3/M4 ein, das erste S über 0. None = keine Drehzahl im Programm. Für den Kasten „Erstes Werkzeug“
/// in der Start-Checkliste (Issue #31) – liest nur, schickt nichts
pub fn first_rpm(lines: &[String]) -> Option<f64> {
    let (mut s, mut on, mut any) = (None::<f64>, false, None::<f64>);
    for l in lines {
        let Some(c) = grbl::clean_line(l) else { continue };
        for (k, v) in grbl::words(&c) {
            match k {
                'S' if v.is_finite() => {
                    s = Some(v);
                    if v > 0.0 && any.is_none() {
                        any = Some(v);
                    }
                }
                'M' if v == 3.0 || v == 4.0 => on = true,
                'M' if v == 5.0 => on = false,
                _ => {}
            }
        }
        if on {
            if let Some(v) = s.filter(|v| *v > 0.0) {
                return Some(v);
            }
        }
    }
    any
}

/// Welches Werkzeug gehört an diese Zeile? Hinweis für das Fenster „Job fortsetzen“ (leer = das Programm wechselt nie)
pub fn resume_tool(job: &Loaded, line: usize, tx: &Texts) -> Option<String> {
    let at = job.lines.get(line).and_then(|l| tool_stop(l));
    if let Some(note) = at {
        return Some(tx.tv("res.atChange", &[("note", note)]));
    }
    if let Some(note) = job.lines[..line.min(job.lines.len())].iter().rev().find_map(|l| tool_stop(l)) {
        return Some(tx.tv("res.toolNote", &[("note", note)]));
    }
    job.lines.iter().skip(line).any(|l| tool_stop(l).is_some()).then(|| {
        let tool = if job.first_tool.is_empty() { "1".to_string() } else { job.first_tool.clone() };
        tx.tv("res.firstTool", &[("tool", tool)])
    })
}

/// so viele Zeilen vor der zuletzt bestätigten Zeile beginnen (GRBL bestätigt schon, was im Puffer liegt)
pub const RESUME_BACK: usize = 20;

/// Zustand des Fensters „Job fortsetzen“
#[derive(Debug, Clone, PartialEq)]
pub struct ResumeDlg {
    /// Startzeile, 0-basiert
    pub line: usize,
    /// Eingabefeld (1-basiert)
    pub buf: String,
    /// „kurz vor dem Abbruch“ (0-basiert)
    pub near: Option<usize>,
    /// abgebrochen an (wie abortLine)
    pub abort: Option<usize>,
    /// `near` ist genau der Werkzeugwechsel, an dem gestoppt wurde
    pub at_change: bool,
    /// die Rückfrage res.confirm ist offen
    pub ask: bool,
    /// zuletzt berechnete Vorschau: (Zeile, Ergebnis)
    pub preview: Option<(usize, Result<(String, Vec<String>), String>)>,
    /// Plasma: Stelle in der Kontur und Einstich, alle Schnitte (fürs Bild), wo der Brenner stehen blieb
    pub at: crate::plasmaresume::Ask,
    pub segs: Vec<crate::plasmaresume::Seg>,
    pub stop: Option<(usize, f64)>,
    pub spot: Option<([f64; 2], [f64; 2])>,
}

/// Zeile setzen wie set_line in resh.rs: gerundet, zwischen 1 und alle − 1
pub fn resume_clamp(total: usize, n: f64) -> usize {
    let n = if n.is_finite() { (n + 0.5).floor().max(1.0) } else { 1.0 };
    (n as usize).min(total.saturating_sub(1))
}

/// Eingabe im Feld (1-basiert): leer, Unsinn oder 0 → Zeile 2 (wie parseFloat(v) || 2)
pub fn resume_line_of(total: usize, raw: &str) -> usize {
    let f = crate::importdxf::parse_float(raw.trim());
    let n = if f.is_nan() || f == 0.0 { 2.0 } else { f };
    resume_clamp(total, n - 1.0)
}

/// Vorschau wie update() in resh.rs: Vorspann, „→ erste Zeile“, zwei weitere, „…“ und die Warnungen (res.toolNote,
/// res.noPos). Err = Grund (dann geht „Fortsetzen“ nicht)
pub fn resume_preview(job: &Loaded, line: usize, wcs: &str, tx: &Texts) -> Result<(String, Vec<String>), String> {
    if let Some(p) = plasma_plan(&job.lines, job, line, wcs, tx)? {
        let warn = p.close.map(|d| tx.tv("res.pl.close", &[("d", crate::jsmath::to_fixed(d, 1))])).into_iter().chain(p.no_pierce.then(|| tx.t("res.pl.noPierce"))).collect();
        let mut lines = p.pre;
        lines.push(format!("→ {}", p.rest.first().cloned().unwrap_or_default()));
        lines.extend(p.rest.iter().skip(1).take(2).cloned());
        lines.push("…".into());
        return Ok((lines.join("\n"), warn));
    }
    let plan = jobresume::build_resume(&job.lines, line as f64, &job.mode, wcs).map_err(|(k, n)| match n {
        Some(n) => tx.tv(k, &[("n", crate::jsmath::js_num(n))]),
        None => tx.t(k),
    })?;
    let mut w = vec![];
    w.extend(resume_tool(job, line, tx));
    if plan.pos.0.is_none() || plan.pos.1.is_none() {
        w.push(tx.t("res.noPos"));
    }
    let pre = if job.mode == "mill" && !job.spin.is_default() { spindlestart::fix_resume_pre(&plan.pre, &job.spin) } else { jobresume::ride_pre(&plan, &job.lines, &job.mode) };
    let mut lines = pre;
    lines.push(format!("→ {}", plan.rest.first().cloned().unwrap_or_default()));
    lines.extend(plan.rest.iter().skip(1).take(2).cloned());
    lines.push("…".into());
    Ok((lines.join("\n"), w))
}

/// Zeilen eines Probelaufs (dryrun.rs) für die Lage von jetzt. Err = übersetzte Begründung
fn dry_lines(send: &[String], link: &Link, job: &Loaded, tx: &Texts) -> Result<Vec<String>, String> {
    use crate::dryrun::No;
    let z = link.wpos.map(|w| w[2]);
    crate::dryrun::dry_run(send, z, &wcs_of(link)).map(|d| d.lines).map_err(|e| {
        let line = |k: &str, i: usize| {
            let text: String = send.get(i).map(|l| l.chars().take(60).collect()).unwrap_or_default();
            // gezeigt wird die Zeile, wie sie im geladenen Programm steht, wenn es sie dort gibt
            let n = job.lines.iter().position(|l| send.get(i) == Some(l)).unwrap_or(i) + 1;
            tx.tv(k, &[("n", n.to_string()), ("line", text)])
        };
        match e {
            No::Line(i) => line("dry.noLine", i),
            No::Wcs(i) => line("dry.noWcs", i),
            No::Relative => tx.t("dry.noRelative"),
            No::Position => tx.t("dry.noPosition"),
            No::Empty => tx.t("dry.noMoves"),
        }
    })
}

/// gesendete Zeilen bestätigt → fertige Original-Zeilen (orig_done in src-ui/jobrun.rs)
fn orig_done(acked: usize, origin: &[usize], total: usize) -> usize {
    origin.get(acked).copied().unwrap_or(total)
}

/// Plasma: neu messen und einstechen, auch mitten in der Kontur (plasmaresume.rs). None = wie bei jedem anderen Auftrag
pub fn plasma_plan(lines: &[String], job: &Loaded, from: usize, wcs: &str, tx: &Texts) -> Result<Option<crate::plasmaresume::Plan>, String> {
    if job.mode != "plasma" {
        return Ok(None);
    }
    crate::plasmaresume::build(lines, from, wcs, &job.at).map_err(|(k, n)| match n {
        Some(n) => tx.tv(k, &[("n", crate::jsmath::js_num(n))]),
        None => tx.t(k),
    })
}

/// Was gesendet wird: der ganze Job, oder Vorspann + Rest ab `from`
pub struct Resumed {
    pub send: Vec<String>,
    /// Original-Zeile jeder gesendeten Zeile
    pub origin: Vec<usize>,
    /// Zeilen des Vorspanns
    pub pre: usize,
}

/// Fortsetzen wie start() in src-ui/jobrun.rs: bei umgewandelten Bohrzyklen ab der ersten neuen Zeile der gewählten
/// Original-Zeile; Vorspann von jobresume.rs (aktives Koordinatensystem wie gelesen), bei Umrichter über M8 angepasst
/// (spindlew::resume_pre → fix_resume_pre). Err = übersetzte Begründung
pub fn resumed(job: &Loaded, from: usize, wcs: &str, tx: &Texts) -> Result<Resumed, String> {
    let ident = |n: usize| -> Vec<usize> { (0..n).collect() };
    let base_origin = job.origin.clone().unwrap_or_else(|| ident(job.send.len()));
    if from == 0 {
        return Ok(Resumed { send: job.send.to_vec(), origin: base_origin, pre: 0 });
    }
    let at = match &job.origin {
        Some(o) => o.iter().position(|v| *v >= from).unwrap_or(0),
        None => from,
    };
    if let Some(p) = plasma_plan(&job.send, job, at, wcs, tx)? {
        let origin = std::iter::repeat_n(p.from, p.pre.len()).chain(p.from..job.send.len()).map(|i| base_origin.get(i).copied().unwrap_or(job.lines.len())).collect();
        let pre = p.pre.len();
        return Ok(Resumed { send: [p.pre, p.rest].concat(), origin, pre });
    }
    let plan = jobresume::build_resume(&job.send, at as f64, &job.mode, wcs).map_err(|(k, n)| match n {
        Some(n) => tx.tv(k, &[("n", crate::jsmath::js_num(n))]),
        None => tx.t(k),
    })?;
    let pre = if job.mode == "mill" && !job.spin.is_default() { spindlestart::fix_resume_pre(&plan.pre, &job.spin) } else { jobresume::ride_pre(&plan, &job.send, &job.mode) };
    let mut idx: Vec<usize> = pre.iter().map(|_| at).collect();
    idx.extend((0..plan.rest.len()).map(|i| at + i));
    let origin = idx.iter().map(|i| base_origin.get(*i).copied().unwrap_or(job.lines.len())).collect();
    let n = pre.len();
    let mut send = pre;
    send.extend(plan.rest);
    Ok(Resumed { send, origin, pre: n })
}

impl Runner {
    /// Für eine weitere Maschine (slots.rs): Job-Kennungen, die es bei keiner anderen gibt
    pub fn for_slot(serial: u64) -> Self {
        Runner { next: serial << 32, ..Runner::default() }
    }

    /// Ein Start wird vorbereitet (die Liste ist offen oder `$$` unterwegs)
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Vorbereiteten Start beenden – der Start-Klick zählt dann nicht mehr. true = es war einer da
    fn drop_pending(&mut self, link: &mut Link) -> bool {
        self.wcs = None;
        let had = self.pending.take();
        if matches!(had, Some(Pending { phase: Phase::Reading { .. }, .. })) {
            link.end_read();
        }
        had.is_some()
    }

    /// Nichts mehr geladen (z. B. wenn „Zur Maschine“ keinen G-Code ergab: dann soll Start nicht den alten nehmen)
    pub fn unload(&mut self, link: &mut Link, tx: &Texts) -> Vec<String> {
        let mut out = vec![];
        if link.has_job() || link.job.is_some() {
            return out; // der laufende Job bleibt der geladene
        }
        if self.drop_pending(link) {
            out.push(tx.t("scl.cancelled"));
        }
        self.job = None;
        out
    }

    /// G-Code als Job bereitlegen (jr_load_text). Schickt nichts an die Maschine. Some(Text) = geladen
    pub fn load(&mut self, link: &mut Link, inp: LoadIn, tx: &Texts) -> (Vec<String>, Option<String>) {
        self.put(link, Ready::of(inp, tx), tx)
    }

    /// Ein vorbereiteter Job (`Ready::of`, geht auch im Hintergrund) wird der geladene
    pub fn put(&mut self, link: &mut Link, ready: Ready, tx: &Texts) -> (Vec<String>, Option<String>) {
        let mut out: Vec<String> = ready.lint.into_iter().collect();
        if link.has_job() || link.job.is_some() {
            out.push(tx.t("stream.alreadyRunning"));
            return (out, None);
        }
        if self.drop_pending(link) {
            out.push(tx.t("scl.cancelled"));
        }
        out.extend(ready.says);
        // None: nichts geladen – auch der alte Job nicht mehr (Start nähme sonst ihn)
        self.job = None;
        let Some((mut job, text)) = ready.job else { return (out, None) };
        self.next += 1;
        job.id = self.next;
        self.job = Some(job);
        (out, Some(text))
    }

    /// Klick auf Start: Schritte 1–7, dann `$$` schicken. Weiter geht es in `tick`.
    pub fn click(&mut self, link: &mut Link, print: &str, checklist: Option<String>, now: Instant, tx: &Texts) -> Vec<String> {
        self.click_from(link, print, checklist, 0, crate::sdcard::To::Machine, now, tx)
    }

    /// SD-Karte (jr_card der App): derselbe Start, die Zeilen gehen am Ende auf die Karte bzw. von ihr los. Drehbank: nie
    #[allow(clippy::too_many_arguments)]
    pub fn card_click(&mut self, link: &mut Link, print: &str, checklist: Option<String>, to: crate::sdcard::To, now: Instant, tx: &Texts) -> Vec<String> {
        if to != crate::sdcard::To::Check && self.job.as_ref().is_some_and(|j| j.mode == "lathe") {
            return vec![tx.t("card.noLathe")];
        }
        self.click_from(link, print, checklist, 0, to, now, tx)
    }

    /// „Fortsetzen“ (nach Klick und Rückfrage im Fenster): derselbe Start, ab Zeile `from` (0-basiert, ≥ 1) – mit
    /// Vorspann aus jobresume.rs, ohne Checkliste (wie start() in src-ui/jobrun.rs). Drehbank: nie
    pub fn resume_click(&mut self, link: &mut Link, print: &str, from: usize, now: Instant, tx: &Texts) -> Vec<String> {
        if self.job.as_ref().is_some_and(|j| j.mode == "lathe") {
            return vec![tx.t("lathe.noResume")];
        }
        self.click_from(link, print, None, from.max(1), crate::sdcard::To::Machine, now, tx)
    }

    #[allow(clippy::too_many_arguments)]
    fn click_from(&mut self, link: &mut Link, print: &str, checklist: Option<String>, from: usize, to: crate::sdcard::To, now: Instant, tx: &Texts) -> Vec<String> {
        if self.pending.is_some() {
            return vec![];
        }
        let stale = self.job.as_ref().is_some_and(|j| j.stale(print));
        if let Verdict::Refuse(l) = before_limits(&Facts::of(link, self.job.as_ref(), stale, None), tx) {
            return l;
        }
        if let Some(m) = self.job.as_ref().and_then(|j| rack_refused(j, self.rack_on.as_ref().filter(|_| link.is_grbl()), tx)) {
            return vec![m];
        }
        let Some((job, lathe)) = self.job.as_ref().map(|j| (j.id, j.mode == "lathe")) else { return vec![] };
        let epoch = link.stops();
        if lathe && to != crate::sdcard::To::Check {
            // Drehbank: vor jedem Start fragen, ob Futter, Schlüssel und Stahl sicher sind (jobrun.rs der App)
            self.pending = Some(Pending { epoch, job, checklist, phase: Phase::LatheAsk, from: 0, to: crate::sdcard::To::Machine, forced: None });
            return vec![];
        }
        self.read_now(link, epoch, job, checklist, from, to, now, print, tx)
    }

    /// „Ja, starten“ in der Drehbank-Frage: Schritte 1–7 noch einmal, dann `$$` lesen wie bei jedem Start
    pub fn lathe_ok(&mut self, link: &mut Link, print: &str, now: Instant, tx: &Texts) -> Vec<String> {
        let Some(Pending { phase: Phase::LatheAsk, epoch, job, .. }) = self.pending.clone() else { return vec![] };
        let checklist = self.pending.take().and_then(|p| p.checklist);
        if link.stops() != epoch || self.job.as_ref().map(|j| j.id) != Some(job) || !link.connected() {
            return vec![tx.t("scl.cancelled")];
        }
        let stale = self.job.as_ref().is_some_and(|j| j.stale(print));
        if let Verdict::Refuse(l) = before_limits(&Facts::of(link, self.job.as_ref(), stale, None), tx) {
            return l;
        }
        self.read_now(link, epoch, job, checklist, 0, crate::sdcard::To::Machine, now, print, tx)
    }

    #[allow(clippy::too_many_arguments)]
    fn read_now(&mut self, link: &mut Link, epoch: u64, job: u64, checklist: Option<String>, from: usize, to: crate::sdcard::To, now: Instant, print: &str, tx: &Texts) -> Vec<String> {
        if !link.is_grbl() {
            // Marlin, Ruida, K40: nichts zu lesen, kein Koordinatensystem – gleich weiter (wie die App)
            return self.after_read(link, Pending { epoch, job, checklist, phase: Phase::Wcs, from, to, forced: None }, print, tx);
        }
        match link.read_settings() {
            Ok(id) => {
                self.pending = Some(Pending { epoch, job, checklist, phase: Phase::Reading { id, until: now + READ_WAIT }, from, to, forced: None });
                vec![]
            }
            Err(e) => vec![tx.tv("m.jobStartFailed", &[("e", why(&e, tx))])],
        }
    }

    /// Jedes Bild: Antwort auf `$$` da? Stopp, Trennen, anderer Job? `print` nur, wenn es weitergeht.
    pub fn tick(&mut self, link: &mut Link, print: &dyn Fn() -> String, now: Instant, tx: &Texts) -> Vec<String> {
        let Some(p) = &self.pending else { return vec![] };
        let answered = match p.phase {
            Phase::Reading { id, .. } => link.settings_answered(id),
            Phase::Wcs => self.wcs.as_ref().is_none_or(|w| w.h.is_finished()),
            Phase::Checklist { .. } | Phase::LatheAsk | Phase::LimitAsk { .. } => false,
        };
        match p.tick(now, link.stops(), self.job.as_ref().map(|j| j.id), link.connected(), answered) {
            Next::Wait => vec![],
            Next::Cancel => {
                // Stopp, Trennen und neues Laden sagen selbst etwas; nur eine offene Liste meldet, dass nichts ging
                let open = matches!(p.phase, Phase::Checklist { .. } | Phase::LatheAsk | Phase::LimitAsk { .. });
                self.drop_pending(link);
                if open {
                    vec![tx.t("scl.cancelled")]
                } else {
                    vec![]
                }
            }
            Next::Go => {
                let Some(p) = self.pending.take() else { return vec![] };
                if let Phase::Reading { .. } = p.phase {
                    link.end_read();
                    return self.wcs_start(link, p, tx);
                }
                // Koordinatensystem gelesen: was der Abgleich meldete, dann prüfen
                let mut out = vec![];
                if let Some(w) = self.wcs.take() {
                    let _ = w.h.join();
                    out.extend(w.rx.try_iter());
                }
                if link.stops() != p.epoch || !link.connected() {
                    return out;
                }
                let (have, want) = link.watch.wcs();
                match wcs_ensure(&have, &want, tx) {
                    Err(e) => {
                        out.push(e);
                        return out;
                    }
                    Ok(note) => out.extend(note),
                }
                out.extend(self.after_read(link, p, &print(), tx));
                out
            }
        }
    }

    /// Einstellungen da: erst Schritte 1–7 noch einmal (kein $G im Alarm, nie während eines Jobs), dann im eigenen Faden
    /// $G lesen und die Wahl wieder einstellen (wcs_sync – gesperrt, sobald die Maschine nicht steht oder ein Job läuft)
    fn wcs_start(&mut self, link: &mut Link, p: Pending, tx: &Texts) -> Vec<String> {
        let stale = false; // geprüft wird nach dem Lesen mit dem Fingerabdruck von dann
        if let Verdict::Refuse(l) = before_limits(&Facts::of(link, self.job.as_ref().filter(|j| j.id == p.job), stale, None), tx) {
            return l;
        }
        let Some(m) = link.handle() else { return vec![tx.t("conn.connectFirst")] };
        let (otx, rx) = channel::<String>();
        let io = crate::probeio::Pio::new(m, link.watch.clone(), link.stop_counter(), Texts::new(&tx.lang), Box::new(move |s| {
            let _ = otx.send(s);
        }));
        let h = std::thread::spawn(move || {
            let locked = || io.m.has_job() || io.state() != "Idle";
            crate::probeio::wcs_sync(&io, &locked)
        });
        self.wcs = Some(WcsRun { rx, h });
        self.pending = Some(Pending { phase: Phase::Wcs, ..p });
        vec![]
    }

    /// Einstellungen gelesen: Schritte 1–11 mit den frischen Werten, dann die Liste oder gleich senden
    fn after_read(&mut self, link: &mut Link, p: Pending, print: &str, tx: &Texts) -> Vec<String> {
        let Some(job) = self.job.as_ref().filter(|j| j.id == p.job) else { return vec![] };
        let stale = job.stale(print);
        if let Verdict::Refuse(l) = before_limits(&Facts::of(link, Some(job), stale, Some(&link.settings)), tx) {
            return l;
        }
        let mut out = vec![];
        let send = match resumed(job, p.from, &wcs_of(link), tx) {
            Ok(r) => {
                if p.from > 0 {
                    out.push(tx.tv("res.started", &[("n", (p.from + 1).to_string()), ("pre", r.pre.to_string())]));
                }
                r.send
            }
            Err(e) => return vec![tx.tv("res.refused", &[("e", e)])],
        };
        // Teil liegt schief: erst drehen, dann die Höhenkarte (sie gilt für die Stelle auf der Maschine)
        let send = match self.turned(job, &send, p.from, link.protocol(), tx) {
            Ok(Some(t)) => {
                out.push(self.turn_text(tx));
                t
            }
            Ok(None) => send,
            Err(e) => {
                out.push(e);
                return out;
            }
        };
        // Probelauf: nur die Fahrten, ohne Werkzeug und ohne Z – eine Höhenkarte ändert daran nichts
        let dry = p.to == crate::sdcard::To::Dry;
        let send = if dry {
            match dry_lines(&send, link, job, tx) {
                Ok(l) => l,
                Err(e) => {
                    out.push(e);
                    return out;
                }
            }
        } else {
            send
        };
        // Höhenkarte (hmap.rs): Z an die gemessene Oberfläche – geprüft wird, was gesendet wird
        let send = match if dry { Ok(None) } else { crate::hmap::for_start_now(&send, &job.mode, link.is_grbl(), tx) } {
            Ok(Some(c)) => {
                out.extend(c.said);
                c.lines
            }
            Ok(None) => send,
            Err(e) => {
                out.push(e);
                return out;
            }
        };
        // Maschinengrenzen nur bei GRBL (limitsAllowStart der App gibt sonst true)
        match if link.is_grbl() { limits(&send, &Here::of(link), tx) } else { Verdict::Go } {
            Verdict::Refuse(l) => {
                out.extend(l);
                return out;
            }
            Verdict::Over { said, list } => {
                // erst fragen; Vorgabe ist „Nicht starten“
                out.extend(said);
                self.pending = Some(Pending { phase: Phase::LimitAsk { list }, ..p });
                return out;
            }
            Verdict::Warn(l) => out.extend(l),
            Verdict::Go => {}
        }
        out.extend(self.ask_list(link, p, print, tx));
        out
    }

    /// Die Checkliste zeigen – oder, wenn es keine gibt, gleich senden. Nur beim Start von vorn (resume_from <= 0), nicht
    /// beim Schreiben auf die Karte und nicht beim Prüfen (es fährt nichts)
    fn ask_list(&mut self, link: &mut Link, p: Pending, print: &str, tx: &Texts) -> Vec<String> {
        let Some(job) = self.job.as_ref().filter(|j| j.id == p.job) else { return vec![tx.t("scl.cancelled")] };
        let moves = matches!(p.to, crate::sdcard::To::Machine | crate::sdcard::To::CardRun | crate::sdcard::To::Dry);
        let kind = if p.to == crate::sdcard::To::Dry { "dry" } else { job.list_kind() };
        match checklist(kind, p.checklist.as_deref()).filter(|_| p.from == 0 && moves) {
            Some(items) => {
                let phase = Phase::Checklist { kind: kind.to_string(), ticks: vec![false; items.len()] };
                self.pending = Some(Pending { phase, ..p });
                vec![]
            }
            None => self.fire(link, p, print, tx),
        }
    }

    /// „Trotzdem starten“ in der Frage zu den Maschinengrenzen: weiter wie ohne Überschreitung – geprüft wird beim Senden
    /// noch einmal alles, und es darf nur genau das Bestätigte hinausgehen
    pub fn limit_force(&mut self, link: &mut Link, print: &str, tx: &Texts) -> Vec<String> {
        if !matches!(&self.pending, Some(Pending { phase: Phase::LimitAsk { .. }, .. })) {
            return vec![];
        }
        let Some(mut p) = self.pending.take() else { return vec![] };
        if link.stops() != p.epoch || !link.connected() {
            return vec![tx.t("scl.cancelled")];
        }
        if let Phase::LimitAsk { list } = &p.phase {
            p.forced = Some(list.clone());
        }
        let mut out = vec![format!("⚠ {}", tx.t("lim.forced"))];
        out.extend(self.ask_list(link, p, print, tx));
        out
    }

    /// „Starten“ in der Checkliste – nur mit allen Haken
    pub fn confirm(&mut self, link: &mut Link, print: &str, tx: &Texts) -> Vec<String> {
        let all = matches!(&self.pending, Some(Pending { phase: Phase::Checklist { ticks, .. }, .. }) if ticks.iter().all(|t| *t));
        if !all {
            return vec![];
        }
        let Some(p) = self.pending.take() else { return vec![] };
        self.fire(link, p, print, tx)
    }

    /// Abbrechen, Escape oder Fenster zu: nichts wird gesendet
    pub fn cancel(&mut self, link: &mut Link, tx: &Texts) -> Vec<String> {
        if self.drop_pending(link) {
            vec![tx.t("scl.cancelled")]
        } else {
            vec![]
        }
    }

    /// Unmittelbar vor dem Senden: alles noch einmal (die Liste ist kein Hindernis für Joggen oder Zeichnen), Grenzen mit
    /// der Lage von jetzt, kein Stopp seit dem Klick, derselbe Job. Dann – und nur dann – `start_job`.
    fn fire(&mut self, link: &mut Link, p: Pending, print: &str, tx: &Texts) -> Vec<String> {
        let Pending { epoch, job: job_id, from, to, forced, .. } = p;
        let Some(job) = self.job.as_ref().filter(|j| j.id == job_id) else { return vec![tx.t("scl.cancelled")] };
        if link.stops() != epoch {
            return vec![tx.t("scl.cancelled")]; // inzwischen Stopp gedrückt: ein gestoppter Ablauf bleibt gestoppt
        }
        let stale = job.stale(print);
        if let Verdict::Refuse(l) = before_limits(&Facts::of(link, Some(job), stale, Some(&link.settings)), tx) {
            return l;
        }
        if let Some(m) = rack_refused(job, self.rack_on.as_ref().filter(|_| link.is_grbl()), tx) {
            return vec![m];
        }
        let r = match resumed(job, from, &wcs_of(link), tx) {
            Ok(r) => r,
            Err(e) => return vec![tx.tv("res.refused", &[("e", e)])],
        };
        // Teil liegt schief: dasselbe wie vor der Liste
        let (r, turned) = match self.turned(job, &r.send, from, link.protocol(), tx) {
            Ok(Some(send)) => (Resumed { send, ..r }, true),
            Ok(None) => (r, false),
            Err(e) => return vec![e],
        };
        // Probelauf: noch einmal mit der Lage von jetzt umgerechnet. Er zählt nicht als Start dieses Jobs
        if to == crate::sdcard::To::Dry {
            let send = match dry_lines(&r.send, link, job, tx) {
                Ok(l) => l,
                Err(e) => return vec![e],
            };
            match limits(&send, &Here::of(link), tx) {
                Verdict::Over { list, .. } if forced.as_ref() == Some(&list) => {}
                Verdict::Over { said, .. } => return [said, vec![tx.t("scl.cancelled")]].concat(),
                Verdict::Refuse(l) => return l,
                _ => {}
            }
            return match link.start_job(send) {
                Ok(n) => {
                    link.dry = true;
                    (self.started, self.sent_origin) = (None, None);
                    vec![tx.tv("dry.started", &[("n", n.to_string())])]
                }
                Err(e) => vec![tx.tv("m.jobStartFailed", &[("e", why(&e, tx))])],
            };
        }
        // Höhenkarte (hmap.rs): dasselbe wie vor der Liste; gesendet wird das Umgerechnete
        let (r, compensated) = match crate::hmap::for_start_now(&r.send, &job.mode, link.is_grbl(), tx) {
            Ok(Some(c)) => (Resumed { origin: c.origin.iter().map(|&i| r.origin.get(i).copied().unwrap_or(job.lines.len())).collect(), send: c.lines, pre: r.pre }, c.applied),
            Ok(None) => (r, false),
            Err(e) => return vec![e],
        };
        if link.is_grbl() {
            match limits(&r.send, &Here::of(link), tx) {
                // bestätigt ist nur genau das, was in der Frage stand
                Verdict::Over { list, .. } if forced.as_ref() == Some(&list) => {}
                Verdict::Over { said, .. } => return [said, vec![tx.t("scl.cancelled")]].concat(),
                Verdict::Refuse(l) => return l,
                _ => {}
            }
        }
        // Ruida/K40: Bett, Nullpunkt und S-Max wie gerade eingestellt (jobStart → syncRuidaOptions)
        if let Some(o) = self.conn_opts.clone() {
            link.sync_options(&o);
        }
        // Prüf-Lauf: die Steuerung geht das Programm im Prüfmodus durch, es fährt nichts (chkrun.rs)
        if to == crate::sdcard::To::Check {
            return match link.start_check(r.send) {
                Ok(rx) => {
                    (self.check_rx, self.check_origin) = (Some(rx), r.origin);
                    vec![tx.t("chk.entering")]
                }
                Err(e) => vec![tx.tv("chk.failed", &[("e", crate::chkrun::why(&e, &r.origin, &job.lines, tx))])],
            };
        }
        // SD-Karte: dieselben Prüfungen bis hier, dann schreiben bzw. die geschriebene Datei starten (sdcard.rs)
        if to != crate::sdcard::To::Machine {
            let runs = self.runs;
            let out = self.card_fire(link, to, job_id, &r.send, tx);
            if self.runs != runs {
                // die Datei auf der Karte hat keine leeren Zeilen: das Board zählt nur die übrigen
                self.sent_origin = Some(r.send.iter().zip(&r.origin).filter(|(l, _)| crate::grbl::clean_line(l).is_some()).map(|(_, o)| *o).collect());
                self.sent_comp = compensated || turned;
                self.sent_turn = self.turn;
            }
            return out;
        }
        let origin = (from > 0 || job.origin.is_some() || compensated).then(|| r.origin.clone());
        match link.start_job(r.send) {
            Ok(n) => {
                self.started = Some(job_id);
                self.runs += 1;
                self.sent_origin = origin;
                self.sent_comp = compensated || turned;
                self.sent_turn = self.turn;
                vec![tx.tv("m.jobStarted", &[("n", n.to_string())])]
            }
            Err(e) => vec![tx.tv("m.jobStartFailed", &[("e", why(&e, tx))])],
        }
    }

    /// Teil liegt schief: Zeilen, wie sie hinausgehen (turnjob.rs). None = nichts zu drehen, Err = nicht starten. Beim
    /// Fortsetzen muss der Winkel derselbe sein wie beim Start, sonst passt der Rest nicht zum Anfang
    fn turned(&self, job: &Loaded, send: &[String], from: usize, protocol: &str, tx: &Texts) -> Result<Option<Vec<String>>, String> {
        if job.mode == "lathe" {
            return Ok(None);
        }
        if from > 0 && self.started == Some(job.id) && (self.turn - self.sent_turn).abs() > 1e-9 {
            return Err(tx.tv("turn.resumeDiff", &[("a", deg_text(self.sent_turn)), ("b", deg_text(self.turn))]));
        }
        if self.turn == 0.0 {
            return Ok(None);
        }
        let refused = |e: String| tx.tv("turn.refused", &[("e", e)]);
        if matches!(protocol, "ruida" | "k40") {
            return Err(refused(tx.t("turn.errProto")));
        }
        if job.rotary {
            return Err(refused(tx.t("turn.errRound")));
        }
        crate::turnjob::turn(send, self.turn, job.about).map(Some).map_err(|(k, n)| refused(tx.tv(k, &[("n", (n + 1).to_string())])))
    }

    /// Hinweis, dass gedreht wird (Konsole, Start-Checkliste, Reiter Maschine)
    pub fn turn_text(&self, tx: &Texts) -> String {
        tx.tv("turn.active", &[("deg", deg_text(self.turn))])
    }

    /// Lage der Maschine zurück in die Zeichnung gedreht: das Fadenkreuz steht dort, wo auf dem Teil gearbeitet wird
    pub fn drawn(&self, w: [f64; 3]) -> [f64; 3] {
        if self.turn == 0.0 {
            return w;
        }
        let (x, y) = crate::turnjob::turned((w[0], w[1]), -self.turn, [0.0; 2]);
        [x, y, w[2]]
    }

    /// Ändern während des Laufs (Simulation → Bearbeiten; jr_floor in src-ui/jobrun.rs): erste Zeile des Jobs, die noch
    /// geändert werden darf. Some(0) = kein Job läuft (alles frei), None = geht hier nicht: SD-Karte, Höhenkarte, keine
    /// GRBL-Familie, Job hält gerade an, nicht unser Job – und (strenger als die App) Bohrzyklen, die beim Laden
    /// umgewandelt wurden: gesendet wird dort etwas anderes als die Zeilen des Jobs
    pub fn live_floor(&self, link: &Link) -> Option<usize> {
        if link.job.is_none() && !link.has_job() {
            return Some(0);
        }
        if link.checking {
            return None;
        }
        let job = self.job.as_ref().filter(|j| self.started == Some(j.id))?;
        let js = link.job.as_ref()?;
        if js.card || js.stopping || !link.is_grbl() || link.handle().is_none() || job.origin.is_some() || self.sent_comp {
            return None;
        }
        crate::simedit::floor_of(job.lines.len(), js.sent, self.sent_origin.as_deref())
    }

    /// Laufenden Job auf neue Zeilen umstellen (jr_patch): nur ein zusammenhängendes Stück ab `live_floor`; die
    /// Maschine (machine.rs `patch_job`) prüft die Grenze beim Einsetzen noch einmal. Ok(None) = nichts geändert,
    /// Ok(Some(a)) = ab Zeile a des Jobs geändert, Err = Fehler-Kennung wie die App („locked“, „changed“, …; dazu
    /// „cycle“: Bohrzyklen lassen sich nicht in einen laufenden Job setzen)
    pub fn live_patch(&mut self, link: &Link, next: Vec<String>) -> Result<Option<usize>, String> {
        if link.job.is_none() && !link.has_job() {
            return Err("notRunning".into());
        }
        let floor = self.live_floor(link).ok_or("unsupported")?;
        let Some(job) = self.job.as_mut() else { return Err("unsupported".into()) };
        let Some((a, del, ins)) = crate::simedit::patch_plan(&job.lines, &next) else { return Ok(None) };
        if a < floor {
            return Err("locked".into());
        }
        if cycles::expand(&ins).map_or(true, |e| e.changed) {
            return Err("cycle".into());
        }
        let m = link.handle().ok_or("unsupported")?;
        let (off, expect) = match &self.sent_origin {
            Some(o) => (o.len() as i64 - job.lines.len() as i64, o.len()),
            None => (0, job.lines.len()),
        };
        let from = usize::try_from(a as i64 + off).map_err(|_| "locked".to_string())?;
        let n_ins = ins.len();
        m.patch_job(from, del, ins, expect)?;
        if let Some(o) = self.sent_origin.as_mut() {
            *o = crate::simedit::patched_origin(o, from, a, next.len());
        }
        job.marks = crate::simedit::shift_marks(&job.marks, a, del, n_ins, next.len());
        job.lines = Arc::new(next);
        job.send = job.lines.clone();
        Ok(Some(a))
    }

    /// Fortschritt für die Job-Leiste: (fertig, alle, pausiert). Geladen und noch nicht gestartet: 0 von den geladenen
    /// Zeilen (wie die App; beim Start zählen dann die gesendeten)
    pub fn numbers(&self, link: &Link) -> Option<(usize, usize, bool)> {
        let job = self.job.as_ref();
        if let Some(j) = &link.job {
            if link.checking {
                return Some((j.acked, j.total, j.paused));
            }
            return Some(match (&self.sent_origin, job) {
                (Some(o), Some(job)) if self.started == Some(job.id) => (orig_done(j.acked, o, job.lines.len()), job.lines.len(), j.paused),
                _ => (j.acked, j.total, j.paused),
            });
        }
        let job = job?;
        if self.started == Some(job.id) {
            if let Some((a, t)) = link.last_done {
                return Some(match &self.sent_origin {
                    Some(o) => (orig_done(a, o, job.lines.len()), job.lines.len(), false),
                    None => (a, t, false),
                });
            }
        }
        Some((0, job.lines.len(), false))
    }

    /// Fenster „Job fortsetzen“ öffnen (resume_open in resh.rs): Err = Meldung für die Konsole
    pub fn resume_open(&self, link: &Link, tx: &Texts) -> Result<ResumeDlg, String> {
        let Some(job) = self.job.as_ref().filter(|j| !j.lines.is_empty()) else { return Err(tx.t("stream.noGcode")) };
        if job.mode == "lathe" {
            return Err(tx.t("lathe.noResume"));
        }
        if link.has_job() || link.job.is_some() {
            return Err(tx.t("stream.alreadyRunning"));
        }
        let total = job.lines.len();
        let abort = self.abort_line(link);
        // nie vor den letzten Werkzeugwechsel zurück: davor gehörte alles zum alten Werkzeug und ist gefahren (Issue #26).
        // Beim Wechsel selbst gestoppt: dort beginnen, dann fragt das Programm wieder nach dem Werkzeug
        let change = self.change_line(link);
        let at_change = matches!((abort, change), (Some(a), Some(c)) if a <= c);
        let least = change.map_or(1, |c| if at_change { c } else { c + 1 }).max(1);
        let near = abort.map(|a| a.saturating_sub(RESUME_BACK).max(least));
        let mut line = resume_clamp(total, near.unwrap_or(1) as f64);
        // Plasma: genau dort weiter, wo der Brenner stehen blieb – daneben liegt schon die offene Fuge
        let plasma = job.mode == "plasma";
        let segs = if plasma { crate::plasmaresume::cuts(&job.lines) } else { vec![] };
        let stop = abort.zip(link.stopped_at.filter(|_| plasma)).and_then(|(a, p)| {
            let p = self.drawn(p);
            crate::plasmaresume::stopped_at(&job.lines, a, [p[0], p[1]])
        });
        let mut at = crate::plasmaresume::Ask::default();
        if let Some((l, mm)) = stop {
            (line, at.along) = (resume_clamp(total, l as f64), mm);
        }
        Ok(ResumeDlg { line, buf: (line + 1).to_string(), near, abort, at_change, ask: false, preview: None, at, segs, stop, spot: None })
    }

    /// Letzter Werkzeugwechsel, den der beendete Lauf erreicht hat (Zeile wie geladen, 0-basiert). Wurde er selbst schon
    /// mitten im Programm fortgesetzt, zählt auch der letzte Wechsel vor dieser Stelle
    fn change_line(&self, link: &Link) -> Option<usize> {
        let job = self.job.as_ref().filter(|j| self.started == Some(j.id))?;
        let o = self.sent_origin.as_ref();
        let reached = link.change_at.and_then(|c| o.map_or(Some(c), |o| o.get(c).copied()));
        let from = o.and_then(|o| o.first().copied()).unwrap_or(0).min(job.lines.len());
        reached.max(job.lines[..from].iter().rposition(|l| tool_stop(l).is_some()))
    }

    /// Abgebrochen an dieser Zeile (Zeilen wie geladen, 1-basiert wie „abortLine“ der App); None = nicht abgebrochen
    pub fn abort_line(&self, link: &Link) -> Option<usize> {
        let job = self.job.as_ref()?;
        if self.started != Some(job.id) || !link.last_aborted || link.job.is_some() {
            return None;
        }
        self.numbers(link).map(|n| n.0).filter(|n| *n > 0)
    }

    /// Warum Start gerade nicht geht (Text-Schlüssel), None = Start geht
    pub fn start_blocked(&self, link: &Link) -> Option<&'static str> {
        if !link.connected() {
            Some("conn.connectFirst")
        } else if self.job.is_none() {
            Some("stream.noGcode")
        } else if link.has_job() || link.job.is_some() {
            Some("stream.alreadyRunning")
        } else if link.state.starts_with("Alarm") || link.alarm.is_some() {
            Some("m.unlockFirst")
        } else if self.pending.is_some() {
            Some("scl.hint") // die Liste ist offen (oder kommt gleich)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::LANGS;

    fn en() -> Texts {
        Texts::new("en")
    }
    fn lines(s: &str) -> Vec<String> {
        s.lines().map(String::from).collect()
    }
    fn job(mode: &str, text: &str) -> Loaded {
        let l = job_lines(text);
        Loaded { tools: vec![], id: 1, name: "x".into(), mode: mode.into(), send: Arc::new(l.clone()), lines: Arc::new(l), print: "p".into(), spin: Default::default(), first_tool: String::new(), origin: None, marks: vec![], s_max: 1000.0, step: 0, rotary: false, about: [0.0; 2], at: Default::default() }
    }
    fn settings(kv: &[(&str, &str)]) -> HashMap<String, String> {
        kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }
    /// alles in Ordnung: verbunden, GRBL, Leerlauf
    fn facts<'a>(j: &'a Loaded, s: Option<&'a HashMap<String, String>>) -> Facts<'a> {
        Facts { protocol: "grbl", running: false, job: Some(j), stale: false, connected: true, firmware: Some("GRBL 1.1h"), status_seen: true, state: "Idle", alarm: false, settings: s }
    }
    fn refused(v: Verdict) -> String {
        match v {
            Verdict::Refuse(l) => l.last().cloned().unwrap_or_default(),
            other => panic!("not refused: {other:?}"),
        }
    }

    #[test]
    fn job_lines_like_the_app() {
        let t = "G21 (mm)\r\n\r\n(only a comment)\n; semi\n%\n  (hoch) G0 Z5  \n(open G1 X1\nG1 X2 (open\nM3 S1000";
        assert_eq!(job_lines(t), vec!["G21 (mm)", "(hoch) G0 Z5", "G1 X2 (open", "M3 S1000"]);
        assert!(!has_command("(a)(b) ; c"));
        assert!(has_command("$H"));
    }

    #[test]
    fn held_machine_says_what_to_do() {
        let j = job("laser", "G0 X1");
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for s in ["Hold:0", "Hold:1", "Hold"] {
                assert_eq!(refused(before_limits(&Facts { state: s, ..facts(&j, None) }, &tx)), tx.t("nat.run.held"), "{l} {s}");
            }
            // die Meldung nennt die Knöpfe so, wie sie heißen
            for k in ["rp.stop", "rp.start", "rp.pause"] {
                assert!(tx.t("nat.run.held").contains(&tx.t(k)), "{l}: {k}");
            }
        }
    }

    #[test]
    fn checks_in_the_app_order() {
        let tx = en();
        let s = settings(&[("$32", "0")]);
        let j = job("mill", "G21\nG0 X1\nM3 S1000\nG1 X5 F100");
        assert_eq!(before_limits(&facts(&j, Some(&s)), &tx), Verdict::Go);
        // 1 läuft schon – vor allem anderen
        let mut f = facts(&j, Some(&s));
        (f.running, f.connected, f.alarm) = (true, false, true);
        assert_eq!(refused(before_limits(&f, &tx)), tx.t("stream.alreadyRunning"));
        // 2 nichts (oder nichts Sendbares) geladen
        let empty = job("mill", "(nur Kommentar)");
        assert_eq!(refused(before_limits(&Facts { job: None, ..facts(&j, None) }, &tx)), tx.t("stream.noGcode"));
        assert_eq!(refused(before_limits(&facts(&empty, None), &tx)), tx.t("stream.noGcode"));
        // 3 Zeichnung geändert
        assert!(refused(before_limits(&Facts { stale: true, ..facts(&j, None) }, &tx)).starts_with(&tx.t("job.staleText")));
        // 4 nicht verbunden: keine Vorführung im Probestück
        assert_eq!(refused(before_limits(&Facts { connected: false, ..facts(&j, None) }, &tx)), tx.t("conn.connectFirst"));
        // 5 nur GRBL-Familie
        let m = refused(before_limits(&Facts { firmware: Some("Marlin "), ..facts(&j, None) }, &tx));
        assert!(m.contains("Marlin"), "{m}");
        assert!(matches!(before_limits(&Facts { firmware: Some("Smoothieware"), ..facts(&j, None) }, &tx), Verdict::Refuse(_)));
        assert!(matches!(before_limits(&Facts { firmware: None, status_seen: false, ..facts(&j, None) }, &tx), Verdict::Refuse(_)));
        for fw in ["grblHAL 1.1f", "FluidNC v3.7.8", "Grbl_ESP32 1.3a"] {
            assert_eq!(before_limits(&Facts { firmware: Some(fw), ..facts(&j, None) }, &tx), Verdict::Go, "{fw}");
        }
        assert_eq!(before_limits(&Facts { firmware: None, status_seen: true, ..facts(&j, None) }, &tx), Verdict::Go);
        // 6 Alarm
        assert_eq!(refused(before_limits(&Facts { alarm: true, state: "Alarm", ..facts(&j, None) }, &tx)), tx.t("m.unlockFirst"));
        // 7 nur im Stillstand
        for st in ["Run", "Hold:0", "Jog", "Door:1", ""] {
            assert!(matches!(before_limits(&Facts { state: st, ..facts(&j, None) }, &tx), Verdict::Refuse(_)), "{st}");
        }
        // ohne gelesene Einstellungen hört es nach Schritt 7 auf (der Laser-Modus kommt erst mit frischen Werten)
        let laser_on = settings(&[("$32", "1")]);
        assert_eq!(before_limits(&facts(&j, None), &tx), Verdict::Go);
        // 8 Laser-Modus an der Fräse
        assert_eq!(refused(before_limits(&facts(&j, Some(&laser_on)), &tx)), tx.t("stream.laserModeMill"));
    }

    /// Gewinde: nur an grblHAL im Drehmodus ($32=2), sonst wird abgelehnt, bevor sich etwas dreht
    #[test]
    fn a_thread_needs_lathe_mode() {
        let g = "G21\nG90\nM3 S300\nG0 X12 Z5\nG33 Z-12 K1.5\nM5";
        for (l, _) in LANGS {
            let tx = Texts::new(l);
            let j = job("lathe", g);
            let go = |fw: &str, v: &str| before_limits(&Facts { firmware: Some(fw), ..facts(&j, Some(&settings(&[("$32", v)]))) }, &tx);
            assert_eq!(go("grblHAL 1.1f", "2"), Verdict::Go);
            assert_eq!(refused(go("grblHAL 1.1f", "0")), tx.t("lathe.no.sync"));
            assert_eq!(refused(before_limits(&facts(&j, Some(&settings(&[]))), &tx)), tx.t("lathe.no.sync"));
            // ein Kommentar mit G33 und ein Programm ohne Gewinde starten wie bisher
            let plain = job("lathe", "G21\nG90 (no G33 here)\nG0 X12 Z5\nG1 Z-12 F100");
            assert_eq!(before_limits(&facts(&plain, Some(&settings(&[("$32", "0")]))), &tx), Verdict::Go);
        }
    }

    /// Fräsen + Laser, Schritt 2: nur wenn die Steuerung den Laser-Modus und denselben S-Höchstwert meldet
    #[test]
    fn laser_step_on_a_router_needs_a_confirmed_laser_mode() {
        const G: &str = "G21\nG90\nM4 S0\nG0 X1\nG1 X5 S200 F1000\nM5";
        for (l, _) in LANGS {
            let tx = Texts::new(l);
            let j = Loaded { step: 2, ..job("laser", G) };
            let go = |fw: &str, kv: &[(&str, &str)]| before_limits(&Facts { firmware: Some(fw), ..facts(&j, Some(&settings(kv))) }, &tx);
            for fw in ["GRBL 1.1h", "grblHAL 1.1f", "FluidNC v4.0.3"] {
                assert_eq!(go(fw, &[("$32", "1"), ("$30", "1000")]), Verdict::Go, "{fw}");
                let why = refused(go(fw, &[("$32", "0"), ("$30", "1000")]));
                assert_eq!(why, tx.t("lst.no.mode"), "{fw}");
                assert_eq!(refused(go(fw, &[("$30", "1000")])), tx.t("lst.no.unknown"));
                let why = refused(go(fw, &[("$32", "1"), ("$30", "24000")]));
                assert!(why.contains("24000") && why.contains("1000") && !why.contains('{'), "{why}");
            }
            // Marlin, Ruida, K40: dort lässt sich der Laser-Modus nicht prüfen
            for p in ["marlin", "ruida", "k40"] {
                let f = Facts { firmware: Some("Marlin 2.1"), protocol: p, ..facts(&j, None) };
                assert_eq!(refused(before_limits(&f, &tx)), tx.t("lst.no.grbl"), "{p}");
            }
            // Schritt 1 ist ein gewöhnlicher Fräs-Job: mit Laser-Modus startet er nicht
            let m = Loaded { step: 1, ..job("mill", G) };
            assert_eq!(refused(before_limits(&facts(&m, Some(&settings(&[("$32", "1")]))), &tx)), tx.t("stream.laserModeMill"));
        }
    }

    /// Die Liste zwischen Fräsen und Lasern kommt immer, auch wenn sie sonst abgeschaltet ist
    #[test]
    fn step_checklists_cannot_be_switched_off() {
        for (step, kind, own) in [(1, "millStep", "laserAway"), (2, "laserStep", "spindleOff")] {
            let j = Loaded { step, ..job(if step == 1 { "mill" } else { "laser" }, "G0 X1") };
            assert_eq!(j.list_kind(), kind);
            let items = checklist(kind, Some("0")).unwrap();
            assert_eq!((items.len(), items[0]), (6, own));
            for (l, _) in LANGS {
                let tx = Texts::new(l);
                assert!(tx.has_key(&format!("scl.title.{kind}")));
                assert!(items.iter().all(|i| tx.has_key(&checklist_key(kind, i))), "{l}");
            }
        }
        assert_eq!(job("mill", "G0 X1").list_kind(), "mill");
        assert_eq!(checklist_key("mill", "tool"), "scl.mill.tool");
    }

    /// FluidNC mit mehreren Spindeln: Laser-Job nur, wenn ein Laser aktiv ist und S bei 100 % passt
    #[test]
    fn fluidnc_laser_job_needs_the_laser_and_the_same_s_max() {
        const G: &str = "G21 (mm)\nG90\nM4 S0 (Laser)\nG0 X1\nG1 X5 S200 F1000\nM5";
        for (l, _) in LANGS {
            let tx = Texts::new(l);
            let go = |j: &Loaded, fw: &str, kv: &[(&str, &str)]| before_limits(&Facts { firmware: Some(fw), ..facts(j, Some(&settings(kv))) }, &tx);
            let fnc = "FluidNC v4.0.3";
            let j = job("laser", G);
            // PWM-Spindel aktiv (Andreas' PiBot): $32=0
            let why = refused(go(&j, fnc, &[("$32", "0"), ("$30", "10000")]));
            assert!(why.contains(&tx.t("fs.active")) && why.contains("$32=0") && !why.contains('{'), "{why}");
            assert_eq!(go(&j, fnc, &[("$32", "1"), ("$30", "1000")]), Verdict::Go);
            // Laser aktiv, aber 100 % schon bei S255: auch wenn der Job selbst nur S200 nutzt
            let why = refused(go(&j, fnc, &[("$32", "1"), ("$30", "255")]));
            assert!(why.contains("S255") && why.contains("S1000") && why.contains(&tx.t("laser.sMax")) && why.contains(&tx.t("fs.speedMap")) && !why.contains('{'), "{why}");
            // zu schwach passt auch nicht
            assert!(matches!(go(&j, fnc, &[("$32", "1"), ("$30", "10000")]), Verdict::Refuse(_)));
            // aus einer Datei: nur, was abgeschnitten würde
            let file = |t: &str| Loaded { print: String::new(), ..job("laser", t) };
            assert_eq!(go(&file(G), fnc, &[("$32", "1"), ("$30", "255")]), Verdict::Go);
            let why = refused(go(&file(&G.replace("S200", "S800")), fnc, &[("$32", "1"), ("$30", "255")]));
            assert!(why.contains("S255") && why.contains("S800") && !why.contains('{'), "{why}");
            // das Programm schaltet selbst um; ein M6 im Kommentar oder danach zählt nicht
            assert_eq!(go(&file(&format!("T1 M6\n{G}")), fnc, &[("$32", "0"), ("$30", "10000")]), Verdict::Go);
            assert_eq!(go(&file(&format!("M61 Q1\n{G}")), fnc, &[("$32", "0")]), Verdict::Go);
            assert!(matches!(go(&file(&format!("G4 P0 (M6 T1)\n{G}\nM6 T1")), fnc, &[("$32", "0")]), Verdict::Refuse(_)));
            // unbekannte Werte, andere Steuerung, Fräse, kein M3/M4: wie bisher
            assert_eq!(go(&j, fnc, &[]), Verdict::Go);
            assert_eq!(go(&j, "GRBL 1.1h", &[("$32", "0"), ("$30", "255")]), Verdict::Go);
            assert_eq!(go(&job("mill", G), fnc, &[("$32", "0"), ("$30", "255")]), Verdict::Go);
            assert_eq!(go(&job("laser", "G0 X1"), fnc, &[("$32", "0")]), Verdict::Go);
        }
    }

    #[test]
    fn laser_mode_rule_only_for_router_and_lathe() {
        let g = lines("G0 X1\nM03 S1000\nG1 X2");
        assert!(laser_mode_refused("mill", Some("1"), &g));
        assert!(laser_mode_refused("lathe", Some("1"), &g));
        assert!(!laser_mode_refused("laser", Some("1"), &g));
        assert!(!laser_mode_refused("plasma", Some("1"), &g));
        assert!(!laser_mode_refused("mill", Some("0"), &g));
        assert!(!laser_mode_refused("mill", None, &g));
        assert!(!laser_mode_refused("mill", Some("1"), &lines("G0 X1\nM5\nM30\nM34")));
        // /\bM0?[34]\b/i
        for (l, want) in [("m4", true), ("M3S100", false), ("G0 M3", true), ("XM3", false), ("M30", false), ("M034", false), ("M04 S1", true), ("(M3 hier)", true), ("M 3", false)] {
            assert_eq!(has_m3_m4(l), want, "{l}");
        }
    }

    #[test]
    fn a_curved_part_needs_a_controller_that_moves_z() {
        let g = lines("G0 X0 Y0 Z0\nG1 X5 Y0 Z-1 S9");
        assert_eq!((curve_refused("ruida", "laser", &g), curve_refused("k40", "laser", &g)), (Some("Ruida"), Some("K40")));
        assert_eq!((curve_refused("grbl", "laser", &g), curve_refused("marlin", "laser", &g), curve_refused("ruida", "mill", &g)), (None, None, None));
        assert_eq!(curve_refused("ruida", "laser", &lines("G0 X0 Y0\nG0 Z-1\nG1 X5 S9")), None);
    }

    #[test]
    fn a_axis_only_for_controllers_without_a() {
        let g = lines("G1 X1 A-5\n");
        assert_eq!(a_axis_refused("grbl", &g), None);
        assert_eq!(a_axis_refused("marlin", &g), Some("Marlin"));
        assert_eq!(a_axis_refused("ruida", &lines("G1 a.5")), Some("Ruida"));
        assert_eq!(a_axis_refused("k40", &lines("G1 X1 (A5) ; A6")), None);
        assert_eq!(a_axis_refused("marlin", &lines("G1 XA5")), None);
        // GRBL (die Verbindung des Probestücks): nie
        let tx = en();
        let s = settings(&[]);
        let j = job("laser", "G1 X1 A5");
        assert_eq!(before_limits(&facts(&j, Some(&s)), &tx), Verdict::Go);
    }

    #[test]
    fn tool_changes_start_unless_a_magazine_is_on() {
        let tx = en();
        let s = settings(&[]);
        let j = job("mill", "G21\nG0 Z5 (M6 T2 later)\n; M6\nG1 X1\nM6 T2\nG1 X2");
        assert_eq!(before_limits(&facts(&j, Some(&s)), &tx), Verdict::Go);
        assert_eq!(rack_refused(&j, None, &tx), None);
        // Magazin an: T2 hat keinen Platz → mag.missing (wie magazine_allows der App, dort mit „von Hand“)
        let g = crate::tcmag::RackGate { m: crate::magazine::clean_magazine(&serde_json::json!({ "kind": "rack" })), blocked: crate::magazine::Why { why: String::new(), n: 0.0 }, ids: vec![], sure: true };
        assert_eq!(rack_refused(&j, Some(&g), &tx), Some(tx.tv("mag.missing", &[("list", "T2".into())])));
        assert_eq!(rack_refused(&job("mill", "G1 X1\nM0 (TOOL CHANGE 2: 3 mm)"), Some(&g), &tx), None);
        assert_eq!(rack_refused(&job("laser", "M6 T2"), Some(&g), &tx), None);
        assert_eq!(tool_change_at(&lines("G0 X1 (M6)\nG1 X2 ; M0")), None);
        assert_eq!(tool_change_at(&lines("G1 X1\nm06 t3")), Some((1, "m06 t3")));
        // M0 mit Werkzeugwechsel-Kommentar (so schreibt die App einen Wechsel) und M1: machine.rs hielte dort an
        assert_eq!(tool_change_at(&lines("G1 X1\nM0 (TOOL CHANGE 2: 3 mm)")), Some((1, "M0 (TOOL CHANGE 2: 3 mm)")));
        assert_eq!(tool_change_at(&lines("M01")), Some((0, "M01")));
        // M30 ist kein Halt für einen Wechsel
        assert_eq!(tool_change_at(&lines("G1 X1\nM30")), None);
    }

    #[test]
    fn drill_cycles_are_expanded_or_refused() {
        let tx = en();
        let (send, notes) = expand_cycles(&lines("G90 G21\nG0 Z10\nG98 G81 X5 Y6 Z-3 R2 F100\nX15\nG80"), &tx).unwrap();
        let send = send.unwrap();
        assert!(send.contains(&"G1 Z-3 F100".to_string()) && !send.iter().any(|l| l.contains("G81")), "{send:?}");
        assert_eq!(notes, vec![tx.tv("cyc.expanded", &[("n", "2".into()), ("lines", send.len().to_string())])]);
        // ohne Zyklen unverändert, ohne Hinweis
        let plain = lines("G0 X1\nG1 X2 F100");
        assert_eq!(expand_cycles(&plain, &tx).unwrap(), (None, vec![]));
        // abgelehnt: Meldung mit Zeile und Grund
        let e = expand_cycles(&lines("G0 Z10\nG91 G81 X1 Y1 Z-1 R1 F50"), &tx).unwrap_err();
        assert!(e.contains("2") && e.contains(&tx.t("cyc.err.incremental")), "{e}");
    }

    #[test]
    fn limits_over_refuses_unknown_warns() {
        let tx = en();
        let s = settings(&[("$22", "1"), ("$23", "0"), ("$27", "1.000"), ("$130", "300"), ("$131", "200"), ("$132", "50")]);
        // referenziert, Maschine in -300…0; Werkstück-Null bei Maschine -290/-190/-20
        let here = Here { settings: &s, mpos: Some([-280.0, -180.0, -5.0]), wpos: Some([10.0, 10.0, 15.0]), home_lost: false, wcs: String::new() };
        assert_eq!(limits(&lines("G0 X0 Y0\nG1 X100 Y100 F500"), &here, &tx), Verdict::Go);
        // 300 mm nach +X: bis Maschine +10 → über der Grenze
        let v = limits(&lines("G0 X0 Y0\nG1 X300 F500"), &here, &tx);
        let Verdict::Over { said: l, list } = v else { panic!("{v:?}") };
        assert!(l.iter().any(|x| x.starts_with("⛔") && x.contains("X")), "{l:?}");
        assert_eq!(l.last().unwrap(), &format!("⛔ {}", tx.tv("lim.blocked", &[("list", list.join(", "))])));
        assert!(!list.is_empty());
        // nach einem Alarm nicht referenziert: nur die Breite zählt, deutlicher Hinweis, Start erlaubt
        let lost = Here { home_lost: true, wcs: String::new(), ..here };
        assert_eq!(limits(&lines("G1 X100 F500"), &lost, &tx), Verdict::Warn(vec![format!("⚠ {}", tx.t("lim.notHomed"))]));
        // ohne $130–$132 (Zeit um, nichts gelesen): nicht prüfbar → Warnung, Start erlaubt
        let none = settings(&[]);
        let v = limits(&lines("G1 X100 Y5 Z-1 F500"), &Here { settings: &none, wcs: String::new(), ..here }, &tx);
        let Verdict::Warn(w) = v else { panic!("{v:?}") };
        assert!(w.iter().any(|x| x.contains(&tx.tv("lim.noSettings", &[("axes", "X, Y, Z".into())]))), "{w:?}");
        // ohne gemeldete Lage: Achsen unklar → Warnung
        let v = limits(&lines("G1 X100 F500"), &Here { mpos: None, wpos: None, wcs: String::new(), ..here }, &tx);
        assert!(matches!(v, Verdict::Warn(_)), "{v:?}");
        // ein Job breiter als der Weg: auch ohne Referenz gesperrt
        let v = limits(&lines("G1 X0\nG1 X400"), &lost, &tx);
        assert!(matches!(v, Verdict::Over { .. }), "{v:?}");
    }

    #[test]
    fn first_rpm_of_the_program() {
        let l = |t: &str| t.lines().map(String::from).collect::<Vec<_>>();
        assert_eq!(first_rpm(&l("G21\nG90\nM3 S18000\nG1 X1")), Some(18000.0));
        assert_eq!(first_rpm(&l("S12000\nM3\nG1 X1\nS9000")), Some(12000.0));
        assert_eq!(first_rpm(&l("M3\nG4 P1\nS9000 (later)\nS5000")), Some(9000.0));
        assert_eq!(first_rpm(&l("T2 M6\nM3 S0\nS15000")), Some(15000.0));
        // Kommentar ist kein S-Wort, M5 schaltet wieder aus
        assert_eq!(first_rpm(&l("(S5 in a name)\nG0 X0")), None);
        assert_eq!(first_rpm(&l("M3 S0\nM5\nS7000\nM3")), Some(7000.0));
        // ohne M3/M4 (z. B. Umrichter über M8): das erste S über 0
        assert_eq!(first_rpm(&l("S0\nM8\nS16000\nG1 X1")), Some(16000.0));
        assert_eq!(first_rpm(&l("$H\nG0 X0")), None);
    }

    #[test]
    fn checklist_per_kind_and_the_off_setting() {
        assert_eq!(checklist("mill", None).map(|l| l.len()), Some(5));
        assert_eq!(checklist("laser", Some("1")).map(|l| l.len()), Some(5));
        assert_eq!(checklist("plasma", Some("")).map(|l| l.len()), Some(3));
        assert_eq!(checklist("mill", Some("0")), None);
        assert_eq!(checklist("lathe", None), None);
        assert_eq!(checklist("plotter", None), None);
        for (lang, _) in LANGS {
            let tx = Texts::new(lang);
            for kind in ["mill", "laser", "plasma"] {
                assert!(tx.has(&format!("scl.title.{kind}")), "{lang} {kind}");
                for i in checklist_items(kind) {
                    assert!(tx.has(&format!("scl.{kind}.{i}")), "{lang} scl.{kind}.{i}");
                }
            }
            for k in ["scl.hint", "scl.start", "scl.cancelled", "stream.loaded", "stream.alreadyRunning", "stream.noGcode", "stream.laserModeMill", "m.unlockFirst", "m.jobStarted", "m.jobStartFailed", "job.staleText", "job.lintWarn", "lim.blocked", "lim.notHomed", "cyc.refused", "cyc.expanded", "rot.aBlocked", "sim.currentDesign"] {
                assert!(tx.has(k), "{lang} {k}");
            }
        }
    }

    #[test]
    fn pending_start_waits_goes_or_is_cancelled() {
        let t0 = Instant::now();
        let p = Pending { epoch: 4, job: 7, checklist: None, phase: Phase::Reading { id: 3, until: t0 + READ_WAIT }, from: 0, to: crate::sdcard::To::Machine, forced: None };
        assert_eq!(p.tick(t0, 4, Some(7), true, false), Next::Wait);
        assert_eq!(p.tick(t0, 4, Some(7), true, true), Next::Go);
        // Zeit um: weiter, die fehlenden Werte gelten als unbekannt
        assert_eq!(p.tick(t0 + READ_WAIT, 4, Some(7), true, false), Next::Go);
        // Stopp seit dem Klick, getrennt, anderer Job: ein gestoppter Ablauf bleibt gestoppt
        assert_eq!(p.tick(t0, 5, Some(7), true, true), Next::Cancel);
        assert_eq!(p.tick(t0, 4, Some(7), false, true), Next::Cancel);
        assert_eq!(p.tick(t0, 4, Some(8), true, true), Next::Cancel);
        assert_eq!(p.tick(t0, 4, None, true, true), Next::Cancel);
        // die offene Liste wartet nur auf den Klick
        let c = Pending { phase: Phase::Checklist { kind: "mill".into(), ticks: vec![true; 5] }, ..p };
        assert_eq!(c.tick(t0 + READ_WAIT * 10, 4, Some(7), true, true), Next::Wait);
        assert_eq!(c.tick(t0, 5, Some(7), true, true), Next::Cancel);
    }

    /// ohne Verbindung: Laden schickt nichts, Start kommt nicht über Schritt 4 hinaus, Stopp beendet einen Start
    #[test]
    fn loading_never_starts_and_stop_cancels() {
        let tx = en();
        let mut link = Link::default();
        let mut r = Runner::default();
        let inp = |t| LoadIn { text: t, name: "x", mode: "mill", print: "p".into(), s_max: 1000.0, spin: spindlestart::Setting::default(), rotary: false, step: 0 };
        let (out, text) = r.load(&mut link, inp("G21 G90\nG0 Z10\nG98 G81 X5 Y6 Z-3 R2 F100\nG80"), &tx);
        assert!(text.is_some() && r.job.is_some(), "{out:?}");
        // die Prüfung meldet den Zyklus (Eilfahrt ins Material) – nur ein Hinweis; geladen, Zyklus umgewandelt
        assert!(out[0].starts_with("⚠") && out[0].contains("rapid-into-material"), "{out:?}");
        assert_eq!(out[1], tx.tv("stream.loaded", &[("n", "4".into())]));
        assert!(out[2].contains(&tx.tv("cyc.expanded", &[("n", "1".into()), ("lines", r.job.as_ref().unwrap().send.len().to_string())])), "{out:?}");
        assert!(r.job.as_ref().unwrap().send.iter().all(|l| !l.contains("G81")));
        assert!(!r.busy() && r.started.is_none() && link.job.is_none());
        assert_eq!(r.numbers(&link), Some((0, 4, false)));
        assert_eq!(r.start_blocked(&link), Some("conn.connectFirst"));
        assert_eq!(r.click(&mut link, "p", None, Instant::now(), &tx), vec![tx.t("conn.connectFirst")]);
        assert!(!r.busy());
        // eine Liste, die offen ist, schließt ein Stopp: nichts wird gesendet
        r.pending = Some(Pending { epoch: link.stops(), job: r.job.as_ref().unwrap().id, checklist: None, phase: Phase::Checklist { kind: "mill".into(), ticks: vec![true; 5] }, from: 0, to: crate::sdcard::To::Machine, forced: None });
        let _ = link.stop();
        assert_eq!(r.tick(&mut link, &|| "p".into(), Instant::now(), &tx), vec![tx.t("scl.cancelled")]);
        assert!(!r.busy() && r.started.is_none());
        // abgelehnter Zyklus: nichts geladen, auch der alte Job nicht mehr
        let (out, text) = r.load(&mut link, inp("G91 G81 X1 Y1 Z-1 R1 F50"), &tx);
        assert!(text.is_none() && r.job.is_none(), "{out:?}");
    }

    #[test]
    fn lint_warns_but_never_blocks() {
        let tx = en();
        assert_eq!(lint_warning("G21\nG90\nG0 Z5\nM5\nM2", "mill", 1000.0, &tx), None);
        // Laser ohne Abschalten am Ende → Hinweis
        let w = lint_warning("G21\nG90\nM4 S500\nG1 X10 F1000", "laser", 1000.0, &tx);
        if let Some(w) = w {
            assert!(w.starts_with("⚠"), "{w}");
        }
    }

    // ---- Ende zu Ende mit einem simulierten GRBL-Board (wie die Tests in machine.rs)

    use std::io::{ErrorKind, Read, Write};
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::sync::{Arc, Mutex};

    struct FakeReader(Receiver<u8>);
    impl Read for FakeReader {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.0.recv_timeout(Duration::from_millis(20)) {
                Ok(b) => {
                    buf[0] = b;
                    let mut n = 1;
                    while n < buf.len() {
                        match self.0.try_recv() {
                            Ok(b) => {
                                buf[n] = b;
                                n += 1;
                            }
                            Err(_) => break,
                        }
                    }
                    Ok(n)
                }
                Err(_) => Err(std::io::Error::new(ErrorKind::TimedOut, "timeout")),
            }
        }
    }
    struct FakeWriter(Sender<u8>);
    impl Write for FakeWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            for &b in buf {
                let _ = self.0.send(b);
            }
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// GRBL 1.1h im Leerlauf, referenziert, Werkstück-Null bei Maschine -290/-190/-20; merkt sich jede Zeile
    fn board() -> (Box<dyn Read + Send>, Box<dyn Write + Send>, Arc<Mutex<Vec<String>>>) {
        board_with("0")
    }

    /// wie `board`, mit wählbarem Laser-Modus ($32)
    fn board_with(s32: &'static str) -> (Box<dyn Read + Send>, Box<dyn Write + Send>, Arc<Mutex<Vec<String>>>) {
        let (to_board, board_in) = channel::<u8>();
        let (board_out, from_board) = channel::<u8>();
        let got = Arc::new(Mutex::new(Vec::new()));
        let seen = got.clone();
        std::thread::spawn(move || {
            let send = |s: &str| {
                for b in s.bytes() {
                    let _ = board_out.send(b);
                }
            };
            send("Grbl 1.1h ['$' for help]\r\n");
            let mut line = Vec::new();
            loop {
                match board_in.recv_timeout(Duration::from_millis(2)) {
                    Ok(b'?') => send("<Idle|MPos:-280.000,-180.000,-5.000|FS:0,0|WCO:-290.000,-190.000,-20.000>\r\n"),
                    Ok(b'\n') => {
                        let l = String::from_utf8_lossy(&line).trim().to_string();
                        line.clear();
                        if l == "$$" {
                            send(&format!("$22=1\r\n$23=0\r\n$27=1.000\r\n$32={s32}\r\n$130=300.000\r\n$131=200.000\r\n$132=50.000\r\n"));
                        }
                        seen.lock().unwrap().push(l);
                        send("ok\r\n");
                    }
                    Ok(b) if b >= 0x80 || b == b'!' || b == b'~' || b == 0x18 => {}
                    Ok(b) => line.push(b),
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(_) => {}
                }
            }
        });
        (Box::new(FakeReader(from_board)), Box::new(FakeWriter(to_board)), got)
    }

    /// Bilder abspielen, bis `done` stimmt (höchstens 5 s); gibt die Konsole zurück
    fn frames(r: &mut Runner, link: &mut Link, tx: &Texts, done: &dyn Fn(&Runner, &Link) -> bool) -> Vec<String> {
        let mut out = vec![];
        let t0 = Instant::now();
        while !done(r, link) {
            assert!(t0.elapsed() < Duration::from_secs(5), "timeout: {out:?}");
            out.extend(link.poll(tx));
            out.extend(r.tick(link, &|| "p".into(), Instant::now(), tx));
            std::thread::sleep(Duration::from_millis(5));
        }
        out
    }

    const JOB: &str = "G21 G90\nG0 Z5\nG0 X10 Y10\nM3 S10000\nG1 Z-1 F100\nG1 X20 F300\nG0 Z5\nM5\nM30";

    /// Laser-Modus am Board, Fräs-Programm mit M3: ein Klick liest `$$` genau einmal, lehnt ab und schickt nichts vom Job
    #[test]
    fn laser_mode_on_a_router_refuses_after_one_settings_read() {
        let tx = en();
        let mut link = Link::default();
        let (rd, wr, got) = board_with("1");
        link.attach(rd, wr);
        let mut r = Runner::default();
        frames(&mut r, &mut link, &tx, &|_, l| l.state == "Idle" && l.firmware.is_some() && l.wpos.is_some());
        let inp = LoadIn { text: JOB, name: "x", mode: "mill", print: "p".into(), s_max: 1000.0, spin: spindlestart::Setting::default(), rotary: false, step: 0 };
        assert!(r.load(&mut link, inp, &tx).1.is_some());
        assert!(r.click(&mut link, "p", None, Instant::now(), &tx).is_empty());
        let out = frames(&mut r, &mut link, &tx, &|r, _| !r.busy());
        assert!(out.iter().any(|l| l.contains(&tx.t("stream.laserModeMill"))), "{out:?}");
        for _ in 0..20 {
            let _ = link.poll(&tx);
            assert!(r.tick(&mut link, &|| "p".into(), Instant::now(), &tx).is_empty());
            std::thread::sleep(Duration::from_millis(5));
        }
        let sent = got.lock().unwrap().clone();
        assert_eq!(sent.iter().filter(|l| *l == "$$").count(), 1, "{sent:?}");
        assert!(!sent.iter().any(|l| l.starts_with("G0")), "{sent:?}");
        link.close_blocking();
    }

    /// Drehbank: Start fragt erst (nichts gelesen, nichts gesendet); Abbrechen und Stopp beenden; erst „Ja“ liest `$$`
    /// und sendet (Drehbank hat keine Checkliste). Nur gegen das Schein-Board
    #[test]
    fn lathe_start_asks_first() {
        let tx = en();
        let mut link = Link::default();
        let (rd, wr, got) = board();
        link.attach(rd, wr);
        let mut r = Runner::default();
        frames(&mut r, &mut link, &tx, &|_, l| l.state == "Idle" && l.firmware.is_some() && l.wpos.is_some());
        let job_sent = || got.lock().unwrap().iter().any(|l| l.starts_with("G0 X10"));
        let read = || got.lock().unwrap().iter().any(|l| l == "$$");
        let inp = LoadIn { text: JOB, name: "x", mode: "lathe", print: "p".into(), s_max: 1000.0, spin: spindlestart::Setting::default(), rotary: false, step: 0 };
        assert!(r.load(&mut link, inp, &tx).1.is_some());
        // Klick: nur die Frage
        assert!(r.click(&mut link, "p", None, Instant::now(), &tx).is_empty());
        assert!(matches!(r.pending, Some(Pending { phase: Phase::LatheAsk, .. })));
        for _ in 0..10 {
            assert!(r.tick(&mut link, &|| "p".into(), Instant::now(), &tx).is_empty());
            let _ = link.poll(&tx);
        }
        assert!(!read() && !job_sent());
        // Abbrechen: nichts
        assert_eq!(r.cancel(&mut link, &tx), vec![tx.t("scl.cancelled")]);
        assert!(!r.busy() && !read());
        // Stopp während der Frage: ein gestoppter Ablauf bleibt gestoppt
        assert!(r.click(&mut link, "p", None, Instant::now(), &tx).is_empty());
        let _ = link.stop();
        assert_eq!(r.tick(&mut link, &|| "p".into(), Instant::now(), &tx), vec![tx.t("scl.cancelled")]);
        assert!(r.lathe_ok(&mut link, "p", Instant::now(), &tx).is_empty());
        assert!(!read() && !job_sent());
        frames(&mut r, &mut link, &tx, &|_, l| l.state == "Idle");
        // Ja: $$ lesen, dann senden
        assert!(r.click(&mut link, "p", None, Instant::now(), &tx).is_empty());
        assert!(r.lathe_ok(&mut link, "p", Instant::now(), &tx).is_empty());
        assert!(matches!(r.pending, Some(Pending { phase: Phase::Reading { .. }, .. })));
        let out = frames(&mut r, &mut link, &tx, &|r, l| !r.busy() && l.last_done.is_some());
        assert!(read() && job_sent(), "{out:?}");
    }

    #[test]
    fn start_sends_the_job_only_after_the_checklist() {
        let tx = en();
        let mut link = Link::default();
        let (rd, wr, got) = board();
        link.attach(rd, wr);
        let mut r = Runner::default();
        frames(&mut r, &mut link, &tx, &|_, l| l.state == "Idle" && l.firmware.is_some() && l.wpos.is_some());
        let job_sent = || got.lock().unwrap().iter().any(|l| l.starts_with("G0 X10"));

        // Laden schickt nichts
        let inp = LoadIn { text: JOB, name: "x", mode: "mill", print: "p".into(), s_max: 1000.0, spin: spindlestart::Setting::default(), rotary: false, step: 0 };
        let (out, text) = r.load(&mut link, inp, &tx);
        assert!(text.is_some(), "{out:?}");
        std::thread::sleep(Duration::from_millis(100));
        assert!(!job_sent());

        // Start: erst $$ lesen (ohne zu warten), dann die Liste – noch immer nichts vom Job
        let t0 = Instant::now();
        assert_eq!(r.click(&mut link, "p", None, t0, &tx), Vec::<String>::new());
        assert!(matches!(r.pending, Some(Pending { phase: Phase::Reading { .. }, .. })));
        let out = frames(&mut r, &mut link, &tx, &|r, _| matches!(r.pending, Some(Pending { phase: Phase::Checklist { .. }, .. })));
        // weiter ging es mit dem „ok“ auf $$, nicht erst nach der Frist
        assert!(t0.elapsed() < READ_WAIT / 2, "{:?}", t0.elapsed());
        assert!(got.lock().unwrap().iter().any(|l| l == "$$"));
        assert_eq!(link.settings.get("$130").map(String::as_str), Some("300.000"));
        assert!(!out.iter().any(|l| l.starts_with("$130")), "quiet read: {out:?}");
        assert!(!out.iter().any(|l| l.starts_with("⛔")), "{out:?}");
        for _ in 0..20 {
            assert!(r.tick(&mut link, &|| "p".into(), Instant::now(), &tx).is_empty());
            let _ = link.poll(&tx);
        }
        assert!(!job_sent() && link.job.is_none());
        // nicht alles abgehakt: „Starten“ tut nichts
        assert!(r.confirm(&mut link, "p", &tx).is_empty());
        assert!(!job_sent() && r.busy());
        if let Some(Pending { phase: Phase::Checklist { ticks, .. }, .. }) = r.pending.as_mut() {
            ticks.iter_mut().for_each(|t| *t = true);
        }
        let out = r.confirm(&mut link, "p", &tx);
        assert_eq!(out, vec![tx.tv("m.jobStarted", &[("n", "9".into())])]);
        frames(&mut r, &mut link, &tx, &|_, l| l.last_done.is_some());
        let lines = got.lock().unwrap().clone();
        let at = lines.iter().position(|l| l == "G21 G90").expect("job sent");
        assert_eq!(lines[at..at + 9].to_vec(), job_lines(JOB));
        assert_eq!(r.numbers(&link), Some((9, 9, false)));

        // ein Stopp, während $$ unterwegs ist, beendet den Start; ebenso bei offener Liste
        let before = got.lock().unwrap().len();
        assert!(r.click(&mut link, "p", None, Instant::now(), &tx).is_empty());
        let _ = link.stop();
        assert!(r.tick(&mut link, &|| "p".into(), Instant::now(), &tx).is_empty());
        assert!(!r.busy());
        let _ = r.click(&mut link, "p", None, Instant::now(), &tx);
        frames(&mut r, &mut link, &tx, &|r, _| matches!(r.pending, Some(Pending { phase: Phase::Checklist { .. }, .. })));
        if let Some(Pending { phase: Phase::Checklist { ticks, .. }, .. }) = r.pending.as_mut() {
            ticks.iter_mut().for_each(|t| *t = true);
        }
        let _ = link.stop();
        assert_eq!(r.confirm(&mut link, "p", &tx), vec![tx.t("scl.cancelled")]);
        std::thread::sleep(Duration::from_millis(100));
        let after: Vec<String> = got.lock().unwrap()[before..].to_vec();
        assert!(after.iter().all(|l| l == "$$" || l == "$G"), "{after:?}");

        // Einstellung "0": keine Liste, gleich gesendet
        let _ = r.click(&mut link, "p", Some("0".into()), Instant::now(), &tx);
        let out = frames(&mut r, &mut link, &tx, &|r, _| !r.busy());
        assert!(out.contains(&tx.tv("m.jobStarted", &[("n", "9".into())])), "{out:?}");
        link.close_blocking();
    }

    /// Teil liegt schief: gesendet wird der gedrehte Auftrag, die Checkliste sagt es, und Fortsetzen geht nur mit demselben Winkel
    #[test]
    fn a_crooked_part_turns_the_job_at_the_start() {
        use crate::fakegrbl::Board;
        let tx = en();
        let (b, rd, wr) = Board::start([-280.0, -180.0, -5.0], [-290.0, -190.0, -20.0], Box::new(|_| false));
        let mut link = Link::default();
        link.attach(rd, wr);
        let mut r = Runner::default();
        frames(&mut r, &mut link, &tx, &|_, l| l.state == "Idle" && l.firmware.is_some() && l.wpos.is_some());
        let inp = |mode, rotary| LoadIn { text: JOB, name: "x", mode, print: "p".into(), s_max: 1000.0, spin: spindlestart::Setting::default(), rotary, step: 0 };
        assert!(r.load(&mut link, inp("mill", false), &tx).1.is_some());
        r.turn = 10.0;
        // ohne Liste gleich gesendet: Punkt (10, 10) um 10° gedreht = (8.112, 11.585), (20, 10) = (17.960, 13.321)
        let _ = r.click(&mut link, "p", Some("0".into()), Instant::now(), &tx);
        let out = frames(&mut r, &mut link, &tx, &|r, l| !r.busy() && l.last_done.is_some());
        assert!(out.contains(&r.turn_text(&tx)), "{out:?}");
        let sent = b.lines();
        let at = sent.iter().position(|l| l == "G21 G90").expect("job sent");
        let want = ["G21 G90", "G0 Z5", "G0 X8.112 Y11.585", "M3 S10000", "G1 Z-1 F100", "G1 X17.96 Y13.321 F300", "G0 Z5", "M5", "M30"];
        assert_eq!(sent[at..at + 9].to_vec(), want.map(String::from).to_vec());
        // das geladene Programm bleibt, wie es ist, und das Fadenkreuz steht in der Zeichnung auf (10, 10)
        assert_eq!(*r.job.as_ref().unwrap().lines, job_lines(JOB));
        let p = r.drawn([8.112, 11.585, 1.0]);
        assert!((p[0] - 10.0).abs() < 1e-3 && (p[1] - 10.0).abs() < 1e-3 && p[2] == 1.0, "{p:?}");
        // Bearbeiten während des Laufs geht dann nicht
        assert!(r.sent_comp);

        // mit einem anderen Winkel weitermachen: abgelehnt, nichts gesendet
        r.turn = 4.0;
        let n = b.lines().len();
        let mut out = r.resume_click(&mut link, "p", 5, Instant::now(), &tx);
        out.extend(frames(&mut r, &mut link, &tx, &|r, _| !r.busy()));
        assert!(out.iter().any(|l| *l == tx.tv("turn.resumeDiff", &[("a", "10.00".into()), ("b", "4.00".into())])), "{out:?}");
        assert!(b.lines()[n..].iter().all(|l| l == "$$" || l == "$G" || l.starts_with('<')), "{:?}", &b.lines()[n..]);
        // mit demselben: der Rest ist genauso gedreht
        r.turn = 10.0;
        let n = b.lines().len();
        let mut out = r.resume_click(&mut link, "p", 5, Instant::now(), &tx);
        out.extend(frames(&mut r, &mut link, &tx, &|r, l| !r.busy() && l.last_done.is_some()));
        assert!(b.lines()[n..].iter().any(|l| l == "G1 X17.96 Y13.321 F300"), "{out:?} {:?}", &b.lines()[n..]);

        // Drehachse: kein Start; Drehbank: der Winkel gilt dort nicht
        let l = |r: &Runner, p: &str| r.turned(r.job.as_ref().unwrap(), &job_lines(JOB), 0, p, &tx);
        assert_eq!(l(&r, "ruida").unwrap_err(), tx.tv("turn.refused", &[("e", tx.t("turn.errProto"))]));
        assert!(l(&r, "marlin").unwrap().is_some());
        assert!(r.load(&mut link, inp("mill", true), &tx).1.is_some());
        assert_eq!(l(&r, "grbl").unwrap_err(), tx.tv("turn.refused", &[("e", tx.t("turn.errRound"))]));
        assert!(r.load(&mut link, inp("lathe", false), &tx).1.is_some());
        assert_eq!(l(&r, "grbl"), Ok(None));
        // eine Zeile, die sich nicht drehen lässt: Meldung mit ihrer Nummer
        assert!(r.load(&mut link, inp("mill", false), &tx).1.is_some());
        let e = r.turned(r.job.as_ref().unwrap(), &job_lines("G21 G90\nG92 X0"), 0, "grbl", &tx).unwrap_err();
        assert_eq!(e, tx.tv("turn.refused", &[("e", tx.tv("turn.errOffset", &[("n", "2".into())]))]));
        link.close_blocking();
    }

    /// Gedreht wird vor der Grenzen-Prüfung: ein Auftrag, der gerade noch passt, darf gedreht nicht über den Rand
    #[test]
    fn limits_are_checked_on_the_turned_job() {
        use crate::fakegrbl::Board;
        let tx = en();
        // Nullpunkt 40 mm vom linken Rand (Arbeitsraum 300 × 200, Maschine −300…0)
        let (b, rd, wr) = Board::start([-255.0, -180.0, -5.0], [-260.0, -190.0, -20.0], Box::new(|_| false));
        let mut link = Link::default();
        link.attach(rd, wr);
        let mut r = Runner::default();
        frames(&mut r, &mut link, &tx, &|_, l| l.state == "Idle" && l.firmware.is_some() && l.wpos.is_some());
        // 180 nach hinten: um 15° gedreht läge das Ende 46,6 mm links vom Nullpunkt, also über dem Rand
        let text = "G21 G90\nG0 Z5\nG0 X0 Y180\nM30";
        let inp = LoadIn { text, name: "x", mode: "mill", print: "p".into(), s_max: 1000.0, spin: spindlestart::Setting::default(), rotary: false, step: 0 };
        assert!(r.load(&mut link, inp, &tx).1.is_some());
        r.turn = 15.0;
        let _ = r.click(&mut link, "p", Some("0".into()), Instant::now(), &tx);
        // die Rückfrage nennt den Rand, gesendet ist noch nichts
        let out = frames(&mut r, &mut link, &tx, &|r, _| matches!(r.pending, Some(Pending { phase: Phase::LimitAsk { .. }, .. })));
        assert!(out.iter().any(|l| l.starts_with('⛔') && l.contains("6.59")), "{out:?}");
        assert!(!b.lines().iter().any(|l| l.starts_with("G0 ")), "{:?}", b.lines());
        assert!(r.drop_pending(&mut link));
        // gerade passt er
        r.turn = 0.0;
        let _ = r.click(&mut link, "p", Some("0".into()), Instant::now(), &tx);
        let out = frames(&mut r, &mut link, &tx, &|r, l| !r.busy() && l.last_done.is_some());
        assert!(b.lines().contains(&"G0 X0 Y180".to_string()), "{out:?}");
        link.close_blocking();
    }

    /// Koordinatensystem vor dem Start (wcs_ensure_for_job): gewählt, aber nicht eingestellt → kein Start; G55 → Hinweis
    #[test]
    fn wcs_ensure_like_the_app() {
        let tx = en();
        assert_eq!(wcs_ensure("", "", &tx), Ok(None));
        assert_eq!(wcs_ensure("G54", "", &tx), Ok(None));
        assert_eq!(wcs_ensure("G55", "G55", &tx), Ok(Some(tx.tv("wcs.jobIn", &[("w", "G55".into())]))));
        assert_eq!(wcs_ensure("G56", "", &tx), Ok(Some(tx.tv("wcs.jobIn", &[("w", "G56".into())]))));
        assert_eq!(wcs_ensure("G54", "G55", &tx), Err(tx.tv("wcs.notSure", &[("w", "G55".into())])));
        assert_eq!(wcs_ensure("", "G55", &tx), Err(tx.tv("wcs.notSure", &[("w", "G55".into())])));
    }

    /// Nach einem Reset steht die Steuerung wieder auf G54, gewählt war G55: Start liest $$, dann $G, stellt G55 wieder
    /// ein, liest nach – und erst dann kommt der Job (Schein-GRBL aus fakegrbl.rs)
    #[test]
    fn start_sets_the_chosen_wcs_again_first() {
        use crate::fakegrbl::Board;
        let tx = en();
        let (b, rd, wr) = Board::start([-280.0, -180.0, -5.0], [-290.0, -190.0, -20.0], Box::new(|_| false));
        let mut link = Link::default();
        link.attach(rd, wr);
        let mut r = Runner::default();
        frames(&mut r, &mut link, &tx, &|_, l| l.state == "Idle" && l.firmware.is_some() && l.wpos.is_some());
        link.watch.note_manual_line("G55");
        let inp = LoadIn { text: JOB, name: "x", mode: "mill", print: "p".into(), s_max: 1000.0, spin: spindlestart::Setting::default(), rotary: false, step: 0 };
        assert!(r.load(&mut link, inp, &tx).1.is_some());
        assert!(r.click(&mut link, "p", Some("0".into()), Instant::now(), &tx).is_empty());
        let out = frames(&mut r, &mut link, &tx, &|r, l| !r.busy() && l.last_done.is_some());
        let lines = b.lines();
        let mut want: Vec<String> = ["$$", "$G", "G55", "$G"].iter().map(|s| s.to_string()).collect();
        want.extend(job_lines(JOB));
        assert_eq!(lines, want, "{out:?}");
        assert!(out.contains(&tx.tv("wcs.restored", &[("w", "G55".into()), ("from", "G54".into())])), "{out:?}");
        assert!(out.contains(&tx.tv("wcs.jobIn", &[("w", "G55".into())])), "{out:?}");
        link.close_blocking();
    }

    /// Zeile wählen wie resh.rs: gerundet, 1 … alle − 1; leeres/0-Feld = Zeile 2
    #[test]
    fn resume_line_like_the_app() {
        assert_eq!(resume_clamp(10, 0.0), 1);
        assert_eq!(resume_clamp(10, 4.5), 5);
        assert_eq!(resume_clamp(10, 4.4), 4);
        assert_eq!(resume_clamp(10, 99.0), 9);
        assert_eq!(resume_clamp(1, 5.0), 0);
        assert_eq!(resume_line_of(10, ""), 1);
        assert_eq!(resume_line_of(10, "0"), 1);
        assert_eq!(resume_line_of(10, "6"), 5);
        assert_eq!(resume_line_of(10, "abc"), 1);
    }

    /// Bohrzyklen umgewandelt: Fortsetzen ab Original-Zeile 3 beginnt bei der ersten neuen Zeile dieser Zeile, und die
    /// Herkunft jeder gesendeten Zeile zeigt auf die Original-Zeilen (Fortschritt und Abbruch-Zeile wie die App)
    #[test]
    fn resume_maps_expanded_cycles() {
        let tx = en();
        let text = "G90 G21\nG0 Z10\nG98 G81 X5 Y6 Z-3 R2 F100\nX15\nG80\nG0 X0 Y0";
        let mut r = Runner::default();
        let mut link = Link::default();
        let inp = LoadIn { text, name: "x", mode: "mill", print: "p".into(), s_max: 1000.0, spin: spindlestart::Setting::default(), rotary: false, step: 0 };
        assert!(r.load(&mut link, inp, &tx).1.is_some());
        let job = r.job.clone().unwrap();
        let o = job.origin.clone().expect("expanded");
        let at = o.iter().position(|v| *v >= 3).unwrap();
        let plan = jobresume::build_resume(&job.send, at as f64, "mill", "G54").ok().unwrap();
        let res = resumed(&job, 3, "G54", &tx).ok().unwrap();
        let mut want = plan.pre.clone();
        want.extend(plan.rest.clone());
        assert_eq!(res.send, want);
        assert_eq!(res.pre, plan.pre.len());
        assert!(res.origin[..res.pre].iter().all(|v| *v == 3));
        assert_eq!(*res.origin.last().unwrap(), 5);
        // von vorn: alles, ohne Vorspann
        let all = resumed(&job, 0, "", &tx).ok().unwrap();
        assert_eq!((all.send, all.pre), (job.send.to_vec(), 0));
        // Fortsetzen nach einem Versatz: abgelehnt mit dem Text der App
        let mut j2 = job.clone();
        j2.lines = lines("G21 G90\nG92 X0\nG1 X5 F100\nG1 X6").into();
        j2.send = j2.lines.clone();
        j2.origin = None;
        let e = resumed(&j2, 2, "", &tx).err().unwrap();
        assert!(e.contains(&tx.tv("res.errOffset", &[("n", "2".into())])) || e == tx.tv("res.errOffset", &[("n", "2".into())]), "{e}");
    }

    /// Plasma: Vorschau und Senden rechnen dasselbe, mitten in der Kontur mit neuem Messen und Einstich
    #[test]
    fn plasma_goes_on_in_the_middle_of_a_cut() {
        let tx = en();
        let text = "G21\nG90\nG0 Z20\nG0 X10 Y10\nG91 G38.2 Z-40 F300\nG90\nG92 Z0\nG0 Z3.8\nM3 S1000\nG4 P0.5\nG1 Z1.5 F600\nG1 F2500\nG1 X60 Y10\nG1 X60 Y60\nM5\nG0 Z20\nM30";
        let mut j = job("plasma", text);
        // so weit wie bisher ging es nie: der Brenner brennt, und das Programm misst
        assert_eq!(jobresume::build_resume(&j.lines, 12.0, "plasma", "G54").err().unwrap().0, "res.errOffset");
        j.at.along = 20.0;
        let r = resumed(&j, 12, "G54", &tx).ok().unwrap();
        assert_eq!(r.pre, r.origin.iter().filter(|&&i| i == 12).count() - 1);
        assert_eq!((r.send[r.pre].as_str(), r.origin.len()), ("G1 X60 Y10", r.send.len()));
        assert!(r.send[..r.pre].iter().any(|l| l == "G0 X30 Y14") && r.send[..r.pre].iter().any(|l| l.contains("G38.2")), "{:?}", r.send);
        let (shown, warn) = resume_preview(&j, 12, "G54", &tx).unwrap();
        assert!(warn.is_empty() && shown.starts_with(&r.send[..r.pre].join("\n")), "{shown}");
        // beim Fräsen bleibt es bei der alten Regel
        assert!(plasma_plan(&j.lines, &job("mill", text), 12, "G54", &tx).unwrap().is_none());
    }

    /// Fortsetzen gegen das Schein-GRBL: Klick liest $$ und $G, sendet genau Vorspann + Rest von jobresume.rs (ohne
    /// Checkliste), meldet res.started; ein Stopp vorher beendet alles; Drehbank nie
    #[test]
    fn resume_sends_the_plan_without_checklist() {
        use crate::fakegrbl::Board;
        let tx = en();
        let (b, rd, wr) = Board::start([-280.0, -180.0, -5.0], [-290.0, -190.0, -20.0], Box::new(|_| false));
        let mut link = Link::default();
        link.attach(rd, wr);
        let mut r = Runner::default();
        frames(&mut r, &mut link, &tx, &|_, l| l.state == "Idle" && l.firmware.is_some() && l.wpos.is_some());
        let inp = LoadIn { text: JOB, name: "x", mode: "mill", print: "p".into(), s_max: 1000.0, spin: spindlestart::Setting::default(), rotary: false, step: 0 };
        assert!(r.load(&mut link, inp, &tx).1.is_some());
        // Stopp direkt nach dem Klick: nichts vom Job
        assert!(r.resume_click(&mut link, "p", 5, Instant::now(), &tx).is_empty());
        let _ = link.stop();
        frames(&mut r, &mut link, &tx, &|r, l| !r.busy() && l.state == "Idle");
        assert!(b.lines().iter().all(|l| l == "$$" || l == "$G" || l.starts_with('<')), "{:?}", b.lines());
        let before = b.lines().len();
        // Checkliste an ("1"): beim Fortsetzen trotzdem keine
        assert!(r.resume_click(&mut link, "p", 5, Instant::now(), &tx).is_empty());
        if let Some(p) = r.pending.as_mut() {
            p.checklist = Some("1".into());
        }
        let out = frames(&mut r, &mut link, &tx, &|r, l| !r.busy() && l.last_done.is_some());
        let plan = jobresume::build_resume(&job_lines(JOB), 5.0, "mill", "G54").ok().unwrap();
        let mut want: Vec<String> = vec!["$$".into(), "$G".into()];
        want.extend(plan.pre.clone());
        want.extend(plan.rest.clone());
        assert_eq!(b.lines()[before..].to_vec(), want, "{out:?}");
        assert!(out.contains(&tx.tv("res.started", &[("n", "6".into()), ("pre", plan.pre.len().to_string())])), "{out:?}");
        // Fortschritt in Zeilen des geladenen Jobs
        assert_eq!(r.numbers(&link), Some((9, 9, false)));
        link.close_blocking();
        // Drehbank: nie
        let mut r = Runner::default();
        let mut link = Link::default();
        let inp = LoadIn { text: JOB, name: "x", mode: "lathe", print: "p".into(), s_max: 1000.0, spin: spindlestart::Setting::default(), rotary: false, step: 0 };
        assert!(r.load(&mut link, inp, &tx).1.is_some());
        assert_eq!(r.resume_click(&mut link, "p", 5, Instant::now(), &tx), vec![tx.t("lathe.noResume")]);
        assert_eq!(r.resume_open(&link, &tx).err(), Some(tx.t("lathe.noResume")));
    }

    /// Issue #26: „Fortsetzen“ schlägt nie eine Stelle vor dem letzten Werkzeugwechsel vor (sonst führe das neue Werkzeug die
    /// letzten Bahnen des alten nach), sagt immer, welches Werkzeug stecken muss, und kennt die Wechsel als Sprungziele
    #[test]
    fn resume_never_goes_back_before_the_tool_change() {
        use crate::fakegrbl::Board;
        let tx = en();
        let mut g = String::from("(tool: End mill 6, diameter 6.0 mm)\nG21 G90\nG0 Z5\nM3 S10000\n");
        (0..12).for_each(|i| g += &format!("G1 X{} Y1 F3000\n", 10 + i));
        g += "G0 Z5\nM5\nM0 (TOOL CHANGE 2: insert V-bit, diameter 3.0 mm, re-zero Z)\nM3 S9000\nG0 X5 Y5\n";
        (0..12).for_each(|i| g += &format!("G1 X{} Y9 F300\n", 20 + i % 10));
        g += "G0 Z5\nM5\nM30";
        let m0 = job_lines(&g).iter().position(|l| l.starts_with("M0")).unwrap();
        let (b, rd, wr) = Board::start([-280.0, -180.0, -5.0], [-290.0, -190.0, -20.0], Box::new(|_| false));
        let mut link = Link::default();
        link.attach(rd, wr);
        let mut r = Runner::default();
        frames(&mut r, &mut link, &tx, &|_, l| l.state == "Idle" && l.firmware.is_some() && l.wpos.is_some());
        let inp = LoadIn { text: &g, name: "x", mode: "mill", print: "p".into(), s_max: 1000.0, spin: spindlestart::Setting::default(), rotary: false, step: 0 };
        assert!(r.load(&mut link, inp, &tx).1.is_some());
        let job = r.job.clone().unwrap();
        assert_eq!(job.marks, vec![(m0, "TOOL CHANGE 2: insert V-bit, diameter 3.0 mm, re-zero Z".to_string())]);
        let warned = |line: usize, text: &str| resume_preview(&job, line, "G54", &tx).unwrap().1.iter().any(|w| w.contains(text));
        assert!(warned(5, "End mill 6, Ø 6 mm") && warned(m0, "V-bit") && warned(m0 + 5, "V-bit"));
        let stop = |r: &mut Runner, link: &mut Link| {
            link.stop().unwrap();
            frames(r, link, &tx, &|_, l| l.last_done.is_some());
            let _ = link.send("$X");
            frames(r, link, &tx, &|_, l| l.state == "Idle" && l.job.is_none());
            std::thread::sleep(Duration::from_millis(300));
            frames(r, link, &tx, &|_, l| l.state == "Idle" && l.alarm.is_none());
        };
        // am Wechsel gestoppt: genau dort weiter – kein Schnitt, keine Spindel, dann fragt er wieder nach dem Werkzeug
        b.sim.lock().unwrap().speed = 50.0;
        assert!(r.click(&mut link, "p", Some("0".into()), Instant::now(), &tx).is_empty());
        frames(&mut r, &mut link, &tx, &|_, l| l.tool_change.is_some());
        stop(&mut r, &mut link);
        let d = r.resume_open(&link, &tx).unwrap();
        assert_eq!((d.line, d.near, d.abort, d.at_change), (m0, Some(m0), Some(m0), true));
        let before = b.lines().len();
        assert!(r.resume_click(&mut link, "p", d.line, Instant::now(), &tx).is_empty());
        frames(&mut r, &mut link, &tx, &|_, l| l.tool_change.is_some());
        let sent = b.lines()[before..].to_vec();
        assert!(!sent.iter().any(|l| l.starts_with("G1 X") || l.starts_with("M3")), "{sent:?}");
        // gewechselt und kurz danach gestoppt: höchstens bis direkt hinter den Wechsel zurück
        link.resume().unwrap();
        b.sim.lock().unwrap().speed = 1.0;
        frames(&mut r, &mut link, &tx, &|r, l| r.numbers(l).is_some_and(|n| n.0 > m0 + 3));
        stop(&mut r, &mut link);
        let d = r.resume_open(&link, &tx).unwrap();
        assert_eq!((d.line, d.at_change), (m0 + 1, false));
        // dort fortgesetzt und gleich wieder gestoppt: dieser Lauf hat keinen Wechsel gesehen, die Grenze bleibt
        assert!(r.resume_click(&mut link, "p", d.line, Instant::now(), &tx).is_empty());
        frames(&mut r, &mut link, &tx, &|r, l| !r.busy() && l.state == "Run");
        stop(&mut r, &mut link);
        assert_eq!(r.resume_open(&link, &tx).unwrap().line, m0 + 1);
        link.close_blocking();
    }

    /// Nachmessen gegen Wärmegang ist kein Werkzeugwechsel: kein Sprungziel, und das Werkzeug davor wird genannt
    #[test]
    fn re_measuring_is_not_a_tool_change() {
        let tx = en();
        let mut r = Runner::default();
        let mut link = Link::default();
        let text = "G21 G90\nG1 X1 F100\nM6 T2\nG1 X2\nM0 (Re-measure tool - thermal drift)\nG1 X3\nG1 X4";
        let inp = LoadIn { text, name: "x", mode: "mill", print: "p".into(), s_max: 1000.0, spin: spindlestart::Setting::default(), rotary: false, step: 0 };
        assert!(r.load(&mut link, inp, &tx).1.is_some());
        let job = r.job.clone().unwrap();
        assert_eq!(job.marks, vec![(2, "M6 T2".to_string())]);
        assert_eq!(resume_tool(&job, 5, &tx), Some(tx.tv("res.toolNote", &[("note", "M6 T2".into())])));
        assert_eq!(resume_tool(&job, 1, &tx), Some(tx.tv("res.firstTool", &[("tool", "1".into())])));
    }

    #[test]
    fn progress_like_the_app() {
        let tx = en();
        assert_eq!(progress_text(None, &tx), tx.t("rp.noJob"));
        assert_eq!(progress_text(Some((0, 0, false)), &tx), tx.t("rp.noJob"));
        assert_eq!(progress_text(Some((0, 340, false)), &tx), "0 / 340 (0%)");
        assert_eq!(progress_text(Some((12, 340, true)), &tx), format!("12 / 340 (4%) · {}", tx.t("rp.pause")));
        assert_eq!(progress_share(Some((5, 10, false))), Some(0.5));
        assert_eq!(progress_share(Some((5, 0, false))), None);
    }

    #[test]
    fn fingerprint_ignores_the_save_time_but_not_edits() {
        let mut p = Project::parse(r#"{"format":"cnc-craft-project","shapes":[{"type":"circle","x":1,"y":1,"w":5,"h":5}],"saved":"a"}"#).ok().unwrap();
        let a = fingerprint(&p);
        p.data.insert("saved".into(), "b".into());
        assert_eq!(fingerprint(&p), a);
        // ausgeblendete, gesperrte und blasse Ebenen ändern am Auftrag nichts
        p.data.insert(crate::laserview::KEY.into(), json!([{ "id": "L1", "hidden": true }]));
        assert_eq!(fingerprint(&p), a);
        p.data.insert(crate::drawlayers::KEY.into(), json!([{ "id": "e", "name": "E" }]));
        let b = fingerprint(&p);
        assert_ne!(b, a);
        crate::drawlayers::set_fade(&mut p, "e", 40);
        assert_eq!((p.data[crate::drawlayers::KEY][0]["opacity"].as_u64(), fingerprint(&p)), (Some(40), b));
        p.data.remove(crate::drawlayers::KEY);
        p.shapes_mut()[0]["x"] = json!(2);
        assert_ne!(fingerprint(&p), a);
    }
}
