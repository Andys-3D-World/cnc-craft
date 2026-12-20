//! VORSCHAU DER GENERATOREN wie die SVG-Bilder der App-Fenster (src-ui/*.rs, `preview_svg`): Schnitt-Teile als
//! gefüllte Fläche (Löcher frei, even-odd), Gravur-Flächen dunkel, Linien je Art in ihrer Farbe, Teile in eigenen Tönen,
//! Namen der Teile (Kisten, Vogelhaus) in der Mitte.
//!
//! Die Farben stehen wie in den SVGs der App: Holz `#c98a4b` mit heller Kante `#ffd28a`, Gravur `#5a3a1c`,
//! Rill-/Gravurlinien `#3ccf4e`; Kisten wie `.box-panel`/`.box-cut` aus src/styles.css.
//!
//! Gerechnet wird einmal je Ergebnis (`Scene::of`, in mm, Dreiecke fertig); gezeichnet wird jedes Bild nur noch eingepasst.
use super::{Line, Out, Part, XY};
use eframe::egui::{self, Color32, Rect, Stroke};

const fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub const WOOD: Color32 = hex(0xc98a4b);
pub const WOOD_EDGE: Color32 = hex(0xffd28a);
pub const WOOD_DARK: Color32 = hex(0xa8743f);
pub const BURN: Color32 = hex(0x5a3a1c);
pub const INK: Color32 = hex(0x3a2412);
pub const SCORE: Color32 = hex(0x3ccf4e);
pub const CREAM: Color32 = hex(0xefdcb4);
pub const METAL: Color32 = hex(0x8a8f9c);
pub const METAL_EDGE: Color32 = hex(0xd0d4dc);
pub const AMBER: Color32 = hex(0xffb454);
pub const BLUE: Color32 = hex(0x6f9fd8);
pub const BLUE_EDGE: Color32 = hex(0xbcd8ff);
pub const BOX_FILL: Color32 = Color32::from_rgba_unmultiplied_const(240, 140, 0, 31);
pub const BOX_EDGE: Color32 = hex(0xf08c00);
/// Gravur auf den dunklen Platten
pub const BOX_AREA: Color32 = hex(0xe0b070);
pub const BOX_CUT: Color32 = hex(0x4dabf7);
pub const BOX_LABEL: Color32 = hex(0xc9ced6);

/// Farben eines Teils
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    /// Füllung des Schnitt-Teils (außen + Löcher, even-odd); None = nur Kante
    pub body: Option<Color32>,
    /// Kante des Schnitt-Teils
    pub edge: Color32,
    /// Gravur-Flächen (`engraveArea`, `pocket`)
    pub area: Color32,
    /// Schnitt auf der Linie (`on-line`): Schlitze, Faltlinien, Puzzle-Teile
    pub line: Color32,
    /// Gravur- und Rill-Linien (`engrave`, `mark`)
    pub mark: Color32,
}

impl Paint {
    /// Holz wie die meisten Fenster der App (Anhänger, Namen, Skala, Scharnier …)
    pub const fn wood() -> Self {
        Paint { body: Some(WOOD), edge: WOOD_EDGE, area: BURN, line: WOOD_EDGE, mark: SCORE }
    }
    pub const fn fill(self, body: Color32, edge: Color32) -> Self {
        Paint { body: Some(body), edge, ..self }
    }
    pub const fn lines(self, line: Color32, mark: Color32) -> Self {
        Paint { line, mark, ..self }
    }
    pub const fn area(self, area: Color32) -> Self {
        Paint { area, ..self }
    }
}

/// wie ein Generator seine Vorschau zeigt
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// Farben aller Teile …
    pub base: Paint,
    /// … außer diesen (Teil i bekommt `parts[i]`, wenn es den gibt)
    pub parts: Vec<Paint>,
    /// `on-line`-Linien gestrichelt (Rillen der Faltschachtel)
    pub dash: bool,
    /// Namen der Teile in der Mitte in dieser Farbe
    pub labels: Option<Color32>,
    /// Fläche hinter allem (Farbe, Rand als Anteil der Größe): weißer Grund beim QR-Code, Holz bei der Testkarte
    pub backdrop: Option<(Color32, f64)>,
    /// Legende der Linien-Arten zeigen (aus, wo die Ebene über Schnitt oder Gravur entscheidet)
    pub legend: bool,
    /// je Teil: Gravur so dunkel wie Fläche × Faktor (auch im Werkstoff; Schicht-Anhänger hell / mittel / dunkel)
    pub area_k: Vec<f32>,
    /// eigene Farben der Teile bleiben auch im Werkstoff (Farbe je Schicht)
    pub keep_body: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look::wood()
    }
}

impl Look {
    pub fn of(base: Paint) -> Self {
        Look { base, parts: Vec::new(), dash: false, labels: None, backdrop: None, legend: true, area_k: Vec::new(), keep_body: false }
    }
    pub fn wood() -> Self {
        Look::of(Paint::wood())
    }
    /// Kisten, Vogelhaus, Mandala, Puzzle: `.box-panel` / `.box-cut` / `.box-lbl`
    pub fn panel(labels: bool) -> Self {
        let p = Paint { body: Some(BOX_FILL), edge: BOX_EDGE, area: BOX_AREA, line: BOX_CUT, mark: BOX_CUT };
        Look { labels: labels.then_some(BOX_LABEL), ..Look::of(p) }
    }
    /// Lüftungsgitter, eigene Teile: Blech grau
    pub fn metal() -> Self {
        Look::of(Paint { body: Some(METAL), edge: METAL_EDGE, area: BURN, line: METAL_EDGE, mark: AMBER })
    }
    pub fn with_parts(mut self, parts: Vec<Paint>) -> Self {
        self.parts = parts;
        self
    }
    /// dieselbe Vorschau in einem Material: Teile mit Füllung bekommen dessen Fläche `face`, Kante `cut` und
    /// Gravur-Farbe `area` (Linien bleiben, damit Schnitt und Gravur unterscheidbar sind)
    pub fn in_mat(mut self, face: Color32, cut: Color32, area: Color32) -> Self {
        let keep = self.keep_body;
        let to = |p: &mut Paint, k: Option<f32>| {
            if let Some(b) = p.body {
                let body = if keep { b } else { face };
                p.body = Some(body);
                p.edge = cut;
                p.area = k.map_or(area, |k| scaled(body, k));
            }
        };
        to(&mut self.base, None);
        let ks = self.area_k.clone();
        self.parts.iter_mut().enumerate().for_each(|(i, p)| to(p, ks.get(i).copied()));
        self
    }
    pub fn paint(&self, i: usize) -> Paint {
        self.parts.get(i).copied().unwrap_or(self.base)
    }
}

/// was aus einer Linie in der Vorschau wird
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Ring eines Schnitt-Teils (außen oder Loch)
    Body,
    /// Ring einer Gravur-Fläche
    Area,
    /// Schnitt auf der Linie
    Line,
    /// Gravur-/Rill-Linie
    Mark,
}

/// Bahn-Art → Rolle. Offene Linien sind nie Fläche
pub fn role(mode: &str, closed: bool) -> Role {
    match mode {
        "outside" | "inside" if closed => Role::Body,
        "engraveArea" | "pocket" | super::stamp::FILL if closed => Role::Area,
        m if closed && super::TONE_MODES.contains(&m) => Role::Area,
        "engrave" | "mark" | super::stamp::LINE | "engraveArea" | "pocket" => Role::Mark,
        _ => Role::Line,
    }
}

// ------------------------------------------------------------------ Füllen (even-odd)

/// Dreiecke, die die Ringe nach der even-odd-Regel füllen (wie `fill-rule="evenodd"`): Streifen zwischen allen
/// Eck-Höhen (und Kreuzungen), in jedem Streifen die Kanten nach x sortiert und paarweise als Trapez
pub fn even_odd(rings: &[&[XY]]) -> Vec<[XY; 3]> {
    // Kanten (unten, oben), waagrechte fallen weg
    let mut edges: Vec<(XY, XY)> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    for r in rings {
        let n = r.len();
        if n < 3 {
            continue;
        }
        for i in 0..n {
            let (a, b) = (r[i], r[(i + 1) % n]);
            if !(a[0].is_finite() && a[1].is_finite() && b[0].is_finite() && b[1].is_finite()) {
                continue;
            }
            ys.push(a[1]);
            if a[1] != b[1] {
                edges.push(if a[1] < b[1] { (a, b) } else { (b, a) });
            }
        }
    }
    ys.sort_by(f64::total_cmp);
    ys.dedup();
    edges.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
    let x_at = |e: &(XY, XY), y: f64| e.0[0] + (e.1[0] - e.0[0]) * (y - e.0[1]) / (e.1[1] - e.0[1]);
    let mut tris = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    let mut next = 0;
    for w in ys.windows(2) {
        let (y0, y1) = (w[0], w[1]);
        active.retain(|&i| edges[i].1[1] > y0);
        while next < edges.len() && edges[next].0[1] <= y0 {
            if edges[next].1[1] > y0 {
                active.push(next);
            }
            next += 1;
        }
        if active.len() < 2 || y1 - y0 <= 0.0 {
            continue;
        }
        // Kreuzungen im Streifen: dort zusätzlich teilen
        let mut cuts = vec![y0, y1];
        let mut by0 = active.clone();
        by0.sort_by(|&a, &b| x_at(&edges[a], y0).total_cmp(&x_at(&edges[b], y0)).then(x_at(&edges[a], y1).total_cmp(&x_at(&edges[b], y1))));
        let xs1: Vec<f64> = by0.iter().map(|&i| x_at(&edges[i], y1)).collect();
        if xs1.windows(2).any(|p| p[0] > p[1]) {
            for (k, &a) in by0.iter().enumerate() {
                for &b in &by0[k + 1..] {
                    let (d0, d1) = (x_at(&edges[b], y0) - x_at(&edges[a], y0), x_at(&edges[b], y1) - x_at(&edges[a], y1));
                    if (d0 > 0.0 && d1 < 0.0) || (d0 < 0.0 && d1 > 0.0) {
                        let y = y0 + (y1 - y0) * d0 / (d0 - d1);
                        if y > y0 && y < y1 {
                            cuts.push(y);
                        }
                    }
                }
            }
            cuts.sort_by(f64::total_cmp);
            cuts.dedup();
        }
        for c in cuts.windows(2) {
            let (a, b) = (c[0], c[1]);
            if b - a <= 0.0 {
                continue;
            }
            let mid = (a + b) / 2.0;
            let mut s = active.clone();
            s.sort_by(|&p, &q| x_at(&edges[p], mid).total_cmp(&x_at(&edges[q], mid)));
            for pair in s.chunks_exact(2) {
                let (l, r) = (&edges[pair[0]], &edges[pair[1]]);
                let (l0, l1, r0, r1) = ([x_at(l, a), a], [x_at(l, b), b], [x_at(r, a), a], [x_at(r, b), b]);
                tris.push([l0, r0, r1]);
                tris.push([l0, r1, l1]);
            }
        }
    }
    tris
}

// ------------------------------------------------------------------ Bild

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// Dreiecke (mm) in einer Farbe
    Fill(Vec<[XY; 3]>, Color32),
    /// Linie (mm), Breite in Pixeln, gestrichelt?
    Stroke { pts: Vec<XY>, closed: bool, color: Color32, width: f32, dash: bool },
    /// Name in der Mitte eines Teils (Mitte und Größe in mm)
    Label { at: XY, size: f64, text: String, color: Color32, room: f64 },
    /// Rechteck (mm: x0, y0, x1, y1)
    Rect([f64; 4], Color32),
    /// breite Linie, Breite in mm (gefaltetes Zelt des Pralinen-Halters von der Seite: so dick wie das Holz)
    Band { pts: Vec<XY>, width: f64, color: Color32 },
}

/// fertig gerechnete Vorschau in mm
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub items: Vec<Item>,
    /// x0, y0, x1, y1 aller Linien
    pub bounds: Option<[f64; 4]>,
    /// Ringe der Teile samt Löchern (Wände der 3D-Ansicht)
    pub walls: Vec<(Vec<XY>, Color32)>,
    /// was die Farben bedeuten, jede Art einmal
    pub legend: Vec<(Leg, Color32)>,
    /// echte Maße in mm (nicht bei den Schema-Bildern des Pralinen-Halters)
    pub real: bool,
}

/// Linien-Art der Legende
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leg {
    Cut,
    Score,
    Area,
    Fold,
}

/// eingepasste Vorschau: Maßstab (Punkte je mm) und Nullpunkt auf dem Bildschirm, Y nach oben
#[derive(Clone, Copy, Debug)]
pub struct MapMm {
    pub s: f64,
    ox: f64,
    oy: f64,
}
impl MapMm {
    /// um `mid` vergrößert und um `pan` verschoben
    pub fn moved(self, zoom: f64, mid: egui::Pos2, pan: egui::Vec2) -> Self {
        let f = |o: f64, c: f32, d: f32| c as f64 + (o - c as f64) * zoom + d as f64;
        MapMm { s: self.s * zoom, ox: f(self.ox, mid.x, pan.x), oy: f(self.oy, mid.y, pan.y) }
    }
    pub fn to(&self, q: XY) -> egui::Pos2 {
        egui::pos2((self.ox + q[0] * self.s) as f32, (self.oy - q[1] * self.s) as f32)
    }
    pub fn mm(&self, p: egui::Pos2) -> XY {
        [(p.x as f64 - self.ox) / self.s, (self.oy - p.y as f64) / self.s]
    }
}

fn bounds_of<'a>(lines: impl Iterator<Item = &'a Line>) -> Option<[f64; 4]> {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for q in lines.flat_map(|l| l.pts.iter()) {
        if q[0].is_finite() && q[1].is_finite() {
            b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])];
        }
    }
    (b[0] <= b[2]).then_some(b)
}

impl Scene {
    pub fn of(parts: &[Part], look: &Look) -> Scene {
        let bounds = bounds_of(parts.iter().flat_map(|p| p.lines.iter()));
        let mut items = Vec::new();
        let mut walls: Vec<(Vec<XY>, Color32)> = Vec::new();
        let mut legend: Vec<(Leg, Color32)> = Vec::new();
        let mut leg = |k: Leg, c: Color32| {
            if !legend.iter().any(|l| l.0 == k) {
                legend.push((k, c));
            }
        };
        if let (Some((c, m)), Some(b)) = (look.backdrop, bounds) {
            let pad = (b[2] - b[0]).max(b[3] - b[1]) * m;
            let q = [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad];
            items.push(Item::Rect(q, c));
            walls.push((vec![[q[0], q[1]], [q[2], q[1]], [q[2], q[3]], [q[0], q[3]]], c));
        }
        for (i, p) in parts.iter().enumerate() {
            let pt = look.paint(i);
            let roles: Vec<Role> = p.lines.iter().map(|l| role(l.mode, l.closed)).collect();
            // ohne Schnitt-Teil sind geschlossene Linien auf der Kontur das Teil (Puzzle-Umriss, QR-Felder)
            let no_body = !roles.contains(&Role::Body);
            let is_body = |k: usize| roles[k] == Role::Body || (no_body && roles[k] == Role::Line && p.lines[k].closed);
            let rings = |f: &dyn Fn(usize) -> bool| -> Vec<&[XY]> { (0..p.lines.len()).filter(|&k| f(k)).map(|k| p.lines[k].pts.as_slice()).collect() };
            // nur Löcher, kein Umriss (Lochbild ohne Platte): da ist keine Fläche
            let only_holes = !no_body && (0..p.lines.len()).all(|k| roles[k] != Role::Body || p.lines[k].mode == "inside");
            if let Some(c) = pt.body.filter(|_| !only_holes) {
                let r = rings(&is_body);
                if !r.is_empty() {
                    walls.extend(r.iter().map(|q| (q.to_vec(), c)));
                    items.push(Item::Fill(even_odd(&r), c));
                }
            }
            let r = rings(&|k| roles[k] == Role::Area);
            if !r.is_empty() {
                leg(Leg::Area, pt.area);
                items.push(Item::Fill(even_odd(&r), pt.area));
            }
            for (k, l) in p.lines.iter().enumerate() {
                if l.pts.len() < 2 || roles[k] == Role::Area {
                    continue;
                }
                let (color, width, dash) = if is_body(k) {
                    (pt.edge, 1.0, false)
                } else if roles[k] == Role::Mark {
                    (pt.mark, 1.3, false)
                } else {
                    (pt.line, 1.3, look.dash && !l.closed)
                };
                leg(if dash { Leg::Fold } else if roles[k] == Role::Mark { Leg::Score } else { Leg::Cut }, color);
                items.push(Item::Stroke { pts: l.pts.clone(), closed: l.closed, color, width, dash });
            }
        }
        if let Some(color) = look.labels {
            for p in parts {
                if let (Some(b), false) = (bounds_of(p.lines.iter()), p.label.trim().is_empty()) {
                    let size = ((b[2] - b[0]).min(b[3] - b[1]) / 6.0).max(4.0);
                    items.push(Item::Label { at: [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], size, text: p.label.clone(), color, room: b[2] - b[0] });
                }
            }
        }
        legend.sort_by_key(|l| l.0 as u8);
        legend.retain(|_| look.legend);
        Scene { items, bounds, walls, legend, real: true }
    }

    /// Umrechnung mm ↔ Bildschirm der eingepassten Vorschau
    pub fn map(&self, rect: Rect) -> Option<MapMm> {
        let b = self.bounds?;
        let pad = 12.0;
        let (w, h) = ((b[2] - b[0]).max(1e-6), (b[3] - b[1]).max(1e-6));
        let s = ((rect.width() as f64 - 2.0 * pad) / w).min((rect.height() as f64 - 2.0 * pad) / h);
        Some(MapMm { s, ox: rect.center().x as f64 - (b[0] + w / 2.0) * s, oy: rect.center().y as f64 + (b[1] + h / 2.0) * s })
    }

    /// eingepasst zeichnen (Y nach oben): erst Flächen, dann `pics` (Bilder des Geburtsbuchstabens, bekommt die
    /// Umrechnung mm → Bild), dann Linien und Namen
    pub fn paint(&self, p: &egui::Painter, m: &MapMm, pics: impl FnOnce(&dyn Fn(XY) -> egui::Pos2)) {
        let (s, to) = (m.s, |q: XY| m.to(q));
        for it in &self.items {
            match it {
                Item::Rect(r, c) => {
                    p.rect_filled(Rect::from_two_pos(to([r[0], r[1]]), to([r[2], r[3]])), 0, *c);
                }
                Item::Fill(tris, c) => {
                    let mut m = egui::Mesh::default();
                    for t in tris {
                        let base = m.vertices.len() as u32;
                        for q in t {
                            m.colored_vertex(to(*q), *c);
                        }
                        m.add_triangle(base, base + 1, base + 2);
                    }
                    p.add(egui::Shape::mesh(m));
                }
                _ => {}
            }
        }
        pics(&to);
        for it in &self.items {
            match it {
                Item::Stroke { pts, closed, color, width, dash } => {
                    let mut v: Vec<egui::Pos2> = pts.iter().map(|q| to(*q)).collect();
                    let stroke = Stroke::new(*width, *color);
                    if *dash {
                        if *closed {
                            v.push(v[0]);
                        }
                        p.extend(egui::Shape::dashed_line(&v, stroke, 5.0, 3.0));
                    } else {
                        p.extend(outline(&v, *closed, stroke));
                    }
                }
                Item::Band { pts, width, color } if pts.len() > 1 => {
                    let px = (*width * s).max(1.0) as f32;
                    p.add(egui::Shape::line(pts.iter().map(|q| to(*q)).collect(), Stroke::new(px, *color)));
                    // runde Ecken (stroke-linejoin="round")
                    for q in pts {
                        p.circle_filled(to(*q), px / 2.0, *color);
                    }
                }
                Item::Label { at, size, text, color, room } => {
                    let px = (*size * s).clamp(9.0, 16.0) as f32;
                    let g = p.layout_no_wrap(text.clone(), egui::FontId::proportional(px), *color);
                    // breiter als das Teil: läuft nur in die Nachbarn
                    if (g.size().x as f64) < *room * s {
                        p.galley(to(*at) - g.size() / 2.0, g, *color);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Umriss ohne Stacheln: sehr kurze Stücke fallen weg, an spitzen Umkehrpunkten (Gehrung wäre endlos lang) beginnt
/// eine neue Linie
pub fn outline(v: &[egui::Pos2], closed: bool, st: Stroke) -> Vec<egui::Shape> {
    let mut q: Vec<egui::Pos2> = Vec::with_capacity(v.len() + 1);
    for a in v {
        if q.last().is_none_or(|b| b.distance(*a) > 0.25) {
            q.push(*a);
        }
    }
    while closed && q.len() > 1 && q[0].distance(q[q.len() - 1]) <= 0.25 {
        q.pop();
    }
    let n = q.len();
    if n < 2 {
        return Vec::new();
    }
    let sharp = |i: usize| (q[i] - q[(i + n - 1) % n]).normalized().dot((q[(i + 1) % n] - q[i]).normalized()) < -0.8;
    if !closed || n < 3 {
        let mut out = vec![];
        let mut from = 0;
        for i in 1..n {
            if i == n - 1 || sharp(i) {
                out.push(egui::Shape::line(q[from..=i].to_vec(), st));
                from = i;
            }
        }
        return out;
    }
    let cuts: Vec<usize> = (0..n).filter(|&i| sharp(i)).collect();
    if cuts.is_empty() {
        return vec![egui::Shape::closed_line(q, st)];
    }
    (0..cuts.len())
        .map(|k| {
            let (a, b) = (cuts[k], if k + 1 < cuts.len() { cuts[k + 1] } else { cuts[0] + n });
            egui::Shape::line((a..=b).map(|i| q[i % n]).collect(), st)
        })
        .collect()
}

/// Teil-Index des größten Teils (Rückwand der Schattenbox)
pub fn biggest(parts: &[Part]) -> Option<usize> {
    let area = |p: &Part| bounds_of(p.lines.iter()).map(|b| (b[2] - b[0]) * (b[3] - b[1])).unwrap_or(0.0);
    (0..parts.len()).max_by(|&a, &b| area(&parts[a]).total_cmp(&area(&parts[b])))
}

/// Farbe × k (Gravur dunkler als die Fläche)
pub fn scaled(c: Color32, k: f32) -> Color32 {
    let f = |x: u8| (x as f32 * k).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

/// Farbe der Schicht i von n wie `shade` der Schattenbox in der App (vorne hell, hinten dunkler)
pub fn layer_shade(i: usize, n: usize) -> Color32 {
    let k = if n > 1 { 1.0 - i as f64 / (n - 1) as f64 } else { 1.0 };
    let c = |a: f64, b: f64| (a + b * k).round() as u8;
    Color32::from_rgb(c(150.0, 80.0), c(105.0, 85.0), c(60.0, 80.0))
}

/// Farben für eine Ausgabe, deren Teile nur am Namen zu unterscheiden sind
pub fn by_label(out: &Out, f: impl Fn(&str) -> Paint) -> Vec<Paint> {
    out.parts.iter().map(|p| f(&p.label)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(tris: &[[XY; 3]]) -> f64 {
        tris.iter().map(|t| ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1])).abs() / 2.0).sum()
    }
    fn covers(tris: &[[XY; 3]], q: XY) -> bool {
        tris.iter().any(|t| {
            let s = |a: XY, b: XY| (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
            let (d1, d2, d3) = (s(t[0], t[1]), s(t[1], t[2]), s(t[2], t[0]));
            !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
        })
    }
    fn sq(x: f64, y: f64, a: f64) -> Vec<XY> {
        vec![[x, y], [x + a, y], [x + a, y + a], [x, y + a]]
    }

    /// a material swaps the fill of solid parts and keeps outline-only parts as they are
    #[test]
    fn material_changes_only_filled_parts() {
        let (face, cut, area) = (hex(0x7b5337), hex(0x2e1d10), hex(0x3a2617));
        let l = Look::wood().with_parts(vec![Paint { body: None, ..Paint::wood() }]).in_mat(face, cut, area);
        assert_eq!(l.base.body, Some(face));
        assert_eq!((l.base.edge, l.base.area), (cut, area));
        assert_eq!(l.parts[0].body, None);
    }

    #[test]
    fn square_with_hole_leaves_the_hole_open() {
        let (o, h) = (sq(0.0, 0.0, 10.0), sq(2.5, 2.5, 5.0));
        let t = even_odd(&[&o, &h]);
        assert_eq!(area(&t), 75.0);
        assert!(covers(&t, [1.0, 1.0]) && covers(&t, [9.0, 5.0]));
        assert!(!covers(&t, [5.0, 5.0]) && !covers(&t, [11.0, 5.0]));
        // Richtung des Lochs egal
        let hr: Vec<XY> = h.iter().rev().copied().collect();
        assert_eq!(area(&even_odd(&[&o, &hr])), 75.0);
    }

    #[test]
    fn overlap_is_left_out_and_crossings_split() {
        let t = even_odd(&[&sq(0.0, 0.0, 10.0), &sq(5.0, 5.0, 10.0)]);
        assert_eq!(area(&t), 150.0);
        assert!(!covers(&t, [7.5, 7.5]) && covers(&t, [2.0, 2.0]) && covers(&t, [12.0, 12.0]));
        // Schleife, die sich selbst kreuzt: zwei Dreiecke zu je 25
        let bow = vec![[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]];
        let t = even_odd(&[&bow]);
        assert!((area(&t) - 50.0).abs() < 1e-9);
        assert!(covers(&t, [2.0, 5.0]) && covers(&t, [8.0, 5.0]) && !covers(&t, [5.0, 2.0]));
        // Dreieck schräg, zu kurz, kaputt
        assert!((area(&even_odd(&[&[[0.0, 0.0], [4.0, 1.0], [1.0, 3.0]][..]])) - 5.5).abs() < 1e-9);
        assert!(even_odd(&[&[[0.0, 0.0], [1.0, 1.0]][..]]).is_empty());
        assert!(even_odd(&[&[[0.0, 0.0], [f64::NAN, 1.0], [1.0, 1.0]][..]]).is_empty());
    }

    #[test]
    fn every_mode_has_its_role() {
        assert_eq!(role("outside", true), Role::Body);
        assert_eq!(role("inside", true), Role::Body);
        assert_eq!(role("outside", false), Role::Line);
        assert_eq!(role("engraveArea", true), Role::Area);
        assert_eq!(role("pocket", true), Role::Area);
        assert_eq!(role("engraveArea", false), Role::Mark);
        assert_eq!(role("engrave", true), Role::Mark);
        assert_eq!(role("mark", true), Role::Mark);
        assert_eq!(role("on-line", true), Role::Line);
        assert_eq!(role("on-line", false), Role::Line);
    }

    #[test]
    fn scene_paints_like_the_app() {
        let part = Part {
            lines: vec![
                Line::closed(sq(0.0, 0.0, 10.0), "outside"),
                Line::closed(sq(1.0, 1.0, 2.0), "inside"),
                Line::closed(sq(5.0, 5.0, 2.0), "engraveArea"),
                Line::open(vec![[0.0, 9.0], [10.0, 9.0]], "engrave"),
                Line::open(vec![[0.0, 8.0], [10.0, 8.0]], "on-line"),
            ],
            label: "A".into(),
        };
        let s = Scene::of(&[part.clone()], &Look::wood());
        assert_eq!(s.bounds, Some([0.0, 0.0, 10.0, 10.0]));
        let fills: Vec<(f64, Color32)> = s.items.iter().filter_map(|i| if let Item::Fill(t, c) = i { Some((area(t), *c)) } else { None }).collect();
        assert_eq!(fills, vec![(96.0, WOOD), (4.0, BURN)]);
        let strokes: Vec<(Color32, bool)> = s.items.iter().filter_map(|i| if let Item::Stroke { color, dash, .. } = i { Some((*color, *dash)) } else { None }).collect();
        assert_eq!(strokes, vec![(WOOD_EDGE, false), (WOOD_EDGE, false), (SCORE, false), (WOOD_EDGE, false)]);
        // Kisten: Namen, gestrichelte Rillen, zweites Teil in eigener Farbe
        let mut l = Look::panel(true);
        l.dash = true;
        let b = l.base;
        let l = l.with_parts(vec![b, Paint::wood().fill(BLUE, BLUE_EDGE)]);
        let s = Scene::of(&[part.clone(), part], &l);
        assert_eq!(s.items.iter().filter(|i| matches!(i, Item::Label { text, color, .. } if text == "A" && *color == BOX_LABEL)).count(), 2);
        assert!(s.items.iter().any(|i| matches!(i, Item::Stroke { color, dash: true, .. } if *color == BOX_CUT)));
        assert!(s.items.iter().any(|i| matches!(i, Item::Fill(_, c) if *c == BLUE)));
    }

    #[test]
    fn closed_lines_on_the_contour_are_the_part_without_a_cut() {
        // QR-Code: Felder als „on-line“ → schwarz gefüllt auf weißem Grund
        let p = Part { lines: vec![Line::closed(sq(0.0, 0.0, 1.0), "on-line"), Line::closed(sq(2.0, 0.0, 1.0), "on-line")], label: "QR".into() };
        let look = Look { backdrop: Some((Color32::WHITE, 0.5)), ..Look::of(Paint::wood().fill(Color32::BLACK, Color32::BLACK)) };
        let s = Scene::of(&[p], &look);
        assert_eq!(s.items[0], Item::Rect([-1.5, -1.5, 4.5, 2.5], Color32::WHITE));
        assert!(matches!(&s.items[1], Item::Fill(t, c) if area(t) == 2.0 && *c == Color32::BLACK));
    }

    #[test]
    fn shades_and_biggest() {
        assert_eq!(layer_shade(0, 3), Color32::from_rgb(230, 190, 140));
        assert_eq!(layer_shade(2, 3), Color32::from_rgb(150, 105, 60));
        assert_eq!(layer_shade(0, 1), Color32::from_rgb(230, 190, 140));
        let p = |a: f64| Part { lines: vec![Line::closed(sq(0.0, 0.0, a), "outside")], label: String::new() };
        assert_eq!(biggest(&[p(1.0), p(5.0), p(2.0)]), Some(1));
    }
}
