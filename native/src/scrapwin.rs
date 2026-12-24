//! RESTGITTER ZERSCHNEIDEN (Extras → Vorbereiten, nur Plasma): Fenster zur Rechnung core/src/scrapcut.rs. Die Schnitte kommen
//! als gewöhnliche Linien mit `plasmaLast` in die Zeichnung: sichtbar, einzeln löschbar, und im Programm immer ganz am Schluss
//! (plasmajob.rs). Hier geht nichts an die Maschine.
use crate::gens::{form, num, pick, stage};
use crate::shapes::truthy;
use crate::libdata::Kind as LibKind;
use crate::project::MM_TO_PX;
use crate::scrapcut::{self as sc, Kind, Line, Sheet};
use crate::settings::Settings;
use crate::shapes::{self, Pt};
use crate::texts::Texts;
use crate::theme::{self, ACCENT, BORDER, MUTED, WARNING};
use crate::unitfld::fmt_len_u;
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, FontId, Pos2, Rect, Stroke};
use serde_json::{json, Value};

pub const KEY: &str = "cnc_craft_scrap_cut";
const KINDS: [&str; 4] = ["grid", "up", "level", "offcut"];

#[derive(Clone, PartialEq, Debug)]
pub struct Opts {
    pub kind: String,
    /// größte Kantenlänge der Stücke
    pub step: f64,
    /// Abstand des Trennschnitts zu den Teilen
    pub away: f64,
    /// vorher anhalten
    pub pause: bool,
}
impl Opts {
    pub fn kind(&self) -> Kind {
        match self.kind.as_str() {
            "up" => Kind::Upright,
            "level" => Kind::Level,
            "offcut" => Kind::Offcut,
            _ => Kind::Grid,
        }
    }
    fn lines(&self, base: &Base) -> Vec<Line> {
        sc::lines(self.kind(), &base.parts, base.sheet, if self.kind() == Kind::Offcut { self.away } else { self.step }, base.cut, base.bed)
    }
}

pub fn load(saved: Option<&str>, pause: bool) -> Opts {
    let v: Value = saved.and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
    let n = |k: &str, d: f64, lo: f64, hi: f64| v[k].as_f64().filter(|x| x.is_finite()).unwrap_or(d).clamp(lo, hi);
    let kind = v["kind"].as_str().filter(|k| KINDS.contains(k)).unwrap_or("grid").to_string();
    Opts { kind, step: n("step", 250.0, 40.0, 2000.0), away: n("away", 10.0, 2.0, 200.0), pause }
}
pub fn stored(o: &Opts) -> String {
    json!({ "kind": o.kind, "step": o.step, "away": o.away }).to_string()
}

/// Was von der Zeichnung gebraucht wird
#[derive(Clone, Debug)]
pub struct Base {
    pub parts: Vec<Vec<Pt>>,
    pub sheet: Sheet,
    pub bed: [f64; 2],
    /// Schnittspalt
    pub cut: f64,
    /// Schnitt der meisten Teile (fehlt = Standard)
    pub cut_id: Option<String>,
    /// so viele Restschnitte liegen schon da
    pub old: usize,
}

fn is_last(s: &Value) -> bool {
    truthy(s.get("plasmaLast"))
}

/// Konturen, die der Brenner ausschneidet
pub fn base(all: &[Value], lib: &crate::gcode::Libraries, sheet: Sheet, bed: [f64; 2]) -> Base {
    let cuts = |s: &&Value| !crate::project::not_shown(s) && !is_last(s) && !truthy(s.get("foldLine")) && s["type"] != "image" && !matches!(crate::plasmaspot::plasma_op_of(s), "skip" | "spot");
    let list: Vec<&Value> = all.iter().filter(cuts).collect();
    let mut parts = vec![];
    let mut ids: Vec<(Option<String>, usize)> = vec![];
    for s in &list {
        let closed: Vec<Vec<Pt>> = crate::jsmath::with_window(|| shapes::shape_to_paths(s)).into_iter().filter(|p| p.closed && p.pts.len() > 2).map(|p| p.pts.iter().map(|q| Pt { x: q.x / MM_TO_PX, y: q.y / MM_TO_PX }).collect()).collect();
        if closed.is_empty() {
            continue;
        }
        parts.extend(closed);
        let id = s["plasmaCutId"].as_str().map(String::from);
        match ids.iter_mut().find(|x| x.0 == id) {
            Some(x) => x.1 += 1,
            None => ids.push((id, 1)),
        }
    }
    let own = lib.cut.and_then(|i| lib.cuts.get(i)).and_then(|c| c["kerf"].as_f64()).unwrap_or(1.5);
    let cut = crate::stripswin::cut_width(&list, "plasma", lib);
    let cut_id = ids.into_iter().max_by_key(|x| x.1).and_then(|x| x.0);
    Base { parts, sheet, bed, cut: if cut > 0.0 { cut } else { own }, cut_id, old: all.iter().filter(|s| is_last(s)).count() }
}

/// Die Schnitte als Formen
pub fn shapes_of(seed: &mut u64, lines: &[Line], cut_id: Option<&str>) -> Vec<Value> {
    let group = format!("g_{}", crate::edit::new_id(seed));
    lines
        .iter()
        .map(|l| {
            let mut s = crate::edit::polyline(seed, &l.map(|p| Pt { x: p.x * MM_TO_PX, y: p.y * MM_TO_PX }), false, "on-line");
            s["plasmaLast"] = json!(true);
            s["groupId"] = json!(group);
            if let Some(c) = cut_id {
                s["plasmaCutId"] = json!(c);
            }
            s
        })
        .collect()
}

fn mm(v: f64) -> String {
    fmt_len_u(v, 1.0)
}

pub fn notes(tx: &Texts, o: &Opts, b: &Base, lines: &[Line], plate: bool) -> (Vec<String>, Vec<String>) {
    let (mut info, mut warn) = (vec![], vec![]);
    let [w, h] = [b.sheet[2], b.sheet[3]];
    info.push(tx.tv(if plate { "scr.sheet" } else { "scr.noSheet" }, &[("w", mm(w)), ("h", mm(h))]));
    if lines.is_empty() {
        warn.push(tx.t(if o.kind() == Kind::Offcut { "scr.noOffcut" } else { "scr.none" }));
        return (info, warn);
    }
    let len: f64 = lines.iter().map(|[p, q]| (q.x - p.x).hypot(q.y - p.y)).sum();
    info.push(tx.tv("scr.info", &[("n", lines.len().to_string()), ("l", crate::jsmath::to_fixed(len / 1000.0, 1))]));
    if o.kind() != Kind::Offcut {
        let [a, c] = sc::piece(o.kind(), b.sheet, o.step);
        info.push(tx.tv("scr.piece", &[("w", mm(a.round())), ("h", mm(c.round()))]));
    }
    if b.old > 0 {
        info.push(tx.tv("scr.old", &[("n", b.old.to_string())]));
    }
    warn.push(tx.t("scr.loose"));
    (info, warn)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    None,
    Close,
    Draw,
}

pub struct ScrapWin {
    pub o: Opts,
    pub base: Base,
    plate: bool,
}

impl ScrapWin {
    fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts) {
        let o = &mut self.o;
        form::card_named(ui, tx.t("scr.sec"), "scrapCut");
        pick(ui, tx, "scr-kind", tx.t("scr.kind"), &mut o.kind, &KINDS, "scr.kind.");
        if o.kind() == Kind::Offcut {
            num(ui, tx.t("scr.away"), &mut o.away, 2.0, 200.0, 1.0, "mm");
        } else {
            num(ui, tx.t("scr.step"), &mut o.step, 40.0, 2000.0, 10.0, "mm");
        }
        form::card_named(ui, tx.t("scr.sec2"), "plasma");
        crate::gens::check(ui, tx.t("scr.pause"), &mut o.pause);
        form::note(ui, tx.t("scr.pauseTip"), MUTED, true);
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> Act {
        let (mut act, mut open) = (Act::None, true);
        crate::gens::big_window(ctx, tx.t("scr.title"), "scrapCut", &mut open, |ui, body_h| {
            let mut ready = false;
            crate::gens::two_sides(
                ui,
                "scrapCut",
                body_h,
                Some(tx.t("scr.desc")),
                self,
                |w, ui| w.fields(ui, tx),
                |w, ui| {
                    let lines = w.o.lines(&w.base);
                    ready = !lines.is_empty();
                    let (info, warn) = notes(tx, &w.o, &w.base, &lines, w.plate);
                    let n = stage::Notes::new(ui, &info, &warn, tx.t("scr.hint"));
                    let (rect, _) = n.stage(ui);
                    stage::field(ui.painter(), rect);
                    picture(&ui.painter().with_clip_rect(rect), rect.shrink(18.0), &w.base, &lines);
                    ui.add_space(10.0);
                    n.show(ui);
                },
            );
            let (c, ok) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &tx.t("scr.draw"), ready, |_| {});
            if ok {
                act = Act::Draw;
            }
            if c {
                act = Act::Close;
            }
        });
        if !open || (act == Act::None && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            act = Act::Close;
        }
        act
    }
}

/// Blech von oben mit den Teilen und den Schnitten; Punkt = Einstich
fn picture(p: &egui::Painter, area: Rect, b: &Base, lines: &[Line]) {
    let [x, y, w, h] = b.sheet;
    let k = ((area.width() as f64) / w.max(1.0)).min(area.height() as f64 / h.max(1.0));
    let from = pos2(area.center().x - (w * k / 2.0) as f32, area.center().y + (h * k / 2.0) as f32);
    let at = |q: Pt| -> Pos2 { from + vec2(((q.x - x) * k) as f32, (-(q.y - y) * k) as f32) };
    let sheet = Rect::from_two_pos(at(Pt { x, y }), at(Pt { x: x + w, y: y + h }));
    p.rect(sheet, 2, BORDER.gamma_multiply(0.45), Stroke::new(1.0, MUTED), egui::StrokeKind::Inside);
    for c in &b.parts {
        p.add(egui::Shape::closed_line(c.iter().map(|q| at(*q)).collect(), Stroke::new(1.6, ACCENT)));
    }
    let wide = ((b.cut * k) as f32).clamp(1.4, 6.0);
    for [a, c] in lines {
        p.line_segment([at(*a), at(*c)], Stroke::new(wide, WARNING));
    }
    for [a, _] in lines {
        p.circle_filled(at(*a), wide * 0.8 + 1.4, WARNING);
    }
    p.text(sheet.left_bottom() + vec2(0.0, 4.0), Align2::LEFT_TOP, format!("{} × {}", mm(w), mm(h)), FontId::proportional(12.0), theme::MUTED);
}

impl App {
    fn scrap_base(&self) -> (Base, bool) {
        let st = Settings::load();
        let lib = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.libraries();
        let sheet = crate::stripswin::plate(&st, "plasma", self.project.active);
        let bed = self.project.bed;
        (base(self.project.shapes(), &lib, sheet.unwrap_or([0.0, 0.0, bed[0], bed[1]]), bed), sheet.is_some())
    }

    pub(crate) fn scrap_open(&mut self) {
        if self.project.bed_mode(self.project.active) != "plasma" {
            return self.log(self.tx.t("scr.onlyPlasma"));
        }
        let (base, plate) = self.scrap_base();
        if base.parts.is_empty() {
            return self.log(self.tx.t("nest.empty"));
        }
        let st = Settings::load();
        let pause = crate::libdata::Libs::load(&st, &self.tx).lib(LibKind::Plasma).settings["scrapPause"] != json!(false);
        self.ex.scrap = Some(ScrapWin { o: load(st.get(KEY).as_deref(), pause), base, plate });
    }

    pub(crate) fn scrap_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.scrap.take() else { return };
        let act = w.ui(ctx, &self.tx);
        if act == Act::None {
            self.ex.scrap = Some(w);
            return;
        }
        let mut own = crate::natstore::Store::load();
        own.set(KEY, stored(&w.o));
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
        if act != Act::Draw {
            return;
        }
        self.rp_set_settings(LibKind::Plasma, json!({ "scrapPause": w.o.pause }));
        // noch einmal lesen: die Zeichnung kann sich geändert haben, während das Fenster offen war
        let (base, _) = self.scrap_base();
        let new = shapes_of(&mut self.seed, &w.o.lines(&base), base.cut_id.as_deref());
        let n = new.len();
        self.ed.change(&mut self.project, |all, sel, _| {
            all.retain(|s| !is_last(s));
            sel.clear();
            all.extend(new);
        });
        self.refresh(false);
        self.log(self.tx.tv("scr.done", &[("n", n.to_string())]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64, cut: &str) -> Value {
        json!({ "id": "r", "type": "rect", "x": x * 2.0, "y": y * 2.0, "w": w * 2.0, "h": h * 2.0, "millingMode": "outside", "plasmaCutId": cut })
    }

    #[test]
    fn takes_the_cut_of_most_parts_and_leaves_old_lines_out() {
        let tx = Texts::new("de");
        let st = Settings::from_map([("cnc_craft_plasma_cuts".to_string(), json!([{ "id": "A", "name": "a", "kerf": 1.2 }, { "id": "B", "name": "b", "kerf": 2.0 }]).to_string())].into_iter().collect());
        let project = crate::project::Project::parse(&json!({ "format": "cnc-craft-project", "version": 1, "bed": { "w": 600, "h": 400 }, "shapes": [] }).to_string()).ok().unwrap();
        let lib = crate::gcode::Job { project: &project, settings: &st, tx: &tx, grbl: None }.libraries();
        let mut skip = rect(300.0, 0.0, 10.0, 10.0, "A");
        skip["plasmaOp"] = json!("skip");
        let mut seed = 5;
        let old = shapes_of(&mut seed, &[[Pt { x: 0.0, y: 0.0 }, Pt { x: 50.0, y: 0.0 }]], None).remove(0);
        let all = [rect(10.0, 10.0, 80.0, 50.0, "B"), rect(110.0, 10.0, 80.0, 50.0, "B"), rect(10.0, 80.0, 30.0, 30.0, "A"), skip, old];
        let b = base(&all, &lib, [0.0, 0.0, 400.0, 300.0], [600.0, 400.0]);
        assert_eq!((b.parts.len(), b.cut, b.cut_id.as_deref(), b.old), (3, 2.0, Some("B"), 1));
        for kind in KINDS {
            let o = Opts { kind: kind.into(), step: 120.0, away: 10.0, pause: true };
            let l = o.lines(&b);
            assert!(!l.is_empty(), "{kind}");
            let s = shapes_of(&mut seed, &l, b.cut_id.as_deref());
            assert!(s.iter().all(|s| s["plasmaLast"] == true && s["plasmaCutId"] == "B" && s["closed"] == false && s["millingMode"] == "on-line"));
            for lang in crate::texts::LANGS {
                let tx = Texts::new(lang.0);
                let (info, warn) = notes(&tx, &o, &b, &l, true);
                assert!(info.len() >= 3 && warn.len() == 1, "{} {kind}", lang.0);
            }
        }
        assert_eq!(load(Some(&stored(&Opts { kind: "up".into(), step: 90.0, away: 5.0, pause: true })), false), Opts { kind: "up".into(), step: 90.0, away: 5.0, pause: false });
    }
}
