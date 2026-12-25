//! 3D-ANSICHT IM PROBESTÜCK – „So sieht das Ergebnis aus“ wie das Fenster der App (Ablauf src-ui/v3dh.rs, Fenster
//! src-ui/view3d.rs, Szenen src/view3d/scenes.ts, früher src/ui/view3dDialog.ts):
//! - Teile: alles, was durchgeschnitten wird, als Körper mit der Materialdicke (partsmesh.rs der App), auf Wunsch mit
//!   Restplatte und herausgehobenen Teilen,
//! - auf dem runden Teil (Drehachse): die Zeichnung um den Zylinder gewickelt (partsmesh.rs cylinder),
//! - Fräsergebnis: Materialabtrag aus dem echten G-Code (ohne Drehachse) mit der Form der Fräser je Abschnitt
//!   (carvesim.rs, im eigenen Faden) als Körper (carvescene.rs) – flach oder um das runde Teil gewickelt.
//! Welche Ansichten es gibt, gemerkte Einstellungen (cnc_craft_view3d, hier in der Datei des Probestücks), Dicke und die
//! Info-Zeilen wie v3dh.rs. Geöffnet über den Befehl „view3d“ und den Knopf „3D-Vorschau“ der Drehachse (rpjob.rs).
//!
//! Anders als in der App: gezeichnet mit dem kleinen 3D-Betrachter (meshview.rs, auf der Grafikkarte mit dem Aussehen des
//! Materials wie look.ts, sonst Farben) statt WebGL, die Gravur als Linien auf der Oberfläche statt als Bild; Gewindegänge (threadMesh.ts) wie die App; das
//! Fräsergebnis rechnet mit höchstens MAX_CELLS Zellen (App 5 Mio.), damit der Betrachter flüssig bleibt. Nur Anzeige.
use crate::carvescene::{self, Carve};
use crate::carvesim::{self, CarveResult};
use crate::jsmath::{js_num, to_fixed};
use crate::matlook::{self, Look};
use crate::meshview::{Item, MeshView, T, V};
use crate::project::MM_TO_PX;
use crate::settings::Settings;
use crate::shapes::{group_bounds, shape_to_paths};
use crate::{partsmesh, theme, App};
use eframe::egui::{self, vec2, Color32, RichText};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;

pub const KEY: &str = "cnc_craft_view3d";
/// höchstens so viele Zellen im Fräsergebnis (App: MAX_CELLS 5 000 000 in carveSim.ts)
const MAX_CELLS: f64 = 1_200_000.0;

pub type Rgb = [f32; 3];

fn mode_label(md: &str) -> &'static str {
    match md {
        "parts" => "v3d.modeParts",
        "cylinder" => "v3d.modeCyl",
        "cylCarve" => "v3d.modeCylCarve",
        _ => "v3d.modeCarve",
    }
}

fn num(v: Option<&Value>) -> f64 {
    crate::jobtext::js_number(v)
}

/// `Math.max(0, ...list.map(s => Math.abs(Number(s.millingDepth) || 0)))`
pub fn deepest<'a>(list: impl Iterator<Item = &'a Value>) -> f64 {
    list.fold(0.0, |m, s| {
        let n = num(s.get("millingDepth"));
        m.max(if n.is_nan() { 0.0 } else { n.abs() })
    })
}

/// Fräsergebnis: Materialdicke = Tiefe der Durchschnitte (außen/innen), sonst tiefste Stelle + 5 mm (auto_carve_t)
pub fn auto_carve_t(shapes: &[Value]) -> f64 {
    let through = deepest(shapes.iter().filter(|s| matches!(s.get("millingMode").and_then(Value::as_str), Some("outside") | Some("inside"))));
    let v = if through > 0.0 { through } else { 3f64.max(deepest(shapes.iter()) + 5.0) };
    to_fixed(v, 2).parse().unwrap_or(v)
}

/// Welche Ansichten es gibt und welche zuerst (setup in v3dh.rs). rot_on = Drehachse an (nicht Plasma/Drehbank)
pub fn modes_for(mill: bool, can_cyl: bool, want: &str) -> (Vec<&'static str>, &'static str) {
    let modes: Vec<&'static str> = match (mill, can_cyl) {
        (true, true) => vec!["cylCarve", "cylinder", "carve"],
        (true, false) => vec!["carve", "parts"],
        (false, true) => vec!["parts", "cylinder"],
        (false, false) => vec!["parts"],
    };
    let mode = if want == "auto" {
        if can_cyl {
            modes.iter().find(|m| **m != "parts").copied().unwrap_or(modes[0])
        } else {
            modes[0]
        }
    } else if want == "cylinder" && mill && can_cyl {
        "cylCarve"
    } else {
        modes.iter().find(|m| **m == want).copied().unwrap_or(modes[0])
    };
    (modes, mode)
}

/// Material der Anzeige (mattable.rs): Grund, Brandspur, Kern (fehlt = Grund), Art
#[derive(Clone)]
pub(crate) struct Mat {
    pub(crate) base: [f64; 3],
    burn: [f64; 3],
    pub(crate) core: [f64; 3],
    kind: String,
}
pub(crate) fn mat_of(id: &str) -> Mat {
    let t = crate::mattable::table();
    let list = t.as_array().cloned().unwrap_or_default();
    let m = list.iter().find(|m| m["id"] == id).or(list.first()).cloned().unwrap_or(Value::Null);
    let c = |k: &str| -> Option<[f64; 3]> {
        let a = m.get(k)?.as_array()?;
        Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
    };
    let base = c("base").unwrap_or([200.0; 3]);
    Mat { base, burn: c("burn").unwrap_or([60.0; 3]), core: c("core").unwrap_or(base), kind: m["kind"].as_str().unwrap_or("").into() }
}
fn col(c: [f64; 3], k: f64) -> Rgb {
    [(c[0] / 255.0 * k) as f32, (c[1] / 255.0 * k) as f32, (c[2] / 255.0 * k) as f32]
}
fn is_woody(m: &Mat) -> bool {
    ["wood", "plywood", "mdf", "cork", "card", "leather"].contains(&m.kind.as_str())
}

/// Dreiecks-Liste (je Ecke x, y, z) → Dreiecke, verschoben um `off`
fn tri_list(a: &[f32], off: V) -> Vec<T> {
    a.chunks_exact(9)
        .map(|c| [0, 1, 2].map(|k| [c[k * 3] as f64 + off[0], c[k * 3 + 1] as f64 + off[1], c[k * 3 + 2] as f64 + off[2]]))
        .collect()
}
/// Netz mit Eckpunkten (je 8 Zahlen) und Nummern → Dreiecke
fn tri_indexed(data: &[f32], index: &[u32]) -> Vec<T> {
    let p = |i: u32| -> V {
        let k = i as usize * 8;
        data.get(k..k + 3).map_or([0.0; 3], |q| [q[0] as f64, q[1] as f64, q[2] as f64])
    };
    index.chunks_exact(3).map(|c| [p(c[0]), p(c[1]), p(c[2])]).collect()
}

/// Was der Aufbau braucht (aus Projekt und Einstellungen, beim Öffnen gelesen)
pub struct Input {
    pub shapes: Vec<Value>,
    pub laser: bool,
    pub plasma: bool,
    /// Laser-Ebenen und die aktive (layerForShape)
    pub layers: Vec<Value>,
    pub layer: Option<usize>,
    /// Drehachse: rund? Durchmesser, entlang x/y
    pub diameter: f64,
    pub along_y: bool,
}

impl Input {
    /// Wird diese Form durchgeschnitten? (isCut in scenes.ts: Laser ab 70 % Leistung und nicht Füllen)
    fn is_cut(&self, s: &Value) -> bool {
        if s.get("type").and_then(Value::as_str) == Some("image") {
            return false;
        }
        if self.plasma {
            return true;
        }
        if self.laser {
            let own = s.get("laserLayerId").filter(|v| crate::shapes::truthy(Some(v))).and_then(|id| self.layers.iter().find(|l| l.get("id") == Some(id)));
            let l = own.or_else(|| self.layer.and_then(|i| self.layers.get(i))).or(self.layers.first());
            return l.is_some_and(|l| l.get("mode").and_then(Value::as_str) != Some("fill") && num(l.get("power")) >= 70.0);
        }
        matches!(s.get("millingMode").and_then(Value::as_str), Some("outside") | Some("inside"))
    }
}

/// Ergebnis eines Aufbaus: Netze mit Farbe, Linien (Gravur) und die Info-Zeile
#[derive(Default)]
pub struct Built {
    pub meshes: Vec<(Vec<T>, Rgb)>,
    /// Aussehen je Netz (gleiche Reihenfolge wie `meshes`; fehlt = nur Farbe) wie MeshLook der App (look.ts)
    pub looks: Vec<Option<Look>>,
    pub lines: Vec<(V, V, Color32)>,
    pub info: String,
}

impl Built {
    /// Netz mit Farbe und Aussehen anhängen
    pub fn add(&mut self, tris: Vec<T>, color: Rgb, look: Option<Look>) {
        self.looks.resize(self.meshes.len(), None);
        self.meshes.push((tris, color));
        self.looks.push(look);
    }

    /// für den Betrachter
    pub fn items(&self) -> Vec<Item<'_>> {
        self.meshes.iter().enumerate().map(|(k, (t, c))| Item { tris: t, color: *c, look: self.looks.get(k).copied().flatten() }).collect()
    }
}

fn rgb32(c: Rgb) -> Color32 {
    Color32::from_rgb((c[0].clamp(0.0, 1.0) * 255.0) as u8, (c[1].clamp(0.0, 1.0) * 255.0) as u8, (c[2].clamp(0.0, 1.0) * 255.0) as u8)
}

/// Teile (und Restplatte) als Körper (partsScene). Antwort: Netze und Anzahl Teile
pub fn parts_scene(inp: &Input, mat_id: &str, thickness: f64, sheet: bool, lift: f64) -> Option<(Built, usize)> {
    let gb = group_bounds(&inp.shapes)?;
    let mm = |v: f64| v / MM_TO_PX;
    let margin = 8.0;
    let b = partsmesh::Rect { x0: mm(gb.min_x) - margin, y0: mm(gb.min_y) - margin, x1: mm(gb.max_x) + margin, y1: mm(gb.max_y) + margin };
    let mut rings: Vec<partsmesh::Ring> = vec![];
    let mut engr: Vec<Vec<[f64; 2]>> = vec![];
    for s in &inp.shapes {
        let cut = inp.is_cut(s);
        for p in shape_to_paths(s) {
            let pts: Vec<[f64; 2]> = p.pts.iter().map(|q| [mm(q.x), mm(q.y)]).collect();
            if cut {
                if p.closed && pts.len() >= 3 {
                    rings.push(pts);
                }
            } else if pts.len() >= 2 {
                let mut l = pts;
                if p.closed {
                    l.push(l[0]);
                }
                engr.push(l);
            }
        }
    }
    let m = mat_of(mat_id);
    let t = thickness.max(0.2);
    let laser_burn = inp.laser && is_woody(&m);
    let edge = if laser_burn { col(m.burn, 0.85) } else { col(m.core, 0.78) };
    let (top, bottom) = (col(m.base, 0.9), col(m.base, 0.8));
    let (n, bodies) = partsmesh::parts(rings, b, thickness, sheet).ok()?;
    let mut out = Built::default();
    for (k, body) in bodies.iter().enumerate() {
        let off = [0.0, 0.0, if k == 0 && n > 0 && sheet { lift } else { 0.0 }];
        let side = if n == 0 { col(m.core, 0.78) } else { edge };
        // Aussehen wie bodyShell in scenes.ts: Deckel nach Höhe, Boden = Oberfläche, Seite = Schnittfläche
        // (Laser-Brandkante bleibt Farbe wie sideLook = false)
        let zt = t + off[2];
        out.add(tri_list(&body.top, off), top, matlook::look(mat_id, 0, zt, zt, 0.0, 0.0));
        out.add(tri_list(&body.bottom, off), bottom, matlook::look(mat_id, 2, 0.0, 1.0, 0.0, 0.0));
        let side_look = if laser_burn && n > 0 { None } else { matlook::look(mat_id, 1, zt, 1.0, 0.0, 0.0) };
        out.add(tri_list(&body.side, off), side, side_look);
    }
    // Gravur: Linien knapp über der Oberfläche (in der App ein Bild auf dem Deckel)
    let burn = rgb32(col(m.burn, 1.0));
    let z = t + 0.02 + if n > 0 && sheet { lift } else { 0.0 };
    for l in engr {
        for w in l.windows(2) {
            out.lines.push(([w[0][0], w[0][1], z], [w[1][0], w[1][1], z], burn));
        }
    }
    Some((out, n))
}

/// Rundes Teil mit der Zeichnung (cylinderScene): Achse entlang x, die Mitte der Zeichnung zeigt nach vorn (−y)
pub fn cylinder_scene(inp: &Input, mat_id: &str) -> Built {
    let m = mat_of(mat_id);
    let circ = PI * inp.diameter;
    let r = inp.diameter / 2.0;
    let b = group_bounds(&inp.shapes);
    let mm = |v: f64| v / MM_TO_PX;
    let margin = 15.0;
    let ay = inp.along_y;
    let (x0, x1) = match &b {
        Some(b) => if ay { (mm(b.min_y) - margin, mm(b.max_y) + margin) } else { (mm(b.min_x) - margin, mm(b.max_x) + margin) },
        None => (0.0, 100.0),
    };
    let len = 40f64.max(x1 - x0);
    let yc = match &b {
        Some(b) if ay => circ - mm(b.min_x + b.max_x) / 2.0,
        Some(b) => mm(b.min_y + b.max_y) / 2.0,
        None => circ / 2.0,
    };
    let shift = yc / circ * PI * 2.0;
    let [pos, _, _, caps] = partsmesh::cylinder(len, r, shift);
    let mut out = Built::default();
    out.add(tri_list(&pos, [0.0; 3]), col(m.base, 0.9), matlook::look(mat_id, 2, 0.0, 1.0, 0.0, r));
    out.add(tri_list(&caps, [0.0; 3]), col(m.core, 0.88), matlook::look(mat_id, 1, 0.0, 1.0, 0.0, 0.0));
    // Zeichnung als Linien auf dem Mantel (in der App ein Bild): entlang = x − x0, rundherum = Winkel 2π·y/Umfang
    let burn = rgb32(col(m.burn, 1.0));
    let rr = r * 1.004;
    let at = |x: f64, y: f64| -> V {
        let (along, around) = if ay { (y - x0, circ - x) } else { (x - x0, y) };
        let th = around / circ * PI * 2.0 - shift;
        [along, -rr * th.cos(), rr * th.sin()]
    };
    for s in &inp.shapes {
        for p in shape_to_paths(s) {
            let mut pts: Vec<(f64, f64)> = p.pts.iter().map(|q| (mm(q.x), mm(q.y))).collect();
            if p.closed && pts.len() > 2 {
                pts.push(pts[0]);
            }
            for w in pts.windows(2) {
                // lange Stücke unterteilen, damit sie der Rundung folgen
                let steps = ((w[1].0 - w[0].0).hypot(w[1].1 - w[0].1) / 2.0).ceil().clamp(1.0, 200.0) as usize;
                for k in 0..steps {
                    let f = |k: usize| {
                        let t = k as f64 / steps as f64;
                        at(w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t)
                    };
                    out.lines.push((f(k), f(k + 1), burn));
                }
            }
        }
    }
    out.info = String::new();
    out
}

/// Fräsergebnis als Körper (carveScene / cylinderCarveScene); `d` = Durchmesser beim runden Teil, sonst Dicke `t`
pub fn carve_scene(r: &CarveResult, mat_id: &str, t: f64, round: Option<(f64, bool)>) -> Built {
    let m = mat_of(mat_id);
    let mut out = Built::default();
    match round {
        Some((d, along_y)) => {
            let circ = PI * d;
            let (h, nx, ny, x0, y0) = if along_y {
                (partsmesh::turn_grid(&r.h, r.nx, r.ny), r.ny, r.nx, r.y0, circ - (r.x0 + r.nx as f64 * r.cell))
            } else {
                (r.h.clone(), r.nx, r.ny, r.x0, r.y0)
            };
            let c = Carve { h: &h, nx, ny, x0, y0, cell: r.cell };
            let sc = carvescene::cylinder(&c, d);
            let rr = d / 2.0;
            out.add(tri_indexed(&sc.surf.data, &sc.surf.index), col(m.base, 0.9), matlook::look(mat_id, 0, 0.0, rr, rr, rr));
            out.add(tri_list(&sc.a, [0.0; 3]), col(m.core, 0.88), matlook::look(mat_id, 1, 0.0, 1.0, 0.0, 0.0));
        }
        None => {
            let c = Carve { h: &r.h, nx: r.nx, ny: r.ny, x0: r.x0, y0: r.y0, cell: r.cell };
            let sc = carvescene::flat(&c, t);
            out.add(tri_indexed(&sc.surf.data, &sc.surf.index), col(m.base, 0.9), matlook::look(mat_id, 0, t, t, 0.0, 0.0));
            out.add(tri_list(&sc.a, [0.0; 3]), col(m.base, 0.75), matlook::look(mat_id, 2, 0.0, 1.0, 0.0, 0.0));
            out.add(tri_list(&sc.b, [0.0; 3]), col(m.core, 0.8), matlook::look(mat_id, 1, t, 1.0, 0.0, 0.0));
        }
    }
    out
}

/// Info unter dem Fräsergebnis (carve_info)
pub fn carve_info(r: &CarveResult, tx: &crate::texts::Texts) -> String {
    tx.tv("v3d.carveInfo", &[("d", to_fixed(-r.min_z, 2)), ("c", to_fixed(r.cell, 2))])
}

/// Rechnung im eigenen Faden: Fortschritt (0…1) und am Ende das Ergebnis
enum Msg {
    P(f64),
    Done(Option<CarveResult>),
}
struct Running {
    rx: mpsc::Receiver<Msg>,
    stop: Arc<AtomicBool>,
    key: String,
}

pub struct V3d {
    inp: Input,
    o: Value,
    modes: Vec<&'static str>,
    mode: String,
    flat_note: String,
    built: Built,
    view: MeshView,
    thick: String,
    /// eine neue Rechnung nötig (Kamera behalten?)
    want: Option<bool>,
    running: Option<Running>,
    cache: Option<(String, Arc<CarveResult>)>,
    /// G-Code fürs Fräsergebnis (Text, Fräser je Abschnitt) – beim Öffnen gemacht
    gcode: Option<Result<(String, Vec<Option<carvesim::Tool>>), String>>,
    /// gefräste Gewinde aus demselben G-Code (lastThreads): Gewindegänge als eigenes Netz (threadMesh.ts)
    threads: Vec<partsmesh::Thread>,
    last: Option<Instant>,
}

/// Gewinde des G-Codes für die Flanken (thread_meshes in src-wasm/lib.rs)
pub fn thread_list(list: &[crate::millgcode::ThreadInfo]) -> Vec<partsmesh::Thread> {
    list.iter().map(|t| partsmesh::Thread { cx: t.cx, cy: t.cy, p: t.p, length: t.length, major_d: t.major_d, minor_d: t.minor_d, internal: t.internal, left: t.left }).collect()
}

/// Gewindeflanken und Ringe oben/unten als Netze in der Farbe base × 0,8 (threadMeshes, Aufruf in v3dh.rs)
pub fn thread_meshes(threads: &[partsmesh::Thread], top: f64, base: [f64; 3]) -> Vec<(Vec<T>, Rgb)> {
    let c = col(base, 0.8);
    partsmesh::threads(threads, top).into_iter().flat_map(|(wall, _, caps)| [(tri_list(&wall, [0.0; 3]), c), (tri_list(&caps, [0.0; 3]), c)]).collect()
}

thread_local! {
    static WIN: RefCell<Option<V3d>> = const { RefCell::new(None) };
}

impl V3d {
    fn ov(&self, k: &str) -> &Value {
        self.o.get(k).unwrap_or(&Value::Null)
    }
    fn carve_t(&self) -> f64 {
        let c = num(self.o.get("carveT"));
        if c > 0.0 {
            c
        } else {
            auto_carve_t(&self.inp.shapes)
        }
    }
    fn thick_text(&self) -> String {
        if self.mode == "carve" {
            js_num(self.carve_t())
        } else {
            crate::jobtext::js_string(self.ov("thickness"))
        }
    }
    fn save(&self) {
        let mut own = crate::natstore::Store::load();
        own.set(KEY, self.o.to_string());
        let _ = own.save();
    }
}

impl App {
    /// Fenster öffnen (openView3D): want = "auto" oder eine Ansicht ("cylinder" vom Knopf der Drehachse)
    pub(crate) fn v3d_open(&mut self, want: &str) {
        let st = Settings::load();
        let mode = self.project.bed_mode(self.project.active).to_string();
        let (laser, plasma, mill, lathe) = (mode == "laser", mode == "plasma", mode == "mill", mode == "lathe");
        let job = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None };
        let lib = job.libraries();
        // nur, was auch gemacht wird: keine Sperrzonen, ausgeblendeten Ebenen, andere Seite oder Laser-Ebenen ohne Haken
        let made = |s: &&Value| crate::drawlayers::made(s) && crate::laserstep::here(&self.project, s) && !crate::project::is_keep_out(s) && (!laser || lib.lasered(s));
        let shapes: Vec<Value> = self.project.shapes().iter().filter(made).cloned().collect();
        let mut o = json!({ "material": "birch", "thickness": if laser { 3 } else { 6 }, "sheet": false, "lift": 12, "spin": false, "carveT": 0 });
        if let Some(mv) = st.get("cnc_craft_material_view").filter(|m| !m.is_empty() && m != "off") {
            o["material"] = json!(mv);
        }
        if let Some(Value::Object(saved)) = st.get(KEY).and_then(|r| serde_json::from_str::<Value>(&r).ok()) {
            for (k, v) in saved {
                o[k.as_str()] = v;
            }
        }
        if !laser {
            let deep = deepest(shapes.iter());
            if deep > 0.0 {
                o["thickness"] = json!(deep);
            }
        }
        let rot = crate::rpjob::rotary_load(&st);
        let shape = rot["shape"].as_str().unwrap_or("round").to_string();
        let rot_on = rot["on"] == true && !plasma && !lathe;
        let can_cyl = rot_on && shape == "round";
        let flat_note = if rot_on && shape != "round" {
            format!(" {}", self.tx.tv("rot.previewFlat", &[("name", self.tx.t(&format!("rot.shape.{shape}")))]))
        } else {
            String::new()
        };
        let (modes, first) = modes_for(mill, can_cyl, want);
        // G-Code wie für die Maschine, ohne Drehachse (generateGcodeFull flat/preview), Fräser je Abschnitt
        let mut threads = vec![];
        let gcode = mill.then(|| match job.make_flat() {
            Ok(made) => match made.gcode {
                Some(g) => {
                    let tools = made
                        .section_tools
                        .iter()
                        .map(|t| t.as_ref().and_then(|(n, _)| lib.tools.get(*n as usize - 1)).and_then(|t| serde_json::from_value::<carvesim::Tool>(crate::gcode::js_roundtrip(t.clone())).ok()))
                        .collect();
                    threads = thread_list(&made.threads);
                    Ok((g, tools))
                }
                None => Err(made.none),
            },
            Err(e) => Err(e.what(&self.tx)),
        });
        let inp = Input {
            shapes,
            laser,
            plasma,
            layers: lib.layers,
            layer: lib.layer,
            diameter: num(rot.get("diameter")),
            along_y: rot["along"] == "y",
        };
        let mut w = V3d {
            inp,
            o,
            modes,
            mode: first.into(),
            flat_note,
            built: Built::default(),
            view: MeshView::default(),
            thick: String::new(),
            want: Some(false),
            running: None,
            cache: None,
            gcode,
            threads,
            last: None,
        };
        w.thick = w.thick_text();
        WIN.with(|c| *c.borrow_mut() = Some(w));
    }

    /// neu aufbauen (build in v3dh.rs); die Fräs-Rechnung läuft im eigenen Faden weiter
    fn v3d_build(&self, w: &mut V3d, keep: bool) {
        let tx = &self.tx;
        if let Some(r) = w.running.take() {
            r.stop.store(true, Ordering::Relaxed);
        }
        if !keep {
            w.view = MeshView::default();
        }
        w.built = Built::default();
        w.thick = w.thick_text();
        if w.inp.shapes.is_empty() {
            w.built.info = tx.t("v3d.empty");
            return;
        }
        let mat = crate::jobtext::js_string(w.ov("material"));
        match w.mode.as_str() {
            "cylinder" => {
                w.built = cylinder_scene(&w.inp, &mat);
                let d = w.inp.diameter;
                let s = tx.tv("rot.info", &[("c", to_fixed(PI * d, 1)), ("d", js_num(d))]);
                w.built.info = s.split(" – ").next().unwrap_or("").to_string();
            }
            "carve" | "cylCarve" => match w.gcode.clone() {
                Some(Ok((g, tools))) => {
                    let key = format!("{g}|{tools:?}");
                    if let Some((k, r)) = &w.cache {
                        if *k == key {
                            let r = r.clone();
                            self.v3d_carved(w, &r);
                            return;
                        }
                    }
                    w.built.info = tx.tv("v3d.carving", &[("p", "0".into())]);
                    let (txp, rx) = mpsc::channel();
                    let stop = Arc::new(AtomicBool::new(false));
                    let st2 = stop.clone();
                    let job = carvesim::Job { tools, max_cells: Some(MAX_CELLS) };
                    std::thread::spawn(move || {
                        let tx2 = txp.clone();
                        let r = carvesim::carve(&g, &job, &mut |f| {
                            let _ = tx2.send(Msg::P(f));
                            !st2.load(Ordering::Relaxed)
                        });
                        let _ = txp.send(Msg::Done(r));
                    });
                    w.running = Some(Running { rx, stop, key });
                }
                Some(Err(none)) => w.built.info = none,
                None => {}
            },
            _ => {
                let t = num(w.o.get("thickness"));
                let lift = num(w.o.get("lift"));
                let tt = crate::jobtext::js_string(w.ov("thickness"));
                match parts_scene(&w.inp, &mat, t, w.ov("sheet") == &Value::Bool(true), if lift.is_nan() { 0.0 } else { lift }) {
                    Some((b, n)) => {
                        w.built = b;
                        w.built.info = if n > 0 { tx.tv("v3d.parts", &[("n", n.to_string()), ("t", tt)]) } else { tx.tv("v3d.noCut", &[("t", tt)]) };
                    }
                    None => w.built.info = tx.tv("v3d.noCut", &[("t", tt)]),
                }
            }
        }
    }

    fn v3d_carved(&self, w: &mut V3d, r: &CarveResult) {
        let mat = crate::jobtext::js_string(w.ov("material"));
        if w.mode == "cylCarve" {
            w.built = carve_scene(r, &mat, 0.0, Some((w.inp.diameter, w.inp.along_y)));
            w.built.info = carve_info(r, &self.tx);
            return;
        }
        let t = w.carve_t();
        w.built = carve_scene(r, &mat, t, None);
        // Gewindegänge zeigt das Höhenraster nicht – als eigenes Netz dazu (threadMesh.ts)
        w.built.meshes.extend(thread_meshes(&w.threads, t, mat_of(&mat).base));
        let mut s = carve_info(r, &self.tx);
        if -r.min_z > t + 1e-3 {
            s += &format!(" · {}", self.tx.tv("v3d.carveThrough", &[("t", js_num(t))]));
        }
        w.built.info = s;
    }

    /// das Fenster (jedes Bild)
    pub(crate) fn v3d_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = WIN.with(|c| c.borrow_mut().take()) else { return };
        if let Some(keep) = w.want.take() {
            self.v3d_build(&mut w, keep);
        }
        // Fortschritt und Ergebnis der Fräs-Rechnung
        if let Some(run) = w.running.as_ref() {
            let mut done = None;
            while let Ok(m) = run.rx.try_recv() {
                match m {
                    Msg::P(f) => w.built.info = self.tx.tv("v3d.carving", &[("p", js_num((f * 100.0).round()))]),
                    Msg::Done(r) => done = Some(r),
                }
            }
            if let Some(r) = done {
                let run = w.running.take().unwrap();
                match r {
                    Some(r) => {
                        let r = Arc::new(r);
                        w.cache = Some((run.key, r.clone()));
                        self.v3d_carved(&mut w, &r);
                    }
                    None => {
                        w.built = Built::default();
                        w.built.info = self.tx.t("v3d.carveEmpty");
                    }
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let tx = &self.tx;
        let mut open = true;
        let mut rebuild: Option<bool> = None;
        let mut save = false;
        crate::theme::window(format!("🧊 {}", tx.t("v3d.title"))).id(egui::Id::unique("nat-view3d")).open(&mut open).default_width(1000.0).collapsible(false).show(ctx, |ui| {
            // Drehen (spin): langsam um die Hochachse
            let now = Instant::now();
            if w.ov("spin") == &Value::Bool(true) {
                if let Some(l) = w.last {
                    w.view.cam.yaw += (now.duration_since(l).as_secs_f32().min(0.1)) * 0.5;
                }
                w.last = Some(now);
                ui.ctx().request_repaint();
            } else {
                w.last = None;
            }
            let h = (crate::theme::room(ui.ctx()).height() - 260.0).clamp(220.0, 520.0);
            let size = vec2(ui.available_width().max(400.0), h);
            let items = w.built.items();
            w.view.ui(ui, size, &items, &w.built.lines);
            ui.horizontal_wrapped(|ui| {
                if w.modes.len() > 1 {
                    let cur = w.mode.clone();
                    crate::controls::combo("v3d-mode").selected_text(tx.t(mode_label(&cur))).show_ui(ui, |ui| {
                        for m in w.modes.clone() {
                            if ui.selectable_label(cur == m, tx.t(mode_label(m))).clicked() && cur != m {
                                w.mode = m.into();
                                rebuild = Some(false);
                            }
                        }
                    });
                }
                ui.label(tx.t("rot.material"));
                let cur = crate::jobtext::js_string(w.ov("material"));
                let table = crate::mattable::table();
                let list = table.as_array().cloned().unwrap_or_default();
                crate::controls::combo("v3d-mat").selected_text(tx.t(&format!("mat3d.{cur}"))).height(400.0).show_ui(ui, |ui| {
                    let mut group = String::new();
                    for m in &list {
                        let g = m["group"].as_str().unwrap_or("");
                        if g != group {
                            group = g.to_string();
                            ui.label(RichText::new(tx.t(&format!("mat3d.g.{g}"))).color(theme::MUTED).small());
                        }
                        let id = m["id"].as_str().unwrap_or("");
                        if ui.selectable_label(cur == id, tx.t(&format!("mat3d.{id}"))).clicked() && cur != id {
                            w.o["material"] = json!(id);
                            save = true;
                            rebuild = Some(true);
                        }
                    }
                });
                if w.mode != "cylinder" && w.mode != "cylCarve" {
                    ui.label(tx.t("v3d.thick"));
                    let r = ui.add(crate::theme::line(&mut w.thick).desired_width(60.0));
                    if r.lost_focus() {
                        let x = crate::jobtext::js_number(Some(&json!(w.thick.trim().replace(',', "."))));
                        if x > 0.0 {
                            let k = if w.mode == "carve" { "carveT" } else { "thickness" };
                            w.o[k] = json!(x);
                            save = true;
                            rebuild = Some(true);
                        } else {
                            w.thick = w.thick_text();
                        }
                    }
                }
                if w.mode == "parts" {
                    let mut sheet = w.ov("sheet") == &Value::Bool(true);
                    if crate::controls::check(ui, &mut sheet, tx.t("v3d.sheet")).changed() {
                        w.o["sheet"] = json!(sheet);
                        save = true;
                        rebuild = Some(true);
                    }
                    if sheet {
                        ui.label(tx.t("v3d.lift"));
                        let mut lift = num(w.o.get("lift"));
                        if lift.is_nan() {
                            lift = 0.0;
                        }
                        if ui.add(egui::Slider::new(&mut lift, 0.0..=60.0).step_by(1.0).show_value(false)).changed() {
                            w.o["lift"] = json!(lift);
                            save = true;
                            rebuild = Some(true);
                        }
                    }
                }
                let mut spin = w.ov("spin") == &Value::Bool(true);
                if crate::controls::check(ui, &mut spin, tx.t("rot.spin")).changed() {
                    w.o["spin"] = json!(spin);
                    save = true;
                }
                ui.label(RichText::new(&w.built.info).color(theme::MUTED));
            });
            let carving = w.mode == "carve" || w.mode == "cylCarve";
            let hint = format!("{}{}", tx.t(if carving { "v3d.hintCarve" } else { "v3d.hint" }), w.flat_note);
            ui.label(RichText::new(hint).color(theme::MUTED).small());
            if crate::pagelook::footer(ui, &tx.t("dlg.close"), "", false, |_| {}).0 {
                rebuild = None;
                open_close(&mut w);
            }
        });
        if save {
            w.save();
        }
        if let Some(k) = rebuild {
            w.want = Some(k);
        }
        let closed = !open || w.mode.is_empty();
        if closed {
            if let Some(r) = w.running.take() {
                r.stop.store(true, Ordering::Relaxed);
            }
        } else {
            WIN.with(|c| *c.borrow_mut() = Some(w));
        }
    }
}

/// „Schließen“: als leer markieren, das Fenster fällt beim nächsten Schritt weg
fn open_close(w: &mut V3d) {
    w.mode.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_like_v3dh() {
        assert_eq!(modes_for(true, true, "auto"), (vec!["cylCarve", "cylinder", "carve"], "cylCarve"));
        assert_eq!(modes_for(true, true, "cylinder"), (vec!["cylCarve", "cylinder", "carve"], "cylCarve"));
        assert_eq!(modes_for(false, true, "cylinder").1, "cylinder");
        assert_eq!(modes_for(false, true, "auto").1, "cylinder");
        assert_eq!(modes_for(true, false, "auto"), (vec!["carve", "parts"], "carve"));
        assert_eq!(modes_for(false, false, "cylinder"), (vec!["parts"], "parts"));
        let s = |m: &str, d: f64| json!({ "millingMode": m, "millingDepth": d });
        assert_eq!(auto_carve_t(&[s("outside", -6.0), s("pocket", -9.0)]), 6.0);
        assert_eq!(auto_carve_t(&[s("pocket", -1.234)]), 6.23);
        assert_eq!(auto_carve_t(&[]), 5.0);
    }

    fn rect(x: f64, y: f64, w: f64, h: f64, mode: &str) -> Value {
        let k = MM_TO_PX;
        json!({ "id": "r", "type": "rect", "x": x * k, "y": y * k, "w": w * k, "h": h * k, "rotation": 0, "millingMode": mode, "millingDepth": -6 })
    }
    fn input(shapes: Vec<Value>) -> Input {
        Input { shapes, laser: false, plasma: false, layers: vec![], layer: None, diameter: 40.0, along_y: false }
    }

    #[test]
    fn parts_cylinder_and_carve_scenes() {
        let inp = input(vec![rect(0.0, 0.0, 50.0, 30.0, "outside"), rect(10.0, 10.0, 5.0, 5.0, "pocket")]);
        let (b, n) = parts_scene(&inp, "birch", 6.0, true, 12.0).unwrap();
        assert_eq!(n, 1);
        assert_eq!(b.meshes.len(), 6, "part and remaining sheet: top, bottom, sides each");
        // das Teil ist um 12 mm angehoben, die Platte nicht
        assert!(b.meshes[0].0.iter().flatten().all(|p| (p[2] - 18.0).abs() < 1e-4));
        assert!(b.meshes[3].0.iter().flatten().all(|p| (p[2] - 6.0).abs() < 1e-4));
        assert!(!b.lines.is_empty(), "the pocket outline is drawn on the top");
        // nichts zum Durchschneiden: nur die Platte
        let (_, n) = parts_scene(&input(vec![rect(0.0, 0.0, 5.0, 5.0, "pocket")]), "oak", 3.0, false, 0.0).unwrap();
        assert_eq!(n, 0);
        // Zylinder: Mantel um die x-Achse mit Radius 20, Linien darauf
        let c = cylinder_scene(&inp, "birch");
        assert!(c.meshes[0].0.iter().flatten().all(|p| ((p[1] * p[1] + p[2] * p[2]).sqrt() - 20.0).abs() < 1e-3));
        assert!(c.lines.iter().all(|(a, _, _)| ((a[1] * a[1] + a[2] * a[2]).sqrt() - 20.08).abs() < 1e-3));
        // Fräsergebnis aus einem kleinen Programm (carvesim.rs der App)
        let g = "G21 G90\nG0 Z5\nG0 X0 Y0\nG1 Z-2 F100\nG1 X20 F500\nG0 Z5\n";
        let r = carvesim::carve(g, &carvesim::Job { tools: vec![], max_cells: Some(MAX_CELLS) }, &mut |_| true).unwrap();
        assert!((r.min_z + 2.0).abs() < 1e-6);
        let flat = carve_scene(&r, "birch", 6.0, None);
        assert_eq!(flat.meshes.len(), 3);
        assert!(flat.meshes.iter().all(|m| !m.0.is_empty()));
        let round = carve_scene(&r, "birch", 0.0, Some((40.0, true)));
        assert_eq!(round.meshes.len(), 2);
        assert!(!round.meshes[0].0.is_empty());
        let tx = crate::texts::Texts::new("en");
        assert!(carve_info(&r, &tx).contains("2.00"));
    }

    /// Gewindegänge wie threadMeshes: je Gewinde Flanken + Ringe aus partsmesh.rs (dieselbe Rechnung wie die App),
    /// Farbe base × 0,8; ungültige Gewinde fallen weg
    #[test]
    fn thread_meshes_like_the_app() {
        let info = crate::millgcode::ThreadInfo { cx: 10.0, cy: 20.0, d: 8.0, p: 1.25, internal: true, left: false, length: 6.0, major_d: 8.0, minor_d: 6.647 };
        let list = thread_list(&[info.clone(), crate::millgcode::ThreadInfo { p: 0.0, ..info }]);
        assert_eq!(list.len(), 2);
        let raw = partsmesh::threads(&list, 6.0);
        assert_eq!(raw.len(), 1, "the broken one is left out");
        let m = thread_meshes(&list, 6.0, [200.0, 100.0, 50.0]);
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].0.len() * 9, m[1].0.len() * 9), (raw[0].0.len(), raw[0].2.len()));
        assert_eq!(m[0].1, [(200.0 / 255.0 * 0.8) as f32, (100.0 / 255.0 * 0.8) as f32, (50.0 / 255.0 * 0.8) as f32]);
        // innen: alle Punkte zwischen Kern- und Nenn-Radius um die Achse, unter der Oberseite
        for tri in &m[0].0 {
            for q in tri {
                let r = ((q[0] - 10.0).powi(2) + (q[1] - 20.0).powi(2)).sqrt();
                assert!(r > 6.647 / 2.0 - 1e-3 && r < 4.0 + 1e-3 && q[2] <= 6.0 + 1e-6, "{q:?}");
            }
        }
    }
}
