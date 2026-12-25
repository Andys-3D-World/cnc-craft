//! ZEICHEN-EBENEN: Teile der Zeichnung ausblenden, sperren oder als „nur Zeichnung“ führen (Fenster: layerwin.rs).
//! Nicht zu verwechseln mit den Laser-Ebenen (Leistung und Vorschub).
//!
//! Die Liste steht im Projekt (`drawLayers`), jede Form trägt die Kennung ihrer Ebene. Was die Ebene für die Form bedeutet,
//! steht zusätzlich als Merker an der Form (`stamp`): So brauchen Zeichnen, Auswahl und G-Code die Liste nicht, und jeder
//! Rückgängig-Schritt bringt den passenden Stand mit. Ohne Ebenen steht nichts davon in der Datei.
//!
//! Regeln: Ausgeblendete Teile gelten überall als nicht da (project::not_shown), auch für den G-Code. „Nur Zeichnung“ bleibt
//! sichtbar, wird aber nicht gefertigt. Sperrzonen (Spannmittel) schützen die Maschine und bleiben immer sichtbar und
//! wirksam. Mindestens eine Ebene ist sichtbar und nicht gesperrt, damit Neues irgendwo hin kann.
use crate::project::{is_keep_out, not_shown, Project};
use crate::shapes::truthy;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap};

/// Felder der Projektdatei: Liste und gewählte Ebene
pub const KEY: &str = "drawLayers";
const NOW: &str = "drawLayerNow";
/// Felder an der Form (linkedcopies.rs kennt sie auch: LAYER)
pub const ID: &str = "drawLayer";
const HID: &str = "dlHidden";
const LOCK: &str = "dlLocked";
const OFF: &str = "dlOff";
pub const MAX: usize = 100;
const MAX_NAME: usize = 40;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Layer {
    pub id: String,
    pub name: String,
    pub hidden: bool,
    pub locked: bool,
    /// nur Zeichnung: sichtbar, wird aber nicht gefertigt
    pub off: bool,
}

impl Layer {
    pub fn new(id: String, name: String) -> Self {
        Layer { id, name, ..Default::default() }
    }
    /// Kann Neues auf diese Ebene?
    pub fn free(&self) -> bool {
        !self.hidden && !self.locked
    }
}

// ------------------------------------------------------------------ Merker an der Form

pub fn hidden(s: &Value) -> bool {
    truthy(s.get(HID))
}
/// auf einer ausgeblendeten oder gesperrten Ebene: kein Befehl darf die Form ändern
pub fn frozen(s: &Value) -> bool {
    hidden(s) || truthy(s.get(LOCK))
}
/// Stellen aller Formen, die ein Befehl ohne Auswahl nehmen darf
pub fn open(list: &[Value]) -> Vec<usize> {
    (0..list.len()).filter(|&i| free(&list[i])).collect()
}
/// Darf ein Befehl diese Form von selbst nehmen? Nicht auf gesperrten oder ausgeblendeten Ebenen und nicht auf der
/// verdeckten Seite beim zweiseitigen Fräsen: dort sieht niemand, was passiert
pub fn free(s: &Value) -> bool {
    !not_shown(s) && !frozen(s)
}
/// nur Zeichnung
pub fn off(s: &Value) -> bool {
    truthy(s.get(OFF))
}
/// Wird die Form gefertigt? (gezeigte Seite, sichtbare Ebene, nicht „nur Zeichnung“)
pub fn made(s: &Value) -> bool {
    !not_shown(s) && !off(s)
}
fn layer_id(s: &Value) -> &str {
    s.get(ID).and_then(Value::as_str).unwrap_or("")
}

// ------------------------------------------------------------------ Liste

/// Name säubern: keine Steuerzeichen, höchstens 40 Zeichen
pub fn clean_name(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(MAX_NAME).collect()
}

pub fn parse(v: Option<&Value>) -> Vec<Layer> {
    let mut out: Vec<Layer> = Vec::new();
    for l in v.and_then(Value::as_array).into_iter().flatten() {
        let id = l.get("id").and_then(Value::as_str).unwrap_or("");
        let ok = (1..=40).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !ok || out.iter().any(|o| o.id == id) || out.len() >= MAX {
            continue;
        }
        let on = |k: &str| l.get(k) == Some(&Value::Bool(true));
        let name = Some(clean_name(l.get("name").and_then(Value::as_str).unwrap_or(""))).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("{}", out.len() + 1));
        out.push(Layer { id: id.into(), name, hidden: on("hidden"), locked: on("locked"), off: on("off") });
    }
    // fremde Datei ohne freie Ebene: eine leere kommt dazu – so taucht nichts Ausgeblendetes von selbst wieder auf
    if !out.is_empty() && !out.iter().any(Layer::free) {
        let id = (1..).map(|i| format!("free{i}")).find(|i| !out.iter().any(|l| &l.id == i)).unwrap_or_default();
        out.push(Layer::new(id, format!("{}", out.len() + 1)));
    }
    out
}

pub fn of(p: &Project) -> Vec<Layer> {
    parse(p.data.get(KEY))
}

fn store(data: &mut Map<String, Value>, list: &[Layer]) {
    if list.is_empty() {
        data.shift_remove(KEY);
        data.shift_remove(NOW);
        return;
    }
    let l: Vec<Value> = list
        .iter()
        .map(|l| {
            let mut o = json!({ "id": l.id, "name": l.name });
            for (k, on) in [("hidden", l.hidden), ("locked", l.locked), ("off", l.off)] {
                if on {
                    o[k] = json!(true);
                }
            }
            o
        })
        .collect();
    data.insert(KEY.into(), Value::Array(l));
}

/// Ebene, auf die Neues kommt: die gewählte, sonst die erste freie
pub fn target<'a>(p: &Project, list: &'a [Layer]) -> Option<&'a Layer> {
    let now = p.data.get(NOW).and_then(Value::as_str).unwrap_or("");
    list.iter().find(|l| l.id == now && l.free()).or_else(|| list.iter().find(|l| l.free()))
}

pub fn choose(p: &mut Project, id: &str) {
    if of(p).iter().any(|l| l.id == id && l.free()) {
        p.data.insert(NOW.into(), json!(id));
    }
}

/// Liste ersetzen und alle Formen aller Betten danach richten (edit.rs macht daraus einen Schritt)
pub fn replace(p: &mut Project, list: &[Layer]) {
    store(&mut p.data, list);
    restamp(p);
}

// ------------------------------------------------------------------ Formen

/// Merker jeder Form nach ihrer Ebene setzen; Formen ohne gültige Ebene kommen auf `to`
fn stamp(shapes: &mut [Value], list: &[Layer], to: &str) {
    for s in shapes.iter_mut() {
        let keep = is_keep_out(s);
        let Some(o) = s.as_object_mut() else { continue };
        if list.is_empty() {
            for k in [ID, HID, LOCK, OFF] {
                o.shift_remove(k);
            }
            continue;
        }
        let was = o.get(ID).and_then(Value::as_str).unwrap_or("");
        let l = match list.iter().find(|l| l.id == was) {
            Some(l) => l,
            None => {
                o.insert(ID.into(), json!(to));
                match list.iter().find(|l| l.id == to) {
                    Some(l) => l,
                    None => continue,
                }
            }
        };
        for (k, on) in [(HID, l.hidden && !keep), (LOCK, l.locked), (OFF, l.off && !keep)] {
            if on {
                o.insert(k.into(), Value::Bool(true));
            } else {
                o.shift_remove(k);
            }
        }
    }
}

/// alle Betten nach der Liste richten (Öffnen, Rückgängig)
pub fn restamp(p: &mut Project) {
    let list = of(p);
    let to = target(p, &list).map(|l| l.id.clone()).unwrap_or_default();
    for b in p.beds.iter_mut() {
        stamp(b, &list, &to);
    }
}

/// Nach einer Änderung: Formen, die noch auf keiner Ebene liegen, einordnen. Ersetzt der Schritt Teile (Verbinden, Text
/// ändern, Generator neu), bleibt das Neue auf deren Ebene; sonst kommt es auf die gewählte
pub fn settle(p: &mut Project, bed: usize, before: &[Value]) {
    // Fräsen + Laser: Neues gehört zu dem, was es ersetzt; was in Schritt 2 ganz neu entsteht, ist für den Laser
    let step2 = bed == p.active && p.laser_step();
    crate::laserstep::settle(&mut p.beds[bed], before, step2);
    let list = of(p);
    if list.is_empty() {
        // eingefügt aus einem Projekt mit Ebenen
        if p.beds[bed].iter().any(|s| s.get(ID).is_some()) {
            stamp(&mut p.beds[bed], &list, "");
        }
        return;
    }
    let known = |s: &Value| list.iter().any(|l| l.id == layer_id(s));
    let mut to = target(p, &list).map(|l| l.id.clone()).unwrap_or_default();
    if p.beds[bed].iter().any(|s| !known(s)) {
        let was: HashMap<&str, &str> = before.iter().filter(|s| known(s)).filter_map(|s| Some((s.get("id")?.as_str()?, layer_id(s)))).collect();
        let now: BTreeSet<String> = p.beds[bed].iter().filter_map(|s| s.get("id")?.as_str().map(String::from)).collect();
        for s in p.beds[bed].iter_mut().filter(|s| !known(s)) {
            if let Some(l) = s.get("id").and_then(Value::as_str).and_then(|i| was.get(i)) {
                s[ID] = json!(l);
            }
        }
        let gone: BTreeSet<&str> = was.iter().filter(|(i, _)| !now.contains(**i)).map(|(_, l)| *l).collect();
        if gone.len() == 1 {
            to = gone.into_iter().next().unwrap_or_default().to_string();
        }
    }
    stamp(&mut p.beds[bed], &list, &to);
}

/// Ausgeblendetes und Gesperrtes, das ein Befehl trotzdem geändert oder gelöscht hat, wieder herstellen. Gibt die Zahl
/// der geretteten Formen. Gelöschte kommen ans Ende, damit die Auswahl des Befehls gültig bleibt
pub fn guard(before: &[Value], now: &mut Vec<Value>) -> usize {
    let mut n = 0;
    let mut at: Option<HashMap<String, usize>> = None;
    for (i, was) in before.iter().enumerate().filter(|(_, s)| frozen(s)) {
        if now.get(i) == Some(was) {
            continue;
        }
        let map = at.get_or_insert_with(|| now.iter().enumerate().filter_map(|(i, s)| Some((s.get("id")?.as_str()?.to_string(), i))).collect());
        match was.get("id").and_then(Value::as_str).and_then(|id| map.get(id)) {
            Some(&k) if now[k] == *was => {}
            Some(&k) => {
                now[k] = was.clone();
                n += 1;
            }
            None => {
                now.push(was.clone());
                n += 1;
            }
        }
    }
    n
}

/// Formen (Stellen im Bett) auf eine Ebene legen; Teile eines Musters gehen zusammen
pub fn put(shapes: &mut [Value], sel: &BTreeSet<usize>, id: &str) {
    let mut all = sel.clone();
    for &i in sel {
        if let Some(a) = shapes.get(i).and_then(|s| s.get(crate::patterns::ARR)?.get("id")?.as_str()).map(String::from) {
            all.extend(crate::patterns::members(shapes, &a));
        }
    }
    for i in all {
        if let Some(o) = shapes.get_mut(i).and_then(Value::as_object_mut) {
            o.insert(ID.into(), json!(id));
        }
    }
}

/// Formen je Ebene über alle Betten
pub fn counts(p: &Project, list: &[Layer]) -> Vec<usize> {
    let mut n = vec![0; list.len()];
    for s in p.beds.iter().flatten() {
        if let Some(i) = list.iter().position(|l| l.id == layer_id(s)) {
            n[i] += 1;
        }
    }
    n
}

/// Formen des Bettes, die nur wegen ihrer Ebene nicht gefertigt werden
pub fn left_out(shapes: &[Value]) -> usize {
    shapes.iter().filter(|s| (hidden(s) || off(s)) && !crate::project::on_back(s) && !truthy(s.get("noMill"))).count()
}

// ------------------------------------------------------------------ Ebene löschen, aus einer Datei, mit einem Projekt

/// Ebene mit `n` Formen löschen: sie kommen auf die Ebene für Neues. None = geht nicht: es gäbe keine freie Ebene mehr, oder
/// ausgeblendete bzw. „nur Zeichnung“-Teile würden dadurch plötzlich gefertigt. Bleibt nur eine Ebene, fällt die Liste weg
pub fn without(list: &[Layer], id: &str, n: usize) -> Option<Vec<Layer>> {
    let rest: Vec<Layer> = list.iter().filter(|l| l.id != id).cloned().collect();
    if list.iter().any(|l| l.id == id && n > 0 && (l.off || l.hidden)) || !rest.iter().any(Layer::free) {
        return None;
    }
    Some(if rest.len() == 1 && !rest[0].off { vec![] } else { rest })
}

fn file_layer(s: &Value) -> Option<String> {
    s.get("imp")?.get("l")?.as_str().map(clean_name).filter(|n| !n.is_empty())
}
/// Hat das Projekt Formen aus DXF/SVG mit Ebenen-Namen?
pub fn has_file_layers(p: &Project) -> bool {
    p.beds.iter().flatten().any(|s| file_layer(s).is_some())
}
/// Ebenen aus DXF/SVG übernehmen: je Name eine Ebene. Gesperrtes und Ausgeblendetes bleibt, wo es ist. Gibt die neue Liste
pub fn from_file(p: &mut Project, first: &str, seed: &mut u64) -> Vec<Layer> {
    let mut list = of(p);
    if list.is_empty() {
        list.push(Layer::new(crate::edit::new_id(seed), first.into()));
    }
    for s in p.beds.iter_mut().flatten().filter(|s| !frozen(s)) {
        let Some(name) = file_layer(s) else { continue };
        let id = match list.iter().find(|l| l.name == name) {
            Some(l) => l.id.clone(),
            None if list.len() < MAX => {
                let id = crate::edit::new_id(seed);
                list.push(Layer::new(id.clone(), name));
                id
            }
            None => continue,
        };
        s[ID] = json!(id);
    }
    // Ebenen, die nichts bekommen haben und nur für den Anfang da waren
    let used: BTreeSet<String> = p.beds.iter().flatten().map(|s| layer_id(s).to_string()).collect();
    if list.len() > 1 && list[0].name == first && !used.contains(&list[0].id) && !used.contains("") && list[1..].iter().any(Layer::free) {
        list.remove(0);
    }
    list
}

/// Projekt einfügen: Ebenen der Formen mitnehmen, die hier fehlen (gleicher Name und gleiche Schalter = dieselbe Ebene).
/// Was auf einer normalen Ebene lag und hier keine gleichnamige findet, bringt sie mit. None = keine neue Ebene nötig
pub fn bring(new: &mut [Value], theirs: &[Layer], ours: &[Layer], first: &str, seed: &mut u64) -> Option<Vec<Layer>> {
    // ohne Ebenen hüben und nur normale drüben: einfach ohne Ebenen einfügen
    let used: Vec<&Layer> = theirs.iter().filter(|l| new.iter().any(|s| layer_id(s) == l.id)).collect();
    if ours.is_empty() && used.iter().all(|l| l.free() && !l.off) {
        stamp(new, &[], "");
        return None;
    }
    let mut list = ours.to_vec();
    if list.is_empty() {
        list.push(Layer::new(crate::edit::new_id(seed), first.into()));
    }
    let mut map: HashMap<String, String> = HashMap::new();
    for l in used {
        let same = list.iter().find(|o| o.name == l.name && (o.hidden, o.locked, o.off) == (l.hidden, l.locked, l.off)).map(|o| o.id.clone());
        let id = same.unwrap_or_else(|| {
            let id = crate::edit::new_id(seed);
            list.push(Layer { id: id.clone(), ..l.clone() });
            id
        });
        map.insert(l.id.clone(), id);
    }
    for s in new.iter_mut() {
        if let Some(id) = map.get(layer_id(s)) {
            s[ID] = json!(id);
        }
    }
    (list != ours).then_some(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    fn r(id: &str, x: f64) -> Value {
        json!({ "id": id, "type": "circle", "x": x + 100.0, "y": 100, "w": 20, "h": 20, "rotation": 0, "millingMode": "outside", "millingDepth": -2 })
    }
    fn proj(ids: &[&str]) -> Project {
        let shapes: Vec<Value> = ids.iter().enumerate().map(|(i, id)| r(id, 60.0 * i as f64)).collect();
        Project::parse(&json!({ "format": "cnc-craft-project", "shapes": shapes }).to_string()).ok().unwrap()
    }
    fn two() -> Vec<Layer> {
        vec![Layer::new("A".into(), "Teil".into()), Layer::new("B".into(), "Hilfe".into())]
    }
    /// „b“ auf Ebene B, geschaltet wie `f`
    fn on_b(f: impl Fn(&mut Layer)) -> (Project, Editor) {
        let (mut p, mut e) = (proj(&["a", "b", "c"]), Editor::new(3));
        e.set_layers(&mut p, &two());
        e.sel = [1].into();
        e.to_layer(&mut p, "B");
        let mut l = two();
        f(&mut l[1]);
        e.set_layers(&mut p, &l);
        (p, e)
    }
    fn ids(p: &Project, f: impl Fn(&Value) -> bool) -> Vec<&str> {
        p.shapes().iter().filter(|s| f(s)).map(|s| s["id"].as_str().unwrap()).collect()
    }

    #[test]
    fn without_layers_nothing_is_added() {
        let (mut p, mut e) = (proj(&["a"]), Editor::new(3));
        let text = p.to_text();
        e.add(&mut p, vec![r("n", 200.0)]);
        assert!(!p.to_text().contains("drawLayer") && !text.contains("drawLayer"));
        // Merker ohne Liste (Datei von Hand geändert): nichts bleibt unsichtbar
        let p = Project::parse(r#"{"format":"cnc-craft-project","shapes":[{"id":"a","type":"circle","dlHidden":true,"dlLocked":true}]}"#).ok().unwrap();
        assert!(!frozen(&p.shapes()[0]));
    }

    #[test]
    fn hidden_parts_are_gone_for_everything_and_come_back() {
        let (mut p, mut e) = on_b(|l| l.hidden = true);
        assert_eq!(ids(&p, made), ["a", "c"]);
        e.select_all(&p);
        assert_eq!(e.sel, [0, 2].into());
        let at = |p: &Project| crate::edit::hit(p, 180.0, 100.0, 3.0);
        assert_eq!(at(&p), None);
        assert_eq!(left_out(p.shapes()), 1);
        // gespeichert und wieder geöffnet
        let q = Project::parse(&p.to_text()).ok().unwrap();
        assert_eq!(ids(&q, made), ["a", "c"]);
        // Rückgängig zeigt sie wieder, Wiederholen blendet sie aus
        assert!(e.undo(&mut p));
        assert_eq!((ids(&p, made), at(&p)), (vec!["a", "b", "c"], Some(1)));
        assert!(e.redo(&mut p));
        assert_eq!(ids(&p, made), ["a", "c"]);
        // bis zum Anfang zurück: keine Spur mehr
        e.jump(&mut p, 0);
        assert!(!p.to_text().contains("drawLayer") && !p.to_text().contains("dlHidden"));
    }

    #[test]
    fn clamps_stay_visible_and_active() {
        let (mut p, mut e) = (proj(&["a", "z"]), Editor::new(3));
        p.shapes_mut()[1]["keepOut"] = json!({ "height": 20 });
        let mut l = two();
        e.set_layers(&mut p, &l);
        e.sel = [1].into();
        e.to_layer(&mut p, "B");
        l[1].hidden = true;
        l[1].off = true;
        e.set_layers(&mut p, &l);
        assert!(made(&p.shapes()[1]));
        assert_eq!(crate::project::keep_zones(p.shapes()).len(), 1);
    }

    #[test]
    fn locked_parts_cannot_be_changed() {
        let (mut p, mut e) = on_b(|l| l.locked = true);
        assert_eq!(ids(&p, made), ["a", "b", "c"]);
        let was = p.shapes()[1].clone();
        e.select_all(&p);
        assert_eq!(e.sel, [0, 2].into());
        // ein Befehl, der alles nimmt: verschieben und löschen
        e.change(&mut p, |s, _, _| s.iter_mut().for_each(|x| x["x"] = json!(500)));
        assert_eq!(p.shapes()[1], was);
        assert_eq!(p.shapes()[0]["x"], 500);
        e.change(&mut p, |s, _, _| s.clear());
        assert_eq!(p.shapes(), [was]);
        assert!(e.notes.iter().any(|m| m.key == "nat.dl.kept"));
    }

    #[test]
    fn new_parts_go_to_the_chosen_layer_and_results_stay() {
        let (mut p, mut e) = on_b(|_| {});
        e.add(&mut p, vec![r("n", 300.0)]);
        assert_eq!(p.shapes()[3][ID], "A");
        choose(&mut p, "B");
        e.add(&mut p, vec![r("m", 400.0)]);
        assert_eq!(p.shapes()[4][ID], "B");
        // „a“ und „c“ (Ebene A) werden zu einer neuen Form: sie bleibt auf A
        e.replace(&mut p, &[0, 2].into(), vec![r("x", 0.0)]);
        assert_eq!(p.shapes().iter().find(|s| s["id"] == "x").unwrap()[ID], "A");
        // ausgeblendet gewählt geht nicht: Neues kommt auf die freie Ebene
        let mut l = two();
        l[1].hidden = true;
        e.set_layers(&mut p, &l);
        e.add(&mut p, vec![r("k", 500.0)]);
        assert_eq!(p.shapes().last().unwrap()[ID], "A");
    }

    #[test]
    fn deleting_a_layer_keeps_its_parts() {
        let l = two();
        assert_eq!(without(&l, "B", 1), Some(vec![]));
        let mut l3 = l.clone();
        l3[0].locked = true;
        assert_eq!(without(&l3, "B", 0), None);
        // die letzte ist „nur Zeichnung“: die Liste bleibt, damit nichts plötzlich gefertigt wird
        let mut l4 = l.clone();
        l4[1].off = true;
        assert_eq!(without(&l4, "A", 1).unwrap().len(), 1);
        // und mit Teilen darauf lässt sie sich nicht löschen
        assert_eq!((without(&l4, "B", 2), without(&l4, "B", 0)), (None, Some(vec![])));
        let (mut p, mut e) = on_b(|_| {});
        e.set_layers(&mut p, &without(&l, "B", 1).unwrap());
        assert_eq!(p.shapes().len(), 3);
        assert!(p.shapes().iter().all(|s| s.get(ID).is_none()));
    }

    #[test]
    fn odd_lists_are_repaired() {
        let l = parse(Some(&json!([{ "id": "a", "hidden": true }, { "id": "a" }, { "id": "<b>" }, 5, { "id": "c", "name": "x\ny", "locked": true }])));
        assert_eq!(l.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["1", "xy", "3"]);
        assert!(l[0].hidden && l[2].free());
    }

    #[test]
    fn layers_of_a_drawing_file() {
        let mut p = proj(&["a", "b", "c"]);
        p.shapes_mut()[0]["imp"] = json!({ "f": "r", "l": "CUT" });
        p.shapes_mut()[1]["imp"] = json!({ "f": "r", "l": "TEXT" });
        assert!(has_file_layers(&p));
        let mut e = Editor::new(5);
        e.file_layers(&mut p, "Ebene 1");
        let l = of(&p);
        assert_eq!(l.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Ebene 1", "CUT", "TEXT"]);
        assert_eq!(counts(&p, &l), [1, 1, 1]);
        assert!(e.undo(&mut p));
        assert!(of(&p).is_empty() && p.shapes()[0].get(ID).is_none());
    }

    #[test]
    fn inserted_projects_bring_their_layers() {
        let mut seed = 9;
        let mut hid = two();
        hid[1].hidden = true;
        let set = || vec![json!({ "id": "a", "drawLayer": "A" }), json!({ "id": "b", "drawLayer": "B" })];
        let mut s = set();
        // nur normale Ebenen drüben, keine hier
        assert_eq!(bring(&mut s, &two(), &[], "Ebene 1", &mut seed), None);
        assert!(s[0].get(ID).is_none());
        // ausgeblendete drüben: kommt als ausgeblendete Ebene mit
        let mut s = set();
        let l = bring(&mut s, &hid, &[], "Ebene 1", &mut seed).unwrap();
        assert!(l.iter().any(|x| x.hidden && s[1][ID] == x.id.as_str()));
        // zweites Mal: dieselben Ebenen
        let mut s = set();
        assert_eq!(bring(&mut s, &hid, &l, "Ebene 1", &mut seed), None);
    }

    #[test]
    fn linked_copies_and_patterns_keep_their_layer() {
        let (mut p, mut e) = (proj(&["a"]), Editor::new(3));
        e.set_layers(&mut p, &two());
        e.sel = [0].into();
        e.change(&mut p, |s, sel, seed| drop(crate::linked::duplicate_linked(s, sel, seed)));
        e.to_layer(&mut p, "B");
        assert_eq!(p.shapes()[1][ID], "B");
        // Original ändern: die Kopie zieht nach, bleibt aber auf B
        e.sel = [0].into();
        e.change(&mut p, |s, _, _| s[0]["w"] = json!(44));
        assert_eq!((p.shapes()[1]["w"].as_f64(), p.shapes()[1][ID].as_str()), (Some(44.0), Some("B")));
    }

    /// G-Code und Hinweise des aktiven Bettes, für jede Maschinen-Art
    fn job(p: &Project, mode: &str) -> (Option<String>, Vec<String>, String) {
        let mut p = p.clone();
        p.data.insert("machineMode".into(), json!(mode));
        let (st, tx) = (crate::settings::Settings::from_map([("cnc_craft_plotter".to_string(), r#"{"format":"gcode","speed":20}"#.to_string())].into_iter().collect()), crate::texts::Texts::new("en"));
        let m = crate::gcode::Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().unwrap_or_else(|_| panic!("{mode}: refused"));
        (m.gcode, m.warnings, m.none)
    }

    #[test]
    fn gcode_leaves_out_exactly_the_switched_off_parts() {
        for mode in ["mill", "laser", "plasma", "plotter", "lathe"] {
            let (plain, _, _) = job(&proj(&["a", "b", "c"]), mode);
            // Ebenen an sich ändern nichts, gesperrt auch nicht
            let (p, _) = on_b(|_| {});
            assert_eq!(job(&p, mode).0, plain, "{mode}: layers only");
            let (p, _) = on_b(|l| l.locked = true);
            assert_eq!(job(&p, mode), (plain.clone(), job(&proj(&["a", "b", "c"]), mode).1, job(&p, mode).2), "{mode}: locked");
            // ausgeblendet und „nur Zeichnung“: wie eine Zeichnung ohne das Teil, dazu ein Hinweis
            let mut less = proj(&["a", "b", "c"]);
            less.shapes_mut().remove(1);
            let (want, warn, _) = job(&less, mode);
            for f in [(|l: &mut Layer| l.hidden = true) as fn(&mut Layer), |l| l.off = true] {
                let (p, _) = on_b(f);
                let (g, w, _) = job(&p, mode);
                assert_eq!(g, want, "{mode}");
                assert_eq!(w.len(), warn.len() + 1, "{mode}: {w:?}");
                assert!(w.last().unwrap().starts_with("1 shape"), "{w:?}");
            }
            assert!(mode == "lathe" || (plain.is_some() && plain != want), "{mode}");
        }
    }

    #[test]
    fn nothing_left_to_make_says_why() {
        let (mut p, mut e) = on_b(|l| l.off = true);
        e.select_all(&p);
        e.to_layer(&mut p, "B");
        let (g, _, none) = job(&p, "mill");
        assert!(g.is_none() && none.starts_with("3 shape"), "{none}");
    }

    #[test]
    fn the_hidden_back_side_stays_the_back_side() {
        let (mut p, _) = on_b(|l| l.hidden = true);
        p.shapes_mut()[2]["side"] = json!("back");
        assert_eq!(crate::gcodesteps::back_shapes(p.shapes()).len(), 1);
        crate::project::flip_sides(p.shapes_mut());
        // jetzt sind „a“ und „b“ hinten; „b“ ist ausgeblendet und fehlt auch dort
        assert_eq!(crate::gcodesteps::back_shapes(p.shapes()).iter().map(|s| s["id"].as_str().unwrap()).collect::<Vec<_>>(), ["a"]);
    }
}
