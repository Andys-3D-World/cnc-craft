//! FENSTER „PLATINE FRÄSEN“ im Probestück – wie src-ui/pcb.rs (Formular) und src-ui/pcbh.rs (Ablauf) der App:
//! links Dateien mit Rolle, Seite, Lage, Isolation, Löcher je Größe, Kontur; rechts die Vorschau (ziehen = verschieben,
//! Rad = Zoom, Doppelklick = einpassen). Die Isolationsbahnen rechnet ein eigener Faden (pcbiso.rs der App), damit das
//! Fenster nicht hängt. „Einfügen“ legt fehlende Bohrer in der Bibliothek des Probestücks an und fügt die Formen ein –
//! ein Rückgängig-Schritt. Rechnungen: pcbcore.rs. Nichts geht an die Maschine.
use crate::libdata::{Kind, Libs};
use crate::natstore::Store;
use crate::pcbcore::{self as pc, Core, Made, PcbFile};
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{self, MUTED, WARNING};
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke};
use serde_json::{json, Value};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub struct PcbWin {
    core: Core,
    tools: Vec<Value>,
    run: u64,
    rx: Option<(u64, mpsc::Receiver<Option<Vec<(usize, Made)>>>)>,
    /// beide Seiten: diese zeigt die Vorschau (0 = oben, 1 = unten)
    show: usize,
    /// neu rechnen ab (kurz warten, wie der Zeitgeber im Fenster)
    due: Option<Instant>,
    /// Vorschau: Maßstab (Punkte je mm) und Verschiebung; None = einpassen
    view: Option<(f32, egui::Vec2)>,
    /// Eingabetexte der Zahlenfelder
    texts: Vec<String>,
    /// Dateien, mit denen nichts anzufangen war (schon übersetzt), und wann die letzte kam
    notes: Vec<String>,
    noted: Option<Instant>,
    /// Stand der Einstellungen, als `tools` gelesen wurde (natstore::rev)
    rev: u64,
    /// Bilder: die Felder links so weit nach unten rollen
    down: Option<f32>,
    /// zählt hoch, sobald es neue Ergebnisse zu zeichnen gibt
    fresh: u64,
    /// fertig gezeichnete Vorschau und wozu sie gehört
    drawn: (String, Vec<Shape>),
}

/// So viele Meldungen zu unlesbaren Dateien stehen höchstens im Fenster (alle stehen in der Konsole)
const NOTES: usize = 4;

impl PcbWin {
    fn new(files: Vec<PcbFile>, tx: &Texts) -> Self {
        let st = Settings::load();
        let tools = Libs::load(&st, tx).tools.items;
        let o = pc::opts(st.json(pc::KEY).as_ref(), &tools);
        let mut core = Core { files, o, ..Default::default() };
        core.auto_side();
        core.board_and_holes(&tools);
        let texts = pc::NUMS.iter().map(|(k, _, _)| crate::jsmath::js_num(core.on(k))).collect();
        PcbWin { core, tools, run: 0, rx: None, show: 0, due: Some(Instant::now()), view: None, texts, notes: vec![], noted: None, rev: crate::natstore::rev(), down: None, fresh: 0, drawn: Default::default() }
    }
    /// weitere Dateien dazu
    fn add(&mut self, files: Vec<PcbFile>) {
        // Meldungen von vorhin sind erledigt; was zusammen hineingezogen wurde, bleibt zusammen stehen
        if self.noted.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
            self.notes.clear();
        }
        self.core.more(files);
        self.core.auto_side();
        self.view = None;
        self.due = Some(Instant::now() + Duration::from_millis(250));
    }
    fn note(&mut self, text: String) {
        self.add(vec![]);
        if !self.notes.contains(&text) && self.notes.len() < NOTES {
            self.notes.push(text);
        }
        self.noted = Some(Instant::now());
    }
    /// Werkzeuge neu lesen, wenn sich die Bibliothek geändert hat (zum Beispiel ein V-Stichel angelegt, während das Fenster
    /// offen ist)
    fn fresh_tools(&mut self, tx: &Texts) {
        let rev = crate::natstore::rev();
        if rev == self.rev {
            return;
        }
        self.rev = rev;
        let tools = Libs::load(&Settings::load(), tx).tools.items;
        if tools != self.tools {
            // der erste V-Stichel: gleich nehmen statt des Notbehelfs von vorher
            let has_v = |l: &[Value]| l.iter().any(|t| t["type"] == "vbit");
            if has_v(&tools) && !has_v(&self.tools) {
                for k in ["isoTool", "maskTool", "silkTool"] {
                    self.core.o.insert(k.into(), json!(""));
                }
            }
            self.core.o = pc::opts(Some(&Value::Object(self.core.o.clone())), &tools);
            self.tools = tools;
            self.due = Some(Instant::now());
        }
    }
    fn busy(&self) -> bool {
        self.rx.is_some()
    }
    /// Seite in der Vorschau
    fn side(&self) -> usize {
        let l = self.core.sides();
        if l.contains(&self.show) { self.show } else { l[0] }
    }
    /// alles neu (compute in pcbh.rs): Platine, Löcher, dann die Isolation im Hintergrund
    fn compute(&mut self, tx: &Texts) {
        self.core.board_and_holes(&self.tools);
        self.fresh += 1;
        self.run += 1;
        self.rx = None;
        self.due = None;
        match self.core.work(&self.tools) {
            Ok(list) if !list.is_empty() => {
                let (s, r) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = s.send(list.into_iter().map(|w| Some((w.side, pc::make(w)?))).collect());
                });
                self.rx = Some((self.run, r));
            }
            Ok(_) => {}
            Err(k) => self.core.iso_err = tx.t(k),
        }
    }
    fn poll(&mut self) {
        let Some((run, r)) = &self.rx else { return };
        match r.try_recv() {
            Ok(res) => {
                if *run == self.run {
                    match res {
                        Some(l) => l.into_iter().for_each(|(i, m)| self.core.made[i] = m),
                        None => self.core.iso_err = "pcb isolation: no answer".into(),
                    }
                    self.fresh += 1;
                }
                self.rx = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => self.rx = None,
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }
}

/// Was der Benutzer im Fenster getan hat
enum Act {
    Insert,
    Close,
    More,
    /// dieses Bett zum Fräs-Bett machen
    ToMill,
    /// die Beispiel-Platine laden
    Sample,
    /// einen V-Stichel in die Bibliothek legen
    AddV,
}

impl App {
    /// Datei fürs Platinen-Fenster? Dann gehört sie hierher (true), sonst normal einlesen (wie impmgr.rs)
    pub(crate) fn pcb_import(&mut self, name: &str, bytes: &[u8]) -> bool {
        let ext = crate::import::ext_of(name);
        let mill = self.project.bed_mode(self.project.active) == "mill";
        let pcb_ext = pc::EXTS.contains(&ext.as_str());
        // manche Platinen-Programme nennen ihre Bohrdatei .nc oder .tap
        let drill_nc = crate::import::GCODE.contains(&ext.as_str()) && mill && {
            let head = &bytes[..bytes.len().min(4000)];
            crate::pcbparse::surely_excellon(&crate::import::decode_text(head))
        };
        if !pcb_ext && !drill_nc {
            return false;
        }
        // Das Fenster geht in jedem Fall auf und sagt, was nicht passt (Issue #49: vorher stand es nur in der Konsole, und es
        // sah aus, als täte das Programm nichts)
        match pc::files_from(name, bytes) {
            Err(e) => {
                let m = if e == "zip" { self.tx.t("m3d.errZip") } else { self.tx.t("svg.errTooBig") };
                self.pcb_note(format!("{} {name}: {m}", self.tx.t("imp.error")));
            }
            Ok(files) if files.is_empty() => self.pcb_note(self.tx.tv("pcb.notPcb", &[("name", name.to_string())])),
            Ok(files) => match &mut self.a9.pcb {
                Some(w) => w.add(files),
                None => self.a9.pcb = Some(PcbWin::new(files, &self.tx)),
            },
        }
        true
    }

    /// Meldung zu einer Datei: in die Konsole und ins Fenster
    fn pcb_note(&mut self, text: String) {
        self.log(text.clone());
        self.pcb_open();
        if let Some(w) = &mut self.a9.pcb {
            w.note(text);
        }
    }

    /// „Extras → Platine fräsen“: das Fenster, noch ohne Dateien
    pub(crate) fn pcb_open(&mut self) {
        if self.a9.pcb.is_none() {
            self.a9.pcb = Some(PcbWin::new(vec![], &self.tx));
        }
    }

    /// das Fenster mit der Beispiel-Platine (pcbsample.rs), beide Seiten; die übrigen Werte bleiben die gemerkten
    pub(crate) fn pcb_sample(&mut self) {
        let mut w = PcbWin::new(crate::pcbsample::files(), &self.tx);
        w.core.o.insert("side".into(), json!("both"));
        self.a9.pcb = Some(w);
    }

    /// V-Stichel für die Leiterbahnen anlegen; das Fenster nimmt ihn gleich (fresh_tools)
    fn pcb_add_v(&mut self) {
        let mut libs = Libs::load(&Settings::load(), &self.tx);
        let Some(t) = crate::catalogwin::engraver(&libs, &self.tx) else { return };
        if libs.add(Kind::Tools, &t).is_none() {
            return;
        }
        let mut own = Store::load();
        libs.store(Kind::Tools, &mut own);
        match own.save() {
            Ok(_) => self.log(format!("{} {}", self.tx.t("pcb.addV"), "✓")),
            Err(e) => self.log(self.tx.tv("nat.errSave", &[("e", e)])),
        }
    }

    /// wie ein Klick auf „Fräse“ oben rechts; ein Fräs-Bett in Schritt 2 („Lasern“) geht zurück zu Schritt 1
    fn pcb_to_mill(&mut self) {
        if self.project.laser_step() {
            self.step_show(false);
        } else {
            self.set_machine_mode("mill");
        }
    }

    pub(crate) fn pcb_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.a9.pcb.take() else { return };
        w.fresh_tools(&self.tx);
        w.poll();
        if w.due.is_some_and(|d| Instant::now() >= d) {
            w.compute(&self.tx);
        }
        if w.busy() || w.due.is_some() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        let mut act = None;
        let mut open = true;
        let bed = self.project.bed;
        let mill = self.project.bed_mode(self.project.active) == "mill";
        crate::theme::window(self.tx.t("pcb.title")).id(egui::Id::unique("nat-pcb")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            act = form_and_preview(ui, &self.tx, &mut w, bed, mill);
        });
        if !open {
            act = Some(Act::Close);
        }
        match act {
            Some(Act::Close) => return,
            Some(Act::More) => {
                let files = crate::filedlg::FileDialog::new().add_filter(self.tx.t("pcb.filter"), &crate::import::dialog_exts(&pc::EXTS).iter().map(String::as_str).collect::<Vec<_>>()).pick_files();
                w.notes.clear();
                self.a9.pcb = Some(w);
                for p in files.unwrap_or_default() {
                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    match std::fs::read(&p) {
                        Ok(b) => {
                            self.pcb_import(&name, &b);
                        }
                        Err(e) => self.log(format!("{} {name}: {e}", self.tx.t("imp.error"))),
                    }
                }
                return;
            }
            Some(Act::ToMill) => self.pcb_to_mill(),
            Some(Act::Sample) => return self.pcb_sample(),
            Some(Act::AddV) => self.pcb_add_v(),
            Some(Act::Insert) => {
                if mill && self.pcb_insert(&w) {
                    return;
                }
            }
            None => {}
        }
        self.a9.pcb = Some(w);
    }

    /// Bild fürs Handbuch und zur Prüfung (lookscene.rs)
    pub(crate) fn pcb_scene(&mut self, s: &Value) {
        for f in s["pcb"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if let Ok(b) = std::fs::read(f) {
                self.pcb_import(f.rsplit('/').next().unwrap_or(f), &b);
            }
        }
        let Some(mut w) = self.a9.pcb.take() else { return };
        for (k, v) in s["set"].as_object().into_iter().flatten() {
            w.core.o.insert(k.clone(), v.clone());
        }
        for (t, (k, _, _)) in w.texts.iter_mut().zip(pc::NUMS) {
            *t = crate::jsmath::js_num(w.core.on(k));
        }
        w.show = s["show"].as_u64().unwrap_or(0) as usize;
        w.down = s["scroll"].as_f64().map(|v| v as f32);
        w.compute(&self.tx);
        while w.busy() {
            w.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        if s["insert"] == true && self.pcb_insert(&w) {
            return;
        }
        self.a9.pcb = Some(w);
    }

    /// Einfügen (ok in pcbh.rs): Werte merken, fehlende Bohrer anlegen, Formen als ein Schritt einfügen. true = Fenster zu
    fn pcb_insert(&mut self, w: &PcbWin) -> bool {
        if w.core.board.is_none() || w.busy() {
            return false;
        }
        // neue Betten, während ein Job läuft: wie beim Zuschnittplan erst warten
        if (w.core.both() || w.core.flag("maskOn") || w.core.flag("silkOn")) && (self.link.has_job() || self.plot.sending()) {
            self.log(self.tx.t("pnl.jobRuns"));
            return false;
        }
        let mut own = Store::load();
        own.set(pc::KEY, Value::Object(w.core.o.clone()).to_string());
        let mut tools = w.tools.clone();
        let mut made: Vec<(f64, Value)> = vec![];
        let need = w.core.new_drills();
        if !need.is_empty() {
            let mut libs = Libs::load(&Settings::load(), &self.tx);
            for d in need {
                if let Some(id) = libs.add(Kind::Tools, &pc::drill_spec(d, &self.tx)) {
                    if let Some(t) = libs.tools.get(&id) {
                        made.push((d, t.clone()));
                        tools.push(t.clone());
                    }
                }
            }
            libs.store(Kind::Tools, &mut own);
        }
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.errSave", &[("e", e)]));
        }
        let Some((sheets, skipped)) = w.core.sheets(&tools, &made) else {
            self.log(self.tx.t("pcb.noRust"));
            return false;
        };
        if sheets.is_empty() {
            self.log(self.tx.t("pcb.nothing"));
            return false;
        }
        let cnt = |f: &dyn Fn(&str) -> bool| sheets.iter().flat_map(|s| s.front.iter().chain(&s.back)).filter(|d| f(d["kind"].as_str().unwrap_or(""))).count().to_string();
        let m = self.tx.tv("pcb.inserted", &[("iso", cnt(&|k| k == "iso")), ("holes", cnt(&|k| k == "hole" || k == "slot")), ("out", cnt(&|k| k == "outline"))]);
        let beds = if sheets.len() > 1 { bed_list(&sheets.iter().map(|s| s.name).collect::<Vec<_>>(), &self.tx) } else { String::new() };
        let both = sheets[0].setup.is_some();
        if both || sheets.len() > 1 {
            self.pcb_beds(sheets, w.core.on("thick"));
        } else {
            let seed = &mut self.ed.seed;
            let shapes = pc::shapes_of(&sheets[0].front, w.core.on("thick"), || crate::edit::new_id(seed));
            self.ed.add(&mut self.project, shapes);
            self.refresh(false);
        }
        self.log(m);
        if !beds.is_empty() {
            self.log(self.tx.tv("pcb.beds", &[("list", beds)]));
        }
        if !made.is_empty() {
            self.log(self.tx.tv("pcb.madeDrills", &[("n", made.len().to_string())]));
        }
        if skipped > 0 {
            self.log(self.tx.tv("pcb.warnSkip", &[("n", skipped.to_string())]));
        }
        if w.core.flag("isoOn") {
            w.core.bridges(&self.tx).into_iter().for_each(|m| self.log(m));
        }
        self.log(self.tx.t("pcb.hint"));
        if both {
            self.log(self.tx.t("pcb.hintTurn"));
        }
        true
    }

    /// Mehrere Betten oder zweiseitig: das leere Bett nehmen, sonst neue anlegen. Alles zusammen ist ein Schritt zum
    /// Rückgängigmachen
    fn pcb_beds(&mut self, sheets: Vec<pc::Sheet>, thick: f64) {
        let (was, here) = (crate::edit::Sheets::of(&self.project), self.project.active);
        let many = sheets.len() > 1;
        let mut free = self.project.shapes().is_empty().then_some(here);
        let mut first = None;
        for (n, s) in sheets.iter().enumerate() {
            let i = free.take().unwrap_or_else(|| self.project.add_bed());
            first = first.or(Some(i));
            self.project.set_bed_field(i, "mode", Some(json!(if s.laser { "laser" } else { "mill" })));
            let seed = &mut self.ed.seed;
            let mut made = pc::shapes_of(&s.front, thick, || crate::edit::new_id(seed));
            // die Rückseite ist beim Einfügen die verdeckte Seite
            let mut back = pc::shapes_of(&s.back, thick, || crate::edit::new_id(seed));
            back.iter_mut().for_each(|b| b["side"] = json!("back"));
            made.append(&mut back);
            if s.laser {
                // die Öffnungen ausgefüllt, die Schrift als Linien; vorsichtige Werte zum Herantasten
                let mask = s.name.starts_with("pcb.role.mask");
                let values = if mask { json!({ "mode": "fill", "power": 20, "speed": 2000, "passes": 1, "interval": 0.08 }) } else { json!({ "mode": "line", "power": 20, "speed": 1500, "passes": 1 }) };
                let name = self.tx.t(if mask { "pcb.layer.mask" } else { "pcb.layer.silk" });
                let id = self.project.ensure_layer(&name, values.as_object().unwrap_or(&Default::default()), &mut self.ed.seed);
                made.iter_mut().for_each(|m| m["laserLayerId"] = json!(id));
            }
            self.project.set_back_flag(i, false);
            self.project.beds[i].extend(made);
            let setup = s.setup.as_ref().map(|s| crate::gcode::js_roundtrip(serde_json::to_value(s).unwrap_or(Value::Null)));
            if setup.is_some() || self.project.bed_entry(i).is_some_and(|b| b.get("twoSided").is_some()) {
                self.project.set_bed_field(i, "twoSided", setup);
            }
            if many && self.project.bed_name(i).is_empty() {
                let name: String = format!("{}. {}", n + 1, self.tx.t(s.name)).chars().take(40).collect();
                self.project.set_bed_field(i, "name", Some(json!(name)));
            }
            crate::drawlayers::settle(&mut self.project, i, &[]);
        }
        self.project.set_active(first.unwrap_or(here));
        self.ed.sel = self.project.shapes().iter().enumerate().filter(|(_, s)| !crate::project::on_back(s)).map(|(i, _)| i).collect();
        self.ed.record_sheets(&self.project, was, &[]);
        self.ed.came_from(here);
        self.refresh(true);
    }
}

/// „1. Kupfer · 2. Lötstopp unten …“
fn bed_list(names: &[&str], tx: &Texts) -> String {
    names.iter().enumerate().map(|(i, k)| format!("{}. {}", i + 1, tx.t(k))).collect::<Vec<_>>().join(" · ")
}

fn tool_label(x: &Value) -> String {
    format!("{} · Ø{}", crate::jobtext::js_string(x.get("name").unwrap_or(&Value::Null)), crate::jobtext::js_string(x.get("diameter").unwrap_or(&Value::Null)))
}

fn tool_combo(ui: &mut egui::Ui, salt: &str, list: &[&Value], now: &Value) -> Option<Value> {
    let shown = list.iter().find(|x| x.get("id") == Some(now)).map(|x| tool_label(x)).unwrap_or_default();
    let mut pick = None;
    crate::controls::combo(salt).selected_text(shown).width(180.0).show_ui(ui, |ui| {
        for x in list {
            if ui.selectable_label(x.get("id") == Some(now), tool_label(x)).clicked() {
                pick = x.get("id").cloned();
            }
        }
    });
    pick
}

/// Beschriftung vor einem Feld: feste Breite, linksbündig
fn cell(ui: &mut egui::Ui, w: f32, text: impl Into<egui::WidgetText>) -> egui::Response {
    ui.allocate_ui_with_layout(vec2(w, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(w);
        ui.add(egui::Label::new(text).truncate())
    })
    .inner
}

fn form_and_preview(ui: &mut egui::Ui, tx: &Texts, w: &mut PcbWin, bed: [f64; 2], mill: bool) -> Option<Act> {
    let mut act = None;
    let mut recompute = false;
    let mut later = false;
    ui.horizontal_top(|ui| {
        // `column` und nicht der Rollbereich allein: der übernähme das Nebeneinander, und alle Felder lägen in einer Zeile
        let ctx = ui.ctx().clone();
        theme::column(ui, 392.0, theme::tall(&ctx, 600.0, 0.0), |ui| {
            if let Some(d) = w.down.take() {
                ui.scroll_with_delta(vec2(0.0, -d));
            }
            // kein Fräs-Bett: gleich hier umstellen
            if !mill {
                ui.label(RichText::new(format!("⚠ {}", tx.t("pcb.onlyMill"))).color(WARNING));
                if crate::pagelook::button(ui, &tx.t("pcb.toMill"), true, false, true).clicked() {
                    act = Some(Act::ToMill);
                }
                ui.add_space(8.0);
            }
            theme::section(ui, &tx.t("pcb.files"));
            for n in &w.notes {
                ui.label(RichText::new(format!("⚠ {n}")).color(WARNING));
            }
            for i in 0..w.core.files.len() {
                let f = &w.core.files[i];
                let short = f.name.rsplit(['/', '\\']).next().unwrap_or(&f.name).to_string();
                let drill = f.drill.is_some();
                let mut role = f.role.clone();
                ui.horizontal(|ui| {
                    cell(ui, 170.0, short).on_hover_text(&f.name);
                    crate::controls::combo(("pcb-role", i)).selected_text(tx.t(&format!("pcb.role.{role}"))).width(150.0).show_ui(ui, |ui| {
                        for r in pc::ROLES.iter().filter(|r| if drill { **r == "drill" || **r == "ignore" } else { **r != "drill" }) {
                            ui.selectable_value(&mut role, r.to_string(), tx.t(&format!("pcb.role.{r}")));
                        }
                    });
                });
                if role != w.core.files[i].role {
                    w.core.files[i].role = role;
                    w.view = None;
                    recompute = true;
                }
            }
            if !w.core.files.is_empty() {
                ui.label(RichText::new(tx.t("pcb.filesHint")).color(MUTED).small());
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(tx.t("mesh.pick")).clicked() {
                    act = Some(Act::More);
                }
                if w.core.files.is_empty() && ui.button(tx.t("pcb.sample")).on_hover_text(tx.t("ex.board.how")).clicked() {
                    act = Some(Act::Sample);
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(tx.t("pcb.side"));
                let mut side = w.core.side().to_string();
                crate::controls::combo("pcb-side").selected_text(tx.t(&format!("pcb.side.{side}"))).show_ui(ui, |ui| {
                    ui.selectable_value(&mut side, "top".into(), tx.t("pcb.side.top"));
                    ui.selectable_value(&mut side, "bottom".into(), tx.t("pcb.side.bottom"));
                    ui.selectable_value(&mut side, "both".into(), tx.t("pcb.side.both"));
                });
                if side != w.core.side() {
                    w.core.o.insert("side".into(), json!(side));
                    w.show = 0;
                    recompute = true;
                }
            });
            if w.core.could_be_both() {
                ui.label(RichText::new(tx.t("pcb.hintBoth")).color(MUTED).small());
            }
            let mut num_row = |ui: &mut egui::Ui, w: &mut PcbWin, k: &str, label: &str, unit: &str, tip: &str| {
                let i = pc::NUMS.iter().position(|e| e.0 == k).unwrap_or(0);
                ui.horizontal(|ui| {
                    let l = cell(ui, 200.0, tx.t(label));
                    if !tip.is_empty() {
                        l.on_hover_text(tx.t(tip));
                    }
                    // mm zeigt bei Zoll Zoll (unitfld.rs); der Text des Felds bleibt mm
                    let len = crate::unitfld::Kind::parse(unit).filter(|_| crate::unitfld::inch());
                    let take = if len.is_some() {
                        let id = egui::Id::unique(("pcb-num", k));
                        crate::unitfld::text_field(ui, id, &mut w.texts[i], len, |s| crate::theme::line(s).desired_width(72.0), true)
                    } else {
                        let r = ui.add_sized([80.0, 20.0], crate::theme::line(&mut w.texts[i]));
                        crate::calcnum::live(&mut w.texts[i], &r).is_some()
                    };
                    if take {
                        let v = crate::jobtext::js_number(Some(&json!(w.texts[i].trim().replace(',', "."))));
                        match w.core.set_num(k, v) {
                            Some(true) => later = true,
                            Some(false) => {}
                            None => {}
                        }
                    }
                    ui.label(RichText::new(crate::unitfld::shown_unit(unit)).color(MUTED));
                });
            };
            num_row(ui, w, "x", "c3d.posX", "mm", "");
            num_row(ui, w, "y", "c3d.posY", "mm", "");
            num_row(ui, w, "thick", "pcb.thick", "mm", "");
            if w.core.both() {
                num_row(ui, w, "pinDia", "pcb.pinDia", "mm", "");
                num_row(ui, w, "pinDepth", "pcb.pinDepth", "mm", "");
                ui.horizontal(|ui| {
                    cell(ui, 200.0, tx.t("pcb.pinTool"));
                    let d = w.core.on("pinDia");
                    let fits: Vec<&Value> = w.tools.iter().filter(|t| crate::pcbjob::hole_mode(d, Some(t)) != "no").collect();
                    let now = w.core.pin_tool(&w.tools).map_or(json!(""), |t| t["id"].clone());
                    if let Some(id) = tool_combo(ui, "pcb-pin-tool", &fits, &now) {
                        w.core.o.insert("pinTool".into(), id);
                    }
                });
                if let Some((s, _)) = w.core.setup(&w.tools) {
                    let n = |v: f64| crate::unitfld::fmt_len((v * 10.0).ceil() / 10.0, 1.0);
                    let t = tx.tv("pcb.blank", &[("w", n(s.stock.w)), ("h", n(s.stock.h)), ("u", crate::unitfld::unit().to_string())]);
                    ui.label(RichText::new(t).color(MUTED).small());
                }
            }
            ui.add_space(4.0);
            let check = |ui: &mut egui::Ui, w: &mut PcbWin, k: &str, label: &str| -> bool {
                let mut on = w.core.flag(k);
                if crate::controls::check(ui, &mut on, RichText::new(tx.t(label)).strong()).changed() {
                    w.core.o.insert(k.into(), json!(on));
                    return true;
                }
                false
            };
            if check(ui, w, "isoOn", "pcb.iso") {
                recompute = true;
            }
            ui.horizontal(|ui| {
                cell(ui, 200.0, tx.t("pcb.tool"));
                let vb = pc::vbits(&w.tools);
                if let Some(id) = tool_combo(ui, "pcb-iso-tool", &vb, &w.core.o["isoTool"]) {
                    w.core.o.insert("isoTool".into(), id);
                    recompute = true;
                }
            });
            num_row(ui, w, "isoDepth", "pcb.isoDepth", "mm", "pcb.isoDepthTip");
            num_row(ui, w, "passes", "pcb.passes", "", "pcb.passesTip");
            num_row(ui, w, "overlap", "pcb.overlap", "%", "");
            let wt = if w.core.tool(&w.tools, "isoTool").is_some() { tx.tv("pcb.width", &[("w", crate::jsmath::to_fixed(w.core.width(&w.tools), 3))]) } else { tx.t("pcb.noIsoTool") };
            ui.label(RichText::new(wt).color(MUTED).small());
            if w.core.flag("isoOn") {
                if check(ui, w, "clearOn", "pcb.clear") {
                    recompute = true;
                }
                if w.core.flag("clearOn") {
                    ui.horizontal(|ui| {
                        cell(ui, 200.0, tx.t("pcb.clearTool")).on_hover_text(tx.t("pcb.clearTip"));
                        let same = tx.t("pcb.clearSame");
                        let list = pc::clear_mills(&w.tools);
                        let now = w.core.o["clearTool"].clone();
                        let shown = list.iter().find(|x| x.get("id") == Some(&now)).map_or(same.clone(), |x| tool_label(x));
                        let mut pick = None;
                        crate::controls::combo("pcb-clear-tool").selected_text(shown).width(180.0).show_ui(ui, |ui| {
                            for x in &list {
                                if ui.selectable_label(x.get("id") == Some(&now), tool_label(x)).clicked() {
                                    pick = x.get("id").cloned();
                                }
                            }
                            if ui.selectable_label(now == json!(""), &same).clicked() {
                                pick = Some(json!(""));
                            }
                        });
                        if let Some(id) = pick {
                            w.core.o.insert("clearTool".into(), id);
                            recompute = true;
                        }
                    });
                    if let Some((m, min)) = w.core.clear_time(&w.tools) {
                        let t = tx.tv("pcb.clearTime", &[("m", crate::jsmath::to_fixed(m, 1)), ("min", crate::jsmath::to_fixed(min.ceil(), 0))]);
                        ui.label(RichText::new(t).color(MUTED).small());
                    }
                }
            }
            ui.add_space(4.0);
            check(ui, w, "drillOn", "pcb.drill");
            num_row(ui, w, "drillMore", "pcb.more", "mm", "pcb.moreTip");
            let tools = w.tools.clone();
            for (d, cnt) in w.core.sizes() {
                let sel = w.core.hole(d).unwrap_or("").to_string();
                let mut opts: Vec<(String, String)> = vec![];
                for x in &tools {
                    let mode = crate::pcbjob::hole_mode(d, Some(x));
                    if mode == "no" {
                        continue;
                    }
                    let what = tx.t(if mode == "drill" { "pcb.hole.drill" } else { "pcb.hole.mill" });
                    opts.push((x["id"].as_str().unwrap_or("").into(), format!("{what}: {}", crate::jobtext::js_string(x.get("name").unwrap_or(&Value::Null)))));
                }
                opts.push(("new".into(), tx.tv("pcb.hole.new", &[("d", crate::jsmath::to_fixed(d, 2))])));
                opts.push(("".into(), tx.t("pcb.hole.skip")));
                let shown = opts.iter().find(|o| o.0 == sel).map(|o| o.1.clone()).unwrap_or_default();
                let mut pick = sel.clone();
                ui.horizontal(|ui| {
                    cell(ui, 110.0, format!("{cnt} × Ø {}", crate::jsmath::to_fixed(d, 2)));
                    crate::controls::combo(("pcb-hole", d.to_bits())).selected_text(shown).width(240.0).show_ui(ui, |ui| {
                        for (v, l) in &opts {
                            ui.selectable_value(&mut pick, v.clone(), l);
                        }
                    });
                });
                if pick != sel {
                    w.core.set_hole(d, pick);
                }
            }
            ui.add_space(4.0);
            check(ui, w, "outOn", "pcb.outline");
            ui.horizontal(|ui| {
                cell(ui, 200.0, tx.t("pcb.tool"));
                let ml = pc::mills(&w.tools);
                if let Some(id) = tool_combo(ui, "pcb-out-tool", &ml, &w.core.o["outTool"]) {
                    w.core.o.insert("outTool".into(), id);
                }
            });
            num_row(ui, w, "outMore", "pcb.more", "mm", "pcb.moreTip");
            check(ui, w, "tabs", "pcb.tabs");
            // nach dem Lackieren: Lötstopp öffnen, Beschriftung
            for (what, on, how, tool, depth, title) in [("mask", "maskOn", "maskHow", "maskTool", "maskDepth", "pcb.mask"), ("silk", "silkOn", "silkHow", "silkTool", "silkDepth", "pcb.silk")] {
                ui.add_space(4.0);
                if check(ui, w, on, title) {
                    recompute = true;
                }
                if !w.core.flag(on) {
                    continue;
                }
                let laser = w.core.laser(what);
                ui.horizontal(|ui| {
                    cell(ui, 200.0, tx.t("pcb.with"));
                    let mut to = laser;
                    crate::controls::combo(("pcb-how", what)).selected_text(tx.t(if laser { "mode.laser" } else { "mode.mill" })).show_ui(ui, |ui| {
                        ui.selectable_value(&mut to, false, tx.t("mode.mill"));
                        ui.selectable_value(&mut to, true, tx.t("mode.laser"));
                    });
                    if to != laser {
                        w.core.o.insert(how.into(), json!(if to { "laser" } else { "mill" }));
                        recompute = true;
                    }
                });
                if !laser {
                    ui.horizontal(|ui| {
                        cell(ui, 200.0, tx.t("pcb.tool"));
                        let vb = pc::vbits(&w.tools);
                        if let Some(id) = tool_combo(ui, tool, &vb, &w.core.o[tool]) {
                            w.core.o.insert(tool.into(), id);
                            recompute = true;
                        }
                    });
                    num_row(ui, w, depth, "pcb.paintDepth", "mm", "pcb.paintDepthTip");
                }
                ui.label(RichText::new(tx.t(if laser { "pcb.laserTip" } else if what == "mask" { "pcb.maskTip" } else { "pcb.silkTip" })).color(MUTED).small());
            }
        });
        ui.vertical(|ui| {
            let mut size = theme::fit(&ctx, vec2(560.0, 480.0), vec2(460.0, 270.0));
            if needs_v(w) {
                // Platz für den Knopf unter den Hinweisen
                size.y -= 34.0;
            }
            ui.set_width(size.x);
            if w.core.both() {
                let items: Vec<(String, bool)> = [0, 1].map(|i| (tx.t(if i == 0 { "pcb.side.top" } else { "pcb.show.bottom" }), w.side() == i)).into();
                if let Some(i) = crate::pagelook::segmented_pad(ui, &items, 12.0, 26.0) {
                    w.show = i;
                }
            }
            preview(ui, tx, w, size);
            if info_lines(ui, tx, w, bed) {
                act = Some(Act::AddV);
            }
        });
    });
    let (c, o) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("pcb.insert"), mill && w.core.can_insert(w.busy()), |_| {});
    if o {
        act = Some(Act::Insert);
    }
    if c {
        act = Some(Act::Close);
    }
    if recompute {
        w.view = None;
        w.compute(tx);
    } else if later {
        w.due = Some(Instant::now() + Duration::from_millis(250));
    }
    act
}

/// true = „V-Stichel anlegen“ geklickt
fn info_lines(ui: &mut egui::Ui, tx: &Texts, w: &PcbWin, bed: [f64; 2]) -> bool {
    let info = match &w.core.board {
        // ganz ohne Dateien steht in der Vorschau, was zu tun ist
        None if w.core.files.is_empty() => return false,
        None => tx.t("pcb.nothing"),
        Some(b) => {
            let bx = &b["box"];
            let n = |v: &Value| v.as_array().map_or(0, Vec::len);
            let f = |k: &str| bx[k].as_f64().unwrap_or(0.0);
            let a = tx.tv("pcb.info", &[("w", crate::jsmath::to_fixed(f("x1") - f("x0"), 2)), ("h", crate::jsmath::to_fixed(f("y1") - f("y0"), 2)), ("n", (n(&b["holes"]) + n(&b["slots"])).to_string())]);
            let tail = if w.busy() || w.due.is_some() {
                tx.t("pcb.busy")
            } else if let Some(i) = &w.core.made[w.side()].iso {
                tx.tv("pcb.infoIso", &[("n", n(&i["lines"]).to_string()), ("nets", crate::jobtext::js_string(&i["nets"]))])
            } else {
                String::new()
            };
            format!("{a} {tail}")
        }
    };
    ui.label(RichText::new(info).color(MUTED));
    let beds = w.core.bed_names();
    if beds.len() > 1 {
        ui.label(RichText::new(tx.tv("pcb.beds", &[("list", bed_list(&beds, tx))])).color(MUTED));
    }
    for x in w.core.warnings(&w.tools, tx, bed) {
        ui.label(RichText::new(format!("⚠ {x}")).color(WARNING));
    }
    needs_v(w) && ui.button(tx.t("pcb.addV")).on_hover_text(tx.t("pcb.addVTip")).clicked()
}

/// Noch kein V-Stichel in der Bibliothek und der Fräser ist zu breit: das Fenster bietet an, einen anzulegen
fn needs_v(w: &PcbWin) -> bool {
    let none = !w.tools.iter().any(|t| t["type"] == "vbit");
    none && !w.core.files.is_empty() && w.core.flag("isoOn") && (w.core.width(&w.tools) > 0.6 || w.core.tool(&w.tools, "isoTool").is_none())
}

/// Vorschau wie draw() in pcbh.rs: Platine grün, Kupfer, Bahnen blau, Löcher, Kontur gelb, enge Stellen rot
fn preview(ui: &mut egui::Ui, tx: &Texts, w: &mut PcbWin, size: egui::Vec2) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4, Color32::from_rgb(0x14, 0x17, 0x1b));
    if w.core.files.is_empty() {
        let g = p.layout(tx.tv("pcb.empty", &[("pick", tx.t("mesh.pick"))]), theme::font(11.5, theme::W::Regular), MUTED, (rect.width() - 80.0).min(380.0));
        p.galley(rect.center() - g.size() / 2.0, g, Color32::WHITE);
        return;
    }
    let f = |v: &Value, k: &str| v[k].as_f64().unwrap_or(0.0);
    let Some([x0, y0, x1, y1]) = w.core.board.as_ref().map(|b| ["x0", "y0", "x1", "y1"].map(|k| f(&b["box"], k))) else { return };
    if w.view.is_none() || resp.double_clicked() {
        // beide Seiten: das ganze Rohteil zeigen
        let blank = w.core.both().then(|| w.core.setup(&w.tools)).flatten();
        let (bw, bh) = blank.as_ref().map_or((x1 - x0, y1 - y0), |(s, _)| (s.stock.w, s.stock.h));
        let k = ((rect.width() as f64 - 30.0) / bw.max(1.0)).min((rect.height() as f64 - 30.0) / bh.max(1.0)) as f32;
        let off = vec2(rect.width() / 2.0 - ((x0 + x1) / 2.0) as f32 * k, rect.height() / 2.0 + ((y0 + y1) / 2.0) as f32 * k);
        w.view = Some((k, off));
    }
    let (mut k, mut off) = w.view.unwrap_or((1.0, egui::Vec2::ZERO));
    if resp.dragged() {
        off += resp.drag_delta();
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            if let Some(m) = resp.hover_pos() {
                let m = m - rect.min;
                let nk = (k * (scroll * 0.0015).exp()).clamp(0.2, 2000.0);
                off = m - (m - off) * (nk / k);
                k = nk;
            }
        }
    }
    w.view = Some((k, off));
    // Gezeichnet wird ohne die Verschiebung und nur neu, wenn sich etwas geändert hat; `near` ist der Teil, der beim Schieben
    // innerhalb eines Felds von der Größe der Vorschau zu sehen sein kann
    let field = vec2((off.x / size.x).floor(), (off.y / size.y).floor());
    let key = format!("{k} {field:?} {} {} {:?} {:?} {}", w.side(), w.fresh, size, w.core.hole_tool, Value::Object(w.core.o.clone()));
    if w.drawn.0 != key {
        let near = Rect::from_min_max(pos2(-(field.x + 1.0) * size.x, -(field.y + 1.0) * size.y), pos2((1.0 - field.x) * size.x, (1.0 - field.y) * size.y));
        w.drawn = (key, draw(w, k, near));
    }
    let to = rect.min.to_vec2() + off;
    p.extend(w.drawn.1.iter().map(|s| {
        let mut s = s.clone();
        s.translate(to);
        s
    }));
}

/// Alles in der Vorschau, `k` Punkte je mm, Nullpunkt der Dateien bei 0/0; was ganz außerhalb von `near` liegt, fehlt
fn draw(w: &PcbWin, k: f32, near: Rect) -> Vec<Shape> {
    let mut p: Vec<Shape> = vec![];
    let Some(board) = w.core.board.as_ref() else { return p };
    let f = |v: &Value, k: &str| v[k].as_f64().unwrap_or(0.0);
    let [x0, y0, x1, y1] = ["x0", "y0", "x1", "y1"].map(|k| f(&board["box"], k));
    let side = w.side();
    let mir = side == 1;
    let at = |x: f64, y: f64| -> Pos2 { pos2((if mir { x0 + x1 - x } else { x }) as f32 * k, -y as f32 * k) };
    let ring = |l: &Value, pair: bool| -> Vec<Pos2> {
        l.as_array().into_iter().flatten().map(|q| if pair { at(q[0].as_f64().unwrap_or(0.0), q[1].as_f64().unwrap_or(0.0)) } else { at(f(q, "x"), f(q, "y")) }).collect()
    };
    let circle = |c: Pos2, r: f32, fill: Color32, st: Stroke| Shape::Circle(egui::epaint::CircleShape { center: c, radius: r, fill, stroke: st });
    let none: Vec<Value> = vec![];
    let list = |v: &'_ Value| -> Vec<Value> { v.as_array().cloned().unwrap_or_default() };
    let loops = board["loops"].as_array().unwrap_or(&none);
    let green = Color32::from_rgb(0x1d, 0x4d, 0x33);
    // beide Seiten: das Rohteil mit den Stiften, in den Koordinaten der Dateien
    if let Some((s, o)) = w.core.both().then(|| w.core.setup(&w.tools)).flatten() {
        let to = |x: f64, y: f64| at(x - o[0] + x0, y - o[1] + y0);
        let r = Rect::from_two_pos(to(s.stock.x, s.stock.y), to(s.stock.x + s.stock.w, s.stock.y + s.stock.h));
        p.push(egui::epaint::RectShape::new(r, 2, Color32::from_rgb(0x5e, 0x45, 0x2b), Stroke::new(1.0, Color32::from_rgb(0x9a, 0x74, 0x4a)), egui::StrokeKind::Inside).into());
        let (_, mid) = crate::twosided::flip_line(&s.flip, &s.stock);
        p.extend(Shape::dashed_line(&[to(mid, s.stock.y), to(mid, s.stock.y + s.stock.h)], Stroke::new(1.0, Color32::from_white_alpha(90)), 6.0, 5.0));
        for q in &s.pins {
            p.push(circle(to(q.x, q.y), (s.pin_dia as f32 / 2.0 * k).max(2.0), Color32::from_rgb(0xd6, 0xdb, 0xe2), Stroke::new(1.0, Color32::BLACK)));
        }
    }
    if loops.is_empty() {
        p.push(Shape::rect_filled(Rect::from_two_pos(at(x0, y0), at(x1, y1)), 0, green));
    } else {
        fill_evenodd(&mut p, &loops.iter().map(|l| ring(l, false)).collect::<Vec<_>>(), green, Color32::from_rgb(0x14, 0x17, 0x1b));
    }
    let copper = Color32::from_rgb(0xc9, 0x8a, 0x4b);
    let made = &w.core.made[side];
    if let Some(iso) = &made.iso {
        let rings: Vec<Vec<Pos2>> = iso["copper"].as_array().into_iter().flatten().map(|l| thinned(ring(l, false), true)).collect();
        fill_evenodd(&mut p, &rings, copper, green);
    } else {
        // noch nicht gerechnet: grob aus den Grundformen
        let c = Color32::from_rgb(0x8a, 0x62, 0x38);
        for q in w.core.copper_objs(side) {
            if q["dark"] != json!(true) {
                continue;
            }
            match q["k"].as_str() {
                Some("stroke") => {
                    let r = (2.0 * f(&q, "r") as f32 * k).max(0.5);
                    p.push(Shape::line_segment([at(q["a"][0].as_f64().unwrap_or(0.0), q["a"][1].as_f64().unwrap_or(0.0)), at(q["b"][0].as_f64().unwrap_or(0.0), q["b"][1].as_f64().unwrap_or(0.0))], Stroke::new(r, c)));
                }
                Some("poly") => fill_evenodd(&mut p, &[ring(&q["p"], true)], c, c),
                _ => {
                    for part in q["parts"].as_array().into_iter().flatten().filter(|x| x["on"] == json!(true)) {
                        if let Some(cc) = part.get("c") {
                            p.push(Shape::circle_filled(at(cc[0].as_f64().unwrap_or(0.0), cc[1].as_f64().unwrap_or(0.0)), cc[2].as_f64().unwrap_or(0.0) as f32 * k, c));
                        } else {
                            fill_evenodd(&mut p, &[ring(&part["p"], true)], c, c);
                        }
                    }
                }
            }
        }
    }
    if let (Some(c), true) = (&made.clear, w.core.flag("isoOn")) {
        let big = w.core.tool(&w.tools, "clearTool").and_then(|t| t["diameter"].as_f64()).unwrap_or(0.0);
        for (lines, wd, col) in [(&c.big, big, Color32::from_rgb(0x2f, 0x5f, 0x78)), (&c.fine, w.core.width(&w.tools), Color32::from_rgb(0x3d, 0x7a, 0x96))] {
            cuts(&mut p, lines.iter().map(|l| (l.pts.iter().map(|q| at(q.x, q.y)).collect(), l.closed)), wd as f32 * k, col, near);
        }
    }
    if let (Some(iso), true) = (&made.iso, w.core.flag("isoOn")) {
        let wd = if w.core.tool(&w.tools, "isoTool").is_some() { w.core.width(&w.tools) } else { 0.1 };
        let lines = iso["lines"].as_array().into_iter().flatten().map(|l| (ring(&l["pts"], false), l["closed"] == json!(true)));
        cuts(&mut p, lines, wd as f32 * k, Color32::from_rgb(0x62, 0xad, 0xd3), near);
    }
    if w.core.flag("drillOn") {
        for h in list(&board["holes"]) {
            let skip = w.core.hole(pc::key(f(&h, "d"))).is_none_or(str::is_empty);
            let c = at(f(&h, "x"), f(&h, "y"));
            let r = (f(&h, "d") as f32 / 2.0 * k).max(1.0);
            p.push(circle(c, r, if skip { Color32::from_rgba_unmultiplied(255, 90, 90, 216) } else { Color32::from_rgb(0x0b, 0x0d, 0x10) }, Stroke::new(1.0, Color32::from_white_alpha(128))));
        }
        for s in list(&board["slots"]) {
            let ok = w.core.hole(pc::key(f(&s, "d"))).is_some_and(|t| !t.is_empty());
            let col = if ok { Color32::from_rgb(0x0b, 0x0d, 0x10) } else { Color32::from_rgba_unmultiplied(255, 90, 90, 216) };
            let (pts, w) = (ring(&s["pts"], true), (f(&s, "d") as f32 * k).max(1.0));
            // runde Enden, wie sie gefräst werden
            for q in [pts.first(), pts.last()].into_iter().flatten() {
                p.push(Shape::circle_filled(*q, w / 2.0, col));
            }
            p.push(Shape::line(pts, Stroke::new(w, col)));
        }
    }
    let closed = |mut pts: Vec<Pos2>, on: bool| {
        if on && pts.len() > 1 {
            pts.push(pts[0]);
        }
        pts
    };
    if w.core.flag("outOn") {
        for l in loops {
            p.push(Shape::line(closed(thinned(ring(l, false), true), true), Stroke::new(1.5, Color32::from_rgb(0xff, 0xe0, 0x8a))));
        }
    }
    for l in made.mask.iter().flat_map(|m| &m.edges) {
        let pts: Vec<Pos2> = l.iter().map(|q| at(q.x, q.y)).collect();
        if Rect::from_points(&pts).intersects(near) {
            p.push(Shape::line(closed(thinned(pts, true), true), Stroke::new(1.5, Color32::from_rgb(0xe0, 0x6c, 0xff))));
        }
    }
    for l in made.silk.iter().flat_map(|l| l.as_array().into_iter().flatten()) {
        let on = l["closed"] == json!(true);
        p.push(Shape::line(closed(thinned(ring(&l["pts"], false), on), on), Stroke::new(1.2, Color32::WHITE)));
    }
    if let Some(iso) = &made.iso {
        for q in iso["bridges"].as_array().into_iter().flatten().take(400) {
            p.push(Shape::circle_stroke(at(f(q, "x"), f(q, "y")), 7.0, Stroke::new(2.0, Color32::from_rgb(0xff, 0x4d, 0x4d))));
        }
    }
    p
}

/// Ohne Punkte, die man in dieser Größe nicht sieht (Abweichung höchstens ein Fünftel Bildpunkt)
fn thinned(pts: Vec<Pos2>, closed: bool) -> Vec<Pos2> {
    if pts.len() < 4 {
        return pts;
    }
    let q: Vec<[f64; 2]> = pts.iter().map(|p| [p.x as f64, p.y as f64]).collect();
    let keep = if closed { crate::polyoffset::simplify_polygon_idx(&q, 0.2) } else { crate::polyoffset::simplify_polyline_idx(&q, 0.2) };
    keep.into_iter().map(|i| pts[i]).collect()
}

/// Gefräste Bahnen: in der Breite des Werkzeugs, breite mit feiner Mittellinie. Schmale zeichnet egui als Linie; breite werden
/// Flächen mit runden Ecken, weil eine breite Linie mit vielen kleinen Knicken Zacken bekäme
fn cuts(p: &mut Vec<Shape>, lines: impl Iterator<Item = (Vec<Pos2>, bool)>, wide: f32, col: Color32, near: Rect) {
    let see = near.expand(wide);
    let mut mesh = egui::Mesh::default();
    let mut thin: Vec<Shape> = vec![];
    for (pts, closed) in lines {
        if pts.is_empty() || !Rect::from_points(&pts).intersects(see) {
            continue;
        }
        let mut pts = thinned(pts, closed);
        if closed {
            pts.push(pts[0]);
        }
        // nur die Stücke, die zu sehen sein können
        let mut run: Vec<Pos2> = vec![];
        for i in 0..pts.len() {
            let on = i + 1 < pts.len() && Rect::from_two_pos(pts[i], pts[i + 1]).intersects(see);
            if on || !run.is_empty() {
                run.push(pts[i]);
            }
            if !on && run.len() > 1 {
                if wide > 2.5 {
                    band(&mut mesh, &run, wide / 2.0, col);
                }
                if wide <= 2.5 || wide > 5.0 {
                    let st = if wide > 5.0 { Stroke::new(0.8, Color32::from_rgba_unmultiplied(0xa0, 0xd8, 0xf0, 90)) } else { Stroke::new(wide.max(0.7), col) };
                    thin.push(Shape::line(std::mem::take(&mut run), st));
                }
            }
            if !on {
                run.clear();
            }
        }
    }
    if !mesh.is_empty() {
        p.push(Shape::mesh(mesh));
    }
    p.append(&mut thin);
}

/// Band der halben Breite `r` um einen Linienzug, Ecken und Enden rund
fn band(m: &mut egui::Mesh, pts: &[Pos2], r: f32, col: Color32) {
    // Stück eines Kreises um c vom Winkel a um d weiter
    let fan = |m: &mut egui::Mesh, c: Pos2, a: f32, d: f32| {
        let n = (d.abs() / 0.45).ceil().max(1.0) as u32;
        let i0 = m.vertices.len() as u32;
        m.colored_vertex(c, col);
        for i in 0..=n {
            m.colored_vertex(c + egui::Vec2::angled(a + d * i as f32 / n as f32) * r, col);
        }
        (0..n).for_each(|i| m.add_triangle(i0, i0 + 1 + i, i0 + 2 + i));
    };
    let mut last: Option<f32> = None;
    for s in pts.windows(2).filter(|s| s[0] != s[1]) {
        let dir = (s[1] - s[0]).angle();
        let n = (s[1] - s[0]).normalized().rot90() * r;
        let i0 = m.vertices.len() as u32;
        for q in [s[0] + n, s[0] - n, s[1] + n, s[1] - n] {
            m.colored_vertex(q, col);
        }
        m.add_triangle(i0, i0 + 1, i0 + 2);
        m.add_triangle(i0 + 1, i0 + 3, i0 + 2);
        use std::f32::consts::{FRAC_PI_2, PI};
        match last {
            None => fan(m, s[0], dir + FRAC_PI_2, PI),
            Some(l) => {
                // außen an der Ecke
                let turn = (dir - l + PI).rem_euclid(2.0 * PI) - PI;
                fan(m, s[0], if turn > 0.0 { l - FRAC_PI_2 } else { l + FRAC_PI_2 }, turn);
            }
        }
        last = Some(dir);
    }
    if let (Some(l), Some(&e)) = (last, pts.last()) {
        fan(m, e, l - std::f32::consts::FRAC_PI_2, std::f32::consts::PI);
    }
}

/// Ringe gerade/ungerade füllen: nach Fläche geordnet, jeder Ring innerhalb einer ungeraden Zahl anderer = Loch
fn fill_evenodd(p: &mut Vec<Shape>, rings: &[Vec<Pos2>], col: Color32, hole: Color32) {
    let area = |r: &[Pos2]| (0..r.len()).map(|i| (r[i].x * r[(i + 1) % r.len()].y - r[(i + 1) % r.len()].x * r[i].y) as f64).sum::<f64>().abs() / 2.0;
    let inside = |q: Pos2, r: &[Pos2]| {
        let mut c = false;
        for i in 0..r.len() {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
                c = !c;
            }
        }
        c
    };
    let mut order: Vec<usize> = (0..rings.len()).filter(|&i| rings[i].len() >= 3).collect();
    order.sort_by(|&a, &b| area(&rings[b]).total_cmp(&area(&rings[a])));
    for &i in &order {
        let depth = order.iter().filter(|&&j| j != i && area(&rings[j]) >= area(&rings[i]) && inside(rings[i][0], &rings[j])).count();
        let c = if depth % 2 == 0 { col } else { hole };
        let flat: Vec<f64> = rings[i].iter().flat_map(|q| [q.x as f64, q.y as f64]).collect();
        let tri = crate::earcut::earcut(&flat, &[], 2);
        let mut mesh = egui::Mesh::default();
        for q in &rings[i] {
            mesh.colored_vertex(pos2(q.x, q.y), c);
        }
        for t in tri.chunks(3) {
            if t.len() == 3 {
                mesh.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32);
            }
        }
        p.push(Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws n frames, returns the texts of the last one
    fn frames(t: &mut crate::slots::tests::T, n: usize) -> String {
        let mut all = String::new();
        for _ in 0..n {
            let (app, ctx) = (&mut t.app, t.ctx.clone());
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1440.0, 900.0))), ..Default::default() };
            let out = ctx.run_ui(input, |ui| app.pcb_window(&ui.ctx().clone()));
            all = out.shapes.iter().filter_map(|s| if let Shape::Text(t) = &s.shape { Some(t.galley.text().to_string() + "\n") } else { None }).collect();
        }
        all
    }
    fn board() -> Vec<(&'static str, &'static [u8])> {
        vec![
            ("demo-B_Cu.gbr", include_bytes!("../tests/fixtures/pcb-kicad10/demo-B_Cu.gbr")),
            ("demo-Edge_Cuts.gbr", include_bytes!("../tests/fixtures/pcb-kicad10/demo-Edge_Cuts.gbr")),
        ]
    }

    /// Issue #49: whatever is wrong, the window opens and says it. It used to be a line in the console only
    #[test]
    fn window_always_opens_and_says_why() {
        let mut t = crate::slots::tests::app();
        crate::theme::apply(&t.ctx.clone());
        for (name, bytes) in [("text.gbr", &b"hello"[..]), ("broken.zip", &b"PK\x03\x04 nothing behind it"[..])] {
            t.app.a9.pcb = None;
            assert!(t.app.pcb_import(name, bytes), "{name} belongs to this window");
            frames(&mut t, 2);
            let w = t.app.a9.pcb.as_ref().expect("the window opens");
            assert!(w.core.files.is_empty() && w.notes.len() == 1 && w.notes[0].contains(name), "{name}: {:?}", w.notes);
            // the same file again does not pile up
            t.app.pcb_import(name, bytes);
            assert_eq!(t.app.a9.pcb.as_ref().unwrap().notes.len(), 1);
        }
        // a good file afterwards goes into the same window; a board with only a bottom side is set to "bottom"
        for (name, bytes) in board() {
            t.app.pcb_import(name, bytes);
        }
        frames(&mut t, 2);
        let w = t.app.a9.pcb.as_ref().unwrap();
        assert_eq!((w.core.files.len(), w.core.side()), (2, "bottom"));
    }

    /// "Extras → Mill a circuit board" opens it without a file, and nothing can be inserted yet
    #[test]
    fn opens_from_the_extras() {
        let mut t = crate::slots::tests::app();
        crate::theme::apply(&t.ctx.clone());
        assert!(t.app.works("pcb"));
        let ctx = t.ctx.clone();
        t.app.run_action(&ctx, "pcb");
        let seen = frames(&mut t, 3);
        assert!(seen.contains("No files yet") && seen.contains(&t.app.tx.t("mesh.pick")) && !seen.contains('{'), "{seen}");
        let w = t.app.a9.pcb.as_ref().expect("open");
        assert!(w.core.files.is_empty() && !w.core.can_insert(false));
    }

    /// On a laser bed the window opens too; its button makes the bed a router bed, and the files are still there
    #[test]
    fn other_beds_can_be_switched() {
        let mut t = crate::slots::tests::app();
        crate::theme::apply(&t.ctx.clone());
        t.app.set_machine_mode("laser");
        for (name, bytes) in board() {
            t.app.pcb_import(name, bytes);
        }
        frames(&mut t, 2);
        assert_eq!(t.app.project.bed_mode(t.app.project.active), "laser");
        t.app.pcb_to_mill();
        frames(&mut t, 2);
        assert_eq!(t.app.project.bed_mode(t.app.project.active), "mill");
        assert_eq!(t.app.a9.pcb.as_ref().unwrap().core.files.len(), 2);
        // step 2 ("laser") of a router bed goes back to step 1
        t.app.project.set_laser_step(true);
        assert_ne!(t.app.project.bed_mode(t.app.project.active), t.app.project.machine_mode(t.app.project.active));
        t.app.pcb_to_mill();
        assert!(!t.app.project.laser_step());
    }

    /// The whole sample board with the tools it needs in the library: a V-bit, a 1 mm and a 2 mm end mill
    fn board_tools(t: &mut crate::slots::tests::T) {
        crate::theme::apply(&t.ctx.clone());
        let mut own = Store::load();
        let mut libs = Libs::load(&Settings::load(), &t.app.tx);
        for (ty, d, more) in [("vbit", 3.175, json!({ "angle": 20, "tipDia": 0.1 })), ("endmill", 1.0, json!({})), ("endmill", 2.0, json!({}))] {
            let mut s = json!({ "name": format!("{ty} {d}"), "type": ty, "diameter": d, "fluteLen": 8, "stepZ": 0.5, "feedrate": 400, "plungeFeed": 100, "rpm": 12000 });
            s.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            libs.add(Kind::Tools, &s).unwrap();
        }
        libs.store(Kind::Tools, &mut own);
        own.save().unwrap();
    }
    fn whole_board(t: &mut crate::slots::tests::T, set: &[(&str, Value)]) {
        board_tools(t);
        for n in ["F_Cu", "B_Cu", "Edge_Cuts", "PTH-drl", "F_Mask", "B_Mask", "F_Silkscreen"] {
            let n = format!("demo-{n}.gbr");
            let b = std::fs::read(format!("{}/tests/fixtures/pcb-kicad10/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap();
            assert!(t.app.pcb_import(&n, &b), "{n}");
        }
        let w = t.app.a9.pcb.as_mut().unwrap();
        assert_eq!(w.core.files.iter().map(|f| f.role.as_str()).collect::<Vec<_>>(), ["top", "bottom", "outline", "drill", "maskTop", "maskBottom", "silkTop"]);
        for (k, v) in set {
            w.core.o.insert(k.to_string(), v.clone());
        }
        w.due = Some(Instant::now());
        settle(t);
    }
    fn settle(t: &mut crate::slots::tests::T) {
        let t0 = Instant::now();
        while { let w = t.app.a9.pcb.as_ref().unwrap(); w.busy() || w.due.is_some() } {
            frames(t, 1);
            assert!(t0.elapsed().as_secs() < 30, "still calculating");
            std::thread::sleep(Duration::from_millis(5));
        }
        frames(t, 2);
    }
    fn insert(t: &mut crate::slots::tests::T) -> bool {
        let w = t.app.a9.pcb.take().unwrap();
        assert!(w.core.can_insert(w.busy()));
        t.app.pcb_insert(&w)
    }
    /// G-code of the side that is shown; nothing the check would warn about
    fn clean(t: &crate::slots::tests::T) -> String {
        let (st, p) = (Settings::load(), &t.app.project);
        let m = crate::gcode::Job { project: p, settings: &st, tx: &t.app.tx, grbl: None }.make().unwrap_or_else(|r| panic!("refused {r:?}"));
        let code = m.gcode.expect("G-code");
        let o = json!({ "kind": p.bed_mode(p.active), "sMax": crate::gcode::s_max_now(p, &st, &t.app.tx, None), "knife": crate::run::knife_text(&t.app.tx) });
        let l = crate::gcodelint::lint_gcode(&code, &serde_json::from_value(o).unwrap());
        assert_eq!(l, json!([]));
        // the check of the drawing doesn't take the calculated paths for bad outlines
        let look = crate::drawlook::note(&crate::drawlook::run(&t.app.work_snap().draw_ask(Some(1.6)).expect("a mill or laser bed")), &t.app.tx);
        assert_eq!(look, None);
        code
    }
    fn mid(s: &Value) -> [f64; 2] {
        let b = crate::shapes::shape_bounds(s).unwrap();
        [(b.min_x + b.max_x) / 4.0, (b.min_y + b.max_y) / 4.0]
    }

    /// Both sides: after turning the blank on its pins, every hole drilled from the front sits in the middle of its solder pad
    /// on the back, and the board is cut out last. One step to undo
    #[test]
    fn both_sides_meet_after_turning() {
        let mut t = crate::slots::tests::app();
        whole_board(&mut t, &[("side", json!("both")), ("clearOn", json!(true))]);
        assert!(insert(&mut t));
        let p = &t.app.project;
        assert_eq!((p.beds.len(), p.active, p.bed_mode(0)), (1, 0, "mill"));
        let s = crate::twowin::bed_setup(p).expect("set up for two sides");
        assert!(s.on && s.flip == "lr" && s.z_ref == "top" && s.pins.len() == 2 && s.thickness == 1.6);
        let (_, line) = crate::twosided::flip_line(&s.flip, &s.stock);
        assert!(s.pins.iter().all(|q| q.x == line), "on the line it is turned about");
        let (front, back): (Vec<&Value>, Vec<&Value>) = p.shapes().iter().partition(|s| !crate::project::on_back(s));
        let drilled: Vec<[f64; 2]> = front.iter().filter(|s| s["type"] == "circle").map(|s| mid(s)).collect();
        assert_eq!(drilled.len(), 2);
        // rounds around one pad and the track to the other: the middle of the pair is the middle of both holes
        let want = [line * 2.0 - (drilled[0][0] + drilled[1][0]) / 2.0, (drilled[0][1] + drilled[1][1]) / 2.0];
        let round = back.iter().map(|s| mid(s)).min_by(|a, b| (a[0] - want[0]).hypot(a[1] - want[1]).total_cmp(&(b[0] - want[0]).hypot(b[1] - want[1]))).unwrap();
        assert!((round[0] - want[0]).hypot(round[1] - want[1]) < 0.02, "{round:?} {want:?}");
        // the pads themselves: no path on the back comes closer to a turned hole than the pad reaches
        for h in &drilled {
            let c = [line * 2.0 - h[0], h[1]];
            let d = back.iter().filter(|s| s["millingMode"] == "on-line").flat_map(|s| s["points"].as_array().unwrap()).map(|q| (q["x"].as_f64().unwrap() / 2.0 - c[0]).hypot(q["y"].as_f64().unwrap() / 2.0 - c[1])).fold(f64::INFINITY, f64::min);
            assert!((0.9..1.1).contains(&d), "{d} mm from the middle of the hole");
        }
        let cut: Vec<&&Value> = back.iter().filter(|s| s["millingMode"] == "outside").collect();
        assert_eq!((cut.len(), front.iter().filter(|s| s["millingMode"] == "outside").count()), (1, 0), "cut out from the back");
        let m = mid(cut[0]);
        assert!((m[0] - line).abs() < 1e-6, "the board lies in the middle of the blank");
        // the pins are well clear of the cut
        let b = crate::shapes::shape_bounds(cut[0]).unwrap();
        for q in &s.pins {
            assert!(q.y + 1.5 + 2.0 < b.min_y / 2.0 || q.y - 1.5 - 2.0 > b.max_y / 2.0, "{q:?}");
            assert!(q.y - 1.5 > s.stock.y && q.y + 1.5 < s.stock.y + s.stock.h);
        }
        let f = clean(&t);
        assert!(f.contains("FRONT"), "{}", &f[..400]);
        let at = |q: &crate::twosided::Pt| format!("X{} Y{}", crate::jsmath::to_fixed(q.x, 3), crate::jsmath::to_fixed(q.y, 3));
        assert!(s.pins.iter().all(|q| f.contains(&at(q))), "the front drills the pin holes: {}", at(&s.pins[0]));
        t.app.two_show(true, false);
        let r = clean(&t);
        assert!(!s.pins.iter().any(|q| r.contains(&at(q))), "not again from the back");
        // cut out last: once it goes through the board, no path in the copper follows
        let z = |l: &str| l.starts_with("G1").then(|| l.split_whitespace().find_map(|w| w.strip_prefix('Z')?.parse::<f64>().ok())).flatten();
        let downs: Vec<f64> = r.lines().filter_map(z).filter(|z| *z < 0.0).collect();
        let (first, last) = (downs.iter().position(|z| *z <= -1.6), downs.iter().rposition(|z| *z == -0.1));
        assert!(first.is_some() && last.is_some() && last < first, "{downs:?}");
        t.app.two_show(false, false);
        // one step
        let (beds, entry) = (t.app.project.beds.clone(), t.app.project.bed_entry(0).cloned());
        assert!(t.app.ed.undo(&mut t.app.project));
        assert!(t.app.project.shapes().is_empty() && crate::twowin::bed_setup(&t.app.project).is_none());
        assert!(t.app.ed.redo(&mut t.app.project));
        assert!(t.app.project.beds == beds && t.app.project.bed_entry(0).cloned() == entry);
    }

    /// Solder mask and lettering get their own beds in the order of the work; drilling and cutting out come last
    #[test]
    fn mask_and_lettering_on_their_own_beds() {
        for both in [false, true] {
            let mut t = crate::slots::tests::app();
            whole_board(&mut t, &[("side", json!(if both { "both" } else { "top" })), ("maskOn", json!(true)), ("silkOn", json!(true))]);
            let names = t.app.a9.pcb.as_ref().unwrap().core.bed_names();
            let want: &[&str] = if both { &["pcb.bed.copper", "pcb.role.maskBottom", "pcb.role.maskTop", "pcb.role.silkTop", "pcb.bed.cut"] } else { &["pcb.bed.copper", "pcb.role.maskTop", "pcb.role.silkTop", "pcb.bed.cut"] };
            assert_eq!(names, want);
            let seen = frames(&mut t, 1);
            assert!(seen.contains(&t.app.tx.t("pcb.bed.cut")), "the window says which beds come");
            assert!(insert(&mut t));
            let p = &t.app.project;
            assert_eq!(p.beds.len(), want.len());
            for (i, k) in want.iter().enumerate() {
                assert_eq!(p.bed_name(i), format!("{}. {}", i + 1, t.app.tx.t(k)));
                assert_eq!(p.bed_mode(i), if k.contains("silk") { "laser" } else { "mill" });
                assert_eq!(p.bed_entry(i).unwrap().get("twoSided").is_some(), both && i == 0);
            }
            // nothing is drilled or cut out before the paint is dry
            let modes = |i: usize| p.beds[i].iter().map(|s| s["millingMode"].as_str().unwrap().to_string()).collect::<std::collections::BTreeSet<_>>();
            for i in 0..want.len() - 1 {
                assert_eq!(modes(i).into_iter().collect::<Vec<_>>(), ["on-line"], "{i}");
            }
            assert!(modes(want.len() - 1).contains("outside"));
            // the openings lie on the holes that come later (the same side up)
            let (mask, cut) = (want.iter().position(|k| *k == "pcb.role.maskTop").unwrap(), want.len() - 1);
            for h in p.beds[cut].iter().filter(|s| s["type"] == "circle").map(mid) {
                assert!(p.beds[mask].iter().map(mid).any(|m| (m[0] - h[0]).hypot(m[1] - h[1]) < 0.05), "{h:?}");
            }
            // the frame of the drawing is not engraved
            let silk = want.iter().position(|k| *k == "pcb.role.silkTop").unwrap();
            assert_eq!(p.beds[silk].len(), 4, "R (2 strokes), 1, frame around the part");
            assert!(p.beds[silk].iter().all(|s| s["laserLayerId"].is_string()));
            for i in 0..want.len() {
                t.app.project.set_active(i);
                clean(&t);
            }
            t.app.project.set_active(0);
            let beds = t.app.project.beds.clone();
            assert!(t.app.ed.undo(&mut t.app.project));
            assert_eq!((t.app.project.beds.len(), t.app.project.shapes().len()), (1, 0));
            assert!(t.app.ed.redo(&mut t.app.project));
            assert!(t.app.project.beds == beds);
        }
    }

    /// The sample board from the start page: an empty router bed and the window with its files, set to both sides. It can
    /// be inserted as it is, with the cutters for circuit boards and with the library as it comes
    #[test]
    fn sample_board_opens_ready_to_insert() {
        for own in [true, false] {
            let mut t = crate::slots::tests::app();
            crate::theme::apply(&t.ctx.clone());
            if own {
                board_tools(&mut t);
            }
            t.app.open_example("board");
            assert!(t.app.project.shapes().is_empty() && t.app.project.bed_mode(0) == "mill");
            settle(&mut t);
            let w = t.app.a9.pcb.as_ref().expect("the window is open");
            assert!(w.core.both() && w.core.files.len() == 7 && w.core.iso_err.is_empty());
            if own {
                let bed = t.app.project.bed;
                assert_eq!(w.core.warnings(&w.tools, &t.app.tx, bed), Vec::<String>::new());
            }
            assert!(insert(&mut t));
            let p = &t.app.project;
            assert_eq!((p.beds.len(), p.shapes().iter().filter(|s| s["millingMode"] == "outside").count()), (1, 1));
            let f = clean(&t);
            assert!(f.contains("FRONT"));
            t.app.two_show(true, false);
            assert!(clean(&t).contains("BACK"));
        }
    }

    /// The library as it comes has no V-bit: one click creates one, and the sample board has no warning any more
    #[test]
    fn missing_v_bit_is_created_with_one_click() {
        let mut t = crate::slots::tests::app();
        crate::theme::apply(&t.ctx.clone());
        let name = t.app.tx.t("pcb.addV");
        t.app.pcb_sample();
        settle(&mut t);
        assert!(frames(&mut t, 2).contains(&name));
        let before = Libs::load(&Settings::load(), &t.app.tx).tools.items.len();
        t.app.pcb_add_v();
        assert!(!frames(&mut t, 2).contains(&name));
        settle(&mut t);
        let w = t.app.a9.pcb.as_ref().unwrap();
        let v = w.core.tool(&w.tools, "isoTool").expect("the new V-bit");
        assert_eq!((v["type"].as_str(), v["angle"].as_f64(), v["tipDia"].as_f64(), w.tools.len()), (Some("vbit"), Some(20.0), Some(0.1), before + 1));
        let bed = t.app.project.bed;
        assert_eq!(w.core.warnings(&w.tools, &t.app.tx, bed), Vec::<String>::new());
    }

    /// The empty window offers the sample board; with files in it the button is gone
    #[test]
    fn empty_window_offers_the_sample_board() {
        let mut t = crate::slots::tests::app();
        crate::theme::apply(&t.ctx.clone());
        let name = t.app.tx.t("pcb.sample");
        t.app.pcb_open();
        assert!(frames(&mut t, 2).contains(&name));
        t.app.pcb_sample();
        settle(&mut t);
        let seen = frames(&mut t, 2);
        assert!(!seen.contains(&name) && seen.contains("F_Silkscreen.gbr"), "{seen}");
    }

    /// Places that are too narrow: with both sides the warning says on which side
    #[test]
    fn narrow_places_name_their_side() {
        let mut t = crate::slots::tests::app();
        whole_board(&mut t, &[("side", json!("both"))]);
        let tx = Texts::new("en");
        let c = &mut t.app.a9.pcb.as_mut().unwrap().core;
        assert!(c.bridges(&tx).is_empty());
        for m in &mut c.made {
            m.iso.as_mut().unwrap()["bridges"] = json!([{ "x": 1, "y": 1 }]);
        }
        let l = c.bridges(&tx);
        assert!(l.len() == 2 && l[0].starts_with("Top side: 1 place") && l[1].starts_with("Bottom side: 1 place"), "{l:?}");
        assert!(l.iter().all(|m| c.warnings(&[], &tx, [300.0, 300.0]).contains(m)));
        c.o.insert("side".into(), json!("top"));
        assert!(c.bridges(&tx)[0].starts_with("1 place"));
    }

    /// Only the lettering is on top, the copper below: the front still gets its program with the pin holes
    #[test]
    fn a_side_without_copper_still_gets_its_pins() {
        let mut t = crate::slots::tests::app();
        whole_board(&mut t, &[]);
        let w = t.app.a9.pcb.as_mut().unwrap();
        w.core.files.retain(|f| f.role != "top" && f.role != "maskTop");
        w.core.o.insert("side".into(), json!("both"));
        w.core.auto_side();
        assert!(w.core.both(), "lettering on one side, copper on the other");
        w.core.files.retain(|f| f.role != "silkTop");
        w.core.auto_side();
        assert_eq!(w.core.side(), "bottom", "nothing to do on top any more");
        w.core.o.insert("side".into(), json!("both"));
        w.core.o.insert("drillOn".into(), json!(false));
        let tx = Texts::new("en");
        w.compute(&tx);
        while w.busy() {
            w.poll();
        }
        assert!(insert(&mut t));
        assert!(t.app.project.shapes().iter().all(crate::project::on_back), "nothing but pins on the front");
        let code = clean(&t);
        assert!(code.contains("G1 Z-6.6") || code.contains("Z-6.6"), "pin holes: 1.6 + 5 mm\n{code}");
    }

    /// Wide paths are drawn as an area without spikes: nothing reaches further than half the width, and every corner is covered
    #[test]
    fn wide_paths_have_no_spikes() {
        // a ring of many short pieces with one sharp corner and a tiny step back
        let mut pts: Vec<Pos2> = (0..200).map(|i| pos2(100.0, 100.0) + egui::Vec2::angled(i as f32 * 0.03) * 40.0).collect();
        pts.extend([pos2(100.0, 100.0), pos2(100.3, 100.0), pos2(100.1, 100.05), pos2(160.0, 20.0)]);
        let line = |q: Pos2| pts.windows(2).map(|s| {
            let d = s[1] - s[0];
            let t = ((q - s[0]).dot(d) / d.length_sq().max(1e-9)).clamp(0.0, 1.0);
            (s[0] + d * t - q).length()
        }).fold(f32::INFINITY, f32::min);
        let mut m = egui::Mesh::default();
        band(&mut m, &pts, 6.0, Color32::WHITE);
        assert!(m.vertices.iter().all(|v| line(v.pos) < 6.01));
        let inside = |q: Pos2| m.indices.chunks(3).any(|t| {
            let [a, b, c] = [0, 1, 2].map(|i| m.vertices[t[i] as usize].pos);
            let side = |a: Pos2, b: Pos2| (b.x - a.x) * (q.y - a.y) - (b.y - a.y) * (q.x - a.x);
            let s = [side(a, b), side(b, c), side(c, a)];
            s.iter().all(|v| *v >= -1e-3) || s.iter().all(|v| *v <= 1e-3)
        });
        for i in 0..6000 {
            let q = pos2((i % 97) as f32 * 1.9, (i % 89) as f32 * 1.9);
            let d = line(q);
            // the corners are made of short straight pieces: a little less than the full circle
            assert!(if d < 5.7 { inside(q) } else { d < 6.01 || !inside(q) }, "{q:?} {d}");
        }
    }

    /// The preview is drawn once and kept until something in it changes; moving it only shifts it
    #[test]
    fn preview_is_only_drawn_when_needed() {
        let mut t = crate::slots::tests::app();
        whole_board(&mut t, &[("side", json!("both")), ("clearOn", json!(true))]);
        let mark = |t: &mut crate::slots::tests::T| {
            frames(t, 1);
            let d = &t.app.a9.pcb.as_ref().unwrap().drawn;
            (d.0.clone(), d.1.len())
        };
        let first = mark(&mut t);
        assert!(first.1 > 20);
        assert_eq!(mark(&mut t), first);
        let w = t.app.a9.pcb.as_mut().unwrap();
        let (k, off) = w.view.unwrap();
        w.view = Some((k, off + vec2(3.0, -2.0)));
        assert_eq!(mark(&mut t), first, "only shifted");
        for change in 0..4 {
            let w = t.app.a9.pcb.as_mut().unwrap();
            match change {
                0 => w.show = 1,
                1 => w.core.set_hole(0.8, String::new()),
                2 => drop(w.core.o.insert("outOn".into(), json!(false))),
                _ => w.compute(&Texts::new("en")),
            }
            let was = w.drawn.0.clone();
            assert_ne!(mark(&mut t).0, was, "{change}");
        }
    }

    /// Times for a board from `CNC_PCB` (folder with .gbr files): `CNC_PCB=… <test binary> big_board_times --ignored --nocapture`
    #[test]
    #[ignore]
    fn big_board_times() {
        let dir = std::env::var("CNC_PCB").expect("CNC_PCB");
        for (what, set) in [("isolation", json!({})), ("cleared", json!({ "clearOn": true })), ("mask", json!({ "clearOn": true, "maskOn": true }))] {
            let mut t = crate::slots::tests::app();
            whole_board(&mut t, &[("side", json!("both"))]);
            let w = t.app.a9.pcb.as_mut().unwrap();
            w.core.files.clear();
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let b = std::fs::read(e.path()).unwrap();
                w.add(pc::files_from(&e.file_name().to_string_lossy(), &b).unwrap());
            }
            w.core.o.extend(set.as_object().unwrap().clone());
            w.core.o.insert("side".into(), json!("both"));
            let t0 = Instant::now();
            w.compute(&Texts::new("en"));
            let shown = t0.elapsed();
            while w.busy() {
                w.poll();
                std::thread::sleep(Duration::from_millis(2));
            }
            println!("{what}: window {shown:?}, calculated {:?}", t0.elapsed());
            frames(&mut t, 3);
            let t0 = Instant::now();
            frames(&mut t, 10);
            println!("  one picture {:?}", t0.elapsed() / 10);
            let t0 = Instant::now();
            assert!(insert(&mut t));
            println!("  inserted {:?}, {} beds, {} shapes, {} points", t0.elapsed(), t.app.project.beds.len(), t.app.project.shapes().len(), t.app.project.shapes().iter().map(|s| s["points"].as_array().map_or(0, Vec::len)).sum::<usize>());
            for back in [false, true] {
                t.app.two_show(back, false);
                let t0 = Instant::now();
                let n = clean(&t).lines().count();
                println!("  {} {:?} with the check, {n} lines", if back { "back" } else { "front" }, t0.elapsed());
            }
        }
    }
}
