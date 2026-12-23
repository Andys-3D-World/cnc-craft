//! FLÜGELRIPPEN – Fenster zur Rechnung aus core/src/wing.rs: Profil (Formel oder Datei), Maße der Flügelhälfte, Holme,
//! Löcher und Passung; 3D-Ansicht mit Rippen und Holm-Brettern an ihrem Platz.
use super::boxkit::{area_lines, hint};
use super::slat_wall::{beds_side_by_side, span, upright_if_needed};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::jsmath::to_fixed;
use crate::wing::{check_foil, label_w, naca, parse_dat, wing, Rib, Wing, WingOptions, FOILS, HOLES, MIN_LEFT, MIN_TAIL, SPARS};
use eframe::egui;
use serde_json::{json, Value};

/// so viele Punkte einer Profildatei kommen ins Projekt
const MAX_POINTS: usize = 400;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub foil: String,
    /// eigenes NACA-Profil: Wölbung, ihre Lage, Dicke in %
    pub own: [f64; 3],
    /// Punkte aus der Profildatei und ihr Name
    pub dat: Vec<XY>,
    pub dat_name: String,
    pub root: f64,
    pub tip: f64,
    pub span: f64,
    pub n: f64,
    pub pair: bool,
    pub spar: String,
    pub at: f64,
    pub second: bool,
    pub at2: f64,
    pub strip: [f64; 2],
    pub tube: f64,
    pub holes: String,
    pub web: f64,
    pub t: f64,
    pub play: f64,
    pub tool: Option<f64>,
    pub skin: f64,
    pub le: f64,
    pub te: f64,
    pub feet: bool,
    pub numbers: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            foil: "2412".into(),
            own: [3.0, 40.0, 12.0],
            dat: vec![],
            dat_name: String::new(),
            root: 160.0,
            tip: 110.0,
            span: 280.0,
            n: 6.0,
            pair: false,
            spar: "board".into(),
            at: 30.0,
            second: false,
            at2: 70.0,
            strip: [5.0, 3.0],
            tube: 8.0,
            holes: "round".into(),
            web: 3.0,
            t: 3.0,
            play: 0.1,
            tool: None,
            skin: 0.0,
            le: 0.0,
            te: 8.0,
            feet: false,
            numbers: true,
        }
    }
}

impl Opts {
    fn foil(&self) -> Vec<XY> {
        // so viele Punkte, dass man auch an einer großen Rippe keine Ecken sieht
        let n = (self.root.max(self.tip).sqrt() * 6.0).clamp(50.0, 160.0) as usize;
        match self.foil.as_str() {
            "own" => naca(self.own[0], self.own[1], self.own[2], n),
            "file" if !self.dat.is_empty() => self.dat.clone(),
            f => {
                let d: Vec<f64> = f.chars().filter_map(|c| c.to_digit(10)).map(f64::from).collect();
                if d.len() == 4 { naca(d[0], d[1] * 10.0, d[2] * 10.0 + d[3], n) } else { naca(2.0, 40.0, 12.0, n) }
            }
        }
    }
    fn tool(&self, c: &Ctx) -> f64 {
        if c.mode == "mill" { self.tool.or(c.tool_d).unwrap_or(0.0) } else { 0.0 }
    }
    fn calc(&self, c: &Ctx) -> WingOptions {
        WingOptions {
            foil: self.foil(),
            root: self.root,
            tip: self.tip,
            span: self.span,
            n: self.n.round().clamp(2.0, 60.0) as usize,
            spar: self.spar.clone(),
            at: if self.second { vec![self.at / 100.0, self.at2 / 100.0] } else { vec![self.at / 100.0] },
            strip: self.strip,
            tube: self.tube,
            t: self.t,
            play: self.play,
            skin: self.skin,
            le: self.le,
            te: self.te,
            holes: self.holes.clone(),
            web: self.web,
            feet: self.feet,
            numbers: self.numbers,
            tool: self.tool(c),
        }
    }
}

#[derive(Default)]
pub struct WingRibs {
    pub o: Opts,
    /// die gewählte Datei war kein Profil
    bad: bool,
}

impl WingRibs {
    fn open_file(&mut self) {
        let Some(p) = crate::filedlg::FileDialog::new().add_filter("DAT", &["dat", "DAT", "txt", "TXT"]).pick_file() else { return };
        // Profildateien haben ein paar Kilobyte
        let text = std::fs::metadata(&p).ok().filter(|m| m.len() < 1 << 20).and_then(|_| std::fs::read(&p).ok());
        self.take_file(text.map(|b| String::from_utf8_lossy(&b).into_owned()).as_deref().and_then(parse_dat), p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    }
    fn take_file(&mut self, got: Option<(String, Vec<XY>)>, file: String) {
        self.bad = got.is_none();
        if let Some((name, mut p)) = got {
            if p.len() > MAX_POINTS {
                p = crate::polyoffset::simplify_polygon(&p, 2e-5);
                let every = p.len().div_ceil(MAX_POINTS);
                p = p.into_iter().step_by(every).collect();
            }
            self.o.dat = p.iter().map(|q| [(q[0] * 1e6).round() / 1e6, (q[1] * 1e6).round() / 1e6]).collect();
            self.o.dat_name = if name.is_empty() { file } else { name }.chars().take(60).collect();
        }
    }
}

/// Nummer in Einzellinien-Schrift, mittig in ihrem Platz
fn number(rib: &Rib, digits: usize) -> Vec<Line> {
    let Some([x, y, h]) = rib.label else { return vec![] };
    let t = crate::singleline::trace(&crate::singleline::TextParams { text: (rib.no + 1).to_string(), height_mm: h, italic: false, align: String::new(), line_spacing: 120.0, letter_spacing: 0.0, width_mm: 0.0 });
    let d = [x + (label_w(digits, h) - t.width) / 2.0, y];
    t.loops.iter().zip(&t.closed).filter(|(l, _)| l.len() > 1).map(|(l, c)| Line { pts: l.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), closed: *c, mode: "engrave" }).collect()
}

fn pj(r: &[XY]) -> Value {
    let n = if r.len() > 1 && r[0] == r[r.len() - 1] { r.len() - 1 } else { r.len() };
    Value::Array(r[..n].iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect())
}
/// Flügelhälfte in 3D: x entlang des Flügels, y nach hinten, z nach oben
pub fn panels_of(w: &Wing, t: f64) -> Value {
    let mut out = vec![];
    let mut put = |name: &str, area: &crate::polyclip::Multi, at: Value| {
        for p in area {
            let Some(outer) = p.first() else { continue };
            out.push(json!({ "name": name, "pts": pj(outer), "holes": p[1..].iter().map(|h| pj(h)).collect::<Vec<_>>(), "at": at }));
        }
    };
    for r in &w.ribs {
        put("wingRib", &r.area, json!({ "o": [r.z - t / 2.0, r.nose, 0.0], "u": [0, 1, 0], "v": [0, 0, 1], "n": [1, 0, 0] }));
    }
    for s in &w.spars {
        let (n, d) = ([s.dir[1], -s.dir[0]], s.dir);
        put("wingSpar", &s.area, json!({ "o": [s.from[0] - n[0] * t / 2.0, s.from[1] - n[1] * t / 2.0, 0.0], "u": [d[0], d[1], 0.0], "v": [0, 0, 1], "n": [n[0], n[1], 0.0] }));
    }
    // Leisten und Rohre: der Querschnitt, über die Länge von n gezogen
    for r in &w.rods {
        let n = [0, 1, 2].map(|i| (r.to[i] - r.from[i]) / t);
        out.push(json!({ "name": "wingRod", "pts": pj(&r.shape), "at": { "o": r.from, "u": [0, 1, 0], "v": [0, 0, 1], "n": n } }));
    }
    Value::Array(out)
}

impl Generator for WingRibs {
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "wingRibs"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_wing_ribs"
    }
    fn title_key(&self) -> &'static str {
        "wg.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("wg.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        *self = Self::default();
        let o = &mut self.o;
        take_enum(&s, "foil", &mut o.foil, &FOILS);
        take_num(&s, "camber", &mut o.own[0], 0.0, 9.5);
        take_num(&s, "camberAt", &mut o.own[1], 10.0, 80.0);
        take_num(&s, "thick", &mut o.own[2], 4.0, 30.0);
        if let Some(p) = s["dat"].as_array().filter(|a| a.len() <= MAX_POINTS) {
            let p: Option<Vec<XY>> = p.iter().map(|q| Some([q[0].as_f64()?, q[1].as_f64()?])).collect();
            o.dat = p.and_then(check_foil).unwrap_or_default();
            super::take_text(&s, "datName", &mut o.dat_name, 60);
        }
        take_num(&s, "root", &mut o.root, 30.0, 1500.0);
        take_num(&s, "tip", &mut o.tip, 20.0, 1500.0);
        take_num(&s, "span", &mut o.span, 50.0, 3000.0);
        take_num(&s, "n", &mut o.n, 2.0, 60.0);
        take_bool(&s, "pair", &mut o.pair);
        take_enum(&s, "spar", &mut o.spar, &SPARS);
        take_num(&s, "at", &mut o.at, 10.0, 90.0);
        take_bool(&s, "second", &mut o.second);
        take_num(&s, "at2", &mut o.at2, 10.0, 90.0);
        take_num(&s, "stripW", &mut o.strip[0], 1.0, 50.0);
        take_num(&s, "stripH", &mut o.strip[1], 0.5, 50.0);
        take_num(&s, "tube", &mut o.tube, 1.0, 100.0);
        take_enum(&s, "holes", &mut o.holes, &HOLES);
        take_num(&s, "web", &mut o.web, 1.0, 30.0);
        take_num(&s, "t", &mut o.t, 0.5, 20.0);
        take_num(&s, "play", &mut o.play, 0.0, 2.0);
        if let Some(d) = s["tool"].as_f64().filter(|d| (0.0..=20.0).contains(d)) {
            o.tool = Some(d);
        }
        take_num(&s, "skin", &mut o.skin, 0.0, 10.0);
        take_num(&s, "le", &mut o.le, 0.0, 200.0);
        take_num(&s, "te", &mut o.te, 0.0, 200.0);
        take_bool(&s, "feet", &mut o.feet);
        take_bool(&s, "numbers", &mut o.numbers);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut v = json!({
            "foil": o.foil, "camber": o.own[0], "camberAt": o.own[1], "thick": o.own[2], "root": o.root, "tip": o.tip, "span": o.span, "n": o.n,
            "pair": o.pair, "spar": o.spar, "at": o.at, "second": o.second, "at2": o.at2, "stripW": o.strip[0], "stripH": o.strip[1], "tube": o.tube,
            "holes": o.holes, "web": o.web, "t": o.t, "play": o.play, "tool": o.tool, "skin": o.skin, "le": o.le, "te": o.te, "feet": o.feet, "numbers": o.numbers,
        });
        if !o.dat.is_empty() {
            v["dat"] = json!(o.dat);
            v["datName"] = o.dat_name.clone().into();
        }
        v.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "wg-foil", tx.t("wg.foil"), &mut self.o.foil, &FOILS, "wg.foil.");
        if self.o.foil == "own" {
            num(ui, tx.t("wg.camber"), &mut self.o.own[0], 0.0, 9.5, 0.5, "%");
            num(ui, tx.t("wg.camberAt"), &mut self.o.own[1], 10.0, 80.0, 5.0, "%");
            num(ui, tx.t("wg.thick"), &mut self.o.own[2], 4.0, 30.0, 0.5, "%");
        }
        if self.o.foil == "file" {
            ui.label(if self.o.dat.is_empty() { tx.t("wg.noFile") } else { self.o.dat_name.clone() });
            super::form::right(ui, |ui| {
                if ui.button(tx.t("wg.open")).clicked() {
                    self.open_file();
                }
            });
            ui.end_row();
            hint(ui, tx.t(if self.bad { "wg.badFile" } else { "wg.fileHint" }));
        }
        let o = &mut self.o;
        super::form::card(ui, tx, "size");
        num(ui, tx.t("wg.root"), &mut o.root, 30.0, 1500.0, 1.0, "mm");
        num(ui, tx.t("wg.tip"), &mut o.tip, 20.0, 1500.0, 1.0, "mm");
        num(ui, tx.t("wg.span"), &mut o.span, 50.0, 3000.0, 1.0, "mm");
        num(ui, tx.t("wg.n"), &mut o.n, 2.0, 60.0, 1.0, "");
        check(ui, tx.t("wg.pair"), &mut o.pair);
        super::form::card(ui, tx, "spars");
        pick(ui, tx, "wg-spar", tx.t("wg.spar"), &mut o.spar, &SPARS, "wg.spar.");
        match o.spar.as_str() {
            "strips" => {
                num(ui, tx.t("wg.stripW"), &mut o.strip[0], 1.0, 50.0, 0.1, "mm");
                num(ui, tx.t("wg.stripH"), &mut o.strip[1], 0.5, 50.0, 0.1, "mm");
            }
            "tube" => {
                num(ui, tx.t("wg.tube"), &mut o.tube, 1.0, 100.0, 0.1, "mm");
            }
            _ => {}
        }
        if o.spar != "none" {
            num(ui, tx.t("wg.at"), &mut o.at, 10.0, 90.0, 1.0, "%");
            check(ui, tx.t("wg.second"), &mut o.second);
            if o.second {
                num(ui, tx.t("wg.at2"), &mut o.at2, 10.0, 90.0, 1.0, "%");
            }
        }
        super::form::card(ui, tx, "holes");
        pick(ui, tx, "wg-holes", tx.t("wg.holes"), &mut o.holes, &HOLES, "wg.holes.");
        if o.holes != "none" {
            num(ui, tx.t("wg.web"), &mut o.web, 1.0, 30.0, 0.5, "mm");
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("wg.t"), &mut o.t, 0.5, 20.0, 0.1, "mm");
        num(ui, tx.t("sw.play"), &mut o.play, 0.0, 2.0, 0.05, "mm");
        if c.mode == "mill" {
            let mut tool = o.tool(c);
            if num(ui, tx.t("joint.tool"), &mut tool, 0.0, 20.0, 0.1, "mm") {
                o.tool = Some(tool);
            }
        }
        hint(ui, tx.t("wg.fitHint"));
        super::form::card(ui, tx, "options");
        num(ui, tx.t("wg.le"), &mut o.le, 0.0, 200.0, 0.5, "mm");
        num(ui, tx.t("wg.te"), &mut o.te, 0.0, 200.0, 0.5, "mm");
        num(ui, tx.t("wg.skin"), &mut o.skin, 0.0, 10.0, 0.1, "mm");
        check(ui, tx.t("wg.feet"), &mut o.feet);
        check(ui, tx.t("sw.numbers"), &mut o.numbers);
        hint(ui, tx.t("wg.feetHint"));
    }
    fn has3d(&self) -> bool {
        true
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: -0.7, elev: 0.5, ..Default::default() }
    }
    fn hint3d(&self) -> &'static str {
        "wg.view.hint"
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        // Dogbones sieht man in der Ansicht nicht
        let s = WingOptions { tool: 0.0, ..self.o.calc(c) };
        Some((panels_of(&wing(&s).unwrap_or_default(), s.t), s.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let s = o.calc(c);
        let Ok(w) = wing(&s) else { return Out::default() };
        let f = |v: f64| to_fixed(v, 1);
        let n = |v: usize| v.to_string();
        let mut warn = vec![];
        if o.foil == "file" && o.dat.is_empty() {
            warn.push(tx.t("wg.warnFile"));
        }
        if w.ribs.len() < s.n {
            warn.push(tx.tv("wg.warnGone", &[("n", n(s.n - w.ribs.len()))]));
        }
        if w.ribs.is_empty() {
            return Out { warn, ..Default::default() };
        }
        let digits = s.n.to_string().len();
        let must_turn = |w: f64, h: f64| (w > c.bed[0] || h > c.bed[1]) && h <= c.bed[0] && w <= c.bed[1];
        let mut list: Vec<(Vec<Line>, (f64, f64), String)> = vec![];
        for _ in 0..if o.pair { 2 } else { 1 } {
            for r in &w.ribs {
                let mut lines = area_lines(&r.area, [0.0, 0.0]);
                lines.extend(r.score.iter().map(|l| Line::open(l.to_vec(), "mark")));
                lines.extend(number(r, digits));
                let b = span(&r.area);
                let (lines, size) = upright_if_needed(lines, b, must_turn(b[2] - b[0], b[3] - b[1]));
                list.push((lines, size, format!("{} {}", tx.t("wg.rib"), r.no + 1)));
            }
            for (i, q) in w.spars.iter().enumerate() {
                let b = span(&q.area);
                let (lines, size) = upright_if_needed(area_lines(&q.area, [0.0, 0.0]), b, must_turn(b[2] - b[0], b[3] - b[1]));
                list.push((lines, size, if w.spars.len() > 1 { format!("{} {}", tx.t("wg.board"), i + 1) } else { tx.t("wg.board") }));
            }
        }
        let sizes: Vec<(f64, f64)> = list.iter().map(|q| q.1).collect();
        let (at, beds) = beds_side_by_side(&sizes, c.bed);
        let parts: Vec<Part> = list
            .into_iter()
            .zip(&at)
            .map(|((lines, _, label), d)| Part { lines: lines.into_iter().map(|l| Line { pts: l.pts.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), ..l }).collect(), label })
            .collect();

        let tall = w.ribs.iter().map(|r| r.height).fold(0.0, f64::max);
        let info = vec![tx.tv("wg.info", &[("n", n(w.ribs.len())), ("g", f(w.gap)), ("a", f(o.root)), ("b", f(o.tip)), ("h", f(tall))])];
        // zu wenig Holz am Holm: die erste Rippe nennen, bei der es eng wird
        if s.spar != "none" {
            if let Some(r) = w.ribs.iter().find(|r| r.left < MIN_LEFT) {
                warn.push(tx.tv("wg.warnLeft", &[("i", n(r.no + 1)), ("w", f(r.left.max(0.0)))]));
            }
            let close = (o.at - o.at2).abs() / 100.0 * o.root.min(o.tip) - match s.spar.as_str() {
                "strips" => o.strip[0],
                "tube" => o.tube,
                _ => o.t,
            };
            if o.second && close < 2.0 * o.web.max(MIN_LEFT) {
                warn.push(tx.t("wg.warnClose"));
            }
        }
        if let Some(r) = w.ribs.iter().find(|r| r.tail < MIN_TAIL) {
            warn.push(tx.tv("wg.warnTail", &[("i", n(r.no + 1)), ("w", f(r.tail))]));
        }
        if s.tool > 0.0 {
            let slot = match s.spar.as_str() {
                "board" => o.t + o.play,
                "strips" => o.strip[0] + o.play,
                "tube" => o.tube + o.play,
                _ => f64::MAX,
            };
            if s.tool > slot {
                warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(slot, 2))]));
            }
            // Löcher, in die der Fräser nicht hineinpasst (das Rohr-Loch ist oben schon geprüft)
            let all: Vec<f64> = w.ribs.iter().flat_map(|r| r.area.iter().flat_map(|p| &p[1..])).map(|h| { let b = span(&vec![vec![h.clone()]]); (b[2] - b[0]).min(b[3] - b[1]) }).collect();
            let small = all.iter().filter(|d| **d < s.tool - 1e-6).count();
            if small > 0 && s.holes != "none" {
                warn.push(tx.tv("vent.warnFit", &[("tool", to_fixed(s.tool, 2)), ("n", n(small)), ("all", n(all.len()))]));
            }
        }
        let over = sizes.iter().filter(|q| q.0 > c.bed[0] + 1e-6 || q.1 > c.bed[1] + 1e-6).count();
        if over > 0 {
            warn.push(tx.tv("wg.warnBig", &[("n", n(over))]));
        } else if beds > 1 {
            warn.push(tx.tv("sw.warn.bed", &[("n", n(beds))]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("wg.done", &[("n", n(parts.len()))]), parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx<'a>(tx: &'a Texts, mode: &'a str, tool: Option<f64>) -> Ctx<'a> {
        Ctx { tx, bed: [300.0, 300.0], mode, tool_d: tool }
    }

    #[test]
    fn defaults_fit_the_bed_and_carry_numbers() {
        let tx = Texts::new("en");
        let mut g = WingRibs::default();
        let o = g.build(&ctx(&tx, "laser", None));
        assert!(o.warn.is_empty() && o.parts.len() == 7, "{:?} {}", o.warn, o.parts.len());
        assert_eq!((o.parts[0].label.as_str(), o.parts[6].label.as_str()), ("Rib 1", "Spar"));
        for p in &o.parts {
            assert_eq!(p.lines.iter().filter(|l| l.mode == "outside").count(), 1, "{}", p.label);
            assert!(p.lines.iter().flat_map(|l| &l.pts).all(|q| q[0] >= -1e-6 && q[1] >= -1e-6 && q[0] <= 300.0 && q[1] <= 300.0));
        }
        assert!(o.parts[..6].iter().all(|p| p.lines.iter().any(|l| l.mode == "engrave")));
        g.o.pair = true;
        g.o.feet = true;
        let o = g.build(&ctx(&tx, "laser", None));
        assert_eq!(o.parts.len(), 14);
        assert_eq!(o.parts[0].lines.iter().filter(|l| l.mode == "mark").count(), 2);
    }

    /// Rippen und Bretter liegen in der Ansicht so, dass die Schlitze ineinander stehen
    #[test]
    fn view_puts_boards_into_the_slots() {
        let tx = Texts::new("en");
        let mut g = WingRibs::default();
        g.o.second = true;
        let (v, t) = g.panels3d(&ctx(&tx, "laser", None)).unwrap();
        let v = v.as_array().unwrap();
        assert_eq!((v.len(), t), (8, 3.0));
        let at = |p: &Value, k: &str| -> Vec<f64> { p["at"][k].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect() };
        for s in &v[6..] {
            let (o, u, n) = (at(s, "o"), at(s, "u"), at(s, "n"));
            // u × v = n
            assert!((u[1] - n[0]).abs() < 1e-9 && (-u[0] - n[1]).abs() < 1e-9 && (u[0] * u[0] + u[1] * u[1] - 1.0).abs() < 1e-9);
            assert!((o[1] - t / 2.0 * u[0] - if s == &v[6] { 48.0 } else { 112.0 }).abs() < 0.3, "{o:?}");
        }
    }

    #[test]
    fn view_shows_bought_strips_and_tubes() {
        let tx = Texts::new("en");
        for (set, rods) in [(r#"{"spar":"strips"}"#, 2), (r#"{"spar":"strips","second":true}"#, 4), (r#"{"spar":"tube"}"#, 1), (r#"{"spar":"none"}"#, 0)] {
            let mut g = WingRibs::default();
            g.load(set);
            let (v, t) = g.panels3d(&ctx(&tx, "laser", None)).unwrap();
            let v = v.as_array().unwrap();
            assert_eq!(v.len(), 6 + rods, "{set}");
            assert!(v[6..].iter().all(|p| (p["at"]["n"][0].as_f64().unwrap() * t - 280.0).abs() < 1e-6), "{set}");
        }
    }

    #[test]
    fn warnings_name_the_rib_and_the_size() {
        let tx = Texts::new("en");
        let has = |set: &str, tool: Option<f64>, key: &str| {
            let mut g = WingRibs::default();
            g.load(set);
            let w = g.build(&ctx(&tx, if tool.is_some() { "mill" } else { "laser" }, tool)).warn;
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(w.iter().any(|w| w.starts_with(&start)), "{set}: {w:?}");
        };
        has(r#"{"spar":"tube","tube":18}"#, None, "wg.warnLeft");
        has(r#"{"te":0}"#, None, "wg.warnTail");
        has(r#"{"skin":9,"foil":"0009"}"#, None, "wg.warnGone");
        has(r#"{"second":true,"at2":33}"#, None, "wg.warnClose");
        has(r#"{"span":600}"#, None, "wg.warnBig");
        has(r#"{"foil":"file"}"#, None, "wg.warnFile");
        has("{}", Some(6.0), "sw.warn.tool");
        has("{}", Some(8.0), "vent.warnFit");
        let mut g = WingRibs::default();
        assert!(g.build(&ctx(&tx, "mill", Some(2.0))).warn.is_empty());
        // von Hand eingetragen zählt mehr als der eingestellte Fräser
        g.o.tool = Some(0.0);
        assert!(g.build(&ctx(&tx, "mill", Some(6.0))).warn.is_empty());
    }

    #[test]
    fn a_profile_file_stays_in_the_project() {
        let tx = Texts::new("en");
        let mut g = WingRibs::default();
        g.o.foil = "file".into();
        let text = format!("Test 4415\n{}", naca(4.0, 40.0, 15.0, 700).iter().map(|q| format!("{:.7} {:.7}\n", q[0], q[1])).collect::<String>());
        g.take_file(parse_dat(&text), "x".into());
        assert!(!g.bad && g.o.dat_name == "Test 4415" && (40..=MAX_POINTS).contains(&g.o.dat.len()), "{}", g.o.dat.len());
        let o = g.build(&ctx(&tx, "laser", None));
        // 15 % von 160 mm
        assert!(o.warn.is_empty() && (o.info[0].contains("24.0") || o.info[0].contains("23.9")), "{:?} {:?}", o.warn, o.info);
        let mut h = WingRibs::default();
        h.load(&g.save());
        assert_eq!(h.o, g.o);
        // keine Profildatei: Hinweis, das alte Profil bleibt
        g.take_file(parse_dat("hello\nworld"), "y".into());
        assert!(g.bad && g.o.dat_name == "Test 4415");
        // kaputte Werte im Projekt
        h.load(r#"{"foil":"file","dat":[[0,0],[1,"x"]],"n":1e9,"root":-4,"tool":999}"#);
        assert!(h.o.dat.is_empty() && h.o.n == 6.0 && h.o.root == 160.0 && h.o.tool.is_none());
    }
}
