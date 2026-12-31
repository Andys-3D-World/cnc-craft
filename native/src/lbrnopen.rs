//! DATEIEN AUS LIGHTBURN ÖFFNEN: aus dem Gelesenen (core/src/lbrn.rs) wird ein CNC-Craft-Projekt für den Laser.
//!
//! Jede benutzte Ebene wird eine Laser-Ebene mit Leistung, Vorschub, Durchgängen und Füllung, in derselben Reihenfolge.
//! Was LightBurn nicht lasern würde, kommt auf eine Zeichen-Ebene „nur Zeichnung“ (drawlayers.rs). Was nicht mitkommt, steht
//! danach in der Konsole. Die LightBurn-Datei wird nie überschrieben: das Projekt hat noch keinen Dateinamen (projsafe.rs).
//! Ebenso Material-Bibliotheken (.clb): jeder Eintrag wird eine Laser-Ebene in der Bibliothek.
use crate::edit::{circle, new_id, polyline};
use crate::lbrn::{self, Cut, Doc, Fail, Geo};
use crate::picture::{self, jn};
use crate::project::{ensure_layer_in, Project, MM_TO_PX};
use crate::shapes::{self, Pt};
use crate::texts::Texts;
use crate::textshape::{TextParams, Traced};
use serde_json::{json, Map, Value};
use eframe::egui;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

pub const EXTS: [&str; 2] = ["lbrn2", "lbrn"];

/// Versalhöhe je Schriftgröße (Arial) – LightBurn nennt die Schriftgröße, das Text-Werkzeug die Höhe der Großbuchstaben
const CAP: f64 = 0.716;
/// so viele kurze Linien darf eine Datei durch Perforieren höchstens bekommen
const MAX_DASHES: usize = 20_000;
/// so viel Bild-Text (Data-URL) darf ein Projekt höchstens bekommen
const MAX_PICTURES: usize = 300 << 20;

pub fn is_file(name: &str) -> bool {
    EXTS.contains(&crate::import::ext_of(name).as_str())
}

/// Werte einer Laser-Ebene (ensure_layer_in prüft die Grenzen)
fn layer(c: &Cut) -> Map<String, Value> {
    let v = json!({
        "color": c.color, "mode": c.mode, "power": c.power, "speed": c.speed, "fillPower": c.fill_power, "fillSpeed": c.fill_speed,
        "passes": c.passes, "interval": c.interval, "angle": c.angle, "fillKind": c.fill_kind, "air": c.air, "kerfOff": c.kerf,
        "material": c.material, "thickness": c.thickness
    });
    v.as_object().cloned().unwrap_or_default()
}

fn px(p: &[f64; 2]) -> Pt {
    Pt { x: p[0] * MM_TO_PX, y: p[1] * MM_TO_PX }
}

/// Perforieren: kurze offene Linien statt der ganzen (wie das Werkzeug „Perforation“)
fn dashes(pts: &[Pt], closed: bool, [cut, gap]: [f64; 2], seed: &mut u64) -> Vec<Value> {
    let p: Vec<crate::trim::Pt> = pts.iter().map(|p| crate::trim::Pt { x: p.x, y: p.y }).collect();
    let back = |l: &Vec<crate::trim::Pt>| l.iter().map(|p| Pt { x: p.x, y: p.y }).collect::<Vec<_>>();
    crate::pathops::perforate(&p, closed, cut * MM_TO_PX, gap * MM_TO_PX).iter().map(|l| polyline(seed, &back(l), false, "on-line")).collect()
}

/// Länge einer Linie in Welt-Pixeln
fn length(p: &[Pt], closed: bool) -> f64 {
    let d = |a: &Pt, b: &Pt| crate::gcodesim::hypot2(b.x - a.x, b.y - a.y);
    p.windows(2).map(|w| d(&w[0], &w[1])).sum::<f64>() + if closed && p.len() > 2 { d(&p[p.len() - 1], &p[0]) } else { 0.0 }
}

/// Text ohne gespeicherten Umriss mit unserer Schrift: Linien in mm auf dem Bett
fn letters(t: &Traced, h: f64, ah: i32, av: i32, m: &[f64; 6]) -> Vec<Vec<[f64; 2]>> {
    let pts = || t.loops.iter().flatten();
    let (x0, x1) = pts().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
    let (y0, y1) = pts().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
    let dx = [x0, (x0 + x1) / 2.0, x1][ah.clamp(0, 2) as usize];
    let dy = match av {
        0 => y1.max(h * CAP),
        1 => (y0 + y1) / 2.0,
        _ => 0.0,
    };
    t.loops.iter().map(|l| l.iter().map(|p| [p[0] - dx, p[1] - dy]).map(|p| [m[0] * p[0] + m[2] * p[1] + m[4], m[1] * p[0] + m[3] * p[1] + m[5]]).collect()).collect()
}

/// Bild-Form auf ihre vier Ecken legen, mit den Einstellungen ihrer Ebene
fn image(name: &str, l: &picture::Loaded, quad: &[[f64; 2]; 4], c: &Cut, adj: [f64; 3], seed: &mut u64) -> Option<Value> {
    let (mut s, _) = picture::create_shape(name, l, 10.0, 0.0, 0.0, seed).ok()?;
    s["points"] = Value::Array(quad.iter().map(px).map(|p| json!({ "x": p.x, "y": p.y })).collect());
    shapes::update_polyline_bounds(&mut s);
    let mut a = picture::no_adjust();
    a.insert("invert".into(), c.invert.into());
    a.insert("brightness".into(), jn((adj[0] * 100.0).round().clamp(-100.0, 100.0)));
    a.insert("contrast".into(), jn((adj[1] * 100.0).round().clamp(-100.0, 100.0)));
    a.insert("gamma".into(), jn(if adj[2] > 0.0 { adj[2].clamp(0.3, 3.0) } else { 1.0 }));
    let i = &mut s["img"];
    i["preset"] = "custom".into();
    i["raster"] = json!({ "method": c.method, "threshold": 0.5, "cell": 6, "angle": 0 });
    i["adjust"] = Value::Object(a);
    i["interval"] = jn(c.interval.clamp(0.03, 1.0));
    i["minPower"] = jn(c.min_power);
    // Linienabstand, Winkel und „Cross-Hatch“ der LightBurn-Ebene gelten dort auch für Bilder
    picture::follow_layer(&mut s);
    Some(s)
}

/// Projekt und die Zeilen für die Konsole. `file` = Dateiname, `trace` = Text in Linien (fontlib)
pub fn project(mut d: Doc, file: &str, bed: [f64; 2], tx: &Texts, seed: &mut u64, trace: &dyn Fn(&TextParams) -> Option<(Traced, bool)>) -> (Project, Vec<String>) {
    let mut lines = Vec::new();
    let moved = d.place(bed);
    let stem = file.rsplit_once('.').map_or(file, |x| x.0).trim();
    let short: String = stem.chars().filter(|c| !c.is_control()).take(40).collect();
    let mut pr = Project::empty();
    pr.bed = bed;
    pr.data.insert("bed".into(), json!({ "w": bed[0], "h": bed[1] }));
    pr.data.insert("machineMode".into(), "laser".into());

    // Ebenen: eigener Name, sonst Datei und Nummer – in der Bibliothek liegen auch die aus anderen Dateien
    let mut list: Vec<Value> = Vec::new();
    let ids: Vec<String> = d
        .cuts
        .iter()
        .map(|c| {
            let base = if c.name.is_empty() { format!("{short} {}", c.code()) } else { c.name.clone() };
            let base = if c.image && c.name.is_empty() { format!("{base} {}", tx.t("lb.picture")) } else { base };
            let free = |n: &String, l: &[Value]| !l.iter().any(|x| x["name"] == json!(n));
            let name = [base.clone(), format!("{base} {}", c.code())].into_iter().chain((2..).map(|i| format!("{base} {}-{i}", c.code()))).find(|n| free(n, &list)).unwrap_or(base);
            ensure_layer_in(&mut list, &name, &layer(c), seed)
        })
        .collect();
    let names: Vec<String> = ids.iter().map(|id| list.iter().find(|l| l["id"] == json!(id)).and_then(|l| l["name"].as_str()).unwrap_or("").to_string()).collect();
    pr.data.insert("laserLayers".into(), Value::Array(list));
    let some_off = d.items.iter().any(|s| d.cuts[s.cut].off);
    if some_off {
        pr.data.insert(crate::drawlayers::KEY.into(), json!([{ "id": "lb-on", "name": tx.t("lb.on") }, { "id": "lb-off", "name": tx.t("lb.off"), "off": true }]));
    }

    // Außen- und Innenlinien erkennen wie beim Import (für die Schnittbreite und falls die Zeichnung einmal gefräst wird)
    let mut paths: Vec<(Vec<[f64; 2]>, bool)> = Vec::new();
    let mut circles: Vec<[f64; 3]> = Vec::new();
    for s in d.items.iter().filter(|s| d.cuts[s.cut].mode == "line") {
        match &s.geo {
            Geo::Line { pts, closed: true } => paths.push((pts.clone(), true)),
            Geo::Circle { c, r } => circles.push([c[0], c[1], *r]),
            _ => {}
        }
    }
    let depth = crate::import::depths(&paths, &circles);
    let (mut n_path, mut n_circle) = (0, 0);
    let mut side = |round: bool, line: bool| {
        if !line {
            return "on-line";
        }
        let n = if round { &mut n_circle } else { &mut n_path };
        *n += 1;
        if depth.get(&(round, *n - 1)).copied().unwrap_or(0.0) % 2.0 == 0.0 { "outside" } else { "inside" }
    };

    let source: String = file.chars().take(120).collect();
    let mut groups: HashMap<usize, String> = HashMap::new();
    let mut pics: HashMap<usize, Option<picture::Loaded>> = HashMap::new();
    let (mut pic_bytes, mut texts, mut toned) = (0usize, 0usize, false);
    let mut missing: Vec<String> = Vec::new();
    let mut made: Vec<Value> = Vec::new();
    // Ebenen, deren Linien wegen MAX_DASHES ganz geblieben sind
    let (mut n_dash, mut whole) = (0usize, std::collections::BTreeSet::new());
    for s in &d.items {
        let c = &d.cuts[s.cut];
        let line = c.mode == "line";
        let mut new: Vec<Value> = Vec::new();
        let mut outline: Option<(Vec<Pt>, bool)> = None;
        match &s.geo {
            Geo::Line { pts, closed } => {
                let p: Vec<Pt> = pts.iter().map(px).collect();
                new.push(polyline(seed, &p, *closed, if *closed { side(false, line) } else { "on-line" }));
                outline = Some((p, *closed));
            }
            Geo::Circle { c, r } => {
                let p = px(c);
                let mut o = circle(seed, p.x, p.y, r * MM_TO_PX);
                o["millingMode"] = side(true, line).into();
                new.push(o);
                let n = (4.0 * crate::importplt::arc_segments(*r, std::f64::consts::FRAC_PI_2, 0.01).max(6.0)) as usize;
                let at = |i: usize| (i as f64 / n as f64 * std::f64::consts::TAU).sin_cos();
                outline = Some(((0..n).map(at).map(|(s, c)| Pt { x: p.x + c * r * MM_TO_PX, y: p.y + s * r * MM_TO_PX }).collect(), true));
            }
            Geo::Image { quad, img, bright, contrast, gamma } => {
                let l = pics.entry(*img).or_insert_with(|| picture::load(&d.images[*img], picture::MAX_PX).ok());
                let got = l.as_ref().filter(|_| pic_bytes < MAX_PICTURES).and_then(|l| image(&source, l, quad, c, [*bright, *contrast, *gamma], seed));
                match got {
                    Some(o) => {
                        pic_bytes += o["img"]["src"].as_str().map_or(0, str::len);
                        toned |= *bright != 0.0 || *contrast != 0.0 || *gamma != 1.0;
                        new.push(o);
                    }
                    None => *d.left.entry("image").or_insert(0) += 1,
                }
            }
            Geo::Text { text, font, bold, italic, h, ah, av, m } => {
                let p = TextParams {
                    text: text.clone(),
                    font: font.clone(),
                    height_mm: h * CAP,
                    bold: *bold,
                    italic: *italic,
                    align: ["left", "center", "right"][(*ah).clamp(0, 2) as usize].into(),
                    ..TextParams::default()
                };
                match trace(&p) {
                    Some((t, other)) if !t.loops.is_empty() => {
                        texts += 1;
                        if other && !missing.contains(font) {
                            missing.push(font.clone());
                        }
                        for l in letters(&t, *h, *ah, *av, m) {
                            let p: Vec<Pt> = l.iter().map(px).collect();
                            new.push(polyline(seed, &p, true, "on-line"));
                        }
                    }
                    _ => *d.left.entry("kind").or_insert(0) += 1,
                }
            }
        }
        let mut dashed = None;
        if let Some((p, closed)) = outline.filter(|_| line && !c.off) {
            let len = length(&p, closed) / MM_TO_PX;
            if let Some(d) = c.perf {
                let n = (len / (d[0] + d[1])) as usize + 1;
                if n_dash + n > MAX_DASHES {
                    whole.insert(s.cut);
                } else {
                    n_dash += n;
                    new = dashes(&p, closed, d, seed);
                    dashed = (s.group.is_none() && new.len() > 1).then(|| format!("grp-{}", new_id(seed)));
                }
            } else if let Some((n, l)) = c.tabs.filter(|_| closed).map(|t| t.on(len)) {
                for (k, v) in [("tabN", jn(n)), ("tabLen", jn(l)), ("tabH", jn(1.5)), ("tabMode", "auto".into())] {
                    new[0][k] = v;
                }
            }
        }
        for mut o in new {
            if let Some(g) = &dashed {
                o["groupId"] = g.clone().into();
            }
            o["source"] = source.clone().into();
            o["laserLayerId"] = ids[s.cut].clone().into();
            if let Some(g) = s.group {
                let g = groups.entry(g).or_insert_with(|| format!("{}-{}", if s.text { "text" } else { "grp" }, new_id(seed)));
                o["groupId"] = g.clone().into();
            }
            if s.text {
                o["isText"] = true.into();
            }
            if some_off {
                o[crate::drawlayers::ID] = if c.off { "lb-off" } else { "lb-on" }.into();
            }
            made.push(o);
        }
    }
    let used: std::collections::BTreeSet<usize> = d.items.iter().map(|s| s.cut).collect();
    let n_off = made.iter().filter(|o| o[crate::drawlayers::ID] == "lb-off").count();
    let mut msg = tx.tv("lb.read", &[("name", file.to_string()), ("n", made.len().to_string()), ("l", used.len().to_string())]);
    if moved {
        msg.push(' ');
        msg.push_str(&tx.t("imp.moved"));
    }
    lines.push(msg);
    pr.beds = vec![made].into();
    crate::drawlayers::restamp(&mut pr);
    if used.iter().any(|&i| !d.cuts[i].off) {
        lines.push(tx.t("lb.check"));
    }
    if let Some(b) = d.bounds() {
        if b[2] - b[0] > bed[0] || b[3] - b[1] > bed[1] {
            lines.push(tx.t("imp.tooLarge"));
        }
    }
    let mut note = |t: String| lines.push(format!("{} {t}", tx.t("log.note")));
    if n_off > 0 {
        note(tx.tv("lb.n.off", &[("n", n_off.to_string())]));
    }
    for (k, l) in &d.notes {
        // Namen, wie sie jetzt in der Liste stehen
        let l: Vec<String> = l.iter().map(|x| d.cuts.iter().position(|c| &c.name == x || &c.code() == x).map_or(x.clone(), |i| names[i].clone())).collect();
        note(tx.tv(&format!("lb.n.{k}"), &[("list", l.join(", "))]));
    }
    // Werte je Ebene: was übernommen ist und was von Hand eingestellt werden muss
    let mm = |v: f64| format!("{} mm", crate::jsmath::js_num(v));
    let mut each = |key: &str, f: &dyn Fn(usize, &Cut) -> Option<String>| {
        let l: Vec<String> = d.cuts.iter().enumerate().filter(|(i, c)| used.contains(i) && !c.off).filter_map(|(i, c)| f(i, c).map(|v| if v.is_empty() { names[i].clone() } else { format!("{} ({v})", names[i]) })).collect();
        if !l.is_empty() {
            note(tx.tv(key, &[("list", l.join(", "))]));
        }
    };
    each("lb.n.kerf", &|_, c| (c.kerf != 0.0).then(|| mm(c.kerf)));
    each("lb.n.perf", &|i, c| c.perf.filter(|_| c.mode == "line" && !whole.contains(&i)).map(|p| format!("{} / {}", mm(p[0]), mm(p[1]))));
    each("lb.n.perfNot", &|i, c| (c.perf.is_some() && (c.mode != "line" || whole.contains(&i))).then(String::new));
    each("lb.n.tabsOk", &|_, c| c.tabs.filter(|_| c.mode == "line" && c.perf.is_none()).map(|_| String::new()));
    each("lb.n.zOff", &|_, c| (c.z[0] != 0.0).then(|| mm(c.z[0])));
    each("lb.n.zPass", &|_, c| (c.z[1] != 0.0).then(|| mm(c.z[1])));
    if toned {
        note(tx.t("lb.n.tone"));
    }
    if texts > 0 {
        note(tx.tv("lb.n.text", &[("n", texts.to_string())]));
    }
    if !missing.is_empty() {
        note(tx.tv("lb.n.font", &[("list", missing.join(", "))]));
    }
    for (k, n) in &d.left {
        note(tx.tv(&format!("lb.left.{k}"), &[("n", n.to_string())]));
    }
    (pr, lines)
}

/// Datei lesen: Projekt und Zeilen für die Konsole, oder die Meldung
pub fn open(text: &str, file: &str, bed: [f64; 2], tx: &Texts, seed: &mut u64) -> Result<(Project, Vec<String>), String> {
    let d = lbrn::read(text).map_err(|f| tx.t(if f == Fail::TooBig { "svg.errTooBig" } else { "lb.bad" }))?;
    Ok(project(d, file, bed, tx, seed, &|p| crate::fontlib::trace(p, true).ok()))
}

// ===================================================================== im Hintergrund lesen

/// was nach dem Lesen kommt
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    Open,
    /// „Projekt einfügen“; true = auch „Öffnen“ anbieten
    Insert(bool),
}
type Read = Result<(Project, Vec<String>), String>;
struct Job {
    path: PathBuf,
    goal: Goal,
    started: Instant,
    rx: Receiver<Read>,
}
/// Dateien aus LightBurn, die gerade gelesen werden oder schon gelesen sind
#[derive(Default)]
pub struct Reading {
    now: Option<Job>,
    next: VecDeque<(PathBuf, Goal)>,
    /// fertig gelesen und noch nicht geöffnet (vielleicht wird erst nach ungespeicherten Änderungen gefragt)
    ready: Option<(PathBuf, Project, Vec<String>)>,
}

impl Reading {
    pub fn is_ready(&self, p: &Path) -> bool {
        self.ready.as_ref().is_some_and(|r| r.0 == p)
    }
    pub fn take(&mut self, p: &Path) -> Option<(Project, Vec<String>)> {
        self.is_ready(p).then(|| self.ready.take()).flatten().map(|r| (r.1, r.2))
    }
    pub fn put(&mut self, p: PathBuf, pr: Project, notes: Vec<String>) {
        self.ready = Some((p, pr, notes));
    }
    pub fn forget(&mut self) {
        self.ready = None;
    }
}

fn read_file(p: &Path, bed: [f64; 2], lang: &str, seed: &mut u64) -> Read {
    let tx = Texts::new(lang);
    let size = std::fs::metadata(p).map_err(|e| e.to_string())?.len();
    if size > crate::projsafe::MAX_PROJECT {
        return Err(tx.t("svg.errTooBig"));
    }
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    open(&String::from_utf8_lossy(&bytes), &name, bed, &tx, seed)
}

impl crate::App {
    /// Datei im Hintergrund lesen; danach geht es mit `open_path` oder `insert_path` weiter
    pub(crate) fn lbrn_start(&mut self, p: PathBuf, goal: Goal) {
        self.lbrn.next.push_back((p, goal));
        self.lbrn_next();
    }
    fn lbrn_next(&mut self) {
        if self.lbrn.now.is_some() {
            return;
        }
        let Some((path, goal)) = self.lbrn.next.pop_front() else { return };
        // eigene Reihe von Kennungen, damit sie sich mit neuen Formen nicht überschneiden
        new_id(&mut self.seed);
        let (tx, rx) = channel();
        let (p, bed, lang, mut seed) = (path.clone(), self.project.bed, self.tx.lang.clone(), (self.seed ^ 0x9e37_79b9_7f4a_7c15).max(1));
        let work = move || {
            let _ = tx.send(read_file(&p, bed, &lang, &mut seed));
        };
        // klappt der Thread nicht, ist rx gleich zu Ende und `lbrn_frame` meldet es
        let _ = std::thread::Builder::new().name("lightburn-read".into()).spawn(work);
        self.lbrn.now = Some(Job { path, goal, started: Instant::now(), rx });
    }

    /// einmal je Bild: fertig? Sonst Wartefenster zeigen
    pub(crate) fn lbrn_frame(&mut self, ctx: &egui::Context) {
        let Some(job) = self.lbrn.now.take() else { return };
        let r = match job.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Disconnected) => Err(self.tx.t("lb.bad")),
            Err(TryRecvError::Empty) => {
                let mut stop = false;
                // kleine Dateien sind sofort da: das Fenster soll dafür nicht aufblitzen
                if job.started.elapsed() > Duration::from_millis(250) {
                    let name = job.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    crate::theme::window("LightBurn").id(egui::Id::unique("lbrn-wait")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_TOP, [0.0, 80.0]).show(ctx, |ui| {
                        ui.set_max_width(420.0);
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(format!("{} · {} s", crate::simtab::clean_line(&name), job.started.elapsed().as_secs()));
                        });
                        ui.label(self.tx.t("lb.wait"));
                        stop = ui.button(self.tx.t("dlg.cancel")).clicked();
                    });
                }
                if stop {
                    // der Thread rechnet zu Ende, sein Ergebnis nimmt niemand mehr
                    return self.lbrn_next();
                }
                self.lbrn.now = Some(job);
                return ctx.request_repaint_after(Duration::from_millis(60));
            }
        };
        match r {
            Ok((pr, notes)) => {
                self.lbrn.put(job.path.clone(), pr, notes);
                match job.goal {
                    Goal::Open => self.open_path(job.path),
                    Goal::Insert(open) => self.insert_path(job.path, open),
                }
            }
            Err(e) => self.log(self.tx.tv("proj.openError", &[("e", e)])),
        }
        self.lbrn_next();
    }
}

/// Material-Bibliothek (.clb) als Datei der eigenen Bibliothek: nur Laser-Ebenen
pub fn library(text: &str) -> Option<Value> {
    let l = lbrn::library(text).ok().filter(|l| !l.is_empty())?;
    let mut seed = 0x1b87_3593_u64;
    let layers: Vec<Value> = l
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut m = layer(c);
            m.insert("id".into(), format!("L{}", new_id(&mut seed)).into());
            m.insert("name".into(), c.name.clone().into());
            m.insert("color".into(), crate::project::LAYER_COLORS[i % crate::project::LAYER_COLORS.len()].into());
            Value::Object(m)
        })
        .collect();
    Some(json!({ "laser": { "layers": layers } }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r##"<LightBurnProject AppVersion="2.0.05" FormatVersion="1" MirrorX="False" MirrorY="False">
        <CutSetting type="Cut"><index Value="0"/><name Value="C00"/><maxPower Value="20"/><speed Value="100"/><kerf Value="0.1"/><priority Value="1"/></CutSetting>
        <CutSetting type="Scan"><index Value="1"/><name Value="Gravur"/><maxPower Value="30"/><speed Value="200"/><priority Value="0"/></CutSetting>
        <CutSetting type="Tool"><index Value="30"/><name Value="T1"/></CutSetting>
        <CutSetting_Img type="Image"><index Value="0"/><name Value="C00"/><maxPower Value="40"/><speed Value="50"/><ditherMode Value="threshold"/></CutSetting_Img>
        <Shape Type="Rect" CutIndex="0" W="100" H="80"><XForm>1 0 0 1 60 50</XForm></Shape>
        <Shape Type="Group"><XForm>1 0 0 1 60 50</XForm><Children>
          <Shape Type="Ellipse" CutIndex="0" Rx="5" Ry="5"><XForm>1 0 0 1 20 0</XForm></Shape>
          <Shape Type="Rect" CutIndex="1" W="10" H="10"><XForm>1 0 0 1 -20 0</XForm></Shape></Children></Shape>
        <Shape Type="Rect" CutIndex="30" W="110" H="90"><XForm>1 0 0 1 60 50</XForm></Shape>
        <Shape Type="Text" CutIndex="1" Font="Gibt es nicht,-1,100,5,50,0,0,0,0,0" H="10" Ah="1" Av="1" Str="A"><XForm>1 0 0 1 30 20</XForm></Shape>
        <Shape Type="Bitmap" CutIndex="0" W="20" H="10" SourceHash="0" Data="PIC"><XForm>1 0 0 1 80 20</XForm></Shape>
        <Shape Type="Bitmap" CutIndex="0" W="20" H="10" SourceHash="1" Data="aGFsbG8="><XForm>1 0 0 1 80 20</XForm></Shape>
        </LightBurnProject>"##;

    fn file() -> String {
        let mut png = Vec::new();
        let px: Vec<u8> = (0..8 * 4).flat_map(|i| if i % 3 == 0 { [0, 0, 0, 255] } else { [255; 4] }).collect();
        image::RgbaImage::from_raw(8, 4, px).unwrap().write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        use base64::Engine;
        FILE.replace("PIC", &base64::engine::general_purpose::STANDARD.encode(png))
    }

    #[test]
    fn a_project_with_layers_groups_guides_text_and_picture() {
        let tx = Texts::new("de");
        let mut seed = 77;
        let (p, lines) = open(&file(), "Schild.lbrn2", [300.0, 200.0], &tx, &mut seed).unwrap();
        assert_eq!((p.bed, p.bed_mode(0)), ([300.0, 200.0], "laser"));
        let l = p.data["laserLayers"].as_array().unwrap();
        let row = |i: usize| (l[i]["name"].as_str().unwrap(), l[i]["mode"].as_str().unwrap(), l[i]["power"].as_f64().unwrap(), l[i]["speed"].as_f64().unwrap());
        // Reihenfolge wie in LightBurn: erst die Gravur
        assert_eq!(row(0), ("Gravur", "fill", 30.0, 12000.0));
        let cut = l.iter().position(|x| x["name"] == "Schild C00").unwrap();
        assert_eq!(row(cut), ("Schild C00", "line", 20.0, 6000.0));
        assert!(l.iter().any(|x| x["name"] == format!("Schild C00 {}", tx.t("lb.picture")) && x["fillPower"].as_f64() == Some(40.0) && x["fillSpeed"].as_f64() == Some(3000.0)));
        let s = p.shapes();
        // Rechteck 100 × 80 um 60/50 mm, in Welt-Pixeln (mm × 2)
        assert_eq!((s[0]["millingMode"].as_str(), s[0]["laserLayerId"].clone(), s[0]["points"][0].clone()), (Some("outside"), l[cut]["id"].clone(), json!({ "x": 20.0, "y": 20.0 })));
        assert_eq!((s[1]["type"].as_str(), s[1]["x"].as_f64(), s[1]["w"].as_f64(), s[1]["millingMode"].as_str()), (Some("circle"), Some(160.0), Some(10.0), Some("inside")));
        assert!(s[1]["groupId"].as_str().unwrap().starts_with("grp-") && s[1]["groupId"] == s[2]["groupId"] && s[0].get("groupId").is_none());
        // Hilfsrahmen auf T1: sichtbar, aber nicht gelasert
        assert_eq!(s.iter().map(crate::drawlayers::made).collect::<Vec<_>>()[..4], [true, true, true, false]);
        let t: Vec<&Value> = s.iter().filter(|x| x["isText"] == true).collect();
        assert!(t.len() == 2 && t.iter().all(|x| x["groupId"] == t[0]["groupId"]));
        let b = shapes::shape_bounds(t[0]).unwrap();
        assert!(((b.min_x + b.max_x) / 4.0 - 30.0).abs() < 0.01 && ((b.min_y + b.max_y) / 4.0 - 20.0).abs() < 0.01 && ((b.max_y - b.min_y) / 2.0 - 7.16).abs() < 0.05);
        let i = s.iter().find(|x| x["type"] == "image").unwrap();
        assert_eq!((i["img"]["raster"]["method"].as_str(), i["img"]["interval"].as_f64()), (Some("threshold"), Some(0.1)));
        assert_eq!(picture::size_mm(i).map(|(w, h)| (w.round(), h.round())), Some((20.0, 10.0)));
        assert_eq!(s.iter().filter(|x| x["type"] == "image").count(), 1);
        let has = |k: &str, v: &[(&str, String)]| lines.iter().any(|l| l.contains(&tx.tv(k, v)));
        assert!(has("lb.n.kerf", &[("list", format!("Schild C00 ({} mm)", 0.1))]) && has("lb.n.off", &[("n", "1".into())]) && has("lb.left.image", &[("n", "1".into())]) && has("lb.n.font", &[("list", "Gibt es nicht".into())]), "{lines:?}");
        // als Datei gespeichert und wieder gelesen: dasselbe
        let q = Project::parse(&p.to_text()).ok().unwrap();
        assert_eq!((q.shapes(), q.bed_mode(0)), (p.shapes(), "laser"));
    }

    #[test]
    fn dashes_and_tabs_become_real_ones() {
        let tx = Texts::new("de");
        let t = |x: &str| {
            let t = format!(r#"<LightBurnProject><CutSetting type="Cut"><index Value="0"/><maxPower Value="60"/><speed Value="10"/>{x}</CutSetting><Shape Type="Rect" CutIndex="0" W="60" H="40"><XForm>1 0 0 1 80 80</XForm></Shape></LightBurnProject>"#);
            open(&t, "a.lbrn2", [300.0, 200.0], &tx, &mut 5).unwrap()
        };
        // 200 mm rundum, 3 mm Schnitt und 2 mm Lücke: 40 Striche, zusammen eine Gruppe
        let (p, lines) = t(r#"<perforate Value="1"/><perfLen Value="3"/><perfSkip Value="2"/>"#);
        let s = p.shapes();
        assert_eq!(s.len(), 40);
        assert!(s.iter().all(|x| x["closed"] == false && x["groupId"] == s[0]["groupId"] && s[0]["groupId"].is_string()));
        let (a, b) = (&s[0]["points"][0], &s[0]["points"][1]);
        assert!(((a["x"].as_f64().unwrap() - b["x"].as_f64().unwrap()).abs() / MM_TO_PX - 3.0).abs() < 1e-9);
        assert!(lines.iter().any(|l| l.contains("3 mm / 2 mm")), "{lines:?}");
        // zu fein: die Linie bleibt ganz, und es wird gesagt
        let big = r#"<LightBurnProject><CutSetting type="Cut"><index Value="0"/><perforate Value="1"/></CutSetting><Shape Type="Rect" CutIndex="0" W="1500" H="1000"><XForm>1 0 0 1 900 900</XForm></Shape></LightBurnProject>"#;
        let (p, lines) = open(big, "a.lbrn2", [2000.0, 2000.0], &tx, &mut 5).unwrap();
        assert_eq!((p.shapes().len(), p.shapes()[0]["closed"].as_bool()), (1, Some(true)));
        assert!(lines.iter().any(|l| l.contains(&tx.tv("lb.n.perfNot", &[("list", "a C00".into())]))), "{lines:?}");
        let (p, _) = t(r#"<tabsEnabled Value="1"/><tabCount Value="4"/><tabSize Value="4"/>"#);
        assert_eq!((&p.shapes()[0]["tabN"], &p.shapes()[0]["tabLen"], &p.shapes()[0]["tabMode"]), (&json!(4), &json!(1), &json!("auto")));
        // Z bewegt sich nie ungefragt: beides steht nur in den Hinweisen
        let (p, lines) = t(r#"<zOffset Value="2"/><zPerPass Value="0.5"/><numPasses Value="3"/>"#);
        assert_eq!(p.data["laserLayers"][0]["zStep"].as_f64(), Some(0.0));
        assert!(lines.iter().any(|l| l.contains("2 mm")) && lines.iter().any(|l| l.contains("0.5 mm")), "{lines:?}");
    }

    /// die Beispieldateien gehen durch bis zum G-Code, ohne Fund in der Prüfung
    #[test]
    fn own_files_give_clean_gcode_in_every_language() {
        for (lang, _) in crate::texts::LANGS {
            let tx = Texts::new(lang);
            let st = crate::settings::Settings::from_map(Default::default());
            for e in EXTS {
                let f = PathBuf::from(format!("{}/../tests/fixtures/lightburn-shapes.{e}", env!("CARGO_MANIFEST_DIR")));
                let (p, lines) = read_file(&f, [300.0, 200.0], lang, &mut 9).unwrap();
                assert!(lines.iter().all(|l| !l.contains("lb.") && !l.contains('{')), "{lang} {lines:?}");
                let Ok(r) = (crate::gcode::Job { project: &p, settings: &st, tx: &tx, grbl: None }).make() else { panic!("{lang} {e}: refused") };
                let code = r.gcode.unwrap();
                let o = json!({ "kind": "laser", "sMax": crate::gcode::s_max_now(&p, &st, &tx, None), "knife": crate::run::knife_text(&tx) });
                let found = crate::gcodelint::lint_gcode(&code, &serde_json::from_value(o).unwrap());
                assert!(found.as_array().unwrap().is_empty(), "{lang} {e} {found:.300}");
                // 5 mm/s aus der Datei: F300 beim Schneiden, 150 mm/s: F9000 beim Gravieren; 0,1 mm Ausgleich außen
                assert!(code.contains("F300") && code.contains("F9000") && code.contains("X9.9"), "{e}");
            }
        }
    }

    #[test]
    fn plain_files_get_no_extra_layers_and_bad_ones_a_message() {
        let tx = Texts::new("de");
        let t = r#"<LightBurnProject><CutSetting type="Cut"><index Value="2"/><name Value="C02"/><maxPower Value="60"/><speed Value="100"/></CutSetting><Shape Type="Rect" CutIndex="2" W="42" H="33"><XForm>1 0 0 1 80 84.5</XForm></Shape></LightBurnProject>"#;
        let (p, lines) = open(t, "a.lbrn2", [300.0, 200.0], &tx, &mut 5).unwrap();
        assert!(p.data.get(crate::drawlayers::KEY).is_none() && p.shapes()[0].get(crate::drawlayers::ID).is_none());
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(open("<svg/>", "a.lbrn2", [300.0, 200.0], &tx, &mut 5).err(), Some(tx.t("lb.bad")));
        assert!(is_file("A.LBRN2") && is_file("b.lbrn") && !is_file("c.cncc"));
    }

    #[test]
    fn material_library_becomes_laser_layers() {
        let t = r#"<LightBurnLibrary><Material name="Pappel"><Entry Thickness="3.0000" Desc="Schneiden"><CutSetting type="Cut"><maxPower Value="95"/><speed Value="5"/></CutSetting></Entry></Material></LightBurnLibrary>"#;
        let v = library(t).unwrap();
        let l = &v["laser"]["layers"][0];
        assert_eq!((l["name"].as_str(), l["power"].as_f64(), l["speed"].as_f64(), l["thickness"].as_f64()), (Some("Pappel – Schneiden"), Some(95.0), Some(300.0), Some(3.0)));
        assert!(library("{}").is_none());
    }
}
