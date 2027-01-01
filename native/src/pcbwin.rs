//! FENSTER „PLATINE FRÄSEN“ im Probestück – wie src-ui/pcb.rs (Formular) und src-ui/pcbh.rs (Ablauf) der App:
//! links Dateien mit Rolle, Seite, Lage, Isolation, Löcher je Größe, Kontur; rechts die Vorschau (ziehen = verschieben,
//! Rad = Zoom, Doppelklick = einpassen). Die Isolationsbahnen rechnet ein eigener Faden (pcbiso.rs der App), damit das
//! Fenster nicht hängt. „Einfügen“ legt fehlende Bohrer in der Bibliothek des Probestücks an und fügt die Formen ein –
//! ein Rückgängig-Schritt. Rechnungen: pcbcore.rs. Nichts geht an die Maschine.
use crate::libdata::{Kind, Libs};
use crate::natstore::Store;
use crate::pcbcore::{self as pc, Core, PcbFile};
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
    rx: Option<(u64, mpsc::Receiver<Result<Value, String>>)>,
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
        PcbWin { core, tools, run: 0, rx: None, due: Some(Instant::now()), view: None, texts, notes: vec![], noted: None, rev: crate::natstore::rev() }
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
                self.core.o.insert("isoTool".into(), json!(""));
            }
            self.core.o = pc::opts(Some(&Value::Object(self.core.o.clone())), &tools);
            self.tools = tools;
            self.due = Some(Instant::now());
        }
    }
    fn busy(&self) -> bool {
        self.rx.is_some()
    }
    /// alles neu (compute in pcbh.rs): Platine, Löcher, dann die Isolation im Hintergrund
    fn compute(&mut self, tx: &Texts) {
        self.core.board_and_holes(&self.tools);
        self.run += 1;
        self.rx = None;
        self.due = None;
        match self.core.iso_job(&self.tools) {
            Ok(job) => {
                let (s, r) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = s.send(pc::isolate(&job).ok_or_else(|| "pcb isolation: no answer".to_string()));
                });
                self.rx = Some((self.run, r));
            }
            Err(Some(k)) => self.core.iso_err = tx.t(k),
            Err(None) => {}
        }
    }
    fn poll(&mut self) {
        let Some((run, r)) = &self.rx else { return };
        match r.try_recv() {
            Ok(res) => {
                if *run == self.run {
                    match res {
                        Ok(v) => self.core.iso = Some(v),
                        Err(e) => self.core.iso_err = e,
                    }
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
            Some(Act::Insert) => {
                if mill && self.pcb_insert(&w) {
                    return;
                }
            }
            None => {}
        }
        self.a9.pcb = Some(w);
    }

    /// Einfügen (ok in pcbh.rs): Werte merken, fehlende Bohrer anlegen, Formen als ein Schritt einfügen. true = Fenster zu
    fn pcb_insert(&mut self, w: &PcbWin) -> bool {
        if w.core.board.is_none() || w.busy() {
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
        let built = w.core.descs(&tools, &made);
        if built.is_null() {
            self.log(self.tx.t("pcb.noRust"));
            return false;
        }
        let dl = built["descs"].as_array().cloned().unwrap_or_default();
        if dl.is_empty() {
            self.log(self.tx.t("pcb.nothing"));
            return false;
        }
        let seed = &mut self.ed.seed;
        let shapes = pc::shapes_of(&dl, w.core.on("thick"), || crate::edit::new_id(seed));
        self.ed.add(&mut self.project, shapes);
        self.refresh(false);
        let cnt = |f: &dyn Fn(&str) -> bool| dl.iter().filter(|d| f(d["kind"].as_str().unwrap_or(""))).count().to_string();
        let m = self.tx.tv("pcb.inserted", &[("iso", cnt(&|k| k == "iso")), ("holes", cnt(&|k| k == "hole" || k == "slot")), ("out", cnt(&|k| k == "outline"))]);
        self.log(m);
        if !made.is_empty() {
            self.log(self.tx.tv("pcb.madeDrills", &[("n", made.len().to_string())]));
        }
        if let Some(n) = built["skipped"].as_u64().filter(|n| *n > 0) {
            self.log(self.tx.tv("pcb.warnSkip", &[("n", n.to_string())]));
        }
        if let Some(iso) = &w.core.iso {
            if w.core.flag("isoOn") && iso["bridges"].as_array().is_some_and(|a| !a.is_empty()) {
                self.log(pc::bridges_text(iso, &self.tx));
            }
        }
        self.log(self.tx.t("pcb.hint"));
        true
    }
}

fn tool_label(x: &Value) -> String {
    format!("{} · Ø{}", crate::jobtext::js_string(x.get("name").unwrap_or(&Value::Null)), crate::jobtext::js_string(x.get("diameter").unwrap_or(&Value::Null)))
}

fn tool_combo(ui: &mut egui::Ui, salt: &str, list: &[&Value], now: &Value) -> Option<Value> {
    let shown = list.iter().find(|x| x.get("id") == Some(now)).map(|x| tool_label(x)).unwrap_or_default();
    let mut pick = None;
    crate::controls::combo(salt).selected_text(shown).width(190.0).show_ui(ui, |ui| {
        for x in list {
            if ui.selectable_label(x.get("id") == Some(now), tool_label(x)).clicked() {
                pick = x.get("id").cloned();
            }
        }
    });
    pick
}

fn form_and_preview(ui: &mut egui::Ui, tx: &Texts, w: &mut PcbWin, bed: [f64; 2], mill: bool) -> Option<Act> {
    let mut act = None;
    let mut recompute = false;
    let mut later = false;
    ui.horizontal_top(|ui| {
        // `column` und nicht der Rollbereich allein: der übernähme das Nebeneinander, und alle Felder lägen in einer Zeile
        let ctx = ui.ctx().clone();
        theme::column(ui, 380.0, theme::tall(&ctx, 600.0, 0.0), |ui| {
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
                    ui.add_sized([170.0, 18.0], egui::Label::new(short).truncate()).on_hover_text(&f.name);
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
            if ui.button(tx.t("mesh.pick")).clicked() {
                act = Some(Act::More);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(tx.t("pcb.side"));
                let mut side = w.core.side().to_string();
                crate::controls::combo("pcb-side").selected_text(tx.t(&format!("pcb.side.{side}"))).show_ui(ui, |ui| {
                    ui.selectable_value(&mut side, "top".into(), tx.t("pcb.side.top"));
                    ui.selectable_value(&mut side, "bottom".into(), tx.t("pcb.side.bottom"));
                });
                if side != w.core.side() {
                    w.core.o.insert("side".into(), json!(side));
                    recompute = true;
                }
            });
            let mut num_row = |ui: &mut egui::Ui, w: &mut PcbWin, k: &str, label: &str, unit: &str, tip: &str| {
                let i = pc::NUMS.iter().position(|e| e.0 == k).unwrap_or(0);
                ui.horizontal(|ui| {
                    let l = ui.add_sized([200.0, 18.0], egui::Label::new(tx.t(label)).truncate());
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
                ui.add_sized([200.0, 18.0], egui::Label::new(tx.t("pcb.tool")));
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
                    ui.add_sized([110.0, 18.0], egui::Label::new(format!("{cnt} × Ø {}", crate::jsmath::to_fixed(d, 2))));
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
                ui.add_sized([200.0, 18.0], egui::Label::new(tx.t("pcb.tool")));
                let ml = pc::mills(&w.tools);
                if let Some(id) = tool_combo(ui, "pcb-out-tool", &ml, &w.core.o["outTool"]) {
                    w.core.o.insert("outTool".into(), id);
                }
            });
            num_row(ui, w, "outMore", "pcb.more", "mm", "pcb.moreTip");
            check(ui, w, "tabs", "pcb.tabs");
        });
        ui.vertical(|ui| {
            let size = theme::fit(&ctx, vec2(560.0, 480.0), vec2(460.0, 270.0));
            ui.set_width(size.x);
            preview(ui, tx, w, size);
            info_lines(ui, tx, w, bed);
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

fn info_lines(ui: &mut egui::Ui, tx: &Texts, w: &PcbWin, bed: [f64; 2]) {
    let info = match &w.core.board {
        // ganz ohne Dateien steht in der Vorschau, was zu tun ist
        None if w.core.files.is_empty() => return,
        None => tx.t("pcb.nothing"),
        Some(b) => {
            let bx = &b["box"];
            let n = |v: &Value| v.as_array().map_or(0, Vec::len);
            let f = |k: &str| bx[k].as_f64().unwrap_or(0.0);
            let a = tx.tv("pcb.info", &[("w", crate::jsmath::to_fixed(f("x1") - f("x0"), 2)), ("h", crate::jsmath::to_fixed(f("y1") - f("y0"), 2)), ("n", (n(&b["holes"]) + n(&b["slots"])).to_string())]);
            let tail = if w.busy() || w.due.is_some() {
                tx.t("pcb.busy")
            } else if let Some(i) = &w.core.iso {
                tx.tv("pcb.infoIso", &[("n", n(&i["lines"]).to_string()), ("nets", crate::jobtext::js_string(&i["nets"]))])
            } else {
                String::new()
            };
            format!("{a} {tail}")
        }
    };
    ui.label(RichText::new(info).color(MUTED));
    for x in w.core.warnings(&w.tools, tx, bed) {
        ui.label(RichText::new(format!("⚠ {x}")).color(WARNING));
    }
}

/// Vorschau wie draw() in pcbh.rs: Platine grün, Kupfer, Bahnen blau, Löcher, Kontur gelb, enge Stellen rot
fn preview(ui: &mut egui::Ui, tx: &Texts, w: &mut PcbWin, size: egui::Vec2) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4, Color32::from_rgb(0x14, 0x17, 0x1b));
    if w.core.files.is_empty() {
        let g = p.layout(tx.tv("pcb.empty", &[("pick", tx.t("mesh.pick"))]), theme::font(11.5, theme::W::Regular), Color32::from_rgb(0xb4, 0xbb, 0xc6), (rect.width() - 80.0).min(380.0));
        p.galley(rect.center() - g.size() / 2.0, g, Color32::WHITE);
        return;
    }
    let Some(board) = w.core.board.clone() else { return };
    let bx = &board["box"];
    let f = |v: &Value, k: &str| v[k].as_f64().unwrap_or(0.0);
    let (x0, y0, x1, y1) = (f(bx, "x0"), f(bx, "y0"), f(bx, "x1"), f(bx, "y1"));
    if w.view.is_none() || resp.double_clicked() {
        let k = ((rect.width() as f64 - 30.0) / (x1 - x0).max(1.0)).min((rect.height() as f64 - 30.0) / (y1 - y0).max(1.0)) as f32;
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
    let mir = w.core.side() == "bottom";
    let at = |x: f64, y: f64| -> Pos2 { rect.min + vec2((if mir { x0 + x1 - x } else { x }) as f32 * k + off.x, off.y - y as f32 * k) };
    let ring = |l: &Value, pair: bool| -> Vec<Pos2> {
        l.as_array().into_iter().flatten().map(|q| if pair { at(q[0].as_f64().unwrap_or(0.0), q[1].as_f64().unwrap_or(0.0)) } else { at(f(q, "x"), f(q, "y")) }).collect()
    };
    let loops = board["loops"].as_array().cloned().unwrap_or_default();
    let green = Color32::from_rgb(0x1d, 0x4d, 0x33);
    if loops.is_empty() {
        p.rect_filled(Rect::from_two_pos(at(x0, y0), at(x1, y1)), 0, green);
    } else {
        fill_evenodd(&p, &loops.iter().map(|l| ring(l, false)).collect::<Vec<_>>(), green, Color32::from_rgb(0x14, 0x17, 0x1b));
    }
    let copper = Color32::from_rgb(0xc9, 0x8a, 0x4b);
    if let Some(iso) = &w.core.iso {
        let rings: Vec<Vec<Pos2>> = iso["copper"].as_array().into_iter().flatten().map(|l| ring(l, false)).collect();
        fill_evenodd(&p, &rings, copper, green);
    } else {
        // noch nicht gerechnet: grob aus den Grundformen
        let c = Color32::from_rgb(0x8a, 0x62, 0x38);
        for q in w.core.copper_objs() {
            if q["dark"] != json!(true) {
                continue;
            }
            match q["k"].as_str() {
                Some("stroke") => {
                    let r = (2.0 * f(&q, "r") as f32 * k).max(0.5);
                    p.line_segment([at(q["a"][0].as_f64().unwrap_or(0.0), q["a"][1].as_f64().unwrap_or(0.0)), at(q["b"][0].as_f64().unwrap_or(0.0), q["b"][1].as_f64().unwrap_or(0.0))], Stroke::new(r, c));
                }
                Some("poly") => fill_evenodd(&p, &[ring(&q["p"], true)], c, c),
                _ => {
                    for part in q["parts"].as_array().into_iter().flatten().filter(|x| x["on"] == json!(true)) {
                        if let Some(cc) = part.get("c") {
                            p.circle_filled(at(cc[0].as_f64().unwrap_or(0.0), cc[1].as_f64().unwrap_or(0.0)), cc[2].as_f64().unwrap_or(0.0) as f32 * k, c);
                        } else {
                            fill_evenodd(&p, &[ring(&part["p"], true)], c, c);
                        }
                    }
                }
            }
        }
    }
    if let (Some(iso), true) = (&w.core.iso, w.core.flag("isoOn")) {
        let wd = if w.core.tool(&w.tools, "isoTool").is_some() { w.core.width(&w.tools) } else { 0.1 };
        let st = Stroke::new((wd as f32 * k).max(0.7), Color32::from_rgba_unmultiplied(120, 200, 255, 190));
        for l in iso["lines"].as_array().into_iter().flatten() {
            let mut pts = ring(&l["pts"], false);
            if l["closed"] == json!(true) && pts.len() > 1 {
                pts.push(pts[0]);
            }
            p.add(Shape::line(pts, st));
        }
    }
    if w.core.flag("drillOn") {
        for h in board["holes"].as_array().into_iter().flatten() {
            let skip = w.core.hole(pc::key(f(h, "d"))).is_none_or(str::is_empty);
            let c = at(f(h, "x"), f(h, "y"));
            let r = (f(h, "d") as f32 / 2.0 * k).max(1.0);
            p.circle(c, r, if skip { Color32::from_rgba_unmultiplied(255, 90, 90, 216) } else { Color32::from_rgb(0x0b, 0x0d, 0x10) }, Stroke::new(1.0, Color32::from_white_alpha(128)));
        }
        for s in board["slots"].as_array().into_iter().flatten() {
            let ok = w.core.hole(pc::key(f(s, "d"))).is_some_and(|t| !t.is_empty());
            let col = if ok { Color32::from_rgb(0x0b, 0x0d, 0x10) } else { Color32::from_rgba_unmultiplied(255, 90, 90, 216) };
            let (pts, w) = (ring(&s["pts"], true), (f(s, "d") as f32 * k).max(1.0));
            // runde Enden, wie sie gefräst werden
            for q in [pts.first(), pts.last()].into_iter().flatten() {
                p.circle_filled(*q, w / 2.0, col);
            }
            p.add(Shape::line(pts, Stroke::new(w, col)));
        }
    }
    if w.core.flag("outOn") {
        for l in &loops {
            let mut pts = ring(l, false);
            if let Some(&a) = pts.first() {
                pts.push(a);
            }
            p.add(Shape::line(pts, Stroke::new(1.5, Color32::from_rgb(0xff, 0xe0, 0x8a))));
        }
    }
    if let Some(iso) = &w.core.iso {
        for q in iso["bridges"].as_array().into_iter().flatten().take(400) {
            p.circle_stroke(at(f(q, "x"), f(q, "y")), 7.0, Stroke::new(2.0, Color32::from_rgb(0xff, 0x4d, 0x4d)));
        }
    }
}

/// Ringe gerade/ungerade füllen: nach Fläche geordnet, jeder Ring innerhalb einer ungeraden Zahl anderer = Loch
fn fill_evenodd(p: &egui::Painter, rings: &[Vec<Pos2>], col: Color32, hole: Color32) {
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
        p.add(Shape::mesh(mesh));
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
}
