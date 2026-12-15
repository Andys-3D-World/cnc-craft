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

/// Formen umhängen: alte → neue Kennung, in der Reihenfolge der Einträge (wie die App)
fn remap(p: &mut Project, k: Kind, moved: &[(String, String)]) {
    for (old, new) in moved {
        for s in p.beds.iter_mut().flatten() {
            let set = |slot: Option<&mut Value>| {
                if let Some(v) = slot.filter(|v| v.as_str() == Some(old)) {
                    *v = json!(new);
                }
            };
            match k {
                Kind::Tools => {
                    set(s.get_mut("toolId"));
                    // Schnittwerte der Form (millProfiles.ts)
                    set(s.get_mut("cutData").filter(|c| c.is_object()).and_then(|c| c.get_mut("toolId")));
                }
                Kind::Laser => set(s.get_mut("laserLayerId")),
                Kind::Plasma => set(s.get_mut("plasmaCutId")),
                Kind::Lathe => {}
            }
        }
        // Reihenfolge der Werkzeuge von Hand (toolorder.rs) zieht mit um
        for i in (0..p.beds.len()).filter(|_| k == Kind::Tools) {
            let Some(mut ids) = p.bed_entry(i).and_then(|b| b.get(crate::toolorder::KEY)).cloned() else { continue };
            for v in ids.as_array_mut().into_iter().flatten().filter(|v| v.as_str() == Some(old)) {
                *v = json!(new);
            }
            p.set_bed_field(i, crate::toolorder::KEY, Some(ids));
        }
    }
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
    // Dreh-Einstellungen nur, wenn ein Bett eine Drehbank ist (oder die Datei)
    if any_lathe(p) || p.file_mode() == "lathe" {
        if let Some(l) = p.data.get("lathe").filter(|l| l.is_object()) {
            own.set(lathewin::KEY, js_roundtrip(latheset::clean(l)).to_string());
        }
    }
    mirror(p, libs);
    notes
}

/// Projekt, wie es in die Datei kommt: nur die benutzten Einträge, Dreh-Einstellungen nur bei einem Drehbank-Bett
pub fn for_file(p: &Project, libs: &Libs, st: &Settings) -> Map<String, Value> {
    let mut d = p.data.clone();
    // ohne Übernahme (nichts gespeichert, siehe oben): die Listen der Datei bleiben unverändert
    if p.lists_taken() {
        let all: Vec<Value> = p.beds.iter().flatten().cloned().collect();
        for (k, key, _) in LISTS {
            d.insert(key.into(), Value::Array(libs.used_by(k, &all)));
        }
    }
    if any_lathe(p) {
        let raw = st.json(lathewin::KEY).unwrap_or(Value::Null);
        d.insert("lathe".into(), js_roundtrip(latheset::clean(&raw)));
    } else {
        d.shift_remove("lathe");
    }
    d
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
                // nicht gespeichert: die Ebenen gelten weiter aus dem Projekt
                self.project.set_lists_taken(false);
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
}
