//! ZEICHNUNG PRÜFEN – was die Rechnung (drawcheck.rs) aus Formen, Werkzeugen und Ebenen braucht, und die Liste im Fenster
//! „Auftrag prüfen“ (checkwin.rs). Ein Klick auf eine Stelle zeigt sie in der Zeichnung. Es wird nichts geändert, und die
//! Funde halten den Start nicht auf: Entscheiden soll der Mensch davor.
use crate::drawcheck::{self as dc, Find, Mode, Ring, Role};
use crate::gcode::Libraries;
use crate::jsmath::js_num;
use crate::project::MM_TO_PX;
use crate::texts::Texts;
use crate::theme::{self, MUTED, SUCCESS, TEXT, WARNING, W};
use crate::{shapes, App};
use eframe::egui::{self, RichText};
use serde_json::Value;

/// höchstens so viele Stellen je Punkt
const MOST: usize = 8;
/// Dateien, aus denen Maße kommen (Bilder und Generatoren nicht)
const FILES: [&str; 11] = ["svg", "dxf", "eps", "ps", "ai", "pdf", "plt", "hpgl", "hgl", "lbrn", "lbrn2"];

/// Ergebnis: Funde mit den Kennungen ihrer Formen; `None` = zu viele Punkte
pub struct Look {
    pub list: Option<Vec<(Find, Vec<Value>)>>,
}

/// Was die Prüfung liest; geht in einen anderen Faden
pub struct Ask {
    mode: Mode,
    lib: Libraries,
    plate: Option<f64>,
    /// das Fräs-Bett zeigt gerade den Laser-Schritt
    step2: bool,
}

fn text<'a>(s: &'a Value, k: &str) -> &'a str {
    s[k].as_str().unwrap_or("")
}
fn pick<'a>(list: &'a [Value], id: &str, active: Option<usize>) -> Option<&'a Value> {
    list.iter().find(|t| !id.is_empty() && t["id"] == id).or_else(|| active.and_then(|i| list.get(i))).or(list.first())
}
fn some(v: &Value) -> Option<f64> {
    v.as_f64().filter(|v| v.is_finite() && *v > 0.0)
}

/// So viel Energie je Strecke bringt eine Laser-Ebene: damit trennt sich Schneiden von Gravieren
pub fn force(l: &Value) -> f64 {
    l["power"].as_f64().unwrap_or(0.0) * l["passes"].as_f64().unwrap_or(1.0).max(1.0) / l["speed"].as_f64().unwrap_or(1000.0).max(1.0)
}

fn rings(a: &Ask) -> Vec<Ring> {
    let on = |s: &Value, k: &str| shapes::truthy(s.get(k));
    let used = |s: &Value| text(s, "type") != "image" && !on(s, "keepOut") && !crate::drawlayers::hidden(s) && !crate::drawlayers::off(s) && !crate::laserstep::not_here(a.step2, if a.mode == Mode::Laser { "laser" } else { "mill" }, s) && a.lib.lasered(s);
    let layer = |s: &Value| pick(&a.lib.layers, text(s, "laserLayerId"), a.lib.layer);
    let lines = |l: &Value| matches!(text(l, "mode"), "line" | "fill+line");
    let most = a.lib.bed.iter().filter(|s| used(s)).filter_map(layer).filter(|l| lines(l)).map(force).fold(0.0, f64::max);
    let mut out = vec![];
    for (k, s) in a.lib.bed.iter().enumerate().filter(|(_, s)| used(s)) {
        let (role, tool, thick, work) = match a.mode {
            Mode::Mill => {
                let how = Some(text(s, "millingMode")).filter(|m| !m.is_empty()).unwrap_or("outside");
                let t = pick(&a.lib.tools, text(s, "toolId"), a.lib.tool);
                let through = a.plate.is_none_or(|t| s["millingDepth"].as_f64().unwrap_or(0.0).abs() > t * 0.9);
                let role = match how {
                    "outside" if through => Role::Outer,
                    "inside" if through => Role::Inner,
                    _ => Role::Mark,
                };
                (role, t.and_then(|t| some(&t["diameter"])).unwrap_or(0.0), a.plate, format!("{how} {} {}", text(s, "toolId"), s["millingDepth"]))
            }
            Mode::Laser => {
                let Some(l) = layer(s) else { continue };
                // graviert wird mit viel weniger Energie als geschnitten
                let cut = lines(l) && !on(s, "foldLine") && force(l) * 4.0 >= most;
                (if cut { Role::Cut } else { Role::Mark }, 0.0, some(&l["thickness"]).or(a.plate), text(l, "id").to_string())
            }
            Mode::Plasma => {
                let c = pick(&a.lib.cuts, text(s, "plasmaCutId"), a.lib.cut);
                (Role::Cut, 0.0, c.and_then(|c| some(&c["thickness"])).or(a.plate), c.map(|c| text(c, "id").to_string()).unwrap_or_default())
            }
        };
        // fertig gerechnete Bahnen von „Platine fräsen“ sind keine Umrisse: offene Enden und kurze Stücke gehören dazu
        // (auf dem Laser-Bett liegen nur Lötstopp und Beschriftung)
        if (matches!(role, Role::Mark) || a.mode == Mode::Laser) && text(s, "groupId").starts_with("pcb-") {
            continue;
        }
        for p in shapes::shape_to_paths(s) {
            let pts: Vec<[f64; 2]> = p.pts.iter().map(|q| [q.x / MM_TO_PX, q.y / MM_TO_PX]).collect();
            if pts.len() > 1 && pts.iter().flatten().all(|v| v.is_finite()) {
                out.push(Ring { shape: k, pts, closed: p.closed, role, tool, thick, work: work.clone() });
            }
        }
    }
    out
}

/// Formen je eingelesener Datei
fn imports(bed: &[Value]) -> Vec<dc::Import> {
    let mut by: Vec<(&str, Vec<usize>)> = vec![];
    for (k, s) in bed.iter().enumerate() {
        let name = text(s, "source");
        if FILES.contains(&crate::import::ext_of(name).as_str()) && name.contains('.') {
            match by.iter_mut().find(|b| b.0 == name) {
                Some(b) => b.1.push(k),
                None => by.push((name, vec![k])),
            }
        }
    }
    let size = |l: &[usize]| shapes::bounds_of(l.iter().map(|k| &bed[*k])).map(|b| ((b.max_x - b.min_x) / MM_TO_PX, (b.max_y - b.min_y) / MM_TO_PX));
    by.into_iter().filter_map(|(_, l)| size(&l).map(|(w, h)| dc::Import { shapes: l, w, h })).collect()
}

pub fn run(a: &Ask) -> Look {
    let i = dc::Input { mode: a.mode, rings: rings(a), imports: imports(&a.lib.bed) };
    let ids = |f: &Find| f.shapes.iter().map(|k| a.lib.bed[*k]["id"].clone()).collect();
    Look { list: dc::run(&i).map(|l| l.into_iter().map(|f| (ids(&f), f)).map(|(i, f)| (f, i)).collect()) }
}

fn mm(v: f64) -> String {
    js_num((v * 100.0).round() / 100.0 + 0.0)
}
fn line(f: &Find, tx: &Texts) -> String {
    let p = [("is", mm(f.is)), ("want", mm(f.want)), ("p", js_num((f.scale * 100.0).round() / 100.0)), ("x", mm(f.at[0])), ("y", mm(f.at[1]))];
    tx.tv(&format!("dc.{}.line", f.id), &p)
}

/// Zusammenfassung für die Konsole, wenn der Auftrag zur Maschine geht
pub fn note(l: &Look, tx: &Texts) -> Option<String> {
    let l = l.list.as_ref().filter(|l| !l.is_empty())?;
    let mut names: Vec<String> = vec![];
    for id in dc::IDS {
        let n = l.iter().filter(|f| f.0.id == id).count();
        if n > 0 {
            names.push(format!("{} ({n})", tx.t(&format!("dc.{id}.title"))));
        }
    }
    Some(tx.tv("dc.note", &[("what", names.join(", "))]))
}

/// Liste im Fenster; Antwort: angeklickte Stelle
pub fn rows(ui: &mut egui::Ui, l: &Look, tx: &Texts) -> Option<usize> {
    let mut hit = None;
    ui.label(RichText::new(tx.t("dc.title")).font(theme::font(12.0, W::Semi)).color(TEXT));
    let Some(list) = &l.list else {
        ui.label(RichText::new(tx.t("dc.tooBig")).color(MUTED));
        return None;
    };
    if list.is_empty() {
        ui.horizontal(|ui| {
            ui.label(RichText::new("✓").color(SUCCESS));
            ui.label(RichText::new(tx.t("dc.none")).font(theme::font(10.6, W::Regular)).color(TEXT));
        });
    }
    for id in dc::IDS {
        let part: Vec<(usize, &Find)> = list.iter().enumerate().filter(|f| f.1 .0.id == id).map(|(k, f)| (k, &f.0)).collect();
        if part.is_empty() {
            continue;
        }
        let key = ui.make_persistent_id(("drawcheck", id));
        let head = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), key, true).show_header(ui, |ui| {
            ui.label(RichText::new("⚠").color(WARNING));
            ui.label(RichText::new(format!("{} ({})", tx.t(&format!("dc.{id}.title")), part.len())).font(theme::font(11.5, W::Semi)).color(TEXT));
        });
        head.body(|ui| {
            for (k, f) in part.iter().take(MOST) {
                ui.horizontal_wrapped(|ui| {
                    if ui.link(tx.t("dc.show")).on_hover_text(tx.t("dc.showTip")).clicked() {
                        hit = Some(*k);
                    }
                    ui.label(RichText::new(line(f, tx)).font(theme::font(10.6, W::Regular)).color(TEXT));
                });
            }
            if part.len() > MOST {
                ui.label(RichText::new(tx.tv("jc.more", &[("n", (part.len() - MOST).to_string())])).color(MUTED));
            }
            ui.add(egui::Label::new(RichText::new(tx.t(&format!("dc.{id}.fix"))).font(theme::font(10.2, W::Regular)).color(MUTED)).wrap());
            ui.add_space(4.0);
        });
    }
    hit
}

impl App {
    /// Formen auswählen und die Stelle groß zeigen
    pub(crate) fn draw_show(&mut self, f: &Find, ids: &[Value]) {
        self.st.page = crate::shell::Page::Design;
        crate::editcmd::select_ids(self.project.shapes(), &mut self.ed.sel, ids);
        if f.id != "size" {
            self.view.look_at(f.at, 40f64.max(f.want * 12.0));
        }
        self.refresh(false);
    }
}

impl crate::bgjob::Snap {
    pub(crate) fn draw_ask(&self, plate: Option<f64>) -> Option<Ask> {
        let mode = match self.project.bed_mode(self.project.active) {
            "mill" => Mode::Mill,
            "laser" => Mode::Laser,
            "plasma" => Mode::Plasma,
            _ => return None,
        };
        let lib = crate::gcode::Job { grbl: None, ..self.job() }.libraries();
        Some(Ask { mode, lib, plate, step2: self.project.laser_step() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rect(id: &str, x: f64, w: f64, more: Value) -> Value {
        let mut s = json!({ "id": id, "type": "rect", "x": x * 2.0, "y": 20, "w": w * 2.0, "h": w * 2.0 });
        s.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        s
    }
    fn lib(bed: Vec<Value>) -> Libraries {
        let layers = vec![json!({ "id": "L1", "mode": "line", "power": 100, "speed": 300, "passes": 1 }), json!({ "id": "L3", "mode": "line", "power": 30, "speed": 1500, "passes": 1 }), json!({ "id": "L2", "mode": "fill", "power": 50, "speed": 3000 })];
        Libraries { tools: vec![json!({ "id": "a", "diameter": 3 }), json!({ "id": "b", "diameter": 6 })], tool: Some(0), layers, layer: Some(0), layers_off: vec![], cuts: vec![json!({ "id": "P1", "thickness": 4 })], cut: Some(0), bed, laser: Value::Null, plasma: Value::Null, tool_order: Default::default() }
    }
    fn ids(mode: Mode, plate: Option<f64>, bed: Vec<Value>) -> Vec<(&'static str, Vec<Value>)> {
        run(&Ask { mode, lib: lib(bed), plate, step2: false }).list.unwrap().into_iter().map(|f| (f.0.id, f.1)).collect()
    }

    #[test]
    fn tools_layers_and_depth_decide() {
        // Fräser 6 mm neben Fräser 3 mm: 4 mm Abstand sind zu wenig; nur geritzt ist es egal
        let two = |z: f64| vec![rect("p", 10.0, 40.0, json!({ "toolId": "b", "millingDepth": z })), rect("q", 54.0, 40.0, json!({ "millingDepth": z }))];
        assert_eq!(ids(Mode::Mill, Some(10.0), two(-10.2)), [("near", vec![json!("p"), json!("q")])]);
        assert_eq!(ids(Mode::Mill, Some(10.0), two(-2.0)), []);
        // Laser: dünner Steg nur zwischen Schnitten, nicht bei der Gravur (viel weniger Energie)
        let web = |l: &str| vec![rect("p", 10.0, 40.0, json!({ "laserLayerId": "L1" })), rect("h", 10.5, 20.0, json!({ "laserLayerId": l, "y": 40 }))];
        assert_eq!(ids(Mode::Laser, None, web("L1")), [("web", vec![json!("p"), json!("h")])]);
        assert_eq!(ids(Mode::Laser, None, web("L3")), []);
        assert_eq!(ids(Mode::Laser, None, web("L2")), []);
        // Plasma: 4 mm Blech, Loch 5 mm
        assert_eq!(ids(Mode::Plasma, None, vec![rect("p", 10.0, 40.0, json!({})), rect("h", 20.0, 5.0, json!({ "y": 40 }))]), [("hole", vec![json!("h")])]);
        // Sperrzone und ausgeschaltete Formen zählen nicht
        assert_eq!(ids(Mode::Laser, None, vec![rect("p", 10.0, 40.0, json!({})), rect("k", 10.0, 40.0, json!({ "keepOut": true }))]), []);
    }

    #[test]
    fn only_drawings_are_checked_for_their_scale() {
        let s = |file: &str| vec![rect("p", 10.0, 100.0 * 4.0 / 3.0, json!({ "source": file }))];
        assert_eq!(ids(Mode::Laser, None, s("box.svg")), [("size", vec![json!("p")])]);
        assert_eq!(ids(Mode::Laser, None, s("photo.png")), []);
        assert_eq!(ids(Mode::Laser, None, s("svg")), []);
    }

    #[test]
    fn every_find_has_texts() {
        let mut keys: Vec<String> = dc::IDS.iter().flat_map(|i| ["title", "line", "fix"].map(|k| format!("dc.{i}.{k}"))).collect();
        keys.extend(["title", "none", "tooBig", "show", "showTip", "note", "sum"].map(|k| format!("dc.{k}")));
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
        let f = |id| (Find { id, shapes: vec![0], at: [10.0, 20.0], is: 0.6, want: 1.0, scale: 75.0 }, vec![json!("p")]);
        let l = Look { list: Some(dc::IDS.iter().map(|i| f(*i)).collect()) };
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        for (lang, _) in crate::texts::LANGS {
            let tx = Texts::new(lang);
            assert!(dc::IDS.iter().all(|i| !line(&f(*i).0, &tx).contains(['{', '}'])), "{lang}");
            assert!(note(&l, &tx).is_some_and(|n| n.contains("(1)")));
            ctx.run_ui(Default::default(), |ui| assert_eq!(rows(ui, &l, &tx), None)).textures_delta.clear();
        }
    }
}
