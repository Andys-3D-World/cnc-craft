//! TESTKARTE ABLESEN – Fenster wie src-ui/tcw.rs, Ablauf wie src-ui/tcreadh.rs: bestes Feld je Bereich anklicken, Werte als
//! eigene Laser-Vorlage speichern, Schnittbreite und Versatz hin/zurück nach Rückfrage in die Laser-Einstellungen (die
//! Schnittbreite auch in Box, Trennwände und Vogelhaus). Alles kommt aus den Formen der Karte (`cardCell`,
//! `laserOverride`), gelesen und beschriftet von core/src/tcread.rs. Gespeichert wird nur in der Datei des Probestücks;
//! an die Maschine geht nichts.
use crate::jsmath::js_num;
use crate::libpresets::{new_own_id, own_add, own_key, own_list};
use crate::pagelook::{self, Tone};
use crate::rpanel::store_keys;
use crate::settings::Settings;
use crate::tcread::{self, ReadCell};
use crate::texts::Texts;
use crate::theme::{self, ACCENT, BORDER, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, Color32, RichText, Stroke};
use serde_json::{json, Value};
use std::cell::Cell;

const CARD: &str = "testCard";

thread_local! {
    /// liegt eine Karte auf dem Bett (Knopf „Letzte Karte ablesen“ im Generator)? – und wurde er gedrückt?
    static HAS_OLD: Cell<bool> = const { Cell::new(false) };
    /// Stand der Formen und Bett, für die HAS_OLD gilt
    static SEEN: Cell<(u64, usize)> = const { Cell::new((0, 0)) };
    static WANT: Cell<bool> = const { Cell::new(false) };
}

/// Knopf „Letzte Karte ablesen“ im Fenster der Testkarte (nur wenn eine auf dem Bett liegt, tc-read in tc.rs)
pub fn button(ui: &mut egui::Ui, tx: &Texts) {
    if HAS_OLD.with(Cell::get) {
        ui.label("");
        if pagelook::button(ui, &tx.t("tcard.readButton"), false, false, true).clicked() {
            WANT.with(|w| w.set(true));
        }
        ui.end_row();
    }
}

/// Gewählte Felder: (Schlüssel, Nummer). Schlüssel = Zeile bei „je Zeile“, sonst 0 (pick_cell in tcw.rs)
#[derive(Default, Clone)]
struct Pick(Vec<(f64, usize)>);

impl Pick {
    fn click(&mut self, cells: &[ReadCell], i: usize, per_row: bool) {
        let key = if per_row { cells[i].r } else { 0.0 };
        match self.0.iter().position(|(k, _)| *k == key) {
            Some(p) if self.0[p].1 == i => {
                self.0.remove(p);
            }
            Some(p) => self.0[p].1 = i,
            None => self.0.push((key, i)),
        }
    }
    fn cells(&self, cells: &[ReadCell]) -> Vec<ReadCell> {
        self.0.iter().filter_map(|&(_, i)| cells.get(i).cloned()).collect()
    }
}

/// ein Bereich des Fensters: Felder, Wahl, schon übernommen?
#[derive(Default)]
struct Sect {
    cells: Vec<ReadCell>,
    pick: Pick,
    done: bool,
}

pub struct CardRead {
    material: String,
    thickness: String,
    engrave: Sect,
    interval: Sect,
    cut: Sect,
    kerf: Sect,
    scan: Sect,
    /// Rückfrage: Text und was danach gespeichert wird
    ask: Option<(String, Take)>,
}

#[derive(Clone, Debug, PartialEq)]
enum Take {
    Kerf(f64),
    Scan(Vec<(f64, f64)>),
}

impl CardRead {
    /// `shapes`: die Formen der Karte, `settings`: Werte des Laufs (Material, Dicke)
    pub fn new(shapes: &[Value], settings: &Value) -> CardRead {
        let sect = |p: &str, keep: fn(&ReadCell) -> bool| Sect { cells: tcread::read_cells(shapes, p).into_iter().filter(|c| keep(c)).collect(), ..Default::default() };
        let m: String = settings["material"].as_str().unwrap_or("").chars().take(60).collect();
        CardRead {
            material: m,
            // in der gewählten Einheit wie das Feld (bei Zoll Zoll), th() rechnet zurück in mm
            thickness: crate::unitfld::to_field(&js_num(settings["thickness"].as_f64().filter(|v| v.is_finite()).unwrap_or(0.0))),
            engrave: sect("engrave", |_| true),
            interval: sect("interval", |_| true),
            cut: sect("cut", |_| true),
            kerf: sect("kerf", |c| c.v.is_some()),
            scan: sect("scan", |c| c.scan_mm.is_some()),
            ask: None,
        }
    }
    fn th(&self) -> f64 {
        // das Feld zeigt die gewählte Einheit: bei Zoll in Zoll getippt (unitfld.rs), gerechnet wird in mm
        let v = if crate::unitfld::inch() { crate::units::parse_len(&serde_json::json!(self.thickness), true) } else { crate::rpanel::parse_float(&self.thickness) };
        if v.is_finite() && v >= 0.0 {
            v
        } else {
            0.0
        }
    }
    fn empty(&self) -> bool {
        [&self.engrave, &self.cut, &self.kerf, &self.scan].iter().all(|s| s.cells.is_empty())
    }
}

/// Vorlage aus einem Feld (presetFromCell – gleiche Reihenfolge der Felder): Name und Werte
fn preset(panel: &str, cell: &ReadCell, interval: Option<&ReadCell>, material: &str, th: f64, tx: &Texts) -> (String, Value) {
    let u = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let name = String::from_utf16_lossy(&tcread::preset_name(&u(material), th, &u(&tx.t(&format!("tcard.kind.{panel}"))), cell));
    let data = json!({
        "name": name, "mode": if panel == "engrave" { "fill" } else { "line" },
        "power": cell.power, "speed": cell.speed, "fillPower": cell.power, "fillSpeed": cell.speed,
        "passes": 1, "interval": tcread::preset_interval(cell, interval), "angle": 0, "air": cell.air, "leadIn": 0,
        "material": String::from_utf16_lossy(&tcread::preset_material(&u(material))), "thickness": th, "notes": tx.t("tcard.presetNote"),
    });
    (name, data)
}

/// withKerf (src/testCard.ts): Schnittbreite in die gespeicherten Werte eines Generators; nested = Werte je Variante
pub fn with_kerf(raw: &str, kerf: f64, nested: &[&str]) -> String {
    let mut s = serde_json::from_str::<Value>(raw).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
    if nested.is_empty() {
        s["kerf"] = json!(kerf);
    }
    for k in nested {
        if !s[*k].is_object() {
            s[*k] = json!({});
        }
        s[*k]["kerf"] = json!(kerf);
    }
    s.to_string()
}

/// Tabelle zum Anklicken: Zeilen in der Reihenfolge ihres ersten Felds, Kopf vom ersten Feld; true = etwas gewählt
fn table(ui: &mut egui::Ui, s: &mut Sect, kind: &str, per_row: bool) -> bool {
    let mut rows: Vec<f64> = vec![];
    for c in &s.cells {
        if !rows.contains(&c.r) {
            rows.push(c.r);
        }
    }
    let mut hit = None;
    for r in rows {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            for (n, (i, c)) in s.cells.iter().enumerate().filter(|(_, c)| c.r == r).enumerate() {
                let (text, head, tint) = tcread::label(kind, c);
                if n == 0 && !head.is_empty() {
                    ui.add_sized([46.0, 22.0], egui::Label::new(RichText::new(head).font(theme::font(9.2, W::Regular)).color(MUTED)));
                }
                let on = s.pick.0.iter().any(|&(_, j)| j == i);
                let a = tint.parse::<f32>().unwrap_or(0.3).clamp(0.0, 1.0);
                let b = egui::Button::new(RichText::new(text).font(theme::font(9.4, W::Semi)).color(if a > 0.55 { Color32::WHITE } else { TEXT }))
                    .fill(Color32::from_rgb(0x8a, 0x5a, 0x2e).gamma_multiply(a))
                    .stroke(if on { Stroke::new(2.0, ACCENT) } else { Stroke::new(1.0, BORDER) })
                    .min_size(egui::vec2(40.0, 22.0));
                if ui.add(b).clicked() {
                    hit = Some(i);
                }
            }
        });
    }
    let Some(i) = hit else { return false };
    s.pick.click(&s.cells, i, per_row);
    s.done = false;
    true
}

fn title(ui: &mut egui::Ui, tx: &Texts, panel: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(tx.t(&format!("tcard.p.{panel}"))).font(theme::font(11.0, W::Semi)).color(TEXT));
}
fn note(ui: &mut egui::Ui, s: String) {
    ui.add(egui::Label::new(RichText::new(s).font(theme::font(9.6, W::Regular)).color(MUTED)).wrap());
}

enum Act {
    Save(String, Value),
    Take(Take),
    Close,
}

impl App {
    /// Formen und Werte der Karte mit dieser Lauf-Kennung
    fn card_open(&mut self, id: &Value, settings: &Value) {
        let shapes: Vec<Value> = self.project.shapes().iter().filter(|s| &s["gen"]["id"] == id).cloned().collect();
        self.rest.card = Some(CardRead::new(&shapes, settings));
    }
    /// Befehl „Testkarte ablesen“ (testCardRead in edcmd.rs): die Karte in der Auswahl
    pub(crate) fn card_read_selected(&mut self) {
        let sel = self.ed.selected(&self.project);
        let Some(run) = crate::genedit::run_in(&sel).filter(|g| g["type"] == CARD) else { return };
        self.card_open(&run["id"], &run["s"]);
    }
    pub(crate) fn card_run_selected(&self) -> bool {
        crate::genedit::run_in(&self.ed.selected(&self.project)).is_some_and(|g| g["type"] == CARD)
    }

    pub(crate) fn card_read_window(&mut self, ctx: &egui::Context) {
        // Knopf im Generator: die zuletzt erstellte Karte auf diesem Bett (tc_latest_card)
        let last = || self.project.shapes().iter().rev().find(|s| s["gen"]["type"] == CARD);
        let now = (self.project.beds.rev(), self.project.active);
        if SEEN.with(|s| s.replace(now)) != now {
            HAS_OLD.with(|h| h.set(last().is_some()));
        }
        if WANT.with(|w| w.replace(false)) {
            if let Some((id, s)) = last().map(|s| (s["gen"]["id"].clone(), s["gen"]["s"].clone())) {
                self.card_open(&id, &s);
            }
        }
        let Some(mut w) = self.rest.card.take() else { return };
        let mut acts = Vec::new();
        let mut open = true;
        let tx = &self.tx;
        let asking = w.ask.is_some();
        let max_h = (crate::theme::room(ctx).height() - 120.0).max(240.0);
        crate::theme::window(tx.t("tcard.readTitle")).id(egui::Id::unique("nat-card-read")).open(&mut open).collapsible(false).resizable(false).default_width(640.0).show(ctx, |ui| {
            ui.set_width(640.0);
            egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                note(ui, tx.t("tcard.readDesc"));
                ui.horizontal(|ui| {
                    ui.label(tx.t("tcard.material"));
                    ui.add(crate::theme::line(&mut w.material).char_limit(60).desired_width(200.0));
                    ui.label(tx.t("tcard.thickness"));
                    ui.add(crate::theme::line(&mut w.thickness).desired_width(50.0));
                    ui.label(crate::unitfld::unit());
                });
                let th = w.th();
                for panel in ["engrave", "cut"] {
                    let s = if panel == "engrave" { &mut w.engrave } else { &mut w.cut };
                    if s.cells.is_empty() {
                        continue;
                    }
                    title(ui, tx, panel);
                    table(ui, s, "grid", false);
                    let mut iv = None;
                    if panel == "engrave" && !w.interval.cells.is_empty() {
                        note(ui, tx.t("tcard.pickInterval"));
                        if table(ui, &mut w.interval, "interval", false) {
                            s.done = false;
                        }
                        iv = w.interval.pick.cells(&w.interval.cells).into_iter().next();
                    }
                    ui.add_space(4.0);
                    let t = if s.done { format!("✔ {}", tx.t("tcard.savedShort")) } else { tx.t("tcard.saveBest") };
                    if pagelook::button(ui, &t, false, false, !s.done && !s.pick.0.is_empty()).clicked() {
                        if let Some(c) = s.pick.cells(&s.cells).first() {
                            let (name, data) = preset(panel, c, iv.as_ref(), &w.material, th, tx);
                            acts.push(Act::Save(name, data));
                            s.done = true;
                        }
                    }
                }
                for panel in ["kerf", "scan"] {
                    let per_row = panel == "scan";
                    let s = if per_row { &mut w.scan } else { &mut w.kerf };
                    if s.cells.is_empty() {
                        continue;
                    }
                    title(ui, tx, panel);
                    table(ui, s, panel, per_row);
                    ui.add_space(4.0);
                    let t = format!("✔ {}", tx.t(if per_row { "tcard.useScan" } else { "tcard.useKerf" }));
                    if pagelook::button(ui, &t, false, false, !s.done && !s.pick.0.is_empty()).clicked() {
                        let p = s.pick.cells(&s.cells);
                        if per_row {
                            let points: Vec<(f64, f64)> = p.iter().filter_map(|c| Some((c.speed, c.scan_mm?))).collect();
                            if !points.is_empty() {
                                let q = tx.tv("tcard.confirmScan", &[("list", tcread::format_scan_text(&points))]);
                                w.ask = Some((q, Take::Scan(points)));
                            }
                        } else if let Some(k) = p.first().and_then(|c| c.v) {
                            w.ask = Some((tx.tv("tcard.confirmKerf", &[("k", js_num(k))]), Take::Kerf(k)));
                        }
                    }
                }
                if w.empty() {
                    note(ui, tx.t("tcard.nothing"));
                }
                ui.add_space(8.0);
                ui.collapsing(tx.t("tcard.helpTitle"), |ui| {
                    for i in 1..=6 {
                        note(ui, format!("• {}", tx.t(&format!("tcard.help.{i}"))));
                    }
                });
                ui.add_space(6.0);
                if pagelook::button(ui, &tx.t("tcard.close"), true, false, true).clicked() {
                    acts.push(Act::Close);
                }
            });
        });
        if let Some((q, take)) = w.ask.clone().filter(|_| asking) {
            let yes = pagelook::modal(ctx, "card-take", 400.0, |ui| {
                ui.add(egui::Label::new(q).wrap());
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if pagelook::button_tone(ui, &tx.t("nat.yes"), Tone::Primary, true).clicked() {
                        return Some(true);
                    }
                    (pagelook::button(ui, &tx.t("dlg.cancel"), false, false, true).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape))).then_some(false)
                })
                .inner
            });
            if let Some(yes) = yes {
                w.ask = None;
                if yes {
                    match take {
                        Take::Kerf(_) => w.kerf.done = true,
                        Take::Scan(_) => w.scan.done = true,
                    }
                    acts.push(Act::Take(take));
                }
            }
        }
        if !open || (!asking && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            acts.push(Act::Close);
        }
        if !acts.iter().any(|a| matches!(a, Act::Close)) {
            self.rest.card = Some(w);
        }
        for a in acts {
            match a {
                Act::Save(name, data) => {
                    let key = own_key("laser");
                    let mut list = own_list(&Settings::load().json(&key).unwrap_or(Value::Null));
                    own_add(&mut list, &name, &data, new_own_id());
                    store_keys(self, &[(&key, Value::Array(list).to_string())]);
                    self.log(self.tx.tv("tcard.saved", &[("name", name)]));
                }
                Act::Take(Take::Kerf(k)) => {
                    let w = crate::machprof::laser_set_writes(&Settings::load(), &self.tx, json!({ "kerf": k }));
                    store_keys(self, &w);
                    self.gens.set_kerf(k);
                    self.log(self.tx.tv("tcard.kerfSaved", &[("k", js_num(k))]));
                }
                Act::Take(Take::Scan(points)) => {
                    let list: Vec<Value> = points.iter().map(|(s, m)| json!({ "speed": s, "mm": m })).collect();
                    let w = crate::machprof::laser_set_writes(&Settings::load(), &self.tx, json!({ "scanOffsets": list }));
                    store_keys(self, &w);
                    self.log(self.tx.tv("tcard.scanSaved", &[("list", tcread::format_scan_text(&points))]));
                }
                Act::Close => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gens::test_card;

    fn card() -> Vec<Value> {
        let tx = Texts::new("de");
        let o = test_card::defaults();
        let c = test_card::card(&o, false, &tx).unwrap();
        test_card::card_shapes(&o, &c, &tx).into_iter().map(|s| Value::Object(s.extra)).collect()
    }

    /// Zoll gewählt (Issue #29): die Dicke steht in Zoll im Feld, gerechnet wird weiter in mm
    #[test]
    fn thickness_in_inches() {
        crate::unitfld::set(true);
        let mut w = CardRead::new(&card(), &json!({ "material": "Pappel", "thickness": 12.7 }));
        let (shown, mm) = (w.thickness.clone(), w.th());
        w.thickness = "1/4".into();
        let quarter = w.th();
        crate::unitfld::set(false);
        assert_eq!((shown.as_str(), mm, quarter), ("0.5", 12.7, 6.35));
    }

    /// Formen der eigenen Karte → Felder → Vorlage, Schnittbreite, Versatz
    #[test]
    fn reads_the_card_it_made() {
        let tx = Texts::new("de");
        let mut w = CardRead::new(&card(), &json!({ "material": "Pappel", "thickness": 3 }));
        assert!(!w.empty() && !w.engrave.cells.is_empty() && !w.kerf.cells.is_empty() && !w.scan.cells.is_empty());
        w.engrave.pick.click(&w.engrave.cells, 2, false);
        w.engrave.pick.click(&w.engrave.cells, 4, false);
        let c = w.engrave.pick.cells(&w.engrave.cells);
        assert_eq!(c.len(), 1);
        let (name, d) = preset("engrave", &c[0], None, &w.material, w.th(), &tx);
        assert_eq!(name, format!("Pappel 3 mm Gravur {} % {} mm/min", js_num(c[0].power), js_num(c[0].speed)));
        assert_eq!((d["mode"].as_str(), d["power"].as_f64(), d["speed"].as_f64()), (Some("fill"), Some(c[0].power), Some(c[0].speed)));
        let mut list = vec![];
        own_add(&mut list, &name, &d, "o1".into());
        assert_eq!(list[0]["data"]["interval"], d["interval"]);
        // Versatz: je Reihe ein Feld; nochmal anklicken nimmt es weg
        let rows: std::collections::BTreeSet<u64> = w.scan.cells.iter().map(|c| c.r as u64).collect();
        for r in &rows {
            let i = w.scan.cells.iter().position(|c| c.r as u64 == *r).unwrap();
            w.scan.pick.click(&w.scan.cells, i, true);
        }
        assert_eq!(w.scan.pick.0.len(), rows.len());
        let first = w.scan.pick.0[0].1;
        w.scan.pick.click(&w.scan.cells, first, true);
        assert_eq!(w.scan.pick.0.len(), rows.len() - 1);
    }

    #[test]
    fn kerf_into_generators_like_with_kerf() {
        assert_eq!(with_kerf(r#"{"w":5,"kerf":0.1}"#, 0.2, &[]), r#"{"w":5,"kerf":0.2}"#);
        assert_eq!(with_kerf("kaputt", 0.2, &["nest", "ornament"]), r#"{"nest":{"kerf":0.2},"ornament":{"kerf":0.2}}"#);
        let mut g = crate::gens::GenWin::new(|_| None);
        g.set_kerf(0.23);
        for k in ["cnc_craft_box", "cnc_craft_divider", "cnc_craft_birdhouse"] {
            let t = &g.stored.iter().find(|(x, _)| *x == k).unwrap().1;
            assert!(t.contains("0.23"), "{k}: {t}");
        }
    }

    #[test]
    fn laser_settings_take_kerf_and_scan() {
        let tx = Texts::new("de");
        let st = Settings::from_map([("cnc_craft_laser_settings".to_string(), r#"{"sMax":255}"#.to_string()), ("cnc_craft_laser_layers".to_string(), r#"[{"id":"q","name":"x","power":20}]"#.to_string())].into());
        let get = |p: Value| -> Value { serde_json::from_str(&crate::machprof::laser_set_writes(&st, &tx, p).into_iter().find(|(k, _)| *k == "cnc_craft_laser_settings").unwrap().1).unwrap() };
        let k = get(json!({ "kerf": 0.15 }));
        assert_eq!((k["kerf"].as_f64(), k["sMax"].as_f64()), (Some(0.15), Some(255.0)));
        let s = get(json!({ "scanOffsets": [{ "speed": 3000, "mm": 0.1 }] }));
        assert_eq!(s["scanOffsets"][0]["mm"].as_f64(), Some(0.1));
    }
}
