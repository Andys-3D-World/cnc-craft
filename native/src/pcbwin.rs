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
}

impl PcbWin {
    fn new(files: Vec<PcbFile>, tx: &Texts) -> Self {
        let st = Settings::load();
        let tools = Libs::load(&st, tx).tools.items;
        let o = pc::opts(st.json(pc::KEY).as_ref(), &tools);
        let mut core = Core { files, o, ..Default::default() };
        core.auto_side();
        core.board_and_holes(&tools);
        let texts = pc::NUMS.iter().map(|(k, _, _)| crate::jsmath::js_num(core.on(k))).collect();
        PcbWin { core, tools, run: 0, rx: None, due: Some(Instant::now()), view: None, texts }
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
        if !mill {
            self.log(self.tx.t("pcb.onlyMill"));
            return true;
        }
        match pc::files_from(name, bytes) {
            Err(e) => {
                let m = if e == "zip" { self.tx.t("m3d.errZip") } else { self.tx.t("svg.errTooBig") };
                self.log(format!("{} {name}: {m}", self.tx.t("imp.error")));
            }
            Ok(files) if files.is_empty() => self.log(self.tx.tv("pcb.notPcb", &[("name", name.to_string())])),
            Ok(files) => match &mut self.a9.pcb {
                Some(w) => {
                    w.core.more(files);
                    w.view = None;
                    w.due = Some(Instant::now() + Duration::from_millis(250));
                }
                None => self.a9.pcb = Some(PcbWin::new(files, &self.tx)),
            },
        }
        true
    }

    pub(crate) fn pcb_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.a9.pcb.take() else { return };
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
        crate::theme::window(self.tx.t("pcb.title")).id(egui::Id::unique("nat-pcb")).open(&mut open).collapsible(false).default_size([1000.0, 640.0]).show(ctx, |ui| {
            act = form_and_preview(ui, &self.tx, &mut w, bed);
        });
        if !open {
            act = Some(Act::Close);
        }
        match act {
            Some(Act::Close) => return,
            Some(Act::More) => {
                let files = crate::filedlg::FileDialog::new().add_filter(self.tx.t("pcb.filter"), &crate::import::dialog_exts(&pc::EXTS).iter().map(String::as_str).collect::<Vec<_>>()).pick_files();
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
            Some(Act::Insert) => {
                if self.pcb_insert(&w) {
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
    egui::ComboBox::from_id_salt(salt).selected_text(shown).width(190.0).show_ui(ui, |ui| {
        for x in list {
            if ui.selectable_label(x.get("id") == Some(now), tool_label(x)).clicked() {
                pick = x.get("id").cloned();
            }
        }
    });
    pick
}

fn form_and_preview(ui: &mut egui::Ui, tx: &Texts, w: &mut PcbWin, bed: [f64; 2]) -> Option<Act> {
    let mut act = None;
    let mut recompute = false;
    let mut later = false;
    ui.horizontal_top(|ui| {
        egui::ScrollArea::vertical().id_salt("pcb-form").max_width(390.0).max_height(ui.available_height().max(420.0)).show(ui, |ui| {
            ui.set_width(380.0);
            theme::section(ui, &tx.t("pcb.files"));
            for i in 0..w.core.files.len() {
                let f = &w.core.files[i];
                let short = f.name.rsplit(['/', '\\']).next().unwrap_or(&f.name).to_string();
                let drill = f.drill.is_some();
                let mut role = f.role.clone();
                ui.horizontal(|ui| {
                    ui.add_sized([170.0, 18.0], egui::Label::new(short).truncate()).on_hover_text(&f.name);
                    egui::ComboBox::from_id_salt(("pcb-role", i)).selected_text(tx.t(&format!("pcb.role.{role}"))).width(150.0).show_ui(ui, |ui| {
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
            ui.label(RichText::new(tx.t("pcb.filesHint")).color(MUTED).small());
            if ui.button(format!("+ {}", tx.t("tip.cmd.importFile"))).clicked() {
                act = Some(Act::More);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(tx.t("pcb.side"));
                let mut side = w.core.side().to_string();
                egui::ComboBox::from_id_salt("pcb-side").selected_text(tx.t(&format!("pcb.side.{side}"))).show_ui(ui, |ui| {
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
                        crate::unitfld::text_field(ui, id, &mut w.texts[i], len, |s| egui::TextEdit::singleline(s).desired_width(72.0), true)
                    } else {
                        let r = ui.add_sized([80.0, 20.0], egui::TextEdit::singleline(&mut w.texts[i]));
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
                if ui.checkbox(&mut on, RichText::new(tx.t(label)).strong()).changed() {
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
                    egui::ComboBox::from_id_salt(("pcb-hole", d.to_bits())).selected_text(shown).width(240.0).show_ui(ui, |ui| {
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
            let size = vec2(ui.available_width().max(300.0), (ui.available_height() - 120.0).max(300.0));
            preview(ui, w, size);
            info_lines(ui, tx, w, bed);
            ui.horizontal(|ui| {
                if ui.add_enabled(w.core.can_insert(w.busy()), egui::Button::new(RichText::new(tx.t("pcb.insert")).strong())).clicked() {
                    act = Some(Act::Insert);
                }
                if ui.button(tx.t("dlg.cancel")).clicked() {
                    act = Some(Act::Close);
                }
            });
        });
    });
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
fn preview(ui: &mut egui::Ui, w: &mut PcbWin, size: egui::Vec2) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4, Color32::from_rgb(0x14, 0x17, 0x1b));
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
            p.add(Shape::line(ring(&s["pts"], true), Stroke::new((f(s, "d") as f32 * k).max(1.0), col)));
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
