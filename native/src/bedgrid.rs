//! ALLE BETTEN AUF DER ZEICHENFLÄCHE (Raster, other_beds_look, init_canvas_mouse, after_drop in src-ui/bedst.rs und
//! src-ui/beds.rs): Die Betten liegen im Raster, 3 pro Reihe; das aktive liegt im Ursprung, die anderen blass daneben mit
//! ihren Formen als dünne Linien und dem Namen über jedem Bett. Klick auf ein anderes Bett (wo keine Form des aktiven
//! liegt) wechselt dorthin; liegt eine gezogene Auswahl mit ihrer Mitte auf einem anderen Bett, kommt sie dorthin (ganze
//! Gruppen, ein Rückgängig-Schritt). Ein geteiltes Bett (`split`) zeigt nur sich selbst. Im Entwurf in 3D keine anderen
//! Betten (wie die App). Die Linien der anderen Betten werden nur neu gebaut, wenn sich dort etwas geändert hat.
use crate::many;
use crate::project::{self, not_shown, Project, Seg, MM_TO_PX};
use crate::theme::{self, W};
use crate::view2d::OtherBed;
use crate::App;
use eframe::egui::{self, pos2, Align2, Color32, Rect, Vec2};
use serde_json::Value;
use std::hash::{DefaultHasher, Hash, Hasher};

/// so viele Betten je Reihe (PER_ROW)
pub const PER_ROW: usize = 3;

/// Abstand von Bett zu Bett in Welt-Pixeln: Bett + max(20 mm, 12 %) nebeneinander, + max(30 mm, 18 %) untereinander
pub fn pitch(bed: [f64; 2]) -> [f64; 2] {
    let [w, h] = bed;
    [(w + 20f64.max(w * 0.12)) * MM_TO_PX, (h + 30f64.max(h * 0.18)) * MM_TO_PX]
}

fn slot(i: usize) -> (f64, f64) {
    ((i % PER_ROW) as f64, (i / PER_ROW) as f64)
}

/// Lage von Bett `i` (linke untere Ecke, Welt-Pixel), wenn `active` im Ursprung liegt; neue Reihen liegen darunter
pub fn shift_of(i: usize, active: usize, bed: [f64; 2]) -> [f64; 2] {
    let p = pitch(bed);
    let (a, q) = (slot(active), slot(i));
    [(q.0 - a.0) * p[0], -((q.1 - a.1) * p[1])]
}

/// Welches Bett liegt unter dem Punkt (Welt-Pixel)?
pub fn bed_at(x: f64, y: f64, n: usize, active: usize, bed: [f64; 2]) -> Option<usize> {
    let (w, h) = (bed[0] * MM_TO_PX, bed[1] * MM_TO_PX);
    (0..n).find(|&i| {
        let o = shift_of(i, active, bed);
        x >= o[0] && x <= o[0] + w && y >= o[1] && y <= o[1] + h
    })
}

/// Fläche aller Betten (x0, y0, x1, y1 in Welt-Pixeln); ein geteiltes aktives Bett zeigt nur sich (all_beds_bounds)
pub fn all_bounds(n: usize, active: usize, bed: [f64; 2], active_split: bool) -> [f64; 4] {
    let (w, h) = (bed[0] * MM_TO_PX, bed[1] * MM_TO_PX);
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for i in (0..n.max(1)).filter(|&i| !active_split || i == active) {
        let o = shift_of(i, active, bed);
        b = [b[0].min(o[0]), b[1].min(o[1]), b[2].max(o[0] + w), b[3].max(o[1] + h)];
    }
    b
}

/// Teile zählen: eine Gruppe = ein Teil (parts: `groupId || id`); nur die gezeigte Seite
pub fn parts(shapes: &[Value]) -> usize {
    // nur die Prüfsummen der Namen: wird bei jedem Schritt der Maus gebraucht, auch mit 50.000 Formen
    let part = |_: usize, l: &[Value]| l.iter().filter(|s| !not_shown(s)).map(part_of).collect::<Vec<u64>>();
    let mut all = many::parts(shapes, part).concat();
    all.sort_unstable();
    all.dedup();
    all.len()
}
fn part_of(s: &Value) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match s.get("groupId").filter(|g| truthy(g)).or_else(|| s.get("id")) {
        Some(Value::String(t)) => t.hash(&mut h),
        Some(v) if !v.is_null() => v.to_string().hash(&mut h),
        _ => "\u{0}undefined".hash(&mut h),
    }
    h.finish()
}

/// Wahrheitswert wie in JS (für groupId)
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// Ist das Bett ein geteiltes großes Teil (`split` an seinem Eintrag)?
pub fn is_split(p: &Project, i: usize) -> bool {
    p.bed_entry(i).and_then(|b| b.get("split")).is_some_and(truthy)
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> [u8; 4] {
    [r, g, b, (a * 255.0).round() as u8]
}
fn col(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

/// Farben eines anderen Bettes: Fläche, Rand, Linien (colors in src-ui/bedst.rs; fertig = grün)
pub fn colors(done: bool, light: bool) -> ([u8; 4], [u8; 4], [u8; 4]) {
    let fill = if light { [0xf2, 0xf2, 0xf6, 255] } else { [0x12, 0x12, 0x17, 255] };
    let edge = if done {
        rgba(52, 209, 123, 0.55)
    } else if light {
        rgba(0, 0, 0, 0.18)
    } else {
        rgba(255, 255, 255, 0.18)
    };
    let line = if done {
        rgba(52, 209, 123, 0.45)
    } else if light {
        rgba(90, 96, 110, 0.55)
    } else {
        rgba(160, 170, 190, 0.55)
    };
    (fill, edge, line)
}

/// Farbe des Namens über einem Bett (label_color; das aktive Bett im hellen Aussehen dunkel)
pub fn label_color(active: bool, done: bool, light: bool) -> [u8; 4] {
    if active {
        if light {
            [0x2a, 0x2a, 0x35, 255]
        } else {
            [0xe6, 0xe6, 0xf0, 255]
        }
    } else if done {
        [0x34, 0xd1, 0x7b, 255]
    } else {
        [0x8a, 0x8a, 0x99, 255]
    }
}

/// Ziel-Bett einer losgelassenen Auswahl: das Bett unter ihrer Mitte, wenn es nicht das aktive ist (after_drop)
pub fn drop_target(sel: [f64; 4], n: usize, active: usize, bed: [f64; 2], active_split: bool) -> Option<usize> {
    if n < 2 || active_split {
        return None;
    }
    bed_at((sel[0] + sel[2]) / 2.0, (sel[1] + sel[3]) / 2.0, n, active, bed).filter(|&t| t != active)
}

/// Linien der anderen Betten (an ihre Stelle geschoben, in ihrer blassen Farbe) und ihre Flächen
#[cfg(test)]
pub fn others_look(p: &Project, light: bool) -> (Vec<Seg>, Vec<OtherBed>) {
    others_cached(p, light, &mut Vec::new())
}

/// Linien eines Bettes an seiner eigenen Stelle (noch nicht verschoben) und woraus sie gebaut wurden
pub struct BedLines {
    key: u64,
    segs: Vec<Seg>,
}

fn bed_key(p: &Project, i: usize, line: [u8; 4]) -> u64 {
    let mut h = DefaultHasher::new();
    (p.beds[i].as_ptr() as usize, p.beds[i].len(), line).hash(&mut h);
    // ausgeblendete Laser-Ebenen fehlen auch auf den anderen Betten
    p.data.get(crate::laserview::KEY).map(Value::to_string).hash(&mut h);
    h.finish()
}

/// wie others_look, aber die Linien jedes Bettes werden gemerkt: beim Bettwechsel nur noch verschieben, nicht neu bauen
/// (vorher je Wechsel alle Formen aller Betten – bei vielen Betten spürbar langsam)
pub fn others_cached(p: &Project, light: bool, memo: &mut Vec<Option<BedLines>>) -> (Vec<Seg>, Vec<OtherBed>) {
    let (n, a) = (p.beds.len(), p.active);
    memo.resize_with(n, || None);
    // das aktive Bett wird an Ort und Stelle bearbeitet (gleiche Liste, gleiche Länge): sein Merker gilt nicht mehr
    if let Some(m) = memo.get_mut(a) {
        *m = None;
    }
    let (mut segs, mut beds) = (Vec::new(), Vec::new());
    if n < 2 || is_split(p, a) {
        return (segs, beds);
    }
    let (w, h) = ((p.bed[0] * MM_TO_PX) as f32, (p.bed[1] * MM_TO_PX) as f32);
    for i in (0..n).filter(|&i| i != a) {
        let done = done_of(p, i);
        // den Rand malt egui, lighttheme.rs färbt ihn um; die helle Fläche lässt es stehen, die Linien sieht es nicht
        let (fill, _, line) = colors(done, light);
        let edge = colors(done, false).1;
        let o = shift_of(i, a, p.bed);
        let (dx, dy) = (o[0] as f32, o[1] as f32);
        beds.push(OtherBed { r: [dx, dy, dx + w, dy + h], fill: col(fill), edge: col(edge) });
        if is_split(p, i) {
            continue;
        }
        let key = bed_key(p, i, line);
        if memo[i].as_ref().is_none_or(|m| m.key != key) {
            let mut own = Vec::new();
            let gone = crate::laserview::gone_on(p, i);
            for s in p.beds[i].iter().filter(|s| !not_shown(s) && !gone(s)) {
                let from = own.len();
                project::shape_segments(s, line, &mut own);
                for g in &mut own[from..] {
                    g.rgba = line;
                }
            }
            memo[i] = Some(BedLines { key, segs: own });
        }
        if let Some(m) = &memo[i] {
            segs.extend(m.segs.iter().map(|g| Seg { a: [g.a[0] + dx, g.a[1] + dy], b: [g.b[0] + dx, g.b[1] + dy], rgba: g.rgba }));
        }
    }
    (segs, beds)
}

fn done_of(p: &Project, i: usize) -> bool {
    p.bed_entry(i).and_then(|b| b.get("done")) == Some(&Value::Bool(true))
}

/// Merker der anderen Betten: woraus die Linien gebaut wurden und die Teile je Bett
/// längster Anfang von `name` (mit „…“), der passt; Suche durch Halbieren statt Zeichen für Zeichen
fn shorten(name: &str, fits: impl Fn(&str) -> bool) -> String {
    let c: Vec<char> = name.chars().collect();
    let cut = |k: usize| format!("{}…", c[..k].iter().collect::<String>().trim_end());
    if fits(name) {
        return name.to_string();
    }
    let (mut lo, mut hi) = (0usize, c.len());
    // lo passt immer (0 = nichts), hi nie
    while hi - lo > 1 {
        let m = (lo + hi) / 2;
        if fits(&cut(m)) {
            lo = m;
        } else {
            hi = m;
        }
    }
    if lo == 0 {
        String::new()
    } else {
        cut(lo)
    }
}

#[derive(Default)]
pub struct GridCache {
    key: Option<u64>,
    /// Teile je Bett (das aktive steht in `own`: es ändert sich beim Bearbeiten an Ort und Stelle)
    counts: Vec<usize>,
    /// Teile des aktiven Bettes: gezählt bei diesem Stand der Formen (Beds::rev), auf diesem Bett
    own: Option<(u64, usize, usize)>,
    pub(crate) beds: Vec<OtherBed>,
    /// Linien je Bett, ungeschoben (others_cached)
    lines: Vec<Option<BedLines>>,
    /// aktives Bett und Zahl der Betten beim letzten Bild (Wechsel: Ansicht mitschieben)
    seen: Option<(usize, usize)>,
    /// gekürzte Namen je Bett: (Fingerabdruck aus Text und Platz, fertiger Text) – sonst misst das Kürzen jedes Bild neu
    labels: Vec<Option<(u64, String)>>,
}

/// Fingerabdruck der anderen Betten: Lage der Listen im Speicher und Länge (geändert wird dort nur durch Ersetzen oder
/// Anhängen), dazu die Einträge der Bett-Liste (Name, fertig, Art, geteilt), Bettgröße und Aussehen
fn key_of(p: &Project, light: bool) -> u64 {
    let mut h = DefaultHasher::new();
    (p.beds.len(), p.active, light, p.bed[0].to_bits(), p.bed[1].to_bits()).hash(&mut h);
    for (i, l) in p.beds.iter().enumerate().filter(|(i, _)| *i != p.active) {
        (i, l.as_ptr() as usize, l.len()).hash(&mut h);
    }
    p.data.get("beds").map(|b| b.to_string()).hash(&mut h);
    h.finish()
}

impl App {
    /// helles Thema? (egui selbst bleibt immer dunkel, lighttheme.rs färbt am Ende des Bildes um)
    pub(crate) fn light(&self) -> bool {
        self.a2.light
    }

    /// Jedes Bild vor dem Zeichnen: Linien der anderen Betten (nur bei Änderung), Ansicht beim Bettwechsel mitschieben,
    /// Fläche für „Alles zeigen“
    pub(crate) fn grid_frame(&mut self) {
        let light = self.light();
        let (n, a) = (self.project.beds.len(), self.project.active);
        // Wechsel des aktiven Bettes (Reiter, Klick, Rückgängig): das neue bleibt auf dem Bildschirm, wo es war
        if let Some((pa, pn)) = self.view.grid.seen {
            if pn == n && pa != a && pa < n && !self.view.fit && self.view.d3.is_none() {
                let o = shift_of(a, pa, self.project.bed);
                let s = self.view.scale;
                self.view.off += Vec2::new(o[0] as f32 * s, -(o[1] as f32) * s);
            }
        }
        self.view.grid.seen = Some((a, n));
        let key = key_of(&self.project, light);
        if self.view.grid.key != Some(key) {
            let (segs, beds) = others_cached(&self.project, light, &mut self.view.grid.lines);
            self.view.set_others(&segs);
            self.view.grid.beds = beds;
            self.view.grid.counts = self.project.beds.iter().map(|l| parts(l)).collect();
            self.view.grid.key = Some(key);
        }
        if self.view.fit {
            self.fit_box();
        }
    }

    /// „Alles zeigen“ wie zoom_fit der App: alle Betten (oben Platz für die Namen) und die Formen des aktiven Bettes
    fn fit_box(&mut self) {
        let p = &self.project;
        let b = if p.beds.len() > 1 {
            all_bounds(p.beds.len(), p.active, p.bed, is_split(p, p.active))
        } else {
            [0.0, 0.0, p.bed[0] * MM_TO_PX, p.bed[1] * MM_TO_PX]
        };
        let shown: Vec<Value> = p.shapes().iter().filter(|s| !crate::laserview::unseen(s)).cloned().collect();
        let b = match crate::shapes::group_bounds(&shown) {
            Some(s) if [s.min_x, s.min_y, s.max_x, s.max_y].iter().all(|v| v.is_finite()) => [b[0].min(s.min_x), b[1].min(s.min_y), b[2].max(s.max_x), b[3].max(s.max_y)],
            _ => b,
        };
        self.view.fit_box = Some(b.map(|v| v as f32));
        self.view.fit_top = if p.beds.len() > 1 { 24.0 } else { 0.0 };
    }

    /// Teile je Bett für die Reiter
    pub(crate) fn bed_parts(&mut self) -> Vec<usize> {
        self.grid_frame();
        let mut c = self.view.grid.counts.clone();
        c.resize(self.project.beds.len(), 0);
        let (rev, a) = (self.project.beds.rev(), self.project.active);
        let own = match self.view.grid.own {
            Some((r, b, n)) if (r, b) == (rev, a) => n,
            _ => parts(self.project.shapes()),
        };
        self.view.grid.own = Some((rev, a, own));
        if let Some(x) = c.get_mut(a) {
            *x = own;
        }
        c
    }

    /// Text über einem Bett ohne Zeichen: Name · Art · n Teile (bed_label)
    fn grid_label(&self, i: usize, n: usize) -> String {
        let mode = self.project.machine_mode(i).to_string();
        let count = if n == 1 { self.tx.t("bed.part1") } else { self.tx.tv("bed.parts", &[("n", n.to_string())]) };
        format!("{} · {} · {count}", self.bed_label(i), self.tx.t(&format!("mode.{mode}")))
    }

    /// Namen über allen Betten (über allem, links an der oberen Kante, 8 Punkte darüber); „✓ “ wenn fertig, dann das Zeichen der Art
    pub(crate) fn grid_labels(&mut self, ctx: &egui::Context, p: &egui::Painter, vr: Rect) {
        let (n, a) = (self.project.beds.len(), self.project.active);
        if n < 2 || self.view.d3.is_some() {
            return;
        }
        let light = self.light();
        let counts = self.bed_parts();
        let split = is_split(&self.project, a);
        let f = theme::font(9.36, W::Semi);
        let bh = (self.project.bed[1] * MM_TO_PX) as f32;
        let bw = (self.project.bed[0] * MM_TO_PX) as f32;
        for i in (0..n).filter(|&i| !split || i == a) {
            let o = shift_of(i, a, self.project.bed);
            let at = self.view.to_screen(vr, o[0] as f32, o[1] as f32 + bh);
            // so breit ist das Bett auf dem Bildschirm: breiter darf der Name nicht werden (sonst überdecken sich die Namen)
            let room = self.view.to_screen(vr, o[0] as f32 + bw, o[1] as f32 + bh).x - at.x;
            let base = pos2(at.x, at.y - 8.0);
            // außerhalb des Bildes oder zu klein für ein Zeichen: nichts malen
            if room < 24.0 || base.x > vr.max.x || base.x + room < vr.min.x || base.y < vr.min.y - 4.0 || base.y > vr.max.y + 20.0 {
                continue;
            }
            let done = done_of(&self.project, i);
            let c = if light && i == a { theme::TEXT } else { col(label_color(i == a, done, false)) };
            let mut x = base.x;
            if done {
                x = p.text(pos2(x, base.y), Align2::LEFT_BOTTOM, "✓ ", f.clone(), c).max.x;
            }
            let icon = crate::shell::mode_icon(self.project.machine_mode(i));
            self.icons.paint(ctx, p, icon, Rect::from_min_size(pos2(x, base.y - 11.0), Vec2::splat(10.0)), c);
            // erst ganz (Name · Art · Teile), dann nur der Name, dann gekürzt mit „…“
            let left = base.x + room - (x + 14.0);
            let full = self.grid_label(i, counts.get(i).copied().unwrap_or(0));
            let key = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (&full, left.round() as i32).hash(&mut h);
                h.finish()
            };
            if self.view.grid.labels.len() != n {
                self.view.grid.labels.resize(n, None);
            }
            let known = self.view.grid.labels[i].as_ref().filter(|m| m.0 == key).map(|m| m.1.clone());
            let t = known.unwrap_or_else(|| {
                let fits = |t: &str| p.layout_no_wrap(t.to_string(), f.clone(), c).size().x <= left;
                let t = if fits(&full) { full } else { shorten(&self.bed_label(i), fits) };
                self.view.grid.labels[i] = Some((key, t.clone()));
                t
            });
            if !t.is_empty() {
                p.text(pos2(x + 14.0, base.y), Align2::LEFT_BOTTOM, t, f.clone(), c);
            }
        }
    }

    /// Klick mit dem Auswahl-Werkzeug auf ein anderes Bett, wo keine Form des aktiven liegt → dorthin wechseln. true = gewechselt
    pub(crate) fn grid_click(&mut self, w: [f64; 2]) -> bool {
        let (n, a) = (self.project.beds.len(), self.project.active);
        if n < 2 || self.view.d3.is_some() || is_split(&self.project, a) {
            return false;
        }
        let Some(i) = bed_at(w[0], w[1], n, a, self.project.bed).filter(|&i| i != a) else { return false };
        let tol = 4.0 / self.view.scale.max(1e-6) as f64;
        let on_shape = self.project.shapes().iter().filter(|s| !crate::laserview::unseen(s)).filter_map(crate::shapes::shape_bounds).any(|b| {
            w[0] >= b.min_x - tol && w[0] <= b.max_x + tol && w[1] >= b.min_y - tol && w[1] <= b.max_y + tol
        });
        if on_shape {
            return false;
        }
        self.bed_switch(i);
        true
    }

    /// Zu einem anderen Bett wechseln (Reiter oder Klick); die Ansicht schiebt grid_frame mit
    pub(crate) fn bed_switch(&mut self, i: usize) {
        if i == self.project.active || i >= self.project.beds.len() || self.bed_blocked(i) {
            return;
        }
        let before = self.cur_mode();
        self.con_reset();
        self.project.set_active(i);
        if self.cur_mode() != before {
            self.mode_taken();
        }
        self.bed_fit_note();
        self.ed.sel.clear();
        self.ed.line.clear();
        self.refresh(false);
    }

    /// Nach dem Ziehen der Auswahl: liegt ihre Mitte auf einem anderen Bett → dorthin (after_drop). Ziehen und Umlegen
    /// sind EIN Rückgängig-Schritt. true = verschoben (das Ziehen ist dann schon eingetragen)
    pub(crate) fn grid_drop(&mut self) -> bool {
        let (n, a) = (self.project.beds.len(), self.project.active);
        if self.view.d3.is_some() || self.ed.sel.is_empty() {
            return false;
        }
        let Some(b) = self.ed.bounds(&self.project) else { return false };
        let Some(t) = drop_target([b.min_x, b.min_y, b.max_x, b.max_y], n, a, self.project.bed, is_split(&self.project, a)) else { return false };
        let Some(start) = self.ed.take_moving() else { return false };
        let o = shift_of(t, a, self.project.bed);
        self.move_sel_to(t, Some(start), o);
        true
    }

    /// Auswahl (mit ganzen Gruppen) auf Bett `t` legen (gibt es das noch nicht, auf ein neues), um `-o` verschoben (ins Raster des Ziels), als ein
    /// Rückgängig-Schritt über beide Betten; `start` = aktives Bett vor dem Ziehen. Meldet bed.moved (Teile).
    pub(crate) fn move_sel_to(&mut self, t: usize, start: Option<Vec<Value>>, o: [f64; 2]) {
        let mut before = self.project.beds.clone();
        if let Some(s) = start {
            before[self.project.active] = s;
        }
        let t = if t < self.project.beds.len() { t } else { self.project.add_bed() };
        let idx: Vec<usize> = crate::edit::Editor::with_groups(&self.project, &self.ed.sel).into_iter().collect();
        let moving: Vec<Value> = idx.iter().filter_map(|&i| self.project.shapes().get(i).cloned()).collect();
        let n = parts(&moving);
        if o != [0.0, 0.0] {
            for &i in &idx {
                if let Some(s) = self.project.shapes_mut().get_mut(i) {
                    crate::shapes::translate_shape(s, -o[0], -o[1]);
                }
            }
        }
        if self.project.move_to_bed(&idx, t) == 0 {
            // nichts verschoben: wenigstens das Ziehen als Schritt behalten
            self.ed.record_beds(&mut self.project, before);
            return;
        }
        self.ed.sel.clear();
        self.ed.record_beds(&mut self.project, before);
        let name = self.bed_label(t);
        self.log(self.tx.tv("bed.moved", &[("n", n.to_string()), ("name", name)]));
        self.refresh(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const BED: [f64; 2] = [300.0, 200.0];

    #[test]
    fn grid_three_per_row_active_at_origin() {
        // 300 × 200 mm: 300 + 36 = 336 mm, 200 + 36 = 236 mm (je × 2 Welt-Pixel)
        assert_eq!(pitch(BED), [672.0, 472.0]);
        // kleines Bett: mindestens 20 bzw. 30 mm Abstand
        assert_eq!(pitch([100.0, 100.0]), [240.0, 260.0]);
        assert_eq!(shift_of(0, 0, BED), [0.0, 0.0]);
        assert_eq!(shift_of(2, 0, BED), [1344.0, -0.0]);
        // Bett 4 (Index 3) beginnt die zweite Reihe darunter
        assert_eq!(shift_of(3, 0, BED), [0.0, -472.0]);
        // aktiv ist Bett 5 (Index 4): es liegt im Ursprung, Bett 1 links darüber
        assert_eq!(shift_of(4, 4, BED), [0.0, 0.0]);
        assert_eq!(shift_of(0, 4, BED), [-672.0, 472.0]);
    }

    #[test]
    fn hit_test_and_bounds() {
        assert_eq!(bed_at(10.0, 10.0, 5, 0, BED), Some(0));
        assert_eq!(bed_at(672.0 + 5.0, 399.0, 5, 0, BED), Some(1));
        // in der Lücke zwischen zwei Betten
        assert_eq!(bed_at(620.0, 10.0, 5, 0, BED), None);
        assert_eq!(bed_at(700.0, -300.0, 5, 0, BED), Some(4));
        // Bett 6 gibt es nicht
        assert_eq!(bed_at(1400.0, -300.0, 5, 0, BED), None);
        assert_eq!(all_bounds(5, 0, BED, false), [0.0, -472.0, 1344.0 + 600.0, 400.0]);
        assert_eq!(all_bounds(5, 4, BED, true), [0.0, 0.0, 600.0, 400.0]);
        assert_eq!(all_bounds(1, 0, BED, false), [0.0, 0.0, 600.0, 400.0]);
    }

    #[test]
    fn parts_count_groups_once_and_skip_the_hidden_side() {
        let l = vec![
            json!({"id": "a"}),
            json!({"id": "b", "groupId": "g"}),
            json!({"id": "c", "groupId": "g"}),
            json!({"id": "d", "groupId": ""}),
            json!({"id": "e", "side": "back"}),
        ];
        assert_eq!(parts(&l), 3);
        assert_eq!(parts(&[]), 0);
        // viele Formen, auf mehrere Kerne verteilt: je drei eine Gruppe, jede fünfte auf der Rückseite
        let l: Vec<Value> = (0..12_000).map(|i| json!({"id": format!("s{i}"), "groupId": format!("g{}", i / 3), "side": if i / 3 % 5 == 0 { "back" } else { "front" }})).collect();
        assert_eq!(parts(&l), 4_000 - 800);
    }

    #[test]
    fn drop_target_is_the_bed_under_the_centre() {
        // Mitte bei (700, 10) → Bett 2 (Index 1)
        assert_eq!(drop_target([650.0, 0.0, 750.0, 20.0], 3, 0, BED, false), Some(1));
        // Mitte auf dem aktiven Bett, in einer Lücke, nur ein Bett, geteiltes Bett: nichts
        assert_eq!(drop_target([0.0, 0.0, 100.0, 100.0], 3, 0, BED, false), None);
        assert_eq!(drop_target([600.0, 0.0, 640.0, 20.0], 3, 0, BED, false), None);
        assert_eq!(drop_target([650.0, 0.0, 750.0, 20.0], 1, 0, BED, false), None);
        assert_eq!(drop_target([650.0, 0.0, 750.0, 20.0], 3, 0, BED, true), None);
    }

    #[test]
    fn colors_like_the_app() {
        assert_eq!(colors(false, false), ([0x12, 0x12, 0x17, 255], [255, 255, 255, 46], [160, 170, 190, 140]));
        assert_eq!(colors(true, true), ([0xf2, 0xf2, 0xf6, 255], [52, 209, 123, 140], [52, 209, 123, 115]));
        assert_eq!(colors(false, true).2, [90, 96, 110, 140]);
        assert_eq!(label_color(true, true, false), [0xe6, 0xe6, 0xf0, 255]);
        assert_eq!(label_color(true, false, true), [0x2a, 0x2a, 0x35, 255]);
        assert_eq!(label_color(false, true, false), [0x34, 0xd1, 0x7b, 255]);
        assert_eq!(label_color(false, false, true), [0x8a, 0x8a, 0x99, 255]);
    }

    fn proj() -> Project {
        Project::parse(
            r#"{"format":"cnc-craft-project","version":1,"bed":{"w":300,"h":200},"shapes":[
            {"id":"a","type":"rect","x":0,"y":0,"w":20,"h":20},
            {"id":"b","type":"rect","x":0,"y":0,"w":20,"h":20},
            {"id":"c","type":"rect","x":10,"y":10,"w":20,"h":20,"side":"back"}],
            "beds":[{"name":"A","n":1},{"name":"B","n":2,"done":true},{"name":"C","n":0,"split":{"id":"s"}}],"activeBed":0}"#,
        )
        .ok()
        .unwrap()
    }

    #[test]
    fn other_beds_shifted_in_their_colour_split_beds_without_shapes() {
        let p = proj();
        let (segs, beds) = others_look(&p, false);
        assert_eq!(beds.len(), 2);
        assert_eq!(beds[0].r, [672.0, 0.0, 1272.0, 400.0]);
        assert_eq!(beds[1].r, [1344.0, 0.0, 1944.0, 400.0]);
        // Bett B: ein Rechteck (die Rückseite nicht), grün weil fertig, um 672 nach rechts
        assert!(!segs.is_empty());
        assert!(segs.iter().all(|s| s.rgba == [52, 209, 123, 115] && s.a[0] >= 672.0 && s.a[0] <= 672.0 + 40.0));
        // aktives Bett geteilt: keine anderen Betten
        let mut q = proj();
        q.set_active(2);
        assert_eq!(others_look(&q, false).1.len(), 0);
        // nur ein Bett: nichts
        assert!(others_look(&Project::empty(), false).0.is_empty());
    }

    #[test]
    fn remembered_lines_match_and_follow_edits_on_the_active_bed() {
        let mut p = proj();
        p.set_active(2);
        p.set_active(0);
        let mut memo = Vec::new();
        let same = |a: &[Seg], b: &[Seg]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.a == y.a && x.b == y.b && x.rgba == y.rgba);
        assert!(same(&others_cached(&p, false, &mut memo).0, &others_look(&p, false).0));
        // switch: bed A becomes an other bed, B is active now
        p.set_active(1);
        assert!(same(&others_cached(&p, false, &mut memo).0, &others_look(&p, false).0));
        // edit B in place, switch back: B's lines must show the edit, not the remembered ones
        for s in p.shapes_mut() {
            crate::shapes::translate_shape(s, 5.0, 0.0);
        }
        p.set_active(0);
        let (got, _) = others_cached(&p, false, &mut memo);
        assert!(same(&got, &others_look(&p, false).0));
        assert!(got.iter().any(|g| g.a[0] >= 672.0 + 10.0 - 1e-3));
    }

    #[test]
    fn label_texts_exist() {
        for (lang, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(lang);
            for k in ["bed.part1", "bed.parts", "bed.moved", "bed.name"] {
                assert!(tx.has(k), "{lang}: {k}");
            }
        }
    }

    #[test]
    fn long_bed_names_are_cut_to_the_longest_start_that_fits() {
        // every character 1 wide, "…" too
        let fits = |n: usize| move |t: &str| t.chars().count() <= n;
        assert_eq!(shorten("Kitchen shelf", fits(20)), "Kitchen shelf");
        assert_eq!(shorten("Kitchen shelf", fits(8)), "Kitchen…");
        assert_eq!(shorten("Kitchen shelf", fits(9)), "Kitchen…");
        assert_eq!(shorten("Kitchen shelf", fits(10)), "Kitchen s…");
        assert_eq!(shorten("Kitchen shelf", fits(2)), "K…");
        assert_eq!(shorten("Kitchen shelf", fits(1)), "");
        assert_eq!(shorten("Öl über Äste", fits(5)), "Öl ü…");
    }
}
