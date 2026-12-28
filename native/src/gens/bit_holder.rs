//! FRÄSERHALTER – Fenster zur Rechnung aus core/src/bitrack.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::one_sign::least;
use super::platelist::bed_warnings;
use super::{check, num, pick, take_bool, take_enum, take_num, take_text, Ctx, Generator, Layout, Out};
use crate::bitrack::{least_wall, rack, rows, Opts, Rack, Row, COLLETS, KINDS, MOST};
use crate::flatkit::{moved, span};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

/// fertige Reihen: Schäfte in mm und Zoll, Spannzangen, Bits, Bohrer
const FILLS: [&str; 6] = ["mill", "inch", "collet", "hex", "drill", "own"];
/// so viele Zeichen hat die Liste der Reihen höchstens
const LONG: usize = 400;

pub struct BitHolder {
    pub o: Opts,
    fill: String,
    list: String,
    words: Words,
    /// die Werkzeug-Liste war leer (nicht gespeichert)
    none: bool,
}
fn preset(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), rows: vec![], fit: 0.3, web: 12.0, lab: 5.0, sink: 25.0, tilt: 25.0, rise: 20.0, t: 4.0, front: true, play: 0.15, tool: 0.0 };
    match kind {
        "block" => Opts { t: 6.0, ..o },
        "wall" => Opts { rise: 90.0, ..o },
        _ => o,
    }
}
/// Reihen, Steg und Tiefe zu einer Vorlage
fn filling(fill: &str) -> Option<(String, f64, f64)> {
    // Spannzangen hängen am Kragen: das Loch ist 1,5 mm kleiner als ihr größter Durchmesser
    let collet = |n: usize, k: usize| format!("{n} x {} {}", COLLETS[k].1 - 1.5, COLLETS[k].0);
    Some(match fill {
        "mill" => ("8 x 3.175\n6 x 6\n5 x 8".into(), 12.0, 25.0),
        "inch" => ("7 x 3.175 1/8\"\n6 x 6.35 1/4\"\n4 x 12.7 1/2\"".into(), 12.0, 25.0),
        "collet" => ([collet(7, 0), collet(6, 1), collet(5, 2), collet(4, 3)].join("\n"), 10.0, 25.0),
        "hex" => ("9 x 7.3 PH\n9 x 7.3 PZ\n9 x 7.3 TX".into(), 7.0, 14.0),
        "drill" => ("10 x 1 + 0.5\n9 x 6 + 0.5".into(), 8.0, 30.0),
        _ => return None,
    })
}
/// Schaftmaße der Werkzeug-Liste, je Maß eine Reihe, dicke hinten
fn from_library(tools: &[Value]) -> String {
    let get = |t: &Value, k: &str| t.get(k).and_then(Value::as_f64).filter(|v| (0.5..=60.0).contains(v));
    let mut sizes: Vec<(f64, usize)> = vec![];
    for d in tools.iter().filter_map(|t| get(t, "shankDia").or_else(|| get(t, "diameter"))) {
        match sizes.iter_mut().find(|s| (s.0 - d).abs() < 0.02) {
            Some(s) => s.1 += 1,
            None => sizes.push((d, 1)),
        }
    }
    sizes.sort_by(|a, b| a.0.total_cmp(&b.0));
    // höchstens zwölf in einer Reihe
    let lines = sizes.iter().flat_map(|(d, n)| (0..n.div_ceil(12)).map(move |i| format!("{} x {}", (n - i * 12).min(12), (d * 1000.0).round() / 1000.0)));
    lines.take(MOST[0]).collect::<Vec<_>>().join("\n")
}
impl Default for BitHolder {
    fn default() -> Self {
        BitHolder { o: preset("desk"), fill: "mill".into(), list: filling("mill").unwrap().0, words: Words { bold: true, ..Words::new("") }, none: false }
    }
}
impl BitHolder {
    /// Reihen, Steg und Tiefe der gewählten Vorlage; im Block aus Lagen reicht weniger Tiefe
    fn fill_in(&mut self) {
        if let Some(f) = filling(&self.fill) {
            (self.list, self.o.web, self.o.sink) = f;
        }
        if self.o.kind == "block" {
            self.o.sink = (0.7 * self.o.sink).round();
        }
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<(Rack, Vec<Row>)> {
        let (list, names): (Vec<Row>, Vec<String>) = rows(&self.list).0.into_iter().unzip();
        let mut r = rack(&Opts { rows: list.clone(), tool, ..self.o.clone() }).ok()?;
        // Maß in der Schreibweise der Sprache
        let show = |v: f64| { let s = format!("{}", (v * 1000.0).round() / 1000.0); if matches!(c.tx.lang.as_str(), "en" | "zh") { s } else { s.replace('.', ",") } };
        for l in std::mem::take(&mut r.labels) {
            let text = match l.hole {
                Some(i) => show(list[l.row].sizes()[i]),
                None if names[l.row].is_empty() => show(list[l.row].d),
                None => names[l.row].clone(),
            };
            let (b, high) = (l.field, 0.72 * self.o.lab);
            let mut a = self.words.area_wide(c.tx, &text, [high, 0.0], warn);
            if a.is_empty() {
                continue;
            }
            // zu lang für das Feld: kleiner
            let s = span(&a);
            let k = ((b[2] - b[0]) / (s[2] - s[0])).min((b[3] - b[1]) / (s[3] - s[1])).min(1.0);
            a.iter_mut().flatten().flatten().for_each(|q| *q = [q[0] * k, q[1] * k]);
            r.pieces[l.piece].marks.extend(moved(&a, [(b[0] + b[2] - (s[0] + s[2]) * k) / 2.0, (b[1] + b[3] - (s[1] + s[3]) * k) / 2.0]));
        }
        if let Some((i, b)) = r.text {
            let (m, lines) = self.words.fit(c.tx, b, warn);
            r.pieces[i].marks.extend(m);
            r.pieces[i].lines = lines;
        }
        Some((r, list))
    }
}

impl Generator for BitHolder {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "bitHolder"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_bit_holder"
    }
    fn title_key(&self) -> &'static str {
        "bth.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("bth.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        *self = Self::default();
        take_enum(&s, "kind", &mut self.o.kind, &KINDS);
        self.o = preset(&self.o.kind);
        take_enum(&s, "fill", &mut self.fill, &FILLS);
        self.fill_in();
        // nur die Vorlage geändert (KI-Zugang): Reihen, Steg und Tiefe der alten Vorlage zählen nicht
        let given = s["rows"].as_str().unwrap_or("");
        let old = FILLS.iter().filter(|f| self.fill != "own" && **f != self.fill).find_map(|f| filling(f).filter(|q| q.0 == given));
        if old.is_none() {
            take_text(&s, "rows", &mut self.list, LONG);
        }
        let stale = |k: &str| old.as_ref().is_some_and(|q| s[k].as_f64() == Some(if k == "web" { q.1 } else if k == "sink" { q.2 } else { f64::NAN }));
        let o = &mut self.o;
        for (k, v, lo, hi) in [("fit", &mut o.fit, 0.0, 3.0), ("web", &mut o.web, 1.5, 60.0), ("lab", &mut o.lab, 0.0, 15.0), ("sink", &mut o.sink, 5.0, 100.0), ("tilt", &mut o.tilt, 0.0, 60.0), ("rise", &mut o.rise, 8.0, 250.0), ("t", &mut o.t, 2.0, 25.0), ("play", &mut o.play, 0.0, 1.0)] {
            if !stale(k) {
                take_num(&s, k, v, lo, hi);
            }
        }
        take_bool(&s, "front", &mut o.front);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "fill": self.fill, "rows": self.list, "fit": o.fit, "web": o.web, "lab": o.lab, "sink": o.sink, "tilt": o.tilt, "rise": o.rise, "t": o.t, "play": o.play, "front": o.front });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.o.kind.clone();
        pick(ui, tx, "bth-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "bth.kind.");
        if self.o.kind != old {
            self.o = preset(&self.o.kind);
            let list = self.list.clone();
            self.fill_in();
            self.list = list;
        }
        super::form::card(ui, tx, "holes");
        if pick(ui, tx, "bth-fill", tx.t("bth.fill"), &mut self.fill, &FILLS, "bth.fill.") {
            self.fill_in();
        }
        ui.label(tx.t("bth.rows"));
        if ui.add_sized([super::form::COL, 84.0], egui::TextEdit::multiline(&mut self.list).char_limit(LONG)).changed() {
            self.fill = "own".into();
        }
        ui.end_row();
        hint(ui, tx.t("bth.rowsHint"));
        ui.label("");
        if ui.button(tx.t("bth.library")).on_hover_text(tx.t("bth.libraryTip")).clicked() {
            let tools = crate::settings::Settings::load().json("cnc_craft_tool_library").and_then(|v| v.as_array().cloned()).unwrap_or_default();
            let list = from_library(&tools);
            self.none = list.is_empty();
            if !self.none {
                (self.list, self.fill) = (list, "own".into());
            }
        }
        ui.end_row();
        if self.none {
            hint(ui, tx.t("bth.libraryNone"));
        }
        if self.fill == "collet" {
            hint(ui, tx.t("bth.colletHint"));
        }
        let o = &mut self.o;
        num(ui, tx.t("bth.fit"), &mut o.fit, 0.0, 3.0, 0.05, "mm");
        num(ui, tx.t("box.patWeb"), &mut o.web, 1.5, 60.0, 0.5, "mm");
        hint(ui, tx.t("bth.webHint"));
        super::form::card(ui, tx, "size");
        num(ui, tx.t("bth.sink"), &mut o.sink, 5.0, 100.0, 1.0, "mm");
        match o.kind.as_str() {
            "desk" => num(ui, tx.t("bth.tilt"), &mut o.tilt, 0.0, 60.0, 1.0, "°"),
            "stairs" => num(ui, tx.t("bth.rise"), &mut o.rise, 8.0, 80.0, 1.0, "mm"),
            "wall" => {
                num(ui, tx.t("bth.floor"), &mut o.rise, 30.0, 250.0, 5.0, "mm");
                hint(ui, tx.t("bth.floorHint"));
                false
            }
            _ => false,
        };
        super::form::card(ui, tx, "text");
        num(ui, tx.t("bth.lab"), &mut o.lab, 0.0, 15.0, 0.5, "mm");
        hint(ui, tx.t("bth.labHint"));
        check(ui, tx.t(if o.kind == "block" || o.kind == "wall" { "bth.strip" } else { "pnh.front" }), &mut o.front);
        if o.front {
            self.words.fields(ui, tx, "bth", tx.t("ds.text"));
        } else if o.lab > 0.0 {
            self.words.font_fields(ui, tx, "bth");
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 25.0, 0.1, "mm");
        if self.o.kind != "block" {
            num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.45, elev: if self.o.kind == "wall" { 0.35 } else { 0.6 }, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().0.pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, block) = (&self.o, self.o.kind == "block");
        let bad = rows(&self.list).1;
        if let Some(l) = bad.first() {
            warn.push(tx.tv("bth.warnLine", &[("l", l.chars().take(30).collect()), ("n", MOST[0].to_string()), ("k", MOST[1].to_string())]));
        }
        let floor = least_wall(o.sink, o.t);
        let Some((m, list)) = self.made(c, tool, &mut warn) else {
            if o.kind == "wall" && o.rise < floor {
                return Out { warn: vec![tx.tv("bth.warnFloor", &[("v", to_fixed(floor.ceil(), 0))])], ..Out::default() };
            }
            warn.push(tx.t(if rows(&self.list).0.is_empty() { "bth.warnEmpty" } else { "osg.warnCalc" }));
            return Out { warn, ..Out::default() };
        };
        let (f, min) = (|v: f64| to_fixed(v, 0), least(c.mode));
        if o.web < min - 1e-9 {
            warn.push(tx.tv("lmp.warnWeb", &[("v", to_fixed(min, 1))]));
        }
        let small = list.iter().map(|r| r.d).fold(f64::MAX, f64::min) + o.fit;
        if tool > small + 1e-6 {
            warn.push(tx.tv("bth.warnTool", &[("t", to_fixed(tool, 2)), ("d", to_fixed(small, 2))]));
        }
        if !block && tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("pnh.info", &[("n", n.clone()), ("k", m.holes.to_string()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))])];
        if block {
            let k = l.parts.len() - 1;
            info.push(tx.tv("bth.layers", &[("k", k.to_string()), ("v", f(k as f64 * o.t))]));
        }
        info.push(tx.t(match o.kind.as_str() { "block" => "bth.build.block", "wall" => "bth.build.wall", _ => "bth.build.rack" }));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_bit_holder_can_be_cut() {
        let tx = Texts::new("de");
        for (i, fill) in FILLS.iter().enumerate() {
            for kind in KINDS {
                let own = if *fill == "own" { r#","rows":"3 x 12 Nut\n12 x 2 + 0,5; 4 x 6""# } else { "" };
                let set = format!(r#"{{"kind":"{kind}","fill":"{fill}"{own},"text":"{}","front":{},"lab":{}}}"#, if i % 2 == 0 { "Fräser" } else { "" }, i % 3 != 2, if i == 3 { 0 } else { 5 });
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: if i % 2 == 0 { "laser" } else { "mill" }, tool_d: (i % 2 == 1).then_some(1.0) };
                let mut g = BitHolder::default();
                g.load(&set);
                let (m, list) = g.made(&c, c.tool_d.unwrap_or(0.0), &mut vec![]).unwrap();
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                assert_eq!(m.holes, list.iter().map(|r| r.n).sum::<usize>());
                assert_eq!(m.pieces[0].marks.is_empty(), i == 3 && !(kind == "block" && !g.words.text.is_empty() && g.o.front), "{set}");
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                let mut h = BitHolder::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    /// Die KI-Schnittstelle legt die geänderten Werte über alle gespeicherten: eine andere Vorlage bringt ihre Reihen mit
    #[test]
    fn a_new_template_brings_its_own_rows() {
        let load = |more: Value| {
            let mut v: Value = serde_json::from_str(&BitHolder::default().save()).unwrap();
            more.as_object().unwrap().iter().for_each(|(k, x)| v[k] = x.clone());
            let mut g = BitHolder::default();
            g.load(&v.to_string());
            (g.list, g.o.web, g.o.sink)
        };
        for fill in &FILLS[..5] {
            assert_eq!(load(json!({ "fill": fill })), filling(fill).unwrap());
        }
        let mill = filling("mill").unwrap();
        assert_eq!(load(json!({ "fill": "own" })), mill);
        assert_eq!(load(json!({ "fill": "own", "rows": "3 x 5", "web": 9 })), ("3 x 5".into(), 9.0, mill.2));
        assert_eq!(load(json!({ "fill": "hex", "sink": 11 })), (filling("hex").unwrap().0, 7.0, 11.0));
    }
    /// 3 Schäfte 6 mm, 14 mit 3,175 (zwei Reihen), einer ohne Schaftmaß
    #[test]
    fn rows_from_the_tool_library() {
        let mut l = vec![json!({ "shankDia": 6 }), json!({ "shankDia": 6.0, "diameter": 2 }), json!({ "shankDia": 6.01 }), json!({ "diameter": 8 }), json!({ "name": "?" })];
        l.extend((0..14).map(|_| json!({ "shankDia": 3.175 })));
        let s = from_library(&l);
        assert_eq!(s, "12 x 3.175\n2 x 3.175\n3 x 6\n1 x 8");
        assert_eq!(rows(&s).1.len(), 0);
        assert_eq!(from_library(&[]), "");
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        assert!(BitHolder::default().build(&c).warn.is_empty(), "{:?}", BitHolder::default().build(&c).warn);
        for (set, key) in [(r#"{"rows":"8 x 6\nabc"}"#, "bth.warnLine"), (r#"{"rows":""}"#, "bth.warnEmpty"), (r#"{"web":2}"#, "lmp.warnWeb"), (r#"{"fill":"drill"}"#, "bth.warnTool"), (r#"{"t":2.5}"#, "sw.warn.tool"), (r#"{"kind":"wall","rise":35}"#, "bth.warnFloor")] {
            let mut g = BitHolder::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
