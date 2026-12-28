//! NACH „AUFS BETT“: was ein Generator außer seinen Formen noch ändert – Faltschachtel (eigene Ritz-/Perforations-Ebene vor
//! der Schnitt-Ebene, flache Falz-Tiefe beim Fräsen; fold_place in src-ui/gens2.rs), Puzzle über einem Bild (Maske am
//! ausgewählten Bild; pz_insert in gens5.rs) und QR-/Strichcode (`qrData` an den Formen, Doppelklick öffnet den Code
//! wieder und ersetzt ihn an seiner Stelle; src-ui/qrw.rs). Alles zusammen mit den Formen ein Rückgängig-Schritt
//! (Laser-Ebenen gehören wie bei der Testkarte nicht zum Rückgängig).
use crate::gens::{Ctx, OverImage};
use crate::project::{Project, LAYER_COLORS, MM_TO_PX};
use crate::shapes::{truthy, Pt};
use crate::texts::Texts;
use crate::App;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

// ------------------------------------------------------------------ Rohr-Zuschnitt

/// Drehachse passend zum Rohr: die Werte, die „Drehachse einstellen“ im Fenster ändert (rpjob::rotary_set)
pub fn tube_axis_patch(kind: &str, settings: &str, mode: &str) -> Option<Map<String, Value>> {
    if kind != "tubeCut" || !matches!(mode, "laser" | "mill") {
        return None;
    }
    let mut g = crate::gens::tube_cut::TubeCut::default();
    crate::gens::Generator::load(&mut g, settings);
    g.o.axis_patch().as_object().cloned()
}

/// Enden eines Rohrs für die Drehachse: Sie trennen es ab, also erst nach den Löchern – rechts, dann links am Futter
/// (`partOff`, sonst sortiert die Maschine nach kurzen Wegen). Beim Fräsen dazu gleich etwas tiefer als die Wand
fn finish_tube(made: &mut [Value], s: &Value, mill: bool) {
    if s["make"] == "paper" {
        return;
    }
    let depth = s["wall"].as_f64().unwrap_or(2.0) + 0.2;
    let mut cuts: Vec<&mut Value> = made.iter_mut().filter(|m| !truthy(m.get("isScore"))).collect();
    if mill {
        cuts.iter_mut().for_each(|c| c["millingDepth"] = (-depth).into());
    }
    for (c, n) in cuts.into_iter().rev().filter(|c| !truthy(c.get("closed"))).zip([2, 1]) {
        c["partOff"] = n.into();
    }
}

impl App {
    /// nach dem Einfügen eines Rohrs die Drehachse einschalten und einstellen, wenn der Haken gesetzt ist
    pub(crate) fn tube_axis(&mut self, kind: &str, settings: &str, mode: &str) {
        let Some(patch) = tube_axis_patch(kind, settings, mode) else { return };
        let mut v = crate::rpjob::rotary_load(&crate::settings::Settings::load());
        crate::rpjob::rotary_set(&mut v, &patch);
        crate::rpanel::store_keys(self, &[("cnc_craft_rotary", v.to_string())]);
        self.log(self.tx.t("tbc.axisDone"));
    }
}

// ------------------------------------------------------------------ Faltschachtel

/// feste Kennungen der Falz-Ebenen (FOLD_LAYER, PERF_LAYER der App)
pub const FOLD_LAYER: &str = "FOLD-SCORE";
pub const PERF_LAYER: &str = "FOLD-PERF";

fn st<'a>(l: &'a Value, k: &str) -> &'a str {
    l.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Die normale Schnitt-Ebene: die stärkste Linien-Ebene, die keine Falz-Ebene ist (find_cut_layer)
pub fn fold_cut_layer<'a>(list: &'a [Value], tx: &Texts) -> Option<&'a Value> {
    let (score, perf) = (tx.t("fold.layerScore"), tx.t("fold.layerPerf"));
    let is_fold = |l: &Value| [FOLD_LAYER, PERF_LAYER].contains(&st(l, "id")) || st(l, "name") == score || st(l, "name") == perf;
    let mut best: Option<(&Value, f64)> = None;
    for l in list.iter().filter(|l| st(l, "mode") == "line" && !is_fold(l)) {
        let p = l.get("power").and_then(Value::as_f64).unwrap_or(f64::NAN);
        if best.is_none_or(|(_, b)| p > b) {
            best = Some((l, p));
        }
    }
    best.map(|x| x.0)
}

/// was das Fenster über die Falz-Ebene zeigt (fold_layers): Name, Leistung, Tempo und die Leistung der Schnitt-Ebene
pub fn fold_info(list: &[Value], perf: bool, tx: &Texts) -> (String, f64, f64, Option<f64>) {
    let (id, name) = if perf { (PERF_LAYER, tx.t("fold.layerPerf")) } else { (FOLD_LAYER, tx.t("fold.layerScore")) };
    let n = |l: &Value, k: &str| l.get(k).and_then(Value::as_f64);
    let cut = fold_cut_layer(list, tx);
    let cut_power = cut.and_then(|c| n(c, "power"));
    match list.iter().find(|l| st(l, "id") == id).or_else(|| list.iter().find(|l| st(l, "name") == name)) {
        Some(l) => (st(l, "name").to_string(), n(l, "power").unwrap_or(f64::NAN), n(l, "speed").unwrap_or(f64::NAN), cut_power),
        None if perf => (name, cut_power.unwrap_or(100.0), cut.and_then(|c| n(c, "speed")).unwrap_or(300.0), cut_power),
        None => (name, 15.0, 1500.0, cut_power),
    }
}

/// erste freie Ebenen-Farbe (freeColor)
fn free_color(list: &[Value]) -> Option<&'static str> {
    LAYER_COLORS.iter().copied().find(|c| !list.iter().any(|l| st(l, "color") == *c))
}

/// Ebene mit fester Kennung holen (Kennung, sonst Name) oder anlegen und vor die Ebene `before` schieben
/// (ensureLayerBefore in src/laserLayers.ts): eine vorhandene behält ihre Werte, ist aber danach sicher eine Linien-Ebene
pub fn ensure_layer_before(list: &mut Vec<Value>, id: &str, data: &Map<String, Value>, before: &str) -> String {
    let name = data.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    let i = match list.iter().position(|l| st(l, "id") == id).or_else(|| list.iter().position(|l| st(l, "name") == name)) {
        Some(i) => {
            if st(&list[i], "mode") != "line" {
                list[i]["mode"] = "line".into();
                list[i] = crate::layercuts::laser_sanitize(&list[i]);
            }
            i
        }
        None => {
            let mut m = data.clone();
            m.insert("mode".into(), "line".into());
            m.insert("color".into(), free_color(list).unwrap_or(LAYER_COLORS[3]).into());
            m.insert("id".into(), id.into());
            list.push(crate::layercuts::laser_sanitize(&Value::Object(m)));
            list.len() - 1
        }
    };
    let got = st(&list[i], "id").to_string();
    if let Some(to) = list.iter().position(|l| st(l, "id") == before).filter(|to| i > *to) {
        let l = list.remove(i);
        list.insert(to, l);
    }
    got
}

/// Formen der Faltschachtel fertig machen: offene Linien sind Falz (oder Perforation), geschlossene der Schnitt.
/// Am Laser bekommt der Falz seine eigene Ebene, die vor der Schnitt-Ebene kommt; an der Fräse geht die Kontur ganz durch
/// und der Falz nur flach hinein
pub fn finish_fold(made: &mut [Value], settings: &Value, laser: bool, project: &mut Project, tx: &Texts, seed: &mut u64) {
    let perf = laser && settings["foldOut"] == "perforate";
    let th = settings["thickness"].as_f64().unwrap_or(0.5);
    let mut ids: Option<(String, String)> = None;
    if laser {
        if !project.data.get("laserLayers").is_some_and(Value::is_array) {
            project.data.insert("laserLayers".into(), json!([]));
        }
        if let Some(Value::Array(list)) = project.data.get_mut("laserLayers") {
            let cut = match fold_cut_layer(list, tx) {
                Some(c) => c.clone(),
                None => {
                    // addLayer: immer eine neue Ebene, auch wenn es schon eine (Füll-)Ebene dieses Namens gibt
                    let id = loop {
                        let id = format!("L{}", &crate::edit::new_id(seed)[..6]);
                        if !list.iter().any(|l| st(l, "id") == id) {
                            break id;
                        }
                    };
                    let color = free_color(list).unwrap_or(LAYER_COLORS[list.len() % LAYER_COLORS.len()]);
                    let c = crate::layercuts::laser_sanitize(
                        &json!({ "id": id, "name": tx.t("laser.defCut"), "color": color, "mode": "line", "power": 100, "speed": 300, "passes": 1, "air": true }),
                    );
                    list.push(c.clone());
                    c
                }
            };
            let cut_id = st(&cut, "id").to_string();
            let mut d = Map::new();
            let fold = if perf {
                d.insert("name".into(), tx.t("fold.layerPerf").into());
                for k in ["power", "speed", "passes", "air"] {
                    d.insert(k.into(), cut.get(k).cloned().unwrap_or(Value::Null));
                }
                ensure_layer_before(list, PERF_LAYER, &d, &cut_id)
            } else {
                d.insert("name".into(), tx.t("fold.layerScore").into());
                for (k, v) in [("power", json!(15)), ("speed", json!(1500)), ("passes", json!(1)), ("air", json!(false))] {
                    d.insert(k.into(), v);
                }
                ensure_layer_before(list, FOLD_LAYER, &d, &cut_id)
            };
            ids = Some((cut_id, fold));
        }
    }
    for s in made {
        let fold = !truthy(s.get("closed"));
        s["millingDepth"] = if fold { -(th * 0.4).min(0.3) } else { -th }.into();
        if fold {
            s["foldLine"] = true.into();
            // Perforation ist kein Anritzen: andere Rolle
            if !perf {
                s["isScore"] = true.into();
            }
        }
        if let Some((c, f)) = &ids {
            s["laserLayerId"] = if fold { f } else { c }.clone().into();
        } else if let Some(o) = s.as_object_mut() {
            o.shift_remove("laserLayerId");
        }
    }
}

/// Nacharbeit je Generator vor dem Einfügen (main.rs)
pub fn finish(mut made: Vec<Value>, kind: &str, settings: &str, mode: &str, project: &mut Project, tx: &Texts, seed: &mut u64) -> Vec<Value> {
    if kind == "foldBox" && !made.is_empty() {
        let s: Value = serde_json::from_str(settings).unwrap_or(Value::Null);
        finish_fold(&mut made, &s, mode == "laser", project, tx, seed);
    }
    if kind == "layerOrnament" && !made.is_empty() {
        let s: Value = serde_json::from_str(settings).unwrap_or(Value::Null);
        finish_tones(&mut made, &s, mode, project, tx, seed);
    }
    if kind == "tubeCut" {
        finish_tube(&mut made, &serde_json::from_str(settings).unwrap_or_default(), mode == "mill");
    }
    if kind == "tray" && mode == "mill" {
        let s: Value = serde_json::from_str(settings).unwrap_or(Value::Null);
        finish_tray(&mut made, &s);
    }
    if kind == "cutBoard" && mode == "mill" {
        let s: Value = serde_json::from_str(settings).unwrap_or(Value::Null);
        finish_board(&mut made, &s);
    }
    made
}

/// Schneidebrett: Rille und Mulden bekommen ihre Tiefe, der Umriss geht durch das ganze Brett. Gravuren (-0,5 mm) bleiben.
/// Die Rille ist eine Linie oder ein Ring aus zwei Taschen; in ihrem Inneren (oder ohne Rille für sich) liegen die Mulden
fn finish_board(made: &mut [Value], s: &Value) {
    let num = |k: &str| s[k].as_f64().filter(|v| v.is_finite());
    let (Some(block), Some(groove), Some(well)) = (num("block"), num("gd"), num("wd")) else { return };
    let cut = |q: &Value| q["millingDepth"].as_f64() == Some(-2.0);
    let pockets: Vec<(usize, String, [f64; 4])> = made
        .iter()
        .enumerate()
        .filter(|(_, q)| cut(q) && q["millingMode"] == "pocket")
        .map(|(i, q)| {
            let v = |k: &str| q[k].as_f64().unwrap_or(0.0);
            (i, q["groupId"].to_string(), [v("x"), v("y"), v("x") + v("w"), v("y") + v("h")])
        })
        .collect();
    let holds = |a: &(usize, String, [f64; 4]), b: &(usize, String, [f64; 4])| a.1 == b.1 && a.2[0] < b.2[0] && a.2[1] < b.2[1] && a.2[2] > b.2[2] && a.2[3] > b.2[3];
    let deep: HashMap<usize, f64> = pockets
        .iter()
        .map(|p| {
            let (around, within) = (pockets.iter().filter(|q| holds(q, p)).count(), pockets.iter().any(|q| holds(p, q)));
            (p.0, if around == 1 || around == 0 && within { groove } else { well })
        })
        .collect();
    let max = (block - 0.5).max(0.1);
    for (i, q) in made.iter_mut().enumerate().filter(|(_, q)| cut(q)) {
        q["millingDepth"] = json!(match deep.get(&i) {
            Some(d) => -d.min(max),
            None if q["millingMode"] == "on-line" => -groove.min(max),
            None => -block,
        });
    }
}

/// Tablett aus einem Stück: Mulden bis auf den Boden, der Umriss durch das ganze Brett. Gravuren (-0,5 mm) bleiben
fn finish_tray(made: &mut [Value], s: &Value) {
    let num = |k: &str| s[k].as_f64().filter(|v| v.is_finite());
    let (Some(block), Some(floor)) = (num("block"), num("floor")) else { return };
    if s["build"] != "solid" {
        return;
    }
    for q in made.iter_mut().filter(|q| q["millingDepth"].as_f64() == Some(-2.0)) {
        q["millingDepth"] = json!(if q["millingMode"] == "pocket" { -(block - floor).max(0.1) } else { -block });
    }
}

// ------------------------------------------------------------------ Schicht-Anhänger

/// Gravur in drei Stufen (`loTone` 1 hell, 2 mittel, 3 dunkel an den Formen): Laser – je Stufe eine Füll-Ebene
/// „Gravur hell/mittel/dunkel“ mit der Leistung aus dem Fenster (`pow`, `engSpeed`); Fräsen – je Stufe die Tiefe
/// (`depth`). Danach ist `loTone` wieder weg
pub fn finish_tones(made: &mut [Value], settings: &Value, mode: &str, project: &mut Project, tx: &Texts, seed: &mut u64) {
    let num = |k: &str, i: usize, d: f64| settings[k][i].as_f64().filter(|v| v.is_finite()).unwrap_or(d);
    let speed = settings["engSpeed"].as_f64().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(3000.0);
    let mut ids: [Option<String>; 3] = Default::default();
    for s in made.iter_mut() {
        let Some(t) = s.get("loTone").and_then(Value::as_u64).filter(|t| (1..=3).contains(t)) else { continue };
        let k = t as usize - 1;
        if mode == "laser" {
            if ids[k].is_none() {
                let mut d = Map::new();
                for (key, v) in [("mode", json!("fill")), ("power", json!(num("pow", k, [20.0, 40.0, 70.0][k]).clamp(1.0, 100.0))), ("speed", json!(speed)), ("passes", json!(1)), ("interval", json!(0.1))] {
                    d.insert(key.into(), v);
                }
                let name = tx.tv("lo.toneLayer", &[("tone", tx.t(&format!("lo.tone.{t}")))]);
                ids[k] = Some(project.ensure_layer(&name, &d, seed));
            }
            if let Some(id) = &ids[k] {
                s["laserLayerId"] = id.clone().into();
            }
        } else if mode == "mill" {
            s["millingDepth"] = json!(-num("depth", k, [0.3, 0.6, 1.0][k]).clamp(0.05, 10.0));
        }
        if let Some(m) = s.as_object_mut() {
            m.remove("loTone");
        }
    }
}

// ------------------------------------------------------------------ Puzzle über einem Bild

/// Formen einfügen und im selben Schritt das Bild darunter auf den Puzzle-Umriss begrenzen (`img.mask`)
pub fn add_over(ed: &mut crate::edit::Editor, p: &mut Project, new: Vec<Value>, over: Option<&OverImage>) {
    let Some((o, ring)) = over.and_then(|o| o.ring.as_ref().map(|r| (o, r))).filter(|_| !new.is_empty()) else {
        ed.add(p, new);
        return;
    };
    let q: Vec<Pt> = ring.iter().map(|p| Pt { x: p[0] * MM_TO_PX, y: p[1] * MM_TO_PX }).collect();
    ed.change(p, |shapes, sel, _| {
        if let Some(im) = shapes.iter_mut().find(|s| st(s, "id") == o.id && s.get("img").is_some_and(Value::is_object)) {
            if let Some(uv) = crate::imgtools::uvs(im, &q) {
                im["img"]["mask"] = json!([uv]);
            }
        }
        let start = shapes.len();
        shapes.extend(new);
        *sel = (start..shapes.len()).collect();
    });
}

// ------------------------------------------------------------------ QR- und Strichcode

/// Ebene, Werkzeug und Tiefe eines bearbeiteten Codes bleiben
const KEEP: [&str; 4] = ["laserLayerId", "toolId", "plasmaCutId", "millingDepth"];

thread_local! {
    /// Gruppe des Codes, der gerade im Fenster bearbeitet wird
    static EDIT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Formen eines Codes: gleiche Gruppe und `qrData`
fn members(shapes: &[Value], gid: &str) -> BTreeSet<usize> {
    shapes.iter().enumerate().filter(|(_, s)| st(s, "groupId") == gid && truthy(s.get("qrData"))).map(|(i, _)| i).collect()
}

/// neue Formen des Codes und die Stellen der alten: an der Stelle der alten, sonst 10 mm vom Rand. None = passt nicht
fn qr_new(shapes: &[Value], d: &Value, gid: Option<&str>, seed: &mut u64) -> Option<(Vec<Value>, BTreeSet<usize>)> {
    let old = gid.map(|g| members(shapes, g)).unwrap_or_default();
    let list: Vec<Value> = old.iter().map(|&i| shapes[i].clone()).collect();
    let (x, y) = crate::shapes::group_bounds(&list).map(|b| (b.min_x, b.min_y)).unwrap_or((10.0 * MM_TO_PX, 10.0 * MM_TO_PX));
    let group = match gid.filter(|_| !old.is_empty()) {
        Some(g) => g.to_string(),
        None => format!("qr-{}", crate::edit::new_id(seed)),
    };
    let mut made = crate::serialwin::code_shapes(d, x, y, &group, seed)?;
    if let Some(m0) = list.first() {
        for s in &mut made {
            for k in KEEP {
                if let Some(v) = m0.get(k) {
                    s[k] = v.clone();
                }
            }
        }
    }
    Some((made, old))
}

impl App {
    /// Doppelklick auf einen QR-/Strichcode: Fenster mit seinen Werten öffnen. false = kein Code
    pub(crate) fn qr_edit(&mut self, i: usize) -> bool {
        let Some(s) = self.project.shapes().get(i) else { return false };
        if !s.get("qrData").is_some_and(Value::is_object) {
            return false;
        }
        let (gid, d) = (st(s, "groupId").to_string(), s["qrData"].to_string());
        self.gens.set_around(Default::default());
        if !self.gens.open_edit("qrCode", &d, &[]) {
            return false;
        }
        EDIT.with(|e| *e.borrow_mut() = Some(gid));
        true
    }

    /// „Einfügen“ im QR-Fenster: neuer Code oder der bearbeitete an seiner Stelle, ein Schritt
    pub(crate) fn qr_placed(&mut self, settings: &str, edit: bool, done: String) {
        let gid = EDIT.with(|e| e.borrow_mut().take()).filter(|_| edit);
        let d: Value = serde_json::from_str(settings).unwrap_or(Value::Null);
        match qr_new(self.project.shapes(), &d, gid.as_deref().filter(|g| !g.is_empty()), &mut self.seed) {
            Some((made, old)) => {
                self.ed.replace(&mut self.project, &old, made);
                self.refresh(false);
                self.log(done);
            }
            None => {
                let m = self.tx.t("qr.tooLong");
                self.log(m);
            }
        }
    }

    /// Auswahl, Ebenen und letzte Box fürs nächste Generator-Fenster (vor dem Öffnen)
    pub(crate) fn gens_around(&mut self, with_selection: bool) {
        let layers = self.project.data.get("laserLayers").and_then(Value::as_array).cloned().unwrap_or_default();
        let sel = if with_selection { self.ed.selected(&self.project) } else { Vec::new() };
        let a = crate::gens::around::Around::of(&sel, layers);
        self.gens.set_around(a);
    }
}

/// Zeilen im Fenster der Faltschachtel zur Falz-Ebene: (Info, Warnung) wie src-ui/fold.rs
pub fn fold_notes(c: &Ctx, list: &[Value], perf: bool) -> (String, Option<String>) {
    use crate::jsmath::to_fixed;
    let (name, p, f, cut) = fold_info(list, perf, c.tx);
    let info = c.tx.tv(if perf { "fold.infoPerf" } else { "fold.infoLayer" }, &[("name", name.clone()), ("p", to_fixed(p, 1)), ("f", to_fixed(f, 0))]);
    let warn = if perf {
        Some(c.tx.t("fold.warnPerf"))
    } else {
        cut.filter(|cp| p >= cp * 0.5).map(|cp| c.tx.tv("fold.warnPower", &[("name", name), ("p", to_fixed(p, 1)), ("cut", to_fixed(cp, 1))]))
    };
    (info, warn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gens::{fold_box::FoldBox, place_all, Generator, Lay};

    fn project(layers: Value) -> Project {
        Project::parse(&json!({ "format": "cnc-craft-project", "version": 1, "shapes": [], "laserLayers": layers }).to_string()).ok().unwrap()
    }
    fn box_shapes(mode: &str, settings: &str, p: &mut Project) -> Vec<Value> {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [600.0, 600.0], mode, tool_d: None };
        let mut g = FoldBox::default();
        g.load(settings);
        let mut seed = 5;
        let (made, _) = place_all(&g.build(&c), &[], c.bed, Lay { cut: Some("c1"), mark: Some("c1"), eng: Some("c1") }, None, "foldbox", &mut seed);
        finish(made, "foldBox", &g.save(), mode, p, &tx, &mut seed)
    }
    fn layers(p: &Project) -> Vec<(String, f64, f64)> {
        p.data["laserLayers"].as_array().unwrap().iter().map(|l| (st(l, "id").to_string(), l["power"].as_f64().unwrap(), l["speed"].as_f64().unwrap())).collect()
    }

    /// Laser: Falz auf eigener schwacher Ebene vor dem Schnitt – nie in der Schnitt-Ebene
    #[test]
    fn folds_get_their_own_layer_before_the_cut() {
        let cuts = json!([{ "id": "f", "name": "Fill", "color": "#ff4040", "mode": "fill", "power": 30, "speed": 2000 }, { "id": "c1", "name": "Cut", "color": "#3d8bff", "mode": "line", "power": 90, "speed": 400, "passes": 2, "air": true }]);
        let mut p = project(cuts.clone());
        let made = box_shapes("laser", "{}", &mut p);
        let l = layers(&p);
        assert_eq!((l.len(), l[0].0.as_str()), (3, "f"));
        assert_eq!(l[1..], [(FOLD_LAYER.to_string(), 15.0, 1500.0), ("c1".to_string(), 90.0, 400.0)]);
        let (folds, cut): (Vec<&Value>, Vec<&Value>) = made.iter().partition(|s| s["closed"] == false);
        assert!(folds.len() >= 6 && !cut.is_empty());
        assert!(folds.iter().all(|s| s["laserLayerId"] == FOLD_LAYER && s["foldLine"] == true && s["isScore"] == true && s["millingDepth"] == -0.2));
        assert!(cut.iter().all(|s| s["laserLayerId"] == "c1" && s.get("foldLine").is_none() && s["millingDepth"] == -0.5));
        assert!(st(&made[0], "groupId").starts_with("foldbox-"));
        // noch einmal: dieselbe Ebene, von Hand geänderte Werte bleiben
        p.data["laserLayers"][1]["power"] = 22.into();
        box_shapes("laser", "{}", &mut p);
        assert_eq!((layers(&p).len(), layers(&p)[1].1), (3, 22.0));
        // Perforation: eigene Ebene mit den Werten des Schnitts, kein Ritzen
        let mut p = project(cuts);
        let made = box_shapes("laser", r#"{"foldOut":"perforate"}"#, &mut p);
        assert_eq!(layers(&p)[1], (PERF_LAYER.to_string(), 90.0, 400.0));
        assert!(made.iter().filter(|s| s["closed"] == false).all(|s| s["laserLayerId"] == PERF_LAYER && s["foldLine"] == true && s.get("isScore").is_none()));
    }

    #[test]
    fn without_a_cut_layer_one_is_made_and_the_mill_gets_depths() {
        let mut p = project(json!([]));
        let made = box_shapes("laser", "{}", &mut p);
        let l = layers(&p);
        assert_eq!((l.len(), l[0].0.as_str(), l[1].1, l[1].2), (2, FOLD_LAYER, 100.0, 300.0));
        assert_eq!(made.last().unwrap()["laserLayerId"], l[1].0.as_str());
        let mut p = project(json!([]));
        let made = box_shapes("mill", r#"{"thickness":2}"#, &mut p);
        assert!(layers(&p).is_empty());
        assert!(made.iter().all(|s| s.get("laserLayerId").is_none() && s["millingDepth"] == if s["closed"] == true { -2.0 } else { -0.3 }));
    }

    #[test]
    fn window_names_the_layer_and_warns_about_its_power() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [600.0, 600.0], mode: "laser", tool_d: None };
        let weak = [json!({ "id": "c", "mode": "line", "power": 20, "speed": 100 })];
        assert_eq!(fold_info(&weak, false, &tx), (tx.t("fold.layerScore"), 15.0, 1500.0, Some(20.0)));
        assert!(fold_notes(&c, &weak, false).1.is_some());
        let strong = [json!({ "id": "c", "mode": "line", "power": 90, "speed": 100 })];
        assert!(fold_notes(&c, &strong, false).1.is_none());
        assert_eq!(fold_info(&strong, true, &tx).1, 90.0);
        assert!(fold_notes(&c, &[], false).1.is_none());
    }

    #[test]
    fn codes_carry_their_data_and_are_replaced_in_place() {
        let mut seed = 3;
        let d = json!({ "text": "Nr {n}", "size": 20.0, "ecc": "M", "kind": "qr", "height": 15.0 });
        let (made, old) = qr_new(&[], &d, None, &mut seed).unwrap();
        assert!(old.is_empty() && made.iter().all(|s| s["qrData"] == d && st(s, "groupId").starts_with("qr-")));
        let b = crate::shapes::group_bounds(&made).unwrap();
        assert_eq!((b.min_x, b.min_y), (20.0, 20.0));
        // Seriennummern sehen den Text
        assert_eq!(crate::serialwin::template_texts(&made)[0], "Nr {n}");
        // verschoben, eigene Ebene; andere Form dazwischen bleibt
        let mut all = vec![json!({ "id": "x", "type": "circle" })];
        for mut s in made {
            crate::shapes::translate_shape(&mut s, 100.0, 60.0);
            s["laserLayerId"] = "L9".into();
            all.push(s);
        }
        let gid = st(&all[1], "groupId").to_string();
        let d2 = json!({ "text": "12345670", "size": 30.0, "ecc": "M", "kind": "code128", "height": 12.0 });
        let (new, old) = qr_new(&all, &d2, Some(&gid), &mut seed).unwrap();
        assert_eq!(old, (1..all.len()).collect());
        let b = crate::shapes::group_bounds(&new).unwrap();
        assert!((b.min_x - 120.0).abs() < 1e-9 && (b.min_y - 80.0).abs() < 1e-9, "{b:?}");
        assert!(new.iter().all(|s| s["laserLayerId"] == "L9" && s["groupId"] == gid.as_str() && s["qrData"] == d2));
        assert!(qr_new(&all, &json!({ "text": "12", "kind": "ean13", "size": 30.0 }), Some(&gid), &mut seed).is_none());
    }

    /// Puzzle über einem Bild: Linien und Maske in einem Schritt, das Bild bleibt
    #[test]
    fn puzzle_outline_masks_the_picture_below_in_one_step() {
        let mut p = project(json!([]));
        let im = crate::imgcut::tests::image("pic");
        let mut ed = crate::edit::Editor::new(1);
        ed.add(&mut p, vec![im.clone()]);
        let before = p.shapes().to_vec();
        let n = ed.steps().len();
        let b = crate::shapes::shape_bounds(&im).unwrap();
        let mm = |x: f64, y: f64| [x / MM_TO_PX, y / MM_TO_PX];
        let ring = vec![mm(b.min_x, b.min_y), mm(b.max_x, b.min_y), mm(b.max_x, b.max_y)];
        let line = json!({ "id": "l", "type": "polyline", "closed": true, "points": [{ "x": 0, "y": 0 }, { "x": 9, "y": 0 }, { "x": 9, "y": 9 }] });
        add_over(&mut ed, &mut p, vec![line], Some(&OverImage { id: "pic".into(), ring: Some(ring) }));
        assert_eq!((p.shapes().len(), ed.steps().len()), (2, n + 1));
        assert_eq!(p.shapes()[0]["img"]["mask"][0].as_array().unwrap().len(), 3);
        assert_eq!(ed.sel.iter().copied().collect::<Vec<_>>(), vec![1]);
        ed.undo(&mut p);
        assert_eq!(p.shapes(), &before[..]);
    }

    #[test]
    fn layered_ornament_shades_get_their_own_layers_or_depths() {
        let tx = Texts::new("en");
        let mut p = project(json!([]));
        let mut seed = 3u64;
        let made = vec![json!({ "id": "a", "loTone": 1 }), json!({ "id": "b", "loTone": 3 }), json!({ "id": "c", "loTone": 1 }), json!({ "id": "d" })];
        let mut m = made.clone();
        finish_tones(&mut m, &json!({ "pow": [15, 40, 80], "engSpeed": 2500 }), "laser", &mut p, &tx, &mut seed);
        let layers = p.data["laserLayers"].as_array().unwrap().clone();
        assert_eq!(layers.len(), 2);
        assert_eq!(m[0]["laserLayerId"], m[2]["laserLayerId"]);
        assert_ne!(m[0]["laserLayerId"], m[1]["laserLayerId"]);
        assert!(m[3].get("laserLayerId").is_none());
        assert!(m.iter().all(|s| s.get("loTone").is_none()));
        let light = layers.iter().find(|l| l["id"] == m[0]["laserLayerId"]).unwrap();
        assert_eq!(light["name"], tx.tv("lo.toneLayer", &[("tone", tx.t("lo.tone.1"))]));
        assert_eq!((light["mode"].as_str(), light["power"].as_f64(), light["speed"].as_f64()), (Some("fill"), Some(15.0), Some(2500.0)));
        // placing again uses the same layers (by name) with the new values
        let mut m2 = made.clone();
        finish_tones(&mut m2, &json!({ "pow": [25, 40, 80] }), "laser", &mut p, &tx, &mut seed);
        assert_eq!(p.data["laserLayers"].as_array().unwrap().len(), 2);
        assert_eq!(m2[0]["laserLayerId"], m[0]["laserLayerId"]);
        // milling: depth per shade, default 0.3 / 0.6 / 1.0 mm
        let mut m3 = made.clone();
        finish_tones(&mut m3, &json!({}), "mill", &mut p, &tx, &mut seed);
        assert_eq!((m3[0]["millingDepth"].as_f64(), m3[1]["millingDepth"].as_f64()), (Some(-0.3), Some(-1.0)));
        assert!(m3[3].get("millingDepth").is_none());
    }

    #[test]
    fn layered_ornament_lines_carry_their_shade_onto_the_bed() {
        let tx = Texts::new("en");
        let g = crate::gens::layer_orn::LayerOrnament::default();
        let c = Ctx { tx: &tx, bed: [400.0, 300.0], mode: "laser", tool_d: None };
        let out = g.build(&c);
        let mut seed = 5u64;
        let lay = Lay { cut: Some("cut"), mark: Some("mark"), eng: Some("fill") };
        let made = place_all(&out, &[], c.bed, lay, None, "layerOrnament", &mut seed).0;
        let toned: Vec<&Value> = made.iter().filter(|s| s.get("loTone").is_some()).collect();
        assert!(!toned.is_empty());
        assert!(toned.iter().all(|s| s["millingMode"] == "pocket" && s["laserLayerId"] == "fill"));
        let mut p = project(json!([]));
        let done = finish(made, "layerOrnament", &g.save(), "laser", &mut p, &tx, &mut seed);
        assert!(done.iter().all(|s| s.get("loTone").is_none()));
        // back dark, middle medium, front light: three engraving layers
        assert_eq!(p.data["laserLayers"].as_array().unwrap().len(), 3);
    }

    /// Tablett aus einem 20er Brett mit 6 mm Boden: Mulde 14 tief, Umriss und Griffe 20, die Gravur bleibt flach
    #[test]
    fn a_solid_tray_gets_its_depths() {
        use crate::gens::{place_all, Ctx, Generator};
        let tx = Texts::new("en");
        let mut p = project(json!([]));
        for (set, depths) in [(r#"{"text":"A"}"#, vec![-20.0, -14.0, -0.5]), (r#"{"text":"A","build":"layers"}"#, vec![-2.0, -0.5])] {
            let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode: "mill", tool_d: Some(6.0) };
            let mut g = crate::gens::wood_tray::WoodTray::default();
            g.load(set);
            let mut seed = 1;
            let made = place_all(&g.build(&c), &[], c.bed, Default::default(), None, "tray", &mut seed).0;
            let done = finish(made, "tray", &g.save(), "mill", &mut p, &tx, &mut seed);
            let mut got: Vec<f64> = done.iter().filter_map(|s| s["millingDepth"].as_f64()).collect();
            got.sort_by(f64::total_cmp);
            got.dedup();
            assert_eq!(got, depths, "{set}");
            assert!(done.iter().filter(|s| s["millingDepth"] == json!(-14.0)).all(|s| s["millingMode"] == "pocket"));
        }
    }

    /// Schneidebrett 20 dick: Rille 4, Mulden 10, Umriss und Loch 20 tief – ob die Rille ein Ring ist oder eine Linie
    #[test]
    fn a_cutting_board_gets_its_depths() {
        use crate::gens::{place_all, Ctx, Generator};
        let tx = Texts::new("en");
        let mut p = project(json!([]));
        for (tool, set, want) in [
            (3.0, r#"{"names":"Al, Bo","wells":2,"hang":12}"#, [4, 4, 4, 0]),
            (8.0, r#"{"names":"Al, Bo","wells":2,"hang":12}"#, [2, 4, 4, 2]),
            (3.0, r#"{"names":"Al, Bo","wells":1,"hang":12,"groove":false}"#, [0, 2, 4, 0]),
            (3.0, r#"{"names":"Al, Bo","wells":4,"well":120,"hang":12}"#, [4, 0, 4, 0]),
            (3.0, r#"{"names":"Al, Bo","wells":1,"hang":12,"gd":10}"#, [0, 6, 4, 0]),
        ] {
            let c = Ctx { tx: &tx, bed: [900.0, 600.0], mode: "mill", tool_d: Some(tool) };
            let mut g = crate::gens::cut_board::CutBoard::default();
            g.load(set);
            let mut seed = 1;
            let made = place_all(&g.build(&c), &[], c.bed, Default::default(), None, "cutBoard", &mut seed).0;
            let done = finish(made, "cutBoard", &g.save(), "mill", &mut p, &tx, &mut seed);
            let n = |d: f64| done.iter().filter(|s| s["millingDepth"] == json!(d)).count();
            let line = done.iter().filter(|s| s["millingDepth"] == json!(-4.0) && s["millingMode"] == "on-line").count();
            assert_eq!([n(-4.0), n(-10.0), n(-20.0), line], want, "{tool} {set}");
            assert!(n(-0.5) > 0 && n(-2.0) == 0, "{set}");
        }
    }
}
