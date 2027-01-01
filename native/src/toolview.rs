//! WERKZEUG-ANSICHT („Werkzeuge zeigen“) WIE IN DER APP – src/view2dRust.ts (look.band), src-ui/lib.rs (Fräserbreite:
//! Band so breit wie der Fräser auf der versetzten Bahn, 22 % deckend), src/toolView.ts toolBadges und src-ui/deco.rs
//! draw_badges (Marken T1, T2 … links über jeder Gruppe, nur wenn mehr als ein Werkzeug benutzt wird). Schalter wie in
//! der App: cnc_craft_editor_options.showTools (ab Werk an), geschrieben nur in trial-settings.json.
//! Fräse: Fräser der Form (toolId → aktives → erstes); Plasma: Schnitt der Form (Fuge, mindestens 0,3 mm). Laser und
//! Plotter: nichts. Taschen sind ganz gefüllt (die Fläche wird abgetragen); wo der Fräser nicht hineinpasst, liegt der
//! Umriss rot gestrichelt darüber (Style::Normal mit too_big in src-ui/lib.rs) und ein rotes Ausrufezeichen, auch an
//! Löchern, die beim Bohren deutlich größer werden (toolfit.rs). Passt er nur in Lücken, Schlitze oder spitze Ecken nicht,
//! sind diese Stücke der Kontur rot (leftover.rs).
use crate::many;
use crate::natstore::Store;
use crate::polyoffset;
use crate::project::MM_TO_PX;
use crate::settings::Settings;
use crate::shapes;
use crate::view2d::View;
use eframe::egui::{self, pos2, Color32, Rect, Stroke};
use serde_json::Value;

pub const KEY: &str = "cnc_craft_editor_options";
const TOOL_COLORS: [&str; 8] = ["#ff9f43", "#c084fc", "#f472b6", "#a3e635", "#e2b882", "#94a3b8", "#818cf8", "#fda4af"];
const BAND_ALPHA: f32 = 0.22;

/// Schalter lesen (ab Werk an)
pub fn shown(st: &Settings) -> bool {
    st.json(KEY).and_then(|o| o.get("showTools").and_then(Value::as_bool)).unwrap_or(true)
}

/// Schalter schreiben: die übrigen Optionen der App bleiben, wie sie sind
pub fn set_shown(on: bool) {
    let mut o = Settings::load().json(KEY).filter(Value::is_object).unwrap_or_else(|| serde_json::json!({}));
    o["showTools"] = Value::Bool(on);
    let mut st = Store::load();
    st.set(KEY, o.to_string());
    let _ = st.save();
}

fn hex(c: &str) -> Color32 {
    let h = c.trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).unwrap_or(0x808080);
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Werkzeugliste und aktives Werkzeug aus den Einstellungen
pub struct Tools {
    list: Vec<Value>,
    active: Option<String>,
    cuts: Vec<Value>,
    active_cut: Option<String>,
}

impl Tools {
    pub fn load(st: &Settings) -> Self {
        let arr = |k: &str| st.json(k).and_then(|v| v.as_array().cloned()).unwrap_or_default();
        Tools { list: arr("cnc_craft_tool_library"), active: st.get("cnc_craft_active_tool_id"), cuts: arr("cnc_craft_plasma_cuts"), active_cut: st.get("cnc_craft_active_plasma_cut") }
    }

    fn pick<'a>(list: &'a [Value], id: Option<&str>, active: Option<&str>) -> Option<(usize, &'a Value)> {
        let find = |i: &str| list.iter().position(|t| t.get("id").and_then(Value::as_str) == Some(i));
        let i = id.and_then(find).or_else(|| active.and_then(find)).or((!list.is_empty()).then_some(0))?;
        Some((i, &list[i]))
    }

    /// Fräser einer Form: Nummer (ab 0) und Werkzeug (toolForShape)
    pub fn tool_for(&self, s: &Value) -> Option<(usize, &Value)> {
        Self::pick(&self.list, s.get("toolId").and_then(Value::as_str), self.active.as_deref())
    }

    /// Ø des Fräsers, der an der Kontur zuletzt fährt: der für das Restmaterial, sonst der Fräser der Form (Ø `d`)
    fn last(&self, s: &Value, d: f64) -> f64 {
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let own = self.tool_for(s).map_or(String::new(), |t| text(t.1, "type"));
        if crate::toolfit::odd(&own) {
            return 0.0;
        }
        let id = text(s, "restToolId");
        let rest = self.list.iter().find(|t| !id.is_empty() && text(t, "id") == id && text(t, "type") != "dragknife").and_then(|t| t.get("diameter")?.as_f64());
        let has_rest = matches!(text(s, "millingMode").as_str(), "inside" | "pocket") && crate::toolfit::rest_mills(s);
        rest.filter(|r| has_rest && *r > 0.0 && *r < d).unwrap_or(d)
    }

    /// Plasma-Schnitt einer Form (cutForShape)
    pub fn cut_for(&self, s: &Value) -> Option<&Value> {
        Self::pick(&self.cuts, s.get("plasmaCutId").and_then(Value::as_str), self.active_cut.as_deref()).map(|x| x.1)
    }
}

/// Bilder, Sperrzonen, „nicht fräsen“, ausgeblendete Ebenen und was der Laser in Schritt 2 macht, haben keine
/// Fräserbreite (lookOf in view2dRust.ts)
fn plain(s: &Value) -> bool {
    let on = |k: &str| s.get(k).is_some_and(|v| !v.is_null() && v.as_bool() != Some(false));
    s.get("type").and_then(Value::as_str) == Some("image") || on("keepOut") || on("noMill") || crate::laserstep::flag(s) || crate::drawlayers::hidden(s) || crate::drawlayers::off(s)
}

/// so viele Marken T1, T2 … im Bild; mehr wären ein Brei (und das Verteilen dauert bei Tausenden zu lange)
const MOST_BADGES: usize = 300;

/// so viele Ausrufezeichen im Bild
const MOST_MARKS: usize = 300;
/// so viele rote Stücke je Form, und so viele im Bild
const MOST_STAYS: usize = 2000;
const MOST_RED: usize = 4000;

/// Gibt es bei dieser Maschinen-Art Bänder?
fn has_bands(mode: &str) -> bool {
    !matches!(mode, "laser" | "plotter" | "lathe")
}

/// Band einer Form: Durchmesser (mm) und Farbe
pub fn band(tools: &Tools, mode: &str, s: &Value) -> Option<(f64, Color32)> {
    if !has_bands(mode) || plain(s) {
        return None;
    }
    match mode {
        "plasma" => {
            let c = tools.cut_for(s)?;
            let kerf = c.get("kerf").and_then(Value::as_f64).unwrap_or(0.0).max(0.3);
            Some((kerf, hex(c.get("color").and_then(Value::as_str).unwrap_or("#808080"))))
        }
        _ => {
            let (i, t) = tools.tool_for(s)?;
            Some((t.get("diameter").and_then(Value::as_f64).unwrap_or(0.0), hex(TOOL_COLORS[i % TOOL_COLORS.len()])))
        }
    }
}

/// Linien des Bands (Welt-Pixel): die Bahn des Fräsers wie in src-ui/lib.rs
pub fn band_paths(s: &Value, d: f64) -> Vec<(Vec<[f64; 2]>, bool)> {
    let m = s.get("millingMode").and_then(Value::as_str).filter(|m| !m.is_empty()).unwrap_or("outside");
    if !(d > 0.0) || m == "vcarve" || m == "vplug" {
        return Vec::new();
    }
    let r_px = d / 2.0 * MM_TO_PX;
    let sign = match m {
        "outside" => 1.0,
        "inside" | "pocket" => -1.0,
        _ => 0.0,
    };
    let n = |k: &str| s.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    let kind = s.get("type").and_then(Value::as_str).unwrap_or("");
    if m == "drill" {
        let (cx, cy) = if kind == "circle" {
            (n("x"), n("y"))
        } else {
            match shapes::shape_bounds(s) {
                Some(b) => ((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0),
                None => (f64::NAN, f64::NAN),
            }
        };
        return if cx.is_finite() && cy.is_finite() { vec![(vec![[cx, cy], [cx, cy]], false)] } else { Vec::new() };
    }
    if kind == "circle" {
        let r = n("w").abs() + sign * r_px;
        if !(r > 0.01) {
            return Vec::new();
        }
        // wie ring() in src-ui/lib.rs
        return vec![(shapes::make_ellipse_points(n("x"), n("y"), r, r).iter().map(|q| [q.x, q.y]).collect(), true)];
    }
    if kind == "arc" {
        let Some(g) = shapes::arc_geometry(s) else { return Vec::new() };
        let r = g.r + if m == "pocket" { 0.0 } else { sign * r_px };
        if !(r > 0.01) {
            return Vec::new();
        }
        let k = ((g.sweep.abs() * 24.0).ceil() as usize).max(8);
        let at = |i: usize| g.start + g.sweep * (i as f64 / k as f64);
        return vec![((0..=k).map(|i| [g.cx + r * at(i).cos(), g.cy + r * at(i).sin()]).collect(), false)];
    }
    let mut out = Vec::new();
    for p in shapes::shape_to_paths(s) {
        let pts: Vec<[f64; 2]> = p.pts.iter().map(|q| [q.x, q.y]).collect();
        if pts.len() < 2 {
            continue;
        }
        if !p.closed || sign == 0.0 {
            out.push((pts, p.closed));
        } else {
            let simple = polyoffset::simplify_polygon(&pts, 0.05);
            for l in polyoffset::offset_polygon(&simple, sign * r_px, 0.05) {
                out.push((l, true));
            }
        }
    }
    out
}

/// Der Fräser passt nicht: die versetzte Bahn verschwindet (too_big in src-ui/lib.rs)
#[cfg(test)]
pub fn too_big(s: &Value, d: f64) -> bool {
    too_big_with(s, d, &band_paths(s, d))
}

/// wie too_big, mit schon gerechneter Bahn (die Bahn zu rechnen dauert bei Formen mit vielen Punkten lange)
fn too_big_with(s: &Value, d: f64, paths: &[(Vec<[f64; 2]>, bool)]) -> bool {
    let m = s.get("millingMode").and_then(Value::as_str).unwrap_or("");
    if !(d > 0.0) || matches!(m, "vcarve" | "vplug" | "drill") || !paths.is_empty() {
        return false;
    }
    match s.get("type").and_then(Value::as_str) {
        Some("arc") => shapes::arc_geometry(s).is_some(),
        _ => shapes::shape_to_paths(s).iter().any(|p| p.closed && p.pts.len() > 1),
    }
}

/// Marken T1, T2 … je Gruppe und Werkzeug (toolBadges): Text, Farbe, linke Kante, obere Kante (Welt-Pixel)
pub fn badges(tools: &Tools, shapes_: &[Value]) -> Vec<(String, Color32, f64, f64)> {
    // Formen mit Werkzeug (Stelle in der Liste, Nummer des Werkzeugs)
    let part = |at: usize, l: &[Value]| {
        let shown = l.iter().enumerate().filter(|(_, s)| !plain(s) && !crate::project::on_back(s));
        shown.filter_map(|(i, s)| Some((at + i, tools.tool_for(s)?.0))).collect::<Vec<_>>()
    };
    let with = many::parts(shapes_, part).concat();
    if with.iter().all(|w| w.1 == with[0].1) {
        return Vec::new();
    }
    let mut groups: Vec<(String, usize, f64, f64)> = Vec::new();
    let mut known: std::collections::HashMap<String, usize> = Default::default();
    for (at, _) in with {
        let s = &shapes_[at];
        let Some((i, t)) = tools.tool_for(s) else { continue };
        let (min_x, max_y) = if s.get("type").and_then(Value::as_str) == Some("polyline") && s.get("points").and_then(Value::as_array).is_some_and(|a| !a.is_empty()) {
            let pts = s["points"].as_array().unwrap();
            let xs = pts.iter().filter_map(|p| p.get("x").and_then(Value::as_f64));
            let ys = pts.iter().filter_map(|p| p.get("y").and_then(Value::as_f64));
            (xs.fold(f64::INFINITY, f64::min), ys.fold(f64::NEG_INFINITY, f64::max))
        } else {
            match shapes::shape_bounds(s) {
                Some(b) => (b.min_x, b.max_y),
                None => continue,
            }
        };
        if !min_x.is_finite() || !max_y.is_finite() {
            continue;
        }
        let tid = t.get("id").and_then(Value::as_str).unwrap_or("");
        let key = match s.get("groupId").and_then(Value::as_str) {
            Some(g) => format!("g:{g}|{tid}"),
            None => format!("s:{}|{tid}", s.get("id").and_then(Value::as_str).unwrap_or("")),
        };
        match known.get(&key).map(|&k| &mut groups[k]) {
            Some(g) => {
                g.2 = g.2.min(min_x);
                g.3 = g.3.max(max_y);
            }
            None => {
                known.insert(key.clone(), groups.len());
                groups.push((key, i, min_x, max_y));
            }
        }
    }
    groups.into_iter().map(|(_, i, x, y)| (format!("T{}", i + 1), hex(TOOL_COLORS[i % TOOL_COLORS.len()]), x, y)).collect()
}

/// Ein Stück Kontur, an dem Material stehen bleibt, und wie groß es ist (Welt-Pixel)
pub struct Stay {
    lo: [f64; 2],
    hi: [f64; 2],
    line: Vec<[f64; 2]>,
}

/// Band einer Form als Fläche (Welt-Pixel): wie die App jedes Pixel nur einmal (Schablone in src-ui/lib.rs), sonst
/// werden Ecken und kleine Löcher dunkler – geschlossene Bahnen werden um den Fräser-Radius nach außen und innen
/// versetzt und gerade/ungerade gefüllt (kleines Loch = volle Scheibe), offene Bahnen bleiben Linien
#[derive(Default)]
pub struct BandArea {
    pub col: Color32,
    pub w_px: f32,
    pub tris: Vec<[f32; 2]>,
    pub lines: Vec<Vec<[f64; 2]>>,
    pub dots: Vec<[f64; 2]>,
    /// Haltestege auf der Bahn (gelbe Stücke, so breit wie der Fräser)
    pub tabs: Vec<Vec<[f64; 2]>>,
    /// Tasche: die ganze Fläche (eigene Schicht wie in der App, am Band also etwas dunkler)
    pub pocket: Vec<[f32; 2]>,
    /// Fräser passt nicht: Umriss, rot gestrichelt
    pub no_fit: Vec<Vec<[f64; 2]>>,
    /// hier kommt der Fräser nicht hin, Material bleibt stehen: Stücke der Kontur
    pub stays: Vec<Stay>,
    /// Fräser passt nicht oder bohrt viel zu groß: hier steht ein Ausrufezeichen
    pub mark: Option<[f64; 2]>,
}

/// Kreis, in den der Fräser nicht passt oder der beim Bohren viel größer wird
fn circle_misfit(s: &Value, d: f64) -> bool {
    let Some(w) = s.get("w").and_then(Value::as_f64).filter(|_| s.get("type").and_then(Value::as_str) == Some("circle")) else { return false };
    let hole = 2.0 * w.abs() / MM_TO_PX;
    match s.get("millingMode").and_then(Value::as_str) {
        Some("inside" | "pocket") => crate::toolfit::too_thick(hole, d),
        Some("drill") => crate::toolfit::drills_bigger(hole, d),
        _ => false,
    }
}

/// Stücke der Kontur, an die der Fräser auf diesen Bahnen nicht herankommt (Welt-Pixel), und eine Stelle für das Zeichen
fn stays(s: &Value, d: f64, paths: &[(Vec<[f64; 2]>, bool)]) -> (Vec<Stay>, Option<[f64; 2]>) {
    let text = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or("");
    if !(d > 0.0) || paths.is_empty() || text("type") != "polyline" || !matches!(text("millingMode"), "" | "outside" | "inside" | "pocket") {
        return Default::default();
    }
    let [line] = &shapes::shape_to_paths(s)[..] else { return Default::default() };
    if !line.closed || line.pts.len() < 3 {
        return Default::default();
    }
    let line: Vec<[f64; 2]> = line.pts.iter().map(|q| [q.x / MM_TO_PX, q.y / MM_TO_PX]).collect();
    let paths: Vec<(Vec<[f64; 2]>, bool)> = paths.iter().map(|(l, c)| (l.iter().map(|q| q.map(|v| v / MM_TO_PX)).collect(), *c)).collect();
    let paths: Vec<(&[[f64; 2]], bool)> = paths.iter().map(|(l, c)| (l.as_slice(), *c)).collect();
    let found = crate::leftover::spots(&[&line], &paths, d / 2.0, 0.0, MOST_STAYS);
    // spitze Ecken sind nur rot: ein Zeichen an jedem Buchstaben wäre zu viel
    let mark = found.iter().find(|f| f.kind == crate::leftover::Kind::Narrow).map(|f| f.at().map(|v| v * MM_TO_PX));
    let stay = |f: crate::leftover::Spot| {
        let line: Vec<[f64; 2]> = f.line.into_iter().map(|q| q.map(|v| v * MM_TO_PX)).collect();
        let of = |i: usize| line.iter().fold((f64::MAX, f64::MIN), |m, q| (m.0.min(q[i]), m.1.max(q[i])));
        let (x, y) = (of(0), of(1));
        Stay { lo: [x.0, y.0], hi: [x.1, y.1], line }
    };
    (found.into_iter().map(stay).collect(), mark)
}

/// `left`: Ø des Fräsers, der zuletzt entscheidet, was stehen bleibt (`Tools::last`; 0 = nicht nachsehen)
/// `tabs`: Art der Haltestege wie look.tabs in src/view2dRust.ts ("mill" mit Höhe, "plasma" ohne)
pub fn band_area(s: &Value, d: f64, left: f64, col: Color32, tabs: &str) -> BandArea {
    let rt = d / 2.0 * MM_TO_PX;
    let mut a = BandArea { col, w_px: (d * MM_TO_PX) as f32, ..Default::default() };
    let mut rings: Vec<Vec<[f64; 2]>> = Vec::new();
    let paths = band_paths(s, d);
    for (pts, closed) in paths.iter().cloned() {
        if pts.len() == 2 && pts[0] == pts[1] {
            a.dots.push(pts[0]);
        } else if closed && pts.len() > 2 {
            rings.extend(polyoffset::offset_polygon(&pts, rt, 0.05));
            rings.extend(polyoffset::offset_polygon(&pts, -rt, 0.05));
        } else {
            a.lines.push(pts);
        }
    }
    a.tris = crate::matview::even_odd_tris(&rings);
    // Bahn der Haltestege: erste versetzte Kontur (außen/innen; nicht bei Taschen, wie tab_ring in src-ui/lib.rs)
    let m = s.get("millingMode").and_then(Value::as_str).filter(|m| !m.is_empty()).unwrap_or("outside");
    if m == "pocket" {
        let area: Vec<Vec<[f64; 2]>> = shapes::shape_to_paths(s).iter().filter(|p| p.closed && p.pts.len() > 2).map(|p| p.pts.iter().map(|q| [q.x, q.y]).collect()).collect();
        a.pocket = crate::matview::even_odd_tris(&area);
    }
    // ein dünnerer Fräser für den Rest: dann zählt, ob der hineinpasst
    let (own, rest) = if left > 0.0 && left != d { (left, band_paths(s, left)) } else { (d, vec![]) };
    let last = if own == d { &paths } else { &rest };
    if too_big_with(s, own, last) {
        for p in shapes::shape_to_paths(s) {
            let mut l: Vec<[f64; 2]> = p.pts.iter().map(|q| [q.x, q.y]).collect();
            if l.len() > 1 {
                if p.closed {
                    l.push(l[0]);
                }
                a.no_fit.push(l);
            }
        }
    }
    // ohne Höhe der Stege ist es Plasma: dort gibt es kein „passt nicht hinein“ beim Bohren
    if !a.no_fit.is_empty() || (tabs == "mill" && circle_misfit(s, own)) {
        a.mark = shapes::shape_bounds(s).map(|b| [(b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0]);
    }
    if tabs == "mill" {
        let (l, at) = stays(s, left, last);
        (a.stays, a.mark) = (l, a.mark.or(at));
    }
    if m == "outside" || m == "inside" {
        if let Some((ring, _)) = paths.iter().find(|(p, c)| *c && p.len() > 2) {
            a.tabs = tab_pieces(s, ring, rt, tabs == "mill");
        }
    }
    a
}

fn cum_of(ring: &[[f64; 2]]) -> Vec<f64> {
    let mut cum = vec![0.0];
    for i in 1..=ring.len() {
        let (a, b) = (ring[i - 1], ring[i % ring.len()]);
        cum.push(cum[i - 1] + (b[0] - a[0]).hypot(b[1] - a[1]));
    }
    cum
}

/// Punkt nach Länge s auf dem geschlossenen Ring (point_at in src-ui/lib.rs)
fn point_at(ring: &[[f64; 2]], cum: &[f64], s: f64) -> [f64; 2] {
    let l = cum[cum.len() - 1];
    let s = ((s % l) + l) % l;
    let mut i = 1;
    while i < cum.len() - 1 && cum[i] < s {
        i += 1;
    }
    let (a, b) = (ring[i - 1], ring[i % ring.len()]);
    let f = (s - cum[i - 1]) / (cum[i] - cum[i - 1]).max(1e-12);
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
}

/// Stücke der Haltestege auf der Bahn (tab_pieces in src-ui/lib.rs): je Steg 7 Punkte über die Steglänge
pub fn tab_pieces(s: &Value, ring: &[[f64; 2]], r_px: f64, need_height: bool) -> Vec<Vec<[f64; 2]>> {
    let n = |k: &str| s.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))).filter(|v: &f64| v.is_finite()).unwrap_or(0.0);
    let (len, h) = (n("tabLen"), n("tabH"));
    if len <= 0.0 || (need_height && h <= 0.0) || ring.len() < 3 {
        return vec![];
    }
    let manual = s.get("tabMode").and_then(Value::as_str) == Some("manual");
    let pts: Vec<f64> = s.get("tabPts").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
    let count = n("tabN").round();
    if (manual && pts.is_empty()) || (!manual && count <= 0.0) {
        return vec![];
    }
    let cum = cum_of(ring);
    let total = cum[cum.len() - 1];
    let centers: Vec<f64> = if manual {
        let Some(world) = crate::tabtool::outline(s) else { return vec![] };
        let world: Vec<[f64; 2]> = world.iter().map(|q| [q.x, q.y]).collect();
        let wcum = cum_of(&world);
        let ring_pt: Vec<crate::shapes::Pt> = ring.iter().map(|q| crate::shapes::Pt { x: q[0], y: q[1] }).collect();
        pts.iter()
            .filter_map(|&f| {
                let w = point_at(&world, &wcum, f * wcum[wcum.len() - 1]);
                let (at, d) = crate::tabtool::project(&ring_pt, &cum, crate::shapes::Pt { x: w[0], y: w[1] });
                (d <= r_px * 1.5 + 2.0).then_some(at)
            })
            .collect()
    } else {
        (0..count as usize).map(|k| (k as f64 + 0.5) / count * total).collect()
    };
    let lp = len * MM_TO_PX;
    if !manual && total / (centers.len().max(1) as f64) < 3.0 * (lp / 2.0 + r_px) {
        return vec![];
    }
    centers.iter().map(|c| (0..=6).map(|j| point_at(ring, &cum, c - lp / 2.0 + lp * j as f64 / 6.0)).collect()).collect()
}

/// zwischengespeicherte Bänder. Je Form gemerkt (Schlüssel: Form, Breite, Farbe), damit nur Geändertes neu gerechnet wird.
/// Gerechnet wird in einem Hilfs-Faden: eine Form mit Tausenden Punkten braucht Sekunden, das Fenster soll dabei nicht stehen
#[derive(Default)]
pub struct BandCache {
    key: u64,
    areas: Vec<std::sync::Arc<BandArea>>,
    /// fertige Bänder je Form
    known: std::collections::HashMap<u64, std::sync::Arc<BandArea>>,
    /// läuft gerade: Antwort des Hilfs-Fadens
    job: Option<std::sync::mpsc::Receiver<Vec<(u64, BandArea)>>>,
    /// beim letzten Zusammenstellen fehlte noch etwas
    missing: bool,
    /// Nummern der Fräser an den Formen, mit dem Schlüssel, zu dem sie gehören
    badges: (u64, Vec<(String, Color32, f64, f64)>),
}

fn cache_key(version: u64, mode: &str, shapes_: &[Value], tools: &Tools) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    version.hash(&mut h);
    mode.hash(&mut h);
    shapes_.len().hash(&mut h);
    for t in tools.list.iter().chain(tools.cuts.iter()) {
        t.to_string().hash(&mut h);
    }
    tools.active.hash(&mut h);
    tools.active_cut.hash(&mut h);
    h.finish()
}

/// Schlüssel eines Bands: die ganze Form (Punkte, Art, Stege …), Fräserbreite, Farbe und Steg-Art
fn shape_key(s: &Value, (d, left): (f64, f64), col: Color32, tabs: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.to_string().hash(&mut h);
    (d.to_bits(), left.to_bits()).hash(&mut h);
    col.to_array().hash(&mut h);
    tabs.hash(&mut h);
    h.finish()
}

impl BandCache {
    /// Bänder zur Zeichnung zusammenstellen; Fehlendes geht an den Hilfs-Faden (immer nur einer zugleich).
    /// `true` = noch nicht alles fertig (dann bald neu malen)
    fn update(&mut self, key: u64, mode: &str, shapes_: &[Value], tools: &Tools) -> bool {
        // fertige Antwort abholen
        if let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok(done) => {
                    for (k, a) in done {
                        self.known.insert(k, std::sync::Arc::new(a));
                    }
                    self.job = None;
                    self.key = 0;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.job = None;
                    self.key = 0;
                }
            }
        }
        if self.key == key && !(self.missing && self.job.is_none()) {
            return self.job.is_some();
        }
        let tabs = if mode == "plasma" { "plasma" } else { "mill" };
        let mut areas = Vec::new();
        let mut todo: Vec<(u64, Value, (f64, f64), Color32)> = Vec::new();
        let mut segs = 0usize;
        let mut used = std::collections::HashSet::new();
        let keyed = |at: usize, l: &[Value]| {
            let one = |(i, s): (usize, &Value)| {
                let (d, col) = band(tools, mode, s)?;
                let col = col.gamma_multiply(BAND_ALPHA);
                let d = (d, if tabs == "mill" { tools.last(s, d) } else { 0.0 });
                Some((at + i, shape_key(s, d, col, tabs), d, col))
            };
            l.iter().enumerate().filter_map(one).collect::<Vec<_>>()
        };
        let list = if has_bands(mode) { shapes_ } else { &[] };
        for (i, k, d, col) in many::parts(list, keyed).into_iter().flatten() {
            let s = &list[i];
            used.insert(k);
            match self.known.get(&k) {
                Some(a) => {
                    segs += a.tris.len() + a.pocket.len() + a.lines.iter().map(Vec::len).sum::<usize>();
                    if segs > 600_000 {
                        break;
                    }
                    areas.push(a.clone());
                }
                None => todo.push((k, s.clone(), d, col)),
            }
        }
        // nicht mehr gebrauchte Bänder nicht ewig aufheben (andere Betten, alte Fassungen)
        if self.known.len() > 4 * used.len() + 2000 {
            self.known.retain(|k, _| used.contains(k));
        }
        self.areas = areas;
        self.key = key;
        self.missing = !todo.is_empty();
        if self.missing && self.job.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            let tabs = tabs.to_string();
            let spawned = std::thread::Builder::new().name("bands".into()).spawn(move || {
                let done: Vec<(u64, BandArea)> = todo.into_iter().map(|(k, s, d, col)| (k, band_area(&s, d.0, d.1, col, &tabs))).collect();
                let _ = tx.send(done);
            });
            if spawned.is_ok() {
                self.job = Some(rx);
            }
        }
        self.job.is_some()
    }
}

/// Bänder und Marken über die Zeichenfläche malen
pub fn paint(p: &egui::Painter, view: &View, vr: Rect, mode: &str, shapes_: &[Value], tools: &Tools, cache: &mut BandCache) {
    let scr = |q: [f64; 2]| view.to_screen(vr, q[0] as f32, q[1] as f32);
    let k = view.scale;
    let key = cache_key(view.version(), mode, shapes_, tools);
    if cache.update(key, mode, shapes_, tools) {
        p.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    for a in &cache.areas {
        let w = (a.w_px * k).max(1.0);
        for tris in [&a.pocket, &a.tris] {
            if tris.is_empty() {
                continue;
            }
            let mut m = egui::Mesh::default();
            for q in tris {
                m.colored_vertex(view.to_screen(vr, q[0], q[1]), a.col);
            }
            m.indices = (0..tris.len() as u32).collect();
            p.add(egui::Shape::mesh(m));
        }
        for q in &a.dots {
            p.circle_filled(scr(*q), w / 2.0, a.col);
        }
        for l in &a.lines {
            p.add(egui::Shape::line(l.iter().map(|q| scr(*q)).collect(), Stroke::new(w, a.col)));
        }
    }
    // Haltestege über den Bändern: gelb, so breit wie der Fräser, mindestens 5 Punkte (wie die App)
    let tab_col = Color32::from_rgba_unmultiplied(255, 210, 63, 230);
    for a in &cache.areas {
        let w = (a.w_px * k).max(5.0);
        for t in &a.tabs {
            p.add(egui::Shape::line(t.iter().map(|q| scr(*q)).collect(), Stroke::new(w, tab_col)));
        }
    }
    if mode == "laser" || mode == "plasma" || mode == "lathe" || mode == "plotter" {
        return;
    }
    let mut placed: Vec<(f32, f32)> = Vec::new();
    let f = crate::theme::font(10.0, crate::theme::W::Bold);
    if cache.badges.0 != key {
        cache.badges = (key, badges(tools, shapes_));
    }
    for (t, c, x, y) in &cache.badges.1 {
        let (t, c, at) = (t.clone(), *c, scr([*x, *y]));
        if !vr.expand(20.0).contains(at) {
            continue;
        }
        if placed.len() >= MOST_BADGES {
            break;
        }
        let g = p.layout_no_wrap(t, f.clone(), c);
        let (w, h) = ((g.size().x + 8.0).max(20.0), 14.0);
        let (mut bx, by) = (at.x - 2.0, at.y - h - 3.0);
        while placed.iter().any(|q| (q.0 - bx).abs() < w && (q.1 - by).abs() < h) {
            bx += w + 2.0;
        }
        placed.push((bx, by));
        let r = Rect::from_min_size(pos2(bx, by), egui::vec2(w, h));
        p.rect_filled(r, 4, Color32::from_rgba_unmultiplied(16, 16, 20, 217));
        p.rect_stroke(r, 4, Stroke::new(1.2, c), egui::StrokeKind::Inside);
        p.galley(pos2(r.center().x - g.size().x / 2.0, r.center().y - g.size().y / 2.0), g, c);
    }
}

/// Wo der Fräser nicht hineinpasst, rot und mit „!“. Kommt nach den Linien und der Auswahl, sonst läge deren Weiß darüber
/// (und ausgewählt ist die Form genau dann, wenn man ihr einen Fräser gibt)
pub fn paint_misfits(p: &egui::Painter, view: &View, vr: Rect, cache: &BandCache) {
    let scr = |q: [f64; 2]| view.to_screen(vr, q[0] as f32, q[1] as f32);
    // Fräser passt nicht hinein: Umriss rot gestrichelt (nur, was im Bild liegt)
    for l in cache.areas.iter().flat_map(|a| &a.no_fit) {
        let l: Vec<egui::Pos2> = l.iter().map(|q| scr(*q)).collect();
        if Rect::from_points(&l).intersects(vr) {
            p.extend(egui::Shape::dashed_line(&l, Stroke::new(2.5, hex("#ff4d4d")), 6.0, 4.0));
        }
    }
    // Lücken und Ecken, in die er nicht kommt. Aus der Ferne sind sie kleiner als ein Punkt: dort reicht das Zeichen
    let seen = |s: &&Stay| {
        let r = Rect::from_two_pos(scr(s.lo), scr(s.hi));
        r.width().max(r.height()) > 2.0 && r.intersects(vr)
    };
    for s in cache.areas.iter().flat_map(|a| &a.stays).filter(seen).take(MOST_RED) {
        p.add(egui::Shape::line(s.line.iter().map(|q| scr(*q)).collect(), Stroke::new(2.5, hex("#ff4d4d"))));
    }
    // immer gleich groß: an einem kleinen Loch wäre der Umriss allein nicht zu sehen
    let marks = cache.areas.iter().filter_map(|a| a.mark).map(scr).filter(|q| vr.contains(*q));
    for q in marks.take(MOST_MARKS) {
        p.circle_filled(q, 8.0, hex("#e03131"));
        p.circle_stroke(q, 8.0, Stroke::new(1.2, Color32::WHITE));
        p.text(q, egui::Align2::CENTER_CENTER, "!", crate::theme::font(12.0, crate::theme::W::Bold), Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tools() -> Tools {
        Tools { list: vec![json!({"id": "a", "diameter": 3}), json!({"id": "b", "diameter": 6})], active: None, cuts: vec![], active_cut: None }
    }

    fn tri_area(t: &[[f32; 2]]) -> f64 {
        t.chunks(3).map(|c| (((c[1][0] - c[0][0]) * (c[2][1] - c[0][1]) - (c[2][0] - c[0][0]) * (c[1][1] - c[0][1])) as f64 / 2.0).abs()).sum()
    }

    #[test]
    fn a_cutter_that_does_not_fit_gets_a_mark() {
        let c = |dia: f64, m: &str| json!({"type": "circle", "x": 40, "y": 30, "w": dia, "h": dia, "millingMode": m});
        let mark = |s: &Value, tabs: &str| band_area(s, 8.0, 8.0, Color32::WHITE, tabs).mark;
        for m in ["inside", "pocket", "drill"] {
            assert_eq!(mark(&c(4.0, m), "mill"), Some([40.0, 30.0]), "{m}");
            assert_eq!(mark(&c(12.0, m), "mill"), None, "{m}");
        }
        // exactly as big: too thick for a circle, right for drilling
        assert!(mark(&c(8.0, "inside"), "mill").is_some() && mark(&c(8.0, "drill"), "mill").is_none());
        assert!(mark(&c(4.0, "outside"), "mill").is_none() && mark(&c(4.0, "on-line"), "mill").is_none());
        assert!(mark(&c(4.0, "drill"), "plasma").is_none());
        let slot = json!({"type": "polyline", "closed": true, "millingMode": "inside", "x": 0, "y": 0, "w": 60, "h": 10, "points": [{"x": 0, "y": 0}, {"x": 60, "y": 0}, {"x": 60, "y": 10}, {"x": 0, "y": 10}]});
        assert_eq!(mark(&slot, "mill"), Some([30.0, 5.0]));
    }

    #[test]
    fn gaps_the_cutter_cannot_enter_are_red() {
        // 80 × 40 mm with a slot 5 mm wide and 30 mm deep on the right
        let pts = [[0, 0], [80, 0], [80, 17], [50, 17], [50, 22], [80, 22], [80, 40], [0, 40]];
        let mut s = json!({"type": "polyline", "closed": true, "millingMode": "outside", "points": pts.iter().map(|p| json!({"x": p[0] * 2, "y": p[1] * 2})).collect::<Vec<_>>()});
        let a = |s: &Value, d: f64, tabs: &str| band_area(s, d, d, Color32::WHITE, tabs);
        let b = a(&s, 8.0, "mill");
        assert_eq!(b.stays.len(), 1);
        assert!(b.stays[0].line.iter().all(|q| q[0] > 99.0 && q[1] > 33.9 && q[1] < 44.1), "only the slot: {:?}", b.stays[0].line);
        assert!(b.stays[0].lo[0] < 101.0 && b.stays[0].hi[1] > 43.9);
        let m = b.mark.unwrap();
        assert!((m[0] - 100.0).abs() < 1.0 && (m[1] - 39.0).abs() < 5.1, "{m:?}");
        // a thinner cutter, plasma, and with a second tool for the rest: nothing is red
        assert!(a(&s, 3.0, "mill").stays.is_empty() && a(&s, 3.0, "mill").mark.is_none());
        assert!(a(&s, 8.0, "plasma").stays.is_empty());
        // sharp points are red as well, but without the mark
        let wedge = json!({"type": "polyline", "closed": true, "millingMode": "inside", "points": [{"x": 0, "y": 0}, {"x": 240, "y": 0}, {"x": 0, "y": 60}]});
        let b = a(&wedge, 6.0, "mill");
        assert!(b.stays.len() == 1 && b.mark.is_none());
        // a second, thinner cutter for the rest: it goes by that one, but only where there is a rest pass
        let t = |id: &str, kind: &str, d: f64| json!({"id": id, "type": kind, "diameter": d});
        let tools = Tools { list: vec![t("a", "endmill", 8.0), t("b", "endmill", 3.0), t("c", "endmill", 6.0), t("k", "dragknife", 1.0)], active: Some("a".into()), cuts: vec![], active_cut: None };
        for (rest, mode, want) in [("b", "inside", 3.0), ("c", "pocket", 6.0), ("b", "outside", 8.0), ("k", "inside", 8.0), ("gone", "inside", 8.0)] {
            (s["restToolId"], s["millingMode"]) = (json!(rest), json!(mode));
            assert_eq!(tools.last(&s, 8.0), want, "{rest} {mode}");
        }
        s["toolId"] = json!("k");
        assert_eq!(tools.last(&s, 1.0), 0.0);
        // a strip of 5 mm: 8 mm does not fit, 3 mm for the rest does
        let strip = json!({"type": "polyline", "closed": true, "millingMode": "pocket", "points": [{"x": 0, "y": 0}, {"x": 60, "y": 0}, {"x": 60, "y": 10}, {"x": 0, "y": 10}]});
        let with = |left: f64| band_area(&strip, 8.0, left, Color32::WHITE, "mill");
        assert!(!with(8.0).no_fit.is_empty() && with(8.0).mark.is_some());
        assert!(with(3.0).no_fit.is_empty() && with(3.0).mark.is_none() && with(3.0).stays.is_empty());
    }

    #[test]
    fn band_is_an_area_painted_once() {
        let px = MM_TO_PX;
        // Loch Ø5, innen, Fräser Ø4: Bahn r = 0,5 mm, Band bis 2,5 mm = volle Scheibe ohne Überlappung
        let h = json!({"type": "circle", "x": 0, "y": 0, "w": 2.5 * px, "h": 2.5 * px, "millingMode": "inside"});
        let a = band_area(&h, 4.0, 4.0, Color32::WHITE, "mill");
        let disc = std::f64::consts::PI * (2.5 * px).powi(2);
        assert!((tri_area(&a.tris) - disc).abs() / disc < 0.01, "{} vs {disc}", tri_area(&a.tris));
        // großer Kreis außen: Ring 4 mm breit um r = 22 mm
        let c = json!({"type": "circle", "x": 0, "y": 0, "w": 20.0 * px, "h": 20.0 * px, "millingMode": "outside"});
        let a = band_area(&c, 4.0, 4.0, Color32::WHITE, "mill");
        let ring = std::f64::consts::PI * ((24.0 * px).powi(2) - (20.0 * px).powi(2));
        assert!((tri_area(&a.tris) - ring).abs() / ring < 0.01);
        assert!(a.lines.is_empty() && a.dots.is_empty());
    }

    #[test]
    fn pockets_are_filled_and_small_holes_are_marked() {
        let px = MM_TO_PX;
        let sq = |w: f64, m: &str| {
            let w = w * px;
            json!({"type": "polyline", "closed": true, "millingMode": m, "points": [{"x": 0, "y": 0}, {"x": w, "y": 0}, {"x": w, "y": w}, {"x": 0, "y": w}]})
        };
        let a = band_area(&sq(20.0, "pocket"), 4.0, 4.0, Color32::WHITE, "mill");
        assert!((tri_area(&a.pocket) - (20.0 * px).powi(2)).abs() < 1.0 && a.no_fit.is_empty());
        for m in ["pocket", "inside"] {
            let a = band_area(&sq(3.0, m), 4.0, 4.0, Color32::WHITE, "mill");
            assert_eq!((a.no_fit.len(), a.no_fit[0].len()), (1, 5), "{m}");
        }
        assert!(!too_big(&sq(3.0, "outside"), 4.0) && !too_big(&sq(3.0, "on-line"), 4.0) && !too_big(&sq(3.0, "vcarve"), 4.0));
        let hole = json!({"type": "circle", "x": 0, "y": 0, "w": 1.5 * px, "h": 1.5 * px, "millingMode": "inside"});
        assert!(too_big(&hole, 4.0) && !too_big(&hole, 2.0));
        // Sperrzone und „nicht fräsen“: kein Band
        let mut k = sq(20.0, "inside");
        k["noMill"] = json!(true);
        assert!(band(&tools(), "mill", &k).is_none());
    }

    #[test]
    fn tabs_sit_on_the_tool_path() {
        let px = MM_TO_PX;
        let c = json!({"type": "circle", "x": 0, "y": 0, "w": 50.0 * px, "h": 50.0 * px, "millingMode": "outside", "tabN": 4, "tabLen": 6, "tabH": 2});
        let a = band_area(&c, 4.0, 4.0, Color32::WHITE, "mill");
        assert_eq!(a.tabs.len(), 4);
        for t in &a.tabs {
            assert_eq!(t.len(), 7);
            for q in t {
                assert!(((q[0].hypot(q[1])) / px - 52.0).abs() < 0.05);
            }
            let l: f64 = t.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
            assert!((l / px - 6.0).abs() < 0.05);
        }
        // ohne Höhe bei der Fräse: keine Stege; Tasche: keine
        assert!(band_area(&json!({"type": "circle", "x": 0, "y": 0, "w": 50.0 * px, "millingMode": "outside", "tabN": 4, "tabLen": 6}), 4.0, 4.0, Color32::WHITE, "mill").tabs.is_empty());
        assert!(band_area(&json!({"type": "circle", "x": 0, "y": 0, "w": 50.0 * px, "millingMode": "pocket", "tabN": 4, "tabLen": 6, "tabH": 2}), 4.0, 4.0, Color32::WHITE, "mill").tabs.is_empty());
    }

    #[test]
    fn bands_and_badges_like_the_app() {
        let t = tools();
        let c = json!({"id": "c1", "type": "circle", "x": 0, "y": 0, "w": 20, "h": 20, "millingMode": "outside"});
        let (d, col) = band(&t, "mill", &c).unwrap();
        assert_eq!(d, 3.0);
        assert_eq!(col, hex("#ff9f43"));
        let p = band_paths(&c, d);
        let r = (p[0].0[0][0].powi(2) + p[0].0[0][1].powi(2)).sqrt();
        assert!((r - 23.0).abs() < 1e-9);
        assert!(band(&t, "laser", &c).is_none());
        // ein Werkzeug: keine Marken
        assert!(badges(&t, std::slice::from_ref(&c)).is_empty());
        let c2 = json!({"id": "c2", "type": "circle", "x": 100, "y": 0, "w": 10, "h": 10, "toolId": "b"});
        let b = badges(&t, &[c.clone(), c2]);
        assert_eq!(b.len(), 2);
        assert_eq!(b[1].0, "T2");
        assert_eq!(b[1].1, hex("#c084fc"));
        assert_eq!((b[1].2, b[1].3), (90.0, 10.0));
        assert!(band_paths(&json!({"type": "circle", "x": 0, "y": 0, "w": 1, "millingMode": "inside"}), 3.0).is_empty());
    }

    #[test]
    fn bands_are_built_in_the_background_and_kept_per_shape() {
        let px = MM_TO_PX;
        let sq = |x: f64| json!({"type": "polyline", "closed": true, "millingMode": "outside", "points": [{"x": x, "y": 0}, {"x": x + 20.0 * px, "y": 0}, {"x": x + 20.0 * px, "y": 20.0 * px}, {"x": x, "y": 20.0 * px}]});
        let shapes = vec![sq(0.0), sq(100.0 * px)];
        let mut c = BandCache::default();
        let wait = |c: &mut BandCache, key: u64, shapes: &[Value]| {
            let t = std::time::Instant::now();
            while c.update(key, "mill", shapes, &tools()) {
                assert!(t.elapsed().as_secs() < 20, "band job never finished");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            // fertige Antwort: noch einmal zusammenstellen
            c.update(key, "mill", shapes, &tools());
        };
        wait(&mut c, 1, &shapes);
        assert_eq!(c.areas.len(), 2);
        assert!(c.areas.iter().all(|a| !a.tris.is_empty()));
        let first = c.areas[0].clone();
        // one shape changes: the other band is taken over unchanged, not rebuilt
        let moved = vec![shapes[0].clone(), sq(200.0 * px)];
        wait(&mut c, 2, &moved);
        assert_eq!(c.areas.len(), 2);
        assert!(std::sync::Arc::ptr_eq(&c.areas[0], &first));
        assert!(!std::sync::Arc::ptr_eq(&c.areas[1], &first));
        // same drawing again: nothing to compute, answer right away
        assert!(!c.update(3, "mill", &moved, &tools()));
        assert_eq!(c.areas.len(), 2);
    }
}
