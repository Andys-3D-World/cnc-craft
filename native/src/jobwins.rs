//! Fenster und Abläufe aus dem Reiter „Auftrag“ des Probestücks: Kosten (costwin.rs), eigene G-Code-Zeilen
//! (glineswin.rs), Einrichteblatt (sheetwin.rs), Export der Zeichnung (exportwin.rs) und „G-Code laden“ aus einer Datei
//! (jr_load_file in src-ui/jobrun.rs: bereitlegen, prüfen, in der Simulation zeigen – es startet nichts).
use crate::gcodelint;
use crate::settings::Settings;
use crate::texts::Texts;
use crate::{costwin, glineswin, sheetwin, App};
use eframe::egui;
use serde_json::{json, Value};

#[derive(Default)]
pub struct JobWins {
    pub cost: Option<costwin::CostWin>,
    pub glines: Option<glineswin::GlinesWin>,
    pub sheet: Option<sheetwin::SheetWin>,
    /// Export-Fenster offen
    pub export: bool,
    /// Zeichen-Ebenen als Ebenen in die Datei
    pub export_layers: bool,
}

/// Endungen im Dialog „G-Code laden“ (wie die App)
pub const GCODE_EXTS: [&str; 6] = ["gcode", "nc", "tap", "txt", "ngc", "gc"];
/// Regeln, die auch für fremden G-Code gelten (FILE_RULES in src/fileCheck.ts)
const FILE_RULES: [&str; 6] = ["broken-value", "bad-comment", "cut-without-feed", "s-out-of-range", "rapid-torch-on", "end-tool-on"];

/// `.replace(/\([^)]*(?:\)|$)/g, "").replace(/;.*$/, "")`
fn bare(l: &str) -> String {
    let mut out = String::new();
    let mut rest = l;
    while let Some(a) = rest.find('(') {
        out.push_str(&rest[..a]);
        rest = match rest[a..].find(')') {
            Some(b) => &rest[a + b + 1..],
            None => "",
        };
    }
    out.push_str(rest);
    match out.find(';') {
        Some(i) => out[..i].to_string(),
        None => out,
    }
}

/// Auffälliges in den Zeilen eines geladenen Jobs (checkFileLines): {line, text, rule}, line ab 1
pub fn check_file_lines(lines: &[String], mode: &str, s_max: f64) -> Vec<Value> {
    let Ok(o) = serde_json::from_value::<gcodelint::LintOptions>(json!({ "kind": gcodelint::lint_kind_of(mode), "sMax": s_max })) else { return vec![] };
    let all = gcodelint::lint_gcode(&lines.join("\n"), &o);
    all.as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| {
            let rule = i["rule"].as_str().unwrap_or("");
            if !FILE_RULES.contains(&rule) {
                return false;
            }
            if rule == "end-tool-on" {
                return i["text"].as_str().unwrap_or("").starts_with("(tool still on");
            }
            if rule == "broken-value" {
                let n = i["line"].as_u64().unwrap_or(0) as usize;
                let l = bare(n.checked_sub(1).and_then(|k| lines.get(k)).map_or("", String::as_str)).to_lowercase();
                return ["undefined", "nan", "infinity", "null", "[object"].iter().any(|w| l.contains(w));
            }
            true
        })
        .collect()
}

/// Meldung stream.fileWarn zur ersten auffälligen Stelle
pub fn file_warning(issues: &[Value], tx: &Texts) -> Option<String> {
    let f = issues.first()?;
    let s = |k: &str| crate::jobtext::js_string(&f[k]);
    let why = tx.t(&format!("fcheck.{}", s("rule")));
    Some(tx.tv("stream.fileWarn", &[("n", issues.len().to_string()), ("line", s("line")), ("text", s("text")), ("why", why)]))
}

impl App {
    pub(crate) fn job_windows(&mut self, ctx: &egui::Context) {
        self.cost_window(ctx);
        self.glines_window(ctx);
        self.sheet_window(ctx);
        self.job_here_window(ctx);
        self.export_window(ctx);
    }

    /// „G-Code laden“: Datei wählen und als Job bereitlegen (wie jr_load_file). Startet nichts
    pub(crate) fn load_gcode_file(&mut self) {
        let exts = crate::import::dialog_exts(&GCODE_EXTS);
        let list: Vec<&str> = exts.iter().map(String::as_str).collect();
        let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("stream.dlgTitle")).add_filter(self.tx.t("stream.dlgFilter"), &list).pick_file() else { return };
        self.log(self.tx.t("stream.reading"));
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) => return self.log(self.tx.tv("stream.loadError", &[("e", e.to_string())])),
        };
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "G-Code".into());
        self.load_gcode_bytes(&name, &bytes);
    }

    /// G-Code-Text einer Datei als Job bereitlegen (auch aus dem überwachten Ordner, watchwin.rs); true = geladen. Startet nichts
    pub(crate) fn load_gcode_bytes(&mut self, name: &str, bytes: &[u8]) -> bool {
        self.load_gcode_text(name, crate::import::decode_text(bytes), true)
    }

    /// G-Code-Text als Job bereitlegen (Datei, überwachter Ordner, „Übernehmen“ in der Simulation – loadGcode der App).
    /// `check` = fremder G-Code: Prüfung der Datei-Regeln (check_file_lines). Startet nichts
    pub(crate) fn load_gcode_text(&mut self, name: &str, text: String, check: bool) -> bool {
        let name = name.to_string();
        let st = Settings::load();
        let mode = self.project.bed_mode(self.project.active).to_string();
        let spin = if mode == "mill" { crate::spindlestart::stored(st.get(crate::spindlestart::KEY).as_deref()) } else { crate::spindlestart::Setting::default() };
        let s_max = crate::gcode::laser_s_max(&st, &self.tx);
        // Fingerabdruck leer: eine Datei gehört zu keiner Zeichnung (die App fragt dann nie „Zeichnung geändert“);
        // „rotary“ schaltet nur die Prüfung des eigenen G-Codes ab – fremde Dateien prüft check_file_lines darunter
        let inp = crate::run::LoadIn { text: &text, name: &name, mode: &mode, print: String::new(), s_max, spin, rotary: true, step: 0 };
        let (out, loaded) = self.runner.load(&mut self.link, inp, &self.tx);
        for l in out {
            self.log(l);
        }
        let Some(t) = loaded else { return false };
        self.rest.found.file_job = self.runner.job.as_ref().filter(|_| check).map(|j| j.id);
        if let Some(job) = self.runner.job.as_ref().filter(|_| check) {
            let issues = check_file_lines(&job.lines, &mode, s_max);
            if let Some(w) = file_warning(&issues, &self.tx) {
                self.log(w);
            }
        }
        let t = std::sync::Arc::new(t);
        self.check_job(&name, t.clone(), false, vec![], vec![]);
        self.on_job_loaded(&name, t);
        true
    }

    /// Knöpfe der linken Leiste unten (die Fassungen aus dem Reiter „Auftrag“)
    pub(crate) fn strip_job(&mut self, ctx: &egui::Context, icon: &str) {
        match icon {
            "gcode" => self.to_machine(),
            "cost" => self.cost_open(),
            _ => self.job_act(ctx, icon),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_rules_only() {
        assert_eq!(bare("G1 X1 (a) Y2 ; c"), "G1 X1  Y2 ");
        assert_eq!(bare("G0 (open"), "G0 ");
        let l = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        // eigener G-Code würde Leerfahrt mit G1 o. Ä. bemängeln – fremde Dateien nur die sicheren Regeln
        let ok = l(&["G21", "G90", "M3 S1000", "G1 X10 F500", "M5", "M30"]);
        assert!(check_file_lines(&ok, "mill", 1000.0).is_empty());
        let bad = l(&["G21", "G1 X10", "M30"]);
        let issues = check_file_lines(&bad, "mill", 1000.0);
        assert!(issues.iter().all(|i| FILE_RULES.contains(&i["rule"].as_str().unwrap())), "{issues:?}");
    }
}

/// Zwillinge: Kosten, Export und Einrichteblatt genau wie die App (tests/job-extras-fixtures.ts)
#[cfg(test)]
mod twins {
    use crate::costwin::{self, Cell, Fields, Item};
    use crate::exportwin;
    use crate::gcode::Job;
    use crate::project::Project;
    use crate::settings::Settings;
    use crate::sheetwin;
    use crate::texts::Texts;
    use serde_json::{json, Value};

    fn cases() -> Vec<Value> {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/job-extras-twins.json")).unwrap();
        let mut all: Vec<Value> = serde_json::from_str(&text).unwrap();
        // die alte App ließ die mitgelieferten Namen auch in anderen Sprachen deutsch stehen, jetzt folgen sie (shipnames.rs);
        // die gemerkten Preise (cost.init, cost.runs) behalten den Namen, unter dem sie gespeichert sind
        for c in all.iter_mut().filter(|c| c["lang"] != "de") {
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let (cut, ply) = (tx.t("laser.defCut"), tx.t("llib.mat.plywood"));
            let ascii = crate::jobtext::ascii(&cut);
            for at in ["/cost/guess", "/export", "/sheet"] {
                let Some(part) = c.pointer_mut(at) else { continue };
                let t = part.to_string().replace(": Schneiden - ", &format!(": {ascii} - ")).replace("Schneiden", &cut);
                *part = serde_json::from_str(&t.replace("SCHNEIDEN", &ascii.to_uppercase()).replace("Pappel-Sperrholz", &ply)).unwrap();
            }
        }
        all
    }
    fn setup(c: &Value) -> (Project, Settings, Texts) {
        let st: std::collections::HashMap<String, String> = c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
        let Ok(p) = Project::parse(&c["project"].to_string()) else { panic!("project") };
        (p, Settings::from_map(st), Texts::new(c["lang"].as_str().unwrap()))
    }
    /// gleich wie in JSON (Zahlen als Zahl verglichen: 20 == 20.0), sonst der Pfad der ersten Abweichung
    fn same(a: &Value, b: &Value, at: &str) {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => assert_eq!(x.as_f64(), y.as_f64(), "{at}"),
            (Value::Array(x), Value::Array(y)) => {
                assert_eq!(x.len(), y.len(), "{at}: length\nnative {a}\napp    {b}");
                for (i, (p, q)) in x.iter().zip(y).enumerate() {
                    same(p, q, &format!("{at}[{i}]"));
                }
            }
            (Value::Object(x), Value::Object(y)) => {
                let (kx, ky): (Vec<_>, Vec<_>) = (x.keys().collect(), y.keys().collect());
                assert_eq!(kx, ky, "{at}: keys");
                for (k, p) in x {
                    same(p, &y[k], &format!("{at}.{k}"));
                }
            }
            _ => assert_eq!(a, b, "{at}"),
        }
    }
    fn item_json(it: &Item) -> Value {
        match it {
            Item::Row { k, v, s } => json!({ "t": "row", "k": k, "v": v, "s": s }),
            Item::Hr => json!({ "t": "hr" }),
            Item::Green(l) => json!({ "t": "green", "rows": l.iter().map(item_json).collect::<Vec<_>>() }),
        }
    }
    fn cell_json(c: &Cell) -> Value {
        match c {
            Cell::S(s) => json!(s),
            Cell::N(v) => json!(v),
        }
    }

    #[test]
    fn extras_cost_like_the_app() {
        let mut n = 0;
        for c in cases() {
            let Some(app) = c.get("cost").filter(|v| v.is_object()) else { continue };
            let name = c["name"].as_str().unwrap();
            let (p, st, tx) = setup(&c);
            let made = Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().ok().unwrap();
            let gc = made.gcode.unwrap();
            let time = crate::gcodesim::parse(&gc, &costwin::motion(&st, None).0).total_time;
            assert_eq!(time, app["timeS"].as_f64().unwrap(), "{name}: time");
            let parts = costwin::parts_m2(&costwin::front(&p));
            assert_eq!(parts, app["parts"].as_f64().unwrap(), "{name}: parts");
            let guess = costwin::guess(&p, &st, &tx);
            assert_eq!(guess, app["guess"].as_str().unwrap(), "{name}: guess");
            let init = costwin::window_init(st.get(costwin::KEY).as_deref(), &guess);
            same(&init.to_json(), &app["init"], &format!("{name}: init"));
            let mode = p.bed_mode(p.active).to_string();
            let (w, h, thick) = costwin::stock(&st, &mode, p.active, p.bed);
            same(&json!({ "w": w, "h": h, "thick": thick }), &app["stock"], &format!("{name}: stock"));
            for (i, run) in app["runs"].as_array().unwrap().iter().enumerate() {
                let at = format!("{name} run {i}");
                let v = &run["vals"];
                // the old app stopped reading at a decimal comma ("2,5" was 2), and so did the recorded results
                let s = |k: &str| v[k].as_str().unwrap_or("").split(',').next().unwrap_or("").to_string();
                let ids = ["co-mrate", "co-mprice", "co-waste", "co-setup", "co-piece", "co-lrate", "co-extra", "co-qty", "co-markup"];
                let f = Fields {
                    nums: ids.map(s),
                    sheet: s("co-area") == "sheet",
                    cur: s("co-cur"),
                    tq: [0, 1, 2].map(|j| s(&format!("co-tq{j}"))),
                    tm: [0, 1, 2].map(|j| s(&format!("co-tm{j}"))),
                    mat: s("co-mat"),
                    tiers_on: v["co-tiers"] == json!(true),
                    mat_name: String::new(),
                };
                let o = costwin::read(&f, &init.prices);
                same(&o.to_json(), &run["o"], &format!("{at}: o"));
                let area = if o.sheet { w * h / 1e6 } else { parts };
                assert_eq!(area, run["area"].as_f64().unwrap(), "{at}: area");
                let r = costwin::calc(time, area, &o);
                same(&r, &run["r"], &format!("{at}: r"));
                let out = costwin::result(&tx, &r, &o);
                same(&Value::Array(out.items.iter().map(item_json).collect()), &run["result"]["items"], &format!("{at}: items"));
                let rows: Vec<Value> = out.csv.iter().map(|r| Value::Array(r.iter().map(cell_json).collect())).collect();
                same(&Value::Array(rows), &run["result"]["csvRows"], &format!("{at}: csv rows"));
                assert_eq!(out.text, run["result"]["text"].as_str().unwrap(), "{at}: text");
                assert_eq!(costwin::csv_text(&tx, &out.csv), run["csv"].as_str().unwrap(), "{at}: csv");
                n += 1;
            }
        }
        assert_eq!(n, 8, "runs");
    }

    #[test]
    fn extras_export_like_the_app() {
        let mut n = 0;
        for c in cases() {
            let Some(app) = c.get("export").filter(|v| v.is_object()) else { continue };
            let name = c["name"].as_str().unwrap();
            let (p, st, tx) = setup(&c);
            let lib = Job { project: &p, settings: &st, tx: &tx, grbl: None }.libraries();
            let mode = p.bed_mode(p.active).to_string();
            let sel: Vec<usize> = c["sel"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap() as usize).collect()).unwrap_or_default();
            let all = exportwin::shapes_for(p.shapes(), &lib.bed, &sel, true);
            let items = exportwin::items(&all, &mode, &lib.layers, lib.layer, &[]);
            same(&Value::Array(items.clone()), &app["items"], &format!("{name}: items"));
            let picked = exportwin::shapes_for(p.shapes(), &lib.bed, &sel, false);
            let sel_items = exportwin::items(&picked, &mode, &lib.layers, lib.layer, &[]);
            if !sel.is_empty() {
                same(&Value::Array(sel_items.clone()), &app["selItems"], &format!("{name}: selection"));
            }
            for (key, file) in app["files"].as_object().unwrap() {
                let (which, f) = key.split_once('.').unwrap();
                let (list, raw) = if which == "sel" { (&picked, &sel_items) } else { (&all, &items) };
                let Some((text, skipped)) = exportwin::write(raw, f) else {
                    assert!(file["text"].is_null(), "{name} {key}: empty");
                    continue;
                };
                assert_eq!(text, file["text"].as_str().unwrap(), "{name} {key}: file");
                assert_eq!(skipped, 0);
                let fname = exportwin::format_name(f);
                let log: Vec<&str> = file["log"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
                assert_eq!(log[0], format!("dialog {} cnc-craft.{f}", tx.tv("exp.saveTitle", &[("fmt", fname.into())])), "{name} {key}: dialog");
                let path = format!("/out/cnc-craft.{f}");
                assert_eq!(log[1], tx.tv("exp.saved", &[("n", list.len().to_string()), ("p", path)]), "{name} {key}: log");
                n += 1;
            }
        }
        assert!(n >= 30, "{n} files");
    }

    #[test]
    fn extras_setup_sheet_like_the_app() {
        let mut n = 0;
        for c in cases() {
            let name = c["name"].as_str().unwrap();
            let app = &c["sheet"]["data"];
            assert!(app.is_object(), "{name}: no sheet in the app");
            let (p, st, tx) = setup(&c);
            let lines: Vec<String> = c["file"]["text"].as_str().map(|t| t.split('\n').map(String::from).collect()).unwrap_or_default();
            let label = c["file"]["label"].as_str().unwrap_or("");
            let loaded = (!lines.is_empty()).then(|| sheetwin::Loaded { lines: &lines, label });
            // 5. Januar 2026, 08:04:09 UTC (die feste Uhr des Skripts)
            let date = sheetwin::date_text(1767600249, &tx.lang);
            assert_eq!(date, app["date"].as_str().unwrap(), "{name}: date");
            // Hinweise beim Teilen: der Text kommt im Skript aus einem Platzhalter (issueText braucht dort das Fenster)
            let issue = |i: &Value, kind: &str| format!("issue {} {kind}", i["code"].as_str().unwrap_or(""));
            let mut data = sheetwin::sheet_data_with(&p, &st, &tx, loaded, &sheetwin::Machine::default(), &date, &issue).unwrap();
            data["date"] = app["date"].clone();
            same(&data, app, &format!("{name}: sheet"));
            n += 1;
        }
        // 7 einfache, 3 zweiseitig, 3 geteilt (Zusammenbau)
        assert_eq!(n, 13);
    }
}
