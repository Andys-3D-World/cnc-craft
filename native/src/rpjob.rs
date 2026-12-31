//! RECHTES FELD, REITER „AUFTRAG“ › „EINSTELLUNGEN“ UND „MATERIAL“ WIE IN DER APP (core/src/rightpanel.rs c-settings /
//! c-material, src-wasm/panels.rs):
//! - Laser-Einstellungen (src-ui/laserw.rs), Plasma-Einstellungen und Höhenregelung (src-ui/plasmaw.rs), beide über die
//!   Rechnung der App (libdata.rs `set_settings` = setLaserSettings / setPlasmaSettings),
//! - Fräse „Erweitert (alle Formen)“: Taschen-Art (ein Feld der Seite, gilt für die Sitzung wie in der App),
//!   Vorschub in Kurven und Bögen (src-ui/rpwire.rs, Schlüssel cnc_craft_feed_adapt / cnc_craft_arc_fit),
//! - Arbeitsfläche (Größe des Betts der Projektdatei),
//! - Material: Drehachse (src-ui/rotaryw.rs, rotary.ts `setRotary`, Schlüssel cnc_craft_rotary).
//! Rohteil und Einstich-Zähler stehen in rpstock.rs. Geschrieben wird nur in die Datei des Probestücks (natstore.rs).
//! Maschinen-Positionen, zweiseitig, „Größe vom Board lesen“ und die Einheit fehlen noch (Hinweis).
use crate::gcodesteps::Rotary;
use crate::libdata::{Kind, Libs};
use crate::natstore::Store;
use crate::rpanel::{jn, parse_float, reload, store_keys, POCKET_FIELD};
use crate::settings::{self, Settings};
use crate::texts::{plain, Texts};
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{MUTED, WARNING};
use crate::{jsmath, rotarystock, rpsect, App};
use eframe::egui::{self, vec2, RichText};
use serde_json::{json, Map, Value};
use std::cell::RefCell;

/// „Größe von der Steuerung lesen“ wartet noch auf `$$` (connauto.rs liest danach weiter)
pub(crate) fn rp_sync_busy() -> bool {
    SYNC.with(|s| s.get().is_some())
}

thread_local! {
    /// „Größe von der Steuerung lesen“ wartet auf die Antwort auf `$$`: (Nummer der Zeile, seit)
    static SYNC: std::cell::Cell<Option<(u64, std::time::Instant)>> = const { std::cell::Cell::new(None) };
}

/// Felder der Seite (Text, wie getippt), je Name
#[derive(Default)]
struct Page {
    text: std::collections::HashMap<String, String>,
    pocket: Option<String>,
    /// Nullpunkt ohne gewählte Maschine (nur das Feld der Seite)
    origin: Option<String>,
}
thread_local! {
    static PAGE: RefCell<Page> = RefCell::new(Page::default());
}

const ARC_TOL_DEFAULT: f64 = 0.01;
const ARC_TOL_MIN: f64 = 0.001;
const ARC_TOL_MAX: f64 = 0.1;
const PLASMA_NUMS_Z: [(&str, &str, &str); 4] = [
    ("safeZ", "plasma.safeZ", ""),
    ("probeOffset", "plasma.probeOffset", "plasma.probeOffsetTip"),
    ("probeDist", "plasma.probeDist", "plasma.probeDistTip"),
    ("probeSkip", "plasma.probeSkip", "plasma.probeSkipTip"),
];
/// Standard der Drehachse (rotary.ts), Reihenfolge wie dort
fn rotary_defaults() -> Value {
    json!({ "on": false, "axis": "y", "kind": "roller", "diameter": 80, "rollerDia": 30, "mmPerRot": 100, "along": "x", "reverse": false,
        "shape": "round", "width": 30, "height": 30, "sides": 6, "flats": 30, "d0": 60, "d1": 30, "coneLen": 100, "around": false, "corner": 0 })
}
const ROT_NUMS: [&str; 9] = ["diameter", "rollerDia", "mmPerRot", "width", "height", "flats", "d0", "d1", "coneLen"];

/// Vorschub in Kurven / Bögen: gespeichertes Objekt mit Standard (loadFeedAdapt / loadArcFit)
pub fn feed_adapt(st: &Settings) -> (bool, f64) {
    let o = st.json("cnc_craft_feed_adapt").filter(Value::is_object).unwrap_or(json!({}));
    let n = crate::jobtext::js_number(o.get("minPct"));
    (o.get("on") == Some(&json!(true)), if n.is_finite() { 10f64.max(100f64.min(jsmath::js_round(n))) } else { 50.0 })
}
pub fn arc_fit(st: &Settings) -> (bool, f64) {
    let o = st.json("cnc_craft_arc_fit").filter(Value::is_object).unwrap_or(json!({}));
    let n = crate::jobtext::js_number(o.get("tol"));
    (o.get("on") == Some(&json!(true)), if n.is_finite() && n > 0.0 { ARC_TOL_MIN.max(ARC_TOL_MAX.min(n)) } else { ARC_TOL_DEFAULT })
}

/// Drehachse wie beim Laden von rotary.ts (alle Felder, Standard wo nichts Gültiges steht)
pub fn rotary_load(st: &Settings) -> Value {
    let mut r = rotary_defaults();
    let Some(s) = st.json("cnc_craft_rotary").filter(Value::is_object) else { return r };
    let text = |k: &str| s.get(k).and_then(Value::as_str);
    for (k, ok) in [("axis", &["y", "a"][..]), ("kind", &["roller", "chuck"]), ("along", &["x", "y"]), ("shape", &["round", "rect", "poly", "cone"])] {
        if let Some(v) = text(k).filter(|v| ok.contains(v)) {
            r[k] = json!(v);
        }
    }
    for k in ["on", "reverse", "around"] {
        if let Some(b) = s.get(k).and_then(Value::as_bool) {
            r[k] = json!(b);
        }
    }
    let n = |k: &str| crate::jobtext::js_number(s.get(k));
    if n("sides").is_finite() {
        r["sides"] = jn(clean_sides(n("sides")));
    }
    for k in ROT_NUMS {
        if n(k).is_finite() && n(k) > 0.0 {
            r[k] = jn(n(k));
        }
    }
    if n("corner").is_finite() && n("corner") >= 0.0 {
        r["corner"] = jn(n("corner"));
    }
    r
}
/// Math.max(3, Math.min(12, Math.round(v) || 6))
fn clean_sides(v: f64) -> f64 {
    let r = jsmath::js_round(v);
    3f64.max(12f64.min(if r == 0.0 || r.is_nan() { 6.0 } else { r }))
}
/// setRotary: übernehmen, Zahlen ≤ 0 werden 1, Seiten bereinigt
pub fn rotary_set(r: &mut Value, patch: &Map<String, Value>) {
    for (k, v) in patch {
        r[k.as_str()] = v.clone();
    }
    for k in ROT_NUMS {
        if !(r[k].as_f64().unwrap_or(f64::NAN) > 0.0) {
            r[k] = json!(1);
        }
    }
    let s = r["sides"].as_f64().unwrap_or(f64::NAN);
    r["sides"] = jn(clean_sides(s));
}

fn field_id(name: &str) -> egui::Id {
    egui::Id::unique(("rp-job-field", name))
}
/// Zahlenfeld einer Seite: zeigt `shown`, solange es nicht bearbeitet wird; Some(text) = übernehmen
pub(crate) fn num_in(ui: &mut egui::Ui, name: &str, shown: String, enabled: bool) -> Option<String> {
    let id = field_id(name);
    let focused = crate::calcnum::typing(ui, id);
    PAGE.with(|p| {
        let mut p = p.borrow_mut();
        let buf = p.text.entry(name.to_string()).or_default();
        // Zeile mit Einheit: bei Zoll zeigt das Feld Zoll, zurück kommt mm (unitfld.rs)
        let kind = crate::unitfld::row_kind().filter(|_| crate::unitfld::inch());
        if !focused {
            *buf = if kind.is_some() { crate::unitfld::to_field(&shown) } else { shown.clone() };
        }
        let r = ui.add_enabled(enabled, rpsect::field(buf).id(id));
        (r.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape))).then(|| { let v = crate::calcnum::resolve(buf); if kind.is_some() { crate::unitfld::from_field(&v, &shown) } else { v } })
    })
}
pub(crate) fn row<R>(ui: &mut egui::Ui, text: &str, tip: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    rpsect::row(ui, text, tip, add)
}
pub(crate) fn check(ui: &mut egui::Ui, tx: &Texts, key: &str, tip: &str, on: bool, enabled: bool) -> Option<bool> {
    let mut v = on;
    let r = rpsect::check(ui, &tx.t(key), &mut v, enabled);
    let r = if tip.is_empty() { r } else { r.on_hover_text(plain(&tx.t(tip))) };
    r.changed().then_some(v)
}
fn combo(ui: &mut egui::Ui, name: &str, cur: &str, opts: &[(&str, String)]) -> Option<String> {
    let shown = opts.iter().find(|o| o.0 == cur).map(|o| o.1.clone()).unwrap_or_else(|| cur.to_string());
    let mut v = cur.to_string();
    rpsect::combo(("rp-job-combo", name)).width(130.0).selected_text(rpsect::combo_text(shown)).show_ui(ui, |ui| {
        for (val, text) in opts {
            ui.selectable_value(&mut v, val.to_string(), text);
        }
    });
    (v != cur).then_some(v)
}
pub(crate) fn hint(ui: &mut egui::Ui, s: &str) {
    ui.add(egui::Label::new(RichText::new(plain(s)).font(theme::font(9.2, W::Regular)).color(MUTED)).wrap());
}
pub(crate) fn js(v: &Value) -> String {
    match v {
        Value::Number(n) => jsmath::js_num(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        o => o.to_string(),
    }
}

impl App {
    /// Laser- bzw. Plasma-Einstellungen ändern (Rechnung der App) und in die Datei des Probestücks
    pub(crate) fn rp_set_settings(&mut self, k: Kind, patch: Value) {
        let st = Settings::load();
        let mut libs = Libs::load(&st, &self.tx);
        libs.set_settings(k, &patch);
        let mut own = Store::load();
        libs.store_settings(k, &st, &mut own);
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
        reload();
        self.lib.forget_cache();
    }

    pub(crate) fn rp_job_settings(&mut self, ui: &mut egui::Ui) {
        let mode = self.project.bed_mode(self.project.active).to_string();
        let st = Settings::load();
        let tx = &self.tx;
        if mode == "laser" || mode == "plasma" {
            let laser = mode == "laser";
            let k = if laser { Kind::Laser } else { Kind::Plasma };
            let s = Libs::load(&st, tx).lib(k).settings.clone();
            let mut patch = Map::new();
            let mut pierce = crate::rpstock::PierceOut::default();
            if laser {
                rpsect::show(ui, "laser.settings", &tx.t("laser.settings"), true, |ui| {
                if let Some(v) = row(ui, &tx.t("laser.sMax"), &tx.t("laser.sMaxTip"), |ui| num_in(ui, "laser-smax", js(&s["sMax"]), true)) {
                    patch.insert("sMax".into(), jn(parse_float(&v)));
                }
                for (key, label, tip) in [("dynamic", "laser.dynamic", "laser.dynamicTip"), ("avoidCut", "cam.avoidCut", "cam.avoidCutTip"), ("optimizeOrder", "cam.optOrder", "cam.optOrderTip"), ("partByPart", "laser.byPart", "laser.byPartTip"), ("shareCuts", "cam.shareCuts", "cam.shareCutsTip")] {
                    if let Some(v) = check(ui, tx, label, tip, s[key] == json!(true), true) {
                        patch.insert(key.into(), json!(v));
                    }
                    if key == "partByPart" && s[key] == json!(true) {
                        rpsect::hint(ui, &format!("⚠ {}", tx.t("laser.byPartHint")), crate::theme::WARNING);
                    }
                }
                hint(ui, &tx.t("laser.grblHint"));
                });
            } else {
                let z = s["useZ"] == json!(true);
                let probe = s["probe"] == json!(true);
                let num = |ui: &mut egui::Ui, key: &str, label: &str, tip: &str, enabled: bool, patch: &mut Map<String, Value>| {
                    let t = if tip.is_empty() { String::new() } else { tx.t(tip) };
                    if let Some(v) = row(ui, &tx.t(label), &t, |ui| num_in(ui, &format!("plasma-{key}"), js(&s[key]), enabled)) {
                        patch.insert(key.into(), jn(parse_float(&v)));
                    }
                };
                rpsect::show(ui, "plasma.settings", &tx.t("plasma.settings"), true, |ui| {
                if let Some(v) = check(ui, tx, "plasma.useZ", "plasma.useZTip", z, true) {
                    patch.insert("useZ".into(), json!(v));
                }
                num(ui, PLASMA_NUMS_Z[0].0, PLASMA_NUMS_Z[0].1, PLASMA_NUMS_Z[0].2, z, &mut patch);
                if let Some(v) = check(ui, tx, "plasma.probe", "plasma.probeTip", probe, z) {
                    patch.insert("probe".into(), json!(v));
                }
                for (key, label, tip) in &PLASMA_NUMS_Z[1..] {
                    num(ui, key, label, tip, z && probe, &mut patch);
                }
                num(ui, "overcut", "plasma.overcut", "plasma.overcutTip", true, &mut patch);
                for (key, label, tip) in [("avoidCut", "cam.avoidCut", "cam.avoidCutTip"), ("optimizeOrder", "cam.optOrder", "cam.optOrderTip"), ("shareCuts", "cam.shareCuts", "cam.shareCutsTip"), ("spread", "plasma.spread", "plasma.spreadTip")] {
                    if let Some(v) = check(ui, tx, label, tip, s[key] == json!(true), true) {
                        patch.insert(key.into(), json!(v));
                    }
                }
                num(ui, "spotMax", "pop.spotMax", "pop.spotMaxTip", true, &mut patch);
                num(ui, "spotTime", "pop.spotTime", "pop.spotTimeTip", true, &mut patch);
                // Einstich-Zähler (rpstock.rs); gezählt wird nach Plasma-Aufträgen an der Maschine (noch nicht im Probestück)
                pierce = crate::rpstock::pierces_ui(ui, tx);
                hint(ui, &tx.t("plasma.hint"));
                });
                // neuere Einstellungen: was nicht gespeichert ist, zeigt den Wert ab Werk
                let num_or = |ui: &mut egui::Ui, key: &str, d: f64, enabled: bool, patch: &mut Map<String, Value>| {
                    let v = s[key].as_f64().unwrap_or(d);
                    if let Some(v) = row(ui, &tx.t(&format!("plasma.{key}")), &tx.t(&format!("plasma.{key}Tip")), |ui| num_in(ui, &format!("plasma-{key}"), jsmath::js_num(v), enabled)) {
                        patch.insert(key.into(), jn(parse_float(&v)));
                    }
                };
                rpsect::show(ui, "plasma.clean", &tx.t("plasma.clean"), true, |ui| {
                    if let Some(v) = check(ui, tx, "plasma.leadArc", "plasma.leadArcTip", s["leadArc"] == json!(true), true) {
                        patch.insert("leadArc".into(), json!(v));
                    }
                    num_or(ui, "cornerPct", 100.0, true, &mut patch);
                    num_or(ui, "cornerDist", crate::plasmajob::CORNER_DIST, s["cornerPct"].as_f64().unwrap_or(100.0) < 100.0, &mut patch);
                    num_or(ui, "holeOff", 0.0, true, &mut patch);
                    num_or(ui, "pilotUnder", crate::plasmajob::PILOT_UNDER, true, &mut patch);
                });
                rpsect::show(ui, "plasma.edge", &tx.t("plasma.edge"), true, |ui| {
                    num_or(ui, "edgeMax", 0.0, true, &mut patch);
                    let on = s["edgeMax"].as_f64().unwrap_or(0.0) > 0.0;
                    num_or(ui, "edgeOut", 0.0, on, &mut patch);
                    num_or(ui, "edgeDelay", crate::plasmajob::EDGE_DELAY, on, &mut patch);
                    hint(ui, &tx.t("plasma.edgeHint"));
                });
                rpsect::show(ui, "thc.title", &tx.t("thc.title"), true, |ui| {
                let thc = s["thc"].as_str().unwrap_or("none").to_string();
                let opts = [("none", tx.t("thc.none")), ("external", tx.t("thc.external")), ("grblhal", tx.t("thc.grblhal"))];
                if let Some(v) = row(ui, &tx.t("thc.mode"), &tx.t("thc.modeTip"), |ui| combo(ui, "thc", &thc, &opts)) {
                    patch.insert("thc".into(), json!(v));
                }
                if thc == "external" {
                    let opts = [("M8", "M8 (Flood)".to_string()), ("M7", "M7 (Mist)".to_string())];
                    let out = s["thcOut"].as_str().unwrap_or("M8").to_string();
                    if let Some(v) = row(ui, &tx.t("thc.out"), &tx.t("thc.outTip"), |ui| combo(ui, "thc-out", &out, &opts)) {
                        patch.insert("thcOut".into(), json!(v));
                    }
                }
                if thc == "grblhal" {
                    num(ui, "antiDive", "thc.antiDive", "thc.antiDiveTip", true, &mut patch);
                }
                num(ui, "smallHole", "thc.smallHole", "thc.smallHoleTip", true, &mut patch);
                num(ui, "holeSpeed", "thc.holeSpeed", "thc.holeSpeedTip", true, &mut patch);
                hint(ui, &tx.tv(&format!("thc.hint.{thc}"), &[("out", js(&s["thcOut"]))]));
                });
            }
            if !patch.is_empty() {
                self.rp_set_settings(k, Value::Object(patch));
            }
            self.rp_pierces_apply(ui, pierce);
        }
        if mode == "mill" {
            let t = self.tx.t("rp.gcodeAdv");
            rpsect::show(ui, "rp.gcodeAdv", &t, true, |ui| self.rp_mill_adv(ui, &st));
        }
        // Nullpunkt (not-cut: beim Schneideplotter gibt es keinen)
        if !self.plot_cut() {
            let t = self.tx.t("rp.origin");
            rpsect::show(ui, "rp.origin", &t, true, |ui| self.rp_origin(ui));
        }
        let t = self.tx.t("rp.workArea");
        rpsect::show(ui, "rp.workArea", &t, true, |ui| self.rp_work_area(ui));
    }

    fn rp_mill_adv(&mut self, ui: &mut egui::Ui, st: &Settings) {
        let tx = &self.tx;
        let cur = PAGE.with(|p| p.borrow().pocket.clone()).unwrap_or_else(|| "linear".into());
        let opts = [("linear", tx.t("rp.pocketParallel")), ("spiral", tx.t("rp.pocketContour")), ("adaptive", tx.t("rp.pocketAdaptive"))];
        if let Some(v) = row(ui, &tx.t("rp.pocketStrategy"), &tx.t("rp.pocketStrategyTip"), |ui| combo(ui, "pocket", &cur, &opts)) {
            PAGE.with(|p| p.borrow_mut().pocket = Some(v.clone()));
            // ein Feld der Seite: die App merkt es sich nicht, cam.ts liest es beim Rechnen
            settings::set_session(POCKET_FIELD, v);
        }
        let mut writes: Vec<(&str, String)> = vec![];
        // Ebene für Ebene statt Teil für Teil (`by_level` in millgcode.rs)
        if let Some(v) = check(ui, tx, "rp.byLevel", "rp.byLevelTip", st.get("cnc_craft_mill_levels").as_deref() == Some("1"), true) {
            writes.push(("cnc_craft_mill_levels", if v { "1" } else { "0" }.to_string()));
        }
        let (on, min) = feed_adapt(st);
        if let Some(v) = check(ui, tx, "rp.feedAdapt", "rp.feedAdaptTip", on, true) {
            writes.push(("cnc_craft_feed_adapt", json!({ "on": v, "minPct": jn(min) }).to_string()));
        }
        if let Some(t) = row(ui, &tx.t("rp.feedAdaptMin"), &tx.t("rp.feedAdaptTip"), |ui| num_in(ui, "feed-adapt-min", jsmath::js_num(min), on)) {
            let v = parse_float(&t);
            let m = if v.is_finite() { jsmath::js_round(v).clamp(10.0, 100.0) } else { min };
            writes.push(("cnc_craft_feed_adapt", json!({ "on": on, "minPct": jn(m) }).to_string()));
        }
        let (on, tol) = arc_fit(st);
        if let Some(v) = check(ui, tx, "rp.arcFit", "rp.arcFitTip", on, true) {
            writes.push(("cnc_craft_arc_fit", json!({ "on": v, "tol": jn(tol) }).to_string()));
        }
        if let Some(t) = row(ui, &tx.t("rp.arcFitTol"), &tx.t("rp.arcFitTip"), |ui| num_in(ui, "arc-fit-tol", jsmath::js_num(tol), on)) {
            let v = parse_float(&t);
            let n = if v.is_finite() && v > 0.0 { v.clamp(ARC_TOL_MIN, ARC_TOL_MAX) } else { tol };
            writes.push(("cnc_craft_arc_fit", json!({ "on": on, "tol": jn(n) }).to_string()));
        }
        if !writes.is_empty() {
            store_keys(self, &writes);
        }
    }

    /// Nullpunkt der Maschine (vier Ecken). Wie in der App gehört er zur gewählten Maschine und zählt nur für die
    /// Umrechnung auf Ruida und K40 (ruidaOptions: `origin`, gelesen beim Verbinden, beim Start und bei „.rd speichern“) –
    /// der G-Code selbst ist für jede Ecke gleich. Ohne gewählte Maschine merkt ihn auch die App nur auf der Seite
    fn rp_origin(&mut self, ui: &mut egui::Ui) {
        let saved = self.mset.saved.as_ref().map(|m| m.get("origin").and_then(Value::as_str).unwrap_or("bottom-left").to_string());
        let has = saved.is_some();
        let cur = saved.or_else(|| PAGE.with(|p| p.borrow().origin.clone())).unwrap_or_else(|| "bottom-left".into());
        let mut pick = None;
        let w = (ui.available_width() - 6.0) / 2.0;
        for pair in [["top-left", "top-right"], ["bottom-left", "bottom-right"]] {
            ui.horizontal(|ui| {
                for o in pair {
                    if rpsect::radio(ui, w, &self.tx.t(crate::machprof::origin_key(o)), cur == o).clicked() && cur != o {
                        pick = Some(o);
                    }
                }
            });
        }
        if let Some(o) = pick {
            if has {
                self.mw_set_origin(o);
            } else {
                PAGE.with(|p| p.borrow_mut().origin = Some(o.to_string()));
            }
        }
    }

    /// Arbeitsfläche: gewählte Maschine, Größe des Betts (in der App die Felder bed-w / bed-h, gespeichert mit dem
    /// Projekt), Einheit der Anzeige
    fn rp_work_area(&mut self, ui: &mut egui::Ui) {
        self.machine_line(ui);
        let tx = &self.tx;
        let [w, h] = self.project.bed;
        let mut set = None;
        if let Some(t) = row(ui, &tx.t("rp.bedW"), "", |ui| num_in(ui, "bed-w", jsmath::js_num(w), true)) {
            set = Some((parse_float(&t), h));
        }
        if let Some(t) = row(ui, &tx.t("rp.bedH"), "", |ui| num_in(ui, "bed-h", jsmath::js_num(h), true)) {
            set = Some((w, parse_float(&t)));
        }
        let inch = crate::unitfld::inch();
        let opts = [("mm", tx.t("unit.mm")), ("in", tx.t("unit.in"))];
        let unit = rpsect::plain_row(ui, &tx.t("unit.select"), &tx.t("unit.selectTip"), |ui| combo(ui, "unit", if inch { "in" } else { "mm" }, &opts));
        let wd = ui.available_width();
        let t = tx.t("rp.syncBed");
        if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(wd, 24.0)), Some("robot"), &t, true).clicked() {
            self.rp_sync_bed();
        }
        if let Some(u) = unit {
            self.unit_choose(u == "in");
        }
        if let Some((nw, nh)) = set.filter(|(a, b)| a.is_finite() && b.is_finite() && *a > 0.0 && *b > 0.0) {
            if [nw, nh] != self.project.bed {
                self.project.bed = [nw, nh];
                self.project.data.insert("bed".into(), json!({ "w": jn(nw), "h": jn(nh) }));
                self.refresh(true);
                self.mw_bed_changed();
            }
        }
    }

    /// „Größe von der Steuerung lesen“ (sync_bed in src-ui/connw.rs): $130/$131, fehlen sie, erst `$$` (höchstens 5 s)
    pub(crate) fn rp_sync_bed(&mut self) {
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        // Ruida: die Bettgröße meldet die Steuerung im Probestück nicht
        if self.link.protocol() == "ruida" {
            self.log(self.tx.t("conn.ruidaNoBed"));
            return;
        }
        self.log(self.tx.t("conn.readingLimits"));
        if self.link.settings.contains_key("$130") {
            self.rp_sync_apply();
            return;
        }
        match self.link.read_settings() {
            Ok(id) => SYNC.with(|s| s.set(Some((id, std::time::Instant::now())))),
            Err(_) => self.rp_sync_apply(),
        }
    }

    /// Antwort auf `$$` abwarten (jedes Bild), dann übernehmen
    pub(crate) fn rp_sync_poll(&mut self) {
        let Some((id, t0)) = SYNC.with(|s| s.get()) else { return };
        let done = self.link.settings_answered(id);
        if !done && t0.elapsed() < std::time::Duration::from_secs(5) && self.link.connected() {
            return;
        }
        SYNC.with(|s| s.set(None));
        self.link.end_read();
        self.rp_sync_apply();
    }

    fn rp_sync_apply(&mut self) {
        let pf = |k: &str| parse_float(self.link.settings.get(k).map(String::as_str).unwrap_or(""));
        let (x, y) = (pf("$130"), pf("$131"));
        let mut bed = self.project.bed;
        if x > 0.0 {
            let v = jsmath::to_fixed(x, 0);
            bed[0] = parse_float(&v);
            self.log(self.tx.tv("conn.syncedX", &[("v", v)]));
        }
        if y > 0.0 {
            let v = jsmath::to_fixed(y, 0);
            bed[1] = parse_float(&v);
            self.log(self.tx.tv("conn.syncedY", &[("v", v)]));
        }
        if bed != self.project.bed && bed.iter().all(|v| v.is_finite() && *v > 0.0) {
            self.project.bed = bed;
            self.project.data.insert("bed".into(), json!({ "w": jn(bed[0]), "h": jn(bed[1]) }));
            self.refresh(true);
            self.mw_bed_changed();
        }
    }

    pub(crate) fn rp_job_material(&mut self, ui: &mut egui::Ui) {
        let mode = self.project.bed_mode(self.project.active).to_string();
        // Rohteil (rpstock.rs), feste Spannplätze (placeswin.rs), zweiseitig fräsen (twowin.rs)
        if mode != "lathe" && mode != "plotter" {
            // die Platte gehört zum Bett, auch wenn es gerade Schritt 2 zeigt
            let base = self.project.machine_mode(self.project.active).to_string();
            self.rp_stock(ui, &base);
            self.places_section(ui);
            if base == "mill" {
                self.two_section(ui);
                self.step_section(ui);
            }
        }
        if mode == "plasma" || mode == "lathe" || mode == "plotter" {
            return;
        }
        let t = self.tx.t("rot.title");
        rpsect::rotary_seen(rotary_load(&Settings::load())["on"] == json!(true));
        rpsect::show(ui, "rot.title", &t, true, |ui| self.rp_rotary(ui, mode == "laser"));
        if self.project.machine_mode(self.project.active) == "laser" {
            self.curve_section(ui);
        }
    }

    /// Drehachse (src-ui/rotaryw.rs)
    fn rp_rotary(&mut self, ui: &mut egui::Ui, laser: bool) {
        let st = Settings::load();
        let tx = &self.tx;
        let mut r = rotary_load(&st);
        let ruida = self.link.connected() && self.link.protocol() == "ruida";
        let mut open3d = false;
        let mut patch = Map::new();
        let on = r["on"] == json!(true);
        if let Some(v) = check(ui, tx, "rot.on", "rot.onTip", on, true) {
            patch.insert("on".into(), json!(v));
        }
        if on {
            let s = |k: &str| r[k].as_str().unwrap_or("").to_string();
            let along_y = s("along") == "y";
            let port = if along_y { "x" } else { "y" };
            let opts = [("x", tx.t("rot.along.x")), ("y", tx.t("rot.along.y"))];
            if let Some(v) = row(ui, &tx.t("rot.along"), &tx.t("rot.alongTip"), |ui| combo(ui, "rot-along", &s("along"), &opts)) {
                patch.insert("along".into(), json!(if v == "y" { "y" } else { "x" }));
            }
            let opts = [("y", tx.t(&format!("rot.axis.{port}"))), ("a", tx.t("rot.axis.a"))];
            if let Some(v) = row(ui, &tx.t("rot.axis"), &tx.t("rot.axisTip"), |ui| combo(ui, "rot-axis", &s("axis"), &opts)) {
                patch.insert("axis".into(), json!(if v == "a" { "a" } else { "y" }));
            }
            if laser {
                let opts = [("roller", tx.t("rot.kind.roller")), ("chuck", tx.t("rot.kind.chuck"))];
                if let Some(v) = row(ui, &tx.t("rot.kind"), "", |ui| combo(ui, "rot-kind", &s("kind"), &opts)) {
                    patch.insert("kind".into(), json!(if v == "chuck" { "chuck" } else { "roller" }));
                }
            }
            let shape = s("shape");
            let opts: Vec<(&str, String)> = ["round", "rect", "poly", "cone"].iter().map(|v| (*v, tx.t(&format!("rot.shape.{v}")))).collect();
            if let Some(v) = row(ui, &tx.t("rot.shape"), &tx.t("rot.shapeTip"), |ui| combo(ui, "rot-shape", &shape, &opts)) {
                patch.insert("shape".into(), json!(v));
            }
            let mut nums: Vec<(&str, &str, &str)> = match shape.as_str() {
                "round" => vec![("diameter", "rot.dia", "rot.diaTip")],
                "rect" => vec![("width", "rot.width", ""), ("height", "rot.height", "")],
                "poly" => vec![("sides", "rot.sides", ""), ("flats", "rot.flats", "rot.flatsTip")],
                _ => vec![("d0", "rot.d0", ""), ("d1", "rot.d1", ""), ("coneLen", "rot.coneLen", "")],
            };
            if laser && s("kind") == "roller" && shape == "round" {
                nums.push(("rollerDia", "rot.roller", "rot.rollerTip"));
            }
            if s("axis") == "y" {
                nums.push(("mmPerRot", if port == "x" { "rot.mprX" } else { "rot.mpr" }, "rot.mprTip"));
            }
            for (k, label, tip) in nums {
                let t = if tip.is_empty() { String::new() } else { tx.t(tip) };
                if let Some(v) = row(ui, &tx.t(label), &t, |ui| num_in(ui, &format!("rot-{k}"), js(&r[k]), true)) {
                    // parseFloat; nur > 0 wird übernommen
                    let n = parse_float(&v);
                    if n > 0.0 {
                        patch.insert(k.into(), jn(n));
                    }
                }
            }
            // eckig im Futter mit A-Achse: Schnitte rundherum, dazu der Eckenradius
            if shape == "rect" && s("axis") == "a" {
                let around = r["around"] == json!(true);
                if let Some(v) = check(ui, tx, "rot.around", "rot.aroundTip", around, true) {
                    patch.insert("around".into(), json!(v));
                }
                if around {
                    if let Some(v) = row(ui, &tx.t("rot.corner"), &tx.t("rot.cornerTip"), |ui| num_in(ui, "rot-corner", js(&r["corner"]), true)) {
                        let n = parse_float(&v);
                        if n >= 0.0 {
                            patch.insert("corner".into(), jn(n));
                        }
                    }
                }
            }
            if let Some(v) = check(ui, tx, "rot.reverse", "rot.reverseTip", r["reverse"] == json!(true), true) {
                patch.insert("reverse".into(), json!(v));
            }
            let stock: rotarystock::RotaryStock = serde_json::from_value(r.clone()).unwrap_or_else(|_| serde_json::from_value(rotary_defaults()).expect("rotary"));
            let c = jsmath::to_fixed(rotarystock::perimeter(&stock), 1);
            let info = if shape == "round" {
                tx.tv("rot.info", &[("c", c), ("d", js(&r["diameter"]))])
            } else {
                tx.tv("rot.info2", &[("name", tx.t(&format!("rot.shape.{shape}"))), ("c", c)])
            };
            ui.label(RichText::new(info).font(theme::font(9.6, W::Semi)));
            let (block, warn) = Rotary::load(&st).check(laser, None, tx);
            let ck = block.as_ref().map(|b| format!("⚠ {b}")).or_else(|| warn.map(|w| format!("⚠ {w}"))).or_else(|| (s("axis") == "a").then(|| tx.t("rot.aNote")));
            if let Some(ck) = ck {
                ui.add(egui::Label::new(RichText::new(ck).color(WARNING)).wrap());
            }
            // die Steuerung rechnet sonst ein zweites Mal um
            if ruida && s("axis") != "a" {
                ui.add(egui::Label::new(RichText::new(format!("⚠ {}", tx.t("rot.ruidaOwn"))).color(WARNING)).wrap());
            }
            let wd = ui.available_width();
            let t = tx.t("rot.preview");
            // 3D-Vorschau auf dem runden Teil (openRotaryPreview → view3dwin.rs)
            open3d = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(wd, 24.0)), Some("view3d"), &t, true).clicked();
            let tx = &self.tx;
            hint(ui, &tx.t(match (laser, along_y) {
                (true, false) => "rot.hint",
                (true, true) => "rot.hint.y",
                (false, false) => "rot.millHint",
                (false, true) => "rot.millHint.y",
            }));
            if shape != "round" {
                let b = if along_y { "X" } else { "Y" };
                let a = if along_y { "Y" } else { "X" };
                hint(ui, &tx.tv(if rotarystock::bend(&stock) > 0.0 { "rot.hint.around" } else if rotarystock::is_prism(&stock) { "rot.hint.prism" } else { "rot.hint.cone" }, &[("b", b.into()), ("a", a.into())]));
            }
        }
        if !patch.is_empty() {
            rotary_set(&mut r, &patch);
            store_keys(self, &[("cnc_craft_rotary", r.to_string())]);
        }
        if open3d {
            self.v3d_open("cylinder");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(kv: &[(&str, &str)]) -> Settings {
        Settings::from_map(kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect())
    }

    #[test]
    fn rotary_like_set_rotary() {
        let mut r = rotary_defaults();
        let p = json!({ "sides": 40.4, "d0": -3, "shape": "poly" });
        rotary_set(&mut r, p.as_object().unwrap());
        assert_eq!((&r["sides"], &r["d0"], &r["shape"]), (&json!(12), &json!(1), &json!("poly")));
        // Reihenfolge der Schlüssel wie das Objekt in rotary.ts
        assert!(r.to_string().starts_with(r#"{"on":false,"axis":"y","kind":"roller","diameter":80"#));
        let st = map(&[("cnc_craft_rotary", r#"{"on":true,"axis":"q","sides":"0","diameter":12.5}"#)]);
        let l = rotary_load(&st);
        assert_eq!((&l["on"], &l["axis"], &l["sides"], &l["diameter"]), (&json!(true), &json!("y"), &json!(6), &json!(12.5)));
    }

    #[test]
    fn curve_and_arc_settings() {
        let st = map(&[("cnc_craft_feed_adapt", r#"{"on":true,"minPct":3}"#), ("cnc_craft_arc_fit", r#"{"tol":-1}"#)]);
        assert_eq!(feed_adapt(&st), (true, 10.0));
        assert_eq!(arc_fit(&st), (false, 0.01));
    }
}
