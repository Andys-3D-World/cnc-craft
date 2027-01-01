//! PLATINE FRÄSEN im Probestück – Ablauf wie src-ui/pcbh.rs der App (Fenster: pcbwin.rs). Gerber- und Bohrdateien (einzeln
//! oder als ZIP) → Platine, Isolationsbahnen, Löcher, Kontur → normale Formen. Gerechnet wird mit dem Rust der App,
//! unverändert eingebunden: pcbparse.rs (Lesen), pcbjob.rs (Rolle, Platine, Löcher, Werkzeug, Formen), pcbiso.rs
//! (Isolationsbahnen), zipread.rs (ZIP). Hier nur die Schritte dazwischen, in derselben Reihenfolge wie pcbh.rs.
//! Das Fenster fügt nur Formen ein; gestartet wird nichts.
//! Zwilling: `tests/pcb-fixtures.ts` → `tests/fixtures/pcb-twins.json` (Formen und G-Code wie die App).
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::{pcbiso, pcbjob, pcbparse, zipread};
use serde_json::{json, Map, Value};

pub const KEY: &str = "cnc_craft_pcb";
const ZIP_MAX: usize = 32 * 1024 * 1024;
const TEXT_MAX: usize = 60 * 1024 * 1024;
pub const ROLES: [&str; 5] = ["top", "bottom", "outline", "drill", "ignore"];
/// Zahlenfelder: Schlüssel, kleinster, größter Wert (NUMS in pcbh.rs)
pub const NUMS: [(&str, f64, f64); 8] =
    [("x", -5000.0, 5000.0), ("y", -5000.0, 5000.0), ("thick", 0.1, 20.0), ("isoDepth", 0.01, 2.0), ("passes", 1.0, 40.0), ("overlap", 0.0, 90.0), ("drillMore", 0.0, 5.0), ("outMore", 0.0, 5.0)];
/// Endungen, die ins Platinen-Fenster gehen (PCB_EXTENSIONS in pcbDialog.ts; .txt wie impmgr.rs)
pub const EXTS: [&str; 17] = ["gbr", "ger", "gtl", "gbl", "gko", "gm1", "gm3", "gml", "cmp", "sol", "pho", "drl", "xln", "exc", "drd", "zip", "txt"];

/// Eine gelesene Datei (PcbFile in pcbJob.ts)
#[derive(Clone, Debug)]
pub struct PcbFile {
    pub name: String,
    pub role: String,
    pub gerber: Option<Value>,
    pub drill: Option<Value>,
}

fn job(call: Value) -> Value {
    // wie pcbNow: über JSON (JSON.parse(JSON.stringify(call)))
    pcbjob::call(call.as_array().map(Vec::as_slice).unwrap_or(&[]))
}

/// readPcbFile: Bohrdatei mit Löchern, sonst Gerber; None = weder noch
pub fn read_file(name: &str, text: &str) -> Option<PcbFile> {
    if pcbparse::looks_like_excellon(text) {
        let d = serde_json::to_value(pcbparse::parse_excellon(text).ok()?).ok()?;
        let some = |k: &str| d[k].as_array().is_some_and(|a| !a.is_empty());
        return (some("holes") || some("slots")).then(|| PcbFile { name: name.into(), role: "drill".into(), gerber: None, drill: Some(d) });
    }
    if pcbparse::looks_like_gerber(text) {
        let g = serde_json::to_value(pcbparse::parse_gerber(text).ok()?).ok()?;
        let role = pcbjob::guess_role(name, g["func"].as_str().unwrap_or("")).to_string();
        // Bohrdatei im Gerber-Format (KiCad: „Gerber X2“): Löcher und Langlöcher wie aus einer Excellon-Datei
        if role == "drill" {
            return Some(match gerber_drill(&g) {
                Some(d) => PcbFile { name: name.into(), role, gerber: None, drill: Some(d) },
                None => PcbFile { name: name.into(), role: "ignore".into(), gerber: Some(g), drill: None },
            });
        }
        return Some(PcbFile { name: name.into(), role, gerber: Some(g), drill: None });
    }
    None
}

/// Löcher aus einem Gerber: jeder runde Blitz ist ein Loch, jeder Strich mit runder Blende ein Langloch; None = keines dabei
fn gerber_drill(g: &Value) -> Option<Value> {
    let (mut holes, mut slots) = (vec![], vec![]);
    for o in g["objs"].as_array()? {
        match o["k"].as_str() {
            Some("flash") => {
                let c = o["parts"].as_array().and_then(|p| p.iter().find_map(|p| p["c"].as_array()));
                if let Some((c, r)) = c.and_then(|c| Some((c, c.get(2)?.as_f64()?))).filter(|c| c.1 > 0.0) {
                    holes.push(json!({ "x": c[0], "y": c[1], "d": r * 2.0 }));
                }
            }
            Some("stroke") if num(o, "r") > 0.0 => {
                let d = num(o, "r") * 2.0;
                if o["a"] == o["b"] {
                    holes.push(json!({ "x": o["a"][0], "y": o["a"][1], "d": d }));
                } else {
                    slots.push(json!({ "pts": [o["a"], o["b"]], "d": d }));
                }
            }
            _ => {}
        }
    }
    (!holes.is_empty() || !slots.is_empty()).then(|| json!({ "holes": holes, "slots": slots, "guessed": false }))
}

/// Nicht aus einer ZIP nehmen (files_from in pcbh.rs: __MACOSX und Endungen ohne Platinen-Inhalt)
fn unwanted(name: &str) -> bool {
    let l = name.to_lowercase();
    l.contains("__macosx") || [".pdf", ".png", ".jpg", ".jpeg", ".csv", ".step", ".stp", ".wrl", ".gbrjob"].iter().any(|e| l.ends_with(e))
}

/// Gerber/Bohrdateien aus einer Datei (auch ZIP). Fehler: Kennung „zip“ (kaputt) oder „too-big“
pub fn files_from(name: &str, bytes: &[u8]) -> Result<Vec<PcbFile>, &'static str> {
    if bytes.len() >= 2 && bytes[0] == 80 && bytes[1] == 75 {
        let dir = zipread::directory(bytes).map_err(|_| "zip")?;
        let pick: Vec<usize> = dir.iter().enumerate().filter(|(_, it)| it.cand && !unwanted(&it.name)).map(|(i, _)| i).collect();
        if pick.is_empty() {
            return Ok(vec![]);
        }
        let got = zipread::files(bytes, &pick, 300, ZIP_MAX, TEXT_MAX).map_err(|e| if e == "too-big" { "too-big" } else { "zip" })?;
        return Ok(got.iter().filter_map(|(n, d)| read_file(n, &crate::import::decode_text(d))).collect());
    }
    if bytes.len() > TEXT_MAX {
        return Err("too-big");
    }
    Ok(read_file(name, &crate::import::decode_text(bytes)).into_iter().collect())
}

/// Loch-Ø auf 2 Stellen
pub fn key(d: f64) -> f64 {
    js_round(d * 100.0) / 100.0
}

fn num(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn ty(t: &Value) -> &str {
    t.get("type").and_then(Value::as_str).unwrap_or("")
}
fn id(t: &Value) -> &str {
    t.get("id").and_then(Value::as_str).unwrap_or("")
}

/// Werkzeuge für die Isolation: V-Stichel, Fase, Schaftfräser (vbits in pcbh.rs)
pub fn vbits(tools: &[Value]) -> Vec<&Value> {
    tools.iter().filter(|x| matches!(ty(x), "vbit" | "chamfer" | "endmill")).collect()
}
/// Werkzeuge für die Kontur: Schaft- und Eckradiusfräser
pub fn mills(tools: &[Value]) -> Vec<&Value> {
    tools.iter().filter(|x| matches!(ty(x), "endmill" | "bullnose")).collect()
}

/// Werte ab Werk, darüber die gemerkten (gleicher Typ, endliche Zahlen), dann die Werkzeuge gewählt (show in pcbh.rs)
pub fn opts(saved: Option<&Value>, tools: &[Value]) -> Map<String, Value> {
    let Value::Object(mut o) = json!({ "side": "top", "x": 10, "y": 10, "thick": 1.6, "isoOn": true, "isoTool": "", "isoDepth": 0.1, "passes": 2, "overlap": 40,
        "drillOn": true, "drillMore": 0.3, "outOn": true, "outTool": "", "outMore": 0.2, "tabs": true }) else { unreachable!() };
    if let Some(s) = saved.and_then(Value::as_object) {
        for (k, v) in o.iter_mut() {
            let Some(n) = s.get(k) else { continue };
            let same = match (&*v, n) {
                (Value::Number(_), Value::Number(x)) => x.as_f64().is_some_and(f64::is_finite),
                (Value::String(_), Value::String(_)) | (Value::Bool(_), Value::Bool(_)) => true,
                _ => false,
            };
            if same {
                *v = n.clone();
            }
        }
    }
    if o["side"] != json!("bottom") {
        o.insert("side".into(), json!("top"));
    }
    // V-Stichel, sonst der kleinste Fräser; Kontur: ein Fräser 1 … 2,5 mm, sonst der erste
    let pick = |want: &Value, list: &[&Value], ok: &dyn Fn(&Value) -> bool| -> Value {
        if list.iter().any(|x| x.get("id") == Some(want)) {
            return want.clone();
        }
        list.iter().find(|x| ok(x)).or(list.first()).map(|x| id(x)).filter(|s| !s.is_empty()).map_or(json!(""), |s| json!(s))
    };
    let vb = vbits(tools);
    let finest = vb.iter().map(|x| num(x, "diameter")).fold(f64::INFINITY, f64::min);
    let any_v = vb.iter().any(|x| ty(x) == "vbit");
    let iso = pick(&o["isoTool"], &vb, &|x| if any_v { ty(x) == "vbit" } else { num(x, "diameter") == finest });
    o.insert("isoTool".into(), iso);
    let ml = mills(tools);
    let out = pick(&o["outTool"], &ml, &|x| {
        let d = crate::jobtext::js_number(x.get("diameter"));
        (1.0..=2.5).contains(&d)
    });
    o.insert("outTool".into(), out);
    o
}

/// Zustand des Fensters ohne Oberfläche
#[derive(Clone, Debug, Default)]
pub struct Core {
    pub files: Vec<PcbFile>,
    pub o: Map<String, Value>,
    /// Loch-Ø (auf 0,01 mm) → Werkzeug-Kennung, "new" (Bohrer anlegen) oder "" (weglassen)
    pub hole_tool: Vec<(f64, String)>,
    pub board: Option<Value>,
    pub iso: Option<Value>,
    pub iso_err: String,
}

impl Core {
    pub fn on(&self, k: &str) -> f64 {
        num(&Value::Object(self.o.clone()), k)
    }
    pub fn flag(&self, k: &str) -> bool {
        self.o.get(k) == Some(&Value::Bool(true))
    }
    pub fn side(&self) -> &str {
        self.o.get("side").and_then(Value::as_str).unwrap_or("top")
    }
    pub fn tool<'a>(&self, tools: &'a [Value], k: &str) -> Option<&'a Value> {
        let want = self.o.get(k)?;
        tools.iter().find(|x| x.get("id") == Some(want))
    }
    pub fn hole(&self, d: f64) -> Option<&str> {
        self.hole_tool.iter().find(|(k, _)| *k == d).map(|(_, v)| v.as_str())
    }
    pub fn set_hole(&mut self, d: f64, v: String) {
        match self.hole_tool.iter_mut().find(|(k, _)| *k == d) {
            Some(e) => e.1 = v,
            None => self.hole_tool.push((d, v)),
        }
    }
    /// Kupfer der gefrästen Seite (alle Dateien mit dieser Rolle)
    pub fn copper_objs(&self) -> Vec<Value> {
        let side = self.side();
        self.files.iter().filter(|f| f.role == side).filter_map(|f| f.gerber.as_ref()).flat_map(|g| g["objs"].as_array().cloned().unwrap_or_default()).collect()
    }
    pub fn copper_files(&self) -> usize {
        let side = self.side();
        self.files.iter().filter(|f| f.role == side && f.gerber.is_some()).count()
    }
    /// nur eine Kupferlage da: diese Seite (auto_side)
    pub fn auto_side(&mut self) {
        let has = |r: &str| self.files.iter().any(|f| f.role == r);
        if !has(self.side()) {
            if has("top") {
                self.o.insert("side".into(), json!("top"));
            } else if has("bottom") {
                self.o.insert("side".into(), json!("bottom"));
            }
        }
    }
    /// weitere Dateien (gleicher Name: nicht doppelt)
    pub fn more(&mut self, more: Vec<PcbFile>) {
        for m in more {
            if !self.files.iter().any(|f| f.name == m.name) {
                self.files.push(m);
            }
        }
    }

    /// Lochgrößen mit Anzahl (bySize über Löcher und Langlöcher)
    pub fn sizes(&self) -> Vec<(f64, usize)> {
        let Some(b) = &self.board else { return vec![] };
        let mut list: Vec<Value> = b["holes"].as_array().cloned().unwrap_or_default();
        for s in b["slots"].as_array().into_iter().flatten() {
            list.push(json!({ "x": 0, "y": 0, "d": s["d"] }));
        }
        job(json!(["bySize", list])).as_array().into_iter().flatten().map(|s| (num(s, "d"), s["holes"].as_array().map_or(0, Vec::len))).collect()
    }

    /// Platine aus allen Dateien und Werkzeug-Vorschläge für neue Lochgrößen (compute in pcbh.rs, erster Teil)
    pub fn board_and_holes(&mut self, tools: &[Value]) {
        let slim: Vec<Value> = self
            .files
            .iter()
            .map(|f| {
                json!({ "role": f.role,
                    "gerber": f.gerber.as_ref().map_or(Value::Null, |g| json!({ "lines": g["lines"], "objs": g["objs"] })),
                    "drill": f.drill.as_ref().map_or(Value::Null, |d| json!({ "holes": d["holes"], "slots": d["slots"] })) })
            })
            .collect();
        let b = job(json!(["board", slim]));
        self.board = (b.get("box").is_some_and(|x| !x.is_null()) && b["loops"].is_array() && b["holes"].is_array()).then_some(b);
        for (d, _) in self.sizes() {
            if self.hole(d).is_none() {
                let p = job(json!(["pickHoleTool", d, tools]));
                let v = p.get("id").and_then(Value::as_str).map(String::from).unwrap_or_else(|| if d <= 3.2 { "new".into() } else { String::new() });
                self.set_hole(d, v);
            }
        }
        self.iso = None;
        self.iso_err.clear();
    }

    /// Breite der Nut des Isolations-Werkzeugs in der eingestellten Tiefe (0 ohne Werkzeug)
    pub fn width(&self, tools: &[Value]) -> f64 {
        match self.tool(tools, "isoTool") {
            Some(t) => cut_width(t, self.o.get("isoDepth")),
            None => 0.0,
        }
    }

    /// Auftrag für die Isolationsbahnen; Err = nichts zu rechnen (Some(Text-Schlüssel) = Fehler zeigen)
    pub fn iso_job(&self, tools: &[Value]) -> Result<Value, Option<&'static str>> {
        let w = self.width(tools);
        let objs = self.copper_objs();
        let Some(board) = &self.board else { return Err(None) };
        if !self.flag("isoOn") || self.tool(tools, "isoTool").is_none() || objs.is_empty() || !(w > 0.01) {
            return Err(None);
        }
        let cb = job(json!(["gerberBox", objs]));
        if cb.is_null() {
            return Err(None);
        }
        let b = &board["box"];
        let bx = json!({ "x0": num(b, "x0").min(num(&cb, "x0")), "y0": num(b, "y0").min(num(&cb, "y0")),
            "x1": num(b, "x1").max(num(&cb, "x1")), "y1": num(b, "y1").max(num(&cb, "y1")) });
        if num(&bx, "x1") - num(&bx, "x0") > 1200.0 || num(&bx, "y1") - num(&bx, "y0") > 1200.0 {
            return Err(Some("pcb.tooBig"));
        }
        Ok(json!({ "objs": objs, "box": bx, "width": w, "passes": self.o["passes"], "overlap": self.on("overlap") / 100.0 }))
    }

    /// Wert eines Zahlenfelds übernehmen (num in pcbh.rs): außerhalb der Grenzen bleibt der alte. true = neu rechnen
    pub fn set_num(&mut self, k: &str, v: f64) -> Option<bool> {
        let (_, lo, hi) = NUMS.iter().find(|e| e.0 == k)?;
        if !v.is_finite() || v < *lo || v > *hi {
            return None;
        }
        self.o.insert(k.into(), crate::picture::jn(if k == "passes" { js_round(v) } else { v }));
        Some(matches!(k, "isoDepth" | "passes" | "overlap"))
    }

    /// Hinweise unter der Vorschau (refresh in pcbh.rs), schon übersetzt
    pub fn warnings(&self, tools: &[Value], tx: &crate::texts::Texts, bed: [f64; 2]) -> Vec<String> {
        let mut w = vec![];
        let Some(board) = &self.board else { return w };
        let b = &board["box"];
        if self.flag("isoOn") && self.copper_files() == 0 {
            w.push(tx.tv("pcb.warnNoCopper", &[("side", tx.t(&format!("pcb.side.{}", self.side())))]));
        }
        if !self.iso_err.is_empty() {
            w.push(self.iso_err.clone());
        }
        let iw = self.width(tools);
        if self.flag("isoOn") && iw > 0.6 {
            w.push(tx.tv("pcb.warnWide", &[("w", to_fixed(iw, 2))]));
        }
        if let Some(iso) = &self.iso {
            if iso["bridges"].as_array().is_some_and(|a| !a.is_empty()) {
                w.push(bridges_text(iso, tx));
            }
            if num(iso, "h") > 0.06 {
                w.push(tx.tv("pcb.warnCoarse", &[("h", to_fixed(num(iso, "h"), 2))]));
            }
        }
        let loops = board["loops"].as_array().map_or(0, Vec::len);
        if self.flag("outOn") && loops == 0 {
            w.push(tx.t("pcb.warnNoOutline"));
        }
        let open = num(board, "open");
        if self.flag("outOn") && open > 0.0 {
            w.push(tx.tv("pcb.warnOpen", &[("n", js_num(open))]));
        }
        let off = job(json!(["holesOff", board])).as_f64().unwrap_or(0.0);
        if off > 0.0 {
            w.push(tx.tv("pcb.warnHolesOff", &[("n", js_num(off))]));
        }
        if self.files.iter().any(|f| f.role == "drill" && f.drill.as_ref().is_some_and(|d| d["guessed"] == json!(true))) {
            w.push(tx.t("pcb.warnFormat"));
        }
        let skip: usize = self.sizes().iter().filter(|(d, _)| self.hole(*d).is_none_or(str::is_empty)).map(|(_, c)| c).sum();
        if self.flag("drillOn") && skip > 0 {
            w.push(tx.tv("pcb.warnSkip", &[("n", skip.to_string())]));
        }
        let mut bad: Vec<String> = vec![];
        for f in self.files.iter().filter(|f| f.role != "ignore") {
            for src in [&f.gerber, &f.drill].into_iter().flatten() {
                for x in src["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    if !bad.iter().any(|b| b == x) {
                        bad.push(x.into());
                    }
                }
            }
        }
        if !bad.is_empty() {
            let names: Vec<String> = bad.iter().map(|x| tx.t(&format!("pcb.read.{x}"))).collect();
            w.push(tx.tv("pcb.warnRead", &[("list", names.join(", "))]));
        }
        let (ox, oy) = (self.on("x"), self.on("y"));
        if ox < 0.0 || oy < 0.0 || ox + num(b, "x1") - num(b, "x0") > bed[0] || oy + num(b, "y1") - num(b, "y0") > bed[1] {
            w.push(tx.tv("pcb.warnBed", &[("w", js_num(bed[0])), ("h", js_num(bed[1]))]));
        }
        w
    }

    /// Kann „Einfügen“ etwas einfügen? (okOff in pcbh.rs, umgekehrt)
    pub fn can_insert(&self, busy: bool) -> bool {
        let Some(b) = &self.board else { return false };
        let n = |v: &Value| v.as_array().map_or(0, Vec::len);
        !busy
            && ((self.flag("isoOn") && self.iso.as_ref().is_some_and(|i| n(&i["lines"]) > 0))
                || (self.flag("drillOn") && (n(&b["holes"]) > 0 || n(&b["slots"]) > 0))
                || (self.flag("outOn") && n(&b["loops"]) > 0))
    }

    /// Lochgrößen, für die ein Bohrer angelegt werden soll
    pub fn new_drills(&self) -> Vec<f64> {
        if !self.flag("drillOn") {
            return vec![];
        }
        self.sizes().into_iter().map(|(d, _)| d).filter(|d| self.hole(*d) == Some("new")).collect()
    }

    /// Beschreibungen aller Formen (buildDescs); `made` = neu angelegte Bohrer je Ø
    pub fn descs(&self, tools: &[Value], made: &[(f64, Value)]) -> Value {
        let Some(board) = &self.board else { return Value::Null };
        let it = self.tool(tools, "isoTool");
        let ot = self.tool(tools, "outTool");
        let thick = self.on("thick");
        let iso = match (&self.iso, it) {
            (Some(i), Some(t)) if self.flag("isoOn") => json!({ "lines": i["lines"], "toolId": t["id"], "depth": self.o["isoDepth"] }),
            _ => Value::Null,
        };
        let hole_for = |d: f64| -> Value {
            let k = key(d);
            if let Some((_, t)) = made.iter().find(|(x, _)| *x == k) {
                return t.clone();
            }
            let want = self.hole(k).unwrap_or("");
            tools.iter().find(|x| id(x) == want).cloned().unwrap_or(Value::Null)
        };
        let drill = if self.flag("drillOn") {
            // je Ø (in der Reihenfolge, wie sie zuerst vorkommen) das Werkzeug
            let mut ds: Vec<f64> = vec![];
            for h in board["holes"].as_array().into_iter().flatten().chain(board["slots"].as_array().into_iter().flatten()) {
                let d = num(h, "d");
                if !ds.contains(&d) {
                    ds.push(d);
                }
            }
            json!({ "tools": ds.iter().map(|&d| json!([d, hole_for(d)])).collect::<Vec<_>>(), "depth": thick + self.on("drillMore") })
        } else {
            Value::Null
        };
        let outline = match ot {
            Some(t) if self.flag("outOn") => json!({ "tool": t, "depth": thick + self.on("outMore"), "tabs": self.o["tabs"] }),
            _ => Value::Null,
        };
        let o = json!({ "at": { "x": self.o["x"], "y": self.o["y"] }, "mirror": self.side() == "bottom", "iso": iso, "drill": drill, "outline": outline });
        let r = job(json!(["build", board, o]));
        if r["descs"].is_array() && r["skipped"].is_u64() {
            r
        } else {
            Value::Null
        }
    }
}

/// Text zu den engen Stellen
pub fn bridges_text(iso: &Value, tx: &crate::texts::Texts) -> String {
    let (mg, h) = (iso.get("minGap").and_then(Value::as_f64).unwrap_or(f64::INFINITY), num(iso, "h"));
    let g = if mg < h { format!("< {}", to_fixed(h, 2)) } else { to_fixed(mg, 2) };
    tx.tv("pcb.warnBridges", &[("n", iso["bridges"].as_array().map_or(0, Vec::len).to_string()), ("g", g)])
}

/// Nut-Breite (cutWidth in field.ts → pcbjob.rs; keine endliche Zahl kommt als Text)
pub fn cut_width(tool: &Value, depth: Option<&Value>) -> f64 {
    let plain = |v: Option<&Value>| v.cloned().unwrap_or(Value::Null);
    let t = json!({ "type": tool.get("type").cloned().unwrap_or(Value::Null), "diameter": plain(tool.get("diameter")), "angle": plain(tool.get("angle")), "tipDia": plain(tool.get("tipDia")) });
    let r = job(json!(["cutWidth", t, plain(depth)]));
    r.as_f64().or_else(|| r.as_str().map(|s| crate::jobtext::js_number(Some(&json!(s))))).unwrap_or(f64::NAN)
}

/// Isolationsbahnen rechnen (pcbiso.rs); None = Auftrag unbrauchbar
pub fn isolate(job: &Value) -> Option<Value> {
    let j: pcbiso::IsoJob = serde_json::from_value(job.clone()).ok()?;
    let r = serde_json::to_value(pcbiso::isolate(&j)).ok()?;
    // über JSON wird „unendlich“ (keine enge Stelle) zu null – wie im Fenster zurück auf unendlich (hier: fehlt)
    Some(r)
}

/// Bauplan für den Namen eines Platinenbohrers (shipnames.rs)
pub fn drill_recipe(d: f64) -> crate::shipnames::Name {
    use crate::shipnames::{Name, Part};
    Name::new(Part::Key("pcb.drillName".into()), vec![("d", Part::Plain(to_fixed(d, 2)))])
}

/// Bohrer für eine Lochgröße (ok in pcbh.rs: Schnittwerte vorsichtig, Platine, Hartmetall)
pub fn drill_spec(d: f64, tx: &crate::texts::Texts) -> Value {
    json!({ "name": drill_recipe(d).say(tx), "type": "drill", "diameter": d, "shankDia": 3.175, "fluteLen": (d * 8.0).max(8.0),
        "length": 38, "flutes": 2, "angle": 130, "stepZ": d.min(1.0).max(0.2), "feedrate": 120, "plungeFeed": 120, "rpm": 20000 })
}

/// Formen aus den Beschreibungen (ok in pcbh.rs): Welt-Pixel, Tiefe auf 3 Stellen, Gruppen je Art, Haltestege an der Kontur.
/// `ids`: neue Kennung (ohne „pcb-“)
pub fn shapes_of(descs: &[Value], thick: f64, mut ids: impl FnMut() -> String) -> Vec<Value> {
    let (gi, gh, go) = (format!("pcb-{}", ids()), format!("pcb-{}", ids()), format!("pcb-{}", ids()));
    let mm = 2.0;
    descs
        .iter()
        .map(|d| {
            let px: Vec<Value> = d["pts"].as_array().into_iter().flatten().map(|p| json!({ "x": num(p, "x") * mm, "y": num(p, "y") * mm })).collect();
            let mode = d["mode"].as_str().unwrap_or("on-line");
            let mut s = if d["type"] == json!("circle") {
                let p0 = px.first().cloned().unwrap_or(json!({ "x": 0, "y": 0 }));
                json!({ "id": ids(), "type": "circle", "x": p0["x"], "y": p0["y"], "w": num(d, "r") * mm, "h": num(d, "r") * mm, "rotation": 0, "millingMode": mode, "millingDepth": -2.0 })
            } else {
                let mut s = json!({ "id": ids(), "type": "polyline", "points": px, "closed": d["closed"], "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0, "millingMode": mode, "millingDepth": -2.0 });
                crate::shapes::update_polyline_bounds(&mut s);
                s
            };
            let depth: f64 = to_fixed(num(d, "depth"), 3).parse().unwrap_or(0.0);
            s["millingDepth"] = crate::picture::jn(depth);
            s["toolId"] = d["toolId"].clone();
            match d["kind"].as_str() {
                Some("iso") => s["groupId"] = json!(gi),
                Some("hole" | "slot") => s["groupId"] = json!(gh),
                Some("outline") => s["groupId"] = json!(go),
                _ => {}
            }
            if d["tabs"] == json!(true) {
                s["tabN"] = json!(4);
                s["tabLen"] = json!(3);
                s["tabH"] = crate::picture::jn((thick / 2.0).min(0.8));
            }
            s
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gcode::Job;
    use crate::project::Project;
    use crate::settings::Settings;
    use crate::texts::Texts;
    use std::collections::HashMap;

    use crate::linkedcopies::js_json as J;

    fn twins() -> Vec<Value> {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/pcb-twins.json")).expect("recorded results in native/tests/fixtures");
        serde_json::from_str(&text).unwrap()
    }

    /// A board of our own, written the way KiCad 10 does it: pads from macros, arcs, a filled zone as a region, the
    /// attributes as comments (bottom side) and the drill file in Gerber format, whose holes used to get lost
    #[test]
    fn kicad_10_files_are_understood() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/pcb-kicad10");
        let mut core = Core { o: opts(None, &[]), ..Default::default() };
        for (name, role) in [("F_Cu", "top"), ("B_Cu", "bottom"), ("Edge_Cuts", "outline"), ("PTH-drl", "drill"), ("PTH-drl_map", "ignore")] {
            let name = format!("demo-{name}.gbr");
            let got = files_from(&name, &std::fs::read(format!("{dir}/{name}")).unwrap()).unwrap();
            assert_eq!(got.iter().map(|f| f.role.as_str()).collect::<Vec<_>>(), [role], "{name}");
            core.more(got);
        }
        core.auto_side();
        core.board_and_holes(&[]);
        let b = core.board.clone().expect("a board");
        let n = |v: &Value| v.as_f64().unwrap();
        assert_eq!(b["loops"].as_array().unwrap().len(), 1, "one closed outline");
        let x = &b["box"];
        let (w, h) = (n(&x["x1"]) - n(&x["x0"]), n(&x["y1"]) - n(&x["y0"]));
        assert!((w - 30.0).abs() < 0.01 && (h - 20.0).abs() < 0.01, "{w} x {h}");
        assert_eq!(core.sizes(), [(0.8, 2), (1.0, 1)], "two holes and a slot");
        assert_eq!(b["slots"][0]["pts"], json!([[125.0, -108.0], [125.0, -109.0]]));
        // VCC, OUT and the filled zone are three separate pieces of copper
        let tools = [json!({ "id": "v", "type": "vbit", "diameter": 3.175, "angle": 30, "tipDia": 0.1 })];
        core.o = opts(Some(&Value::Object(core.o.clone())), &tools);
        let iso = core.iso_job(&tools).ok().and_then(|j| isolate(&j)).expect("isolation");
        assert_eq!(iso["nets"], json!(3));
        assert!(!iso["lines"].as_array().unwrap().is_empty());
    }

    /// ZWILLING: dieselbe Platine, dieselben Formen und derselbe G-Code wie das Platinen-Fenster der App
    #[test]
    fn pcb_same_as_the_app() {
        let cases = twins();
        assert!(cases.len() >= 3);
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let settings_map: HashMap<String, String> = c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
            let settings = Settings::from_map(settings_map);
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let tools = crate::libdata::Libs::load(&settings, &tx).tools.items;
            let mut core = Core::default();
            for f in c["files"].as_array().unwrap() {
                core.more(files_from(f[0].as_str().unwrap(), f[1].as_str().unwrap().as_bytes()).unwrap());
            }
            for (i, r) in c["roles"].as_array().unwrap().iter().enumerate() {
                core.files[i].role = r.as_str().unwrap().into();
            }
            core.o = c["opts"].as_object().unwrap().clone();
            core.board_and_holes(&tools);
            for (d, id) in c["holes"].as_object().into_iter().flatten() {
                core.set_hole(d.parse().unwrap(), id.as_str().unwrap().into());
            }
            let want_holes: Vec<(f64, String)> = c["holeTool"].as_array().unwrap().iter().map(|e| (e[0].as_f64().unwrap(), e[1].as_str().unwrap().into())).collect();
            assert_eq!(core.hole_tool, want_holes, "{name}: hole tools");
            let b = core.board.clone().unwrap();
            assert_eq!(crate::linkedcopies::js_json(&b["box"]), crate::linkedcopies::js_json(&c["board"]["box"]), "{name}: board");
            assert_eq!(core.width(&tools), c["width"].as_f64().unwrap(), "{name}: width");
            core.iso = core.iso_job(&tools).ok().and_then(|j| isolate(&j));
            match (&core.iso, &c["iso"]) {
                (Some(i), w) if !w.is_null() => {
                    assert_eq!((i["lines"].as_array().unwrap().len() as u64, J(&i["nets"]), i["bridges"].as_array().unwrap().len() as u64, J(&i["h"])),
                        (w["lines"].as_u64().unwrap(), J(&w["nets"]), w["bridges"].as_u64().unwrap(), J(&w["h"])), "{name}: iso");
                }
                (None, w) => assert!(w.is_null(), "{name}: no iso"),
                _ => panic!("{name}: iso"),
            }
            let built = core.descs(&tools, &[]);
            assert_eq!(J(&built["skipped"]), J(&c["skipped"]), "{name}: skipped");
            // Kennungen wie in der App (dort Zufall), damit Formen und G-Code Zeichen für Zeichen vergleichbar sind
            let want = c["shapes"].as_array().unwrap();
            let mut got = shapes_of(built["descs"].as_array().unwrap(), core.on("thick"), || "x".into());
            assert_eq!(got.len(), want.len(), "{name}: shapes");
            for (g, w) in got.iter_mut().zip(want) {
                g["id"] = w["id"].clone();
                if w.get("groupId").is_some() {
                    g["groupId"] = w["groupId"].clone();
                }
            }
            for (i, (g, w)) in got.iter().zip(want).enumerate() {
                assert_eq!(crate::linkedcopies::js_json(g), crate::linkedcopies::js_json(w), "{name}: shape {i}");
            }
            let proj = json!({ "format": "cnc-craft-project", "version": 1, "bed": { "w": 300, "h": 200 }, "shapes": got, "machineMode": "mill" });
            let project = Project::parse(&proj.to_string()).ok().unwrap();
            let job = Job { project: &project, settings: &settings, tx: &tx, grbl: None };
            let file = job.file("cnc-auftrag.gcode").unwrap_or_else(|r| panic!("{name}: refused {r:?}")).made;
            let (a, w) = (file.gcode.unwrap_or_default(), c["gcode"].as_str().unwrap_or("").to_string());
            let at = a.lines().zip(w.lines()).position(|(x, y)| x != y);
            assert!(a == w, "{name}: G-code differs at line {at:?}: {:?} / app {:?}", at.and_then(|i| a.lines().nth(i)), at.and_then(|i| w.lines().nth(i)));
            assert_eq!(J(&serde_json::to_value(&file.warnings).unwrap()), J(&c["warnings"]), "{name}: warnings");
        }
    }

    #[test]
    fn options_and_tools_like_the_window() {
        let tools = vec![
            json!({ "id": "e3", "type": "endmill", "diameter": 3 }),
            json!({ "id": "e1", "type": "endmill", "diameter": 1.5 }),
            json!({ "id": "c1", "type": "chamfer", "diameter": 6 }),
        ];
        // kein V-Stichel: der kleinste der drei; Kontur: der erste mit 1 … 2,5 mm
        let o = opts(Some(&json!({ "x": "7", "passes": 3, "side": "left", "tabs": false, "thick": null })), &tools);
        assert_eq!((o["isoTool"].clone(), o["outTool"].clone(), o["x"].clone(), o["passes"].clone(), o["side"].clone(), o["tabs"].clone(), o["thick"].clone()),
            (json!("e1"), json!("e1"), json!(10), json!(3), json!("top"), json!(false), json!(1.6)));
        let mut c = Core { o, ..Default::default() };
        assert_eq!(c.set_num("passes", 2.6), Some(true));
        assert_eq!(c.o["passes"], json!(3));
        assert_eq!(c.set_num("x", 9999.0), None);
        assert_eq!(c.set_num("thick", 2.0), Some(false));
        assert_eq!(c.width(&tools), 1.5);
        assert!(!c.can_insert(false));
        assert!(files_from("a.txt", b"hello").unwrap().is_empty());
        assert_eq!(files_from("x.zip", b"PK\x03\x04broken").err(), Some("zip"));
        let d = drill_spec(0.8, &Texts::new("en"));
        assert_eq!((d["fluteLen"].clone(), d["stepZ"].clone()), (json!(8.0), json!(0.8)));
    }
}
