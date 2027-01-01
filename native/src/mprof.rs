//! MATERIAL-AUSWAHL IN DEN FRÄS-PARAMETERN (Reiter „Objekt“) wie in der App (src-ui/mprofw.rs, src/ui/millProfilePicker.ts):
//! Liste (Werte vom Werkzeug, eigene Fräs-Profile, Materialien der Datenbank) und Text darunter aus der Auswahl. Eine Wahl gibt
//! den gewählten Formen eine KOPIE der Werte (shape.cutData), das Werkzeug bleibt unverändert. Profil für einen anderen
//! Fräser-Ø: erst nachfragen. Die Werte rechnet cutdata.rs (dieselbe Datei wie in der App: calc, make, cleanCut).
//! Profile und Materialien liest settings.rs (gespeichert von der App bzw. der Bibliothek des Probestücks, natstore.rs);
//! hier wird nichts gespeichert. Der Bücher-Knopf öffnet die Material-Datenbank (matdbwin.rs), die Profile und Materialien ändert.
//! Nichts hier geht an die Maschine; beim G-Code wendet cam die Grenzen der Maschine erneut an.
use crate::libdata::{self, js_json, Libs};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{self, W};
use crate::theme::MUTED;
use crate::{cutdata, edit::Editor, App};
use eframe::egui::{self, RichText};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

pub const MIXED: &str = "__mixed__";
pub const OTHER: &str = "__other__";
/// Profile und Materialien höchstens so oft neu lesen (die App oder die Bibliothek können sie ändern)
const RELOAD: Duration = Duration::from_millis(1500);

/// Was die Auswahl zum Rechnen braucht: Werkzeuge (wie nach dem Öffnen), Standard-Werkzeug, Profile, Materialien,
/// Werkzeug-Einstellungen (Grenzen) und ob Zoll angezeigt wird
pub struct Lists<'a> {
    pub tools: &'a [Value],
    pub def: Option<usize>,
    pub profiles: &'a [Value],
    pub materials: &'a [Value],
    pub st: &'a Value,
    pub inch: bool,
}

/// Eintrag der Auswahlliste; `group` = Überschrift (optgroup)
#[derive(Clone, Debug, PartialEq)]
pub struct Opt {
    pub value: String,
    pub label: String,
    pub disabled: bool,
    pub group: Option<String>,
}

/// Ergebnis einer Wahl
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// nichts geändert
    Nothing,
    /// erst fragen (Profil für einen anderen Ø): Text der Frage
    Ask(String),
    /// angewendet; limited = Werte an den Grenzen gekürzt
    Done { limited: bool },
}

fn cut(job: Value) -> Value {
    serde_json::from_value::<cutdata::Job>(js_json(job)).map(|j| js_json(cutdata::run(&j))).unwrap_or(Value::Null)
}
/// truthy wie in JavaScript
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
/// Number(v)
fn num(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(if s.trim().is_empty() { 0.0 } else { f64::NAN }),
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Null) => 0.0,
        _ => f64::NAN,
    }
}
/// String(v) wie in JavaScript (undefined bei fehlendem Wert)
fn jstr(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => crate::jsmath::js_num(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Array(a)) => a.iter().map(|x| if x.is_null() { String::new() } else { jstr(Some(x)) }).collect::<Vec<_>>().join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}

/// fmtDia der App: „Ø6“ bzw. „Ø0.25 in“
pub fn fmt_dia(mm: f64, inch: bool) -> String {
    if inch {
        format!("Ø{} in", crate::units::fmt_len_short(mm, 2.0, true))
    } else {
        format!("Ø{}", crate::jsmath::js_num(crate::jsmath::js_round(mm * 100.0) / 100.0))
    }
}

impl<'a> Lists<'a> {
    /// getTool(id)
    fn get_tool(&self, id: Option<&Value>) -> Option<&'a Value> {
        let id = id?.as_str()?;
        self.tools.iter().find(|t| libdata::id_of(t) == id)
    }
    /// activeTool (fehlt es: das erste)
    fn active(&self) -> Option<&'a Value> {
        self.def.and_then(|i| self.tools.get(i)).or_else(|| self.tools.first())
    }
    /// toolForShape: eigenes Werkzeug, sonst das Standard-Werkzeug, sonst das erste
    pub fn tool_for(&self, s: &Value) -> Option<&'a Value> {
        self.get_tool(s.get("toolId")).or_else(|| self.active())
    }
    /// materialName: eingebaute übersetzt, eigene wie eingegeben
    pub fn material_name(&self, id: &str, tx: &Texts) -> String {
        match self.materials.iter().find(|m| libdata::text(m, "id") == id) {
            Some(m) if m.get("custom") == Some(&Value::Bool(true)) => {
                let n = libdata::text(m, "name");
                if n.is_empty() { "?".into() } else { n.into() }
            }
            _ => tx.t(&format!("tl.mat.{id}")),
        }
    }
    /// calcCutData(tool, material, toolSettings)
    fn calc(&self, tool: &Value, material: &str) -> Value {
        let st = self.st;
        cut(json!({ "op": "calc", "tool": tool, "materials": self.materials, "material": material,
            "st": { "minRpm": st.get("minRpm"), "maxRpm": st.get("maxRpm"), "maxFeed": st.get("maxFeed"), "rigid": st.get("rigid") } }))
    }
    /// makeCutData(tool, v, label, src, toolSettings)
    fn make(&self, tool: &Value, v: &Value, label: &Value, src: &str) -> Value {
        cut(json!({ "op": "make", "tool": tool, "v": v, "label": label, "src": src, "st": self.st }))
    }
}

/// cleanCutData: Werte an der Form prüfen; None = keine brauchbaren
pub fn clean(x: Option<&Value>) -> Option<Value> {
    let x = x?;
    if !x.is_object() || !x.get("toolId").is_some_and(Value::is_string) {
        return None;
    }
    Some(cut(json!({ "op": "cleanCut", "x": x }))).filter(|v| !v.is_null())
}
/// Gilt das cutData für dieses Werkzeug? (gleiche Kennung und gleicher Ø) – cutDataFits
pub(crate) fn fits(cd: &Value, tool: Option<&Value>) -> bool {
    tool.is_some_and(|t| cd.get("toolId") == t.get("id") && (num(cd.get("d")) - num(t.get("diameter"))).abs() < 1e-3)
}
/// profileFitsDiameter
fn profile_fits(p: &Value, d: f64) -> bool {
    !truthy(p.get("diameter")) || (num(p.get("diameter")) - d).abs() < 1e-3
}

/// Schlüssel der Auswahl (Kennungen), für den Hinweis „gekürzt“
pub fn selection_key(sel: &[&Value]) -> String {
    sel.iter().map(|s| jstr(s.get("id"))).collect::<Vec<_>>().join(",")
}

/// Text unter der Liste: was gerade gilt (status_text in mprofw.rs). limited = bei dieser Auswahl wurde gekürzt
/// `sel`: Formen mit gleichen Werten nur einmal, dazu ihre Anzahl (facts::kinds)
pub fn status(sel: &[(&Value, usize)], l: &Lists, tx: &Texts, limited: bool) -> String {
    let mut parts: Vec<String> = Vec::new();
    let data: Vec<(&Value, usize, Option<Value>, Option<&Value>)> = sel.iter().map(|(s, n)| (*s, *n, clean(s.get("cutData")), l.tool_for(s))).collect();
    let all: usize = sel.iter().map(|s| s.1).sum();
    let off: usize = data.iter().filter(|(.., cd, t)| cd.as_ref().is_some_and(|c| !fits(c, *t))).map(|d| d.1).sum();
    let on: Vec<(&Value, usize, &Value)> = data.iter().filter_map(|(s, n, cd, t)| cd.as_ref().filter(|c| fits(c, *t)).map(|c| (*s, *n, c))).collect();
    let n_on: usize = on.iter().map(|x| x.1).sum();
    if off > 0 {
        parts.push(tx.tv("mprof.off", &[("n", off.to_string())]));
    }
    if !on.is_empty() {
        let sigs: BTreeSet<String> = on.iter().map(|(.., c)| ["feedrate", "rpm", "stepZ", "plungeFeed"].map(|k| jstr(c.get(k))).join("|")).collect();
        if sigs.len() == 1 {
            let c = on[0].2;
            let p = c.get("plungeFeed").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0));
            parts.push(tx.tv("mprof.values", &[("f", jstr(c.get("feedrate"))), ("s", jstr(c.get("rpm"))), ("z", jstr(c.get("stepZ"))), ("p", jstr(Some(&p)))]));
        } else {
            parts.push(tx.t("mprof.valuesMixed"));
        }
        if n_on + off < all {
            parts.push(tx.tv("mprof.partly", &[("n", n_on.to_string()), ("all", all.to_string())]));
        }
        parts.push(tx.t("mprof.toolKept"));
    }
    if !sel.is_empty() && limited {
        parts.push(tx.t("mprof.limited"));
    }
    // Weitere Bearbeitungen mit anderem Werkzeug behalten ihre eigenen Werte
    let active = l.active();
    let mut other_ops = 0usize;
    for (s, n, cd) in &on {
        for o in crate::opspanel::extra_ops(s) {
            let t = l.get_tool(o.get("toolId")).or(active);
            if t.and_then(|t| t.get("id")) != cd.get("toolId") {
                other_ops += n;
            }
        }
    }
    if other_ops > 0 {
        parts.push(tx.tv("mprof.opsOwn", &[("n", other_ops.to_string())]));
    }
    parts.join(" ")
}

/// Auswahlliste und gewählter Eintrag (refresh in mprofw.rs)
pub fn options(sel: &[&Value], l: &Lists, tx: &Texts) -> (String, Vec<Opt>) {
    let mut srcs: Vec<String> = Vec::new();
    for s in sel {
        let src = clean(s.get("cutData")).and_then(|c| c.get("src").filter(|v| truthy(Some(v))).map(|v| jstr(Some(v)))).unwrap_or_default();
        if !srcs.contains(&src) {
            srcs.push(src);
        }
    }
    let only = if srcs.len() == 1 { srcs[0].clone() } else { MIXED.to_string() };
    let known = only.is_empty()
        || only == MIXED
        || (only.starts_with("p:") && l.profiles.iter().any(|p| format!("p:{}", jstr(p.get("id"))) == only))
        || (only.starts_with("m:") && l.materials.iter().any(|m| format!("m:{}", jstr(m.get("id"))) == only));
    let first = sel.iter().find(|s| truthy(s.get("cutData")));
    let label = first.and_then(|s| clean(s.get("cutData"))).and_then(|c| c.get("label").filter(|v| truthy(Some(v))).map(|v| jstr(Some(v)))).unwrap_or_else(|| "?".into());
    let opt = |v: &str, label: String, disabled: bool, group: Option<&String>| Opt { value: v.into(), label, disabled, group: group.cloned() };
    let mut opts = Vec::new();
    if only == MIXED {
        opts.push(opt(MIXED, tx.t("tool.mixed"), true, None));
    }
    if !known {
        opts.push(opt(OTHER, label, true, None));
    }
    opts.push(opt("", tx.t("mprof.useTool"), false, None));
    if !l.profiles.is_empty() {
        let g = tx.t("mprof.own");
        for p in l.profiles {
            let extra = if truthy(p.get("diameter")) { format!(" · {}", fmt_dia(num(p.get("diameter")), l.inch)) } else { String::new() };
            opts.push(opt(&format!("p:{}", jstr(p.get("id"))), format!("{}{extra}", jstr(p.get("name"))), false, Some(&g)));
        }
    }
    let g = tx.t("mprof.builtin");
    for m in l.materials {
        let id = jstr(m.get("id"));
        opts.push(opt(&format!("m:{id}"), l.material_name(&id, tx), false, Some(&g)));
    }
    (if known { only } else { OTHER.to_string() }, opts)
}

/// Was eine Wahl bedeutet: None = nichts tun, sonst das Profil (oder None) und die Material-Kennung
fn choice<'a>(value: &str, l: &Lists<'a>) -> Option<(Option<&'a Value>, String)> {
    if value == MIXED || value == OTHER || value.is_empty() {
        return None;
    }
    let rest = value.get(2..).unwrap_or("");
    if value.starts_with("p:") {
        return l.profiles.iter().find(|p| p.get("id").and_then(Value::as_str) == Some(rest)).map(|p| (Some(p), String::new()));
    }
    let mat_id = if value.starts_with("m:") { rest } else { "" };
    l.materials.iter().any(|m| m.get("id").and_then(Value::as_str) == Some(mat_id)).then(|| (None, mat_id.to_string()))
}

/// Erst fragen? Profil für einen anderen Fräser – lieber einmal fragen, die Werte könnten den Fräser zerstören.
/// Gibt den Text der Frage zurück (confirm in mprofw.rs)
pub fn question(shapes: &[Value], sel: &BTreeSet<usize>, value: &str, l: &Lists, tx: &Texts) -> Option<String> {
    let (Some(p), _) = choice(value, l)? else { return None };
    let mut other: Vec<f64> = Vec::new();
    for &i in sel.iter().filter(|&&i| i < shapes.len()) {
        let d = l.tool_for(&shapes[i]).and_then(|t| t.get("diameter"));
        if truthy(d) {
            let d = num(d);
            if !profile_fits(p, d) && !other.contains(&d) {
                other.push(d);
            }
        }
    }
    if other.is_empty() {
        return None;
    }
    let list = other.iter().map(|d| crate::jsmath::js_num(*d)).collect::<Vec<_>>().join(", ");
    let pd = p.get("diameter").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0));
    Some(tx.tv("mprof.diaConfirm", &[("name", jstr(p.get("name"))), ("pd", jstr(Some(&pd))), ("d", list)]))
}

/// Eine Wahl anwenden (apply_choice in mprofw.rs). confirmed = die Frage nach dem Ø wurde schon mit Ja beantwortet
/// (sonst kommt die Frage zurück und nichts ändert sich)
pub fn apply(shapes: &mut [Value], sel: &BTreeSet<usize>, value: &str, l: &Lists, tx: &Texts, confirmed: bool) -> Outcome {
    let idx: Vec<usize> = sel.iter().copied().filter(|&i| i < shapes.len()).collect();
    if idx.is_empty() || value == MIXED || value == OTHER {
        return Outcome::Nothing;
    }
    if value.is_empty() {
        for &i in &idx {
            if let Some(o) = shapes[i].as_object_mut() {
                o.shift_remove("cutData");
            }
        }
        return Outcome::Done { limited: false };
    }
    let Some((profile, mat_id)) = choice(value, l) else { return Outcome::Nothing };
    let mat_id = mat_id.as_str();
    if !confirmed {
        if let Some(q) = question(shapes, sel, value, l, tx) {
            return Outcome::Ask(q);
        }
    }
    let mut limited = false;
    for &i in &idx {
        let Some(tool) = l.tool_for(&shapes[i]) else { continue };
        let (v, label) = match profile {
            Some(p) => (p.clone(), p.get("name").cloned().unwrap_or(Value::Null)),
            None => (l.calc(tool, mat_id), json!(l.material_name(mat_id, tx))),
        };
        let mut cd = l.make(tool, &v, &label, value);
        if truthy(cd.get("limited")) {
            limited = true;
        }
        if let Some(o) = cd.as_object_mut() {
            o.shift_remove("limited");
        }
        shapes[i]["cutData"] = cd;
    }
    Outcome::Done { limited }
}

// ------------------------------------------------------------------ Oberfläche

/// Zustand der Auswahl (nicht in der Datei)
#[derive(Default)]
struct State {
    /// Profile, Materialien, Werkzeug-Einstellungen und wann gelesen
    libs: Option<(Instant, Vec<Value>, Vec<Value>, Value)>,
    /// bei welcher Auswahl wurden Werte an den Grenzen gekürzt? Der Hinweis bleibt, bis die Auswahl wechselt
    limited_for: String,
    /// offene Frage: Text, Wahl
    ask: Option<(String, String)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Profile und Materialien beim nächsten Bild neu lesen (die Material-Datenbank hat sie geändert)
pub fn reload() {
    STATE.with(|s| s.borrow_mut().libs = None);
}

impl App {
    /// Liste „Material oder Profil anwenden“ über der Frästiefe (nur mit Auswahl, wie needs-sel in der App).
    /// tools/def: Werkzeuge wie nach dem Öffnen und das Standard-Werkzeug (rpanel.rs), settings: dort gelesen
    pub(crate) fn mprof_picker(&mut self, ui: &mut egui::Ui, tools: &[Value], def: Option<usize>, settings: &Settings) {
        let mut st = STATE.with(|s| std::mem::take(&mut *s.borrow_mut()));
        if st.libs.as_ref().is_none_or(|(at, ..)| at.elapsed() >= RELOAD) {
            let l = Libs::load(settings, &self.tx);
            st.libs = Some((Instant::now(), l.profiles, l.materials, l.tools.settings));
        }
        let (_, profiles, materials, tst) = st.libs.clone().unwrap_or((Instant::now(), vec![], vec![], Value::Null));
        let l = Lists { tools, def, profiles: &profiles, materials: &materials, st: &tst, inch: crate::unitfld::inch() };
        let sel: Vec<(&Value, usize)> = crate::facts::kinds(&self.ed, &self.project).iter().filter_map(|&(i, n)| Some((self.project.shapes().get(i)?, n))).collect();
        let (cur, opts) = options(&sel.iter().map(|s| s.0).collect::<Vec<_>>(), &l, &self.tx);
        let key = |app: &App| selection_key(&app.ed.selected(&app.project));
        let limited = !st.limited_for.is_empty() && st.limited_for == key(self);
        let status_text = status(&sel, &l, &self.tx, limited);
        drop(sel);
        let shown = opts.iter().find(|o| o.value == cur).map(|o| o.label.clone()).unwrap_or_default();
        let mut pick: Option<String> = None;
        let tip = self.tx.t("mprof.tip");
        ui.horizontal(|ui| {
            let w = ui.available_width() - 30.0;
            crate::rpsect::combo("rp-mprof").width(w).selected_text(crate::rpsect::combo_text(shown)).show_ui(ui, |ui| {
                let mut group: Option<&String> = None;
                for o in &opts {
                    if o.group.is_some() && o.group.as_ref() != group {
                        group = o.group.as_ref();
                        ui.label(RichText::new(o.group.clone().unwrap_or_default()).font(theme::font(9.2, W::Bold)).color(MUTED));
                    }
                    let r = ui.add_enabled(!o.disabled, egui::Button::selectable(o.value == cur, &o.label));
                    if r.clicked() && o.value != cur {
                        pick = Some(o.value.clone());
                    }
                }
            })
            .response
            .on_hover_text(&tip);
            // Profile verwalten: Fenster „Material-Datenbank“ (matdbwin.rs)
            let b = theme::icon_button(ui, &mut self.icons, theme::Look::Strip, theme::Slot::Flow(egui::Vec2::splat(24.0)), "books", 12.0, false, true, None);
            if b.on_hover_text(self.tx.t("mprof.manageTip")).clicked() {
                crate::matdbwin::open();
            }
        });
        if !status_text.is_empty() {
            ui.add(egui::Label::new(RichText::new(&status_text).font(theme::font(9.2, W::Regular)).color(MUTED)).wrap());
        }
        // Frage: Profil für einen anderen Fräser-Ø
        let mut answer: Option<(String, bool)> = None;
        if let Some((text, value)) = st.ask.clone() {
            crate::theme::modal("rp-mprof-ask").show(ui.ctx(), |ui| {
                ui.set_max_width(420.0);
                ui.add(egui::Label::new(&text).wrap());
                ui.add_space(10.0);
                let (c, k) = crate::pagelook::footer(ui, &self.tx.t("dlg.cancel"), &self.tx.t("mat.apply"), true, |_| {});
                if c {
                    answer = Some((value.clone(), false));
                }
                if k {
                    answer = Some((value.clone(), true));
                }
            });
        }
        let todo = match answer {
            Some((v, yes)) => {
                st.ask = None;
                yes.then_some((v, true))
            }
            None => pick.map(|v| {
                st.limited_for.clear();
                (v, false)
            }),
        };
        if let Some((value, confirmed)) = todo {
            let mut out = Outcome::Nothing;
            let tx = &self.tx;
            // erst fragen (anderer Ø), sonst als ein Rückgängig-Schritt ändern
            match (!confirmed).then(|| question(self.project.shapes(), &self.ed.sel, &value, &l, tx)).flatten() {
                Some(text) => st.ask = Some((text, value)),
                None => {
                    Editor::change(&mut self.ed, &mut self.project, |shapes, sel, _| out = apply(shapes, sel, &value, &l, tx, true));
                    self.refresh(false);
                }
            }
            if let Outcome::Done { limited: true } = out {
                st.limited_for = key(self);
            }
        }
        STATE.with(|s| *s.borrow_mut() = st);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gcode::Job;
    use std::collections::HashMap;

    /// Zahlen wie nach JSON.parse (ganze Kommazahlen als ganze Zahlen)
    fn jsn(v: &Value) -> Value {
        js_json(v.clone())
    }

    /// Zwilling: Liste, Text, Frage und cutData nach jedem Schritt und der G-Code am Ende wie die App (mprof-fixtures.ts)
    #[test]
    fn same_choices_values_and_gcode_as_the_app_picker() {
        let _old = crate::cutdata::like_the_old_program();
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/mprof-twins.json")).expect("recorded results in native/tests/fixtures");
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 3, "{} cases", cases.len());
        let mut bad = vec![];
        let mut steps = 0;
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let settings = Settings::from_map(serde_json::from_value::<HashMap<String, String>>(c["settings"].clone()).unwrap());
            let mut project = crate::project::Project::parse(&c["project"].to_string()).ok().unwrap();
            let libs = Libs::load(&settings, &tx);
            let lib = Job { project: &project, settings: &settings, tx: &tx, grbl: None }.libraries();
            let l = Lists { tools: &lib.tools, def: lib.tool, profiles: &libs.profiles, materials: &libs.materials, st: &libs.tools.settings, inch: false };
            let mut shapes = project.shapes().to_vec();
            let mut limited_for = String::new();
            for (k, (st, want)) in c["steps"].as_array().unwrap().iter().zip(c["out"].as_array().unwrap()).enumerate() {
                steps += 1;
                let ids: Vec<&str> = st["sel"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
                let sel: BTreeSet<usize> = shapes.iter().enumerate().filter(|(_, s)| ids.contains(&s["id"].as_str().unwrap_or(""))).map(|(i, _)| i).collect();
                if let Some(t) = st.get("tool") {
                    for &i in &sel {
                        match t.as_str() {
                            Some(id) => shapes[i]["toolId"] = json!(id),
                            None => {
                                shapes[i].as_object_mut().unwrap().shift_remove("toolId");
                            }
                        }
                    }
                }
                let mut ask = Value::Null;
                if let Some(v) = st.get("value").and_then(Value::as_str) {
                    limited_for.clear();
                    if let Some(q) = question(&shapes, &sel, v, &l, &tx) {
                        ask = json!(q);
                    }
                    let yes = st.get("confirm").and_then(Value::as_bool).unwrap_or(false);
                    let picked: Vec<&Value> = sel.iter().map(|&i| &shapes[i]).collect();
                    let key = selection_key(&picked);
                    if let Outcome::Done { limited: true } = apply(&mut shapes, &sel, v, &l, &tx, yes) {
                        limited_for = key;
                    }
                }
                let picked: Vec<&Value> = sel.iter().map(|&i| &shapes[i]).collect();
                let (value, opts) = options(&picked, &l, &tx);
                let status_text = status(&picked.iter().map(|s| (*s, 1)).collect::<Vec<_>>(), &l, &tx, limited_for == selection_key(&picked));
                let opts: Vec<Value> = opts.iter().map(|o| json!({ "value": o.value, "label": o.label, "disabled": o.disabled, "group": o.group })).collect();
                let cut: Vec<Value> = shapes.iter().map(|s| jsn(s.get("cutData").unwrap_or(&Value::Null))).collect();
                let got = json!({ "ask": ask, "value": value, "opts": opts, "status": status_text, "cut": cut });
                if got != jsn(want) {
                    for f in ["ask", "value", "opts", "status", "cut"] {
                        if got[f] != jsn(&want[f]) {
                            bad.push(format!("{name} step {k}: {f}: native {} / app {}", got[f], want[f]));
                        }
                    }
                }
            }
            *project.shapes_mut() = shapes;
            let made = Job { project: &project, settings: &settings, tx: &tx, grbl: None }.make();
            match made {
                Ok(m) => {
                    let want_g = c["gcode"].as_str().map(str::to_string);
                    if m.gcode != want_g {
                        let (a, b) = (m.gcode.unwrap_or_default(), want_g.unwrap_or_default());
                        let at = a.lines().zip(b.lines()).position(|(x, y)| x != y).unwrap_or(a.lines().count().min(b.lines().count()));
                        bad.push(format!("{name}: G-code differs at line {} (native {:?}, app {:?})", at + 1, a.lines().nth(at), b.lines().nth(at)));
                    }
                    let w: Vec<String> = c["warnings"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
                    if m.warnings != w {
                        bad.push(format!("{name}: warnings {:?} / app {w:?}", m.warnings));
                    }
                }
                Err(r) => bad.push(format!("{name}: refused {r:?}")),
            }
        }
        assert!(steps >= 25, "{steps} steps");
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn dia_like_units_ts() {
        assert_eq!(fmt_dia(6.0, false), "Ø6");
        assert_eq!(fmt_dia(3.175, false), "Ø3.18");
        assert_eq!(fmt_dia(6.35, true), "Ø0.25 in");
    }
}
