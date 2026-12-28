//! PUZZLE – Felder und Vorgaben wie src-ui/pz.rs + gens5.rs (pz_def, pz_load, pz_insert), Rechnung `puzzle()` aus
//! core/src/puzzle.rs. Mit Bild wie die App: „Bild laden …“, Höhe nach dem Seitenverhältnis, Bild auf die Füll-Ebene,
//! „Nur im Puzzle gravieren“ = Puzzle-Umriss als Maske (pz_insert in src-ui/gens5.rs); beim Bearbeiten kommt das Bild des
//! alten Laufs wieder (editImages). „Über die Auswahl“: Größe und Lage der Auswahl beim Öffnen (around.rs); liegt darin
//! genau ein Bild, bekommt es den Puzzle-Umriss als Maske (genpost.rs).
use super::birth_letter::Pic;
use super::{num, pick, random_seed, take_enum, take_num_clamped, Ctx, Generator, ImgPlace, Layout, Line, Out, OverImage, Part, XY};
use crate::jsmath::{js_num, to_fixed};
use crate::puzzle::{puzzle, PuzzleOptions};
use eframe::egui;
use serde_json::{json, Value};

const SHAPES: [&str; 4] = ["rect", "rounded", "oval", "heart"];
/// weitere Umrisse aus contours.rs
const MORE: [&str; 16] = ["star", "flower", "clover", "sun", "leaf", "drop", "cloud", "egg", "apple", "shield", "house", "tree", "cat", "bear", "octagon", "hexagon"];

pub struct Puzzle {
    o: PuzzleOptions,
    /// geladenes Bild (pz.load)
    pic: Option<Pic>,
    /// Bild nur im Puzzle gravieren (Maske)
    clip: bool,
    /// über die Auswahl legen (ohne Auswahl ohne Wirkung)
    over: bool,
    /// Auswahl beim Öffnen: Rahmen in mm und das eine Bild darin (Kennung)
    sel: Option<[f64; 4]>,
    sel_img: Option<String>,
    /// das ausgewählte Bild für die Vorschau
    sel_pic: Option<Pic>,
    pic_fail: bool,
}

/// Vorgaben wie pz_def
fn defaults() -> PuzzleOptions {
    PuzzleOptions { w: 200.0, h: 150.0, cols: 8.0, rows: 6.0, shape: "rect".into(), tab: 100.0, jitter: 50.0, seed: 1.0, join: true }
}

impl Default for Puzzle {
    fn default() -> Self {
        Puzzle { o: defaults(), pic: None, clip: true, over: true, sel: None, sel_img: None, sel_pic: None, pic_fail: false }
    }
}

fn pts(v: &Value) -> Vec<XY> {
    v.as_array().into_iter().flatten().map(|q| [q[0].as_f64().unwrap_or(f64::NAN), q[1].as_f64().unwrap_or(f64::NAN)]).collect()
}

impl Puzzle {
    /// liegt über der Auswahl: deren Rahmen (ein geladenes Bild geht vor)
    fn over_sel(&self) -> Option<[f64; 4]> {
        self.sel.filter(|_| self.over && self.pic.is_none())
    }
    /// das ausgewählte Bild darunter
    fn under(&self) -> Option<&String> {
        self.over_sel().and(self.sel_img.as_ref())
    }
    /// Werte zum Rechnen: mit Bild Höhe genau nach dem Seitenverhältnis (place() in src-ui/pz.rs)
    fn opts(&self) -> PuzzleOptions {
        let mut p = self.o.clone();
        if let Some(pic) = &self.pic {
            p.h = p.w * pic.ratio;
        }
        if let Some([_, _, w, h]) = self.over_sel() {
            (p.w, p.h) = (w, h);
        }
        p
    }

    fn pick_picture(&mut self) {
        let exts: Vec<String> = crate::import::dialog_exts(&["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff"]);
        let list: Vec<&str> = exts.iter().map(String::as_str).collect();
        let Some(p) = crate::filedlg::FileDialog::new().add_filter("", &list).pick_file() else { return };
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let ok = std::fs::metadata(&p).map(|m| m.len() <= crate::import::MAX_FILE).unwrap_or(false);
        match ok.then(|| std::fs::read(&p).ok()).flatten().and_then(|b| Pic::read(&name, &b)) {
            Some(pic) => {
                self.pic = Some(pic);
                self.pic_fail = false;
            }
            None => self.pic_fail = true,
        }
    }
}

impl Generator for Puzzle {
    /// puzzle_gen_open: das erste Bild des alten Laufs (editImages()[0])
    fn edit_images(&mut self, pics: &[(String, Vec<u8>)]) {
        self.pic = pics.first().and_then(|(n, b)| Pic::read(n, b));
        self.pic_fail = false;
    }
    fn opened(&mut self, a: &super::around::Around) {
        self.sel = a.rect;
        self.sel_img = a.image.as_ref().and_then(|s| s["id"].as_str().map(String::from));
        self.sel_pic = a.image.as_ref().filter(|_| a.alone).and_then(crate::genedit::image_of_shape).and_then(|(n, b)| Pic::read(&n, &b));
    }
    fn preview_images(&self) -> Vec<ImgPlace> {
        match (&self.sel_pic, self.over_sel()) {
            (Some(pic), Some([_, _, w, _])) => vec![ImgPlace { part: 0, name: String::new(), pic: pic.pic.clone(), w, x: 0.0, y: 0.0, mask: None }],
            _ => self.images(),
        }
    }
    fn over_image(&self) -> Option<OverImage> {
        let (id, [x, y, _, _]) = (self.under()?.clone(), self.over_sel()?);
        let ring = self.clip.then(|| pts(&puzzle(&self.opts())["outline"]).iter().map(|q| [q[0] + x, q[1] + y]).collect());
        Some(OverImage { id, ring })
    }
    fn images(&self) -> Vec<ImgPlace> {
        let Some(pic) = &self.pic else { return vec![] };
        let p = self.opts();
        let mask = self.clip.then(|| pts(&puzzle(&p)["outline"]));
        vec![ImgPlace { part: 0, name: pic.name.clone(), pic: pic.pic.clone(), w: p.w, x: 0.0, y: 0.0, mask }]
    }
    fn mark_rule(&self) -> super::MarkRule {
        // Linien auf die Schnitt-Ebene, das Bild auf die erste Füll-Ebene (fill_layer in gens5.rs)
        super::MarkRule::Cut
    }
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie pz.rs der App: Umriss als Platte, Teile dunkel
        use super::look::*;
        let mut l = Look::panel(false);
        l.base = l.base.lines(BURN, BURN);
        l
    }
    fn key(&self) -> &'static str {
        "puzzle"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_puzzle"
    }
    fn title_key(&self) -> &'static str {
        "pz.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("pz.desc")
    }
    fn place_key(&self) -> &'static str {
        "pz.create"
    }
    fn reset(&mut self) {
        self.o = defaults();
        self.clip = true;
        self.over = true;
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        // pz_load: Zahlen >= 0, danach die Grenzen von read() im Fenster
        take_num_clamped(&s, "w", &mut o.w, 10.0, 5000.0, false);
        take_num_clamped(&s, "h", &mut o.h, 10.0, 5000.0, false);
        take_num_clamped(&s, "cols", &mut o.cols, 1.0, 60.0, false);
        take_num_clamped(&s, "rows", &mut o.rows, 1.0, 60.0, false);
        o.cols = o.cols.round();
        o.rows = o.rows.round();
        take_num_clamped(&s, "tab", &mut o.tab, 60.0, 140.0, false);
        take_num_clamped(&s, "jitter", &mut o.jitter, 0.0, 100.0, false);
        take_num_clamped(&s, "seed", &mut o.seed, 0.0, f64::MAX, false);
        take_enum(&s, "shape", &mut o.shape, &super::forms(&SHAPES, &MORE));
        if let Some(b) = s.get("over").and_then(Value::as_bool) {
            self.over = b;
        }
        if let Some(b) = s.get("clip").and_then(Value::as_bool) {
            self.clip = b;
        }
    }
    fn save(&self) -> String {
        let o = &self.o;
        let h = if self.pic.is_some() { self.opts().h } else { o.h };
        // über der Auswahl: deren Größe, auf 1/10 mm gerundet wie in den Feldern
        let r1 = |v: f64| crate::jsmath::js_round(v * 10.0) / 10.0;
        let (w, h) = self.over_sel().map_or((o.w, h), |s| (r1(s[2]), r1(s[3])));
        json!({ "w": w, "h": h, "cols": o.cols, "rows": o.rows, "shape": o.shape, "tab": o.tab, "jitter": o.jitter, "seed": o.seed, "over": self.over, "clip": self.clip }).to_string()
    }
    fn cache_key(&self) -> String {
        format!("{}|{:?}|{}", self.save(), self.sel, self.pic.as_ref().map_or(String::new(), |p| format!("{}:{}", p.name, p.ratio)))
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, c.tx, "pics");
        ui.label("");
        if ui.button(tx.t("pz.load")).clicked() {
            self.pick_picture();
        }
        ui.end_row();
        if let Some(p) = &self.pic {
            super::form::note(ui, p.name.clone(), crate::theme::MUTED, false);
        }
        if self.pic_fail {
            super::form::note(ui, tx.t("pz.loadFail"), crate::theme::WARNING, false);
        }
        if self.pic.is_none() {
            let mut on = self.over && self.sel.is_some();
            ui.label(tx.t("pz.over"));
            if super::tick(ui, self.sel.is_some(), &mut on) {
                self.over = on;
            }
        }
        if self.pic.is_some() || self.under().is_some() {
            ui.label(tx.t("pz.clip")).on_hover_text(tx.t("pz.clipTip"));
            super::tick(ui, true, &mut self.clip);
        }
        super::form::card(ui, c.tx, "size");
        let ratio = self.pic.as_ref().map(|p| p.ratio);
        let over = self.over_sel();
        let o = &mut self.o;
        if let Some([_, _, mut w, mut h]) = over {
            for (k, v) in [("pz.w", &mut w), ("pz.h", &mut h)] {
                super::num_on(ui, false, tx.t(k), v, 0.0, f64::MAX, 0.1, "mm");
            }
        } else {
            num(ui, tx.t("pz.w"), &mut o.w, 10.0, 5000.0, 1.0, "mm");
            match ratio {
                // Höhe folgt dem Bild (gerundet angezeigt wie das Feld der App)
                Some(r) => {
                    o.h = (o.w * r * 10.0).round() / 10.0;
                    super::num_on(ui, false, tx.t("pz.h"), &mut o.h, 0.0, f64::MAX, 0.1, "mm");
                }
                None => {
                    num(ui, tx.t("pz.h"), &mut o.h, 10.0, 5000.0, 1.0, "mm");
                }
            }
        }
        super::form::card(ui, c.tx, "pattern");
        pick(ui, tx, "pz-shape", tx.t("pz.shape"), &mut o.shape, &super::forms(&SHAPES, &MORE), "pz.shape.");
        num(ui, tx.t("pz.cols"), &mut o.cols, 1.0, 60.0, 1.0, "");
        num(ui, tx.t("pz.rows"), &mut o.rows, 1.0, 60.0, 1.0, "");
        o.cols = o.cols.round();
        o.rows = o.rows.round();
        num(ui, tx.t("pz.tab"), &mut o.tab, 60.0, 140.0, 5.0, "");
        num(ui, tx.t("pz.jitter"), &mut o.jitter, 0.0, 100.0, 5.0, "");
        ui.label("");
        if ui.button(tx.t("pz.dice")).clicked() {
            o.seed = random_seed();
        }
        ui.end_row();
    }
    fn build(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        let p = self.opts();
        let o = &p;
        let r = puzzle(o);
        // erst der Umriss, dann die Schnittlinien, alle „auf der Linie“ (pz_insert)
        let mut lines = vec![Line::closed(pts(&r["outline"]), "on-line")];
        lines.extend(r["lines"].as_array().into_iter().flatten().map(|l| Line::open(pts(&l["pts"]), "on-line")));
        // in einer Form wie dem Herz sind es weniger Teile als im Raster
        let n = js_num(r["pieces"].as_f64().unwrap_or(o.cols * o.rows));
        let f = |k: &str| to_fixed(r[k].as_f64().unwrap_or(f64::NAN), 1);
        Out {
            parts: vec![Part { lines, label: tx.t("pz.title") }],
            // genau auf die Auswahl, sonst in die Bettmitte, links unten bei ((Bett − Größe) / 2)
            layout: Layout::Offset(self.over_sel().map_or([(c.bed[0] - o.w) / 2.0, (c.bed[1] - o.h) / 2.0], |s| [s[0], s[1]])),
            info: vec![
                tx.tv("pz.info", &[("n", n.clone()), ("w", f("pieceW")), ("h", f("pieceH")), ("W", to_fixed(o.w, 0)), ("H", to_fixed(o.h, 0))]),
                tx.t(if self.sel.is_some() { "pz.hintSel" } else { "pz.hint" }),
            ],
            warn: Vec::new(),
            done: tx.tv(if (self.pic.is_some() || self.under().is_some()) && self.clip { "pz.doneClip" } else { "pz.done" }, &[("n", n)]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn default_puzzle_has_an_outline_and_cut_lines_in_the_bed_middle() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [400.0, 300.0], mode: "laser", tool_d: None };
        let mut g = Puzzle::default();
        let o = g.build(&c);
        assert_eq!(o.layout, Layout::Offset([100.0, 75.0]));
        let lines = &o.parts[0].lines;
        assert!(lines[0].closed && lines[1..].iter().all(|l| !l.closed) && lines.iter().all(|l| l.mode == "on-line"));
        // 8 × 6 Teile: 7 senkrechte + 5 waagerechte Kantenzüge (mindestens)
        assert!(lines.len() > 5, "{}", lines.len());
        assert!(o.done.contains("48") && o.info[0].contains("200"), "{} / {:?}", o.done, o.info);
        // anderes Muster = andere Linien (Zufall nur über seed)
        let before = g.save();
        g.o.seed = 77.0;
        assert_ne!(g.save(), before);
        assert_ne!(g.build(&c).parts[0].lines[1].pts, lines[1].pts);
    }

    /// über der Auswahl: genau deren Größe und Lage, das Bild darin bekommt den Umriss als Maske; ein geladenes Bild geht vor
    #[test]
    fn over_the_selection_like_the_app() {
        use super::super::around::Around;
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [400.0, 300.0], mode: "laser", tool_d: None };
        let im = crate::imgcut::tests::image("pic");
        let a = Around::of(&[&im], vec![]);
        let [x, y, w, h] = a.rect.unwrap();
        let mut g = Puzzle::default();
        g.opened(&a);
        let o = g.build(&c);
        assert_eq!(o.layout, Layout::Offset([x, y]));
        assert_eq!((g.opts().w, g.opts().h), (w, h));
        assert_eq!((o.info[1].clone(), o.done.contains("inside")), (tx.t("pz.hintSel"), true));
        assert!(g.images().is_empty() && g.preview_images().len() == 1);
        let m = g.over_image().unwrap();
        let ring = m.ring.unwrap();
        assert_eq!(m.id, "pic");
        assert!(ring.iter().all(|q| q[0] >= x - 1e-6 && q[0] <= x + w + 1e-6 && q[1] >= y - 1e-6 && q[1] <= y + h + 1e-6));
        g.clip = false;
        assert!(g.over_image().unwrap().ring.is_none());
        g.over = false;
        assert!(g.over_image().is_none() && g.preview_images().is_empty());
        assert_eq!(g.build(&c).layout, Layout::Offset([100.0, 75.0]));
        assert!(crate::gens::boxkit::missing(&["pz.over", "pz.hintSel", "pz.clip"].map(String::from)).is_empty());
    }

    #[test]
    fn saved_values_are_clamped() {
        let mut g = Puzzle::default();
        g.load(r#"{"w":1,"cols":2.6,"tab":500,"shape":"nope"}"#);
        assert_eq!((g.o.w, g.o.cols, g.o.tab, g.o.shape.as_str()), (10.0, 3.0, 140.0, "rect"));
    }

    /// Bild wie pz_insert: Höhe nach dem Seitenverhältnis, Bild zuerst auf die Füll-Ebene, Maske = Puzzle-Umriss in
    /// Bild-Anteilen; ohne „Nur im Puzzle“ keine Maske; beim Bearbeiten kommt das Bild zurück
    #[test]
    fn picture_like_pz_insert() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [400.0, 300.0], mode: "laser", tool_d: None };
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="black"/></svg>"#;
        let mut g = Puzzle::default();
        g.edit_images(&[("foto.svg".into(), svg.to_vec())]);
        assert_eq!(g.opts().h, 100.0);
        let out = g.build(&c);
        assert_eq!(out.layout, Layout::Offset([100.0, 100.0]));
        assert!(out.done.contains("inside"), "{}", out.done);
        let imgs = g.images();
        let mut seed = 9;
        let lay = super::super::Lay { cut: Some("cut"), mark: Some("cut"), eng: Some("cut") };
        let (shapes, sources) = super::super::place_all(&out, &imgs, c.bed, lay, Some("fill"), "puzzle", &mut seed);
        assert_eq!(sources.len(), 1);
        assert_eq!((shapes[0]["type"].as_str(), shapes[0]["laserLayerId"].as_str()), (Some("image"), Some("fill")));
        assert!(shapes[1..].iter().all(|s| s["laserLayerId"] == "cut" && s["millingMode"] == "on-line"));
        let mask = shapes[0]["img"]["mask"][0].as_array().unwrap();
        assert!(mask.len() > 3);
        for q in mask {
            let (u, v) = (q["u"].as_f64().unwrap(), q["v"].as_f64().unwrap());
            assert!((-1e-6..=1.0 + 1e-6).contains(&u) && (-1e-6..=1.0 + 1e-6).contains(&v), "{q}");
        }
        g.clip = false;
        let (shapes, _) = super::super::place_all(&g.build(&c), &g.images(), c.bed, lay, Some("fill"), "puzzle", &mut seed);
        assert!(shapes[0]["img"].get("mask").is_none());
        assert!(g.save().contains("\"clip\":false"));
        g.edit_images(&[]);
        assert!(g.images().is_empty());
    }
}
