//! MATERIAL ERKENNEN (Beta) im Probestück – Fenster wie src-ui/matw.rs, Rechnung materialdetect.rs der App (unverändert).
//!
//! 1. Kamera ausrichten  2. leeres Bett aufnehmen  3. Material auflegen, erkennen  4. Ecken prüfen/ziehen
//! 5. übernehmen → Material-Platte des Betts (alles ohne Material wird „verbraucht“, applyPlateFromCamera in stock.ts).
//! Das Kamerabild kommt aus dem Feed des Kamera-Abschnitts (camcore.rs) und wird wie in der App aufs Bett entzerrt
//! (lange Seite 600 Bildpunkte). Das Bild vom leeren Bett wird wie in der App gemerkt (JPEG, remember.rs).
//! Die Platte geht – wie alles im Probestück – nur in die eigene `trial-settings.json`.
use crate::camcore::{self, Frame};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::materialdetect as md;
use crate::stockplate::{self, Plate};
use crate::theme::{self, MUTED, SUCCESS, WARNING};
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, RichText, Sense, Stroke, TextureHandle, TextureOptions};
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::sync::Arc;

/// Bildpunkte der langen Bettseite für die Erkennung
const LONG: f64 = 600.0;

type P = [f64; 2];

/// Bild vom Bett (RGBA, Zeile 0 oben)
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}
struct RefStore {
    img: Img,
    bed: (f64, f64),
    calib_date: Value,
    when: String,
}
/// Ergebnis der Erkennung (wie DetectResult)
pub struct Res {
    pub w: usize,
    pub h: usize,
    pub plate: Vec<u8>,
    pub holes: Vec<u8>,
    pub coverage: f64,
    pub hole_count: f64,
    pub used_ref: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Want {
    Ref,
    Detect,
}

pub struct MatWin {
    pub open: bool,
    bed: (f64, f64),
    shot: Option<Img>,
    res: Option<Res>,
    corners: Vec<P>,
    drag: i32,
    sens: f64,
    min_hole: f64,
    use_holes: bool,
    msg: Option<String>,
    /// wartet auf ein neues Kamerabild (Zähler des Feeds beim Klick)
    want: Option<(Want, u64)>,
    tex: Option<TextureHandle>,
    ask_replace: bool,
    reference: Option<RefStore>,
}

impl Default for MatWin {
    fn default() -> Self {
        MatWin {
            open: false,
            bed: (300.0, 300.0),
            shot: None,
            res: None,
            corners: vec![],
            drag: -1,
            sens: 0.0,
            min_hole: 30.0,
            use_holes: true,
            msg: None,
            want: None,
            tex: None,
            ask_replace: false,
            reference: None,
        }
    }
}

// ------------------------------------------------------------------ Rechnung (wie matw.rs)

/// Größe des Erkennungsbilds (lange Seite 600, kurze mindestens 32)
pub fn size(bw: f64, bh: f64) -> (f64, f64) {
    if bw >= bh {
        (LONG, 32f64.max(js_round(LONG * bh / bw)))
    } else {
        (32f64.max(js_round(LONG * bw / bh)), LONG)
    }
}
/// Punkt im Viereck (inQuad in materialDetect.ts)
pub fn in_quad(x: f64, y: f64, q: &[P]) -> bool {
    let mut inside = false;
    let n = q.len();
    if n == 0 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        if ((q[i][1] > y) != (q[j][1] > y)) && x < ((q[j][0] - q[i][0]) * (y - q[i][1])) / (q[j][1] - q[i][1]) + q[i][0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}
/// Lauflängen (abwechselnd 0 und 1, beginnt mit 0) wieder zur Maske; None = passt nicht
fn runs_to_mask(v: &Value, n: usize) -> Option<Vec<u8>> {
    let mut m = vec![0u8; n];
    let (mut at, mut on) = (0usize, false);
    for r in v.as_array()? {
        let r = r.as_u64()? as usize;
        if at + r > n {
            return None;
        }
        if on {
            m[at..at + r].fill(1);
        }
        at += r;
        on = !on;
    }
    (at == n).then_some(m)
}
/// Antwort von materialdetect.rs als Ergebnis und Ecken
pub fn from_summary(x: &Value) -> Option<(Res, Vec<P>)> {
    let w = x.get("w")?.as_u64()? as usize;
    let h = x.get("h")?.as_u64()? as usize;
    let plate = runs_to_mask(x.get("plate")?, w * h)?;
    let holes = runs_to_mask(x.get("holes")?, w * h)?;
    let num = |k: &str| x.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    let (coverage, hole_count, _) = (num("coverage")?, num("holeCount")?, num("threshold")?);
    let corners = x
        .get("corners")?
        .as_array()?
        .iter()
        .map(|p| [p.get("x").and_then(Value::as_f64).unwrap_or(f64::NAN), p.get("y").and_then(Value::as_f64).unwrap_or(f64::NAN)])
        .collect();
    let used_ref = x.get("usedRef").and_then(Value::as_bool).unwrap_or(false);
    Some((Res { w, h, plate, holes, coverage, hole_count, used_ref }, corners))
}
/// Schräglage als kleiner Winkel (−45…45°)
pub fn small_angle(a: P, b: P) -> f64 {
    let raw = (b[1] - a[1]).atan2(b[0] - a[0]) * 180.0 / PI;
    ((raw % 90.0) + 135.0) % 90.0 - 45.0
}
/// Erkennen (detect in matw.rs): Bild, ggf. Leerbild, Einstellungen
pub fn detect(img: &Img, reference: Option<&Img>, bed: (f64, f64), sens: f64, min_hole: f64) -> Option<(Res, Vec<P>)> {
    let (w, h) = (img.w, img.h);
    if w * h == 0 || reference.is_some_and(|r| r.w != w || r.h != h) {
        return None;
    }
    let mm_per_px = bed.0 / size(bed.0, bed.1).0;
    let min_hole = if min_hole.is_nan() || min_hole == 0.0 { 0.0 } else { min_hole }.max(0.0);
    let job: md::Job = serde_json::from_value(json!({
        "w": w, "h": h, "hasRef": reference.is_some(), "mmPerPx": mm_per_px, "sensitivity": sens, "minHoleMm2": min_hole,
    }))
    .ok()?;
    from_summary(&md::detect(&img.data, reference.map(|r| &r.data[..]), &job))
}
/// Text unter dem Bild (info in matw.rs); zweiter Wert: „Übernehmen“ gesperrt
pub fn info_text(tx: &crate::texts::Texts, r: &Res, corners: &[P], holes_on: bool) -> (String, bool) {
    let ok = corners.len() == 4;
    let side = |a: P, c: P| (a[0] - c[0]).hypot(a[1] - c[1]);
    let (w, h, ang) = if ok { (side(corners[0], corners[1]), side(corners[1], corners[2]), small_angle(corners[0], corners[1])) } else { (0.0, 0.0, small_angle([0.0, 0.0], [0.0, 0.0])) };
    let text = if r.coverage < 0.02 {
        tx.t("mat.nothing")
    } else {
        let n = if holes_on { r.hole_count } else { 0.0 };
        let mut s = tx.tv("mat.result", &[("w", to_fixed(w, 0)), ("h", to_fixed(h, 0)), ("a", to_fixed(ang, 1)), ("n", js_num(n))]);
        if !r.used_ref {
            s = format!("{s} {}", tx.t("mat.noRefWarn"));
        }
        s
    };
    (text, r.coverage < 0.02 || !ok)
}
/// Platte aus dem Kamerabild (applyPlateFromCamera in stock.ts): ganze Bettgröße ab 0/0, Dicke bleibt; gleiche Größe →
/// alter Stand wird „Rückgängig“-Stufe
pub fn plate_from_camera(old: &Plate, w: f64, h: f64, is_used: impl Fn(f64, f64) -> bool, label: &str, date: &str) -> Option<Plate> {
    let mut s = Plate::blank(w, h)?;
    s.thick = old.thick;
    if old.w == w && old.h == h && old.cell == s.cell && (old.x == 0.0 || old.x.is_nan()) && (old.y == 0.0 || old.y.is_nan()) {
        let mut undos = old.undos.clone();
        if let Some(u) = &old.undo {
            undos.push(u.clone());
        }
        let k = undos.len().saturating_sub(stockplate::UNDO_STEPS);
        s.undos = undos[k..].to_vec();
        s.undo = Some(crate::stockgrid::encode(&old.used));
        s.jobs = old.jobs.clone();
    }
    for r in 0..s.rows {
        for c in 0..s.cols {
            if is_used((c as f64 + 0.5) * s.cell, (r as f64 + 0.5) * s.cell) {
                s.used[r * s.cols + c] = 1;
            }
        }
    }
    let percent = s.percent();
    s.jobs.push(json!({ "date": date, "label": label, "percent": percent }));
    let k = s.jobs.len().saturating_sub(50);
    s.jobs = s.jobs[k..].to_vec();
    Some(s)
}

/// Kamerabild entzerrt als Bett von oben (snapshot in matw.rs)
fn bed_image(f: &Frame, cam: &Value, bed: (f64, f64)) -> Result<Img, &'static str> {
    let mut o = camcore::overlay_warp(cam, bed, f.w, f.h)?;
    let (sw, sh) = size(bed.0, bed.1);
    o.out_w = sw as usize;
    o.out_h = sh as usize;
    Ok(Img { w: o.out_w, h: o.out_h, data: camcore::warp_image(f, &o) })
}

/// eigener Programmtext mit <b>: ohne Auszeichnungen
fn plain(s: &str) -> String {
    s.replace("<b>", "").replace("</b>", "").replace("<br>", "\n")
}

impl App {
    pub(crate) fn mat_open(&mut self) {
        let m = &mut self.probe.matw;
        m.bed = (self.project.bed[0], self.project.bed[1]);
        m.open = true;
        if m.reference.is_none() {
            m.reference = crate::settings::Settings::load().json(crate::remember::KEY_REF).and_then(|v| crate::remember::ref_read(&v)).map(|(img, bed, calib_date, when)| RefStore { img, bed, calib_date, when });
        }
        m.shot = None;
        m.res = None;
        m.corners.clear();
        m.tex = None;
        m.msg = None;
        m.want = None;
        m.ask_replace = false;
    }
    fn mat_calib(&self) -> bool {
        self.probe.cam.get("calib").is_some_and(|c| crate::camcalc::truthy(Some(c)))
    }
    /// gilt das Leerbild noch? (dieselbe Bettgröße und Ausrichtung)
    fn mat_ref_valid(&self) -> bool {
        let m = &self.probe.matw;
        self.mat_calib() && m.reference.as_ref().is_some_and(|r| r.bed == m.bed && Some(&r.calib_date) == self.probe.cam["calib"].get("date"))
    }
    /// neues Bild der Kamera anfordern; die Arbeit folgt in mat_poll, wenn es da ist
    fn mat_ask(&mut self, w: Want) {
        if !self.mat_calib() {
            self.log(self.tx.t("mat.noCalib"));
            return;
        }
        let gen = self.probe.camv.feed.gen;
        self.cam_keep_feed(false);
        let url = crate::camcalc::norm_url(self.probe.cam.get("url").and_then(Value::as_str).unwrap_or(""));
        self.probe.camv.feed.request(&url);
        self.probe.matw.want = Some((w, gen));
    }
    fn mat_no_cam(&mut self, key: &str) {
        let t = self.tx.t(key);
        self.log(t.clone());
        self.probe.matw.msg = Some(t);
        self.probe.matw.want = None;
    }

    /// Bild abholen, sobald es da ist
    pub(crate) fn mat_poll(&mut self, ctx: &egui::Context) {
        if !self.probe.matw.open {
            return;
        }
        self.cam_keep_feed(false);
        let Some((w, gen)) = self.probe.matw.want else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
        let feed = &self.probe.camv.feed;
        if feed.gen <= gen {
            if !feed.busy() && (feed.err.is_some() || self.cam_source_missing()) {
                self.mat_no_cam("mat.noCam");
            }
            return;
        }
        let Some(f) = feed.frame.clone() else { return };
        let bed = self.probe.matw.bed;
        let img = match bed_image(&f, &self.probe.cam, bed) {
            Ok(i) => i,
            Err(k) => return self.mat_no_cam(if k == "cam.needAlign" { "mat.noCalib" } else { k }),
        };
        self.probe.matw.want = None;
        self.probe.matw.tex = None;
        match w {
            Want::Ref => {
                let (_, created) = crate::libtab::today();
                let calib_date = self.probe.cam["calib"].get("date").cloned().unwrap_or(Value::Null);
                if let Some(t) = crate::remember::ref_text(&img, bed, &calib_date, &created) {
                    crate::rpanel::store_keys(self, &[(crate::remember::KEY_REF, t)]);
                }
                let m = &mut self.probe.matw;
                m.reference = Some(RefStore { img: Img { w: img.w, h: img.h, data: img.data.clone() }, bed, calib_date, when: created });
                m.shot = Some(img);
                m.res = None;
                m.corners.clear();
                self.log(self.tx.t("mat.refSaved"));
            }
            Want::Detect => self.mat_detect_on(img),
        }
    }
    /// keine Quelle gewählt (weder USB noch IP)
    fn cam_source_missing(&self) -> bool {
        let src = self.probe.cam.get("source").and_then(Value::as_str).unwrap_or("");
        let url = self.probe.cam.get("url").and_then(Value::as_str).unwrap_or("");
        !(src == "device" && self.probe.cam.get("natUsb").and_then(Value::as_str).is_some_and(|s| !s.is_empty()) || src == "ip" && !url.trim().is_empty())
    }
    fn mat_detect_on(&mut self, img: Img) {
        let valid = self.mat_ref_valid();
        let m = &mut self.probe.matw;
        let reference = if valid { m.reference.as_ref().map(|r| &r.img) } else { None };
        match detect(&img, reference, m.bed, m.sens, m.min_hole) {
            Some((r, c)) => {
                m.corners = if c.len() == 4 { c } else { vec![] };
                m.res = Some(r);
            }
            None => {
                m.res = None;
                m.corners.clear();
            }
        }
        m.shot = Some(img);
        m.tex = None;
    }
    /// gleiche Aufnahme mit neuen Einstellungen noch einmal erkennen (Regler/Feld geändert)
    fn mat_redetect(&mut self) {
        if let Some(img) = self.probe.matw.shot.take() {
            self.mat_detect_on(img);
        }
    }

    fn mat_apply(&mut self, confirmed: bool) {
        let mode = self.project.machine_mode(self.project.active).to_string();
        let (bed_i, bed_mm) = (self.project.active, self.project.bed);
        let st = crate::settings::Settings::load();
        let Some(old) = Plate::load(&st, &mode, bed_i, bed_mm) else { return };
        if old.has_used() && !confirmed {
            self.probe.matw.ask_replace = true;
            return;
        }
        let m = &self.probe.matw;
        let (Some(r), 4) = (&m.res, m.corners.len()) else { return };
        let (bw, bh) = m.bed;
        let (rw, rh, holes_on) = (r.w, r.h, m.use_holes);
        let k = rw as f64 / bw;
        let corners = m.corners.clone();
        let holes = &r.holes;
        let is_used = |x: f64, y: f64| {
            if !in_quad(x, y, &corners) {
                return true;
            }
            if !holes_on {
                return false;
            }
            let c = (x * k).floor();
            let row = rh as f64 - 1.0 - (y * k).floor();
            c >= 0.0 && row >= 0.0 && c < rw as f64 && row < rh as f64 && holes[row as usize * rw + c as usize] != 0
        };
        let (_, date) = crate::libtab::today();
        let Some(p) = plate_from_camera(&old, bw, bh, is_used, &self.tx.t("mat.label"), &date) else { return };
        let percent = p.percent();
        crate::rpanel::store_keys(self, &[(&stockplate::key(&mode, bed_i), p.to_text())]);
        self.log(self.tx.tv("mat.applied", &[("p", to_fixed(percent, 1))]));
        self.probe.matw.open = false;
    }

    /// Fenster
    pub(crate) fn mat_window(&mut self, ctx: &egui::Context) {
        if !self.probe.matw.open {
            return;
        }
        let calib = self.mat_calib();
        let valid = self.mat_ref_valid();
        let tx = &self.tx;
        let m = &mut self.probe.matw;
        let mut open = true;
        let (mut act_ref, mut act_detect, mut redo, mut apply, mut cancel) = (false, false, false, false, false);
        let busy = m.want.is_some();
        crate::theme::window(format!("🧱 {}", tx.t("mat.title"))).id(egui::Id::unique("nat-mat")).open(&mut open).collapsible(false).resizable(false).default_width(600.0).show(ctx, |ui| {
            ui.set_max_width(600.0);
            ui.add(egui::Label::new(RichText::new(format!("⚠️ {}", plain(&tx.t("mat.beta")))).color(WARNING)).wrap());
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                crate::emotext::label(ui, &format!("1. {}", tx.t("mat.s1")), theme::font(12.0, theme::W::Regular), theme::TEXT);
                if calib {
                    ui.label(RichText::new("✔").color(SUCCESS));
                } else {
                    ui.label(RichText::new(format!("✖ {}", tx.t("mat.noCalib"))).color(WARNING));
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("2. {}", tx.t("mat.s2")));
                act_ref = crate::pagelook::button(ui, &format!("📷 {}", tx.t("mat.refBtn")), false, false, !busy).clicked();
                if valid {
                    let when = m.reference.as_ref().map(|r| r.when.get(..16).unwrap_or("").replace('T', " ")).unwrap_or_default();
                    ui.label(RichText::new(format!("✔ {when} UTC")).color(SUCCESS));
                } else if m.reference.is_some() {
                    ui.label(RichText::new(tx.t("mat.refOld")).color(MUTED));
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("3. {}", tx.t("mat.s3")));
                act_detect = crate::pagelook::button(ui, &format!("🔍 {}", tx.t("mat.detectBtn")), false, false, !busy).clicked();
                if busy {
                    ui.spinner();
                }
            });
            ui.label(format!("4. {}", tx.t("mat.s4")));
            ui.label(format!("5. {}", tx.t("mat.s5")));
            // Vorschau im Seitenverhältnis des Betts
            let (bw, bh) = m.bed;
            let ph = js_round(560.0 * bh / bw).clamp(60.0, 700.0) as f32;
            let small = (theme::tall(ctx, 700.0, 240.0) / ph).min(1.0);
            let (pw, ph) = (560.0 * small, ph * small);
            let (rect, resp) = ui.allocate_exact_size(vec2(pw, ph), Sense::click_and_drag());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 4, Color32::from_gray(20));
            match &m.shot {
                None => {
                    let g = p.layout(tx.t("mat.empty"), egui::FontId::proportional(12.0), MUTED, (pw - 12.0).max(40.0));
                    p.galley(rect.center() - g.size() / 2.0, g, MUTED);
                }
                Some(img) => {
                    if m.tex.is_none() {
                        let mut px = img.data.clone();
                        // grün = Material, rot = Löcher (halb durchsichtig) – über das Bild gemischt
                        if let Some(r) = m.res.as_ref().filter(|r| r.w == img.w && r.h == img.h) {
                            for i in 0..r.w * r.h {
                                let c: Option<[f32; 4]> = if r.holes[i] != 0 && m.use_holes {
                                    Some([255.0, 70.0, 60.0, 110.0])
                                } else if r.plate[i] != 0 {
                                    Some([60.0, 220.0, 120.0, 70.0])
                                } else {
                                    None
                                };
                                if let Some(c) = c {
                                    let a = c[3] / 255.0;
                                    for k in 0..3 {
                                        let v = px[i * 4 + k] as f32;
                                        px[i * 4 + k] = (v * (1.0 - a) + c[k] * a).round() as u8;
                                    }
                                    px[i * 4 + 3] = 255;
                                }
                            }
                        }
                        let ci = egui::ColorImage::from_rgba_unmultiplied([img.w, img.h], &px);
                        m.tex = Some(ui.ctx().load_texture("nat-mat", ci, TextureOptions::LINEAR));
                    }
                    if let Some(t) = &m.tex {
                        p.image(t.id(), rect, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                }
            }
            let to_px = |c: &P| pos2(rect.min.x + (c[0] / bw) as f32 * pw, rect.min.y + (1.0 - c[1] / bh) as f32 * ph);
            if m.corners.len() == 4 {
                let pts: Vec<egui::Pos2> = m.corners.iter().map(to_px).collect();
                let yellow = Color32::from_rgb(0xff, 0xd2, 0x3f);
                p.add(egui::Shape::closed_line(pts.clone(), Stroke::new(2.0, yellow)));
                for q in pts {
                    p.circle_filled(q, 6.0, yellow);
                }
            }
            // Ecken ziehen
            if let Some(at) = resp.interact_pointer_pos() {
                if resp.drag_started() || resp.is_pointer_button_down_on() && m.drag < 0 {
                    m.drag = m.corners.iter().position(|c| to_px(c).distance(at) < 12.0).map_or(-1, |i| i as i32);
                }
                if m.drag >= 0 && resp.dragged() {
                    let x = (at.x - rect.min.x).clamp(0.0, pw) as f64;
                    let y = (at.y - rect.min.y).clamp(0.0, ph) as f64;
                    m.corners[m.drag as usize] = [x / pw as f64 * bw, (1.0 - y / ph as f64) * bh];
                }
            }
            if resp.drag_stopped() || !resp.is_pointer_button_down_on() && !resp.dragged() {
                m.drag = -1;
            }
            if resp.hovered() && m.corners.iter().any(|c| resp.hover_pos().is_some_and(|h| to_px(c).distance(h) < 12.0)) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(tx.t("mat.sens"));
                let r = ui.add(egui::Slider::new(&mut m.sens, -50.0..=50.0).step_by(5.0));
                redo |= r.drag_stopped() || r.changed() && !r.dragged();
                ui.label(tx.t("mat.minHole"));
                let r = ui.add(egui::DragValue::new(&mut m.min_hole).range(0.0..=1e7).speed(10.0));
                redo |= r.lost_focus() || r.drag_stopped();
                if crate::controls::check(ui, &mut m.use_holes, tx.t("mat.useHoles")).changed() {
                    m.tex = None;
                }
            });
            let (info, off) = match &m.res {
                Some(r) => info_text(tx, r, &m.corners, m.use_holes),
                None => (m.msg.clone().unwrap_or_default(), true),
            };
            if !info.is_empty() {
                ui.add(egui::Label::new(RichText::new(info).color(MUTED)).wrap());
            }
            egui::CollapsingHeader::new(tx.t("mat.tipsTitle")).id_salt("mat-tips").show(ui, |ui| {
                for i in 1..=5 {
                    ui.add(egui::Label::new(format!("• {}", tx.t(&format!("mat.tip{i}")))).wrap());
                }
            });
            (cancel, apply) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✔ {}", tx.t("mat.apply")), !off, |_| {});
        });
        if self.probe.matw.ask_replace {
            let mut answer = None;
            crate::theme::modal("nat-mat-replace").show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.add(egui::Label::new(self.tx.t("mat.confirmReplace")).wrap());
                let (c, k) = crate::pagelook::footer(ui, &self.tx.t("dlg.cancel"), &format!("✔ {}", self.tx.t("mat.apply")), true, |_| {});
                if c {
                    answer = Some(false);
                }
                if k {
                    answer = Some(true);
                }
            });
            if let Some(a) = answer {
                self.probe.matw.ask_replace = false;
                if a {
                    self.mat_apply(true);
                }
            }
        }
        if act_ref {
            self.mat_ask(Want::Ref);
        }
        if act_detect {
            self.mat_ask(Want::Detect);
        }
        if redo && self.probe.matw.shot.is_some() && !busy {
            self.mat_redetect();
        }
        if apply {
            self.mat_apply(false);
        }
        if !open || cancel {
            self.probe.matw.open = false;
            self.probe.matw.want = None;
        }
        let _ = Arc::<Frame>::strong_count;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_quads_and_angles_like_the_app() {
        assert_eq!(size(400.0, 300.0), (600.0, 450.0));
        assert_eq!(size(300.0, 800.0), (225.0, 600.0));
        assert_eq!(size(2000.0, 50.0), (600.0, 32.0));
        let q = [[10.0, 10.0], [90.0, 10.0], [90.0, 60.0], [10.0, 60.0]];
        assert!(in_quad(50.0, 30.0, &q));
        assert!(!in_quad(5.0, 30.0, &q));
        assert!(!in_quad(50.0, 30.0, &[]));
        assert!((small_angle([0.0, 0.0], [10.0, 1.0]) - 5.7106).abs() < 1e-3);
        assert!((small_angle([0.0, 0.0], [-1.0, 10.0]) - 5.7106).abs() < 1e-3);
        assert_eq!(runs_to_mask(&json!([2, 3, 1]), 6), Some(vec![0, 0, 1, 1, 1, 0]));
        assert_eq!(runs_to_mask(&json!([2, 3]), 6), None);
    }

    #[test]
    fn detects_a_bright_sheet_on_a_dark_bed() {
        // Bett 200 × 100 mm → 600 × 300; helle Platte 60…140 × 20…80 mm auf dunklem Grund, mit Leerbild
        let bed = (200.0, 100.0);
        let (w, h) = (600usize, 300usize);
        let k = 3.0;
        let mut cur = vec![30u8; w * h * 4];
        let empty = Img { w, h, data: cur.clone() };
        for row in 0..h {
            for col in 0..w {
                let (x, y) = (col as f64 / k, (h - 1 - row) as f64 / k);
                if (60.0..140.0).contains(&x) && (20.0..80.0).contains(&y) {
                    cur[(row * w + col) * 4..(row * w + col) * 4 + 3].fill(220);
                }
                cur[(row * w + col) * 4 + 3] = 255;
            }
        }
        let img = Img { w, h, data: cur };
        let (r, c) = detect(&img, Some(&empty), bed, 0.0, 30.0).expect("result");
        assert!(r.used_ref);
        assert!(r.coverage > 0.2 && r.coverage < 0.3, "{}", r.coverage);
        assert_eq!(c.len(), 4);
        let tx = crate::texts::Texts::new("en");
        let (text, off) = info_text(&tx, &r, &c, true);
        assert!(!off, "{text}");
        assert!(text.contains("80 × 60") || text.contains("60 × 80"), "{text}");
        // falsche Größe des Leerbilds: nichts
        assert!(detect(&img, Some(&Img { w: 10, h: 10, data: vec![0; 400] }), bed, 0.0, 30.0).is_none());
    }

    #[test]
    fn plate_from_camera_marks_outside_and_keeps_undo() {
        let old = Plate::blank(100.0, 50.0).unwrap();
        let q = [[20.0, 10.0], [80.0, 10.0], [80.0, 40.0], [20.0, 40.0]];
        let p = plate_from_camera(&old, 100.0, 50.0, |x, y| !in_quad(x, y, &q), "Camera", "2026-12-15T10:00:00.000Z").unwrap();
        assert!(p.has_used());
        let pc = p.percent();
        assert!((pc - 64.0).abs() < 3.0, "{pc}");
        assert_eq!(p.jobs.len(), 1);
        assert_eq!(p.jobs[0]["label"], "Camera");
        assert!(p.undo.is_some());
        // andere Größe: kein Rückgängig
        let p2 = plate_from_camera(&old, 120.0, 50.0, |_, _| false, "Camera", "x").unwrap();
        assert!(p2.undo.is_none() && !p2.has_used());
        let p3 = plate_from_camera(&p, 100.0, 50.0, |_, _| false, "Camera", "y").unwrap();
        assert_eq!(p3.jobs.len(), 2);
        assert_eq!(p3.undo.as_deref(), Some(crate::stockgrid::encode(&p.used).as_str()));
        assert_eq!(plain("<b>Beta</b> x<br>y"), "Beta x\ny");
    }

    #[test]
    fn texts_exist_in_every_language() {
        let mut keys: Vec<String> = ["mat.btn", "mat.btnTip", "mat.title", "mat.beta", "mat.s1", "mat.s2", "mat.s3", "mat.s4", "mat.s5", "mat.refBtn", "mat.detectBtn",
            "mat.empty", "mat.sens", "mat.minHole", "mat.useHoles", "mat.tipsTitle", "mat.apply", "mat.noCalib", "mat.refOld", "mat.nothing", "mat.result",
            "mat.noRefWarn", "mat.noCam", "mat.refSaved", "mat.confirmReplace", "mat.label", "mat.applied", "cam.rec", "cam.recStop", "cam.recTip",
            "cam.recStarted", "cam.recFailed", "cam.video", "cam.saved", "sync.btn", "sync.btnTip", "sync.title", "sync.intro", "sync.folder", "sync.noFolder",
            "sync.choose", "sync.chooseTitle", "sync.device", "sync.devicePh", "sync.auto", "sync.now", "sync.last", "sync.never", "sync.busy",
            "sync.lastError", "sync.note", "sync.needFolder", "sync.n.added", "sync.n.updated", "sync.n.removed", "sync.n.copies", "sync.from",
            "sync.log.changes", "sync.log.upToDate", "sync.log.backup", "sync.log.backupFail", "sync.log.broken", "sync.log.fail", "sync.err.busy",
            "sync.err.folder-missing", "lib.io.part.tools", "lib.io.part.laser", "lib.io.part.plasma"]
        .iter()
        .map(|s| s.to_string())
        .collect();
        keys.extend((1..=5).map(|i| format!("mat.tip{i}")));
        for (lang, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(lang);
            for k in &keys {
                assert!(tx.has_key(k), "{lang}: {k}");
            }
        }
    }
}
