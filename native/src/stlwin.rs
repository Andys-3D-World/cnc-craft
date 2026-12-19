//! FENSTER „3D-MODELL IN 2D UMWANDELN“ im Probestück – wie src-ui/stlw.rs (Rechnung in modelcore.rs):
//! links das schattierte Modell (stlshade.rs der App) mit der roten Schnittebene und die sechs Blickrichtungen, rechts die
//! 2D-Konturen mit Maßen (Blau = Außenkontur, Gelb = Loch, Rot = offene Linie), darunter Höhe, Maßstab, Löcher und
//! „Automatisch zerlegen“. Weiter zu 3D-Fräsen (Fräse), In Schichten und Reparieren – je ein eigenes Fenster.
//! Eingefügt wird nur in die Zeichnung, an die Maschine geht nichts.
//! „Zeichnung neu einlesen“ (re): dasselbe Fenster, vorbelegt mit Ansicht, Höhe, Maßstab, Löchern und Erkennung vom
//! letzten Mal (MeshCut im `imp` der Formen), ohne 3D-Fräsen/Schichten/Reparieren; „Vergleichen“ gibt die Konturen in
//! Modell-Koordinaten an den Vergleich (reimpwin.rs), wie stl_open_bytes mit re in src-ui/stlins.rs.
use crate::imgwin::no_icons;
use crate::modelcore::{self as mc, Model, Views, VIEWS};
use crate::stlslice::Slice;
use crate::texts::Texts;
use crate::theme::{MUTED, TEXT, WARNING};
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense, Stroke};
use serde_json::Value;
use std::sync::Arc;

/// Größe der beiden Bilder (wie die Leinwände der App)
const PIC: [f32; 2] = [330.0, 250.0];

/// was das Fenster zum Schluss tun soll
pub enum Next {
    Cam3d(Arc<Model>, String),
    Layers(Arc<Model>, String, f64),
    Edit(Arc<Model>),
    /// Oberseite als Vertiefung (Relief-Fenster mit „Umkehren“)
    Recess(Arc<Model>, String),
}

/// Fenster „3D-Modell in 2D umwandeln“
pub struct StlWin {
    pub model: Arc<Model>,
    views: Views,
    view: String,
    slider: f64,
    scale: String,
    holes: bool,
    feat: bool,
    slice: Option<Slice>,
    /// schattiertes Bild je Ansicht: (Ansicht, Einpassung, Bild)
    pic: Option<(String, crate::stlshade::Fit, egui::TextureHandle)>,
    /// Neu einlesen: (Zeichnung im Projekt, Inhalt der Datei)
    pub re: Option<(String, Vec<u8>)>,
}

impl StlWin {
    pub fn new(model: Model) -> Self {
        let mut w = StlWin { model: Arc::new(model), views: Views::default(), view: String::new(), slider: 500.0, scale: "100".into(), holes: true, feat: false, slice: None, pic: None, re: None };
        // Start: Ansicht „Oben“ mit automatisch gesuchter Höhe
        w.apply_view("top");
        w
    }
    /// Neu einlesen: Einstellungen vom letzten Mal übernehmen (stl_open mit start in src-ui/stlw.rs)
    pub fn reimport(model: Model, source: String, bytes: Vec<u8>, start: Option<&Value>) -> Self {
        let mut w = StlWin::new(model);
        w.re = Some((source, bytes));
        let Some(st) = start.filter(|v| v.is_object()) else { return w };
        let v = st.get("v").and_then(Value::as_str).unwrap_or("");
        w.scale = match st.get("p") {
            Some(Value::Number(n)) => crate::jsmath::js_num(n.as_f64().unwrap_or(f64::NAN)),
            Some(Value::String(t)) => t.clone(),
            _ => String::new(),
        };
        w.holes = crate::shapes::truthy(st.get("holes"));
        if VIEWS.contains(&v) {
            w.apply_view(v);
        }
        if st.get("feat") == Some(&Value::Bool(true)) {
            w.feat = true;
        } else {
            let (lo, hi) = w.range();
            let h = st.get("h").and_then(Value::as_f64).unwrap_or(f64::NAN);
            w.slider = mc::slider_of(lo + h, lo, hi);
            w.update();
        }
        w
    }
    fn pct(&self) -> f64 {
        mc::pf_or(&self.scale, 100.0)
    }
    fn range(&mut self) -> (f64, f64) {
        self.views.range(&self.model.welded, &self.view)
    }
    fn apply_view(&mut self, v: &str) {
        self.view = v.to_string();
        let best = self.views.best(&self.model.welded, v);
        let (lo, hi) = self.range();
        self.slider = mc::slider_of(best, lo, hi);
        self.update();
    }
    fn update(&mut self) {
        let (lo, hi) = self.range();
        let h = mc::height_of(self.slider, lo, hi);
        self.slice = self.views.slice(&self.model.welded, &self.view, h);
    }
    fn features(&mut self) -> Value {
        self.views.features(&self.model.welded, &self.view)
    }
}

/// Schnitt-Linien (u, v, geschlossen, Loch) und Rand, wie `Loops` im Fenster
struct Loops {
    height: f64,
    loops: Vec<(Vec<(f64, f64)>, bool, bool)>,
    min_u: f64,
    max_u: f64,
    min_v: f64,
    max_v: f64,
}

/// Kachel für einen anderen Weg mit dem Modell: Symbol, Name, kurze Erklärung; Rand in Akzentfarbe beim Darüberfahren
fn way_tile(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, icon: &str, title: &str, desc: &str, w: f32) -> egui::Response {
    use crate::theme::{ACCENT, BG_INPUT, BG_PANEL2, BORDER};
    let pad = 10.0;
    let p = ui.painter().clone();
    let tg = p.layout(title.to_string(), crate::theme::font(12.0, crate::theme::W::Semi), TEXT, w - 2.0 * pad - 26.0);
    let dg = p.layout(desc.to_string(), crate::theme::font(10.5, crate::theme::W::Regular), MUTED, w - 2.0 * pad);
    let h = (pad + tg.size().y.max(20.0) + 6.0 + dg.size().y + pad).max(78.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let hover = resp.hovered();
    let r = if resp.is_pointer_button_down_on() { rect.shrink(1.0) } else { rect };
    p.rect_filled(r, 8, if hover { BG_PANEL2 } else { BG_INPUT });
    p.rect_stroke(r, 8, Stroke::new(1.0, if hover { ACCENT } else { BORDER }), egui::StrokeKind::Inside);
    let ir = Rect::from_min_size(r.min + vec2(pad, pad), vec2(20.0, 20.0));
    icons.paint(ui.ctx(), &p, icon, ir, if hover { ACCENT } else { TEXT });
    // einzeilig mittig neben dem Symbol, mehrzeilig oben bündig; die Erklärung beginnt darunter
    let ty = if tg.size().y > 20.0 { ir.min.y - 1.0 } else { ir.center().y - tg.size().y / 2.0 };
    let below = (ty + tg.size().y).max(ir.max.y) + 6.0;
    p.galley(pos2(ir.max.x + 6.0, ty), tg, TEXT);
    p.galley(pos2(r.min.x + pad, below), dg, MUTED);
    if hover {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn loops_of(s: &Slice, holes: bool) -> Loops {
    Loops {
        height: s.height,
        loops: s.loops.iter().filter(|l| holes || !l.is_hole).map(|l| (l.points.iter().map(|p| (p.u, p.v)).collect(), l.closed, l.is_hole)).collect(),
        min_u: s.min_u,
        max_u: s.max_u,
        min_v: s.min_v,
        max_v: s.max_v,
    }
}

fn num_or(v: &Value, k: &str, d: f64) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(d)
}

fn feature_loops(f: &Value, max_w: f64) -> Loops {
    let feats: Vec<Value> = f.get("features").and_then(Value::as_array).cloned().unwrap_or_default();
    Loops {
        height: max_w,
        loops: feats
            .iter()
            .map(|x| {
                let pts = x.get("points").and_then(Value::as_array).map(|a| a.iter().map(|p| (num_or(p, "u", 0.0), num_or(p, "v", 0.0))).collect()).unwrap_or_default();
                (pts, true, x.get("kind").and_then(Value::as_str) != Some("outside"))
            })
            .collect(),
        min_u: num_or(f, "minU", f64::INFINITY),
        max_u: num_or(f, "maxU", f64::NEG_INFINITY),
        min_v: num_or(f, "minV", f64::INFINITY),
        max_v: num_or(f, "maxV", f64::NEG_INFINITY),
    }
}

const BLUE: Color32 = Color32::from_rgb(0x3a, 0xa0, 0xff);
const AMBER: Color32 = Color32::from_rgb(0xff, 0xc1, 0x07);
const RED: Color32 = Color32::from_rgb(0xff, 0x4d, 0x4d);
const BG: Color32 = Color32::from_rgb(0x12, 0x12, 0x16);

/// rote Schnittlinien auf dem 3D-Bild (lines3d)
fn lines3d(p: &egui::Painter, rect: Rect, s: &Loops, fit: crate::stlshade::Fit) {
    let az = (-35.0 * std::f64::consts::PI) / 180.0;
    let el = (35.0 * std::f64::consts::PI) / 180.0;
    let (ca, sa, ce, se) = (az.cos(), az.sin(), el.cos(), el.sin());
    let w = s.height - fit.cw;
    let k = rect.width() / PIC[0];
    let at = |pu: f64, pv: f64| {
        let (u, v) = (pu - fit.cu, pv - fit.cv);
        let (u1, v1) = (u * ca - v * sa, u * sa + v * ca);
        rect.min + vec2((fit.cx + u1 * fit.scale) as f32 * k, (fit.cy - (w * ce + v1 * se) * fit.scale) as f32 * k)
    };
    for (pts, closed, _) in &s.loops {
        let mut q: Vec<egui::Pos2> = pts.iter().map(|(u, v)| at(*u, *v)).collect();
        if *closed && q.len() > 1 {
            q.push(q[0]);
        }
        p.add(egui::Shape::line(q, Stroke::new(2.0, RED)));
    }
}

/// die 2D-Konturen eingepasst, mit Maßen (paint2d)
fn paint2d(p: &egui::Painter, rect: Rect, tx: &Texts, s: Option<&Loops>, pct: f64) {
    p.rect_filled(rect, 8, BG);
    let Some(s) = s.filter(|s| !s.loops.is_empty()) else {
        p.text(rect.center(), egui::Align2::CENTER_CENTER, tx.t("stl.noContour"), egui::FontId::proportional(13.0), Color32::from_gray(0x88));
        return;
    };
    let (w, hh) = (rect.width() as f64, rect.height() as f64);
    let (span_u, span_v) = (s.max_u - s.min_u, s.max_v - s.min_v);
    let pad = 28.0;
    let sc = ((w - pad * 2.0) / span_u.max(1e-6)).min((hh - pad * 2.0) / span_v.max(1e-6));
    let (ox, oy) = ((w - span_u * sc) / 2.0, (hh + span_v * sc) / 2.0);
    let at = |u: f64, v: f64| rect.min + vec2((ox + (u - s.min_u) * sc) as f32, (oy - (v - s.min_v) * sc) as f32);
    // Fläche leicht füllen: Außenkonturen hell, Löcher wieder im Grund (genügt für die Vorschau)
    for (pts, closed, hole) in &s.loops {
        if !closed || pts.len() < 3 {
            continue;
        }
        let q: Vec<egui::Pos2> = pts.iter().map(|(u, v)| at(*u, *v)).collect();
        let fill = if *hole { BG } else { Color32::from_rgba_unmultiplied(0, 122, 204, 46) };
        p.add(egui::Shape::Path(egui::epaint::PathShape { points: q, closed: true, fill, stroke: Stroke::NONE.into() }));
    }
    for (pts, closed, hole) in &s.loops {
        let mut q: Vec<egui::Pos2> = pts.iter().map(|(u, v)| at(*u, *v)).collect();
        if *closed && q.len() > 1 {
            q.push(q[0]);
        }
        let col = if !closed {
            RED
        } else if *hole {
            AMBER
        } else {
            BLUE
        };
        p.add(egui::Shape::line(q, Stroke::new(1.6, col)));
    }
    let f = pct / 100.0;
    let font = egui::FontId::monospace(12.0);
    let c = Color32::from_rgb(0xcf, 0xcf, 0xe0);
    p.text(pos2(rect.center().x, rect.max.y - 8.0), egui::Align2::CENTER_BOTTOM, format!("{} mm", crate::jsmath::to_fixed(span_u * f, 2)), font.clone(), c);
    let g = p.layout_no_wrap(format!("{} mm", crate::jsmath::to_fixed(span_v * f, 2)), font, c);
    let pos = pos2(rect.min.x + 4.0, rect.center().y + g.size().x / 2.0);
    p.add(egui::epaint::TextShape::new(pos, g, c).with_angle(-std::f32::consts::FRAC_PI_2));
}

enum Act {
    None,
    Close,
    Insert,
    Next(u8),
}

impl App {
    /// 3D-Modell (Datei schon gelesen): einlesen und das Fenster öffnen; Fehler in die Konsole
    pub(crate) fn import_model(&mut self, name: String, bytes: Vec<u8>) {
        self.log(self.tx.tv("stl.reading", &[("name", name.clone())]));
        if crate::stepjob::is_step(&name) {
            return self.step_open(name, bytes, crate::stepjob::Goal::Import);
        }
        match mc::read(&self.tx, &name, &bytes) {
            Ok((m, lines)) => {
                for l in lines {
                    self.log(l);
                }
                self.st.models.stl = Some(StlWin::new(m));
            }
            Err(e) => self.log(self.tx.tv("stl.loadError", &[("e", e)])),
        }
    }

    /// Fenster rund um 3D-Modelle
    pub(crate) fn model_windows(&mut self, ctx: &egui::Context) {
        self.step_frame(ctx);
        self.stl_window(ctx);
        self.model_more_windows(ctx);
    }

    fn stl_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.st.models.stl.take() else { return };
        let mill = self.project.bed_mode(self.project.active) == "mill";
        let tx = &self.tx;
        let icons = &mut self.icons;
        let mut act = Act::None;
        let mut open = true;
        // Bild der Ansicht
        if w.pic.as_ref().is_none_or(|p| p.0 != w.view) {
            let view = w.view.clone();
            let model = w.model.clone();
            if let Some((vc, _)) = w.views.get(&model.welded, &view) {
                let (fit, px) = crate::stlshade::shade(&model.welded, vc, PIC[0] as usize, PIC[1] as usize);
                let img = egui::ColorImage::from_rgba_unmultiplied([PIC[0] as usize * 2, PIC[1] as usize * 2], &px);
                w.pic = Some((view, fit, ctx.load_texture("stl-shade", img, egui::TextureOptions::LINEAR)));
            }
        }
        let pct = w.pct();
        let (lo, hi) = w.range();
        let feats = if w.feat { Some(w.features()) } else { None };
        let title = no_icons(&tx.t("stl.title"));
        crate::theme::window(title).id(egui::Id::unique("stl-win")).open(&mut open).collapsible(false).resizable(false).default_width(700.0).show(ctx, |ui| {
            let size: Vec<String> = w.model.size.iter().map(|s| crate::jsmath::js_num(s.parse::<f64>().unwrap_or(f64::NAN))).collect();
            ui.label(egui::RichText::new(format!("{} · {} mm", crate::simtab::clean_line(&w.model.name), size.join(" × "))).color(MUTED).monospace());
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(tx.t("stl.step1")).color(MUTED).strong());
                    let (rect, _) = ui.allocate_exact_size(vec2(PIC[0], PIC[1]), Sense::hover());
                    let p = ui.painter_at(rect);
                    p.rect_filled(rect, 8, BG);
                    if let Some((_, fit, t)) = &w.pic {
                        p.image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        if !w.feat {
                            if let Some(s) = &w.slice {
                                lines3d(&p, rect, &loops_of(s, true), *fit);
                            }
                        }
                    }
                    egui::Grid::new("stl-views").spacing(vec2(6.0, 6.0)).show(ui, |ui| {
                        for (i, v) in VIEWS.iter().enumerate() {
                            let on = w.view == *v;
                            if ui.add_sized(vec2(104.0, 26.0), egui::Button::new(tx.t(&format!("stl.view.{v}"))).selected(on)).clicked() {
                                w.apply_view(v);
                            }
                            if i % 3 == 2 {
                                ui.end_row();
                            }
                        }
                    });
                });
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(tx.t("stl.step2")).color(MUTED).strong());
                    let (rect, _) = ui.allocate_exact_size(vec2(PIC[0], PIC[1]), Sense::hover());
                    let p = ui.painter_at(rect);
                    let shown = match &feats {
                        Some(f) => Some(feature_loops(f, hi)),
                        None => w.slice.as_ref().map(|s| loops_of(s, w.holes)),
                    };
                    paint2d(&p, rect, tx, shown.as_ref(), pct);
                    let info = match &feats {
                        Some(f) => mc::feature_info(tx, f, pct).0,
                        None => w.slice.as_ref().and_then(|s| mc::slice_info(tx, s, pct)),
                    };
                    ui.label(egui::RichText::new(info.unwrap_or_else(|| tx.t("stl.noContour"))).color(TEXT));
                });
            });
            ui.add_space(8.0);
            ui.label(egui::RichText::new(tx.t("stl.step3")).color(MUTED).strong());
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!w.feat, |ui| {
                    ui.spacing_mut().slider_width = 560.0;
                    if ui.add(egui::Slider::new(&mut w.slider, 0.0..=1000.0).step_by(1.0).show_value(false)).changed() {
                        w.update();
                    }
                });
                let hv = if w.feat { "–".to_string() } else { tx.tv("stl.aboveBed", &[("v", crate::jsmath::to_fixed(mc::height_of(w.slider, lo, hi) - lo, 2))]) };
                ui.label(egui::RichText::new(hv).monospace());
            });
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!w.feat, |ui| {
                    if ui.button(no_icons(&tx.t("stl.auto"))).on_hover_text(tx.t("stl.autoTip")).clicked() {
                        let best = w.views.best(&w.model.welded, &w.view);
                        w.slider = mc::slider_of(best, lo, hi);
                        w.update();
                    }
                    for (k, f) in [("stl.hBottom", 0.02), ("stl.hMiddle", 0.5), ("stl.hTop", 0.98)] {
                        if ui.button(tx.t(k)).clicked() {
                            w.slider = crate::jsmath::js_round(f * 1000.0);
                            w.update();
                        }
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("%");
                    let r = ui.add(egui::TextEdit::singleline(&mut w.scale).desired_width(56.0));
                    crate::calcnum::leave(&mut w.scale, &r);
                    ui.label(tx.t("stl.scale"));
                });
            });
            ui.add_enabled_ui(!w.feat, |ui| ui.checkbox(&mut w.holes, tx.t("stl.holes")));
            ui.checkbox(&mut w.feat, no_icons(&tx.t("stl.autoFeat"))).on_hover_text(tx.t("stl.autoFeatTip"));
            let warn = match &feats {
                Some(f) => mc::feature_info(tx, f, pct).1,
                None => match &w.slice {
                    Some(s) if s.open_count > 0 => tx.tv("stl.openWarning", &[("n", s.open_count.to_string())]),
                    _ => String::new(),
                },
            };
            if !warn.is_empty() {
                ui.label(egui::RichText::new(warn).color(WARNING));
            }
            let can = match &feats {
                Some(f) => f.get("features").and_then(Value::as_array).is_some_and(|a| !a.is_empty()),
                None => w.slice.as_ref().is_some_and(|s| !s.loops.is_empty()),
            };
            // beim Neu-Einlesen nur vergleichen (wie html(…, re) in stlw.rs)
            let re = w.re.is_some();
            if !re {
                // 4. andere Wege mit dem Modell: Kacheln mit Symbol, Name und kurzer Erklärung
                ui.add_space(10.0);
                ui.label(egui::RichText::new(tx.t("stl.step4")).color(MUTED).strong());
                ui.add_space(2.0);
                let mut ways: Vec<(u8, &str, &str, &str, &str)> = vec![];
                if mill {
                    ways.push((0, "surface", "c3d.open", "stl.way.c3d", "c3d.openTip"));
                    ways.push((3, "relief", "rlf.modelBtn", "stl.way.recess", "rlf.modelBtnTip"));
                }
                ways.push((1, "layers", "stl.lay.btn", "stl.way.layers", "stl.lay.openTip"));
                ways.push((2, "heal", "mesh.btn", "stl.way.mesh", "mesh.btnTip"));
                let gap = 8.0;
                let tw = ((ui.available_width() - gap * (ways.len() as f32 - 1.0)) / ways.len() as f32).floor();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (k, icon, title, desc, tip) in ways {
                        if way_tile(ui, icons, icon, &no_icons(&tx.t(title)), &tx.t(desc), tw).on_hover_text(tx.t(tip)).clicked() {
                            act = Act::Next(k);
                        }
                    }
                });
            }
            // Fußleiste: Abbrechen links, der Hauptweg rechts in Akzentfarbe
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if crate::pagelook::button_w(ui, &tx.t("dlg.cancel"), crate::pagelook::Tone::Plain, true, 110.0).clicked() {
                    act = Act::Close;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ok = tx.t(if re { "reimp.compare" } else { "stl.insert" });
                    if crate::pagelook::button_w(ui, &no_icons(&ok), crate::pagelook::Tone::Primary, can, 200.0).clicked() {
                        act = Act::Insert;
                    }
                    if !can {
                        ui.label(egui::RichText::new(tx.t("stl.noContour")).color(MUTED).small());
                    }
                });
            });
        });
        if !open {
            act = Act::Close;
        }
        match act {
            Act::None => self.st.models.stl = Some(w),
            Act::Close => {}
            Act::Insert => {
                if !self.stl_insert(&mut w) {
                    self.st.models.stl = Some(w);
                }
            }
            Act::Next(k) => {
                let next = match k {
                    0 => Next::Cam3d(w.model.clone(), w.view.clone()),
                    1 => Next::Layers(w.model.clone(), w.view.clone(), w.pct() / 100.0),
                    3 => Next::Recess(w.model.clone(), w.view.clone()),
                    _ => Next::Edit(w.model.clone()),
                };
                // Reparieren: das Import-Fenster bleibt darunter offen, bis „Übernehmen“ es ersetzt
                if matches!(next, Next::Edit(_) | Next::Layers(..)) {
                    self.st.models.stl = Some(w);
                }
                self.model_next(next);
            }
        }
    }

    /// Einfügen (insert in stlins.rs). true = eingefügt, Fenster zu
    fn stl_insert(&mut self, w: &mut StlWin) -> bool {
        let pct = w.pct();
        let file = w.model.name.clone();
        // Import-Lauf (newId); beim Neu-Einlesen "file" und in Modell-Koordinaten
        let (run, raw) = if w.re.is_some() { ("file".to_string(), true) } else { (crate::edit::new_id(&mut self.seed), false) };
        if w.feat {
            let f = w.features();
            if f.get("features").and_then(Value::as_array).is_none_or(|a| a.is_empty()) {
                return false;
            }
            let o = mc::Origin { run, cut: mc::cut_of(&w.view, 0.0, pct, true, true), raw };
            let shapes = mc::feature_shapes(&f, pct / 100.0, &file, &mut self.seed, &o);
            if let Some((source, bytes)) = w.re.take() {
                self.reimport_take(&source, &file, shapes, bytes);
                return true;
            }
            let msg = mc::feat_inserted_text(&self.tx, &shapes);
            self.ed.add(&mut self.project, shapes);
            self.refresh(false);
            self.log(msg);
            return true;
        }
        let (lo, _) = w.views.range(&w.model.welded, &w.view);
        let Some(s) = w.slice.as_ref().filter(|s| !s.loops.is_empty()) else { return false };
        let o = mc::Origin { run, cut: mc::cut_of(&w.view, s.height - lo, pct, w.holes, false), raw };
        let shapes = mc::slice_shapes(s, pct / 100.0, w.holes, &file, &mut self.seed, &o);
        if let Some((source, bytes)) = w.re.take() {
            self.reimport_take(&source, &file, shapes, bytes);
            return true;
        }
        let msg = mc::inserted_text(&self.tx, &w.view, s, lo, pct, w.holes);
        self.ed.add(&mut self.project, shapes);
        self.refresh(false);
        self.log(msg);
        true
    }
}

/// Zustand aller 3D-Modell-Fenster (eine Zeile in shell::UiState)
#[derive(Default)]
pub struct ModelWins {
    /// STEP-Dateien, die gerade im Hintergrund gerechnet werden
    pub step: crate::stepjob::Steps,
    pub stl: Option<StlWin>,
    pub cam: Option<crate::modelwin::ModelCamWin>,
    pub stlx: Option<crate::stlexport::StlWin>,
    pub lay: Option<crate::stllay::LayWin>,
    pub mesh: Option<crate::meshedit::MeshEd>,
    pub body: Option<crate::bodywin::BodyWin>,
    pub two: Option<crate::twowin::TwoDlg>,
    /// Zweiseitig: Rückfrage vor der Rückseite, Seite des geladenen Jobs
    pub twoj: crate::twowin::TwoJob,
}

impl App {
    /// weitere Fenster aus dem Import-Fenster (3D-Fräsen, Schichten, Reparieren)
    fn model_more_windows(&mut self, ctx: &egui::Context) {
        self.model_cam_window(ctx);
        self.stl_export_window(ctx);
        self.layers_window(ctx);
        self.mesh_edit_window(ctx);
        self.body_window(ctx);
        self.two_window(ctx);
    }

    fn model_next(&mut self, n: Next) {
        match n {
            // wie cam3d in stlins.rs: Dreiecke in der gewählten Blickrichtung, Name = Datei
            Next::Cam3d(m, view) => match mc::view_positions(&m.welded, &view) {
                Ok(pos) => self.open_model_cam(m.name.clone(), pos),
                Err(e) => self.log(self.tx.tv("stl.loadError", &[("e", e)])),
            },
            Next::Layers(m, view, scale) => self.open_layers(m, &view, scale),
            Next::Edit(m) => self.mesh_edit_open(&m.name, &m.positions),
            Next::Recess(m, view) => match mc::view_positions(&m.welded, &view) {
                Ok(pos) => match crate::reliefwin::ReliefWin::from_model(m.name.clone(), &pos) {
                    Some(w) => self.iw.relief = Some(w),
                    None => self.log(self.tx.t("rlf.modelFlat")),
                },
                Err(e) => self.log(self.tx.tv("stl.loadError", &[("e", e)])),
            },
        }
    }
}
