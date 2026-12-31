//! KISTEN-GENERATOR (Fingerzinken, 35 Arten) – Felder, Vorgaben und Grenzen wie src-ui/boxw.rs + gens3.rs (box_def, box_load,
//! panels_to_bed), Rechnung `box_panels()` aus core/src/boxgen.rs. 3D-Ansicht der fertigen Kiste: gens/box3d.rs.
use super::boxkit::{hint, panel_name, panel_parts};
use super::{check, choose, num, pick, take_bool, take_enum, take_num, take_text, text, Ctx, Generator, Layout, Line, Out};
use crate::boxgen::{box_panels, dice_angle, dice_min_height, fit_kerfs, fit_test_panels, outer_size, pattern_cab, pattern_spots, insert_room, BoxOptions, Panel, BASE_KINDS, CARD_BAR, WINDOW_KINDS, file_low, chest_dims, case_board, case_missing, case_screws, CaseOpts, CASE_FANS, CASE_WALLS, caddy_plan, CaddyOpts, cell_plan, CELL_KINDS, lift_plan, LiftOpts, LIFT_KINDS, LIFT_SIZES, side_grip_plan, SideGrip, SIDE_GRIP_KINDS, divs_lowered, duo_open, DUO_RAIL, lock_out, lock_plan, LOCK_KINDS, rack_plan, steps_plan, StepOpts, feeder_plan, FeederOpts};
use crate::boxflat::{FlatOpts, CUTS, FLAT_LIDS};
use crate::jsmath::{js_num, js_round, to_fixed};
use eframe::egui;
use serde_json::{json, Value};

#[path = "boxplan.rs"]
mod boxplan;

/// Arten in der Reihenfolge der Gruppen (BOX_GROUPS in box.ts: plain, lids, inside, round, special)
const TYPES: [&str; 35] = [
    "closed", "open", "handle", "planter", "scoop", "file", "bin", "lidbox", "pulltop", "slide", "hingetop", "hingeduo", "chest", "case", "tray", "caddy", "steps", "feeder", "traylid", "jewel", "drawer", "cabinet", "kitflat", "kit", "shelf",
    "slidebook", "flex", "flexcup", "hex", "lantern", "coin", "tissue", "bird", "dice", "money",
];
/// Arten mit Deckel (`lid` im Ergebnis)
const LIDDED: [&str; 5] = ["closed", "lantern", "coin", "tissue", "bird"];
/// größtes Maß (mm) wie bei den anderen Generatoren. Bei 100 m, wie es hier einmal stand, rechnete eine Kiste minutenlang
const MAX: f64 = 5000.0;

#[derive(Clone, Debug, PartialEq)]
struct Opts {
    w: f64,
    d: f64,
    h: f64,
    inner: bool,
    t: f64,
    finger: f64,
    kerf: f64,
    kind: String,
    nx: f64,
    ny: f64,
    overhang: f64,
    shelves: f64,
    radius: f64,
    sides: f64,
    tool: f64,
    /// Baukasten: Reihen, Spalten, je Fach 'd' Schublade / 'o' offen (von oben links, zeilenweise)
    rows: f64,
    cols: f64,
    cells: String,
    /// Baukasten: Anteile je Reihe (von oben) und Spalte (von links), Aufsatz oben und dessen Höhe
    rowsz: Vec<f64>,
    colsz: Vec<f64>,
    top: String,
    toph: f64,
    /// Baukasten: Fächer je Schublade nebeneinander und von vorne nach hinten (1 = keine Trennwand)
    drx: f64,
    dry: f64,
    /// Baukasten: unten Kufen / Sockel und deren Höhe, Magnet-Ø für Türen (0 = keiner)
    base: String,
    baseh: f64,
    magnet: f64,
    /// Baukasten: Beschriftung der Schubladen, mit Komma getrennt, von oben links nach unten rechts
    labels: String,
    /// … ihre Schrift, fett, größte Höhe (mm) und bei Umriss-Schriften Fläche („engrave“) oder Umriss („score“)
    label_font: String,
    label_bold: bool,
    label_h: f64,
    label_inner: String,
    /// Baukasten: Schlüssellöcher zum Aufhängen, Ø des Schraubenkopfs (0 = keine)
    hang: f64,
    /// Schubladen (Schublade, Schrank, Baukasten): Griff und Ø des Knauf-Lochs
    grip: String,
    knob: f64,
    /// Baukasten: stapelbar (nur ohne Aufsatz und Unterbau)
    stack: bool,
    /// Baukasten: Kabelloch Ø in der Rückwand der Fächer ohne Schublade (0 = keins)
    cable: f64,
    /// Baukasten: Höhe der Leiste vorne an offenen Fächern (0 = keine)
    lip: f64,
    /// Gravur auf dem Deckel (Arten in LID_KINDS) und ihre größte Schrifthöhe
    lid_text: String,
    lid_h: f64,
    /// wohin die Gravur kommt: „lid“ Deckel oder „front“ Vorderwand (gibt es nur eins, dorthin)
    lid_at: String,
    /// statt der Kiste nur das Probestück für die Passung (wird nicht gespeichert)
    fit: bool,
    /// Lochmuster: Thema („none“ = keins), wo, Größe einer Form, Steg, großes Motiv in der Mitte
    pat: String,
    pat_on: String,
    pat_size: f64,
    pat_web: f64,
    pat_mid: bool,
    /// eigene Form (Thema „own“): Umriss aus einer SVG-Datei, mittig, Ø 1 (boxpattern::own_tile)
    pat_own: Vec<[f64; 2]>,
    /// loser Einsatz: Fächer nebeneinander / hintereinander (1 = keine), Höhe (0 = bis unter den Deckel)
    ins_cols: f64,
    ins_rows: f64,
    ins_h: f64,
    /// Art des Einsatzes: Fächer oder Löcher (INS_WHATS); Löcher: Ø, Steg dazwischen, Höhe (0 = von selbst)
    ins_what: String,
    rack: [f64; 3],
    /// Fächer selbst eingeteilt: eigene Größen, weggelassene Wandstücke (gens/cellplan.rs)
    cells_own: super::cellplan::Cells,
    /// Tablett zum Herausnehmen: none / full / half / two, dazu Höhe, Fächer und Griffloch (Größe steht hier, nicht in `lift`)
    lift_size: String,
    lift: LiftOpts,
    /// Griff am abnehmbaren Deckel: none / hole / bar
    lid_grip: String,
    /// Verschluss vorne: Ø von Schlossbügel oder Stift (0 = keiner)
    lock: f64,
    /// Tragegriffe an den Seiten (SIDE_GRIPS)
    side_grip: String,
    /// Doppel-Klappdeckel ohne Trennwand in der Mitte (die Deckel liegen auf Leisten an den Seiten)
    duo_open: bool,
    /// Etikettenhalter außen auf der Vorderwand (bei einer Gravur vorne auf der Rückwand)
    card: bool,
    /// Schubladen: Luft rundum (mm) und Front (double = mit Blende, single = nur die Vorderwand)
    dr_gap: f64,
    dr_front: String,
    /// Sichtfenster im Deckel (mit Acrylscheibe) und der Rand ringsum (mm)
    win: bool,
    win_rim: f64,
    /// Stehsammler: Höhe der niedrigen Seite (% der Höhe), Schnitt der Seiten (curve / straight), Griffloch im Rücken
    file_low: f64,
    file_cut: String,
    file_grip: bool,
    /// Sichtlagerkasten: Höhe der niedrigen Front (% der Höhe) und Schnitt der Seiten
    bin_low: f64,
    bin_cut: String,
    /// Schatzkiste: Höhe des runden Deckels in % der ganzen Höhe
    chest_lid: f64,
    /// Elektronik-Gehäuse: Schrauben, Platine und Öffnungen
    case: CaseOpts,
    /// Flaschen- und Werkzeugträger: Griff und Fächer
    caddy: CaddyOpts,
    /// Stufen-Organizer: Reihen und Fächer
    steps: StepOpts,
    /// Spender: Kammern, Schale, Rampe
    feeder: FeederOpts,
    /// Baukasten: weggelassene Wandstücke, eigene Fächer einzelner Schubladen (boxflat.rs)
    merge: String,
    dr_div: String,
    /// Form des Ausschnitts zwischen den Füßen
    base_cut: String,
    /// liegender Baukasten: Fächer nebeneinander und hintereinander, Deckel, Inhalt, Schubladen darunter
    flat_cols: f64,
    flat_rows: f64,
    flat: FlatOpts,
}
/// fertige Spender (Texte box.feedEx.<name>)
const FEED_EXAMPLES: [&str; 3] = ["sweets", "screws", "aa"];
/// fertige Stufen-Organizer (Texte box.stepEx.<name>)
const STEP_EXAMPLES: [&str; 2] = ["desk", "tools"];

/// Tablett zum Herausnehmen (Texte box.lift.*)
const LIFTS: [&str; 4] = ["none", LIFT_SIZES[0], LIFT_SIZES[1], LIFT_SIZES[2]];

/// Träger: Griff als Brett oder Rundstab (Texte box.caddyGrip.*)
const CADDY_GRIPS: [&str; 2] = ["board", "rod"];
/// fertige Träger (Texte box.caddyEx.<name>)
const CADDY_EXAMPLES: [&str; 3] = ["beer05", "beer033", "tools"];

/// Elektronik-Gehäuse: Schrauben, Platinen und Stellen für den Lüfter (Texte box.caseScrew.*, box.caseBoard.*, box.caseOn.*)
const CASE_SCREWS: [&str; 3] = ["m3", "m4", "wood"];
const CASE_BOARD_IDS: [&str; 6] = ["none", "uno", "nano", "pi", "zero", "own"];
const CASE_FAN_ON: [&str; 5] = ["lid", "back", "left", "right", "front"];
const CASE_PLUG_ON: [&str; 5] = ["none", "back", "left", "right", "front"];

fn defaults() -> Opts {
    Opts { w: 100.0, d: 80.0, h: 50.0, inner: false, t: 3.0, finger: 9.0, kerf: 0.1, kind: "closed".into(), nx: 1.0, ny: 2.0, overhang: 5.0, shelves: 2.0, radius: 15.0, sides: 6.0, tool: 0.0, rows: 3.0, cols: 2.0, cells: String::new(), rowsz: Vec::new(), colsz: Vec::new(), top: "none".into(), toph: 40.0, drx: 1.0, dry: 1.0, base: "none".into(), baseh: 15.0, magnet: 0.0, labels: String::new(), label_font: crate::textshape::SINGLE_LINE_FONT.into(), label_bold: false, label_h: 10.0, label_inner: "engrave".into(), hang: 0.0, grip: "slot".into(), knob: 4.0, stack: false, cable: 0.0, lip: 0.0, lid_text: String::new(), lid_h: 15.0, lid_at: "lid".into(), fit: false, pat: "none".into(), pat_on: "ends".into(), pat_size: 12.0, pat_web: 3.0, pat_mid: true, pat_own: Vec::new(), ins_cols: 1.0, ins_rows: 1.0, ins_h: 0.0, ins_what: "cells".into(), rack: [8.5, 4.0, 0.0], cells_own: Default::default(), lift_size: "none".into(), lift: LiftOpts::default(), side_grip: "none".into(), duo_open: false, lock: 0.0, lid_grip: "none".into(), card: false, dr_gap: 1.0, dr_front: "double".into(), win: false, win_rim: 15.0, file_low: 35.0, file_cut: "curve".into(), file_grip: true, bin_low: 50.0, bin_cut: "straight".into(), chest_lid: 40.0, case: CaseOpts::default(), caddy: CaddyOpts::default(), steps: StepOpts::default(), feeder: FeederOpts::default(), merge: String::new(), dr_div: String::new(), base_cut: "step".into(), flat_cols: 3.0, flat_rows: 2.0, flat: FlatOpts::default() }
}

pub struct BoxGen {
    o: Opts,
    /// ausgewähltes Fach im Plan von oben und im Plan des Schranks (wird nicht gespeichert)
    sel: [boxplan::Sel; 2],
    /// Hinweis nach dem Laden eines eigenen Bildes (Textschlüssel, leer = keiner)
    own_msg: &'static str,
}

impl Default for BoxGen {
    fn default() -> Self {
        BoxGen { o: defaults(), sel: [[0, 0], [0, usize::MAX]], own_msg: "" }
    }
}

/// gilt ein Thema als gewählt? „own“ nur mit geladenem Bild
fn theme_ok(o: &Opts) -> bool {
    if o.pat == "own" {
        o.pat_own.len() >= 3
    } else {
        crate::boxpattern::theme(&o.pat).is_some()
    }
}

/// eigenes Bild aus SVG-Konturen übernehmen; gibt den Hinweis zurück (leer = alles gut)
fn set_own(o: &mut Opts, rings: &[Vec<[f64; 2]>]) -> &'static str {
    match crate::boxpattern::own_tile(rings) {
        Some((ring, pieces)) => {
            o.pat_own = ring;
            o.pat = "own".into();
            if pieces > 1 { "box.patOwnPieces" } else { "" }
        }
        None => "box.patOwnNone",
    }
}

/// SVG-Datei wählen und ihre Konturen lesen (None = abgebrochen)
fn pick_svg() -> Option<Vec<Vec<[f64; 2]>>> {
    let exts = crate::import::dialog_exts(&["svg"]);
    let list: Vec<&str> = exts.iter().map(String::as_str).collect();
    let p = crate::filedlg::FileDialog::new().add_filter("SVG", &list).pick_file()?;
    let ok = std::fs::metadata(&p).is_ok_and(|m| m.len() <= crate::import::MAX_FILE);
    let text = ok.then(|| std::fs::read(&p).ok()).flatten().map(|b| crate::import::decode_text(&b)).unwrap_or_default();
    Some(super::name_gen::svg_rings(&text))
}

fn is_flex(ty: &str) -> bool {
    ty == "flex" || ty == "flexcup"
}

impl Opts {
    /// wie read() im Fenster: Zahlen ab 0, ganze Zahlen gerundet, Grenzen, Fräser nur wo er etwas tut
    fn norm(&self) -> Opts {
        let mut o = self.clone();
        for v in [&mut o.w, &mut o.d, &mut o.h, &mut o.t, &mut o.finger, &mut o.kerf, &mut o.nx, &mut o.ny, &mut o.overhang, &mut o.shelves, &mut o.radius, &mut o.sides, &mut o.tool] {
            *v = if v.is_finite() { v.clamp(0.0, MAX) } else { 0.0 };
        }
        o.kerf = o.kerf.min(5.0);
        o.nx = js_round(o.nx).min(100.0);
        o.ny = js_round(o.ny).min(100.0);
        o.shelves = 20f64.min(js_round(o.shelves));
        o.sides = 3f64.max(12f64.min(js_round(o.sides)));
        o.rows = 1f64.max(10f64.min(js_round(if o.rows.is_finite() { o.rows } else { 1.0 })));
        o.cols = 1f64.max(10f64.min(js_round(if o.cols.is_finite() { o.cols } else { 1.0 })));
        // je Fach genau ein Zeichen: nur 'd' oder 'o', fehlende Fächer bekommen eine Schublade
        let n = (o.rows * o.cols) as usize;
        let mut cells: Vec<char> = o.cells.chars().map(|c| if matches!(c, 'o' | 'l' | 'r' | 'b') { c } else { 'd' }).take(n).collect();
        cells.resize(n, 'd');
        o.cells = cells.into_iter().collect();
        for (v, k) in [(&mut o.rowsz, o.rows as usize), (&mut o.colsz, o.cols as usize)] {
            v.resize(k, 1.0);
            for x in v.iter_mut() {
                *x = if x.is_finite() { x.clamp(0.1, 10.0) } else { 1.0 };
            }
        }
        if !KIT_TOPS.contains(&o.top.as_str()) {
            o.top = "none".into();
        }
        if !CUTS.contains(&o.base_cut.as_str()) {
            o.base_cut = "step".into();
        }
        for v in [&mut o.flat_cols, &mut o.flat_rows] {
            *v = if v.is_finite() { js_round(*v).clamp(1.0, 10.0) } else { 1.0 };
        }
        if !FLAT_LIDS.contains(&o.flat.lid.as_str()) {
            o.flat.lid = "none".into();
        }
        if !(o.flat.under.is_finite() && o.flat.under >= 0.0) {
            o.flat.under = 0.0;
        }
        if !(o.toph.is_finite() && o.toph >= 0.0) {
            o.toph = 0.0;
        }
        o.label_h = if o.label_h.is_finite() { o.label_h.clamp(3.0, 30.0) } else { 10.0 };
        if o.label_font.trim().is_empty() {
            o.label_font = crate::textshape::SINGLE_LINE_FONT.into();
        }
        if !GRIPS.contains(&o.grip.as_str()) {
            o.grip = "slot".into();
        }
        if !DR_FRONTS.contains(&o.dr_front.as_str()) {
            o.dr_front = "double".into();
        }
        o.dr_gap = if o.dr_gap.is_finite() { o.dr_gap.clamp(0.2, 5.0) } else { 1.0 };
        o.win_rim = if o.win_rim.is_finite() { o.win_rim.clamp(5.0, 200.0) } else { 15.0 };
        o.file_low = if o.file_low.is_finite() { o.file_low.clamp(10.0, 90.0) } else { 35.0 };
        if !FILE_CUTS.contains(&o.file_cut.as_str()) {
            o.file_cut = "curve".into();
        }
        o.bin_low = if o.bin_low.is_finite() { o.bin_low.clamp(10.0, 90.0) } else { 50.0 };
        o.chest_lid = if o.chest_lid.is_finite() { o.chest_lid.clamp(15.0, 70.0) } else { 40.0 };
        let (c, z) = (&mut o.case, CaseOpts::default());
        for (v, lo, hi, d) in [
            (&mut c.own_x, 1.0, 1000.0, z.own_x), (&mut c.own_y, 1.0, 1000.0, z.own_y), (&mut c.own_d, 0.5, 12.0, z.own_d),
            (&mut c.dx, -500.0, 500.0, 0.0), (&mut c.dy, -500.0, 500.0, 0.0), (&mut c.turn, 0.0, 270.0, 0.0),
            (&mut c.cables, 0.0, 12.0, z.cables), (&mut c.cable_d, 2.0, 60.0, z.cable_d),
            (&mut c.plug_w, 1.0, 1000.0, z.plug_w), (&mut c.plug_h, 1.0, 1000.0, z.plug_h), (&mut c.plug_x, -500.0, 500.0, 0.0), (&mut c.plug_z, 0.0, 500.0, z.plug_z),
        ] {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { d };
        }
        c.turn = js_round(c.turn / 90.0) * 90.0;
        c.cables = js_round(c.cables);
        if !CASE_FANS.iter().any(|f| f[0] == c.fan) {
            c.fan = 0.0;
        }
        for (v, list, d) in [(&mut c.screw, &CASE_SCREWS[..], z.screw), (&mut c.board, &CASE_BOARD_IDS[..], z.board), (&mut c.fan_on, &CASE_FAN_ON[..], z.fan_on), (&mut c.cable_on, &CASE_WALLS[..], z.cable_on), (&mut c.plug_on, &CASE_PLUG_ON[..], z.plug_on)] {
            if !list.contains(&v.as_str()) {
                *v = d;
            }
        }
        if !INS_WHATS.contains(&o.ins_what.as_str()) {
            o.ins_what = "cells".into();
        }
        let clean = |v: f64, lo: f64, hi: f64, or: f64| if v.is_finite() { v.clamp(lo, hi) } else { or };
        o.rack = [clean(o.rack[0], 2.0, 100.0, 8.5), clean(o.rack[1], 1.5, 50.0, 4.0), clean(o.rack[2], 0.0, 1000.0, 0.0)];
        if !SIDE_GRIPS.contains(&o.side_grip.as_str()) {
            o.side_grip = "none".into();
        }
        if !LIFTS.contains(&o.lift_size.as_str()) {
            o.lift_size = "none".into();
        }
        let (c, z) = (&mut o.lift, LiftOpts::default());
        for (v, lo, hi, d) in [(&mut c.h, 5.0, 500.0, z.h), (&mut c.cols, 1.0, 10.0, z.cols), (&mut c.rows, 1.0, 10.0, z.rows)] {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { d };
        }
        (c.cols, c.rows) = (js_round(c.cols), js_round(c.rows));
        let (c, z) = (&mut o.caddy, CaddyOpts::default());
        for (v, lo, hi, d) in [(&mut c.cols, 1.0, 8.0, z.cols), (&mut c.rows, 1.0, 4.0, z.rows), (&mut c.up, 0.0, 1000.0, z.up), (&mut c.rod, 4.0, 60.0, z.rod)] {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { d };
        }
        c.cols = js_round(c.cols);
        c.rows = js_round(c.rows);
        if !CADDY_GRIPS.contains(&c.grip.as_str()) {
            c.grip = z.grip;
        }
        let (c, z) = (&mut o.steps, StepOpts::default());
        let whole = |v: f64, lo: f64, hi: f64, d: f64| if v.is_finite() { js_round(v).clamp(lo, hi) } else { d };
        c.rows = whole(c.rows, 2.0, 5.0, z.rows);
        c.low = if c.low.is_finite() { c.low.clamp(10.0, 90.0) } else { z.low };
        for (v, d) in c.cols.iter_mut().zip(z.cols) {
            *v = whole(*v, 1.0, 12.0, d);
        }
        let (c, z) = (&mut o.feeder, FeederOpts::default());
        c.cols = whole(c.cols, 1.0, 6.0, z.cols);
        for (v, lo, hi, d) in [(&mut c.tray, 10.0, 300.0, z.tray), (&mut c.lip, 5.0, 300.0, z.lip), (&mut c.gap, 5.0, 150.0, z.gap), (&mut c.angle, 20.0, 50.0, z.angle)] {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { d };
        }
        if !FILE_CUTS.contains(&o.bin_cut.as_str()) {
            o.bin_cut = "straight".into();
        }
        o.knob = if o.knob.is_finite() { o.knob.clamp(2.0, 12.0) } else { 4.0 };
        o.lid_h = if o.lid_h.is_finite() { o.lid_h.clamp(3.0, 80.0) } else { 15.0 };
        if !LABEL_INNERS.contains(&o.label_inner.as_str()) {
            o.label_inner = "engrave".into();
        }
        if !KIT_BASES.contains(&o.base.as_str()) {
            o.base = "none".into();
        }
        for v in [&mut o.baseh, &mut o.magnet, &mut o.hang, &mut o.lock, &mut o.cable, &mut o.lip] {
            if !(v.is_finite() && *v >= 0.0) {
                *v = 0.0;
            }
        }
        for v in [&mut o.drx, &mut o.dry] {
            *v = 1f64.max(6f64.min(js_round(if v.is_finite() { *v } else { 1.0 })));
        }
        if is_flex(&o.kind) || o.kind == "money" {
            o.tool = 0.0;
        }
        o
    }
    /// wohin das Muster kommt, wenn eins gewählt ist und diese Art es kann (ohne Deckel: „Deckel“ heißt kurze Wände)
    fn pattern_on(&self) -> Option<String> {
        let (lid, walls) = self.pattern_spots();
        if self.pat == "none" || !theme_ok(self) || !(lid || walls) {
            return None;
        }
        Some(if !lid && self.pat_on == "lid" { "ends".into() } else { self.pat_on.clone() })
    }

    /// Stehsammler oder Sichtlagerkasten (Seiten schräg geschnitten, Etikett vorne)?
    fn slanted(&self) -> bool {
        matches!(self.kind.as_str(), "file" | "bin")
    }

    /// Sichtfenster gewählt und bei dieser Art möglich?
    fn has_window(&self) -> bool {
        self.win && self.window_lid()
    }
    /// Deckel, in den ein Sichtfenster passt (beim Baukasten der Deckel des Aufsatzes; nicht bei zwei Klappdeckeln)?
    fn window_lid(&self) -> bool {
        let k = match self.kind.as_str() {
            "kit" => crate::boxflat::lid_kind(&self.top),
            "kitflat" => crate::boxflat::lid_kind(&self.flat.lid),
            k => k,
        };
        WINDOW_KINDS.contains(&k)
    }

    /// Schrank mit Fächern: der stehende Baukasten oder der Teil mit Schubladen unter dem liegenden
    fn has_kit(&self) -> bool {
        self.kind == "kit" || (self.kind == "kitflat" && self.flat.under > 0.0)
    }
    /// Baukasten mit einem Deckel zum Abheben
    fn lift_lid(&self) -> bool {
        (self.kind == "kit" && self.top == "lift") || (self.kind == "kitflat" && self.flat.lid == "lift")
    }
    /// Deckel mit eigenem Griff?
    fn has_lid_grip(&self) -> bool {
        GRIP_LIDS.contains(&self.kind.as_str()) || (self.kind == "kitflat" && self.lift_lid())
    }
    /// Verschluss vorne möglich?
    fn has_lock(&self) -> bool {
        LOCK_KINDS.contains(&self.kind.as_str()) || (self.kind == "kitflat" && matches!(self.flat.lid.as_str(), "hinge" | "duo"))
    }

    /// Füße oder Sockel möglich? (Baukästen, die einfachen Kisten und die Schatzkiste)
    fn has_base(&self) -> bool {
        matches!(self.kind.as_str(), "kit" | "kitflat" | "chest") || BASE_KINDS.contains(&self.kind.as_str())
    }

    /// Einsatz mit Fächern gewählt und bei dieser Art möglich?
    fn has_insert(&self) -> bool {
        self.insert_kind().is_some() && self.ins_what == "cells" && (self.ins_cols > 1.0 || self.ins_rows > 1.0)
    }

    /// Einsatz mit Löchern statt Fächern?
    fn has_rack(&self) -> bool {
        self.insert_kind().is_some() && self.ins_what == "holes"
    }

    /// Fächer, die man selbst einteilen kann (feste Wände oder loser Einsatz)?
    fn has_cells(&self) -> bool {
        self.kind == "kitflat" || CELL_KINDS.contains(&self.kind.as_str()) || self.has_insert()
    }

    /// die Kiste, in die ein loser Einsatz kommt: diese Art – beim Baukasten der Aufsatz oben
    fn insert_kind(&self) -> Option<&'static str> {
        let k = if self.kind == "kit" {
            if self.top == "none" {
                return None;
            }
            crate::boxflat::lid_kind(&self.top)
        } else if self.kind == "chest" {
            // Schatzkiste: der Einsatz steht im offenen Unterteil, der runde Deckel schwenkt nach hinten weg
            "open"
        } else if self.kind == "hingeduo" {
            // zwei Klappdeckel: mit Einsatz steht in der Mitte keine Wand, die Deckel liegen auf zwei Leisten
            DUO_RAIL
        } else {
            // (der liegende Baukasten hat seine eigene Karte mit dem Plan)
            TYPES.iter().copied().find(|t| *t == self.kind)?
        };
        insert_room(k, 100.0, 3.0).map(|_| k)
    }

    /// kann hier ein Tablett zum Herausnehmen hinein? (dort, wo auch ein Einsatz steht und der Deckel den Weg frei macht)
    fn lift_kind(&self) -> bool {
        let flat = (self.kind == "kitflat").then(|| crate::boxflat::lid_kind(&self.flat.lid));
        self.insert_kind().or(flat).is_some_and(|k| LIFT_KINDS.contains(&k))
    }
    fn has_side_grip(&self) -> bool {
        self.side_grip_kind() && self.side_grip != "none"
    }
    fn side_grip_kind(&self) -> bool {
        self.kind == "kitflat" || SIDE_GRIP_KINDS.contains(&self.kind.as_str())
    }
    fn has_lift(&self) -> bool {
        self.lift_kind() && self.lift_size != "none"
    }

    /// wohin ein Muster darf (wie boxgen::pattern_spots); die Schublade mit einfacher Front hat keine Blende dafür
    fn pattern_spots(&self) -> (bool, bool) {
        if self.kind == "drawer" && self.dr_front == "single" {
            return (false, false);
        }
        pattern_spots(&self.kind)
    }

    fn calc(&self) -> BoxOptions {
        let flat = self.kind == "kitflat";
        BoxOptions {
            w: self.w,
            d: self.d,
            h: self.h,
            inner: self.inner,
            t: self.t,
            finger: self.finger,
            lid: LIDDED.contains(&self.kind.as_str()),
            kerf: self.kerf,
            kind: Some(self.kind.clone()),
            nx: Some(self.nx),
            ny: Some(self.ny),
            overhang: Some(self.overhang),
            shelves: Some(self.shelves),
            radius: Some(self.radius),
            sides: Some(self.sides),
            tool: Some(self.tool),
            rows: Some(self.rows),
            cols: Some(self.cols),
            cells: Some(self.cells.clone()),
            rowsz: Some(self.rowsz.clone()),
            colsz: Some(self.colsz.clone()),
            top: Some(self.top.clone()),
            toph: Some(self.toph),
            // nur der Baukasten teilt seine Schubladen; eine einzelne Schublade bleibt wie sie ist
            drx: self.has_kit().then_some(self.drx),
            dry: self.has_kit().then_some(self.dry),
            merge: (self.has_kit() && !self.merge.trim().is_empty()).then(|| self.merge.clone()),
            dr_div: (self.has_kit() && !self.dr_div.trim().is_empty()).then(|| self.dr_div.clone()),
            base_cut: (self.has_base() && (self.base == "walls" || (self.base == "feet" && self.base_cut != "step"))).then(|| self.base_cut.clone()),
            flat: flat.then(|| self.flat.clone()),
            base: self.has_base().then(|| self.base.clone()),
            baseh: self.has_base().then_some(self.baseh),
            magnet: self.has_kit().then_some(self.magnet),
            hang: (self.kind == "kit" || self.kind == "bin" || self.kind == "feeder" || BASE_KINDS.contains(&self.kind.as_str())).then_some(self.hang),
            cable: self.has_kit().then_some(self.cable),
            lip: self.has_kit().then_some(self.lip),
            stack: (((self.kind == "kit" && self.top == "none") || matches!(self.kind.as_str(), "open" | "handle")) && self.stack && self.base == "none").then_some(true),
            // Griff nur, wo es Schubladen gibt; das Griffloch ist der Standard und bleibt ohne Angabe
            grip: ((self.has_kit() || DRAWER_KINDS.contains(&self.kind.as_str())) && self.grip != "slot").then(|| self.grip.clone()),
            knob: ((self.has_kit() || DRAWER_KINDS.contains(&self.kind.as_str())) && self.grip == "knob").then_some(self.knob),
            // Luft nur bei Schrank und Baukasten (die einzelne Schublade hat keinen Schrank um sich); 1 mm und doppelt bleiben ohne Angabe
            dr_gap: ((self.has_kit() || self.kind == "cabinet") && (self.dr_gap - 1.0).abs() > 1e-9).then_some(self.dr_gap),
            dr_front: ((self.has_kit() || DRAWER_KINDS.contains(&self.kind.as_str())) && self.dr_front == "single").then(|| self.dr_front.clone()),
            pattern: self.pattern_on().map(|_| self.pat.clone()),
            pattern_on: self.pattern_on(),
            pattern_size: self.pattern_on().map(|_| self.pat_size),
            pattern_web: self.pattern_on().map(|_| self.pat_web),
            pattern_mid: self.pattern_on().map(|_| self.pat_mid),
            pattern_own: (self.pattern_on().is_some() && self.pat == "own").then(|| self.pat_own.clone()),
            ins_cols: if flat { Some(self.flat_cols) } else { self.has_insert().then_some(self.ins_cols) },
            ins_rows: if flat { Some(self.flat_rows) } else { self.has_insert().then_some(self.ins_rows) },
            ins_h: ((flat || self.has_insert()) && self.ins_h > 0.0).then_some(self.ins_h),
            walls: self.cells_own.calc().filter(|_| self.has_cells()),
            lift: self.has_lift().then(|| LiftOpts { size: self.lift_size.clone(), ..self.lift.clone() }),
            // Stehsammler: immer auf den hohen Rücken (vorne) – eine Gravur steht dort neben dem Halter
            // Stehsammler und Sichtlagerkasten: immer vorne (Rücken bzw. Front) – eine Gravur steht dort neben dem Halter
            card_on: (self.card && (BASE_KINDS.contains(&self.kind.as_str()) || self.slanted())).then(|| {
                let front_text = !self.lid_text.trim().is_empty() && engrave_target(self).is_some_and(|(_, n)| n == "front");
                if front_text && !self.slanted() { "back" } else { "front" }.to_string()
            }),
            // mit Sichtfenster ist in der Mitte des Deckels kein Platz für einen Griff
            lid_grip: (self.has_lid_grip() && self.lid_grip != "none" && !self.has_window()).then(|| self.lid_grip.clone()),
            side_grip: self.has_side_grip().then(|| self.side_grip.clone()),
            duo_open: (self.kind == "hingeduo" && self.duo_open).then_some(true),
            side_free: None,
            lid_top: None,
            rack: self.has_rack().then_some(self.rack),
            lock: self.has_lock().then_some(self.lock),
            window: self.has_window().then_some(self.win_rim),
            // Gravur auf dem Deckel mit Fenster: vorne bleibt ein Streifen für die Schrift frei (Schrift + Rand)
            window_text: (self.has_window() && !self.lid_text.trim().is_empty() && engrave_target(self).is_some_and(|t| t.0 == "lid")).then_some(self.lid_h + 6.0),
            file_low: match self.kind.as_str() {
                "file" => Some(self.file_low),
                "bin" => Some(self.bin_low),
                _ => None,
            },
            file_cut: match self.kind.as_str() {
                "file" => Some(self.file_cut.clone()),
                "bin" => Some(self.bin_cut.clone()),
                _ => None,
            },
            file_grip: (self.kind == "file").then_some(self.file_grip),
            chest_lid: (self.kind == "chest").then_some(self.chest_lid),
            case: (self.kind == "case").then(|| self.case.clone()),
            caddy: (self.kind == "caddy").then(|| self.caddy.clone()),
            steps: (self.kind == "steps").then(|| self.steps.clone()),
            feeder: (self.kind == "feeder").then(|| self.feeder.clone()),
            // Gravur auf einer gemusterten Platte: dort einen Streifen für die Schrift freilassen (Schrift + Rand)
            pattern_keep: self.pattern_on().and_then(|_| (!self.lid_text.trim().is_empty()).then(|| engrave_target(self)).flatten()).map(|(_, n)| (n.to_string(), self.lid_h + 6.0)),
        }
    }
}

/// Aufsatz oben auf dem Baukasten
const KIT_TOPS: [&str; 6] = ["none", "open", "lift", "hinge", "duo", "slide"];
/// eine Zeile der Teileliste: gleiche Teile (Name und Maß auf 0,1 mm) zusammengefasst, Maß mit dem längeren zuerst
#[derive(Debug, PartialEq)]
struct Part {
    name: String,
    w: f64,
    h: f64,
    n: usize,
}

/// Teileliste in der Reihenfolge, in der die Teile zuerst vorkommen
fn parts_list(ps: &[Panel]) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    for pn in ps {
        let r = |v: f64| (v * 10.0).round() / 10.0;
        let (w, h) = (r(pn.w.max(pn.h)), r(pn.w.min(pn.h)));
        match out.iter_mut().find(|q| q.name == pn.name && q.w == w && q.h == h) {
            Some(q) => q.n += 1,
            None => out.push(Part { name: pn.name.clone(), w, h, n: 1 }),
        }
    }
    out
}

/// Griffe der Schubladen (Texte box.grip.*)
const GRIPS: [&str; 4] = ["slot", "notch", "knob", "none"];
/// Arten mit Schubladen
const DRAWER_KINDS: [&str; 3] = ["drawer", "cabinet", "kit"];

/// Front der Schubladen (Texte box.drFront.*)
const DR_FRONTS: [&str; 2] = ["double", "single"];
/// Stehsammler: Schnitt der Seitenwände
const FILE_CUTS: [&str; 2] = ["curve", "straight"];

fn grip_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts) {
    pick(ui, tx, "bx-drf", tx.t("box.drFront"), &mut o.dr_front, &DR_FRONTS, "box.drFront.");
    if o.dr_front == "single" {
        hint(ui, tx.t("box.drFrontTip"));
    }
    if o.kind != "drawer" {
        num(ui, tx.t("box.drGap"), &mut o.dr_gap, 0.2, 5.0, 0.1, "mm");
        hint(ui, tx.t("box.drGapTip"));
    }
    pick(ui, tx, "bx-grip", tx.t("box.grip"), &mut o.grip, &GRIPS, "box.grip.");
    if o.grip == "knob" {
        num(ui, tx.t("box.knob"), &mut o.knob, 2.0, 12.0, 0.5, "mm");
        hint(ui, tx.t("box.knobTip"));
    }
}

/// Platten, die auch gedreht nicht aufs Bett passen (Maße mit Schnittspalt): Anzahl und die größte (lang × kurz)
fn off_bed(ps: &[Panel], bed: [f64; 2]) -> Option<(usize, [f64; 2])> {
    if !(bed[0] > 0.0 && bed[1] > 0.0) {
        return None;
    }
    let (bl, bs) = (bed[0].max(bed[1]) + 0.01, bed[0].min(bed[1]) + 0.01);
    let mut n = 0;
    let mut big = [0.0f64; 2];
    for pn in ps {
        let span = |f: fn(&crate::boxgen::Pt2) -> f64| pn.pts.iter().map(f).fold(f64::MIN, f64::max) - pn.pts.iter().map(f).fold(f64::MAX, f64::min);
        let (w, h) = (span(|q| q.x), span(|q| q.y));
        let (l, s) = (w.max(h), w.min(h));
        if l > bl || s > bs {
            n += 1;
            if l * s > big[0] * big[1] {
                big = [l, s];
            }
        }
    }
    (n > 0).then_some((n, big))
}

/// Gravuren in die fertigen Teile: dieselbe Verschiebung wie der Umriss der Platte
fn engrave_marks(parts: &mut [super::Part], ps: &[Panel], marks: &[LabelMark], inner: &str) {
    for m in marks {
        let (Some(q), Some(o)) = (parts[m.idx].lines.first().and_then(|l| l.pts.first()), ps[m.idx].pts.first()) else { continue };
        let d = [q[0] - o.x, q[1] - o.y];
        parts[m.idx].lines.extend(m.lines.iter().map(|l| Line::open(l.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), "engrave")));
        let mode = if inner == "score" { "engrave" } else { "engraveArea" };
        parts[m.idx].lines.extend(super::boxkit::area_lines(&m.area, d).into_iter().map(|l| Line { mode, ..l }));
    }
}

/// Schnittspalt als Gravur auf jeder stehenden Platte des Probestücks (über der Zinkenreihe); zweiter Wert: Schrift fehlte
fn fit_labels(ps: &[Panel], b: &Opts, kerfs: &[f64; 3]) -> Result<(Vec<LabelMark>, bool), crate::fontlib::Fail> {
    let mut missing = false;
    let mut out = vec![];
    for (n, i) in (0..ps.len()).filter(|&i| ps[i].name == "fitA").enumerate() {
        let pn = &ps[i];
        let txt = to_fixed(kerfs[n.min(2)], 2);
        if let Some(m) = fit_label(i, &txt, b, [3.0, pn.w - 3.0, b.t + 3.0, pn.h - 3.0], 8.0, &mut missing)? {
            out.push(m);
        }
    }
    Ok((out, missing))
}

/// Probestück statt der Kiste: drei Ecken mit verschiedenem Schnittspalt, der Wert steht darauf
fn fit_build(b: &Opts, c: &Ctx) -> Out {
    let tx = c.tx;
    let kerfs = fit_kerfs(b.kerf);
    let ps = fit_test_panels(b.t, b.finger, &kerfs, b.tool);
    let mut parts = panel_parts(&ps, tx, "box.fitPart", c.bed[0]);
    let mut warn = vec![];
    match fit_labels(&ps, b, &kerfs) {
        Ok((marks, missing)) => {
            engrave_marks(&mut parts, &ps, &marks, &b.label_inner);
            if missing {
                warn.push(tx.tv("text.fontMissing", &[("font", b.label_font.clone()), ("fallback", crate::textshape::FALLBACK_FONT.into())]));
            }
        }
        Err(crate::fontlib::Fail::Load(e)) => warn.push(tx.tv("text.fontLoadError", &[("e", e)])),
        Err(_) => warn.push(tx.t("nat.fontsMissing")),
    }
    let k = |i: usize| to_fixed(kerfs[i], 2);
    Out {
        parts,
        layout: Layout::Keep,
        info: vec![tx.tv("box.fitInfo", &[("a", k(0)), ("b", k(1)), ("c", k(2))])],
        warn,
        done: tx.tv("box.done", &[("n", ps.len().to_string())]),
    }
}

/// Kisten mit abnehmbarem Deckel (lidOuter) und die Griffe dafür
const GRIP_LIDS: [&str; 5] = ["lidbox", "traylid", "pulltop", "flex", "feeder"];
const LID_GRIPS: [&str; 3] = ["none", "hole", "bar"];
/// loser Einsatz: Fächer oder Löcher (Texte box.insWhat.*)
const INS_WHATS: [&str; 2] = ["cells", "holes"];
/// Tragegriffe an den Seiten: Grifflöcher oder aufgesetzte Bügel (Texte box.sideGrip.*)
const SIDE_GRIPS: [&str; 3] = ["none", "hole", "bar"];

/// wohin das Lochmuster kommt: Deckel, Deckel + kurze Wände, Deckel + alle Wände
const PATTERN_ON: [&str; 3] = ["lid", "ends", "all"];

/// so viele Zeichen fasst die Gravur auf dem Deckel
const MAX_LID_TEXT: usize = 60;

/// Schrift-Felder (gemeinsam für Schubladen-Beschriftung und Deckel-Gravur)
fn font_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts) {
    ui.label(tx.t("text.font"));
    crate::textwin::font_combo(ui, tx, "bx-lf", &mut o.label_font);
    ui.end_row();
    if o.label_font != crate::textshape::SINGLE_LINE_FONT {
        check(ui, tx.t("text.bold"), &mut o.label_bold);
        pick(ui, tx, "bx-li", tx.t("ch.inner"), &mut o.label_inner, &LABEL_INNERS, "orn.inner.");
    }
}

/// so viele Zeichen fasst die Beschriftung der Schubladen
const MAX_LABELS: usize = 400;

/// wie der Text einer Umriss-Schrift graviert wird (Texte orn.inner.*)
const LABEL_INNERS: [&str; 2] = ["engrave", "score"];

/// Beschriftung einer Schubladen-Front (Platten-Maße): Einzellinien-Schrift als offene Linien, Umriss-Schrift als Fläche
struct LabelMark {
    idx: usize,
    lines: Vec<Vec<[f64; 2]>>,
    area: crate::polyclip::Multi,
}

impl LabelMark {
    /// Ringe für die 3D-Ansicht (gefüllt nach gerade/ungerade): Striche als schmale Streifen, Fläche wie sie ist,
    /// bei „score“ der Umriss als Strich
    fn rings3d(&self, inner: &str) -> Vec<Vec<[f64; 2]>> {
        let mut out = if self.lines.is_empty() { vec![] } else { strokes(&self.lines, 0.3) };
        let rings = self.area.iter().flatten();
        if inner == "score" {
            let closed: Vec<Vec<[f64; 2]>> = rings.map(|r| r.iter().chain(r.first()).copied().collect()).collect();
            out.extend(strokes(&closed, 0.2));
        } else {
            out.extend(rings.cloned());
        }
        out
    }
}

struct Labels {
    marks: Vec<LabelMark>,
    /// Texte ohne Platz (unter 3 mm Schrifthöhe)
    small: usize,
    /// die Schrift fehlt, Ersatzschrift genommen
    missing: bool,
    /// die Deckel-Gravur hatte keinen Platz
    lid_small: bool,
}

/// Baukasten: Beschriftung je Schublade als Gravur auf der Front, unter dem Griffloch, mittig, höchstens `label_h` hoch;
/// Reihenfolge der Fronten von oben links nach unten rechts
fn drawer_labels(ps: &[Panel], o: &Opts) -> Result<Labels, crate::fontlib::Fail> {
    // Schubladenfronten und Leisten offener Fächer (beide liegen wie die Front: Schrift außen richtig herum)
    let lip = |i: usize| ps[i].name == "kitLip";
    // einfache Front: die Vorderwand der Schublade (sie steht vorne bündig, y = 0); ihre Zinken bleiben frei
    let wall = |i: usize| o.dr_front == "single" && ps[i].name == "drEnd" && ps[i].at.is_some_and(|a| a.o[1].abs() < 1e-6);
    let mut fronts: Vec<usize> = (0..ps.len()).filter(|&i| (ps[i].name == "drPlate" || lip(i) || wall(i)) && ps[i].at.is_some()).collect();
    // Höhe des Fachbodens: die Leiste beginnt eine Brettstärke tiefer (ihre Zapfen stecken im Brett)
    let foot = |i: usize| if lip(i) { ps[i].pts.iter().map(|q| q.y).filter(|y| *y > 1e-6).fold(f64::MAX, f64::min) } else { 0.0 };
    let key = |i: &usize| ps[*i].at.as_ref().map(|a| (a.o[2] + foot(*i), a.o[0])).unwrap_or_default();
    // oben zuerst (z groß), dann von links (x klein); kleine Rechen-Unterschiede zählen als gleiche Reihe
    fronts.sort_by(|a, b| {
        let ((za, xa), (zb, xb)) = (key(a), key(b));
        if (za - zb).abs() > 0.5 { zb.total_cmp(&za) } else { xa.total_cmp(&xb) }
    });
    let mut out = Labels { marks: Vec::new(), small: 0, missing: false, lid_small: false };
    // Schubladen nur im Baukasten (das Feld gibt es nur dort)
    let fronts = if o.has_kit() { fronts } else { vec![] };
    for (i, txt) in fronts.into_iter().zip(o.labels.split(super::COMMA).map(str::trim)) {
        if txt.is_empty() {
            continue;
        }
        let pn = &ps[i];
        let margin = 2.5;
        // Platz unter dem Griffloch (ohne Griffloch: die ganze Front)
        // (eine Mulde oben steckt im Umriss: dessen Punkte zwischen Unter- und Oberkante)
        // (bei der Leiste: über den Zapfen bis zur Oberkante; bei der Vorderwand: innerhalb der Zinken)
        let (lo, side) = if wall(i) { (o.t, o.t) } else { (foot(i), 0.0) };
        let dip = pn.pts.iter().filter(|q| q.y > lo + 1e-6 && q.y < pn.h - 1e-6 && q.x > side + 1e-6 && q.x < pn.w - side - 1e-6).map(|q| q.y);
        let top = pn.holes.iter().flatten().flat_map(|h| h.iter().map(|q| q.y)).chain(dip).fold(pn.h, f64::min);
        match fit_label(i, txt, o, [side + 2.0 * margin, pn.w - side - 2.0 * margin, lo + margin, top - margin], o.label_h, &mut out.missing)? {
            Some(m) => out.marks.push(m),
            None => out.small += 1,
        }
    }
    // Gravur auf dem Deckel (andere Kistenarten)
    if let Some(i) = lid_panel(ps, o) {
        match lid_room(&ps[i], o.t, &card_spots(ps, i, o.t)).map(|r| fit_label(i, o.lid_text.trim(), o, r, o.lid_h, &mut out.missing)).transpose()?.flatten() {
            Some(m) => out.marks.push(m),
            None => out.lid_small = true,
        }
    }
    Ok(out)
}

/// Text mittig in das Rechteck `[x0, x1, y0, y1]` der Platte `i`, höchstens `max_h` hoch (10 mm Schrift = Faktor 1);
/// `None`, wenn er dort unter 3 mm klein würde
fn fit_label(i: usize, txt: &str, o: &Opts, [x0, x1, y0, y1]: [f64; 4], max_h: f64, missing: &mut bool) -> Result<Option<LabelMark>, crate::fontlib::Fail> {
    let (room, wide) = (y1 - y0, x1 - x0);
    let p = crate::textshape::TextParams { height_mm: 10.0, ..crate::textshape::plate_params(txt, &o.label_font, o.label_bold, 140.0) };
    let (t, miss) = crate::fontlib::trace(&p, true)?;
    *missing |= miss;
    if t.loops.is_empty() || t.width <= 0.0 || t.height <= 0.0 || room <= 0.0 || wide <= 0.0 {
        return Ok(None);
    }
    // höchstens so hoch wie eingestellt, sonst so groß, wie Höhe und Breite erlauben
    let k = (room / t.height).min(wide / t.width).min(max_h / 10.0);
    if !(k * 10.0 >= 3.0 - 1e-9) {
        return Ok(None);
    }
    let (dx, dy) = ((x0 + x1) / 2.0 - k * t.width / 2.0, (y0 + y1) / 2.0 - k * t.height / 2.0);
    let place = |l: &Vec<[f64; 2]>| -> Vec<[f64; 2]> { l.iter().map(|q| [dx + k * q[0], dy + k * q[1]]).collect() };
    let mut m = LabelMark { idx: i, lines: Vec::new(), area: Vec::new() };
    if t.closed.iter().any(|c| !c) {
        m.lines = t.loops.iter().filter(|l| l.len() >= 2).map(place).collect();
    } else {
        // Umrisse: Buchstaben mit Löchern (o, e …) über gerade/ungerade zu einer Fläche
        let rings: Vec<crate::polyclip::Multi> = t.loops.iter().filter(|l| l.len() >= 3).map(|l| vec![vec![place(l)]]).collect();
        m.area = match rings.len() {
            0 => Vec::new(),
            1 => rings.into_iter().flatten().collect(),
            _ => crate::polyclip::run(crate::polyclip::Op::Xor, &rings).unwrap_or_default(),
        };
    }
    Ok(Some(m))
}

/// Kistenarten mit einem Deckel, dessen Laser-Seite außen liegt (geprüft im Test), und der Name dieses Deckels
const LID_KINDS: [(&str, &str); 11] = [
    ("closed", "top"), ("lidbox", "lidOuter"), ("pulltop", "lidOuter"), ("slide", "slideLid"), ("hingetop", "hingeLid"), ("traylid", "lidOuter"),
    ("jewel", "hingeLid"), ("flex", "lidOuter"), ("hex", "lidOuter"), ("slidebook", "bookCover"), ("case", "caseLid"),
];

/// Kistenarten, deren Vorderwand mit der Laser-Seite außen liegt (geprüft im Test), und deren Name; Schrank, Baukasten
/// und Buchbox haben die Beschriftung der Schubladen, das Regal ist vorne offen, die Laterne vorne fast ganz Fenster
const FRONT_KINDS: [(&str, &str); 25] = [
    ("closed", "front"), ("open", "front"), ("handle", "front"), ("planter", "front"), ("scoop", "front"), ("lidbox", "front"),
    ("pulltop", "front"), ("slide", "front"), ("hingetop", "front"), ("hingeduo", "front"), ("tray", "front"), ("traylid", "front"),
    ("jewel", "front"), ("drawer", "blende"), ("coin", "front"), ("tissue", "front"), ("bird", "front"), ("dice", "front"),
    ("file", "front"), ("bin", "front"), ("chest", "front"), ("case", "front"), ("caddy", "front"), ("steps", "front"),
    ("feeder", "feedFront"),
];
const ENGRAVE_AT: [&str; 2] = ["lid", "front"];

/// Name der Platte für die Gravur auf dem Deckel oder vorne. Liegender Baukasten: je nach Deckel (nicht bei zwei
/// Klappdeckeln – dort wäre der Text geteilt)
fn engrave_name(o: &Opts, at: &str) -> Option<&'static str> {
    let kind = if o.kind != "kitflat" {
        o.kind.as_str()
    } else if at == "lid" {
        crate::boxflat::lid_kind(&o.flat.lid)
    } else {
        "open"
    };
    let list: &[(&str, &str)] = if at == "lid" { &LID_KINDS } else { &FRONT_KINDS };
    list.iter().find(|(k, _)| *k == kind).map(|(_, n)| *n)
}
/// wo diese Art gravieren kann: Deckel und/oder vorne
fn engrave_spots(o: &Opts) -> Vec<&'static str> {
    ENGRAVE_AT.into_iter().filter(|a| engrave_name(o, a).is_some()).collect()
}

/// Ziel der Gravur: die gewählte Stelle, sonst die andere, die es bei dieser Art gibt
fn engrave_target(o: &Opts) -> Option<(&'static str, &'static str)> {
    let spots = engrave_spots(o);
    let at = spots.iter().find(|a| **a == o.lid_at).or(spots.first())?;
    // Schublade mit einfacher Front: die Vorderwand statt der Blende
    if o.kind == "drawer" && o.dr_front == "single" && *at == "front" {
        return Some(("front", "front"));
    }
    engrave_name(o, at).map(|n| (*at, n))
}

/// die Platte für die Gravur, wenn diese Art eine hat und ein Text da ist (bei zwei gleichnamigen die obere)
fn lid_panel(ps: &[Panel], o: &Opts) -> Option<usize> {
    let name = engrave_target(o)?.1;
    if o.lid_text.trim().is_empty() {
        return None;
    }
    (0..ps.len()).filter(|&i| ps[i].name == name && ps[i].at.is_some()).max_by(|a, b| ps[*a].at.unwrap().o[2].total_cmp(&ps[*b].at.unwrap().o[2]))
}

/// Etikettenhalter vor der Platte `i` oder eine Sichtscheibe, die oben auf ihr klebt (Fläche in deren Koordinaten): eine
/// Gravur auf dieser Platte bleibt daneben
fn card_spots(ps: &[Panel], i: usize, t: f64) -> Vec<[f64; 4]> {
    let Some(wa) = ps[i].at else { return vec![] };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    ps.iter()
        .filter(|p| p.name == "cardSpacer" || p.name == "windowPane")
        .filter_map(|p| {
            let a = p.at?;
            let r = [a.o[0] - wa.o[0], a.o[1] - wa.o[1], a.o[2] - wa.o[2]];
            if p.name == "windowPane" && dot(r, wa.n) <= 0.0 {
                return None;
            }
            let same = (0..3).all(|k| (a.u[k] - wa.u[k]).abs() < 1e-9 && (a.v[k] - wa.v[k]).abs() < 1e-9);
            (same && dot(r, wa.n).abs() < 3.0 * t).then(|| {
                let (x, y) = (dot(r, wa.u), dot(r, wa.v));
                [x, y, x + p.w, y + p.h]
            })
        })
        .collect()
}

/// freie Fläche für die Gravur: 2 t + 3 mm vom Rand (Zinken, Zapfen), und der höchste Streifen ohne Loch (und ohne
/// Etikettenhalter `avoid`) darin
fn lid_room(pn: &Panel, t: f64, avoid: &[[f64; 4]]) -> Option<[f64; 4]> {
    let m = 2.0 * t + 3.0;
    let (x0, x1, y0, y1) = (m, pn.w - m, m, pn.h - m);
    if x1 - x0 < 10.0 || y1 - y0 < 5.0 {
        return None;
    }
    // Löcher (und Einbuchtungen im Umriss), die in die Fläche reichen, sperren ihren Höhenbereich
    let mut busy: Vec<(f64, f64)> = pn.holes.iter().flatten().filter_map(|h| {
        let (a, b) = h.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.x), b.max(q.x)));
        let (c, d) = h.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.y), b.max(q.y)));
        (b > x0 && a < x1).then_some((c - 2.0, d + 2.0))
    }).collect();
    busy.extend(pn.pts.iter().filter(|q| q.x > x0 && q.x < x1 && q.y > y0 && q.y < y1).map(|q| (q.y - 2.0, q.y + 2.0)));
    busy.extend(avoid.iter().filter(|r| r[2] > x0 && r[0] < x1).map(|r| (r[1] - 2.0, r[3] + 2.0)));
    busy.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut best, mut at) = ((0.0, y0, y0), y0);
    for (a, b) in busy.iter().copied().chain([(y1, y1)]) {
        let a = a.clamp(y0, y1);
        if a - at > best.0 {
            best = (a - at, at, a);
        }
        at = at.max(b.min(y1));
    }
    (best.0 >= 5.0).then_some([x0, x1, best.1, best.2])
}

/// offene Linien als schmale Vierecke (halbe Breite `hw`) – so zeigt die 3D-Ansicht eine Strich-Gravur
fn strokes(lines: &[Vec<[f64; 2]>], hw: f64) -> Vec<Vec<[f64; 2]>> {
    let mut out = Vec::new();
    for l in lines {
        for s in l.windows(2) {
            let (a, b) = (s[0], s[1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = dx.hypot(dy);
            if !(len > 1e-9) {
                continue;
            }
            // etwas über die Enden hinaus, damit Knicke geschlossen wirken
            let (ux, uy) = (dx / len * hw, dy / len * hw);
            let (nx, ny) = (-uy, ux);
            out.push(vec![[a[0] - ux + nx, a[1] - uy + ny], [b[0] + ux + nx, b[1] + uy + ny], [b[0] + ux - nx, b[1] + uy - ny], [a[0] - ux - nx, a[1] - uy - ny]]);
        }
    }
    // zu einer Fläche vereinigen: die 3D-Ansicht füllt nach gerade/ungerade, Überlappungen würden sonst zu Lücken
    let geoms: Vec<crate::polyclip::Multi> = out.iter().map(|q| vec![vec![q.iter().chain(q.first()).copied().collect()]]).collect();
    match crate::polyclip::run(crate::polyclip::Op::Union, &geoms) {
        Ok(m) => m
            .into_iter()
            .flatten()
            .map(|mut r| {
                if r.len() > 1 && r.first() == r.last() {
                    r.pop();
                }
                r
            })
            .filter(|r| r.len() >= 3)
            .collect(),
        Err(_) => out,
    }
}

/// was unter eine Kiste kommt; „walls“ (die Wände reichen als Füße nach unten) nur, wo `wall_feet_ok`
const KIT_BASES: [&str; 4] = ["none", "feet", "plinth", "walls"];

/// Baukasten: Anteil je Reihe und Spalte, darunter die Fächer innen in mm
fn kit_sizes(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts) {
    let n = o.norm();
    o.rowsz = n.rowsz.clone();
    o.colsz = n.colsz.clone();
    let (w, _, h) = outer_size(&n.calc());
    let t = n.t;
    // Fach innen: Anteil der inneren Länge minus halbe Brettstärke je innerer Grenze
    let mm = |sizes: &[f64], l: f64| -> String {
        let f = crate::boxgen::fracs(Some(sizes), sizes.len()).unwrap_or_else(|| vec![0.0, 1.0]);
        let k = f.len() - 1;
        (0..k)
            .map(|i| {
                let v = l * (f[i + 1] - f[i]) - if i > 0 { t / 2.0 } else { 0.0 } - if i + 1 < k { t / 2.0 } else { 0.0 };
                js_num((v * 10.0).round() / 10.0)
            })
            .collect::<Vec<_>>()
            .join(" · ")
    };
    if o.rowsz.len() > 1 {
        for (i, v) in o.rowsz.iter_mut().enumerate() {
            num(ui, tx.tv("box.rowsz", &[("n", (i + 1).to_string())]), v, 0.1, 10.0, 0.1, "");
        }
        hint(ui, tx.tv("box.rowsMm", &[("mm", mm(&o.rowsz, h - 2.0 * t))]));
    }
    if o.colsz.len() > 1 {
        for (i, v) in o.colsz.iter_mut().enumerate() {
            num(ui, tx.tv("box.colsz", &[("n", (i + 1).to_string())]), v, 0.1, 10.0, 0.1, "");
        }
        hint(ui, tx.tv("box.colsMm", &[("mm", mm(&o.colsz, w - 2.0 * t))]));
    }
}

/// fertige Baukasten-Beispiele (Texte box.ex.<name>, Beschriftung box.ex.<name>.labels)
const KIT_EXAMPLES: [&str; 5] = ["screws", "spices", "charge", "doors", "advent"];

/// Werte eines Beispiels (ohne Material: Stärke, Finger, Fräser, Schnittspalt bleiben wie eingestellt)
fn kit_example(name: &str, tx: &crate::texts::Texts) -> Value {
    let labels = |k: &str| tx.t(&format!("box.ex.{k}.labels"));
    match name {
        // 24 Schubladen, die Nummern durcheinander
        "advent" => json!({ "w": 260, "d": 70, "h": 290, "rows": 6, "cols": 4, "cells": "d".repeat(24), "labels": "7, 15, 2, 20, 11, 23, 9, 4, 18, 1, 13, 22, 5, 16, 10, 19, 8, 21, 3, 14, 12, 6, 17, 24", "labelH": 10 }),
        "screws" => json!({ "w": 240, "d": 150, "h": 200, "rows": 4, "cols": 3, "cells": "dddddddddddd", "labels": labels("screws"), "labelH": 8 }),
        "spices" => json!({ "w": 300, "d": 90, "h": 220, "rows": 3, "cols": 2, "cells": "oooooo", "lip": 25, "hang": 8, "labels": labels("spices"), "labelH": 10 }),
        "charge" => json!({ "w": 260, "d": 160, "h": 180, "rows": 2, "cols": 3, "cells": "oooddd", "cable": 14, "grip": "notch" }),
        _ => json!({ "w": 200, "d": 160, "h": 240, "rows": 2, "cols": 2, "cells": "lrdd", "magnet": 6, "base": "feet", "baseh": 15, "grip": "knob", "knob": 4 }),
    }
}

/// Beispiel laden: alles andere auf Anfang, Material wie eingestellt
fn apply_example(o: &mut Opts, name: &str, tx: &crate::texts::Texts) {
    let mut v = kit_example(name, tx);
    v["type"] = json!("kit");
    boxplan::with_material(o, v);
}

/// fertiger Träger: Maße nach den Flaschen (Fach = Ø + 5 mm, Griffloch über der Flasche), Material wie eingestellt.
/// Mehrweg-Flaschen laut Liste der VLB Berlin (Jan. 2025): 0,5 l bis 270 mm hoch und Ø 67,5–70,5, 0,33 l bis 238 mm und Ø 61–63
fn caddy_example(o: &mut Opts, name: &str) {
    let z = CaddyOpts::default();
    let bottles = |o: &mut Opts, cell: f64, h: f64, up: f64| {
        (o.inner, o.w, o.d, o.h) = (true, 3.0 * cell + 2.0 * o.t, 2.0 * cell + o.t, h);
        o.caddy = CaddyOpts { up, ..z.clone() };
    };
    match name {
        "beer05" => bottles(o, 76.0, 110.0, 205.0),
        "beer033" => bottles(o, 68.0, 100.0, 185.0),
        _ => {
            (o.inner, o.w, o.d, o.h) = (false, 360.0, 200.0, 100.0);
            o.caddy = CaddyOpts { grip: "rod".into(), cols: 2.0, rows: 2.0, up: 130.0, rod: 25.0, ..z };
        }
    }
}

/// Tablett zum Herausnehmen: ganz, halb oder zwei halbe, Höhe, Fächer und Griffloch; darunter die Maße, die herauskommen
fn lift_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts) {
    super::form::card(ui, tx, "lift");
    if o.kind == "kit" {
        hint(ui, tx.t("box.liftTipKit"));
    }
    pick(ui, tx, "bx-lift", tx.t("box.lift"), &mut o.lift_size, &LIFTS, "box.lift.");
    if o.lift_size == "none" {
        hint(ui, tx.t("box.liftWhat"));
        return;
    }
    let l = &mut o.lift;
    num(ui, tx.t("box.liftH"), &mut l.h, 5.0, 500.0, 1.0, "mm");
    num(ui, tx.t("box.insCols"), &mut l.cols, 1.0, 10.0, 1.0, "");
    num(ui, tx.t("box.insRows"), &mut l.rows, 1.0, 10.0, 1.0, "");
    check(ui, tx.t("box.liftGrip"), &mut l.grip);
    let n = o.norm();
    if let Some(pl) = valid_sizes(&n).then(|| lift_plan(&n.calc())).flatten() {
        let mm = |v: f64| to_fixed(v, 1);
        hint(ui, tx.tv("box.liftInfo", &[("w", mm(pl.w)), ("d", mm(pl.d)), ("h", mm(pl.h)), ("a", mm(pl.cell[0])), ("b", mm(pl.cell[1])), ("u", mm(pl.under))]));
    }
    hint(ui, tx.t("box.liftTip"));
    match o.insert_kind() {
        Some("hingetop") => hint(ui, tx.t("box.liftTipHinge")),
        Some(DUO_RAIL) => hint(ui, tx.t("box.liftTipDuo")),
        _ => {}
    }
}

/// Plan der Fächer zum Anklicken (nur bei gültigen Maßen)
fn cell_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts) {
    let n = o.norm();
    if let Some(pl) = (n.has_cells() && valid_sizes(&n)).then(|| cell_plan(&n.calc())).flatten() {
        o.cells_own.fields(ui, tx, &pl);
    }
}

/// fertiger Stufen-Organizer: Maße, Reihen und Fächer, Material wie eingestellt
fn step_example(o: &mut Opts, name: &str) {
    o.inner = false;
    if name == "desk" {
        (o.w, o.d, o.h) = (200.0, 130.0, 110.0);
        o.steps = StepOpts { rows: 3.0, low: 35.0, cols: [2.0, 3.0, 5.0, 5.0, 5.0] };
    } else {
        (o.w, o.d, o.h) = (300.0, 180.0, 130.0);
        o.steps = StepOpts { rows: 4.0, low: 35.0, cols: [3.0, 4.0, 5.0, 6.0, 6.0] };
    }
}

/// fertiger Spender: Maße, Kammern und Rampe, Material wie eingestellt
fn feed_example(o: &mut Opts, name: &str) {
    o.inner = false;
    let z = |cols, tray, lip, gap, angle| FeederOpts { cols, tray, lip, gap, angle, lid: true };
    match name {
        "sweets" => {
            (o.w, o.d, o.h) = (100.0, 150.0, 190.0);
            o.feeder = z(1.0, 45.0, 28.0, 35.0, 35.0);
        }
        "screws" => {
            (o.w, o.d, o.h) = (240.0, 130.0, 160.0);
            o.feeder = z(4.0, 45.0, 28.0, 25.0, 40.0);
        }
        // Mignonzellen (14,5 × 50,5 mm) liegen quer und rollen nach vorne
        _ => {
            (o.w, o.d, o.h) = (53.0 + 2.0 * o.t, 110.0, 160.0);
            o.feeder = z(1.0, 35.0, 28.0, 22.0, 25.0);
        }
    }
}

/// Spender: Beispiele, Kammern, Schale, Öffnung, Rampe, Deckel
fn feed_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts) {
    super::form::card(ui, tx, "feeder");
    let pickd = super::form::wide(ui, "feed-examples", |ui| {
        ui.add_space(2.0);
        ui.label(egui::RichText::new(tx.t("box.ex")).size(11.5));
        ui.horizontal_wrapped(|ui| FEED_EXAMPLES.into_iter().filter(|e| ui.button(tx.t(&format!("box.feedEx.{e}"))).on_hover_text(tx.t("box.feedExTip")).clicked()).last()).inner
    });
    if let Some(e) = pickd {
        feed_example(o, e);
    }
    let c = &mut o.feeder;
    num(ui, tx.t("box.feedCols"), &mut c.cols, 1.0, 6.0, 1.0, "");
    num(ui, tx.t("box.feedTray"), &mut c.tray, 10.0, 300.0, 1.0, "mm");
    num(ui, tx.t("box.feedLip"), &mut c.lip, 5.0, 300.0, 1.0, "mm");
    num(ui, tx.t("box.feedGap"), &mut c.gap, 5.0, 150.0, 1.0, "mm");
    num(ui, tx.t("box.feedAngle"), &mut c.angle, 20.0, 50.0, 1.0, "°");
    check(ui, tx.t("box.feedLid"), &mut c.lid);
    let n = o.norm();
    if valid_sizes(&n) {
        let pl = feeder_plan(&n.calc());
        hint(ui, tx.tv("box.feedInfo", &[("w", to_fixed(pl.cw, 1)), ("ml", to_fixed(pl.ml, 0))]));
    }
    hint(ui, tx.t("box.feedTip"));
    num(ui, tx.t("box.hang"), &mut o.hang, 0.0, 16.0, 0.5, "mm");
    if o.hang > 0.0 {
        hint(ui, tx.t("box.hangTipBox"));
    }
}

/// Stufen-Organizer: Beispiele, Reihen, Höhe vorne und Fächer je Reihe
fn step_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts) {
    super::form::card(ui, tx, "steps");
    let pickd = super::form::wide(ui, "step-examples", |ui| {
        ui.add_space(2.0);
        ui.label(egui::RichText::new(tx.t("box.ex")).size(11.5));
        ui.horizontal_wrapped(|ui| STEP_EXAMPLES.into_iter().filter(|e| ui.button(tx.t(&format!("box.stepEx.{e}"))).on_hover_text(tx.t("box.stepExTip")).clicked()).last()).inner
    });
    if let Some(e) = pickd {
        step_example(o, e);
    }
    num(ui, tx.t("box.stepRows"), &mut o.steps.rows, 2.0, 5.0, 1.0, "");
    num(ui, tx.t("box.stepLow"), &mut o.steps.low, 10.0, 90.0, 1.0, "%");
    let rows = o.norm().steps.rows as usize;
    for (i, c) in o.steps.cols.iter_mut().enumerate().take(rows) {
        num(ui, tx.tv(if i == 0 { "box.stepCols1" } else { "box.stepCols" }, &[("n", (i + 1).to_string())]), c, 1.0, 12.0, 1.0, "");
    }
    let n = o.norm();
    if valid_sizes(&n) {
        let pl = steps_plan(&n.calc());
        let hs: Vec<String> = pl.rows.iter().map(|r| to_fixed(r.1, 0)).collect();
        let small = pl.rows.iter().map(|r| r.2).fold(f64::MAX, f64::min);
        hint(ui, tx.tv("box.stepInfo", &[("h", hs.join(" / ")), ("d", to_fixed(pl.depth, 1)), ("w", to_fixed(small, 1))]));
    }
    hint(ui, tx.t("box.stepTip"));
}

/// Flaschen- und Werkzeugträger: Beispiele, Griff, Fächer
fn caddy_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts) {
    super::form::card(ui, tx, "caddy");
    let pickd = super::form::wide(ui, "caddy-examples", |ui| {
        ui.add_space(2.0);
        ui.label(egui::RichText::new(tx.t("box.ex")).size(11.5));
        let mut pickd = None;
        ui.horizontal_wrapped(|ui| {
            for e in CADDY_EXAMPLES {
                if ui.button(tx.t(&format!("box.caddyEx.{e}"))).on_hover_text(tx.t("box.caddyExTip")).clicked() {
                    pickd = Some(e);
                }
            }
        });
        pickd
    });
    if let Some(e) = pickd {
        caddy_example(o, e);
    }
    let c = &mut o.caddy;
    pick(ui, tx, "bx-cagr", tx.t("box.caddyGrip"), &mut c.grip, &CADDY_GRIPS, "box.caddyGrip.");
    num(ui, tx.t("box.caddyUp"), &mut c.up, 0.0, 1000.0, 5.0, "mm");
    if c.grip == "rod" {
        num(ui, tx.t("box.caddyRod"), &mut c.rod, 4.0, 60.0, 1.0, "mm");
    } else {
        check(ui, tx.t("box.caddyPads"), &mut c.pads);
    }
    num(ui, tx.t("box.caddyCols"), &mut c.cols, 1.0, 8.0, 1.0, "");
    if c.grip == "rod" {
        num(ui, tx.t("box.caddyRows"), &mut c.rows, 1.0, 4.0, 1.0, "");
    }
    let n = o.norm();
    let b = n.calc();
    let pl = caddy_plan(&b);
    if valid_sizes(&n) {
        hint(ui, tx.tv("box.caddyCell", &[("n", (pl.cols * pl.rows).to_string()), ("w", to_fixed(pl.cell[0], 1)), ("d", to_fixed(pl.cell[1], 1)), ("h", to_fixed(pl.top, 0))]));
        if let Some([rod, ..]) = pl.rod {
            hint(ui, tx.tv("box.caddyRodTip", &[("d", js_num(rod)), ("l", to_fixed(outer_size(&b).0, 0))]));
        }
    }
    if o.caddy.grip != "rod" {
        hint(ui, tx.t("box.caddyBottles"));
    }
    hint(ui, tx.t("box.caddyTip"));
}

/// Rundstab des Trägers für die 3D-Ansicht (kein Teil der Platten): von Außenseite zu Außenseite
fn caddy_rod3d(b: &BoxOptions) -> Option<Value> {
    let [rod, z, _] = caddy_plan(b).rod?;
    let (w, d, _) = outer_size(b);
    // rechts herum und geschlossen: so zeigen die Flächen nach außen; eigene Holzfarbe (er kommt nicht aus der Platte)
    // und an beiden Enden 0,2 mm länger, damit man seine Stirn in der Seitenwand sieht
    let ring: Vec<Value> = (0..=36).map(|i| {
        let a = -(i as f64) * std::f64::consts::PI / 18.0;
        json!({ "x": d / 2.0 + rod / 2.0 * a.cos(), "y": z + rod / 2.0 * a.sin() })
    }).collect();
    Some(json!({ "name": "caddyRod", "w": w, "h": rod, "pts": [], "tint": [205, 160, 104], "wrap": { "loop": ring, "z0": -0.2, "z1": w + 0.2, "alongX": true, "caps": true } }))
}

/// auf welcher Seite der USB-Anschluss liegt (von oben gesehen, nach dem Drehen); nur wo die Zeichnung ihn zeigt
fn case_usb(c: &CaseOpts) -> Option<&'static str> {
    let first = match c.board.as_str() {
        "uno" => 0,
        "pi" => 2,
        _ => return None,
    };
    // links herum gedreht: links → vorne → rechts → hinten
    Some(["left", "front", "right", "back"][(first + js_round(c.turn / 90.0).max(0.0) as usize) % 4])
}

/// Elektronik-Gehäuse: Schrauben und Platine, dann die Öffnungen
fn case_fields(ui: &mut egui::Ui, tx: &crate::texts::Texts, o: &mut Opts) {
    super::form::card(ui, tx, "case");
    let b = o.norm().calc();
    let (w, d, _) = outer_size(&b);
    let c = &mut o.case;
    pick(ui, tx, "bx-cscr", tx.t("box.caseScrew"), &mut c.screw, &CASE_SCREWS, "box.caseScrew.");
    if let Some(s) = case_screws(&b) {
        let v = [("n", (2 * s.at.len()).to_string()), ("l", js_num(s.len)), ("d", if c.screw == "m4" { "4" } else { "3" }.to_string())];
        hint(ui, tx.tv(if c.screw == "wood" { "box.caseWoodTip" } else { "box.caseScrewTip" }, &v));
        if c.screw != "wood" && b.tool.unwrap_or(0.0) > 0.0 {
            hint(ui, tx.t("box.caseMillTip"));
        }
    }
    pick(ui, tx, "bx-cbrd", tx.t("box.caseBoard"), &mut c.board, &CASE_BOARD_IDS, "box.caseBoard.");
    if c.board == "own" {
        num(ui, tx.t("box.caseOwnX"), &mut c.own_x, 1.0, 1000.0, 0.5, "mm");
        num(ui, tx.t("box.caseOwnY"), &mut c.own_y, 1.0, 1000.0, 0.5, "mm");
        num(ui, tx.t("box.caseOwnD"), &mut c.own_d, 0.5, 12.0, 0.1, "mm");
    }
    if c.board != "none" {
        num(ui, tx.t("box.caseTurn"), &mut c.turn, 0.0, 270.0, 90.0, "°");
        num(ui, tx.t("box.caseDx"), &mut c.dx, -500.0, 500.0, 1.0, "mm");
        num(ui, tx.t("box.caseDy"), &mut c.dy, -500.0, 500.0, 1.0, "mm");
        if let Some(p) = case_board(&b) {
            let t = b.t;
            let mm = |v: f64| to_fixed(v, 1);
            let v = [("l", mm(p.rect[0] - t)), ("r", mm(w - t - p.rect[2])), ("f", mm(p.rect[1] - t)), ("b", mm(d - t - p.rect[3]))];
            hint(ui, tx.tv(if c.board == "own" { "box.caseGapOwn" } else { "box.caseGap" }, &v));
        }
        if let Some(s) = case_usb(c) {
            hint(ui, tx.tv("box.caseUsb", &[("s", tx.t(&format!("box.caseOn.{s}")))]));
        }
        hint(ui, tx.t("box.caseBoardTip"));
    }
    super::form::card(ui, tx, "openings");
    let mut fan = js_num(c.fan);
    let fans: Vec<(String, String)> = std::iter::once(("0".to_string(), tx.t("box.caseFan.none"))).chain(CASE_FANS.iter().map(|f| (js_num(f[0]), format!("{} mm", js_num(f[0]))))).collect();
    choose(ui, "bx-cfan", tx.t("box.caseFan"), &mut fan, &fans);
    c.fan = fan.parse().unwrap_or(0.0);
    if c.fan > 0.0 {
        pick(ui, tx, "bx-cfon", tx.t("box.caseFanOn"), &mut c.fan_on, &CASE_FAN_ON, "box.caseOn.");
        check(ui, tx.t("box.caseGrill"), &mut c.grill);
        hint(ui, tx.t("box.caseFanTip"));
    }
    num(ui, tx.t("box.caseCables"), &mut c.cables, 0.0, 12.0, 1.0, "");
    if c.cables > 0.0 {
        num(ui, tx.t("box.caseCableD"), &mut c.cable_d, 2.0, 60.0, 0.5, "mm");
        pick(ui, tx, "bx-ccon", tx.t("box.caseCableOn"), &mut c.cable_on, &CASE_WALLS, "box.caseOn.");
    }
    pick(ui, tx, "bx-cpon", tx.t("box.casePlugOn"), &mut c.plug_on, &CASE_PLUG_ON, "box.caseOn.");
    if c.plug_on != "none" {
        num(ui, tx.t("box.casePlugW"), &mut c.plug_w, 1.0, 1000.0, 0.5, "mm");
        num(ui, tx.t("box.casePlugH"), &mut c.plug_h, 1.0, 1000.0, 0.5, "mm");
        num(ui, tx.t("box.casePlugX"), &mut c.plug_x, -500.0, 500.0, 0.5, "mm");
        num(ui, tx.t("box.casePlugZ"), &mut c.plug_z, 0.0, 500.0, 0.5, "mm");
        hint(ui, tx.t("box.casePlugTip"));
    }
    check(ui, tx.t("box.caseVents"), &mut c.vents);
    hint(ui, tx.t("box.caseVoltage"));
}


/// Prüfungen der Maße ohne Platten – validSizes in boxw.rs
fn valid_sizes(b: &Opts) -> bool {
    if !(b.t > 0.0) {
        return false;
    }
    let ty = b.kind.as_str();
    if ty == "money" {
        return if !b.inner { b.w.min(b.h) > 12.0 * b.t.max(3.0) } else { b.w.min(b.h) > 20.0 };
    }
    if b.w.min(b.d).min(b.h) <= if b.inner { 0.0 } else { 3.0 * b.t } {
        return false;
    }
    let (_, _, hh) = outer_size(&b.calc());
    if b.tool > 0.67 * b.t {
        return false;
    }
    if ty == "kitflat" && hh - b.flat.under <= 3.0 * b.t {
        return false;
    }
    // Klappdeckel brauchen Höhe für die Drehzapfen – beim liegenden Baukasten zählt nur der Teil über den Schubladen
    let hinged = matches!(ty, "hingetop" | "hingeduo") || (ty == "kitflat" && matches!(b.flat.lid.as_str(), "hinge" | "duo"));
    if hinged && hh - if ty == "kitflat" { b.flat.under } else { 0.0 } < 6.0 * b.t {
        return false;
    }
    if ty == "jewel" && hh < 9.0 * b.t + 3.0 {
        return false;
    }
    if ty == "caddy" {
        // Fächer ab 10 mm, Griff mit Platz (Griffloch bzw. Rundstab)
        let pl = caddy_plan(&b.calc());
        if hh < 6.0 * b.t || pl.cell[0].min(pl.cell[1]) < 10.0 || (pl.hole.is_none() && pl.rod.is_none()) {
            return false;
        }
    }
    if ty == "feeder" && !feeder_plan(&b.calc()).ok {
        return false;
    }
    if ty == "steps" {
        // Fächer ab 10 mm breit und tief
        let pl = steps_plan(&b.calc());
        if hh < 6.0 * b.t || pl.depth < 10.0 || pl.rows.iter().any(|r| r.2 < 10.0) {
            return false;
        }
    }
    if ty == "slide" && hh < 6.0 * b.t + 2.0 {
        return false;
    }
    if is_flex(ty) && hh < 6.0 * b.t.max(2.0) + 8.0 {
        return false;
    }
    true
}

/// Prüfungen mit den fertigen Platten – validPanels in boxw.rs
fn valid_panels(b: &Opts, ps: &[Panel]) -> bool {
    let ty = b.kind.as_str();
    let has = |n: &str| ps.iter().any(|p| p.name == n);
    if (ty == "hingetop" || ty == "hingeduo" || ty == "jewel") && !has("hingeLid") {
        return false;
    }
    if ty == "kitflat" && (!has("front") || (matches!(b.flat.lid.as_str(), "hinge" | "duo") && !has("hingeLid")) || (b.flat.lid == "slide" && !has("slideLid"))) {
        return false;
    }
    if ty == "chest" && !has("chestLid") {
        return false;
    }
    if ty == "case" && !has("caseLid") {
        return false;
    }
    if ty == "hex" && !ps.iter().any(|p| p.name == "hexWall" && p.w >= 3.0 * b.t && p.h > 3.0 * b.t) {
        return false;
    }
    if ty == "dice" && ps.iter().filter(|p| p.name == "ramp").count() < 2 {
        return false;
    }
    if (ty == "cabinet" && !has("drPlate") && !has("drEnd")) || (ty == "slidebook" && !has("drPlate")) {
        return false;
    }
    true
}

impl Generator for BoxGen {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie boxw.rs der App: Platten mit Namen
        super::look::Look::panel(true)
    }
    fn key(&self) -> &'static str {
        "boxgen"
    }
    fn has3d(&self) -> bool {
        true
    }
    /// fertige Kiste ohne Schnittspalt (der ist zu klein zum Sehen), nur wenn die Platten stimmen – wie boxw.rs
    fn panels3d(&self, _c: &Ctx) -> Option<(Value, f64)> {
        let b = self.o.norm();
        if b.fit {
            let ps = fit_test_panels(b.t, b.finger, &[0.0; 3], b.tool);
            let mut v = serde_json::to_value(&ps).unwrap_or(json!([]));
            // flach ohne Schnittspalt gezeigt, beschriftet mit den echten Werten
            for m in fit_labels(&ps, &b, &fit_kerfs(b.kerf)).map(|l| l.0).unwrap_or_default() {
                if let Some(pn) = v.get_mut(m.idx) {
                    pn["marks"] = json!(m.rings3d(&b.label_inner).iter().map(|r| r.iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect::<Vec<_>>()).collect::<Vec<_>>());
                }
            }
            return Some((v, b.t));
        }
        let ok = valid_sizes(&b) && valid_panels(&b, &box_panels(&b.calc()));
        let flat = Opts { kerf: 0.0, ..b.clone() };
        let ps = if ok { box_panels(&flat.calc()) } else { vec![] };
        let mut v = serde_json::to_value(&ps).unwrap_or(json!([]));
        // die Sichtscheibe in hellem Blaugrau, damit sie wie Acryl vom Holz absticht
        for (i, p) in ps.iter().enumerate() {
            if p.name == "windowPane" {
                if let Some(pn) = v.get_mut(i) {
                    pn["tint"] = json!([196, 222, 236]);
                    pn["clear"] = json!(true);
                }
            }
        }
        // Beschriftung der Schubladen und Deckel-Gravur: als schmale Streifen (Gravur) auf der Platte
        if b.has_kit() || lid_panel(&ps, &b).is_some() {
            for m in drawer_labels(&ps, &b).map(|l| l.marks).unwrap_or_default() {
                if let Some(pn) = v.get_mut(m.idx) {
                    pn["marks"] = json!(m.rings3d(&b.label_inner).iter().map(|r| r.iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect::<Vec<_>>()).collect::<Vec<_>>());
                }
            }
        }
        if let Some(rod) = (ok && b.kind == "caddy").then(|| caddy_rod3d(&flat.calc())).flatten() {
            v.as_array_mut()?.push(rod);
        }
        Some((v, b.t))
    }
    /// das Probestück wird nicht gespeichert, muss aber neu rechnen lassen
    fn cache_key(&self) -> String {
        format!("{}{}", self.save(), if self.o.fit { "|fit" } else { "" })
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_box"
    }
    fn title_key(&self) -> &'static str {
        "box.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("box.desc")
    }
    fn place_key(&self) -> &'static str {
        "box.create"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        // take_nums der App: endlich und ≥ 0
        for (k, v) in [("w", &mut o.w), ("d", &mut o.d), ("h", &mut o.h), ("t", &mut o.t), ("finger", &mut o.finger), ("kerf", &mut o.kerf), ("nx", &mut o.nx), ("ny", &mut o.ny),
            ("overhang", &mut o.overhang), ("shelves", &mut o.shelves), ("radius", &mut o.radius), ("sides", &mut o.sides), ("tool", &mut o.tool)] {
            take_num(&s, k, v, 0.0, f64::MAX);
        }
        take_num(&s, "rows", &mut o.rows, 1.0, 10.0);
        take_num(&s, "cols", &mut o.cols, 1.0, 10.0);
        for (k, v) in [("rowsz", &mut o.rowsz), ("colsz", &mut o.colsz)] {
            if let Some(a) = s.get(k).and_then(Value::as_array) {
                *v = a.iter().take(10).map(|x| x.as_f64().filter(|x| x.is_finite()).unwrap_or(1.0)).collect();
            }
        }
        take_enum(&s, "top", &mut o.top, &KIT_TOPS);
        take_num(&s, "toph", &mut o.toph, 0.0, f64::MAX);
        take_num(&s, "drx", &mut o.drx, 1.0, 6.0);
        take_num(&s, "dry", &mut o.dry, 1.0, 6.0);
        take_enum(&s, "base", &mut o.base, &KIT_BASES);
        take_num(&s, "baseh", &mut o.baseh, 0.0, f64::MAX);
        take_num(&s, "magnet", &mut o.magnet, 0.0, 30.0);
        take_num(&s, "hang", &mut o.hang, 0.0, 16.0);
        take_num(&s, "lock", &mut o.lock, 0.0, 12.0);
        take_num(&s, "cable", &mut o.cable, 0.0, 40.0);
        take_num(&s, "lip", &mut o.lip, 0.0, 100.0);
        take_enum(&s, "grip", &mut o.grip, &GRIPS);
        take_bool(&s, "stack", &mut o.stack);
        take_num(&s, "knob", &mut o.knob, 2.0, 12.0);
        take_text(&s, "labels", &mut o.labels, MAX_LABELS);
        take_text(&s, "lidText", &mut o.lid_text, MAX_LID_TEXT);
        take_num(&s, "lidH", &mut o.lid_h, 3.0, 80.0);
        take_num(&s, "insCols", &mut o.ins_cols, 1.0, 10.0);
        take_num(&s, "insRows", &mut o.ins_rows, 1.0, 10.0);
        take_num(&s, "insH", &mut o.ins_h, 0.0, 1000.0);
        take_enum(&s, "insWhat", &mut o.ins_what, &INS_WHATS);
        take_num(&s, "rackD", &mut o.rack[0], 2.0, 100.0);
        take_num(&s, "rackWeb", &mut o.rack[1], 1.5, 50.0);
        take_num(&s, "rackH", &mut o.rack[2], 0.0, 1000.0);
        o.cells_own.load(&s);
        take_enum(&s, "lift", &mut o.lift_size, &LIFTS);
        take_num(&s, "liftH", &mut o.lift.h, 5.0, 500.0);
        take_num(&s, "liftCols", &mut o.lift.cols, 1.0, 10.0);
        take_num(&s, "liftRows", &mut o.lift.rows, 1.0, 10.0);
        take_bool(&s, "liftGrip", &mut o.lift.grip);
        take_enum(&s, "lidGrip", &mut o.lid_grip, &LID_GRIPS);
        take_enum(&s, "sideGrip", &mut o.side_grip, &SIDE_GRIPS);
        take_bool(&s, "duoOpen", &mut o.duo_open);
        take_bool(&s, "card", &mut o.card);
        take_num(&s, "drGap", &mut o.dr_gap, 0.2, 5.0);
        take_enum(&s, "drFront", &mut o.dr_front, &DR_FRONTS);
        take_bool(&s, "window", &mut o.win);
        take_num(&s, "windowRim", &mut o.win_rim, 5.0, 200.0);
        take_num(&s, "fileLow", &mut o.file_low, 10.0, 90.0);
        take_enum(&s, "fileCut", &mut o.file_cut, &FILE_CUTS);
        take_bool(&s, "fileGrip", &mut o.file_grip);
        take_num(&s, "binLow", &mut o.bin_low, 10.0, 90.0);
        take_enum(&s, "binCut", &mut o.bin_cut, &FILE_CUTS);
        take_num(&s, "chestLid", &mut o.chest_lid, 15.0, 70.0);
        let c = &mut o.case;
        take_enum(&s, "caseScrew", &mut c.screw, &CASE_SCREWS);
        take_enum(&s, "caseBoard", &mut c.board, &CASE_BOARD_IDS);
        for (k, v, lo, hi) in [
            ("caseOwnX", &mut c.own_x, 1.0, 1000.0), ("caseOwnY", &mut c.own_y, 1.0, 1000.0), ("caseOwnD", &mut c.own_d, 0.5, 12.0),
            ("caseDx", &mut c.dx, -500.0, 500.0), ("caseDy", &mut c.dy, -500.0, 500.0), ("caseTurn", &mut c.turn, 0.0, 270.0), ("caseFan", &mut c.fan, 0.0, 140.0),
            ("caseCables", &mut c.cables, 0.0, 12.0), ("caseCableD", &mut c.cable_d, 2.0, 60.0),
            ("casePlugW", &mut c.plug_w, 1.0, 1000.0), ("casePlugH", &mut c.plug_h, 1.0, 1000.0), ("casePlugX", &mut c.plug_x, -500.0, 500.0), ("casePlugZ", &mut c.plug_z, 0.0, 500.0),
        ] {
            take_num(&s, k, v, lo, hi);
        }
        take_enum(&s, "caseFanOn", &mut c.fan_on, &CASE_FAN_ON);
        take_bool(&s, "caseGrill", &mut c.grill);
        take_enum(&s, "caseCableOn", &mut c.cable_on, &CASE_WALLS);
        take_enum(&s, "casePlugOn", &mut c.plug_on, &CASE_PLUG_ON);
        take_bool(&s, "caseVents", &mut c.vents);
        let c = &mut o.steps;
        take_num(&s, "stepRows", &mut c.rows, 2.0, 5.0);
        take_num(&s, "stepLow", &mut c.low, 10.0, 90.0);
        for (i, v) in c.cols.iter_mut().enumerate() {
            take_num(&s, &format!("stepCols{}", i + 1), v, 1.0, 12.0);
        }
        let c = &mut o.feeder;
        for (k, v, lo, hi) in [("feedCols", &mut c.cols, 1.0, 6.0), ("feedTray", &mut c.tray, 10.0, 300.0), ("feedLip", &mut c.lip, 5.0, 300.0), ("feedGap", &mut c.gap, 5.0, 150.0), ("feedAngle", &mut c.angle, 20.0, 50.0)] {
            take_num(&s, k, v, lo, hi);
        }
        if let Some(v) = s["feedLid"].as_bool() {
            c.lid = v;
        }
        let c = &mut o.caddy;
        take_enum(&s, "caddyGrip", &mut c.grip, &CADDY_GRIPS);
        take_num(&s, "caddyCols", &mut c.cols, 1.0, 8.0);
        take_num(&s, "caddyRows", &mut c.rows, 1.0, 4.0);
        take_num(&s, "caddyUp", &mut c.up, 0.0, 1000.0);
        take_num(&s, "caddyRod", &mut c.rod, 4.0, 60.0);
        take_bool(&s, "caddyPads", &mut c.pads);
        take_enum(&s, "lidAt", &mut o.lid_at, &ENGRAVE_AT);
        if let Some(p) = s.get("pattern").and_then(Value::as_str) {
            if p == "none" || p == "own" || crate::boxpattern::theme(p).is_some() {
                o.pat = p.to_string();
            }
        }
        if let Some(a) = s.get("patternOwn").and_then(Value::as_array) {
            let ring: Vec<[f64; 2]> = a
                .iter()
                .filter_map(|q| Some([q.get(0)?.as_f64()?, q.get(1)?.as_f64()?]))
                .filter(|q| q[0].is_finite() && q[1].is_finite() && q[0].hypot(q[1]) <= 0.51)
                .take(400)
                .collect();
            if ring.len() >= 3 && ring.len() == a.len().min(400) {
                o.pat_own = ring;
            }
        }
        take_enum(&s, "patternOn", &mut o.pat_on, &PATTERN_ON);
        take_num(&s, "patternSize", &mut o.pat_size, 4.0, 60.0);
        take_num(&s, "patternWeb", &mut o.pat_web, 1.0, 20.0);
        take_bool(&s, "patternMid", &mut o.pat_mid);
        take_text(&s, "labelFont", &mut o.label_font, 100);
        take_bool(&s, "labelBold", &mut o.label_bold);
        take_num(&s, "labelH", &mut o.label_h, 3.0, 30.0);
        take_enum(&s, "labelInner", &mut o.label_inner, &LABEL_INNERS);
        if let Some(c) = s.get("cells").and_then(Value::as_str) {
            o.cells = c.chars().filter(|c| matches!(c, 'd' | 'o' | 'l' | 'r' | 'b')).take(100).collect();
        }
        for (k, v) in [("merge", &mut o.merge), ("drDiv", &mut o.dr_div), ("flatFill", &mut o.flat.fill)] {
            take_text(&s, k, v, 6000);
        }
        take_enum(&s, "baseCut", &mut o.base_cut, &CUTS);
        take_num(&s, "flatCols", &mut o.flat_cols, 1.0, 10.0);
        take_num(&s, "flatRows", &mut o.flat_rows, 1.0, 10.0);
        take_enum(&s, "flatLid", &mut o.flat.lid, &FLAT_LIDS);
        take_bool(&s, "flatFixed", &mut o.flat.fixed);
        take_num(&s, "flatUnder", &mut o.flat.under, 0.0, MAX);
        take_bool(&s, "inner", &mut o.inner);
        // Art: gespeicherte, sonst nach dem alten „lid“-Haken
        let mut lid = true;
        take_bool(&s, "lid", &mut lid);
        let mut kind = if lid { "closed" } else { "open" }.to_string();
        take_enum(&s, "type", &mut kind, &TYPES);
        o.kind = kind;
        // gespeichert, bevor diese Arten Füße, Griffe, Verschluss … hatten: was dort noch von einer anderen Art eingestellt
        // war, galt nicht – die Kiste bleibt, wie sie war (eine kurze Vorgabe erkennt man daran, dass Felder anderer Arten fehlen)
        let whole = ["kerf", "overhang", "shelves", "radius", "sides"].iter().all(|k| s.get(*k).is_some());
        if whole && s.get("rev").is_none() && matches!(o.kind.as_str(), "hingeduo" | "jewel" | "tray" | "traylid") {
            let z = defaults();
            (o.base, o.hang, o.card, o.side_grip, o.lock) = (z.base, z.hang, z.card, z.side_grip, z.lock);
            if o.kind == "hingeduo" {
                (o.ins_cols, o.ins_rows, o.ins_what, o.lift_size) = (z.ins_cols, z.ins_rows, z.ins_what, z.lift_size);
            }
        }
        // ebenso: vor dem Sichtfenster in Klapp- und Schiebedeckeln und dem Muster bei Becher, Geldhalter und Buch
        if whole && s["rev"].as_f64().unwrap_or(0.0) < 3.0 {
            if o.window_lid() && !matches!(o.kind.as_str(), "closed" | "lidbox" | "traylid" | "pulltop") && !o.lift_lid() {
                o.win = false;
            }
            if matches!(o.kind.as_str(), "flexcup" | "money" | "slidebook") {
                o.pat = "none".into();
            }
        }
    }
    fn save(&self) -> String {
        let o = self.o.norm();
        let mut v = json!({
            "rev": 3, "w": o.w, "d": o.d, "h": o.h, "inner": o.inner, "t": o.t, "finger": o.finger, "lid": LIDDED.contains(&o.kind.as_str()), "kerf": o.kerf,
            "type": o.kind, "nx": o.nx, "ny": o.ny, "overhang": o.overhang, "shelves": o.shelves, "radius": o.radius, "sides": o.sides, "tool": o.tool,
            "rows": o.rows, "cols": o.cols, "cells": o.cells, "rowsz": o.rowsz, "colsz": o.colsz, "top": o.top, "toph": o.toph, "drx": o.drx, "dry": o.dry, "base": o.base, "baseh": o.baseh, "baseCut": o.base_cut, "merge": o.merge, "drDiv": o.dr_div, "flatCols": o.flat_cols, "flatRows": o.flat_rows, "flatLid": o.flat.lid, "flatFixed": o.flat.fixed, "flatUnder": o.flat.under, "flatFill": o.flat.fill, "magnet": o.magnet, "labels": o.labels, "labelFont": o.label_font, "labelBold": o.label_bold, "labelH": o.label_h, "labelInner": o.label_inner, "hang": o.hang, "grip": o.grip, "knob": o.knob, "stack": o.stack, "cable": o.cable, "lip": o.lip, "lidText": o.lid_text, "lidH": o.lid_h, "lidAt": o.lid_at, "insCols": o.ins_cols, "insRows": o.ins_rows, "insH": o.ins_h, "insWhat": o.ins_what, "rackD": o.rack[0], "rackWeb": o.rack[1], "rackH": o.rack[2], "lift": o.lift_size, "liftH": o.lift.h, "liftCols": o.lift.cols, "liftRows": o.lift.rows, "liftGrip": o.lift.grip, "sideGrip": o.side_grip, "duoOpen": o.duo_open, "lock": o.lock, "lidGrip": o.lid_grip, "card": o.card, "drGap": o.dr_gap, "drFront": o.dr_front, "window": o.win, "windowRim": o.win_rim, "fileLow": o.file_low, "fileCut": o.file_cut, "fileGrip": o.file_grip, "binLow": o.bin_low, "binCut": o.bin_cut, "chestLid": o.chest_lid,
            "caseScrew": o.case.screw, "caseBoard": o.case.board, "caseOwnX": o.case.own_x, "caseOwnY": o.case.own_y, "caseOwnD": o.case.own_d, "caseDx": o.case.dx, "caseDy": o.case.dy, "caseTurn": o.case.turn,
            "caseFan": o.case.fan, "caseFanOn": o.case.fan_on, "caseGrill": o.case.grill, "caseCables": o.case.cables, "caseCableD": o.case.cable_d, "caseCableOn": o.case.cable_on,
            "casePlugOn": o.case.plug_on, "casePlugW": o.case.plug_w, "casePlugH": o.case.plug_h, "casePlugX": o.case.plug_x, "casePlugZ": o.case.plug_z, "caseVents": o.case.vents,
            "feedCols": o.feeder.cols, "feedTray": o.feeder.tray, "feedLip": o.feeder.lip, "feedGap": o.feeder.gap, "feedAngle": o.feeder.angle, "feedLid": o.feeder.lid, "stepRows": o.steps.rows, "stepLow": o.steps.low, "stepCols1": o.steps.cols[0], "stepCols2": o.steps.cols[1], "stepCols3": o.steps.cols[2], "stepCols4": o.steps.cols[3], "stepCols5": o.steps.cols[4], "caddyGrip": o.caddy.grip, "caddyCols": o.caddy.cols, "caddyRows": o.caddy.rows, "caddyUp": o.caddy.up, "caddyRod": o.caddy.rod, "caddyPads": o.caddy.pads, "pattern": o.pat, "patternOn": o.pat_on, "patternSize": o.pat_size, "patternWeb": o.pat_web, "patternMid": o.pat_mid, "patternOwn": o.pat_own.iter().map(|q| [(q[0] * 1e4).round() / 1e4, (q[1] * 1e4).round() / 1e4]).collect::<Vec<_>>(),
        });
        o.cells_own.save(&mut v);
        v.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o, [sel, sel_kit]) = (c.tx, &mut self.o, &mut self.sel);
        super::form::card(ui, c.tx, "shape");
        pick(ui, tx, "bx-type", tx.t("box.type"), &mut o.kind, &TYPES, "box.type.");
        hint(ui, tx.t(&format!("box.tdesc.{}", o.kind)));
        let k = o.kind.clone();
        let is = |l: &[&str]| l.contains(&k.as_str());
        if k == "kitflat" {
            if let Some(e) = boxplan::examples(ui, tx, &boxplan::FLAT_EXAMPLES, "box.flatEx.") {
                boxplan::apply_flat_example(o, e);
            }
        }
        super::form::card(ui, c.tx, "size");
        num(ui, tx.t("box.w"), &mut o.w, 0.0, MAX, 1.0, "mm");
        if !is(&["hex", "money"]) {
            num(ui, tx.t("box.d"), &mut o.d, 0.0, MAX, 1.0, "mm");
        }
        num(ui, tx.t("box.h"), &mut o.h, 0.0, MAX, 1.0, "mm");
        check(ui, tx.t("box.inner"), &mut o.inner);
        if is(&["drawer", "slidebook"]) {
            num(ui, tx.t("box.overhang"), &mut o.overhang, 0.0, MAX, 1.0, "mm");
        }
        if is(&["shelf", "cabinet"]) {
            num(ui, tx.t("box.shelves"), &mut o.shelves, 0.0, 20.0, 1.0, "");
        }
        if k == "kitflat" {
            boxplan::flat_lid_fields(ui, tx, o);
        }
        let spots = engrave_spots(o);
        if !spots.is_empty() {
            let label = match spots[..] {
                ["lid"] => "box.lidText",
                ["front"] => "box.frontText",
                _ => "box.engrave",
            };
            super::deco_text(ui, tx, tx.t(label), &mut o.lid_text, MAX_LID_TEXT, "");
            if spots.len() > 1 && !o.lid_text.trim().is_empty() {
                pick(ui, tx, "bx-la", tx.t("box.lidAt"), &mut o.lid_at, &ENGRAVE_AT, "box.lidAt.");
            }
            if !o.lid_text.trim().is_empty() {
                num(ui, tx.t("box.lidH"), &mut o.lid_h, 3.0, 80.0, 1.0, "mm");
                font_fields(ui, tx, o);
            }
        }
        if is(&["drawer", "cabinet"]) {
            grip_fields(ui, tx, o);
        }
        if k == "kit" {
            if let Some(e) = boxplan::examples(ui, tx, &KIT_EXAMPLES, "box.ex.") {
                apply_example(o, e, tx);
            }
            boxplan::kit_fields(ui, tx, o, sel_kit);
            pick(ui, tx, "bx-top", tx.t("box.top"), &mut o.top, &KIT_TOPS, "box.top.");
            if o.top != "none" {
                num(ui, tx.t("box.toph"), &mut o.toph, 0.0, MAX, 1.0, "mm");
            }
            num(ui, tx.t("box.hang"), &mut o.hang, 0.0, 16.0, 0.5, "mm");
            if o.hang > 0.0 {
                hint(ui, tx.t("box.hangTip"));
            }
            boxplan::base_fields(ui, tx, o);
            // Stapeln geht nur flach auf flach: ohne Aufsatz oben und ohne Füße/Sockel unten
            if o.top == "none" && o.base == "none" {
                check(ui, tx.t("box.stack"), &mut o.stack);
                if o.stack {
                    hint(ui, tx.t("box.stackTip"));
                }
            }
        }
        if is(&["flex", "flexcup"]) {
            num(ui, tx.t("box.radius"), &mut o.radius, 2.0, MAX, 1.0, "mm");
        }
        if k == "hex" {
            num(ui, tx.t("box.sides"), &mut o.sides, 3.0, 12.0, 1.0, "");
        }
        if o.window_lid() {
            check(ui, tx.t("box.window"), &mut o.win);
            if o.win {
                num(ui, tx.t("box.windowRim"), &mut o.win_rim, 5.0, 200.0, 1.0, "mm");
                hint(ui, tx.t("box.windowTip"));
            }
        }
        if o.has_lid_grip() && !o.has_window() && (k != "feeder" || o.feeder.lid) {
            pick(ui, tx, "bx-lgrip", tx.t("box.lidGrip"), &mut o.lid_grip, &LID_GRIPS, "box.lidGrip.");
        }
        if k == "hingeduo" {
            let mut wall = !o.duo_open;
            check(ui, tx.t("box.duoWall"), &mut wall);
            o.duo_open = !wall;
            if wall && duo_open(&o.norm().calc()) {
                hint(ui, tx.t("box.duoWallTip"));
            }
        }
        if o.side_grip_kind() {
            pick(ui, tx, "bx-sgrip", tx.t("box.sideGrip"), &mut o.side_grip, &SIDE_GRIPS, "box.sideGrip.");
            let n = o.norm();
            match (n.has_side_grip() && valid_sizes(&n)).then(|| side_grip_plan(&n.calc())).flatten() {
                Some(SideGrip::Hole { .. }) if n.has_insert() || n.has_rack() || k == "kitflat" => hint(ui, tx.t("box.sideGripTipIns")),
                Some(SideGrip::Hole { .. }) if divs_lowered(&n.calc()) => hint(ui, tx.t("box.sideGripTipDiv")),
                Some(SideGrip::Bar { out, n, .. }) => hint(ui, tx.tv("box.sideGripTipBar", &[("n", n.to_string()), ("mm", to_fixed(out, 0))])),
                _ => {}
            }
        }
        if o.has_lock() {
            num(ui, tx.t("box.lock"), &mut o.lock, 0.0, 12.0, 0.5, "mm");
            let n = o.norm();
            if let Some(l) = valid_sizes(&n).then(|| lock_plan(&n.calc())).flatten() {
                let key = match (l.duo, l.pin.is_some()) {
                    (false, true) => "box.lockTipPin",
                    (false, false) => "box.lockTip",
                    (true, true) => "box.lockTipDuoPin",
                    (true, false) => "box.lockTipDuo",
                };
                hint(ui, tx.tv(key, &[("mm", to_fixed(lock_out(&l), 0))]));
            }
        }
        if k == "kitflat" {
            boxplan::base_fields(ui, tx, o);
            boxplan::flat_cell_fields(ui, tx, o, sel);
            boxplan::under_fields(ui, tx, o, sel_kit);
        }
        if k == "file" {
            num(ui, tx.t("box.fileLow"), &mut o.file_low, 10.0, 90.0, 1.0, "%");
            let b = o.norm().calc();
            let (_, _, oh) = outer_size(&b);
            hint(ui, tx.tv("box.fileLowMm", &[("h", to_fixed(file_low(&b, oh, b.t.max(0.1)), 0))]));
            pick(ui, tx, "bx-fcut", tx.t("box.fileCut"), &mut o.file_cut, &FILE_CUTS, "box.fileCut.");
            check(ui, tx.t("box.fileGrip"), &mut o.file_grip);
        }
        if k == "bin" {
            num(ui, tx.t("box.fileLow"), &mut o.bin_low, 10.0, 90.0, 1.0, "%");
            let b = o.norm().calc();
            let (_, _, oh) = outer_size(&b);
            hint(ui, tx.tv("box.binLowMm", &[("h", to_fixed(file_low(&b, oh, b.t.max(0.1)), 0))]));
            pick(ui, tx, "bx-bcut", tx.t("box.fileCut"), &mut o.bin_cut, &FILE_CUTS, "box.fileCut.");
            num(ui, tx.t("box.hang"), &mut o.hang, 0.0, 16.0, 0.5, "mm");
            if o.hang > 0.0 {
                hint(ui, tx.t("box.hangTipBox"));
            }
        }
        if k == "chest" {
            num(ui, tx.t("box.chestLid"), &mut o.chest_lid, 15.0, 70.0, 1.0, "%");
            let c = chest_dims(&o.norm().calc());
            hint(ui, tx.tv("box.chestLidMm", &[("h", to_fixed(c.rim + c.rise, 0)), ("r", to_fixed(c.rise, 0))]));
            hint(ui, tx.t("box.chestTip"));
            boxplan::base_fields(ui, tx, o);
        }
        if o.slanted() {
            check(ui, tx.t("box.card"), &mut o.card);
            if o.card {
                let ps = box_panels(&o.norm().calc());
                if let Some(sp) = ps.iter().find(|p| p.name == "cardSpacer") {
                    let (cw, ch) = ((sp.w - 2.0 * CARD_BAR - 1.0).floor(), (sp.h - CARD_BAR).ceil());
                    hint(ui, tx.t("box.cardTipShort").replace("{w}", &format!("{cw}")).replace("{h}", &format!("{ch}")));
                }
            }
            hint(ui, tx.t(if k == "file" { "box.fileTip" } else { "box.binTip" }));
        }
        if BASE_KINDS.contains(&k.as_str()) {
            num(ui, tx.t("box.hang"), &mut o.hang, 0.0, 16.0, 0.5, "mm");
            if o.hang > 0.0 {
                hint(ui, tx.t("box.hangTipBox"));
            }
            check(ui, tx.t("box.card"), &mut o.card);
            if o.card {
                let ps = box_panels(&o.norm().calc());
                if let Some(sp) = ps.iter().find(|p| p.name == "cardSpacer") {
                    let (cw, ch) = ((sp.w - 2.0 * CARD_BAR - 1.0).floor(), (sp.h - CARD_BAR).ceil());
                    hint(ui, tx.t("box.cardTip").replace("{w}", &format!("{cw}")).replace("{h}", &format!("{ch}")));
                }
            }
            boxplan::base_fields(ui, tx, o);
            // offene Kisten stapeln: Rahmen unter dem Boden statt Füßen
            if matches!(k.as_str(), "open" | "handle") && o.base == "none" {
                check(ui, tx.t("box.stackBox"), &mut o.stack);
                if o.stack {
                    hint(ui, tx.t("box.stackBoxTip"));
                }
            }
        }
        if k == "case" {
            case_fields(ui, tx, o);
        }
        if k == "steps" {
            step_fields(ui, tx, o);
        }
        if k == "feeder" {
            feed_fields(ui, tx, o);
        }
        if k == "caddy" {
            caddy_fields(ui, tx, o);
        }
        if CELL_KINDS.contains(&k.as_str()) {
            super::form::card(ui, c.tx, "cells");
            num(ui, tx.t("box.nx"), &mut o.nx, 0.0, 20.0, 1.0, "");
            num(ui, tx.t("box.ny"), &mut o.ny, 0.0, 20.0, 1.0, "");
            cell_fields(ui, tx, o);
        }
        if o.insert_kind().is_some() {
            super::form::card(ui, c.tx, "inlay");
            if k == "kit" {
                hint(ui, tx.t("box.insTipKit"));
            }
            pick(ui, tx, "bx-iwhat", tx.t("box.insWhat"), &mut o.ins_what, &INS_WHATS, "box.insWhat.");
            if o.ins_what == "holes" {
                num(ui, tx.t("box.rackD"), &mut o.rack[0], 2.0, 100.0, 0.5, "mm");
                num(ui, tx.t("box.rackWeb"), &mut o.rack[1], 1.5, 50.0, 0.5, "mm");
                num(ui, tx.t("box.rackH"), &mut o.rack[2], 0.0, MAX, 1.0, "mm");
                let n = o.norm();
                if let Some(r) = valid_sizes(&n).then(|| rack_plan(&n.calc())).flatten() {
                    hint(ui, tx.tv("box.rackInfo", &[("n", (r.cols * r.rows).to_string()), ("a", r.cols.to_string()), ("b", r.rows.to_string()), ("mm", to_fixed(r.h, 0))]));
                    if let Some(l) = r.long {
                        hint(ui, tx.tv("box.rackLong", &[("mm", l.floor().to_string())]));
                    }
                }
                hint(ui, tx.t("box.rackTip"));
            } else {
                num(ui, tx.t("box.insCols"), &mut o.ins_cols, 1.0, 10.0, 1.0, "");
                num(ui, tx.t("box.insRows"), &mut o.ins_rows, 1.0, 10.0, 1.0, "");
                if o.ins_cols > 1.0 || o.ins_rows > 1.0 {
                    num(ui, tx.t("box.insH"), &mut o.ins_h, 0.0, MAX, 1.0, "mm");
                    cell_fields(ui, tx, o);
                }
                hint(ui, tx.t("box.insTip"));
            }
        }
        if o.lift_kind() {
            lift_fields(ui, tx, o);
        }
        let (pl, pw) = o.pattern_spots();
        if pl || pw {
            super::form::card(ui, c.tx, "pattern");
            let list: Vec<&str> = std::iter::once("none").chain(crate::boxpattern::THEMES.iter().map(|t| t.0)).chain(["own"]).collect();
            if pick(ui, tx, "bx-pat", tx.t("box.pat"), &mut o.pat, &list, "box.pat.") {
                self.own_msg = "";
            }
            if o.pat == "own" {
                let load = super::form::wide(ui, "bx-own", |ui| ui.button(tx.t("box.patLoad")).on_hover_text(tx.t("box.patOwnTip")).clicked());
                if load {
                    if let Some(rings) = pick_svg() {
                        self.own_msg = set_own(o, &rings);
                    }
                }
                if o.pat_own.len() < 3 {
                    hint(ui, tx.t("box.patOwnEmpty"));
                }
                if !self.own_msg.is_empty() {
                    hint(ui, tx.t(self.own_msg));
                }
            }
            if o.pat != "none" {
                let spots: &[&str] = match (pl, pw) {
                    (true, true) => &PATTERN_ON,
                    (false, true) => &PATTERN_ON[1..],
                    _ => &[],
                };
                if !spots.is_empty() {
                    if !spots.contains(&o.pat_on.as_str()) {
                        o.pat_on = "ends".into();
                    }
                    let texts = if pattern_cab(&k) { "box.patOn.cab." } else if pl { "box.patOn." } else { "box.patOn.walls." };
                    pick(ui, tx, "bx-pon", tx.t("box.patOn"), &mut o.pat_on, spots, texts);
                }
                num(ui, tx.t("box.patSize"), &mut o.pat_size, 4.0, 60.0, 1.0, "mm");
                num(ui, tx.t("box.patWeb"), &mut o.pat_web, 1.0, 20.0, 0.5, "mm");
                check(ui, tx.t("box.patMid"), &mut o.pat_mid);
                hint(ui, tx.t("box.patTip"));
                match k.as_str() {
                    "flexcup" => hint(ui, tx.t("box.patCup")),
                    "money" => hint(ui, tx.t("box.patMoney")),
                    "slidebook" => hint(ui, tx.t("box.patBook")),
                    _ => {}
                }
            }
        }
        super::form::card(ui, c.tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 0.5, MAX, 0.1, "mm");
        if k != "money" {
            num(ui, tx.t("box.finger"), &mut o.finger, 1.0, MAX, 0.5, "mm");
        }
        if !is(&["flex", "flexcup", "money"]) {
            num(ui, tx.t("box.tool"), &mut o.tool, 0.0, MAX, 0.5, "mm");
        }
        num(ui, tx.t("box.kerf"), &mut o.kerf, 0.0, 5.0, 0.01, "mm");
        if k != "money" {
            check(ui, tx.t("box.fit"), &mut o.fit);
            hint(ui, tx.t("box.fitTip"));
        }
        // Teileliste: eingeklappt; gerechnet wird nur, wenn sie offen ist
        super::form::card(ui, c.tx, "parts");
        // über beide Spalten des Rasters (sonst rutscht die nächste Karte daneben)
        super::form::wide(ui, "bx-parts", |ui| egui::CollapsingHeader::new(tx.t("box.parts.show")).id_salt("bx-parts").default_open(false).show(ui, |ui| {
            let b = o.norm();
            if !valid_sizes(&b) {
                return;
            }
            let ps = box_panels(&b.calc());
            let list = parts_list(&ps);
            let mm1 = |v: f64| format!("{v:.1}").trim_end_matches(".0").to_string();
            // je Zeile ein Text, der umbricht (eine Tabelle würde die Spalte breiter machen)
            for (i, pt) in list.iter().enumerate() {
                let shown = panel_name(tx, &pt.name).unwrap_or_else(|| tx.tv("gen.3d.part", &[("n", (i + 1).to_string())]));
                ui.add(egui::Label::new(format!("{} × {shown} · {} × {} mm", pt.n, mm1(pt.w), mm1(pt.h))).wrap());
            }
            let area: f64 = list.iter().map(|pt| pt.n as f64 * pt.w * pt.h).sum();
            let bed = c.bed[0] * c.bed[1];
            let mut sum = tx.tv("box.parts.sum", &[("n", ps.len().to_string()), ("a", format!("{:.2}", area / 1e6))]);
            if bed > 0.0 {
                sum.push_str(" · ");
                sum.push_str(&tx.tv("box.parts.sheets", &[("n", ((area / bed).ceil() as usize).max(1).to_string()), ("w", to_fixed(c.bed[0], 0)), ("h", to_fixed(c.bed[1], 0))]));
            }
            ui.add(egui::Label::new(egui::RichText::new(sum).size(11.0).color(crate::theme::MUTED)).wrap());
        }));
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, b) = (c.tx, self.o.norm());
        if b.fit {
            return fit_build(&b, c);
        }
        let ps = if valid_sizes(&b) { Some(box_panels(&b.calc())).filter(|ps| valid_panels(&b, ps)) } else { None };
        let Some(ps) = ps else {
            // Würfelturm und Spender: meist fehlt nur Höhe – sagen, wie viel (bei Innenmaßen ohne den Boden)
            let floor = if b.inner { b.t } else { 0.0 };
            let need = if b.kind == "dice" { dice_min_height(&b.calc()) - floor } else { 0.0 };
            let feed = if b.kind == "feeder" && b.t > 0.0 { feeder_plan(&b.calc()).min_h - floor } else { 0.0 };
            let m = if feed > b.h {
                tx.tv("box.feedMinH", &[("h", js_num(feed))])
            } else if need > b.h {
                tx.tv("box.dice.minH", &[("h", js_num(need))])
            } else if b.tool > 0.67 * b.t {
                tx.t("fbx.err.toolThick")
            } else {
                tx.t("box.tooSmall")
            };
            return Out { warn: vec![m], ..Default::default() };
        };
        let (ow, od, mut oh) = outer_size(&b.calc());
        if b.kind == "kit" && ps.iter().any(|p| p.at.as_ref().is_some_and(|a| a.o[2] >= oh - 1e-6)) {
            oh += b.toph;
        }
        if b.has_base() && b.base != "none" && ps.iter().any(|p| p.at.as_ref().is_some_and(|a| a.o[2] < -1e-6)) {
            oh += b.baseh;
        }
        if b.kind == "caddy" {
            oh = caddy_plan(&b.calc()).top;
        }
        let mut info = tx.tv("box.info", &[("n", ps.len().to_string()), ("w", to_fixed(ow, 1)), ("d", to_fixed(od, 1)), ("h", to_fixed(oh, 1))]);
        if b.kind == "dice" {
            let ramps = ps.iter().filter(|p| p.name == "ramp").count();
            info.push_str(" · ");
            info.push_str(&tx.tv("box.dice.angle", &[("a", js_num(js_round(dice_angle(&b.calc())))), ("n", ramps.to_string())]));
        }
        let mut parts = panel_parts(&ps, tx, "box.title", c.bed[0]);
        let mut warn = boxplan::plan_warnings(&b, &ps, tx);
        if (BASE_KINDS.contains(&b.kind.as_str()) || matches!(b.kind.as_str(), "bin" | "feeder")) && b.hang >= 3.0 {
            let holes = |ps: &[Panel]| ps.iter().filter(|p| p.name == "back").map(|p| p.holes.as_ref().map_or(0, Vec::len)).sum::<usize>();
            // ohne Lochmuster zählen: neben den Schlüssellöchern fallen Löcher des Musters weg
            let with = |hang: f64| holes(&box_panels(&Opts { hang, pat: "none".into(), ..b.clone() }.calc()));
            if with(b.hang).saturating_sub(with(0.0)) < 2 {
                // Kiste hoch genug, aber die Trennwände stehen zu eng?
                let none = |hang: f64| holes(&box_panels(&Opts { hang, ny: 0.0, pat: "none".into(), ..b.clone() }.calc()));
                let tight = CELL_KINDS.contains(&b.kind.as_str()) && none(b.hang) >= none(0.0) + 2;
                warn.push(tx.t(if tight { "box.hangSkipDiv" } else { "box.hangSkipBox" }));
            }
        }
        if b.card && (BASE_KINDS.contains(&b.kind.as_str()) || b.slanted()) && !ps.iter().any(|p| p.name == "cardFrame") {
            warn.push(tx.t("box.cardSkip"));
        }
        if b.kind == "file" && b.file_grip && ps.iter().any(|p| p.name == "front" && p.holes.as_ref().is_none_or(Vec::is_empty)) {
            warn.push(tx.t("box.fileGripSkip"));
        }
        if b.kind == "case" {
            let m = case_missing(&b.calc());
            for (on, key) in [(m.board, "box.caseBoardSkip"), (m.fan, "box.caseFanSkip"), (m.plug, "box.casePlugSkip"), (m.vents, "box.caseVentsSkip")] {
                if on {
                    warn.push(tx.t(key));
                }
            }
            if m.cables > 0 {
                warn.push(tx.tv("box.caseCableSkip", &[("n", m.cables.to_string())]));
            }
        }
        if b.has_window() && !ps.iter().any(|p| p.name == "windowPane") {
            warn.push(tx.t("box.windowSkip"));
        }
        if b.has_lock() && b.lock >= 3.0 && lock_plan(&b.calc()).is_none() {
            warn.push(tx.t("box.lockSkip"));
        }
        if b.has_side_grip() && side_grip_plan(&b.calc()).is_none() {
            let tray = b.side_grip == "hole" && lift_plan(&b.calc()).is_some();
            warn.push(tx.t(if tray { "box.sideGripTray" } else { "box.sideGripSkip" }));
        }
        if b.has_lift() {
            match lift_plan(&b.calc()) {
                None => warn.push(tx.t("box.liftSkip")),
                Some(pl) if b.lift.grip && pl.grip.is_none() => warn.push(tx.t("box.liftGripSkip")),
                _ => {}
            }
        }
        if b.has_rack() && rack_plan(&b.calc()).is_none() {
            warn.push(tx.t("box.rackSkip"));
        }
        if b.has_insert() && !ps.iter().any(|p| p.name == "insX") {
            warn.push(tx.t("box.insSkip"));
        } else if let Some(pl) = (b.has_cells() && b.kind != "kitflat").then(|| cell_plan(&b.calc())).flatten() {
            warn.extend(b.cells_own.warnings(tx, &pl));
        }
        if b.pattern_on().is_some() {
            // (nicht nur zählen: bei Laterne und Geldhalter ersetzt das Muster ein Fenster)
            let plain = box_panels(&Opts { pat: "none".into(), ..b.clone() }.calc());
            let none = |v: &[Panel]| plain.iter().zip(v).all(|(a, b)| a.holes == b.holes);
            if none(&ps) {
                // ganz runder Becher: auch die kleinste Form findet kein gerades Stück
                let round = b.kind == "flexcup" && none(&box_panels(&Opts { pat_size: 4.0, pat_web: 1.0, ..b.clone() }.calc()));
                warn.push(tx.t(if round { "box.patCup" } else { "box.patSkip" }));
            }
        }
        if let Some((n, [a, z])) = off_bed(&ps, c.bed) {
            warn.push(tx.tv("box.bed", &[("n", n.to_string()), ("w", to_fixed(c.bed[0], 0)), ("h", to_fixed(c.bed[1], 0)), ("a", to_fixed(a, 1)), ("b", to_fixed(z, 1))]));
        }
        if b.has_kit() || lid_panel(&ps, &b).is_some() {
            match drawer_labels(&ps, &b) {
                Ok(l) => {
                    engrave_marks(&mut parts, &ps, &l.marks, &b.label_inner);
                    if l.small > 0 {
                        warn.push(tx.tv("box.labelsSmall", &[("n", l.small.to_string())]));
                    }
                    if l.lid_small {
                        warn.push(tx.t(if engrave_target(&b).is_some_and(|t| t.0 == "front") { "box.frontSmall" } else { "box.lidSmall" }));
                    }
                    if l.missing {
                        warn.push(tx.tv("text.fontMissing", &[("font", b.label_font.clone()), ("fallback", crate::textshape::FALLBACK_FONT.into())]));
                    }
                }
                Err(crate::fontlib::Fail::Load(e)) => warn.push(tx.tv("text.fontLoadError", &[("e", e)])),
                Err(_) => warn.push(tx.t("nat.fontsMissing")),
            }
        }
        Out {
            parts,
            // die Platten bleiben, wie sie in Reihen gerechnet sind (die App legt sie ab (10, 10) hin, hier in die Bettmitte)
            layout: Layout::Keep,
            info: vec![info, tx.t("box.hint")],
            warn,
            done: tx.tv("box.done", &[("n", ps.len().to_string())]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [400.0, 400.0], mode: "laser", tool_d: None }
    }

    /// every plate on the bed carries its own name (bottom, lid …), not the name of the generator
    #[test]
    fn every_plate_has_its_name() {
        let tx = Texts::new("en");
        let c = ctx(&tx);
        let mut g = BoxGen::default();
        g.reset();
        let names: std::collections::BTreeSet<String> = g.build(&c).parts.into_iter().map(|p| p.label).collect();
        assert_eq!(names.into_iter().collect::<Vec<_>>(), ["Back", "Bottom", "Front", "Left side", "Lid", "Right side"]);
        let extras = [
            "",
            r#","insCols":3,"insRows":2,"window":true,"card":true,"sideGrip":"bar","stack":true,"lidGrip":"bar","lock":5"#,
            r#","lift":"LIFT","insCols":3,"insRows":2,"insWhat":"holes","sideGrip":"hole""#,
        ];
        let mut bad = std::collections::BTreeSet::new();
        for ty in TYPES {
            for more in extras {
                let mut g = BoxGen::default();
                g.load(&format!(r#"{{"type":"{ty}","w":180,"d":150,"h":120,"t":4{}}}"#, more.replace("LIFT", LIFTS[1])));
                let b = g.o.norm();
                assert_eq!(b.kind, ty);
                let ps = if valid_sizes(&b) { box_panels(&b.calc()) } else { vec![] };
                bad.extend(ps.iter().filter(|p| panel_name(&tx, &p.name).is_none()).map(|p| format!("{ty}: {}", p.name)));
                let title = tx.t("box.title");
                bad.extend(g.build(&c).parts.iter().filter(|p| p.label == title).map(|_| format!("{ty}: title")));
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
        // the test piece keeps its one name
        assert!(fit_build(&BoxGen::default().o.norm(), &c).parts.iter().all(|p| p.label == tx.t("box.fitPart")));
    }

    /// the same for the box in any shape and the birdhouse
    #[test]
    fn plates_of_shape_box_and_birdhouse_have_names() {
        let tx = Texts::new("en");
        let c = ctx(&tx);
        for (key, title, settings) in [
            ("shapeBox", "fbx.title", vec![r#"{"kind":"heart","wall":"flex"}"#, r#"{"kind":"hexagon","wall":"segments"}"#, r#"{"kind":"star"}"#]),
            ("birdhouse", "bh.title", vec!["{}", r#"{"kind":"ornament"}"#, r#"{"kind":"nest","door":false}"#]),
        ] {
            for s in settings {
                let mut g = crate::gens::all().into_iter().find(|g| g.key() == key).unwrap();
                g.load(s);
                let out = g.build(&c);
                assert!(!out.parts.is_empty(), "{key} {s}: {:?}", out.warn);
                assert!(out.parts.iter().all(|p| p.label != tx.t(title) && !p.label.contains('.')), "{key} {s}: {:?}", out.parts.iter().map(|p| &p.label).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn default_closed_box_has_six_panels_and_outer_size() {
        let tx = Texts::new("en");
        let mut g = BoxGen::default();
        g.reset();
        let o = g.build(&ctx(&tx));
        // geschlossene Kiste: 6 Platten; Außenmaß = Eingabe (Innenmaße aus), 100 × 80 × 50
        assert_eq!(o.parts.len(), 6);
        assert!(o.info[0].contains("100.0") && o.info[0].contains("80.0") && o.info[0].contains("50.0"), "{}", o.info[0]);
        // jede Platte: ein Umriss, nach außen geschnitten
        assert!(o.parts.iter().all(|p| p.lines[0].mode == "outside" && p.lines[0].closed));
        assert!(o.warn.is_empty());
    }

    /// 3D-Ansicht wie boxw.rs: Platten ohne Schnittspalt mit Lage, leer bei falschen Maßen
    #[test]
    fn box_3d_view_gets_flat_panels() {
        let tx = Texts::new("en");
        let mut g = BoxGen::default();
        g.reset();
        assert!(g.has3d());
        let (ps, t) = g.panels3d(&ctx(&tx)).unwrap();
        let a = ps.as_array().unwrap();
        assert_eq!((a.len(), t), (6, 3.0));
        assert!(a.iter().all(|p| p.get("at").is_some()));
        let flat = Opts { kerf: 0.0, ..g.o.norm() };
        assert_eq!(ps, serde_json::to_value(box_panels(&flat.calc())).unwrap());
        assert!(!super::super::box3d::Scene3::new(&ps, t, 0.5).is_empty());
        g.o.w = 1.0;
        assert_eq!(g.panels3d(&ctx(&tx)).unwrap().0, json!([]));
    }

    #[test]
    fn open_type_has_five_panels_and_bad_sizes_warn() {
        let tx = Texts::new("en");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"open"}"#);
        assert_eq!(g.build(&ctx(&tx)).parts.len(), 5);
        g.load(r#"{"w":5,"d":5,"h":5}"#);
        let o = g.build(&ctx(&tx));
        assert!(o.parts.is_empty() && o.warn.len() == 1);
    }

    /// drawer air and front are saved, reach the calculation only where they mean something, and a single front
    /// carries the drawer labels on the front wall
    #[test]
    fn drawer_air_and_front_are_saved_and_labelled() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kit","w":160,"d":120,"h":120,"rows":2,"cols":2,"cells":"dddd","drGap":2.5,"drFront":"single","labels":"M3, M4"}"#);
        let b = g.o.norm();
        assert_eq!((b.calc().dr_gap, b.calc().dr_front.as_deref()), (Some(2.5), Some("single")));
        let saved = g.save();
        let mut h = BoxGen::default();
        h.load(&saved);
        assert_eq!((h.o.dr_gap, h.o.dr_front.as_str()), (2.5, "single"));
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        let ps = box_panels(&b.calc());
        assert!(!ps.iter().any(|p| p.name == "drPlate"));
        let labels = drawer_labels(&ps, &b).unwrap();
        assert_eq!(labels.marks.len(), 2);
        assert!(labels.marks.iter().all(|m| ps[m.idx].name == "drEnd"));
        // defaults and the single drawer: nothing extra is sent
        g.reset();
        g.load(r#"{"type":"kit"}"#);
        assert_eq!((g.o.norm().calc().dr_gap, g.o.norm().calc().dr_front), (None, None));
        g.load(r#"{"type":"drawer","drGap":3,"drFront":"single"}"#);
        assert_eq!((g.o.norm().calc().dr_gap, g.o.norm().calc().dr_front.as_deref()), (None, Some("single")));
        // nonsense is cleaned up
        g.reset();
        g.load(r#"{"type":"cabinet","drGap":99,"drFront":"triple"}"#);
        assert_eq!((g.o.norm().dr_gap, g.o.norm().dr_front.as_str()), (1.0, "double"));
        assert!(g.build(&ctx(&tx)).warn.is_empty());
    }

    /// the viewing window: saved and loaded, sent only where a lid can take it, no lid grip with it, the engraving in
    /// front of the window, a tinted pane in 3D and a warning when the border is too narrow
    #[test]
    fn lid_window_is_saved_engraved_and_warned() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"lidbox","w":200,"d":150,"h":80,"window":true,"windowRim":20,"lidGrip":"hole","lidText":"Tee"}"#);
        let b = g.o.norm();
        let c = b.calc();
        assert_eq!((c.window, c.lid_grip.as_deref(), c.window_text), (Some(20.0), None, Some(b.lid_h + 6.0)));
        let mut h = BoxGen::default();
        h.load(&g.save());
        assert_eq!((h.o.win, h.o.win_rim), (true, 20.0));
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        // the engraving sits in the strip in front of the window
        let ps = box_panels(&c);
        let l = drawer_labels(&ps, &b).unwrap();
        assert!(!l.lid_small && l.marks.len() == 1);
        assert_eq!(ps[l.marks[0].idx].name, "lidOuter");
        let top = l.marks[0].lines.iter().flatten().map(|q| q[1]).fold(f64::MIN, f64::max);
        assert!(top > 0.0 && top < 20.0 + b.lid_h + 6.0 - 2.0, "{top}");
        // the pane is tinted in the 3D view
        let (v, _) = g.panels3d(&ctx(&tx)).unwrap();
        let pane = v.as_array().unwrap().iter().find(|p| p["name"] == "windowPane").unwrap();
        assert_eq!(pane["tint"], json!([196, 222, 236]));
        // only lids that can take a window; the kit in its top box with the lift-off lid
        for (saved, want) in [(r#"{"type":"hingetop","window":true}"#, true), (r#"{"type":"slide","window":true}"#, true), (r#"{"type":"hingeduo","window":true}"#, false), (r#"{"type":"open","window":true}"#, false), (r#"{"type":"closed","window":true}"#, true), (r#"{"type":"kit","window":true,"top":"lift"}"#, true), (r#"{"type":"kit","window":true,"top":"hinge"}"#, true), (r#"{"type":"kit","window":true,"top":"duo"}"#, false), (r#"{"type":"kit","window":true,"top":"none"}"#, false), (r#"{"type":"kitflat","window":true,"flatLid":"slide"}"#, true), (r#"{"type":"kitflat","window":true,"flatLid":"duo"}"#, false), (r#"{"type":"traylid"}"#, false)] {
            g.reset();
            g.load(saved);
            assert_eq!(g.o.norm().calc().window.is_some(), want, "{saved}");
        }
        // a border too narrow for the pane: a warning instead of a window
        g.reset();
        g.load(r#"{"type":"lidbox","w":200,"d":150,"h":80,"window":true,"windowRim":5}"#);
        assert!(g.build(&ctx(&tx)).warn.contains(&tx.t("box.windowSkip")));
    }

    /// the kit offers the loose insert only with a top box, and builds it there
    #[test]
    fn kit_insert_goes_into_the_top_box() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kit","w":200,"d":160,"h":240,"top":"none","insCols":3}"#);
        assert_eq!(g.o.norm().calc().ins_cols, None);
        g.load(r#"{"type":"kit","w":200,"d":160,"h":240,"top":"lift","toph":60,"insCols":3,"insRows":2}"#);
        assert_eq!(g.o.norm().calc().ins_cols, Some(3.0));
        let out = g.build(&ctx(&tx));
        assert!(!out.warn.iter().any(|w| w == &tx.t("box.insSkip")));
        assert!(box_panels(&g.o.norm().calc()).iter().any(|p| p.name == "insX"));
    }

    /// drawer labels are engraved on the drawer fronts, top left first, below the grip hole and inside the front
    #[test]
    fn kit_drawer_labels_are_engraved_below_the_grip() {
        let tx = Texts::new("en");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kit","w":160,"d":120,"h":120,"rows":2,"cols":2,"cells":"dddd","labels":"M3, , M5, Plugs"}"#);
        let o = g.build(&ctx(&tx));
        assert!(o.warn.is_empty(), "{:?}", o.warn);
        let ps = box_panels(&g.o.norm().calc());
        let l = drawer_labels(&ps, &g.o.norm()).unwrap();
        let (marks, small): (Vec<(usize, Vec<Vec<[f64; 2]>>)>, usize) = (l.marks.iter().map(|m| (m.idx, m.lines.clone())).collect(), l.small);
        assert_eq!((marks.len(), small), (3, 0), "the empty entry leaves one drawer blank");
        // first label on the top left front, the last one on the bottom right front
        let at = |i: usize| ps[i].at.as_ref().unwrap().o;
        let (first, last) = (at(marks[0].0), at(marks[2].0));
        assert!(first[2] > last[2] + 1.0 && first[0] < last[0] - 1.0, "{first:?} {last:?}");
        for (i, lines) in &marks {
            let pn = &ps[*i];
            let grip = pn.holes.iter().flatten().flat_map(|h| h.iter().map(|q| q.y)).fold(f64::INFINITY, f64::min);
            for q in lines.iter().flatten() {
                assert!(q[0] > 0.0 && q[0] < pn.w && q[1] > 0.0 && q[1] < grip, "{q:?} on {}×{} below {grip}", pn.w, pn.h);
            }
        }
        // the 3D view gets the same text as thin strokes on those fronts
        let (v, _) = g.panels3d(&ctx(&tx)).unwrap();
        let with: Vec<usize> = (0..v.as_array().unwrap().len()).filter(|&i| v[i].get("marks").is_some_and(|m| m.as_array().is_some_and(|a| !a.is_empty()))).collect();
        let mut want: Vec<usize> = marks.iter().map(|m| m.0).collect();
        want.sort();
        assert_eq!(with, want);
        assert!(!super::super::box3d::Scene3::new(&v, 3.0, 0.0).is_empty());
        // the strokes are one clean area: no two rings of a label cross (an even-odd fill would leave gaps)
        let st = strokes(&marks[0].1, 0.3);
        let quads: usize = marks[0].1.iter().map(|l| l.len().saturating_sub(1)).sum();
        assert!(!st.is_empty() && st.len() < quads, "{} rings from {quads} pieces", st.len());
        let engraved = |o: &Out| o.parts.iter().flat_map(|p| &p.lines).filter(|l| l.mode == "engrave").count();
        assert!(engraved(&o) > 0);
        // without labels nothing is engraved; a text too long for its front is reported
        g.load(r#"{"type":"kit","labels":""}"#);
        assert_eq!(engraved(&g.build(&ctx(&tx))), 0);
        g.load(r#"{"type":"kit","rows":3,"cells":"dddddd","labels":"A very long label that cannot fit on such a low drawer front at all"}"#);
        let o = g.build(&ctx(&tx));
        assert_eq!(o.warn.len(), 1, "{:?}", o.warn);
        // a smaller height limit makes the text smaller
        let tall = |h: f64| {
            let mut g = BoxGen::default();
            g.load(&format!(r#"{{"type":"kit","w":160,"d":120,"h":120,"rows":2,"cols":2,"cells":"dddd","labels":"M3","labelH":{h}}}"#));
            let b = g.o.norm();
            let ps = box_panels(&b.calc());
            let l = drawer_labels(&ps, &b).unwrap();
            let ys: Vec<f64> = l.marks[0].lines.iter().flatten().map(|q| q[1]).collect();
            ys.iter().cloned().fold(f64::MIN, f64::max) - ys.iter().cloned().fold(f64::MAX, f64::min)
        };
        let (h5, h10) = (tall(5.0), tall(10.0));
        assert!((h10 / h5 - 2.0).abs() < 0.05, "{h5} {h10}");
    }

    /// an outline font gives a filled area (engraved as an area) or its outline (scored); bold and font are saved
    #[test]
    fn kit_drawer_labels_can_use_an_outline_font() {
        let tx = Texts::new("en");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kit","w":160,"d":120,"h":120,"rows":2,"cols":2,"cells":"dddd","labels":"Bolts, Nuts","labelFont":"Open Sans","labelBold":true}"#);
        let b = g.o.norm();
        let ps = box_panels(&b.calc());
        let l = drawer_labels(&ps, &b).unwrap();
        assert_eq!(l.marks.len(), 2);
        assert!(l.marks.iter().all(|m| m.lines.is_empty() && !m.area.is_empty()));
        let o = g.build(&ctx(&tx));
        let count = |o: &Out, mode: &str| o.parts.iter().flat_map(|p| &p.lines).filter(|l| l.mode == mode).count();
        assert!(count(&o, "engraveArea") > 0 && count(&o, "engrave") == 0, "{:?}", o.warn);
        // the area sits inside its front, below the grip
        for m in &l.marks {
            let pn = &ps[m.idx];
            let grip = pn.holes.iter().flatten().flat_map(|h| h.iter().map(|q| q.y)).fold(f64::INFINITY, f64::min);
            assert!(m.area.iter().flatten().flatten().all(|q| q[0] > 0.0 && q[0] < pn.w && q[1] > 0.0 && q[1] < grip));
            assert!(!m.rings3d("engrave").is_empty() && !m.rings3d("score").is_empty());
        }
        g.o.label_inner = "score".into();
        let o = g.build(&ctx(&tx));
        assert!(count(&o, "engrave") > 0 && count(&o, "engraveArea") == 0);
        let saved: Value = serde_json::from_str(&g.save()).unwrap();
        assert_eq!((saved["labelFont"].as_str(), saved["labelBold"].as_bool(), saved["labelInner"].as_str()), (Some("Open Sans"), Some(true), Some("score")));
    }

    /// keyholes are saved; a top row too low for them is reported
    #[test]
    fn kit_hanging_is_saved_and_warns_when_it_does_not_fit() {
        let tx = Texts::new("en");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kit","w":160,"d":120,"h":120,"rows":2,"cols":2,"cells":"dddd","hang":8}"#);
        assert!(g.build(&ctx(&tx)).warn.is_empty());
        assert_eq!(serde_json::from_str::<Value>(&g.save()).unwrap()["hang"].as_f64(), Some(8.0));
        g.load(r#"{"type":"kit","h":40,"rows":2,"hang":8}"#);
        let o = g.build(&ctx(&tx));
        assert!(o.warn.iter().any(|w| w == &tx.t("box.hangSkip")), "{:?}", o.warn);
    }

    /// the grip choice reaches the drawers, is saved, and labels move below a notch
    #[test]
    fn drawer_grip_is_saved_and_labels_stay_below_a_notch() {
        let tx = Texts::new("en");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kit","w":160,"d":120,"h":120,"rows":2,"cols":2,"cells":"dddd","grip":"notch","labels":"A, B, C, D"}"#);
        let b = g.o.norm();
        assert_eq!(b.calc().grip.as_deref(), Some("notch"));
        let ps = box_panels(&b.calc());
        let l = drawer_labels(&ps, &b).unwrap();
        assert_eq!(l.marks.len(), 4);
        for m in &l.marks {
            let pn = &ps[m.idx];
            let dip = pn.pts.iter().filter(|q| q.y > 1e-6 && q.y < pn.h - 1e-6 && q.x > 1e-6 && q.x < pn.w - 1e-6).map(|q| q.y).fold(f64::MAX, f64::min);
            assert!(dip < pn.h - 4.0, "the front has a notch");
            assert!(m.lines.iter().flatten().all(|q| q[1] < dip), "label below the notch");
        }
        assert!(g.build(&ctx(&tx)).warn.is_empty());
        g.o.grip = "knob".into();
        g.o.knob = 5.0;
        let saved: Value = serde_json::from_str(&g.save()).unwrap();
        assert_eq!((saved["grip"].as_str(), saved["knob"].as_f64()), (Some("knob"), Some(5.0)));
        assert_eq!(g.o.norm().calc().knob, Some(5.0));
        // a box without drawers gets no grip
        g.load(r#"{"type":"closed","grip":"notch"}"#);
        assert_eq!(g.o.norm().calc().grip, None);
    }

    /// stacking is saved and only reaches the calculation without a top box and without feet
    #[test]
    fn kit_stacking_needs_a_flat_top_and_bottom() {
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kit","rows":2,"cols":2,"cells":"dddd","stack":true}"#);
        assert_eq!(g.o.norm().calc().stack, Some(true));
        assert_eq!(box_panels(&g.o.norm().calc()).iter().filter(|p| p.name == "kitPeg").count(), 2);
        assert_eq!(serde_json::from_str::<Value>(&g.save()).unwrap()["stack"].as_bool(), Some(true));
        for extra in [r#""top":"hinge""#, r#""base":"plinth""#] {
            g.load(&format!(r#"{{"type":"kit","rows":2,"cols":2,"cells":"dddd","stack":true,{extra}}}"#));
            assert_eq!(g.o.norm().calc().stack, None, "{extra}");
        }
    }

    /// cable holes are saved and a hole too big for a cell is reported
    #[test]
    fn kit_cable_holes_are_saved_and_warn_when_too_big() {
        let tx = Texts::new("en");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kit","w":200,"d":120,"h":160,"rows":2,"cols":3,"cells":"dolrdo","cable":10}"#);
        assert!(g.build(&ctx(&tx)).warn.is_empty(), "{:?}", g.build(&ctx(&tx)).warn);
        assert_eq!(serde_json::from_str::<Value>(&g.save()).unwrap()["cable"].as_f64(), Some(10.0));
        g.load(r#"{"type":"kit","w":120,"d":120,"h":100,"rows":2,"cols":3,"cells":"dolrdo","cable":40}"#);
        let o = g.build(&ctx(&tx));
        assert!(o.warn.iter().any(|w| w == &tx.t("box.cableSkip")), "{:?}", o.warn);
    }

    /// lips are saved and reach every open cell
    #[test]
    fn kit_lips_are_saved() {
        let tx = Texts::new("en");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kit","w":200,"d":120,"h":160,"rows":2,"cols":3,"cells":"dolood","lip":15}"#);
        let o = g.build(&ctx(&tx));
        assert!(o.warn.is_empty(), "{:?}", o.warn);
        assert_eq!(box_panels(&g.o.norm().calc()).iter().filter(|p| p.name == "kitLip").count(), 3);
        assert_eq!(serde_json::from_str::<Value>(&g.save()).unwrap()["lip"].as_f64(), Some(15.0));
    }

    /// every example builds without warnings, keeps the material settings and uses what it is meant to show
    #[test]
    fn kit_examples_build_cleanly_and_keep_the_material() {
        let tx = Texts::new("de");
        for e in KIT_EXAMPLES {
            let mut g = BoxGen::default();
            g.load(r#"{"type":"closed","t":4,"finger":12,"kerf":0.15,"tool":0,"hang":5,"labels":"old"}"#);
            apply_example(&mut g.o, e, &tx);
            let b = g.o.norm();
            assert_eq!(b.kind, "kit");
            assert_eq!((b.t, b.finger, b.kerf), (4.0, 12.0, 0.15), "{e}");
            let out = g.build(&ctx(&tx));
            assert!(out.warn.is_empty(), "{e}: {:?}", out.warn);
            let ps = box_panels(&b.calc());
            let has = |n: &str| ps.iter().any(|p| p.name == n);
            match e {
                "screws" => assert_eq!(drawer_labels(&ps, &b).unwrap().marks.len(), 12),
                "spices" => {
                    assert_eq!(ps.iter().filter(|p| p.name == "kitLip").count(), 6);
                    assert_eq!(drawer_labels(&ps, &b).unwrap().marks.len(), 6);
                    assert!(b.hang > 0.0);
                }
                "charge" => {
                    assert!(b.cable > 0.0 && b.labels.is_empty() && b.hang == 0.0, "old values are gone");
                }
                "advent" => {
                    let mut days: Vec<u32> = b.labels.split(',').map(|v| v.trim().parse().unwrap()).collect();
                    days.sort_unstable();
                    assert_eq!(days, (1..=24).collect::<Vec<_>>());
                    assert_eq!(drawer_labels(&ps, &b).unwrap().marks.len(), 24);
                }
                _ => assert!(has("kitStop") && has("kitFoot") && has("kitDoor")),
            }
        }
    }

    /// magazine file: its fields are saved, reach the calculation only for this type, the label holder sits on the tall
    /// spine at the front with the engraving beside it (clear of the grip hole), and a too narrow spine warns about the grip
    #[test]
    fn magazine_file_is_saved_engraved_and_warned() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"file","w":90,"d":240,"h":300,"fileLow":30,"fileCut":"straight","fileGrip":true,"card":true,"lidText":"2026","lidH":20}"#);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!((again.o.kind.as_str(), again.o.file_low, again.o.file_cut.as_str(), again.o.file_grip, again.o.card), ("file", 30.0, "straight", true, true));
        let b = g.o.norm();
        let c = b.calc();
        assert_eq!((c.file_low, c.file_cut.as_deref(), c.file_grip, c.card_on.as_deref()), (Some(30.0), Some("straight"), Some(true), Some("front")));
        assert!(g.build(&ctx(&tx)).warn.is_empty(), "{:?}", g.build(&ctx(&tx)).warn);
        let ps = box_panels(&c);
        let l = drawer_labels(&ps, &b).unwrap();
        assert_eq!(l.marks.len(), 1);
        let i = l.marks[0].idx;
        assert_eq!(ps[i].name, "front");
        let cards = card_spots(&ps, i, b.t);
        assert_eq!(cards.len(), 1);
        let grip = ps[i].holes.as_ref().unwrap()[0].iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |r, q| [r[0].min(q.x), r[1].min(q.y), r[2].max(q.x), r[3].max(q.y)]);
        for q in l.marks[0].lines.iter().flatten() {
            for r in cards.iter().chain([&grip]) {
                assert!(q[0] < r[0] || q[0] > r[2] || q[1] < r[1] || q[1] > r[3], "text under the holder or in the grip at {q:?}");
            }
        }
        // only this type sends the fields; the default is a curved cut with a grip hole and a 35 % low side
        g.load(r#"{"type":"open"}"#);
        let c = g.o.norm().calc();
        assert_eq!((c.file_low, c.file_cut, c.file_grip), (None, None, None));
        let mut f = BoxGen::default();
        f.load(r#"{"type":"file","fileLow":200,"fileCut":"zigzag"}"#);
        assert_eq!((f.o.file_low, f.o.file_cut.as_str(), f.o.file_grip), (35.0, "curve", true));
        assert_eq!(Opts { file_low: 200.0, file_cut: "x".into(), ..f.o.clone() }.norm().file_low, 90.0);
        assert_eq!(Opts { file_cut: "x".into(), ..f.o.clone() }.norm().file_cut, "curve");
        // a spine too narrow for a grip hole: warned
        g.load(r#"{"type":"file","w":30,"d":200,"h":250}"#);
        assert!(g.build(&ctx(&tx)).warn.contains(&tx.t("box.fileGripSkip")));
        g.load(r#"{"type":"file","w":30,"d":200,"h":250,"fileGrip":false}"#);
        assert!(!g.build(&ctx(&tx)).warn.contains(&tx.t("box.fileGripSkip")));
    }

    /// parts bin: low front and cut come from its own settings (saved apart from the magazine file), keyholes go into the
    /// tall back, the label holder and the engraving share the low front
    #[test]
    fn parts_bin_is_saved_and_labelled_on_the_front() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"bin","w":120,"d":200,"h":120,"binLow":55,"binCut":"curve","hang":8,"card":true,"lidText":"M4","lidH":12}"#);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!((again.o.bin_low, again.o.bin_cut.as_str(), again.o.file_low, again.o.file_cut.as_str()), (55.0, "curve", 35.0, "curve"));
        let b = g.o.norm();
        let c = b.calc();
        assert_eq!((c.file_low, c.file_cut.as_deref(), c.file_grip, c.card_on.as_deref(), c.hang), (Some(55.0), Some("curve"), None, Some("front"), Some(8.0)));
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        let ps = box_panels(&c);
        assert_eq!(ps.iter().find(|p| p.name == "back").unwrap().holes.as_ref().map_or(0, Vec::len), 2);
        let l = drawer_labels(&ps, &b).unwrap();
        assert_eq!(l.marks.len(), 1);
        let i = l.marks[0].idx;
        assert_eq!(ps[i].name, "front");
        let cards = card_spots(&ps, i, b.t);
        assert_eq!(cards.len(), 1);
        for q in l.marks[0].lines.iter().flatten() {
            let r = cards[0];
            assert!(q[0] < r[0] || q[0] > r[2] || q[1] < r[1] || q[1] > r[3], "text under the holder at {q:?}");
        }
        // defaults: the front is half the height, the sides are cut straight
        let mut f = BoxGen::default();
        f.load(r#"{"type":"bin"}"#);
        let c = f.o.norm().calc();
        assert_eq!((c.file_low, c.file_cut.as_deref()), (Some(50.0), Some("straight")));
    }

    /// treasure chest: the lid height is saved and sent only for the chest; too shallow for the round lid means
    /// "too small"; the 3D view draws the bent strip and turns it with the caps when the lid opens
    #[test]
    fn chest_is_saved_checked_and_opens_in_3d() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"chest","w":160,"d":100,"h":120,"chestLid":45,"lidText":"Schatz","lidH":12}"#);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!((again.o.kind.as_str(), again.o.chest_lid), ("chest", 45.0));
        let c = g.o.norm().calc();
        assert_eq!(c.chest_lid, Some(45.0));
        assert_eq!(Opts { kind: "closed".into(), ..g.o.clone() }.norm().calc().chest_lid, None);
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        let ps = box_panels(&c);
        let l = drawer_labels(&ps, &g.o.norm()).unwrap();
        assert_eq!(ps[l.marks[0].idx].name, "front");
        // too shallow for the round lid
        let mut small = BoxGen::default();
        small.load(r#"{"type":"chest","w":160,"d":20,"h":120}"#);
        assert_eq!(small.build(&ctx(&tx)).warn, vec![tx.t("box.tooSmall")]);
        // 3D: the strip is drawn along x and goes up with the caps
        let v = serde_json::to_value(&ps).unwrap();
        let shut = super::super::box3d::Scene3::new_open(&v, 3.0, 0.0, &[0.0]);
        let open = super::super::box3d::Scene3::new_open(&v, 3.0, 0.0, &[1.0]);
        assert_eq!(shut.groups(), 1);
        let lid = ps.iter().position(|p| p.name == "chestLid").unwrap();
        assert_eq!(shut.group_of(lid), Some(0));
        let top = |s: &super::super::box3d::Scene3| s.top_of(lid);
        assert!((top(&shut) - 120.0 + 1.5).abs() < 0.01, "closed lid top {}", top(&shut));
        assert!(top(&open) > 140.0, "the open lid stands up behind the box: {}", top(&open));
    }

    /// treasure chest: pattern, insert and feet are sent and built like on the other boxes; key holes, label holder
    /// and stacking stay off (the round lid has no room for them)
    #[test]
    fn chest_takes_pattern_insert_and_feet() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"chest","w":200,"d":120,"h":150,"pattern":"love","patternOn":"all","insCols":3,"insRows":2,"base":"feet","baseh":15,"hang":8,"card":true,"stack":true}"#);
        let c = g.o.norm().calc();
        assert_eq!((c.pattern.as_deref(), c.pattern_on.as_deref()), (Some("love"), Some("all")));
        assert_eq!((c.ins_cols, c.ins_rows, c.base.as_deref(), c.baseh), (Some(3.0), Some(2.0), Some("feet"), Some(15.0)));
        assert_eq!((c.hang, c.card_on.as_deref(), c.stack), (None, None, None));
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        let ps = box_panels(&c);
        for n in ["insX", "insY", "kitFoot", "chestCap", "chestLid", "chestCheek", "chestPeg"] {
            assert!(ps.iter().any(|p| p.name == n), "{n} missing");
            assert_ne!(tx.t(&format!("gen.3d.p.{n}")), format!("gen.3d.p.{n}"));
        }
        assert!(ps.iter().filter(|p| p.name == "chestCap").all(|p| p.holes.as_ref().map_or(0, Vec::len) > 1));
    }

    /// electronics enclosure: every choice is saved, sent only for this type, built without a warning, and its lid lifts
    /// off in the 3D view; too small a box says so instead of leaving parts out silently
    #[test]
    fn case_is_saved_built_and_opens_in_3d() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"case","w":180,"d":130,"h":80,"caseScrew":"m4","caseBoard":"pi","caseTurn":100,"caseDx":-5,"caseDy":8,"caseFan":60,"caseFanOn":"left","caseGrill":false,"caseCables":2,"caseCableD":12,"caseCableOn":"back","casePlugOn":"right","casePlugW":20,"casePlugH":15,"casePlugX":-10,"casePlugZ":4,"caseVents":false,"pattern":"love","patternOn":"lid","base":"feet","baseh":15,"lidText":"CNC"}"#);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!(again.o.case, g.o.norm().case);
        let c = again.o.case.clone();
        assert_eq!((c.screw.as_str(), c.board.as_str(), c.turn, c.dx, c.fan, c.fan_on.as_str(), c.grill, c.vents, c.plug_x), ("m4", "pi", 90.0, -5.0, 60.0, "left", false, false, -10.0));
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        let calc = g.o.norm().calc();
        assert_eq!(calc.case, Some(c));
        assert_eq!(Opts { kind: "open".into(), ..g.o.clone() }.norm().calc().case, None);
        let ps = box_panels(&calc);
        let lid = ps.iter().position(|p| p.name == "caseLid").unwrap();
        assert_eq!(ps.iter().filter(|p| p.name == "kitFoot").count(), 2);
        assert!(ps[lid].holes.as_ref().unwrap().len() > 8, "screws and pattern");
        let (v, t) = g.panels3d(&ctx(&tx)).unwrap();
        let shut = super::super::box3d::Scene3::new_open(&v, t, 0.0, &[0.0]);
        let open = super::super::box3d::Scene3::new_open(&v, t, 0.0, &[1.0]);
        assert_eq!((shut.groups(), shut.group_of(lid)), (1, Some(0)));
        assert!((shut.top_of(lid) - 83.0).abs() < 1e-6 && open.top_of(lid) > 110.0, "{}", open.top_of(lid));
        // nonsense in a file is ignored or put into its limits
        let mut bad = BoxGen::default();
        bad.load(r#"{"type":"case","caseScrew":"x","caseBoard":"toaster","caseFan":77,"caseCables":2.4,"casePlugOn":"roof"}"#);
        let c = bad.o.norm().case;
        assert_eq!((c.screw.as_str(), c.board.as_str(), c.fan, c.cables, c.plug_on.as_str()), ("m3", "uno", 0.0, 2.0, "none"));
        // the start values fit into the default box
        let mut start = BoxGen::default();
        start.load(r#"{"type":"case"}"#);
        assert!(start.build(&ctx(&tx)).warn.is_empty(), "{:?}", start.build(&ctx(&tx)).warn);
        // too small for board and fan: both are named; far too flat: no box at all
        start.load(r#"{"type":"case","w":70,"d":60,"h":40,"caseFan":80}"#);
        let w = start.build(&ctx(&tx)).warn;
        assert!(w.contains(&tx.t("box.caseBoardSkip")) && w.contains(&tx.t("box.caseFanSkip")), "{w:?}");
        start.load(r#"{"type":"case","w":100,"d":80,"h":15}"#);
        assert!(start.build(&ctx(&tx)).parts.is_empty());
    }

    /// the insert with holes: saved, built instead of the compartments, and said when it does not fit
    #[test]
    fn rack_is_saved_built_and_named() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        let n = |g: &BoxGen, name: &str| box_panels(&g.o.norm().calc()).iter().filter(|p| p.name == name).count();
        for (kind, more) in [("open", ""), ("closed", ""), ("lidbox", ""), ("pulltop", ""), ("hingetop", ""), ("slide", ""), ("chest", ""), ("kit", r#","top":"lift","toph":70"#)] {
            g.load(&format!(r#"{{"type":"{kind}","w":200,"d":150,"h":200,"insCols":3,"insWhat":"holes","rackD":10,"rackWeb":5,"rackH":40{more}}}"#));
            assert!(g.build(&ctx(&tx)).warn.is_empty(), "{kind}: {:?}", g.build(&ctx(&tx)).warn);
            assert_eq!((n(&g, "rackPlate"), n(&g, "rackSide"), n(&g, "insX")), (2, 2, 0), "{kind}");
            let mut again = BoxGen::default();
            again.load(&g.save());
            assert!(box_panels(&again.o.norm().calc()) == box_panels(&g.o.norm().calc()));
        }
        for p in ["rackPlate", "rackSide"] {
            assert_ne!(tx.t(&format!("gen.3d.p.{p}")), format!("gen.3d.p.{p}"));
        }
        let mut g = BoxGen::default();
        g.load(r#"{"type":"open","w":120,"d":80,"h":20,"insWhat":"holes"}"#);
        assert_eq!(g.build(&ctx(&tx)).warn, vec![tx.t("box.rackSkip")]);
        // back to compartments, and boxes without an insert
        g.load(r#"{"type":"open","h":60,"insWhat":"cells","insCols":3}"#);
        assert_eq!((n(&g, "rackPlate"), n(&g, "insX") > 0), (0, true));
        g.load(r#"{"type":"tray","insWhat":"holes"}"#);
        assert_eq!((n(&g, "rackPlate"), g.build(&ctx(&tx)).warn.len()), (0, 0));
        g.load(r#"{"type":"open","insWhat":"nonsense","rackD":1e9}"#);
        assert!(g.o.ins_what == "holes" && g.o.norm().rack[0] <= 100.0);
    }

    /// the closure in front: saved, built, named, and said when it does not fit
    #[test]
    fn lock_is_saved_built_and_named() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        let parts = |g: &BoxGen| box_panels(&g.o.norm().calc()).iter().filter(|p| p.name.starts_with("lock")).count();
        for kind in LOCK_KINDS {
            g.load(&format!(r#"{{"type":"{kind}","w":200,"d":150,"h":160,"lock":6,"card":true,"insCols":2,"insRows":2,"sideGrip":"bar","lidText":"Anna"}}"#));
            assert!(g.build(&ctx(&tx)).warn.is_empty(), "{kind}: {:?}", g.build(&ctx(&tx)).warn);
            assert_eq!(parts(&g), 3, "{kind}");
            let mut again = BoxGen::default();
            again.load(&g.save());
            assert!(box_panels(&again.o.norm().calc()) == box_panels(&g.o.norm().calc()));
            g.load(&format!(r#"{{"type":"{kind}","lock":3,"t":4}}"#));
            assert_eq!(parts(&g), 2, "no pin of 4 mm wood in a 4 mm hole");
            g.load(&format!(r#"{{"type":"{kind}","lock":0,"t":3}}"#));
            assert_eq!(parts(&g), 0);
        }
        for n in ["lockBase", "lockLid", "lockPin"] {
            assert_ne!(tx.t(&format!("gen.3d.p.{n}")), format!("gen.3d.p.{n}"));
        }
        let mut g = BoxGen::default();
        g.load(r#"{"type":"hingetop","w":100,"d":80,"h":24,"lock":6}"#);
        assert_eq!((parts(&g), g.build(&ctx(&tx)).warn), (0, vec![tx.t("box.lockSkip")]));
        // other kinds: kept, but not built and not mentioned
        g.load(r#"{"type":"closed","h":60}"#);
        assert!(g.o.lock == 6.0 && parts(&g) == 0 && g.build(&ctx(&tx)).warn.is_empty());
    }

    /// what was saved before the sorting box, the jewellery box and the box with two lids had feet, grips and so on: values
    /// left over from another type did not count there, and the box stays as it was
    #[test]
    fn old_boxes_do_not_grow_extras() {
        let extras = json!({ "w": 200, "d": 170, "h": 100, "base": "feet", "hang": 8, "card": true, "sideGrip": "hole", "lock": 6, "insCols": 3, "lift": "full" });
        for kind in ["hingeduo", "jewel", "tray", "traylid", "hingetop"] {
            let mut new = BoxGen::default();
            let mut set = extras.clone();
            set["type"] = json!(kind);
            // short settings, as the AI access sends them, count as they are
            new.load(&set.to_string());
            let full = box_panels(&new.o.norm().calc());
            let names = |v: &[Panel], n: &str| v.iter().filter(|p| p.name == n).count();
            assert!(names(&full, "kitFoot") == 2 && names(&full, "cardFrame") == 1, "{kind}");
            let mut again = BoxGen::default();
            again.load(&new.save());
            assert!(box_panels(&again.o.norm().calc()) == full, "{kind}");
            // the same without the mark of today
            let mut old: Value = serde_json::from_str(&new.save()).unwrap();
            old.as_object_mut().unwrap().remove("rev");
            let mut g = BoxGen::default();
            g.load(&old.to_string());
            let ps = box_panels(&g.o.norm().calc());
            if kind == "hingetop" {
                assert!(ps == full);
                continue;
            }
            let mut bare = BoxGen::default();
            bare.load(&json!({ "type": kind, "w": 200, "d": 170, "h": 100 }).to_string());
            assert!(ps == box_panels(&bare.o.norm().calc()), "{kind}");
        }
    }

    /// what was saved before hinged and sliding lids took a window and cup, money holder and book a pattern: a leftover from
    /// another type did not count there
    #[test]
    fn old_boxes_do_not_grow_a_window_or_a_pattern() {
        for (set, win, pat) in [
            (json!({ "type": "hingetop" }), false, true),
            (json!({ "type": "jewel" }), false, true),
            (json!({ "type": "slide" }), false, true),
            (json!({ "type": "kit", "top": "hinge" }), false, true),
            (json!({ "type": "kit", "top": "lift" }), true, true),
            (json!({ "type": "kitflat", "flatLid": "slide" }), false, true),
            (json!({ "type": "kitflat", "flatLid": "lift" }), true, true),
            (json!({ "type": "lidbox" }), true, true),
            (json!({ "type": "flexcup" }), true, false),
            (json!({ "type": "money" }), true, false),
            (json!({ "type": "slidebook" }), true, false),
        ] {
            let mut new = BoxGen::default();
            let mut s = json!({ "w": 200, "d": 170, "h": 160, "window": true, "windowRim": 20, "pattern": "love", "patternOn": "all" });
            s.as_object_mut().unwrap().extend(set.as_object().unwrap().clone());
            new.load(&s.to_string());
            assert!(new.o.win && new.o.pat == "love", "{set}");
            let full: Value = serde_json::from_str(&new.save()).unwrap();
            for rev in [Some(3), Some(2), None] {
                let mut old = full.clone();
                match rev {
                    Some(r) => old["rev"] = json!(r),
                    None => drop(old.as_object_mut().unwrap().remove("rev")),
                }
                let mut g = BoxGen::default();
                g.load(&old.to_string());
                let now = rev == Some(3);
                assert_eq!((g.o.win, g.o.pat == "love"), (now || win, now || pat), "{set} {rev:?}");
            }
        }
    }

    /// sliding lid: the pane lies on top, so the engraving stays clear of the pane and of the grip slot
    #[test]
    fn engraving_on_a_sliding_lid_stays_off_the_pane() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        for (kind, lid) in [("slide", "slideLid"), ("hingetop", "hingeLid"), ("jewel", "hingeLid")] {
            g.reset();
            g.load(&json!({ "type": kind, "w": 200, "d": 150, "h": 90, "window": true, "windowRim": 15, "lidText": "Tee", "lidH": 14, "lock": 6 }).to_string());
            let b = g.o.norm();
            let out = g.build(&ctx(&tx));
            assert!(out.warn.is_empty(), "{kind}: {:?}", out.warn);
            let ps = box_panels(&b.calc());
            let l = drawer_labels(&ps, &b).unwrap();
            assert_eq!((l.marks.len(), ps[l.marks[0].idx].name.as_str()), (1, lid));
            let ys: Vec<f64> = l.marks[0].lines.iter().chain(l.marks[0].area.iter().flatten()).flatten().map(|q| q[1]).collect();
            let (lo, hi) = (ys.iter().fold(f64::MAX, |a, b| a.min(*b)), ys.iter().fold(f64::MIN, |a, b| a.max(*b)));
            assert!(hi - lo > 13.0, "{kind}: full height {}", hi - lo);
            let pane = ps.iter().find(|p| p.name == "windowPane").unwrap();
            let y0 = pane.at.unwrap().o[1] - ps[l.marks[0].idx].at.unwrap().o[1];
            assert!(hi < y0 + if kind == "slide" { 0.0 } else { 4.0 }, "{kind}: {hi} {y0}");
            let slot = ps[l.marks[0].idx].holes.iter().flatten().filter(|h| h.iter().all(|q| q.y < y0)).flatten().map(|q| q.y).fold(0.0, f64::max);
            assert!(slot > 5.0 && lo > slot, "{kind}: {lo} {slot}");
        }
    }

    /// two hinged lids: the insert and the tray are offered, the wall in the middle can be taken out, and all of it together
    /// builds without a warning; the engraving stays off the slots of the closure
    #[test]
    fn two_lids_take_an_insert_a_tray_and_a_closure() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        let count = |g: &BoxGen, n: &str| box_panels(&g.o.norm().calc()).iter().filter(|p| p.name == n).count();
        g.load(r#"{"type":"hingeduo","w":240,"d":190,"h":110}"#);
        assert!(g.o.insert_kind() == Some(DUO_RAIL) && g.o.lift_kind() && g.o.has_lock() && g.o.has_base() && g.o.side_grip_kind());
        assert_eq!((count(&g, "divX"), count(&g, "duoRail")), (1, 0));
        g.load(r#"{"type":"hingeduo","duoOpen":true}"#);
        assert_eq!((count(&g, "divX"), count(&g, "duoRail")), (0, 2));
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert!(again.o.duo_open);
        g.load(r#"{"type":"hingeduo","duoOpen":false,"insCols":3,"insRows":2,"lift":"two","liftCols":3,"liftRows":1,"liftGrip":false,"lock":6,"sideGrip":"bar","base":"plinth","card":true,"hang":8,"lidText":"Werkzeug"}"#);
        assert!(g.build(&ctx(&tx)).warn.is_empty(), "{:?}", g.build(&ctx(&tx)).warn);
        for (n, k) in [("duoRail", 2), ("divX", 0), ("insX", 1), ("insY", 2), ("ltBottom", 2), ("lockLid", 2), ("lockPin", 1), ("sideHandle", 4), ("kitPlinth", 4), ("cardFrame", 1)] {
            assert_eq!(count(&g, n), k, "{n}");
        }
        for kind in LOCK_KINDS {
            g.load(&format!(r#"{{"type":"{kind}","w":200,"d":150,"h":160,"hang":0,"lift":"none","lock":6,"lidText":"Anna","lidH":10,"lidAt":"lid"}}"#));
            let ps = box_panels(&g.o.norm().calc());
            let i = lid_panel(&ps, &g.o).unwrap();
            let l = drawer_labels(&ps, &g.o).unwrap();
            let m = l.marks.iter().find(|m| m.idx == i).unwrap_or_else(|| panic!("{kind}: no text"));
            let b = m.lines.iter().flatten().chain(m.area.iter().flatten().flatten()).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
            for h in ps[i].holes.iter().flatten() {
                assert!(!h.iter().any(|q| q.x > b[0] && q.x < b[2] && q.y > b[1] && q.y < b[3]), "{kind}: a slot sits in the text");
            }
        }
        // many narrow compartments: the reason for the missing keyholes is named
        g.load(r#"{"type":"tray","w":120,"d":120,"h":60,"lidText":"","lock":0,"hang":8,"nx":0,"ny":12,"sideGrip":"none","base":"none","card":false}"#);
        assert_eq!(g.build(&ctx(&tx)).warn, vec![tx.t("box.hangSkipDiv")]);
        g.load(r#"{"type":"tray","h":18,"ny":0}"#);
        assert_eq!(g.build(&ctx(&tx)).warn, vec![tx.t("box.hangSkipBox")]);
    }

    /// carrying grips on the sides: saved, built, named, and said when they do not fit
    #[test]
    fn side_grips_are_saved_built_and_named() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        let bars = |g: &BoxGen| box_panels(&g.o.norm().calc()).iter().filter(|p| p.name == "sideHandle").count();
        for kind in SIDE_GRIP_KINDS {
            for grip in ["hole", "bar"] {
                g.load(&format!(r#"{{"type":"{kind}","w":220,"d":170,"h":180,"sideGrip":"{grip}","insCols":2,"insRows":2}}"#));
                assert!(g.build(&ctx(&tx)).warn.is_empty(), "{kind} {grip}: {:?}", g.build(&ctx(&tx)).warn);
                assert_eq!(bars(&g), if grip == "bar" { 4 } else { 0 }, "{kind} {grip}");
                let mut again = BoxGen::default();
                again.load(&g.save());
                assert!(box_panels(&again.o.norm().calc()) == box_panels(&g.o.norm().calc()));
            }
        }
        assert_ne!(tx.t("gen.3d.p.sideHandle"), "gen.3d.p.sideHandle");
        g.load(r#"{"type":"lidbox","sideGrip":"hole","lift":"full"}"#);
        assert_eq!(g.build(&ctx(&tx)).warn, vec![tx.t("box.sideGripTray")]);
        g.load(r#"{"type":"lidbox","sideGrip":"bar"}"#);
        assert!(g.build(&ctx(&tx)).warn.is_empty() && bars(&g) == 4);
        g.load(r#"{"d":60,"lift":"none","insCols":1,"insRows":1}"#);
        assert_eq!((bars(&g), g.build(&ctx(&tx)).warn), (0, vec![tx.t("box.sideGripSkip")]));
        // other kinds: kept, but not built and not mentioned
        g.load(r#"{"type":"handle","d":170}"#);
        assert!(g.o.side_grip == "bar" && bars(&g) == 0 && g.build(&ctx(&tx)).warn.is_empty());
        g.load(r#"{"type":"open","sideGrip":"nonsense"}"#);
        assert_eq!(g.o.side_grip, "bar");
    }

    /// the lift-out tray: saved, built where it can come out, named in the 3D view, and said when it does not fit
    #[test]
    fn lift_out_tray_is_saved_built_and_named() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        let n = |g: &BoxGen| box_panels(&g.o.norm().calc()).iter().filter(|p| p.name == "ltBottom").count();
        g.load(r#"{"type":"hingetop","w":220,"d":160,"h":100,"insCols":3,"insRows":2,"lift":"two","liftH":32,"liftCols":2,"liftRows":1,"liftGrip":true}"#);
        assert_eq!(n(&g), 2);
        assert!(g.build(&ctx(&tx)).warn.is_empty(), "{:?}", g.build(&ctx(&tx)).warn);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert!(again.o.lift == g.o.lift && again.o.lift_size == "two" && box_panels(&again.o.norm().calc()) == box_panels(&g.o.norm().calc()));
        for p in box_panels(&g.o.norm().calc()) {
            let k = format!("gen.3d.p.{}", p.name);
            assert_ne!(tx.t(&k), k);
        }
        // no wall for a finger hole, then no room for the tray at all
        g.load(r#"{"type":"hingetop","liftCols":1}"#);
        assert_eq!(g.build(&ctx(&tx)).warn, vec![tx.t("box.liftGripSkip")]);
        g.load(r#"{"type":"hingetop","liftGrip":false}"#);
        assert!(g.build(&ctx(&tx)).warn.is_empty());
        g.load(r#"{"type":"open","h":25,"insCols":1,"insRows":1}"#);
        assert_eq!((n(&g), g.build(&ctx(&tx)).warn), (0, vec![tx.t("box.liftSkip")]));
        // a fixed or a sliding lid: the setting stays, but nothing is built and nothing is said
        for kind in ["closed", "slide", "tray", "case"] {
            g.load(&format!(r#"{{"type":"{kind}","h":100}}"#));
            assert!(!g.o.lift_kind() && n(&g) == 0 && g.o.lift_size == "two" && g.build(&ctx(&tx)).warn.is_empty(), "{kind}");
        }
        // the kit only with a box on top, the chest in its lower box
        g.load(r#"{"type":"kit","h":240,"top":"none"}"#);
        assert_eq!(n(&g), 0);
        g.load(r#"{"type":"kit","top":"lift","toph":60}"#);
        assert_eq!(n(&g), 2);
        g.load(r#"{"type":"chest","h":160}"#);
        assert_eq!(n(&g), 2);
        g.load(r#"{"type":"open","lift":"nonsense","liftH":1e9,"liftCols":0}"#);
        assert!(g.o.lift_size == "two" && g.o.norm().lift.h <= 500.0 && g.o.norm().lift.cols >= 1.0);
    }

    /// own compartments: saved, built and warned about; only where the kind has walls to move
    #[test]
    fn own_compartments_reach_the_panels() {
        let tx = Texts::new("en");
        let mut g = BoxGen::default();
        let n = |g: &BoxGen, name: &str| box_panels(&g.o.norm().calc()).iter().filter(|p| p.name == name).count();
        g.load(r#"{"type":"tray","w":200,"d":120,"h":40,"nx":1,"ny":2,"cellOwn":true,"cellX":[60,0,0],"cellY":[],"wallsOff":"h1.2"}"#);
        assert_eq!((n(&g, "divX"), n(&g, "divY")), (2, 2));
        assert!(g.build(&ctx(&tx)).warn.is_empty());
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert!(again.o.cells_own == g.o.cells_own && box_panels(&again.o.norm().calc()) == box_panels(&g.o.norm().calc()));
        // sizes that do not fit: equal cells and a warning
        g.load(r#"{"type":"tray","cellX":[190,0,0]}"#);
        assert_eq!(g.build(&ctx(&tx)).warn, vec![tx.t("box.cellSkip")]);
        // the loose insert: one left-out piece makes a T that can slide, one lonely wall falls over
        g.load(r#"{"type":"open","h":60,"insCols":2,"insRows":2,"cellOwn":false,"wallsOff":"v1.2"}"#);
        assert_eq!((n(&g, "insX"), n(&g, "insY")), (1, 1));
        assert_eq!(g.build(&ctx(&tx)).warn, vec![tx.t("box.cellSlides")]);
        g.load(r#"{"type":"open","wallsOff":"v1.1 v1.2"}"#);
        assert_eq!(g.build(&ctx(&tx)).warn, vec![tx.tv("box.cellAlone", &[("n", "1".into())])]);
        // a kind without own compartments: the drawers of the kit keep their walls
        g.load(r#"{"type":"kit","w":200,"d":160,"h":240,"drx":2,"dry":2}"#);
        assert!(g.o.norm().calc().walls.is_none());
        // the kit with a chest on top: the insert may be divided, the cabinet stays as it is
        g.load(r#"{"type":"kit","top":"lift","toph":60,"insCols":3,"insRows":2,"wallsOff":"v1.1","cellOwn":true,"cellX":[30,0,0]}"#);
        let cab = |ps: Vec<Panel>| ps.into_iter().filter(|p| !p.name.starts_with("ins")).collect::<Vec<_>>();
        let with = box_panels(&g.o.norm().calc());
        assert_eq!(with.iter().filter(|p| p.name == "insY").count(), 2);
        assert!(cab(with) == cab(box_panels(&BoxOptions { walls: None, ..g.o.norm().calc() })));
    }

    /// the carrier: settings survive saving, the examples hold their bottles (size + 5 mm, hand hole above the bottle), the
    /// rod is only in the 3D view, and nonsense gives no box
    #[test]
    fn caddy_is_saved_built_and_fits_the_bottles() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"caddy","w":300,"d":180,"h":90,"caddyGrip":"rod","caddyCols":3,"caddyRows":2,"caddyUp":140,"caddyRod":22,"caddyPads":false,"lidText":"PROST","pattern":"circles","patternOn":"ends"}"#);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!(again.o.caddy, CaddyOpts { grip: "rod".into(), cols: 3.0, rows: 2.0, up: 140.0, rod: 22.0, pads: false });
        assert_eq!(g.o.norm().calc().caddy, Some(again.o.caddy.clone()));
        assert_eq!(Opts { kind: "tray".into(), ..g.o.clone() }.norm().calc().caddy, None);
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty() && out.info[0].contains("230.0"), "{:?} {:?}", out.warn, out.info);
        assert!(out.parts.iter().any(|p| p.lines.iter().any(|l| l.mode == "engrave")), "engraving at the front");
        // the rod: an extra part of the 3D view only, from side to side, at the height of the holes
        let (v, t) = g.panels3d(&ctx(&tx)).unwrap();
        let n = v.as_array().unwrap().len();
        assert_eq!(n, out.parts.len() + 1);
        assert_eq!(v[n - 1]["name"], "caddyRod");
        let sc = super::super::box3d::Scene3::new(&v, t, 0.0);
        let hole = caddy_plan(&g.o.norm().calc()).rod.unwrap()[1];
        assert!((sc.top_of(n - 1) - hole - 11.0).abs() < 1e-6 && !sc.movable(), "{}", sc.top_of(n - 1));
        // examples for 3 and 6 mm material: every bottle of the list goes in, the hand hole starts above it
        for (name, bottle, thick) in [("beer05", 270.0, 70.5), ("beer033", 238.0, 63.0)] {
            for t in [3.0, 6.0] {
                let mut o = Opts { t, kind: "caddy".into(), ..defaults() };
                caddy_example(&mut o, name);
                let b = o.norm();
                let pl = caddy_plan(&b.calc());
                assert!((pl.cols, pl.rows) == (3, 2) && pl.cell.iter().all(|c| *c >= thick + 4.9), "{name}: {pl:?}");
                let [_, hg, z] = pl.hole.unwrap();
                assert!(z - hg / 2.0 >= t + bottle, "{name} {t}: hand hole at {}", z - hg / 2.0);
                g.o = o;
                assert!(g.build(&ctx(&tx)).warn.is_empty(), "{name}: {:?}", g.build(&ctx(&tx)).warn);
            }
        }
        caddy_example(&mut g.o, "tools");
        assert!(g.build(&ctx(&tx)).warn.is_empty(), "{:?}", g.build(&ctx(&tx)).warn);
        // the start values fit into the default box; too many compartments or too narrow: no box, and it says so
        for (set, ok) in [(r#"{"type":"caddy"}"#, true), (r#"{"type":"caddy","caddyCols":8}"#, false), (r#"{"type":"caddy","w":70}"#, false), (r#"{"type":"caddy","caddyGrip":"rod","d":30}"#, false), (r#"{"type":"caddy","caddyGrip":"x","caddyRod":900,"caddyCols":2.4}"#, true)] {
            let mut g = BoxGen::default();
            g.load(set);
            let out = g.build(&ctx(&tx));
            assert_eq!((out.parts.is_empty(), out.warn.is_empty()), (!ok, ok), "{set}: {:?}", out.warn);
        }
    }

    /// the dispenser: saved, built, engraved at the front of the store, all examples fit, and too low says how high
    #[test]
    fn feeder_is_saved_and_built() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"feeder","w":200,"d":140,"h":190,"feedCols":3,"feedTray":40,"feedLip":30,"feedGap":26,"feedAngle":38,"feedLid":false,"hang":8,"lidText":"SCHRAUBEN","lidH":10,"pattern":"circles","patternOn":"all"}"#);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!(again.o.feeder, FeederOpts { cols: 3.0, tray: 40.0, lip: 30.0, gap: 26.0, angle: 38.0, lid: false });
        assert_eq!(g.o.norm().calc().feeder, Some(again.o.feeder.clone()));
        assert_eq!(Opts { kind: "tray".into(), ..g.o.clone() }.norm().calc().feeder, None);
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        assert_eq!(out.parts.len(), 5 + 1 + 1 + 2);
        assert!(out.parts.iter().any(|p| p.lines.iter().any(|l| l.mode == "engrave")), "engraving at the front");
        // a pattern next to the keyholes gives no false warning, also for the older kinds
        for kind in ["closed", "open", "bin"] {
            let mut g = BoxGen::default();
            g.load(&format!(r#"{{"type":"{kind}","w":200,"d":140,"h":190,"hang":8,"pattern":"circles","patternOn":"all"}}"#));
            assert!(g.build(&ctx(&tx)).warn.is_empty(), "{kind}");
        }
        for name in FEED_EXAMPLES {
            for t in [3.0, 4.0, 6.0] {
                for grip in LID_GRIPS {
                    g.o = Opts { t, kind: "feeder".into(), lid_grip: grip.into(), ..defaults() };
                    feed_example(&mut g.o, name);
                    let out = g.build(&ctx(&tx));
                    assert!(out.warn.is_empty() && !out.parts.is_empty(), "{name} {t} {grip}: {:?}", out.warn);
                }
            }
        }
        // batteries: 50.5 mm long, 14.5 mm thick
        let pl = feeder_plan(&g.o.norm().calc());
        assert!(pl.cw > 51.5 && pl.cw < 55.0 && g.o.feeder.gap > 1.4 * 14.5, "{}", pl.cw);
        for (set, ok) in [(r#"{"type":"feeder"}"#, true), (r#"{"type":"feeder","feedCols":9}"#, true), (r#"{"type":"feeder","feedTray":60}"#, false), (r#"{"type":"feeder","w":30,"feedCols":6}"#, false)] {
            let mut g = BoxGen::default();
            g.load(set);
            let out = g.build(&ctx(&tx));
            assert_eq!((out.parts.is_empty(), out.warn.is_empty()), (!ok, ok), "{set}: {:?}", out.warn);
        }
        for inner in [false, true] {
            let mut g = BoxGen::default();
            g.load(&format!(r#"{{"type":"feeder","d":150,"h":60,"inner":{inner}}}"#));
            let out = g.build(&ctx(&tx));
            let h: f64 = out.warn[0].split("mindestens ").nth(1).unwrap().split(' ').next().unwrap().replace(',', ".").parse().unwrap();
            assert!(h > 60.0 && out.parts.is_empty());
            g.o.h = h;
            assert!(!g.build(&ctx(&tx)).parts.is_empty(), "{inner} {h}");
        }
    }

    /// the organizer in steps: saved, built, engraved at the front, both examples fit, and too small says so
    #[test]
    fn steps_are_saved_and_built() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"steps","w":240,"d":150,"h":120,"stepRows":4,"stepLow":30,"stepCols1":1,"stepCols2":2,"stepCols3":5,"stepCols4":7,"stepCols5":3,"lidText":"STIFTE","lidH":10,"pattern":"circles","patternOn":"ends"}"#);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!(again.o.steps, StepOpts { rows: 4.0, low: 30.0, cols: [1.0, 2.0, 5.0, 7.0, 3.0] });
        assert_eq!(g.o.norm().calc().steps, Some(again.o.steps.clone()));
        assert_eq!(Opts { kind: "tray".into(), ..g.o.clone() }.norm().calc().steps, None);
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        assert_eq!(out.parts.len(), 5 + 3 + 11);
        assert!(out.parts.iter().any(|p| p.lines.iter().any(|l| l.mode == "engrave")), "engraving at the front");
        // the engraving keeps clear of the slots of the front dividers
        g.load(r#"{"type":"steps","w":200,"d":130,"h":110,"stepRows":3,"stepLow":35,"stepCols1":2,"lidText":"STIFTE","lidH":15,"pattern":"none"}"#);
        let out = g.build(&ctx(&tx));
        let front = out.parts.iter().find(|p| p.lines.iter().any(|l| l.mode == "engrave")).unwrap();
        let pn = box_panels(&g.o.norm().calc()).into_iter().find(|p| p.name == "front").unwrap();
        let up = front.lines[0].pts[0][1] - pn.pts[0].y;
        let slot = up + pn.holes.unwrap()[0].iter().map(|q| q.y).fold(f64::MIN, f64::max);
        let low = front.lines.iter().filter(|l| l.mode == "engrave").flat_map(|l| l.pts.iter().map(|q| q[1])).fold(f64::MAX, f64::min);
        assert!(low - slot > 1.5, "text from {low}, slot up to {slot}");
        for name in STEP_EXAMPLES {
            for t in [3.0, 6.0] {
                g.o = Opts { t, kind: "steps".into(), ..defaults() };
                step_example(&mut g.o, name);
                let out = g.build(&ctx(&tx));
                assert!(out.warn.is_empty() && !out.parts.is_empty(), "{name} {t}: {:?}", out.warn);
            }
        }
        for (set, ok) in [(r#"{"type":"steps"}"#, true), (r#"{"type":"steps","stepCols1":12}"#, false), (r#"{"type":"steps","d":30}"#, false), (r#"{"type":"steps","stepRows":99,"stepLow":-4}"#, true)] {
            let mut g = BoxGen::default();
            g.load(set);
            let out = g.build(&ctx(&tx));
            assert_eq!((out.parts.is_empty(), out.warn.is_empty()), (!ok, ok), "{set}: {:?}", out.warn);
        }
    }

    /// the boards and fans of the enclosure have the sizes of the ready hole patterns (parts/mounts.txt)
    #[test]
    fn case_boards_match_the_hole_patterns() {
        let src = include_str!("../../../core/src/parts/mounts.txt");
        let mids = |dev: f64, dia: f64| -> Vec<[f64; 2]> {
            let o = crate::parttpl::run(src, &[("dev".to_string(), dev)].into_iter().collect(), &|_, _| vec![]);
            let bb = |s: &Vec<[f64; 2]>| s.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
            o.shapes.iter().map(|s| bb(&s.pts)).filter(|b| (b[2] - b[0] - dia).abs() < 0.05).map(|b| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]).collect()
        };
        for (id, dev) in [("pi", 5.0), ("zero", 6.0), ("uno", 7.0), ("nano", 8.0)] {
            let b = crate::boxgen::CASE_BOARDS.iter().find(|b| b.id == id).unwrap();
            let m = mids(dev, b.d);
            assert_eq!(m.len(), 4, "{id}");
            for q in b.at {
                assert!(m.iter().any(|a| (a[0] + b.w / 2.0 - q[0]).hypot(a[1] + b.h / 2.0 - q[1]) < 1e-6), "{id}: {q:?} not in {m:?}");
            }
        }
        for (f, dev) in CASE_FANS.iter().zip(9..) {
            let m = mids(dev as f64, 4.5);
            assert!(m.len() == 4 && m.iter().all(|a| (a[0].abs() - f[1] / 2.0).abs() < 1e-6), "{f:?}");
            assert_eq!(mids(dev as f64, f[2]).len(), 1, "{f:?}");
        }
    }

    /// the lid text goes onto the lid of every box type in LID_KINDS, inside the free area, and that lid's laser side
    /// faces outwards (else the engraving would end up inside)
    #[test]
    fn lid_text_goes_onto_the_outside_of_the_lid() {
        let tx = Texts::new("en");
        for (k, name) in LID_KINDS {
            let mut g = BoxGen::default();
            g.load(&format!(r#"{{"type":"{k}","w":120,"d":90,"h":60,"lidText":"Anna"}}"#));
            let b = g.o.norm();
            let out = g.build(&ctx(&tx));
            assert!(out.warn.is_empty(), "{k}: {:?}", out.warn);
            let ps = box_panels(&b.calc());
            let l = drawer_labels(&ps, &b).unwrap();
            assert_eq!(l.marks.len(), 1, "{k}");
            let pn = &ps[l.marks[0].idx];
            assert_eq!(pn.name, name, "{k}");
            // inside the panel, away from the edges and clear of every hole
            for q in l.marks[0].lines.iter().flatten() {
                assert!(q[0] > 2.0 * b.t && q[0] < pn.w - 2.0 * b.t && q[1] > 2.0 * b.t && q[1] < pn.h - 2.0 * b.t, "{k}: {q:?}");
                for h in pn.holes.iter().flatten() {
                    let (a, c) = h.iter().fold((f64::MAX, f64::MIN), |(a, c), p| (a.min(p.x), c.max(p.x)));
                    let (d, e) = h.iter().fold((f64::MAX, f64::MIN), |(a, c), p| (a.min(p.y), c.max(p.y)));
                    assert!(q[0] < a || q[0] > c || q[1] < d || q[1] > e, "{k}: text in a hole");
                }
            }
            // laser side (u × v) points away from the middle of the box
            let at = pn.at.unwrap();
            let cr = [at.u[1] * at.v[2] - at.u[2] * at.v[1], at.u[2] * at.v[0] - at.u[0] * at.v[2], at.u[0] * at.v[1] - at.u[1] * at.v[0]];
            let mid = |p: &Panel| { let a = p.at.unwrap(); [0, 1, 2].map(|i| a.o[i] + a.u[i] * p.w / 2.0 + a.v[i] * p.h / 2.0) };
            let all: Vec<[f64; 3]> = ps.iter().filter(|p| p.at.is_some()).map(mid).collect();
            let c = [0, 1, 2].map(|i| all.iter().map(|m| m[i]).sum::<f64>() / all.len() as f64);
            let m = mid(pn);
            assert!((0..3).map(|i| cr[i] * (m[i] - c[i])).sum::<f64>() > 0.0, "{k}: lid engraving would be inside");
            // the 3D view shows it on that panel
            let (v, _) = g.panels3d(&ctx(&tx)).unwrap();
            assert!(v[l.marks[0].idx].get("marks").is_some(), "{k}");
        }
        // a box type without a lid and without a front spot (shelf): nothing
        let mut g = BoxGen::default();
        g.load(r#"{"type":"shelf","lidText":"Anna"}"#);
        assert!(drawer_labels(&box_panels(&g.o.norm().calc()), &g.o.norm()).unwrap().marks.is_empty());
        // far too long for the lid: a warning
        g.load(r#"{"type":"closed","w":40,"d":40,"h":30,"lidText":"A very long name for such a small box"}"#);
        assert!(g.build(&ctx(&tx)).warn.iter().any(|w| w == &tx.t("box.lidSmall")));
    }

    /// the engraving can go onto the front: for every box type in FRONT_KINDS it lands on that plate, inside it, clear of
    /// holes and on the outside; with both spots the choice decides, with one spot that one is taken
    #[test]
    fn engraving_goes_onto_the_outside_of_the_front() {
        let tx = Texts::new("en");
        for (k, name) in FRONT_KINDS {
            let mut g = BoxGen::default();
            g.load(&format!(r#"{{"type":"{k}","w":160,"d":90,"h":80,"lidText":"Herbs","lidAt":"front","lidH":10}}"#));
            let b = g.o.norm();
            assert!(g.build(&ctx(&tx)).warn.is_empty(), "{k}");
            let ps = box_panels(&b.calc());
            let l = drawer_labels(&ps, &b).unwrap();
            assert_eq!(l.marks.len(), 1, "{k}");
            let pn = &ps[l.marks[0].idx];
            assert_eq!(pn.name, name, "{k}");
            for q in l.marks[0].lines.iter().flatten() {
                assert!(q[0] > 2.0 * b.t && q[0] < pn.w - 2.0 * b.t && q[1] > 2.0 * b.t && q[1] < pn.h - 2.0 * b.t, "{k}: {q:?}");
                for h in pn.holes.iter().flatten() {
                    let (a, c) = h.iter().fold((f64::MAX, f64::MIN), |(a, c), p| (a.min(p.x), c.max(p.x)));
                    let (d, e) = h.iter().fold((f64::MAX, f64::MIN), |(a, c), p| (a.min(p.y), c.max(p.y)));
                    assert!(q[0] < a || q[0] > c || q[1] < d || q[1] > e, "{k}: text in a hole");
                }
            }
            let at = pn.at.unwrap();
            let cr = [at.u[1] * at.v[2] - at.u[2] * at.v[1], at.u[2] * at.v[0] - at.u[0] * at.v[2], at.u[0] * at.v[1] - at.u[1] * at.v[0]];
            let mid = |p: &Panel| { let a = p.at.unwrap(); [0, 1, 2].map(|i| a.o[i] + a.u[i] * p.w / 2.0 + a.v[i] * p.h / 2.0) };
            let all: Vec<[f64; 3]> = ps.iter().filter(|p| p.at.is_some()).map(mid).collect();
            let c = [0, 1, 2].map(|i| all.iter().map(|m| m[i]).sum::<f64>() / all.len() as f64);
            let m = mid(pn);
            assert!((0..3).map(|i| cr[i] * (m[i] - c[i])).sum::<f64>() > 0.0, "{k}: front engraving would be inside");
        }
        // closed box: both spots, the choice decides; open box has no lid, so "lid" falls back to the front
        let mut g = BoxGen::default();
        g.load(r#"{"type":"closed","lidText":"A","lidAt":"lid"}"#);
        assert_eq!(engrave_target(&g.o.norm()), Some(("lid", "top")));
        g.load(r#"{"type":"closed","lidText":"A","lidAt":"front"}"#);
        assert_eq!(engrave_target(&g.o.norm()), Some(("front", "front")));
        g.load(r#"{"type":"open","lidText":"A","lidAt":"lid"}"#);
        assert_eq!(engrave_target(&g.o.norm()), Some(("front", "front")));
        g.load(r#"{"type":"shelf","lidText":"A"}"#);
        assert_eq!(engrave_target(&g.o.norm()), None);
        // saved and loaded
        g.load(r#"{"type":"closed","lidText":"A","lidAt":"front"}"#);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!(again.o.lid_at, "front");
    }

    /// an engraving on a patterned plate gets a free band: the text fits, no hole cuts through it
    #[test]
    fn engraving_keeps_its_room_in_the_pattern() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        for (kind, at, on) in [("closed", "lid", "lid"), ("closed", "front", "all"), ("planter", "front", "all"), ("hingetop", "lid", "lid")] {
            g.load(&format!(r#"{{"type":"{kind}","w":200,"d":130,"h":90,"pattern":"love","patternOn":"{on}","patternSize":10,"lidText":"Anna","lidH":15,"lidAt":"{at}"}}"#));
            let out = g.build(&ctx(&tx));
            assert!(out.warn.is_empty(), "{kind}/{at}: {:?}", out.warn);
            let ps = box_panels(&g.o.norm().calc());
            let i = lid_panel(&ps, &g.o).unwrap();
            let pn = &ps[i];
            let n = pn.holes.as_ref().map_or(0, Vec::len);
            assert!(n > 10, "{kind}/{at}: pattern gone ({n})");
            let labels = drawer_labels(&ps, &g.o).unwrap();
            let m = labels.marks.iter().find(|m| m.idx == i).unwrap_or_else(|| panic!("{kind}/{at}: no text"));
            let (y0, y1) = m.lines.iter().flatten().chain(m.area.iter().flatten().flatten()).fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[1]), b.max(q[1])));
            for h in pn.holes.iter().flatten() {
                let (a, b) = h.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.y), b.max(q.y)));
                assert!(b < y0 || a > y1, "{kind}/{at}: a hole cuts through the text");
            }
        }
    }

    /// an own picture becomes the pattern, is saved with the box, and a file without a closed shape changes nothing
    #[test]
    fn own_picture_pattern_is_used_and_saved() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"closed","w":200,"d":120,"h":90,"patternOn":"lid","patternSize":10}"#);
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100"><path d="M10 10 L90 10 L50 90 Z"/></svg>"#;
        assert_eq!(set_own(&mut g.o, &crate::gens::name_gen::svg_rings(svg)), "");
        assert!(g.build(&ctx(&tx)).warn.is_empty());
        assert_eq!(g.o.pat, "own");
        let holes = |g: &BoxGen| box_panels(&g.o.norm().calc()).iter().map(|p| p.holes.as_ref().map_or(0, Vec::len)).sum::<usize>();
        assert!(holes(&g) > 20, "{}", holes(&g));
        // saved and loaded again: same holes
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!(again.o.pat, "own");
        assert_eq!(holes(&again), holes(&g));
        // two separate pieces: only the biggest, with a hint
        let two = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><rect x="0" y="0" width="40" height="40"/><rect x="60" y="60" width="10" height="10"/></svg>"#;
        assert_eq!(set_own(&mut g.o, &crate::gens::name_gen::svg_rings(two)), "box.patOwnPieces");
        // a file with only an open line: old shape stays, hint says why
        let before = g.o.pat_own.clone();
        let open = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><path d="M0 0 L50 50" fill="none"/></svg>"#;
        assert_eq!(set_own(&mut g.o, &crate::gens::name_gen::svg_rings(open)), "box.patOwnNone");
        assert_eq!(g.o.pat_own, before);
        // "own" without a picture: no pattern, no crash
        let mut empty = BoxGen::default();
        empty.load(r#"{"type":"closed","pattern":"own"}"#);
        assert!(empty.o.norm().calc().pattern.is_none());
        // broken points in a file are not taken
        empty.load(r#"{"pattern":"own","patternOwn":[[0,0],[9,9],[0.1,0.2]]}"#);
        assert!(empty.o.pat_own.is_empty());
    }

    /// stacking an open box: passed on and saved, not with feet, not for a box with a lid
    #[test]
    fn open_box_stacks_without_feet() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"open","w":200,"d":120,"h":80,"stack":true,"insCols":3}"#);
        assert_eq!(g.o.norm().calc().stack, Some(true));
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        assert_eq!(box_panels(&g.o.norm().calc()).iter().filter(|p| p.name == "stackRim").count(), 2);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert!(again.o.stack);
        g.load(r#"{"type":"open","stack":true,"base":"feet"}"#);
        assert!(g.o.norm().calc().stack.is_none());
        g.load(r#"{"type":"closed","stack":true}"#);
        assert!(g.o.norm().calc().stack.is_none());
    }

    /// hanging an ordinary box: passed on, saved, warns when the box is too low; the label holder then moves to the front
    #[test]
    fn ordinary_box_hangs_and_warns_when_too_low() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"open","w":200,"d":120,"h":80,"hang":8}"#);
        assert_eq!(g.o.norm().calc().hang, Some(8.0));
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!(again.o.hang, 8.0);
        g.load(r#"{"type":"open","w":200,"d":120,"h":18,"hang":8}"#);
        assert!(g.build(&ctx(&tx)).warn.iter().any(|w| w == &tx.t("box.hangSkipBox")));
        g.load(r#"{"type":"drawer","hang":8}"#);
        assert!(g.o.norm().calc().hang.is_none());
    }

    /// card holder: saved, on the front, on the back when the engraving takes the front, warning when the box is too low
    #[test]
    fn card_holder_moves_away_from_a_front_engraving() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"open","w":200,"d":120,"h":80,"card":true}"#);
        assert_eq!(g.o.norm().calc().card_on.as_deref(), Some("front"));
        assert!(g.build(&ctx(&tx)).warn.is_empty());
        g.load(r#"{"type":"open","w":200,"d":120,"h":80,"card":true,"lidText":"Schrauben","lidAt":"front"}"#);
        assert_eq!(g.o.norm().calc().card_on.as_deref(), Some("back"));
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert!(again.o.card);
        g.load(r#"{"type":"open","w":200,"d":120,"h":24,"card":true}"#);
        assert!(g.build(&ctx(&tx)).warn.iter().any(|w| w == &tx.t("box.cardSkip")));
        g.load(r#"{"type":"drawer","card":true}"#);
        assert!(g.o.norm().calc().card_on.is_none());
    }

    /// the lid grip is saved, builds cleanly next to a lid engraving (the text moves out of the way) and only
    /// reaches boxes with a lift-off lid
    #[test]
    fn lid_grip_is_saved_and_leaves_room_for_the_engraving() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        for grip in ["hole", "bar"] {
            g.load(&format!(r#"{{"type":"lidbox","w":200,"d":140,"h":70,"lidGrip":"{grip}","lidText":"Tee","lidH":12}}"#));
            let out = g.build(&ctx(&tx));
            assert!(out.warn.is_empty(), "{grip}: {:?}", out.warn);
            let ps = box_panels(&g.o.norm().calc());
            let i = lid_panel(&ps, &g.o).unwrap();
            let labels = drawer_labels(&ps, &g.o).unwrap();
            let m = labels.marks.iter().find(|m| m.idx == i).unwrap();
            let (y0, y1) = m.lines.iter().flatten().chain(m.area.iter().flatten().flatten()).fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[1]), b.max(q[1])));
            for h in ps[i].holes.iter().flatten() {
                let (a, b) = h.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.y), b.max(q.y)));
                assert!(b < y0 || a > y1, "{grip}: the grip sits in the text");
            }
        }
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!(again.o.lid_grip, "bar");
        g.load(r#"{"type":"closed","lidGrip":"bar"}"#);
        assert!(g.o.norm().calc().lid_grip.is_none());
    }

    /// feet under an ordinary box: offered, saved, built without warnings and shown below the box in 3D
    #[test]
    fn ordinary_box_with_feet_builds_cleanly() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        for kind in BASE_KINDS {
            g.load(&format!(r#"{{"type":"{kind}","w":180,"d":120,"h":80,"base":"feet","baseh":18}}"#));
            assert_eq!(g.o.norm().calc().base.as_deref(), Some("feet"), "{kind}");
            let out = g.build(&ctx(&tx));
            assert!(out.warn.is_empty(), "{kind}: {:?}", out.warn);
            assert!(box_panels(&g.o.norm().calc()).iter().any(|p| p.name == "kitFoot"), "{kind}");
        }
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!((again.o.base.as_str(), again.o.baseh), ("feet", 18.0));
        // a type without it: not passed on
        g.load(r#"{"type":"drawer","base":"feet"}"#);
        assert!(g.o.norm().calc().base.is_none());
    }

    /// the insert is saved, builds without warnings, only reaches box types with room for it, and warns when the
    /// box is too small for it
    #[test]
    fn insert_is_saved_and_warns_when_it_does_not_fit() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"closed","w":200,"d":120,"h":80,"insCols":4,"insRows":2,"insH":40}"#);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!((again.o.ins_cols, again.o.ins_rows, again.o.ins_h), (4.0, 2.0, 40.0));
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        let ps = box_panels(&g.o.norm().calc());
        assert_eq!(ps.iter().filter(|p| p.name.starts_with("ins")).count(), 4);
        // the 3D view shows them
        assert!(g.panels3d(&ctx(&tx)).is_some());
        // a type with fixed walls inside: nothing, no warning
        g.load(r#"{"type":"jewel","insCols":3}"#);
        assert!(g.o.norm().calc().ins_cols.is_none());
        assert!(g.build(&ctx(&tx)).warn.is_empty());
        // much too flat for an insert: warning
        g.load(r#"{"type":"closed","w":200,"d":120,"h":12,"insCols":3}"#);
        assert!(g.build(&ctx(&tx)).warn.iter().any(|w| w == &tx.t("box.insSkip")));
    }

    /// the pattern is saved, only reaches box types that can take it, falls back from "lid" to the walls on a box
    /// without a lid, and warns when nothing fits
    #[test]
    fn pattern_is_saved_and_warns_when_nothing_fits() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"closed","w":200,"d":120,"h":90,"pattern":"winter","patternOn":"all","patternSize":10,"patternWeb":2.5,"patternMid":false}"#);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert_eq!((again.o.pat.as_str(), again.o.pat_on.as_str(), again.o.pat_size, again.o.pat_web, again.o.pat_mid), ("winter", "all", 10.0, 2.5, false));
        assert!(g.build(&ctx(&tx)).warn.is_empty());
        // unknown theme in a file: ignored
        again.load(r#"{"pattern":"nonsense"}"#);
        assert_eq!(again.o.pat, "winter");
        // open box has no lid: "lid" means the short walls
        g.load(r#"{"type":"open","pattern":"love","patternOn":"lid"}"#);
        assert_eq!(g.o.norm().calc().pattern_on.as_deref(), Some("ends"));
        // every type takes one; only the drawer with a plain front has no plate for it
        for kind in TYPES {
            g.load(&json!({ "type": kind, "pattern": "love" }).to_string());
            assert!(g.o.norm().calc().pattern.is_some(), "{kind}");
        }
        g.load(r#"{"type":"drawer","pattern":"love","drFront":"single"}"#);
        assert!(g.o.norm().calc().pattern.is_none());
        g.load(r#"{"type":"drawer","drFront":"double"}"#);
        assert!(g.o.norm().calc().pattern.is_some());
        // cup: straight pieces of the wall take the pattern, a fully round one has none and says so
        for (set, skip) in [(r#"{"type":"flexcup","w":140,"d":110,"h":90,"radius":20,"pattern":"love","patternOn":"all","patternSize":10,"patternWeb":3}"#, false), (r#"{"type":"flexcup","w":110,"d":110,"radius":80}"#, true), (r#"{"type":"money","w":180,"h":90,"radius":20}"#, false), (r#"{"type":"slidebook","w":140,"d":180,"h":50}"#, false)] {
            g.load(set);
            let warn = g.build(&ctx(&tx)).warn;
            assert_eq!((warn.contains(&tx.t("box.patCup")), warn.contains(&tx.t("box.patSkip"))), (skip, false), "{set}");
        }
        // one big motif in place of the oval of the money holder is still a pattern
        g.load(r#"{"type":"money","w":180,"h":90,"patternSize":25,"patternWeb":12,"patternMid":true}"#);
        assert!(!g.build(&ctx(&tx)).warn.contains(&tx.t("box.patSkip")));
        // shapes far too big for a small box: warning
        g.load(r#"{"type":"closed","w":60,"d":50,"h":40,"pattern":"love","patternOn":"lid","patternSize":40}"#);
        assert!(g.build(&ctx(&tx)).warn.iter().any(|w| w == &tx.t("box.patSkip")));
    }

    /// the fit test replaces the box: three corners (six plates), each upright plate carries its kerf as engraving,
    /// and the setting is not saved (the next opening shows the box again)
    #[test]
    fn fit_test_replaces_the_box_and_is_not_saved() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"closed","kerf":0.15}"#);
        let before = g.cache_key();
        g.o.fit = true;
        assert_ne!(g.cache_key(), before, "ticking it must rebuild the preview");
        let out = g.build(&ctx(&tx));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        assert_eq!(out.parts.len(), 6);
        assert!(out.info[0].contains("0.10") && out.info[0].contains("0.15") && out.info[0].contains("0.20"), "{}", out.info[0]);
        let engraved = out.parts.iter().filter(|p| p.lines.iter().any(|l| l.mode == "engrave" || l.mode == "engraveArea")).count();
        assert_eq!(engraved, 3);
        let (v, _) = g.panels3d(&ctx(&tx)).unwrap();
        assert_eq!(v.as_array().unwrap().len(), 6);
        assert_eq!(v.as_array().unwrap().iter().filter(|p| p.get("marks").is_some()).count(), 3);
        let mut again = BoxGen::default();
        again.load(&g.save());
        assert!(!again.o.fit);
    }

    /// plates that do not fit the bed even when turned are counted and the biggest is named; turning counts as fitting
    #[test]
    fn plates_bigger_than_the_bed_warn() {
        let tx = Texts::new("de");
        let mut g = BoxGen::default();
        g.load(r#"{"type":"shelf","w":300,"d":150,"h":600}"#);
        let c = |bed| Ctx { tx: &tx, bed, mode: "laser", tool_d: None };
        // 600 mm sides on a 400 × 400 bed: both sides and the back are too long
        let out = g.build(&c([400.0, 400.0]));
        let w = out.warn.iter().find(|w| w.contains("600")).unwrap_or_else(|| panic!("{:?}", out.warn));
        assert!(w.contains("400 × 400"), "{w}");
        let ps = box_panels(&g.o.norm().calc());
        let (n, big) = off_bed(&ps, [400.0, 400.0]).unwrap();
        assert_eq!(n, ps.iter().filter(|p| p.w.max(p.h) > 400.0).count());
        assert!(big[0] >= 600.0);
        // a 320 × 700 bed takes every plate when turned (the 300 × 600 back too, kerf included): no warning
        assert!(off_bed(&ps, [700.0, 320.0]).is_none());
        assert!(!g.build(&c([700.0, 320.0])).warn.iter().any(|w| w.contains("Bett")));
    }

    /// lips of open cells are labelled too, in the same top-left-first order, above their tabs
    #[test]
    fn kit_lips_get_labels() {
        let mut g = BoxGen::default();
        // 2 × 2: top row drawer, open; bottom row open, drawer
        g.load(r#"{"type":"kit","w":200,"d":120,"h":160,"rows":2,"cols":2,"cells":"dood","lip":20,"labels":"A, B, C, D"}"#);
        let b = g.o.norm();
        let ps = box_panels(&b.calc());
        let l = drawer_labels(&ps, &b).unwrap();
        assert_eq!(l.marks.len(), 4);
        let names: Vec<&str> = l.marks.iter().map(|m| ps[m.idx].name.as_str()).collect();
        assert_eq!(names, ["drPlate", "kitLip", "kitLip", "drPlate"]);
        // the second label sits on the top-right lip, the third on the bottom-left one
        let x = |m: &LabelMark| ps[m.idx].at.unwrap().o[0];
        assert!(x(&l.marks[1]) > x(&l.marks[2]));
        for m in l.marks.iter().filter(|m| ps[m.idx].name == "kitLip") {
            let pn = &ps[m.idx];
            assert!(m.lines.iter().flatten().all(|q| q[1] > 3.0 && q[1] < pn.h && q[0] > 0.0 && q[0] < pn.w), "label above the tabs, inside the lip");
        }
    }

    /// the parts list groups equal parts, keeps every panel and names each kind once per size
    #[test]
    fn parts_list_groups_equal_parts() {
        let o = BoxGen::default().o.norm();
        let ps = box_panels(&o.calc());
        let list = parts_list(&ps);
        assert_eq!(list.iter().map(|p| p.n).sum::<usize>(), ps.len());
        assert!(list.iter().all(|p| p.w >= p.h));
        // a kit with six equal drawers: every drawer part comes six times (or a multiple)
        let mut g = BoxGen::default();
        g.load(r#"{"type":"kit","rows":3,"cols":2,"cells":"dddddd"}"#);
        let ps = box_panels(&g.o.norm().calc());
        let list = parts_list(&ps);
        assert_eq!(list.iter().map(|p| p.n).sum::<usize>(), ps.len());
        // six fronts; the middle row is a little lower (a shelf on both sides), so two sizes
        let fronts: Vec<&Part> = list.iter().filter(|p| p.name == "drPlate").collect();
        assert_eq!(fronts.iter().map(|p| p.n).sum::<usize>(), 6);
        assert_eq!(fronts.len(), 2);
        // the same name with another size is its own row
        let mut two = ps.clone();
        two[0].w += 5.0;
        assert_eq!(parts_list(&two).iter().map(|p| p.n).sum::<usize>(), ps.len());
        assert!(parts_list(&two).len() >= list.len());
    }

    #[test]
    fn old_lid_flag_picks_the_type_and_texts_exist() {
        let mut g = BoxGen::default();
        g.load(r#"{"lid":false}"#);
        assert_eq!(g.o.kind, "open");
        g.load(r#"{"lid":true,"type":"nonsense"}"#);
        assert_eq!(g.o.kind, "closed");
        let mut keys: Vec<String> = TYPES.iter().flat_map(|k| [format!("box.type.{k}"), format!("box.tdesc.{k}")]).collect();
        keys.extend(["box.type", "box.w", "box.d", "box.h", "box.inner", "box.t", "box.finger", "box.nx", "box.ny", "box.overhang", "box.shelves", "box.rows", "box.cols", "box.cells", "box.cell.d", "box.cell.o", "box.cell.l", "box.cell.r", "box.rowsz", "box.colsz", "box.rowsMm", "box.colsMm", "box.top", "box.top.none", "box.top.hinge", "box.top.lift", "box.toph", "box.drx", "box.dry", "gen.3d.p.drDiv", "box.base", "box.base.none", "box.base.feet", "box.base.plinth", "box.baseh", "box.magnet", "box.magnetTip", "box.magnetSkip", "box.labels", "box.labelsTip", "box.labelsSmall", "box.labelH", "box.hang", "box.hangTip", "box.hangSkip", "box.grip", "box.grip.slot", "box.grip.notch", "box.grip.knob", "box.grip.none", "box.knob", "box.knobTip", "box.stack", "box.stackTip", "box.cable", "box.cableTip", "box.cableSkip", "box.lip", "box.lipTip", "box.lipSkip", "gen.sec.parts", "box.parts.show", "box.ex", "box.exTip", "box.ex.screws", "box.ex.spices", "box.ex.charge", "box.ex.doors", "box.ex.screws.labels", "box.ex.spices.labels", "box.lidText", "box.lidH", "box.lidSmall", "box.frontText", "box.engrave", "box.lidAt", "box.lidAt.lid", "box.lidAt.front", "box.frontSmall", "box.pat", "box.pat.none", "box.pat.love", "box.pat.clover", "box.pat.winter", "box.pat.christmas", "box.pat.spring", "box.pat.easter", "box.pat.summer", "box.pat.sea", "box.pat.autumn", "box.pat.halloween", "box.pat.birthday", "box.pat.night", "box.pat.forest", "box.pat.circles", "box.pat.honeycomb", "box.pat.diamonds", "box.patOn", "box.patOn.lid", "box.patOn.ends", "box.patOn.all", "box.patOn.walls.ends", "box.patOn.walls.all", "box.pat.own", "box.patLoad", "box.patOwnTip", "box.patOwnEmpty", "box.patOwnNone", "box.patOwnPieces", "gen.sec.insert", "box.insCols", "box.insRows", "box.insH", "box.insTip", "box.insSkip", "box.insTipKit", "box.drFront", "box.drFront.double", "box.drFront.single", "box.drFrontTip", "box.drGap", "box.drGapTip", "box.window", "box.windowRim", "box.windowTip", "box.windowSkip", "box.fileLow", "box.fileLowMm", "box.fileCut", "box.fileCut.curve", "box.fileCut.straight", "box.fileGrip", "box.fileTip", "box.fileGripSkip", "box.binLowMm", "box.binTip", "box.cardTipShort", "box.chestLid", "box.chestLidMm", "box.chestTip", "gen.3d.p.chestCap", "gen.3d.p.chestLid", "gen.3d.p.chestCheek", "gen.3d.p.chestPeg", "gen.3d.p.windowPane", "box.patOn.cab.lid", "box.patOn.cab.ends", "box.patOn.cab.all", "gen.3d.p.insX", "gen.3d.p.insY", "box.lidGrip", "box.lidGrip.none", "box.lidGrip.hole", "box.lidGrip.bar", "gen.3d.p.lidHandle", "box.card", "box.cardTip", "box.hangTipBox", "box.hangSkipBox", "box.stackBox", "box.stackBoxTip", "gen.3d.p.stackRim", "box.cardSkip", "gen.3d.p.cardSpacer", "gen.3d.p.cardFrame", "box.patSize", "box.patWeb", "box.patMid", "box.patTip", "box.patCup", "box.patMoney", "box.patBook", "box.patSkip", "box.fit", "box.fitTip", "box.fitPart", "box.fitInfo", "box.bed", "box.parts.sum", "box.parts.sheets", "gen.3d.p.kitLip", "gen.3d.p.kitPeg", "text.font", "text.bold", "ch.inner", "orn.inner.engrave", "orn.inner.score", "text.fontMissing", "text.fontLoadError", "nat.fontsMissing", "gen.3d.p.kitFoot", "gen.3d.p.kitPlinth", "gen.3d.p.kitStop", "box.cellsTip", "box.radius", "box.sides",
            "box.tool", "box.kerf", "box.info", "box.hint", "box.tooSmall", "box.done", "box.dice.minH", "box.dice.angle", "fbx.err.toolThick"].map(String::from));
        for (p, l) in [("box.caseScrew", &CASE_SCREWS[..]), ("box.caseBoard", &CASE_BOARD_IDS[..]), ("box.caseOn", &CASE_FAN_ON[..]), ("box.caseOn", &CASE_PLUG_ON[..])] {
            keys.extend(l.iter().map(|k| format!("{p}.{k}")));
        }
        for (p, l) in [("box.caddyGrip", &CADDY_GRIPS[..]), ("box.caddyEx", &CADDY_EXAMPLES[..])] {
            keys.extend(l.iter().map(|k| format!("{p}.{k}")));
        }
        keys.extend(["gen.sec.cells", "box.cellFront", "box.cellTip", "box.cellTipOne", "box.cellReset", "box.cellOwn", "box.cellX", "box.cellY", "box.cellRest", "box.cellSkip", "box.cellAlone", "box.cellSlides"].map(String::from));
        keys.extend(LIFTS.iter().map(|k| format!("box.lift.{k}")));
        for (p, l) in [("box.top", &KIT_TOPS[..]), ("box.base", &KIT_BASES[..]), ("box.baseCut", &CUTS[..]), ("box.flatLid", &FLAT_LIDS[..]), ("box.flatEx", &boxplan::FLAT_EXAMPLES[..]), ("box.fill", &crate::boxflat::FILLS[..]), ("box.cell", &boxplan::KIT_CELLS[..])] {
            keys.extend(l.iter().map(|k| format!("{p}.{k}")));
        }
        keys.extend(["gen.sec.under", "box.flatLid", "box.flatDuoTip", "box.flatH", "box.flatFixed", "box.flatFixedTip", "box.flatLoose", "box.fill", "box.fillAt", "box.fillCols", "box.fillRows", "box.fillInfo", "box.fillLidTip", "box.fillSkip", "box.under", "box.underTip", "box.underH", "box.cell", "box.cellAt", "box.cellFloor", "box.cellOdd", "box.drOwn", "box.baseCut", "box.baseWallsTip", "box.doorSkip", "box.drawerSkip", "gen.3d.p.duoRail", "gen.3d.p.itBottom", "gen.3d.p.itEnd", "gen.3d.p.itSide", "gen.3d.p.itDiv", "gen.3d.p.itLid", "gen.3d.p.itRail"].map(String::from));
        keys.extend(["gen.sec.inlay", "box.rack", "box.insWhat", "box.insWhat.cells", "box.insWhat.holes", "box.rackD", "box.rackWeb", "box.rackH", "box.rackInfo", "box.rackLong", "box.rackTip", "box.rackSkip", "gen.3d.p.rackPlate", "gen.3d.p.rackSide"].map(String::from));
        keys.extend(["box.lock", "box.lockTip", "box.lockTipPin", "box.lockTipDuo", "box.lockTipDuoPin", "box.lockSkip", "gen.3d.p.lockBase", "gen.3d.p.lockLid", "gen.3d.p.lockPin"].map(String::from));
        keys.extend(SIDE_GRIPS.iter().map(|k| format!("box.sideGrip.{k}")));
        keys.extend(["box.duoWall", "box.duoWallTip", "box.hangSkipDiv", "box.sideGrip", "box.sideGripTipIns", "box.sideGripTipDiv", "box.sideGripTipBar", "box.sideGripSkip", "box.sideGripTray", "gen.3d.p.sideHandle"].map(String::from));
        keys.extend(["gen.sec.lift", "box.lift", "box.liftH", "box.liftGrip", "box.liftInfo", "box.liftTip", "box.liftTipKit", "box.liftTipHinge", "box.liftTipDuo", "box.liftWhat", "box.liftSkip", "box.liftGripSkip", "gen.3d.p.ltBottom", "gen.3d.p.ltEnd", "gen.3d.p.ltSide", "gen.3d.p.ltDiv", "gen.3d.p.liftRail"].map(String::from));
        keys.extend(FEED_EXAMPLES.iter().map(|k| format!("box.feedEx.{k}")));
        keys.extend(["gen.sec.feeder", "gen.3d.p.feedRamp", "gen.3d.p.feedFront", "gen.3d.p.feedDiv", "box.feedExTip", "box.feedCols", "box.feedTray", "box.feedLip", "box.feedGap", "box.feedAngle", "box.feedLid", "box.feedInfo", "box.feedTip", "box.feedMinH"].map(String::from));
        keys.extend(STEP_EXAMPLES.iter().map(|k| format!("box.stepEx.{k}")));
        keys.extend(["gen.sec.steps", "gen.3d.p.stepWall", "gen.3d.p.stepDiv", "box.stepExTip", "box.stepRows", "box.stepLow", "box.stepCols1", "box.stepCols", "box.stepInfo", "box.stepTip"].map(String::from));
        keys.extend(["gen.sec.caddy", "gen.3d.p.caddyBoard", "gen.3d.p.gripPad", "gen.3d.p.caddyRod", "box.caddyExTip", "box.caddyGrip", "box.caddyUp", "box.caddyRod", "box.caddyPads", "box.caddyCols", "box.caddyRows", "box.caddyCell", "box.caddyRodTip", "box.caddyBottles", "box.caddyTip"].map(String::from));
        keys.extend(["gen.sec.case", "gen.sec.openings", "gen.3d.p.caseLid", "box.caseScrew", "box.caseScrewTip", "box.caseWoodTip", "box.caseMillTip", "box.caseBoard", "box.caseOwnX", "box.caseOwnY", "box.caseOwnD", "box.caseTurn", "box.caseDx", "box.caseDy", "box.caseGap", "box.caseGapOwn", "box.caseUsb", "box.caseBoardTip", "box.caseBoardSkip", "box.caseFan", "box.caseFan.none", "box.caseFanOn", "box.caseGrill", "box.caseFanTip", "box.caseFanSkip", "box.caseCables", "box.caseCableD", "box.caseCableOn", "box.caseCableSkip", "box.casePlugOn", "box.casePlugW", "box.casePlugH", "box.casePlugX", "box.casePlugZ", "box.casePlugTip", "box.casePlugSkip", "box.caseVents", "box.caseVentsSkip", "box.caseVoltage"].map(String::from));
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
