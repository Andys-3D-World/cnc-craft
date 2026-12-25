//! LAMELLEN-WAND – Fenster zur Rechnung `slat_wall()` aus core/src/slatwall.rs: Größe, Form, Muster, Lamellen,
//! Rückwand (Platte, Leisten oder ohne), Teilung nach dem Bett. Aufs Bett: erst die Lamellen in Reihen, dann die Rückwand;
//! mit „Was einfügen“ getrennt, weil beide oft aus verschieden dickem Material sind. 3D-Ansicht: die fertige Wand.
use super::boxkit::{area_lines, hint};
use super::{check, num, pick, take_bool, take_enum, take_num_clamped, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::jsmath::to_fixed;
use crate::polyclip::Multi;
use crate::slatpic::Tones;
use crate::slatwall::{THIN, auto_split, slat_wall, SlatOptions, SlatWall, BACKS, MAX_SPLIT, PATTERNS, SHAPES};
use crate::slotparts::layout_parts;
use eframe::egui;
use serde_json::{json, Value};

const DIRS: [&str; 2] = ["up", "flat"];
const SPLITS: [&str; 2] = ["auto", "own"];
const ONLY: [&str; 3] = ["all", "slats", "back"];
/// Abstand der Teile auf dem Bett
pub(super) const GAP: f64 = 6.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub w: f64,
    pub h: f64,
    pub shape: String,
    pub pattern: String,
    pub waves: f64,
    pub shift: f64,
    pub seed: f64,
    pub invert: bool,
    /// Anzahl Bergketten (nur bei `pattern` = mountains)
    pub ranges: f64,
    /// eigenes Motiv (nur bei `pattern` = image), Größe in % der Wand, weiche Übergänge in mm
    pub pic: Tones,
    pub pic_size: f64,
    pub soft: f64,
    pub dir: String,
    pub n: f64,
    pub d_min: f64,
    pub d_max: f64,
    pub back: String,
    pub inset: f64,
    pub rails: f64,
    pub rail_w: f64,
    pub screw: f64,
    pub t: f64,
    pub tb: f64,
    pub play: f64,
    /// Fräser-Ø: None = der des Betts
    pub tool: Option<f64>,
    pub bones: bool,
    pub split: String,
    pub cols: f64,
    pub rows: f64,
    pub only: String,
    pub numbers: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            w: 600.0,
            h: 600.0,
            shape: "rect".into(),
            pattern: "wave".into(),
            waves: 1.5,
            shift: 1.0,
            seed: 1.0,
            invert: false,
            ranges: 4.0,
            pic: Tones::default(),
            pic_size: 90.0,
            soft: 15.0,
            dir: "up".into(),
            n: 24.0,
            d_min: 20.0,
            d_max: 60.0,
            back: "plate".into(),
            inset: 10.0,
            rails: 2.0,
            rail_w: 60.0,
            screw: 4.0,
            t: 6.0,
            tb: 6.0,
            play: 0.1,
            tool: None,
            bones: true,
            split: "auto".into(),
            cols: 1.0,
            rows: 1.0,
            only: "all".into(),
            numbers: true,
        }
    }
}

#[derive(Default)]
pub struct SlatWallGen {
    pub o: Opts,
    /// warum die letzte Datei nicht ging
    fail: String,
}

fn bed_tool(c: &Ctx) -> f64 {
    if c.mode == "mill" { c.tool_d.filter(|d| *d > 0.0).unwrap_or(0.0) } else { 0.0 }
}

impl Opts {
    /// Werte für die Rechnung; zweiter Wert: die Teilung passt aufs Bett (bei eigener Teilung immer ja)
    fn calc(&self, c: &Ctx) -> (SlatOptions, bool) {
        let mut s = SlatOptions {
            w: self.w,
            h: self.h,
            shape: self.shape.clone(),
            upright: self.dir != "flat",
            n: self.n.round().clamp(2.0, 200.0) as usize,
            t: self.t,
            tb: self.tb,
            d_min: self.d_min,
            d_max: self.d_max,
            pattern: self.pattern.clone(),
            waves: self.waves,
            shift: self.shift,
            seed: self.seed.max(0.0) as u32,
            invert: self.invert,
            ranges: self.ranges as u32,
            pic: if self.pattern == "image" { self.pic.clone() } else { Tones::default() },
            pic_size: self.pic_size / 100.0,
            soft: self.soft,
            back: self.back.clone(),
            rail_w: self.rail_w,
            rails: self.rails.round().max(1.0) as usize,
            inset: self.inset,
            play: self.play,
            tool: self.tool.unwrap_or(bed_tool(c)),
            bones: self.bones,
            screw: self.screw,
            cols: self.cols.round().max(1.0) as usize,
            rows: self.rows.round().max(1.0) as usize,
            max_len: c.bed[0].max(c.bed[1]) - 2.0,
        };
        let mut fits = true;
        if self.split != "own" {
            let found = auto_split(&s, c.bed);
            fits = found.is_some();
            (s.cols, s.rows) = found.unwrap_or((1, 1));
        }
        (s, fits)
    }
    /// gibt es in diesem Muster eine Anzahl, einen Versatz, einen Startwert?
    fn has_waves(&self) -> bool {
        !matches!(self.pattern.as_str(), "dome" | "heart" | "image" | "mountains")
    }
    fn has_shift(&self) -> bool {
        matches!(self.pattern.as_str(), "wave" | "dunes" | "zigzag")
    }
    fn has_seed(&self) -> bool {
        matches!(self.pattern.as_str(), "random" | "mountains")
    }
    fn railed(&self) -> bool {
        self.back == "rails" && self.shape == "rect"
    }
}

impl SlatWallGen {
    fn pick_file(&mut self, tx: &crate::texts::Texts) {
        let kinds: Vec<&str> = crate::import::IMAGE.iter().chain(&crate::import::VECTOR).copied().filter(|e| *e != "avif").collect();
        let exts = crate::import::dialog_exts(&kinds);
        let list: Vec<&str> = exts.iter().map(String::as_str).collect();
        let Some(p) = crate::filedlg::FileDialog::new().add_filter("", &list).pick_file() else { return };
        let ok = std::fs::metadata(&p).is_ok_and(|m| m.len() <= crate::import::MAX_FILE);
        let bytes = ok.then(|| std::fs::read(&p).ok()).flatten().unwrap_or_default();
        self.take_file(&p.file_name().unwrap_or_default().to_string_lossy(), &bytes, tx);
    }
    /// Zeichnung: ihre geschlossenen Formen; sonst ein Bild. Geht es nicht, bleibt das alte Motiv
    fn take_file(&mut self, name: &str, bytes: &[u8], tx: &crate::texts::Texts) {
        let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
        let got = if crate::import::VECTOR.contains(&ext.as_str()) {
            crate::import::read_for_reimport(tx, "slats", name, bytes, &mut 1).and_then(|(shapes, _)| Tones::from_rings(&rings_of(&shapes)).ok_or_else(|| tx.t("sw.errShapes")))
        } else {
            crate::picture::decode(bytes).map_err(|f| f.text(tx)).and_then(|i| Tones::from_rgba(i.w as usize, i.h as usize, &i.px).ok_or_else(|| tx.t("sw.errFlat")))
        };
        match got {
            Ok(t) => {
                self.o.pic = t;
                self.fail.clear();
            }
            Err(e) => self.fail = e,
        }
    }
}

/// geschlossene Formen als Ringe (Kreise aus vielen Punkten)
fn rings_of(shapes: &[Value]) -> Vec<Vec<XY>> {
    shapes.iter().filter_map(crate::tabtool::outline).map(|r| r.iter().map(|q| [q.x, q.y]).collect()).collect()
}

/// Stück-Name: Reihe als Buchstabe (A = unten bzw. links), nur wenn es mehrere gibt
fn slat_name(no: usize, row: usize, many: bool) -> String {
    let l = (b'A' + (row % 26) as u8) as char;
    if many { format!("{}{l}", no + 1) } else { (no + 1).to_string() }
}

/// Nummer in Einzellinien-Schrift, klein an der Hinterkante der Lamelle
fn number(text: &str, tb: f64, d_min: f64, len: f64) -> Vec<Line> {
    let h = (d_min * 0.5).min(5.0);
    if h < 2.0 {
        return vec![];
    }
    let t = crate::singleline::trace(&crate::singleline::TextParams { text: text.into(), height_mm: h, italic: false, align: String::new(), line_spacing: 120.0, letter_spacing: 0.0, width_mm: 0.0 });
    if t.width > len - 10.0 {
        return vec![];
    }
    let d = [5.0, tb + (d_min - h) / 2.0];
    t.loops.iter().zip(&t.closed).filter(|(l, _)| l.len() > 1).map(|(l, c)| Line { pts: l.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), closed: *c, mode: "engrave" }).collect()
}

pub(super) fn span(m: &Multi) -> [f64; 4] {
    m.iter().flatten().flatten().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
}

/// Teile bei 0,0; liegt eins nur gedreht auf dem Bett, wird es um 90° gedreht
pub(super) fn upright_if_needed(lines: Vec<Line>, b: [f64; 4], turn: bool) -> (Vec<Line>, (f64, f64)) {
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let f = |q: &XY| if turn { [b[3] - q[1], q[0] - b[0]] } else { [q[0] - b[0], q[1] - b[1]] };
    let lines = lines.into_iter().map(|l| Line { pts: l.pts.iter().map(f).collect(), ..l }).collect();
    (lines, if turn { (h, w) } else { (w, h) })
}

/// Reihe für Reihe; was unten nicht mehr aufs Bett passt, kommt in eine neue Spalte daneben. Jede Spalte ist ein volles
/// Bett; ist ein Teil breiter als das Bett, rückt die nächste Spalte entsprechend weiter. Zweiter Wert: Anzahl der Spalten
pub(super) fn beds_side_by_side(sizes: &[(f64, f64)], bed: XY) -> (Vec<XY>, usize) {
    let (mut at, ..) = layout_parts(sizes, bed[0], GAP);
    let (mut k, mut i, mut top) = (0, 0, 0.0);
    // Überstand zu breiter Teile: in dieser Spalte und in allen davor
    let (mut over, mut extra) = (0.0_f64, 0.0_f64);
    while i < at.len() {
        let y = at[i][1];
        let end = i + at[i..].iter().take_while(|q| q[1] == y).count();
        let h = sizes[i..end].iter().map(|s| s.1).fold(0.0, f64::max);
        if y > top && y - top + h > bed[1] + 1e-6 {
            k += 1;
            top = y;
            extra += over;
            over = 0.0;
        }
        for (q, s) in at[i..end].iter_mut().zip(&sizes[i..end]) {
            over = over.max(q[0] + s.0 - bed[0]);
            *q = [q[0] + k as f64 * (bed[0] + 4.0 * GAP) + extra, y - top];
        }
        i = end;
    }
    (at, k + 1)
}

fn pj(r: &[XY]) -> Value {
    let n = if r.len() > 1 && r[0] == r[r.len() - 1] { r.len() - 1 } else { r.len() };
    Value::Array(r[..n].iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect())
}

/// fertige Wand in 3D: Rückwand hinten (y = 0 … −tb), Lamellen davor
pub fn panels_of(r: &SlatWall, o: &SlatOptions) -> Value {
    let mut out = Vec::new();
    let mut put = |name: &str, area: &Multi, at: Value| {
        for poly in area {
            let Some(outer) = poly.first() else { continue };
            out.push(json!({ "name": name, "pts": pj(outer), "holes": poly[1..].iter().map(|h| pj(h)).collect::<Vec<_>>(), "at": at }));
        }
    };
    // alle Platten werden mit der Dicke der Lamellen gezeichnet; die Rückwand bekommt ihre über die Länge von n
    let k = o.tb / o.t;
    for b in &r.backs {
        put(if r.back == "rails" { "wallRail" } else { "wallPlate" }, &b.area, json!({ "o": [0.0, 0.0, 0.0], "u": [1, 0, 0], "v": [0, 0, 1], "n": [0.0, -k, 0.0] }));
    }
    for s in &r.slats {
        let at = if o.upright {
            json!({ "o": [s.a - o.t / 2.0, 0.0, s.l0], "u": [0, 0, 1], "v": [0, -1, 0], "n": [1, 0, 0] })
        } else {
            json!({ "o": [s.l0, 0.0, s.a - o.t / 2.0], "u": [1, 0, 0], "v": [0, -1, 0], "n": [0, 0, 1] })
        };
        put("wallSlat", &s.area, at);
    }
    Value::Array(out)
}

impl Generator for SlatWallGen {
    fn look(&self, c: &Ctx, out: &Out) -> super::look::Look {
        // Rückwand dunkler als die Lamellen
        use super::look::*;
        let slat = c.tx.t("sw.slat");
        Look::wood().with_parts(by_label(out, |l| Paint::wood().fill(if l.starts_with(&slat) { WOOD } else { WOOD_DARK }, WOOD_EDGE)))
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn key(&self) -> &'static str {
        "slatWall"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_slat_wall"
    }
    fn title_key(&self) -> &'static str {
        "sw.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("sw.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        self.o = Opts::default();
        let o = &mut self.o;
        take_num_clamped(&s, "w", &mut o.w, 100.0, 5000.0, true);
        take_num_clamped(&s, "h", &mut o.h, 100.0, 5000.0, true);
        take_enum(&s, "shape", &mut o.shape, &SHAPES);
        take_enum(&s, "pattern", &mut o.pattern, &PATTERNS);
        take_num_clamped(&s, "waves", &mut o.waves, 0.5, 10.0, true);
        take_num_clamped(&s, "shift", &mut o.shift, -5.0, 5.0, false);
        // darf auch negativ sein, das lässt die Hilfe oben nicht durch
        if let Some(x) = s["shift"].as_f64().filter(|x| *x < 0.0) {
            o.shift = x.max(-5.0);
        }
        take_num_clamped(&s, "seed", &mut o.seed, 1.0, 99999.0, true);
        take_bool(&s, "invert", &mut o.invert);
        if o.pattern == "image" {
            o.pic = s["slatPic"].as_str().and_then(Tones::parse).unwrap_or_default();
        }
        take_num_clamped(&s, "ranges", &mut o.ranges, 2.0, 8.0, true);
        take_num_clamped(&s, "picSize", &mut o.pic_size, 20.0, 400.0, true);
        take_num_clamped(&s, "soft", &mut o.soft, 3.0, 100.0, true);
        take_enum(&s, "dir", &mut o.dir, &DIRS);
        take_num_clamped(&s, "n", &mut o.n, 2.0, 200.0, true);
        take_num_clamped(&s, "dMin", &mut o.d_min, 5.0, 500.0, true);
        take_num_clamped(&s, "dMax", &mut o.d_max, 5.0, 500.0, true);
        take_enum(&s, "back", &mut o.back, &BACKS);
        take_num_clamped(&s, "inset", &mut o.inset, 0.0, 100.0, false);
        take_num_clamped(&s, "rails", &mut o.rails, 1.0, 6.0, true);
        take_num_clamped(&s, "railW", &mut o.rail_w, 30.0, 300.0, true);
        take_num_clamped(&s, "screw", &mut o.screw, 0.0, 12.0, false);
        take_num_clamped(&s, "t", &mut o.t, 1.0, 40.0, true);
        take_num_clamped(&s, "tb", &mut o.tb, 1.0, 40.0, true);
        take_num_clamped(&s, "play", &mut o.play, 0.0, 2.0, false);
        if let Some(d) = s["tool"].as_f64().filter(|d| (0.0..=50.0).contains(d)) {
            o.tool = Some(d);
        }
        take_bool(&s, "bones", &mut o.bones);
        take_enum(&s, "split", &mut o.split, &SPLITS);
        take_num_clamped(&s, "cols", &mut o.cols, 1.0, MAX_SPLIT as f64, true);
        take_num_clamped(&s, "rows", &mut o.rows, 1.0, MAX_SPLIT as f64, true);
        take_enum(&s, "only", &mut o.only, &ONLY);
        take_bool(&s, "numbers", &mut o.numbers);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut v = json!({
            "w": o.w, "h": o.h, "shape": o.shape, "pattern": o.pattern, "waves": o.waves, "shift": o.shift, "seed": o.seed, "invert": o.invert,
            "dir": o.dir, "n": o.n, "dMin": o.d_min, "dMax": o.d_max, "back": o.back, "inset": o.inset, "rails": o.rails, "railW": o.rail_w,
            "screw": o.screw, "t": o.t, "tb": o.tb, "play": o.play, "tool": o.tool, "bones": o.bones, "split": o.split, "cols": o.cols,
            "rows": o.rows, "only": o.only, "numbers": o.numbers,
        });
        // nur wo es gebraucht wird: jede Form auf dem Bett trägt die Einstellungen (genedit.rs)
        if o.pattern == "mountains" {
            v["ranges"] = o.ranges.into();
        }
        if o.pattern == "image" {
            v["picSize"] = o.pic_size.into();
            v["soft"] = o.soft.into();
            if !o.pic.is_empty() {
                v["slatPic"] = o.pic.text().into();
            }
        }
        v.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        let mut load = false;
        let o = &mut self.o;
        super::form::card(ui, tx, "pattern");
        pick(ui, tx, "sw-pattern", tx.t("sw.pattern"), &mut o.pattern, &PATTERNS, "sw.pat.");
        if o.pattern == "image" {
            load = super::form::wide(ui, "sw-load", |ui| ui.button(tx.t("sw.load")).on_hover_text(tx.t("sw.loadTip")).clicked());
            if !self.fail.is_empty() {
                super::form::note(ui, self.fail.clone(), crate::theme::WARNING, true);
            } else {
                hint(ui, tx.t(if o.pic.is_empty() { "sw.noPic" } else { "sw.picHint" }));
            }
            num(ui, tx.t("sw.picSize"), &mut o.pic_size, 20.0, 400.0, 1.0, "%");
            num(ui, tx.t("sw.soft"), &mut o.soft, 3.0, 100.0, 1.0, "mm");
        }
        if o.pattern == "mountains" {
            num(ui, tx.t("sw.ranges"), &mut o.ranges, 2.0, 8.0, 1.0, "");
        }
        if o.has_waves() {
            num(ui, tx.t("sw.waves"), &mut o.waves, 0.5, 10.0, 0.1, "");
        }
        if o.has_shift() {
            num(ui, tx.t("sw.shift"), &mut o.shift, -5.0, 5.0, 0.1, "");
        }
        if o.has_seed() {
            ui.label(tx.t("sw.seed"));
            super::form::right(ui, |ui| {
                if ui.button(tx.t("sw.dice")).clicked() {
                    o.seed = super::random_seed();
                }
            });
            ui.end_row();
        }
        check(ui, tx.t("sw.invert"), &mut o.invert);
        super::form::card(ui, tx, "size");
        pick(ui, tx, "sw-shape", tx.t("sw.shape"), &mut o.shape, &SHAPES, "sw.shape.");
        num(ui, tx.t("sw.w"), &mut o.w, 100.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("sw.h"), &mut o.h, 100.0, 5000.0, 1.0, "mm");
        super::form::card(ui, tx, "slats");
        pick(ui, tx, "sw-dir", tx.t("sw.dir"), &mut o.dir, &DIRS, "sw.dir.");
        num(ui, tx.t("sw.n"), &mut o.n, 2.0, 200.0, 1.0, "");
        num(ui, tx.t("sw.dMin"), &mut o.d_min, 5.0, 500.0, 1.0, "mm");
        num(ui, tx.t("sw.dMax"), &mut o.d_max, 5.0, 500.0, 1.0, "mm");
        check(ui, tx.t("sw.numbers"), &mut o.numbers);
        super::form::card(ui, tx, "wallback");
        pick(ui, tx, "sw-back", tx.t("sw.back"), &mut o.back, &BACKS, "sw.back.");
        if o.back == "rails" && !o.railed() {
            hint(ui, tx.t("sw.railsRound"));
        }
        if o.back != "none" {
            if o.railed() {
                num(ui, tx.t("sw.rails"), &mut o.rails, 1.0, 6.0, 1.0, "");
                // „je Feld“ sagt noch nicht, wie viele es auf der ganzen Wand sind
                let s = o.calc(c).0;
                let fields = if s.upright { s.rows } else { s.cols };
                if fields > 1 {
                    hint(ui, tx.tv(if s.upright { "sw.railsAll" } else { "sw.railsAllFlat" }, &[("n", (fields * s.rails).to_string()), ("f", fields.to_string())]));
                }
                num(ui, tx.t("sw.railW"), &mut o.rail_w, 30.0, 300.0, 1.0, "mm");
            }
            num(ui, tx.t("sw.inset"), &mut o.inset, 0.0, 100.0, 1.0, "mm");
            num(ui, tx.t("sw.screw"), &mut o.screw, 0.0, 12.0, 0.5, "mm");
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("sw.t"), &mut o.t, 1.0, 40.0, 0.1, "mm");
        if o.back != "none" {
            num(ui, tx.t("sw.tb"), &mut o.tb, 1.0, 40.0, 0.1, "mm");
            num(ui, tx.t("sw.play"), &mut o.play, 0.0, 2.0, 0.05, "mm");
            if c.mode == "mill" {
                let mut tool = o.tool.unwrap_or(bed_tool(c));
                if num(ui, tx.t("joint.tool"), &mut tool, 0.0, 50.0, 0.1, "mm") {
                    o.tool = Some(tool);
                }
                check(ui, tx.t("sw.bones"), &mut o.bones);
            }
            hint(ui, tx.t("sw.fitHint"));
        }
        super::form::card(ui, tx, "wallsplit");
        pick(ui, tx, "sw-split", tx.t("sw.split"), &mut o.split, &SPLITS, "sw.split.");
        if o.split == "own" {
            num(ui, tx.t("sw.cols"), &mut o.cols, 1.0, MAX_SPLIT as f64, 1.0, "");
            num(ui, tx.t("sw.rows"), &mut o.rows, 1.0, MAX_SPLIT as f64, 1.0, "");
        }
        if o.back != "none" {
            pick(ui, tx, "sw-only", tx.t("sw.only"), &mut o.only, &ONLY, "sw.only.");
            hint(ui, tx.t("sw.onlyHint"));
        }
        if load {
            self.pick_file(tx);
        }
    }
    fn has3d(&self) -> bool {
        true
    }
    fn cam3d(&self) -> super::box3d::Cam {
        // von rechts vorne: so liegen die Seiten der Lamellen im Licht
        super::box3d::Cam { yaw: 0.6, elev: 0.45, ..Default::default() }
    }
    fn hint3d(&self) -> &'static str {
        "sw.view.hint"
    }
    fn cache_key(&self) -> String {
        self.save()
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        // gröber als der Schnitt und ohne Dogbones: man sieht sie nicht, und das Drehen bleibt flüssig
        let (mut s, _) = self.o.calc(c);
        s.bones = false;
        let r = slat_wall(&s, 0.4).unwrap_or_default();
        Some((panels_of(&r, &s), s.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let (s, fits) = o.calc(c);
        let Ok(r) = slat_wall(&s, 0.03) else { return Out::default() };
        let f = |v: f64| to_fixed(v, 1);
        let along = if s.upright { s.rows } else { s.cols };
        let back_on = r.back != "none";
        let (slats_on, backs_on) = (o.only != "back" || !back_on, o.only != "slats" && back_on);

        // (Linien, Maße, Name): erst die Lamellen, dann die Rückwand
        let mut list: Vec<(Vec<Line>, (f64, f64), String)> = Vec::new();
        let must_turn = |w: f64, h: f64| (w > c.bed[0] || h > c.bed[1]) && h <= c.bed[0] && w <= c.bed[1];
        let slat = tx.t("sw.slat");
        if slats_on {
            let longest = r.slats.iter().map(|q| q.len).fold(0.0, f64::max);
            let turn = must_turn(longest, s.d_max.max(s.d_min) + s.tb);
            let tb = if back_on { s.tb } else { 0.0 };
            for q in &r.slats {
                let name = slat_name(q.no, q.row, along > 1);
                let mut lines = area_lines(&q.area, [0.0, 0.0]);
                if o.numbers {
                    lines.extend(number(&name, tb, s.d_min.min(s.d_max), q.len));
                }
                let (lines, size) = upright_if_needed(lines, span(&q.area), turn);
                list.push((lines, size, format!("{slat} {name}")));
            }
        }
        if backs_on {
            let what = tx.t(if r.back == "rails" { "sw.rail" } else { "sw.plate" });
            for (i, b) in r.backs.iter().enumerate() {
                let q = span(&b.area);
                let (lines, size) = upright_if_needed(area_lines(&b.area, [0.0, 0.0]), q, must_turn(q[2] - q[0], q[3] - q[1]));
                list.push((lines, size, if r.backs.len() > 1 { format!("{what} {}", i + 1) } else { what.clone() }));
            }
        }
        let sizes: Vec<(f64, f64)> = list.iter().map(|q| q.1).collect();
        let (at, beds) = beds_side_by_side(&sizes, c.bed);
        let parts: Vec<Part> = list
            .into_iter()
            .zip(&at)
            .map(|((lines, _, label), d)| Part { lines: lines.into_iter().map(|l| Line { pts: l.pts.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), ..l }).collect(), label })
            .collect();

        let n = |v: usize| v.to_string();
        let mut info = vec![tx.tv("sw.info", &[("n", n(r.slats.len())), ("b", n(r.backs.len())), ("g", f(r.gap)), ("d", f(s.d_max.max(s.d_min) + if back_on { s.tb } else { 0.0 }))])];
        if s.cols * s.rows > 1 {
            info.push(tx.tv("sw.splitInfo", &[("c", n(s.cols)), ("r", n(s.rows))]));
        }
        info.push(tx.t(match (s.upright, along > 1) {
            (true, false) => "sw.order",
            (true, true) => "sw.orderRows",
            (false, false) => "sw.orderFlat",
            (false, true) => "sw.orderFlatRows",
        }));
        let mut warn = Vec::new();
        if o.pattern == "image" && o.pic.is_empty() {
            warn.push(tx.t("sw.noPic"));
        }
        if o.d_min > o.d_max {
            warn.push(tx.t("sw.warn.depth"));
        }
        if r.fin > 2.0 * THIN {
            warn.push(tx.tv("sw.warn.fin", &[("h", n(r.fin.round() as usize)), ("b", n(THIN as usize))]));
        }
        if r.left > 3.0 {
            warn.push(tx.tv("sw.warn.left", &[("h", n(r.left.round() as usize)), ("d", f(s.tool))]));
        }
        if r.gap < 1.0 {
            warn.push(tx.tv("sw.warn.gap", &[("g", f(r.gap.max(0.0)))]));
        } else if back_on && r.gap - s.play < s.tb.min(3.0) {
            // so schmal ist der Steg zwischen zwei Schlitzen
            warn.push(tx.tv("sw.warn.web", &[("g", f(r.gap - s.play))]));
        }
        if back_on && s.tool > r.slot_w {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(r.slot_w, 2))]));
        }
        if back_on && s.tool > 0.0 && !s.bones {
            warn.push(tx.t("sw.warn.bones"));
        }
        if r.no_screws {
            warn.push(tx.tv("sw.warn.screw", &[("d", f(s.screw)), ("g", f(r.gap - s.play))]));
        }
        if r.dropped > 0 {
            warn.push(tx.tv("sw.warn.dropped", &[("n", n(r.dropped))]));
        }
        let over = sizes.iter().filter(|q| q.0 > c.bed[0] + 1e-6 || q.1 > c.bed[1] + 1e-6).count();
        if !fits || over > 0 {
            warn.push(tx.tv("sw.warn.big", &[("n", n(over.max(1)))]));
        } else if beds > 1 {
            warn.push(tx.tv("sw.warn.bed", &[("n", n(beds))]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sw.done", &[("n", n(parts.len()))]), parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts, bed: XY) -> Ctx<'_> {
        Ctx { tx, bed, mode: "laser", tool_d: None }
    }

    #[test]
    fn defaults_build_a_wall() {
        let tx = Texts::new("en");
        let g = SlatWallGen::default();
        let out = g.build(&ctx(&tx, [1300.0, 1600.0]));
        assert_eq!(out.parts.len(), 25);
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        // jede Lamelle: ein geschlossener Umriss und eine gravierte Nummer, die ganz im Teil liegt
        for p in &out.parts[..24] {
            assert_eq!(p.lines.iter().filter(|l| l.mode == "outside").count(), 1);
            let b = |m: &str| p.lines.iter().filter(|l| l.mode == m).flat_map(|l| &l.pts).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
            let (o, e) = (b("outside"), b("engrave"));
            // Zapfen 6 mm, dahinter mindestens 20 mm Lamelle
            assert!(e[0] > o[0] + 4.0 && e[1] > o[1] + 6.0 && e[3] < o[1] + 26.0 && e[2] < o[2], "{} {o:?} {e:?}", p.label);
        }
        // Teile liegen nicht übereinander und auf dem Bett
        let boxes: Vec<[f64; 4]> = out.parts.iter().map(|p| p.lines.iter().flat_map(|l| &l.pts).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])).collect();
        for (i, a) in boxes.iter().enumerate() {
            assert!(a[0] >= -1e-9 && a[2] <= 1300.0 && a[3] <= 1600.0);
            for b in &boxes[i + 1..] {
                assert!(a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1]);
            }
        }
    }

    #[test]
    fn small_beds_split_the_wall_and_turn_long_parts() {
        let tx = Texts::new("en");
        let g = SlatWallGen::default();
        let out = g.build(&ctx(&tx, [400.0, 400.0]));
        // 2 × 2 Felder: 48 halbe Lamellen, 4 Platten
        assert_eq!(out.parts.len(), 52);
        assert!(out.parts[0].label.ends_with("1A") && out.parts[1].label.ends_with("1B"));
        assert!(!out.warn.iter().any(|w| w.contains("bigger")), "{:?}", out.warn);
        // zu viel für ein Bett: Spalten nebeneinander, jede passt für sich (400 breit + 24 Abstand)
        for p in &out.parts {
            let (x0, x1, y1) = p.lines.iter().flat_map(|l| &l.pts).fold((f64::MAX, f64::MIN, f64::MIN), |b, q| (b.0.min(q[0]), b.1.max(q[0]), b.2.max(q[1])));
            let col = (x0 / 424.0).floor() * 424.0;
            assert!(x1 <= col + 400.0 + 1e-6 && y1 <= 400.0 + 1e-6, "{}", p.label);
        }
        // 300 breit, 700 hoch: die 600 langen Lamellen stehen auf dem Bett
        let out = g.build(&ctx(&tx, [310.0, 700.0]));
        let l = &out.parts[0].lines[0];
        let hi = l.pts.iter().map(|q| q[1]).fold(f64::MIN, f64::max) - l.pts.iter().map(|q| q[1]).fold(f64::MAX, f64::min);
        assert!((hi - 600.0).abs() < 1e-6);
        // winziges Bett: ehrliche Warnung, kein Absturz
        assert!(!g.build(&ctx(&tx, [50.0, 50.0])).warn.is_empty());
    }

    #[test]
    fn only_slats_or_only_the_back() {
        let tx = Texts::new("en");
        let mut g = SlatWallGen::default();
        let c = ctx(&tx, [1300.0, 1300.0]);
        g.o.only = "slats".into();
        assert_eq!(g.build(&c).parts.len(), 24);
        g.o.only = "back".into();
        assert_eq!(g.build(&c).parts.len(), 1);
        // ohne Rückwand gibt es immer die Lamellen
        g.o.back = "none".into();
        assert_eq!(g.build(&c).parts.len(), 24);
    }

    #[test]
    fn values_survive_saving_and_bad_ones_are_ignored() {
        let mut g = SlatWallGen::default();
        g.o.pattern = "random".into();
        g.o.seed = 77.0;
        g.o.shift = -1.5;
        g.o.tool = Some(3.0);
        assert!(!g.save().contains("picSize") && !g.save().contains("ranges"), "only where they are used");
        let mut h = SlatWallGen::default();
        h.load(&g.save());
        assert_eq!(h.o, g.o);
        h.load(r#"{"w":1e9,"pattern":"x","n":-3,"tool":999}"#);
        assert_eq!((h.o.w, h.o.pattern.as_str(), h.o.tool), (5000.0, "wave", None));
        assert!(h.o.n >= 2.0);
    }

    /// a drawing and a photo as pattern: read, shown the right way up, saved with the project and read again
    #[test]
    fn own_drawing_and_photo() {
        let tx = Texts::new("en");
        let c = ctx(&tx, [1300.0, 1300.0]);
        let mut g = SlatWallGen::default();
        g.o.pattern = "image".into();
        assert!(g.build(&c).warn.contains(&tx.t("sw.noPic")));
        // a triangle with its tip at the top, a hole in it and an open line that does not count
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100"><path d="M50 0 L100 100 L0 100 Z"/><circle cx="50" cy="70" r="12"/><path fill="none" stroke="black" d="M0 0 L20 0"/></svg>"#;
        g.take_file("a.SVG", svg.as_bytes(), &tx);
        assert_eq!(g.fail, "");
        g.o.soft = 3.0;
        let (s, _) = g.o.calc(&c);
        let face = crate::slatwall::Surface::new(&s);
        // wall 600 × 600, picture 540 wide in the middle: bottom left and right in front, top left at the back, hole at the back
        for (x, y, want) in [(80.0, 45.0, 1.0), (520.0, 45.0, 1.0), (100.0, 500.0, 0.0), (300.0, 192.0, 0.0), (300.0, 440.0, 1.0)] {
            assert!((face.at(x, y) - want).abs() < 0.1, "{x} {y}: {}", face.at(x, y));
        }
        assert!(!g.build(&c).warn.contains(&tx.t("sw.noPic")));
        let mut h = SlatWallGen::default();
        h.load(&g.save());
        assert_eq!(h.o, g.o);
        // what cannot be used says why, and the old picture stays
        for (name, bytes, why) in [("b.svg", &br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><path fill="none" stroke="black" d="M0 0 L9 9"/></svg>"#[..], tx.t("sw.errShapes")), ("c.png", b"no picture", String::new())] {
            h.take_file(name, bytes, &tx);
            assert!(!h.fail.is_empty() && (why.is_empty() || h.fail == why), "{name}: {}", h.fail);
            assert_eq!(h.o.pic, g.o.pic);
        }
        h.reset();
        assert!(h.fail.is_empty() && h.o.pic.is_empty());
        // too large or broken text in a project file: no picture, no crash
        h.load(r#"{"pattern":"image","slatPic":"9999x9999:AA"}"#);
        assert!(h.o.pic.is_empty());
    }

    #[test]
    fn panels_show_the_whole_wall() {
        let tx = Texts::new("en");
        let mut g = SlatWallGen::default();
        for dir in DIRS {
            g.o.dir = dir.into();
            g.o.tb = 12.0;
            let (ps, t) = g.panels3d(&ctx(&tx, [1300.0, 1300.0])).unwrap();
            assert_eq!(ps.as_array().unwrap().iter().filter(|p| p["name"] == "wallSlat").count(), 24);
            let sc = super::super::box3d::Scene3::new(&ps, t, 0.0);
            assert!(!sc.is_empty());
        }
    }

    #[test]
    fn all_texts_exist() {
        let mut keys: Vec<String> = ["title", "desc", "pattern", "load", "loadTip", "noPic", "picHint", "picSize", "soft", "ranges", "errShapes", "errFlat", "railsAll", "railsAllFlat", "waves", "shift", "seed", "dice", "invert", "shape", "w", "h", "dir", "n", "dMin", "dMax", "numbers", "back", "railsRound", "rails", "railW",
            "inset", "screw", "t", "tb", "play", "bones", "fitHint", "split", "cols", "rows", "only", "onlyHint", "view.hint", "slat", "plate", "rail", "info", "splitInfo", "order", "orderRows",
            "orderFlat", "orderFlatRows", "warn.depth", "warn.fin", "warn.left", "warn.gap", "warn.web", "warn.tool", "warn.bones", "warn.screw", "warn.dropped", "warn.big", "warn.bed", "done"]
            .iter()
            .map(|k| format!("sw.{k}"))
            .collect();
        for (p, l) in [("pat", &PATTERNS[..]), ("shape", &SHAPES[..]), ("dir", &DIRS[..]), ("back", &BACKS[..]), ("split", &SPLITS[..]), ("only", &ONLY[..])] {
            keys.extend(l.iter().map(|k| format!("sw.{p}.{k}")));
        }
        keys.extend(["tip.cmd.slatWall", "joint.tool", "shelf.place", "gen.sec.slats", "gen.sec.wallback", "gen.sec.wallsplit", "gen.3d.p.wallSlat", "gen.3d.p.wallPlate", "gen.3d.p.wallRail"].map(String::from));
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
