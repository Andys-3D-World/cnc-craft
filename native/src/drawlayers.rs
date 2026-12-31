//! ZEICHEN-EBENEN: Teile der Zeichnung ausblenden, sperren oder als „nur Zeichnung“ führen (Fenster: layerwin.rs).
//! Nicht zu verwechseln mit den Laser-Ebenen (Leistung und Vorschub).
//!
//! Die Liste steht im Projekt (`drawLayers`), jede Form trägt die Kennung ihrer Ebene. Was die Ebene für die Form bedeutet,
//! steht zusätzlich als Merker an der Form (`stamp`): So brauchen Zeichnen, Auswahl und G-Code die Liste nicht, und jeder
//! Rückgängig-Schritt bringt den passenden Stand mit. Ohne Ebenen steht nichts davon in der Datei.
//!
//! Regeln: Ausgeblendete Teile gelten überall als nicht da (project::not_shown), auch für den G-Code. „Nur Zeichnung“ bleibt
//! sichtbar, wird aber nicht gefertigt. Sperrzonen (Spannmittel) schützen die Maschine und bleiben immer sichtbar und
//! wirksam. Farben der Ebenen (`Paint`) sind nur Anzeige. Mindestens eine Ebene ist sichtbar und nicht gesperrt, damit Neues irgendwo hin kann.
use crate::project::{is_keep_out, not_shown, Project};
use crate::shapes::truthy;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap};

/// Felder der Projektdatei: Liste und gewählte Ebene
pub const KEY: &str = "drawLayers";
const NOW: &str = "drawLayerNow";
/// Anzeige der Linien: fehlt = nach Bearbeitung, sonst eins aus VIEWS
const VIEW: &str = "drawLayerView";
pub const VIEWS: [&str; 3] = ["mode", "color", "focus"];
/// Felder an der Form (linkedcopies.rs kennt sie auch: LAYER)
pub const ID: &str = "drawLayer";
const HID: &str = "dlHidden";
const LOCK: &str = "dlLocked";
const OFF: &str = "dlOff";
pub const MAX: usize = 100;
const MAX_NAME: usize = 40;
/// Farben der Reihe nach für Ebenen ohne eigene; auf hellem und dunklem Grund zu sehen, kein Grau (Grau heißt „nicht im Auftrag“)
pub const COLORS: [&str; 12] = ["#f0554a", "#f28c1e", "#d9b310", "#6fbf3a", "#1fae7a", "#19a7c9", "#3f7ff0", "#8a63f2", "#d052d6", "#ee6a9f", "#b0793c", "#7c9a1e"];

/// Farbe der Ebene Nummer i ohne eigene Farbe: Blau, Orange, Magenta, Grün … – Nachbarn sehen nie ähnlich aus, und Rot (Rand des
/// Betts) kommt spät
fn auto(i: usize) -> &'static str {
    COLORS[(6 + 7 * i) % COLORS.len()]
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Layer {
    pub id: String,
    pub name: String,
    pub hidden: bool,
    pub locked: bool,
    /// nur Zeichnung: sichtbar, wird aber nicht gefertigt
    pub off: bool,
    /// eigene Farbe „#rrggbb“, leer = der Reihe nach (COLORS)
    pub color: String,
    /// Deckkraft in Prozent, nur Anzeige; None = voll
    pub fade: Option<u8>,
}

impl Layer {
    pub fn new(id: String, name: String) -> Self {
        Layer { id, name, ..Default::default() }
    }
    /// Kann Neues auf diese Ebene?
    pub fn free(&self) -> bool {
        !self.hidden && !self.locked
    }
    /// Werden Teile dieser Ebene gefertigt?
    fn makes(&self) -> bool {
        !self.hidden && !self.off
    }
    /// Farbe der Ebene an Stelle `i`
    pub fn paint(&self, i: usize) -> [u8; 3] {
        let hex = if self.color.is_empty() { auto(i) } else { &self.color };
        let n = u32::from_str_radix(&hex[1..], 16).unwrap_or(0x3f7ff0);
        [(n >> 16) as u8, (n >> 8) as u8, n as u8]
    }
}

fn clean_color(v: Option<&Value>) -> String {
    let ok = |t: &&str| t.len() == 7 && t.starts_with('#') && t[1..].chars().all(|c| c.is_ascii_hexdigit());
    v.and_then(Value::as_str).filter(ok).map(str::to_ascii_lowercase).unwrap_or_default()
}

// ------------------------------------------------------------------ Merker an der Form

pub fn hidden(s: &Value) -> bool {
    truthy(s.get(HID))
}
/// auf einer ausgeblendeten oder gesperrten Zeichen-Ebene: kein Befehl darf die Form ändern (mit den Laser-Ebenen: laserview::frozen)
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
    !not_shown(s) && !crate::laserview::frozen(s)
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
        out.push(Layer { id: id.into(), name, hidden: on("hidden"), locked: on("locked"), off: on("off"), color: clean_color(l.get("color")), fade: Some(crate::laserview::clean_fade(l.get("opacity"))).filter(|v| *v < 100) });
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
        data.shift_remove(VIEW);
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
            if !l.color.is_empty() {
                o["color"] = json!(l.color);
            }
            if let Some(v) = l.fade.filter(|v| *v < 100) {
                o["opacity"] = json!(v);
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

/// gewählte Anzeige der Linien (eins aus VIEWS)
pub fn view(p: &Project) -> &'static str {
    let v = p.data.get(VIEW).and_then(Value::as_str).unwrap_or("");
    VIEWS.into_iter().find(|k| *k == v).unwrap_or(VIEWS[0])
}
pub fn set_view(p: &mut Project, v: &str) {
    if v == VIEWS[0] || of(p).is_empty() {
        p.data.shift_remove(VIEW);
    } else if VIEWS.contains(&v) {
        p.data.insert(VIEW.into(), json!(v));
    }
}

/// Linienfarben nach der Ebene: die Farbe der Bearbeitung wird ersetzt bzw. blasser. Nur Anzeige
#[derive(Clone, Default)]
pub struct Paint {
    colors: HashMap<String, [u8; 3]>,
    /// Ebenen mit weniger als voller Deckkraft (0–1)
    fades: HashMap<String, f32>,
    /// gewählte Ebene bei „andere blass“
    now: Option<String>,
}
impl Paint {
    pub fn of(p: &Project) -> Self {
        let list = of(p);
        let mut out = Paint { fades: list.iter().filter_map(|l| Some((l.id.clone(), f32::from(l.fade?) / 100.0))).collect(), ..Default::default() };
        match view(p) {
            "color" => out.colors = list.iter().enumerate().map(|(i, l)| (l.id.clone(), l.paint(i))).collect(),
            "focus" => out.now = target(p, &list).map(|l| l.id.clone()),
            _ => {}
        }
        out
    }
    /// Deckkraft der Ebene einer Form (0–1)
    pub fn fade(&self, s: &Value) -> f32 {
        if self.fades.is_empty() { 1.0 } else { self.fades.get(layer_id(s)).copied().unwrap_or(1.0) }
    }
    /// Farbe der Ebene einer Form, nur in der Anzeige „in den Farben der Ebenen“
    pub fn layer(&self, s: &Value) -> Option<[u8; 3]> {
        self.colors.get(layer_id(s)).copied()
    }
    /// `c` = Farbe ohne Ebenen; was grau ist (nicht im Auftrag), bleibt grau
    pub fn color(&self, s: &Value, c: [u8; 4]) -> [u8; 4] {
        let c = [c[0], c[1], c[2], crate::linelook::faded(c[3], f64::from(self.fade(s)))];
        if let Some(now) = &self.now {
            return if layer_id(s) == now { c } else { [c[0], c[1], c[2], (c[3] as f64 * 0.28).round() as u8] };
        }
        match self.colors.get(layer_id(s)) {
            Some(l) if c[..3] != crate::linelook::SKETCH[..3] => [l[0], l[1], l[2], c[3]],
            _ => c,
        }
    }
}

/// Deckkraft einer Ebene (Prozent). Nur Anzeige und deshalb kein Schritt, wie die Anzeige der Linien
pub fn set_fade(p: &mut Project, id: &str, v: u8) {
    let mut list = of(p);
    if let Some(l) = list.iter_mut().find(|l| l.id == id) {
        l.fade = Some(v).filter(|v| *v < 100);
        store(&mut p.data, &list);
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
    for (i, was) in before.iter().enumerate().filter(|(_, s)| crate::laserview::frozen(s)) {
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

/// nur diese Ebene zeigen (sie wird dabei auch entsperrt, damit Neues irgendwo hin kann)
pub fn only(list: &[Layer], id: &str) -> Vec<Layer> {
    list.iter().map(|l| Layer { hidden: l.id != id, locked: l.locked && l.id != id, ..l.clone() }).collect()
}
/// alle anderen sperren
pub fn lock_others(list: &[Layer], id: &str) -> Vec<Layer> {
    list.iter().map(|l| Layer { locked: l.id != id, hidden: l.hidden && l.id != id, ..l.clone() }).collect()
}
/// eine Stelle nach oben (`up`) oder unten; None = geht nicht weiter
pub fn shifted(list: &[Layer], id: &str, up: bool) -> Option<Vec<Layer>> {
    let i = list.iter().position(|l| l.id == id)?;
    let j = if up { i.checked_sub(1)? } else { i + 1 };
    let mut n = list.to_vec();
    if j >= n.len() {
        return None;
    }
    // die Farben gehören zur Ebene, nicht zur Stelle
    for (k, _) in list.iter().enumerate().filter(|(k, l)| (*k == i || *k == j) && l.color.is_empty()) {
        n[k].color = auto(k).into();
    }
    n.swap(i, j);
    Some(n)
}
/// Darf `from` in `to` aufgehen? Nicht, wenn dadurch Teile in den Auftrag kämen, die bisher nicht gefertigt werden
pub fn can_merge(list: &[Layer], from: &str, to: &str, n: usize) -> bool {
    let at = |id: &str| list.iter().find(|l| l.id == id);
    let (Some(a), Some(b)) = (at(from), at(to)) else { return false };
    from != to && (n == 0 || a.makes() || !b.makes()) && list.iter().any(|l| l.id != from && l.free())
}
/// alle Teile von `from` kommen auf `to`, `from` fällt weg. Gibt die neue Liste (für Editor::layer_step)
pub fn merge(p: &mut Project, from: &str, to: &str) -> Vec<Layer> {
    for s in p.beds.iter_mut().flatten().filter(|s| layer_id(s) == from) {
        s[ID] = json!(to);
    }
    of(p).into_iter().filter(|l| l.id != from).collect()
}
/// Ebene mit allen Teilen verdoppeln, die Kopie liegt genau darüber. Wird das Original gefertigt, wird es ausgeblendet: sonst
/// käme jede Linie zweimal in den Auftrag
pub fn double(p: &mut Project, id: &str, name: &str, seed: &mut u64) -> Vec<Layer> {
    let mut list = of(p);
    let Some(i) = list.iter().position(|l| l.id == id).filter(|_| list.len() < MAX) else { return list };
    let new = Layer { id: crate::edit::new_id(seed), name: clean_name(name), color: String::new(), ..list[i].clone() };
    for b in p.beds.iter_mut() {
        let src: Vec<Value> = b.iter().filter(|s| layer_id(s) == id && !is_keep_out(s)).cloned().collect();
        let mut copies = crate::editcmd::make_copies(&src, seed);
        copies.iter_mut().for_each(|s| s[ID] = json!(new.id));
        b.extend(copies);
    }
    list[i].hidden |= list[i].makes();
    list.insert(i + 1, new);
    list
}

/// Auswahl auf eine neue Ebene legen
pub fn from_sel(p: &mut Project, sel: &BTreeSet<usize>, first: &str, name: &str, seed: &mut u64) -> Vec<Layer> {
    let mut list = of(p);
    if list.is_empty() {
        list.push(Layer::new(crate::edit::new_id(seed), first.into()));
    }
    let id = crate::edit::new_id(seed);
    put(p.shapes_mut(), sel, &id);
    list.push(Layer::new(id, clean_name(name)));
    list
}

/// Zeichnung nach einer Eigenschaft aufteilen: `name` gibt je Teil (Bett, Stelle, Form) den Namen seiner Ebene. Was gesperrt,
/// ausgeblendet oder nur Zeichnung ist, bleibt, wo es ist. Ebenen, die dabei leer werden, fallen weg
pub fn split(p: &mut Project, first: &str, seed: &mut u64, name: impl Fn(usize, usize, &Value) -> Option<String>) -> Vec<Layer> {
    let mut list = of(p);
    if list.is_empty() {
        list.push(Layer::new(crate::edit::new_id(seed), first.into()));
    }
    let used = |p: &Project| p.beds.iter().flatten().map(|s| layer_id(s).to_string()).collect::<BTreeSet<String>>();
    let mut was = used(p);
    if was.remove("") {
        was.insert(list[0].id.clone());
    }
    for (b, bed) in p.beds.iter_mut().enumerate() {
        for (i, s) in bed.iter_mut().enumerate().filter(|(_, s)| !frozen(s) && !off(s) && !is_keep_out(s)) {
            let Some(name) = name(b, i, s).map(|n| clean_name(&n)).filter(|n| !n.is_empty()) else { continue };
            let id = match list.iter().find(|l| l.name == name && l.free() && !l.off) {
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
    }
    let now = used(p);
    for id in was {
        let rest = list.iter().filter(|l| l.id != id).any(Layer::free);
        if !now.contains(&id) && !(now.contains("") && list[0].id == id) && rest {
            list.retain(|l| l.id != id);
        }
    }
    list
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
    fn colours_only_change_the_picture() {
        let (mut p, _) = on_b(|l| l.color = "#112233".into());
        let c = [9, 8, 7, 255];
        let at = |p: &Project, i: usize, c| Paint::of(p).color(&p.shapes()[i], c);
        assert_eq!((view(&p), at(&p, 1, c)), ("mode", c));
        set_view(&mut p, "color");
        assert_eq!((at(&p, 0, c), at(&p, 1, c)), ([0x3f, 0x7f, 0xf0, 255], [0x11, 0x22, 0x33, 255]));
        assert_eq!(at(&p, 1, crate::linelook::SKETCH), crate::linelook::SKETCH, "grau bleibt grau");
        set_view(&mut p, "focus");
        assert_eq!((at(&p, 0, c), at(&p, 1, c)), (c, [9, 8, 7, 71]));
        let q = Project::parse(&p.to_text()).ok().unwrap();
        assert_eq!((view(&q), of(&q)[1].color.as_str()), ("focus", "#112233"));
        // zurück auf „nach Bearbeitung“: kein Feld mehr in der Datei; Unfug aus fremden Dateien zählt nicht
        set_view(&mut p, "mode");
        assert!(!p.to_text().contains("drawLayerView"));
        for bad in [json!("red"), json!("#12345"), json!("#12é45"), json!(3)] {
            assert_eq!(parse(Some(&json!([{ "id": "A", "name": "x", "color": bad }])))[0].color, "");
        }
        assert!(COLORS.iter().all(|c| clean_color(Some(&json!(c))) == *c));
    }

    #[test]
    fn show_only_one_lock_the_others_and_order() {
        let mut l = two();
        l[1].locked = true;
        l.push(Layer { off: true, ..Layer::new("C".into(), "Maß".into()) });
        let o = only(&l, "B");
        assert_eq!(o.iter().map(|l| (l.hidden, l.locked, l.off)).collect::<Vec<_>>(), [(true, false, false), (false, false, false), (true, false, true)]);
        let k = lock_others(&o, "A");
        assert_eq!(k.iter().map(|l| (l.hidden, l.locked)).collect::<Vec<_>>(), [(false, false), (false, true), (true, true)]);
        let up = shifted(&l, "B", true).unwrap();
        assert_eq!(up.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), ["B", "A", "C"]);
        // jede Ebene behält ihre Farbe
        assert_eq!((up[0].paint(0), up[1].paint(1), up[2].paint(2)), (l[1].paint(1), l[0].paint(0), l[2].paint(2)));
        assert!(shifted(&l, "A", true).is_none() && shifted(&l, "C", false).is_none());
    }

    #[test]
    fn merging_never_brings_parts_into_the_job() {
        let (mut p, mut e) = on_b(|_| {});
        e.layer_step(&mut p, |p, _| merge(p, "B", "A"));
        assert_eq!((of(&p).len(), counts(&p, &of(&p))), (1, vec![3]));
        assert!(e.undo(&mut p));
        assert_eq!(counts(&p, &of(&p)), [2, 1]);
        let mut l = two();
        assert!(can_merge(&l, "A", "B", 3) && !can_merge(&l, "A", "A", 3) && !can_merge(&l, "A", "Z", 3));
        l[1].off = true;
        assert!(!can_merge(&l, "B", "A", 1), "nur Zeichnung würde gefertigt");
        assert!(can_merge(&l, "B", "A", 0) && can_merge(&l, "A", "B", 1));
        l[1].hidden = true;
        assert!(!can_merge(&l, "A", "B", 1), "keine freie Ebene mehr");
    }

    #[test]
    fn a_doubled_layer_is_never_cut_twice() {
        let (mut p, mut e) = on_b(|_| {});
        e.layer_step(&mut p, |p, seed| double(p, "B", "Hilfe 2", seed));
        let l = of(&p);
        assert_eq!(l.iter().map(|l| (l.name.as_str(), l.hidden)).collect::<Vec<_>>(), [("Teil", false), ("Hilfe", true), ("Hilfe 2", false)]);
        assert_eq!((counts(&p, &l), p.shapes().len(), left_out(p.shapes())), (vec![2, 1, 1], 4, 1));
        assert_ne!(p.shapes()[3]["id"], "b");
        assert!(e.undo(&mut p));
        assert_eq!((p.shapes().len(), of(&p).len(), left_out(p.shapes())), (3, 2, 0));
        // „nur Zeichnung“ bleibt sichtbar, die Kopie auch nur Zeichnung
        let (mut p, mut e) = on_b(|l| l.off = true);
        e.layer_step(&mut p, |p, seed| double(p, "B", "Hilfe 2", seed));
        assert!(of(&p)[1..].iter().all(|l| l.off && !l.hidden));
    }

    #[test]
    fn a_drawing_is_split_by_a_property() {
        let mut p = proj(&["a", "b", "c", "d"]);
        let mut e = Editor::new(3);
        p.shapes_mut()[1]["millingMode"] = json!("drill");
        p.shapes_mut()[3]["millingMode"] = json!("drill");
        let by = |p: &mut Project, seed: &mut u64| split(p, "Ebene 1", seed, |_, _, s| Some(s["millingMode"].as_str().unwrap().into()));
        e.layer_step(&mut p, by);
        let l = of(&p);
        assert_eq!(l.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["outside", "drill"], "die leere erste fällt weg");
        assert_eq!(counts(&p, &l), [2, 2]);
        // noch einmal: nichts ändert sich, kein neuer Schritt
        let n = e.pos;
        e.layer_step(&mut p, by);
        assert_eq!((e.pos, of(&p)), (n, l.clone()));
        // Gesperrtes und „nur Zeichnung“ bleibt liegen
        let mut k = l.clone();
        k[1].off = true;
        e.set_layers(&mut p, &k);
        e.layer_step(&mut p, |p, seed| split(p, "Ebene 1", seed, |_, _, _| Some("alles".into())));
        assert_eq!(of(&p).iter().map(|l| (l.name.as_str(), l.off)).collect::<Vec<_>>(), [("drill", true), ("alles", false)]);
        e.jump(&mut p, 0);
        assert!(!p.to_text().contains("drawLayer"));
    }

    #[test]
    fn a_new_layer_from_the_selection_is_one_step() {
        let (mut p, mut e) = (proj(&["a", "b", "c"]), Editor::new(3));
        e.sel = [0, 2].into();
        let sel = e.sel.clone();
        e.layer_step(&mut p, |p, seed| from_sel(p, &sel, "Ebene 1", "Ebene 2", seed));
        assert_eq!((of(&p).len(), counts(&p, &of(&p)), e.pos), (2, vec![1, 2], 1));
        assert!(e.undo(&mut p) && !p.to_text().contains("drawLayer"));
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
