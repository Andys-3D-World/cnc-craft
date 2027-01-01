//! REITER „AUFTRAG“ → „Ausgabe“, DIE TEILE NEBEN DEN KNÖPFEN (jobtab.rs) – wie in der App:
//! - Datei für Steuerung (src-ui/postw.rs, `#post-box`, nur Fräse): Steuerung, Einheit, Werkzeugwechsel und die Hinweise
//!   darunter. Gemerkt unter `cnc_craft_post` (gleicher Text wie postSetting.ts) in der Datei des Probestücks (natstore.rs);
//!   gcode.rs liest die Einstellung beim Speichern (PostSetting::load) – dieselbe Datei wie in der App (Zwillinge in
//!   tests/gcode-fixtures.ts). GRBL in mm (ab Werk) ändert nichts am G-Code.
//! - „.rd-Datei speichern“ (src-ui/jobtoolw.rs save_rd, ruida_export in lib.rs): nur wenn die gewählte Maschine eine
//!   Ruida ist (`only-ruida`); der geladene Job, sonst der G-Code der Zeichnung.
//! - 🎬 neben „G-Code für Maschine laden“ (`#btn-sim-job` in src/main.ts): den geladenen Job in der Simulation zeigen.
//! - „Vor dem Start“ (`#start-list-on`, src-ui/startlist.rs): Start-Checkliste an/aus (`cnc_craft_start_checklist`).
//! - „Werkzeuge im Auftrag“ (src-ui/toolpkw.rs render_summary, src-ui/jobw.rs mount_tool_summary): Werkzeug-Gruppen in
//!   der Reihenfolge des G-Codes (toolgroups.rs, dieselbe Rechnung wie die App); Klick wählt alle Formen des Werkzeugs.
use crate::gcode::{self, Job, PostSetting};
use crate::libtab::hex;
use crate::settings::Settings;
use crate::texts::{plain, Texts};
use crate::rpsect;
use crate::theme::{self, W};
use crate::theme::{BG_INPUT, MUTED, TEXT};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense, Stroke, StrokeKind};
use serde_json::{json, Value};
use std::cell::{OnceCell, RefCell};
use std::time::{Duration, Instant};

/// so lange gelten die gelesenen Einstellungen (wie rpanel.rs)
const RELOAD: Duration = Duration::from_millis(1500);

/// Eine Zeile der Werkzeug-Übersicht
#[derive(Clone, Debug, PartialEq)]
pub struct SumRow {
    /// Platz in der Bibliothek (None = kein Werkzeug)
    pub tool: Option<usize>,
    pub name: String,
    pub count: String,
    /// schneidet Teile aus (Kontur außen)
    pub cuts: bool,
    pub thread: bool,
}

/// Werkzeuge im Auftrag: Zeilen, sonst `none`; `hint` = Werkzeugwechsel (leer = keiner)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub none: String,
    pub rows: Vec<SumRow>,
    pub hint: String,
}

struct Cache {
    at: Instant,
    sig: (usize, usize, usize),
    post: PostSetting,
    checklist: bool,
    /// worauf die Übersicht beruht: Stand der Zeichnung, Werkzeuge, das gewählte, Reihenfolge von Hand, Sprache
    ground: (u64, Vec<Value>, Option<usize>, Vec<Value>, String),
    /// erst gerechnet, wenn sie jemand zeigt (bei 50.000 Formen 0,3 s), und behalten, solange `ground` gilt
    parts: OnceCell<Parts>,
}

/// Übersicht samt Werkzeugen und Formen, wie sie dafür gerechnet wurden (Klick auf eine Zeile)
struct Parts {
    summary: Summary,
    tools: Vec<Value>,
    active: Option<usize>,
    bed: Vec<Value>,
}

thread_local! {
    static CACHE: RefCell<Option<Cache>> = const { RefCell::new(None) };
}

/// Neu lesen lassen (nach eigenen Änderungen)
pub(crate) fn forget() {
    CACHE.with(|c| *c.borrow_mut() = None);
}

/// Werkzeug-Gruppen (orderToolGroups → tool_groups) als Zeilen wie render_summary in toolpkw.rs
pub fn summary(tools: &[Value], active: Option<usize>, bed: &[Value], order: &[Value], tx: &Texts) -> Summary {
    let r = crate::toolgroups::run(&json!({ "shapes": bed, "lib": tools, "libLen": tools.len(), "active": active, "toolOrder": order })).unwrap_or(Value::Null);
    let groups = r.as_array().cloned().unwrap_or_default();
    let rows = groups
        .iter()
        .map(|g| {
            let tool = g["tool"].as_u64().map(|i| i as usize).filter(|&i| i < tools.len());
            let n = g["shapes"].as_array().map_or(0, Vec::len);
            let mode = |m: &str| {
                g["shapes"].as_array().into_iter().flatten().any(|s| {
                    let f = s["at"].as_u64().and_then(|i| bed.get(i as usize)).unwrap_or(&s["shape"]);
                    f.is_object() && f["millingMode"].as_str().filter(|x| !x.is_empty()).unwrap_or("outside") == m
                })
            };
            SumRow { cuts: mode("outside"), thread: mode("thread"), tool, name: tool.map_or("–".into(), |i| crate::rpanel::tool_label(tools, i)), count: tx.tv("tool.shapeCount", &[("n", n.to_string())]) }
        })
        .collect();
    let hint = if groups.len() > 1 { tx.tv("tool.changesHint", &[("n", (groups.len() - 1).to_string())]) } else { String::new() };
    Summary { none: tx.t("tool.noShapes"), rows, hint }
}

/// Wahl „Werkzeugwechsel“ wie show() in postw.rs: Datei je Werkzeug, sonst Tabelle (nur wenn die Steuerung eine kennt), sonst Pause
pub fn tools_value(p: &PostSetting, has_table: bool) -> &'static str {
    if p.split {
        "files"
    } else if p.tool_table && has_table {
        "table"
    } else {
        "pause"
    }
}

/// Neue Wahl „Werkzeugwechsel“ (change-Handler in postw.rs): Tabelle/Pause gilt nur bei Steuerungen mit Tabelle
pub fn set_tools(p: &mut PostSetting, v: &str, has_table: bool) {
    if v == "table" || (v == "pause" && has_table) {
        p.tool_table = v == "table";
    }
    p.split = v == "files";
}

/// Text wie JSON.stringify(postSetting) (Reihenfolge id, inch, toolTable, split)
pub fn post_json(p: &PostSetting) -> String {
    format!(r#"{{"id":{},"inch":{},"toolTable":{},"split":{}}}"#, json!(p.id), p.inch, p.tool_table, p.split)
}

/// Hinweise unter der Wahl (show() in postw.rs); true = Warnfarbe
pub fn post_notes(p: &PostSetting, def: &Value, tx: &Texts) -> (Vec<String>, bool) {
    let rewrite = def["rewrite"] == json!(true);
    let has_table = def["hasToolTable"] == json!(true);
    let mut lines = vec![];
    if !rewrite && !p.inch {
        lines.push(tx.t("post.note.grbl"));
        if p.split {
            lines.push(tx.t("post.note.files"));
        }
    } else {
        lines.push(tx.tv("post.note.fileOnly", &[("ext", def["ext"].as_str().unwrap_or("").to_string())]));
        for k in def["notes"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            lines.push(tx.tv(k, &[("name", def["name"].as_str().unwrap_or("").to_string())]));
        }
        if !rewrite {
            lines.push(tx.t("post.note.grblInch"));
        }
        if p.split {
            lines.push(tx.t("post.note.files"));
        } else if has_table {
            lines.push(tx.t(if p.tool_table { "post.note.table" } else { "post.note.pause" }));
        }
    }
    (lines, rewrite || p.inch)
}

/// Pfad für die .rd-Datei in Ordnung? (rd_path_ok in lib.rs: nur .rd, oder eine NEUE Datei ohne Endung)
pub fn rd_path_ok(p: &std::path::Path) -> bool {
    match p.extension() {
        Some(e) => e.eq_ignore_ascii_case("rd"),
        None => !p.exists() && !p.file_name().map(|n| n.to_string_lossy().starts_with('.')).unwrap_or(true),
    }
}

/// r2 in jobtoolw.rs: auf 2 Stellen gerundet, immer mit 2 Nachkommastellen
fn r2(v: f64) -> String {
    crate::jsmath::to_fixed(crate::jsmath::js_round(v * 100.0) / 100.0, 2)
}

impl App {
    fn out_cache<R>(&self, f: impl FnOnce(&Cache) -> R) -> R {
        let sig = (self.ed.pos, self.project.active, self.project.shapes().len());
        CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if !c.as_ref().is_some_and(|x| x.sig == sig && x.at.elapsed() < RELOAD) {
                let st = Settings::load();
                let l = Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.lists();
                let ground = (self.project.beds.rev(), l.tools, l.tool, l.tool_order, self.tx.lang.clone());
                let parts = c.take().filter(|x| x.sig == sig && x.ground == ground).map(|x| x.parts).unwrap_or_default();
                let checklist = crate::run::checklist("mill", st.get(crate::run::CHECKLIST_KEY).as_deref()).is_some();
                *c = Some(Cache { at: Instant::now(), sig, post: PostSetting::load(&st), checklist, ground, parts });
            }
            f(c.as_ref().expect("cache"))
        })
    }

    /// „Werkzeuge im Auftrag“
    fn out_parts<R>(&self, f: impl FnOnce(&Parts) -> R) -> R {
        self.out_cache(|c| {
            f(c.parts.get_or_init(|| {
                let (tools, active, bed, order) = Job { project: &self.project, settings: &Settings::load(), tx: &self.tx, grbl: None }.tool_library_order();
                Parts { summary: summary(&tools, active, &bed, &order, &self.tx), tools, active, bed }
            }))
        })
    }

    /// Wert in die Datei des Probestücks (nie in die der App), dann neu lesen
    fn out_store(&mut self, key: &str, value: String) {
        let mut own = crate::natstore::Store::load();
        own.set(key, value);
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
        forget();
        crate::rpanel::reload();
    }

    /// „Datei für Steuerung“, „Einheit in der Datei“, „Werkzeugwechsel“ und die Hinweise (nur Fräse)
    pub(crate) fn post_rows(&mut self, ui: &mut egui::Ui) {
        let mut p = self.out_cache(|c| c.post.clone());
        let all = gcode::post_list();
        let def = all.iter().find(|d| d["id"].as_str() == Some(p.id.as_str())).or(all.first()).cloned().unwrap_or(Value::Null);
        let has_table = def["hasToolTable"] == json!(true);
        let tx = &self.tx;
        let ids: Vec<(String, String)> = all.iter().map(|d| (d["id"].as_str().unwrap_or("").to_string(), d["name"].as_str().unwrap_or("").to_string())).collect();
        let units = vec![("mm".to_string(), tx.t("post.unitMm")), ("inch".to_string(), tx.t("post.unitInch"))];
        let mut tools = vec![];
        if has_table {
            tools.push(("table".to_string(), tx.t("post.toolsTable")));
        }
        tools.push(("pause".to_string(), tx.t("post.toolsPause")));
        tools.push(("files".to_string(), tx.t("post.toolsFiles")));
        let cur_id = def["id"].as_str().unwrap_or("").to_string();
        let new_id = rpsect::plain_row(ui, &tx.t("post.label"), &tx.t("post.tip"), |ui| crate::rpanel::combo(ui, "post-id", &cur_id, &ids, 140.0, true));
        let new_unit = rpsect::plain_row(ui, &tx.t("post.unit"), &tx.t("post.unitTip"), |ui| crate::rpanel::combo(ui, "post-unit", if p.inch { "inch" } else { "mm" }, &units, 140.0, true));
        let new_tools = rpsect::plain_row(ui, &tx.t("post.tools"), &tx.t("post.toolsTip"), |ui| crate::rpanel::combo(ui, "post-tools", tools_value(&p, has_table), &tools, 140.0, true));
        let (lines, warn) = post_notes(&p, &def, tx);
        let color = if warn { hex("#ffb547") } else { TEXT };
        for l in lines {
            ui.add(egui::Label::new(RichText::new(plain(&l)).font(theme::font(9.4, W::Regular)).color(color)).wrap());
        }
        let changed = if let Some(id) = new_id {
            p.id = id;
            true
        } else if let Some(u) = new_unit {
            p.inch = u == "inch";
            true
        } else if let Some(v) = new_tools {
            set_tools(&mut p, &v, has_table);
            true
        } else {
            false
        };
        if changed {
            self.out_store("cnc_craft_post", post_json(&p));
        }
    }

    /// Ist die gewählte Maschine eine Ruida? (body.proto-ruida in der App: gemerkte Maschine)
    pub(crate) fn rd_shown(&self) -> bool {
        self.saved_proto() == "ruida"
    }

    /// „.rd-Datei speichern“ (save_rd in jobtoolw.rs); die Zeilen stehen in der Konsole und im Reiter (Warnung?, Text)
    pub(crate) fn save_rd(&mut self) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = vec![];
        // currentLines: der geladene Job, sonst der G-Code der Zeichnung
        let lines: Vec<String> = match self.runner.job.as_ref().filter(|j| !j.lines.is_empty()) {
            Some(j) => {
                // alter Stand der Zeichnung: speichern geht, aber nicht stillschweigend
                if j.stale(&crate::run::fingerprint(&self.project)) {
                    out.push((true, plain(&self.tx.t("job.staleText"))));
                }
                j.lines.to_vec()
            }
            None => {
                let snap = self.work_snap();
                let shown = self.shown_later("rd.save", snap, |snap| snap.job().make(), |app, _, made, shown| {
                    app.fit_say(made.as_ref(), made.as_ref().is_ok_and(|m| m.gcode.is_some()), true);
                    let made = match made {
                        Ok(m) => m,
                        Err(r) => {
                            shown.lines = vec![(true, app.tx.tv("nat.gc.refuse", &[("what", r.what(&app.tx))]))];
                            return app.log_lines(&shown.lines);
                        }
                    };
                    let Some(text) = made.gcode else {
                        shown.lines = vec![(true, plain(&made.none))];
                        return app.log_lines(&shown.lines);
                    };
                    let mut out: Vec<(bool, String)> = made.warnings.iter().map(|w| (true, format!("{} {}", app.tx.t("log.warning"), plain(w)))).collect();
                    out.extend(made.notes.iter().map(|n| (false, plain(n))));
                    shown.lines = app.write_rd(&text.split('\n').map(str::to_string).collect::<Vec<_>>(), out);
                    app.log_lines(&shown.lines);
                });
                return shown.lines;
            }
        };
        let out = self.write_rd(&lines, out);
        self.log_lines(&out);
        out
    }

    fn log_lines(&mut self, lines: &[(bool, String)]) {
        for (_, l) in lines {
            self.log(l.clone());
        }
    }

    fn write_rd(&mut self, lines: &[String], mut out: Vec<(bool, String)>) -> Vec<(bool, String)> {
        let Some(o) = self.conn_opts_now() else { return out };
        let Some(path) = crate::filedlg::FileDialog::new().set_title(self.tx.t("rd.save")).add_filter("Ruida (.rd)", &["rd"]).set_file_name("cnc-craft.rd").save_file() else { return out };
        let r = (|| -> Result<crate::ruida::RdJob, String> {
            let opt = crate::protos::rd_options(&o);
            let segs = crate::ruida::parse_gcode(lines, opt.s_max);
            let job = crate::ruida::build_rd(&segs, &opt)?;
            if job.outside {
                return Err("outside".into());
            }
            let data = job.file(opt.magic);
            if !rd_path_ok(&path) {
                return Err("bad-path".into());
            }
            std::fs::write(&path, &data).map_err(|e| e.to_string())?;
            Ok(job)
        })();
        match r {
            Ok(job) => {
                let (w, h) = ((job.max.0 - job.min.0) as f64 / 1000.0, (job.max.1 - job.min.1) as f64 / 1000.0);
                out.push((false, self.tx.tv("rd.saved", &[("p", path.display().to_string()), ("parts", job.parts.to_string()), ("w", r2(w)), ("h", r2(h))])));
            }
            Err(e) => {
                let k = format!("m.why.{e}");
                let tk = self.tx.t(&k);
                let why = if tk != k { tk } else { e };
                out.push((true, self.tx.tv("rd.failed", &[("e", why)])));
            }
        }
        out
    }

    /// 🎬 neben „G-Code für Maschine laden“: den geladenen Job in der Simulation (btn-sim-job in main.ts)
    pub(crate) fn sim_loaded_job(&mut self) {
        let Some(text) = self.runner.job.as_ref().filter(|j| !j.lines.is_empty()).map(|j| j.lines.join("\n")) else {
            self.log(self.tx.t("stream.noGcode"));
            return;
        };
        let name = self.tx.t("sim.loadedJob");
        self.sim_load_text(&name, text);
        self.st.page = crate::shell::Page::Sim;
    }

    /// „Vor dem Start“: Start-Checkliste an/aus (nicht Schneideplotter, nicht Drehbank – wie not-cut not-lathe)
    pub(crate) fn checklist_section(&mut self, ui: &mut egui::Ui) {
        let t = self.tx.t("scl.section");
        rpsect::show(ui, "scl.section", &t, false, |ui| self.checklist_body(ui));
    }

    fn checklist_body(&mut self, ui: &mut egui::Ui) {
        let mut on = self.out_cache(|c| c.checklist);
        let tx = &self.tx;
        let changed = rpsect::check(ui, &tx.t("scl.setting"), &mut on, true).on_hover_text(tx.t("scl.settingTip")).changed();
        if changed {
            self.checklist_store(on);
        }
    }

    /// Start-Checkliste an/aus merken ("1"/"0" wie set_enabled in startlist.rs)
    pub(crate) fn checklist_store(&mut self, on: bool) {
        self.out_store(crate::run::CHECKLIST_KEY, if on { "1" } else { "0" }.into());
    }

    /// „Werkzeuge im Auftrag“ (nur Fräse): eine Zeile je Werkzeug-Gruppe, Klick wählt alle Formen dieses Werkzeugs
    pub(crate) fn job_tools_section(&mut self, ui: &mut egui::Ui) {
        let t = self.tx.t("tool.jobTools");
        rpsect::show(ui, "tool.jobTools", &t, false, |ui| self.job_tools_body(ui));
    }

    fn job_tools_body(&mut self, ui: &mut egui::Ui) {
        let s = self.out_parts(|c| c.summary.clone());
        if s.rows.is_empty() {
            ui.label(RichText::new(&s.none).font(theme::font(9.2, W::Regular)).color(MUTED));
            return;
        }
        let w = ui.available_width();
        let mut pick = None;
        // Reihenfolge von Hand: Zeile anfassen und ziehen (toolorder.rs)
        let can_drag = s.rows.len() > 1;
        let mut rects: Vec<Rect> = vec![];
        let mut drag: Option<(usize, bool)> = None;
        for (i, r) in s.rows.iter().enumerate() {
            let sense = if can_drag { Sense::click_and_drag() } else if r.tool.is_some() { Sense::click() } else { Sense::hover() };
            let (rect, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
            let resp = ui.interact(rect, egui::Id::unique(("job-tool-row", i)), sense);
            rects.push(rect);
            if resp.dragged() || resp.drag_stopped() {
                drag = Some((i, resp.drag_stopped()));
            }
            if can_drag && resp.hovered() {
                ui.ctx().set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
            }
            let p = ui.painter();
            p.rect_filled(rect, 7, BG_INPUT);
            if resp.hovered() && r.tool.is_some() {
                p.rect_stroke(rect, 7, Stroke::new(1.0, theme::ACCENT), StrokeKind::Inside);
            }
            let grip = if can_drag { 10.0 } else { 0.0 };
            if can_drag {
                for k in 0..6 {
                    let at = rect.left_center() + vec2(7.0 + (k % 2) as f32 * 4.0, (k / 2) as f32 * 4.0 - 4.0);
                    p.circle_filled(at, 1.0, MUTED);
                }
            }
            let c = rect.left_center() + vec2(7.0 + 9.0 + grip, 0.0);
            p.circle_filled(c, 9.0, r.tool.map_or(theme::ACCENT, crate::rpanel::tool_color));
            p.text(c, Align2::CENTER_CENTER, (i + 1).to_string(), theme::font(8.8, W::Bold), Color32::WHITE);
            let count = p.layout_no_wrap(r.count.clone(), theme::font(9.6, W::Regular), MUTED);
            let cx = rect.max.x - 7.0 - count.size().x;
            let name_x = c.x + 9.0 + 6.0;
            let name_w = (cx - 6.0 - name_x).max(0.0);
            let name = p.layout(r.name.clone(), theme::font(9.6, W::Regular), TEXT, f32::INFINITY);
            let clip = Rect::from_min_max(pos2(name_x, rect.min.y), pos2(name_x + name_w, rect.max.y));
            p.with_clip_rect(clip).galley(pos2(name_x, rect.center().y - name.size().y / 2.0), name, TEXT);
            p.galley(pos2(cx, rect.center().y - count.size().y / 2.0), count, MUTED);
            if let Some(t) = r.tool {
                let tip = self.tx.t("tool.selectByTool");
                let tip = if can_drag { format!("{tip}\n{}", self.tx.t("nat.order.tip")) } else { tip };
                if resp.on_hover_text(tip).clicked() {
                    pick = Some(t);
                }
            }
            ui.add_space(4.0 - ui.spacing().item_spacing.y);
        }
        let mut order = None;
        if let (Some((from, done)), Some(y)) = (drag, ui.input(|i| i.pointer.latest_pos().map(|p| p.y))) {
            let to = rects.iter().position(|r| y < r.center().y).unwrap_or(rects.len());
            let line = if to < rects.len() { rects[to].min.y - 2.0 } else { rects[rects.len() - 1].max.y + 2.0 };
            if !done {
                ui.painter().hline(rects[0].x_range(), line, Stroke::new(2.0, theme::ACCENT));
                ui.painter().rect_stroke(rects[from], 7, Stroke::new(1.0, theme::ACCENT), StrokeKind::Inside);
            } else {
                let tools: Vec<Option<usize>> = s.rows.iter().map(|r| r.tool).collect();
                let new = crate::toolorder::moved(&tools, from, to);
                if new != crate::toolorder::moved(&tools, 0, 0) {
                    order = Some(new);
                }
            }
        }
        let by_hand = !crate::toolorder::load(&self.project).is_empty();
        let mut reset = false;
        if by_hand {
            reset = ui.link(RichText::new(self.tx.t("nat.order.reset")).font(theme::font(9.2, W::Regular))).on_hover_text(self.tx.t("nat.order.resetTip")).clicked();
            if s.rows.iter().any(|r| r.thread) {
                ui.add(egui::Label::new(RichText::new(self.tx.t("nat.order.threads")).font(theme::font(9.2, W::Regular)).color(MUTED)).wrap());
            }
            let cuts: Vec<bool> = s.rows.iter().filter(|r| !r.thread).map(|r| r.cuts).collect();
            if crate::toolorder::loose_parts(&cuts) {
                ui.add(egui::Label::new(RichText::new(self.tx.t("nat.order.loose")).font(theme::font(9.2, W::Regular)).color(theme::WARNING)).wrap());
            }
        }
        if reset || order.is_some() {
            let known = Job { project: &self.project, settings: &Settings::load(), tx: &self.tx, grbl: None }.file_tool_ids();
            let ids: Vec<String> = order.into_iter().flatten().map(|t| t.and_then(|t| known.get(t)).cloned().unwrap_or_default()).collect();
            crate::toolorder::store(&mut self.project, &ids);
            forget();
            self.refresh(false);
        }
        if !s.hint.is_empty() {
            ui.add(egui::Label::new(RichText::new(format!("⏸ {}", s.hint)).font(theme::font(9.2, W::Regular)).color(MUTED)).wrap());
        }
        if let Some(t) = pick {
            self.select_by_tool(t);
        }
    }

    /// Alle Formen, die mit diesem Werkzeug gefräst werden (toolForShape), auswählen und zum Reiter „Objekt“ wechseln
    fn select_by_tool(&mut self, t: usize) {
        let sel = self.out_parts(|c| {
            let lib = crate::milljob::Lib { list: &c.tools, len: c.tools.len(), active: c.active };
            c.bed.iter().enumerate().filter(|(_, s)| lib.for_shape(s) == Some(t)).map(|(i, _)| i).collect::<std::collections::BTreeSet<usize>>()
        });
        self.ed.sel = sel.into_iter().filter(|&i| i < self.project.shapes().len()).collect();
        self.st.rp_tab = 0;
        self.st.rp_sub[0] = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tx(lang: &str) -> Texts {
        Texts::new(lang)
    }

    fn post(id: &str, inch: bool, table: bool, split: bool) -> PostSetting {
        PostSetting { id: id.into(), inch, tool_table: table, split }
    }

    fn def(id: &str) -> Value {
        gcode::post_list().into_iter().find(|d| d["id"] == json!(id)).unwrap()
    }

    #[test]
    fn post_json_is_like_json_stringify() {
        assert_eq!(post_json(&post("grbl", false, true, false)), r#"{"id":"grbl","inch":false,"toolTable":true,"split":false}"#);
        assert_eq!(post_json(&post("mach4", true, false, true)), r#"{"id":"mach4","inch":true,"toolTable":false,"split":true}"#);
        // read back the same way the G-code reads it
        let st = Settings::from_map([("cnc_craft_post".to_string(), post_json(&post("linuxcnc", true, false, false)))].into_iter().collect());
        let p = PostSetting::load(&st);
        assert_eq!((p.id.as_str(), p.inch, p.tool_table, p.split), ("linuxcnc", true, false, false));
    }

    #[test]
    fn tools_choice_like_postw() {
        // GRBL has no tool table: the choice shows "pause", and picking pause keeps the stored table flag
        let mut p = post("grbl", false, true, false);
        assert_eq!(tools_value(&p, false), "pause");
        set_tools(&mut p, "pause", false);
        assert!(p.tool_table && !p.split);
        set_tools(&mut p, "files", false);
        assert_eq!(tools_value(&p, false), "files");
        // LinuxCNC: table / pause switch the flag, files turns split on
        let mut p = post("linuxcnc", false, true, false);
        assert_eq!(tools_value(&p, true), "table");
        set_tools(&mut p, "pause", true);
        assert!(!p.tool_table);
        assert_eq!(tools_value(&p, true), "pause");
        set_tools(&mut p, "table", true);
        assert!(p.tool_table && !p.split);
    }

    #[test]
    fn notes_like_postw() {
        let t = tx("de");
        let (l, warn) = post_notes(&post("grbl", false, true, false), &def("grbl"), &t);
        assert_eq!(l, vec![t.t("post.note.grbl")]);
        assert!(!warn);
        assert_eq!(t.t("post.note.grbl"), "GRBL in Millimetern: die Datei wie immer.");
        let (l, warn) = post_notes(&post("grbl", true, true, true), &def("grbl"), &t);
        assert_eq!(l, vec![t.tv("post.note.fileOnly", &[("ext", "gcode".into())]), t.t("post.note.grblInch"), t.t("post.note.files")]);
        assert!(warn);
        let (l, _) = post_notes(&post("mach3", false, false, false), &def("mach3"), &t);
        assert_eq!(
            l,
            vec![
                t.tv("post.note.fileOnly", &[("ext", "tap".into())]),
                t.tv("post.note.untested", &[("name", "Mach3".into())]),
                t.t("post.note.mach3Dwell"),
                t.t("post.note.pause"),
            ]
        );
        let (l, _) = post_notes(&post("linuxcnc", false, true, false), &def("linuxcnc"), &t);
        assert_eq!(l.last().unwrap(), &t.t("post.note.table"));
    }

    #[test]
    fn summary_rows_follow_toolgroups() {
        let t = tx("en");
        let tools = vec![json!({ "id": "big", "name": "Big", "diameter": 6 }), json!({ "id": "small", "name": "Small", "diameter": 2 })];
        let bed = vec![
            json!({ "id": "a", "toolId": "big", "millingMode": "outside" }),
            json!({ "id": "b", "toolId": "small", "millingMode": "pocket" }),
            json!({ "id": "c", "toolId": "small", "millingMode": "inside" }),
        ];
        let s = summary(&tools, Some(0), &bed, &[], &t);
        assert_eq!(s.rows.len(), 2);
        assert_eq!(s.rows[0], SumRow { cuts: s.rows[0].cuts, thread: false, tool: Some(1), name: crate::rpanel::tool_label(&tools, 1), count: t.tv("tool.shapeCount", &[("n", "2".into())]) });
        assert_eq!(s.rows[1].tool, Some(0));
        assert_eq!(s.hint, t.tv("tool.changesHint", &[("n", "1".into())]));
        let empty = summary(&tools, Some(0), &[], &[], &t);
        assert!(empty.rows.is_empty() && empty.hint.is_empty());
        assert_eq!(empty.none, t.t("tool.noShapes"));
    }

    #[test]
    fn rd_paths() {
        assert!(rd_path_ok(std::path::Path::new("/tmp/x.rd")));
        assert!(rd_path_ok(std::path::Path::new("/tmp/x.RD")));
        assert!(!rd_path_ok(std::path::Path::new("/tmp/x.gcode")));
        assert!(!rd_path_ok(std::path::Path::new("/tmp/.hidden")));
        assert_eq!(r2(12.345), "12.35");
        assert_eq!(r2(3.0), "3.00");
    }

    #[test]
    fn keys_exist_in_all_languages() {
        for (lang, _) in crate::texts::LANGS {
            let t = tx(lang);
            for k in [
                "post.label", "post.tip", "post.unit", "post.unitTip", "post.unitMm", "post.unitInch", "post.tools", "post.toolsTip", "post.toolsTable", "post.toolsPause",
                "post.toolsFiles", "rd.save", "rd.saveTip", "rd.saved", "rd.failed", "rp.simJobTip", "sim.loadedJob", "scl.section", "scl.setting", "scl.settingTip", "scl.off",
                "tool.jobTools", "tool.noShapes", "tool.shapeCount", "tool.selectByTool", "tool.changesHint", "m.why.outside",
            ] {
                assert!(t.has(k), "{lang} {k}");
            }
        }
    }
}
