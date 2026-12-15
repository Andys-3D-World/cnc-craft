//! RECHTES FELD › AUFTRAG › MATERIAL › „Material (Rohteil)“ WIE IN DER APP (src-ui/stockw.rs, Felder aus
//! src-wasm/panels.rs `stockSection`): Stand der Platte, verbrauchte Fläche zeigen / überspringen, Größe, Dicke, Lage,
//! „Um die Zeichnung“, „Wie Arbeitsfläche“, „Auswahl: Tiefe = Dicke“, Abstand, „Zeichnung als geschnitten eintragen“,
//! Zurücknehmen, neue Platte und Reststücke. Gerechnet wird in stockplate.rs (wie stock.ts), gespeichert in der Datei
//! des Probestücks (natstore.rs) unter denselben Schlüsseln, die der G-Code des Probestücks liest (gcode.rs).
//! Nachfragen (confirm in der App) kommen als kleines Fenster.
use crate::gcode::Job;
use crate::remnants::{clean_remnants, drop_remnant, free_area, put_remnant, to_json, Remnant};
use crate::rpanel::{parse_float, store_keys};
use crate::rpjob::{check, hint, num_in, row};
use crate::settings::Settings;
use crate::stockplate::{self, cut_width, date_ok, locale_cmp, now_iso, Options, Plate};
use crate::theme::{self, Btn, Slot, W};
use crate::{jsmath, App};
use eframe::egui::{self, vec2, RichText};
use serde_json::{json, Value};
use std::cell::RefCell;

const MM: f64 = 2.0;

/// was nach „Ja“ geschieht
#[derive(Clone, Debug)]
enum Act {
    Resize(f64, f64),
    Fit,
    Reset,
    UndoAll,
    New,
    RemSave(String),
    RemLoad(String),
    RemDelete(String),
    PierceReset,
}

#[derive(Default)]
struct Page {
    ask: Option<(String, Act)>,
    rem_name: String,
    rem_pick: String,
}
thread_local! {
    static PAGE: RefCell<Page> = RefCell::new(Page::default());
}

fn remnants(st: &Settings) -> Vec<Remnant> {
    st.json(stockplate::REM_KEY).map(|v| clean_remnants(&v, &date_ok)).unwrap_or_default()
}
fn fixed1(v: f64) -> String {
    jsmath::to_fixed(v, 1)
}
/// Datum eines Auftrags (ISO, UTC) kurz: „JJJJ-MM-TT hh:mm“
pub(crate) fn short_date(iso: &str) -> String {
    if iso.len() >= 16 {
        format!("{} {}", &iso[..10], &iso[11..16])
    } else {
        iso.to_string()
    }
}

impl App {
    fn stock_store(&mut self, key: &str, p: &Plate) {
        store_keys(self, &[(key, p.to_text())]);
    }

    pub(crate) fn rp_stock(&mut self, ui: &mut egui::Ui, mode: &str) {
        let st = Settings::load();
        let (bed, bed_mm) = (self.project.active, self.project.bed);
        let key = stockplate::key(mode, bed);
        let Some(plate) = Plate::load(&st, mode, bed, bed_mm) else { return };
        let t = self.tx.t("stock.title");
        crate::rpsect::show(ui, "stock.title", &t, true, |ui| self.rp_stock_body(ui, mode, &st, key, plate));
    }

    fn rp_stock_body(&mut self, ui: &mut egui::Ui, mode: &str, st: &Settings, key: String, plate: Plate) {
        let mut opts = Options::load(st);
        let tx = &self.tx;

        // Stand
        let status = if plate.has_used() {
            let mut t = tx.tv(
                "stock.status",
                &[("w", jsmath::js_num(plate.w)), ("h", jsmath::js_num(plate.h)), ("p", fixed1(plate.percent())), ("n", plate.jobs.len().to_string())],
            );
            if let Some(d) = plate.jobs.last().and_then(|j| j.get("date")).and_then(Value::as_str) {
                t += &format!(" · {}", short_date(d));
            }
            t
        } else {
            tx.tv("stock.statusFree", &[("w", jsmath::js_num(plate.w)), ("h", jsmath::js_num(plate.h))])
        };
        ui.add(egui::Label::new(RichText::new(status).font(theme::font(9.6, W::Semi))).wrap());

        let mut opts_changed = false;
        if let Some(v) = check(ui, tx, "stock.show", "", opts.show, true) {
            opts.show = v;
            opts_changed = true;
        }
        if let Some(v) = check(ui, tx, "stock.skipUsed", "stock.skipUsedTip", opts.skip_used, true) {
            opts.skip_used = v;
            opts_changed = true;
        }

        // Größe: neue Platte (bei verbrauchter Fläche erst fragen)
        let mut resize: Option<(f64, f64)> = None;
        let wtxt = row(ui, &tx.t("stock.w"), "", |ui| num_in(ui, "stock-w", jsmath::js_num(plate.w), true));
        let htxt = row(ui, &tx.t("stock.h"), "", |ui| num_in(ui, "stock-h", jsmath::js_num(plate.h), true));
        if wtxt.is_some() || htxt.is_some() {
            let w = wtxt.map_or(plate.w, |t| parse_float(&t));
            let h = htxt.map_or(plate.h, |t| parse_float(&t));
            if w > 0.0 && h > 0.0 && !(w == plate.w && h == plate.h) {
                resize = Some((w, h));
            }
        }
        // Dicke und Lage (die verbrauchte Fläche bleibt)
        let mut pose = serde_json::Map::new();
        let thick_shown = if plate.thick > 0.0 { jsmath::js_num(plate.thick) } else { String::new() };
        for (id, k, shown, label, tip) in [
            ("stock-thick", "thick", thick_shown, "stock.thick", "stock.thickTip"),
            ("stock-x", "x", jsmath::js_num(plate.x), "stock.x", "stock.posTip"),
            ("stock-y", "y", jsmath::js_num(plate.y), "stock.y", "stock.posTip"),
        ] {
            if let Some(t) = row(ui, &tx.t(label), &tx.t(tip), |ui| num_in(ui, id, shown, true)) {
                let raw = t.trim();
                let v = if raw.is_empty() { 0.0 } else { parse_float(raw) };
                if v.is_finite() {
                    pose.insert(k.into(), json!(if k == "thick" { v.max(0.0) } else { v }));
                }
            }
        }
        let wd = ui.available_width();
        let half = vec2((wd - 6.0) / 2.0, 24.0);
        let mut act: Option<Act> = None;
        ui.horizontal(|ui| {
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(half), None, &tx.t("stock.fit"), true).on_hover_text(tx.t("stock.fitTip")).clicked() {
                act = Some(Act::Fit);
            }
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(half), None, &tx.t("stock.reset"), true).on_hover_text(tx.t("stock.resetTip")).clicked() {
                act = Some(Act::Reset);
            }
        });
        let mut through = false;
        if mode == "mill" {
            through = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(wd, 24.0)), None, &tx.t("stock.through"), plate.thick > 0.0)
                .on_hover_text(tx.t("stock.throughTip"))
                .clicked();
        }
        if let Some(t) = row(ui, &tx.t("stock.margin"), &tx.t("stock.marginTip"), |ui| num_in(ui, "stock-margin", jsmath::js_num(opts.margin), true)) {
            let v = parse_float(&t);
            if v.is_finite() && v >= 0.0 {
                opts.margin = v;
            }
            opts_changed = true;
        }
        let mark = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(wd, 24.0)), None, &format!("✓ {}", tx.t("stock.mark")), true)
            .on_hover_text(tx.t("stock.markTip"))
            .clicked();
        let mut undo = false;
        ui.horizontal(|ui| {
            undo = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(half), Some("undo"), &tx.t("stock.undo"), plate.undo.is_some() || plate.has_used())
                .on_hover_text(tx.t("stock.undoTip"))
                .clicked();
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(half), None, &tx.t("stock.new"), true).on_hover_text(tx.t("stock.newTip")).clicked() {
                act = Some(Act::New);
            }
        });
        hint(ui, &tx.t("stock.hint"));

        // Reststücke
        let all = remnants(st);
        let mine: Vec<Remnant> = all.iter().filter(|r| r.mode == mode).cloned().collect();
        let (mut pick, mut name) = PAGE.with(|p| {
            let p = p.borrow();
            (p.rem_pick.clone(), p.rem_name.clone())
        });
        if !mine.iter().any(|r| r.name == pick) {
            pick = mine.first().map(|r| r.name.clone()).unwrap_or_default();
        }
        let item = |r: &Remnant| {
            format!(
                "{} · {}",
                r.name,
                tx.tv("rem.item", &[("w", jsmath::js_num(r.w)), ("h", jsmath::js_num(r.h)), ("a", jsmath::to_fixed(free_area(r), 2))])
            )
        };
        row(ui, &tx.t("rem.list"), &tx.t("rem.tip"), |ui| {
            let shown = mine.iter().find(|r| r.name == pick).map(&item).unwrap_or_else(|| tx.t("rem.none"));
            crate::rpsect::combo("rem-list").width(150.0).selected_text(crate::rpsect::combo_text(shown)).show_ui(ui, |ui| {
                for r in &mine {
                    ui.selectable_value(&mut pick, r.name.clone(), item(r));
                }
            });
        });
        ui.horizontal(|ui| {
            let has = !mine.is_empty();
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(half), None, &tx.t("rem.load"), has).on_hover_text(tx.t("rem.loadTip")).clicked() {
                act = Some(Act::RemLoad(pick.clone()));
            }
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(half), None, &tx.t("rem.delete"), has).clicked() {
                act = Some(Act::RemDelete(pick.clone()));
            }
        });
        ui.horizontal(|ui| {
            let bw = 70.0;
            ui.add(egui::TextEdit::singleline(&mut name).char_limit(60).hint_text(tx.t("rem.namePh")).desired_width(ui.available_width() - bw - 8.0));
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(bw, 24.0)), None, &tx.t("rem.save"), true).on_hover_text(tx.t("rem.saveTip")).clicked() {
                act = Some(Act::RemSave(name.trim().to_string()));
            }
        });
        PAGE.with(|p| {
            let mut p = p.borrow_mut();
            p.rem_pick = pick;
            p.rem_name = name;
        });

        // ---- Änderungen
        if opts_changed {
            store_keys(self, &[(stockplate::KEY_OPTIONS, opts.to_text())]);
        }
        if !pose.is_empty() {
            let mut p = plate.clone();
            p.set_pose(&serde_json::Value::Object(pose));
            self.stock_store(&key, &p);
        }
        if let Some((w, h)) = resize {
            self.stock_ask(&plate, Act::Resize(w, h), "stock.confirmResize", mode);
        }
        if through {
            self.stock_through(&plate);
        }
        if mark {
            self.stock_mark(&plate, mode, &key);
        }
        if undo {
            let mut p = plate.clone();
            if p.undo_mark() {
                self.stock_store(&key, &p);
                self.log(self.tx.t("stock.undone"));
            } else if p.has_used() {
                PAGE.with(|pg| pg.borrow_mut().ask = Some((self.tx.t("stock.undoAllConfirm"), Act::UndoAll)));
            } else {
                self.log(self.tx.t("stock.undoNone"));
            }
        }
        if let Some(a) = act {
            match &a {
                Act::Fit => self.stock_ask(&plate, a.clone(), "stock.confirmResize", mode),
                Act::Reset | Act::New => self.stock_ask(&plate, a.clone(), "stock.confirmNew", mode),
                Act::RemSave(n) => {
                    if n.is_empty() {
                        self.log(self.tx.t("rem.needName"));
                    } else if all.iter().any(|r| &r.name == n && r.mode == mode) {
                        PAGE.with(|pg| pg.borrow_mut().ask = Some((self.tx.tv("rem.confirmReplace", &[("name", n.clone())]), a.clone())));
                    } else {
                        self.stock_do(a.clone(), mode);
                    }
                }
                Act::RemLoad(n) => {
                    if plate.has_used() {
                        PAGE.with(|pg| pg.borrow_mut().ask = Some((self.tx.tv("rem.confirmLoad", &[("name", n.clone())]), a.clone())));
                    } else {
                        self.stock_do(a.clone(), mode);
                    }
                }
                Act::RemDelete(n) => PAGE.with(|pg| pg.borrow_mut().ask = Some((self.tx.tv("rem.confirmDelete", &[("name", n.clone())]), a.clone()))),
                _ => {}
            }
        }
        self.stock_modal(ui.ctx(), mode);
    }

    /// Mit verbrauchter Fläche erst fragen, sonst gleich
    fn stock_ask(&mut self, plate: &Plate, a: Act, key: &str, mode: &str) {
        if plate.has_used() {
            let q = self.tx.t(key);
            PAGE.with(|pg| pg.borrow_mut().ask = Some((q, a)));
        } else {
            self.stock_do(a, mode);
        }
    }

    pub(crate) fn stock_modal(&mut self, ctx: &egui::Context, mode: &str) {
        let Some((q, a)) = PAGE.with(|p| p.borrow().ask.clone()) else { return };
        let mut done = None;
        egui::Modal::new(egui::Id::unique("stock-ask")).show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.add(egui::Label::new(q).wrap());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(self.tx.t("dlg.cancel")).clicked() {
                    done = Some(false);
                }
                if ui.button(self.tx.t("nat.yes")).clicked() {
                    done = Some(true);
                }
            });
        });
        if let Some(yes) = done {
            PAGE.with(|p| p.borrow_mut().ask = None);
            if yes {
                self.stock_do(a, mode);
            }
        }
    }

    /// Eine Handlung ausführen (wie die Knöpfe in stockw.rs nach dem confirm)
    fn stock_do(&mut self, a: Act, mode: &str) {
        let st = Settings::load();
        let (bed, bed_mm) = (self.project.active, self.project.bed);
        let key = stockplate::key(mode, bed);
        let Some(plate) = Plate::load(&st, mode, bed, bed_mm) else { return };
        let resized = |tx: &crate::texts::Texts, p: &Plate| tx.tv("stock.resized", &[("w", jsmath::js_num(p.w)), ("h", jsmath::js_num(p.h))]);
        match a {
            Act::Resize(w, h) => {
                if let Some(p) = plate.new_own(w, h) {
                    self.stock_store(&key, &p);
                    let t = resized(&self.tx, &p);
                    self.log(t);
                }
            }
            Act::Fit => {
                let free: Vec<Value> = crate::costwin::front(&self.project).into_iter().filter(|s| !crate::shapes::truthy(s.get("keepOut"))).collect();
                let Some(b) = crate::shapes::group_bounds(&free) else {
                    self.log(self.tx.t("gcw.noObjects"));
                    return;
                };
                let mm = |v: f64| jsmath::js_round((v / MM) * 100.0) / 100.0;
                let (x, y) = (mm(b.min_x), mm(b.min_y));
                let (w, h) = (mm(b.max_x) - x, mm(b.max_y) - y);
                if !(w > 0.0 && h > 0.0) {
                    return;
                }
                if let Some(mut p) = plate.new_own(jsmath::js_round(w * 100.0) / 100.0, jsmath::js_round(h * 100.0) / 100.0) {
                    p.set_pose(&json!({ "x": x, "y": y }));
                    self.stock_store(&key, &p);
                    let t = resized(&self.tx, &p);
                    self.log(t);
                }
            }
            Act::Reset => {
                let w = if bed_mm[0].is_nan() || bed_mm[0] == 0.0 { 300.0 } else { bed_mm[0] };
                let h = if bed_mm[1].is_nan() || bed_mm[1] == 0.0 { 300.0 } else { bed_mm[1] };
                if let Some(p) = Plate::blank(w, h) {
                    self.stock_store(&key, &p);
                    let t = resized(&self.tx, &p);
                    self.log(t);
                }
            }
            Act::UndoAll | Act::New => {
                if let Some(p) = plate.new_plate(None) {
                    self.stock_store(&key, &p);
                    self.log(self.tx.t("stock.newDone"));
                }
            }
            Act::RemSave(name) => {
                let mut r = json!({ "name": name, "mode": mode });
                for (k, v) in plate.snapshot().as_object().into_iter().flatten() {
                    r[k] = v.clone();
                }
                r["date"] = json!(now_iso());
                match put_remnant(&remnants(&st), &r, &date_ok, &locale_cmp) {
                    Some(next) => {
                        store_keys(self, &[(stockplate::REM_KEY, to_json(&next))]);
                        PAGE.with(|p| {
                            let mut p = p.borrow_mut();
                            p.rem_name.clear();
                            p.rem_pick = name.clone();
                        });
                        self.log(self.tx.tv("rem.saved", &[("name", name)]));
                    }
                    None => self.log(self.tx.t("rem.full")),
                }
            }
            Act::RemLoad(name) => {
                let Some(r) = remnants(&st).into_iter().find(|r| r.name == name && r.mode == mode) else { return };
                let d: Value = serde_json::from_str(&r.to_json()).unwrap_or(Value::Null);
                match plate.load_snapshot(&d, &name, &now_iso()) {
                    Some(p) => {
                        self.stock_store(&key, &p);
                        self.log(self.tx.tv("rem.loaded", &[("name", name), ("w", jsmath::js_num(r.w)), ("h", jsmath::js_num(r.h)), ("p", fixed1(r.percent))]));
                    }
                    None => self.log(self.tx.tv("rem.bad", &[("name", name)])),
                }
            }
            Act::PierceReset => {
                let p = stockplate::Pierces::load(&st).reset(&now_iso());
                store_keys(self, &[(stockplate::PIERCE_KEY, p.to_text())]);
            }
            Act::RemDelete(name) => {
                let next = drop_remnant(&remnants(&st), &name, mode);
                store_keys(self, &[(stockplate::REM_KEY, to_json(&next))]);
                self.log(self.tx.tv("rem.deleted", &[("name", name)]));
            }
        }
    }

    /// „Auswahl: Tiefe = Dicke“
    fn stock_through(&mut self, plate: &Plate) {
        let thick = plate.thick;
        if !(thick > 0.0) {
            return;
        }
        let ok = |s: &Value| !crate::shapes::truthy(s.get("keepOut")) && s.get("type").and_then(Value::as_str) != Some("image");
        let n = self.ed.selected(&self.project).into_iter().filter(|s| ok(s)).count();
        if n == 0 {
            self.log(self.tx.t("stock.throughSelect"));
            return;
        }
        crate::edit::Editor::change(&mut self.ed, &mut self.project, |shapes, sel, _| {
            for &i in sel.iter() {
                if let Some(s) = shapes.get_mut(i).filter(|s| ok(s)) {
                    s["millingDepth"] = crate::rpanel::jn(-thick);
                }
            }
        });
        self.refresh(false);
        let t = self.tx.tv("stock.throughDone", &[("n", n.to_string()), ("t", jsmath::js_num(thick))]);
        self.log(t);
    }

    /// Schnittbreite fürs Eintragen (cutWidthFor): größtes Werkzeug bzw. größter Spalt der Zeichnung
    pub(crate) fn stock_width(&self, mode: &str) -> f64 {
        let front = crate::costwin::front(&self.project);
        let st = Settings::load();
        let job = Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None };
        let l = job.libraries();
        let id_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let find = |list: &[Value], active: Option<usize>, id: &str| -> Option<Value> {
            list.iter().find(|x| !id.is_empty() && id_of(x, "id") == id).or_else(|| active.and_then(|i| list.get(i))).cloned()
        };
        let num = |v: Option<&Value>| v.and_then(Value::as_f64).unwrap_or(0.0);
        let (per, all): (Vec<f64>, Vec<f64>) = if mode == "plasma" {
            (front.iter().map(|s| num(find(&l.cuts, l.cut, &id_of(s, "plasmaCutId")).as_ref().and_then(|c| c.get("kerf")))).collect(), l.cuts.iter().map(|c| num(c.get("kerf"))).collect())
        } else {
            (front.iter().map(|s| num(find(&l.tools, l.tool, &id_of(s, "toolId")).as_ref().and_then(|t| t.get("diameter")))).collect(), l.tools.iter().map(|t| num(t.get("diameter"))).collect())
        };
        cut_width(mode, &per, &all)
    }

    /// „Zeichnung als geschnitten eintragen“: G-Code der Zeichnung (ohne Steuerungs-Anpassung) auf die Platte
    fn stock_mark(&mut self, plate: &Plate, mode: &str, key: &str) {
        let front = crate::costwin::front(&self.project);
        if front.is_empty() {
            self.log(self.tx.t("gcw.noObjects"));
            return;
        }
        let st = Settings::load();
        let job = Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None };
        let made = match job.make() {
            Ok(m) => m,
            Err(r) => {
                self.log(r.what(&self.tx));
                return;
            }
        };
        let Some(g) = made.gcode else {
            self.log(made.none);
            return;
        };
        let width = self.stock_width(mode);
        let mut p = plate.clone();
        let added = p.mark(&g, &self.tx.t("stock.designLabel"), width, None, mode, &now_iso());
        self.stock_store(key, &p);
        let t = self.tx.tv("stock.marked", &[("p", fixed1(added)), ("total", fixed1(p.percent()))]);
        self.log(t);
    }

    /// Nach pierces_ui: fragen bzw. speichern, und das Nachfrage-Fenster
    pub(crate) fn rp_pierces_apply(&mut self, ui: &mut egui::Ui, out: PierceOut) {
        if let Some(q) = out.ask {
            PAGE.with(|pg| pg.borrow_mut().ask = Some((q, Act::PierceReset)));
        }
        if let Some(t) = out.write {
            store_keys(self, &[(stockplate::PIERCE_KEY, t)]);
        }
        self.stock_modal(ui.ctx(), "plasma");
    }
}

/// Was die Zeile des Einstich-Zählers will: fragen (Zurücksetzen) oder einen neuen Stand speichern
#[derive(Default)]
pub struct PierceOut {
    ask: Option<String>,
    write: Option<String>,
}

/// Einstiche seit dem Düsenwechsel (Plasma-Einstellungen): Anzahl, „Zurücksetzen“, „Erinnern ab“ (pierceCount.ts)
pub(crate) fn pierces_ui(ui: &mut egui::Ui, tx: &crate::texts::Texts) -> PierceOut {
    let p = stockplate::Pierces::load(&Settings::load());
    let mut out = PierceOut::default();
    let warn = p.limit > 0.0 && p.count >= p.limit;
    row(ui, &tx.t("pierce.label"), &tx.t("pierce.tip"), |ui| {
        if ui.button(tx.t("pierce.reset")).clicked() {
            out.ask = Some(tx.tv("pierce.confirm", &[("n", jsmath::js_num(p.count))]));
        }
        let c = RichText::new(jsmath::js_num(p.count)).font(theme::font(10.0, W::Bold));
        ui.label(if warn { c.color(crate::theme::WARNING) } else { c });
    });
    if let Some(t) = row(ui, &tx.t("pierce.limit"), &tx.t("pierce.limitTip"), |ui| num_in(ui, "pierce-limit", jsmath::js_num(p.limit), true)) {
        let next = p.with_limit(parse_float(&t));
        if next != p {
            out.write = Some(next.to_text());
        }
    }
    out
}
