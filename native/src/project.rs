//! PROJEKTDATEI (.cncc) – dasselbe Format wie die App (project_data / load_project_text in src-ui/impmgr.rs):
//! `format: "cnc-craft-project"`, `bed {w, h}` in mm, `shapes` in Welt-Pixeln (mm × 2, Y nach oben), bei mehreren
//! Betten `beds[i] {name, done, n, mode}` (n Formen je Bett hintereinander) und `activeBed`. Gezeigt und bearbeitet wird das
//! aktive Bett; Formen der Rückseite (`side: "back"`) bleiben, wo sie sind. Beim Speichern bleibt alles, was das
//! Probestück nicht kennt, unverändert in der Datei.
use crate::shapes::{shape_bounds, shape_to_paths};
use serde_json::{json, Map, Value};

pub const MM_TO_PX: f64 = 2.0;
/// Maschinen-Arten (Reihenfolge der Umschalter oben rechts)
pub const MODES: [&str; 5] = ["mill", "laser", "plasma", "lathe", "plotter"];

/// Die Formen aller Betten mit einer Kennung ihres Inhalts: jeder schreibende Zugriff vergibt eine neue, noch nie
/// benutzte. Gleiche Kennung = gleiche Formen; so weiß, wer bei jedem Bild fragt, dass nichts neu zu rechnen ist.
#[derive(Clone)]
pub struct Beds {
    list: Vec<Vec<Value>>,
    rev: u64,
}
fn new_rev() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
impl Beds {
    pub fn rev(&self) -> u64 {
        self.rev
    }
}
impl From<Vec<Vec<Value>>> for Beds {
    fn from(list: Vec<Vec<Value>>) -> Self {
        Beds { list, rev: new_rev() }
    }
}
impl From<Beds> for Vec<Vec<Value>> {
    fn from(b: Beds) -> Self {
        b.list
    }
}
impl std::ops::Deref for Beds {
    type Target = Vec<Vec<Value>>;
    fn deref(&self) -> &Self::Target {
        &self.list
    }
}
impl std::ops::DerefMut for Beds {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.rev = new_rev();
        &mut self.list
    }
}
/// Vergleich nach den Formen, nicht nach der Kennung
impl PartialEq for Beds {
    fn eq(&self, o: &Beds) -> bool {
        self.list == o.list
    }
}
impl PartialEq<Vec<Vec<Value>>> for Beds {
    fn eq(&self, o: &Vec<Vec<Value>>) -> bool {
        self.list == *o
    }
}
impl std::fmt::Debug for Beds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.list.fmt(f)
    }
}
impl<'a> IntoIterator for &'a Beds {
    type Item = &'a Vec<Value>;
    type IntoIter = std::slice::Iter<'a, Vec<Value>>;
    fn into_iter(self) -> Self::IntoIter {
        self.list.iter()
    }
}
impl<'a> IntoIterator for &'a mut Beds {
    type Item = &'a mut Vec<Value>;
    type IntoIter = std::slice::IterMut<'a, Vec<Value>>;
    fn into_iter(self) -> Self::IntoIter {
        self.rev = new_rev();
        self.list.iter_mut()
    }
}

#[derive(Clone)]
pub struct Project {
    /// Bett in mm
    pub bed: [f64; 2],
    /// die ganze Datei (shapes, beds und activeBed werden beim Speichern neu geschrieben)
    pub data: Map<String, Value>,
    /// Formen je Bett
    pub beds: Beds,
    pub active: usize,
    /// die Datei hatte eine passende Bett-Liste: beim Speichern Anzahl und aktives Bett zurückschreiben
    split: bool,
    /// das aktive Fräs-Bett zeigt Schritt 2 „Lasern“ (laserstep.rs) – nur im Speicher, nie in der Datei
    step2: bool,
}

/// Ein Linienstück in Welt-Pixeln mit Farbe (RGBA)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub rgba: [u8; 4],
}

pub enum LoadError {
    Broken,
    Invalid,
}

/// Was die Reiter über den Betten zeigen
pub struct BedInfo {
    /// eigener Name (leer = „Bett {n}“)
    pub name: String,
    pub n: usize,
    pub mode: String,
    pub done: bool,
}

impl Project {
    pub fn empty() -> Self {
        let mut data = Map::new();
        data.insert("format".into(), "cnc-craft-project".into());
        data.insert("version".into(), 1.into());
        data.insert("bed".into(), json!({ "w": 300, "h": 300 }));
        data.insert("shapes".into(), json!([]));
        Project { bed: [300.0, 300.0], data, beds: vec![Vec::new()].into(), active: 0, split: false, step2: false }
    }

    pub fn parse(text: &str) -> Result<Self, LoadError> {
        let v: Value = serde_json::from_str(text).map_err(|_| LoadError::Broken)?;
        let Value::Object(data) = v else { return Err(LoadError::Invalid) };
        if data.get("format").and_then(|f| f.as_str()) != Some("cnc-craft-project") || !data.get("shapes").is_some_and(|s| s.is_array()) {
            return Err(LoadError::Invalid);
        }
        let dim = |k: &str| data.get("bed").and_then(|b| b.get(k)).and_then(|v| v.as_f64()).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(300.0);
        let bed = [dim("w"), dim("h")];
        let all = data["shapes"].as_array().cloned().unwrap_or_default();
        let (beds, active, split) = split_beds(&data, all);
        let mut data = data;
        data.shift_remove(LISTS_TAKEN);
        data.shift_remove(RECOVERY_PATH);
        // geöffnet wird immer mit Blick auf die Vorderseite (load_beds)
        if let Some(Value::Array(list)) = data.get_mut("beds") {
            for b in list.iter_mut().filter_map(Value::as_object_mut) {
                b.shift_remove(BACK_SHOWN);
            }
        }
        let mut p = Project { bed, data, beds: beds.into(), active, split, step2: false };
        crate::drawlayers::restamp(&mut p);
        Ok(p)
    }

    /// die Formen des aktiven Betts
    pub fn shapes(&self) -> &[Value] {
        &self.beds[self.active]
    }

    pub fn shapes_mut(&mut self) -> &mut Vec<Value> {
        &mut self.beds[self.active]
    }

    pub fn set_active(&mut self, i: usize) {
        if i < self.beds.len() {
            // ein anderes Bett zeigt immer zuerst seinen ersten Schritt
            self.step2 &= i == self.active;
            self.active = i;
        }
    }

    /// Maschinen-Art der Datei (machineMode, sonst Fräse)
    pub fn file_mode(&self) -> &str {
        self.data.get("machineMode").and_then(|m| m.as_str()).filter(|m| MODES.contains(m)).unwrap_or("mill")
    }

    /// Als was ein Bett gerade arbeitet: seine Maschinen-Art; ein Fräs-Bett in Schritt 2 (laser_step) arbeitet wie ein Laser
    pub fn bed_mode(&self, i: usize) -> &str {
        if i == self.active && self.laser_step() { "laser" } else { self.machine_mode(i) }
    }

    /// Zeigt das aktive Fräs-Bett Schritt 2 „Lasern“?
    pub fn laser_step(&self) -> bool {
        self.step2 && self.machine_mode(self.active) == "mill"
    }

    /// Schritt zeigen (false = 1 Fräsen, true = 2 Lasern); nur an einem Fräs-Bett. true = es hat sich etwas geändert
    pub fn set_laser_step(&mut self, on: bool) -> bool {
        let was = self.laser_step();
        self.step2 = on && self.machine_mode(self.active) == "mill";
        self.laser_step() != was
    }

    /// Maschinen-Art eines Betts (eigene, sonst die der Datei) – unabhängig vom gezeigten Schritt: Maschine, Platte, Datei
    pub fn machine_mode(&self, i: usize) -> &str {
        self.bed_entry(i).and_then(|b| b.get("mode")).and_then(|m| m.as_str()).filter(|m| MODES.contains(m)).unwrap_or_else(|| self.file_mode())
    }

    pub fn bed_entry(&self, i: usize) -> Option<&Value> {
        if !self.split {
            return None;
        }
        self.data.get("beds")?.as_array()?.get(i)
    }

    /// Name eines Bettes (höchstens 40 Zeichen, leer = keiner) – ohne die Teile aller Betten zu zählen wie infos()
    pub fn bed_name(&self, i: usize) -> String {
        self.bed_entry(i).and_then(|b| b.get("name")).and_then(|v| v.as_str()).unwrap_or("").chars().take(40).collect()
    }

    pub fn infos(&self) -> Vec<BedInfo> {
        let facts = crate::facts::of(self);
        (0..self.beds.len())
            .map(|i| {
                let e = self.bed_entry(i);
                let name = e.and_then(|b| b.get("name")).and_then(|v| v.as_str()).unwrap_or("").chars().take(40).collect();
                let n = facts.front[i];
                let done = e.and_then(|b| b.get("done")).and_then(|v| v.as_bool()) == Some(true);
                BedInfo { name, n, mode: self.machine_mode(i).to_string(), done }
            })
            .collect()
    }

    /// Bett-Liste in der Datei anlegen, falls es bisher nur ein Bett gab (wie sheet() in src-ui/bedst.rs)
    fn ensure_bed_list(&mut self) {
        if self.split {
            return;
        }
        let list = self.bed_entries();
        self.data.insert("beds".into(), Value::Array(list));
        self.split = true;
    }

    fn bed_entry_mut(&mut self, i: usize) -> Option<&mut Map<String, Value>> {
        self.ensure_bed_list();
        self.data.get_mut("beds")?.as_array_mut()?.get_mut(i)?.as_object_mut()
    }

    /// neues leeres Bett mit der Art des aktiven (add_bed in src-ui/bedst.rs); gibt seine Nummer
    pub fn add_bed(&mut self) -> usize {
        let mode = self.machine_mode(self.active).to_string();
        self.ensure_bed_list();
        self.beds.push(Vec::new());
        if let Some(Value::Array(list)) = self.data.get_mut("beds") {
            list.push(json!({"name": "", "done": false, "n": 0, "mode": mode}));
        }
        self.beds.len() - 1
    }

    /// Betten einer Kopie übernehmen, an der nebenher gerechnet wurde (nestwin.rs): Formen, Bett-Liste und ob es eine gibt –
    /// ohne sie stünden die Betten falsch in der Datei. Gibt die Formen von vorher
    pub fn take_beds(&mut self, from: Project) -> Beds {
        match from.data.get("beds") {
            Some(b) => drop(self.data.insert("beds".into(), b.clone())),
            None => drop(self.data.shift_remove("beds")),
        }
        self.split = from.split;
        std::mem::replace(&mut self.beds, from.beds)
    }

    /// letztes Bett wegnehmen und seinen Eintrag der Bett-Liste (Name, Maschinen-Art) hergeben: Rückgängig (edit.rs)
    pub fn take_last_bed(&mut self) -> Value {
        let i = self.beds.len() - 1;
        let e = self.bed_entry(i).cloned().unwrap_or_default();
        self.remove_bed(i);
        e
    }
    /// so ein Bett wieder hinten anlegen, leer
    pub fn put_bed(&mut self, entry: Value) {
        let i = self.add_bed();
        if let Some(e) = self.data.get_mut("beds").and_then(|b| b.get_mut(i)).filter(|_| entry.is_object()) {
            *e = entry;
        }
    }

    /// ein Bett an seine alte Stelle zurück (Gegenstück zu `remove_bed`); das aktive bleibt dasselbe Bett
    pub fn insert_bed(&mut self, i: usize, entry: Value, shapes: Vec<Value>) {
        self.ensure_bed_list();
        let i = i.min(self.beds.len());
        self.beds.insert(i, shapes);
        if let Some(Value::Array(list)) = self.data.get_mut("beds") {
            list.insert(i.min(list.len()), entry);
        }
        self.active += usize::from(i <= self.active);
    }

    /// Einträge der Bett-Liste (ohne Liste: so, wie sie angelegt würde)
    pub fn bed_entries(&self) -> Vec<Value> {
        match self.data.get("beds").and_then(Value::as_array).filter(|_| self.split) {
            Some(l) => l.clone(),
            None => {
                let mode = self.file_mode();
                (0..self.beds.len()).map(|_| json!({"name": "", "done": false, "n": 0, "mode": mode})).collect()
            }
        }
    }

    /// Feld eines Bettes in der Bett-Liste setzen (None = entfernen); legt die Liste an, falls es sie noch nicht gibt
    pub fn set_bed_field(&mut self, i: usize, key: &str, v: Option<Value>) {
        if let Some(o) = self.bed_entry_mut(i) {
            match v {
                Some(v) => {
                    o.insert(key.into(), v);
                }
                None => {
                    o.shift_remove(key);
                }
            }
        }
    }

    /// Bett samt Formen entfernen (nicht das letzte); das aktive bleibt dasselbe Bett
    pub fn remove_bed(&mut self, i: usize) {
        if i >= self.beds.len() || self.beds.len() < 2 {
            return;
        }
        self.ensure_bed_list();
        self.beds.remove(i);
        if self.data.contains_key(crate::guides::KEY) {
            let mut g = self.data.shift_remove(crate::guides::KEY);
            crate::guides::bed_gone(&mut g, i);
            if let Some(g) = g {
                self.data.insert(crate::guides::KEY.into(), g);
            }
        }
        if let Some(Value::Array(list)) = self.data.get_mut("beds") {
            if i < list.len() {
                list.remove(i);
            }
        }
        self.step2 &= i != self.active;
        if i < self.active || self.active >= self.beds.len() {
            self.active = self.active.saturating_sub(1);
        }
    }

    /// Haken „Fertig“ am aktiven Bett umschalten
    pub fn toggle_done(&mut self) {
        let i = self.active;
        if let Some(o) = self.bed_entry_mut(i) {
            let on = o.get("done").and_then(|v| v.as_bool()) == Some(true);
            o.insert("done".into(), (!on).into());
        }
    }

    /// Formen (nach Nummer im aktiven Bett) auf ein anderes Bett legen; das Ziel ist danach nicht mehr „fertig“
    /// (move_to_bed in src-ui/bedst.rs). Gibt die Zahl der verschobenen Formen.
    pub fn move_to_bed(&mut self, idx: &[usize], target: usize) -> usize {
        if target == self.active || target >= self.beds.len() || idx.is_empty() {
            return 0;
        }
        let mut take: Vec<usize> = idx.iter().copied().filter(|&i| i < self.beds[self.active].len()).collect();
        take.sort_unstable();
        take.dedup();
        let mut moved = Vec::new();
        for &i in take.iter().rev() {
            moved.push(self.beds[self.active].remove(i));
        }
        moved.reverse();
        let n = moved.len();
        // Zweiseitig: die Teile bleiben auf ihrer Seite. Zeigt das Ziel die andere Seite, kommen sie in seine verdeckte Liste
        let two_on = self.bed_entry(target).and_then(|b| b.get("twoSided")).and_then(|t| t.get("on")) == Some(&Value::Bool(true));
        if two_on && self.back_shown(target) != self.back_shown(self.active) {
            flip_sides(&mut moved);
        }
        self.beds[target].extend(moved);
        if let Some(o) = self.bed_entry_mut(target) {
            o.insert("done".into(), false.into());
        }
        n
    }

    /// stärkste Linien-Ebene der Datei (cut_layer in src-ui/gglue.rs: Modus „line“, höchste Leistung zuerst)
    pub fn cut_layer(&self) -> Option<String> {
        let layers = self.data.get("laserLayers")?.as_array()?;
        let mut best: Option<(&Value, f64)> = None;
        for l in layers.iter().filter(|l| l.get("mode").and_then(|m| m.as_str()) == Some("line")) {
            let p = l.get("power").and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
            // gleiche Leistung: die frühere bleibt (Array.sort ist stabil)
            if best.is_none_or(|(_, b)| p > b) {
                best = Some((l, p));
            }
        }
        best.and_then(|(l, _)| l.get("id")).and_then(|v| v.as_str()).map(String::from)
    }

    /// Laser-Ebene mit diesem Namen in der Datei holen und auf die Werte setzen, sonst anlegen (ensure_layer in
    /// src-ui/mtinsert.rs mit updateLayer/addLayer aus src/laserLayers.ts). Gibt die Kennung. Neue Ebenen bekommen die erste
    /// freie Farbe und eine Kennung „L“ + 6 Zeichen; ohne Zeitstempel/Gerät (das Probestück gleicht nicht ab).
    pub fn ensure_layer(&mut self, name: &str, data: &Map<String, Value>, seed: &mut u64) -> String {
        if !self.data.get("laserLayers").is_some_and(Value::is_array) {
            self.data.insert("laserLayers".into(), Value::Array(Vec::new()));
        }
        let Some(Value::Array(list)) = self.data.get_mut("laserLayers") else { unreachable!() };
        ensure_layer_in(list, name, data, seed)
    }
}

/// Farben neuer Ebenen (LAYER_COLORS in src/laserLayers.ts)
pub const LAYER_COLORS: [&str; 12] = ["#ff4040", "#3d8bff", "#2ecc71", "#ffb020", "#c06bff", "#00d0e0", "#ff6ec7", "#a0d911", "#ff8a3d", "#8a8fff", "#e0e0e0", "#b08960"];

/// ensureLayer auf einer Ebenen-Liste: gleicher Name -> `{...alt, ...data, id}` geprüft (updateLayer), sonst
/// `{name, ...data, color, id}` geprüft anhängen (addLayer)
pub fn ensure_layer_in(list: &mut Vec<Value>, name: &str, data: &Map<String, Value>, seed: &mut u64) -> String {
    let sanitize = |m: Map<String, Value>| crate::layercuts::laser_sanitize(&Value::Object(m));
    if let Some(i) = list.iter().position(|l| l.get("name").and_then(Value::as_str) == Some(name)) {
        let id = list[i].get("id").cloned().unwrap_or(Value::Null);
        let mut m = list[i].as_object().cloned().unwrap_or_default();
        for (k, v) in data {
            m.insert(k.clone(), v.clone());
        }
        m.insert("id".into(), id);
        list[i] = sanitize(m);
        return list[i].get("id").and_then(Value::as_str).unwrap_or("").to_string();
    }
    let used = |c: &str| list.iter().any(|l| l.get("color").and_then(Value::as_str) == Some(c));
    let color = data
        .get("color")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
        .map(String::from)
        .or_else(|| LAYER_COLORS.iter().find(|c| !used(c)).map(|c| c.to_string()))
        .unwrap_or_else(|| LAYER_COLORS[list.len() % LAYER_COLORS.len()].to_string());
    let id = loop {
        let id = format!("L{}", &crate::edit::new_id(seed)[..6]);
        if !list.iter().any(|l| l.get("id").and_then(Value::as_str) == Some(id.as_str())) {
            break id;
        }
    };
    let mut m = Map::new();
    m.insert("name".into(), name.into());
    for (k, v) in data {
        m.insert(k.clone(), v.clone());
    }
    m.insert("color".into(), color.into());
    m.insert("id".into(), id.clone().into());
    list.push(sanitize(m));
    id
}

impl Project {
    /// Text zum Speichern mit den Feldern, wie sie im Speicher stehen
    #[cfg(test)]
    pub fn to_text(&self) -> String {
        self.to_text_with(self.data.clone())
    }

    /// wie `to_text`, mit anderen Feldern neben den Formen und Betten (projlib.rs)
    pub fn to_text_with(&self, mut d: Map<String, Value>) -> String {
        d.shift_remove(LISTS_TAKEN);
        // Zweiseitig: ein Bett, das gerade die Rückseite zeigt, wird wie in der App gespeichert (Rückseite = side "back")
        let all: Vec<Value> = (0..self.beds.len()).flat_map(|i| self.file_order(i)).collect();
        d.insert("shapes".into(), Value::Array(all));
        if let Some(Value::Array(list)) = d.get_mut("beds") {
            for b in list.iter_mut().filter_map(Value::as_object_mut) {
                b.shift_remove(BACK_SHOWN);
            }
        }
        if self.split {
            if let Some(Value::Array(list)) = d.get_mut("beds") {
                for (i, b) in list.iter_mut().enumerate() {
                    if let (Some(o), Some(shapes)) = (b.as_object_mut(), self.beds.get(i)) {
                        o.insert("n".into(), shapes.len().into());
                    }
                }
            }
            d.insert("activeBed".into(), self.active.into());
        }
        d.insert("saved".into(), Value::String(now_iso()));
        serde_json::to_string(&Value::Object(d)).unwrap_or_default()
    }

    /// Linienstücke aller gezeigten Formen; zweiter Wert = Formen ohne Linien (Bilder, Text …), als Rahmen gezeigt
    pub fn segments(&self, look: &crate::linelook::LineLook) -> (Vec<Seg>, usize) {
        to_segments(self.shapes(), look, &crate::drawlayers::Paint::of(self))
    }
}

/// Merker (nur im Speicher, nie in der Datei): Werkzeuge, Ebenen und Schnitte der Datei stehen schon in der Bibliothek,
/// `laserLayers`/`plasmaCuts` sind deren Spiegel (projlib.rs) und werden beim Rechnen nicht noch einmal übernommen
const LISTS_TAKEN: &str = "__nativeListsTaken";
/// Pfad des Projekts in der automatischen Sicherung (recoveryPath in src-ui/impmgr.rs) – gehört nicht ins Projekt
pub const RECOVERY_PATH: &str = "recoveryPath";

impl Project {
    pub fn lists_taken(&self) -> bool {
        self.data.get(LISTS_TAKEN) == Some(&Value::Bool(true))
    }
    pub fn set_lists_taken(&mut self, on: bool) {
        if on {
            self.data.insert(LISTS_TAKEN.into(), true.into());
        } else {
            self.data.shift_remove(LISTS_TAKEN);
        }
    }
    /// Liste der Datei (tools, laserLayers, plasmaCuts), die beim Rechnen noch übernommen werden muss
    pub fn file_list(&self, key: &str) -> Option<&Value> {
        if self.lists_taken() {
            return None;
        }
        self.data.get(key)
    }
}

/// Merker am Bett (nur im Speicher, nie in der Datei): das Bett zeigt gerade die Rückseite (bed.back in src-ui/bedst.rs)
const BACK_SHOWN: &str = "__nativeBackShown";

impl Project {
    /// Zeigt das Bett gerade die Rückseite? (view_side in src-ui/bedst.rs; nur mit eingeschaltetem Zweiseitig-Fräsen)
    pub fn back_shown(&self, i: usize) -> bool {
        self.bed_entry(i).and_then(|b| b.get(BACK_SHOWN)) == Some(&Value::Bool(true))
    }

    /// Merker setzen, ohne die Formen anzufassen (Rückgängig: der Schritt bringt seine Formen mit)
    pub fn set_back_flag(&mut self, i: usize, back: bool) {
        if back != self.back_shown(i) {
            self.set_bed_field(i, BACK_SHOWN, back.then_some(Value::Bool(true)));
        }
    }

    /// Seite des aktiven Bettes zeigen (show_side): gezeigte und verdeckte Formen tauschen. Im Speicher trägt immer die
    /// verdeckte Seite `side: "back"` – so arbeiten Zeichnen, Auswahl und G-Code stets mit der gezeigten Seite.
    pub fn show_side(&mut self, back: bool) -> bool {
        let i = self.active;
        if back == self.back_shown(i) {
            return false;
        }
        flip_sides(&mut self.beds[i]);
        self.set_back_flag(i, back);
        true
    }

    /// Formen eines Bettes in der Reihenfolge und Kennzeichnung der Datei (Rückseite = side "back")
    pub fn file_order(&self, i: usize) -> Vec<Value> {
        let mut l = self.beds[i].clone();
        if self.back_shown(i) {
            flip_sides(&mut l);
        }
        l
    }
}

/// Gezeigte und verdeckte Seite tauschen: wer `side: "back"` trägt, verliert es, alle anderen bekommen es
pub fn flip_sides(list: &mut [Value]) {
    for s in list.iter_mut() {
        if let Some(o) = s.as_object_mut() {
            if o.get("side").and_then(Value::as_str) == Some("back") {
                o.shift_remove("side");
            } else {
                o.insert("side".into(), "back".into());
            }
        }
    }
}

/// Liegt die Form auf der verdeckten Seite? (ohne Rückseiten-Ansicht: auf der Rückseite)
pub fn on_back(s: &Value) -> bool {
    s.get("side").and_then(|v| v.as_str()) == Some("back")
}

/// Wird die Form gerade nicht gezeigt? Verdeckte Seite oder ausgeblendete Zeichen-Ebene (drawlayers.rs)
pub fn not_shown(s: &Value) -> bool {
    on_back(s) || crate::drawlayers::hidden(s)
}

/// Formen auf die Betten verteilen (wie load_beds in src-ui/bedst.rs: passt die Liste nicht, ist alles ein Bett)
fn split_beds(data: &Map<String, Value>, all: Vec<Value>) -> (Vec<Vec<Value>>, usize, bool) {
    let n = all.len();
    let counts: Option<Vec<usize>> = data
        .get("beds")
        .and_then(|b| b.as_array())
        .filter(|b| !b.is_empty())
        .and_then(|beds| beds.iter().map(|b| b.get("n").and_then(|v| v.as_u64()).map(|v| v as usize)).collect());
    let Some(counts) = counts.filter(|c| c.iter().sum::<usize>() == n) else { return (vec![all], 0, false) };
    let active = data.get("activeBed").and_then(|v| v.as_u64()).map(|v| v as usize).filter(|&a| a < counts.len()).unwrap_or(0);
    let mut it = all.into_iter();
    let beds = counts.iter().map(|&k| it.by_ref().take(k).collect()).collect();
    (beds, active, true)
}

/// Farbe je Fräs-Modus (mode_color in src-ui/lib.rs, dunkle Ansicht)
pub fn mode_color(mode: &str) -> [u8; 4] {
    let hex = match mode {
        "inside" => 0xffc107,
        "outside" => 0x1e90ff,
        "on-line" => 0x00ffcc,
        "pocket" => 0xff4d4d,
        "vcarve" => 0xe05cff,
        "vplug" => 0xff9f1c,
        "drill" => 0x7cfc00,
        "face" => 0xc8a165,
        "tslot" => 0xff7ab8,
        _ => 0x6d4aff,
    };
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255]
}

/// Linienstücke einer Form (Punkte der Pfade; ohne Pfade: grauer Rahmen)
pub fn shape_segments(s: &Value, rgba: [u8; 4], out: &mut Vec<Seg>) -> bool {
    // Bild: feiner Rahmen um die vier Ecken (das Bild selbst zeichnet view2d.rs darunter)
    if s.get("type").and_then(|t| t.as_str()) == Some("image") {
        if let Some(c) = crate::imgview::corners(s) {
            let g = [150, 150, 160, 160];
            for i in 0..4 {
                out.push(Seg { a: c[i], b: c[(i + 1) % 4], rgba: g });
            }
            return false;
        }
    }
    let paths = shape_to_paths(s);
    if paths.is_empty() {
        if let Some(b) = shape_bounds(s) {
            let (x0, y0, x1, y1) = (b.min_x as f32, b.min_y as f32, b.max_x as f32, b.max_y as f32);
            let g = [150, 150, 160, 255];
            for (a, b) in [([x0, y0], [x1, y0]), ([x1, y0], [x1, y1]), ([x1, y1], [x0, y1]), ([x0, y1], [x0, y0])] {
                out.push(Seg { a, b, rgba: g });
            }
            return true;
        }
        return false;
    }
    for p in paths {
        let pts: Vec<[f32; 2]> = p.pts.iter().filter(|q| q.x.is_finite() && q.y.is_finite()).map(|q| [q.x as f32, q.y as f32]).collect();
        for w in pts.windows(2) {
            out.push(Seg { a: w[0], b: w[1], rgba });
        }
        if p.closed && pts.len() > 2 {
            out.push(Seg { a: pts[pts.len() - 1], b: pts[0], rgba });
        }
    }
    false
}

fn to_segments(shapes: &[Value], look: &crate::linelook::LineLook, paint: &crate::drawlayers::Paint) -> (Vec<Seg>, usize) {
    let parts = crate::many::parts(shapes, |_, l| segments_of(l, look, paint));
    let boxes = parts.iter().map(|p| p.1).sum();
    (if parts.len() == 1 { parts.into_iter().flat_map(|p| p.0).collect() } else { parts.into_iter().map(|p| p.0).collect::<Vec<_>>().concat() }, boxes)
}
fn segments_of(shapes: &[Value], look: &crate::linelook::LineLook, paint: &crate::drawlayers::Paint) -> (Vec<Seg>, usize) {
    let mut out = Vec::new();
    let mut boxes = 0;
    for s in shapes {
        if not_shown(s) || look.flags(s).hidden {
            continue;
        }
        // Sperrzonen zeichnet view2d.rs gestrichelt und leicht rot gefüllt (keep_zones), ohne die Farbe des Fräs-Modus
        if is_keep_out(s) {
            continue;
        }
        let from = out.len();
        if shape_segments(s, paint.color(s, look.color(s)), &mut out) {
            boxes += 1;
        }
        // Rahmen eines Bildes: beim Laser die Farbe seiner Ebene
        if s.get("type").and_then(|t| t.as_str()) == Some("image") {
            if let Some(c) = look.image_color(s).map(|c| paint.color(s, c)) {
                out[from..].iter_mut().for_each(|g| g.rgba = c);
            }
        }
    }
    (out, boxes)
}

/// Sperrzone? (isKeepOut in keepOut.ts)
pub fn is_keep_out(s: &Value) -> bool {
    crate::shapes::truthy(s.get("keepOut"))
}

/// Linie der Sperrzone wie View2d in src-ui/lib.rs (Style::Keep): #ff4d4d, 1,5 Punkte, gestrichelt 6 an / 4 aus
pub const KEEP_LINE: [u8; 4] = [0xff, 0x4d, 0x4d, 255];
pub const KEEP_LINE_W: f32 = 1.5;
pub const KEEP_DASH: [f32; 2] = [6.0, 4.0];
/// Füllung der Sperrzone: rgba(255,60,60,0.14) (Deckung 0,14 × 255 = 36)
pub const KEEP_FILL: [u8; 4] = [255, 60, 60, 36];

/// eine Sperrzone für die Ansicht (Welt-Pixel): Umriss-Linien und Dreiecke der Füllung (je drei Punkte)
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub lines: Vec<Vec<[f32; 2]>>,
    pub tris: Vec<[f32; 2]>,
}

/// Sperrzonen der gezeigten Formen (nicht die Rückseite): Umriss wie die App ihn strichelt (alle Pfade, geschlossene mit
/// dem Schlussstück) und die Füllung jedes Pfads mit mindestens drei Punkten (earcut wie im Fenster; jede Form hat
/// einen Pfad, die Schablone der App mit Gerade/Ungerade gibt dann dieselbe Fläche)
pub fn keep_zones<'a>(shapes: impl IntoIterator<Item = &'a Value>) -> Vec<Zone> {
    let mut out = Vec::new();
    for s in shapes.into_iter().filter(|s| is_keep_out(s) && !not_shown(s)) {
        let (mut lines, mut tris) = (Vec::new(), Vec::new());
        for p in shape_to_paths(s) {
            let pts: Vec<[f64; 2]> = p.pts.iter().filter(|q| q.x.is_finite() && q.y.is_finite()).map(|q| [q.x, q.y]).collect();
            if pts.len() < 2 {
                continue;
            }
            let mut l: Vec<[f32; 2]> = pts.iter().map(|q| [q[0] as f32, q[1] as f32]).collect();
            if p.closed && pts.len() > 2 {
                l.push(l[0]);
            }
            lines.push(l);
            if pts.len() >= 3 {
                let data: Vec<f64> = pts.iter().flatten().copied().collect();
                for i in crate::earcut::earcut(&data, &[], 2) {
                    tris.push([data[2 * i] as f32, data[2 * i + 1] as f32]);
                }
            }
        }
        if !lines.is_empty() {
            out.push(Zone { lines, tris });
        }
    }
    out
}

/// Zeit wie Date.toISOString() (UTC, Millisekunden)
pub(crate) fn now_iso() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let (secs, ms) = (d.as_secs() as i64, d.subsec_millis());
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Tage seit 1970 → Datum (Howard Hinnant, civil_from_days)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{ms:03}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proj(extra: &str) -> String {
        format!(
            r#"{{"format":"cnc-craft-project","version":1,"bed":{{"w":400,"h":250}},"shapes":[
            {{"id":"a","type":"rect","x":0,"y":0,"w":20,"h":10,"millingMode":"outside"}},
            {{"id":"b","type":"line","x":0,"y":0,"w":10,"h":0,"millingMode":"on-line"}},
            {{"id":"c","type":"circle","x":50,"y":50,"w":10,"h":10,"millingMode":"inside"}}]{extra}}}"#
        )
    }

    fn back(p: &Project) -> Value {
        serde_json::from_str(&p.to_text()).unwrap()
    }

    #[test]
    fn every_change_of_the_shapes_gives_a_new_mark() {
        let mut p = Project::parse(&proj("")).ok().unwrap();
        let mut seen = vec![p.beds.rev()];
        // lesen, vergleichen und eine Kopie ändern nichts
        let copy = p.clone();
        assert!(p.shapes().len() == copy.shapes().len() && p.beds == copy.beds && p.beds.iter().flatten().count() >= 2);
        assert_eq!((p.beds.rev(), copy.beds.rev()), (seen[0], seen[0]));
        let mut check = |p: &Project| {
            assert!(!seen.contains(&p.beds.rev()));
            seen.push(p.beds.rev());
        };
        p.shapes_mut()[0]["power"] = serde_json::json!(5);
        check(&p);
        p.add_bed();
        check(&p);
        p.move_to_bed(&[0], 1);
        check(&p);
        for b in &mut p.beds {
            b.clear();
        }
        check(&p);
        p.beds = vec![vec![]].into();
        check(&p);
        // eine andere Datei hat nie dieselbe Kennung
        check(&Project::parse(&proj("")).ok().unwrap());
    }

    #[test]
    fn beds_can_be_added_marked_and_filled() {
        let mut p = Project::parse(&proj(r#","machineMode":"laser""#)).ok().unwrap();
        let n0 = p.shapes().len();
        assert!(n0 >= 2 && !p.split);
        assert_eq!(p.add_bed(), 1);
        assert_eq!(p.infos()[1].mode, "laser");
        p.toggle_done();
        assert!(p.infos()[0].done);
        assert_eq!(p.move_to_bed(&[1, 0, 1], 1), 2);
        assert_eq!((p.beds[0].len(), p.beds[1].len()), (n0 - 2, 2));
        assert!(!p.infos()[1].done);
        let d: Value = serde_json::from_str(&p.to_text()).unwrap();
        assert_eq!((d["beds"][0]["n"].as_u64(), d["beds"][1]["n"].as_u64(), d["beds"][0]["done"].as_bool()), (Some((n0 - 2) as u64), Some(2), Some(true)));
        assert_eq!(p.move_to_bed(&[0], 0), 0);
    }

    /// Sperrzonen wie View2d der App: keine Linie in der Modus-Farbe, gestrichelter Umriss und Füllung in den Farben
    /// von Style::Keep; Rückseite und normale Formen nicht
    #[test]
    fn keep_out_zones_are_drawn_like_the_app() {
        let p = Project::parse(
            r#"{"format":"cnc-craft-project","version":1,"bed":{"w":300,"h":200},"shapes":[
            {"id":"a","type":"rect","x":0,"y":0,"w":40,"h":20,"millingMode":"outside","keepOut":{"height":15,"margin":5}},
            {"id":"b","type":"rect","x":100,"y":0,"w":10,"h":10,"millingMode":"outside"},
            {"id":"c","type":"rect","x":200,"y":0,"w":10,"h":10,"keepOut":true,"side":"back"},
            {"id":"d","type":"polyline","x":0,"y":100,"w":100,"h":100,"closed":true,"keepOut":{"height":15,"margin":5},"points":[
              {"x":0,"y":100},{"x":100,"y":100},{"x":100,"y":150},{"x":50,"y":150},{"x":50,"y":200},{"x":0,"y":200}]}]}"#,
        )
        .ok()
        .unwrap();
        let (segs, _) = p.segments(&Default::default());
        assert_eq!(segs.len(), 4, "nur die normale Form als Linie");
        assert!(segs.iter().all(|s| s.a[0] >= 100.0 && s.a[0] <= 110.0));
        let z = keep_zones(p.shapes());
        assert_eq!(z.len(), 2, "Rückseite und normale Form sind keine Zone");
        assert_eq!(z[0].lines, vec![vec![[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0], [0.0, 0.0]]]);
        let area = |t: &[[f32; 2]]| t.chunks(3).map(|c| ((c[1][0] - c[0][0]) * (c[2][1] - c[0][1]) - (c[2][0] - c[0][0]) * (c[1][1] - c[0][1])).abs() / 2.0).sum::<f32>();
        assert_eq!((z[0].tris.len(), area(&z[0].tris)), (6, 800.0));
        // L-Form (nicht konvex): 100 × 50 + 50 × 50, Umriss geschlossen
        assert_eq!((z[1].tris.len(), area(&z[1].tris), z[1].lines[0].len()), (12, 7500.0, 7));
        assert_eq!((KEEP_LINE, KEEP_FILL, KEEP_LINE_W, KEEP_DASH), ([0xff, 0x4d, 0x4d, 255], [255, 60, 60, 36], 1.5, [6.0, 4.0]));
    }

    #[test]
    fn reads_a_project_and_turns_shapes_into_lines() {
        let p = Project::parse(&proj("")).ok().unwrap();
        assert_eq!(p.bed, [400.0, 250.0]);
        assert_eq!(p.shapes().len(), 3);
        let (segs, boxes) = p.segments(&Default::default());
        assert_eq!(boxes, 0);
        // Rechteck: 4 Ecken + zurück = 4 Stücke (geschlossen), Linie 1, Kreis geschlossen
        assert_eq!(segs.iter().filter(|s| s.rgba == mode_color("outside")).count(), 4);
        assert_eq!(segs.iter().filter(|s| s.rgba == mode_color("on-line")).count(), 1);
        assert!(segs.iter().filter(|s| s.rgba == mode_color("inside")).count() > 8);
    }

    /// viele Formen gehen auf mehrere Kerne (many.rs): dieselben Linien in derselben Reihenfolge
    #[test]
    fn many_shapes_give_the_same_lines() {
        let three = Project::parse(&proj("")).ok().unwrap().shapes().to_vec();
        let list: Vec<Value> = (0..4_000)
            .flat_map(|i| {
                let mut l = three.clone();
                l[0]["x"] = serde_json::json!(i);
                if i % 7 == 0 {
                    l[1]["side"] = serde_json::json!("back");
                }
                l
            })
            .collect();
        let (look, paint) = Default::default();
        let (segs, boxes) = to_segments(&list, &look, &paint);
        let (one, n) = segments_of(&list, &look, &paint);
        assert!(segs.len() > 20_000 && boxes == n);
        assert!(segs.iter().zip(&one).all(|(a, b)| (a.a, a.b, a.rgba) == (b.a, b.b, b.rgba)) && segs.len() == one.len());
    }

    #[test]
    fn shows_only_the_active_bed_and_counts_new_shapes_there() {
        let mut p = Project::parse(&proj(r#","beds":[{"name":"A","n":1,"mode":"laser"},{"name":"","n":2}],"activeBed":1,"machineMode":"mill""#)).ok().unwrap();
        assert_eq!((p.beds.len(), p.active), (2, 1));
        assert_eq!(p.shapes()[0]["id"], "b");
        p.shapes_mut().push(json!({"id":"new","type":"line","x":0,"y":0,"w":1,"h":1}));
        assert_eq!(p.shapes().len(), 3);
        let infos = p.infos();
        assert_eq!((infos[0].name.as_str(), infos[0].n, infos[0].mode.as_str()), ("A", 1, "laser"));
        assert_eq!((infos[1].name.as_str(), infos[1].n, infos[1].mode.as_str()), ("", 3, "mill"));
        p.set_active(0);
        let d = back(&p);
        assert_eq!(d["beds"][1]["n"], 3);
        assert_eq!(d["activeBed"], 0);
        assert_eq!(d["shapes"][3]["id"], "new");
        // Liste passt nicht zur Anzahl: alles ein Bett, Liste bleibt unangetastet (wie die App beim Öffnen)
        let p = Project::parse(&proj(r#","beds":[{"name":"A","n":7}],"activeBed":0"#)).ok().unwrap();
        assert_eq!((p.beds.len(), p.shapes().len()), (1, 3));
        assert_eq!(back(&p)["beds"][0]["n"], 7);
    }

    #[test]
    fn refuses_other_files_and_keeps_unknown_fields() {
        assert!(matches!(Project::parse("{"), Err(LoadError::Broken)));
        assert!(matches!(Project::parse(r#"{"format":"x","shapes":[]}"#), Err(LoadError::Invalid)));
        let p = Project::parse(&proj(r#","nodeGraph":{"keep":true},"machineMode":"laser""#)).ok().unwrap();
        let d = back(&p);
        assert_eq!(d["nodeGraph"]["keep"], true);
        assert_eq!(d["machineMode"], "laser");
        assert_eq!(d["shapes"].as_array().unwrap().len(), 3);
        // Felder in derselben Reihenfolge wie vorher, „saved“ am alten Platz oder hinten
        let keys: Vec<&String> = d.as_object().unwrap().keys().collect();
        assert_eq!(keys[..4], ["format", "version", "bed", "shapes"]);
        assert_eq!(p.file_mode(), "laser");
    }

    #[test]
    fn cut_layer_is_the_strongest_line_layer() {
        let p = Project::parse(&proj(r#","laserLayers":[{"id":"f","mode":"fill","power":100},{"id":"a","mode":"line","power":40},{"id":"b","mode":"line","power":90},{"id":"c","mode":"line","power":90}]"#)).ok().unwrap();
        assert_eq!(p.cut_layer().as_deref(), Some("b"));
        assert_eq!(Project::parse(&proj("")).ok().unwrap().cut_layer(), None);
    }

    #[test]
    fn iso_time_looks_like_javascript() {
        let s = now_iso();
        assert_eq!(s.len(), 24, "{s}");
        assert!(s.ends_with('Z') && s.as_bytes()[10] == b'T', "{s}");
    }

    fn data(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn ensure_layer_adds_a_checked_layer_with_the_first_free_colour() {
        let mut p = Project::parse(&proj(r##","laserLayers":[{"id":"L1","name":"Engrave","color":"#ff4040","mode":"fill","power":30}]"##)).ok().unwrap();
        let mut seed = 7;
        let id = p.ensure_layer("Card text", &data(json!({ "mode": "line", "power": 20, "speed": 2000, "passes": 1 })), &mut seed);
        assert!(id.starts_with('L') && id.len() == 7 && id != "L1", "{id}");
        let list = p.data["laserLayers"].as_array().unwrap();
        assert_eq!(list.len(), 2);
        let l = &list[1];
        assert_eq!((l["name"].as_str(), l["id"].as_str(), l["color"].as_str()), (Some("Card text"), Some(id.as_str()), Some("#3d8bff")));
        assert_eq!((l["mode"].as_str(), l["power"].as_f64(), l["speed"].as_f64(), l["passes"].as_f64()), (Some("line"), Some(20.0), Some(2000.0), Some(1.0)));
        // geprüft wie sanitize(): alle Felder da, Werte geklemmt
        assert_eq!((l["interval"].as_f64(), l["air"].as_bool(), l["fillKind"].as_str()), (Some(0.1), Some(false), Some("lines")));
        // gleiche Eingabe, gleiche Kennung (keine Zufallszahl)
        let mut q = Project::parse(&proj(r##","laserLayers":[{"id":"L1","name":"Engrave","color":"#ff4040","mode":"fill","power":30}]"##)).ok().unwrap();
        assert_eq!(q.ensure_layer("Card text", &data(json!({ "mode": "line" })), &mut 7), id);
    }

    #[test]
    fn ensure_layer_updates_a_layer_of_the_same_name_and_keeps_its_id_and_colour() {
        let mut p = Project::parse(&proj(r##","laserLayers":[{"id":"a","name":"Cut","color":"#00d0e0","mode":"fill","power":30,"speed":500,"notes":"mine"}]"##)).ok().unwrap();
        let id = p.ensure_layer("Cut", &data(json!({ "mode": "line", "power": 150, "speed": 300, "passes": 1, "air": true })), &mut 1);
        assert_eq!(id, "a");
        let list = p.data["laserLayers"].as_array().unwrap();
        assert_eq!(list.len(), 1);
        let l = &list[0];
        assert_eq!((l["mode"].as_str(), l["power"].as_f64(), l["speed"].as_f64(), l["air"].as_bool()), (Some("line"), Some(100.0), Some(300.0), Some(true)));
        assert_eq!((l["color"].as_str(), l["notes"].as_str()), (Some("#00d0e0"), Some("mine")));
    }

    #[test]
    fn ensure_layer_makes_the_list_and_cycles_colours_when_all_are_used() {
        let mut p = Project::parse(&proj("")).ok().unwrap();
        let mut seed = 3;
        let ids: Vec<String> = (0..13).map(|i| p.ensure_layer(&format!("n{i}"), &Map::new(), &mut seed)).collect();
        let list = p.data["laserLayers"].as_array().unwrap();
        assert_eq!(list.len(), 13);
        let colors: Vec<&str> = list.iter().map(|l| l["color"].as_str().unwrap()).collect();
        assert_eq!(&colors[..12], &LAYER_COLORS[..]);
        // alle zwölf vergeben: LAYER_COLORS[Anzahl % 12]
        assert_eq!(colors[12], LAYER_COLORS[0]);
        let mut u = ids.clone();
        u.sort();
        u.dedup();
        assert_eq!(u.len(), 13, "ids must differ: {ids:?}");
    }
}
