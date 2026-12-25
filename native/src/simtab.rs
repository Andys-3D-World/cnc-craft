//! SIMULATIONS-SEITE IM PROBESTÜCK – wie der Simulations-Reiter der App (src-ui/simw.rs, src/sim/simulation.ts):
//! G-Code als 3D-Bahnen (sim3d.rs) abspielen, Zeit-Regler, Tempo, Sprünge, G-Code-Liste (nur sichtbare Zeilen),
//! Infos, Hinweise aus gcodesim.rs (was nicht nachgebildet wird) und die Warnung „über den Arbeitsraum hinaus“.
//! Tasten, solange die Seite offen ist: Leertaste = Abspielen/Pause, Pos1/Ende = Anfang/Ende, Pfeil links/rechts =
//! eine Bewegung zurück/vor. Bahn anklicken = ihre Zeile; Zeile anklicken = ihre Bahn.
//!
//! Die Simulation schickt nie etwas an eine Maschine und startet keinen Job. G-Code aus Dateien ist fremder Text: er wird
//! nur angezeigt, Steuerzeichen fallen vorher weg. Gelesen wird in einem eigenen Faden, damit das Fenster bedienbar bleibt.
use crate::gcodesim::{self, Program};
use crate::sim3d::{self, Click, Preset, Scene, View3d};
use crate::theme::{self, W};
use crate::theme::{ACCENT, BG_INPUT, BG_PANEL, BG_PANEL2, BORDER, BORDER_SUBTLE, DIM, MUTED, TEXT, WARNING};
use crate::theme::{Btn, Slot};
use crate::{import, simextra, simmatview, App};

// Bearbeiten und Nachschlagen im G-Code-Kasten (✏️, 📚): Oberfläche in edui.rs, Rechnung in simedit.rs / grefwin.rs
#[path = "simedui.rs"]
mod edui;
// Hinweise und Funde der Datei, Text zum Rohteil der Drehbank
#[path = "simfind.rs"]
pub mod find;
// Dem laufenden Job folgen (Lage der Maschine in der Simulation)
#[path = "simlive.rs"]
pub mod live;
// Von Werkzeug zu Werkzeug springen
#[path = "simtool.rs"]
pub mod tools;
// Rechte Spalte: Job, Maschine (Verbindung, Fahren, Status), Info
#[path = "simmach.rs"]
mod mach;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Key, Layout, Modifiers, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, UiBuilder};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};

pub const STORE_KEY: &str = "sim";
/// Abspiel-Tempo wie in der App (SPEEDS in src-ui/simw.rs), ab Werk 10×
pub const SPEEDS: [f64; 9] = [1.0, 2.0, 5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 1000.0];
const DEFAULT_SPEED: f64 = 10.0;
/// größter G-Code für Simulation und Prüfung: ein großes Foto auf dem Laser hat schnell über 100 MB (8,6 Mio. Zeilen =
/// 129 MB brauchen rund 2,5 GB Arbeitsspeicher)
pub(crate) const MAX_TEXT: u64 = 256 * 1024 * 1024;
/// Endungen im Dateidialog und beim Hineinziehen auf diese Seite
pub const EXTS: [&str; 7] = ["nc", "gcode", "gc", "ngc", "tap", "txt", "cnc"];
const ROW_H: f32 = 17.0;
/// so viele Zeichen einer Zeile werden gezeigt
const LINE_MAX_CHARS: usize = 400;
/// so nah an einer Stelle gilt sie als erreicht (simStops.ts)
const EPS: f64 = 1e-5;
/// Zeichen „eine Zeile zurück/vor“ (◂| und |▸ in der App)
const ICO_STEP_BACK: &str = r#"<path d="M16 6l-6 6 6 6"/><path d="M7 6v12"/>"#;
const ICO_STEP_FWD: &str = r#"<path d="M8 6l6 6-6 6"/><path d="M17 6v12"/>"#;
/// „voriges/nächstes Werkzeug“: Pfeil und ein Fräser
const ICO_TOOL_BACK: &str = r#"<path d="M9 6l-6 6 6 6"/><path d="M14 3h6v9l-3 3-3-3z"/><path d="M17 15v6"/>"#;
const ICO_TOOL_FWD: &str = r#"<path d="M15 6l6 6-6 6"/><path d="M4 3h6v9l-3 3-3-3z"/><path d="M7 15v6"/>"#;
const CUR_BG: Color32 = Color32::from_rgba_unmultiplied_const(109, 74, 255, 77);
const DONE_TEXT: Color32 = Color32::from_rgb(0x6f, 0x73, 0x85);
const HI_TEXT: Color32 = Color32::from_rgb(0xff, 0xe5, 0x8a);

/// Woher das Programm kommt (Schild oben links)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// G-Code-Datei, hier geöffnet
    File,
    /// der geladene Job (sim_load_text nach jedem Laden)
    Job,
    /// Beispiel (simextra.rs): nur zum Ansehen, wird nie zum Job
    Example,
}

/// Fertig gelesenes Programm: Text, Anfang jeder Zeile, Bewegungen (Drehachse: gewickelt)
pub struct Loaded {
    pub text: Arc<String>,
    pub starts: Vec<u32>,
    pub prog: Arc<Program>,
    pub rot: Option<simmatview::RotInfo>,
    /// Zeilen mit Befehl (die Zeilen des Jobs)
    pub cmd: Vec<u32>,
}

/// Alles, was die Seite zu einem Programm braucht – fertig gerechnet im eigenen Faden, damit das Fenster nicht stehen bleibt
struct Ready {
    l: Loaded,
    rprog: crate::rules::Prog,
    halts: Vec<f64>,
    sect: Vec<i32>,
    tools: Vec<tools::ToolAt>,
    cp: Option<Arc<crate::simcarve::Prog>>,
    mat: Mat,
}

struct Data {
    name: String,
    source: Source,
    text: Arc<String>,
    starts: Vec<u32>,
    prog: Arc<Program>,
    rot: Option<simmatview::RotInfo>,
    cmd: Vec<u32>,
    /// dasselbe Programm für den Materialabtrag (None = keine Bewegung)
    cp: Option<Arc<crate::simcarve::Prog>>,
}

/// Material-Ansicht: Auftrag, Rechner im eigenen Faden, Netz des letzten Stands
#[derive(Default)]
struct Mat {
    setup: Option<simmatview::Setup>,
    carver: Option<simmatview::Carver>,
    mesh: Option<Arc<simmatview::Mesh>>,
    snap: Option<Arc<simmatview::Snap>>,
    /// Dicke, mit der gerechnet wird
    thick: f64,
    /// Schnitt, mit dem das Netz gerechnet wurde (simcut.rs)
    section: Option<crate::simcut::Section>,
    /// Köpfe von T-Nut-Fräsern unter der Oberfläche (simcut.rs), erst wenn der Schnitt sie braucht
    under: Option<Vec<crate::simcut::Under>>,
}

struct Pending {
    rx: mpsc::Receiver<Ready>,
    name: String,
    source: Source,
    /// neu gelesen nach dem Bearbeiten: Stelle, Auswahl und Ansicht bleiben (set_draft / cnc-job-patched)
    keep: bool,
}

/// Höhe der oberen Leiste mit einer Zeile
const SIM_BAR: f32 = 40.0;

/// Zustand der Seite (nur Ansicht, Tempo und Eilgänge werden gespeichert)
pub struct SimTab {
    pub view: View3d,
    pub speed: f64,
    data: Option<Data>,
    pending: Option<Pending>,
    /// nach dem Lesen an diese Zeile (0-basiert) springen
    seek_line: Option<u32>,
    /// Zeit in der Simulation (s)
    time: f64,
    playing: bool,
    /// erst nach Abspielen/Springen gibt es ein Werkzeug und „gefahren“/„kommend“
    started: bool,
    hi_line: Option<u32>,
    last_t: Option<f64>,
    /// Zeile, der die Liste zuletzt gefolgt ist
    followed: Option<u32>,
    scroll_to: Option<usize>,
    /// obere Leiste: Breite der Ansicht- und der Material-Knöpfe und ihre Höhe im letzten Bild
    bar_w: (f32, f32),
    bar_h: f32,
    /// sichtbare Zeilen der Liste im letzten Bild
    visible: (usize, usize),
    pub(crate) ctx: Option<egui::Context>,
    /// Material zeigen (sonst nur Bahnen), wird gespeichert (cnc_craft_sim_material in der App)
    pub show_material: bool,
    /// Schnittansicht: Ebene, None = ganzes Teil
    pub(crate) section: Option<crate::simcut::Section>,
    /// eingetippte Dicke (leer = automatisch); gilt für die Sitzung
    thick_text: String,
    mat: Mat,
    /// Drehbank-Programm: Drehteil in 3D statt Material (rebuild_lathe in simw.rs) und das Programm, zu dem es gehört
    lathe: Option<crate::lathe3d::LatheView>,
    lathe_prog: Option<Arc<Program>>,
    /// Einzelsatz, Halt bei M0/M1 (ab Werk an), Vorschub in % (nur Anzeige der Zeit und Tempo der Simulation)
    single: bool,
    halt: bool,
    feed: f64,
    /// zuletzt angehalten (Text unten neben dem Vorschub)
    stop: Option<simextra::Stop>,
    /// Zeilen mit M0/M1, eigene Haltepunkte (Zeilennummer angeklickt)
    halts: Vec<f64>,
    breaks: Vec<f64>,
    /// Programm für rules.rs (Anhalten, Zeit mit anderem Vorschub)
    rprog: Option<crate::rules::Prog>,
    /// Fräser je Zeile (tool_sections)
    sect: Vec<i32>,
    /// Anfang jedes Werkzeugs (Knöpfe „voriges/nächstes Werkzeug“)
    tools: Vec<tools::ToolAt>,
    /// eben zu diesem Werkzeugwechsel gesprungen: (Zeile, Zeit der Simulation)
    tool_at: Option<(u32, f64)>,
    /// Höhe der G-Code-Liste im letzten Bild (simmach.rs)
    code_h: f32,
    /// Messen: gesetzte Punkte
    mpts: Vec<simextra::MPoint>,
    /// Maschine in der Material-Ansicht zeigen (cnc_craft_sim_machine in der App), wird gespeichert
    pub show_machine: bool,
    rig: crate::simrig::Rig,
    spin_a: f32,
    spin_at: f64,
    /// Bearbeiten (✏️): Entwurf, offenes Eingabefeld (Zeile, Text, Fokus noch setzen), Meldung, Rückfrage vor dem
    /// Ändern des laufenden Jobs (erste geänderte Zeile) – edui.rs
    ed: Option<crate::simedit::Editor>,
    ed_input: Option<(usize, String, bool)>,
    ed_msg: String,
    ed_confirm: Option<usize>,
    /// Fenster „G-Code nachschlagen“ (📚)
    gref: Option<crate::grefwin::GrefWin>,
    /// folgt dem laufenden Job (simlive.rs)
    live: live::State,
}

/// so viele Bewegungen zeigt das Drehteil in 3D höchstens (LATHE_MAX in simw.rs)
const LATHE_MAX: usize = 20000;

// ------------------------------------------------------------------ Rechnungen (ohne Oberfläche)

/// Werte für die Laufzeit wie motionLimits.ts ohne gelesene Maschine (Standardwerte, „sim.timeBasis.default“)
pub fn options() -> gcodesim::Options {
    gcodesim::Options {
        motion: Some(gcodesim::Limits { accel: vec![300.0, 300.0, 100.0], max_rate: vec![5000.0, 5000.0, 1500.0], junction_dev: 0.01, arc_tol: None, lookahead: 16.0 }),
        ..Default::default()
    }
}

/// G-Code lesen (läuft im eigenen Faden); Drehachse: um das Teil wickeln (finishSim in simulation.ts)
pub fn build(text: impl Into<Arc<String>>, rot: Option<&simmatview::RotPlan>) -> Loaded {
    let text = text.into();
    let starts = line_starts(&text);
    let cmd = live::command_lines(&text);
    let mut p = gcodesim::parse(&text, &options());
    // Fräse mit Laser-Kopf daneben (laserstep.rs): zeigen, wo der Laserpunkt ist
    crate::laserstep::show_dot(&mut p, crate::laserstep::note_of(&text));
    let (p, rot) = simmatview::wrap(p, rot);
    Loaded { text, starts, prog: Arc::new(p), rot, cmd }
}

/// Anfang jeder Zeile (getrennt mit \n wie gcodesim.rs; \r am Ende bleibt Teil der Zeile)
pub fn line_starts(text: &str) -> Vec<u32> {
    let mut v = Vec::with_capacity(text.len() / 24 + 1);
    v.push(0);
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            v.push(i as u32 + 1);
        }
    }
    v
}

/// Zeile i (0-basiert) ohne das \n
pub fn line_of<'a>(text: &'a str, starts: &[u32], i: usize) -> &'a str {
    let Some(&a) = starts.get(i) else { return "" };
    let b = starts.get(i + 1).map_or(text.len(), |&b| b as usize - 1);
    text.get(a as usize..b).unwrap_or("")
}

/// Fremden Text sicher zeigen: Steuer- und Richtungszeichen weg, Tab wird Leerzeichen, höchstens LINE_MAX_CHARS Zeichen
pub fn clean_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len().min(LINE_MAX_CHARS + 4));
    let mut n = 0;
    for c in s.chars() {
        let c = match c {
            '\t' => ' ',
            c if c.is_control() => continue,
            '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' => continue,
            c => c,
        };
        if n == LINE_MAX_CHARS {
            out.push('…');
            break;
        }
        out.push(c);
        n += 1;
    }
    out
}

/// Index der Bewegung, die zur Zeit t läuft (moveAtTime in gcodeParser.ts)
pub fn move_at_time(p: &Program, t: f64) -> Option<usize> {
    let n = p.t0.len();
    if n == 0 {
        return None;
    }
    if t <= 0.0 {
        return Some(0);
    }
    if t >= p.total_time {
        return Some(n - 1);
    }
    Some(p.t0.partition_point(|&s| s <= t).saturating_sub(1))
}

/// Erste Bewegung aus Zeile >= line (firstMoveOfLine)
pub fn first_move_of_line(p: &Program, line: u32) -> usize {
    p.line.partition_point(|&l| l < line)
}

/// Werkzeug zur Zeit t: (Bewegung, Anteil, Lage) – positionAt
pub fn position_at(p: &Program, t: f64) -> Option<(usize, f64, [f32; 3])> {
    let i = move_at_time(p, t)?;
    let d = p.dur[i] as f64;
    // am Ende genau auf dem letzten Punkt (die Dauer ist als f32 gespeichert und weicht dort minimal ab)
    let frac = if d > 0.0 && t < p.total_time { ((t - p.t0[i]) / d).clamp(0.0, 1.0) } else { 1.0 };
    let lerp = |a: f32, b: f32| (a as f64 + (b as f64 - a as f64) * frac) as f32;
    Some((i, frac, [lerp(p.x0[i], p.x1[i]), lerp(p.y0[i], p.y1[i]), lerp(p.z0[i], p.z1[i])]))
}

/// Zeit kurz vor dem Ende von Bewegung i (liegt sicher noch in ihr, auch wenn die Dauer als f32 gerundet ist)
pub fn move_end(p: &Program, i: usize) -> f64 {
    let t0 = p.t0[i];
    let mut end = t0 + p.dur[i] as f64 - 1e-6;
    if let Some(&next) = p.t0.get(i + 1) {
        end = end.min(next - (next.abs() * 4.0 * f64::EPSILON).max(1e-12));
    }
    end.max(t0)
}

/// Zeit am Ende der nächsten (dir > 0) oder vorigen Zeile mit Bewegung (stepLine in simStops.ts)
pub fn step_line(p: &Program, now: f64, dir: i32) -> f64 {
    let n = p.t0.len();
    let Some(mut i) = move_at_time(p, now) else { return 0.0 };
    if dir > 0 {
        if now > EPS {
            let cur = p.line[i];
            while i < n && p.line[i] == cur {
                i += 1;
            }
        }
        if i >= n {
            return p.total_time;
        }
        let l = p.line[i];
        while i + 1 < n && p.line[i + 1] == l {
            i += 1;
        }
        return move_end(p, i);
    }
    let first = first_move_of_line(p, p.line[i]);
    if first > 0 {
        (p.t0[first] - 1e-6).max(0.0)
    } else {
        0.0
    }
}

/// Eine Bewegung vor/zurück (Pfeiltasten): Zeit am Ende der nächsten bzw. vorigen Bewegung. Bewegungen ohne Dauer
/// werden übersprungen, damit jeder Druck wirklich weitergeht. Mitten in einer Bewegung geht „vor“ erst an ihr Ende.
pub fn step_move(p: &Program, now: f64, dir: i32, started: bool) -> f64 {
    let n = p.t0.len();
    let Some(cur) = move_at_time(p, now) else { return 0.0 };
    if dir > 0 && (!started || now + 1e-9 < move_end(p, cur)) {
        return move_end(p, if started { cur } else { 0 });
    }
    let mut ni = cur as i64;
    loop {
        ni += if dir > 0 { 1 } else { -1 };
        if ni < 0 {
            return 0.0;
        }
        if ni >= n as i64 {
            return move_end(p, n - 1);
        }
        let t = move_end(p, ni as usize);
        if move_at_time(p, t) != Some(cur) {
            return t;
        }
    }
}

/// Gehen die Bahnen über das Bett hinaus? (wie update_info in simw.rs; b = minX, minY, minZ, maxX, maxY, maxZ)
pub fn out_of_bed(b: &[f64; 6], bed: [f64; 2]) -> bool {
    b[0] < -0.01 || b[1] < -0.01 || b[3] > bed[0] + 0.01 || b[4] > bed[1] + 0.01
}

/// Zeit wie fmt_time in simw.rs: „m:ss“, ab einer Stunde „h:mm:ss“
pub fn fmt_time(sec: f64) -> String {
    let sec = if sec.is_finite() { (sec.max(0.0) + 0.5).floor() as u64 } else { 0 };
    let (h, m, s) = (sec / 3600, sec % 3600 / 60, sec % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Teile einer G-Code-Zeile für die Farben der Liste (tokenize in src/gcodeRef.ts)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tok {
    G0,
    G,
    M,
    Axis,
    Arc,
    Feed,
    Tool,
    Word,
    Comment,
    Text,
}

pub fn tokens(line: &str) -> Vec<(Tok, &str)> {
    if line.is_empty() {
        return Vec::new();
    }
    if line.starts_with('$') || line.starts_with('%') {
        return vec![(Tok::Text, line)];
    }
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'(' {
            let end = line[i..].find(')').map_or(line.len(), |k| i + k + 1);
            out.push((Tok::Comment, &line[i..end]));
            i = end;
            continue;
        }
        if c == b';' {
            out.push((Tok::Comment, &line[i..]));
            break;
        }
        if c.is_ascii_alphabetic() {
            let mut j = i + 1;
            while j < b.len() && (b[j] == b' ' || b[j] == b'\t') {
                j += 1;
            }
            let num = j;
            if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
                j += 1;
            }
            let d0 = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let mut ok = j > d0;
            if j < b.len() && b[j] == b'.' {
                let mut k = j + 1;
                while k < b.len() && b[k].is_ascii_digit() {
                    k += 1;
                }
                if ok || k > j + 1 {
                    j = k;
                    ok = true;
                }
            }
            if ok {
                let kind = match c.to_ascii_uppercase() {
                    b'G' => {
                        if line[num..j].trim_start_matches('+').parse::<f64>().is_ok_and(|v| v == 0.0) {
                            Tok::G0
                        } else {
                            Tok::G
                        }
                    }
                    b'M' => Tok::M,
                    b'X' | b'Y' | b'Z' | b'A' | b'B' | b'C' => Tok::Axis,
                    b'I' | b'J' | b'K' | b'R' => Tok::Arc,
                    b'F' | b'S' => Tok::Feed,
                    b'T' => Tok::Tool,
                    _ => Tok::Word,
                };
                out.push((kind, &line[i..j]));
                i = j;
            } else {
                out.push((Tok::Text, &line[i..i + 1]));
                i += 1;
            }
            continue;
        }
        let mut j = i;
        while j < b.len() && !b[j].is_ascii_alphabetic() && b[j] != b'(' && b[j] != b';' {
            j += 1;
        }
        out.push((Tok::Text, &line[i..j]));
        i = j;
    }
    out
}

/// Farbe eines Teils (.gc-* in styles.css); None = Farbe der Zeile
fn tok_color(t: Tok) -> Option<Color32> {
    Some(match t {
        Tok::G0 => sim3d::RAPID_COLOR,
        Tok::G => Color32::from_rgb(0x6f, 0xb7, 0xff),
        Tok::M => Color32::from_rgb(0xd5, 0x8b, 0xff),
        Tok::Axis => TEXT,
        Tok::Arc => Color32::from_rgb(0x7f, 0xd6, 0xc2),
        Tok::Feed => Color32::from_rgb(0x8f, 0xd6, 0x6b),
        Tok::Tool => sim3d::HILITE_COLOR,
        Tok::Comment => DIM,
        Tok::Word | Tok::Text => return None,
    })
}

impl SimTab {
    /// das zuletzt gezeigte Material (für die Schnittansicht, simcut.rs)
    pub(crate) fn mat_snap(&self) -> Option<Arc<crate::simmatview::Snap>> {
        self.mat.snap.clone()
    }
    pub(crate) fn under(&mut self) -> &[crate::simcut::Under] {
        if self.mat.under.is_none() {
            let tools = self.mat.setup.as_ref().map_or(&[][..], |s| &s.tools);
            self.mat.under = Some(self.data.as_ref().map(|d| crate::simcut::unders(&d.prog, &self.sect, tools)).unwrap_or_default());
        }
        self.mat.under.as_deref().unwrap_or(&[])
    }
    /// so viele Bewegungen sind an der gezeigten Stelle fertig (noch nicht gestartet = alle)
    pub(crate) fn done_moves(&self) -> usize {
        match (self.started, self.prog()) {
            (true, Some(p)) => position_at(p, self.time).map_or(0, |x| x.0),
            (false, Some(p)) => p.x0.len(),
            _ => 0,
        }
    }
    /// Start eines Test-Bilds (pagelook.rs): Blickrichtung, `CNC_NATIVE_MACHINE=0` = ohne Maschine
    pub(crate) fn look_start(&mut self, view: &str) {
        if let Some(p) = Preset::from_key(view) {
            self.view.set_preset(p);
        }
        if let Ok(m) = std::env::var("CNC_NATIVE_MACHINE") {
            self.show_machine = m != "0";
        }
        if let Ok(m) = std::env::var("CNC_NATIVE_MATERIAL") {
            self.show_material = m != "0";
        }
    }

    /// mit gespeicherten Werten (Ansicht, Eilgänge, Tempo); falsche Werte → ab Werk
    pub fn load(raw: Option<String>) -> Self {
        let v = raw.and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
        let preset = v["view"].as_str().and_then(Preset::from_key).unwrap_or(Preset::Iso);
        let rapids = v["rapids"].as_bool().unwrap_or(true);
        let speed = v["speed"].as_f64().filter(|s| SPEEDS.contains(s)).unwrap_or(DEFAULT_SPEED);
        let show_material = v["material"].as_bool().unwrap_or(true);
        let show_machine = v["machine"].as_bool().unwrap_or(true);
        SimTab {
            section: None,
            view: View3d::new(preset, rapids),
            speed,
            data: None,
            pending: None,
            seek_line: None,
            time: 0.0,
            playing: false,
            started: false,
            hi_line: None,
            last_t: None,
            followed: None,
            scroll_to: None,
            bar_w: (0.0, 0.0),
            bar_h: SIM_BAR,
            visible: (0, 0),
            ctx: None,
            show_material,
            thick_text: String::new(),
            mat: Mat::default(),
            lathe: None,
            lathe_prog: None,
            single: false,
            halt: true,
            feed: 100.0,
            stop: None,
            halts: Vec::new(),
            breaks: Vec::new(),
            rprog: None,
            sect: Vec::new(),
            tools: Vec::new(),
            tool_at: None,
            code_h: 0.0,
            mpts: Vec::new(),
            show_machine,
            rig: crate::simrig::Rig::default(),
            spin_a: 0.0,
            spin_at: 0.0,
            ed: None,
            ed_input: None,
            ed_msg: String::new(),
            ed_confirm: None,
            gref: None,
            live: live::State::default(),
        }
    }

    pub fn prefs_json(&self) -> String {
        json!({ "view": self.view.preset.key(), "rapids": self.view.show_rapids, "speed": self.speed, "material": self.show_material, "machine": self.show_machine }).to_string()
    }

    fn prog(&self) -> Option<&Program> {
        self.data.as_ref().map(|d| &*d.prog).filter(|p| !p.t0.is_empty())
    }

    fn total(&self) -> f64 {
        self.prog().map_or(0.0, |p| p.total_time)
    }

    fn seek(&mut self, t: f64) {
        if self.prog().is_none() {
            return;
        }
        self.started = true;
        self.time = t.clamp(0.0, self.total());
    }

    fn toggle_play(&mut self) {
        if self.prog().is_none() {
            return;
        }
        if !self.playing && self.time >= self.total() - 1e-6 {
            self.time = 0.0;
        }
        self.playing = !self.playing;
        self.started = true;
        self.last_t = None;
        self.stop = None;
    }

    /// Zeile wählen und die Simulation an das Ende ihrer ersten Bewegung setzen
    fn jump_to_line(&mut self, line: u32, scroll: bool) {
        let Some(p) = self.prog() else { return };
        let i = first_move_of_line(p, line);
        let t = if i < p.t0.len() { move_end(p, i) } else { p.total_time };
        self.hi_line = Some(line);
        self.tool_at = None;
        self.playing = false;
        self.seek(t);
        if scroll {
            self.scroll_to = Some(line as usize);
        }
    }

    /// aktuelle Bewegung und Lage des Werkzeugs (None = noch nicht gestartet)
    fn now(&self) -> Option<(usize, [f32; 3])> {
        if !self.started {
            return None;
        }
        position_at(self.prog()?, self.time).map(|(i, _, at)| (i, at))
    }

    fn cur_line(&self) -> Option<u32> {
        let (i, _) = self.now()?;
        self.prog().map(|p| p.line[i])
    }
}

/// Knopf der Simulation (.sim-btn): Rand, beim Überfahren Akzent; `on` = eingeschaltet, `accent` = Abspielen
enum Face<'a> {
    Icon(&'a str),
    Own(&'static str, &'static str),
    Text(&'a str),
    IconText(&'a str, &'a str),
}

fn sim_btn(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, face: Face, on: bool, accent: bool, enabled: bool) -> Response {
    let f = theme::font(9.9, W::Semi);
    let text_w = |t: &str| ui.painter().layout_no_wrap(t.to_string(), f.clone(), TEXT).size().x;
    let w = match &face {
        Face::Icon(_) | Face::Own(..) => 32.0,
        Face::Text(t) => text_w(t) + 18.0,
        Face::IconText(_, t) => 9.0 + 14.0 + 5.0 + text_w(t) + 10.0,
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w.max(32.0), 28.0), if enabled { Sense::click() } else { Sense::hover() });
    let hover = enabled && resp.hovered();
    let (fill, stroke, mut fg) = if on || accent { (ACCENT, ACCENT, Color32::WHITE) } else { (BG_PANEL2, if hover { ACCENT } else { BORDER }, TEXT) };
    if !enabled {
        fg = fg.gamma_multiply(0.4);
    }
    let p = ui.painter();
    p.rect_filled(rect, 6, if enabled { fill } else { fill.gamma_multiply(0.4) });
    p.rect_stroke(rect, 6, Stroke::new(1.0, if hover && (on || accent) { TEXT } else { stroke }), StrokeKind::Inside);
    let c = rect.center();
    match face {
        Face::Icon(name) => icons.paint(ui.ctx(), p, name, Rect::from_center_size(c, egui::Vec2::splat(15.0)), fg),
        Face::Own(name, body) => icons.paint_own(ui.ctx(), p, name, body, 2.0, Rect::from_center_size(c, egui::Vec2::splat(15.0)), fg),
        Face::Text(t) => {
            p.text(c, Align2::CENTER_CENTER, t, f, fg);
        }
        Face::IconText(name, t) => {
            icons.paint(ui.ctx(), p, name, Rect::from_min_size(pos2(rect.min.x + 9.0, c.y - 7.0), egui::Vec2::splat(14.0)), fg);
            p.text(pos2(rect.min.x + 28.0, c.y), Align2::LEFT_CENTER, t, f, fg);
        }
    }
    resp
}

/// Kasten der rechten Spalte (.sim-box) mit Überschrift und Wert rechts daneben
fn sim_box<R>(ui: &mut egui::Ui, title: &str, right: &str, title_col: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(BG_INPUT)
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).font(theme::font(10.8, W::Semi)).color(title_col));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(right).font(theme::mono(9.4)).color(MUTED)).truncate());
                });
            });
            ui.add_space(2.0);
            add(ui)
        })
        .inner
}

fn info_row(ui: &mut egui::Ui, k: &str, v: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(k).font(theme::font(9.8, W::Regular)).color(MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(v).font(theme::mono(9.8)).color(TEXT)).truncate());
        });
    });
}

/// Zeile der G-Code-Liste mit den Farben der App
fn row_job(line: &str, base: Color32, done: bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = theme::mono(10.2);
    for (t, s) in tokens(line) {
        let mut color = tok_color(t).unwrap_or(base);
        if done && tok_color(t).is_some() {
            color = color.gamma_multiply(0.55);
        }
        job.append(s, 0.0, TextFormat { font_id: font.clone(), color, italics: t == Tok::Comment, ..Default::default() });
    }
    job.wrap.max_width = f32::INFINITY;
    job
}

impl App {
    /// G-Code von außen (z. B. aus dem Auftrag-Reiter) in die Simulation geben – nur anzeigen, nie zur Maschine.
    /// Die Seite zeigt man danach mit `self.st.page = shell::Page::Sim`.
    /// Noch ohne Aufrufer: der Auftrag-Reiter (G-Code aus der Zeichnung) kommt in einem eigenen Schritt.
    pub fn sim_load_text(&mut self, name: &str, text: impl Into<Arc<String>>) {
        let text = text.into();
        if text.len() as u64 > MAX_TEXT {
            self.sim_too_big(name);
            return;
        }
        self.sim_start_load(name, text, Source::Job);
    }

    /// Andere Maschine ausgewählt (slots.rs): die Bearbeitung galt dem Job der alten; gezeigt wird der Job der neuen
    pub(crate) fn sim_follow_job(&mut self) {
        self.sim_ed_close();
        if let Some((n, t)) = self.runner.job.as_ref().map(|j| (j.name.clone(), j.lines.join("\n"))) {
            self.sim_load_text(&n, t);
            return;
        }
        if self.sim.pending.as_ref().is_some_and(|p| p.source == Source::Job) {
            self.sim.pending = None;
        }
        if self.sim.data.as_ref().is_some_and(|d| d.source == Source::Job) {
            self.sim.view.set_program(None);
            (self.sim.data, self.sim.rprog, self.sim.playing) = (None, None, false);
            // auch Rohteil, Hinweise, Werkzeuge und Haltepunkte galten dem Job der anderen Maschine
            self.sim.mat = Mat::default();
            (self.sim.lathe, self.sim.lathe_prog, self.sim.stop, self.sim.tool_at) = (None, None, None, None);
            (self.sim.halts, self.sim.breaks, self.sim.sect, self.sim.tools, self.sim.mpts) = (vec![], vec![], vec![], vec![], vec![]);
        }
    }

    fn sim_too_big(&mut self, name: &str) {
        let m = self.tx.tv("nat.simTooBig", &[("name", clean_line(name)), ("mb", (MAX_TEXT / (1024 * 1024)).to_string())]);
        self.log(m);
    }

    /// Lesen im eigenen Faden; das Ergebnis holt sim_poll ab
    fn sim_start_load(&mut self, name: &str, text: impl Into<Arc<String>>, source: Source) {
        // neues Programm: offene Bearbeitung gehört zum alten Text (cnc-job-loaded)
        self.sim_ed_close();
        self.sim_start_parse(name, text.into(), source, false);
    }

    /// Lesen im eigenen Faden; `keep` = nach dem Bearbeiten (Stelle bleibt)
    fn sim_start_parse(&mut self, name: &str, text: Arc<String>, source: Source, keep: bool) {
        let (tx, rx) = mpsc::channel();
        let ctx = self.sim.ctx.clone();
        let mode = self.project.bed_mode(self.project.active).to_string();
        let rot = crate::rpjob::rotary_load(&crate::settings::Settings::load());
        let plan = simmatview::rot_plan(&rot, &mode, source == Source::Job);
        let carve = self.carve_in(&crate::settings::Settings::load());
        // eine eingetippte Dicke gilt nur nach dem Bearbeiten weiter
        let over = if keep { parse_thick(&self.sim.thick_text) } else { None };
        let spawned = std::thread::Builder::new().name("sim-parse".into()).spawn(move || {
            let _ = tx.send(ready(build(text, plan.as_ref()), &carve, over, ctx.clone()));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
        match spawned {
            Ok(_) => {
                self.sim.pending = Some(Pending { rx, name: if keep { name.to_string() } else { clean_line(name) }, source, keep });
                self.sim.playing = false;
            }
            Err(e) => self.log(self.tx.tv("nat.errOpen", &[("e", e.to_string())])),
        }
    }

    /// Ist eine Datei G-Code für die Simulation (nach der Endung)?
    pub fn sim_is_gcode(p: &Path) -> bool {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        EXTS.contains(&import::ext_of(&name).as_str())
    }

    fn sim_open_dialog(&mut self) {
        let exts = import::dialog_exts(&EXTS);
        let list: Vec<&str> = exts.iter().map(String::as_str).collect();
        let picked = crate::filedlg::FileDialog::new().set_title(self.tx.t("stream.dlgTitle")).add_filter(self.tx.t("sim.code"), &list).pick_file();
        if let Some(p) = picked {
            self.sim_open_path(p);
        }
    }

    /// G-Code-Datei in die Simulation (Dialog oder ins Fenster gezogen, während die Seite offen ist)
    pub fn sim_open_path(&mut self, p: PathBuf) {
        // offene Änderungen nicht stillschweigend verwerfen (wie beim Beispiel)
        if self.sim.ed.is_some() {
            self.sim_ed_say(self.tx.t("sim.exEdit"));
            return;
        }
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0) > MAX_TEXT {
            self.sim_too_big(&name);
            return;
        }
        match std::fs::read(&p) {
            Ok(b) => self.sim_start_load(&name, import::decode_text(&b), Source::File),
            Err(e) => self.log(self.tx.tv("nat.errOpen", &[("e", e.to_string())])),
        }
    }

    /// Sobald das eben geladene Programm gelesen ist, diese Zeile zeigen (bewegt nur die Simulation)
    pub(crate) fn sim_line_soon(&mut self, line: u32) {
        self.sim.seek_line = Some(line);
    }

    /// fertig gelesenes Programm übernehmen
    fn sim_poll(&mut self) {
        let Some(pd) = &self.sim.pending else { return };
        let got = match pd.rx.try_recv() {
            Ok(l) => Some(l),
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        let Some(pd) = self.sim.pending.take() else { return };
        let Some(Ready { l, rprog, halts, sect, tools, cp, mat }) = got else {
            let m = format!("{} {}", self.tx.t("imp.error"), pd.name);
            self.log(m);
            return;
        };
        let first_note = l.prog.notes.first().filter(|_| !pd.keep).map(|n| (n.line, self.note_text(n)));
        let notes = l.prog.notes.len();
        self.sim.view.set_program(Some(l.prog.clone()));
        let s = &mut self.sim;
        (s.rprog, s.halts, s.sect, s.tools, s.tool_at, s.mat) = (Some(rprog), halts, sect, tools, None, mat);
        s.breaks = Vec::new(); // Zeilen verschieben sich beim Bearbeiten
        let total = l.prog.total_time;
        s.data = Some(Data { name: pd.name.clone(), source: pd.source, text: l.text, starts: l.starts, prog: l.prog, rot: l.rot, cmd: l.cmd, cp });
        if pd.keep {
            // nach dem Bearbeiten: Stelle, Auswahl, Messpunkte und Dicke bleiben
            s.time = s.time.min(total);
            s.followed = None;
        } else {
            (s.stop, s.mpts) = (None, Vec::new());
            (s.time, s.playing, s.started, s.hi_line, s.followed, s.scroll_to) = (0.0, false, false, None, None, Some(0));
            s.thick_text.clear();
        }
        // nur für Bildschirmfotos beim Entwickeln: an diese Stelle (Anteil 0…1) springen; zeigt nur, startet nichts
        if let Some(f) = std::env::var("CNC_CRAFT_NATIVE_SIM_SEEK").ok().and_then(|v| v.parse::<f64>().ok()).filter(|f| (0.0..=1.0).contains(f) && !pd.keep) {
            let t = s.total() * f;
            s.seek(t);
        }
        // Zeile aus dem Ergebnis des Prüf-Laufs (chkrun.rs)
        if let Some(l) = self.sim.seek_line.take().filter(|_| pd.source == Source::Job) {
            self.sim.jump_to_line(l, true);
        }
        if pd.source == Source::File && !pd.keep {
            self.log(self.tx.tv("nat.opened", &[("name", pd.name)]));
        }
        if let Some((line, text)) = first_note {
            let m = self.tx.tv("sim.noteLog", &[("n", notes.to_string()), ("line", (line + 1).to_string()), ("text", text)]);
            self.log(m);
        }
    }

    /// Hinweis zu einem nicht nachgebildeten Befehl (note_text in simw.rs)
    fn note_text(&self, n: &gcodesim::Note) -> String {
        let mut s = self.tx.tv(&format!("sim.note.{}", n.kind), &[("c", clean_line(&n.code))]);
        if n.count > 1 {
            s += &format!(" ({}×)", n.count);
        }
        s
    }

    fn sim_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) || self.sim.gref.is_some() || self.sim.ed_confirm.is_some() {
            return;
        }
        if self.sim_ed_keys(ctx) {
            return;
        }
        let k = ctx.input_mut(|i| [Key::Space, Key::Home, Key::End, Key::ArrowLeft, Key::ArrowRight].map(|k| i.consume_key(Modifiers::NONE, k)));
        let s = &mut self.sim;
        // solange sie dem Job folgt, gibt es nichts abzuspielen
        if s.live.on {
            return;
        }
        let Some(p) = s.prog() else { return };
        let total = p.total_time;
        if k[0] {
            s.toggle_play();
        }
        if k[1] {
            s.seek(0.0);
        }
        if k[2] {
            s.seek(total);
        }
        for (pressed, dir) in [(k[3], -1), (k[4], 1)] {
            if pressed {
                if let Some(p) = s.prog() {
                    let t = step_move(p, s.time, dir, s.started);
                    s.playing = false;
                    s.seek(t);
                }
            }
        }
    }

    /// Zeit weiter (Abspielen) und die Liste der aktuellen Zeile folgen lassen
    fn sim_tick(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let s = &mut self.sim;
        if s.playing {
            let total = s.total();
            let dt = s.last_t.map_or(0.0, |l| (now - l).clamp(0.0, 0.1));
            // Vorschub gilt nicht für Eilgänge (tick in simw.rs)
            let f = match s.prog().and_then(|p| move_at_time(p, s.time).map(|i| p.kind[i])) {
                Some(k) if k != gcodesim::MOVE_RAPID => s.feed / 100.0,
                _ => 1.0,
            };
            let to = s.time + dt * s.speed * f;
            let use_halts = s.halt && !s.halts.is_empty();
            let stop = match &s.rprog {
                Some(rp) if s.single || !s.breaks.is_empty() || use_halts => simextra::next_stop(rp, s.time, to, s.single, &s.breaks, if s.halt { &s.halts } else { &[] }),
                _ => None,
            };
            s.time = stop.map_or(to, |st| st.time).min(total);
            if let Some(st) = stop {
                s.playing = false;
                s.stop = Some(st);
                if st.why != "single" {
                    s.scroll_to = Some(st.line as usize);
                }
            }
            if s.time >= total {
                s.playing = false;
            }
            ctx.request_repaint();
        }
        s.last_t = Some(now);
        // nur für Bilder: `CNC_NATIVE_TIME` = Stelle des Ablaufs in Sekunden oder in Prozent („62%“)
        static LOOK_T: std::sync::OnceLock<Option<(f64, bool)>> = std::sync::OnceLock::new();
        let read = || std::env::var("CNC_NATIVE_TIME").ok().and_then(|v| Some((v.trim_end_matches('%').parse().ok()?, v.ends_with('%'))));
        if let Some((t, part)) = *LOOK_T.get_or_init(read) {
            if !s.started && s.prog().is_some() {
                s.seek(if part { s.total() * t / 100.0 } else { t });
            }
        }
        if s.pending.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let line = s.cur_line();
        if line != s.followed {
            s.followed = line;
            if let Some(l) = line.map(|l| l as usize) {
                if l < s.visible.0 + 2 || l + 3 > s.visible.1 {
                    s.scroll_to = Some(l);
                }
            }
        }
    }

    /// die ganze Seite (alles unter der Kopfleiste, volle Breite: das rechte Feld der Zeichnung fehlt hier wie in der App)
    pub fn sim_page(&mut self, ui: &mut egui::Ui, r: Rect) {
        let ctx = ui.ctx().clone();
        self.sim.ctx = Some(ctx.clone());
        self.sim_poll();
        self.sim_keys(&ctx);
        self.sim_live_tick(&ctx);
        self.sim_tick(&ctx);
        self.sim_carve_tick();
        self.sim.view.set_bed(self.project.bed);
        // nur zum Vergleichen beim Entwickeln: dieses Beispiel einmal laden (zeigt nur, startet nichts)
        if self.sim.data.is_none() && self.sim.pending.is_none() {
            if let Ok(id) = std::env::var("CNC_CRAFT_NATIVE_SIM_EXAMPLE") {
                self.sim_example(&id);
            }
        }
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        // rechte Spalte wie .sim-layout: clamp(320px, 28vw, 440px)
        let side_w = (r.width() * 0.28).clamp(320.0, 440.0);
        let side = Rect::from_min_max(pos2(r.max.x - side_w, r.min.y), r.max);
        let main = Rect::from_min_max(r.min, pos2(side.min.x - 1.0, r.max.y));
        p.line_segment([pos2(side.min.x - 0.5, r.min.y), pos2(side.min.x - 0.5, r.max.y)], Stroke::new(1.0, BORDER_SUBTLE));
        let bar = Rect::from_min_size(main.min, vec2(main.width(), self.sim.bar_h.max(SIM_BAR)));
        let ctl = Rect::from_min_max(pos2(main.min.x, main.max.y - 76.0), main.max);
        let view_r = Rect::from_min_max(pos2(main.min.x, bar.max.y), pos2(main.max.x, ctl.min.y));
        self.sim_toolbar(ui, bar);
        self.sim_view(ui, view_r);
        self.sim_live_badge(ui, view_r);
        self.sim_controls(ui, ctl);
        self.sim_side(ui, side);
        self.sim_ed_watch();
        self.sim_ed_confirm_window(&ctx);
        if let Some(mut w) = self.sim.gref.take() {
            if crate::grefwin::show(&ctx, &self.tx, &mut w) {
                self.sim.gref = Some(w);
            }
        }
    }

    /// Beispiel zeigen (nur Simulation, wird nie zum Job)
    fn sim_example(&mut self, id: &str) {
        // läuft ein Job, bleibt seine Anzeige stehen; offene Änderungen nicht stillschweigend verwerfen
        if self.link.job.is_some() || self.link.has_job() {
            self.log(self.tx.t("stream.alreadyRunning"));
            return;
        }
        if self.sim.ed.is_some() {
            self.sim_ed_say(self.tx.t("sim.exEdit"));
            return;
        }
        let Some(lines) = simextra::example(id) else { return };
        let name = self.tx.t(&format!("sim.ex.{id}"));
        self.sim_start_load(&name, lines.join("\n"), Source::Example);
        let m = self.tx.tv("sim.exLoaded", &[("name", name)]);
        self.log(m);
    }

    fn sim_toolbar(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, BORDER));
        let src = match &self.sim.data {
            Some(d) => {
                let k = match d.source {
                    Source::File => "sim.code",
                    Source::Job => "sim.sourceJob",
                    Source::Example => "sim.sourceExample",
                };
                format!("{}: {}", self.tx.t(k), d.name)
            }
            None => self.tx.t("sim.noProgram"),
        };
        let (mut preset, mut fit, mut example, mut measure, mut open) = (None, false, None, false, false);
        let mut rapids = self.sim.view.show_rapids;
        let mut machine = self.sim.show_machine;
        let now = self.sim.view.preset;
        let has_mat = self.sim.mat.carver.is_some();
        let show_mat = self.sim.show_material;
        let measuring = self.sim.view.measuring;
        let cyl_mill = self.sim.data.as_ref().is_some_and(|d| d.rot.is_some()) && self.sim.mat.setup.as_ref().is_some_and(|s| s.kind == "mill");
        let auto_s = self.sim.mat.setup.as_ref().map_or(String::new(), |s| crate::jsmath::js_num(s.auto));
        let mut thick = self.sim.thick_text.clone();
        let (mut thick_done, mut set_mat) = (false, None);
        let can_cut = self.sim.mat.setup.as_ref().is_some_and(|s| s.kind == "mill") && !cyl_mill;
        let mut cutting = self.sim.section.is_some();
        let tx = &self.tx;
        let icons = &mut self.icons;
        let small = theme::font(9.6, W::Regular);
        // Rechts Material und Bahnen, links davon Ansicht, Messen und Beispiele. Reicht die Breite nicht für beides in einer
        // Zeile (Breiten aus dem letzten Bild), kommt das Material darunter; `sim_page` gibt der Leiste dann mehr Höhe
        let row = Rect::from_min_size(r.min + vec2(10.0, 6.0), vec2(r.width() - 20.0, 28.0));
        let (was_a, was_b) = self.sim.bar_w;
        let one = was_a + was_b + 140.0 <= row.width();
        let flow = Layout::right_to_left(Align::Center).with_main_wrap(true);
        let mut width = (0.0, 0.0);
        let views = Rect::from_min_max(row.min, pos2(row.max.x - if one { was_b } else { 0.0 }, row.max.y));
        let views_used = ui.scope_builder(UiBuilder::new().max_rect(views).layout(flow), |ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 5.0);
            ui.add_space(6.0);
            if sim_btn(ui, icons, Face::IconText("measure", &tx.t("sim.measure")), measuring, false, true).on_hover_text(tx.t("sim.measureTip")).clicked() {
                measure = true;
            }
            ui.add_space(6.0);
            if sim_btn(ui, icons, Face::Icon("fullscreen"), false, false, true).on_hover_text(tx.t("sim.fitTip")).clicked() {
                fit = true;
            }
            for (pr, key, tip) in [(Preset::Front, "sim.viewFront", "sim.viewFrontTip"), (Preset::Iso, "sim.view3d", "sim.view3dTip"), (Preset::Top, "sim.viewTop", "sim.viewTopTip")] {
                if sim_btn(ui, icons, Face::Text(&tx.t(key)), now == pr, false, true).on_hover_text(tx.t(tip)).clicked() {
                    preset = Some(pr);
                }
            }
            ui.add_space(6.0);
            // Beispiele (nur zum Ansehen)
            crate::controls::combo("sim-example")
                .selected_text(RichText::new(tx.t("sim.exTitle")).font(theme::font(9.8, W::Regular)).color(TEXT))
                .width(130.0)
                .show_ui(ui, |ui| {
                    // G-Code-Datei öffnen (die App lädt Dateien über den Job; hier geht es auch direkt)
                    if ui.selectable_label(false, tx.t("stream.dlgTitle")).on_hover_text(tx.t("nat.simOpenTip")).clicked() {
                        open = true;
                    }
                    ui.separator();
                    for id in simextra::EXAMPLES {
                        if ui.selectable_label(false, tx.t(&format!("sim.ex.{id}"))).clicked() {
                            example = Some(id);
                        }
                    }
                })
                .response
                .on_hover_text(tx.t("sim.exTip"));
            ui.add_space(8.0);
            width.0 = ui.min_rect().width();
            if ui.available_rect_before_wrap().width() < 60.0 {
                return;
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(src).font(theme::font(10.4, W::Bold)).color(TEXT)).truncate());
            });
        }).response.rect;
        let low = if one { row } else { Rect::from_min_size(pos2(row.min.x, views_used.max.y + 5.0), row.size()) };
        let mat_used = ui.scope_builder(UiBuilder::new().max_rect(low).layout(flow), |ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 5.0);
            if has_mat {
                if show_mat && !cyl_mill {
                    ui.label(RichText::new("mm").font(small.clone()).color(MUTED));
                    let r = ui.add(crate::theme::line(&mut thick).hint_text(auto_s.clone()).desired_width(40.0).font(theme::font(10.0, W::Regular)).margin(vec2(5.0, 3.0)));
                    if r.lost_focus() {
                        thick = crate::calcnum::resolve(&thick);
                        thick_done = true;
                    }
                    ui.label(RichText::new(tx.t("sim.thick")).font(small.clone()).color(MUTED)).on_hover_text(tx.t("sim.thickTip"));
                    ui.add_space(4.0);
                }
                if show_mat && can_cut {
                    if sim_btn(ui, icons, Face::Text(&tx.t("sct.btn")), cutting, false, true).on_hover_text(tx.t("sct.btnTip")).clicked() {
                        cutting = !cutting;
                    }
                    ui.add_space(4.0);
                }
                if show_mat {
                    crate::controls::check(ui, &mut machine, RichText::new(tx.t("sim.machine")).font(small.clone()).color(MUTED)).on_hover_text(tx.t("sim.machineTip"));
                    ui.add_space(4.0);
                }
                if sim_btn(ui, icons, Face::IconText("wave", &tx.t("sim.pathsOnly")), !show_mat, false, true).on_hover_text(tx.t("sim.pathsOnlyTip")).clicked() {
                    set_mat = Some(false);
                }
                if sim_btn(ui, icons, Face::IconText("wood", &tx.t("sim.material")), show_mat, false, true).on_hover_text(tx.t("sim.materialTip")).clicked() {
                    set_mat = Some(true);
                }
                ui.add_space(6.0);
            }
            crate::controls::check(ui, &mut rapids, RichText::new(tx.t("sim.showRapids")).font(small.clone()).color(MUTED));
            width.1 = ui.min_rect().width();
        }).response.rect;
        self.sim.bar_w = width;
        let high = if one { SIM_BAR } else { mat_used.max.y + 6.0 - r.min.y };
        if (high - self.sim.bar_h).abs() > 0.5 {
            self.sim.bar_h = high;
            ui.ctx().request_repaint();
        }
        self.sim.view.show_rapids = rapids;
        self.sim.show_machine = machine;
        self.sim.thick_text = thick;
        if cutting != self.sim.section.is_some() {
            self.sim.section = cutting.then(Default::default);
        }
        if thick_done {
            let want = parse_thick(&self.sim.thick_text);
            let cur = self.sim.mat.setup.as_ref().map(|s| want.unwrap_or(s.auto));
            if cur.is_some_and(|c| c != self.sim.mat.thick) {
                self.sim_rebuild_carve();
            }
        }
        if let Some(m) = set_mat {
            self.sim.show_material = m;
        }
        if let Some(pr) = preset {
            self.sim.view.set_preset(pr);
        }
        if fit {
            self.sim.view.fit();
        }
        if measure {
            self.sim.view.measuring = !measuring;
            self.sim.mpts.clear();
        }
        if let Some(id) = example {
            self.sim_example(id);
        }
        if open {
            self.sim_open_dialog();
        }
    }

    /// Drehbank: Szene zum Programm (rebuild_lathe in simw.rs); false = keine Drehteil-Ansicht
    fn sim_lathe_ready(&mut self) -> bool {
        let lathe = self.project.bed_mode(self.project.active) == "lathe";
        let Some(d) = self.sim.data.as_ref().filter(|d| lathe && !d.prog.x0.is_empty() && d.prog.x0.len() <= LATHE_MAX) else {
            self.sim.lathe = None;
            self.sim.lathe_prog = None;
            return false;
        };
        if !self.sim.lathe_prog.as_ref().is_some_and(|p| Arc::ptr_eq(p, &d.prog)) {
            let st = crate::settings::Settings::load();
            let read = |k: &str| st.get(k).filter(|r| !r.is_empty()).and_then(|r| serde_json::from_str::<Value>(&r).ok()).unwrap_or(Value::Null);
            let set = crate::latheset::clean(&read(crate::lathewin::KEY));
            let tools = crate::latheset::clean_tools(&read(crate::lathewin::KEY_TOOLS));
            let (moves, used) = crate::lathe3d::program_moves(&d.prog, &d.text, crate::lathe3d::x_factor(&set), &tools);
            let keep = self.sim.lathe.is_some();
            let v = self.sim.lathe.get_or_insert_with(crate::lathe3d::LatheView::new);
            v.set_scene(Some(crate::lathe3d::Scene::new(&set, moves, used)), keep);
            self.sim.lathe_prog = Some(d.prog.clone());
        }
        true
    }

    fn sim_view(&mut self, ui: &mut egui::Ui, r: Rect) {
        if self.sim.show_material && self.sim_lathe_ready() {
            let target = match (self.sim.started, self.sim.prog()) {
                (true, Some(p)) => position_at(p, self.sim.time).map_or((-1, 0.0), |(i, f, _)| (i as i64, f)),
                _ => (-1, 0.0),
            };
            let playing = self.sim.playing || (self.sim.live.on && self.sim.live.moving);
            let cut_label = self.tx.t("sim.latheCut");
            let cut_tip = self.tx.t("sim.latheCutTip");
            if let Some(v) = self.sim.lathe.as_mut() {
                v.set_progress(target.0, target.1);
                v.turn(playing);
                ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
                    v.ui(ui, r.size());
                });
                ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_size(r.min + vec2(10.0, 8.0), vec2(220.0, 22.0))), |ui| {
                    crate::controls::check(ui, &mut v.cut, cut_label).on_hover_text(cut_tip);
                });
                if playing {
                    ui.ctx().request_repaint();
                }
            }
            self.sim_lathe_legend(ui, r);
            return;
        }
        let now = self.sim.now();
        let material = if self.sim.show_material { self.sim.mat.mesh.clone() } else { None };
        let has_mat = material.is_some();
        // Drehachse: das Teil dreht sich in der Materialansicht mit (simmat.rs, spinNow in simCarve.ts)
        let spin = self.sim.data.as_ref().and_then(|d| d.rot.as_ref()).map(|ri| {
            let i = now.map_or(0, |x| x.0);
            let theta = ri.theta.as_ref().filter(|t| !t.is_empty()).map(|t| t[i.min(t.len() - 1)]);
            sim3d::Spin { r: ri.r as f32, along_y: ri.along_y, theta }
        });
        let rig = if has_mat && spin.is_none() { self.sim_rig(now) } else { Vec::new() };
        let sc = Scene { cur: now.map(|x| x.0), tool: now.map_or([0.0; 3], |x| x.1), hi_line: self.sim.hi_line, material, spin, rig };
        let view = &mut self.sim.view;
        view.measuring &= self.sim.data.as_ref().is_some_and(|d| d.rot.is_none());
        let click = ui.scope_builder(UiBuilder::new().max_rect(r), |ui| view.ui(ui, &sc)).inner;
        match click {
            Click::Move(i) => {
                if let Some(line) = self.sim.prog().map(|p| p.line[i]) {
                    let t = self.sim.prog().map_or(0.0, |p| move_end(p, i));
                    let s = &mut self.sim;
                    s.hi_line = Some(line);
                    if let Some(ed) = s.ed.as_mut() {
                        ed.sel = Some(line as usize);
                    }
                    s.playing = false;
                    s.seek(t);
                    s.scroll_to = Some(line as usize);
                }
            }
            Click::At(pos) => {
                if let Some(q) = self.sim_point_at(pos) {
                    let m = &mut self.sim.mpts;
                    if m.len() >= 2 {
                        m.clear();
                    }
                    m.push(q);
                }
            }
            Click::Miss => self.sim.hi_line = None,
            Click::None => {}
        }
        if self.sim.view.measuring {
            self.sim_measure_overlay(ui, r);
        }
        if has_mat {
            self.sim_mat_legend(ui, r);
            self.sim_cut_box(ui, r);
        } else if self.sim.prog().is_some() {
            sim3d::legend(ui, r, &self.tx.t("sim.legendCut"), &self.tx.t("sim.legendRapid"), &self.tx.t("sim.legendTravel"));
        } else {
            let k = if self.sim.pending.is_some() { "sim.preparing" } else if self.sim.data.is_some() { "sim.noProgram" } else { "sim.emptyHint" };
            let g = ui.painter().layout(self.tx.t(k), theme::font(11.5, W::Regular), MUTED, (r.width() - 80.0).max(60.0));
            let at = r.center() - g.size() / 2.0;
            ui.painter_at(r).galley(at, g, MUTED);
        }
    }

    /// Maschine und Werkzeug für die Material-Ansicht (render in simmat.rs): Netze nur bei Änderung neu, je Bild verschoben
    fn sim_rig(&mut self, now: Option<(usize, [f32; 3])>) -> Vec<(Arc<crate::mesh3d::GpuMesh>, Vec<crate::mesh3d::Style>)> {
        if !crate::mesh3d::ready() {
            return Vec::new();
        }
        let Some(setup) = self.sim.mat.setup.as_ref() else { return Vec::new() };
        let Some(sn) = self.sim.mat.snap.clone() else { return Vec::new() };
        let kind = setup.kind;
        let Some(d) = self.sim.data.as_ref() else { return Vec::new() };
        let p = &*d.prog;
        // Fräser der Stelle (toolOf in simCarve.ts)
        let tool = if kind == "mill" {
            let m = now.map_or(0, |x| x.0).min(p.line.len().saturating_sub(1));
            let line = p.line.get(m).copied().unwrap_or(0) as usize;
            let k = self.sim.sect.get(line).copied().unwrap_or(0).max(0) as usize;
            setup.tools.get(k.min(setup.tools.len().saturating_sub(1))).cloned().flatten()
        } else {
            None
        };
        self.sim.rig.set_tool(kind, tool.as_ref());
        if self.sim.show_machine {
            // Schritt 2 „Lasern“ einer Fräse: das Rohteil liegt weiter auf ihrem Tisch, nicht auf Waben
            let table = if kind == "laser" && self.project.laser_step() { "mill" } else { kind };
            let zones = if table == "mill" { crate::gcode::keep_zones(self.project.shapes()) } else { Vec::new() };
            self.sim.rig.set_env(table, self.project.bed, sn.t, &zones);
        }
        // Fräser dreht sich beim Abspielen (gut 1 Umdrehung je Sekunde, nur fürs Auge)
        let t = self.sim.ctx.as_ref().map_or(0.0, |c| c.input(|i| i.time));
        let cutting = now.is_some_and(|(i, _)| p.kind.get(i).copied() == Some(gcodesim::MOVE_CUT));
        let moving = now.is_some_and(|(i, _)| p.kind.get(i).copied() != Some(gcodesim::MOVE_TRAVEL));
        if (self.sim.playing || (self.sim.live.on && self.sim.live.moving)) && moving && kind == "mill" {
            let dt = (t - self.sim.spin_at).clamp(0.0, 0.1);
            self.sim.spin_a = ((self.sim.spin_a as f64 - dt * std::f64::consts::TAU * 1.2) % std::f64::consts::TAU) as f32;
        }
        self.sim.spin_at = t;
        let at = now.map(|(_, tool)| crate::simrig::At { tool, on: cutting, spin: self.sim.spin_a });
        self.sim.rig.items(self.sim.show_machine, at.as_ref(), kind == "laser")
    }

    /// Kamera der Ansicht wie camera() in simView.ts (für das Messen)
    fn sim_camera(&self) -> simextra::Camera {
        let c = &self.sim.view.cam;
        let size = self.sim.view.size;
        simextra::Camera {
            yaw: c.yaw as f64,
            pitch: c.pitch as f64,
            scale: c.scale as f64,
            ox: (size.x / 2.0 + c.pan.x) as f64,
            oy: (size.y / 2.0 + c.pan.y) as f64,
            cx: c.center[0] as f64,
            cy: c.center[1] as f64,
            cz: c.center[2] as f64,
        }
    }

    /// Punkt zum Messen an dieser Stelle (pointAt in simView.ts): Material der Fräse = Oberfläche, Laser/Plasma = Ebene,
    /// sonst die nächste Bahn mit Fang an ihren Enden
    fn sim_point_at(&self, at: Pos2) -> Option<simextra::MPoint> {
        let d = self.sim.data.as_ref().filter(|d| d.rot.is_none())?;
        let p = &*d.prog;
        let cam = self.sim_camera();
        let (sx, sy) = (at.x as f64, at.y as f64);
        if self.sim.show_material {
            if let Some(sn) = self.sim.mat.snap.as_ref().filter(|s| s.cyl.is_none()) {
                if sn.kind == 0 {
                    let g = simextra::HeightGrid { nx: sn.nx, ny: sn.ny, x0: sn.x0, y0: sn.y0, cell: sn.cell, t: sn.t, h: &sn.v };
                    return simextra::surface_hit(sx, sy, &cam, &g);
                }
                let (x, y) = simextra::ray_at(sx, sy, 0.0, &cam)?;
                return Some(simextra::MPoint { x, y, z: 0.0, kind: "flat" });
            }
        }
        let pr = self.sim.view.cam.proj(self.sim.view.size);
        let i = sim3d::pick(p, &pr, at, self.sim.view.show_rapids)?;
        let a = pr.at([p.x0[i], p.y0[i], p.z0[i]]);
        let b = pr.at([p.x1[i], p.y1[i], p.z1[i]]);
        if a.distance(at) < 8.0 {
            return Some(simextra::MPoint { x: p.x0[i] as f64, y: p.y0[i] as f64, z: p.z0[i] as f64, kind: "end" });
        }
        if b.distance(at) < 8.0 {
            return Some(simextra::MPoint { x: p.x1[i] as f64, y: p.y1[i] as f64, z: p.z1[i] as f64, kind: "end" });
        }
        let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
        let l2 = dx * dx + dy * dy;
        let u = if l2 > 1e-9 { (((sx - a.x as f64) * dx + (sy - a.y as f64) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let lerp = |p0: f32, p1: f32| p0 as f64 + (p1 as f64 - p0 as f64) * u;
        Some(simextra::MPoint { x: lerp(p.x0[i], p.x1[i]), y: lerp(p.y0[i], p.y1[i]), z: lerp(p.z0[i], p.z1[i]), kind: "path" })
    }

    /// Messen: Linie, Punkte und Kasten mit den Werten (sim_scene_measure und show_measure in simw.rs)
    fn sim_measure_overlay(&self, ui: &egui::Ui, r: Rect) {
        let p = ui.painter_at(r);
        let pr = self.sim.view.cam.proj(r.size());
        let at = |q: &simextra::MPoint| pr.at([q.x as f32, q.y as f32, q.z as f32]) + r.min.to_vec2();
        let pts = &self.sim.mpts;
        let fx = |v: f64| crate::jsmath::to_fixed(v, 2);
        if pts.len() == 2 {
            let (a, b) = (at(&pts[0]), at(&pts[1]));
            p.line_segment([a, b], Stroke::new(2.0, sim3d::HILITE_COLOR));
            let m = simextra::measured(&pts[0], &pts[1]);
            let mid = pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0 - 10.0);
            let g = p.layout_no_wrap(format!("{} mm", fx(m.d3)), theme::font(10.4, W::Bold), sim3d::HILITE_COLOR);
            let br = Rect::from_center_size(mid, g.size() + vec2(10.0, 6.0));
            p.rect_filled(br, 4.0, Color32::from_rgba_unmultiplied(14, 14, 18, 215));
            p.galley(br.min + vec2(5.0, 3.0), g, sim3d::HILITE_COLOR);
        }
        for q in pts {
            let s = at(q);
            p.circle_filled(s, 4.0, sim3d::HILITE_COLOR);
            p.circle_stroke(s, 4.0, Stroke::new(1.5, Color32::from_rgb(0x14, 0x14, 0x18)));
        }
        // Kasten oben links
        let tx = &self.tx;
        let mut lines: Vec<String> = Vec::new();
        if pts.len() == 2 {
            let m = simextra::measured(&pts[0], &pts[1]);
            lines.push(format!("{} {} mm", tx.t("sim.mDist"), fx(m.d3)));
            lines.push(format!("ΔX {}  ΔY {}  ΔZ {}", fx(m.dx), fx(m.dy), fx(m.dz)));
            lines.push(format!("{} {} mm · {}°", tx.t("sim.mFlat"), fx(m.xy), fx(m.angle)));
        } else {
            let rot = self.sim.data.as_ref().is_some_and(|d| d.rot.is_some());
            lines.push(tx.t(if !pts.is_empty() {
                "sim.mSecond"
            } else if rot {
                "sim.mRotary"
            } else {
                "sim.mFirst"
            }));
        }
        if let Some(h) = self.sim.view.hover.and_then(|h| self.sim_point_at(h)) {
            lines.push(format!("X {}  Y {}  Z {}", fx(h.x), fx(h.y), fx(h.z)));
        }
        if self.sim.show_material && pts.iter().any(|q| q.kind == "surface") {
            if let Some(sn) = &self.sim.mat.snap {
                lines.push(tx.tv("sim.mAcc", &[("c", fx(sn.cell))]));
            }
        }
        let g = p.layout(lines.join("\n"), theme::mono(9.8), TEXT, 360.0);
        let br = Rect::from_min_size(r.min + vec2(10.0, 10.0), g.size() + vec2(16.0, 12.0));
        p.rect_filled(br, 6.0, Color32::from_rgba_unmultiplied(14, 14, 18, 215));
        p.rect_stroke(br, 6.0, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        p.galley(br.min + vec2(8.0, 6.0), g, TEXT);
    }

    fn sim_controls(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, BORDER));
        // folgt sie dem Job, sind Abspielen, Sprünge und Regler gesperrt (wie in der App)
        let has = self.sim.prog().is_some() && !self.sim.live.on;
        let total = self.sim.total();
        let time_s = format!("{} / {}", fmt_time(self.sim.time), fmt_time(total));
        let (playing, mut speed) = (self.sim.playing, self.sim.speed);
        let (mut single, mut halt, mut feed) = (self.sim.single, self.sim.halt, self.sim.feed);
        let feed_s = simextra::feed_label(feed, self.sim.rprog.as_ref());
        let stop_s = self.sim.stop.filter(|s| s.why != "single").map(|s| self.tx.tv(&format!("sim.stop.{}", s.why), &[("n", crate::jsmath::js_num(s.line + 1.0))]));
        let mut t = self.sim.time;
        let tx = &self.tx;
        let icons = &mut self.icons;
        // Werkzeuge: Ziel der beiden Knöpfe und „2/3“ (nur, wenn das Programm wechselt)
        let tools = &self.sim.tools;
        let tool_no = tools::tool_now(tools, t);
        let tool_tip = |key: &str, n: Option<usize>| {
            let Some(at) = n.map(|n| (n, &tools[n])) else { return tx.t(if tools.len() < 2 { "sim.oneTool" } else { key }) };
            let which = tx.tv("sim.toolOf", &[("n", (at.0 + 1).to_string()), ("total", tools.len().to_string())]);
            let note = if at.1.note.is_empty() { String::new() } else { format!("\n{}", at.1.note) };
            format!("{}\n{which}{note}", tx.t(key))
        };
        #[derive(Clone, Copy)]
        enum Act {
            Start,
            Toggle,
            End,
            Seek(f64),
            Line(i32),
            Tool(usize),
        }
        let mut act = None;
        let small = theme::font(9.6, W::Regular);
        let row1 = Rect::from_min_size(r.min + vec2(10.0, 6.0), vec2(r.width() - 20.0, 30.0));
        ui.scope_builder(UiBuilder::new().max_rect(row1).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if sim_btn(ui, icons, Face::Icon("prev"), false, false, has).on_hover_text(tx.t("sim.toStartTip")).clicked() {
                act = Some(Act::Start);
            }
            let to = tools::step_tool(tools, t, -1);
            if sim_btn(ui, icons, Face::Own("simToolBack", ICO_TOOL_BACK), false, false, has && to.is_some()).on_hover_text(tool_tip("sim.prevToolTip", to)).clicked() {
                act = to.map(Act::Tool);
            }
            let icon = if playing { "pause" } else { "play" };
            if sim_btn(ui, icons, Face::Icon(icon), false, true, has).on_hover_text(tx.t("sim.playTip")).clicked() {
                act = Some(Act::Toggle);
            }
            let to = tools::step_tool(tools, t, 1);
            if sim_btn(ui, icons, Face::Own("simToolFwd", ICO_TOOL_FWD), false, false, has && to.is_some()).on_hover_text(tool_tip("sim.nextToolTip", to)).clicked() {
                act = to.map(Act::Tool);
            }
            if sim_btn(ui, icons, Face::Icon("next"), false, false, has).on_hover_text(tx.t("sim.toEndTip")).clicked() {
                act = Some(Act::End);
            }
            if tools.len() > 1 {
                let r = ui.label(RichText::new(format!("{}/{}", tool_no + 1, tools.len())).font(theme::mono(10.0)).color(MUTED));
                r.on_hover_text(tool_tip("sim.toolNow", Some(tool_no)));
            }
            // Abspiel-Tempo (Auswahl wie die App)
            crate::controls::combo("sim-speed")
                .selected_text(RichText::new(format!("{speed}×")).font(theme::mono(10.0)).color(TEXT))
                .width(58.0)
                .show_ui(ui, |ui| {
                    for s in SPEEDS {
                        ui.selectable_value(&mut speed, s, format!("{s}×"));
                    }
                })
                .response
                .on_hover_text(tx.t("sim.speedTip"));
            ui.add_space(6.0);
            let tw = ui.painter().layout_no_wrap(time_s.clone(), theme::mono(10.4), TEXT).size().x;
            ui.spacing_mut().slider_width = (ui.available_width() - tw - 16.0).max(40.0);
            let slider = egui::Slider::new(&mut t, 0.0..=total.max(1e-9)).show_value(false).smart_aim(false);
            if ui.add_enabled(has, slider).changed() {
                act = Some(Act::Seek(t));
            }
            ui.label(RichText::new(time_s).font(theme::mono(10.4)).color(TEXT));
        });
        let row2 = Rect::from_min_size(pos2(r.min.x + 10.0, r.min.y + 42.0), vec2(r.width() - 20.0, 28.0));
        ui.scope_builder(UiBuilder::new().max_rect(row2).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for (name, body, tip, dir) in [("simStepBack", ICO_STEP_BACK, "sim.prevTip", -1), ("simStepFwd", ICO_STEP_FWD, "sim.nextTip", 1)] {
                if sim_btn(ui, icons, Face::Own(name, body), false, false, has).on_hover_text(tx.t(tip)).clicked() {
                    act = Some(Act::Line(dir));
                }
            }
            ui.add_space(8.0);
            crate::controls::check(ui, &mut single, RichText::new(tx.t("sim.single")).font(small.clone()).color(MUTED)).on_hover_text(tx.t("sim.singleTip"));
            ui.add_space(4.0);
            crate::controls::check(ui, &mut halt, RichText::new(tx.t("sim.halt")).font(small.clone()).color(MUTED)).on_hover_text(tx.t("sim.haltTip"));
            ui.add_space(4.0);
            ui.label(RichText::new(tx.t("sim.feed")).font(small.clone()).color(MUTED)).on_hover_text(tx.t("sim.feedTip"));
            ui.spacing_mut().slider_width = 100.0;
            ui.add(egui::Slider::new(&mut feed, 10.0..=200.0).step_by(5.0).show_value(false)).on_hover_text(tx.t("sim.feedTip"));
            ui.label(RichText::new(feed_s).font(theme::mono(9.8)).color(TEXT));
            if let Some(m) = stop_s {
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new(m).font(theme::font(9.6, W::Semi)).color(WARNING)).truncate());
            }
        });
        let s = &mut self.sim;
        (s.speed, s.single, s.halt, s.feed) = (speed, single, halt, feed);
        if act.is_some() {
            s.stop = None;
        }
        match act {
            Some(Act::Start) => s.seek(0.0),
            Some(Act::Toggle) => s.toggle_play(),
            Some(Act::End) => s.seek(total),
            Some(Act::Seek(v)) => {
                s.playing = false;
                s.seek(v);
            }
            Some(Act::Line(dir)) => {
                if let Some(t) = s.prog().map(|p| step_line(p, s.time, dir)) {
                    s.playing = false;
                    s.seek(t);
                }
            }
            Some(Act::Tool(n)) => s.jump_to_tool(n),
            None => {}
        }
    }

    /// Kasten „Job“ (wie .sim-job in simw.rs): übernehmen, Start/Pause/Stopp wie die Job-Leiste, Fortsetzen ab hier
    fn sim_job_box(&mut self, ui: &mut egui::Ui) {
        let running = self.link.job.is_some() || self.link.has_job();
        let example = self.sim.data.as_ref().is_some_and(|d| d.source == Source::Example);
        let to_job = self.sim.data.is_none() && self.sim.pending.is_none();
        let numbers = self.runner.numbers(&self.link);
        let mut state = if running {
            let (cur, total, paused) = numbers.unwrap_or((0, 0, false));
            format!("{} – {cur}/{total}", self.tx.t(if paused { "sim.jobPaused" } else { "sim.jobRunning" }))
        } else if let Some(j) = &self.runner.job {
            self.tx.tv("sim.jobReady", &[("n", j.lines.len().to_string())])
        } else {
            self.tx.t("sim.jobNone")
        };
        if example && !running {
            state = self.tx.t("sim.exOnly");
        }
        // dieselben Bedingungen wie die Knöpfe der Job-Leiste (shell.rs); ein Beispiel startet nichts
        let start_block = self.start_blocked();
        let start_live = start_block.is_none() && !example;
        let pause_live = self.link.connected() || self.sg.demo.is_some();
        // Stopp ist nie gesperrt (wie in der Job-Leiste)
        let stop_live = true;
        // wie die App: grau nur beim Beispiel; was nicht geht, sagt der Klick (res.needJob, stream.alreadyRunning)
        let resume_live = !(example && !running);
        let tx = &self.tx;
        let icons = &mut self.icons;
        let mut click = None;
        sim_box(ui, &tx.t("sim.job"), "", TEXT, |ui| {
            let w = ui.available_width();
            ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
            ui.horizontal(|ui| {
                let bw = (w - 8.0) / 3.0;
                let r = theme::text_button(ui, icons, Btn::Primary, Slot::Flow(vec2(bw, 26.0)), Some("play"), &tx.t("rp.start"), start_live);
                if start_live {
                    if r.on_hover_text(tx.t("rp.start")).clicked() {
                        click = Some("play");
                    }
                } else if let Some(why) = &start_block {
                    r.on_hover_text(why);
                }
                let r = theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(bw, 26.0)), Some("pause"), &tx.t("rp.pause"), pause_live);
                if pause_live && r.on_hover_text(tx.t("m.pauseTip")).clicked() {
                    click = Some("pause");
                }
                let r = theme::text_button(ui, icons, Btn::Danger, Slot::Flow(vec2(bw, 26.0)), Some("stop"), &tx.t("rp.stop"), stop_live);
                if stop_live && crate::press::now(&r.on_hover_text(tx.t("rp.stopTip"))) {
                    click = Some("stop");
                }
            });
            // unter Start/Pause/Stopp: so bleibt Stopp an derselben Stelle, mit und ohne Programm
            if to_job && theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("import"), &tx.t("sim.toJob"), true).on_hover_text(tx.t("sim.toJobTip")).clicked() {
                click = Some("rocket");
            }
            let r = theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("next"), &tx.t("res.simBtn"), resume_live);
            if resume_live && r.on_hover_text(tx.t("res.simTip")).clicked() {
                click = Some("next");
            }
            ui.label(RichText::new(state).font(theme::mono(9.4)).color(MUTED));
            // die Konsole gibt es auf dieser Seite nicht: ihre letzte Zeile (warum etwas nicht geht, Fehler der Steuerung)
            mach::last_message(ui, &self.st.log);
        });
        match click {
            Some("rocket") => self.to_machine(),
            Some("play") => self.start_click(),
            Some("pause") => self.machine_pause(),
            Some("stop") => self.stop_click(&ui.ctx().clone()),
            Some("next") => self.sim_resume_here(),
            _ => {}
        }
    }

    /// „Ab hier fortsetzen“: Fenster „Job fortsetzen“ an der gewählten Zeile bzw. an der Stelle der Simulation
    /// (nur wenn die Simulation den geladenen Job zeigt; sonst wie üblich beim Abbruch)
    fn sim_resume_here(&mut self) {
        let running = self.link.job.is_some() || self.link.has_job();
        let is_job = self.sim.data.as_ref().is_some_and(|d| d.source == Source::Job);
        if running || !is_job {
            self.log(self.tx.t(if running { "stream.alreadyRunning" } else { "res.needJob" }));
            return;
        }
        self.resume_click();
        let Some(d) = self.sim.data.as_ref() else { return };
        let line = self.sim.at_tool().or(self.sim.hi_line).or_else(|| self.sim.cur_line());
        let (Some(line), Some(dlg), Some(job)) = (line, self.runner.resume.as_mut(), self.runner.job.as_ref()) else { return };
        // Zeilen des Jobs sind nur die mit Befehl (run::job_lines): Zeile der Simulation → Zeile des Jobs
        let idx = (0..line as usize).filter(|&i| crate::run::has_command(line_of(&d.text, &d.starts, i).trim())).count();
        let idx = idx.min(job.lines.len().saturating_sub(1));
        dlg.line = idx;
        dlg.buf = (idx + 1).to_string();
        dlg.preview = None;
    }

    fn sim_info_box(&mut self, ui: &mut egui::Ui) {
        let tx = &self.tx;
        let bed = self.project.bed;
        let lathe = self.project.bed_mode(self.project.active) == "lathe";
        let pending = self.sim.pending.is_some();
        let prog = self.sim.prog();
        let text = self.sim.data.as_ref().map_or("", |d| d.text.as_str());
        let rot = self.sim.data.as_ref().and_then(|d| d.rot.as_ref());
        let time = prog.map_or(String::new(), |p| fmt_time(p.total_time));
        mach::fold(ui, "sim.info", &tx.t("sim.info"), &time, |ui| {
            // eng: die Zeilen teilen sich die Spalte mit der Maschine
            (ui.spacing_mut().item_spacing.y, ui.spacing_mut().interact_size.y) = (4.0, 15.0);
            let Some(p) = prog else {
                let k = if pending { "sim.preparing" } else { "sim.noProgram" };
                ui.label(RichText::new(tx.t(k)).font(theme::font(9.4, W::Regular)).color(DIM));
                return;
            };
            let b = rot.map_or(p.bounds, |r| r.flat);
            info_row(ui, &tx.t("sim.estTime"), &fmt_time(p.total_time));
            // Grundlage der Zeit: langer Text, daher umbrochen statt in einer Zeile
            let mut job = LayoutJob::default();
            job.append(&tx.t("sim.timeBasis"), 0.0, TextFormat { font_id: theme::font(9.8, W::Regular), color: MUTED, ..Default::default() });
            job.append(&tx.t("sim.timeBasis.default"), 5.0, TextFormat { font_id: theme::font(9.8, W::Regular), color: TEXT, ..Default::default() });
            ui.add(egui::Label::new(job).wrap());
            info_row(ui, &tx.t("sim.cutLength"), &format!("{:.2} m", p.cut_length / 1000.0));
            info_row(ui, &tx.t("sim.rapidLength"), &format!("{:.2} m", p.rapid_length / 1000.0));
            info_row(ui, "X", &format!("{:.1} … {:.1} mm", b[0], b[3]));
            info_row(ui, "Y", &format!("{:.1} … {:.1} mm", b[1], b[4]));
            info_row(ui, "Z", &format!("{:.2} … {:.2} mm", b[2], b[5]));
            if let Some(r) = rot {
                let d = if r.stock.shape == "round" { format!("Ø {:.1} mm", r.r * 2.0) } else { tx.t(&format!("rot.shape.{}", r.stock.shape)) };
                let info = tx.tv("sim.rotaryInfo", &[("a0", crate::jsmath::js_num(crate::jsmath::js_round(r.a_min))), ("a1", crate::jsmath::js_num(crate::jsmath::js_round(r.a_max)))]);
                info_row(ui, "⟳", &format!("{d} · {info}"));
            }
            info_row(ui, &tx.t("sim.moves"), &p.t0.len().to_string());
            ui.add(egui::Label::new(RichText::new(tx.t("sim.estNote")).font(theme::font(8.8, W::Regular)).color(DIM)).wrap());
            // Drehen: X ist der Radius und Z läuft ins Minus – das Bett sagt dazu nichts
            // Laser-Kopf neben der Spindel: im Bett bleiben muss die Maschine, nicht der Laserpunkt
            if !lathe && rot.is_none() && out_of_bed(&crate::laserstep::spindle_bounds(&b, text), bed) {
                ui.add(egui::Label::new(RichText::new(format!("⚠ {}", tx.t("sim.outOfBed"))).font(theme::font(9.6, W::Semi)).color(WARNING)).wrap());
            }
        });
    }
}

// ------------------------------------------------------------------ Material (rebuild_carve / update_carve_ui in simw.rs)

/// Rohteil für die Simulation aus der gespeicherten Platte: hat der Nutzer die Maße nicht selbst eingetragen
/// (`own` aus), ist die Platte so groß wie der Arbeitsraum – eine alte Platte von einem früher größeren Tisch
/// ragte sonst über das Bett (Portal mitten im Holz). Nur Anzeige; Lage 0/0, Dicke bleibt
fn plate_for_sim(p: [f64; 5], own: bool, bed: [f64; 2]) -> [f64; 5] {
    if own || !(bed[0] > 0.0 && bed[1] > 0.0) {
        return p;
    }
    [0.0, 0.0, bed[0], bed[1], p[4]]
}

/// Eigene Kopie von allem, was `simmatview::setup` außer dem Programm wissen will – darf in einen anderen Faden
pub(crate) struct CarveIn {
    pub mode: String,
    pub tools: Vec<Value>,
    tool_active: Option<usize>,
    nut: crate::stickout::Nut,
    tpls: Vec<String>,
    skin_texts: [Vec<String>; 2],
    plate: [f64; 5],
    two_sided: Option<f64>,
    layer_thick: Option<f64>,
    cut_thick: Option<f64>,
    cut_kerf: Option<f64>,
    s_max: Option<f64>,
    look: simmatview::Look,
}
impl CarveIn {
    /// flache Platte ohne Einstellungen (Tests)
    #[cfg(test)]
    pub(crate) fn flat(mode: &str, tools: Vec<Value>, plate: [f64; 5]) -> CarveIn {
        CarveIn { mode: mode.into(), tool_active: (!tools.is_empty()).then_some(0), tools, nut: Default::default(), tpls: vec![], skin_texts: Default::default(), plate, two_sided: None,
            layer_thick: None, cut_thick: None, cut_kerf: None, s_max: Some(1000.0), look: simmatview::look(None, false) }
    }
    /// Zwiebelhaut: Materialdicke laut Programm
    fn skin_stock(&self, text: &str) -> Option<f64> {
        let comments: Vec<Value> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).filter(|l| l.starts_with('(')).map(|l| json!(l)).collect();
        if comments.is_empty() {
            return None;
        }
        crate::onionskin::skin_from_gcode(&comments, &self.skin_texts[0], &self.skin_texts[1]).get("stock").and_then(Value::as_f64)
    }
    /// Materialdicke, die der Nutzer angegeben hat (None = geraten)
    pub(crate) fn thickness(&self, text: &str) -> Option<f64> {
        self.two_sided.or(Some(self.plate[4]).filter(|t| *t > 0.0)).or_else(|| self.skin_stock(text))
    }
    pub(crate) fn s_max(&self) -> Option<f64> {
        self.s_max
    }
    pub(crate) fn setup(&self, p: &Program, rot: Option<&simmatview::RotInfo>, text: &str) -> Option<simmatview::Setup> {
        let lines: Vec<&str> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
        let inp = simmatview::SetupIn {
            mode: &self.mode,
            lines: &lines,
            tool_lib: &self.tools,
            tool_active: self.tool_active,
            nut: self.nut.clone(),
            tpls: &self.tpls,
            plate: self.plate,
            two_sided: self.two_sided,
            skin_stock: self.skin_stock(text),
            layer_thick: self.layer_thick,
            cut_thick: self.cut_thick,
            cut_kerf: self.cut_kerf,
            s_max: self.s_max,
            look: self.look.clone(),
        };
        simmatview::setup(p, rot, &inp)
    }
}

impl App {
    /// Was der Materialabtrag aus Einstellungen und Projekt braucht (Simulation und Prüfung vor dem Start, jobcheck.rs)
    pub(crate) fn carve_in(&self, st: &crate::settings::Settings) -> CarveIn {
        let mode = self.project.bed_mode(self.project.active).to_string();
        let job = crate::gcode::Job { project: &self.project, settings: st, tx: &self.tx, grbl: None };
        let lib = job.libraries();
        let bed = self.project.active;
        let raw_plate = st.get(&crate::stockplate::key(self.project.machine_mode(bed), bed));
        let plate = match raw_plate.map(|r| crate::stockgrid::plate_read(&r, 20)) {
            Some(v) if v.get("w").and_then(Value::as_f64).is_some() => {
                let n = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                plate_for_sim([n("x"), n("y"), n("w"), n("h"), n("thick")], v.get("own") == Some(&Value::Bool(true)), self.project.bed)
            }
            _ => [0.0, 0.0, self.project.bed[0], self.project.bed[1], 0.0],
        };
        let two = if mode == "mill" {
            self.project.bed_entry(bed).and_then(|b| b.get("twoSided")).and_then(crate::twosided::clean_setup).filter(|s| s.on).map(|s| s.thickness)
        } else {
            None
        };
        let num = |v: Option<&Value>| v.map(|v| crate::jobtext::js_number(Some(v)));
        let layer = lib.layer.and_then(|i| lib.layers.get(i));
        let cut = lib.cut.and_then(|i| lib.cuts.get(i));
        CarveIn {
            nut: crate::stickout::load(st),
            tpls: ["gc.tool", "gc.toolChange"].iter().flat_map(|k| all_builtin(k)).map(|s| crate::jobtext::ascii(&s).to_lowercase()).collect(),
            skin_texts: [all_texts(&self.tx, "gc.skin"), all_texts(&self.tx, "gc.skinCut")],
            plate,
            two_sided: two,
            layer_thick: num(layer.and_then(|l| l.get("thickness"))),
            cut_thick: num(cut.and_then(|c| c.get("thickness"))),
            cut_kerf: num(cut.and_then(|c| c.get("kerf"))),
            s_max: if mode == "laser" { Some(crate::gcode::s_max_now(&self.project, st, &self.tx, self.link.connected().then_some(&self.link.settings))) } else { num(lib.laser.get("sMax")) },
            look: simmatview::look(st.get("cnc_craft_material_view").as_deref(), mode == "plasma"),
            tool_active: lib.tool,
            tools: lib.tools,
            mode,
        }
    }

    /// Materialabtrag für das aktuelle Programm neu aufsetzen (Fräse, Laser, Plasma – auch um die Drehachse)
    pub(crate) fn sim_rebuild_carve(&mut self) {
        self.sim.mat = Mat::default();
        let Some(d) = self.sim.data.as_ref() else { return };
        let Some(cp) = d.cp.clone() else { return };
        let carve = self.carve_in(&crate::settings::Settings::load());
        self.sim.mat = mat_start(&carve, cp, &d.prog, d.rot.as_ref(), &d.text, parse_thick(&self.sim.thick_text), self.sim.ctx.clone());
    }

    /// jedes Bild: Ziel setzen (Stelle der Simulation; noch nicht gestartet = alles) und neuen Stand abholen
    fn sim_carve_tick(&mut self) {
        let target = match (self.sim.started, self.sim.prog()) {
            (true, Some(p)) => position_at(p, self.sim.time).map(|(i, f, _)| (i, f)),
            (false, Some(p)) => Some((p.x0.len(), 0.0)),
            _ => None,
        };
        let show = self.sim.show_material;
        let section = self.sim.section;
        let m = &mut self.sim.mat;
        let Some(c) = m.carver.as_mut() else { return };
        if m.section != section {
            m.section = section;
            c.set_section(section);
        }
        if !show {
            return;
        }
        if let Some((i, u)) = target {
            c.set_target(i, u);
        }
        if let Some((sn, mesh)) = c.both() {
            if m.mesh.as_ref().is_none_or(|x| x.version() != sn.version) {
                let b = mesh.bounds();
                m.mesh = Some(mesh);
                m.snap = Some(sn);
                // Rohteil mit einpassen (fit in simView.ts), beim ersten Stand eines Programms
                if b.iter().all(|v| v.is_finite()) {
                    self.sim.view.set_stock(Some(b));
                }
            }
        }
        if c.busy().0 {
            if let Some(ctx) = &self.sim.ctx {
                ctx.request_repaint_after(std::time::Duration::from_millis(60));
            }
        }
    }

    /// Legende unten links: Rohteil bzw. „Material wird berechnet … %“
    fn sim_mat_legend(&self, ui: &egui::Ui, r: Rect) {
        let Some(sn) = &self.sim.mat.snap else { return };
        let mut text = simmatview::legend(sn, &self.tx);
        if let Some(c) = &self.sim.mat.carver {
            let (busy, prog) = c.busy();
            if busy && prog < 0.995 {
                text = format!("{text}   ·   {}", self.tx.tv("sim.carving", &[("p", crate::jsmath::js_num(crate::jsmath::js_round(prog * 100.0)))]));
            }
        }
        let p = ui.painter_at(r);
        let g = p.layout_no_wrap(text, theme::font(9.4, W::Regular), MUTED);
        let box_r = Rect::from_min_size(pos2(r.min.x + 12.0, r.max.y - 32.0), g.size() + vec2(16.0, 10.0));
        p.rect_filled(box_r, 6.0, Color32::from_rgba_unmultiplied(14, 14, 18, 204));
        p.galley(box_r.min + vec2(8.0, 5.0), g, MUTED);
    }

    /// Kollisionen / Warnungen des Materials (Zeile anklicken = dorthin)
    fn sim_warn_box(&mut self, ui: &mut egui::Ui) {
        if !self.sim.show_material {
            return;
        }
        let Some(sn) = self.sim.mat.snap.clone() else { return };
        if sn.warnings.is_empty() {
            return;
        }
        let tx = &self.tx;
        let mut jump = None;
        sim_box(ui, &format!("⚠ {}", tx.t("sim.warnTitle")), &sn.warnings.len().to_string(), WARNING, |ui| {
            egui::ScrollArea::vertical().id_salt("sim-warns").max_height(120.0).auto_shrink([false, true]).show(ui, |ui| {
                for (line, kind) in sn.warnings.iter().take(200) {
                    let mut job = LayoutJob::default();
                    job.append(&tx.tv("sim.warnLine", &[("n", crate::jsmath::js_num(line + 1.0))]), 0.0, TextFormat { font_id: theme::mono(9.4), color: WARNING, ..Default::default() });
                    job.append(&tx.t(simmatview::warn_key(kind)), 6.0, TextFormat { font_id: theme::font(9.4, W::Regular), color: MUTED, ..Default::default() });
                    if ui.add(egui::Label::new(job).wrap().sense(Sense::click())).clicked() {
                        jump = Some(*line as u32);
                    }
                }
                if sn.warnings.len() > 200 {
                    ui.label(RichText::new(format!("… +{}", sn.warnings.len() - 200)).color(DIM));
                }
            });
        });
        if let Some(l) = jump {
            self.sim.jump_to_line(l, true);
        }
    }
}

/// Dicke aus dem Feld (höchstens 160 mm, wie das Feld der App); leer, 0 oder falsch = automatisch
/// Materialabtrag aufsetzen; `over` = eingetippte Dicke
fn mat_start(carve: &CarveIn, cp: Arc<crate::simcarve::Prog>, p: &Program, rot: Option<&simmatview::RotInfo>, text: &str, over: Option<f64>, ctx: Option<egui::Context>) -> Mat {
    let Some(setup) = carve.setup(p, rot, text) else { return Mat::default() };
    let thick = over.unwrap_or(setup.auto);
    let carver = simmatview::Carver::start(cp, simmatview::opts(&setup, thick), rot.map(simmatview::cyl_of), setup.look.clone(), ctx);
    Mat { setup: Some(setup), carver, mesh: None, snap: None, thick, section: None, under: None }
}

/// Rest der Rechnung nach dem Lesen (läuft im selben Faden wie `build`)
fn ready(l: Loaded, carve: &CarveIn, over: Option<f64>, ctx: Option<egui::Context>) -> Ready {
    let cp = (!l.prog.x0.is_empty()).then(|| Arc::new(simmatview::carve_prog(&l.prog, &l.text, l.rot.as_ref())));
    let mat = cp.clone().map(|cp| mat_start(carve, cp, &l.prog, l.rot.as_ref(), &l.text, over, ctx)).unwrap_or_default();
    Ready {
        rprog: simextra::rules_prog(&l.prog, l.starts.len()),
        halts: simextra::halts_of(&l.text),
        sect: crate::simcarve::tool_sections(l.text.split('\n').map(|x| x.strip_suffix('\r').unwrap_or(x))),
        tools: tools::tools_of(&l.prog, l.text.split('\n')),
        cp,
        mat,
        l,
    }
}

fn parse_thick(s: &str) -> Option<f64> {
    let v = crate::rpanel::parse_float(s.trim());
    (v > 0.0).then(|| v.min(160.0))
}

/// Text in allen eingebauten Sprachen (allBuiltinTexts), ASCII
fn all_texts(tx: &crate::texts::Texts, key: &str) -> Vec<String> {
    let mut v = all_builtin(key);
    v.push(tx.raw(key));
    v.iter().map(|s| crate::jobtext::ascii(s)).collect()
}
fn all_builtin(key: &str) -> Vec<String> {
    crate::texts::LANGS.iter().map(|(l, _)| crate::texts::Texts::new(l)).filter(|t| t.has_key(key)).map(|t| t.raw(key)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::{Texts, LANGS};

    fn prog(text: &str) -> Program {
        gcodesim::parse(text, &options())
    }

    const SQUARE: &str = "G21 G90\nG0 X0 Y0 Z5\nM3 S10000\nG1 Z-1 F300\nG1 X10 F600\nG1 Y10\n\n(Kommentar)\nG1 X0\nG1 Y0\nG0 Z5\nM5\n";

    #[test]
    fn old_plate_follows_the_bed_unless_own() {
        // alte Platte 300 × 300 (Tisch war früher größer), jetzt 205 × 280: ohne eigene Maße gilt der Tisch
        assert_eq!(super::plate_for_sim([0.0, 0.0, 300.0, 300.0, 0.0], false, [205.0, 280.0]), [0.0, 0.0, 205.0, 280.0, 0.0]);
        // eigene Maße und Lage bleiben
        assert_eq!(super::plate_for_sim([10.0, 5.0, 300.0, 300.0, 6.0], true, [205.0, 280.0]), [10.0, 5.0, 300.0, 300.0, 6.0]);
        // Dicke bleibt auch ohne eigene Maße
        assert_eq!(super::plate_for_sim([3.0, 4.0, 100.0, 100.0, 8.0], false, [205.0, 280.0]), [0.0, 0.0, 205.0, 280.0, 8.0]);
    }

    #[test]
    fn time_to_move_and_position() {
        let p = prog(SQUARE);
        let n = p.t0.len();
        assert!(n >= 6);
        assert_eq!(move_at_time(&p, -1.0), Some(0));
        assert_eq!(move_at_time(&p, p.total_time + 5.0), Some(n - 1));
        // in der Mitte jeder Bewegung: genau diese Bewegung, Lage halb zwischen Anfang und Ende
        for i in 0..n {
            if p.dur[i] <= 0.0 {
                continue;
            }
            let t = p.t0[i] + p.dur[i] as f64 / 2.0;
            let (k, frac, at) = position_at(&p, t).unwrap();
            assert_eq!(k, i);
            assert!((frac - 0.5).abs() < 1e-3, "{frac}");
            assert!((at[0] - (p.x0[i] + p.x1[i]) / 2.0).abs() < 1e-3 && (at[2] - (p.z0[i] + p.z1[i]) / 2.0).abs() < 1e-3);
            // das Ende einer Bewegung liegt noch in ihr
            assert_eq!(move_at_time(&p, move_end(&p, i)), Some(i));
        }
        // am Ende steht das Werkzeug auf dem letzten Punkt
        let (_, frac, at) = position_at(&p, p.total_time).unwrap();
        assert_eq!((frac, at[2]), (1.0, 5.0));
        assert!(position_at(&prog(""), 1.0).is_none());
    }

    #[test]
    fn stepping_moves_and_lines() {
        let p = prog(SQUARE);
        let n = p.t0.len();
        // vor dem Start: „vor“ = Ende der ersten Bewegung
        let t = step_move(&p, 0.0, 1, false);
        assert_eq!(move_at_time(&p, t), Some(0));
        // jeder Druck genau eine Bewegung weiter (Bewegungen ohne Dauer werden übersprungen)
        let mut t = t;
        let mut seen = vec![0usize];
        for _ in 0..n + 2 {
            t = step_move(&p, t, 1, true);
            let i = move_at_time(&p, t).unwrap();
            if *seen.last().unwrap() != i {
                seen.push(i);
            }
        }
        assert_eq!(*seen.last().unwrap(), n - 1);
        assert!(seen.windows(2).all(|w| w[1] > w[0]));
        // und zurück bis an den Anfang
        for _ in 0..n + 2 {
            t = step_move(&p, t, -1, true);
        }
        assert_eq!(t, 0.0);
        // mitten in einer Bewegung: „vor“ geht erst an ihr Ende
        let mid = p.t0[3] + p.dur[3] as f64 / 2.0;
        assert_eq!(move_at_time(&p, step_move(&p, mid, 1, true)), Some(3));
        // Zeilen: von Zeile zu Zeile mit Bewegung (Leerzeile und Kommentar zählen nicht)
        let mut t = 0.0;
        let mut lines = Vec::new();
        for _ in 0..12 {
            t = step_line(&p, t, 1);
            lines.push(p.line[move_at_time(&p, t).unwrap()]);
        }
        lines.dedup();
        assert!(!lines.contains(&6) && !lines.contains(&7), "{lines:?}");
        assert_eq!(*lines.last().unwrap(), p.line[n - 1]);
        let back = step_line(&p, t, -1);
        assert!(p.line[move_at_time(&p, back).unwrap()] < p.line[n - 1]);
        assert_eq!(step_line(&p, p.t0[0], -1), 0.0);
    }

    #[test]
    fn line_to_move_mapping() {
        let p = prog(SQUARE);
        // Zeile 5 („G1 X10“, 0-basiert 4) hat eine Bewegung
        let i = first_move_of_line(&p, 4);
        assert_eq!(p.line[i], 4);
        assert_eq!((p.x1[i], p.y1[i]), (10.0, 0.0));
        // Kommentarzeile: die nächste Zeile mit Bewegung
        let j = first_move_of_line(&p, 7);
        assert_eq!(p.line[j], 8);
        // hinter dem letzten Befehl: keine Bewegung mehr
        assert_eq!(first_move_of_line(&p, 999), p.t0.len());
        // Zeilen der Liste wie in gcodesim (getrennt mit \n, \r bleibt und wird beim Zeigen entfernt)
        let text = "G0 X1\r\n(a)\r\n\nG1 Y2";
        let st = line_starts(text);
        assert_eq!(st.len(), 4);
        assert_eq!((line_of(text, &st, 0), line_of(text, &st, 2), line_of(text, &st, 3), line_of(text, &st, 9)), ("G0 X1\r", "", "G1 Y2", ""));
        assert_eq!(clean_line(line_of(text, &st, 1)), "(a)");
    }

    #[test]
    fn foreign_text_is_cleaned() {
        assert_eq!(clean_line("G1\tX1\u{1b}[31m\u{202e}Y2\u{0}"), "G1 X1[31mY2");
        let long = "X".repeat(LINE_MAX_CHARS + 50);
        assert_eq!(clean_line(&long).chars().count(), LINE_MAX_CHARS + 1);
        assert!(clean_line(&long).ends_with('…'));
    }

    #[test]
    fn colours_like_the_app() {
        let t = tokens("G00 X1.5 Y-2 F600 (fast) ; Ende");
        let kinds: Vec<Tok> = t.iter().map(|x| x.0).filter(|k| *k != Tok::Text).collect();
        assert_eq!(kinds, vec![Tok::G0, Tok::Axis, Tok::Axis, Tok::Feed, Tok::Comment, Tok::Comment]);
        assert_eq!(tokens("G1 Z-.5 T2 M3 I3 Q1")[2].0, Tok::Axis);
        assert_eq!(tokens("G1 Z-.5 T2 M3 I3 Q1").iter().map(|x| x.0).filter(|k| *k != Tok::Text).collect::<Vec<_>>(), vec![Tok::G, Tok::Axis, Tok::Tool, Tok::M, Tok::Arc, Tok::Word]);
        assert_eq!(tokens("$H"), vec![(Tok::Text, "$H")]);
        // alle Teile zusammen = die Zeile (nichts geht verloren, auch nicht bei Umlauten)
        for l in ["G1 X1 (Fräser ö)", "N10 G2 X1 Y1 R5", "x", "(offen", "G"] {
            assert_eq!(tokens(l).iter().map(|x| x.1).collect::<String>(), l);
        }
    }

    #[test]
    fn bounds_check_and_time_text() {
        let bed = [300.0, 200.0];
        assert!(!out_of_bed(&[0.0, 0.0, -3.0, 300.0, 200.0, 5.0], bed));
        assert!(out_of_bed(&[-0.5, 0.0, 0.0, 10.0, 10.0, 0.0], bed));
        assert!(out_of_bed(&[0.0, 0.0, 0.0, 10.0, 200.02, 0.0], bed));
        assert!(!out_of_bed(&prog(SQUARE).bounds, bed));
        assert!(out_of_bed(&prog("G0 X400 Y10\n").bounds, bed));
        assert_eq!((fmt_time(0.0), fmt_time(59.5), fmt_time(61.0), fmt_time(3725.0), fmt_time(f64::NAN)), ("0:00".into(), "1:00".into(), "1:01".into(), "1:02:05".into(), "0:00".into()));
    }

    #[test]
    fn preferences_survive_and_bad_values_fall_back() {
        let mut s = SimTab::load(None);
        assert_eq!((s.view.preset, s.view.show_rapids, s.speed), (Preset::Iso, true, DEFAULT_SPEED));
        s.view.set_preset(Preset::Front);
        s.view.show_rapids = false;
        s.speed = 250.0;
        let back = SimTab::load(Some(s.prefs_json()));
        assert_eq!((back.view.preset, back.view.show_rapids, back.speed), (Preset::Front, false, 250.0));
        let bad = SimTab::load(Some(r#"{"view":"side","rapids":"ja","speed":7}"#.into()));
        assert_eq!((bad.view.preset, bad.view.show_rapids, bad.speed), (Preset::Iso, true, DEFAULT_SPEED));
        assert_eq!(SimTab::load(Some("kaputt".into())).speed, DEFAULT_SPEED);
    }

    #[test]
    fn loading_builds_lines_and_moves_and_notes() {
        let l = build("G0 X1\nG54.1 P2\n#1=5\nG1 X2 F100".to_string(), None);
        assert_eq!(l.starts.len(), 4);
        assert!(!l.prog.t0.is_empty());
        let kinds: Vec<&str> = l.prog.notes.iter().map(|n| n.kind.as_str()).collect();
        assert!(kinds.contains(&"expr"), "{kinds:?}");
        // mit Beschleunigung gerechnet (wie die App ohne gelesene Maschine)
        let plain = gcodesim::parse("G1 X100 F6000", &Default::default());
        let planned = build("G1 X100 F6000".to_string(), None);
        assert!(planned.prog.total_time > plain.total_time);
        assert!(App::sim_is_gcode(Path::new("/x/teil.NC")) && App::sim_is_gcode(Path::new("a.gcode")) && !App::sim_is_gcode(Path::new("a.svg")));
    }

    /// Nur zum Messen: CNC_BIG=datei.cncc cargo test --release big_file_times -- --ignored --nocapture
    #[test]
    #[ignore]
    fn big_file_times() {
        let rss = || {
            // „vmmap“ zählt auch, was macOS gerade gepackt hat (rss nicht)
            let o = std::process::Command::new("sh").args(["-c", &format!("vmmap -summary {} | sed -n 's/^Physical footprint: *//p'", std::process::id())]).output().unwrap();
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        let mut t = std::time::Instant::now();
        let mut lap = |what: &str| {
            eprintln!("{what}: {:.0} ms, {}", t.elapsed().as_secs_f64() * 1e3, rss());
            t = std::time::Instant::now();
        };
        let text = std::fs::read_to_string(std::env::var("CNC_BIG").unwrap()).unwrap();
        let p = crate::project::Project::parse(&text).ok().unwrap();
        let (st, tx) = (crate::settings::Settings::from_map(Default::default()), Texts::new("de"));
        let made = crate::gcode::Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().ok().unwrap();
        let g = made.gcode.unwrap();
        lap("gcode");
        eprintln!("text {} MB, {} lines", g.len() >> 20, g.matches('\n').count());
        eprintln!("{}", g.lines().skip(20).take(30).collect::<Vec<_>>().join(" | "));
        let l = build(g, None);
        lap("build");
        eprintln!("{} moves, {} s, bounds {:?}", l.prog.x0.len(), l.prog.total_time, l.prog.bounds);
        let r = ready(l, &CarveIn::flat("laser", vec![], [0.0, 0.0, p.bed[0], p.bed[1], 3.0]), None, None);
        lap("ready");
        assert!(r.mat.carver.is_some() && r.cp.is_some_and(|c| c.n == r.l.prog.x0.len()) && r.sect.len() > r.l.starts.len());
        eprintln!("{} moves, {} halts", r.rprog.n, r.halts.len());
        let lines: Vec<String> = r.l.text.lines().map(str::to_string).collect();
        lap("lines");
        let found = crate::jobwins::check_file_lines(&lines, "laser", 1000.0);
        lap("check_file_lines");
        drop(lines);
        let i = crate::jobcheck::Input {
            text: r.l.text.clone(),
            carve: CarveIn::flat("laser", vec![], [0.0, 0.0, p.bed[0], p.bed[1], 3.0]),
            rot: None,
            bed: p.bed,
            own: true,
            deep: String::new(),
            knife: String::new(),
            warnings: vec![],
            nut: vec![],
            cutting: crate::jobcheck::Cutting { material: "softwood".into(), rec: Default::default(), spindle_w: 0.0, max_rpm: 0.0 },
        };
        let done = crate::jobcheck::run(&i, &Default::default(), &Default::default());
        lap("job check");
        eprintln!("{} findings, checked: {}", found.len(), done.is_some());
    }

    #[test]
    fn simulation_texts_exist_in_every_language() {
        let mut keys = vec![
            "nav.sim", "sim.noProgram", "sim.preparing", "sim.emptyHint", "sim.viewTop", "sim.viewTopTip", "sim.view3d", "sim.view3dTip", "sim.viewFront", "sim.viewFrontTip",
            "sim.fitTip", "sim.showRapids", "sim.legendCut", "sim.legendRapid", "sim.legendTravel", "sim.toStartTip", "sim.playTip", "sim.toEndTip", "sim.speedTip",
            "sim.prevTip", "sim.nextTip", "sim.prevToolTip", "sim.nextToolTip", "sim.toolNow", "sim.toolOf", "sim.oneTool", "sim.info", "sim.estTime", "sim.timeBasis", "sim.timeBasis.default", "sim.cutLength", "sim.rapidLength", "sim.moves", "sim.estNote",
            "sim.outOfBed", "sim.noteTitle", "sim.warnLine", "sim.noteLog", "sim.code", "sim.lineOf", "sim.lines", "sim.sourceDesign", "stream.dlgTitle", "nat.opened",
            "nat.errOpen", "nat.simOpenTip", "nat.simTooBig", "imp.error",
        ];
        let notes = ["sim.note.code", "sim.note.move", "sim.note.wcs", "sim.note.expr", "sim.note.sub", "sim.note.time", "sim.note.axis"];
        keys.extend(notes);
        for (lang, _) in LANGS {
            let tx = Texts::new(lang);
            for k in &keys {
                assert!(tx.has(k), "{lang}: {k} fehlt");
            }
            assert!(tx.t("nat.simTooBig").contains("{name}") && tx.t("nat.simTooBig").contains("{mb}"), "{lang}");
        }
    }
}
