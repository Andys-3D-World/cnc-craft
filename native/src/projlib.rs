//! BIBLIOTHEK UND PROJEKTDATEI wie impmgr.rs (project_data, load_project_text) der App: gespeichert werden die Werkzeuge,
//! Laser-Ebenen und Plasma-Schnitte, die die Formen benutzen, und bei einem Drehbank-Bett die Dreh-Einstellungen. Beim
//! Öffnen kommt, was in der Bibliothek fehlt, dort hinein (gleiche Kennung mit anderen Werten → neue Kennung, die Formen
//! werden umgehängt: mergeProjectTools / mergeProjectLayers / mergeProjectCuts).
//!
//! Danach gilt wie in der App nur noch die Bibliothek. Weil viele Fenster des Probestücks die Ebenen aus
//! `project.data["laserLayers"]` lesen, steht dort ab dann ein Spiegel der ganzen Bibliothek; legt ein Fenster dort eine
//! Ebene an, wandert sie beim nächsten Bild in die Bibliothek (`lib_sync`). Geschrieben wird nur über natstore.rs, nie in
//! die Dateien der App. Lässt sich nichts speichern, bleibt das Projekt, wie es in der Datei stand.
use crate::gcode::js_roundtrip;
use crate::libdata::{Kind, Libs};
use crate::natstore::{self, Store};
use crate::project::Project;
use crate::settings::Settings;
use crate::{lathewin, latheset, App};
use serde_json::{json, Map, Value};

/// Bibliothek, Schlüssel der Projektdatei, Meldung
const LISTS: [(Kind, &str, &str); 3] = [(Kind::Tools, "tools", "tool.importedFromProject"), (Kind::Laser, "laserLayers", "laser.importedFromProject"), (Kind::Plasma, "plasmaCuts", "plasma.importedFromProject")];

/// Was zuletzt gespiegelt wurde
#[derive(Default)]
pub struct Mirror {
    rev: u64,
    layers: Value,
}

/// Formen umhängen: alte → neue Kennung, alle auf einmal (die neue Kennung des einen kann die alte eines anderen sein)
fn remap(p: &mut Project, k: Kind, moved: &[(String, String)]) {
    if moved.is_empty() {
        return;
    }
    let set = |slot: Option<&mut Value>| {
        let Some(v) = slot else { return };
        if let Some((_, new)) = moved.iter().find(|(old, _)| v.as_str() == Some(old)) {
            *v = json!(new);
        }
    };
    for s in p.beds.iter_mut().flatten() {
        match k {
            Kind::Tools => {
                set(s.get_mut("toolId"));
                // das Werkzeug fürs Restmaterial
                set(s.get_mut("restToolId"));
                // der Schaftfräser für den flachen Boden beim V-Carve
                set(s.get_mut("vClearToolId"));
                // die weiteren Bearbeitungen
                for o in s.get_mut("ops").and_then(Value::as_array_mut).into_iter().flatten() {
                    set(o.get_mut("toolId"));
                }
                // Schnittwerte der Form (millProfiles.ts)
                set(s.get_mut("cutData").filter(|c| c.is_object()).and_then(|c| c.get_mut("toolId")));
            }
            Kind::Laser => set(s.get_mut("laserLayerId")),
            Kind::Plasma => set(s.get_mut("plasmaCutId")),
            Kind::Lathe => {}
        }
    }
    // die Haken „Lasern“ (laserout.rs) ziehen mit ihren Ebenen um
    if k == Kind::Laser {
        p.data.get_mut(crate::laserout::KEY).and_then(Value::as_array_mut).into_iter().flatten().for_each(|v| set(Some(v)));
        // Auge, Schloss und Deckkraft (laserview.rs) auch
        p.data.get_mut(crate::laserview::KEY).and_then(Value::as_array_mut).into_iter().flatten().for_each(|v| set(v.get_mut("id")));
    }
    // Werkzeug der Stift-Löcher beim zweiseitigen Fräsen
    for i in (0..p.beds.len()).filter(|_| k == Kind::Tools) {
        let Some(mut two) = p.bed_entry(i).and_then(|b| b.get("twoSided")).filter(|t| t.is_object()).cloned() else { continue };
        set(two.get_mut("pinToolId"));
        p.set_bed_field(i, "twoSided", Some(two));
    }
    // Reihenfolge der Werkzeuge von Hand (toolorder.rs) zieht mit um
    for i in (0..p.beds.len()).filter(|_| k == Kind::Tools) {
        let Some(mut ids) = p.bed_entry(i).and_then(|b| b.get(crate::toolorder::KEY)).cloned() else { continue };
        ids.as_array_mut().into_iter().flatten().for_each(|v| set(Some(v)));
        p.set_bed_field(i, crate::toolorder::KEY, Some(ids));
    }
}

/// Werkzeuge der Stift-Löcher (zweiseitig fräsen) aller Betten, als Formen geschrieben für `used_by`
fn pin_tools(p: &Project) -> Vec<Value> {
    (0..p.beds.len()).filter_map(|i| p.bed_entry(i)?.get("twoSided")?.get("pinToolId")).filter(|v| v.is_string()).map(|id| json!({ "toolId": id })).collect()
}

fn any_lathe(p: &Project) -> bool {
    (0..p.beds.len()).any(|i| p.bed_mode(i) == "lathe")
}

/// Spiegel der Bibliothek ins Projekt legen
fn mirror(p: &mut Project, libs: &Libs) {
    p.data.insert("tools".into(), json!([]));
    p.data.insert("laserLayers".into(), Value::Array(libs.laser.items.clone()));
    p.data.insert("plasmaCuts".into(), Value::Array(libs.plasma.items.clone()));
    p.set_lists_taken(true);
}

/// Projekt öffnen: Listen der Datei in die Bibliothek, Formen umhängen, Dreh-Einstellungen übernehmen. Gibt die Meldungen
/// (Text-Schlüssel, Anzahl). `own` ist danach geändert, aber noch nicht geschrieben
pub fn take_lists(p: &mut Project, libs: &mut Libs, own: &mut Store) -> Vec<(&'static str, usize)> {
    let notes = merge_lists(p, libs, own);
    // Dreh-Einstellungen nur, wenn ein Bett eine Drehbank ist (oder die Datei)
    if any_lathe(p) || p.file_mode() == "lathe" {
        if let Some(l) = p.data.get("lathe").filter(|l| l.is_object()) {
            own.set(lathewin::KEY, js_roundtrip(latheset::clean(l)).to_string());
        }
    }
    mirror(p, libs);
    notes
}

/// Was ein wartendes Projekt (ptabs.rs) aus der Bibliothek und den Dreh-Einstellungen braucht
#[derive(Default)]
pub struct Carry {
    lists: Vec<(&'static str, Value)>,
    lathe: Option<Value>,
}

/// Das Projekt wird wieder gezeigt: Es gilt die Bibliothek von jetzt. Nur was dort inzwischen fehlt, bringt es wieder mit
fn give_back(p: &mut Project, c: Carry, libs: &mut Libs, own: &mut Store) -> Vec<(&'static str, usize)> {
    for (key, list) in c.lists {
        let have: Vec<&Value> = match key {
            "tools" => &libs.tools.items,
            "laserLayers" => &libs.laser.items,
            _ => &libs.plasma.items,
        }
        .iter()
        .filter_map(|e| e.get("id"))
        .collect();
        let miss = list.as_array().into_iter().flatten().filter(|e| e.get("id").is_some_and(|id| !have.contains(&id))).cloned().collect();
        p.data.insert(key.into(), Value::Array(miss));
    }
    let notes = merge_lists(p, libs, own);
    if let Some(l) = c.lathe {
        own.set(lathewin::KEY, l.to_string());
    }
    mirror(p, libs);
    notes
}

/// Die Übernahme zurücknehmen: das Projekt trägt wieder alles bei sich, was seine Formen brauchen
fn keep_lists(p: &mut Project, libs: &Libs) {
    let all: Vec<Value> = p.beds.iter().flatten().cloned().chain(pin_tools(p)).collect();
    for (k, key, _) in LISTS.into_iter().filter(|l| l.0 != Kind::Laser) {
        p.data.insert(key.into(), Value::Array(libs.used_by(k, &all)));
    }
    p.set_lists_taken(false);
}

fn merge_lists(p: &mut Project, libs: &mut Libs, own: &mut Store) -> Vec<(&'static str, usize)> {
    let mut notes = vec![];
    for (k, key, note) in LISTS {
        let raw = p.data.get(key).cloned();
        let (n, moved) = libs.merge_project(k, raw.as_ref());
        remap(p, k, &moved);
        if n > 0 {
            libs.store(k, own);
            notes.push((note, n));
        }
    }
    notes
}

/// Listen der Datei auf die Einträge kürzen, die ihre Formen nennen (Projekt einfügen: oft kommt nur eines von mehreren Betten)
fn only_named(p: &mut Project) {
    let mut ids: std::collections::HashSet<String> = Default::default();
    for s in p.beds.iter().flatten() {
        let cut = s.get("cutData").and_then(|c| c.get("toolId"));
        ids.extend(crate::libdata::op_tools(s).map(String::from));
        ids.extend(["toolId", "restToolId", "vClearToolId", "laserLayerId", "plasmaCutId"].iter().filter_map(|k| s.get(*k)).chain(cut).filter_map(Value::as_str).map(String::from));
    }
    ids.extend(pin_tools(p).iter().filter_map(|t| t["toolId"].as_str().map(String::from)));
    for (_, key, _) in LISTS {
        if let Some(l) = p.data.get_mut(key).and_then(Value::as_array_mut) {
            l.retain(|e| e.get("id").and_then(Value::as_str).is_some_and(|id| ids.contains(id)));
        }
    }
}

/// Projekt, wie es in die Datei kommt: nur die benutzten Einträge, Dreh-Einstellungen nur bei einem Drehbank-Bett
pub fn for_file(p: &Project, libs: &Libs, st: &Settings) -> Map<String, Value> {
    let mut d = p.data.clone();
    // ohne Übernahme (nichts gespeichert, siehe oben): die Listen der Datei bleiben unverändert
    if p.lists_taken() {
        let all: Vec<Value> = p.beds.iter().flatten().cloned().chain(pin_tools(p)).collect();
        for (k, key, _) in LISTS {
            d.insert(key.into(), Value::Array(libs.used_by(k, &all)));
        }
        crate::laserout::for_file(&mut d);
        crate::laserview::for_file(&mut d);
    }
    match lathe_part(p, st) {
        Some(l) => drop(d.insert("lathe".into(), l)),
        None => drop(d.shift_remove("lathe")),
    }
    d
}

/// Dreh-Einstellungen, wie sie in die Datei kommen: nur bei einem Drehbank-Bett
pub fn lathe_part(p: &Project, st: &Settings) -> Option<Value> {
    any_lathe(p).then(|| js_roundtrip(latheset::clean(&st.json(lathewin::KEY).unwrap_or(Value::Null))))
}

impl App {
    /// Text der Projektdatei (project_data)
    pub(crate) fn project_text(&self) -> String {
        let st = Settings::load();
        let data = for_file(&self.project, &Libs::load(&st, &self.tx), &st);
        self.project.to_text_with(data)
    }

    /// gerade geöffnetes Projekt: fehlende Werkzeuge, Ebenen und Schnitte in die Bibliothek
    pub(crate) fn lists_open(&mut self) {
        let mut own = Store::load();
        let was = own.clone();
        let mut libs = Libs::load(&Settings::load(), &self.tx);
        let mut p = self.project.clone();
        let notes = take_lists(&mut p, &mut libs, &mut own);
        if own != was {
            if let Err(e) = own.save() {
                self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
                return;
            }
        }
        self.project = p;
        self.mirror_done();
        for (key, n) in notes {
            self.log(self.tx.tv(key, &[("n", n.to_string())]));
        }
    }

    /// das offene Projekt wartet gleich (ptabs.rs)
    pub(crate) fn lists_park(&mut self) -> Carry {
        self.lib_sync();
        let st = Settings::load();
        let d = for_file(&self.project, &Libs::load(&st, &self.tx), &st);
        Carry { lists: LISTS.iter().filter_map(|l| d.get(l.1).map(|v| (l.1, v.clone()))).collect(), lathe: d.get("lathe").cloned() }
    }
    pub(crate) fn lists_return(&mut self, c: Carry) {
        if !self.project.lists_taken() {
            return self.lists_open();
        }
        let mut own = Store::load();
        let was = own.clone();
        let mut libs = Libs::load(&Settings::load(), &self.tx);
        let notes = give_back(&mut self.project, c, &mut libs, &mut own);
        if own != was {
            if let Err(e) = own.save() {
                self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
            }
        }
        self.mirror_done();
        for (key, n) in notes {
            self.log(self.tx.tv(key, &[("n", n.to_string())]));
        }
    }

    /// Projekt einfügen (insertproj.rs): Werkzeuge, Ebenen und Schnitte der Formen von `q` in die Bibliothek, die Formen werden
    /// umgehängt. false = ließ sich nicht speichern, nichts geändert
    pub(crate) fn lists_insert(&mut self, q: &mut Project) -> bool {
        if !self.project.lists_taken() {
            // erst die Listen des offenen Projekts
            self.lists_open();
            if !self.project.lists_taken() {
                return false;
            }
        }
        self.lib_sync();
        only_named(q);
        let mut own = Store::load();
        let was = own.clone();
        let mut libs = Libs::load(&Settings::load(), &self.tx);
        let notes = merge_lists(q, &mut libs, &mut own);
        if own != was {
            if let Err(e) = own.save() {
                self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
                return false;
            }
        }
        mirror(&mut self.project, &libs);
        self.mirror_done();
        for (key, n) in notes {
            self.log(self.tx.tv(key, &[("n", n.to_string())]));
        }
        true
    }

    fn mirror_done(&mut self) {
        self.mirror = Mirror { rev: natstore::rev(), layers: self.project.data.get("laserLayers").cloned().unwrap_or(Value::Null) };
        crate::rpanel::reload();
        self.lib.forget_cache();
    }

    /// einmal je Bild: neue Ebenen aus dem Projekt in die Bibliothek, Änderungen der Bibliothek ins Projekt
    pub(crate) fn lib_sync(&mut self) {
        if self.mirror.rev == 0 {
            // leeres Projekt beim Start
            if !self.project.lists_taken() {
                self.lists_open();
            }
            self.mirror.rev = self.mirror.rev.max(1);
            return;
        }
        if !self.project.lists_taken() {
            return;
        }
        let now = self.project.data.get("laserLayers").unwrap_or(&Value::Null);
        let changed = *now != self.mirror.layers;
        if !changed && self.mirror.rev == natstore::rev() {
            return;
        }
        let mut libs = Libs::load(&Settings::load(), &self.tx);
        if changed {
            let empty = vec![];
            libs.take_layers(now.as_array().unwrap_or(&empty), self.mirror.layers.as_array().unwrap_or(&empty));
            let mut own = Store::load();
            libs.store(Kind::Laser, &mut own);
            if let Err(e) = own.save() {
                // nicht gespeichert: die Ebenen gelten weiter aus dem Projekt. Ab jetzt kommen die Listen des Projekts in die
                // Datei: Werkzeuge und Schnitte der Formen gehören dazu (im Projekt steht sonst eine leere Werkzeugliste)
                keep_lists(&mut self.project, &libs);
                self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
                return;
            }
        }
        mirror(&mut self.project, &libs);
        self.mirror_done();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gcode::Job;
    use crate::texts::Texts;

    fn st(pairs: &[(&str, &str)]) -> Settings {
        Settings::from_map(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect())
    }
    fn own() -> Store {
        Store::at(std::env::temp_dir().join(format!("cnc-projlib-{}", std::process::id())).join("never-written.json"))
    }
    fn over(mut s: Settings, o: &Store) -> Settings {
        s.overlay(o);
        s
    }
    const LIB: &str = r#"[{"id":"a","name":"A","type":"endmill","diameter":3,"feedrate":900},{"id":"b","name":"B","type":"endmill","diameter":2}]"#;
    fn project(mode: &str, lists: &str) -> Project {
        let sq = |x: i32, extra: &str| {
            format!(r#"{{"id":"s{x}","type":"polyline","points":[{{"x":{x},"y":0}},{{"x":{},"y":0}},{{"x":{},"y":60}},{{"x":{x},"y":60}}],"closed":true,"x":{x},"y":0,"w":60,"h":60,"millingMode":"outside","millingDepth":-2{extra}}}"#, x + 60, x + 60)
        };
        let shapes = [sq(0, r#","toolId":"a","laserLayerId":"L1","cutData":{"toolId":"a","feedrate":700}"#), sq(100, r#","toolId":"z","laserLayerId":"LZ""#), sq(200, "")].join(",");
        Project::parse(&format!(r#"{{"format":"cnc-craft-project","machineMode":"{mode}","shapes":[{shapes}]{lists}}}"#)).ok().unwrap()
    }
    const LISTS_IN: &str = r##","tools":[{"id":"a","name":"Other","type":"endmill","diameter":6,"feedrate":500},{"id":"z","name":"Z","type":"endmill","diameter":1.5}],
        "laserLayers":[{"id":"L1","name":"Mine","mode":"line","power":77,"speed":432},{"id":"LZ","name":"Fill","mode":"fill","power":11,"speed":2100}],"plasmaCuts":[]"##;

    #[test]
    fn opening_adds_missing_tools_and_layers_and_the_gcode_stays_the_same() {
        let tx = Texts::new("en");
        for mode in ["mill", "laser"] {
            let s = st(&[("cnc_craft_tool_library", LIB), ("cnc_craft_active_tool_id", "b")]);
            let mut p = project(mode, LISTS_IN);
            crate::toolorder::store(&mut p, &["z".into(), "a".into(), "".into()]);
            let before = Job { project: &p, settings: &s, tx: &tx, grbl: None }.make().ok().unwrap().gcode.unwrap();
            let (mut libs, mut o) = (Libs::load(&s, &tx), own());
            let notes = take_lists(&mut p, &mut libs, &mut o);
            assert_eq!(notes, [("tool.importedFromProject", 2), ("laser.importedFromProject", 2)]);
            // gleiche Kennung, andere Werte: neue Kennung, Form und Schnittwerte umgehängt
            let id = p.beds[0][0]["toolId"].as_str().unwrap().to_string();
            assert_ne!(id, "a");
            assert_eq!(p.beds[0][0]["cutData"]["toolId"], json!(id));
            assert_eq!(p.beds[0][1]["toolId"], "z");
            // die Reihenfolge von Hand zieht mit um
            assert_eq!(crate::toolorder::load(&p), ["z", id.as_str(), ""]);
            let s2 = over(s.clone(), &o);
            let after = Job { project: &p, settings: &s2, tx: &tx, grbl: None }.make().ok().unwrap().gcode.unwrap();
            assert_eq!(after, before, "{mode}");
            // noch einmal öffnen: nichts Neues
            let mut again = project(mode, LISTS_IN);
            assert!(take_lists(&mut again, &mut Libs::load(&s2, &tx), &mut own()).is_empty());
            assert_eq!(again.beds[0][0]["toolId"], json!(id));
            // Werkzeug danach in der Bibliothek geändert: es gilt (nicht mehr die Werte der Datei)
            let mut l = Libs::load(&s2, &tx);
            l.update(Kind::Tools, "z", &json!({ "feedrate": 123 }));
            l.store(Kind::Tools, &mut o);
            let g = Job { project: &p, settings: &over(s2, &o), tx: &tx, grbl: None }.make().ok().unwrap().gcode.unwrap();
            assert_eq!(g.contains("F123"), mode == "mill");
        }
    }

    /// Reiter wechseln: geänderte Werkzeuge gelten auch für das wartende Projekt, gelöschte bringt es wieder mit
    #[test]
    fn a_waiting_project_gets_its_deleted_tools_back() {
        let tx = Texts::new("en");
        let s = st(&[("cnc_craft_tool_library", LIB)]);
        let mut p = project("mill", LISTS_IN);
        let (mut libs, mut o) = (Libs::load(&s, &tx), own());
        take_lists(&mut p, &mut libs, &mut o);
        let shapes = p.beds.clone();
        let d = for_file(&p, &libs, &s);
        let carry = || Carry { lists: LISTS.iter().map(|l| (l.1, d[l.1].clone())).collect(), lathe: None };
        // nichts geändert: nichts Neues
        assert!(give_back(&mut p, carry(), &mut libs, &mut o).is_empty());
        // Vorschub geändert: kein zweites Werkzeug, der neue Wert gilt
        libs.update(Kind::Tools, "z", &json!({ "feedrate": 123 }));
        let n = libs.tools.items.len();
        assert!(give_back(&mut p, carry(), &mut libs, &mut o).is_empty());
        assert_eq!((libs.tools.items.len(), &p.beds), (n, &shapes));
        // gelöscht: es kommt mit derselben Kennung zurück
        libs.tools.items.retain(|t| t["id"] != "z");
        assert_eq!(give_back(&mut p, carry(), &mut libs, &mut o), [("tool.importedFromProject", 1)]);
        assert!(libs.tools.items.iter().any(|t| t["id"] == "z") && p.beds == shapes && p.lists_taken());
    }

    /// Neue Ebene ließ sich nicht in die Bibliothek schreiben: Die Projektdatei behält ihre Werkzeuge (vorher war die Liste leer)
    #[test]
    fn a_failed_write_keeps_the_tools_in_the_file() {
        let tx = Texts::new("en");
        let s = st(&[("cnc_craft_tool_library", LIB)]);
        let mut p = project("mill", LISTS_IN);
        let (mut libs, mut o) = (Libs::load(&s, &tx), own());
        take_lists(&mut p, &mut libs, &mut o);
        let layers = p.data["laserLayers"].clone();
        assert_eq!(p.data["tools"], json!([]));
        keep_lists(&mut p, &libs);
        let f = for_file(&p, &libs, &s);
        let has = |id: &Value| f["tools"].as_array().unwrap().iter().any(|t| &t["id"] == id);
        assert!(p.beds[0][..2].iter().all(|s| has(&s["toolId"])), "{}", f["tools"]);
        assert_eq!(f["laserLayers"], layers);
        assert!(!p.lists_taken());
    }

    /// Restmaterial-Werkzeug: steht in der Datei, zieht mit um, und der G-Code bleibt gleich
    #[test]
    fn the_tool_for_the_rest_comes_along() {
        let tx = Texts::new("en");
        let lib = r#"[{"id":"a","name":"Big","type":"endmill","diameter":6,"feedrate":800},{"id":"b","name":"Small","type":"endmill","diameter":2,"feedrate":300}]"#;
        let s = st(&[("cnc_craft_tool_library", lib)]);
        let mut p = project("mill", "");
        p.beds[0].truncate(1);
        p.beds[0][0]["millingMode"] = json!("pocket");
        p.beds[0][0]["restToolId"] = json!("b");
        take_lists(&mut p, &mut Libs::load(&s, &tx), &mut own());
        let before = Job { project: &p, settings: &s, tx: &tx, grbl: None }.make().ok().unwrap().gcode.unwrap();
        let text = p.to_text_with(for_file(&p, &Libs::load(&s, &tx), &s));
        let mut q = Project::parse(&text).ok().unwrap();
        assert_eq!(q.data["tools"].as_array().unwrap().len(), 2);
        // anderer Rechner: dort sind „a“ und „b“ ganz andere Werkzeuge
        let s = st(&[("cnc_craft_tool_library", LIB)]);
        let plain = Job { project: &q, settings: &s, tx: &tx, grbl: None }.make().ok().unwrap().gcode.unwrap();
        let mut o = own();
        take_lists(&mut q, &mut Libs::load(&s, &tx), &mut o);
        let s = over(s, &o);
        let after = Job { project: &q, settings: &s, tx: &tx, grbl: None }.make().ok().unwrap().gcode.unwrap();
        let small = Libs::load(&s, &tx).tools.get(q.beds[0][0]["restToolId"].as_str().unwrap()).unwrap()["name"].clone();
        assert!(small == "Small" && before.contains("Small"));
        assert_eq!((&after, &plain), (&before, &before));
    }

    /// Die neue Kennung des einen Werkzeugs ist die alte des anderen: jede Form behält ihr Werkzeug
    #[test]
    fn ids_change_all_at_once() {
        let mut p = project("mill", "");
        p.beds[0][1]["toolId"] = json!("b");
        p.beds[0][1]["restToolId"] = json!("a");
        crate::toolorder::store(&mut p, &["b".into(), "a".into()]);
        remap(&mut p, Kind::Tools, &[("a".into(), "b".into()), ("b".into(), "n".into())]);
        assert_eq!((&p.beds[0][0]["toolId"], &p.beds[0][1]["toolId"], &p.beds[0][1]["restToolId"]), (&json!("b"), &json!("n"), &json!("b")));
        assert_eq!(p.beds[0][0]["cutData"]["toolId"], "b");
        assert_eq!(crate::toolorder::load(&p), ["n", "b"]);
    }

    /// Projekt einfügen: nur, was die Formen nennen; die Dreh-Einstellungen bleiben
    #[test]
    fn inserting_takes_only_named_tools() {
        let tx = Texts::new("en");
        let mut p = project("lathe", &format!(r#"{LISTS_IN},"lathe":{{"job":{{"stockD":33}}}}"#));
        p.beds[0].remove(0);
        only_named(&mut p);
        let (mut libs, mut o) = (Libs::load(&st(&[("cnc_craft_tool_library", LIB)]), &tx), own());
        assert_eq!(merge_lists(&mut p, &mut libs, &mut o), [("tool.importedFromProject", 1), ("laser.importedFromProject", 1)]);
        assert!(libs.tools.get("z").is_some() && o.get(lathewin::KEY).is_none());
    }

    #[test]
    fn the_file_carries_only_what_the_shapes_use() {
        let tx = Texts::new("en");
        let s = st(&[("cnc_craft_tool_library", LIB), ("cnc_craft_active_tool_id", "b")]);
        let mut p = project("laser", LISTS_IN);
        let (mut libs, mut o) = (Libs::load(&s, &tx), own());
        take_lists(&mut p, &mut libs, &mut o);
        let s = over(s, &o);
        let text = p.to_text_with(for_file(&p, &Libs::load(&s, &tx), &s));
        let d: Value = serde_json::from_str(&text).unwrap();
        let names = |k: &str| d[k].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        // „A“ benutzt keine Form; „B“ ist das Standard-Werkzeug der dritten
        assert_eq!(names("tools"), ["B", "Other", "Z"]);
        assert!(names("laserLayers").contains(&"Mine".to_string()) && names("laserLayers").contains(&"Fill".to_string()));
        assert_eq!(names("laserLayers").len(), 3);
        assert_eq!(d["plasmaCuts"].as_array().unwrap().len(), 1);
        assert!(!text.contains("__native") && d.get("lathe").is_none());
        // ohne Übernahme bleiben die Listen der Datei stehen
        let raw = project("mill", LISTS_IN);
        assert_eq!(for_file(&raw, &Libs::load(&s, &tx), &s)["tools"], raw.data["tools"]);
    }

    #[test]
    fn lathe_settings_travel_with_a_lathe_bed() {
        let tx = Texts::new("en");
        let mut p = project("lathe", r#","lathe":{"job":{"stockD":33}}"#);
        let mut o = own();
        take_lists(&mut p, &mut Libs::load(&st(&[]), &tx), &mut o);
        let s = over(st(&[]), &o);
        assert_eq!(s.json(lathewin::KEY).unwrap()["job"]["stockD"], 33);
        assert_eq!(for_file(&p, &Libs::load(&s, &tx), &s)["lathe"]["job"]["stockD"], 33);
        // Fräs-Projekt: Dreh-Einstellungen bleiben, wie sie sind
        let mut o = own();
        take_lists(&mut project("mill", r#","lathe":{"job":{"stockD":44}}"#), &mut Libs::load(&st(&[]), &tx), &mut o);
        assert_eq!(o.get(lathewin::KEY), None);
    }

    #[test]
    fn layers_made_in_the_project_go_to_the_library() {
        let tx = Texts::new("en");
        let mut libs = Libs::load(&st(&[]), &tx);
        let last = libs.laser.items.clone();
        let mut p = Project::empty();
        mirror(&mut p, &libs);
        let mut seed = 5;
        let Value::Object(d) = json!({ "mode": "line", "power": 12, "speed": 900 }) else { unreachable!() };
        let id = p.ensure_layer("Card text", &d, &mut seed);
        libs.add(Kind::Laser, &json!({ "name": "Meanwhile" }));
        libs.take_layers(p.data["laserLayers"].as_array().unwrap(), &last);
        assert_eq!(libs.laser.get(&id).unwrap()["power"], 12);
        assert_eq!(libs.laser.items.len(), last.len() + 2);
        assert_eq!(libs.laser.items[..last.len()], last[..]);
        // eine kürzere Liste aus dem Projekt löscht nichts in der Bibliothek
        let n = libs.laser.items.len();
        libs.take_layers(&[], &last);
        assert_eq!(libs.laser.items.len(), n);
    }

    /// Tools of further operations and of the dowel holes travel with the file like the tool of the shape itself
    #[test]
    fn tools_of_further_operations_are_taken_along() {
        let tx = Texts::new("en");
        let s = st(&[("cnc_craft_tool_library", LIB)]);
        let mut p = project("mill", LISTS_IN);
        p.beds[0][2]["ops"] = json!([{ "mode": "inside", "toolId": "a" }]);
        p.set_bed_field(0, "twoSided", Some(json!({ "on": true, "pinToolId": "z" })));
        let (mut libs, mut o) = (Libs::load(&s, &tx), own());
        take_lists(&mut p, &mut libs, &mut o);
        let new = p.beds[0][0]["toolId"].clone();
        assert_ne!(new, "a");
        assert_eq!(p.beds[0][2]["ops"][0]["toolId"], new, "the further operation follows the new id");
        // only these two places use the tools: both are written into the file
        for k in 0..2 {
            p.beds[0][k].as_object_mut().unwrap().shift_remove("toolId");
            p.beds[0][k].as_object_mut().unwrap().shift_remove("cutData");
        }
        let d = for_file(&p, &libs, &over(s, &o));
        let ids: Vec<&str> = d["tools"].as_array().unwrap().iter().filter_map(|t| t["id"].as_str()).collect();
        assert!(ids.contains(&new.as_str().unwrap()), "{ids:?}");
        if p.bed_entry(0).is_some() {
            assert!(ids.contains(&"z"), "{ids:?}");
        }
    }

    /// Projekt aus einem Programm in einer anderen Sprache: die mitgelieferten Ebenen und Schnitte sind schon da
    #[test]
    fn a_project_in_another_language_adds_no_doubles() {
        let (de, en) = (Texts::new("de"), Texts::new("en"));
        let empty = st(&[]);
        let there = Libs::load(&empty, &de);
        let lists = format!(r#","tools":{},"laserLayers":{},"plasmaCuts":{}"#, json!(there.tools.items), json!(there.laser.items), json!(there.plasma.items));
        let mut p = project("laser", &lists);
        let (mut libs, mut o) = (Libs::load(&empty, &en), own());
        let n = libs.laser.items.len();
        assert_eq!(take_lists(&mut p, &mut libs, &mut o), []);
        assert_eq!(libs.laser.items.len(), n);
        assert!(p.data["laserLayers"].as_array().unwrap().iter().any(|l| l["name"] == "Cut"));
        // „Rückgängig“ holt die Ebenen von vor dem Sprachwechsel zurück: auch dann heißen sie richtig und bleiben drei
        libs.take_layers(&there.laser.items, &libs.laser.items.clone());
        let names: Vec<&str> = libs.laser.items.iter().filter_map(|l| l["name"].as_str()).collect();
        assert_eq!(names, ["Engrave (fill)", "Score lines", "Cut"]);
    }
}
