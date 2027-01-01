//! „DAS WIRD NICHT GEFRÄST“: sagt deutlich, was nicht so wird wie gezeichnet, statt nur in der Konsole – ein Fräser, der
//! dicker ist als das Loch, ein Bohrer, der es größer macht, Engstellen, das falsche Werkzeug, oder gar kein G-Code.
//! - `fit_say`: nach „Zur Maschine“, „Simulation“ und „G-Code speichern“. Das Fenster hält nichts auf; was gerechnet
//!   wurde, bleibt geladen, und vor dem Start steht dasselbe noch einmal in „Auftrag prüfen“
//! - `note`: schon beim Auswählen des Fräsers unter der Werkzeug-Liste
//! Gerechnet wird in core/src/toolfit.rs. Ändert sich die Zeichnung, verschwinden die erledigten Zeilen von selbst.
use crate::gcode::{Made, Refusal};
use crate::jsmath::js_num;
use crate::latest::Latest;
use crate::milljob::Lib;
use crate::project::MM_TO_PX;
use crate::texts::{plain, Texts};
use crate::theme::{self, MUTED, SUCCESS, TEXT, WARNING, W};
use crate::toolfit::{self, Row, Rows, Why};
use crate::{many, App};
use eframe::egui::{self, RichText};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::hash::{Hash, Hasher};

/// so viele Zeilen zeigt das Fenster
const MOST: usize = 40;
/// größere Auswahl: unter der Werkzeug-Liste steht nichts, das sagt dann erst die Rechnung
const MOST_POINTS: usize = 20_000;

/// Zeichnung (`Beds::rev`), Bett und Werkzeuge, zu denen ein Ergebnis gehört
type At = (u64, usize, u64);

pub struct FitWin {
    rows: Vec<Row>,
    /// kein G-Code: der Grund
    none: Option<String>,
    at: At,
    /// Formen, die sich an der Zeichnung selbst nachprüfen lassen; None = noch nicht nachgesehen
    live: Option<HashSet<String>>,
    next: Latest<At, Vec<Row>>,
}

/// Hinweis unter der Werkzeug-Liste, je Auswahl und Werkzeug
pub type Note = Latest<(crate::edit::SelKey, u64), Vec<Row>>;

/// Text einer Zeile
pub fn text(w: &Why, tx: &Texts) -> String {
    let n = |k: &'static str, v: f64| (k, js_num(v));
    match w {
        Why::Hole { h, d } => tx.tv("fit.hole", &[n("h", *h), n("d", *d)]),
        Why::Same { d } => tx.tv("fit.same", &[n("d", *d), ("drill", tx.t("rp.modeDrill"))]),
        Why::Contour { w, h, d } => tx.tv("fit.contour", &[n("w", *w), n("h", *h), n("d", *d)]),
        Why::Drill { h, d } => tx.tv("fit.drill", &[n("h", *h), n("d", *d)]),
        Why::Narrow { w, h, d } => tx.tv("fit.narrow", &[n("w", *w), n("h", *h), n("d", *d)]),
        Why::Tip { w, h, d } => tx.tv("fit.tip", &[n("w", *w), n("h", *h), n("d", *d)]),
        Why::Other(t) => plain(t),
    }
}

/// „3 × …“, wenn es mehrere betrifft; bei Engstellen dazu, mit welchem Fräser es ginge
fn line(r: &Row, tx: &Texts) -> String {
    let n = r.ids.len();
    let t = match &r.why {
        // zusammengefasst (`short`): verschieden große Formen
        Why::Narrow { w, d, .. } if *w == 0.0 => tx.tv("fit.narrows", &[("n", n.to_string()), ("d", js_num(*d))]),
        Why::Tip { w, d, .. } if *w == 0.0 => tx.tv("fit.tips", &[("n", n.to_string()), ("d", js_num(*d))]),
        w if n > 1 => format!("{n} × {}", text(w, tx)),
        w => text(w, tx),
    };
    match r.fits {
        Some(d) => format!("{t} {}", tx.tv("fit.fits", &[("d", js_num(d))])),
        None => t,
    }
}

/// Zum Zeigen: Engstellen an vielen verschieden großen Formen (jeder Buchstabe einer Schrift) in einer Zeile
fn short(rows: &[Row]) -> Vec<Row> {
    let none = |w: &Why| match w {
        Why::Narrow { d, .. } => Some(Why::Narrow { w: 0.0, h: 0.0, d: *d }),
        Why::Tip { d, .. } => Some(Why::Tip { w: 0.0, h: 0.0, d: *d }),
        _ => None,
    };
    let mut out: Vec<Row> = vec![];
    for r in rows {
        let all = none(&r.why).filter(|n| rows.iter().filter(|o| none(&o.why).as_ref() == Some(n)).count() > 2);
        let Some(all) = all else {
            out.push(r.clone());
            continue;
        };
        match out.iter_mut().find(|o| o.why == all) {
            Some(o) => {
                let new: Vec<String> = r.ids.iter().filter(|i| !o.ids.contains(i)).cloned().collect();
                o.ids.extend(new);
                // der Fräser muss in alle passen
                o.fits = o.fits.zip(r.fits).map(|(a, b)| a.min(b));
            }
            None => out.push(Row { why: all, ..r.clone() }),
        }
    }
    out
}

/// „[System] …“ steht nur in der Konsole davor
fn bare(s: &str) -> String {
    let s = plain(s);
    match s.strip_prefix('[').and_then(|r| r.split_once("] ")) {
        Some((_, rest)) => rest.to_string(),
        None => s,
    }
}

fn tools_key(tools: &[Value], active: Option<usize>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for t in tools {
        (t["id"].as_str(), t["type"].as_str(), t["diameter"].as_f64().map(f64::to_bits)).hash(&mut h);
    }
    active.hash(&mut h);
    h.finish()
}

/// Was an diesen Formen nicht passt, gleiche Fälle zusammen
fn look(shapes: &[Value], tools: &[Value], active: Option<usize>) -> Vec<Row> {
    let lib = Lib { list: tools, len: tools.len(), active };
    let found = many::parts(shapes, |_, l| {
        // Ebenen, die nicht gemacht werden, und was im Fräs-Bett der Laser macht (Schritt 2)
        let milled = |s: &&Value| !crate::drawlayers::off(s) && !crate::drawlayers::hidden(s) && !crate::laserstep::flag(s);
        let of = |s: &Value| toolfit::check(s, &lib).into_iter().map(|w| (w, s["id"].as_str().unwrap_or("").to_string())).collect::<Vec<_>>();
        l.iter().filter(milled).flat_map(of).collect::<Vec<_>>()
    });
    let mut rows = Rows::default();
    let mut tries = toolfit::TRIES;
    for (w, id) in found.into_iter().flatten() {
        let d = if let Why::Narrow { d, .. } = w { Some(d) } else { None };
        if let (true, Some(d), 1..) = (rows.add(w, &id, None), d, tries) {
            tries -= 1;
            rows.fits(shapes.iter().find(|s| s["id"].as_str() == Some(&id)).and_then(|s| toolfit::thinner_for(s, d)));
        }
    }
    rows.done()
}

impl FitWin {
    /// Nachgesehen: beim ersten Mal nur merken, was sich so nachprüfen lässt, danach die Zeilen auf den neuen Stand bringen
    fn checked(&mut self, now: Vec<Row>, at: At) {
        self.at = at;
        let Some(live) = &self.live else {
            let same = |r: &&Row| now.iter().any(|n| n.why == r.why);
            self.live = Some(self.rows.iter().filter(same).flat_map(|r| r.ids.iter().cloned()).collect());
            return;
        };
        let old = std::mem::take(&mut self.rows);
        let (mut keep, places): (Vec<Row>, Vec<Row>) = old.into_iter().partition(|r| matches!(r.why, Why::Other(_)) || r.ids.iter().any(|i| !live.contains(i)));
        keep.extend(now.into_iter().map(|mut r| {
            r.at = places.iter().find(|p| p.why == r.why && p.ids.first() == r.ids.first()).and_then(|p| p.at);
            r
        }));
        keep.sort_by_key(|r| !r.why.skipped());
        self.rows = keep;
        // der Grund, warum gar nichts ging, war genau das
        if self.rows.is_empty() && !live.is_empty() {
            self.none = None;
        }
    }
}

fn say(ui: &mut egui::Ui, t: impl Into<String>, size: f32, w: W, col: egui::Color32) {
    ui.add(egui::Label::new(RichText::new(t).font(theme::font(size, w)).color(col)).wrap());
}

impl App {
    /// Unter der Werkzeug-Liste: passt der Fräser in die ausgewählten Formen?
    pub(crate) fn fit_note(&mut self, ui: &mut egui::Ui, tools: &[Value], active: Option<usize>) {
        if self.ed.sel.is_empty() {
            return;
        }
        let note = &mut self.rest.fit_note;
        // beim Ziehen ändert sich die Zeichnung mit jedem Bild: so lange bleibt der Hinweis stehen
        if !self.ed.is_moving() {
            let key = (self.ed.key(&self.project), tools_key(tools, active));
            let there = note.ask(ui.ctx(), &key, || {
                let sel = || self.ed.sel.iter().filter_map(|&i| self.project.shapes().get(i));
                let points: usize = sel().map(|s| 1 + s["points"].as_array().map_or(0, Vec::len)).sum();
                let list: Vec<Value> = if points > MOST_POINTS { vec![] } else { sel().cloned().collect() };
                let tools = tools.to_vec();
                Box::new(move || look(&list, &tools, active))
            });
            if !there {
                return;
            }
        }
        for r in short(note.value().map_or(&[][..], |v| v)).iter().take(3) {
            say(ui, format!("⚠ {}", line(r, &self.tx)), 10.4, W::Semi, WARNING);
        }
    }

    /// Nach dem Rechnen: was nicht gefräst wird, oder warum es gar keinen G-Code gibt (`code` = es gibt welchen).
    /// `again` = auch dann zeigen, wenn genau das eben schon weggeklickt wurde und Formen ganz fehlen (beim Ausprobieren
    /// in der Simulation stört es sonst)
    pub(crate) fn fit_say(&mut self, made: Result<&Made, &Refusal>, code: bool, again: bool) {
        let (rows, none) = match made {
            Ok(m) => (m.missed.clone(), (!code).then(|| bare(&m.none))),
            Err(r) => (vec![], Some(self.tx.tv("nat.gc.refuse", &[("what", r.what(&self.tx))]))),
        };
        self.fit_open(rows, none, again);
    }

    pub(crate) fn fit_open(&mut self, rows: Vec<Row>, none: Option<String>, again: bool) {
        self.rest.fit = None;
        let known = self.rest.fit_seen == rows && !(again && rows.iter().any(|r| r.why.skipped()));
        // spitze Ecken allein sind kein Grund für ein Fenster: sie stehen beim Werkzeug und sind in der Zeichnung rot
        if none.is_none() && (known || rows.iter().all(|r| matches!(r.why, Why::Tip { .. }))) {
            return;
        }
        let at = self.fit_at().0;
        self.rest.fit = Some(FitWin { rows, none, at, live: None, next: Latest::default() });
    }

    fn fit_at(&self) -> (At, Vec<Value>, Option<usize>) {
        let tools = self.rp_tools();
        let active = self.rp_tool_for(&Value::Null, &tools);
        ((self.project.beds.rev(), self.project.active, tools_key(&tools, active)), tools, active)
    }

    /// Hat sich die Zeichnung oder ein Werkzeug geändert, im Hintergrund nachsehen, was davon noch stimmt
    fn fit_again(&mut self, ctx: &egui::Context) {
        if self.rest.fit.is_none() || self.ed.is_moving() {
            return;
        }
        let (now, tools, active) = self.fit_at();
        // ein anderes Bett hat andere Formen: das Fenster gehört nicht mehr zu dem, was man sieht
        if self.rest.fit.as_ref().is_some_and(|f| f.at.1 != now.1) {
            self.rest.fit = None;
        }
        let Some(f) = self.rest.fit.as_mut() else { return };
        if f.live.is_some() && (f.at == now || f.live.as_ref().is_some_and(HashSet::is_empty)) {
            return;
        }
        let rows = &f.rows;
        let live = &f.live;
        let there = f.next.ask(ctx, &now, || {
            // beim ersten Mal genügt je Zeile eine Form
            let want: HashSet<&str> = match live {
                Some(l) => l.iter().map(String::as_str).collect(),
                None => rows.iter().take(MOST).filter_map(|r| r.ids.first()).map(String::as_str).collect(),
            };
            let list: Vec<Value> = self.project.shapes().iter().filter(|s| s["id"].as_str().is_some_and(|i| want.contains(i))).cloned().collect();
            Box::new(move || look(&list, &tools, active))
        });
        if there {
            let rows = f.next.take(&now).unwrap_or_default();
            f.checked(rows, now);
        }
    }

    pub(crate) fn fit_window(&mut self, ctx: &egui::Context) {
        self.fit_again(ctx);
        let Some(f) = self.rest.fit.as_ref() else { return };
        let tx = &self.tx;
        let rows = short(&f.rows);
        let (mut open, mut close, mut show) = (true, false, None);
        let title = if f.rows.is_empty() && f.none.is_some() { "fit.none" } else { "fit.title" };
        theme::window(tx.t(title)).id(egui::Id::unique("nat-fit")).open(&mut open).collapsible(false).resizable(false).default_width(500.0).show(ctx, |ui| {
            ui.set_width(500.0);
            match (&f.none, f.rows.is_empty()) {
                (Some(_), false) => say(ui, tx.t("fit.nothing"), 13.0, W::Semi, WARNING),
                (Some(t), true) => say(ui, t, 11.4, W::Regular, TEXT),
                (None, false) => say(ui, tx.t("fit.some"), 13.0, W::Semi, WARNING),
                (None, true) => say(ui, format!("✓ {}", tx.t("fit.done")), 12.0, W::Semi, SUCCESS),
            }
            if !f.rows.is_empty() {
                ui.add_space(6.0);
                let h = theme::tall(ctx, 320.0, 90.0);
                theme::roll_area(ui, "nat-fit-rows", h).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for r in rows.iter().take(MOST) {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let w = ui.available_width();
                                ui.vertical(|ui| {
                                    ui.set_width(w - 90.0);
                                    say(ui, line(r, tx), 11.4, W::Regular, TEXT);
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if crate::pagelook::button(ui, &tx.t("dc.show"), false, false, true).on_hover_text(tx.t("dc.showTip")).clicked() {
                                        show = Some(r.clone());
                                    }
                                });
                            });
                        });
                        ui.add_space(4.0);
                    }
                    if rows.len() > MOST {
                        say(ui, tx.tv("jc.more", &[("n", (rows.len() - MOST).to_string())]), 10.4, W::Regular, MUTED);
                    }
                });
                if f.rows.iter().any(|r| !matches!(r.why, Why::Other(_))) {
                    ui.add_space(4.0);
                    say(ui, tx.tv("fit.fix", &[("tool", tx.t("tool.section"))]), 10.4, W::Regular, MUTED);
                }
            }
            close = crate::pagelook::footer(ui, &tx.t("dlg.close"), "", false, |_| {}).0;
        });
        if close || !open {
            self.rest.fit_seen = self.rest.fit.take().map(|f| f.rows).unwrap_or_default();
        }
        if let Some(r) = show {
            self.fit_show(&r);
        }
    }

    /// Die Formen dieser Zeile auswählen; die Zeichnung zeigt die erste groß
    fn fit_show(&mut self, r: &Row) {
        let ids: Vec<Value> = r.ids.iter().map(|i| json!(i)).collect();
        self.st.page = crate::shell::Page::Design;
        crate::editcmd::select_ids(self.project.shapes(), &mut self.ed.sel, &ids);
        let first = self.project.shapes().iter().find(|s| ids.first() == Some(&s["id"]));
        if let Some(b) = first.and_then(crate::shapes::shape_bounds) {
            let (lo, hi) = ([b.min_x / MM_TO_PX, b.min_y / MM_TO_PX], [b.max_x / MM_TO_PX, b.max_y / MM_TO_PX]);
            // die schmale Stelle, wenn sie in der Form liegt (bei gespiegelter Rückseite liegt sie woanders)
            let spot = r.at.filter(|p| (0..2).all(|i| p[i] >= lo[i] && p[i] <= hi[i]));
            let size = (hi[0] - lo[0]).max(hi[1] - lo[1]);
            match spot {
                Some(p) => self.view.look_at(p, 60f64.max(size / 2.0)),
                None => self.view.look_at([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0], 60f64.max(size * 1.5)),
            }
        }
        self.refresh(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;
    use crate::shell::Page;
    use crate::slots::tests::{app, T};

    fn project(shapes: Vec<Value>) -> Project {
        let tool = |id: &str, d: f64| json!({ "id": id, "name": id, "type": "endmill", "diameter": d, "flutes": 2, "stepZ": 2, "feedrate": 900, "rpm": 15000 });
        let p = json!({ "format": "cnc-craft-project", "version": 1, "bed": { "w": 400, "h": 300 }, "machineMode": "mill", "tools": [tool("t8", 8.0), tool("t3", 3.0), tool("t6", 6.0)], "shapes": shapes });
        Project::parse(&p.to_string()).ok().unwrap()
    }
    fn hole(id: &str, x: f64, dia: f64, mode: &str) -> Value {
        json!({ "id": id, "type": "circle", "x": x, "y": 80, "w": dia, "h": dia, "rotation": 0, "millingMode": mode, "millingDepth": -6.0, "toolId": "t8" })
    }
    fn poly(id: &str, pts: &[[f64; 2]], mode: &str) -> Value {
        let mut s = json!({ "id": id, "type": "polyline", "closed": true, "rotation": 0, "millingMode": mode, "millingDepth": -6.0, "toolId": "t8",
            "points": pts.iter().map(|p| json!({ "x": p[0] * MM_TO_PX, "y": p[1] * MM_TO_PX })).collect::<Vec<_>>() });
        crate::shapes::update_polyline_bounds(&mut s);
        s
    }
    fn part() -> Value {
        poly("part", &[[100.0, 20.0], [160.0, 20.0], [160.0, 60.0], [100.0, 60.0]], "outside")
    }
    fn missed(shapes: Vec<Value>) -> Vec<Row> {
        let (p, st, tx) = (project(shapes), crate::settings::Settings::from_map(Default::default()), Texts::new("en"));
        crate::gcode::Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().ok().unwrap().missed
    }
    fn whys(rows: &[Row]) -> Vec<Why> {
        rows.iter().map(|r| r.why.clone()).collect()
    }
    /// one picture with the window
    fn frame(t: &mut T) {
        let app = &mut t.app;
        let _ = t.ctx.run_ui(Default::default(), |ui| app.fit_window(ui.ctx()));
    }
    fn open(t: &T) -> Option<(Vec<Why>, bool)> {
        t.app.rest.fit.as_ref().map(|f| (whys(&f.rows), f.none.is_some()))
    }
    fn close(t: &mut T) {
        t.app.rest.fit_seen = t.app.rest.fit.take().unwrap().rows;
    }
    const SMALL: Why = Why::Hole { h: 4.0, d: 8.0 };

    #[test]
    fn a_hole_thinner_than_the_cutter_is_said_and_the_rest_is_milled() {
        let mut t = app();
        for mode in ["inside", "pocket"] {
            // nothing else to mill: no job, and the reason is on the screen
            t.app.project = project(vec![hole("a", 80.0, 4.0, mode)]);
            t.app.st.page = Page::Design;
            t.app.to_machine();
            assert!(t.app.runner.job.is_none() && t.app.st.page == Page::Design, "{mode}");
            assert_eq!(open(&t), Some((vec![SMALL], true)), "{mode}");
            // with a part that works: the job is there, and so is the window
            t.app.project = project(vec![hole("a", 80.0, 4.0, mode), hole("b", 120.0, 4.0, mode), part()]);
            t.app.to_machine();
            assert!(t.app.runner.job.is_some() && t.app.st.page == Page::Sim, "{mode}");
            assert_eq!(open(&t), Some((vec![SMALL], false)), "{mode}");
            assert_eq!(t.app.rest.fit.as_ref().unwrap().rows[0].ids, ["a", "b"]);
        }
        // closed: trying things out in the simulation does not bring it back, a new job does
        close(&mut t);
        t.app.simulate_gcode();
        assert_eq!(open(&t), None);
        t.app.to_machine();
        assert!(open(&t).is_some());
        // everything fits: the window goes away by itself
        t.app.project = project(vec![part()]);
        t.app.to_machine();
        assert_eq!(open(&t), None);
    }

    #[test]
    fn a_hole_drilled_too_big_is_said_once() {
        let mut t = app();
        t.app.project = project(vec![hole("a", 80.0, 4.0, "drill")]);
        t.app.to_machine();
        assert!(t.app.runner.job.is_some());
        assert_eq!(open(&t), Some((vec![Why::Drill { h: 4.0, d: 8.0 }], false)));
        close(&mut t);
        t.app.to_machine();
        assert_eq!(open(&t), None, "it is drilled, so once is enough");
    }

    #[test]
    fn rows_go_away_when_it_is_put_right_and_come_back() {
        let mut t = app();
        let v = json!({ "id": "v", "type": "circle", "x": 300, "y": 80, "w": 40, "h": 40, "rotation": 0, "millingMode": "vcarve", "millingDepth": -2.0, "toolId": "t8" });
        t.app.project = project(vec![hole("a", 80.0, 4.0, "inside"), hole("b", 120.0, 6.0, "inside"), v]);
        t.app.to_machine();
        frame(&mut t);
        let why = |t: &T| open(t).unwrap().0;
        assert_eq!(why(&t)[..2], [SMALL, Why::Hole { h: 6.0, d: 8.0 }]);
        assert!(matches!(&why(&t)[2], Why::Other(t) if t.starts_with("V-carve")), "{:?}", why(&t));
        t.app.project.shapes_mut()[0]["toolId"] = "t3".into();
        frame(&mut t);
        assert_eq!(why(&t).len(), 2);
        assert_eq!(why(&t)[1], Why::Hole { h: 6.0, d: 8.0 });
        // bigger hole, then back again
        t.app.project.shapes_mut()[1]["w"] = 30.0.into();
        frame(&mut t);
        assert!(matches!(why(&t)[..], [Why::Other(_)]), "what only the calculation knows stays");
        t.app.project.shapes_mut()[1]["w"] = 6.0.into();
        frame(&mut t);
        assert_eq!(why(&t).len(), 2);
        // all of it put right
        t.app.project = project(vec![hole("a", 80.0, 4.0, "inside")]);
        t.app.to_machine();
        frame(&mut t);
        t.app.project.shapes_mut()[0]["toolId"] = "t3".into();
        frame(&mut t);
        assert_eq!(open(&t), Some((vec![], false)), "the window says that it fits now");
    }

    #[test]
    fn another_reason_on_the_same_shape_stays_and_another_bed_closes_the_window() {
        let mut t = app();
        // the hole itself can be put right, the chamfer needs another tool
        let mut a = hole("a", 80.0, 4.0, "inside");
        a["ops"] = json!([{ "kind": "chamfer", "toolId": "t8", "width": 1 }]);
        t.app.project = project(vec![a]);
        t.app.to_machine();
        frame(&mut t);
        let why = open(&t).unwrap().0;
        assert!(matches!(&why[..], [a, Why::Other(_)] if *a == SMALL), "{why:?}");
        t.app.project.shapes_mut()[0]["toolId"] = "t3".into();
        frame(&mut t);
        assert!(matches!(open(&t).unwrap().0[..], [Why::Other(_)]), "{:?}", open(&t));
        t.app.project.beds.push(vec![]);
        t.app.project.active = 1;
        frame(&mut t);
        assert_eq!(open(&t), None);
    }

    #[test]
    fn show_selects_every_shape_of_the_row() {
        let mut t = app();
        t.app.project = project(vec![part(), hole("a", 80.0, 4.0, "inside"), hole("b", 120.0, 4.0, "inside")]);
        t.app.to_machine();
        let row = t.app.rest.fit.as_ref().unwrap().rows[0].clone();
        t.app.fit_show(&row);
        assert!(t.app.st.page == Page::Design);
        assert_eq!(t.app.ed.sel.iter().copied().collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn the_calculation_and_the_look_at_the_drawing_agree() {
        // 5 mm wide slot in a part, open to the side; an arm of a pocket; the same with a smaller tool for the rest
        let notch = [[0.0, 0.0], [80.0, 0.0], [80.0, 17.0], [50.0, 17.0], [50.0, 22.0], [80.0, 22.0], [80.0, 40.0], [0.0, 40.0]];
        let arm = [[0.0, 0.0], [40.0, 0.0], [40.0, 17.0], [70.0, 17.0], [70.0, 22.0], [40.0, 22.0], [40.0, 40.0], [0.0, 40.0]];
        let strip = [[0.0, 0.0], [30.0, 0.0], [30.0, 5.0], [0.0, 5.0]];
        let rest = |mut s: Value, id: &str| {
            s["restToolId"] = id.into();
            s
        };
        let mut ops = hole("o", 80.0, 30.0, "outside");
        ops["ops"] = json!([{ "kind": "pocket", "toolId": "t8", "depth": -2 }]);
        let narrow = |w: f64| vec![Why::Narrow { w, h: 40.0, d: 8.0 }];
        let cases = [
            (poly("n", &notch, "outside"), narrow(80.0)),
            (poly("a", &arm, "inside"), narrow(70.0)),
            (poly("a", &arm, "pocket"), narrow(70.0)),
            (rest(poly("r", &arm, "pocket"), "t3"), vec![]),
            (rest(poly("r", &arm, "inside"), "t3"), vec![]),
            // the second tool for the rest is too thick as well: then it is about that one
            (rest(poly("r", &arm, "pocket"), "t6"), vec![Why::Narrow { w: 70.0, h: 40.0, d: 6.0 }]),
            (rest(poly("r", &arm, "inside"), "t6"), vec![Why::Narrow { w: 70.0, h: 40.0, d: 6.0 }]),
            // outside there is no pass for the rest
            (rest(poly("n", &notch, "outside"), "t3"), narrow(80.0)),
            (rest(poly("s", &strip, "pocket"), "t3"), vec![]),
            (rest(poly("s", &strip, "pocket"), "t6"), vec![Why::Contour { w: 30.0, h: 5.0, d: 8.0 }, Why::Contour { w: 30.0, h: 5.0, d: 6.0 }]),
            (rest(hole("h", 80.0, 6.0, "pocket"), "t3"), vec![]),
            (rest(hole("h", 80.0, 6.0, "inside"), "t3"), vec![Why::Hole { h: 6.0, d: 8.0 }]),
            (poly("s", &strip, "pocket"), vec![Why::Contour { w: 30.0, h: 5.0, d: 8.0 }]),
            (poly("s", &strip, "outside"), vec![]),
            (hole("h", 80.0, 8.0, "inside"), vec![Why::Same { d: 8.0 }]),
            (hole("h", 80.0, 7.6, "drill"), vec![]),
            (ops, vec![]),
        ];
        for (s, want) in cases {
            let t = project(vec![s.clone()]);
            let tools = t.data["tools"].as_array().unwrap().clone();
            assert_eq!(whys(&look(std::slice::from_ref(&s), &tools, Some(0))), want, "drawing: {s}");
            let made = missed(vec![s.clone()]);
            assert_eq!(whys(&made), want, "calculation: {s}");
            // the narrow spot lies in the slot, so "Show" finds it
            if let [Row { why: Why::Narrow { .. }, at, .. }] = &made[..] {
                let p = at.unwrap();
                assert!(p[0] > 40.0 && (17.0..=22.0).contains(&p[1]), "{p:?}");
            }
        }
    }

    /// gear with 24 teeth: gaps 3.6 mm wide outside, 1.3 mm at the bottom, 3.4 mm deep
    fn gear(id: &str, r: f64) -> Value {
        let at = |r: f64, a: f64, off: f64| [60.0 + r * (a + off / r).cos(), 60.0 + r * (a + off / r).sin()];
        let pts: Vec<[f64; 2]> = (0..24).flat_map(|i| {
            let a = f64::from(i) * std::f64::consts::TAU / 24.0;
            [at(r + 3.4, a, -1.8), at(r, a, -0.65), at(r, a, 0.65), at(r + 3.4, a, 1.8)]
        }).collect();
        poly(id, &pts, "outside")
    }
    fn star(id: &str, r: f64) -> Value {
        let at = |i: i32| { let (a, r) = (f64::from(i) * std::f64::consts::PI / 5.0, if i % 2 == 0 { r } else { r * 0.4 }); [60.0 + r * a.sin(), 60.0 + r * a.cos()] };
        poly(id, &(0..10).map(at).collect::<Vec<_>>(), "inside")
    }

    #[test]
    fn gaps_of_a_gear_open_the_window_and_sharp_corners_do_not() {
        let mut t = app();
        t.app.project = project(vec![gear("g", 46.0)]);
        t.app.to_machine();
        assert!(t.app.runner.job.is_some(), "it is milled, only the gaps stay");
        let row = t.app.rest.fit.as_ref().unwrap().rows[0].clone();
        assert!(matches!(row.why, Why::Narrow { d: 8.0, .. }) && row.fits == Some(2.0), "{row:?}");
        assert!(line(&row, &Texts::new("en")).ends_with("It works with Ø 2 mm."), "{}", line(&row, &Texts::new("en")));
        // the same with the look at the drawing, so the row goes away with a thinner cutter
        let tools = t.app.project.data["tools"].as_array().unwrap().clone();
        let seen = look(t.app.project.shapes(), &tools, Some(0));
        assert_eq!((seen[0].why.clone(), seen[0].fits), (row.why, row.fits));
        // a star: said beside the cutter, no window
        t.app.project = project(vec![star("s", 50.0)]);
        t.app.to_machine();
        assert_eq!(open(&t), None);
        assert!(matches!(missed(vec![star("s", 50.0)])[0].why, Why::Tip { .. }));
        assert!(matches!(look(&[star("s", 50.0)], &tools, Some(0))[0].why, Why::Tip { .. }));
    }

    #[test]
    fn many_shapes_with_gaps_share_one_line() {
        let list: Vec<Value> = (0..4).map(|i| gear(&format!("g{i}"), 30.0 + 2.0 * f64::from(i))).chain([star("s", 50.0), hole("h", 80.0, 4.0, "inside")]).collect();
        let rows = look(&list, project(vec![]).data["tools"].as_array().unwrap(), Some(0));
        assert_eq!(rows.len(), 6);
        let s = short(&rows);
        assert_eq!(s.len(), 3);
        let all = s.iter().find(|r| matches!(r.why, Why::Narrow { .. })).unwrap();
        assert_eq!((all.why.clone(), all.ids.len(), all.fits), (Why::Narrow { w: 0.0, h: 0.0, d: 8.0 }, 4, Some(2.0)));
        // two stay two: their sizes help to find them
        assert_eq!(short(&look(&list[..2], project(vec![]).data["tools"].as_array().unwrap(), Some(0))).len(), 2);
    }

    #[test]
    fn a_narrow_gap_beside_an_island_is_found() {
        // only the calculation knows islands: 60 × 60 pocket, island 5 mm from the left wall
        let outer = poly("o", &[[0.0, 0.0], [60.0, 0.0], [60.0, 60.0], [0.0, 60.0]], "pocket");
        let isle = poly("i", &[[5.0, 15.0], [30.0, 15.0], [30.0, 45.0], [5.0, 45.0]], "outside");
        let rows = missed(vec![outer, isle]);
        assert_eq!(whys(&rows), [Why::Narrow { w: 60.0, h: 60.0, d: 8.0 }]);
        assert_eq!(rows[0].ids, ["o"]);
    }

    #[test]
    fn every_language_names_both_sizes() {
        for lang in crate::texts::LANGS.iter().map(|l| l.0) {
            let tx = Texts::new(lang);
            let t = text(&SMALL, &tx);
            assert!(t.contains("Ø 4 mm") && t.contains("Ø 8 mm") && !t.contains('{'), "{lang}: {t}");
            let row = |why: Why, n: usize, fits: Option<f64>| Row { why, ids: vec!["a".into(); n], at: None, fits };
            let t = line(&row(Why::Same { d: 8.0 }, 3, None), &tx);
            assert!(t.starts_with("3 × ") && t.contains(&tx.t("rp.modeDrill")) && !t.contains('{'), "{lang}: {t}");
            // gaps and sharp corners: one shape with its size, many without
            for (w, h) in [(30.0, 20.0), (0.0, 0.0)] {
                for why in [Why::Narrow { w, h, d: 8.0 }, Why::Tip { w, h, d: 8.0 }] {
                    let t = line(&row(why, if w > 0.0 { 1 } else { 7 }, Some(1.5)), &tx);
                    assert!(t.contains("Ø 8 mm") && t.contains("Ø 1.5 mm") && !t.contains('{') && !t.contains("×") == (w == 0.0), "{lang}: {t}");
                    assert!(t.contains(if w > 0.0 { "30" } else { "7" }), "{lang}: {t}");
                }
            }
            assert!(!tx.tv("fit.fix", &[("tool", tx.t("tool.section"))]).contains('{'), "{lang}");
        }
        assert_eq!(bare("[System] No job: <b>x</b>"), "No job: x");
    }
}
