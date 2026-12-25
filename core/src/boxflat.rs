//! BAUKÄSTEN – Fächer, die man selbst einteilt (Rechnung ohne Fenster, zu boxgen.rs):
//! - liegender Baukasten („kitflat“): Kiste, von oben eingeteilt. Trennwände fest oder als loser Einsatz, je Fach ein
//!   Einsatz zum Herausnehmen (mit eigenen Fächern und eigenem Deckel) oder nur ein Deckel, fünf Arten Kistendeckel,
//!   darunter auf Wunsch Schubladen (das ist dann der stehende Baukasten aus boxgen.rs mit dieser Kiste als Aufsatz)
//! - stehender Baukasten („kit“): zusammengelegte Fächer, eigene Fächer je Schublade
//! - Füße aus den Wänden: die vier Wände reichen unter den Boden, dazwischen ein Ausschnitt
use crate::boxgen::{
    cell_centres, cell_sizes, cell_walls, even_cells, find, fracs, hole_free, ins_parts, ins_space, insert_axis, kit_cell, kit_grid, lift_grip, lift_in, outer_size, p, panel, profile, raw_panels, rect, room_box,
    slot, top_box, type_of, circle, BoxOptions, CellPlan, CellWalls, LiftGrip, Panel, Place, Pt2, Seg, WallOpts, BASE_KINDS, DUO_RAIL, INS_AIR,
};
use crate::gcodesim::{mn, mx};
use crate::jsmath::js_round;
use serde::Deserialize;
use std::f64::consts::PI;

/// Deckel des liegenden Baukastens: offen, zum Abheben, zum Klappen, zwei Klappdeckel, zum Schieben
pub const FLAT_LIDS: [&str; 5] = ["none", "lift", "hinge", "duo", "slide"];
/// was in einem Fach sein kann: offen, Einsatz, Einsatz mit Deckel, nur ein Deckel
pub const FILLS: [&str; 4] = ["o", "t", "l", "c"];
/// Form des Ausschnitts zwischen den Füßen
pub const CUTS: [&str; 4] = ["step", "round", "bevel", "arch"];

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FlatOpts {
    /// eins von `FLAT_LIDS`
    pub lid: String,
    /// Trennwände stecken fest in den Kistenwänden (sonst loser Einsatz; geht nicht bei „duo“ und „slide“)
    pub fixed: bool,
    /// Höhe des Teils mit Schubladen darunter (außen, mm), 0 = keiner
    pub under: f64,
    /// Inhalt der Fächer, „2.1:l3x2“ = Fach in Spalte 2, Reihe 1 (von vorne): Einsatz mit Deckel, 3 × 2 Fächer darin
    pub fill: String,
}
impl Default for FlatOpts {
    fn default() -> Self {
        FlatOpts { lid: "none".into(), fixed: true, under: 0.0, fill: String::new() }
    }
}

/// Kistenart in boxgen.rs zu einem Deckel
pub fn lid_kind(lid: &str) -> &'static str {
    match lid {
        "lift" => "lidbox",
        "hinge" => "hingetop",
        "duo" => DUO_RAIL,
        "slide" => "slide",
        _ => "open",
    }
}

// ------------------------------------------------------------------ Fächer und Notizen dazu

/// ein Fach (oder mehrere, zwischen denen Wände fehlen): Spalten und Reihen von … bis
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub c0: usize,
    pub c1: usize,
    pub r0: usize,
    pub r1: usize,
    /// ein ganzes Rechteck ohne Wände darin
    pub rect: bool,
    /// erstes Fach (Spalte, Reihe): daran hängt die Notiz. Beim Rechteck c0, r0; bei einem L kann dort ein anderes Fach liegen
    pub first: [usize; 2],
}

/// Fächer nach dem Weglassen von Wänden, in der Reihenfolge ihres ersten Fachs (Reihe für Reihe)
pub fn regions(w: &CellWalls) -> Vec<Region> {
    joined(w)
        .into_iter()
        .map(|own| {
            let all = |axis: usize| own.iter().map(move |c| c[axis]);
            let (c0, c1, r0, r1) = (all(0).min().unwrap_or(0), all(0).max().unwrap_or(0), all(1).min().unwrap_or(0), all(1).max().unwrap_or(0));
            let inside = (r0..=r1).any(|r| (c0..c1).any(|c| w.v[c][r])) || (c0..=c1).any(|c| (r0..r1).any(|r| w.h[r][c]));
            Region { c0, c1, r0, r1, rect: !inside && own.len() == (c1 + 1 - c0) * (r1 + 1 - r0), first: own[0] }
        })
        .collect()
}
/// die einzelnen Fächer (Spalte, Reihe) jedes Fachs von `regions`, in derselben Reihenfolge
pub fn joined(w: &CellWalls) -> Vec<Vec<[usize; 2]>> {
    let (cols, rows) = (w.v.len() + 1, w.h.len() + 1);
    let mut seen = vec![false; cols * rows];
    let mut out = vec![];
    for start in 0..cols * rows {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut todo = vec![start];
        let mut own = vec![];
        while let Some(i) = todo.pop() {
            own.push(i);
            let (c, r) = (i % cols, i / cols);
            let mut go = |open: bool, j: usize| {
                if open && !seen[j] {
                    seen[j] = true;
                    todo.push(j);
                }
            };
            if c + 1 < cols {
                go(!w.v[c][r], i + 1);
            }
            if c > 0 {
                go(!w.v[c - 1][r], i - 1);
            }
            if r + 1 < rows {
                go(!w.h[r][c], i + cols);
            }
            if r > 0 {
                go(!w.h[r - 1][c], i - cols);
            }
        }
        own.sort_unstable();
        out.push(own.into_iter().map(|i| [i % cols, i / cols]).collect());
    }
    out
}

/// Notiz zu einem Fach: „2.1:l3x2 1.1:t“ → für Spalte 2, Reihe 1 „l3x2“ (Zählung ab 1)
pub fn note(s: &str, col: usize, row: usize) -> Option<&str> {
    let want = format!("{}.{}:", col + 1, row + 1);
    s.split_whitespace().find_map(|t| t.strip_prefix(want.as_str()))
}
/// Notiz setzen (`None` = weg)
pub fn set_note(s: &mut String, col: usize, row: usize, to: Option<&str>) {
    let want = format!("{}.{}:", col + 1, row + 1);
    let mut all: Vec<String> = s.split_whitespace().filter(|t| !t.starts_with(&want)).map(String::from).collect();
    all.extend(to.map(|v| format!("{want}{v}")));
    *s = all.join(" ");
}
/// „3x2“ → (3, 2), je 1 … `most`; fehlt etwas: 1
pub fn grid_of(s: &str, most: usize) -> (usize, usize) {
    let (a, b) = s.split_once('x').unwrap_or((s, "1"));
    let n = |v: &str| v.parse::<usize>().unwrap_or(1).clamp(1, most);
    (n(a), n(b))
}

// ------------------------------------------------------------------ stehender Baukasten

/// ein Fach des stehenden Baukastens: Spalten von links, Reihen von unten; `kind` wie `kit_cell`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KitCell {
    pub at: Region,
    pub kind: char,
}

/// weggelassene Wandstücke, Reihen von unten gezählt (gespeichert werden sie von oben, wie die Fächer)
fn from_below(off: &str, rows: usize) -> String {
    off.split_whitespace()
        .filter_map(|t| {
            let (a, b) = t.get(1..)?.split_once('.')?;
            let (a, b) = (a.parse::<usize>().ok()?, b.parse::<usize>().ok()?);
            match t.as_bytes()[0] {
                b'v' if (1..=rows).contains(&b) => Some(format!("v{a}.{}", rows + 1 - b)),
                b'h' if (1..rows).contains(&a) => Some(format!("h{}.{b}", rows - a)),
                _ => None,
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
/// für die Bretter in boxgen.rs: `None`, wenn alle Wände stehen
pub fn kit_off(o: &BoxOptions) -> Option<WallOpts> {
    let (rows, _) = kit_grid(o);
    let off = from_below(o.merge.as_deref().unwrap_or(""), rows);
    (!off.is_empty()).then_some(WallOpts { x: vec![], y: vec![], off })
}
/// Fächer, unterste Reihe zuerst. Kein ganzes Rechteck: das Fach bleibt offen
pub fn kit_cells(o: &BoxOptions) -> Vec<KitCell> {
    let (rows, cols) = kit_grid(o);
    let walls = cell_walls(&kit_off(o).map_or(String::new(), |w| w.off), cols, rows);
    regions(&walls).into_iter().map(|at| KitCell { at, kind: if at.rect { kit_cell(o, rows - 1 - at.r1, at.c0) } else { 'o' } }).collect()
}
/// Fächer in der Schublade dieses Fachs, wenn eigene gewählt sind
pub fn own_div(o: &BoxOptions, c: &KitCell) -> Option<(usize, usize)> {
    let (rows, _) = kit_grid(o);
    note(o.dr_div.as_deref()?, c.at.c0, rows - 1 - c.at.r1).map(|n| grid_of(n, 6))
}
/// der stehende Baukasten in diesen Einstellungen: er selbst oder der Teil mit Schubladen unter der liegenden Kiste
pub fn kit_part(o: &BoxOptions) -> Option<BoxOptions> {
    match type_of(o).as_str() {
        "kit" => Some(o.clone()),
        "kitflat" => (flat_under(o) > 0.0).then(|| flat_kit(o)),
        _ => None,
    }
}
/// Plan von vorne für das Fenster: Innenmaß, Mitten der Wände (Bretter von unten), was steht
pub fn kit_plan(o: &BoxOptions) -> Option<CellPlan> {
    let k = kit_part(o)?;
    let t = mx(0.1, o.t);
    let (w, _, h) = outer_size(&k);
    let (rows, cols) = kit_grid(&k);
    let (wi, hi) = (w - 2.0 * t, h - 2.0 * t);
    let below = k.rowsz.clone().map(|mut v| {
        v.reverse();
        v
    });
    let axis = |l: f64, n: usize, share: Option<&[f64]>| -> Vec<f64> {
        match fracs(share, n) {
            Some(f) => f[1..n].iter().map(|k| l * k).collect(),
            None => (1..n).map(|i| l * i as f64 / n as f64).collect(),
        }
    };
    let walls = cell_walls(&kit_off(&k).map_or(String::new(), |w| w.off), cols, rows);
    (wi > 0.0 && hi > 0.0).then(|| CellPlan { w: wi, d: hi, t, xs: axis(wi, cols, k.colsz.as_deref()), ys: axis(hi, rows, below.as_deref()), walls, fit: [true, true], fixed: true })
}

// ------------------------------------------------------------------ liegender Baukasten

/// Höhe des Teils mit Schubladen, 0 = keiner
pub fn flat_under(o: &BoxOptions) -> f64 {
    o.flat.as_ref().map_or(0.0, |f| f.under).max(0.0).min(1e6)
}
fn flat_lid(o: &BoxOptions) -> String {
    o.flat.as_ref().map_or("none".into(), |f| f.lid.clone())
}
/// Außenmaße: „innen“ heißt der freie Raum der oberen Kiste
pub(crate) fn flat_size(o: &BoxOptions, t: f64) -> (f64, f64, f64) {
    let more = match lid_kind(&flat_lid(o)) {
        "lidbox" => 2.0 * t,
        "hingetop" | DUO_RAIL => 3.0 * t,
        "slide" => 4.0 * t + 0.3,
        _ => t,
    };
    let under = flat_under(o);
    (o.w + 2.0 * t, o.d + 2.0 * t, o.h + more + if under > 0.0 { under - t } else { 0.0 })
}
/// der Teil mit Schubladen, die liegende Kiste ist sein Aufsatz
fn flat_kit(o: &BoxOptions) -> BoxOptions {
    let (w, d, h) = outer_size(o);
    let (under, lid) = (flat_under(o), flat_lid(o));
    BoxOptions { kind: Some("kit".into()), lid: false, inner: false, w, d, h: under, top: Some(if lid == "none" { "open".into() } else { lid }), toph: Some(h - under), hang: None, stack: None, flat: Some(o.flat.clone().unwrap_or_default()), ..o.clone() }
}
/// die obere Kiste mit den Fächern; None: zu niedrig für ihren Deckel
pub(crate) fn flat_upper(o: &BoxOptions) -> Option<BoxOptions> {
    let (w, d, h) = outer_size(o);
    if flat_under(o) > 0.0 {
        return top_box(&flat_kit(o), w, d);
    }
    Some(BoxOptions { kind: Some(lid_kind(&flat_lid(o)).into()), lid: false, inner: false, w, d, h, hang: None, top: None, rowsz: None, colsz: None, flat: Some(o.flat.clone().unwrap_or_default()), ..o.clone() })
}
pub(crate) fn flat_panels(o: &BoxOptions) -> Vec<Panel> {
    match flat_upper(o) {
        Some(_) if flat_under(o) > 0.0 => raw_panels(&flat_kit(o)),
        Some(up) => raw_panels(&up),
        None => vec![],
    }
}

/// feste Trennwände: ihre Höhe über dem Boden. None: keine gewählt, bei diesem Deckel nicht möglich oder zu niedrig
pub(crate) fn fixed_h(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Option<f64> {
    let f = o.flat.as_ref()?;
    // neben dem Tablett und beim Schiebe- und Doppeldeckel stehen innen Leisten an den Seiten: dort kommt keine Wand durch
    if !f.fixed || !matches!(ty, "open" | "lidbox" | "hingetop") || ins_parts(o) == (1, 1) || lift_in(o, ty, w, d, h, t).is_some() {
        return None;
    }
    wall_h(o, ty, w, d, h, t)
}
/// Höhe der Trennwände und damit der Fächer: bis unter den Deckel oder wie gewünscht
fn wall_h(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Option<f64> {
    let room = ins_space(o, ty, w, d, h, t)?.room - if ty == "open" && o.flat.as_ref().is_some_and(|f| f.fixed) { 0.0 } else { 0.5 };
    let hh = o.ins_h.filter(|v| *v > 0.0).map_or(room, |v| mn(v, room));
    (hh >= 3.0 * t).then_some(hh)
}

/// Einteilung der oberen Kiste: Plan, seine linke vordere Ecke in der Kiste und die Höhe der Fächer
struct Grid {
    plan: CellPlan,
    at: [f64; 2],
    h: f64,
    /// loser Einsatz mit Fächern in nur einer Richtung: hier stehen Stege, dazwischen ist frei (sonst das ganze Maß)
    free: [[f64; 2]; 2],
}
fn grid(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Option<Grid> {
    o.flat.as_ref()?;
    let sp = ins_space(o, ty, w, d, h, t)?;
    let hh = wall_h(o, ty, w, d, h, t)?;
    let (cols, rows) = ins_parts(o);
    let own = o.walls.clone().unwrap_or_default();
    let (pw, pd) = (w - 2.0 * t - 2.0 * sp.side, sp.di);
    let fixed = fixed_h(o, ty, w, d, h, t).is_some();
    let axis = |l: f64, len: f64, n: usize, mm: &Vec<f64>| -> (Vec<f64>, bool, [f64; 2]) {
        if fixed || (cols < 2 && rows < 2) {
            return match cell_sizes(l, t, n, mm) {
                Some(v) => (cell_centres(&v, t), true, [0.0, l]),
                None => ((1..n).map(|i| l * i as f64 / n as f64).collect(), n < 2 || !mm.iter().take(n).any(|v| *v > 0.0), [0.0, l]),
            };
        }
        let (c, fit) = insert_axis(l, len, n, t, Some(mm));
        let c: Vec<f64> = c.iter().map(|x| x + INS_AIR).collect();
        if n > 1 { (c, fit, [0.0, l]) } else { (vec![], fit, [c[0] + t / 2.0, c[1] - t / 2.0]) }
    };
    let ((xs, fx, ax), (ys, fy, ay)) = (axis(pw, sp.lx, cols, &own.x), axis(pd, sp.ly, rows, &own.y));
    let walls = cell_walls(&own.off, cols, rows);
    Some(Grid { plan: CellPlan { w: pw, d: pd, t, xs, ys, walls, fit: [fx, fy], fixed }, at: [t + sp.side, t], h: hh, free: [ax, ay] })
}
impl Grid {
    /// freie Fläche eines Fachs in der Kiste: x von … bis, y von … bis
    fn clear(&self, r: &Region) -> [f64; 4] {
        let t = self.plan.t;
        let span = |c: &[f64], a: usize, b: usize, free: [f64; 2]| [if a == 0 { free[0] } else { c[a - 1] + t / 2.0 }, if b == c.len() { free[1] } else { c[b] - t / 2.0 }];
        let (x, y) = (span(&self.plan.xs, r.c0, r.c1, self.free[0]), span(&self.plan.ys, r.r0, r.r1, self.free[1]));
        [self.at[0] + x[0], self.at[0] + x[1], self.at[1] + y[0], self.at[1] + y[1]]
    }
}
fn upper_grid(o: &BoxOptions) -> Option<Grid> {
    let b = room_box(o)?;
    let (w, d, h) = outer_size(&b);
    grid(&b, &type_of(&b), w, d, h, mx(0.1, o.t))
}
/// Plan von oben für das Fenster
pub(crate) fn flat_plan(o: &BoxOptions) -> Option<CellPlan> {
    upper_grid(o).map(|g| g.plan)
}

/// ein gefülltes Fach
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    pub at: Region,
    /// aus `FILLS`
    pub kind: char,
    /// freie Fläche des Fachs
    clear: [f64; 4],
    /// Einsatz außen: Breite, Tiefe, Höhe (nur Deckel: Höhe darunter)
    pub size: [f64; 3],
    /// eigene Fächer des Einsatzes und ihr Innenmaß
    pub cols: usize,
    pub rows: usize,
    pub cell: [f64; 2],
}
/// alle gefüllten Fächer und die, in die das Gewünschte nicht passt
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FillPlan {
    pub fills: Vec<Fill>,
    pub skipped: Vec<Region>,
}
pub fn fill_plan(o: &BoxOptions) -> FillPlan {
    let t = mx(0.1, o.t);
    let Some(b) = room_box(o) else { return FillPlan::default() };
    let (w, d, h) = outer_size(&b);
    fill_in(&b, &type_of(&b), w, d, h, t)
}
fn fill_in(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> FillPlan {
    let mut out = FillPlan::default();
    let Some(want) = o.flat.as_ref().map(|f| f.fill.as_str()).filter(|f| !f.trim().is_empty()) else { return out };
    let Some(g) = grid(o, ty, w, d, h, t) else { return out };
    for at in regions(&g.plan.walls) {
        let Some(n) = note(want, at.first[0], at.first[1]) else { continue };
        let kind = n.chars().next().unwrap_or('o');
        if !matches!(kind, 't' | 'l' | 'c') {
            continue;
        }
        let clear = g.clear(&at);
        let (fw, fd) = (clear[1] - clear[0] - 2.0 * INS_AIR, clear[3] - clear[2] - 2.0 * INS_AIR);
        let fh = if kind == 't' { g.h } else { g.h - t };
        let (cols, rows) = if kind == 'c' { (1, 1) } else { grid_of(&n[1..], 8) };
        let cell = [(fw - (cols + 1) as f64 * t) / cols as f64, (fd - (rows + 1) as f64 * t) / rows as f64];
        let fits = at.rect && mn(fw, fd) >= mx(20.0, 6.0 * t) && fh >= mx(10.0, 4.0 * t) && (kind == 'c' || mn(cell[0], cell[1]) >= mx(6.0, 2.0 * t));
        if fits {
            out.fills.push(Fill { at, kind, clear, size: [fw, fd, fh], cols, rows, cell });
        } else {
            out.skipped.push(at);
        }
    }
    out
}

/// Platten in den Fächern: Einsätze zum Herausnehmen, ihre Deckel (liegen auf dem Einsatz, bündig mit den Trennwänden)
/// und Deckel für Fächer ohne Einsatz (liegen auf zwei Leisten, die auf dem Boden stehen)
pub(crate) fn fill_panels(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Vec<Panel> {
    let mut out = vec![];
    for f in fill_in(o, ty, w, d, h, t).fills {
        let [fw, fd, fh] = f.size;
        let at = [f.clear[0] + INS_AIR, f.clear[2] + INS_AIR, t];
        if f.kind != 'c' {
            out.extend(inner_box(o, &f, t).into_iter().map(|pn| Panel { at: pn.at.map(|a| Place { o: [a.o[0] + at[0], a.o[1] + at[1], a.o[2] + at[2]], ..a }), ..pn }));
        } else {
            // Leisten an den beiden längeren Seiten: so muss der Deckel nur den kurzen Weg tragen
            let (cw, cd) = (f.clear[1] - f.clear[0], f.clear[3] - f.clear[2]);
            let (x0, y0) = (f.clear[0], f.clear[2]);
            if cd >= cw {
                for x in [x0, f.clear[1] - t] {
                    out.push(Panel { at: Some(crate::boxgen::along(x, y0 + 0.25, t)), ..panel("itRail", cd - 0.5, fh, rect(0.0, 0.0, cd - 0.5, fh)) });
                }
            } else {
                for y in [y0, f.clear[3] - t] {
                    out.push(Panel { at: Some(crate::boxgen::across(x0 + 0.25, y, t)), ..panel("itRail", cw - 0.5, fh, rect(0.0, 0.0, cw - 0.5, fh)) });
                }
            }
        }
        if f.kind != 't' {
            let r = (mn(fw, fd) / 4.0).clamp(6.0, 10.0);
            let mut lid = panel("itLid", fw, fd, rect(0.0, 0.0, fw, fd));
            lid.holes = Some(vec![circle(fw / 2.0, fd / 2.0, r, 48)]);
            lid.at = Some(crate::boxgen::flat(at[0], at[1], t + fh));
            out.push(lid);
        }
    }
    out
}

/// Einsatz als kleine offene Kiste mit gleich großen Fächern, dazu Grifflöcher: in der mittleren Trennwand, sonst in zwei
/// gegenüberliegenden Wänden (dort hakt man mit den Fingerspitzen ein)
fn inner_box(o: &BoxOptions, f: &Fill, t: f64) -> Vec<Panel> {
    let [w, d, h] = f.size;
    let none = BoxOptions { lift: None, flat: None, walls: None, ins_cols: None, ins_rows: None, rack: None, side_grip: None, lock: None, card_on: None, stack: None, hang: None, base: None, ..o.clone() };
    let mut ps = raw_panels(&BoxOptions {
        inner: false,
        lid: false,
        w,
        d,
        h,
        kind: Some("tray".into()),
        nx: Some((f.rows - 1) as f64),
        ny: Some((f.cols - 1) as f64),
        colsz: even_cells(f.cols, f.cell[0], t),
        rowsz: even_cells(f.rows, f.cell[1], t),
        ..none
    });
    let grip: Option<LiftGrip> = lift_grip(f.cols, f.rows, f.cell, h - t, t);
    if let Some(g) = &grip {
        let wide = if g.across { f.cell[0] } else { f.cell[1] };
        for (_, pn) in ps.iter_mut().filter(|p| p.name == if g.across { "divX" } else { "divY" }).enumerate().filter(|(i, _)| g.walls.contains(i)) {
            let mid = |i: usize| t + i as f64 * (wide + t) + wide / 2.0;
            pn.holes = Some(g.cells.iter().map(|&i| slot(mid(i), h - t - mx(7.0, 2.0 * t) - g.h / 2.0, g.len, g.h)).collect());
        }
    } else {
        let pairs = if w >= d { [["front", "back"], ["left", "right"]] } else { [["left", "right"], ["front", "back"]] };
        let hh = 12.0;
        let web = mx(5.0, t);
        let y1 = h - web;
        for pair in pairs {
            let len = mn(32.0, find(&mut ps, pair[0]).w - 2.0 * (t + 7.0));
            let free = |pn: &Panel| hole_free(pn, [pn.w / 2.0 - len / 2.0 - 1.0, pn.w / 2.0 + len / 2.0 + 1.0, y1 - hh - 1.0, y1 + 1.0]);
            if len >= 18.0 && y1 - hh >= 2.0 * t + 2.0 && pair.iter().all(|n| free(find(&mut ps, n))) {
                for n in pair {
                    let pn = find(&mut ps, n);
                    let hole = slot(pn.w / 2.0, y1 - hh / 2.0, len, hh);
                    pn.holes.get_or_insert_with(Vec::new).push(hole);
                }
                break;
            }
        }
    }
    let name = |n: &str| match n {
        "bottom" => "itBottom",
        "front" | "back" => "itEnd",
        "left" | "right" => "itSide",
        _ => "itDiv",
    };
    ps.into_iter().map(|pn| Panel { name: name(&pn.name).into(), ..pn }).collect()
}

// ------------------------------------------------------------------ Füße aus den Wänden

/// Unterkante zwischen zwei Füßen von x = a bis b, Höhe `h`: eckig, mit runden Ecken, abgeschrägt oder als Bogen
pub(crate) fn foot_cut(kind: &str, a: f64, b: f64, h: f64) -> Vec<Pt2> {
    let half = (b - a) / 2.0;
    match kind {
        "round" => {
            let r = mn(mn(h, 12.0), half * 0.8);
            let n = 12;
            let arc = |cx: f64, from: f64| (0..=n).map(move |k| from - PI / 2.0 * k as f64 / n as f64).map(move |w| p(cx + r * w.cos(), h - r + r * w.sin()));
            let mut v = vec![p(a, 0.0)];
            v.extend(arc(a + r, PI));
            v.extend(arc(b - r, PI / 2.0));
            v.push(p(b, 0.0));
            v.dedup_by(|x, y| (x.x - y.x).abs() < 1e-9 && (x.y - y.y).abs() < 1e-9);
            v
        }
        "bevel" => {
            let s = mn(h, half * 0.8);
            vec![p(a, 0.0), p(a + s, h), p(b - s, h), p(b, 0.0)]
        }
        "arch" => {
            // halbe Ellipse; so viele Punkte, dass auch lange Wände rund wirken
            let n = ((b - a) / 4.0).clamp(24.0, 160.0) as usize;
            (0..=n).map(|k| PI - PI * k as f64 / n as f64).map(|w| p(a + half + half * w.cos(), h * w.sin().max(0.0))).collect()
        }
        _ => vec![p(a, 0.0), p(a, h), p(b, h), p(b, 0.0)],
    }
}

/// kann diese Kiste Füße aus ihren eigenen Wänden bekommen? (vier Wände auf einem Boden)
pub fn wall_feet_ok(o: &BoxOptions) -> bool {
    let ty = type_of(o);
    BASE_KINDS.contains(&ty.as_str()) || (ty == "kitflat" && flat_under(o) <= 0.0)
}
/// die vier Wände nach unten verlängern (`base` = „walls“, Höhe `baseh`): die Zinken des Bodens stecken dann in Löchern
/// statt in Lücken, darunter bleiben an den Ecken Füße stehen. Vorder- und Rückwand reichen bis außen, die Seiten stoßen
/// dazwischen stumpf an
pub(crate) fn wall_feet(ps: &mut [Panel], o: &BoxOptions) {
    let t = mx(0.1, o.t);
    let bh = o.baseh.unwrap_or(15.0);
    if o.base.as_deref() != Some("walls") || !wall_feet_ok(o) || !bh.is_finite() || bh < mx(2.0 * t, 5.0) {
        return;
    }
    let f = mx(t, o.finger);
    let (w, d, _) = outer_size(o);
    let cut = o.base_cut.as_deref().unwrap_or("round");
    for (name, l, long) in [("front", w, true), ("back", w, true), ("left", d, false), ("right", d, false)] {
        let Some(pn) = ps.iter_mut().find(|q| q.name == name && q.at.is_some_and(|a| a.o[2].abs() < 1e-6)) else { continue };
        let segs: Vec<Seg> = profile(l, t, f, long, !long, true);
        let last = segs.len() - 1;
        // die untere Kante läuft links los, bis es an der rechten Kante hoch geht
        let Some(k) = pn.pts.iter().position(|q| q.y > t + 1e-9) else { continue };
        let (x0, x1) = if long { (0.0, l) } else { (t, l - t) };
        let fw = (x1 - x0) * 0.18;
        let fw = fw.clamp(mx(3.0 * t, 12.0), mx(40.0, 3.0 * t));
        // über dem Ausschnitt bleibt ein Steg unter dem Boden
        let ch = bh - mx(mn(t, 6.0), bh * 0.3);
        let mut v: Vec<Pt2> = vec![];
        if !segs[0].out {
            v.extend([p(x0, t), p(segs[0].b, t), p(segs[0].b, 0.0), p(x0, 0.0)]);
        }
        v.push(p(x0, -bh));
        if x1 - x0 - 2.0 * fw >= mx(10.0, 2.0 * t) && ch >= 2.0 {
            v.extend(foot_cut(cut, x0 + fw, x1 - fw, ch).into_iter().map(|q| p(q.x, q.y - bh)));
        }
        v.push(p(x1, -bh));
        if !segs[last].out {
            v.extend([p(x1, 0.0), p(segs[last].a, 0.0), p(segs[last].a, t), p(x1, t)]);
        }
        v.extend(pn.pts[k..].iter().copied());
        let holes = pn.holes.get_or_insert_with(Vec::new);
        holes.extend(segs[1..last].iter().filter(|g| !g.out).map(|g| rect(g.a, 0.0, g.b, t)));
        for q in v.iter_mut().chain(holes.iter_mut().flatten()) {
            q.y += bh;
        }
        if holes.is_empty() {
            pn.holes = None;
        }
        pn.pts = v;
        pn.h += bh;
        for m in pn.lines.iter_mut().flatten().flatten() {
            m.y += bh;
        }
        if let Some(a) = pn.at.as_mut() {
            a.o[2] -= bh;
        }
    }
}

/// Zahl aus einem Feld auf ganze 1 … `most`
pub fn count(v: f64, most: usize) -> usize {
    if v.is_finite() { js_round(v).clamp(1.0, most as f64) as usize } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boxgen::tests::{owners_at, pinched};
    use crate::boxgen::{box_panels, hinge_axis, side_grip_plan};
    use serde_json::json;

    fn names(ps: &[Panel], own: &[usize]) -> Vec<String> {
        own.iter().map(|&i| ps[i].name.clone()).collect()
    }
    fn count(ps: &[Panel], n: &str) -> usize {
        ps.iter().filter(|p| p.name == n).count()
    }
    fn steps(a: f64, b: f64, k: usize) -> impl Iterator<Item = f64> {
        (0..k).map(move |i| a + (b - a) * (i as f64 + 0.37) / k as f64)
    }
    /// no two plates in the same place, looked at in k points per direction
    fn no_overlap(tag: &str, ps: &[Panel], [w, d, z0, z1]: [f64; 4], t: f64, k: [usize; 3]) {
        for z in steps(z0, z1, k[2]) {
            for y in steps(0.0, d, k[1]) {
                for x in steps(0.0, w, k[0]) {
                    let own = owners_at(ps, [x, y, z], t);
                    assert!(own.len() <= 1, "{tag}: {:?} share {x:.2} {y:.2} {z:.2}", names(ps, &own));
                }
            }
        }
    }
    fn clean(tag: &str, ps: &[Panel]) {
        for pn in ps {
            assert!(pinched(&pn.pts).is_none(), "{tag}: {} hangs on a point {:?}", pn.name, pinched(&pn.pts));
            assert!(pn.pts.iter().all(|q| q.x.is_finite() && q.y.is_finite() && q.x > -1e-6 && q.y > -1e-6 && q.x < pn.w + 1e-6 && (q.y < pn.h + 1e-6 || matches!(pn.name.as_str(), "kitFoot" | "kitPlinth"))), "{tag}: {} leaves its plate", pn.name);
            for h in pn.holes.iter().flatten() {
                assert!(h.iter().all(|q| q.x > 0.4 && q.y > 0.4 && q.x < pn.w - 0.4 && q.y < pn.h - 0.4), "{tag}: a hole in {} reaches the edge", pn.name);
            }
        }
    }
    fn flat(over: serde_json::Value) -> BoxOptions {
        let mut o = json!({ "w": 240, "d": 160, "h": 80, "inner": false, "t": 3, "finger": 10, "lid": false, "kerf": 0, "type": "kitflat", "insCols": 3, "insRows": 2, "rows": 1, "cols": 2, "cells": "dd",
            "flat": { "lid": "none", "fixed": true, "under": 0, "fill": "" } });
        for (k, v) in over.as_object().unwrap() {
            match (k.as_str(), v) {
                ("flat", serde_json::Value::Object(m)) => m.iter().for_each(|(k, v)| o["flat"][k] = v.clone()),
                _ => o[k] = v.clone(),
            }
        }
        serde_json::from_value(o).unwrap()
    }

    #[test]
    fn cells_without_walls_between_are_one() {
        let r = |off: &str| regions(&cell_walls(off, 3, 2));
        assert_eq!(r("").len(), 6);
        assert!(r("").iter().all(|a| a.rect && a.c0 == a.c1 && a.r0 == a.r1));
        // columns 1 and 2 of the front row
        assert_eq!(r("v1.1")[0], Region { c0: 0, c1: 1, r0: 0, r1: 0, rect: true, first: [0, 0] });
        assert_eq!(r("v1.1").len(), 5);
        // an L is no rectangle
        let l = r("v1.1 h1.1");
        assert_eq!((l.len(), l[0]), (4, Region { c0: 0, c1: 1, r0: 0, r1: 1, rect: false, first: [0, 0] }));
        // an L around the front left cell: both begin at column 1, row 1, but the note belongs to only one of them
        let l = r("h1.2 v1.2");
        assert_eq!((l.len(), l[0].first, l[1].first, (l[1].c0, l[1].r0)), (4, [0, 0], [1, 0], (0, 0)));
        assert_eq!(joined(&cell_walls("h1.2 v1.2", 3, 2))[1], [[1, 0], [0, 1], [1, 1]]);
        let o = flat(json!({ "walls": { "off": "h1.2 v1.2" }, "flat": { "fill": "1.1:c" } }));
        assert_eq!((fill_plan(&o).fills.len(), fill_plan(&o).skipped.len()), (1, 0));
        // notes at a cell
        let mut n = String::new();
        set_note(&mut n, 1, 0, Some("l3x2"));
        set_note(&mut n, 0, 1, Some("t"));
        assert_eq!((note(&n, 1, 0), note(&n, 0, 1), note(&n, 0, 0)), (Some("l3x2"), Some("t"), None));
        set_note(&mut n, 1, 0, Some("c"));
        assert_eq!(note(&n, 1, 0), Some("c"));
        set_note(&mut n, 1, 0, None);
        assert_eq!(n, "1.2:t");
        assert_eq!((grid_of("3x2", 8), grid_of("", 8), grid_of("99x0", 8), grid_of("2", 8)), ((3, 2), (1, 1), (8, 1), (2, 1)));
    }

    /// every lid, dividers fixed or loose, with and without drawers beneath: no two plates in one place, no corner on a
    /// point, and every lid really there
    #[test]
    fn lying_kit_fits_together() {
        std::thread::scope(|s| {
            for (i, lid) in FLAT_LIDS.into_iter().enumerate() {
                s.spawn(move || {
                    for fixed in [true, false] {
                        for under in [0.0, 60.0] {
                            let tag = format!("{lid} fixed {fixed} under {under}");
                            let h = 80.0 + under + if i > 1 { 20.0 } else { 0.0 };
                            let o = flat(json!({ "h": h, "flat": { "lid": lid, "fixed": fixed, "under": under, "fill": "1.1:t2x2 2.1:l 3.1:c 1.2:l3x1 2.2:t" } }));
                            let ps = raw_panels(&o);
                            clean(&tag, &ps);
                            let lids = match lid { "lift" => ("lidOuter", 1), "hinge" => ("hingeLid", 1), "duo" => ("hingeLid", 2), "slide" => ("slideLid", 1), _ => ("lidOuter", 0) };
                            assert_eq!(count(&ps, lids.0), lids.1, "{tag}");
                            // the dividers: plugged into the walls, or a loose insert where that does not work
                            let is_fixed = fixed && !matches!(lid, "duo" | "slide");
                            assert_eq!((count(&ps, "divY") + count(&ps, "divX"), count(&ps, "insY") + count(&ps, "insX")), if is_fixed { (3, 0) } else { (0, 3) }, "{tag}");
                            assert_eq!(count(&ps, "drBottom"), if under > 0.0 { 2 } else { 0 }, "{tag}");
                            let f = fill_plan(&o);
                            assert_eq!((f.fills.len(), f.skipped.len()), (5, 0), "{tag}: {f:?}");
                            assert_eq!([count(&ps, "itBottom"), count(&ps, "itLid"), count(&ps, "itRail"), count(&ps, "itDiv")], [4, 3, 2, 4], "{tag}");
                            no_overlap(&tag, &ps, [240.0, 160.0, 0.0, h], 3.0, [97, 71, 61]);
                        }
                    }
                });
            }
        });
    }

    /// an insert or a small lid leaves the box straight up without touching anything (big lid open), and the small lids
    /// end level with the dividers
    #[test]
    fn inserts_come_out_and_lids_lie_flush() {
        for (lid, fixed, t) in [("none", true, 3.0), ("hinge", true, 3.0), ("duo", false, 4.0), ("slide", false, 3.0), ("none", false, 6.0)] {
            let tag = format!("{lid} {fixed} {t}");
            let o = flat(json!({ "w": 260, "d": 180, "h": 100, "t": t, "flat": { "lid": lid, "fixed": fixed, "fill": "1.1:l2x1 2.1:c 3.1:t1x2 3.2:l" } }));
            let ps: Vec<Panel> = raw_panels(&o).into_iter().filter(|p| !matches!(p.name.as_str(), "hingeLid" | "slideLid")).collect();
            assert_eq!(fill_plan(&o).fills.len(), 4, "{tag}");
            let top = |n: &str| ps.iter().filter(|p| p.name.starts_with(n)).map(|p| p.at.unwrap().o[2] + p.h).fold(0.0, f64::max);
            let walls = if fixed { top("div") } else { top("ins") };
            for l in ps.iter().filter(|p| p.name == "itLid") {
                assert!((l.at.unwrap().o[2] + t - walls).abs() < 1e-9, "{tag}: lid at {}, dividers to {walls}", l.at.unwrap().o[2] + t);
                assert_eq!(l.holes.as_ref().unwrap().len(), 1);
            }
            let (moving, rest): (Vec<Panel>, Vec<Panel>) = ps.into_iter().partition(|p| p.name.starts_with("it") && p.name != "itRail");
            // when it is pushed to one side it must still lie on its rails and not fall into the compartment
            assert!(t - 2.0 * INS_AIR >= 1.0, "{tag}");
            for up in [0.0, 13.0, 41.0, 77.0] {
                let now: Vec<Panel> = moving.iter().map(|p| Panel { at: p.at.map(|a| Place { o: [a.o[0], a.o[1], a.o[2] + up], ..a }), ..p.clone() }).chain(rest.iter().cloned()).collect();
                no_overlap(&format!("{tag} up {up}"), &now, [260.0, 180.0, 0.0, 180.0], t, [83, 67, 47]);
            }
        }
    }

    /// only whole rectangles can hold something, and what does not fit is reported instead of cut
    #[test]
    fn odd_or_small_compartments_stay_open() {
        let o = |off: &str, fill: &str| flat(json!({ "walls": { "x": [], "y": [], "off": off }, "flat": { "fill": fill } }));
        // two cells in one: the insert gets the whole width
        let one = fill_plan(&o("v1.1", "1.1:t"));
        assert_eq!(one.fills.len(), 1);
        assert!((one.fills[0].size[0] - ((234.0 / 3.0) * 2.0 - 1.5 - 2.0 * INS_AIR)).abs() < 1e-9, "{:?}", one.fills[0].size);
        // the note of a cell inside the region does nothing
        assert_eq!(fill_plan(&o("v1.1", "2.1:t")), FillPlan::default());
        // an L
        let l = fill_plan(&o("v1.1 h1.1", "1.1:l"));
        assert_eq!((l.fills.len(), l.skipped.len()), (0, 1));
        assert_eq!(count(&raw_panels(&o("v1.1 h1.1", "1.1:l")), "itBottom"), 0);
        // too many cells in the insert
        let small = fill_plan(&flat(json!({ "w": 100, "insCols": 4, "flat": { "fill": "1.1:t8x8 2.1:t" } })));
        assert_eq!(small.skipped.len(), 2, "{small:?}");
        // nonsense in a file changes nothing
        let plain = raw_panels(&o("", ""));
        for bad in ["zz", "1.1", "9.9:t", "1.1:x", "a.b:t", "1.1:"] {
            assert_eq!(raw_panels(&o("", bad)), plain, "{bad}");
        }
    }

    /// the lying box without extras is the plain box with its dividers; the outside size adds up with drawers beneath
    #[test]
    fn lying_kit_sizes() {
        for (lid, more) in [("none", 3.0), ("lift", 6.0), ("hinge", 9.0), ("duo", 9.0), ("slide", 12.3)] {
            let o = flat(json!({ "inner": true, "h": 60, "flat": { "lid": lid } }));
            assert_eq!(outer_size(&o), (246.0, 166.0, 60.0 + more), "{lid}");
            let u = flat(json!({ "inner": true, "h": 60, "flat": { "lid": lid, "under": 50 } }));
            let (_, _, h) = outer_size(&u);
            assert!((h - (60.0 + more + 47.0)).abs() < 1e-9, "{lid} {h}");
            let ps = raw_panels(&u);
            let top = ps.iter().map(|p| { let a = p.at.unwrap(); a.o[2] + (a.u[2] * p.w).max(0.0) + (a.v[2] * p.h).max(0.0) + a.n[2].max(0.0) * 3.0 }).fold(0.0, f64::max);
            // the plate of a lift-off lid lies on top of the walls, as with the box type of its own
            let plate = if lid == "lift" { 3.0 } else { 0.0 };
            assert!((top - plate - h).abs() < 1.0, "{lid}: {top} {h}");
        }
        // too low for its lid: nothing instead of a broken box
        assert!(raw_panels(&flat(json!({ "h": 70, "flat": { "lid": "hinge", "under": 55 } }))).is_empty());
        assert!(side_grip_plan(&flat(json!({ "sideGrip": "hole" }))).is_some());
    }

    /// two hinged lids without a wall in the middle: both turn on their axis without touching anything
    #[test]
    fn both_lids_turn() {
        for t in [3.0, 4.0, 6.0] {
            let (w, d, h) = (240.0, 40.0 * t, 90.0);
            let o = flat(json!({ "w": w, "d": d, "h": h, "t": t, "insCols": 3, "insRows": 1, "flat": { "lid": "duo", "fill": "1.1:l" } }));
            let ps = raw_panels(&o);
            assert_eq!((count(&ps, "hingeLid"), count(&ps, "duoRail")), (2, 2), "t {t}");
            let (rest, lids): (Vec<Panel>, Vec<Panel>) = ps.into_iter().partition(|p| p.name != "hingeLid");
            let gap = hinge_axis(t).2;
            for lid in &lids {
                let a = lid.at.unwrap();
                let front = a.o[1] < d / 2.0 && a.v[1] < 0.0 || a.o[1] + a.v[1] * lid.h < d / 2.0;
                let axis = [if front { t + gap + hinge_axis(t).0 } else { d - t - gap - hinge_axis(t).0 }, h - 1.5 * t];
                for deg in [0.0, 20.0, 45.0, 70.0, 90.0_f64] {
                    let k = if front { deg } else { -deg }.to_radians();
                    let turn = |v: [f64; 3]| [v[0], v[1] * k.cos() - v[2] * k.sin(), v[1] * k.sin() + v[2] * k.cos()];
                    let q = turn([a.o[0], a.o[1] - axis[0], a.o[2] - axis[1]]);
                    let now: Vec<Panel> = rest.iter().cloned().chain([Panel { at: Some(Place { o: [q[0], q[1] + axis[0], q[2] + axis[1]], u: turn(a.u), v: turn(a.v), n: turn(a.n) }), ..lid.clone() }]).collect();
                    no_overlap(&format!("t {t} front {front} {deg}°"), &now, [w, d, 0.0, h + d], t, [61, 89, 83]);
                }
            }
        }
    }

    fn kit(over: serde_json::Value) -> BoxOptions {
        let mut o = json!({ "w": 260, "d": 140, "h": 220, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0, "type": "kit", "rows": 3, "cols": 3, "cells": "ddddddddd" });
        for (k, v) in over.as_object().unwrap() {
            o[k] = v.clone();
        }
        serde_json::from_value(o).unwrap()
    }

    /// merged cells of the standing kit: one wide drawer, a pair of doors, a high open compartment
    #[test]
    fn standing_kit_with_merged_cells() {
        // top row: all three in one; below: column 1 over two rows, the rest single
        let o = kit(json!({ "merge": "v1.1 v2.1 h2.1", "cells": "bddoddddd", "magnet": 5, "lip": 12, "cable": 10 }));
        let cs = kit_cells(&o);
        assert_eq!(cs.len(), 6);
        let big = cs.iter().find(|c| c.kind == 'b').unwrap();
        assert_eq!((big.at.c0, big.at.c1, big.at.r0, big.at.r1), (0, 2, 2, 2));
        let tall = cs.iter().find(|c| c.kind == 'o').unwrap();
        assert_eq!((tall.at.c0, tall.at.c1, tall.at.r0, tall.at.r1), (0, 0, 0, 1));
        let ps = raw_panels(&o);
        clean("merged", &ps);
        assert_eq!([count(&ps, "kitDoor"), count(&ps, "drBottom"), count(&ps, "kitStop"), count(&ps, "kitLip")], [2, 4, 1, 1]);
        no_overlap("merged", &ps, [260.0, 140.0, 0.0, 220.0], 3.0, [131, 71, 113]);
        // the magnets of both doors sit opposite the holes of the stop
        let stop = ps.iter().find(|p| p.name == "kitStop").unwrap();
        let world = |p: &Panel, h: &[Pt2]| {
            let (x, y) = h.iter().fold((0.0, 0.0), |s, q| (s.0 + q.x / h.len() as f64, s.1 + q.y / h.len() as f64));
            let a = p.at.unwrap();
            [0, 2].map(|k| a.o[k] + a.u[k] * x + a.v[k] * y)
        };
        let in_stop: Vec<_> = stop.holes.iter().flatten().map(|h| world(stop, h)).collect();
        for door in ps.iter().filter(|p| p.name == "kitDoor") {
            let m = world(door, door.holes.as_ref().unwrap().last().unwrap());
            assert!(in_stop.iter().any(|q| (q[0] - m[0]).abs() < 1e-6 && (q[1] - m[1]).abs() < 1e-6), "{m:?} {in_stop:?}");
        }
        // no wall left out: the same as ever; a region that is no rectangle stays open
        assert_eq!(raw_panels(&kit(json!({ "merge": "" }))), raw_panels(&kit(json!({}))));
        let l = kit(json!({ "merge": "v1.1 h1.1" }));
        assert_eq!(kit_cells(&l).iter().filter(|c| c.kind == 'o').count(), 1);
        assert_eq!(count(&raw_panels(&l), "drBottom"), 6);
        // every wall left out: one big drawer in a plain cabinet
        let all = kit(json!({ "merge": "v1.1 v2.1 v1.2 v2.2 v1.3 v2.3 h1.1 h1.2 h1.3 h2.1 h2.2 h2.3" }));
        let ps = raw_panels(&all);
        assert_eq!((count(&ps, "drBottom"), count(&ps, "wall") + count(&ps, "shelf")), (1, 0));
    }

    /// own compartments for one drawer, the others keep the common ones
    #[test]
    fn one_drawer_with_its_own_cells() {
        let all = kit(json!({ "drx": 2 }));
        assert_eq!(count(&raw_panels(&all), "drDiv"), 9);
        let own = kit(json!({ "drx": 2, "drDiv": "1.1:3x2 2.3:1x1" }));
        // 7 × 1 divider, one drawer with 2 + 1, one with none
        assert_eq!(count(&raw_panels(&own), "drDiv"), 7 + 3);
        no_overlap("own", &raw_panels(&own), [260.0, 140.0, 0.0, 220.0], 3.0, [97, 61, 83]);
        // on a merged cell the note stands at its upper left corner
        let m = kit(json!({ "merge": "v1.1", "drDiv": "1.1:4x1" }));
        assert_eq!(count(&raw_panels(&m), "drDiv"), 3);
    }

    /// more boxes on top of the standing kit: open, two hinged lids, sliding lid
    #[test]
    fn more_tops_for_the_standing_kit() {
        for (top, lid, n) in [("open", "lidOuter", 0), ("duo", "hingeLid", 2), ("slide", "slideLid", 1)] {
            let o = kit(json!({ "top": top, "toph": 50, "insCols": 3, "insRows": 2, "base": "feet", "baseh": 18 }));
            let ps = raw_panels(&o);
            clean(top, &ps);
            assert_eq!(count(&ps, lid), n, "{top}");
            assert_eq!(count(&ps, "front"), 1, "{top}");
            assert_eq!(count(&ps, "insX") + count(&ps, "insY"), 3, "{top}");
            no_overlap(top, &ps, [260.0, 140.0, -18.0, 270.0], 3.0, [83, 71, 97]);
        }
    }

    /// feet out of the walls: nothing doubled, nothing missing around the bottom, the walls stand on the table
    #[test]
    fn walls_go_down_as_feet() {
        for (n, kind) in BASE_KINDS.into_iter().chain(["kitflat", "kitflat"]).enumerate() {
            let lid = kind == "closed";
            for cut in CUTS {
                for t in [3.0, 6.0] {
                    let tag = format!("{kind} {cut} t{t}");
                    let mut o = flat(json!({ "type": kind, "lid": lid, "t": t, "base": "walls", "baseh": 20, "baseCut": cut }));
                    // the lying kit once open and once with two hinged lids on their rails
                    o.flat = (kind == "kitflat").then(|| FlatOpts { lid: if n % 2 == 0 { "duo" } else { "none" }.into(), ..FlatOpts::default() });
                    if kind != "kitflat" {
                        (o.ins_cols, o.ins_rows) = (None, None);
                    }
                    if kind == "coin" || kind == "tissue" || kind == "case" {
                        o.h = 120.0;
                    }
                    assert!(wall_feet_ok(&o), "{tag}");
                    let plain = raw_panels(&BoxOptions { base: None, ..o.clone() });
                    let ps = box_panels(&o);
                    clean(&tag, &ps);
                    assert_eq!(ps.len(), plain.len(), "{tag}");
                    for (a, b) in plain.iter().zip(&ps) {
                        let wall = matches!(a.name.as_str(), "front" | "back" | "left" | "right");
                        assert_eq!(b.at.unwrap().o[2], a.at.unwrap().o[2] - if wall { 20.0 } else { 0.0 }, "{tag} {}", a.name);
                        assert_eq!(wall, a != b, "{tag} {}", a.name);
                        if wall {
                            // two feet per wall, nothing of the cut-out higher than the strip under the bottom
                            let low: Vec<f64> = b.pts.iter().filter(|q| q.y < 1e-9).map(|q| q.x).collect();
                            assert_eq!(low.len(), 4, "{tag} {} {low:?}", a.name);
                            assert!(low[1] - low[0] >= 3.0 * t - 1e-9 && low[3] - low[2] >= 3.0 * t - 1e-9 || low.iter().fold(f64::MIN, |m, x| m.max(*x)) - low.iter().fold(f64::MAX, |m, x| m.min(*x)) > 100.0, "{tag} {low:?}");
                        }
                    }
                    // in the bottom layer every spot belongs to exactly one plate, as without feet
                    for y in steps(0.0, 160.0, 61) {
                        for x in steps(0.0, 240.0, 91) {
                            for z in [t * 0.31, t * 0.77] {
                                let (a, b) = (owners_at(&plain, [x, y, z], t).len(), owners_at(&ps, [x, y, z], t).len());
                                // (some kinds have holes in their bottom)
                                assert!(a == b && (a == 1 || matches!(kind, "planter" | "coin" | "tissue" | "case")), "{tag}: {x:.1} {y:.1} {z:.1} {a} {b}");
                            }
                        }
                    }
                    no_overlap(&tag, &ps, [240.0, 160.0, -20.0, 0.0], t, [71, 53, 9]);
                }
            }
        }
        // too low, or a box without four walls on a bottom: unchanged
        let low = flat(json!({ "base": "walls", "baseh": 4 }));
        assert_eq!(box_panels(&low), box_panels(&BoxOptions { base: None, ..low.clone() }));
        let round = BoxOptions { kind: Some("flex".into()), flat: None, ..flat(json!({ "base": "walls", "baseh": 20 })) };
        assert_eq!(box_panels(&round), box_panels(&BoxOptions { base: None, ..round.clone() }));
    }

    /// feet and a plinth under the lying kit, with every lid, with and without drawers beneath
    #[test]
    fn lying_kit_on_feet_and_a_plinth() {
        for lid in FLAT_LIDS {
            for base in ["feet", "plinth"] {
                for under in [0.0, 50.0] {
                    for cut in ["step", "arch"] {
                        let tag = format!("{lid} {base} {under} {cut}");
                        let o = flat(json!({ "h": 120.0, "base": base, "baseh": 18, "baseCut": cut, "flat": { "lid": lid, "under": under } }));
                        let ps = box_panels(&o);
                        clean(&tag, &ps);
                        assert!(count(&ps, if base == "feet" { "kitFoot" } else { "kitPlinth" }) >= 2, "{tag}");
                        let low = ps.iter().filter_map(|p| p.at.map(|a| p.pts.iter().map(move |q| a.o[2] + a.u[2] * q.x + a.v[2] * q.y))).flatten().fold(f64::MAX, f64::min);
                        assert!((low + 18.0).abs() < 1e-9, "{tag}: {low}");
                        no_overlap(&tag, &ps, [240.0, 160.0, -18.0, 120.0], 3.0, [61, 43, 53]);
                    }
                }
            }
        }
    }

    /// the lift-out tray in the lying kit: loose dividers below it, nothing in one place, and it comes out
    #[test]
    fn lying_kit_with_a_lift_out_tray() {
        for lid in ["none", "lift", "hinge"] {
            for (under, fixed) in [(0.0, true), (50.0, false)] {
                let tag = format!("{lid} {under}");
                let o = flat(json!({ "h": 140.0, "lift": { "size": "full", "h": 28, "cols": 2, "rows": 1, "grip": true }, "flat": { "lid": lid, "fixed": fixed, "under": under, "fill": "1.1:t2x1 3.2:c" } }));
                let ps = box_panels(&o);
                clean(&tag, &ps);
                assert_eq!((count(&ps, "ltBottom"), count(&ps, "itBottom"), count(&ps, "itLid"), count(&ps, "divX") + count(&ps, "divY")), (1, 1, 1, 0), "{tag}");
                no_overlap(&tag, &ps, [240.0, 160.0, 0.0, 140.0], 3.0, [61, 43, 71]);
            }
        }
    }

    /// the cut between two feet: right height, both ends on the table, no step back
    #[test]
    fn foot_cuts() {
        for kind in CUTS {
            for (a, b, h) in [(20.0, 180.0, 12.0), (12.0, 40.0, 30.0), (30.0, 900.0, 6.0)] {
                let v = foot_cut(kind, a, b, h);
                assert!((v[0].x - a).abs() < 1e-9 && v[0].y.abs() < 1e-9 && (v[v.len() - 1].x - b).abs() < 1e-9 && v[v.len() - 1].y.abs() < 1e-9, "{kind}");
                assert!((v.iter().fold(0.0, |m: f64, q| m.max(q.y)) - h).abs() < h * 0.21, "{kind}");
                assert!(v.windows(2).all(|p| p[1].x > p[0].x - 1e-9 && (p[1].x - p[0].x).hypot(p[1].y - p[0].y) > 1e-6), "{kind} {v:?}");
            }
        }
    }
}
