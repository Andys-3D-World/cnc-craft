//! FALTSCHACHTEL (Karton für Laser/Plotter) – Felder, Vorgaben und Grenzen wie src-ui/fold.rs + gens2.rs (fold_def, fold_load,
//! fold_place), Rechnung `fold_box()` aus core/src/foldbox.rs.
//! Falz-Ebene („FOLD-SCORE“/„FOLD-PERF“) und die Tiefen für die Fräse (Kontur ganz durch, Falz flach) setzt genpost.rs.
use super::boxkit::msg;
use super::build3d::Plane;
use super::platelist::panels;
use super::{num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::foldbox::{fold_box, FoldBoxOptions};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

const STYLES: [&str; 5] = ["tuck", "tray", "sleeve", "envelope", "pyramid"];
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

/// Banderole, Umschlag und Pyramide (foldmore.rs): die Flächen hängen der Reihe nach aneinander
fn folded_tree(r: &Value, o: &FoldBoxOptions) -> Vec<Value> {
    use crate::flatkit::{area_of, cut};
    use crate::polyclip::{run, Op};
    let xy = |v: &Value| -> Vec<XY> { serde_json::from_value(v.clone()).unwrap_or_default() };
    let holes: Vec<_> = r["holes"].as_array().into_iter().flatten().map(|h| area_of(xy(h))).collect();
    let mut at: Vec<Plane> = vec![];
    let mut out = vec![];
    for f in r["tree"].as_array().into_iter().flatten() {
        let q = &f["from"];
        let pair = |v: &Value| [v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0)];
        let p = match q["on"].as_u64().and_then(|i| at.get(i as usize)).copied() {
            Some(on) => {
                let deg = q["deg"].as_f64().unwrap_or(0.0);
                let p = on.fold(pair(&q["at"]), pair(&q["away"]), deg, 0.0);
                // „weiter innen“ heißt: weg von der Fläche, auf der die Lasche liegt
                let (n, sign) = (p.n(), if deg > 135.0 { -1.0 } else { 1.0 });
                let lift = q["lift"].as_f64().unwrap_or(0.0) * o.thickness * sign;
                Plane { o: [0, 1, 2].map(|k| p.o[k] + n[k] * lift), ..p }
            }
            // die Banderole steht, Umschlag und Pyramide liegen auf der ersten Fläche
            None if o.style == "sleeve" => Plane { o: [0.0; 3], u: [1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] },
            None => Plane { o: [0.0; 3], u: [1.0, 0.0, 0.0], v: [0.0, 1.0, 0.0] },
        };
        at.push(p);
        let rings: Vec<_> = f["rings"].as_array().into_iter().flatten().map(|g| area_of(xy(g))).collect();
        if let Ok(a) = run(Op::Union, &rings).and_then(|a| cut(a, &holes)) {
            let name = f["name"].as_str().unwrap_or("");
            out.extend(panels(name, &a, &p.json(), None, &[]).into_iter().map(|mut q| {
                // liegt innen an einer Wand: die kleinen Bilder (thumbs.rs) lassen sie weg, sonst scheint sie durch die Pappe
                if name == "foldFlap" {
                    q["inside"] = json!(true);
                }
                q
            }));
        }
    }
    out
}

/// Zuschnitt gefaltet: je Fläche und Lasche ein Stück des Umrisses. Der Deckel steht offen, damit man hineinsieht
fn folded(r: &Value, o: &FoldBoxOptions) -> Vec<Value> {
    use crate::flatkit::{area_of, cut, rect};
    use crate::polyclip::{run, Op};
    if r["tree"].is_array() {
        return folded_tree(r, o);
    }
    let xy = |v: &Value| -> Vec<XY> { serde_json::from_value(v.clone()).unwrap_or_default() };
    let f = |v: &Value| v.as_f64().unwrap_or(0.0);
    let holes: Vec<_> = r["holes"].as_array().into_iter().flatten().map(|h| area_of(xy(h))).collect();
    let Ok(sheet) = cut(area_of(xy(&r["outline"])), &holes) else { return vec![] };
    let (t, tray) = (o.thickness, o.style == "tray");
    let mut done: std::collections::HashMap<String, Plane> = Default::default();
    let mut out = vec![];
    let mut add = |key: &str, name: &str, b: [f64; 4], at: Plane| {
        if let Ok(a) = run(Op::Intersection, &[sheet.clone(), rect(b[0], b[1], b[2], b[3])]) {
            out.extend(panels(name, &a, &at.json(), None, &[]));
        }
        done.insert(key.to_string(), at);
        at
    };
    let list = r["panels"].as_array().cloned().unwrap_or_default();
    let of = |n: &str| list.iter().find(|p| p["name"] == n).map(|p| [f(&p["x"]), f(&p["y"]), f(&p["x"]) + f(&p["w"]), f(&p["y"]) + f(&p["h"])]).unwrap_or_default();
    let (up, down, left, right) = ([0.0, 1.0], [0.0, -1.0], [-1.0, 0.0], [1.0, 0.0]);
    let (back, lid, floor, sl, sr, fr) = (of("back"), of("lid"), of("floor"), of("sideL"), of("sideR"), of("front"));
    if tray {
        // der Boden liegt, alles andere klappt hoch
        let base = add("floor", "bottom", floor, Plane { o: [0.0; 3], u: [1.0, 0.0, 0.0], v: [0.0, 1.0, 0.0] });
        add("front", "front", fr, base.fold([floor[0], floor[1]], down, 90.0, 0.0));
        let b = add("back", "back", back, base.fold([floor[0], floor[3]], up, 90.0, 0.0));
        add("lid", "top", lid, b.fold([lid[0], lid[1]], up, 30.0, 0.0));
        add("sideL", "left", sl, base.fold([floor[0], floor[1]], left, 90.0, 0.0));
        add("sideR", "right", sr, base.fold([floor[2], floor[1]], right, 90.0, 0.0));
    } else {
        // die Rückwand steht, Seiten und Front klappen nach vorn herum
        let b = add("back", "back", back, Plane { o: [-back[0], sl[2] - sl[0], 0.0], u: [1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] });
        let l = add("sideL", "left", sl, b.fold([sl[2], 0.0], left, 90.0, 0.0));
        add("sideR", "right", sr, b.fold([sr[0], 0.0], right, 90.0, 0.0));
        add("front", "front", fr, l.fold([fr[2], 0.0], left, 90.0, 0.0));
        add("lid", "top", lid, b.fold([0.0, lid[1]], up, 30.0, 0.0));
        add("floor", "bottom", floor, b.fold([0.0, floor[3]], down, 90.0, 0.0));
    }
    for q in r["flaps"].as_array().into_iter().flatten() {
        let name = q["name"].as_str().unwrap_or("");
        let h = xy(&q["hinge"]);
        if h.len() < 2 {
            continue;
        }
        // (hängt an, Richtung, Winkel, so viele Pappen weiter innen)
        let (parent, away, deg, lift) = match name {
            "tuckTop" => ("lid", up, 70.0, 0.0),
            "tuckBottom" => ("floor", down, 90.0, 0.0),
            "seam" => ("sideR", right, 90.0, 1.2),
            "dustLTop" => ("sideL", up, 40.0, 0.0),
            "dustRTop" => ("sideR", up, 40.0, 0.0),
            "dustLBottom" => ("sideL", down, 90.0, 0.0),
            "dustRBottom" => ("sideR", down, 90.0, 0.0),
            "returnL" => ("sideL", left, 180.0, 3.4),
            "returnR" => ("sideR", right, 180.0, 3.4),
            "earLFront" => ("front", left, 90.0, 1.2),
            "earRFront" => ("front", right, 90.0, 1.2),
            "earLBack" => ("back", left, 90.0, 1.2),
            _ => ("back", right, 90.0, 1.2),
        };
        // die Lasche reicht mit ihrer Zunge über ihre Länge hinaus
        let far = f(&q["len"]) + 12.0 + 2.0 * t;
        let (a, b) = (h[0], h[1]);
        let end = [b[0] + away[0] * far, b[1] + away[1] * far];
        let bx = [a[0].min(end[0]), a[1].min(end[1]), a[0].max(end[0]), a[1].max(end[1])];
        let Some(p) = done.get(parent).copied() else { continue };
        let at = p.fold(a, away, deg, 0.0);
        // „weiter innen“ heißt: weg von der Wand, auf der die Lasche liegt
        let n = at.n();
        let sign = if deg > 135.0 { -1.0 } else { 1.0 };
        let at = Plane { o: [0, 1, 2].map(|k| at.o[k] + n[k] * lift * t * sign), ..at };
        if let Ok(area) = run(Op::Intersection, &[sheet.clone(), rect(bx[0], bx[1], bx[2], bx[3])]) {
            out.extend(panels("foldFlap", &area, &at.json(), None, &[]));
        }
    }
    out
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
        if pick(ui, tx, "fb-style", tx.t("fold.style"), &mut o.style, &STYLES, "fold.style.") {
            // die schmalen Seiten der Pyramide brauchen kürzere Laschen; ein eigener Wert bleibt stehen
            o.flap = match (o.style == "pyramid", o.flap) {
                (true, 20.0) => 12.0,
                (false, 12.0) => 20.0,
                (_, f) => f,
            };
        }
        let kind = o.style.clone();
        let is = |l: &[&str]| l.contains(&kind.as_str());
        super::form::card(ui, c.tx, "size");
        let mut size = if o.outside { "out" } else { "in" }.to_string();
        let tr = |k: &str| tx.t(if k == "out" { "fold.outside" } else { "fold.inside" });
        ui.label(tx.t("fold.sizeMode"));
        crate::controls::combo("fb-size").selected_text(tr(&size)).width(super::form::COL).show_ui(ui, |ui| {
            for k in SIZE_MODES {
                ui.selectable_value(&mut size, k.to_string(), tr(k));
            }
        });
        ui.end_row();
        o.outside = size == "out";
        num(ui, tx.t("fold.width"), &mut o.width, 0.0, 5000.0, 1.0, "mm");
        if !is(&["envelope", "pyramid"]) {
            num(ui, tx.t("fold.depth"), &mut o.depth, 0.0, 5000.0, 1.0, "mm");
        }
        num(ui, tx.t("fold.height"), &mut o.height, 0.0, 5000.0, 1.0, "mm");
        super::form::card(ui, c.tx, "fit");
        num(ui, tx.t("fold.thickness"), &mut o.thickness, 0.0, 100.0, 0.05, "mm");
        num(ui, tx.t(if is(&["tuck", "tray"]) { "fold.flap" } else { "fold.glue" }), &mut o.flap, 0.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("fold.clearance"), &mut o.clearance, 0.0, 2.0, 0.05, "mm");
        super::form::card(ui, c.tx, "options");
        if !is(&["sleeve", "pyramid"]) {
            ui.label(tx.t("fold.lock")).on_hover_text(tx.t("fold.lockTip"));
            super::tick(ui, true, &mut o.lock);
        }
        if !is(&["envelope", "pyramid"]) {
            num(ui, tx.t("fold.windowW"), &mut o.window_w, 0.0, 5000.0, 1.0, "mm");
            num(ui, tx.t("fold.windowH"), &mut o.window_h, 0.0, 5000.0, 1.0, "mm");
        }
        if is(&["pyramid"]) {
            num(ui, tx.t("fold.ribbon"), &mut o.hang_d, 0.0, 500.0, 0.5, "mm");
        } else if !is(&["envelope"]) {
            num(ui, tx.t("fold.hang"), &mut o.hang_d, 0.0, 500.0, 0.5, "mm");
        }
        // ritzen oder perforieren gibt es nur am Laser
        if c.mode == "laser" {
            pick(ui, tx, "fb-out", tx.t("fold.foldOut"), &mut o.fold_out, &OUTPUTS, "fold.foldOut.");
        }
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.6, elev: 0.5, ..Default::default() }
    }
    fn panels3d(&self, _c: &Ctx) -> Option<(Value, f64)> {
        let o = self.o.norm().calc();
        let r = fold_box(&o).unwrap_or_default();
        let ok = r["outline"].as_array().is_some_and(|a| !a.is_empty());
        Some((Value::Array(if ok { folded(&r, &o) } else { vec![] }), o.thickness))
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
        // Umschlag: keine Tiefe
        let size = |v: &Value| ["w", "d", "h"].iter().map(|k| n(&v[*k])).filter(|v| *v > 0.0).map(|v| to_fixed(v, 1)).collect::<Vec<_>>().join(" × ");
        let mut info = vec![
            if r["tree"].is_array() {
                tx.tv("fold.info2", &[("w", to_fixed(w, 0)), ("h", to_fixed(h, 0)), ("in", size(&r["inner"])), ("out", size(&r["outer"])), ("flap", to_fixed(n(&r["lengths"]["tuck"]), 1))])
            } else {
                tx.tv("fold.info", &[("w", to_fixed(w, 0)), ("h", to_fixed(h, 0)), ("iw", to_fixed(iw, 1)), ("id", to_fixed(id, 1)), ("ih", to_fixed(ih, 1)),
                ("ow", to_fixed(n(&r["outer"]["w"]), 1)), ("od", to_fixed(n(&r["outer"]["d"]), 1)), ("oh", to_fixed(n(&r["outer"]["h"]), 1)),
                ("tuck", to_fixed(n(&r["lengths"]["tuck"]), 1))])
            },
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

    /// gefaltet: Boden unten, vier Wände darüber, alles aus dem Zuschnitt und nichts doppelt oder verloren
    #[test]
    fn both_styles_fold_up() {
        for (style, outside) in [("tuck", false), ("tray", false), ("tuck", true), ("tray", true)] {
            let mut g = FoldBox::default();
            (g.o.style, g.o.outside, g.o.window_w, g.o.window_h) = (style.into(), outside, 20.0, 20.0);
            let o = g.o.norm().calc();
            let r = fold_box(&o).unwrap();
            let v = folded(&r, &o);
            let n = |k: &str| r[k].as_array().unwrap().len();
            assert_eq!(v.len(), n("panels") + n("flaps"), "{style}");
            // Fläche: die Stücke zusammen sind der Zuschnitt
            let area = |ps: &Value| {
                let p: Vec<XY> = ps.as_array().unwrap().iter().map(|q| [q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap()]).collect();
                crate::polyoffset::polygon_area(&p).abs()
            };
            let mut sum = 0.0;
            for p in &v {
                sum += area(&p["pts"]) - p["holes"].as_array().unwrap().iter().map(area).sum::<f64>();
            }
            let xy = |v: &Value| -> Vec<XY> { serde_json::from_value(v.clone()).unwrap() };
            let sheet = crate::polyoffset::polygon_area(&xy(&r["outline"])).abs() - r["holes"].as_array().unwrap().iter().map(|h| crate::polyoffset::polygon_area(&xy(h)).abs()).sum::<f64>();
            assert!((sum - sheet).abs() < sheet * 0.002, "{style}: {sum} von {sheet}");
            // Außenmaß ohne Deckel: die vier Wände stehen auf dem Boden und umschließen das Innenmaß
            let w = |p: &Value, x: f64, y: f64| [0, 1, 2].map(|k| ["o", "u", "v"].iter().zip([1.0, x, y]).map(|(a, m)| p["at"][*a][k].as_f64().unwrap() * m).sum::<f64>());
            let mut b = [f64::MAX, f64::MAX, f64::MAX, f64::MIN, f64::MIN, f64::MIN];
            for p in v.iter().filter(|p| ["front", "back", "left", "right", "bottom"].contains(&p["name"].as_str().unwrap())) {
                for q in p["pts"].as_array().unwrap() {
                    let c = w(p, q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap());
                    for k in 0..3 {
                        (b[k], b[k + 3]) = (b[k].min(c[k]), b[k + 3].max(c[k]));
                    }
                }
            }
            let (iw, id, ih) = crate::foldbox::inner_sizes(&o);
            for (k, inner) in [iw, id, ih].into_iter().enumerate() {
                let have = b[k + 3] - b[k];
                assert!(have >= inner - 1e-6 && have <= inner + 8.0 * o.thickness, "{style} {k}: {have} zu {inner}");
            }
        }
    }

    /// Banderole, Umschlag und Pyramide: jede Fläche einmal, zusammen der ganze Zuschnitt, und sie schließen sich
    #[test]
    fn the_other_styles_fold_up_too() {
        for style in crate::foldmore::STYLES {
            let mut g = FoldBox::default();
            (g.o.style, g.o.height, g.o.flap) = (style.into(), 90.0, 12.0);
            let o = g.o.norm().calc();
            let r = fold_box(&o).unwrap();
            assert!(r["errors"].as_array().unwrap().is_empty() && r["warnings"].as_array().unwrap().is_empty(), "{style} {}", r["warnings"]);
            let v = folded(&r, &o);
            assert_eq!(v.len(), r["tree"].as_array().unwrap().len(), "{style}");
            let w = |p: &Value, q: &Value| -> [f64; 3] { [0, 1, 2].map(|k| ["o", "u", "v"].iter().zip([1.0, q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap()]).map(|(a, m)| p["at"][*a][k].as_f64().unwrap() * m).sum::<f64>()) };
            let mut b = [f64::MAX, f64::MAX, f64::MAX, f64::MIN, f64::MIN, f64::MIN];
            for p in v.iter().filter(|p| !["top", "foldFlap"].contains(&p["name"].as_str().unwrap())) {
                for q in p["pts"].as_array().unwrap() {
                    let c = w(p, q);
                    for k in 0..3 {
                        (b[k], b[k + 3]) = (b[k].min(c[k]), b[k + 3].max(c[k]));
                    }
                }
            }
            let have = [b[3] - b[0], b[4] - b[1], b[5] - b[2]];
            // Umschlag: liegt flach, die Vorderseite zwei Pappen über der Rückseite
            let want = match style {
                "sleeve" => [80.0, 40.0, 90.0],
                "envelope" => [80.0, 90.0, 1.0],
                _ => [80.0, 80.0, 90.0],
            };
            // die Pyramide hat eine runde Spitze, dort fehlt etwas
            let less = if style == "pyramid" { 6.0 } else { 1e-6 };
            assert!((0..3).all(|k| have[k] >= want[k] - less && have[k] <= want[k] + 4.0 * o.thickness + 1e-6), "{style} {have:?}");
            let tx = Texts::new("de");
            for p in &v {
                let k = format!("gen.3d.p.{}", p["name"].as_str().unwrap());
                assert_ne!(tx.t(&k), k, "{style}");
            }
        }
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
