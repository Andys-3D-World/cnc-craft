//! BILD DES FRÄSERS IM WERKZEUG-EDITOR – wie die Linien-Zeichnung der App (core/src/toolsvg.rs, Umriss toolprofile.rs):
//! Seitenansicht maßstäblich (Schaft, Schneiden mit Spiral-Richtung, Spitze je Art, Bemaßung Ø / Schneidenlänge /
//! Gesamtlänge / Schaft / Winkel) und Ansicht von unten (Kreis mit N Schneiden). Erst rechnen (`side`, `end`: dieselben
//! Punkte wie im SVG der App, im Test Zahl für Zahl verglichen), dann mit dem egui-Maler zeichnen (`paint_side`, `paint_end`).
//! Wie die App legt das Probestück darüber das „Foto“ (toolRender.ts): derselbe 3D-Körper mit Spannuten, Drall, blankem
//! Metall und Beschichtungs-Farbe, auf dem Prozessor gerechnet (toolmesh.rs `picture`), als Bild an genau die Stelle des
//! Umrisses. Nur wenn kein Bild entsteht, bleibt die Linien-Zeichnung.
//! Dazu die Belastungs-Anzeige (calcops.rs `cutLoad`, Texte wie load_html in src-ui/toolh.rs).

use crate::gcodesim::{mn, mx};
use crate::jsmath::{cos, js_round, sin, tan};
use crate::toolprofile::{cone_height, full_profile, Geom};
use eframe::egui::{self, epaint, pos2, Color32, Pos2, Shape, Stroke};
use serde_json::{json, Value};
use std::f64::consts::PI;

pub type P = [f64; 2];

/// Maße, aus denen kein Umriss wird (leeres Feld beim Tippen)?
fn unusable(g: &Value) -> bool {
    ["diameter", "shankDia", "fluteLen", "length", "angle", "tipDia", "cornerR", "pitch", "neckDia", "headH"].iter().any(|k| g.get(k).is_some_and(|v| !v.is_number()))
}

/// Werkzeug wie `Tool` in toolsvg.rs: Umriss, Schneiden, Spirale; ohne brauchbare Maße ein kleiner Platzhalter
struct Tool {
    g: Geom,
    flutes: f64,
    helix: String,
    cut: Vec<P>,
    all: Vec<P>,
    top: f64,
    total: f64,
    cone: f64,
}
impl Tool {
    fn new(v: &Value) -> Tool {
        let g = Geom::from_json(v);
        let num = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
        let (cut, all, top, total) = full_profile(&g);
        let cone = cone_height(&g);
        let fine = |pts: &[P]| pts.iter().flatten().all(|v| v.is_finite());
        let ok = !unusable(v) && fine(&cut) && fine(&all) && top.is_finite() && total.is_finite() && cone.is_finite();
        let (cut, all, top, total, cone) = if !ok {
            (vec![[0.0, 0.0], [1.0, 0.0], [1.0, 2.0]], vec![[0.0, 0.0], [1.0, 0.0], [1.0, 6.0]], 2.0, 6.0, 0.0)
        } else {
            (cut, all, top, total, cone)
        };
        Tool { flutes: mx(1.0, mn(12.0, js_round(num("flutes")))), helix: v.get("helix").and_then(Value::as_str).unwrap_or("").into(), g, cut, all, top, total, cone }
    }
    fn conical(&self) -> bool {
        matches!(self.g.kind.as_str(), "vbit" | "chamfer" | "countersink" | "roundover")
    }
    /// Was das Foto zeigt (`picture` in toolsvg.rs): Schneiden bis oben an die Nuten, dann der Rest bis zum Schaftende
    fn photo(&self, v: &Value, view: &'static str, frame: [f64; 4], at: [f64; 4]) -> Option<Photo> {
        if !(at[2] > 0.0 && at[3] > 0.0) {
            return None;
        }
        let mut cut = self.cut.clone();
        let last = cut[cut.len() - 1];
        if (last[1] - self.top).abs() > 1e-9 {
            cut.push([last[0], self.top]);
        }
        let mut rest = vec![cut[cut.len() - 1]];
        rest.extend_from_slice(&self.all[self.cut.len()..]);
        Some(Photo { tool: photo_tool(v), cut, rest, view, frame, at })
    }
}

/// Bild wie ein Foto (toolRender.ts): was toolmesh.rs `picture` rechnet und wo es im Bild liegt
#[derive(Clone, Debug)]
pub struct Photo {
    pub tool: crate::toolmesh::Tool,
    pub cut: Vec<P>,
    pub rest: Vec<P>,
    /// "side" = von vorn, "end" = von unten
    pub view: &'static str,
    /// Ausschnitt in mm: x0, x1, y0, y1
    pub frame: [f64; 4],
    /// Lage im Bild: x, y, Breite, Höhe (Bildpunkte)
    pub at: [f64; 4],
}

/// Nur die Angaben, die das Bild braucht (`toolJob` in toolRust.ts: Zahlen, die keine sind, werden 0)
fn photo_tool(v: &Value) -> crate::toolmesh::Tool {
    let num = |k: &str| v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(0.0);
    let txt = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    crate::toolmesh::Tool { kind: txt("type").unwrap_or_default(), diameter: num("diameter"), flutes: num("flutes"), helix: txt("helix"), coating: txt("coating") }
}

/// Größe, in der gerechnet wird (toolImageTag in toolRender.ts: feiner als auf dem Bildschirm, damit die Kanten glatt sind)
pub fn photo_px(w: f64, h: f64) -> (usize, usize) {
    let k = (900.0 / w.max(h)).min(3.0).max(1.0);
    ((js_round(w * k)).max(2.0) as usize, (js_round(h * k)).max(2.0) as usize)
}

/// Gerechnetes Bild als Bild für egui; gemerkt (gleiche Maße + gleiche Größe = gleiches Bild). None = kein Bild
pub fn photo_texture(ctx: &egui::Context, ph: &Photo, ring: Option<Color32>) -> Option<egui::TextureHandle> {
    let (w, h) = photo_px(ph.at[2], ph.at[3]);
    let ring = ring.map(|c| [f64::from(c.r()) / 255.0, f64::from(c.g()) / 255.0, f64::from(c.b()) / 255.0]);
    let key = format!("{}|{w}|{h}|{:?}|{:?}|{:?}|{:?}|{ring:?}", ph.view, ph.frame, ph.tool, ph.cut, ph.rest);
    let id = egui::Id::unique("toolpic-photos");
    if let Some(hit) = ctx.data_mut(|d| d.get_temp_mut_or_default::<std::collections::HashMap<String, Option<egui::TextureHandle>>>(id).get(&key).cloned()) {
        return hit;
    }
    let job = crate::toolmesh::PictureJob { tool: ph.tool.clone(), cut: ph.cut.clone(), rest: ph.rest.clone(), ring, view: ph.view.into(), frame: ph.frame, w: w as u32, h: h as u32 };
    let tex = crate::toolmesh::picture(&job).ok().filter(|px| px.len() == w * h * 4).map(|px| ctx.load_texture("toolpic", egui::ColorImage::from_rgba_unmultiplied([w, h], &px), egui::TextureOptions::LINEAR));
    ctx.data_mut(|d| {
        let m = d.get_temp_mut_or_default::<std::collections::HashMap<String, Option<egui::TextureHandle>>>(id);
        if m.len() > 300 {
            m.clear();
        }
        m.insert(key, tex.clone());
    });
    tex
}

/// Foto zeichnen; false = kein Bild (dann zeichnet der Aufrufer Linien)
fn paint_photo(p: &egui::Painter, o: Pos2, ph: Option<&Photo>, ring: Option<Color32>) -> bool {
    let Some(ph) = ph else { return false };
    let Some(tex) = photo_texture(p.ctx(), ph, ring) else { return false };
    let r = egui::Rect::from_min_size(to(o, [ph.at[0], ph.at[1]]), egui::vec2(ph.at[2] as f32, ph.at[3] as f32));
    p.image(tex.id(), r, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    true
}

/// rechte Hälfte → ganzer Umriss (mirror in toolsvg.rs)
pub fn mirror(half: &[P]) -> Vec<P> {
    let tip = half[0][0] == 0.0;
    let right = &half[usize::from(tip)..];
    let mut out: Vec<P> = if tip { vec![half[0]] } else { vec![] };
    out.extend_from_slice(right);
    out.extend(right.iter().rev().map(|p| [-p[0], p[1]]));
    out
}

/// Ausrichtung eines Maß-Texts (text-anchor)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// Ein Stück der Bemaßung in der Reihenfolge der App: Hilfslinie (gestrichelt), Maßpfeil, Text (Grundlinie bei `at`)
#[derive(Clone, Debug, PartialEq)]
pub enum Dim {
    Ext(P, P),
    Arrow(P, P),
    Text { at: P, anchor: Anchor, text: String, angle: bool },
}

/// Seitenansicht in Bildpunkten (0…w × 0…h, y nach unten)
#[derive(Clone, Debug)]
pub struct SideGeo {
    /// rechte Hälften (Schaft bzw. Schneiden), je Punkt (links, rechts) – zum Füllen in Streifen
    pub body_half: Vec<(P, P)>,
    pub cut_half: Vec<(P, P)>,
    /// ganze Umrisse wie die Pfade im SVG
    pub body: Vec<P>,
    pub cut: Vec<P>,
    /// Spiral-/Schneiden-Linien (vor dem Beschneiden auf die Schneiden)
    pub stripes: Vec<[P; 2]>,
    pub stripe_w: f64,
    pub dims: Vec<Dim>,
    /// Bild wie ein Foto (genau der Bereich −max_r…max_r × 0…Gesamtlänge)
    pub photo: Option<Photo>,
}

/// Schleppmesser von der Seite: Schaft und Halter, unten die schräge Klinge – die Spitze sitzt neben der Drehachse
fn knife_side(v: &Value, w: f64, h: f64, with_dims: bool) -> SideGeo {
    let num = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite() && *x >= 0.0).unwrap_or(d);
    let off = num("knifeOff", 1.0);
    let r = mx(0.5, num("shankDia", 6.0) / 2.0);
    let long = mx(1.0, num("fluteLen", 5.0));
    let total = mx(num("length", 45.0), long * 2.0);
    // die Klinge in der Zeichnung nie schmaler als zu erkennen
    let show = mx(off, long * 0.25);
    let holder = mx(r * 1.5, show * 1.6);
    let max_r = mx(holder, r);
    let (pad_x, pad_top, pad_bot) = if with_dims { (64.0, 14.0, 34.0) } else { (4.0, 3.0, 3.0) };
    let s = mn((w - 2.0 * pad_x) / (2.0 * max_r), (h - pad_top - pad_bot) / total);
    let by = h - pad_bot - mx(0.0, (h - pad_top - pad_bot - total * s) / 2.0);
    let at = |x: f64, y: f64| -> P { [w / 2.0 + x * s, by - y * s] };
    let pair = |l: f64, r: f64, y: f64| (at(l, y), at(r, y));
    let head = long + (total - long) * 0.4;
    let body_half = vec![pair(-show, show, long), pair(-holder, holder, long + holder * 0.5), pair(-holder, holder, head), pair(-r, r, head), pair(-r, r, total)];
    let cut_half = vec![pair(-show, -show, 0.0), pair(-show, show, long)];
    let around = |half: &[(P, P)]| half.iter().map(|x| x.1).chain(half.iter().rev().map(|x| x.0)).collect::<Vec<P>>();
    let mut dims = vec![];
    if with_dims {
        let fmt = |v: f64| crate::jsmath::js_num(js_round(v * 1000.0) / 1000.0);
        let y = by + 18.0;
        dims.push(Dim::Ext(at(-show, 0.0), [at(-show, 0.0)[0], y + 4.0]));
        dims.push(Dim::Ext([w / 2.0, by - long * s], [w / 2.0, y + 4.0]));
        dims.push(Dim::Arrow([at(-show, 0.0)[0], y], [w / 2.0, y]));
        dims.push(Dim::Text { at: [w / 2.0, y + 13.0], anchor: Anchor::Middle, text: format!("{} mm", fmt(off)), angle: false });
    }
    SideGeo { body: around(&body_half), cut: around(&cut_half), body_half, cut_half, stripes: vec![], stripe_w: 0.9, dims, photo: None }
}

/// Seitenansicht wie `side` in toolsvg.rs. Spitze unten, Schaft oben; `shank` = Wort für „Schaft“
pub fn side(v: &Value, w: f64, h: f64, with_dims: bool, shank: &str) -> SideGeo {
    if crate::libdata::is_knife(v) {
        return knife_side(v, w, h, with_dims);
    }
    let t = Tool::new(v);
    let (g, top, total) = (&t.g, t.top, t.total);
    let max_r = mx(g.diameter, g.shank_dia) / 2.0;
    let (pad_x, pad_top, pad_bot) = if with_dims { (64.0, 14.0, 34.0) } else { (4.0, 3.0, 3.0) };
    let s = mn((w - 2.0 * pad_x) / (2.0 * max_r), (h - pad_top - pad_bot) / total);
    let cx = w / 2.0;
    let by = h - pad_bot - mx(0.0, (h - pad_top - pad_bot - total * s) / 2.0);
    let x = |v: f64| cx + v * s;
    let y = |v: f64| by - v * s;
    let xy = |p: &P| [x(p[0]), y(p[1])];
    let r = g.diameter / 2.0;
    let conical = t.conical();
    let taper = g.kind == "taper";
    let round = g.kind == "roundover";
    let tip = g.tip_dia / 2.0;
    let fmt = |v: f64| crate::jsmath::js_num(js_round(v * 1000.0) / 1000.0);

    // Bemaßung
    let mut dims = Vec::new();
    if with_dims {
        // Ø unten
        let yd = by + 18.0;
        let y_edge = y(if conical { t.cone } else { 0.0 });
        dims.push(Dim::Ext([x(-r), y_edge], [x(-r), yd + 4.0]));
        dims.push(Dim::Ext([x(r), y_edge], [x(r), yd + 4.0]));
        dims.push(Dim::Arrow([x(-r), yd], [x(r), yd]));
        dims.push(Dim::Text { at: [cx, yd + 13.0], anchor: Anchor::Middle, text: format!("Ø {}", fmt(g.diameter)), angle: false });
        // Schneidenlänge rechts
        let xl = x(max_r) + 14.0;
        dims.push(Dim::Ext([x(r) + 2.0, y(top)], [xl + 4.0, y(top)]));
        dims.push(Dim::Ext([x(if conical { tip } else { r }) + 2.0, y(0.0)], [xl + 4.0, y(0.0)]));
        dims.push(Dim::Arrow([xl, y(0.0)], [xl, y(top)]));
        dims.push(Dim::Text { at: [xl + 5.0, (y(0.0) + y(top)) / 2.0 + 4.0], anchor: Anchor::Start, text: fmt(top), angle: false });
        // Gesamtlänge links
        let xt = x(-max_r) - 16.0;
        dims.push(Dim::Ext([x(-g.shank_dia / 2.0) - 2.0, y(total)], [xt - 4.0, y(total)]));
        dims.push(Dim::Ext([x(if conical { -g.tip_dia / 2.0 } else { -r }) - 2.0, y(0.0)], [xt - 4.0, y(0.0)]));
        dims.push(Dim::Arrow([xt, y(0.0)], [xt, y(total)]));
        dims.push(Dim::Text { at: [xt - 5.0, (y(0.0) + y(total)) / 2.0 + 4.0], anchor: Anchor::End, text: fmt(total), angle: false });
        // Schaft-Ø oben
        if (g.shank_dia - g.diameter).abs() > 1e-6 {
            dims.push(Dim::Text { at: [x(g.shank_dia / 2.0) + 6.0, y(total) + 12.0], anchor: Anchor::Start, text: format!("{shank} Ø {}", fmt(g.shank_dia)), angle: false });
        }
        // Winkel
        if (conical && !round) || taper || g.kind == "drill" || g.kind == "spotdrill" {
            dims.push(Dim::Text { at: [cx, y(t.cone * 0.5) + 4.0], anchor: Anchor::Middle, text: format!("{}°", fmt(g.angle)), angle: true });
        }
        if g.kind == "threadmill" {
            let some = |v: f64| v != 0.0 && !v.is_nan();
            let lbl = if g.thread_single {
                format!("{}°{}", fmt(g.angle), if some(g.neck_dia) { format!(" · Ø{}", fmt(g.neck_dia)) } else { String::new() })
            } else {
                format!("P{} · {}°", fmt(if some(g.pitch) { g.pitch } else { 1.0 }), fmt(g.angle))
            };
            dims.push(Dim::Text { at: [x(r) + 6.0, y(top) - 8.0], anchor: Anchor::Start, text: lbl, angle: true });
        }
        if g.kind == "tslot" && g.neck_dia > 0.0 {
            // neben den Hals: die Zahl gehört zum dünnen Teil über dem Kopf
            dims.push(Dim::Text { at: [x(r) + 6.0, y(mx(top, g.flute_len)) + 4.0], anchor: Anchor::Start, text: format!("Ø{}", fmt(g.neck_dia)), angle: true });
        }
        if round && g.corner_r > 0.0 {
            // unter die Maßlinie der Schneidenlänge: neben dem Bogen ist kein Platz
            dims.push(Dim::Text { at: [xl + 5.0, y(0.0) + 13.0], anchor: Anchor::Start, text: format!("R{}", fmt(g.corner_r)), angle: false });
        }
        if g.kind == "bullnose" && g.corner_r > 0.0 {
            dims.push(Dim::Text { at: [x(r) + 4.0, y(0.0) - 2.0], anchor: Anchor::Start, text: format!("R{}", fmt(g.corner_r)), angle: true });
        }
    }

    // Spiral-/Schneiden-Linien im Schneidenbereich
    let mut stripes = Vec::new();
    let mut line = |x1: f64, y1: f64, x2: f64, y2: f64| stripes.push([[x(x1), y(y1)], [x(x2), y(y2)]]);
    let fl = t.flutes;
    if t.helix == "straight" || conical || taper {
        let mut i = 0.0;
        while i < fl {
            let xr = cos((i + 0.5) / fl * PI);
            if !(xr.abs() > 0.97) {
                // Abrundfräser: senkrecht über dem Bogen, eine schräge Linie läge neben der gewölbten Schneide
                let (x0, y0) = if round { (r, g.edge_height(r * xr.abs())) } else { (if conical || taper { tip } else { r }, 0.0) };
                line(x0 * xr, y0, r * xr, top);
            }
            i += 1.0;
        }
    } else {
        let k = 2.0 * r * tan(35.0 * PI / 180.0);
        let step = mx(top / 14.0, (2.0 * r * 1.1) / fl);
        let split = top * 0.35;
        let mut q = -k;
        while q < top + k {
            let up = t.helix == "up" || (t.helix == "compression" && q < split);
            let (y1, y2) = if up { (q, q + k) } else { (q + k, q) };
            line(-r, y1, r, y2);
            q += step;
        }
    }

    let photo = t.photo(v, "side", [-max_r, max_r, 0.0, total], [x(-max_r), y(total), 2.0 * max_r * s, total * s]);
    let mut cut = t.cut.clone();
    cut.push([cut[cut.len() - 1][0], top]);
    let halves = |pts: &[P]| pts.iter().map(|p| ([x(-p[0]), y(p[1])], [x(p[0]), y(p[1])])).collect::<Vec<_>>();
    SideGeo {
        body_half: halves(&t.all),
        cut_half: halves(&cut),
        body: mirror(&t.all).iter().map(xy).collect(),
        cut: mirror(&cut).iter().map(xy).collect(),
        stripes,
        stripe_w: if with_dims { 1.6 } else { 0.9 },
        dims,
        photo,
    }
}

/// Eine Schneide in der Ansicht von unten: Spanraum p1 → p2, Bogen (Radius r) nach p3, Kurve über q zurück; Schneide p1–p2
#[derive(Clone, Debug, PartialEq)]
pub struct EndFlute {
    pub p1: P,
    pub p2: P,
    pub p3: P,
    pub q: P,
    /// Winkel von p2 und p3 (für den Bogen)
    pub a0: f64,
    pub a1: f64,
}

/// Ansicht von unten (Kreis mit N Schneiden) wie `end` in toolsvg.rs, Bildpunkte 0…size
#[derive(Clone, Debug)]
pub struct EndGeo {
    pub c: f64,
    pub r: f64,
    pub flutes: Vec<EndFlute>,
    pub hub: f64,
    /// Blick von unten auf die Spitze, der größte Ø füllt den Kreis
    pub photo: Option<Photo>,
}

pub fn end(v: &Value, size: f64) -> EndGeo {
    let t = Tool::new(v);
    let (c, r) = (size / 2.0, size / 2.0 - 4.0);
    let fl = t.flutes;
    let mut flutes = Vec::new();
    let mut i = 0.0;
    while i < fl {
        let a0 = i / fl * PI * 2.0 - PI / 2.0;
        let span = mn(0.55, 0.42 * (PI * 2.0 / fl));
        let r0 = r * 0.22;
        flutes.push(EndFlute {
            p1: [c + r0 * cos(a0), c + r0 * sin(a0)],
            p2: [c + r * cos(a0), c + r * sin(a0)],
            p3: [c + r * cos(a0 - span), c + r * sin(a0 - span)],
            q: [c + r * 0.45 * cos(a0 - span * 0.6), c + r * 0.45 * sin(a0 - span * 0.6)],
            a0,
            a1: a0 - span,
        });
        i += 1.0;
    }
    let rm = mx(t.g.diameter, 0.1) / 2.0;
    // NaN (leeres Feld): dann die Linien-Zeichnung
    let photo = if rm.is_nan() { None } else { t.photo(v, "end", [-rm, rm, -rm, rm], [c - r, c - r, 2.0 * r, 2.0 * r]) };
    EndGeo { c, r, flutes, hub: r * 0.12, photo }
}

// ------------------------------------------------------------------ Rechnen fürs Zeichnen

/// Liegt p im Vieleck (gerade/ungerade, wie clip-path bei einfachen Umrissen)?
pub fn inside(p: P, poly: &[P]) -> bool {
    let mut on = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            on = !on;
        }
    }
    on
}

/// Strecke a–b auf das Vieleck beschneiden (clip-path der Spirallinien): die Stücke innen, in Richtung a → b
pub fn clip_segment(a: P, b: P, poly: &[P]) -> Vec<[P; 2]> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let mut ts = vec![0.0, 1.0];
    let n = poly.len();
    for i in 0..n {
        let (p, q) = (poly[i], poly[(i + 1) % n]);
        let e = [q[0] - p[0], q[1] - p[1]];
        let den = d[0] * e[1] - d[1] * e[0];
        if den.abs() < 1e-12 {
            continue;
        }
        let w = [p[0] - a[0], p[1] - a[1]];
        let t = (w[0] * e[1] - w[1] * e[0]) / den;
        let u = (w[0] * d[1] - w[1] * d[0]) / den;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            ts.push(t);
        }
    }
    ts.sort_by(f64::total_cmp);
    let at = |t: f64| [a[0] + d[0] * t, a[1] + d[1] * t];
    let mut out: Vec<[P; 2]> = Vec::new();
    for w in ts.windows(2) {
        if w[1] - w[0] < 1e-9 || !inside(at((w[0] + w[1]) / 2.0), poly) {
            continue;
        }
        // an das vorige Stück anschließen
        match out.last_mut() {
            Some(l) if l[1] == at(w[0]) => l[1] = at(w[1]),
            _ => out.push([at(w[0]), at(w[1])]),
        }
    }
    out
}

/// Punkte des Bogens von a0 nach a1 (Kreis um c mit Radius r) und der Kurve p3 → q → p1 (Spanraum einer Schneide)
pub fn flute_outline(f: &EndFlute, c: f64, r: f64, steps: usize) -> Vec<P> {
    let mut pts = vec![f.p1, f.p2];
    for k in 1..=steps {
        let a = f.a0 + (f.a1 - f.a0) * k as f64 / steps as f64;
        pts.push([c + r * cos(a), c + r * sin(a)]);
    }
    for k in 1..steps {
        let t = k as f64 / steps as f64;
        let u = 1.0 - t;
        pts.push([u * u * f.p3[0] + 2.0 * u * t * f.q[0] + t * t * f.p1[0], u * u * f.p3[1] + 2.0 * u * t * f.q[1] + t * t * f.p1[1]]);
    }
    pts
}

/// Farbe eines Verlaufs (Haltepunkte 0, 0.45, 1 wie linearGradient in toolsvg.rs) an der Stelle u (0…1)
pub fn gradient(c: [Color32; 3], u: f64) -> Color32 {
    let u = u.clamp(0.0, 1.0);
    let (a, b, t) = if u <= 0.45 { (c[0], c[1], u / 0.45) } else { (c[1], c[2], (u - 0.45) / 0.55) };
    let mix = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

// ------------------------------------------------------------------ Zeichnen

const STEEL: [Color32; 3] = [Color32::from_rgb(0x6b, 0x73, 0x7d), Color32::from_rgb(0xd6, 0xdc, 0xe3), Color32::from_rgb(0x5a, 0x61, 0x6a)];
const EDGE: Color32 = Color32::from_rgb(0x2b, 0x30, 0x36);
/// Farbe der Schneiden ohne eigene Werkzeug-Farbe (#ffb547 wie in der App)
pub const ACCENT: Color32 = Color32::from_rgb(0xff, 0xb5, 0x47);

fn to(o: Pos2, p: P) -> Pos2 {
    pos2(o.x + p[0] as f32, o.y + p[1] as f32)
}

/// Umriss aus Streifen füllen (je zwei Nachbarpunkte der Hälften ein Trapez), Farbe quer als Verlauf über die ganze Breite
fn fill_strips(p: &egui::Painter, o: Pos2, half: &[(P, P)], colors: [Color32; 3]) {
    let x0 = half.iter().map(|h| h.0[0]).fold(f64::INFINITY, f64::min);
    let x1 = half.iter().map(|h| h.1[0]).fold(f64::NEG_INFINITY, f64::max);
    let wd = (x1 - x0).max(1e-9);
    const COLS: usize = 12;
    let mut mesh = epaint::Mesh::default();
    for s in half.windows(2) {
        let base = mesh.vertices.len() as u32;
        for row in [s[0], s[1]] {
            for c in 0..=COLS {
                let f = c as f64 / COLS as f64;
                let pt = [row.0[0] + (row.1[0] - row.0[0]) * f, row.0[1]];
                mesh.colored_vertex(to(o, pt), gradient(colors, (pt[0] - x0) / wd));
            }
        }
        let n = (COLS + 1) as u32;
        for c in 0..COLS as u32 {
            mesh.add_triangle(base + c, base + c + 1, base + n + c);
            mesh.add_triangle(base + c + 1, base + n + c + 1, base + n + c);
        }
    }
    p.add(Shape::mesh(mesh));
}

fn outline(p: &egui::Painter, o: Pos2, pts: &[P], stroke: Stroke) {
    p.add(Shape::closed_line(pts.iter().map(|q| to(o, *q)).collect(), stroke));
}

/// Pfeilspitze am Ende b der Linie a–b (Marke der App: 5 px, Spitze 2 px über das Ende)
fn arrow_head(p: &egui::Painter, o: Pos2, a: P, b: P, col: Color32) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = (dx * dx + dy * dy).sqrt();
    if l < 1e-9 {
        return;
    }
    let (ux, uy) = (dx / l, dy / l);
    let at = |fwd: f64, side: f64| to(o, [b[0] + ux * fwd - uy * side, b[1] + uy * fwd + ux * side]);
    p.add(Shape::convex_polygon(vec![at(2.0, 0.0), at(-2.5, 2.0), at(-2.5, -2.0)], col, Stroke::NONE));
}

/// Seitenansicht zeichnen; o = linke obere Ecke des Bilds (w × h). ring = Farbring am Schaft (Farbe des Werkzeugs)
pub fn paint_side(p: &egui::Painter, o: Pos2, g: &SideGeo, ring: Option<Color32>, text: Color32, muted: Color32) {
    if !paint_photo(p, o, g.photo.as_ref(), ring) {
        paint_lines(p, o, g, ring.unwrap_or(ACCENT));
    }
    paint_dims(p, o, g, text, muted);
}

/// Linien-Zeichnung (ohne Foto)
fn paint_lines(p: &egui::Painter, o: Pos2, g: &SideGeo, accent: Color32) {
    fill_strips(p, o, &g.body_half, STEEL);
    outline(p, o, &g.body, Stroke::new(0.8, EDGE));
    let gold = [Color32::from_rgb(0x7d, 0x6a, 0x45), accent, Color32::from_rgb(0x6e, 0x5a, 0x33)];
    fill_strips(p, o, &g.cut_half, gold);
    outline(p, o, &g.cut, Stroke::new(0.8, EDGE));
    let st = Stroke::new(g.stripe_w as f32, Color32::from_rgba_unmultiplied(30, 25, 15, 178));
    for s in &g.stripes {
        for piece in clip_segment(s[0], s[1], &g.cut) {
            p.line_segment([to(o, piece[0]), to(o, piece[1])], st);
        }
    }
}

/// Bemaßung (.tg-dims): Hilfslinien gestrichelt, Pfeile, Texte
fn paint_dims(p: &egui::Painter, o: Pos2, g: &SideGeo, text: Color32, muted: Color32) {
    let ext = Stroke::new(1.0, muted.gamma_multiply(0.6));
    for d in &g.dims {
        match d {
            Dim::Ext(a, b) => {
                p.extend(Shape::dashed_line(&[to(o, *a), to(o, *b)], ext, 2.0, 2.0));
            }
            Dim::Arrow(a, b) => {
                p.line_segment([to(o, *a), to(o, *b)], Stroke::new(1.0, muted));
                arrow_head(p, o, *a, *b, muted);
                arrow_head(p, o, *b, *a, muted);
            }
            Dim::Text { at, anchor, text: s, angle } => {
                let align = match anchor {
                    Anchor::Start => egui::Align2::LEFT_BOTTOM,
                    Anchor::Middle => egui::Align2::CENTER_BOTTOM,
                    Anchor::End => egui::Align2::RIGHT_BOTTOM,
                };
                // Grundlinie wie im SVG: Unterkante etwas darunter (Unterlängen)
                let font = if *angle { crate::theme::font(11.0, crate::theme::W::Bold) } else { egui::FontId::monospace(11.0) };
                let col = if *angle { Color32::from_rgb(0x11, 0x11, 0x11) } else { text };
                p.text(to(o, [at[0], at[1] + 3.0]), align, s, font, col);
            }
        }
    }
}

/// Ansicht von unten zeichnen; o = linke obere Ecke (size × size)
pub fn paint_end(p: &egui::Painter, o: Pos2, g: &EndGeo, accent: Color32) {
    if paint_photo(p, o, g.photo.as_ref(), None) {
        return;
    }
    let c = to(o, [g.c, g.c]);
    p.circle(c, g.r as f32, Color32::from_rgb(0x9a, 0xa3, 0xad), Stroke::new(1.0, EDGE));
    for f in &g.flutes {
        let pts = flute_outline(f, g.c, g.r, 10);
        let mut mesh = epaint::Mesh::default();
        let dark = Color32::from_rgb(0x1d, 0x21, 0x26);
        for q in &pts {
            mesh.colored_vertex(to(o, *q), dark);
        }
        for i in 1..pts.len() as u32 - 1 {
            mesh.add_triangle(0, i, i + 1);
        }
        p.add(Shape::mesh(mesh));
        p.line_segment([to(o, f.p1), to(o, f.p2)], Stroke::new(2.2, accent));
        p.circle_filled(to(o, f.p1), 1.1, accent);
        p.circle_filled(to(o, f.p2), 1.1, accent);
    }
    p.circle_filled(c, g.hub as f32, Color32::from_rgb(0x5a, 0x61, 0x6a));
}

// ------------------------------------------------------------------ Belastung (load_html in toolh.rs)

/// Zahl wie `(Math.round(v * 10 ** d) / 10 ** d).toLocaleString(undefined, { maximumFractionDigits: d })`; die App nimmt die
/// Schreibweise des Systems, das Probestück die der gewählten Sprache (Komma außer Englisch, Tausender-Trennung)
pub fn loc(v: f64, d: i32, lang: &str) -> String {
    let k = 10f64.powi(d);
    let x = js_round(v * k) / k;
    if !x.is_finite() {
        return crate::jsmath::js_num(x);
    }
    let s = format!("{:.*}", d as usize, x.abs());
    let (int, frac) = s.split_once('.').map_or((s.as_str(), ""), |(a, b)| (a, b));
    let frac = frac.trim_end_matches('0');
    let (dec, group) = match lang {
        "en" | "zh" => (".", ","),
        "fr" | "pl" | "cs" => (",", "\u{a0}"),
        _ => (",", "."),
    };
    let mut g = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            g.push_str(group);
        }
        g.push(ch);
    }
    let sign = if x < 0.0 && (int != "0" || !frac.is_empty()) { "-" } else { "" };
    if frac.is_empty() {
        format!("{sign}{g}")
    } else {
        format!("{sign}{g}{dec}{frac}")
    }
}
fn loc_w(v: f64, lang: &str) -> String {
    loc(v, if v < 10.0 { 1 } else { 0 }, lang)
}

/// Belastung bei voller Nutbreite (calcops.rs `cutLoad`); None = nichts zeigen (keine Fräse mit Kugel/Flach/Eckenradius
/// oder fehlende Schnittwerte)
pub fn cut_load(tool: &Value, material: &str, rec: &Value, spindle_w: f64, max_rpm: f64) -> Value {
    let job = json!({ "op": "cutLoad", "tool": { "type": tool["type"], "diameter": tool["diameter"], "flutes": tool["flutes"], "fluteLen": tool["fluteLen"],
        "rpm": tool["rpm"], "feedrate": tool["feedrate"], "stepZ": tool["stepZ"] }, "material": material, "rec": { "fz": rec["fz"], "stepZ": rec["stepZ"], "fzHi": rec["fzHi"].as_f64().unwrap_or(0.0) },
        "spindleW": spindle_w, "maxRpm": max_rpm });
    match serde_json::from_value::<crate::calcops::Job>(job) {
        Ok(j) => crate::calcops::run(&j),
        Err(_) => Value::Null,
    }
}

/// Eine Zeile der Belastungs-Anzeige: Text und Art (0 normal, 1 schwach, 2 Warnung)
pub fn load_lines(r: &Value, mat_name: &str, tx: &crate::texts::Texts) -> Vec<(String, u8)> {
    if !r.is_object() {
        return vec![];
    }
    let n = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
    let lang = tx.lang.as_str();
    let mut out = vec![(tx.tv("load.line", &[("mat", mat_name.to_string()), ("fz", loc(n(&r["fz"]), 4, lang)), ("q", loc(n(&r["q"]), 2, lang))]), 0)];
    match r["watt"].as_array() {
        Some(w) if w.len() == 2 => {
            let mut s = tx.tv("load.power", &[("a", loc_w(n(&w[0]), lang)), ("b", loc_w(n(&w[1]), lang))]);
            let avail = n(&r["avail"]);
            if avail != 0.0 && !avail.is_nan() {
                s.push(' ');
                s.push_str(&tx.tv("load.avail", &[("w", loc_w(avail, lang))]));
            }
            out.push((s, 0));
        }
        _ => out.push((tx.t("load.noPower"), 1)),
    }
    for x in r["warn"].as_array().into_iter().flatten() {
        out.push((format!("⚠ {}", tx.t(&format!("load.warn.{}", x.as_str().unwrap_or("")))), 2));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jsmath::js_num;

    fn n(v: f64) -> String {
        js_num(js_round(v * 100.0) / 100.0)
    }
    fn path(pts: &[P]) -> String {
        format!("M{}Z", pts.iter().map(|p| format!("{},{}", n(p[0]), n(p[1]))).collect::<Vec<_>>().join("L"))
    }
    /// Bemaßung zurück in die Schreibweise der App (toolsvg.rs), damit der Vergleich Zeichen für Zeichen geht
    fn dims_svg(d: &[Dim], id: &str) -> String {
        let mut s = String::new();
        for x in d {
            s += &match x {
                Dim::Ext(a, b) => format!("<line class=\"tg-ext\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" />", n(a[0]), n(a[1]), n(b[0]), n(b[1])),
                Dim::Arrow(a, b) => format!(
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" marker-start=\"url(#{id}a)\" marker-end=\"url(#{id}a)\" />",
                    n(a[0]),
                    n(a[1]),
                    n(b[0]),
                    n(b[1])
                ),
                Dim::Text { at, anchor, text, angle } => {
                    let a = match anchor {
                        Anchor::Start => "",
                        Anchor::Middle => " text-anchor=\"middle\"",
                        Anchor::End => " text-anchor=\"end\"",
                    };
                    let c = if *angle { " class=\"tg-angle\"" } else { "" };
                    format!("<text x=\"{}\" y=\"{}\"{a}{c}>{text}</text>", n(at[0]), n(at[1]))
                }
            };
        }
        format!("<g class=\"tg-dims\">{s}</g>")
    }

    /// Werkzeuge zum Vergleich: jede Art mit ihren typischen Maßen, jede Spirale, Einzahn-Gewindefräser, Eckenradius,
    /// Schaft dicker/dünner, leeres Feld
    fn cases() -> Vec<Value> {
        let defs = crate::libdata::Libs::type_defaults();
        let mut out = vec![];
        // das Schleppmesser hat nur hier ein eigenes Bild (knife_side)
        for ty in crate::libdata::TOOL_TYPES.into_iter().filter(|t| *t != "dragknife") {
            let mut t = defs[ty].clone();
            t["type"] = json!(ty);
            out.push(t.clone());
            for h in ["up", "down", "compression", "straight"] {
                let mut x = t.clone();
                x["helix"] = json!(h);
                x["flutes"] = json!(3);
                out.push(x);
            }
            let mut x = t.clone();
            x["shankDia"] = json!(num(&t, "diameter") * 0.5);
            x["flutes"] = json!(7.4);
            out.push(x);
        }
        out.push(json!({ "type": "threadmill", "diameter": 6, "shankDia": 6, "fluteLen": 12, "length": 50, "flutes": 1, "helix": "straight", "angle": 60, "tipDia": 0, "cornerR": 0, "threadSingle": true, "neckDia": 4 }));
        out.push(json!({ "type": "tslot", "diameter": 9.5, "shankDia": 6, "fluteLen": 11, "length": 45, "flutes": 2, "helix": "straight", "angle": 0, "tipDia": 0, "cornerR": 0, "neckDia": 4.8, "headH": 4.5 }));
        out.push(json!({ "type": "threadmill", "diameter": 6, "shankDia": 6, "fluteLen": 12, "length": 50, "flutes": 3, "helix": "up", "angle": 60, "tipDia": 0, "cornerR": 0, "pitch": 1.5 }));
        out.push(json!({ "type": "bullnose", "diameter": 10, "shankDia": 10, "fluteLen": 22, "length": 72, "flutes": 4, "helix": "up", "angle": 0, "tipDia": 0, "cornerR": 1.5 }));
        out.push(json!({ "type": "endmill", "diameter": 6, "shankDia": 8, "fluteLen": 20, "length": 50, "flutes": 2, "helix": "up", "angle": 90, "tipDia": 0, "cornerR": 0 }));
        out.push(json!({ "type": "endmill", "diameter": null, "shankDia": 8, "fluteLen": 20, "length": 50, "flutes": 2, "helix": "up" }));
        out.push(json!({ "type": "vbit", "diameter": 12.7, "shankDia": 6.35, "fluteLen": 10, "length": 45, "flutes": 2, "angle": 30, "tipDia": 0.1 }));
        out
    }
    fn num(v: &Value, k: &str) -> f64 {
        v[k].as_f64().unwrap_or(0.0)
    }

    #[test]
    fn drag_knife_has_its_own_picture() {
        let mut t = crate::libdata::Libs::type_defaults()["dragknife"].clone();
        t["type"] = json!("dragknife");
        for v in [json!(2), json!(0), json!(30), Value::Null] {
            t["knifeOff"] = v;
            for (w, h, dims) in [(250.0, 300.0, true), (30.0, 46.0, false), (10.0, 20.0, false)] {
                let g = side(&t, w, h, dims, "");
                assert!(g.photo.is_none() && g.dims.is_empty() != dims);
                assert!(g.body.iter().chain(&g.cut).all(|p| p[0] >= 0.0 && p[0] <= w && p[1] >= 0.0 && p[1] <= h), "{t} {:?}", g.body);
                // the tip sits beside the axis
                assert!(g.cut_half[0].0[0] < w / 2.0);
            }
        }
    }

    #[test]
    fn side_view_matches_the_app_svg_number_for_number() {
        let mut count = 0;
        for t in cases() {
            for (w, h, dims) in [(250.0, 300.0, true), (210.0, 250.0, true), (30.0, 46.0, false)] {
                let app = crate::toolsvg::run(&json!({ "view": "side", "g": t, "w": w, "h": h, "dims": dims, "id": "tg1", "shank": "Shank" }));
                let drawn = app["drawn"].as_str().unwrap();
                let me = side(&t, w, h, dims, "Shank");
                assert!(drawn.contains(&format!("<path d=\"{}\" fill=\"url(#tg1s)\"", path(&me.body))), "body {t}\n{drawn}");
                assert!(drawn.contains(&format!("<path d=\"{}\" fill=\"url(#tg1c)\"", path(&me.cut))), "cut {t}");
                let lines: String = me.stripes.iter().map(|s| format!("<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" />", n(s[0][0]), n(s[0][1]), n(s[1][0]), n(s[1][1]))).collect();
                assert!(drawn.contains(&format!("stroke-width=\"{}\">{lines}</g>", if dims { "1.6" } else { "0.9" })), "stripes {t}");
                assert_eq!(me.stripe_w, if dims { 1.6 } else { 0.9 });
                if dims {
                    assert!(drawn.contains(&dims_svg(&me.dims, "tg1")), "dims {t}\n{}\n{drawn}", dims_svg(&me.dims, "tg1"));
                } else {
                    assert!(me.dims.is_empty());
                }
                // die Hälften fürs Füllen ergeben gespiegelt denselben Umriss
                let right: Vec<P> = me.body_half.iter().map(|h| h.1).collect();
                if me.body.iter().flatten().all(|v| v.is_finite()) {
                    assert_eq!(me.body.first(), right.first());
                    assert!(me.body_half.iter().all(|(l, r)| ((l[0] + r[0]) / 2.0 - w / 2.0).abs() < 1e-9 && l[1] == r[1]));
                }
                count += 1;
            }
        }
        assert!(count >= 150, "{count}");
    }

    #[test]
    fn end_view_matches_the_app_svg_number_for_number() {
        for t in cases() {
            for size in [84.0, 70.0] {
                let app = crate::toolsvg::run(&json!({ "view": "end", "g": t, "size": size }));
                let drawn = app["drawn"].as_str().unwrap();
                let me = end(&t, size);
                let m = |p: &P| format!("{},{}", n(p[0]), n(p[1]));
                let mut parts = String::new();
                for f in &me.flutes {
                    parts += &format!("<path d=\"M{} L{} A{},{} 0 0 0 {} Q{} {}Z\" fill=\"#1d2126\"/>", m(&f.p1), m(&f.p2), n(me.r), n(me.r), m(&f.p3), m(&f.q), m(&f.p1));
                    parts += &format!(
                        "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#ffb547\" stroke-width=\"2.2\" stroke-linecap=\"round\"/>",
                        n(f.p1[0]),
                        n(f.p1[1]),
                        n(f.p2[0]),
                        n(f.p2[1])
                    );
                }
                let cs = js_num(me.c);
                let want = format!(
                    "<circle cx=\"{cs}\" cy=\"{cs}\" r=\"{}\" fill=\"#9aa3ad\" stroke=\"#2b3036\" stroke-width=\"1\"/>\n    {parts}\n    <circle cx=\"{cs}\" cy=\"{cs}\" r=\"{}\" fill=\"#5a616a\"/>",
                    js_num(me.r),
                    n(me.hub)
                );
                assert!(drawn.contains(&want), "{t}\n{want}\n{drawn}");
                // Bogen beginnt und endet an p2 / p3
                let o = flute_outline(&me.flutes[0], me.c, me.r, 10);
                assert_eq!((o[0], o[1]), (me.flutes[0].p1, me.flutes[0].p2));
                assert!((o[11][0] - me.flutes[0].p3[0]).abs() < 1e-9 && (o[11][1] - me.flutes[0].p3[1]).abs() < 1e-9);
            }
        }
    }

    /// Lage-Text des Fotos wie attrs in toolsvg.rs
    fn attrs(ph: &Photo) -> String {
        let a = ph.at;
        if ph.view == "end" {
            format!("x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"", n(a[0]), n(a[1]), n(a[2]), n(a[3]))
        } else {
            format!("x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\"", n(a[0]), n(a[1]), n(a[2]), n(a[3]))
        }
    }

    #[test]
    fn photo_job_matches_the_app_number_for_number() {
        let mut count = 0;
        for t in cases() {
            for (w, h, dims) in [(250.0, 300.0, true), (30.0, 46.0, false), (22.0, 44.0, false), (10.0, 20.0, false)] {
                let app = crate::toolsvg::run(&json!({ "view": "side", "g": t, "w": w, "h": h, "dims": dims, "id": "tg1", "shank": "Shank" }));
                let me = side(&t, w, h, dims, "Shank").photo;
                check(&app["pic"], me.as_ref(), &t);
                count += 1;
            }
            for size in [84.0, 70.0] {
                let app = crate::toolsvg::run(&json!({ "view": "end", "g": t, "size": size }));
                check(&app["pic"], end(&t, size).photo.as_ref(), &t);
            }
        }
        assert!(count >= 200, "{count}");
        fn check(pic: &Value, me: Option<&Photo>, t: &Value) {
            let Some(me) = me else {
                assert!(pic.is_null(), "{t} {pic}");
                return;
            };
            assert_eq!(pic["view"], json!(me.view), "{t}");
            assert_eq!(pic["cut"], json!(me.cut), "{t}");
            assert_eq!(pic["rest"], json!(me.rest), "{t}");
            assert_eq!(pic["frame"], json!(me.frame), "{t}");
            assert_eq!(pic["w"], json!(me.at[2]), "{t}");
            assert_eq!(pic["h"], json!(me.at[3]), "{t}");
            assert_eq!(pic["attrs"], json!(attrs(me)), "{t}");
            // Werkzeug wie toolJob in toolRust.ts
            let num = |k: &str| t[k].as_f64().filter(|v| v.is_finite()).unwrap_or(0.0);
            assert_eq!((me.tool.kind.as_str(), me.tool.diameter, me.tool.flutes), (t["type"].as_str().unwrap(), num("diameter"), num("flutes")));
            assert_eq!(me.tool.helix.as_deref(), t["helix"].as_str());
        }
    }

    #[test]
    fn photo_size_like_tool_render() {
        // höchstens dreimal feiner, große Bilder nicht über 900 Bildpunkte
        assert_eq!(photo_px(30.0, 46.0), (90, 138));
        assert_eq!(photo_px(250.0, 300.0), (750, 900));
        assert_eq!(photo_px(600.0, 1200.0), (600, 1200));
        assert_eq!(photo_px(0.4, 0.4), (2, 2));
    }

    #[test]
    fn photo_is_shaded_metal_and_shows_the_coating_and_ring() {
        let ctx = egui::Context::default();
        let t = json!({ "type": "endmill", "diameter": 6, "shankDia": 6, "fluteLen": 20, "length": 50, "flutes": 2, "helix": "up", "angle": 0, "tipDia": 0, "cornerR": 0 });
        let ph = side(&t, 22.0, 44.0, false, "").photo.unwrap();
        let (w, h) = photo_px(ph.at[2], ph.at[3]);
        let job = |ph: &Photo, ring: Option<[f64; 3]>| crate::toolmesh::PictureJob { tool: ph.tool.clone(), cut: ph.cut.clone(), rest: ph.rest.clone(), ring, view: ph.view.into(), frame: ph.frame, w: w as u32, h: h as u32 };
        let plain = crate::toolmesh::picture(&job(&ph, None)).unwrap();
        // schattiert: viele verschiedene Helligkeiten, fast alles bedeckt (der Umriss füllt den Ausschnitt)
        let grey: std::collections::BTreeSet<u8> = plain.chunks_exact(4).filter(|p| p[3] == 255).map(|p| p[1]).collect();
        assert!(grey.len() > 40, "{}", grey.len());
        assert!(plain.chunks_exact(4).filter(|p| p[3] == 255).count() > w * h * 8 / 10);
        // Farbring am Schaft und goldene Beschichtung ändern das Bild
        assert_ne!(plain, crate::toolmesh::picture(&job(&ph, Some([1.0, 0.0, 0.0]))).unwrap());
        let mut tin = t.clone();
        tin["coating"] = json!("tin");
        let ph2 = side(&tin, 22.0, 44.0, false, "").photo.unwrap();
        assert_ne!(plain, crate::toolmesh::picture(&job(&ph2, None)).unwrap());
        // als Bild für egui, gemerkt
        let _ = ctx.run_ui(egui::RawInput::default(), |_| {
            let a = photo_texture(&ctx, &ph, None).unwrap();
            let b = photo_texture(&ctx, &ph, None).unwrap();
            assert_eq!(a.id(), b.id());
            assert_eq!(a.resolution(), [w, h]);
            assert_ne!(photo_texture(&ctx, &ph, Some(Color32::RED)).unwrap().id(), a.id());
        });
    }

    #[test]
    fn segments_are_clipped_to_the_outline() {
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert_eq!(clip_segment([-5.0, 5.0], [15.0, 5.0], &sq), vec![[[0.0, 5.0], [10.0, 5.0]]]);
        assert_eq!(clip_segment([2.0, 2.0], [8.0, 8.0], &sq), vec![[[2.0, 2.0], [8.0, 8.0]]]);
        assert!(clip_segment([-5.0, -5.0], [-1.0, 20.0], &sq).is_empty());
        // U-Form: zwei Stücke
        let u = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [7.0, 10.0], [7.0, 3.0], [3.0, 3.0], [3.0, 10.0], [0.0, 10.0]];
        assert_eq!(clip_segment([-1.0, 5.0], [11.0, 5.0], &u), vec![[[0.0, 5.0], [3.0, 5.0]], [[7.0, 5.0], [10.0, 5.0]]]);
        assert!(inside([5.0, 1.0], &u) && !inside([5.0, 5.0], &u));
    }

    #[test]
    fn gradient_stops_like_the_svg() {
        assert_eq!(gradient(STEEL, 0.0), STEEL[0]);
        assert_eq!(gradient(STEEL, 0.45), STEEL[1]);
        assert_eq!(gradient(STEEL, 1.0), STEEL[2]);
        assert_eq!(gradient(STEEL, 2.0), STEEL[2]);
        let mid = gradient([Color32::BLACK, Color32::from_rgb(90, 90, 90), Color32::WHITE], 0.225);
        assert_eq!(mid, Color32::from_rgb(45, 45, 45));
    }

    #[test]
    fn load_numbers_and_lines() {
        assert_eq!(loc(0.0123456, 4, "en"), "0.0123");
        assert_eq!(loc(0.0123456, 4, "de"), "0,0123");
        assert_eq!(loc(1234.5, 0, "en"), "1,235");
        assert_eq!(loc(1234.5, 0, "de"), "1.235");
        assert_eq!(loc(12.5, 2, "fr"), "12,5");
        assert_eq!(loc(3.0, 2, "de"), "3");
        assert_eq!(loc_w(9.94, "en"), "9.9");
        assert_eq!(loc_w(10.4, "en"), "10");
        let tx = crate::texts::Texts::new("en");
        let tool = json!({ "type": "endmill", "diameter": 6, "flutes": 2, "fluteLen": 3, "rpm": 18000, "feedrate": 1200, "stepZ": 4 });
        let r = cut_load(&tool, "alu", &json!({ "fz": 0.1, "stepZ": 1 }), 500.0, 24000.0);
        // Rechnung der App (calcops::cut_load): fz = 1200 / (18000 · 2), q = 4 · 6 · 1200 / 1000
        assert!((r["fz"].as_f64().unwrap() - 1200.0 / 36000.0).abs() < 1e-15);
        assert_eq!(r["q"], json!(28.8));
        assert_eq!(r["warn"], json!(["rub", "deep", "flute", "power"]));
        let lines = load_lines(&r, "Aluminium", &tx);
        assert_eq!(lines[0].0, "Aluminium: 0.0333 mm per tooth, chip volume 28.8 cm³/min");
        assert!(lines[1].0.starts_with("Power at the cutter roughly ") && lines[1].0.ends_with("(spindle at this speed about 375 W)"), "{}", lines[1].0);
        assert_eq!(lines.iter().filter(|l| l.1 == 2).count(), 4);
        // Holz: keine Leistung; V-Bit: gar keine Anzeige
        let wood = load_lines(&cut_load(&tool, "softwood", &json!({}), 0.0, 0.0), "Softwood", &tx);
        assert_eq!(wood[1], (tx.t("load.noPower"), 1));
        let mut v = tool.clone();
        v["type"] = json!("vbit");
        assert!(load_lines(&cut_load(&v, "alu", &json!({}), 0.0, 0.0), "x", &tx).is_empty());
    }

    #[test]
    fn every_tool_type_draws_without_a_screen() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            for t in cases() {
                let s = side(&t, 250.0, 300.0, true, "Shank");
                paint_side(ui.painter(), pos2(0.0, 0.0), &s, None, Color32::WHITE, Color32::GRAY);
                paint_side(ui.painter(), pos2(0.0, 0.0), &side(&t, 22.0, 44.0, false, ""), Some(Color32::RED), Color32::WHITE, Color32::GRAY);
                paint_end(ui.painter(), pos2(0.0, 0.0), &end(&t, 84.0), ACCENT);
            }
        });
    }
}
