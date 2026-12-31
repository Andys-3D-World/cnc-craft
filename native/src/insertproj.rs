//! PROJEKT EINFÜGEN: die Formen eines Betts aus einer anderen .cncc-Datei in die offene Zeichnung holen, ohne sie zu ersetzen.
//!
//! Mit kommen die Werkzeuge, Laser-Ebenen und Plasma-Schnitte der Formen (projlib.rs) und die Variablen, die ihre Formeln
//! brauchen. Alles, womit Formen aufeinander zeigen (Gruppen, Maße, Bedingungen, Verknüpfungen, Muster, Generator-Läufe),
//! bekommt neue Kennungen: dieselbe Datei lässt sich mehrmals einfügen. Was auf eine Form zeigt, die nicht mitkommt, fällt weg.
//! Eine Variable, die es hier schon mit anderem Wert gibt, wird umbenannt – die Teile behalten ihre Maße.
//! Nicht mit kommen Bettgröße, Material, Hilfslinien und Maschinen-Einstellungen. Reine Rechnung bis auf das Fenster.
use crate::livevars::{self, Var, Vars};
use crate::patterns::ARR;
use crate::project::{Project, MM_TO_PX};
use crate::shapes::{self, Bounds};
use crate::theme;
use crate::{calc, App};
use eframe::egui::{self, RichText};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

/// Abstand zu dem, was schon da ist (mm): zwei Bahnen mit 6-mm-Fräser passen dazwischen
const GAP: f64 = 15.0;

// ------------------------------------------------------------------ Kennungen

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Kennungen in einer Skizzen-Bedingung: Schlüssel von `ns` und jedes Feld `id` darin
fn rename_con(v: &Value, map: &HashMap<String, String>) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.iter().map(|x| rename_con(x, map)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| match (k.as_str(), x) {
                    ("id", Value::String(s)) => (k.clone(), json!(map.get(s).unwrap_or(s))),
                    ("ns", Value::Object(n)) => (k.clone(), Value::Object(n.iter().map(|(i, c)| (map.get(i).unwrap_or(i).clone(), c.clone())).collect())),
                    _ => (k.clone(), rename_con(x, map)),
                })
                .collect(),
        ),
        _ => v.clone(),
    }
}

/// Liste an der Form filtern und ändern; leer = Feld weg
fn keep_list(s: &mut Value, key: &str, f: impl Fn(&Value) -> Option<Value>) {
    let Some(old) = s.get(key).and_then(Value::as_array) else { return };
    let new: Vec<Value> = old.iter().filter_map(f).collect();
    if new.is_empty() {
        s.as_object_mut().map(|o| o.shift_remove(key));
    } else {
        s[key] = Value::Array(new);
    }
}

/// Inseln einer Tasche (`islandFor`: Kennung oder Liste) auf die neuen Kennungen. None = keine davon ist dabei
pub fn island_of(v: &Value, map: &HashMap<String, String>) -> Option<Value> {
    match v {
        Value::Array(a) => Some(a.iter().filter_map(|v| map.get(v.as_str()?)).map(|n| json!(n)).collect::<Vec<_>>()).filter(|l| !l.is_empty()).map(Value::Array),
        v => v.as_str().and_then(|v| map.get(v)).map(|n| json!(n)),
    }
}

/// Kopien im selben Bett: Bezüge auf mitkopierte Formen zeigen auf deren Kopie. Der Abstand zu einer Form, die nicht
/// mitkopiert wurde, bleibt; eine Skizzen-Bedingung mit ihr nicht (sie würde an Kopie und Vorlage zugleich ziehen)
pub fn point_to_copies(s: &mut Value, map: &HashMap<String, String>) {
    if let Some(v) = s.get("islandFor").cloned() {
        if let Some(n) = island_of(&v, map) {
            s["islandFor"] = n;
        }
    }
    keep_list(s, "cons", |n| {
        let mut n = n.clone();
        if let Some(to) = map.get(text(&n, "ref")) {
            n["ref"] = json!(to);
        }
        Some(n)
    });
    keep_list(s, "gcons", |n| n.get("ns")?.as_object()?.keys().all(|k| map.contains_key(k)).then(|| rename_con(n, map)));
}

/// Kopien mit eigenen Kennungen; Bezüge untereinander bleiben, Bezüge nach außen fallen weg
pub fn fresh(list: &[Value], seed: &mut u64) -> Vec<Value> {
    let map: HashMap<String, String> = list.iter().filter_map(|s| s.get("id")?.as_str()).map(|id| (id.to_string(), crate::edit::new_id(seed))).collect();
    let mut sets: HashMap<String, String> = HashMap::new();
    let mut own = |kind: &str, id: &str, seed: &mut u64| sets.entry(format!("{kind}{id}")).or_insert_with(|| format!("{kind}{}", crate::edit::new_id(seed))).clone();
    let mut out: Vec<Value> = list
        .iter()
        .filter(|s| s.is_object())
        .map(|s| {
            let mut c = s.clone();
            let id = map.get(text(s, "id")).cloned().unwrap_or_else(|| crate::edit::new_id(seed));
            c["id"] = json!(id);
            let g = text(s, "groupId");
            if !g.is_empty() {
                c["groupId"] = json!(own("grp-", g, seed));
            }
            let g = s.get("gen").map_or("", |g| text(g, "id"));
            if !g.is_empty() {
                c["gen"]["id"] = json!(own("gen-", g, seed));
            }
            keep_list(&mut c, "cons", |n| {
                let mut n = n.clone();
                n["ref"] = json!(map.get(text(&n, "ref"))?);
                Some(n)
            });
            keep_list(&mut c, "gcons", |n| n.get("ns")?.as_object()?.keys().all(|k| map.contains_key(k)).then(|| rename_con(n, &map)));
            let o = c.as_object_mut().unwrap();
            // gehörte zum Ergebnis eines Knotengraphen oder 3D-Körpers der anderen Datei
            o.shift_remove("ngOut");
            o.shift_remove("from3d");
            match s.get("link").map(|l| map.get(text(l, "of"))) {
                Some(Some(of)) => o["link"]["of"] = json!(of),
                Some(None) => {
                    o.shift_remove("link");
                    o.shift_remove("linkFrame");
                }
                None => {}
            }
            let island = s.get("islandFor").and_then(|v| island_of(v, &map));
            match island {
                Some(v) => drop(o.insert("islandFor".into(), v)),
                None => drop(o.shift_remove("islandFor")),
            }
            c
        })
        .collect();
    crate::bodywin::rebind(&mut out, &|id| map.get(id).cloned(), &mut || crate::edit::new_id(seed));
    let from: Vec<Value> = list.iter().filter(|s| s.is_object()).cloned().collect();
    crate::patterns::recopy(&from, &mut out, seed);
    out
}

// ------------------------------------------------------------------ Variablen

/// Namen in einer Formel austauschen; Zahlen wie 2e5 bleiben ganz
pub fn rename(t: &str, map: &HashMap<String, String>) -> String {
    let c: Vec<char> = t.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < c.len() {
        let from = i;
        if c[i].is_ascii_digit() {
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' || c[i] == ',') {
                i += 1;
            }
            if matches!(c.get(i), Some('e' | 'E')) {
                let sign = usize::from(matches!(c.get(i + 1), Some('+' | '-')));
                if c.get(i + 1 + sign).is_some_and(char::is_ascii_digit) {
                    i += 1 + sign;
                    while c.get(i).is_some_and(char::is_ascii_digit) {
                        i += 1;
                    }
                }
            }
            out.extend(&c[from..i]);
        } else if c[i].is_alphabetic() || c[i] == '_' {
            while c.get(i).is_some_and(|x| x.is_alphanumeric() || *x == '_') {
                i += 1;
            }
            let w: String = c[from..i].iter().collect();
            out.push_str(map.get(&w.to_lowercase()).unwrap_or(&w));
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

/// Formeln einer Form ändern; None = Formel weg, das Maß bleibt
fn map_fx(s: &mut Value, f: &dyn Fn(&str) -> Option<String>) {
    for k in livevars::KEYS.iter().chain(&["depth"]) {
        let Some(t) = livevars::get(s, k).map(String::from) else { continue };
        match f(&t) {
            Some(n) => s[livevars::FX][*k] = json!(n),
            None => drop(livevars::drop_key(s, k)),
        }
    }
    for key in ["cons", "lineDims"] {
        for d in s.get_mut(key).and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
            let Some(t) = d.get(livevars::FX).and_then(Value::as_str) else { continue };
            match f(t) {
                Some(n) => drop(d.insert(livevars::FX.into(), json!(n))),
                None => drop(d.shift_remove(livevars::FX)),
            }
        }
    }
    let pat = s.get_mut(ARR).and_then(|a| a.get_mut("o")).and_then(|o| o.get_mut(livevars::FX)).and_then(Value::as_object_mut);
    if let Some(p) = pat {
        let new = p.iter().filter_map(|(k, t)| Some((k.clone(), json!(f(t.as_str()?)?)))).collect();
        *p = new;
    }
}
fn formulas(s: &Value) -> Vec<String> {
    let got = std::cell::RefCell::new(vec![]);
    map_fx(&mut s.clone(), &|t| {
        got.borrow_mut().push(t.to_string());
        Some(t.to_string())
    });
    got.into_inner()
}

#[derive(Debug, Default, PartialEq)]
pub struct VarsIn {
    /// Liste danach; None = nichts Neues
    pub list: Option<Vec<Var>>,
    /// umbenannt (alt, neu)
    pub renamed: Vec<(String, String)>,
}

/// Variablen, die die Formeln von `list` brauchen, zu den eigenen nehmen und die Formeln anpassen
pub fn take_vars(list: &mut [Value], own: &[Var], other: &[Var]) -> VarsIn {
    // alle gebrauchten Namen, auch über andere Variablen
    let mut need: BTreeSet<String> = BTreeSet::new();
    let mut todo: Vec<String> = list.iter().flat_map(|s| formulas(s)).flat_map(|t| livevars::names_in(&t)).collect();
    while let Some(n) = todo.pop() {
        if let Some(v) = other.iter().find(|v| v.name == n) {
            if need.insert(n) {
                todo.extend(livevars::names_in(&v.expr));
            }
        }
    }
    let (mine, theirs) = (Vars::new(own.to_vec()), Vars::new(other.to_vec()));
    let mut names: HashMap<String, String> = HashMap::new();
    let mut new: Vec<&Var> = vec![];
    for v in other.iter().filter(|v| need.contains(&v.name)) {
        match own.iter().find(|o| o.name == v.name) {
            Some(o) if o.expr == v.expr && mine.value(&o.name) == theirs.value(&v.name) => continue,
            Some(_) => {
                let taken = |n: &str| own.iter().chain(other).any(|q| q.name == n) || names.values().any(|q| q == n);
                let cut = |len: usize, i: usize| format!("{}_{i}", v.name.chars().take(len).collect::<String>());
                let free = (2..1000).flat_map(|i| [cut(usize::MAX, i), cut(12, i)]).find(|n| calc::name_ok(n) && !taken(n));
                names.insert(v.name.clone(), free.unwrap_or_default());
            }
            None => {}
        }
        new.push(v);
    }
    let full = own.len() + new.len() > livevars::MAX_VARS || names.values().any(String::is_empty);
    for s in list.iter_mut() {
        map_fx(s, &|t| (!full && livevars::names_in(t).iter().all(|n| need.contains(n))).then(|| rename(t, &names)));
    }
    if full || new.is_empty() {
        return VarsIn::default();
    }
    let mut all = own.to_vec();
    all.extend(new.iter().map(|v| Var { name: names.get(&v.name).unwrap_or(&v.name).clone(), expr: rename(&v.expr, &names) }));
    let mut renamed: Vec<_> = names.into_iter().collect();
    renamed.sort();
    VarsIn { list: Some(all), renamed }
}

// ------------------------------------------------------------------ Platz

/// Wohin damit (Verschiebung in Welt-Pixeln): an die alte Stelle, wenn dort nichts liegt, sonst neben, über, links von oder
/// unter die Zeichnung; passt nichts davon aufs Bett, an die alte Stelle
pub fn spot(there: &[Value], new: &[Value], bed: [f64; 2]) -> [f64; 2] {
    let Some(n) = shapes::group_bounds(new) else { return [0.0; 2] };
    let (bw, bh) = (bed[0] * MM_TO_PX, bed[1] * MM_TO_PX);
    let (w, h) = (n.max_x - n.min_x, n.max_y - n.min_y);
    // ins Bett schieben, wenn es hineinpasst
    let fit = |lo: f64, size: f64, max: f64| if size <= max { lo.clamp(0.0, max - size) } else { lo };
    let (x, y) = (fit(n.min_x, w, bw), fit(n.min_y, h, bh));
    let all: Vec<Bounds> = there.iter().filter_map(shapes::shape_bounds).collect();
    let free = |x: f64, y: f64| !all.iter().any(|b| b.min_x < x + w && b.max_x > x && b.min_y < y + h && b.max_y > y);
    let mut at = [x, y];
    if !free(x, y) {
        if let Some(t) = shapes::group_bounds(there) {
            let g = GAP * MM_TO_PX;
            let tries = [[t.max_x + g, y], [x, t.max_y + g], [t.min_x - g - w, y], [x, t.min_y - g - h]];
            let on_bed = |p: &[f64; 2]| p[0] >= 0.0 && p[1] >= 0.0 && p[0] + w <= bw && p[1] + h <= bh;
            at = tries.into_iter().find(|p| on_bed(p) && free(p[0], p[1])).unwrap_or(at);
        }
    }
    [at[0] - n.min_x, at[1] - n.min_y]
}

/// Rückseiten-Form so vorbereiten, dass sie nach dem Verschieben um `d` (wie alle Formen) wieder genau hinter ihrer
/// Vorderseite liegt: `from` = Wendung im eingefügten Projekt, `to` = Wendung hier
fn back_to(s: &mut Value, from: &crate::twosided::Setup, to: &crate::twosided::Setup, d: [f64; 2]) {
    let (a, b) = (crate::twosided::flip_line(&from.flip, &from.stock), crate::twosided::flip_line(&to.flip, &to.stock));
    let one = std::slice::from_mut(s);
    if a.0 == b.0 {
        // gleiche Wendung: nur verschieben, entlang der Wende-Richtung spiegelverkehrt
        let m = 2.0 * (b.1 - a.1) * MM_TO_PX;
        return shift(one, if a.0 { [m - 2.0 * d[0], 0.0] } else { [0.0, m - 2.0 * d[1]] });
    }
    crate::twowin::mirror_shape(&mut one[0], from);
    shift(one, d);
    crate::twowin::mirror_shape(&mut one[0], to);
    shift(one, [-d[0], -d[1]]);
}

/// Formen verschieben, samt Maßlinien und festgehaltenen Punkten
pub fn shift(list: &mut [Value], d: [f64; 2]) {
    if d == [0.0; 2] {
        return;
    }
    fn add(v: &mut Value, k: &str, d: f64) {
        if let Some(x) = v.get(k).and_then(Value::as_f64) {
            v[k] = json!(x + d);
        }
    }
    for s in list.iter_mut() {
        shapes::translate_shape(s, d[0], d[1]);
        for key in ["cons", "dims"] {
            for m in s.get_mut(key).and_then(Value::as_array_mut).into_iter().flatten() {
                let x = text(m, "axis") == "x";
                add(m, "pos", if x { d[1] } else { d[0] });
                add(m, "lastRef", if x { d[0] } else { d[1] });
            }
        }
        for g in s.get_mut("gcons").and_then(Value::as_array_mut).into_iter().flatten().filter(|g| text(g, "k") == "fix") {
            if let Some(at) = g.get_mut("at") {
                add(at, "x", d[0]);
                add(at, "y", d[1]);
            }
        }
    }
}

// ------------------------------------------------------------------ Fenster

pub struct Ask {
    path: PathBuf,
    pr: Project,
    /// gefüllte Betten (Nummer, Name, Formen)
    beds: Vec<(usize, String, usize)>,
    bed: usize,
    /// Import oder aufs Fenster gezogen: auch „Öffnen“ anbieten
    open: bool,
}

impl App {
    /// Befehl „Projekt einfügen“
    pub(crate) fn insert_dialog(&mut self) {
        if let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("nat.ins.title")).add_filter(self.tx.t("lb.projects"), &["cncc", "lbrn2", "lbrn"]).pick_file() {
            self.insert_path(p, false);
        }
    }

    /// Datei lesen; bei mehreren gefüllten Betten oder `open` erst fragen
    pub(crate) fn insert_path(&mut self, path: PathBuf, open: bool) {
        if crate::lbrnopen::is_file(&path.to_string_lossy()) && !self.lbrn.is_ready(&path) {
            return self.lbrn_start(path, crate::lbrnopen::Goal::Insert(open));
        }
        let Some(pr) = self.read_project(&path) else { return };
        let beds: Vec<(usize, String, usize)> = pr
            .infos()
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !pr.beds[*i].is_empty())
            .map(|(i, b)| (i, if b.name.is_empty() { self.tx.tv("bed.name", &[("n", (i + 1).to_string())]) } else { b.name }, pr.beds[i].len()))
            .collect();
        let Some(first) = beds.first().map(|b| b.0) else {
            if open {
                return self.open_path(path);
            }
            self.log(self.tx.t("nat.ins.empty"));
            return;
        };
        let bed = if beds.iter().any(|b| b.0 == pr.active) { pr.active } else { first };
        let ask = Ask { path, pr, beds, bed, open };
        if open || ask.beds.len() > 1 {
            self.ins_ask = Some(ask);
        } else {
            self.insert_run(ask);
        }
    }

    fn insert_run(&mut self, ask: Ask) {
        let Ask { path, mut pr, bed, .. } = ask;
        let other = livevars::parse(pr.data.get(livevars::VARS));
        pr.active = bed;
        let from = crate::twowin::bed_setup(&pr);
        let list = std::mem::take(&mut pr.beds[bed]);
        pr.beds = vec![list].into();
        pr.active = 0;
        if !self.lists_insert(&mut pr) {
            return;
        }
        let mut new = fresh(&pr.beds[0], &mut self.seed);
        let own = livevars::parse(self.project.data.get(livevars::VARS));
        let vars = take_vars(&mut new, &own, &other);
        let first = self.tx.tv("nat.dl.nth", &[("n", "1".into())]);
        let layers = crate::drawlayers::bring(&mut new, &crate::drawlayers::of(&pr), &crate::drawlayers::of(&self.project), &first, &mut self.seed);
        // zweiseitiges Bett: die Rückseite wandert zur Wendelinie hier; ohne sie hier lägen ihre Formen unsichtbar herum
        let (front, back): (Vec<Value>, Vec<Value>) = new.iter().cloned().partition(|s| !crate::project::on_back(s));
        let d = spot(self.project.shapes(), if front.is_empty() { &new } else { &front }, self.project.bed);
        if !back.is_empty() {
            match from.zip(self.two_active()) {
                Some((from, to)) => new.iter_mut().filter(|s| crate::project::on_back(s)).for_each(|s| back_to(s, &from, &to, d)),
                None => {
                    new.retain(|s| !crate::project::on_back(s));
                    self.log(self.tx.tv("nat.ins.noBack", &[("n", back.len().to_string())]));
                    if new.is_empty() {
                        return;
                    }
                }
            }
        }
        let n = new.len();
        self.ed.insert_set(&mut self.project, new, d, vars.list.as_deref(), layers.as_deref());
        self.refresh(false);
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.log(self.tx.tv("nat.ins.done", &[("name", name), ("n", n.to_string())]));
        self.read_notes();
        if !vars.renamed.is_empty() {
            let l: Vec<String> = vars.renamed.iter().map(|(a, b)| format!("{a} → {b}")).collect();
            self.log(self.tx.tv("nat.ins.renamed", &[("list", l.join(", "))]));
        }
    }

    pub(crate) fn insert_window(&mut self, ctx: &egui::Context) {
        let Some(ask) = &mut self.ins_ask else { return };
        let tx = &self.tx;
        let (mut open, mut go) = (true, None);
        let name = ask.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        theme::window(tx.t("nat.ins.title")).id(egui::Id::unique("insert-project")).open(&mut open).collapsible(false).resizable(false).default_width(430.0).show(ctx, |ui| {
            ui.label(RichText::new(name).strong());
            ui.add_space(4.0);
            if ask.beds.len() > 1 {
                ui.label(tx.t("nat.ins.pick"));
                for (i, name, n) in &ask.beds {
                    crate::controls::radio_value(ui, &mut ask.bed, *i, format!("{name} · {}", tx.tv("nat.ins.count", &[("n", n.to_string())])));
                }
                ui.add_space(4.0);
            }
            ui.label(RichText::new(tx.t("nat.ins.hint")).color(theme::MUTED));
            if ask.open {
                ui.label(RichText::new(tx.t("nat.ins.openHint")).color(theme::MUTED));
            }
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("nat.ins.run"), true, |ui| {
                if ask.open && crate::pagelook::button(ui, &tx.t("nat.ins.open"), false, false, true).clicked() {
                    go = Some(1);
                }
            });
            if c {
                go = Some(0);
            }
            if k {
                go = Some(2);
            }
        });
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
            go = Some(2);
        }
        if !open || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            go = Some(0);
        }
        let Some(go) = go else { return };
        let Some(ask) = self.ins_ask.take() else { return };
        match go {
            1 => {
                if crate::lbrnopen::is_file(&ask.path.to_string_lossy()) {
                    // schon gelesen: nicht noch einmal
                    let notes = self.take_notes();
                    self.lbrn.put(ask.path.clone(), ask.pr, notes);
                }
                self.open_path(ask.path);
            }
            2 => self.insert_run(ask),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    fn rect(id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
        json!({ "id": id, "type": "rect", "x": x, "y": y, "w": w, "h": h, "rotation": 0, "millingMode": "outside", "millingDepth": -2 })
    }
    fn var(n: &str, e: &str) -> Var {
        Var { name: n.into(), expr: e.into() }
    }

    #[test]
    fn references_inside_stay_and_references_outside_go() {
        let mut a = rect("a", 0.0, 0.0, 10.0, 10.0);
        a["groupId"] = json!("G");
        a["gen"] = json!({ "id": "R", "t": "box" });
        a["ngOut"] = json!("node");
        let mut b = rect("b", 20.0, 0.0, 10.0, 10.0);
        b["groupId"] = json!("G");
        b["cons"] = json!([{ "axis": "x", "ref": "a", "value": 5 }, { "axis": "y", "ref": "gone", "value": 5 }]);
        b["gcons"] = json!([
            { "k": "coin", "p": { "id": "a", "i": 0 }, "q": { "id": "b", "i": 1 }, "ns": { "a": 4, "b": 4 } },
            { "k": "coin", "p": { "id": "gone", "i": 0 }, "q": { "id": "b", "i": 1 }, "ns": { "gone": 4, "b": 4 } }
        ]);
        b["islandFor"] = json!(["a", "gone"]);
        let mut c = rect("c", 40.0, 0.0, 10.0, 10.0);
        c["link"] = json!({ "of": "a", "m": [1, 0, 0, 1, 40, 0] });
        c["islandFor"] = json!("gone");
        let mut d = rect("d", 60.0, 0.0, 10.0, 10.0);
        d["link"] = json!({ "of": "gone", "m": [1, 0, 0, 1, 40, 0] });
        let mut seed = 7;
        let l = fresh(&[a, b, c, d], &mut seed);
        let id = |i: usize| l[i]["id"].as_str().unwrap();
        assert!(!["a", "b", "c", "d"].contains(&id(0)) && id(0) != id(1));
        assert_eq!(l[0]["groupId"], l[1]["groupId"]);
        assert!(l[0]["groupId"] != "G" && l[0]["gen"]["id"] != "R" && l[0].get("ngOut").is_none());
        assert_eq!(l[1]["cons"].as_array().unwrap().len(), 1);
        assert_eq!(l[1]["cons"][0]["ref"], id(0));
        assert_eq!(l[1]["gcons"], json!([{ "k": "coin", "p": { "id": id(0), "i": 0 }, "q": { "id": id(1), "i": 1 }, "ns": { id(0): 4, id(1): 4 } }]));
        assert_eq!(l[1]["islandFor"], json!([id(0)]));
        assert!(l[2]["link"]["of"] == id(0) && l[2].get("islandFor").is_none() && l[3].get("link").is_none());
    }

    #[test]
    fn names_change_as_whole_words() {
        let map = HashMap::from([("b".to_string(), "b_2".to_string()), ("e5".to_string(), "x".to_string())]);
        assert_eq!(rename("B/2 - breite + 2e5 + min(b, 3in) + b_1", &map), "b_2/2 - breite + 2e5 + min(b_2, 3in) + b_1");
    }

    #[test]
    fn variables_come_along_and_keep_their_values() {
        let mut s = rect("a", 0.0, 0.0, 100.0, 40.0);
        s["fx"] = json!({ "w": "breite/2", "h": "hoehe", "x": "fehlt*2" });
        s["lineDims"] = json!([{ "i": 0, "j": 1, "fx": "rand" }]);
        s[ARR] = json!({ "id": "P", "o": { "kind": "grid", "fx": { "cols": "breite/50" } } });
        let other = [var("breite", "rand*10"), var("rand", "10"), var("hoehe", "20"), var("unbenutzt", "1")];
        // same name with the same value is shared, another value gets a new name, unused ones stay behind
        let own = [var("rand", "3"), var("hoehe", "20"), var("fehlt", "4")];
        let mut l = [s];
        let r = take_vars(&mut l, &own, &other);
        let all = r.list.unwrap();
        assert_eq!(r.renamed, [("rand".to_string(), "rand_2".to_string())]);
        assert_eq!(all[3..], [var("breite", "rand_2*10"), var("rand_2", "10")]);
        assert_eq!(l[0]["fx"], json!({ "w": "breite/2", "h": "hoehe" }));
        assert_eq!(l[0]["lineDims"][0]["fx"], "rand_2");
        assert_eq!(l[0][ARR]["o"]["fx"]["cols"], "breite/50");
        let v = Vars::new(all);
        assert_eq!((v.eval("breite/2"), v.eval("rand")), (Ok(50.0), Ok(3.0)));
        // no room for more variables: the sizes stay, the formulas go
        let many: Vec<Var> = (0..livevars::MAX_VARS).map(|i| var(&format!("v{i}"), "1")).collect();
        let mut l = [rect("a", 0.0, 0.0, 100.0, 40.0)];
        l[0]["fx"] = json!({ "w": "rand" });
        assert_eq!(take_vars(&mut l, &many, &other), VarsIn::default());
        assert!(l[0].get("fx").is_none());
    }

    #[test]
    fn finds_a_free_place() {
        let new = [rect("n", 20.0, 20.0, 100.0, 60.0)];
        let bed = [200.0, 100.0];
        assert_eq!(spot(&[], &new, bed), [0.0, 0.0]);
        // nothing in the way: the old place
        assert_eq!(spot(&[rect("a", 200.0, 20.0, 50.0, 50.0)], &new, bed), [0.0, 0.0]);
        // occupied: to the right, then above, otherwise where it was
        assert_eq!(spot(&[rect("a", 0.0, 0.0, 100.0, 50.0)], &new, bed), [110.0, 0.0]);
        assert_eq!(spot(&[rect("a", 0.0, 0.0, 390.0, 50.0)], &new, bed), [0.0, 60.0]);
        assert_eq!(spot(&[rect("a", 0.0, 0.0, 390.0, 190.0)], &new, bed), [0.0, 0.0]);
        // a file with a larger bed: back onto this one
        assert_eq!(spot(&[], &[rect("n", 900.0, 20.0, 100.0, 60.0)], bed), [-600.0, 0.0]);
    }

    /// Einfügen ist ein Schritt: Formen und Variablen kommen zusammen und gehen zusammen
    #[test]
    fn one_step_with_the_variables() {
        let mut p = Project::empty();
        let mut ed = Editor::new(1);
        ed.add(&mut p, vec![rect("a", 0.0, 0.0, 100.0, 50.0)]);
        let was = p.data.clone();
        let mut new = vec![rect("n", 20.0, 20.0, 100.0, 60.0)];
        new[0]["fx"] = json!({ "w": "breite" });
        ed.insert_set(&mut p, new, [100.0, 0.0], Some(&[var("breite", "50")]), None);
        assert_eq!((p.shapes().len(), ed.sel.iter().copied().collect::<Vec<_>>()), (2, vec![1]));
        assert_eq!((p.shapes()[1]["x"].as_f64(), &p.shapes()[1]["fx"]["w"]), (Some(120.0), &json!("breite")));
        assert!(p.data.contains_key(livevars::VARS));
        ed.undo(&mut p);
        assert!(p.shapes().len() == 1 && p.data == was);
        ed.redo(&mut p);
        assert!(p.shapes().len() == 2 && p.data.contains_key(livevars::VARS));
    }

    /// Muster, gedrehte verknüpfte Kopie, Maß und fester Punkt: nach dem Verschieben alles wie vorher, nur woanders
    #[test]
    fn patterns_links_and_dimensions_survive_the_move() {
        let mut seed = 3;
        let mut q = Project::empty();
        let mut ed = Editor::new(5);
        ed.add(&mut q, vec![rect("a", 20.0, 20.0, 20.0, 10.0)]);
        let o = crate::editcmd::ArrayOpts { kind: "polar".into(), cols: 1.0, rows: 1.0, spacing: "pitch".into(), gap_x: 0.0, gap_y: 0.0, count: 4.0, total: 360.0, rotate: true, cx: 40.0, cy: 40.0 };
        ed.change(&mut q, |l, sel, seed| drop(crate::patterns::create(l, sel, seed, &o)));
        ed.add(&mut q, vec![rect("z", 200.0, 20.0, 30.0, 10.0)]);
        ed.change(&mut q, |l, sel, seed| drop(crate::linked::duplicate_linked(l, sel, seed)));
        ed.transform(&mut q, "rotateLeft");
        let z = q.shapes().iter().position(|s| s["id"] == "z").unwrap();
        q.shapes_mut()[z]["cons"] = json!([{ "axis": "x", "ref": "a", "rk": "l", "ok": "l", "value": 180.0, "pos": -10.0, "lastRef": 20.0 }]);
        let file = q.shapes().to_vec();
        assert!(file.len() == 6 && file[5].get("link").is_some());

        let mut p = Project::empty();
        let mut ed = Editor::new(9);
        ed.add(&mut p, vec![rect("a", 0.0, 0.0, 300.0, 5.0)]);
        ed.insert_set(&mut p, fresh(&file, &mut seed), [40.0, 60.0], None, None);
        assert!(ed.notes.is_empty(), "{:?}", ed.notes);
        crate::measure::solve(p.shapes_mut());
        let got = &p.shapes()[1..];
        assert_eq!(got.len(), file.len());
        for (a, b) in file.iter().zip(got) {
            let (a, b) = (shapes::shape_bounds(a).unwrap(), shapes::shape_bounds(b).unwrap());
            let d = [b.min_x - a.min_x - 40.0, b.max_x - a.max_x - 40.0, b.min_y - a.min_y - 60.0, b.max_y - a.max_y - 60.0];
            assert!(d.iter().all(|d| d.abs() < 1e-6), "{d:?}");
        }
        assert_eq!((got[z]["cons"][0]["pos"].as_f64(), got[z]["cons"][0]["value"].as_f64()), (Some(50.0), Some(180.0)));
        // still a pattern of its own and still linked
        assert_eq!(got.iter().filter(|s| s.get(ARR).is_some()).count(), 4);
        assert_eq!(got[5]["link"]["of"], got[z]["id"]);
        // the pattern still follows: move its centre by moving the whole pattern
        let mut fix = [json!({ "id": "f", "type": "circle", "x": 0, "y": 0, "w": 5, "h": 5, "gcons": [{ "k": "fix", "p": { "id": "f", "i": 0 }, "at": { "x": 1, "y": 2 }, "ns": { "f": -1 } }] })];
        shift(&mut fix, [10.0, 20.0]);
        assert_eq!(fix[0]["gcons"][0]["at"], json!({ "x": 11.0, "y": 22.0 }));
    }

    /// Zweiseitiges Bett einfügen: Eine Bohrung von hinten liegt danach wieder genau hinter der von vorn
    #[test]
    fn the_back_side_stays_behind_the_front() {
        use crate::twosided::{Setup, StockRect};
        let setup = |flip: &str, x: f64, w: f64| Setup {
            on: true,
            flip: flip.into(),
            stock: StockRect { x, y: 30.0, w, h: 120.0 },
            thickness: 18.0,
            z_ref: "top".into(),
            pins_on: false,
            pin_dia: 6.0,
            pin_depth: 5.0,
            pins: vec![],
            pins_auto: true,
            pin_tool_id: None,
        };
        let hole = |x: f64, y: f64| json!({ "id": "h", "type": "circle", "x": x * MM_TO_PX, "y": y * MM_TO_PX, "w": 9.0, "h": 9.0, "millingMode": "drill" });
        let mid = |s: &Value| {
            let b = shapes::shape_bounds(s).unwrap();
            [(b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0]
        };
        for (a, b) in [("lr", "lr"), ("fb", "fb"), ("lr", "fb"), ("fb", "lr")] {
            let (from, to) = (setup(a, 20.0, 200.0), setup(b, 55.0, 90.0));
            let d = [12.0 * MM_TO_PX, -7.0 * MM_TO_PX];
            let mut front = hole(63.0, 41.0);
            let mut back = front.clone();
            crate::twowin::mirror_shape(&mut back, &from);
            back_to(&mut back, &from, &to, d);
            shift(std::slice::from_mut(&mut back), d);
            shift(std::slice::from_mut(&mut front), d);
            crate::twowin::mirror_shape(&mut back, &to);
            let (f, b) = (mid(&front), mid(&back));
            assert!((f[0] - b[0]).abs() < 1e-6 && (f[1] - b[1]).abs() < 1e-6, "{a}: {f:?} {b:?}");
        }
    }

    /// Ein 3D-Körper bringt seine Schritte mit: Sie zeigen auf die neuen Kennungen, nicht auf Formen der alten Datei
    #[test]
    fn the_steps_of_a_body_come_along() {
        let mut a = rect("a", 0.0, 0.0, 10.0, 10.0);
        a["feat3d"] = json!([{ "id": "f1", "profile": ["a", "b"] }, { "id": "f2", "profile": ["gone"] }]);
        let l = [a, rect("b", 2.0, 2.0, 5.0, 5.0)];
        let mut seed = 3;
        for new in [fresh(&l, &mut seed), crate::editcmd::make_copies(&l, &mut seed)] {
            assert_eq!(new[0]["feat3d"].as_array().unwrap().len(), 1);
            assert_eq!(new[0]["feat3d"][0]["profile"], json!([new[0]["id"], new[1]["id"]]));
            assert!(new[0]["feat3d"][0]["id"] != "f1" && new[1].get("feat3d").is_none());
        }
    }

    #[test]
    fn texts_in_every_language() {
        for (lang, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(lang);
            for k in ["title", "pick", "count", "hint", "openHint", "open", "run", "done", "empty", "renamed", "noBack"] {
                assert!(tx.has(&format!("nat.ins.{k}")), "{lang}: {k}");
            }
        }
    }
}
