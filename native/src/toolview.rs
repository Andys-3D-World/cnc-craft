//! WERKZEUG-ANSICHT („Werkzeuge zeigen“) WIE IN DER APP – src/view2dRust.ts (look.band), src-ui/lib.rs (Fräserbreite:
//! Band so breit wie der Fräser auf der versetzten Bahn, 22 % deckend), src/toolView.ts toolBadges und src-ui/deco.rs
//! draw_badges (Marken T1, T2 … links über jeder Gruppe, nur wenn mehr als ein Werkzeug benutzt wird). Schalter wie in
//! der App: cnc_craft_editor_options.showTools (ab Werk an), geschrieben nur in trial-settings.json.
//! Fräse: Fräser der Form (toolId → aktives → erstes); Plasma: Schnitt der Form (Fuge, mindestens 0,3 mm). Laser und
//! Plotter: nichts. Taschen-Füllung und die rote Strichlinie „Fräser passt nicht“ zeigt das Probestück noch nicht.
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

    /// Plasma-Schnitt einer Form (cutForShape)
    pub fn cut_for(&self, s: &Value) -> Option<&Value> {
        Self::pick(&self.cuts, s.get("plasmaCutId").and_then(Value::as_str), self.active_cut.as_deref()).map(|x| x.1)
    }
}

/// Band einer Form: Durchmesser (mm) und Farbe
pub fn band(tools: &Tools, mode: &str, s: &Value) -> Option<(f64, Color32)> {
    if s.get("type").and_then(Value::as_str) == Some("image") {
        return None;
    }
    match mode {
        "laser" | "plotter" | "lathe" => None,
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
        let k = 96;
        let ring = (0..k).map(|i| {
            let a = i as f64 / k as f64 * std::f64::consts::TAU;
            [n("x") + r * a.cos(), n("y") + r * a.sin()]
        });
        return vec![(ring.collect(), true)];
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

/// Marken T1, T2 … je Gruppe und Werkzeug (toolBadges): Text, Farbe, linke Kante, obere Kante (Welt-Pixel)
pub fn badges(tools: &Tools, shapes_: &[Value]) -> Vec<(String, Color32, f64, f64)> {
    let mut used: Vec<usize> = shapes_.iter().filter_map(|s| tools.tool_for(s).map(|t| t.0)).collect();
    used.sort_unstable();
    used.dedup();
    if used.len() < 2 {
        return Vec::new();
    }
    let mut groups: Vec<(String, usize, f64, f64)> = Vec::new();
    for s in shapes_ {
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
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => {
                g.2 = g.2.min(min_x);
                g.3 = g.3.max(max_y);
            }
            None => groups.push((key, i, min_x, max_y)),
        }
    }
    groups.into_iter().map(|(_, i, x, y)| (format!("T{}", i + 1), hex(TOOL_COLORS[i % TOOL_COLORS.len()]), x, y)).collect()
}

/// Bänder und Marken über die Zeichenfläche malen
pub fn paint(p: &egui::Painter, view: &View, vr: Rect, mode: &str, shapes_: &[Value], tools: &Tools) {
    let scr = |q: [f64; 2]| view.to_screen(vr, q[0] as f32, q[1] as f32);
    let k = view.scale;
    let mut segs = 0usize;
    for s in shapes_ {
        let Some((d, col)) = band(tools, mode, s) else { continue };
        let w = ((d * MM_TO_PX) as f32 * k).max(1.0);
        let st = Stroke::new(w, col.gamma_multiply(BAND_ALPHA));
        for (pts, closed) in band_paths(s, d) {
            segs += pts.len();
            if segs > 200_000 {
                return;
            }
            if pts.len() == 2 && pts[0] == pts[1] {
                p.circle_filled(scr(pts[0]), w / 2.0, st.color);
                continue;
            }
            let mut line: Vec<egui::Pos2> = pts.iter().map(|q| scr(*q)).collect();
            if closed {
                line.push(line[0]);
            }
            p.add(egui::Shape::line(line, st));
        }
    }
    if mode == "laser" || mode == "plasma" || mode == "lathe" || mode == "plotter" {
        return;
    }
    let mut placed: Vec<(f32, f32)> = Vec::new();
    let f = crate::theme::font(10.0, crate::theme::W::Bold);
    for (t, c, x, y) in badges(tools, shapes_) {
        let g = p.layout_no_wrap(t, f.clone(), c);
        let (w, h) = ((g.size().x + 8.0).max(20.0), 14.0);
        let at = scr([x, y]);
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tools() -> Tools {
        Tools { list: vec![json!({"id": "a", "diameter": 3}), json!({"id": "b", "diameter": 6})], active: None, cuts: vec![], active_cut: None }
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
}
