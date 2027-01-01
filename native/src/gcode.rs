//! G-CODE IM PROBESTÜCK – derselbe Weg wie „G-Code speichern“ in der App (src/cam.ts: generateGcodeFull, gcodePrep,
//! innerGen, dann exportGcodeToFile), nur ohne Fenster und ohne JavaScript:
//! - Werkzeuge, Laser-Ebenen, Plasma-Schnitte und Einstellungen aus der settings.json der App (settings.rs), sonst die
//!   Werte ab Werk; die Listen der Projektdatei werden übernommen wie beim Öffnen (mergeProjectTools & Co.),
//! - den Auftrag bauen dieselben Rust-Module wie in der App (milljob.rs, laserjob.rs, plasmajob.rs), den G-Code
//!   millgcode.rs, lasergcode.rs, plasmagcode.rs, die Schritte danach gcodefinish.rs (Arc Fitting, Rohteil, eigene Zeilen,
//!   Umrichter über M8),
//! - Hinweise und Meldungen mit den Texten der App.
//! Zwischen den Schritten gehen die Daten in der App durch JSON (JavaScript): `js_roundtrip` macht dasselbe mit den
//! Zahlen (2.0 wird 2, -0 wird 0), sonst lesen die Module manche Werte anders.
//!
//! Dazu Sperrzonen, andere Steuerungen und Zoll, eine Datei je Werkzeug, Drehachse und zweiseitig fräsen (gcodesteps.rs),
//! Bildgravur (gcodeimage.rs), Drehbank und Plotter (gcodeother.rs, nur als Datei).
//! Was das Probestück noch nicht genauso kann, gibt KEINEN G-Code (Refusal) – nie einen anderen als die App:
//! Bilder, die nur die Zeichenfläche des Browsers genau so liest (JPEG, durchsichtig, Farbprofil, Bildmaske), und
//! Drehbank/Plotter für „Zur Maschine“ und die Simulation (make). Vergleich mit der App: Test unten gegen
//! tests/fixtures/gcode-twins.json (gcode-fixtures.ts).
use crate::project::{Project, MM_TO_PX};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::{cutdata, gcodefinish, gcodelines, jobtext, jsmath, keepout, lasergcode, laserjob, layercuts, magazine, millgcode, milljob};
use crate::{gcodeimage, gcodeother, gcodesteps, plasmagcode, plasmajob, posts, shapes, stockgrid, twosided};
use serde_json::{json, Map, Number, Value};
use unicode_normalization::UnicodeNormalization;

/// Was das Probestück (noch) nicht kann. Dann gibt es keinen G-Code statt eines anderen als in der App.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    /// Maschinen-Art ohne G-Code hier; Drehbank und Plotter nur als Datei (file), nicht für „Zur Maschine“ (make)
    Mode(String),
    /// Bildgravur mit einem Bild, das sich nicht lesen lässt
    Images,
}

impl Refusal {
    /// Was fehlt, in der Sprache der Oberfläche
    pub fn what(&self, tx: &Texts) -> String {
        match self {
            Refusal::Mode(m) => tx.t(&format!("mode.{m}")),
            Refusal::Images => tx.t("eng.title"),
        }
    }
}

/// „G-Code speichern“: G-Code und Hinweise (made, neutral), Text für die Datei, Meldungen des Post-Prozessors,
/// vorgeschlagener Name und Endungen
#[derive(Debug, Clone)]
pub struct FileOut {
    pub made: Made,
    pub text: Option<String>,
    pub log: Vec<String>,
    pub name: String,
    pub exts: Vec<String>,
    /// eine Datei je Werkzeug: Some = in einen Ordner speichern (Name, Text); leer = nicht (Grund in `log`)
    pub parts: Option<Vec<(String, String)>>,
}

/// Eine Datei je Werkzeug (saveToolFiles in cam.ts): toolsplit.rs teilt und prüft jedes Teil, jedes geht durch den
/// Post-Prozessor. None = nichts speichern (Grund in `log`)
fn tool_files(neutral: &str, tools: &[Option<(u32, String)>], name: &str, ap: &ActivePost, tx: &Texts, log: &mut Vec<String>) -> Option<Vec<(String, String)>> {
    let infos: Vec<crate::toolsplit::ToolInfo> =
        tools.iter().map(|t| t.clone().map_or(crate::toolsplit::ToolInfo { num: 0, name: "Standard".into() }, |(num, name)| crate::toolsplit::ToolInfo { num, name })).collect();
    let parts = match crate::toolsplit::split(neutral, &infos, name) {
        Ok(p) => p,
        Err(why) => {
            let w: Vec<&str> = why.split(':').collect();
            let reason = if w[0] == "part" {
                let inner = tx.raw(&format!("post.split.why.{}", w.get(2).copied().unwrap_or("")));
                tp(tx, "post.split.why.part", &[("n", w.get(1).copied().unwrap_or("").to_string()), ("why", inner)])
            } else {
                tx.raw("post.split.why.structure")
            };
            log.push(tp(tx, "post.split.failed", &[("why", reason)]));
            return None;
        }
    };
    let mut out = vec![];
    for p in parts {
        out.push((p.file, posted_text(&p.gcode, ap, tx, log)?));
    }
    Some(out)
}

/// Ergebnis wie GcodeResult in cam.ts
#[derive(Debug, Clone, Default)]
pub struct Made {
    /// None = kein G-Code (dann sagt `none`, warum – noGcodeMessage)
    pub gcode: Option<String>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
    /// die Hinweise aus `warnings`, dass die Spannmutter ans Material kommen kann (stehen auch in der Start-Liste)
    pub nut: Vec<String>,
    pub none: String,
    /// Werkzeug je Abschnitt (Fräse, lastSectionTools): Nummer in der Bibliothek (ab 1) und Name; None = ohne Werkzeug
    pub section_tools: Vec<Option<(u32, String)>>,
    /// gefräste Gewinde (lastThreads) – die 3D-Ansicht zeichnet daraus die Gewindegänge
    pub threads: Vec<crate::millgcode::ThreadInfo>,
    /// Fräse: was nicht so gefräst wird wie gezeichnet (fitwin.rs)
    pub missed: Vec<crate::toolfit::Row>,
}

/// Listen wie nach dem Öffnen (Job::libraries)
pub(crate) struct Libraries {
    pub tools: Vec<Value>,
    pub tool: Option<usize>,
    pub layers: Vec<Value>,
    pub layer: Option<usize>,
    /// Laser-Ebenen ohne Haken „Lasern“ (laserout.rs); leer, solange das Bett kein Laser-Bett ist
    pub layers_off: Vec<String>,
    pub cuts: Vec<Value>,
    pub cut: Option<usize>,
    /// Formen des aktiven Bettes (Kennungen umgehängt)
    pub bed: Vec<Value>,
    /// laserSettings / plasmaSettings (Felder ab Werk und gespeicherte)
    pub laser: Value,
    pub plasma: Value,
    /// Reihenfolge der Werkzeuge von Hand (Stellen in `tools`, null = ohne Werkzeug)
    pub tool_order: Vec<Value>,
}

impl Libraries {
    /// Wird die Form gelasert? (Haken an ihrer Laser-Ebene; auf anderen Betten immer ja)
    pub fn lasered(&self, s: &Value) -> bool {
        !crate::laserout::off(&self.layers_off, &self.layers, self.layer, s)
    }
}

/// Einstellung „Datei für Steuerung“ (loadPostSetting in post/postSetting.ts): gilt nur für die gespeicherte Datei
#[derive(Debug, Clone)]
pub struct PostSetting {
    pub id: String,
    pub inch: bool,
    pub tool_table: bool,
    /// eine Datei je Werkzeug
    pub split: bool,
}

impl PostSetting {
    pub fn load(st: &Settings) -> PostSetting {
        let mut p = PostSetting { id: posts::DEFAULT_POST.into(), inch: false, tool_table: true, split: false };
        let Some(o) = st.get("cnc_craft_post").map(|r| if r.is_empty() { "{}".to_string() } else { r }).and_then(|r| serde_json::from_str::<Value>(&r).ok()) else {
            return p;
        };
        if let Some(id) = o.get("id").and_then(Value::as_str) {
            p.id = str_of(&post_by_id(id), "id").unwrap_or(posts::DEFAULT_POST).to_string();
        }
        let flag = |k: &str| o.get(k).and_then(Value::as_bool);
        p.inch = flag("inch").unwrap_or(p.inch);
        p.tool_table = flag("toolTable").unwrap_or(p.tool_table);
        p.split = flag("split").unwrap_or(p.split);
        p
    }
}

/// Die Einstellung der Steuerung erreicht den Fräs-Auftrag beim Speichern einer Datei. In der App bis 13.12.2026 nicht
/// (generateGcodeFull rechnete erst nach der Warteschlange, als withPost postCtx schon zurückgesetzt hatte); seitdem hält
/// generateGcodeFull die Werte für seinen Lauf fest (cam.ts, withRunSettings). Das Probestück macht dieselbe Datei (Zwillinge).
const POST_CTX_REACHES_JOB: bool = true;

/// Alle Steuerungen (POSTS, core/src/posts.rs) in der Reihenfolge der Auswahl
pub fn post_list() -> Vec<Value> {
    posts::posts().ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

/// Eintrag der Steuerung (postById): unbekannt = die erste (GRBL)
fn post_by_id(id: &str) -> Value {
    let all = posts::posts().ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
    all.iter().find(|p| str_of(p, "id") == Some(id)).or(all.first()).cloned().unwrap_or(Value::Null)
}

/// Die gewählte Steuerung für diesen Auftrag (activePost): Laser und Plasma schreiben immer GRBL in mm
#[derive(Debug, Clone)]
pub struct ActivePost {
    pub def: Value,
    pub inch: bool,
    pub tool_table: bool,
    /// GRBL in mm: der Text bleibt, wie er ist
    pub plain: bool,
}

impl ActivePost {
    pub fn of(st: &Settings, router: bool) -> ActivePost {
        let set = PostSetting::load(st);
        let def = post_by_id(if router { &set.id } else { posts::DEFAULT_POST });
        let has_table = def.get("hasToolTable") == Some(&Value::Bool(true));
        let rewrite = def.get("rewrite") == Some(&Value::Bool(true));
        let inch = router && set.inch;
        ActivePost { tool_table: has_table && set.tool_table && !set.split, plain: !rewrite && !inch, inch, def }
    }
    pub fn rewrite(&self) -> bool {
        self.def.get("rewrite") == Some(&Value::Bool(true))
    }
    fn name(&self) -> String {
        str_of(&self.def, "name").unwrap_or("").to_string()
    }
    /// Endung der Datei ohne Punkt
    pub fn ext(&self) -> String {
        str_of(&self.def, "ext").unwrap_or("gcode").to_string()
    }
    /// Dateiname mit der Endung der Steuerung (postFileName)
    pub fn file_name(&self, name: &str) -> String {
        if self.plain {
            return name.to_string();
        }
        // name.replace(/\.[^./\\]+$/, "")
        let stem = match name.rfind('.') {
            Some(i) if i + 1 < name.len() && !name[i + 1..].contains(['/', '\\']) => &name[..i],
            _ => name,
        };
        format!("{stem}.{}", self.ext())
    }
    /// Endungen im Speichern-Dialog, die der Steuerung zuerst (postExtensions)
    pub fn extensions(&self) -> Vec<String> {
        let ext = self.ext();
        std::iter::once(ext.clone()).chain(EXTENSIONS.iter().filter(|e| **e != ext).map(|e| e.to_string())).collect()
    }
}

/// Text für die Datei (postedText in post/postExport.ts): Some = speichern, None = nicht (der Grund steht in `log`)
pub fn posted_text(neutral: &str, p: &ActivePost, tx: &Texts, log: &mut Vec<String>) -> Option<String> {
    if p.plain {
        return Some(neutral.to_string());
    }
    let unit = if p.inch { "inch" } else { "mm" };
    let name = p.name();
    // G-Code-Kommentare: bei Chinesisch auf Englisch (Texts::gc_raw)
    let note = |key: &str, v: &[(&str, String)]| jobtext::ascii(&jobtext::fill(&tx.gc_raw(key), v));
    let mut info = vec![note("post.gc.head", &[("name", name.clone()), ("unit", unit.into())]), note("post.gc.untested", &[])];
    if p.inch {
        info.push(note("post.gc.commentsMm", &[]));
    }
    if p.rewrite() {
        info.push(note(if p.tool_table { "post.gc.table" } else { "post.gc.pause" }, &[]));
    }
    for k in p.def.get("fileNotes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
        info.push(note(k.as_str().unwrap_or(""), &[]));
    }
    let def: crate::postproc::PostDef = match serde_json::from_value(p.def.clone()) {
        Ok(d) => d,
        Err(_) => return None,
    };
    let o = crate::postproc::PostOptions { inch: p.inch, tool_table: p.tool_table, info: Some(info), inch_note: Some(note("post.gc.unitInch", &[])) };
    let r = crate::postproc::post_process(neutral, &def, &o);
    if let Some(e) = &r.error {
        let msg = tp(tx, &format!("post.err.{}", e.code), &[("name", name), ("line", e.line.to_string()), ("text", e.text.clone())]);
        log.push(format!("{} {msg}", tx.raw("log.error")));
        return None;
    }
    let chk = crate::pathcheck::same_path(neutral, &r.gcode, p.inch, 0.02);
    if !chk.ok {
        let file = tx.raw(if chk.in_posted { "post.inPosted" } else { "post.inNeutral" });
        let msg = tp(tx, "post.verifyFail", &[("name", name), ("why", chk.why.clone()), ("line", chk.line.to_string()), ("file", file)]);
        log.push(format!("{} {msg}", tx.raw("log.error")));
        return None;
    }
    if let Ok(o) = serde_json::from_value::<crate::gcodelint::LintOptions>(json!({ "kind": "mill", "knife": crate::run::knife_text(tx) })) {
        let issues = crate::gcodelint::lint_gcode(&r.gcode, &o);
        if let Some(first) = issues.as_array().and_then(|a| a.first()) {
            let n = issues.as_array().map_or(0, Vec::len);
            let f = |k: &str| first.get(k).map(jobtext::js_string).unwrap_or_default();
            log.push(tp(tx, "job.lintWarn", &[("n", n.to_string()), ("line", f("line")), ("text", f("text")), ("rule", f("rule"))]));
        }
    }
    log.push(tp(tx, "post.done", &[("name", name.clone()), ("unit", unit.into()), ("dev", jsmath::to_fixed(chk.max_dev, 4))]));
    log.push(format!("{} {}", tx.raw("log.warning"), tp(tx, if p.rewrite() { "post.warnUntested" } else { "post.warnInch" }, &[("name", name)])));
    Some(r.gcode)
}

// ------------------------------------------------------------------ Texte wie t()/tMm() der App

/// t(key, params) / tMm(key, params) in Millimetern: Text wie gespeichert, Platzhalter der Reihe nach
fn tp(tx: &Texts, key: &str, params: &[(&str, String)]) -> String {
    jobtext::fill(&tx.raw(key), params)
}
fn num_s(v: f64) -> String {
    jsmath::js_num(v)
}

// ------------------------------------------------------------------ JavaScript-Werte

/// JSON.parse(JSON.stringify(v)): ganze Kommazahlen werden ganze Zahlen, -0 wird 0 (wie über die Brücke der App)
pub fn js_roundtrip(v: Value) -> Value {
    match v {
        Value::Number(n) if n.is_f64() => {
            let f = n.as_f64().unwrap_or(0.0);
            if f == 0.0 {
                json!(0)
            } else if f.fract() == 0.0 && f.abs() < 9.0e18 {
                if f < 0.0 { Value::Number(Number::from(f as i64)) } else { Value::Number(Number::from(f as u64)) }
            } else {
                Value::Number(n)
            }
        }
        Value::Array(a) => Value::Array(a.into_iter().map(js_roundtrip).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, js_roundtrip(v))).collect()),
        other => other,
    }
}
/// Wahrheitswert wie in JavaScript (`if (v)`)
pub(crate) fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
fn str_of<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}
fn id_of(v: &Value) -> Option<&str> {
    str_of(v, "id")
}
/// JSON.parse(localStorage.getItem(key)) – nur wenn es da und JSON ist
fn stored(st: &Settings, key: &str) -> Option<Value> {
    st.json(key).map(js_roundtrip)
}

// ------------------------------------------------------------------ Listen (Werkzeuge, Ebenen, Schnitte)

fn cut_data(job: Value) -> Value {
    serde_json::from_value::<cutdata::Job>(js_roundtrip(job)).map(|j| cutdata::run(&j)).unwrap_or(Value::Null)
}
fn layer_cuts(job: Value) -> Value {
    serde_json::from_value::<layercuts::Job>(js_roundtrip(job)).map(|j| layercuts::run(&j)).unwrap_or(Value::Null)
}
fn list(v: Value) -> Vec<Value> {
    match js_roundtrip(v) {
        Value::Array(a) => a,
        _ => vec![],
    }
}

/// Eine Liste der App (Werkzeuge, Laser-Ebenen oder Plasma-Schnitte) mit der gewählten Einstellung
struct Lib {
    items: Vec<Value>,
    /// Stelle des gewählten Eintrags (activeTool, activeLayer, activeCut)
    active: Option<usize>,
    /// fortlaufend für neue Kennungen (die App nimmt Zufall bzw. die Uhrzeit – im G-Code steht keine Kennung)
    next: usize,
    /// keine gespeicherte Liste: die App legt die Liste ab Werk an und speichert dabei auch ihre Einstellungen ab Werk
    /// (save() in laserLayers.ts / plasmaCuts.ts, bevor die gespeicherten Einstellungen gelesen werden)
    reset: bool,
    /// welche Bibliothek, und in welcher Sprache mitgelieferte Namen stehen (shipnames.rs)
    kind: crate::libdata::Kind,
    lang: String,
}

impl Lib {
    fn get(&self, id: Option<&str>) -> Option<&Value> {
        let id = id.filter(|i| !i.is_empty())?;
        self.items.iter().find(|x| id_of(x) == Some(id))
    }
    /// leere Kennung ("x?" aus Rust) → eine neue, wie cleanListInRust
    fn clean(&mut self, l: Vec<Value>) -> Vec<Value> {
        l.into_iter()
            .map(|mut e| {
                if id_of(&e) == Some("x?") {
                    e["id"] = json!(self.fresh("x"));
                }
                e
            })
            .collect()
    }
    fn fresh(&mut self, prefix: &str) -> String {
        loop {
            self.next += 1;
            let id = format!("{prefix}n{}", self.next);
            if self.get(Some(&id)).is_none() {
                return id;
            }
        }
    }
    /// Projekt öffnen (mergeProjectTools / mergeProjectLayers / mergeProjectCuts): fehlende Einträge übernehmen; gleiche
    /// Kennung mit anderen Werten → neue Kennung, die Formen werden umgehängt
    /// Werkzeuge der Projektdatei dazu (die Formen werden umgehängt); gibt die Reihenfolge von Hand (toolorder.rs) als
    /// Nummern in der Liste, null = Formen ohne Werkzeug
    fn merge_project(&mut self, p: &Project, all: &mut Vec<Value>) -> Vec<Value> {
        let at = all.len();
        // die gemerkten Kennungen ziehen wie Formen mit um
        all.extend(crate::toolorder::load(p).into_iter().map(|id| json!({ "toolId": id })));
        self.merge(tool_incoming(p.file_list("tools")), "tools", "t", all, &["toolId", "restToolId", "vClearToolId", "cutData.toolId", "ops[].toolId"]);
        all.drain(at..)
            .filter_map(|s| match str_of(&s, "toolId") {
                Some("") | None => Some(Value::Null),
                Some(id) => self.items.iter().position(|t| id_of(t) == Some(id)).map(|i| json!(i)),
            })
            .collect()
    }

    /// Laser-Ebenen der Projektdatei dazu; gibt die Kennungen der Ebenen ohne Haken „Lasern“, umgehängt wie die Formen
    fn merge_layers(&mut self, p: &Project, all: &mut Vec<Value>) -> Vec<String> {
        let at = all.len();
        all.extend(crate::laserout::ids(p).into_iter().map(|id| json!({ "laserLayerId": id })));
        self.merge(layer_incoming(p.file_list("laserLayers"), "laser"), "laser", "L", all, &["laserLayerId"]);
        all.drain(at..).filter_map(|s| str_of(&s, "laserLayerId").map(String::from)).collect()
    }

    fn merge(&mut self, mut incoming: Vec<Value>, kind: &str, prefix: &str, shapes: &mut [Value], fields: &[&str]) {
        if incoming.is_empty() {
            return;
        }
        crate::shipnames::for_gcode(self.kind, &mut incoming, &self.lang);
        let at = list(layer_cuts(json!({ "op": "same", "kind": kind, "own": self.items, "inc": incoming })));
        // erst alle neuen Kennungen, dann umhängen: die neue des einen kann die alte eines anderen sein
        let mut moved: Vec<(String, String)> = vec![];
        for (i, e) in incoming.into_iter().enumerate() {
            let old = id_of(&e).unwrap_or("").to_string();
            let same = at.get(i).and_then(Value::as_i64).filter(|&k| k >= 0).and_then(|k| self.items.get(k as usize));
            let new_id = match same {
                Some(s) => id_of(s).unwrap_or("").to_string(),
                None => {
                    let id = if self.get(Some(&old)).is_some() { self.fresh(prefix) } else { old.clone() };
                    let mut e = e;
                    e["id"] = json!(id);
                    self.items.push(e);
                    id
                }
            };
            if new_id != old {
                moved.push((old, new_id));
            }
        }
        for s in shapes.iter_mut().filter(|_| !moved.is_empty()) {
            for f in fields {
                // "ops[].toolId": jede weitere Bearbeitung der Form
                if let Some((a, b)) = f.split_once("[].") {
                    for v in s.get_mut(a).and_then(Value::as_array_mut).into_iter().flatten().filter_map(|x| x.get_mut(b)) {
                        if let Some((_, n)) = moved.iter().find(|(o, _)| v.as_str() == Some(o)) {
                            *v = json!(n);
                        }
                    }
                    continue;
                }
                // "cutData.toolId": Schnittwerte der Form (millProfiles.ts)
                let slot = match f.split_once('.') {
                    Some((a, b)) => s.get_mut(a).filter(|x| x.is_object()).and_then(|x| x.get_mut(b)),
                    None => s.get_mut(*f),
                };
                let Some(v) = slot else { continue };
                if let Some((_, n)) = moved.iter().find(|(o, _)| v.as_str() == Some(o)) {
                    *v = json!(n);
                }
            }
        }
    }
}

/// Werkzeug-Bibliothek (initToolLibrary): gespeicherte Liste, sonst zwei Fräser ab Werk; gewählt = gespeicherte Kennung
fn tool_lib(st: &Settings, tx: &Texts) -> Lib {
    let mut lib = Lib { items: vec![], active: None, next: 0, reset: false, kind: crate::libdata::Kind::Tools, lang: tx.lang.clone() };
    if let Some(raw @ Value::Array(_)) = stored(st, "cnc_craft_tool_library") {
        let l = list(cut_data(json!({ "op": "tools", "raw": raw })));
        lib.items = lib.clean(l);
    }
    if lib.items.is_empty() {
        lib.items = list(cut_data(json!({ "op": "defaultTools", "names": [tx.raw("lib.default1"), tx.raw("lib.default2")], "ramp": 3 })));
    }
    crate::shipnames::for_gcode(lib.kind, &mut lib.items, &lib.lang);
    let want = st.get("cnc_craft_active_tool_id");
    lib.active = want.and_then(|w| lib.items.iter().position(|x| id_of(x) == Some(w.as_str()))).or((!lib.items.is_empty()).then_some(0));
    lib
}
fn tool_incoming(raw: Option<&Value>) -> Vec<Value> {
    match raw {
        Some(v @ Value::Array(_)) => list(cut_data(json!({ "op": "tools", "raw": v }))),
        _ => vec![],
    }
}

/// Laser-Ebenen (initLaserLayers): gespeicherte Liste, sonst drei ab Werk; gewählt = gespeichert, sonst L1, sonst die erste
fn laser_lib(st: &Settings, tx: &Texts) -> Lib {
    let mut lib = Lib { items: vec![], active: None, next: 0, reset: false, kind: crate::libdata::Kind::Laser, lang: tx.lang.clone() };
    if let Some(raw @ Value::Array(_)) = stored(st, "cnc_craft_laser_layers") {
        let l = list(layer_cuts(json!({ "op": "laser", "raw": raw })));
        lib.items = lib.clean(l);
    }
    if lib.items.is_empty() {
        let names = [tx.raw("laser.defEngrave"), tx.raw("laser.defMark"), tx.raw("laser.defCut")];
        lib.items = list(layer_cuts(json!({ "op": "laserDefaults", "names": names })));
        lib.reset = true;
    }
    crate::shipnames::for_gcode(lib.kind, &mut lib.items, &lib.lang);
    let want = st.get("cnc_craft_active_laser_layer");
    let find = |id: &str| lib.items.iter().position(|x| id_of(x) == Some(id));
    lib.active = want.as_deref().and_then(find).or_else(|| find("L1")).or((!lib.items.is_empty()).then_some(0));
    lib
}
/// Plasma-Schnitte (initPlasmaCuts)
fn plasma_lib(st: &Settings, tx: &Texts) -> Lib {
    let mut lib = Lib { items: vec![], active: None, next: 0, reset: false, kind: crate::libdata::Kind::Plasma, lang: tx.lang.clone() };
    if let Some(raw @ Value::Array(_)) = stored(st, "cnc_craft_plasma_cuts") {
        let l = list(layer_cuts(json!({ "op": "plasma", "raw": raw })));
        lib.items = lib.clean(l);
    }
    if lib.items.is_empty() {
        let names = [tx.raw("plasma.def2"), tx.raw("plasma.def4"), tx.raw("plasma.def6")];
        lib.items = list(layer_cuts(json!({ "op": "plasmaDefaults", "names": names })));
        lib.reset = true;
    }
    crate::shipnames::for_gcode(lib.kind, &mut lib.items, &lib.lang);
    let want = st.get("cnc_craft_active_plasma_cut");
    lib.active = want.and_then(|w| lib.items.iter().position(|x| id_of(x) == Some(w.as_str()))).or((!lib.items.is_empty()).then_some(0));
    lib
}
fn layer_incoming(raw: Option<&Value>, op: &str) -> Vec<Value> {
    match raw {
        Some(v @ Value::Array(_)) => list(layer_cuts(json!({ "op": op, "raw": v }))),
        _ => vec![],
    }
}

/// Object.assign(defaults, rust(op)) – Einstellungen von Laser/Plasma (nur die Felder, die Rust übernimmt)
fn assign(mut base: Value, add: Value) -> Value {
    if let (Some(b), Value::Object(a)) = (base.as_object_mut(), add) {
        for (k, v) in a {
            b.insert(k, v);
        }
    }
    base
}

// ------------------------------------------------------------------ Material-Platte (stock.ts)

struct Plate {
    grid: stockgrid::Grid,
    used: Vec<u8>,
    w: f64,
    h: f64,
    thick: f64,
    own: bool,
}

/// Gespeicherte Platte der Maschinen-Art und des Bettes (getStock); ohne = frei, kein Rohteil
fn plate(st: &Settings, mode: &str, bed: usize) -> Option<Plate> {
    let key = format!("cnc_craft_stock_{mode}{}", if bed > 0 { format!("_bed{bed}") } else { String::new() });
    let d = stockgrid::plate_read(&st.get(&key)?, 20);
    let n = |k: &str| d.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    let (cols, rows) = (d.get("cols")?.as_u64()? as usize, d.get("rows")?.as_u64()? as usize);
    let used = stockgrid::decode(d.get("used").and_then(Value::as_str).unwrap_or(""), cols * rows);
    Some(Plate {
        grid: stockgrid::Grid { cols, rows, cell: n("cell"), x: n("x"), y: n("y") },
        used,
        w: n("w"),
        h: n("h"),
        thick: n("thick"),
        own: d.get("own") == Some(&Value::Bool(true)),
    })
}
impl Plate {
    fn has_used(&self) -> bool {
        self.used.iter().any(|&u| u != 0)
    }
    /// Liegt die Form mit Rand R auf verbrauchter Fläche? (shapeOnUsedArea, Zellen aus stockgrid.rs)
    fn on_used(&self, shape: &Value, big_r: f64) -> bool {
        let plain = if str_of(shape, "type") == Some("image") {
            let mut o = Map::new();
            for k in ["id", "type", "x", "y", "w", "h"] {
                if let Some(v) = shape.get(k) {
                    o.insert(k.into(), v.clone());
                }
            }
            Value::Object(o)
        } else {
            shape.clone()
        };
        let cells = stockgrid::footprint_flat(&js_roundtrip(plain), &self.grid, big_r);
        let (cols, rows) = (self.grid.cols as i32, self.grid.rows as i32);
        cells.chunks(2).any(|c| c[0] >= 0 && c[1] >= 0 && c[0] < cols && c[1] < rows && self.used[(c[1] * cols + c[0]) as usize] != 0)
    }
}

/// Sperrzonen aus den Formen (zonesFromShapes in keepOutShapes.ts): erster Pfad der Form in mm, Höhe und Luft abgesichert
pub fn keep_zones(view: &[Value]) -> Vec<Value> {
    view.iter()
        .filter(|s| truthy(s.get("keepOut")))
        .map(|s| {
            let pts: Vec<Value> = shapes::shape_to_paths(s)
                .first()
                .map(|p| p.pts.iter().map(|q| json!({ "x": q.x / MM_TO_PX, "y": q.y / MM_TO_PX })).collect())
                .unwrap_or_default();
            let ko = s.get("keepOut");
            let (height, margin) = keepout::keep_values(ko.and_then(|k| k.get("height")), ko.and_then(|k| k.get("margin")));
            json!({ "pts": pts, "height": height, "margin": margin })
        })
        .collect()
}

/// Schneidet das Programm irgendwo (G1, G2 oder G3)? Kommentare zählen nicht
fn cuts_anything(text: &str) -> bool {
    text.lines().any(|l| {
        let l = l.split(['(', ';']).next().unwrap_or("");
        // auch ohne Leerzeichen („G1X10“): jede G-Nummer der Zeile lesen
        let c: Vec<char> = l.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_ascii_uppercase()).collect();
        (0..c.len()).filter(|&i| c[i] == 'G').any(|i| {
            let n: String = c[i + 1..].iter().take_while(|c| c.is_ascii_digit() || **c == '.').collect();
            n.parse::<f64>().is_ok_and(|n| n == 1.0 || n == 2.0 || n == 3.0)
        })
    })
}

/// Dickster Fräser der Formen (widest in cam.ts): Werkzeug der Form, sonst das gewählte, sonst das erste; ohne 3 mm
fn widest(used: &[Value], tools: &Lib) -> f64 {
    const CONE: [&str; 8] = ["vbit", "chamfer", "countersink", "drill", "spotdrill", "taper", "roundover", "tslot"];
    let mut m = 0.0f64;
    for s in used {
        let tl = tools.get(str_of(s, "toolId")).or_else(|| tools.active.map(|i| &tools.items[i])).or(tools.items.first());
        let d = match tl {
            None => 3.0,
            Some(t) => {
                let dia = jobtext::js_number(t.get("diameter"));
                if CONE.contains(&str_of(t, "type").unwrap_or("")) {
                    dia
                } else {
                    let wear = if truthy(t.get("wearOffset")) { jobtext::js_number(t.get("wearOffset")) } else { 0.0 };
                    milljob::js_max(0.01, dia - wear)
                }
            }
        };
        // Math.max: NaN gewinnt
        m = if d.is_nan() || m.is_nan() { f64::NAN } else { m.max(d) };
    }
    m
}

/// +v.toFixed(2) als Text (fitWarnings)
fn mm2(v: f64) -> String {
    num_s(jsmath::to_fixed(v, 2).parse::<f64>().unwrap_or(f64::NAN))
}

// ------------------------------------------------------------------ der Auftrag

/// Alles, was „G-Code speichern“ für das aktive Bett braucht
pub struct Job<'a> {
    pub project: &'a Project,
    pub settings: &'a Settings,
    pub tx: &'a Texts,
    /// Einstellungen ($$) der verbundenen Maschine, None = keine verbunden (Drehachse: A-Achse da?)
    pub grbl: Option<&'a std::collections::HashMap<String, String>>,
}

/// Meldung, wenn Rust einen Auftrag nicht rechnen kann (refusalText in src/gcodeRust.ts)
pub(crate) fn refusal_text(why: &str, tx: &Texts) -> String {
    if why.contains("image is not loaded") {
        return tx.raw("gcw.imageLoading");
    }
    if why.contains("not a number") {
        return tx.raw("gcw.notNumber");
    }
    let clean: String = why.chars().filter(|c| c.is_ascii_alphanumeric() || " _.:,=/()+-".contains(*c)).take(160).collect();
    tp(tx, "gcw.rustNo", &[("why", clean)])
}

/// Hinweise aus Rust ({key, p}) in Sätze (tr in cam.ts)
fn warn_texts(ws: Option<&Value>, tx: &Texts) -> Vec<String> {
    ws.and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .map(|w| {
                    let p: Vec<(String, String)> = w
                        .get("p")
                        .and_then(Value::as_array)
                        .map(|ps| {
                            ps.iter()
                                .filter_map(|x| Some((x.get(0)?.as_str()?.to_string(), x.get(1).map(jobtext::js_string).unwrap_or_default())))
                                .collect()
                        })
                        .unwrap_or_default();
                    let refs: Vec<(&str, String)> = p.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
                    tp(tx, str_of(w, "key").unwrap_or(""), &refs)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Was der Fräs-Auftrag außer den Formen noch weiß (postCtx, MillExtra in camJob.ts)
struct Extra {
    /// Reihenfolge der Werkzeuge von Hand (toolorder.rs)
    tool_order: Vec<Value>,
    foreign: bool,
    table: bool,
    /// zweiseitig: Material unter der Oberseite je Form-Kennung (Zwiebelhaut), sonst null
    stock_under: Value,
    /// Laser: Quellbilder der Bild-Formen
    sources: gcodeimage::Sources,
    /// Laser: Formen, die dieser Lauf auslässt, und Umrisse, die der Fräser schneidet – nur für „innen oder außen?“
    around: Vec<Value>,
    milled: Vec<Value>,
}

/// Ergebnis der Fräse
struct Milled {
    gcode: String,
    warnings: Vec<String>,
    sections: Vec<Option<(u32, String)>>,
    threads: Vec<crate::millgcode::ThreadInfo>,
    missed: Vec<crate::toolfit::Row>,
}

/// Antwort des G-Code-Teils (RustInner in cam.ts)
enum Inner {
    /// G-Code (None = nichts zu tun), Hinweise, Werkzeug je Abschnitt, Gewinde
    Ok(Option<String>, Vec<String>, Vec<Option<(u32, String)>>, Vec<crate::millgcode::ThreadInfo>),
    /// dasselbe von der Fräse, dazu was sie ausgelassen hat
    Mill(Box<Milled>),
    /// Rust kann es nicht: der Grund
    No(String),
}

/// Ist ein Text „etwas“ (someText in cam.ts)?
fn some_text(v: &Value) -> bool {
    v.as_str().is_some_and(|s| !s.trim().is_empty())
}

impl Job<'_> {
    fn t(&self, key: &str) -> String {
        self.tx.raw(key)
    }

    /// Den G-Code des aktiven Bettes machen, wie für „Zur Maschine“ und die Simulation (ohne Post-Prozessor).
    /// Err = das kann das Probestück noch nicht
    pub fn make(&self) -> Result<Made, Refusal> {
        self.make_with(false, false)
    }

    /// Wie `make`, aber mit der Steuerung der Datei im Fräs-Auftrag (withPost um das sofortige generateGcode() – dort
    /// erreicht postCtx den Auftrag): die lange Platte beim Speichern für eine andere Steuerung (longwin.rs)
    pub(crate) fn make_in_post(&self) -> Result<Made, Refusal> {
        self.make_with(false, true)
    }

    /// Werkzeug-Bibliothek wie nach dem Öffnen (getTools, mit den Werkzeugen der Projektdatei), Stelle des gewählten und
    /// die Formen des aktiven Bettes mit umgehängten Werkzeugen
    pub(crate) fn tool_library(&self) -> (Vec<Value>, Option<usize>, Vec<Value>) {
        let l = self.libraries();
        (l.tools, l.tool, l.bed)
    }
    /// Kennung jedes Werkzeugs (Stelle wie in `tool_library`), wie sie in der Projektdatei steht: beim Zusammenlegen mit der
    /// Bibliothek kann ein Werkzeug der Datei hier eine neue bekommen – gespeichert wird immer die der Datei
    pub(crate) fn file_tool_ids(&self) -> Vec<String> {
        let mut tools = tool_lib(self.settings, self.tx);
        let inc = tool_incoming(self.project.data.get("tools"));
        let old: Vec<String> = inc.iter().map(|t| id_of(t).unwrap_or("").to_string()).collect();
        let mut probe: Vec<Value> = old.iter().map(|id| json!({ "toolId": id })).collect();
        tools.merge(inc, "tools", "t", &mut probe, &["toolId"]);
        let was = |id: &str| probe.iter().position(|p| str_of(p, "toolId") == Some(id)).map(|i| old[i].clone());
        tools.items.iter().map(|t| id_of(t).unwrap_or("")).map(|id| was(id).unwrap_or_else(|| id.to_string())).collect()
    }
    /// dazu die Reihenfolge der Werkzeuge von Hand (Stellen in der Liste, null = ohne Werkzeug)
    pub(crate) fn tool_library_order(&self) -> (Vec<Value>, Option<usize>, Vec<Value>, Vec<Value>) {
        let l = self.libraries();
        (l.tools, l.tool, l.bed, l.tool_order)
    }

    /// Nur die Laser-Ebenen wie in `libraries`, ohne die Formen zu kopieren (für jede neue Zeichnung, linelook.rs): Liste,
    /// Standard-Ebene und die Kennungen der Formen, die nach dem Übernehmen der Datei anders heißen (alt → neu)
    pub(crate) fn laser_layers(&self) -> (Vec<Value>, Option<usize>, std::collections::HashMap<String, String>) {
        let mut layers = laser_lib(self.settings, self.tx);
        let inc = layer_incoming(self.project.file_list("laserLayers"), "laser");
        let old: Vec<String> = inc.iter().filter_map(id_of).map(String::from).collect();
        let mut probe: Vec<Value> = old.iter().map(|id| json!({ "laserLayerId": id })).collect();
        layers.merge(inc, "laser", "L", &mut probe, &["laserLayerId"]);
        let new = probe.iter().map(|p| str_of(p, "laserLayerId").unwrap_or("").to_string());
        let renamed = old.into_iter().zip(new).filter(|(a, b)| a != b).collect();
        (layers.items, layers.active, renamed)
    }

    /// Werkzeuge, Laser-Ebenen und Plasma-Schnitte wie nach dem Öffnen (mit denen der Projektdatei), die gewählten,
    /// die Formen des aktiven Bettes mit umgehängten Kennungen und die Laser-/Plasma-Einstellungen (laserSettings,
    /// plasmaSettings) – was das Teilen in Stücke braucht (seamwin.rs)
    pub(crate) fn libraries(&self) -> Libraries {
        // nur das aktive Bett: die Formen der anderen gibt niemand weiter
        self.libraries_for(self.project.beds[self.project.active].to_vec())
    }
    /// Wie `libraries`, aber ohne die Formen (`bed` bleibt leer): für alles, was nur die Listen braucht und oft fragt.
    /// Eine große Zeichnung dafür zu kopieren würde man als Ruckeln merken
    pub(crate) fn lists(&self) -> Libraries {
        self.libraries_for(Vec::new())
    }
    fn libraries_for(&self, mut all: Vec<Value>) -> Libraries {
        let p = self.project;
        let st = self.settings;
        let mut tools = tool_lib(st, self.tx);
        let mut layers = laser_lib(st, self.tx);
        let mut cuts = plasma_lib(st, self.tx);
        let tool_order = tools.merge_project(p, &mut all);
        let layers_off = layers.merge_layers(p, &mut all);
        cuts.merge(layer_incoming(p.file_list("plasmaCuts"), "plasma"), "plasma", "P", &mut all, &["plasmaCutId"]);
        let mut laser = json!({ "sMax": 1000, "dynamic": true, "avoidCut": false, "optimizeOrder": true, "shareCuts": false, "cornerPower": false,
            "cornerAccel": 1000, "cornerMin": 20, "kerf": 0, "scanOffsets": [] });
        if let Some(s) = stored(st, "cnc_craft_laser_settings").filter(|_| !layers.reset) {
            laser = assign(laser, layer_cuts(json!({ "op": "laserSet", "s": s, "load": true })));
        }
        let mut plasma = json!({ "avoidCut": true });
        if let Some(s) = stored(st, "cnc_craft_plasma_settings").filter(|_| !cuts.reset) {
            plasma = assign(plasma, layer_cuts(json!({ "op": "plasmaSet", "s": s })));
        }
        let bed = all;
        let layers_off = if p.bed_mode(p.active) == "laser" { layers_off } else { vec![] };
        Libraries { tools: tools.items, tool: tools.active, layers: layers.items, layer: layers.active, layers_off, cuts: cuts.items, cut: cuts.active, bed, laser, plasma, tool_order }
    }

    /// toolChangeGcode (toolChange.ts): Datei mit Werkzeug-Tabelle immer „M6 T<n>“, sonst nur mit Wechsler (Einstellung
    /// tcM6 oder Magazin, das nur in eigenen Programmen) und Nummer; sonst „M0“
    pub(crate) fn tool_change_gcode(&self, num: usize, comment: &str, foreign: bool, table: bool) -> String {
        let probe = stored(self.settings, "cnc_craft_probe").filter(Value::is_object).unwrap_or(json!({}));
        let tc_m6 = probe.get("tcM6").map(|v| jobtext::js_number(Some(v))).filter(|v| v.is_finite()).unwrap_or(0.0);
        let rack = magazine::clean_magazine(&self.magazine_raw()).kind == "rack";
        if table || (tc_m6 != 0.0 || (rack && !foreign)) && num > 0 {
            format!("M6 T{num} {comment}")
        } else {
            format!("M0 {comment}")
        }
    }

    /// „G-Code speichern“ (exportGcodeToFile): G-Code für die gewählte Steuerung, Hinweise, Dateiname und Endungen.
    /// Gespeichert wird nur, wenn `text` da ist (sonst steht der Grund in `log`)
    pub fn file(&self, name: &str) -> Result<FileOut, Refusal> {
        let mill = self.project.bed_mode(self.project.active) == "mill";
        let made = self.make_with(true, false)?;
        let ap = ActivePost::of(self.settings, mill);
        let mut out = FileOut { name: ap.file_name(name), exts: ap.extensions(), log: vec![], text: None, parts: None, made };
        let Some(neutral) = out.made.gcode.clone() else { return Ok(out) };
        // eine Datei je Werkzeug und mehr als ein Werkzeug: ein Ordner mit einem ganzen Programm je Werkzeug (saveToolFiles)
        if PostSetting::load(self.settings).split && out.made.section_tools.len() > 1 {
            out.parts = Some(tool_files(&neutral, &out.made.section_tools, &out.name, &ap, self.tx, &mut out.log).unwrap_or_default());
            return Ok(out);
        }
        out.text = posted_text(&neutral, &ap, self.tx, &mut out.log);
        Ok(out)
    }

    fn make_with(&self, file: bool, in_post: bool) -> Result<Made, Refusal> {
        self.make_full(file, in_post, false)
    }

    /// Wie `make`, aber die Drehachse nicht umrechnen (generateGcodeFull mit flat – 3D-Ansicht, view3dwin.rs)
    pub(crate) fn make_flat(&self) -> Result<Made, Refusal> {
        self.make_full(false, false, true)
    }

    fn make_full(&self, file: bool, in_post: bool, flat: bool) -> Result<Made, Refusal> {
        let p = self.project;
        let st = self.settings;
        let mode = p.bed_mode(p.active).to_string();
        let (mill, laser, plasma) = (mode == "mill", mode == "laser", mode == "plasma");
        // Drehbank und Plotter (gcodeother.rs): Datei, „Zur Maschine“ und Simulation wie in der App (generateGcodeFull);
        // Plotter im Format HPGL gibt kein G-Code (plt.hpglHere) – die Datei schreibt dann der Plotter-Bereich (plotwin.rs)
        let other = mode == "lathe" || mode == "plotter";
        if !(mill || laser || plasma || other) {
            return Err(Refusal::Mode(mode));
        }
        // Steuerung (withPost in post/postExport.ts): nur für die Datei; dann lässt die Fräse weg, was nur der eigene
        // Sender kann (Nachmessen), und schreibt bei Werkzeug-Tabelle jedes Werkzeug mit Nummer – siehe POST_CTX_REACHES_JOB
        let (foreign, table) = if (file && POST_CTX_REACHES_JOB) || in_post {
            let ap = ActivePost::of(st, mill);
            (ap.rewrite(), ap.rewrite() && ap.tool_table)
        } else {
            (false, false)
        };
        // Fräs-Bett in Schritt 2 (laserstep.rs): ein Laser-Programm nur aus den Formen für den Laser
        let step2 = p.laser_step();
        let head = if step2 { crate::laserstep::Head::load(st) } else { Default::default() };
        // Drehachse (rotary.ts): Laser und Fräse rechnen Y um, Plasma nicht
        let rot = gcodesteps::Rotary::load(st);
        let rotary_on = rot.on;
        let wraps = rotary_on && !plasma && !flat;
        if step2 && rotary_on {
            // der Versatz neben der Spindel stimmt auf einem gedrehten Teil nicht
            let t = self.t("lst.noRotary");
            return Ok(Made { none: t.clone(), warnings: vec![t], ..Default::default() });
        }
        // zweiseitig: Bett-Einstellung, nur Fräse ohne Drehachse (activeSetup in twoSidedJob.ts)
        let setup = if mill && !rotary_on { p.bed_entry(p.active).and_then(|b| b.get("twoSided")).and_then(twosided::clean_setup).filter(|s| s.on) } else { None };

        // ---- die Formen: wie nach dem Öffnen (Listen übernehmen, Formen umhängen), nur die Vorderseite
        let mut all: Vec<Value> = p.beds.iter().flatten().cloned().collect();
        let mut tools = tool_lib(st, self.tx);
        let mut layers = laser_lib(st, self.tx);
        let mut cuts = plasma_lib(st, self.tx);
        let tool_order = tools.merge_project(p, &mut all);
        let layers_off = layers.merge_layers(p, &mut all);
        cuts.merge(layer_incoming(p.file_list("plasmaCuts"), "plasma"), "plasma", "P", &mut all, &["plasmaCutId"]);
        let start: usize = p.beds[..p.active].iter().map(Vec::len).sum();
        let bed_all = &all[start..start + p.beds[p.active].len()];
        let view: Vec<Value> = bed_all.iter().filter(|s| crate::drawlayers::made(s)).cloned().collect();
        // Zeichen-Ebenen: was deshalb nicht gefertigt wird, steht bei jedem Auftrag in den Hinweisen
        let left_out = crate::drawlayers::left_out(bed_all);
        let left_note = (left_out > 0 && !step2).then(|| tp(self.tx, "nat.dl.leftOut", &[("n", left_out.to_string())]));
        if other {
            let mut made = if mode == "lathe" { gcodeother::lathe(&view, st, self.tx) } else { gcodeother::plotter_gcode(&view, p.bed, st, self.tx) };
            made.warnings.extend(left_note);
            return Ok(made);
        }
        // zweiseitig: das Programm der gezeigten Seite, vorn mit Passstiften, dazu das Zwiebelhaut-Material
        let two = match &setup {
            Some(s) => {
                let raw = js_roundtrip(serde_json::to_value(s).unwrap_or(Value::Null));
                // gezeigt wird die Vorder- oder die Rückseite (bedst.rs view_side): immer das Programm der gezeigten Seite
                let hidden = gcodesteps::back_shapes(bed_all);
                let back = p.back_shown(p.active);
                let (front, rear, side) = if back { (&hidden, &view, "back") } else { (&view, &hidden, "front") };
                match gcodesteps::two_sided(&raw, front, rear, side, p.bed, &tools.items, tools.active, self.tx) {
                    Ok(t) => Some(t),
                    Err(e) => {
                        let mut made = Made::default();
                        made.warnings = vec![refusal_text(&format!("two-sided job: {e}"), self.tx)];
                        made.none = made.warnings[0].clone();
                        return Ok(made);
                    }
                }
            }
            None => None,
        };

        // Sperrzonen werden nie geschnitten; beim Fräsen ohne Drehachse heben sie Eilfahrten an (zonesFromShapes)
        let zones: Vec<Value> = if mill && !rotary_on { keep_zones(&view) } else { vec![] };
        let drawn: Vec<Value> = view.iter().filter(|s| !truthy(s.get("keepOut")) && !crate::laserstep::not_here(step2, &mode, s)).cloned().collect();
        // Laser-Ebenen ohne Haken „Lasern“ (laserout.rs) kommen nicht ins Programm und stehen in den Hinweisen
        let (quiet, shapes): (Vec<Value>, Vec<Value>) = drawn.iter().cloned().partition(|s| laser && crate::laserout::off(&layers_off, &layers.items, layers.active, s));
        let quiet_note = (!quiet.is_empty()).then(|| {
            let names: Vec<&str> = crate::costwin::layers_used(&layers.items, layers.active, &quiet).iter().filter_map(|l| str_of(l, "name")).collect();
            tp(self.tx, "laser.leftOut", &[("n", quiet.len().to_string()), ("names", names.join(", "))])
        });
        // ausgeblendet (laserview.rs) heißt nur unsichtbar: Was trotzdem gelasert wird, steht in den Hinweisen
        let mut veiled: Vec<String> = if laser { crate::laserview::of(p).into_iter().filter(|x| x.1.hidden).map(|x| x.0).collect() } else { vec![] };
        if !veiled.is_empty() {
            // Ebenen aus der Datei können hier eine neue Kennung haben
            let renamed = self.laser_layers().2;
            veiled.iter_mut().for_each(|id| if let Some(n) = renamed.get(id) { *id = n.clone() });
        }
        let unseen: Vec<Value> = shapes.iter().filter(|s| !veiled.is_empty() && crate::laserout::off(&veiled, &layers.items, layers.active, s)).cloned().collect();
        let unseen_note = (!unseen.is_empty()).then(|| {
            let names: Vec<&str> = crate::costwin::layers_used(&layers.items, layers.active, &unseen).iter().filter_map(|l| str_of(l, "name")).collect();
            tp(self.tx, "laser.view.made", &[("n", unseen.len().to_string()), ("names", names.join(", "))])
        });
        let for_laser = if mill { crate::laserstep::counts(&view).1 } else { 0 };

        // ---- verbrauchte Fläche (Material-Platte)
        let opts = stored(st, "cnc_craft_stock_options").filter(Value::is_object).unwrap_or(json!({}));
        let margin = Some(jobtext::js_number(opts.get("margin"))).filter(|m| m.is_finite() && *m >= 0.0).unwrap_or(2.0);
        let skip_used = opts.get("skipUsed").and_then(Value::as_bool).unwrap_or(true);
        // Schritt 2: Die Platte ist an dieser Stelle schon gefräst, das ist hier kein Fehler
        let plate = if step2 { None } else { plate(st, &mode, p.active) };
        let used_area = plate.as_ref().is_some_and(Plate::has_used);
        let radius = |s: &Value| -> f64 {
            if laser {
                0.15
            } else if plasma {
                let c = cuts.get(str_of(s, "plasmaCutId")).or_else(|| cuts.active.map(|i| &cuts.items[i]));
                let k = c.map(|c| jobtext::js_number(c.get("kerf"))).filter(|k| *k != 0.0 && !k.is_nan()).unwrap_or(1.5);
                k / 2.0
            } else {
                let tl = tools.get(str_of(s, "toolId")).or_else(|| tools.active.map(|i| &tools.items[i]));
                let d = tl.map(|t| jobtext::js_number(t.get("diameter"))).filter(|d| *d != 0.0 && !d.is_nan()).unwrap_or(3.0);
                d / 2.0
            }
        };
        let on_used = |s: &Value| plate.as_ref().is_some_and(|pl| pl.on_used(s, 2.0 * radius(s) + margin));
        let mut skipped = vec![false; shapes.len()];
        if skip_used && used_area && two.is_none() {
            let mut groups: Vec<&str> = vec![];
            for (i, s) in shapes.iter().enumerate() {
                if on_used(s) {
                    skipped[i] = true;
                    if let Some(g) = str_of(s, "groupId").filter(|g| !g.is_empty()) {
                        groups.push(g);
                    }
                }
            }
            for (i, s) in shapes.iter().enumerate() {
                if str_of(s, "groupId").is_some_and(|g| !g.is_empty() && groups.contains(&g)) {
                    skipped[i] = true;
                }
            }
        }
        let n_skipped = skipped.iter().filter(|&&x| x).count();
        let all_skipped = n_skipped > 0 && n_skipped == shapes.len();
        let used: Vec<Value> = shapes.iter().zip(&skipped).filter(|(_, &k)| !k).map(|(s, _)| s.clone()).collect();
        // Bildgravur: nur Bilder, deren Punkte genau wie im Fenster feststehen (gcodeimage.rs); Quellbild einmal je src
        let mut sources = gcodeimage::Sources::new();
        if laser {
            for s in used.iter().filter(|s| str_of(s, "type") == Some("image")) {
                if gcodeimage::check(s, &mut sources).is_err() {
                    return Err(Refusal::Images);
                }
            }
        }

        // ---- eigene Zeilen, Umrichter über M8
        let notes = [format!("({})", jobtext::ascii(&self.tx.gc("gc.own"))), format!("({})", jobtext::ascii(&self.tx.gc("gc.ownEnd")))];
        // Ok(None) = keine, Err = von Hand verändert und nicht brauchbar (own_lines in src-wasm/lib.rs)
        let own: Option<Result<gcodelines::Own, ()>> = st.get("cnc_craft_gcode_lines").filter(|r| !r.is_empty()).and_then(|raw| match gcodelines::stored(&raw, &mode) {
            Ok(None) => None,
            Ok(Some(mut o)) => {
                o.notes = notes.to_vec();
                Some(Ok(o))
            }
            Err(()) => Some(Err(())),
        });
        let spindle = st
            .get("cnc_craft_mill_spindle")
            .filter(|r| mill && !r.is_empty())
            .map(|raw| json!({ "raw": raw, "on": self.tx.gc("gc.vfdOn"), "off": self.tx.gc("gc.vfdOff"), "spinUp": self.tx.gc("gc.spinUp") }));

        // ---- der G-Code der Formen
        let for_inner: Vec<Value> = match &two {
            Some(t) if !t.pins.is_empty() => used.iter().chain(&t.pins).cloned().collect(),
            _ => used.clone(),
        };
        let around: Vec<Value> = if laser { quiet.iter().cloned().chain(shapes.iter().zip(&skipped).filter(|(_, &k)| k).map(|(s, _)| s.clone())).collect() } else { vec![] };
        let milled: Vec<Value> = if step2 {
            view.iter().filter(|s| !truthy(s.get("keepOut")) && !crate::laserstep::not_here(false, "mill", s) && str_of(s, "millingMode").is_none_or(|m| m.is_empty() || m == "outside")).cloned().collect()
        } else {
            vec![]
        };
        let extra = Extra { tool_order, foreign, table, stock_under: two.as_ref().map_or(Value::Null, |t| t.stock_under.clone()), sources, around, milled };
        let inner = self.inner(&mode, &for_inner, &tools, &layers, &cuts, own.as_ref().and_then(|o| o.as_ref().ok()), &extra);
        let mut made = Made::default();
        let (mut g, sections) = match inner {
            Inner::No(why) if why == "only images" || why == "no shapes" => {
                let images = for_inner.iter().filter(|s| str_of(s, "type") == Some("image")).count();
                let folds = if plasma { for_inner.iter().filter(|s| str_of(s, "type") != Some("image") && truthy(s.get("foldLine"))).count() } else { 0 };
                if images > 0 {
                    made.warnings.push(tp(self.tx, "img.onlyLaser", &[("n", images.to_string())]));
                }
                if folds > 0 {
                    made.warnings.push(tp(self.tx, "fold.plasmaSkipped", &[("n", folds.to_string())]));
                }
                (None, vec![])
            }
            Inner::No(why) => {
                // refuse() in cam.ts: eine Meldung, kein G-Code, keine Hinweise zur Platte
                made.warnings = vec![refusal_text(&why, self.tx)];
                made.none = made.warnings[0].clone();
                return Ok(made);
            }
            Inner::Mill(m) => {
                (made.warnings, made.threads, made.missed) = (m.warnings, m.threads, m.missed);
                (Some(m.gcode), m.sections)
            }
            Inner::Ok(gcode, warnings, sections, threads) => {
                made.warnings = warnings;
                made.threads = threads;
                (gcode, sections)
            }
        };
        made.section_tools = sections;

        // ---- Schritte danach (gcodefinish.rs) und ihre Hinweise
        // passt es ins Rohteil (stockBoxes): nicht zweiseitig, nicht mit Drehachse (außer Plasma)
        let plate_own = plate.as_ref().filter(|pl| pl.own && two.is_none() && !wraps);
        let fit = plate_own.map(|pl| {
            let boxes: Vec<Value> = used
                .iter()
                .filter_map(|s| shapes::shape_bounds(s))
                .map(|b| json!({ "x0": b.min_x / MM_TO_PX, "y0": b.min_y / MM_TO_PX, "x1": b.max_x / MM_TO_PX, "y1": b.max_y / MM_TO_PX }))
                .collect();
            json!({ "boxes": boxes, "stock": { "x": pl.grid.x, "y": pl.grid.y, "w": pl.w, "h": pl.h } })
        });
        if let Some(inner_g) = g.take() {
            let inner_g = if step2 { crate::laserstep::shifted(&inner_g, head.off, &notes[0], &notes[1]) } else { inner_g };
            let arc = stored(st, "cnc_craft_arc_fit").filter(Value::is_object).unwrap_or(json!({}));
            let arc_on = mill && !rotary_on && arc.get("on") == Some(&Value::Bool(true));
            let tol = Some(jobtext::js_number(arc.get("tol"))).filter(|t| t.is_finite() && *t > 0.0).map_or(0.01, |t| t.clamp(0.001, 0.1));
            let own_ok = own.as_ref().and_then(|o| o.as_ref().ok());
            let keep = if zones.is_empty() {
                Value::Null
            } else {
                json!({ "zones": zones, "radius": widest(&used, &tools) / 2.0, "note": format!("({})", jobtext::ascii(&self.tx.gc("gc.keepOut"))) })
            };
            // gewölbtes Teil (curvewin.rs): nur auf einem Laser-Bett ohne Drehachse
            // mit allen gezeichneten Formen: die Mitte der Wölbung darf nicht mit den Haken der Laser-Ebenen wandern
            let curve = if laser && !step2 && !rotary_on { crate::curvewin::step(p.bed_entry(p.active), &drawn, st, self.tx) } else { None };
            let curve = match curve.transpose() {
                Ok(c) => c,
                Err(why) => return Ok(Made { none: why.clone(), warnings: vec![why], ..Default::default() }),
            };
            let steps = json!({
                "arc": if arc_on { json!({ "tol": tol }) } else { Value::Null },
                "keep": keep,
                "rotary": if wraps && rot.check(laser, self.grbl, self.tx).0.is_none() { rot.step(laser, self.tx) } else { Value::Null },
                "fit": fit.clone().unwrap_or(Value::Null),
                "own": own_ok.map(|o| json!(o)).unwrap_or(Value::Null),
                "spindle": spindle.clone().unwrap_or(Value::Null),
                "surface": curve.unwrap_or(Value::Null),
            });
            let any = steps.as_object().is_some_and(|o| o.values().any(|v| !v.is_null()));
            let r = if any {
                match serde_json::from_value::<gcodefinish::Steps>(js_roundtrip(steps)) {
                    Ok(parsed) => Some(js_roundtrip(gcodefinish::finish(inner_g.clone(), &parsed))),
                    // ohne die Schritte kein G-Code (die App bricht dann ab)
                    Err(e) => {
                        made.warnings = vec![refusal_text(&format!("gcode_finish: {e}"), self.tx)];
                        made.none = made.warnings[0].clone();
                        made.notes.clear();
                        return Ok(made);
                    }
                }
            } else {
                None
            };
            let mut out = Some(inner_g);
            // mit Drehachse gibt es keine feste Fläche → Sperrzonen nur als Hinweis
            if mill && rotary_on && view.iter().any(|s| truthy(s.get("keepOut"))) {
                made.warnings.push(self.t("ko.rotary"));
            }
            if let Some(e) = r.as_ref().map(|r| &r["surfaceError"]).filter(|e| e.is_object()) {
                let why = crate::curvewin::refused(e, self.tx);
                return Ok(Made { none: why.clone(), warnings: vec![why], ..Default::default() });
            }
            if let Some(r) = &r {
                let sf = &r["surface"];
                if sf.is_object() {
                    made.notes.push(crate::curvewin::note(sf, self.tx));
                    if sf["steep"].as_f64().is_some_and(|d| d > 45.0) {
                        made.warnings.push(self.t("curve.steep"));
                    }
                }
                let a = &r["arc"];
                if truthy(a.get("arcs")) {
                    let (before, after) = (a["before"].as_f64().unwrap_or(0.0), a["after"].as_f64().unwrap_or(0.0));
                    let pct = jsmath::js_round((1.0 - after / before) * 100.0);
                    made.notes.push(tp(
                        self.tx,
                        "arc.result",
                        &[("before", num_s(before)), ("after", num_s(after)), ("arcs", num_s(a["arcs"].as_f64().unwrap_or(0.0))), ("pct", num_s(pct))],
                    ));
                }
                // Sperrzonen: Hinweise wie in finish (gcodePrep)
                let k = &r["keep"];
                let raised = k["raised"].as_f64().unwrap_or(0.0);
                if raised != 0.0 {
                    made.notes.push(tp(self.tx, "ko.raised", &[("n", num_s(raised))]));
                }
                if k["unsure"].as_bool() == Some(true) {
                    made.warnings.push(self.t("ko.unsure"));
                }
                for h in k["hits"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
                    let key = if str_of(h, "kind") == Some("cut") { "ko.hitCut" } else { "ko.hitRapid" };
                    let label = str_of(h, "label").filter(|l| !l.is_empty()).unwrap_or("?").to_string();
                    let zone = h["zone"].as_f64().unwrap_or(0.0) + 1.0;
                    made.warnings.push(tp(self.tx, key, &[("zone", num_s(zone)), ("form", label)]));
                }
                if !wraps {
                    out = r["gcode"].as_str().map(String::from);
                }
            }
            if wraps {
                out = rot.notes(&used, laser, r.as_ref(), self.grbl, self.tx, &mut made.warnings);
            }
            g = out;
            // Hinweise zur Platte, zum Rohteil und zu den eigenen Zeilen (finish in gcodePrep)
            if n_skipped > 0 && !all_skipped {
                made.warnings.push(tp(self.tx, "stock.skipped", &[("n", n_skipped.to_string())]));
            } else if g.is_some() && used_area && two.is_none() {
                let bad = shapes.iter().filter(|s| on_used(s)).count();
                if bad > 0 {
                    made.warnings.push(tp(self.tx, "stock.gcodeWarn", &[("n", bad.to_string())]));
                }
            }
            if let (Some(_), Some(f), Some(pl)) = (&g, r.as_ref().map(|r| &r["fit"]).filter(|f| f.is_object()), plate_own) {
                let outside = f["outside"].as_f64().unwrap_or(0.0);
                if outside != 0.0 {
                    made.warnings.push(tp(self.tx, "stock.outside", &[("n", num_s(outside)), ("w", mm2(pl.w)), ("h", mm2(pl.h))]));
                }
                let deep = -f["deepest"].as_f64().unwrap_or(0.0);
                if mill && pl.thick > 0.0 && deep > pl.thick + 1.0 {
                    made.warnings.push(tp(self.tx, "stock.tooDeep", &[("z", mm2(deep)), ("t", mm2(pl.thick)), ("d", mm2(deep - pl.thick))]));
                }
            }
            // Spannmutter: geht ein Werkzeug tiefer, als es aus der Spannzange schaut? (stickout.rs; mit Drehachse ist Z0 die Achse)
            if let Some(code) = g.as_deref().filter(|_| mill && !rotary_on) {
                let by: Vec<Option<&Value>> = made.section_tools.iter().map(|t| t.as_ref().and_then(|t| tools.items.get((t.0 as usize).checked_sub(1)?))).collect();
                made.nut = crate::stickout::job_warnings(code, &by, self.tx);
                made.warnings.extend(made.nut.iter().cloned());
            }
            // Luft (M8) schaltet bei einem Umrichter am Kühlmittel-Ausgang die Spindel ein (spindlestart.rs)
            let m8 = || crate::spindlestart::stored(st.get(crate::spindlestart::KEY).as_deref()).m8;
            if step2 && g.as_deref().is_some_and(crate::laserstep::switches_m8) && m8() {
                let t = self.t("lst.airSpindle");
                return Ok(Made { none: t.clone(), warnings: vec![t], ..Default::default() });
            }
            if g.is_some() && head.off != [0.0, 0.0] {
                made.notes.push(tp(self.tx, "lst.offIn", &[("x", num_s(head.off[0])), ("y", num_s(head.off[1]))]));
            }
            if g.is_some() {
                match &own {
                    Some(Ok(_)) => made.notes.push(self.t("glines.in")),
                    Some(Err(())) => made.warnings.push(self.t("glines.bad")),
                    None => {}
                }
            }
            // zweiseitig: Kopfzeilen über das Programm, Hinweise der beiden Seiten
            if let (Some(code), Some(t)) = (g.as_mut(), &two) {
                *code = format!("{}{code}", t.header);
                made.warnings.extend(t.warnings.iter().cloned());
            }
        } else if n_skipped > 0 && !all_skipped {
            made.warnings.push(tp(self.tx, "stock.skipped", &[("n", n_skipped.to_string())]));
        }
        made.gcode = g;
        made.warnings.extend(left_note);
        made.warnings.extend(quiet_note);
        made.warnings.extend(unseen_note);
        if for_laser > 0 {
            made.notes.push(tp(self.tx, "lst.later", &[("n", for_laser.to_string())]));
        }
        // Fräse: ein Programm ohne einen einzigen Schnitt ist kein Job (z. B. V-Carve ohne V-Stichel). Sonst öffnet sich eine
        // leere Simulation und der Grund steht nur im Protokoll (Issue #28)
        let empty = mill && made.gcode.as_deref().is_some_and(|t| !cuts_anything(t));
        if empty {
            made.gcode = None;
        }
        if made.gcode.is_none() {
            let why = if empty {
                "gc.noCuts"
            } else if step2 {
                "lst.nothing"
            } else if for_laser > 0 {
                "lst.onlyLaser"
            } else {
                "gcw.noObjects"
            };
            made.none = if all_skipped { self.t("stock.allSkipped") } else { made.warnings.first().cloned().unwrap_or_else(|| self.t(why)) };
        }
        Ok(made)
    }

    /// Der G-Code der Formen (innerGen in cam.ts)
    fn inner(&self, mode: &str, shapes: &[Value], tools: &Lib, layers: &Lib, cuts: &Lib, own: Option<&gcodelines::Own>, extra: &Extra) -> Inner {
        if shapes.is_empty() {
            return Inner::No("no shapes".into());
        }
        let p = self.project;
        let bed = json!({ "w": p.bed[0], "h": p.bed[1] });
        let tx = self.tx;
        let map = |keys: &[&str], f: &dyn Fn(&str) -> String| -> Value { Value::Object(keys.iter().map(|k| (k.to_string(), json!(f(k)))).collect()) };
        if mode == "laser" {
            let st = self.settings;
            let mut settings = json!({ "sMax": 1000, "dynamic": true, "avoidCut": false, "optimizeOrder": true, "shareCuts": false, "cornerPower": false,
                "cornerAccel": 1000, "cornerMin": 20, "kerf": 0, "scanOffsets": [] });
            if let Some(s) = stored(st, "cnc_craft_laser_settings").filter(|_| !layers.reset) {
                settings = assign(settings, layer_cuts(json!({ "op": "laserSet", "s": s, "load": true })));
            }
            if p.laser_step() {
                settings["sMax"] = json!(s_max_now(p, st, tx, self.grbl));
            }
            const TEXTS: [&str; 23] = ["gc.unitMm", "gc.absolute", "lgc.header", "lgc.m4", "lgc.m3", "lgc.zUp", "lgc.airOn", "lgc.pass", "lgc.fill", "gc.orderOpt",
                "lgc.zDown", "lgc.leadIn", "gc.tab", "lgc.zBack", "lgc.airOff", "lgc.laserOff", "gc.park", "gc.end", "gc.avoid", "lgc.layer", "lgc.image", "lgc.part", "lgc.partRest"];
            const WARN: [&str; 7] = ["lgw.openNoFill", "lgw.ringRest", "lgw.tooManyLines", "lgw.zStep", "lst.noZStep", "cut.startInTab", "tcard.w.zJob"];
            let modes = ["line", "fill", "fill+line"].map(|m| format!("laser.mode.{m}"));
            // Bilder: die gerasterten Punkte bleiben hier (Rohdaten für lasergcode), laser_job bekommt nur ihre Maße
            let mut blobs: std::collections::HashMap<usize, Vec<u8>> = std::collections::HashMap::new();
            let mut sent = Vec::with_capacity(shapes.len());
            for s in shapes {
                if str_of(s, "type") != Some("image") {
                    sent.push(s.clone());
                    continue;
                }
                // Ebene des Bildes: ihre Füll-Einstellungen gelten auch für das Bild, wenn es das so will (imgscan.rs)
                let layer = laserjob::layer_of(s, &layers.items, layers.active.map(|i| &layers.items[i])).ok().flatten();
                match gcodeimage::prepare(s, layer.as_ref(), &extra.sources) {
                    Ok(Some(passes)) => {
                        for (small, blob) in passes {
                            blobs.insert(sent.len(), blob);
                            sent.push(small);
                        }
                    }
                    Ok(None) => return Inner::No("an image is not loaded yet".into()),
                    Err(e) => return Inner::No(e),
                }
            }
            let args = json!({
                "shapes": sent, "layers": layers.items, "active": layers.active.map(|i| layers.items[i].clone()), "settings": settings, "bed": bed,
                "tmm": map(&TEXTS, &|k| tx.gc_raw(k)),
                "t": Value::Object(modes.iter().map(|k| (k.clone(), json!(tx.gc_raw(k)))).collect()),
                "warnTexts": map(&WARN, &|k| tx.raw(k)),
                "record": false, "around": extra.around, "milled": extra.milled,
            });
            let r = match laserjob::run(&js_roundtrip(args)) {
                Ok(r) => js_roundtrip(r),
                Err(e) => return Inner::No(format!("job failed: Error: {e}")),
            };
            let Some(mut job) = r.get("job").filter(|j| j.is_object()).cloned() else {
                return Inner::No(str_of(&r, "no").unwrap_or("no job").to_string());
            };
            if let Some(o) = own.filter(|o| !o.between.is_empty()) {
                let between: Vec<String> = std::iter::once(o.notes[0].clone()).chain(o.between.iter().cloned()).chain(std::iter::once(o.notes[1].clone())).collect();
                job["between"] = json!(between);
            }
            // der Laser sitzt neben der Spindel: Z bleibt auf der Starthöhe, sonst führe der Fräser mit nach unten
            if p.laser_step() {
                job["zFixed"] = json!(true);
            }
            let data: Vec<u8> = r["blobOrder"].as_array().map(Vec::as_slice).unwrap_or(&[]).iter().filter_map(|i| i.as_u64().and_then(|i| blobs.get(&(i as usize)))).flatten().copied().collect();
            let out = serde_json::from_value::<lasergcode::Job>(js_roundtrip(job))
                .map_err(|e| e.to_string())
                .and_then(|j| lasergcode::generate(&j, &data))
                .and_then(|o| serde_json::to_value(o).map_err(|e| e.to_string()));
            return match out {
                Ok(o) if some_text(&o["gcode"]) => Inner::Ok(o["gcode"].as_str().map(String::from), warn_texts(o.get("warnings"), tx), vec![], vec![]),
                Ok(_) => Inner::No("laser_generate: answer not usable".into()),
                Err(e) => Inner::No(format!("laser_generate: {e}")),
            };
        }
        // Bilder gibt es nur beim Laser – nur Bilder: das sagt die Meldung (img.onlyLaser)
        let images = shapes.iter().filter(|s| str_of(s, "type") == Some("image")).count();
        let rest: Vec<&Value> = shapes.iter().filter(|s| str_of(s, "type") != Some("image")).collect();
        if rest.is_empty() {
            return Inner::No("only images".into());
        }
        if mode == "plasma" {
            let mut settings = json!({ "safeZ": 10, "useZ": true, "probe": false, "probeOffset": 0, "probeDist": 100, "overcut": 1, "thc": "none", "thcOut": "M8",
                "antiDive": 5, "smallHole": 25, "holeSpeed": 60, "avoidCut": true, "optimizeOrder": true, "shareCuts": false, "spotMax": 0, "spotTime": 100,
                "probeSkip": 0, "spread": false });
            if let Some(s) = stored(self.settings, "cnc_craft_plasma_settings").filter(|_| !cuts.reset) {
                settings = assign(settings, layer_cuts(json!({ "op": "plasmaSet", "s": s })));
            }
            const TEXTS: [&str; 40] = ["gc.unitMm", "gc.absolute", "pgc.torchOffStart", "pgc.thcOff", "pgc.thcHal", "pgc.header", "gc.safeZ", "gc.avoid",
                "pgc.probeSkip", "pgc.probe", "pgc.probeSet", "pgc.thcOn", "pgc.spread", "gc.orderOpt", "pgc.spot", "pgc.pierceHeight", "pgc.torchOn",
                "pgc.spotTime", "pgc.torchOff", "pgc.pierce", "pgc.smallHole", "gc.tab", "pgc.pierceDelay", "pgc.cutHeight", "pgc.antiDive",
                "pgc.smallHoles", "pgc.spots", "pgc.probesSaved", "pgc.skipped", "pgc.probeClear", "gc.park", "gc.end", "pgc.cut",
                "pgc.scrap", "pgc.scrapPause", "pgc.corner", "pgc.pierceWait", "pgc.pierceMove", "pgc.edge", "pgc.edgeDelay"];
            const WARN: [&str; 10] = ["pgw.leadPart", "pgw.moveShort", "fold.plasmaSkipped", "pgw.thcProbe", "pgw.probeSkipThc", "pgw.tooSmall", "pgw.leadShort", "cut.plasmaDir", "cut.startInTab", "pgw.skipped"];
            let fallback = cuts.active.or((!cuts.items.is_empty()).then_some(0)).and_then(|i| id_of(&cuts.items[i])).map(String::from);
            // Start am Blechrand: nur mit einer eingestellten Platte, das Bett ist kein Blechrand
            let sheet = crate::stripswin::plate(self.settings, "plasma", self.project.active).filter(|_| settings["edgeMax"].as_f64().unwrap_or(0.0) > 0.0);
            let args = json!({
                "shapes": rest, "cuts": cuts.items, "fallback": fallback, "settings": settings, "bed": bed, "sheet": sheet,
                "tmm": map(&TEXTS, &|k| tx.gc_raw(k)), "warnTexts": map(&WARN, &|k| tx.raw(k)), "record": false,
            });
            let r = match plasmajob::run(&js_roundtrip(args)) {
                Ok(r) => js_roundtrip(r),
                Err(e) => return Inner::No(format!("job failed: Error: {e}")),
            };
            let Some(job) = r.get("job").filter(|j| j.is_object()).cloned() else {
                return Inner::No(str_of(&r, "no").unwrap_or("no job").to_string());
            };
            let out = serde_json::from_value::<plasmagcode::Job>(js_roundtrip(job))
                .map_err(|e| e.to_string())
                .and_then(|j| plasmagcode::generate(&j))
                .and_then(|o| serde_json::to_value(o).map_err(|e| e.to_string()));
            return match out {
                Ok(o) if o["gcode"].is_null() || some_text(&o["gcode"]) => {
                    let mut w = warn_texts(o.get("warnings"), tx);
                    if images > 0 {
                        w.insert(0, tp(tx, "img.onlyLaser", &[("n", images.to_string())]));
                    }
                    Inner::Ok(o["gcode"].as_str().map(String::from), w, vec![], vec![])
                }
                Ok(_) => Inner::No("plasma_generate: answer not usable".into()),
                Err(e) => Inner::No(format!("plasma_generate: {e}")),
            };
        }
        // Fräse (millJob in src/camJob.ts)
        self.mill(&rest, images, tools, extra)
    }

    fn mill(&self, rest: &[&Value], images: usize, tools: &Lib, extra: &Extra) -> Inner {
        let (foreign, table) = (extra.foreign, extra.table);
        let st = self.settings;
        let tx = self.tx;
        const TEXTS: [&str; 42] = ["gc.tslot", "gc.roundover", "gc.vclear", "gc.vfinish", "gc.unitMm", "gc.absolute", "gc.safeZ", "gc.tool", "gc.spindleOn", "gc.spinUp", "gc.feed", "gc.shape", "gc.tab", "gc.ramp",
            "gc.cutData", "gc.circleTooSmall", "gc.toolTooBig", "gc.spindleOff", "gc.park", "gc.end", "gc.toolList", "gc.toolListItem", "gc.toolChange", "gc.helix",
            "gc.finish", "gc.face", "gc.drill", "gc.peck", "gc.chamfer", "gc.thread", "gc.vcarve", "gc.vplug", "gc.skin", "gc.skinCutAll", "gc.skinCut", "gc.flute",
            "gc.trochoid", "gc.rest", "gc.restNone", "gc.toolLoad", "gc.start", "gc.knife"];
        const TEXTS_UI: [&str; 4] = ["gc.threadIn", "gc.threadOut", "gc.threadLeft", "gc.threadRight"];
        const NO_CONTOUR: [&str; 8] = ["vbit", "drill", "spotdrill", "reamer", "countersink", "threadmill", "taper", "roundover"];
        // Einstellungen des Werkzeug-Rechners (toolSettings): Werte ab Werk, darüber das Gespeicherte
        let mut tool_settings = json!({ "minRpm": 0, "maxRpm": 24000, "maxFeed": 3000, "spindleW": 0, "material": "softwood", "rigid": "normal", "router": "none", "dial": "" });
        if let Some(Value::Object(o)) = stored(st, "cnc_craft_tool_settings") {
            for (k, v) in o {
                tool_settings[k] = v;
            }
        }
        // Vorschub-Anpassung, Messen, Werkzeugwechsel (feedAdapt.ts, probe.ts, toolChange.ts)
        let fa = stored(st, "cnc_craft_feed_adapt").filter(Value::is_object).unwrap_or(json!({}));
        let fa_on = fa.get("on").and_then(Value::as_bool).unwrap_or(false);
        let fa_min = Some(jobtext::js_number(fa.get("minPct"))).filter(|v| v.is_finite()).map_or(50.0, |v| jsmath::js_round(v).clamp(10.0, 100.0));
        let probe = stored(st, "cnc_craft_probe").filter(Value::is_object).unwrap_or(json!({}));
        let pn = |k: &str, d: f64| probe.get(k).map(|v| jobtext::js_number(Some(v))).filter(|v| v.is_finite()).unwrap_or(d);
        let (dr_on, dr_min, tc_mode, tc_pos) = (pn("drOn", 0.0), pn("drMin", 60.0), pn("tcMode", 0.0), pn("tcPos", 0.0));
        let changes: Vec<String> = (0..=tools.items.len()).map(|n| self.tool_change(n, table, foreign)).collect();
        let inverted = st.get("cnc_craft_spindle_invert").as_deref() == Some("1");
        let warn_keys: Vec<&str> = tx.en_keys().into_iter().filter(|k| k.starts_with("gcw.") || k.starts_with("cut.") || *k == "img.onlyLaser").collect();
        let mut texts = Map::new();
        for k in TEXTS {
            texts.insert(k.into(), json!(jobtext::ascii(&tx.gc_raw(k))));
        }
        for k in TEXTS_UI {
            texts.insert(k.into(), json!(jobtext::ascii(&tx.gc_raw(k))));
        }
        // Ersatz-Tiefe und Taschen-Art liest die App aus den Feldern der Seite (cam.ts); hier aus der Sitzung (rpanel.rs)
        let fallback_depth = st.get("dim-depth").map(|v| crate::rpanel::parse_float(&v)).filter(|d| d.is_finite()).unwrap_or(-2.0);
        let pocket_strategy = match st.get("dim-pocket-strategy").as_deref() {
            Some("spiral") => "spiral",
            Some("adaptive") => "adaptive",
            _ => "linear",
        };
        let args = json!({
            "shapes": rest, "fallbackDepth": fallback_depth, "pocketStrategy": pocket_strategy, "images": images, "stockUnder": extra.stock_under,
            "lib": tools.items, "libLen": tools.items.len(), "active": tools.active,
            "toolSettings": tool_settings, "foreign": foreign, "toolTable": table,
            "changes": changes,
            "typeNames": Value::Object(NO_CONTOUR.iter().map(|k| (k.to_string(), json!(tx.gc_raw(&format!("tl.type.{k}"))))).collect()),
            "spindle": if inverted { "M4" } else { "M3" },
            "texts": texts,
            "warnTexts": Value::Object(warn_keys.iter().map(|k| (k.to_string(), json!(tx.raw(k)))).collect()),
            "feedAdapt": { "on": fa_on, "minPct": fa_min },
            "toolOrder": extra.tool_order,
            "byLevel": st.get("cnc_craft_mill_levels").as_deref() == Some("1"),
            "probe": { "drOn": dr_on, "drMin": dr_min, "tcMode": tc_mode, "tcPos": tc_pos != 0.0 && !tc_pos.is_nan() },
            "dialText": tx.gc_raw("gc.dial"), "pinText": tx.gc_raw("two.gc.pin"), "remeasure": tx.gc_raw("gc.remeasure"),
        });
        let r = match milljob::run(&js_roundtrip(args)) {
            Ok(r) => js_roundtrip(r),
            Err(e) => return Inner::No(format!("job failed: Error: {e}")),
        };
        let Some(job) = r.get("job").filter(|j| j.is_object()).cloned() else {
            return Inner::No(str_of(&r, "no").unwrap_or("no job").to_string());
        };
        let mut missed = vec![];
        let full = serde_json::from_value::<millgcode::Job>(js_roundtrip(job)).map_err(|e| e.to_string()).and_then(|j| {
            let out = millgcode::generate_full(&j);
            missed = out.as_ref().map_or(vec![], |o| crate::toolfit::rows(&j, &o.missed));
            out
        });
        match full {
            Ok(f) if !f.gcode.trim().is_empty() => {
                let ws = js_roundtrip(serde_json::to_value(&f.warnings).unwrap_or(Value::Null));
                // Werkzeug des Abschnitts: Stelle im Auftrag → Stelle in der Bibliothek (toolIdx, jobTools in camJob.ts)
                let idx = r["toolIdx"].as_array().cloned().unwrap_or_default();
                let sections = f
                    .section_tools
                    .iter()
                    .map(|i| {
                        let j = i.and_then(|i| idx.get(i)).and_then(Value::as_u64).map(|j| j as usize)?;
                        let t = tools.items.get(j)?;
                        Some((j as u32 + 1, str_of(t, "name").unwrap_or("").to_string()))
                    })
                    .collect();
                Inner::Mill(Box::new(Milled { missed, gcode: f.gcode, warnings: warn_texts(Some(&ws), tx), sections, threads: f.threads }))
            }
            Ok(_) => Inner::No("millgcode_make: answer not usable".into()),
            Err(e) => Inner::No(format!("millgcode_make: {e}")),
        }
    }

    /// Anfang der Wechsel-Zeile (toolChangeGcode(num, "") in toolChange.ts): Datei mit Werkzeug-Tabelle immer mit
    /// Nummer; „M6 T<n>“ in den Einstellungen oder ein Werkzeugmagazin mit Wechsler (nur eigene Programme), sonst „M0 “
    pub fn tool_change(&self, num: usize, table: bool, foreign: bool) -> String {
        let probe = stored(self.settings, "cnc_craft_probe").filter(Value::is_object).unwrap_or(json!({}));
        let tc_m6 = probe.get("tcM6").map(|v| jobtext::js_number(Some(v))).filter(|v| v.is_finite()).unwrap_or(0.0);
        // Werkzeugmagazin mit Wechsler: immer „M6 T<n>“ (magazineStore.ts, je gespeicherter Maschine)
        let rack = magazine::clean_magazine(&self.magazine_raw()).kind == "rack";
        if table || ((tc_m6 != 0.0 && !tc_m6.is_nan()) || (rack && !foreign)) && num > 0 {
            format!("M6 T{num} ")
        } else {
            "M0 ".into()
        }
    }

    /// Die Werkzeuge wie getTools() der App nach dem Öffnen der Zeichnung: Bibliothek, dazu die Werkzeuge der
    /// Projektdatei (mergeProjectTools). Nummer eines Werkzeugs = Stelle + 1 (toolNumber)
    pub fn tools_now(&self) -> Vec<Value> {
        let mut all: Vec<Value> = self.project.beds.iter().flatten().cloned().collect();
        let mut tools = tool_lib(self.settings, self.tx);
        tools.merge(tool_incoming(self.project.file_list("tools")), "tools", "t", &mut all, &["toolId", "restToolId", "vClearToolId", "cutData.toolId", "ops[].toolId"]);
        tools.items
    }

    /// nur Werkzeuge, die sich drehen: für alle Fenster, die die Spindel selbst einschalten (3D, Planfräsen, Muster …).
    /// Ein Schleppmesser darf dort nicht wählbar sein
    pub fn tools_mill(&self) -> Vec<Value> {
        self.tools_now().into_iter().filter(|t| !crate::libdata::is_knife(t)).collect()
    }

    /// Gespeichertes Magazin der gewählten Maschine (magazine() in magazineStore.ts, machineKey in placesStore.ts)
    pub(crate) fn magazine_raw(&self) -> Value {
        let st = self.settings;
        let key = magazine_key(st);
        stored(st, "cnc_craft_magazine").filter(Value::is_object).and_then(|all| all.get(&key).cloned()).unwrap_or(Value::Null)
    }
}

/// Schlüssel der gespeicherten Fräs-Maschine für das Magazin (machineKey in placesStore.ts): „id|name“, sonst ""
pub fn magazine_key(st: &Settings) -> String {
    let mode = "mill";
    let raw = st.get(&format!("cnc_craft_machine_profile_{mode}")).filter(|r| !r.is_empty()).or_else(|| {
        let old = st.get("cnc_craft_machine_profile").filter(|r| !r.is_empty())?;
        let d: Value = serde_json::from_str(&old).ok()?;
        (d.get("kind").and_then(Value::as_str) == Some(mode)).then_some(old)
    });
    raw.and_then(|r| serde_json::from_str::<Value>(&r).ok())
        .filter(|d| jobtext::js_number(d.get("w")) > 0.0 && jobtext::js_number(d.get("h")) > 0.0)
        .map(|d| {
            let s = |k: &str| d.get(k).filter(|v| truthy(Some(v))).map(jobtext::js_string).unwrap_or_default();
            format!("{}|{}", s("id"), s("name"))
        })
        .unwrap_or_default()
}

/// laserSettings.sMax der App – für die Prüfung des fertigen G-Codes (Laser-Leistung über dem Höchstwert).
/// Dieselben Laser-Einstellungen wie beim Machen des Laser-G-Codes oben
pub fn laser_s_max(st: &Settings, tx: &Texts) -> f64 {
    let mut settings = json!({ "sMax": 1000 });
    if let Some(s) = stored(st, "cnc_craft_laser_settings").filter(|_| !laser_lib(st, tx).reset) {
        settings = assign(settings, layer_cuts(json!({ "op": "laserSet", "s": s, "load": true })));
    }
    settings["sMax"].as_f64().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1000.0)
}

/// S-Höchstwert für ein Laser-Programm aus der Zeichnung. In Schritt 2 (laserstep.rs) gilt der, den die Steuerung im
/// Laser-Modus meldet ($30): Sie gehört zur Fräse, die Laser-Einstellungen können von einer anderen Maschine sein
pub fn s_max_now(p: &Project, st: &Settings, tx: &Texts, grbl: Option<&std::collections::HashMap<String, String>>) -> f64 {
    grbl.filter(|_| p.laser_step()).and_then(crate::laserstep::board_max).unwrap_or_else(|| laser_s_max(st, tx))
}

/// laserSettings.dynamic der App (Kreuze zum Ausrichten der Kamera, camwin.rs); None = kein Wahrheitswert gespeichert
pub fn laser_dynamic(st: &Settings, tx: &Texts) -> Option<bool> {
    let mut settings = json!({ "dynamic": true });
    if let Some(s) = stored(st, "cnc_craft_laser_settings").filter(|_| !laser_lib(st, tx).reset) {
        settings = assign(settings, layer_cuts(json!({ "op": "laserSet", "s": s, "load": true })));
    }
    settings["dynamic"].as_bool()
}

/// Vorgeschlagener Dateiname (gcode_file_name in src-ui/bedst.rs): ein Bett „cnc-auftrag.gcode“, sonst mit dem Bett-Namen
pub fn file_name(p: &Project, tx: &Texts) -> String {
    // Fräsen + Laser: zwei Dateien, in der Reihenfolge der Schritte
    let step = match (p.laser_step(), crate::laserstep::counts(p.shapes()).1) {
        (true, _) => "-2-laser",
        (false, n) if n > 0 && p.machine_mode(p.active) == "mill" => "-1-mill",
        _ => "",
    };
    if p.beds.len() < 2 {
        return format!("cnc-auftrag{step}.gcode");
    }
    let own = p.bed_entry(p.active).and_then(|b| b.get("name")).and_then(Value::as_str).filter(|n| !n.is_empty());
    let name = own.map(|n| n.chars().take(40).collect::<String>()).unwrap_or_else(|| tp(tx, "bed.name", &[("n", (p.active + 1).to_string())]));
    // NFKD, dann alles außer [A-Za-z0-9_-] zu „-“ (zusammengefasst), Striche am Rand weg
    let mut s = String::new();
    let mut dash = false;
    for c in name.nfkd() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            s.push(c);
            dash = false;
        } else if !dash {
            s.push('-');
            dash = true;
        }
    }
    let s = s.trim_matches('-');
    let n = if s.is_empty() { (p.active + 1).to_string() } else { s.to_string() };
    format!("cnc-auftrag-{n}{step}.gcode")
}

/// Endungen im Speichern-Dialog (postExtensions: GRBL)
pub const EXTENSIONS: [&str; 4] = ["gcode", "nc", "tap", "ngc"];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn numbers_cross_like_json_in_javascript() {
        let v = js_roundtrip(json!({ "a": 2.0, "b": -0.0, "c": [1.5, -3.0], "d": "2.0", "e": 1e300 }));
        assert_eq!(v.to_string(), r#"{"a":2,"b":0,"c":[1.5,-3],"d":"2.0","e":1e+300}"#);
        assert!(v["a"].as_u64() == Some(2) && v["c"][1].as_i64() == Some(-3));
    }

    #[test]
    fn file_names_like_the_app() {
        let tx = Texts::new("de");
        let one = Project::parse(r#"{"format":"cnc-craft-project","shapes":[]}"#).ok().unwrap();
        assert_eq!(file_name(&one, &tx), "cnc-auftrag.gcode");
        let two = Project::parse(
            r#"{"format":"cnc-craft-project","shapes":[{"type":"circle","x":1,"y":1,"w":1,"h":1}],"beds":[{"name":"","n":0},{"name":" Türschild (groß) ","n":1}],"activeBed":1}"#,
        )
        .ok()
        .unwrap();
        // wie in der App: NFKD trennt das ü in u + Punkte, ß bleibt und wird wie Klammern und Leerzeichen zu „-“
        assert_eq!(file_name(&two, &tx), "cnc-auftrag-Tu-rschild-gro.gcode");
        let mut first = Project::parse(r#"{"format":"cnc-craft-project","shapes":[],"beds":[{"n":0},{"n":0}],"activeBed":0}"#).ok().unwrap();
        assert_eq!(file_name(&first, &tx), "cnc-auftrag-Bett-1.gcode");
        first.set_active(1);
        assert_eq!(file_name(&first, &tx), "cnc-auftrag-Bett-2.gcode");
    }

    /// Ein Fall aus tests/fixtures/gcode-twins.json (geschrieben von native/tests/gcode-fixtures.ts mit der App selbst)
    struct Twin {
        name: String,
        lang: String,
        settings: HashMap<String, String>,
        project: Value,
        gcode: Option<String>,
        warnings: Vec<String>,
        notes: Vec<String>,
        none: String,
        /// ohne Post-Prozessor („Zur Maschine“, Simulation), sonst wie gcode
        machine: Option<String>,
        /// Datei-Text: None = nicht gespeichert; fehlt im Fall = wie gcode
        file: Option<String>,
        file_log: Vec<String>,
        file_name: String,
        exts: Vec<String>,
        /// eine Datei je Werkzeug: (Name, Text)
        parts: Option<Vec<(String, String)>>,
        /// Plotter: der Auftrag für plotter.rs und die Zahl weggelassener Bilder (plotterJob)
        plot: Option<(Value, usize)>,
    }
    fn twins() -> Vec<Twin> {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/gcode-twins.json")).expect("recorded results in native/tests/fixtures");
        let mut all: Vec<Value> = serde_json::from_str(&text).unwrap();
        // die alte App ließ den mitgelieferten Namen auch auf Englisch deutsch stehen, jetzt folgt er der Sprache (shipnames.rs)
        for c in all.iter_mut().filter(|c| c["name"] == "laser-own-layers") {
            let old = c["gcode"].as_str().unwrap().to_string();
            assert!(old.contains("layer 1: Schneiden - ") && c.get("machine").is_none() && c.get("file").is_none() && c.get("parts").is_none());
            c["gcode"] = old.replace("layer 1: Schneiden - ", "layer 1: Cut - ").into();
        }
        all.into_iter()
            .map(|c| {
                let strings = |k: &str| c[k].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect::<Vec<_>>();
                Twin {
                    name: c["name"].as_str().unwrap().into(),
                    lang: c["lang"].as_str().unwrap().into(),
                    settings: c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect(),
                    project: c["project"].clone(),
                    gcode: c["gcode"].as_str().map(String::from),
                    warnings: strings("warnings"),
                    notes: strings("notes"),
                    none: c["none"].as_str().unwrap_or("").into(),
                    machine: c.get("machine").map_or(c["gcode"].as_str(), Value::as_str).map(String::from),
                    file: c.get("file").map_or(c["gcode"].as_str(), Value::as_str).map(String::from),
                    file_log: strings("fileLog"),
                    file_name: c["fileName"].as_str().unwrap().into(),
                    exts: strings("exts"),
                    parts: c.get("parts").map(|p| serde_json::from_value(p.clone()).unwrap()),
                    plot: c.get("plot").map(|p| (p["job"].clone(), p["images"].as_u64().unwrap() as usize)),
                }
            })
            .collect()
    }

    /// ZWILLING: derselbe G-Code wie die App, Zeichen für Zeichen (und dieselben Hinweise)
    #[test]
    fn same_gcode_as_the_app() {
        let cases = twins();
        assert!(cases.len() >= 10, "{} cases", cases.len());
        let mut bad = vec![];
        for c in &cases {
            let project = Project::parse(&c.project.to_string()).ok().unwrap();
            let settings = Settings::from_map(c.settings.clone());
            let tx = Texts::new(&c.lang);
            let job = Job { project: &project, settings: &settings, tx: &tx, grbl: None };
            let mode = project.bed_mode(project.active).to_string();
            // Plotter: derselbe Auftrag für plotter.rs wie im Fenster; die Datei ist dann dessen Text (nur als G-Code-Format)
            if let Some((want, images)) = &c.plot {
                let view: Vec<Value> = project.shapes().iter().filter(|s| !crate::project::not_shown(s)).cloned().collect();
                let (got, n) = gcodeother::plotter_job(&view, project.bed, &settings, &tx);
                if (&got, n) != (want, *images) {
                    bad.push(format!("{}: plotter job differs ({n} / app {images} images)", c.name));
                }
                let file = job.file("cnc-auftrag.gcode").unwrap_or_else(|r| panic!("{}: refused {r:?}", c.name)).made;
                let out = gcodeother::plot(want, *images, &tx).unwrap();
                if gcodeother::plotter_settings(&settings)["format"] == "gcode" {
                    assert_eq!((&file.gcode, &file.warnings), (&out.text, &out.warnings), "{}", c.name);
                } else {
                    assert_eq!((file.gcode.as_ref(), file.none.as_str()), (None, tx.raw("plt.hpglHere").as_str()), "{}", c.name);
                    assert!(out.text.is_some_and(|t| !t.is_empty()) && out.ext == "plt", "{}", c.name);
                }
                let m = job.make().unwrap_or_else(|r| panic!("{}: machine refused {r:?}", c.name));
                assert_eq!((m.gcode, m.none), (file.gcode.clone(), file.none.clone()), "{}: same for the machine", c.name);
                continue;
            }
            let file = job.file("cnc-auftrag.gcode").unwrap_or_else(|r| panic!("{}: refused {r:?}", c.name));
            // Drehbank: „Zur Maschine“ und Simulation bekommen dasselbe wie die Datei (die App ebenso)
            if mode == "lathe" {
                let m = job.make().unwrap_or_else(|r| panic!("{}: machine refused {r:?}", c.name));
                assert_eq!(m.gcode, file.made.gcode, "{}: same for the machine", c.name);
            } else if job.make().unwrap_or_else(|r| panic!("{}: refused {r:?}", c.name)).gcode != c.machine {
                bad.push(format!("{}: G-code for the machine differs", c.name));
            }
            if file.parts != c.parts {
                let names = |p: &Option<Vec<(String, String)>>| p.as_ref().map(|l| l.iter().map(|x| x.0.clone()).collect::<Vec<_>>());
                bad.push(format!("{}: files per tool differ: {:?} / app {:?}", c.name, names(&file.parts), names(&c.parts)));
            }
            if (&file.text, &file.log, &file.name, &file.exts) != (&c.file, &c.file_log, &c.file_name, &c.exts) {
                let (a, b) = (file.text.clone().unwrap_or_default(), c.file.clone().unwrap_or_default());
                let at = a.lines().zip(b.lines()).position(|(x, y)| x != y);
                bad.push(format!("{}: file differs (line {at:?}), log {:?} / app {:?}, {} {:?}", c.name, file.log, c.file_log, file.name, file.exts));
            }
            let made = file.made;
            if made.gcode != c.gcode {
                let (a, b) = (made.gcode.clone().unwrap_or_default(), c.gcode.clone().unwrap_or_default());
                let at = a.lines().zip(b.lines()).position(|(x, y)| x != y).unwrap_or(a.lines().count().min(b.lines().count()));
                bad.push(format!(
                    "{}: G-code differs at line {} (native {:?}, app {:?}; {} / {} lines)",
                    c.name,
                    at + 1,
                    a.lines().nth(at),
                    b.lines().nth(at),
                    a.lines().count(),
                    b.lines().count()
                ));
            }
            if made.warnings != c.warnings || made.notes != c.notes {
                bad.push(format!("{}: warnings {:?} / notes {:?}, app {:?} / {:?}", c.name, made.warnings, made.notes, c.warnings, c.notes));
            }
            if made.gcode.is_none() && made.none != c.none {
                bad.push(format!("{}: message {:?}, app {:?}", c.name, made.none, c.none));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// Dateiname und Endungen der Steuerung (postFileName, postExtensions)
    #[test]
    fn post_file_names_like_the_app() {
        let st = |v: &str| Settings::from_map([("cnc_craft_post".to_string(), v.to_string())].into_iter().collect());
        let lin = ActivePost::of(&st(r#"{"id":"linuxcnc"}"#), true);
        assert_eq!(lin.file_name("cnc-auftrag-Bett-2.gcode"), "cnc-auftrag-Bett-2.ngc");
        assert_eq!(lin.file_name("a.b/c"), "a.b/c.ngc");
        assert_eq!(lin.file_name("noext"), "noext.ngc");
        assert_eq!(lin.extensions(), ["ngc", "gcode", "nc", "tap"]);
        // Laser/Plasma: immer GRBL in mm
        let laser = ActivePost::of(&st(r#"{"id":"linuxcnc","inch":true}"#), false);
        assert!(laser.plain && laser.file_name("x.gcode") == "x.gcode");
        let inch = ActivePost::of(&st(r#"{"id":"grbl","inch":true}"#), true);
        assert!(!inch.plain && inch.file_name("x.gcode") == "x.gcode");
        // kaputte Einstellung: Werte ab Werk
        let bad = PostSetting::load(&st("{nope"));
        assert!(bad.id == "grbl" && !bad.inch && bad.tool_table && !bad.split);
        let one = PostSetting::load(&st(r#"{"id":"mach4","toolTable":false,"split":true,"inch":1}"#));
        assert!(one.id == "mach4" && !one.inch && !one.tool_table && one.split);
        assert!(!ActivePost::of(&st(r#"{"id":"mach4","split":true}"#), true).tool_table);
    }

    /// Was das Probestück nicht kann, gibt keinen G-Code
    #[test]
    fn refuses_what_it_cannot_do_yet() {
        let tx = Texts::new("en");
        let run = |project: &str, settings: &[(&str, &str)]| {
            let p = Project::parse(project).ok().unwrap();
            let st = Settings::from_map(settings.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
            Job { project: &p, settings: &st, tx: &tx, grbl: None }.file("cnc-auftrag.gcode").err()
        };
        let start = |project: &str| {
            let p = Project::parse(project).ok().unwrap();
            let st = Settings::from_map(HashMap::new());
            Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().err()
        };
        let rect = r#"{"type":"polyline","points":[{"x":0,"y":0},{"x":40,"y":0},{"x":40,"y":40}],"closed":true,"x":0,"y":0,"w":40,"h":40,"millingMode":"outside","millingDepth":-1}"#;
        let proj = |mode: &str, extra: &str| format!(r#"{{"format":"cnc-craft-project","machineMode":"{mode}","shapes":[{rect}{extra}]}}"#);
        assert_eq!(run(&proj("mill", ""), &[]), None);
        // Drehbank und Plotter: Datei und „Zur Maschine“ wie in der App (Zwillinge lathe-*, plotter-*)
        assert_eq!(run(&proj("lathe", ""), &[]), None);
        assert_eq!(run(&proj("plotter", ""), &[]), None);
        assert_eq!(start(&proj("lathe", "")), None);
        assert_eq!(start(&proj("plotter", "")), None);
        let zone = r#",{"type":"polyline","points":[{"x":100,"y":0},{"x":140,"y":0},{"x":140,"y":40}],"closed":true,"x":100,"y":0,"w":40,"h":40,"keepOut":true}"#;
        // Sperrzonen: Eilfahrten angehoben (Zwilling mill-keep-out*)
        assert_eq!(run(&proj("mill", zone), &[]), None);
        // beim Laser wird die Sperrzone nur weggelassen, wie in der App
        assert_eq!(run(&proj("laser", zone), &[]), None);
        // Drehachse und zweiseitig (Zwillinge *-rotary-*, mill-two-sided-*)
        assert_eq!(run(&proj("mill", ""), &[("cnc_craft_rotary", r#"{"on":true}"#)]), None);
        assert_eq!(run(&proj("plasma", ""), &[("cnc_craft_rotary", r#"{"on":true}"#)]), None);
        // andere Steuerungen und Zoll: nur die Datei (Zwillinge mill-post-*)
        assert_eq!(run(&proj("mill", ""), &[("cnc_craft_post", r#"{"id":"linuxcnc"}"#)]), None);
        let image = r#",{"type":"image","x":0,"y":0,"w":20,"h":20,"img":{}}"#;
        // Bildgravur: PNG genau wie die App (Zwillinge laser-image-*), JPEG nah (gcodeimage::near); kaputte Bilder abgelehnt
        assert_eq!(run(&proj("laser", image), &[]), Some(Refusal::Images));
        let jpeg = image.replace(r#""img":{}"#, r#""img":{"src":"data:image/jpeg;base64,/9j/","raster":{"method":"jarvis"}}"#);
        assert_eq!(run(&proj("laser", &jpeg), &[]), Some(Refusal::Images));
        // Fräse: Bilder werden weggelassen und gemeldet
        assert_eq!(run(&proj("mill", image), &[]), None);
        let two = format!(
            r#"{{"format":"cnc-craft-project","machineMode":"mill","shapes":[{rect}],"beds":[{{"n":1,"mode":"mill","twoSided":{{"on":true}}}}],"activeBed":0}}"#
        );
        assert_eq!(run(&two, &[]), None);
        let tools = r#"[{"id":"a","name":"A","type":"endmill","diameter":3},{"id":"b","name":"B","type":"endmill","diameter":2}]"#;
        let both = format!(r#"{{"format":"cnc-craft-project","machineMode":"mill","shapes":[{rect},{}]}}"#, rect.replace("\"x\":0,", "\"x\":0,\"toolId\":\"b\","));
        let split = [("cnc_craft_tool_library", tools), ("cnc_craft_post", r#"{"id":"grbl","split":true}"#)];
        // eine Datei je Werkzeug (Zwillinge mill-split-*)
        assert_eq!(run(&both, &split), None);
    }

    /// Ein Bild nimmt Linienabstand, Winkel und „über Kreuz“ seiner Ebene nur mit dem Haken (Issue #43); ohne ihn bleibt
    /// der G-Code, wie er war
    #[test]
    fn a_picture_follows_the_fill_of_its_layer_only_with_the_tick() {
        let tx = Texts::new("en");
        // schwarzes Bild, 20 × 10 mm bei 30/40 mm
        let black = image::RgbaImage::from_pixel(8, 4, image::Rgba([0, 0, 0, 255]));
        let mut png = std::io::Cursor::new(vec![]);
        black.write_to(&mut png, image::ImageFormat::Png).unwrap();
        use base64::Engine;
        let src = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.into_inner()));
        let make = |tick: Option<bool>, method: &str, layer: Value| -> String {
            let mut pic = json!({ "id": "i", "type": "image", "points": [{ "x": 60, "y": 80 }, { "x": 100, "y": 80 }, { "x": 100, "y": 100 }, { "x": 60, "y": 100 }], "closed": true, "laserLayerId": "b", "img": {
                "src": src, "pw": 8, "ph": 4, "raster": { "method": method, "threshold": 0.5, "cell": 6, "angle": 0 }, "interval": 0.5, "minPower": 0, "overscan": 0,
                "adjust": { "black": 0, "white": 1, "gamma": 1, "brightness": 0, "contrast": 0, "sharpen": 0, "denoise": 0, "invert": false } } });
            if let Some(t) = tick {
                pic["img"][crate::imgscan::KEY] = json!(t);
            }
            let mut l = json!({ "id": "b", "name": "Photo", "color": "#3d8bff", "mode": "fill", "power": 40, "speed": 3000, "passes": 1, "interval": 1, "angle": 0, "fillKind": "lines" });
            for (k, v) in layer.as_object().unwrap() {
                l[k] = v.clone();
            }
            let p = Project::parse(&json!({ "format": "cnc-craft-project", "version": 1, "machineMode": "laser", "shapes": [pic], "laserLayers": [l] }).to_string()).ok().unwrap();
            let st = Settings::from_map(Default::default());
            Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().ok().unwrap().gcode.unwrap()
        };
        // gebrannte Strecken: von, nach (mm)
        let burns = |g: &str| -> Vec<[f64; 4]> {
            let (mut x, mut y, mut out) = (0.0, 0.0, vec![]);
            for l in g.lines().filter(|l| l.starts_with("G0") || l.starts_with("G1")) {
                let w = |c: char| l.split_whitespace().find_map(|t| t.strip_prefix(c)?.parse::<f64>().ok());
                let (nx, ny) = (w('X').unwrap_or(x), w('Y').unwrap_or(y));
                if l.starts_with("G1") && w('S').is_some_and(|s| s > 0.0) {
                    out.push([x, y, nx, ny]);
                }
                (x, y) = (nx, ny);
            }
            out
        };
        let len = |b: &[f64; 4]| (b[2] - b[0]).hypot(b[3] - b[1]);
        let near = |a: f64, b: f64, t: f64| assert!((a - b).abs() <= t, "{a} {b}");

        // ohne Haken: 20 Zeilen mit dem Abstand am Bild, egal was die Ebene sagt
        let old = make(None, "threshold", json!({}));
        assert_eq!(burns(&old).len(), 20);
        for l in [json!({ "angle": 45 }), json!({ "interval": 0.2 }), json!({ "fillKind": "cross" })] {
            assert_eq!(make(None, "threshold", l.clone()), old);
            assert_eq!(make(Some(false), "threshold", l), old);
        }
        // mit Haken: Abstand der Ebene; „Ringe“ sind bei Bildern Linien, eine Linien-Ebene gibt nichts vor
        let plain = make(Some(true), "threshold", json!({}));
        assert_eq!(burns(&plain).len(), 10);
        assert!(burns(&plain).iter().all(|b| b[1] == b[3] && (len(b) - 20.0).abs() < 1e-9));
        assert_eq!(make(Some(true), "threshold", json!({ "interval": 0.5 })), old);
        assert_eq!(make(Some(true), "threshold", json!({ "fillKind": "rings" })), plain);
        assert_eq!(burns(&make(Some(true), "threshold", json!({ "mode": "line" }))).len(), 20);
        // 90°: 20 Spalten von unten nach oben
        let up = burns(&make(Some(true), "threshold", json!({ "angle": 90 })));
        assert_eq!(up.len(), 20);
        assert!(up.iter().all(|b| b[0] == b[2] && (len(b) - 10.0).abs() < 1e-9 && (30.0..=50.0).contains(&b[0])), "{up:?}");
        // über Kreuz: erst die Zeilen, dann die Spalten
        let cross = burns(&make(Some(true), "threshold", json!({ "fillKind": "cross" })));
        assert_eq!(cross, burns(&plain).into_iter().chain(up).collect::<Vec<_>>());
        // 30° schräg, schwarz/weiß und Graustufen: Richtung stimmt, nichts liegt neben dem Bild, die ganze Fläche ist gebrannt
        for method in ["threshold", "gray"] {
            for angle in [30.0, -45.0, 135.0] {
                let b = burns(&make(Some(true), method, json!({ "angle": angle, "interval": 0.2 })));
                assert!(b.len() > 60, "{}", b.len());
                for r in b.iter().filter(|b| len(b) > 2.0) {
                    let d = ((r[3] - r[1]).atan2(r[2] - r[0]).to_degrees() - angle).rem_euclid(180.0);
                    near(d.min(180.0 - d), 0.0, 0.1);
                }
                assert!(b.iter().all(|r| [(r[0], r[1]), (r[2], r[3])].iter().all(|q| (29.8..=50.2).contains(&q.0) && (39.8..=50.2).contains(&q.1))), "{method} {angle}");
                near(b.iter().map(len).sum::<f64>() * 0.2, 200.0, 2.0);
            }
        }
        // die Prüfung vor dem Start findet nichts
        let g = make(Some(true), "gray", json!({ "angle": 45, "fillKind": "cross" }));
        assert!(!g.contains("NaN") && g.lines().rev().take(12).any(|l| l.starts_with("M5")), "{g}");
    }

    /// Reihenfolge der Werkzeuge von Hand (toolorder.rs) im G-Code – auch wenn die Datei ihre Werkzeuge mitbringt und eine
    /// Kennung in der Bibliothek schon vergeben ist
    /// Fräsen + Laser: Schritt 1 ist genau das Programm ohne die Laser-Formen, Schritt 2 nur deren Laser-Programm
    #[test]
    fn milling_and_laser_are_two_programs() {
        let tx = Texts::new("en");
        let rect = |id: &str, x: f64, more: &str| format!(r#"{{"id":"{id}","type":"polyline","points":[{{"x":{x},"y":0}},{{"x":{},"y":0}},{{"x":{},"y":60}}],"closed":true,"x":{x},"y":0,"w":60,"h":60,"millingMode":"on-line","millingDepth":-3{more}}}"#, x + 60.0, x + 60.0);
        let file = |shapes: &[String]| Project::parse(&format!(r#"{{"format":"cnc-craft-project","machineMode":"mill","shapes":[{}]}}"#, shapes.join(","))).ok().unwrap();
        let both = file(&[rect("m", 0.0, ""), rect("l", 100.0, r#","laserPart":true,"noMill":true"#)]);
        let only = file(&[rect("m", 0.0, "")]);
        let st = |kv: &[(&str, &str)]| Settings::from_map(kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
        let make = |p: &Project, s: &Settings, grbl: Option<&std::collections::HashMap<String, String>>| Job { project: p, settings: s, tx: &tx, grbl }.make().ok().unwrap();
        let plain = st(&[]);
        let mill = make(&both, &plain, None);
        assert_eq!(mill.gcode, make(&only, &plain, None).gcode);
        assert!(mill.notes.contains(&tx.tv("lst.later", &[("n", "1".into())])), "{:?}", mill.notes);

        let mut p = both.clone();
        assert!(p.set_laser_step(true) && p.bed_mode(0) == "laser" && p.machine_mode(0) == "mill");
        let g = make(&p, &plain, None).gcode.unwrap();
        // X 100 px = 50 mm … 80 mm; kein Z, keine Spindel-Drehzahl der Fräse
        let xs: Vec<f64> = g.lines().filter(|l| l.starts_with("G1")).filter_map(|l| l.split_whitespace().find_map(|w| w.strip_prefix('X')?.parse().ok())).collect();
        assert!(!xs.is_empty() && xs.iter().all(|x| (49.0..=81.0).contains(x)), "{xs:?}");
        assert!(!g.lines().any(|l| l.starts_with('G') && l.contains('Z')), "{g}");
        // Versatz: jede Bewegung 40 mm weiter links, geparkt wird trotzdem auf X0 Y0
        let off = make(&p, &st(&[(crate::laserstep::KEY, r#"{"x":40,"y":-5}"#)]), None);
        let h = off.gcode.unwrap();
        assert_eq!(crate::laserstep::note_of(&h), [40.0, -5.0]);
        let ys: Vec<f64> = h.lines().filter(|l| l.starts_with("G1")).filter_map(|l| l.split_whitespace().find_map(|w| w.strip_prefix('X')?.parse().ok())).collect();
        assert_eq!(ys.len(), xs.len());
        assert!(ys.iter().zip(&xs).all(|(a, b)| (a + 40.0 - b).abs() < 0.0011), "{ys:?} {xs:?}");
        assert!(h.lines().rev().take(4).any(|l| l.starts_with("G0 X0 Y0")), "{h}");
        // volle Leistung wie die Steuerung im Laser-Modus sie meldet
        let board = |s32: &str| [("$32", s32), ("$30", "255")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<std::collections::HashMap<_, _>>();
        let top = |b: &std::collections::HashMap<String, String>| s_max_now(&p, &plain, &tx, Some(b));
        assert_eq!((top(&board("1")), top(&board("0"))), (255.0, 1000.0));
        assert_eq!(s_max_now(&both, &plain, &tx, Some(&board("1"))), 1000.0);

        // Drehachse: kein Programm. Der Schritt steht nie in der Datei
        let r = make(&p, &st(&[("cnc_craft_rotary", r#"{"on":true,"axis":"a","dia":50}"#)]), None);
        assert!(r.gcode.is_none() && r.none == tx.t("lst.noRotary"), "{}", r.none);
        assert_eq!(p.to_text_with(Default::default()).replace(char::is_whitespace, ""), both.to_text_with(Default::default()).replace(char::is_whitespace, ""));
        assert_eq!((file_name(&both, &tx), file_name(&p, &tx), file_name(&only, &tx)), ("cnc-auftrag-1-mill.gcode".into(), "cnc-auftrag-2-laser.gcode".into(), "cnc-auftrag.gcode".into()));
        // Bett gewechselt: wieder Schritt 1
        p.add_bed();
        p.set_active(1);
        p.set_active(0);
        assert!(!p.laser_step());
    }

    /// Eckiges Rohr vom Generator bis zum fertigen Programm: Laser und Fräse fahren einmal ganz herum, drehen nur über dem Teil
    /// oder mit ausgeschaltetem Laser, und die Drehachse steht so, wie der Generator sie einstellt
    #[test]
    fn a_square_tube_from_the_generator_to_the_machine() {
        let tx = Texts::new("en");
        let set = |shape: &str| format!(r#"{{"shape":"{shape}","w":40,"h":30,"dia":40,"wall":2,"corner":4,"len":150,"start":{{"kind":"miter","angle":45,"turn":0}},"end":{{"kind":"straight"}},"n":1,"holes":[{{"x":80,"face":2,"dia":12}}],"line":false}}"#);
        for (mode, shape) in [("laser", "box"), ("mill", "box"), ("laser", "round"), ("mill", "round")] {
            let set = &set(shape);
            let mut rot = crate::rpjob::rotary_load(&Settings::from_map(Default::default()));
            crate::rpjob::rotary_set(&mut rot, &crate::genpost::tube_axis_patch("tubeCut", set, mode).unwrap());
            let st = Settings::from_map([("cnc_craft_rotary".to_string(), rot.to_string())].into_iter().collect());
            let mut p = Project::parse(&format!(r#"{{"format":"cnc-craft-project","machineMode":"{mode}","shapes":[]}}"#)).ok().unwrap();
            let mut win = crate::gens::GenWin::new(|_| None);
            win.set_layers(&p);
            win.set_bit((mode == "mill").then_some(3.0));
            let c = crate::gens::Ctx { tx: &tx, bed: p.bed, mode, tool_d: None };
            let layer = p.cut_layer();
            let mut seed = 7;
            let (out, made, _) = win.run_headless("tubeCut", set, &c, layer.as_deref(), &mut seed).unwrap();
            assert!(out.ok() && out.warn.is_empty(), "{:?}", out.warn);
            let shapes = crate::genpost::finish(made.shapes, made.kind, &made.settings, mode, &mut p, &tx, &mut seed);
            crate::edit::Editor::new(3).add(&mut p, shapes);
            let r = Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().ok().unwrap();
            let g = r.gcode.unwrap_or_else(|| panic!("{mode}: {}", r.none));
            assert!(r.warnings.iter().all(|w| !w.contains("edge")), "{:?}", r.warnings);
            if let Ok(dir) = std::env::var("TUBE_OUT") {
                std::fs::write(format!("{dir}/tube-{shape}-{mode}.nc"), &g).unwrap();
            }
            // erst beide Wände des Lochs, dann das rechte Ende, zuletzt das linke am Futter (nur Schnitte zählen)
            let mut x = 0.0f64;
            let mut seen: Vec<char> = vec![];
            for l in g.lines().filter(|l| l.starts_with('G')) {
                let on = l.starts_with("G1") && (mode == "mill" || !l.contains("S0"));
                if let Some(v) = l.split_whitespace().find_map(|w| w.strip_prefix('X')?.parse().ok()) {
                    x = v;
                }
                let what = if x > 130.0 { 'r' } else if x > 60.0 { 'h' } else { 'l' };
                if on && l.contains(['X', 'Y']) && seen.last() != Some(&what) {
                    seen.push(what);
                }
            }
            assert_eq!(seen, ['h', 'r', 'l'], "{mode} {shape}");
            if shape == "round" {
                continue;
            }
            // Fahrt für Fahrt: Ort, Laser an?
            let (mut at, mut code, mut s, mut on) = ([0.0f64; 4], 0, 0.0f64, false);
            let (mut a_range, mut high, mut turned) = ([f64::MAX, f64::MIN], f64::MIN, 0.0);
            let far = 25.0f64; // Hälfte der Diagonale
            for l in g.lines() {
                let l = l.split([';', '(']).next().unwrap();
                let was = at;
                for w in l.split_whitespace() {
                    let v: f64 = w[1..].parse().unwrap_or(0.0);
                    match &w[..1] {
                        "G" if v <= 3.0 => code = v as i32,
                        "M" if v == 3.0 || v == 4.0 => on = true,
                        "M" if v == 5.0 => on = false,
                        "S" => s = v,
                        a if "XYZA".contains(a) => at["XYZA".find(a).unwrap()] = v,
                        _ => {}
                    }
                }
                if at == was {
                    continue;
                }
                assert!(at.iter().all(|v| v.is_finite()));
                let cutting = if mode == "laser" { on && s > 0.0 && code > 0 } else { code > 0 && at[2].min(was[2]) < 15.0 + 4.0 };
                if at[3] != was[3] {
                    a_range = [a_range[0].min(at[3]), a_range[1].max(at[3])];
                    if cutting && at[2] < far - 15.0 - 0.5 {
                        turned += (at[3] - was[3]).abs();
                    }
                    if code == 0 {
                        // Drehen im Eilgang nur über der höchsten Ecke
                        assert!(was[2].min(at[2]) > far - 4.0 * (2f64.sqrt() - 1.0) - 15.0, "{mode}: {l}");
                        if mode == "laser" {
                            assert!(!on || s == 0.0, "{mode}: rapid turn with the beam on: {l}");
                        }
                    }
                }
                if code == 0 && mode == "mill" && (at[0] != was[0] || at[1] != was[1]) {
                    assert!(at[2].min(was[2]) > 0.0, "rapid in the material: {l}");
                }
                high = high.max(at[2]);
            }
            assert!(a_range[0] >= -1e-6 && a_range[1] <= 360.0 + 1e-6, "{mode}: {a_range:?}");
            // beide Enden gehen einmal ganz herum (beim Fräsen je Durchgang)
            assert!(turned >= 719.0 && (turned / 360.0 - (turned / 360.0).round()).abs() < 0.02, "{mode}: {turned}");
            assert!(high < 60.0);
            if mode == "laser" {
                // nach dem Drehen ohne Strahl kommt die Leistung wieder
                assert!(g.lines().filter(|l| l.starts_with("G1") && l.contains('A')).count() > 40);
            }
        }
    }

    /// Gewölbtes Teil: aus demselben Laser-Auftrag wird ein Programm, dessen Z der Fläche folgt; ausgeschaltet bleibt es gleich
    #[test]
    fn a_curved_part_lifts_and_lowers_the_laser() {
        let tx = Texts::new("en");
        let st = Settings::from_map([("cnc_craft_laser_layers".to_string(), r#"[{"id":"a","name":"Line","mode":"line","power":60,"speed":1500,"passes":2,"zStep":0.5}]"#.to_string())].into_iter().collect());
        // 40 × 40 mm, Mitte bei X40 Y50
        let rect = r#"{"id":"r","type":"polyline","points":[{"x":40,"y":60},{"x":120,"y":60},{"x":120,"y":140},{"x":40,"y":140}],"closed":true,"x":40,"y":60,"w":80,"h":80}"#;
        let make = |curve: Value| {
            let mut p = Project::parse(&format!(r#"{{"format":"cnc-craft-project","machineMode":"laser","shapes":[{rect}]}}"#)).ok().unwrap();
            if !curve.is_null() {
                p.set_bed_field(0, crate::curvewin::KEY, Some(curve));
            }
            Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().ok().unwrap()
        };
        let flat = make(Value::Null);
        let plain = flat.gcode.unwrap();
        assert_eq!(make(json!({ "on": false, "dia": 100 })).gcode.unwrap(), plain);
        let r = make(json!({ "on": true, "dia": 100, "gap": 8, "width": 10 }));
        let g = r.gcode.unwrap();
        assert!(r.notes.iter().any(|n| n.starts_with("[Curve]")) && r.warnings == flat.warnings, "{:?} {:?}", r.notes, r.warnings);
        let lines: Vec<&str> = g.lines().collect();
        assert!(crate::curved::rides(&lines) && !crate::curved::rides(&plain.lines().collect::<Vec<_>>()));
        // jede Bewegung mit Laser liegt auf dem Zylinder, im zweiten Durchgang 0,5 tiefer
        let val = |l: &str, c: char| l.split_whitespace().find_map(|w| w.strip_prefix(c)?.parse::<f64>().ok());
        let mut deep = [0usize; 2];
        for l in lines.iter().filter(|l| l.starts_with("G1") && l.contains('Z')) {
            let (y, z) = (val(l, 'Y').unwrap(), val(l, 'Z').unwrap());
            let want = (2500.0 - (y - 50.0) * (y - 50.0)).sqrt() - 50.0;
            let k = [0.0, -0.5].iter().position(|d| (z - want - d).abs() < 0.002).unwrap_or_else(|| panic!("{l}: {want}"));
            deep[k] += 1;
        }
        assert!(deep[0] > 10 && deep[1] > 10, "{deep:?}");
        // am Ende erst hoch, dann weg; und der fertige G-Code hat keine Fehler
        let up = lines.iter().rposition(|l| l.starts_with("G0 Z1")).unwrap();
        assert!(lines[up..].iter().all(|l| !l.starts_with("G1")) && lines[up + 1..].iter().all(|l| !l.contains('Z')), "{:?}", &lines[up..]);
        assert_eq!(crate::run::lint_warning(&g, "laser", 1000.0, &tx), crate::run::lint_warning(&plain, "laser", 1000.0, &tx));
        // zu klein für die Zeichnung, zu breiter Kopf: kein Programm, sondern der Grund
        for (c, key) in [(json!({ "on": true, "dia": 30 }), "curve.errOff"), (json!({ "on": true, "dia": 100, "gap": 1, "width": 60 }), "curve.errHead"), (json!({ "on": true, "kind": "points" }), "curve.missing"), (json!({ "on": true, "kind": "map" }), "curve.noMap")] {
            let r = make(c);
            let start: String = tx.t(key).split('{').next().unwrap().into();
            assert!(r.gcode.is_none() && r.none.starts_with(&start), "{key}: {}", r.none);
        }
    }

    /// Fräsen + Laser: Die Spindel hängt neben dem Laser, also fährt Z in Schritt 2 nie unter die Starthöhe. „Z je Durchgang“
    /// wirkt dort nicht (mit Hinweis), sonst ist es dasselbe Programm wie auf einem Laser-Bett – und das bleibt, wie es war
    #[test]
    fn laser_step_never_goes_below_the_starting_height() {
        let tx = Texts::new("en");
        let rect = |x: f64, more: &str| format!(r#"{{"id":"l{x}","type":"polyline","points":[{{"x":{x},"y":0}},{{"x":{},"y":0}},{{"x":{},"y":60}}],"closed":true,"x":{x},"y":0,"w":60,"h":60{more}}}"#, x + 60.0, x + 60.0);
        let st = |passes: u32, z: f64| {
            let l = format!(r#"[{{"id":"a","name":"Cut","mode":"line","power":80,"speed":300,"passes":{passes},"zStep":{z}}}]"#);
            Settings::from_map([("cnc_craft_laser_layers".to_string(), l)].into_iter().collect())
        };
        // dieselben Formen, einmal in Schritt 2 eines Fräs-Betts und einmal auf einem Laser-Bett
        let make = |more: &str, st: &Settings, step2: bool| {
            let (mode, flags) = if step2 { ("mill", r#","laserPart":true,"noMill":true"#) } else { ("laser", "") };
            let shapes = [rect(0.0, &format!("{more}{flags}")), rect(100.0, &format!("{more}{flags}"))].join(",");
            let mut p = Project::parse(&format!(r#"{{"format":"cnc-craft-project","machineMode":"{mode}","shapes":[{shapes}]}}"#)).ok().unwrap();
            assert!(!step2 || p.set_laser_step(true));
            let m = Job { project: &p, settings: st, tx: &tx, grbl: None }.make().ok().unwrap();
            (m.gcode.unwrap(), m.warnings)
        };
        // Z über der Starthöhe nach jeder Zeile; alle Z-Wege sind relativ (G91)
        let heights = |g: &str| -> Vec<f64> {
            let (mut rel, mut z, mut out) = (false, 0.0, vec![]);
            for l in g.lines().map(|l| l.split('(').next().unwrap()) {
                for w in l.split_whitespace() {
                    match w {
                        "G91" => rel = true,
                        "G90" => rel = false,
                        _ => {
                            if let Some(v) = w.strip_prefix('Z') {
                                assert!(rel, "{l}");
                                z += v.parse::<f64>().unwrap();
                                out.push((z * 1000.0).round() / 1000.0);
                            }
                        }
                    }
                }
            }
            out
        };
        // ohne die vier Zeilen einer Z-Fahrt (Kommentar, G91, G0 Z…, G90)
        let flat = |g: &str| {
            let l: Vec<&str> = g.lines().collect();
            let near = |i: usize| (-1..=2).any(|d| l.get((i as i64 + d) as usize).is_some_and(|x| x.starts_with("G0 Z")));
            l.iter().enumerate().filter(|(i, _)| !near(*i)).map(|(_, x)| *x).collect::<Vec<_>>().join("\n")
        };
        let hint = tx.tv("lst.noZStep", &[("name", "Cut".into())]);
        let warns = |w: &[String], t: &str| w.iter().any(|x| x == t);

        let (bed, bed_w) = make("", &st(3, 1.0), false);
        assert_eq!(heights(&bed), [-1.0, -2.0, 0.0]);
        assert!(!warns(&bed_w, &hint) && warns(&bed_w, &tx.tv("lgw.zStep", &[("name", "Cut".into()), ("z", "2".into())])), "{bed_w:?}");
        let (two, two_w) = make("", &st(3, 1.0), true);
        assert!(heights(&two).is_empty(), "{two}");
        assert_eq!(two.trim_end(), flat(&bed));
        assert!(warns(&two_w, &hint) && two_w.len() == 1, "{two_w:?}");
        // nichts eingestellt oder nur ein Durchgang: kein Hinweis, und beide Programme sind gleich
        for s in [st(3, 0.0), st(1, 1.0)] {
            let ((a, _), (b, w)) = (make("", &s, false), make("", &s, true));
            assert!(a == b && w.is_empty(), "{w:?}");
        }
        // Fokus-Leiter: hoch und zurück auf die Starthöhe, nie tiefer. Aus einer Datei mit einem Weg nach unten wird nichts
        let ladder = |z: &str| format!(r#","laserOverride":{{"power":10,"speed":1000,"zOff":{z}}}"#);
        let (g, _) = make(&ladder("2.5"), &st(3, 1.0), true);
        let h = heights(&g);
        assert!(h.contains(&2.5) && h.iter().all(|z| *z >= 0.0) && h.last() == Some(&0.0), "{h:?}");
        assert!(heights(&make(&ladder("-2.5"), &st(3, 1.0), true).0).is_empty());
    }

    /// Luft über M8 würde bei einem Umrichter am Kühlmittel-Ausgang die Spindel einschalten: kein Programm
    #[test]
    fn laser_step_never_switches_the_spindle_on_with_the_air() {
        let tx = Texts::new("en");
        let mut p = Project::parse(r#"{"format":"cnc-craft-project","machineMode":"mill","shapes":[{"id":"l","type":"polyline","points":[{"x":0,"y":0},{"x":60,"y":0}],"closed":false,"x":0,"y":0,"w":60,"h":0,"laserPart":true,"noMill":true}]}"#).ok().unwrap();
        p.set_laser_step(true);
        let layer = |air: bool| format!(r#"[{{"id":"a","name":"A","mode":"line","power":20,"speed":1000,"passes":1,"air":{air}}}]"#);
        let make = |air: bool, m8: bool| {
            let m = serde_json::to_string(&crate::spindlestart::Setting { m8, wait: 2.0 }).unwrap();
            let st = Settings::from_map([("cnc_craft_laser_layers".to_string(), layer(air)), (crate::spindlestart::KEY.to_string(), m)].into_iter().collect());
            Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().ok().unwrap()
        };
        assert!(make(true, false).gcode.is_some_and(|g| crate::laserstep::switches_m8(&g)));
        assert!(make(false, true).gcode.is_some());
        let r = make(true, true);
        assert!(r.gcode.is_none() && r.none == tx.t("lst.airSpindle"));
    }

    #[test]
    fn collet_nut_warning_for_the_deep_tool_only() {
        let tx = Texts::new("en");
        let lib = |out: &str| format!(r#"[{{"id":"a","name":"A","type":"endmill","diameter":3,"shankDia":3,"length":38,"stepZ":2{out}}},{{"id":"b","name":"B","type":"endmill","diameter":2,"shankDia":3,"length":38,"stepZ":1,"stickout":12}}]"#);
        let rect = |tool: &str, z: f64| format!(r#"{{"type":"polyline","points":[{{"x":0,"y":0}},{{"x":60,"y":0}},{{"x":60,"y":60}}],"closed":true,"x":0,"y":0,"w":60,"h":60,"toolId":"{tool}","millingMode":"pocket","millingDepth":{z}}}"#);
        let p = Project::parse(&format!(r#"{{"format":"cnc-craft-project","machineMode":"mill","shapes":[{},{}]}}"#, rect("a", -18.0), rect("b", -3.0))).ok().unwrap();
        let make = |out: &str| {
            let st = Settings::from_map([("cnc_craft_tool_library".to_string(), lib(out))].into_iter().collect());
            Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().ok().unwrap()
        };
        let (none, short, long) = (make(""), make(r#","stickout":16"#), make(r#","stickout":25"#));
        assert!(none.nut.is_empty() && long.nut.is_empty(), "{:?} {:?}", none.nut, long.nut);
        assert!(short.nut.len() == 1 && short.nut[0].starts_with("A:") && short.warnings.contains(&short.nut[0]), "{:?}", short.nut);
        // der G-Code bleibt derselbe
        assert!(none.gcode.is_some() && none.gcode == short.gcode && none.gcode == long.gcode);
    }

    #[test]
    fn tool_order_by_hand_reaches_the_program() {
        let tx = Texts::new("en");
        let lib = r#"[{"id":"a","name":"A","type":"endmill","diameter":3,"stepZ":1},{"id":"b","name":"B","type":"endmill","diameter":2,"stepZ":1}]"#;
        let rect = |tool: &str| format!(r#"{{"type":"polyline","points":[{{"x":0,"y":0}},{{"x":60,"y":0}},{{"x":60,"y":60}}],"closed":true,"x":0,"y":0,"w":60,"h":60,"toolId":"{tool}","millingMode":"pocket","millingDepth":-1}}"#);
        let names = |tools: &str, order: &[&str]| -> Vec<String> {
            let text = format!(r#"{{"format":"cnc-craft-project","machineMode":"mill","tools":{tools},"shapes":[{},{}]}}"#, rect("a"), rect("b"));
            let mut p = Project::parse(&text).ok().unwrap();
            crate::toolorder::store(&mut p, &order.iter().map(|s| s.to_string()).collect::<Vec<_>>());
            let st = Settings::from_map([("cnc_craft_tool_library".to_string(), lib.to_string())].into_iter().collect());
            let made = Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().ok().unwrap();
            made.section_tools.into_iter().map(|t| t.unwrap().1).collect()
        };
        assert_eq!(names("[]", &[]), ["B", "A"]);
        assert_eq!(names("[]", &["a", "b"]), ["A", "B"]);
        // the file's own "a" is another cutter: it gets a new id, the order follows it
        let own = r#"[{"id":"a","name":"Own","type":"endmill","diameter":5,"stepZ":1}]"#;
        assert_eq!(names(own, &[]), ["B", "Own"]);
        assert_eq!(names(own, &["a", "b"]), ["Own", "B"]);
        // dragging stores the ids of the file, not the new ones
        let p = Project::parse(&format!(r#"{{"format":"cnc-craft-project","machineMode":"mill","tools":{own},"shapes":[{}]}}"#, rect("a"))).ok().unwrap();
        let st = Settings::from_map([("cnc_craft_tool_library".to_string(), lib.to_string())].into_iter().collect());
        assert_eq!(Job { project: &p, settings: &st, tx: &tx, grbl: None }.file_tool_ids(), ["a", "b", "a"]);
    }

    /// Namen der mitgelieferten Ebenen, Schnitte und Fräser: im Kommentar in der Sprache des Programms, bei Chinesisch auf
    /// Englisch. Am Programm selbst ändert sich dadurch nichts
    #[test]
    fn shipped_names_in_the_comments_follow_the_language() {
        let rect = r#"{"id":"r","type":"polyline","points":[{"x":40,"y":60},{"x":120,"y":60},{"x":120,"y":140},{"x":40,"y":140}],"closed":true,"x":40,"y":60,"w":80,"h":80,"millingMode":"outside","millingDepth":-2}"#;
        let de = crate::libdata::Libs::load(&Settings::from_map(Default::default()), &Texts::new("de"));
        let lists = [("cnc_craft_laser_layers", &de.laser), ("cnc_craft_plasma_cuts", &de.plasma), ("cnc_craft_tool_library", &de.tools)];
        let st = Settings::from_map(lists.iter().map(|(k, l)| (k.to_string(), json!(l.items).to_string())).collect());
        let make = |mode: &str, lang: &str| {
            let tx = Texts::new(lang);
            let p = Project::parse(&format!(r#"{{"format":"cnc-craft-project","machineMode":"{mode}","shapes":[{rect}]}}"#)).ok().unwrap();
            Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().ok().unwrap().gcode.unwrap()
        };
        let moves = |g: &str| g.lines().map(|l| l.split('(').next().unwrap().trim().to_string()).filter(|l| !l.is_empty()).collect::<Vec<_>>();
        for (mode, names) in [("laser", ["Schneiden", "Cut", "Decoupe"]), ("plasma", ["Stahl 2 mm 40 A", "Steel 2 mm 40 A", "Acier 2 mm 40 A"]), ("mill", ["3 mm Universal-Schaftfraeser", "3 mm general purpose end mill", "Fraise universelle 3 mm"])] {
            let g: Vec<String> = ["de", "en", "fr", "zh"].iter().map(|l| make(mode, l)).collect();
            for (i, want) in [names[0], names[1], names[2], names[1]].iter().enumerate() {
                assert!(g[i].contains(want), "{mode} {want}:\n{}", &g[i][..g[i].len().min(900)]);
                assert!(!g[i].contains("??"), "{mode} {i}");
                assert_eq!(moves(&g[i]), moves(&g[0]), "{mode} {i}");
            }
        }
    }
}
