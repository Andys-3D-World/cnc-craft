//! EXTRAS-TAFEL im Probestück (linke Leiste → Extras): welche Einträge schon gehen und ihre Fenster.
//! Die Befehle heißen wie in der App (`data-cmd`, src-ui/edcmd.rs). Was es noch nicht gibt, bleibt grau.
use crate::settings::Settings;
use crate::{facewin, nameswin, pcwin, serialwin, shapelibwin, stripswin, App};
use eframe::egui;

/// Einträge der Extras-Tafel, die hier (nicht über `gens`) bedienbar sind
pub const WORKS: &[&str] = &["reliefMix", "shapeLib", "surface", "strips", "scrapCut", "traceShape", "plasmaTest", "dimNames", "serial", "printCut", "nest", "panelPlan", "texture", "ridge", "moulding", "twistRod", "roundBar", "squareCheck", "partTurn", "spindleWarm", "upkeep", "fontTest", "nodeGraph", "photoScan", "surfPattern", "samplePics"];

/// Zustand der Fenster
#[derive(Default)]
pub struct ExWin {
    shape_lib: Option<shapelibwin::SlWin>,
    face: Option<facewin::FaceWin>,
    strips: Option<stripswin::StripsWin>,
    names: Option<nameswin::NamesWin>,
    serial: Option<serialwin::SerialWin>,
    pc: Option<pcwin::PcWin>,
    pc_look: Option<pcwin::Look>,
    tex: Option<crate::texwin::TexWin>,
    pub(crate) surf: Option<crate::surfwin::SurfWin>,
    pub(crate) samples: Option<crate::samplewin::SampleWin>,
    pub(crate) deco: crate::decowin::DecoWin,
    font: Option<crate::fonttest::FontTest>,
    pub(crate) ng: Option<crate::ngwin::NgWin>,
    pub(crate) panel: Option<crate::panelwin::PanelWin>,
    pub(crate) twist: Option<crate::twistwin::TwistWin>,
    pub(crate) round: Option<crate::roundwin::RoundWin>,
    pub(crate) square: Option<crate::squarewin::SquareWin>,
    pub(crate) scrap: Option<crate::scrapwin::ScrapWin>,
    pub(crate) ptest: Option<crate::ptestwin::TestWin>,
    pub(crate) turn: Option<crate::turnwin::TurnWin>,
    pub(crate) trace: Option<crate::tracewin::TraceWin>,
    pub(crate) warm: Option<crate::warmwin::WarmWin>,
}

impl App {
    /// Befehl aus der Extras-Tafel; `false` = nicht von hier
    pub(crate) fn extras_command(&mut self, name: &str) -> bool {
        match name {
            "shapeLib" => {
                let size = shapelibwin::saved_size(crate::settings::Settings::load().get(shapelibwin::KEY_SIZE).as_deref());
                self.ex.shape_lib = Some(shapelibwin::SlWin::new(size));
            }
            // Opferplatte planen: nur Fräse, das ganze Bett (surface in edcmd.rs)
            "surface" => {
                match facewin::open_spoil(&self.project, &Settings::load(), &self.tx) {
                    Ok(f) => self.ex.face = Some(facewin::FaceWin::new(f)),
                    Err(m) => self.log(m),
                }
            }
            // Verbindungsstege (open_strips_dialog in edcmd.rs)
            "strips" => {
                if self.project.shapes().is_empty() {
                    self.log(self.tx.t("nest.empty"));
                    return true;
                }
                let mode = self.project.bed_mode(self.project.active).to_string();
                let o = stripswin::options(&Settings::load(), &mode);
                self.ex.strips = Some(stripswin::StripsWin::new(o, &mode, self.ed.sel.len()));
            }
            // Seriennummern / CSV (ser_open in serialrun.rs): die Auswahl ist die Vorlage
            "serial" => {
                let sel: Vec<serde_json::Value> = self.ed.selected(&self.project).into_iter().cloned().collect();
                match serialwin::SerialWin::new(&sel, Settings::load().get(serialwin::KEY).as_deref()) {
                    Some(w) => self.ex.serial = Some(w),
                    None => self.log(self.tx.t("ser.needTemplate")),
                }
            }
            // Print & Cut (Laser) bzw. schiefe Platte (Plasma): nur rechnen und verschieben, nichts an die Maschine
            "printCut" => {
                let mode = self.project.bed_mode(self.project.active).to_string();
                let sel: Vec<usize> = self.ed.sel.iter().copied().collect();
                match pcwin::open(&mode, self.project.shapes(), &sel) {
                    Ok(k) => self.ex.pc = Some(pcwin::PcWin::new(k)),
                    Err(m) => self.log(self.tx.t(m)),
                }
            }
            "nest" => self.nest_open(),
            // Zuschnittplan (panelwin.rs): Teileliste auf Platten verteilen
            "panelPlan" => self.panel_open(),
            // 3D-Oberflächenmuster (surfwin.rs): Höhenbild → Relief-Fenster
            "surfPattern" => self.surf_open(),
            "reliefMix" => drop(self.mix_open()),
            // Beispielbilder zum Ausprobieren (samplewin.rs) → Wahl wie beim Öffnen eines Bildes
            "samplePics" => self.samples_open(),
            // Teil vom Foto (scanwin.rs): Umriss eines echten Teils in echter Größe
            "photoScan" => self.scan_open(),
            // erhabene Schrift mit Grat / Profilleiste (open_ridge / open_moulding in decoh.rs)
            "ridge" | "moulding" => self.deco_open(name),
            // gedrehter Stab (twistwin.rs) → 3D-Fräsen an der Drehachse
            "twistRod" => self.twist_open(),
            // eckige Leiste → Rundstab an der Drehachse (roundwin.rs)
            "roundBar" => self.round_open(None),
            // steht X senkrecht auf Y? (squarewin.rs)
            "squareCheck" => self.square_open(),
            // Plasma: Restgitter zerschneiden (scrapwin.rs), Testschnitte (ptestwin.rs)
            "scrapCut" => self.scrap_open(),
            "plasmaTest" => self.ptest_open(),
            // Teil liegt schief: Winkel messen, der Auftrag wird mitgedreht (turnwin.rs)
            "partTurn" => self.turn_open(),
            // Schablone oder Reststück abfahren (tracewin.rs)
            "traceShape" => self.trace_open(),
            "spindleWarm" => self.warm_open(),
            // Betriebsstunden, Wartung, Auftragsliste (upkeepwin.rs)
            "upkeep" => self.upkeep_open(),
            // Knoten-Editor (ng_open in ngw.rs)
            "nodeGraph" => self.ng_open(),
            // Schriften (font_tester_open in fonth.rs)
            "fontTest" => {
                let st = Settings::load();
                let tools = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_mill();
                let o = crate::fonttest::load_opts(st.get(crate::fonttest::KEY).as_deref(), &tools, &self.tx.t("ft.sample"));
                self.ex.font = Some(crate::fonttest::FontTest::new(o, crate::fonttest::favs(st.get(crate::fonttest::FAV_KEY).as_deref())));
            }
            // Flächenmuster (open_texture in decoh.rs): die ausgewählten geschlossenen Formen füllen
            "texture" => {
                let sel: Vec<usize> = crate::edit::Editor::with_groups(&self.project, &self.ed.sel).into_iter().collect();
                let loops = crate::texwin::loops(self.project.shapes(), &sel);
                let mode = self.project.bed_mode(self.project.active).to_string();
                if loops.is_empty() {
                    self.log(self.tx.t("deco.needClosed"));
                } else if mode == "plasma" {
                    self.log(self.tx.t("deco.notPlasma"));
                } else {
                    let st = Settings::load();
                    let mill = mode == "mill";
                    let lib = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.libraries();
                    let (tl, first) = crate::texwin::usable_tools(&lib.tools);
                    if mill && tl.is_empty() {
                        self.log(self.tx.t("face.noTool"));
                    } else {
                        let mut o = crate::texwin::load(st.get(crate::texwin::KEY).as_deref(), &first);
                        if mill && !tl.iter().any(|t| t["id"].as_str() == Some(o.tool.as_str())) {
                            o.tool = first;
                        }
                        self.ex.tex = Some(crate::texwin::TexWin::new(o, loops, mill, tl));
                    }
                }
            }
            "dimNames" => self.ex.names = Some(nameswin::NamesWin::new(Settings::load().get(nameswin::KEY).as_deref())),
            _ => return false,
        }
        true
    }

    /// Fenster der Extras (jedes Bild)
    pub(crate) fn extras_windows(&mut self, ctx: &egui::Context) {
        self.nest_window(ctx);
        self.panel_window(ctx);
        self.twist_window(ctx);
        self.round_window(ctx);
        self.square_window(ctx);
        self.turn_window(ctx);
        self.warm_window(ctx);
        self.scrap_window(ctx);
        self.follow_window(ctx);
        self.ptest_window(ctx);
        self.upkeep_window(ctx);
        self.live_window(ctx);
        self.tex_window(ctx);
        self.surf_window(ctx);
        self.samples_window(ctx);
        self.deco_windows(ctx);
        self.ng_window(ctx);
        if let Some(mut w) = self.ex.font.take() {
            match w.ui(ctx, &self.tx) {
                crate::fonttest::Act::None => self.ex.font = Some(w),
                crate::fonttest::Act::Close => {}
                crate::fonttest::Act::Pick(f) => {
                    self.text.set_next_font(&f);
                    self.log(self.tx.tv("ft.picked", &[("font", f)]));
                }
                crate::fonttest::Act::Log(m) => {
                    self.log(m);
                    self.ex.font = Some(w);
                }
            }
        }
        self.serial_window(ctx);
        self.pc_window(ctx);
        self.face_window(ctx);
        self.strips_window(ctx);
        // Werte der Projekt-Variablen für die übrigen Zahlenfelder
        crate::livevars::note_open(&self.project);
        if let Some(mut w) = self.ex.names.take() {
            let vars = crate::livevars::Vars::of(&self.project);
            let (open, changed, vch) = w.ui(ctx, &self.tx, &vars, &|n| crate::livevars::uses(&self.project, &vars, n));
            if let Some(c) = vch {
                self.ed.set_vars(&mut self.project, &c.list, c.gone.as_deref());
                self.refresh(false);
            }
            if changed {
                let mut own = crate::natstore::Store::load();
                own.set(nameswin::KEY, nameswin::text(&w.list));
                if let Err(e) = own.save() {
                    self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
                }
            }
            if open {
                self.ex.names = Some(w);
            }
        }
        if let Some(w) = self.ex.shape_lib.as_mut() {
            let (open, ins, keep) = w.ui(ctx, &self.tx, self.project.bed);
            if !open {
                self.ex.shape_lib = None;
            }
            if let Some(v) = keep {
                let mut s = crate::natstore::Store::load();
                s.set(shapelibwin::KEY_SIZE, crate::jsmath::js_num(v));
                let _ = s.save();
            }
            if let Some(i) = ins {
                match crate::import::import(&self.tx, &i.file, i.svg.as_bytes(), self.project.bed, &mut self.seed) {
                    Ok(out) => {
                        if !out.shapes.is_empty() {
                            self.ed.add(&mut self.project, out.shapes);
                            self.refresh(false);
                        }
                        for l in out.lines {
                            self.log(l);
                        }
                        let m = self.tx.tv("sl.inserted", &[("name", i.name), ("size", crate::jsmath::js_num(i.size))]);
                        self.log(m);
                    }
                    Err(e) => {
                        let m = format!("{} {}: {e}", self.tx.t("imp.error"), i.file);
                        self.log(m);
                    }
                }
            }
        }
    }
}

impl App {
    fn face_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.face.take() else { return };
        match w.ui(ctx, &self.tx) {
            facewin::Act::None => self.ex.face = Some(w),
            facewin::Act::Close => {}
            facewin::Act::Load => {
                // Drehrichtung wie spindleCode("M3"): erst beim Laden lesen
                let spindle = if Settings::load().get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
                let Some(g) = w.f.gcode(&self.tx, spindle) else { return self.ex.face = Some(w) };
                let mut own = crate::natstore::Store::load();
                own.set(facewin::KEY, w.f.stored());
                if let Err(e) = own.save() {
                    self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
                }
                let name = w.f.job_name(&self.tx);
                if self.load_text_job(&name, &g) {
                    self.log(w.f.loaded(&self.tx));
                } else {
                    self.ex.face = Some(w);
                }
            }
        }
    }
}

impl App {
    fn strips_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.strips.take() else { return };
        let (open, run) = w.ui(ctx, &self.tx);
        let mode = w.mode.clone();
        if open {
            self.ex.strips = Some(w);
        }
        let Some(o) = run else { return };
        let mut own = crate::natstore::Store::load();
        own.set(&stripswin::key(&mode), stripswin::stored(&o));
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
        // gemerkt und wieder gelesen (geklemmt) wie strip_options
        let st = Settings::load();
        let o = stripswin::options(&st, &mode);
        let lib = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.libraries();
        let sheet = stripswin::sheet(&st, &mode, self.project.active, self.project.bed);
        let n = self.project.shapes().len();
        let mine: Vec<usize> = if self.ed.sel.is_empty() { crate::drawlayers::open(self.project.shapes()) } else { self.ed.sel.iter().copied().filter(|&i| i < n).collect() };
        let mut msgs = Vec::new();
        self.ed.change(&mut self.project, |all, _, _| {
            let env = stripswin::Env { mode: &mode, lib: &lib, sheet };
            msgs = stripswin::place(all, &lib.bed, &mine, &o, &env);
        });
        self.refresh(false);
        self.edit_log(msgs);
    }
}

impl App {
    fn serial_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.serial.take() else { return };
        match w.ui(ctx, &self.tx) {
            serialwin::Act::None => self.ex.serial = Some(w),
            serialwin::Act::Close => {}
            serialwin::Act::Create(o, n) => {
                let mut own = crate::natstore::Store::load();
                own.set(serialwin::KEY, o.json());
                if let Err(e) = own.save() {
                    self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
                }
                let sel: Vec<serde_json::Value> = self.ed.selected(&self.project).into_iter().cloned().collect();
                let tx = &self.tx;
                let trace = |p: &crate::textshape::TextParams| {
                    crate::fontlib::trace(p, true).map(|t| t.0).map_err(|e| match e {
                        crate::fontlib::Fail::Load(e) => tx.tv("text.fontLoadError", &[("e", e)]),
                        _ => tx.t("nat.fontsMissing"),
                    })
                };
                let mut seed = self.ed.seed;
                match serialwin::make_copies(&sel, &o, w.csv.as_ref(), n, &mut seed, &self.tx, &trace) {
                    Ok(made) => {
                        self.ed.seed = seed;
                        let remove = self.ed.sel.clone();
                        self.ed.replace(&mut self.project, &remove, made);
                        self.refresh(false);
                        self.log(self.tx.tv("ser.done", &[("n", crate::jsmath::js_num(n))]));
                    }
                    Err(e) => self.log(self.tx.tv("ser.error", &[("e", e)])),
                }
            }
        }
    }
}

impl App {
    fn pc_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.pc.take() else {
            self.ex.pc_look = None;
            return;
        };
        let look = w.look(self.project.shapes(), &self.tx);
        let act = w.ui(ctx, &self.tx, &look);
        self.ex.pc_look = Some(look);
        match act {
            pcwin::Act::None => self.ex.pc = Some(w),
            pcwin::Act::Close => self.ex.pc_look = None,
            // „Position lesen“ liest nur, fährt nichts (bind_read_buttons in edtools.rs)
            pcwin::Act::Read(k) => {
                if !self.link.connected() {
                    self.log(self.tx.t("conn.connectFirst"));
                } else if self.link.job.is_some() || (!self.link.state.is_empty() && self.link.state != "Idle") {
                    let s = self.link.state.clone();
                    self.log(self.tx.tv("pc.notIdle", &[("s", s)]));
                } else if let Some(p) = self.link.wpos {
                    w.set_read(k, p);
                }
                self.ex.pc = Some(w);
            }
            pcwin::Act::Run => {
                let bed = self.project.bed;
                match w.run(self.project.shapes(), (bed[0], bed[1])) {
                    Some((out, msgs)) => {
                        self.ed.change(&mut self.project, |all, sel, _| {
                            *all = out;
                            sel.clear();
                        });
                        self.refresh(false);
                        for (k, vars) in msgs {
                            let m = self.tx.tv(&k, &vars.iter().map(|(a, b)| (*a, b.clone())).collect::<Vec<_>>());
                            self.log(m);
                        }
                        self.ex.pc_look = None;
                    }
                    None => self.ex.pc = Some(w),
                }
            }
        }
    }

    /// Vorschau der Extras auf der Zeichenfläche (Print & Cut: umgerechnete Formen und die Marken)
    pub(crate) fn extras_overlay(&self, p: &egui::Painter, vr: egui::Rect) {
        let Some(l) = self.ex.pc_look.as_ref() else { return };
        let scr = |q: crate::shapes::Pt| self.view.to_screen(vr, q.x as f32, q.y as f32);
        let yellow = egui::Color32::from_rgb(0xff, 0xd1, 0x66);
        for path in &l.paths {
            let mut pts: Vec<egui::Pos2> = path.pts.iter().map(|q| scr(*q)).collect();
            if path.closed && pts.len() > 2 {
                pts.push(pts[0]);
            }
            p.extend(egui::Shape::dashed_line(&pts, egui::Stroke::new(1.2, yellow), 6.0, 4.0));
        }
        for d in &l.dots {
            p.circle_stroke(scr(*d), 6.0, egui::Stroke::new(2.0, crate::theme::ACCENT));
        }
    }
}

impl App {
    fn tex_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.tex.take() else { return };
        let act = w.ui(ctx, &self.tx);
        // Werte merken wie das Fenster der App (bei jeder Änderung)
        let txt = w.stored();
        if w.saved != txt {
            let mut own = crate::natstore::Store::load();
            own.set(crate::texwin::KEY, txt.clone());
            if let Err(e) = own.save() {
                self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
            }
            w.saved = txt;
        }
        match act {
            crate::texwin::Act::None => self.ex.tex = Some(w),
            crate::texwin::Act::Close => {}
            crate::texwin::Act::Insert => {
                let tex = w.texture().clone();
                let cnt = tex.lines.len() + tex.dots.len();
                if tex.too_many || cnt == 0 {
                    self.ex.tex = Some(w);
                    return;
                }
                let made = crate::texwin::make_shapes(&tex, &w.o, w.tool(), w.mill, &mut self.seed);
                let n = made.len();
                self.ed.add(&mut self.project, made);
                self.refresh(false);
                self.log(self.tx.tv("deco.txDone", &[("n", n.to_string())]));
            }
        }
    }
}
