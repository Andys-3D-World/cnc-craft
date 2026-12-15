//! VERBINDUNGSSTEGE im Probestück (Extras → „Verbindungsstege“) – Ablauf wie open_strips_dialog, strip_options,
//! place_strips und cut_width in src-ui/edcmd.rs, Fenster wie strips_open in src-ui/cmdw.rs. Wo die Stege hinkommen,
//! rechnet src-tauri/src/joinstrips.rs (unverändert eingebunden); hier: Werte, Rollen der Formen, Schnittbreite, Platte,
//! und die Stege als Haltestege der Formen (tabMode „manual“). Nichts geht an die Maschine.
use crate::editcmd::Msg;
use crate::gcode::Libraries;
use crate::jsmath::js_num;
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme;
use eframe::egui::{self, RichText};
use serde_json::{json, Value};

/// gemerkte Werte je Maschinen-Art (strips_key)
pub fn key(mode: &str) -> String {
    format!("cnc_craft_strips_{mode}")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opts {
    pub width: f64,
    pub height: f64,
    pub count: f64,
}

/// strip_options: Breite, Höhe, Anzahl (gemerkt je Maschinen-Art, geklemmt)
pub fn options(st: &Settings, mode: &str) -> Opts {
    let wide = match mode {
        "laser" => 1.0,
        "plasma" => 4.0,
        _ => 5.0,
    };
    let s = st.json(&key(mode)).unwrap_or(Value::Null);
    let num = |k: &str, d: f64, lo: f64, hi: f64| s.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d).clamp(lo, hi);
    Opts { width: num("width", wide, 0.2, 50.0), height: num("height", 1.5, 0.1, 50.0), count: num("count", 2.0, 1.0, 12.0) }
}

/// Text, den das Fenster speichert (`{width, height, count}` wie JSON.stringify)
pub fn stored(o: &Opts) -> String {
    format!(r#"{{"width":{},"height":{},"count":{}}}"#, js_num(o.width), js_num(o.height), js_num(o.count))
}

fn s_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
fn truthy(v: Option<&Value>) -> bool {
    crate::shapes::truthy(v)
}
/// Eintrag der Liste zur Kennung der Form, sonst der gewählte, sonst der erste (toolForShape, cutForShape, layerForShape)
fn pick<'a>(list: &'a [Value], active: Option<usize>, s: &Value, k: &str) -> Option<&'a Value> {
    let own = s.get(k).filter(|v| truthy(Some(v))).and_then(|id| list.iter().find(|x| x.get("id") == Some(id)));
    own.or_else(|| active.and_then(|i| list.get(i))).or_else(|| list.first())
}

/// cut_width: Fräser-Ø bzw. Plasma-Fuge der außen/innen geschnittenen Formen (größter Wert); Laser 0
pub fn cut_width(list: &[&Value], mode: &str, lib: &Libraries) -> f64 {
    if mode == "laser" {
        return 0.0;
    }
    let one = |s: &Value| {
        let v = if mode == "plasma" { pick(&lib.cuts, lib.cut, s, "plasmaCutId").and_then(|c| c.get("kerf")) } else { pick(&lib.tools, lib.tool, s, "toolId").and_then(|t| t.get("diameter")) };
        v.and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(0.0)
    };
    let sided = |s: &Value| {
        let m = s.get("millingMode").filter(|v| truthy(Some(v))).map(crate::jobtext::js_string).unwrap_or_else(|| "outside".into());
        m == "outside" || m == "inside"
    };
    list.iter().filter(|s| sided(s)).map(|s| one(s)).fold(0.0, f64::max)
}

/// Platte (getStock): x, y, Breite, Höhe in mm; ohne gespeicherte Platte das Bett
pub fn sheet(st: &Settings, mode: &str, bed: usize, bed_mm: [f64; 2]) -> [f64; 4] {
    let k = format!("cnc_craft_stock_{mode}{}", if bed > 0 { format!("_bed{bed}") } else { String::new() });
    if let Some(raw) = st.get(&k) {
        let d = crate::stockgrid::plate_read(&raw, 20);
        let n = |k: &str| d.get(k).and_then(Value::as_f64);
        if let (Some(x), Some(y), Some(w), Some(h)) = (n("x"), n("y"), n("w"), n("h")) {
            return [x, y, w, h];
        }
    }
    [0.0, 0.0, bed_mm[0], bed_mm[1]]
}

/// Was place_strips wissen muss
pub struct Env<'a> {
    pub mode: &'a str,
    pub lib: &'a Libraries,
    pub sheet: [f64; 4],
}

/// place_strips: `all` = Formen des Bettes (Vorderseite), `lib_all` dieselben mit umgehängten Kennungen (für Werkzeug,
/// Ebene, Schnitt), `mine` = Stellen der Formen, die Stege bekommen. Setzt die Stege und gibt die Meldungen
pub fn place(all: &mut [Value], lib_all: &[Value], mine: &[usize], o: &Opts, env: &Env) -> Vec<Msg> {
    let mode = env.mode;
    let all_back: Vec<Value> = all.iter().map(|s| json!({ "side": s.get("side") })).collect();
    let roles: Vec<&str> = lib_all
        .iter()
        .enumerate()
        .map(|(i, s)| {
            // Rückseite (zweiseitig): in der App gar nicht in state.shapes
            if crate::project::is_back(&all_back[i]) || truthy(s.get("foldLine")) || (mode == "plasma" && s_of(s, "plasmaOp") == "skip") {
                return "none";
            }
            let me = mine.contains(&i);
            if mode == "laser" {
                // nur, was der Laser schneidet; was er graviert, zählt hier nicht
                let lines = pick(&env.lib.layers, env.lib.layer, s, "laserLayerId").and_then(|l| l.get("mode")).map(crate::jobtext::js_string).unwrap_or_else(|| "undefined".into()).contains("line");
                return if !lines {
                    "none"
                } else if me {
                    "auto"
                } else {
                    "other"
                };
            }
            let how = s.get("millingMode").filter(|v| truthy(Some(v))).map(crate::jobtext::js_string).unwrap_or_else(|| "outside".into());
            match how.as_str() {
                "outside" if me => "outer",
                "inside" if me => "hole",
                _ => "other",
            }
        })
        .collect();
    let list: Vec<&Value> = mine.iter().filter_map(|&i| lib_all.get(i)).collect();
    let cut = if mode == "laser" { 0.05 } else { cut_width(&list, mode, env.lib) };
    let job = json!({ "op": "strips", "shapes": all.iter().map(for_rust).collect::<Vec<_>>(), "roles": roles, "strip": o.width, "cut": cut, "count": o.count, "sheet": env.sheet });
    let r = crate::joinstrips::run(&job).unwrap_or(Value::Null);
    let tabs = r.get("tabs").and_then(Value::as_array).cloned().unwrap_or_default();
    for t in &tabs {
        let Some(s) = t.get("i").and_then(Value::as_f64).and_then(|i| all.get_mut(i as usize)) else { continue };
        s["tabMode"] = "manual".into();
        s["tabPts"] = t.get("pts").cloned().unwrap_or(Value::Null);
        s["tabLen"] = json!(o.width);
        let h = s.get("tabH").map(|v| crate::jobtext::js_number(Some(v))).unwrap_or(f64::NAN);
        if mode == "mill" || !(h > 0.0) {
            s["tabH"] = json!(o.height);
        }
    }
    let n = |k: &str| r.get(k).map(crate::jobtext::js_string).unwrap_or_else(|| "undefined".into());
    let mut out = vec![];
    if tabs.is_empty() {
        out.push(Msg::new("strips.none"));
    } else {
        let mut m = Msg::new("strips.done");
        m.vars = vec![("n", n("parts")), ("k", n("links")), ("f", n("toSheet"))];
        out.push(m);
    }
    let loose = r.get("loose").and_then(Value::as_array).map_or(0, |a| a.len());
    if loose > 0 && !tabs.is_empty() {
        let mut m = Msg::new("strips.loose");
        m.vars = vec![("n", loose.to_string())];
        out.push(m);
    }
    for (k, key) in [("island", "strips.island"), ("close", "strips.close")] {
        if truthy(r.get(k)) {
            let mut m = Msg::new(key);
            m.vars = vec![("n", n(k))];
            out.push(m);
        }
    }
    out
}

/// forRust: Bilder nur mit Kennung, Gruppe und Maßen
fn for_rust(s: &Value) -> Value {
    if s_of(s, "type") == "image" {
        let mut m = serde_json::Map::new();
        for k in ["id", "type", "groupId", "x", "y", "w", "h"] {
            if let Some(v) = s.get(k) {
                m.insert(k.into(), v.clone());
            }
        }
        return Value::Object(m);
    }
    s.clone()
}

/// Fenster (strips_open in cmdw.rs)
pub struct StripsWin {
    pub o: Opts,
    pub mode: String,
    /// Zahl der ausgewählten Formen (0 = alle)
    pub n: usize,
    texts: [String; 3],
}

impl StripsWin {
    pub fn new(o: Opts, mode: &str, n: usize) -> Self {
        StripsWin { o, mode: mode.into(), n, texts: [js_num(o.width), js_num(o.height), js_num(o.count)] }
    }

    /// Werte beim Klick auf „Stege setzen“: Felder wie num0 (parseFloat, sonst 0, nicht negativ); Höhe nur an der Fräse
    pub fn read(&self) -> Opts {
        let num0 = |s: &str| {
            let v = crate::rpanel::parse_float(s);
            0f64.max(if v.is_nan() { 0.0 } else { v })
        };
        let mill = self.mode == "mill";
        Opts { width: num0(&self.texts[0]), height: if mill { num0(&self.texts[1]) } else { self.o.height }, count: num0(&self.texts[2]) }
    }

    /// Some(Werte) = „Stege setzen“; Ende: (offen, Werte)
    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> (bool, Option<Opts>) {
        let (mut open, mut close, mut run) = (true, false, None);
        crate::theme::window(tx.t("strips.title")).id(egui::Id::unique("strips")).open(&mut open).collapsible(false).resizable(false).default_width(360.0).show(ctx, |ui| {
            let scope = if self.n > 0 { tx.tv("strips.scopeSel", &[("n", self.n.to_string())]) } else { tx.t("strips.scopeAll") };
            ui.label(RichText::new(scope).color(theme::MUTED));
            egui::Grid::new("strips-grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label(tx.t("strips.width")).on_hover_text(tx.t("strips.widthTip"));
                let r = ui.add(egui::TextEdit::singleline(&mut self.texts[0]).desired_width(90.0));
                crate::calcnum::leave(&mut self.texts[0], &r);
                ui.end_row();
                if self.mode == "mill" {
                    ui.label(tx.t("strips.height")).on_hover_text(tx.t("strips.heightTip"));
                    let r = ui.add(egui::TextEdit::singleline(&mut self.texts[1]).desired_width(90.0));
                crate::calcnum::leave(&mut self.texts[1], &r);
                    ui.end_row();
                }
                ui.label(tx.t("strips.count"));
                let r = ui.add(egui::TextEdit::singleline(&mut self.texts[2]).desired_width(90.0));
                crate::calcnum::leave(&mut self.texts[2], &r);
                ui.end_row();
            });
            ui.add(egui::Label::new(RichText::new(tx.t("strips.hint")).color(theme::MUTED).small()).wrap());
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(tx.t("dlg.cancel")).clicked() {
                    close = true;
                }
                if ui.button(format!("✓ {}", tx.t("strips.run"))).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    run = Some(self.read());
                }
            });
        });
        if close || run.is_some() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        (open, run)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;

    fn cases() -> Vec<Value> {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/strips-twins.json")).expect("strips-twins.json – node native/tests/strips-fixtures.ts");
        serde_json::from_str(&text).unwrap()
    }

    /// ZWILLING: dieselben Werte, Stege und Meldungen wie die App (place_strips in src-ui/edcmd.rs), Zeichen für Zeichen
    #[test]
    fn twin_strips_like_the_app() {
        let all = cases();
        assert!(all.len() >= 8);
        for c in &all {
            let name = c["name"].as_str().unwrap();
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let st = Settings::from_map(c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect());
            let mut project = Project::parse(&c["project"].to_string()).ok().unwrap();
            let mode = project.bed_mode(project.active).to_string();
            let o0 = options(&st, &mode);
            assert_eq!(crate::gcode::js_roundtrip(json!([o0.width, o0.height, o0.count])), c["opts"], "{name}: opts");
            let mut w = StripsWin::new(o0, &mode, 0);
            for (i, k) in ["width", "height", "count"].iter().enumerate() {
                if let Some(v) = c["typed"].get(*k).and_then(Value::as_str) {
                    w.texts[i] = v.to_string();
                }
            }
            let o = w.read();
            assert_eq!(stored(&o), c["stored"].as_str().unwrap(), "{name}: stored");
            let st2 = Settings::from_map([(key(&mode), stored(&o))].into_iter().collect());
            let o = options(&st2, &mode);
            let sel: Vec<String> = c["sel"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            let lib = crate::gcode::Job { project: &project, settings: &st, tx: &tx, grbl: None }.libraries();
            let mine: Vec<usize> = (0..project.shapes().len()).filter(|&i| sel.is_empty() || sel.iter().any(|id| Some(id.as_str()) == project.shapes()[i]["id"].as_str())).collect();
            let env = Env { mode: &mode, lib: &lib, sheet: sheet(&st, &mode, project.active, project.bed) };
            let msgs = place(project.shapes_mut(), &lib.bed, &mine, &o, &env);
            let log: Vec<String> = msgs.iter().map(|m| tx.tv(&m.key, &m.vars)).collect();
            assert_eq!(serde_json::to_value(&log).unwrap(), c["log"], "{name}: log");
            let tabs: Vec<Value> = project
                .shapes()
                .iter()
                .map(|s| {
                    let mut m = serde_json::Map::new();
                    for k in ["id", "tabMode", "tabPts", "tabLen", "tabH"] {
                        if let Some(v) = s.get(k) {
                            m.insert(k.into(), v.clone());
                        }
                    }
                    Value::Object(m)
                })
                .collect();
            assert_eq!(crate::gcode::js_roundtrip(Value::Array(tabs)), c["tabs"], "{name}: tabs");
        }
    }
}
