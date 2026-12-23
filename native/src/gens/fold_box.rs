//! FALTSCHACHTEL (Karton für Laser/Plotter) – Felder, Vorgaben und Grenzen wie src-ui/fold.rs + gens2.rs (fold_def, fold_load,
//! fold_place), Rechnung `fold_box()` aus core/src/foldbox.rs.
//! Falz-Ebene („FOLD-SCORE“/„FOLD-PERF“) und die Tiefen für die Fräse (Kontur ganz durch, Falz flach) setzt genpost.rs.
use super::boxkit::msg;
use super::{num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Line, Out, Part};
use crate::foldbox::{fold_box, FoldBoxOptions};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

const STYLES: [&str; 2] = ["tuck", "tray"];
const OUTPUTS: [&str; 2] = ["score", "perforate"];
const SIZE_MODES: [&str; 2] = ["in", "out"];

#[derive(Clone, Debug, PartialEq)]
struct Opts {
    style: String,
    width: f64,
    depth: f64,
    height: f64,
    outside: bool,
    thickness: f64,
    flap: f64,
    clearance: f64,
    lock: bool,
    window_w: f64,
    window_h: f64,
    hang_d: f64,
    fold_out: String,
}

fn defaults() -> Opts {
    Opts {
        style: "tuck".into(),
        width: 80.0,
        depth: 40.0,
        height: 120.0,
        outside: false,
        thickness: 0.5,
        flap: 20.0,
        clearance: 0.3,
        lock: true,
        window_w: 0.0,
        window_h: 0.0,
        hang_d: 0.0,
        fold_out: "score".into(),
    }
}

pub struct FoldBox {
    o: Opts,
    /// Laser-Ebenen beim Öffnen (für die Hinweise zur Falz-Ebene)
    layers: Vec<Value>,
}

impl Default for FoldBox {
    fn default() -> Self {
        FoldBox { o: defaults(), layers: Vec::new() }
    }
}

impl Opts {
    /// Grenzen wie read() im Fenster: keine Zahl = 0, sonst 0 … Höchstwert
    fn norm(&self) -> Opts {
        let mut o = self.clone();
        for (v, hi) in [(&mut o.width, 5000.0), (&mut o.depth, 5000.0), (&mut o.height, 5000.0), (&mut o.thickness, 100.0), (&mut o.flap, 5000.0), (&mut o.clearance, 2.0),
            (&mut o.window_w, 5000.0), (&mut o.window_h, 5000.0), (&mut o.hang_d, 500.0)] {
            *v = if v.is_finite() { v.clamp(0.0, hi) } else { 0.0 };
        }
        o
    }
    fn calc(&self) -> FoldBoxOptions {
        FoldBoxOptions {
            style: self.style.clone(),
            width: self.width,
            depth: self.depth,
            height: self.height,
            outside: self.outside,
            thickness: self.thickness,
            flap: self.flap,
            clearance: self.clearance,
            lock: self.lock,
            window_w: self.window_w,
            window_h: self.window_h,
            hang_d: self.hang_d,
            fold_out: self.fold_out.clone(),
        }
    }
}

impl Generator for FoldBox {
    fn look(&self, c: &Ctx, _out: &Out) -> super::look::Look {
        // wie fold.rs der App: Karton blass, Schnitt rot, Rillen blau gestrichelt (Perforation durchgehend)
        use super::look::*;
        let blue = egui::Color32::from_rgb(0x5a, 0xa9, 0xff);
        let p = Paint::wood().fill(egui::Color32::from_rgba_unmultiplied(201, 138, 75, 56), egui::Color32::from_rgb(0xff, 0x6b, 0x5e)).lines(blue, blue);
        Look { dash: !(c.mode == "laser" && self.o.fold_out == "perforate"), ..Look::of(p) }
    }
    fn key(&self) -> &'static str {
        "foldBox"
    }
    fn group_prefix(&self, _part: usize) -> &'static str {
        "foldbox"
    }
    fn opened(&mut self, a: &super::around::Around) {
        self.layers = a.layers.clone();
    }
    fn cache_key(&self) -> String {
        format!("{}|{}", self.save(), json!(self.layers))
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_fold_box"
    }
    fn title_key(&self) -> &'static str {
        "fold.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("fold.desc")
    }
    fn place_key(&self) -> &'static str {
        "fold.place"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        // fold_load: Zahlen aus den Einstellungen, nur wenn sie nicht negativ sind
        for (k, v) in [("width", &mut o.width), ("depth", &mut o.depth), ("height", &mut o.height), ("thickness", &mut o.thickness), ("flap", &mut o.flap),
            ("clearance", &mut o.clearance), ("windowW", &mut o.window_w), ("windowH", &mut o.window_h), ("hangD", &mut o.hang_d)] {
            take_num(&s, k, v, 0.0, f64::MAX);
        }
        take_bool(&s, "outside", &mut o.outside);
        take_bool(&s, "lock", &mut o.lock);
        take_enum(&s, "style", &mut o.style, &STYLES);
        take_enum(&s, "foldOut", &mut o.fold_out, &OUTPUTS);
    }
    fn save(&self) -> String {
        let o = self.o.norm();
        json!({
            "style": o.style, "width": o.width, "depth": o.depth, "height": o.height, "outside": o.outside, "thickness": o.thickness, "flap": o.flap,
            "clearance": o.clearance, "lock": o.lock, "windowW": o.window_w, "windowH": o.window_h, "hangD": o.hang_d, "foldOut": o.fold_out,
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, c.tx, "shape");
        pick(ui, tx, "fb-style", tx.t("fold.style"), &mut o.style, &STYLES, "fold.style.");
        super::form::card(ui, c.tx, "size");
        let mut size = if o.outside { "out" } else { "in" }.to_string();
        let tr = |k: &str| tx.t(if k == "out" { "fold.outside" } else { "fold.inside" });
        ui.label(tx.t("fold.sizeMode"));
        egui::ComboBox::from_id_salt("fb-size").selected_text(tr(&size)).width(super::form::COL).show_ui(ui, |ui| {
            for k in SIZE_MODES {
                ui.selectable_value(&mut size, k.to_string(), tr(k));
            }
        });
        ui.end_row();
        o.outside = size == "out";
        num(ui, tx.t("fold.width"), &mut o.width, 0.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("fold.depth"), &mut o.depth, 0.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("fold.height"), &mut o.height, 0.0, 5000.0, 1.0, "mm");
        super::form::card(ui, c.tx, "fit");
        num(ui, tx.t("fold.thickness"), &mut o.thickness, 0.0, 100.0, 0.05, "mm");
        num(ui, tx.t("fold.flap"), &mut o.flap, 0.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("fold.clearance"), &mut o.clearance, 0.0, 2.0, 0.05, "mm");
        super::form::card(ui, c.tx, "options");
        ui.label(tx.t("fold.lock")).on_hover_text(tx.t("fold.lockTip"));
        super::tick(ui, true, &mut o.lock);
        num(ui, tx.t("fold.windowW"), &mut o.window_w, 0.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("fold.windowH"), &mut o.window_h, 0.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("fold.hang"), &mut o.hang_d, 0.0, 500.0, 0.5, "mm");
        // ritzen oder perforieren gibt es nur am Laser
        if c.mode == "laser" {
            pick(ui, tx, "fb-out", tx.t("fold.foldOut"), &mut o.fold_out, &OUTPUTS, "fold.foldOut.");
        }
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, self.o.norm());
        let laser = c.mode == "laser";
        let plasma = c.mode == "plasma";
        let Ok(r) = fold_box(&o.calc()) else { return Out::default() };
        let n = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        let list = |k: &str| -> Vec<Value> { r[k].as_array().cloned().unwrap_or_default() };
        let mut warn: Vec<String> = Vec::new();
        if !laser {
            warn.push(tx.t(if plasma { "fold.modePlasma" } else { "fold.modeMill" }));
        }
        let errors = list("errors");
        if !errors.is_empty() {
            warn.extend(errors.iter().map(|m| msg(tx, m)));
            return Out { warn, ..Default::default() };
        }
        let perf = laser && o.fold_out == "perforate";
        let xy = |v: &Value| -> Vec<[f64; 2]> { v.as_array().map(|a| a.iter().map(|q| [n(&q[0]), n(&q[1])]).collect()).unwrap_or_default() };
        let mut lines: Vec<Line> = list(if perf { "dashes" } else { "folds" }).iter().map(|f| Line::open(xy(f), "on-line")).collect();
        lines.extend(list("holes").iter().map(|h| Line::closed(xy(h), "inside")));
        lines.push(Line::closed(xy(&r["outline"]), "outside"));
        let (w, h) = (n(&r["w"]), n(&r["h"]));
        let (iw, id, ih) = (n(&r["inner"]["w"]), n(&r["inner"]["d"]), n(&r["inner"]["h"]));
        let mut info = vec![
            tx.tv("fold.info", &[("w", to_fixed(w, 0)), ("h", to_fixed(h, 0)), ("iw", to_fixed(iw, 1)), ("id", to_fixed(id, 1)), ("ih", to_fixed(ih, 1)),
                ("ow", to_fixed(n(&r["outer"]["w"]), 1)), ("od", to_fixed(n(&r["outer"]["d"]), 1)), ("oh", to_fixed(n(&r["outer"]["h"]), 1)),
                ("tuck", to_fixed(n(&r["lengths"]["tuck"]), 1))]),
            tx.t(&format!("fold.how.{}", o.style)),
        ];
        warn.extend(list("warnings").iter().map(|m| msg(tx, m)));
        if w > c.bed[0] + 1e-6 || h > c.bed[1] + 1e-6 {
            warn.push(tx.tv("fold.warnBed", &[("w", to_fixed(c.bed[0], 0)), ("h", to_fixed(c.bed[1], 0))]));
        }
        if laser {
            let (i, w) = crate::genpost::fold_notes(c, &self.layers, perf);
            info.push(i);
            warn.extend(w);
        }
        Out {
            // Plasma: die App sperrt „Aufs Bett“ (kein Falz-Schnitt möglich)
            parts: if plasma { Vec::new() } else { vec![Part { lines, label: tx.t("fold.title") }] },
            // in die Bettmitte, zu groß: ab der linken unteren Ecke
            layout: Layout::Offset([((c.bed[0] - w) / 2.0).max(0.0), ((c.bed[1] - h) / 2.0).max(0.0)]),
            info,
            warn,
            done: tx.tv("fold.done", &[("w", to_fixed(w, 0)), ("h", to_fixed(h, 0))]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn default_tuck_box_is_one_part_with_folds_and_a_closed_outline() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [600.0, 600.0], mode: "laser", tool_d: None };
        let g = FoldBox::default();
        let o = g.build(&c);
        assert!(o.ok() && o.warn.is_empty(), "{:?}", o.warn);
        assert_eq!(o.parts.len(), 1);
        let l = &o.parts[0].lines;
        // ganz hinten der Umriss (außen), davor Falzlinien (offen, ritzen) und Löcher (Verschluss)
        let last = l.last().unwrap();
        assert!(last.closed && last.mode == "outside");
        assert!(l.iter().filter(|x| !x.closed && x.mode == "on-line").count() >= 6);
        // Fläche liegt in (0,0)…(w,h) und die Meldung nennt dieselbe Größe
        let (mut mx, mut my) = (0f64, 0f64);
        for p in &last.pts {
            mx = mx.max(p[0]);
            my = my.max(p[1]);
            assert!(p[0] >= -1e-9 && p[1] >= -1e-9);
        }
        assert!(o.done.contains(&to_fixed(mx, 0)) && o.done.contains(&to_fixed(my, 0)), "{} {mx} {my}", o.done);
        // Innenmaß = Eingabe (80 × 40 × 120)
        assert!(o.info[0].contains("80.0") && o.info[0].contains("120.0"), "{}", o.info[0]);
        // Perforation: an Stelle der Falzlinien kommen die Striche
        let mut p = FoldBox::default();
        p.o.fold_out = "perforate".into();
        let po = p.build(&c);
        assert!(po.parts[0].lines.len() > l.len());
    }

    #[test]
    fn errors_block_and_plasma_is_not_placeable() {
        let tx = Texts::new("en");
        let mut g = FoldBox::default();
        g.o.thickness = 0.0;
        let c = Ctx { tx: &tx, bed: [600.0, 600.0], mode: "laser", tool_d: None };
        let o = g.build(&c);
        assert!(!o.ok() && o.warn.len() == 1);
        let plasma = Ctx { tx: &tx, bed: [600.0, 600.0], mode: "plasma", tool_d: None };
        assert!(!FoldBox::default().build(&plasma).ok());
        let mut keys: Vec<String> = ["fold.style", "fold.sizeMode", "fold.inside", "fold.outside", "fold.width", "fold.depth", "fold.height", "fold.thickness", "fold.flap",
            "fold.clearance", "fold.lock", "fold.windowW", "fold.windowH", "fold.hang", "fold.foldOut", "fold.info", "fold.warnBed", "fold.done", "fold.modePlasma",
            "fold.modeMill", "fold.infoLayer", "fold.infoPerf", "fold.warnPower", "fold.warnPerf", "fold.layerScore", "fold.layerPerf", "laser.defCut", "fold.err.thickness", "fold.err.small", "fold.err.flapShort", "fold.err.geometry", "fold.warn.thick", "fold.warn.flapShort", "fold.warn.windowHalf"]
            .map(String::from).to_vec();
        for k in STYLES {
            keys.extend([format!("fold.style.{k}"), format!("fold.how.{k}")]);
        }
        for k in OUTPUTS {
            keys.push(format!("fold.foldOut.{k}"));
        }
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
