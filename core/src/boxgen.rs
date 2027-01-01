//! BOX-GENERATOR – Zwilling von `src/box.ts` (boxPanels, outerSize, profile, outline, merge, tabsOn, flexCuts,
//! finishPanels mit Dogbones und Schnittspalt, diceMinHeight, diceAngle, cabinetDrawer, hingeAxis, hingeHoleD).
//!
//! Kiste mit Fingerzinken in 35 Arten (geschlossen, offen, Sortierkasten, Schublade, Schiebedeckel, Regal, rund mit
//! Biegescharnier, Laterne, Spardose, Vogelhaus, Vieleck, Würfelturm, Schubladenschrank, Klappdeckel, Geldgeschenk,
//! Buch …). Folgt dem TypeScript Zeile für Zeile; Schnittspalt über polyoffset.rs (Zwilling von polyOffset.ts).
//! Nur Vergleich: welche Platten eingefügt werden, bestimmt weiter das Fenster (boxGen.ts).
//! Gemeinsame Fälle: `tests/fixtures/boxgen-cases.json.gz`.

use crate::boxflat::FlatOpts;
use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::polyoffset::offset_polygon;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BoxOptions {
    pub w: f64,
    pub d: f64,
    pub h: f64,
    pub inner: bool,
    pub t: f64,
    pub finger: f64,
    pub lid: bool,
    pub kerf: f64,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub nx: Option<f64>,
    #[serde(default)]
    pub ny: Option<f64>,
    #[serde(default)]
    pub overhang: Option<f64>,
    #[serde(default)]
    pub shelves: Option<f64>,
    #[serde(default)]
    pub radius: Option<f64>,
    #[serde(default)]
    pub sides: Option<f64>,
    #[serde(default)]
    pub tool: Option<f64>,
    /// Baukasten: Reihen, Spalten und je Fach (von oben links, zeilenweise) 'd' = Schublade, 'o' = offen,
    /// 'l' / 'r' = Tür mit Scharnier links / rechts
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cols: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cells: Option<String>,
    /// Baukasten: Anteile der Reihen (von oben) und Spalten (von links); fehlt oder passt die Anzahl nicht: gleich groß
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rowsz: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colsz: Option<Vec<f64>>,
    /// Baukasten: Aufsatz oben – "hinge" Kiste mit Klappdeckel, "lift" Kiste mit Stülpdeckel, sonst keiner; Höhe in mm
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toph: Option<f64>,
    /// Baukasten: Fächer je Schublade nebeneinander (drx) und von vorne nach hinten (dry), je 1 … 6; fehlt: keine Trennwände
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drx: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dry: Option<f64>,
    /// Baukasten: unten "feet" Kufen mit Füßen, "plinth" Sockel, sonst nichts; Höhe in mm
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseh: Option<f64>,
    /// Baukasten: Ø der runden Magnete für die Türen (0 / fehlt: keine)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub magnet: Option<f64>,
    /// Schubladen: Griff „slot“ (Griffloch, Standard), „notch“ (Mulde oben), „knob“ (Loch für einen Knauf), „none“
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grip: Option<String>,
    /// Schubladen: Ø des Lochs für die Knauf-Schraube (mm)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knob: Option<f64>,
    /// Baukasten: Ø eines Kabellochs unten in der Rückwand jedes Fachs ohne Schublade (0 / fehlt: keins)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cable: Option<f64>,
    /// Baukasten: Höhe einer Leiste vorne an offenen Fächern (0 / fehlt: keine)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lip: Option<f64>,
    /// Baukasten: stapelbar – zwei Schlitze oben und unten an derselben Stelle, dazu zwei Steckzapfen (nur ohne Aufsatz und Unterbau)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<bool>,
    /// Baukasten: zum Aufhängen zwei Schlüssellöcher in der Rückwand, Ø des Schraubenkopfs (0 / fehlt: keine)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hang: Option<f64>,
    /// Lochmuster (Thema aus boxpattern::THEMES; fehlt: keins), wo („lid“ Deckel, „ends“ + kurze Wände, „all“ + alle
    /// Wände), Größe einer Form und Steg (mm), großes Motiv in der Mitte
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_on: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_web: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_mid: Option<bool>,
    /// eigene Form für das Thema „own“ (Umriss aus boxpattern::own_tile, Ø 1)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_own: Option<Vec<[f64; 2]>>,
    /// Platte mit Gravur und die Höhe des Streifens, den das Muster dort für die Schrift freilässt
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_keep: Option<(String, f64)>,
    /// loser Einsatz mit Fächern: Fächer nebeneinander (x) und hintereinander (y), Höhe (0 / fehlt: bis unter den Deckel)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ins_cols: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ins_rows: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ins_h: Option<f64>,
    /// eigene Fachgrößen und weggelassene Wandstücke (Sortierkasten, Schmuckkästchen, loser Einsatz); fehlt: gleich große Fächer
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walls: Option<WallOpts>,
    /// Griff am abnehmbaren Deckel: „hole“ Griffloch, „bar“ Bügelgriff mit Zapfen, sonst keiner
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lid_grip: Option<String>,
    /// Etikettenhalter außen auf dieser Wand („front“ oder „back“), sonst keiner
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_on: Option<String>,
    /// Schubladen (Schrank, Baukasten): Luft rundum in mm (fehlt: 1 mm)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dr_gap: Option<f64>,
    /// Front der Schubladen: „single“ nur die Vorderwand (ohne aufgeleimte Blende), sonst doppelt
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dr_front: Option<String>,
    /// Sichtfenster im Deckel: Rand um das Fenster in mm (fehlt: keins), dazu eine Scheibe aus Acryl
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<f64>,
    /// Sichtfenster: so hoch bleibt vorne auf dem Deckel ein Streifen für eine Gravur frei (das Fenster rückt nach hinten)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_text: Option<f64>,
    /// Stehsammler und Sichtlagerkasten: Höhe der niedrigen Seite in % der Höhe (fehlt: 35 % bzw. 50 %)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_low: Option<f64>,
    /// Stehsammler und Sichtlagerkasten: Schnitt der Seitenwände, „straight“ gerade, „curve“ geschwungen (fehlt: der
    /// Stehsammler geschwungen, der Sichtlagerkasten gerade)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_cut: Option<String>,
    /// Stehsammler: Griffloch oben im hohen Rücken
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_grip: Option<bool>,
    /// Schatzkiste: Höhe des runden Deckels in % der ganzen Höhe (fehlt: 40 %)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chest_lid: Option<f64>,
    /// Elektronik-Gehäuse: Schrauben, Platine und Öffnungen (fehlt: Vorgaben)
    #[serde(default)]
    pub case: Option<CaseOpts>,
    /// Flaschen- und Werkzeugträger: Griff und Fächer (fehlt: Vorgaben)
    #[serde(default)]
    pub caddy: Option<CaddyOpts>,
    /// Stufen-Organizer: Reihen und Fächer (fehlt: Vorgaben)
    #[serde(default)]
    pub steps: Option<StepOpts>,
    /// Spender: Kammern, Schale, Rampe (fehlt: Vorgaben)
    #[serde(default)]
    pub feeder: Option<FeederOpts>,
    /// Tablett zum Herausnehmen als zweite Etage (fehlt: keins)
    #[serde(default)]
    pub lift: Option<LiftOpts>,
    /// Tragegriffe an den Seiten: „hole“ Grifflöcher, „bar“ aufgesetzte Bügel, sonst keine
    #[serde(default)]
    pub side_grip: Option<String>,
    /// so viel bleibt an den Seiten vorne und hinten frei von Griffen (nur intern: Laschen der Schatzkiste)
    #[serde(skip)]
    pub side_free: Option<f64>,
    /// nur innen: Gesamthöhe der Schatzkiste, wenn ihr Unterteil gebaut wird
    #[serde(skip)]
    pub lid_top: Option<f64>,
    /// Einsatz mit Löchern statt Fächern: Loch-Ø, Steg dazwischen und Höhe (0 = von selbst) in mm
    #[serde(default)]
    pub rack: Option<[f64; 3]>,
    /// Doppel-Klappdeckel ohne Trennwand in der Mitte: die Deckel liegen auf zwei Leisten an den Seiten. Mit Einsatz,
    /// Tablett oder Grifflöchern ist das immer so (siehe `duo_open`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duo_open: Option<bool>,
    /// Verschluss vorne (LOCK_KINDS): Ø von Schlossbügel oder Stift in mm, 0 = keiner
    #[serde(default)]
    pub lock: Option<f64>,
    /// Baukasten: weggelassene Wandstücke zwischen den Fächern, „v1.2“ = 1. Wand von links neben der 2. Reihe von oben,
    /// „h2.1“ = 2. Brett von oben in der 1. Spalte – aus den Fächern daneben wird ein großes (fehlt: alle stehen)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge: Option<String>,
    /// Baukasten: eigene Fächer einzelner Schubladen, „2.1:3x2“ = in Spalte 2, Reihe 1 von oben 3 neben- und 2 hintereinander
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dr_div: Option<String>,
    /// Form des Ausschnitts zwischen den Füßen (`boxflat::CUTS`; fehlt: „step“, eckig)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_cut: Option<String>,
    /// liegender Baukasten: Deckel, Trennwände, Inhalt der Fächer, Schubladen darunter (boxflat.rs)
    #[serde(default)]
    pub flat: Option<FlatOpts>,
}

/// Stehsammler (niedrige Seite hinten) und Sichtlagerkasten (niedrige Seite vorne): Höhe der niedrigen Seite (Außenmaß),
/// mindestens so hoch, dass ihre Zinken Platz haben
pub fn file_low(o: &BoxOptions, h: f64, t: f64) -> f64 {
    let def = if type_of(o) == "bin" { 50.0 } else { 35.0 };
    let pct = o.file_low.filter(|v| v.is_finite()).unwrap_or(def).clamp(10.0, 90.0);
    mn(mx(h * pct / 100.0, mn(4.0 * t + 2.0, h - t)), h - t)
}

/// geschwungener Schnitt der Seitenwände? Ohne Angabe: der Stehsammler ja, der Sichtlagerkasten nein
fn side_curve(o: &BoxOptions) -> bool {
    match o.file_cut.as_deref() {
        Some("straight") => false,
        Some("curve") => true,
        _ => type_of(o) != "bin",
    }
}

/// Seitenwand schräg schneiden: die Ecke `corner` des Umrisses fällt weg, von ihrem Vorgänger `a` zu ihrem Nachfolger `b`
/// geht es gerade oder geschwungen (an beiden Enden waagrecht). Stimmen die Nachbarn nicht, bleibt der Umriss
fn side_cut(pts: &[Pt2], corner: Pt2, a: Pt2, b: Pt2, curve: bool) -> Vec<Pt2> {
    let near = |q: &Pt2, r: Pt2| (q.x - r.x).abs() < 1e-6 && (q.y - r.y).abs() < 1e-6;
    let n = pts.len();
    let Some(i) = pts.iter().position(|q| near(q, corner)) else { return pts.to_vec() };
    if !near(&pts[(i + n - 1) % n], a) || !near(&pts[(i + 1) % n], b) {
        return pts.to_vec();
    }
    let mut out = pts[..i].to_vec();
    if curve {
        let k_n = 24;
        for k in 1..k_n {
            let s = k as f64 / k_n as f64;
            out.push(p(a.x + s * (b.x - a.x), a.y + (b.y - a.y) * (1.0 - cos(PI * s)) / 2.0));
        }
    }
    out.extend_from_slice(&pts[i + 1..]);
    out
}

#[cfg(test)]
/// Höhe der Schnittkante einer Seite an der Stelle y (0 = vorne, d = hinten): beim Stehsammler vom hohen Rücken (vorne)
/// zur niedrigen Seite (hinten), beim Sichtlagerkasten von der niedrigen Front zur hohen Rückwand
pub fn file_cut_height(o: &BoxOptions, y: f64) -> f64 {
    let t = mx(0.1, o.t);
    let (_, d, h) = outer_size(o);
    let lo = file_low(o, h, t);
    let ease = |s: f64| if side_curve(o) { (1.0 - cos(PI * s)) / 2.0 } else { s };
    if type_of(o) == "bin" {
        // von hinten (s = 0, Höhe h bei y = d − t) nach vorne (s = 1, Höhe lo bei y = 0)
        let s = ((d - t - y) / (d - t)).clamp(0.0, 1.0);
        return h + (lo - h) * ease(s);
    }
    if y <= t {
        return h;
    }
    let s = ((d - y) / (d - t)).clamp(0.0, 1.0);
    lo + (h - lo) * ease(s)
}

/// Luft der Schubladen rundum (Schrank, Baukasten): 0,2 … 5 mm, ohne Angabe 1 mm
pub fn drawer_gap(o: &BoxOptions) -> f64 {
    o.dr_gap.filter(|v| v.is_finite()).map_or(1.0, |v| v.clamp(0.2, 5.0))
}

/// Schublade nur mit Vorderwand, ohne Blende davor
fn single_front(o: &BoxOptions) -> bool {
    o.dr_front.as_deref() == Some("single")
}
/// Griffloch in der Front einer Schublade (Länge, Höhe): immer deutlich breiter als hoch. Bei schmalen, hohen Fronten wird
/// es flacher statt wegzufallen; unter 18 mm Länge passt kein Finger mehr hinein
fn grip_hole(bw: f64, bh: f64) -> Option<(f64, f64)> {
    let (hl, hh) = (mn(bw * 0.35, 90.0), mn(25.0, bh * 0.25));
    if hl > hh * 1.5 {
        Some((hl, hh))
    } else {
        (hl >= 18.0).then_some((hl, hl / 1.5))
    }
}

/// Griff einer Schublade (Kasten `w` × `h` ohne Blende): (halbe Breite um die Mitte, tiefste Stelle über der Unterkante,
/// geht durch die Vorderwand). Das Griffloch einer doppelten Front steckt nur in der Blende
fn drawer_grip(o: &BoxOptions, w: f64, h: f64, t: f64) -> Option<(f64, f64, bool)> {
    let single = single_front(o);
    let ov = if single { 0.0 } else { mx(0.0, o.overhang.unwrap_or(5.0)) };
    let (bw, bh) = (w + 2.0 * ov, h + ov);
    match o.grip.as_deref().unwrap_or("slot") {
        "notch" => {
            let r = mn(mn(15.0, w * 0.2), (h - 2.0 * t) * 0.5);
            (r > 4.0).then_some((r, h - r, true))
        }
        "knob" => {
            let kr = mx(0.5, o.knob.unwrap_or(4.0)) / 2.0;
            Some((kr, bh * 0.6 - kr, true))
        }
        "none" => None,
        _ => {
            grip_hole(bw, bh).map(|(hl, hh)| (hl / 2.0, bh * 0.6 - hh / 2.0, single))
        }
    }
}

const BOX_TYPES: [&str; 35] = ["kitflat", "kit", "closed", "open", "lidbox", "slide", "tray", "traylid", "handle", "drawer", "shelf", "flex", "flexcup", "lantern", "coin", "tissue", "bird", "planter", "scoop", "hex", "dice", "cabinet", "pulltop", "hingetop", "hingeduo", "jewel", "money", "slidebook", "file", "bin", "chest", "case", "caddy", "steps", "feeder"];
const LIDDED: [&str; 5] = ["closed", "lantern", "coin", "tissue", "bird"];
const HINGED: [&str; 4] = ["hingetop", "hingeduo", "jewel", DUO_RAIL];

fn money_rim(t: f64) -> f64 {
    mx(6.0, 2.0 * t)
}
fn is_flex(ty: &str) -> bool {
    ty == "flex" || ty == "flexcup"
}
fn cos(x: f64) -> f64 {
    jsmath::cos(x)
}
fn sin(x: f64) -> f64 {
    jsmath::sin(x)
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Pt2 {
    pub x: f64,
    pub y: f64,
}
pub(crate) fn p(x: f64, y: f64) -> Pt2 {
    Pt2 { x, y }
}
pub type V3 = [f64; 3];
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub o: V3,
    pub u: V3,
    pub v: V3,
    pub n: V3,
}
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Wrap {
    #[serde(rename = "loop")]
    pub lp: Vec<Pt2>,
    pub z0: f64,
    pub z1: f64,
    /// quer gebogen (Deckel der Schatzkiste): `loop` ist ein offener Weg in (y, z), gestreckt entlang x von z0 bis z1
    #[serde(rename = "alongX", skip_serializing_if = "std::ops::Not::not")]
    pub along_x: bool,
    /// Wand mit Lochmuster: so weit hinter dem Anfang von `loop` beginnt der Streifen (x = 0) – für die 3D-Ansicht
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seam: Option<f64>,
}
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Panel {
    pub name: String,
    pub w: f64,
    pub h: f64,
    pub pts: Vec<Pt2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holes: Option<Vec<Vec<Pt2>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<Vec<Vec<Pt2>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Place>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wrap: Option<Wrap>,
}
pub(crate) fn panel(name: &str, w: f64, h: f64, pts: Vec<Pt2>) -> Panel {
    Panel { name: name.into(), w, h, pts, holes: None, lines: None, at: None, wrap: None }
}

const EX: V3 = [1.0, 0.0, 0.0];
const EY: V3 = [0.0, 1.0, 0.0];
const EZ: V3 = [0.0, 0.0, 1.0];
pub(crate) fn flat(x: f64, y: f64, z: f64) -> Place {
    Place { o: [x, y, z], u: EX, v: EY, n: EZ }
}
pub(crate) fn across(x: f64, y: f64, z: f64) -> Place {
    Place { o: [x, y, z], u: EX, v: EZ, n: EY }
}
pub(crate) fn along(x: f64, y: f64, z: f64) -> Place {
    Place { o: [x, y, z], u: EY, v: EZ, n: EX }
}
fn move_place(pl: &Place, m: &dyn Fn(V3) -> V3, t: V3) -> Place {
    let o = m(pl.o);
    Place { o: [o[0] + t[0], o[1] + t[1], o[2] + t[2]], u: m(pl.u), v: m(pl.v), n: m(pl.n) }
}

pub(crate) fn type_of(o: &BoxOptions) -> String {
    match &o.kind {
        Some(k) if !k.is_empty() => k.clone(),
        _ => if o.lid { "closed".into() } else { "open".into() },
    }
}

/// Außenmaße (W × D × H) aus den eingegebenen Maßen
pub fn outer_size(o: &BoxOptions) -> (f64, f64, f64) {
    let t = mx(0.1, o.t);
    let ty = type_of(o);
    if ty == "hex" {
        return hex_size(o);
    }
    if ty == "money" {
        let m = money_rim(t);
        return if o.inner { (o.w + 2.0 * m, 3.0 * t, o.h + m) } else { (o.w, 3.0 * t, o.h) };
    }
    if !o.inner {
        return (o.w, o.d, o.h);
    }
    if HINGED.contains(&ty.as_str()) {
        return (o.w + 2.0 * t, o.d + 2.0 * t, o.h + 3.0 * t);
    }
    if ty == "kitflat" {
        return crate::boxflat::flat_size(o, t);
    }
    if ty == "shelf" || ty == "cabinet" || ty == "slidebook" || ty == "kit" {
        return (o.w + 2.0 * t, o.d + t, o.h + 2.0 * t);
    }
    (o.w + 2.0 * t, o.d + 2.0 * t, o.h + if LIDDED.contains(&ty.as_str()) { 2.0 } else { 1.0 } * t)
}

pub(crate) fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Pt2> {
    vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
}
/// Kreis als Vieleck
pub fn circle(cx: f64, cy: f64, r: f64, n: usize) -> Vec<Pt2> {
    (0..n).map(|i| p(cx + r * cos((2.0 * PI * i as f64) / n as f64), cy + r * sin((2.0 * PI * i as f64) / n as f64))).collect()
}
fn arch_window(x0: f64, y0: f64, w: f64, h: f64) -> Vec<Pt2> {
    let r = mn(w / 2.0, h / 2.0);
    let mut pts = vec![p(x0, y0), p(x0 + w, y0)];
    for i in 0..=16 {
        let a = (PI * i as f64) / 16.0;
        pts.push(p(x0 + w / 2.0 + (w / 2.0) * cos(a), y0 + h - r + r * sin(a)));
    }
    pts
}
pub(crate) fn slot(cx: f64, cy: f64, len: f64, hgt: f64) -> Vec<Pt2> {
    let r = hgt / 2.0;
    let a = len / 2.0 - r;
    let mut pts = vec![];
    for i in 0..=16 {
        let t = -PI / 2.0 + (PI * i as f64) / 16.0;
        pts.push(p(cx + a + r * cos(t), cy + r * sin(t)));
    }
    for i in 0..=16 {
        let t = PI / 2.0 + (PI * i as f64) / 16.0;
        pts.push(p(cx - a + r * cos(t), cy + r * sin(t)));
    }
    pts
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub a: f64,
    pub b: f64,
    pub out: bool,
}
fn sg(a: f64, b: f64, out: bool) -> Seg {
    Seg { a, b, out }
}

/// Abschnitte einer Kante (Länge L)
pub fn profile(l: f64, t: f64, finger: f64, corner: bool, odd: bool, fingers: bool) -> Vec<Seg> {
    let mut segs = vec![];
    let li = l - 2.0 * t;
    if li <= 0.0 {
        return vec![sg(0.0, l, corner)];
    }
    segs.push(sg(0.0, t, corner));
    if !fingers {
        segs.push(sg(t, l - t, true));
    } else {
        let mut k = mx(1.0, 2.0 * (li / mx(0.1, finger) / 2.0).floor() + 1.0);
        if k < 3.0 && li >= 3.0 * mx(0.5, t) {
            k = 3.0;
        }
        let s = li / k;
        let mut i = 0.0;
        while i < k {
            segs.push(sg(t + i * s, t + (i + 1.0) * s, (i % 2.0 == 1.0) == odd));
            i += 1.0;
        }
    }
    segs.push(sg(l - t, l, corner));
    merge(&segs)
}

/// Umriss einer Platte W × H aus vier Kanten-Profilen
pub fn outline(w: f64, h: f64, t: f64, bottom: &[Seg], right: &[Seg], top: &[Seg], left: &[Seg]) -> Vec<Pt2> {
    let mut pts: Vec<Pt2> = vec![];
    let add = |x: f64, y: f64, pts: &mut Vec<Pt2>| {
        if pts.last().is_none_or(|l| (l.x - x).abs() > 1e-9 || (l.y - y).abs() > 1e-9) {
            pts.push(p(x, y));
        }
    };
    let dep = |g: &Seg| if g.out { 0.0 } else { t };
    let clip = |segs: &[Seg], lo: f64, hi: f64| -> Vec<Seg> { segs.iter().map(|g| sg(mx(g.a, lo), mn(g.b, hi), g.out)).filter(|g| g.b - g.a > 1e-9).collect() };
    let (bl, bf) = (bottom[bottom.len() - 1], bottom[0]);
    let (rl, rf) = (right[right.len() - 1], right[0]);
    let (tl, tf) = (top[top.len() - 1], top[0]);
    let (ll, lf) = (left[left.len() - 1], left[0]);
    let bb = clip(bottom, dep(&lf), w - dep(&rf));
    let rr = clip(right, dep(&bl), h - dep(&tl));
    let tt = clip(top, dep(&ll), w - dep(&rl));
    let lff = clip(left, dep(&bf), h - dep(&tf));
    add(dep(&lf), dep(&bf), &mut pts);
    for g in &bb {
        let y = if g.out { 0.0 } else { t };
        add(g.a, y, &mut pts);
        add(g.b, y, &mut pts);
    }
    add(w - dep(&rf), dep(&bl), &mut pts);
    for g in &rr {
        let x = if g.out { w } else { w - t };
        add(x, g.a, &mut pts);
        add(x, g.b, &mut pts);
    }
    add(w - dep(&rl), h - dep(&tl), &mut pts);
    for g in tt.iter().rev() {
        let y = if g.out { h } else { h - t };
        add(g.b, y, &mut pts);
        add(g.a, y, &mut pts);
    }
    add(dep(&ll), h - dep(&tf), &mut pts);
    for g in lff.iter().rev() {
        let x = if g.out { 0.0 } else { t };
        add(x, g.b, &mut pts);
        add(x, g.a, &mut pts);
    }
    if pts.len() > 1 && (pts[0].x - pts[pts.len() - 1].x).abs() < 1e-9 && (pts[0].y - pts[pts.len() - 1].y).abs() < 1e-9 {
        pts.pop();
    }
    let n = pts.len();
    let mut out = vec![];
    for i in 0..n {
        let (a, q, b) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let cross = (q.x - a.x) * (b.y - q.y) - (q.y - a.y) * (b.x - q.x);
        if cross.abs() > 1e-9 {
            out.push(q);
        }
    }
    out
}

/// Schnittspalte für das Probestück: der eingestellte, 0,05 mm weniger und mehr (nie unter 0)
pub fn fit_kerfs(kerf: f64) -> [f64; 3] {
    let lo = (kerf - 0.05).max(0.0);
    [lo, lo + 0.05, lo + 0.1].map(|k| (k * 1000.0).round() / 1000.0)
}

/// Probestück für die Passung: je Schnittspalt eine Ecke aus zwei Platten mit denselben Zinken wie die Kiste
/// (Brettstärke, Zinkenbreite, Fräser). „fitA“ steht, „fitB“ liegt; im 3D zusammengesteckt nebeneinander
pub fn fit_test_panels(t: f64, finger: f64, kerfs: &[f64], tool: f64) -> Vec<Panel> {
    let l = 3.0 * finger.max(t) + 2.0 * t;
    let (ha, hb) = ((3.0 * t + 16.0).max(25.0), (2.0 * t + 12.0).max(20.0));
    let plain = |len: f64| vec![sg(0.0, len, true)];
    let mut out = vec![];
    for (i, &k) in kerfs.iter().enumerate() {
        let x = i as f64 * (l + 15.0);
        let mut a = panel("fitA", l, ha, outline(l, ha, t, &profile(l, t, finger, false, false, true), &plain(ha), &plain(l), &plain(ha)));
        a.at = Some(across(x, 0.0, 0.0));
        let mut b = panel("fitB", l, hb, outline(l, hb, t, &profile(l, t, finger, true, true, true), &plain(hb), &plain(l), &plain(hb)));
        b.at = Some(flat(x, 0.0, 0.0));
        out.extend(finish_panels(vec![a, b], k, tool));
    }
    out
}

pub fn box_panels(o: &BoxOptions) -> Vec<Panel> {
    let mut ps = raw_panels(o);
    add_pattern(&mut ps, o);
    crate::boxflat::wall_feet(&mut ps, o);
    finish_panels(ps, o.kerf, o.tool.unwrap_or(0.0))
}

/// wohin ein Lochmuster darf: (Deckel, Wände). Deckel mit Innenplatte bekommen es durch beide Platten; bei Regal,
/// Schrank und Baukasten heißt „Deckel“ oben (das obere Brett oder der Deckel des Aufsatzes) und „kurze Wände“ die Seiten;
/// bei der Schublade ist der Deckel die Blende, beim Geldhalter die Vorderseite, beim Buch der obere Buchdeckel. Nicht bei
/// Wänden mit Innenleisten (Schiebedeckel)
pub fn pattern_spots(ty: &str) -> (bool, bool) {
    match ty {
        "closed" | "hingetop" | "hingeduo" | "jewel" | "coin" | "lidbox" | "traylid" | "pulltop" | "tissue" | "lantern" | "hex" | "kit" | "kitflat" | "shelf" | "cabinet" | "chest" | "case" => (true, true),
        "slide" | "flex" | "drawer" | "money" | "slidebook" => (true, false),
        "flexcup" | "open" | "handle" | "planter" | "scoop" | "tray" | "bird" | "dice" | "file" | "bin" | "caddy" | "steps" | "feeder" => (false, true),
        _ => (false, false),
    }
}

/// Regal-Arten: „Deckel“ ist oben, „kurze Wände“ sind die Seiten
pub fn pattern_cab(ty: &str) -> bool {
    matches!(ty, "kit" | "shelf" | "cabinet")
}

/// liegt der Umriss `h` ganz in `pts`, mit mindestens `gap` Abstand zu dessen Rand?
pub(crate) fn clear_inside(pts: &[Pt2], h: &[Pt2], gap: f64) -> bool {
    let seg = |a: Pt2, b: Pt2, q: Pt2| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        let k = if l2 > 0.0 { (((q.x - a.x) * dx + (q.y - a.y) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
        (q.x - a.x - k * dx).hypot(q.y - a.y - k * dy)
    };
    let n = pts.len();
    h.iter().all(|&q| inside(pts, q.x, q.y) && (0..n).all(|i| seg(pts[i], pts[(i + 1) % n], q) >= gap))
}

/// Lochmuster in Deckel und Wände (vor dem Schnittspalt, damit die Löcher wie alle anderen um kerf/2 kleiner werden)
fn add_pattern(ps: &mut [Panel], o: &BoxOptions) {
    let (shapes, centre): (Vec<Vec<[f64; 2]>>, Vec<[f64; 2]>) = match o.pattern.as_deref() {
        Some("own") => match o.pattern_own.as_ref().filter(|r| r.len() >= 3) {
            Some(r) => (vec![r.clone()], r.clone()),
            None => return,
        },
        Some(p) => match crate::boxpattern::theme(p) {
            Some((tiles, c)) => (tiles.iter().filter_map(|i| crate::boxpattern::tile(i)).collect(), crate::boxpattern::tile(c).unwrap_or_default()),
            None => return,
        },
        None => return,
    };
    let ty = type_of(o);
    let (lid, walls) = pattern_spots(&ty);
    let cab = pattern_cab(&ty);
    let on = o.pattern_on.as_deref().unwrap_or("ends");
    let size = o.pattern_size.unwrap_or(12.0).clamp(4.0, 60.0);
    let web = o.pattern_web.unwrap_or(3.0).clamp(1.0, 20.0);
    let mid = o.pattern_mid.unwrap_or(false);
    // kurze Wände: das kürzere Paar; bei Regal-Arten die Seiten
    let len = |n: &str| ps.iter().find(|p| p.name == n).map(|p| p.w);
    let ends = if cab || len("front").unwrap_or(0.0) > len("left").unwrap_or(f64::MAX) { ["left", "right"] } else { ["front", "back"] };
    // Regal-Arten: oben ist das obere Endbrett – mit Aufsatz dessen Deckel (das Brett ist dann sein Boden)
    let top_box = ps.iter().any(|p| matches!(p.name.as_str(), "hingeLid" | "lidOuter" | "front"));
    let top_z = ps.iter().filter(|p| p.name == "shelfEnd").filter_map(|p| p.at.map(|a| a.o[2])).fold(f64::MIN, f64::max);
    let mut hex_k = 0;
    // Scheibe des Sichtfensters im Klapp- oder Schiebedeckel: was sie verdeckt, bekommt keine Löcher
    let pane: Vec<Vec<V3>> = ps.iter().filter(|p| p.name == "windowPane").filter_map(|p| p.at.map(|a| p.pts.iter().map(|q| [0, 1, 2].map(|k| a.o[k] + a.u[k] * q.x + a.v[k] * q.y)).collect())).collect();
    // Buch: der obere der beiden Buchdeckel
    let book_z = ps.iter().filter(|p| p.name == "bookCover").filter_map(|p| p.at.map(|a| a.o[2])).fold(f64::MIN, f64::max);
    // Löcher im äußeren Deckel (Welt-Koordinaten), die auch durch die Innenplatte gehen
    let mut lid_world: Vec<Vec<V3>> = vec![];
    let ps_inner: Option<(Place, Vec<Pt2>)> = ps.iter().find(|p| p.name == "lidInner").and_then(|p| p.at.map(|a| (a, p.pts.clone())));
    // Löcher der Innenplatte (Aussparung für die Sichtscheibe): Musterlöcher halten Abstand dazu
    let bbox = |h: &[Pt2]| h.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
    let inner_holes: Vec<[f64; 4]> = ps.iter().filter(|p| p.name == "lidInner").flat_map(|p| p.holes.iter().flatten().map(|h| bbox(h))).collect();
    let has_window = ps.iter().any(|p| p.name == "windowPane");
    // Schatzkiste: die Laschen außen an den Seiten, Tablett: seine Auflagen innen (Welt-Koordinaten) – dahinter bleibt
    // die Wand frei, dort wird geleimt
    let cheeks: Vec<Vec<V3>> = ps
        .iter()
        .filter(|p| matches!(p.name.as_str(), "chestCheek" | "liftRail" | "duoRail" | "itRail"))
        .filter_map(|p| p.at.map(|a| p.pts.iter().map(|q| [0, 1, 2].map(|k| a.o[k] + a.u[k] * q.x + a.v[k] * q.y)).collect()))
        .collect();
    for pn in ps.iter_mut() {
        let name = pn.name.clone();
        let n = name.as_str();
        // die Wand mit dem Etikettenhalter bleibt frei (der Halter deckt sie zu)
        if o.card_on.as_deref() == Some(n) {
            continue;
        }
        let is_lid = lid
            && match n {
                "top" | "hingeLid" | "slideLid" | "lidOuter" | "blende" | "chestCap" | "caseLid" | "moneyFront" => true,
                "bookCover" => pn.at.is_some_and(|a| a.o[2] >= book_z - 1e-6),
                "shelfEnd" => cab && !top_box && pn.at.is_some_and(|a| a.o[2] >= top_z - 1e-6),
                _ => false,
            };
        let every_other = n == "hexWall" && {
            hex_k += 1;
            hex_k % 2 == 1
        };
        let is_wall = walls
            && match on {
                "all" => matches!(n, "front" | "back" | "left" | "right" | "hexWall" | "flexWall") || (cab && matches!(n, "shelfBack" | "kitDoor")),
                "ends" => ends.contains(&n) || every_other || n == "flexWall",
                _ => false,
            };
        if !is_lid && !is_wall {
            continue;
        }
        // Runder Becher: die Wand ist ein Streifen, das Muster kommt nur in seine geraden Stücke
        if n == "flexWall" {
            flex_pattern(pn, o, on == "all", |part, big| crate::boxpattern::fill(part, o.t, size, web, &shapes, centre_of(&centre, mid && big), false, None));
            continue;
        }
        // Laterne: das Muster ersetzt das Bogenfenster der Wand
        if ty == "lantern" && is_wall {
            pn.holes = None;
        }
        // Motiv aufrecht: Wände, deren v nach unten zeigt, und das obere Brett der Regal-Arten (v nach vorne) drehen um 180°;
        // stehende Platten mit senkrechtem u (Schranktüren) um 90°
        let flip = pn.at.is_some_and(|a| a.v[2] < -0.5 || (cab && n == "shelfEnd" && a.v[1] < -0.5));
        let up = pn.at.map_or(0.0, |a| if a.u[2].abs() > 0.5 { a.u[2].signum() } else { 0.0 });
        let turn = |v: &Vec<[f64; 2]>| -> Vec<[f64; 2]> { v.iter().map(|q| if up == 0.0 { *q } else { [q[1] * up, -q[0] * up] }).collect() };
        let (sh, ce): (Vec<Vec<[f64; 2]>>, Vec<[f64; 2]>) = (shapes.iter().map(turn).collect(), turn(&centre));
        // großes Motiv auf dem Deckel; Kisten ohne Deckel bekommen es auf jede gemusterte Wand
        let big = (mid && (is_lid || !lid) && ce.len() >= 3).then_some(ce.as_slice());
        let keep = o.pattern_keep.as_ref().filter(|k| k.0 == pn.name).map(|k| k.1);
        // Deckel mit Sichtfenster und Gravur: die Schrift steht vorne unter dem Fenster, das Muster bliebe nur daneben
        if is_lid && has_window && keep.is_some() {
            continue;
        }
        let probe = match n {
            "hingeLid" | "slideLid" if !pane.is_empty() => Some(behind_cheeks(pn, &pane, o.t)),
            "moneyFront" => Some(money_field(pn, o.t)),
            "bookCover" => Some(book_field(pn, o)),
            _ => (!cheeks.is_empty()).then(|| behind_cheeks(pn, &cheeks, o.t)),
        };
        let mut holes = crate::boxpattern::fill(probe.as_ref().unwrap_or(pn), o.t, size, web, &sh, big, flip, keep);
        // Seitenteil des runden Deckels: der gebogene Streifen ist rundherum aufgeleimt, die Löcher halten Abstand zum Rand
        if n == "chestCap" {
            holes.retain(|h| clear_inside(&pn.pts, h, web));
        }
        // schräg geschnittene Seiten: kein Loch reicht über die Schräge
        if matches!(ty.as_str(), "file" | "bin" | "caddy" | "steps" | "feeder") && matches!(n, "left" | "right") {
            holes.retain(|h| clear_inside(&pn.pts, h, web));
        }
        // Geldhalter: das Muster ersetzt das ovale Fenster (passt keine Form, bleibt das Oval)
        if n == "moneyFront" && !holes.is_empty() {
            pn.holes = None;
        }
        // Deckel aus zwei Platten: nur Löcher, die auch ganz in der Innenplatte liegen, und die dort auch hinein
        if n == "lidOuter" {
            let (Some(a), Some(inner)) = (pn.at, ps_inner.as_ref()) else { continue };
            let w = |q: &Pt2| [0, 1, 2].map(|k| a.o[k] + a.u[k] * q.x + a.v[k] * q.y);
            holes.retain(|h| {
                let loc: Vec<Pt2> = h.iter().map(|q| { let (x, y, _) = local(&inner.0, w(q)); p(x, y) }).collect();
                let b = bbox(&loc);
                let apart = |ib: &[f64; 4]| (ib[0] - b[2]).max(b[0] - ib[2]).max(ib[1] - b[3]).max(b[1] - ib[3]) >= web;
                clear_inside(&inner.1, &loc, web) && inner_holes.iter().all(apart)
            });
            lid_world.extend(holes.iter().map(|h| h.iter().map(w).collect::<Vec<V3>>()));
        }
        if !holes.is_empty() {
            pn.holes.get_or_insert_with(Vec::new).extend(holes);
        }
    }
    if !lid_world.is_empty() {
        for pn in ps.iter_mut().filter(|p| p.name == "lidInner") {
            let Some(a) = pn.at else { continue };
            let hs = lid_world.iter().map(|h| h.iter().map(|&q| { let (x, y, _) = local(&a, q); p(x, y) }).collect());
            pn.holes.get_or_insert_with(Vec::new).extend(hs);
        }
    }
}

/// das große Motiv, wenn es gewählt ist und eins da ist
fn centre_of(c: &[[f64; 2]], on: bool) -> Option<&[[f64; 2]]> {
    (on && c.len() >= 3).then_some(c)
}

/// Geldhalter: die Vorderseite ohne ihr Oval; der Rand über dem Rahmen bleibt frei (dort wird geleimt), die Mulde oben auch
fn money_field(pn: &Panel, t: f64) -> Panel {
    let (m, w, h) = (money_rim(t), pn.w, pn.h);
    let mut holes = vec![rect(0.0, 0.0, m, h), rect(w - m, 0.0, w, h), rect(0.0, 0.0, w, m)];
    // die Griffmulde oben
    let n = pn.pts.iter().filter(|q| q.y > 0.0 && q.y < h).fold([w, h, 0.0], |b, q| [mn(b[0], q.x), mn(b[1], q.y), mx(b[2], q.x)]);
    if n[2] > n[0] {
        holes.push(rect(n[0], n[1], n[2], h));
    }
    Panel { holes: Some(holes), ..pn.clone() }
}

/// Buch: nur über dem Brett darunter, nicht im überstehenden Rand (vorne und an den Seiten)
fn book_field(pn: &Panel, o: &BoxOptions) -> Panel {
    let (ov, w, h) = (book_over(o), pn.w, pn.h);
    Panel { holes: Some(vec![rect(0.0, 0.0, ov, h), rect(w - ov, 0.0, w, h), rect(0.0, 0.0, w, ov)]), ..pn.clone() }
}

/// Lochmuster in der gebogenen Wand des Bechers: `fill(Stück, großes Motiv?)` bekommt jedes gerade Stück als eigene Platte,
/// so bleiben Biegeschnitte, Zinken und die Naht frei. Ohne `all` nur die beiden kurzen Seiten
fn flex_pattern(pn: &mut Panel, o: &BoxOptions, all: bool, fill: impl Fn(&Panel, bool) -> Vec<Vec<Pt2>>) {
    let fs = flex_strip(o);
    let kd = flex_knob(fs.t);
    let mut s0 = 0.0;
    let mut out = vec![];
    for (i, sec) in fs.secs.iter().enumerate() {
        let (a, b) = (if i == 0 { kd } else { s0 }, s0 + sec.l);
        s0 = b;
        // Seite: 0 vorne, 1 rechts, 2 hinten, 3 links; kurz ist, was nicht zur längeren Seite gehört (dort sitzt die Naht)
        let side = (fs.seam_side + i / 2) % 4;
        if sec.bend || b <= a || !(all || side % 2 != fs.seam_side % 2) {
            continue;
        }
        // die Seite mit der Naht besteht aus zwei halben Stücken: dort kein großes Motiv
        let part = panel("part", b - a, pn.h, rect(0.0, 0.0, b - a, pn.h));
        out.extend(fill(&part, side != fs.seam_side).into_iter().map(|h| h.into_iter().map(|q| p(q.x + a, q.y)).collect::<Vec<_>>()));
    }
    if out.is_empty() {
        return;
    }
    if let Some(w) = pn.wrap.as_mut() {
        w.seam = Some((0..fs.seam_side).map(|k| fs.straight[k] + fs.arc).sum::<f64>() + fs.sp);
    }
    pn.holes.get_or_insert_with(Vec::new).extend(out);
}

/// die Platte mit den Umrissen der Laschen, die außen dicht an ihr liegen, als Hindernisse für das Lochmuster
fn behind_cheeks(pn: &Panel, cheeks: &[Vec<V3>], t: f64) -> Panel {
    let mut probe = pn.clone();
    let Some(at) = pn.at else { return probe };
    for c in cheeks {
        let loc: Vec<(f64, f64, f64)> = c.iter().map(|&q| local(&at, q)).collect();
        if loc.iter().all(|q| q.2.abs() <= 2.0 * t + 1e-6) {
            let b = loc.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.0), b[1].min(q.1), b[2].max(q.0), b[3].max(q.1)]);
            probe.holes.get_or_insert_with(Vec::new).push(rect(b[0], b[1], b[2], b[3]));
        }
    }
    probe
}

/// Dogbones (Fräser Ø tool), dann Schnittspalt: Umriss um kerf/2 nach außen, Löcher um kerf/2 nach innen
pub fn finish_panels(mut panels: Vec<Panel>, kerf: f64, tool: f64) -> Vec<Panel> {
    if tool > 0.0 {
        for pn in panels.iter_mut() {
            if pn.lines.as_ref().is_none_or(|l| l.is_empty()) {
                dogbone_into(pn, tool / 2.0);
            }
        }
    }
    if kerf > 0.0 {
        let to = |v: &[Pt2]| -> Vec<[f64; 2]> { v.iter().map(|q| [q.x, q.y]).collect() };
        let back = |v: &[[f64; 2]]| -> Vec<Pt2> { v.iter().map(|q| p(q[0], q[1])).collect() };
        // jede Kontur für sich (Biegeschlitze sind Hunderte): auf alle Kerne verteilt, das Ergebnis bleibt dasselbe
        let rings: Vec<(&[Pt2], f64)> = panels.iter().flat_map(|pn| std::iter::once((pn.pts.as_slice(), kerf / 2.0)).chain(pn.holes.iter().flatten().map(|h| (h.as_slice(), -kerf / 2.0)))).collect();
        let mut done = crate::par::each(rings.len(), |i| offset_polygon(&to(rings[i].0), rings[i].1, 0.005).first().map(|l| back(l))).into_iter();
        for pn in panels.iter_mut() {
            if let Some(l) = done.next().flatten() {
                pn.pts = l;
            }
            if let Some(holes) = &pn.holes {
                pn.holes = Some(done.by_ref().take(holes.len()).flatten().collect());
            }
        }
    }
    panels
}

/// Innenecken (Knick über 90° oder mindestens minTurn), wie concaveCorners in joints.ts: Index und beide Kantenrichtungen
fn concave_corners(ring: &[[f64; 2]], hole: bool, min_turn: f64) -> Vec<(usize, [f64; 2], [f64; 2])> {
    // ringArea über den Ring mit doppeltem Endpunkt
    let mut area = 0.0;
    let n = ring.len();
    let mut j = n - 1;
    for i in 0..n {
        area += ring[j][0] * ring[i][1] - ring[i][0] * ring[j][1];
        j = i;
    }
    let area = area / 2.0;
    let pts = &ring[..n - 1];
    let ccw = (if area > 0.0 { 1.0 } else { -1.0 }) * if hole { -1.0 } else { 1.0 };
    let lim = jsmath::sin(min_turn * PI / 180.0);
    let m = pts.len();
    let mut out = vec![];
    for i in 0..m {
        let (a, q, b) = (pts[(i + m - 1) % m], pts[i], pts[(i + 1) % m]);
        let n1 = hypot2(a[0] - q[0], a[1] - q[1]);
        let n2 = hypot2(b[0] - q[0], b[1] - q[1]);
        if n1 < 1e-9 || n2 < 1e-9 {
            continue;
        }
        let cr = ((q[0] - a[0]) * (b[1] - q[1]) - (q[1] - a[1]) * (b[0] - q[0])) / (n1 * n2);
        let dot = ((q[0] - a[0]) * (b[0] - q[0]) + (q[1] - a[1]) * (b[1] - q[1])) / (n1 * n2);
        let sharp = dot < 0.0 || cr.abs() >= lim;
        if cr * ccw < -1e-9 && sharp {
            out.push((i, [(a[0] - q[0]) / n1, (a[1] - q[1]) / n1], [(b[0] - q[0]) / n2, (b[1] - q[1]) / n2]));
        }
    }
    out
}

fn dogbone_ring(l: &[Pt2], r: f64, hole: bool) -> Vec<Pt2> {
    if l.is_empty() {
        return vec![];
    }
    let mut ring: Vec<[f64; 2]> = l.iter().map(|a| [a.x, a.y]).collect();
    ring.push(ring[0]);
    let corners = concave_corners(&ring, hole, 30.0);
    let mut out = vec![];
    let n = l.len();
    for i in 0..n {
        let Some(&(_, e1, e2)) = corners.iter().find(|c| c.0 == i) else {
            out.push(l[i]);
            continue;
        };
        let q = [l[i].x, l[i].y];
        let (a, b) = (l[(i + n - 1) % n], l[(i + 1) % n]);
        let (bx, by) = (e1[0] + e2[0], e1[1] + e2[1]);
        let m = hypot2(bx, by);
        let m = if m == 0.0 || m.is_nan() { 1.0 } else { m };
        let d = r * m;
        if d > 0.49 * mn(hypot2(a.x - q[0], a.y - q[1]), hypot2(b.x - q[0], b.y - q[1])) {
            out.push(l[i]);
            continue;
        }
        let (cx, cy) = (q[0] + (bx / m) * r, q[1] + (by / m) * r);
        let a0 = jsmath::atan2(q[1] + e1[1] * d - cy, q[0] + e1[0] * d - cx);
        let a1 = jsmath::atan2(q[1] + e2[1] * d - cy, q[0] + e2[0] * d - cx);
        let to_corner = jsmath::atan2(q[1] - cy, q[0] - cx);
        let norm = |x: f64| ((x % (2.0 * PI)) + 2.0 * PI) % (2.0 * PI);
        let mut sweep = norm(a1 - a0);
        if norm(to_corner - a0) < sweep {
            sweep -= 2.0 * PI;
        }
        let k_n = mx(6.0, (sweep.abs() / 0.35).ceil());
        let mut k = 0.0;
        while k <= k_n {
            let an = a0 + (sweep * k) / k_n;
            out.push(p(cx + r * cos(an), cy + r * sin(an)));
            k += 1.0;
        }
    }
    out
}
fn dogbone_into(pn: &mut Panel, r: f64) {
    pn.pts = dogbone_ring(&pn.pts, r + 0.02, false);
    if let Some(holes) = &pn.holes {
        pn.holes = Some(holes.iter().map(|h| dogbone_ring(h, r + 0.02, true)).collect());
    }
}

/// Zusammenhängende Abschnitte gleicher Art zusammenfassen
pub fn merge(segs: &[Seg]) -> Vec<Seg> {
    let mut m: Vec<Seg> = vec![];
    for g in segs {
        match m.last_mut() {
            Some(last) if last.out == g.out => last.b = g.b,
            _ => m.push(*g),
        }
    }
    m
}

pub(crate) fn find<'a>(panels: &'a mut [Panel], n: &str) -> &'a mut Panel {
    panels.iter_mut().find(|q| q.name == n).unwrap()
}

/// dieselbe Kiste ohne alles, was nur zur äußeren gehört (Füße, Griffe, Etikett, Verschluss, Aufhängung, Einsatz …) – für
/// Kisten, die in einer anderen stecken oder aus denen eine andere Art gebaut wird
pub(crate) fn bare(o: &BoxOptions) -> BoxOptions {
    BoxOptions { lift: None, flat: None, walls: None, ins_cols: None, ins_rows: None, rack: None, side_grip: None, lock: None, card_on: None, stack: None, hang: None, base: None, ..o.clone() }
}

pub(crate) fn raw_panels(o: &BoxOptions) -> Vec<Panel> {
    let ty: String = match &o.kind {
        Some(k) if BOX_TYPES.contains(&k.as_str()) || k == DUO_RAIL => k.clone(),
        _ => if o.lid { "closed".into() } else { "open".into() },
    };
    // Doppel-Klappdeckel ohne Trennwand in der Mitte
    let ty = if ty == "hingeduo" && duo_open(o) { DUO_RAIL.to_string() } else { ty };
    let with = |k: &str| BoxOptions { kind: Some(k.into()), ..o.clone() };
    if is_flex(&ty) {
        return flex_panels(&with(&ty));
    }
    if ty == "hex" {
        return hex_panels(o);
    }
    if ty == "cabinet" {
        return cabinet_panels(o);
    }
    if ty == "kit" {
        return kit_panels(o);
    }
    if ty == "kitflat" {
        return crate::boxflat::flat_panels(o);
    }
    if ty == "money" {
        return money_panels(o);
    }
    if ty == "slidebook" {
        return book_panels(o);
    }
    if ty == "chest" {
        return chest_panels(o);
    }
    if ty == "caddy" {
        return caddy_panels(o);
    }
    if ty == "steps" {
        return steps_panels(o);
    }
    if ty == "feeder" {
        return feeder_panels(o);
    }
    if ty == "shelf" {
        let (w, d, h) = outer_size(o);
        let rename = |n: &str| match n {
            "bottom" => "shelfBack",
            "front" | "back" => "shelfEnd",
            "divX" => "shelf",
            x => x,
        }
        .to_string();
        let m = |v: V3| [v[0], -v[2], v[1]];
        let inner = BoxOptions { inner: false, w, d: h, h: d, kind: Some("tray".into()), nx: Some(o.shelves.unwrap_or(2.0)), ny: Some(0.0), ..bare(o) };
        return raw_panels(&inner).into_iter().map(|pn| Panel { name: rename(&pn.name), at: pn.at.map(|a| move_place(&a, &m, [0.0, d, 0.0])), ..pn }).collect();
    }
    let lid = LIDDED.contains(&ty.as_str());
    let t = mx(0.1, o.t);
    let (w, d, h) = outer_size(&with(&ty));
    let f = mx(t, o.finger);
    let pr = |l: f64, corner: bool, odd: bool, fingers: bool| profile(l, t, f, corner, odd, fingers);
    let mut panels: Vec<Panel> = vec![];
    // Vorder- und Rückwand besitzen die Eck-Würfel; ihr erster Finger zeigt nach außen, sonst hinge der Würfel nur an einer Spitze.
    // Boden/Deckel und Seiten haben deshalb an diesen Kanten zuerst eine Lücke (odd = true).
    let bt = |name: &str| panel(name, w, d, outline(w, d, t, &pr(w, false, true, true), &pr(d, false, false, true), &pr(w, false, true, true), &pr(d, false, false, true)));
    panels.push(bt("bottom"));
    if lid {
        panels.push(bt("top"));
    }
    let slide_ = ty == "slide";
    let c = SLIDE_AIR;
    let swing = ty == "hingetop" || ty == "jewel";
    // Sichtlagerkasten: vorne niedrig zum Hineingreifen, hinten hoch, die Seiten schräg geschnitten
    let bin = ty == "bin";
    let low_front = slide_ || swing || bin;
    let hf = if slide_ { h - 3.0 * t - c } else if swing { h - 2.0 * t } else if bin { file_low(o, h, t) } else { h };
    // Stehsammler: vorne der hohe Rücken (im Regal sichtbar), hinten die niedrige Seite; die Seiten werden schräg geschnitten
    let file = ty == "file";
    let hb = if file { file_low(o, h, t) } else { h };
    let fb = |name: &str, hh: f64| {
        let top = if lid { pr(w, true, false, true) } else { vec![sg(0.0, w, true)] };
        panel(name, w, hh, outline(w, hh, t, &pr(w, true, false, true), &pr(hh, true, false, true), &top, &pr(hh, true, false, true)))
    };
    panels.push(fb("front", hf));
    panels.push(fb("back", hb));
    let front_edge = if low_front { merge(&[pr(hf, false, true, true), vec![sg(hf, h, true)]].concat()) } else { pr(h, false, true, true) };
    let back_edge = if file { merge(&[pr(hb, false, true, true), vec![sg(hb, h, true)]].concat()) } else { pr(h, false, true, true) };
    let top_edge = if low_front {
        merge(&[vec![sg(0.0, t, true)], pr(d, false, true, false)[1..].to_vec()].concat())
    } else if file {
        vec![sg(0.0, t, false), sg(t, d, true)]
    } else {
        pr(d, false, true, lid)
    };
    let lr = |name: &str| panel(name, d, h, outline(d, h, t, &pr(d, false, true, true), &back_edge, &top_edge, &front_edge));
    panels.push(lr("left"));
    panels.push(lr("right"));
    if file || bin {
        let (corner, a, b) = if file { (p(d, h), p(d, hb), p(t, h)) } else { (p(0.0, h), p(d - t, h), p(0.0, hf)) };
        for n in ["left", "right"] {
            let pn = find(&mut panels, n);
            pn.pts = side_cut(&pn.pts, corner, a, b, side_curve(o));
        }
    }
    if file {
        // Griffloch oben im Rücken: ein Langloch, bei schmalem Rücken ein rundes Loch, sonst keins
        if o.file_grip == Some(true) {
            let wi = w - 2.0 * t;
            let hg = 20.0;
            let (len, cy) = (mn(70.0, wi - 12.0), h - 10.0 - hg / 2.0);
            let hole = if len >= 1.5 * hg { Some(slot(w / 2.0, cy, len, hg)) } else if wi - 8.0 >= hg { Some(circle(w / 2.0, cy, hg / 2.0, 32)) } else { None };
            if let Some(hl) = hole.filter(|_| cy - hg / 2.0 > 2.0 * t + 3.0) {
                find(&mut panels, "front").holes = Some(vec![hl]);
            }
        }
    }
    find(&mut panels, "bottom").at = Some(flat(0.0, 0.0, 0.0));
    if lid {
        find(&mut panels, "top").at = Some(flat(0.0, 0.0, h - t));
    }
    find(&mut panels, "front").at = Some(across(0.0, 0.0, 0.0));
    find(&mut panels, "back").at = Some(across(0.0, d - t, 0.0));
    find(&mut panels, "left").at = Some(along(0.0, 0.0, 0.0));
    find(&mut panels, "right").at = Some(along(w - t, 0.0, 0.0));

    let (wi, di, hi) = (w - 2.0 * t, d - 2.0 * t, h - t);
    // Baukasten-Schublade mit Fächern: Trennwände wie beim Tablett (nur wenn der Baukasten sie verlangt)
    let drawer_div = ty == "drawer" && (o.drx.unwrap_or(1.0) > 1.0 || o.dry.unwrap_or(1.0) > 1.0);
    // liegender Baukasten mit festen Trennwänden: ihre Höhe
    let fixed = crate::boxflat::fixed_h(o, &ty, w, d, h, t);
    if ty == "tray" || ty == "traylid" || ty == "jewel" || ty == "hingeduo" || drawer_div || fixed.is_some() {
        let duo = ty == "hingeduo";
        let parts = |v: Option<f64>| if fixed.is_some() { v.map(|n| n - 1.0) } else { None };
        let nx = if let Some(n) = parts(o.ins_rows) { mx(0.0, mn(20.0, js_round(n))) } else if fixed.is_some() { 0.0 } else if duo { 1.0 } else { mx(0.0, mn(20.0, js_round(o.nx.unwrap_or(1.0)))) };
        let ny = if let Some(n) = parts(o.ins_cols) { mx(0.0, mn(20.0, js_round(n))) } else if fixed.is_some() { 0.0 } else if duo { 0.0 } else { mx(0.0, mn(20.0, js_round(o.ny.unwrap_or(1.0)))) };
        // eigene Größen in mm und weggelassene Stücke nur bei den Arten mit Fächern im Kasten (nicht in Schubladen)
        let own = o.walls.as_ref().filter(|_| !duo && !drawer_div);
        // eigene Anteile nur vom Baukasten (rowsz hier von y = 0 an); sonst gleiche Abstände wie immer
        let centres = |l: f64, n: usize, mm: Option<&Vec<f64>>, share: Option<&[f64]>| -> Vec<f64> {
            if let Some(v) = mm.and_then(|mm| cell_sizes(l, t, n, mm)) {
                return cell_centres(&v, t);
            }
            match fracs(share, n) {
                Some(f) => f[1..f.len() - 1].iter().map(|k| l * k).collect(),
                None => (0..n - 1).map(|i| (l * (i + 1) as f64) / n as f64).collect(),
            }
        };
        let xs = centres(wi, ny as usize + 1, own.map(|w| &w.x), o.colsz.as_deref());
        let ys = centres(di, nx as usize + 1, own.map(|w| &w.y), o.rowsz.as_deref());
        let here = cell_walls(own.map_or("", |w| w.off.as_str()), xs.len() + 1, ys.len() + 1);
        let mut hd = if let Some(v) = fixed { v } else if ty == "traylid" { hi - t } else if duo { hi - 2.0 * t } else if ty == "jewel" { h - 2.5 * t - hinge_axis(t).1 - 1.0 } else { hi };
        if let Some(low) = div_below(o, &ty, w, d, h, t) {
            hd = low;
        }
        // Schublade: steht eine Längswand hinter dem Griff, bleiben die Trennwände unter ihm (niedriger). Geht der Griff nur
        // durch die Blende (oder ist für niedrigere Wände kein Platz), rutscht nur ihr vorderer Zapfen unter den Griff oder
        // fällt weg – so ist im Griff nichts von den Trennwänden zu sehen
        let mut front_below: Option<f64> = None;
        if drawer_div {
            if let Some((half, floor, through)) = drawer_grip(o, w, h, t) {
                if xs.iter().any(|&x| (t + x - w / 2.0).abs() < half + t / 2.0 + 1.0) {
                    let low = floor - 1.0 - t;
                    if through && low >= mx(2.0 * t, hd / 3.0) {
                        hd = low;
                    } else {
                        front_below = Some(low);
                    }
                }
            }
        }
        let hd = hd;
        let tab_h = mx(t, hd / 3.0);
        let tb = (hd - tab_h) / 2.0;
        let te = tb + tab_h;
        // einfache Front: die Vorderwand ist die Ansicht – dort kein Schlitz; die Trennwand steckt hinten und wird vorne geleimt
        let front_tab = match front_below {
            _ if drawer_div && single_front(o) => None,
            Some(l) if te > l => (l - tab_h >= 0.5).then_some((l - tab_h, l)),
            _ => Some((tb, te)),
        };
        // Schlitze in den Wänden nur dort, wo ein Stück ankommt
        for (n, k) in [("left", 0), ("right", xs.len())] {
            find(&mut panels, n).holes = Some(ys.iter().zip(&here.h).filter(|(_, s)| s[k]).map(|(&y, _)| rect(t + y - t / 2.0, t + tb, t + y + t / 2.0, t + te)).collect());
        }
        for (n, k, tab) in [("front", 0, front_tab), ("back", ys.len(), Some((tb, te)))] {
            find(&mut panels, n).holes = Some(tab.map_or(vec![], |(a, b)| xs.iter().zip(&here.v).filter(|(_, s)| s[k]).map(|(&x, _)| rect(t + x - t / 2.0, t + a, t + x + t / 2.0, t + b)).collect()));
        }
        for (j, &y) in ys.iter().enumerate() {
            let line = WallLine { l: wi, cuts: &xs, t, hh: hd, base: t, tabs: [Some((tb, te)); 2], from_top: true };
            for (org, w, pts) in line.pieces(&here.h[j], &|i| here.has_v(i, j)) {
                panels.push(Panel { at: Some(across(t + org, t + y - t / 2.0, t)), ..panel("divX", w, hd, pts) });
            }
        }
        for (i, &x) in xs.iter().enumerate() {
            let line = WallLine { l: di, cuts: &ys, t, hh: hd, base: t, tabs: [front_tab, Some((tb, te))], from_top: false };
            for (org, w, pts) in line.pieces(&here.v[i], &|j| here.has_h(j, i)) {
                panels.push(Panel { at: Some(along(t + x - t / 2.0, t + org, t)), ..panel("divY", w, hd, pts) });
            }
        }
    }
    // Zapfenschlitze der Trennwände in der Vorderwand: der Etikettenhalter darf sie zudecken
    let div_slots = find(&mut panels, "front").holes.as_ref().map_or(0, Vec::len);
    if ty == "handle" {
        let len = mn(d * 0.5, 100.0);
        let hg = mn(30.0, h * 0.25);
        if len > hg * 1.5 && h > hg + 3.0 * t + 10.0 {
            for n in ["left", "right"] {
                find(&mut panels, n).holes = Some(vec![slot(d / 2.0, h - 8.0 - hg / 2.0, len, hg)]);
            }
        }
    }
    if ty == "drawer" {
        // einfache Front: keine Blende, die Vorderwand ist vorne (Griffe gehen dann alle in sie)
        let single = single_front(o);
        let ov = if single { 0.0 } else { mx(0.0, o.overhang.unwrap_or(5.0)) };
        let (bw, bh) = (w + 2.0 * ov, h + ov);
        let mut blende = Panel { holes: Some(vec![]), at: Some(across(-ov, -t, 0.0)), ..panel("blende", bw, bh, rect(0.0, 0.0, bw, bh)) };
        // Griff: Mulde und Knaufloch gehen durch Front und Vorderwand (in der Mitte bei x = w/2), an den Schlitzen der
        // Trennwände vorbei; das Griffloch bleibt wie immer nur in der Front
        let fr = find(&mut panels, "front");
        let busy = |x0: f64, x1: f64| fr.holes.iter().flatten().filter(|hl| hl.iter().any(|q| q.x > x0) && hl.iter().any(|q| q.x < x1)).flat_map(|hl| hl.iter().map(|q| q.y)).fold(f64::NEG_INFINITY, f64::max);
        match o.grip.as_deref().unwrap_or("slot") {
            "notch" => {
                let r0 = mn(mn(15.0, w * 0.2), (h - 2.0 * t) * 0.5);
                let r = mn(r0, h - busy(w / 2.0 - r0 - 1.0, w / 2.0 + r0 + 1.0) - 1.5);
                if r > 4.0 {
                    notch_r(fr, r);
                    notch_u(&mut blende, r, bh - h);
                }
            }
            "knob" => {
                let kr = mx(0.5, o.knob.unwrap_or(4.0)) / 2.0;
                let top = busy(w / 2.0 - kr - 1.0, w / 2.0 + kr + 1.0);
                // über dem Schlitz einer Trennwand, wenn einer im Weg ist
                let y = if top > bh * 0.6 - kr - 1.0 { mx(bh * 0.6, top + kr + 1.5) } else { bh * 0.6 };
                if y + kr + 1.5 < mn(h, bh) {
                    let mut hs = fr.holes.clone().unwrap_or_default();
                    hs.push(circle(w / 2.0, y, kr, 24));
                    fr.holes = Some(hs);
                    blende.holes = Some(vec![circle(bw / 2.0, y, kr, 24)]);
                }
            }
            "none" => {}
            _ => {
                if let Some((hl, hh)) = grip_hole(bw, bh) {
                    let s = slot(bw / 2.0, bh * 0.6, hl, hh);
                    if single {
                        fr.holes.get_or_insert_with(Vec::new).push(s);
                    } else {
                        blende.holes = Some(vec![s]);
                    }
                }
            }
        }
        if !single {
            panels.push(blende);
        }
    }
    if slide_ {
        let lh = hf - t;
        let bw = wi - 2.0 * t;
        if lh > 0.5 {
            panels.push(Panel { at: Some(along(t, t, t)), ..panel("linerSide", di, lh, rect(0.0, 0.0, di, lh)) });
            panels.push(Panel { at: Some(along(w - 2.0 * t, t, t)), ..panel("linerSide", di, lh, rect(0.0, 0.0, di, lh)) });
            panels.push(Panel { at: Some(across(2.0 * t, d - 2.0 * t, t)), ..panel("linerBack", bw, lh, rect(0.0, 0.0, bw, lh)) });
        }
        panels.push(Panel { at: Some(along(t, t, h - 2.0 * t)), ..panel("railSide", di, 2.0 * t, rect(0.0, 0.0, di, 2.0 * t)) });
        panels.push(Panel { at: Some(along(w - 2.0 * t, t, h - 2.0 * t)), ..panel("railSide", di, 2.0 * t, rect(0.0, 0.0, di, 2.0 * t)) });
        panels.push(Panel { at: Some(across(2.0 * t, d - 2.0 * t, h - 2.0 * t)), ..panel("railBack", bw, 2.0 * t, rect(0.0, 0.0, bw, 2.0 * t)) });
        let (lw, ld) = (wi - 2.0 * c, d - t - c);
        let (gl, gh) = (mn(lw * 0.4, 50.0), mn(10.0, ld * 0.15));
        panels.push(Panel { holes: Some(if gl > gh * 1.5 { vec![slot(lw / 2.0, 6.0 + gh / 2.0, gl, gh)] } else { vec![] }), at: Some(flat(t + c, 0.0, hf)), ..panel("slideLid", lw, ld, rect(0.0, 0.0, lw, ld)) });
    }
    if ty == "lantern" {
        let m = mx(8.0, 3.0 * t + 4.0);
        for n in ["front", "back", "left", "right"] {
            let pn = find(&mut panels, n);
            let (ww, wh) = (pn.w - 2.0 * m, pn.h - 2.0 * m);
            if ww > 8.0 && wh > 8.0 {
                pn.holes = Some(vec![arch_window(m, m, ww, wh)]);
            }
        }
        let top = find(&mut panels, "top");
        let vr = mn(top.w, top.h) * 0.15;
        if vr > 4.0 {
            top.holes = Some(vec![circle(top.w / 2.0, top.h / 2.0, vr, 64)]);
        }
    }
    if ty == "coin" {
        let top = find(&mut panels, "top");
        let sl = mn(32.0, top.w - 4.0 * t);
        let sh = 4.0;
        if sl > 2.0 * sh {
            top.holes = Some(vec![slot(top.w / 2.0, top.h / 2.0, sl, sh)]);
        }
        let bot = find(&mut panels, "bottom");
        let hr = mn(25.0, (mn(bot.w, bot.h) - 4.0 * t) / 2.0 - 2.0);
        if hr > 6.0 {
            bot.holes = Some(vec![circle(bot.w / 2.0, bot.h / 2.0, hr, 64)]);
            panels.push(Panel { at: Some(flat(w / 2.0 - hr - 5.0, d / 2.0 - hr - 5.0, -t)), ..panel("plugOuter", 2.0 * hr + 10.0, 2.0 * hr + 10.0, circle(hr + 5.0, hr + 5.0, hr + 5.0, 64)) });
            panels.push(Panel { at: Some(flat(w / 2.0 - hr, d / 2.0 - hr, 0.0)), ..panel("plugInner", 2.0 * hr, 2.0 * hr, circle(hr, hr, hr - 0.2, 64)) });
        }
    }
    if ty == "tissue" {
        let top = find(&mut panels, "top");
        let (sl, sh) = (mn(140.0, top.w * 0.6), mn(30.0, top.h * 0.3));
        if sl > sh * 1.5 && sh > 5.0 {
            top.holes = Some(vec![slot(top.w / 2.0, top.h / 2.0, sl, sh)]);
        }
    }
    if ty == "bird" {
        let fr = find(&mut panels, "front");
        let r = mn(mn(16.0, (fr.w - 6.0 * t) / 2.0 - 2.0), (fr.h - 6.0 * t) / 4.0);
        if r > 5.0 {
            fr.holes = Some(vec![circle(fr.w / 2.0, mn(fr.h * 0.65, fr.h - 3.0 * t - r - 4.0), r, 64)]);
        }
        for n in ["left", "right"] {
            let pn = find(&mut panels, n);
            if pn.h > 8.0 * t + 20.0 {
                pn.holes = Some(vec![circle(pn.w / 2.0, pn.h - 3.0 * t - 6.0, 3.0, 24)]);
            }
        }
        let bot = find(&mut panels, "bottom");
        let m = 3.0 * t + 6.0;
        if bot.w > 2.0 * m + 10.0 && bot.h > 2.0 * m + 10.0 {
            let (bw, bh) = (bot.w, bot.h);
            bot.holes = Some([[m, m], [bw - m, m], [bw - m, bh - m], [m, bh - m]].iter().map(|&[x, y]| circle(x, y, 2.5, 24)).collect());
        }
    }
    if ty == "planter" {
        let bot = find(&mut panels, "bottom");
        let m = 3.0 * t + 6.0;
        let (aw, ah) = (bot.w - 2.0 * m, bot.h - 2.0 * m);
        if aw > 0.0 && ah > 0.0 {
            let nxh = mx(1.0, js_round(aw / 30.0) + 1.0);
            let nyh = mx(1.0, js_round(ah / 30.0) + 1.0);
            let mut holes = vec![];
            let (bw, bh) = (bot.w, bot.h);
            let mut i = 0.0;
            while i < nxh {
                let mut j = 0.0;
                while j < nyh {
                    holes.push(circle(if nxh > 1.0 { m + (aw * i) / (nxh - 1.0) } else { bw / 2.0 }, if nyh > 1.0 { m + (ah * j) / (nyh - 1.0) } else { bh / 2.0 }, 3.0, 24));
                    j += 1.0;
                }
                i += 1.0;
            }
            bot.holes = Some(holes);
        }
    }
    if ty == "scoop" {
        front_notch(find(&mut panels, "front"), t, 25.0);
    }
    let locked = lock_in(o, &ty, w, d, h, t);
    // mit Verschluss hebt man den Deckel an der Lasche an
    if ty == "pulltop" || (swing && locked.is_none()) {
        front_notch(find(&mut panels, "front"), t, 14.0);
    }
    if swing {
        let (a, _, gap, _) = hinge_axis(t);
        let len = d - t - gap;
        let ye = len - a;
        if ye > 2.0 * t {
            panels.push(Panel { at: Some(flat(0.0, 0.0, h - 2.0 * t)), ..hinge_lid_panel(w, len, ye, t, gap, false) });
            ear_holes(&mut panels, &[ye], h, t, o.kerf);
        }
    }
    if ty == "hingeduo" || ty == DUO_RAIL {
        let (a, _, gap, _) = hinge_axis(t);
        let mid = DUO_MID;
        let len = d / 2.0 - mid - t - gap;
        let ye = len - a;
        if ye > 2.0 * t {
            panels.push(Panel { at: Some(Place { o: [0.0, d / 2.0 - mid, h - 2.0 * t], u: EX, v: [0.0, -1.0, 0.0], n: EZ }), ..hinge_lid_panel(w, len, ye, t, gap, locked.is_none()) });
            panels.push(Panel { at: Some(flat(0.0, d / 2.0 + mid, h - 2.0 * t)), ..hinge_lid_panel(w, len, ye, t, gap, locked.is_none()) });
            ear_holes(&mut panels, &[d / 2.0 - mid - ye, d / 2.0 + mid + ye], h, t, o.kerf);
            if let Some(rail) = duo_rail(&ty, d, h, t) {
                let (long, high) = (d - 2.0 * rail, h - 3.0 * t);
                for x in [t, w - 2.0 * t] {
                    panels.push(Panel { at: Some(along(x, rail, t)), ..panel("duoRail", long, high, rect(0.0, 0.0, long, high)) });
                }
            }
        }
    }
    if ty == "dice" {
        let ramps = dice_ramps(&mut panels, t, f);
        panels.extend(ramps);
    }
    match rack_in(o, &ty, w, d, h, t) {
        Some(r) => panels.extend(rack_panels(&r, t)),
        None => panels.extend(insert_panels(o, &ty, w, d, h, t)),
    }
    panels.extend(lift_panels(o, &ty, w, d, h, t));
    panels.extend(crate::boxflat::fill_panels(o, &ty, w, d, h, t));
    add_side_grips(&mut panels, o, &ty, w, d, h, t);
    if let Some(l) = &locked {
        add_lock(&mut panels, l, w, d, t);
    }
    if BASE_KINDS.contains(&ty.as_str()) || ty == DUO_RAIL {
        // Aufhängung: zwei Schlüssellöcher oben in der Rückwand, bei einem und drei Vierteln der Innenbreite
        if let Some(hd) = hang_of(o) {
            for x in hang_xs(&panels, w, d, t, hd) {
                if !slide_ {
                    keyhole(&mut panels, x, [t, h - t], d, t, hd, "back");
                    continue;
                }
                // Schiebedeckel: unter der Deckelnut, und die zweite Platte innen macht dem Schraubenkopf Platz
                let r = (hd + 1.0) / 2.0;
                if !keyhole(&mut panels, x, [t, hf - r + 2.0], d, t, hd, "back") {
                    continue;
                }
                let zs: Vec<f64> = find(&mut panels, "back").holes.as_ref().and_then(|h| h.last()).map_or(vec![], |h| h.iter().map(|q| q.y).collect());
                let (z0, z1) = (zs.iter().cloned().fold(f64::MAX, f64::min) - 0.5, zs.iter().cloned().fold(f64::MIN, f64::max) + r - 1.0);
                if let Some(pn) = panels.iter_mut().find(|p| p.name == "linerBack") {
                    let (lx, lz) = pn.at.map_or((0.0, 0.0), |a| (a.o[0], a.o[2]));
                    pn.holes.get_or_insert_with(Vec::new).push(round_rect(x - r - 0.5 - lx, z0 - lz, x + r + 0.5 - lx, z1 - lz, r, None));
                }
            }
        }
        if ty == "case" {
            case_extras(&mut panels, &with(&ty), w, d, h, t);
        }
        if stack_rim(o, &ty) {
            // Stapelrahmen: zwei flache Rahmen unter dem Boden, 0,5 mm kleiner als die Öffnung der Kiste darunter
            let c = 0.5;
            let (fw, fd) = (w - 2.0 * t - 2.0 * c, d - 2.0 * t - 2.0 * c);
            let b = mn(10.0, mn(fw, fd) / 4.0);
            if b >= 2.0 * t {
                for k in 1..=2 {
                    let mut rim = panel("stackRim", fw, fd, rect(0.0, 0.0, fw, fd));
                    rim.holes = Some(vec![rect(b, b, fw - b, fd - b)]);
                    rim.at = Some(flat(t + c, t + c, -t * k as f64));
                    panels.push(rim);
                }
            }
        }
        let card = card_holder(&panels, o, d, t, div_slots);
        panels.extend(card);
    }
    if ty == "file" || ty == "bin" {
        // Sichtlagerkasten: zwei Schlüssellöcher oben in der hohen Rückwand
        if let Some(hd) = hang_of(o).filter(|_| ty == "bin") {
            let wi = w - 2.0 * t;
            for x in [t + wi / 4.0, w - t - wi / 4.0] {
                keyhole(&mut panels, x, [t, h - t], d, t, hd, "back");
            }
        }
        let card = card_holder(&panels, o, d, t, 0);
        panels.extend(card);
    }
    if BASE_KINDS.contains(&ty.as_str()) || ty == DUO_RAIL {
        // Füße/Sockel: Abflusslöcher des Pflanzkastens, die näher als eine Brettstärke an ein Zapfenloch kämen, fallen weg
        let before = panels.iter().find(|p| p.name == "bottom").and_then(|p| p.holes.as_ref()).map_or(0, Vec::len);
        let base = base_under(&mut panels, o, w, d, t, "bottom");
        if !base.is_empty() {
            let bot = find(&mut panels, "bottom");
            if let Some(hs) = bot.holes.as_mut() {
                let bb = |h: &Vec<Pt2>| h.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
                let tabs: Vec<[f64; 4]> = hs[before..].iter().map(bb).collect();
                let near = |a: [f64; 4]| tabs.iter().any(|b| a[0] < b[2] + t && b[0] < a[2] + t && a[1] < b[3] + t && b[1] < a[3] + t);
                let mut k = 0;
                hs.retain(|h| {
                    k += 1;
                    k > before || !near(bb(h))
                });
            }
        }
        panels.extend(base);
    }
    if ty == "lidbox" || ty == "traylid" || ty == "pulltop" {
        let c = 0.2;
        panels.push(Panel { at: Some(flat(0.0, 0.0, h)), ..panel("lidOuter", w, d, rect(0.0, 0.0, w, d)) });
        panels.push(Panel { at: Some(flat(t + c, t + c, h - t)), ..panel("lidInner", wi - 2.0 * c, di - 2.0 * c, rect(0.0, 0.0, wi - 2.0 * c, di - 2.0 * c)) });
    }
    add_window(&mut panels, o, &ty, t);
    if ty == "lidbox" || ty == "traylid" || ty == "pulltop" {
        add_lid_grip(&mut panels, o, t);
    }
    panels
}

/// Luft um den Schiebedeckel
const SLIDE_AIR: f64 = 0.3;

/// Kisten, die ein Sichtfenster im Deckel bekommen können (beim Baukasten der Aufsatz mit so einem Deckel)
pub const WINDOW_KINDS: [&str; 7] = ["closed", "lidbox", "traylid", "pulltop", "hingetop", "jewel", "slide"];

/// Sichtfenster: Öffnung x0 … x1, y0 … y1 im Deckel (vorne ist y = 0), Eckenradius und wie weit die Scheibe den Rand überdeckt
struct Win {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    r: f64,
    lip: f64,
}

/// Maße des Sichtfensters in einem Deckel W × D, wenn es passt. `used`: so weit reichen vorne schon Löcher in den Deckel
/// (Griffschlitz des Schiebedeckels, Zapfen des Verschlusses); Fenster und Scheibe bleiben dahinter
fn window_plan(o: &BoxOptions, ty: &str, w: f64, d: f64, t: f64, used: f64) -> Option<Win> {
    let rim = o.window.filter(|v| v.is_finite() && *v > 0.0)?;
    if !WINDOW_KINDS.contains(&ty) {
        return None;
    }
    let keep = o.window_text.filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.0);
    let ([x0, y0, x1, y1], lip) = match ty {
        "hingetop" | "jewel" => {
            // Klappdeckel: die Scheibe klebt unten. 1 mm Luft zu Front und Seiten; beim Aufklappen schwenkt ihre
            // Vorderkante erst ein wenig nach vorne. Hinten endet sie vor der Achse, dahinter geht der Deckel in die Kiste
            let (a, _, gap, wd) = hinge_axis(t);
            let ye = d - a;
            let swing = hypot2(ye - t, 1.5 * t) - (ye - t);
            let lip = mn(4.0, mn(rim + gap - 1.0, rim - t - 1.0 - swing));
            let front = if used > 0.0 { mx(rim, used + mx(5.0, t + 1.0)) } else { rim };
            ([t + gap + rim, front + keep, w - t - gap - rim, mn(d - rim, ye - wd / 2.0 - 1.0 - lip)], lip)
        }
        "slide" => {
            // Schiebedeckel: unten liefe die Scheibe gegen die Front, deshalb klebt sie oben zwischen den Führungsleisten
            // (1 mm Luft). Der Rand zählt ab der Leiste; vorne bleibt der Griffschlitz frei
            let (side, back) = (t - SLIDE_AIR, d - t + SLIDE_AIR);
            let lip = mn(4.0, rim - 1.0);
            ([side + rim, mx(rim, used + 3.0 + lip) + keep, w - side - rim, back - rim], lip)
        }
        // Die Scheibe reicht bis 4 mm unter den Rand. Beim festen Deckel bleibt 1 mm Luft zur Wand, bei zwei Deckelplatten
        // von der Innenplatte ringsum mindestens 3 mm
        _ => ([rim, rim + keep, w - rim, d - rim], mn(4.0, rim - t - if ty == "closed" { 1.0 } else { 3.4 })),
    };
    if lip < 2.0 || x1 - x0 < 10.0 || y1 - y0 < 10.0 {
        return None;
    }
    // runde Ecken: schöner, und der Fräser kommt hinein
    let r = mx(3.0, o.tool.unwrap_or(0.0) / 2.0 + 0.5);
    Some(Win { x0, y0, x1, y1, r, lip })
}

/// Sichtfenster: Loch im Deckel, darunter die Scheibe – beim festen Deckel und beim Klappdeckel von unten angeklebt, beim
/// Schiebedeckel von oben, bei zwei Deckelplatten in einer Aussparung der Innenplatte (0,2 mm Luft ringsum)
fn add_window(panels: &mut Vec<Panel>, o: &BoxOptions, ty: &str, t: f64) {
    let lid = match ty {
        "closed" => "top",
        "hingetop" | "jewel" => "hingeLid",
        "slide" => "slideLid",
        _ => "lidOuter",
    };
    let Some(li) = panels.iter().position(|p| p.name == lid) else { return };
    let (lw, ld) = (panels[li].w, panels[li].h);
    let Some(at) = panels[li].at else { return };
    let used = if matches!(lid, "hingeLid" | "slideLid") { panels[li].holes.iter().flatten().flatten().fold(0.0, |m, q| mx(m, q.y)) } else { 0.0 };
    let Some(wn) = window_plan(o, ty, lw, ld, t, used) else { return };
    panels[li].holes.get_or_insert_with(Vec::new).push(round_rect(wn.x0, wn.y0, wn.x1, wn.y1, wn.r, None));
    let (px0, py0, px1, py1) = (wn.x0 - wn.lip, wn.y0 - wn.lip, wn.x1 + wn.lip, wn.y1 + wn.lip);
    let pr = wn.r + wn.lip;
    if lid == "lidOuter" {
        let c = 0.2;
        let Some(inner) = panels.iter_mut().find(|p| p.name == "lidInner") else { return };
        let Some(ia) = inner.at else { return };
        let (dx, dy) = (ia.o[0] - at.o[0], ia.o[1] - at.o[1]);
        inner.holes.get_or_insert_with(Vec::new).push(round_rect(px0 - c - dx, py0 - c - dy, px1 + c - dx, py1 + c - dy, pr + c, None));
    }
    let (pw, pd) = (px1 - px0, py1 - py0);
    panels.push(Panel { at: Some(flat(at.o[0] + px0, at.o[1] + py0, at.o[2] + if ty == "slide" { t } else { -t })), ..panel("windowPane", pw, pd, round_rect(0.0, 0.0, pw, pd, pr, None)) });
}

/// Bügelgriff, liegend gezeichnet: unten zwei Zapfen (y 0 … t), darüber die Beine (Breite `leg`) und der Steg (Höhe
/// `top`), zusammen `hh` hoch. Dazu die Stellen der Zapfen
fn bow(l: f64, leg: f64, hh: f64, top: f64, t: f64) -> (Vec<Pt2>, [[f64; 2]; 2]) {
    let tl = leg * 0.6;
    let (ta, tb) = (leg / 2.0 - tl / 2.0, leg / 2.0 + tl / 2.0);
    let (sa, sb) = (l - leg / 2.0 - tl / 2.0, l - leg / 2.0 + tl / 2.0);
    let r = mn(6.0, (hh - top) / 2.0);
    let mut pts = vec![p(0.0, t), p(ta, t), p(ta, 0.0), p(tb, 0.0), p(tb, t), p(leg, t), p(leg, t + hh - top), p(l - leg, t + hh - top), p(l - leg, t), p(sa, t), p(sa, 0.0), p(sb, 0.0), p(sb, t), p(l, t)];
    // obere Ecken rund
    for (cx, a0) in [(l - r, 0.0), (r, PI / 2.0)] {
        for k in 0..=8 {
            let a = a0 + PI / 2.0 * k as f64 / 8.0;
            pts.push(p(cx + r * cos(a), t + hh - r + r * sin(a)));
        }
    }
    (pts, [[ta, tb], [sa, sb]])
}

/// Kisten, die Tragegriffe an den Seiten bekommen können
pub const SIDE_GRIP_KINDS: [&str; 11] = ["closed", "open", "lidbox", "pulltop", "slide", "hingetop", "chest", "hingeduo", "tray", "traylid", "jewel"];

/// freie Höhe über dem Boden bei Kisten mit festen Trennwänden (in die kommt kein loser Einsatz)
fn div_room(ty: &str, h: f64, t: f64) -> Option<f64> {
    Some(match ty {
        "tray" => h - t,
        "traylid" => h - 2.0 * t,
        "jewel" | "hingeduo" => h - 3.0 * t - hinge_axis(t).0,
        _ => return None,
    })
}
/// feste Trennwände, die innen an die Seitenwände stoßen: ihre Mitten in der Tiefe (von der Vorderseite der Kiste aus)
fn div_rows(o: &BoxOptions, ty: &str, d: f64, t: f64) -> Vec<f64> {
    if ty == "hingeduo" {
        return vec![d / 2.0];
    }
    if !CELL_KINDS.contains(&ty) {
        return vec![];
    }
    let Some(pl) = cell_plan(&BoxOptions { kind: Some(ty.into()), ..o.clone() }) else { return vec![] };
    pl.ys.iter().zip(&pl.walls.h).filter(|(_, h)| h.first() == Some(&true) || h.last() == Some(&true)).map(|(y, _)| t + y).collect()
}
/// Höhe der festen Trennwände (und der Zapfen: von, bis über dem Boden der Kiste)
fn div_height(ty: &str, h: f64, t: f64) -> f64 {
    match ty {
        "traylid" => h - 2.0 * t,
        "hingeduo" => h - 3.0 * t,
        "jewel" => h - 2.5 * t - hinge_axis(t).1 - 1.0,
        _ => h - t,
    }
}
fn div_tabs(hd: f64, t: f64) -> (f64, f64) {
    let tab = mx(t, hd / 3.0);
    (t + (hd - tab) / 2.0, t + (hd + tab) / 2.0)
}
/// so hoch dürfen die Trennwände werden, wenn hinter den Grifflöchern eine steht (None: keine im Weg)
fn div_below(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Option<f64> {
    if !CELL_KINDS.contains(&ty) {
        return None;
    }
    let Some(SideGrip::Hole { len, z0, .. }) = side_grip_in(o, ty, w, d, h, t) else { return None };
    let hit = div_rows(o, ty, d, t).iter().any(|y| (y - d / 2.0).abs() < len / 2.0 + t / 2.0 + DIV_CLEAR - 1e-6);
    hit.then_some(z0 - t - 1.5)
}
/// sind die festen Trennwände niedriger, weil hinter den Grifflöchern sonst eine stünde? (Hinweis im Fenster)
pub fn divs_lowered(o: &BoxOptions) -> bool {
    let (w, d, h) = outer_size(o);
    div_below(o, &type_of(o), w, d, h, mx(0.1, o.t)).is_some()
}
/// Abstand zwischen einer Trennwand und dem Griffloch daneben (mm)
const DIV_CLEAR: f64 = 4.0;

/// Tragegriff an einer Seitenwand (in der Mitte der Tiefe)
#[derive(Clone, Debug, PartialEq)]
pub enum SideGrip {
    /// Griffloch: Länge, Höhe und Unterkante über dem Boden der Kiste
    Hole { len: f64, h: f64, z0: f64 },
    /// Bügel: Länge, Beinbreite, wie weit er heraussteht, Stegbreite, Platten übereinander und Unterkante
    Bar { len: f64, leg: f64, out: f64, top: f64, n: usize, z0: f64 },
}

/// Maße der Tragegriffe; None: keine gewählt oder kein Platz
pub fn side_grip_plan(o: &BoxOptions) -> Option<SideGrip> {
    let b = room_box(o).filter(|_| type_of(o) == "kitflat" || SIDE_GRIP_KINDS.contains(&type_of(o).as_str()))?;
    let (w, d, h) = outer_size(&b);
    side_grip_in(&b, &type_of(&b), w, d, h, mx(0.1, o.t))
}

fn side_grip_in(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Option<SideGrip> {
    let kind = o.side_grip.as_deref().filter(|_| ty == DUO_RAIL || SIDE_GRIP_KINDS.contains(&ty))?;
    // so weit reicht der freie Raum innen nach oben (unter Deckel, Leisten und Rahmen)
    let up = t + free_height(o, ty, w, d, h, t).or_else(|| div_room(ty, h, t))?;
    // zwei Klappdeckel auf Leisten: das Griffloch geht auch durch die Leiste und bleibt weg von ihren Enden
    let rail = duo_rail(ty, d, h, t).map_or(0.0, |y| y + 6.0);
    let wide = d - 2.0 * mx(o.side_free.unwrap_or(0.0), mx(t + 10.0, if kind == "hole" { rail } else { 0.0 }));
    let rows = div_rows(o, ty, d, t);
    let hd = div_height(ty, h, t);
    match kind {
        "hole" => {
            // ein Tablett liegt direkt dahinter – da kommt keine Hand hinein
            if lift_in(o, ty, w, d, h, t).is_some() {
                return None;
            }
            let z1 = mn(h - mx(10.0, 2.0 * t + 4.0), up - 2.0);
            let hg = mn(28.0, z1 - 2.0 * t - 10.0);
            let len = mn(95.0, wide);
            // am liebsten zwischen zwei Trennwänden; sonst werden sie niedriger, aber höchstens um die Hälfte
            let free = rows.iter().map(|y| 2.0 * ((y - d / 2.0).abs() - t / 2.0 - DIV_CLEAR)).fold(f64::MAX, f64::min);
            let len = if free >= 60.0 {
                mn(len, free)
            } else if ty != "hingeduo" && z1 - hg - t - 1.5 >= mx(hd / 2.0, 4.0 * t) {
                len
            } else {
                return None;
            };
            (len >= 60.0 && hg >= 20.0).then_some(SideGrip::Hole { len, h: hg, z0: z1 - hg })
        }
        "bar" => {
            // dünnes Holz: mehrere Platten aufeinander, zusammen mindestens 6 mm
            let n = mn(4.0, mx(1.0, (6.0 / t - 1e-9).ceil())) as usize;
            let leg = mx(14.0, 2.0 * t);
            let len = mn(85.0 + 2.0 * leg, wide);
            let thick = n as f64 * t;
            let z1 = mn(h - mx(12.0, 2.0 * t + 4.0), up - 2.0);
            let z0 = z1 - thick;
            // die Zapfen des Bügels und die der Trennwände brauchen Holz dazwischen: sonst wird der Bügel etwas kürzer oder länger
            let web = mx(3.0, t);
            let (ta, tb) = div_tabs(hd, t);
            let clear = |len: f64| {
                let y0 = (d - len) / 2.0;
                ta - web > z1 || tb + web < z0 || bow(len, leg, 36.0, 10.0, t).1.iter().all(|[a, b]| rows.iter().all(|y| y - t / 2.0 - web >= y0 + b || y + t / 2.0 + web <= y0 + a))
            };
            let len = (0..=80).flat_map(|k| [len - k as f64, len + k as f64]).find(|l| *l - 2.0 * leg >= 55.0 && *l <= wide && clear(*l))?;
            (z0 >= 2.0 * t + 6.0).then_some(SideGrip::Bar { len, leg, out: 36.0, top: 10.0, n, z0 })
        }
        _ => None,
    }
}

/// Tragegriffe in bzw. an die beiden Seitenwände
fn add_side_grips(panels: &mut Vec<Panel>, o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) {
    match side_grip_in(o, ty, w, d, h, t) {
        Some(SideGrip::Hole { len, h: hg, z0 }) => {
            for n in ["left", "right"] {
                find(panels, n).holes.get_or_insert_with(Vec::new).push(slot(d / 2.0, z0 + hg / 2.0, len, hg));
            }
            // Schiebedeckel: innen liegt an jeder Seite noch eine Platte, das Loch geht auch dort hindurch (ebenso durch die
            // Auflagen der beiden Klappdeckel)
            for pn in panels.iter_mut().filter(|p| p.name == "linerSide" || p.name == "duoRail") {
                let Some(at) = pn.at else { continue };
                let hl = slot(d / 2.0, z0 + hg / 2.0, len, hg).iter().map(|q| local(&at, [at.o[0], q.x, q.y])).map(|(x, y, _)| p(x, y)).collect();
                pn.holes.get_or_insert_with(Vec::new).push(hl);
            }
        }
        Some(SideGrip::Bar { len, leg, out, top, n, z0 }) => {
            let (pts, tabs) = bow(len, leg, out, top, t);
            let y0 = (d - len) / 2.0;
            for (name, x, v) in [("left", t, [-1.0, 0.0, 0.0]), ("right", w - t, EX)] {
                find(panels, name).holes.get_or_insert_with(Vec::new).extend(tabs.map(|[a, b]| rect(y0 + a, z0, y0 + b, z0 + n as f64 * t)));
                for k in 0..n {
                    let at = Place { o: [x, y0, z0 + k as f64 * t], u: EY, v, n: EZ };
                    panels.push(Panel { at: Some(at), ..panel("sideHandle", len, t + out, pts.clone()) });
                }
            }
        }
        None => {}
    }
}

/// Griff auf dem abnehmbaren Deckel (Platten lidOuter + lidInner, beide mittig): Griffloch durch beide Platten oder ein
/// Bügel quer zur Breite, der mit zwei Zapfen in Schlitzen der Deckelplatte steckt (die Innenplatte darunter deckt sie ab)
fn add_lid_grip(panels: &mut Vec<Panel>, o: &BoxOptions, t: f64) {
    let grip = o.lid_grip.as_deref().unwrap_or("none");
    // mit Sichtfenster ist in der Mitte kein Platz für einen Griff
    if panels.iter().any(|p| p.name == "windowPane") {
        return;
    }
    let Some(oi) = panels.iter().position(|p| p.name == "lidOuter") else { return };
    let (lw, ld) = (panels[oi].w, panels[oi].h);
    let Some(at) = panels[oi].at else { return };
    match grip {
        "hole" => {
            let r = mn(12.0, mn(lw, ld) / 6.0);
            if r < 6.0 {
                return;
            }
            for pn in panels.iter_mut().filter(|p| p.name == "lidOuter" || p.name == "lidInner") {
                // beim Spender liegt die Innenplatte nicht mittig: das Loch kommt trotzdem genau unter das der Deckelplatte
                let off = |k: usize, c: f64, half: f64| match pn.at {
                    Some(a) if (at.o[k] + half - a.o[k] - c).abs() > 1e-6 => at.o[k] + half - a.o[k],
                    _ => c,
                };
                let (cx, cy) = (off(0, pn.w / 2.0, lw / 2.0), off(1, pn.h / 2.0, ld / 2.0));
                pn.holes.get_or_insert_with(Vec::new).push(circle(cx, cy, r, 48));
            }
        }
        "bar" => {
            // Bügel: Länge 35 % der Breite (40 … 100 mm), Beine mit Zapfen, Öffnung für die Finger darunter
            let l = mn(mn(100.0, lw - 8.0 * t), mx(40.0, lw * 0.35));
            let leg = mx(2.0 * t, 10.0);
            let hh = mx(22.0, 4.0 * t + 12.0);
            let top = mx(2.0 * t, 8.0);
            if l < 2.0 * leg + 20.0 || ld < 6.0 * t {
                return;
            }
            let (pts, [[ta, tb], [sa, sb]]) = bow(l, leg, hh, top, t);
            let x0 = (lw - l) / 2.0;
            let y0 = ld / 2.0 - t / 2.0;
            panels[oi].holes.get_or_insert_with(Vec::new).extend([rect(x0 + ta, y0, x0 + tb, y0 + t), rect(x0 + sa, y0, x0 + sb, y0 + t)]);
            panels.push(Panel { at: Some(across(at.o[0] + x0, at.o[1] + y0, at.o[2])), ..panel("lidHandle", l, t + hh, pts) });
        }
        _ => {}
    }
}

/// Kisten mit einem Verschluss: vorne, beim Doppel-Klappdeckel oben in der Mitte zwischen den beiden Deckeln
pub const LOCK_KINDS: [&str; 4] = ["hingetop", "chest", "jewel", "hingeduo"];
/// halbe Fuge zwischen den beiden Klappdeckeln
const DUO_MID: f64 = 0.25;
/// halbe Luft zwischen den beiden Laschen
const LOCK_AIR: f64 = 0.25;

/// Verschluss: zwei Laschen vorne in der Mitte, eine an der Front, eine am Deckel. Geschlossen stehen sie nebeneinander,
/// durch beide Löcher geht ein Schloss oder ein Stift. Beim Doppel-Klappdeckel (`duo`) steht auf jedem Deckel eine
pub struct Lock {
    /// Fuge zwischen Kiste und Deckel = Höhe der Löcher (zwei Klappdeckel: Mitte der Löcher über den Deckeln)
    z: f64,
    /// Loch-Radius, Abstand der Lochmitte von der Front, Radius der Rundung außen
    r: f64,
    y: f64,
    round: f64,
    /// Zapfen in der Front und im Deckel: Abstand von der Kante und Länge
    base: [f64; 2],
    lid: [f64; 2],
    chest: bool,
    pub duo: bool,
    /// Breite des mitgeschnittenen Stifts, wenn einer ins Loch passt
    pub pin: Option<f64>,
}

/// wie weit der Verschluss vorne heraussteht, bei zwei Klappdeckeln oben (mm)
pub fn lock_out(l: &Lock) -> f64 {
    if l.duo { 2.0 * l.round + 0.5 } else { l.y + l.round }
}

/// Verschluss, wenn einer gewählt ist und passt
pub fn lock_plan(o: &BoxOptions) -> Option<Lock> {
    let t = mx(0.1, o.t);
    if type_of(o) == "kitflat" {
        return room_box(o).and_then(|b| lock_plan(&b));
    }
    let (w, d, h) = outer_size(o);
    lock_in(o, &type_of(o), w, d, h, t)
}
/// `ty` „open“ mit `side_free` ist das Unterteil der Schatzkiste
fn lock_in(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Option<Lock> {
    let dia = o.lock.filter(|v| v.is_finite() && *v >= 3.0)?.min(12.0);
    let chest = ty == "chest" || (ty == "open" && o.side_free.is_some());
    let be = mx(4.0, t);
    let r = (dia + 1.0) / 2.0;
    let dp = dia + 0.6;
    let width = if dp > t { (dp * dp - t * t).sqrt() } else { 0.0 };
    let pin = (width >= 2.5).then_some(width);
    if ty == "hingeduo" || ty == DUO_RAIL {
        // auf jedem Deckel eine Lasche, beide greifen über die Fuge in der Mitte, das Loch genau darüber
        let len = d / 2.0 - DUO_MID - t - hinge_axis(t).2;
        let round = r + be;
        // der Zapfen sitzt hinter der Aussparung für die Lasche des anderen Deckels
        let e = round + 0.5 + be;
        let lid = mn(14.0, len * 0.7 - e);
        return (lid >= 5.0 && w >= 40.0 && len >= round + 6.0 * t).then_some(Lock { z: h - t + round + 0.5, r, y: -d / 2.0, round, base: [e, lid], lid: [e, lid], chest: false, duo: true, pin });
    }
    if !chest && ty != "hingetop" && ty != "jewel" {
        return None;
    }
    let (z, e, room) = if chest {
        // im geraden Stück des Streifens, vor den Biegeschnitten
        let c = chest_dims(&BoxOptions { kind: Some("chest".into()), ..o.clone() });
        let c = if ty == "chest" { c } else { chest_dims(&BoxOptions { kind: Some("chest".into()), inner: false, w, d, h: o.lid_top?, ..o.clone() }) };
        if c.rise < 2.0 * t || d < 2.0 * c.knuckle + 4.0 * t {
            return None;
        }
        let e = mx(3.0, t);
        (c.hb, e, c.rim - mn(t, c.rim - 2.0 * c.knuckle) - 1.0 - e)
    } else {
        (h - 2.0 * t, mx(4.0, t), (d - t) / 3.0)
    };
    let mut base = mn(14.0, z - 2.0 * t - be - 4.0);
    if ty == "jewel" {
        // steckt innen eine Trennwand mit ihrem Zapfen an derselben Stelle der Front, endet die Lasche darüber
        let near = cell_plan(&BoxOptions { kind: Some(ty.into()), ..o.clone() }).is_some_and(|c| c.xs.iter().zip(&c.walls.v).any(|(x, v)| v.first() == Some(&true) && (t + x - w / 2.0).abs() < 1.5 * t + LOCK_AIR + mx(3.0, t)));
        if near {
            let hd = div_below(o, ty, w, d, h, t).unwrap_or(div_height(ty, h, t));
            base = mn(base, z - be - div_tabs(hd, t).1 - mx(3.0, t));
        }
    }
    let lid = mn(14.0, room);
    (base >= 5.0 && lid >= 5.0 && w >= 40.0).then_some(Lock { z, r, y: 4.0 + r, round: r + mx(4.0, t), base: [be, base], lid: [e, lid], chest, duo: false, pin })
}

/// Umriss der Lasche an der Front in Welt-Koordinaten (y, z): Zapfen in der Wand, oben und außen rund um das Loch
fn lock_ear(l: &Lock, [e, len]: [f64; 2], t: f64) -> Vec<Pt2> {
    let z = l.z;
    let mut v = vec![p(0.0, z - e - len - 2.0), p(0.0, z - e - len), p(t, z - e - len), p(t, z - e), p(0.0, z - e), p(0.0, z - 0.5), p(-0.5, z - 0.5), p(-0.5, z + l.round)];
    v.extend((0..=24).map(|k| PI / 2.0 + 0.75 * PI * k as f64 / 24.0).map(|a| p(-l.y + l.round * cos(a), z + l.round * sin(a))));
    v
}
/// Lasche am Klappdeckel: liegt auf dem Deckel, steckt dort mit einem Zapfen und greift vorne über die Kante nach unten
fn lock_hook(l: &Lock, t: f64) -> Vec<Pt2> {
    let ([e, len], z, top) = (l.lid, l.z, l.z + t);
    let hh = mx(8.0, 2.0 * t);
    let out = l.y + l.round;
    let mut v = vec![p(-0.5, z - l.round), p(-0.5, top), p(e, top), p(e, z), p(e + len, z), p(e + len, top), p(e + len + 2.0, top), p(e + len + 2.0, top + 3.0), p(e + len - 3.0, top + hh), p(6.0 - out, top + hh), p(-out, top + hh - 6.0)];
    v.extend((0..=16).map(|k| PI + 0.5 * PI * k as f64 / 16.0).map(|a| p(-l.y + l.round * cos(a), z + l.round * sin(a))));
    v
}
/// Lasche auf einem der beiden Klappdeckel in (y, z): `s` = −1 steht auf dem vorderen, 1 auf dem hinteren. Der Zapfen steckt
/// im eigenen Deckel, das Loch sitzt über der Fuge, und zum anderen Deckel bleibt ein halber Millimeter Luft
fn lock_duo(l: &Lock, s: f64, t: f64) -> Vec<Pt2> {
    let ([e, len], c, r) = (l.lid, l.z, l.round);
    let top = c - r - 0.5;
    let back = DUO_MID + e + len + 2.0;
    // vom Bogen über dem Loch gerade hinunter zum Ende
    let end = p(back, top + 3.0);
    let (dy, dz) = (end.x, end.y - c);
    let far = hypot2(dy, dz);
    let a = dz.atan2(dy) + (r / far).acos();
    let mut v = vec![p(0.0, c - r), p(DUO_MID, c - r), p(DUO_MID, top), p(DUO_MID + e, top), p(DUO_MID + e, top - t), p(DUO_MID + e + len, top - t), p(DUO_MID + e + len, top), p(back, top), end];
    v.extend((0..=32).map(|k| a + (1.5 * PI - a) * k as f64 / 32.0).map(|a| p(r * cos(a), c + r * sin(a))));
    v.pop();
    let mut v: Vec<Pt2> = v.into_iter().map(|q| p(-l.y + s * q.x, q.y)).collect();
    if s < 0.0 {
        v.reverse();
    }
    v
}
/// Platte senkrecht zur Breite bei `x` aus einem Umriss in Welt-Koordinaten (y, z), mit dem Loch
fn lock_panel(name: &str, x: f64, pts: Vec<Pt2>, l: &Lock) -> Panel {
    let lo = pts.iter().fold([f64::MAX; 2], |a, q| [mn(a[0], q.x), mn(a[1], q.y)]);
    let hi = pts.iter().fold([f64::MIN; 2], |a, q| [mx(a[0], q.x), mx(a[1], q.y)]);
    let at = Place { o: [x, lo[0], lo[1]], u: EY, v: EZ, n: EX };
    let own = pts.iter().map(|q| p(q.x - lo[0], q.y - lo[1])).collect();
    Panel { holes: Some(vec![circle(-l.y - lo[0], l.z - lo[1], l.r, 32)]), at: Some(at), ..panel(name, hi[0] - lo[0], hi[1] - lo[1], own) }
}
/// Lasche an der Front, Stift und beim Klappdeckel die Lasche am Deckel
fn add_lock(panels: &mut Vec<Panel>, l: &Lock, w: f64, d: f64, t: f64) {
    let (xa, xb) = (w / 2.0 - LOCK_AIR - t, w / 2.0 + LOCK_AIR);
    if l.duo {
        // zwei Klappdeckel: jeder bekommt eine Lasche (der vordere links, der hintere rechts daneben)
        for (s, x) in [(-1.0, xa), (1.0, xb)] {
            let Some(lid) = panels.iter_mut().find(|q| q.name == "hingeLid" && q.at.is_some_and(|a| (a.o[1] - d / 2.0) * s > 0.0)) else { return };
            lid.holes.get_or_insert_with(Vec::new).push(rect(x, l.lid[0], x + t, l.lid[0] + l.lid[1]));
            // Aussparung an der freien Kante unter der Lasche des anderen Deckels: sonst ginge keiner allein auf
            let (a, b, y) = (xa + xb - x - LOCK_AIR, xa + xb - x + t + LOCK_AIR, l.round + 0.5);
            let edge = lid.pts.iter().position(|q| q.y.abs() < 1e-9 && q.x < a).map_or(0, |i| i + 1);
            lid.pts.splice(edge..edge, [p(a, 0.0), p(a, y), p(b, y), p(b, 0.0)]);
            panels.push(lock_panel("lockLid", x, lock_duo(l, s, t), l));
        }
    } else {
        let z1 = l.z - l.base[0];
        let fr = find(panels, "front");
        fr.holes.get_or_insert_with(Vec::new).push(rect(xa, z1 - l.base[1], xa + t, z1));
        panels.push(lock_panel("lockBase", xa, lock_ear(l, l.base, t), l));
    }
    if !l.chest && !l.duo {
        if let Some(lid) = panels.iter_mut().find(|q| q.name == "hingeLid") {
            lid.holes.get_or_insert_with(Vec::new).push(rect(xb, l.lid[0], xb + t, l.lid[0] + l.lid[1]));
            panels.push(lock_panel("lockLid", xb, lock_hook(l, t), l));
        }
    }
    if let Some(wd) = l.pin {
        let (head, hw) = (10.0, l.r + 2.5);
        let len = 2.0 * (t + LOCK_AIR) + 8.0;
        let c = (wd / 2.0 - 1.0).max(0.5);
        let pts = vec![p(0.0, 0.0), p(head, 0.0), p(head, hw - wd / 2.0), p(head + len - 2.0, hw - wd / 2.0), p(head + len, hw - c), p(head + len, hw + c), p(head + len - 2.0, hw + wd / 2.0), p(head, hw + wd / 2.0), p(head, 2.0 * hw), p(0.0, 2.0 * hw)];
        panels.push(Panel { at: Some(flat(xa - head, -l.y - hw, l.z - t / 2.0)), ..panel("lockPin", head + len, 2.0 * hw, pts) });
    }
}

/// Kiste mit zwei Klappdeckeln (vorne und hinten), die in der Mitte statt auf einer Trennwand auf zwei Leisten an den Seiten
/// aufliegen – so bleibt innen Platz für eigene Fächer. Nur innen benutzt (Deckel „duo“ der Baukästen)
pub(crate) const DUO_RAIL: &str = "duorail";
/// so weit beginnt die Auflage der beiden Deckel hinter der Vorderwand: hinter dem Stück, das beim Öffnen in die Kiste schwenkt
fn duo_rail(ty: &str, d: f64, h: f64, t: f64) -> Option<f64> {
    let (a, _, gap, _) = hinge_axis(t);
    let y0 = 2.0 * t + gap + a + 1.0;
    (ty == DUO_RAIL && d - 2.0 * y0 >= 3.0 * t && h > 5.0 * t).then_some(y0)
}

/// Doppel-Klappdeckel: steht die Trennwand in der Mitte nicht? Auf Wunsch, oder weil dort ein Einsatz, ein Tablett oder ein
/// Griffloch ist. Ist die Kiste für die Leisten an den Seiten zu klein, bleibt die Wand
pub fn duo_open(o: &BoxOptions) -> bool {
    let (_, d, h) = outer_size(o);
    type_of(o) == "hingeduo"
        && (o.duo_open == Some(true) || ins_parts(o) != (1, 1) || o.rack.is_some() || o.lift.is_some() || o.side_grip.as_deref() == Some("hole"))
        && duo_rail(DUO_RAIL, d, h, mx(0.1, o.t)).is_some()
}

/// Kisten, in die ein loser Einsatz passt, und die Höhe über dem Boden bis unter den Deckel. Nicht bei Kisten mit
/// eigenen Wänden innen
pub fn insert_room(ty: &str, h: f64, t: f64) -> Option<f64> {
    Some(match ty {
        "closed" | "lidbox" | "pulltop" => h - 2.0 * t,
        "open" => h - t,
        // Klappdeckel: so viel niedriger, wie das Stück hinter dem Zapfen beim Öffnen in die Kiste schwenkt
        "hingetop" | DUO_RAIL => h - 3.0 * t - hinge_axis(t).0,
        // der Schiebedeckel läuft über die niedrigere Front
        "slide" => h - 4.0 * t - 0.3,
        _ => return None,
    })
}

/// wie `insert_room`, aber ohne das, was oben hereinragt
fn free_height(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Option<f64> {
    let room = insert_room(ty, h, t)?;
    // gestapelt: der Rahmen der Kiste darüber reicht 2 t tief herein
    let room = if stack_rim(o, ty) { room - 2.0 * t - 0.5 } else { room };
    // fester Deckel mit Sichtfenster: die Scheibe hängt eine Brettstärke tief unter dem Deckel
    Some(if ty == "closed" && window_plan(o, ty, w, d, t, 0.0).is_some() { room - t } else { room })
}

/// die Kiste, in der Einsatz und Tablett stehen: bei der Schatzkiste ihr Unterteil, beim Baukasten der Aufsatz (None:
/// keiner gewählt), sonst die Kiste selbst
pub(crate) fn room_box(o: &BoxOptions) -> Option<BoxOptions> {
    let (w, d, _) = outer_size(o);
    match type_of(o).as_str() {
        "chest" => Some(BoxOptions { kind: Some("open".into()), inner: false, w, d, h: chest_dims(o).hb, side_free: Some(cheek_w(chest_dims(o).knuckle, d) + 3.0), ..o.clone() }),
        "kit" => top_box(o, w, d),
        "kitflat" => crate::boxflat::flat_upper(o),
        "hingeduo" if duo_open(o) => Some(BoxOptions { kind: Some(DUO_RAIL.into()), ..o.clone() }),
        _ => Some(o.clone()),
    }
}

// ------------------------------------------------------------------ Tablett zum Herausnehmen (zweite Etage)

/// Kisten, in die ein Tablett zum Herausnehmen passt: oben offen oder mit einem Deckel, der den Weg frei macht. Nicht die
/// Kiste mit festem Deckel und nicht der Schiebedeckel (dessen Leisten machen die Öffnung enger)
pub const LIFT_KINDS: [&str; 5] = ["open", "lidbox", "pulltop", "hingetop", DUO_RAIL];
/// ganz, halb (hinten; verschiebbar) oder zwei halbe hintereinander
pub const LIFT_SIZES: [&str; 3] = ["full", "half", "two"];
/// so viel bleibt unter dem Tablett mindestens frei (mm)
const LIFT_UNDER: f64 = 10.0;

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LiftOpts {
    /// eins von `LIFT_SIZES`
    pub size: String,
    /// Außenhöhe (mm); ist die Kiste zu niedrig dafür, wird es flacher
    pub h: f64,
    /// Fächer nebeneinander und hintereinander, je Tablett
    pub cols: f64,
    pub rows: f64,
    /// Griffloch in der mittleren Trennwand
    pub grip: bool,
}
impl Default for LiftOpts {
    fn default() -> Self {
        LiftOpts { size: "full".into(), h: 30.0, cols: 3.0, rows: 2.0, grip: true }
    }
}

/// Grifflöcher: in diesen Wänden (`across` = quer, sonst nach hinten) in diesen Fächern, Länge und Höhe
#[derive(Clone, Debug, PartialEq)]
pub struct LiftGrip {
    pub across: bool,
    pub walls: Vec<usize>,
    pub cells: Vec<usize>,
    pub len: f64,
    pub h: f64,
}

/// Maße des Tabletts
#[derive(Clone, Debug, PartialEq)]
pub struct LiftPlan {
    /// Außenmaße eines Tabletts
    pub w: f64,
    pub d: f64,
    pub h: f64,
    /// freie Höhe darunter = Höhe der Auflagen
    pub under: f64,
    /// Dicke der Auflagen je Seite (dünnes Holz: mehrere Platten, damit das Tablett sicher aufliegt)
    pub side: f64,
    /// Vorderkante jedes Tabletts, von der Innenseite der Vorderwand
    pub ys: Vec<f64>,
    pub cols: usize,
    pub rows: usize,
    /// ein Fach innen: Breite und Tiefe
    pub cell: [f64; 2],
    pub grip: Option<LiftGrip>,
}

/// Maße des Tabletts in dieser Kiste (Baukasten: im Aufsatz); None: keins gewählt oder es passt nicht
pub fn lift_plan(o: &BoxOptions) -> Option<LiftPlan> {
    let b = room_box(o)?;
    let (w, d, h) = outer_size(&b);
    lift_in(&b, &type_of(&b), w, d, h, mx(0.1, o.t))
}

pub(crate) fn lift_in(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Option<LiftPlan> {
    let l = o.lift.as_ref().filter(|_| LIFT_KINDS.contains(&ty))?;
    let room = free_height(o, ty, w, d, h, t)?;
    let c = INS_AIR;
    let n = |v: f64| if v.is_finite() { js_round(v).clamp(1.0, 10.0) as usize } else { 1 };
    let (cols, rows) = (n(l.cols), n(l.rows));
    // Klappdeckel: aufgeklappt steht er vor der Rückwand – das Tablett bleibt davor, sonst ginge es nicht heraus
    // (zwei Klappdeckel: vorne steht auch einer)
    let lid = if ty == "hingetop" || ty == DUO_RAIL { 3.0 * t + hinge_axis(t).2 } else { 0.0 };
    let back = mx(ins_head(o), lid);
    let front = c + if ty == DUO_RAIL { lid } else { 0.0 };
    let (tw, all) = (w - 2.0 * t - 2.0 * side_liner(ty, t) - 2.0 * c, d - 2.0 * t - front - c - back);
    let half = (all - c) / 2.0;
    let (td, ys) = match l.size.as_str() {
        "half" => (half, vec![front + c + half]),
        "two" => (half, vec![front, front + c + half]),
        _ => (all, vec![front]),
    };
    let th = mn(if l.h.is_finite() { l.h } else { 30.0 }, room - c - LIFT_UNDER);
    let cell = [(tw - (cols + 1) as f64 * t) / cols as f64, (td - (rows + 1) as f64 * t) / rows as f64];
    if th < mx(12.0, 4.0 * t) || mn(cell[0], cell[1]) < mx(8.0, 2.0 * t) || mn(tw, td) < mx(30.0, 6.0 * t) {
        return None;
    }
    // mindestens 3 mm Auflage: bei dünnem Holz zwei oder drei Platten je Seite
    let side = mn(3.0, mx(1.0, (3.0 / t - 1e-9).ceil())) * t;
    let grip = if l.grip { lift_grip(cols, rows, cell, th - t, t) } else { None };
    Some(LiftPlan { w: tw, d: td, h: th, under: room - c - th, side, ys, cols, rows, cell, grip })
}

/// Grifflöcher in den mittleren Trennwänden (Höhe `hw`), jeweils im mittleren Fach – bei gerader Anzahl in den beiden
/// mittleren. Am liebsten dort, wo eine Wand genau in der Mitte steht, dann hängt das Tablett gerade
pub(crate) fn lift_grip(cols: usize, rows: usize, cell: [f64; 2], hw: f64, t: f64) -> Option<LiftGrip> {
    let mids = |n: usize| if n % 2 == 1 { vec![n / 2] } else { vec![n / 2 - 1, n / 2] };
    let mut order = [(true, rows - 1, cols, cell), (false, cols - 1, rows, [cell[1], cell[0]])];
    order.sort_by_key(|a| a.1 % 2 == 0);
    order.into_iter().find_map(|(across, walls, cells, [along, beside])| {
        let len = mn(60.0, along - 2.0 * mx(6.0, t));
        let h = mn(mn(18.0, hw - mx(7.0, 2.0 * t) - mx(4.0, t)), len / 1.2);
        // Platz für die Finger: im Loch und daneben im Fach
        (walls > 0 && len >= 20.0 && h >= 12.0 && beside >= 15.0).then(|| LiftGrip { across, walls: mids(walls), cells: mids(cells), len, h })
    })
}

/// Tablett mit gleich großen Fächern auf zwei Auflagen: Platten, die innen links und rechts auf dem Boden stehen und an die
/// Wände geleimt werden (so muss man keine Höhe anzeichnen)
fn lift_panels(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Vec<Panel> {
    let Some(pl) = lift_in(o, ty, w, d, h, t) else { return vec![] };
    let mut out = vec![];
    let long = d - 2.0 * t - 0.5;
    let liner = side_liner(ty, t);
    for k in 0..js_round(pl.side / t) as usize {
        for x in [t + liner + k as f64 * t, w - 2.0 * t - liner - k as f64 * t] {
            out.push(Panel { at: Some(along(x, t + 0.25, t)), ..panel("liftRail", long, pl.under, rect(0.0, 0.0, long, pl.under)) });
        }
    }
    let tray = BoxOptions {
        inner: false,
        w: pl.w,
        d: pl.d,
        h: pl.h,
        kind: Some("tray".into()),
        nx: Some((pl.rows - 1) as f64),
        ny: Some((pl.cols - 1) as f64),
        colsz: even_cells(pl.cols, pl.cell[0], t),
        rowsz: even_cells(pl.rows, pl.cell[1], t),
        ..bare(o)
    };
    let mut one = raw_panels(&tray);
    if let Some(g) = &pl.grip {
        let hw = pl.h - t;
        let wide = if g.across { pl.cell[0] } else { pl.cell[1] };
        for (_, pn) in one.iter_mut().filter(|p| p.name == if g.across { "divX" } else { "divY" }).enumerate().filter(|(i, _)| g.walls.contains(i)) {
            let mid = |i: usize| t + i as f64 * (wide + t) + wide / 2.0;
            pn.holes = Some(g.cells.iter().map(|&i| slot(mid(i), hw - mx(7.0, 2.0 * t) - g.h / 2.0, g.len, g.h)).collect());
        }
    }
    let name = |n: &str| match n {
        "bottom" => "ltBottom",
        "front" | "back" => "ltEnd",
        "left" | "right" => "ltSide",
        _ => "ltDiv",
    };
    for y in &pl.ys {
        out.extend(one.iter().map(|pn| Panel { name: name(&pn.name).into(), at: pn.at.map(|a| move_place(&a, &|v| v, [t + liner + INS_AIR, t + y, t + pl.under])), ..pn.clone() }));
    }
    out
}

/// Anteile für `n` innen gleich große Fächer: die Trennwände sitzen dafür nicht in gleichen Abständen, denn am Rand
/// zählt nur ihre halbe Stärke
pub(crate) fn even_cells(n: usize, cell: f64, t: f64) -> Option<Vec<f64>> {
    (n > 1 && cell > 0.0).then(|| (0..n).map(|i| cell + if i == 0 || i + 1 == n { t / 2.0 } else { t }).collect())
}

/// Fächer des Einsatzes nebeneinander und hintereinander (je 1 … 10)
pub(crate) fn ins_parts(o: &BoxOptions) -> (usize, usize) {
    let n = |v: Option<f64>| mx(1.0, mn(10.0, js_round(v.unwrap_or(1.0)))) as usize;
    (n(o.ins_cols), n(o.ins_rows))
}

/// loser Einsatz mit Fächern zum Hineinstellen: Trennwände, die sich über Kreuz halb ineinanderstecken (die längs
/// geschlitzt von oben, die quer von unten). Gibt es nur in einer Richtung Fächer, halten zwei Stege an den Enden
/// die Trennwände aufrecht. Ringsum 0,5 mm Luft zu den Wänden
fn insert_panels(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Vec<Panel> {
    let (cols, rows) = ins_parts(o);
    if cols < 2 && rows < 2 || crate::boxflat::fixed_h(o, ty, w, d, h, t).is_some() {
        return vec![];
    }
    let Some(InsSpace { side, room, di, lx, ly, .. }) = ins_space(o, ty, w, d, h, t) else { return vec![] };
    let hh = match o.ins_h {
        Some(v) if v > 0.0 => mn(v, room - 0.5),
        _ => room - 0.5,
    };
    if hh < 3.0 * t || lx < 6.0 * t || ly < 6.0 * t {
        return vec![];
    }
    let own = o.walls.as_ref();
    let axis = |l: f64, len: f64, k: usize, mm: Option<&Vec<f64>>| insert_axis(l, len, k, t, mm).0;
    let xs = axis(w - 2.0 * t - 2.0 * side, lx, cols, own.map(|w| &w.x));
    let ys = axis(di, ly, rows, own.map(|w| &w.y));
    // weglassen geht nur, wenn es in beiden Richtungen Fächer gibt (sonst sind die Wände der zweiten Richtung Stege)
    let here = cell_walls(own.filter(|_| cols > 1 && rows > 1).map_or("", |w| w.off.as_str()), xs.len() + 1, ys.len() + 1);
    let s = t / 2.0;
    let mut out = vec![];
    // längs (entlang X): Schlitze von oben an den Stellen der Querwände
    for (j, &y) in ys.iter().enumerate() {
        let line = WallLine { l: lx, cuts: &xs, t, hh, base: 0.0, tabs: [None; 2], from_top: true };
        for (org, w, pts) in line.pieces(&here.h[j], &|i| here.has_v(i, j)) {
            out.push(Panel { at: Some(across(t + side + INS_AIR + org, t + INS_AIR + y - s, t)), ..panel("insX", w, hh, pts) });
        }
    }
    // quer (entlang Y): Schlitze von unten
    for (i, &x) in xs.iter().enumerate() {
        let line = WallLine { l: ly, cuts: &ys, t, hh, base: 0.0, tabs: [None; 2], from_top: false };
        for (org, w, pts) in line.pieces(&here.v[i], &|j| here.has_h(j, i)) {
            out.push(Panel { at: Some(along(t + side + INS_AIR + x - s, t + INS_AIR + org, t)), ..panel("insY", w, hh, pts) });
        }
    }
    out
}

/// der Platz für einen losen Einsatz in der Kiste
pub(crate) struct InsSpace {
    /// so viel steht links und rechts schon innen (Auflagen des Tabletts, Platten beim Schiebedeckel)
    pub(crate) side: f64,
    /// Höhe über dem Boden, bis zu der der Einsatz reichen darf
    pub(crate) room: f64,
    /// Höhe über dem Boden, die über dem Einsatz frei ist (bis zum Deckel oder Tablett)
    clear: f64,
    /// Innentiefe ohne die Platte hinten beim Schiebedeckel
    pub(crate) di: f64,
    /// Größe des Einsatzes
    pub(crate) lx: f64,
    pub(crate) ly: f64,
}
pub(crate) fn ins_space(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Option<InsSpace> {
    let room = free_height(o, ty, w, d, h, t)?;
    let c = INS_AIR;
    // unter dem Tablett: nur bis an seinen Boden, links und rechts stehen seine Auflagen
    let lift = lift_in(o, ty, w, d, h, t);
    let liner = ins_liner(ty, t);
    let side = side_liner(ty, t) + lift.as_ref().map_or(0.0, |l| l.side);
    let clear = lift.map_or(room, |l| l.under);
    // Grifflöcher in den Seiten: der Einsatz endet darunter, sonst stoßen die Finger an seine Wände
    let room = match side_grip_in(o, ty, w, d, h, t) {
        Some(SideGrip::Hole { z0, .. }) => mn(clear, z0 - t - 1.5),
        _ => clear,
    };
    // Aufhängung: die Schraubenköpfe stehen hinten in die Kiste, der Einsatz wird dort 6 mm kürzer
    let (di, head) = (d - 2.0 * t - liner, mx(0.0, ins_head(o) - liner));
    Some(InsSpace { side, room, clear, di, lx: w - 2.0 * t - 2.0 * side - 2.0 * c, ly: di - 2.0 * c - head })
}

/// Einsatz mit Löchern: zwei gleiche Lochplatten übereinander, links und rechts je eine Seitenplatte. Was hineingesteckt
/// wird, steht auf dem Boden der Kiste und wird oben und unten gerade gehalten
pub struct Rack {
    /// Löcher nebeneinander und hintereinander, Loch-Ø
    pub cols: usize,
    pub rows: usize,
    pub dia: f64,
    /// Höhe des Einsatzes
    pub h: f64,
    /// so lang dürfen die Teile höchstens sein (Boden bis Deckel oder Tablett; None: oben offen)
    pub long: Option<f64>,
    side: f64,
    lx: f64,
    ly: f64,
    /// Unterkanten der beiden Lochplatten über dem Boden
    z: [f64; 2],
}
pub fn rack_plan(o: &BoxOptions) -> Option<Rack> {
    let b = room_box(o)?;
    let (w, d, h) = outer_size(&b);
    rack_in(&b, &type_of(&b), w, d, h, mx(0.1, o.t))
}
fn rack_in(o: &BoxOptions, ty: &str, w: f64, d: f64, h: f64, t: f64) -> Option<Rack> {
    let [dia, web, tall] = o.rack.filter(|r| r.iter().all(|v| v.is_finite()) && r[0] >= 2.0)?;
    let web = mx(1.5, web);
    let sp = ins_space(o, ty, w, d, h, t)?;
    let top = sp.room - 0.5;
    // von selbst: gut die Hälfte der Höhe, damit die Teile zum Greifen herausstehen
    let hh = if tall > 0.0 { mn(tall, top) } else { mn(top, mx(4.0 * t + 14.0, mn(45.0, 0.6 * top))) };
    // unten und über der oberen Platte bleibt Holz neben den Schlitzen, dazwischen mindestens 8 mm Abstand
    let e = mx(t, 3.0);
    let z = [e, hh - e - t];
    let n = |l: f64| mn(30.0, ((l - web) / (dia + web) + 1e-9).floor());
    let (nx, ny) = (n(sp.lx - 2.0 * t), n(sp.ly));
    // oben offen (auch das Unterteil der Schatzkiste: der runde Deckel ist innen höher)
    let lidded = ty != "open" || stack_rim(o, ty) || lift_in(o, ty, w, d, h, t).is_some();
    (z[1] - z[0] - t >= 8.0 && nx >= 1.0 && ny >= 1.0 && sp.ly >= 20.0).then(|| Rack { cols: nx as usize, rows: ny as usize, dia, h: hh, long: lidded.then_some(sp.clear), side: sp.side, lx: sp.lx, ly: sp.ly, z })
}
fn rack_panels(r: &Rack, t: f64) -> Vec<Panel> {
    let Rack { side, lx, ly, dia, .. } = *r;
    let wi = lx - 2.0 * t;
    let (x0, y0) = (t + side + INS_AIR, t + INS_AIR);
    // Zapfen links und rechts an den Lochplatten
    let n = mx(2.0, (ly / 60.0).round()) as usize;
    let tw = mn(12.0, ly / 5.0);
    let tabs: Vec<[f64; 2]> = (0..n).map(|k| ly * (k as f64 + 0.5) / n as f64).map(|c| [c - tw / 2.0, c + tw / 2.0]).collect();
    let mut pts = vec![p(t, 0.0), p(t + wi, 0.0)];
    for [a, b] in &tabs {
        pts.extend([p(t + wi, *a), p(lx, *a), p(lx, *b), p(t + wi, *b)]);
    }
    pts.extend([p(t + wi, ly), p(t, ly)]);
    for [a, b] in tabs.iter().rev() {
        pts.extend([p(t, *b), p(0.0, *b), p(0.0, *a), p(t, *a)]);
    }
    // Löcher mit überall gleichen Stegen
    let at = |l: f64, n: usize| { let g = (l - n as f64 * dia) / (n as f64 + 1.0); move |i: usize| g + dia / 2.0 + i as f64 * (dia + g) };
    let (cx, cy) = (at(wi, r.cols), at(ly, r.rows));
    let seg = if dia < 12.0 { 32 } else { 64 };
    let holes: Vec<Vec<Pt2>> = (0..r.rows).flat_map(|j| (0..r.cols).map(move |i| (i, j))).map(|(i, j)| circle(t + cx(i), cy(j), dia / 2.0, seg)).collect();
    let mut out: Vec<Panel> = r.z.iter().map(|z| Panel { holes: Some(holes.clone()), at: Some(flat(x0, y0, t + z)), ..panel("rackPlate", lx, ly, pts.clone()) }).collect();
    let slots: Vec<Vec<Pt2>> = r.z.iter().flat_map(|z| tabs.iter().map(move |[a, b]| rect(*a, *z, *b, z + t))).collect();
    for x in [x0, x0 + lx - t] {
        out.push(Panel { holes: Some(slots.clone()), at: Some(along(x, y0, t)), ..panel("rackSide", ly, r.h, rect(0.0, 0.0, ly, r.h)) });
    }
    out
}

/// Luft zwischen dem losen Einsatz und den Wänden (mm)
pub(crate) const INS_AIR: f64 = 0.5;
/// Schiebedeckel: innen links, rechts und hinten steht noch eine Platte, so viel enger ist es dort
pub(crate) fn ins_liner(ty: &str, t: f64) -> f64 {
    if ty == "slide" { t } else { 0.0 }
}
/// links und rechts: Platten des Schiebedeckels oder Auflagen der beiden Klappdeckel
pub(crate) fn side_liner(ty: &str, t: f64) -> f64 {
    if ty == DUO_RAIL { t } else { ins_liner(ty, t) }
}
/// so viel kürzer ist der Einsatz hinten, wenn dort Schraubenköpfe hereinstehen (Aufhängung)
fn ins_head(o: &BoxOptions) -> f64 {
    if hang_of(o).is_some() { 6.0 } else { 0.0 }
}
/// Mitten der Wände des Einsatzes in einer Richtung (vom Anfang des Einsatzes) und ob eigene Größen gepasst haben:
/// `l` Innenmaß der Kiste, `len` Länge des Einsatzes, `k` Fächer
pub(crate) fn insert_axis(l: f64, len: f64, k: usize, t: f64, mm: Option<&Vec<f64>>) -> (Vec<f64>, bool) {
    let asked = k > 1 && mm.is_some_and(|m| m.iter().take(k).any(|v| *v > 0.0));
    let own = mm.and_then(|m| cell_sizes(l, t, k, m)).map(|v| cell_centres(&v, t).iter().map(|x| x - INS_AIR).collect::<Vec<f64>>());
    match own.filter(|c| c.first().is_some_and(|a| a - t / 2.0 > 1.0) && c.last().is_some_and(|b| b + t / 2.0 < len - 1.0)) {
        Some(c) => (c, true),
        None if k > 1 => ((1..k).map(|i| len * i as f64 / k as f64).collect(), !asked),
        None => (vec![1.5 * t, len - 1.5 * t], !asked),
    }
}

// ------------------------------------------------------------------ Fächer: eigene Größen, Wandstücke weglassen

/// Einteilung der Fächer: Größen in mm von links (`x`) und von vorne (`y`), 0 = teilt sich den Rest; `off` = weggelassene
/// Wandstücke „v1.2“ (1. Wand von links, 2. Fach von vorne) und „h1.3“ (1. Wand von vorne, 3. Fach von links)
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct WallOpts {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub off: String,
}

/// Größen aller `n` Fächer zwischen zwei Wänden mit dem Abstand `l`: die eigenen aus `mm`, alle mit 0 teilen sich den
/// Rest. Sind alle vergeben, bekommt das letzte den Rest. None: keine eigene Größe da, oder es passt nicht
pub fn cell_sizes(l: f64, t: f64, n: usize, mm: &[f64]) -> Option<Vec<f64>> {
    let mut v: Vec<f64> = (0..n).map(|i| mm.get(i).copied().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.0)).collect();
    if n < 2 || v.iter().all(|v| *v == 0.0) {
        return None;
    }
    if v.iter().all(|v| *v > 0.0) {
        v[n - 1] = 0.0;
    }
    let free = v.iter().filter(|v| **v == 0.0).count();
    let each = (l - (n - 1) as f64 * t - v.iter().sum::<f64>()) / free as f64;
    for c in v.iter_mut().filter(|c| **c == 0.0) {
        *c = each;
    }
    v.iter().all(|c| *c >= min_cell(t) - 1e-9).then_some(v)
}
/// kleinstes Fach: so breit, dass zwischen zwei Schlitzen genug Holz bleibt
pub fn min_cell(t: f64) -> f64 {
    mx(3.0, t)
}
/// Mitten der Wände zwischen den Fächern, von der Innenwand aus
pub(crate) fn cell_centres(sizes: &[f64], t: f64) -> Vec<f64> {
    let mut at = 0.0;
    sizes[..sizes.len() - 1]
        .iter()
        .map(|c| {
            at += c + t;
            at - t / 2.0
        })
        .collect()
}

/// welche Wandstücke stehen: `v[i][r]` = Wand i (nach hinten, von links gezählt) neben Reihe r (von vorne), `h[j][c]` =
/// Wand j (quer, von vorne gezählt) in Spalte c (von links)
#[derive(Clone, Debug, PartialEq)]
pub struct CellWalls {
    pub v: Vec<Vec<bool>>,
    pub h: Vec<Vec<bool>>,
}
/// Stücke aus `WallOpts::off`. Gibt es nur in einer Richtung Fächer, wird nichts weggelassen (dann lieber ein Fach weniger)
pub fn cell_walls(off: &str, cols: usize, rows: usize) -> CellWalls {
    let mut w = CellWalls { v: vec![vec![true; rows]; cols - 1], h: vec![vec![true; cols]; rows - 1] };
    if cols > 1 && rows > 1 {
        for tok in off.split_whitespace() {
            let Some((line, cell)) = tok.get(1..).and_then(|x| x.split_once('.')) else { continue };
            let (Ok(a), Ok(b)) = (line.parse::<usize>(), cell.parse::<usize>()) else { continue };
            let side = match tok.as_bytes()[0] {
                b'v' => &mut w.v,
                b'h' => &mut w.h,
                _ => continue,
            };
            if let Some(c) = side.get_mut(a.wrapping_sub(1)).and_then(|l| l.get_mut(b.wrapping_sub(1))) {
                *c = false;
            }
        }
    }
    w
}
impl CellWalls {
    /// kommt an der Kreuzung (Wand i nach hinten, Wand j quer) ein Stück der Wand i / der Wand j an?
    fn has_v(&self, i: usize, j: usize) -> bool {
        self.v[i][j] || self.v[i][j + 1]
    }
    fn has_h(&self, j: usize, i: usize) -> bool {
        self.h[j][i] || self.h[j][i + 1]
    }
    /// Halt der Wände. `fixed`: sie stecken in den Kastenwänden. `alone` = Stücke, die umfallen können: bei festen Wänden
    /// ohne Verbindung zum Kasten, beim losen Einsatz ohne Querwand. `slides`: der Einsatz berührt nicht alle vier Seiten
    pub fn hold(&self, fixed: bool) -> WallHold {
        let (cols, rows) = (self.v.len() + 1, self.h.len() + 1);
        // Stücke: quer?, Wand, erstes und letztes Fach
        let mut ps: Vec<(bool, usize, usize, usize)> = vec![];
        for (across, lines) in [(true, &self.h), (false, &self.v)] {
            for (k, l) in lines.iter().enumerate() {
                ps.extend(runs(l).into_iter().map(|(a, b)| (across, k, a, b)));
            }
        }
        let mut group: Vec<usize> = (0..ps.len()).collect();
        for x in 0..ps.len() {
            for y in 0..ps.len() {
                let ((true, j, a, b), (false, i, c, d)) = (ps[x], ps[y]) else { continue };
                if a <= i + 1 && i <= b && c <= j + 1 && j <= d {
                    let (from, to) = (group[x], group[y]);
                    group.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
                }
            }
        }
        let mut out = WallHold::default();
        for g in 0..ps.len() {
            let part: Vec<_> = ps.iter().zip(&group).filter(|(_, k)| **k == g).map(|(p, _)| *p).collect();
            if part.is_empty() {
                continue;
            }
            let ends = |across: bool, last: usize| [part.iter().any(|p| p.0 == across && p.2 == 0), part.iter().any(|p| p.0 == across && p.3 == last)];
            let sides = [ends(true, cols - 1), ends(false, rows - 1)].concat();
            if fixed && !sides.contains(&true) || !fixed && part.len() == 1 {
                out.alone += part.len();
            } else if !fixed && sides.contains(&false) {
                out.slides = true;
            }
        }
        out
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WallHold {
    pub alone: usize,
    pub slides: bool,
}
/// zusammenhängende Stücke einer Wand: erstes und letztes Fach
pub(crate) fn runs(here: &[bool]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = vec![];
    for (k, _) in here.iter().enumerate().filter(|(_, h)| **h) {
        match out.last_mut() {
            Some(r) if r.1 + 1 == k => r.1 = k,
            _ => out.push((k, k)),
        }
    }
    out
}

/// eine Fachwand mit Schlitzen an den Kreuzungen `cuts`: `l` Länge zwischen den Kastenwänden, `hh` Höhe, `base` Länge der
/// Zapfen in den Kastenwänden (0 = keine), `tabs` ihre Höhe vorne/links und hinten/rechts, `from_top` = Schlitze von oben
struct WallLine<'a> {
    l: f64,
    cuts: &'a [f64],
    t: f64,
    hh: f64,
    base: f64,
    tabs: [Option<(f64, f64)>; 2],
    from_top: bool,
}
impl WallLine<'_> {
    /// die Stücke der Wand: Anfang (von der Kastenwand aus), Breite, Umriss. Endet ein Stück an einer Querwand, greift es
    /// mit halber Höhe in ihren Schlitz und schließt auf ihrer anderen Seite bündig ab
    fn pieces(&self, here: &[bool], cross: &dyn Fn(usize) -> bool) -> Vec<(f64, f64, Vec<Pt2>)> {
        let (t, hh, half, n) = (self.t, self.hh, self.hh / 2.0, self.cuts.len());
        runs(here)
            .into_iter()
            .map(|(a, b)| {
                let (first, last) = (a == 0, b == n);
                let org = if first { -self.base } else { self.cuts[a - 1] - t / 2.0 };
                let off = if first { self.base } else { -org };
                let edge = |k: usize| (off + self.cuts[k] - t / 2.0, off + self.cuts[k] + t / 2.0);
                // Anfang und Ende unten / oben: an einer Querwand reicht nur die Hälfte bis zu ihrer anderen Seite
                let ends = |near: f64, far: f64, joint: bool| match (joint, self.from_top) {
                    (false, _) => (far, far),
                    (true, true) => (far, near),
                    (true, false) => (near, far),
                };
                let (xl, xu) = if first { (off, off) } else { ends(edge(a - 1).1, 0.0, cross(a - 1)) };
                let (wl, wu, w) = if last {
                    let e = off + self.l;
                    (e, e, if first { self.l + 2.0 * self.base } else { e + self.base })
                } else {
                    let (x0, x1) = edge(b);
                    let (lo, up) = ends(x0, x1, cross(b));
                    (lo, up, x1)
                };
                let cut = |k: usize, y: f64| {
                    let (x0, x1) = edge(k);
                    [p(x0, y), p(x0, half), p(x1, half), p(x1, y)]
                };
                let inside = || (a..b).filter(|&k| cross(k));
                let mut pts = vec![p(xl, 0.0)];
                if !self.from_top {
                    pts.extend(inside().flat_map(|k| cut(k, 0.0)));
                }
                pts.push(p(wl, 0.0));
                match self.tabs[1] {
                    Some((lo, hi)) if last => pts.extend([p(wl, lo), p(w, lo), p(w, hi), p(wl, hi)]),
                    _ if wl != wu => pts.extend([p(wl, half), p(wu, half)]),
                    _ => {}
                }
                pts.push(p(wu, hh));
                if self.from_top {
                    pts.extend(inside().collect::<Vec<_>>().into_iter().rev().flat_map(|k| cut(k, hh).into_iter().rev()));
                }
                pts.push(p(xu, hh));
                match self.tabs[0] {
                    Some((lo, hi)) if first => pts.extend([p(xl, hi), p(0.0, hi), p(0.0, lo), p(xl, lo)]),
                    _ if xl != xu => pts.extend([p(xu, half), p(xl, half)]),
                    _ => {}
                }
                (org, w, pts)
            })
            .collect()
    }
}

/// Plan der Fächer für das Fenster (von oben gesehen, vorne ist y = 0): Innenmaß, Mitten der Wände, was steht und ob die
/// eigenen Größen gepasst haben. None: diese Art hat keine Fächer, die man selbst einteilen kann
#[derive(Clone, Debug)]
pub struct CellPlan {
    pub w: f64,
    pub d: f64,
    pub t: f64,
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    pub walls: CellWalls,
    pub fit: [bool; 2],
    /// feste Wände (sonst loser Einsatz)
    pub fixed: bool,
}
/// Kisten mit festen Fachwänden, die man selbst einteilen kann
pub const CELL_KINDS: [&str; 3] = ["tray", "traylid", "jewel"];
pub fn cell_plan(o: &BoxOptions) -> Option<CellPlan> {
    let t = mx(0.1, o.t);
    let (w, d, _) = outer_size(o);
    let (w, d) = (w - 2.0 * t, d - 2.0 * t);
    let own = o.walls.clone().unwrap_or_default();
    if type_of(o) == "kitflat" {
        return crate::boxflat::flat_plan(o);
    }
    if CELL_KINDS.contains(&type_of(o).as_str()) {
        let n = |v: Option<f64>| mx(0.0, mn(20.0, js_round(v.unwrap_or(1.0)))) as usize + 1;
        let (cols, rows) = (n(o.ny), n(o.nx));
        let axis = |l: f64, n: usize, mm: &[f64]| match cell_sizes(l, t, n, mm) {
            Some(v) => (cell_centres(&v, t), true),
            None => ((1..n).map(|i| l * i as f64 / n as f64).collect(), n < 2 || !mm.iter().take(n).any(|v| *v > 0.0)),
        };
        let ((xs, fx), (ys, fy)) = (axis(w, cols, &own.x), axis(d, rows, &own.y));
        return Some(CellPlan { w, d, t, xs, ys, walls: cell_walls(&own.off, cols, rows), fit: [fx, fy], fixed: true });
    }
    let n = |v: Option<f64>| mx(1.0, mn(10.0, js_round(v.unwrap_or(1.0)))) as usize;
    let (cols, rows) = (n(o.ins_cols), n(o.ins_rows));
    if cols < 2 && rows < 2 {
        return None;
    }
    // der Einsatz steht im Unterteil bzw. im Aufsatz, unter einem Tablett zwischen dessen Auflagen
    let room = room_box(o)?;
    let liner = ins_liner(&type_of(&room), t);
    let (d, head) = (d - liner, mx(0.0, ins_head(&room) - liner));
    let w = w - 2.0 * (side_liner(&type_of(&room), t) + lift_plan(o).map_or(0.0, |l| l.side));
    // ohne Fächer in einer Richtung stehen dort nur Stege: im Plan keine Wand
    let axis = |l: f64, head: f64, k: usize, mm: &Vec<f64>| {
        let (c, fit) = insert_axis(l, l - 2.0 * INS_AIR - head, k, t, Some(mm));
        (if k > 1 { c.iter().map(|x| x + INS_AIR).collect() } else { vec![] }, fit)
    };
    let ((xs, fx), (ys, fy)): ((Vec<f64>, bool), (Vec<f64>, bool)) = (axis(w, 0.0, cols, &own.x), axis(d, head, rows, &own.y));
    Some(CellPlan { w, d, t, xs, ys, walls: cell_walls(&own.off, cols, rows), fit: [fx, fy], fixed: false })
}
impl CellPlan {
    /// lichte Größe der Fächer in einer Richtung (0 = von links, 1 = von vorne)
    pub fn sizes(&self, axis: usize) -> Vec<f64> {
        let (l, c) = if axis == 0 { (self.w, &self.xs) } else { (self.d, &self.ys) };
        let mut at = 0.0;
        let mut out: Vec<f64> = c
            .iter()
            .map(|x| {
                let v = x - self.t / 2.0 - at;
                at = x + self.t / 2.0;
                v
            })
            .collect();
        out.push(l - at);
        out
    }
}

/// Halbrunde Griffmulde oben in der Mitte einer Platte mit glatter Oberkante
fn front_notch(fr: &mut Panel, t: f64, max_r: f64) {
    let r = mn(mn(max_r, fr.w * 0.2), (fr.h - 2.0 * t) * 0.5);
    notch_r(fr, r);
}
/// Mulde mit Halbmesser `r` mitten in die Oberkante (wenn eine gerade Oberkante da ist und r > 4 mm)
fn notch_r(fr: &mut Panel, r: f64) {
    notch_u(fr, r, 0.0);
}
/// wie `notch_r`, aber erst `extra` mm gerade nach unten (U-Form): so endet die Mulde einer höheren Front so tief wie die
/// der Wand dahinter
fn notch_u(fr: &mut Panel, r: f64, extra: f64) {
    let n = fr.pts.len();
    let i = (0..n).position(|k| (fr.pts[k].y - fr.h).abs() < 1e-9 && (fr.pts[(k + 1) % n].y - fr.h).abs() < 1e-9);
    if let (true, Some(i)) = (r > 4.0, i) {
        let mut notch: Vec<Pt2> = (0..=24).map(|k| {
            let a = (PI * k as f64) / 24.0;
            p(fr.w / 2.0 + r * cos(a), fr.h - extra - r * sin(a))
        }).collect();
        if extra > 1e-9 {
            notch.insert(0, p(fr.w / 2.0 + r, fr.h));
            notch.push(p(fr.w / 2.0 - r, fr.h));
        }
        fr.pts.splice(i + 1..i + 1, notch);
    }
}

/// Klappdeckel-Achse: (a, reach, gap, earW)
pub fn hinge_axis(t: f64) -> (f64, f64, f64, f64) {
    let a = 2.5 * t;
    let reach = hypot2(a, t / 2.0);
    (a, reach, mx(0.3, reach - a + 0.15), 0.8 * t)
}
/// Bohrung für den Deckel-Zapfen
pub fn hinge_hole_d(t: f64, kerf: f64) -> f64 {
    hypot2(t, hinge_axis(t).3 + kerf) + 0.3 + kerf
}
fn hinge_lid_panel(w: f64, len: f64, ye: f64, t: f64, gap: f64, notch: bool) -> Panel {
    let e = t + gap;
    let wd = hinge_axis(t).3;
    let r = mn(mn(12.0, (w - 2.0 * e) * 0.15), len * 0.3);
    let mut pts = vec![p(e, 0.0)];
    if notch && r > 4.0 {
        for k in 0..=24 {
            let a = PI - (PI * k as f64) / 24.0;
            pts.push(p(w / 2.0 + r * cos(a), r * sin(a)));
        }
    }
    pts.extend([p(w - e, 0.0), p(w - e, ye - wd / 2.0), p(w, ye - wd / 2.0), p(w, ye + wd / 2.0), p(w - e, ye + wd / 2.0), p(w - e, len)]);
    pts.extend([p(e, len), p(e, ye + wd / 2.0), p(0.0, ye + wd / 2.0), p(0.0, ye - wd / 2.0), p(e, ye - wd / 2.0)]);
    panel("hingeLid", w, len, pts)
}
fn ear_holes(panels: &mut [Panel], ys: &[f64], h: f64, t: f64, kerf: f64) {
    let r = hinge_hole_d(t, kerf) / 2.0;
    for n in ["left", "right"] {
        let pn = find(panels, n);
        let mut holes = pn.holes.clone().unwrap_or_default();
        holes.extend(ys.iter().map(|&y| circle(y, h - 1.5 * t, r, 32)));
        pn.holes = Some(holes);
    }
}

/// Schatzkiste: Maße des runden Deckels
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chest {
    /// Höhe der Kiste unten (Außenmaß)
    pub hb: f64,
    /// gerades Stück des Deckels vorne und hinten, darüber der Bogen
    pub rim: f64,
    /// Höhe des Bogens (höchstens halbe Tiefe: dann ein Halbkreis)
    pub rise: f64,
    /// Radius des Scharnier-Auges hinten unten am Deckel
    pub knuckle: f64,
    /// Bohrung im Auge für den Stift
    pub hole: f64,
}

/// Bohrung für den eckigen Stift (Dicke × Dicke) der Schatzkiste: er dreht sich darin wie der Zapfen des Klappdeckels
pub fn chest_hole_d(t: f64, kerf: f64) -> f64 {
    hypot2(t, t + kerf) + 0.3 + kerf
}

pub fn chest_dims(o: &BoxOptions) -> Chest {
    let t = mx(0.1, o.t);
    let (_, d, h) = outer_size(o);
    let hole = chest_hole_d(t, o.kerf);
    let knuckle = mx(5.0, hole / 2.0 + 2.5);
    let rim_min = 2.0 * knuckle + mx(t, 3.0);
    let pct = o.chest_lid.filter(|v| v.is_finite()).unwrap_or(40.0).clamp(15.0, 70.0);
    let lid = mn(mx(h * pct / 100.0, rim_min + 2.0 * t), h - (3.0 * t + 4.0));
    let rise = mn(d / 2.0, lid - rim_min);
    Chest { hb: h - lid, rim: lid - rise, rise, knuckle, hole }
}

/// Breite der Laschen außen an den Seiten der Schatzkiste (Knöchel-Radius r, Tiefe d)
fn cheek_w(r: f64, d: f64) -> f64 {
    mn(mx(3.0 * r, 20.0), d / 2.0)
}

/// Punkt auf dem Deckelbogen (Halbellipse über der Tiefe d, Halbachsen a quer und b hoch), k = 0 vorne … 1 hinten
fn chest_arc(d: f64, a: f64, b: f64, y0: f64, k: f64) -> Pt2 {
    p(d / 2.0 - a * cos(PI * k), y0 + b * sin(PI * k))
}

/// Schatzkiste: unten eine offene Kiste, oben ein runder Deckel aus zwei Seitenteilen und einem Biegestreifen. Er dreht
/// sich hinten um zwei eckige Stifte: Sie stecken fest in Laschen außen an den Seitenwänden und drehen sich in runden
/// Augen der Deckel-Seitenteile. Die Achse liegt hinten über der Kante – so taucht beim Öffnen nichts in die Kiste ein
fn chest_panels(o: &BoxOptions) -> Vec<Panel> {
    let t = mx(0.1, o.t);
    let f = mx(t, o.finger);
    let (w, d, h) = outer_size(o);
    let Chest { hb, rim, rise, knuckle: r, hole } = chest_dims(o);
    let mut panels = raw_panels(&BoxOptions { lid_top: Some(h), kind: Some("open".into()), inner: false, w, d, h: hb, side_free: Some(cheek_w(r, d) + 3.0), ..o.clone() });
    if rise < 2.0 * t || hb < 3.0 * t + 4.0 || w < 6.0 * t || d < 2.0 * r + 4.0 * t {
        return panels;
    }
    let n = 48;
    // Seitenteile: innen am Biegestreifen, Zapfen vorne durch den Streifen, hinten unten das Auge mit dem Stiftloch
    let tabs = tabs_on(rim, t, f);
    let mut cap = vec![p(t, 0.0), p(d, 0.0)];
    for k in 1..=24 {
        let a = -PI / 2.0 + PI * k as f64 / 24.0;
        cap.push(p(d + r * cos(a), r + r * sin(a)));
    }
    cap.push(p(d - t, 2.0 * r));
    for k in 0..=n {
        cap.push(chest_arc(d, d / 2.0 - t, rise - t, rim, 1.0 - k as f64 / n as f64));
    }
    for [a, b] in tabs.iter().rev() {
        cap.extend([p(t, *b), p(0.0, *b), p(0.0, *a), p(t, *a)]);
    }
    for x in [0.0, w - t] {
        let at = Place { o: [x, 0.0, hb], u: EY, v: EZ, n: EX };
        panels.push(Panel { holes: Some(vec![circle(d, r, hole / 2.0, 32)]), at: Some(at), ..panel("chestCap", d + r, rim + rise - t, cap.clone()) });
    }
    // Biegestreifen: vorne gerade hoch, über den Bogen (Mitte der Dicke), hinten gerade herunter
    let (am, bm) = (d / 2.0 - t / 2.0, rise - t / 2.0);
    let mut mid = vec![p(t / 2.0, hb), p(t / 2.0, hb + rim)];
    let mut arc = 0.0;
    let steps = 400;
    for k in 1..=steps {
        let (q0, q1) = (chest_arc(d, am, bm, rim, (k - 1) as f64 / steps as f64), chest_arc(d, am, bm, rim, k as f64 / steps as f64));
        arc += hypot2(q1.x - q0.x, q1.y - q0.y);
    }
    for k in 1..n {
        let q = chest_arc(d, am, bm, hb + rim, k as f64 / n as f64);
        mid.push(q);
    }
    mid.extend([p(d - t / 2.0, hb + rim), p(d - t / 2.0, hb)]);
    let len = 2.0 * rim + arc;
    let e0 = len - 2.0 * r;
    let mut strip = vec![p(0.0, 0.0)];
    for [a, b] in &tabs {
        strip.extend([p(*a, 0.0), p(*a, t), p(*b, t), p(*b, 0.0)]);
    }
    strip.extend([p(e0, 0.0), p(e0, t), p(len, t), p(len, w - t), p(e0, w - t), p(e0, w)]);
    for [a, b] in tabs.iter().rev() {
        strip.extend([p(*b, w), p(*b, w - t), p(*a, w - t), p(*a, w)]);
    }
    strip.push(p(0.0, w));
    let m = mn(t, rim - 2.0 * r);
    let lines = flex_cuts(rim - m, arc + 2.0 * m, 0.0, w, t);
    panels.push(Panel { lines: Some(lines), wrap: Some(Wrap { lp: mid, z0: 0.0, z1: w, along_x: true, seam: None }), ..panel("chestLid", len, w, strip) });
    // Verschluss: die Lasche am Deckel steckt vorne im geraden Stück des Streifens (die an der Kiste hat raw_panels gesetzt)
    if let Some(l) = lock_plan(o) {
        let x = w / 2.0 + LOCK_AIR;
        if let Some(sp) = panels.iter_mut().find(|q| q.name == "chestLid") {
            sp.holes.get_or_insert_with(Vec::new).push(rect(l.lid[0], x, l.lid[0] + l.lid[1], x + t));
        }
        let pts = lock_ear(&l, l.lid, t).iter().rev().map(|q| p(q.x, 2.0 * l.z - q.y)).collect();
        panels.push(lock_panel("lockLid", x, pts, &l));
    }
    // Laschen außen an den Seitenwänden: unten angeleimt, oben das Gegenstück zum Auge mit einem eckigen Loch für den Stift
    let lg = mn(mx(3.0 * r, 20.0), mx(r, hb - t));
    let wc = cheek_w(r, d);
    // eigene Ecke unten vorne (wc vor der Rückseite, lg unter der Kante); die Achse liegt dort bei (wc, lg + r)
    let mut cheek = vec![p(0.0, 0.0), p(wc, 0.0), p(wc, lg)];
    for k in 1..=36 {
        let a = -PI / 2.0 + 1.5 * PI * k as f64 / 36.0;
        cheek.push(p(wc + r * cos(a), lg + r + r * sin(a)));
    }
    cheek.push(p(0.0, lg + r));
    for x in [-t, w] {
        let at = Place { o: [x, d - wc, hb - lg], u: EY, v: EZ, n: EX };
        let sq = rect(wc - t / 2.0, lg + r - t / 2.0, wc + t / 2.0, lg + r + t / 2.0);
        panels.push(Panel { holes: Some(vec![sq]), at: Some(at), ..panel("chestCheek", wc + r, lg + 2.0 * r, cheek.clone()) });
    }
    // Stifte: Dicke × Dicke, so lang wie Lasche und Seitenteil zusammen
    for x in [-t, w - t] {
        let at = Place { o: [x, d - t / 2.0, hb + r - t / 2.0], u: EX, v: EY, n: EZ };
        panels.push(Panel { at: Some(at), ..panel("chestPeg", 2.0 * t, t, rect(0.0, 0.0, 2.0 * t, t)) });
    }
    panels
}

/// Elektronik-Gehäuse: alles, was es zusätzlich zur Kiste gibt (Maße in mm)
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CaseOpts {
    /// Schrauben im Deckel: „m3“ und „m4“ mit einer Mutter in der Wand, „wood“ Holzschrauben in die Wandkante
    pub screw: String,
    /// Platine: „none“, eine aus `CASE_BOARDS` oder „own“ (eigenes Lochbild: Abstände und Loch-Ø)
    pub board: String,
    pub own_x: f64,
    pub own_y: f64,
    pub own_d: f64,
    /// Platine aus der Mitte nach rechts und nach hinten geschoben, von oben gesehen links herum gedreht (Grad)
    pub dx: f64,
    pub dy: f64,
    pub turn: f64,
    /// Lüfter: Kantenlänge (0 = keiner), wohin („lid“ oder eine Wand), mit ausgeschnittenem Schutzgitter
    pub fan: f64,
    pub fan_on: String,
    pub grill: bool,
    /// runde Kabellöcher nebeneinander: Anzahl, Ø und Wand
    pub cables: f64,
    pub cable_d: f64,
    pub cable_on: String,
    /// eckige Öffnung für Stecker: Wand („none“ = keine), Breite, Höhe, von der Mitte nach rechts (von außen gesehen),
    /// Unterkante über dem Boden innen
    pub plug_on: String,
    pub plug_w: f64,
    pub plug_h: f64,
    pub plug_x: f64,
    pub plug_z: f64,
    /// Lüftungsschlitze in den Seiten
    pub vents: bool,
}

impl Default for CaseOpts {
    fn default() -> Self {
        CaseOpts { screw: "m3".into(), board: "uno".into(), own_x: 80.0, own_y: 60.0, own_d: 3.2, dx: 0.0, dy: 0.0, turn: 0.0, fan: 0.0, fan_on: "lid".into(), grill: true, cables: 1.0, cable_d: 8.0, cable_on: "back".into(), plug_on: "none".into(), plug_w: 14.0, plug_h: 12.0, plug_x: 0.0, plug_z: 5.0, vents: true }
    }
}

/// eine bekannte Platine: Größe, Loch-Ø im Gehäuse und Löcher von der linken vorderen Ecke aus (Bauteile oben)
pub struct CaseBoard {
    pub id: &'static str,
    pub w: f64,
    pub h: f64,
    pub d: f64,
    pub at: [[f64; 2]; 4],
}

/// Maße wie bei den fertigen Lochbildern (parts/mounts.txt, dort stehen die Quellen); im Test verglichen
pub const CASE_BOARDS: [CaseBoard; 4] = [
    CaseBoard { id: "uno", w: 68.58, h: 53.34, d: 3.2, at: [[13.97, 2.54], [66.04, 7.62], [15.24, 50.8], [66.04, 35.56]] },
    CaseBoard { id: "nano", w: 43.2, h: 18.0, d: 1.8, at: [[1.28, 1.38], [41.92, 1.38], [1.28, 16.62], [41.92, 16.62]] },
    CaseBoard { id: "pi", w: 85.0, h: 56.0, d: 2.7, at: [[3.5, 3.5], [61.5, 3.5], [3.5, 52.5], [61.5, 52.5]] },
    CaseBoard { id: "zero", w: 65.0, h: 30.0, d: 2.7, at: [[3.5, 3.5], [61.5, 3.5], [3.5, 26.5], [61.5, 26.5]] },
];

/// Lüfter: Kantenlänge, Lochabstand, Öffnung (wie parts/mounts.txt)
pub const CASE_FANS: [[f64; 3]; 6] = [[40.0, 32.0, 38.0], [60.0, 50.0, 57.0], [80.0, 71.5, 76.0], [92.0, 82.5, 88.0], [120.0, 105.0, 115.0], [140.0, 124.5, 135.0]];
const FAN_HOLE: f64 = 4.5;
pub const CASE_WALLS: [&str; 4] = ["back", "left", "right", "front"];

/// Lage der Platine im Gehäuse, von oben gesehen in Außenmaßen: Löcher, ihr Ø und der Platz `[x0, y0, x1, y1]`
/// (bei eigenen Abständen nur das Rechteck durch die Lochmitten)
#[derive(Clone, Debug, PartialEq)]
pub struct CaseSpot {
    pub holes: Vec<[f64; 2]>,
    pub d: f64,
    pub rect: [f64; 4],
}

pub fn case_board(o: &BoxOptions) -> Option<CaseSpot> {
    let c = o.case.clone().unwrap_or_default();
    let (bw, bh, hd, at) = if c.board == "own" {
        if !(c.own_x > 0.0 && c.own_y > 0.0 && c.own_d > 0.0) {
            return None;
        }
        (c.own_x, c.own_y, c.own_d, [[0.0, 0.0], [c.own_x, 0.0], [0.0, c.own_y], [c.own_x, c.own_y]])
    } else {
        let b = CASE_BOARDS.iter().find(|b| b.id == c.board)?;
        (b.w, b.h, b.d, b.at)
    };
    let (w, d, _) = outer_size(o);
    let (mx_, my) = (w / 2.0 + c.dx, d / 2.0 + c.dy);
    let quarter = js_round(c.turn / 90.0).rem_euclid(4.0) as i64;
    let spin = |x: f64, y: f64| match quarter {
        1 => [mx_ - y, my + x],
        2 => [mx_ - x, my - y],
        3 => [mx_ + y, my - x],
        _ => [mx_ + x, my + y],
    };
    let holes = at.iter().map(|q| spin(q[0] - bw / 2.0, q[1] - bh / 2.0)).collect();
    let (a, b) = (spin(-bw / 2.0, -bh / 2.0), spin(bw / 2.0, bh / 2.0));
    Some(CaseSpot { holes, d: hd, rect: [mn(a[0], b[0]), mn(a[1], b[1]), mx(a[0], b[0]), mx(a[1], b[1])] })
}

/// Schrauben des Deckels: sie stehen über den Seitenwänden (Wandmitte), der Deckel ragt dafür links und rechts über
#[derive(Clone, Debug, PartialEq)]
pub struct CaseScrews {
    /// Stellen entlang der Tiefe, je Seitenwand
    pub at: Vec<f64>,
    /// Überstand des Deckels links und rechts, Loch im Deckel
    pub over: f64,
    pub hole: f64,
    /// Länge der Schraube
    pub len: f64,
    /// Schlitz in der Wand: Breite für die Schraube und Tiefe; für die Mutter Breite, obere Kante unter dem Rand und Höhe
    pub slot: Option<[f64; 5]>,
}

/// Schrauben, Schlitze und Überstand, oder nichts, wenn die Seitenwände dafür zu kurz oder zu niedrig sind
pub fn case_screws(o: &BoxOptions) -> Option<CaseScrews> {
    let t = mx(0.1, o.t);
    let tool = mx(0.0, o.tool.unwrap_or(0.0));
    let (_, d, h) = outer_size(o);
    let c = o.case.clone().unwrap_or_default();
    // Gewinde, Loch, Überstand, Schlitz, Mutter (Schlüsselweite, Höhe, DIN 934), Halt unter dem Deckel
    let (hole, over, sw, nut, nh, grab): (f64, f64, f64, f64, f64, f64) = match c.screw.as_str() {
        "m4" => (4.5, 5.0, 4.2, 7.0, 3.2, 10.0),
        "wood" => (3.4, 4.0, 0.0, 0.0, 0.0, 12.0),
        _ => (3.4, 4.0, 3.2, 5.5, 2.4, 8.0),
    };
    let len = [10.0, 12.0, 16.0, 20.0, 25.0, 30.0, 35.0, 40.0, 50.0].into_iter().find(|l| *l >= t + grab)?;
    // gefräst sind die Ecken des Schlitzes rund: der Schlitz wird breiter, damit die Mutter trotzdem oben anliegt
    let nw = if nut > 0.0 { nut + 0.1 + tool } else { 0.0 };
    let deep = if nut > 0.0 { len - t + 1.0 + tool / 2.0 } else { len - t };
    let slot = (nut > 0.0).then(|| [mx(sw, if tool > 0.0 { tool + 0.1 } else { 0.0 }), deep, nw, len - t - nh - 1.5, mx(nh + 0.2, if tool > 0.0 { tool + 0.1 } else { 0.0 })]);
    if h < deep + 2.0 * t + 4.0 {
        return None;
    }
    let half = mx(nw, 6.0) / 2.0;
    let e = mx(t + half + 3.0, mn(25.0, d * 0.2));
    let room = d - 2.0 * e;
    let at = if room >= 2.0 * half + 6.0 {
        let n = (room / 150.0).ceil();
        (0..=n as usize).map(|i| e + room * i as f64 / n).collect()
    } else if d >= 2.0 * (t + half + 3.0) {
        vec![d / 2.0]
    } else {
        return None;
    };
    Some(CaseScrews { at, over, hole, len, slot })
}

/// Schlitz mit Quertasche in die gerade Oberkante `y = top` schneiden (Mitte x): Schraube von oben, Mutter von der Seite
fn nut_slot(pts: &mut Vec<Pt2>, top: f64, x: f64, [sw, deep, nw, n0, nh]: [f64; 5]) -> bool {
    let (a, b, na, nb) = (x - sw / 2.0, x + sw / 2.0, x - nw / 2.0, x + nw / 2.0);
    let n = pts.len();
    for i in 0..n {
        let (q, r) = (pts[i], pts[(i + 1) % n]);
        if (q.y - top).abs() > 1e-6 || (r.y - top).abs() > 1e-6 || mn(q.x, r.x) > na || mx(q.x, r.x) < nb {
            continue;
        }
        let (y0, y1, yd) = (top - n0, top - n0 - nh, top - deep);
        let mut ins = vec![p(a, top), p(a, y0), p(na, y0), p(na, y1), p(a, y1), p(a, yd), p(b, yd), p(b, y1), p(nb, y1), p(nb, y0), p(b, y0), p(b, top)];
        if q.x > r.x {
            ins.reverse();
        }
        pts.splice(i + 1..i + 1, ins);
        return true;
    }
    false
}

/// Ausschnitte zusammen in eine Platte, wenn sie im Feld `room` liegen, andere Löcher 2 mm und der Rand 1,5 mm weg sind
fn case_cut(pn: &mut Panel, room: [f64; 4], cuts: Vec<Vec<Pt2>>) -> bool {
    let b = cuts.iter().flatten().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
    let ok = b[0] >= room[0] && b[1] >= room[1] && b[2] <= room[2] && b[3] <= room[3] && hole_free(pn, [b[0] - 1.0, b[2] + 1.0, b[1] - 1.0, b[3] + 1.0]) && cuts.iter().all(|h| clear_inside(&pn.pts, h, 1.5));
    if ok {
        pn.holes.get_or_insert_with(Vec::new).extend(cuts);
    }
    ok
}

/// Schutzgitter: Ringe aus je vier Bogenschlitzen (Öffnung ≤ 5 mm) um eine volle Mitte, vier Stege nach außen
fn fan_grill(cx: f64, cy: f64, r: f64, tool: f64) -> Vec<Vec<Pt2>> {
    let web = 2.5;
    let spoke = 3.5;
    let hub = mx(6.0, r * 0.2);
    let n = mx(1.0, ((r - hub + web) / (mx(5.0, tool + 0.3) + web)).floor());
    let gap = (r - hub + web) / n - web;
    let mut out = vec![];
    for k in 0..n as usize {
        let r0 = hub + k as f64 * (gap + web);
        let r1 = r0 + gap;
        let off = |r: f64| (spoke / 2.0 / r).asin();
        for s in 0..4 {
            let base = PI / 4.0 + s as f64 * PI / 2.0;
            let m = 14;
            let arc = |r: f64, back: bool| -> Vec<Pt2> {
                let (a, b) = (base + off(r), base + PI / 2.0 - off(r));
                (0..=m)
                    .map(|i| {
                        let i = if back { m - i } else { i };
                        let an = a + (b - a) * i as f64 / m as f64;
                        p(cx + r * cos(an), cy + r * sin(an))
                    })
                    .collect()
            };
            out.push([arc(r1, false), arc(r0, true)].concat());
        }
    }
    out
}

/// was im Elektronik-Gehäuse keinen Platz hatte
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaseMiss {
    pub board: bool,
    pub fan: bool,
    pub cables: usize,
    pub plug: bool,
    pub vents: bool,
}

/// … nachgerechnet für die Hinweise im Fenster
pub fn case_missing(o: &BoxOptions) -> CaseMiss {
    let t = mx(0.1, o.t);
    let (w, d, h) = outer_size(o);
    let mut ps = raw_panels(&BoxOptions { inner: false, w, d, h, kind: Some("open".into()), base: None, card_on: None, stack: None, ins_cols: None, ins_rows: None, ..o.clone() });
    let mut miss = case_extras(&mut ps, o, w, d, h, t);
    // Bohrungen der Platine am fertigen Boden zählen: auch Füße und Sockel können eine verdrängen
    if let Some(b) = case_board(o) {
        let all = raw_panels(o);
        let mid: Vec<[f64; 2]> = all.iter().filter(|p| p.name == "bottom").flat_map(|p| p.holes.iter().flatten()).map(|hl| {
            let n = hl.len().max(1) as f64;
            [hl.iter().map(|q| q.x).sum::<f64>() / n, hl.iter().map(|q| q.y).sum::<f64>() / n]
        }).collect();
        miss.board = b.holes.iter().any(|q| !mid.iter().any(|m| hypot2(m[0] - q[0], m[1] - q[1]) < 1e-3));
    }
    miss
}

/// Elektronik-Gehäuse: Deckel zum Anschrauben, Schlitze für die Muttern und alle Öffnungen. Was nicht passt, fehlt
fn case_extras(panels: &mut Vec<Panel>, o: &BoxOptions, w: f64, d: f64, h: f64, t: f64) -> CaseMiss {
    let mut miss = CaseMiss::default();
    let c = o.case.clone().unwrap_or_default();
    let tool = mx(0.0, o.tool.unwrap_or(0.0));
    let Some(sc) = case_screws(o) else { return miss };
    let lw = w + 2.0 * sc.over;
    let mut lid = Panel { at: Some(flat(-sc.over, 0.0, h)), ..panel("caseLid", lw, d, round_rect(0.0, 0.0, lw, d, 3.0, None)) };
    lid.holes = Some(sc.at.iter().flat_map(|&y| [sc.over + t / 2.0, lw - sc.over - t / 2.0].map(|x| circle(x, y, sc.hole / 2.0, 32))).collect());
    if let Some(s) = sc.slot {
        for n in ["left", "right"] {
            let pn = find(panels, n);
            for &y in &sc.at {
                nut_slot(&mut pn.pts, h, y, s);
            }
        }
    }
    // Feld im Deckel und in den Wänden, hinter dem innen Platz ist (nicht über Wänden und Boden)
    let lid_room = [sc.over + t + 1.0, t + 1.0, lw - sc.over - t - 1.0, d - t - 1.0];
    let wall = |pn: &Panel| [t + 1.0, t + 1.0, pn.w - t - 1.0, pn.h - 1.5];
    if CASE_WALLS.contains(&c.plug_on.as_str()) && c.plug_w > 0.0 && c.plug_h > 0.0 {
        let pn = find(panels, &c.plug_on);
        // rechts von außen gesehen: hinten und links läuft die Platte andersherum
        let k = if matches!(c.plug_on.as_str(), "back" | "left") { -1.0 } else { 1.0 };
        let (x, y) = (pn.w / 2.0 + k * c.plug_x, t + c.plug_z);
        let room = wall(pn);
        miss.plug = !case_cut(pn, room, vec![rect(x - c.plug_w / 2.0, y, x + c.plug_w / 2.0, y + c.plug_h)]);
    }
    // die nächste freie Stelle neben x (höchstens `far` weit weg)
    let near = |x: f64, far: f64| (0..=(far / 2.0) as i64).flat_map(move |i| [x - 2.0 * i as f64, x + 2.0 * i as f64]);
    if let Some([size, sp, op]) = CASE_FANS.iter().copied().find(|f| f[0] == c.fan) {
        let cuts = |x: f64, y: f64| {
            let mut v = if c.grill { fan_grill(x, y, op / 2.0, tool) } else { vec![circle(x, y, op / 2.0, 96)] };
            v.extend([[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]].map(|[i, j]| circle(x + i * sp / 2.0, y + j * sp / 2.0, FAN_HOLE / 2.0, 24)));
            v
        };
        let fits = |x: f64, y: f64, r: [f64; 4]| x - size / 2.0 >= r[0] && x + size / 2.0 <= r[2] && y - size / 2.0 >= r[1] && y + size / 2.0 <= r[3];
        if CASE_WALLS.contains(&c.fan_on.as_str()) {
            let pn = find(panels, &c.fan_on);
            let room = wall(pn);
            let y = (room[1] + room[3]) / 2.0;
            miss.fan = !near(pn.w / 2.0, pn.w / 2.0).any(|x| fits(x, y, room) && case_cut(pn, room, cuts(x, y)));
        } else {
            miss.fan = !(fits(lw / 2.0, d / 2.0, lid_room) && case_cut(&mut lid, lid_room, cuts(lw / 2.0, d / 2.0)));
        }
    }
    if c.cables >= 1.0 && c.cable_d > 0.0 && CASE_WALLS.contains(&c.cable_on.as_str()) {
        let n = mn(12.0, js_round(c.cables));
        let r = c.cable_d / 2.0;
        let pn = find(panels, &c.cable_on);
        let room = wall(pn);
        let step = pn.w / (n + 1.0);
        for i in 1..=n as usize {
            if !near(step * i as f64, step / 2.0).any(|x| case_cut(pn, room, vec![circle(x, t + r + 6.0, r, 48)])) {
                miss.cables += 1;
            }
        }
    }
    if c.vents {
        let sw = mx(3.0, tool + 0.2);
        let pitch = sw + 5.0;
        let len = mn(45.0, (h - t) * 0.45);
        miss.vents = true;
        for n in ["left", "right"] {
            let pn = find(panels, n);
            let field = pn.w - 2.0 * t - 12.0 - sw;
            if field < 0.0 || len < 2.0 * sw {
                continue;
            }
            let k = (field / pitch).floor();
            let room = wall(pn);
            for i in 0..=k as usize {
                let x = pn.w / 2.0 + (i as f64 - k / 2.0) * pitch;
                // stehender Schlitz: der liegende mit vertauschten Achsen (Reihenfolge umgedreht, damit die Richtung bleibt)
                let v: Vec<Pt2> = slot(t + (h - t) / 2.0, x, len, sw).iter().rev().map(|q| p(q.y, q.x)).collect();
                if case_cut(pn, room, vec![v]) {
                    miss.vents = false;
                }
            }
        }
    }
    if let Some(b) = case_board(o) {
        let bot = find(panels, "bottom");
        let r = b.d / 2.0;
        // die ganze Platine muss zwischen die Wände passen, sonst keine Bohrung
        let pad = if c.board == "own" { r + 1.0 } else { 0.5 };
        if b.rect[0] - pad >= t && b.rect[1] - pad >= t && b.rect[2] + pad <= w - t && b.rect[3] + pad <= d - t {
            for q in &b.holes {
                case_cut(bot, [t, t, w - t, d - t], vec![circle(q[0], q[1], r, 32)]);
            }
        }
    }
    panels.push(lid);
    miss
}

/// Flaschen- und Werkzeugträger (Art „caddy“): offene Kiste mit Fächern und hohem Griff – ein Brett in der Mitte mit
/// Griffloch, oder ein Rundstab zwischen zwei spitz zulaufenden Seitenwänden
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct CaddyOpts {
    /// Griff: "board" Brett, "rod" Rundstab
    pub grip: String,
    /// Fächer nebeneinander, beim Rundstab auch hintereinander (beim Brett immer zwei Reihen)
    pub cols: f64,
    pub rows: f64,
    /// so weit steht der Griff über dem Rand der Kiste (mm)
    pub up: f64,
    /// Ø des Rundstabs (mm)
    pub rod: f64,
    /// Brett: zwei aufgeleimte Platten machen den Griff dicker
    pub pads: bool,
}
impl Default for CaddyOpts {
    fn default() -> Self {
        CaddyOpts { grip: "board".into(), cols: 3.0, rows: 1.0, up: 120.0, rod: 20.0, pads: true }
    }
}

/// Maße des Trägers, die auch das Fenster zeigt
#[derive(Clone, Debug, PartialEq)]
pub struct CaddyPlan {
    pub cols: usize,
    pub rows: usize,
    /// ein Fach innen (x, y)
    pub cell: [f64; 2],
    /// ganze Höhe mit Griff
    pub top: f64,
    /// Griffloch im Brett: Länge, Höhe, Mitte (z); None = kein Platz oder Rundstab
    pub hole: Option<[f64; 3]>,
    /// Rundstab: Ø, Mitte (z), Radius der Rundung ringsum; None = kein Platz oder Brett
    pub rod: Option<[f64; 3]>,
}

/// Rand der aufgeleimten Griffplatten um das Griffloch
const PAD_RIM: f64 = 12.0;

pub fn caddy_plan(o: &BoxOptions) -> CaddyPlan {
    let k = o.caddy.clone().unwrap_or_default();
    let t = mx(0.1, o.t);
    let (w, d, h) = outer_size(o);
    let n = |v: f64, max: f64| if v.is_finite() { js_round(v).clamp(1.0, max) } else { 1.0 };
    let board = k.grip != "rod";
    let (cols, rows) = (n(k.cols, 8.0), if board { 2.0 } else { n(k.rows, 4.0) });
    let cell = [(w - 2.0 * t - (cols - 1.0) * t) / cols, (d - 2.0 * t - (rows - 1.0) * t) / rows];
    let up = if k.up.is_finite() { k.up.clamp(0.0, 1000.0) } else { 120.0 };
    let mut out = CaddyPlan { cols: cols as usize, rows: rows as usize, cell, top: h, hole: None, rod: None };
    if board {
        // Griffloch: Platz für eine Hand, darüber ein Steg, darunter Luft bis über die Trennwände (auch für die Griffplatten)
        let (hg, strap) = (28.0, mx(15.0, 2.0 * t));
        let up = mx(up, strap + hg + PAD_RIM + 3.0);
        out.top = h + up;
        let len = mn(110.0, w - 2.0 * t - 40.0);
        if len >= 1.5 * hg {
            out.hole = Some([len, hg, out.top - strap - hg / 2.0]);
        }
    } else {
        let rod = if k.rod.is_finite() { k.rod.clamp(4.0, 60.0) } else { 20.0 };
        let r = mn(rod / 2.0 + mx(10.0, 2.0 * t), (d - 2.0 * t) / 2.0);
        if r >= rod / 2.0 + 5.0 {
            let up = mx(up, r + rod / 2.0 + 10.0);
            out.top = h + up;
            out.rod = Some([rod, out.top - r, r]);
        }
    }
    out
}

/// Umriss von `b` (rechts) nach `a` (links) oben herum, straff über die Kreise (Mitte, Radius) gespannt; ohne `a` und `b`
fn taut_over(a: Pt2, b: Pt2, circles: &[(f64, f64, f64)]) -> Vec<Pt2> {
    let mut q = vec![a, b];
    for &(cx, cy, r) in circles {
        q.extend((0..=36).map(|i| { let an = PI * i as f64 / 36.0; p(cx + r * cos(an), cy + r * sin(an)) }));
    }
    q.sort_by(|m, n| m.x.total_cmp(&n.x).then(m.y.total_cmp(&n.y)));
    let side = |list: &mut dyn Iterator<Item = Pt2>| {
        let mut out: Vec<Pt2> = vec![];
        for c in list {
            while out.len() >= 2 {
                let (m, n) = (out[out.len() - 2], out[out.len() - 1]);
                if (n.x - m.x) * (c.y - n.y) - (n.y - m.y) * (c.x - n.x) > 1e-9 {
                    break;
                }
                out.pop();
            }
            out.push(c);
        }
        out
    };
    // von rechts nach links (gegen den Uhrzeiger) ist die obere Hälfte der Hülle
    let up = side(&mut q.iter().rev().copied());
    let near = |m: &Pt2, n: Pt2| (m.x - n.x).hypot(m.y - n.y) < 1e-6;
    up.into_iter().filter(|c| !near(c, a) && !near(c, b)).collect()
}

/// Stufen-Organizer: Reihen hintereinander, jede höher als die davor
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StepOpts {
    /// Anzahl der Reihen (2 … 5)
    pub rows: f64,
    /// Höhe der vorderen Reihe in % der ganzen Höhe
    pub low: f64,
    /// Fächer je Reihe, die vordere zuerst
    pub cols: [f64; 5],
}
impl Default for StepOpts {
    fn default() -> Self {
        StepOpts { rows: 3.0, low: 45.0, cols: [2.0, 3.0, 4.0, 4.0, 4.0] }
    }
}
pub struct StepPlan {
    /// je Reihe, vorne zuerst: Fächer, Höhe der Wände über dem Tisch, Breite eines Fachs
    pub rows: Vec<(usize, f64, f64)>,
    /// Tiefe eines Fachs
    pub depth: f64,
}
pub fn steps_plan(o: &BoxOptions) -> StepPlan {
    let k = o.steps.clone().unwrap_or_default();
    let t = mx(0.1, o.t);
    let (w, d, h) = outer_size(o);
    let whole = |v: f64, lo: f64, hi: f64| if v.is_finite() { js_round(v).clamp(lo, hi) } else { lo };
    let n = whole(k.rows, 2.0, 5.0) as usize;
    let pct = if k.low.is_finite() { k.low.clamp(10.0, 90.0) } else { 45.0 };
    // die Front muss hoch genug für ihre Zinken sein und niedriger als die Rückwand
    let lo = mn(mx(h * pct / 100.0, 4.0 * t + 2.0), 0.9 * h);
    let rows = (0..n)
        .map(|i| {
            let c = whole(k.cols[i], 1.0, 12.0);
            (c as usize, lo + (h - lo) * i as f64 / (n - 1) as f64, (w - 2.0 * t - (c - 1.0) * t) / c)
        })
        .collect();
    StepPlan { rows, depth: (d - 2.0 * t - (n - 1) as f64 * t) / n as f64 }
}

/// Spender: Vorrat oben, schräge Rampe, vorne eine Schale zum Herausnehmen
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FeederOpts {
    /// Kammern nebeneinander (1 … 6)
    pub cols: f64,
    /// Tiefe der Schale vorne, innen (mm)
    pub tray: f64,
    /// Höhe der Front (mm über dem Tisch)
    pub lip: f64,
    /// lichte Öffnung zwischen Rampe und Vorderwand des Vorrats (mm)
    pub gap: f64,
    /// Neigung der Rampe in Grad (20 … 50)
    pub angle: f64,
    /// Deckel zum Abheben
    pub lid: bool,
}
impl Default for FeederOpts {
    fn default() -> Self {
        FeederOpts { cols: 1.0, tray: 25.0, lip: 15.0, gap: 18.0, angle: 30.0, lid: true }
    }
}
/// Maße des Spenders; Höhen über dem Tisch, Tiefen ab der Vorderkante
pub struct FeederPlan {
    pub cols: usize,
    /// Breite einer Kammer
    pub cw: f64,
    /// Inhalt einer Kammer (ml), ohne Schale
    pub ml: f64,
    /// so hoch muss die Kiste außen mindestens sein
    pub min_h: f64,
    /// passt alles?
    pub ok: bool,
    /// Vorderseite der Vorratswand, davor Holz der Seiten für deren Schlitze
    wall: f64,
    edge: f64,
    lip: f64,
    tan: f64,
    cos: f64,
    /// Unterkante der Vorratswand, Oberkante der Trennwände
    low: f64,
    top: f64,
}
impl FeederPlan {
    /// Mittellinie der Rampe bei der Tiefe y
    fn mid(&self, y: f64, t: f64) -> f64 {
        1.5 * t + 0.3 + (y - self.wall) * self.tan
    }
    /// Oberseite der Rampe bei der Tiefe y
    fn over(&self, y: f64, t: f64) -> f64 {
        self.mid(y, t) + t / 2.0 / self.cos
    }
}
pub fn feeder_plan(o: &BoxOptions) -> FeederPlan {
    let (k, z) = (o.feeder.clone().unwrap_or_default(), FeederOpts::default());
    let t = mx(0.1, o.t);
    let (w, d, h) = outer_size(o);
    let num = |v: f64, lo: f64, hi: f64, d: f64| if v.is_finite() { v.clamp(lo, hi) } else { d };
    let cols = js_round(num(k.cols, 1.0, 6.0, 1.0));
    let a = num(k.angle, 20.0, 50.0, z.angle) * PI / 180.0;
    let wall = t + num(k.tray, 10.0, 300.0, z.tray);
    let mut pl = FeederPlan {
        cols: cols as usize,
        cw: (w - 2.0 * t - (cols - 1.0) * t) / cols,
        ml: 0.0,
        min_h: 0.0,
        ok: false,
        wall,
        edge: wall - mx(t, 5.0),
        lip: 0.0,
        tan: jsmath::tan(a),
        cos: cos(a),
        low: 0.0,
        top: if k.lid { h - t - 0.2 } else { h },
    };
    pl.low = pl.over(wall + t, t) + num(k.gap, 5.0, 150.0, z.gap) / pl.cos;
    // die Front braucht Platz für ihre Zinken; höher als die Öffnung nur, wenn es nicht anders geht
    pl.lip = mx(mn(num(k.lip, 5.0, 300.0, z.lip), pl.low), mx(4.0 * t + 2.0, 0.1 * h));
    let back = pl.over(d - t, t);
    pl.min_h = mx(pl.low + mx(4.0 * t + 2.0, 14.0), back + mx(3.0 * t, 8.0) + (h - pl.top)).ceil();
    let room = d - 2.0 * t - (wall + t);
    pl.ok = pl.cw >= 10.0 && room >= 10.0 && h >= pl.min_h - 1e-9 && pl.lip < 0.9 * h && pl.edge > t;
    let depth = room + t;
    pl.ml = mx(0.0, depth * (pl.top - (pl.over(wall + t, t) + back) / 2.0) * pl.cw / 1000.0);
    pl
}

fn feeder_panels(o: &BoxOptions) -> Vec<Panel> {
    let pl = feeder_plan(o);
    let t = mx(0.1, o.t);
    let f = mx(t, o.finger);
    let (w, d, h) = outer_size(o);
    // Gehäuse wie beim Sichtlagerkasten, die Seiten: hinter der Schale voll hoch, davor schräg zur Front hinunter
    let body = BoxOptions { inner: false, w, d, h, kind: Some("bin".into()), file_low: Some(100.0 * pl.lip / h), file_cut: Some("straight".into()), hang: None, card_on: None, ..o.clone() };
    let mut ps = raw_panels(&body);
    if !pl.ok {
        return ps;
    }
    let (s, lid) = (pl.wall, pl.top < h);
    let (ramp, mut slots) = ramp_plate("feedRamp", p(d - t, pl.mid(d - t, t)), p(s, pl.mid(s, t)), w - 2.0 * t, t, f);
    // Zapfen der Vorratswand in den Seiten
    let hw = h - pl.low;
    let (a, b) = (pl.low + 0.25 * hw, pl.low + 0.75 * hw);
    slots.push(rect(s, a, s + t, b));
    for name in ["left", "right"] {
        let pn = find(&mut ps, name);
        if let Some(i) = pn.pts.iter().position(|q| (q.x - (d - t)).abs() < 1e-6 && (q.y - h).abs() < 1e-6) {
            pn.pts.splice(i + 1..i + 1, [p(pl.edge, h), p(pl.edge, mx(pl.lip, pl.low))]);
        }
        pn.holes = Some(slots.clone());
    }
    // Trennwände: stehen in der Schale auf dem Boden, dahinter auf der Rampe; mit der Vorratswand über Kreuz gesteckt
    let xs: Vec<f64> = (1..pl.cols).map(|k| t + k as f64 * pl.cw + (k - 1) as f64 * t).collect();
    let lap = (pl.low + pl.top) / 2.0;
    let (r0, r1) = (pl.over(s, t) + 0.2, pl.over(d - t, t) + 0.2);
    let ftab = (t + 0.3 * (pl.lip - t), t + 0.7 * (pl.lip - t));
    let btab = (r1 + 0.3 * (pl.top - r1), r1 + 0.7 * (pl.top - r1));
    find(&mut ps, "front").holes = Some(xs.iter().map(|&x| rect(x, ftab.0, x + t, ftab.1)).collect());
    find(&mut ps, "back").holes = Some(xs.iter().map(|&x| rect(x, btab.0, x + t, btab.1)).collect());
    let mut pts = vec![p(t, 0.0)];
    for &x in &xs {
        pts.extend([p(x, 0.0), p(x, lap - pl.low), p(x + t, lap - pl.low), p(x + t, 0.0)]);
    }
    pts.extend([p(w - t, 0.0), p(w - t, a - pl.low), p(w, a - pl.low), p(w, b - pl.low), p(w - t, b - pl.low), p(w - t, hw), p(t, hw), p(t, b - pl.low), p(0.0, b - pl.low), p(0.0, a - pl.low), p(t, a - pl.low)]);
    ps.push(ramp);
    for &x in &xs {
        let side = [
            p(t, t), p(s, t), p(s, r0), p(d - t, r1), p(d - t, btab.0), p(d, btab.0), p(d, btab.1), p(d - t, btab.1), p(d - t, pl.top), p(s + t, pl.top), p(s + t, lap), p(s, lap),
            p(s, mx(pl.low, pl.lip)), p(t, pl.lip), p(t, ftab.1), p(0.0, ftab.1), p(0.0, ftab.0), p(t, ftab.0),
        ];
        ps.push(Panel { at: Some(along(x, 0.0, t)), ..panel("feedDiv", d, pl.top - t, side.iter().map(|q| p(q.x, q.y - t)).collect()) });
    }
    ps.push(Panel { at: Some(across(0.0, s, pl.low)), ..panel("feedFront", w, hw, pts) });
    // Aufhängung: ein Schlüsselloch in der Mitte der ersten und der letzten Kammer, bei einer Kammer bei 1/4 und 3/4
    if let Some(hd) = hang_of(o) {
        let q = if pl.cols > 1 { pl.cw / 2.0 } else { pl.cw / 4.0 };
        if q > hd / 2.0 + 3.0 {
            for x in [t + q, w - t - q] {
                keyhole(&mut ps, x, [r1, if lid { h - t } else { h }], d, t, hd, "back");
            }
        }
    }
    if lid {
        let c = 0.2;
        let (iw, id) = (w - 2.0 * t - 2.0 * c, d - 2.0 * t - s - 2.0 * c);
        ps.push(Panel { at: Some(flat(0.0, pl.edge, h)), ..panel("lidOuter", w, d - pl.edge, rect(0.0, 0.0, w, d - pl.edge)) });
        ps.push(Panel { at: Some(flat(t + c, s + t + c, h - t)), ..panel("lidInner", iw, id, rect(0.0, 0.0, iw, id)) });
        add_lid_grip(&mut ps, o, t);
    }
    ps
}

fn steps_panels(o: &BoxOptions) -> Vec<Panel> {
    let pl = steps_plan(o);
    let t = mx(0.1, o.t);
    let (w, d, h) = outer_size(o);
    let n = pl.rows.len();
    let lo = pl.rows[0].1;
    // Gehäuse wie beim Sichtlagerkasten, die Seiten in Stufen statt schräg
    let body = BoxOptions { inner: false, w, d, h, kind: Some("bin".into()), file_low: Some(100.0 * lo / h), file_cut: Some("straight".into()), hang: None, card_on: None, ..o.clone() };
    let mut ps = raw_panels(&body);
    // Anfang der Reihe i; die Zwischenwand i steht davor
    let start = |i: usize| t + i as f64 * (pl.depth + t);
    let near = |q: &Pt2, x: f64, y: f64| (q.x - x).abs() < 1e-6 && (q.y - y).abs() < 1e-6;
    // Zapfen der Zwischenwände in den Seiten: in der Mitte der niedrigeren Reihe davor
    let side_tab = |i: usize| { let m = pl.rows[i - 1].1 - t; (t + 0.3 * m, t + 0.7 * m) };
    for name in ["left", "right"] {
        let pn = find(&mut ps, name);
        if let Some(i) = pn.pts.iter().position(|q| near(q, d - t, h)) {
            let stairs: Vec<Pt2> = (1..n).rev().flat_map(|i| { let y = start(i) - t; [p(y, pl.rows[i].1), p(y, pl.rows[i - 1].1)] }).collect();
            pn.pts.splice(i + 1..i + 1, stairs);
        }
        pn.holes = Some((1..n).map(|i| { let (a, b) = side_tab(i); rect(start(i) - t, a, start(i), b) }).collect());
    }
    // Trennwände einer Reihe: ihre vorderen Zapfen sitzen in der Wand davor unten, die hinteren in der Wand dahinter oben –
    // so treffen sich die Zapfen zweier Reihen in derselben Wand nie. Maße über dem Boden
    let front_tab = |i: usize| { let m = pl.rows[i.max(1) - 1].1 - t; (0.12 * m, 0.4 * m) };
    let back_tab = |i: usize| { let m = pl.rows[i].1 - t; (0.6 * m, 0.88 * m) };
    let xs = |i: usize| { let (c, _, cw) = pl.rows[i]; (1..c).map(move |k| t + k as f64 * cw + (k - 1) as f64 * t) };
    let slots = |i: usize, (a, b): (f64, f64)| -> Vec<Vec<Pt2>> { xs(i).map(|x| rect(x, t + a, x + t, t + b)).collect() };
    find(&mut ps, "front").holes = Some(slots(0, front_tab(0)));
    find(&mut ps, "back").holes = Some(slots(n - 1, back_tab(n - 1)));
    let wi = w - 2.0 * t;
    let foot = mn(wi / 5.0, 25.0);
    let feet = [t + wi * 0.25 - foot / 2.0, t + wi * 0.75 - foot / 2.0];
    find(&mut ps, "bottom").holes = Some((1..n).flat_map(|i| feet.map(|x| rect(x, start(i) - t, x + foot, start(i)))).collect());
    for i in 1..n {
        let hh = pl.rows[i].1;
        let (a, b) = side_tab(i);
        let mut pts = vec![p(t, t)];
        for x in feet {
            pts.extend([p(x, t), p(x, 0.0), p(x + foot, 0.0), p(x + foot, t)]);
        }
        pts.extend([p(w - t, t), p(w - t, a), p(w, a), p(w, b), p(w - t, b), p(w - t, hh), p(t, hh), p(t, b), p(0.0, b), p(0.0, a), p(t, a)]);
        let mut holes = slots(i, front_tab(i));
        holes.extend(slots(i - 1, back_tab(i - 1)));
        ps.push(Panel { holes: Some(holes), at: Some(across(0.0, start(i) - t, 0.0)), ..panel("stepWall", w, hh, pts) });
    }
    for i in 0..n {
        let hh = pl.rows[i].1 - t;
        let ((a, b), (e, f)) = (front_tab(i), back_tab(i));
        let (y0, y1) = (t, t + pl.depth);
        let pts = vec![p(y0, 0.0), p(y1, 0.0), p(y1, e), p(y1 + t, e), p(y1 + t, f), p(y1, f), p(y1, hh), p(y0, hh), p(y0, b), p(0.0, b), p(0.0, a), p(y0, a)];
        for x in xs(i) {
            ps.push(Panel { at: Some(along(x, start(i) - t, t)), ..panel("stepDiv", y1 + t, hh, pts.clone()) });
        }
    }
    ps
}

fn caddy_panels(o: &BoxOptions) -> Vec<Panel> {
    let k = o.caddy.clone().unwrap_or_default();
    let pl = caddy_plan(o);
    let t = mx(0.1, o.t);
    let (w, d, h) = outer_size(o);
    let tray = BoxOptions {
        inner: false,
        w,
        d,
        h,
        kind: Some("tray".into()),
        nx: Some((pl.rows - 1) as f64),
        ny: Some((pl.cols - 1) as f64),
        colsz: even_cells(pl.cols, pl.cell[0], t),
        rowsz: even_cells(pl.rows, pl.cell[1], t),
        ..bare(o)
    };
    let mut ps = raw_panels(&tray);
    if k.grip == "rod" {
        let Some([rod, z, r]) = pl.rod else { return ps };
        for n in ["left", "right"] {
            let pn = find(&mut ps, n);
            // die Oberkante (von hinten nach vorne) wird zum Giebel um den Rundstab
            let m = pn.pts.len();
            let Some(i) = (0..m).find(|&i| (pn.pts[i].y - h).abs() < 1e-9 && (pn.pts[(i + 1) % m].y - h).abs() < 1e-9) else { continue };
            let gable = taut_over(pn.pts[(i + 1) % m], pn.pts[i], &[(d / 2.0, z, r)]);
            pn.pts.splice(i + 1..i + 1, gable);
            pn.h = pl.top;
            pn.holes.get_or_insert_with(Vec::new).push(circle(d / 2.0, z, rod / 2.0 + 0.1, 48));
        }
        return ps;
    }
    // Griffbrett statt der Trennwand längs: es steckt von oben über den Querwänden und mit Zapfen in Seiten und Boden
    let hd = h - t;
    let tab_h = mx(t, hd / 3.0);
    let (tb, te) = (t + (hd - tab_h) / 2.0, t + (hd + tab_h) / 2.0);
    let (x0, x1, ym) = (t, w - t, d / 2.0);
    let mut pts: Vec<Pt2> = vec![];
    let mut feet = vec![];
    let mut a = x0;
    for i in 0..pl.cols {
        let b = if i + 1 < pl.cols { a + pl.cell[0] } else { x1 };
        pts.push(p(a, t));
        if b - a >= 6.0 * t {
            let (m, half) = ((a + b) / 2.0, mn((b - a) / 3.0, 30.0) / 2.0);
            pts.extend([p(m - half, t), p(m - half, 0.0), p(m + half, 0.0), p(m + half, t)]);
            feet.push(rect(m - half, ym - t / 2.0, m + half, ym + t / 2.0));
        }
        pts.push(p(b, t));
        if i + 1 < pl.cols {
            pts.extend([p(b, t + hd / 2.0), p(b + t, t + hd / 2.0)]);
        }
        a = b + t;
    }
    pts.extend([p(x1, tb), p(w, tb), p(w, te), p(x1, te), p(x1, h)]);
    // oben: ein Bügel mit runden Ecken, etwas breiter als das Griffloch
    let half = mn(pl.hole.map_or(40.0, |q| q[0] / 2.0) + 18.0, (x1 - x0) / 2.0);
    let r = mn(20.0, half);
    pts.extend(taut_over(p(x0, h), p(x1, h), &[(w / 2.0 - half + r, pl.top - r, r), (w / 2.0 + half - r, pl.top - r, r)]));
    pts.extend([p(x0, h), p(x0, te), p(0.0, te), p(0.0, tb), p(x0, tb)]);
    let hole = pl.hole.map(|[len, hg, z]| slot(w / 2.0, z, len, hg));
    let board = Panel { holes: Some(hole.iter().cloned().collect()), at: Some(across(0.0, ym - t / 2.0, 0.0)), ..panel("caddyBoard", w, pl.top, pts) };
    find(&mut ps, "bottom").holes = Some(feet);
    let i = ps.iter().position(|q| q.name == "divX").unwrap_or(ps.len());
    if i < ps.len() {
        ps[i] = board;
    } else {
        ps.push(board);
    }
    // die Querwände sind dafür von oben geschlitzt
    for pn in ps.iter_mut().filter(|q| q.name == "divY") {
        pn.pts = pn.pts.iter().rev().map(|q| p(q.x, hd - q.y)).collect();
    }
    if let Some([len, hg, z]) = pl.hole.filter(|_| k.pads) {
        let (pw, ph) = (len + 2.0 * PAD_RIM, hg + 2.0 * PAD_RIM);
        for y in [ym - 1.5 * t, ym + t / 2.0] {
            ps.push(Panel { holes: Some(vec![slot(pw / 2.0, ph / 2.0, len, hg)]), at: Some(across(w / 2.0 - pw / 2.0, y, z - ph / 2.0)), ..panel("gripPad", pw, ph, slot(pw / 2.0, ph / 2.0, pw, ph)) });
        }
    }
    ps
}

fn money_panels(o: &BoxOptions) -> Vec<Panel> {
    let t = mx(0.1, o.t);
    let m = money_rim(t);
    let (w, _, h) = outer_size(&BoxOptions { kind: Some("money".into()), ..o.clone() });
    let frame = vec![p(0.0, 0.0), p(w, 0.0), p(w, h), p(w - m, h), p(w - m, m), p(m, m), p(m, h), p(0.0, h)];
    let (rx, ry) = ((w - 2.0 * m) * 0.36, (h - 2.0 * m) * 0.3);
    let n = 64;
    let win: Vec<Pt2> = (0..n).map(|i| p(w / 2.0 + rx * cos((2.0 * PI * i as f64) / n as f64), h * 0.46 + ry * sin((2.0 * PI * i as f64) / n as f64))).collect();
    let mut front = Panel { holes: Some(if rx > 4.0 && ry > 4.0 { vec![win] } else { vec![] }), at: Some(flat(0.0, 0.0, 2.0 * t)), ..panel("moneyFront", w, h, rect(0.0, 0.0, w, h)) };
    front_notch(&mut front, 0.0, mn(14.0, h * 0.12));
    vec![
        Panel { at: Some(flat(0.0, 0.0, 0.0)), ..panel("moneyBack", w, h, rect(0.0, 0.0, w, h)) },
        Panel { at: Some(flat(0.0, 0.0, t)), ..panel("moneyFrame", w, h, frame) },
        front,
    ]
}

/// so weit stehen die Buchdeckel vorne und an den Seiten über
fn book_over(o: &BoxOptions) -> f64 {
    mx(1.0, o.overhang.unwrap_or(3.0))
}

fn book_panels(o: &BoxOptions) -> Vec<Panel> {
    let t = mx(0.1, o.t);
    let ov = book_over(o);
    let (w, d, h) = outer_size(&BoxOptions { kind: Some("cabinet".into()), ..o.clone() });
    let (cw, cd) = (w + 2.0 * ov, d + ov);
    let mut out = cabinet_panels(&BoxOptions { shelves: Some(0.0), kind: Some("cabinet".into()), ..o.clone() });
    out.push(Panel { at: Some(flat(-ov, -ov, -t)), ..panel("bookCover", cw, cd, rect(0.0, 0.0, cw, cd)) });
    out.push(Panel { at: Some(flat(-ov, -ov, h)), ..panel("bookCover", cw, cd, rect(0.0, 0.0, cw, cd)) });
    out
}

/// Zapfen auf einer geraden Strecke der Länge L
pub fn tabs_on(l: f64, t: f64, finger: f64) -> Vec<[f64; 2]> {
    if l < 3.0 * t {
        return vec![];
    }
    let mut k = mx(1.0, 2.0 * (l / mx(0.5, finger) / 2.0).floor() + 1.0);
    if k < 3.0 {
        k = 3.0;
    }
    let s = l / k;
    let mut out = vec![];
    let mut i = 1.0;
    while i < k {
        out.push([i * s, (i + 1.0) * s]);
        i += 2.0;
    }
    out
}

struct Bump {
    t: f64,
    finger: f64,
    d: f64,
}
fn round_rect(x0: f64, y0: f64, x1: f64, y1: f64, rad: f64, bump: Option<Bump>) -> Vec<Pt2> {
    let rad = mx(0.0, mn(mn(rad, (x1 - x0) / 2.0), (y1 - y0) / 2.0));
    let (lw, ld) = (x1 - x0 - 2.0 * rad, y1 - y0 - 2.0 * rad);
    struct Side {
        p: Pt2,
        u: Pt2,
        n: Pt2,
        l: f64,
        c: Pt2,
        a0: f64,
    }
    let sides = [
        Side { p: p(x0 + rad, y0), u: p(1.0, 0.0), n: p(0.0, -1.0), l: lw, c: p(x1 - rad, y0 + rad), a0: -90.0 },
        Side { p: p(x1, y0 + rad), u: p(0.0, 1.0), n: p(1.0, 0.0), l: ld, c: p(x1 - rad, y1 - rad), a0: 0.0 },
        Side { p: p(x1 - rad, y1), u: p(-1.0, 0.0), n: p(0.0, 1.0), l: lw, c: p(x0 + rad, y1 - rad), a0: 90.0 },
        Side { p: p(x0, y1 - rad), u: p(0.0, -1.0), n: p(-1.0, 0.0), l: ld, c: p(x0 + rad, y0 + rad), a0: 180.0 },
    ];
    let mut pts = vec![];
    let at = |sd: &Side, s: f64, out: f64| p(sd.p.x + sd.u.x * s + sd.n.x * out, sd.p.y + sd.u.y * s + sd.n.y * out);
    for sd in &sides {
        pts.push(at(sd, 0.0, 0.0));
        if let Some(b) = &bump {
            for [a, bb] in tabs_on(sd.l, b.t, b.finger) {
                pts.extend([at(sd, a, 0.0), at(sd, a, b.d), at(sd, bb, b.d), at(sd, bb, 0.0)]);
            }
        }
        if rad > 0.01 {
            for i in 0..12 {
                let a = ((sd.a0 + (90.0 * i as f64) / 12.0) * PI) / 180.0;
                pts.push(p(sd.c.x + rad * cos(a), sd.c.y + rad * sin(a)));
            }
        }
    }
    let n = pts.len();
    (0..n).filter(|&i| {
        let (q, nq) = (pts[i], pts[(i + 1) % n]);
        hypot2(q.x - nq.x, q.y - nq.y) > 1e-6
    }).map(|i| pts[i]).collect()
}

/// Biegescharnier auf der Strecke x = from … from + span, Wandstreifen y0 … y0 + H
pub fn flex_cuts(from: f64, span: f64, y0: f64, h: f64, t: f64) -> Vec<Vec<Pt2>> {
    let mut lines = vec![];
    let g = mx(2.0, t);
    let step = mn(2.5, mx(1.0, t * 0.5));
    let cut = |x: f64, a: f64, b: f64, lines: &mut Vec<Vec<Pt2>>| {
        if b - a > 1.0 {
            lines.push(vec![p(x, y0 + a), p(x, y0 + b)]);
        }
    };
    let n = mx(2.0, js_round(span / step));
    let mut j = 0.0;
    while j < n {
        let x = from + ((j + 0.5) * span) / n;
        if j % 2.0 == 0.0 {
            cut(x, g, h / 2.0 - g / 2.0, &mut lines);
            cut(x, h / 2.0 + g / 2.0, h - g, &mut lines);
        } else {
            cut(x, 0.0, h / 4.0 - g / 2.0, &mut lines);
            cut(x, h / 4.0 + g / 2.0, (3.0 * h) / 4.0 - g / 2.0, &mut lines);
            cut(x, (3.0 * h) / 4.0 + g / 2.0, h, &mut lines);
        }
        j += 1.0;
    }
    lines
}

/// Abschnitt der gebogenen Wand: gerades Stück oder Bogen (`bend`), mit den Zinken-Lücken
struct Sec {
    l: f64,
    bend: bool,
    tabs: Vec<[f64; 2]>,
}
/// Wandstreifen der gebogenen Kisten: er beginnt in der Mitte einer langen Seite (Naht) und läuft links herum
struct FlexStrip {
    t: f64,
    w: f64,
    d: f64,
    h: f64,
    /// Eckenradius außen
    r: f64,
    /// gerade Strecken: vorne, rechts, hinten, links
    straight: [f64; 4],
    /// Länge eines Bogens
    arc: f64,
    seam_side: usize,
    /// Stelle der Naht auf ihrer Seite
    sp: f64,
    secs: Vec<Sec>,
}
fn flex_strip(o: &BoxOptions) -> FlexStrip {
    let t = mx(0.1, o.t);
    let f = mx(t, o.finger);
    let (w, d, h) = outer_size(&BoxOptions { kind: Some("flex".into()), ..o.clone() });
    let r = mx(t + 1.0, mn(mn(o.radius.unwrap_or(15.0), w / 2.0), d / 2.0));
    let (lw, ld) = (w - 2.0 * r, d - 2.0 * r);
    let arc = (PI / 2.0) * (r - t / 2.0);
    let straight = [lw, ld, lw, ld];
    let seam_side = if lw >= ld { 2 } else { 3 };
    let order = [seam_side, (seam_side + 1) % 4, (seam_side + 2) % 4, (seam_side + 3) % 4, seam_side];
    let mut secs: Vec<Sec> = vec![];
    let ls = straight[seam_side];
    let tabs_s = tabs_on(ls, t, f);
    let mut sp = ls / 2.0;
    if !tabs_s.is_empty() {
        let mut gaps = vec![tabs_s[0][0] / 2.0];
        for i in 0..tabs_s.len() {
            gaps.push((tabs_s[i][1] + if i + 1 < tabs_s.len() { tabs_s[i + 1][0] } else { ls }) / 2.0);
        }
        sp = gaps[1..].iter().fold(gaps[0], |best, &x| if (x - ls / 2.0).abs() < (best - ls / 2.0).abs() { x } else { best });
    }
    for (i, &side) in order.iter().enumerate() {
        let l = straight[side];
        let all = tabs_on(l, t, f);
        if i == 0 {
            secs.push(Sec { l: l - sp, bend: false, tabs: all.iter().filter(|[a2, _]| *a2 > sp).map(|[a2, b2]| [a2 - sp, b2 - sp]).collect() });
        } else if i == 4 {
            secs.push(Sec { l: sp, bend: false, tabs: all.iter().filter(|[_, b2]| *b2 < sp).copied().collect() });
        } else {
            secs.push(Sec { l, bend: false, tabs: all });
        }
        if i < 4 {
            secs.push(Sec { l: arc, bend: true, tabs: vec![] });
        }
    }
    FlexStrip { t, w, d, h, r, straight, arc, seam_side, sp, secs }
}
/// so weit greifen die Puzzle-Zapfen der Naht ineinander
fn flex_knob(t: f64) -> f64 {
    mx(4.0, 2.0 * t)
}
fn flex_panels(o: &BoxOptions) -> Vec<Panel> {
    let f = mx(mx(0.1, o.t), o.finger);
    let c = 0.2;
    let FlexStrip { t, w, d, h, r, secs, .. } = flex_strip(o);
    let rw = mx(6.0, 2.0 * t + 2.0);
    let mut panels = vec![];
    let plate = || round_rect(t, t, w - t, d - t, r - t, Some(Bump { t, finger: f, d: t }));
    panels.push(Panel { at: Some(flat(0.0, 0.0, 0.0)), ..panel("bottom", w, d, plate()) });
    let hole = round_rect(t + rw, t + rw, w - t - rw, d - t - rw, mx(0.5, r - t - rw), None);
    panels.push(Panel { holes: Some(vec![hole]), at: Some(flat(0.0, 0.0, h - t)), ..panel("flexRing", w, d, plate()) });
    let len = secs.iter().fold(0.0, |n, q| n + q.l);
    let mut lines: Vec<Vec<Pt2>> = vec![];
    let mut notches: Vec<[f64; 2]> = vec![];
    let mut s0 = 0.0;
    for sec in &secs {
        if !sec.bend {
            for [a2, b2] in &sec.tabs {
                notches.push([s0 + a2, s0 + b2]);
            }
        } else {
            let m = mn(mn(t, s0), len - s0 - sec.l);
            lines.extend(flex_cuts(s0 - m, sec.l + 2.0 * m, 0.0, h, t));
        }
        s0 += sec.l;
    }
    let kd = flex_knob(t);
    let (hw, nw) = (kd * 1.3, kd * 0.75);
    let free = h - 2.0 * t - 4.0;
    let n_k = mx(1.0, mn(4.0, (free / (2.6 * hw)).floor())) as usize;
    let knobs: Vec<f64> = (0..n_k).map(|i| t + 2.0 + (free * (i as f64 + 0.5)) / n_k as f64).collect();
    let mut pts = vec![p(0.0, 0.0)];
    for [a2, b2] in &notches {
        pts.extend([p(*a2, 0.0), p(*a2, t), p(*b2, t), p(*b2, 0.0)]);
    }
    pts.push(p(len, 0.0));
    for &yc in &knobs {
        pts.extend([p(len, yc - nw / 2.0), p(len + kd, yc - hw / 2.0), p(len + kd, yc + hw / 2.0), p(len, yc + nw / 2.0)]);
    }
    pts.push(p(len, h));
    for [a2, b2] in notches.iter().rev() {
        pts.extend([p(*b2, h), p(*b2, h - t), p(*a2, h - t), p(*a2, h)]);
    }
    pts.push(p(0.0, h));
    for &yc in knobs.iter().rev() {
        pts.extend([p(0.0, yc + nw / 2.0), p(kd, yc + hw / 2.0), p(kd, yc - hw / 2.0), p(0.0, yc - nw / 2.0)]);
    }
    let n = pts.len();
    let clean: Vec<Pt2> = (0..n).filter(|&i| {
        let (q, nq) = (pts[i], pts[(i + 1) % n]);
        hypot2(q.x - nq.x, q.y - nq.y) > 1e-6
    }).map(|i| pts[i]).collect();
    panels.push(Panel { lines: Some(lines), wrap: Some(Wrap { lp: round_rect(t / 2.0, t / 2.0, w - t / 2.0, d - t / 2.0, r - t / 2.0, None), z0: 0.0, z1: h, along_x: false, seam: None }), ..panel("flexWall", len + kd, h, clean) });
    if o.kind.as_deref() != Some("flexcup") {
        panels.push(Panel { at: Some(flat(0.0, 0.0, h)), ..panel("lidOuter", w, d, round_rect(0.0, 0.0, w, d, r, None)) });
        let iw = w - 2.0 * (t + rw) - 2.0 * c;
        let id = d - 2.0 * (t + rw) - 2.0 * c;
        panels.push(Panel { at: Some(flat(t + rw + c, t + rw + c, h - t)), ..panel("lidInner", iw, id, round_rect(0.0, 0.0, iw, id, mx(0.5, r - t - rw - c), None)) });
        add_lid_grip(&mut panels, o, t);
    }
    panels
}

#[allow(dead_code)] // deg: nur für dice_angle
struct Dice {
    k: f64,
    ze: f64,
    z3lo: f64,
    z3hi: f64,
    z2lo: f64,
    z2hi: f64,
    z1lo: f64,
    z1hi: f64,
    deg: f64,
}
fn dice_tan_max() -> f64 {
    jsmath::tan((35.0 * PI) / 180.0)
}
fn dice_tan_min() -> f64 {
    jsmath::tan((20.0 * PI) / 180.0)
}
fn dice_levels(t: f64, di: f64, h: f64) -> Dice {
    let (k, g) = (0.6, 26.0 + t);
    let ze = 2.0 * t + 1.0;
    let z3lo = ze - t / 2.0;
    let tan3 = (h - t - 15.0 - z3lo - 2.0 * g) / ((4.0 * k - 1.0) * di);
    let tan2 = (h - t / 2.0 - 2.0 - z3lo - g) / (2.0 * k * di);
    let tan = if tan3 >= dice_tan_min() { mn(tan3, dice_tan_max()) } else { mx(dice_tan_min(), mn(tan2, dice_tan_max())) };
    let z3hi = z3lo + di * tan;
    let z2lo = z3lo + k * di * tan + g;
    let z2hi = z2lo + k * di * tan;
    let z1lo = z2hi - (1.0 - k) * di * tan + g;
    let z1hi = z1lo + k * di * tan;
    Dice { k, ze, z3lo, z3hi, z2lo, z2hi, z1lo, z1hi, deg: (jsmath::atan(tan) * 180.0) / PI }
}
/// Würfelturm: Mindesthöhe außen (mm, aufgerundet). Im Fenster nur für Hinweise im Dialog: nur vom Test verglichen
#[allow(dead_code)]
pub fn dice_min_height(o: &BoxOptions) -> f64 {
    let t = mx(0.1, o.t);
    let di = outer_size(&BoxOptions { kind: Some("dice".into()), ..o.clone() }).1 - 2.0 * t;
    (t / 2.0 + 2.0 + (2.0 * t + 1.0 - t / 2.0) + 2.0 * 0.6 * di * dice_tan_min() + 26.0 + t).ceil()
}
/// Würfelturm: Neigung der Rampen in Grad (nur Anzeige, nur vom Test verglichen)
#[allow(dead_code)]
pub fn dice_angle(o: &BoxOptions) -> f64 {
    let t = mx(0.1, o.t);
    let (_, d, h) = outer_size(&BoxOptions { kind: Some("dice".into()), ..o.clone() });
    dice_levels(t, d - 2.0 * t, h).deg
}

/// schräge Platte zwischen den Seitenwänden, Mittellinie von `pp` nach `q` (Seitenansicht), innen `wi` breit; dazu die
/// Schlitze in den Seiten
fn ramp_plate(name: &str, pp: Pt2, q: Pt2, wi: f64, t: f64, f: f64) -> (Panel, Vec<Vec<Pt2>>) {
    let l = hypot2(q.x - pp.x, q.y - pp.y);
    let (ux, uy) = ((q.x - pp.x) / l, (q.y - pp.y) / l);
    let d0 = (t / 2.0) * (uy / ux).abs() + 0.25;
    let lr = l - 2.0 * d0;
    let tabs = tabs_on(lr, t, f);
    let mut slots: Vec<Vec<Pt2>> = vec![];
    for [a, b] in &tabs {
        slots.push([[*a, -1.0], [*b, -1.0], [*b, 1.0], [*a, 1.0]].iter().map(|&[s, n]| p(pp.x + ux * (d0 + s) - uy * n * t / 2.0, pp.y + uy * (d0 + s) + ux * n * t / 2.0)).collect());
    }
    let mut pts = vec![p(0.0, t)];
    for [a, b] in &tabs {
        pts.extend([p(*a, t), p(*a, 0.0), p(*b, 0.0), p(*b, t)]);
    }
    pts.extend([p(lr, t), p(lr, t + wi)]);
    for [a, b] in tabs.iter().rev() {
        pts.extend([p(*b, t + wi), p(*b, wi + 2.0 * t), p(*a, wi + 2.0 * t), p(*a, t + wi)]);
    }
    pts.push(p(0.0, t + wi));
    let sx = pp.x + ux * d0 + uy * t / 2.0;
    let sz = pp.y + uy * d0 - ux * t / 2.0;
    (Panel { at: Some(Place { o: [0.0, sx, sz], u: [0.0, ux, uy], v: EX, n: [0.0, -uy, ux] }), ..panel(name, lr, wi + 2.0 * t, pts) }, slots)
}

fn dice_ramps(panels: &mut [Panel], t: f64, f: f64) -> Vec<Panel> {
    let w = find(panels, "front").w;
    let (d, h) = {
        let l = find(panels, "left");
        (l.w, l.h)
    };
    let (wi, di) = (w - 2.0 * t, d - 2.0 * t);
    let dl = dice_levels(t, di, h);
    let eh = mn(mx(24.0, h * 0.2), h - dl.ze - 2.0 * t);
    if wi > 8.0 && eh > 8.0 {
        find(panels, "front").holes = Some(vec![rect(t + 2.0, dl.ze, w - t - 2.0, dl.ze + eh)]);
    }
    let mut lines: Vec<(Pt2, Pt2)> = vec![(p(d - t, dl.z3hi), p(t, dl.z3lo)), (p(t, dl.z2hi), p(t + dl.k * di, dl.z2lo))];
    if dl.z1hi + t + 15.0 <= h {
        lines.push((p(d - t, dl.z1hi), p(d - t - dl.k * di, dl.z1lo)));
    }
    let (mut ramps, mut slots): (Vec<Panel>, Vec<Vec<Pt2>>) = (vec![], vec![]);
    for (pp, q) in lines {
        if mx(pp.y, q.y) + t / 2.0 > h - 2.0 {
            continue;
        }
        let (ramp, sl) = ramp_plate("ramp", pp, q, wi, t, f);
        slots.extend(sl);
        ramps.push(ramp);
    }
    find(panels, "left").holes = Some(slots.clone());
    find(panels, "right").holes = Some(slots);
    ramps
}

fn poly_verts(cx: f64, cy: f64, ap: f64, n: f64) -> Vec<Pt2> {
    let r = ap / cos(PI / n);
    (0..n as usize).map(|i| {
        let a = ((2.0 * i as f64 - 1.0) * PI) / n;
        p(cx + r * cos(a), cy + r * sin(a))
    }).collect()
}
fn hex_dims(o: &BoxOptions) -> (f64, f64, f64, f64, f64, f64) {
    let t = mx(0.1, o.t);
    let n = mx(3.0, mn(12.0, js_round(o.sides.unwrap_or(6.0))));
    let a_big = if o.inner { o.w / 2.0 + 2.0 * t } else { o.w / 2.0 };
    let a = a_big - t;
    let ai = a - t;
    let hw = if o.inner { o.h } else { o.h - 2.0 * t };
    (t, n, a_big, a, ai, hw)
}
fn hex_size(o: &BoxOptions) -> (f64, f64, f64) {
    let (t, n, a_big, _, _, hw) = hex_dims(o);
    let v = poly_verts(0.0, 0.0, a_big, n);
    let ext = |f: &dyn Fn(&Pt2) -> f64| v.iter().map(f).fold(f64::NEG_INFINITY, mx) - v.iter().map(f).fold(f64::INFINITY, mn);
    (ext(&|q| q.x), ext(&|q| q.y), hw + 2.0 * t)
}
fn hex_panels(o: &BoxOptions) -> Vec<Panel> {
    let (t, n, a_big, a, ai, hw) = hex_dims(o);
    let f = mx(t, o.finger);
    let c = 0.2;
    let (w, d, _) = hex_size(o);
    let cx = w - poly_verts(0.0, 0.0, a_big, n).iter().map(|q| q.x).fold(f64::NEG_INFINITY, mx);
    let cy = d / 2.0;
    let side = 2.0 * ai * jsmath::tan(PI / n);
    let tabs = tabs_on(side, t, f);
    let mut slots = vec![];
    for i in 0..n as usize {
        let th = (2.0 * PI * i as f64) / n;
        let (nx, ny) = (cos(th), sin(th));
        for [s0, s1] in &tabs {
            slots.push([[ai, *s0], [a, *s0], [a, *s1], [ai, *s1]].iter().map(|&[r, s]| {
                let u = s - side / 2.0;
                p(cx + nx * r - ny * u, cy + ny * r + nx * u)
            }).collect::<Vec<_>>());
        }
    }
    let mut panels = vec![Panel { holes: Some(slots), ..panel("bottom", w, d, poly_verts(cx, cy, a_big, n)) }];
    let mut wall = vec![p(0.0, t)];
    for [s0, s1] in &tabs {
        wall.extend([p(*s0, t), p(*s0, 0.0), p(*s1, 0.0), p(*s1, t)]);
    }
    wall.extend([p(side, t), p(side, t + hw), p(0.0, t + hw)]);
    for i in 0..n as usize {
        let th = (2.0 * PI * i as f64) / n;
        let (nx, ny) = (cos(th), sin(th));
        panels.push(Panel { at: Some(Place { o: [cx + nx * ai + ny * side / 2.0, cy + ny * ai - nx * side / 2.0, 0.0], u: [-ny, nx, 0.0], v: EZ, n: [nx, ny, 0.0] }), ..panel("hexWall", side, hw + t, wall.clone()) });
    }
    panels[0].at = Some(flat(0.0, 0.0, 0.0));
    panels.push(Panel { at: Some(flat(0.0, 0.0, hw + t)), ..panel("lidOuter", w, d, poly_verts(cx, cy, a_big, n)) });
    let li = poly_verts(0.0, 0.0, ai - c, n);
    let lx = li.iter().map(|q| q.x).fold(f64::INFINITY, mn);
    let ly = li.iter().map(|q| q.y).fold(f64::INFINITY, mn);
    let lw = li.iter().map(|q| q.x).fold(f64::NEG_INFINITY, mx) - lx;
    let lh = li.iter().map(|q| q.y).fold(f64::NEG_INFINITY, mx) - ly;
    panels.push(Panel { at: Some(flat(cx + lx, cy + ly, hw)), ..panel("lidInner", lw, lh, li.iter().map(|q| p(q.x - lx, q.y - ly)).collect()) });
    panels
}

/// Schubladenschrank: Fächer und Schubladen (n, w, d, h)
pub fn cabinet_drawer(o: &BoxOptions) -> (f64, f64, f64, f64) {
    let t = mx(0.1, o.t);
    let c = drawer_gap(o);
    let n = mx(0.0, mn(20.0, js_round(o.shelves.unwrap_or(2.0))));
    let (w, d, h) = outer_size(&BoxOptions { kind: Some("cabinet".into()), ..o.clone() });
    let ch = (h - 2.0 * t) / (n + 1.0) - t;
    // doppelte Front: die Blende steht vor dem Kasten, er beginnt eine Brettstärke weiter hinten
    let front = if single_front(o) { 0.0 } else { t };
    (n + 1.0, w - 2.0 * t - 2.0 * c, d - t - front - c, ch - c)
}
fn cabinet_panels(o: &BoxOptions) -> Vec<Panel> {
    let mut panels = raw_panels(&BoxOptions { kind: Some("shelf".into()), ..o.clone() });
    let (dn, dw, dd, dh) = cabinet_drawer(o);
    let rename = |n: &str| match n {
        "bottom" => "drBottom",
        "front" | "back" => "drEnd",
        "left" | "right" => "drSide",
        "blende" => "drPlate",
        x => x,
    }
    .to_string();
    let t = mx(0.1, o.t);
    let (_, _, h) = outer_size(&BoxOptions { kind: Some("cabinet".into()), ..o.clone() });
    let ident = |v: V3| v;
    let floor = |k: f64| if k == 0.0 { t } else { t + ((h - 2.0 * t) * k) / dn + t / 2.0 };
    if mn(mn(dw, dd), dh) > 3.0 * t {
        let mut i = 0.0;
        while i < dn {
            let drawer = raw_panels(&BoxOptions { inner: false, kind: Some("drawer".into()), w: dw, d: dd, h: dh, overhang: Some(0.0), ..o.clone() });
            let fl = floor(i);
            let y0 = if single_front(o) { 0.0 } else { t };
            panels.extend(drawer.into_iter().map(|pn| Panel { name: rename(&pn.name), at: pn.at.map(|a| move_place(&a, &ident, [t + drawer_gap(o), y0, fl])), ..pn }));
            i += 1.0;
        }
    }
    panels
}

/// Grenzen aus Anteilen: 0, …, 1 (n + 1 Werte); None, wenn die Anzahl nicht passt
pub fn fracs(sizes: Option<&[f64]>, n: usize) -> Option<Vec<f64>> {
    let s = sizes.filter(|s| s.len() == n && n > 1)?;
    let s: Vec<f64> = s.iter().map(|v| if v.is_finite() { mx(0.05, *v) } else { 1.0 }).collect();
    let sum: f64 = s.iter().sum();
    let mut out = vec![0.0];
    let mut acc = 0.0;
    for v in &s {
        acc += v;
        out.push(acc / sum);
    }
    Some(out)
}

/// Baukasten: Reihen und Spalten (je 1 … 10)
pub fn kit_grid(o: &BoxOptions) -> (usize, usize) {
    let n = |v: Option<f64>| mx(1.0, mn(10.0, js_round(v.unwrap_or(2.0)))) as usize;
    (n(o.rows), n(o.cols))
}

/// Baukasten: Fächer je Schublade (nebeneinander, von vorne nach hinten), je 1 … 6
pub fn kit_drawer_parts(o: &BoxOptions) -> (usize, usize) {
    let n = |v: Option<f64>| mx(1.0, mn(6.0, js_round(v.unwrap_or(1.0)))) as usize;
    (n(o.drx), n(o.dry))
}

/// Baukasten: was im Fach (Reihe von oben, Spalte von links) ist: 'd' Schublade (auch wenn nichts angegeben),
/// 'o' offen, 'l' / 'r' Tür mit Scharnier links / rechts, 'b' zwei Türen, die in der Mitte zusammenstoßen
pub fn kit_cell(o: &BoxOptions, row: usize, col: usize) -> char {
    let (_, cols) = kit_grid(o);
    match o.cells.as_deref().and_then(|c| c.chars().nth(row * cols + col)) {
        Some(c @ ('o' | 'l' | 'r' | 'b')) => c,
        _ => 'd',
    }
}

/// Loch in die Platte, die den Punkt `q` (Welt) enthält – für die Tür-Zapfen in Brett darüber und darunter
fn hole_at(panels: &mut [Panel], q: V3, t: f64, r: f64, skip: &dyn Fn(&str) -> bool) {
    let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    for pn in panels.iter_mut().filter(|pn| !skip(&pn.name)) {
        let Some(at) = &pn.at else { continue };
        let d = [q[0] - at.o[0], q[1] - at.o[1], q[2] - at.o[2]];
        let (x, y, sn) = (dot(d, at.u), dot(d, at.v), dot(d, at.n));
        if (0.0..=t).contains(&sn) && x > 0.0 && x < pn.w && y > 0.0 && y < pn.h {
            let mut holes = pn.holes.clone().unwrap_or_default();
            holes.push(circle(x, y, r, 32));
            pn.holes = Some(holes);
            return;
        }
    }
}

/// Baukasten: Regal mit Reihen und Spalten (Bretter und Zwischenwände stecken ineinander wie beim Tablett),
/// in jedem gewählten Fach eine Schublade mit 1 mm Luft rundum (wie der Schrank)
fn kit_panels(o: &BoxOptions) -> Vec<Panel> {
    let (rows, cols) = kit_grid(o);
    let t = mx(0.1, o.t);
    let (w, d, h) = outer_size(&BoxOptions { kind: Some("kit".into()), ..o.clone() });
    let rename = |n: &str| match n {
        "bottom" => "shelfBack",
        "front" | "back" => "shelfEnd",
        "divX" => "shelf",
        "divY" => "wall",
        x => x,
    }
    .to_string();
    let m = |v: V3| [v[0], -v[2], v[1]];
    // Reihen-Anteile kommen von oben; im liegenden Tablett zählt y von unten
    let rowsz = o.rowsz.clone().map(|mut v| {
        v.reverse();
        v
    });
    let tray = BoxOptions { inner: false, w, d: h, h: d, kind: Some("tray".into()), nx: Some((rows - 1) as f64), ny: Some((cols - 1) as f64), rowsz: rowsz.clone(), walls: crate::boxflat::kit_off(o), ..bare(o) };
    let mut panels: Vec<Panel> = raw_panels(&tray).into_iter().map(|pn| Panel { name: rename(&pn.name), at: pn.at.map(|a| move_place(&a, &m, [0.0, d, 0.0])), ..pn }).collect();
    let (wi, hi) = (w - 2.0 * t, h - 2.0 * t);
    // Fach-Grenzen wie die Bretter (Mitte bei gleichen Abständen, halbe Brettstärke ab)
    let (fr, fc) = (fracs(rowsz.as_deref(), rows), fracs(o.colsz.as_deref(), cols));
    let edge = |i: usize, n: usize, l: f64, f: &Option<Vec<f64>>| -> (f64, f64) {
        let at = |k: usize| f.as_ref().map_or(l * k as f64 / n as f64, |f| l * f[k]);
        let a = t + at(i) + if i > 0 { t / 2.0 } else { 0.0 };
        let b = t + at(i + 1) - if i + 1 < n { t / 2.0 } else { 0.0 };
        (a, b)
    };
    let gap = drawer_gap(o);
    // doppelte Front: der Kasten beginnt hinter der Blende
    let y0 = if single_front(o) { 0.0 } else { t };
    let ident = |v: V3| v;
    // Aufhängung: Schlüssellöcher in der obersten Reihe, ganz links und ganz rechts (eine Spalte: beide im selben Fach)
    let hang = o.hang.filter(|v| v.is_finite() && *v >= 3.0);
    let hang_cells: Vec<(usize, usize)> = if hang.is_some() { vec![(rows - 1, 0), (rows - 1, cols - 1)] } else { vec![] };
    if let Some(hd) = hang {
        let (z0, z1) = edge(rows - 1, rows, hi, &fr);
        let spots: Vec<f64> = if cols == 1 {
            let (x0, x1) = edge(0, 1, wi, &fc);
            vec![x0 + (x1 - x0) / 4.0, x1 - (x1 - x0) / 4.0]
        } else {
            [0, cols - 1].iter().map(|&cl| { let (x0, x1) = edge(cl, cols, wi, &fc); (x0 + x1) / 2.0 }).collect()
        };
        for x in spots {
            keyhole(&mut panels, x, [z0, z1], d, t, hd, "shelfBack");
        }
    }
    let cells = crate::boxflat::kit_cells(o);
    let bounds = |c: &crate::boxflat::KitCell| {
        let (x0, x1) = (edge(c.at.c0, cols, wi, &fc).0, edge(c.at.c1, cols, wi, &fc).1);
        let (z0, z1) = (edge(c.at.r0, rows, hi, &fr).0, edge(c.at.r1, rows, hi, &fr).1);
        [x0, x1, z0, z1]
    };
    // zusammengelegte Fächer: neben einem Fach kann im Brett darunter eine Wand kreuzen – dann wird vorher nachgesehen
    let merged = cells.len() < rows * cols;
    for c in &cells {
        let cell = c.kind;
        let [x0, x1, z0, z1] = bounds(c);
        if cell == 'b' {
            kit_door_pair(&mut panels, o, [x0, x1, z0, z1], t);
            continue;
        }
        if cell == 'l' || cell == 'r' {
            if let Some((mut door, gr)) = kit_door(&mut panels, o, cell, [x0, x1, z0, z1], t, merged) {
                if let Some(stop) = kit_magnet(&mut panels, &mut door, o, cell, [x0, x1, z0, z1], 1.5 * t, t, gr) {
                    panels.push(stop);
                }
                panels.push(door);
            }
            continue;
        }
        if cell != 'd' {
            continue;
        }
        // hinter einem Schlüsselloch steht der Schraubenkopf in den Schrank: die Schublade dort ist kürzer
        let behind = if hang_cells.iter().any(|&(r, col)| (c.at.r0..=c.at.r1).contains(&r) && (c.at.c0..=c.at.c1).contains(&col)) { HANG_CLEAR } else { 0.0 };
        let (dw, dd, dh) = (x1 - x0 - 2.0 * gap, d - t - y0 - gap - behind, z1 - z0 - gap);
        if mn(mn(dw, dd), dh) <= 3.0 * t {
            continue;
        }
        let (fx, fy) = crate::boxflat::own_div(o, c).unwrap_or_else(|| kit_drawer_parts(o));
        let div = if fx > 1 || fy > 1 { (Some(fx as f64), Some(fy as f64)) } else { (None, None) };
        let drawer = raw_panels(&BoxOptions {
            inner: false,
            kind: Some("drawer".into()),
            w: dw,
            d: dd,
            h: dh,
            overhang: Some(0.0),
            nx: Some((fy - 1) as f64),
            ny: Some((fx - 1) as f64),
            rowsz: None,
            colsz: None,
            drx: div.0,
            dry: div.1,
            ..o.clone()
        });
        let name = |n: &str| match n {
            "bottom" => "drBottom",
            "front" | "back" => "drEnd",
            "left" | "right" => "drSide",
            "blende" => "drPlate",
            "divX" | "divY" => "drDiv",
            x => x,
        }
        .to_string();
        panels.extend(drawer.into_iter().map(|pn| Panel { name: name(&pn.name), at: pn.at.map(|a| move_place(&a, &ident, [x0 + gap, y0, z0])), ..pn }));
    }
    // Leisten vorne an offenen Fächern
    if let Some(lh) = o.lip.filter(|v| v.is_finite() && *v >= 3.0) {
        for c in cells.iter().filter(|c| c.kind == 'o' && c.at.rect) {
            if let Some(lp) = kit_lip(&mut panels, bounds(c), t, lh) {
                panels.push(lp);
            }
        }
    }
    // Kabellöcher: in offenen Fächern und Türfächern unten mittig in der Rückwand (z. B. für Ladekabel)
    if let Some(cd) = o.cable.filter(|v| v.is_finite() && *v >= 3.0) {
        for c in cells.iter().filter(|c| c.kind != 'd' && c.at.rect) {
            cable_hole(&mut panels, bounds(c), d, t, cd / 2.0);
        }
    }
    // Stapeln: Schlitze in Deckel- und Bodenplatte mitten in der linken und rechten Spalte (eine Spalte: bei ¼ und ¾), quer zur
    // Front; die Zapfen (2 t hoch) stecken halb im Deckel des unteren und halb im Boden des oberen Kastens
    let plain = |k: &Option<String>| k.as_deref().is_none_or(|v| v == "none");
    if o.stack == Some(true) && plain(&o.top) && plain(&o.base) {
        let l = mn(20.0, d / 4.0);
        let xs: Vec<f64> = if cols == 1 {
            let (x0, x1) = edge(0, 1, wi, &fc);
            vec![x0 + (x1 - x0) / 4.0, x1 - (x1 - x0) / 4.0]
        } else {
            [0, cols - 1].iter().map(|&cl| { let (x0, x1) = edge(cl, cols, wi, &fc); (x0 + x1) / 2.0 }).collect()
        };
        let no = |_: &str| false;
        for x in xs {
            let (y0, y1) = (d / 2.0 - l / 2.0, d / 2.0 + l / 2.0);
            let top = rect_hole_at(&mut panels, [x, d / 2.0, h - t / 2.0], [x - t / 2.0, y0, h - t], [x + t / 2.0, y1, h - t], t, &no);
            let bot = rect_hole_at(&mut panels, [x, d / 2.0, t / 2.0], [x - t / 2.0, y0, 0.0], [x + t / 2.0, y1, 0.0], t, &no);
            if top && bot {
                panels.push(Panel { at: Some(along(x - t / 2.0, y0, h - t)), ..panel("kitPeg", l, 2.0 * t, rect(0.0, 0.0, l, 2.0 * t)) });
            }
        }
    }
    let base = kit_base(&mut panels, o, w, d, t);
    panels.extend(base);
    let top = kit_top(o, w, d, h);
    if !top.is_empty() {
        join_top(&mut panels, top, [w / 2.0, d / 2.0, h - t / 2.0], h, t, mx(t, o.finger));
    }
    panels
}

/// Tür hochkant im Fach, etwas zurückgesetzt (das Zapfenloch braucht Holz bis zur Vorderkante); Zapfen oben und unten in
/// Brett darüber und darunter, wie beim Klappdeckel. Freie Kante 0,5 mm Luft. Dazu der Halbmesser des Grifflochs.
/// `check`: nur, wenn an beiden Zapfenlöchern genug Holz ist
fn kit_door(panels: &mut [Panel], o: &BoxOptions, cell: char, [x0, x1, z0, z1]: [f64; 4], t: f64, check: bool) -> Option<(Panel, f64)> {
    let (a, _, gap, _) = hinge_axis(t);
    let s0 = 1.5 * t;
    let len = x1 - x0 - gap - 0.5;
    let ye = len - a;
    let big = z1 - z0 + 2.0 * t;
    if ye <= 2.0 * t || z1 - z0 <= 4.0 * t {
        return None;
    }
    let mut door = hinge_lid_panel(big, len, ye, t, gap, false);
    door.name = "kitDoor".into();
    // Griffloch nahe der freien Kante
    let gr = mn(5.0, mn(big * 0.12, len * 0.12));
    if gr > 2.0 {
        door.holes = Some(vec![circle(big / 2.0, 1.5 * t + gr, gr, 32)]);
    }
    let (ox, v) = if cell == 'r' { (x0 + 0.5, EX) } else { (x1 - 0.5, [-1.0, 0.0, 0.0]) };
    door.at = Some(Place { o: [ox, s0, z0 - t], u: EZ, v, n: EY });
    let ax = ox + v[0] * ye;
    let hr = hinge_hole_d(t, o.kerf) / 2.0;
    let fixed = |n: &str| n.starts_with("dr") || n == "kitDoor";
    let pins = [[ax, s0 + t / 2.0, z0 - t / 2.0], [ax, s0 + t / 2.0, z1 + t / 2.0]];
    if check && !pins.iter().all(|q| wood_at(panels, *q, t, hr, &fixed)) {
        return None;
    }
    for q in pins {
        hole_at(panels, q, t, hr, &fixed);
    }
    Some((door, gr))
}
/// ist an dieser Stelle (Welt) eine Platte mit genug Holz für ein Loch mit Halbmesser `r`?
fn wood_at(panels: &[Panel], q: V3, t: f64, r: f64, skip: &dyn Fn(&str) -> bool) -> bool {
    panels.iter().filter(|pn| !skip(&pn.name)).any(|pn| {
        pn.at.is_some_and(|at| {
            let (x, y, sn) = local(&at, q);
            (0.0..=t).contains(&sn) && clear_inside(&pn.pts, &circle(x, y, r, 32), 0.8) && hole_free(pn, [x - r, x + r, y - r, y + r])
        })
    })
}
/// zwei Türen, die in der Mitte des Fachs zusammenstoßen (je mit Scharnier außen). Mit Magnet: ein Anschlag hinter beiden,
/// der mit zwei Zapfen oben im Brett steckt – in der Mitte zwischen den Zapfen darf darüber eine Wand kreuzen
fn kit_door_pair(panels: &mut Vec<Panel>, o: &BoxOptions, [x0, x1, z0, z1]: [f64; 4], t: f64) {
    let mid = (x0 + x1) / 2.0;
    // beide oder keine: eine halbe Tür hilft niemandem
    let mut probe = panels.clone();
    let (Some((mut a, gr)), Some((mut b, _))) = (kit_door(&mut probe, o, 'l', [x0, mid, z0, z1], t, true), kit_door(&mut probe, o, 'r', [mid, x1, z0, z1], t, true)) else { return };
    *panels = probe;
    let md = o.magnet.filter(|v| v.is_finite() && *v >= 2.0);
    if let Some(stop) = md.and_then(|md| kit_pair_stop(panels, [&mut a, &mut b], md, [mid, z0, z1], (x1 - x0) / 2.0, t, gr)) {
        panels.push(stop);
    }
    panels.extend([a, b]);
}
fn kit_pair_stop(panels: &mut [Panel], doors: [&mut Panel; 2], md: f64, [mid, z0, z1]: [f64; 3], wide: f64, t: f64, gr: f64) -> Option<Panel> {
    let (a, _, gap, _) = hinge_axis(t);
    let side = 3.0 + md / 2.0;
    let zc = z1 - gap - side;
    let half = 0.5 + 2.0 * side;
    let hs = z1 - zc + side;
    let tl = mx(t, half * 0.4);
    if half + 2.0 * a > wide || zc - side < (z0 + z1) / 2.0 + gr + 1.0 || 2.0 * (half - tl) < t + 2.0 {
        return None;
    }
    let (ya, yb) = (2.5 * t, 3.5 * t);
    let fixed = |n: &str| n.starts_with("dr") || n.starts_with("kit");
    let tabs = [mid - half + tl / 2.0, mid + half - tl / 2.0];
    // das Brett darüber muss an beiden Zapfen ganz sein
    let whole = |x: f64| {
        panels.iter().filter(|pn| !fixed(&pn.name)).any(|pn| {
            pn.at.is_some_and(|at| {
                let (q0, q1) = (local(&at, [x - tl / 2.0, ya, z1 + t / 2.0]), local(&at, [x + tl / 2.0, yb, z1 + t / 2.0]));
                let r = [mn(q0.0, q1.0), mx(q0.0, q1.0), mn(q0.1, q1.1), mx(q0.1, q1.1)];
                q0.2 > 0.0 && q0.2 < t && clear_inside(&pn.pts, &rect(r[0], r[2], r[1], r[3]), 0.8) && hole_free(pn, r)
            })
        })
    };
    if !tabs.iter().all(|x| whole(*x)) {
        return None;
    }
    for x in tabs {
        rect_hole_at(panels, [x, (ya + yb) / 2.0, z1 + t / 2.0], [x - tl / 2.0, ya, z1], [x + tl / 2.0, yb, z1], t, &fixed);
    }
    for door in doors {
        door.holes.get_or_insert_with(Vec::new).push(circle(zc - (z0 - t), side, md / 2.0, 32));
    }
    let l = 2.0 * half;
    let pts = vec![p(0.0, 0.0), p(l, 0.0), p(l, hs + t), p(l - tl, hs + t), p(l - tl, hs), p(tl, hs), p(tl, hs + t), p(0.0, hs + t)];
    let mut stop = panel("kitStop", l, hs + t, pts);
    stop.holes = Some([-1.0, 1.0].map(|k| circle(half + k * (0.5 + side), side, md / 2.0, 32)).to_vec());
    stop.at = Some(across(mid - half, ya, z1 - hs));
    Some(stop)
}

/// freie Stelle für ein neues Loch (Rechteck lx0..lx1 × ly0..ly1 in Platten-Koordinaten): 1 mm Abstand zu allen Löchern
pub(crate) fn hole_free(pn: &Panel, [lx0, lx1, ly0, ly1]: [f64; 4]) -> bool {
    lx0 > 0.0 && lx1 < pn.w && ly0 > 0.0 && ly1 < pn.h && pn.holes.iter().flatten().all(|h| {
        let (hx0, hx1) = h.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.x), b.max(q.x)));
        let (hy0, hy1) = h.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.y), b.max(q.y)));
        lx1 + 1.0 < hx0 || lx0 - 1.0 > hx1 || ly1 + 1.0 < hy0 || ly0 - 1.0 > hy1
    })
}

/// Leiste vorne im offenen Fach x0..x1 / z0..z1: steht `t` hinter der Vorderkante auf dem Brett darunter, 0,5 mm Luft zu den
/// Wänden, mit zwei Zapfen (bei ¼ und ¾) in Schlitzen dieses Bretts. Höchstens halb so hoch wie das Fach; ist kein Platz für
/// die Schlitze (andere Löcher im Weg): keine
fn kit_lip(panels: &mut [Panel], [x0, x1, z0, z1]: [f64; 4], t: f64, lh: f64) -> Option<Panel> {
    let lw = x1 - x0 - 1.0;
    let lh = mn(lh, (z1 - z0) / 2.0);
    let tl = mn(15.0, lw / 5.0);
    if lw < 4.0 * t || lh < 3.0 || tl < t {
        return None;
    }
    let mids = [lw / 4.0, 3.0 * lw / 4.0];
    let (zp, ox) = (z0 - t / 2.0, x0 + 0.5);
    // das Brett darunter: die liegende Platte, die den Punkt mitten unter der Leiste enthält
    let idx = panels.iter().position(|pn| {
        let Some(at) = pn.at else { return false };
        let (lx, ly, sn) = local(&at, [ox + lw / 2.0, 1.5 * t, zp]);
        at.n[2].abs() > 0.5 && sn > 0.0 && sn < t && lx > 0.0 && lx < pn.w && ly > 0.0 && ly < pn.h
    })?;
    let at = panels[idx].at?;
    let boxes: Vec<[f64; 4]> = mids.iter().map(|&m| {
        let (a, b) = (local(&at, [ox + m - tl / 2.0, t, zp]), local(&at, [ox + m + tl / 2.0, 2.0 * t, zp]));
        [mn(a.0, b.0), mx(a.0, b.0), mn(a.1, b.1), mx(a.1, b.1)]
    }).collect();
    // (auch keine Kreuzung mit einer Wand darunter – die gibt es unter zusammengelegten Fächern)
    let whole = |b: &[f64; 4]| [p(b[0], b[2]), p(b[1], b[2]), p(b[1], b[3]), p(b[0], b[3])].iter().all(|q| inside(&panels[idx].pts, q.x, q.y));
    if !boxes.iter().all(|b| hole_free(&panels[idx], *b) && whole(b)) {
        return None;
    }
    let mut holes = panels[idx].holes.clone().unwrap_or_default();
    holes.extend(boxes.iter().map(|b| rect(b[0], b[2], b[1], b[3])));
    panels[idx].holes = Some(holes);
    // Umriss: Zapfen unten (y 0..t), die Leiste selbst von t bis t + lh
    let mut pts = vec![p(0.0, t)];
    for m in mids {
        pts.extend([p(m - tl / 2.0, t), p(m - tl / 2.0, 0.0), p(m + tl / 2.0, 0.0), p(m + tl / 2.0, t)]);
    }
    pts.extend([p(lw, t), p(lw, t + lh), p(0.0, t + lh)]);
    Some(Panel { at: Some(across(ox, t, z0 - t)), ..panel("kitLip", lw, t + lh, pts) })
}

/// Kabelloch (Halbmesser `cr`) unten mittig im Fach x0..x1 / z0..z1 der Rückwand; 3 mm Holz zum Fachboden und zu den
/// Seiten, kein Treffer mit Löchern, die schon da sind (Schlitze, Schlüssellöcher). Passt es nicht: keins
fn cable_hole(panels: &mut [Panel], [x0, x1, z0, z1]: [f64; 4], d: f64, t: f64, cr: f64) -> bool {
    let (x, z) = ((x0 + x1) / 2.0, z0 + 3.0 + cr);
    if 2.0 * cr + 6.0 > x1 - x0 || 2.0 * cr + 6.0 > z1 - z0 {
        return false;
    }
    for pn in panels.iter_mut().filter(|pn| pn.name == "shelfBack") {
        let Some(at) = pn.at else { continue };
        let (lx, ly, sn) = local(&at, [x, d - t / 2.0, z]);
        if !(sn > 0.0 && sn < t && lx > 0.0 && lx < pn.w && ly > 0.0 && ly < pn.h) {
            continue;
        }
        if !hole_free(pn, [lx - cr, lx + cr, ly - cr, ly + cr]) {
            return false;
        }
        let mut holes = pn.holes.clone().unwrap_or_default();
        holes.push(circle(lx, ly, cr, 32));
        pn.holes = Some(holes);
        return true;
    }
    false
}

/// so viel kürzer wird eine Schublade vor einem Schlüsselloch (Platz für den Schraubenkopf, mm)
const HANG_CLEAR: f64 = 6.0;

/// Schlüsselloch in der Rückwand (hinten, y = d − t … d) bei x: unten rund für den Schraubenkopf (Ø `hd` + 1 mm), darüber
/// ein Schlitz für den Schaft, oben 4 mm unter dem Fachboden darüber. Passt es nicht ins Fach (zwischen z0 und z1): keins
fn keyhole(panels: &mut [Panel], x: f64, [z0, z1]: [f64; 2], d: f64, t: f64, hd: f64, wall: &str) -> bool {
    let r = (hd + 1.0) / 2.0;
    let sw = mx(3.0, hd * 0.5).min(2.0 * r - 1.0);
    let len = 2.0 * r;
    let top = z1 - 4.0;
    let cz = top - sw / 2.0 - len;
    if cz - r < z0 + 4.0 {
        return false;
    }
    // Umriss in Welt (Ebene x/z): Kreis von oben links unten herum bis oben rechts, Schlitz hoch, oben rund, wieder runter
    let y = d - t / 2.0;
    let al = (sw / 2.0 / r).asin();
    let mut pts: Vec<V3> = Vec::new();
    for i in 0..=40 {
        let a = PI / 2.0 + al + (2.0 * PI - 2.0 * al) * i as f64 / 40.0;
        pts.push([x + r * cos(a), y, cz + r * sin(a)]);
    }
    for i in 0..=12 {
        let a = PI * i as f64 / 12.0;
        pts.push([x + sw / 2.0 * cos(a), y, top - sw / 2.0 + sw / 2.0 * sin(a)]);
    }
    for pn in panels.iter_mut().filter(|pn| pn.name == wall) {
        let Some(at) = pn.at else { continue };
        let (lx, ly, sn) = local(&at, [x, y, cz]);
        if sn > 0.0 && sn < t && lx > 0.0 && lx < pn.w && ly > 0.0 && ly < pn.h {
            let ring: Vec<Pt2> = pts.iter().map(|q| { let (a, b, _) = local(&at, *q); p(a, b) }).collect();
            let mut holes = pn.holes.clone().unwrap_or_default();
            holes.push(ring);
            pn.holes = Some(holes);
            return true;
        }
    }
    false
}

/// Rechteck-Loch (Ecken `a`, `b` in Welt) in die Platte, die den Weltpunkt `q` enthält; false, wenn keine
pub(crate) fn rect_hole_at(panels: &mut [Panel], q: V3, a: V3, b: V3, t: f64, skip: &dyn Fn(&str) -> bool) -> bool {
    for pn in panels.iter_mut().filter(|pn| !skip(&pn.name)) {
        let Some(at) = pn.at else { continue };
        let (x, y, sn) = local(&at, q);
        if sn > 0.0 && sn < t && x > 0.0 && x < pn.w && y > 0.0 && y < pn.h {
            let ((ax, ay, _), (bx, by, _)) = (local(&at, a), local(&at, b));
            let mut holes = pn.holes.clone().unwrap_or_default();
            holes.push(rect(mn(ax, bx), mn(ay, by), mx(ax, bx), mx(ay, by)));
            pn.holes = Some(holes);
            return true;
        }
    }
    false
}

/// Baukasten-Tür mit Magnet: Loch nahe der freien Kante und ein kleiner Anschlag direkt hinter der geschlossenen Tür, mit
/// Zapfen durch die Wand daneben, darin das Gegenloch. Freie Kante links: über dem Griffloch, rechts: darunter – so kommen sich
/// zwei Anschläge an derselben Zwischenwand nicht in die Quere. Passt es nicht ins Fach: kein Magnet
#[allow(clippy::too_many_arguments)]
fn kit_magnet(panels: &mut [Panel], door: &mut Panel, o: &BoxOptions, cell: char, [x0, x1, z0, z1]: [f64; 4], s0: f64, t: f64, gr: f64) -> Option<Panel> {
    let md = o.magnet.unwrap_or(0.0);
    if !(md.is_finite() && md >= 2.0) {
        return None;
    }
    // freie Kante: bei 'r' (Scharnier rechts) links an x0, sonst rechts an x1; dir zeigt ins Fach
    // Abstand von der Fachmitte: am Griffloch vorbei (sonst ein Sechstel der Höhe)
    let zm = (z0 + z1) / 2.0;
    let dz = if gr > 2.0 { gr + md / 2.0 + 1.5 } else { mx(md / 2.0 + 1.0, (z1 - z0) / 6.0) };
    let (xw, dir, zc) = if cell == 'r' { (x0, 1.0, zm + dz) } else { (x1, -1.0, zm - dz) };
    let hs = md + 4.0;
    let ws = md + 6.0;
    if !(zc - hs / 2.0 > z0 + 1.0 && zc + hs / 2.0 < z1 - 1.0 && ws + 2.0 * t < x1 - x0) {
        return None;
    }
    let ly = 0.5 + md / 2.0 + 2.5;
    // Schlitz für den Zapfen in der Wand neben der freien Kante
    let (ya, yb) = (s0 + t, s0 + 2.0 * t);
    let fixed = |n: &str| n.starts_with("dr") || n == "kitDoor" || n == "kitStop";
    let slot = rect_hole_at(panels, [xw - dir * t / 2.0, (ya + yb) / 2.0, zc], [xw - dir * t, ya, zc - hs / 4.0], [xw, yb, zc + hs / 4.0], t, &fixed);
    if !slot {
        return None;
    }
    let mut holes = door.holes.clone().unwrap_or_default();
    holes.push(circle(zc - (z0 - t), ly - 0.5, md / 2.0, 32));
    door.holes = Some(holes);
    // Anschlag: x von der Zapfenspitze (in der Wand) ins Fach, y von unten
    let pts = vec![p(0.0, hs / 4.0), p(t, hs / 4.0), p(t, 0.0), p(t + ws, 0.0), p(t + ws, hs), p(t, hs), p(t, 3.0 * hs / 4.0), p(0.0, 3.0 * hs / 4.0)];
    let mut stop = panel("kitStop", t + ws, hs, pts);
    stop.holes = Some(vec![circle(t + ly, hs / 2.0, md / 2.0, 32)]);
    stop.at = Some(Place { o: [xw - dir * t, ya, zc - hs / 2.0], u: [dir, 0.0, 0.0], v: EZ, n: EY });
    Some(stop)
}

/// Baukasten unten: zwei Kufen mit Füßen (Bogen dazwischen) oder ein Sockel-Rahmen, 4 Brettstärken eingerückt, mit Zapfen
/// von unten im Schrankboden. Zu niedrig (unter 2 Brettstärken): nichts
fn kit_base(panels: &mut [Panel], o: &BoxOptions, w: f64, d: f64, t: f64) -> Vec<Panel> {
    base_under(panels, o, w, d, t, "shelfEnd")
}

/// Kisten, die unten Kufen mit Füßen oder einen Sockel bekommen können (wie der Baukasten), dazu Aufhängung und
/// Etikettenhalter. Trennwände stecken nur in den Wänden, nie im Boden – dort sitzen die Zapfen der Füße
pub const BASE_KINDS: [&str; 15] = ["closed", "open", "handle", "planter", "lidbox", "pulltop", "slide", "hingetop", "coin", "tissue", "case", "hingeduo", "tray", "traylid", "jewel"];

/// offene Kiste stapelbar (Rahmen unter dem Boden)? Nur ohne Füße/Sockel
fn stack_rim(o: &BoxOptions, ty: &str) -> bool {
    o.stack == Some(true) && matches!(ty, "open" | "handle") && o.base.as_deref().is_none_or(|b| b == "none")
}

/// Schraubenkopf-Ø der Aufhängung, wenn sie gewählt ist (ab 3 mm)
fn hang_of(o: &BoxOptions) -> Option<f64> {
    o.hang.filter(|v| v.is_finite() && *v >= 3.0)
}

/// wo die beiden Schlüssellöcher sitzen: bei einem und drei Vierteln der Innenbreite. Steht dort innen eine Trennwand an der
/// Rückwand, rücken sie daneben, damit der Schraubenkopf Platz hat und neben den Schlitzen genug Holz bleibt. Geht das nicht, fehlt eins
fn hang_xs(panels: &[Panel], w: f64, d: f64, t: f64, hd: f64) -> Vec<f64> {
    let wi = w - 2.0 * t;
    let walls: Vec<f64> = panels.iter().filter(|p| p.name == "divY").filter_map(|p| p.at.filter(|a| a.o[1] + p.w > d - t - HANG_CLEAR).map(|a| a.o[0] + t / 2.0)).collect();
    let r = (hd + 1.0) / 2.0;
    let free = |x: &f64| walls.iter().all(|v| (x - v).abs() >= t / 2.0 + r + 3.0);
    let find = |x0: f64, side: f64| {
        let n = (wi / 4.0 - r - 2.0).floor().max(0.0) as usize;
        std::iter::once(x0).chain((1..=n).flat_map(|k| [x0 - side * k as f64, x0 + side * k as f64])).find(free)
    };
    [find(t + wi / 4.0, 1.0), find(w - t - wi / 4.0, -1.0)].into_iter().flatten().collect()
}

/// Breite der Stege am Etikettenhalter (mm)
pub const CARD_BAR: f64 = 6.0;

/// Größe des Etikettenhalters auf einer Wand (Breite, Höhe), oder nichts, wenn die Wand zu klein ist
pub fn card_size(wall_w: f64, wall_h: f64, t: f64) -> Option<(f64, f64)> {
    let hw = mn(90.0, mn(mx(40.0, wall_w * 0.5), wall_w - 6.0 * t));
    let hh = mn(35.0, (wall_h - 4.0 * t - 6.0) * 0.6);
    (hw >= 30.0 && hh >= 18.0).then_some((hw, hh))
}

/// Etikettenhalter außen auf der Vorder- oder Rückwand: ein U-förmiges Abstandsstück (oben offen) und davor ein Rahmen mit
/// Fenster; das Kärtchen wird von oben zwischen Wand und Rahmen geschoben. Oben 2 t + 3 mm unter der Wandkante, mittig.
/// Liegt dort schon ein Loch in der Wand (Aufhängung, Kabel …): kein Halter
/// Die ersten `covered` Löcher der Vorderwand sind Zapfenschlitze der Trennwände: die sind mit Holz gefüllt, der Halter wird
/// einfach darauf geleimt
fn card_holder(panels: &[Panel], o: &BoxOptions, d: f64, t: f64, covered: usize) -> Vec<Panel> {
    let Some(name) = o.card_on.as_deref().filter(|n| matches!(*n, "front" | "back")) else { return vec![] };
    let Some(wall) = panels.iter().find(|p| p.name == name) else { return vec![] };
    let Some(at) = wall.at else { return vec![] };
    let Some((hw, hh)) = card_size(wall.w, wall.h, t) else { return vec![] };
    let b = CARD_BAR;
    let covered = if panels.iter().any(|p| p.name == "divY") { covered } else { 0 };
    let holes = || wall.holes.iter().flatten().skip(covered);
    let (x0, mut y1) = ((wall.w - hw) / 2.0, wall.h - 2.0 * t - 3.0);
    // Stehsammler: unter dem Griffloch im Rücken, sonst unter dem Verschluss
    if type_of(o) == "file" || (name == "front" && panels.iter().any(|p| p.name == "lockBase")) {
        let low = holes().filter(|hl| hl.iter().any(|q| q.x < x0 + hw + 2.0) && hl.iter().any(|q| q.x > x0 - 2.0)).flat_map(|hl| hl.iter().map(|q| q.y)).fold(f64::MAX, f64::min);
        if low < f64::MAX {
            y1 = mn(y1, low - 4.0);
        }
        if y1 - hh < 2.0 * t + 3.0 {
            return vec![];
        }
    }
    let y0 = y1 - hh;
    let hit = holes().any(|hl| {
        let (a, c) = hl.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(a, c), q| ([a[0].min(q.x), a[1].min(q.y)], [c[0].max(q.x), c[1].max(q.y)]));
        a[0] < x0 + hw + 2.0 && c[0] > x0 - 2.0 && a[1] < y1 + 2.0 && c[1] > y0 - 2.0
    });
    if hit {
        return vec![];
    }
    let spacer = vec![p(0.0, 0.0), p(hw, 0.0), p(hw, hh), p(hw - b, hh), p(hw - b, b), p(b, b), p(b, hh), p(0.0, hh)];
    let mut frame = panel("cardFrame", hw, hh, rect(0.0, 0.0, hw, hh));
    frame.holes = Some(vec![rect(b + 2.0, b + 2.0, hw - b - 2.0, hh - 4.0)]);
    // Wand vorne (y 0 … t): nach −y hinaus; Wand hinten (y d−t … d): nach +y hinaus
    let (xs, zs) = (at.o[0] + x0, at.o[2] + y0);
    let (ys, yf) = if at.o[1] < d / 2.0 { (at.o[1] - t, at.o[1] - 2.0 * t) } else { (at.o[1] + t, at.o[1] + 2.0 * t) };
    vec![Panel { at: Some(across(xs, ys, zs)), ..panel("cardSpacer", hw, hh, spacer) }, Panel { at: Some(across(xs, yf, zs)), ..frame }]
}

/// Kufen oder Sockel unter der Platte `bottom` (unterste Platte, z 0 … t), siehe `kit_base`
fn base_under(panels: &mut [Panel], o: &BoxOptions, w: f64, d: f64, t: f64, bottom: &str) -> Vec<Panel> {
    let kind = o.base.as_deref().unwrap_or("none");
    let bh = o.baseh.unwrap_or(15.0);
    let e = 4.0 * t;
    let (lw, ld) = (w - 2.0 * e, d - 2.0 * e);
    if !(matches!(kind, "feet" | "plinth") && bh.is_finite() && bh >= 2.0 * t && mn(lw, ld) > 6.0 * t) {
        return vec![];
    }
    // Schrankboden: das Endbrett unten (z 0 … t)
    let Some(bi) = panels.iter().position(|pn| {
        pn.name == bottom
            && pn.at.as_ref().is_some_and(|at| {
                let (x, y, sn) = local(at, [w / 2.0, d / 2.0, t / 2.0]);
                sn > 0.0 && sn < t && x > 0.0 && x < pn.w && y > 0.0 && y < pn.h
            })
    }) else {
        return vec![];
    };
    // Zapfen oben an einer Platte (Oberkante y = c): einer in der Mitte oder zwei bei 1/4 und 3/4, je ein Loch im Schrankboden
    let mut tabs = |pn: &mut Panel, lo: f64, hi: f64, c: f64| {
        let l = hi - lo;
        let tl = mn(20.0, l / 4.0);
        let at = pn.at.expect("platziert");
        let centres: Vec<f64> = if l > 6.0 * tl { vec![lo + l / 4.0, lo + 3.0 * l / 4.0] } else { vec![lo + l / 2.0] };
        for m in centres {
            let (a, b) = (m - tl / 2.0, m + tl / 2.0);
            let world = |sx: f64, k: f64| [0, 1, 2].map(|i| at.o[i] + at.u[i] * sx + at.v[i] * c + at.n[i] * k + EZ[i] * t / 2.0);
            let bat = panels[bi].at.expect("platziert");
            let ((ax, ay, _), (bx, by, _)) = (local(&bat, world(a, 0.0)), local(&bat, world(b, t)));
            if bump(&mut pn.pts, true, c, a, b, c + t) {
                let bp = &mut panels[bi];
                let mut holes = bp.holes.clone().unwrap_or_default();
                holes.push(rect(mn(ax, bx), mn(ay, by), mx(ax, bx), mx(ay, by)));
                bp.holes = Some(holes);
            }
        }
    };
    let mut out = vec![];
    if kind == "feet" {
        // Kufe von vorne nach hinten, Bogen unten zwischen den Füßen
        let fw = mn(ld * 0.2, mx(3.0 * t, 20.0));
        let ah = bh - mx(2.0 * t, bh * 0.4);
        for x in [e, w - e - t] {
            let pts = if ah >= t && ld - 2.0 * fw > 2.0 * t {
                [vec![p(0.0, 0.0)], crate::boxflat::foot_cut(o.base_cut.as_deref().unwrap_or("step"), fw, ld - fw, ah), vec![p(ld, 0.0), p(ld, bh), p(0.0, bh)]].concat()
            } else {
                rect(0.0, 0.0, ld, bh)
            };
            let mut ft = Panel { at: Some(along(x, e, -bh)), ..panel("kitFoot", ld, bh, pts) };
            tabs(&mut ft, 0.0, ld, bh);
            out.push(ft);
        }
    } else {
        // Sockel: offene Kiste ohne Boden, ihre Wände beginnen über dem abgeschnittenen Bodenstreifen
        let frame = raw_panels(&BoxOptions { inner: false, w: lw, d: ld, h: bh + t, kind: Some("open".into()), lid: false, nx: None, ny: None, rowsz: None, colsz: None, drx: None, dry: None, base: None, top: None, ins_cols: None, ins_rows: None, rack: None, lift: None, side_grip: None, lock: None, card_on: None, stack: None, hang: None, flat: None, walls: None, ..o.clone() });
        let ident = |v: V3| v;
        for pn in frame.into_iter().filter(|pn| pn.name != "bottom") {
            let mut pn = Panel { name: "kitPlinth".into(), pts: clip_below(&pn.pts, t), at: pn.at.map(|a| move_place(&a, &ident, [e, e, -bh - t])), ..pn };
            let l = pn.w;
            tabs(&mut pn, t, l - t, bh + t);
            out.push(pn);
        }
    }
    out
}

/// Baukasten-Aufsatz als eigene Kiste (mit Boden); None: keiner gewählt oder zu niedrig für den Deckel
pub(crate) fn top_box(o: &BoxOptions, w: f64, d: f64) -> Option<BoxOptions> {
    let kind = match o.top.as_deref() {
        None | Some("none") => return None,
        Some(k) => crate::boxflat::lid_kind(k),
    };
    let th = o.toph.unwrap_or(40.0);
    let t = mx(0.1, o.t);
    let low = match kind {
        "hingetop" | DUO_RAIL => 6.0 * t,
        "slide" => 6.0 * t + 2.0,
        _ => 3.0 * t,
    };
    if !(th > 0.0 && mn(w, d) > 3.0 * t && th > low) {
        return None;
    }
    // der liegende Baukasten: Griffe, Verschluss und Etikett gehören zur oberen Kiste
    if o.flat.is_some() {
        return Some(BoxOptions { inner: false, w, d, h: th + t, kind: Some(kind.into()), lid: false, rowsz: None, colsz: None, top: None, base: None, hang: None, stack: None, ..o.clone() });
    }
    // Füße, Aufhängung, Stapeln und Etikett gehören zum Schrank, nicht zum Aufsatz; Einsatz und Tablett darf er haben
    Some(BoxOptions { inner: false, w, d, h: th + t, kind: Some(kind.into()), lid: false, rowsz: None, colsz: None, top: None, base: None, hang: None, stack: None, card_on: None, side_grip: None, lock: None, ..o.clone() })
}

/// Baukasten-Aufsatz: Kiste (Klappdeckel oder Stülpdeckel) mit den Außenmaßen des Schranks, aber ohne eigenen Boden –
/// ihre Wände beginnen eine Brettstärke tiefer und stehen im Schrankdeckel (siehe `join_top`). Zu niedrig für den Deckel: kein Aufsatz
pub fn kit_top(o: &BoxOptions, w: f64, d: f64, h: f64) -> Vec<Panel> {
    let Some(b) = top_box(o, w, d) else { return vec![] };
    let t = mx(0.1, o.t);
    let ps = raw_panels(&b);
    if matches!(b.kind.as_deref(), Some("hingetop" | DUO_RAIL)) && !ps.iter().any(|p| p.name == "hingeLid") {
        return vec![];
    }
    let ident = |v: V3| v;
    ps.into_iter().filter(|pn| pn.name != "bottom").map(|pn| Panel { at: pn.at.map(|a| move_place(&a, &ident, [0.0, 0.0, h - t])), ..pn }).collect()
}

fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Platten-Koordinaten (x, y, Tiefe) eines Weltpunkts
pub(crate) fn local(at: &Place, q: V3) -> (f64, f64, f64) {
    let d = [q[0] - at.o[0], q[1] - at.o[1], q[2] - at.o[2]];
    (dot3(d, at.u), dot3(d, at.v), dot3(d, at.n))
}

/// Punkt im Umriss (Strahl-Test, Löcher zählen nicht)
pub(crate) fn inside(pts: &[Pt2], x: f64, y: f64) -> bool {
    let n = pts.len();
    let mut c = false;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + n - 1) % n]);
        if (a.y > y) != (b.y > y) && x < a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y) {
            c = !c;
        }
    }
    c
}

/// Doppelte Punkte und Punkte mitten auf einer Geraden weg
fn tidy(pts: Vec<Pt2>) -> Vec<Pt2> {
    let mut v: Vec<Pt2> = vec![];
    for q in pts {
        if v.last().is_none_or(|l| (l.x - q.x).abs() > 1e-9 || (l.y - q.y).abs() > 1e-9) {
            v.push(q);
        }
    }
    while v.len() > 1 && (v[0].x - v[v.len() - 1].x).abs() < 1e-9 && (v[0].y - v[v.len() - 1].y).abs() < 1e-9 {
        v.pop();
    }
    loop {
        let n = v.len();
        let i = (0..n).position(|i| {
            let (a, q, b) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
            ((q.x - a.x) * (b.y - q.y) - (q.y - a.y) * (b.x - q.x)).abs() < 1e-9
        });
        match i {
            Some(i) if n > 3 => {
                v.remove(i);
            }
            _ => return v,
        }
    }
}

/// Umriss unterhalb von y = c abschneiden (Sutherland-Hodgman; der Rest oben hängt zusammen)
fn clip_below(pts: &[Pt2], c: f64) -> Vec<Pt2> {
    let n = pts.len();
    let mut out = vec![];
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let (ia, ib) = (a.y >= c - 1e-9, b.y >= c - 1e-9);
        if ia {
            out.push(a);
        }
        if ia != ib {
            out.push(p(a.x + (b.x - a.x) * (c - a.y) / (b.y - a.y), c));
        }
    }
    tidy(out)
}

/// Stück der Kante auf der Linie (waagrecht y = c, sonst x = c) von a bis b nach c2 verschieben – Zapfen oder Ausschnitt.
/// false, wenn keine Kante das Stück ganz enthält
fn bump(pts: &mut Vec<Pt2>, horiz: bool, c: f64, a: f64, b: f64, c2: f64) -> bool {
    let split = |q: Pt2| if horiz { (q.x, q.y) } else { (q.y, q.x) };
    let mk = |s: f64, k: f64| if horiz { p(s, k) } else { p(k, s) };
    let n = pts.len();
    for i in 0..n {
        let ((pa, qa), (pb, qb)) = (split(pts[i]), split(pts[(i + 1) % n]));
        if (qa - c).abs() > 1e-6 || (qb - c).abs() > 1e-6 || mn(pa, pb) > a - 1e-6 || mx(pa, pb) < b + 1e-6 {
            continue;
        }
        let ins = if pa < pb { [mk(a, c), mk(a, c2), mk(b, c2), mk(b, c)] } else { [mk(b, c), mk(b, c2), mk(a, c2), mk(a, c)] };
        pts.splice(i + 1..i + 1, ins);
        return true;
    }
    false
}

/// Ein Brett für Schrank und Aufsatz: der Schrankdeckel (Platte am Punkt `mid`) ist zugleich Boden des Aufsatzes.
/// In seinen Randstreifen greifen schon die Zinken der Schrankwände von unten; die Wände des Aufsatzes stecken von oben
/// mit je einem Zapfen im mittleren Drittel jedes Deckel-Zinkens (bei langen Kanten mehrere). So halten alle drei Teile
fn join_top(panels: &mut Vec<Panel>, top: Vec<Panel>, mid: V3, h: f64, t: f64, f: f64) {
    let si = panels.iter().position(|pn| {
        pn.name == "shelfEnd" && pn.at.as_ref().is_some_and(|at| {
            let (x, y, s) = local(at, mid);
            s > 0.0 && s < t && x > 0.0 && x < pn.w && y > 0.0 && y < pn.h
        })
    });
    let Some(si) = si else {
        panels.extend(top);
        return;
    };
    let sat = panels[si].at.unwrap();
    let (sw, sh) = (panels[si].w, panels[si].h);
    for mut wall in top {
        let Some(at) = wall.at else {
            panels.push(wall);
            continue;
        };
        let stands = matches!(wall.name.as_str(), "front" | "back" | "left" | "right") && (dot3(at.v, EZ) - 1.0).abs() < 1e-9 && (at.o[2] - (h - t)).abs() < 1e-6;
        if !stands {
            panels.push(wall);
            continue;
        }
        wall.pts = clip_below(&wall.pts, t);
        let world = |s: f64, k: f64| [0, 1, 2].map(|i| at.o[i] + at.u[i] * s + at.n[i] * k + at.v[i] * t / 2.0);
        // Stücke der Kante, in denen der Deckel bis außen reicht (seine Zinken), ohne die Ecken
        let (lo, hi) = (t + 1e-3, wall.w - t - 1e-3);
        let step = 0.05;
        let mut runs: Vec<(f64, f64)> = vec![];
        let mut s = lo;
        let mut start: Option<f64> = None;
        while s <= hi + 1e-9 {
            let (x, y, _) = local(&sat, world(s, t / 2.0));
            let inn = inside(&panels[si].pts, x, y);
            match (inn, start) {
                (true, None) => start = Some(s),
                (false, Some(a)) => {
                    runs.push((a, s - step));
                    start = None;
                }
                _ => {}
            }
            s += step;
        }
        if let Some(a) = start {
            runs.push((a, hi));
        }
        for (a, b) in runs {
            let l = b - a;
            let k = mx(1.0, js_round(l / (3.0 * f)));
            for i in 0..k as usize {
                let (s1, s2) = (a + l * (3 * i + 1) as f64 / (3.0 * k), a + l * (3 * i + 2) as f64 / (3.0 * k));
                if s2 - s1 < 1.0 {
                    continue;
                }
                // Ausschnitt im Deckel: Linie am Rand (Wand-Außenseite) bis eine Brettstärke nach innen
                let (o1, i1, o2) = (local(&sat, world(s1, 0.0)), local(&sat, world(s1, t)), local(&sat, world(s2, 0.0)));
                let horiz = (o1.0 - o2.0).abs() > (o1.1 - o2.1).abs();
                let (c, c2, ea, eb) = if horiz { (o1.1, i1.1, o1.0, o2.0) } else { (o1.0, i1.0, o1.1, o2.1) };
                let edge = if horiz { sh } else { sw };
                let (c, c2) = if c.abs() < 1e-6 || (c - edge).abs() < 1e-6 { (c, c2) } else { (c2, c) };
                let mut wp = wall.pts.clone();
                let mut sp = panels[si].pts.clone();
                if bump(&mut wp, true, t, s1, s2, 0.0) && bump(&mut sp, horiz, c, mn(ea, eb), mx(ea, eb), c2) {
                    wall.pts = wp;
                    panels[si].pts = sp;
                }
            }
        }
        panels.push(wall);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::jsmath::to_fixed;
    use serde_json::Value;
    use std::io::Read;

    fn flat_nums(v: &Value) -> Option<Vec<f64>> {
        match v {
            Value::Number(n) => Some(vec![n.as_f64().unwrap()]),
            Value::Array(a) => {
                let mut out = vec![];
                for e in a {
                    out.extend(flat_nums(e)?);
                }
                Some(out)
            }
            Value::Object(o) => {
                let mut keys: Vec<&String> = o.keys().collect();
                keys.sort();
                let mut out = vec![];
                for k in keys {
                    out.extend(flat_nums(&o[k])?);
                }
                Some(out)
            }
            _ => None,
        }
    }
    fn digest(v: &Value) -> Value {
        match v {
            Value::Array(a) => match flat_nums(v) {
                Some(f) if f.len() > 64 => {
                    let text = f.iter().map(|x| to_fixed(*x, 6)).collect::<Vec<_>>().join(",");
                    let mut h: u32 = 0x811c9dc5;
                    for b in text.bytes() {
                        h = (h ^ b as u32).wrapping_mul(0x01000193);
                    }
                    serde_json::json!({ "n": f.len(), "h": h })
                }
                _ => Value::Array(a.iter().map(digest).collect()),
            },
            Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), digest(x))).collect()),
            _ => v.clone(),
        }
    }
    /// Zahlen auf 1e-9, der Rest genau
    fn same(a: &Value, b: &Value, at: &str) {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{at}: {x} vs {y}");
            }
            (Value::Array(x), Value::Array(y)) => {
                assert_eq!(x.len(), y.len(), "{at}: length");
                for (k, (p, q)) in x.iter().zip(y).enumerate() {
                    same(p, q, &format!("{at}[{k}]"));
                }
            }
            (Value::Object(x), Value::Object(y)) => {
                let (mut kx, mut ky): (Vec<_>, Vec<_>) = (x.keys().collect(), y.keys().collect());
                kx.sort();
                ky.sort();
                assert_eq!(kx, ky, "{at}: keys");
                for (k, p) in x {
                    same(p, &y[k], &format!("{at}.{k}"));
                }
            }
            _ => assert_eq!(a, b, "{at}"),
        }
    }

    /// Eine Ecke, die nur an einer Spitze an der Platte hängt (gleicher Punkt zweimal im Umriss), fällt beim Schneiden ab
    pub(crate) fn pinched(pts: &[Pt2]) -> Option<Pt2> {
        let key = |q: &Pt2| ((q.x * 1e6).round() as i64, (q.y * 1e6).round() as i64);
        let mut seen = std::collections::HashSet::new();
        pts.iter().find(|q| !seen.insert(key(q))).copied()
    }

    /// Stehsammler: vorne der hohe Rücken, hinten die niedrige Seite, die Seiten gerade oder geschwungen geschnitten. Die
    /// Platten füllen die Schale bis zur Schnittkante genau einmal, darüber ist nichts; Griffloch oben im Rücken, der
    /// Etikettenhalter darunter
    #[test]
    fn magazine_file_has_a_tall_spine_and_cut_sides() {
        let o = |cut: &str, grip: bool, card: bool| BoxOptions {
            w: 90.0, d: 240.0, h: 300.0, t: 3.0, finger: 10.0, kind: Some("file".into()), file_low: Some(30.0),
            file_cut: Some(cut.into()), file_grip: Some(grip), card_on: card.then(|| "front".into()), ..Default::default()
        };
        let mut sizes = vec![];
        for cut in ["curve", "straight"] {
            let b = o(cut, true, true);
            let ps = raw_panels(&b);
            let get = |n: &str| ps.iter().find(|p| p.name == n).unwrap_or_else(|| panic!("{cut}: no {n}"));
            assert_eq!((get("front").h, get("back").h), (300.0, 90.0), "{cut}");
            // the side stays under its cut line, and reaches it at both ends
            let side = get("left");
            assert!(side.pts.iter().all(|q| q.y <= file_cut_height(&b, q.x) + 1e-6), "{cut}: side above the cut");
            assert!(side.pts.iter().any(|q| (q.x - 240.0).abs() < 1e-6 && (q.y - 90.0).abs() < 1e-6), "{cut}");
            assert!(side.pts.iter().any(|q| (q.x - 3.0).abs() < 1e-6 && (q.y - 300.0).abs() < 1e-6), "{cut}");
            sizes.push(side.pts.len());
            // every point of the shell below the cut is covered once, above it nothing
            let placed: Vec<(Vec<Pt2>, Place)> = ps.iter().filter(|p| !p.name.starts_with("card")).filter_map(|p| p.at.map(|a| (p.pts.clone(), a))).collect();
            let (twice, empty) = shell_check(&placed, 3.0, 90.0, 240.0, 300.0, false, 2.5);
            assert!(twice.is_empty(), "{cut}: twice at {:?}", &twice[..twice.len().min(5)]);
            for q in &empty {
                let top = if q[1] > 237.0 && q[0] > 3.0 && q[0] < 87.0 { 90.0 } else { file_cut_height(&b, q[1]) };
                assert!(q[2] > top - 0.6, "{cut}: gap below the cut at {q:?}");
            }
            for (y, z) in [(120.0, 299.0), (200.0, 250.0), (238.0, 95.0)] {
                if z > file_cut_height(&b, y) + 1.0 {
                    assert_eq!(occupied(&placed, 3.0, [1.5, y, z]), 0, "{cut}: side above the cut at y {y}");
                }
            }
            // grip slot near the top of the spine, clear of the finger joints; the label holder below it
            let front = get("front");
            let hs = front.holes.as_ref().expect("grip");
            assert_eq!(hs.len(), 1);
            let (x0, x1) = hs[0].iter().fold((f64::MAX, f64::MIN), |(a, c), q| (a.min(q.x), c.max(q.x)));
            let (y0, y1) = hs[0].iter().fold((f64::MAX, f64::MIN), |(a, c), q| (a.min(q.y), c.max(q.y)));
            assert!(x0 > 3.0 + 4.0 && x1 < 87.0 - 4.0 && y1 < 300.0 - 9.0 && y1 - y0 > 19.0, "{cut}: {x0} {x1} {y0} {y1}");
            let frame = get("cardFrame").at.unwrap();
            assert!(frame.o[2] + get("cardFrame").h < y0 - 3.0, "{cut}: label holder not below the grip");
            assert!(frame.o[1] < 0.0, "{cut}: label holder not on the outside of the spine");
        }
        assert!(sizes[0] > sizes[1] + 20, "the curve has more points than the straight cut");
        // default: the low side is 35 % of the height; a narrow spine gets a round hole, a very narrow one none
        let d = BoxOptions { file_low: None, ..o("curve", false, false) };
        let ps = raw_panels(&d);
        assert_eq!(ps.iter().find(|p| p.name == "back").unwrap().h, 105.0);
        assert!(ps.iter().find(|p| p.name == "front").unwrap().holes.is_none(), "no grip unless asked");
        assert!(!ps.iter().any(|p| p.name.starts_with("card")));
        for (w, n) in [(40.0, 1), (30.0, 0)] {
            let ps = raw_panels(&BoxOptions { w, ..o("curve", true, false) });
            assert_eq!(ps.iter().find(|p| p.name == "front").unwrap().holes.as_ref().map_or(0, Vec::len), n, "w {w}");
        }
        // the low side never falls below room for its finger joints nor reaches the full height
        for (pct, want) in [(1.0, 30.0), (99.0, 270.0)] {
            let ps = raw_panels(&BoxOptions { file_low: Some(pct), ..o("curve", false, false) });
            assert_eq!(ps.iter().find(|p| p.name == "back").unwrap().h, want, "{pct} %");
        }
        let tiny = BoxOptions { h: 20.0, file_low: Some(10.0), ..o("curve", false, false) };
        assert_eq!(raw_panels(&tiny).iter().find(|p| p.name == "back").unwrap().h, 14.0);
    }

    /// Sichtlagerkasten: vorne niedrig, hinten hoch, die Seiten ohne Angabe gerade geschnitten; die Platten füllen die Schale
    /// bis zur Schnittkante genau einmal; Schlüssellöcher hinten, Etikettenhalter vorne
    #[test]
    fn parts_bin_has_a_low_front_and_hangs() {
        let o = |cut: Option<&str>| BoxOptions {
            w: 120.0, d: 200.0, h: 120.0, t: 3.0, finger: 10.0, kind: Some("bin".into()), file_cut: cut.map(Into::into),
            hang: Some(8.0), card_on: Some("front".into()), ..Default::default()
        };
        let mut sizes = vec![];
        for cut in [None, Some("curve")] {
            let b = o(cut);
            let ps = raw_panels(&b);
            let get = |n: &str| ps.iter().find(|p| p.name == n).unwrap_or_else(|| panic!("{cut:?}: no {n}"));
            assert_eq!((get("front").h, get("back").h), (60.0, 120.0), "{cut:?}");
            let side = get("left");
            assert!(side.pts.iter().all(|q| q.y <= file_cut_height(&b, q.x) + 1e-6), "{cut:?}: side above the cut");
            assert!(side.pts.iter().any(|q| q.x.abs() < 1e-6 && (q.y - 60.0).abs() < 1e-6), "{cut:?}");
            assert!(side.pts.iter().any(|q| (q.x - 197.0).abs() < 1e-6 && (q.y - 120.0).abs() < 1e-6), "{cut:?}");
            sizes.push(side.pts.len());
            let placed: Vec<(Vec<Pt2>, Place)> = ps.iter().filter(|p| !p.name.starts_with("card")).filter_map(|p| p.at.map(|a| (p.pts.clone(), a))).collect();
            let (twice, empty) = shell_check(&placed, 3.0, 120.0, 200.0, 120.0, false, 2.0);
            assert!(twice.is_empty(), "{cut:?}: twice at {:?}", &twice[..twice.len().min(5)]);
            for q in &empty {
                let top = if q[1] < 3.0 && q[0] > 3.0 && q[0] < 117.0 { 60.0 } else { file_cut_height(&b, q[1]) };
                assert!(q[2] > top - 0.6, "{cut:?}: gap below the cut at {q:?}");
            }
            for (y, z) in [(20.0, 110.0), (100.0, 115.0)] {
                if z > file_cut_height(&b, y) + 1.0 {
                    assert_eq!(occupied(&placed, 3.0, [1.5, y, z]), 0, "{cut:?}: side above the cut at y {y}");
                }
            }
            // keyholes in the tall back, the label holder on the outside of the low front
            assert_eq!(get("back").holes.as_ref().map_or(0, Vec::len), 2, "{cut:?}");
            let frame = get("cardFrame");
            let at = frame.at.unwrap();
            assert!(at.o[1] < 0.0 && at.o[2] + frame.h < 60.0, "{cut:?}: label holder not on the front");
        }
        assert!(sizes[1] > sizes[0] + 20, "the straight cut is the default, the curve has more points");
        // the default low front is half the height
        let ps = raw_panels(&BoxOptions { file_low: Some(30.0), ..o(None) });
        assert_eq!(ps.iter().find(|p| p.name == "front").unwrap().h, 36.0);
    }

    /// Treasure chest: an open box under a round lid (two caps, one bent strip). The lid turns on two square pegs behind
    /// the back edge: at no angle up to 100° does any part of the lid enter the box, the cheeks or the pegs
    #[test]
    fn chest_lid_opens_without_touching_the_box() {
        let o = BoxOptions { w: 160.0, d: 100.0, h: 120.0, t: 3.0, finger: 10.0, kind: Some("chest".into()), ..Default::default() };
        let c = chest_dims(&o);
        assert_eq!((c.hb, c.rim, c.rise, c.knuckle), (72.0, 13.0, 35.0, 5.0));
        assert!(c.hole > hypot2(3.0, 3.0) + 0.29, "the square peg must turn in the round hole");
        let ps = raw_panels(&o);
        let count = |n: &str| ps.iter().filter(|p| p.name == n).count();
        assert_eq!([count("front"), count("back"), count("left"), count("right"), count("bottom")], [1; 5]);
        assert_eq!([count("chestCap"), count("chestLid"), count("chestCheek"), count("chestPeg")], [2, 1, 2, 2]);
        assert_eq!(ps.iter().find(|p| p.name == "front").unwrap().h, 72.0);
        // the strip: as long as its bent middle line, notches where the caps' tabs come through
        let strip = ps.iter().find(|p| p.name == "chestLid").unwrap();
        let wr = strip.wrap.as_ref().unwrap();
        assert!(wr.along_x && wr.z1 == 160.0);
        let path: f64 = wr.lp.windows(2).map(|q| hypot2(q[1].x - q[0].x, q[1].y - q[0].y)).sum();
        assert!((path - strip.w).abs() < 0.3, "strip {} vs path {path}", strip.w);
        assert!((wr.lp.iter().fold(0.0, |m: f64, q| m.max(q.y)) + 1.5 - 120.0).abs() < 1e-9, "the lid reaches the full height");
        let cap = ps.iter().find(|p| p.name == "chestCap").unwrap();
        let tabs = tabs_on(c.rim, 3.0, 10.0);
        assert!(!tabs.is_empty());
        for [a, b] in &tabs {
            assert!(cap.pts.contains(&p(0.0, *a)) && cap.pts.contains(&p(0.0, *b)));
            for y in [0.0, 3.0, 157.0, 160.0] {
                assert!(strip.pts.contains(&p(*a, y)) && strip.pts.contains(&p(*b, y)), "notch {a}…{b} at {y}");
            }
        }
        let lines = strip.lines.as_ref().unwrap();
        assert!(lines.len() > 20);
        assert!(lines.iter().flatten().all(|q| q.x >= c.rim - 3.0 - 1e-9 && q.x <= strip.w - c.rim + 3.0 + 1e-9), "bend cuts only over the arc");
        // every hole and peg sits on the same axis behind the top of the back
        let axis = [1.5, 100.0, 77.0];
        let world = |a: &Place, x: f64, y: f64, s: f64| [0, 1, 2].map(|k| a.o[k] + a.u[k] * x + a.v[k] * y + a.n[k] * s);
        let centre = |r: &[Pt2]| (r.iter().map(|q| q.x).sum::<f64>() / r.len() as f64, r.iter().map(|q| q.y).sum::<f64>() / r.len() as f64);
        for pn in ps.iter().filter(|p| matches!(p.name.as_str(), "chestCap" | "chestCheek" | "chestPeg")) {
            let (x, y) = centre(pn.holes.as_ref().map_or(&pn.pts, |h| &h[0]));
            let q = world(pn.at.as_ref().unwrap(), x, y, 1.5);
            assert!((q[1] - axis[1]).abs() < 1e-6 && (q[2] - axis[2]).abs() < 1e-6, "{} off the axis: {q:?}", pn.name);
        }
        // turn the lid (caps sampled inside, strip on both faces) and look for anything else in the way
        let fixed: Vec<(Vec<Pt2>, Place)> = ps.iter().filter(|p| !matches!(p.name.as_str(), "chestCap" | "chestLid")).filter_map(|p| p.at.map(|a| (p.pts.clone(), a))).collect();
        let mut lid: Vec<[f64; 3]> = vec![];
        for pn in ps.iter().filter(|p| p.name == "chestCap") {
            let at = pn.at.unwrap();
            let hole = &pn.holes.as_ref().unwrap()[0];
            for i in 0..=110 {
                for j in 0..=50 {
                    let (x, y) = (i as f64, j as f64);
                    if inside(&pn.pts, x, y) && !inside(hole, x, y) {
                        lid.push(world(&at, x, y, 1.5));
                    }
                }
            }
        }
        for k in 0..wr.lp.len() - 1 {
            let (a, b) = (wr.lp[k], wr.lp[k + 1]);
            let l = hypot2(b.x - a.x, b.y - a.y);
            let nrm = [(b.y - a.y) / l, -(b.x - a.x) / l];
            for side in [-1.4, 1.4] {
                let (y, z) = (a.x + nrm[0] * side, a.y.max(72.05) + nrm[1] * side);
                for x in [0.5, 2.5, 40.0, 80.0, 157.5, 159.5] {
                    lid.push([x, y, z]);
                }
            }
        }
        for deg in (0..=100).step_by(5) {
            let th = (deg as f64).to_radians();
            for q in &lid {
                let (y, z) = (q[1] - axis[1], q[2] - axis[2]);
                let r = [q[0], axis[1] + y * th.cos() + z * th.sin(), axis[2] + z * th.cos() - y * th.sin()];
                assert_eq!(occupied(&fixed, 3.0, r), 0, "lid at {deg}° runs into something at {r:?}");
            }
        }
        // too shallow for an arc over the hinge: only the box is left, the window then says it is too small
        let flat_ = raw_panels(&BoxOptions { d: 20.0, ..o.clone() });
        assert!(!flat_.iter().any(|p| p.name.starts_with("chest")));
        // the lid height follows the setting and leaves the box at least 3 t + 4 high
        assert_eq!(chest_dims(&BoxOptions { chest_lid: Some(25.0), ..o.clone() }).hb, 90.0);
        assert_eq!(chest_dims(&BoxOptions { chest_lid: Some(70.0), ..o.clone() }).rise, 50.0);
    }

    /// treasure chest: a pattern goes into the walls and both lid sides, keeps clear of the cheeks (glued there) and
    /// of the lid edge (the strip is glued along it); an insert stands in the lower box below its rim; feet go under it
    #[test]
    fn chest_takes_pattern_insert_and_feet() {
        let o = BoxOptions { w: 200.0, d: 120.0, h: 150.0, t: 3.0, finger: 10.0, kerf: 0.0, kind: Some("chest".into()), pattern: Some("love".into()), pattern_on: Some("all".into()), pattern_size: Some(10.0), pattern_web: Some(3.0), ..Default::default() };
        let c = chest_dims(&o);
        let ps = box_panels(&o);
        let count = |n: &str| ps.iter().filter(|p| p.name == n).map(|p| p.holes.as_ref().map_or(0, Vec::len)).collect::<Vec<_>>();
        for n in ["front", "back", "left", "right"] {
            assert!(count(n)[0] >= 4, "{n}: {:?}", count(n));
        }
        // one hinge hole plus the pattern in each lid side, all clear of the edge
        assert!(count("chestCap").iter().all(|&k| k >= 3), "{:?}", count("chestCap"));
        for cap in ps.iter().filter(|p| p.name == "chestCap") {
            for h in cap.holes.iter().flatten().skip(1) {
                assert!(clear_inside(&cap.pts, h, 3.0 - 1e-6), "pattern hole touches the lid edge");
            }
        }
        // no pattern hole behind a cheek (in the side walls and lid sides)
        let world = |a: &Place, q: &Pt2| [0, 1, 2].map(|k| a.o[k] + a.u[k] * q.x + a.v[k] * q.y);
        let cheeks: Vec<[f64; 4]> = ps
            .iter()
            .filter(|p| p.name == "chestCheek")
            .map(|p| p.pts.iter().map(|q| world(&p.at.unwrap(), q)).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, v| [b[0].min(v[1]), b[1].min(v[2]), b[2].max(v[1]), b[3].max(v[2])]))
            .collect();
        assert_eq!(cheeks.len(), 2);
        let mut side_holes = 0;
        for pn in ps.iter().filter(|p| matches!(p.name.as_str(), "left" | "right" | "chestCap")) {
            let a = pn.at.unwrap();
            let first = if pn.name == "chestCap" { 1 } else { 0 };
            for h in pn.holes.iter().flatten().skip(first) {
                side_holes += 1;
                for q in h {
                    let v = world(&a, q);
                    for b in &cheeks {
                        let out = (b[0] - v[1]).max(v[1] - b[2]).max(b[1] - v[2]).max(v[2] - b[3]);
                        assert!(out >= 3.0 - 1e-6, "{} hole at y {:.1} z {:.1} behind a cheek", pn.name, v[1], v[2]);
                    }
                }
            }
        }
        assert!(side_holes > 10);
        // insert with compartments: stands on the bottom, its top stays below the rim of the lower box
        let ins = box_panels(&BoxOptions { ins_cols: Some(3.0), ins_rows: Some(2.0), pattern: None, ..o.clone() });
        let parts: Vec<&Panel> = ins.iter().filter(|p| p.name == "insX" || p.name == "insY").collect();
        assert_eq!(parts.len(), 3);
        let top = parts.iter().flat_map(|p| p.pts.iter().map(|q| world(&p.at.unwrap(), q)[2])).fold(f64::MIN, f64::max);
        assert!(top <= c.hb - 0.5 + 1e-6 && top > c.hb - 5.0, "insert top {top}, rim {}", c.hb);
        // feet under the bottom
        let feet = box_panels(&BoxOptions { base: Some("feet".into()), baseh: Some(15.0), pattern: None, ..o.clone() });
        let low = feet.iter().filter(|p| p.name == "kitFoot").flat_map(|p| p.pts.iter().map(|q| world(&p.at.unwrap(), q)[2])).fold(f64::MAX, f64::min);
        assert!((low + 15.0).abs() < 1e-6, "feet reach down to {low}");
        // without the chest parts (too shallow) nothing breaks
        let flat = box_panels(&BoxOptions { d: 20.0, ..o.clone() });
        assert!(!flat.iter().any(|p| p.name == "chestCap"));
    }
    /// bottle and tool carrier: every joint is filled by exactly one part (the board crosses the cross walls from above and
    /// has feet in the bottom), all cells are equally large, and the grip stays above the walls
    #[test]
    fn caddy_parts_fit_together() {
        let t = 3.0;
        for (grip, cols, rows, inner) in [("board", 3.0, 1.0, true), ("board", 1.0, 1.0, false), ("board", 4.0, 1.0, false), ("rod", 2.0, 2.0, false), ("rod", 1.0, 1.0, false), ("rod", 3.0, 1.0, false)] {
            let o = BoxOptions { w: 240.0, d: 150.0, h: 100.0, inner, t, finger: 10.0, kind: Some("caddy".into()), caddy: Some(CaddyOpts { grip: grip.into(), cols, rows, ..Default::default() }), ..Default::default() };
            let tag = format!("{grip} {cols}x{rows}");
            let ps = raw_panels(&o);
            let pl = caddy_plan(&o);
            let (w, d, h) = outer_size(&o);
            assert_eq!(pl.rows, if grip == "board" { 2 } else { rows as usize }, "{tag}");
            let n = |name: &str| ps.iter().filter(|p| p.name == name).count();
            let cross = cols as usize - 1;
            assert_eq!((n("divY"), n("caddyBoard"), n("gripPad"), n("divX")), if grip == "board" { (cross, 1, 2, 0) } else { (cross, 0, 0, rows as usize - 1) }, "{tag}");
            // never two parts in the same place (a fine grid through the whole carrier)
            let step = |a: f64, b: f64, k: usize| (0..k).map(move |i| a + (b - a) * (i as f64 + 0.37) / k as f64);
            for z in step(0.0, pl.top, 61) {
                for y in step(0.0, d, 61) {
                    for x in step(0.0, w, 97) {
                        let own = owners_at(&ps, [x, y, z], t);
                        assert!(own.len() <= 1, "{tag}: {:?} share {x:.1} {y:.1} {z:.1}", own.iter().map(|i| &ps[*i].name).collect::<Vec<_>>());
                    }
                }
            }
            // the joints are full: tabs of the walls in the sides, feet of the board in the bottom
            let mid = |i: usize| t + i as f64 * (pl.cell[0] + t) + pl.cell[0] / 2.0;
            let name = |q: V3| owners_at(&ps, q, t).first().map(|i| ps[*i].name.clone()).unwrap_or_default();
            if grip == "board" {
                for x in [t / 2.0, w - t / 2.0] {
                    assert_eq!(name([x, d / 2.0 + 0.1, t + (h - t) / 2.0]), "caddyBoard", "{tag}");
                }
                for i in 0..pl.cols {
                    assert_eq!(name([mid(i), d / 2.0 + 0.1, t / 2.0]), "caddyBoard", "{tag}: foot {i}");
                }
                // at a crossing the board is on top, the cross wall below
                for i in 1..pl.cols {
                    let x = t + i as f64 * (pl.cell[0] + t) - t / 2.0;
                    assert_eq!((name([x, d / 2.0 + 0.1, t + 2.0]), name([x, d / 2.0 + 0.1, h - 2.0])), ("divY".into(), "caddyBoard".into()), "{tag}");
                }
            }
            // equal cells: the middle of each is free, its walls are where the plan says
            for i in 0..pl.cols {
                for j in 0..pl.rows {
                    let y = t + j as f64 * (pl.cell[1] + t);
                    let x = mid(i) - pl.cell[0] / 2.0;
                    for q in [[x + 0.05, y + 0.05], [x + pl.cell[0] - 0.05, y + pl.cell[1] - 0.05]] {
                        assert_eq!(name([q[0], q[1], t + 5.0]), "", "{tag}: cell {i} {j}");
                    }
                    assert_ne!(name([x - 0.05, y + 4.0, t + 5.0]), "", "{tag}: wall left of cell {i} {j}");
                    assert_ne!(name([x + 4.0, y - 0.05, t + 5.0]), "", "{tag}: wall before cell {i} {j}");
                }
            }
            // the grip: hole or rod well above the walls, the plates inside their size
            let low = pl.hole.map(|q| q[2] - q[1] / 2.0).or(pl.rod.map(|q| q[1] - q[0] / 2.0)).unwrap();
            assert!(low > h + 9.0, "{tag}: {low}");
            for pn in &ps {
                let b = pn.pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
                assert!(b[0].abs() < 1e-6 && b[1].abs() < 1e-6 && (b[2] - pn.w).abs() < 1e-6 && (b[3] - pn.h).abs() < 1e-6, "{tag}: {} {b:?}", pn.name);
                for hl in pn.holes.iter().flatten().filter(|_| ["caddyBoard", "gripPad"].contains(&pn.name.as_str())) {
                    assert!(clear_inside(&pn.pts, hl, 11.9), "{tag}: {} hole near the edge", pn.name);
                }
            }
        }
    }

    /// own cell sizes and left-out wall pieces: every piece stands where the plan says, reaches the far side of the wall it
    /// ends at, never shares a place with another part, and the outer walls only have slots where a piece arrives
    #[test]
    fn cells_with_own_sizes_and_left_out_walls() {
        let t = 3.0;
        let kinds = [("tray", 100.0), ("traylid", 60.0), ("jewel", 70.0), ("open", 60.0), ("closed", 60.0)];
        for (kind, h) in kinds {
            for (off, x, y) in [
                ("", vec![], vec![]),
                ("", vec![40.0, 0.0, 25.0], vec![0.0, 30.0]),
                ("v1.1", vec![40.0], vec![]),
                ("h1.2 h1.3", vec![], vec![20.0]),
                ("v1.2 h1.1", vec![], vec![]),
                ("v2.1 h2.3 v1.3 h1.1 h2.2", vec![30.0, 50.0, 40.0], vec![]),
                ("v9.1 h1.7 x1.1 v 1.1 v0.0 hä.1", vec![], vec![]),
            ] {
                let (cols, rows) = (3usize, 3usize);
                let fixed = CELL_KINDS.contains(&kind);
                let k = |v: usize| Some(v as f64 - if fixed { 1.0 } else { 0.0 });
                let o = BoxOptions { w: 180.0, d: 130.0, h, t, finger: 10.0, kind: Some(kind.into()), lid: LIDDED.contains(&kind),
                    nx: if fixed { k(rows) } else { None }, ny: if fixed { k(cols) } else { None }, ins_cols: if fixed { None } else { k(cols) }, ins_rows: if fixed { None } else { k(rows) },
                    walls: Some(WallOpts { x: x.clone(), y: y.clone(), off: off.into() }), ..Default::default() };
                let tag = format!("{kind} {off} {x:?} {y:?}");
                let ps = raw_panels(&o);
                let pl = cell_plan(&o).unwrap();
                assert_eq!((pl.xs.len(), pl.ys.len(), pl.fixed, pl.fit), (2, 2, fixed, [true, true]), "{tag}");
                let (across, back) = if fixed { ("divX", "divY") } else { ("insX", "insY") };
                let want = |lines: &[Vec<bool>]| lines.iter().map(|l| runs(l).len()).sum::<usize>();
                let n = |name: &str| ps.iter().filter(|p| p.name == name).count();
                assert_eq!((n(across), n(back)), (want(&pl.walls.h), want(&pl.walls.v)), "{tag}");
                // own sizes are met, the others share the rest
                for (axis, mm) in [(0, &x), (1, &y)] {
                    let got = pl.sizes(axis);
                    let full = [pl.w, pl.d][axis];
                    assert!((got.iter().sum::<f64>() + 2.0 * t - full).abs() < 1e-9, "{tag}");
                    for (i, v) in mm.iter().enumerate().filter(|(i, v)| **v > 0.0 && (*i < 2 || mm.contains(&0.0))) {
                        assert!((got[i] - v).abs() < 1e-9, "{tag}: cell {i} is {got:?}");
                    }
                }
                let hh = ps.iter().find(|p| p.name == across || p.name == back).unwrap().h;
                let name = |q: V3| owners_at(&ps, q, t).first().map(|i| ps[*i].name.clone()).unwrap_or_default();
                let mid = |c: &[f64], full: f64, i: usize| {
                    let at = [&[-t / 2.0], c, &[full + t / 2.0]].concat();
                    t + (at[i] + at[i + 1]) / 2.0
                };
                for i in 0..2 {
                    for r in 0..rows {
                        let q = name([t + pl.xs[i] + 0.1, mid(&pl.ys, pl.d, r), t + hh * 0.6]);
                        assert_eq!(q, if pl.walls.v[i][r] { back } else { "" }, "{tag}: v{}.{}", i + 1, r + 1);
                    }
                    for c in 0..cols {
                        let q = name([mid(&pl.xs, pl.w, c), t + pl.ys[i] + 0.1, t + hh * 0.6]);
                        assert_eq!(q, if pl.walls.h[i][c] { across } else { "" }, "{tag}: h{}.{}", i + 1, c + 1);
                    }
                    // every crossing: full of wood, the piece across is below, the other one above – up to the far faces
                    for j in 0..2 {
                        let (v, l) = (pl.walls.has_v(i, j), pl.walls.has_h(j, i));
                        for (dx, dy) in [(-1.4, -1.4), (1.4, -1.4), (-1.4, 1.4), (1.4, 1.4)] {
                            let at = |z: f64| name([t + pl.xs[i] + dx, t + pl.ys[j] + dy, t + z]);
                            let (low, high) = match (v, l) {
                                (true, true) => (across, back),
                                (true, false) => (back, back),
                                (false, true) => (across, across),
                                _ => ("", ""),
                            };
                            assert_eq!((at(hh * 0.2).as_str(), at(hh * 0.8).as_str()), (low, high), "{tag}: crossing {i} {j}");
                        }
                    }
                }
                let step = |b: f64, k: usize| (0..k).map(move |i| b * (i as f64 + 0.37) / k as f64);
                for z in step(h, 23) {
                    for y in step(130.0, 89) {
                        for x in step(180.0, 121) {
                            let own = owners_at(&ps, [x, y, z], t);
                            assert!(own.len() <= 1, "{tag}: {:?} share {x:.1} {y:.1} {z:.1}", own.iter().map(|i| &ps[*i].name).collect::<Vec<_>>());
                        }
                    }
                }
                if fixed {
                    // (without the holes for the hinge)
                    let bare = raw_panels(&BoxOptions { nx: Some(0.0), ny: Some(0.0), walls: None, ..o.clone() });
                    let holes = |ps: &[Panel], n: &str| ps.iter().find(|p| p.name == n).unwrap().holes.as_ref().map_or(0, Vec::len);
                    let slots = |n: &str| holes(&ps, n) - holes(&bare, n);
                    let ends = |l: &[Vec<bool>], k: usize| l.iter().filter(|s| s[k]).count();
                    assert_eq!([slots("left"), slots("right"), slots("front"), slots("back")], [ends(&pl.walls.h, 0), ends(&pl.walls.h, 2), ends(&pl.walls.v, 0), ends(&pl.walls.v, 2)], "{tag}");
                }
                for pn in ps.iter().filter(|p| p.name == across || p.name == back) {
                    let b = pn.pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
                    assert!(b[0].abs() < 1e-9 && b[1].abs() < 1e-9 && (b[2] - pn.w).abs() < 1e-9 && (b[3] - pn.h).abs() < 1e-9, "{tag}: {} {b:?} {} {}", pn.name, pn.w, pn.h);
                }
            }
        }
    }

    /// sizes that do not fit fall back to equal cells and say so; one direction only keeps all walls; the hold of the walls
    #[test]
    fn cell_limits_and_hold() {
        assert_eq!(cell_sizes(100.0, 3.0, 3, &[20.0]), Some(vec![20.0, 37.0, 37.0]));
        assert_eq!(cell_sizes(100.0, 3.0, 3, &[20.0, 30.0, 99.0]), Some(vec![20.0, 30.0, 44.0]));
        assert_eq!(cell_sizes(100.0, 3.0, 3, &[60.0, 32.0]), None);
        assert_eq!(cell_sizes(100.0, 3.0, 3, &[2.0]), None);
        assert_eq!(cell_sizes(100.0, 3.0, 3, &[0.0, f64::NAN, -4.0]), None);
        assert_eq!(cell_sizes(100.0, 3.0, 1, &[20.0]), None);
        let tray = |x: Vec<f64>, off: &str, nx: f64| BoxOptions { w: 100.0, d: 80.0, h: 40.0, t: 3.0, finger: 9.0, kind: Some("tray".into()), nx: Some(nx), ny: Some(2.0), walls: Some(WallOpts { x, y: vec![], off: off.into() }), ..Default::default() };
        let plain = |nx: f64| raw_panels(&BoxOptions { walls: None, ..tray(vec![], "", nx) });
        let too_big = tray(vec![90.0], "", 1.0);
        assert_eq!((cell_plan(&too_big).unwrap().fit, raw_panels(&too_big)), ([false, true], plain(1.0)));
        // only one direction: nothing can be left out
        assert_eq!(raw_panels(&tray(vec![], "v1.1", 0.0)), plain(0.0));
        // a hung box: the insert is shorter at the back, a cell there must be deeper than the screw heads
        let ins = |y: Vec<f64>| BoxOptions { w: 100.0, d: 80.0, h: 60.0, t: 3.0, finger: 9.0, kind: Some("open".into()), hang: Some(8.0), ins_cols: Some(2.0), ins_rows: Some(2.0), walls: Some(WallOpts { x: vec![], y, off: String::new() }), ..Default::default() };
        assert_eq!(cell_plan(&ins(vec![0.0, 20.0])).unwrap().fit, [true, true]);
        assert_eq!(cell_plan(&ins(vec![0.0, 5.0])).unwrap().fit, [true, false]);
        assert!(cell_plan(&BoxOptions { ins_cols: None, ins_rows: None, ..ins(vec![]) }).is_none());

        let hold = |off: &str, fixed: bool| cell_walls(off, 3, 3).hold(fixed);
        let h = |alone: usize, slides: bool| WallHold { alone, slides };
        assert_eq!((hold("", true), hold("", false)), (h(0, false), h(0, false)));
        // a T: fixed walls hold it, the loose one can slide away from the bar
        let tee = "h1.1 h1.2 h1.3 v1.1 v1.2 v1.3 v2.2 v2.3";
        assert_eq!(cell_walls(tee, 3, 3).hold(true), h(0, false));
        assert_eq!(cell_walls(tee, 3, 3).hold(false), h(2, false), "bar and stub do not meet");
        let tee = "h2.1 h2.2 h2.3 v1.1 v1.2 v1.3 v2.2 v2.3";
        assert_eq!((hold(tee, true), hold(tee, false)), (h(0, false), h(0, true)));
        // a short piece in the middle that meets nothing
        let lone = "h1.1 h1.3 h2.1 h2.2 h2.3 v1.1 v1.2 v1.3 v2.1 v2.2 v2.3";
        assert_eq!((hold(lone, true), hold(lone, false)), (h(1, false), h(1, false)));
        // a ring in the middle: stands by itself, but is not joined to the box
        let ring = "v1.1 v1.3 v2.1 v2.3 h1.1 h1.3 h2.1 h2.3";
        assert_eq!((hold(ring, true), hold(ring, false)), (h(4, false), h(0, true)));
    }

    /// the grip pads lie on the board, around the hole, the rod hole is a little larger than the rod; whatever has no room
    /// gives no grip
    #[test]
    fn caddy_grip_and_limits() {
        let o = |k: CaddyOpts, w: f64, d: f64| BoxOptions { w, d, h: 100.0, t: 3.0, finger: 10.0, kind: Some("caddy".into()), caddy: Some(k), ..Default::default() };
        let c = CaddyOpts::default();
        let ps = raw_panels(&o(c.clone(), 240.0, 160.0));
        let board = ps.iter().find(|p| p.name == "caddyBoard").unwrap();
        for pad in ps.iter().filter(|p| p.name == "gripPad") {
            let at = pad.at.unwrap();
            assert!(pad.pts.iter().all(|q| inside(&board.pts, q.x + at.o[0], q.y + at.o[2])), "pad stands over the board");
            let (a, b) = (&pad.holes.as_ref().unwrap()[0], &board.holes.as_ref().unwrap()[0]);
            assert!(a.iter().zip(b).all(|(m, n)| (m.x + at.o[0] - n.x).hypot(m.y + at.o[2] - n.y) < 1e-6));
            assert!(at.o[2] > 100.0, "pad above the cross walls");
        }
        assert_eq!(raw_panels(&o(CaddyOpts { pads: false, ..c.clone() }, 240.0, 160.0)).len(), ps.len() - 2);
        // too narrow for a hand
        assert_eq!(caddy_plan(&o(c.clone(), 80.0, 160.0)).hole, None);
        // a low grip is raised until hole and pads are above the walls
        assert!((caddy_plan(&o(CaddyOpts { up: 0.0, ..c.clone() }, 240.0, 160.0)).top - 158.0).abs() < 1e-9);
        let rod = CaddyOpts { grip: "rod".into(), rod: 25.0, ..c };
        let ps = raw_panels(&o(rod.clone(), 240.0, 160.0));
        for n in ["left", "right"] {
            let pn = ps.iter().find(|p| p.name == n).unwrap();
            let hl = pn.holes.as_ref().unwrap().iter().max_by(|a, b| a[0].y.total_cmp(&b[0].y)).unwrap();
            let dia = hl.iter().map(|q| q.x).fold(f64::MIN, f64::max) - hl.iter().map(|q| q.x).fold(f64::MAX, f64::min);
            assert!((dia - 25.2).abs() < 0.01 && clear_inside(&pn.pts, hl, 9.8), "{n}: {dia}");
        }
        assert_eq!(caddy_plan(&o(rod, 240.0, 40.0)).rod, None);
    }

    /// patterns never cross a slanted edge: gables of the carrier, sides of the bin and the magazine file
    #[test]
    fn patterns_stay_inside_slanted_sides() {
        for kind in ["caddy", "bin", "file"] {
            for cut in ["straight", "curve"] {
                let o = BoxOptions { w: 200.0, d: 200.0, h: 200.0, t: 3.0, finger: 10.0, kind: Some(kind.into()), file_cut: Some(cut.into()), caddy: Some(CaddyOpts { grip: "rod".into(), ..Default::default() }),
                    pattern: Some("circles".into()), pattern_on: Some("all".into()), pattern_size: Some(14.0), pattern_web: Some(4.0), ..Default::default() };
                let ps = box_panels(&o);
                for pn in ps.iter().filter(|p| p.name == "left" || p.name == "right") {
                    let hs = pn.holes.as_ref().unwrap();
                    assert!(hs.len() > 10, "{kind} {cut}: {}", hs.len());
                    let round: Vec<_> = hs.iter().filter(|h| h.len() > 8).collect();
                    assert!(round.iter().all(|h| clear_inside(&pn.pts, h, 3.9)), "{kind} {cut}: a hole reaches the edge");
                }
            }
        }
    }

    /// electronics enclosure: a real M3 screw and its nut, put in from the hole in the lid, touch no material, and the nut
    /// is held on both sides; the lid lies on the walls and only stands out left and right
    #[test]
    fn case_screws_and_nuts_have_room() {
        let o = |t: f64, screw: &str, tool: f64| BoxOptions { w: 160.0, d: 110.0, h: 60.0, t, finger: 9.0, tool: Some(tool), kind: Some("case".into()), case: Some(CaseOpts { screw: screw.into(), ..Default::default() }), ..Default::default() };
        for (t, screw, tool) in [(3.0, "m3", 0.0), (4.0, "m3", 0.0), (6.0, "m3", 0.0), (6.0, "m3", 3.175), (3.0, "m4", 0.0), (8.0, "m4", 4.0)] {
            let o = o(t, screw, tool);
            let ps = raw_panels(&o);
            let sc = case_screws(&o).unwrap();
            let lid = ps.iter().find(|p| p.name == "caseLid").unwrap();
            let la = lid.at.unwrap();
            assert_eq!((la.o, lid.w, lid.h), ([-sc.over, 0.0, 60.0], 160.0 + 2.0 * sc.over, 110.0));
            let (dia, af, high) = if screw == "m4" { (4.0, 7.0, 3.2) } else { (3.0, 5.5, 2.4) };
            assert_eq!(lid.holes.as_ref().unwrap().iter().filter(|h| h.len() == 32).count(), 2 * sc.at.len());
            assert_eq!(sc.at.len(), 2);
            for x in [t / 2.0, 160.0 - t / 2.0] {
                for &y in &sc.at {
                    // shank from the top of the lid to its end
                    let end = 60.0 + t - sc.len;
                    for k in 0..=60 {
                        let z = 60.0 + t - 0.001 - (sc.len - 0.002) * k as f64 / 60.0;
                        for e in [-dia / 2.0, 0.0, dia / 2.0] {
                            assert!(owners_at(&ps, [x, y + e, z], t).is_empty(), "{screw} t {t}: screw in the wood at {z}");
                        }
                    }
                    assert!(!owners_at(&ps, [x, y, end - 1.5 - tool], t).is_empty(), "wood below the slot");
                    // nut: directly below the upper edge of its slot, the screw goes right through it
                    let top = 60.0 - sc.slot.unwrap()[3];
                    assert!(top - high > end, "{screw} t {t}: screw too short for the nut");
                    assert!(!owners_at(&ps, [x, y + af / 2.0 - 0.1, top + 0.05], t).is_empty(), "nut has nothing to pull against");
                    for e in [-af / 2.0, 0.0, af / 2.0] {
                        for z in [top - 0.01, top - high] {
                            assert!(owners_at(&ps, [x, y + e, z], t).is_empty(), "{screw} t {t}: nut in the wood");
                        }
                    }
                    // laser cut: the sides hold the nut, it can't turn
                    if tool == 0.0 {
                        assert!(!owners_at(&ps, [x, y + af / 2.0 + 0.3, top - high / 2.0], t).is_empty());
                    }
                }
            }
            // every hole in the lid keeps at least 3 mm of wood to its edge
            for h in lid.holes.iter().flatten() {
                assert!(clear_inside(&lid.pts, h, 3.0), "{screw} t {t}");
            }
        }
        // wood screws: holes in the lid, no slots
        let w = o(6.0, "wood", 0.0);
        let plain = raw_panels(&BoxOptions { kind: Some("open".into()), ..w.clone() });
        let ps = raw_panels(&w);
        assert_eq!(ps.iter().find(|p| p.name == "left").unwrap().pts, plain.iter().find(|p| p.name == "left").unwrap().pts);
        // long side walls get more screws, very short ones just one, flat boxes no lid at all
        let n = |d: f64, h: f64| case_screws(&BoxOptions { d, h, ..o(3.0, "m3", 0.0) }).map(|s| s.at.len());
        assert_eq!((n(400.0, 60.0), n(30.0, 60.0), n(28.0, 60.0), n(17.0, 60.0), n(110.0, 18.0)), (Some(4), Some(2), Some(1), None, None));
        assert!(!raw_panels(&BoxOptions { h: 18.0, ..o(3.0, "m3", 0.0) }).iter().any(|p| p.name == "caseLid"));
    }

    /// the board sits where the window says: holes in the bottom at the sizes of the drawing, turned and moved; whatever
    /// does not fit is reported and left out
    #[test]
    fn case_board_and_openings() {
        let c0 = CaseOpts { cables: 0.0, vents: false, board: "none".into(), ..Default::default() };
        let o = |c: CaseOpts| BoxOptions { w: 160.0, d: 120.0, h: 80.0, t: 3.0, finger: 9.0, kind: Some("case".into()), case: Some(c), ..Default::default() };
        let holes = |o: &BoxOptions, n: &str| raw_panels(o).iter().find(|p| p.name == n).unwrap().holes.clone().unwrap_or_default();
        let mid = |h: &Vec<Pt2>| {
            let n = h.len() as f64;
            [h.iter().map(|q| q.x).sum::<f64>() / n, h.iter().map(|q| q.y).sum::<f64>() / n]
        };
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
        for b in &CASE_BOARDS {
            let oo = o(CaseOpts { board: b.id.into(), dx: 10.0, dy: -5.0, ..c0.clone() });
            let hs = holes(&oo, "bottom");
            assert_eq!(hs.len(), 4, "{}", b.id);
            // from the front left corner of the board
            let corner = [80.0 + 10.0 - b.w / 2.0, 60.0 - 5.0 - b.h / 2.0];
            assert!(hs.iter().zip(b.at).all(|(h, q)| near(mid(h), [corner[0] + q[0], corner[1] + q[1]])), "{}", b.id);
            assert_eq!(case_missing(&oo), CaseMiss::default());
        }
        // Uno turned once to the left: its left edge (USB) points to the front
        let turned = case_board(&o(CaseOpts { board: "uno".into(), turn: 90.0, ..c0.clone() })).unwrap();
        let usb = [turned.holes[0], turned.holes[2]];
        assert!(usb.iter().all(|q| q[1] < 60.0 - 15.0), "{usb:?}");
        assert!((turned.rect[2] - turned.rect[0] - 53.34).abs() < 1e-9 && (turned.rect[3] - turned.rect[1] - 68.58).abs() < 1e-9);
        // own spacing; too far to the side it is left out completely and reported
        let own = CaseOpts { board: "own".into(), own_x: 100.0, own_y: 70.0, own_d: 4.0, ..c0.clone() };
        assert_eq!(holes(&o(own.clone()), "bottom").len(), 4);
        let far = o(CaseOpts { dx: 30.0, ..own });
        assert!(holes(&far, "bottom").is_empty() && case_missing(&far).board);
        // fan: guard rings or one opening, four screw holes, in the lid and in every wall
        for on in ["lid", "back", "left", "right", "front"] {
            let f = |fan: f64, grill: bool| o(CaseOpts { fan, fan_on: on.into(), grill, ..c0.clone() });
            let plate = if on == "lid" { "caseLid" } else { on };
            let base = if on == "lid" { 4 } else { 0 };
            assert_eq!(holes(&f(60.0, false), plate).len(), base + 5, "{on}");
            let g = holes(&f(60.0, true), plate);
            assert!(g.len() > base + 8, "{on}");
            // no ring slot is wider than about 7.5 mm, and the slots don't touch each other
            for h in &g[base..g.len() - 4] {
                let c = mid(&g[g.len() - 4]);
                let c = [c[0] + 25.0, c[1] + 25.0];
                let r = h.iter().map(|q| (q.x - c[0]).hypot(q.y - c[1])).fold((f64::MAX, 0.0), |(a, b): (f64, f64), v| (a.min(v), b.max(v)));
                assert!(r.1 - r.0 < 7.6 && r.1 < 28.6, "{on}: {r:?}");
            }
            assert!(!case_missing(&f(60.0, true)).fan);
            let big = f(120.0, true);
            assert!(case_missing(&big).fan && holes(&big, plate).len() == base, "{on}");
        }
        // plug: seen from outside, "to the right" is mirrored on the back and the left wall
        for (on, dir) in [("front", 1.0), ("right", 1.0), ("back", -1.0), ("left", -1.0)] {
            let oo = o(CaseOpts { plug_on: on.into(), plug_w: 12.0, plug_h: 10.0, plug_x: 20.0, plug_z: 6.0, ..c0.clone() });
            let hs = holes(&oo, on);
            let w = if matches!(on, "left" | "right") { 120.0 } else { 160.0 };
            assert!(hs.len() == 1 && near(mid(&hs[0]), [w / 2.0 + dir * 20.0, 3.0 + 6.0 + 5.0]), "{on}");
        }
        assert!(case_missing(&o(CaseOpts { plug_on: "front".into(), plug_z: 80.0, ..c0.clone() })).plug);
        // cables: all in one row, none over another; too many are counted
        let cab = |n: f64, d: f64| o(CaseOpts { cables: n, cable_d: d, ..c0.clone() });
        assert_eq!(holes(&cab(5.0, 12.0), "back").len(), 5);
        let many = cab(12.0, 20.0);
        assert_eq!(holes(&many, "back").len() + case_missing(&many).cables, 12);
        assert!(case_missing(&many).cables > 0);
    }

    /// everything at once, also with feet, key holes, pattern and card holder: no opening touches another one or the
    /// finger joints, and holes for the board pushed out by the feet are reported
    #[test]
    fn case_with_everything_stays_clear() {
        let c = CaseOpts { fan: 40.0, fan_on: "left".into(), cables: 3.0, cable_d: 12.0, plug_on: "right".into(), ..Default::default() };
        let o = |base: &str, tool: f64, t: f64| BoxOptions { w: 170.0, d: 130.0, h: 80.0, t, finger: 9.0, tool: Some(tool), kind: Some("case".into()), base: Some(base.into()), baseh: Some(20.0), hang: Some(8.0), pattern: Some("circles".into()), pattern_on: Some("lid".into()), case: Some(c.clone()), ..Default::default() };
        for (t, tool) in [(3.0, 0.0), (6.0, 3.175)] {
            for base in ["none", "feet", "plinth"] {
                let oo = o(base, tool, t);
                let ps = raw_panels(&oo);
                let miss = case_missing(&oo);
                assert_eq!((miss.fan, miss.cables, miss.plug, miss.vents), (false, 0, false, false), "{t} {base}");
                for p in ps.iter().filter(|p| ["left", "right", "front", "back", "bottom", "caseLid"].contains(&p.name.as_str())) {
                    let hs = p.holes.clone().unwrap_or_default();
                    for (i, a) in hs.iter().enumerate() {
                        let tab = p.name == "bottom" && a.len() == 4;
                        assert!(tab || clear_inside(&p.pts, a, 1.4), "{t} {base} {}: hole {i} at the edge", p.name);
                        assert!(hs.iter().enumerate().all(|(j, b)| i == j || !b.iter().any(|q| inside(a, q.x, q.y))), "{t} {base} {}: hole {i} in another one", p.name);
                    }
                }
                let bottom = ps.iter().find(|p| p.name == "bottom").unwrap();
                let board = bottom.holes.iter().flatten().filter(|h| h.len() == 32).count();
                assert_eq!(miss.board, board < 4, "{t} {base}");
                // finished plates (dogbones, kerf) keep every hole
                let done = box_panels(&BoxOptions { kerf: 0.15, ..oo.clone() });
                let n = |v: &[Panel], n: &str| v.iter().find(|p| p.name == n).unwrap().holes.as_ref().map_or(0, Vec::len);
                for name in ["left", "right", "back", "bottom"] {
                    assert_eq!(n(&done, name), n(&ps, name), "{t} {base} {name}");
                }
                assert!(n(&done, "caseLid") > n(&ps, "caseLid"), "pattern in the lid");
            }
        }
    }

    #[test]
    fn no_corner_hangs_on_a_point() {
        let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 120, "d": 80, "h": 60, "inner": false, "t": 3, "finger": 10, "lid": true, "kerf": 0,
            "nx": 2, "ny": 1, "overhang": 5, "shelves": 2, "radius": 15, "sides": 6, "tool": 0 })).unwrap();
        let mut bad = vec![];
        for ty in BOX_TYPES {
            for (t, f, w, d, h) in [(3.0, 10.0, 120.0, 80.0, 60.0), (6.0, 15.0, 132.0, 132.0, 192.0), (4.0, 12.0, 300.0, 200.0, 150.0), (3.0, 30.0, 50.0, 40.0, 30.0)] {
                let o = BoxOptions { kind: Some(ty.into()), t, finger: f, w, d, h, ..base.clone() };
                for pn in raw_panels(&o) {
                    if let Some(q) = pinched(&pn.pts) {
                        bad.push(format!("{ty} t={t} f={f}: {} at ({:.2}, {:.2})", pn.name, q.x, q.y));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// Wie viele Platten liegen im Punkt q (Umriss ohne Löcher; Platten liegen achsenparallel)
    pub(crate) fn occupied(panels: &[(Vec<Pt2>, Place)], t: f64, q: [f64; 3]) -> usize {
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        panels
            .iter()
            .filter(|(pts, at)| {
                let r = [q[0] - at.o[0], q[1] - at.o[1], q[2] - at.o[2]];
                let (x, y, s) = (dot(r, at.u), dot(r, at.v), dot(r, at.n));
                if !(0.0..t).contains(&s) {
                    return false;
                }
                let mut inside = false;
                let n = pts.len();
                for i in 0..n {
                    let (a, b) = (pts[i], pts[(i + 1) % n]);
                    if (a.y > y) != (b.y > y) && x < a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x) {
                        inside = !inside;
                    }
                }
                inside
            })
            .count()
    }
    /// Wand-Schale eines Quaders [0,w]×[0,d]×[0,h] mit Dicke t abtasten: (doppelt belegt, leer)
    pub(crate) fn shell_check(panels: &[(Vec<Pt2>, Place)], t: f64, w: f64, d: f64, h: f64, with_top: bool, step: f64) -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
        let (mut twice, mut empty) = (vec![], vec![]);
        let mut x = 0.113;
        while x < w {
            let mut y = 0.071;
            while y < d {
                let mut z = 0.049;
                while z < h {
                    let wall = x < t || x > w - t || y < t || y > d - t || z < t || (with_top && z > h - t);
                    if wall {
                        match occupied(panels, t, [x, y, z]) {
                            0 => empty.push([x, y, z]),
                            1 => {}
                            _ => twice.push([x, y, z]),
                        }
                    }
                    z += step;
                }
                y += step;
            }
            x += step;
        }
        (twice, empty)
    }

    /// the kit: 2 × 3 grid, two open cells; drawers sit inside their cells and never inside a shelf, wall or other drawer
    #[test]
    fn kit_drawers_sit_in_their_cells() {
        let o: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 150, "d": 100, "h": 90, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0,
            "type": "kit", "rows": 2, "cols": 3, "cells": "dodd" })).unwrap();
        let ps = raw_panels(&o);
        let n = |k: &str| ps.iter().filter(|p| p.name == k).count();
        // top row: drawer, open, drawer; bottom row: drawer, (missing = drawer), drawer -> 5 drawers
        assert_eq!(n("drPlate"), 5);
        assert_eq!((n("shelf"), n("wall")), (1, 2));
        let fixed: Vec<_> = ps.iter().filter(|p| !p.name.starts_with("dr")).map(|p| (p.pts.clone(), p.at.clone().unwrap())).collect();
        let moving: Vec<_> = ps.iter().filter(|p| p.name.starts_with("dr")).map(|p| (p.pts.clone(), p.at.clone().unwrap())).collect();
        let mut clash = vec![];
        let mut x = 0.25;
        while x < 150.0 {
            let mut y = 0.25;
            while y < 100.0 {
                let mut z = 0.25;
                while z < 90.0 {
                    let (a, b) = (occupied(&fixed, 3.0, [x, y, z]), occupied(&moving, 3.0, [x, y, z]));
                    if b > 1 || (a > 0 && b > 0) {
                        clash.push([x, y, z]);
                    }
                    z += 2.0;
                }
                y += 2.0;
            }
            x += 2.0;
        }
        assert!(clash.is_empty(), "{} clashes, e.g. {:?}", clash.len(), clash.first());
        // the open cell (top middle) is empty in front
        assert_eq!(occupied(&moving, 3.0, [75.0, 20.0, 70.0]), 0);
        assert!(occupied(&moving, 3.0, [25.0, 20.0, 70.0]) > 0 || occupied(&moving, 3.0, [25.0, 1.5, 70.0]) > 0);
    }

    /// rows and columns of their own size: shelf and wall sit where the shares say, a drawer fills its tall cell
    #[test]
    fn kit_rows_and_columns_follow_their_shares() {
        let o: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 106, "d": 80, "h": 106, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0,
            "type": "kit", "rows": 2, "cols": 2, "cells": "dddd", "rowsz": [1, 3], "colsz": [3, 1] })).unwrap();
        let ps = raw_panels(&o);
        // inner 100 × 100: the shelf lies 3/4 up from the bottom, the wall 3/4 to the right
        let shelf = ps.iter().find(|p| p.name == "shelf").unwrap().at.clone().unwrap();
        assert!((shelf.o[2] + 1.5 - (3.0 + 75.0)).abs() < 1e-9 || (shelf.o[2] - 1.5 - (3.0 + 75.0)).abs() < 1e-9, "{:?}", shelf.o);
        let wall = ps.iter().find(|p| p.name == "wall").unwrap().at.clone().unwrap();
        assert!((wall.o[0] - (3.0 + 75.0 - 1.5)).abs() < 1e-9, "{:?}", wall.o);
        // drawer heights: bottom row 75 - 1.5 - 1 = 72.5, top row 25 - 1.5 - 1 = 22.5
        let mut hs: Vec<f64> = ps.iter().filter(|p| p.name == "drPlate").map(|p| p.h).collect();
        hs.sort_by(f64::total_cmp);
        hs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        assert_eq!(hs, vec![22.5, 72.5]);
        // equal sizes give exactly the plain grid
        let plain: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 106, "d": 80, "h": 106, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0, "type": "kit", "rows": 2, "cols": 2 })).unwrap();
        let same = BoxOptions { rowsz: Some(vec![2.0, 2.0]), colsz: Some(vec![5.0, 5.0]), ..plain.clone() };
        let pts = |o: &BoxOptions| serde_json::to_value(raw_panels(o)).unwrap();
        assert_eq!(pts(&plain), pts(&same));
    }

    /// the top box stands on the cabinet with the cabinet's footprint; too low for its lid: none
    #[test]
    fn kit_top_box_sits_on_the_cabinet() {
        let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 120, "d": 80, "h": 100, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0,
            "type": "kit", "rows": 2, "cols": 2, "top": "hinge", "toph": 40 })).unwrap();
        let ps = raw_panels(&base);
        let lid = ps.iter().find(|p| p.name == "hingeLid").expect("hinged lid");
        assert!(lid.at.as_ref().unwrap().o[2] > 100.0);
        let lift = raw_panels(&BoxOptions { top: Some("lift".into()), ..base.clone() });
        assert!(lift.iter().any(|p| p.name == "lidOuter") && lift.iter().any(|p| p.name == "lidInner"));
        let low = raw_panels(&BoxOptions { toph: Some(10.0), ..base.clone() });
        assert!(!low.iter().any(|p| p.name == "hingeLid"));
        assert_eq!(low.len(), raw_panels(&BoxOptions { top: None, ..base.clone() }).len());
    }

    /// plates whose material is at the world point q (holes left out)
    pub(crate) fn owners_at(ps: &[Panel], q: V3, t: f64) -> Vec<usize> {
        (0..ps.len())
            .filter(|&i| {
                let pn = &ps[i];
                let Some(at) = &pn.at else { return false };
                let (x, y, s) = local(at, q);
                s > 0.0 && s < t && inside(&pn.pts, x, y) && !pn.holes.iter().flatten().any(|hl| inside(hl, x, y))
            })
            .collect()
    }

    /// feet or a plinth stand under the cabinet; their tabs go up into holes of the cabinet bottom and nothing overlaps there
    #[test]
    fn kit_stands_on_feet_or_a_plinth() {
        let (w, d, t) = (160.0, 120.0, 3.0);
        let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": w, "d": d, "h": 100, "inner": false, "t": t, "finger": 9, "lid": false,
            "kerf": 0, "type": "kit", "rows": 2, "cols": 2, "cells": "dddd" })).unwrap();
        let plain = raw_panels(&base);
        assert_eq!(raw_panels(&BoxOptions { base: Some("none".into()), ..base.clone() }), plain);
        // too low for its tabs: nothing
        assert_eq!(raw_panels(&BoxOptions { base: Some("feet".into()), baseh: Some(4.0), ..base.clone() }), plain);
        for (kind, name, n) in [("feet", "kitFoot", 2), ("plinth", "kitPlinth", 4)] {
            let ps = raw_panels(&BoxOptions { base: Some(kind.into()), baseh: Some(20.0), ..base.clone() });
            let feet: Vec<usize> = (0..ps.len()).filter(|&i| ps[i].name == name).collect();
            assert_eq!(feet.len(), n, "{kind}");
            let world = |at: &Place, q: &Pt2| [0, 1, 2].map(|k| at.o[k] + at.u[k] * q.x + at.v[k] * q.y + at.n[k] * t / 2.0);
            let zs: Vec<f64> = feet.iter().flat_map(|&i| ps[i].pts.iter().map(|q| world(ps[i].at.as_ref().unwrap(), q)[2]).collect::<Vec<_>>()).collect();
            assert!((zs.iter().cloned().fold(f64::INFINITY, f64::min) + 20.0).abs() < 1e-9, "{kind}: stands 20 mm low");
            assert!((zs.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - t).abs() < 1e-9, "{kind}: tabs reach through the bottom");
            // in the bottom layer every point belongs to at most one plate, and the tabs fill their holes
            let (mut y, mut tabs) = (0.37, 0);
            while y < d {
                let mut x = 0.29;
                while x < w {
                    let own = owners_at(&ps, [x, y, 0.43 * t], t);
                    assert!(own.len() <= 1, "{kind}: [{x}, {y}] belongs to {own:?}");
                    tabs += own.iter().filter(|i| feet.contains(i)).count();
                    x += 0.83;
                }
                y += 0.79;
            }
            assert!(tabs > 0, "{kind}: no tab in the bottom");
            // without the base the same points belong to the bottom plate
            let mut x = 0.29;
            let mut filled = 0;
            while x < w {
                filled += usize::from(owners_at(&ps, [x, 4.0 * t + t / 2.0, 0.43 * t], t).len() == 1);
                x += 0.83;
            }
            assert!(filled > 0);
        }
    }

    /// drawer grips: a notch or a knob hole goes through the front plate and the front wall at the same spot and keeps clear
    /// of divider slots; "none" leaves the front plain
    #[test]
    fn narrow_tall_drawers_keep_their_grip_hole() {
        // breit genug: wie immer
        assert_eq!(grip_hole(100.0, 50.0), Some((35.0, 12.5)));
        // 90 × 160: 25 hoch wäre fast so hoch wie breit – flacher statt weg
        let (l, h) = grip_hole(90.0, 160.0).unwrap();
        assert!((l - 31.5).abs() < 1e-9 && (h - 21.0).abs() < 1e-9, "{l} {h}");
        // zu schmal für einen Finger
        assert_eq!(grip_hole(50.0, 160.0), None);
        // drei Fächer übereinander zu einem hohen zusammengelegt: die Schublade hat ihr Loch noch
        let o: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 200, "d": 120, "h": 260, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0, "type": "kit", "rows": 3, "cols": 2, "cells": "dddddd", "merge": "h1.1 h2.1" })).unwrap();
        let fronts: Vec<Panel> = box_panels(&o).into_iter().filter(|p| p.name == "drPlate").collect();
        assert!(fronts.iter().any(|p| p.h > 200.0), "{:?}", fronts.iter().map(|p| p.h).collect::<Vec<_>>());
        assert!(fronts.iter().all(|p| p.holes.as_ref().is_some_and(|h| h.len() == 1)));
    }

    #[test]
    fn drawer_grips_go_through_front_and_wall() {
        let world = |pn: &Panel, x: f64, y: f64| { let a = pn.at.unwrap(); [0, 1, 2].map(|k| a.o[k] + a.u[k] * x + a.v[k] * y) };
        for (kind, extra) in [("drawer", serde_json::json!({})), ("drawer", serde_json::json!({ "drx": 2, "nx": 0, "ny": 1 })), ("kit", serde_json::json!({ "rows": 1, "cols": 1, "cells": "d", "drx": 2 }))] {
            let mut j = serde_json::json!({ "w": 120, "d": 100, "h": 60, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0, "type": kind });
            for (k, v) in extra.as_object().unwrap() {
                j[k] = v.clone();
            }
            let base: BoxOptions = serde_json::from_value(j).unwrap();
            let plain = raw_panels(&base);
            assert_eq!(raw_panels(&BoxOptions { grip: Some("slot".into()), ..base.clone() }), plain, "{kind}: slot is the default");
            let names = |n: &str| if kind == "kit" { if n == "front" { "drEnd" } else { "drPlate" } } else if n == "front" { "front" } else { "blende" };
            let get = |ps: &[Panel], n: &str| -> Panel {
                // the drawer's front wall is the one nearer to the front (smaller y)
                ps.iter().filter(|p| p.name == names(n)).min_by(|a, b| a.at.unwrap().o[1].total_cmp(&b.at.unwrap().o[1])).unwrap().clone()
            };
            let slots_top = |fr: &Panel| fr.holes.iter().flatten().filter(|h| h.len() == 4).flat_map(|h| h.iter().map(|q| q.y)).fold(f64::NEG_INFINITY, f64::max);
            // notch: both outlines get the same dip, below the top, above any divider slot
            let ps = raw_panels(&BoxOptions { grip: Some("notch".into()), ..base.clone() });
            let (fr, bl) = (get(&ps, "front"), get(&ps, "blende"));
            // lowest outline point in the middle of the top edge
            let dip = |pn: &Panel| pn.pts.iter().filter(|q| (q.x - pn.w / 2.0).abs() < 1.0 && q.y > pn.h / 2.0).map(|q| world(pn, q.x, q.y)[2]).fold(f64::MAX, f64::min);
            let (zf, zb) = (dip(&fr), dip(&bl));
            assert!(zf < 60.0 - 4.0 && (zf - zb).abs() < 1e-6, "{kind}: {zf} {zb}");
            assert!(zf > slots_top(&fr) + 1.0, "{kind}: notch {zf} reaches a slot {}", slots_top(&fr));
            assert!(bl.holes.as_ref().is_none_or(|h| h.is_empty()));
            // knob: one round hole in each, at the same place in the world
            let ps = raw_panels(&BoxOptions { grip: Some("knob".into()), knob: Some(5.0), ..base.clone() });
            let (fr, bl) = (get(&ps, "front"), get(&ps, "blende"));
            let round = |pn: &Panel| -> Vec<[f64; 3]> { pn.holes.iter().flatten().filter(|h| h.len() == 24).map(|h| { let (x, y) = (h.iter().map(|q| q.x).sum::<f64>() / 24.0, h.iter().map(|q| q.y).sum::<f64>() / 24.0); world(pn, x, y) }).collect() };
            let (rf, rb) = (round(&fr), round(&bl));
            assert_eq!((rf.len(), rb.len()), (1, 1), "{kind}");
            assert!((rf[0][0] - rb[0][0]).abs() < 1e-6 && (rf[0][2] - rb[0][2]).abs() < 1e-6, "{kind}: {rf:?} {rb:?}");
            assert!(rf[0][2] - 2.5 > slots_top(&fr) + 1.0 || slots_top(&fr) == f64::NEG_INFINITY || (rf[0][0] - world(&fr, fr.w / 2.0, 0.0)[0]).abs() > 3.0, "{kind}: knob hits a slot");
            // none: a plain front
            let ps = raw_panels(&BoxOptions { grip: Some("none".into()), ..base.clone() });
            assert!(get(&ps, "blende").holes.as_ref().is_none_or(|h| h.is_empty()));
        }
    }

    /// lips: one low plate at the front of every open cell, standing on the shelf below with two tabs in new slots
    /// the fit test: three corners, each pair meshes like the box walls (tabs of one fill the gaps of the other),
    /// and each pair is grown by its own kerf
    #[test]
    fn fit_test_pairs_mesh_and_take_their_own_kerf() {
        assert_eq!(fit_kerfs(0.15), [0.1, 0.15, 0.2]);
        assert_eq!(fit_kerfs(0.0), [0.0, 0.05, 0.1]);
        let (t, f) = (3.0, 10.0);
        let ps = fit_test_panels(t, f, &[0.0, 0.0, 0.0], 0.0);
        assert_eq!(ps.len(), 6);
        let l = 3.0 * f + 2.0 * t;
        // along the joint edge (y = 0 of both): where A reaches the edge, B is set back by t, and the other way round
        let reach = |pn: &Panel, x: f64| pn.pts.iter().zip(pn.pts.iter().cycle().skip(1)).any(|(a, b)| a.y.abs() < 1e-9 && b.y.abs() < 1e-9 && a.x.min(b.x) < x && a.x.max(b.x) > x);
        for k in 0..30 {
            let x = (k as f64 + 0.37) * l / 30.0;
            assert_ne!(reach(&ps[0], x), reach(&ps[1], x), "x = {x}");
        }
        // kerf: the second pair is 0.2 mm wider when cut with a 0.2 kerf
        let grown = fit_test_panels(t, f, &[0.0, 0.2, 0.0], 0.0);
        let width = |pn: &Panel| pn.pts.iter().map(|q| q.x).fold(f64::MIN, f64::max) - pn.pts.iter().map(|q| q.x).fold(f64::MAX, f64::min);
        assert!((width(&grown[2]) - width(&ps[2]) - 0.2).abs() < 0.01);
        assert!((width(&grown[0]) - width(&ps[0])).abs() < 1e-9);
    }

    /// open boxes stack: two flat frames under the bottom fit into the opening of the box below with 0.5 mm air; an
    /// insert stays below them
    #[test]
    fn open_boxes_stack_on_a_rim() {
        let t = 3.0;
        let o = |kind: &str| BoxOptions { w: 200.0, d: 120.0, h: 80.0, t, finger: 10.0, kind: Some(kind.into()), lid: false, stack: Some(true), ..Default::default() };
        for kind in ["open", "handle"] {
            let ps = raw_panels(&o(kind));
            let rims: Vec<&Panel> = ps.iter().filter(|p| p.name == "stackRim").collect();
            assert_eq!(rims.len(), 2, "{kind}");
            let mut zs: Vec<f64> = rims.iter().map(|p| p.at.unwrap().o[2]).collect();
            zs.sort_by(f64::total_cmp);
            assert_eq!(zs, vec![-2.0 * t, -t]);
            for r in &rims {
                let a = r.at.unwrap();
                // inside the walls of the box below, 0.5 mm air on each side
                assert!((a.o[0] - (t + 0.5)).abs() < 1e-9 && (a.o[0] + r.w - (200.0 - t - 0.5)).abs() < 1e-9);
                assert!((a.o[1] - (t + 0.5)).abs() < 1e-9 && (a.o[1] + r.h - (120.0 - t - 0.5)).abs() < 1e-9);
                assert_eq!(r.holes.as_ref().unwrap().len(), 1);
            }
            // the rest of the box does not change
            let plain = raw_panels(&BoxOptions { stack: None, ..o(kind) });
            assert_eq!(plain[..], ps[..plain.len()]);
        }
        // not with feet, not on a box with a lid
        assert!(!raw_panels(&BoxOptions { base: Some("feet".into()), ..o("open") }).iter().any(|p| p.name == "stackRim"));
        assert!(!raw_panels(&BoxOptions { lid: true, ..o("closed") }).iter().any(|p| p.name == "stackRim"));
        // an insert keeps out of the rim of the box above: 2 t + 0.5 lower
        let ins = |stack: bool| {
            let ps = raw_panels(&BoxOptions { stack: Some(stack), ins_cols: Some(3.0), ..o("open") });
            ps.iter().find(|p| p.name == "insX").unwrap().h
        };
        assert!((ins(false) - ins(true) - (2.0 * t + 0.5)).abs() < 1e-9);
    }

    /// ordinary boxes hang on two keyholes high up in the back wall; an insert gets shorter at the back for the heads
    #[test]
    fn ordinary_boxes_hang_on_keyholes() {
        let t = 3.0;
        let o = |kind: &str, hang: f64| BoxOptions { w: 200.0, d: 120.0, h: 80.0, t, finger: 10.0, kind: Some(kind.into()), lid: kind == "closed", hang: Some(hang), ..Default::default() };
        for kind in BASE_KINDS {
            let plain = raw_panels(&o(kind, 0.0));
            let ps = raw_panels(&o(kind, 8.0));
            let back = |v: &[Panel]| v.iter().find(|p| p.name == "back").unwrap().clone();
            let (b0, b1) = (back(&plain), back(&ps));
            let new: Vec<&Vec<Pt2>> = b1.holes.iter().flatten().filter(|h| !b0.holes.iter().flatten().any(|o| o == *h)).collect();
            assert_eq!(new.len(), 2, "{kind}");
            for h in &new {
                // inside the plate, above the middle, below the top edge with its fingers
                assert!(h.iter().all(|q| q.x > 2.0 * t && q.x < b1.w - 2.0 * t && q.y > b1.h / 2.0 && q.y < b1.h - t - 3.0), "{kind}");
            }
            // only the back changes (and the second plate in front of it in the box with the sliding lid)
            for (a, b) in plain.iter().zip(&ps) {
                if a.name != "back" && a.name != "linerBack" {
                    assert_eq!(a, b, "{kind}: {}", a.name);
                }
            }
        }
        // the insert leaves 6 mm for the screw heads at the back
        let ins = |hang: f64| {
            let ps = raw_panels(&BoxOptions { ins_cols: Some(3.0), ins_rows: Some(2.0), ..o("open", hang) });
            ps.iter().filter(|p| p.name == "insY").map(|p| p.w).fold(0.0, f64::max)
        };
        assert!((ins(0.0) - ins(8.0) - 6.0).abs() < 1e-9);
        // too low: no keyholes
        let low = raw_panels(&BoxOptions { h: 20.0, ..o("open", 8.0) });
        assert!(low.iter().find(|p| p.name == "back").unwrap().holes.is_none());
    }

    /// card holder: spacer and frame stand outside the chosen wall, centred, below its top edge, and the pattern
    /// leaves that wall alone
    #[test]
    fn card_holder_sits_outside_the_wall() {
        let o = |kind: &str, on: &str| BoxOptions { w: 200.0, d: 120.0, h: 80.0, t: 3.0, finger: 10.0, kind: Some(kind.into()), lid: kind == "closed", card_on: Some(on.into()), pattern: Some("love".into()), pattern_on: Some("all".into()), ..Default::default() };
        for kind in BASE_KINDS {
            for on in ["front", "back"] {
                let ps = box_panels(&o(kind, on));
                let get = |n: &str| ps.iter().find(|p| p.name == n).unwrap_or_else(|| panic!("{kind}/{on}: no {n}"));
                let (wall, sp, fr) = (get(on), get("cardSpacer"), get("cardFrame"));
                let (wa, sa, fa) = (wall.at.unwrap(), sp.at.unwrap(), fr.at.unwrap());
                let t = 3.0;
                if on == "front" {
                    assert!((sa.o[1] - (wa.o[1] - t)).abs() < 1e-9 && (fa.o[1] - (wa.o[1] - 2.0 * t)).abs() < 1e-9, "{kind}");
                } else {
                    assert!((sa.o[1] - (wa.o[1] + t)).abs() < 1e-9 && (fa.o[1] - (wa.o[1] + 2.0 * t)).abs() < 1e-9, "{kind}");
                }
                // centred and below the top edge
                let mid = sa.o[0] + sp.w / 2.0;
                assert!((mid - (wa.o[0] + wall.w / 2.0)).abs() < 0.5, "{kind}/{on}: not centred");
                assert!(sa.o[2] + sp.h <= wa.o[2] + wall.h - 2.0 * t, "{kind}/{on}: above the edge");
                assert!(sa.o[2] >= wa.o[2], "{kind}/{on}: below the wall");
                assert_eq!(fr.holes.as_ref().map_or(0, Vec::len), 1);
                // no pattern holes in the wall behind it
                let plain = box_panels(&BoxOptions { card_on: None, pattern: None, ..o(kind, on) });
                let n = |v: &[Panel]| v.iter().find(|p| p.name == on).unwrap().holes.as_ref().map_or(0, Vec::len);
                assert_eq!(n(&ps), n(&plain), "{kind}/{on}: pattern in the covered wall");
            }
        }
        // too low a box, or another type: nothing
        assert!(!raw_panels(&BoxOptions { h: 25.0, ..o("open", "front") }).iter().any(|p| p.name == "cardFrame"));
        assert!(!raw_panels(&o("drawer", "front")).iter().any(|p| p.name == "cardFrame"));
    }

    /// lid grip: a finger hole through both lid plates, or a bar whose tabs sit in two slots of the outer lid plate
    #[test]
    fn lift_off_lids_get_a_grip() {
        let o = |kind: &str, grip: &str| BoxOptions { w: 180.0, d: 120.0, h: 70.0, t: 3.0, finger: 10.0, kind: Some(kind.into()), lid_grip: Some(grip.into()), ..Default::default() };
        for kind in ["lidbox", "traylid", "pulltop", "flex"] {
            let plain = raw_panels(&o(kind, "none"));
            let holes = |v: &[Panel], n: &str| v.iter().find(|p| p.name == n).unwrap().holes.as_ref().map_or(0, Vec::len);
            let hole = raw_panels(&o(kind, "hole"));
            assert_eq!(holes(&hole, "lidOuter"), holes(&plain, "lidOuter") + 1, "{kind}");
            assert_eq!(holes(&hole, "lidInner"), holes(&plain, "lidInner") + 1, "{kind}");
            let bar = raw_panels(&o(kind, "bar"));
            assert_eq!(holes(&bar, "lidOuter"), holes(&plain, "lidOuter") + 2, "{kind}");
            let lid = bar.iter().find(|p| p.name == "lidOuter").unwrap();
            let hd = bar.iter().find(|p| p.name == "lidHandle").unwrap_or_else(|| panic!("{kind}: no handle"));
            let (la, ha) = (lid.at.unwrap(), hd.at.unwrap());
            // standing on the lid, tabs exactly through it, centred, inside its outline
            assert_eq!(ha.o[2], la.o[2]);
            assert!((ha.o[0] - la.o[0] + hd.w / 2.0 - lid.w / 2.0).abs() < 1e-9);
            let tabs: Vec<f64> = hd.pts.iter().filter(|q| q.y.abs() < 1e-9).map(|q| q.x).collect();
            for sl in &lid.holes.as_ref().unwrap()[lid.holes.as_ref().unwrap().len() - 2..] {
                let (a, b) = sl.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.x), b.max(q.x)));
                let (a, b) = (a - (ha.o[0] - la.o[0]), b - (ha.o[0] - la.o[0]));
                assert!(tabs.iter().any(|x| (x - a).abs() < 1e-9) && tabs.iter().any(|x| (x - b).abs() < 1e-9), "{kind}: slot and tab differ");
            }
        }
        // other boxes: nothing
        assert!(!raw_panels(&o("closed", "bar")).iter().any(|p| p.name == "lidHandle"));
    }

    /// feet and plinth also under ordinary boxes: they sit under the bottom with their tabs in it, and the drain
    /// holes of a planter give way to the tab holes
    #[test]
    fn ordinary_boxes_get_feet_or_a_plinth() {
        let o = |kind: &str, base: &str| BoxOptions { w: 200.0, d: 120.0, h: 80.0, t: 3.0, finger: 10.0, kind: Some(kind.into()), lid: kind == "closed", base: Some(base.into()), baseh: Some(20.0), ..Default::default() };
        for kind in BASE_KINDS {
            let plain = raw_panels(&o(kind, "none"));
            for (base, name, n) in [("feet", "kitFoot", 2), ("plinth", "kitPlinth", 4)] {
                let ps = raw_panels(&o(kind, base));
                let parts: Vec<&Panel> = ps.iter().filter(|p| p.name == name).collect();
                assert_eq!(parts.len(), n, "{kind}/{base}");
                assert!(parts.iter().all(|p| p.at.unwrap().o[2] < 0.0), "{kind}/{base}: below the box");
                let holes = |v: &[Panel]| v.iter().find(|p| p.name == "bottom").unwrap().holes.as_ref().map_or(0, Vec::len);
                assert!(holes(&ps) + if kind == "planter" { 8 } else { 0 } > holes(&plain), "{kind}/{base}: no tab holes");
                // no two holes in the bottom come closer than a board thickness
                let bot = ps.iter().find(|p| p.name == "bottom").unwrap();
                let bb = |h: &Vec<Pt2>| h.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
                let hs: Vec<[f64; 4]> = bot.holes.iter().flatten().map(bb).collect();
                for i in 0..hs.len() {
                    for j in i + 1..hs.len() {
                        let (a, b) = (hs[i], hs[j]);
                        let g = 3.0 - 1e-6;
                        assert!(!(a[0] < b[2] + g && b[0] < a[2] + g && a[1] < b[3] + g && b[1] < a[3] + g), "{kind}/{base}: holes closer than a board thickness");
                    }
                }
            }
        }
        // other types get nothing
        assert!(!raw_panels(&o("drawer", "feet")).iter().any(|p| p.name == "kitFoot"));
    }

    /// the loose insert: pieces cross at half height, the slots line up, everything stays inside the box with
    /// clearance and below the lid; one direction only gets two end rails; boxes with a hinged lid get none
    #[test]
    fn insert_pieces_cross_and_fit_inside() {
        let o = |kind: &str, cols: f64, rows: f64| BoxOptions { w: 200.0, d: 120.0, h: 80.0, t: 3.0, finger: 10.0, kind: Some(kind.into()), lid: kind == "closed", ins_cols: Some(cols), ins_rows: Some(rows), ..Default::default() };
        let count = |ps: &[Panel], n: &str| ps.iter().filter(|p| p.name == n).count();
        let ps = raw_panels(&o("closed", 4.0, 3.0));
        assert_eq!((count(&ps, "insY"), count(&ps, "insX")), (3, 2));
        let room = insert_room("closed", 80.0, 3.0).unwrap();
        for pn in ps.iter().filter(|p| p.name.starts_with("ins")) {
            let a = pn.at.unwrap();
            // inside the walls with 0.5 mm air, standing on the bottom, below the lid
            let (x0, y0) = (a.o[0], a.o[1]);
            let (x1, y1) = (x0 + a.u[0] * pn.w + a.n[0] * 3.0, y0 + a.u[1] * pn.w + a.n[1] * 3.0);
            assert!(x0 >= 3.5 - 1e-9 && y0 >= 3.5 - 1e-9 && x1 <= 196.5 + 1e-9 && y1 <= 116.5 + 1e-9, "{} {x0} {y0} {x1} {y1}", pn.name);
            assert_eq!(a.o[2], 3.0);
            assert!(pn.h <= room - 0.5 + 1e-9);
            // slots reach exactly half the height
            let ys: Vec<f64> = pn.pts.iter().map(|q| q.y).filter(|y| *y > 1e-9 && *y < pn.h - 1e-9).collect();
            assert!(!ys.is_empty() && ys.iter().all(|y| (y - pn.h / 2.0).abs() < 1e-9), "{}", pn.name);
        }
        // every crossing: the slot of the long piece sits where the cross piece stands (and the other way round)
        let long = ps.iter().find(|p| p.name == "insX").unwrap();
        for cross in ps.iter().filter(|p| p.name == "insY") {
            let x = cross.at.unwrap().o[0] - long.at.unwrap().o[0];
            assert!(long.pts.iter().any(|q| (q.x - x).abs() < 1e-9 && (q.y - long.h / 2.0).abs() < 1e-9), "no slot at {x}");
        }
        // one direction only: two rails hold the dividers
        let one = raw_panels(&o("open", 3.0, 1.0));
        assert_eq!((count(&one, "insY"), count(&one, "insX")), (2, 2));
        // no insert asked, or a box type without room for one
        assert_eq!(count(&raw_panels(&o("closed", 1.0, 1.0)), "insX"), 0);
        assert_eq!(count(&raw_panels(&o("jewel", 3.0, 3.0)), "insX"), 0);
        assert_eq!(count(&raw_panels(&o("tray", 3.0, 3.0)), "insX"), 0);
        // a hinged lid swings into the box at the back: the insert stays that much lower
        let hinged = raw_panels(&o("hingetop", 3.0, 3.0));
        let hroom = insert_room("hingetop", 80.0, 3.0).unwrap();
        assert!(hroom < 80.0 - 9.0 - hinge_axis(3.0).0 + 1e-9);
        assert!(count(&hinged, "insX") == 2 && hinged.iter().filter(|p| p.name.starts_with("ins")).all(|p| p.h <= hroom - 0.5 + 1e-9));
        // own height is kept, too high is cut back
        let low = raw_panels(&BoxOptions { ins_h: Some(30.0), ..o("closed", 2.0, 2.0) });
        assert!(low.iter().filter(|p| p.name.starts_with("ins")).all(|p| (p.h - 30.0).abs() < 1e-9));
        let high = raw_panels(&BoxOptions { ins_h: Some(500.0), ..o("closed", 2.0, 2.0) });
        assert!(high.iter().filter(|p| p.name.starts_with("ins")).all(|p| (p.h - (room - 0.5)).abs() < 1e-9));
    }

    /// the kit drawers: the air around them can be set, and a single front drops the plate in front (the drawer
    /// box then starts at the front edge and is one board deeper)
    #[test]
    fn kit_drawer_gap_and_single_front() {
        let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 160, "d": 120, "h": 100, "inner": false, "t": 3, "finger": 9, "lid": false,
            "kerf": 0, "type": "kit", "rows": 2, "cols": 2, "cells": "dddd" })).unwrap();
        let plain = raw_panels(&base);
        // 1 mm is what it always was
        assert_eq!(raw_panels(&BoxOptions { dr_gap: Some(1.0), dr_front: Some("double".into()), ..base.clone() }), plain);
        let bottoms = |ps: &[Panel]| ps.iter().filter(|p| p.name == "drBottom").map(|p| (p.w, p.h, p.at.unwrap().o)).collect::<Vec<_>>();
        let wide = raw_panels(&BoxOptions { dr_gap: Some(2.5), ..base.clone() });
        for ((w0, d0, o0), (w1, d1, o1)) in bottoms(&plain).into_iter().zip(bottoms(&wide)) {
            assert!((w0 - w1 - 3.0).abs() < 1e-9 && (d0 - d1 - 1.5).abs() < 1e-9, "{w0} {w1} {d0} {d1}");
            assert!((o1[0] - o0[0] - 1.5).abs() < 1e-9);
        }
        let one = raw_panels(&BoxOptions { dr_front: Some("single".into()), ..base.clone() });
        assert_eq!(one.iter().filter(|p| p.name == "drPlate").count(), 0);
        for ((_, d0, o0), (_, d1, o1)) in bottoms(&plain).into_iter().zip(bottoms(&one)) {
            assert!((d1 - d0 - 3.0).abs() < 1e-9 && (o0[1] - o1[1] - 3.0).abs() < 1e-9);
        }
        // the grip hole moves into the front wall, which now sits at the front edge
        let fronts: Vec<&Panel> = one.iter().filter(|p| p.name == "drEnd" && p.at.unwrap().o[1].abs() < 1e-9).collect();
        assert_eq!(fronts.len(), 4);
        assert!(fronts.iter().all(|p| p.holes.as_ref().is_some_and(|h| h.len() == 1)));
        // with dividers the visible front stays without slots: they only hold in the back wall
        let split = raw_panels(&BoxOptions { dr_front: Some("single".into()), drx: Some(3.0), ..base.clone() });
        let walls = |y0: bool| split.iter().filter(|p| p.name == "drEnd" && (p.at.unwrap().o[1].abs() < 1e-9) == y0).map(|p| p.holes.as_ref().map_or(0, Vec::len)).collect::<Vec<_>>();
        assert!(walls(true).iter().all(|&n| n == 1), "{:?}", walls(true));
        assert!(walls(false).iter().all(|&n| n == 2), "{:?}", walls(false));
        let divs: Vec<&Panel> = split.iter().filter(|p| p.name == "drDiv").collect();
        assert_eq!(divs.len(), 8);
        assert!(divs.iter().all(|p| p.pts.iter().all(|q| q.x >= 3.0 - 1e-9)));
        // the cabinet takes both settings too
        let cab = |extra: serde_json::Value| {
            let mut v = serde_json::json!({ "w": 160, "d": 120, "h": 200, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0, "type": "cabinet", "shelves": 2 });
            v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            raw_panels(&serde_json::from_value(v).unwrap())
        };
        assert_eq!(cab(serde_json::json!({ "drGap": 1.0 })), cab(serde_json::json!({})));
        let c1 = cab(serde_json::json!({ "drFront": "single", "drGap": 2.0 }));
        assert_eq!(c1.iter().filter(|p| p.name == "drPlate").count(), 0);
        assert!(c1.iter().filter(|p| p.name == "drBottom").all(|p| (p.w - (160.0 - 6.0 - 4.0)).abs() < 1e-9 && (p.h - (120.0 - 3.0 - 2.0)).abs() < 1e-9));
    }

    /// a divider that would stand behind the grip: the dividers get lower than the grip (notch and knob), so the grip
    /// keeps its full size; a grip hole only in the front plate moves the front tab below it instead
    #[test]
    fn kit_dividers_stay_under_the_grip() {
        let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 150, "d": 100, "h": 103, "inner": false, "t": 3, "finger": 9, "lid": false,
            "kerf": 0, "type": "kit", "rows": 3, "cols": 2, "cells": "dddddd", "grip": "notch", "dry": 2 })).unwrap();
        let low_y = |p: &Panel| p.pts.iter().filter(|q| q.x > 1e-6 && q.x < p.w - 1e-6 && q.y > 3.0 + 1e-6).map(|q| q.y).fold(f64::MAX, f64::min);
        let one = raw_panels(&base);
        let two = raw_panels(&BoxOptions { drx: Some(2.0), ..base.clone() });
        let plates = |ps: &[Panel]| ps.iter().filter(|p| p.name == "drPlate").map(low_y).collect::<Vec<_>>();
        // the notch is as deep with a divider behind it as without
        assert_eq!(plates(&one), plates(&two));
        let notch = plates(&two)[0];
        assert!(notch < 100.0);
        // every divider top stays at least 1 mm below the bottom of the notch of its drawer
        let world_top = |p: &Panel| p.at.unwrap().o[2] + p.h;
        let floors: Vec<f64> = two.iter().filter(|p| p.name == "drBottom").map(|p| p.at.unwrap().o[2]).collect();
        for d in two.iter().filter(|p| p.name == "drDiv") {
            let z0 = floors.iter().copied().filter(|z| *z <= d.at.unwrap().o[2]).fold(f64::MIN, f64::max);
            assert!(world_top(d) <= z0 + notch - 1.0 + 1e-6, "{} > {}", world_top(d), z0 + notch);
        }
        // grip hole in the front plate only: dividers keep their height, the front slots stay below the hole
        let slot = raw_panels(&BoxOptions { drx: Some(2.0), grip: None, ..base.clone() });
        let plate = slot.iter().find(|p| p.name == "drPlate").unwrap();
        let hole_lo = plate.holes.as_ref().unwrap()[0].iter().map(|q| q.y).fold(f64::MAX, f64::min);
        let front = slot.iter().find(|p| p.name == "drEnd").unwrap();
        let slots_hi = front.holes.iter().flatten().flat_map(|h| h.iter().map(|q| q.y)).fold(f64::MIN, f64::max);
        assert!(slots_hi < hole_lo, "{slots_hi} {hole_lo}");
        let full = slot.iter().filter(|p| p.name == "drDiv").map(|p| p.h).fold(f64::MIN, f64::max);
        let full_plain = raw_panels(&BoxOptions { drx: Some(2.0), grip: Some("none".into()), ..base.clone() }).iter().filter(|p| p.name == "drDiv").map(|p| p.h).fold(f64::MIN, f64::max);
        assert_eq!(full, full_plain);
    }

    /// the top box of the kit takes a loose insert; feet, keyholes and stacking belong to the cabinet only
    /// sliding lid: the second plates inside take room – the insert stands between them (0.5 mm air), and the plate at the
    /// back has an opening for the screw heads behind each keyhole
    #[test]
    fn sliding_lid_box_leaves_room_for_insert_and_screws() {
        let o = BoxOptions { w: 200.0, d: 120.0, h: 90.0, t: 3.0, finger: 10.0, kind: Some("slide".into()), ins_cols: Some(3.0), ins_rows: Some(2.0), hang: Some(8.0), ..Default::default() };
        for o in [BoxOptions { hang: None, ..o.clone() }, o] {
            let ps = raw_panels(&o);
            for z in (0..61).map(|i| 90.0 * (i as f64 + 0.37) / 61.0) {
                for y in (0..121).map(|i| 120.0 * (i as f64 + 0.37) / 121.0) {
                    for x in (0..161).map(|i| 200.0 * (i as f64 + 0.37) / 161.0) {
                        let own = owners_at(&ps, [x, y, z], 3.0);
                        assert!(own.len() <= 1, "{:?} share {x:.1} {y:.1} {z:.1}", own.iter().map(|&i| &ps[i].name).collect::<Vec<_>>());
                    }
                }
            }
            let long = ps.iter().find(|p| p.name == "insX").unwrap();
            assert!((long.at.unwrap().o[0] - 6.5).abs() < 1e-9 && (long.w - 187.0).abs() < 1e-9);
            let pl = cell_plan(&o).unwrap();
            assert!((pl.w - 188.0).abs() < 1e-9 && (pl.d - 111.0).abs() < 1e-9);
        }
        let ps = raw_panels(&BoxOptions { w: 200.0, d: 120.0, h: 90.0, t: 3.0, finger: 10.0, kind: Some("slide".into()), hang: Some(8.0), ..Default::default() });
        let back = ps.iter().find(|p| p.name == "back").unwrap().clone();
        let holes = back.holes.clone().unwrap();
        assert_eq!(holes.len(), 2);
        for h in holes {
            let (x, top) = (h.iter().map(|q| q.x).sum::<f64>() / h.len() as f64, h.iter().map(|q| q.y).fold(f64::MIN, f64::max));
            let low = h.iter().map(|q| q.y).fold(f64::MAX, f64::min);
            // the head (8 mm) moves from the round hole up to the end of the slot without touching anything 6 mm deep
            for k in 0..=20 {
                let z = low + 4.5 + (top - 2.0 - low - 4.5) * k as f64 / 20.0;
                for a in 0..24 {
                    let a = a as f64 * PI / 12.0;
                    for y in [113.9, 115.5, 116.9] {
                        let own = owners_at(&ps, [x + 4.0 * a.cos(), y, z + 4.0 * a.sin()], 3.0);
                        assert!(own.is_empty(), "screw head hits {}", ps[own[0]].name);
                    }
                }
            }
        }
    }

    /// the dispenser: no two parts in the same place, every tab in a slot, the opening as wide as set, every chamber free
    /// from the lid down to the tray and closed to its neighbour
    #[test]
    fn feeder_parts_fit_and_let_things_slide() {
        for (cols, tray, lip, gap, angle, lid, grip, t, inner) in [
            (1.0, 25.0, 15.0, 18.0, 30.0, true, "hole", 3.0, false),
            (3.0, 40.0, 25.0, 25.0, 40.0, false, "none", 3.0, false),
            (4.0, 30.0, 60.0, 12.0, 20.0, true, "bar", 4.0, true),
            (2.0, 35.0, 5.0, 30.0, 50.0, true, "none", 6.0, false),
        ] {
            let o = BoxOptions { w: 200.0, d: 130.0, h: 170.0, inner, t, finger: 10.0, kind: Some("feeder".into()), lid_grip: Some(grip.into()), hang: Some(8.0),
                feeder: Some(FeederOpts { cols, tray, lip, gap, angle, lid }), ..Default::default() };
            let tag = format!("{cols} {gap} {angle} {t}");
            let (w, d, h) = outer_size(&o);
            let pl = feeder_plan(&o);
            assert!(pl.ok && pl.ml > 0.0, "{tag}");
            let ps = raw_panels(&o);
            let count = |name: &str| ps.iter().filter(|p| p.name == name).count();
            assert_eq!((count("feedRamp"), count("feedFront"), count("feedDiv"), count("lidOuter"), count("lidInner")), (1, 1, cols as usize - 1, lid as usize, lid as usize), "{tag}");
            assert_eq!(ps.iter().find(|p| p.name == "back").unwrap().holes.iter().flatten().count(), cols as usize - 1 + 2, "{tag}: keyholes");
            for pn in &ps {
                assert!(pinched(&pn.pts).is_none(), "{tag}: {} pinched", pn.name);
                assert!(pn.pts.iter().all(|q| q.x > -1e-9 && q.x < pn.w + 1e-9 && q.y > -1e-9 && q.y < pn.h + 1e-9), "{tag}: {}", pn.name);
                // every slot lies in the wood of its plate, at least 1.5 mm from the edge
                assert!(pn.holes.iter().flatten().all(|hl| clear_inside(&pn.pts, hl, 1.5)), "{tag}: slot at the edge of {}", pn.name);
                let Some(at) = pn.at else { continue };
                // … and something sits in it
                if matches!(pn.name.as_str(), "left" | "right" | "front") {
                    for hl in pn.holes.iter().flatten() {
                        let m = hl.iter().fold([0.0; 2], |m, q| [m[0] + q.x / hl.len() as f64, m[1] + q.y / hl.len() as f64]);
                        let q = [0, 1, 2].map(|k| at.o[k] + at.u[k] * m[0] + at.v[k] * m[1] + at.n[k] * t / 2.0);
                        assert_eq!(owners_at(&ps, q, t).len(), 1, "{tag}: empty slot in {}", pn.name);
                    }
                }
            }
            // the clear opening: from the inner lower edge of the wall square to the ramp
            let (y, z) = (pl.wall + t, pl.low);
            assert!(((z - pl.over(y, t)) * pl.cos - gap).abs() < 1e-9, "{tag}");
            for k in 0..75 {
                let z = (h + t) * (k as f64 + 0.37) / 75.0;
                for j in 0..90 {
                    let y = d * (j as f64 + 0.37) / 90.0;
                    for i in 0..110 {
                        let x = w * (i as f64 + 0.37) / 110.0;
                        let own = owners_at(&ps, [x, y, z], t);
                        assert!(own.len() < 2, "{tag}: {:?} share {:?}", own.iter().map(|&i| &ps[i].name).collect::<Vec<_>>(), [x, y, z]);
                        let cell = (x - t).rem_euclid(pl.cw + t);
                        let within = x > t && x < w - t && y > t && y < d - t;
                        let wall = y > pl.wall && y < pl.wall + t && z > pl.low;
                        let floor = if y < pl.wall { t } else { pl.over(y, t) };
                        if within && cell < pl.cw && !wall && z > floor && z < pl.top {
                            assert!(own.is_empty(), "{tag}: {} in the way at {:?}", ps[own[0]].name, [x, y, z]);
                        }
                        // the wall between two chambers has no gap a thing could slip through (0.2 mm play above the ramp)
                        let roof = if y < pl.wall { pl.lip } else { pl.top };
                        if within && cell > pl.cw && z > floor + 0.3 && z < roof {
                            assert_eq!(own.len(), 1, "{tag}: hole between the chambers at {:?}", [x, y, z]);
                        }
                    }
                }
            }
            // both lid holes above each other
            if grip == "hole" {
                let mids: Vec<[f64; 2]> = ps.iter().filter(|p| p.name.starts_with("lid")).map(|p| { let (a, c) = (p.at.unwrap(), &p.holes.as_ref().unwrap()[0]); let n = c.len() as f64; [a.o[0] + c.iter().map(|q| q.x).sum::<f64>() / n, a.o[1] + c.iter().map(|q| q.y).sum::<f64>() / n] }).collect();
                assert!((mids[0][0] - mids[1][0]).abs() < 1e-6 && (mids[0][1] - mids[1][1]).abs() < 1e-6, "{tag}: {mids:?}");
            }
        }
        // too low: says how high it must be, and that height is enough
        let low = BoxOptions { w: 100.0, d: 150.0, h: 60.0, t: 3.0, finger: 9.0, kind: Some("feeder".into()), ..Default::default() };
        let need = feeder_plan(&low).min_h;
        assert!(!feeder_plan(&low).ok && need > 60.0);
        assert!(feeder_plan(&BoxOptions { h: need, ..low.clone() }).ok);
        assert_eq!(raw_panels(&low).len(), 5);
        let odd = BoxOptions { h: 200.0, feeder: Some(FeederOpts { cols: f64::NAN, tray: f64::NAN, lip: f64::NAN, gap: f64::NAN, angle: f64::NAN, lid: true }), ..low };
        assert!(feeder_plan(&odd).ok);
    }

    /// the organizer in steps: every row higher than the one in front, no two parts in the same place, every tab in a
    /// slot, wood under every step and nothing above it, and every compartment free
    #[test]
    fn steps_rise_to_the_back_and_fit_together() {
        for (rows, low, cols, t, inner) in [(3.0, 45.0, [2.0, 3.0, 4.0, 4.0, 4.0], 3.0, false), (2.0, 10.0, [1.0, 1.0, 9.0, 9.0, 9.0], 3.0, true), (5.0, 90.0, [4.0; 5], 4.0, false), (4.0, 60.0, [1.0, 6.0, 1.0, 5.0, 2.0], 6.0, false)] {
            let o = BoxOptions { w: 220.0, d: 140.0, h: 110.0, inner, t, finger: 12.0, kind: Some("steps".into()), steps: Some(StepOpts { rows, low, cols }), ..Default::default() };
            let tag = format!("{rows} {low} {t}");
            let (w, d, h) = outer_size(&o);
            let pl = steps_plan(&o);
            let n = rows as usize;
            assert_eq!(pl.rows.len(), n, "{tag}");
            assert!(pl.rows.windows(2).all(|a| a[1].1 > a[0].1 + 1.0) && (pl.rows[n - 1].1 - h).abs() < 1e-9, "{tag}");
            let ps = raw_panels(&o);
            let count = |name: &str| ps.iter().filter(|p| p.name == name).count();
            let divs: usize = pl.rows.iter().map(|r| r.0 - 1).sum();
            assert_eq!((count("stepWall"), count("stepDiv"), ps.len()), (n - 1, divs, 5 + n - 1 + divs), "{tag}");
            for pn in &ps {
                assert!(pinched(&pn.pts).is_none(), "{tag}: {} pinched", pn.name);
                assert!(pn.pts.iter().all(|q| q.x > -1e-9 && q.x < pn.w + 1e-9 && q.y > -1e-9 && q.y < pn.h + 1e-9), "{tag}: {}", pn.name);
                // wood of at least 1.5 mm between two slots of a wall
                let bb: Vec<[f64; 4]> = pn.holes.iter().flatten().map(|h| h.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)])).collect();
                for (i, a) in bb.iter().enumerate() {
                    for b in &bb[..i] {
                        assert!((a[0] - b[2]).max(b[0] - a[2]).max(a[1] - b[3]).max(b[1] - a[3]) > 1.5, "{tag}: slots of {} touch", pn.name);
                    }
                }
            }
            let start = |i: usize| t + i as f64 * (pl.depth + t);
            for k in 0..60 {
                let z = h * (k as f64 + 0.37) / 60.0;
                for j in 0..90 {
                    let y = d * (j as f64 + 0.37) / 90.0;
                    // the row this place belongs to: the wall in front of a row counts as that row
                    let row = (0..n).rev().find(|&i| i == 0 || y > start(i) - t).unwrap();
                    let top = if y > d - t { h } else { pl.rows[row].1 };
                    for i in 0..130 {
                        let x = w * (i as f64 + 0.37) / 130.0;
                        let own = owners_at(&ps, [x, y, z], t);
                        assert!(own.len() < 2, "{tag}: {:?} share {:?}", own.iter().map(|&i| &ps[i].name).collect::<Vec<_>>(), [x, y, z]);
                        let (c, _, cw) = pl.rows[row];
                        let cell = (x - t).rem_euclid(cw + t);
                        let free = z > t && x > t && x < w - t && cell < cw && c > 0 && y > start(row) && y < start(row) + pl.depth;
                        assert_eq!(own.is_empty(), free || z > top, "{tag}: at {:?}: {:?}", [x, y, z], own.first().map(|&i| &ps[i].name));
                    }
                }
            }
        }
        // odd values are put right
        let o = BoxOptions { w: 220.0, d: 140.0, h: 110.0, t: 3.0, finger: 12.0, kind: Some("steps".into()), steps: Some(StepOpts { rows: f64::NAN, low: f64::NAN, cols: [f64::NAN; 5] }), ..Default::default() };
        assert_eq!(steps_plan(&o).rows.iter().map(|r| r.0).collect::<Vec<_>>(), [1, 1]);
        assert_eq!(raw_panels(&o).len(), 6);
    }

    /// the insert with holes: nothing overlaps, a rod stands on the floor through both plates up to the lid without touching
    /// anything, and there is wood between the holes everywhere
    #[test]
    fn rack_holds_rods_upright() {
        for kind in ["open", "closed", "lidbox", "pulltop", "hingetop", "slide", "chest", "kit"] {
            for (t, dia, web, extra) in [(3.0, 8.0, 4.0, 0), (4.0, 14.9, 3.0, 1), (3.0, 3.5, 6.0, 2)] {
                let lift = LiftOpts { size: "full".into(), h: 25.0, ..Default::default() };
                let o = BoxOptions { w: 180.0, d: 120.0, h: if matches!(kind, "chest" | "kit") { 220.0 } else { 110.0 }, t, finger: 10.0, lid: kind == "closed", kind: Some(kind.into()), top: (kind == "kit").then(|| "lift".into()), toph: (kind == "kit").then_some(80.0),
                    rack: Some([dia, web, 0.0]), ins_cols: Some(3.0), hang: (extra == 1).then_some(8.0), side_grip: (extra == 1).then(|| "hole".into()), lift: (extra == 2).then_some(lift), ..Default::default() };
                let r = rack_plan(&o).unwrap_or_else(|| panic!("{kind} {t}: no room"));
                let ps = raw_panels(&o);
                let plates: Vec<&Panel> = ps.iter().filter(|p| p.name == "rackPlate").collect();
                assert_eq!((plates.len(), ps.iter().filter(|p| p.name == "rackSide").count()), (2, 2), "{kind}");
                assert!(!ps.iter().any(|p| p.name == "insX"), "holes instead of compartments");
                assert_eq!(plates[0].holes.as_ref().unwrap().len(), r.cols * r.rows);
                assert_eq!(plates[0].holes, plates[1].holes);
                let solid: Vec<Panel> = ps.iter().filter(|p| p.wrap.is_none()).cloned().collect();
                let a = plates[0].at.unwrap().o;
                let floor = a[2] - r.z[0];
                for k in 0..45 {
                    let z = floor - t + (r.h + 2.0 * t) * (k as f64 + 0.37) / 45.0;
                    for j in 0..100 {
                        for i in 0..150 {
                            let q = [180.0 * (i as f64 + 0.37) / 150.0, 120.0 * (j as f64 + 0.37) / 100.0, z];
                            let own = owners_at(&solid, q, t);
                            assert!(own.len() < 2, "{kind} t{t}: {:?} share {q:?}", own.iter().map(|&i| &solid[i].name).collect::<Vec<_>>());
                        }
                    }
                }
                let up = r.long.unwrap_or(r.h + 10.0);
                let hs = plates[0].holes.as_ref().unwrap();
                for h in hs {
                    let n = h.len() as f64;
                    let (cx, cy) = (h.iter().map(|q| q.x).sum::<f64>() / n, h.iter().map(|q| q.y).sum::<f64>() / n);
                    for k in 0..30 {
                        let z = floor + up * (k as f64 + 0.5) / 30.0;
                        for b in 0..8 {
                            let b = b as f64 * PI / 4.0;
                            let q = [a[0] + cx + (dia / 2.0 - 0.1) * b.cos(), a[1] + cy + (dia / 2.0 - 0.1) * b.sin(), z];
                            let own = owners_at(&solid, q, t);
                            assert!(own.is_empty(), "{kind} t{t}: rod hits {} at {q:?}", solid[own[0]].name);
                        }
                    }
                    for g in hs.iter().filter(|g| !std::ptr::eq(*g, h)) {
                        let (gx, gy) = (g.iter().map(|q| q.x).sum::<f64>() / n, g.iter().map(|q| q.y).sum::<f64>() / n);
                        assert!(hypot2(gx - cx, gy - cy) >= dia + web - 1e-6);
                    }
                    assert!(cx - dia / 2.0 >= t + web - 1e-6 && cx + dia / 2.0 <= plates[0].w - t - web + 1e-6);
                    assert!(cy - dia / 2.0 >= web - 1e-6 && cy + dia / 2.0 <= plates[0].h - web + 1e-6);
                }
            }
        }
        // too low, too big a hole, or a box without room for an insert: nothing, and then the compartments as before
        let o = BoxOptions { w: 120.0, d: 80.0, h: 60.0, t: 3.0, finger: 10.0, kind: Some("open".into()), ins_cols: Some(3.0), ..Default::default() };
        for (kind, h, dia) in [("open", 20.0, 8.0), ("open", 60.0, 90.0), ("tray", 60.0, 8.0), ("open", 60.0, 0.0)] {
            let b = BoxOptions { kind: Some(kind.into()), h, ..o.clone() };
            assert!(raw_panels(&BoxOptions { rack: Some([dia, 4.0, 0.0]), ..b.clone() }) == raw_panels(&b), "{kind} {h} {dia}");
        }
        assert_eq!(rack_plan(&BoxOptions { rack: Some([8.0, 4.0, 33.0]), ..o.clone() }).unwrap().h, 33.0);
        assert!(rack_plan(&BoxOptions { rack: Some([8.0, 4.0, 0.0]), ..o }).unwrap().long.is_none());
    }

    /// the closure: both ears and the pin fit without touching anything, the holes are in one line, and the lid with its
    /// ear opens past the ear on the box
    #[test]
    fn lock_ears_meet_and_let_the_lid_open() {
        for (kind, t, dia) in [("hingetop", 3.0, 6.0), ("hingetop", 6.0, 8.0), ("hingetop", 4.0, 3.0), ("chest", 3.0, 6.0), ("chest", 6.0, 10.0), ("chest", 4.0, 3.0), ("jewel", 3.0, 6.0), ("jewel", 6.0, 8.0)] {
            let o = BoxOptions { ny: Some(1.0), nx: Some(1.0), w: 160.0, d: 120.0, h: if kind == "chest" { 170.0 } else { 100.0 }, t, finger: 12.0, kind: Some(kind.into()), lock: Some(dia), ..Default::default() };
            let l = lock_plan(&o).unwrap();
            let ps = raw_panels(&o);
            let get = |n: &str| ps.iter().find(|p| p.name == n);
            let (base, lid) = (get("lockBase").unwrap(), get("lockLid").unwrap());
            for q in [base, lid] {
                assert!(pinched(&q.pts).is_none());
                let area: f64 = (0..q.pts.len()).map(|i| { let (a, b) = (q.pts[i], q.pts[(i + 1) % q.pts.len()]); a.x * b.y - b.x * a.y }).sum();
                assert!(area > 0.0, "{kind} {}: turned the wrong way", q.name);
                // the hole keeps at least 4 mm wood around it
                let h = &q.holes.as_ref().unwrap()[0];
                for a in h {
                    for i in 0..q.pts.len() {
                        let (b, c) = (q.pts[i], q.pts[(i + 1) % q.pts.len()]);
                        let k = (((a.x - b.x) * (c.x - b.x) + (a.y - b.y) * (c.y - b.y)) / hypot2(c.x - b.x, c.y - b.y).powi(2)).clamp(0.0, 1.0);
                        assert!(hypot2(a.x - b.x - k * (c.x - b.x), a.y - b.y - k * (c.y - b.y)) >= 3.45, "{kind} {}: thin wood at the hole", q.name);
                    }
                }
            }
            assert_eq!(get("lockPin").is_some(), dia > 4.0, "{kind} {dia}");
            // the strip of the chest is bent: its front piece as a flat plate standing on the front wall
            let c = chest_dims(&o);
            let mut solid: Vec<Panel> = ps.iter().filter(|p| p.name != "chestLid").cloned().collect();
            if let Some(sp) = get("chestLid") {
                let slot = sp.holes.as_ref().unwrap()[0].iter().map(|q| p(q.y - t, q.x)).collect::<Vec<_>>();
                assert!(slot.iter().all(|q| q.y >= 3.0 - 1e-9 && q.y <= c.rim - 0.9));
                let first = sp.lines.as_ref().unwrap().iter().flatten().fold(f64::MAX, |m: f64, q| m.min(q.x));
                assert!(slot.iter().all(|q| q.y <= first - 0.9), "slot reaches the bend cuts");
                solid.push(Panel { holes: Some(vec![slot]), at: Some(across(t, 0.0, c.hb)), ..panel("rim", 160.0 - 2.0 * t, c.rim, rect(0.0, 0.0, 160.0 - 2.0 * t, c.rim)) });
            }
            let z = l.z;
            for i in 0..=60 {
                for j in 0..=90 {
                    for k in 0..=110 {
                        let q = [80.0 - 15.0 + 0.5 * i as f64 + 0.13, -30.0 + 0.63 * j as f64 + 0.11, z - 35.0 + 0.61 * k as f64 + 0.07];
                        let own = owners_at(&solid, q, t);
                        assert!(own.len() < 2, "{kind} t{t}: {:?} share {q:?}", own.iter().map(|&i| &solid[i].name).collect::<Vec<_>>());
                    }
                }
            }
            // tenons fill their slots
            for (q, x) in [(base, 80.0 - LOCK_AIR - t / 2.0), (lid, 80.0 + LOCK_AIR + t / 2.0)] {
                let v = if q.name == "lockBase" { [x, t / 2.0, z - l.base[0] - l.base[1] / 2.0] } else if kind == "chest" { [x, t / 2.0, z + l.lid[0] + l.lid[1] / 2.0] } else { [x, l.lid[0] + l.lid[1] / 2.0, z + t / 2.0] };
                assert_eq!(owners_at(&solid, v, t).iter().map(|&i| solid[i].name.as_str()).collect::<Vec<_>>(), [q.name.as_str()], "{kind}");
            }
            // opening, pin pulled out
            let axis = if kind == "chest" { [120.0 , c.hb + c.knuckle] } else { let (a, _, gap, _) = hinge_axis(t); [120.0 - t - gap - a, 100.0 - 1.5 * t] };
            let still: Vec<Panel> = solid.iter().filter(|p| !matches!(p.name.as_str(), "lockLid" | "lockPin" | "hingeLid" | "chestCap" | "rim" | "chestPeg")).cloned().collect();
            let at = lid.at.unwrap();
            for deg in (0..=100).step_by(2) {
                let th = (deg as f64).to_radians();
                for i in 0..=(lid.w * 1.3) as usize {
                    for j in 0..=(lid.h * 1.3) as usize {
                        let (x, y) = (i as f64 / 1.3 + 0.05, j as f64 / 1.3 + 0.05);
                        if !inside(&lid.pts, x, y) {
                            continue;
                        }
                        let (a, b) = (at.o[1] + x - axis[0], at.o[2] + y - axis[1]);
                        for s in [0.05, t - 0.05] {
                            let q = [at.o[0] + s, axis[0] + a * th.cos() + b * th.sin(), axis[1] + b * th.cos() - a * th.sin()];
                            let own = owners_at(&still, q, t);
                            assert!(own.is_empty(), "{kind} t{t} {deg}°: ear hits {} at {q:?}", still[own[0]].name);
                        }
                    }
                }
            }
            // nothing else changes, except the notch in the front of the hinged lid
            let bare = raw_panels(&BoxOptions { lock: None, ..o.clone() });
            for a in &bare {
                if !matches!(a.name.as_str(), "front" | "hingeLid" | "chestLid") {
                    assert!(ps.contains(a), "{kind}: {}", a.name);
                }
            }
        }
    }

    /// no closure where there is no room or no lid for it; the label holder moves below it
    #[test]
    fn lock_only_where_it_fits() {
        let o = |kind: &str, h: f64| BoxOptions { w: 160.0, d: 120.0, h, t: 3.0, finger: 10.0, kind: Some(kind.into()), lock: Some(6.0), ..Default::default() };
        for kind in ["open", "closed", "lidbox", "slide", "tray", "traylid", "kit"] {
            assert!(lock_plan(&o(kind, 100.0)).is_none(), "{kind}");
            assert!(!raw_panels(&o(kind, 100.0)).iter().any(|p| p.name.starts_with("lock")), "{kind}");
        }
        assert!(lock_plan(&o("hingetop", 24.0)).is_none());
        assert!(raw_panels(&o("hingetop", 24.0)) == raw_panels(&BoxOptions { lock: None, ..o("hingetop", 24.0) }));
        let kit = raw_panels(&BoxOptions { top: Some("hinge".into()), h: 200.0, ..o("kit", 200.0) });
        assert!(!kit.iter().any(|p| p.name.starts_with("lock")));
        for kind in LOCK_KINDS {
            let ps = raw_panels(&BoxOptions { card_on: Some("front".into()), ..o(kind, 190.0) });
            let find = |n: &str| ps.iter().find(|p| p.name == n).unwrap_or_else(|| panic!("{kind}: no {n}"));
            if kind == "hingeduo" {
                // the ears stand on the lids, the label holder stays where it is
                assert_eq!((ps.iter().filter(|p| p.name == "lockLid").count(), ps.iter().filter(|p| p.name == "lockBase").count()), (2, 0));
                let bare = raw_panels(&BoxOptions { card_on: Some("front".into()), lock: None, ..o(kind, 190.0) });
                assert_eq!(bare.iter().find(|p| p.name == "cardFrame"), Some(find("cardFrame")));
                continue;
            }
            let (card, ear) = (find("cardFrame"), find("lockBase"));
            assert!(card.at.unwrap().o[2] + card.h < ear.at.unwrap().o[2], "{kind}");
        }
        // hole patterns keep off the slots
        for kind in LOCK_KINDS.iter().filter(|k| **k != "hingeduo") {
            let ps = box_panels(&BoxOptions { pattern: Some("circles".into()), pattern_on: Some("all".into()), pattern_size: Some(8.0), ..o(kind, 190.0) });
            let hs = ps.iter().find(|p| p.name == "front").unwrap().holes.clone().unwrap();
            let bb = |h: &Vec<Pt2>| h.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
            let a = bb(&hs[0]);
            assert!(hs.len() > 10 && hs[1..].iter().map(bb).all(|b| (a[0] - b[2]).max(b[0] - a[2]).max(a[1] - b[3]).max(b[1] - a[3]) >= 1.0), "{kind}");
        }
    }

    /// two hinged lids with a closure: one ear on each lid, both holes above the gap; each lid opens with its ear past the
    /// other one and its ear, also when the other lid stays shut
    #[test]
    fn lock_between_two_lids_opens() {
        for (t, dia, open) in [(3.0, 6.0, false), (6.0, 8.0, true), (4.0, 3.0, false)] {
            let (w, d, h) = (160.0, 150.0, 100.0);
            let o = BoxOptions { w, d, h, t, finger: 12.0, kind: Some("hingeduo".into()), lock: Some(dia), duo_open: Some(open), ..Default::default() };
            let l = lock_plan(&o).unwrap();
            let ps = raw_panels(&o);
            let of = |n: &str| ps.iter().filter(|p| p.name == n).cloned().collect::<Vec<Panel>>();
            let (ears, lids, pin) = (of("lockLid"), of("hingeLid"), of("lockPin"));
            assert_eq!((ears.len(), lids.len(), pin.len()), (2, 2, (dia > 4.0) as usize), "t{t}");
            for e in &ears {
                assert!(pinched(&e.pts).is_none() && clear_inside(&e.pts, &e.holes.as_ref().unwrap()[0], 3.45), "t{t}");
                // the hole lies in the middle of the box, right above the gap
                let (a, c) = (e.at.unwrap(), e.holes.as_ref().unwrap()[0].iter().fold([0.0; 2], |s, q| [s[0] + q.x / 32.0, s[1] + q.y / 32.0]));
                assert!((a.o[1] + c[0] - d / 2.0).abs() < 1e-6 && (a.o[2] + c[1] - l.z).abs() < 1e-6, "t{t}");
            }
            // shut: nothing overlaps, both tenons sit in their lids
            for i in 0..80 {
                for j in 0..120 {
                    for k in 0..90 {
                        let q = [w / 2.0 - 20.0 + 0.5 * i as f64 + 0.13, d / 2.0 - 30.0 + 0.5 * j as f64 + 0.11, h - 3.0 * t + 0.5 * k as f64 + 0.07];
                        assert!(owners_at(&ps, q, t).len() < 2, "t{t}: overlap at {q:?}");
                    }
                }
            }
            let (_, _, gap, _) = hinge_axis(t);
            for front in [true, false] {
                let axis = [if front { t + gap + hinge_axis(t).0 } else { d - t - gap - hinge_axis(t).0 }, h - 1.5 * t];
                let mine = |p: &Panel| (p.name == "hingeLid" && (p.at.unwrap().o[1] < d / 2.0) == front) || (p.name == "lockLid" && (p.at.unwrap().o[0] < w / 2.0) == front);
                let still: Vec<Panel> = ps.iter().filter(|p| !mine(p) && p.name != "lockPin").cloned().collect();
                for p in ps.iter().filter(|p| mine(p)) {
                    let at = p.at.unwrap();
                    for deg in (1..=100).step_by(3) {
                        let th = (deg as f64).to_radians() * if front { 1.0 } else { -1.0 };
                        for i in 0..60 {
                            for j in 0..60 {
                                let (x, y) = (p.w * (i as f64 + 0.4) / 60.0, p.h * (j as f64 + 0.4) / 60.0);
                                if !inside(&p.pts, x, y) || p.holes.iter().flatten().any(|h| inside(h, x, y)) {
                                    continue;
                                }
                                for s in [0.05, t - 0.05] {
                                    let v = [0, 1, 2].map(|k| at.o[k] + at.u[k] * x + at.v[k] * y + at.n[k] * s);
                                    let (a, b) = (v[1] - axis[0], v[2] - axis[1]);
                                    let q = [v[0], axis[0] + a * th.cos() - b * th.sin(), axis[1] + b * th.cos() + a * th.sin()];
                                    let own = owners_at(&still, q, t);
                                    assert!(own.is_empty() || (p.name == "hingeLid" && matches!(still[own[0]].name.as_str(), "left" | "right")), "t{t} {deg}° {}: hits {} at {q:?}", p.name, still[own[0]].name);
                                }
                            }
                        }
                    }
                }
            }
        }
        // too shallow for ears on both lids
        assert!(lock_plan(&BoxOptions { w: 160.0, d: 50.0, h: 80.0, t: 3.0, finger: 9.0, kind: Some("hingeduo".into()), lock: Some(6.0), ..Default::default() }).is_none());
    }

    /// the wall in the middle under two lids stays unless something needs the room; without new settings nothing changes
    #[test]
    fn two_lids_rest_on_rails_when_the_middle_is_needed() {
        let o = BoxOptions { w: 200.0, d: 160.0, h: 90.0, t: 3.0, finger: 9.0, kind: Some("hingeduo".into()), ..Default::default() };
        let names = |o: &BoxOptions| { let ps = raw_panels(o); (ps.iter().filter(|p| p.name == "divX").count(), ps.iter().filter(|p| p.name == "duoRail").count()) };
        assert_eq!(names(&o), (1, 0));
        for more in [BoxOptions { side_grip: Some("bar".into()), ..o.clone() }, BoxOptions { base: Some("feet".into()), lock: Some(6.0), card_on: Some("front".into()), ..o.clone() }] {
            assert_eq!(names(&more), (1, 0));
        }
        for more in [BoxOptions { duo_open: Some(true), ..o.clone() }, BoxOptions { ins_cols: Some(3.0), ..o.clone() }, BoxOptions { rack: Some([8.0, 4.0, 0.0]), ..o.clone() }, BoxOptions { lift: Some(LiftOpts::default()), ..o.clone() },
            BoxOptions { side_grip: Some("hole".into()), ..o.clone() }] {
            assert_eq!(names(&more), (0, 2));
        }
        // inside measures count the same with and without the wall
        let inner = BoxOptions { inner: true, ins_cols: Some(3.0), ..o.clone() };
        assert_eq!(outer_size(&inner), outer_size(&BoxOptions { ins_cols: None, ..inner.clone() }));
        assert!((raw_panels(&inner).iter().find(|p| p.name == "front").unwrap().w - 206.0).abs() < 1e-9);
    }

    /// boxes with fixed dividers: hand holes go between two dividers, or the dividers end below them; keyholes move aside
    #[test]
    fn dividers_make_room_for_grips_and_keyholes() {
        let o = |kind: &str, nx: f64, ny: f64| BoxOptions { w: 220.0, d: 180.0, h: 100.0, t: 3.0, finger: 9.0, kind: Some(kind.into()), nx: Some(nx), ny: Some(ny), side_grip: Some("hole".into()), ..Default::default() };
        let tall = |o: &BoxOptions| raw_panels(o).iter().filter(|p| p.name == "divX").map(|p| p.h).fold(0.0, f64::max);
        for kind in CELL_KINDS {
            // one wall in the middle: it gets lower; none there: it stays
            let (mid, two) = (o(kind, 1.0, 2.0), BoxOptions { d: 240.0, ..o(kind, 2.0, 2.0) });
            let plain = |o: &BoxOptions| BoxOptions { side_grip: None, ..o.clone() };
            assert!(divs_lowered(&mid) && !divs_lowered(&two) && !divs_lowered(&plain(&mid)), "{kind}");
            assert!(tall(&mid) < tall(&plain(&mid)) - 20.0 && tall(&two) == tall(&plain(&two)), "{kind}");
            let Some(SideGrip::Hole { z0, len, .. }) = side_grip_plan(&mid) else { panic!("{kind}") };
            assert!(3.0 + tall(&mid) <= z0 - 1.0 && len == 95.0, "{kind}");
            // a wall piece left out at both sides is not in the way
            let free = BoxOptions { walls: Some(WallOpts { off: "h1.1 h1.3".into(), ..Default::default() }), ..mid.clone() };
            assert!(!divs_lowered(&free), "{kind}");
            // two keyholes, never closer than 3 mm to a divider
            for ny in 0..6 {
                let k = BoxOptions { hang: Some(8.0), side_grip: None, ..o(kind, 0.0, ny as f64) };
                let ps = raw_panels(&k);
                let back = ps.iter().find(|p| p.name == "back").unwrap();
                let keys: Vec<[f64; 2]> = back.holes.iter().flatten().filter(|h| h.len() > 20).map(|h| h.iter().fold([f64::MAX, f64::MIN], |b, q| [b[0].min(q.x), b[1].max(q.x)])).collect();
                assert_eq!(keys.len(), 2, "{kind} {ny}");
                for v in ps.iter().filter(|p| p.name == "divY") {
                    let x = v.at.unwrap().o[0];
                    let (a, b) = if back.at.unwrap().u[0] > 0.0 { (x, x + 3.0) } else { (220.0 - x - 3.0, 220.0 - x) };
                    assert!(keys.iter().all(|k| k[0] >= b + 2.9 || k[1] <= a - 2.9), "{kind} {ny}");
                }
            }
        }
    }

    /// many random boxes of the four types with everything switched on and off: no part goes through another, no hole
    /// touches the next one or the edge
    #[test]
    fn extras_never_collide() {
        let mut seed = 88172645463325252u64;
        let mut r = move |k: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % k };
        let bb = |h: &[Pt2]| h.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
        let mut seen = std::collections::BTreeSet::new();
        for n in 0..1200 {
            let ty = ["hingeduo", "jewel", "tray", "traylid"][n % 4];
            let t = [3.0, 4.0, 6.0, 1.5][r(4) as usize];
            let mut o = BoxOptions { w: 90.0 + r(270) as f64, d: 90.0 + r(190) as f64, h: 50.0 + r(150) as f64, t, finger: 8.0 + r(8) as f64, inner: r(2) == 0, kind: Some(ty.into()), nx: Some(r(4) as f64), ny: Some(r(4) as f64), ..Default::default() };
            if r(2) == 0 { o.base = Some(["feet", "plinth", "walls"][r(3) as usize].into()); o.baseh = Some(8.0 + r(20) as f64); }
            if r(2) == 0 { o.hang = Some(3.0 + r(6) as f64); }
            if r(2) == 0 { o.card_on = Some(["front", "back"][r(2) as usize].into()); }
            if r(3) > 0 { o.side_grip = Some(["hole", "bar"][r(2) as usize].into()); }
            if r(3) > 0 { o.lock = Some(3.0 + r(6) as f64); }
            if r(3) == 0 { o.walls = Some(WallOpts { off: ["v1.1", "h1.1 v2.1", "v1.2 h2.1 h1.2"][r(3) as usize].into(), ..Default::default() }); }
            if ty == "hingeduo" && r(2) == 0 { o.ins_cols = Some(1.0 + r(4) as f64); o.ins_rows = Some(1.0 + r(4) as f64); }
            if ty == "hingeduo" && r(2) == 0 { o.lift = Some(LiftOpts { size: ["full", "half", "two"][r(3) as usize].into(), cols: 1.0 + r(3) as f64, rows: 1.0 + r(3) as f64, h: 15.0 + r(25) as f64, ..Default::default() }); }
            let (ps, fin) = (raw_panels(&o), box_panels(&o));
            let tag = format!("{ty} {n}: {} x {} x {}, t {t}, dividers {:?} {:?}, base {:?}, hang {:?}, card {:?}, grip {:?}, lock {:?}, insert {:?} {:?}", o.w, o.d, o.h, o.nx, o.ny, o.base, o.hang, o.card_on, o.side_grip, o.lock, o.ins_cols, o.lift.is_some());
            for p in &fin {
                seen.insert(format!("{ty} {}", p.name));
                let (e, hs) = (bb(&p.pts), p.holes.iter().flatten().map(|h| bb(h)).collect::<Vec<[f64; 4]>>());
                for (i, a) in hs.iter().enumerate() {
                    assert!(a[0] > e[0] + 0.4 && a[1] > e[1] + 0.4 && a[2] < e[2] - 0.4 && a[3] < e[3] - 0.4, "hole at the edge of {}: {tag}", p.name);
                    assert!(hs[i + 1..].iter().all(|b| (a[0] - b[2]).max(b[0] - a[2]).max(a[1] - b[3]).max(b[1] - a[3]) >= 1.4), "holes too close in {}: {tag}", p.name);
                }
            }
            for _ in 0..1500 {
                let p = &ps[r(ps.len() as u64) as usize];
                let (Some(a), b) = (p.at, bb(&p.pts)) else { continue };
                let (x, y, z) = (b[0] + (b[2] - b[0]) * r(1000) as f64 / 1000.0 + 0.013, b[1] + (b[3] - b[1]) * r(1000) as f64 / 1000.0 + 0.017, t * (0.03 + 0.94 * r(100) as f64 / 100.0));
                let own = owners_at(&ps, [0, 1, 2].map(|k| a.o[k] + a.u[k] * x + a.v[k] * y + a.n[k] * z), t);
                assert!(own.len() < 2, "{:?} share a point: {tag}", own.iter().map(|&i| &ps[i].name).collect::<Vec<_>>());
            }
        }
        for want in ["hingeduo ltBottom", "hingeduo insX", "hingeduo lockLid", "hingeduo sideHandle", "hingeduo kitFoot", "jewel lockBase", "jewel sideHandle", "jewel cardFrame", "tray kitPlinth", "tray sideHandle", "traylid cardFrame", "traylid kitFoot"] {
            assert!(seen.contains(want), "never built: {want}");
        }
    }

    /// carrying grips: they fit every box they are offered for, nothing overlaps (also with insert and tray) and a hand gets in
    #[test]
    fn side_grips_fit_and_leave_room_for_the_hand() {
        let step = |b: f64, a: f64, k: usize| (0..k).map(move |i| a + (b - a) * (i as f64 + 0.37) / k as f64);
        for kind in SIDE_GRIP_KINDS {
            for (t, grip, extra) in [(3.0, "hole", ""), (3.0, "hole", "ins"), (3.0, "bar", "ins"), (3.0, "bar", "lift"), (6.0, "hole", "ins"), (6.0, "bar", ""), (1.5, "bar", "")] {
                let o = BoxOptions { w: 220.0, d: 170.0, h: if kind == "chest" { 200.0 } else { 120.0 }, t, finger: 10.0, lid: kind == "closed", kind: Some(kind.into()), side_grip: Some(grip.into()),
                    ins_cols: (extra != "").then_some(3.0), ins_rows: (extra != "").then_some(2.0), lift: (extra == "lift").then(LiftOpts::default), ..Default::default() };
                let tag = format!("{kind} t{t} {grip} {extra}");
                let g = side_grip_plan(&o).unwrap_or_else(|| panic!("{tag}: no grip"));
                let ps = raw_panels(&o);
                // (two hinged lids: with hand holes the wall in the middle is gone)
                let bare = raw_panels(&BoxOptions { side_grip: None, duo_open: Some(grip == "hole"), ..o.clone() });
                let holes = |v: &[Panel], n: &str| v.iter().find(|p| p.name == n).unwrap().holes.clone().unwrap_or_default();
                let count = |n: &str| ps.iter().filter(|p| p.name == n).count();
                for z in step(o.h, -1.0, 53) {
                    for y in step(o.d, -t, 67) {
                        for x in step(o.w + 45.0, -45.0, 101) {
                            let own = owners_at(&ps, [x, y, z], t);
                            assert!(own.len() <= 1, "{tag}: {:?} share {x:.1} {y:.1} {z:.1}", own.iter().map(|&i| &ps[i].name).collect::<Vec<_>>());
                        }
                    }
                }
                for n in ["left", "right"] {
                    let (hs, old) = (holes(&ps, n), holes(&bare, n));
                    let new: Vec<_> = hs.iter().filter(|h| !old.contains(h)).collect();
                    // (behind a hand hole the dividers are lower, their slots with them)
                    let grips = new.iter().filter(|h| grip == "bar" || h.len() > 4).count();
                    assert_eq!((grips, hs.len() - old.len()), if grip == "hole" { (1, 1) } else { (2, 2) }, "{tag}");
                    let pn = ps.iter().find(|p| p.name == n).unwrap();
                    assert!(new.iter().all(|h| clear_inside(&pn.pts, h, 4.0)), "{tag}: too near the edge of {n}");
                }
                match g {
                    SideGrip::Hole { len, h, z0 } => {
                        assert!(len >= 60.0 && h >= 20.0, "{tag}");
                        // 25 mm behind the hole there is nothing in the way
                        for (x0, x1) in [(-10.0, 25.0 + t), (o.w - 25.0 - t, o.w + 10.0)] {
                            for x in step(x1, x0, 40) {
                                for y in step(o.d / 2.0 + len / 2.0 - h / 2.0, o.d / 2.0 - len / 2.0 + h / 2.0, 60) {
                                    for z in step(z0 + h - 0.5, z0 + 0.5, 12) {
                                        let own = owners_at(&ps, [x, y, z], t);
                                        assert!(own.is_empty(), "{tag}: {} in the way", ps[own[0]].name);
                                    }
                                }
                            }
                        }
                        assert_eq!(count("insX"), (extra == "ins" && !CELL_KINDS.contains(&kind)) as usize, "{tag}");
                    }
                    SideGrip::Bar { n, .. } => {
                        assert!(n as f64 * t >= 6.0 - 1e-9, "{tag}");
                        assert_eq!(count("sideHandle"), 2 * n, "{tag}");
                    }
                }
            }
        }
    }

    /// no grip where it does not fit, on other kinds, or behind a tray; the box is then the same as without
    #[test]
    fn side_grips_are_left_out_where_there_is_no_room() {
        let base = |kind: &str, d: f64, h: f64| BoxOptions { w: 200.0, d, h, t: 3.0, finger: 9.0, lid: kind == "closed", kind: Some(kind.into()), rows: Some(2.0), cols: Some(2.0), top: Some("hinge".into()), ..Default::default() };
        let same = |o: BoxOptions, grip: &str| {
            let g = BoxOptions { side_grip: Some(grip.into()), ..o.clone() };
            side_grip_plan(&g).is_none() && raw_panels(&g) == raw_panels(&o)
        };
        for grip in ["hole", "bar", "nonsense"] {
            for ty in BOX_TYPES.iter().filter(|k| !SIDE_GRIP_KINDS.contains(k) && **k != "kitflat") {
                assert!(same(base(ty, 150.0, 120.0), grip), "{ty} {grip}");
            }
            assert!(same(base("open", 70.0, 120.0), grip) && same(base("closed", 150.0, 25.0), grip), "{grip}");
        }
        let tray = BoxOptions { lift: Some(LiftOpts::default()), ..base("lidbox", 150.0, 120.0) };
        assert!(same(tray.clone(), "hole"));
        assert!(side_grip_plan(&BoxOptions { side_grip: Some("bar".into()), ..tray }).is_some());
    }

    /// a hole pattern on the sides keeps clear of the grips
    #[test]
    fn side_grips_and_pattern_keep_apart() {
        for grip in ["hole", "bar"] {
            let o = BoxOptions { w: 220.0, d: 180.0, h: 130.0, t: 3.0, finger: 9.0, kind: Some("lidbox".into()), side_grip: Some(grip.into()), pattern: Some("circles".into()), pattern_on: Some("all".into()), pattern_size: Some(8.0), pattern_web: Some(3.0), ..Default::default() };
            let k = if grip == "hole" { 1 } else { 2 };
            let hs = box_panels(&o).iter().find(|p| p.name == "left").unwrap().holes.clone().unwrap();
            assert!(hs.len() > 10);
            let bb = |h: &Vec<Pt2>| h.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
            for a in hs[..k].iter().map(bb) {
                for b in hs[k..].iter().map(bb) {
                    assert!((a[0] - b[2]).max(b[0] - a[2]).max(a[1] - b[3]).max(b[1] - a[3]) >= 1.0, "{grip}");
                }
            }
        }
    }

    /// the lift-out tray: nothing overlaps, the compartments are equal, it stays under the lid and goes straight up and out
    /// (the hinged lid stands open at a right angle); the loose insert below stands between the supports
    #[test]
    fn lift_out_tray_fits_and_comes_out() {
        let names = |ps: &[Panel], own: &[usize]| own.iter().map(|&i| ps[i].name.clone()).collect::<Vec<_>>();
        let step = |b: f64, k: usize| (0..k).map(move |i| b * (i as f64 + 0.37) / k as f64);
        for (kind, w, d, h, t) in [("open", 200.0, 140.0, 80.0, 3.0), ("lidbox", 180.0, 120.0, 70.0, 3.0), ("pulltop", 160.0, 130.0, 90.0, 4.0), ("hingetop", 200.0, 150.0, 90.0, 3.0), ("hingeduo", 200.0, 170.0, 90.0, 3.0), ("open", 120.0, 90.0, 60.0, 1.5)] {
            for (size, cols, rows) in [("full", 3.0, 2.0), ("half", 2.0, 1.0), ("two", 4.0, 1.0), ("full", 1.0, 1.0)] {
                let tag = format!("{kind} t{t} {size} {cols}x{rows}");
                let o = BoxOptions { w, d, h, t, finger: 9.0, kind: Some(kind.into()), ins_cols: Some(3.0), ins_rows: Some(2.0), hang: (kind == "open").then_some(8.0),
                    lift: Some(LiftOpts { size: size.into(), cols, rows, h: 27.0, ..Default::default() }), ..Default::default() };
                let pl = lift_plan(&o).unwrap_or_else(|| panic!("{tag}: does not fit"));
                let ps = raw_panels(&o);
                // two hinged lids: the rails they rest on stand at the side walls
                let rail = if kind == "hingeduo" { t } else { 0.0 };
                assert_eq!(ps.iter().filter(|p| p.name == "duoRail").count(), if rail > 0.0 { 2 } else { 0 }, "{tag}");
                let count = |n: &str| ps.iter().filter(|p| p.name == n).count();
                let k = pl.ys.len();
                assert_eq!(k, if size == "two" { 2 } else { 1 }, "{tag}");
                assert_eq!([count("ltBottom"), count("ltEnd"), count("ltSide"), count("ltDiv")], [k, 2 * k, 2 * k, k * (cols + rows - 2.0) as usize], "{tag}");
                assert_eq!(count("liftRail"), if t < 3.0 { 4 } else { 2 }, "{tag}");
                assert!(count("insX") == 1 && count("insY") == 2, "{tag}");
                // the plan of the insert counts the room between the supports
                assert!((cell_plan(&o).unwrap().w - (w - 2.0 * t - 2.0 * rail - 2.0 * pl.side)).abs() < 1e-9, "{tag}");
                for z in step(h, 31) {
                    for y in step(d, 71) {
                        for x in step(w, 83) {
                            let own = owners_at(&ps, [x, y, z], t);
                            assert!(own.len() <= 1, "{tag}: {:?} share {x:.1} {y:.1} {z:.1}", names(&ps, &own));
                        }
                    }
                }
                // equal compartments: free width and depth measured from wall to wall
                let z = t + pl.under + t + 3.0;
                let free = |a: V3, dir: usize| {
                    let go = |s: f64| (0..4000).map(|i| i as f64 * 0.05).take_while(|u| { let mut q = a; q[dir] += s * u; owners_at(&ps, q, t).is_empty() }).last().unwrap_or(0.0);
                    go(1.0) + go(-1.0)
                };
                for y0 in &pl.ys {
                    for r in 0..rows as usize {
                        for c in 0..cols as usize {
                            let q = [t + rail + INS_AIR + t + c as f64 * (pl.cell[0] + t) + pl.cell[0] / 2.0, t + y0 + t + r as f64 * (pl.cell[1] + t) + pl.cell[1] / 2.0, z];
                            assert!((free(q, 0) - pl.cell[0]).abs() < 0.11 && (free(q, 1) - pl.cell[1]).abs() < 0.11, "{tag}: cell {c} {r} is {} x {}, not {:?}", free(q, 0), free(q, 1), pl.cell);
                        }
                    }
                }
                // it lies on both supports, at least 1.9 mm deep even when it is pushed to one side
                assert!(pl.side - 2.0 * INS_AIR >= 1.9, "{tag}");
                // up and out: without the loose lid, the hinged one stands upright on its axis
                let mut open: Vec<Panel> = ps.iter().filter(|p| !matches!(p.name.as_str(), "lidOuter" | "lidInner")).cloned().collect();
                for lid in open.iter_mut().filter(|p| p.name == "hingeLid") {
                    // (two lids: the front one stands upright in front)
                    let from = hinge_axis(t).2 + hinge_axis(t).0 + t;
                    let ye = if kind == "hingeduo" && lid.at.unwrap().o[1] < d / 2.0 { from } else { d - from };
                    // its free edge goes up, the pegs stay
                    let peg = lid.pts.iter().filter(|q| q.x < 1e-9).map(|q| q.y).sum::<f64>() / 2.0;
                    lid.at = Some(Place { o: [0.0, ye - t / 2.0, h - 1.5 * t + peg], u: EX, v: [0.0, 0.0, -1.0], n: EY });
                }
                let (tray, rest): (Vec<Panel>, Vec<Panel>) = open.into_iter().partition(|p| p.name.starts_with("lt"));
                for up in (0..14).map(|i| i as f64 * h / 13.0) {
                    let now: Vec<Panel> = tray.iter().map(|p| Panel { at: p.at.map(|a| move_place(&a, &|v| v, [0.0, 0.0, up])), ..p.clone() }).chain(rest.iter().cloned()).collect();
                    for z in step(2.0 * h, 41) {
                        for y in step(d, 61) {
                            for x in step(w, 47) {
                                let own = owners_at(&now, [x, y, z], t);
                                assert!(own.len() <= 1, "{tag} raised {up:.0}: {:?} share {x:.1} {y:.1} {z:.1}", names(&now, &own));
                            }
                        }
                    }
                }
            }
        }
    }

    /// finger holes of the tray: in the wall in the middle when there is one, wood all around, room for the fingers
    #[test]
    fn lift_out_tray_has_a_grip_where_it_fits() {
        let o = |size: &str, cols: f64, rows: f64, h: f64| BoxOptions { w: 220.0, d: 160.0, h: 100.0, t: 3.0, finger: 9.0, kind: Some("lidbox".into()), lift: Some(LiftOpts { size: size.into(), cols, rows, h, grip: true }), ..Default::default() };
        let g = |a: &str, c: f64, r: f64, h: f64| lift_plan(&o(a, c, r, h)).unwrap().grip.map(|g| (g.across, g.walls, g.cells));
        assert_eq!(g("full", 3.0, 2.0, 30.0), Some((true, vec![0], vec![1])));
        assert_eq!(g("full", 4.0, 2.0, 30.0), Some((true, vec![0], vec![1, 2])));
        // two walls across, one back: the one back stands in the middle
        assert_eq!(g("full", 2.0, 3.0, 30.0), Some((false, vec![0], vec![1])));
        // no wall in the middle at all: the two beside it
        assert_eq!(g("full", 3.0, 3.0, 30.0), Some((true, vec![0, 1], vec![1])));
        assert_eq!(g("full", 1.0, 1.0, 30.0), None);
        assert_eq!(g("full", 3.0, 2.0, 24.0), None, "too low for fingers");
        // many narrow compartments: the hole goes into the walls that have long ones beside them
        assert_eq!(g("full", 9.0, 2.0, 30.0), Some((false, vec![3, 4], vec![0, 1])));
        assert_eq!(g("full", 10.0, 6.0, 30.0), None, "compartments too narrow for fingers");
        for (size, c, r, h) in [("full", 3.0, 2.0, 30.0), ("full", 4.0, 2.0, 40.0), ("two", 2.0, 1.0, 30.0), ("half", 2.0, 2.0, 35.0), ("full", 3.0, 3.0, 30.0)] {
            let q = o(size, c, r, h);
            let pl = lift_plan(&q).unwrap();
            let g = pl.grip.clone().unwrap();
            assert!(g.len >= 20.0 && g.h >= 12.0 && g.len >= g.h);
            let ps = raw_panels(&q);
            let with: Vec<&Panel> = ps.iter().filter(|p| p.name == "ltDiv" && p.holes.is_some()).collect();
            assert_eq!(with.len(), g.walls.len() * pl.ys.len(), "{size} {c} {r}");
            for pn in with {
                let hs = pn.holes.as_ref().unwrap();
                assert_eq!(hs.len(), g.cells.len());
                assert!(hs.iter().all(|h| clear_inside(&pn.pts, h, 4.0 - 1e-6)), "{size} {c} {r}: hole too near the edge");
                // together they sit in the middle
                let xs: Vec<f64> = hs.iter().flatten().map(|q| q.x).collect();
                let mid = (xs.iter().cloned().fold(f64::MAX, f64::min) + xs.iter().cloned().fold(f64::MIN, f64::max)) / 2.0;
                assert!((mid - pn.w / 2.0).abs() < 1e-6, "{size} {c} {r}: {mid} of {}", pn.w);
            }
        }
    }

    /// no tray where none can go in or out, a flatter one in a low box, and none at all when nothing is left below
    #[test]
    fn lift_out_tray_only_where_it_makes_sense() {
        let lift = Some(LiftOpts::default());
        let base = |kind: &str, h: f64| BoxOptions { w: 200.0, d: 140.0, h, t: 3.0, finger: 9.0, lid: kind == "closed", kind: Some(kind.into()), ins_cols: Some(2.0), ins_rows: Some(2.0), ..Default::default() };
        for ty in BOX_TYPES.iter().filter(|k| !LIFT_KINDS.contains(k) && !matches!(**k, "kit" | "kitflat" | "chest" | "hingeduo")) {
            assert!(lift_plan(&BoxOptions { lift: lift.clone(), ..base(ty, 90.0) }).is_none(), "{ty}");
            assert!(raw_panels(&BoxOptions { lift: lift.clone(), ..base(ty, 90.0) }) == raw_panels(&base(ty, 90.0)), "{ty}");
        }
        let low = lift_plan(&BoxOptions { lift: lift.clone(), ..base("open", 40.0) }).unwrap();
        assert!((low.h - 26.5).abs() < 1e-9 && (low.under - 10.0).abs() < 1e-9);
        let flat = BoxOptions { lift: lift.clone(), ..base("open", 24.0) };
        assert!(lift_plan(&flat).is_none() && raw_panels(&flat) == raw_panels(&base("open", 24.0)));
        let bad = |l: LiftOpts| lift_plan(&BoxOptions { lift: Some(l), ..base("open", 90.0) });
        let z = LiftOpts::default;
        assert!(bad(LiftOpts { cols: f64::NAN, h: f64::NAN, ..z() }).is_some_and(|p| p.cols == 1 && p.h == 30.0));
        assert!(bad(LiftOpts { rows: 10.0, size: "two".into(), ..z() }).is_none(), "compartments too small");
        assert!(bad(LiftOpts { h: -5.0, ..z() }).is_none());
        // the chest: in the lower box; the kit: in the box on top, the cabinet stays as it is
        let chest = BoxOptions { lift: lift.clone(), ..base("chest", 150.0) };
        let (pl, c) = (lift_plan(&chest).unwrap(), chest_dims(&chest));
        assert!((pl.under + pl.h + 0.5 + 3.0 - c.hb).abs() < 1e-9);
        assert!(raw_panels(&chest).iter().filter(|p| p.name.starts_with("lt")).all(|p| p.at.unwrap().o[2] < c.hb));
        let kit: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 200, "d": 160, "h": 240, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0,
            "type": "kit", "rows": 2, "cols": 2, "cells": "dddd", "top": "hinge", "toph": 60, "hang": 8, "lift": { "size": "two", "rows": 1 } })).unwrap();
        let ps = raw_panels(&kit);
        let own: Vec<&Panel> = ps.iter().filter(|p| p.name.starts_with("lt") || p.name == "liftRail").collect();
        assert_eq!(own.len(), 2 + 2 * (5 + 2));
        assert!(own.iter().all(|p| p.at.unwrap().o[2] >= 240.0 - 1e-9));
        let others: Vec<Panel> = ps.iter().filter(|p| !(p.name.starts_with("lt") || p.name == "liftRail")).cloned().collect();
        assert!(others == raw_panels(&BoxOptions { lift: None, ..kit.clone() }));
        assert!(lift_plan(&BoxOptions { top: None, ..kit.clone() }).is_none());
        assert!(lift_plan(&kit).is_some());
    }

    /// a hole pattern keeps clear of the supports, they are glued to the side walls
    #[test]
    fn lift_out_tray_keeps_the_pattern_off_its_supports() {
        let o = BoxOptions { w: 200.0, d: 140.0, h: 110.0, t: 3.0, finger: 9.0, kind: Some("lidbox".into()), pattern: Some("circles".into()), pattern_on: Some("all".into()), pattern_size: Some(8.0), pattern_web: Some(3.0), ..Default::default() };
        let holes = |o: &BoxOptions, n: &str| box_panels(o).iter().find(|p| p.name == n).unwrap().holes.clone().unwrap_or_default();
        let with = BoxOptions { lift: Some(LiftOpts::default()), ..o.clone() };
        let under = lift_plan(&with).unwrap().under;
        for n in ["left", "right"] {
            let hs = holes(&with, n);
            assert!(!hs.is_empty() && hs.len() < holes(&o, n).len(), "{n}: {} of {}", hs.len(), holes(&o, n).len());
            assert!(hs.iter().flatten().all(|q| q.y > 3.0 + under), "{n}: hole behind the support");
        }
        assert_eq!(holes(&with, "front"), holes(&o, "front"));
    }

    #[test]
    fn kit_top_box_takes_an_insert_without_feet() {
        let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 200, "d": 160, "h": 240, "inner": false, "t": 3, "finger": 9, "lid": false,
            "kerf": 0, "type": "kit", "rows": 2, "cols": 2, "cells": "dddd", "top": "lift", "toph": 60, "base": "feet", "baseh": 15, "hang": 8 })).unwrap();
        let alone = raw_panels(&BoxOptions { top: None, ..base.clone() });
        let ps = raw_panels(&BoxOptions { ins_cols: Some(3.0), ins_rows: Some(2.0), ..base.clone() });
        let n = |v: &[Panel], k: &str| v.iter().filter(|p| p.name == k).count();
        assert_eq!(n(&ps, "kitFoot"), n(&alone, "kitFoot"));
        let keyholes = |v: &[Panel]| v.iter().filter(|p| p.name == "shelfBack" || p.name == "back").map(|p| p.holes.as_ref().map_or(0, Vec::len)).sum::<usize>();
        assert_eq!(keyholes(&ps) - keyholes(&raw_panels(&BoxOptions { hang: None, ins_cols: Some(3.0), ins_rows: Some(2.0), ..base.clone() })), keyholes(&alone) - keyholes(&raw_panels(&BoxOptions { hang: None, top: None, ..base.clone() })));
        // the insert stands on the cabinet top, inside the top box
        assert_eq!((n(&ps, "insY"), n(&ps, "insX")), (2, 1));
        assert!(ps.iter().filter(|p| p.name.starts_with("ins")).all(|p| (p.at.unwrap().o[2] - 240.0).abs() < 1e-9 && p.h <= 60.0 - 3.0));
        // a hinged top box too
        let hinged = raw_panels(&BoxOptions { top: Some("hinge".into()), ins_cols: Some(2.0), ..base.clone() });
        assert_eq!(n(&hinged, "insY"), 1);
    }

    /// patterns now also reach the top, sides, back and doors of a cabinet kit, the two-plate lids (through both plates,
    /// at the same spots), the walls of a lantern (instead of its window) and every other wall of a hex box
    #[test]
    fn patterns_reach_cabinets_lids_and_lanterns() {
        let pat = |v: serde_json::Value| -> BoxOptions {
            let mut o = serde_json::json!({ "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0, "pattern": "love", "patternOn": "all", "patternSize": 10, "patternWeb": 3 });
            o.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
            serde_json::from_value(o).unwrap()
        };
        let holes = |ps: &[Panel], n: &str| ps.iter().filter(|p| p.name == n).map(|p| p.holes.as_ref().map_or(0, Vec::len)).sum::<usize>();
        let kit = pat(serde_json::json!({ "type": "kit", "w": 300, "d": 200, "h": 300, "rows": 2, "cols": 2, "cells": "dlod" }));
        let plain = box_panels(&BoxOptions { pattern: None, ..kit.clone() });
        let ps = box_panels(&kit);
        for n in ["left", "right", "shelfBack", "kitDoor", "shelfEnd"] {
            assert!(holes(&ps, n) > holes(&plain, n) + 3, "{n}");
        }
        // only the upper end board, never the floor; never the drawers
        let ends = |v: &[Panel]| v.iter().filter(|p| p.name == "shelfEnd").map(|p| (p.at.unwrap().o[2], p.holes.as_ref().map_or(0, Vec::len))).collect::<Vec<_>>();
        let (e0, e1) = (ends(&plain), ends(&ps));
        for ((z, a), (_, b)) in e0.iter().zip(&e1) {
            assert_eq!(*z > 150.0, b > a, "{z}");
        }
        for n in ["drPlate", "drEnd", "drSide", "wall", "shelf"] {
            assert_eq!(holes(&ps, n), holes(&plain, n), "{n}");
        }
        // "ends" on a cabinet: the sides only
        let sides = box_panels(&BoxOptions { pattern_on: Some("ends".into()), ..kit.clone() });
        assert!(holes(&sides, "left") > holes(&plain, "left") && holes(&sides, "shelfBack") == holes(&plain, "shelfBack"));
        // a lid of two plates: the same holes in both, inside the inner plate
        for kind in ["lidbox", "traylid", "pulltop", "flex", "hex"] {
            let o = pat(serde_json::json!({ "type": kind, "w": 200, "d": 150, "h": 80 }));
            let ps = box_panels(&o);
            let plain = box_panels(&BoxOptions { pattern: None, ..o.clone() });
            let (a, b) = (holes(&ps, "lidOuter") - holes(&plain, "lidOuter"), holes(&ps, "lidInner") - holes(&plain, "lidInner"));
            assert!(a > 5 && a == b, "{kind}: {a} {b}");
        }
        // the lantern: the pattern takes the place of the arch window
        let lan = pat(serde_json::json!({ "type": "lantern", "w": 150, "d": 150, "h": 200, "lid": true }));
        let ps = box_panels(&lan);
        let plain = box_panels(&BoxOptions { pattern: None, ..lan.clone() });
        assert!(holes(&ps, "front") > 5 && holes(&plain, "front") == 1);
        // hex box: "ends" are every other wall
        let hex = |on: &str| box_panels(&BoxOptions { pattern_on: Some(on.into()), ..pat(serde_json::json!({ "type": "hex", "w": 200, "d": 200, "h": 120, "sides": 6 })) });
        let walls = |ps: &[Panel]| ps.iter().filter(|p| p.name == "hexWall").filter(|p| p.holes.as_ref().is_some_and(|h| h.len() > 3)).count();
        assert_eq!((walls(&hex("ends")), walls(&hex("all"))), (3, 6));
    }

    /// a viewing window in the lid: the hole, the pane under it (glued under a fixed lid, in a cut-out of the inner plate
    /// of a two-plate lid), room for an engraving in front, no grip, and nothing on lids that cannot take one
    #[test]
    fn window_in_the_lid_with_a_pane() {
        let o = |v: serde_json::Value| -> BoxOptions {
            let mut b = serde_json::json!({ "w": 200, "d": 150, "h": 80, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0, "window": 15 });
            for (k, x) in v.as_object().unwrap() {
                b[k] = x.clone();
            }
            serde_json::from_value(b).unwrap()
        };
        let bb = |h: &[Pt2]| h.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
        let near = |a: [f64; 4], b: [f64; 4]| (0..4).all(|i| (a[i] - b[i]).abs() < 1e-6);
        let find = |v: &[Panel], k: &str| v.iter().find(|p| p.name == k).cloned().unwrap();
        // fixed lid: window 15 mm from the edges, pane 4 mm bigger all round, right under the lid and clear of the walls
        let ps = raw_panels(&o(serde_json::json!({ "type": "closed", "lid": true })));
        assert!(near(bb(&find(&ps, "top").holes.unwrap()[0]), [15.0, 15.0, 185.0, 135.0]));
        let pane = find(&ps, "windowPane");
        assert_eq!((pane.w, pane.h), (178.0, 128.0));
        assert_eq!(pane.at.unwrap().o, [11.0, 11.0, 74.0]);
        // two-plate lids: the pane lies in a cut-out of the inner plate with 0.2 mm air, at least 3 mm of the plate stay
        for ty in ["lidbox", "traylid", "pulltop"] {
            let ps = raw_panels(&o(serde_json::json!({ "type": ty, "lidGrip": "hole" })));
            assert_eq!(find(&ps, "lidOuter").holes.unwrap().len(), 1, "{ty}: the window, no grip hole");
            let inner = find(&ps, "lidInner");
            let cut = bb(&inner.holes.as_ref().unwrap()[0]);
            let (ia, pane) = (inner.at.unwrap(), find(&ps, "windowPane"));
            let pa = pane.at.unwrap();
            assert!((pa.o[2] - ia.o[2]).abs() < 1e-9, "{ty}");
            assert!(near([cut[0] + ia.o[0], cut[1] + ia.o[1], cut[2] + ia.o[0], cut[3] + ia.o[1]], [pa.o[0] - 0.2, pa.o[1] - 0.2, pa.o[0] + pane.w + 0.2, pa.o[1] + pane.h + 0.2]), "{ty}");
            assert!(cut[0].min(cut[1]).min(inner.w - cut[2]).min(inner.h - cut[3]) >= 3.0 - 1e-9, "{ty}");
        }
        // an engraving in front: the window moves back
        let ps = raw_panels(&o(serde_json::json!({ "type": "lidbox", "windowText": 16 })));
        assert!(near(bb(&find(&ps, "lidOuter").holes.unwrap()[0]), [15.0, 31.0, 185.0, 135.0]));
        // no window: rim too narrow for the pane, two lids, no lid, no rim
        let has = |v: serde_json::Value| raw_panels(&o(v)).iter().any(|p| p.name == "windowPane");
        assert!(!has(serde_json::json!({ "type": "lidbox", "window": 8 })));
        assert!(!has(serde_json::json!({ "type": "hingeduo" })));
        assert!(!has(serde_json::json!({ "type": "open" })));
        assert!(!has(serde_json::json!({ "type": "closed", "lid": true, "window": null })));
        // a kit takes it in its top box with one lid
        let kit = |top: &str| has(serde_json::json!({ "type": "kit", "h": 240, "rows": 2, "cols": 1, "cells": "dd", "top": top, "toph": 60 }));
        assert!(kit("lift") && kit("hinge") && kit("slide") && !kit("duo") && !kit("open"));
        // an insert under a fixed lid stays clear of the pane
        let ins = |w: Option<f64>| raw_panels(&BoxOptions { window: w, ins_cols: Some(2.0), ..o(serde_json::json!({ "type": "closed", "lid": true })) }).iter().filter(|p| p.name.starts_with("ins")).map(|p| p.h).fold(0.0, f64::max);
        assert!(ins(None) > 0.0 && (ins(None) - ins(Some(15.0)) - 3.0).abs() < 1e-9);
        // a pattern in a wide frame keeps away from the cut-out of the inner plate; with an engraving the lid stays plain
        let pat = o(serde_json::json!({ "type": "lidbox", "window": 40, "pattern": "love", "patternOn": "lid", "patternSize": 10, "patternWeb": 3 }));
        let ps = box_panels(&pat);
        let inner = find(&ps, "lidInner");
        let hs = inner.holes.unwrap();
        assert!(hs.len() > 1, "the frame gets a pattern");
        let cut = bb(&hs[0]);
        for h in &hs[1..] {
            let b = bb(h);
            assert!((cut[0] - b[2]).max(b[0] - cut[2]).max(cut[1] - b[3]).max(b[1] - cut[3]) >= 3.0 - 1e-6);
        }
        let ps = box_panels(&BoxOptions { window_text: Some(16.0), pattern_keep: Some(("lidOuter".into(), 16.0)), ..pat.clone() });
        assert_eq!(find(&ps, "lidOuter").holes.unwrap().len(), 1);
    }

    /// window in a hinged lid: the pane hangs under it, clear of the front, the sides and the hinge, also while the lid swings;
    /// in a sliding lid it lies on top between the guide strips, behind the grip slot
    #[test]
    fn window_in_a_hinged_and_a_sliding_lid() {
        let bb = |h: &[Pt2]| h.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
        let build = |v: serde_json::Value| -> (Vec<Panel>, f64) {
            let mut b = serde_json::json!({ "w": 200, "d": 150, "h": 80, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0, "window": 15 });
            b.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
            let o: BoxOptions = serde_json::from_value(b).unwrap();
            (raw_panels(&o), o.t)
        };
        let mut tried = 0;
        for (ty, lid) in [("hingetop", "hingeLid"), ("jewel", "hingeLid"), ("slide", "slideLid")] {
            for more in [serde_json::json!({}), serde_json::json!({ "t": 6, "window": 12 }), serde_json::json!({ "window": 30, "windowText": 16, "lock": 6, "insCols": 3, "sideGrip": "hole" }), serde_json::json!({ "t": 4, "window": 9, "lock": 8, "lift": { "size": "full", "h": 25 } })] {
                let mut v = more.clone();
                v["type"] = serde_json::json!(ty);
                let (ps, t) = build(v);
                let tag = format!("{ty} {more}");
                let l = ps.iter().find(|p| p.name == lid).unwrap();
                let pane = ps.iter().find(|p| p.name == "windowPane").unwrap_or_else(|| panic!("{tag}"));
                let (la, pa) = (l.at.unwrap(), pane.at.unwrap());
                assert_eq!(pa.o[2], la.o[2] + if ty == "slide" { t } else { -t }, "{tag}");
                // it covers the window by 2 mm or more and no other hole of the lid
                let (dx, dy) = (pa.o[0] - la.o[0], pa.o[1] - la.o[1]);
                let c = [dx, dy, dx + pane.w, dy + pane.h];
                let holes = l.holes.as_ref().unwrap();
                let w = bb(holes.last().unwrap());
                assert!((w[0] - c[0]).min(w[1] - c[1]).min(c[2] - w[2]).min(c[3] - w[3]) >= 2.0 - 1e-9, "{tag} {w:?} {c:?}");
                assert!(holes[..holes.len() - 1].iter().map(|h| bb(h)).all(|h| c[1] - h[3] >= 1.0), "{tag}");
                assert!((ty == "slide" || more.get("lock").is_some()) == (holes.len() > 1), "{tag}: slot in front of it");
                // nothing in its way, closed and while it moves
                let still: Vec<Panel> = ps.iter().filter(|p| !matches!(p.name.as_str(), "hingeLid" | "slideLid" | "lockLid" | "lockPin" | "windowPane")).cloned().collect();
                let ears: Vec<f64> = l.pts.iter().filter(|q| q.x > l.w - 1e-6).map(|q| q.y).collect();
                let (ye, za) = (la.o[1] + ears.iter().sum::<f64>() / ears.len() as f64, la.o[2] + t / 2.0);
                for k in 0..=20 {
                    let s = k as f64 / 20.0;
                    for x in [0.0, pane.w * 0.3, pane.w / 2.0, pane.w] {
                        for y in [0.0, pane.h / 2.0, pane.h] {
                            for z in [0.001, t - 0.001] {
                                let q = [pa.o[0] + x, pa.o[1] + y, pa.o[2] + z];
                                let q = if ty == "slide" {
                                    [q[0], q[1] - 160.0 * s, q[2]]
                                } else {
                                    let (y, z, (sn, co)) = (q[1] - ye, q[2] - za, (1.85 * s).sin_cos());
                                    [q[0], ye + y * co + z * sn, za - y * sn + z * co]
                                };
                                let hit = owners_at(&still, q, t);
                                assert!(hit.is_empty(), "{tag}: {} at {s}", still[hit[0]].name);
                                tried += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(tried > 5000, "{tried}");
        // a box too small for it stays without
        assert!(build(serde_json::json!({ "type": "hingetop", "w": 60, "d": 45, "window": 25 })).0.iter().all(|p| p.name != "windowPane"));
    }

    /// cup: holes only in the straight pieces of the wall, off the bends, the tabs and the seam; money holder: in place of the
    /// oval, off the frame; book: in the upper cover, above the board beneath
    #[test]
    fn pattern_in_cup_money_holder_and_book() {
        let bb = |h: &[Pt2]| h.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
        let o = |kind: &str, on: &str| BoxOptions { w: 160.0, d: 110.0, h: 100.0, t: 3.0, finger: 10.0, radius: Some(20.0), overhang: Some(12.0), kind: Some(kind.into()), pattern: Some("circles".into()), pattern_on: Some(on.into()), pattern_size: Some(10.0), pattern_web: Some(3.0), ..Default::default() };
        let get = |ps: &[Panel], n: &str| ps.iter().rfind(|p| p.name == n).cloned().unwrap();
        // --- cup: the strip starts in the middle of the back, then left (seen from above it runs round to the left)
        let (all, ends) = (box_panels(&o("flexcup", "all")), box_panels(&o("flexcup", "ends")));
        let plain = box_panels(&BoxOptions { pattern: None, ..o("flexcup", "all") });
        let wall = get(&all, "flexWall");
        assert!(plain.iter().zip(&all).all(|(a, b)| (a.holes == b.holes) == (a.name != "flexWall")) && get(&plain, "flexWall").wrap.unwrap().seam.is_none());
        let holes: Vec<[f64; 4]> = wall.holes.iter().flatten().map(|h| bb(h)).collect();
        let short: Vec<[f64; 4]> = get(&ends, "flexWall").holes.iter().flatten().map(|h| bb(h)).collect();
        assert!(holes.len() > short.len() && short.len() > 20 && short.iter().all(|s| holes.contains(s)), "{} {}", holes.len(), short.len());
        for h in &holes {
            assert!(h[1] >= 9.0 - 1e-6 && h[3] <= 91.0 + 1e-6, "off the tabs");
            assert!(h[0] >= 6.0 + 9.0 - 1e-6 && h[2] <= wall.w - 6.0 - 9.0 + 1e-6, "off the seam");
            for l in wall.lines.iter().flatten() {
                let c = bb(l);
                assert!((c[0] - h[2]).max(h[0] - c[2]) >= 6.0 - 1e-6, "off the flex cuts: {h:?} {c:?}");
            }
        }
        // the seam lies on the ring where the strip begins: the holes of the short sides land left and right
        let wr = wall.wrap.as_ref().unwrap();
        let n = wr.lp.len();
        let at = |x: f64| {
            let whole: f64 = (0..n).map(|i| hypot2(wr.lp[(i + 1) % n].x - wr.lp[i].x, wr.lp[(i + 1) % n].y - wr.lp[i].y)).sum();
            let mut s = (wr.seam.unwrap() + x).rem_euclid(whole);
            for i in 0..n {
                let (a, b) = (wr.lp[i], wr.lp[(i + 1) % n]);
                let l = hypot2(b.x - a.x, b.y - a.y);
                if s <= l {
                    return p(a.x + (b.x - a.x) * s / l, a.y + (b.y - a.y) * s / l);
                }
                s -= l;
            }
            wr.lp[0]
        };
        assert!(at(0.0).y > 108.0 && (at(0.0).x - 80.0).abs() < 20.0, "{:?}", at(0.0));
        assert!(short.iter().all(|h| { let q = at((h[0] + h[2]) / 2.0); q.x < 1.6 || q.x > 158.4 }));
        // fully round: no straight piece, nothing changes
        let round = |pat: Option<String>| box_panels(&BoxOptions { d: 160.0, radius: Some(80.0), pattern: pat, ..o("flexcup", "all") });
        assert!(round(Some("circles".into())) == round(None));
        // --- money holder: the pattern takes the place of the oval, the rim over the frame (6 mm) stays
        let front = get(&box_panels(&o("money", "lid")), "moneyFront");
        assert!(front.holes.as_ref().unwrap().len() > 20);
        for h in front.holes.iter().flatten() {
            let b = bb(h);
            assert!(b[0] >= 9.0 - 1e-6 && b[1] >= 9.0 - 1e-6 && b[2] <= 151.0 + 1e-6);
            assert!(clear_inside(&front.pts, h, 3.0 - 1e-6), "off the notch");
        }
        // shapes that do not fit: the oval stays
        let big = |pat: Option<String>| box_panels(&BoxOptions { pattern_size: Some(60.0), h: 60.0, pattern: pat, ..o("money", "lid") });
        assert!(big(Some("circles".into())) == big(None) && get(&big(None), "moneyFront").holes.unwrap().len() == 1);
        // --- book: only the upper cover, nothing over the 12 mm that stand out at the front and the sides
        let ps = box_panels(&o("slidebook", "ends"));
        let covers: Vec<&Panel> = ps.iter().filter(|p| p.name == "bookCover").collect();
        assert!(covers[0].at.unwrap().o[2] < 0.0 && covers[0].holes.is_none() && covers[1].holes.as_ref().unwrap().len() > 20);
        for h in covers[1].holes.iter().flatten().map(|h| bb(h)) {
            assert!(h[0] >= 15.0 - 1e-6 && h[1] >= 15.0 - 1e-6 && h[2] <= covers[1].w - 15.0 + 1e-6);
        }
        assert!(ps.iter().filter(|p| p.name != "bookCover").zip(box_panels(&BoxOptions { pattern: None, ..o("slidebook", "ends") }).iter().filter(|p| p.name != "bookCover")).all(|(a, b)| a == b));
    }

    /// a pattern goes into the lid and the short walls of a closed box, not into the long walls, and its holes
    /// shrink by half the kerf like every other hole
    #[test]
    fn pattern_goes_into_lid_and_short_walls() {
        let o = |kerf: f64, on: &str| BoxOptions { w: 200.0, d: 120.0, h: 90.0, t: 3.0, finger: 10.0, kerf, kind: Some("closed".into()), lid: true, pattern: Some("love".into()), pattern_on: Some(on.into()), pattern_size: Some(10.0), pattern_web: Some(3.0), pattern_mid: Some(true), ..Default::default() };
        let plain = box_panels(&BoxOptions { pattern: None, ..o(0.0, "ends") });
        let ps = box_panels(&o(0.0, "ends"));
        let added = |n: &str, ps: &[Panel]| {
            let count = |v: &[Panel]| v.iter().filter(|p| p.name == n).map(|p| p.holes.as_ref().map_or(0, Vec::len)).sum::<usize>();
            count(ps) - count(&plain)
        };
        assert!(added("top", &ps) > 20, "{}", added("top", &ps));
        assert!(added("left", &ps) > 5 && added("right", &ps) > 5);
        assert_eq!(added("front", &ps) + added("back", &ps) + added("bottom", &ps), 0);
        let all = box_panels(&o(0.0, "all"));
        assert!(added("front", &all) > 5 && added("back", &all) > 5);
        let only = box_panels(&o(0.0, "lid"));
        assert_eq!(added("left", &only), 0);
        // kerf: the same holes, each a little smaller
        let cut = box_panels(&o(0.2, "ends"));
        let area = |r: &Vec<Pt2>| (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); a.x * b.y - b.x * a.y }).sum::<f64>().abs() / 2.0;
        let top = |v: &[Panel]| v.iter().find(|p| p.name == "top").unwrap().holes.clone().unwrap();
        let (h0, h1) = (top(&ps), top(&cut));
        assert_eq!(h0.len(), h1.len());
        assert!(h0.iter().zip(&h1).all(|(a, b)| area(b) < area(a)));
        // an unknown theme changes nothing
        assert!(box_panels(&BoxOptions { pattern: Some("nonsense".into()), ..o(0.0, "all") }) == plain);
    }

    #[test]
    fn kit_open_cells_get_a_lip() {
        let t = 3.0;
        let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 200, "d": 120, "h": 160, "inner": false, "t": t, "finger": 9, "lid": false,
            "kerf": 0, "type": "kit", "rows": 2, "cols": 3, "cells": "dolood" })).unwrap();
        let plain = raw_panels(&base);
        assert_eq!(raw_panels(&BoxOptions { lip: Some(0.0), ..base.clone() }), plain);
        let ps = raw_panels(&BoxOptions { lip: Some(20.0), ..base.clone() });
        let lips: Vec<&Panel> = ps.iter().filter(|p| p.name == "kitLip").collect();
        assert_eq!(lips.len(), 3, "three open cells");
        let world = |pn: &Panel, q: &Pt2| { let a = pn.at.unwrap(); [0, 1, 2].map(|k| a.o[k] + a.u[k] * q.x + a.v[k] * q.y) };
        // every tab lies inside a new slot of a lying plate, the slots touch no old hole
        let mut slots: Vec<[f64; 4]> = vec![];
        for (a, b) in plain.iter().zip(&ps) {
            for hl in b.holes.iter().flatten().filter(|h| !a.holes.iter().flatten().any(|o| o == *h)) {
                let w: Vec<[f64; 3]> = hl.iter().map(|q| world(b, q)).collect();
                slots.push([w.iter().map(|v| v[0]).fold(f64::MAX, f64::min), w.iter().map(|v| v[0]).fold(f64::MIN, f64::max), w.iter().map(|v| v[1]).fold(f64::MAX, f64::min), w.iter().map(|v| v[1]).fold(f64::MIN, f64::max)]);
                assert!(b.at.unwrap().n[2].abs() > 0.5);
                for o in a.holes.iter().flatten() {
                    let (ox0, ox1) = o.iter().fold((f64::MAX, f64::MIN), |(u, v), q| (u.min(q.x), v.max(q.x)));
                    let (oy0, oy1) = o.iter().fold((f64::MAX, f64::MIN), |(u, v), q| (u.min(q.y), v.max(q.y)));
                    assert!(hl.iter().all(|q| q.x < ox0 || q.x > ox1 || q.y < oy0 || q.y > oy1), "slot hits a hole");
                }
            }
        }
        assert_eq!(slots.len(), 6);
        for l in &lips {
            let bottom: Vec<[f64; 3]> = l.pts.iter().filter(|q| q.y.abs() < 1e-9).map(|q| world(l, q)).collect();
            assert_eq!(bottom.len(), 4, "two tabs");
            for pair in bottom.chunks(2) {
                let (xa, xb) = (pair[0][0].min(pair[1][0]), pair[0][0].max(pair[1][0]));
                assert!(slots.iter().any(|s| (s[0] - xa).abs() < 1e-6 && (s[1] - xb).abs() < 1e-6 && (s[2] - t).abs() < 1e-6 && (s[3] - 2.0 * t).abs() < 1e-6), "tab {xa}..{xb} has no slot");
            }
            // the lip stands 20 mm above the shelf
            let top = l.pts.iter().map(|q| world(l, q)[2]).fold(f64::MIN, f64::max);
            let foot = bottom[0][2];
            assert!((top - foot - t - 20.0).abs() < 1e-6);
        }
        // at most half as high as the cell
        let ps = raw_panels(&BoxOptions { lip: Some(200.0), ..base.clone() });
        for l in ps.iter().filter(|p| p.name == "kitLip") {
            assert!(l.h - t < 80.0 / 2.0 + 1e-6, "{}", l.h);
        }
    }

    /// cable holes: one round hole low in the back of every open or door cell, none behind drawers, none that hits a slot
    #[test]
    fn kit_cable_holes_go_into_open_and_door_cells() {
        let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 200, "d": 120, "h": 160, "inner": false, "t": 3, "finger": 9, "lid": false,
            "kerf": 0, "type": "kit", "rows": 2, "cols": 3, "cells": "dolrdo" })).unwrap();
        let plain = raw_panels(&base);
        assert_eq!(raw_panels(&BoxOptions { cable: Some(0.0), ..base.clone() }), plain);
        let ps = raw_panels(&BoxOptions { cable: Some(10.0), ..base.clone() });
        let back = |ps: &[Panel]| ps.iter().find(|p| p.name == "shelfBack").unwrap().clone();
        let (b0, b1) = (back(&plain), back(&ps));
        let new: Vec<&Vec<Pt2>> = b1.holes.iter().flatten().filter(|h| !b0.holes.iter().flatten().any(|o| o == *h)).collect();
        // cells "dolrdo": four cells without a drawer
        assert_eq!(new.len(), 4);
        let at = b1.at.unwrap();
        for h in &new {
            let c: Vec<f64> = (0..3).map(|k| h.iter().map(|q| at.o[k] + at.u[k] * q.x + at.v[k] * q.y).sum::<f64>() / h.len() as f64).collect();
            // low in its cell: the bottom row ends at about z = 80, the holes sit 3 mm above a shelf
            let zb = if c[2] < 80.0 { 3.0 } else { 80.0 + 1.5 };
            assert!(c[2] - 5.0 - zb > 2.0 && c[2] - 5.0 - zb < 5.0, "{c:?}");
            for o in b0.holes.iter().flatten() {
                let (ox0, ox1) = o.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.x), b.max(q.x)));
                let (oy0, oy1) = o.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.y), b.max(q.y)));
                assert!(h.iter().all(|q| q.x < ox0 || q.x > ox1 || q.y < oy0 || q.y > oy1), "cable hole hits a slot");
            }
        }
        // too big for the cells: none
        let ps = raw_panels(&BoxOptions { cable: Some(70.0), ..base.clone() });
        assert_eq!(back(&ps).holes, b0.holes);
    }

    /// stacking: slots in the top and bottom plate at the same spots, and one peg per pair that fills both
    #[test]
    fn kit_stacks_with_pegs() {
        let t = 3.0;
        for (cols, cells) in [(2, "dddd"), (1, "dd"), (3, "dddddd")] {
            let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 160, "d": 120, "h": 120, "inner": false, "t": t, "finger": 9, "lid": false,
                "kerf": 0, "type": "kit", "rows": 2, "cols": cols, "cells": cells })).unwrap();
            let plain = raw_panels(&base);
            assert_eq!(raw_panels(&BoxOptions { stack: Some(false), ..base.clone() }), plain);
            // with a box on top or feet below there is nothing to stack on
            for o in [BoxOptions { stack: Some(true), top: Some("lift".into()), ..base.clone() }, BoxOptions { stack: Some(true), base: Some("feet".into()), ..base.clone() }] {
                assert!(raw_panels(&o).iter().all(|p| p.name != "kitPeg"));
            }
            let ps = raw_panels(&BoxOptions { stack: Some(true), ..base.clone() });
            let pegs: Vec<&Panel> = ps.iter().filter(|p| p.name == "kitPeg").collect();
            assert_eq!(pegs.len(), 2, "{cols}");
            // new rectangular holes: 2 in the top plate (z = h) and 2 in the bottom plate (z = 0), right above each other
            let new_holes = |z: f64| -> Vec<(f64, f64, f64, f64)> {
                let mut v = vec![];
                for (a, b) in plain.iter().zip(&ps) {
                    let at = b.at.unwrap();
                    // a lying plate whose material spans z .. z ± t
                    let zs = [at.o[2], at.o[2] + at.n[2] * t];
                    if at.n[2].abs() < 0.5 || (zs[0].min(zs[1]) - (z - if z > 0.0 { t } else { 0.0 })).abs() > 1e-6 {
                        continue;
                    }
                    let wd = |q: &Pt2| [0, 1].map(|k| at.o[k] + at.u[k] * q.x + at.v[k] * q.y);
                    for hl in b.holes.iter().flatten().filter(|h| !a.holes.iter().flatten().any(|o| o == *h)) {
                        let xs: Vec<f64> = hl.iter().map(|q| wd(q)[0]).collect();
                        let ys: Vec<f64> = hl.iter().map(|q| wd(q)[1]).collect();
                        v.push((xs.iter().cloned().fold(f64::MAX, f64::min), xs.iter().cloned().fold(f64::MIN, f64::max), ys.iter().cloned().fold(f64::MAX, f64::min), ys.iter().cloned().fold(f64::MIN, f64::max)));
                    }
                }
                v.sort_by(|a, b| a.0.total_cmp(&b.0));
                v
            };
            let (top, bot) = (new_holes(120.0), new_holes(0.0));
            assert_eq!(top.len(), 2, "{cols}: {top:?}");
            assert_eq!(top, bot);
            // each peg stands in a top slot, t thick, sticking out t above the box
            for (p, hl) in pegs.iter().zip(&top) {
                let at = p.at.unwrap();
                assert!((at.o[0] - hl.0).abs() < 1e-6 && (hl.1 - hl.0 - t).abs() < 1e-6 && (at.o[1] - hl.2).abs() < 1e-6 && (p.w - (hl.3 - hl.2)).abs() < 1e-6);
                assert!((at.o[2] - (120.0 - t)).abs() < 1e-6 && (p.h - 2.0 * t).abs() < 1e-6);
            }
            // slots stay clear of the wall tabs that were there before
            for (a, b) in plain.iter().zip(&ps) {
                for hl in b.holes.iter().flatten().filter(|h| !a.holes.iter().flatten().any(|o| o == *h)) {
                    let (x0, x1) = hl.iter().fold((f64::MAX, f64::MIN), |(u, v), q| (u.min(q.x), v.max(q.x)));
                    let (y0, y1) = hl.iter().fold((f64::MAX, f64::MIN), |(u, v), q| (u.min(q.y), v.max(q.y)));
                    for o in a.holes.iter().flatten() {
                        let (ox0, ox1) = o.iter().fold((f64::MAX, f64::MIN), |(u, v), q| (u.min(q.x), v.max(q.x)));
                        let (oy0, oy1) = o.iter().fold((f64::MAX, f64::MIN), |(u, v), q| (u.min(q.y), v.max(q.y)));
                        assert!(x1 < ox0 || x0 > ox1 || y1 < oy0 || y0 > oy1, "slot hits a hole");
                    }
                }
            }
        }
    }

    /// keyholes for hanging go into the back plate of the top row, open upwards, and the drawers in front of them get shorter
    #[test]
    fn kit_hangs_on_keyholes_in_the_back() {
        let t = 3.0;
        for (cols, cells) in [(2, "dddd"), (1, "dd"), (3, "dddddd")] {
            let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 160, "d": 120, "h": 120, "inner": false, "t": t, "finger": 9, "lid": false,
                "kerf": 0, "type": "kit", "rows": 2, "cols": cols, "cells": cells })).unwrap();
            let plain = raw_panels(&base);
            assert_eq!(raw_panels(&BoxOptions { hang: Some(0.0), ..base.clone() }), plain);
            let ps = raw_panels(&BoxOptions { hang: Some(8.0), ..base.clone() });
            let back = |ps: &[Panel]| ps.iter().find(|p| p.name == "shelfBack").unwrap().clone();
            let (b0, b1) = (back(&plain), back(&ps));
            let new: Vec<&Vec<Pt2>> = b1.holes.iter().flatten().filter(|h| !b0.holes.iter().flatten().any(|o| o == *h)).collect();
            assert_eq!(new.len(), 2, "{cols} columns");
            let at = b1.at.unwrap();
            let world = |q: &Pt2| [0, 1, 2].map(|k| at.o[k] + at.u[k] * q.x + at.v[k] * q.y);
            for h in &new {
                let zs: Vec<f64> = h.iter().map(|q| world(q)[2]).collect();
                let (zl, zh) = (zs.iter().cloned().fold(f64::MAX, f64::min), zs.iter().cloned().fold(f64::MIN, f64::max));
                // in the top row, below the top plate
                assert!(zl > 60.0 && zh < 120.0 - t, "{zl} {zh}");
                // wide at the bottom (head), narrow at the top (shank)
                let width_at = |z: f64| { let xs: Vec<f64> = h.iter().map(world).filter(|w| (w[2] - z).abs() < 1.5).map(|w| w[0]).collect(); xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min) };
                assert!(width_at(zl + 4.5) > 7.0 && width_at(zh - 2.0) < 5.0, "{} {}", width_at(zl + 4.5), width_at(zh - 2.0));
                // the hole lies in the plate's material and touches no other hole
                assert!(h.iter().all(|q| q.x > 0.0 && q.x < b1.w && q.y > 0.0 && q.y < b1.h));
                for o in b0.holes.iter().flatten() {
                    let (ox0, ox1) = o.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.x), b.max(q.x)));
                    let (oy0, oy1) = o.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.y), b.max(q.y)));
                    assert!(h.iter().all(|q| q.x < ox0 - 1.0 || q.x > ox1 + 1.0 || q.y < oy0 - 1.0 || q.y > oy1 + 1.0), "keyhole hits a slot");
                }
            }
            // drawers right in front of a keyhole are shorter, the others stay
            // depth = size of the drawer bottom along y (front to back)
            let depth = |ps: &[Panel]| -> Vec<f64> { ps.iter().filter(|p| p.name == "drBottom").map(|p| { let a = p.at.unwrap(); if a.u[1].abs() > 0.5 { p.w } else { p.h } }).collect() };
            let (d0, d1) = (depth(&plain), depth(&ps));
            assert!(d0.iter().zip(&d1).all(|(a, b)| (a - b).abs() < 1e-6 || (a - b - HANG_CLEAR).abs() < 0.5), "{d0:?} {d1:?}");
            let shorter = d0.iter().zip(&d1).filter(|(a, b)| (*a - *b) > 1.0).count();
            assert_eq!(shorter, if cols == 1 { 1 } else { 2 }, "{cols}: {d0:?} {d1:?}");
        }
    }

    /// a door with a magnet: a hole near its free edge and a stop right behind it with the matching hole, held by a tab
    /// through the wall beside it; two stops on one column wall sit at different heights
    #[test]
    fn kit_doors_get_magnet_stops() {
        let t = 3.0;
        let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 160, "d": 120, "h": 120, "inner": false, "t": t, "finger": 9, "lid": false,
            "kerf": 0, "type": "kit", "rows": 1, "cols": 2, "cells": "lr" })).unwrap();
        assert!(!raw_panels(&base).iter().any(|p| p.name == "kitStop"));
        let ps = raw_panels(&BoxOptions { magnet: Some(8.0), ..base.clone() });
        let stops: Vec<usize> = (0..ps.len()).filter(|&i| ps[i].name == "kitStop").collect();
        assert_eq!(stops.len(), 2);
        let centre = |pn: &Panel, hl: &Vec<Pt2>| {
            let at = pn.at.as_ref().unwrap();
            let (cx, cy) = (hl.iter().map(|q| q.x).sum::<f64>() / hl.len() as f64, hl.iter().map(|q| q.y).sum::<f64>() / hl.len() as f64);
            [0, 1, 2].map(|k| at.o[k] + at.u[k] * cx + at.v[k] * cy)
        };
        let door_magnets: Vec<V3> = ps.iter().filter(|p| p.name == "kitDoor").flat_map(|p| p.holes.iter().flatten().filter(|h| h.len() == 32 && (h[0].x - h[16].x).abs() < 8.0 + 1e-6).map(move |h| centre(p, h))).collect();
        assert_eq!(door_magnets.len(), 2, "one magnet hole per door");
        let mut heights = vec![];
        for &i in &stops {
            let st = &ps[i];
            let m = centre(st, &st.holes.as_ref().unwrap()[0]);
            // the door's magnet sits right in front of the stop's magnet
            assert!(door_magnets.iter().any(|q| (q[0] - m[0]).abs() < 1e-6 && (q[2] - m[2]).abs() < 1e-6), "stop magnet {m:?} has no partner");
            heights.push(m[2]);
            // the tab is in the wall: its middle belongs only to the stop
            let at = st.at.as_ref().unwrap();
            let q = [0, 1, 2].map(|k| at.o[k] + at.u[k] * t / 2.0 + at.v[k] * st.h / 2.0 + at.n[k] * t / 2.0);
            assert_eq!(owners_at(&ps, q, t), vec![i], "tab of stop {i}");
            // the stop body overlaps nothing (the closed door sits in front of it, the wall beside it)
            for (fx, fy) in [(0.1, 0.1), (0.5, 0.2), (0.9, 0.9), (0.95, 0.5), (0.3, 0.8)] {
                let (x, y) = (t + (st.w - t) * fx, st.h * fy);
                if st.holes.as_ref().unwrap().iter().any(|hl| inside(hl, x, y)) {
                    continue;
                }
                let q = [0, 1, 2].map(|k| at.o[k] + at.u[k] * x + at.v[k] * y + at.n[k] * t / 2.0);
                assert_eq!(owners_at(&ps, q, t), vec![i], "stop {i} at ({x}, {y})");
            }
        }
        assert!((heights[0] - heights[1]).abs() > 8.0, "{heights:?}");
        // a small cell (3 rows in 120 mm) still takes 8 mm magnets beside the finger hole; a tiny one takes none
        let small: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 100, "d": 80, "h": 120, "inner": false, "t": t, "finger": 9, "lid": false,
            "kerf": 0, "type": "kit", "rows": 3, "cols": 2, "cells": "ddddlr", "magnet": 8 })).unwrap();
        assert_eq!(raw_panels(&small).iter().filter(|p| p.name == "kitStop").count(), 2);
        let tiny = raw_panels(&BoxOptions { magnet: Some(20.0), ..small.clone() });
        assert_eq!(tiny.iter().filter(|p| p.name == "kitStop").count(), 0);
        assert!(tiny.iter().filter(|p| p.name == "kitDoor").all(|d| d.holes.as_ref().is_none_or(|h| h.len() == 1)));
    }

    /// drawers of the kit can be split into compartments; the dividers stand inside their drawer and slot into its walls
    #[test]
    fn kit_drawers_get_dividers() {
        let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 160, "d": 120, "h": 100, "inner": false, "t": 3, "finger": 9, "lid": false,
            "kerf": 0, "type": "kit", "rows": 2, "cols": 2, "cells": "dddo" })).unwrap();
        let plain = raw_panels(&base);
        assert!(!plain.iter().any(|p| p.name == "drDiv"));
        // one compartment each way is the same as no setting at all
        assert_eq!(raw_panels(&BoxOptions { drx: Some(1.0), dry: Some(1.0), ..base.clone() }), plain);
        let ps = raw_panels(&BoxOptions { drx: Some(3.0), dry: Some(2.0), ..base.clone() });
        let divs: Vec<&Panel> = ps.iter().filter(|p| p.name == "drDiv").collect();
        // three drawers, each with 2 dividers side by side and 1 from front to back
        assert_eq!(divs.len(), 9);
        let world = |at: &Place, q: &Pt2, s: f64| [0, 1, 2].map(|k| at.o[k] + at.u[k] * q.x + at.v[k] * q.y + at.n[k] * s);
        let bottoms: Vec<&Panel> = ps.iter().filter(|p| p.name == "drBottom").collect();
        assert_eq!(bottoms.len(), 3);
        for d in divs {
            let at = d.at.as_ref().unwrap();
            let pts: Vec<V3> = d.pts.iter().map(|q| world(at, q, 1.5)).collect();
            let inside_one = bottoms.iter().any(|b| {
                let bat = b.at.as_ref().unwrap();
                let corners: Vec<V3> = b.pts.iter().map(|q| world(bat, q, 0.0)).collect();
                let lo = |k: usize| corners.iter().map(|c| c[k]).fold(f64::INFINITY, f64::min);
                let hi = |k: usize| corners.iter().map(|c| c[k]).fold(f64::NEG_INFINITY, f64::max);
                pts.iter().all(|q| q[0] >= lo(0) - 1e-6 && q[0] <= hi(0) + 1e-6 && q[1] >= lo(1) - 1e-6 && q[1] <= hi(1) + 1e-6 && q[2] >= lo(2) + 3.0 - 1e-6)
            });
            assert!(inside_one, "divider {pts:?} is not inside a drawer");
        }
        // the drawer walls got the slots for the divider tabs
        assert!(ps.iter().filter(|p| p.name == "drSide" || p.name == "drEnd").all(|p| p.holes.as_ref().is_some_and(|h| !h.is_empty())));
    }

    /// the cabinet top is also the floor of the top box: every point of its edge strips belongs to exactly one plate
    /// (the top itself, a cabinet wall from below or a top-box wall from above), and each of the three takes part
    #[test]
    fn kit_top_box_shares_one_plate_with_the_cabinet() {
        let (w, d, h) = (120.0, 80.0, 100.0);
        for (top, t, finger) in [("hinge", 3.0, 9.0), ("lift", 3.0, 9.0), ("hinge", 6.0, 6.0), ("lift", 4.0, 30.0)] {
            let o: BoxOptions = serde_json::from_value(serde_json::json!({ "w": w, "d": d, "h": h, "inner": false, "t": t, "finger": finger, "lid": false,
                "kerf": 0, "type": "kit", "rows": 2, "cols": 2, "cells": "lrdo", "top": top, "toph": 40 })).unwrap();
            let ps = raw_panels(&o);
            assert!(!ps.iter().any(|p| p.name == "bottom"), "{top}: the top box has no floor of its own");
            let owners = |q: V3| -> Vec<usize> {
                (0..ps.len())
                    .filter(|&i| {
                        let pn = &ps[i];
                        let Some(at) = &pn.at else { return false };
                        let (x, y, s) = local(at, q);
                        s > 0.0 && s < t && inside(&pn.pts, x, y) && !pn.holes.iter().flatten().any(|hl| inside(hl, x, y))
                    })
                    .collect()
            };
            let z = h - 0.43 * t;
            // (start, direction along the edge, length, direction into the plate)
            let strips: [(V3, V3, f64, V3); 4] = [
                ([0.0, t, z], EY, d - 2.0 * t, EX),
                ([w, t, z], EY, d - 2.0 * t, [-1.0, 0.0, 0.0]),
                ([t, d, z], EX, w - 2.0 * t, [0.0, -1.0, 0.0]),
                ([t, 0.0, z], EX, w - 2.0 * t, EY),
            ];
            let shared = owners([w * 0.3, d * 0.6, z]);
            assert_eq!(shared.len(), 1);
            for (k, (a, dir, len, inw)) in strips.iter().enumerate() {
                let mut seen = std::collections::BTreeSet::new();
                let mut s = 0.0137;
                while s < *len {
                    for depth in [0.31 * t, 0.77 * t] {
                        let q = [0, 1, 2].map(|i| a[i] + dir[i] * s + inw[i] * depth);
                        let own = owners(q);
                        assert_eq!(own.len(), 1, "{top}, edge {k}: {q:?} belongs to {:?}", own.iter().map(|&i| &ps[i].name).collect::<Vec<_>>());
                        seen.insert(own[0]);
                    }
                    s += 0.29;
                }
                assert!(seen.contains(&shared[0]), "{top}, edge {k}: the shared plate reaches the edge");
                // three parts on the walled edges, two on the open front (shared plate and the top box front)
                assert_eq!(seen.len(), if k == 3 { 2 } else { 3 }, "{top}, edge {k}: {:?}", seen.iter().map(|&i| &ps[i].name).collect::<Vec<_>>());
            }
        }
    }

    /// a door turns on two pins that sit in round holes of the plates above and below its cell
    #[test]
    fn kit_doors_have_pin_holes_above_and_below() {
        let o: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 120, "d": 80, "h": 100, "inner": false, "t": 3, "finger": 9, "lid": false, "kerf": 0,
            "type": "kit", "rows": 2, "cols": 2, "cells": "lrdo" })).unwrap();
        let ps = raw_panels(&o);
        let doors: Vec<&Panel> = ps.iter().filter(|p| p.name == "kitDoor").collect();
        assert_eq!(doors.len(), 2);
        let world = |at: &Place, x: f64, y: f64, s: f64| [0, 1, 2].map(|k| at.o[k] + at.u[k] * x + at.v[k] * y + at.n[k] * s);
        // centres of all round holes in shelves and the cabinet top
        let mut centres = vec![];
        for pn in ps.iter().filter(|p| p.name == "shelf" || p.name == "shelfEnd") {
            for hl in pn.holes.iter().flatten().filter(|h| h.len() == 32) {
                let (cx, cy) = (hl.iter().map(|q| q.x).sum::<f64>() / 32.0, hl.iter().map(|q| q.y).sum::<f64>() / 32.0);
                centres.push(world(pn.at.as_ref().unwrap(), cx, cy, 1.5));
            }
        }
        assert_eq!(centres.len(), 4, "{centres:?}");
        for d in doors {
            let at = d.at.as_ref().unwrap();
            // the pin axis: the ears stick out at x = 0 and x = w around y = ye
            let ys: Vec<f64> = d.pts.iter().filter(|q| q.x.abs() < 1e-9).map(|q| q.y).collect();
            let ye = ys.iter().sum::<f64>() / ys.len() as f64;
            for x in [0.0, d.w] {
                let q = world(at, x, ye, 1.5);
                let near = centres.iter().any(|c| (c[0] - q[0]).abs() < 1e-6 && (c[1] - q[1]).abs() < 1e-6 && (c[2] - q[2]).abs() <= 1.5 + 1e-6);
                assert!(near, "pin at {q:?} has no hole");
            }
            // the door stays inside the cabinet front (between y = 0 and the drawers' depth)
            assert!(at.o[1] > 0.0 && at.o[1] < 10.0);
        }
    }

    #[test]
    fn walls_fit_together() {
        let base: BoxOptions = serde_json::from_value(serde_json::json!({ "w": 60, "d": 44, "h": 36, "inner": false, "t": 3, "finger": 8, "lid": true, "kerf": 0, "tool": 0 })).unwrap();
        for (ty, top) in [("closed", true), ("open", false)] {
            let o = BoxOptions { kind: Some(ty.into()), ..base.clone() };
            let (w, d, h) = outer_size(&o);
            let ps: Vec<_> = raw_panels(&o).into_iter().map(|pn| (pn.pts, pn.at.unwrap())).collect();
            let (twice, empty) = shell_check(&ps, o.t, w, d, h, top, 0.5);
            assert!(twice.is_empty() && empty.is_empty(), "{ty}: {} doppelt (z. B. {:?}), {} leer (z. B. {:?})", twice.len(), twice.first(), empty.len(), empty.first());
        }
    }

    #[test]
    fn same_result_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("boxgen-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        let cases = all["cases"].as_array().unwrap();
        assert!(cases.len() >= 100, "only {} boxes", cases.len());
        for (i, c) in cases.iter().enumerate() {
            let o: BoxOptions = serde_json::from_value(c["o"].clone()).unwrap();
            let at = format!("box {i} ({:?})", o.kind);
            same(&digest(&serde_json::to_value(box_panels(&o)).unwrap()), &c["want"], &at);
        }
        for (i, hl) in all["helpers"].as_array().unwrap().iter().enumerate() {
            let o: BoxOptions = serde_json::from_value(hl["o"].clone()).unwrap();
            let (w, d, h) = outer_size(&o);
            let (n, dw, dd, dh) = cabinet_drawer(&o);
            let got = serde_json::json!({ "o": hl["o"], "size": { "W": w, "D": d, "H": h }, "diceMin": dice_min_height(&o), "diceDeg": dice_angle(&o),
                "drawer": { "n": n, "w": dw, "d": dd, "h": dh }, "hole": hinge_hole_d(o.t, o.kerf) });
            same(&got, hl, &format!("helpers {i}"));
        }
        println!("{} boxes made the same as box.ts", cases.len());
    }
}
