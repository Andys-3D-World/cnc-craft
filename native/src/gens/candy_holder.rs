//! PRALINEN-HALTER (Faltstreifen oder Schichten) – Felder, Vorgaben und Grenzen wie src-ui/ch.rs + gens4.rs (ch_load, ch_place),
//! Rechnung `candy_holder()`, `candy_settings()`, `suggest_size()` aus core/src/candyholder.rs, Themen aus core/src/themes.rs.
//! Text (Name, zweite Zeile) wie trace_orn der App: 10 mm, mittig, Zeilenabstand 140 %, Schrift über fontlib.rs/textshape.rs
//! (die App zeichnet ihn im Browser nach – die Linien weichen leicht ab); Gravur als Fläche (Tasche, -0,5 mm), Linien als
//! Ritzlinien. Vorschau wie das Fenster der App: Schichten (Front, Mitte × Anzahl, Rückwand, gestrichelt die Füllung) bzw.
//! der flache Streifen neben dem gefalteten Zelt von der Seite (preview_layers / preview_flex in ch.rs).
use super::boxkit::{area_lines, hint, msg, rows};
use super::build3d::{front, side, strokes};
use super::platelist::panels;
use super::{check, num, pick, Ctx, Generator, Layout, Line, Out, Part};
use crate::candyholder::{candy_holder, candy_settings, suggest_size, CandyOptions};
use super::look::{self, even_odd, Item, Scene};
use crate::fontlib::{self, Fail};
use crate::nameconnect::{bounds, ScoreLine};
use crate::theme;
use crate::jsmath::{js_num, to_fixed};
use crate::ornament::OrnamentText;
use crate::polyclip::Multi;
use crate::themes::{self, Key};
use eframe::egui;
use serde_json::{json, Value};

const BUILDS: [&str; 2] = ["flex", "layers"];
const FILLS: [&str; 2] = ["round", "rect"];
const HANGERS: [&str; 3] = ["hole", "ring", "none"];
const INNERS: [&str; 2] = ["engrave", "score"];

#[derive(Clone, Debug, PartialEq)]
struct Opts {
    build: String,
    band_len: f64,
    theme: String,
    shape: String,
    points: f64,
    topper: String,
    deco: String,
    size: f64,
    thickness: f64,
    fill: String,
    diameter: f64,
    fill_w: f64,
    fill_h: f64,
    depth: f64,
    clearance: f64,
    count: f64,
    bar: bool,
    bar_h: f64,
    hanger: String,
    hole_d: f64,
}

/// Text auf dem Halter (Felder text, line2, font, bold, inner, textSize der App)
#[derive(Clone, Debug, PartialEq)]
struct TextOpts {
    text: String,
    line2: String,
    font: String,
    bold: bool,
    inner: String,
    text_size: f64,
}

pub struct CandyHolder {
    o: Opts,
    t: TextOpts,
    /// noch nichts gespeichert: beim ersten Zeigen kommt der Vorgabe-Text der Sprache (ch.textDefault, wie ch_load)
    fresh: bool,
    /// Ergebnis der letzten Rechnung (für die Vorschau-Bilder), None = nichts zu zeigen
    last: std::cell::RefCell<Option<Value>>,
}

fn from_settings(v: &Value) -> Opts {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let f = |k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    Opts {
        build: s("build"),
        band_len: f("bandLen"),
        theme: s("theme"),
        shape: s("shape"),
        points: f("points"),
        topper: s("topper"),
        deco: s("deco"),
        size: f("size"),
        thickness: f("thickness"),
        fill: s("fill"),
        diameter: f("diameter"),
        fill_w: f("fillW"),
        fill_h: f("fillH"),
        depth: f("depth"),
        clearance: f("clearance"),
        count: f("count"),
        bar: v["bar"].as_bool().unwrap_or(false),
        bar_h: f("barH"),
        hanger: s("hanger"),
        hole_d: f("holeD"),
    }
}

fn text_of(v: &Value) -> TextOpts {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    TextOpts {
        text: s("text"),
        line2: s("line2"),
        font: s("font"),
        bold: v["bold"].as_bool().unwrap_or(false),
        inner: s("inner"),
        text_size: v["textSize"].as_f64().unwrap_or(100.0),
    }
}

impl TextOpts {
    fn json(&self) -> Value {
        json!({ "inner": self.inner, "textSize": self.text_size, "text": self.text, "line2": self.line2, "font": self.font, "bold": self.bold })
    }
    /// Zeilen wie trace_orn: beide getrimmt, leere weg
    fn joined(&self) -> String {
        [&self.text, &self.line2].iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")
    }
}

fn defaults() -> (Opts, TextOpts) {
    let v = candy_settings(&Value::Null);
    (from_settings(&v), text_of(&v))
}

impl Default for CandyHolder {
    fn default() -> Self {
        let (o, t) = defaults();
        CandyHolder { o, t, fresh: true, last: Default::default() }
    }
}

impl Opts {
    fn json(&self) -> Value {
        json!({
            "build": self.build, "bandLen": self.band_len, "theme": self.theme, "shape": self.shape, "points": self.points, "topper": self.topper, "deco": self.deco,
            "size": self.size, "thickness": self.thickness, "fill": self.fill, "diameter": self.diameter, "fillW": self.fill_w, "fillH": self.fill_h,
            "depth": self.depth, "clearance": self.clearance, "count": self.count, "bar": self.bar, "barH": self.bar_h, "hanger": self.hanger, "holeD": self.hole_d,
        })
    }
}

impl CandyHolder {
    /// Rechnung mit den Werten des Fensters; Hinweise zur Schrift kommen in `font_warn`
    fn calc(&self, c: &Ctx, font_warn: &mut Vec<String>) -> Option<(CandyOptions, Value)> {
        let tx = c.tx;
        // Grenzen von candySettings(), dann die Rechnung (Fräse: Innenecken brauchen den Fräser-Radius)
        let settled = candy_settings(&self.merged());
        let mut j = settled.clone();
        j["router"] = json!(c.mode == "mill");
        let co = serde_json::from_value::<CandyOptions>(j).ok()?;
        // Text nachzeichnen (leer = ohne Text)
        let t = text_of(&settled);
        let joined = t.joined();
        let txt = if joined.is_empty() {
            OrnamentText::default()
        } else {
            match fontlib::plate_text(&joined, &t.font, t.bold, 140.0) {
                Ok((v, missing)) => {
                    if missing {
                        font_warn.push(tx.tv("text.fontMissing", &[("font", t.font.clone()), ("fallback", crate::textshape::FALLBACK_FONT.into())]));
                    }
                    serde_json::from_value(v).unwrap_or_default()
                }
                Err(e) => {
                    font_warn.push(match e {
                        Fail::Load(e) => tx.tv("text.fontLoadError", &[("e", e)]),
                        _ => tx.t("nat.fontsMissing"),
                    });
                    OrnamentText::default()
                }
            }
        };
        let r = candy_holder(&co, &txt).ok()?;
        Some((co, r))
    }
    /// alle Werte (Form und Text) für candySettings()
    fn merged(&self) -> Value {
        let mut v = self.o.json();
        if let (Some(m), Some(t)) = (v.as_object_mut(), self.t.json().as_object()) {
            for (k, x) in t {
                m.insert(k.clone(), x.clone());
            }
        }
        v
    }
}

// ------------------------------------------------------------------ Vorschau-Bilder (ch.rs der App)

const SWEET: egui::Color32 = egui::Color32::from_rgb(0x7f, 0xb4, 0xff);

fn multi_of(v: &Value) -> Multi {
    serde_json::from_value(v.clone()).unwrap_or_default()
}
fn score_lines(v: &Value) -> Vec<ScoreLine> {
    serde_json::from_value(v.clone()).unwrap_or_default()
}
fn fnum(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

/// Bild in SVG-Koordinaten (Y nach unten, viewBox 0 0 w h) – wird für `Scene` (Y nach oben) gespiegelt
struct Svg {
    items: Vec<Item>,
}
impl Svg {
    fn up(q: [f64; 2]) -> [f64; 2] {
        [q[0], -q[1]]
    }
    fn rings(m: &Multi, xy: &dyn Fn(f64, f64) -> [f64; 2]) -> Vec<Vec<[f64; 2]>> {
        m.iter().flatten().map(|rg| rg.iter().map(|q| Svg::up(xy(q[0], q[1]))).collect()).collect()
    }
    /// `<path d=… fill=… fill-rule="evenodd" stroke=…>`
    fn area(&mut self, m: &Multi, xy: &dyn Fn(f64, f64) -> [f64; 2], fill: Option<egui::Color32>, stroke: Option<egui::Color32>, dash: bool) {
        let rs = Svg::rings(m, xy);
        if let Some(c) = fill {
            let refs: Vec<&[[f64; 2]]> = rs.iter().map(|r| r.as_slice()).collect();
            self.items.push(Item::Fill(even_odd(&refs), c));
        }
        if let Some(c) = stroke {
            for r in rs {
                self.items.push(Item::Stroke { pts: r, closed: true, color: c, width: 1.0, dash });
            }
        }
    }
    fn lines(&mut self, ls: &[ScoreLine], xy: &dyn Fn(f64, f64) -> [f64; 2], color: egui::Color32) {
        for l in ls.iter().filter(|l| l.pts.len() > 1) {
            self.items.push(Item::Stroke { pts: l.pts.iter().map(|q| Svg::up(xy(q[0], q[1]))).collect(), closed: l.closed, color, width: 1.0, dash: false });
        }
    }
    /// `<text text-anchor="middle">` an der Grundlinie y
    fn text(&mut self, x: f64, y: f64, size: f64, s: String) {
        self.items.push(Item::Label { at: Svg::up([x, y - size * 0.35]), size, text: s, color: theme::TEXT, room: f64::INFINITY });
    }
    fn done(self, w: f64, h: f64) -> Scene {
        Scene { items: self.items, bounds: Some([0.0, -h, w, 0.0]), ..Default::default() }
    }
}

/// Schichten wie previewSvg(): Front, eine Mittelschicht (× Anzahl), Rückwand; gestrichelt die Füllung
fn preview_layers(r: &Value, t: &dyn Fn(&str) -> String) -> Scene {
    let b = bounds(&multi_of(&r["outline"]));
    if !b.x0.is_finite() {
        return Scene::default();
    }
    let (w, h) = (b.x1 - b.x0, b.y1 - b.y0);
    let gap = 4f64.max(w * 0.08);
    let head = 6f64.max(h * 0.09);
    let parts: Vec<&Value> = r["parts"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let (Some(front), Some(back)) = (parts.first(), parts.last()) else { return Scene::default() };
    let mid = parts.iter().find(|p| p["kind"] == "middle");
    let mut tiles: Vec<(&Value, String, bool)> = vec![(front, t("ch.prev.front"), true)];
    if let Some(m) = mid {
        tiles.push((m, format!("{} × {}", t("ch.prev.middle"), js_num(fnum(&r["middle"]))), true));
    }
    tiles.push((back, t("ch.prev.back"), false));
    let size = 3f64.max(h * 0.055);
    let sweets = multi_of(&r["sweets"]);
    let mut svg = Svg { items: Vec::new() };
    for (i, (p, label, ghost)) in tiles.iter().enumerate() {
        let ox = i as f64 * (w + gap);
        let xy = |x: f64, y: f64| [x - b.x0 + ox, b.y1 - y + head];
        svg.text(ox + w / 2.0, head * 0.6, size, label.clone());
        svg.area(&multi_of(&p["cut"]), &xy, Some(look::WOOD), Some(look::BURN), false);
        svg.area(&multi_of(&p["engrave"]), &xy, Some(look::BURN), None, false);
        svg.lines(&score_lines(&p["lines"]), &xy, look::SCORE);
        if *ghost {
            svg.area(&sweets, &xy, None, Some(SWEET), true);
        }
    }
    let n = tiles.len() as f64;
    svg.done(n * w + (n - 1.0) * gap, h + head + 1.0)
}

/// Faltstreifen wie previewFlexSvg(): der flache Streifen und daneben das gefaltete Zelt von der Seite
fn preview_flex(r: &Value, t: &dyn Fn(&str) -> String) -> Scene {
    let fx = &r["flex"];
    let parts: Vec<&Value> = r["parts"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let (false, Some(strip)) = (fx.is_null(), parts.first()) else { return Scene::default() };
    let scut = multi_of(&strip["cut"]);
    let sb = bounds(&scut);
    let (w, h) = (sb.x1 - sb.x0, sb.y1 - sb.y0);
    let profile: Vec<[f64; 2]> = serde_json::from_value(fx["profile"].clone()).unwrap_or_default();
    let floor = fnum(&fx["floor"]);
    let tent_w = profile.iter().map(|p| p[0]).fold(floor / 2.0, |a, b| a.max(b)) * 2.0 + 6.0;
    let gap = 10f64.max(w * 0.25);
    let head = 8f64.max(h * 0.07);
    let bars: Vec<&&Value> = parts.iter().filter(|p| p["kind"] == "sideBar").collect();
    let bar_w = if bars.is_empty() { 0.0 } else { floor };
    let total_w = w + gap + tent_w.max(bar_w);
    let size = 4f64.max(h * 0.042);
    let sxy = |x: f64, y: f64| [x - sb.x0, sb.y1 - y + head];
    // Zelt: Boden unten, gleicher Maßstab
    let tx = w + gap + tent_w.max(bar_w) / 2.0;
    let ty = head + (h - 2.0).min(fnum(&fx["height"]) + 4.0);
    let tp = |x: f64, y: f64| [tx + x, ty - y];
    let mut full: Vec<[f64; 2]> = profile.iter().rev().map(|q| [-q[0], q[1]]).collect();
    full.extend(profile.iter().skip(1).copied());
    let sweet: Vec<[f64; 2]> = serde_json::from_value(fx["sweet"].clone()).unwrap_or_default();
    let total = fnum(&r["total"]);
    let mut svg = Svg { items: Vec::new() };
    svg.text(w / 2.0, head * 0.65, size, t("ch.prev.strip"));
    svg.text(tx, head * 0.65, size, t("ch.prev.tent"));
    svg.area(&scut, &sxy, Some(look::WOOD), Some(look::BURN), false);
    svg.area(&multi_of(&strip["engrave"]), &sxy, Some(look::BURN), None, false);
    svg.lines(&score_lines(&strip["lines"]), &sxy, look::SCORE);
    svg.lines(&score_lines(&strip["slits"]), &sxy, look::BURN);
    if !full.is_empty() {
        svg.items.push(Item::Band { pts: full.iter().map(|q| Svg::up(tp(q[0], q[1]))).collect(), width: total, color: look::WOOD });
        if sweet.len() > 1 {
            svg.items.push(Item::Stroke { pts: sweet.iter().map(|q| Svg::up(tp(q[0], q[1]))).collect(), closed: true, color: SWEET, width: 1.0, dash: true });
        }
    }
    // Seitensteg im Zelt von der Seite: steht auf dem Boden (Holz halb durchsichtig)
    if let Some(b0) = bars.first() {
        let bt = |x: f64, y: f64| tp(x - floor / 2.0, y + total / 2.0);
        svg.area(&multi_of(&b0["cut"]), &bt, Some(egui::Color32::from_rgba_unmultiplied(0xc9, 0x8a, 0x4b, 140)), Some(look::BURN), false);
    }
    svg.done(total_w, h + head + 1.0)
}

/// Gravur und Ritzlinien eines Teils als Flächen für die 3D-Ansicht
fn marks3d(p: &Value) -> Vec<Vec<[f64; 2]>> {
    let mut m: Vec<Vec<[f64; 2]>> = multi_of(&p["engrave"]).into_iter().flatten().collect();
    m.extend(strokes(&score_lines(&p["lines"]), 0.4));
    m
}
/// Schichten aufeinander: die Front vorn
fn layers3d(r: &Value, t: f64) -> Vec<Value> {
    let list = r["parts"].as_array().cloned().unwrap_or_default();
    let mut out = vec![];
    for (i, p) in list.iter().enumerate() {
        let name = match p["kind"].as_str() {
            Some("front") => "front",
            Some("back") => "back",
            _ => "candyMid",
        };
        out.extend(panels(name, &multi_of(&p["cut"]), &front([0.0, (i + 1) as f64 * t, 0.0]), None, &marks3d(p)));
    }
    out
}
/// Faltstreifen als Zelt: Boden, zwei Biegezonen aus schmalen Stücken, zwei Seiten; davor und dahinter gleich
fn tent3d(r: &Value, t: f64) -> Vec<Value> {
    let fx = &r["flex"];
    let parts = r["parts"].as_array().cloned().unwrap_or_default();
    let profile: Vec<[f64; 2]> = serde_json::from_value(fx["profile"].clone()).unwrap_or_default();
    let (Some(strip), true) = (parts.first(), profile.len() > 2) else { return vec![] };
    let cut = multi_of(&strip["cut"]);
    let b = bounds(&cut);
    let marks = marks3d(strip);
    let mut out = vec![];
    // Weg entlang des Streifens: y = 0 ist die Mitte des Bodens, die Front liegt bei y > 0
    let mut far = 0.0;
    for (i, w) in profile.windows(2).enumerate() {
        let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        let (from, to) = (far, far + l);
        far = to;
        let last = i + 2 == profile.len();
        for s in [1.0, -1.0] {
            // der Boden ist ein Stück und kommt nur einmal
            if i == 0 && s < 0.0 {
                continue;
            }
            let (lo, hi) = if i == 0 { (-to, to) } else if s > 0.0 { (from, to) } else { (-to, -from) };
            let (lo, hi) = if last { (if s > 0.0 { lo } else { b.y0 - 1.0 }, if s > 0.0 { b.y1 + 1.0 } else { hi }) } else { (lo, hi) };
            let area = crate::polyclip::run(crate::polyclip::Op::Intersection, &[cut.clone(), crate::flatkit::rect(b.x0 - 1.0, lo, b.x1 + 1.0, hi)]).unwrap_or_default();
            // Richtung, in der y auf dem Streifen wächst: vorn hoch, hinten herunter
            let d = [(w[1][0] - w[0][0]) / l, (w[1][1] - w[0][1]) / l];
            let v = [0.0, -d[0], s * d[1]];
            let n = [0.0, -v[2], v[1]];
            // Punkt bei y = s · from
            let p0 = [0.0, -s * w[0][0], w[0][1]];
            let o = [0, 1, 2].map(|k| p0[k] - v[k] * s * from - n[k] * t / 2.0);
            let mine: Vec<Vec<[f64; 2]>> = if last && s > 0.0 { marks.iter().filter(|m| m.iter().all(|q| q[1] > lo)).cloned().collect() } else { vec![] };
            out.extend(panels("candyStrip", &area, &json!({ "o": o, "u": [1, 0, 0], "v": v, "n": n }), None, &mine));
        }
    }
    // Seitenstege stehen auf dem Boden
    let (floor, w) = (fnum(&fx["floor"]), fnum(&fx["width"]));
    for (p, x) in parts.iter().filter(|p| p["kind"] == "sideBar").zip([-w / 2.0, w / 2.0 - t]) {
        out.extend(panels("candyBar", &multi_of(&p["cut"]), &side([x, -floor / 2.0, t / 2.0]), None, &[]));
    }
    out
}

/// Liste mit „keine“ vorn (Aufsätze, Verzierungen)
fn with_none(theme: &str, k: Key) -> Vec<&'static str> {
    let mut l = vec!["none"];
    l.extend(themes::list(theme, k));
    l
}

impl Generator for CandyHolder {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie ch.rs der App: Holz mit dunkler Kante, Rillen grün
        use super::look::*;
        Look::of(Paint::wood().fill(WOOD, BURN))
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.6, elev: 0.3, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let Some((co, r)) = self.calc(c, &mut Vec::new()).filter(|(_, r)| r["ok"] == true) else { return Some((json!([]), self.o.thickness)) };
        let t = co.thickness;
        Some((Value::Array(if self.o.build == "flex" { tent3d(&r, t) } else { layers3d(&r, t) }), t))
    }
    fn sketch(&self, c: &Ctx) -> Option<super::look::Scene> {
        let r = self.last.borrow();
        let r = r.as_ref()?;
        let t = |k: &str| c.tx.t(k);
        Some(if self.o.build == "flex" { preview_flex(r, &t) } else { preview_layers(r, &t) })
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Last
    }
    fn group_prefix(&self, _part: usize) -> &'static str {
        "candy"
    }
    fn key(&self) -> &'static str {
        "candyHolder"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_candy_holder"
    }
    fn title_key(&self) -> &'static str {
        "ch.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("ch.desc")
    }
    fn place_key(&self) -> &'static str {
        "ch.place"
    }
    fn reset(&mut self) {
        *self = CandyHolder::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(raw) = serde_json::from_str::<Value>(saved) else { return };
        // candySettings(): nur bekannte Schlüssel in ihrer Art, Zahlen in den Grenzen, Listenwerte aus den Listen
        let v = candy_settings(&raw);
        self.o = from_settings(&v);
        self.t = text_of(&v);
        self.fresh = false;
        // Aufsatz und Verzierung müssen zum Thema passen (sonst der erste Eintrag)
        let o = &mut self.o;
        o.topper = themes::keep(&with_none(&o.theme, Key::Toppers), &o.topper);
        o.deco = themes::keep(&with_none(&o.theme, Key::Decos), &o.deco);
    }
    fn save(&self) -> String {
        candy_settings(&self.merged()).to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        if self.fresh {
            self.fresh = false;
            self.t.text = c.tx.t("ch.textDefault");
        }
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, c.tx, "shape");
        pick(ui, tx, "ch-build", tx.t("ch.build"), &mut o.build, &BUILDS, "ch.build.");
        let theme_before = o.theme.clone();
        pick(ui, tx, "ch-theme", tx.t("deco.theme"), &mut o.theme, &themes::THEMES, "deco.theme.");
        // eine gespeicherte Form außerhalb des Themas bleibt wählbar (bis das Thema wechselt)
        let extra = o.shape.clone();
        let mut shapes: Vec<&str> = themes::list(&o.theme, Key::Shapes);
        if o.theme == theme_before && !shapes.contains(&o.shape.as_str()) {
            shapes.push(&extra);
        }
        if o.theme != theme_before {
            o.shape = themes::keep(&themes::list(&o.theme, Key::Shapes), &o.shape);
            o.topper = themes::keep(&with_none(&o.theme, Key::Toppers), &o.topper);
            o.deco = themes::keep(&with_none(&o.theme, Key::Decos), &o.deco);
            shapes = themes::list(&o.theme, Key::Shapes);
        }
        pick(ui, tx, "ch-shape", tx.t("orn.shape"), &mut o.shape, &shapes, "orn.shape.");
        if o.shape == "star" {
            num(ui, tx.t("orn.points"), &mut o.points, 5.0, 12.0, 1.0, "");
        }
        super::form::card(ui, c.tx, "deco");
        pick(ui, tx, "ch-topper", tx.t("orn.topper"), &mut o.topper, &with_none(&o.theme, Key::Toppers), "orn.topper.");
        pick(ui, tx, "ch-deco", tx.t("orn.deco"), &mut o.deco, &with_none(&o.theme, Key::Decos), "orn.deco.");
        super::form::card(ui, c.tx, "size");
        num(ui, tx.t("orn.size"), &mut o.size, 20.0, 1000.0, 1.0, "mm");
        num(ui, tx.t("box.t"), &mut o.thickness, 0.5, 30.0, 0.1, "mm");
        super::form::card(ui, c.tx, "content");
        pick(ui, tx, "ch-fill", tx.t("ch.fill"), &mut o.fill, &FILLS, "ch.fill.");
        if o.fill == "round" {
            num(ui, tx.t("ch.diameter"), &mut o.diameter, 3.0, 500.0, 0.5, "mm");
        } else {
            num(ui, tx.t("ch.fillW"), &mut o.fill_w, 3.0, 500.0, 0.5, "mm");
            num(ui, tx.t("ch.fillH"), &mut o.fill_h, 3.0, 500.0, 0.5, "mm");
        }
        if o.build != "flex" || o.fill == "rect" {
            num(ui, tx.t("ch.depth"), &mut o.depth, 0.5, 200.0, 0.5, "mm");
        }
        num(ui, tx.t("ch.clearance"), &mut o.clearance, 0.0, 5.0, 0.05, "mm");
        num(ui, tx.t("ch.count"), &mut o.count, 1.0, 6.0, 1.0, "");
        if o.build == "flex" {
            num(ui, tx.t("ch.bandLen"), &mut o.band_len, 4.0, 100.0, 0.5, "mm");
        }
        check(ui, tx.t(if o.build == "flex" { "ch.barSide" } else { "ch.bar" }), &mut o.bar);
        if o.bar {
            num(ui, tx.t("ch.barH"), &mut o.bar_h, 1.0, 100.0, 0.5, "mm");
        }
        super::form::card(ui, c.tx, "hang");
        pick(ui, tx, "ch-hang", tx.t("orn.hanger"), &mut o.hanger, &HANGERS, "orn.hang.");
        if o.hanger != "none" {
            num(ui, tx.t("orn.holeD"), &mut o.hole_d, 1.0, 30.0, 0.5, "mm");
        }
        super::form::card(ui, c.tx, "text");
        let t = &mut self.t;
        super::deco_text(ui, tx, tx.t("ch.text"), &mut t.text, 40, "");
        super::deco_text(ui, tx, tx.t("orn.line2"), &mut t.line2, 40, &tx.t("orn.line2Ph"));
        if !format!("{}{}", t.text, t.line2).trim().is_empty() {
            ui.label(tx.t("text.font"));
            crate::textwin::font_combo(ui, tx, "ch", &mut t.font);
            ui.end_row();
            check(ui, tx.t("text.bold"), &mut t.bold);
            num(ui, tx.t("orn.textSize"), &mut t.text_size, 20.0, 100.0, 5.0, "%");
            pick(ui, tx, "ch-inner", tx.t("ch.inner"), &mut t.inner, &INNERS, "orn.inner.");
        }
        hint(ui, format!("⚠ {}", tx.t("ch.food")));
        hint(ui, tx.t("ch.testPiece"));
    }
    fn build(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        *self.last.borrow_mut() = None;
        let mut font_warn = Vec::new();
        let Some((co, r)) = self.calc(c, &mut font_warn) else { return Out::default() };
        *self.last.borrow_mut() = (r["ok"].as_bool() == Some(true)).then(|| r.clone());
        let msgs: Vec<Value> = r["msgs"].as_array().cloned().unwrap_or_default();
        let ok = r["ok"].as_bool() == Some(true);
        let mut warn: Vec<String> = msgs.iter().filter(|m| m["level"] == "error").map(|m| msg(tx, m)).collect();
        warn.extend(font_warn);
        if !ok {
            // Größen-Vorschlag nur, wenn die Größe hilft (Fehler außer „zu viele“)
            let helps = msgs.iter().any(|m| m["level"] == "error" && m["key"] != "ch.msg.tooMany");
            if let Some(sz) = helps.then(|| suggest_size(&co).ok().flatten()).flatten() {
                warn.push(tx.tv("ch.msg.trySize", &[("s", js_num(sz))]));
            }
        }
        warn.extend(msgs.iter().filter(|m| m["level"] == "warn").map(|m| msg(tx, m)));
        if !ok {
            return Out { warn, ..Default::default() };
        }
        let f = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        let list = r["parts"].as_array().cloned().unwrap_or_default();
        let multi = |v: &Value| -> Multi { serde_json::from_value(v.clone()).unwrap_or_default() };
        let pts = |v: &Value| -> Vec<[f64; 2]> { serde_json::from_value(v.clone()).unwrap_or_default() };
        let bounds = |m: &Multi| -> [f64; 4] {
            let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
            for q in m.iter().flatten().flatten() {
                b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])];
            }
            b
        };
        // Teile in einer Reihe ab (10, 10), bei Bedarf umbrechen (Abstand 8 mm, Rand rechts 5 mm)
        let bs: Vec<[f64; 4]> = list.iter().map(|p| bounds(&multi(&p["cut"]))).collect();
        let at = rows(&bs.iter().map(|b| (b[2] - b[0], b[3] - b[1])).collect::<Vec<_>>(), 8.0, c.bed[0] - 15.0);
        let mut over = false;
        let mut parts = Vec::new();
        for ((p, b), a) in list.iter().zip(&bs).zip(&at) {
            let d = [a[0] - b[0], a[1] - b[1]];
            over |= a[1] + (b[3] - b[1]) > c.bed[1] - 10.0;
            let mut lines = area_lines(&multi(&p["cut"]), d);
            // Gravur als Fläche (Tasche, -0,5 mm) und Ritzlinien (-0,3 mm) wie engrave()/score_lines() der App
            lines.extend(area_lines(&multi(&p["engrave"]), d).into_iter().map(|l| Line { mode: "engraveArea", ..l }));
            for l in p["lines"].as_array().into_iter().flatten() {
                let ps: Vec<[f64; 2]> = pts(&l["pts"]).iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect();
                lines.push(Line { pts: ps, closed: l["closed"].as_bool().unwrap_or(false), mode: "engrave" });
            }
            // Schnitte der Biegezonen: offene Linien auf der Schnitt-Ebene
            for l in p["slits"].as_array().into_iter().flatten() {
                lines.push(Line::open(pts(&l["pts"]).iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), "on-line"));
            }
            let i1 = p["index"].as_f64().map(|i| js_num(i + 1.0)).unwrap_or_default();
            let kind = p["kind"].as_str().unwrap_or("");
            let label = match kind {
                "middle" => tx.tv("ch.part.middle", &[("i", i1), ("n", js_num(f(&r["middle"])))]),
                "sideBar" => tx.tv("ch.part.sideBar", &[("i", i1)]),
                k => tx.t(&format!("ch.part.{k}")),
            };
            parts.push(Part { lines, label });
        }
        // wirklich übers Bett (die App prüft die letzte Reihe: y + Zeilenhöhe > Bettbreite)
        let top = at.iter().zip(&bs).map(|(a, b)| a[1] + (b[3] - b[1])).fold(0.0, f64::max);
        if over || top > c.bed[1] - 10.0 {
            warn.push(tx.t("sb.bigger"));
        }
        let n = list.len();
        let (info, done) = if self.o.build == "flex" && !r["flex"].is_null() {
            let fx = &r["flex"];
            (
                tx.tv("ch.flex.info", &[("n", n.to_string()), ("w", to_fixed(f(&fx["width"]), 0)), ("l", to_fixed(f(&fx["length"]), 0)), ("f", to_fixed(f(&fx["floor"]), 1)), ("h", to_fixed(f(&fx["height"]), 0))]),
                tx.tv("ch.flex.done", &[("n", n.to_string()), ("l", to_fixed(f(&fx["length"]), 0))]),
            )
        } else {
            let mm = to_fixed(f(&r["total"]), 1);
            let mm = mm.strip_suffix(".0").map(str::to_string).unwrap_or(mm);
            (
                tx.tv("ch.info", &[("m", js_num(f(&r["middle"]))), ("n", n.to_string()), ("mm", mm.clone()), ("w", to_fixed(f(&r["w"]), 0)), ("h", to_fixed(f(&r["h"]), 0))]),
                tx.tv("ch.done", &[("n", n.to_string()), ("mm", mm)]),
            )
        };
        let how = tx.t(if self.o.build == "flex" { "ch.flex.how" } else { "ch.how" });
        Out { parts, layout: Layout::Keep, info: vec![info, how], warn, done }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [600.0, 600.0], mode: "laser", tool_d: None }
    }

    /// Vorschau wie ch.rs: Streifen + Zelt bzw. Front, Mitte × n, Rückwand mit Namen; ohne Ergebnis kein Bild
    #[test]
    fn previews_show_strip_and_tent_or_the_layers() {
        let tx = Texts::new("de");
        let c = ctx(&tx);
        let labels = |sc: &Scene| sc.items.iter().filter_map(|i| if let Item::Label { text, .. } = i { Some(text.clone()) } else { None }).collect::<Vec<_>>();
        let mut g = CandyHolder::default();
        assert!(g.sketch(&c).is_none());
        g.build(&c);
        let f = g.sketch(&c).unwrap();
        assert_eq!(labels(&f), vec![tx.t("ch.prev.strip"), tx.t("ch.prev.tent")]);
        assert!(f.items.iter().any(|i| matches!(i, Item::Band { .. })));
        g.o.build = "layers".into();
        g.build(&c);
        let l = g.sketch(&c).unwrap();
        let ls = labels(&l);
        assert_eq!(ls.first(), Some(&tx.t("ch.prev.front")));
        assert_eq!(ls.last(), Some(&tx.t("ch.prev.back")));
        assert!(ls.len() == 3 && ls[1].starts_with(&tx.t("ch.prev.middle")), "{ls:?}");
        // gestrichelte Füllung nur auf Front und Mitte
        assert!(l.items.iter().any(|i| matches!(i, Item::Stroke { dash: true, .. })));
        g.o.size = 1.0;
        g.o.thickness = 50.0;
        g.build(&c);
        assert!(g.sketch(&c).is_none());
    }

    /// gefaltet: der Boden liegt, vorn steht die Seite mit dem Namen, beide Seiten treffen sich oben über der Mitte
    #[test]
    fn tent_and_layers_stand_assembled() {
        let tx = Texts::new("en");
        let c = ctx(&tx);
        let mut g = CandyHolder::default();
        (g.t.text, g.o.bar) = ("Anna".into(), true);
        let (v, t) = g.panels3d(&c).unwrap();
        let v = v.as_array().unwrap().clone();
        let at = |p: &Value, x: f64, y: f64| [0, 1, 2].map(|k| p["at"]["o"][k].as_f64().unwrap() + p["at"]["u"][k].as_f64().unwrap() * x + p["at"]["v"][k].as_f64().unwrap() * y + p["at"]["n"][k].as_f64().unwrap() * t / 2.0);
        let strips: Vec<&Value> = v.iter().filter(|p| p["name"] == "candyStrip").collect();
        // Boden, 2 × 16 Stücke Biegung, zwei Seiten, dazu zwei Stege
        assert_eq!((strips.len(), v.len()), (1 + 32 + 2, 37));
        let (front, back) = (strips[33], strips[34]);
        assert!(!front["marks"].as_array().unwrap().is_empty() && back["marks"].is_null());
        let y = |p: &Value| p["pts"].as_array().unwrap().iter().map(|q| q["y"].as_f64().unwrap()).fold((f64::MAX, f64::MIN), |a, y| (a.0.min(y), a.1.max(y)));
        let (top, foot) = (at(front, 0.0, y(front).1), at(front, 0.0, y(front).0));
        let (top2, foot2) = (at(back, 0.0, y(back).0), at(back, 0.0, y(back).1));
        assert!(top[1].abs() < 0.6 && top2[1].abs() < 0.6 && (top[2] - top2[2]).abs() < 1e-6, "{top:?} {top2:?}");
        assert!(foot[1] < 0.0 && foot2[1] > 0.0 && top[2] > foot[2] + 20.0);
        // die Stücke hängen lückenlos aneinander
        for w in [1, 3, 5].map(|i| (strips[i], strips[i + 2])) {
            let (a, b) = (at(w.0, 0.0, y(w.0).1), at(w.1, 0.0, y(w.1).0));
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-6), "{a:?} {b:?}");
        }
        g.o.build = "layers".into();
        let (v, _) = g.panels3d(&c).unwrap();
        assert_eq!(v.as_array().unwrap().len(), g.build(&c).parts.len());
        g.o.size = 1.0;
        assert!(g.panels3d(&c).unwrap().0.as_array().unwrap().is_empty());
    }

    #[test]
    fn default_flex_holder_builds_a_strip() {
        let tx = Texts::new("en");
        let mut g = CandyHolder::default();
        assert_eq!(g.o.build, "flex");
        let o = g.build(&ctx(&tx));
        assert!(o.ok() && o.warn.is_empty(), "{:?}", o.warn);
        // Faltstreifen: ein Streifen (kind strip) und – ohne Seitensteg – nichts weiter; pro Pralinen-Stück also 1 Teil
        assert_eq!(o.parts.len(), 1);
        assert_eq!(o.parts[0].label, tx.t("ch.part.strip"));
        assert!(o.parts[0].lines.iter().any(|l| l.mode == "outside"));
        // Schichten: vorn, hinten und mindestens eine Mittelschicht (Tiefe 9 mm / Brett 3 mm)
        g.o.build = "layers".into();
        let l = g.build(&ctx(&tx));
        assert!(l.ok(), "{:?}", l.warn);
        assert!(l.parts.len() >= 3, "{}", l.parts.len());
        assert_eq!(l.parts[0].label, tx.t("ch.part.front"));
        assert_eq!(l.parts.last().unwrap().label, tx.t("ch.part.back"));
        let middle = l.parts.iter().filter(|p| p.label.starts_with(&tx.t("ch.part.middle").split('{').next().unwrap().to_string())).count();
        assert!(middle >= 1);
    }

    #[test]
    fn name_is_engraved_on_the_front() {
        let tx = Texts::new("en");
        let mut g = CandyHolder::default();
        g.o.build = "layers".into();
        let plain = g.build(&ctx(&tx));
        assert!(!plain.parts[0].lines.iter().any(|l| l.mode == "engraveArea"));
        g.t.text = "Anna".into();
        g.t.line2 = " 2026 ".into();
        assert_eq!(g.t.joined(), "Anna\n2026");
        let o = g.build(&ctx(&tx));
        assert!(o.ok() && o.warn.is_empty(), "{:?}", o.warn);
        assert!(o.parts[0].lines.iter().filter(|l| l.mode == "engraveArea").count() >= 6);
        // als Ritzlinie: die Umrisse werden Ritzlinien statt Fläche
        g.t.inner = "score".into();
        let sc = g.build(&ctx(&tx));
        assert!(sc.parts[0].lines.iter().any(|l| l.mode == "engrave") && !sc.parts[0].lines.iter().any(|l| l.mode == "engraveArea"));
        // gespeichert mit Text und Schrift; geladen wieder gleich
        let s: Value = serde_json::from_str(&g.save()).unwrap();
        assert_eq!((s["text"].as_str(), s["line2"].as_str(), s["font"].as_str(), s["inner"].as_str()), (Some("Anna"), Some(" 2026 "), Some("Pacifico"), Some("score")));
        let mut h = CandyHolder::default();
        h.load(&g.save());
        assert_eq!(h.t, g.t);
    }

    #[test]
    fn too_small_gives_a_size_hint_and_theme_lists_apply() {
        let tx = Texts::new("en");
        let mut g = CandyHolder::default();
        g.o.build = "layers".into();
        g.o.size = 20.0;
        g.o.diameter = 30.0;
        let o = g.build(&ctx(&tx));
        assert!(!o.ok() && !o.warn.is_empty());
        g.load(r#"{"theme":"halloween","topper":"bow","text":"Hallo","size":9999}"#);
        // Aufsatz „bow“ gehört nicht zu Halloween → erster Eintrag („none“); Größe in der Grenze
        assert_eq!((g.o.topper.as_str(), g.o.size), ("none", 1000.0));
        let s: Value = serde_json::from_str(&g.save()).unwrap();
        assert_eq!(s["text"], "Hallo");
        let mut keys: Vec<String> = ["ch.build", "deco.theme", "orn.shape", "orn.points", "orn.topper", "orn.deco", "orn.size", "box.t", "ch.fill", "ch.diameter", "ch.fillW", "ch.fillH",
            "ch.depth", "ch.clearance", "ch.count", "ch.bandLen", "ch.barSide", "ch.bar", "ch.barH", "orn.hanger", "orn.holeD", "ch.food", "ch.testPiece", "ch.info", "ch.flex.info",
            "ch.done", "ch.flex.done", "ch.how", "ch.flex.how", "ch.msg.trySize", "sb.bigger", "ch.part.front", "ch.part.middle", "ch.part.back", "ch.part.strip", "ch.part.sideBar"]
            .map(String::from).to_vec();
        for k in BUILDS {
            keys.push(format!("ch.build.{k}"));
        }
        for k in FILLS {
            keys.push(format!("ch.fill.{k}"));
        }
        for k in HANGERS {
            keys.push(format!("orn.hang.{k}"));
        }
        for k in themes::THEMES {
            keys.push(format!("deco.theme.{k}"));
            keys.extend(themes::list(k, Key::Shapes).iter().map(|s| crate::gens::orn::shape_key(s)));
            keys.extend(themes::list(k, Key::Toppers).iter().map(|s| format!("orn.topper.{s}")));
            keys.extend(themes::list(k, Key::Decos).iter().map(|s| format!("orn.deco.{s}")));
        }
        keys.extend(["none"].iter().flat_map(|k| [format!("orn.topper.{k}"), format!("orn.deco.{k}")]));
        keys.extend(["ch.text", "ch.textDefault", "orn.line2", "orn.line2Ph", "text.font", "text.bold", "orn.textSize", "ch.inner"].map(String::from));
        keys.extend(INNERS.iter().map(|k| format!("orn.inner.{k}")));
        keys.sort();
        keys.dedup();
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
