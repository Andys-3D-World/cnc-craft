//! GENERATOR-LÄUFE WIE IN DER APP (src-ui/genedit.rs, src/editor/genRun.ts): nach „Aufs Bett“ werden die neuen Formen
//! aufgeräumt und geprüft (Punkte fast aufeinander weg, Warnung über dem Bett `gen.warnBed`, zu dünne Stege `gen.warnWeb`)
//! und als Lauf gekennzeichnet (`gen` an jeder Form: Kennung, Art, Einstellungen, Merkmale – genrun.rs tag_run).
//! Rechtsklick „Mit Generator bearbeiten“ öffnet dasselbe Fenster mit den Werten des Laufs (vorher die Warnung, was von
//! Hand geändert wurde, check_run); OK ersetzt die alten Teile durch die neuen an derselben Stelle (ein Rückgängig-Schritt,
//! carry_settings + replace_run + tag_run wie editNow). Rechnungen aus core/src/genrun.rs und genresult.rs.
use crate::genresult::{clean_points, min_web_for, outside_bed, thinnest_web};
use crate::genrun::{carry_settings, check_run, read_gen, replace_run, role_of, tag_run};
use crate::jsmath::{js_num, to_fixed};
use crate::project::MM_TO_PX;
use crate::texts::Texts;
use crate::App;
use eframe::egui;
use serde_json::{json, Value};
use std::cell::RefCell;

/// Kennungen der Generatoren in Projektdateien (GENERATORS in src/editor/genEdit.ts – nicht umbenennen)
const APP_TYPES: [&str; 92] = [
    "box", "mandala", "birdhouse", "ornament", "gear", "hinge", "scale", "joint", "shelf", "divider", "vent", "own", "birth", "letterTopper", "puzzle", "wordTiles", "shadowBox",
    "slotOrnament", "name", "materialTest", "foldBox", "candyHolder", "testCard", "shapeBox", "family", "label", "keychain", "frame",
    // nur im eigenständigen Programm
    "layerOrnament", "standee", "slatWall", "wordArt", "wingRibs", "pegWall", "ledSign", "ringArt", "soundArt", "tubeCut", "oneSign", "gateFill", "metalPart",
    "phoneStand", "letterStencil", "perpCal", "lamp", "gameBoard", "coatRack", "tray", "gardenHouse",
    "wallClock", "coasters", "growthChart", "fireBasket", "stool", "gardenStake",
    "tierStand", "teaLight", "bookEnds", "wineRack",
    "penHolder", "cableHolder", "plantStand", "marbleRun",
    "bitHolder", "diceTower", "placeCard", "windSpinner",
    "moneyBox", "headphoneStand", "medalHanger", "napkinHolder",
    "laptopStand", "eggStand", "loom", "adventCal", "animals",
    "vehicle", "jewelStand", "rollHolder", "brainGame",
    "villageHouse", "petBowl", "cutBoard", "cleat", "shopGauge", "easel", "spinTop", "fourRow",
    "candleArch", "mobile", "trellis", "clampKit",
];

/// Befehls-Name des Probestücks → Kennung der App (None = in der App nicht bearbeitbar, z. B. QR-Code)
pub fn app_type(key: &str) -> Option<&'static str> {
    let k = match key {
        "boxgen" => "box",
        "nameGen" => "name",
        k => k,
    };
    APP_TYPES.iter().copied().find(|t| *t == k)
}
/// Kennung der App → Befehls-Name des Probestücks
pub fn native_key(ty: &str) -> &str {
    match ty {
        "box" => "boxgen",
        "name" => "nameGen",
        t => t,
    }
}

/// check_made: Punkte aufräumen, dann Warnungen (Texte für die Konsole). `bed` in mm, `mode` = Maschinen-Art
pub fn check_made(made: &mut [Value], bed: [f64; 2], mode: &str, tx: &Texts) -> Vec<String> {
    let k = MM_TO_PX;
    for q in made.iter_mut() {
        if q.get("type").and_then(Value::as_str) != Some("polyline") {
            continue;
        }
        let Some(pts) = q.get("points").and_then(Value::as_array) else { continue };
        let n = pts.len();
        // Listen, die zu den Punkten gehören (z. B. Griffe von Kurven), müssen zusammenpassen: dann nicht anfassen
        let same_len = q.as_object().is_some_and(|o| o.iter().any(|(key, v)| key != "points" && v.as_array().is_some_and(|a| a.len() == n)));
        if same_len || n < 2 {
            continue;
        }
        let xy: Vec<[f64; 2]> = pts.iter().map(|p| [num(p.get("x")), num(p.get("y"))]).collect();
        let closed = q.get("closed") == Some(&Value::Bool(true));
        let keep = clean_points(&xy, closed, 0.01 * k);
        if keep.len() != n {
            let kept: Vec<Value> = keep.iter().map(|&i| pts[i].clone()).collect();
            q["points"] = Value::Array(kept);
        }
    }
    let mut paths: Vec<(Vec<[f64; 2]>, bool, bool)> = Vec::new();
    for q in made.iter() {
        if q.get("type").and_then(Value::as_str) == Some("image") {
            continue;
        }
        let cut = matches!(q.get("millingMode").and_then(Value::as_str), Some("outside" | "inside"));
        for p in crate::shapes::shape_to_paths(q) {
            paths.push((p.pts.iter().map(|c| [c.x / k, c.y / k]).collect(), p.closed, cut));
        }
    }
    let mut out = Vec::new();
    let all: Vec<(Vec<[f64; 2]>, bool)> = paths.iter().map(|(p, c, _)| (p.clone(), *c)).collect();
    if let Some((w, h)) = outside_bed(&all, bed[0], bed[1], 0.01) {
        out.push(tx.tv("gen.warnBed", &[("w", to_fixed(w, 0)), ("h", to_fixed(h, 0)), ("bw", js_num(bed[0])), ("bh", js_num(bed[1]))]));
    }
    let cuts: Vec<(Vec<[f64; 2]>, bool)> = paths.into_iter().filter(|(_, c, cut)| *c && *cut).map(|(p, c, _)| (p, c)).collect();
    let limit = min_web_for(mode);
    if cuts.len() <= 2000 {
        if let Some(d) = thinnest_web(&cuts, limit).filter(|d| *d < limit) {
            out.push(tx.tv("gen.warnWeb", &[("d", to_fixed(d, 1)), ("min", js_num(limit))]));
        }
    }
    out
}

/// Einstellungen, die groß werden können (Bild des Lochmusters, gens/vent.rs; Motiv der Lamellen-Wand, gens/slat_wall.rs)
const BIG: [&str; 2] = ["holePic", "slatPic"];
/// Jede Form eines Laufs trägt alle Einstellungen. Bei 8000 Löchern wäre das Bild 8000-mal im Projekt: es bleibt nur an
/// der ersten, der mittleren und der letzten Form (falls jemand eine davon löscht)
fn thin(made: &mut [Value]) {
    let n = made.len();
    for (i, s) in made.iter_mut().enumerate() {
        if i > 0 && i != n / 2 && i + 1 != n {
            if let Some(o) = s.pointer_mut("/gen/s").and_then(Value::as_object_mut) {
                BIG.iter().for_each(|k| drop(o.shift_remove(*k)));
            }
        }
    }
}
/// neue Teile als Lauf ihres Generators kennzeichnen (ohne Fenster, examples.rs)
pub fn tag_new(made: &mut [Value], kind: &str, settings: &str, seed: &mut u64) {
    let s: Value = serde_json::from_str(settings).unwrap_or(Value::Null);
    if let Some(ty) = app_type(kind).filter(|_| truthy(&s)) {
        let _ = tag_run(made, ty, &s, None, &json!(crate::edit::new_id(seed)));
        thin(made);
    }
}
/// … und beim Bearbeiten wieder dazu, von irgendeiner Form des Laufs
fn whole(g: &mut Value, parts: &[Value]) {
    for k in BIG {
        if g["s"].get(k).is_none() {
            if let Some(b) = parts.iter().find_map(|s| s.pointer("/gen/s")?.get(k)) {
                g["s"][k] = b.clone();
            }
        }
    }
}

/// JavaScript-Wahrheit eines Werts (null, false, 0, "" = falsch)
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn num(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}

/// Der eine Lauf in dieser Auswahl (gen_run_in_selection) – None: keiner, mehrere oder unbekannter Generator
pub fn run_in(sel: &[&Value]) -> Option<Value> {
    let mut list: Vec<Value> = Vec::new();
    for s in sel {
        let Some(g) = read_gen(s) else { continue };
        if g["type"].as_str().is_some_and(|t| APP_TYPES.contains(&t)) {
            list.push(g);
        }
    }
    let id0 = list.first()?["id"].clone();
    list.iter().all(|g| g["id"] == id0).then(|| list[0].clone())
}

/// Warnung vor dem Bearbeiten (leer = nichts von Hand geändert); `elsewhere` = Formen des Laufs auf anderen Betten
pub fn warning(c: &Value, elsewhere: f64, tx: &Texts) -> String {
    let n = |k: &str| c.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let mut lines = Vec::new();
    let gone = n("missing") - elsewhere;
    if gone > 0.0 {
        lines.push(tx.tv("gen.warn.missing", &[("n", js_num(gone))]));
    }
    if elsewhere > 0.0 {
        lines.push(tx.tv("gen.warn.otherBed", &[("n", js_num(elsewhere))]));
    }
    for (k, key) in [("extra", "gen.warn.extra"), ("edited", "gen.warn.edited")] {
        if n(k) != 0.0 {
            lines.push(tx.tv(key, &[("n", js_num(n(k)))]));
        }
    }
    if c.get("moved") == Some(&Value::Bool(true)) {
        lines.push(tx.t("gen.warn.moved"));
    }
    if n("ungrouped") != 0.0 {
        lines.push(tx.tv("gen.warn.ungrouped", &[("n", js_num(n("ungrouped")))]));
    }
    if lines.is_empty() {
        return String::new();
    }
    let mut all = vec![tx.t("gen.warn.head")];
    all.extend(lines.iter().map(|l| format!("• {l}")));
    all.push(tx.t("gen.warn.foot"));
    all.join("\n")
}

/// Bild einer Form wieder als Datei-Inhalt (imageOfShape in src/editor/genRun.ts): nur ein sauberes eingebettetes PNG/JPEG
/// mit Bildpunkt-Größe; Name = Quelle ohne Endung (höchstens 70 Zeichen) + .png/.jpg
pub fn image_of_shape(s: &Value) -> Option<(String, Vec<u8>)> {
    use base64::Engine;
    let img = s.get("img")?;
    let src = img.get("src")?.as_str()?;
    let (kind, data) = src.strip_prefix("data:image/png;base64,").map(|d| ("png", d)).or_else(|| src.strip_prefix("data:image/jpeg;base64,").map(|d| ("jpg", d)))?;
    if data.is_empty() || !data.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')) {
        return None;
    }
    // Number(pw) > 0: Zahl oder Zahl als Text
    let pos = |k: &str| match img.get(k) {
        Some(Value::Number(n)) => n.as_f64().is_some_and(|v| v > 0.0),
        Some(Value::String(t)) => t.trim().parse::<f64>().is_ok_and(|v| v > 0.0),
        _ => false,
    };
    if !pos("pw") || !pos("ph") {
        return None;
    }
    // atob verzeiht fehlendes Auffüllen; der strenge Leser hier nicht – dann ohne „=“ noch einmal
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(data.trim_end_matches('=')))
        .ok()?;
    let source = match s.get("source") {
        Some(Value::String(t)) if !t.is_empty() => t.clone(),
        _ => "image".to_string(),
    };
    let base = match source.rfind('.') {
        Some(p) if p + 1 < source.len() && source[p + 1..].bytes().all(|b| b.is_ascii_alphanumeric()) => &source[..p],
        _ => source.as_str(),
    };
    let base = String::from_utf16_lossy(&base.encode_utf16().take(70).collect::<Vec<u16>>());
    Some((format!("{base}.{kind}"), bytes))
}

/// OK beim Bearbeiten (editNow / Job::Edit): Einstellungen übertragen, ersetzen (gedreht um `angle`, an die Stelle der
/// alten), neu kennzeichnen. Antwort: neue Liste des Betts und die Stellen der neuen Formen darin
pub fn edit_now(all: &[Value], old: &[Value], made: &mut Vec<Value>, angle: f64, ty: &str, settings: &Value, id: &str) -> Result<(Vec<Value>, Vec<usize>), String> {
    let roles: Vec<Value> = made.iter().map(|s| json!(role_of(s))).collect();
    carry_settings(old, made);
    let ids: Vec<Value> = old.iter().map(|s| s.get("id").cloned().unwrap_or(Value::Null)).collect();
    let mut list = replace_run(all, &ids, made, angle);
    if truthy(settings) {
        tag_run(made, ty, settings, Some(&roles), &json!(id))?;
        thin(made);
    }
    let made_ids: Vec<Value> = made.iter().map(|s| s.get("id").cloned().unwrap_or(Value::Null)).collect();
    let mut at = Vec::new();
    for (i, s) in list.iter_mut().enumerate() {
        if let Some(k) = made_ids.iter().position(|id| s.get("id") == Some(id)) {
            *s = made[k].clone();
            at.push(i);
        }
    }
    Ok((list, at))
}

/// Lauf, der gerade bearbeitet wird (Kennung, Art der App, Winkel aus check_run), und eine offene Warnung
#[derive(Default)]
struct Edit {
    run: Option<(String, String, f64)>,
    ask: Option<(String, Value, f64)>,
}
thread_local! {
    static EDIT: RefCell<Edit> = RefCell::new(Edit::default());
}

impl App {
    /// Rechtsklick-Menü: gibt es genau einen bearbeitbaren Lauf in der Auswahl?
    pub(crate) fn gen_run_selected(&self) -> bool {
        let sel = self.ed.selected(&self.project);
        run_in(&sel).is_some_and(|g| self.gens.has(native_key(g["type"].as_str().unwrap_or(""))))
    }

    /// „Mit Generator bearbeiten“ (gen_edit): prüfen, warnen, Fenster mit den Werten des Laufs öffnen
    pub(crate) fn gen_edit(&mut self) {
        let sel = self.ed.selected(&self.project);
        let Some(mut g) = run_in(&sel) else { return };
        let id = g["id"].clone();
        let parts: Vec<Value> = self.project.shapes().iter().filter(|s| s.get("gen").and_then(|x| x.get("id")) == Some(&id)).cloned().collect();
        if parts.is_empty() || !self.gens.has(native_key(g["type"].as_str().unwrap_or(""))) {
            return;
        }
        whole(&mut g, &parts);
        let Ok(check) = check_run(&parts) else { return };
        let elsewhere = self
            .project
            .beds
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != self.project.active)
            .map(|(_, b)| b.iter().filter(|s| s.get("gen").and_then(|x| x.get("id")) == Some(&id)).count() as f64)
            .sum::<f64>();
        let warn = warning(&check, elsewhere.min(check["missing"].as_f64().unwrap_or(0.0)), &self.tx);
        let angle = check["angle"].as_f64().unwrap_or(0.0);
        if warn.is_empty() {
            self.gen_edit_open(&g, angle);
        } else {
            EDIT.with(|e| e.borrow_mut().ask = Some((warn, g, angle)));
        }
    }

    fn gen_edit_open(&mut self, g: &Value, angle: f64) {
        let ty = g["type"].as_str().unwrap_or("").to_string();
        let settings = crate::linkedcopies::js_json(&g["s"]);
        // Bilder des alten Laufs gehen mit ins Fenster (imageOfShape / withSettings der App)
        let pics: Vec<(String, Vec<u8>)> =
            self.project.shapes().iter().filter(|s| s.get("gen").and_then(|x| x.get("id")) == g.get("id") && s.get("type").and_then(Value::as_str) == Some("image")).filter_map(image_of_shape).collect();
        self.gens_around(false);
        if self.gens.open_edit(native_key(&ty), &settings, &pics) {
            EDIT.with(|e| e.borrow_mut().run = Some((g["id"].as_str().unwrap_or("").to_string(), ty, angle)));
        }
    }

    /// Frage „trotzdem bearbeiten?“ (window.confirm der App)
    pub(crate) fn gen_edit_window(&mut self, ctx: &egui::Context) {
        let Some((text, g, angle)) = EDIT.with(|e| e.borrow().ask.clone()) else { return };
        let mut answer = None;
        crate::theme::window(self.tx.t("gen.edit")).id(egui::Id::unique("nat-gen-edit-ask")).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(&text);
            let (c, k) = crate::pagelook::footer(ui, &self.tx.t("dlg.cancel"), &self.tx.t("nat.yes"), true, |_| {});
            if k {
                answer = Some(true);
            }
            if c || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(false);
            }
        });
        if let Some(yes) = answer {
            EDIT.with(|e| e.borrow_mut().ask = None);
            if yes {
                self.gen_edit_open(&g, angle);
            }
        }
    }

    /// Formen eines Generators aufs Bett (main.rs): prüfen, kennzeichnen; beim Bearbeiten die alten ersetzen
    pub(crate) fn gen_placed(&mut self, mut made: Vec<Value>, kind: &str, settings: &str, edit: bool, done: String, over: Option<&crate::gens::OverImage>) {
        let mode = self.project.bed_mode(self.project.active).to_string();
        let warns = check_made(&mut made, self.project.bed, &mode, &self.tx);
        let settings: Value = serde_json::from_str(settings).unwrap_or(Value::Null);
        let run = EDIT.with(|e| e.borrow_mut().run.take());
        let id = crate::edit::new_id(&mut self.seed);
        let old: Vec<Value> = match (&run, edit) {
            (Some((rid, _, _)), true) => self.project.shapes().iter().filter(|s| s.get("gen").and_then(|x| x.get("id")).and_then(Value::as_str) == Some(rid)).cloned().collect(),
            _ => Vec::new(),
        };
        let mut msg = None;
        if let (Some((_, ty, angle)), false, false) = (&run, made.is_empty(), old.is_empty()) {
            let all = self.project.shapes().to_vec();
            match edit_now(&all, &old, &mut made, *angle, ty, &settings, &id) {
                Ok((mut list, at)) => {
                    // verknüpfte Kopien zeigen die neuen Teile (relinkGenerated), auf allen Betten
                    let a = self.project.active;
                    let mut lists = self.project.beds.clone();
                    lists[a] = list;
                    let seed = &mut self.seed;
                    if crate::linked::relink_generated(&mut lists, &old, &made, || crate::edit::new_id(seed)) {
                        for (i, l) in lists.iter_mut().enumerate() {
                            if i != a {
                                self.project.beds[i] = std::mem::take(l);
                            }
                        }
                    }
                    list = std::mem::take(&mut lists[a]);
                    self.ed.change(&mut self.project, |shapes, sel, _| {
                        *shapes = list;
                        *sel = at.into_iter().collect();
                    });
                    msg = Some(self.tx.tv("gen.replaced", &[("old", old.len().to_string()), ("n", made.len().to_string())]));
                }
                Err(_) => msg = Some(self.tx.t("edit.noRust")),
            }
        } else if !edit || run.is_none() {
            if let Some(ty) = app_type(kind).filter(|_| truthy(&settings)) {
                let _ = tag_run(&mut made, ty, &settings, None, &json!(id));
                thin(&mut made);
            }
            crate::genpost::add_over(&mut self.ed, &mut self.project, made, over);
        }
        self.refresh(false);
        self.log(done);
        for w in warns {
            self.log(w);
        }
        if let Some(m) = msg {
            self.log(m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_like_the_app() {
        let names: Vec<&str> = crate::gens::all().iter().map(|g| g.key()).collect();
        // jeder Generator des Probestücks außer dem QR-Code hat eine Kennung der App, und zurück
        for k in &names {
            match app_type(k) {
                Some(t) => assert_eq!(native_key(t), *k),
                None => assert_eq!(*k, "qrCode"),
            }
        }
        assert_eq!((app_type("boxgen"), app_type("nameGen"), app_type("label")), (Some("box"), Some("name"), Some("label")));
    }

    #[test]
    fn warnings_and_cleaning_like_check_made() {
        let tx = Texts::new("en");
        let k = MM_TO_PX;
        let poly = |pts: &[[f64; 2]], mode: &str| {
            json!({ "id": "x", "type": "polyline", "closed": true, "millingMode": mode,
                "points": pts.iter().map(|p| json!({ "x": p[0] * k, "y": p[1] * k })).collect::<Vec<_>>() })
        };
        // zwei Quadrate 0,5 mm auseinander (Laser: Richtwert 0,8), eines ragt über ein 30 × 30 Bett; ein doppelter Punkt
        let mut made = vec![poly(&[[0.0, 0.0], [10.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], "outside"), poly(&[[10.5, 0.0], [40.0, 0.0], [40.0, 10.0], [10.5, 10.0]], "outside")];
        let w = check_made(&mut made, [30.0, 30.0], "laser", &tx);
        assert_eq!(made[0]["points"].as_array().unwrap().len(), 4);
        assert_eq!(w.len(), 2, "{w:?}");
        assert_eq!(w[0], tx.tv("gen.warnBed", &[("w", "40".into()), ("h", "10".into()), ("bw", "30".into()), ("bh", "30".into())]));
        assert_eq!(w[1], tx.tv("gen.warnWeb", &[("d", "0.5".into()), ("min", "0.8".into())]));
        // Fräse: Richtwert 1,5; Ritzlinien zählen nicht als Schnitt
        let mut made = vec![poly(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], "outside"), poly(&[[10.5, 0.0], [20.0, 0.0], [20.0, 10.0]], "on-line")];
        assert!(check_made(&mut made, [300.0, 300.0], "mill", &tx).is_empty());
    }

    #[test]
    fn relink_copies_and_images_of_the_old_run() {
        let sq = |id: &str, x: f64| {
            let mut s = json!({ "id": id, "type": "polyline", "closed": true, "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0, "millingMode": "outside",
                "points": [{ "x": x, "y": 0.0 }, { "x": x + 50.0, "y": 0.0 }, { "x": x + 50.0, "y": 50.0 }] });
            crate::shapes::update_polyline_bounds(&mut s);
            s
        };
        let settings = json!({ "w": 100 });
        let mut old = vec![sq("a", 0.0)];
        tag_run(&mut old, "vent", &settings, None, &json!("R1")).unwrap();
        // verknüpfte Kopie von „a“ auf einem zweiten Bett, 200 px weiter rechts
        let mut copy = vec![sq("k", 200.0)];
        crate::linked::mark_linked(&old, &mut copy);
        let mut lists = vec![old.clone(), copy];
        let mut new = vec![sq("n", 0.0)];
        new[0]["points"][2]["y"] = json!(80.0);
        crate::shapes::update_polyline_bounds(&mut new[0]);
        let (list, _) = edit_now(&lists[0], &old, &mut new, 0.0, "vent", &settings, "R2").unwrap();
        lists[0] = list;
        let mut k = 0;
        assert!(crate::linked::relink_generated(&mut lists, &old, &new, || {
            k += 1;
            format!("id{k}")
        }));
        assert_eq!(lists[1][0]["link"]["of"], json!("n"), "{}", lists[1][0]);
        assert_eq!(lists[1][0]["points"][2]["y"].as_f64().unwrap().round(), 80.0);
        // ohne Verknüpfung: nichts
        assert!(!crate::linked::relink_generated(&mut [vec![sq("z", 0.0)]], &old, &new, String::new));

        // imageOfShape: nur eingebettetes PNG/JPEG mit Bildpunkt-Größe
        let img = |src: &str, pw: Value, source: Value| json!({ "type": "image", "source": source, "img": { "src": src, "pw": pw, "ph": 2 } });
        let (name, bytes) = image_of_shape(&img("data:image/png;base64,AAEC", json!(3), json!("Foto.Baby.JPEG"))).unwrap();
        assert_eq!((name.as_str(), bytes), ("Foto.Baby.png", vec![0, 1, 2]));
        assert_eq!(image_of_shape(&img("data:image/jpeg;base64,AAEC", json!("3"), Value::Null)).unwrap().0, "image.jpg");
        assert!(image_of_shape(&img("data:image/webp;base64,AAEC", json!(3), Value::Null)).is_none());
        assert!(image_of_shape(&img("data:image/png;base64,AAEC", json!(0), Value::Null)).is_none());
        assert!(image_of_shape(&img("data:image/png;base64,AA EC", json!(3), Value::Null)).is_none());
    }

    /// das Bild eines Lochmusters steht nur an drei Formen und kommt beim Bearbeiten wieder, auch wenn die erste fehlt
    #[test]
    fn a_big_setting_is_stored_three_times_only() {
        let mut made: Vec<Value> = (0..50).map(|i| json!({ "id": format!("h{i}"), "type": "polyline", "closed": true, "millingMode": "inside", "points": [{ "x": i, "y": 0 }, { "x": i, "y": 9 }, { "x": i + 5, "y": 9 }] })).collect();
        let settings = json!({ "pattern": "image", "holePic": "3x1:AA", "web": 1 });
        tag_run(&mut made, "vent", &settings, None, &json!("R1")).unwrap();
        thin(&mut made);
        let with = |v: &[Value]| v.iter().filter(|s| s["gen"]["s"].get(BIG[0]).is_some()).count();
        assert_eq!(with(&made), 3);
        assert!(made.iter().all(|s| s["gen"]["s"]["web"] == json!(1)), "everything else stays");
        made.remove(0);
        let mut g = run_in(&[&made[3]]).unwrap();
        assert!(g["s"].get(BIG[0]).is_none());
        whole(&mut g, &made);
        assert_eq!(g["s"][BIG[0]], settings[BIG[0]]);
        // ein Lauf ohne Bild bleibt, wie er ist
        let mut one = vec![made[1].clone()];
        tag_run(&mut one, "vent", &json!({ "w": 1 }), None, &json!("R2")).unwrap();
        thin(&mut one);
        let mut g = run_in(&[&one[0]]).unwrap();
        whole(&mut g, &one);
        assert_eq!(g["s"], json!({ "w": 1 }));
    }

    #[test]
    fn tag_check_and_replace_a_run() {
        let tx = Texts::new("en");
        let sq = |id: &str, x: f64| {
            let mut s = json!({ "id": id, "type": "polyline", "closed": true, "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0, "millingMode": "outside", "groupId": "vent-1",
                "points": [{ "x": x, "y": 0.0 }, { "x": x + 50.0, "y": 0.0 }, { "x": x + 50.0, "y": 50.0 }] });
            crate::shapes::update_polyline_bounds(&mut s);
            s
        };
        let settings = json!({ "w": 100, "kind": "round" });
        let mut made = vec![sq("a", 0.0), sq("b", 100.0)];
        assert_eq!(tag_run(&mut made, "vent", &settings, None, &json!("R1")).unwrap(), json!("R1"));
        let other = json!({ "id": "o", "type": "rect", "x": 0, "y": 0, "w": 5, "h": 5 });
        let all = vec![other.clone(), made[0].clone(), made[1].clone()];
        let sel: Vec<&Value> = all.iter().collect();
        let g = run_in(&sel).unwrap();
        assert_eq!((g["id"].as_str(), g["type"].as_str(), &g["s"]), (Some("R1"), Some("vent"), &settings));
        // unverändert: keine Warnung
        let c = check_run(&all[1..]).unwrap();
        assert_eq!(warning(&c, 0.0, &tx), "");
        // eine Form gelöscht: Warnung „fehlt“
        let c = check_run(&all[1..2]).unwrap();
        assert!(warning(&c, 0.0, &tx).contains(&tx.tv("gen.warn.missing", &[("n", "1".into())])));
        // ersetzen: neue Teile an der Stelle der alten, gekennzeichnet mit der neuen Kennung
        let mut new = vec![sq("c", 500.0)];
        let (list, at) = edit_now(&all, &all[1..], &mut new, 0.0, "vent", &settings, "R2").unwrap();
        assert_eq!(list.iter().map(|s| s["id"].as_str().unwrap()).collect::<Vec<_>>(), vec!["o", "c"]);
        assert_eq!(at, vec![1]);
        assert_eq!(list[1]["points"][0]["x"], json!(0.0));
        assert_eq!(list[1]["gen"]["id"], json!("R2"));
    }
}
