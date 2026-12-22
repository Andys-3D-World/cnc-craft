//! AUFTRAG PRÜFEN vor dem Start – nur die Rechnung, das Fenster ist checkwin.rs. Schaut sich den fertigen G-Code an, wie
//! ihn die Maschine bekommt, und nicht die Zeichnung: so gilt die Prüfung auch für fremden G-Code. Gefräst wird dafür
//! einmal im Rechner (simcarve.rs, dieselbe Rechnung wie die Simulation).
//! Schickt nie etwas an die Maschine und hält auch nichts an: Was ein Fund bedeutet, entscheidet startgate.rs.
use crate::gcodelint;
use crate::gcodesim::{Program, MOVE_CUT};
use crate::jsmath::js_num;
use crate::simcarve::{self, Live};
use crate::simmatview::{self, RotPlan};
use crate::simtab::CarveIn;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum State {
    /// nicht geprüft (Grund steht dabei)
    Skip,
    Ok,
    /// ansehen: kann so gewollt sein
    Warn,
    /// kann Werkzeug, Werkstück oder Maschine beschädigen
    Bad,
}

/// Ein Satz zu einem Punkt
#[derive(Debug, Clone, PartialEq)]
pub enum Say {
    /// Textschlüssel und Werte
    Key(&'static str, Vec<(&'static str, String)>),
    /// fertiger Text (Hinweise aus der Rechnung, schon übersetzt)
    Text(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub say: Say,
    /// Zeile im G-Code (0-basiert)
    pub line: Option<u32>,
}

/// Ein Punkt der Liste; Texte: jc.<id>.title / .why / .fix
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: &'static str,
    pub state: State,
    pub notes: Vec<Note>,
    /// so viele weitere Stellen gibt es, die nicht in `notes` stehen
    pub more: usize,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Report {
    pub items: Vec<Item>,
}
impl Report {
    pub fn count(&self, s: State) -> usize {
        self.items.iter().filter(|i| i.state == s).count()
    }
}

/// Punkte in der Reihenfolge der Anzeige
#[cfg(test)]
pub const IDS: [&str; 10] = ["rapid", "spindle", "holder", "loose", "deep", "air", "load", "bed", "lint", "job"];

/// Werte eines Werkzeugs für die Prüfung der Schnittwerte
#[derive(Debug, Clone, Default)]
pub struct Cutting {
    /// Material-Kennung und Vorschlag des Rechners je Werkzeug-Kennung (`calcCutData`)
    pub material: String,
    pub rec: Vec<(String, Value)>,
    pub spindle_w: f64,
    pub max_rpm: f64,
}

pub struct Input {
    pub text: Arc<String>,
    pub carve: CarveIn,
    pub rot: Option<RotPlan>,
    pub bed: [f64; 2],
    /// der G-Code kommt aus der Zeichnung: die Werkzeuge je Abschnitt sind sicher bekannt
    pub own: bool,
    /// Hinweise aus der Rechnung (übersetzt) und die der Spannmutter (stehen auch in `warnings`)
    pub warnings: Vec<String>,
    pub nut: Vec<String>,
    /// Anfang des Hinweises „zu tief“ (stock.tooDeep) in der Sprache des Programms
    pub deep: String,
    /// Kommentar vor einem Schleppmesser im G-Code (run::knife_text): dort ist die Spindel mit Absicht aus
    pub knife: String,
    pub cutting: Cutting,
}

/// höchstens so viele Stellen je Punkt
const MOST: usize = 6;
/// lose Teile kleiner als das (mm) zählen nicht: Späne und die Kerne kleiner Löcher
const SMALL: f64 = 8.0;
/// so viel tiefer als das Material darf ein Schnitt gehen (mm), wie bei stock.tooDeep
const OVER: f64 = 1.0;

fn mm(v: f64) -> String {
    js_num((v * 10.0).round() / 10.0 + 0.0)
}
fn key(k: &'static str, p: Vec<(&'static str, String)>) -> Note {
    Note { say: Say::Key(k, p), line: None }
}
fn at(k: &'static str, line: u32) -> Note {
    Note { say: Say::Key(k, vec![]), line: Some(line) }
}
fn item(id: &'static str, bad: State, mut notes: Vec<Note>) -> Item {
    let more = notes.len().saturating_sub(MOST);
    notes.truncate(MOST);
    Item { id, state: if notes.is_empty() { State::Ok } else { bad }, notes, more }
}
fn skip(id: &'static str, why: &'static str) -> Item {
    Item { id, state: State::Skip, notes: vec![key(why, vec![])], more: 0 }
}

/// Zeilen gleich hintereinander sind eine Stelle (ein Bogen aus vielen Stücken)
fn places(lines: impl Iterator<Item = u32>) -> Vec<u32> {
    let mut out: Vec<u32> = vec![];
    let mut last = None;
    for l in lines {
        if last.is_none_or(|p: u32| l > p + 1) {
            out.push(l);
        }
        last = Some(l);
    }
    out
}

/// Teil, das nach dem Fräsen an nichts mehr hängt: Lage (Mitte) und Größe in mm
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loose {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Lose Teile im fertigen Raster: zusammenhängendes Material, das den Rand des Rasters nicht berührt. Haltestege und
/// Zwiebelhaut halten von selbst fest, weil dort Material stehen bleibt
pub fn loose_parts(h: &[f32], nx: usize, ny: usize, x0: f64, y0: f64, cell: f64, t: f64) -> Vec<Loose> {
    let gone = |i: usize| f64::from(h[i]) <= -t + 0.02;
    let mut seen = vec![false; nx * ny];
    let mut out = vec![];
    let mut todo: Vec<usize> = vec![];
    for s in 0..nx * ny {
        if seen[s] || gone(s) {
            continue;
        }
        let (mut a, mut b, mut c, mut d) = (nx, 0, ny, 0);
        seen[s] = true;
        todo.push(s);
        while let Some(i) = todo.pop() {
            let (x, y) = (i % nx, i / nx);
            (a, b, c, d) = (a.min(x), b.max(x), c.min(y), d.max(y));
            let mut go = |j: usize| {
                if !seen[j] && !gone(j) {
                    seen[j] = true;
                    todo.push(j);
                }
            };
            if x > 0 {
                go(i - 1);
            }
            if x + 1 < nx {
                go(i + 1);
            }
            if y > 0 {
                go(i - nx);
            }
            if y + 1 < ny {
                go(i + nx);
            }
        }
        if a == 0 || c == 0 || b + 1 == nx || d + 1 == ny {
            continue;
        }
        let (w, hh) = ((b - a + 1) as f64 * cell, (d - c + 1) as f64 * cell);
        if w >= SMALL && hh >= SMALL {
            out.push(Loose { x: x0 + (a + b + 1) as f64 / 2.0 * cell, y: y0 + (c + d + 1) as f64 / 2.0 * cell, w, h: hh });
        }
    }
    out.sort_by(|p, q| (q.w * q.h).total_cmp(&(p.w * p.h)));
    out
}

/// Drehzahl und häufigster Vorschub je Abschnitt: höchstes S; F der Schnitte in der Fläche, nach Weg gewichtet
fn speeds(p: &Program, text: &str, sect: &[i32]) -> Vec<(f64, f64)> {
    let n = sect.last().map_or(1, |k| *k as usize + 1);
    let mut out = vec![(0.0f64, 0.0f64); n];
    let (mut s, mut f) = (0.0, 0.0);
    let mut feed_of = vec![];
    for (i, l) in text.split('\n').enumerate() {
        for (c, v) in crate::toolsplit::words(l) {
            match c {
                'S' => s = v,
                'F' => f = v,
                _ => {}
            }
        }
        feed_of.push(f);
        let k = sect.get(i).map_or(0, |k| *k as usize);
        out[k].0 = out[k].0.max(s);
    }
    let mut way: Vec<Vec<(f64, f64)>> = vec![vec![]; n];
    for m in 0..p.kind.len() {
        if p.kind[m] != MOVE_CUT || p.z0[m].min(p.z1[m]) >= 0.0 {
            continue;
        }
        let l = f64::from(p.x1[m] - p.x0[m]).hypot(f64::from(p.y1[m] - p.y0[m]));
        let line = p.line[m] as usize;
        let (Some(k), Some(f)) = (sect.get(line), feed_of.get(line)) else { continue };
        let w = &mut way[*k as usize];
        match w.iter_mut().find(|x| x.0 == *f) {
            Some(x) => x.1 += l,
            None => w.push((*f, l)),
        }
    }
    for (o, w) in out.iter_mut().zip(way) {
        o.1 = w.into_iter().filter(|x| x.1 > 0.0).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0.0, |x| x.0);
    }
    out
}

/// Vorschub in der Luft: Anteil und Länge (mm) der Schnitt-Bewegungen über dem Material
fn air_share(p: &Program) -> (f64, f64) {
    let (mut air, mut all) = (0.0, 0.0);
    for m in 0..p.kind.len() {
        if p.kind[m] != MOVE_CUT {
            continue;
        }
        let d = [p.x1[m] - p.x0[m], p.y1[m] - p.y0[m], p.z1[m] - p.z0[m]].map(f64::from);
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        all += l;
        if p.z0[m].min(p.z1[m]) > 0.05 {
            air += l;
        }
    }
    (if all > 0.0 { air / all } else { 0.0 }, air)
}

fn tool_name(t: Option<&Value>) -> String {
    t.and_then(|t| t["name"].as_str()).filter(|s| !s.is_empty()).unwrap_or("?").to_string()
}

fn load_notes(p: &Program, i: &Input, tools: &[Option<Value>], sect: &[i32]) -> Vec<Note> {
    let mut out: Vec<Note> = vec![];
    for (k, (rpm, feed)) in speeds(p, &i.text, sect).into_iter().enumerate() {
        let Some(t) = tools.get(k).and_then(Option::as_ref) else { continue };
        if rpm <= 0.0 || feed <= 0.0 {
            continue;
        }
        let name = tool_name(Some(t));
        let c = &i.cutting;
        if c.max_rpm > 0.0 && rpm > c.max_rpm {
            out.push(key("jc.load.rpm", vec![("tool", name.clone()), ("rpm", js_num(rpm)), ("max", js_num(c.max_rpm))]));
        }
        // Fräser ausdrücklich für ein anderes Material angehakt (toolmats.rs); checkwin.rs setzt die Namen ein
        if crate::toolmats::wrong_for(t, &c.material) {
            out.push(key("jc.load.mat", vec![("tool", name.clone()), ("mat", c.material.clone()), ("for", crate::toolmats::clean(t.get("mats")).join(","))]));
        }
        let Some(rec) = c.rec.iter().find(|r| Some(r.0.as_str()) == t["id"].as_str()).map(|r| &r.1) else { continue };
        let mut used = t.clone();
        (used["rpm"], used["feedrate"]) = (json!(rpm), json!(feed));
        let load = crate::toolpic::cut_load(&used, &c.material, rec, c.spindle_w, c.max_rpm);
        for w in load["warn"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let k = match w {
                "rub" => "load.warn.rub",
                "fast" => "load.warn.fast",
                "deep" => "load.warn.deep",
                "flute" => "load.warn.flute",
                "power" => "load.warn.power",
                _ => continue,
            };
            out.push(key(k, vec![("tool", name.clone()), ("rpm", js_num(rpm)), ("feed", js_num(feed))]));
        }
    }
    let mut seen: Vec<Note> = vec![];
    for n in out {
        if !seen.contains(&n) {
            seen.push(n);
        }
    }
    seen
}

fn lint_item(i: &Input) -> Item {
    let s_max = i.carve.s_max();
    let o = serde_json::from_value(json!({ "kind": gcodelint::lint_kind_of(&i.carve.mode), "sMax": s_max, "knife": i.knife }));
    let list = match o {
        Ok(o) => gcodelint::lint_gcode(&i.text, &o),
        Err(_) => return skip("lint", "jc.skip.error"),
    };
    let notes = list
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| Note {
            say: Say::Key("jc.lint.line", vec![("rule", f["rule"].as_str().unwrap_or("").into()), ("text", f["text"].as_str().unwrap_or("").into())]),
            line: f["line"].as_u64().and_then(|l| l.checked_sub(1)).map(|l| l as u32),
        })
        .collect();
    item("lint", State::Warn, notes)
}

/// Prüfen. `stop` bricht ab (dann None), `done` = Fortschritt in Promille
pub fn run(i: &Input, stop: &AtomicBool, done: &AtomicU32) -> Option<Report> {
    let l = crate::simtab::build(i.text.clone(), i.rot.as_ref());
    let (p, rot) = (&*l.prog, l.rot.as_ref());
    let mill = i.carve.mode == "mill";
    let mut items: Vec<Item> = vec![];
    // Drehachse oder A-Wörter: die Fräsregeln gelten für die flache Platte
    let lint = if rot.is_some() { skip("lint", "jc.skip.rotary") } else { lint_item(i) };
    let bed = match rot {
        Some(_) => skip("bed", "jc.skip.rotary"),
        None => {
            // Laser-Kopf neben der Spindel: im Bett bleiben muss die Maschine, nicht der Laserpunkt
            let b = &crate::laserstep::spindle_bounds(&p.bounds, &i.text);
            let out = b.iter().all(|v| v.is_finite()) && crate::simtab::out_of_bed(b, i.bed);
            let n = vec![("x0", mm(b[0])), ("x1", mm(b[3])), ("y0", mm(b[1])), ("y1", mm(b[4])), ("w", mm(i.bed[0])), ("h", mm(i.bed[1]))];
            item("bed", State::Warn, if out { vec![key("jc.bed.out", n)] } else { vec![] })
        }
    };
    let mut warnings: Vec<String> = i.warnings.iter().filter(|w| !i.nut.contains(w)).cloned().collect();
    if mill {
        let sect = simcarve::tool_sections(i.text.split('\n').map(|x| x.strip_suffix('\r').unwrap_or(x)));
        let known = i.carve.thickness(&i.text);
        let setup = i.carve.setup(p, rot, &i.text);
        let mut live = setup.as_ref().and_then(|s| {
            let cp = Arc::new(simmatview::carve_prog(p, &i.text, rot));
            Live::create(cp, &simmatview::opts(s, s.auto))
        });
        // Abschnitte, die nichts wegnehmen
        let mut idle: Vec<usize> = vec![];
        if let Some(live) = live.as_mut() {
            let n = p.kind.len();
            let of = |m: usize| sect.get(p.line[m] as usize).map_or(0, |k| *k as usize);
            let mut m = 0;
            while m < n {
                let k = of(m);
                let end = (m..n).find(|j| of(*j) != k).unwrap_or(n);
                let before = live.h.clone();
                let cuts = (m..end).any(|j| p.kind[j] == MOVE_CUT);
                while m < end {
                    if stop.load(Ordering::Relaxed) {
                        return None;
                    }
                    m = (m + 200).min(end);
                    live.run_to(m, 0.0);
                    done.store((m as f64 / n as f64 * 1000.0) as u32, Ordering::Relaxed);
                }
                if cuts && live.h == before {
                    idle.push(k);
                }
            }
        }
        match (&live, &setup) {
            (Some(live), Some(setup)) => {
                let of = |kind: &str| places(live.warnings.iter().filter(|w| w.1 == kind).map(|w| w.0 as u32));
                items.push(item("rapid", State::Bad, of("rapid").into_iter().map(|l| at("sim.warn.rapid", l)).collect()));
                let off: Vec<Note> = of("spindleOff").into_iter().map(|l| at("sim.warn.spindleOff", l)).collect();
                let on = |l: &str| crate::toolsplit::words(l).iter().any(|w| w.0 == 'M' && (w.1 == 3.0 || w.1 == 4.0));
                // nur ein Schleppmesser: da gehört die Spindel aus
                let used = || setup.tools.iter().flatten();
                let blade = used().next().is_some() && used().all(|t| t["type"] == "dragknife");
                items.push(if off.is_empty() && !blade && !i.text.lines().any(on) {
                    // Oberfräse mit eigenem Schalter: davon weiß der G-Code nichts
                    item("spindle", State::Warn, vec![key("jc.spindle.none", vec![])])
                } else {
                    item("spindle", State::Bad, off)
                });
                let mut hits: Vec<Note> = i.nut.iter().map(|t| Note { say: Say::Text(t.clone()), line: None }).collect();
                hits.extend(of("holder").into_iter().map(|l| at("sim.warn.holder", l)));
                hits.extend(of("shank").into_iter().map(|l| at("sim.warn.shank", l)));
                items.push(item("holder", State::Bad, hits));
                if rot.is_some() {
                    items.push(skip("loose", "jc.skip.rotary"));
                    items.push(skip("deep", "jc.skip.rotary"));
                } else {
                    let mut notes: Vec<Note> = loose_parts(&live.h, live.nx, live.ny, live.x0, live.y0, live.cell, live.t)
                        .into_iter()
                        .map(|q| key("jc.loose.part", vec![("w", mm(q.w)), ("h", mm(q.h)), ("x", mm(q.x)), ("y", mm(q.y))]))
                        .collect();
                    items.push(if known.is_some() {
                        item("loose", State::Warn, notes)
                    } else if notes.is_empty() {
                        skip("loose", "jc.skip.thick")
                    } else {
                        // geratene Dicke: zeigen, aber nicht bei jedem Start danach fragen
                        notes.insert(0, key("jc.loose.guess", vec![("t", mm(setup.auto))]));
                        item("loose", State::Skip, notes)
                    });
                    match known {
                        None => items.push(skip("deep", "jc.skip.thick")),
                        Some(t) => {
                            let z = -p.cut_min_z;
                            let notes = if z > t + OVER { vec![key("stock.tooDeep", vec![("z", mm(z)), ("t", mm(t)), ("d", mm(z - t))])] } else { vec![] };
                            // derselbe Hinweis aus der Rechnung steht sonst zweimal da
                            if !notes.is_empty() {
                                warnings.retain(|w| i.deep.is_empty() || !w.starts_with(&i.deep));
                            }
                            items.push(item("deep", State::Warn, notes));
                        }
                    }
                }
                let mut notes: Vec<Note> = idle.iter().map(|k| key("jc.air.tool", vec![("tool", tool_name(setup.tools.get(*k).and_then(Option::as_ref)))])).collect();
                let (share, len) = air_share(p);
                if share > 0.35 && len > 1000.0 {
                    notes.push(key("jc.air.share", vec![("p", js_num((share * 100.0).round())), ("m", mm(len / 1000.0))]));
                }
                items.push(item("air", State::Warn, notes));
                items.push(if i.own { item("load", State::Warn, load_notes(p, i, &setup.tools, &sect)) } else { skip("load", "jc.skip.foreign") });
            }
            _ => {
                // unter Z0 fährt nichts: der Fräser berührt das Material nie
                items.push(item("air", State::Bad, vec![key("jc.air.none", vec![])]));
            }
        }
    }
    items.push(bed);
    items.push(lint);
    if i.own {
        items.push(item("job", State::Warn, warnings.into_iter().map(|t| Note { say: Say::Text(t), line: None }).collect()));
    }
    Some(Report { items })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn tool(d: f64) -> Value {
        json!({ "id": "a", "name": "E6", "type": "endmill", "diameter": d, "shankDia": d, "fluteLen": 22, "length": 50, "flutes": 2, "stepZ": 2, "stickout": 30 })
    }
    fn input(text: &str, thick: f64) -> Input {
        Input {
            text: Arc::new(text.into()),
            carve: CarveIn::flat("mill", vec![tool(6.0)], [0.0, 0.0, 200.0, 200.0, thick]),
            rot: None,
            bed: [300.0, 200.0],
            own: true,
            warnings: vec![],
            nut: vec![],
            knife: crate::run::knife_text(&Texts::new("en")),
            deep: Texts::new("en").raw("stock.tooDeep").split('{').next().unwrap().into(),
            cutting: Cutting { material: "softwood".into(), rec: vec![("a".into(), json!({ "fz": 0.05, "stepZ": 3 }))], spindle_w: 0.0, max_rpm: 24000.0 },
        }
    }
    fn check(i: &Input) -> Report {
        run(i, &AtomicBool::new(false), &AtomicU32::new(0)).unwrap()
    }
    fn state(r: &Report, id: &str) -> State {
        r.items.iter().find(|i| i.id == id).unwrap_or_else(|| panic!("{id}")).state
    }
    /// Quadrat 60 × 60 außen herum, 12 mm Material; `z` = letzte Tiefe, `tab` = Steg in der Mitte der letzten Seite
    fn square(z: f64, tab: bool) -> String {
        let last = if tab { format!("G1 X75 Y40\nG1 Z-9\nG1 X60\nG1 Z{z}\nG1 X40\n") } else { "G1 X40 Y40\n".into() };
        format!("G21\nG90\nG0 Z5\nM3 S12000\nG0 X40 Y40\nG1 Z{z} F300\nG1 Y100 F1200\nG1 X100\nG1 Y40\n{last}G0 Z5\nM5\nM30\n")
    }

    #[test]
    fn a_clean_job_has_no_findings() {
        let r = check(&input(&square(-6.0, false), 12.0));
        assert!(r.items.iter().all(|i| i.state == State::Ok), "{r:?}");
        assert_eq!(r.items.iter().map(|i| i.id).collect::<Vec<_>>(), IDS.to_vec());
    }

    /// Schleppmesser (Issue #36): Spindel aus ist richtig; mit einem Fräser bleibt es ein Fehler
    #[test]
    fn a_drag_knife_needs_no_spindle() {
        let knife = crate::run::knife_text(&Texts::new("en"));
        let text = square(-6.0, false).replace("M3 S12000", &format!("M5\n({knife})"));
        let mut i = input(&text, 12.0);
        assert_eq!(state(&check(&i), "spindle"), State::Bad);
        i.carve.tools[0]["type"] = json!("dragknife");
        let r = check(&i);
        assert_eq!((state(&r, "spindle"), state(&r, "lint")), (State::Ok, State::Ok), "{r:?}");
        // Eilgang mit dem Messer im Material bleibt ein Fehler
        let mut i = input(&text.replace("G1 Y100", "G0 Y100"), 12.0);
        i.carve.tools[0]["type"] = json!("dragknife");
        assert_eq!(state(&check(&i), "rapid"), State::Bad);
        // kein M3 im ganzen Programm: „von Hand einschalten“ steht beim Messer nicht
        let mut i = input(&text.replace("M5\n", ""), 12.0);
        i.carve.tools[0]["type"] = json!("dragknife");
        assert_eq!(state(&check(&i), "spindle"), State::Ok);
    }

    /// Durch das Material: ohne Steg lose, mit Steg nicht; die Größe stimmt
    #[test]
    fn a_part_cut_free_is_found_and_a_tab_holds_it() {
        let r = check(&input(&square(-12.2, false), 12.0));
        let i = r.items.iter().find(|i| i.id == "loose").unwrap();
        assert_eq!((i.state, i.notes.len()), (State::Warn, 1), "{i:?}");
        let Say::Key(k, p) = &i.notes[0].say else { panic!() };
        let n = |k: &str| p.iter().find(|x| x.0 == k).unwrap().1.parse::<f64>().unwrap();
        assert_eq!(*k, "jc.loose.part");
        assert!((n("w") - 54.0).abs() < 0.6 && (n("h") - 54.0).abs() < 0.6 && (n("x") - 70.0).abs() < 0.4, "{p:?}");
        assert_eq!(state(&check(&input(&square(-12.2, true), 12.0)), "loose"), State::Ok);
        // Dicke unbekannt: geraten, und das steht dabei; „zu tief“ lässt sich dann nicht prüfen
        let r = check(&input(&square(-12.2, false), 0.0));
        assert_eq!((state(&r, "loose"), state(&r, "deep")), (State::Skip, State::Skip));
        let i = r.items.iter().find(|i| i.id == "loose").unwrap();
        assert!(matches!(i.notes[0].say, Say::Key("jc.loose.guess", _)), "{i:?}");
    }

    #[test]
    fn dangers_are_red_and_name_the_line() {
        // Eilgang quer durch das Material
        let r = check(&input("G21\nG90\nM3 S12000\nG0 Z5\nG0 X40 Y40\nG1 Z-3 F300\nG1 X80 F1200\nG0 X80 Y90\nG0 Z5\nM5\n", 12.0));
        let i = r.items.iter().find(|i| i.id == "rapid").unwrap();
        assert_eq!((i.state, i.notes[0].line), (State::Bad, Some(7)), "{i:?}");
        // Spindel ausgeschaltet; ganz ohne M3 läuft sie vielleicht über einen Schalter: ansehen
        let r = check(&input("G21\nG90\nM5\nG0 Z5\nG0 X40 Y40\nG1 Z-3 F300\nG1 X80 F1200\nG0 Z5\n", 12.0));
        assert_eq!(state(&r, "spindle"), State::Bad);
        let r = check(&input("G21\nG90\nG0 Z5\nG0 X40 Y40\nG1 Z-3 F300\nG1 X80 F1200\nG0 Z5\n", 12.0));
        assert_eq!(state(&r, "spindle"), State::Warn);
        // tiefer, als der Fräser herausschaut: Nut 35 mm tief, 30 mm Überstand
        let r = check(&input("G21\nG90\nM3 S12000\nG0 Z5\nG0 X40 Y40\nG1 Z-35 F300\nG1 X80 F1200\nG0 Z5\nM5\n", 40.0));
        assert_eq!(state(&r, "holder"), State::Bad);
        // Z-Nullpunkt falsch: nichts unter der Oberseite
        let r = check(&input("G21\nG90\nM3 S12000\nG0 Z5\nG0 X40 Y40\nG1 Z1 F300\nG1 X80 F1200\nG0 Z5\nM5\n", 12.0));
        assert_eq!(state(&r, "air"), State::Bad);
    }

    #[test]
    fn depth_bed_and_cutting_values() {
        let mut i = input(&square(-15.0, true), 12.0);
        // derselbe Hinweis aus der Rechnung steht nicht zweimal da
        i.warnings = vec![Texts::new("en").tv("stock.tooDeep", &[("z", "15".into()), ("t", "12".into()), ("d", "3".into())]), "shape 3 skipped".into()];
        let r = check(&i);
        assert_eq!(state(&r, "deep"), State::Warn);
        let job = r.items.iter().find(|i| i.id == "job").unwrap();
        assert_eq!(job.notes.len(), 1, "{job:?}");
        // genau bis zur Opferplatte ist in Ordnung
        assert_eq!(state(&check(&input(&square(-12.5, true), 12.0)), "deep"), State::Ok);
        let mut i = input(&square(-6.0, false), 12.0);
        i.bed = [90.0, 200.0];
        assert_eq!(state(&check(&i), "bed"), State::Warn);
        // 1200 mm/min bei 12000 U/min, 2 Schneiden = 0,05 je Zahn; der zehnte Teil reibt, 40000 U/min sind zu viel
        let says = |t: String| check(&input(&t, 12.0)).items.into_iter().find(|i| i.id == "load").unwrap().notes.into_iter().map(|n| match n.say { Say::Key(k, _) => k, _ => "" }).collect::<Vec<_>>();
        assert_eq!(says(square(-6.0, false).replace("F1200", "F120")), ["load.warn.rub"]);
        assert_eq!(says(square(-6.0, false).replace("F1200", "F3000")), ["load.warn.fast"]);
        assert!(says(square(-6.0, false).replace("S12000", "S40000")).contains(&"jc.load.rpm"));
        // Vorschlag begrenzt (fzHi): „zu viel“ erst über dem Doppelten der Grenze des Materials, „zu wenig“ am Vorschlag
        for (fz, want) in [(0.0667, None), (0.16, Some("fast")), (0.02, None), (0.012, Some("rub"))] {
            let t = json!({ "type": "endmill", "diameter": 3, "flutes": 1, "fluteLen": 12, "rpm": 10000, "feedrate": fz * 10000.0, "stepZ": 1 });
            let l = crate::toolpic::cut_load(&t, "softwood", &json!({ "fz": 0.032, "fzHi": 0.075, "stepZ": 3 }), 0.0, 24000.0);
            assert_eq!(l["warn"].as_array().unwrap().first().and_then(Value::as_str), want, "{fz}: {l}");
        }
        // Haken für ein anderes Material als das eingestellte (Weichholz); passender oder kein Haken sagt nichts
        for (mats, want) in [(json!(["alu", "brass"]), 1), (json!(["wood"]), 0), (json!([]), 0)] {
            let mut i = input(&square(-6.0, false), 12.0);
            i.carve.tools[0]["mats"] = mats;
            let load = check(&i).items.into_iter().find(|i| i.id == "load").unwrap();
            assert_eq!(load.notes.len(), want, "{load:?}");
            assert!(load.notes.iter().all(|n| matches!(&n.say, Say::Key("jc.load.mat", p) if p[2].1 == "alu,brass")), "{load:?}");
        }
        // fremder G-Code: Werkzeug unbekannt, also keine Aussage
        let mut i = input(&square(-6.0, false), 12.0);
        i.own = false;
        let r = check(&i);
        assert_eq!(state(&r, "load"), State::Skip);
        assert!(r.items.iter().all(|i| i.id != "job"));
    }

    #[test]
    fn a_tool_without_work_is_named() {
        let t = square(-6.0, false).replace("M5\nM30\n", "M5\nM0 (E6)\nM3 S12000\nG0 X60 Y37\nG1 Z2 F300\nG1 X90 F1200\nG0 Z5\nM5\nM30\n");
        let r = check(&input(&t, 12.0));
        let i = r.items.iter().find(|i| i.id == "air").unwrap();
        assert!(matches!(&i.notes[..], [Note { say: Say::Key("jc.air.tool", _), .. }]), "{i:?}");
    }

    #[test]
    fn a_stopped_check_has_no_result() {
        assert_eq!(run(&input(&square(-6.0, false), 12.0), &AtomicBool::new(true), &AtomicU32::new(0)), None);
    }

    #[test]
    fn laser_and_texts() {
        let mut i = input("G21\nG90\nM4 S0\nG0 X10 Y10\nG1 X50 S500 F1000\nM5\n", 3.0);
        i.carve = CarveIn::flat("laser", vec![], [0.0, 0.0, 200.0, 200.0, 3.0]);
        let r = check(&i);
        assert_eq!(r.items.iter().map(|i| i.id).collect::<Vec<_>>(), ["bed", "lint", "job"]);
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for id in IDS {
                for k in ["title", "why", "fix"] {
                    assert!(tx.has_key(&format!("jc.{id}.{k}")), "{l} {id} {k}");
                }
            }
        }
    }
}
