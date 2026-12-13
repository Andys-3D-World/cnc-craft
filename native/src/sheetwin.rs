//! EINRICHTEBLATT im Probestück – wie src-ui/sheeth.rs der App: Werkzeuge, Platte, Teilgröße, Laufzeit, Nullpunkt,
//! Bearbeitungen, Werkzeugwechsel, Hinweise, Sperrzonen und das Bild der Schnitte. Aus der Zeichnung oder – ist ein Job
//! geladen – aus seinen Zeilen. Die Seite selbst schreibt sheetpage.rs der App (unverändert); „Als HTML speichern“
//! schreibt dieselbe Datei wie die App genau unter den gewählten Pfad, „Drucken“ öffnet sie im Browser.
//! Noch nicht: das Blatt für zweiseitiges Fräsen und die Seite „Zusammenbau“ geteilter Teile (nur in der App).
//! Programme werden nur gelesen, nichts wird gestartet.
//! Zwilling: `tests/job-extras-fixtures.ts` → `tests/fixtures/job-extras-twins.json`.
use crate::costwin::{front, layers_used, motion, stock};
use crate::gcode::Job;
use crate::jobtext::{ascii, js_number, js_string};
use crate::jsmath::{js_num, to_fixed};
use crate::project::{is_keep_out, Project};
use crate::settings::Settings;
use crate::shapes::{self, truthy};
use crate::texts::{plain, Texts, LANGS};
use crate::theme::{MUTED, TEXT, WARNING};
use crate::{gcodesim, keepout, magazine, milljob, onionskin, setupsheet, sheetpage, softlimits, App};
use eframe::egui::{self, RichText};
use serde_json::{json, Value};
use std::collections::HashMap;

const MM: f64 = 2.0;

/// Text der App mit Platzhaltern, wie gespeichert (die Seite maskiert ihn selbst)
fn tr(tx: &Texts, k: &str, vars: &[(&str, String)]) -> String {
    let mut s = tx.raw(k);
    for (n, v) in vars {
        s = s.split(&format!("{{{n}}}")).collect::<Vec<_>>().join(v);
    }
    s
}

fn fmt_time(s: f64) -> String {
    let m = crate::jsmath::js_round(s / 60.0);
    if s < 60.0 {
        return format!("{} s", js_num(crate::jsmath::js_round(s)));
    }
    if m >= 60.0 {
        let mm = js_num(m % 60.0);
        let mm = if mm.encode_utf16().count() < 2 { format!("0{mm}") } else { mm };
        format!("{} h {} min", js_num((m / 60.0).floor()), mm)
    } else {
        format!("{} min", js_num(m))
    }
}

/// `String(Number(v.toFixed(2)))`
fn f2(v: f64) -> String {
    js_num(to_fixed(v, 2).parse::<f64>().unwrap_or(f64::NAN))
}

/// Was der Maschinenteil zum Blatt beiträgt
#[derive(Default)]
pub struct Machine<'a> {
    pub settings: Option<&'a HashMap<String, String>>,
    pub firmware: Option<&'a str>,
    pub mpos: Option<[f64; 3]>,
    pub wpos: Option<[f64; 3]>,
    pub home_lost: bool,
}

/// Ein geladener Job (Zeilen und Name), den das Blatt statt der Zeichnung zeigt
pub struct Loaded<'a> {
    pub lines: &'a [String],
    pub label: &'a str,
}

/// Werkzeuge der Zeichnung (Laser: Ebenen, Plasma: Schnitte) – aus einer Datei: keine (tool_rows)
fn tool_rows(p: &Project, st: &Settings, tx: &Texts) -> Vec<Value> {
    let job = Job { project: p, settings: st, tx, grbl: None };
    let lib = job.libraries();
    let list: Vec<Value> = lib.bed.iter().filter(|s| !crate::project::is_back(s)).filter(|s| !is_keep_out(s) && s.get("type").and_then(Value::as_str) != Some("image")).cloned().collect();
    let mode = p.bed_mode(p.active);
    let dash = || json!("–");
    let mut rows = vec![];
    if mode == "laser" {
        for (i, l) in layers_used(&lib.layers, lib.layer, &list).into_iter().enumerate() {
            let th = js_number(l.get("thickness"));
            let mut parts = vec![];
            if truthy(l.get("material")) {
                parts.push(js_string(&l["material"]));
            }
            if th > 0.0 {
                parts.push(format!("{} mm", f2(th)));
            }
            rows.push(json!({ "no": js_num((i + 1) as f64), "name": l.get("name").cloned().unwrap_or(Value::Null), "dia": dash(), "type": parts.join(" "), "len": dash() }));
        }
        return rows;
    }
    let id_of = |v: &Value| v.get("id").and_then(Value::as_str).map(String::from);
    if mode == "plasma" {
        let mut seen: Vec<String> = vec![];
        for s in &list {
            let id = s.get("plasmaCutId").and_then(Value::as_str).filter(|i| !i.is_empty());
            let c = id.and_then(|i| lib.cuts.iter().find(|c| c.get("id").and_then(Value::as_str) == Some(i))).or_else(|| lib.cut.and_then(|i| lib.cuts.get(i))).or_else(|| lib.cuts.first());
            let Some(c) = c else { continue };
            let key = id_of(c).unwrap_or_default();
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            let kerf = c.get("kerf");
            rows.push(json!({ "no": js_num((rows.len() + 1) as f64), "name": c.get("name").cloned().unwrap_or(Value::Null),
                "dia": if truthy(kerf) { json!(format!("{} mm", js_string(&c["kerf"]))) } else { dash() }, "type": "", "len": dash() }));
        }
        return rows;
    }
    let mag = magazine::clean_magazine(&job.magazine_raw());
    let get_tool = |id: Option<&str>| id.filter(|i| !i.is_empty()).and_then(|i| lib.tools.iter().find(|t| t.get("id").and_then(Value::as_str) == Some(i)));
    let mut seen: Vec<String> = vec![];
    let mut add = |tl: Option<&Value>, rows: &mut Vec<Value>| {
        let Some(tl) = tl else { return };
        let id = id_of(tl).unwrap_or_default();
        if seen.contains(&id) {
            return;
        }
        seen.push(id.clone());
        let n = lib.tools.iter().position(|t| id_of(t).as_deref() == Some(id.as_str())).map_or(0, |i| i + 1);
        let mut no = format!("T{n}");
        if mode == "mill" {
            if let Some(sl) = magazine::slot_for_tool(&mag, &id) {
                no += &format!(" · {}", tr(tx, "mag.slotN", &[("n", js_num(sl.n))]));
            }
        }
        let len = tl.get("length");
        rows.push(json!({
            "no": no, "name": tl.get("name").cloned().unwrap_or(Value::Null),
            "dia": format!("{} mm", tl.get("diameter").map(js_string).unwrap_or_else(|| "undefined".into())),
            "type": tx.raw(&format!("tl.type.{}", tl.get("type").map(js_string).unwrap_or_else(|| "undefined".into()))),
            "len": if truthy(len) { json!(format!("{} mm", js_string(&tl["length"]))) } else { dash() },
        }));
    };
    for s in &list {
        let own = get_tool(s.get("toolId").and_then(Value::as_str)).or_else(|| lib.tool.and_then(|i| lib.tools.get(i))).or_else(|| lib.tools.first());
        add(own, &mut rows);
        let ops = milljob::ops_of(&json!({ "ops": s.get("ops").cloned().unwrap_or(Value::Null) }));
        for op in ops.as_array().cloned().unwrap_or_default() {
            add(get_tool(op.get("toolId").and_then(Value::as_str)), &mut rows);
        }
    }
    rows
}

/// Texte eines Schlüssels in allen Sprachen der App und in der gewählten, ohne Sonderzeichen (skinInfo)
fn all_texts(tx: &Texts, key: &str) -> Vec<String> {
    let mut v: Vec<String> = LANGS.iter().map(|(l, _)| Texts::new(l)).filter(|t| t.has_key(key)).map(|t| t.raw(key)).collect();
    v.push(tx.raw(key));
    v.iter().map(|s| ascii(s)).collect()
}

/// Was das Blatt aus einem Programm liest (program_info)
struct Info {
    prog: gcodesim::Program,
    has: bool,
    b: [f64; 4],
    ops: Value,
    changes: Value,
    skin: String,
    skin_stock: f64,
    part_size: String,
    time: String,
    svg: String,
}

fn program_info(lines: &[String], zones: &[sheetpage::Zone], opts: &gcodesim::Options, tx: &Texts) -> Info {
    let prog = gcodesim::parse(&lines.join("\n"), opts);
    let cut = |i: usize| prog.kind[i] == gcodesim::MOVE_CUT;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut segs = vec![];
    for i in (0..prog.kind.len()).filter(|&i| cut(i)) {
        let (a, b, c, d) = (prog.x0[i] as f64, prog.y0[i] as f64, prog.x1[i] as f64, prog.y1[i] as f64);
        x0 = x0.min(a).min(c);
        x1 = x1.max(a).max(c);
        y0 = y0.min(b).min(d);
        y1 = y1.max(b).max(d);
        segs.push([a, b, c, d]);
    }
    let has = x0 != f64::INFINITY;
    let sum = setupsheet::summarize_job(lines);
    let comments: Vec<Value> = lines.iter().filter(|l| l.starts_with('(')).map(|l| json!(l)).collect();
    let sk = if comments.is_empty() { Value::Null } else { onionskin::skin_from_gcode(&comments, &all_texts(tx, "gc.skin"), &all_texts(tx, "gc.skinCut")) };
    let (skin, skin_stock) = if sk.is_object() {
        let n = |k: &str| js_number(sk.get(k));
        let (h_min, h_max) = (n("hMin"), n("hMax"));
        let h = if h_max - h_min > 0.005 { format!("{}–{}", to_fixed(h_min, 2), to_fixed(h_max, 2)) } else { to_fixed(h_max, 2) };
        let (sh, cutn) = (n("shapes"), n("cut"));
        let mut parts = vec![];
        if sh - cutn > 0.0 {
            parts.push(tr(tx, "sheet.skinStay", &[("n", js_num(sh - cutn)), ("h", h.clone())]));
        }
        if cutn > 0.0 {
            parts.push(tr(tx, "sheet.skinCut", &[("n", js_num(cutn.min(sh))), ("h", h)]));
        }
        (parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · "), n("stock"))
    } else {
        (String::new(), 0.0)
    };
    let part_size = if has { format!("{} × {} mm", to_fixed(x1 - x0, 1), to_fixed(y1 - y0, 1)) } else { "–".into() };
    let time = format!("~ {}", fmt_time(prog.total_time));
    let svg = sheetpage::job_svg(&segs, zones, 6000.0, None);
    Info { has, b: [x0, y0, x1, y1], ops: sum["ops"].clone(), changes: sum["changes"].clone(), skin, skin_stock, part_size, time, svg, prog }
}

/// Sperrzonen in mm (zonesFromShapes): erster Umriss je Zone
fn zones_of(list: &[Value]) -> Vec<sheetpage::Zone> {
    let z: Vec<Value> = list
        .iter()
        .filter(|s| is_keep_out(s))
        .map(|s| {
            let pts: Vec<Value> = shapes::shape_to_paths(s).first().map(|p| p.pts.iter().map(|q| json!({ "x": q.x / MM, "y": q.y / MM })).collect()).unwrap_or_default();
            json!({ "pts": pts })
        })
        .collect();
    serde_json::from_value(Value::Array(z)).unwrap_or_default()
}

/// Überschreitungen der Verfahrwege (limit_report): nur mit verbundener Maschine
fn limit_report(lines: &[String], m: &Machine, tx: &Texts) -> Vec<String> {
    let Some(settings) = m.settings else { return vec![] };
    let here = crate::run::Here { settings, mpos: m.mpos, wpos: m.wpos, home_lost: m.home_lost, wcs: String::new() };
    let (start, env) = crate::run::limit_inputs(&here);
    let ext = softlimits::scan_job_extents(lines, &start);
    let res = softlimits::check_limits(&ext, &env);
    let over: Vec<String> = res
        .over
        .iter()
        .map(|o| {
            let by = to_fixed(o.by, 2);
            if o.kind == "span" {
                tr(tx, "lim.span", &[("axis", o.axis.clone()), ("by", by)])
            } else {
                tr(tx, "lim.over", &[("axis", o.axis.clone()), ("by", by), ("dir", if o.kind == "+" { "+" } else { "−" }.into())])
            }
        })
        .collect();
    if over.is_empty() {
        vec![]
    } else {
        vec![tr(tx, "sheet.limitOver", &[("list", over.join(", "))])]
    }
}

/// Datum wie `new Date().toLocaleString(lang)` – hier in UTC (das Probestück liest keine Zeitzone), mit „UTC“ dahinter
pub fn date_text(secs: u64, lang: &str) -> String {
    let days = (secs / 86400) as i64;
    let (h, mi, s) = ((secs % 86400) / 3600, (secs % 3600) / 60, secs % 60);
    // Tage seit 1970 → Jahr, Monat, Tag (civil_from_days)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let t = format!("{h:02}:{mi:02}:{s:02}");
    let body = match lang {
        "en" => format!("{m}/{d}/{y}, {}:{mi:02}:{s:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, if h < 12 { "AM" } else { "PM" }),
        "de" => format!("{d}.{m}.{y}, {t}"),
        "fr" => format!("{d:02}/{m:02}/{y} {t}"),
        "es" => format!("{d}/{m}/{y}, {}:{mi:02}:{s:02}", h),
        "it" => format!("{d:02}/{m:02}/{y}, {t}"),
        "nl" => format!("{d}-{m}-{y}, {t}"),
        "pl" => format!("{d}.{m:02}.{y}, {t}"),
        _ => format!("{y}-{m:02}-{d:02} {t}"),
    };
    format!("{body} UTC")
}

/// Alles, was aufs Blatt kommt (data in sheeth.rs); Err = Meldung für die Konsole (nichts zu zeigen)
pub fn sheet_data(p: &Project, st: &Settings, tx: &Texts, loaded: Option<Loaded>, m: &Machine, date: &str) -> Result<Value, String> {
    let mode = p.bed_mode(p.active).to_string();
    let rot = crate::gcodesteps::Rotary::load(st);
    let two = mode == "mill" && !rot.on && p.bed_entry(p.active).and_then(|b| b.get("twoSided")).and_then(crate::twosided::clean_setup).is_some_and(|s| s.on);
    if two {
        return Err(tx.t("nat.sheet.twoSided"));
    }
    let list = front(p);
    let from_file = loaded.as_ref().is_some_and(|l| !l.lines.is_empty());
    let (lines, mut warnings, label): (Vec<String>, Vec<String>, String) = match &loaded {
        Some(l) if from_file => (l.lines.to_vec(), vec![], l.label.to_string()),
        _ => {
            let made = Job { project: p, settings: st, tx, grbl: m.settings }.make().map_err(|r| tx.tv("nat.gc.refuse", &[("what", r.what(tx))]))?;
            let Some(gc) = made.gcode else { return Err(plain(&made.none)) };
            let w = made.warnings.iter().chain(&made.notes).cloned().collect();
            (gc.split('\n').map(String::from).collect(), w, String::new())
        }
    };
    let drawing = !from_file;
    let zones = if drawing { zones_of(&list) } else { vec![] };
    let machine = m.settings.map(|s| (s, m.firmware));
    let (opts, source) = motion(st, machine);
    let info = program_info(&lines, &zones, &opts, tx);
    let (_, _, thick) = stock(st, &mode, p.active, p.bed);
    let (sw, sh, _) = stock(st, &mode, p.active, p.bed);
    let deep = 0f64.max(-info.prog.cut_min_z).max(info.skin_stock);
    warnings.extend(limit_report(&lines, m, tx));
    let [x0, y0, x1, y1] = info.b;
    let zero = if info.has { setupsheet::zero_position(x0, y0, x1, y1, 2.0) } else { "other" };
    let zero_text = if zero == "other" && info.has {
        tr(tx, "sheet.zero.other", &[("x", to_fixed(x0, 1)), ("y", to_fixed(y0, 1))])
    } else {
        tx.raw(&format!("sheet.zero.{zero}"))
    };
    let name = if drawing {
        match p.bed_entry(p.active).and_then(|b| b.get("piece")).filter(|v| truthy(Some(v))) {
            Some(pc) => format!("{} – {}", tx.raw("sim.currentDesign"), pc.get("name").map(js_string).unwrap_or_else(|| "undefined".into())),
            None => tx.raw("sim.currentDesign"),
        }
    } else {
        label
    };
    let title = tr(tx, "sheet.title", &[("name", name)]);
    let tools = if drawing { tool_rows(p, st, tx) } else { vec![] };
    let z = if thick != 0.0 && !thick.is_nan() { thick } else { deep };
    let stock_text = tr(tx, "sheet.stockVal", &[("x", js_num(sw)), ("y", js_num(sh)), ("z", to_fixed(z, 2))]);
    let basis = tx.raw(&format!("sim.timeBasis.{source}"));
    let (cmax, cmin) = (info.prog.cut_max_z, info.prog.cut_min_z);
    let zero_z = tx.raw(if cmax <= 0.01 {
        "sheet.zeroZ.top"
    } else if cmin >= -0.01 {
        "sheet.zeroZ.bottom"
    } else {
        "sheet.zeroZ.other"
    });
    let mut zl = vec![];
    for s in list.iter().filter(|s| is_keep_out(s)) {
        let k = s.get("keepOut");
        let (h, mg) = keepout::keep_values(k.and_then(|k| k.get("height")), k.and_then(|k| k.get("margin")));
        zl.push(tr(tx, "sheet.zoneRow", &[("n", (zl.len() + 1).to_string()), ("h", js_num(h)), ("z", to_fixed(h + mg, 1))]));
    }
    let mut data = json!({
        "title": title, "date": date, "tools": tools, "toolsNote": tx.raw("sheet.toolsFromFile"), "stock": stock_text,
        "partSize": info.part_size, "time": info.time, "timeBasis": basis, "zero": zero_text, "zeroZ": zero_z,
        "wcs": tx.raw("sheet.wcsUnknown"), "ops": info.ops, "changes": info.changes, "warnings": warnings, "zones": zl, "svg": info.svg,
    });
    if !info.skin.is_empty() {
        data["skin"] = json!(info.skin);
    }
    Ok(data)
}

/// Texte sheet.* (keysWithPrefix + t) für sheetpage.rs
pub fn sheet_texts(tx: &Texts) -> sheetpage::Texts {
    sheetpage::Texts(tx.en_keys().into_iter().filter(|k| k.starts_with("sheet.")).map(|k| (k.to_string(), tx.raw(k))).collect())
}

/// Seite (ohne Kopf) und ganze Datei wie die App sie speichert
pub fn page(data: &Value, tx: &Texts) -> (String, String) {
    let d: sheetpage::Data = serde_json::from_value(data.clone()).unwrap_or_default();
    let body = sheetpage::html(&d, &sheet_texts(tx));
    let doc = sheetpage::document(&body, data["title"].as_str().unwrap_or(""));
    (body, doc)
}

pub struct SheetWin {
    data: Value,
    doc: String,
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(js_string).collect()).unwrap_or_default()
}

impl App {
    pub(crate) fn sheet_open(&mut self) {
        let st = Settings::load();
        let connected = self.link.connected();
        let m = Machine {
            settings: connected.then_some(&self.link.settings),
            firmware: self.link.firmware.as_deref(),
            mpos: self.link.mpos,
            wpos: self.link.wpos,
            home_lost: self.link.home_lost(),
        };
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let date = date_text(secs, &self.tx.lang);
        let loaded = self.runner.job.as_ref().map(|j| Loaded { lines: &j.lines, label: &j.name });
        match sheet_data(&self.project, &st, &self.tx, loaded, &m, &date) {
            Ok(data) => {
                let (_, doc) = page(&data, &self.tx);
                self.jw.sheet = Some(SheetWin { data, doc });
            }
            Err(msg) => self.log(msg),
        }
    }

    pub(crate) fn sheet_window(&mut self, ctx: &egui::Context) {
        let Some(w) = self.jw.sheet.take() else { return };
        let tx = &self.tx;
        let mut open = true;
        let (mut close, mut save, mut print) = (false, false, false);
        let d = &w.data;
        let s = |k: &str| d[k].as_str().unwrap_or("").to_string();
        egui::Window::new(s("title")).id(egui::Id::unique("nat-sheet")).open(&mut open).collapsible(false).default_width(640.0).default_height(620.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                print = ui.button(tx.t("sheet.print")).on_hover_text(tx.t("nat.sheet.printTip")).clicked();
                save = ui.button(tx.t("sheet.save")).clicked();
                close = ui.button(tx.t("sheet.close")).clicked();
            });
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.label(RichText::new(s("date")).color(MUTED));
                let row = |ui: &mut egui::Ui, k: &str, v: String| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(plain(&tx.raw(k))).strong());
                        ui.label(RichText::new(v).color(TEXT));
                    });
                };
                let head = |ui: &mut egui::Ui, k: &str| {
                    ui.add_space(6.0);
                    ui.label(RichText::new(plain(&tx.raw(k))).strong().size(14.0));
                };
                head(ui, "sheet.tools");
                let tools = d["tools"].as_array().cloned().unwrap_or_default();
                if tools.is_empty() {
                    ui.label(RichText::new(s("toolsNote")).color(MUTED));
                }
                for t in &tools {
                    let f = |k: &str| t.get(k).map(js_string).unwrap_or_default();
                    ui.label(format!("{}  {}  ·  {}  ·  {}  ·  {}", f("no"), f("name"), f("dia"), f("type"), f("len")));
                }
                head(ui, "sheet.setup");
                row(ui, "sheet.stock", s("stock"));
                row(ui, "sheet.part", s("partSize"));
                row(ui, "sheet.time", format!("{} ({})", s("time"), s("timeBasis")));
                row(ui, "sheet.zero", s("zero"));
                row(ui, "sheet.zeroZ", s("zeroZ"));
                row(ui, "sheet.wcs", s("wcs"));
                if d.get("skin").is_some() {
                    row(ui, "sheet.skin", s("skin"));
                }
                let zones = strs(&d["zones"]);
                if !zones.is_empty() {
                    head(ui, "sheet.zones");
                    for z in zones {
                        ui.label(z);
                    }
                }
                head(ui, "sheet.ops");
                for o in d["ops"].as_array().cloned().unwrap_or_default() {
                    let n = |k: &str| o.get(k).and_then(Value::as_f64).map(|v| to_fixed(v, if k == "depth" { 2 } else { 0 })).unwrap_or_else(|| "–".into());
                    ui.label(format!("{}  ·  Z {}  ·  F {}", o.get("label").map(js_string).unwrap_or_default(), n("depth"), n("feed")));
                }
                let changes = d["changes"].as_array().cloned().unwrap_or_default();
                if !changes.is_empty() {
                    head(ui, "sheet.changes");
                    for c in changes {
                        let f = |k: &str| c.get(k).map(js_string).unwrap_or_default();
                        ui.label(format!("{}  {}", f("code"), f("note")));
                    }
                }
                let warn = strs(&d["warnings"]);
                if !warn.is_empty() {
                    head(ui, "sheet.warnings");
                    for x in warn {
                        ui.label(RichText::new(plain(&x)).color(WARNING));
                    }
                }
            });
        });
        let file_name = |p: &std::path::Path| p.display().to_string();
        if save {
            let dlg = rfd::FileDialog::new().set_title(self.tx.t("sheet.save")).add_filter("HTML", &["html"]).set_file_name("setup-sheet.html");
            if let Some(p) = dlg.save_file() {
                let m = match std::fs::write(&p, w.doc.as_bytes()) {
                    Ok(()) => self.tx.tv("sheet.saved", &[("p", file_name(&p))]),
                    Err(e) => self.tx.tv("sheet.saveFailed", &[("e", e.to_string())]),
                };
                self.log(m);
            }
        }
        if print {
            let p = std::env::temp_dir().join("cnc-craft-setup-sheet.html");
            let r = std::fs::write(&p, w.doc.as_bytes()).map_err(|e| e.to_string()).and_then(|_| open_in_browser(&p));
            if let Err(e) = r {
                self.log(self.tx.tv("nat.sheet.browserErr", &[("e", e)]));
            }
        }
        if open && !close {
            self.jw.sheet = Some(w);
        }
    }
}

/// eigene Datei im Standard-Browser öffnen (dort drucken)
fn open_in_browser(p: &std::path::Path) -> Result<(), String> {
    let mut c = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    c.arg(p).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_like_the_app_but_in_utc() {
        // 5. Januar 2026, 08:04:09 UTC
        let t = 1767600249;
        assert_eq!(date_text(t, "de"), "5.1.2026, 08:04:09 UTC");
        assert_eq!(date_text(t, "en"), "1/5/2026, 8:04:09 AM UTC");
        assert_eq!(date_text(t, "fr"), "05/01/2026 08:04:09 UTC");
        assert_eq!(date_text(t, "es"), "5/1/2026, 8:04:09 UTC");
        assert_eq!(date_text(t, "pl"), "5.01.2026, 08:04:09 UTC");
        assert_eq!(fmt_time(59.4), "59 s");
        assert_eq!(fmt_time(3700.0), "1 h 02 min");
    }
}
