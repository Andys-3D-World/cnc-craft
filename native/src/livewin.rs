//! WERTE AUS DEM AUFTRAG ÜBERNEHMEN: Wer während eines Auftrags Vorschub oder Leistung verstellt hat, wird danach gefragt, ob
//! die Werte in die Laser-Ebene, zum Fräser oder in den Plasma-Schnitt sollen. Rechnung: core/src/livevals.rs.
//! Gefragt wird nur nach einem fertigen Auftrag aus der Zeichnung. Gestartet oder gefahren wird hier nie etwas; danach
//! stehen nur die Regler wieder auf 100 %, sonst gälten die Prozente beim nächsten Mal doppelt.
use crate::libdata::{self, Kind as Lib, Libs};
use crate::livevals::{self as lv, Kind, Part, Want, Watch};
use crate::natstore::Store;
use crate::run::Loaded;
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{MUTED, TEXT};
use crate::App;
use eframe::egui::{self, RichText};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::time::Instant;

/// "off" = nicht fragen
pub const KEY: &str = "cnc_craft_ask_live";

struct Run {
    /// Auftrag und Zähler der Starts: ein zweiter Lauf desselben Auftrags fängt neu an
    key: (u64, u64),
    finished: u64,
    watch: Watch,
    /// Name des Auftrags
    name: String,
}

struct Ask {
    /// Platz der Maschine (slots.rs)
    slot: usize,
    name: String,
    list: Vec<(Want, bool)>,
}

pub struct Live {
    t0: Instant,
    runs: BTreeMap<usize, Run>,
    ask: Option<Ask>,
}
impl Default for Live {
    fn default() -> Self {
        Live { t0: Instant::now(), runs: BTreeMap::new(), ask: None }
    }
}

fn lib_of(k: Kind) -> Lib {
    match k {
        Kind::Layer => Lib::Laser,
        Kind::Tool => Lib::Tools,
        Kind::Cut => Lib::Plasma,
    }
}

/// Überschriften, wie sie der G-Code aus der Zeichnung trägt (laserjob.rs, plasmajob.rs), für jede mögliche Nummer
fn heads(tx: &Texts, kind: Kind, items: &[Value]) -> Vec<(String, usize)> {
    let s = |v: &Value, k: &str| v.get(k).map(crate::jobtext::js_string).unwrap_or_else(|| "undefined".into());
    let tpl = tx.gc_raw(if kind == Kind::Layer { "lgc.layer" } else { "pgc.cut" });
    let mut out = vec![];
    for (i, v) in items.iter().enumerate() {
        for n in 1..=items.len() {
            let mut p = vec![("i", n.to_string()), ("name", s(v, "name")), ("f", s(v, "speed"))];
            if kind == Kind::Layer {
                p.extend([("mode", tx.gc(&format!("laser.mode.{}", libdata::text(v, "mode")))), ("p", s(v, "power")), ("x", s(v, "passes"))]);
            } else {
                p.push(("k", s(v, "kerf")));
            }
            // so kürzt auch die Liste der Sprungmarken (jobresume.rs)
            let head = format!("({})", crate::jobtext::ascii(&crate::jobtext::fill(&tpl, &p)));
            out.extend(crate::setupsheet::mark(&head).map(|m| (m.chars().take(80).collect(), i)));
        }
    }
    out
}

/// Abschnitte eines Auftrags aus der Zeichnung
fn parts(j: &Loaded, libs: &crate::gcode::Libraries, tx: &Texts) -> Vec<Part> {
    let (kind, items) = match j.mode.as_str() {
        "laser" => (Kind::Layer, &libs.layers),
        "plasma" => (Kind::Cut, &libs.cuts),
        "mill" => {
            let t = crate::upkeepwin::tools_of(&j.tools, &libs.tools);
            let end = |i: usize| t.get(i + 1).map_or(j.lines.len(), |n| n.from).min(j.lines.len());
            return t
                .iter()
                .enumerate()
                .map(|(i, u)| {
                    let item = libs.tools.iter().find(|x| libdata::id_of(x) == u.key).cloned().unwrap_or(Value::Null);
                    // Formen mit eigenen Schnittwerten: Der Wert des Fräsers steht dann nicht im Programm
                    let ok = lv::has_feed(&j.lines[u.from.min(end(i))..end(i)], libdata::num(&item, "feedrate"));
                    Part { from: u.from, kind: Kind::Tool, id: if ok { u.key.clone() } else { String::new() }, item }
                })
                .collect();
        }
        _ => return vec![],
    };
    lv::by_heads(&j.marks, &heads(tx, kind, items), kind, items)
}

/// eine Zeile: „Vorschub 1000 → 800 mm/min“
fn change_text(tx: &Texts, kind: Kind, (key, old, new): (&str, f64, f64)) -> String {
    let unit = match (kind, key) {
        (Kind::Layer, "power" | "fillPower") => "%".to_string(),
        (_, "rpm") => tx.t("lv.rpmUnit"),
        _ => "mm/min".to_string(),
    };
    let n = crate::jsmath::js_num;
    format!("{}: {} → {} {unit}", tx.t(&format!("lv.f.{key}")), n(old), n(new))
}

impl App {
    /// jedes Bild (machine_tick), nach dem Mitzählen der Laufzeiten
    pub(crate) fn live_tick(&mut self) {
        let mut runs = std::mem::take(&mut self.live.runs);
        let now = self.live.t0.elapsed().as_secs_f64();
        let mut ask = None;
        let own = (self.slots.n, &self.link, &self.runner);
        for (n, link, r) in std::iter::once(own).chain(self.slots.bg.iter().map(|m| m.watch()).map(|w| (w.0, w.1, w.2))) {
            let job = r.job.as_ref().filter(|j| r.started == Some(j.id) && !j.print.is_empty());
            let live = link.job.as_ref().filter(|l| !l.found && !l.card && !link.checking);
            if let (Some(j), Some(l)) = (job, live) {
                let key = (j.id, r.runs);
                if runs.get(&n).is_none_or(|x| x.key != key) {
                    let st = Settings::load();
                    let libs = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.libraries();
                    runs.insert(n, Run { key, finished: link.finished, watch: Watch::new(parts(j, &libs, &self.tx)), name: j.name.clone() });
                }
                let moving = !l.paused && link.state.starts_with("Run");
                if let Some(x) = runs.get_mut(&n) {
                    x.watch.look(now, r.numbers(link).map_or(0, |v| v.0), moving, [link.ov[0], link.ov[2]]);
                }
            } else if let Some(x) = runs.remove(&n) {
                // nur, wenn er ganz durchgelaufen ist
                let list: Vec<(Want, bool)> = if link.finished > x.finished { x.watch.wants().into_iter().map(|w| (w, true)).collect() } else { vec![] };
                if !list.is_empty() {
                    ask = Some(Ask { slot: n, name: x.name, list });
                }
            }
        }
        runs.retain(|n, _| *n == self.slots.n || self.slots.bg.iter().any(|b| b.n == *n));
        self.live.runs = runs;
        if ask.is_some() && Settings::load().get(KEY).as_deref() != Some("off") {
            self.live.ask = ask;
        } else if self.live.ask.is_some() && self.link.has_job() {
            // schon der nächste Auftrag: das Fenster soll nicht im Weg stehen
            self.live.ask = None;
        }
    }

    /// Bild (lookscene.rs): so sieht die Frage nach einem Auftrag aus, mit den ersten Einträgen der Bibliothek
    pub(crate) fn live_look(&mut self) {
        let l = Libs::load(&Settings::load(), &self.tx);
        let want = |kind, item: Option<&Value>, pct, share| item.map(|v| (Want { kind, id: libdata::id_of(v).to_string(), item: v.clone(), pct, share }, true));
        let list = [want(Kind::Layer, l.laser.items.first(), [80.0, 100.0], 0.9), want(Kind::Tool, l.tools.items.first(), [120.0, 90.0], 0.65)];
        self.live.ask = Some(Ask { slot: self.slots.n, name: "Beispiel.nc".into(), list: list.into_iter().flatten().collect() });
    }

    pub(crate) fn live_window(&mut self, ctx: &egui::Context) {
        let Some(mut a) = self.live.ask.take() else { return };
        let tx = &self.tx;
        let (mut open, mut no, mut yes) = (true, false, false);
        crate::theme::window(tx.t("lv.title")).id(egui::Id::unique("live-values")).open(&mut open).collapsible(false).resizable(false).default_width(440.0).show(ctx, |ui| {
            ui.add(egui::Label::new(RichText::new(tx.tv("lv.intro", &[("name", crate::simtab::clean_line(&a.name))])).color(TEXT)).wrap());
            ui.add_space(8.0);
            for (w, on) in &mut a.list {
                crate::controls::check(ui, on, RichText::new(libdata::text(&w.item, "name")).strong());
                ui.indent(("lv", &w.id), |ui| {
                    for c in lv::changes(w) {
                        ui.label(change_text(tx, w.kind, c));
                    }
                    let mut s = tx.tv("lv.share", &[("p", crate::jsmath::to_fixed((w.share * 100.0).clamp(1.0, 100.0), 0))]);
                    if w.kind == Kind::Tool {
                        s = format!("{s} {}", tx.t("lv.toolNote"));
                    }
                    ui.add(egui::Label::new(RichText::new(s).color(MUTED).size(10.5)).wrap());
                });
                ui.add_space(4.0);
            }
            ui.add(egui::Label::new(RichText::new(tx.t("lv.after")).color(MUTED).size(10.5)).wrap());
            let any = a.list.iter().any(|x| x.1);
            (no, yes) = crate::pagelook::footer(ui, &tx.t("lv.no"), &format!("✓ {}", tx.t("lv.take")), any, |_| {});
        });
        if yes {
            self.live_take(a);
        } else if open && !no && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.live.ask = Some(a);
        }
    }

    fn live_take(&mut self, a: Ask) {
        let mut libs = Libs::load(&Settings::load(), &self.tx);
        let mut own = Store::load();
        let (mut done, mut old) = (vec![], vec![]);
        for (w, _) in a.list.iter().filter(|x| x.1) {
            let k = lib_of(w.kind);
            let name = libdata::text(&w.item, "name").to_string();
            if !libs.lib(k).get(&w.id).is_some_and(|now| lv::same(w, now)) {
                old.push(name);
                continue;
            }
            let patch: Map<String, Value> = lv::changes(w).into_iter().map(|(f, _, v)| (f.to_string(), json!(v))).collect();
            libs.update(k, &w.id, &Value::Object(patch));
            libs.store(k, &mut own);
            done.push(name);
        }
        if !old.is_empty() {
            self.log(self.tx.tv("lv.changed", &[("list", old.join(", "))]));
        }
        if done.is_empty() {
            return;
        }
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
            return;
        }
        crate::rpanel::reload();
        self.lib.forget_cache();
        self.log(self.tx.tv("lv.done", &[("list", done.join(", "))]));
        // der geladene Auftrag trägt noch die alten Werte: vor dem nächsten Start neu berechnen lassen
        let here = a.slot == self.slots.n;
        if let Some(j) = self.runner.job.as_mut().filter(|j| !j.print.is_empty()) {
            j.print = "library".into();
        }
        if here && self.link.connected() && !self.link.has_job() {
            for (kind, i) in [("feed", 0), ("spindle", 2)] {
                if self.link.ov[i] != 100.0 {
                    self.ov_set(kind, 100.0);
                }
            }
        } else {
            self.log(self.tx.t("lv.byHand"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;

    const ROUND: &str = r#"{"id":"a","type":"circle","x":80,"y":80,"w":60,"h":60,"millingMode":"on-line","millingDepth":-1"#;

    /// Auftrag aus der Zeichnung bauen und laden, wie „Zur Maschine“
    fn load(app: &mut App, mode: &str, more: &str) -> String {
        app.project = Project::parse(&format!(r#"{{"format":"cnc-craft-project","version":1,"machineMode":"{mode}","shapes":[{ROUND}{more}}}]}}"#)).ok().unwrap();
        let st = Settings::load();
        let made = crate::gcode::Job { project: &app.project, settings: &st, tx: &app.tx, grbl: None }.make().unwrap();
        let text = made.gcode.unwrap_or_else(|| panic!("{mode} {more}: {} {:?}", made.none, made.warnings));
        let inp = crate::run::LoadIn { text: &text, name: "x", mode, print: "p".into(), s_max: 1000.0, spin: Default::default(), rotary: false, step: 0 };
        assert!(app.runner.load(&mut app.link, inp, &app.tx).1.is_some());
        text
    }
    fn parts_now(app: &App) -> Vec<Part> {
        let st = Settings::load();
        let libs = crate::gcode::Job { project: &app.project, settings: &st, tx: &app.tx, grbl: None }.libraries();
        parts(app.runner.job.as_ref().unwrap(), &libs, &app.tx)
    }

    #[test]
    fn every_kind_of_job_finds_its_entry() {
        let mut t = crate::slots::tests::app();
        for l in ["de", "en", "pl"] {
            t.app.tx = Texts::new(l);
            for (mode, kind) in [("laser", Kind::Layer), ("plasma", Kind::Cut), ("mill", Kind::Tool)] {
                load(&mut t.app, mode, "");
                let p = parts_now(&t.app);
                assert_eq!(p.len(), 1, "{l} {mode} {:?}", t.app.runner.job.as_ref().unwrap().marks);
                assert!(p[0].kind == kind && !p[0].id.is_empty() && p[0].item["name"].is_string(), "{l} {mode} {:?}", p[0]);
            }
        }
        // eigene Werte an der Form: Die Ebene ist nicht gemeint
        load(&mut t.app, "laser", r#","laserOverride":{"power":10,"speed":1000}"#);
        assert!(parts_now(&t.app).iter().all(|p| p.id.is_empty()));
    }

    /// der ganze Weg am Schein-Board: langsamer stellen, fertig, übernehmen
    #[test]
    fn a_changed_speed_goes_into_the_layer() {
        let mut t = crate::slots::tests::app();
        let _board = t.connect("live-a");
        load(&mut t.app, "laser", "");
        let j = t.app.runner.job.as_ref().unwrap();
        let (id, send) = (j.id, j.send.to_vec());
        t.app.runner.started = Some(id);
        t.app.link.start_job(send).unwrap();
        t.until("runs", |a| a.link.job.is_some() && a.link.state == "Run" && !a.live.runs.is_empty());
        let w = t.app.live.runs.get_mut(&t.app.slots.n).unwrap();
        // das Schein-Board fährt schnell: die Zeit selbst vorgeben
        (0..20).for_each(|i| w.watch.look(1e6 + i as f64, 9999, true, [80.0, 100.0]));
        t.app.ov_set("feed", 80.0);
        t.until("asked", |a| a.live.ask.is_some());
        let layer = |_: &App| {
            let l = Libs::load(&Settings::load(), &Texts::new("en"));
            l.laser.items.iter().map(|x| (libdata::id_of(x).to_string(), libdata::num(x, "speed"))).collect::<Vec<_>>()
        };
        let before = layer(&t.app);
        let a = t.app.live.ask.take().unwrap();
        let (want, old) = (a.list[0].0.id.clone(), libdata::num(&a.list[0].0.item, "speed"));
        assert_eq!(lv::changes(&a.list[0].0).len(), 1);
        t.app.live_take(a);
        let after = layer(&t.app);
        for (b, n) in before.iter().zip(&after) {
            assert_eq!(n.1, if b.0 == want { old * 0.8 } else { b.1 });
        }
        // Regler wieder auf 100 %, und der geladene Auftrag gilt als veraltet
        t.until("back to 100", |a| a.link.ov[0] == 100.0);
        assert!(t.app.runner.job.as_ref().unwrap().stale("p"));
        assert!(!t.app.link.has_job());
    }

    #[test]
    fn all_texts_exist() {
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for k in ["title", "intro", "share", "toolNote", "after", "no", "take", "changed", "done", "byHand", "rpmUnit", "ask", "askTip", "f.speed", "f.fillSpeed", "f.power", "f.fillPower", "f.feedrate", "f.plungeFeed", "f.rpm"] {
                assert!(tx.has_key(&format!("lv.{k}")), "{l} {k}");
            }
        }
    }
}
