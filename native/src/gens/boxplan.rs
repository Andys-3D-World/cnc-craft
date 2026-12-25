//! BAUKÄSTEN IM KISTEN-GENERATOR (Teil von boxgen.rs): Felder des liegenden Baukastens (Plan von oben, je Fach ein Inhalt,
//! Schubladen darunter, Deckel) und des stehenden (Plan von vorne), fertige Beispiele und Hinweise.
//! Rechnung: core/src/boxflat.rs, der Plan selbst: cellplan.rs.
use super::super::cellplan::{draw, Act, Show, Shown, Sign};
use super::*;
use crate::boxflat::{self, grid_of, joined, kit_cells, note, regions, set_note, Region, CUTS, FILLS, FLAT_LIDS};
use crate::boxgen::CellPlan;

/// fertige liegende Baukästen (Texte box.flatEx.<name>)
pub const FLAT_EXAMPLES: [&str; 4] = ["sewing", "tools", "jewel", "parts"];
/// Inhalte im stehenden Baukasten (Texte box.cell.<c>)
pub const KIT_CELLS: [&str; 5] = ["d", "o", "l", "r", "b"];
/// so viele Fächer kann ein Einsatz je Richtung haben
const MAX_IN: usize = 8;

/// ausgewähltes Fach: Spalte und Reihe im Plan (von links, von unten)
pub type Sel = [usize; 2];
fn chosen(cells: &[Vec<Sel>], sel: Sel) -> Option<usize> {
    cells.iter().position(|c| c.contains(&sel)).or((!cells.is_empty()).then_some(0))
}
/// lichtes Maß eines Fachs
fn room(pl: &CellPlan, r: &Region) -> [f64; 2] {
    [(0, r.c0, r.c1), (1, r.r0, r.r1)].map(|(axis, a, b)| pl.sizes(axis)[a..=b].iter().sum::<f64>() + (b - a) as f64 * pl.t)
}

// ------------------------------------------------------------------ liegend

/// Werte eines Beispiels (ohne Material)
fn flat_example(name: &str) -> Value {
    match name {
        "sewing" => json!({ "w": 300, "d": 220, "h": 170, "flatCols": 3, "flatRows": 2, "flatLid": "hinge", "flatUnder": 70, "rows": 1, "cols": 2, "cells": "dd", "drx": 2, "grip": "notch", "flatFill": "1.1:l2x1 3.2:t2x2", "wallsOff": "v1.2" }),
        "tools" => json!({ "w": 380, "d": 240, "h": 110, "flatCols": 3, "flatRows": 2, "flatFill": "2.2:t2x2 3.2:c", "wallsOff": "v1.1 v2.1", "sideGrip": "hole" }),
        "jewel" => json!({ "w": 240, "d": 170, "h": 80, "flatCols": 3, "flatRows": 2, "flatLid": "duo", "flatFill": "1.1:t3x1 2.2:l 3.1:c", "base": "walls", "baseh": 14, "baseCut": "arch" }),
        _ => json!({ "w": 260, "d": 180, "h": 60, "flatCols": 4, "flatRows": 3, "flatLid": "slide", "wallsOff": "v1.1 v3.3" }),
    }
}
/// Beispiel laden: alles andere auf Anfang, Material wie eingestellt
pub fn apply_flat_example(o: &mut Opts, name: &str) {
    let mut v = flat_example(name);
    v["type"] = json!("kitflat");
    with_material(o, v);
}
pub fn with_material(o: &mut Opts, mut v: Value) {
    v["inner"] = json!(false);
    for (k, x) in [("t", o.t), ("finger", o.finger), ("kerf", o.kerf), ("tool", o.tool)] {
        v[k] = json!(x);
    }
    let mut g = BoxGen::default();
    g.load(&v.to_string());
    *o = g.o;
}

/// eine Zeile Knöpfe mit fertigen Beispielen
pub fn examples(ui: &mut egui::Ui, tx: &crate::texts::Texts, list: &[&'static str], prefix: &str) -> Option<&'static str> {
    super::super::form::wide(ui, "kit-examples", |ui| {
        ui.add_space(2.0);
        ui.label(egui::RichText::new(tx.t("box.ex")).size(11.5));
        let mut pickd = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            for e in list {
                if ui.button(tx.t(&format!("{prefix}{e}"))).on_hover_text(tx.t("box.exTip")).clicked() {
                    pickd = Some(*e);
                }
            }
        });
        pickd
    })
}

/// Deckel der liegenden Kiste mit seinen Extras
pub fn flat_lid_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts) {
    pick(ui, tx, "bx-flid", tx.t("box.flatLid"), &mut o.flat.lid, &FLAT_LIDS, "box.flatLid.");
    if o.flat.lid == "duo" {
        hint(ui, tx.t("box.flatDuoTip"));
    }
}

/// Zeichen und Name für einen Inhalt
fn fill_sign(n: &str, wrong: bool) -> Sign {
    let (cols, rows) = grid_of(n.get(1..).unwrap_or(""), MAX_IN);
    match n.chars().next() {
        _ if wrong => Sign::Wrong,
        Some('t') => Sign::Tray { cols, rows, lid: false },
        Some('l') => Sign::Tray { cols, rows, lid: true },
        Some('c') => Sign::Lid,
        _ => Sign::Open,
    }
}

/// Karte „Fächer“ der liegenden Kiste: Anzahl, Plan von oben, Inhalt des gewählten Fachs
pub fn flat_cell_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts, sel: &mut Sel) {
    super::super::form::card(ui, tx, "cells");
    num(ui, tx.t("box.insCols"), &mut o.flat_cols, 1.0, 10.0, 1.0, "");
    num(ui, tx.t("box.insRows"), &mut o.flat_rows, 1.0, 10.0, 1.0, "");
    let n = o.norm();
    let Some(pl) = valid_sizes(&n).then(|| cell_plan(&n.calc())).flatten() else { return };
    let (list, single) = (regions(&pl.walls), joined(&pl.walls));
    let plan = boxflat::fill_plan(&n.calc());
    let at = chosen(&single, *sel);
    let content = |f: &str, r: &Region| note(f, r.first[0], r.first[1]).filter(|n| matches!(n.chars().next(), Some('t' | 'l' | 'c'))).unwrap_or("o").to_string();
    let cells = list
        .iter()
        .zip(single)
        .map(|(r, cells)| {
            let c = content(&o.flat.fill, r);
            Shown { at: *r, cells, sign: fill_sign(&c, plan.skipped.contains(r)), name: tx.t(&format!("box.fill.{}", &c[..1])) }
        })
        .collect();
    if let Some(i) = o.cells_own.plan_field(ui, tx, &pl, &Show { foot: "", cells, sel: at }) {
        *sel = list[i].first;
    }
    if let Some(r) = at.map(|i| list[i]) {
        let [a, b] = room(&pl, &r);
        let now = content(&o.flat.fill, &r);
        let (mut kind, (cols, rows)) = (now[..1].to_string(), grid_of(&now[1..], MAX_IN));
        if !r.rect {
            hint(ui, tx.t("box.cellOdd"));
        } else {
            note_line(ui, tx.tv("box.fillAt", &[("c", (r.c0 + 1).to_string()), ("r", (r.r0 + 1).to_string()), ("a", to_fixed(a, 0)), ("b", to_fixed(b, 0))]));
            let (mut c, mut w) = (cols as f64, rows as f64);
            pick(ui, tx, "bx-fill", tx.t("box.fill"), &mut kind, &FILLS, "box.fill.");
            if matches!(kind.as_str(), "t" | "l") {
                num(ui, tx.t("box.fillCols"), &mut c, 1.0, MAX_IN as f64, 1.0, "");
                num(ui, tx.t("box.fillRows"), &mut w, 1.0, MAX_IN as f64, 1.0, "");
            }
            let (c, w) = (boxflat::count(c, MAX_IN), boxflat::count(w, MAX_IN));
            let new = match kind.as_str() {
                "o" => None,
                "c" => Some("c".to_string()),
                k => Some(format!("{k}{c}x{w}")),
            };
            if new.as_deref().unwrap_or("o") != now && (kind != now[..1] || (c, w) != (cols, rows)) {
                set_note(&mut o.flat.fill, r.c0, r.r0, new.as_deref());
            }
            match plan.fills.iter().find(|f| f.at == r) {
                Some(f) if f.kind != 'c' => hint(ui, tx.tv("box.fillInfo", &[("w", to_fixed(f.size[0], 1)), ("d", to_fixed(f.size[1], 1)), ("h", to_fixed(f.size[2], 1)), ("a", to_fixed(f.cell[0], 1)), ("b", to_fixed(f.cell[1], 1))])),
                Some(_) => hint(ui, tx.t("box.fillLidTip")),
                None => {}
            }
        }
    }
    num(ui, tx.t("box.flatH"), &mut o.ins_h, 0.0, MAX, 1.0, "mm");
    // Trennwände fest in den Kistenwänden – nur, wo innen an den Seiten nichts im Weg steht
    if o.flat_cols > 1.0 || o.flat_rows > 1.0 {
        if matches!(o.flat.lid.as_str(), "duo" | "slide") || o.has_lift() {
            hint(ui, tx.t("box.flatLoose"));
        } else {
            check(ui, tx.t("box.flatFixed"), &mut o.flat.fixed);
            hint(ui, tx.t(if o.flat.fixed { "box.flatFixedTip" } else { "box.insTip" }));
        }
        o.cells_own.size_fields(ui, tx, &pl);
    }
}
/// eine Zeile, die sagt, worum es in den nächsten Feldern geht
fn note_line(ui: &mut egui::Ui, s: String) {
    super::super::form::note(ui, s, crate::theme::TEXT, true);
}

/// Karte „Schubladen darunter“
pub fn under_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts, sel: &mut Sel) {
    super::super::form::card(ui, tx, "under");
    let mut on = o.flat.under > 0.0;
    if check(ui, tx.t("box.under"), &mut on) {
        o.flat.under = 0.0;
        if on {
            // eine Reihe Schubladen als Anfang
            o.flat.under = 60.0;
            (o.rows, o.cols, o.cells, o.merge, o.rowsz, o.colsz) = (1.0, 2.0, "dd".into(), String::new(), vec![], vec![]);
            // die Wände stehen dann auf dem Unterteil: Füße aus den Wänden gibt es nicht
            if o.base == "walls" {
                o.base = "none".into();
            }
        }
    }
    if !on {
        hint(ui, tx.t("box.underTip"));
        return;
    }
    num(ui, tx.t("box.underH"), &mut o.flat.under, 5.0, MAX, 1.0, "mm");
    kit_fields(ui, tx, o, sel);
}

// ------------------------------------------------------------------ stehend

/// Plan des Schranks von vorne: Fächer anklicken, Wände weglassen oder ziehen
fn kit_plan_field(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts, sel: &mut Sel) {
    let n = o.norm();
    let b = n.calc();
    let Some(pl) = valid_sizes(&n).then(|| boxflat::kit_plan(&b)).flatten() else { return };
    let Some(k) = boxflat::kit_part(&b) else { return };
    let (rows, cols) = (n.rows as usize, n.cols as usize);
    let list = kit_cells(&k);
    let single = joined(&pl.walls);
    // am Anfang (und wenn es die Reihe nicht mehr gibt) das Fach oben links
    let at = chosen(&single, if sel[1] < rows { *sel } else { [0, rows - 1] });
    let common = (n.drx as usize, n.dry as usize);
    let cells = list
        .iter()
        .zip(single)
        .map(|(c, cells)| {
            let sign = match c.kind {
                'd' => Sign::Drawer(boxflat::own_div(&k, c).unwrap_or(common).0),
                'o' => Sign::Open,
                d => Sign::Door(d),
            };
            Shown { at: c.at, cells, sign, name: tx.t(&format!("box.cell.{}", c.kind)) }
        })
        .collect();
    let gone = [&pl.walls.v, &pl.walls.h].iter().any(|l| l.iter().flatten().any(|s| !s));
    let (act, reset) = super::super::form::wide(ui, "kit-cells", |ui| {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(tx.t("box.cells")).size(11.5));
        (draw(ui, tx, &pl, &Show { foot: "box.cellFloor", cells, sel: at }), gone && ui.button(tx.t("box.cellReset")).clicked())
    });
    if reset {
        o.merge.clear();
    }
    match act {
        Some(Act::Pick(i)) => *sel = list[i].at.first,
        Some(Act::Flip(name)) => flip_wall(&mut o.merge, &name, rows),
        Some(Act::Shift(axis, i, to)) => {
            let (v, n, len) = if axis == 0 { (&mut o.colsz, cols, pl.w) } else { (&mut o.rowsz, rows, pl.d) };
            shift_share(v, n, i, to, len, pl.t, axis == 1);
        }
        None => {}
    }
    hint(ui, tx.t("box.cellsTip"));
    let Some(c) = at.map(|i| list[i]) else { return };
    let [a, h] = room(&pl, &c.at);
    // gezählt wird wie bei den Feldern: Spalten von links, Reihen von oben
    let (col, row) = (c.at.c0, rows - 1 - c.at.r1);
    if !c.at.rect {
        hint(ui, tx.t("box.cellOdd"));
        return;
    }
    note_line(ui, tx.tv("box.cellAt", &[("c", (col + 1).to_string()), ("r", (row + 1).to_string()), ("a", to_fixed(a, 0)), ("b", to_fixed(h, 0))]));
    let mut kind = c.kind.to_string();
    if pick(ui, tx, "bx-cell", tx.t("box.cell"), &mut kind, &KIT_CELLS, "box.cell.") {
        let mut all: Vec<char> = n.cells.chars().collect();
        if let (Some(x), Some(k)) = (all.get_mut(row * cols + col), kind.chars().next()) {
            *x = k;
        }
        o.cells = all.into_iter().collect();
    }
    if kind == "d" {
        let own = note(&o.dr_div, col, row).map(|s| grid_of(s, 6));
        let mut on = own.is_some();
        let changed = check(ui, tx.t("box.drOwn"), &mut on);
        let (x, y) = own.unwrap_or(common);
        let (mut fx, mut fy) = (x as f64, y as f64);
        if on {
            num(ui, tx.t("box.fillCols"), &mut fx, 1.0, 6.0, 1.0, "");
            num(ui, tx.t("box.fillRows"), &mut fy, 1.0, 6.0, 1.0, "");
        }
        let now = (boxflat::count(fx, 6), boxflat::count(fy, 6));
        if changed || (on && now != (x, y)) {
            set_note(&mut o.dr_div, col, row, on.then(|| format!("{}x{}", now.0, now.1)).as_deref());
        }
    }
}
/// Wandstück aus dem Plan (Reihen von unten) in den Einstellungen (Reihen von oben) weglassen oder wieder einsetzen
fn flip_wall(merge: &mut String, name: &str, rows: usize) {
    let Some((a, b)) = name.get(1..).and_then(|s| s.split_once('.')).and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?))) else { return };
    let piece = if name.starts_with('v') { format!("v{a}.{}", rows + 1 - b) } else { format!("h{}.{b}", rows - a) };
    let mut left: Vec<String> = merge.split_whitespace().filter(|t| *t != piece).map(String::from).collect();
    if left.len() == merge.split_whitespace().count() {
        left.push(piece);
    }
    *merge = left.join(" ");
}
/// Wand `i` (gezählt wie im Plan) an die Stelle `to` ziehen: die Anteile der beiden Nachbarn ändern sich, das Fach davor
/// bekommt ganze Millimeter. `turned`: Anteile stehen in umgekehrter Reihenfolge (Reihen von oben)
fn shift_share(v: &mut Vec<f64>, n: usize, i: usize, to: f64, len: f64, t: f64, turned: bool) {
    v.resize(n, 1.0);
    if turned {
        v.reverse();
    }
    let sum: f64 = v.iter().sum();
    let start = v[..i].iter().sum::<f64>() / sum * len;
    let both = (v[i] + v[i + 1]) / sum * len;
    // lichtes Fach davor: bis zur halben Wand, am Rand ohne sie
    let lead = if i > 0 { t } else { t / 2.0 };
    let low = 4.0 * t + lead;
    if both > 2.0 * low {
        let a = (js_round(to - start - lead) + lead).clamp(low, both - low);
        let k = sum / len;
        let r = |x: f64| ((x * k) * 1e4).round() / 1e4;
        let (a, b) = (r(a).clamp(0.1, 10.0), r(both - a).clamp(0.1, 10.0));
        (v[i], v[i + 1]) = (a, b);
    }
    if turned {
        v.reverse();
    }
}

/// alles, was der Schrank kann: Reihen, Spalten, Plan, Schubladen, Türen, offene Fächer
pub fn kit_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts, sel: &mut Sel) {
    num(ui, tx.t("box.rows"), &mut o.rows, 1.0, 10.0, 1.0, "");
    num(ui, tx.t("box.cols"), &mut o.cols, 1.0, 10.0, 1.0, "");
    kit_plan_field(ui, tx, o, sel);
    let k = boxflat::kit_part(&o.norm().calc());
    let kinds: Vec<char> = k.map(|k| kit_cells(&k).iter().map(|c| c.kind).collect()).unwrap_or_default();
    let has = |l: &[char]| kinds.iter().any(|k| l.contains(k));
    if has(&['d']) {
        num(ui, tx.t("box.drx"), &mut o.drx, 1.0, 6.0, 1.0, "");
        num(ui, tx.t("box.dry"), &mut o.dry, 1.0, 6.0, 1.0, "");
        grip_fields(ui, tx, o);
    }
    if has(&['d']) || (o.lip > 0.0 && has(&['o'])) {
        text(ui, tx.t("box.labels"), &mut o.labels, MAX_LABELS);
        hint(ui, tx.t("box.labelsTip"));
        if !o.labels.trim().is_empty() {
            num(ui, tx.t("box.labelH"), &mut o.label_h, 3.0, 30.0, 1.0, "mm");
            font_fields(ui, tx, o);
        }
    }
    if has(&['l', 'r', 'b']) {
        num(ui, tx.t("box.magnet"), &mut o.magnet, 0.0, 30.0, 1.0, "mm");
        if o.magnet > 0.0 {
            hint(ui, tx.t("box.magnetTip"));
        }
    }
    if has(&['o']) {
        num(ui, tx.t("box.lip"), &mut o.lip, 0.0, 100.0, 1.0, "mm");
        if o.lip > 0.0 {
            hint(ui, tx.t("box.lipTip"));
        }
    }
    if has(&['o', 'l', 'r', 'b']) {
        num(ui, tx.t("box.cable"), &mut o.cable, 0.0, 40.0, 1.0, "mm");
        if o.cable > 0.0 {
            hint(ui, tx.t("box.cableTip"));
        }
    }
    kit_sizes(ui, tx, o);
}

/// was unter die Kiste kommt: Füße, Sockel, die Wände selbst als Füße – dazu Höhe und Form des Ausschnitts
pub fn base_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts) {
    let walls = boxflat::wall_feet_ok(&o.norm().calc());
    let list = if walls { &KIT_BASES[..] } else { &KIT_BASES[..3] };
    if !list.contains(&o.base.as_str()) {
        o.base = "none".into();
    }
    if pick(ui, tx, "bx-base", tx.t("box.base"), &mut o.base, list, "box.base.") && o.base == "walls" && o.base_cut == "step" {
        o.base_cut = "round".into();
    }
    if o.base == "none" {
        return;
    }
    num(ui, tx.t("box.baseh"), &mut o.baseh, 0.0, MAX, 1.0, "mm");
    if o.base != "plinth" {
        pick(ui, tx, "bx-bcutf", tx.t("box.baseCut"), &mut o.base_cut, &CUTS, "box.baseCut.");
    }
    if o.base == "walls" {
        hint(ui, tx.t("box.baseWallsTip"));
    }
}

// ------------------------------------------------------------------ Hinweise

/// was von den Wünschen nicht hineinpasst (für beide Baukästen)
pub fn plan_warnings(b: &Opts, ps: &[Panel], tx: &crate::texts::Texts) -> Vec<String> {
    let mut out = vec![];
    let calc = b.calc();
    if b.kind == "kitflat" {
        let n = boxflat::fill_plan(&calc).skipped.len();
        if n > 0 {
            out.push(tx.tv("box.fillSkip", &[("n", n.to_string())]));
        }
        if let Some(pl) = cell_plan(&calc) {
            out.extend(b.cells_own.warnings(tx, &pl));
        }
    }
    let Some(k) = boxflat::kit_part(&calc) else { return out };
    let cells = kit_cells(&k);
    let has = |n: &str| ps.iter().filter(|p| p.name == n).count();
    let of = |l: &[char]| cells.iter().filter(|c| c.at.rect && l.contains(&c.kind)).count();
    let (want, doors) = (of(&['l', 'r']) + 2 * of(&['b']), has("kitDoor"));
    if doors < want {
        out.push(tx.tv("box.doorSkip", &[("n", (want - doors).to_string())]));
    } else if b.magnet > 0.0 && has("kitStop") < of(&['l', 'r', 'b']) {
        // zu klein oder keine Wand für den Anschlag – sagen statt still weglassen
        out.push(tx.tv("box.magnetSkip", &[("n", (of(&['l', 'r', 'b']) - has("kitStop")).to_string())]));
    }
    let drawers = if b.dr_front == "single" { has("drBottom") } else { has("drPlate") };
    if drawers < of(&['d']) {
        out.push(tx.tv("box.drawerSkip", &[("n", (of(&['d']) - drawers).to_string())]));
    }
    // Leisten: eine je offenem Fach
    if b.lip > 0.0 && has("kitLip") < of(&['o']) {
        out.push(tx.t("box.lipSkip"));
    }
    let holes = |ps: &[Panel]| ps.iter().filter(|p| p.name == "shelfBack").map(|p| p.holes.as_ref().map_or(0, Vec::len)).sum::<usize>();
    // Kabellöcher: eins je Fach ohne Schublade
    if b.cable > 0.0 && holes(ps).saturating_sub(holes(&box_panels(&Opts { cable: 0.0, ..b.clone() }.calc()))) < of(&['o', 'l', 'r', 'b']) {
        out.push(tx.t("box.cableSkip"));
    }
    // Schlüssellöcher: zwei gewünscht
    if b.kind == "kit" && b.hang > 0.0 && holes(ps).saturating_sub(holes(&box_panels(&Opts { hang: 0.0, ..b.clone() }.calc()))) < 2 {
        out.push(tx.t("box.hangSkip"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [1000.0, 1000.0], mode: "laser", tool_d: None }
    }
    fn n(g: &BoxGen, name: &str) -> usize {
        box_panels(&g.o.norm().calc()).iter().filter(|p| p.name == name).count()
    }

    /// the ready boxes: no warning, the material stays, everything asked for is there
    #[test]
    fn lying_examples_build_cleanly_and_keep_the_material() {
        let tx = Texts::new("de");
        for t in [3.0, 4.0] {
            for e in FLAT_EXAMPLES {
                let mut g = BoxGen::default();
                g.load(&format!(r#"{{"type":"closed","t":{t},"finger":12,"kerf":0.15,"tool":0,"hang":5}}"#));
                apply_flat_example(&mut g.o, e);
                assert_eq!((g.o.kind.as_str(), g.o.t, g.o.finger, g.o.kerf), ("kitflat", t, 12.0, 0.15), "{e}");
                let out = g.build(&ctx(&tx));
                assert!(out.warn.is_empty(), "{e} {t}: {:?}", out.warn);
                assert!(!out.parts.is_empty(), "{e}");
                match e {
                    "sewing" => assert_eq!((n(&g, "hingeLid"), n(&g, "itBottom"), n(&g, "itLid"), n(&g, "drBottom")), (1, 2, 1, 2)),
                    "tools" => assert_eq!((n(&g, "itBottom"), n(&g, "itLid"), n(&g, "itRail")), (1, 1, 2)),
                    "jewel" => assert_eq!((n(&g, "hingeLid"), n(&g, "itBottom"), n(&g, "itLid")), (2, 2, 2)),
                    _ => assert_eq!(n(&g, "slideLid"), 1),
                }
            }
        }
    }

    /// everything about the lying kit survives saving, and every part has a name
    #[test]
    fn lying_kit_is_saved_and_named() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kitflat","w":300,"d":200,"h":160,"flatCols":3,"flatRows":2,"flatLid":"duo","flatFixed":false,"flatUnder":70,"flatFill":"1.1:l2x1 3.2:c","wallsOff":"v1.2","rows":1,"cols":3,"cells":"dbd","merge":"v2.1","drDiv":"1.1:3x2","base":"feet","baseCut":"bevel","insH":30,"sideGrip":"hole"}"#);
        assert!(g.o.flat.lid == "duo" && !g.o.flat.fixed && g.o.flat.under == 70.0 && g.o.cells == "dbd" && g.o.base_cut == "bevel");
        let ps = box_panels(&g.o.norm().calc());
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert!(box_panels(&again.o.norm().calc()) == ps && again.save() == g.save());
        for p in &ps {
            let k = format!("gen.3d.p.{}", p.name);
            assert_ne!(tx.t(&k), k);
        }
        assert!(["duoRail", "itBottom", "itLid", "itRail", "drDiv", "kitDoor", "kitFoot"].iter().all(|k| n(&g, k) > 0));
        // nonsense from a file is not taken over
        g.load(r#"{"type":"kitflat","flatLid":"nonsense","baseCut":"x","flatCols":1e9,"flatUnder":-5,"cells":"zzz"}"#);
        assert!(g.o.flat.lid == "duo" && g.o.base_cut == "bevel" && g.o.norm().flat_cols <= 10.0 && g.o.norm().flat.under >= 0.0);
    }

    /// no room says so: a lid that cannot turn, no space above the drawers, content that does not fit
    #[test]
    fn lying_kit_warns_when_something_does_not_fit() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kitflat","w":240,"d":160,"h":80,"flatFill":"1.1:t4x4 2.1:c"}"#);
        assert!(g.build(&ctx(&tx)).warn.is_empty(), "{:?}", g.build(&ctx(&tx)).warn);
        // an L keeps its content open
        g.load(r#"{"type":"kitflat","wallsOff":"v1.1 h1.1"}"#);
        assert!(g.build(&ctx(&tx)).warn.contains(&tx.tv("box.fillSkip", &[("n", "1".into())])), "{:?}", g.build(&ctx(&tx)).warn);
        g.load(r#"{"type":"kitflat","wallsOff":"","flatUnder":75}"#);
        let out = g.build(&ctx(&tx));
        assert_eq!((out.parts.len(), out.warn), (0, vec![tx.t("box.tooSmall")]));
        g.load(r#"{"type":"kitflat","flatUnder":0,"h":14,"flatLid":"hinge"}"#);
        assert_eq!(g.build(&ctx(&tx)).warn, vec![tx.t("box.tooSmall")]);
    }

    /// the plan counts rows from the floor, the settings from the top; a second click puts the piece back
    #[test]
    fn walls_clicked_in_the_cabinet_plan_are_left_out() {
        let mut m = String::new();
        // three rows: the wall piece in the lowest row and the upper shelf
        flip_wall(&mut m, "v1.1", 3);
        flip_wall(&mut m, "h2.2", 3);
        assert_eq!(m, "v1.3 h1.2");
        let mut g = BoxGen::default();
        g.load(&json!({ "type": "kit", "w": 260, "d": 140, "h": 240, "rows": 3, "cols": 2, "cells": "dddddd", "merge": m }).to_string());
        let cells = kit_cells(&g.o.norm().calc());
        assert_eq!(cells.len(), 4);
        // the lowest row is one wide compartment, the right column joins the two upper ones
        assert!(cells.iter().any(|c| (c.at.c0, c.at.c1, c.at.r0, c.at.r1) == (0, 1, 0, 0)));
        assert!(cells.iter().any(|c| (c.at.c0, c.at.c1, c.at.r0, c.at.r1) == (1, 1, 1, 2)));
        assert_eq!(n(&g, "drBottom"), 4);
        flip_wall(&mut m, "v1.1", 3);
        flip_wall(&mut m, "h2.2", 3);
        flip_wall(&mut m, "nonsense", 3);
        assert!(m.is_empty());
    }

    /// dragging a wall: the compartment before it gets whole millimetres, all others stay as they are
    #[test]
    fn dragged_walls_change_the_shares_of_their_neighbours() {
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kit","w":303,"d":140,"h":240,"rows":2,"cols":3,"cells":"dddddd"}"#);
        let plan = |g: &BoxGen| boxflat::kit_plan(&g.o.norm().calc()).unwrap();
        let pl = plan(&g);
        let last = pl.sizes(0)[2];
        shift_share(&mut g.o.colsz, 3, 0, 60.4 + pl.t / 2.0, pl.w, pl.t, false);
        let s = plan(&g).sizes(0);
        assert!((s[0] - 60.0).abs() < 0.05 && (s[2] - last).abs() < 0.05, "{s:?}");
        // rows are counted from the top in the settings: the lower one gets 70 mm
        shift_share(&mut g.o.rowsz, 2, 0, 70.0 + pl.t / 2.0, pl.d, pl.t, true);
        let s = plan(&g).sizes(1);
        assert!((s[0] - 70.0).abs() < 0.05 && s[1] > 100.0, "{s:?}");
        // never too narrow
        shift_share(&mut g.o.colsz, 3, 0, -500.0, pl.w, pl.t, false);
        assert!(plan(&g).sizes(0)[0] >= 4.0 * pl.t - 0.1);
    }

    /// two doors, joined cells and an own drawer reach the panels; what does not fit is said
    #[test]
    fn cabinet_with_two_doors_and_an_own_drawer() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kit","w":300,"d":160,"h":260,"rows":2,"cols":2,"cells":"bodd","merge":"v1.1","magnet":6,"drDiv":"2.2:3x2"}"#);
        assert!(g.build(&ctx(&tx)).warn.is_empty(), "{:?}", g.build(&ctx(&tx)).warn);
        assert_eq!((n(&g, "kitDoor"), n(&g, "kitStop"), n(&g, "drBottom")), (2, 1, 2));
        assert_eq!(n(&g, "drDiv"), 3);
        // too narrow for a pair
        g.load(r#"{"type":"kit","w":70,"cols":3,"cells":"bbbddd","merge":"","drDiv":""}"#);
        let warn = g.build(&ctx(&tx)).warn;
        assert!(warn.contains(&tx.tv("box.doorSkip", &[("n", (6 - n(&g, "kitDoor")).to_string())])) , "{warn:?}");
    }

    /// real clicks on the plan: a compartment is chosen, a wall between two is left out, and an odd compartment is
    /// chosen by any of its cells – without catching the clicks of the cell that lies in its corner
    #[test]
    fn clicks_on_the_plan_choose_compartments_and_walls() {
        use egui::{vec2, Event, Pos2, Rect};
        let tx = Texts::new("en");
        let ctx = egui::Context::default();
        let frame = |off: &str, events: Vec<Event>| {
            let mut g = BoxGen::default();
            g.load(&json!({ "type": "kitflat", "w": 240, "d": 160, "h": 80, "flatCols": 3, "flatRows": 2, "wallsOff": off }).to_string());
            let pl = cell_plan(&g.o.norm().calc()).unwrap();
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 500.0))), events, ..Default::default() };
            let (mut act, mut rooms) = (None, vec![]);
            let _ = ctx.run_ui(input, |ui| {
                let cells = regions(&pl.walls).into_iter().zip(joined(&pl.walls)).map(|(at, cells)| Shown { at, cells, sign: Sign::Open, name: "x".into() }).collect();
                act = draw(ui, &tx, &pl, &Show { foot: "", cells, sel: Some(0) });
                rooms = ui.ctx().viewport(|v| v.this_pass.widgets.layers().flat_map(|(_, l)| l.iter()).filter(|w| w.sense.senses_click()).map(|w| (w.sense.senses_drag(), w.rect)).collect::<Vec<_>>());
            });
            (act, rooms)
        };
        let click = |off: &str, at: Pos2| {
            let press = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            frame(off, vec![Event::PointerMoved(at)]);
            frame(off, vec![press(true)]);
            frame(off, vec![press(false)]).0
        };
        for _ in 0..2 {
            frame("", vec![]);
        }
        let all = frame("", vec![]).1;
        let rooms: Vec<Rect> = all.iter().filter(|w| !w.0).map(|w| w.1).collect();
        let walls: Vec<Rect> = all.iter().filter(|w| w.0).map(|w| w.1).collect();
        assert_eq!((rooms.len(), walls.len()), (6, 7));
        for (i, r) in rooms.iter().enumerate() {
            assert!(matches!(click("", r.center()), Some(Act::Pick(n)) if n == i), "{i}");
        }
        // the front row is at the bottom of the picture
        assert!(rooms[0].center().y > rooms[3].center().y && rooms[0].center().x < rooms[1].center().x);
        assert!(matches!(click("", walls[0].center()), Some(Act::Flip(n)) if n == "v1.1"));
        // everything but the front left cell and the right column is one L
        let odd = "h1.2 v1.2";
        for (n, want) in [(0, 0), (1, 1), (3, 1), (4, 1), (2, 2), (5, 3)] {
            assert!(matches!(click(odd, rooms[n].center()), Some(Act::Pick(k)) if k == want), "{n}");
        }
    }

    /// feet from the walls: offered where the walls reach the floor, saved, and never together with drawers underneath
    #[test]
    fn feet_from_the_walls_are_offered_where_they_work() {
        let mut g = BoxGen::default();
        for (kind, more, want) in [("open", "", true), ("closed", "", true), ("kitflat", "", true), ("kitflat", r#","flatUnder":40"#, false), ("kit", "", false), ("chest", "", false)] {
            g.load(&format!(r#"{{"type":"{kind}","w":240,"d":160,"h":140,"flatUnder":0,"base":"walls","baseh":15{more}}}"#));
            assert_eq!(boxflat::wall_feet_ok(&g.o.norm().calc()), want, "{kind}{more}");
        }
    }
}
