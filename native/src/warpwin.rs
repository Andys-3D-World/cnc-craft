//! FENSTER „VERBIEGEN“ – acht Arten als Bildkacheln (gezeichnet mit der echten Rechnung), dazu die Regler, eine Vorschau im
//! Fenster und gelb in der Zeichnung. Gerechnet und eingesetzt wird in warp.rs. Bei „In eine Form“ und „An eine Linie“ darf
//! man die zweite Form auch bei offenem Fenster anklicken.
use crate::fontlib::{self, Fail};
use crate::gens::{check, look, num, pick, stage, XY};
use crate::shapes::Pt;
use crate::texts::Texts;
use crate::textshape::TextParams;
use crate::warp::{self, Done, Fields, Init, Stop};
use crate::warpgeo::{self, limit, Guide, Opts, Warp, KINDS};
use crate::{theme, App};
use eframe::egui::{self, vec2, Color32, Pos2, Rect, RichText, Sense, Stroke, StrokeKind};
use std::cell::OnceCell;

pub struct WarpWin {
    pub init: Init,
    pub f: Fields,
    /// zuletzt gerechnet, mit den Feldern dazu
    done: Option<(Fields, Result<Done, Stop>)>,
    /// Text vor der Änderung, sobald bekannt
    text: Option<TextParams>,
    /// noch gerade: die zweite Form fehlt
    plain: Option<Done>,
    /// Stand der Zeichnung, zu dem `init` passt (Beds::rev)
    seen: u64,
}

pub enum Act {
    Run,
    Remove,
}

const W: f32 = 440.0;

/// eine Kachel: Flächen der Buchstaben und die Linien der zweiten Form
struct Pic {
    tris: Vec<[XY; 3]>,
    lines: Vec<(Vec<XY>, bool)>,
    guide: Vec<(Vec<XY>, bool)>,
}

fn heart(k: f64) -> Vec<XY> {
    let t = |i: usize| i as f64 / 96.0 * std::f64::consts::TAU;
    (0..96).map(|i| t(i)).map(|t| [k * 16.0 * t.sin().powi(3), k * (13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos())]).collect()
}

/// „ABC“ in dieser Art; ohne Schriften drei Balken
fn pic(kind: &str) -> Pic {
    let p = TextParams { text: "ABC".into(), height_mm: 20.0, bold: true, ..TextParams::default() };
    let rings: Vec<Vec<XY>> = match fontlib::trace(&p, false) {
        Ok((t, _)) if !t.loops.is_empty() => t.loops,
        _ => [0.0, 18.0, 36.0].iter().map(|x| vec![[*x, 0.0], [x + 12.0, 0.0], [x + 12.0, 20.0], [*x, 20.0]]).collect(),
    };
    let o = Opts { kind: kind.into(), angle: 150.0, arch: 60.0, wave: 28.0, wedge: 45.0, bulge: 90.0, twist: 110.0, margin: 1.5, ..Opts::default() };
    let guide = match kind {
        "fill" => Some(Guide::Area(heart(1.7))),
        "along" => Some(Guide::Line((0..=76).map(|i| i as f64).map(|x| [x, 6.0 * ((x - 30.0) / 84.0 * std::f64::consts::TAU).cos()]).collect())),
        _ => None,
    };
    let frame = warpgeo::frame(rings.iter().flatten()).unwrap_or([0.0, 0.0, 48.0, 20.0]);
    let lines: Vec<(Vec<XY>, bool)> = match Warp::new(&o, frame, guide.as_ref()) {
        Ok(w) => rings.iter().map(|r| (w.outline(r, true, 0.05), true)).collect(),
        Err(_) => Vec::new(),
    };
    let tris = look::even_odd(&lines.iter().map(|l| l.0.as_slice()).collect::<Vec<_>>());
    Pic { tris, lines, guide: guide.iter().flat_map(|g| g.lines()).map(|(l, c)| (l.to_vec(), c)).collect() }
}

thread_local! {
    static PICS: OnceCell<Vec<Pic>> = const { OnceCell::new() };
}

/// eingepasst in `r`: mm → Bildschirm, Y nach oben
fn fit(r: Rect, b: [f64; 4]) -> impl Fn(&XY) -> Pos2 {
    let s = (r.width() as f64 / (b[2] - b[0]).max(1e-6)).min(r.height() as f64 / (b[3] - b[1]).max(1e-6));
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    move |q| r.center() + vec2(((q[0] - cx) * s) as f32, ((cy - q[1]) * s) as f32)
}
fn all<'a>(a: &'a [(Vec<XY>, bool)], b: &'a [(Vec<XY>, bool)]) -> Option<[f64; 4]> {
    warpgeo::frame(a.iter().chain(b).flat_map(|l| &l.0))
}

fn paint(p: &egui::Painter, r: Rect, pic: &Pic, col: Color32) {
    let Some(b) = all(&pic.lines, &pic.guide) else { return };
    let at = fit(r, b);
    let mut m = egui::Mesh::default();
    for q in pic.tris.iter().flatten() {
        m.colored_vertex(at(q), col);
    }
    m.indices = (0..m.vertices.len() as u32).collect();
    p.add(egui::Shape::mesh(m));
    for (l, c) in &pic.guide {
        p.extend(look::outline(&l.iter().map(&at).collect::<Vec<_>>(), *c, Stroke::new(1.2, theme::FLY_ORANGE)));
    }
    // dünne Linie darüber: glatte Ränder
    for (l, c) in &pic.lines {
        p.extend(look::outline(&l.iter().map(&at).collect::<Vec<_>>(), *c, Stroke::new(0.7, col)));
    }
}

/// Bildkacheln der Arten
fn kinds(ui: &mut egui::Ui, tx: &Texts, kind: &mut String) {
    let gap = 6.0;
    let w = (W - 3.0 * gap) / 4.0;
    egui::Grid::new("warp-kinds").spacing(vec2(gap, gap)).show(ui, |ui| {
        for (n, k) in KINDS.iter().enumerate() {
            let on = kind == k;
            let (r, resp) = ui.allocate_exact_size(vec2(w, 76.0), Sense::click());
            let name = tx.t(&format!("wp.k.{k}"));
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &name));
            let hot = resp.hovered() || resp.has_focus();
            let edge = if on || hot { theme::ACCENT } else { theme::BORDER };
            ui.painter().rect(r, 8, if on { theme::ACCENT.gamma_multiply(0.22) } else { theme::BG_INPUT }, Stroke::new(if on { 2.0 } else { 1.0 }, edge), StrokeKind::Inside);
            let area = Rect::from_min_max(r.min + vec2(9.0, 7.0), egui::pos2(r.max.x - 9.0, r.max.y - 24.0));
            PICS.with(|c| paint(ui.painter(), area, &c.get_or_init(|| KINDS.iter().map(|k| pic(k)).collect())[n], if on || hot { theme::TEXT } else { theme::MUTED }));
            ui.painter().text(egui::pos2(r.center().x, r.max.y - 12.0), egui::Align2::CENTER_CENTER, &name, egui::FontId::proportional(12.0), if on || hot { theme::TEXT } else { theme::MUTED });
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tx.t(&format!("wp.tip.{k}"))).clicked() {
                *kind = k.to_string();
            }
            if n % 4 == 3 {
                ui.end_row();
            }
        }
    });
}

/// Regler der gewählten Art; `area` = die zweite Form ist geschlossen
fn fields(ui: &mut egui::Ui, tx: &Texts, o: &mut Opts, area: bool) {
    let n = |ui: &mut egui::Ui, k: &str, v: &mut f64, step: f64, unit: &str| {
        let (lo, hi) = limit(k);
        num(ui, tx.t(&format!("wp.{k}")), v, lo, hi, step, unit);
    };
    match o.kind.as_str() {
        "arc" => n(ui, "angle", &mut o.angle, 1.0, "°"),
        "arch" => {
            n(ui, "arch", &mut o.arch, 1.0, "%");
            pick(ui, tx, "wp-arch-edge", tx.t("wp.edge"), &mut o.arch_edge, &warpgeo::EDGES, "wp.edge.");
        }
        "wave" => {
            n(ui, "wave", &mut o.wave, 1.0, "%");
            n(ui, "waves", &mut o.waves, 0.5, "");
            n(ui, "shift", &mut o.shift, 1.0, "%");
            pick(ui, tx, "wp-wave-edge", tx.t("wp.edge"), &mut o.wave_edge, &warpgeo::EDGES, "wp.edge.");
        }
        "wedge" => {
            n(ui, "wedge", &mut o.wedge, 1.0, "%");
            pick(ui, tx, "wp-dir", tx.t("wp.dir"), &mut o.dir, &warpgeo::DIRS, "wp.dir.");
        }
        "bulge" => n(ui, "bulge", &mut o.bulge, 1.0, "%"),
        "twist" => n(ui, "twist", &mut o.twist, 1.0, "°"),
        "fill" => {
            n(ui, "margin", &mut o.margin, 0.1, "mm");
            if area {
                n(ui, "ends", &mut o.ends, 1.0, "%");
            }
        }
        _ => {
            pick(ui, tx, "wp-sit", tx.t("wp.sit"), &mut o.sit, &warpgeo::SITS, "wp.sit.");
            if o.sit != "mid" {
                n(ui, "gap", &mut o.gap, 0.1, "mm");
            }
            check(ui, tx.t("wp.fit"), &mut o.fit);
            if !o.fit {
                pick(ui, tx, "wp-align", tx.t("wp.align"), &mut o.align, &warpgeo::ALIGNS, "wp.align.");
            }
            check(ui, tx.t("wp.flip"), &mut o.flip);
        }
    }
}

/// Vorschau: neue Linien, zweite Form in Orange
fn preview(ui: &mut egui::Ui, d: Option<&Done>, plain: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(W, 150.0), Sense::hover());
    let p = ui.painter_at(r);
    stage::field(&p, r);
    let Some(d) = d else { return };
    let Some(b) = all(&d.lines, &d.guide_lines) else { return };
    let at = fit(r.shrink(14.0), b);
    let line = |l: &(Vec<XY>, bool), st: Stroke| {
        p.extend(look::outline(&l.0.iter().map(&at).collect::<Vec<_>>(), l.1, st));
    };
    d.guide_lines.iter().for_each(|l| line(l, Stroke::new(1.2, theme::FLY_ORANGE)));
    d.lines.iter().for_each(|l| line(l, Stroke::new(1.4, if plain { theme::MUTED } else { theme::FLY_TEAL })));
}

impl WarpWin {
    pub fn new(init: Init, f: Fields) -> Self {
        WarpWin { init, f, done: None, text: None, plain: None, seen: 0 }
    }

    /// neu rechnen, wenn sich etwas geändert hat
    pub fn calc(&mut self) {
        let stale = self.done.as_ref().is_none_or(|(f, r)| *f != self.f || matches!(r, Err(Stop::Font(Fail::Pending))));
        if stale {
            let r = warp::run(&self.init, &self.f, &|p| fontlib::trace(p, false));
            self.plain = if let Err(Stop::Why(_)) = &r { warp::straight(&self.init, &self.f, &|p| fontlib::trace(p, false)) } else { None };
            if let Some(d) = r.as_ref().ok().or(self.plain.as_ref()) {
                self.text = d.text.clone();
            }
            self.done = Some((self.f.clone(), r));
        }
    }
    /// fertiges Ergebnis zu den Feldern, wie sie jetzt sind
    pub fn ready(&self) -> Option<&Done> {
        match &self.done {
            Some((f, Ok(d))) if *f == self.f && !d.lines.is_empty() => Some(d),
            _ => None,
        }
    }

    /// zeichnen; Antwort: (Knopf, schließen)
    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> (Option<Act>, bool) {
        self.calc();
        let (status, warn) = match self.done.as_ref().map(|d| &d.1) {
            Some(Ok(d)) if d.missing => {
                let font = self.f.text.as_ref().map(|t| t.font.clone()).unwrap_or_default();
                (tx.tv("text.fontMissing", &[("font", font), ("fallback", crate::textshape::FALLBACK_FONT.into())]), true)
            }
            Some(Ok(d)) => {
                let (m, warn) = warp::info(d, self.init.skipped);
                (tx.tv(&m.key, &m.vars), warn)
            }
            Some(Err(Stop::Why(k))) => (tx.t(k), true),
            Some(Err(Stop::Font(Fail::NoFonts))) => (tx.t("nat.fontsMissing"), true),
            Some(Err(Stop::Font(Fail::Load(e)))) => (tx.tv("text.fontLoadError", &[("e", e.clone())]), true),
            _ => {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
                (tx.t("text.fontLoading"), false)
            }
        };
        let can = self.ready().is_some();
        let bent = self.init.bent();
        let choices = self.init.choices(&self.f.o.kind);
        let area = self.ready().is_none_or(|d| d.is_area());
        let (mut open, mut act, mut shut) = (true, None, false);
        crate::theme::window(tx.t("wp.title")).id(egui::Id::unique(("edwin2", "warp"))).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.set_width(W);
            kinds(ui, tx, &mut self.f.o.kind);
            ui.add_space(6.0);
            preview(ui, self.done.as_ref().and_then(|d| d.1.as_ref().ok()).or(self.plain.as_ref()), self.plain.is_some());
            ui.add_space(6.0);
            egui::Grid::new("warp-fields").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                if let Some(was) = self.text.clone() {
                    let mut now = self.f.text.clone().unwrap_or_else(|| was.clone());
                    ui.label(tx.t("wp.text"));
                    ui.add(egui::TextEdit::multiline(&mut now.text).desired_rows(1).align(egui::Align2::LEFT_CENTER).desired_width(crate::gens::form::COL));
                    ui.end_row();
                    ui.label(tx.t("text.font"));
                    crate::textwin::font_combo(ui, tx, "warp", &mut now.font);
                    ui.end_row();
                    self.f.text = (now != was).then_some(now);
                }
                fields(ui, tx, &mut self.f.o, area);
                if self.f.o.guided() && choices > 1 {
                    ui.label(tx.t("wp.other"));
                    let k = self.f.pick % choices;
                    if ui.button(tx.tv("wp.otherBtn", &[("i", (k + 1).to_string()), ("n", choices.to_string())])).clicked() {
                        self.f.pick = (k + 1) % choices;
                    }
                    ui.end_row();
                }
                if self.f.o.guided() && choices > 0 {
                    check(ui, tx.t("wp.del"), &mut self.f.del);
                }
            });
            ui.add_space(4.0);
            // fehlt die zweite Form noch, sagt das schon die gelbe Zeile
            if self.plain.is_none() || choices > 0 {
                ui.label(RichText::new(tx.t(if self.f.o.guided() { "wp.hintShape" } else { "wp.hint" })).color(theme::MUTED));
            }
            ui.label(RichText::new(status).color(if warn { theme::WARNING } else { theme::MUTED }));
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t("wp.run")), can, |ui| {
                if bent && crate::pagelook::button(ui, &tx.t("wp.remove"), false, false, true).on_hover_text(tx.t("wp.removeTip")).clicked() {
                    act = Some(Act::Remove);
                }
            });
            if k {
                act = Some(Act::Run);
            }
            shut = c;
        });
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input();
        (act, !open || shut || esc)
    }
}

impl App {
    /// Doppelklick auf eine verbogene Form: ihr Fenster wieder öffnen. false = keine
    pub(crate) fn warp_edit(&mut self, i: usize) -> bool {
        let Some((init, f)) = warp::from_members(self.project.shapes(), i) else { return false };
        self.edw.open_none();
        let w = &mut self.edw.more;
        w.wp = Some(WarpWin::new(init, f));
        w.open = Some("warp");
        w.bed = self.project.active;
        true
    }

    /// Fenster zeichnen und ausführen; true = schließen
    pub(crate) fn win_warp(&mut self, ctx: &egui::Context) -> bool {
        let Some(w) = self.edw.more.wp.as_mut() else { return true };
        let shapes = self.project.shapes();
        // die Formen wurden inzwischen verschoben, oder eine zweite wurde angeklickt
        let moved = w.seen != self.project.beds.rev() && w.init.sync(shapes);
        w.seen = self.project.beds.rev();
        if moved | (w.f.o.guided() && w.init.offer(shapes, &self.ed.sel)) {
            w.f.pick = 0;
            w.done = None;
        }
        let (act, close) = w.ui(ctx, &self.tx);
        if act.is_none() {
            return close;
        }
        let (init, f) = (w.init.clone(), w.f.clone());
        match act {
            Some(Act::Run) => {
                let Some(d) = w.ready().cloned() else { return close };
                let mut m = Vec::new();
                self.ed.change(&mut self.project, |s, sel, seed| m = warp::apply(s, sel, seed, &init, &f, &d));
                self.edw.more.wp_o = f.o;
                self.ed_remember("warp");
                self.refresh(false);
                self.edit_log(m);
                true
            }
            Some(Act::Remove) => {
                let mut m = Vec::new();
                self.ed.change(&mut self.project, |s, sel, seed| m = warp::remove(s, sel, seed, &init));
                self.refresh(false);
                self.edit_log(m);
                true
            }
            None => close,
        }
    }

    /// Werte im offenen Fenster für ein Bild (lookscene.rs)
    pub(crate) fn warp_look(&mut self, set: &serde_json::Value) {
        if let Some(w) = self.edw.more.wp.as_mut() {
            w.f.o = w.f.o.clone().read(set);
        }
    }

    /// neue Linien gelb in der Zeichnung
    pub(crate) fn warp_overlay(&self, p: &egui::Painter, vr: Rect) {
        let Some(d) = self.edw.more.wp.as_ref().and_then(|w| w.ready()) else { return };
        let mm = crate::project::MM_TO_PX;
        let st = Stroke::new(1.4, Color32::from_rgb(0xff, 0xd1, 0x66));
        for (l, closed) in &d.lines {
            let pts: Vec<Pos2> = l.iter().map(|q| Pt { x: q[0] * mm, y: q[1] * mm }).map(|q| self.view.to_screen(vr, q.x as f32, q.y as f32)).collect();
            p.extend(look::outline(&pts, *closed, st));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tile_has_a_picture() {
        for k in KINDS {
            let p = pic(k);
            assert!(!p.tris.is_empty() && !p.lines.is_empty(), "{k}");
            assert_eq!(p.guide.len(), usize::from(["fill", "along"].contains(&k)), "{k}");
        }
    }

    /// Bild im Handbuch neu schreiben: cargo test --release warp_manual_picture -- --ignored
    #[test]
    #[ignore]
    fn warp_manual_picture() {
        let mut out = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="220" viewBox="0 0 640 220" fill="none" stroke-linecap="round" stroke-linejoin="round">"#);
        for (i, k) in KINDS.iter().enumerate() {
            let p = pic(k);
            let r = Rect::from_center_size(egui::pos2(80.0 + 160.0 * (i % 4) as f32, 42.0 + 110.0 * (i / 4) as f32), vec2(128.0, 66.0));
            let at = fit(r, all(&p.lines, &p.guide).unwrap());
            let path = |l: &[(Vec<XY>, bool)]| {
                let mut d = String::new();
                for (pts, closed) in l {
                    // gerundet auf Zehntel: Punkte, die dabei zusammenfallen, weg
                    let mut q: Vec<String> = pts.iter().map(&at).map(|a| format!("{:.1} {:.1}", a.x, a.y)).collect();
                    q.dedup();
                    d += &format!("M{}{}", q.join("L"), if *closed { "z" } else { "" });
                }
                d
            };
            if !p.guide.is_empty() {
                out += &format!(r##"<path d="{}" stroke="#f08c00" stroke-width="2"/>"##, path(&p.guide));
            }
            out += &format!(r##"<path d="{}" fill="#7048e8" fill-rule="evenodd"/>"##, path(&p.lines));
        }
        std::fs::write("src/hbart/warp.svg", out + "</svg>\n").unwrap();
    }
}
