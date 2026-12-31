//! BETTEN VERWALTEN wie src-ui/bedst.rs: Namen im Reiter ändern (Doppelklick), Bett löschen (mit Frage, wenn Teile darauf
//! liegen), Material-Platte des Bettes wieder frei machen, und kein Wechsel zu einem Bett mit anderem Maschinen-Typ,
//! während ein Auftrag läuft – das würde Einstellungen mitten im Auftrag umstellen. Passt der Typ des Bettes nicht zur
//! verbundenen Maschine, sagt es die Konsole.
use crate::natstore::Store;
use crate::rpanel::store_keys;
use crate::settings::Settings;
use crate::stockplate::{self, Plate};
use crate::theme::{self, TEXT, W};
use crate::{bedgrid, project, App};
use eframe::egui::{self, vec2, Key, Rect, RichText};
use serde_json::{json, Value};

const MAX_NAME: usize = 40;

#[derive(Default)]
pub struct BedTools {
    /// Name wird gerade geändert: Bett, Text, Feld schon aktiv
    rename: Option<(usize, String, bool)>,
    ask: Option<Ask>,
    /// Maschinen-Typ, mit dem die Maschine verbunden wurde (connectedMode)
    conn_mode: Option<String>,
    /// Platte des gezeigten Bettes benutzt? (Schlüssel, Stand der eigenen Datei, Antwort)
    used: Option<(String, u64, bool)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Delete(usize, usize),
    Plate,
}

/// Name aus dem Feld: ohne Rand, höchstens 40 Zeichen; der Standard-Name zählt als „kein eigener“
pub fn clean_name(text: &str, default: &str) -> String {
    let v: String = text.chars().take(MAX_NAME).collect::<String>().trim().to_string();
    if v == default {
        String::new()
    } else {
        v
    }
}

/// Bett i hat eine eigene Platte oder eine, von der schon etwas verbraucht ist (gleich für welche Maschinen-Art)
pub fn has_plate(st: &Settings, i: usize, bed: [f64; 2]) -> bool {
    project::MODES.iter().any(|m| st.get(&stockplate::key(m, i)).is_some_and(|t| !t.is_empty()) && Plate::load(st, m, i, bed).is_some_and(|p| p.own || p.has_used()))
}

/// Platten eines Bettes, je Maschinen-Art so, wie sie gespeichert sind
pub type PlateTexts = Vec<(&'static str, String)>;

/// Bett i von n wurde gelöscht: die Platten der Betten dahinter rücken eine Stelle nach vorn (removeStockBed). Werte der
/// App bleiben stehen; wo sie sonst durchscheinen würden, steht ein leerer Text (= ganze Platte frei). Gibt die Platten
/// des gelöschten Bettes her
pub fn shift_plates(app: &Settings, own: &mut Store, i: usize, n: usize) -> PlateTexts {
    let mut all = app.clone();
    all.overlay(own);
    let now = |m: &str, b: usize| all.get(&stockplate::key(m, b)).filter(|v| !v.is_empty());
    for m in project::MODES {
        for b in i..n {
            put_plate(app, own, m, b, if b + 1 < n { now(m, b + 1) } else { None });
        }
    }
    project::MODES.into_iter().filter_map(|m| Some((m, now(m, i)?))).collect()
}
/// Umkehrung: ein Bett kommt an Stelle i zurück, n Betten waren da
pub fn unshift_plates(app: &Settings, own: &mut Store, i: usize, n: usize, plates: &PlateTexts) {
    let mut all = app.clone();
    all.overlay(own);
    let now = |m: &str, b: usize| all.get(&stockplate::key(m, b)).filter(|v| !v.is_empty());
    for m in project::MODES {
        put_plate(app, own, m, i, plates.iter().find(|p| p.0 == m).map(|p| p.1.clone()));
        for b in i..n {
            put_plate(app, own, m, b + 1, now(m, b));
        }
    }
}
fn put_plate(app: &Settings, own: &mut Store, mode: &str, bed: usize, text: Option<String>) {
    let k = stockplate::key(mode, bed);
    match text {
        Some(v) => own.set(&k, v),
        None if app.get(&k).is_some() => own.set(&k, String::new()),
        None => own.remove(&k),
    }
}

impl App {
    /// einmal je Bild: Typ der verbundenen Maschine merken, offene Fragen zeigen
    pub(crate) fn bed_frame(&mut self, ctx: &egui::Context) {
        if !self.link.connected() {
            self.beds.conn_mode = None;
        } else if self.beds.conn_mode.is_none() {
            self.beds.conn_mode = Some(self.cur_mode());
        }
        self.bed_ask_window(ctx);
    }

    /// Wechsel zu Bett i würde mitten im Auftrag den Maschinen-Typ ändern (dann steht der Grund in der Konsole)
    pub(crate) fn bed_blocked(&mut self, i: usize) -> bool {
        let m = self.project.machine_mode(i).to_string();
        let running = self.link.has_job() || self.plot.sending();
        if m == self.cur_mode() || !running {
            return false;
        }
        self.log(self.tx.tv("bed.switchBlocked", &[("name", self.bed_label(i)), ("mode", self.tx.t(&format!("mode.{m}")))]));
        true
    }

    /// nach einem Wechsel: passt das Bett nicht zur verbundenen Maschine, sagen (take_mode)
    pub(crate) fn bed_fit_note(&mut self) {
        let m = self.cur_mode();
        let Some(c) = self.beds.conn_mode.clone().filter(|c| *c != m && self.project.beds.len() > 1) else { return };
        let mode = |m: &str| self.tx.t(&format!("mode.{m}"));
        self.log(self.tx.tv("bed.machineOther", &[("name", self.bed_label(self.project.active)), ("mode", mode(&m)), ("machine", mode(&c))]));
    }

    /// Hat die Platte des gezeigten Bettes verbrauchte Fläche? (hasUsedArea)
    pub(crate) fn bed_plate_used(&mut self) -> bool {
        let key = stockplate::key(&self.cur_mode(), self.project.active);
        let rev = crate::natstore::rev();
        if let Some((_, _, u)) = self.beds.used.as_ref().filter(|(k, r, _)| *k == key && *r == rev) {
            return *u;
        }
        let u = Plate::load(&Settings::load(), &self.cur_mode(), self.project.active, self.project.bed).is_some_and(|p| p.has_used());
        self.beds.used = Some((key, rev, u));
        u
    }

    pub(crate) fn bed_renaming(&self, i: usize) -> bool {
        self.beds.rename.as_ref().is_some_and(|r| r.0 == i)
    }
    pub(crate) fn bed_rename_start(&mut self, i: usize) {
        self.beds.rename = Some((i, self.bed_label(i), false));
    }
    /// Feld statt des Reiters: Enter oder Verlassen übernimmt, Escape nicht
    pub(crate) fn bed_rename_field(&mut self, ui: &mut egui::Ui, r: Rect) {
        let Some((i, mut text, started)) = self.beds.rename.take() else { return };
        let id = egui::Id::unique("bed-rename");
        let edit = crate::theme::line(&mut text).id(id).char_limit(MAX_NAME).font(theme::font(10.14, W::Regular)).text_color(TEXT).margin(vec2(6.0, 2.0));
        let resp = ui.put(r, edit);
        if !started {
            resp.request_focus();
            let mut st = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()));
            st.cursor.set_char_range(Some(all));
            st.store(ui.ctx(), id);
        } else if ui.input(|x| x.key_pressed(Key::Escape)) {
            return;
        } else if resp.lost_focus() || !resp.has_focus() {
            let default = self.tx.tv("bed.name", &[("n", (i + 1).to_string())]);
            let name = clean_name(&text, &default);
            if i < self.project.beds.len() && name != self.project.infos()[i].name {
                self.project.set_bed_field(i, "name", Some(json!(name)));
            }
            return;
        }
        self.beds.rename = Some((i, text, true));
    }

    /// Papierkorb: das gezeigte Bett löschen
    pub(crate) fn bed_delete(&mut self) {
        let (i, n) = (self.project.active, self.project.beds.len());
        if n < 2 || self.bed_blocked(if i + 1 < n { i + 1 } else { i - 1 }) {
            return;
        }
        // Teile beider Seiten zählen
        let hidden: Vec<Value> = {
            let mut l = self.project.beds[i].clone();
            project::flip_sides(&mut l);
            l
        };
        let k = bedgrid::parts(&self.project.beds[i]) + bedgrid::parts(&hidden);
        if k > 0 {
            self.beds.ask = Some(Ask::Delete(i, k));
        } else {
            self.bed_remove(i);
        }
    }
    pub(crate) fn bed_plate_ask(&mut self) {
        self.beds.ask = Some(Ask::Plate);
    }

    fn bed_remove(&mut self, i: usize) {
        let n = self.project.beds.len();
        // inzwischen kann ein Auftrag laufen: noch einmal nachsehen
        if n < 2 || i >= n || (i == self.project.active && self.bed_blocked(if i + 1 < n { i + 1 } else { i - 1 })) {
            return;
        }
        let before = self.cur_mode();
        self.plate_wait();
        let mut plates = PlateTexts::new();
        if !self.plates_change(|app, own| plates = shift_plates(app, own, i, n)) {
            return;
        }
        self.rest.plate.bed_out(i);
        let active_gone = i == self.project.active;
        // ein Schritt im Verlauf: Rückgängig bringt das Bett samt Platte zurück
        let was = crate::edit::Sheets::of(&self.project);
        self.project.remove_bed(i);
        self.ed.record_sheets(&self.project, was, &[i]);
        for (_, place) in self.ed.gone_beds(self.ed.pos - 1) {
            *place = std::mem::take(&mut plates);
        }
        self.beds.rename = None;
        if self.cur_mode() != before {
            self.mode_taken();
        }
        if active_gone {
            self.bed_fit_note();
        }
        crate::rpanel::reload();
        // die Betten rücken im Raster nach: alle zeigen
        self.refresh(true);
    }

    /// Platten in den eigenen Einstellungen ändern; false = nicht gespeichert (dann steht der Grund in der Konsole)
    fn plates_change(&mut self, f: impl FnOnce(&Settings, &mut Store)) -> bool {
        let mut own = Store::load();
        let was = own.clone();
        f(&Settings::load_app(), &mut own);
        match if own == was { Ok(()) } else { own.save() } {
            Ok(()) => true,
            Err(e) => {
                self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
                false
            }
        }
    }

    /// Schritt k des Verlaufs hat gerade Betten gelöscht bzw. (`back`) zurückgebracht: ihre Platten und der laufende
    /// Auftrag gehen mit. true = Betten haben jetzt andere Nummern
    pub(crate) fn plates_follow(&mut self, k: usize, back: bool) -> bool {
        let mut gone: Vec<(usize, PlateTexts)> = self.ed.gone_beds(k).into_iter().map(|(i, p)| (i, std::mem::take(p))).collect();
        if gone.is_empty() {
            return false;
        }
        let (now, all) = (self.project.beds.len(), gone.len());
        self.plates_change(|app, own| {
            if back {
                for (j, (i, plates)) in gone.iter().enumerate() {
                    unshift_plates(app, own, *i, now - all + j, plates);
                }
            } else {
                for (j, (i, plates)) in gone.iter_mut().enumerate().rev() {
                    *plates = shift_plates(app, own, *i, now + j + 1);
                }
            }
        });
        if back {
            gone.iter().for_each(|g| self.rest.plate.bed_in(g.0));
        } else {
            gone.iter().rev().for_each(|g| self.rest.plate.bed_out(g.0));
        }
        for ((_, place), (_, plates)) in self.ed.gone_beds(k).into_iter().zip(gone) {
            *place = plates;
        }
        true
    }

    fn bed_plate_clear(&mut self) {
        let (mode, bed) = (self.cur_mode(), self.project.active);
        let Some(p) = Plate::load(&Settings::load(), &mode, bed, self.project.bed).and_then(|p| p.new_plate(None)) else { return };
        store_keys(self, &[(&stockplate::key(&mode, bed), p.to_text())]);
        self.log(self.tx.tv("bed.plateDone", &[("name", self.bed_label(bed))]));
    }

    /// ein anderes Projekt kommt: offene Frage und Namensfeld galten dem alten
    pub(crate) fn bed_ask_drop(&mut self) {
        self.beds.ask = None;
        self.beds.rename = None;
    }

    fn bed_ask_window(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.beds.ask else { return };
        let (text, ok) = match ask {
            Ask::Delete(i, n) => (self.tx.tv("bed.confirmDelete", &[("name", self.bed_label(i)), ("n", n.to_string())]), self.tx.t("cm.delete")),
            Ask::Plate => (self.tx.tv("bed.plateConfirm", &[("name", self.bed_label(self.project.active))]), self.tx.t("bed.plate")),
        };
        let mut answer = None;
        crate::theme::modal("bed-ask").show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.label(RichText::new(text).font(theme::font(10.4, W::Regular)).color(TEXT));
            let (no, yes) = crate::pagelook::footer_tone(ui, &self.tx.t("dlg.cancel"), &ok, crate::pagelook::Tone::Danger, true, |_| {});
            if no || yes {
                answer = Some(yes);
            }
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                answer = Some(false);
            }
        });
        let Some(yes) = answer else { return };
        self.beds.ask = None;
        match ask {
            _ if !yes => {}
            Ask::Delete(i, _) => self.bed_remove(i),
            Ask::Plate => self.bed_plate_clear(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_like_the_app() {
        assert_eq!(clean_name("  Front  ", "Bed 1"), "Front");
        assert_eq!(clean_name("Bed 1", "Bed 1"), "");
        assert_eq!(clean_name(&"x".repeat(60), "Bed 1").len(), 40);
        assert_eq!(clean_name("   ", "Bed 1"), "");
    }

    #[test]
    fn a_deleted_bed_comes_back_with_everything() {
        let mut t = crate::slots::tests::app();
        let look = |t: &crate::slots::tests::T| (t.app.project.beds.to_vec(), t.app.project.bed_entries(), crate::guides::of(&t.app.project), t.app.project.active);
        // drei Fräs-Betten, eins für den Laser; Teile, Name, Hilfslinie und Platte auf Bett 2
        for (i, x) in [10.0, 30.0, 50.0, 70.0].into_iter().enumerate() {
            if i > 0 {
                t.app.project.add_bed();
            }
            t.app.project.set_active(i);
            let c = crate::edit::circle(&mut (100 + i as u64), x, 50.0, 5.0);
            t.app.ed.add(&mut t.app.project, vec![c]);
        }
        t.app.project.set_bed_field(3, "mode", Some(json!("laser")));
        t.app.project.set_bed_field(1, "name", Some(json!("Front")));
        t.app.project.set_bed_field(1, "done", Some(json!(true)));
        t.app.project.data.insert(crate::guides::KEY.into(), json!([{ "axis": "x", "pos": 5, "bed": 1 }, { "axis": "y", "pos": 7, "bed": 2 }]));
        t.app.project.set_active(1);
        let mode = t.app.project.bed_mode(0).to_string();
        let key = |b| stockplate::key(&mode, b);
        let plates = || (0..5).map(|b| Store::load().get(&key(b)).unwrap_or("").to_string()).collect::<Vec<_>>();
        let mut st = Store::load();
        st.set(&key(1), "zwei".into());
        st.set(&key(2), "drei".into());
        st.save().unwrap();
        let (start, marked) = (look(&t), plates());
        assert_eq!((start.2.len(), t.app.ed.pos), (2, 4));
        // Papierkorb: erst die Frage, dann weg
        t.app.bed_delete();
        assert!(matches!(t.app.beds.ask, Some(Ask::Delete(1, 1))) && look(&t) == start);
        t.app.bed_remove(1);
        let gone = look(&t);
        assert_eq!((gone.0.len(), gone.2.len(), gone.2[0].bed, t.app.ed.pos), (3, 1, 1, 5));
        assert_eq!(plates()[..3], ["", "drei", ""]);
        for _ in 0..2 {
            t.app.history_to(4);
            assert!(look(&t) == start && plates() == marked);
            assert_eq!((t.app.project.bed_name(1).as_str(), t.app.project.active), ("Front", 1));
            t.app.history_to(5);
            assert!(look(&t) == gone);
            assert_eq!(plates()[..3], ["", "drei", ""]);
        }
        // das Laser-Bett gelöscht: Rückgängig zeigt es wieder, mitten in einem Auftrag der Fräse aber nicht
        t.app.project.set_active(2);
        t.app.bed_remove(2);
        assert_eq!((t.app.project.beds.len(), t.app.project.bed_mode(t.app.project.active)), (2, mode.as_str()));
        t.app.history_to(5);
        assert_eq!((t.app.project.active, t.app.project.bed_mode(2)), (2, "laser"));
        t.app.history_to(6);
        let _board = t.connect("/dev/cu.x");
        t.job(crate::slots::tests::LONG);
        t.app.history_to(5);
        assert_eq!((t.app.ed.pos, t.app.project.beds.len()), (6, 2));
    }

    #[test]
    fn plates_come_back_to_their_beds() {
        let app = Settings::from_map([("cnc_craft_stock_mill_bed1".to_string(), "A1".to_string())].into_iter().collect());
        let mut own = Store::at(std::env::temp_dir().join("cnc-bedtools-never-written.json"));
        for (k, v) in [("cnc_craft_stock_mill", "0"), ("cnc_craft_stock_mill_bed1", "1"), ("cnc_craft_stock_mill_bed3", "3"), ("cnc_craft_stock_laser_bed2", "L2")] {
            own.set(k, v.into());
        }
        let was = own.clone();
        // zwei von vier Betten weg, von hinten; dann von vorn zurück
        let two = shift_plates(&app, &mut own, 2, 4);
        let one = shift_plates(&app, &mut own, 1, 3);
        assert_eq!((&one, &two), (&vec![("mill", "1".to_string())], &vec![("laser", "L2".to_string())]));
        assert_eq!((own.get("cnc_craft_stock_mill"), own.get("cnc_craft_stock_mill_bed1"), own.get("cnc_craft_stock_mill_bed3")), (Some("0"), Some("3"), None));
        unshift_plates(&app, &mut own, 1, 2, &one);
        unshift_plates(&app, &mut own, 2, 3, &two);
        assert!(own == was);
    }

    #[test]
    fn plates_move_up_and_never_show_an_old_one_of_the_app() {
        let app = Settings::from_map([("cnc_craft_stock_mill_bed1", "A1"), ("cnc_craft_stock_mill_bed2", "A2"), ("cnc_craft_stock_laser", "L0")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
        let mut own = Store::at(std::env::temp_dir().join("cnc-bedtools-never-written.json"));
        own.set("cnc_craft_stock_mill_bed2", "N2".into());
        own.set("cnc_craft_stock_plasma_bed1", "P1".into());
        // Bett 2 (Nummer 1) von dreien gelöscht
        shift_plates(&app, &mut own, 1, 3);
        let mut all = app.clone();
        all.overlay(&own);
        assert_eq!(all.get("cnc_craft_stock_mill_bed1").as_deref(), Some("N2"));
        assert_eq!(all.get("cnc_craft_stock_mill_bed2").as_deref(), Some(""));
        assert_eq!(all.get("cnc_craft_stock_laser").as_deref(), Some("L0"));
        assert_eq!(all.get("cnc_craft_stock_plasma_bed1"), None);
        // leerer Text = freie Platte in der Größe des Betts
        let p = Plate::load(&all, "mill", 2, [300.0, 200.0]).unwrap();
        assert!(!p.has_used() && (p.w, p.h) == (300.0, 200.0));
        // erstes Bett gelöscht: das zweite rückt auf den Schlüssel ohne Nummer
        shift_plates(&app, &mut own, 0, 2);
        assert_eq!(own.get("cnc_craft_stock_mill"), Some("N2"));
    }
}
