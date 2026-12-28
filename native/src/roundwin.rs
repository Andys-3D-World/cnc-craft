//! KANTHOLZ RUND FRÄSEN (Extras → Zier-Fräsen, auch im Fenster „Gedrehter Stab“): Fenster zur Rechnung core/src/roundbar.rs.
//! Links Leiste, Rundstab und Fräser, rechts die Leiste in 3D nach jedem Durchgang. Das Programm geht wie beim 3D-Fräsen in die
//! Simulation, in eine Datei oder wird als Auftrag geladen – mit denselben Prüfungen, und gestartet wird erst dort von Hand.
//! Beim Laden wird die Drehachse des Programms auf diese Leiste gestellt, damit Simulation und Prüfung dazu passen.
use crate::gcode;
use crate::gens::{form, num, pick, stage};
use crate::jobtext::{ascii, js_number, js_string};
use crate::jsmath::to_fixed;
use crate::libdata;
use crate::meshview::{Item, MeshView, T};
use crate::reliefcam::{self as rc, GcCtx};
use crate::roundbar::{self as rb, Axis, Bad, Bar, Head, WAYS};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::App;
use eframe::egui;
use serde_json::{json, Value};

pub const KEY: &str = "cnc_craft_round_bar";

/// Werte im Fenster; Durchmesser und Radius des Fräsers kommen aus der Bibliothek
#[derive(Clone, Debug, PartialEq)]
pub struct Vals {
    pub bar: Bar,
    /// Kennung des Fräsers
    pub tool: Value,
}

pub fn defaults() -> Vals {
    Vals { bar: Bar { w: 40.0, h: 40.0, d: 38.0, start: 10.0, len: 300.0, tool: 6.0, flat: 6.0, step: 2.0, over: 2.4, way: "spiral".into() }, tool: Value::Null }
}

/// Fräser mit flacher Stirn: Schaftfräser, Radiusfräser, Planfräser. Eine Kugel ließe Rillen stehen
pub fn usable(tools: &[Value]) -> Vec<Value> {
    let ok = |t: &Value| matches!(libdata::text(t, "type"), "endmill" | "bullnose" | "facemill") && rc::cut_diameter(t) > 0.2 && flat(t) > 0.2;
    tools.iter().filter(|t| ok(t)).cloned().collect()
}
/// flacher Teil der Stirn
fn flat(t: &Value) -> f64 {
    let r = if libdata::text(t, "type") == "bullnose" { t.get("cornerR").and_then(Value::as_f64).unwrap_or(0.0).max(0.0) } else { 0.0 };
    rc::cut_diameter(t) - 2.0 * r
}

pub fn load(saved: Option<&str>, tools: &[Value]) -> Vals {
    let v: Value = saved.and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
    let mut o = defaults();
    let b = &mut o.bar;
    for (k, f) in [("w", &mut b.w), ("h", &mut b.h), ("d", &mut b.d), ("start", &mut b.start), ("len", &mut b.len), ("step", &mut b.step), ("over", &mut b.over)] {
        if let Some(x) = v[k].as_f64().filter(|x| x.is_finite()) {
            *f = x;
        }
    }
    if let Some(w) = v["way"].as_str().filter(|w| WAYS.contains(w)) {
        b.way = w.into();
    }
    let known = v["tool"].is_string().then(|| tools.iter().any(|t| t["id"] == v["tool"])).unwrap_or(false);
    let first = if known { v["tool"].clone() } else { first_tool(tools) };
    set_tool(&mut o, tools, first, !known);
    clamp(&mut o.bar);
    o
}
pub fn stored(o: &Vals) -> String {
    let b = &o.bar;
    json!({ "w": b.w, "h": b.h, "d": b.d, "start": b.start, "len": b.len, "step": b.step, "over": b.over, "way": b.way, "tool": o.tool }).to_string()
}

/// Vorschlag: der dickste Schaftfräser bis 10 mm, mit ihm geht es am schnellsten
fn first_tool(tools: &[Value]) -> Value {
    let size = |t: &&Value| rc::cut_diameter(t);
    let good = tools.iter().filter(|t| libdata::text(t, "type") != "facemill" && size(t) <= 10.0).max_by(|a, b| size(a).total_cmp(&size(b)));
    good.or(tools.first()).map_or(Value::Null, |t| t["id"].clone())
}

/// anderer Fräser: seine Maße, und mit `fresh` auch Zustellung und Versatz aus der Bibliothek
fn set_tool(o: &mut Vals, tools: &[Value], id: Value, fresh: bool) {
    if let Some(t) = tools.iter().find(|t| t["id"] == id) {
        (o.bar.tool, o.bar.flat) = (rc::cut_diameter(t), flat(t));
        if fresh {
            o.bar.step = t.get("stepZ").and_then(Value::as_f64).filter(|v| *v > 0.0).unwrap_or(1.0);
            o.bar.over = (o.bar.flat * 4.0).round() / 10.0;
        }
    }
    o.tool = id;
}

fn clamp(b: &mut Bar) {
    for (v, lo, hi) in [(&mut b.w, 5.0, 400.0), (&mut b.h, 5.0, 400.0), (&mut b.d, 3.0, 400.0), (&mut b.start, 0.0, 3000.0), (&mut b.len, 5.0, 3000.0), (&mut b.step, 0.2, 20.0)] {
        *v = v.clamp(lo, hi);
    }
    // feiner als ein Zehntel des Fräsers bringt nichts, gröber als vier Fünftel lässt etwas stehen
    b.over = b.over.clamp((b.tool * 0.1).min(b.flat * 0.8), b.flat * 0.8);
}

/// Drehachse, wie sie für diese Leiste eingestellt sein muss: rund mit derselben Höhe über der Achse (Z 0 oben auf der Leiste
/// bleibt gleich). Nicht „eckig“: Dort fräst die Simulation Seite für Seite und kann nicht drehen, während gefräst wird – sie
/// zeigte ein falsches Teil und eine Kollision, die es nicht gibt. Rund fehlen im Bild nur die Ecken
pub fn axis_patch(b: &Bar) -> Value {
    json!({ "on": true, "kind": "chuck", "shape": "round", "diameter": b.h })
}

/// eine Stelle nach dem Komma, ohne „.0“
fn mm(v: f64) -> String {
    to_fixed(v, 1).trim_end_matches(".0").to_string()
}

/// Angaben und Hinweise unter dem Bild; false = so lässt es sich nicht fräsen
pub fn notes(tx: &Texts, b: &Bar, feed: f64, passes: &[rb::Pass], on: bool) -> (Vec<String>, Vec<String>, bool) {
    match b.check() {
        Some(Bad::Thick) => return (vec![], vec![tx.tv("rnd.thick", &[("d", mm(b.d)), ("m", mm(b.w.min(b.h)))])], false),
        Some(Bad::Short) => return (vec![], vec![tx.tv("rnd.short", &[("d", mm(b.tool))])], false),
        None => {}
    }
    let min = rb::minutes(passes, feed).ceil().max(1.0);
    let [x0, x1] = [b.start, b.start + b.len];
    let mut info = vec![
        tx.tv("rnd.info", &[("n", b.levels().len().to_string()), ("c", mm(2.0 * b.corner())), ("d", mm(b.d)), ("min", mm(min))]),
        tx.tv("rnd.zero", &[("z", to_fixed(b.d / 2.0 - b.zero(), 2))]),
        tx.tv("rnd.room", &[("a", mm(x0)), ("b", mm(x1)), ("s", mm(b.safe_z())), ("t", mm(b.corner() - b.d / 2.0))]),
    ];
    if b.way == "along" {
        info.push(tx.tv("rnd.facet", &[("h", to_fixed(b.facet(), 2))]));
    } else {
        info.push(tx.tv("rnd.turns", &[("n", b.turns().to_string())]));
    }
    let mut warn = vec![];
    if b.len > 12.0 * b.d {
        warn.push(tx.t("twr.long"));
    }
    if b.start < 5.0 {
        warn.push(tx.t("rnd.chuck"));
    }
    if !on {
        warn.push(tx.t("rnd.axisOff"));
    }
    (info, warn, true)
}

/// Das Programm: Kommentare zur Drehachse wie bei jedem Auftrag, eigene Zeilen und Spindel wie beim 3D-Fräsen
pub fn program(o: &Vals, tools: &[Value], all: &[Value], st: &Settings, g: &GcCtx, tx: &Texts) -> Option<String> {
    let t = tools.iter().find(|t| t["id"] == o.tool)?;
    if o.bar.check().is_some() {
        return None;
    }
    let mut rot = crate::rpjob::rotary_load(st);
    let own = rot["axis"] == "a";
    crate::rpjob::rotary_set(&mut rot, axis_patch(&o.bar).as_object()?);
    let mut st = st.clone();
    st.set("cnc_craft_rotary", rot.to_string());
    let step = crate::gcodesteps::Rotary::load(&st).step(false, tx);
    let say = |k: &str| ascii(&tx.gc_raw(k));
    let n = |k: &str, d: f64| t.get(k).and_then(Value::as_f64).filter(|v| *v > 0.0).unwrap_or(d);
    let (name, dia) = (ascii(&t.get("name").map(js_string).unwrap_or_default()), to_fixed(n("diameter", o.bar.tool), 1));
    let fill = |k: &str, i: &str| say(k).replace("{i}", i).replace("{name}", &name).replace("{d}", &dia);
    let num = all.iter().position(|x| x["id"] == o.tool).map_or(1, |i| i + 1);
    let head = Head {
        title: ascii(&tx.gc_tv("rnd.gcHead", &[("w", mm(o.bar.w)), ("h", mm(o.bar.h)), ("d", mm(o.bar.d))])),
        notes: step["head"].as_array()?.iter().map(js_string).collect(),
        tool: fill("gc.tool", "1"),
        feed: n("feedrate", 600.0),
        plunge: n("plungeFeed", crate::photocalc::DEFAULT_PLUNGE),
        rpm: n("rpm", 10000.0),
        spindle: g.spindle,
        load: if g.table { format!("{}({})", (g.change)(num, g.table, g.foreign), fill("gc.toolLoad", "1")) } else { String::new() },
        t: &say,
    };
    let ax = Axis { a: own, mm_per_rot: js_number(rot.get("mmPerRot")), along_y: rot["along"] == "y", reverse: rot["reverse"] == json!(true) };
    Some(rc::with_own(rb::gcode(&o.bar, &ax, &head), g, tx))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    None,
    Close,
    Load,
    Save,
    Sim,
    /// fertig gefräst: Drehachse auf den Rundstab stellen
    Done,
}

type Shown = (Bar, usize, Vec<T>);

pub struct RoundWin {
    pub o: Vals,
    /// brauchbare Fräser, ganze Bibliothek (für die Nummer)
    tools: Vec<Value>,
    all: Vec<Value>,
    /// so viele Durchgänge zeigt das Bild; None = alle
    show: Option<usize>,
    view: MeshView,
    mesh: Option<Shown>,
    passes: Option<(Bar, Vec<rb::Pass>)>,
}

impl RoundWin {
    pub fn new(o: Vals, tools: Vec<Value>, all: Vec<Value>) -> Self {
        RoundWin { o, tools, all, show: None, view: MeshView::default(), mesh: None, passes: None }
    }
    fn feed(&self) -> f64 {
        self.tools.iter().find(|t| t["id"] == self.o.tool).and_then(|t| t.get("feedrate")).and_then(Value::as_f64).filter(|v| *v > 0.0).unwrap_or(600.0)
    }

    fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts) {
        let b = &mut self.o.bar;
        form::card_named(ui, tx.t("rnd.sec.blank"), "roundBar");
        let square = b.w == b.h;
        if num(ui, tx.t("rnd.w"), &mut b.w, 5.0, 400.0, 0.5, "mm") && square {
            b.h = b.w; // quadratische Leisten bleiben quadratisch
        }
        num(ui, tx.t("rnd.h"), &mut b.h, 5.0, 400.0, 0.5, "mm");
        form::card_named(ui, tx.t("rnd.sec.bar"), "circle");
        num(ui, tx.t("rnd.d"), &mut b.d, 3.0, 400.0, 0.5, "mm");
        num(ui, tx.t("rnd.start"), &mut b.start, 0.0, 3000.0, 1.0, "mm");
        num(ui, tx.t("rnd.len"), &mut b.len, 5.0, 3000.0, 1.0, "mm");
        form::card_named(ui, tx.t("rnd.sec.mill"), "gcode");
        let opts: Vec<(String, String)> = self.tools.iter().filter_map(|t| Some((t["id"].as_str()?.to_string(), format!("{} · Ø{}", crate::simtab::clean_line(libdata::text(t, "name")), js_string(&t["diameter"]))))).collect();
        let mut id = self.o.tool.as_str().unwrap_or("").to_string();
        ui.label(tx.t("rnd.tool"));
        let shown = opts.iter().find(|x| x.0 == id).map(|x| x.1.clone()).unwrap_or_default();
        form::right(ui, |ui| {
            crate::controls::combo("rnd-tool").width(form::COL - 12.0).selected_text(shown).truncate().show_ui(ui, |ui| {
                for (k, t) in &opts {
                    ui.selectable_value(&mut id, k.clone(), t);
                }
            })
        });
        ui.end_row();
        if Some(id.as_str()) != self.o.tool.as_str() {
            set_tool(&mut self.o, &self.tools, json!(id), true);
        }
        let b = &mut self.o.bar;
        num(ui, tx.t("rnd.step"), &mut b.step, 0.2, 20.0, 0.1, "mm");
        num(ui, tx.t("rnd.over"), &mut b.over, 0.05, b.flat * 0.8, 0.1, "mm");
        pick(ui, tx, "rnd-way", tx.t("rnd.way"), &mut b.way, &WAYS, "rnd.way.");
        form::card_named(ui, tx.t("rnd.sec.view"), "view3d");
        let n = b.levels().len().min(9999);
        let mut k = self.show.map_or(n, |s| s.min(n)) as f64;
        if num(ui, tx.t("rnd.after"), &mut k, 0.0, n as f64, 1.0, "") {
            let k = k.round() as usize;
            self.show = (k < n).then_some(k);
        }
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts, on: bool, mat: &str) -> Act {
        let (mut act, mut open, mut good) = (Act::None, true, false);
        crate::gens::big_window(ctx, tx.t("rnd.title"), "roundBar", &mut open, |ui, body_h| {
            crate::gens::two_sides(
                ui,
                "roundBar",
                body_h,
                Some(tx.t("rnd.desc")),
                self,
                |w, ui| w.fields(ui, tx),
                |w, ui| {
                    let mut b = w.o.bar.clone();
                    clamp(&mut b);
                    if w.passes.as_ref().is_none_or(|p| p.0 != b) {
                        let list = if b.check().is_none() { b.passes() } else { vec![] };
                        w.passes = Some((b.clone(), list));
                    }
                    let list = w.passes.as_ref().map_or(&[][..], |p| &p.1);
                    let (info, warn, ok) = notes(tx, &b, w.feed(), list, on);
                    good = ok;
                    let notes = stage::Notes::new(ui, &info, &warn, tx.t("twr.hint"));
                    let size = egui::vec2(ui.available_width(), notes.room(ui));
                    let k = if ok { w.show.unwrap_or(usize::MAX) } else { 0 };
                    if w.mesh.as_ref().is_none_or(|m| m.0 != b || m.1 != k) {
                        let tris = b.mesh(k);
                        w.mesh = Some((b.clone(), k, tris));
                    }
                    let big = b.corner();
                    let look = crate::matlook::look(mat, 2, big, big, big, big);
                    if let Some((_, _, tris)) = &w.mesh {
                        w.view.ui(ui, size, &[Item { tris, color: [0.86, 0.71, 0.5], look }], &[]);
                    }
                    ui.add_space(10.0);
                    notes.show(ui);
                },
            );
            let (c, ok) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &tx.t("c3d.load"), good, |ui| {
                if crate::pagelook::button(ui, &tx.t("nat.c3d.sim"), false, false, good).on_hover_text(tx.t("nat.c3d.simTip")).clicked() {
                    act = Act::Sim;
                }
                if crate::pagelook::button(ui, &tx.t("c3d.save"), false, false, good).clicked() {
                    act = Act::Save;
                }
                if crate::pagelook::button(ui, &tx.t("rnd.done"), false, false, good).on_hover_text(tx.tv("rnd.doneTip", &[("d", mm(self.o.bar.d))])).clicked() {
                    act = Act::Done;
                }
            });
            if ok {
                act = Act::Load;
            }
            if c {
                act = Act::Close;
            }
        });
        if !open || (act == Act::None && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            act = Act::Close;
        }
        act
    }
}

impl App {
    /// `like`: Durchmesser und Länge aus dem Fenster „Gedrehter Stab“
    pub(crate) fn round_open(&mut self, like: Option<[f64; 2]>) {
        if self.lathe_bed() || self.project.machine_mode(self.project.active) != "mill" {
            return self.log(self.tx.t("deco.onlyMill"));
        }
        let st = Settings::load();
        let all = gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_now();
        let tools = usable(&all);
        if tools.is_empty() {
            return self.log(self.tx.t("rnd.noTool"));
        }
        let mut o = load(st.get(KEY).as_deref(), &tools);
        if let Some([d, len]) = like {
            (o.bar.d, o.bar.len) = (d, len);
            // Leiste mindestens so dick wie der Stab
            (o.bar.w, o.bar.h) = (o.bar.w.max(d), o.bar.h.max(d));
            clamp(&mut o.bar);
        }
        self.ex.round = Some(RoundWin::new(o, tools, all));
    }

    /// Drehachse des Programms umstellen (nur die Einstellung, an die Maschine geht nichts)
    fn round_axis(&mut self, patch: Value) {
        let mut v = crate::rpjob::rotary_load(&Settings::load());
        if let Some(p) = patch.as_object() {
            crate::rpjob::rotary_set(&mut v, p);
        }
        crate::rpanel::store_keys(self, &[("cnc_craft_rotary", v.to_string())]);
    }

    fn round_text(&self, w: &RoundWin, st: &Settings, table: bool, foreign: bool) -> Option<String> {
        let job = gcode::Job { project: &self.project, settings: st, tx: &self.tx, grbl: None };
        let change = |n: usize, t: bool, f: bool| job.tool_change(n, t, f);
        let spindle = if st.get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
        let (own, mill) = (st.get("cnc_craft_gcode_lines"), st.get("cnc_craft_mill_spindle"));
        let g = GcCtx { table, foreign, spindle, own: own.as_deref(), mill_spindle: mill.as_deref(), change: &change };
        program(&w.o, &w.tools, &w.all, st, &g, &self.tx)
    }

    pub(crate) fn round_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.round.take() else { return };
        let st = Settings::load();
        let rot = crate::rpjob::rotary_load(&st);
        let act = w.ui(ctx, &self.tx, rot["on"] == json!(true), &crate::modelwin::view_mat(&st));
        if act == Act::None {
            self.ex.round = Some(w);
            return;
        }
        clamp(&mut w.o.bar);
        let mut own = crate::natstore::Store::load();
        own.set(KEY, stored(&w.o));
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
        let name = self.tx.tv("rnd.name", &[("d", mm(w.o.bar.d))]);
        let patch = axis_patch(&w.o.bar);
        match act {
            Act::Close => return,
            // während ein Auftrag läuft, bleibt auch die Drehachse, wie sie ist
            Act::Load | Act::Done if self.link.has_job() || self.plot.sending() => self.log(self.tx.t("pnl.jobRuns")),
            Act::Load | Act::Sim => {
                if let Some(text) = self.round_text(&w, &st, false, false) {
                    self.round_axis(patch);
                    if act == Act::Sim {
                        self.sim_load_text(&name, text);
                        self.st.page = crate::shell::Page::Sim;
                    } else if self.load_text_job(&name, &text) {
                        self.log(self.tx.t("rnd.loaded"));
                    }
                    return;
                }
            }
            Act::Save => {
                let post = gcode::ActivePost::of(&st, true);
                if let Some(text) = self.round_text(&w, &st, post.rewrite() && post.tool_table, post.rewrite()) {
                    self.save_posted(&text, &post, "round-bar.gcode");
                }
            }
            Act::Done => {
                self.round_axis(json!({ "on": true, "shape": "round", "diameter": w.o.bar.d }));
                self.log(self.tx.tv("rnd.doneLog", &[("d", mm(w.o.bar.d))]));
                return;
            }
            Act::None => {}
        }
        self.ex.round = Some(w);
    }

    /// nur für Bilder (pagelook.rs): „3“ = nach drei Durchgängen, „sim“ = in der Simulation
    pub(crate) fn look_round(&mut self, what: &str) {
        self.round_open(None);
        let Some(w) = &mut self.ex.round else { return };
        w.show = what.parse().ok();
        if what == "along" {
            w.o.bar.way = what.into();
        }
        if what == "sim" {
            let Some(w) = self.ex.round.take() else { return };
            let st = Settings::load();
            if let Some(text) = self.round_text(&w, &st, false, false) {
                self.round_axis(axis_patch(&w.o.bar));
                self.sim_load_text("round", text);
                self.st.page = crate::shell::Page::Sim;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> Vec<Value> {
        vec![
            json!({ "id": "b3", "name": "Ball 3", "type": "ball", "diameter": 3, "stepZ": 1 }),
            json!({ "id": "e6", "name": "Flat (6)", "type": "endmill", "diameter": 6, "stepZ": 2, "feedrate": 1500, "plungeFeed": 400, "rpm": 16000 }),
            json!({ "id": "r8", "name": "Radius 8", "type": "bullnose", "diameter": 8, "cornerR": 1, "stepZ": 1.5 }),
            json!({ "id": "v", "name": "V", "type": "vbit", "diameter": 8, "angle": 60 }),
        ]
    }
    fn settings(rot: &str) -> Settings {
        Settings::from_map([("cnc_craft_rotary".to_string(), rot.to_string())].into_iter().collect())
    }

    #[test]
    fn values_are_stored_and_only_flat_cutters_are_offered() {
        let t = usable(&tools());
        assert_eq!(t.iter().map(|t| t["id"].as_str().unwrap()).collect::<Vec<_>>(), ["e6", "r8"]);
        let o = load(None, &t);
        assert_eq!((o.tool.as_str(), o.bar.tool, o.bar.flat, o.bar.step, o.bar.over), (Some("r8"), 8.0, 6.0, 1.5, 2.4));
        assert_eq!(first_tool(&[json!({ "id": "big", "type": "endmill", "diameter": 20 })]), "big");
        let o = load(Some(r#"{"tool":"e6"}"#), &t);
        assert_eq!((o.tool.as_str(), o.bar.tool, o.bar.step), (Some("e6"), 6.0, 2.0));
        let mut p = o.clone();
        (p.bar.w, p.bar.way, p.bar.step) = (50.0, "along".into(), 1.25);
        assert_eq!(load(Some(&stored(&p)), &t), p);
        set_tool(&mut p, &t, json!("r8"), true);
        assert_eq!((p.bar.tool, p.bar.flat, p.bar.step, p.bar.over), (8.0, 6.0, 1.5, 2.4));
        // gelöschtes Werkzeug, kaputte Zahlen
        let q = load(Some(r#"{"tool":"gone","step":-4,"over":900,"way":"up","w":"x"}"#), &t);
        assert_eq!((q.tool.as_str(), q.bar.step, q.bar.over, q.bar.way.as_str(), q.bar.w), (Some("r8"), 1.5, 2.4, "spiral", 40.0));
    }

    #[test]
    fn hints_in_every_language() {
        let t = usable(&tools());
        let o = load(None, &t);
        for lang in ["de", "en", "fr", "es", "it", "nl", "pl", "zh"] {
            let tx = Texts::new(lang);
            let say = |b: &Bar, on| notes(&tx, b, 1500.0, &b.passes(), on);
            let (info, warn, ok) = say(&o.bar, true);
            assert!(ok && warn.is_empty() && info.len() == 4 && info[0].contains("56.6") && info[1].contains("-1.00"), "{lang} {info:?} {warn:?}");
            let (info, warn, ok) = say(&Bar { way: "along".into(), start: 0.0, len: 900.0, ..o.bar.clone() }, false);
            assert!(ok && info.len() == 4 && warn.len() == 3, "{lang} {warn:?}");
            assert!(!say(&Bar { d: 41.0, ..o.bar.clone() }, true).2 && !say(&Bar { len: 5.0, ..o.bar.clone() }, true).2);
        }
    }

    /// der ganze Weg: Fenster → Programm → Prüfung des G-Codes → Simulation an der eckigen Leiste
    #[test]
    fn the_program_passes_the_checks() {
        let all = tools();
        let t = usable(&all);
        let tx = Texts::new("de");
        let change = |n: usize, _: bool, _: bool| format!("M6 T{n} ");
        let g = GcCtx { table: false, foreign: false, spindle: "M3", own: Some(r#"{"mill":{"start":"M7","end":"M9"}}"#), mill_spindle: None, change: &change };
        for way in WAYS {
            let mut o = load(None, &t);
            o.bar = Bar { len: 80.0, way: way.into(), ..o.bar };
            let st = settings(r#"{"on":false,"axis":"a","shape":"round","diameter":20}"#);
            let text = program(&o, &t, &all, &st, &g, &tx).unwrap();
            assert!(text.starts_with("(Drehachse: Ø 40.00 mm") || text.starts_with("(Drehachse: O 40.00 mm") || text.starts_with("(Drehachse:"), "{}", &text[..80]);
            assert!(text.is_ascii() && !text.contains("Flat (6)"), "brackets of the name in a comment");
            let found = crate::gcodelint::lint_gcode(&text, &serde_json::from_value(json!({ "kind": "mill" })).unwrap());
            assert_eq!(found, json!([]), "{way}");
            // die Simulation rechnet Z 0 = halbe Höhe der Leiste über der Achse
            let mut rot = crate::rpjob::rotary_load(&st);
            crate::rpjob::rotary_set(&mut rot, axis_patch(&o.bar).as_object().unwrap());
            let plan = crate::simmatview::rot_plan(&rot, "mill", true).unwrap();
            assert_eq!(plan.r, 20.0);
            // mit Werkzeugtabelle steht die Nummer aus der Bibliothek davor
            let table = program(&o, &t, &all, &st, &GcCtx { table: true, foreign: true, spindle: "M4", own: None, mill_spindle: None, change: &change }, &tx).unwrap();
            assert!(table.contains("M6 T3 (") && table.contains("M4 S10000"), "{}", &table[..600]);
        }
        // Y-Anschluss, Achse entlang Y: gedreht wird mit X
        let o = load(None, &t);
        let st = settings(r#"{"on":true,"axis":"y","along":"y","mmPerRot":100}"#);
        let text = program(&o, &t, &all, &st, &g, &tx).unwrap();
        assert!(!text.lines().any(|l| l.starts_with('G') && l.split('(').next().unwrap().contains(" A")));
        assert!(text.contains("X-100 ") && text.contains("Y13"), "{}", &text[..900]);
    }
}
