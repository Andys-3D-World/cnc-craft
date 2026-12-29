//! MATERIAL-VORLAGEN FÜR LASER UND PLASMA – wie src-ui/presetsh.rs (Abläufe) und src-ui/presets.rs (Fenster) der App.
//! Laser: Laserart + Watt wählen, je Material/Dicke/Arbeit mit „Hinzufügen“ eine Ebene mit Startwerten anlegen (Gravur-Ebenen
//! vor die Schneide-Ebenen). Plasma: Geräteklasse wählen, je Material und Blechdicke einen Schnitt anlegen. Oben jeweils
//! „Meine Vorlagen“ (ownPresets.ts). Die Vorlagen selbst kommen unverändert aus core/src/laserpresets.rs und plasmapresets.rs,
//! die Umrechnung auf den eigenen Laser aus core/src/rules.rs (`preset_values`).
//! Gemerkt wird (Laserart/Watt, Geräteklasse, eigene Vorlagen) nur in der Datei des Probestücks (natstore.rs).

use crate::icons::Icons;
use crate::jsmath::{js_num, js_round};
use crate::libdata::{num, text, Kind, Libs};
use crate::natstore::Store;
use crate::settings::Settings;
use crate::shipnames::{Name, Part};
use crate::texts::{plain, Texts};
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{BORDER_SUBTLE, DIM, MUTED, TEXT, WARNING};
use eframe::egui::{self, vec2, RichText};
use serde_json::{json, Map, Value};
use std::collections::HashSet;

pub const LASER_KEY: &str = "cnc_craft_laser_presets";
pub const PLASMA_KEY: &str = "cnc_craft_plasma_presets";
pub fn own_key(kind: &str) -> String {
    format!("cnc_craft_own_presets_{kind}")
}

/// `String(Math.round(v * 100) / 100)`
fn f2(v: f64) -> String {
    js_num(js_round(v * 100.0) / 100.0)
}
/// `Number(x) || d`
fn num_or(v: &Value, d: f64) -> f64 {
    let n = match v {
        Value::Number(x) => x.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => s.trim().parse().unwrap_or(f64::NAN),
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Null => 0.0,
        _ => f64::NAN,
    };
    if n == 0.0 || n.is_nan() {
        d
    } else {
        n
    }
}
/// `parseFloat(s)`: längster Zahl-Anfang
fn parse_float(s: &str) -> f64 {
    let s = s.trim_start();
    let mut best = f64::NAN;
    for (i, _) in s.char_indices().chain(std::iter::once((s.len(), ' '))) {
        if let Ok(v) = s[..i].parse::<f64>() {
            if !s[..i].ends_with(['e', 'E', '+', '-']) {
                best = v;
            }
        }
    }
    best
}
/// gespeicherter Wert: erst die Datei des Probestücks, sonst die der App
fn stored(key: &str, own: &Store, st: &Settings) -> Value {
    own.get(key).map(str::to_string).or_else(|| st.get(key)).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        _ => true,
    }
}

// ------------------------------------------------------------------ Laser

pub fn laser_table() -> Value {
    crate::laserpresets::table().unwrap_or(Value::Null)
}
pub fn laser_kinds() -> Vec<String> {
    laser_table()["kinds"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(str::to_string)).collect()
}
fn ref_watt(kind: &str) -> f64 {
    laser_table()["refWatt"][kind].as_f64().unwrap_or(f64::NAN)
}

/// Art und Watt aus den Feldern (ungültige Watt → übliche Leistung der Art), read_kw in presetsh.rs
pub fn read_kw(kind_text: &str, watt_text: &str) -> (String, f64) {
    let kind = if laser_kinds().iter().any(|k| k == kind_text) { kind_text.to_string() } else { "diode".into() };
    let w = parse_float(watt_text);
    let watt = if w.is_finite() && w > 0.0 { w } else { ref_watt(&kind) };
    (kind, watt)
}

/// gespeicherte Laserart und Watt (laser_load)
pub fn laser_load(saved: &Value) -> (String, f64) {
    let k = text(saved, "kind");
    let kind = if laser_kinds().iter().any(|x| x == k) { k.to_string() } else { "diode".into() };
    let w = num_or(&saved["watt"], f64::NAN);
    (kind.clone(), if w > 0.0 { w } else { ref_watt(&kind) })
}

/// Name der neuen Ebene, z. B. „Pappel-Sperrholz 3 mm schneiden“
pub fn laser_name(p: &Value, tx: &Texts) -> String {
    laser_recipe(p).say(tx)
}
/// Bauplan dazu (shipnames.rs)
pub fn laser_recipe(p: &Value) -> Name {
    let m = ("m", Part::Key(format!("llib.mat.{}", text(p, "mat"))));
    let op = ("op", Part::Key(format!("llib.pre.{}", text(p, "op"))));
    let thick = num(p, "thick");
    if thick > 0.0 {
        Name::new(Part::Key("llib.pre.nameThick".into()), vec![m, ("d", Part::Plain(f2(thick))), op])
    } else {
        Name::new(Part::Key("llib.pre.name".into()), vec![m, op])
    }
}

fn done_key(p: &Value, kind: &str, watt: f64) -> String {
    format!("{}{kind}{}", text(p, "id"), js_num(watt))
}

/// Eine Zeile der Laser-Liste (LRow in presets.rs)
#[derive(Clone, Debug, PartialEq)]
pub struct LRow {
    pub id: String,
    pub cut: bool,
    pub name: String,
    pub vals: String,
    pub weak: String,
    pub note: String,
    pub off: bool,
    pub done: bool,
}

/// Zeilen der Liste: passende Vorlagen zuerst; done = schon angelegt (für diese Art + Watt); dazu der Hinweis zur Art
pub fn laser_rows(kind: &str, watt: f64, added: &HashSet<String>, tx: &Texts) -> (String, Vec<LRow>) {
    let t = laser_table();
    let mut list: Vec<(bool, &Value)> = t["presets"].as_array().into_iter().flatten().map(|p| (!truthy(p.get(kind)), p)).collect();
    list.sort_by_key(|(off, _)| *off);
    let rows = list
        .into_iter()
        .map(|(_, p)| {
            let v = crate::rules::preset_values(p, kind, watt);
            let done = added.contains(&done_key(p, kind, watt));
            let vals = match &v {
                Some(v) => {
                    let passes = num(v, "passes");
                    let more = if passes > 1.0 { format!(" · {}×", js_num(passes)) } else { String::new() };
                    format!("{} % · {:.0} mm/min{more}", js_num(num(v, "power")), num(v, "speed"))
                }
                None => tx.t("llib.pre.unsuited"),
            };
            let weak = if v.as_ref().is_some_and(|v| v["weak"] == true) { tx.t("llib.pre.weak") } else { String::new() };
            let note = if text(p, "note").is_empty() { String::new() } else { tx.t(text(p, "note")) };
            LRow { id: text(p, "id").into(), cut: text(p, "op") == "cut", name: laser_name(p, tx), vals, weak, note, off: v.is_none() || done, done }
        })
        .collect();
    let note = if kind == "fiber" { tx.t("llib.pre.fiberNote") } else { String::new() };
    (note, rows)
}

/// Werte der neuen Ebene (laser_add in presetsh.rs); None = passt nicht zu dieser Laserart
pub fn laser_layer(p: &Value, kind: &str, watt: f64, tx: &Texts) -> Option<Value> {
    let v = crate::rules::preset_values(p, kind, watt)?;
    let engrave = text(p, "op") == "engrave";
    Some(json!({
        "name": laser_name(p, tx),
        "mode": if engrave { "fill" } else { "line" },
        "power": v["power"], "speed": v["speed"], "fillPower": v["power"], "fillSpeed": v["speed"],
        "passes": v["passes"],
        "interval": laser_table()["lineInterval"][kind],
        "angle": 0, "air": !engrave, "leadIn": 0,
        "material": tx.t(&format!("llib.mat.{}", text(p, "mat"))),
        "thickness": p["thick"],
        "notes": tx.tv("llib.pre.layerNote", &[("kind", tx.t(&format!("llib.pre.kind.{kind}"))), ("w", f2(watt))]),
    }))
}

/// Ebene anlegen, Gravieren vor Schneiden (nach oben über alle Linien-Ebenen); Rückgabe: Kennung
pub fn laser_add(libs: &mut Libs, p: &Value, kind: &str, watt: f64, tx: &Texts) -> Option<String> {
    let layer = laser_layer(p, kind, watt, tx)?;
    let id = libs.add(Kind::Laser, &layer)?;
    if text(p, "op") == "engrave" {
        for _ in 0..500 {
            let items = &libs.lib(Kind::Laser).items;
            let i = libs.lib(Kind::Laser).pos(&id).unwrap_or(0);
            if i == 0 || text(&items[i - 1], "mode") != "line" {
                break;
            }
            libs.shift(Kind::Laser, &id, -1);
        }
    }
    Some(id)
}

// ------------------------------------------------------------------ Plasma

pub fn plasma_table() -> Value {
    crate::plasmapresets::table()
}
pub fn plasma_name(p: &Value, tx: &Texts) -> String {
    plasma_recipe(p).say(tx)
}
/// Bauplan dazu (shipnames.rs)
pub fn plasma_recipe(p: &Value) -> Name {
    let m = Part::Key(format!("plib.mat.{}", text(p, "mat")));
    Name::new(Part::Key("ppre.name".into()), vec![("m", m), ("d", Part::Plain(f2(num(p, "thick")))), ("a", Part::Plain(js_num(num(p, "amps"))))])
}
/// Kurzinfo für Vorlagen (eingebaut und eigene)
pub fn plasma_info(d: &Value, tx: &Texts) -> String {
    let n = |k: &str| f2(num_or(&d[k], 0.0));
    tx.tv("ppre.info", &[("v", n("speed")), ("k", n("kerf")), ("h", n("pierceHeight")), ("s", n("pierceDelay")), ("c", n("cutHeight"))])
}
/// Werte des neuen Schnitts (plasma_add)
pub fn plasma_cut(p: &Value, tx: &Texts) -> Value {
    json!({
        "name": plasma_name(p, tx),
        "speed": p["speed"], "kerf": p["kerf"], "pierceHeight": p["pierceHeight"], "pierceDelay": p["pierceDelay"],
        "cutHeight": p["cutHeight"], "leadIn": p["leadIn"],
        "material": tx.t(&format!("plib.mat.{}", text(p, "mat"))),
        "thickness": p["thick"], "amps": p["amps"],
        "notes": tx.t("ppre.cutNote"),
    })
}
/// gespeicherte Geräteklasse (plasma_amps); unbekannt = 40 A
pub fn plasma_amps(saved: &Value) -> f64 {
    let a = &saved["amps"];
    plasma_table()["amps"].as_array().into_iter().flatten().find(|x| x.as_f64().is_some() && x.as_f64() == a.as_f64()).and_then(Value::as_f64).unwrap_or(40.0)
}

// ------------------------------------------------------------------ Meine Vorlagen (ownPresets.ts)

const SKIP: [&str; 4] = ["id", "updated", "device", "color"];

/// gültige eigene Vorlagen ({id, label, data}), höchstens 200
pub fn own_list(raw: &Value) -> Vec<Value> {
    raw.as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["id"].is_string() && p["data"].is_object())
        .take(200)
        .map(|p| {
            let label = match &p["label"] {
                Value::String(s) if !s.is_empty() => s.clone(),
                Value::Null | Value::Bool(false) => "?".into(),
                Value::String(_) => "?".into(),
                Value::Number(n) if n.as_f64() == Some(0.0) => "?".into(),
                x => crate::jobtext::js_string(x),
            };
            json!({ "id": text(p, "id").chars().take(40).collect::<String>(), "label": label.chars().take(120).collect::<String>(), "data": p["data"] })
        })
        .collect()
}

/// Werte einer Ebene / eines Schnitts als Vorlage merken (gleicher Name = ersetzen); `new_id` für eine neue Vorlage
pub fn own_add(list: &mut Vec<Value>, label: &str, values: &Value, new_id: String) {
    let mut data = Map::new();
    for (k, v) in values.as_object().into_iter().flatten() {
        if !SKIP.contains(&k.as_str()) && !v.is_object() && !v.is_array() {
            data.insert(k.clone(), v.clone());
        }
    }
    let t = label.trim();
    let name: String = if t.is_empty() { "?".into() } else { t.chars().take(120).collect() };
    let old = list.iter().position(|p| text(p, "label") == name);
    let p = json!({ "id": old.map_or(new_id, |i| text(&list[i], "id").to_string()), "label": name, "data": data });
    match old {
        Some(i) => list[i] = p,
        None => list.push(p),
    }
}

pub(crate) fn new_own_id() -> String {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let b36 = |mut n: u64| {
        let d = b"0123456789abcdefghijklmnopqrstuvwxyz";
        let mut s = Vec::new();
        loop {
            s.push(d[(n % 36) as usize]);
            n /= 36;
            if n == 0 {
                break;
            }
        }
        s.reverse();
        String::from_utf8(s).unwrap_or_default()
    };
    let r = b36(u64::from(nanos) % 46656);
    format!("o{}{r:0>3}", b36(ms))
}

/// Kurzinfo einer eigenen Vorlage
pub fn own_info(k: Kind, d: &Value, tx: &Texts) -> String {
    if k == Kind::Laser {
        tx.tv("own.laserInfo", &[("p", js_num(num_or(&d["power"], 0.0))), ("v", js_num(num_or(&d["speed"], 0.0))), ("n", js_num(num_or(&d["passes"], 1.0)))])
    } else {
        plasma_info(d, tx)
    }
}

// ------------------------------------------------------------------ Fenster

/// Zustand des Vorlagen-Fensters
#[derive(Default)]
pub struct Presets {
    /// offen für Laser oder Plasma
    pub open: Option<Kind>,
    kind: String,
    watt: String,
    amps: f64,
    /// schon angelegt (Laser: Kennung + Art + Watt, Plasma: Kennung)
    added: HashSet<String>,
    /// „Meine Vorlagen“: gewählte Ebene / gewählter Schnitt zum Merken
    own_src: String,
    ask_del: Option<(String, String)>,
}

impl Presets {
    /// Fenster öffnen (gemerkte Laserart/Watt bzw. Geräteklasse)
    pub fn show(&mut self, k: Kind, own: &Store, st: &Settings) {
        if k == Kind::Laser {
            let (kind, watt) = laser_load(&stored(LASER_KEY, own, st));
            self.kind = kind;
            self.watt = js_num(watt);
        } else {
            self.amps = plasma_amps(&stored(PLASMA_KEY, own, st));
        }
        self.own_src.clear();
        self.ask_del = None;
        self.open = Some(k);
    }

    /// Fenster zeichnen. Rückgabe: neu angelegter Eintrag (zum Auswählen); Änderungen an libs / own speichert der Aufrufer
    /// (`changed` = Bibliothek geändert, `own_changed` = Datei des Probestücks geändert)
    #[allow(clippy::too_many_arguments)]
    pub fn window(&mut self, ctx: &egui::Context, libs: &mut Libs, own: &mut Store, st: &Settings, icons: &mut Icons, tx: &Texts, changed: &mut bool, own_changed: &mut bool) -> Option<String> {
        let k = self.open?;
        let mut made = None;
        let mut close = false;
        crate::theme::modal(("lib-presets", k.id())).show(ctx, |ui| {
            ui.set_width(620.0);
            let (title, desc, hint) = if k == Kind::Laser { ("llib.pre.title", "llib.pre.desc", "llib.pre.hint") } else { ("ppre.title", "ppre.desc", "ppre.hint") };
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
                icons.paint(ui.ctx(), ui.painter(), "clipboard", r, TEXT);
                ui.label(RichText::new(tx.t(title)).font(theme::font(14.0, W::Bold)).color(TEXT));
            });
            ui.add(egui::Label::new(RichText::new(plain(&tx.t(desc)).replace('＋', "+")).font(theme::font(9.8, W::Regular)).color(MUTED)).wrap());
            ui.add_space(6.0);
            if let Some(id) = self.own_section(ui, k, libs, own, st, icons, tx, own_changed) {
                made = Some(id);
                *changed = true;
            }
            ui.add_space(6.0);
            let rows_h = 320.0;
            if k == Kind::Laser {
                ui.horizontal(|ui| {
                    ui.label(tx.t("llib.pre.kind"));
                    let before = self.kind.clone();
                    crate::controls::combo("lpre-kind").selected_text(tx.t(&format!("llib.pre.kind.{}", self.kind))).show_ui(ui, |ui| {
                        for kk in laser_kinds() {
                            let label = tx.t(&format!("llib.pre.kind.{kk}"));
                            ui.selectable_value(&mut self.kind, kk, label);
                        }
                    });
                    // beim Wechsel der Laserart die übliche Leistung vorschlagen
                    if self.kind != before {
                        self.watt = js_num(ref_watt(&read_kw(&self.kind, "").0));
                    }
                    ui.add_space(12.0);
                    ui.label(tx.t("llib.pre.watt")).on_hover_text(plain(&tx.t("llib.pre.wattTip")));
                    let r = ui.add(crate::theme::line(&mut self.watt).desired_width(60.0));
                    crate::calcnum::leave(&mut self.watt, &r);
                    ui.label("W");
                });
                let (kind, watt) = read_kw(&self.kind, &self.watt);
                let (note, rows) = laser_rows(&kind, watt, &self.added, tx);
                if !note.is_empty() {
                    ui.add(egui::Label::new(RichText::new(note).font(theme::font(9.6, W::Regular)).color(WARNING)).wrap());
                }
                let mut add: Option<String> = None;
                frame_list(ui, rows_h, "lpre-list", |ui| {
                    for r in &rows {
                        ui.horizontal(|ui| {
                            let (ir, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
                            icons.paint(ui.ctx(), ui.painter(), if r.cut { "cut" } else { "patternFill" }, ir, MUTED);
                            let w = ui.available_width() - 118.0;
                            ui.vertical(|ui| {
                                ui.set_width(w.max(120.0));
                                ui.label(RichText::new(&r.name).font(theme::font(10.2, W::Semi)).color(TEXT));
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(&r.vals).font(theme::font(9.4, W::Regular)).color(MUTED));
                                    if !r.weak.is_empty() {
                                        ui.label(RichText::new(&r.weak).font(theme::font(9.4, W::Regular)).color(WARNING));
                                    }
                                });
                                if !r.note.is_empty() {
                                    ui.add(egui::Label::new(RichText::new(&r.note).font(theme::font(9.0, W::Regular)).color(DIM)).wrap());
                                }
                            });
                            let (icon, label) = if r.done { ("check", tx.t("llib.pre.added")) } else { ("plus", tx.t("llib.pre.add")) };
                            if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(110.0, 26.0)), Some(icon), &label, !r.off).clicked() {
                                add = Some(r.id.clone());
                            }
                        });
                        ui.separator();
                    }
                });
                if let Some(id) = add {
                    let t = laser_table();
                    if let Some(p) = t["presets"].as_array().into_iter().flatten().find(|p| text(p, "id") == id) {
                        if let Some(nid) = laser_add(libs, p, &kind, watt, tx) {
                            own.set(LASER_KEY, json!({ "kind": kind, "watt": watt }).to_string());
                            *own_changed = true;
                            *changed = true;
                            self.added.insert(done_key(p, &kind, watt));
                            made = Some(nid);
                        }
                    }
                }
            } else {
                let t = plasma_table();
                ui.horizontal(|ui| {
                    ui.label(tx.t("ppre.amps")).on_hover_text(plain(&tx.t("ppre.ampsTip")));
                    let before = self.amps;
                    crate::controls::combo("ppre-amps").selected_text(tx.tv("ppre.ampsOpt", &[("a", js_num(self.amps))])).show_ui(ui, |ui| {
                        for a in t["amps"].as_array().into_iter().flatten().filter_map(Value::as_f64) {
                            ui.selectable_value(&mut self.amps, a, tx.tv("ppre.ampsOpt", &[("a", js_num(a))]));
                        }
                    });
                    if self.amps != before {
                        own.set(PLASMA_KEY, json!({ "amps": self.amps }).to_string());
                        *own_changed = true;
                    }
                });
                let mut add: Option<String> = None;
                frame_list(ui, rows_h, "ppre-list", |ui| {
                    for p in t["presets"].as_array().into_iter().flatten().filter(|p| p["amps"].as_f64() == Some(self.amps)) {
                        let id = text(p, "id").to_string();
                        let done = self.added.contains(&id);
                        ui.horizontal(|ui| {
                            let w = ui.available_width() - 118.0;
                            ui.vertical(|ui| {
                                ui.set_width(w.max(120.0));
                                ui.label(RichText::new(plasma_name(p, tx)).font(theme::font(10.2, W::Semi)).color(TEXT));
                                ui.add(egui::Label::new(RichText::new(plasma_info(p, tx)).font(theme::font(9.4, W::Regular)).color(MUTED)).wrap());
                            });
                            let (icon, label) = if done { ("check", tx.t("llib.pre.added")) } else { ("plus", tx.t("llib.pre.add")) };
                            if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(110.0, 26.0)), Some(icon), &label, !done).clicked() {
                                add = Some(id.clone());
                            }
                        });
                        ui.separator();
                    }
                });
                if let Some(id) = add {
                    if let Some(p) = t["presets"].as_array().into_iter().flatten().find(|p| text(p, "id") == id) {
                        if let Some(nid) = libs.add(Kind::Plasma, &plasma_cut(p, tx)) {
                            *changed = true;
                            self.added.insert(id);
                            made = Some(nid);
                        }
                    }
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                icons.paint(ui.ctx(), ui.painter(), "warning", r, WARNING);
                ui.add(egui::Label::new(RichText::new(plain(&tx.t(hint))).font(theme::font(9.4, W::Regular)).color(MUTED)).wrap());
            });
            close |= crate::pagelook::footer(ui, &tx.t("llib.pre.close"), "", false, |_| {}).0;
        });
        // Löschen einer eigenen Vorlage?
        if let Some((id, label)) = self.ask_del.clone() {
            let mut done = false;
            crate::theme::modal("own-del").show(ctx, |ui| {
                ui.set_max_width(360.0);
                ui.add(egui::Label::new(tx.tv("own.delConfirm", &[("name", label.clone())])).wrap());
                let (no, yes) = crate::pagelook::footer_tone(ui, &tx.t("dlg.cancel"), &tx.t("own.delTip"), crate::pagelook::Tone::Danger, true, |_| {});
                done = no || yes;
                if yes {
                    let kind = if k == Kind::Laser { "laser" } else { "plasma" };
                    let mut list = own_list(&stored(&own_key(kind), own, st));
                    list.retain(|p| text(p, "id") != id);
                    own.set(&own_key(kind), Value::Array(list).to_string());
                    *own_changed = true;
                }
            });
            if done {
                self.ask_del = None;
            }
        }
        if close {
            self.open = None;
        }
        made
    }

    /// „Meine Vorlagen“: gewählte Ebene / gewählten Schnitt merken, eigene Vorlage anlegen oder löschen
    #[allow(clippy::too_many_arguments)]
    fn own_section(&mut self, ui: &mut egui::Ui, k: Kind, libs: &mut Libs, own: &mut Store, st: &Settings, icons: &mut Icons, tx: &Texts, own_changed: &mut bool) -> Option<String> {
        let kind = if k == Kind::Laser { "laser" } else { "plasma" };
        let key = own_key(kind);
        let mut list = own_list(&stored(&key, own, st));
        let mut made = None;
        egui::Frame::new().stroke(egui::Stroke::new(1.0, BORDER_SUBTLE)).corner_radius(8).inner_margin(8).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                icons.paint(ui.ctx(), ui.painter(), "star", r, WARNING);
                ui.label(RichText::new(tx.t("own.title")).font(theme::font(10.4, W::Bold)).color(TEXT));
            });
            let items = libs.lib(k).items.clone();
            if self.own_src.is_empty() || !items.iter().any(|x| text(x, "id") == self.own_src) {
                self.own_src = items.first().map(|x| text(x, "id").to_string()).unwrap_or_default();
            }
            ui.horizontal(|ui| {
                let shown = items.iter().find(|x| text(x, "id") == self.own_src).map(|x| text(x, "name").to_string()).unwrap_or_default();
                crate::controls::combo(("own-src", kind)).selected_text(shown).width(300.0).show_ui(ui, |ui| {
                    for x in &items {
                        ui.selectable_value(&mut self.own_src, text(x, "id").to_string(), text(x, "name"));
                    }
                });
                let can = items.iter().any(|x| text(x, "id") == self.own_src);
                if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(170.0, 26.0)), Some("save"), &tx.t("own.save"), can).on_hover_text(tx.t("own.saveTip")).clicked() {
                    if let Some(x) = items.iter().find(|x| text(x, "id") == self.own_src) {
                        own_add(&mut list, text(x, "name"), x, new_own_id());
                        own.set(&key, Value::Array(list.clone()).to_string());
                        *own_changed = true;
                    }
                }
            });
            if list.is_empty() {
                ui.label(RichText::new(tx.t("own.empty")).font(theme::font(9.4, W::Regular)).color(DIM));
            }
            for p in &list {
                ui.horizontal(|ui| {
                    let w = ui.available_width() - 150.0;
                    ui.vertical(|ui| {
                        ui.set_width(w.max(120.0));
                        ui.label(RichText::new(text(p, "label")).font(theme::font(10.0, W::Semi)).color(TEXT));
                        ui.label(RichText::new(own_info(k, &p["data"], tx)).font(theme::font(9.2, W::Regular)).color(MUTED));
                    });
                    if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(104.0, 26.0)), Some("plus"), &tx.t("llib.pre.add"), true).clicked() {
                        let mut d = p["data"].clone();
                        d["name"] = p["label"].clone();
                        made = libs.add(k, &d);
                    }
                    if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(30.0, 26.0)), Some("delete"), "", true).on_hover_text(tx.t("own.delTip")).clicked() {
                        self.ask_del = Some((text(p, "id").to_string(), text(p, "label").to_string()));
                    }
                });
            }
        });
        made
    }
}

fn frame_list(ui: &mut egui::Ui, h: f32, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().stroke(egui::Stroke::new(1.0, BORDER_SUBTLE)).corner_radius(8).inner_margin(6).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt(id).max_height(h).auto_shrink([false, true]).show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Die Tabellen kommen unverändert aus src-wasm (laserpresets.rs, plasmapresets.rs) – hier die Stichproben, die die App zeigt
    #[test]
    fn preset_tables_are_the_apps() {
        let l = laser_table();
        assert_eq!(l["presets"].as_array().unwrap().len(), 27);
        assert_eq!(l["refWatt"], json!({ "diode": 10.0, "co2": 50.0, "fiber": 30.0 }));
        assert_eq!(l["lineInterval"], json!({ "diode": 0.08, "co2": 0.1, "fiber": 0.03 }));
        assert_eq!(l["presets"][0], json!({ "id": "ply3c", "mat": "plywood", "thick": 3, "op": "cut", "diode": [100, 300, 1], "co2": [60, 900, 1] }));
        let p = plasma_table();
        assert_eq!(p["amps"], json!([40.0, 60.0]));
        assert_eq!(p["presets"].as_array().unwrap().len(), 35);
        assert_eq!(p["presets"][0], json!({ "id": "mild40_1", "mat": "mild", "thick": 1.0, "amps": 40.0, "speed": 4000.0, "kerf": 1.3, "pierceHeight": 3.8, "pierceDelay": 0.1, "cutHeight": 1.5, "leadIn": 3.0 }));
    }

    #[test]
    fn laser_rows_like_the_app() {
        let tx = Texts::new("en");
        assert_eq!(read_kw("co2", "abc"), ("co2".into(), 50.0));
        assert_eq!(read_kw("xx", " 20W"), ("diode".into(), 20.0));
        assert_eq!(laser_load(&json!({ "kind": "fiber", "watt": 0 })), ("fiber".into(), 30.0));
        assert_eq!(laser_load(&Value::Null), ("diode".into(), 10.0));
        let (note, rows) = laser_rows("fiber", 30.0, &HashSet::new(), &tx);
        assert_eq!(note, tx.t("llib.pre.fiberNote"));
        // passende zuerst, Reihenfolge sonst wie in der Tabelle (stabil sortiert)
        let firsts: Vec<&str> = rows.iter().take(3).map(|r| r.id.as_str()).collect();
        assert_eq!(firsts, ["slatee", "anoe", "sse"]);
        assert!(rows.last().unwrap().off && rows.last().unwrap().vals == tx.t("llib.pre.unsuited"));
        let (_, d) = laser_rows("diode", 10.0, &HashSet::from(["ply3cdiode10".to_string()]), &tx);
        assert_eq!(d[0], LRow { id: "ply3c".into(), cut: true, name: "Plywood 3 mm cut".replace("Plywood", &tx.t("llib.mat.plywood")), vals: "100 % · 300 mm/min".into(), weak: String::new(), note: String::new(), off: true, done: true });
        // 5-W-Diode: mehr Durchgänge
        let (_, d5) = laser_rows("diode", 5.0, &HashSet::new(), &tx);
        let want = crate::rules::preset_values(&laser_table()["presets"][0], "diode", 5.0).unwrap();
        let more = if num(&want, "passes") > 1.0 { format!(" · {}×", js_num(num(&want, "passes"))) } else { String::new() };
        assert_eq!(d5[0].vals, format!("{} % · {} mm/min{more}", js_num(num(&want, "power")), js_num(num(&want, "speed"))));
    }

    #[test]
    fn laser_layer_values_and_engrave_goes_first() {
        let tx = Texts::new("de");
        let mut l = Libs::load(&Settings::from_map(Default::default()), &tx);
        let t = laser_table();
        let eng = t["presets"].as_array().unwrap().iter().find(|p| text(p, "id") == "plye").unwrap().clone();
        let lay = laser_layer(&eng, "co2", 40.0, &tx).unwrap();
        assert_eq!((text(&lay, "mode"), lay["air"].clone(), lay["interval"].clone()), ("fill", json!(false), json!(0.1)));
        assert_eq!(lay["notes"], json!(tx.tv("llib.pre.layerNote", &[("kind", tx.t("llib.pre.kind.co2")), ("w", "40".into())])));
        assert!(laser_layer(&t["presets"].as_array().unwrap().iter().find(|p| text(p, "id") == "glasse").unwrap().clone(), "diode", 10.0, &tx).is_none());
        let id = laser_add(&mut l, &eng, "co2", 40.0, &tx).unwrap();
        let items = &l.lib(Kind::Laser).items;
        let i = l.lib(Kind::Laser).pos(&id).unwrap();
        assert!(i == 0 || text(&items[i - 1], "mode") != "line");
        assert!(items[i + 1..].iter().any(|x| text(x, "mode") == "line") || items.len() == 1);
        assert_eq!(text(&items[i], "name"), laser_name(&eng, &tx));
    }

    #[test]
    fn plasma_presets_and_own_presets() {
        let tx = Texts::new("en");
        let p = &plasma_table()["presets"][5];
        assert_eq!(plasma_name(p, &tx), format!("{} 8 mm (40 A)", tx.t("plib.mat.mild")));
        assert_eq!(plasma_info(p, &tx), "550 mm/min · kerf 2.1 · pierce 4.5 mm / 1.5 s · cut height 1.5 mm");
        let c = plasma_cut(p, &tx);
        assert_eq!((c["speed"].clone(), c["amps"].clone(), c["thickness"].clone()), (json!(550.0), json!(40.0), json!(8.0)));
        assert_eq!(plasma_amps(&json!({ "amps": 60 })), 60.0);
        assert_eq!(plasma_amps(&json!({ "amps": 45 })), 40.0);
        // eigene Vorlagen: Kennung/Sync-Felder/Farbe weg, gleicher Name ersetzt
        let mut list = own_list(&json!([{ "id": "a", "label": "", "data": {} }, { "id": 3, "data": {} }, { "id": "b", "label": "x" }]));
        assert_eq!(list, vec![json!({ "id": "a", "label": "?", "data": {} })]);
        own_add(&mut list, " Birch ", &json!({ "id": "q", "color": "#f00", "power": 40, "updated": 1, "scan": [1] }), "o1".into());
        assert_eq!(list[1], json!({ "id": "o1", "label": "Birch", "data": { "power": 40 } }));
        own_add(&mut list, "Birch", &json!({ "power": 50 }), "o2".into());
        assert_eq!((list.len(), list[1]["id"].clone(), list[1]["data"]["power"].clone()), (2, json!("o1"), json!(50)));
        assert_eq!(own_info(Kind::Laser, &json!({ "power": 40, "speed": "1200" }), &tx), "40 % · 1200 mm/min · 1×");
        assert!(new_own_id().starts_with('o'));
    }

    #[test]
    fn preset_windows_draw_without_a_screen() {
        let tx = Texts::new("de");
        let st = Settings::from_map(Default::default());
        let mut l = Libs::load(&st, &tx);
        let dir = std::env::temp_dir().join(format!("cncc-pre-{}", std::process::id()));
        let mut own = Store::at(dir.join("n.json"));
        let mut icons = Icons::default();
        let ctx = egui::Context::default();
        for k in [Kind::Laser, Kind::Plasma] {
            let mut pr = Presets::default();
            pr.show(k, &own, &st);
            for _ in 0..2 {
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let (mut a, mut b) = (false, false);
                    pr.window(ui.ctx(), &mut l, &mut own, &st, &mut icons, &tx, &mut a, &mut b);
                });
            }
            assert_eq!(pr.open, Some(k));
        }
    }
}
