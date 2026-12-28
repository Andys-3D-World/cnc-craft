//! ZAHNRAD-GENERATOR ALS egui-FENSTER (Probestück): dieselben Felder, Grenzen, Texte und Hinweise wie das Leptos-Fenster
//! (src-ui/gear.rs), dieselbe Rechnung (geargen::build). „Aufs Bett“ legt die Teile nebeneinander in die Mitte des Betts,
//! wie gear_place in src-ui/gens3.rs (Außenring „außen“, Löcher „innen“, je Teil eine Gruppe).
//!
//! `notes` ist eine Abschrift von notes() in src-ui/gear.rs – wird das Probestück zum Programm, kommt sie an EINE Stelle.
use crate::geargen::{belt_pitch, build, key_for, Opts, CHAINS};
use crate::jsmath::{js_num, to_fixed};
use crate::project::MM_TO_PX;
use crate::shapes::update_polyline_bounds;
use crate::gens::stamp;
use crate::texts::Texts;
use std::rc::Rc;
use eframe::egui;
use serde_json::{json, Value};
use std::f64::consts::PI;

pub const KINDS: [&str; 6] = ["spur", "ring", "planet", "rack", "pulley", "sprocket"];
const BELT_PROFILES: [&str; 4] = ["gt2", "htd3m", "htd5m", "t5"];
const BORE_KINDS: [&str; 4] = ["none", "round", "key", "dflat"];
pub const STORE_KEY: &str = "gear";

/// Vorgaben (gear_def in src-ui/gens3.rs)
pub fn defaults() -> Opts {
    Opts {
        kind: "spur".into(),
        teeth: 20.0,
        module: 2.0,
        pressure_angle: 20.0,
        backlash: 0.1,
        shift: 0.0,
        bore: "round".into(),
        bore_d: 8.0,
        key_auto: true,
        key_w: 3.0,
        key_depth: 1.4,
        flat: 4.5,
        holes: 0.0,
        pair: false,
        teeth2: 40.0,
        rack_back: 6.0,
        belt: "gt2".into(),
        flanges: false,
        chain: "08B".into(),
        rim: 10.0,
        ring_hole: 4.0,
        planets: 3.0,
    }
}

/// gespeicherte Werte, unbekannte oder kaputte Angaben → Vorgabe (wie gear_load)
pub fn load(s: Option<String>) -> Opts {
    let mut o = defaults();
    let Some(v) = s.and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { return o };
    let num = |k: &str, d: f64| v.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite()).unwrap_or(d);
    let one_of = |k: &str, list: &[&str], d: &str| v.get(k).and_then(|x| x.as_str()).filter(|x| list.contains(x)).unwrap_or(d).to_string();
    let flag = |k: &str, d: bool| v.get(k).and_then(|x| x.as_bool()).unwrap_or(d);
    o.teeth = num("teeth", o.teeth);
    o.module = num("module", o.module);
    o.pressure_angle = num("pressureAngle", o.pressure_angle);
    o.backlash = num("backlash", o.backlash);
    o.shift = num("shift", o.shift);
    o.bore_d = num("boreD", o.bore_d);
    o.key_w = num("keyW", o.key_w);
    o.key_depth = num("keyDepth", o.key_depth);
    o.flat = num("flat", o.flat);
    o.holes = num("holes", o.holes);
    o.teeth2 = num("teeth2", o.teeth2);
    o.rack_back = num("rackBack", o.rack_back);
    o.rim = num("rim", o.rim);
    o.ring_hole = num("ringHole", o.ring_hole);
    o.planets = num("planets", o.planets);
    o.key_auto = flag("keyAuto", o.key_auto);
    o.pair = flag("pair", o.pair);
    o.flanges = flag("flanges", o.flanges);
    o.kind = one_of("kind", &KINDS, &o.kind);
    o.bore = one_of("bore", &BORE_KINDS, &o.bore);
    o.belt = one_of("belt", &BELT_PROFILES, &o.belt);
    let chains: Vec<&str> = CHAINS.iter().map(|c| c.0).collect();
    o.chain = one_of("chain", &chains, &o.chain);
    o
}

/// Grenzen wie read() in src-ui/gear.rs (Zahnzahlen und Löcher ganzzahlig)
pub fn clamp(o: &Opts) -> Opts {
    let c = |v: f64, d: f64, lo: f64, hi: f64| if v.is_finite() { v.clamp(lo, hi) } else { d };
    Opts {
        rack_back: c(o.rack_back, 6.0, 1.0, 200.0),
        teeth: c(o.teeth, 20.0, 6.0, 300.0).round(),
        module: c(o.module, 2.0, 0.2, 50.0),
        pressure_angle: c(o.pressure_angle, 20.0, 10.0, 35.0),
        backlash: c(o.backlash, 0.1, 0.0, 5.0),
        shift: c(o.shift, 0.0, -1.0, 1.5),
        bore_d: c(o.bore_d, 8.0, 1.0, 500.0),
        key_w: c(o.key_w, 3.0, 0.5, 100.0),
        key_depth: c(o.key_depth, 1.4, 0.2, 50.0),
        flat: c(o.flat, 4.5, 0.5, 500.0),
        holes: c(o.holes, 0.0, 0.0, 12.0).round(),
        teeth2: c(o.teeth2, 40.0, 6.0, 300.0).round(),
        rim: c(o.rim, 10.0, 2.0, 200.0),
        ring_hole: c(o.ring_hole, 4.0, 1.0, 50.0),
        planets: c(o.planets, 3.0, 2.0, 6.0).round(),
        ..o.clone()
    }
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
/// String(Number(v.toFixed(n))) (fix in src-ui/dlg.rs)
fn fix(v: f64, k: usize) -> String {
    let r: f64 = to_fixed(v, k).parse().unwrap_or(v);
    let s = format!("{r}");
    if s == "-0" { "0".into() } else { s }
}
fn f(v: f64) -> String {
    fix(v, 2)
}

pub struct Ctx {
    pub mill: bool,
    pub tool: Option<f64>,
    /// Art des Betts („laser“, „plasma“, „plotter“ …): Plasma und Plotter legen Symbole als Ausschnitt an
    pub mode: String,
    pub bed: [f64; 2],
}

/// Info und Hinweise (Abschrift von notes() in src-ui/gear.rs)
pub fn notes(tx: &Texts, o: &Opts, fx: &Value, ctx: &Ctx) -> (Vec<String>, Vec<String>) {
    let din = if o.bore == "key" && o.key_auto { key_for(o.bore_d) } else { None };
    let (mut info, mut warn) = (Vec::<String>::new(), Vec::<String>::new());
    let key_info = |info: &mut Vec<String>| {
        if fx["key"].is_object() {
            let mut s = tx.tv("gear.keyInfo", &[("b", f(n(&fx["key"]["b"]))), ("t2", f(n(&fx["key"]["t2"])))]);
            if let Some(k) = din {
                s.push(' ');
                s.push_str(&tx.tv("gear.keyNote", &[("h", f(k.h))]));
            }
            info.push(s);
        }
    };
    let wheel_notes = |info: &mut Vec<String>, warn: &mut Vec<String>| {
        key_info(info);
        if fx["boreTooClose"].as_bool() == Some(true) {
            warn.push(tx.t("gear.warnBore"));
        }
        if fx["holesMissing"].as_bool() == Some(true) {
            warn.push(tx.t("gear.warnHoles"));
        }
    };
    if fx["spur"].is_object() {
        let s = &fx["spur"];
        let g1 = &s["dims"][0];
        info.push(tx.tv("gear.info", &[("d", f(n(&g1["d"]))), ("da", f(n(&g1["da"]))), ("df", f(n(&g1["df"]))), ("p", f(n(&g1["p"])))]));
        if s["dims"][1].is_object() {
            let g2 = &s["dims"][1];
            info.push(tx.tv("gear.info2", &[("z", js_num(n(&g2["z"]))), ("d", f(n(&g2["d"]))), ("a", f(n(&s["centerDist"]))), ("i", fix(n(&g2["z"]) / n(&g1["z"]), 3))]));
        }
        key_info(&mut info);
        let x = fix(n(&s["undercutX"]).max(0.0), 2);
        for w in s["warnings"].as_array().into_iter().flatten() {
            if let Some(k) = w.as_str() {
                warn.push(tx.tv(k, &[("x", x.clone())]));
            }
        }
    } else {
        if o.bore == "key" && o.key_auto && din.is_none() {
            warn.push(tx.t("gear.warnNoDin"));
        }
        if fx["ring"].is_object() {
            ring_notes(tx, o, fx, &mut info, &mut warn);
            wheel_notes(&mut info, &mut warn);
        }
        if fx["rack"].is_object() {
            let r = &fx["rack"];
            info.push(tx.tv("gear.rackInfo", &[("l", fix(n(&r["length"]), 1)), ("h", fix(n(&r["height"]), 1)), ("p", f(PI * o.module))]));
            if r["pinion"].is_object() {
                let pin = &r["pinion"];
                let z = n(&pin["z"]);
                info.push(tx.tv("gear.pinionInfo", &[("z", js_num(z)), ("d", f(o.module * z)), ("h", f(n(&pin["h"])))]));
                wheel_notes(&mut info, &mut warn);
                if z < 17.0 {
                    warn.push(tx.t("gear.warnUndercutPinion"));
                }
            }
        } else if fx["pulley"].is_object() {
            let p = &fx["pulley"];
            let od = n(&p["od"]);
            info.push(tx.tv("gear.pulleyInfo", &[("od", f(od)), ("d", f(n(&p["d"]))), ("p", f(belt_pitch(&o.belt).unwrap_or(f64::NAN)))]));
            if o.flanges {
                info.push(tx.tv("gear.flangeInfo", &[("d", f(od + 4.0))]));
            }
            wheel_notes(&mut info, &mut warn);
            info.push(tx.t("gear.pulleyNote"));
        } else if fx["sprocket"].is_object() {
            let sp = &fx["sprocket"];
            let ch = CHAINS.iter().find(|c| c.0 == o.chain).unwrap_or(&CHAINS[0]);
            info.push(tx.tv("gear.sprocketInfo", &[("d", f(n(&sp["D"]))), ("da", f(n(&sp["da"]))), ("df", f(n(&sp["df"]))), ("p", fix(ch.1, 3)), ("d1", f(ch.2))]));
            wheel_notes(&mut info, &mut warn);
        }
    }
    if ctx.mill {
        let wheel = !matches!(o.kind.as_str(), "rack" | "ring") || o.pair;
        let gap = n(&fx["minGap"]);
        if let Some(tool) = ctx.tool {
            if tool > gap {
                warn.push(tx.tv("gear.warnTool", &[("gap", f(gap)), ("tool", f(tool))]));
            }
        }
        warn.push(tx.t(if o.bore == "key" && wheel { "gear.millNoteKey" } else { "gear.millNote" }));
    }
    (info, warn)
}

/// Hohlrad und Planetengetriebe (ringgear.rs)
fn ring_notes(tx: &Texts, o: &Opts, fx: &Value, info: &mut Vec<String>, warn: &mut Vec<String>) {
    let r = &fx["ring"];
    let z = n(&r["z"]);
    let clash = |v: &Value| (n(v) > CLASH).then(|| tx.tv("gear.warnClash", &[("v", f(n(v).max(0.01)))]));
    info.push(tx.tv("gear.ringInfo", &[("z", js_num(z)), ("d", f(n(&r["d"]))), ("i", f(n(&r["tip"]))), ("od", f(n(&r["od"])))]));
    if r["pinion"].is_object() {
        let p = &r["pinion"];
        info.push(tx.tv("gear.ringPair", &[("z", js_num(n(&p["z"]))), ("a", f(n(&p["a"]))), ("i", fix(z / n(&p["z"]), 3))]));
        warn.extend(clash(&p["clash"]));
        if n(&p["z"]) < 17.0 {
            warn.push(tx.t("gear.warnUndercutPinion"));
        }
    }
    if r["tooBig"].as_bool() == Some(true) {
        warn.push(tx.t("gear.warnBig"));
    }
    let p = &fx["planet"];
    if p.is_object() {
        let k = js_num(n(&p["n"]));
        info.push(tx.tv("gear.planetInfo", &[("i", fix(n(&p["ratio"]), 2)), ("d", f(n(&p["axes"])))]));
        info.push(tx.t("gear.planetNote"));
        if p["even"].as_bool() != Some(true) {
            warn.push(tx.tv("gear.warnEven", &[("n", k), ("s", js_num(n(&p["sun"]) + z))]));
        }
        if n(&p["free"]) < 0.5 {
            warn.push(tx.t("gear.warnTouch"));
        }
        warn.extend(clash(&p["clash"]));
        if n(&p["sun"]).min(n(&p["z"])) < 17.0 {
            warn.push(tx.t("gear.warnFew"));
        }
    }
    if r["cut"].as_bool() == Some(true) {
        info.push(tx.t("gear.ringCut"));
    }
    if r["fits"].as_bool() == Some(false) {
        warn.push(tx.tv("gear.warnRim", &[("w", f(o.ring_hole + 4.0))]));
    }
}
/// so weit dürfen sich die Zähne in der Rechnung überschneiden (mm): das ist die Feinheit der Kurven
const CLASH: f64 = 0.03;

/// Number(v.toFixed(k)) als Text wie String(number) in JavaScript
fn fixn(v: f64, k: usize) -> String {
    js_num(to_fixed(v, k).parse().unwrap_or(v))
}

/// Teilenamen („source“ der Formen) wie gear_labels in src-ui/gens3.rs
pub fn labels(tx: &Texts, o: &Opts, fx: &Value) -> Vec<String> {
    let m = fixn(o.module, 2);
    let mut out = Vec::new();
    if fx["spur"].is_object() {
        for d in fx["spur"]["dims"].as_array().into_iter().flatten() {
            out.push(format!("z{} m{}", js_num(n(&d["z"])), fixn(n(&d["m"]), 2)));
        }
    } else if fx["rack"].is_object() {
        out.push(format!("rack m{m}"));
        if fx["rack"]["pinion"].is_object() {
            out.push(format!("z{} m{m}", js_num(n(&fx["rack"]["pinion"]["z"]))));
        }
    } else if fx["ring"].is_object() {
        let name = |k: &str, z: &Value| format!("{} z{} m{m}", tx.t(k), js_num(n(z)));
        out.push(name("gear.part.ring", &fx["ring"]["z"]));
        let p = &fx["planet"];
        if p.is_object() {
            out.push(name("gear.part.sun", &p["sun"]));
            out.extend((0..n(&p["n"]) as usize).map(|_| name("gear.part.planet", &p["z"])));
            out.push(tx.t("gear.part.carrier"));
        } else if fx["ring"]["pinion"].is_object() {
            out.push(format!("z{} m{m}", js_num(n(&fx["ring"]["pinion"]["z"]))));
        }
    } else if fx["pulley"].is_object() {
        out.push(format!("{} z{}", tx.t(&format!("gear.belt.{}", o.belt)), js_num(n(&fx["pulley"]["z"]))));
        if o.flanges {
            out.push(tx.t("gear.flange"));
            out.push(tx.t("gear.flange"));
        }
    } else if fx["sprocket"].is_object() {
        let ch = CHAINS.iter().find(|c| c.0 == o.chain).unwrap_or(&CHAINS[0]);
        out.push(format!("{} z{}", ch.0, js_num(n(&fx["sprocket"]["z"]))));
    }
    out
}

fn parts_of(r: &Value) -> Vec<Value> {
    r["parts"].as_array().cloned().unwrap_or_default()
}
/// „Aufs Bett“ geht nur, wenn jedes Teil ein Stück ist: Eine Bohrung größer als das kleine Rad lässt von ihm nichts oder nur
/// lose Zähne übrig
pub fn ok_of(r: &Value) -> bool {
    let p = parts_of(r);
    !p.is_empty() && p.iter().all(|p| p["area"].as_array().is_some_and(|a| a.len() == 1))
}
/// Umriss-Box der Außenringe (+ Verschiebung)
fn bbox(m: &Value, at: [f64; 2]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for poly in m.as_array().into_iter().flatten() {
        for q in poly[0].as_array().into_iter().flatten() {
            let (x, y) = (n(&q[0]) + at[0], n(&q[1]) + at[1]);
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
    }
    b
}

/// Kennung wie newId() in der App: 9 Zeichen aus 0–9 und a–z
fn new_id(seed: &mut u64) -> String {
    let mut s = String::new();
    for _ in 0..9 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        let d = (*seed % 36) as u32;
        s.push(char::from_digit(d, 36).unwrap_or('0'));
    }
    s
}

/// linke Kante und Mitte (y) jedes Teils: eine Reihe in der Mitte des Betts, mehrere, wenn die Teile sonst über den Rand ragen
fn rows(boxes: &[[f64; 4]], bed: [f64; 2], gap: f64) -> Vec<[f64; 2]> {
    let mut lines: Vec<(Vec<usize>, f64, f64)> = vec![];
    for (i, b) in boxes.iter().enumerate() {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        match lines.last_mut().filter(|l| l.1 + gap + w <= bed[0]) {
            Some(l) => {
                l.0.push(i);
                (l.1, l.2) = (l.1 + gap + w, l.2.max(h));
            }
            None => lines.push((vec![i], w, h)),
        }
    }
    let mut out = vec![[0.0; 2]; boxes.len()];
    let mut y = bed[1] / 2.0 + (lines.iter().map(|l| l.2).sum::<f64>() + gap * (lines.len() as f64 - 1.0)) / 2.0;
    for (list, w, h) in lines {
        let mut x = bed[0] / 2.0 - w / 2.0;
        for i in list {
            out[i] = [x, y - h / 2.0];
            x += boxes[i][2] - boxes[i][0] + gap;
        }
        y -= h + gap;
    }
    out
}

/// Teile als Formen, nebeneinander mittig aufs Bett (gear_place + toShapes + createPolyline der App)
pub fn place(r: &Value, bed_mm: [f64; 2], labels: &[String], layer: Option<&str>, seed: &mut u64) -> Vec<Value> {
    let parts = parts_of(r);
    let gap = 5.0;
    let boxes: Vec<[f64; 4]> = parts.iter().map(|p| bbox(&p["area"], [0.0, 0.0])).collect();
    let spots = rows(&boxes, bed_mm, gap);
    let mut out = Vec::new();
    for (k, (p, b)) in parts.iter().zip(&boxes).enumerate() {
        let label = labels.get(k).map(|s| s.as_str()).unwrap_or("");
        let [dx, dy] = [spots[k][0] - b[0], spots[k][1] - (b[1] + b[3]) / 2.0];
        let gid = format!("gear-{}", new_id(seed));
        for poly in p["area"].as_array().into_iter().flatten() {
            for (i, rg) in poly.as_array().into_iter().flatten().enumerate() {
                let mut pts: Vec<[f64; 2]> = rg.as_array().into_iter().flatten().map(|q| [(n(&q[0]) + dx) * MM_TO_PX, (n(&q[1]) + dy) * MM_TO_PX]).collect();
                if pts.len() > 1 && pts[0] == pts[pts.len() - 1] {
                    pts.pop();
                }
                if pts.len() < 3 {
                    continue;
                }
                let mut s = json!({
                    "id": new_id(seed),
                    "type": "polyline",
                    "points": pts.iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect::<Vec<_>>(),
                    "closed": true,
                    "x": 0, "y": 0, "w": 0, "h": 0,
                    "rotation": 0,
                    "millingMode": if i == 0 { "outside" } else { "inside" },
                    "millingDepth": -2.0,
                });
                if let Some(l) = layer {
                    s["laserLayerId"] = l.into();
                }
                s["groupId"] = gid.clone().into();
                s["source"] = label.chars().take(40).collect::<String>().into();
                update_polyline_bounds(&mut s);
                out.push(s);
            }
        }
    }
    out
}

/// das Fenster
pub struct GearWin {
    pub open: bool,
    o: Opts,
    /// letzte Rechnung (Werte, Ergebnis)
    last: Option<(Opts, Option<Value>)>,
    /// Zoom und Blick der Zeichenfläche, 2D oder 3D
    view: crate::gens::stage::View,
    three: bool,
    /// Symbole auf den Rädern (gens/stamp.rs); ohne Symbole bleibt alles wie vorher
    stamps: stamp::Stamps,
    /// letzte Rechnung mit Symbolen (Schlüssel: Werte + Symbole)
    done: Option<(String, Rc<stamp::Done>)>,
}

/// Was das Fenster nach „Aufs Bett“ zurückgibt: Werte (zum Speichern) und Ergebnis
pub struct Placed {
    pub o: Opts,
    pub r: Value,
    /// Teile samt Symbolen – nur wenn es Symbole gibt (dann legt main.rs sie wie die anderen Generatoren aufs Bett)
    pub stamped: Option<crate::gens::Out>,
    /// gespeicherte Werte samt Symbolen
    pub saved: String,
}

impl GearWin {
    pub fn new(saved: Option<String>) -> Self {
        let mut stamps = stamp::Stamps::default();
        stamps.load("gear", saved.as_deref().unwrap_or_default());
        GearWin { open: false, o: load(saved), last: None, view: Default::default(), three: false, stamps, done: None }
    }

    /// Bilder (lookscene.rs): mit diesen Werten, in 3D zeigen
    pub fn look(&mut self, set: &Value, three: bool) {
        self.three = three;
        if set.is_object() {
            self.o = clamp(&load(Some(set.to_string())));
        }
    }

    /// Räder mit Symbolen (nur neu, wenn sich Werte oder Symbole geändert haben)
    fn stamped(&mut self, tx: &Texts, o: &Opts, r: Option<&Value>, c: &Ctx) -> Rc<stamp::Done> {
        let key = format!("{}{:?}{}{}", c.mode, c.bed, serde_json::to_string(o).unwrap_or_default(), self.stamps.cache_key());
        if let Some((k, d)) = &self.done {
            if *k == key {
                return d.clone();
            }
        }
        let mut base = crate::gens::Out { parts: r.map(|r| flat(&parts_of(r))).unwrap_or_default(), ..Default::default() };
        if let Some(r) = r {
            base.parts.iter_mut().zip(labels(tx, o, r)).for_each(|(p, name)| p.label = name);
        }
        let d = Rc::new(if self.stamps.is_empty() { stamp::Done { out: base, ..Default::default() } } else { self.stamps.finish(&base, tx, &c.mode, c.bed, false) });
        self.done = Some((key, d.clone()));
        d
    }

    fn result(&mut self) -> (Opts, Option<Value>) {
        let o = clamp(&self.o);
        if self.last.as_ref().is_none_or(|l| l.0 != o) {
            let r = build(&o).ok();
            self.last = Some((o.clone(), r));
        }
        self.last.clone().unwrap_or((o, None))
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts, c: &Ctx) -> Option<Placed> {
        if !self.open {
            return None;
        }
        let mut placed = None;
        let mut open = true;
        let mut close = false;
        let typing = ctx.memory(|m| m.focused().is_some());
        let enter = !typing && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        crate::gens::big_window(ctx, tx.t("gear.title"), "gear", &mut open, |ui, body_h| {
            // DIN-Passfeder: Maße in die gesperrten Felder
            let din = if self.o.bore == "key" && self.o.key_auto { key_for(self.o.bore_d.clamp(1.0, 500.0)) } else { None };
            if let Some(k) = din {
                self.o.key_w = k.b;
                self.o.key_depth = k.t2;
            }
            let (o, r) = self.result();
            let done = self.stamped(tx, &o, r.as_ref(), c);
            let this = &mut *self;
            crate::gens::two_sides(
                ui,
                "gear",
                body_h,
                Some(tx.t("gear.desc")),
                this,
                |this, ui| {
                    this.fields(ui, tx, din.is_some());
                    if r.is_some() {
                        this.stamps.fields(ui, tx, &done.out, &c.mode);
                        this.stamps.more.fields(ui, tx, &done, &c.mode, false);
                    }
                },
                |this, ui| {
                    let (mut info, mut warn) = r.as_ref().map(|r| notes(tx, &o, r, c)).unwrap_or_default();
                    info.extend(done.out.info.iter().cloned());
                    warn.extend(done.out.warn.iter().cloned());
                    let scene = if r.is_some() { scene(&done.out.parts, &o.kind) } else { Default::default() };
                    this.side(ui, tx, &scene, &info, &warn, &done);
                },
            );
            let ok = r.as_ref().is_some_and(ok_of);
            let mut reset = false;
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t("gear.place")), ok, |ui| {
                reset = crate::pagelook::button(ui, &tx.t("eng.reset"), false, false, true).clicked();
            });
            if k || (enter && ok) {
                if let Some(r) = r.clone() {
                    let stamped = (!self.stamps.is_empty()).then(|| done.out.clone());
                    let saved = self.stamps.saved(Self::stored(&o));
                    placed = Some(Placed { o: o.clone(), r, stamped, saved });
                    close = true;
                }
            }
            if c {
                close = true;
            }
            if reset {
                self.o = defaults();
                self.stamps.set(Vec::new());
            }
        });
        if !open || close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.open = false;
        }
        placed
    }

    /// rechte Seite wie stage::show, dazu Symbole ziehen und der Knopf „Symbol“
    fn side(&mut self, ui: &mut egui::Ui, tx: &Texts, sc: &crate::gens::look::Scene, info: &[String], warn: &[String], done: &stamp::Done) {
        use crate::gens::stage;
        let notes = stage::Notes::new(ui, info, warn, tx.t(if self.three { "gen.view.hint3d" } else { "gen.view.hint" }));
        let (rect, resp) = notes.stage(ui);
        stage::field(ui.painter(), rect);
        let p = ui.painter_at(rect.shrink(2.0));
        if self.three {
            stage::flat3d(ui, &p, rect, &resp, sc, &mut self.view, None, |_| {});
        } else {
            let stamped = !self.stamps.list.is_empty();
            let busy = stamped && self.view.map(sc, rect).is_some_and(|m| self.stamps.takes(done, &resp, &m));
            self.view.input(ui, &resp, rect, busy);
            if let Some(m) = stage::flat(&p, rect, sc, &self.view, |_| {}) {
                if stamped {
                    self.stamps.overlay(done, &p, &resp, &m);
                }
            }
        }
        stage::legend(&p, rect, sc, tx);
        stage::switch(ui, rect, [tx.t("gen.view.2d"), tx.t("gen.view.3d")], &mut self.three);
        self.stamps.button(ui, rect, tx);
        notes.show(ui);
    }

    fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts, locked: bool) {
        let o = &mut self.o;
        use crate::gens::{check, form, num_on as num_row};
        let combo = |ui: &mut egui::Ui, id: &str, label: String, v: &mut String, opts: Vec<(String, String)>| {
            crate::gens::choose(ui, id, label, v, &opts);
        };
        let list = |keys: &[&str], prefix: &str| keys.iter().map(|k| (k.to_string(), tx.t(&format!("{prefix}{k}")))).collect::<Vec<_>>();
        let num = |ui: &mut egui::Ui, label: String, v: &mut f64, lo: f64, hi: f64, step: f64, unit: &str, enabled: bool| {
            num_row(ui, enabled, label, v, lo, hi, step, unit);
        };
        form::card(ui, tx, "shape");
        let before = o.kind.clone();
        combo(ui, "gr-kind", tx.t("gear.kind"), &mut o.kind, list(&KINDS, "gear.kind."));
        if before != o.kind {
            fresh_teeth(o, &before);
        }
        let (ring, planet) = (o.kind == "ring", o.kind == "planet");
        let rack = o.kind == "rack";
        if o.kind == "pulley" {
            combo(ui, "gr-belt", tx.t("gear.belt"), &mut o.belt, list(&BELT_PROFILES, "gear.belt."));
        }
        if o.kind == "sprocket" {
            let chains = CHAINS.iter().map(|c| (c.0.to_string(), if c.0 == "bike" { tx.t("gear.chain.bike") } else { format!("{} ({} × {} mm)", c.0, fix(c.1, 3), f(c.2)) })).collect();
            combo(ui, "gr-chain", tx.t("gear.chain"), &mut o.chain, chains);
        }
        form::card(ui, tx, "size");
        let key = match o.kind.as_str() {
            "rack" => "gear.rackTeeth",
            "ring" => "gear.ringTeeth",
            "planet" => "gear.sunTeeth",
            _ => "gear.teeth",
        };
        num(ui, tx.t(key), &mut o.teeth, 6.0, 300.0, 1.0, "", true);
        if planet {
            num(ui, tx.t("gear.planetTeeth"), &mut o.teeth2, 6.0, 300.0, 1.0, "", true);
            num(ui, tx.t("gear.planets"), &mut o.planets, 2.0, 6.0, 1.0, "", true);
        }
        if o.kind == "spur" || rack || ring || planet {
            num(ui, tx.t("gear.module"), &mut o.module, 0.2, 50.0, 0.1, "mm", true);
            num(ui, tx.t("gear.angle"), &mut o.pressure_angle, 10.0, 35.0, 0.5, "°", true);
            num(ui, tx.t("gear.backlash"), &mut o.backlash, 0.0, 5.0, 0.02, "mm", true);
        }
        if o.kind == "spur" {
            num(ui, tx.t("gear.shift"), &mut o.shift, -1.0, 1.5, 0.05, "× m", true);
        }
        if rack {
            num(ui, tx.t("gear.rackBack"), &mut o.rack_back, 1.0, 200.0, 0.5, "mm", true);
        }
        if o.kind == "pulley" {
            check(ui, tx.t("gear.flanges"), &mut o.flanges);
        }
        if ring || planet {
            num(ui, tx.t("gear.rim"), &mut o.rim, 2.0, 200.0, 0.5, "mm", true);
            num(ui, tx.t("gear.ringHoles"), &mut o.holes, 0.0, 12.0, 1.0, "", true);
            if o.holes >= 1.0 {
                num(ui, tx.t("gear.ringHole"), &mut o.ring_hole, 1.0, 50.0, 0.1, "mm", true);
            }
        }
        if o.kind == "spur" || rack || ring {
            check(ui, tx.t(if rack || ring { "gear.pairPinion" } else { "gear.pair" }), &mut o.pair);
            if o.pair {
                num(ui, tx.t("gear.teeth2"), &mut o.teeth2, 6.0, 300.0, 1.0, "", true);
            }
        }
        if !(rack || ring) || o.pair {
            form::card(ui, tx, "holes");
            combo(ui, "gr-bore", tx.t("gear.bore"), &mut o.bore, list(&BORE_KINDS, "gear.bore."));
            if o.bore != "none" {
                num(ui, tx.t("gear.boreD"), &mut o.bore_d, 1.0, 500.0, 0.1, "mm", true);
            }
            if o.bore == "key" {
                check(ui, tx.t("gear.keyAuto"), &mut o.key_auto);
                num(ui, tx.t("gear.keyW"), &mut o.key_w, 0.5, 100.0, 0.1, "mm", !locked);
                num(ui, tx.t("gear.keyDepth"), &mut o.key_depth, 0.2, 50.0, 0.1, "mm", !locked);
            }
            if o.bore == "dflat" {
                num(ui, tx.t("gear.flat"), &mut o.flat, 0.5, 500.0, 0.1, "mm", true);
            }
            // beim Hohlrad sind es die Schraubenlöcher im Kranz (oben)
            if !(ring || planet) {
                num(ui, tx.t("gear.holes"), &mut o.holes, 0.0, 12.0, 1.0, "", true);
            }
        }
    }

    /// Werte zum Speichern
    pub fn stored(o: &Opts) -> String {
        serde_json::to_string(o).unwrap_or_default()
    }
}

/// andere Art gewählt: Zähnezahlen, die dort zusammenpassen (ein Hohlrad braucht viele Zähne, eine Sonne wenige)
fn fresh_teeth(o: &mut Opts, before: &str) {
    let new = |k: &str| matches!(k, "ring" | "planet");
    if !new(before) && !new(&o.kind) {
        return;
    }
    let d = defaults();
    (o.teeth, o.teeth2, o.pair, o.holes) = match o.kind.as_str() {
        "ring" => (48.0, 18.0, true, 4.0),
        "planet" => (18.0, 18.0, false, 4.0),
        _ => (d.teeth, d.teeth2, d.pair, d.holes),
    };
}

/// Bild für die Auswahl (thumbs.rs): Standard-Zahnrad mit einem anderen Wert
pub fn sample(field: &str, value: &str) -> crate::gens::Out {
    let mut o = Opts { teeth: 14.0, bore_d: 10.0, key_w: 3.0, key_depth: 1.6, flat: 7.0, ..defaults() };
    match field {
        "bore" => o.bore = value.into(),
        _ => o.kind = value.into(),
    }
    if o.kind == "pulley" {
        o.teeth = 30.0;
    }
    if matches!(o.kind.as_str(), "ring" | "planet") {
        fresh_teeth(&mut o, "spur");
        (o.teeth, o.teeth2, o.holes, o.rim, o.bore_d) = if o.kind == "ring" { (30.0, 14.0, 0.0, 5.0, 8.0) } else { (12.0, 12.0, 0.0, 5.0, 6.0) };
    }
    let mut parts = build(&clamp(&o)).map(|r| flat(&parts_of(&r))).unwrap_or_default();
    if o.kind == "planet" {
        // ohne den Träger daneben ist das Getriebe größer zu sehen
        parts.pop();
    }
    crate::gens::Out { parts, ..Default::default() }
}

/// Vorschau: Teile im Eingriff (Lage `at`, aus `flat`), jedes Teil in seiner Farbe
fn scene(parts: &[crate::gens::Part], kind: &str) -> crate::gens::look::Scene {
    use crate::gens::look;
    let wood = look::Paint::wood();
    let (blue, metal) = (wood.fill(look::BLUE, look::BLUE_EDGE), wood.fill(look::METAL, look::METAL_EDGE));
    let mut colors = vec![wood, blue, metal];
    if kind == "planet" {
        // alle Planeten gleich, der Träger am Ende wie das Hohlrad
        colors.resize(parts.len().saturating_sub(1), metal);
    }
    look::Scene::of(parts, &look::Look::wood().with_parts(colors))
}
fn flat(parts: &[Value]) -> Vec<crate::gens::Part> {
    use crate::gens::{Line, Part};
    let mut out = Vec::new();
    for q in parts {
        let c = [n(&q["at"][0]), n(&q["at"][1])];
        let mut lines = Vec::new();
        for poly in q["area"].as_array().into_iter().flatten() {
            for (k, rg) in poly.as_array().into_iter().flatten().enumerate() {
                let pts: Vec<[f64; 2]> = rg.as_array().into_iter().flatten().map(|v| [n(&v[0]) + c[0], n(&v[1]) + c[1]]).collect();
                if pts.len() > 2 {
                    lines.push(Line::closed(pts, if k == 0 { "outside" } else { "inside" }));
                }
            }
        }
        out.push(Part { lines, label: String::new() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_build_a_spur_gear_with_bore() {
        let o = clamp(&defaults());
        let r = build(&o).unwrap();
        assert!(ok_of(&r));
        let tx = Texts::new("de");
        let (info, warn) = notes(&tx, &o, &r, &Ctx { mill: true, tool: Some(3.0), mode: "mill".into(), bed: [600.0, 400.0] });
        // Teilkreis 2 × 20 = 40 mm
        assert!(info[0].contains("40"), "{info:?}");
        assert!(!warn.is_empty());
    }

    /// a symbol on the gear: engraved inside the wheel, saved with the values, read back; without symbols nothing changes
    #[test]
    fn symbol_on_the_gear() {
        let tx = Texts::new("de");
        let mut w = GearWin::new(None);
        let (o, r) = w.result();
        let c = Ctx { mill: false, tool: None, mode: "laser".into(), bed: [600.0, 400.0] };
        let plain = w.stamped(&tx, &o, r.as_ref(), &c);
        assert!(plain.added.is_empty());
        let lines0 = plain.out.parts[0].lines.len();
        w.stamps.add("heart", &plain.out, "fill");
        let d = w.stamped(&tx, &o, r.as_ref(), &c);
        assert!(!d.added.is_empty());
        assert!(d.out.parts[0].lines.len() > lines0);
        assert!(d.added.iter().all(|(_, l)| l.mode == stamp::FILL));
        let saved = stamp::with(GearWin::stored(&o), &w.stamps.list);
        let back = GearWin::new(Some(saved));
        assert_eq!(back.stamps.list.len(), 1);
        assert_eq!(back.o, o);
        // placed like the other generators: the symbol becomes a pocket in the same group as its wheel
        let (shapes, _) = crate::gens::place_all_by(&d.out, &[], [300.0, 200.0], crate::gens::Lay { cut: None, mark: None, eng: None }, None, &|_| "gear", &mut 7);
        let pocket = shapes.iter().find(|s| s["millingMode"] == "pocket").expect("symbol");
        assert_eq!(pocket["stamp"], "fill");
        let wheel = shapes.iter().find(|s| s["millingMode"] == "outside").unwrap();
        assert_eq!(pocket["groupId"], wheel["groupId"]);
        // three times, each wheel with its number and its symbol
        w.stamps.more = crate::gens::more::More { sets: 3, num: true, ..Default::default() };
        let d3 = w.stamped(&tx, &o, r.as_ref(), &c);
        assert_eq!(d3.out.parts.len(), 3 * plain.out.parts.len());
        assert!(d3.out.parts.iter().all(|p| p.label == plain.out.parts[0].label && p.lines.len() > lines0 + 1));
        let back = GearWin::new(Some(w.stamps.saved(GearWin::stored(&o))));
        assert_eq!((back.stamps.more, back.stamps.list), (w.stamps.more.clone(), w.stamps.list.clone()));
    }

    /// every part of a planetary gear gets its name, fits on the bed in rows and keeps its distance
    #[test]
    fn a_planetary_gear_is_placed_in_rows() {
        let tx = Texts::new("de");
        let mut o = Opts { kind: "planet".into(), ..defaults() };
        fresh_teeth(&mut o, "spur");
        let o = clamp(&o);
        let r = build(&o).unwrap();
        let names = labels(&tx, &o, &r);
        assert_eq!(names, ["Hohlrad z54 m2", "Sonne z18 m2", "Planet z18 m2", "Planet z18 m2", "Planet z18 m2", "Träger"]);
        let (info, warn) = notes(&tx, &o, &r, &Ctx { mill: false, tool: None, mode: "laser".into(), bed: [600.0, 400.0] });
        assert!(info.iter().any(|i| i.contains("4 : 1")) && warn.is_empty(), "{info:?} {warn:?}");
        let shapes = place(&r, [300.0, 300.0], &names, None, &mut 7);
        let mut boxes: std::collections::BTreeMap<String, [f64; 4]> = Default::default();
        for s in shapes.iter().filter(|s| s["millingMode"] == "outside") {
            boxes.insert(s["groupId"].as_str().unwrap().into(), [n(&s["x"]), n(&s["y"]), n(&s["x"]) + n(&s["w"]), n(&s["y"]) + n(&s["h"])]);
        }
        let list: Vec<[f64; 4]> = boxes.into_values().collect();
        assert_eq!(list.len(), 6);
        for (i, a) in list.iter().enumerate() {
            assert!(a[0] >= 0.0 && a[1] >= 0.0 && a[2] <= 600.0 && a[3] <= 600.0, "{a:?}");
            assert!(list[i + 1..].iter().all(|b| a[2] + 9.9 < b[0] || b[2] + 9.9 < a[0] || a[3] + 9.9 < b[1] || b[3] + 9.9 < a[1]));
        }
        // zurück zum Stirnrad: wieder die üblichen Zähne
        let mut o = o;
        o.kind = "spur".into();
        fresh_teeth(&mut o, "planet");
        assert_eq!((o.teeth, o.teeth2, o.holes), (20.0, 40.0, 0.0));
    }

    #[test]
    fn ring_gear_warnings_name_the_reason() {
        let tx = Texts::new("de");
        let say = |f: &dyn Fn(&mut Opts)| {
            let mut o = Opts { kind: "ring".into(), ..defaults() };
            fresh_teeth(&mut o, "spur");
            f(&mut o);
            let o = clamp(&o);
            notes(&tx, &o, &build(&o).unwrap(), &Ctx { mill: false, tool: None, mode: "laser".into(), bed: [600.0, 400.0] }).1.join("|")
        };
        assert_eq!(say(&|_| {}), "");
        assert!(say(&|o| o.teeth2 = 45.0).contains("Zähne stoßen"));
        assert!(say(&|o| o.teeth2 = 60.0).contains("zu groß"));
        assert!(say(&|o| o.rim = 5.0).contains("mindestens 8 mm"));
        assert!(say(&|o| o.bore_d = 34.0).contains("Bohrung"));
        assert!(say(&|o| (o.kind, o.planets) = ("planet".into(), 5.0)).contains("teilbar"));
        assert!(say(&|o| (o.kind, o.teeth, o.teeth2, o.planets) = ("planet".into(), 18.0, 36.0, 4.0)).contains("stoßen aneinander"));
    }

    #[test]
    fn stored_values_are_checked() {
        let o = load(Some(r#"{"kind":"rack","teeth":"x","module":3,"bore":"weird","chain":"10A","pair":true}"#.into()));
        assert_eq!(o.kind, "rack");
        assert_eq!(o.teeth, 20.0);
        assert_eq!(o.module, 3.0);
        assert_eq!(o.bore, "round");
        assert_eq!(o.chain, "10A");
        assert!(o.pair);
        assert_eq!(load(Some("{".into())), defaults());
        let c = clamp(&Opts { teeth: 3.4, module: 99.0, holes: 2.6, ..defaults() });
        assert_eq!((c.teeth, c.module, c.holes), (6.0, 50.0, 3.0));
    }

    #[test]
    fn placing_puts_the_parts_in_the_middle_of_the_bed() {
        let o = clamp(&Opts { pair: true, ..defaults() });
        let r = build(&o).unwrap();
        let mut seed = 0x9e37_79b9_7f4a_7c15;
        let names = labels(&Texts::new("de"), &o, &r);
        assert_eq!(names, ["z20 m2", "z40 m2"]);
        let shapes = place(&r, [300.0, 200.0], &names, Some("L1"), &mut seed);
        assert_eq!(shapes[0]["source"], "z20 m2");
        assert_eq!(shapes[0]["laserLayerId"], "L1");
        let keys: Vec<&String> = shapes[0].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["id", "type", "points", "closed", "x", "y", "w", "h", "rotation", "millingMode", "millingDepth", "laserLayerId", "groupId", "source"]);
        // zwei Räder, je Außenring + Bohrung
        let outside = shapes.iter().filter(|s| s["millingMode"] == "outside").count();
        assert_eq!(outside, 2);
        assert!(shapes.iter().any(|s| s["millingMode"] == "inside"));
        let groups: std::collections::BTreeSet<&str> = shapes.iter().map(|s| s["groupId"].as_str().unwrap()).collect();
        assert_eq!(groups.len(), 2);
        // alles zusammen mittig um (150, 100) mm = (300, 200) Welt-Pixel
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for s in &shapes {
            let (x, y, w, h) = (n(&s["x"]), n(&s["y"]), n(&s["w"]), n(&s["h"]));
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + w);
            y1 = y1.max(y + h);
            assert_eq!(s["id"].as_str().unwrap().len(), 9);
        }
        assert!(((x0 + x1) / 2.0 - 300.0).abs() < 0.5, "{x0} {x1}");
        assert!(((y0 + y1) / 2.0 - 200.0).abs() < 1.0, "{y0} {y1}");
    }

    /// A bore bigger than the small wheel leaves nothing of it: the pair does not go on the bed, and the window says why
    #[test]
    fn a_bore_bigger_than_the_small_wheel_is_noticed() {
        let tx = Texts::new("en");
        let look = |bore_d: f64| {
            let o = clamp(&Opts { teeth: 60.0, teeth2: 8.0, pair: true, bore_d, ..defaults() });
            let r = build(&o).unwrap();
            let warn = notes(&tx, &o, &r, &Ctx { mill: false, tool: None, mode: "laser".into(), bed: [600.0, 400.0] }).1;
            (ok_of(&r), warn.contains(&tx.tv("gear.warnBore", &[])))
        };
        // module 2, 8 teeth: root circle 11 mm
        assert_eq!(look(4.0), (true, false));
        assert_eq!(look(14.0), (false, true), "eight loose teeth");
        assert_eq!(look(25.0), (false, true), "nothing left");
    }
}
