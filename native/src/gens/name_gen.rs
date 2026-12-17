//! NAMEN-GENERATOR – Felder, Vorgaben und Grenzen wie src-ui/name.rs (Fenster, read()) + src-ui/namegl.rs (def,
//! load_inner, symbol_area, place, insert).
//! Die Rechnung (Typen, buildAt/buildName mit nameconnect.rs, polyclip.rs, shapes.rs) steht in der Leptos-Datei
//! src-ui/name.rs und ist dort nicht einzubinden: name_calc.rs ist eine wörtliche Kopie davon (von `type XY` bis vor
//! `previewSvg`), der Test `calc_is_the_app_code` hält sie Zeichen für Zeichen gleich.
//! Schrift wie traceGlyphs/traceText der App, hier aus der Schriftdatei (textshape.rs) statt im Browser; Symbole aus der
//! Formen-Bibliothek (shapelib.rs) und nameicons.rs, der SVG-Pfad wie getPointAtLength gleichmäßig abgetastet.
//! Symbole lassen sich in der Vorschau anklicken und ziehen; ein eigenes Symbol kommt aus einer SVG-Datei (svg_rings).
//! Aufs Bett wie place(): eine Gruppe in der Bettmitte (Schnitt, Gravur-Fläche, Ritzlinien); ein eigenes Teil
//! (Innenteil „separate part“) 8 mm darüber als zweite Gruppe.
use super::boxkit::area_lines;
use super::{check, form, num, Ctx, Generator, Layout, Line as GLine, Out as GOut, Part};
use crate::fontlib::{self, Fail, Src};
use crate::gcodesim::{mn, mx};
use crate::jsmath::{js_round, to_fixed};
use crate::nameconnect::{bounds, clip_lines, grow, outline_lines, overlap_scores, rotate_area, scale_area, scale_lines, union, ScoreLine};
use crate::polyclip::{self, Multi, Op};
use crate::shapes::{make_ellipse_points, make_rect_points, Pt};
use crate::textshape::{self, TextParams, FALLBACK_FONT};
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;

include!("name_calc.rs");

/// Bibliotheks-Formen, die der Namen-Generator anbietet (NAME_SYMBOLS in namegl.rs)
pub const NAME_SYMBOLS: [&str; 12] = ["heart", "star5", "star6", "moon", "drop", "leaf", "paw", "flower", "tree", "cloud", "bolt", "check"];
pub const CONNECT: [&str; 3] = ["none", "baseline", "outline"];
pub const INNER: [&str; 4] = ["engrave", "cut", "layer", "score"];
pub const HANGER: [&str; 4] = ["none", "ringLeft", "ringTop", "hole"];

/// def() in namegl.rs
fn defaults() -> Opts {
    Opts {
        text: "Andreas".into(),
        font: "Pacifico".into(),
        bold: false,
        height: 25.0,
        spacing: 0.0,
        connect: "baseline".into(),
        bar: 4.0,
        outline: 2.5,
        inner: "engrave".into(),
        syms: vec![Sym { id: "heart".into(), a: 1.0, x: -0.06, y: 0.0, s: 1.0, r: 0.0 }],
        hanger: "none".into(),
        hole_d: 4.0,
        score: true,
        thicken: 0.0,
        width: 0.0,
        own: Vec::new(),
    }
}

/// `+v || d` (num_or in namegl.rs)
fn num_or(v: &Value, d: f64) -> f64 {
    match v.as_f64() {
        Some(x) if x != 0.0 && !x.is_nan() => x,
        _ => match v.as_bool() {
            Some(true) => 1.0,
            _ => v.as_str().and_then(|s| s.trim().parse::<f64>().ok()).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(d),
        },
    }
}
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
fn sym_of(q: &Value) -> Option<Sym> {
    let id = q.get("id")?.as_str()?.to_string();
    let g = |k: &str| q.get(k).cloned().unwrap_or(Value::Null);
    Some(Sym { id, a: if truthy(&g("a")) { 1.0 } else { 0.0 }, x: num_or(&g("x"), 0.0), y: num_or(&g("y"), 0.0), s: num_or(&g("s"), 1.0), r: num_or(&g("r"), 0.0) })
}

impl Opts {
    /// wie read() im Fenster: Untergrenzen, Fettung höchstens 5 (die Felder halten die Werte schon in Grenzen)
    fn read(&self) -> Opts {
        let n = |v: f64, d: f64, lo: f64| if v.is_finite() { v.max(lo) } else { d };
        Opts {
            height: n(self.height, DEF_HEIGHT, 3.0),
            spacing: n(self.spacing, 0.0, -20.0),
            bar: n(self.bar, DEF_BAR, 0.5),
            outline: n(self.outline, DEF_OUTLINE, 0.3),
            hole_d: n(self.hole_d, DEF_HOLE, 1.0),
            thicken: mn(5.0, n(self.thicken, 0.0, 0.0)),
            width: n(self.width, 0.0, 0.0),
            ..self.clone()
        }
    }
}

// ------------------------------------------------------------------ Symbole

/// SVG-Pfad (100er-Feld, y nach unten) wie symbol_area: jeder Teilpfad ab „M“ gleichmäßig über die Länge abgetastet
/// (24 … 600 Punkte, etwa einer je Einheit), y nach oben, alle Teilpfade Gerade/Ungerade
pub fn sample_path(d: &str) -> Multi {
    let mut subs: Vec<String> = Vec::new();
    for ch in d.chars() {
        if ch == 'M' || subs.is_empty() {
            subs.push(String::new());
        }
        if let Some(s) = subs.last_mut() {
            s.push(ch);
        }
    }
    let mut rings: Vec<Vec<XY>> = Vec::new();
    for sub in subs.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let mut pts: Vec<XY> = Vec::new();
        let mut closed = false;
        for s in crate::importsvg::parse_path_data(sub, 0.01) {
            pts.extend(s.pts.iter().map(|q| [q.x, q.y]));
            closed |= s.closed;
        }
        if pts.len() < 2 {
            continue;
        }
        if closed && pts.first() != pts.last() {
            pts.push(pts[0]);
        }
        let seg: Vec<f64> = pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).collect();
        let l: f64 = seg.iter().sum();
        let n = mx(24.0, mn(600.0, l.ceil())) as usize;
        let mut out = Vec::with_capacity(n);
        let (mut k, mut at) = (0usize, 0.0);
        for i in 0..n {
            let want = (i as f64 / n as f64) * l;
            while k + 1 < seg.len() && at + seg[k] < want {
                at += seg[k];
                k += 1;
            }
            let t = if seg[k] > 0.0 { ((want - at) / seg[k]).clamp(0.0, 1.0) } else { 0.0 };
            let (a, b) = (pts[k], pts[k + 1]);
            out.push([a[0] + (b[0] - a[0]) * t, -(a[1] + (b[1] - a[1]) * t)]);
        }
        if out.len() >= 3 {
            rings.push(out);
        }
    }
    match rings.len() {
        0 => Vec::new(),
        1 => vec![rings],
        _ => polyclip::run(Op::Xor, &rings.into_iter().map(|r| vec![vec![r]]).collect::<Vec<Multi>>()).unwrap_or_default(),
    }
}

/// SVG-Pfad eines Symbols: zuerst die Formen-Bibliothek, dann die Namen-Symbole (symbol() in namegl.rs)
pub fn symbol_d(id: &str) -> Option<String> {
    if let Some(s) = crate::shapelib::shapes().into_iter().find(|s| s.id == id) {
        return Some(s.d);
    }
    crate::nameicons::table().ok()?.as_array()?.iter().find(|v| v["id"] == id).and_then(|v| v["d"].as_str().map(String::from))
}

/// Raster der Symbole wie ctx(): erst die Namen-Symbole (ng.ic.*), dann die Bibliotheks-Formen (sl.*)
pub fn symbol_list() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = crate::nameicons::table()
        .ok()
        .and_then(|t| t.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|x| x["id"].as_str().map(|id| (id.to_string(), format!("ng.ic.{id}"))))
        .collect();
    v.extend(NAME_SYMBOLS.iter().map(|s| (s.to_string(), format!("sl.{s}"))));
    v
}

/// SVG-Datei → geschlossene Konturen (mm, y nach oben), höchstens 200 Stück mit je etwa 400 Punkten (svg_rings der App)
pub fn svg_rings(text: &str) -> Vec<Vec<XY>> {
    let Ok(d) = crate::svgdoc::read(text) else { return Vec::new() };
    let mut rings: Vec<Vec<XY>> = d.paths.iter().filter(|p| p.closed && p.pts.len() >= 3).map(|p| p.pts.iter().map(|&(x, y)| [x, y]).collect()).collect();
    for c in &d.circles {
        let [cx, cy, r] = c.c;
        rings.push(
            (0..48)
                .map(|i| {
                    let a = (i as f64 / 48.0) * std::f64::consts::PI * 2.0;
                    [cx + r * a.cos(), cy + r * a.sin()]
                })
                .collect(),
        );
    }
    rings.truncate(200);
    for r in &mut rings {
        let k = r.len().div_ceil(400);
        if k > 1 {
            *r = r.iter().step_by(k).copied().collect();
        }
    }
    rings
}

/// liegt der Punkt in der Fläche (gerade/ungerade über alle Ringe)?
fn hits(m: &Multi, q: XY) -> bool {
    let mut on = false;
    for r in m.iter().flatten() {
        let mut j = r.len().wrapping_sub(1);
        for i in 0..r.len() {
            let ([ax, ay], [bx, by]) = (r[j], r[i]);
            if (ay > q[1]) != (by > q[1]) && q[0] < ax + (q[1] - ay) * (bx - ax) / (by - ay) {
                on = !on;
            }
            j = i;
        }
    }
    on
}

// ------------------------------------------------------------------ Schrift

/// Text-Konturen (Gerade/Ungerade) als Fläche wie text_region; offene Linien zählen nicht
fn text_region(t: &textshape::Traced) -> Multi {
    let rings: Vec<Vec<XY>> = t.loops.iter().enumerate().filter(|(i, l)| l.len() >= 3 && t.closed.get(*i).copied() != Some(false)).map(|(_, l)| l.clone()).collect();
    match rings.len() {
        0 => Vec::new(),
        1 => vec![rings],
        _ => polyclip::run(Op::Xor, &rings.into_iter().map(|r| vec![vec![r]]).collect::<Vec<Multi>>()).unwrap_or_default(),
    }
}

/// eine fehlende Schrift nachzeichnen (wie trace() in namegl.rs): "G" = Buchstaben einzeln (None bei Einzellinien-Schrift),
/// "T" = ganzer Text als Fläche + „Einzellinien-Schrift“. Zweiter Wert: Ersatzschrift genommen
fn trace_kind(kind: &str, tp: &str, tr: &mut Traced) -> Result<bool, Fail> {
    let p = TextParams::from_json(&serde_json::from_str::<Value>(tp).unwrap_or(Value::Null));
    if kind == "G" {
        let got = fontlib::resolve(&p.font, p.bold, false, true)?;
        let g = match &got.src {
            Src::SingleLine => None,
            Src::Bytes(b) => Some(textshape::trace_glyphs(b, &p).map_err(Fail::Load)?),
        };
        tr.glyphs.insert(tp.to_string(), g);
        Ok(got.missing)
    } else {
        let (t, missing) = fontlib::trace(&p, true)?;
        let open = t.closed.iter().any(|c| !c);
        tr.text.insert(tp.to_string(), (text_region(&t), open));
        Ok(missing)
    }
}

// ------------------------------------------------------------------ Aufs Bett

/// Teile wie place() in namegl.rs: Schnitt + Gravur-Fläche + Ritzlinien als eine Gruppe in der Bettmitte; ein eigenes
/// Teil (top) um die doppelte Hebung darüber, die Ritzlinien dann dort. Dritter Wert: diese Hebung (mm)
fn layout_of(r: &Res, bed: XY, label: &str) -> (Vec<Part>, Layout, f64) {
    let u = union(&[r.cut.clone(), r.engrave.clone(), r.top.clone()]).unwrap_or_default();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in &u {
        if let Some(r0) = p.first() {
            for &[x, y] in r0 {
                x0 = mn(x0, x);
                x1 = mx(x1, x);
                y0 = mn(y0, y);
                y1 = mx(y1, y);
            }
        }
    }
    let has_top = !r.top.is_empty();
    let lift = if has_top { (y1 - y0 + 8.0) / 2.0 } else { 0.0 };
    let dx = bed[0] / 2.0 - (x0 + x1) / 2.0;
    let dy = bed[1] / 2.0 - (y0 + y1) / 2.0 - lift;
    let label: String = label.chars().take(40).collect();
    let score = |up: f64| -> Vec<GLine> { r.lines.iter().map(|l| GLine { pts: l.pts.iter().map(|&[x, y]| [x, y + up]).collect(), closed: l.closed, mode: "engrave" }).collect() };
    let mut main = area_lines(&r.cut, [0.0, 0.0]);
    main.extend(area_lines(&r.engrave, [0.0, 0.0]).into_iter().map(|l| GLine { mode: "engraveArea", ..l }));
    let mut parts = Vec::new();
    if !r.lines_top {
        main.extend(score(0.0));
    }
    parts.push(Part { lines: main, label: label.clone() });
    if has_top {
        let mut top = area_lines(&r.top, [0.0, 2.0 * lift]);
        if r.lines_top {
            top.extend(score(2.0 * lift));
        }
        parts.push(Part { lines: top, label });
    }
    (parts, Layout::Offset([dx, dy]), 2.0 * lift)
}

// ------------------------------------------------------------------ Kacheln der Symbole

/// was in den Kacheln angeklickt wurde
enum Pick {
    Id(String),
    Own,
}
/// fertige Kachel: Kennung, Text-Schlüssel, Umrisse und Füllung (100er-Feld, y nach oben)
struct Tile {
    id: String,
    key: String,
    rings: Multi,
    tris: Vec<[XY; 3]>,
}
/// einmal gerechnet für das ganze Programm
fn tiles() -> &'static [Tile] {
    static T: std::sync::OnceLock<Vec<Tile>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let one = |(id, key): (String, String)| {
            let rings = symbol_d(&id).map(|d| sample_path(&d)).unwrap_or_default();
            let tris = super::look::even_odd(&rings.iter().flatten().map(Vec::as_slice).collect::<Vec<_>>());
            Tile { id, key, rings, tris }
        };
        symbol_list().into_iter().map(one).collect()
    })
}
/// Raster wie #ng-grid der App: 36er-Kacheln, am Ende das eigene SVG
fn tiles_ui(ui: &mut egui::Ui, tx: &crate::texts::Texts) -> Option<Pick> {
    use crate::theme::{ACCENT, BG_PANEL2, BORDER, TEXT};
    let mut hit = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        let tile = |ui: &mut egui::Ui, tip: String| {
            let (r, resp) = ui.allocate_exact_size(egui::Vec2::splat(36.0), egui::Sense::click());
            let edge = if resp.hovered() { ACCENT } else { BORDER };
            ui.painter().rect(r, 6, BG_PANEL2, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
            (r, resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked())
        };
        for t in tiles() {
            let (r, clicked) = tile(ui, tx.t(&t.key));
            let at = |q: &XY| r.min + egui::vec2(5.0 + q[0] as f32 * 0.26, 5.0 - q[1] as f32 * 0.26);
            let mut m = egui::Mesh::default();
            for q in t.tris.iter().flatten() {
                m.colored_vertex(at(q), TEXT);
            }
            m.indices = (0..m.vertices.len() as u32).collect();
            ui.painter().add(egui::Shape::mesh(m));
            // dünne Linie darüber: glatte Ränder
            for ring in t.rings.iter().flatten() {
                ui.painter().add(egui::Shape::closed_line(ring.iter().map(at).collect(), egui::Stroke::new(0.7, TEXT)));
            }
            if clicked {
                hit = Some(Pick::Id(t.id.clone()));
            }
        }
        let (r, clicked) = tile(ui, tx.t("ng.ownSym"));
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "SVG\n+", egui::FontId::proportional(10.0), TEXT);
        if clicked {
            hit = Some(Pick::Own);
        }
    });
    hit
}

pub struct NameGen {
    o: Opts,
    traced: RefCell<Traced>,
    /// Ersatzschrift genommen je Schrift
    missing: RefCell<HashMap<String, bool>>,
    syms: RefCell<HashMap<String, Multi>>,
    /// letztes fertiges Ergebnis (Symbol hinten anfügen)
    last: RefCell<Option<Res>>,
    /// so viel höher als der Schnitt liegt das eigene Teil in der Vorschau (mm)
    up: std::cell::Cell<f64>,
    /// gezogenes Symbol: Nummer, Anfang in mm
    drag: Option<(usize, XY)>,
    /// gewähltes Symbol (Vorschau); None = keins, dann gibt es auch keine Felder dafür
    sel: Option<usize>,
    /// im gewählten SVG war keine geschlossene Form
    own_none: bool,
}

impl Default for NameGen {
    fn default() -> Self {
        NameGen {
            o: defaults(),
            traced: RefCell::new(Traced::default()),
            missing: RefCell::new(HashMap::new()),
            syms: RefCell::new(HashMap::new()),
            last: RefCell::new(None),
            up: Default::default(),
            drag: None,
            sel: None,
            own_none: false,
        }
    }
}

impl NameGen {
    fn sym_area(&self, id: &str) -> Multi {
        if let Some(m) = self.syms.borrow().get(id) {
            return m.clone();
        }
        let m = symbol_d(id).map(|d| sample_path(&d)).unwrap_or_default();
        self.syms.borrow_mut().insert(id.to_string(), m.clone());
        m
    }

    /// Rechnung mit Schrift-Quelle `need` (für die Tests auch feste Umrisse): wie das Fenster so lange, bis nichts mehr fehlt
    fn result(&self, o: &Opts, need: &mut dyn FnMut(&str, &str, &mut Traced) -> Result<(), String>) -> Result<Option<Res>, String> {
        let sa = |id: &str| self.sym_area(id);
        let mut tr = self.traced.borrow_mut();
        if tr.glyphs.len() + tr.text.len() > 60 {
            *tr = Traced::default();
        }
        for _ in 0..4 {
            match build_name(o, &tr, &sa) {
                Out::Done(r) => return Ok(Some(r)),
                Out::Fail => return Ok(None),
                Out::Need(k, tp) => need(&k, &tp, &mut tr)?,
            }
        }
        Ok(None)
    }

    /// fertiges Ergebnis → Teile, Hinweise, Meldung (info/warn/insert in name.rs und namegl.rs)
    fn out_of(&self, c: &Ctx, o: &Opts, r: &Res, mut warn: Vec<String>) -> GOut {
        let tx = c.tx;
        if r.cut.is_empty() {
            return GOut { warn, ..Default::default() };
        }
        let mut info = tx.tv("ng.info", &[("w", to_fixed(r.w, 1)), ("h", to_fixed(r.h, 1))]);
        if !r.lines.is_empty() {
            info.push_str(" · ");
            info.push_str(&tx.tv("ng.lines", &[("n", r.lines.len().to_string())]));
        }
        if r.open_font {
            warn.push(tx.t("ng.openFont"));
        } else if r.pieces > 1 {
            warn.push(tx.tv("ng.pieces", &[("n", r.pieces.to_string())]));
        }
        let (parts, layout, up) = layout_of(r, c.bed, &o.text);
        self.up.set(up);
        let key = if r.top.is_empty() { "ng.done" } else { "ng.doneLayer" };
        GOut { parts, layout, info: vec![info], warn, done: tx.tv(key, &[("w", to_fixed(r.w, 1)), ("h", to_fixed(r.h, 1))]) }
    }

    /// Symbol unter dem Punkt (mm in der Vorschau), das oberste zuerst; auch im eigenen Teil darüber
    fn sym_at(&self, q: XY) -> Option<usize> {
        let last = self.last.borrow();
        let r = last.as_ref().filter(|r| r.syms.len() == self.o.syms.len())?;
        (0..r.syms.len()).rev().find(|&i| hits(&r.syms[i], q) || (self.up.get() > 0.0 && hits(&r.syms[i], [q[0], q[1] - self.up.get()])))
    }
    /// Symbol um (dx, dy) mm verschieben (die Lage ist in Teilen der Schrifthöhe gespeichert)
    fn move_sym(&mut self, i: usize, d: XY) {
        let unit = self.last.borrow().as_ref().map_or(0.0, |r| r.unit);
        if let Some(q) = self.o.syms.get_mut(i).filter(|_| unit > 0.0 && d[0].abs() + d[1].abs() > 0.01) {
            q.x += d[0] / unit;
            q.y += d[1] / unit;
        }
    }
    /// eigenes Symbol aus einer SVG-Datei: die neue ersetzt die alte, auch wenn sie keine Form hat
    fn set_own(&mut self, text: &str) {
        self.o.own = svg_rings(text);
        self.own_none = self.o.own.is_empty();
        if !self.own_none {
            self.add_sym("own".into());
        }
    }
    fn pick_own(&mut self) {
        let exts = crate::import::dialog_exts(&["svg"]);
        let list: Vec<&str> = exts.iter().map(String::as_str).collect();
        let Some(p) = crate::filedlg::FileDialog::new().add_filter("SVG", &list).pick_file() else { return };
        let ok = std::fs::metadata(&p).is_ok_and(|m| m.len() <= crate::import::MAX_FILE);
        let text = ok.then(|| std::fs::read(&p).ok()).flatten().map(|b| crate::import::decode_text(&b)).unwrap_or_default();
        self.set_own(&text);
    }

    /// Symbol hinzufügen: hinten an den Namen bzw. hinter das letzte Symbol, leicht überlappend (add_sym)
    fn add_sym(&mut self, id: String) {
        let mut x = -0.06;
        if let Some(r) = self.last.borrow().as_ref() {
            if r.unit > 0.0 {
                if let Ok(u) = union(&[r.cut.clone(), r.top.clone()]) {
                    x = (bounds(&u).x1 - r.origin_r) / r.unit - 0.12;
                }
            }
        }
        self.o.syms.push(Sym { id, a: 1.0, x, y: 0.0, s: 1.0, r: 0.0 });
        self.sel = Some(self.o.syms.len() - 1);
    }
}

impl Generator for NameGen {
    fn look(&self, _c: &Ctx, _out: &super::Out) -> super::look::Look {
        // wie name.rs der App: Holz, obere Schicht creme
        use super::look::*;
        Look::wood().with_parts(vec![Paint::wood(), Paint::wood().fill(CREAM, BURN)])
    }
    fn key(&self) -> &'static str {
        "nameGen"
    }
    fn opened(&mut self, _a: &super::around::Around) {
        self.drag = None;
        self.own_none = false;
    }
    fn has_overlay(&self) -> bool {
        true
    }
    /// Symbol anklicken = auswählen, ziehen = verschieben; das gewählte ist blau gestrichelt umrandet
    fn overlay_takes(&self, r: &egui::Response, m: &super::look::MapMm) -> bool {
        self.drag.is_some() || r.ctx.input(|i| i.pointer.press_origin()).is_some_and(|q| self.sym_at(m.mm(q)).is_some())
    }
    fn overlay(&mut self, p: &egui::Painter, r: &egui::Response, m: &super::look::MapMm) {
        if r.drag_started_by(egui::PointerButton::Primary) {
            let at = r.ctx.input(|i| i.pointer.press_origin()).map(|q| m.mm(q));
            self.drag = at.and_then(|q| self.sym_at(q).map(|i| (i, q)));
        } else if r.clicked() {
            // daneben geklickt = keins mehr gewählt
            self.sel = r.interact_pointer_pos().and_then(|q| self.sym_at(m.mm(q)));
        }
        let here = r.hover_pos().or(r.interact_pointer_pos()).map(|q| m.mm(q));
        let mut d = [0.0, 0.0];
        if let Some((i, a)) = self.drag {
            self.sel = Some(i);
            if let Some(q) = here {
                d = [q[0] - a[0], q[1] - a[1]];
            }
            if r.drag_stopped() {
                self.drag = None;
                self.move_sym(i, d);
                return;
            }
            if !r.dragged() {
                self.drag = None;
            }
        }
        if self.drag.is_some() || here.is_some_and(|q| self.sym_at(q).is_some()) {
            r.ctx.set_cursor_icon(egui::CursorIcon::Move);
        }
        let last = self.last.borrow();
        let Some(area) = last.as_ref().filter(|r| r.syms.len() == self.o.syms.len()).and_then(|r| r.syms.get(self.sel?)) else { return };
        let stroke = egui::Stroke::new(1.5, egui::Color32::from_rgb(0x4e, 0xa8, 0xff));
        for ring in area.iter().flatten().filter(|r| r.len() > 2) {
            let mut v: Vec<egui::Pos2> = ring.iter().map(|q| m.to([q[0] + d[0], q[1] + d[1]])).collect();
            v.push(v[0]);
            p.extend(egui::Shape::dashed_line(&v, stroke, 5.0, 4.0));
        }
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_namegen"
    }
    fn title_key(&self) -> &'static str {
        "ngen.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("ng.desc")
    }
    fn place_key(&self) -> &'static str {
        "ng.place"
    }
    fn reset(&mut self) {
        self.o = defaults();
        self.sel = None;
    }
    /// load_inner(): ältere Fassungen (front/back → syms), Werte nur mit passender Art, Symbole und eigene Ringe bereinigt;
    /// danach die Grenzen von read() und der Felder
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        if !s.is_object() {
            return;
        }
        let o = &mut self.o;
        super::take_text(&s, "text", &mut o.text, 60);
        super::take_text(&s, "font", &mut o.font, 80);
        super::take_bool(&s, "bold", &mut o.bold);
        super::take_bool(&s, "score", &mut o.score);
        super::take_enum(&s, "connect", &mut o.connect, &CONNECT);
        super::take_enum(&s, "inner", &mut o.inner, &INNER);
        super::take_enum(&s, "hanger", &mut o.hanger, &HANGER);
        for (k, v, lo, hi) in [
            ("height", &mut o.height, 3.0, 1000.0),
            ("spacing", &mut o.spacing, -20.0, 100.0),
            ("bar", &mut o.bar, 0.5, 100.0),
            ("outline", &mut o.outline, 0.3, 100.0),
            ("holeD", &mut o.hole_d, 1.0, 100.0),
            ("thicken", &mut o.thicken, 0.0, 5.0),
            ("width", &mut o.width, 0.0, 2000.0),
        ] {
            if let Some(x) = s.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite()) {
                *v = x.clamp(lo, hi);
            }
        }
        match s.get("syms") {
            Some(Value::Array(a)) => o.syms = a.iter().filter(|q| truthy(q)).filter_map(sym_of).collect(),
            _ if s.get("front").is_some() || s.get("back").is_some() => {
                o.syms.clear();
                let mut old = |k: &str, a: f64, x: f64| {
                    if let Some(id) = s.get(k).filter(|v| truthy(v)).and_then(|v| v.as_str()) {
                        o.syms.push(Sym { id: id.into(), a, x, y: 0.0, s: 1.0, r: 0.0 });
                    }
                };
                old("front", 0.0, -1.0);
                old("back", 1.0, -0.06);
            }
            _ => {}
        }
        if let Some(a) = s.get("own").and_then(|v| v.as_array()) {
            o.own = a
                .iter()
                .filter_map(|r| r.as_array())
                .map(|r| {
                    r.iter()
                        .filter_map(|q| {
                            let q = q.as_array()?;
                            let (x, y) = (q.first()?.as_f64()?, q.get(1)?.as_f64()?);
                            (x.is_finite() && y.is_finite()).then_some([x, y])
                        })
                        .collect()
                })
                .collect();
        }
        for q in &mut o.syms {
            q.s = q.s.clamp(0.1, 4.0);
        }
        self.sel = None;
    }
    fn save(&self) -> String {
        serde_json::to_string(&self.o.read()).unwrap_or_default()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        let o = &mut self.o;
        form::card(ui, tx, "text");
        // der Name groß über beide Spalten
        form::wide(ui, "name", |ui| ui.add(egui::TextEdit::singleline(&mut o.text).char_limit(60).font(egui::FontId::proportional(18.0)).desired_width(form::FULL)));
        ui.label(tx.t("text.font"));
        crate::textwin::font_combo(ui, tx, "ng-font", &mut o.font);
        ui.end_row();
        check(ui, tx.t("text.bold"), &mut o.bold);
        num(ui, tx.t("ng.thicken"), &mut o.thicken, 0.0, 5.0, 0.1, "mm");
        num(ui, tx.t("ng.spacing"), &mut o.spacing, -20.0, 100.0, 0.1, "mm");
        form::card(ui, tx, "layout");
        super::pick(ui, tx, "ng-con", tx.t("ng.connect"), &mut o.connect, &CONNECT, "ng.con.");
        if o.connect == "baseline" {
            num(ui, tx.t("ng.bar"), &mut o.bar, 0.5, 100.0, 0.5, "mm");
        }
        if o.connect == "outline" {
            num(ui, tx.t("ng.outline"), &mut o.outline, 0.3, 100.0, 0.5, "mm");
            super::pick(ui, tx, "ng-inner", tx.t("ng.inner"), &mut o.inner, &INNER, "ng.inner.");
        }
        ui.label(tx.t("ng.score")).on_hover_text(tx.t("ng.scoreTip"));
        super::tick(ui, true, &mut o.score);
        form::card(ui, tx, "size");
        // fertige Breite bestimmt dann die Höhe
        super::num_on(ui, !(o.width > 0.0), tx.t("ng.height"), &mut o.height, 3.0, 1000.0, 1.0, "mm");
        num(ui, tx.t("ng.width"), &mut o.width, 0.0, 2000.0, 1.0, "mm");
        // Symbole als Kacheln: ein Klick fügt an; das in der Vorschau gewählte in Größe und Drehung ändern oder entfernen
        form::card_named(ui, tx.t("ng.symbols"));
        match form::wide(ui, "symbols", |ui| tiles_ui(ui, tx)) {
            Some(Pick::Own) => self.pick_own(),
            Some(Pick::Id(id)) => self.add_sym(id),
            None => {}
        }
        if self.own_none {
            form::note(ui, tx.t("ng.ownNone"), crate::theme::WARNING, false);
        }
        super::boxkit::hint(ui, tx.t("ng.symHint"));
        self.sel = self.sel.filter(|&i| i < self.o.syms.len());
        if let Some(i) = self.sel {
            let q = &mut self.o.syms[i];
            let mut pct = js_round(q.s * 100.0);
            if num(ui, tx.t("ng.symSize"), &mut pct, 10.0, 400.0, 5.0, "%") {
                q.s = mn(4.0, pct / 100.0);
            }
            num(ui, tx.t("ng.symRot"), &mut q.r, -360.0, 360.0, 15.0, "°");
            ui.label("");
            if form::right(ui, |ui| ui.button(tx.t("ng.symDel")).clicked()) {
                self.o.syms.remove(i);
                self.sel = None;
            }
            ui.end_row();
        }
        let o = &mut self.o;
        form::card(ui, tx, "hang");
        super::pick(ui, tx, "ng-hang", tx.t("ng.hanger"), &mut o.hanger, &HANGER, "ng.hang.");
        if o.hanger != "none" {
            num(ui, tx.t("ng.holeD"), &mut o.hole_d, 1.0, 100.0, 0.5, "mm");
        }
    }
    fn build(&self, c: &Ctx) -> GOut {
        let tx = c.tx;
        let o = self.o.read();
        if o.text.trim().is_empty() {
            return GOut::default();
        }
        let mut warn: Vec<String> = Vec::new();
        let mut fail: Option<Fail> = None;
        let missing = &self.missing;
        let mut need = |k: &str, tp: &str, tr: &mut Traced| -> Result<(), String> {
            match trace_kind(k, tp, tr) {
                Ok(m) => {
                    let font = serde_json::from_str::<Value>(tp).ok().and_then(|v| v["font"].as_str().map(String::from)).unwrap_or_default();
                    missing.borrow_mut().insert(font, m);
                    Ok(())
                }
                Err(e) => {
                    fail = Some(e);
                    Err(String::new())
                }
            }
        };
        let r = self.result(&o, &mut need);
        if let Some(e) = fail {
            warn.push(match e {
                Fail::Load(e) => tx.tv("text.fontLoadError", &[("e", e)]),
                _ => tx.t("nat.fontsMissing"),
            });
            return GOut { warn, ..Default::default() };
        }
        let Ok(Some(r)) = r else { return GOut::default() };
        if self.missing.borrow().get(&o.font).copied().unwrap_or(false) {
            warn.push(tx.tv("text.fontMissing", &[("font", o.font.clone()), ("fallback", FALLBACK_FONT.into())]));
        }
        *self.last.borrow_mut() = Some(r.clone());
        self.out_of(c, &o, &r, warn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [600.0, 400.0], mode: "laser", tool_d: None }
    }

    /// Ausschnitt von src-ui/name.rs, der in name_calc.rs kopiert ist
    fn app_slice() -> String {
        let app = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src-ui/name.rs")).unwrap();
        let a = app.find("type XY = [f64; 2];").unwrap();
        let b = app.find("/// previewSvg() aus nameGen.ts").unwrap();
        app[a..b].to_string()
    }

    #[test]
    fn calc_is_the_app_code() {
        assert_eq!(include_str!("name_calc.rs"), app_slice(), "name_calc.rs weicht von src-ui/name.rs ab – neu kopieren");
    }

    /// jede Kachel hat ein Bild im 100er-Feld und einen Namen
    #[test]
    fn every_symbol_tile_has_a_picture() {
        assert!(tiles().len() > 20);
        for t in tiles() {
            let b = bounds(&t.rings);
            assert!(!t.tris.is_empty() && b.x0 > -3.0 && b.x1 < 103.0 && b.y0 > -103.0 && b.y1 < 3.0, "{} {b:?}", t.id);
        }
        assert!(crate::gens::boxkit::missing(&tiles().iter().map(|t| t.key.clone()).collect::<Vec<_>>()).is_empty());
    }

    #[test]
    fn defaults_limits_and_old_values() {
        let mut g = NameGen::default();
        assert_eq!(g.o, defaults());
        let saved: Value = serde_json::from_str(&g.save()).unwrap();
        let keys: Vec<&String> = saved.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["text", "font", "bold", "height", "spacing", "connect", "bar", "outline", "inner", "syms", "hanger", "holeD", "score", "thicken", "width", "own"]);
        assert_eq!(saved["syms"], json!([{ "id": "heart", "a": 1.0, "x": -0.06, "y": 0.0, "s": 1.0, "r": 0.0 }]));
        g.load(r#"{"text":"Bo","height":1,"spacing":-50,"thicken":9,"connect":"outline","inner":"bad","hanger":"ringTop","holeD":"x",
            "syms":[{"id":"star5","a":true,"x":"0.5","s":0},null,{"x":1},{"id":"moon","r":30}],"own":[[[0,0],[1,"a"],[2,2]],"x"]}"#);
        assert_eq!((g.o.height, g.o.spacing, g.o.thicken, g.o.hole_d), (3.0, -20.0, 5.0, 4.0));
        assert_eq!((g.o.connect.as_str(), g.o.inner.as_str(), g.o.hanger.as_str()), ("outline", "engrave", "ringTop"));
        assert_eq!(g.o.syms, vec![Sym { id: "star5".into(), a: 1.0, x: 0.5, y: 0.0, s: 1.0, r: 0.0 }, Sym { id: "moon".into(), a: 0.0, x: 0.0, y: 0.0, s: 1.0, r: 30.0 }]);
        assert_eq!(g.o.own, vec![vec![[0.0, 0.0], [2.0, 2.0]]]);
        // ältere Fassung: ein Symbol vorn und eins hinten
        let mut g = NameGen::default();
        g.load(r#"{"front":"cat","back":"heart","template":"ball"}"#);
        assert_eq!(g.o.syms, vec![Sym { id: "cat".into(), a: 0.0, x: -1.0, y: 0.0, s: 1.0, r: 0.0 }, Sym { id: "heart".into(), a: 1.0, x: -0.06, y: 0.0, s: 1.0, r: 0.0 }]);
        // read(): Untergrenzen
        let o = Opts { height: f64::NAN, bar: 0.1, outline: 0.0, hole_d: 0.2, width: -3.0, ..defaults() }.read();
        assert_eq!((o.height, o.bar, o.outline, o.hole_d, o.width), (25.0, 0.5, 0.3, 1.0, 0.0));
    }

    #[test]
    fn symbols_are_sampled_like_the_browser() {
        // Quadrat 0…80 (Länge 320): 320 Punkte, je einer pro Einheit, y nach oben
        let m = sample_path("M10 10 L90 10 L90 90 L10 90 Z");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0][0].len(), 320);
        assert_eq!(m[0][0][0], [10.0, -10.0]);
        assert_eq!(m[0][0][1], [11.0, -10.0]);
        assert_eq!(m[0][0][80], [90.0, -10.0]);
        // zweiter Teilpfad = Loch (Gerade/Ungerade)
        let m = sample_path("M10 10 L90 10 L90 90 L10 90 Z M40 40 L60 40 L60 60 L40 60 Z");
        assert_eq!((m.len(), m[0].len()), (1, 2));
        // alle Symbole des Rasters haben eine Fläche und Texte
        let tx = Texts::new("en");
        for (id, k) in symbol_list() {
            assert!(!sample_path(&symbol_d(&id).unwrap()).is_empty(), "{id}");
            assert_ne!(tx.t(&k), k, "{k}");
        }
        assert_eq!(symbol_list().len(), 22);
    }

    /// feste Umrisse statt Schrift: zwei Buchstaben (Quadrate 10 × 25, 2 mm überlappend), unten bei y = 0
    fn sq(x: f64, w: f64, h: f64) -> Multi {
        vec![vec![vec![[x, 0.0], [x + w, 0.0], [x + w, h], [x, h]]]]
    }
    fn fixed_need(k: &str, tp: &str, tr: &mut Traced) -> Result<(), String> {
        let p: Value = serde_json::from_str(tp).unwrap();
        let h = p["heightMm"].as_f64().unwrap();
        let k1 = h / 25.0;
        let glyphs = vec![sq(0.0, 10.0 * k1, h), Vec::new(), sq(8.0 * k1, 10.0 * k1, h)];
        if k == "G" {
            tr.glyphs.insert(tp.into(), Some(glyphs));
        } else {
            tr.text.insert(tp.into(), (union(&glyphs).unwrap(), false));
        }
        Ok(())
    }

    #[test]
    fn build_matches_the_app_calculation_with_fixed_outlines() {
        let g = NameGen::default();
        let tx = Texts::new("en");
        let c = ctx(&tx);
        // Grundlinie, Ritzlinien, kein Symbol: Buchstaben + Steg, Ritzlinien an der Überlappung
        let o = Opts { syms: vec![], ..defaults() }.read();
        let r = g.result(&o, &mut fixed_need).unwrap().unwrap();
        let letters = union(&[sq(0.0, 10.0, 25.0), sq(8.0, 10.0, 25.0)]).unwrap();
        let bar = rbox(2.0, -2.4, 16.0, 1.6, 2.0);
        let want = drop_pinholes(&union(&[letters.clone(), bar]).unwrap(), 4.0);
        assert_eq!(r.cut, want);
        let scores = overlap_scores(&[sq(0.0, 10.0, 25.0), sq(8.0, 10.0, 25.0)], 0.3, 0.8).unwrap();
        assert!(!scores.is_empty());
        let pts = |l: &[ScoreLine]| l.iter().map(|x| (x.pts.clone(), x.closed)).collect::<Vec<_>>();
        assert_eq!(pts(&r.lines), pts(&clip_lines(&scores, &want, 0.2)));
        assert_eq!((r.w, r.h, r.pieces, r.lines_top), (18.0, 27.4, 1, false));
        let out = g.out_of(&c, &o, &r, vec![]);
        assert_eq!(out.parts.len(), 1);
        assert_eq!(out.parts[0].label, "Andreas");
        let b = bounds(&want);
        assert_eq!(out.layout, Layout::Offset([300.0 - (b.x0 + b.x1) / 2.0, 200.0 - (b.y0 + b.y1) / 2.0]));
        assert_eq!(out.parts[0].lines.iter().filter(|l| l.mode == "engrave").count(), r.lines.len());
        assert_eq!(out.done, tx.tv("ng.done", &[("w", "18.0".into()), ("h", "27.4".into())]));

        // Umriss mit eigenem Teil + Ring oben: zwei Gruppen, das obere 8 mm über dem Schnitt
        let o = Opts { syms: vec![], connect: "outline".into(), inner: "layer".into(), hanger: "ringTop".into(), ..defaults() }.read();
        let r = g.result(&o, &mut fixed_need).unwrap().unwrap();
        let shape = drop_pinholes(&letters, 4.0);
        let outer = solid(&grow(&shape, 2.5, false)).unwrap();
        assert_eq!(r.top, shape);
        assert!(r.lines_top);
        let ob = bounds(&outer);
        let mut hi = [(ob.x0 + ob.x1) / 2.0, ob.y1];
        for q in &outer[0][0] {
            if q[1] > hi[1] - 1e-9 {
                hi = *q;
            }
        }
        let r_out = 2.0 + 2.0;
        let (cx, cy) = (hi[0], hi[1] + r_out - r_out * 0.45);
        assert_eq!(r.cut, diff(&union(&[outer, disk(cx, cy, r_out)]).unwrap(), &disk(cx, cy, 2.0)).unwrap());
        let out = g.out_of(&c, &o, &r, vec![]);
        assert_eq!(out.parts.len(), 2);
        let lift = (r.h + 8.0) / 2.0;
        assert_eq!(out.parts[1].lines[0].pts[0], [r.top[0][0][0][0], r.top[0][0][0][1] + 2.0 * lift]);
        assert!(out.done.starts_with(&tx.t("ng.doneLayer")[..10]));

        // fertige Breite: genau 120 mm, Symbol mit Herz
        let o = Opts { width: 120.0, ..defaults() }.read();
        let r = g.result(&o, &mut fixed_need).unwrap().unwrap();
        assert!((r.w - 120.0).abs() < 1e-9, "{}", r.w);
        assert_eq!(r.syms.len(), 1);
        assert!(!r.syms[0].is_empty());
    }

    /// Symbol in der Vorschau treffen und ziehen: danach liegt es genau um die gezogene Strecke versetzt
    #[test]
    fn symbols_move_with_the_mouse() {
        let mut g = NameGen { o: Opts { connect: "none".into(), ..defaults() }, ..Default::default() };
        let tx = Texts::new("en");
        let calc = |g: &NameGen| {
            let r = g.result(&g.o.read(), &mut fixed_need).unwrap().unwrap();
            g.out_of(&ctx(&tx), &g.o, &r, vec![]);
            *g.last.borrow_mut() = Some(r.clone());
            bounds(&r.syms[0])
        };
        let a = calc(&g);
        let mid = [(a.x0 + a.x1) / 2.0, (a.y0 + a.y1) / 2.0];
        assert_eq!(g.sym_at(mid), Some(0));
        assert_eq!(g.sym_at([a.x1 + 5.0, mid[1]]), None);
        g.move_sym(0, [7.5, -4.0]);
        let b = calc(&g);
        assert!((b.x0 - a.x0 - 7.5).abs() < 1e-9 && (b.y0 - a.y0 + 4.0).abs() < 1e-9, "{a:?} {b:?}");
        // zu kurz gezogen = nur ausgewählt
        let before = g.o.clone();
        g.move_sym(0, [0.004, 0.004]);
        assert_eq!(g.o, before);
    }

    /// eigenes SVG: geschlossene Formen und Kreise, offene Linien zählen nicht; ohne Form nur ein Hinweis
    #[test]
    fn own_symbol_from_an_svg_file() {
        let mut g = NameGen::default();
        g.set_own(r#"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="20mm" viewBox="0 0 40 20"><rect x="0" y="0" width="20" height="20"/><circle cx="30" cy="10" r="5"/><path d="M0 0 L5 5"/></svg>"#);
        assert_eq!((g.o.own.len(), g.o.own[1].len(), g.own_none), (2, 48, false));
        assert_eq!((g.o.syms.len(), g.o.syms[1].id.as_str(), g.sel), (2, "own", Some(1)));
        let r = g.result(&g.o.read(), &mut fixed_need).unwrap().unwrap();
        assert!(!r.syms[1].is_empty());
        let back = NameGen { o: { let mut h = NameGen::default(); h.load(&g.save()); h.o }, ..Default::default() };
        assert_eq!(back.o.own, g.o.own);
        g.set_own("<svg></svg>");
        assert!(g.o.own.is_empty() && g.own_none && g.o.syms.len() == 2);
        assert!(crate::gens::boxkit::missing(&["ng.ownSym", "ng.ownNone", "ng.symHint"].map(String::from)).is_empty());
    }

    #[test]
    fn default_build_with_real_fonts() {
        let g = NameGen::default();
        let tx = Texts::new("en");
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        assert!(!out.parts.is_empty());
        assert!(out.parts[0].lines.iter().any(|l| l.mode == "outside"));
        // Pacifico ist Schreibschrift: ein Stück; Ritzlinien an Überlappungen
        assert!(out.info[0].starts_with("Size "));
        let r = g.last.borrow().clone().unwrap();
        assert!(r.h > 25.0 && r.w > 60.0, "{} × {}", r.w, r.h);
        assert_eq!(r.pieces, 1);
        // Einzellinien-Schrift hat keine Flächen
        let g = NameGen { o: Opts { font: crate::textshape::SINGLE_LINE_FONT.into(), score: false, ..defaults() }, ..Default::default() };
        let out = g.build(&ctx(&tx));
        assert!(out.parts.is_empty() || out.warn.contains(&tx.t("ng.openFont")));
        for k in ["ngen.title", "ng.desc", "ng.place", "ng.height", "ng.width", "ng.spacing", "ng.thicken", "ng.score", "ng.connect", "ng.bar", "ng.outline", "ng.inner", "ng.hanger", "ng.holeD", "ng.symbols", "ng.symSize", "ng.symRot", "ng.symDel", "ng.ownSym", "text.title", "text.font", "text.bold"] {
            assert_ne!(tx.t(k), k);
        }
    }
}
