//! ZAHNRAD-GENERATOR ALS egui-FENSTER (Probestück): dieselben Felder, Grenzen, Texte und Hinweise wie das Leptos-Fenster
//! (src-ui/gear.rs), dieselbe Rechnung (geargen::build). „Aufs Bett“ legt die Teile nebeneinander in die Mitte des Betts,
//! wie gear_place in src-ui/gens3.rs (Außenring „außen“, Löcher „innen“, je Teil eine Gruppe).
//!
//! `notes` ist eine Abschrift von notes() in src-ui/gear.rs – wird das Probestück zum Programm, kommt sie an EINE Stelle.
use crate::geargen::{belt_pitch, build, key_for, Opts, CHAINS};
use crate::jsmath::{js_num, to_fixed};
use crate::project::MM_TO_PX;
use crate::shapes::update_polyline_bounds;
use crate::texts::Texts;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use serde_json::{json, Value};
use std::f64::consts::PI;

const KINDS: [&str; 4] = ["spur", "rack", "pulley", "sprocket"];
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
        let wheel = o.kind != "rack" || o.pair;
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
/// „Aufs Bett“ geht nur mit einer Fläche im ersten Teil
pub fn ok_of(r: &Value) -> bool {
    parts_of(r).first().and_then(|p| p["area"].as_array()).is_some_and(|a| !a.is_empty())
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

/// Teile als Formen, nebeneinander mittig aufs Bett (gear_place + toShapes + createPolyline der App)
pub fn place(r: &Value, bed_mm: [f64; 2], labels: &[String], layer: Option<&str>, seed: &mut u64) -> Vec<Value> {
    let parts = parts_of(r);
    let gap = 5.0;
    let boxes: Vec<[f64; 4]> = parts.iter().map(|p| bbox(&p["area"], [0.0, 0.0])).collect();
    let total = boxes.iter().fold(0.0, |s, b| s + (b[2] - b[0])) + gap * (parts.len() as f64 - 1.0);
    let mut x = bed_mm[0] / 2.0 - total / 2.0;
    let mut out = Vec::new();
    for (k, (p, b)) in parts.iter().zip(&boxes).enumerate() {
        let label = labels.get(k).map(|s| s.as_str()).unwrap_or("");
        let dx = x - b[0];
        let dy = bed_mm[1] / 2.0 - (b[1] + b[3]) / 2.0;
        x += b[2] - b[0] + gap;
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
}

/// Was das Fenster nach „Aufs Bett“ zurückgibt: Werte (zum Speichern) und Ergebnis
pub struct Placed {
    pub o: Opts,
    pub r: Value,
}

impl GearWin {
    pub fn new(saved: Option<String>) -> Self {
        GearWin { open: false, o: load(saved), last: None }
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
        crate::theme::window(tx.t("gear.title")).open(&mut open).default_width(780.0).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.label(egui::RichText::new(tx.t("gear.desc")).weak());
            ui.add_space(6.0);
            // DIN-Passfeder: Maße in die gesperrten Felder
            let din = if self.o.bore == "key" && self.o.key_auto { key_for(self.o.bore_d.clamp(1.0, 500.0)) } else { None };
            if let Some(k) = din {
                self.o.key_w = k.b;
                self.o.key_depth = k.t2;
            }
            let (o, r) = self.result();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(330.0);
                    egui::Grid::new("gear-fields").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| self.fields(ui, tx, din.is_some()));
                });
                // kein senkrechter Strich: der nähme die ganze Höhe und machte das Fenster bildschirmhoch
                ui.add_space(14.0);
                ui.vertical(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(200.0), 300.0), egui::Sense::hover());
                    if let Some(r) = &r {
                        preview(ui.painter_at(rect), rect, &parts_of(r));
                    }
                    if let Some(r) = &r {
                        let (info, warn) = notes(tx, &o, r, c);
                        for s in info {
                            ui.label(egui::RichText::new(s).weak());
                        }
                        for s in warn {
                            ui.label(egui::RichText::new(s).color(Color32::from_rgb(0xff, 0xb4, 0x54)));
                        }
                    }
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                let ok = r.as_ref().is_some_and(ok_of);
                if ui.add_enabled(ok, egui::Button::new(tx.t("gear.place"))).clicked() {
                    if let Some(r) = r.clone() {
                        placed = Some(Placed { o: o.clone(), r });
                        close = true;
                    }
                }
                if ui.button(tx.t("dlg.cancel")).clicked() {
                    close = true;
                }
            });
        });
        if !open || close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.open = false;
        }
        placed
    }

    fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts, locked: bool) {
        let o = &mut self.o;
        let combo = |ui: &mut egui::Ui, id: &str, label: String, v: &mut String, opts: Vec<(String, String)>| {
            ui.label(label);
            let shown = opts.iter().find(|x| x.0 == *v).map(|x| x.1.clone()).unwrap_or_default();
            egui::ComboBox::from_id_salt(id).selected_text(shown).width(180.0).show_ui(ui, |ui| {
                for (k, l) in opts {
                    ui.selectable_value(v, k, l);
                }
            });
            ui.end_row();
        };
        let list = |keys: &[&str], prefix: &str| keys.iter().map(|k| (k.to_string(), tx.t(&format!("{prefix}{k}")))).collect::<Vec<_>>();
        let num = |ui: &mut egui::Ui, label: String, v: &mut f64, lo: f64, hi: f64, step: f64, unit: &str, enabled: bool| {
            ui.label(label);
            let mut d = crate::calcnum::dv(egui::DragValue::new(v)).range(lo..=hi).speed(step);
            if !unit.is_empty() {
                d = d.suffix(format!(" {unit}"));
            }
            if step >= 1.0 {
                d = d.fixed_decimals(0);
            }
            ui.add_enabled(enabled, d);
            ui.end_row();
        };
        let check = |ui: &mut egui::Ui, label: String, v: &mut bool| {
            ui.label(label);
            ui.checkbox(v, "");
            ui.end_row();
        };
        combo(ui, "gr-kind", tx.t("gear.kind"), &mut o.kind, list(&KINDS, "gear.kind."));
        let rack = o.kind == "rack";
        if o.kind == "pulley" {
            combo(ui, "gr-belt", tx.t("gear.belt"), &mut o.belt, list(&BELT_PROFILES, "gear.belt."));
        }
        if o.kind == "sprocket" {
            let chains = CHAINS.iter().map(|c| (c.0.to_string(), if c.0 == "bike" { tx.t("gear.chain.bike") } else { format!("{} ({} × {} mm)", c.0, fix(c.1, 3), f(c.2)) })).collect();
            combo(ui, "gr-chain", tx.t("gear.chain"), &mut o.chain, chains);
        }
        num(ui, tx.t(if rack { "gear.rackTeeth" } else { "gear.teeth" }), &mut o.teeth, 6.0, 300.0, 1.0, "", true);
        if o.kind == "spur" || rack {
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
        if o.kind == "spur" || rack {
            check(ui, tx.t(if rack { "gear.pairPinion" } else { "gear.pair" }), &mut o.pair);
            if o.pair {
                num(ui, tx.t("gear.teeth2"), &mut o.teeth2, 6.0, 300.0, 1.0, "", true);
            }
        }
        if o.kind != "rack" || o.pair {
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
            num(ui, tx.t("gear.holes"), &mut o.holes, 0.0, 12.0, 1.0, "", true);
        }
    }

    /// Werte zum Speichern
    pub fn stored(o: &Opts) -> String {
        serde_json::to_string(o).unwrap_or_default()
    }
}

/// Vorschau: Teile im Eingriff (Lage `at`), Umrisse, Kreuz in der Mitte jedes Teils (previewSvg in der App)
fn preview(p: egui::Painter, rect: Rect, parts: &[Value]) {
    let at = |q: &Value| [n(&q["at"][0]), n(&q["at"][1])];
    let bs: Vec<[f64; 4]> = parts.iter().map(|q| bbox(&q["area"], at(q))).collect();
    let x0 = bs.iter().map(|b| b[0]).fold(f64::INFINITY, f64::min);
    let y0 = bs.iter().map(|b| b[1]).fold(f64::INFINITY, f64::min);
    let x1 = bs.iter().map(|b| b[2]).fold(f64::NEG_INFINITY, f64::max);
    let y1 = bs.iter().map(|b| b[3]).fold(f64::NEG_INFINITY, f64::max);
    if !x0.is_finite() {
        return;
    }
    let pad = (x1 - x0).max(y1 - y0) * 0.04 + 1.0;
    let k = ((rect.width() as f64) / (x1 - x0 + 2.0 * pad)).min((rect.height() as f64) / (y1 - y0 + 2.0 * pad));
    let ox = rect.center().x as f64 - (x0 + x1) / 2.0 * k;
    let oy = rect.center().y as f64 + (y0 + y1) / 2.0 * k;
    let to = |x: f64, y: f64| Pos2::new((x * k + ox) as f32, (oy - y * k) as f32);
    const COLORS: [Color32; 3] = [Color32::from_rgb(0xff, 0xd2, 0x8a), Color32::from_rgb(0xbc, 0xd8, 0xff), Color32::from_rgb(0xd0, 0xd4, 0xdc)];
    for (i, q) in parts.iter().enumerate() {
        let c = at(q);
        let col = COLORS[i.min(2)];
        for poly in q["area"].as_array().into_iter().flatten() {
            for rg in poly.as_array().into_iter().flatten() {
                let pts: Vec<Pos2> = rg.as_array().into_iter().flatten().map(|v| to(n(&v[0]) + c[0], n(&v[1]) + c[1])).collect();
                if pts.len() > 1 {
                    p.add(egui::Shape::closed_line(pts, Stroke::new(1.2, col)));
                }
            }
        }
        let m = to(c[0], c[1]);
        p.line_segment([m - Vec2::new(6.0, 0.0), m + Vec2::new(6.0, 0.0)], Stroke::new(1.0, Color32::WHITE));
        p.line_segment([m - Vec2::new(0.0, 6.0), m + Vec2::new(0.0, 6.0)], Stroke::new(1.0, Color32::WHITE));
    }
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
        let (info, warn) = notes(&tx, &o, &r, &Ctx { mill: true, tool: Some(3.0) });
        // Teilkreis 2 × 20 = 40 mm
        assert!(info[0].contains("40"), "{info:?}");
        assert!(!warn.is_empty());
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
}
