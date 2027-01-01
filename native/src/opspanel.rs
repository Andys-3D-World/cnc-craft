//! WEITERE BEARBEITUNGEN JE FORM UND „WERKZEUGE ZUWEISEN“ WIE IN DER APP (src-ui/opsh.rs Liste, src-ui/opsw.rs Klicks,
//! src-ui/jobw.rs Zeilen, src-ui/jobdlg.rs Fenster): erste Zeile = die Form selbst, darunter die weiteren (`shape.ops`)
//! mit Art, Werkzeug, Tiefe bzw. Fasenbreite, Gewinde, Senkung (Schraube), Fräsrichtung; ✕ entfernen, ＋ hinzufügen,
//! „Gilt für“ (nur die Formen einer Art). Gelesen wird wie `read_rows` in opsw.rs: Felder, die bei der angezeigten Art
//! nicht zu sehen sind, behalten ihren bisherigen Wert; dieselben Grenzen und Ersatzwerte. Jede Änderung ist ein
//! Rückgängig-Schritt. Bereinigt (für Anzeige und G-Code) wird mit milljob.rs `ops_of` wie in der App.
use crate::edit::Editor;
use crate::jsmath::{js_num, js_round};
use crate::rpanel::{combo, jn, parse_float, row, text_in, tool_label};
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{BORDER, MUTED, TEXT};
use crate::{libdata, App};
use eframe::egui::{self, vec2, RichText};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::BTreeSet;

/// Arten der Bearbeitungen (milljob.rs OP_KINDS, opsh.rs)
pub const OP_KINDS: [&str; 12] = ["outside", "inside", "pocket", "on-line", "vcarve", "drill", "chamfer", "roundover", "tslot", "thread", "face", "cbore"];
/// Senkungen für Zylinderkopfschrauben (DIN 912): Name, Ø nach DIN 974-1 Reihe 1, Tiefe = Kopfhöhe + 0,4 mm Luft (opsh.rs)
pub const SCREWS: [(&str, f64, f64); 7] = [("M3", 6.5, 3.4), ("M4", 8.0, 4.4), ("M5", 10.0, 5.4), ("M6", 11.0, 6.4), ("M8", 15.0, 8.4), ("M10", 18.0, 10.4), ("M12", 20.0, 12.4)];
/// Arten, bei denen die Fräsrichtung etwas bedeutet (Gewinde läuft immer im Gleichlauf)
const DIR_KINDS: [&str; 5] = ["outside", "inside", "pocket", "chamfer", "roundover"];
const KEEP: &str = "__keep__";

// ------------------------------------------------------------------ Rechnung (ohne Fenster, getestet)

fn mode_of(s: &Value) -> String {
    match s.get("millingMode") {
        Some(Value::String(m)) if !m.is_empty() => m.clone(),
        _ => "outside".into(),
    }
}
/// Formen ohne Bilder und Sperrzonen (opsh.rs `selected`, opsw.rs `usable`)
fn usable(s: &Value) -> bool {
    s.get("type").and_then(Value::as_str) != Some("image") && !truthy(s.get("keepOut"))
}
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
/// `String(v)` eines Feldwerts (fehlt = "undefined")
fn jstr(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Number(n)) => js_num(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(x) => x.to_string(),
    }
}

/// ausgewählte Formen (Nummern in Reihenfolge der Zeichnung), ohne Bilder und Sperrzonen
pub fn selected(shapes: &[Value], sel: &BTreeSet<usize>) -> Vec<usize> {
    sel.iter().copied().filter(|&i| shapes.get(i).is_some_and(usable)).collect()
}
/// Arten in der Auswahl mit Anzahl (in Reihenfolge des ersten Auftretens)
/// `sel`: Stelle und wie viele Formen es davon gibt
pub fn kinds_of(shapes: &[Value], sel: &[(usize, usize)]) -> Vec<(String, usize)> {
    let mut kinds: Vec<(String, usize)> = vec![];
    for &(i, n) in sel {
        let m = mode_of(&shapes[i]);
        match kinds.iter_mut().find(|k| k.0 == m) {
            Some(k) => k.1 += n,
            None => kinds.push((m, n)),
        }
    }
    kinds
}
/// Formen, für die Änderungen gelten: „Gilt für“ eine Art (gibt es keine davon, alle)
pub fn targets(shapes: &[Value], sel: &BTreeSet<usize>, for_kind: &str) -> Vec<usize> {
    let s = selected(shapes, sel);
    let only: Vec<usize> = s.iter().copied().filter(|&i| mode_of(&shapes[i]) == for_kind).collect();
    if for_kind != "all" && !only.is_empty() {
        only
    } else {
        s
    }
}
/// weitere Bearbeitungen einer Form, bereinigt (extraOps = milljob.rs ops_of)
pub fn extra_ops(s: &Value) -> Vec<Value> {
    crate::milljob::ops_of(&json!({ "ops": s.get("ops").cloned().unwrap_or(Value::Null) })).as_array().cloned().unwrap_or_default()
}

/// eine Zeile, wie das Fenster sie zeigt (Werte der Felder als Text)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowIn {
    /// angezeigte Art (welche Felder es gibt)
    pub shown: String,
    pub kind: String,
    pub tool: String,
    pub depth: String,
    pub cw: String,
    pub td: String,
    pub tp: String,
    pub tn: String,
    pub cd: String,
    pub dir: String,
    pub left: bool,
    pub spring: bool,
    /// T-Nut: wo der Fräser hinein- und hinauskommt
    pub slot_in: String,
}

/// Zeile aus einer bereinigten Bearbeitung (opsh.rs): Werkzeug nur, wenn es in der Liste steht
pub fn display(o: &Value, tool_ids: &[String]) -> RowIn {
    let or = |k: &str, d: f64| if truthy(o.get(k)) { jstr(o.get(k)) } else { js_num(d) };
    let kind = o.get("kind").and_then(Value::as_str).unwrap_or("").to_string();
    let tool = o.get("toolId").and_then(Value::as_str).filter(|id| tool_ids.iter().any(|t| t == id)).unwrap_or("").to_string();
    let dir = match o.get("millDir").and_then(Value::as_str) {
        Some(d @ ("climb" | "conventional")) => d.to_string(),
        _ => String::new(),
    };
    // Zahlenfelder: ein Text, der keine Zahl ist („undefined“), bleibt leer
    let num = |s: String| if parse_float(&s).is_finite() { s } else { String::new() };
    RowIn {
        shown: kind.clone(),
        kind,
        tool,
        depth: num(jstr(o.get("depth"))),
        cw: num(jstr(o.get("chamferW"))),
        td: or("threadD", 0.0),
        tp: or("threadPitch", 0.0),
        tn: or("threadPasses", 1.0),
        cd: num(jstr(o.get("cboreD"))),
        dir,
        left: truthy(o.get("threadLeft")),
        spring: truthy(o.get("threadSpring")),
        slot_in: crate::tslot::Way::read(o.get("slotIn")).to_string(),
    }
}

/// eine Zeile lesen (opsw.rs read_rows): Felder der angezeigten Art; sonst bleibt der bisherige Wert (`prev`)
pub fn read_row(r: &RowIn, prev: &Value) -> Value {
    let shown = r.shown.as_str();
    // Fase und runde Kante haben kein Tiefenfeld: die Tiefe ergibt sich aus dem Fräser
    let has_depth = !matches!(shown, "chamfer" | "roundover");
    let pf = |on: bool, s: &str| if on { parse_float(s) } else { f64::NAN };
    let p = |k: &str| prev.get(k).filter(|v| !v.is_null()).cloned();
    let kind = if r.kind.is_empty() { "chamfer".to_string() } else { r.kind.clone() };
    let depth = pf(has_depth, &r.depth);
    let cw = pf(shown == "chamfer", &r.cw);
    let (td, tp, tn) = (pf(shown == "thread", &r.td), pf(shown == "thread", &r.tp), pf(shown == "thread", &r.tn));
    let cd = pf(shown == "cbore", &r.cd);
    let mut o = Map::new();
    o.insert("kind".into(), json!(kind));
    if !r.tool.is_empty() {
        o.insert("toolId".into(), json!(r.tool));
    }
    o.insert("depth".into(), if depth.is_finite() { jn(0f64.min(depth)) } else { p("depth").unwrap_or(json!(-1)) });
    o.insert("chamferW".into(), if cw.is_finite() && cw > 0.0 { jn(cw) } else { p("chamferW").unwrap_or(json!(1)) });
    let dir = if DIR_KINDS.contains(&kind.as_str()) {
        let v = if DIR_KINDS.contains(&shown) { r.dir.as_str() } else { "" };
        (v == "climb" || v == "conventional").then(|| json!(v))
    } else {
        p("millDir")
    };
    if let Some(d) = dir {
        o.insert("millDir".into(), d);
    }
    if kind == "thread" {
        let th = shown == "thread";
        o.insert("threadD".into(), if td.is_finite() && td >= 0.0 { jn(td) } else { p("threadD").unwrap_or(json!(0)) });
        o.insert("threadLeft".into(), if th { json!(r.left) } else { p("threadLeft").unwrap_or(json!(false)) });
        o.insert("threadPitch".into(), if tp.is_finite() && tp >= 0.0 { jn(tp) } else { p("threadPitch").unwrap_or(json!(0)) });
        o.insert("threadPasses".into(), if tn.is_finite() && tn >= 1.0 { jn(10f64.min(js_round(tn))) } else { p("threadPasses").unwrap_or(json!(1)) });
        o.insert("threadSpring".into(), if th { json!(r.spring) } else { p("threadSpring").unwrap_or(json!(false)) });
    }
    if kind == "tslot" {
        let v = if shown == "tslot" { Some(json!(r.slot_in)) } else { p("slotIn") };
        o.insert("slotIn".into(), json!(crate::tslot::Way::read(v.as_ref())));
    }
    if kind == "cbore" {
        o.insert("cboreD".into(), if cd.is_finite() && cd > 0.0 { jn(cd) } else { p("cboreD").unwrap_or(jn(SCREWS[2].1)) });
    }
    Value::Object(o)
}
/// Werkzeug für „Kante abrunden“: None = das jetzige passt schon (oder es gibt keinen Abrundfräser), sonst der erste passende
fn round_tool(tools: &[Value], now: &str, active: Option<usize>) -> Option<String> {
    fit_tool(tools, now, active, |t| crate::roundbit::RoundBit::of(t).is_some())
}
/// dasselbe für „T-Nut / Schlüsselloch“
fn slot_tool(tools: &[Value], now: &str, active: Option<usize>) -> Option<String> {
    fit_tool(tools, now, active, |t| crate::tslot::Bit::of(t).is_some())
}
fn fit_tool(tools: &[Value], now: &str, active: Option<usize>, fits: fn(&Value) -> bool) -> Option<String> {
    let cur = tools.iter().find(|t| libdata::id_of(t) == now).or_else(|| active.and_then(|k| tools.get(k)));
    if cur.is_some_and(fits) {
        return None;
    }
    tools.iter().find(|t| fits(t)).map(|t| libdata::id_of(t).to_string())
}
/// Auswahl „Einfahren“ der T-Nut
pub(crate) fn slot_opts(tx: &Texts) -> Vec<(String, String)> {
    crate::tslot::Way::ALL.iter().map(|w| (w.0.to_string(), tx.t(&format!("ops.slotIn.{}", w.0)))).collect()
}
/// Was dieser Fräser bei dieser Tiefe macht, oder warum es nicht geht
pub(crate) fn slot_note(ui: &mut egui::Ui, tx: &Texts, tool: Option<&Value>, depth: f64) {
    let mm = |v: f64| crate::unitfld::fmt_len_u(v, 2.0);
    let (text, col) = match tool.and_then(crate::tslot::Bit::of) {
        None => (tx.t("ops.slotPick"), theme::WARNING),
        Some(b) => {
            let v = [("h", mm(b.head)), ("k", mm(b.neck)), ("t", mm(b.lip(depth).max(0.0))), ("min", mm(b.h + crate::tslot::MIN_LIP)), ("max", mm(b.reach))];
            let v: Vec<(&str, String)> = v.into_iter().collect();
            match b.problem(depth).filter(|_| depth.is_finite()) {
                None => (tx.tv("ops.slotInfo", &v), MUTED),
                Some("Shallow") => (tx.tv("ops.slotShallow", &v), theme::WARNING),
                Some(_) => (tx.tv("ops.slotDeep", &v), theme::WARNING),
            }
        }
    };
    ui.add(egui::Label::new(RichText::new(text).font(theme::font(9.2, W::Regular)).color(col)).wrap());
}
/// alle Zeilen lesen (bisherige Werte = Bearbeitungen der ersten Ziel-Form)
pub fn read_rows(rows: &[RowIn], prev: &[Value]) -> Vec<Value> {
    rows.iter().enumerate().map(|(i, r)| read_row(r, prev.get(i).unwrap_or(&Value::Null))).collect()
}

/// Bearbeitungen auf die Ziel-Formen übertragen (jede eine eigene Kopie; leer = Feld weg)
pub fn apply(shapes: &mut [Value], tg: &[usize], ops: &[Value]) {
    for &i in tg {
        let Some(o) = shapes.get_mut(i).and_then(Value::as_object_mut) else { continue };
        if ops.is_empty() {
            o.shift_remove("ops");
        } else {
            o.insert("ops".into(), Value::Array(ops.to_vec()));
        }
    }
}

/// was in der Liste passiert
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// ein Feld geändert (Zeilen so, wie sie jetzt dastehen)
    Change,
    /// Schraube gewählt: Ø und Tiefe eintragen
    Screw(usize, String),
    /// Art auf „Senkung“ gestellt: Ø und Tiefe für M5
    Cbore(usize),
    Del(usize),
    Add,
}

/// Klick oder Änderung wie opsw.rs; None = nichts ändern
pub fn act(shapes: &[Value], tg: &[usize], rows: &[RowIn], a: &Act) -> Option<Vec<Value>> {
    let s0 = shapes.get(*tg.first()?)?;
    let prev = extra_ops(s0);
    let mut ops = read_rows(rows, &prev);
    match a {
        Act::Change => {}
        Act::Screw(i, name) => {
            let x = SCREWS.iter().find(|c| c.0 == name)?;
            let o = ops.get_mut(*i)?;
            o["cboreD"] = jn(x.1);
            o["depth"] = jn(-x.2);
        }
        Act::Cbore(i) => {
            if let Some(o) = ops.get_mut(*i) {
                o["cboreD"] = jn(SCREWS[2].1);
                o["depth"] = jn(-SCREWS[2].2);
            }
        }
        Act::Del(i) => {
            if *i < ops.len() {
                ops.remove(*i);
            }
        }
        Act::Add => {
            // Vorschlag: Fase an der Kante, Tiefe wie die Form
            let d = s0.get("millingDepth").filter(|v| v.is_number()).cloned().unwrap_or(json!(-2));
            ops.push(json!({ "kind": "chamfer", "depth": d, "chamferW": 1 }));
        }
    }
    Some(ops)
}

/// „Werkzeuge zuweisen“: Formen (Auswahl, sonst alle) und wie oft jede Art vorkommt (erste + weitere Bearbeitungen)
pub fn assign_scope(shapes: &[Value], sel: &BTreeSet<usize>) -> (Vec<usize>, bool, Vec<(String, usize)>) {
    let chosen: Vec<usize> = sel.iter().copied().filter(|&i| shapes.get(i).is_some_and(usable)).collect();
    let has_sel = !chosen.is_empty();
    let scope: Vec<usize> = if has_sel { chosen } else { (0..shapes.len()).filter(|&i| usable(&shapes[i])).collect() };
    let mut count: Vec<(String, usize)> = vec![];
    let mut add = |k: String| match count.iter_mut().find(|(x, _)| *x == k) {
        Some(c) => c.1 += 1,
        None => count.push((k, 1)),
    };
    for &i in &scope {
        add(mode_of(&shapes[i]));
        for o in extra_ops(&shapes[i]) {
            add(o.get("kind").and_then(Value::as_str).unwrap_or("").to_string());
        }
    }
    let kinds = OP_KINDS.iter().filter_map(|k| count.iter().find(|(x, _)| x == k).cloned()).collect();
    (scope, has_sel, kinds)
}
/// Werkzeuge übernehmen: `pick` = (Art, Werkzeug-Kennung oder "" = Standard); gibt die Zahl der Änderungen
pub fn assign(shapes: &mut [Value], scope: &[usize], pick: &[(String, String)], known: &dyn Fn(&str) -> bool) -> usize {
    let find = |k: &str| pick.iter().rev().find(|(x, _)| x == k).map(|p| p.1.clone());
    let mut n = 0;
    let mut set_tool = |o: &mut Map<String, Value>, id: &str| {
        if !id.is_empty() && known(id) {
            o.insert("toolId".into(), json!(id));
        } else {
            o.shift_remove("toolId");
        }
        n += 1;
    };
    for &i in scope {
        let Some(s) = shapes.get_mut(i) else { continue };
        if let Some(id) = find(&mode_of(s)) {
            if let Some(o) = s.as_object_mut() {
                set_tool(o, &id);
            }
        }
        if let Some(Value::Array(list)) = s.get_mut("ops") {
            for o in list.iter_mut() {
                let k = o.get("kind").map(|v| jstr(Some(v))).unwrap_or_else(|| "undefined".into());
                if let (Some(id), Some(m)) = (find(&k), o.as_object_mut()) {
                    set_tool(m, &id);
                }
            }
        }
    }
    n
}

// ------------------------------------------------------------------ Zustand der Liste

#[derive(Default)]
struct OpsState {
    /// „Gilt für“: "all" oder eine Art
    for_kind: String,
    /// Kennung der angezeigten Liste (opsh.rs Zeichen-Signatur)
    sig: String,
    rows: Vec<RowIn>,
    /// offenes Fenster „Werkzeuge zuweisen“: Art → gewählter Wert
    assign: Option<Vec<(String, String)>>,
}
thread_local! {
    static OPS: RefCell<OpsState> = RefCell::new(OpsState { for_kind: "all".into(), ..Default::default() });
}

fn kind_label(tx: &Texts, k: &str) -> String {
    tx.t(&format!("ops.kind.{k}"))
}

impl App {
    /// Abschnitt „Bearbeitungen“ (nur Fräse, mit Auswahl)
    pub(crate) fn ops_ui(&mut self, ui: &mut egui::Ui) {
        let t = self.tx.t("ops.title");
        crate::rpsect::show(ui, "ops.title", &t, true, |ui| self.ops_body(ui));
    }

    fn ops_body(&mut self, ui: &mut egui::Ui) {
        let tx = &self.tx;
        let tools = self.rp_tools();
        let tool_ids: Vec<String> = tools.iter().map(|t| libdata::id_of(t).to_string()).collect();
        let mut st = OPS.with(|s| std::mem::take(&mut *s.borrow_mut()));
        if st.for_kind.is_empty() {
            st.for_kind = "all".into();
        }
        let shapes = self.project.shapes();
        // von Formen mit gleichen Werten nur die erste und wie viele es sind (facts.rs)
        let sel: Vec<(usize, usize)> = crate::facts::kinds(&self.ed, &self.project).iter().copied().filter(|&(i, _)| shapes.get(i).is_some_and(usable)).collect();
        let kinds = kinds_of(shapes, &sel);
        if !kinds.iter().any(|k| k.0 == st.for_kind) {
            st.for_kind = "all".into();
        }
        let all = sel.iter().map(|s| s.1).sum::<usize>();
        let n_tg = kinds.iter().find(|k| k.0 == st.for_kind).map_or(all, |k| k.1);
        let first = sel.iter().map(|s| s.0).find(|&i| st.for_kind == "all" || mode_of(&shapes[i]) == st.for_kind);
        let mut todo: Option<Act> = None;
        if kinds.len() > 1 {
            let mut opts = vec![("all".to_string(), tx.tv("ops.forAll", &[("n", all.to_string())]))];
            for (k, n) in &kinds {
                opts.push((k.clone(), tx.tv("ops.forKind", &[("k", kind_label(tx, k)), ("n", n.to_string())])));
            }
            if let Some(v) = row(ui, &tx.t("ops.for"), &tx.t("ops.forTip"), |ui| combo(ui, "ops-for", &st.for_kind, &opts, 150.0, true)) {
                st.for_kind = v;
                st.sig.clear();
            }
        }
        let Some(t0) = first else {
            OPS.with(|s| *s.borrow_mut() = st);
            return;
        };
        let s0 = shapes[t0].clone();
        let prev = extra_ops(&s0);
        // neu aufbauen, wenn sich Auswahl, Liste oder Werkzeuge geändert haben – nicht, solange ein Feld den Fokus hat
        let chosen = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            self.ed.sel.hash(&mut h);
            h.finish()
        };
        let sig = format!(
            "{}|{}|{}|{}|{}|{}|{}",
            chosen,
            st.for_kind,
            jstr(s0.get("millingMode")),
            jstr(s0.get("toolId")),
            jstr(s0.get("millingDepth")),
            s0.get("ops").map(Value::to_string).unwrap_or_default(),
            tools.len()
        );
        let focus = (0..st.rows.len().max(prev.len())).any(|i| ["depth", "cw", "td", "tp", "tn", "cd"].iter().any(|f| crate::rpanel::focused(ui, &format!("ops-{i}-{f}"))));
        if st.sig != sig && !focus {
            st.rows = prev.iter().map(|o| display(o, &tool_ids)).collect();
            st.sig = sig;
        }
        // 1. = die Form selbst
        let main = self.rp_tool_for(&s0, &tools);
        let main_l = main.map_or("–".to_string(), |i| tool_label(&tools, i));
        let d0 = s0.get("millingDepth").and_then(Value::as_f64).unwrap_or(-2.0);
        let inch = crate::unitfld::inch();
        let first = format!("{} · {} · {} {}", kind_label(tx, &mode_of(&s0)), main_l, crate::units::fmt_len_short(d0, 3.0, inch), crate::unitfld::unit());
        ui.add(egui::Label::new(RichText::new(format!("1. {first}")).font(theme::font(9.6, W::Regular)).color(TEXT)).wrap()).on_hover_text(tx.t("ops.firstTip"));
        let w = ui.available_width();
        let mut kind_opts: Vec<(String, String)> = OP_KINDS.iter().map(|k| (k.to_string(), kind_label(tx, k))).collect();
        kind_opts.dedup();
        let mut tool_opts = vec![(String::new(), tx.t("ops.toolDefault"))];
        for i in 0..tools.len() {
            tool_opts.push((tool_ids[i].clone(), tool_label(&tools, i)));
        }
        let dir_opts: Vec<(String, String)> = ["", "climb", "conventional"].iter().map(|d| (d.to_string(), tx.t(&format!("rp.millDir.{}", if d.is_empty() { "default" } else { d })))).collect();
        // „Standard“ = das gewählte Werkzeug
        let active = self.rp_tool_for(&Value::Null, &tools);
        let n_rows = st.rows.len();
        for i in 0..n_rows {
            let (r_top, _) = ui.allocate_exact_size(vec2(w, 1.0), egui::Sense::hover());
            ui.painter().hline(r_top.x_range(), r_top.center().y, egui::Stroke::new(1.0, BORDER));
            let r = &mut st.rows[i];
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}.", i + 2)).font(theme::font(10.0, W::Bold)).color(TEXT));
                if let Some(v) = combo(ui, &format!("ops-{i}-kind"), &r.kind, &kind_opts, ui.available_width() - 28.0, true) {
                    r.kind = v.clone();
                    // Kante abrunden geht nur mit einem Abrundfräser: den ersten der Bibliothek gleich eintragen
                    if let Some(id) = match v.as_str() {
                        "roundover" => round_tool(&tools, &r.tool, active),
                        "tslot" => slot_tool(&tools, &r.tool, active),
                        _ => None,
                    } {
                        r.tool = id;
                    }
                    todo = Some(if v == "cbore" { Act::Cbore(i) } else { Act::Change });
                }
                if theme::icon_button(ui, &mut self.icons, theme::Look::Strip, Slot::Flow(vec2(22.0, 22.0)), "xmark", 11.0, false, true, None).on_hover_text(tx.t("ops.delTip")).clicked() {
                    todo = Some(Act::Del(i));
                }
            });
            if let Some(v) = combo(ui, &format!("ops-{i}-tool"), &r.tool, &tool_opts, w, true) {
                r.tool = v;
                todo = Some(Act::Change);
            }
            let num = |ui: &mut egui::Ui, key: &str, tip: &str, f: &str, buf: &mut String| -> bool {
                row(ui, &tx.t(key), &if tip.is_empty() { String::new() } else { tx.t(tip) }, |ui| text_in(ui, &format!("ops-{i}-{f}"), buf, 60.0, true, ""))
            };
            let mut changed = false;
            match r.shown.as_str() {
                "chamfer" => changed |= num(ui, "ops.cw", "ops.cwTip", "cw", &mut r.cw),
                "roundover" => {
                    let t = tools.iter().find(|t| libdata::id_of(t) == r.tool).or_else(|| active.and_then(|k| tools.get(k)));
                    let (text, col) = match t.and_then(crate::roundbit::RoundBit::of) {
                        Some(b) => (tx.tv("ops.roundInfo", &[("r", crate::unitfld::fmt_len_u(b.cr, 2.0)), ("h", crate::unitfld::fmt_len_u(b.h, 2.0))]), MUTED),
                        None => (tx.t("ops.roundPick"), theme::WARNING),
                    };
                    ui.add(egui::Label::new(RichText::new(text).font(theme::font(9.2, W::Regular)).color(col)).wrap());
                }
                "tslot" => {
                    changed |= num(ui, "rp.depth", "ops.slotDepthTip", "depth", &mut r.depth);
                    if let Some(v) = row(ui, &tx.t("ops.slotIn"), &tx.t("ops.slotInTip"), |ui| combo(ui, &format!("ops-{i}-slot"), &r.slot_in, &slot_opts(tx), 150.0, true)) {
                        r.slot_in = v;
                        todo = Some(Act::Change);
                    }
                    let t = tools.iter().find(|t| libdata::id_of(t) == r.tool).or_else(|| active.and_then(|k| tools.get(k)));
                    slot_note(ui, tx, t, parse_float(&r.depth));
                }
                "thread" => {
                    changed |= num(ui, "ops.threadLen", "ops.threadLenTip", "depth", &mut r.depth);
                    changed |= num(ui, "ops.threadD", "ops.threadDTip", "td", &mut r.td);
                    changed |= num(ui, "ops.threadPitch", "ops.threadPitchTip", "tp", &mut r.tp);
                    changed |= num(ui, "ops.threadPasses", "ops.threadPassesTip", "tn", &mut r.tn);
                    if crate::rpsect::check(ui, &tx.t("ops.threadSpring"), &mut r.spring, true).on_hover_text(tx.t("ops.threadSpringTip")).changed() {
                        todo = Some(Act::Change);
                    }
                    if crate::rpsect::check(ui, &tx.t("ops.threadLeft"), &mut r.left, true).on_hover_text(tx.t("ops.threadLeftTip")).changed() {
                        todo = Some(Act::Change);
                    }
                }
                "cbore" => {
                    let cur = SCREWS.iter().find(|(_, d, depth)| parse_float(&r.cd) == *d && (depth + parse_float(&r.depth)).abs() < 0.01).map(|c| c.0).unwrap_or("");
                    let mut opts = vec![(String::new(), "–".to_string())];
                    opts.extend(SCREWS.iter().map(|c| (c.0.to_string(), c.0.to_string())));
                    if let Some(v) = row(ui, &tx.t("ops.screw"), &tx.t("ops.screwTip"), |ui| combo(ui, &format!("ops-{i}-screw"), cur, &opts, 100.0, true)) {
                        todo = Some(Act::Screw(i, v));
                    }
                    changed |= num(ui, "ops.cboreD", "ops.cboreDTip", "cd", &mut r.cd);
                    changed |= num(ui, "rp.depth", "ops.cboreDepthTip", "depth", &mut r.depth);
                }
                _ => changed |= num(ui, "rp.depth", "", "depth", &mut r.depth),
            }
            if changed {
                todo = Some(Act::Change);
            }
            if DIR_KINDS.contains(&r.shown.as_str()) {
                if let Some(v) = row(ui, &tx.t("rp.millDir"), &tx.t("rp.millDirTip"), |ui| combo(ui, &format!("ops-{i}-dir"), &r.dir, &dir_opts, 110.0, true)) {
                    r.dir = v;
                    todo = Some(Act::Change);
                }
            }
        }
        let t = tx.t("ops.add");
        if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 24.0)), Some("plus"), &t, true).on_hover_text(tx.t("ops.addTip")).clicked() {
            todo = Some(Act::Add);
        }
        if n_tg > 1 {
            ui.add(egui::Label::new(RichText::new(tx.tv("ops.scope", &[("n", n_tg.to_string())])).font(theme::font(9.2, W::Regular)).color(MUTED)).wrap());
        }
        let rows = st.rows.clone();
        let for_kind = st.for_kind.clone();
        OPS.with(|s| *s.borrow_mut() = st);
        if let Some(a) = todo {
            let tg = targets(self.project.shapes(), &self.ed.sel, &for_kind);
            let new_ops = act(self.project.shapes(), &tg, &rows, &a);
            if let Some(ops) = new_ops {
                Editor::change(&mut self.ed, &mut self.project, |shapes, _, _| {
                    let before = crate::stepcut::carved(shapes);
                    apply(shapes, &tg, &ops);
                    crate::stepcut::center_new(shapes, &before);
                });
                OPS.with(|s| s.borrow_mut().sig.clear());
                self.refresh(false);
            }
        }
    }

    /// Knopf „Werkzeuge zuweisen“ öffnet das Fenster
    pub(crate) fn ops_assign_open(&mut self) {
        OPS.with(|s| s.borrow_mut().assign = Some(vec![]));
    }

    /// Fenster „Werkzeuge zuweisen“ (aus der Zeichenschleife)
    pub(crate) fn ops_assign_window(&mut self, ctx: &egui::Context) {
        let Some(mut pick) = OPS.with(|s| s.borrow().assign.clone()) else { return };
        let tx = &self.tx;
        let tools = self.rp_tools();
        let (scope, has_sel, kinds) = assign_scope(self.project.shapes(), &self.ed.sel);
        let mut open = true;
        let mut ok = false;
        let mut cancel = false;
        crate::theme::window(tx.t("ops.assignTitle")).id(egui::Id::unique("ops-assign")).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(tx.tv(if has_sel { "ops.assignDescSel" } else { "ops.assignDescAll" }, &[("n", scope.len().to_string())])).color(MUTED));
            if kinds.is_empty() {
                ui.label(tx.t("ops.assignNone"));
            }
            let mut opts = vec![(KEEP.to_string(), tx.t("ops.keep")), (String::new(), tx.t("ops.toolDefault"))];
            for i in 0..tools.len() {
                opts.push((libdata::id_of(&tools[i]).to_string(), tool_label(&tools, i)));
            }
            for (k, n) in &kinds {
                let cur = pick.iter().find(|(x, _)| x == k).map(|p| p.1.clone()).unwrap_or_else(|| KEEP.to_string());
                if let Some(v) = row(ui, &format!("{} ({n})", kind_label(tx, k)), "", |ui| combo(ui, &format!("assign-{k}"), &cur, &opts, 200.0, true)) {
                    pick.retain(|(x, _)| x != k);
                    pick.push((k.clone(), v));
                }
            }
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("ops.assignApply"), true, |_| {});
            if c {
                cancel = true;
            }
            if k {
                ok = true;
            }
        });
        let done = !open || cancel || ok;
        OPS.with(|s| s.borrow_mut().assign = if done { None } else { Some(pick.clone()) });
        if ok {
            let chosen: Vec<(String, String)> = pick.into_iter().filter(|(_, v)| v != KEEP).collect();
            let ids: Vec<String> = tools.iter().map(|t| libdata::id_of(t).to_string()).collect();
            let mut n = 0;
            Editor::change(&mut self.ed, &mut self.project, |shapes, _, _| n = assign(shapes, &scope, &chosen, &|id| ids.iter().any(|x| x == id)));
            OPS.with(|s| s.borrow_mut().sig.clear());
            let m = tx.tv("ops.assignDone", &[("n", n.to_string())]);
            self.refresh(false);
            self.log(m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn js_numbers(v: &Value) -> Value {
        match v {
            Value::Number(n) => jn(n.as_f64().unwrap_or(0.0)),
            Value::Array(a) => Value::Array(a.iter().map(js_numbers).collect()),
            Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), js_numbers(v))).collect()),
            x => x.clone(),
        }
    }

    #[test]
    fn rows_keep_hidden_values_and_limits() {
        let prev = json!({ "kind": "thread", "depth": -8, "chamferW": 1, "finishAllow": 0, "threadD": 6, "threadLeft": true, "threadPitch": 1, "threadPasses": 2, "threadSpring": false });
        let mut r = display(&prev, &[]);
        assert_eq!((r.td.as_str(), r.tp.as_str(), r.tn.as_str()), ("6", "1", "2"));
        r.tn = "12.6".into();
        r.depth = "3".into();
        let o = read_row(&r, &prev);
        assert_eq!(o["threadPasses"], json!(10));
        assert_eq!(o["depth"], json!(0));
        // Art gewechselt (Felder noch die des Gewindes): Fase behält die alte Breite
        r.kind = "chamfer".into();
        let o = read_row(&r, &prev);
        assert_eq!(o, json!({ "kind": "chamfer", "depth": 0, "chamferW": 1 }));
    }

    /// Issue #37: ohne passenden Fräser wird der erste Abrundfräser genommen, ein passender bleibt
    #[test]
    fn round_edge_picks_a_round_over_bit() {
        let t = |id: &str, ty: &str, r: f64| json!({ "id": id, "type": ty, "diameter": 12, "cornerR": r });
        let tools = [t("a", "endmill", 0.0), t("b", "roundover", 3.0), t("c", "roundover", 6.0)];
        assert_eq!(round_tool(&tools, "", Some(0)).as_deref(), Some("b"));
        assert_eq!(round_tool(&tools, "", None).as_deref(), Some("b"));
        assert_eq!(round_tool(&tools, "a", Some(2)).as_deref(), Some("b"));
        assert_eq!(round_tool(&tools, "c", Some(0)), None);
        assert_eq!(round_tool(&tools, "", Some(2)), None);
        assert_eq!(round_tool(&tools[..1], "", Some(0)), None);
        // die Tiefe steht nicht in der Zeile, die alte bleibt gespeichert
        let r = RowIn { kind: "roundover".into(), ..display(&json!({ "kind": "chamfer", "depth": -2, "chamferW": 1 }), &[]) };
        assert_eq!(read_row(&r, &json!({ "kind": "chamfer", "depth": -2, "chamferW": 1 }))["kind"], "roundover");
        // T-Nut: eigener Fräser, eigene Zeile „Einfahren“
        let k = json!({ "id": "k", "type": "tslot", "diameter": 9.5, "neckDia": 4.8, "headH": 4.5 });
        assert_eq!(slot_tool(&[t("a", "endmill", 0.0), k.clone()], "", Some(0)).as_deref(), Some("k"));
        assert_eq!(slot_tool(&[t("a", "endmill", 0.0)], "", Some(0)), None);
        let mut r = display(&json!({ "kind": "tslot", "depth": -8, "slotIn": "edge" }), &[]);
        assert_eq!((r.slot_in.as_str(), read_row(&r, &Value::Null)["slotIn"].clone()), ("edge", json!("edge")));
        r.kind = "chamfer".into();
        assert!(read_row(&r, &Value::Null).get("slotIn").is_none());
        // von einer anderen Art gewechselt: Loch am Anfang
        let c = RowIn { kind: "tslot".into(), ..display(&json!({ "kind": "chamfer", "depth": -2, "chamferW": 1 }), &[]) };
        assert_eq!(read_row(&c, &Value::Null)["slotIn"], "hole");
    }

    /// Zwilling: tests/fixtures/ops-twins.json aus node native/tests/ops-fixtures.ts
    #[test]
    fn same_ops_and_gcode_as_the_app() {
        use crate::gcode::Job;
        use crate::settings::Settings;
        use std::collections::HashMap;
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ops-twins.json")).expect("recorded results in native/tests/fixtures");
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 3);
        let mut bad = vec![];
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let mut project = crate::project::Project::parse(&c["project"].to_string()).ok().unwrap();
            let mut shapes = project.shapes().to_vec();
            let tools: Vec<String> = c["toolIds"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            let mut log = vec![];
            for st in c["steps"].as_array().unwrap() {
                let ids: Vec<&str> = st["sel"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
                let sel: BTreeSet<usize> = shapes.iter().enumerate().filter(|(_, s)| ids.contains(&s["id"].as_str().unwrap_or(""))).map(|(i, _)| i).collect();
                if let Some(p) = st.get("assign").and_then(Value::as_object) {
                    let (scope, _, _) = assign_scope(&shapes, &sel);
                    let pick: Vec<(String, String)> = p.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
                    let n = assign(&mut shapes, &scope, &pick, &|id| tools.iter().any(|t| t == id));
                    log.push(tx.tv("ops.assignDone", &[("n", n.to_string())]));
                    continue;
                }
                let fk = st["for"].as_str().unwrap_or("all");
                let tg = targets(&shapes, &sel, fk);
                let Some(&t0) = tg.first() else { continue };
                let mut rows: Vec<RowIn> = extra_ops(&shapes[t0]).iter().map(|o| display(o, &tools)).collect();
                if let Some(i) = st["row"].as_u64() {
                    let r = &mut rows[i as usize];
                    for (k, v) in st["set"].as_object().into_iter().flatten() {
                        let s = v.as_str().map(str::to_string);
                        match k.as_str() {
                            "kind" => r.kind = s.unwrap(),
                            "tool" => r.tool = s.unwrap(),
                            "depth" => r.depth = s.unwrap(),
                            "cw" => r.cw = s.unwrap(),
                            "td" => r.td = s.unwrap(),
                            "tp" => r.tp = s.unwrap(),
                            "tn" => r.tn = s.unwrap(),
                            "cd" => r.cd = s.unwrap(),
                            "dir" => r.dir = s.unwrap(),
                            "left" => r.left = v.as_bool().unwrap(),
                            "spring" => r.spring = v.as_bool().unwrap(),
                            x => panic!("field {x}"),
                        }
                    }
                }
                let i = st["row"].as_u64().unwrap_or(0) as usize;
                let a = match st["act"].as_str().unwrap() {
                    "change" => Act::Change,
                    "screw" => Act::Screw(i, st["screw"].as_str().unwrap().to_string()),
                    "cbore" => Act::Cbore(i),
                    "del" => Act::Del(i),
                    "add" => Act::Add,
                    x => panic!("act {x}"),
                };
                if let Some(ops) = act(&shapes, &tg, &rows, &a) {
                    apply(&mut shapes, &tg, &ops);
                }
            }
            let after: Vec<Value> = shapes.iter().map(js_numbers).collect();
            let want: Vec<Value> = c["after"].as_array().unwrap().iter().map(js_numbers).collect();
            if after != want {
                let at = after.iter().zip(&want).position(|(a, b)| a != b);
                bad.push(format!("{name}: shapes differ at {at:?}: native {:?} / app {:?}", at.map(|i| &after[i]), at.map(|i| &want[i])));
            }
            let want_log: Vec<String> = c["log"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            if log != want_log {
                bad.push(format!("{name}: messages {log:?} / app {want_log:?}"));
            }
            *project.shapes_mut() = shapes;
            let map: HashMap<String, String> = serde_json::from_value(c["settings"].clone()).unwrap();
            let settings = Settings::from_map(map);
            let made = Job { project: &project, settings: &settings, tx: &tx, grbl: None }.make();
            match made {
                Ok(m) => {
                    if m.gcode != c["gcode"].as_str().map(str::to_string) {
                        bad.push(format!("{name}: G-code differs"));
                    }
                }
                Err(r) => bad.push(format!("{name}: refused {r:?}")),
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
