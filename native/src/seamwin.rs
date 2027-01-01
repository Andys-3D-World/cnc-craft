//! FENSTER „GROSSES TEIL TEILEN“ (Probestück) – wie src-ui/splitpw.rs: Fugen anlegen, verschieben (auch auf der
//! Zeichenfläche ziehen), Verbindung einstellen, Stücke prüfen und als eigene Betten erzeugen. Gerechnet wird in
//! seamcore.rs. Die Aufteilung steht wie in der App im Bett (`beds[i].split`, Stück-Betten mit `piece`), Projektdateien
//! gehen also hin und zurück. Wie die App merkt sich das Fenster die zuletzt benutzte Verbindung je Maschinen-Art
//! (cnc_craft_seam…, hier in der Ablage des Probestücks).
//!
//! Rückgängig: Fugen ändern nichts an den Formen (die App macht dafür auch keinen Schritt). Stücke erzeugen legt Betten an
//! oder entfernt welche – wie beim Verschieben auf ein anderes Bett beginnt der Verlauf danach neu.
use crate::project::Project;
use crate::seamcore::{self as sc, Kit, Split, JOINTS, MAX_SEAMS, PX};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::{jsmath, theme, App};
use crate::latest::Latest;
use eframe::egui::{self, Color32, Pos2, RichText, Stroke};
use serde_json::{json, Value};
use std::sync::Arc;

/// Frage vor dem Ausführen
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Stücke passen nicht aufs Bett: trotzdem? (Namen)
    NoFit(String),
    /// Stück-Betten werden neu gemacht (Anzahl)
    Remake(usize),
    /// Aufteilung entfernen (Anzahl Stück-Betten)
    Remove(usize),
}

/// Was im Fenster getan wurde
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Fit,
    Even,
    AddX,
    AddY,
    Del,
    All,
    Remove,
    Sel(usize),
    /// Felder der gewählten Fuge geändert (roh, wie gelesen)
    Field(Value),
    /// Schneid-Ebenen (Laser) angehakt
    Cut(Vec<String>),
    Make,
    /// Frage beantwortet: ja
    Yes,
    No,
}

/// Ein Stück zum Zeichnen: Flächen aus Ringen (der erste außen) in mm und die Mitte für den Namen
struct Look {
    faces: Vec<Vec<Vec<[f64; 2]>>>,
    mid: Option<(f64, f64)>,
}
impl Look {
    fn of(pc: &sc::Piece) -> Look {
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let at = |q: &Value| [q[0].as_f64().unwrap_or(0.0), q[1].as_f64().unwrap_or(0.0)];
        let faces = list(&pc.region).iter().map(|f| list(f).iter().map(|r| r.as_array().into_iter().flatten().map(at).collect()).collect()).collect();
        Look { faces, mid: centre(&pc.region) }
    }
}

#[derive(Default)]
pub struct SeamWin {
    pub open: bool,
    /// Bett, auf dem das Fenster aufging
    pub bed: usize,
    st: Option<Settings>,
    kind: &'static str,
    /// Aufteilung im Fenster: {id, seams, made?, cutLayers?}
    pub draft: Value,
    pub sel: usize,
    pub res: Option<Split>,
    /// die Stücke aus `res`, fertig zum Zeichnen
    looks: Vec<Look>,
    err: Option<String>,
    stored: bool,
    remake: bool,
    hint: String,
    pub cols: u32,
    pub rows: u32,
    /// Hinweis aus einer Aktion (statt des Prüf-Ergebnisses), true = Warnung
    note: Option<(String, bool)>,
    pub ask: Option<Ask>,
    drag: Option<usize>,
    /// beim nächsten Bild auf die Zeichnung legen: Ergebnis veraltet, neu rechnen
    pub(crate) dirty: bool,
    /// große Zeichnungen rechnen im Hintergrund, `goal` = worauf noch gewartet wird (Nummer der Rechnung)
    live: Latest<u64, (Result<Split, String>, u64)>,
    goal: Option<u64>,
    round: u64,
    /// Zeichnung fürs Teilen aufbereitet: beim Ziehen einer Fuge bleibt sie gleich
    kit: Option<(u64, Arc<Kit>)>,
    /// „Stücke erzeugen“ ist gedrückt und wartet auf die Rechnung
    making: bool,
    ctx: egui::Context,
}

impl SeamWin {
    fn settings(&self) -> &Settings {
        self.st.as_ref().expect("settings")
    }
    fn seams(&self) -> &[Value] {
        self.draft["seams"].as_array().map(|a| a.as_slice()).unwrap_or(&[])
    }
    fn cur(&self) -> Option<&Value> {
        self.seams().get(self.sel)
    }
    fn template(&self) -> Value {
        sc::template(self.kind, self.settings().get(sc::store_key(self.kind)).as_deref())
    }
    fn kit(&self, p: &Project, tx: &Texts) -> Kit {
        Kit::of(p, self.settings(), tx)
    }
    /// neu teilen (recompute); bei einer großen Zeichnung kommt das Ergebnis erst mit einem der nächsten Bilder (`poll`)
    pub fn recompute(&mut self, p: &Project, tx: &Texts, seed: &mut u64) {
        self.kit = None;
        self.again(p, tx, seed);
    }
    /// dasselbe, wenn sich nur die Fugen geändert haben
    fn again(&mut self, p: &Project, tx: &Texts, seed: &mut u64) {
        self.dirty = false;
        self.round += 1;
        self.goal = Some(self.round);
        self.poll(p, tx, seed);
    }
    /// fertiges Ergebnis übernehmen, sonst das neueste rechnen lassen
    fn poll(&mut self, p: &Project, tx: &Texts, seed: &mut u64) {
        let Some(goal) = self.goal else { return };
        let (rev, was, mut started) = (p.beds.rev(), *seed, false);
        let SeamWin { live, kit, st, draft, ctx, .. } = self;
        let there = live.ask(ctx, &goal, || {
            started = true;
            let kit = match kit {
                Some((r, k)) if *r == rev => k.clone(),
                _ => kit.insert((rev, Arc::new(Kit::of(p, st.as_ref().expect("settings"), tx)))).1.clone(),
            };
            let (draft, mut seed) = (draft.clone(), was);
            Box::new(move || (kit.compute(&draft, &mut seed), seed))
        });
        if started {
            *seed = crate::bgjob::other_row(was);
        }
        if let Some((r, after)) = live.take(&goal).filter(|_| there) {
            if started {
                *seed = after;
            }
            self.goal = None;
            self.put(r);
        } else if let Some((r, _)) = self.live.take_last() {
            // beim Ziehen: ein Zwischenstand ist besser als ein stehendes Bild
            self.put(r);
        }
    }
    /// gleich hier rechnen und warten
    fn recompute_now(&mut self, p: &Project, tx: &Texts, seed: &mut u64) {
        let r = self.kit(p, tx).compute(&self.draft, seed);
        (self.goal, self.dirty) = (None, false);
        self.put(r);
    }
    fn put(&mut self, r: Result<Split, String>) {
        match r {
            Ok(r) => {
                self.looks = r.pieces.iter().map(Look::of).collect();
                self.res = Some(r);
                self.err = None;
            }
            Err(e) => {
                self.res = None;
                self.err = Some(e);
            }
        }
    }
    /// Rahmen der Zeichnung in mm (für neue Fugen und die Grenzen beim Ziehen)
    fn drawing_box(&self, p: &Project) -> Option<[f64; 4]> {
        if let Some(b) = self.res.as_ref().and_then(Split::bounds) {
            return Some(b);
        }
        let g = crate::shapes::group_bounds(p.shapes())?;
        Some([g.min_x / PX, g.min_y / PX, g.max_x / PX, g.max_y / PX])
    }

    /// Fenster öffnen (open in splitpw.rs). Gibt die Meldungen fürs Protokoll; das Fenster ist danach offen oder nicht
    pub fn open(&mut self, p: &mut Project, st: Settings, tx: &Texts, seed: &mut u64) -> Vec<String> {
        let mut log = Vec::new();
        self.open = false;
        if crate::gcodesteps::Rotary::load(&st).on {
            log.push(tx.t("seam.noRotary"));
            return log;
        }
        // auf einem Stück-Bett: zum Original wechseln, dort stehen die Fugen
        if let Some((of, name)) = sc::bed_piece(p, p.active) {
            let Some(src) = sc::split_source(p, &of) else {
                log.push(tx.tv("seam.sourceGone", &[("name", name)]));
                return log;
            };
            p.set_active(src);
            log.push(tx.tv("seam.toSource", &[("name", bed_name(p, tx, src))]));
        }
        let two = p.bed_entry(p.active).and_then(|b| b.get("twoSided")).and_then(crate::twosided::clean_setup).is_some_and(|s| s.on);
        if two {
            log.push(tx.t("seam.noTwoSided"));
            return log;
        }
        if p.shapes().iter().all(crate::project::not_shown) {
            log.push(tx.t("seam.empty"));
            return log;
        }
        self.kind = sc::kind_of(p.bed_mode(p.active));
        self.st = Some(st);
        let stored = sc::bed_split(p, p.active);
        let mut draft = stored.clone().unwrap_or_else(|| json!({ "id": crate::edit::new_id(seed), "seams": [] }));
        if draft["id"].is_null() {
            draft["id"] = crate::edit::new_id(seed).into();
        }
        self.draft = draft;
        self.bed = p.active;
        self.sel = 0;
        self.note = None;
        self.ask = None;
        self.drag = None;
        self.making = false;
        self.recompute_now(p, tx, seed);
        if self.res.as_ref().is_none_or(|r| r.bounds().is_none()) {
            let err = self.res.as_ref().and_then(|r| r.issues().iter().find(|i| i["level"] == "error").cloned());
            let err = err.unwrap_or_else(|| json!({ "code": "noOutline", "level": "error" }));
            log.push(sc::issue_text(tx, &err, self.kind));
            self.res = None;
            return log;
        }
        // erstes Öffnen: gleich so teilen, dass jedes Stück passt
        if stored.is_none() {
            let kit = self.kit(p, tx);
            if let Some(g) = kit.fit_grid(&self.template(), &self.draft) {
                self.draft["seams"] = g["seams"].clone();
            }
            self.recompute_now(p, tx, seed);
        }
        let b = self.drawing_box(p).unwrap_or([0.0; 4]);
        let short = |v: f64| short1(v);
        self.hint = tx.tv(
            "seam.hint",
            &[("w", short(b[2] - b[0])), ("h", short(b[3] - b[1])), ("bw", short(p.bed[0])), ("bh", short(p.bed[1])), ("u", "mm".into())],
        );
        self.stored = stored.is_some();
        self.remake = stored.as_ref().is_some_and(|s| !sc::piece_beds(p, s["id"].as_str().unwrap_or("")).is_empty());
        let r = self.res.as_ref();
        self.cols = r.and_then(|r| r.sum["cols"].as_u64()).unwrap_or(1) as u32;
        self.rows = r.and_then(|r| r.sum["rows"].as_u64()).unwrap_or(1) as u32;
        self.open = true;
        log
    }

    /// eine Aktion ausführen (act / read_fields in splitpw.rs). Gibt Meldungen fürs Protokoll und ob Stücke zu machen sind
    pub fn act(&mut self, a: Act, p: &mut Project, tx: &Texts, seed: &mut u64) -> (Vec<String>, bool) {
        let mut log = Vec::new();
        let Some(bx) = self.drawing_box(p) else { return (log, false) };
        let like = self.cur().cloned().unwrap_or_else(|| self.template());
        self.note = None;
        // jede andere Eingabe: erst wieder neu drücken
        self.making = false;
        match a {
            Act::Fit => {
                let kit = self.kit(p, tx);
                match kit.fit_grid(&like, &self.draft) {
                    Some(g) => {
                        self.draft["seams"] = g["seams"].clone();
                        self.sel = 0;
                        self.cols = g["cols"].as_f64().unwrap_or(1.0) as u32;
                        self.rows = g["rows"].as_f64().unwrap_or(1.0) as u32;
                    }
                    None => {
                        self.note = Some((tx.t("seam.fitNone"), true));
                        return (log, false);
                    }
                }
            }
            Act::Even => {
                self.draft["seams"] = json!(sc::grid_seams(bx, self.cols as f64, self.rows as f64, &like));
                self.sel = 0;
            }
            Act::AddX | Act::AddY => {
                let axis = if a == Act::AddX { "x" } else { "y" };
                let mut seams = self.seams().to_vec();
                match sc::add_seam(&mut seams, axis, bx, &like) {
                    Some(i) => {
                        self.draft["seams"] = json!(seams);
                        self.sel = i;
                    }
                    None => {
                        self.note = Some((tx.tv("seam.max", &[("n", MAX_SEAMS.to_string())]), true));
                        return (log, false);
                    }
                }
            }
            Act::Del => {
                if self.cur().is_none() {
                    return (log, false);
                }
                if let Some(a) = self.draft["seams"].as_array_mut() {
                    a.remove(self.sel);
                    self.sel = self.sel.min(a.len().saturating_sub(1));
                }
            }
            Act::All => {
                let Some(cur) = self.cur().cloned() else { return (log, false) };
                let list: Vec<Value> = self
                    .seams()
                    .iter()
                    .map(|s| {
                        let mut o = cur.clone();
                        o["axis"] = s["axis"].clone();
                        o["pos"] = s["pos"].clone();
                        o
                    })
                    .collect();
                self.draft["seams"] = json!(list);
            }
            Act::Sel(i) => {
                if i < self.seams().len() {
                    self.sel = i;
                }
                return (log, false);
            }
            Act::Field(raw) => {
                let Some(next) = crate::seamsplit::clean_seam(&raw) else { return (log, false) };
                if self.cur().is_none() {
                    return (log, false);
                }
                self.draft["seams"][self.sel] = next.clone();
                self.remember(&next, &mut log, tx);
            }
            Act::Cut(ids) => {
                if self.kind != "laser" {
                    return (log, false);
                }
                match self.draft.as_object_mut() {
                    Some(o) if !ids.is_empty() => {
                        o.insert("cutLayers".into(), json!(ids));
                    }
                    Some(o) => {
                        o.shift_remove("cutLayers");
                    }
                    None => {}
                }
            }
            Act::Remove => {
                let Some(stored) = sc::bed_split(p, p.active) else { return (log, false) };
                let n = sc::piece_beds(p, stored["id"].as_str().unwrap_or("")).len();
                if n > 0 && self.ask.is_none() {
                    self.ask = Some(Ask::Remove(n));
                    return (log, false);
                }
                return (self.remove(p, tx), false);
            }
            Act::Make => {
                self.recompute(p, tx, seed);
                self.making = true;
                return self.making_on(p, tx);
            }
            Act::Yes if self.goal.is_some() || self.dirty => {
                // die Zeichnung hat sich unter der Frage geändert
                self.ask = None;
                return (log, false);
            }
            Act::Yes => match self.ask.take() {
                Some(Ask::Remove(_)) => return (self.remove(p, tx), false),
                Some(Ask::NoFit(_)) => return self.check_remake(p, tx),
                Some(Ask::Remake(_)) => return (log, true),
                None => return (log, false),
            },
            Act::No => {
                self.ask = None;
                return (log, false);
            }
        }
        self.recompute(p, tx, seed);
        (log, false)
    }

    fn remember(&mut self, s: &Value, log: &mut Vec<String>, tx: &Texts) {
        let key = sc::store_key(self.kind);
        let text = sc::remember_text(s);
        if let Some(st) = self.st.as_mut() {
            st.set(key, text.clone());
        }
        if cfg!(test) {
            return;
        }
        let mut own = crate::natstore::Store::load();
        own.set(key, text);
        if let Err(e) = own.save() {
            log.push(tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
    }

    fn remove(&mut self, p: &mut Project, tx: &Texts) -> Vec<String> {
        sc::set_split(p, None);
        self.open = false;
        vec![tx.t("seam.removed")]
    }

    /// OK gedrückt: prüfen (create in splitpw.rs) – Fragen stellt das Fenster, ja führt weiter
    fn making_on(&mut self, p: &mut Project, tx: &Texts) -> (Vec<String>, bool) {
        if self.goal.is_some() || !std::mem::take(&mut self.making) {
            return (vec![], false);
        }
        let Some(r) = &self.res else { return (vec![], false) };
        if !r.ok() {
            self.note = Some((tx.t("seam.fixFirst"), true));
            return (vec![], false);
        }
        if self.seams().is_empty() || r.pieces.len() < 2 {
            self.note = Some((tx.t("seam.needSeam"), true));
            return (vec![], false);
        }
        let bad: Vec<String> = r.pieces.iter().filter(|pc| !pc.fits).map(|pc| pc.name.clone()).collect();
        if !bad.is_empty() {
            self.ask = Some(Ask::NoFit(bad.join(", ")));
            return (vec![], false);
        }
        self.check_remake(p, tx)
    }
    fn check_remake(&mut self, p: &Project, _tx: &Texts) -> (Vec<String>, bool) {
        let old = sc::bed_split(p, p.active).map(|s| sc::piece_beds(p, s["id"].as_str().unwrap_or("")).len()).unwrap_or(0);
        if old > 0 {
            self.ask = Some(Ask::Remake(old));
            return (vec![], false);
        }
        (vec![], true)
    }

    /// Stücke erzeugen (make_pieces in splitjob.rs): an die Bett-Ecke, Aufteilung mit Fingerabdruck ins Bett, Stück-Betten
    /// füllen. Gibt die Meldungen fürs Protokoll und die weggefallenen Betten (Nummern von vorher)
    pub fn make(&mut self, p: &mut Project, tx: &Texts, seed: &mut u64) -> Result<(Vec<String>, Vec<usize>), String> {
        let kit = self.kit(p, tx);
        let r = self.res.as_ref().ok_or("split")?;
        let mut pieces = r.pieces.clone();
        for pc in &mut pieces {
            sc::place_at_corner(pc, kit.bed)?;
            // Bilder über einer Fuge auf den Rahmen ihres Stücks zuschneiden (crop_images); geht das nicht, bleiben sie ganz
            crate::imgcut::crop_piece_images(&mut pc.shapes, seed);
            kit.unmap(p, &mut pc.shapes);
        }
        let fp = kit.fingerprint(&self.draft).ok_or("split: no fingerprint (Rust)")?;
        let mut made = self.draft.clone();
        made["made"] = fp.into();
        let id = made["id"].as_str().unwrap_or("").to_string();
        sc::set_split(p, Some(made));
        let names: Vec<String> = pieces.iter().map(|pc| pc.name.clone()).collect();
        let (n, gone) = sc::apply_pieces(p, &id, pieces.into_iter().map(|pc| (pc.name, pc.shapes)).collect());
        let mut log = vec![tx.tv("seam.made", &[("n", n.to_string()), ("names", names.join(", "))])];
        for i in r.issues() {
            if i["code"] != "noFit" {
                log.push(format!("{} {}", tx.t("log.warning"), sc::issue_text(tx, i, self.kind)));
            }
        }
        self.open = false;
        self.res = None;
        Ok((log, gone))
    }

    /// Fuge unter dem Punkt (mm), tol in mm
    fn hit(&self, x: f64, y: f64, tol: f64) -> Option<usize> {
        let (mut best, mut bd) = (None, tol);
        for (i, m) in self.seams().iter().enumerate() {
            let d = ((if m["axis"] == "x" { x } else { y }) - m["pos"].as_f64().unwrap_or(f64::NAN)).abs();
            if d <= bd {
                bd = d;
                best = Some(i);
            }
        }
        best
    }
    /// gezogene Fuge auf (x, y) mm: halbe Millimeter, mit Umschalt frei; innerhalb des Rahmens. true = verschoben
    fn drag_to(&mut self, p: &Project, i: usize, x: f64, y: f64, free: bool) -> bool {
        let Some(bx) = self.drawing_box(p) else { return false };
        let Some(s) = self.draft["seams"].get_mut(i) else { return false };
        let xa = s["axis"] == "x";
        let (lo, hi) = if xa { (bx[0] + 1.0, bx[2] - 1.0) } else { (bx[1] + 1.0, bx[3] - 1.0) };
        let raw = if xa { x } else { y };
        let snapped = if free { jsmath::js_round(raw * 100.0) / 100.0 } else { jsmath::js_round(raw * 2.0) / 2.0 };
        let v = snapped.min(hi).max(lo);
        if s["pos"].as_f64() == Some(v) {
            return false;
        }
        s["pos"] = json!(v);
        true
    }
}

/// String(Number(v.toFixed(1)))
fn short1(v: f64) -> String {
    jsmath::js_num(jsmath::to_fixed(v, 1).parse::<f64>().unwrap_or(f64::NAN))
}
fn len_u(v: f64, d: usize) -> String {
    format!("{} mm", jsmath::to_fixed(v, d))
}
pub(crate) fn bed_name(p: &Project, tx: &Texts, i: usize) -> String {
    let b = &p.infos()[i];
    if b.name.is_empty() {
        tx.tv("bed.name", &[("n", (i + 1).to_string())])
    } else {
        b.name.clone()
    }
}

/// das Fenster zeichnen; Antwort: Aktionen und ob es geschlossen wurde
pub fn seam_ui(ctx: &egui::Context, tx: &Texts, w: &SeamWin, p: &Project) -> (Vec<Act>, bool) {
    let mut acts = Vec::new();
    let (mut open, mut shut) = (true, false);
    let kind = w.kind;
    crate::theme::window(tx.t("seam.title")).id(egui::Id::unique("native-seam-split")).open(&mut open).default_width(400.0).resizable(false).collapsible(false).show(ctx, |ui| {
        egui::ScrollArea::vertical().max_height(crate::theme::room(ctx).height() * 0.75).show(ui, |ui| {
            ui.label(RichText::new(&w.hint).color(theme::MUTED).size(11.5));
            if kind == "laser" {
                ui.group(|ui| {
                    crate::controls::heading(ui, &tx.t("seam.cutLayers"));
                    let kit = Kit::of(p, w.settings(), tx);
                    let (list, auto) = kit.cut_layers(&w.draft);
                    ui.horizontal_wrapped(|ui| {
                        let mut on: Vec<(String, bool)> = list.iter().map(|c| (c["id"].as_str().unwrap_or("").to_string(), c["on"] == true)).collect();
                        let mut changed = false;
                        for (i, c) in list.iter().enumerate() {
                            let col = color_of(c["color"].as_str().unwrap_or(""));
                            let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 2.0, col);
                            if crate::controls::check(ui, &mut on[i].1, c["name"].as_str().unwrap_or("")).changed() {
                                changed = true;
                            }
                        }
                        if changed {
                            acts.push(Act::Cut(on.into_iter().filter(|x| x.1).map(|x| x.0).collect()));
                        }
                    });
                    let mut rule = tx.t("seam.ruleLaser");
                    if auto && !list.is_empty() {
                        rule = format!("{rule} {}", tx.t("seam.cutAuto"));
                    }
                    ui.label(RichText::new(rule).color(theme::MUTED).size(11.0));
                });
            } else if kind == "plasma" {
                ui.label(RichText::new(tx.t("seam.rulePlasma")).color(theme::MUTED).size(11.0));
            }
            ui.horizontal(|ui| {
                let tip = tx.t(if kind == "mill" { "seam.fitTip" } else { "seam.fitTipBeam" });
                if ui.button(tx.t("seam.fit")).on_hover_text(tip).clicked() {
                    acts.push(Act::Fit);
                }
                let (mut c, mut r) = (w.cols, w.rows);
                let top = MAX_SEAMS as u32 + 1;
                let a = ui.add(crate::calcnum::dv(egui::DragValue::new(&mut c)).range(1..=top)).on_hover_text(tx.t("seam.cols"));
                ui.label("×");
                let b = ui.add(crate::calcnum::dv(egui::DragValue::new(&mut r)).range(1..=top)).on_hover_text(tx.t("seam.rows"));
                if a.changed() || b.changed() {
                    acts.push(Act::Field(json!({ "__grid": [c, r] })));
                }
                if ui.button(tx.t("seam.even")).on_hover_text(tx.t("seam.evenTip")).clicked() {
                    acts.push(Act::Even);
                }
            });
            crate::theme::section(ui, &tx.t("seam.list"));
            if w.seams().is_empty() {
                ui.label(RichText::new(tx.t("seam.none")).color(theme::MUTED));
            }
            for (i, m) in w.seams().iter().enumerate() {
                let key = if m["axis"] == "x" { "seam.rowX" } else { "seam.rowY" };
                let label = tx.tv(
                    key,
                    &[
                        ("n", (i + 1).to_string()),
                        ("pos", len_u(m["pos"].as_f64().unwrap_or(f64::NAN), 1)),
                        ("joint", tx.t(&format!("seam.joint.{}", m["joint"].as_str().unwrap_or("")))),
                    ],
                );
                if ui.selectable_label(i == w.sel, label).clicked() {
                    acts.push(Act::Sel(i));
                }
            }
            ui.horizontal(|ui| {
                if ui.button(format!("+ {}", tx.t("seam.addX"))).clicked() {
                    acts.push(Act::AddX);
                }
                if ui.button(format!("+ {}", tx.t("seam.addY"))).clicked() {
                    acts.push(Act::AddY);
                }
                if ui.add_enabled(w.cur().is_some(), egui::Button::new("−")).on_hover_text(tx.t("seam.del")).clicked() {
                    acts.push(Act::Del);
                }
            });
            if let Some(s) = w.cur() {
                if let Some(raw) = seam_fields(ui, tx, s) {
                    acts.push(Act::Field(raw));
                }
                if ui.button(tx.t("seam.toAll")).clicked() {
                    acts.push(Act::All);
                }
            }
            if let Some(r) = &w.res {
                let gap = gap_text(tx, kind, w.cur(), r, w.sel);
                if !gap.is_empty() {
                    ui.label(RichText::new(gap).color(theme::MUTED).size(11.0));
                }
                crate::theme::section(ui, &tx.t(if kind == "mill" { "seam.pieces" } else { "seam.piecesBeam" }));
                ui.horizontal_wrapped(|ui| {
                    for pc in &r.pieces {
                        let (ww, hh) = extent_size(&pc.extent);
                        let text = format!("{} {} × {}{}", pc.name, short1(ww), short1(hh), if pc.fits { " ✓" } else { "" });
                        let col = if pc.fits { theme::SUCCESS } else { theme::DANGER };
                        ui.label(RichText::new(text).color(col)).on_hover_text(tx.t(if pc.fits { "seam.fits" } else { "seam.noFits" }));
                    }
                });
                for i in r.issues().iter().filter(|i| i["code"] != "noFit") {
                    let col = if i["level"] == "error" { theme::DANGER } else { theme::WARNING };
                    ui.label(RichText::new(sc::issue_text(tx, i, kind)).color(col).size(11.0));
                }
            }
            if let Some(e) = &w.err {
                ui.label(RichText::new(e).color(theme::DANGER).size(11.0));
            }
            let key = match kind {
                "laser" => "seam.testNoteLaser",
                "plasma" => "seam.testNotePlasma",
                _ => "seam.testNote",
            };
            ui.label(RichText::new(tx.t(key)).color(theme::MUTED).size(10.5));
            if w.stored && ui.button(tx.t("seam.remove")).clicked() {
                acts.push(Act::Remove);
            }
        });
        ui.separator();
        if w.live.slow() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(tx.t("rlf.building")).color(theme::MUTED));
            });
        }
        let (text, warn) = info_text(tx, w);
        if !text.is_empty() {
            ui.label(RichText::new(text).color(if warn { theme::WARNING } else { theme::MUTED }));
        }
        let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &format!("✓ {}", tx.t(if w.remake { "seam.remake" } else { "seam.make" })), true, |_| {});
        if c {
            shut = true;
        }
        if k {
            acts.push(Act::Make);
        }
    });
    // Frage
    if let Some(a) = &w.ask {
        let (msg, yes) = match a {
            Ask::NoFit(names) => (tx.tv("seam.confirmNoFit", &[("names", names.clone())]), tx.t("seam.make")),
            Ask::Remake(n) => (tx.tv("seam.confirmRemake", &[("n", n.to_string())]), tx.t("seam.remake")),
            Ask::Remove(n) => (tx.tv("seam.confirmRemove", &[("n", n.to_string())]), tx.t("seam.remove")),
        };
        crate::theme::modal("native-seam-ask").show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.add(egui::Label::new(msg).wrap());
            let (n, y) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &yes, true, |_| {});
            if n || y {
                acts.push(if y { Act::Yes } else { Act::No });
            }
        });
    }
    let esc = w.ask.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input();
    (acts, !open || shut || esc)
}

/// Felder der gewählten Fuge; Some = geändert (roh wie gelesen, cleanSeam bereinigt)
fn seam_fields(ui: &mut egui::Ui, tx: &Texts, s: &Value) -> Option<Value> {
    let f = |k: &str| s[k].as_f64().unwrap_or(0.0);
    let (mut pos, mut size, mut depth, mut count, mut spacing, mut clear) = (f("pos"), f("size"), f("depth"), f("count"), f("spacing"), f("clearance"));
    let mut joint = s["joint"].as_str().unwrap_or("puzzle").to_string();
    let mut alt = s["alternate"] != false;
    let mut changed = false;
    egui::Grid::new("native-seam-fields").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        let row = |ui: &mut egui::Ui, key: &str, v: &mut f64, lo: f64, hi: f64, speed: f64| -> bool {
            ui.label(tx.t(key));
            let c = ui.add(crate::calcnum::dv(egui::DragValue::new(v)).range(lo..=hi).speed(speed).max_decimals(3)).changed();
            ui.end_row();
            c
        };
        changed |= row(ui, "seam.pos", &mut pos, -1e6, 1e6, 0.5);
        ui.label(tx.t("seam.joint"));
        crate::controls::combo("native-seam-joint").selected_text(tx.t(&format!("seam.joint.{joint}"))).show_ui(ui, |ui| {
            for j in JOINTS {
                if ui.selectable_label(joint == j, tx.t(&format!("seam.joint.{j}"))).clicked() && joint != j {
                    joint = j.to_string();
                    changed = true;
                }
            }
        });
        ui.end_row();
        let j = joint.as_str();
        if j == "puzzle" {
            changed |= row(ui, "seam.sizeKnob", &mut size, 1.0, 500.0, 0.5);
        }
        if j == "finger" {
            changed |= row(ui, "seam.sizeFinger", &mut size, 1.0, 500.0, 0.5);
            changed |= row(ui, "seam.depth", &mut depth, 0.5, 250.0, 0.5);
        }
        if j != "butt" {
            changed |= row(ui, "seam.count", &mut count, 0.0, 200.0, 0.2);
        }
        if j == "puzzle" {
            changed |= row(ui, "seam.spacing", &mut spacing, 2.0, 5000.0, 1.0);
        }
        if j != "butt" {
            changed |= row(ui, "seam.clear", &mut clear, 0.0, 5.0, 0.01);
        }
    });
    if joint == "puzzle" && crate::controls::check(ui, &mut alt, tx.t("seam.alt")).changed() {
        changed = true;
    }
    changed.then(|| {
        json!({ "axis": s["axis"], "pos": pos, "joint": joint, "size": size, "depth": depth, "count": count, "spacing": spacing, "clearance": clear, "alternate": alt })
    })
}

fn extent_size(e: &Value) -> (f64, f64) {
    let f = |k: &str| e[k].as_f64().unwrap_or(0.0);
    if e.is_object() {
        (f("maxX") - f("minX"), f("maxY") - f("minY"))
    } else {
        (0.0, 0.0)
    }
}

/// Spalt und Fräser bzw. Schnittspalt (#ss-gap)
fn gap_text(tx: &Texts, kind: &str, s: Option<&Value>, r: &Split, sel: usize) -> String {
    let joined = s.is_some_and(|s| s["joint"] != "butt");
    let clear2 = 2.0 * s.and_then(|s| s["clearance"].as_f64()).unwrap_or(0.0);
    let tool = r.sum["toolDia"].as_f64().unwrap_or(f64::NAN);
    match kind {
        "laser" if tool > 0.0 => tx.tv(
            if joined { "seam.gapLaser" } else { "seam.toolLaser" },
            &[("g", len_u(clear2, 2)), ("k", len_u(tool, 2)), ("h", len_u(r.sum["kerfShift"].as_f64().unwrap_or(f64::NAN), 3))],
        ),
        "laser" => String::new(),
        "plasma" => {
            let rho = r.seams.iter().find(|l| l["index"].as_u64() == Some(sel as u64)).and_then(|l| l["profile"]["rho"].as_f64()).unwrap_or(0.0);
            tx.tv(if joined { "seam.gapPlasma" } else { "seam.toolPlasma" }, &[("g", len_u(clear2, 2)), ("k", len_u(tool, 2)), ("r", len_u(rho, 1))])
        }
        _ if joined => tx.tv("seam.gap", &[("g", len_u(clear2, 2)), ("d", len_u(tool, 2))]),
        _ => tx.tv("seam.tool", &[("d", len_u(tool, 2))]),
    }
}

/// Zeile unten: alles passt / zu groß / erst Fehler beheben (oder der Hinweis einer Aktion)
fn info_text(tx: &Texts, w: &SeamWin) -> (String, bool) {
    if let Some(n) = &w.note {
        return n.clone();
    }
    let Some(r) = &w.res else { return (String::new(), false) };
    let bad: Vec<&str> = r.pieces.iter().filter(|p| !p.fits).map(|p| p.name.as_str()).collect();
    if !r.ok() {
        (tx.t("seam.fixFirst"), true)
    } else if !bad.is_empty() {
        (tx.tv("seam.someNoFit", &[("names", bad.join(", "))]), true)
    } else {
        (tx.tv("seam.allFit", &[("n", r.pieces.len().to_string())]), false)
    }
}

fn color_of(hex: &str) -> Color32 {
    let h = hex.trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).ok().filter(|_| h.len() == 6).unwrap_or(0x888888);
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

impl App {
    /// Befehl „Großes Teil teilen“
    pub(crate) fn seam_open(&mut self) {
        let (mut snap, mut seed, was) = (self.work_snap(), self.ed.seed, self.ed.seed);
        self.edw.seam.open = false;
        let slow = self.work(self.tx.t("seam.title"), false, move || {
            let mut w = SeamWin::default();
            let log = w.open(&mut snap.project, snap.settings, &snap.tx, &mut seed);
            let bed = snap.project.active;
            Box::new(move |app| {
                app.edw.seam = w;
                if app.ed.seed == was {
                    app.ed.seed = seed;
                }
                if app.project.active != bed {
                    app.project.set_active(bed);
                    app.ed.sel.clear();
                    app.ed.line.clear();
                    app.refresh(true);
                }
                for m in log {
                    app.log(m);
                }
            })
        });
        if slow {
            self.ed.seed = crate::bgjob::other_row(self.ed.seed);
        }
    }

    pub(crate) fn seam_window(&mut self, ctx: &egui::Context) {
        if !self.edw.seam.open {
            return;
        }
        if self.edw.seam.bed != self.project.active {
            self.edw.seam.open = false;
            return;
        }
        self.edw.seam.ctx = ctx.clone();
        if self.edw.seam.dirty {
            self.edw.seam.again(&self.project, &self.tx, &mut self.ed.seed);
        } else {
            self.edw.seam.poll(&self.project, &self.tx, &mut self.ed.seed);
        }
        let (log, make) = self.edw.seam.making_on(&mut self.project, &self.tx);
        for m in log {
            self.log(m);
        }
        if make {
            return self.seam_make();
        }
        let (acts, close) = seam_ui(ctx, &self.tx, &self.edw.seam, &self.project);
        for a in acts {
            let a = match a {
                // Spalten × Reihen: nur die Felder
                Act::Field(v) if v.get("__grid").is_some() => {
                    let w = &mut self.edw.seam;
                    w.cols = v["__grid"][0].as_u64().unwrap_or(1) as u32;
                    w.rows = v["__grid"][1].as_u64().unwrap_or(1) as u32;
                    continue;
                }
                a => a,
            };
            self.seam_act(a);
        }
        if close {
            let w = &mut self.edw.seam;
            w.open = false;
            w.res = None;
            w.ask = None;
            w.drag = None;
        }
    }

    fn seam_act(&mut self, a: Act) {
        // „Aufteilung entfernen“ ändert nur Einträge der Bett-Liste, auch das ist ein Schritt
        let split = |p: &Project| sc::bed_split(p, p.active).is_some();
        let was = (matches!(a, Act::Remove | Act::Yes) && split(&self.project)).then(|| crate::edit::Sheets::of(&self.project));
        let (log, make) = self.edw.seam.act(a, &mut self.project, &self.tx, &mut self.ed.seed);
        if let Some(was) = was.filter(|_| !split(&self.project)) {
            self.ed.record_sheets(&self.project, was, &[]);
        }
        for m in log {
            self.log(m);
        }
        if make {
            self.seam_make();
        }
    }

    fn seam_make(&mut self) {
        let was = crate::edit::Sheets::of(&self.project);
        match self.edw.seam.make(&mut self.project, &self.tx, &mut self.ed.seed) {
            Ok((log, gone)) => {
                // ein Schritt: Rückgängig nimmt die Stück-Betten wieder weg und bringt weggefallene samt Platte zurück
                if !gone.is_empty() {
                    self.plate_wait();
                }
                self.ed.record_sheets(&self.project, was, &gone);
                if self.plates_follow(self.ed.pos - 1, false) {
                    self.bed_ask_drop();
                    crate::rpanel::reload();
                }
                self.refresh(false);
                for m in log {
                    self.log(m);
                }
            }
            Err(e) => self.log(format!("{} {e}", self.tx.t("log.warning"))),
        }
    }

    /// Fugen auf der Zeichenfläche ziehen (vor dem normalen Klick). true = die Maus gehört den Fugen
    pub(crate) fn seam_input(&mut self, ui: &egui::Ui, resp: &egui::Response, vr: egui::Rect) -> bool {
        let w = &self.edw.seam;
        if !w.open || w.bed != self.project.active || w.ask.is_some() {
            return false;
        }
        let tol = 6.0 / (self.view.scale.max(1e-6) as f64 * PX);
        let mm = |me: &App, p: Pos2| {
            let a = me.view.to_world(vr, p);
            (a[0] / PX, a[1] / PX)
        };
        if let Some(i) = self.edw.seam.drag {
            if let Some(pos) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                let (x, y) = mm(self, pos);
                let free = ui.input(|i| i.modifiers.shift);
                if self.edw.seam.drag_to(&self.project, i, x, y, free) {
                    self.edw.seam.dirty = true;
                }
            }
            if !resp.dragged() || resp.drag_stopped() {
                self.edw.seam.drag = None;
                self.edw.seam.dirty = true;
            }
            ui.ctx().set_cursor_icon(self.seam_cursor(i));
            return true;
        }
        let at = |p: Option<Pos2>| p.map(|p| mm(self, p)).and_then(|(x, y)| self.edw.seam.hit(x, y, tol));
        if let Some(i) = at(resp.hover_pos()) {
            ui.ctx().set_cursor_icon(self.seam_cursor(i));
        }
        let press = ui.input(|i| i.pointer.press_origin());
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(i) = at(press) {
                let w = &mut self.edw.seam;
                w.drag = Some(i);
                w.sel = i;
                return true;
            }
        }
        if resp.clicked_by(egui::PointerButton::Primary) {
            if let Some(i) = at(resp.interact_pointer_pos()) {
                self.edw.seam.sel = i;
                return true;
            }
        }
        false
    }
    fn seam_cursor(&self, i: usize) -> egui::CursorIcon {
        if self.edw.seam.seams().get(i).is_some_and(|s| s["axis"] == "x") {
            egui::CursorIcon::ResizeHorizontal
        } else {
            egui::CursorIcon::ResizeVertical
        }
    }

    /// Fugen und Stücke auf der Zeichenfläche (draw in splitpw.rs)
    pub(crate) fn seam_overlay(&self, p: &egui::Painter, vr: egui::Rect) {
        let w = &self.edw.seam;
        let live = w.open && w.bed == self.project.active;
        let stored;
        let setup = if live {
            &w.draft
        } else {
            match sc::bed_split(&self.project, self.project.active) {
                Some(s) => {
                    stored = s;
                    &stored
                }
                None => return,
            }
        };
        let seams = setup["seams"].as_array().map(|a| a.as_slice()).unwrap_or(&[]);
        if seams.is_empty() {
            return;
        }
        let scr = |x: f64, y: f64| self.view.to_screen(vr, (x * PX) as f32, (y * PX) as f32);
        let pt = |q: &Value| scr(q[0].as_f64().unwrap_or(0.0), q[1].as_f64().unwrap_or(0.0));
        let orange = Color32::from_rgb(0xff, 0xb4, 0x54);
        if let Some(r) = w.res.as_ref().filter(|r| live && r.bounds().is_some()) {
            // Stücke einfärben: grün passt, rot passt nicht
            for (pc, look) in r.pieces.iter().zip(&w.looks) {
                let (fill, line) = if pc.fits {
                    (Color32::from_rgba_unmultiplied(52, 209, 123, 26), Color32::from_rgba_unmultiplied(52, 209, 123, 230))
                } else {
                    (Color32::from_rgba_unmultiplied(255, 90, 90, 51), Color32::from_rgba_unmultiplied(255, 90, 90, 242))
                };
                for face in &look.faces {
                    let rings: Vec<Vec<Pos2>> = face.iter().map(|r| on_screen(r, &scr, vr)).collect();
                    fill_poly(p, &rings, fill);
                    for l in rings {
                        if l.len() > 2 {
                            p.add(egui::Shape::closed_line(l, Stroke::new(1.3, line)));
                        }
                    }
                }
            }
            // Fugen (Trennlinie mit Verbindung), die gewählte dicker
            for l in &r.seams {
                let line: Vec<Pos2> = l["line"].as_array().into_iter().flatten().map(pt).collect();
                if line.len() < 2 {
                    continue;
                }
                if l["index"].as_u64() == Some(w.sel as u64) {
                    p.add(egui::Shape::line(line, Stroke::new(2.4, orange)));
                } else {
                    p.extend(egui::Shape::dashed_line(&line, Stroke::new(1.2, orange), 7.0, 4.0));
                }
            }
            for (pc, look) in r.pieces.iter().zip(&w.looks) {
                if let Some(c) = look.mid {
                    label(p, &pc.name, scr(c.0, c.1), pc.fits);
                }
            }
            return;
        }
        // gespeicherte Fugen: gerade gestrichelte Linien und die Namen der Zellen
        let Some(g) = crate::shapes::group_bounds(self.project.shapes()) else { return };
        let (x0, y0, x1, y1) = (g.min_x / PX, g.min_y / PX, g.max_x / PX, g.max_y / PX);
        let st = Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 180, 84, 217));
        for m in seams {
            let pos = m["pos"].as_f64().unwrap_or(f64::NAN);
            let (a, b) = if m["axis"] == "x" {
                (scr(pos, y0) + egui::vec2(0.0, 10.0), scr(pos, y1) - egui::vec2(0.0, 10.0))
            } else {
                (scr(x0, pos) - egui::vec2(10.0, 0.0), scr(x1, pos) + egui::vec2(10.0, 0.0))
            };
            p.extend(egui::Shape::dashed_line(&[a, b], st, 7.0, 4.0));
        }
        let cuts = |axis: &str, lo: f64, hi: f64| {
            let mut v: Vec<f64> = seams.iter().filter(|m| m["axis"] == axis).filter_map(|m| m["pos"].as_f64()).filter(|p| *p > lo && *p < hi).collect();
            v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let mut out = vec![lo];
            out.extend(v);
            out.push(hi);
            out
        };
        let (xs, ys) = (cuts("x", x0, x1), cuts("y", y0, y1));
        for col in 0..xs.len() - 1 {
            for row in 0..ys.len() - 1 {
                let name = crate::seamsplit::piece_name(col, ys.len() - 2 - row);
                label(p, &name, scr((xs[col] + xs[col + 1]) / 2.0, (ys[row] + ys[row + 1]) / 2.0), true);
            }
        }
    }
}

/// Ring auf dem Bildschirm. Sehr feine Ränder (nachgezeichnete Bilder) nur so genau, wie man es sieht: Punkte näher als ein
/// halbes Pixel fallen weg, neben der Zeichenfläche darf es gröber sein
fn on_screen(ring: &[[f64; 2]], scr: &dyn Fn(f64, f64) -> Pos2, vr: egui::Rect) -> Vec<Pos2> {
    let all = ring.iter().map(|q| scr(q[0], q[1]));
    if ring.len() <= 1000 {
        return all.collect();
    }
    let near = vr.expand(60.0);
    let mut out: Vec<Pos2> = vec![];
    for s in all {
        let gap = if near.contains(s) { 0.5 } else { 40.0 };
        if out.last().is_none_or(|l| l.distance(s) >= gap) {
            out.push(s);
        }
    }
    out
}

/// Fläche mit Löchern füllen (earcut wie im Fenster)
fn fill_poly(p: &egui::Painter, rings: &[Vec<Pos2>], col: Color32) {
    let (mut data, mut holes, mut pts) = (Vec::new(), Vec::new(), Vec::new());
    for (k, ring) in rings.iter().enumerate() {
        if k > 0 {
            holes.push(pts.len());
        }
        for &s in ring {
            data.push(s.x as f64);
            data.push(s.y as f64);
            pts.push(s);
        }
    }
    if pts.len() < 3 {
        return;
    }
    let mut m = egui::Mesh::default();
    for q in &pts {
        m.colored_vertex(*q, col);
    }
    for i in crate::earcut::earcut(&data, &holes, 2) {
        m.indices.push(i as u32);
    }
    p.add(egui::Shape::mesh(m));
}

/// Mitte des Rahmens der Außenringe
fn centre(region: &Value) -> Option<(f64, f64)> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for poly in region.as_array()? {
        for q in poly[0].as_array().into_iter().flatten() {
            let (x, y) = (q[0].as_f64().unwrap_or(f64::NAN), q[1].as_f64().unwrap_or(f64::NAN));
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
    }
    x0.is_finite().then_some(((x0 + x1) / 2.0, (y0 + y1) / 2.0))
}

/// Name eines Stücks im runden Kästchen
fn label(p: &egui::Painter, name: &str, at: Pos2, ok: bool) {
    let font = theme::font(14.0, theme::W::Bold);
    let g = p.layout_no_wrap(name.to_string(), font, Color32::from_rgb(0xff, 0xcf, 0x8f));
    let w = g.size().x + 14.0;
    let r = egui::Rect::from_center_size(at, egui::vec2(w, 24.0));
    p.rect_filled(r, 7.0, if ok { Color32::from_rgba_unmultiplied(20, 24, 30, 199) } else { Color32::from_rgba_unmultiplied(120, 20, 20, 217) });
    p.galley(at - g.size() / 2.0, g, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(name: &str) -> Value {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/seam-twins.json")).unwrap();
        let all: Vec<Value> = serde_json::from_str(&text).unwrap();
        all.into_iter().find(|c| c["name"] == name).unwrap()
    }
    fn setup(name: &str) -> (Project, Settings, Texts) {
        let c = case(name);
        let st: std::collections::HashMap<String, String> = c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
        let Ok(p) = Project::parse(&c["project"].to_string()) else { panic!("project") };
        (p, Settings::from_map(st), Texts::new("en"))
    }

    #[test]
    fn every_language_has_the_seam_texts() {
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for k in ["seam.title", "seam.hint", "seam.made", "seam.i.noOutline", "seam.confirmRemake", "seam.joint.butt", "dlg.close", "dlg.cancel", "log.warning"] {
                assert!(tx.has_key(k), "{l}: {k}");
            }
        }
    }

    #[test]
    fn opens_fits_the_bed_and_makes_pieces_on_their_own_beds() {
        let (mut p, st, tx) = setup("mill-board");
        let mut seed = 5u64;
        let mut w = SeamWin::default();
        let log = w.open(&mut p, st, &tx, &mut seed);
        assert!(log.is_empty() && w.open, "{log:?}");
        assert_eq!(w.seams().len(), 1);
        assert_eq!((w.cols, w.rows), (2, 1));
        let shapes_before = p.shapes().to_vec();
        // eine Fuge dazu, wieder weg
        let (_, make) = w.act(Act::AddY, &mut p, &tx, &mut seed);
        assert!(!make && w.seams().len() == 2 && w.sel == 1);
        w.act(Act::Del, &mut p, &tx, &mut seed);
        assert_eq!(w.seams().len(), 1);
        // Verbindung ändern: bereinigt und gemerkt
        let mut raw = w.cur().unwrap().clone();
        raw["joint"] = "butt".into();
        raw["clearance"] = json!(99);
        w.act(Act::Field(raw), &mut p, &tx, &mut seed);
        assert_eq!(w.cur().unwrap()["joint"], "butt");
        assert_eq!(w.cur().unwrap()["clearance"], json!(5.0));
        assert!(w.settings().get("cnc_craft_seam").unwrap().contains("\"butt\""));
        // Stücke machen
        let (_, make) = w.act(Act::Make, &mut p, &tx, &mut seed);
        assert!(make && w.ask.is_none());
        let (log, _) = w.make(&mut p, &tx, &mut 90_000).unwrap();
        assert!(log[0].contains("A1, B1"), "{log:?}");
        assert_eq!(p.beds.len(), 3);
        assert_eq!(p.shapes(), &shapes_before[..], "the original stays");
        let split = sc::bed_split(&p, 0).unwrap();
        assert!(split["made"].is_string());
        let id = split["id"].as_str().unwrap().to_string();
        assert_eq!(sc::piece_beds(&p, &id), vec![1, 2]);
        assert_eq!(sc::bed_piece(&p, 1), Some((id.clone(), "A1".to_string())));
        // in die Datei und zurück
        let back = Project::parse(&p.to_text()).ok().unwrap();
        assert_eq!(back.beds.len(), 3);
        assert_eq!(sc::bed_split(&back, 0).unwrap()["made"], split["made"]);
        assert_eq!(back.bed_entry(2).unwrap()["piece"]["name"], "B1");
        assert_eq!(back.beds[1], p.beds[1]);
        // noch einmal: fragt, dann dieselben Betten neu
        let mut w = SeamWin::default();
        w.open(&mut p, Settings::from_map(Default::default()), &tx, &mut seed);
        assert!(w.remake && w.stored);
        let (_, make) = w.act(Act::Make, &mut p, &tx, &mut seed);
        assert!(!make && w.ask == Some(Ask::Remake(2)));
        let (_, make) = w.act(Act::Yes, &mut p, &tx, &mut seed);
        assert!(make);
        w.make(&mut p, &tx, &mut 90_000).unwrap();
        assert_eq!(p.beds.len(), 3);
        // vom Stück-Bett aus: zurück zum Original
        p.set_active(2);
        let mut w = SeamWin::default();
        let log = w.open(&mut p, Settings::from_map(Default::default()), &tx, &mut seed);
        assert_eq!(p.active, 0);
        assert!(log[0].contains("Bed 1"), "{log:?}");
        // entfernen: fragt, dann sind die Stück-Betten normale Betten
        w.act(Act::Remove, &mut p, &tx, &mut seed);
        assert_eq!(w.ask, Some(Ask::Remove(2)));
        let (log, _) = w.act(Act::Yes, &mut p, &tx, &mut seed);
        assert_eq!(log, vec![tx.t("seam.removed")]);
        assert!(sc::bed_split(&p, 0).is_none() && sc::bed_piece(&p, 1).is_none());
        assert_eq!(p.beds.len(), 3);
    }

    /// very fine outlines: as exact as one can see, and few points, also when zoomed in
    #[test]
    fn fine_outlines_are_drawn_as_exact_as_the_screen() {
        let n = 200_000;
        let ring: Vec<[f64; 2]> = (0..n).map(|i| i as f64 / n as f64 * std::f64::consts::TAU).map(|a| [500.0 * a.cos(), 500.0 * a.sin()]).collect();
        let vr = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        for (scale, x0) in [(0.5, 400.0), (20.0, -9600.0)] {
            let scr = |x: f64, y: f64| egui::pos2((x * scale + x0) as f32, (300.0 - y * scale) as f32);
            let l = on_screen(&ring, &scr, vr);
            assert!(l.len() > 400 && l.len() < 8000, "{scale}: {}", l.len());
            // every point one can see lies on the drawn line
            for s in ring.iter().map(|q| scr(q[0], q[1])).filter(|s| vr.contains(*s)).step_by(19) {
                let off = l.iter().map(|q| q.distance(s)).fold(f32::MAX, f32::min);
                assert!(off < 0.6, "{scale}: {s:?} {off}");
            }
        }
        // ordinary outlines stay as they are
        assert_eq!(on_screen(&ring[..900], &|x, y| egui::pos2(x as f32, y as f32), vr).len(), 900);
    }

    /// "make the pieces" pressed while a large drawing is still being calculated: it goes on by itself, unless something else was done
    #[test]
    fn making_waits_for_the_calculation() {
        let (mut p, st, tx) = setup("mill-board");
        let mut seed = 5u64;
        let mut w = SeamWin::default();
        w.open(&mut p, st, &tx, &mut seed);
        (w.goal, w.making) = (Some(99), true);
        assert!(!w.making_on(&mut p, &tx).1 && w.making && w.ask.is_none());
        w.goal = None;
        assert!(w.making_on(&mut p, &tx).1 && !w.making);
        assert!(!w.making_on(&mut p, &tx).1, "only once");
        // another input in between takes it back
        (w.goal, w.making) = (Some(99), true);
        w.act(Act::AddY, &mut p, &tx, &mut seed);
        assert!(!w.making && !w.making_on(&mut p, &tx).1);
        // a question about pieces that are no longer true is not answered with yes
        w.ask = Some(Ask::Remake(2));
        w.dirty = true;
        assert!(!w.act(Act::Yes, &mut p, &tx, &mut seed).1 && w.ask.is_none());
    }

    #[test]
    fn fewer_pieces_drop_their_beds() {
        let (mut p, st, tx) = setup("mill-grid-own-de");
        let mut seed = 5u64;
        let mut w = SeamWin::default();
        w.open(&mut p, st, &tx, &mut seed);
        w.cols = 3;
        w.rows = 2;
        w.act(Act::Even, &mut p, &tx, &mut seed);
        let (_, make) = w.act(Act::Make, &mut p, &tx, &mut seed);
        let make = make || matches!(w.ask, Some(Ask::NoFit(_))) && w.act(Act::Yes, &mut p, &tx, &mut seed).1;
        assert!(make);
        w.make(&mut p, &tx, &mut 90_000).unwrap();
        assert_eq!(p.beds.len(), 7);
        let mut w = SeamWin::default();
        w.open(&mut p, Settings::from_map(Default::default()), &tx, &mut seed);
        w.cols = 2;
        w.rows = 1;
        w.act(Act::Even, &mut p, &tx, &mut seed);
        let (_, mut make) = w.act(Act::Make, &mut p, &tx, &mut seed);
        while !make && w.ask.is_some() {
            make = w.act(Act::Yes, &mut p, &tx, &mut seed).1;
        }
        assert!(make);
        w.make(&mut p, &tx, &mut 90_000).unwrap();
        assert_eq!(p.beds.len(), 3);
        let names: Vec<String> = (1..3).map(|i| sc::bed_piece(&p, i).unwrap().1).collect();
        assert_eq!(names, ["A1", "B1"]);
    }

    /// Stücke machen über das Programm, mit `cols` × `rows`; Fragen werden mit Ja beantwortet
    fn split(t: &mut crate::slots::tests::T, name: &str, cols: u32, rows: u32) {
        let app = &mut t.app;
        app.edw.seam.open(&mut app.project, setup(name).1, &app.tx, &mut app.ed.seed);
        (app.edw.seam.cols, app.edw.seam.rows) = (cols, rows);
        let mut act = |a| app.edw.seam.act(a, &mut app.project, &app.tx, &mut app.ed.seed).1;
        act(Act::Even);
        let mut make = act(Act::Make);
        for _ in 0..3 {
            make = make || act(Act::Yes);
        }
        assert!(make);
        app.seam_make();
    }

    #[test]
    fn splitting_can_be_undone_also_with_fewer_pieces() {
        const CASE: &str = "mill-grid-own-de";
        let mut t = crate::slots::tests::app();
        t.app.project = setup(CASE).0;
        t.app.ed.reset();
        let look = |t: &crate::slots::tests::T| (t.app.project.beds.to_vec(), t.app.project.bed_entries(), crate::guides::of(&t.app.project), t.app.project.active);
        let start = look(&t);
        split(&mut t, CASE, 3, 2);
        let six = look(&t);
        assert_eq!((six.0.len(), t.app.ed.pos), (7, 1));
        t.app.history_to(0);
        assert!(look(&t) == start && sc::bed_split(&t.app.project, 0).is_none());
        t.app.history_to(1);
        assert!(look(&t) == six);
        // dahinter ein eigenes Bett mit Hilfslinie, dazu Platten: eine auf einem Stück, eine auf dem eigenen
        let own = t.app.project.add_bed();
        t.app.project.set_active(own);
        let c = crate::edit::circle(&mut 3, 50.0, 50.0, 5.0);
        t.app.ed.add(&mut t.app.project, vec![c]);
        t.app.project.data.insert(crate::guides::KEY.into(), json!([{ "axis": "x", "pos": 5, "bed": own }]));
        t.app.project.set_active(0);
        let key = |bed| crate::stockplate::key("mill", bed);
        let plates = || (0..9).map(|b| crate::natstore::Store::load().get(&key(b)).unwrap_or("").to_string()).collect::<Vec<_>>();
        let mut st = crate::natstore::Store::load();
        let last = (1..own).find(|&i| sc::bed_piece(&t.app.project, i).unwrap().1 == "C2").unwrap();
        st.set(&key(last), "Stück".into());
        st.set(&key(own), "Eigenes".into());
        st.save().unwrap();
        let (seven, plates7) = (look(&t), plates());
        // neu geteilt mit weniger Stücken: vier Betten fallen weg, das eigene rückt samt Platte nach
        split(&mut t, CASE, 2, 1);
        let two = look(&t);
        assert_eq!((two.0.len(), two.2[0].bed, two.0[3].len()), (4, 3, 1));
        assert_eq!(plates()[..4], ["", "", "", "Eigenes"]);
        let plates3 = plates();
        for _ in 0..2 {
            t.app.history_to(2);
            assert_eq!((look(&t).2, look(&t).3), (seven.2.clone(), 0));
            assert!(look(&t) == seven);
            assert_eq!(plates(), plates7);
            let back = Project::parse(&t.app.project.to_text()).unwrap_or_else(|_| panic!("opens"));
            assert_eq!((&back.beds, sc::bed_piece(&back, last).unwrap().1.as_str()), (&t.app.project.beds, "C2"));
            t.app.history_to(3);
            assert!(look(&t) == two);
            assert_eq!(plates(), plates3);
        }
        // Aufteilung entfernen ist auch ein Schritt
        t.app.edw.seam.open(&mut t.app.project, setup(CASE).1, &t.app.tx, &mut t.app.ed.seed);
        t.app.seam_act(Act::Remove);
        assert_eq!((t.app.ed.pos, &t.app.edw.seam.ask), (3, &Some(Ask::Remove(2))));
        t.app.seam_act(Act::Yes);
        assert!(t.app.ed.pos == 4 && sc::bed_split(&t.app.project, 0).is_none() && sc::bed_piece(&t.app.project, 1).is_none());
        assert_eq!(look(&t).0, two.0);
        t.app.history_to(3);
        assert!(look(&t) == two);
        // ganz zurück: das Original und das eigene Bett (leer)
        t.app.history_to(0);
        assert_eq!(t.app.project.beds[0], start.0[0]);
        assert!(t.app.project.beds[1..].iter().all(Vec::is_empty) && sc::bed_split(&t.app.project, 0).is_none());
        assert!((1..t.app.project.beds.len()).all(|i| sc::bed_piece(&t.app.project, i).is_none()));
        t.app.history_to(3);
        assert_eq!(look(&t).0, two.0);
        assert_eq!(plates(), plates3);
    }

    #[test]
    fn refuses_like_the_app() {
        let (mut p, st, tx) = setup("mill-no-outline");
        let mut w = SeamWin::default();
        let log = w.open(&mut p, st, &tx, &mut 5);
        assert!(!w.open);
        assert_eq!(log, vec![tx.t("seam.i.noOutline")]);
        let mut p = Project::empty();
        let log = w.open(&mut p, Settings::from_map(Default::default()), &tx, &mut 5);
        assert_eq!(log, vec![tx.t("seam.empty")]);
    }

    #[test]
    fn seams_are_dragged_in_half_millimetres_inside_the_drawing() {
        let (mut p, st, tx) = setup("mill-board");
        let mut w = SeamWin::default();
        w.open(&mut p, st, &tx, &mut 5);
        let pos = w.seams()[0]["pos"].as_f64().unwrap();
        assert_eq!(w.hit(pos + 0.5, 80.0, 1.0), Some(0));
        assert_eq!(w.hit(pos + 5.0, 80.0, 1.0), None);
        assert!(w.drag_to(&p, 0, 200.26, 0.0, false));
        assert_eq!(w.seams()[0]["pos"], json!(200.5));
        assert!(w.drag_to(&p, 0, 200.26, 0.0, true));
        assert_eq!(w.seams()[0]["pos"], json!(200.26));
        w.drag_to(&p, 0, 9999.0, 0.0, false);
        let b = w.drawing_box(&p).unwrap();
        assert_eq!(w.seams()[0]["pos"].as_f64(), Some(b[2] - 1.0));
    }

    #[test]
    fn the_window_draws() {
        for name in ["mill-board", "laser", "plasma"] {
            let (mut p, st, tx) = setup(name);
            let mut w = SeamWin::default();
            w.open(&mut p, st, &tx, &mut 5);
            assert!(w.open, "{name}");
            let ctx = egui::Context::default();
            for _ in 0..2 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() };
                let _ = ctx.run_ui(input, |ui| {
                    let (acts, close) = seam_ui(ui.ctx(), &tx, &w, &p);
                    assert!(acts.is_empty() && !close);
                });
            }
            w.ask = Some(Ask::Remake(2));
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                let _ = seam_ui(ui.ctx(), &tx, &w, &p);
            });
        }
    }
}
