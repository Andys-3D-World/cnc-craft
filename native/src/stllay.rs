//! 3D-MODELL IN SCHICHTEN im Probestück – wie src-ui/stllayw.rs: Fenster aus dem 3D-Import (stlwin.rs) mit Materialdicke,
//! Nummern, Anreiß-Linien, Passstiften, kleiner Vorschau und „Aufs Bett“. Gerechnet wird in core/src/meshlayers.rs
//! (unverändert eingebunden). Eingefügt wird nur, gestartet wird nichts. Gemerkt wird in `cnc_craft_stl_layers`
//! (nur trial-settings.json über natstore.rs).
//!
//! Dazu die Bauarten „Fächer“ und „Steck-Gitter“ (Rechnung core/src/meshweave.rs) mit Schlitzen zum Zusammenstecken
//! und einer 3D-Vorschau des fertigen Modells (gens/box3d.rs).
use crate::gens::box3d::{self, Cam, Scene3};
use crate::meshlayers::{self, Layers, Opts, Pt};
use crate::meshweave::{self, Kind, Weave, WOpts};
use crate::polyclip::Multi;
use crate::modelcore::Model;
use crate::stlslice::{self, View};
use crate::texts::Texts;
use crate::theme::{MUTED, TEXT, WARNING};
use crate::{edit, App};
use eframe::egui::{self, pos2, vec2, Color32, Sense, Stroke};
use serde_json::{json, Map, Value};
use std::sync::{mpsc, Arc};

pub const KEY: &str = "cnc_craft_stl_layers";
const MARGIN: f64 = 10.0;
const MM: f64 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub struct LayOpts {
    pub thick: f64,
    pub pin_dia: f64,
    pub numbers: bool,
    pub outline: bool,
    pub pins: bool,
    /// Bauart: "stack" (gestapelt), "radial" (Fächer), "grid" (Steck-Gitter), "curve" (Rippen entlang einer Kurve),
    /// "plaque" (Wandbild: Scheiben auf einer Rückwand), "bands" (Band-Gitter), "fold" (Faltnetz)
    pub kind: String,
    /// Steck-Gitter: Scheiben quer zu X und quer zu Y
    pub grid_x: f64,
    pub grid_y: f64,
    /// Fächer: halbe Scheiben, Ringe, Drehung (Grad)
    pub fan: f64,
    pub rings: f64,
    pub turn: f64,
    /// Spiel im Schlitz (mm)
    pub play: f64,
    /// Steck-Gitter: Drehung um die Hochachse (Grad)
    pub grid_turn: f64,
    /// Fächer: Loch für eine Stange (Durchmesser mm, 0 = keins)
    pub rod: f64,
    /// Schlitztiefe der A-Teile in % der Kreuzung (50 = bis zur Mitte)
    pub depth: f64,
    /// Einführschräge
    pub flare: bool,
    /// Dogbone-Ecken für die Fräse, mit Fräser-Durchmesser
    pub bone: bool,
    pub bone_dia: f64,
    /// Gestapelt als Ringscheiben: nur ein Rand dieser Breite (mm), Boden und Deckel voll
    pub ring: bool,
    pub wall: f64,
    pub solid_ends: bool,
    /// Gestapelt mit Luft dazwischen (mm, 0 = aufeinander): Abstandshalter auf den Passstiften
    pub space: f64,
    /// Passstifte verstecken (Boden und Deckel ohne Loch)
    pub hide_pins: bool,
    /// Platten, die nicht aufs Bett passen, mit Puzzle-Nasen teilen
    pub split: bool,
    /// Kurven-Rippen: Rippen, Rückgrate, Drehung der Kurve (Grad), Kurve flach statt aufrecht
    pub ribs: f64,
    pub spines: f64,
    /// Kurven-Rippen: so viele Äste (Beine …) mit eigenen Rippen
    pub branches: f64,
    /// Kurven-Rippen: selbst gezeichnete Kurve (mm im Modell, Ebene der Kurve); leer = Mittellinie. Wird nicht
    /// gemerkt, sie passt nur zu diesem Modell
    pub hand: Vec<[f64; 2]>,
    pub cturn: f64,
    pub flat: bool,
    /// Wandbild: Scheiben, Drehung (Grad), Rand der Rückwand (mm)
    pub slices: f64,
    pub pturn: f64,
    pub border: f64,
    /// Wandbild: Schlüssellöcher zum Aufhängen, Durchmesser des Schraubenkopfs (mm)
    pub hang: bool,
    pub hang_dia: f64,
    /// Band-Gitter: Ringe quer zu X, quer zu Y, waagerecht; Breite der Bänder (mm)
    pub bx: f64,
    pub by: f64,
    pub bz: f64,
    pub band: f64,
    /// Faltnetz: Flächen höchstens, Breite der Klebelaschen (mm, 0 = keine)
    pub faces: f64,
    pub tab: f64,
}

pub const KINDS: [&str; 7] = ["stack", "radial", "grid", "curve", "plaque", "bands", "fold"];

impl LayOpts {
    /// gemerkte Werte (Zahlen > 0, sonst Startwert)
    pub fn load(old: Option<&Value>) -> Self {
        let pos = |k: &str, d: f64| old.and_then(|o| o.get(k)).and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(d);
        let flag = |k: &str, d: bool| old.and_then(|o| o.get(k)).and_then(Value::as_bool).unwrap_or(d);
        let count = |k: &str, d: f64, lo: f64| pos(k, d).round().clamp(lo, meshweave::MAX_PLATES as f64);
        let any = |k: &str, d: f64| old.and_then(|o| o.get(k)).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d);
        let kind = old.and_then(|o| o.get("kind")).and_then(Value::as_str).filter(|k| KINDS.contains(k)).unwrap_or("stack").to_string();
        LayOpts {
            thick: pos("t", 3.0),
            pin_dia: pos("pin", 3.0),
            numbers: flag("numbers", true),
            outline: flag("outline", true),
            pins: flag("pins", false),
            kind,
            grid_x: count("gx", 5.0, 1.0),
            grid_y: count("gy", 4.0, 1.0),
            fan: count("fan", 8.0, 2.0),
            rings: count("rings", 3.0, 1.0),
            turn: any("turn", 0.0).clamp(-360.0, 360.0),
            play: any("play", 0.1).clamp(0.0, 5.0),
            grid_turn: any("gturn", 0.0).clamp(-360.0, 360.0),
            rod: any("rod", 0.0).clamp(0.0, 50.0),
            depth: any("depth", 50.0).clamp(20.0, 80.0),
            flare: flag("flare", true),
            bone: flag("bone", false),
            bone_dia: pos("boneDia", 3.0).min(20.0),
            ring: flag("ring", false),
            wall: pos("wall", 8.0).min(500.0),
            solid_ends: flag("ends", true),
            space: any("space", 0.0).clamp(0.0, 200.0),
            hide_pins: flag("hidePins", false),
            split: flag("split", true),
            ribs: count("ribs", 12.0, 2.0),
            spines: count("spines", 1.0, 1.0).min(5.0),
            branches: any("branches", 0.0).round().clamp(0.0, 8.0),
            hand: vec![],
            cturn: any("cturn", 0.0).clamp(-360.0, 360.0),
            flat: flag("flat", false),
            hang: flag("hang", false),
            hang_dia: pos("hangDia", 9.0).clamp(4.0, 30.0),
            slices: count("slices", 20.0, 1.0),
            pturn: any("pturn", 0.0).clamp(-360.0, 360.0),
            border: any("border", 10.0).clamp(0.0, 200.0),
            bx: count("bx", 4.0, 1.0),
            by: count("by", 3.0, 1.0),
            bz: any("bz", 0.0).round().clamp(0.0, meshweave::MAX_PLATES as f64),
            band: pos("band", 8.0).min(200.0),
            faces: pos("faces", 150.0).round().clamp(4.0, crate::meshfold::MAX_FACES as f64),
            tab: any("tab", 6.0).clamp(0.0, 30.0),
        }
    }
    pub fn stored_text(&self) -> String {
        let j = crate::picture::jn;
        json!({ "t": j(self.thick), "pin": j(self.pin_dia), "numbers": self.numbers, "outline": self.outline, "pins": self.pins, "kind": self.kind,
            "gx": j(self.grid_x), "gy": j(self.grid_y), "fan": j(self.fan), "rings": j(self.rings), "turn": j(self.turn), "play": j(self.play),
            "gturn": j(self.grid_turn), "rod": j(self.rod), "depth": j(self.depth), "flare": self.flare, "bone": self.bone, "boneDia": j(self.bone_dia),
            "ring": self.ring, "wall": j(self.wall), "ends": self.solid_ends, "space": j(self.space),
            "hidePins": self.hide_pins, "split": self.split, "ribs": j(self.ribs), "spines": j(self.spines), "branches": j(self.branches), "cturn": j(self.cturn), "flat": self.flat, "hang": self.hang, "hangDia": j(self.hang_dia),
            "slices": j(self.slices), "pturn": j(self.pturn), "border": j(self.border),
            "bx": j(self.bx), "by": j(self.by), "bz": j(self.bz), "band": j(self.band),
            "faces": j(self.faces), "tab": j(self.tab) })
        .to_string()
    }
    /// Steckmodell statt gestapelter Schichten?
    pub fn woven(&self) -> Option<Kind> {
        match self.kind.as_str() {
            "radial" => Some(Kind::Radial),
            "grid" => Some(Kind::Grid),
            "curve" => Some(Kind::Curve),
            "plaque" => Some(Kind::Plaque),
            "bands" => Some(Kind::Bands),
            "fold" => Some(Kind::Fold),
            _ => None,
        }
    }
}

/// Nicht alles passt aufs Bett: Geht es auf mehreren Betten („Verschachteln“), oder ist ein Teil allein schon zu groß?
fn bed_note(l: &Layers, bed: [f64; 2], tx: &Texts) -> Option<String> {
    if !l.too_wide && l.h <= bed[1] - MARGIN + 1e-6 {
        return None;
    }
    let size = |s: &meshlayers::Sheet| {
        let b = s.outers.iter().flatten().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
        (b[2] - b[0], b[3] - b[1])
    };
    let sizes: Vec<(f64, f64)> = l.sheets.iter().map(size).collect();
    let num = |v: f64| crate::jsmath::js_num(v);
    Some(match crate::gens::platelist::beds_for(&sizes, bed.map(|v| v - 2.0 * MARGIN)) {
        Some(n) => tx.tv("sw.warn.bed", &[("n", n.max(2).to_string())]),
        None => tx.tv("stl.lay.bed", &[("w", num(bed[0])), ("h", num(bed[1]))]),
    })
}

/// Rechnen: Platten oder Fehler-Text; dazu Info und Warnungen
pub fn compute(m: &Model, vc: &View, scale: f64, o: &LayOpts, bed: [f64; 2], tx: &Texts) -> (Option<Layers>, String, Vec<String>) {
    if o.woven().is_some() {
        let (w, info, warn) = compute_woven(m, vc, scale, o, bed, tx);
        return (w.map(|w| w.layers), info, warn);
    }
    let r = meshlayers::layers(
        &m.welded,
        vc,
        &Opts { thickness: o.thick, scale, bed_w: bed[0], gap: 4.0, margin: MARGIN, numbers: o.numbers, outline: o.outline, pins: o.pins, pin_dia: o.pin_dia,
            wall: if o.ring { o.wall } else { 0.0 }, solid_ends: o.solid_ends, space: o.space,
            bed_h: bed[1], split: o.split, hide_pins: o.hide_pins },
    );
    let num = |v: f64| crate::jsmath::js_num(v);
    match r {
        Ok(l) => {
            let plates = l.sheets.iter().filter(|s| !s.spacer).count();
            let info = tx.tv("stl.lay.info", &[("n", plates.to_string()), ("w", num(l.w.ceil())), ("h", num(l.h.ceil()))]);
            let mut w = vec![];
            w.extend(bed_note(&l, bed, tx));
            if l.open > 0 {
                w.push(tx.t("stl.lay.open"));
            }
            if l.empty > 0 {
                w.push(tx.tv("stl.lay.empty", &[("n", l.empty.to_string())]));
            }
            if l.no_pins {
                if o.space > 0.0 {
                    w.push(tx.tv("stl.lay.noPinsSpace", &[("d", num(l.spacer_dia))]));
                } else {
                    w.push(tx.t(if o.ring { "stl.lay.noPinsRing" } else { "stl.lay.noPins" }));
                }
            }
            if l.overhang {
                w.push(tx.tv("stl.lay.overhang", &[("d", num(l.spacer_dia))]));
            }
            // Abstand: Stangen und Abstandshalter
            let mut info = info;
            if o.space > 0.0 && !l.no_pins {
                let rods = l.sheets.iter().find(|s| !s.spacer).map_or(0, |s| s.pins.len());
                info = format!("{info} · {}", tx.tv(if rods == 1 { "stl.lay.rod1" } else { "stl.lay.rods" }, &[("n", rods.to_string()), ("d", num(o.pin_dia)), ("l", num(l.height.ceil()))]));
                if l.spacers_cut {
                    info = format!("{info} · {}", tx.tv("stl.lay.spacers", &[("n", (l.sheets.len() - plates).to_string()), ("d", num(l.spacer_dia))]));
                } else if let Some((_, z0, z1)) = l.posts.first() {
                    w.push(tx.tv("stl.lay.spacerBuy", &[("n", l.posts.len().to_string()), ("d", num(l.spacer_dia)), ("hole", num(o.pin_dia)), ("h", num(((z1 - z0) * 10.0).round() / 10.0))]));
                }
            }
            if l.no_touch > 0 {
                w.push(tx.tv("stl.lay.noTouch", &[("n", l.no_touch.to_string())]));
            }
            // versteckte Passstifte: kürzer als der Stapel
            if l.pins_hidden {
                let n = l.sheets.iter().map(|s| s.pins.len()).max().unwrap_or(0);
                info = format!("{info} · {}", tx.tv("stl.lay.pinsHidden", &[("n", n.to_string()), ("d", num(o.pin_dia)), ("l", num((l.pin_len * 10.0).round() / 10.0))]));
            }
            if l.split > 0 {
                info = format!("{info} · {}", tx.tv("stl.lay.splitDone", &[("n", l.split.to_string())]));
            }
            let info = if o.ring && l.saved > 0.0 { format!("{info} · {}", tx.tv("stl.lay.saved", &[("p", num((l.saved * 100.0).round()))])) } else { info };
            (Some(l), info, w)
        }
        Err(e) => (None, String::new(), vec![tx.tv(&format!("stl.lay.err.{e}"), &[("n", meshlayers::MAX_LAYERS.to_string())])]),
    }
}

/// Einstellungen für die Steck-Bauarten
fn wopts(o: &LayOpts, scale: f64, bed: [f64; 2]) -> WOpts {
    let kind = o.woven().unwrap_or(Kind::Grid);
    let (a, b) = match kind {
        Kind::Grid => (o.grid_x, o.grid_y),
        Kind::Radial => (o.fan, o.rings),
        Kind::Curve => (o.ribs, o.spines),
        Kind::Plaque => (o.slices, 1.0),
        Kind::Bands => (o.bx, o.by),
        Kind::Fold => (o.faces, 1.0),
    };
    WOpts {
        kind,
        hand: if kind == Kind::Curve { o.hand.clone() } else { vec![] },
        thickness: o.thick,
        scale,
        play: o.play,
        count_a: a as usize,
        count_b: b as usize,
        turn: match kind {
            Kind::Curve => o.cturn,
            Kind::Plaque => o.pturn,
            _ => o.turn,
        },
        grid_turn: o.grid_turn,
        rod: o.rod,
        ratio: o.depth / 100.0,
        flare: o.flare,
        bone_dia: if o.bone { o.bone_dia } else { 0.0 },
        numbers: o.numbers,
        bed_w: bed[0],
        gap: 4.0,
        margin: MARGIN,
        flat: o.flat,
        border: o.border,
        branches: if kind == Kind::Curve { o.branches as usize } else { 0 },
        hang: if kind == Kind::Plaque && o.hang { o.hang_dia } else { 0.0 },
        count_c: if kind == Kind::Bands { o.bz as usize } else { 0 },
        band: if kind == Kind::Fold { o.tab } else { o.band },
    }
}

/// Fächer oder Steck-Gitter rechnen: Teile mit Lage im Modell, Info und Warnungen
pub fn compute_woven(m: &Model, vc: &View, scale: f64, o: &LayOpts, bed: [f64; 2], tx: &Texts) -> (Option<Weave>, String, Vec<String>) {
    let wo = wopts(o, scale, bed);
    let kind = wo.kind;
    let num = |v: f64| crate::jsmath::js_num(v);
    match meshweave::weave(&m.welded, vc, &wo) {
        Ok(r) => {
            let l = &r.layers;
            let info = if kind == Kind::Fold {
                tx.tv("stl.lay.infoF", &[("n", l.sheets.len().to_string()), ("f", r.faces.to_string()), ("s", r.slots.to_string()), ("w", num(l.w.ceil())), ("h", num(l.h.ceil()))])
            } else {
                tx.tv("stl.lay.infoW", &[("n", l.sheets.len().to_string()), ("s", r.slots.to_string()), ("w", num(l.w.ceil())), ("h", num(l.h.ceil()))])
            };
            let mut w = vec![];
            w.extend(bed_note(&l, bed, tx));
            if l.open > 0 {
                w.push(tx.t("stl.lay.open"));
            }
            if r.loose > 0 {
                let k = if kind == Kind::Plaque { "stl.lay.noTeeth" } else { "stl.lay.loose" };
                w.push(tx.tv(k, &[("n", r.loose.to_string())]));
            }
            if !r.loose_parts.is_empty() {
                w.push(tx.tv("stl.lay.loneParts", &[("list", r.loose_parts.join(", "))]));
            }
            // der Bausatz zerfällt: die Teile aller Blöcke außer dem größten
            if !r.apart.is_empty() {
                let list: Vec<String> = r.apart.iter().map(|b| b.join(", ")).collect();
                w.push(tx.tv("stl.lay.apart", &[("n", (list.len() + 1).to_string()), ("list", list.join(" / "))]));
            }
            if let Some(f) = r.finger.filter(|f| *f < o.thick) {
                w.push(tx.tv("stl.lay.thinFinger", &[("w", crate::jsmath::to_fixed(f, 1))]));
            }
            if r.weak > 0 {
                let k = if kind == Kind::Fold { "stl.lay.noTab" } else { "stl.lay.weak" };
                w.push(tx.tv(k, &[("n", r.weak.to_string())]));
            }
            if r.clash > 0 {
                w.push(tx.tv("stl.lay.clash", &[("n", r.clash.to_string())]));
            }
            if o.bone && o.bone_dia > o.thick + o.play {
                w.push(tx.t("stl.lay.boneWide"));
            }
            (Some(r), info, w)
        }
        Err(e) => (None, String::new(), vec![tx.tv(&format!("stl.lay.err.{e}"), &[("n", meshweave::MAX_PLATES.to_string())])]),
    }
}

/// so viele Umriss-Punkte zeigt die 3D-Vorschau höchstens (sonst wird der Speicher der Grafikkarte zu klein)
const SCENE_POINTS: usize = 40_000;

/// Umrisse für die Vorschau vereinfachen, bis alle zusammen unter `limit` Punkten bleiben
fn lighten(plates: &mut [(Vec<Pt>, Vec<Vec<Pt>>, f64)], limit: usize) {
    let total = |ps: &[(Vec<Pt>, Vec<Vec<Pt>>, f64)]| ps.iter().map(|(o, h, _)| o.len() + h.iter().map(Vec::len).sum::<usize>()).sum::<usize>();
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in plates.iter().flat_map(|p| p.0.iter()) {
        lo = [lo[0].min(q[0]), lo[1].min(q[1])];
        hi = [hi[0].max(q[0]), hi[1].max(q[1])];
    }
    let mut tol = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / 1000.0).max(0.01);
    let simp = |r: &[Pt], tol: f64| -> Vec<Pt> {
        let q: Vec<crate::importplt::Pt> = r.iter().map(|p| crate::importplt::Pt { x: p[0], y: p[1] }).collect();
        crate::imagetrace::simplify_closed(&q, tol).iter().map(|p| [p.x, p.y]).collect()
    };
    while total(plates) > limit && tol.is_finite() {
        for (o, h, _) in plates.iter_mut() {
            *o = simp(o, tol);
            for r in h.iter_mut() {
                *r = simp(r, tol);
            }
            h.retain(|r| r.len() >= 3);
        }
        tol *= 2.0;
    }
}

/// 3D-Vorschau der gestapelten Platten: jede Platte auf ihrer Höhe, dazu die Säulen aus Abstandshaltern
pub fn scene_stack(l: &Layers, thick: f64, pin_dia: f64, explode: f64) -> Scene3 {
    let pt = |q: &Pt| json!({ "x": q[0], "y": q[1] });
    let flat = |z: f64| json!({ "o": [0.0, 0.0, z], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] });
    // Platten in Modell-Lage: Umriss, Löcher (mit Passstift-Löchern), Höhe
    let mut plates: Vec<(Vec<Pt>, Vec<Vec<Pt>>, f64)> = vec![];
    for s in l.sheets.iter().filter(|s| !s.spacer) {
        let back = |q: &Pt| [q[0] - s.shift[0], q[1] - s.shift[1]];
        let pins: Vec<Vec<Pt>> = s.pins.iter().map(|c| circle(back(c), pin_dia / 2.0)).collect();
        for outer in &s.outers {
            let outer: Vec<Pt> = outer.iter().map(back).collect();
            let holes: Vec<Vec<Pt>> = s
                .holes
                .iter()
                .map(|h| h.iter().map(back).collect::<Vec<Pt>>())
                .chain(pins.iter().cloned())
                .filter(|h| h.first().is_some_and(|q| crate::polyoffset::point_in_poly(q[0], q[1], &outer)))
                .collect();
            plates.push((outer, holes, s.z));
        }
    }
    let r = l.spacer_dia / 2.0;
    for (c, z0, z1) in &l.posts {
        let h = z1 - z0;
        let k = ((h / thick) - 0.05).ceil().max(1.0) as usize;
        for j in 0..k {
            // Säule aus Scheiben der Materialdicke; die letzte schließt bündig unter der nächsten Platte ab
            let z = (z0 + j as f64 * thick).min(z1 - thick);
            plates.push((circle(*c, r), vec![circle(*c, pin_dia / 2.0)], z));
        }
    }
    lighten(&mut plates, SCENE_POINTS);
    let panels: Vec<Value> = plates
        .iter()
        .filter(|(o, _, _)| o.len() >= 3)
        .map(|(o, h, z)| json!({ "pts": o.iter().map(pt).collect::<Vec<_>>(), "holes": h.iter().map(|r| r.iter().map(pt).collect::<Vec<_>>()).collect::<Vec<_>>(), "at": flat(*z) }))
        .collect();
    Scene3::new(&Value::Array(panels), thick, explode)
}

/// Ober- und Unterseite eines Teils in Feldern: je Stück seine Ringe
type Pieces = Vec<Vec<Vec<[f64; 2]>>>;

/// Ober- und Unterseite je Teil feldweise zerlegen. Das dauert, hängt aber nicht vom Auseinanderziehen ab
pub fn pieces_of(r: &Weave) -> Vec<Pieces> {
    crate::par::each(r.parts.len(), |i| {
        let p = &r.parts[i];
        p.cells.iter().filter_map(|c| crate::polyclip::run(crate::polyclip::Op::Intersection, &[vec![p.rings.clone()], vec![c.clone()]]).ok()).flatten().collect()
    })
}

/// 3D-Vorschau: jedes Teil an seinem Platz im Modell (Platten wie in gens/box3d.rs); `pieces` aus `pieces_of`
pub fn scene_of(r: &Weave, pieces: &[Pieces], thick: f64, explode: f64, step: usize) -> Scene3 {
    let pt = |q: &[f64; 2]| json!({ "x": q[0], "y": q[1] });
    let panel = |rings: &[Vec<[f64; 2]>], at: &meshweave::Place, only: &str, pivot: [f64; 2]| {
        let mut it = rings.iter();
        let outer: Vec<Value> = it.next().map(|r| r.iter().map(pt).collect()).unwrap_or_default();
        let holes: Vec<Vec<Value>> = it.map(|r| r.iter().map(pt).collect()).collect();
        json!({ "pts": outer, "holes": holes, "at": { "o": at.o, "u": at.u, "v": at.v, "n": at.n }, "only": only, "pivot": pt(&pivot) })
    };
    let mut panels: Vec<Value> = vec![];
    // Zusammenbau Schritt für Schritt: nur die ersten `step` Teile in der Reihenfolge des Zusammenbaus
    let shown: Vec<usize> = if step >= r.parts.len() { (0..r.parts.len()).collect() } else { r.order.iter().take(step).copied().collect() };
    for i in shown {
        let Some(p) = r.parts.get(i) else { continue };
        let Some(outer) = p.rings.first().filter(|o| !o.is_empty()) else { continue };
        let pivot = outer.iter().fold([0.0, 0.0], |s, q| [s[0] + q[0], s[1] + q[1]]).map(|v| v / outer.len() as f64);
        panels.push(panel(&p.rings, &p.at, "edges", pivot));
        // Ober- und Unterseite feldweise; geht das Zerlegen schief, die ganze Fläche
        let pieces: &[_] = pieces.get(i).map_or(&[], Vec::as_slice);
        if pieces.is_empty() {
            panels.push(panel(&p.rings, &p.at, "faces", pivot));
        }
        for q in pieces {
            panels.push(panel(q, &p.at, "faces", pivot));
        }
    }
    Scene3::new(&Value::Array(panels), thick, explode)
}

fn circle(c: Pt, r: f64) -> Vec<Pt> {
    (0..36)
        .map(|i| {
            let a = i as f64 * std::f64::consts::TAU / 36.0;
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
        .collect()
}

/// Laser-Ebene „Anreißen“ holen oder anlegen, vor der Schneid-Ebene (ensureLayerBefore in src/laserLayers.ts; ohne Zeitstempel)
pub fn ensure_layer_before(list: &mut Vec<Value>, id: &str, data: &Map<String, Value>, before: Option<&str>) -> String {
    let name = data.get("name").and_then(Value::as_str).unwrap_or("");
    let pos = list.iter().position(|l| l.get("id").and_then(Value::as_str) == Some(id)).or_else(|| list.iter().position(|l| l.get("name").and_then(Value::as_str) == Some(name)));
    let from = match pos {
        None => {
            let used = |c: &str| list.iter().any(|l| l.get("color").and_then(Value::as_str) == Some(c));
            let color = data
                .get("color")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map(String::from)
                .or_else(|| crate::project::LAYER_COLORS.iter().find(|c| !used(c)).map(|c| c.to_string()))
                .unwrap_or_else(|| crate::project::LAYER_COLORS[3].to_string());
            let mut m = data.clone();
            m.insert("mode".into(), json!("line"));
            m.insert("color".into(), json!(color));
            m.insert("id".into(), json!(id));
            list.push(crate::layercuts::laser_sanitize(&Value::Object(m)));
            list.len() - 1
        }
        Some(i) => {
            if list[i].get("mode").and_then(Value::as_str) != Some("line") {
                let mut m = list[i].as_object().cloned().unwrap_or_default();
                m.insert("mode".into(), json!("line"));
                list[i] = crate::layercuts::laser_sanitize(&Value::Object(m));
            }
            i
        }
    };
    let out = list[from].get("id").and_then(Value::as_str).unwrap_or("").to_string();
    if let Some(to) = before.and_then(|b| list.iter().position(|x| x.get("id").and_then(Value::as_str) == Some(b))) {
        if from > to {
            let l = list.remove(from);
            list.insert(to, l);
        }
    }
    out
}

/// Formen in die Zeichnung: je Platte eine Gruppe – Anreißen zuerst, dann Löcher, Umriss zuletzt (insert in stllayw.rs).
/// mode = Maschinenart des Bettes, cut/mark = Laser-Ebenen
pub fn shapes_of(l: &Layers, thick: f64, pin_dia: f64, mode: &str, cut: Option<&str>, mark: Option<&str>, file: &str, seed: &mut u64) -> Vec<Value> {
    let plasma = mode == "plasma";
    let px = |p: &[Pt]| -> Vec<crate::shapes::Pt> { p.iter().map(|q| crate::shapes::Pt { x: q[0] * MM, y: q[1] * MM }).collect() };
    let mut made = vec![];
    for s in &l.sheets {
        let gid = format!("sheet-{}", edit::new_id(seed));
        let with = |mut sh: Value, id: Option<&str>, depth: f64, score: bool| {
            sh["groupId"] = json!(gid);
            sh["source"] = json!(file);
            sh["millingDepth"] = crate::picture::jn(depth);
            if let Some(id) = id.filter(|i| !i.is_empty()) {
                sh["laserLayerId"] = json!(id);
            }
            if score {
                sh["isScore"] = json!(true);
            }
            sh
        };
        if !plasma {
            for p in s.marks.iter().chain(&s.number) {
                let sh = edit::polyline(seed, &px(p), false, "on-line");
                made.push(with(sh, mark, -thick.min(0.3), true));
            }
        }
        for p in &s.holes {
            let sh = edit::polyline(seed, &px(p), true, "inside");
            made.push(with(sh, cut, -thick, false));
        }
        for p in &s.pins {
            let sh = edit::polyline(seed, &px(&circle(*p, pin_dia / 2.0)), true, "inside");
            made.push(with(sh, cut, -thick, false));
        }
        for p in &s.outers {
            let sh = edit::polyline(seed, &px(p), true, "outside");
            made.push(with(sh, cut, -thick, false));
        }
    }
    made
}

/// Platten, Texte und (Steckmodell) die Teile im Raum zu einem Satz Einstellungen
#[derive(Default)]
pub struct Made {
    res: Option<Layers>,
    woven: Option<Weave>,
    pieces: Vec<Pieces>,
    info: String,
    warn: Vec<String>,
}
impl Made {
    /// es gibt etwas, das aufs Bett kann
    fn any(&self) -> bool {
        self.res.as_ref().is_some_and(|l| !l.sheets.is_empty())
    }
}
struct Answer {
    made: Arc<Made>,
    scene: Option<Scene3>,
    mesh: Option<Arc<crate::mesh3d::GpuMesh>>,
}
/// Was der Faden zum Rechnen braucht. `made` = nur die Ansicht neu bauen (auseinanderziehen, Zusammenbau)
struct Ask {
    model: Arc<Model>,
    view: Arc<View>,
    scale: f64,
    o: LayOpts,
    bed: [f64; 2],
    lang: String,
    explode: f64,
    step: usize,
    made: Option<Arc<Made>>,
}
impl Ask {
    fn run(self) -> Answer {
        let o = &self.o;
        let made = self.made.unwrap_or_else(|| {
            let tx = Texts::new(&self.lang);
            Arc::new(if o.woven().is_some() {
                let (woven, info, warn) = compute_woven(&self.model, &self.view, self.scale, o, self.bed, &tx);
                Made { res: woven.as_ref().map(|r| r.layers.clone()), pieces: woven.as_ref().map(pieces_of).unwrap_or_default(), woven, info, warn }
            } else {
                let (res, info, warn) = compute(&self.model, &self.view, self.scale, o, self.bed, &tx);
                Made { res, info, warn, ..Default::default() }
            })
        });
        let scene = match (&made.woven, &made.res) {
            (Some(r), _) => Some(scene_of(r, &made.pieces, o.thick, self.explode, self.step)),
            (None, Some(l)) => Some(scene_stack(l, o.thick, o.pin_dia, self.explode)),
            _ => None,
        };
        let face = box3d::fill_of(false, 1.0);
        let mesh = scene.as_ref().filter(|_| crate::mesh3d::ready()).map(|s| Arc::new(s.gpu_mesh(crate::mesh3d::new_id(), None, face, box3d::fill_of(true, 0.3), face, face)));
        Answer { made, scene, mesh }
    }
}

/// Nummer der Ansicht auf der Grafikkarte; ihre Bilder werden mit dem Fenster frei
struct Gid(u64);
impl Drop for Gid {
    fn drop(&mut self) {
        crate::mesh3d::forget(self.0);
    }
}

pub struct LayWin {
    model: Arc<Model>,
    view: Arc<View>,
    scale: f64,
    o: LayOpts,
    /// letztes fertiges Ergebnis; bleibt stehen, bis das nächste da ist
    made: Arc<Made>,
    /// 3D-Vorschau statt der Teile auf dem Bett, dazu ihr Netz für die Grafikkarte
    scene: Option<Scene3>,
    mesh: Option<Arc<crate::mesh3d::GpuMesh>>,
    gid: Gid,
    /// rechnet gerade (seit wann), und was danach noch ansteht: Some(true) = neu schneiden, Some(false) = nur die Ansicht
    run: Option<(std::time::Instant, mpsc::Receiver<Answer>)>,
    next: Option<bool>,
    /// „Aufs Bett“ gedrückt, während noch gerechnet wurde
    place: bool,
    show3d: bool,
    explode: f64,
    /// Zusammenbau: so viele Teile zeigen (usize::MAX = alle)
    step: usize,
    cam: Cam,
    /// Kurve zeichnen: Schnitt des Modells (Drehung, flach) und der gezogene Punkt
    drawn: Option<((f64, bool), Multi)>,
    drag_pt: Option<usize>,
}

/// höchstens n Punkte einer Linie, gleichmäßig nach der Länge verteilt (Anfang und Ende bleiben)
fn thin(line: &[[f64; 2]], n: usize) -> Vec<[f64; 2]> {
    if line.len() <= n || n < 2 {
        return line.to_vec();
    }
    let mut acc = vec![0.0];
    for w in line.windows(2) {
        acc.push(acc[acc.len() - 1] + (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]));
    }
    let total = acc[acc.len() - 1];
    let mut out = vec![];
    let mut j = 0;
    for k in 0..n {
        let s = total * k as f64 / (n - 1) as f64;
        while j + 2 < line.len() && acc[j + 1] < s {
            j += 1;
        }
        let f = if acc[j + 1] > acc[j] { ((s - acc[j]) / (acc[j + 1] - acc[j])).clamp(0.0, 1.0) } else { 0.0 };
        out.push([line[j][0] + (line[j + 1][0] - line[j][0]) * f, line[j][1] + (line[j + 1][1] - line[j][1]) * f]);
    }
    out
}

/// Zeichenfläche für die Kurve: Schnitt des Modells, gerechnete Mittellinie (grau) und die eigene Kurve mit Punkten.
/// Klick setzt einen Punkt ans Ende, Punkte lassen sich ziehen, Rechtsklick nimmt den letzten weg. Antwort: neu rechnen
fn draw_curve(ui: &mut egui::Ui, area: &Multi, auto: &[[f64; 2]], hand: &mut Vec<[f64; 2]>, drag: &mut Option<usize>) -> bool {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in area.iter().flatten().flatten().chain(hand.iter()) {
        for i in 0..2 {
            lo[i] = lo[i].min(q[i]);
            hi[i] = hi[i].max(q[i]);
        }
    }
    let w = ui.available_width().max(160.0);
    let (resp, painter) = ui.allocate_painter(egui::vec2(w, (w * 0.55).clamp(120.0, 260.0)), egui::Sense::click_and_drag());
    let r = resp.rect;
    painter.rect_filled(r, 4.0, ui.visuals().extreme_bg_color);
    if !(lo[0].is_finite() && hi[0] > lo[0] && hi[1] > lo[1]) {
        return false;
    }
    let pad = 12.0;
    let k = ((r.width() - 2.0 * pad) as f64 / (hi[0] - lo[0])).min((r.height() - 2.0 * pad) as f64 / (hi[1] - lo[1]));
    let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
    let mid = r.center();
    let to = |q: [f64; 2]| egui::pos2(mid.x + ((q[0] - cx) * k) as f32, mid.y - ((q[1] - cy) * k) as f32);
    let back = |p: egui::Pos2| [cx + (p.x - mid.x) as f64 / k, cy - (p.y - mid.y) as f64 / k];
    let edge = egui::Stroke::new(1.0, ui.visuals().text_color());
    for ring in area.iter().flatten() {
        let mut pts: Vec<egui::Pos2> = ring.iter().map(|q| to(*q)).collect();
        if let Some(f) = pts.first().copied() {
            pts.push(f);
        }
        painter.add(egui::Shape::line(pts, edge));
    }
    if auto.len() >= 2 {
        let pts: Vec<egui::Pos2> = auto.iter().map(|q| to(*q)).collect();
        painter.extend(egui::Shape::dashed_line(&pts, egui::Stroke::new(1.5, MUTED), 6.0, 4.0));
    }
    let accent = ui.visuals().selection.bg_fill;
    if hand.len() >= 2 {
        painter.add(egui::Shape::line(hand.iter().map(|q| to(*q)).collect(), egui::Stroke::new(2.0, accent)));
    }
    let near = |hand: &[[f64; 2]], p: egui::Pos2| hand.iter().position(|q| to(*q).distance(p) < 8.0);
    let mut changed = false;
    if resp.drag_started() {
        // Ziehen beginnt erst nach ein paar Pixeln: dort suchen, wo gedrückt wurde
        *drag = ui.input(|i| i.pointer.press_origin()).and_then(|p| near(hand, p));
    }
    if let (Some(i), Some(p)) = (*drag, resp.interact_pointer_pos()) {
        if resp.dragged() && i < hand.len() {
            hand[i] = back(p.clamp(r.min, r.max));
        }
    }
    if resp.drag_stopped() && drag.take().is_some() {
        changed = true;
    }
    if resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            if near(hand, p).is_none() {
                hand.push(back(p));
                changed = true;
            }
        }
    }
    if resp.secondary_clicked() && hand.pop().is_some() {
        changed = true;
    }
    for (i, q) in hand.iter().enumerate() {
        let c = if i == 0 { egui::Color32::from_rgb(80, 180, 90) } else { accent };
        painter.circle(to(*q), 4.5, c, egui::Stroke::new(1.0, ui.visuals().text_color()));
    }
    if let Some(p) = resp.hover_pos() {
        ui.ctx().set_cursor_icon(if near(hand, p).is_some() || drag.is_some() { egui::CursorIcon::Grab } else { egui::CursorIcon::Crosshair });
    }
    changed
}

impl App {
    /// aus dem Import-Fenster: Blickrichtung und Maßstab
    pub(crate) fn open_layers(&mut self, m: Arc<Model>, view: &str, scale: f64) {
        let vc = match stlslice::view_coords(&m.welded, view) {
            Ok(v) => v,
            Err(e) => return self.log(self.tx.tv("stl.loadError", &[("e", e)])),
        };
        let stored = crate::settings::Settings::load().json(KEY);
        let mut o = LayOpts::load(stored.as_ref());
        // Dogbone-Ecken: ohne gemerkten Wert an, wenn das Bett eine Fräse ist
        if stored.as_ref().and_then(|v| v.get("bone")).is_none() {
            o.bone = self.project.bed_mode(self.project.active) == "mill";
        }
        let w = LayWin { model: m, view: Arc::new(vc), scale, o, made: Default::default(), scene: None, mesh: None, gid: Gid(crate::mesh3d::new_id()), run: None, next: Some(true), place: false, show3d: true, explode: 0.0, step: usize::MAX, cam: Cam::default(), drawn: None, drag_pt: None };
        self.st.models.lay = Some(w);
    }

    /// nur zum Ansehen ohne Maus (pagelook.rs): das Fenster mit dem STL aus CNC_NATIVE_MODEL öffnen
    pub(crate) fn look_layers(&mut self) {
        let Some(b) = std::env::var_os("CNC_NATIVE_MODEL").and_then(|p| std::fs::read(p).ok()) else { return };
        if let Ok((m, _)) = crate::modelcore::read(&self.tx, "model.stl", &b) {
            self.open_layers(Arc::new(m), "top", 1.0);
        }
    }

    /// Rechnen lassen, was ansteht, und fertige Antworten übernehmen: immer nur ein Faden, danach gelten die neuesten Werte
    fn layers_run(&self, ctx: &egui::Context, w: &mut LayWin) {
        if let Some((_, rx)) = &w.run {
            match rx.try_recv() {
                Ok(a) => {
                    (w.made, w.scene, w.mesh, w.run) = (a.made, a.scene, a.mesh, None);
                }
                Err(mpsc::TryRecvError::Empty) => return,
                // der Faden ist ohne Antwort weg: nichts vorzeigen, was nicht zu den Einstellungen passt
                Err(mpsc::TryRecvError::Disconnected) => {
                    (w.made, w.scene, w.mesh, w.run) = (Default::default(), None, None, None);
                }
            }
        }
        let Some(cut) = w.next.take() else { return };
        let ask = Ask { model: w.model.clone(), view: w.view.clone(), scale: w.scale, o: w.o.clone(), bed: self.project.bed, lang: self.tx.lang.clone(), explode: w.explode, step: w.step, made: (!cut).then(|| w.made.clone()) };
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(ask.run());
            ctx.request_repaint();
        });
        w.run = Some((std::time::Instant::now(), rx));
    }

    pub(crate) fn layers_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.st.models.lay.take() else { return };
        self.layers_run(ctx, &mut w);
        let tx = &self.tx;
        let mut open = true;
        let (mut place, mut close, mut changed, mut rescene) = (false, false, false, false);
        crate::theme::window(crate::imgwin::no_icons(&tx.t("stl.lay.title"))).id(egui::Id::unique("stl-layers-win")).open(&mut open).collapsible(false).default_width(800.0).show(ctx, |ui| {
            if w.o.woven().is_none() {
                ui.label(egui::RichText::new(tx.t("stl.lay.hint")).color(MUTED).small());
            }
            ui.label(egui::RichText::new(tx.t("stl.lay.kind")).color(MUTED).small());
            let items: Vec<(String, bool)> = KINDS.iter().map(|k| (tx.t(&format!("stl.lay.kind.{k}")), w.o.kind == *k)).collect();
            if let Some(i) = crate::pagelook::segmented(ui, &items) {
                if w.o.kind != KINDS[i] {
                    w.o.kind = KINDS[i].to_string();
                    changed = true;
                }
            }
            ui.add_space(4.0);
            ui.horizontal_top(|ui| {
                crate::theme::column(ui, 300.0, crate::theme::tall(ctx, 560.0, 90.0), |ui| {
                    let ch = std::cell::Cell::new(false);
                    let num = |ui: &mut egui::Ui, v: &mut f64, label: &str| {
                        if let Some(n) = crate::reliefwin::num_row(ui, &tx.t(label), "", *v, 0.1, "mm") {
                            if n.is_finite() && n > 0.0 {
                                *v = n;
                                ch.set(true);
                            }
                        }
                    };
                    ui.label(egui::RichText::new(tx.t(&format!("stl.lay.kindTip.{}", w.o.kind))).color(MUTED).small());
                    ui.add_space(4.0);
                    num(ui, &mut w.o.thick, "stl.lay.thick");
                    // ganze Zahl in Grenzen
                    let count = |ui: &mut egui::Ui, v: &mut f64, label: &str, lo: f64| {
                        if let Some(n) = crate::reliefwin::num_row(ui, &tx.t(label), "", *v, 1.0, "") {
                            let n = n.round().clamp(lo, meshweave::MAX_PLATES as f64);
                            if n.is_finite() && n != *v {
                                *v = n;
                                ch.set(true);
                            }
                        }
                    };
                    match w.o.woven() {
                        None => {
                            if crate::controls::check(ui, &mut w.o.ring, tx.t("stl.lay.ring")).on_hover_text(tx.t("stl.lay.ringTip")).changed() {
                                changed = true;
                            }
                            if w.o.ring {
                                num(ui, &mut w.o.wall, "stl.lay.wall");
                                if crate::controls::check(ui, &mut w.o.solid_ends, tx.t("stl.lay.ends")).on_hover_text(tx.t("stl.lay.endsTip")).changed() {
                                    changed = true;
                                }
                            }
                            if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.space"), &tx.t("stl.lay.spaceTip"), w.o.space, 0.5, "mm") {
                                if n.is_finite() {
                                    w.o.space = n.clamp(0.0, 200.0);
                                    ch.set(true);
                                }
                            }
                            for (v, k) in [(&mut w.o.numbers, "stl.lay.numbers"), (&mut w.o.outline, "stl.lay.outline"), (&mut w.o.pins, "stl.lay.pins")] {
                                // mit Abstand tragen die Passstifte das Modell: immer an
                                if k == "stl.lay.pins" && w.o.space > 0.0 {
                                    ui.add_enabled(false, crate::controls::Check::new(&mut true, tx.t(k))).on_disabled_hover_text(tx.t("stl.lay.pinsSpace"));
                                    continue;
                                }
                                if crate::controls::check(ui, v, tx.t(k)).changed() {
                                    changed = true;
                                }
                            }
                            if w.o.pins || w.o.space > 0.0 {
                                num(ui, &mut w.o.pin_dia, "stl.lay.pinDia");
                            }
                            // versteckt geht nur aufeinander geklebt (mit Abstand tragen die Stangen das Modell)
                            if w.o.pins && w.o.space == 0.0 && crate::controls::check(ui, &mut w.o.hide_pins, tx.t("stl.lay.hidePins")).on_hover_text(tx.t("stl.lay.hidePinsTip")).changed() {
                                changed = true;
                            }
                            if crate::controls::check(ui, &mut w.o.split, tx.t("stl.lay.split")).on_hover_text(tx.t("stl.lay.splitTip")).changed() {
                                changed = true;
                            }
                        }
                        Some(k) => {
                            match k {
                                Kind::Grid => {
                                    count(ui, &mut w.o.grid_x, "stl.lay.gridX", 1.0);
                                    count(ui, &mut w.o.grid_y, "stl.lay.gridY", 1.0);
                                    if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.gridTurn"), "", w.o.grid_turn, 1.0, "°") {
                                        if n.is_finite() {
                                            w.o.grid_turn = n.clamp(-360.0, 360.0);
                                            ch.set(true);
                                        }
                                    }
                                }
                                Kind::Fold => {
                                    if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.faces"), &tx.t("stl.lay.facesTip"), w.o.faces, 10.0, "") {
                                        let n = n.round().clamp(4.0, crate::meshfold::MAX_FACES as f64);
                                        if n.is_finite() && n != w.o.faces {
                                            w.o.faces = n;
                                            ch.set(true);
                                        }
                                    }
                                    if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.tab"), &tx.t("stl.lay.tabTip"), w.o.tab, 0.5, "mm") {
                                        if n.is_finite() {
                                            w.o.tab = n.clamp(0.0, 30.0);
                                            ch.set(true);
                                        }
                                    }
                                }
                                Kind::Bands => {
                                    count(ui, &mut w.o.bx, "stl.lay.bandsX", 1.0);
                                    count(ui, &mut w.o.by, "stl.lay.bandsY", 1.0);
                                    if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.bandsZ"), &tx.t("stl.lay.bandsZTip"), w.o.bz, 1.0, "") {
                                        let n = n.round().clamp(0.0, meshweave::MAX_PLATES as f64);
                                        if n.is_finite() && n != w.o.bz {
                                            w.o.bz = n;
                                            ch.set(true);
                                        }
                                    }
                                    num(ui, &mut w.o.band, "stl.lay.band");
                                    if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.gridTurn"), "", w.o.grid_turn, 1.0, "°") {
                                        if n.is_finite() {
                                            w.o.grid_turn = n.clamp(-360.0, 360.0);
                                            ch.set(true);
                                        }
                                    }
                                }
                                Kind::Plaque => {
                                    count(ui, &mut w.o.slices, "stl.lay.slices", 1.0);
                                    if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.pturn"), "", w.o.pturn, 1.0, "°") {
                                        if n.is_finite() {
                                            w.o.pturn = n.clamp(-360.0, 360.0);
                                            ch.set(true);
                                        }
                                    }
                                    if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.border"), "", w.o.border, 1.0, "mm") {
                                        if n.is_finite() {
                                            w.o.border = n.clamp(0.0, 200.0);
                                            ch.set(true);
                                        }
                                    }
                                    if crate::controls::check(ui, &mut w.o.hang, tx.t("stl.lay.hang")).on_hover_text(tx.t("stl.lay.hangTip")).changed() {
                                        ch.set(true);
                                    }
                                    if w.o.hang {
                                        if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.hangDia"), &tx.t("stl.lay.hangDiaTip"), w.o.hang_dia, 0.5, "mm") {
                                            if n.is_finite() {
                                                w.o.hang_dia = n.clamp(4.0, 30.0);
                                                ch.set(true);
                                            }
                                        }
                                    }
                                }
                                Kind::Curve => {
                                    count(ui, &mut w.o.ribs, "stl.lay.ribs", 2.0);
                                    count(ui, &mut w.o.spines, "stl.lay.spines", 1.0);
                                    w.o.spines = w.o.spines.min(5.0);
                                    if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.branches"), &tx.t("stl.lay.branchesTip"), w.o.branches, 1.0, "") {
                                        let n = n.round().clamp(0.0, 8.0);
                                        if n.is_finite() && n != w.o.branches {
                                            w.o.branches = n;
                                            ch.set(true);
                                        }
                                    }
                                    if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.cturn"), &tx.t("stl.lay.cturnTip"), w.o.cturn, 1.0, "°") {
                                        if n.is_finite() {
                                            w.o.cturn = n.clamp(-360.0, 360.0);
                                            ch.set(true);
                                        }
                                    }
                                    if crate::controls::check(ui, &mut w.o.flat, tx.t("stl.lay.flat")).on_hover_text(tx.t("stl.lay.flatTip")).changed() {
                                        ch.set(true);
                                    }
                                    egui::CollapsingHeader::new(tx.t("stl.lay.draw")).id_salt("lay_draw").default_open(!w.o.hand.is_empty()).show(ui, |ui| {
                                        ui.label(egui::RichText::new(tx.t("stl.lay.drawTip")).color(MUTED).small());
                                        let key = (w.o.cturn, w.o.flat);
                                        if w.drawn.as_ref().is_none_or(|d| d.0 != key) {
                                            let mut wo = wopts(&w.o, 1.0, [0.0, 0.0]);
                                            wo.hand.clear();
                                            w.drawn = Some((key, meshweave::curve_area(&w.model.welded, &w.view, &wo)));
                                        }
                                        let auto: Vec<[f64; 2]> = w.made.woven.as_ref().filter(|_| w.o.hand.len() < 2).map(|r| r.curve2.clone()).unwrap_or_default();
                                        if let Some((_, area)) = &w.drawn {
                                            if draw_curve(ui, area, &auto, &mut w.o.hand, &mut w.drag_pt) {
                                                ch.set(true);
                                            }
                                        }
                                        ui.horizontal(|ui| {
                                            if ui.add_enabled(w.o.hand.is_empty() && auto.len() >= 2, egui::Button::new(tx.t("stl.lay.drawTake"))).on_hover_text(tx.t("stl.lay.drawTakeTip")).clicked() {
                                                w.o.hand = thin(&auto, 12);
                                                ch.set(true);
                                            }
                                            if ui.add_enabled(!w.o.hand.is_empty(), egui::Button::new(tx.t("stl.lay.drawClear"))).clicked() {
                                                w.o.hand.clear();
                                                ch.set(true);
                                            }
                                        });
                                        if w.o.hand.len() >= 2 && w.o.branches > 0.0 {
                                            ui.label(egui::RichText::new(tx.t("stl.lay.drawNoBranches")).color(MUTED).small());
                                        }
                                    });
                                }
                                Kind::Radial => {
                                    count(ui, &mut w.o.fan, "stl.lay.fan", 2.0);
                                    count(ui, &mut w.o.rings, "stl.lay.rings", 1.0);
                                    if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.turn"), "", w.o.turn, 1.0, "°") {
                                        if n.is_finite() {
                                            w.o.turn = n.clamp(-360.0, 360.0);
                                            ch.set(true);
                                        }
                                    }
                                    if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.rod"), &tx.t("stl.lay.rodTip"), w.o.rod, 0.5, "mm") {
                                        if n.is_finite() {
                                            w.o.rod = n.clamp(0.0, 50.0);
                                            ch.set(true);
                                        }
                                    }
                                }
                            }
                            // Faltnetz: keine Schlitze, also kein Spiel und keine Dogbones
                            let slotted = k != Kind::Fold;
                            if slotted {
                                if let Some(n) = crate::reliefwin::num_row(ui, &tx.t("stl.lay.play"), &tx.t("stl.lay.playTip"), w.o.play, 0.05, "mm") {
                                    if n.is_finite() {
                                        w.o.play = n.clamp(0.0, 5.0);
                                        ch.set(true);
                                    }
                                }
                            }
                            // Wandbild: keine Kreuzungen, also keine Schlitztiefe und keine Einführschräge
                            let dk = match k {
                                Kind::Grid => Some("stl.lay.depthGrid"),
                                Kind::Radial => Some("stl.lay.depthFan"),
                                Kind::Curve => Some("stl.lay.depthRib"),
                                Kind::Bands => Some("stl.lay.depthGrid"),
                                Kind::Plaque | Kind::Fold => None,
                            };
                            if let Some(dk) = dk {
                                if let Some(n) = crate::reliefwin::num_row(ui, &tx.t(dk), &tx.t("stl.lay.depthTip"), w.o.depth, 5.0, "%") {
                                    if n.is_finite() {
                                        w.o.depth = n.clamp(20.0, 80.0);
                                        ch.set(true);
                                    }
                                }
                                if crate::controls::check(ui, &mut w.o.flare, tx.t("stl.lay.flare")).on_hover_text(tx.t("stl.lay.flareTip")).changed() {
                                    changed = true;
                                }
                            }
                            if slotted {
                                ui.horizontal(|ui| {
                                    if crate::controls::check(ui, &mut w.o.bone, tx.t("stl.lay.bone")).on_hover_text(tx.t("stl.lay.boneTip")).changed() {
                                        ch.set(true);
                                    }
                                });
                            }
                            if slotted && w.o.bone {
                                num(ui, &mut w.o.bone_dia, "stl.lay.boneDia");
                            }
                            if crate::controls::check(ui, &mut w.o.numbers, tx.t("stl.lay.names")).changed() {
                                changed = true;
                            }
                            ui.label(egui::RichText::new(tx.t(&format!("stl.lay.how.{}", w.o.kind))).color(MUTED).small());
                        }
                    }
                    if ch.get() {
                        changed = true;
                    }
                });
                ui.vertical(|ui| {
                    let pic = crate::theme::fit(ctx, vec2(520.0, 370.0), vec2(370.0, 330.0));
                    if let Some(sc) = &w.scene {
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut w.show3d, true, tx.t("stl.lay.view3d"));
                            ui.selectable_value(&mut w.show3d, false, tx.t("stl.lay.viewBed"));
                            if w.show3d {
                                ui.add_space(12.0);
                                ui.label(egui::RichText::new(tx.t("stl.lay.explode")).color(MUTED).small());
                                if ui.add(egui::Slider::new(&mut w.explode, 0.0..=1.0).show_value(false)).changed() {
                                    rescene = true;
                                }
                            }
                        });
                        if w.show3d {
                            if let Some(r) = &w.made.woven {
                                let n = r.parts.len();
                                ui.horizontal(|ui| {
                                    let mut k = w.step.min(n);
                                    ui.label(egui::RichText::new(tx.t("stl.lay.step")).color(MUTED).small());
                                    if ui.add(egui::Slider::new(&mut k, 1..=n.max(1)).show_value(false)).changed() {
                                        w.step = if k >= n { usize::MAX } else { k };
                                        rescene = true;
                                    }
                                    let text = if k >= n {
                                        tx.tv("stl.lay.stepAll", &[("n", n.to_string())])
                                    } else {
                                        let name = r.order.get(k - 1).and_then(|i| r.parts.get(*i)).map(|p| p.name.clone()).unwrap_or_default();
                                        tx.tv("stl.lay.stepOf", &[("k", k.to_string()), ("n", n.to_string()), ("name", name)])
                                    };
                                    ui.label(egui::RichText::new(text).color(TEXT).small());
                                });
                            }
                            let (rect, resp) = ui.allocate_exact_size(pic, Sense::click_and_drag());
                            w.cam.input(&resp, ui);
                            let p = ui.painter_at(rect);
                            p.rect_filled(rect, 8.0, Color32::from_rgb(0x12, 0x12, 0x16));
                            let area = rect.shrink(6.0);
                            match &w.mesh {
                                Some(m) => {
                                    // auf der Grafikkarte: Drehen kostet nichts, egal wie viele Scheiben es sind
                                    box3d::paint_floor(&p, area, sc, w.cam);
                                    let cam = sc.gpu_cam(w.cam, area.width().max(10.0) as f64, area.height().max(10.0) as f64);
                                    let f = crate::mesh3d::Frame { cam: &cam, bounds: sc.bounds6(), model: crate::matlook::IDENTITY, eye: box3d::gpu_eye(w.cam) };
                                    crate::mesh3d::paint(&p, area, w.gid.0, m, &box3d::gpu_styles(None), &f);
                                }
                                None => box3d::paint(&p, area, sc, w.cam),
                            }
                        } else {
                            preview(ui, pic, w.made.res.as_ref());
                        }
                    } else {
                        preview(ui, pic, w.made.res.as_ref());
                    }
                    ui.horizontal(|ui| {
                        // erst nach einem Augenblick: kurze Rechnungen sollen nicht flackern
                        if w.run.as_ref().is_some_and(|r| r.0.elapsed().as_millis() > 200) {
                            ui.add(egui::Spinner::new().size(12.0));
                            ui.label(egui::RichText::new(tx.t("mesh.busy")).color(MUTED).small());
                        } else {
                            ui.label(egui::RichText::new(&w.made.info).color(TEXT).small());
                        }
                    });
                });
            });
            if !w.made.warn.is_empty() {
                ui.label(egui::RichText::new(w.made.warn.join(" ")).color(WARNING));
            }
            let ok = w.made.any() || w.run.is_some();
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("stl.lay.place"), ok, |_| {});
            if k {
                place = true;
            }
            if c {
                close = true;
            }
        });
        if changed || rescene {
            w.next = Some(changed || w.next == Some(true));
            self.layers_run(ctx, &mut w);
        }
        if w.run.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if !open || close {
            return;
        }
        // „Aufs Bett“ gilt für die Werte, die im Fenster stehen: erst fertig rechnen
        w.place |= place;
        if w.place && w.run.is_none() && w.next.is_none() {
            w.place = false;
            if !w.made.any() {
                self.st.models.lay = Some(w);
                return;
            }
            self.layers_place(&w);
            // „Aufs Bett“ schließt auch das Import-Fenster
            self.st.models.stl = None;
            return;
        }
        self.st.models.lay = Some(w);
    }

    fn layers_place(&mut self, w: &LayWin) {
        let mut s = crate::natstore::Store::load();
        s.set(KEY, w.o.stored_text());
        let _ = s.save();
        let Some(l) = &w.made.res else { return };
        let mode = self.project.bed_mode(self.project.active).to_string();
        let (mut cut, mut mark) = (None, None);
        if mode == "laser" {
            cut = self.project.cut_layer();
            let any = l.sheets.iter().any(|s| !s.marks.is_empty() || !s.number.is_empty());
            if any {
                let mut d = Map::new();
                d.insert("name".into(), json!(self.tx.t("stl.lay.markLayer")));
                for (k, v) in [("power", json!(15)), ("speed", json!(1500)), ("passes", json!(1)), ("air", json!(false))] {
                    d.insert(k.into(), v);
                }
                if !self.project.data.get("laserLayers").is_some_and(Value::is_array) {
                    self.project.data.insert("laserLayers".into(), Value::Array(vec![]));
                }
                if let Some(Value::Array(list)) = self.project.data.get_mut("laserLayers") {
                    mark = Some(ensure_layer_before(list, "stl-mark", &d, cut.as_deref()));
                }
            }
        }
        let shapes = shapes_of(l, w.o.thick, w.o.pin_dia, &mode, cut.as_deref(), mark.as_deref(), &w.model.name, &mut self.seed);
        self.ed.add(&mut self.project, shapes);
        self.refresh(false);
        let done = match w.o.woven() {
            Some(Kind::Fold) => "stl.lay.doneF",
            Some(_) => "stl.lay.doneW",
            None => "stl.lay.done",
        };
        let plates = l.sheets.iter().filter(|s| !s.spacer).count();
        self.log(self.tx.tv(done, &[("n", plates.to_string()), ("t", crate::jsmath::js_num(w.o.thick))]));
    }
}

/// kleine Vorschau der Platten (wie das SVG der App: Umrisse hell, Anreißen gelb)
fn preview(ui: &mut egui::Ui, size: egui::Vec2, l: Option<&Layers>) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 8.0, Color32::from_rgb(0x12, 0x12, 0x16));
    let Some(l) = l.filter(|l| l.w > 0.0 && l.h > 0.0) else { return };
    let k = ((rect.width() - 12.0) as f64 / l.w).min((rect.height() - 12.0) as f64 / l.h);
    let at = |q: &Pt| pos2(rect.min.x + 6.0 + (q[0] * k) as f32, rect.max.y - 6.0 - (q[1] * k) as f32);
    let line = |pts: &[Pt], closed: bool, c: Color32| {
        let mut v: Vec<egui::Pos2> = pts.iter().map(at).collect();
        if closed && !v.is_empty() {
            v.push(v[0]);
        }
        p.add(egui::Shape::line(v, Stroke::new(1.0, c)));
    };
    for s in &l.sheets {
        for o in &s.outers {
            line(o, true, Color32::from_rgb(0xdd, 0xdd, 0xdd));
        }
        for h in &s.holes {
            line(h, true, Color32::from_rgb(0x9a, 0x9a, 0xa8));
        }
        for m in s.marks.iter().chain(&s.number) {
            line(m, false, Color32::from_rgb(0xff, 0xb4, 0x54));
        }
        for c in &s.pins {
            p.circle_stroke(at(c), 2.0, Stroke::new(1.0, Color32::from_rgb(0x59, 0xa6, 0xf2)));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn taking_the_centre_line_keeps_its_ends_and_spreads_the_points() {
        let line: Vec<[f64; 2]> = (0..=100).map(|i| [i as f64, if i > 50 { (i - 50) as f64 } else { 0.0 }]).collect();
        let t = thin(&line, 5);
        assert_eq!(t.len(), 5);
        assert_eq!(t[0], [0.0, 0.0]);
        assert_eq!(t[4], [100.0, 50.0]);
        // equal steps along the length (50 + 50·√2 ≈ 120.7 in all)
        let len = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
        for w in t.windows(2) {
            assert!(len(w[0], w[1]) <= 30.2 + 1e-9, "{t:?}");
        }
        // short lines stay as they are
        assert_eq!(thin(&line[..3], 5), line[..3].to_vec());
    }

    use super::*;
    use crate::modelcore::{read, tests::{cube, stl_bytes}};

    #[test]
    fn ring_slices_in_the_window() {
        let tx = Texts::new("en");
        let tris = cube(0.0, 0.0, 0.0, 60.0, 40.0, 30.0);
        let (m, _) = read(&tx, "c.stl", &stl_bytes(&tris)).unwrap();
        let vc = stlslice::view_coords(&m.welded, "top").unwrap();
        let o = LayOpts { ring: true, wall: 7.0, solid_ends: false, pins: true, pin_dia: 3.0, ..LayOpts::load(None) };
        let (l, info, warn) = compute(&m, &vc, 1.0, &o, [600.0, 600.0], &tx);
        let l = l.unwrap();
        // 60 × 40 with a 46 × 26 window: 49.8 % saved; the pins (3 mm + 1.5 mm each side) sit in the 7 mm wall
        assert!(info.contains("50 %"), "{info}");
        assert!(warn.is_empty(), "{warn:?}");
        assert!(l.sheets.iter().all(|s| s.holes.len() == 1 && s.pins.len() == 2));
        // a wall too thin for the pins
        let o = LayOpts { wall: 2.0, ..o };
        let (_, _, warn) = compute(&m, &vc, 1.0, &o, [600.0, 600.0], &tx);
        assert_eq!(warn, vec![tx.t("stl.lay.noPinsRing")]);
        // stored and loaded again
        let back = LayOpts::load(Some(&serde_json::from_str(&o.stored_text()).unwrap()));
        assert!(back.ring && back.wall == 2.0 && !back.solid_ends);
    }

    /// Zu viele Schichten für ein Bett: der Hinweis nennt „Verschachteln“; nur wenn eine Schicht allein zu groß ist, muss das
    /// Modell kleiner werden
    #[test]
    fn many_layers_go_on_several_beds() {
        let tx = Texts::new("en");
        let (m, _) = read(&tx, "c.stl", &stl_bytes(&cube(0.0, 0.0, 0.0, 80.0, 60.0, 60.0))).unwrap();
        let vc = stlslice::view_coords(&m.welded, "top").unwrap();
        let warn = |bed: [f64; 2], split: bool, kind: &str| compute(&m, &vc, 1.0, &LayOpts { split, kind: kind.into(), ..LayOpts::load(None) }, bed, &tx).2;
        let start = |k: &str| tx.t(k).split('{').next().unwrap().to_string();
        assert!(warn([1000.0, 1000.0], false, "stack").is_empty());
        for kind in ["stack", "grid"] {
            let w = warn([200.0, 200.0], false, kind);
            assert!(w.iter().any(|w| w.starts_with(&start("sw.warn.bed"))) && !w.iter().any(|w| w.starts_with(&start("stl.lay.bed"))), "{kind} {w:?}");
        }
        // 20 Schichten, vier je Bett von 200 × 200
        assert_eq!(warn([200.0, 200.0], false, "stack"), vec![tx.tv("sw.warn.bed", &[("n", "5".into())])]);
        assert!(warn([70.0, 50.0], false, "stack").iter().any(|w| w.starts_with(&start("stl.lay.bed"))));
    }

    /// Das Fenster rechnet nebenher: Es gelten immer die letzten Einstellungen, und „Aufs Bett“ wartet auf sie
    #[test]
    fn the_window_slices_in_its_own_thread() {
        let mut t = crate::slots::tests::app();
        t.app.project = crate::project::Project::empty();
        t.app.project.bed = [600.0, 600.0];
        let (m, _) = read(&t.app.tx, "c.stl", &stl_bytes(&cube(0.0, 0.0, 0.0, 60.0, 40.0, 30.0))).unwrap();
        let m = Arc::new(m);
        t.app.open_layers(m.clone(), "top", 1.0);
        let ctx = egui::Context::default();
        let run = |app: &mut crate::App, done: &dyn Fn(&crate::App) -> bool| {
            let t0 = std::time::Instant::now();
            while !done(app) {
                assert!(t0.elapsed().as_secs() < 60);
                let _ = ctx.run_ui(Default::default(), |ui| app.layers_window(ui.ctx()));
            }
        };
        let idle = |app: &crate::App| app.st.models.lay.as_ref().is_none_or(|w| w.run.is_none() && w.next.is_none());
        run(&mut t.app, &idle);
        let sheets = |app: &crate::App| app.st.models.lay.as_ref().unwrap().made.res.as_ref().map_or(0, |l| l.sheets.len());
        assert_eq!(sheets(&t.app), 10);
        assert!(t.app.st.models.lay.as_ref().unwrap().scene.is_some());
        // dreimal schnell hintereinander geändert: am Ende steht der letzte Wert da
        for thick in [2.0, 5.0, 6.0] {
            let w = t.app.st.models.lay.as_mut().unwrap();
            (w.o.thick, w.next) = (thick, Some(true));
            let _ = ctx.run_ui(Default::default(), |ui| t.app.layers_window(ui.ctx()));
        }
        run(&mut t.app, &idle);
        assert_eq!(sheets(&t.app), 5);
        // noch einmal geändert und gleich „Aufs Bett“: auf dem Bett liegen die neuen Scheiben
        let w = t.app.st.models.lay.as_mut().unwrap();
        (w.o.thick, w.next, w.place) = (10.0, Some(true), true);
        run(&mut t.app, &|a| a.st.models.lay.is_none());
        let all: Vec<&serde_json::Value> = t.app.project.beds.iter().flatten().collect();
        let mut o = LayOpts::load(None);
        (o.thick, o.bone) = (10.0, true);
        let vc = stlslice::view_coords(&m.welded, "top").unwrap();
        let (l, _, _) = compute(&m, &vc, 1.0, &o, [600.0, 600.0], &t.app.tx);
        let want = shapes_of(&l.unwrap(), 10.0, o.pin_dia, "mill", None, None, "c.stl", &mut 1).len();
        assert_eq!(all.len(), want);
    }

    #[test]
    fn hidden_pins_and_split_sheets_in_the_window() {
        let tx = Texts::new("en");
        // 300 × 60 × 15 block on a 200 × 200 bed: five sheets, each split in two
        let (m, _) = read(&tx, "c.stl", &stl_bytes(&cube(0.0, 0.0, 0.0, 300.0, 60.0, 15.0))).unwrap();
        let vc = stlslice::view_coords(&m.welded, "top").unwrap();
        let o = LayOpts { pins: true, hide_pins: true, pin_dia: 4.0, ..LayOpts::load(None) };
        assert!(o.split && !LayOpts::load(None).hide_pins);
        let (l, info, warn) = compute(&m, &vc, 1.0, &o, [200.0, 200.0], &tx);
        let l = l.unwrap();
        assert_eq!(l.split, 5);
        assert!(info.contains(&tx.tv("stl.lay.splitDone", &[("n", "5".into())])), "{info}");
        // the pins sit in one of the two pieces; bottom and top have none: 15 − 2 × 3 = 9 mm
        assert!(info.contains(&tx.tv("stl.lay.pinsHidden", &[("n", "2".into()), ("d", "4".into()), ("l", "9".into())])) || info.contains(&tx.tv("stl.lay.pinsHidden", &[("n", "1".into()), ("d", "4".into()), ("l", "9".into())])), "{info}");
        assert!(!warn.iter().any(|w| w.starts_with(&tx.t("stl.lay.bed")[..10])) || l.h > 190.0, "{warn:?}");
        let mut seed = 1;
        assert!(!shapes_of(&l, o.thick, o.pin_dia, "laser", None, None, "c.stl", &mut seed).is_empty());
        // split off: one sheet stays too wide and the window says so
        let (l, _, warn) = compute(&m, &vc, 1.0, &LayOpts { split: false, ..o.clone() }, [200.0, 200.0], &tx);
        assert!(l.unwrap().too_wide && !warn.is_empty());
        let back = LayOpts::load(Some(&serde_json::from_str(&o.stored_text()).unwrap()));
        assert!(back.hide_pins && back.split);
        for k in ["stl.lay.hidePins", "stl.lay.hidePinsTip", "stl.lay.pinsHidden", "stl.lay.split", "stl.lay.splitTip", "stl.lay.splitDone"] {
            assert_ne!(tx.t(k), k);
        }
    }

    #[test]
    fn space_between_layers_in_the_window() {
        let tx = Texts::new("en");
        let tris = cube(0.0, 0.0, 0.0, 60.0, 40.0, 30.0);
        let (m, _) = read(&tx, "c.stl", &stl_bytes(&tris)).unwrap();
        let vc = stlslice::view_coords(&m.welded, "top").unwrap();
        // pins not ticked: the space brings them anyway
        let o = LayOpts { space: 3.0, pins: false, pin_dia: 3.0, ..LayOpts::load(None) };
        let (l, info, warn) = compute(&m, &vc, 1.0, &o, [600.0, 600.0], &tx);
        let l = l.unwrap();
        // 6 sheets and 5 gaps of 3 mm: 33 mm rods, 2 × 5 spacers of 9 mm
        assert!(info.starts_with(&tx.tv("stl.lay.info", &[("n", "6".into()), ("w", crate::jsmath::js_num(l.w.ceil())), ("h", crate::jsmath::js_num(l.h.ceil()))])), "{info}");
        assert!(info.contains(&tx.tv("stl.lay.rods", &[("n", "2".into()), ("d", "3".into()), ("l", "33".into())])), "{info}");
        assert!(info.contains(&tx.tv("stl.lay.spacers", &[("n", "10".into()), ("d", "9".into())])), "{info}");
        assert!(warn.is_empty(), "{warn:?}");
        let _ = scene_stack(&l, o.thick, o.pin_dia, 0.5);
        // a fine model: the preview keeps few enough points for the graphics card
        let fine = |c: Pt| (0..5000).map(|i| i as f64 * std::f64::consts::TAU / 5000.0).map(|a| [c[0] + 30.0 * a.cos(), c[1] + 30.0 * a.sin()]).collect::<Vec<Pt>>();
        let mut plates: Vec<(Vec<Pt>, Vec<Vec<Pt>>, f64)> = (0..100).map(|i| (fine([0.0, 0.0]), vec![fine([0.0, 0.0]).iter().map(|q| [q[0] * 0.5, q[1] * 0.5]).collect()], i as f64)).collect();
        lighten(&mut plates, SCENE_POINTS);
        let n: usize = plates.iter().map(|(o, h, _)| o.len() + h.iter().map(Vec::len).sum::<usize>()).sum();
        assert!(n <= SCENE_POINTS && plates.iter().all(|(o, h, _)| o.len() >= 3 && h.len() == 1), "{n}");
        // the spacers go on the bed as rings: outline and hole
        let mut seed = 1;
        let shapes = shapes_of(&l, o.thick, o.pin_dia, "laser", None, None, "c.stl", &mut seed);
        assert!(shapes.len() >= 6 * 3 + 10 * 2);
        // 4 mm is no multiple of 3 mm: buy them
        let o = LayOpts { space: 4.0, ..o };
        let (_, _, warn) = compute(&m, &vc, 1.0, &o, [600.0, 600.0], &tx);
        assert_eq!(warn.len(), 1);
        assert!(warn[0].starts_with(&tx.t("stl.lay.spacerBuy")[..20]), "{warn:?}");
        let back = LayOpts::load(Some(&serde_json::from_str(&o.stored_text()).unwrap()));
        assert_eq!(back.space, 4.0);
        for k in ["stl.lay.space", "stl.lay.spaceTip", "stl.lay.pinsSpace", "stl.lay.noPinsSpace"] {
            assert_ne!(tx.t(k), k);
        }
    }

    #[test]
    fn woven_kinds_and_their_texts() {
        let tx = Texts::new("en");
        let tris = cube(0.0, 0.0, 0.0, 60.0, 40.0, 30.0);
        let (m, _) = read(&tx, "c.stl", &stl_bytes(&tris)).unwrap();
        let vc = stlslice::view_coords(&m.welded, "top").unwrap();
        for kind in ["grid", "radial", "curve", "plaque", "bands", "fold"] {
            let o = LayOpts { kind: kind.into(), ribs: 6.0, ..LayOpts::load(None) };
            let (r, info, warn) = compute_woven(&m, &vc, 1.0, &o, [600.0, 400.0], &tx);
            let r = r.unwrap_or_else(|| panic!("{kind}: {warn:?}"));
            assert!(r.slots > 0 && warn.is_empty(), "{kind}: {info} {warn:?}");
            assert!(!scene_of(&r, &pieces_of(&r), 3.0, 0.5, usize::MAX).is_empty());
            // assembly order: B parts first
            assert!(kind == "fold" || r.parts[r.order[0]].name.starts_with('B'));
            assert_eq!(r.order.len(), r.parts.len());
            // the names go on the mark layer, the outlines are cut
            let mut seed = 1;
            let sh = shapes_of(&r.layers, 3.0, 3.0, "laser", Some("a"), Some("m"), "c.stl", &mut seed);
            assert!(sh.iter().any(|s| s["isScore"] == true));
            assert_eq!(sh.iter().filter(|s| s["millingMode"] == "outside").count(), r.layers.sheets.len());
        }
        let o = LayOpts { kind: "radial".into(), fan: 7.0, rings: 2.0, turn: 15.0, play: 0.2, grid_x: 3.0, grid_turn: 30.0, rod: 6.0, depth: 40.0, flare: false, bone: true, bone_dia: 2.0, ..LayOpts::load(None) };
        assert_eq!(LayOpts::load(serde_json::from_str::<Value>(&o.stored_text()).ok().as_ref()), o);
        let o = LayOpts { kind: "curve".into(), ribs: 20.0, spines: 2.0, branches: 3.0, cturn: -30.0, flat: true, ..LayOpts::load(None) };
        assert_eq!(LayOpts::load(serde_json::from_str::<Value>(&o.stored_text()).ok().as_ref()), o);
        let o = LayOpts { kind: "plaque".into(), slices: 7.0, pturn: 45.0, border: 0.0, hang: true, hang_dia: 7.5, ..LayOpts::load(None) };
        assert_eq!(LayOpts::load(serde_json::from_str::<Value>(&o.stored_text()).ok().as_ref()), o);
        let o = LayOpts { kind: "bands".into(), bx: 6.0, by: 2.0, bz: 3.0, band: 5.0, ..LayOpts::load(None) };
        assert_eq!(LayOpts::load(serde_json::from_str::<Value>(&o.stored_text()).ok().as_ref()), o);
        let o = LayOpts { kind: "fold".into(), faces: 300.0, tab: 0.0, ..LayOpts::load(None) };
        assert_eq!(LayOpts::load(serde_json::from_str::<Value>(&o.stored_text()).ok().as_ref()), o);
        // unknown kind falls back to stacked
        assert_eq!(LayOpts::load(Some(&json!({ "kind": "x" }))).kind, "stack");
        for (l, _) in crate::texts::LANGS {
            let t = Texts::new(l);
            for k in ["stl.lay.kind", "stl.lay.gridX", "stl.lay.gridY", "stl.lay.fan", "stl.lay.rings", "stl.lay.turn", "stl.lay.play", "stl.lay.playTip", "stl.lay.names", "stl.lay.view3d",
                "stl.lay.viewBed", "stl.lay.explode", "stl.lay.infoW", "stl.lay.loose", "stl.lay.doneW", "stl.lay.err.count", "stl.lay.err.manyPlates", "stl.lay.err.empty", "stl.lay.err.clip", "stl.lay.gridTurn", "stl.lay.rod", "stl.lay.rodTip", "stl.lay.depthGrid", "stl.lay.depthFan", "stl.lay.depthTip", "stl.lay.flare", "stl.lay.flareTip", "stl.lay.bone", "stl.lay.boneTip", "stl.lay.boneDia", "stl.lay.boneWide", "stl.lay.loneParts", "stl.lay.apart", "stl.lay.thinFinger", "stl.lay.weak", "stl.lay.step", "stl.lay.stepAll", "stl.lay.stepOf", "stl.lay.ring", "stl.lay.ringTip", "stl.lay.wall", "stl.lay.ends", "stl.lay.endsTip", "stl.lay.noTouch", "stl.lay.saved", "stl.lay.noPinsRing", "stl.lay.ribs", "stl.lay.spines", "stl.lay.cturn", "stl.lay.cturnTip", "stl.lay.flat", "stl.lay.flatTip", "stl.lay.depthRib", "stl.lay.clash", "stl.lay.slices", "stl.lay.pturn", "stl.lay.border", "stl.lay.noTeeth", "stl.lay.bandsX", "stl.lay.bandsY", "stl.lay.bandsZ", "stl.lay.bandsZTip", "stl.lay.band", "stl.lay.faces", "stl.lay.facesTip", "stl.lay.tab", "stl.lay.tabTip", "stl.lay.infoF", "stl.lay.doneF", "stl.lay.noTab", "stl.lay.hang", "stl.lay.hangTip", "stl.lay.hangDia", "stl.lay.hangDiaTip", "stl.lay.branches", "stl.lay.branchesTip", "stl.lay.draw", "stl.lay.drawTip", "stl.lay.drawTake", "stl.lay.drawTakeTip", "stl.lay.drawClear", "stl.lay.drawNoBranches"]
            {
                assert!(t.has(k), "{l} {k}");
            }
            for k in KINDS {
                assert!(t.has(&format!("stl.lay.kind.{k}")) && t.has(&format!("stl.lay.kindTip.{k}")), "{l} {k}");
            }
            for k in ["radial", "grid", "curve", "plaque", "bands", "fold"] {
                assert!(t.has(&format!("stl.lay.how.{k}")), "{l} {k}");
            }
        }
    }

    #[test]
    fn a_kit_that_falls_into_two_blocks_is_reported() {
        use crate::meshfix::{body, boolean, shift, Op, T};
        let tx = Texts::new("en");
        // two bodies 10 mm apart, each with enough slices in both directions
        let mut tris = cube(0.0, 0.0, 0.0, 60.0, 60.0, 30.0);
        tris.extend(cube(70.0, 0.0, 0.0, 120.0, 60.0, 30.0));
        let run = |tris: &[[f32; 9]], kind: &str| {
            let (m, _) = read(&tx, "c.stl", &stl_bytes(tris)).unwrap();
            let vc = stlslice::view_coords(&m.welded, "top").unwrap();
            let o = LayOpts { kind: kind.into(), grid_x: 5.0, grid_y: 2.0, ..LayOpts::load(None) };
            compute_woven(&m, &vc, 1.0, &o, [600.0, 400.0], &tx).2
        };
        assert_eq!(run(&tris, "grid"), vec![tx.tv("stl.lay.apart", &[("n", "2".into()), ("list", "A4, A5, B1b, B2b".into())])]);
        // glued to a back plate or folded there is nothing to report
        assert!(run(&tris, "plaque").is_empty() && run(&tris, "fold").is_empty());
        // what the text advises helps: put a body between them with "Repair and edit" and join it
        let two: Vec<T> = tris.iter().map(|t| [0, 3, 6].map(|k| [0, 1, 2].map(|i| t[k + i] as f64))).collect();
        let mut bar = body("box", 30.0, 30.0, 20.0);
        shift(&mut bar, [65.0, 30.0, 5.0]);
        let joined: Vec<[f32; 9]> = boolean(&two, &bar, Op::Join).iter().map(|t| std::array::from_fn(|k| t[k / 3][k % 3] as f32)).collect();
        assert_eq!(run(&joined, "grid"), Vec::<String>::new());
    }

    #[test]
    fn cube_in_layers() {
        let tx = Texts::new("en");
        let tris = cube(0.0, 0.0, 0.0, 40.0, 30.0, 9.0);
        let (m, _) = read(&tx, "c.stl", &stl_bytes(&tris)).unwrap();
        let vc = stlslice::view_coords(&m.welded, "top").unwrap();
        let o = LayOpts::load(None);
        let (l, info, warn) = compute(&m, &vc, 1.0, &o, [300.0, 200.0], &tx);
        let l = l.unwrap();
        assert_eq!(l.sheets.len(), 3, "{info}");
        assert!(warn.is_empty(), "{warn:?}");
        let mut seed = 3;
        let mut list = vec![json!({ "id": "a", "name": "Cut", "mode": "line", "power": 90, "speed": 1000, "color": "#ff4040" })];
        let mut d = Map::new();
        d.insert("name".into(), json!("Layer marks"));
        let mark = ensure_layer_before(&mut list, "stl-mark", &d, Some("a"));
        assert_eq!((mark.as_str(), list[0]["id"].as_str()), ("stl-mark", Some("stl-mark")));
        let sh = shapes_of(&l, 3.0, 3.0, "laser", Some("a"), Some(&mark), "c.stl", &mut seed);
        // je Platte: Nummer/Anreißen (offen) zuerst, Umriss zuletzt
        assert_eq!(sh.last().unwrap()["millingMode"], "outside");
        assert!(sh.iter().filter(|s| s["millingMode"] == "outside").all(|s| s["laserLayerId"] == "a" && s["millingDepth"] == -3.0));
        assert!(sh.iter().filter(|s| s["millingMode"] == "on-line").all(|s| s["isScore"] == true && s["millingDepth"] == -0.3));
        // Plasma: keine Anreiß-Linien
        let p = shapes_of(&l, 3.0, 3.0, "plasma", None, None, "c.stl", &mut seed);
        assert!(p.iter().all(|s| s["millingMode"] != "on-line"));
        assert_eq!(LayOpts::load(serde_json::from_str::<Value>(&o.stored_text()).ok().as_ref()), o);
    }
}
