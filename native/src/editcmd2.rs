//! BEARBEITEN-BEFEHLE, TEIL 2 (Probestück): Vektoren schließen, Schablonen-Stege, Text auf Pfad, in Kacheln teilen.
//! Abläufe wie in der App: src-ui/healh.rs (Schließen), src-ui/edtools2.rs (Stege, Text auf Pfad), src-ui/edcmd.rs
//! (run_tiles) mit src/editor/shapeOpsRust.ts (tilesFromSummary) und src/offsetModes.ts (replaceWithJoined). Gerechnet
//! wird mit denselben Rust-Teilen wie in der App (pathops, stencilbridge, layoutops, shapeops, singleline).
//! Wie in editcmd.rs ändert jede Funktion Formen + Auswahl des aktiven Betts und gibt die Meldungen fürs Protokoll zurück;
//! editwin2.rs macht daraus genau einen Rückgängig-Schritt.
use crate::editcmd::{create_polyline, first_path, picked, select_ids, tpts, ty, Ctx, Msg, Sel};
use crate::edit::new_id;
use crate::fontlib::{self, Fail, Src};
use crate::project::MM_TO_PX;
use crate::shapes::{self, Pt};
use crate::stencilbridge::{self, BridgeOptions, XY};
use crate::textshape::{self, TextParams, FALLBACK_FONT};
use crate::{jsmath, layoutops, pathops, shapeops, singleline, trim};
use serde_json::{json, Map, Value};

fn mm() -> f64 {
    MM_TO_PX
}
fn truthy(v: Option<&Value>) -> bool {
    shapes::truthy(v)
}
fn one(key: &str) -> Vec<Msg> {
    vec![Msg::new(key)]
}
fn by_id<'a>(shapes: &'a [Value], id: &Value) -> Option<&'a Value> {
    shapes.iter().find(|s| s["id"] == *id)
}
fn xy_pts(v: &Value) -> Vec<Pt> {
    v.as_array().map(|a| a.iter().map(|q| Pt { x: shapes::num(q, "x"), y: shapes::num(q, "y") }).collect()).unwrap_or_default()
}
/// `{k: s[k]}` für die vorhandenen Schlüssel (undefined bleibt weg)
fn keep_keys(s: &Value, keys: &[&str]) -> Map<String, Value> {
    keys.iter().filter_map(|k| s.get(*k).map(|v| (k.to_string(), v.clone()))).collect()
}

// ------------------------------------------------------------------ Vektoren schließen (healh.rs)

/// kleinste und größte Lücke (mm), Startwert
pub const HEAL_MIN: f64 = 0.001;
pub const HEAL_MAX: f64 = 5.0;
pub const HEAL_TOL: f64 = 0.1;

/// Kommt in Frage: offen, genau ein Pfad; Bilder und Texte nicht
pub fn healable(s: &Value) -> bool {
    let k = ty(s);
    !shapes::is_closed_shape(s) && k != "image" && k != "text" && shapes::shape_to_paths(s).len() == 1
}

/// offene Pfade der Auswahl (sonst des ganzen Betts) in Zeichen-Reihenfolge; zweiter Wert: aus der Auswahl
pub fn heal_scope(shapes: &[Value], sel: &Sel) -> (Vec<usize>, bool) {
    let from: Vec<usize> = if sel.is_empty() { crate::drawlayers::open(shapes) } else { sel.iter().copied().collect() };
    (from.into_iter().filter(|&i| healable(&shapes[i])).collect(), !sel.is_empty())
}

/// Angaben, die an der Linie einer Form hängen und mit einer neuen Linie nicht mehr stimmen
const OLD_LINE: [&str; 11] = ["bez", "warp", "textData", "textPath", "gcons", "cons", "feat3d", "tabPts", "cutStart", "cutDir", "arr"];

/// replaceWithJoined (offsetModes.ts): je Kette ein geschlossener Linienzug „außen“ mit den Einstellungen der ersten Form,
/// an der Stelle der ersten weggefallenen Form. Gibt die neuen Formen
pub(crate) fn replace_with_joined(shapes: &mut Vec<Value>, seed: &mut u64, joined: &[(Vec<Pt>, Vec<Value>)]) -> Vec<Value> {
    let gone: Vec<Value> = joined.iter().flat_map(|(_, from)| from.iter().map(|s| s["id"].clone())).collect();
    let made: Vec<Value> = joined
        .iter()
        .map(|(pts, from)| {
            let mut extra = from[0].as_object().cloned().unwrap_or_default();
            for k in ["id", "type", "points", "closed", "x", "y", "w", "h", "midX", "midY", "rotation"] {
                extra.shift_remove(k);
            }
            // was nur zur alten Linie passte: Kurven-Knoten, Verbiegen, Text, Bemaßungen, 3D-Schritte, Stege auf ihr
            for k in OLD_LINE {
                extra.shift_remove(k);
            }
            if extra.get("tabMode").and_then(Value::as_str) == Some("manual") {
                extra.insert("tabMode".into(), "auto".into());
            }
            create_polyline(seed, pts, true, "outside", extra)
        })
        .collect();
    let at = shapes.iter().position(|s| gone.contains(&s["id"])).map(|p| p as i64).unwrap_or(-1);
    shapes.retain(|s| !gone.contains(&s["id"]));
    let pos = at.min(shapes.len() as i64).max(0) as usize;
    shapes.splice(pos..pos, made.iter().cloned());
    made
}

/// Offene Pfade (Kennungen `ids`, beim Öffnen des Fensters gemerkt) mit Lücken bis `tol_mm` verbinden. Ausgewählt ist
/// danach, was offen blieb (sonst die neuen). Meldungen = auch der Ergebnis-Text im Fenster
pub fn heal(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, ids: &[Value], tol_mm: f64) -> Vec<Msg> {
    let open: Vec<Value> = ids.iter().filter_map(|id| by_id(shapes, id).cloned()).collect();
    let items: Vec<Vec<trim::Pt>> = open.iter().map(|s| first_path(s).map(|p| tpts(&p.pts)).unwrap_or_default()).collect();
    let sum = pathops::join_chains(&items, tol_mm * mm(), true);
    let pick = |e: &Value| -> Vec<Value> {
        e["from"].as_array().map(|a| a.iter().filter_map(|i| i.as_u64()).filter_map(|i| open.get(i as usize).cloned()).collect()).unwrap_or_default()
    };
    let mut joined: Vec<(Vec<Pt>, Vec<Value>)> = Vec::new();
    let mut from = 0usize;
    for c in sum["closed"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let f = pick(c);
        from += f.len();
        joined.push((xy_pts(&c["pts"]), f));
    }
    let left: Vec<Value> = sum["left"].as_array().cloned().unwrap_or_default();
    let made = if joined.is_empty() { Vec::new() } else { replace_with_joined(shapes, seed, &joined) };
    let mut left_ids: Vec<Value> = Vec::new();
    let mut gaps: Vec<String> = Vec::new();
    for (k, l) in left.iter().enumerate() {
        left_ids.extend(pick(l).iter().map(|s| s["id"].clone()));
        if k < 8 {
            gaps.push(crate::unitfld::fmt_len_u(l["gap"].as_f64().unwrap_or(f64::NAN) / mm(), 2.0));
        }
    }
    let mut out = vec![Msg::nums("heal.done", &[("k", made.len() as f64), ("n", from as f64)])];
    if !left.is_empty() {
        let more = if left.len() > 8 { " …" } else { "" };
        out.push(Msg::nums("heal.left", &[("n", left.len() as f64)]).var("gaps", format!("{}{more}", gaps.join(", "))));
    }
    let show: Vec<Value> = if !left_ids.is_empty() { left_ids } else { made.iter().map(|s| s["id"].clone()).collect() };
    select_ids(shapes, sel, &show);
    out
}

// ------------------------------------------------------------------ Schablonen-Stege (edtools2.rs, stencil_open)

/// Einstellungen der Form, die die neuen Konturen behalten
const STB_KEEP: [&str; 6] = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source", "laserOverride"];

/// Felder des Fensters (Startwerte wie in der App)
#[derive(Clone, Debug, PartialEq)]
pub struct StbOpts {
    pub width: f64,
    pub count: f64,
    pub auto: bool,
    pub angle: f64,
    pub outer_is_part: bool,
}

impl Default for StbOpts {
    fn default() -> Self {
        StbOpts { width: 2.0, count: 1.0, auto: true, angle: 90.0, outer_is_part: true }
    }
}

impl StbOpts {
    /// read() + bo_of() des Fensters: Breite ≥ 0,1, 1 … 4 Stege (gerundet), Richtung nur ohne „kürzester Weg“
    pub fn bridge(&self) -> BridgeOptions {
        let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
        let width = fin(self.width, 2.0).max(0.1);
        let count = jsmath::js_round(fin(self.count, 1.0)).min(4.0).max(1.0);
        let angle = (!self.auto).then(|| fin(self.angle, 90.0));
        BridgeOptions { width, count, angle, outer_is_part: self.outer_is_part }
    }
}

/// Ausgangslage: Kennungen der einfachen geschlossenen Konturen (Auswahl, sonst alles) und ihre Linien in mm
pub struct StbSrc {
    pub ids: Vec<Value>,
    pub loops: Vec<Vec<XY>>,
}

/// nur einfache geschlossene Konturen (eine Form = eine Kontur); Bilder und Faltlinien nicht. None = weniger als zwei
pub fn stencil_source(shapes: &[Value], sel: &Sel) -> Option<StbSrc> {
    let from: Vec<usize> = if sel.is_empty() { crate::drawlayers::open(shapes) } else { sel.iter().copied().collect() };
    let mut src = StbSrc { ids: Vec::new(), loops: Vec::new() };
    for i in from {
        let s = &shapes[i];
        if ty(s) == "image" || truthy(s.get("foldLine")) {
            continue;
        }
        let p = shapes::shape_to_paths(s);
        if p.len() == 1 && p[0].closed && p[0].pts.len() >= 3 {
            src.ids.push(s["id"].clone());
            src.loops.push(p[0].pts.iter().map(|q| [q.x / mm(), q.y / mm()]).collect());
        }
    }
    (src.ids.len() >= 2).then_some(src)
}

/// „äußerste Kontur = Teil“ vorwählen? (ohne Antwort: ja)
pub fn stencil_outer_guess(loops: &[Vec<XY>]) -> bool {
    stencilbridge::islands_info(loops, true)["outerIsPart"].as_bool().unwrap_or(true)
}

/// lose Mittelstücke: Stelle ihrer Kontur in `loops`
pub fn stencil_islands(loops: &[Vec<XY>], outer_is_part: bool) -> Vec<usize> {
    let info = stencilbridge::islands_info(loops, outer_is_part);
    info["islands"].as_array().map(|a| a.iter().filter_map(|i| i["loop"].as_u64()).map(|i| i as usize).collect()).unwrap_or_default()
}

/// Rechnung wie stencil_check der App
pub fn stencil_calc(loops: &[Vec<XY>], o: &StbOpts) -> Value {
    stencilbridge::bridge_islands(loops, &o.bridge())
}

/// Hinweis unter den Feldern; true = als Warnung
pub fn stencil_info(loops: &[Vec<XY>], o: &StbOpts, res: &Value) -> (Msg, bool) {
    let n = stencil_islands(loops, o.outer_is_part).len();
    let loose = &res["loose"];
    if n == 0 {
        (Msg::new("stb.none"), false)
    } else if truthy(Some(loose)) {
        (Msg::nums("stb.infoLoose", &[("n", n as f64), ("loose", loose.as_f64().unwrap_or(0.0))]), true)
    } else {
        let b = res["bridges"].as_array().map_or(0, |a| a.len());
        (Msg::nums("stb.info", &[("n", n as f64), ("b", b as f64)]), false)
    }
}

/// Vorschau: neue Konturen (Welt-Pixel), Stege, Punkt auf jedem losen Mittelstück
pub fn stencil_preview(loops: &[Vec<XY>], o: &StbOpts, res: &Value) -> (Vec<Vec<Pt>>, Vec<Vec<Pt>>, Vec<Pt>) {
    let px = |r: &Value| -> Vec<Pt> {
        r.as_array().map(|a| a.iter().map(|q| Pt { x: q[0].as_f64().unwrap_or(f64::NAN) * mm(), y: q[1].as_f64().unwrap_or(f64::NAN) * mm() }).collect()).unwrap_or_default()
    };
    let rings = res["cutouts"].as_array().map(|a| a.iter().flat_map(|c| c["rings"].as_array().cloned().unwrap_or_default()).map(|r| px(&r)).collect()).unwrap_or_default();
    let bridges = res["bridges"].as_array().map(|a| a.iter().map(px).collect()).unwrap_or_default();
    let dots = stencil_islands(loops, o.outer_is_part)
        .into_iter()
        .filter_map(|i| loops.get(i))
        .map(|l| {
            let n = l.len() as f64;
            let (sx, sy) = l.iter().fold((0.0, 0.0), |(x, y), q| (x + q[0], y + q[1]));
            Pt { x: sx / n * mm(), y: sy / n * mm() }
        })
        .collect();
    (rings, bridges, dots)
}

/// Übernehmen: je Ausschnitt seine Form und die Mittelstücke durch die neuen Konturen ersetzen; neue hinten an, ausgewählt.
/// Ohne neue Ausschnitte: nichts (das Fenster bleibt offen)
pub fn stencil_apply(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, src: &[Value], res: &Value) -> Vec<Msg> {
    let cutouts = res["cutouts"].as_array().cloned().unwrap_or_default();
    if cutouts.is_empty() {
        return Vec::new();
    }
    let at = |i: &Value| -> Value { i.as_u64().and_then(|i| src.get(i as usize)).and_then(|id| by_id(shapes, id)).cloned().unwrap_or(Value::Null) };
    let mut gone: Vec<Value> = Vec::new();
    let mut made: Vec<Value> = Vec::new();
    for c in &cutouts {
        let like = at(&c["hole"]);
        let mut ex = keep_keys(&like, &STB_KEEP);
        if truthy(like.get("groupId")) {
            ex.insert("groupId".into(), like["groupId"].clone());
        }
        gone.push(like["id"].clone());
        for i in c["islands"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            gone.push(at(i)["id"].clone());
        }
        // der Ausschnitt behält seine Schnittseite
        let mode = like.get("millingMode").filter(|m| truthy(Some(m))).map(|m| m.as_str().map(String::from).unwrap_or_else(|| m.to_string())).unwrap_or_else(|| "inside".into());
        for r in c["rings"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            let pts: Vec<Pt> = r.as_array().map(|a| a.iter().map(|q| Pt { x: q[0].as_f64().unwrap_or(f64::NAN) * mm(), y: q[1].as_f64().unwrap_or(f64::NAN) * mm() }).collect()).unwrap_or_default();
            made.push(create_polyline(seed, &pts, true, &mode, ex.clone()));
        }
    }
    shapes.retain(|s| !gone.contains(&s["id"]));
    let start = shapes.len();
    shapes.extend(made);
    *sel = (start..shapes.len()).collect();
    let b = res["bridges"].as_array().map_or(0, |a| a.len());
    vec![Msg::nums("stb.done", &[("n", res["bridged"].as_f64().unwrap_or(0.0)), ("b", b as f64)])]
}

// ------------------------------------------------------------------ Text auf Pfad (edtools2.rs, text_on_path_open)

/// Was am ersten Teil des Textes bleibt, wenn er zu einem Text auf Pfad wird
const TP_KEEP: [&str; 5] = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source"];

/// TEXT_DEFAULTS der App als Objekt
pub fn text_defaults() -> Value {
    TextParams::default().to_json()
}

/// Ausgangslage des Fensters
#[derive(Clone, Debug, PartialEq)]
pub struct TpInit {
    /// `{...TEXT_DEFAULTS, ...textData}`
    pub initial: Value,
    /// Pfad und gemerkte Einstellungen: pts, closed, offsetMm, side, flip, anchor, spacingMm, distanceMm
    pub data: Value,
    /// Formen des alten Textes (Kennungen)
    pub old: Vec<Value>,
    /// die gewählte Kurve (beim Wiederöffnen keine)
    pub curve: Option<Value>,
}

fn merged(a: &Value, b: Option<&Value>) -> Value {
    let mut o = a.as_object().cloned().unwrap_or_default();
    if let Some(Value::Object(m)) = b {
        for (k, v) in m {
            o.insert(k.clone(), v.clone());
        }
    }
    Value::Object(o)
}

/// gemerkte Einstellungen eines Textes auf Pfad (oder die Vorgaben)
fn tp_settings(d: Option<&Value>) -> Vec<(&'static str, Value)> {
    let f = |k: &str, def: Value| d.and_then(|d| d.get(k)).filter(|v| !v.is_null()).cloned().unwrap_or(def);
    vec![
        ("offsetMm", f("offsetMm", json!(0))),
        ("side", f("side", json!("above"))),
        ("flip", f("flip", json!(false))),
        ("anchor", d.and_then(|d| d.get("anchor")).cloned().unwrap_or(Value::Null)),
        ("spacingMm", f("spacingMm", json!(0))),
        ("distanceMm", f("distanceMm", json!(0))),
    ]
}

/// Aus der Auswahl: genau eine Kurve und dazu höchstens Texte. Sonst die Meldung topath.select
pub fn tp_from_selection(shapes: &[Value], sel: &Sel) -> Result<TpInit, Msg> {
    let list = picked(shapes, sel);
    let texts: Vec<&Value> = list.iter().filter(|s| truthy(s.get("textData"))).collect();
    let others: Vec<&Value> = list.iter().filter(|s| !truthy(s.get("textData"))).collect();
    let curves: Vec<&Value> = others.iter().copied().filter(|s| shapes::shape_to_paths(s).iter().any(|q| q.pts.len() >= 2)).collect();
    if curves.len() != 1 || others.len() != 1 {
        return Err(Msg::new("topath.select"));
    }
    let path = shapes::shape_to_paths(curves[0]).into_iter().next().ok_or_else(|| Msg::new("topath.select"))?;
    let carrier = texts.iter().find(|s| truthy(s.get("textPath")));
    let initial = merged(&text_defaults(), texts.first().and_then(|t| t.get("textData")));
    let mut d = Map::new();
    d.insert("pts".into(), Value::Array(path.pts.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect()));
    d.insert("closed".into(), path.closed.into());
    for (k, v) in tp_settings(carrier.and_then(|c| c.get("textPath"))) {
        d.insert(k.into(), v);
    }
    Ok(TpInit { initial, data: Value::Object(d), old: texts.iter().map(|s| s["id"].clone()).collect(), curve: Some(curves[0]["id"].clone()) })
}

/// Text auf Pfad wieder bearbeiten (Doppelklick): Formen der Gruppe von `i`. None = kein Text auf Pfad
pub fn tp_from_members(shapes: &[Value], i: usize) -> Option<TpInit> {
    let s = shapes.get(i)?;
    let gid = s.get("groupId").and_then(|g| g.as_str()).filter(|g| !g.is_empty());
    let members = crate::textwin::text_members(shapes, s, gid);
    let carrier = members.iter().find(|m| truthy(m.get("textPath")))?;
    let initial = merged(&text_defaults(), carrier.get("textData"));
    let data = carrier["textPath"].clone();
    Some(TpInit { initial, data, old: members.iter().map(|m| m["id"].clone()).collect(), curve: None })
}

/// Felder des Fensters
#[derive(Clone, Debug, PartialEq)]
pub struct TpFields {
    pub text: String,
    pub font: String,
    pub height: f64,
    pub bold: bool,
    pub italic: bool,
    pub offset: f64,
    pub spacing: f64,
    pub distance: f64,
    pub anchor: String,
    pub side: String,
    pub flip: bool,
    pub del: bool,
}

fn num_or(v: &Value, fb: f64) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(fb),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|x| x.is_finite()).unwrap_or(fb),
        _ => fb,
    }
}
fn str_or(v: &Value, fb: &str) -> String {
    v.as_str().map(String::from).unwrap_or_else(|| fb.to_string())
}

impl TpFields {
    /// Startwerte wie beim Öffnen des Fensters
    pub fn of(init: &TpInit) -> TpFields {
        let (i, d) = (&init.initial, &init.data);
        let anchor = match d.get("anchor") {
            Some(a) if !a.is_null() => str_or(a, "start"),
            _ => (if truthy(d.get("closed")) { "center" } else { "start" }).to_string(),
        };
        TpFields {
            text: str_or(&i["text"], ""),
            font: str_or(&i["font"], ""),
            height: num_or(&i["heightMm"], 20.0),
            bold: truthy(i.get("bold")),
            italic: truthy(i.get("italic")),
            offset: num_or(&d["offsetMm"], 0.0),
            spacing: num_or(&d["spacingMm"], 0.0),
            distance: num_or(&d["distanceMm"], 0.0),
            anchor,
            side: str_or(&d["side"], "above"),
            flip: truthy(d.get("flip")),
            del: false,
        }
    }

    /// read(): `{...initial, text, font, heightMm, bold, italic, letterSpacing: 0}`
    pub fn text_value(&self, init: &TpInit) -> Value {
        let font = if !self.font.is_empty() {
            self.font.clone()
        } else {
            init.initial.get("font").filter(|f| truthy(Some(f))).map(|f| str_or(f, FALLBACK_FONT)).unwrap_or_else(|| FALLBACK_FONT.into())
        };
        let h = if self.height.is_finite() { self.height } else { num_or(&init.initial["heightMm"], 0.0) };
        merged(
            &init.initial,
            Some(&json!({ "text": self.text, "font": font, "heightMm": h.max(0.5), "bold": self.bold, "italic": self.italic, "letterSpacing": 0 })),
        )
    }

    /// read_data(): Pfad und Einstellungen, so wird es als `textPath` gemerkt
    pub fn data_value(&self, init: &TpInit) -> Value {
        json!({
            "pts": init.data["pts"], "closed": init.data["closed"], "offsetMm": self.offset, "spacingMm": self.spacing,
            "distanceMm": self.distance, "side": self.side, "anchor": self.anchor, "flip": self.flip,
        })
    }
}

/// Buchstaben in Welt-Pixeln (glyphsForRust), Grundlinie (Welt-Pixel) und ob die Ersatzschrift genommen wurde
#[derive(Clone, Debug, PartialEq)]
pub struct TpGlyphs {
    pub glyphs: Value,
    pub baseline: f64,
    pub missing: bool,
}

fn px_loop(l: &[[f64; 2]]) -> Value {
    Value::Array(l.iter().map(|q| json!({ "x": q[0] * mm(), "y": q[1] * mm() })).collect())
}

/// Einzellinien-Schrift: Linien nach Buchstaben gruppiert (glyphOf), offen/geschlossen je Linie
pub fn single_line_glyphs(text: &Value) -> TpGlyphs {
    let p = TextParams::from_json(text);
    let sp = singleline::TextParams {
        text: textshape::one_line(&p.text),
        height_mm: p.height_mm,
        italic: p.italic,
        align: p.align.clone(),
        line_spacing: p.line_spacing,
        letter_spacing: 0.0,
        width_mm: 0.0,
    };
    let t = singleline::trace(&sp);
    let mut keys: Vec<f64> = Vec::new();
    let mut groups: Vec<(Vec<Value>, Vec<Value>)> = Vec::new();
    for (i, l) in t.loops.iter().enumerate() {
        let k = t.glyph_of.get(i).copied().unwrap_or(i as f64);
        let g = match keys.iter().position(|q| *q == k) {
            Some(g) => g,
            None => {
                keys.push(k);
                groups.push((Vec::new(), Vec::new()));
                groups.len() - 1
            }
        };
        groups[g].0.push(px_loop(l));
        groups[g].1.push(t.closed.get(i).copied().unwrap_or(false).into());
    }
    let glyphs = groups.into_iter().map(|(loops, closed)| json!({ "loops": loops, "closed": closed })).collect::<Vec<_>>();
    let bl = if t.baseline.is_finite() { t.baseline } else { 0.0 };
    TpGlyphs { glyphs: Value::Array(glyphs), baseline: bl * mm(), missing: false }
}

/// Text → Buchstaben (trace_for_path der App). `wait` = auf die Liste der Systemschriften warten
pub fn tp_glyphs(text: &Value, wait: bool) -> Result<TpGlyphs, Fail> {
    let p = TextParams::from_json(text);
    let got = fontlib::resolve_text(&p.text, &p.font, p.bold, p.italic, wait)?;
    match &got.src {
        Src::SingleLine => Ok(single_line_glyphs(text)),
        Src::Bytes(b) => {
            let (list, bl) = textshape::glyph_outlines(b, &p).map_err(Fail::Load)?;
            let glyphs = list.iter().map(|g| json!({ "loops": g.iter().map(|l| px_loop(l)).collect::<Vec<_>>() })).collect::<Vec<_>>();
            Ok(TpGlyphs { glyphs: Value::Array(glyphs), baseline: bl * mm(), missing: got.missing })
        }
    }
}

/// Buchstaben auf den Pfad setzen (layoutops.rs, op "textOnPath"): `{loops, textLength, pathLength, overflow}`
pub fn tp_layout(g: &TpGlyphs, f: &TpFields, init: &TpInit) -> Value {
    let k = mm();
    let path: Vec<Value> = init.data["pts"].as_array().map(|a| a.iter().map(|q| json!({ "x": q["x"], "y": q["y"] })).collect()).unwrap_or_default();
    let job = json!({
        "op": "textOnPath", "glyphs": g.glyphs, "path": path, "closed": truthy(init.data.get("closed")), "flip": f.flip,
        "o": { "offset": f.offset * k, "spacing": f.spacing * k, "distance": f.distance * k, "side": f.side, "anchor": f.anchor,
               "capHeight": f.height.max(0.5) * k, "baseline": g.baseline },
    });
    match serde_json::from_value::<layoutops::Job>(job) {
        Ok(j) => layoutops::run(&j),
        Err(_) => json!({ "loops": [], "textLength": 0, "pathLength": 0, "overflow": false }),
    }
}

/// Hinweis im Fenster: fehlende Schrift, zu lang, sonst Längen. true = Warnung
pub fn tp_info(laid: &Value, missing: bool, font: &str) -> (Msg, bool) {
    if missing {
        return (Msg::new("text.fontMissing").var("font", font.to_string()).var("fallback", FALLBACK_FONT.into()), true);
    }
    let l = |key: &str| jsmath::to_fixed(laid[key].as_f64().unwrap_or(0.0) / mm(), 1);
    let key = if truthy(laid.get("overflow")) { "topath.overflow" } else { "topath.info" };
    (Msg::new(key).var("text", l("textLength")).var("path", l("pathLength")), key == "topath.overflow")
}

/// Übernehmen: alte Text-Formen (und auf Wunsch die Kurve) weg, die gesetzten Buchstaben hinten an, ausgewählt.
/// Err = nichts zu setzen (topath.empty, das Fenster bleibt offen)
pub fn tp_apply(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, init: &TpInit, f: &TpFields, laid: &Value) -> Result<Vec<Msg>, Msg> {
    let loops = laid["loops"].as_array().cloned().unwrap_or_default();
    if loops.is_empty() {
        return Err(Msg::new("topath.empty"));
    }
    let (text, d) = (f.text_value(init), f.data_value(init));
    let first = init.old.first().and_then(|id| by_id(shapes, id)).cloned();
    let like = first.clone().or_else(|| init.curve.as_ref().and_then(|id| by_id(shapes, id)).cloned()).unwrap_or(Value::Null);
    let ex = keep_keys(&like, &TP_KEEP);
    let gid = format!("text-{}", new_id(seed));
    let mode = first.as_ref().and_then(|s| s.get("millingMode")).filter(|m| truthy(Some(m))).and_then(|m| m.as_str()).unwrap_or("on-line").to_string();
    let mut made: Vec<Value> = Vec::new();
    for l in &loops {
        let mut e = ex.clone();
        e.insert("groupId".into(), gid.clone().into());
        e.insert("textData".into(), text.clone());
        made.push(create_polyline(seed, &xy_pts(&l["pts"]), truthy(l.get("closed")), &mode, e));
    }
    if let Some(o) = made[0].as_object_mut() {
        o.insert("textPath".into(), d);
    }
    crate::textwin::back_in_group(shapes, &|s| init.old.contains(&s["id"]), &mut made);
    let mut gone: Vec<Value> = init.old.clone();
    if let (Some(c), true) = (&init.curve, f.del) {
        gone.push(c.clone());
    }
    shapes.retain(|s| !gone.contains(&s["id"]));
    let start = shapes.len();
    shapes.extend(made);
    *sel = (start..shapes.len()).collect();
    Ok(one("topath.done"))
}

// ------------------------------------------------------------------ In Kacheln teilen (edcmd.rs, run_tiles)

/// Felder des Fensters (Startwerte: Bettgröße, beide Haken an)
#[derive(Clone, Debug, PartialEq)]
pub struct TileOpts {
    pub w: f64,
    pub h: f64,
    pub beds: bool,
    pub marks: bool,
}

impl TileOpts {
    /// read(): Kacheln mindestens 5 mm
    pub fn size(&self, bed: [f64; 2]) -> (f64, f64) {
        let fin = |v: f64, fb: f64| if v.is_finite() { v } else { fb };
        (fin(self.w, bed[0]).max(5.0), fin(self.h, bed[1]).max(5.0))
    }
}

/// Größe der Auswahl in mm (Umriss-Box)
pub fn tile_source_size(shapes: &[Value], sel: &Sel) -> Option<(f64, f64)> {
    let b = shapes::group_bounds(&picked(shapes, sel))?;
    Some(((b.max_x - b.min_x) / mm(), (b.max_y - b.min_y) / mm()))
}

/// Spalten und Reihen für das Fenster (tile.info)
pub fn tile_grid(sw: f64, sh: f64, w: f64, h: f64) -> (f64, f64) {
    ((sw / w - 1e-6).ceil().max(1.0), (sh / h - 1e-6).ceil().max(1.0))
}

/// tilesFromSummary (shapeOpsRust.ts): ganze Teile als Kopie (gleiche Kennung; ein Teil aus mehreren Formen bekommt eine
/// neue gemeinsame Gruppe), zugeschnittene Flächen und Linien als neue Linienzüge
fn tiles_from_summary(sum: &Value, sel: &[Value], seed: &mut u64) -> Vec<(Value, Vec<Value>)> {
    let mut out = Vec::new();
    for tl in sum["tiles"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let mut list: Vec<Value> = Vec::new();
        let mut gids: Vec<(Value, String)> = Vec::new();
        let mut run: Vec<Value> = Vec::new();
        for e in tl["shapes"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            let Some(copy) = e.get("copy") else {
                run.push(e.clone());
                continue;
            };
            list.extend(crate::editcmd::build_adds(&std::mem::take(&mut run), seed));
            let Some(o) = sel.iter().find(|s| s["id"] == *copy) else { continue };
            let mut c = o.clone();
            if truthy(e.get("grouped")) {
                let key = if truthy(o.get("groupId")) { o["groupId"].clone() } else { o["id"].clone() };
                let g = match gids.iter().find(|(k, _)| *k == key) {
                    Some((_, g)) => g.clone(),
                    None => {
                        let g = new_id(seed);
                        gids.push((key, g.clone()));
                        g
                    }
                };
                c["groupId"] = g.into();
            }
            if let Some(m) = c.as_object_mut() {
                m.shift_remove("gen");
            }
            list.push(c);
        }
        list.extend(crate::editcmd::build_adds(&run, seed));
        out.push((tl.clone(), list));
    }
    out
}

/// Ergebnis: Meldungen und – bei „jede Kachel auf ein eigenes Bett“ – die Kennungen der Kacheln 2, 3 …, die auf neue Betten
/// wandern (das macht der Aufrufer, danach beginnt der Verlauf neu wie in der App)
pub struct TilesOut {
    pub msgs: Vec<Msg>,
    pub to_beds: Vec<Vec<Value>>,
}

/// In Kacheln teilen; Bilder werden an den Kachelgrenzen zugeschnitten (imgcut.rs)
pub fn tiles(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, o: &TileOpts, bed: [f64; 2], ctx: &Ctx) -> TilesOut {
    let refuse = |k: &str| TilesOut { msgs: one(k), to_beds: Vec::new() };
    let list = picked(shapes, sel);
    if list.is_empty() {
        return refuse("tile.select");
    }
    let (w, h) = o.size(bed);
    let sum = match shapeops::tile_shapes(&list, w * mm(), h * mm()) {
        Ok(s) => s,
        Err(_) => return refuse("ops.empty"),
    };
    if let Some(e) = sum["error"].as_str().filter(|e| !e.is_empty()) {
        return refuse(e);
    }
    let mut tl = tiles_from_summary(&sum, &list, seed);
    let images: Vec<Value> = list.iter().filter(|s| ty(s) == "image").cloned().collect();
    let mut msgs = crate::imgcut::images_into_tiles(&images, &mut tl, seed);
    let n_tiles = tl.len();
    tl.retain(|(_, l)| !l.is_empty());
    if tl.is_empty() {
        return refuse("tile.select");
    }
    // Passermarken: kleine Winkel in den Kachel-Ecken (schwächste Linien-Ebene bzw. flach graviert)
    if o.marks && n_tiles > 1 {
        let extra = crate::editcmd::mark_extra(ctx).as_object().cloned().unwrap_or_default();
        let l = 4.0 * mm();
        for (t, list) in tl.iter_mut() {
            let n = |k: &str| t[k].as_f64().unwrap_or(f64::NAN);
            let (x0, y0, x1, y1) = (n("x0"), n("y0"), n("x1"), n("y1"));
            for (x, y, sx, sy) in [(x0, y0, 1.0, 1.0), (x1, y0, -1.0, 1.0), (x1, y1, -1.0, -1.0), (x0, y1, 1.0, -1.0)] {
                let pts = [Pt { x: x + sx * l, y }, Pt { x, y }, Pt { x, y: y + sy * l }];
                list.push(create_polyline(seed, &pts, false, "on-line", extra.clone()));
            }
        }
    }
    // die Auswahl fällt weg (nicht der Rest ihrer Gruppe: der liegt in keiner Kachel und wäre verloren)
    let ids: Vec<Value> = list.iter().map(|s| s["id"].clone()).collect();
    shapes.retain(|s| !ids.contains(&s["id"]));
    sel.clear();
    let used = tl.len();
    if o.beds && used > 1 {
        // jede Kachel an den Nullpunkt; Kachel 1 bleibt auf diesem Bett, die anderen bekommen je ein neues Bett
        let mut to_beds = Vec::new();
        for (i, (t, list)) in tl.into_iter().enumerate() {
            let (x0, y0) = (t["x0"].as_f64().unwrap_or(f64::NAN), t["y0"].as_f64().unwrap_or(f64::NAN));
            let mut list = list;
            for s in list.iter_mut() {
                shapes::translate_shape(s, -x0, -y0);
            }
            if i > 0 {
                to_beds.push(list.iter().map(|s| s["id"].clone()).collect());
            }
            shapes.extend(list);
        }
        msgs.push(Msg::nums("tile.doneBeds", &[("n", used as f64)]));
        return TilesOut { msgs, to_beds };
    }
    // auf demselben Bett etwas auseinanderziehen, damit man die Kacheln sieht
    let gap = 8.0 * mm();
    let start = shapes.len();
    for (t, mut list) in tl {
        let (c, r) = (t["col"].as_f64().unwrap_or(0.0), t["row"].as_f64().unwrap_or(0.0));
        for s in list.iter_mut() {
            shapes::translate_shape(s, c * gap, r * gap);
        }
        shapes.extend(list);
    }
    *sel = (start..shapes.len()).collect();
    msgs.push(Msg::nums("tile.done", &[("n", used as f64)]));
    TilesOut { msgs, to_beds: Vec::new() }
}

#[cfg(test)]
mod tests;
