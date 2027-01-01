//! LANGE PLATTE (Fräse) im Probestück – wie src-ui/longh.rs (Ablauf) und src-ui/long.rs (Fenster) der App.
//!
//! Das fertige Programm der Zeichnung wird in Abschnitte geteilt; nach jedem Abschnitt wird die Platte um einen festen
//! Weg verschoben, zwei Passstifte im Opferbrett halten sie genau. Geteilt wird mit core/src/longboard.rs
//! (unverändert eingebunden); hier: Startwerte (Stifte, Verschub, Werkzeug für die Löcher), Hinweise, die Teilprogramme
//! mit Kopf, Stiftlöchern und Ende, das Bild, Laden als Auftrag und Speichern (auch für eine andere Steuerung).
//! Jeder Abschnitt wird einzeln geladen oder gespeichert; gestartet wird nichts, die Zeichnung bleibt unverändert.
use crate::gcode::{self, ActivePost, Job};
use crate::jobtext::{ascii, fill, js_string};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::longboard::{self as lb, Bounds, HoleTool, LongOpts, Section, SplitProgram, XY};
use crate::project::Project;
use crate::settings::Settings;
use crate::texts::{plain, Texts};
use crate::{theme, App};
use eframe::egui::{self, Color32, RichText, Stroke};
use serde_json::{json, Value};

/// gespeicherte Werte des Fensters (wie in der App)
pub const KEY: &str = "cnc_craft_longboard";
const SAFE_Z: f64 = 5.0;
/// Eintauchen, wenn das Werkzeug keinen Wert hat (DEFAULT_PLUNGE in toolLibrary.ts)
const DEFAULT_PLUNGE: f64 = 300.0;
const COL: [[u8; 3]; 6] = [[0x36, 0xb3, 0xff], [0x34, 0xd1, 0x7b], [0xff, 0xd2, 0x3c], [0xc0, 0x3c, 0xe0], [0xff, 0x9a, 0x3c], [0x7f, 0xf3, 0xff]];

/// Feld im Fenster (Kennung der App), Wert, kleinster und größter gültiger Wert, Text, Hinweis
pub const FIELDS: [(&str, &str, f64, f64, &str, &str); 9] = [
    ("lb-shift", "shift", 1.0, 10000.0, "long.shift", "long.shiftTip"),
    ("lb-start", "start", 0.0, 2000.0, "long.start", "long.startTip"),
    ("lb-overlap", "overlap", 0.5, 50.0, "long.overlap", "long.overlapTip"),
    ("lb-pind", "pinD", 1.0, 30.0, "long.pinD", ""),
    ("lb-pa", "pa", 0.0, 10000.0, "long.pinAlong", "long.pinAlongTip"),
    ("lb-p1", "p1", -1000.0, 10000.0, "long.pin1", ""),
    ("lb-p2", "p2", -1000.0, 10000.0, "long.pin2", ""),
    ("lb-thick", "thick", 0.5, 200.0, "long.thick", ""),
    ("lb-spoil", "spoil", 1.0, 60.0, "long.spoil", "long.spoilTip"),
];

/// Werte des Fensters (o in longh.rs)
#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub axis: String,
    pub start: f64,
    pub shift: f64,
    pub overlap: f64,
    pub pin_d: f64,
    pub p1: f64,
    pub p2: f64,
    pub pa: f64,
    pub thick: f64,
    pub spoil: f64,
    pub tool: String,
}

impl Opts {
    fn get(&self, k: &str) -> f64 {
        match k {
            "start" => self.start,
            "shift" => self.shift,
            "overlap" => self.overlap,
            "pinD" => self.pin_d,
            "p1" => self.p1,
            "p2" => self.p2,
            "pa" => self.pa,
            "thick" => self.thick,
            "spoil" => self.spoil,
            _ => f64::NAN,
        }
    }
    fn set(&mut self, k: &str, v: f64) {
        match k {
            "start" => self.start = v,
            "shift" => self.shift = v,
            "overlap" => self.overlap = v,
            "pinD" => self.pin_d = v,
            "p1" => self.p1 = v,
            "p2" => self.p2 = v,
            "pa" => self.pa = v,
            "thick" => self.thick = v,
            "spoil" => self.spoil = v,
            _ => {}
        }
    }
    /// wie JSON.stringify(o) in der App (für den Vergleich)
    #[cfg(test)]
    fn to_json(&self) -> Value {
        gcode::js_roundtrip(json!({ "axis": self.axis, "start": self.start, "shift": self.shift, "overlap": self.overlap, "pinD": self.pin_d,
            "p1": self.p1, "p2": self.p2, "pa": self.pa, "thick": self.thick, "spoil": self.spoil, "tool": self.tool }))
    }
}

/// Wie das Programm einer Zeile entsteht
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Make {
    Spoil,
    Sec(usize),
}

/// Eine Zeile der Liste (Texte wie gespeichert; im Fenster ohne <b>)
#[derive(Clone, Debug)]
pub struct Row {
    pub label: String,
    pub info: String,
    pub ok: bool,
    pub file: String,
    pub make: Make,
}

/// Steuerung beim Speichern (postCtx in withPost): fremde Steuerung, Werkzeug-Tabelle
#[derive(Clone, Copy, Default)]
struct Ctx {
    foreign: bool,
    table: bool,
}

/// Zahl wie `v || d` in JavaScript
fn or_num(v: Option<&Value>, d: f64) -> f64 {
    match v.and_then(Value::as_f64) {
        Some(x) if x != 0.0 && !x.is_nan() => x,
        _ => d,
    }
}
fn num(v: &Value, k: &str) -> f64 {
    crate::jobtext::js_number(v.get(k))
}
fn s_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
/// `+v.toFixed(1)`
fn fx1(v: f64) -> f64 {
    to_fixed(v, 1).parse().unwrap_or(f64::NAN)
}
/// Zeile beginnt mit einem der Befehle und dann kein Wortzeichen (/^M0?[34]\b/)
fn starts_code(s: &str, codes: &[&str]) -> bool {
    codes.iter().any(|c| s.strip_prefix(c).is_some_and(|r| !r.starts_with(|ch: char| ch.is_ascii_alphanumeric() || ch == '_')))
}
/// cutDiameter in toolLibrary.ts
fn cut_diameter(t: &Value) -> f64 {
    let d = num(t, "diameter");
    if ["vbit", "chamfer", "countersink", "drill", "spotdrill", "taper", "roundover", "tslot"].contains(&s_of(t, "type")) {
        return d;
    }
    let wear = t.get("wearOffset").and_then(Value::as_f64).filter(|w| *w != 0.0 && !w.is_nan()).unwrap_or(0.0);
    (d - wear).max(0.01)
}

/// Das offene Fenster: alles, was die App beim Öffnen sammelt, und das letzte Ergebnis
pub struct Long {
    pub o: Opts,
    bounds: Bounds,
    bed: [f64; 2],
    /// Werkzeuge für die Löcher (Bohrer, Schaft- und Radiusfräser)
    pub tools: Vec<Value>,
    /// ganze Bibliothek (getTools; Nummern und Namen beim Wechsel)
    all: Vec<Value>,
    pub max_r: f64,
    lines: Vec<String>,
    warnings: Vec<String>,
    had_zones: bool,
    tool_prefix: String,
    /// die Zeichnung und die Einstellungen ohne Nachmessen (für das Programm einer fremden Steuerung, wie wholeNow)
    project: Project,
    settings: Settings,
    /// gespeicherter Wert von KEY (localStorage)
    pub stored: Option<String>,
    pub secs: Vec<Section>,
    parts: Vec<SplitProgram>,
    pub warn: Vec<String>,
    pub ok_all: bool,
    pub rows: Vec<Row>,
}

impl Long {
    /// Öffnen (open in longh.rs): Err = Meldung für das Protokoll (Text wie gespeichert)
    pub fn open(project: &Project, settings: &Settings, tx: &Texts) -> Result<Long, String> {
        if project.bed_mode(project.active) != "mill" {
            return Err(tx.raw("deco.onlyMill"));
        }
        let rotary = crate::gcodesteps::Rotary::load(settings).on;
        let two = project.bed_entry(project.active).and_then(|b| b.get("twoSided")).and_then(crate::twosided::clean_setup).is_some_and(|s| s.on);
        if rotary || two {
            return Err(tx.raw("long.notHere"));
        }
        // ganzes Programm der Zeichnung. Die App gibt die Formen ohne Sperrzonen weiter, aber cam.ts liest die Zonen aus
        // state.shapes – sie gelten also doch (Eilfahrten darüber angehoben, Hinweise); hier genauso: die ganze Zeichnung
        let nz = project.clone();
        let mut st = settings.clone();
        let mut probe = settings.json("cnc_craft_probe").filter(Value::is_object).unwrap_or(json!({}));
        probe["drOn"] = json!(0);
        st.set("cnc_craft_probe", probe.to_string());
        // ganzes Programm ohne Nachmess-Punkte (gehören zum Bett, nicht zur Platte) – wie die App seit 13.12.2026
        // (generateGcodeFull hält drOn für seinen Lauf fest, cam.ts withRunSettings)
        let made = match (Job { project: &nz, settings: &st, tx, grbl: None }).make() {
            Ok(m) => m,
            Err(r) => return Err(tx.tv("nat.gc.refuse", &[("what", r.what(tx))])),
        };
        let Some(full) = made.gcode else {
            return Err(made.warnings.first().cloned().unwrap_or_else(|| tx.raw("gcw.noObjects")));
        };
        let lines: Vec<String> = full.split('\n').map(String::from).collect();
        let bad = lb::unsupported(&lines);
        let bounds = lb::cut_bounds(&lines);
        let (None, Some(bounds)) = (&bad, bounds) else {
            return Err(fill(&tx.raw("long.unsupported"), &[("g", bad.unwrap_or_else(|| "?".into()))]));
        };
        let job = Job { project, settings, tx, grbl: None };
        let (all, active, shapes) = job.tool_library();
        let had_zones = shapes.iter().any(|s| gcode::truthy(s.get("keepOut")));
        let tools: Vec<Value> = all.iter().filter(|x| ["drill", "endmill", "bullnose"].contains(&s_of(x, "type"))).cloned().collect();
        if tools.is_empty() {
            return Err(tx.raw("face.noTool"));
        }
        // größter Fräser-Halbmesser: jede Form und ihre weiteren Bearbeitungen (je mit eigenem Werkzeug)
        let tool_for = |e: &Value| -> Option<&Value> {
            let id = s_of(e, "toolId");
            (!id.is_empty()).then(|| all.iter().find(|t| s_of(t, "id") == id)).flatten().or_else(|| active.map(|i| &all[i])).or(all.first())
        };
        let mut max_r = f64::NEG_INFINITY;
        for s in &shapes {
            let ops = crate::milljob::ops_of(&json!({ "ops": s.get("ops").cloned().unwrap_or(Value::Null) }));
            for e in ops.as_array().into_iter().flatten().chain(std::iter::once(s)) {
                max_r = max_r.max(tool_for(e).map_or(1.5, |t| cut_diameter(t) / 2.0));
            }
        }
        let bed = project.bed;
        let axis = if (bounds.x1 - bounds.x0) / bed[0] > (bounds.y1 - bounds.y0) / bed[1] { "x" } else { "y" };
        let o = Opts { axis: axis.into(), start: 20.0, shift: 0.0, overlap: 5.0, pin_d: 6.0, p1: 0.0, p2: 0.0, pa: 10.0, thick: 18.0, spoil: 10.0, tool: String::new() };
        let gt = ascii(&fill(&tx.gc_raw("gc.tool"), &[("name", "@".into()), ("d", "0".into())]));
        let tool_prefix = gt.split('@').next().unwrap_or("").to_string();
        let stored = settings.get(KEY);
        let mut l = Long {
            o,
            bounds,
            bed,
            tools,
            all,
            max_r,
            lines,
            warnings: made.warnings,
            had_zones,
            tool_prefix,
            project: nz,
            settings: st,
            stored: stored.clone(),
            secs: vec![],
            parts: vec![],
            warn: vec![],
            ok_all: false,
            rows: vec![],
        };
        l.auto_pos();
        // gespeicherte Werte: JSON.parse(localStorage.getItem(KEY) || "{}"), Fehler = Standard
        let s: Option<Value> = serde_json::from_str(stored.as_deref().filter(|s| !s.is_empty()).unwrap_or("{}")).ok().filter(|v: &Value| !v.is_null());
        if let Some(s) = s {
            for k in ["overlap", "pinD", "thick", "spoil"] {
                if let Some(v) = s.get(k).and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0) {
                    l.o.set(k, v);
                }
            }
            if let Some(t) = s.get("tool").and_then(Value::as_str).filter(|t| l.tools.iter().any(|x| s_of(x, "id") == *t)) {
                l.o.tool = t.into();
            }
        }
        l.auto_pos();
        if !l.tools.iter().any(|x| s_of(x, "id") == l.o.tool && l.fits(x)) {
            let drill = l.tools.iter().find(|x| s_of(x, "type") == "drill" && l.fits(x));
            let pick = drill.or_else(|| {
                let mut fit: Vec<&Value> = l.tools.iter().filter(|x| l.fits(x)).collect();
                // sort((a, b) => b.diameter - a.diameter): stabil, größter zuerst
                fit.sort_by(|a, b| num(b, "diameter").partial_cmp(&num(a, "diameter")).unwrap_or(std::cmp::Ordering::Equal));
                fit.first().copied()
            });
            l.o.tool = s_of(pick.unwrap_or(&l.tools[0]), "id").to_string();
        }
        l.compute(tx);
        Ok(l)
    }

    fn x_axis(&self) -> bool {
        self.o.axis == "x"
    }
    fn bed_len(&self) -> f64 {
        if self.x_axis() { self.bed[0] } else { self.bed[1] }
    }
    fn bed_wide(&self) -> f64 {
        if self.x_axis() { self.bed[1] } else { self.bed[0] }
    }
    fn auto_pos(&mut self) {
        let x = self.x_axis();
        let (c0, c1) = if x { (self.bounds.y0, self.bounds.y1) } else { (self.bounds.x0, self.bounds.x1) };
        let off = self.o.pin_d / 2.0 + self.max_r + 4.0;
        self.o.shift = 20f64.max(((self.bed_len() - self.o.start - self.o.overlap - 12.0) / 5.0).floor() * 5.0);
        self.o.pa = 10.0;
        self.o.p1 = fx1(self.o.pin_d.max(c0 - off));
        self.o.p2 = fx1((self.bed_wide() - self.o.pin_d).min(c1 + off));
    }
    pub fn fits(&self, x: &Value) -> bool {
        let d = num(x, "diameter");
        if s_of(x, "type") == "drill" {
            (d - self.o.pin_d).abs() <= 0.05
        } else {
            d <= self.o.pin_d + 0.01
        }
    }
    fn pin_tool(&self) -> &Value {
        self.tools.iter().find(|x| s_of(x, "id") == self.o.tool).unwrap_or(&self.tools[0])
    }
    fn long(&self) -> LongOpts {
        let x = self.x_axis();
        let pins = [self.o.p1, self.o.p2].iter().map(|&c| if x { XY { x: self.o.pa, y: c } } else { XY { x: c, y: self.o.pa } }).collect();
        LongOpts { axis: self.o.axis.clone(), bed: self.bed_len(), start: self.o.start, shift: self.o.shift, overlap: self.o.overlap, pins, pin_d: self.o.pin_d }
    }
    /// gespeicherte Werte (keepVals): der neue Text für KEY
    fn keep_vals(&mut self) -> String {
        let v = gcode::js_roundtrip(json!({ "overlap": self.o.overlap, "pinD": self.o.pin_d, "thick": self.o.thick, "spoil": self.o.spoil, "tool": self.o.tool }));
        let s = v.to_string();
        self.stored = Some(s.clone());
        s
    }

    // ---- was der Nutzer im Fenster tut (window_host in longh.rs); Some = neuer Text für KEY

    /// Zahl in einem Feld: nur gültige Werte zählen (sonst bleibt alles, wie es ist)
    pub fn input(&mut self, field: &str, value: &str, tx: &Texts) -> Option<String> {
        let (_, k, lo, hi, _, _) = FIELDS.iter().find(|f| f.0 == field)?;
        let v = crate::calcnum::typed(value);
        if !v.is_finite() || v < *lo || v > *hi {
            return None;
        }
        self.o.set(k, v);
        let s = self.keep_vals();
        self.compute(tx);
        Some(s)
    }
    /// Richtung: Stifte und Verschub neu vorschlagen
    pub fn set_axis(&mut self, axis: &str, tx: &Texts) {
        self.o.axis = axis.into();
        self.auto_pos();
        self.compute(tx);
    }
    pub fn set_tool(&mut self, id: &str, tx: &Texts) -> String {
        self.o.tool = id.into();
        let s = self.keep_vals();
        self.compute(tx);
        s
    }

    // ---- Abschnitte, Hinweise, Liste (refresh + shown in longh.rs)

    fn holes(&self) -> Vec<XY> {
        let x = self.x_axis();
        let sh = self.o.shift;
        self.long().pins.iter().map(|p| if x { XY { x: p.x + sh, y: p.y } } else { XY { x: p.x, y: p.y + sh } }).collect()
    }
    fn hole_tool(&self) -> HoleTool {
        let x = self.pin_tool();
        let plunge = match x.get("plungeFeed") {
            None | Some(Value::Null) => DEFAULT_PLUNGE,
            v => crate::jobtext::js_number(v),
        };
        HoleTool { drill: s_of(x, "type") == "drill", diameter: num(x, "diameter"), feed: or_num(x.get("feedrate"), 800.0), plunge, step_z: or_num(x.get("stepZ"), 1.0) }
    }

    /// alles neu rechnen
    pub fn compute(&mut self, tx: &Texts) {
        let x = self.x_axis();
        let (min, max) = if x { (self.bounds.x0, self.bounds.x1) } else { (self.bounds.y0, self.bounds.y1) };
        let lo = self.long();
        let keep = self.o.pin_d / 2.0 + self.max_r + 1.0;
        let hl = self.holes();
        let errs = lb::check_long(&lo, min, max);
        self.secs = if errs.contains(&"shift") { vec![] } else { lb::sections(&lo, max) };
        self.parts = self.secs.iter().map(|s| lb::split_program(&self.lines, &lo.axis, s, SAFE_Z, &self.tool_prefix, false)).collect();
        let t = |k: &str, v: &[(&str, String)]| fill(&tx.raw(k), v);
        let mut warn = vec![];
        let (c0, c1) = if x { (self.bounds.y0, self.bounds.y1) } else { (self.bounds.x0, self.bounds.x1) };
        let bw = self.bed_wide();
        let wide = c0 < -1e-6 || c1 > bw + 1e-6;
        let pd = self.o.pin_d;
        let pin_wide = [self.o.p1, self.o.p2].iter().any(|v| v - pd / 2.0 < 0.0 || v + pd / 2.0 > bw);
        if wide {
            warn.push(t("long.warnWide", &[("w", js_num(bw))]));
        }
        if pin_wide {
            warn.push(t("long.err.pinOut", &[("b", js_num(bw))]));
        }
        for e in &errs {
            warn.push(t(&format!("long.err.{e}"), &[("b", js_num(self.bed_len()))]));
        }
        let tool_ok = self.fits(self.pin_tool());
        if !tool_ok {
            warn.push(tx.raw("long.err.tool"));
        }
        let mut hard = !errs.is_empty() || wide || pin_wide || !tool_ok;
        let n = self.parts.len();
        for (k, p) in self.parts.iter().enumerate() {
            if k > 0 && !lb::pin_hits(&p.trace, &lo.pins, keep).is_empty() {
                hard = true;
                warn.push(t("long.hitPin", &[("k", (k + 1).to_string())]));
            }
            if k + 1 < n && !lb::pin_hits(&p.trace, &hl, keep).is_empty() {
                hard = true;
                warn.push(t("long.hitHole", &[("k", (k + 1).to_string())]));
            }
        }
        if self.secs.len() == 1 && errs.is_empty() {
            warn.push(tx.raw("long.fitsAnyway"));
        }
        if self.had_zones {
            warn.push(tx.raw("long.zones"));
        }
        warn.extend(self.warnings.iter().take(4).cloned());
        self.warn = warn;
        self.ok_all = !hard;
        let mut rows = vec![];
        let ns = self.secs.len();
        if ns > 1 {
            rows.push(Row { label: tx.raw("long.rowSpoil"), info: tx.raw("long.rowSpoilInfo"), ok: self.ok_all, file: "spoilboard-pins.gcode".into(), make: Make::Spoil });
        }
        for (k, (s, p)) in self.secs.iter().zip(&self.parts).enumerate() {
            let not_last = k + 1 < ns;
            let tool1 = if not_last {
                s_of(self.pin_tool(), "name").to_string()
            } else {
                // firstTool.slice(prefix.length).replace(/,.*$/, "")
                let rest = p.first_tool.get(self.tool_prefix.len()..).unwrap_or("");
                rest.split_once(',').map_or(rest, |(a, _)| a).to_string()
            };
            let info = if p.cuts > 0 || not_last { t("long.rowInfo", &[("tool", tool1), ("e", p.entries.to_string())]) } else { tx.raw("long.rowEmpty") };
            let label = t("long.row", &[("k", js_num(s.n)), ("n", ns.to_string())]);
            rows.push(Row { label, info, ok: self.ok_all && (p.cuts > 0 || not_last), file: format!("section-{}.gcode", js_num(s.n)), make: Make::Sec(k) });
        }
        self.rows = rows;
    }

    // ---- die Programme

    /// `(${ascii(tMm(k, v))})`
    fn c(tx: &Texts, k: &str, v: &[(&str, String)]) -> String {
        format!("({})", ascii(&fill(&tx.gc_raw(k), v)))
    }
    fn job<'a>(&'a self, tx: &'a Texts) -> Job<'a> {
        Job { project: &self.project, settings: &self.settings, tx, grbl: None }
    }
    /// toolNumber: Stelle in der ganzen Bibliothek (ab 1), 0 = nicht da
    fn tool_number(&self, x: &Value) -> usize {
        self.all.iter().position(|t| t.get("id") == x.get("id")).map_or(0, |i| i + 1)
    }
    fn start_tool(&self, x: &Value, cx: Ctx, tx: &Texts) -> Vec<String> {
        let d = to_fixed(num(x, "diameter"), 1);
        let name = js_string(x.get("name").unwrap_or(&Value::Null));
        let mut v = vec![];
        if cx.table {
            let c = Self::c(tx, "gc.toolLoad", &[("i", "1".into()), ("name", name.clone()), ("d", d.clone())]);
            v.push(self.job(tx).tool_change_gcode(self.tool_number(x), &c, cx.foreign, cx.table));
        }
        v.push(Self::c(tx, "gc.tool", &[("name", name), ("d", d)]));
        let rpm = js_num(js_round(or_num(x.get("rpm"), 12000.0)));
        let spindle = if self.settings.get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
        v.push(format!("{spindle} S{rpm} {}", Self::c(tx, "gc.spindleOn", &[("rpm", rpm.clone())])));
        v.push(format!("G4 P3 {}", Self::c(tx, "gc.spinUp", &[])));
        v
    }
    fn head(title: &str, tx: &Texts) -> Vec<String> {
        vec![
            format!("({})", ascii(title)),
            format!("G21 {}", Self::c(tx, "gc.unitMm", &[])),
            format!("G90 {}", Self::c(tx, "gc.absolute", &[])),
            "G17".into(),
            format!("G0 Z{} {}", to_fixed(SAFE_Z, 3), Self::c(tx, "gc.safeZ", &[])),
        ]
    }
    fn foot(tx: &Texts) -> Vec<String> {
        vec![
            format!("M5 {}", Self::c(tx, "gc.spindleOff", &[])),
            format!("G0 X0 Y0 {}", Self::c(tx, "gc.park", &[])),
            format!("M30 {}", Self::c(tx, "gc.end", &[])),
        ]
    }
    fn drill_pins(&self, at: &[XY], depth: f64) -> Vec<String> {
        lb::hole_lines(at, self.o.pin_d, depth, &self.hole_tool(), SAFE_Z)
    }
    fn spoil_program(&self, cx: Ctx, tx: &Texts) -> String {
        let mut v = Self::head(&tx.gc_raw("long.gcSpoil"), tx);
        v.extend(self.start_tool(self.pin_tool(), cx, tx));
        v.extend(self.drill_pins(&self.long().pins, self.o.spoil));
        v.extend(Self::foot(tx));
        v.join("\n") + "\n"
    }
    /// Teilprogramm; für eine fremde Steuerung neu gerechnet (dort schreibt der Auftrag z. B. Werkzeugnummern)
    fn part(&self, k: usize, cx: Ctx, tx: &Texts) -> SplitProgram {
        if !cx.foreign {
            return self.parts[k].clone();
        }
        let whole = self.job(tx).make_in_post().ok().and_then(|m| m.gcode).unwrap_or_default();
        let lines: Vec<String> = whole.split('\n').map(String::from).collect();
        lb::split_program(&lines, &self.o.axis, &self.secs[k], SAFE_Z, &self.tool_prefix, cx.table)
    }
    fn program(&self, k: usize, cx: Ctx, tx: &Texts) -> String {
        let p = self.part(k, cx, tx);
        let n = self.secs.len();
        let last = k + 1 == n;
        let mut out = Self::head(&fill(&tx.gc_raw("long.gcHead"), &[("k", (k + 1).to_string()), ("n", n.to_string()), ("s", js_num(self.o.shift))]), tx);
        if !last {
            out.push(Self::c(tx, "long.gcHoles", &[]));
            let pt = self.pin_tool();
            out.extend(self.start_tool(pt, cx, tx));
            out.extend(self.drill_pins(&self.holes(), self.o.thick + 0.5));
            let mark = ascii(&fill(&tx.gc_raw("gc.tool"), &[("name", js_string(pt.get("name").unwrap_or(&Value::Null))), ("d", to_fixed(num(pt, "diameter"), 1))]));
            if p.cuts > 0 && !p.first_tool.starts_with(&mark) {
                out.push(format!("M5 {}", Self::c(tx, "gc.spindleOff", &[])));
                if !cx.table {
                    let next = p.first_tool.get(self.tool_prefix.len()..).unwrap_or("").trim();
                    let cut = next.rfind(", ");
                    let name = match cut {
                        Some(c) if c > 0 => &next[..c],
                        _ => next,
                    };
                    // next.slice(cut): ohne „, “ ist cut −1 – dann nur das letzte Zeichen
                    let tail = match cut {
                        Some(c) => &next[c..],
                        None => next.char_indices().last().map_or("", |(i, _)| &next[i..]),
                    };
                    let d: String = {
                        let st = tail.find(|c: char| c.is_ascii_digit() || c == '.');
                        st.map(|s| tail[s..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect()).unwrap_or_default()
                    };
                    let nt = self.all.iter().find(|x| ascii(&js_string(x.get("name").unwrap_or(&Value::Null))).trim() == name);
                    let num = nt.map_or(0, |x| self.tool_number(x));
                    let c = Self::c(tx, "gc.toolChange", &[("i", "2".into()), ("name", name.to_string()), ("d", d)]);
                    out.push(self.job(tx).tool_change_gcode(num, &c, cx.foreign, cx.table));
                }
            }
        }
        // nach dem ersten Einschalten immer warten, bis die Spindel läuft
        let mut body = p.lines.clone();
        if let Some(on) = body.iter().position(|l| starts_code(l.trim(), &["M03", "M04", "M3", "M4"])) {
            let next = body.get(on + 1).map(|s| s.trim().to_string()).unwrap_or_default();
            if !starts_code(&next, &["G04", "G4"]) {
                body.insert(on + 1, format!("G4 P3 {}", Self::c(tx, "gc.spinUp", &[])));
            }
        }
        out.extend(body);
        out.extend(Self::foot(tx));
        out.join("\n") + "\n"
    }
    fn make(&self, m: Make, cx: Ctx, tx: &Texts) -> String {
        match m {
            Make::Spoil => self.spoil_program(cx, tx),
            Make::Sec(k) => self.program(k, cx, tx),
        }
    }
    /// Programm zum Laden (wie „Als Auftrag laden“): ohne Steuerung
    pub fn plain_text(&self, i: usize, tx: &Texts) -> Option<String> {
        let r = self.rows.get(i).filter(|_| self.ok_all)?;
        Some(self.make(r.make, Ctx::default(), tx))
    }
    /// Text zum Speichern für die gewählte Steuerung (withPost + postedText), Dateiname und Meldungen
    pub fn saved_text(&self, i: usize, tx: &Texts) -> Option<(Option<String>, String, Vec<String>)> {
        let r = self.rows.get(i).filter(|_| self.ok_all)?;
        let ap = ActivePost::of(&self.settings, true);
        let cx = Ctx { foreign: ap.rewrite(), table: ap.rewrite() && ap.tool_table };
        let neutral = self.make(r.make, cx, tx);
        let mut log = vec![];
        let text = gcode::posted_text(&neutral, &ap, tx, &mut log);
        Some((text, ap.file_name(&r.file), log))
    }
    pub fn extensions(&self) -> Vec<String> {
        ActivePost::of(&self.settings, true).extensions()
    }

    /// Bild wie draw() in longh.rs: lange Achse immer waagerecht
    fn draw(&self, p: &egui::Painter, r: egui::Rect) {
        p.rect_filled(r, 6.0, Color32::from_rgb(0x16, 0x16, 0x1c));
        let xa = self.x_axis();
        let (bl, bw) = (self.bed_len(), self.bed_wide());
        let max = if xa { self.bounds.x1 } else { self.bounds.y1 };
        let len = max.max(bl) + 10.0;
        let wide = bw.max(if xa { self.bounds.y1 } else { self.bounds.x1 }) + 10.0;
        let (cw, ch) = (r.width() as f64, r.height() as f64);
        let k = ((cw - 30.0) / len).min((ch - 30.0) / wide);
        let pos = |a: f64, b: f64| egui::pos2(r.left() + (15.0 + a * k) as f32, r.top() + (ch - 15.0 - b * k) as f32);
        let area = |lo: f64, hi: f64, col: Color32| p.rect_filled(egui::Rect::from_two_pos(pos(lo, wide - 10.0), pos(hi, 0.0)), 0.0, col);
        area(0.0, len - 10.0, Color32::from_rgba_unmultiplied(200, 160, 100, 46));
        for (i, s) in self.secs.iter().enumerate() {
            let c = COL[i % COL.len()];
            area(s.lo.max(0.0), s.hi.min(len - 10.0), Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 0x22));
        }
        for (i, pt) in self.parts.iter().enumerate() {
            let c = COL[i % COL.len()];
            let st = Stroke::new(1.2, Color32::from_rgb(c[0], c[1], c[2]));
            let sh = self.secs.get(i).map_or(0.0, |s| s.shift);
            let at = |m: &lb::P| if xa { pos(m.x + sh, m.y) } else { pos(m.y + sh, m.x) };
            // sehr feine Umrisse: Stückchen unter einem halben Bildpunkt zu einem zusammenfassen
            let mut from: Option<(egui::Pos2, egui::Pos2)> = None;
            for w in pt.trace.chunks_exact(2).filter(|w| w[0].z.min(w[1].z) < 0.0) {
                let (a, b) = (at(&w[0]), at(&w[1]));
                let (a, b) = match from.take() {
                    Some((s, e)) if e == a => (s, b),
                    Some((s, e)) => {
                        p.line_segment([s, e], st);
                        (a, b)
                    }
                    None => (a, b),
                };
                if a.distance(b) < 0.5 {
                    from = Some((a, b));
                } else {
                    p.line_segment([a, b], st);
                }
            }
            if let Some((s, e)) = from {
                p.line_segment([s, e], st);
            }
        }
        // Stifte (gefüllt) und die Löcher, die zu den nächsten Abschnitten gehören (Ringe)
        let red = Color32::from_rgb(0xff, 0x5a, 0x5a);
        let rad = (3.0f64).max(self.o.pin_d / 2.0 * k) as f32;
        for pin in &self.long().pins {
            for i in 0..self.secs.len().max(1) {
                let a = if xa { pin.x } else { pin.y } + i as f64 * self.o.shift;
                let b = if xa { pin.y } else { pin.x };
                if i == 0 {
                    p.circle_filled(pos(a, b), rad, red);
                } else {
                    p.circle_stroke(pos(a, b), rad, Stroke::new(2.0, red));
                }
            }
        }
        let st = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 77, 77, 153));
        let (a, b, c, d) = (pos(0.0, bw), pos(bl, bw), pos(bl, 0.0), pos(0.0, 0.0));
        for (q0, q1) in [(a, b), (b, c), (c, d), (d, a)] {
            p.extend(egui::Shape::dashed_line(&[q0, q1], st, 5.0, 4.0));
        }
    }
}

/// Zustand des Fensters
#[derive(Default)]
pub struct LongWin {
    pub l: Option<Long>,
    /// Texte der Felder (wie getippt)
    vals: Vec<String>,
}

impl LongWin {
    fn fill_vals(&mut self) {
        if let Some(l) = &self.l {
            self.vals = FIELDS.iter().map(|f| js_num(l.o.get(f.1))).collect();
        }
    }
}

/// Was im Fenster geklickt wurde
#[derive(Debug, PartialEq)]
enum Act {
    Load(usize),
    Save(usize),
    /// neuer Text für KEY
    Keep(String),
}

fn long_ui(ctx: &egui::Context, tx: &Texts, w: &mut LongWin) -> (Vec<Act>, bool) {
    let mut acts = vec![];
    let (mut open, mut shut) = (true, false);
    let mut refill = false;
    let LongWin { l, vals } = w;
    let Some(l) = l.as_mut() else { return (acts, true) };
    crate::theme::window(tx.t("long.title")).id(egui::Id::unique("native-long-board")).open(&mut open).default_width(960.0).collapsible(false).show(ctx, |ui| {
        ui.label(RichText::new(tx.t("long.intro")).color(theme::MUTED));
        let high = crate::theme::room(ctx).height() - 165.0;
        let size = crate::theme::fit(ctx, egui::vec2(600.0, 280.0), egui::vec2(385.0, 340.0));
        ui.horizontal_top(|ui| {
            crate::theme::column(ui, 320.0, high, |ui| {
                egui::Grid::new("long-form").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(tx.t("long.axis"));
                    let mut ax = l.o.axis.clone();
                    crate::controls::combo("long-axis").selected_text(ax.to_uppercase()).show_ui(ui, |ui| {
                        ui.selectable_value(&mut ax, "x".into(), "X");
                        ui.selectable_value(&mut ax, "y".into(), "Y");
                    });
                    ui.end_row();
                    if ax != l.o.axis {
                        l.set_axis(&ax, tx);
                        refill = true;
                    }
                    for (i, (id, _, _, _, label, tip)) in FIELDS.iter().enumerate() {
                        if *id == "lb-pind" {
                            crate::controls::heading(ui, &tx.t("long.pins"));
                            ui.end_row();
                        }
                        let lr = ui.label(tx.t(label));
                        if !tip.is_empty() {
                            lr.on_hover_text(tx.t(tip));
                        }
                        let Some(v) = vals.get_mut(i) else { continue };
                        let r = ui.add_sized([110.0, 20.0], crate::theme::line(v));
                        if crate::calcnum::live(v, &r).is_some() {
                            if let Some(s) = l.input(id, v, tx) {
                                acts.push(Act::Keep(s));
                            }
                        }
                        ui.end_row();
                    }
                    ui.label(tx.t("long.pinTool"));
                    let label = |x: &Value| format!("{} · Ø{}", js_string(x.get("name").unwrap_or(&Value::Null)), js_string(x.get("diameter").unwrap_or(&Value::Null)));
                    let now = l.tools.iter().find(|x| s_of(x, "id") == l.o.tool).map(label).unwrap_or_default();
                    let mut chosen = None;
                    crate::controls::combo("long-tool").selected_text(now).width(180.0).show_ui(ui, |ui| {
                        for x in &l.tools {
                            let id = s_of(x, "id");
                            if ui.add_enabled(l.fits(x), egui::Button::selectable(id == l.o.tool, label(x))).clicked() {
                                chosen = Some(id.to_string());
                            }
                        }
                    });
                    ui.end_row();
                    if let Some(id) = chosen {
                        acts.push(Act::Keep(l.set_tool(&id, tx)));
                    }
                });
                if !l.warn.is_empty() {
                    let s: Vec<String> = l.warn.iter().map(|w| format!("⚠ {}", plain(w))).collect();
                    ui.label(RichText::new(s.join("\n")).color(Color32::from_rgb(0xff, 0xb4, 0x54)));
                }
            });
            ui.vertical(|ui| {
                let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                l.draw(ui.painter(), r);
                egui::ScrollArea::vertical().max_height(190.0).id_salt("long-rows").show(ui, |ui| {
                    for (i, row) in l.rows.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(plain(&row.label)).strong());
                            ui.label(RichText::new(plain(&row.info)).color(theme::MUTED));
                            if ui.add_enabled(row.ok, egui::Button::new(tx.t("c3d.load"))).clicked() {
                                acts.push(Act::Load(i));
                            }
                            if ui.add_enabled(row.ok, egui::Button::new(tx.t("c3d.save"))).clicked() {
                                acts.push(Act::Save(i));
                            }
                        });
                    }
                });
                for (i, k) in ["long.step1", "long.step2", "long.step3", "long.step4", "long.step5"].iter().enumerate() {
                    ui.label(RichText::new(format!("{}. {}", i + 1, tx.t(k))).color(theme::MUTED).small());
                }
            });
        });
        if crate::pagelook::footer(ui, &tx.t("dlg.close"), "", false, |_| {}).0 {
            shut = true;
        }
    });
    if refill {
        w.fill_vals();
    }
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input();
    (acts, !open || shut || esc)
}

impl App {
    /// „Lange Platte“ öffnen (long_board_open)
    pub(crate) fn long_open(&mut self) {
        let snap = self.work_snap();
        self.work(self.tx.t("long.title"), false, move || {
            let r = Long::open(&snap.project, &snap.settings, &snap.tx);
            Box::new(move |app| match r {
                Ok(l) => {
                    app.edw.long.l = Some(l);
                    app.edw.long.fill_vals();
                }
                Err(m) => {
                    app.edw.long.l = None;
                    app.log(plain(&m));
                }
            })
        });
    }

    /// das offene Fenster zeichnen und ausführen
    pub(crate) fn long_window(&mut self, ctx: &egui::Context) {
        if self.edw.long.l.is_none() {
            return;
        }
        let (acts, close) = long_ui(ctx, &self.tx, &mut self.edw.long);
        for a in acts {
            match a {
                Act::Keep(s) => {
                    let mut own = crate::natstore::Store::load();
                    own.set(KEY, s);
                    if let Err(e) = own.save() {
                        self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
                    }
                }
                Act::Load(i) => self.long_load(i),
                Act::Save(i) => self.long_save(i),
            }
        }
        if close {
            self.edw.long.l = None;
        }
    }

    fn long_load(&mut self, i: usize) {
        let Some(l) = &self.edw.long.l else { return };
        let Some(text) = l.plain_text(i, &self.tx) else { return };
        let label = plain(&l.rows[i].label);
        let st = Settings::load();
        let spin = crate::spindlestart::stored(st.get(crate::spindlestart::KEY).as_deref());
        let inp = crate::run::LoadIn {
            text: &text,
            name: &label,
            mode: "mill",
            // die Zeichnung beim Öffnen: Hat sie sich seitdem geändert, sagt es der Auftrag wie bei jedem alten Job
            print: crate::run::fingerprint(&l.project),
            s_max: gcode::laser_s_max(&st, &self.tx),
            spin,
            rotary: false,
            step: 0,
        };
        let (out, loaded) = self.runner.load(&mut self.link, inp, &self.tx);
        for m in out {
            self.log(m);
        }
        if let Some(t) = loaded {
            self.on_job_loaded(&label, t);
            self.log(plain(&self.tx.tv("long.loaded", &[("name", label.clone())])));
        }
    }

    fn long_save(&mut self, i: usize) {
        let Some(l) = &self.edw.long.l else { return };
        let Some((text, name, log)) = l.saved_text(i, &self.tx) else { return };
        let exts = l.extensions();
        for m in log {
            self.log(plain(&m));
        }
        let Some(text) = text else { return };
        let exts: Vec<&str> = exts.iter().map(String::as_str).collect();
        let mut d = crate::filedlg::FileDialog::new().set_title(self.tx.t("rp.saveGcode")).add_filter(self.tx.t("stream.dlgFilter"), &exts).set_file_name(&name);
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(p) = d.save_file() else { return };
        let msg = match std::fs::write(&p, text.as_bytes()) {
            Ok(()) => self.tx.tv("gcw.saved", &[("p", p.display().to_string())]),
            Err(e) => self.tx.tv("gcw.saveError", &[("e", e.to_string())]),
        };
        self.log(msg);
    }
}

/// Texte des Fensters (Test: in jeder Sprache vorhanden)
#[cfg(test)]
const KEYS_USED: &[&str] = &[
    "long.title", "long.intro", "long.notHere", "long.unsupported", "long.axis", "long.shift", "long.shiftTip", "long.start", "long.startTip",
    "long.overlap", "long.overlapTip", "long.pins", "long.pinD", "long.pinAlong", "long.pinAlongTip", "long.pin1", "long.pin2", "long.thick",
    "long.spoil", "long.spoilTip", "long.pinTool", "long.step1", "long.step2", "long.step3", "long.step4", "long.step5", "long.gcSpoil",
    "long.gcHead", "long.gcHoles", "long.warnWide", "long.err.shift", "long.err.window", "long.err.minOut", "long.err.pinOut",
    "long.err.holeOut", "long.err.pinsSame", "long.err.lastOut", "long.err.tool", "long.hitPin", "long.hitHole", "long.fitsAnyway",
    "long.zones", "long.rowSpoil", "long.rowSpoilInfo", "long.row", "long.rowInfo", "long.rowEmpty", "long.loaded", "deco.onlyMill",
    "face.noTool", "gcw.noObjects", "c3d.load", "c3d.save", "dlg.close", "rp.saveGcode", "stream.dlgFilter", "gcw.saved", "gcw.saveError",
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn every_language_has_the_long_board_texts() {
        for (l, _) in crate::texts::LANGS {
            let t = Texts::new(l);
            let missing: Vec<&str> = KEYS_USED.iter().copied().filter(|k| !t.has(k)).collect();
            assert!(missing.is_empty(), "{l}: {missing:?}");
        }
    }

    fn cases() -> Vec<Value> {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/longboard-twins.json")).expect("recorded results in native/tests/fixtures");
        serde_json::from_str(&text).unwrap()
    }
    fn open_case(c: &Value) -> (Result<Long, String>, Texts, Settings) {
        let tx = Texts::new(c["lang"].as_str().unwrap());
        let settings: HashMap<String, String> = c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
        let st = Settings::from_map(settings);
        let project = Project::parse(&c["project"].to_string()).ok().unwrap();
        (Long::open(&project, &st, &tx), tx, st)
    }

    /// ZWILLING: dieselben Startwerte, Hinweise, Zeilen und Programme wie die App (Laden und Speichern), Zeichen für Zeichen
    #[test]
    fn twin_long_board_like_the_app() {
        let all = cases();
        assert!(all.len() >= 18);
        for c in &all {
            let name = c["name"].as_str().unwrap();
            let (res, tx, _) = open_case(c);
            let log: Vec<String> = c["log"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            let mut l = match res {
                Err(m) => {
                    assert_eq!(vec![m], log, "{name}");
                    assert!(c.get("rows").is_none(), "{name}");
                    continue;
                }
                Ok(l) => l,
            };
            assert!(log.is_empty(), "{name}: {log:?}");
            for a in c.get("acts").and_then(Value::as_array).into_iter().flatten() {
                let a: Vec<&str> = a.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
                match a[0] {
                    "input" => {
                        l.input(a[1], a[2], &tx);
                    }
                    "axis" => l.set_axis(a[1], &tx),
                    _ => {
                        l.set_tool(a[1], &tx);
                    }
                }
            }
            assert_eq!(l.o.to_json(), c["o"], "{name}: o");
            assert_eq!(l.max_r, c["maxR"].as_f64().unwrap(), "{name}: maxR");
            assert_eq!(gcode::js_roundtrip(serde_json::to_value(&l.bounds).unwrap()), c["bounds"], "{name}: bounds");
            assert_eq!(l.ok_all, c["okAll"].as_bool().unwrap(), "{name}: okAll");
            let warn: Vec<String> = l.warn.iter().map(|w| format!("⚠ {w}")).collect();
            assert_eq!(warn.join("\n"), c["warn"].as_str().unwrap(), "{name}: warn");
            let secs: Vec<Value> = l.secs.iter().map(|s| gcode::js_roundtrip(serde_json::to_value(s).unwrap())).collect();
            assert_eq!(Value::Array(secs), c["secs"], "{name}: secs");
            let tools: Vec<Value> = l
                .tools
                .iter()
                .map(|x| {
                    let id = s_of(x, "id");
                    json!({ "id": id, "label": format!("{} · Ø{}", js_string(&x["name"]), js_string(&x["diameter"])), "sel": id == l.o.tool, "off": !l.fits(x) })
                })
                .collect();
            assert_eq!(Value::Array(tools), c["tools"], "{name}: tools");
            assert_eq!(l.extensions(), c["exts"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>(), "{name}: exts");
            assert_eq!(l.stored.as_deref(), c["stored"].as_str(), "{name}: stored");
            let rows = c["rows"].as_array().unwrap();
            assert_eq!(l.rows.len(), rows.len(), "{name}: rows");
            for (i, (r, w)) in l.rows.iter().zip(rows).enumerate() {
                assert_eq!((r.label.as_str(), r.info.as_str(), r.ok, r.file.as_str()), (w["label"].as_str().unwrap(), w["info"].as_str().unwrap(), w["ok"].as_bool().unwrap(), w["file"].as_str().unwrap()), "{name}: row {i}");
                // die Programme rechnet die App auch, wenn die Zeile gesperrt ist: hier ebenso
                let ok = l.ok_all;
                l.ok_all = true;
                let plain_t = l.plain_text(i, &tx).unwrap();
                assert_eq!(plain_t, w["plain"].as_str().unwrap(), "{name}: row {i} plain");
                let (saved, file, log) = l.saved_text(i, &tx).unwrap();
                l.ok_all = ok;
                let want = w.get("saved").and_then(Value::as_str).unwrap_or(w["plain"].as_str().unwrap());
                assert_eq!(saved.as_deref(), Some(want), "{name}: row {i} saved");
                assert_eq!(file, w["saveName"].as_str().unwrap(), "{name}: row {i} file");
                let wl: Vec<String> = w["saveLog"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
                assert_eq!(log, wl, "{name}: row {i} log");
            }
        }
    }

    /// Werte prüfen wie die App: ungültig oder außerhalb der Grenzen zählt nicht; gesperrt = nichts laden
    #[test]
    fn inputs_and_locks() {
        let all = cases();
        let c = all.iter().find(|c| c["name"] == "x-defaults").unwrap();
        let (l, tx, _) = open_case(c);
        let mut l = l.ok().unwrap();
        let before = l.o.clone();
        assert_eq!(l.input("lb-shift", "abc", &tx), None);
        assert_eq!(l.input("lb-shift", "0.5", &tx), None);
        assert_eq!(l.input("lb-nope", "5", &tx), None);
        assert_eq!(l.o, before);
        assert!(l.input("lb-shift", "400", &tx).is_some());
        assert!(!l.ok_all && l.plain_text(0, &tx).is_none() && l.saved_text(0, &tx).is_none());
        // ein Werkzeug, das nicht passt: Hinweis, gesperrt
        let s = l.set_tool("t1", &tx);
        assert!(s.contains("\"tool\":\"t1\""));
        assert!(l.warn.iter().any(|w| *w == tx.raw("long.err.window")) || !l.ok_all);
    }

    /// Fenster ohne Bildschirm zeichnen: keine Panik, Felder zeigen die Werte, Achse wechseln schlägt neu vor
    #[test]
    fn the_window_draws() {
        let all = cases();
        let c = all.iter().find(|c| c["name"] == "x-defaults").unwrap();
        let (l, tx, _) = open_case(c);
        let mut w = LongWin { l: l.ok(), vals: vec![] };
        w.fill_vals();
        assert_eq!(w.vals[0], "260");
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                let (acts, close) = long_ui(ui.ctx(), &tx, &mut w);
                assert!(acts.is_empty() && !close);
            });
        }
        let l = w.l.as_mut().unwrap();
        l.set_axis("y", &tx);
        w.fill_vals();
        assert_eq!(w.l.as_ref().unwrap().o.axis, "y");
        assert_eq!(w.vals[0], js_num(w.l.as_ref().unwrap().o.shift));
    }
}
