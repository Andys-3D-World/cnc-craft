//! FENSTER „FOTO MIT DEM V-STICHEL“ im Probestück (src-ui/photow.rs; Rechnung in photocalc.rs)
//! - dieselben Felder, Grenzen, Vorgaben und Merken wie die App; Vorschau der Nuten (Bänder mit der Breite der Nut)
//! - Rechnen im Hintergrund, sobald sich ein Wert ändert (immer nur eine Rechnung zugleich)
//! - „Als Job laden“ (Prüfungen in run.rs, es startet nichts) und „G-Code speichern“ (Post-Prozessor wie die App)
use crate::imgwin::no_icons;
use crate::photocalc::{self as pc, Opts, Out, K};
use crate::reliefwin::{num_row, strip_ext};
use crate::settings::Settings;
use crate::theme::{MUTED, TEXT, WARNING};
use crate::{gcode, picture, App};
use eframe::egui::{self, pos2, vec2, Color32, Sense};
use serde_json::Value;
use std::sync::{mpsc, Arc};

pub struct PhotoWin {
    name: String,
    gray: Arc<Vec<f32>>,
    gw: usize,
    gh: usize,
    tools: Vec<Value>,
    o: Opts,
    /// Ergebnis zu den Werten (Schlüssel); None im Ergebnis = zu viele Punkte
    done: Option<(String, Option<Out>)>,
    running: Option<String>,
    rx: Option<mpsc::Receiver<(String, Option<Out>)>>,
}

fn key(o: &Opts) -> String {
    format!("{o:?}")
}

impl PhotoWin {
    fn tool(&self) -> Value {
        pc::tool_of(&self.tools, &self.o.tool_id).cloned().unwrap_or(Value::Null)
    }
    fn keep(&self) {
        let mut s = crate::natstore::Store::load();
        s.set(pc::KEY, pc::stored_text(&self.o));
        let _ = s.save();
    }
    fn step(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.rx {
            if let Ok(r) = rx.try_recv() {
                self.done = Some(r);
                self.running = None;
                self.rx = None;
            }
        }
        let k = key(&self.o);
        if self.running.is_none() && self.done.as_ref().is_none_or(|d| d.0 != k) {
            let (tx, rx) = mpsc::channel();
            let (gray, o, tool, ctx2, k2) = (self.gray.clone(), self.o.clone(), self.tool(), ctx.clone(), k.clone());
            let (gw, gh) = (self.gw, self.gh);
            std::thread::spawn(move || {
                let p = pc::params(&o, &tool);
                let r = if pc::too_much(&p) {
                    None
                } else {
                    let (g, nx, ny) = pc::prepare(&gray, gw, gh, &o);
                    pc::run(&g, nx, ny, &p, &tool)
                };
                let _ = tx.send((k2, r));
                ctx2.request_repaint();
            });
            self.running = Some(k);
            self.rx = Some(rx);
        }
    }
    /// Ergebnis zu den aktuellen Werten mit etwas zu fräsen
    fn ready(&self) -> Option<&Out> {
        self.done.as_ref().filter(|d| d.0 == key(&self.o)).and_then(|d| d.1.as_ref()).filter(|r| !r.segs.is_empty())
    }
}

enum Act {
    None,
    Close,
    Load,
    Save,
}

/// Nuten als Bänder: je zwei Punkte ein Viereck, Breite tip + 2·d·tan(halber Winkel)
fn draw(ui: &mut egui::Ui, r: Option<&Out>, o: &Opts, tool: &Value) {
    let egui::Vec2 { x: cw, y: chh } = crate::theme::fit(ui.ctx(), vec2(520.0, 360.0), vec2(340.0, 270.0));
    let k = (cw as f64 / o.w).min(chh as f64 / o.h);
    let size = vec2((o.w * k).max(1.0) as f32, (o.h * k).max(1.0) as f32);
    let (rect, _) = ui.allocate_exact_size(vec2(cw, chh), Sense::hover());
    let p = ui.painter_at(rect);
    let area = egui::Rect::from_center_size(rect.center(), size);
    let (board, groove) = if o.invert { (Color32::from_rgb(0x2c, 0x2a, 0x28), Color32::from_rgb(0xe6, 0xd2, 0xb0)) } else { (Color32::from_rgb(0xe6, 0xd2, 0xb0), Color32::from_rgb(0x3a, 0x2a, 0x1c)) };
    p.rect_filled(area, 0, board);
    let Some(r) = r else { return };
    let num = |k: &str| crate::jobtext::js_number(tool.get(k));
    let tip = num("tipDia").max(0.0);
    let tan = (10f64.max(170f64.min(num("angle"))) / 2.0).to_radians().tan();
    let width = |d: f64| if d > 0.0 { tip + 2.0 * d * tan } else { 0.0 };
    let xs = |x: f64| area.min.x + ((x - o.x0) * k) as f32;
    let ys = |y: f64| area.max.y - ((y - o.y0) * k) as f32;
    let mut mesh = egui::Mesh::default();
    for seg in &r.segs {
        let (Some(a), Some(b)) = (seg.first(), seg.last()) else { continue };
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l = dx.hypot(dy);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        let (nx, ny) = (-dy / l, dx / l);
        for w in seg.windows(2) {
            let base = mesh.vertices.len() as u32;
            for (q, sg) in [(&w[0], 1.0), (&w[1], 1.0), (&w[1], -1.0), (&w[0], -1.0)] {
                let rr = width(q.d) / 2.0 * sg;
                mesh.colored_vertex(pos2(xs(q.x + nx * rr), ys(q.y + ny * rr)), groove);
            }
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
        if mesh.vertices.len() > 60_000 {
            p.add(egui::Shape::mesh(std::mem::take(&mut mesh)));
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

impl App {
    /// Foto mit dem V-Stichel aus dem Einfügen eines Bildes (open in photow.rs)
    pub(crate) fn open_photo(&mut self, name: String, bytes: &[u8]) {
        if self.lathe_bed() {
            return self.log(self.tx.t("deco.onlyMill"));
        }
        let st = Settings::load();
        let tools = pc::usable_tools(&gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_mill());
        if tools.is_empty() {
            return self.log(self.tx.t("pvc.noTool"));
        }
        let img = match picture::decode(bytes) {
            Ok(i) => i,
            Err(f) => return self.log(format!("{} {}: {}", self.tx.t("imp.error"), name, f.text(&self.tx))),
        };
        let (gray, gw, gh, _) = crate::imgwin::trace_gray(&img);
        let o = pc::defaults(&tools, self.project.bed[0], st.json(pc::KEY).as_ref(), gw as f64, gh as f64);
        self.iw.photo = Some(PhotoWin { name, gray: Arc::new(gray), gw, gh, tools, o, done: None, running: None, rx: None });
    }

    pub(crate) fn photo_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.iw.photo.take() else { return };
        w.step(ctx);
        let tx = &self.tx;
        let bed = self.project.bed;
        let mut act = Act::None;
        let mut open = true;
        let title = format!("{} – {}", no_icons(&tx.t("pvc.title")), crate::simtab::clean_line(&w.name));
        crate::theme::window(title).id(egui::Id::unique("photo-vcarve")).open(&mut open).collapsible(false).default_width(840.0).show(ctx, |ui| {
            ui.label(egui::RichText::new(tx.t("pvc.intro")).color(MUTED));
            ui.horizontal_top(|ui| {
                crate::theme::column(ui, 280.0, crate::theme::tall(ctx, 480.0, 30.0), |ui| {
                    let tool = w.tool();
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(tx.t("pvc.tool")).color(TEXT));
                        let label = |t: &Value| crate::simtab::clean_line(&t.get("name").map(crate::jobtext::js_string).unwrap_or_default());
                        let mut pick = None;
                        crate::controls::combo("pvc-tool").selected_text(label(&tool)).show_ui(ui, |ui| {
                            for t in &w.tools {
                                let id = t.get("id").cloned().unwrap_or(Value::Null);
                                if ui.selectable_label(t.get("id") == tool.get("id"), label(t)).clicked() {
                                    pick = Some(id);
                                }
                            }
                        });
                        if let Some(id) = pick {
                            let tools = w.tools.clone();
                            pc::pick_tool(&mut w.o, &tools, id);
                        }
                    });
                    let (gw, gh) = (w.gw as f64, w.gh as f64);
                    for (i, (k, label, tip, _, _, step)) in pc::FIELDS.iter().enumerate() {
                        let unit = if matches!(k, K::Contrast | K::Gamma) { "" } else { "mm" };
                        let tip = if tip.is_empty() { String::new() } else { tx.t(tip) };
                        if let Some(v) = num_row(ui, &tx.t(label), &tip, w.o.val(*k), *step, unit) {
                            pc::input(&mut w.o, *k, v, gw, gh);
                        }
                        if i == 6 {
                            // Richtung der Linien nach der Zustellung (wie in der App)
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(tx.t("pvc.lines")).color(TEXT));
                                crate::controls::combo("pvc-lines").selected_text(format!("{}°", crate::jsmath::js_num(w.o.lines))).show_ui(ui, |ui| {
                                    for a in pc::LINES {
                                        if ui.selectable_label(w.o.lines == a, format!("{a}°")).clicked() {
                                            w.o.lines = a;
                                        }
                                    }
                                });
                            });
                        }
                    }
                    crate::controls::check(ui, &mut w.o.invert, tx.t("pvc.invert")).on_hover_text(tx.t("pvc.invertTip"));
                });
                ui.vertical(|ui| {
                    let tool = w.tool();
                    let cur = w.done.as_ref().filter(|d| d.0 == key(&w.o));
                    let shown = w.done.as_ref().and_then(|d| d.1.as_ref());
                    draw(ui, shown, &w.o, &tool);
                    match cur {
                        None => {
                            ui.label(egui::RichText::new(tx.t("rlf.building")).color(MUTED));
                        }
                        Some((_, None)) => {
                            ui.label(egui::RichText::new(tx.t("pvc.tooMuch")).color(WARNING));
                        }
                        Some((_, Some(r))) => {
                            let p = pc::params(&w.o, &tool);
                            let (info, warn) = pc::notes(r, &p, &tool, bed, tx);
                            ui.label(egui::RichText::new(info).color(TEXT));
                            if !warn.is_empty() {
                                ui.label(egui::RichText::new(warn).color(WARNING));
                            }
                        }
                    }
                });
            });
            let ok = w.ready().is_some();
            let mut save = false;
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &tx.t("c3d.load"), ok, |ui| {
                save = crate::pagelook::button(ui, &tx.t("c3d.save"), false, false, ok).clicked();
            });
            if c {
                act = Act::Close;
            }
            if k {
                act = Act::Load;
            }
            if save {
                act = Act::Save;
            }
        });
        if !open {
            act = Act::Close;
        }
        // Drehrichtung wie spindleCode("M3"): erst beim Laden oder Speichern lesen
        let text = |w: &PhotoWin, tx: &crate::texts::Texts| {
            let spindle = if Settings::load().get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
            let tool = w.tool();
            w.ready().and_then(|r| pc::gcode(r, &pc::params(&w.o, &tool), &tool, spindle, tx))
        };
        match act {
            Act::None => self.iw.photo = Some(w),
            Act::Close => w.keep(),
            Act::Load => {
                w.keep();
                let Some(g) = text(&w, &self.tx) else { return self.iw.photo = Some(w) };
                let name = self.tx.tv("pvc.jobName", &[("name", w.name.clone())]);
                if self.load_text_job(&name, &g) {
                    self.log(self.tx.t("pvc.loaded"));
                } else {
                    self.iw.photo = Some(w);
                }
            }
            Act::Save => {
                w.keep();
                if let Some(g) = text(&w, &self.tx) {
                    let post = gcode::ActivePost::of(&Settings::load(), true);
                    let file = format!("{}-v.gcode", strip_ext(&w.name));
                    self.save_posted(&g, &post, &file);
                }
                self.iw.photo = Some(w);
            }
        }
    }
}
