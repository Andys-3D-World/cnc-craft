//! BILD-HELFER im Probestück (Leiste „Bild“): Bildmaske, Bild teilen, In Bild umwandeln – wie image_mask/image_split in
//! src-ui/edcmd.rs und open_to_image_dialog/paint_vectors in src-ui/edtools.rs der App.
//! Lage im Bild (u, v), Schnitte und Stücke rechnet core/src/imgextra.rs (img_geo „uv“, „cuts“, „piece“), die Bildgröße
//! fürs Umwandeln core/src/inputs.rs (raster_plan) – beides unverändert eingebunden. Bildpunkte malt hier resvg/tiny-skia
//! statt der Leinwand des Browsers: die Bilder selbst sind deshalb nicht Punkt für Punkt gleich (LOOSE: `src`), alles
//! andere (Ecken, Maske, Größe, Felder) schon (Zwilling `tests/fixtures/a9-twins.json`).
use crate::picture::{self, Rgba};
use crate::shapes::{self, Path};
use crate::texts::Texts;
use crate::theme::MUTED;
use crate::App;
use base64::Engine;
use eframe::egui::{self, RichText};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

/// Befehle dieser Datei
pub const WORKS: [&str; 3] = ["imageMask", "imageSplit", "toImage"];
pub const TOIMAGE_KEY: &str = "cnc_craft_to_image";
/// längste Bildseite beim Umwandeln (MAX_IMAGE_PX in toImage.ts)
pub const MAX_IMAGE_PX: f64 = 8000.0;

fn geo(a: Value) -> Option<Value> {
    crate::imgextra::geo(&a).ok()
}
fn paths(s: &Value) -> Vec<Path> {
    shapes::shape_to_paths(s)
}
fn is_image(s: &Value) -> bool {
    s.get("type").and_then(Value::as_str) == Some("image")
}

/// Welt-Punkte → Bild-Anteile (toImageUVs)
pub fn uvs(img: &Value, q: &[shapes::Pt]) -> Option<Vec<Value>> {
    let q: Vec<Value> = q.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect();
    geo(json!({ "op": "uv", "points": img.get("points")?, "q": q }))?.as_array().cloned()
}

/// Ergebnis der Bildmaske
#[derive(Debug, PartialEq)]
pub enum Mask {
    /// Text-Schlüssel ohne Änderung
    Note(&'static str),
    /// Maske entfernt (Index des Bilds)
    Removed(usize),
    /// Maske gesetzt: Bild, Anzahl Ringe
    Set(usize, usize),
}

/// image_mask: ein Bild + geschlossene Konturen → das Bild wird nur innen graviert; nur das Bild → Maske weg
pub fn mask(list: &mut [Value], sel: &BTreeSet<usize>) -> Mask {
    let imgs: Vec<usize> = sel.iter().copied().filter(|&i| list.get(i).is_some_and(is_image)).collect();
    if imgs.len() != 1 {
        return Mask::Note("mask.selectOne");
    }
    let im = imgs[0];
    let rings: Vec<Vec<shapes::Pt>> = sel
        .iter()
        .filter(|&&i| i != im)
        .filter_map(|&i| list.get(i))
        .flat_map(|s| paths(s).into_iter().filter(|p| p.closed && p.pts.len() >= 3).map(|p| p.pts))
        .collect();
    if rings.is_empty() {
        return match list[im].get_mut("img").and_then(Value::as_object_mut) {
            Some(img) if img.get("mask").is_some_and(truthy) => {
                img.shift_remove("mask");
                Mask::Removed(im)
            }
            _ => Mask::Note("mask.needContour"),
        };
    }
    let Some(m) = rings.iter().map(|r| uvs(&list[im], r).map(Value::Array)).collect::<Option<Vec<_>>>() else { return Mask::Note("rust.missing") };
    let mut img = list[im].get("img").and_then(Value::as_object).cloned().unwrap_or_default();
    img.insert("mask".into(), Value::Array(m));
    list[im]["img"] = Value::Object(img);
    Mask::Set(im, rings.len())
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// Schnitte fürs Teilen: fast senkrechte Linien teilen links/rechts (u), fast waagerechte oben/unten (v).
/// Ergebnis: Bild-Index, Linien-Indizes, Schnitte u, Schnitte v – oder ein Text-Schlüssel
pub fn split_cuts(list: &[Value], sel: &BTreeSet<usize>) -> Result<(usize, Vec<usize>, Vec<f64>, Vec<f64>), &'static str> {
    let imgs: Vec<usize> = sel.iter().copied().filter(|&i| list.get(i).is_some_and(is_image)).collect();
    if imgs.len() != 1 {
        return Err("isplit.select");
    }
    let im = imgs[0];
    let lines: Vec<usize> = sel.iter().copied().filter(|&i| i != im && list.get(i).is_some_and(|s| paths(s).iter().any(|p| !p.closed && p.pts.len() >= 2))).collect();
    if lines.is_empty() {
        return Err("isplit.needLine");
    }
    let (mut cu, mut cv) = (vec![], vec![]);
    for &l in &lines {
        let p = paths(&list[l]).into_iter().find(|q| !q.closed).map(|q| q.pts).unwrap_or_default();
        let (Some(a), Some(b)) = (p.first(), p.last()) else { continue };
        let r = uvs(&list[im], &[*a, *b]).ok_or("rust.missing")?;
        let g = |v: &Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
        let (a, b) = (&r[0], &r[1]);
        if (g(b, "u") - g(a, "u")).abs() < (g(b, "v") - g(a, "v")).abs() {
            cu.push((g(a, "u") + g(b, "u")) / 2.0);
        } else {
            cv.push((g(a, "v") + g(b, "v")) / 2.0);
        }
    }
    Ok((im, lines, cu, cv))
}

/// Ein Stück (cutOut): Felder wie in der App, Bild-Ausschnitt `src` aus `pix`; ohne `pix` bleibt `src` leer
pub fn piece(s: &Value, (w, h): (u32, u32), u: (f64, f64), v: (f64, f64), pix: Option<&Rgba>, id: String) -> Option<Value> {
    let img = s.get("img")?.as_object()?;
    let mut a = json!({ "op": "piece", "points": s.get("points")?, "u0": u.0, "u1": u.1, "v0": v.0, "v1": v.1, "W": w, "H": h });
    if let Some(m) = img.get("mask").filter(|m| truthy(m)) {
        a["mask"] = m.clone();
    }
    let r = geo(a)?;
    let n = |k: &str| r[k].as_f64().unwrap_or(0.0);
    let (sx, sy, pw, ph) = (n("sx"), n("sy"), n("pw"), n("ph"));
    let src = pix.map(|p| picture::data_url(&crop(p, sx, sy, pw as u32, ph as u32))).unwrap_or_default();
    let mut piece = s.clone();
    piece["id"] = json!(id);
    piece["points"] = r["points"].clone();
    let mut ni: Map<String, Value> = img.clone();
    ni.insert("src".into(), json!(src));
    ni.insert("pw".into(), picture::jn(pw));
    ni.insert("ph".into(), picture::jn(ph));
    if let Some(m) = r.get("mask") {
        ni.insert("mask".into(), m.clone());
    }
    piece["img"] = Value::Object(ni);
    if let Some(o) = piece.as_object_mut() {
        o.shift_remove("groupId");
        o.shift_remove("gen");
    }
    shapes::update_polyline_bounds(&mut piece);
    Some(piece)
}

/// drawImage(im, sx, sy, pw, ph, 0, 0, pw, ph) auf Weiß
fn crop(p: &Rgba, sx: f64, sy: f64, pw: u32, ph: u32) -> Rgba {
    let mut px = vec![255u8; (pw * ph * 4) as usize];
    for y in 0..ph {
        let yy = sy as i64 + y as i64;
        if yy < 0 || yy >= p.h as i64 {
            continue;
        }
        for x in 0..pw {
            let xx = sx as i64 + x as i64;
            if xx < 0 || xx >= p.w as i64 {
                continue;
            }
            let (s, d) = (((yy as u32 * p.w + xx as u32) * 4) as usize, ((y * pw + x) * 4) as usize);
            px[d..d + 4].copy_from_slice(&p.px[s..s + 4]);
        }
    }
    picture::over_white(&Rgba { w: pw, h: ph, px })
}

/// Bild einer Daten-URL (PNG oder JPEG)
pub fn decode_src(src: &str) -> Option<Rgba> {
    let (_, data) = src.split_once(";base64,")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).ok()?;
    picture::decode(&bytes).ok()
}

/// splitImage: alle Stücke; `pix` = Bildpunkte des Quellbilds
pub fn split(s: &Value, cu: Vec<f64>, cv: Vec<f64>, pix: &Rgba, mut ids: impl FnMut() -> String) -> Option<Vec<Value>> {
    let c = geo(json!({ "op": "cuts", "u": cu, "v": cv }))?;
    let list = |k: &str| -> Vec<f64> { c[k].as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default() };
    let (us, vs) = (list("us"), list("vs"));
    let mut out = vec![];
    for i in 0..us.len().saturating_sub(1) {
        for j in 0..vs.len().saturating_sub(1) {
            out.push(piece(s, (pix.w, pix.h), (us[i], us[i + 1]), (vs[j], vs[j + 1]), Some(pix), ids())?);
        }
    }
    Some(out)
}

// ---------------------------------------------------------------------- In Bild umwandeln

/// gespeicherte Werte (dpi, Strich, füllen, behalten)
#[derive(Clone, Debug, PartialEq)]
pub struct ToImg {
    pub dpi: f64,
    pub stroke: f64,
    pub fill: bool,
    pub keep: bool,
}

impl ToImg {
    pub fn load(saved: Option<&Value>) -> ToImg {
        let s = saved.cloned().unwrap_or(Value::Null);
        let num = |k: &str, d: f64| match s.get(k) {
            None | Some(Value::Null) => d,
            Some(v) => crate::jobtext::js_number(Some(v)),
        };
        ToImg { dpi: num("dpi", 254.0), stroke: num("stroke", 0.2), fill: s.get("fill") != Some(&Value::Bool(false)), keep: s.get("keep").is_some_and(truthy) }
    }
    /// wie read() im Fenster: Untergrenzen
    pub fn clean(&self) -> ToImg {
        let f = |v: f64, lo: f64, d: f64| if v.is_finite() { v.max(lo) } else { d.max(lo) };
        ToImg { dpi: f(self.dpi, 10.0, 254.0), stroke: f(self.stroke, 0.01, 0.2), ..self.clone() }
    }
    pub fn json(&self) -> Value {
        json!({ "dpi": picture::jn(self.dpi), "fill": self.fill, "stroke": picture::jn(self.stroke), "keep": self.keep })
    }
}

/// rasterPlan(b, dpi): Größe, wirkliche DPI, Linienabstand, begrenzt; dazu der Maßstab für toPixel
pub struct Plan {
    pub pw: f64,
    pub ph: f64,
    pub dpi: f64,
    pub interval: f64,
    pub limited: bool,
    pub b: shapes::Bounds,
    sx: f64,
    sy: f64,
}

pub fn plan(b: &shapes::Bounds, dpi: f64, max_px: f64) -> Plan {
    let r = crate::inputs::raster_plan(b.min_x, b.min_y, b.max_x, b.max_y, dpi, max_px);
    let (sx, sy) = crate::inputs::raster_scale(b.min_x, b.min_y, b.max_x, b.max_y, dpi, max_px);
    let n = |k: &str| r[k].as_f64().unwrap_or(1.0);
    Plan { pw: n("pw"), ph: n("ph"), dpi: n("dpi"), interval: n("intervalMm"), limited: r["limited"] == json!(true), b: *b, sx, sy }
}

/// paint_vectors: geschlossene Konturen gefüllt (Gerade/Ungerade), offene als Strich (runde Enden), auf Weiß
pub fn paint(list: &[Value], p: &Plan, fill: bool, stroke_px: f64) -> Option<resvg::tiny_skia::Pixmap> {
    use resvg::tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};
    let mut pm = Pixmap::new(p.pw as u32, p.ph as u32)?;
    pm.fill(Color::WHITE);
    let mut black = Paint::default();
    black.set_color(Color::BLACK);
    black.anti_alias = true;
    let all: Vec<Path> = list.iter().flat_map(paths).filter(|q| q.pts.len() >= 2).collect();
    let to = |x: f64, y: f64| (((x - p.b.min_x) * p.sx) as f32, ((p.b.max_y - y) * p.sy) as f32);
    let build = |pick: &dyn Fn(&Path) -> bool| {
        let mut pb = PathBuilder::new();
        for q in all.iter().filter(|q| pick(q)) {
            for (i, k) in q.pts.iter().enumerate() {
                let (x, y) = to(k.x, k.y);
                if i == 0 {
                    pb.move_to(x, y);
                } else {
                    pb.line_to(x, y);
                }
            }
            if q.closed {
                pb.close();
            }
        }
        pb.finish()
    };
    if fill {
        if let Some(path) = build(&|q| q.closed) {
            pm.fill_path(&path, &black, FillRule::EvenOdd, Transform::identity(), None);
        }
    }
    if let Some(path) = build(&|q| !fill || !q.closed) {
        let st = Stroke { width: stroke_px as f32, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        pm.stroke_path(&path, &black, &st, Transform::identity(), None);
    }
    Some(pm)
}

/// Formen, die sich umwandeln lassen (kein Bild, mindestens ein Pfad mit 2 Punkten)
pub fn convertible(list: &[Value], sel: &BTreeSet<usize>) -> Vec<usize> {
    sel.iter().copied().filter(|&i| list.get(i).is_some_and(|s| !is_image(s) && paths(s).iter().any(|q| q.pts.len() >= 2))).collect()
}

/// Fenster „In Bild umwandeln“
pub struct ToImgWin {
    pick: Vec<usize>,
    b: shapes::Bounds,
    o: ToImg,
    dpi_t: String,
    stroke_t: String,
    tex: Option<(egui::TextureHandle, [f32; 2])>,
    dirty: bool,
}

#[derive(Default)]
pub struct ImgTools {
    pub to_img: Option<ToImgWin>,
}

impl App {
    pub(crate) fn img_tool(&mut self, name: &str) -> bool {
        match name {
            "imageMask" => self.image_mask(),
            "imageSplit" => self.image_split(),
            "toImage" => self.to_image_open(),
            _ => return false,
        }
        true
    }

    fn image_mask(&mut self) {
        let mut out = Mask::Note("mask.selectOne");
        self.ed.change(&mut self.project, |list, sel, _| {
            out = mask(list, sel);
            if let Mask::Set(i, _) = out {
                *sel = BTreeSet::from([i]);
            }
        });
        match out {
            Mask::Note(k) => self.log(self.tx.t(k)),
            Mask::Removed(_) => self.log(self.tx.t("mask.removed")),
            Mask::Set(_, n) => self.log(self.tx.tv("mask.done", &[("n", n.to_string())])),
        }
        self.refresh(false);
    }

    fn image_split(&mut self) {
        let list = self.project.shapes().to_vec();
        let (im, lines, cu, cv) = match split_cuts(&list, &self.ed.sel) {
            Ok(x) => x,
            Err(k) => return self.log(self.tx.t(k)),
        };
        let Some(pix) = list[im]["img"]["src"].as_str().and_then(decode_src) else {
            return self.log(format!("{} {}", self.tx.t("imp.error"), self.tx.t("nat.img.broken")));
        };
        let seed = &mut self.ed.seed;
        let Some(pieces) = split(&list[im], cu, cv, &pix, || crate::edit::new_id(seed)) else { return self.log(self.tx.t("rust.missing")) };
        if pieces.len() < 2 {
            return self.log(self.tx.t("isplit.outside"));
        }
        let n = pieces.len();
        let gone: BTreeSet<usize> = std::iter::once(im).chain(lines).collect();
        self.ed.change(&mut self.project, |shapes, sel, _| {
            let mut keep: Vec<Value> = shapes.iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, s)| s.clone()).collect();
            let start = keep.len();
            keep.extend(pieces);
            *shapes = keep;
            *sel = (start..shapes.len()).collect();
        });
        self.refresh(false);
        self.log(self.tx.tv("isplit.done", &[("n", n.to_string())]));
    }

    fn to_image_open(&mut self) {
        let list = self.project.shapes();
        let pick = convertible(list, &self.ed.sel);
        let shapes: Vec<Value> = pick.iter().map(|&i| list[i].clone()).collect();
        let Some(b) = (!pick.is_empty()).then(|| shapes::group_bounds(&shapes)).flatten() else { return self.log(self.tx.t("toimg.select")) };
        let st = crate::settings::Settings::load();
        let o = ToImg::load(st.json(TOIMAGE_KEY).as_ref());
        let (dpi_t, stroke_t) = (crate::jsmath::js_num(o.dpi), crate::jsmath::js_num(o.stroke));
        self.a9.img.to_img = Some(ToImgWin { pick, b, o, dpi_t, stroke_t, tex: None, dirty: true });
    }

    pub(crate) fn to_image_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.a9.img.to_img.take() else { return };
        // die Auswahl hat sich geändert (z. B. Rückgängig): Fenster zu
        let list = self.project.shapes();
        let w_pick = w.pick.clone();
        if w.pick.iter().any(|&i| i >= list.len()) {
            return;
        }
        let picked = || -> Vec<Value> { w_pick.iter().map(|&i| list[i].clone()).collect() };
        let (mut open, mut run) = (true, false);
        crate::theme::window(self.tx.t("toimg.title")).id(egui::Id::unique("nat-to-image")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            run = to_image_ui(ui, &self.tx, &mut w, &picked);
        });
        if run {
            let picked = picked();
            self.to_image_run(&w, picked);
            return;
        }
        if open {
            self.a9.img.to_img = Some(w);
        }
    }

    fn to_image_run(&mut self, w: &ToImgWin, picked: Vec<Value>) {
        let o = w.o.clean();
        let mut own = crate::natstore::Store::load();
        own.set(TOIMAGE_KEY, o.json().to_string());
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.errSave", &[("e", e)]));
        }
        let p = plan(&w.b, o.dpi, MAX_IMAGE_PX);
        let png = paint(&picked, &p, o.fill, (o.stroke * p.dpi / 25.4).max(1.0)).and_then(|pm| pm.encode_png().ok());
        let Some(png) = png else { return self.log(self.tx.t("toimg.failed")) };
        let m = crate::project::MM_TO_PX;
        let made = picture::load(&png, p.pw).and_then(|l| picture::create_shape("vectors.png", &l, (w.b.max_x - w.b.min_x) / m, w.b.min_x / m, w.b.min_y / m, &mut self.ed.seed));
        let (mut shape, source) = match made {
            Ok(x) => x,
            Err(_) => return self.log(self.tx.t("toimg.failed")),
        };
        shape["source"] = json!(self.tx.t("toimg.source"));
        let img = shape["img"].as_object_mut().map(std::mem::take).unwrap_or_default();
        shape["img"] = Value::Object(bw_img(img, p.interval));
        if let Some(l) = picture::fill_layer(&self.project) {
            shape["laserLayerId"] = l.into();
        }
        if let Some(s) = shape["img"]["src"].as_str() {
            // die Gravur rechnet mit den Bildpunkten vor dem Speichern – wie dort
            self.imgs.prime(s, source);
        }
        let gone: BTreeSet<usize> = if o.keep { BTreeSet::new() } else { w.pick.iter().copied().collect() };
        self.ed.change(&mut self.project, |shapes, sel, _| {
            let mut v: Vec<Value> = shapes.iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, s)| s.clone()).collect();
            v.push(shape);
            *shapes = v;
            *sel = BTreeSet::from([shapes.len() - 1]);
        });
        self.refresh(false);
        self.log(self.tx.tv("toimg.done", &[("w", crate::jsmath::js_num(p.pw)), ("h", crate::jsmath::js_num(p.ph))]));
    }
}

/// Vektorgrafik: harte Kanten (Voreinstellung „bw“), keine Anpassung, Linienabstand = ein Bildpunkt
pub fn bw_img(mut img: Map<String, Value>, interval: f64) -> Map<String, Value> {
    let (raster, _, _) = picture::preset_settings("bw");
    img.insert("preset".into(), json!("bw"));
    img.insert("raster".into(), raster);
    img.insert("adjust".into(), Value::Object(picture::no_adjust()));
    img.insert("interval".into(), json!(interval));
    img
}

fn to_image_ui(ui: &mut egui::Ui, tx: &Texts, w: &mut ToImgWin, picked: &dyn Fn() -> Vec<Value>) -> bool {
    let mut run = false;
    egui::Grid::new("toimg-form").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label(tx.t("toimg.dpi"));
        let r = ui.add_sized([90.0, 20.0], crate::theme::line(&mut w.dpi_t));
        if crate::calcnum::live(&mut w.dpi_t, &r).is_some() {
            w.o.dpi = crate::calcnum::typed(&w.dpi_t);
            w.dirty = true;
        }
        ui.end_row();
        ui.label(tx.t("toimg.stroke"));
        let r = ui.add_sized([90.0, 20.0], crate::theme::line(&mut w.stroke_t));
        if crate::calcnum::live(&mut w.stroke_t, &r).is_some() {
            w.o.stroke = crate::calcnum::typed(&w.stroke_t);
            w.dirty = true;
        }
        ui.end_row();
    });
    if crate::controls::check(ui, &mut w.o.fill, tx.t("toimg.fill")).changed() {
        w.dirty = true;
    }
    crate::controls::check(ui, &mut w.o.keep, tx.t("toimg.keep"));
    let o = w.o.clean();
    let p = plan(&w.b, o.dpi, MAX_IMAGE_PX);
    let (pw, ph) = (crate::jsmath::js_num(p.pw), crate::jsmath::js_num(p.ph));
    if p.limited {
        ui.label(RichText::new(tx.tv("toimg.limited", &[("w", pw), ("h", ph), ("dpi", crate::jsmath::js_num(crate::jsmath::js_round(p.dpi)))])).color(crate::theme::WARNING));
    } else {
        ui.label(RichText::new(tx.tv("toimg.info", &[("w", pw), ("h", ph), ("step", crate::jsmath::to_fixed(p.interval, 3))])).color(MUTED));
    }
    // Vorschau klein (60 dpi), in 288 × 120 eingepasst
    if w.dirty {
        w.dirty = false;
        let small = plan(&w.b, 60.0, MAX_IMAGE_PX);
        w.tex = paint(&picked(), &small, o.fill, (o.stroke * small.dpi / 25.4).max(1.0)).map(|pm| {
            let img = egui::ColorImage::from_rgba_unmultiplied([pm.width() as usize, pm.height() as usize], pm.data());
            (ui.ctx().load_texture("nat-toimg-preview", img, egui::TextureOptions::LINEAR), [pm.width() as f32, pm.height() as f32])
        });
    }
    let (rect, _) = ui.allocate_exact_size(egui::vec2(288.0, 120.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 6, egui::Color32::WHITE);
    if let Some((t, [sw, sh])) = &w.tex {
        let k = (rect.width() / sw).min(rect.height() / sh);
        let r = egui::Rect::from_center_size(rect.center(), egui::vec2(sw * k, sh * k));
        ui.painter().image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    }
    if ui.button(format!("✓ {}", tx.t("toimg.run"))).clicked() {
        run = true;
    }
    run
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linkedcopies::js_json as J;

    fn twins() -> Value {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/a9-twins.json")).expect("recorded results in native/tests/fixtures");
        serde_json::from_str(&text).unwrap()
    }

    /// ZWILLING: Maske, Schnitte und Stücke wie die App (ohne die Bildpunkte, LOOSE: src)
    #[test]
    fn image_mask_and_split_like_the_app() {
        let t = twins();
        let shapes: Vec<Value> = t["image"]["shapes"].as_array().unwrap().clone();
        // Maske: Bild 0 + Kreis 1 + Rechteck 2
        let mut list = shapes.clone();
        let r = mask(&mut list, &BTreeSet::from([0, 1, 2]));
        assert_eq!(r, Mask::Set(0, 2));
        assert_eq!(J(&list[0]["img"]["mask"]), J(&t["image"]["mask"]));
        // nur das Bild: Maske wieder weg
        assert_eq!(mask(&mut list, &BTreeSet::from([0])), Mask::Removed(0));
        assert!(list[0]["img"].get("mask").is_none());
        assert_eq!(mask(&mut list, &BTreeSet::from([0])), Mask::Note("mask.needContour"));
        assert_eq!(mask(&mut list, &BTreeSet::from([1, 2])), Mask::Note("mask.selectOne"));
        // Teilen: Bild 0 (mit Maske) + Linien 3 (senkrecht) und 4 (waagerecht)
        let mut masked = shapes.clone();
        mask(&mut masked, &BTreeSet::from([0, 1]));
        let (im, lines, cu, cv) = split_cuts(&masked, &BTreeSet::from([0, 3, 4])).unwrap();
        assert_eq!((im, lines.clone()), (0, vec![3, 4]));
        assert_eq!(J(&json!([cu, cv])), J(&t["image"]["cuts"]));
        let (w, h) = (t["image"]["W"].as_u64().unwrap() as u32, t["image"]["H"].as_u64().unwrap() as u32);
        let pix = Rgba { w, h, px: vec![128; (w * h * 4) as usize] };
        let ids = t["image"]["pieces"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let mut it = ids.into_iter();
        let pieces = split(&masked[0], cu, cv, &pix, || it.next().unwrap()).unwrap();
        let want = t["image"]["pieces"].as_array().unwrap();
        assert_eq!(pieces.len(), want.len());
        for (g, w) in pieces.iter().zip(want) {
            let mut g = g.clone();
            assert!(g["img"]["src"].as_str().unwrap().starts_with("data:image/png;base64,"));
            g["img"]["src"] = w["img"]["src"].clone();
            assert_eq!(J(&g), J(w));
        }
        assert_eq!(split_cuts(&masked, &BTreeSet::from([0, 1])).err(), Some("isplit.needLine"));
    }

    /// ZWILLING: Bildgröße und Einstellungen von „In Bild umwandeln“ wie die App (die Bildpunkte malt tiny-skia: LOOSE)
    #[test]
    fn to_image_plan_like_the_app() {
        let t = twins();
        let shapes: Vec<Value> = t["image"]["shapes"].as_array().unwrap().clone();
        let pick = convertible(&shapes, &BTreeSet::from([0, 1, 2, 3]));
        assert_eq!(pick, vec![1, 2, 3]);
        let b = shapes::group_bounds(&pick.iter().map(|&i| shapes[i].clone()).collect::<Vec<_>>()).unwrap();
        for c in t["toImage"].as_array().unwrap() {
            let p = plan(&b, c["dpi"].as_f64().unwrap(), MAX_IMAGE_PX);
            assert_eq!(J(&json!({ "pw": p.pw, "ph": p.ph, "dpi": p.dpi, "intervalMm": p.interval, "limited": p.limited })), J(&c["plan"]));
            let pm = paint(&pick.iter().map(|&i| shapes[i].clone()).collect::<Vec<_>>(), &p, true, (0.2 * p.dpi / 25.4).max(1.0)).unwrap();
            assert_eq!((pm.width() as f64, pm.height() as f64), (p.pw, p.ph));
            // etwas Schwarzes, und die Ecke bleibt weiß
            assert!(pm.data().chunks(4).any(|q| q[0] < 60));
            assert_eq!(&pm.data()[..4], &[255, 255, 255, 255]);
        }
        let img = bw_img(Map::new(), 0.1);
        assert_eq!(J(&Value::Object(img)), J(&t["bwImg"]));
        let o = ToImg::load(Some(&json!({ "dpi": 100, "fill": false })));
        assert_eq!(o, ToImg { dpi: 100.0, stroke: 0.2, fill: false, keep: false });
        assert_eq!(ToImg { dpi: 2.0, stroke: f64::NAN, fill: true, keep: true }.clean().dpi, 10.0);
    }
}
