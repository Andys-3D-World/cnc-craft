//! MATERIAL-DATENBANK + „MEINE FRÄS-PROFILE“ WIE IN DER APP (src-ui/matdb.rs, Zeilen und Änderungen src-ui/matdbh.rs,
//! Regeln src/toolLibrary.ts: setMaterial/resetMaterial/addMaterial/removeMaterial/saveMaterials, src/millProfiles.ts:
//! add/update/removeMillProfile). Geöffnet über den Bücher-Knopf neben der Material-Auswahl (mprof.rs) und in den
//! Werkzeug-Einstellungen der Bibliothek (libtab.rs).
//! Werte prüft dieselbe Rust-Datei wie in der App (cutdata.rs: clean, materials, profiles, calc). Gespeichert wird nur in
//! der Datei des Probestücks (natstore.rs) unter denselben Schlüsseln wie in der App ({ edits, custom } bzw. die
//! Profil-Liste); der Schnittdaten-Rechner (Libs::calc_cut, mprof.rs) liest sie von dort, so gelten Änderungen dort gleich.
//! Nichts hier geht an die Maschine.
use crate::libdata::{id_of, js_json, num, text, Libs, KEY_MATERIALS, KEY_PROFILES};
use crate::natstore::Store;
use crate::settings::Settings;
use crate::texts::{plain, Texts};
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{ACCENT, DIM, MUTED, TEXT, WARNING};
use crate::{cutdata, App};
use eframe::egui::{self, vec2, RichText};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::HashMap;

/// höchstens so viele Profile (MAX_PROFILES in millProfiles.ts)
pub const MAX_PROFILES: usize = 200;
const KEY_TOOL_SETTINGS: &str = "cnc_craft_tool_settings";

fn cut(job: Value) -> Value {
    serde_json::from_value::<cutdata::Job>(js_json(job)).map(|j| js_json(cutdata::run(&j))).unwrap_or(Value::Null)
}
fn arr(v: Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a,
        _ => vec![],
    }
}

/// parseFloat aus JavaScript: führende Zahl lesen, sonst NaN
pub fn parse_float(s: &str) -> f64 {
    let t = s.trim_start();
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    if t[i..].starts_with("Infinity") {
        return if t.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut digits = i > start;
    if i < b.len() && b[i] == b'.' {
        let k = i + 1;
        let mut j = k;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > k || digits {
            digits |= j > k;
            i = j;
        }
    }
    if !digits {
        return f64::NAN;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let k = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > k {
            i = j;
        }
    }
    t[..i].trim_end_matches('.').parse::<f64>().or_else(|_| t[..i].parse::<f64>()).unwrap_or(f64::NAN)
}
/// Zahl für ein JSON-Feld: NaN/±∞ werden null (JSON.stringify)
fn jnum(v: f64) -> Value {
    if v.is_finite() {
        js_json(json!(v))
    } else {
        Value::Null
    }
}
/// .slice(0, n) in UTF-16-Einheiten
fn slice16(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        used += c.len_utf16();
        if used > n {
            break;
        }
        out.push(c);
    }
    out
}
/// String(v) wie in JavaScript ("" für fehlend, wie in matdbh.rs)
pub fn jstr(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => crate::jsmath::js_num(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Bool(b)) => b.to_string(),
        Some(x) => x.to_string(),
    }
}
/// Basis 36 wie Number.prototype.toString(36) für ganze Zahlen
fn base36(mut n: u64) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut v = vec![];
    while n > 0 {
        v.push(D[(n % 36) as usize]);
        n /= 36;
    }
    v.reverse();
    String::from_utf8(v).unwrap_or_default()
}
fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
/// Zufällige Ziffern in Basis 36 (Math.random().toString(36).slice(2, 2 + n))
fn rnd36(n: usize) -> String {
    let mut x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as u64).unwrap_or(7) | 1;
    let mut s = String::new();
    for _ in 0..n {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.push_str(&base36(x % 36));
    }
    s
}
/// Kennung eines neuen eigenen Materials: "c_" + Zeit + 3 Zeichen (addMaterial)
pub fn new_material_id() -> String {
    format!("c_{}{}", base36(now_ms()), rnd36(3))
}
/// Kennung eines neuen Profils: "mp" + Zeit + 4 Zeichen, nie doppelt (newId in millProfiles.ts)
pub fn new_profile_id(profiles: &[Value]) -> String {
    loop {
        let id = format!("mp{}{}", base36(now_ms()), rnd36(4));
        if !profiles.iter().any(|p| id_of(p) == id) {
            return id;
        }
    }
}

// ------------------------------------------------------------------ Materialien (toolLibrary.ts)

/// Eingebaute Materialien mit den Werten ab Werk
pub fn builtin() -> Vec<Value> {
    arr(cut(json!({ "op": "materials", "data": {} })))
}
const VALS: [&str; 4] = ["vc", "fzK", "fzMax", "ap"];

/// materialEdited: eingebautes Material mit geänderten Werten?
pub fn edited(mats: &[Value], id: &str) -> bool {
    let b = builtin();
    match (b.iter().find(|x| id_of(x) == id), mats.iter().find(|x| id_of(x) == id)) {
        (Some(b), Some(m)) => VALS.iter().any(|k| num(b, k) != num(m, k)),
        _ => false,
    }
}

/// Material ändern wie set_mat in matdbh.rs + setMaterial: k = "name" oder eine der vier Zahlen (Text aus dem Feld).
/// Ungültige Zahlen behalten den bisherigen Wert, zu große/kleine gehen an die Grenze (cutdata.rs, op clean)
pub fn set_material(mats: &mut [Value], id: &str, k: &str, v: &str) -> bool {
    let Some(m) = mats.iter_mut().find(|x| id_of(x) == id) else { return false };
    let mut merged = m.clone();
    if k == "name" {
        merged["name"] = json!(v);
    } else if VALS.contains(&k) {
        merged[k] = jnum(parse_float(v));
    } else {
        return false;
    }
    let d = VALS.map(|f| num(m, f));
    let c = cut(json!({ "op": "clean", "x": merged, "d": d }));
    if !VALS.iter().all(|f| c.get(*f).and_then(Value::as_f64).is_some_and(f64::is_finite)) {
        return false;
    }
    for f in VALS {
        m[f] = c[f].clone();
    }
    if k == "name" && m.get("custom") == Some(&Value::Bool(true)) {
        let n = slice16(crate::gcodelint::js_trim(v), 60);
        if !n.is_empty() {
            m["name"] = json!(n);
        }
    }
    true
}
/// resetMaterial: Werte ab Werk
pub fn reset_material(mats: &mut [Value], id: &str) -> bool {
    let b = builtin();
    let (Some(b), Some(m)) = (b.iter().find(|x| id_of(x) == id), mats.iter_mut().find(|x| id_of(x) == id)) else { return false };
    for f in VALS {
        m[f] = b[f].clone();
    }
    true
}
/// addMaterial: neues eigenes Material mit den Werten von `from` (sonst dem ersten)
pub fn add_material(mats: &mut Vec<Value>, name: &str, from: &str, id: &str) -> String {
    let Some(src) = mats.iter().find(|x| id_of(x) == from).or_else(|| mats.first()).cloned() else { return String::new() };
    let n = slice16(crate::gcodelint::js_trim(name), 60);
    let mut m = Map::new();
    m.insert("id".into(), json!(id));
    for f in VALS {
        m.insert(f.into(), src[f].clone());
    }
    m.insert("name".into(), json!(if n.is_empty() { "?".to_string() } else { n }));
    m.insert("custom".into(), json!(true));
    mats.push(Value::Object(m));
    id.to_string()
}
/// removeMaterial: nur eigene
pub fn remove_material(mats: &mut Vec<Value>, id: &str) -> bool {
    let before = mats.len();
    mats.retain(|x| !(id_of(x) == id && x.get("custom") == Some(&Value::Bool(true))));
    mats.len() != before
}
/// Gespeicherter Stand wie saveMaterials: { edits: { id: Werte }, custom: [eigene] }
pub fn materials_data(mats: &[Value]) -> Value {
    let mut edits = Map::new();
    for b in builtin() {
        let id = id_of(&b);
        if let Some(m) = mats.iter().find(|x| id_of(x) == id) {
            if edited(mats, id) {
                edits.insert(id.into(), json!({ "vc": m["vc"], "fzK": m["fzK"], "fzMax": m["fzMax"], "ap": m["ap"] }));
            }
        }
    }
    let custom: Vec<Value> = mats
        .iter()
        .filter(|m| m.get("custom") == Some(&Value::Bool(true)))
        .map(|m| json!({ "id": m["id"], "name": m["name"], "vc": m["vc"], "fzK": m["fzK"], "fzMax": m["fzMax"], "ap": m["ap"] }))
        .collect();
    json!({ "edits": edits, "custom": custom })
}

/// Name eines Materials (eingebaute übersetzt, eigene wie eingegeben)
fn mat_name(libs: &Libs, id: &str, tx: &Texts) -> String {
    libs.material_name(id, tx)
}

/// Beispiel-Werkzeug der Spalte „Beispiel“: `{ ...typeGeom("endmill"), diameter: 6, flutes: 2, fluteLen: 22, toolMat: "carbide" }`
pub fn sample_tool() -> Value {
    let mut o = Map::new();
    o.insert("type".into(), json!("endmill"));
    if let Some(d) = Libs::type_defaults().get("endmill").and_then(Value::as_object) {
        for (k, v) in d {
            o.insert(k.clone(), v.clone());
        }
    }
    o.insert("diameter".into(), json!(6));
    o.insert("flutes".into(), json!(2));
    o.insert("fluteLen".into(), json!(22));
    o.insert("toolMat".into(), json!("carbide"));
    Value::Object(o)
}
/// Spalte „Beispiel“: S · F · Zustellung (und „Grenze“, wenn die Maschinen-Grenzen greifen)
pub fn example(libs: &Libs, id: &str, inch: bool, tx: &Texts) -> String {
    let r = libs.calc_cut(&sample_tool(), id);
    let feed = num(&r, "feedrate");
    let f = if inch { format!("{} in/min", crate::units::fmt_len(feed, 0.0, true)) } else { format!("F{}", jstr(r.get("feedrate"))) };
    let mut s = format!("S{} · {f} · {} {}", jstr(r.get("rpm")), crate::units::fmt_len_short(num(&r, "stepZ"), 2.0, inch), if inch { "in" } else { "mm" });
    if r.get("limited") == Some(&Value::Bool(true)) {
        s += &format!(" ({})", tx.t("matdb.limited"));
    }
    s
}

// ------------------------------------------------------------------ Fräs-Profile (millProfiles.ts)

fn sanitize(p: &Value) -> Option<Value> {
    arr(cut(json!({ "op": "profiles", "raw": [p] }))).into_iter().next()
}
/// addMillProfile: neues Profil mit Kennung `id`; None = Werte ungültig oder Liste voll
pub fn add_profile(profiles: &mut Vec<Value>, values: &Value, id: &str) -> Option<String> {
    let mut v = values.clone();
    v["id"] = json!(id);
    let p = sanitize(&v)?;
    if profiles.len() >= MAX_PROFILES {
        return None;
    }
    let id = id_of(&p).to_string();
    profiles.push(p);
    Some(id)
}
/// updateMillProfile: Felder ändern (None = Feld löschen); ungültige Pflichtwerte werden nicht übernommen
pub fn update_profile(profiles: &mut [Value], id: &str, patch: &[(&str, Option<Value>)]) -> bool {
    let Some(i) = profiles.iter().position(|p| id_of(p) == id) else { return false };
    let mut m = profiles[i].as_object().cloned().unwrap_or_default();
    for (k, v) in patch {
        match v {
            Some(v) => {
                m.insert(k.to_string(), v.clone());
            }
            None => {
                m.shift_remove(*k);
            }
        }
    }
    m.insert("id".into(), json!(id));
    let Some(p) = sanitize(&Value::Object(m)) else { return false };
    profiles[i] = p;
    true
}
/// removeMillProfile
pub fn remove_profile(profiles: &mut Vec<Value>, id: &str) -> bool {
    let before = profiles.len();
    profiles.retain(|p| id_of(p) != id);
    profiles.len() != before
}
/// Feld eines Profils aus dem Fenster ändern wie set_prof in matdbh.rs: Pflichtwerte leer/ungültig nicht übernehmen,
/// Ø und Eintauchen dürfen leer sein; Werkzeug wählen übernimmt dessen Ø
pub fn set_profile_field(profiles: &mut [Value], tools: &[Value], id: &str, k: &str, val: &str) -> bool {
    if k == "name" {
        return update_profile(profiles, id, &[("name", Some(json!(val)))]);
    }
    if k == "toolId" {
        return match tools.iter().find(|t| !val.is_empty() && id_of(t) == val) {
            Some(t) => update_profile(profiles, id, &[("toolId", Some(t["id"].clone())), ("diameter", t.get("diameter").cloned())]),
            None => update_profile(profiles, id, &[("toolId", None)]),
        };
    }
    let v = parse_float(val);
    if k == "diameter" || k == "plungeFeed" {
        update_profile(profiles, id, &[(k, (v > 0.0).then(|| jnum(v)))])
    } else if v > 0.0 && ["feedrate", "rpm", "stepZ"].contains(&k) {
        update_profile(profiles, id, &[(k, Some(jnum(v)))])
    } else {
        false
    }
}
/// Neues Profil aus den Werten eines Werkzeugs (add_prof in matdbh.rs); Drehzahl fehlt = 12000
pub fn add_profile_from_tool(profiles: &mut Vec<Value>, tool: &Value, name: &str, id: &str) -> Option<String> {
    let rpm = if num(tool, "rpm") > 0.0 { tool["rpm"].clone() } else { json!(12000) };
    let mut v = Map::new();
    v.insert("name".into(), json!(name));
    for k in ["toolId", "diameter", "feedrate", "rpm", "stepZ", "plungeFeed"] {
        let val = match k {
            "toolId" => tool.get("id").cloned(),
            "rpm" => Some(rpm.clone()),
            _ => tool.get(k).cloned(),
        };
        if let Some(x) = val {
            v.insert(k.into(), x);
        }
    }
    add_profile(profiles, &Value::Object(v), id)
}
/// toolForShape: eigenes Werkzeug der Form, sonst das Standard-Werkzeug, sonst das erste
pub fn tool_for<'a>(libs: &'a Libs, shape: Option<&Value>) -> Option<&'a Value> {
    let items = &libs.tools.items;
    shape
        .and_then(|s| s.get("toolId")).and_then(Value::as_str)
        .and_then(|id| items.iter().find(|t| id_of(t) == id))
        .or_else(|| libs.tools.active_id().and_then(|a| items.iter().find(|t| id_of(t) == a)))
        .or_else(|| items.first())
}
/// toolLabel: „T1 · Ø6 · Name“
pub fn tool_label(tools: &[Value], i: usize, inch: bool) -> String {
    format!("T{} · {} · {}", i + 1, crate::mprof::fmt_dia(num(&tools[i], "diameter"), inch), text(&tools[i], "name"))
}

/// Material in den Werkzeug-Einstellungen fehlt (gelöscht)? Dann das erste (saveMaterials)
fn fix_tool_material(libs: &mut Libs) -> bool {
    let cur = text(&libs.tools.settings, "material").to_string();
    if libs.materials.iter().any(|m| id_of(m) == cur) {
        return false;
    }
    let Some(first) = libs.materials.first().map(|m| id_of(m).to_string()) else { return false };
    libs.tools.settings["material"] = json!(first);
    true
}

// ------------------------------------------------------------------ Fenster

/// Zustand des Fensters (nicht in der Datei)
#[derive(Default)]
struct Win {
    open: bool,
    libs: Option<Libs>,
    /// angefangene Eingaben: "m|id|feld" / "p|id|feld" → Text
    buf: HashMap<String, String>,
    /// Frage „löschen?“: (Material?, Kennung, Text)
    ask: Option<(bool, String, String)>,
    /// Fehler beim Speichern
    msg: Option<String>,
}

thread_local! {
    static WIN: RefCell<Win> = RefCell::new(Win::default());
}

/// Fenster öffnen (Bücher-Knopf); liest die Werte neu
pub fn open() {
    WIN.with(|w| {
        let mut w = w.borrow_mut();
        w.open = true;
        w.libs = None;
        w.buf.clear();
        w.ask = None;
        w.msg = None;
    });
}

/// Zahl-/Textfeld, das erst beim Verlassen (oder Enter) übernommen wird – wie on:change in der App.
/// Rückgabe: Text zum Übernehmen
fn cell(ui: &mut egui::Ui, buf: &mut HashMap<String, String>, key: String, shown: String, width: f32, hint: &str) -> Option<String> {
    let mut s = buf.get(&key).cloned().unwrap_or(shown);
    let mut te = egui::TextEdit::singleline(&mut s).desired_width(width);
    if !hint.is_empty() {
        te = te.hint_text(hint);
    }
    let r = ui.add(te);
    if r.changed() {
        buf.insert(key.clone(), s.clone());
    }
    if r.lost_focus() {
        return buf.remove(&key);
    }
    None
}

/// Kopf einer Spalte: Name und Einheit klein darunter
fn head(ui: &mut egui::Ui, name: &str, unit: &str, tip: &str) {
    let r = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(name).font(theme::font(10.0, W::Bold)).color(MUTED));
        if !unit.is_empty() {
            ui.label(RichText::new(unit).font(theme::font(8.6, W::Regular)).color(DIM));
        }
    });
    if !tip.is_empty() {
        r.response.on_hover_text(plain(tip));
    }
}

enum Act {
    SetMat(String, String, String),
    ResetMat(String),
    AskDelMat(String),
    AddMat,
    SetProf(String, String, String),
    AskDelProf(String),
    AddProf,
}

impl App {
    /// Fenster „Material-Datenbank“ (jedes Bild; zeigt nur etwas, wenn offen)
    pub(crate) fn matdb_window(&mut self, ctx: &egui::Context) {
        let mut w = WIN.with(|w| std::mem::take(&mut *w.borrow_mut()));
        if !w.open {
            WIN.with(|x| *x.borrow_mut() = w);
            return;
        }
        if w.libs.is_none() {
            w.libs = Some(Libs::load(&Settings::load(), &self.tx));
        }
        let tx = &self.tx;
        let inch = crate::unitfld::inch();
        let mut open = true;
        let mut acts: Vec<Act> = Vec::new();
        let Some(libs) = w.libs.as_ref() else { return };
        let cur_mat = text(&libs.tools.settings, "material").to_string();
        let tools = libs.tools.items.clone();
        crate::theme::window(tx.t("matdb.title"))
            .id(egui::Id::unique("nat-matdb"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(860.0)
            .default_height(620.0)
            .show(ctx, |ui| {
                // ---- Meine Fräs-Profile
                ui.label(RichText::new(tx.t("mprof.own")).font(theme::font(12.0, W::Bold)).color(TEXT));
                ui.add(egui::Label::new(RichText::new(plain(&tx.t("mprof.dbDesc"))).font(theme::font(9.8, W::Regular)).color(MUTED)).wrap());
                ui.add_space(4.0);
                egui::ScrollArea::vertical().id_salt("matdb-prof").max_height(200.0).auto_shrink([false, true]).show(ui, |ui| {
                    egui::Grid::new("matdb-prof-grid").striped(true).spacing([8.0, 4.0]).show(ui, |ui| {
                        head(ui, &tx.t("mprof.name"), "", "");
                        head(ui, &tx.t("mprof.tool"), "", &tx.t("mprof.toolTip"));
                        head(ui, "Ø", "mm", &tx.t("mprof.diaTip"));
                        head(ui, &tx.t("mprof.feed"), "mm/min", "");
                        head(ui, &tx.t("mprof.rpm"), &tx.t("unit.rpm"), "");
                        head(ui, &tx.t("matdb.ap"), "mm", "");
                        head(ui, &tx.t("mprof.plunge"), "mm/min", &tx.t("mprof.plungeTip"));
                        ui.label("");
                        ui.end_row();
                        for p in &libs.profiles {
                            let pid = id_of(p).to_string();
                            if let Some(v) = cell(ui, &mut w.buf, format!("p|{pid}|name"), text(p, "name").to_string(), 150.0, "") {
                                acts.push(Act::SetProf(pid.clone(), "name".into(), v));
                            }
                            let tid = text(p, "toolId").to_string();
                            let shown = tools.iter().position(|t| id_of(t) == tid).map(|i| tool_label(&tools, i, inch)).unwrap_or_else(|| "–".into());
                            let mut pick: Option<String> = None;
                            egui::ComboBox::from_id_salt(format!("matdb-pt-{pid}")).width(140.0).selected_text(shown).show_ui(ui, |ui| {
                                if ui.selectable_label(tid.is_empty(), "–").clicked() && !tid.is_empty() {
                                    pick = Some(String::new());
                                }
                                for (i, t) in tools.iter().enumerate() {
                                    if ui.selectable_label(id_of(t) == tid, tool_label(&tools, i, inch)).clicked() && id_of(t) != tid {
                                        pick = Some(id_of(t).to_string());
                                    }
                                }
                            });
                            if let Some(v) = pick {
                                acts.push(Act::SetProf(pid.clone(), "toolId".into(), v));
                            }
                            for (k, wd, hint) in [("diameter", 50.0, "–".to_string()), ("feedrate", 60.0, String::new()), ("rpm", 60.0, String::new()), ("stepZ", 50.0, String::new()), ("plungeFeed", 60.0, tx.t("mprof.auto"))] {
                                if let Some(v) = cell(ui, &mut w.buf, format!("p|{pid}|{k}"), jstr(p.get(k)), wd, &hint) {
                                    acts.push(Act::SetProf(pid.clone(), k.into(), v));
                                }
                            }
                            if theme::text_button(ui, &mut self.icons, Btn::Danger, Slot::Flow(vec2(30.0, 24.0)), Some("delete"), "", true).on_hover_text(tx.t("mprof.delTip")).clicked() {
                                acts.push(Act::AskDelProf(pid.clone()));
                            }
                            ui.end_row();
                        }
                    });
                });
                let wa = 44.0 + ui.painter().layout_no_wrap(tx.t("mprof.add"), theme::font(9.9, W::Regular), TEXT).size().x;
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(wa, 28.0)), Some("plus"), &tx.t("mprof.add"), !tools.is_empty()).on_hover_text(plain(&tx.t("mprof.addTip"))).clicked() {
                    acts.push(Act::AddProf);
                }
                ui.add_space(10.0);
                // ---- Material-Datenbank
                ui.label(RichText::new(tx.t("matdb.title")).font(theme::font(12.0, W::Bold)).color(TEXT));
                ui.add(egui::Label::new(RichText::new(plain(&tx.t("matdb.desc"))).font(theme::font(9.8, W::Regular)).color(MUTED)).wrap());
                ui.add_space(4.0);
                egui::ScrollArea::vertical().id_salt("matdb-mat").max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
                    egui::Grid::new("matdb-mat-grid").striped(true).spacing([8.0, 4.0]).show(ui, |ui| {
                        head(ui, &tx.t("matdb.name"), "", "");
                        head(ui, "vc", "m/min", &tx.t("matdb.vcTip"));
                        head(ui, "fz", "× Ø", &tx.t("matdb.fzKTip"));
                        head(ui, "fz max", "mm", &tx.t("matdb.fzMaxTip"));
                        head(ui, &tx.t("matdb.ap"), "× Ø", &tx.t("matdb.apTip"));
                        head(ui, &tx.t("matdb.ex"), "Ø6 · Z2", &tx.t("matdb.exTip"));
                        ui.label("");
                        ui.end_row();
                        for m in &libs.materials {
                            let mid = id_of(m).to_string();
                            let custom = m.get("custom") == Some(&Value::Bool(true));
                            let is_edited = edited(&libs.materials, &mid);
                            if custom {
                                if let Some(v) = cell(ui, &mut w.buf, format!("m|{mid}|name"), text(m, "name").to_string(), 150.0, "") {
                                    acts.push(Act::SetMat(mid.clone(), "name".into(), v));
                                }
                            } else {
                                ui.horizontal(|ui| {
                                    let col = if mid == cur_mat { ACCENT } else { TEXT };
                                    ui.label(RichText::new(mat_name(libs, &mid, tx)).color(col).strong());
                                    if is_edited {
                                        ui.label(RichText::new(tx.t("matdb.edited")).font(theme::font(9.0, W::Regular)).color(WARNING));
                                    }
                                });
                            }
                            for k in VALS {
                                if let Some(v) = cell(ui, &mut w.buf, format!("m|{mid}|{k}"), jstr(m.get(k)), 56.0, "") {
                                    acts.push(Act::SetMat(mid.clone(), k.into(), v));
                                }
                            }
                            ui.label(RichText::new(example(libs, &mid, inch, tx)).font(theme::font(9.4, W::Regular)).color(MUTED));
                            if custom {
                                if theme::text_button(ui, &mut self.icons, Btn::Danger, Slot::Flow(vec2(30.0, 24.0)), Some("delete"), "", true).on_hover_text(tx.t("matdb.delTip")).clicked() {
                                    acts.push(Act::AskDelMat(mid.clone()));
                                }
                            } else if is_edited {
                                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(30.0, 24.0)), Some("undo"), "", true).on_hover_text(tx.t("matdb.resetTip")).clicked() {
                                    acts.push(Act::ResetMat(mid.clone()));
                                }
                            } else {
                                ui.label("");
                            }
                            ui.end_row();
                        }
                    });
                });
                ui.add(egui::Label::new(RichText::new(plain(&tx.t("matdb.hint"))).font(theme::font(9.4, W::Regular)).color(DIM)).wrap());
                ui.add(egui::Label::new(RichText::new(tx.t("nat.lib.note")).font(theme::font(9.4, W::Regular)).color(WARNING)).wrap());
                if let Some(m) = &w.msg {
                    ui.label(RichText::new(m).color(theme::DANGER));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let wm = 44.0 + ui.painter().layout_no_wrap(tx.t("matdb.add"), theme::font(9.9, W::Regular), TEXT).size().x;
                    if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(wm, 28.0)), Some("plus"), &tx.t("matdb.add"), true).clicked() {
                        acts.push(Act::AddMat);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let wc = 30.0 + ui.painter().layout_no_wrap(tx.t("dlg.close"), theme::font(9.9, W::Regular), TEXT).size().x;
                        if theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(wc, 28.0)), None, &tx.t("dlg.close"), true).clicked() {
                            w.open = false;
                        }
                    });
                });
            });
        if !open {
            w.open = false;
        }
        // Frage: wirklich löschen?
        let mut del: Option<(bool, String)> = None;
        if let Some((is_mat, id, msg)) = w.ask.clone() {
            let mut close = false;
            egui::Modal::new(egui::Id::unique("nat-matdb-del")).show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.add(egui::Label::new(msg).wrap());
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(tx.t("dlg.cancel")).clicked() {
                        close = true;
                    }
                    let lbl = tx.t(if is_mat { "matdb.delTip" } else { "mprof.delTip" });
                    if ui.add(egui::Button::new(RichText::new(lbl).color(theme::DANGER))).clicked() {
                        del = Some((is_mat, id.clone()));
                        close = true;
                    }
                });
            });
            if close {
                w.ask = None;
            }
        }
        // Änderungen anwenden und speichern
        let mut save = false;
        if let Some(libs) = w.libs.as_mut() {
            for a in acts {
                match a {
                    Act::SetMat(id, k, v) => save |= set_material(&mut libs.materials, &id, &k, &v),
                    Act::ResetMat(id) => save |= reset_material(&mut libs.materials, &id),
                    Act::AskDelMat(id) => w.ask = Some((true, id.clone(), tx.tv("matdb.delConfirm", &[("name", libs.material_name(&id, tx))]))),
                    Act::AddMat => {
                        let cur = text(&libs.tools.settings, "material").to_string();
                        let name = tx.tv("matdb.newName", &[("from", libs.material_name(&cur, tx))]);
                        let id = add_material(&mut libs.materials, &name, &cur, &new_material_id());
                        // neues Namensfeld gleich zum Tippen
                        w.buf.insert(format!("m|{id}|name"), name);
                        save = true;
                    }
                    Act::SetProf(id, k, v) => save |= set_profile_field(&mut libs.profiles, &libs.tools.items, &id, &k, &v),
                    Act::AskDelProf(id) => {
                        if let Some(p) = libs.profiles.iter().find(|p| id_of(p) == id) {
                            w.ask = Some((false, id.clone(), tx.tv("matdb.delConfirm", &[("name", text(p, "name").to_string())])));
                        }
                    }
                    Act::AddProf => {
                        // Werte des Werkzeugs der Auswahl (sonst Standard-Werkzeug) als Startpunkt
                        let sel = self.ed.selected(&self.project);
                        if let Some(t) = tool_for(libs, sel.first().copied()).cloned() {
                            let id = new_profile_id(&libs.profiles);
                            save |= add_profile_from_tool(&mut libs.profiles, &t, &tx.t("mprof.newName"), &id).is_some();
                        }
                    }
                }
            }
            if let Some((is_mat, id)) = del {
                save |= if is_mat { remove_material(&mut libs.materials, &id) } else { remove_profile(&mut libs.profiles, &id) };
            }
        }
        if save {
            w.msg = self.matdb_store(w.libs.as_mut());
        }
        WIN.with(|x| *x.borrow_mut() = w);
    }

    /// Materialien und Profile in die Datei des Probestücks (nie in die der App), danach alles neu lesen lassen
    fn matdb_store(&mut self, libs: Option<&mut Libs>) -> Option<String> {
        let libs = libs?;
        let mut own = Store::load();
        store_into(libs, &mut own);
        let err = own.save().err().map(|e| self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        crate::rpanel::reload();
        crate::mprof::reload();
        self.lib.forget_cache();
        err
    }
}

/// Die Schlüssel der App in den Speicher des Probestücks: Materialien, Profile und – wenn das gewählte Material
/// gelöscht wurde – die Werkzeug-Einstellungen
pub fn store_into(libs: &mut Libs, own: &mut Store) {
    own.set(KEY_MATERIALS, materials_data(&libs.materials).to_string());
    own.set(KEY_PROFILES, Value::Array(libs.profiles.clone()).to_string());
    if fix_tool_material(libs) {
        own.set(KEY_TOOL_SETTINGS, libs.tools.settings.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn libs_with(pairs: &[(&str, &str)]) -> Libs {
        let st = Settings::from_map(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
        Libs::load(&st, &Texts::new("en"))
    }

    /// Zwilling: jede Eingabe im Fenster wie in der App (matdb-fixtures.ts) – Liste, gespeicherter Stand, Profile,
    /// „geändert“, Namen, Beispiel-Spalte und der Rechner für jedes Werkzeug in jedem Material nach jedem Schritt
    #[test]
    fn same_lists_saved_state_and_cut_data_as_the_app_window() {
        let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/matdb-twins.json")).expect("matdb-twins.json – node native/tests/matdb-fixtures.ts");
        let cases: Vec<Value> = serde_json::from_str(&raw).unwrap();
        assert_eq!(cases.len(), 2);
        let mut bad = vec![];
        let mut steps = 0;
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let st = Settings::from_map(serde_json::from_value(c["settings"].clone()).unwrap());
            let mut l = Libs::load(&st, &tx);
            let mut own = Store::at(std::env::temp_dir().join("matdb-twin-unused.json"));
            for (k, (s, want)) in c["steps"].as_array().unwrap().iter().zip(c["out"].as_array().unwrap()).enumerate() {
                steps += 1;
                let g = |f: &str| s[f].as_str().unwrap_or("").to_string();
                let new_id = want["newId"].as_str().unwrap_or("");
                match g("op").as_str() {
                    "setMat" => {
                        set_material(&mut l.materials, &g("id"), &g("k"), &g("v"));
                    }
                    "resetMat" => {
                        reset_material(&mut l.materials, &g("id"));
                    }
                    "addMat" => {
                        let cur = text(&l.tools.settings, "material").to_string();
                        let n = tx.tv("matdb.newName", &[("from", l.material_name(&cur, &tx))]);
                        add_material(&mut l.materials, &n, &cur, new_id);
                    }
                    "delMat" => {
                        remove_material(&mut l.materials, &g("id"));
                    }
                    "setProf" => {
                        set_profile_field(&mut l.profiles, &l.tools.items, &g("id"), &g("k"), &g("v"));
                    }
                    "addProf" => {
                        let shape = s["tool"].as_str().map(|t| json!({ "toolId": t }));
                        let t = tool_for(&l, shape.as_ref()).cloned().unwrap();
                        add_profile_from_tool(&mut l.profiles, &t, &tx.t("mprof.newName"), new_id);
                    }
                    "delProf" => {
                        remove_profile(&mut l.profiles, &g("id"));
                    }
                    o => panic!("{o}"),
                }
                store_into(&mut l, &mut own);
                let ids: Vec<String> = l.materials.iter().map(|m| id_of(m).to_string()).collect();
                let saved: Value = serde_json::from_str(own.get(KEY_MATERIALS).unwrap()).unwrap();
                let calc: Vec<Value> = l.tools.items.iter().map(|t| Value::Array(ids.iter().map(|id| l.calc_cut(t, id)).collect())).collect();
                let got = json!({
                    "materials": l.materials,
                    "saved": saved,
                    "profiles": l.profiles,
                    "material": l.tools.settings["material"],
                    "edited": ids.iter().filter(|id| edited(&l.materials, id)).collect::<Vec<_>>(),
                    "names": ids.iter().map(|id| l.material_name(id, &tx)).collect::<Vec<_>>(),
                    "examples": ids.iter().map(|id| example(&l, id, false, &tx)).collect::<Vec<_>>(),
                    "calc": calc,
                });
                for f in ["materials", "saved", "profiles", "material", "edited", "names", "examples", "calc"] {
                    if js_json(got[f].clone()) != js_json(want[f].clone()) {
                        bad.push(format!("{name} step {k} {s}: {f}: native {} / app {}", got[f], want[f]));
                    }
                }
            }
        }
        assert_eq!(steps, 32);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn parse_float_like_javascript() {
        assert_eq!(parse_float("12"), 12.0);
        assert_eq!(parse_float(" 1.5mm"), 1.5);
        assert_eq!(parse_float(".25"), 0.25);
        assert_eq!(parse_float("3."), 3.0);
        assert_eq!(parse_float("-2e3x"), -2000.0);
        assert_eq!(parse_float("1e"), 1.0);
        assert!(parse_float("").is_nan());
        assert!(parse_float("abc").is_nan());
        assert!(parse_float(".").is_nan());
    }

    #[test]
    fn edits_are_saved_like_the_app_and_used_by_the_calculator() {
        let mut l = libs_with(&[]);
        let tool = sample_tool();
        let before = l.calc_cut(&tool, "mdf");
        assert!(set_material(&mut l.materials, "mdf", "vc", "300"));
        assert!(edited(&l.materials, "mdf"));
        // ungültig: bleibt; zu groß: an die Grenze
        assert!(set_material(&mut l.materials, "mdf", "fzK", "x"));
        assert!(set_material(&mut l.materials, "mdf", "ap", "99"));
        let m = l.materials.iter().find(|m| id_of(m) == "mdf").unwrap();
        assert_eq!((num(m, "vc"), num(m, "fzK"), num(m, "ap")), (300.0, 0.022, 3.0));
        let after = l.calc_cut(&tool, "mdf");
        assert_ne!(before["rpm"], after["rpm"]);
        // gespeichert und wieder gelesen: gleiche Liste, gleicher Rechner
        let mut own = Store::at(std::env::temp_dir().join("matdb-test-unused.json"));
        store_into(&mut l, &mut own);
        let data = own.get(KEY_MATERIALS).unwrap().to_string();
        assert_eq!(serde_json::from_str::<Value>(&data).unwrap(), json!({ "edits": { "mdf": { "vc": 300, "fzK": 0.022, "fzMax": 0.22, "ap": 3 } }, "custom": [] }));
        let l2 = libs_with(&[(KEY_MATERIALS, &data)]);
        assert_eq!(l2.materials, l.materials);
        assert_eq!(l2.calc_cut(&tool, "mdf"), after);
        // zurücksetzen
        assert!(reset_material(&mut l.materials, "mdf"));
        assert!(!edited(&l.materials, "mdf"));
        assert_eq!(l.calc_cut(&tool, "mdf"), before);
    }

    #[test]
    fn own_materials_add_rename_remove() {
        let mut l = libs_with(&[(KEY_TOOL_SETTINGS, r#"{"material":"alu"}"#)]);
        let id = add_material(&mut l.materials, "  Birch  ", "alu", "c_test1");
        assert_eq!(id, "c_test1");
        let m = l.materials.last().unwrap().clone();
        assert_eq!((text(&m, "name"), num(&m, "vc")), ("Birch", 250.0));
        assert!(set_material(&mut l.materials, &id, "name", "   "));
        assert_eq!(text(l.materials.last().unwrap(), "name"), "Birch");
        assert!(set_material(&mut l.materials, &id, "name", "Oak plank"));
        assert!(!remove_material(&mut l.materials, "alu"), "built-in materials stay");
        l.tools.settings["material"] = json!(id);
        let mut own = Store::at(std::env::temp_dir().join("matdb-test-unused.json"));
        store_into(&mut l, &mut own);
        let l2 = libs_with(&[(KEY_MATERIALS, own.get(KEY_MATERIALS).unwrap())]);
        assert_eq!(l2.material_name(&id, &Texts::new("en")), "Oak plank");
        assert!(remove_material(&mut l.materials, &id));
        store_into(&mut l, &mut own);
        assert_eq!(text(&serde_json::from_str::<Value>(own.get(KEY_TOOL_SETTINGS).unwrap()).unwrap(), "material"), "softwood");
    }

    #[test]
    fn profiles_follow_the_rules_of_the_app() {
        let mut l = libs_with(&[]);
        let t = l.tools.items[0].clone();
        let id = add_profile_from_tool(&mut l.profiles, &t, "New profile", "mpX").unwrap();
        let p = l.profiles[0].clone();
        assert_eq!((text(&p, "toolId"), num(&p, "diameter")), (id_of(&t), num(&t, "diameter")));
        // Pflichtwert leer: nicht übernommen; Ø/Eintauchen leer: gelöscht
        assert!(!set_profile_field(&mut l.profiles, &[], &id, "feedrate", ""));
        assert!(set_profile_field(&mut l.profiles, &[], &id, "feedrate", "1234.5"));
        assert!(set_profile_field(&mut l.profiles, &[], &id, "diameter", ""));
        assert!(set_profile_field(&mut l.profiles, &[], &id, "plungeFeed", "0"));
        let p = &l.profiles[0];
        assert_eq!(num(p, "feedrate"), 1234.5);
        assert!(p.get("diameter").is_none() && p.get("plungeFeed").is_none());
        assert!(set_profile_field(&mut l.profiles, &[], &id, "toolId", ""));
        assert!(l.profiles[0].get("toolId").is_none());
        assert!(remove_profile(&mut l.profiles, &id));
        assert!(l.profiles.is_empty());
    }

    #[test]
    fn example_column_like_matdbh() {
        let l = libs_with(&[(KEY_TOOL_SETTINGS, r#"{"maxRpm":24000,"minRpm":0,"maxFeed":3000}"#)]);
        let tx = Texts::new("en");
        let r = l.calc_cut(&sample_tool(), "softwood");
        let want = format!("S{} · F{} · {} mm", jstr(r.get("rpm")), jstr(r.get("feedrate")), crate::units::fmt_len_short(num(&r, "stepZ"), 2.0, false));
        let got = example(&l, "softwood", false, &tx);
        assert!(got.starts_with(&want), "{got} / {want}");
    }
}
