//! WERKZEUGREIHE IM ENTWURF (rackView.ts, drawingZero.ts, rack in src-ui/deco.rs und src-ui/d3.rs): Plätze und fester
//! Längensensor in 2D und 3D, Reihe als Sperrzone einfügen. Rechnung: src-tauri/src/magazine.rs (rack_look, rack_box).
//!
//! Wo der Nullpunkt der Zeichnung auf der Maschine liegt: verbunden und referenziert der wirkliche, sonst der gewählte
//! Spannplatz, sonst der zuletzt gesehene (`cnc_craft_last_zero`, je Maschine, nur in der eigenen Datei). Hier fährt nichts.
use crate::magazine::{self, Magazine, XY};
use crate::settings::Settings;
use crate::theme;
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Shape, Stroke};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const KEY_ZERO: &str = "cnc_craft_last_zero";
const K: f64 = crate::project::MM_TO_PX;

/// ein Platz in der Zeichnung (mm)
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    n: f64,
    x: f64,
    y: f64,
    dia: f64,
    /// Farbe des Werkzeugs; None = leer oder gerade in der Spindel
    color: Option<Color32>,
    arrow: Option<[f64; 2]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    bx: [f64; 4],
    wide: Option<[f64; 4]>,
    parts: Vec<Part>,
    sensor: Option<[f64; 2]>,
    size: f64,
    top: f64,
}

#[derive(Default)]
pub struct Rack {
    look: Option<Look>,
    at: Option<Instant>,
    /// zuletzt gemerkter Nullpunkt dieser Verbindung (nicht jedes Bild in die Einstellungen sehen)
    seen: Option<(String, XY)>,
}

fn close(a: &XY, b: &XY) -> bool {
    (a.x - b.x).abs() < 0.02 && (a.y - b.y).abs() < 0.02
}

fn remembered(all: Option<&Value>, key: &str) -> Option<XY> {
    let v = all?.get(key)?;
    let n = |k: &str| v[k].as_f64().filter(|x| x.is_finite());
    Some(XY { x: n("x")?, y: n("y")? })
}

/// Liste aller Maschinen mit dem neuen Nullpunkt; None = schon so gemerkt
fn remember(all: Option<Value>, key: &str, z: &XY) -> Option<Value> {
    if remembered(all.as_ref(), key).is_some_and(|o| close(&o, z)) {
        return None;
    }
    let mut all = all.filter(Value::is_object).unwrap_or_else(|| json!({}));
    let r = |v: f64| (v * 1000.0).round() / 1000.0;
    all[key] = json!({ "x": r(z.x), "y": r(z.y) });
    Some(all)
}

/// Lage der Reihe in der Zeichnung (look, partsOf in rackView.ts); None = noch kein Platz eingetragen
fn look(m: &Magazine, zero: XY, tools: &[Value], sensor: Option<[f64; 2]>) -> Option<Look> {
    let (zx, zy) = (zero.x, zero.y);
    let l = magazine::rack_look(m, zero)?;
    let rect = |v: &Value| Some([v["x0"].as_f64()?, v["y0"].as_f64()?, v["x1"].as_f64()?, v["y1"].as_f64()?]);
    let parts = m
        .slots
        .iter()
        .filter(|s| s.set)
        .zip(l["slots"].as_array()?)
        .map(|(s, p)| {
            let at = tools.iter().position(|t| !s.tool_id.is_empty() && t["id"].as_str() == Some(s.tool_id.as_str()));
            Part {
                n: s.n,
                x: s.x - zx,
                y: s.y - zy,
                dia: at.map_or(0.0, |i| crate::libdata::num(&tools[i], "diameter")),
                color: at.filter(|_| m.in_spindle != s.n).map(crate::rpanel::tool_color),
                arrow: p["arrow"].as_array().and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])),
            }
        })
        .collect();
    Some(Look { bx: rect(&l["box"])?, wide: rect(&l["wide"]), parts, sensor: sensor.map(|s| [s[0] - zx, s[1] - zy]), size: m.size, top: m.top })
}

impl App {
    /// wirklicher Nullpunkt auf der Maschine (live in drawingZero.ts)
    fn zero_live(&self) -> Option<XY> {
        let l = &self.link;
        if !l.connected() || !l.is_grbl() || l.state.is_empty() || l.state.starts_with("Alarm") {
            return None;
        }
        let inches = l.settings.get("$13").is_some_and(|s| !s.trim().is_empty() && crate::importdxf::parse_float(s.trim()) == 1.0);
        if inches || !crate::placeswin::homed(&l.settings, l.home_state()) {
            return None;
        }
        let (m, w) = (l.mpos?, l.wpos?);
        Some(XY { x: m[0] - w[0], y: m[1] - w[1] })
    }

    pub(crate) fn drawing_zero(&self, st: &Settings) -> Option<XY> {
        self.zero_live()
            .or_else(|| crate::placeswin::active_zero(st, "mill", self.project.active, self.project.bed))
            .or_else(|| remembered(st.json(KEY_ZERO).as_ref(), &crate::tcmag::machine_key(st)))
    }

    /// jedes Bild: Nullpunkt merken, Lage der Reihe alle halbe Sekunde frisch
    pub(crate) fn rack_frame(&mut self) {
        let mill = self.project.machine_mode(self.project.active) == "mill";
        if let Some(z) = self.zero_live().filter(|_| mill) {
            let target = self.link.target.clone();
            if !self.rest.rack.seen.as_ref().is_some_and(|(t, o)| *t == target && close(o, &z)) {
                let st = Settings::load();
                if let Some(all) = remember(st.json(KEY_ZERO), &crate::tcmag::machine_key(&st), &z) {
                    crate::rpanel::store_keys(self, &[(KEY_ZERO, all.to_string())]);
                }
                self.rest.rack.seen = Some((target, z));
                self.rest.rack.at = None;
            }
        }
        if self.rest.rack.at.is_some_and(|a| a.elapsed() < Duration::from_millis(500)) {
            return;
        }
        self.rest.rack.at = Some(Instant::now());
        self.rest.rack.look = mill.then(|| self.rack_now()).flatten();
    }

    fn rack_now(&mut self) -> Option<Look> {
        let st = Settings::load();
        let m = crate::tcmag::load(&st);
        if m.kind != "rack" || crate::gcodesteps::Rotary::load(&st).on {
            return None;
        }
        let zero = self.drawing_zero(&st)?;
        self.probe.load();
        let s = &self.probe.set;
        let sensor = (s.get("sensorSet") == 1.0 && s.get("tcMode") == 1.0).then(|| [s.get("sx"), s.get("sy")]);
        let tools = st.json("cnc_craft_tool_library").and_then(|v| v.as_array().cloned()).unwrap_or_default();
        look(&m, zero, &tools, sensor)
    }

    /// Reihe auf der Zeichenfläche (in 3D liegt sie auf der Oberseite, dazu die Klötze aus `rack_walls`)
    pub(crate) fn rack_overlay(&self, p: &egui::Painter, vr: egui::Rect) {
        let Some(l) = self.rest.rack.look.as_ref().filter(|_| self.a2.mat_view.is_none()) else { return };
        let scr = |x: f64, y: f64| self.view.to_screen(vr, (x * K) as f32, (y * K) as f32);
        let line = Color32::from_rgb(0x9a, 0xa5, 0xb5);
        let ring = |b: &[f64; 4]| vec![scr(b[0], b[1]), scr(b[2], b[1]), scr(b[2], b[3]), scr(b[0], b[3]), scr(b[0], b[1])];
        let st = Stroke::new(1.2, line);
        if let Some(w) = &l.wide {
            p.extend(Shape::dashed_line(&ring(w), st, 4.0, 4.0));
        }
        let b = ring(&l.bx);
        p.add(Shape::convex_polygon(b[..4].to_vec(), Color32::from_rgba_unmultiplied(120, 130, 145, 46), Stroke::NONE));
        p.add(Shape::line(b, st));
        let left_top = scr(l.bx[0], l.bx[3]);
        // Maßstab an der Stelle des Platzes (in 3D überall anders)
        let px = |x: f64, y: f64| (scr(x + 1.0, y) - scr(x, y)).length();
        for s in &l.parts {
            let (c, k) = (scr(s.x, s.y), px(s.x, s.y));
            let r = ((l.size / 2.0) as f32 * k * 0.8).max(3.0);
            match s.color {
                Some(col) => {
                    p.circle(c, r, Color32::from_rgb(0x8a, 0x93, 0xa1), Stroke::new(2.0, col));
                    p.circle_stroke(c, r * 0.78, Stroke::new(1.0, Color32::from_rgba_unmultiplied(20, 22, 26, 115)));
                    if s.dia > 0.0 {
                        let rc = (r * 0.7).min(((s.dia / 2.0) as f32 * k).max(1.0));
                        p.circle(c, rc, Color32::from_rgb(0xd5, 0xda, 0xe0), Stroke::new(0.8, Color32::from_rgba_unmultiplied(20, 22, 26, 180)));
                    }
                }
                None => {
                    p.circle_filled(c, r, Color32::from_rgba_unmultiplied(120, 130, 145, 38));
                    let pts: Vec<egui::Pos2> = (0..=48).map(|i| i as f32 / 48.0 * std::f32::consts::TAU).map(|a| c + vec2(a.cos(), a.sin()) * r).collect();
                    p.extend(Shape::dashed_line(&pts, Stroke::new(1.6, line), 3.0, 3.0));
                }
            }
            if let Some(a) = s.arrow {
                // von hier fährt die Spindel ein
                let from = scr(a[0], a[1]);
                p.line_segment([from, c], Stroke::new(1.0, line));
                let d = c - from;
                if d.length() > 6.0 {
                    let (u, n) = (d.normalized() * 6.0, d.normalized().rot90() * 3.0);
                    p.add(Shape::convex_polygon(vec![c, c - u + n, c - u - n], line, Stroke::NONE));
                }
            }
            let font = theme::font((r * 0.8).clamp(9.0, 15.0), theme::W::Bold);
            let n = crate::jsmath::js_num(s.n);
            if s.color.is_some() {
                for o in [vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(0.0, -1.0), vec2(0.0, 1.0)] {
                    p.text(c + o, Align2::CENTER_CENTER, &n, font.clone(), Color32::from_rgba_unmultiplied(15, 17, 21, 217));
                }
            }
            p.text(c, Align2::CENTER_CENTER, &n, font, Color32::from_rgb(0xf0, 0xf2, 0xf5));
        }
        let small = theme::font(12.0, theme::W::Semi);
        p.text(left_top - vec2(0.0, 4.0), Align2::LEFT_BOTTOM, self.tx.t("mag.title"), small.clone(), line);
        if let Some([x, y]) = l.sensor {
            let (c, col) = (scr(x, y), Color32::from_rgb(0xff, 0xb0, 0x20));
            let r = (8.0 * px(x, y)).max(4.0);
            let st = Stroke::new(1.6, col);
            p.circle_stroke(c, r, st);
            p.line_segment([pos2(c.x - r * 1.4, c.y), pos2(c.x + r * 1.4, c.y)], st);
            p.line_segment([pos2(c.x, c.y - r * 1.4), pos2(c.x, c.y + r * 1.4)], st);
            p.text(c + vec2(0.0, r * 1.5), Align2::CENTER_TOP, self.tx.t("mag.sensor"), small, col);
        }
    }

    /// Plätze als Klötze für die 3D-Ansicht: leer flach, belegt bis zur Höhe der Reihe (über der Oberseite)
    pub(crate) fn rack_walls(&self, t: f64) -> Vec<crate::design3d::Wall> {
        let Some(l) = &self.rest.rack.look else { return vec![] };
        let r = l.size / 2.0;
        l.parts
            .iter()
            .map(|p| crate::design3d::Wall {
                paths: vec![(vec![[p.x - r, p.y - r], [p.x + r, p.y - r], [p.x + r, p.y + r], [p.x - r, p.y + r]], true)],
                z: -t,
                zt: if p.color.is_some() { l.top.max(0.0) } else { 0.0 },
                rgb: p.color.map_or([92, 99, 112], |c| [c.r(), c.g(), c.b()]),
                ko: true,
                drill: None,
            })
            .collect()
    }

    /// insertRackZone: Reihe mit Einfahrt als Sperrzone; eine früher eingefügte wird ersetzt
    pub(crate) fn rack_zone(&mut self) {
        let st = Settings::load();
        let m = self.mag_now().get();
        let Some(b) = self.drawing_zero(&st).and_then(|z| magazine::rack_box(&m, z, true)) else {
            self.log(self.tx.t("mag.notShown"));
            return;
        };
        let pts = crate::shapes::make_rect_points(b.x0 * K, b.y0 * K, b.x1 * K, b.y1 * K, 0.0);
        let mut s = crate::edit::polyline(&mut self.seed, &pts, true, "outside");
        s["keepOut"] = json!({ "height": m.top, "margin": crate::keepout::KEEP_MARGIN });
        s["rackZone"] = json!(true);
        let old = self.project.shapes().iter().enumerate().filter(|(_, s)| crate::shapes::truthy(s.get("rackZone"))).map(|(i, _)| i).collect();
        self.ed.replace(&mut self.project, &old, vec![s]);
        self.refresh(false);
        let z = crate::unitfld::fmt_len_u(m.top + crate::keepout::KEEP_MARGIN, 2.0);
        self.log(self.tx.tv("mag.zoneDone", &[("z", z)]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rack() -> Magazine {
        magazine::clean_magazine(&json!({ "kind": "rack", "entry": "fork", "dir": "x+", "slide": 30, "size": 40, "top": 25, "inSpindle": 2, "slots": [
            { "n": 1, "toolId": "a", "x": -100, "y": -20, "z": -50, "set": true },
            { "n": 2, "toolId": "b", "x": -100, "y": -70, "z": -50, "set": true },
            { "n": 3, "toolId": "", "x": 0, "y": 0, "z": 0, "set": false } ] }))
    }

    #[test]
    fn rack_lies_at_machine_position_minus_zero() {
        let tools = [json!({ "id": "a", "diameter": 6 }), json!({ "id": "b", "diameter": 3 })];
        let l = look(&rack(), XY { x: -300.0, y: -200.0 }, &tools, Some([-290.0, -190.0])).unwrap();
        assert_eq!(l.parts.len(), 2);
        assert_eq!((l.parts[0].x, l.parts[0].y, l.parts[0].dia), (200.0, 180.0, 6.0));
        assert!(l.parts[0].color.is_some() && l.parts[0].arrow.is_some());
        // steckt in der Spindel: Platz ist leer
        assert!(l.parts[1].color.is_none());
        assert_eq!(l.bx, [180.0, 110.0, 220.0, 200.0]);
        assert!(l.wide.is_some());
        assert_eq!(l.sensor, Some([10.0, 10.0]));
        let mut none = rack();
        none.slots.clear();
        assert!(look(&none, XY { x: 0.0, y: 0.0 }, &tools, None).is_none());
    }

    #[test]
    fn last_zero_is_kept_per_machine() {
        let z = XY { x: -10.00049, y: 5.0 };
        let all = remember(None, "a|A", &z).unwrap();
        assert_eq!(all, json!({ "a|A": { "x": -10.0, "y": 5.0 } }));
        // gleiche Stelle: nicht noch einmal schreiben
        assert!(remember(Some(all.clone()), "a|A", &z).is_none());
        let two = remember(Some(all), "b|B", &XY { x: 1.0, y: 2.0 }).unwrap();
        assert!(remembered(Some(&two), "a|A").is_some_and(|o| close(&o, &z)));
        assert!(remembered(Some(&two), "c|C").is_none());
        assert!(remembered(Some(&json!({ "x": { "x": "1" } })), "x").is_none());
    }
}
