//! KNOTEN-EDITOR im Probestück (Extras → Knoten-Editor) – wie src-ui/ngw.rs + ngview.rs + recipew.rs der App:
//! links die Knoten-Liste (Klick = hinter den gewählten Knoten hängen), in der Mitte die Fläche mit Knoten und Leitungen
//! (ziehen von Punkt zu Punkt gleicher Farbe, Knoten verschieben, Fläche verschieben, Mausrad = Zoom), rechts die
//! Einstellungen des gewählten Knotens mit großer Vorschau. „Aufs Bett“ legt die Formen der Ausgabe-Knoten in die Zeichnung
//! (wie place in ngview.rs). Gerechnet wird in ngcalc.rs. Nichts geht an die Maschine.
use crate::ngcalc::{self, EvalEnv, GNode, Graph, History, NodeDef, NodeResult, ParamDef};
use crate::shapes::{group_bounds, shape_to_paths};
use crate::texts::Texts;
use crate::theme::{MUTED, TEXT, WARNING};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, RichText, Sense, Stroke};
use serde_json::{json, Value};
use std::collections::HashMap;

const NODE_W: f32 = 180.0;
const HEAD_H: f32 = 24.0;
const ROW_H: f32 = 18.0;
const THUMB_H: f32 = 96.0;
const STAT_H: f32 = 18.0;
const NODE_STEP: f64 = 260.0;

fn port_color(kind: &str) -> Color32 {
    match kind {
        "shapes" => Color32::from_rgb(0x4d, 0xab, 0xf7),
        "image" => Color32::from_rgb(0xf5, 0x9f, 0x00),
        "number" => Color32::from_rgb(0x69, 0xdb, 0x7c),
        _ => MUTED,
    }
}
fn cat_color(cat: &str) -> Color32 {
    match cat {
        "source" => Color32::from_rgb(0x2b, 0x4a, 0x6b),
        "gen" => Color32::from_rgb(0x4a, 0x35, 0x6b),
        "shape" => Color32::from_rgb(0x2b, 0x5a, 0x4a),
        "image" => Color32::from_rgb(0x6b, 0x4a, 0x20),
        "number" => Color32::from_rgb(0x2b, 0x5a, 0x2b),
        _ => Color32::from_rgb(0x6b, 0x2b, 0x2b),
    }
}

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

/// loses Ende einer Leitung: vom Ausgang (`out`) oder von einem freien Eingang gezogen (Wire in ngw.rs)
#[derive(Clone)]
struct Wire {
    node: String,
    port: String,
    kind: String,
    out: bool,
}

enum Drag {
    None,
    Node { id: String, grab: egui::Vec2 },
    Wire(Wire),
    Pan,
}

/// Schnell-Liste auf der Fläche (Doppelklick/Rechtsklick ins Leere oder Leitung ins Leere gezogen; open_quick in ngw.rs)
struct Quick {
    /// Stelle auf dem Bildschirm und in der Welt
    at: Pos2,
    world: (f64, f64),
    wire: Option<Wire>,
    text: String,
    active: usize,
    focus: bool,
}

/// Suchwörter: alle müssen in Name + Beschreibung des Knotens stehen (matches in ngw.rs)
fn matches(tx: &Texts, d: &NodeDef, text: &str) -> bool {
    let st = format!("{} {}", tx.t(&format!("ng.n.{}", d.kind)), tx.t(&format!("ng.d.{}", d.kind))).to_lowercase();
    text.trim().to_lowercase().split_whitespace().all(|w| st.contains(w))
}

/// passt der Knoten an diese Leitung (fits in open_quick)
fn fits(d: &NodeDef, w: Option<&Wire>) -> bool {
    match w {
        None => true,
        Some(w) if w.out => d.all_inputs().iter().any(|p| p.1 == w.kind),
        Some(w) => d.outputs.iter().any(|p| p.kind == w.kind),
    }
}

/// Frage vor einer Änderung, die viel ersetzt
enum Ask {
    Clear,
    Load(Graph, String),
}

pub struct NgWin {
    pub g: Graph,
    hist: History,
    cache: HashMap<String, NodeResult>,
    pub res: HashMap<String, NodeResult>,
    dirty: bool,
    changed_at: f64,
    sel: Option<String>,
    pan: egui::Vec2,
    zoom: f32,
    drag: Drag,
    search: String,
    seed: u64,
    tpl_open: bool,
    tpl_name: String,
    own: Vec<(String, Graph)>,
    ask: Option<Ask>,
    fit_next: bool,
    saved: String,
    /// Mitte der sichtbaren Fläche (Welt), für neue Knoten
    center_world: (f64, f64),
    quick: Option<Quick>,
    /// Maus über dem Fenster: Tasten (Strg+Z/D/F …) gehören dem Knoten-Editor, nicht der Zeichnung
    pub hovered: bool,
    focus_search: bool,
}

pub enum Act {
    None,
    Close,
    Apply,
    Take(String),
    Log(String),
}

impl NgWin {
    pub fn new(g: Graph, own: Vec<(String, Graph)>, seed: u64) -> NgWin {
        let saved = serde_json::to_string(&g).unwrap_or_default();
        NgWin {
            g,
            hist: History::default(),
            cache: HashMap::new(),
            res: HashMap::new(),
            dirty: true,
            changed_at: 0.0,
            sel: None,
            pan: vec2(20.0, 20.0),
            zoom: 1.0,
            drag: Drag::None,
            search: String::new(),
            seed,
            tpl_open: false,
            tpl_name: String::new(),
            own,
            ask: None,
            fit_next: true,
            saved,
            center_world: (200.0, 100.0),
            quick: None,
            hovered: false,
            focus_search: false,
        }
    }

    pub fn seed(&mut self) -> &mut u64 {
        &mut self.seed
    }

    fn mark(&mut self, tag: &str) {
        self.hist.mark(&self.g, tag, now_ms());
    }
    fn changed(&mut self) {
        self.dirty = true;
        self.changed_at = now_ms();
    }
    /// Text des Graphen, wenn er sich seit dem letzten Merken geändert hat
    pub fn take_changed_text(&mut self) -> Option<String> {
        let s = serde_json::to_string(&self.g).ok()?;
        (s != self.saved).then(|| {
            self.saved = s.clone();
            s
        })
    }

    /// rechnen, wenn nötig (nach Änderungen kurz warten wie die App)
    pub fn evaluate(&mut self, env: &EvalEnv, force: bool) -> bool {
        if !self.dirty || (!force && now_ms() - self.changed_at < 150.0) {
            return false;
        }
        let (res, pending) = ngcalc::evaluate(&self.g, &mut self.cache, env, &mut self.seed);
        self.res = res;
        self.dirty = pending;
        true
    }
    pub fn needs_eval(&self) -> bool {
        self.dirty
    }

    fn height_of(n: &GNode) -> f32 {
        let d = ngcalc::def(&n.kind);
        let rows = d.map_or(0, |d| d.all_inputs().len().max(d.outputs.len()));
        HEAD_H + rows as f32 * ROW_H + 6.0 + THUMB_H + STAT_H + 6.0
    }

    fn to_screen(&self, origin: Pos2, x: f64, y: f64) -> Pos2 {
        origin + (vec2(x as f32, y as f32) + self.pan) * self.zoom
    }
    fn to_world(&self, origin: Pos2, p: Pos2) -> (f64, f64) {
        let v = (p - origin) / self.zoom - self.pan;
        (v.x as f64, v.y as f64)
    }
    fn pin(&self, origin: Pos2, n: &GNode, out: bool, i: usize) -> Pos2 {
        let x = if out { n.x + NODE_W as f64 } else { n.x };
        let y = n.y + (HEAD_H + 6.0 + ROW_H * (i as f32 + 0.5)) as f64;
        self.to_screen(origin, x, y)
    }

    /// alle Knoten zeigen
    fn fit(&mut self, view: Rect) {
        if self.g.nodes.is_empty() {
            return;
        }
        let (mut a, mut b) = (vec2(f32::MAX, f32::MAX), vec2(f32::MIN, f32::MIN));
        for n in &self.g.nodes {
            a = a.min(vec2(n.x as f32, n.y as f32));
            b = b.max(vec2(n.x as f32 + NODE_W, n.y as f32 + Self::height_of(n)));
        }
        let size = (b - a) + vec2(60.0, 60.0);
        self.zoom = (view.width() / size.x).min(view.height() / size.y).clamp(0.3, 1.2);
        self.pan = -a + vec2(30.0, 30.0) + (view.size() / self.zoom - size) / 2.0;
    }

    /// freier Platz unter anderen Knoten (free_spot)
    fn free_spot(&mut self, id: &str) {
        for _ in 0..40 {
            let Some(n) = self.g.node(id).cloned() else { return };
            let hit = self.g.nodes.iter().find(|o| o.id != id && (o.x - n.x).abs() < 210.0 && n.y < o.y + Self::height_of(o) as f64 + 10.0 && n.y + 200.0 > o.y);
            let Some(hit) = hit else { return };
            let y = hit.y + Self::height_of(hit) as f64 + 20.0;
            if let Some(m) = self.g.node_mut(id) {
                m.y = y;
            }
        }
    }

    /// Knoten aus der Liste: hinter den gewählten hängen, sonst davor, sonst in die Mitte (add_node)
    fn add_node(&mut self, kind: &str, view_center: (f64, f64)) {
        let Some(mut n) = ngcalc::create_node(kind, 0.0, 0.0, &mut self.seed) else { return };
        self.mark("");
        let id = n.id.clone();
        let sel = self.sel.clone().and_then(|s| self.g.node(&s).cloned());
        let k = (self.g.nodes.len() % 5) as f64 * 14.0;
        n.x = (view_center.0 - 90.0 + k).round();
        n.y = (view_center.1 + k).round();
        self.g.nodes.push(n);
        if let Some(s) = sel {
            if let Some(moved) = ngcalc::attach_after(&mut self.g, &s.id, &id, kind) {
                let (nx, ny) = (s.x + NODE_STEP, s.y);
                if let Some(m) = self.g.node_mut(&id) {
                    m.x = nx;
                    m.y = ny;
                }
                // dazwischen gesetzt: alles dahinter rückt nach rechts
                if let Some(mid) = moved {
                    if let Some(mx) = self.g.node(&mid).map(|m| m.x) {
                        if mx < nx + NODE_STEP - 10.0 {
                            let dx = nx + NODE_STEP - mx;
                            let down: Vec<String> = ngcalc_downstream(&self.g, &mid);
                            for d in down.iter().filter(|d| **d != id) {
                                if let Some(k) = self.g.node_mut(d) {
                                    k.x += dx;
                                }
                            }
                        }
                    }
                }
                self.free_spot(&id);
            } else if ngcalc::attach_before(&mut self.g, &s.id, &id, kind) {
                if let Some(m) = self.g.node_mut(&id) {
                    m.x = s.x - NODE_STEP;
                    m.y = s.y;
                }
                self.free_spot(&id);
            }
        }
        self.sel = Some(id);
        self.changed();
    }

    fn delete_node(&mut self, id: &str) {
        self.mark("");
        ngcalc::remove_node(&mut self.g, id);
        if self.sel.as_deref() == Some(id) {
            self.sel = None;
        }
        self.changed();
    }

    /// Knoten verdoppeln: gleiche Einstellungen, 30 weiter rechts unten, auf freien Platz (duplicate_node / cloneNode)
    fn duplicate_node(&mut self, id: &str) {
        let Some(mut c) = self.g.node(id).cloned() else { return };
        self.mark("");
        c.id = ngcalc::new_node_id(&mut self.seed);
        c.x += 30.0;
        c.y += 30.0;
        let nid = c.id.clone();
        self.g.nodes.push(c);
        self.free_spot(&nid);
        self.sel = Some(nid);
        self.changed();
    }

    /// Leitung vom losen Ende an den Knoten `id`: erster passender Ein- bzw. Ausgang (wire_to)
    fn wire_to(&mut self, w: &Wire, id: &str) -> bool {
        if w.out {
            return match ngcalc::fitting_input(&self.g, &w.node, &w.port, id) {
                Some(inp) => ngcalc::connect(&mut self.g, &w.node, &w.port, id, &inp),
                None => false,
            };
        }
        let out = self.g.node(id).and_then(|n| ngcalc::def(&n.kind)).and_then(|d| d.outputs.iter().find(|p| p.kind == w.kind)).map(|p| p.name.clone());
        match out {
            Some(o) => ngcalc::connect(&mut self.g, id, &o, &w.node, &w.port),
            None => false,
        }
    }

    /// Verbinden als eigener Rückgängig-Schritt (nur wenn es geklappt hat)
    fn connect_step(&mut self, f: impl FnOnce(&mut Self) -> bool) {
        let before = self.g.clone();
        if f(self) {
            let after = std::mem::replace(&mut self.g, before);
            self.mark("");
            self.g = after;
            self.changed();
        }
    }

    /// Knoten aus der Schnell-Liste genau an der Stelle, an einer Leitung verbunden (add_node mit at)
    fn add_node_at(&mut self, kind: &str, at: (f64, f64), wire: Option<&Wire>) {
        let Some(mut n) = ngcalc::create_node(kind, 0.0, 0.0, &mut self.seed) else { return };
        self.mark("");
        n.x = at.0.round();
        n.y = at.1.round();
        let id = n.id.clone();
        self.g.nodes.push(n);
        if let Some(w) = wire {
            self.wire_to(w, &id);
        }
        self.sel = Some(id);
        self.changed();
    }

    fn undo_redo(&mut self, redo: bool) {
        let ok = if redo { self.hist.redo(&mut self.g) } else { self.hist.undo(&mut self.g) };
        if !ok {
            return;
        }
        if self.sel.as_ref().is_some_and(|s| self.g.node(s).is_none()) {
            self.sel = None;
        }
        self.changed();
    }

    /// Tasten im Knoten-Editor (wie keydown in ngw.rs): Esc, Entf, Strg+Z/Y, Strg+Umschalt+Z, Strg+D, Strg+F
    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.quick = None;
        }
        if !self.hovered || ctx.egui_wants_keyboard_input() {
            return;
        }
        let cmd = egui::Modifiers::COMMAND;
        let (redo, undo, dup, find, del) = ctx.input_mut(|i| {
            let redo = i.consume_key(cmd | egui::Modifiers::SHIFT, egui::Key::Z) || i.consume_key(cmd, egui::Key::Y);
            let undo = i.consume_key(cmd, egui::Key::Z);
            let dup = i.consume_key(cmd, egui::Key::D);
            let find = i.consume_key(cmd, egui::Key::F);
            let del = i.consume_key(egui::Modifiers::NONE, egui::Key::Delete) || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace);
            (redo, undo, dup, find, del)
        });
        if redo {
            self.undo_redo(true);
        } else if undo {
            self.undo_redo(false);
        }
        if let Some(id) = self.sel.clone() {
            if dup {
                self.duplicate_node(&id);
            } else if del {
                self.delete_node(&id);
            }
        }
        if find {
            self.focus_search = true;
        }
    }

    /// Schnell-Liste zeigen; Wahl legt den Knoten an die Stelle (und an die Leitung)
    fn quick_ui(&mut self, ctx: &egui::Context, view: Rect, tx: &Texts) {
        let Some(q) = self.quick.as_mut() else { return };
        let hits: Vec<&'static NodeDef> = ngcalc::CATS.iter().flat_map(|c| ngcalc::defs().iter().filter(move |d| d.cat == *c)).filter(|d| fits(d, q.wire.as_ref()) && matches(tx, d, &q.text)).collect();
        q.active = q.active.min(hits.len().saturating_sub(1));
        let pos = pos2(q.at.x.min(view.max.x - 264.0).max(view.min.x + 4.0), q.at.y.min(view.max.y - 330.0).max(view.min.y + 4.0));
        let mut choose: Option<&'static NodeDef> = None;
        let mut close = false;
        let area = egui::Area::new(egui::Id::unique("ng-quick")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(250.0);
                let r = ui.add(crate::theme::line(&mut q.text).hint_text(tx.t("ng.ui.search")).desired_width(240.0));
                if q.focus {
                    r.request_focus();
                    q.focus = false;
                }
                if r.changed() {
                    q.active = 0;
                }
                let (down, up, enter) = ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp), i.key_pressed(egui::Key::Enter)));
                let n = hits.len();
                if n > 0 && down {
                    q.active = (q.active + 1) % n;
                }
                if n > 0 && up {
                    q.active = (q.active + n - 1) % n;
                }
                if enter && r.lost_focus() {
                    choose = hits.get(q.active).copied();
                    close = choose.is_none();
                }
                if let Some(w) = &q.wire {
                    ui.label(RichText::new(tx.tv("ng.ui.quickFor", &[("type", tx.t(&format!("ng.ui.type.{}", w.kind)))])).small().color(MUTED));
                }
                egui::ScrollArea::vertical().id_salt("ng-quick-list").max_height(280.0).show(ui, |ui| {
                    if hits.is_empty() {
                        ui.label(RichText::new(tx.t("ng.ui.noHit")).small().color(MUTED));
                    }
                    for (i, d) in hits.iter().enumerate() {
                        let b = ui.add(egui::Button::selectable(i == q.active, tx.t(&format!("ng.n.{}", d.kind))).min_size(vec2(236.0, 0.0))).on_hover_text(tx.t(&format!("ng.d.{}", d.kind)));
                        if i == q.active && (down || up) {
                            b.scroll_to_me(None);
                        }
                        if b.clicked() {
                            choose = Some(d);
                        }
                    }
                });
            });
        });
        // Klick daneben schließt die Liste
        if ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer() && !area.response.hovered() {
            let inside = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| area.response.rect.contains(p));
            if !inside {
                close = true;
            }
        }
        if let Some(d) = choose {
            if let Some(q) = self.quick.take() {
                // an einer Leitung zum Eingang: der neue Knoten liegt links vom losen Ende
                let left = if q.wire.as_ref().is_some_and(|w| !w.out) { 200.0 } else { 0.0 };
                self.add_node_at(&d.kind, (q.world.0 - left, q.world.1 - 40.0), q.wire.as_ref());
            }
        } else if close {
            self.quick = None;
        }
    }

    /// Vorlage laden; übernommene Formen bleiben (load_template)
    fn load(&mut self, ng: Graph, name: &str, tx: &Texts) -> String {
        let count = |n: &GNode| n.params.get("shapes").and_then(|v| v.as_array()).map_or(0, |a| a.len());
        let taken = self.g.nodes.iter().find(|n| n.kind == "source" && count(n) > 0).and_then(|n| n.params.get("shapes").cloned());
        self.mark("");
        self.g = ng;
        if let Some(t) = taken {
            for n in self.g.nodes.iter_mut().filter(|n| n.kind == "source" && count(n) == 0) {
                n.params.insert("shapes".into(), t.clone());
            }
        }
        self.sel = self.g.nodes.iter().find(|n| n.kind == "source").or(self.g.nodes.first()).map(|n| n.id.clone());
        self.fit_next = true;
        self.changed();
        tx.tv("ng.tpl.loaded", &[("name", name.to_string())])
    }
    fn is_empty_graph(&self) -> bool {
        self.g.nodes.len() <= 2 && !self.g.nodes.iter().any(|n| n.params.get("shapes").and_then(|v| v.as_array()).is_some_and(|a| !a.is_empty()))
    }

    // ------------------------------------------------------------------ Vorschau

    /// Was zeigt die Vorschau eines Knotens: Formen, Bild, Zahl(en)
    fn shown(&self, id: &str) -> (Vec<Value>, Option<Value>, Option<String>) {
        let Some(r) = self.res.get(id) else { return (vec![], None, None) };
        let mut shapes = vec![];
        let mut image = None;
        let mut nums = vec![];
        for v in r.out.values() {
            match v {
                Value::Array(a) => shapes.extend(a.iter().cloned()),
                Value::Object(o) if o.get("type").and_then(|t| t.as_str()) == Some("image") && image.is_none() => image = Some(v.clone()),
                Value::Number(n) => nums.push(n.as_f64().unwrap_or(0.0)),
                _ => {}
            }
        }
        let value = (!nums.is_empty()).then(|| nums.iter().map(|v| crate::jsmath::js_num(crate::jsmath::to_fixed(*v, 3).parse::<f64>().unwrap_or(*v))).collect::<Vec<_>>().join(" × "));
        (shapes, image, value)
    }

    fn draw_preview(&self, p: &egui::Painter, rect: Rect, id: &str) {
        p.rect_filled(rect, 4, Color32::from_rgb(0x12, 0x12, 0x16));
        let (shapes, image, value) = self.shown(id);
        if let Some(v) = value {
            p.text(rect.center(), egui::Align2::CENTER_CENTER, v, egui::FontId::proportional(20.0), port_color("number"));
            return;
        }
        let mut all = shapes.clone();
        if let Some(im) = &image {
            all.push(im.clone());
        }
        let Some(b) = group_bounds(&all) else { return };
        let pad = 6.0;
        let bw = (b.max_x - b.min_x).max(1.0);
        let bh = (b.max_y - b.min_y).max(1.0);
        let (w, h) = (rect.width() as f64, rect.height() as f64);
        let k = ((w - 2.0 * pad) / bw).min((h - 2.0 * pad) / bh);
        let ox = (w - bw * k) / 2.0;
        let oy = (h - bh * k) / 2.0;
        let sp = |x: f64, y: f64| pos2(rect.min.x + (ox + (x - b.min_x) * k) as f32, rect.min.y + (h - oy - (y - b.min_y) * k) as f32);
        if let Some(im) = &image {
            for q in shape_to_paths(im) {
                let pts: Vec<Pos2> = q.pts.iter().map(|t| sp(t.x, t.y)).collect();
                p.add(egui::Shape::convex_polygon(pts, Color32::from_rgba_unmultiplied(0xf5, 0x9f, 0x00, 40), Stroke::new(1.0, port_color("image"))));
            }
        }
        let stroke = Stroke::new(1.0, port_color("shapes"));
        let mut n = 0;
        for s in &shapes {
            for q in shape_to_paths(s) {
                let pts: Vec<Pos2> = q.pts.iter().map(|t| sp(t.x, t.y)).collect();
                n += pts.len();
                if q.closed && pts.len() > 2 {
                    p.add(egui::Shape::closed_line(pts, stroke));
                } else if pts.len() > 1 {
                    p.add(egui::Shape::line(pts, stroke));
                }
            }
            if n > 60000 {
                break;
            }
        }
    }

    /// Zeile unter der Vorschau: (Text, Warnung)
    pub(crate) fn status(&self, n: &GNode, tx: &Texts) -> (String, bool) {
        let Some(r) = self.res.get(&n.id) else { return ("…".into(), false) };
        if let Some(e) = &r.error {
            return (format!("⚠ {}", tx.tv("ng.error", &[("e", e.clone())])), true);
        }
        if let Some((k, vars)) = &r.warn {
            let vars: Vec<(&str, String)> = vars.as_object().map(|o| o.iter().map(|(a, v)| (a.as_str(), crate::jobtext::js_string(v))).collect()).unwrap_or_default();
            let t = tx.tv(k, &vars);
            let plain = match t.strip_prefix('[') {
                Some(rest) => rest.split_once(']').map(|(_, r)| r.trim_start().to_string()).unwrap_or(t.clone()),
                None => t,
            };
            return (format!("⚠ {plain}"), true);
        }
        let miss = ngcalc::missing_inputs(&self.g, n);
        if !miss.is_empty() {
            let ports: Vec<String> = miss.iter().map(|m| port_label(tx, &n.kind, m)).collect();
            return (format!("⚠ {}", tx.tv("ng.ui.connect", &[("port", ports.join(", "))])), true);
        }
        let (shapes, image, value) = self.shown(&n.id);
        let mut bits = vec![];
        if let Some(im) = &image {
            let mm = |k: &str| crate::jsmath::to_fixed(im.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0) / 2.0, 0);
            bits.push(tx.tv("ng.imgInfo", &[("w", mm("w")), ("h", mm("h"))]));
        }
        if !shapes.is_empty() || (image.is_none() && value.is_none()) {
            let mut line = tx.tv("ng.count", &[("n", shapes.len().to_string())]);
            if let Some(b) = group_bounds(&shapes) {
                let f = |v: f64| crate::jsmath::to_fixed(v / 2.0, 0);
                line += &format!(" · {}×{} mm", f(b.max_x - b.min_x), f(b.max_y - b.min_y));
            }
            bits.push(line);
        }
        if r.ms > 50.0 {
            bits.push(format!("{} ms", r.ms.round()));
        }
        (bits.join(" · "), false)
    }

    // ------------------------------------------------------------------ Fenster

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts, layers: &[(String, String)], bed_sel: usize) -> Act {
        let mut act = Act::None;
        let mut open = true;
        self.keys(ctx);
        let win = crate::theme::window(tx.t("ng.title"))
            .id(egui::Id::unique("native-node-graph"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([1180.0, 720.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.hist.can_undo(), egui::Button::new("←")).on_hover_text(tx.t("ng.ui.undo")).clicked() {
                        self.undo_redo(false);
                    }
                    if ui.add_enabled(self.hist.can_redo(), egui::Button::new("→")).on_hover_text(tx.t("ng.ui.redo")).clicked() {
                        self.undo_redo(true);
                    }
                    if ui.button(tx.t("ng.fit")).clicked() {
                        self.fit_next = true;
                    }
                    if ui.selectable_label(self.tpl_open, tx.t("ng.tpl.title")).clicked() {
                        self.tpl_open = !self.tpl_open;
                    }
                    if ui.button(tx.t("ng.clear")).clicked() {
                        self.ask = Some(Ask::Clear);
                    }
                });
                ui.label(RichText::new(tx.t("ng.hint")).small().color(MUTED));
                if let Some(a) = &self.ask {
                    let q = match a {
                        Ask::Clear => tx.t("ng.clearConfirm"),
                        Ask::Load(_, name) => tx.tv("ng.tpl.confirmLoad", &[("name", name.clone())]),
                    };
                    let mut answer = None;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(q).color(WARNING));
                        if ui.button(tx.t("nat.yes")).clicked() {
                            answer = Some(true);
                        }
                        if ui.button(tx.t("dlg.cancel")).clicked() {
                            answer = Some(false);
                        }
                    });
                    if let Some(yes) = answer {
                        match self.ask.take() {
                            Some(Ask::Clear) if yes => {
                                self.mark("");
                                self.g = ngcalc::recipe_graph(ngcalc_start(), &mut self.seed);
                                self.sel = None;
                                self.fit_next = true;
                                self.changed();
                            }
                            Some(Ask::Load(g, name)) if yes => act = Act::Log(self.load(g, &name, tx)),
                            _ => {}
                        }
                    }
                }
                if self.tpl_open {
                    if let Some(a) = self.templates(ui, tx) {
                        act = a;
                    }
                }
                ui.separator();
                let mut avail = ui.available_size();
                avail.y -= crate::pagelook::FOOT_H + ui.spacing().item_spacing.y;
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(vec2(190.0, avail.y), egui::Layout::top_down(egui::Align::Min), |ui| self.palette(ui, tx, avail.y));
                    let canvas_w = (avail.x - 190.0 - 290.0).max(200.0);
                    let (resp, painter) = ui.allocate_painter(vec2(canvas_w, avail.y.max(200.0)), Sense::click_and_drag());
                    self.canvas(ui, &resp, &painter, tx);
                    ui.allocate_ui_with_layout(vec2(280.0, avail.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                        egui::ScrollArea::vertical().id_salt("ng-side").max_height(avail.y).show(ui, |ui| {
                            ui.set_width(270.0);
                            if let Some(a) = self.side(ui, tx, layers) {
                                act = a;
                            }
                        });
                    });
                });
                let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &tx.t("ng.apply"), true, |_| {});
                if c || k {
                    act = if k { Act::Apply } else { Act::Close };
                }
            });
        self.hovered = win.is_some_and(|w| w.response.contains_pointer()) || self.quick.is_some();
        let _ = bed_sel;
        if !open {
            act = Act::Close;
        }
        if self.dirty {
            ctx.request_repaint_after(std::time::Duration::from_millis(160));
        }
        act
    }

    fn templates(&mut self, ui: &mut egui::Ui, tx: &Texts) -> Option<Act> {
        let mut act = None;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(tx.t("ng.tpl.hint")).small().color(MUTED));
            crate::theme::section(ui, &tx.t("ng.tpl.builtIn"));
            ui.horizontal_wrapped(|ui| {
                for r in ngcalc::recipes() {
                    let name = tx.t(&format!("ng.tpl.{}", r.id));
                    if ui.button(name.clone()).on_hover_text(tx.t(&format!("ng.tpl.{}.d", r.id))).clicked() {
                        let g = ngcalc::recipe_graph(&r.id, &mut self.seed);
                        if self.is_empty_graph() {
                            act = Some(Act::Log(self.load(g, &name, tx)));
                        } else {
                            self.ask = Some(Ask::Load(g, name));
                        }
                    }
                }
            });
            crate::theme::section(ui, &tx.t("ng.tpl.own"));
            if self.own.is_empty() {
                ui.label(RichText::new(tx.t("ng.tpl.noOwn")).small().color(MUTED));
            }
            let mut del = None;
            ui.horizontal_wrapped(|ui| {
                for (i, (name, g)) in self.own.iter().enumerate() {
                    if ui.button(crate::simtab::clean_line(name)).clicked() {
                        self.ask = Some(Ask::Load(g.clone(), name.clone()));
                    }
                    if ui.small_button("×").on_hover_text(tx.t("ng.tpl.delete")).clicked() {
                        del = Some(i);
                    }
                }
            });
            if let Some(i) = del {
                self.own.remove(i);
                act = Some(Act::Log(String::new()));
                store_own(&self.own);
            }
            ui.horizontal(|ui| {
                ui.add(crate::theme::line(&mut self.tpl_name).hint_text(tx.t("ng.tpl.namePh")).char_limit(80).desired_width(200.0));
                let name = self.tpl_name.trim().to_string();
                if ui.add_enabled(!name.is_empty(), egui::Button::new(tx.t("ng.tpl.save"))).clicked() {
                    ngcalc::save_recipe(&mut self.own, &name, &self.g);
                    let ok = store_own(&self.own);
                    act = Some(Act::Log(if ok { tx.tv("ng.tpl.saved", &[("name", name.clone())]) } else { tx.t("ng.tpl.full") }));
                }
                if ui.button(tx.t("ng.tpl.export")).clicked() {
                    let file = if name.is_empty() { "graph".to_string() } else { name.clone() };
                    let d = crate::filedlg::FileDialog::new().set_title(tx.t("ng.tpl.export")).add_filter(tx.t("ng.tpl.fileType"), &["cncgraph"]).set_file_name(format!("{file}.cncgraph"));
                    if let Some(p) = d.save_file() {
                        act = Some(Act::Log(match std::fs::write(&p, ngcalc::recipe_file_text(&name, &self.g)) {
                            Ok(()) => tx.tv("ng.tpl.exported", &[("p", p.display().to_string())]),
                            Err(e) => tx.tv("ng.tpl.fileError", &[("e", e.to_string())]),
                        }));
                    }
                }
                if ui.button(tx.t("ng.tpl.import")).clicked() {
                    let d = crate::filedlg::FileDialog::new().set_title(tx.t("ng.tpl.import")).add_filter(tx.t("ng.tpl.fileType"), &["cncgraph"]);
                    if let Some(p) = d.pick_file() {
                        act = Some(Act::Log(match std::fs::read_to_string(&p) {
                            Ok(text) => match ngcalc::parse_recipe_file(&text) {
                                Some((n, g)) => {
                                    let n = if n.is_empty() { p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default() } else { n };
                                    if self.is_empty_graph() {
                                        self.load(g, &n, tx)
                                    } else {
                                        self.ask = Some(Ask::Load(g, n));
                                        String::new()
                                    }
                                }
                                None => tx.t("ng.tpl.badFile"),
                            },
                            Err(e) => tx.tv("ng.tpl.fileError", &[("e", e.to_string())]),
                        }));
                    }
                }
            });
        });
        act
    }

    fn palette(&mut self, ui: &mut egui::Ui, tx: &Texts, h: f32) {
        ui.set_width(180.0);
        let r = ui.add(crate::theme::line(&mut self.search).hint_text(tx.t("ng.ui.search")).desired_width(176.0));
        if std::mem::take(&mut self.focus_search) {
            r.request_focus();
        }
        ui.label(RichText::new(tx.t("ng.ui.palTip")).small().color(MUTED));
        let q = self.search.clone();
        let mut add = None;
        egui::ScrollArea::vertical().id_salt("ng-pal").max_height(h - 60.0).show(ui, |ui| {
            let mut hits = 0;
            for c in ngcalc::CATS {
                let list: Vec<&NodeDef> = ngcalc::defs()
                    .iter()
                    .filter(|d| d.cat == c)
                    .filter(|d| matches(tx, d, &q))
                    .collect();
                if list.is_empty() {
                    continue;
                }
                ui.label(RichText::new(tx.t(&format!("ng.cat.{c}"))).small().color(MUTED));
                for d in list {
                    hits += 1;
                    if ui.add(egui::Button::new(tx.t(&format!("ng.n.{}", d.kind))).min_size(vec2(170.0, 0.0))).on_hover_text(tx.t(&format!("ng.d.{}", d.kind))).clicked() {
                        add = Some(d.kind.clone());
                    }
                }
            }
            if hits == 0 {
                ui.label(RichText::new(tx.t("ng.ui.noHit")).small().color(MUTED));
            }
        });
        if let Some(k) = add {
            let c = self.center_world;
            self.add_node(&k, c);
        }
    }
}

/// Startpunkt eines neuen Graphen
fn ngcalc_start() -> &'static str {
    "start"
}
fn ngcalc_downstream(g: &Graph, id: &str) -> Vec<String> {
    let mut seen: Vec<String> = vec![];
    let mut stack = vec![id.to_string()];
    while let Some(x) = stack.pop() {
        if seen.contains(&x) {
            continue;
        }
        stack.extend(g.links.iter().filter(|l| l.from == x).map(|l| l.to.clone()));
        seen.push(x);
    }
    seen
}
/// eigene Vorlagen merken (nur in trial-settings.json)
fn store_own(list: &[(String, Graph)]) -> bool {
    let mut st = crate::natstore::Store::load();
    st.set(ngcalc::TPL_KEY, ngcalc::recipes_text(list));
    st.save().is_ok()
}

impl NgWin {
    /// Fläche mit Knoten und Leitungen
    fn canvas(&mut self, ui: &mut egui::Ui, resp: &egui::Response, p: &egui::Painter, tx: &Texts) {
        let view = resp.rect;
        let origin = view.min;
        if self.fit_next {
            self.fit(view);
            self.fit_next = false;
        }
        self.center_world = {
            let c = self.to_world(origin, pos2(view.center().x, view.min.y + view.height() / 3.0));
            (c.0, c.1)
        };
        p.rect_filled(view, 0, Color32::from_rgb(0x16, 0x16, 0x1b));
        // Raster
        let step = 40.0 * self.zoom;
        if step > 8.0 {
            let o = self.pan * self.zoom;
            let off = vec2(o.x.rem_euclid(step), o.y.rem_euclid(step));
            let grid = Stroke::new(1.0, Color32::from_rgb(0x20, 0x20, 0x27));
            let mut x = view.min.x + off.x;
            while x < view.max.x {
                p.line_segment([pos2(x, view.min.y), pos2(x, view.max.y)], grid);
                x += step;
            }
            let mut y = view.min.y + off.y;
            while y < view.max.y {
                p.line_segment([pos2(view.min.x, y), pos2(view.max.x, y)], grid);
                y += step;
            }
        }
        let p = p.with_clip_rect(view);
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let z = self.zoom;
        // Leitungen
        for l in &self.g.links {
            let (Some(a), Some(b)) = (self.g.node(&l.from), self.g.node(&l.to)) else { continue };
            let (Some(da), Some(db)) = (ngcalc::def(&a.kind), ngcalc::def(&b.kind)) else { continue };
            let Some(oi) = da.outputs.iter().position(|o| o.name == l.out) else { continue };
            let ins = db.all_inputs();
            let Some(ii) = ins.iter().position(|i| i.0 == l.inp) else { continue };
            let (s, e) = (self.pin(origin, a, true, oi), self.pin(origin, b, false, ii));
            let dx = ((e.x - s.x).abs() * 0.5).max(40.0 * z);
            let curve = egui::epaint::CubicBezierShape::from_points_stroke([s, s + vec2(dx, 0.0), e - vec2(dx, 0.0), e], false, Color32::TRANSPARENT, Stroke::new(2.0 * z.max(0.6), port_color(&da.outputs[oi].kind)));
            p.add(curve);
        }
        // Knoten
        let mut hover_pin: Option<(String, bool, String, String)> = None; // (Knoten, Ausgang?, Name, Typ)
        let mut hover_node: Option<String> = None;
        let mut hover_del: Option<String> = None;
        for n in &self.g.nodes {
            let Some(d) = ngcalc::def(&n.kind) else { continue };
            let r = Rect::from_min_size(self.to_screen(origin, n.x, n.y), vec2(NODE_W, Self::height_of(n)) * z);
            let sel = self.sel.as_deref() == Some(n.id.as_str());
            p.rect_filled(r, 6.0 * z, Color32::from_rgb(0x24, 0x24, 0x2c));
            let head = Rect::from_min_size(r.min, vec2(r.width(), HEAD_H * z));
            p.rect_filled(head, 6.0 * z, cat_color(&d.cat));
            p.rect_stroke(r, 6.0 * z, Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { Color32::from_rgb(0xff, 0xd4, 0x3b) } else { Color32::from_rgb(0x3a, 0x3a, 0x46) }), egui::StrokeKind::Inside);
            let font = egui::FontId::proportional(12.0 * z);
            p.text(head.left_center() + vec2(6.0 * z, 0.0), egui::Align2::LEFT_CENTER, tx.t(&format!("ng.n.{}", n.kind)), font.clone(), crate::theme::ON_ACCENT);
            let del = Rect::from_center_size(head.right_center() - vec2(11.0 * z, 0.0), vec2(16.0, 16.0) * z);
            p.text(del.center(), egui::Align2::CENTER_CENTER, "×", font.clone(), Color32::from_rgb(0xc8, 0xc8, 0xd2));
            let small = egui::FontId::proportional(11.0 * z);
            for (i, (name, kind)) in d.all_inputs().iter().enumerate() {
                let c = self.pin(origin, n, false, i);
                p.circle_filled(c, 5.0 * z, port_color(kind));
                p.text(c + vec2(9.0 * z, 0.0), egui::Align2::LEFT_CENTER, port_label(tx, &n.kind, name), small.clone(), MUTED);
                if pointer.is_some_and(|q| q.distance(c) < 9.0 * z.max(0.7)) {
                    hover_pin = Some((n.id.clone(), false, name.clone(), kind.clone()));
                }
            }
            for (i, o) in d.outputs.iter().enumerate() {
                let c = self.pin(origin, n, true, i);
                p.circle_filled(c, 5.0 * z, port_color(&o.kind));
                p.text(c - vec2(9.0 * z, 0.0), egui::Align2::RIGHT_CENTER, port_label(tx, &n.kind, &o.name), small.clone(), MUTED);
                if pointer.is_some_and(|q| q.distance(c) < 9.0 * z.max(0.7)) {
                    hover_pin = Some((n.id.clone(), true, o.name.clone(), o.kind.clone()));
                }
            }
            let rows = d.all_inputs().len().max(d.outputs.len()) as f32;
            let thumb = Rect::from_min_size(r.min + vec2(6.0, HEAD_H + rows * ROW_H + 6.0) * z, vec2(NODE_W - 12.0, THUMB_H) * z);
            if z > 0.45 {
                self.draw_preview(&p, thumb, &n.id);
                let (st, warn) = self.status(n, tx);
                // nicht breiter als der Knoten; der ganze Satz steht rechts, wenn der Knoten ausgewählt ist
                let mut job = egui::text::LayoutJob::simple_singleline(st, small.clone(), if warn { WARNING } else { MUTED });
                job.wrap = egui::text::TextWrapping::truncate_at_width(thumb.width());
                p.galley(pos2(r.min.x + 6.0 * z, thumb.max.y + 3.0 * z), p.layout_job(job), MUTED);
            }
            if let Some(q) = pointer.filter(|q| r.contains(*q)) {
                hover_node = Some(n.id.clone());
                if del.contains(q) {
                    hover_del = Some(n.id.clone());
                }
            }
        }
        if let Some((_, out, _, kind)) = &hover_pin {
            resp.clone().on_hover_text(tx.tv(if *out { "ng.ui.pinOut" } else { "ng.ui.pinIn" }, &[("type", tx.t(&format!("ng.ui.type.{kind}")))]));
        }
        // ziehen
        if resp.drag_started() {
            self.drag = match (&hover_pin, &hover_node) {
                (Some((id, true, name, kind)), _) => Drag::Wire(Wire { node: id.clone(), port: name.clone(), kind: kind.clone(), out: true }),
                (Some((id, false, name, pkind)), _) => {
                    // Leitung am Eingang abziehen und vom alten Ausgang weiterziehen
                    match self.g.links.iter().position(|l| l.to == *id && l.inp == *name) {
                        Some(k) => {
                            self.mark("");
                            let l = self.g.links.remove(k);
                            let kind = self.g.node(&l.from).and_then(|a| ngcalc::def(&a.kind)).and_then(|d| d.outputs.iter().find(|o| o.name == l.out)).map(|o| o.kind.clone()).unwrap_or_default();
                            self.changed();
                            Drag::Wire(Wire { node: l.from, port: l.out, kind, out: true })
                        }
                        // freier Eingang: Leitung rückwärts ziehen
                        None => Drag::Wire(Wire { node: id.clone(), port: name.clone(), kind: pkind.clone(), out: false }),
                    }
                }
                (None, Some(id)) => {
                    self.mark("");
                    self.sel = Some(id.clone());
                    let n = self.g.node(id).map(|n| self.to_screen(origin, n.x, n.y)).unwrap_or(origin);
                    Drag::Node { id: id.clone(), grab: pointer.unwrap_or(n) - n }
                }
                (None, None) => Drag::Pan,
            };
        }
        match &self.drag {
            Drag::Node { id, grab } if resp.dragged() => {
                if let Some(q) = pointer {
                    let (x, y) = self.to_world(origin, q - *grab);
                    if let Some(n) = self.g.node_mut(&id.clone()) {
                        n.x = x.round();
                        n.y = y.round();
                    }
                }
            }
            Drag::Pan if resp.dragged() => {
                self.pan += resp.drag_delta() / self.zoom;
            }
            Drag::Wire(w) => {
                if let (Some(q), Some(a)) = (pointer, self.g.node(&w.node)) {
                    let pin = ngcalc::def(&a.kind).and_then(|d| if w.out { d.outputs.iter().position(|o| o.name == w.port) } else { d.all_inputs().iter().position(|i| i.0 == w.port) }).unwrap_or(0);
                    let at = self.pin(origin, a, w.out, pin);
                    let (s, e) = if w.out { (at, q) } else { (q, at) };
                    let dx = ((e.x - s.x).abs() * 0.5).max(40.0 * z);
                    p.add(egui::epaint::CubicBezierShape::from_points_stroke([s, s + vec2(dx, 0.0), e - vec2(dx, 0.0), e], false, Color32::TRANSPARENT, Stroke::new(2.0, port_color(&w.kind))));
                }
            }
            _ => {}
        }
        if resp.drag_stopped() {
            if let Drag::Wire(w) = std::mem::replace(&mut self.drag, Drag::None) {
                match (&hover_pin, &hover_node) {
                    // auf einem Anschluss der anderen Richtung losgelassen
                    (Some((id, is_out, name, _)), _) if *is_out != w.out && *id != w.node => {
                        let (id, name) = (id.clone(), name.clone());
                        self.connect_step(|s| if w.out { ngcalc::connect(&mut s.g, &w.node, &w.port, &id, &name) } else { ngcalc::connect(&mut s.g, &id, &name, &w.node, &w.port) });
                    }
                    (Some(_), _) => {}
                    // auf dem Knoten losgelassen: erster passender Anschluss
                    (None, Some(id)) if *id != w.node => {
                        let id = id.clone();
                        self.connect_step(|s| s.wire_to(&w, &id));
                    }
                    (None, Some(_)) => {}
                    // im Leeren losgelassen: Knoten vorschlagen, die an diese Leitung passen
                    (None, None) => {
                        if let Some(q) = pointer.filter(|q| view.contains(*q)) {
                            self.quick = Some(Quick { at: q, world: self.to_world(origin, q), wire: Some(w), text: String::new(), active: 0, focus: true });
                        }
                    }
                }
            } else {
                if matches!(self.drag, Drag::Node { .. }) {
                    self.changed();
                }
                self.drag = Drag::None;
            }
        }
        if resp.clicked() {
            if let Some(id) = hover_del {
                self.delete_node(&id);
            } else {
                self.sel = hover_node.clone();
            }
        }
        // Doppelklick oder Rechtsklick ins Leere: Schnell-Liste mit allen Knoten
        if (resp.double_clicked() || resp.secondary_clicked()) && hover_node.is_none() && hover_pin.is_none() {
            if let Some(q) = pointer {
                self.quick = Some(Quick { at: q, world: self.to_world(origin, q), wire: None, text: String::new(), active: 0, focus: true });
            }
        }
        // Mausrad: Zoom um den Zeiger
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                if let Some(q) = pointer {
                    let before = self.to_world(origin, q);
                    self.zoom = (self.zoom * (1.0 + scroll * 0.002)).clamp(0.25, 2.5);
                    let after = self.to_world(origin, q);
                    self.pan += vec2((after.0 - before.0) as f32, (after.1 - before.1) as f32);
                }
            }
        }
        // Legende
        let mut x = view.min.x + 8.0;
        for k in ["shapes", "image", "number"] {
            p.circle_filled(pos2(x + 5.0, view.max.y - 12.0), 5.0, port_color(k));
            let r = p.text(pos2(x + 14.0, view.max.y - 12.0), egui::Align2::LEFT_CENTER, tx.t(&format!("ng.ui.type.{k}")), egui::FontId::proportional(11.0), MUTED);
            x = r.max.x + 14.0;
        }
        self.quick_ui(ui.ctx(), view, tx);
    }

    /// Einstellungen des gewählten Knotens, große Vorschau
    fn side(&mut self, ui: &mut egui::Ui, tx: &Texts, layers: &[(String, String)]) -> Option<Act> {
        let Some(n) = self.sel.clone().and_then(|s| self.g.node(&s).cloned()) else {
            ui.label(RichText::new(tx.t("ng.noSel")).color(MUTED));
            return None;
        };
        let d = ngcalc::def(&n.kind)?;
        let mut act = None;
        ui.label(RichText::new(tx.t(&format!("ng.n.{}", n.kind))).strong().color(TEXT));
        ui.label(RichText::new(tx.t(&format!("ng.d.{}", n.kind))).small().color(MUTED));
        // sichtbare Einstellungen (ohne „data“, mit erfüllter Bedingung) sagt nodedefs.rs
        let mut lean = n.params.clone();
        for q in d.params.iter().filter(|q| q.kind == "data") {
            lean.remove(&q.key);
        }
        let shown: Vec<String> = crate::nodedefs::run(&json!({ "shown": n.kind, "params": lean })).as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        let mut set: Option<(String, Value, bool)> = None; // (Schlüssel, Wert, Tippen)
        for q in d.params.iter().filter(|q| shown.contains(&q.key)) {
            let v = n.params.get(&q.key).cloned().unwrap_or(Value::Null);
            let label = param_label(tx, q);
            match q.kind.as_str() {
                "button" => {
                    let cnt = n.params.get("shapes").and_then(|s| s.as_array()).map_or(0, |a| a.len());
                    if ui.button(tx.t("ng.take")).clicked() {
                        act = Some(Act::Take(n.id.clone()));
                    }
                    ui.label(RichText::new(if cnt > 0 { tx.tv("ng.taken", &[("n", cnt.to_string())]) } else { tx.t("ng.takeNone") }).small().color(MUTED));
                }
                "check" => {
                    let mut b = crate::shapes::truthy(Some(&v));
                    if crate::controls::check(ui, &mut b, label).changed() {
                        set = Some((q.key.clone(), json!(b), false));
                    }
                }
                "text" => {
                    ui.label(label);
                    let mut t = match &v {
                        Value::Null => String::new(),
                        Value::String(s) => s.clone(),
                        v => crate::jobtext::js_string(v),
                    };
                    if ui.add(egui::TextEdit::multiline(&mut t).desired_rows(2).desired_width(260.0)).changed() {
                        set = Some((q.key.clone(), json!(ngcalc::cut(&t, ngcalc::MAX_TEXT)), true));
                    }
                }
                "select" => {
                    let mut opts: Vec<(String, String)> = q.options.iter().map(|o| (o.value.clone(), tx.t(&o.key))).collect();
                    if q.more == "layers" {
                        opts.extend(layers.iter().cloned());
                    }
                    let cur = v.as_str().map(String::from).unwrap_or_else(|| crate::jobtext::js_string(&v));
                    if q.more == "fonts" {
                        // dieselbe Schriftwahl wie bei den anderen Generatoren: auch eigene Dateien und Systemschriften
                        let mut font = cur;
                        ui.horizontal(|ui| {
                            ui.label(label);
                            if crate::textwin::font_combo(ui, tx, &format!("ng-{}-{}", n.id, q.key), &mut font) {
                                set = Some((q.key.clone(), json!(font), false));
                            }
                        });
                        continue;
                    }
                    let shown_cur = opts.iter().find(|o| o.0 == cur).map(|o| o.1.clone()).unwrap_or(cur.clone());
                    ui.horizontal(|ui| {
                        ui.label(label);
                        crate::controls::combo(("ng-sel", n.id.as_str(), q.key.as_str())).selected_text(shown_cur).width(150.0).show_ui(ui, |ui| {
                            for (val, lab) in &opts {
                                if ui.selectable_label(*val == cur, lab).clicked() && *val != cur {
                                    set = Some((q.key.clone(), json!(val), false));
                                }
                            }
                        });
                    });
                }
                "number" => {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        if q.port && self.g.links.iter().any(|l| l.to == n.id && l.inp == q.key) {
                            ui.label(RichText::new(format!("← {}", tx.t("ng.linked"))).small().color(MUTED));
                            return;
                        }
                        if let Some(new) = number_field(ui, q, &v) {
                            set = Some((q.key.clone(), json!(new), true));
                        }
                    });
                }
                _ => {}
            }
        }
        if let Some((k, val, typing)) = set {
            let tag = if typing { format!("p:{}:{}", n.id, k) } else { String::new() };
            self.mark(&tag);
            if let Some(m) = self.g.node_mut(&n.id) {
                m.params.insert(k, val);
            }
            self.changed();
        }
        let (rect, _) = ui.allocate_exact_size(vec2(260.0, 200.0), Sense::hover());
        self.draw_preview(ui.painter(), rect, &n.id);
        let (st, warn) = self.status(&n, tx);
        ui.label(RichText::new(st).small().color(if warn { WARNING } else { MUTED }));
        if ui.button(tx.t("ng.del")).clicked() {
            self.delete_node(&n.id);
        }
        act
    }

    /// übernommene Formen in die Quelle setzen (📥)
    pub fn take(&mut self, id: &str, shapes: Vec<Value>) {
        self.mark("");
        if let Some(n) = self.g.node_mut(id) {
            n.params.insert("shapes".into(), json!(shapes));
        }
        self.changed();
    }
}

/// Beschriftung einer Einstellung
fn param_label(tx: &Texts, q: &ParamDef) -> String {
    if q.label.is_empty() { tx.t(&format!("ng.p.{}", q.key)) } else { tx.t(&q.label) }
}
/// Beschriftung eines Anschlusses. Zahlen-Eingänge gehören zu einer Einstellung und heißen wie sie (port_label in ngw.rs)
fn port_label(tx: &Texts, kind: &str, name: &str) -> String {
    let d = ngcalc::def(kind);
    match d.filter(|d| !d.inputs.iter().chain(&d.outputs).any(|p| p.name == name)).and_then(|d| d.params.iter().find(|q| q.key == name)) {
        // am Knoten ist wenig Platz: ohne „(mm, …)“
        Some(q) => param_label(tx, q).split(" (").next().unwrap_or_default().to_string(),
        None => tx.t(&format!("ng.port.{name}")),
    }
}

/// Zahlenfeld: rechnet wie die App (parseFloat, auf min/max begrenzt); None = unverändert
fn number_field(ui: &mut egui::Ui, q: &ParamDef, v: &Value) -> Option<f64> {
    let mut x = v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok())).unwrap_or(0.0);
    let step = q.step.unwrap_or(1.0);
    let mut dv = egui::DragValue::new(&mut x).speed(step * 0.1).max_decimals(4);
    if let (Some(a), Some(b)) = (q.min, q.max) {
        dv = dv.range(a..=b);
    } else if let Some(a) = q.min {
        dv = dv.range(a..=f64::MAX);
    }
    let r = ui.add(crate::calcnum::dv(dv));
    (r.changed() && x.is_finite()).then(|| x.max(q.min.unwrap_or(f64::NEG_INFINITY)).min(q.max.unwrap_or(f64::INFINITY)))
}

// ------------------------------------------------------------------ im Programm

/// Graph beim Öffnen: aus dem Projekt (gehört dazu), sonst der gemerkte, sonst Quelle → Ausgabe
pub fn initial_graph(project: &crate::project::Project, remembered: Option<&str>, seed: &mut u64) -> Graph {
    let from = project.data.get("nodeGraph").cloned().or_else(|| remembered.and_then(|r| serde_json::from_str::<Value>(r).ok())).filter(|v| !v.is_null());
    let g = from.map(|v| ngcalc::sanitize(&v)).unwrap_or_default();
    if g.nodes.is_empty() {
        ngcalc::recipe_graph("start", seed)
    } else {
        g
    }
}

impl crate::App {
    pub(crate) fn ng_open(&mut self) {
        let st = crate::settings::Settings::load();
        let store = crate::natstore::Store::load();
        let mut seed = now_ms() as u64 | 1;
        let g = initial_graph(&self.project, store.get(ngcalc::KEY), &mut seed);
        let own_raw = store.get(ngcalc::TPL_KEY).map(String::from).or_else(|| st.get(ngcalc::TPL_KEY));
        self.ex.ng = Some(NgWin::new(g, ngcalc::own_recipes(own_raw.as_deref()), seed));
    }

    /// Szene für ein Bild: Vorlage im offenen Fenster (lookscene.rs)
    pub(crate) fn ng_look(&mut self, tpl: &str) {
        if let Some(w) = self.ex.ng.as_mut() {
            let g = ngcalc::recipe_graph(tpl, &mut w.seed);
            w.load(g, "", &self.tx);
        }
    }

    fn ng_layers(&self) -> Vec<(String, String)> {
        self.project.data.get("laserLayers").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|l| Some((l.get("id")?.as_str()?.to_string(), l.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string()))).collect()
    }

    pub(crate) fn ng_eval(&mut self, w: &mut NgWin, force: bool) {
        if !w.needs_eval() {
            return;
        }
        let st = crate::settings::Settings::load();
        let mode = self.project.bed_mode(self.project.active).to_string();
        let margin = st.json("cnc_craft_stock_options").and_then(|v| v.get("margin").and_then(Value::as_f64)).filter(|m| m.is_finite() && *m >= 0.0).unwrap_or(2.0);
        let clear = |mem: &[&Value]| 2.0 * mem.iter().map(|s| crate::dupwin::tool_radius(&st, &mode, s)).fold(0.0, f64::max) + margin;
        let nest = crate::nestwin::Env { bed: self.project.bed, plate: crate::nestwin::plate(&st, &mode, self.project.active), clearance: &clear };
        let env = EvalEnv { layers: self.ng_layers().into_iter().map(|l| l.0).collect(), bed: self.project.shapes(), nest: &nest, wait: force };
        w.evaluate(&env, force);
    }

    pub(crate) fn ng_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.ng.take() else { return };
        self.ng_eval(&mut w, false);
        if w.needs_eval() {
            // wartet noch (kurze Pause nach der Eingabe oder Liste der Systemschriften)
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let layers = self.ng_layers();
        let act = w.ui(ctx, &self.tx, &layers, self.project.active);
        match act {
            Act::Close => {
                self.ng_remember(&mut w);
                return;
            }
            Act::Apply => {
                self.ng_eval(&mut w, true);
                self.ng_place(&mut w);
            }
            Act::Take(id) => {
                let sel: Vec<Value> = self.ed.selected(&self.project).into_iter().cloned().collect();
                if sel.is_empty() {
                    self.log(self.tx.t("ng.takeNone"));
                } else {
                    let f = ngcalc::fresh(&sel, w.seed());
                    w.take(&id, f);
                }
            }
            Act::Log(m) if !m.is_empty() => self.log(m),
            _ => {}
        }
        self.ng_remember(&mut w);
        self.ex.ng = Some(w);
    }

    /// Graph von außen (MCP) in den Knoten-Editor legen, damit der Nutzer ihn weiter ändern kann. Ein eigener Graph des
    /// Nutzers bleibt stehen: ersetzt wird nur der leere Startpunkt oder der zuletzt so eingelegte. true = eingelegt
    pub(crate) fn ng_adopt(&mut self, w: &mut NgWin, last: Option<&str>) -> bool {
        if self.ex.ng.is_some() {
            return false; // Fenster offen: nichts unter der Maus austauschen
        }
        let store = crate::natstore::Store::load();
        let mut seed = 1;
        let now = initial_graph(&self.project, store.get(ngcalc::KEY), &mut seed);
        if !ngcalc::is_default(&now) && last.is_none_or(|l| serde_json::to_string(&now).ok().as_deref() != Some(l)) {
            return false;
        }
        w.saved.clear();
        self.ng_remember(w);
        true
    }

    /// Graph merken: im Projekt (wenn mehr als der Startpunkt) und in trial-settings.json
    fn ng_remember(&mut self, w: &mut NgWin) {
        let Some(text) = w.take_changed_text() else { return };
        if ngcalc::is_default(&w.g) {
            self.project.data.remove("nodeGraph");
        } else if let Ok(v) = serde_json::to_value(&w.g) {
            self.project.data.insert("nodeGraph".into(), v);
        }
        let mut st = crate::natstore::Store::load();
        st.set(ngcalc::KEY, text);
        let _ = st.save();
    }

    /// Ergebnis der Ausgabe-Knoten aufs Bett legen (place in ngview.rs)
    pub(crate) fn ng_place(&mut self, w: &mut NgWin) {
        let outs: Vec<String> = w.g.nodes.iter().filter(|n| n.kind == "output").map(|n| n.id.clone()).collect();
        if outs.is_empty() {
            self.log(self.tx.t("ng.noOutput"));
            return;
        }
        let mut seed = *w.seed();
        let ready = ngcalc::place_outputs(&w.g, &w.res, &mut seed);
        *w.seed() = seed;
        // ein Rückgängig-Schritt über alle Betten (Kacheln landen auf anderen Betten, alte Ergebnisse gehen dort weg)
        let before = self.project.beds.clone();
        let here = self.project.active;
        let mut placed = 0usize;
        for (oid, add, beds) in ready {
            // vorheriges Ergebnis dieses Ausgabe-Knotens auf allen Betten entfernen
            for b in &mut self.project.beds {
                b.retain(|s| s.get("ngOut").and_then(|v| v.as_str()) != Some(oid.as_str()));
            }
            // Quellen „live“: Kopie auf den jetzigen Stand bringen
            let on_bed: Vec<Value> = self.project.shapes().to_vec();
            let mut fresh_seed = *w.seed();
            for n in w.g.nodes.iter_mut().filter(|n| n.kind == "source" && crate::shapes::truthy(n.params.get("live"))) {
                if let Some(list) = n.params.get("shapes").and_then(|v| v.as_array()).cloned() {
                    let next: Vec<Value> = list
                        .into_iter()
                        .map(|s| match on_bed.iter().find(|b| b.get("id").is_some() && b.get("id") == s.get("id")) {
                            Some(b) => {
                                let mut c = ngcalc::fresh(std::slice::from_ref(b), &mut fresh_seed).remove(0);
                                c["id"] = s["id"].clone();
                                c
                            }
                            None => s,
                        })
                        .collect();
                    n.params.insert("shapes".into(), json!(next));
                }
            }
            *w.seed() = fresh_seed;
            if w.g.node(&oid).is_some_and(|o| crate::shapes::truthy(o.params.get("removeSrc"))) {
                let ids: Vec<Value> = w.g.nodes.iter().filter(|n| n.kind == "source").flat_map(|n| n.params.get("shapes").and_then(|v| v.as_array()).cloned().unwrap_or_default()).filter_map(|s| s.get("id").cloned()).collect();
                self.project.shapes_mut().retain(|s| !s.get("id").is_some_and(|i| ids.contains(i)));
            }
            let start = self.project.shapes().len();
            self.project.shapes_mut().extend(add.iter().cloned());
            // Formen mit eigener Bett-Nummer (Kacheln) auf ihr Bett, fehlende Betten neu
            let mut by_bed: Vec<(i64, Vec<usize>)> = vec![];
            for (i, k) in beds.iter().enumerate() {
                match by_bed.iter_mut().find(|e| e.0 == *k) {
                    Some(e) => e.1.push(start + i),
                    None => by_bed.push((*k, vec![start + i])),
                }
            }
            let mut moved: Vec<(usize, Vec<Value>)> = vec![];
            for (k, idx) in by_bed.iter().filter(|e| e.0 != 0) {
                let sum = here as i64 + k;
                let target = if sum >= 0 && (sum as usize) < self.project.beds.len() { sum as usize } else { self.project.add_bed() };
                let ids: Vec<Value> = idx.iter().map(|&i| self.project.shapes()[i]["id"].clone()).collect();
                moved.push((target, ids));
            }
            for (target, ids) in moved {
                let idx: Vec<usize> = self.project.shapes().iter().enumerate().filter(|(_, s)| s.get("id").is_some_and(|i| ids.contains(i))).map(|(i, _)| i).collect();
                self.project.move_to_bed(&idx, target);
            }
            placed += add.len();
        }
        self.project.set_active(here);
        self.ed.sel = self.project.shapes().iter().enumerate().filter(|(_, s)| s.get("ngOut").and_then(|v| v.as_str()).is_some_and(|o| outs.iter().any(|x| x == o))).map(|(i, _)| i).collect();
        self.ed.record_beds(&mut self.project, before);
        let msg = if placed > 0 { self.tx.tv("ng.applied", &[("n", placed.to_string())]) } else { self.tx.t("ng.nothing") };
        self.log(msg);
        self.refresh(false);
    }
}

#[cfg(test)]
mod label_tests {
    use super::*;

    /// every port and setting of every node has a real text, never the bare key
    #[test]
    fn ports_and_settings_have_texts_in_every_language() {
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for d in ngcalc::defs() {
                for name in d.all_inputs().into_iter().map(|p| p.0).chain(d.outputs.iter().map(|p| p.name.clone())) {
                    let t = port_label(&tx, &d.kind, &name);
                    assert!(!t.is_empty() && !t.starts_with("ng."), "{l} {} {name}: {t}", d.kind);
                }
                // "data" (shapes taken from the bed) is never shown as a field
                for q in d.params.iter().filter(|q| !matches!(q.kind.as_str(), "button" | "data")) {
                    let t = param_label(&tx, q);
                    assert!(!t.is_empty() && !t.starts_with("ng."), "{l} {} {}: {t}", d.kind, q.key);
                }
            }
        }
    }
}
