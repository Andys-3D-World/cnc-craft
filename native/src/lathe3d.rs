//! DREHTEIL IN 3D IM PROBESTÜCK – wie LatheView der App (src/lathe/latheView.ts, latheScene, planMoves, movesFromProgram in
//! src/lathe/latheSim.ts, latheSimJob in latheSimRust.ts): Material mit Abtrag, Futter (dreht sich beim Abspielen),
//! Meißel an der Stelle der Fahrt, Reitstock und die Bahnen. Für das Dreh-Fenster (lathewin.rs, Knopf „3D“) und die
//! Simulation (simtab.rs, Material bei Drehbank-Programmen).
//!
//! Gerechnet wird mit den Dateien der App: lathesim.rs (Materialstand, Netze des Drehteils, Bahnen, Fahrten aus dem Plan)
//! und lathemesh.rs (Futter, Reitstock, Meißel). Gezeichnet mit dem kleinen 3D-Betrachter des Probestücks (meshview.rs)
//! (auf der Grafikkarte mit dem Aussehen des Materials wie die App, mesh3d.rs), ohne Durchsichtigkeit. Nur Anzeige – nichts geht an die Maschine.
use crate::gcodesim::{Program, MOVE_RAPID};
use crate::lathe::Tool;
use crate::lathesim::{self, Move, Replay, Stock};
use crate::meshview::{Item, MeshView, T, V};
use crate::{lathemesh, latheset};
use eframe::egui::{self, Color32, Vec2};
use serde_json::{json, Value};
use std::time::Instant;

/// Werkstoff der Drehbank → Farbe (COLORS in latheView.ts)
pub fn color_of(material: &str) -> [f32; 3] {
    match material {
        "alu" => [0.82, 0.84, 0.87],
        "brass" => [0.86, 0.72, 0.36],
        "stainless" => [0.76, 0.78, 0.8],
        "plastic" => [0.9, 0.9, 0.86],
        _ => [0.66, 0.69, 0.74],
    }
}

fn n(v: &Value, k: &str) -> f64 {
    crate::jobtext::js_number(v.get(k))
}
fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// X-Wert im Programm je mm Radius (xFactor in latheView.ts)
pub fn x_factor(set: &Value) -> f64 {
    let out = &set["out"];
    let m = s(out, "xMode");
    (if m == "dia" || m == "g7" { 2.0 } else { 1.0 }) * n(out, "xSign")
}

/// Die Szene (latheScene): Fahrten mit der Nummer ihres Werkzeugs in `tools` (Format der Drehbank-Werkzeuge)
pub struct Scene {
    pub moves: Vec<Move>,
    pub tools: Vec<Value>,
    pub stock: Stock,
    /// Reitstock: Stelle, Durchmesser
    pub tail: Option<(f64, f64)>,
    /// −1 = Werkzeug vorne, +1 = hinten
    pub side: f64,
    /// Drehrichtung des Futters (M3 = 1, M4 = −1)
    pub dir: f64,
    pub color: [f32; 3],
    /// Material der 3D-Ansichten (LOOK_MAT in latheView.ts): gedrehte Stellen zeigen Kernfarbe und Glanz
    pub look: Option<crate::matlook::Look>,
}

impl Scene {
    pub fn new(set: &Value, moves: Vec<Move>, tools: Vec<Value>) -> Scene {
        let j = &set["job"];
        Scene {
            moves,
            tools,
            stock: Stock {
                r: n(j, "stockD") / 2.0,
                front: n(j, "faceAllow"),
                stick_out: n(j, "stickOut"),
                hole_d: j["holeD"].as_f64().unwrap_or(0.0),
                hole_l: j["holeL"].as_f64().unwrap_or(0.0),
            },
            tail: (j.get("tailOn") == Some(&Value::Bool(true))).then(|| (n(j, "tailZ"), n(j, "tailD"))),
            side: if s(set, "post") == "rear" { 1.0 } else { -1.0 },
            dir: if s(&set["out"], "dir") == "M4" { -1.0 } else { 1.0 },
            color: color_of(s(set, "material")),
            look: {
                let r = n(j, "stockD") / 2.0;
                crate::matlook::look(crate::matlook::lathe_mat(s(set, "material")), 0, 0.0, r, r, 0.0)
            },
        }
    }
}

/// Werkzeug-Liste wie latheSimJob: jedes Werkzeug einmal, in der Reihenfolge des ersten Auftretens
fn unique(picks: &[Option<usize>], all: &[Value]) -> (Vec<i64>, Vec<Value>) {
    let mut order: Vec<usize> = vec![];
    let idx = picks
        .iter()
        .map(|p| match p {
            Some(k) if *k < all.len() => match order.iter().position(|x| x == k) {
                Some(i) => i as i64,
                None => {
                    order.push(*k);
                    order.len() as i64 - 1
                }
            },
            _ => -1,
        })
        .collect();
    (idx, order.into_iter().map(|k| all[k].clone()).collect())
}

/// Fahrten aus dem Plan des Dreh-Fensters (planMoves): Anfang jeder Bearbeitung ist die sichere Stelle vor dem Teil.
/// Das Werkzeug einer Bearbeitung ist `tool` im Plan = Stelle in `all` (Werkzeuge des Fensters)
pub fn plan_moves(plan: &Value, set: &Value, all: &[Value]) -> (Vec<Move>, Vec<Value>) {
    let list: Vec<&Value> = plan["runs"].as_array().into_iter().flatten().collect();
    let runs: Vec<Vec<(f64, f64, bool)>> =
        list.iter().map(|r| r["moves"].as_array().into_iter().flatten().map(|m| (n(m, "z"), n(m, "r"), m["rapid"] == true)).collect()).collect();
    let j = &set["job"];
    let raw = lathesim::plan_moves(&runs, n(j, "faceAllow") + n(j, "safeZ"), n(j, "stockD") / 2.0 + n(j, "safeX"));
    let picks: Vec<Option<usize>> = raw.iter().map(|m| m["tool"].as_u64().and_then(|run| list.get(run as usize)).and_then(|r| r["tool"].as_u64()).map(|k| k as usize)).collect();
    let (idx, tools) = unique(&picks, all);
    let pitch = list.iter().flat_map(|r| r["moves"].as_array().into_iter().flatten()).map(|m| m["pitch"].as_f64().unwrap_or(0.0));
    let moves = raw.iter().zip(idx).zip(pitch).map(|((m, t), pitch)| Move { z0: n(m, "z0"), r0: n(m, "r0"), z1: n(m, "z1"), r1: n(m, "r1"), rapid: m["rapid"] == true, tool: t, line: n(m, "line"), pitch }).collect();
    (moves, tools)
}

/// Steigung eines Gewindeschnitts: „G33 Z-12 K1.5“ → 1,5 (mm). 0 = kein Gewindeschnitt
pub fn thread_pitch(line: &str) -> f64 {
    let g = crate::run::word_values(line, 'G');
    if g.contains(&33.0) {
        crate::run::word_values(line, 'K').first().map_or(0.0, |k| k.abs())
    } else {
        0.0
    }
}

/// Fahrten aus einem gelesenen Programm (movesFromProgram + lathe_moves): k = X-Wert je mm Radius, Werkzeug aus „T3“
pub fn program_moves(p: &Program, text: &str, k: f64, all: &[Value]) -> (Vec<Move>, Vec<Value>) {
    let list: Vec<(f64, bool)> = all.iter().map(|t| (n(t, "num"), s(t, "type") == "turn")).collect();
    let per_line = lathesim::line_tools(text.split('\n'), &list);
    let picks: Vec<Option<usize>> = p
        .line
        .iter()
        .map(|&l| {
            let t = per_line.get(l as usize).or(per_line.last()).copied().unwrap_or(-1);
            (t >= 0).then_some(t as usize)
        })
        .collect();
    let (idx, tools) = unique(&picks, all);
    let pitch: Vec<f64> = text.split('\n').map(thread_pitch).collect();
    let moves = (0..p.x0.len())
        .zip(idx)
        .map(|(i, t)| Move {
            z0: p.z0[i] as f64,
            r0: p.x0[i] as f64 / k,
            z1: p.z1[i] as f64,
            r1: p.x1[i] as f64 / k,
            rapid: p.kind[i] == MOVE_RAPID,
            tool: t,
            line: p.line[i] as f64,
            pitch: pitch.get(p.line[i] as usize).copied().unwrap_or(0.0),
        })
        .collect();
    (moves, tools)
}

/// Netz aus lathesim/lathemesh (je Ecke 8 Zahlen) als Dreiecke
fn tris(data: &[f32], index: &[u32]) -> Vec<T> {
    let p = |i: u32| -> V {
        let k = i as usize * 8;
        match data.get(k..k + 3) {
            Some(q) => [q[0] as f64, q[1] as f64, q[2] as f64],
            None => [0.0; 3],
        }
    };
    index.chunks_exact(3).map(|c| [p(c[0]), p(c[1]), p(c[2])]).collect()
}
fn part(name: &str, spec: Value) -> Vec<Vec<T>> {
    lathemesh::part(name, &spec.to_string()).map(|l| l.iter().map(|t| tris(&t.data, &t.index)).collect()).unwrap_or_default()
}

/// Sitzung der Simulation: lathesim::Replay hält Bezüge auf Fahrten und Werkzeuge, die hier im Kasten liegen
struct Sess {
    data: *mut (Vec<Move>, Vec<Tool>),
    replay: Option<Replay<'static>>,
}
impl Sess {
    fn new(moves: Vec<Move>, tools: Vec<Tool>, stock: Stock) -> Sess {
        let data = Box::into_raw(Box::new((moves, tools)));
        // SAFETY: `data` lebt, bis Drop die Wiederholung zuerst und dann den Kasten freigibt; niemand sonst hält ihn
        let d: &'static (Vec<Move>, Vec<Tool>) = unsafe { &*data };
        Sess { data, replay: Some(Replay::new(&d.0, &d.1, stock)) }
    }
}
impl Drop for Sess {
    fn drop(&mut self) {
        self.replay = None;
        // SAFETY: aus Box::into_raw in new(), nur hier freigegeben (nach der Wiederholung, die darauf zeigte)
        unsafe { drop(Box::from_raw(self.data)) };
    }
}

/// Die Ansicht: Szene, Sitzung, fertige Netze und Kamera
#[derive(Default)]
pub struct LatheView {
    scene: Option<Scene>,
    sess: Option<Sess>,
    /// Schnitt: ein Viertel fehlt (sim.latheCut)
    pub cut: bool,
    pub show_paths: bool,
    view: MeshView,
    chuck: Vec<T>,
    jaws: Vec<T>,
    tail: Vec<T>,
    feed: Vec<(V, V)>,
    rapid: Vec<(V, V)>,
    /// Netze des Drehteils zum Stand (Bewegung, Anteil, Schnitt)
    part: Option<((i64, u64, bool), [Vec<T>; 3])>,
    /// Meißel zum Werkzeug: Platte, Halter
    tool: Option<(i64, [Vec<T>; 2])>,
    angle: f64,
    last: Option<Instant>,
    i: i64,
    frac: f64,
    /// Eilfahrten ins Material (Zeilen)
    pub warnings: Vec<f64>,
}

impl LatheView {
    pub fn new() -> Self {
        LatheView { show_paths: true, i: -1, ..Default::default() }
    }

    /// setScene: Szene übernehmen; `keep` = Kamera behalten
    pub fn set_scene(&mut self, sc: Option<Scene>, keep: bool) {
        self.sess = None;
        self.part = None;
        self.tool = None;
        self.warnings.clear();
        self.scene = None;
        let Some(sc) = sc else { return };
        // Werkzeuge im Format von lathe.rs (latheToolForRust); lehnt Rust eins ab, gibt es keinen Abtrag
        let tools: Option<Vec<Tool>> = sc.tools.iter().map(|t| serde_json::from_value(latheset::tool(t)).ok()).collect();
        if let Some(tools) = tools {
            let ss = Sess::new(sc.moves.clone(), tools, sc.stock);
            self.warnings = ss.replay.as_ref().map(|r| r.warnings.clone()).unwrap_or_default();
            self.sess = Some(ss);
        }
        let ch = part("chuck", json!({ "front": -sc.stock.stick_out, "R": sc.stock.r }));
        let mut it = ch.into_iter();
        self.chuck = it.next().unwrap_or_default();
        self.jaws = it.next().unwrap_or_default();
        self.tail = match sc.tail {
            Some((z, d)) => part("tail", json!({ "front": z, "dia": d })).into_iter().next().unwrap_or_default(),
            None => vec![],
        };
        let (f, r) = lathesim::path_lines(&sc.moves, sc.side);
        let pairs = |a: &[f64]| a.chunks_exact(6).map(|c| ([c[0], c[1], c[2]], [c[3], c[4], c[5]])).collect::<Vec<_>>();
        self.feed = pairs(&f);
        self.rapid = pairs(&r);
        self.scene = Some(sc);
        if !keep {
            self.view = MeshView::default();
        }
    }

    /// setProgress: Stand nach Bewegung i (Anteil frac); i < 0 = alles fertig, ohne Meißel
    pub fn set_progress(&mut self, i: i64, frac: f64) {
        self.i = i;
        self.frac = frac;
    }

    /// Futter drehen (nur Anzeige, höchstens 1 Umdrehung je Sekunde) – jedes Bild rufen
    pub fn turn(&mut self, running: bool) {
        let now = Instant::now();
        if running {
            if let Some(l) = self.last {
                let dir = self.scene.as_ref().map_or(1.0, |s| s.dir);
                self.angle += dir * now.duration_since(l).as_secs_f64().min(0.1) * 2.0 * std::f64::consts::PI;
            }
            self.last = Some(now);
        } else {
            self.last = None;
        }
    }

    fn frame(&mut self) {
        let Some(sc) = &self.scene else { return };
        let target = if self.i < 0 { sc.moves.len() as i64 } else { self.i };
        let frac = if self.i < 0 { 0.0 } else { self.frac };
        let key = (target, frac.to_bits(), self.cut);
        if self.part.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let Some(r) = self.sess.as_mut().and_then(|s| s.replay.as_mut()) else { return };
        r.set_target(target, frac);
        let (a, b, c) = lathesim::part_meshes(&r.s, &r.bore, &r.g, sc.stock.r, self.cut, 72.0);
        self.part = Some((key, [tris(&a.0, &a.1), tris(&b.0, &b.1), tris(&c.0, &c.1)]));
    }

    /// zeichnen (Fläche `size`)
    pub fn ui(&mut self, ui: &mut egui::Ui, size: Vec2) {
        self.frame();
        let Some(sc) = &self.scene else {
            ui.allocate_exact_size(size, egui::Sense::hover());
            return;
        };
        // Meißel der aktuellen Fahrt, an ihrer Stelle
        let m = (self.i >= 0).then(|| sc.moves.get((self.i as usize).min(sc.moves.len().saturating_sub(1)))).flatten();
        let t = m.map_or(-1, |m| m.tool);
        if self.tool.as_ref().is_none_or(|(k, _)| *k != t) {
            let q = sc.tools.get(t.max(0) as usize).filter(|_| t >= 0).map(|tool| {
                let spec = json!({ "tool": { "type": tool["type"], "hand": tool["hand"], "nose": tool["nose"], "kappa": tool["kappa"], "eps": tool["eps"], "width": tool["width"], "dia": tool["dia"], "reach": tool["reach"] }, "side": sc.side });
                let mut l = part("tool", spec).into_iter();
                [l.next().unwrap_or_default(), l.next().unwrap_or_default()]
            });
            self.tool = Some((t, q.unwrap_or_default()));
        }
        let off: V = match m {
            Some(m) if t >= 0 => [m.z0 + (m.z1 - m.z0) * self.frac, sc.side * (m.r0 + (m.r1 - m.r0) * self.frac), 0.0],
            _ => [1e7, 0.0, 0.0],
        };
        let shift = |l: &[T]| -> Vec<T> { l.iter().map(|tr| tr.map(|p| [p[0] + off[0], p[1] + off[1], p[2] + off[2]])).collect() };
        let (ca, sa) = (self.angle.cos(), self.angle.sin());
        let jaws: Vec<T> = self.jaws.iter().map(|tr| tr.map(|p| [p[0], p[1] * ca - p[2] * sa, p[1] * sa + p[2] * ca])).collect();
        let tool = self.tool.as_ref().map(|(_, q)| [shift(&q[0]), shift(&q[1])]).unwrap_or_default();
        let shade = |f: f32| [sc.color[0] * f, sc.color[1] * f, sc.color[2] * f];
        let empty: [Vec<T>; 3] = Default::default();
        let p = self.part.as_ref().map(|(_, p)| p).unwrap_or(&empty);
        let items = [
            Item { tris: &p[0], color: shade(0.62), look: sc.look },
            Item { tris: &p[1], color: sc.color, look: sc.look },
            Item { tris: &p[2], color: [0.86, 0.42, 0.3], look: None },
            Item { tris: &self.chuck, color: [0.34, 0.35, 0.4], look: None },
            Item { tris: &jaws, color: [0.5, 0.51, 0.56], look: None },
            Item { tris: &tool[0], color: [1.0, 0.82, 0.24], look: None },
            Item { tris: &tool[1], color: [0.22, 0.24, 0.3], look: None },
            Item { tris: &self.tail, color: [0.55, 0.57, 0.62], look: None },
        ];
        let col = |c: [f32; 3]| Color32::from_rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8);
        let mut lines: Vec<(V, V, Color32)> = vec![];
        if self.show_paths {
            lines.extend(self.feed.iter().map(|(a, b)| (*a, *b, col([0.21, 0.7, 1.0]))));
            lines.extend(self.rapid.iter().map(|(a, b)| (*a, *b, col([0.75, 0.47, 0.16]))));
        }
        self.view.ui(ui, size, &items, &lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Value {
        let mut s = latheset::clean(&Value::Null);
        s["job"]["tailOn"] = json!(true);
        s
    }

    #[test]
    fn scene_moves_and_meshes_like_the_app() {
        let set = settings();
        let sc = Scene::new(&set, vec![], vec![]);
        assert_eq!(sc.stock.r, n(&set["job"], "stockD") / 2.0);
        assert_eq!(sc.side, if s(&set, "post") == "rear" { 1.0 } else { -1.0 });
        assert!(sc.tail.is_some());
        // Fahrten aus dem Plan: Anfang jeder Bearbeitung = sichere Stelle, Werkzeug je Bearbeitung einmal in der Liste
        let plan = json!({ "runs": [
            { "tool": 2, "moves": [{ "z": 0.0, "r": 5.0, "rapid": true }, { "z": -3.0, "r": 5.0, "rapid": false }] },
            { "tool": 0, "moves": [{ "z": 1.0, "r": 2.0, "rapid": false }] },
            { "tool": 2, "moves": [{ "z": 1.0, "r": 4.0, "rapid": false }] },
        ] });
        let tools = vec![json!({ "id": "a" }), json!({ "id": "b" }), json!({ "id": "c" })];
        let (m, t) = plan_moves(&plan, &set, &tools);
        assert_eq!(m.len(), 4);
        assert_eq!(m.iter().map(|x| x.tool).collect::<Vec<_>>(), vec![0, 0, 1, 0]);
        assert_eq!(t, vec![json!({ "id": "c" }), json!({ "id": "a" })]);
        let j = &set["job"];
        assert_eq!((m[0].z0, m[0].r0), (n(j, "faceAllow") + n(j, "safeZ"), n(j, "stockD") / 2.0 + n(j, "safeX")));
        // x-Faktor: Durchmesser = 2, Vorzeichen aus xSign
        let mut s2 = set.clone();
        s2["out"]["xMode"] = json!("dia");
        s2["out"]["xSign"] = json!(-1);
        assert_eq!(x_factor(&s2), -2.0);
    }

    #[test]
    fn lathe_view_cuts_material_with_a_real_tool() {
        let set = settings();
        let tools = latheset::clean_tools(&Value::Null);
        let turn = tools.iter().find(|t| t["type"] == "turn").cloned().expect("a turning tool");
        let r = n(&set["job"], "stockD") / 2.0;
        let moves = vec![
            Move { z0: 2.0, r0: r + 2.0, z1: 2.0, r1: r - 2.0, rapid: true, tool: 0, line: 1.0, pitch: 0.0 },
            Move { z0: 2.0, r0: r - 2.0, z1: -20.0, r1: r - 2.0, rapid: false, tool: 0, line: 2.0, pitch: 0.0 },
            Move { z0: -20.0, r0: r - 2.0, z1: -20.0, r1: r + 2.0, rapid: false, tool: 0, line: 3.0, pitch: 0.0 },
            Move { z0: -20.0, r0: r + 2.0, z1: 2.0, r1: r + 2.0, rapid: true, tool: 0, line: 4.0, pitch: 0.0 },
        ];
        let mut v = LatheView::new();
        v.set_scene(Some(Scene::new(&set, moves, vec![turn])), false);
        assert!(v.scene.is_some() && v.sess.is_some(), "Rust takes the tool");
        assert!(!v.chuck.is_empty() && !v.jaws.is_empty() && !v.tail.is_empty());
        assert!(!v.feed.is_empty() && !v.rapid.is_empty());
        v.set_progress(-1, 0.0);
        v.frame();
        let done = v.part.as_ref().unwrap().1[1].len();
        assert!(done > 0, "turned surface after the cut");
        // am Anfang ist weniger bearbeitet (nur die Stirnseite des Rohteils zählt schon dazu)
        v.set_progress(0, 0.0);
        v.frame();
        assert!(v.part.as_ref().unwrap().1[1].len() < done);
        // aufgeschnitten: Schnittflächen
        v.cut = true;
        v.set_progress(-1, 0.0);
        v.frame();
        assert!(!v.part.as_ref().unwrap().1[2].is_empty());
    }
}
