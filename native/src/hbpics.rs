//! BILDER IM HANDBUCH (handbook.rs): Eine Zeile `![name]` im Text einer Seite zeigt das Bild `name` aus dieser Tabelle.
//! Drei Arten, und keine braucht viel Platz:
//! - `Gens`: echte Teile aus den Generatoren, wie die Auswahl-Bilder (gens/thumbs.rs) beim Anzeigen gerechnet. Sie passen
//!   immer zum Programm und zu jeder Sprache; die Namen darunter sind Texte des Programms.
//! - `Art`: kleine Zeichnungen (hbart/*.svg, 640 breit), Beschriftung als Texte des Programms darüber gelegt.
//! - `Shot`: Bilder vom Programm (hbart/*.webp), auf Deutsch und Englisch.
//! Gerechnet und ausgepackt wird neben dem Fenster in einem eigenen Faden, nur für die Seite, die gerade offen ist.
use crate::gens::thumbs::{self, View};
use crate::texts::Texts;
use crate::theme::{self, BG_INPUT, BORDER, MUTED, TEXT, W};
use eframe::egui::{self, vec2, Color32, ColorImage, Rect, Sense, Stroke, StrokeKind};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};

/// ein gerechnetes Bild: Generator, Werte (über den Vorgaben), Ansicht, Text darunter ("" = keiner)
pub struct Cell(pub &'static str, pub &'static str, pub View, pub &'static str);

pub enum Pic {
    /// Bilder nebeneinander: Spalten, Höhe durch Breite
    Gens(usize, f32, &'static [Cell]),
    /// Liste: links das Bild, rechts Name und Erklärung (Textschlüssel); leerer Generator = Zwischenüberschrift
    List(&'static [(Cell, &'static str)]),
    /// Zeichnung 640 breit: Höhe, SVG, Beschriftungen (Mitte x, y, Textschlüssel); höchstens zwei Zeilen je Text
    Art(f32, &'static str, &'static [(f32, f32, &'static str)]),
    /// Bild vom Programm: Deutsch, Englisch
    #[allow(dead_code)]
    Shot(&'static [u8], &'static [u8]),
}

use View::{Flat, Part, Solid, Stack};

const fn c(gen: &'static str, json: &'static str, view: View, label: &'static str) -> Cell {
    Cell(gen, json, view, label)
}

macro_rules! box_type {
    ($k:literal, $json:literal) => {
        (Cell("boxgen", $json, Solid, concat!("box.type.", $k)), concat!("box.tdesc.", $k))
    };
}
const fn head(key: &'static str) -> (Cell, &'static str) {
    (Cell("", "", Flat, key), "")
}

/// alle Bilder nach Namen
static PICS: &[(&str, Pic)] = &[
    // ---- Zeichnungen
    ("flow", Pic::Art(134.0, include_str!("hbart/flow.svg"), &[(64.0, 114.0, "nav.cam"), (192.0, 114.0, "hb.l.op"), (320.0, 114.0, "nav.sim"), (448.0, 114.0, "rp.origin"), (576.0, 114.0, "rp.start")])),
    ("shapes", Pic::Art(116.0, include_str!("hbart/shapes.svg"), &[(40.0, 96.0, "tip.tool.line"), (120.0, 96.0, "tip.tool.rect"), (200.0, 96.0, "tip.tool.circle"), (280.0, 96.0, "tip.tool.ellipse"), (360.0, 96.0, "tip.tool.polygon"), (440.0, 96.0, "tip.tool.star"), (520.0, 96.0, "tip.tool.slot"), (600.0, 96.0, "tip.tool.ring")])),
    ("shapes2", Pic::Art(116.0, include_str!("hbart/shapes2.svg"), &[(64.0, 96.0, "tip.tool.free"), (192.0, 96.0, "tip.tool.rect3"), (320.0, 96.0, "tip.tool.circle3"), (448.0, 96.0, "tip.tool.spiral"), (576.0, 96.0, "tip.tool.arrow")])),
    ("snaps", Pic::Art(132.0, include_str!("hbart/snaps.svg"), &[(53.3, 112.0, "snap.point"), (160.0, 112.0, "snap.mid"), (266.7, 112.0, "snap.center"), (373.3, 112.0, "snap.int"), (480.0, 112.0, "snap.perp"), (586.7, 112.0, "snap.tan")])),
    ("bools", Pic::Art(128.0, include_str!("hbart/bools.svg"), &[(80.0, 108.0, "tip.cmd.boolUnion"), (240.0, 108.0, "tip.cmd.boolSubtract"), (400.0, 108.0, "tip.cmd.boolIntersect"), (560.0, 108.0, "tip.cmd.splitByLine")])),
    ("corners", Pic::Art(128.0, include_str!("hbart/corners.svg"), &[(80.0, 108.0, "ops.filletRound"), (240.0, 108.0, "ops.kind.chamfer"), (400.0, 108.0, "tip.cmd.dogbone"), (560.0, 108.0, "tip.cmd.offset")])),
    ("texts", Pic::Art(136.0, include_str!("hbart/texts.svg"), &[(80.0, 116.0, "tip.cmd.textOnPath"), (240.0, 116.0, "tip.cmd.textInShape"), (400.0, 116.0, "tip.cmd.centreLine"), (560.0, 116.0, "text.cat.stencil")])),
    ("warp", Pic::Art(220.0, include_str!("hbart/warp.svg"), &[(80.0, 92.0, "wp.k.arc"), (240.0, 92.0, "wp.k.arch"), (400.0, 92.0, "wp.k.wave"), (560.0, 92.0, "wp.k.wedge"), (80.0, 202.0, "wp.k.bulge"), (240.0, 202.0, "wp.k.twist"), (400.0, 202.0, "wp.k.fill"), (560.0, 202.0, "wp.k.along")])),
    ("copies", Pic::Art(128.0, include_str!("hbart/copies.svg"), &[(80.0, 108.0, "array.grid"), (240.0, 108.0, "array.polar"), (400.0, 108.0, "tip.cmd.copiesOnPath"), (560.0, 108.0, "tip.cmd.patternFill")])),
    ("cleanup", Pic::Art(138.0, include_str!("hbart/cleanup.svg"), &[(80.0, 118.0, "tip.cmd.heal"), (240.0, 118.0, "tip.cmd.joinLines"), (400.0, 118.0, "tip.cmd.dedupe"), (560.0, 118.0, "tip.cmd.simplify")])),
    ("nesting", Pic::Art(160.0, include_str!("hbart/nesting.svg"), &[])),
    ("panelplan", Pic::Art(190.0, include_str!("hbart/panelplan.svg"), &[])),
    ("pcb", Pic::Art(196.0, include_str!("hbart/pcb.svg"), &[(110.0, 176.0, "two.front"), (330.0, 176.0, "two.back"), (540.0, 176.0, "pcb.mask")])),
    ("photopart", Pic::Art(148.0, include_str!("hbart/photopart.svg"), &[])),
    ("beds", Pic::Art(146.0, include_str!("hbart/beds.svg"), &[(106.7, 126.0, "mode.mill"), (320.0, 126.0, "mode.laser"), (533.3, 126.0, "mode.plasma")])),
    ("layers", Pic::Art(140.0, include_str!("hbart/layers.svg"), &[(80.0, 120.0, "nat.dl.pic.1"), (240.0, 120.0, "nat.dl.pic.2"), (400.0, 120.0, "nat.dl.pic.3"), (560.0, 120.0, "nat.dl.pic.4")])),
    ("seams", Pic::Art(122.0, include_str!("hbart/seams.svg"), &[(106.7, 102.0, "seam.joint.puzzle"), (320.0, 102.0, "seam.joint.finger"), (533.3, 102.0, "seam.joint.butt")])),
    ("nodes", Pic::Art(166.0, include_str!("hbart/nodes.svg"), &[])),
    ("modes", Pic::Art(140.0, include_str!("hbart/modes.svg"), &[(80.0, 120.0, "rp.modeOutside"), (240.0, 120.0, "rp.modeInside"), (400.0, 120.0, "rp.modeOnLine"), (560.0, 120.0, "rp.modePocket")])),
    ("depth", Pic::Art(182.0, include_str!("hbart/depth.svg"), &[(143.0, 162.0, "lib.colStepz"), (401.0, 162.0, "rp.tabsTitle"), (559.0, 162.0, "rp.skin")])),
    ("pockets", Pic::Art(134.0, include_str!("hbart/pockets.svg"), &[(106.7, 114.0, "rp.pocketParallel"), (320.0, 114.0, "rp.pocketContour"), (533.3, 114.0, "rp.pocketAdaptive")])),
    ("vcarve", Pic::Art(186.0, include_str!("hbart/vcarve.svg"), &[(140.0, 166.0, "rp.modeVcarve"), (433.0, 166.0, "rp.inlay")])),
    ("leads", Pic::Art(152.0, include_str!("hbart/leads.svg"), &[(160.0, 132.0, "rp.modeOutside"), (450.0, 132.0, "rp.modeInside")])),
    ("laserkinds", Pic::Art(136.0, include_str!("hbart/laserkinds.svg"), &[(80.0, 116.0, "laser.mode.line"), (240.0, 116.0, "laser.mode.fill"), (400.0, 116.0, "laser.mode.fill+line"), (560.0, 116.0, "eng.title")])),
    ("rough", Pic::Art(164.0, include_str!("hbart/rough.svg"), &[(160.0, 144.0, "c3d.rough"), (480.0, 144.0, "c3d.finish")])),
    ("reliefmix", Pic::Art(150.0, include_str!("hbart/reliefmix.svg"), &[(106.7, 130.0, "rmx.mode.add"), (320.0, 130.0, "rmx.mode.max"), (533.3, 130.0, "rmx.mode.cut")])),
    ("reliefbrush", Pic::Art(116.0, include_str!("hbart/reliefbrush.svg"), &[(53.3, 100.0, "rbr.raise"), (160.0, 100.0, "rbr.lower"), (266.7, 100.0, "rbr.smooth"), (373.3, 100.0, "rbr.level"), (480.0, 100.0, "rbr.smudge"), (586.7, 100.0, "rbr.reset")])),
    ("formlines", Pic::Art(150.0, include_str!("hbart/formlines.svg"), &[(80.0, 134.0, "rmx.f.railName"), (240.0, 134.0, "rmx.f.twoName"), (400.0, 134.0, "rmx.f.columnName"), (560.0, 134.0, "rmx.f.bowlName")])),
    ("millaser", Pic::Art(150.0, include_str!("hbart/millaser.svg"), &[(150.0, 134.0, "lst.step1"), (490.0, 134.0, "lst.step2")])),
    ("twosided", Pic::Art(150.0, include_str!("hbart/twosided.svg"), &[(108.0, 130.0, "two.front"), (532.0, 130.0, "two.back")])),
    ("rotary", Pic::Art(142.0, include_str!("hbart/rotary.svg"), &[])),
    ("curved", Pic::Art(150.0, include_str!("hbart/curved.svg"), &[(107.0, 134.0, "curve.pic.1"), (320.0, 134.0, "curve.pic.2"), (533.0, 134.0, "curve.pic.3")])),
    (
        "twistrod",
        Pic::Art(
            122.0,
            include_str!("hbart/twistrod.svg"),
            &[(64.0, 104.0, "twr.shape.rope"), (192.0, 104.0, "twr.shape.flute"), (320.0, 104.0, "twr.shape.groove"), (448.0, 104.0, "twr.shape.poly"), (576.0, 104.0, "twr.shape.star")],
        ),
    ),
    ("roundbar", Pic::Art(142.0, include_str!("hbart/roundbar.svg"), &[(88.0, 126.0, "rnd.pic.1"), (301.0, 126.0, "rnd.way.spiral"), (523.0, 126.0, "rnd.way.along")])),
    ("squarecheck", Pic::Art(150.0, include_str!("hbart/squarecheck.svg"), &[(107.0, 134.0, "sqr.pic.1"), (321.0, 134.0, "sqr.pic.2"), (533.0, 134.0, "sqr.pic.3")])),
    ("upkeep", Pic::Art(150.0, include_str!("hbart/upkeep.svg"), &[(107.0, 134.0, "upk.pic.1"), (320.0, 134.0, "upk.pic.2"), (533.0, 134.0, "upk.pic.3")])),
    ("lathe", Pic::Art(156.0, include_str!("hbart/lathe.svg"), &[])),
    ("sdcard", Pic::Art(130.0, include_str!("hbart/sdcard.svg"), &[(80.0, 110.0, "sd.load"), (240.0, 110.0, "sd.save"), (400.0, 110.0, "sd.upload"), (560.0, 110.0, "sd.delete")])),
    ("jobcheck", Pic::Art(150.0, include_str!("hbart/jobcheck.svg"), &[(80.0, 130.0, "jc.pic.1"), (240.0, 130.0, "jc.pic.2"), (400.0, 130.0, "jc.pic.3"), (560.0, 130.0, "jc.pic.4")])),
    ("zero", Pic::Art(184.0, include_str!("hbart/zero.svg"), &[])),
    ("partturn", Pic::Art(150.0, include_str!("hbart/partturn.svg"), &[(107.0, 134.0, "turn.pic.1"), (321.0, 134.0, "turn.pic.2"), (533.0, 134.0, "turn.pic.3")])),
    ("probe", Pic::Art(178.0, include_str!("hbart/probe.svg"), &[(109.0, 158.0, "pr.plateTitle"), (356.0, 158.0, "xyp.kind.outer"), (536.0, 158.0, "xyp.kind.hole")])),
    ("heightmap", Pic::Art(176.0, include_str!("hbart/heightmap.svg"), &[])),
    ("cutters", Pic::Art(146.0, include_str!("hbart/cutters.svg"), &[(53.3, 126.0, "tl.type.endmill"), (160.0, 126.0, "tl.type.ball"), (266.7, 126.0, "tl.type.vbit"), (373.3, 126.0, "tl.type.taper"), (480.0, 126.0, "tl.type.drill"), (586.7, 126.0, "tl.type.facemill")])),
    ("knife", Pic::Art(160.0, include_str!("hbart/knife.svg"), &[(160.0, 140.0, "plt.knifeOffset"), (456.0, 140.0, "plt.swivel")])),
    (
        "gens",
        Pic::Gens(
            4,
            1.0,
            &[
                c("boxgen", r#"{"type":"chest","w":150,"d":100,"h":110}"#, Solid, "box.title"),
                c("shapeBox", r#"{"kind":"heart"}"#, Solid, "fbx.title"),
                c("birdhouse", "{}", Solid, "bh.title"),
                c("gear", r#"{"kind":"spur"}"#, Flat, "gear.title"),
                c("mandala", r#"{"rings":4}"#, Flat, "mand.title"),
                c("ornament", r#"{"theme":"all","shape":"ball","deco":"stars","text":""}"#, Part(0), "orn.title"),
                c("standee", r#"{"text":""}"#, Part(0), "ds.title"),
                c("puzzle", r#"{"w":100,"h":80,"cols":5,"rows":4}"#, Flat, "pz.title"),
            ],
        ),
    ),
    (
        "box",
        Pic::Gens(2, 0.72, &[c("boxgen", r#"{"w":140,"d":100,"h":70}"#, Solid, "box.view.3d"), c("boxgen", r#"{"w":140,"d":100,"h":70}"#, Flat, "box.view.flat")]),
    ),
    (
        "boxtypes",
        Pic::List(&[
            head("box.group.plain"),
            box_type!("closed", r#"{"type":"closed","h":80}"#),
            box_type!("open", r#"{"type":"open","h":80}"#),
            box_type!("handle", r#"{"type":"handle","h":80}"#),
            box_type!("planter", r#"{"type":"planter","h":80}"#),
            box_type!("scoop", r#"{"type":"scoop","h":80}"#),
            box_type!("file", r#"{"type":"file","w":90,"d":180,"h":230}"#),
            box_type!("bin", r#"{"type":"bin","w":100,"d":160,"h":100}"#),
            head("box.group.lids"),
            box_type!("lidbox", r#"{"type":"lidbox","h":80}"#),
            box_type!("pulltop", r#"{"type":"pulltop","h":80}"#),
            box_type!("slide", r#"{"type":"slide","h":80}"#),
            box_type!("hingetop", r#"{"type":"hingetop","h":80}"#),
            box_type!("hingeduo", r#"{"type":"hingeduo","h":80}"#),
            box_type!("chest", r#"{"type":"chest","w":150,"d":100,"h":110}"#),
            box_type!("case", r#"{"type":"case","w":120,"d":90,"h":60,"caseFan":60}"#),
            head("box.group.inside"),
            box_type!("tray", r#"{"type":"tray","h":50}"#),
            box_type!("feeder", r#"{"type":"feeder","w":110,"d":130,"h":150,"feedCols":2,"feedTray":35,"feedGap":25,"feedLip":25}"#),
            box_type!("steps", r#"{"type":"steps","w":170,"d":120,"h":100,"stepLow":35}"#),
            box_type!("caddy", r#"{"type":"caddy","w":180,"d":120,"h":80}"#),
            box_type!("traylid", r#"{"type":"traylid","h":50}"#),
            box_type!("jewel", r#"{"type":"jewel","h":60}"#),
            box_type!("drawer", r#"{"type":"drawer","h":60}"#),
            box_type!("cabinet", r#"{"type":"cabinet","w":160,"d":100,"h":160}"#),
            box_type!("kitflat", r#"{"type":"kitflat","w":220,"d":150,"h":110,"flatCols":3,"flatRows":2,"flatFill":"1.1:t2x2 3.2:c","wallsOff":"v1.2","flatUnder":50,"rows":1,"cols":2,"cells":"dd"}"#),
            box_type!("kit", r#"{"type":"kit","w":260,"d":140,"h":220,"rows":3,"cols":2,"cells":"ddodlr"}"#),
            box_type!("shelf", r#"{"type":"shelf","w":160,"d":80,"h":160}"#),
            box_type!("slidebook", r#"{"type":"slidebook","w":120,"d":160,"h":45}"#),
            head("box.group.round"),
            box_type!("flex", r#"{"type":"flex","h":60}"#),
            box_type!("flexcup", r#"{"type":"flexcup","w":80,"d":80,"h":100}"#),
            box_type!("hex", r#"{"type":"hex","h":80}"#),
            head("box.group.special"),
            box_type!("lantern", r#"{"type":"lantern","w":100,"d":100,"h":140}"#),
            box_type!("coin", r#"{"type":"coin","h":90}"#),
            box_type!("tissue", r#"{"type":"tissue","w":230,"d":120,"h":80}"#),
            box_type!("bird", r#"{"type":"bird","w":120,"d":120,"h":200}"#),
            box_type!("dice", r#"{"type":"dice","w":90,"d":90,"h":200}"#),
            box_type!("money", r#"{"type":"money","w":170,"d":90}"#),
        ]),
    ),
    (
        "boxextra",
        Pic::Gens(
            4,
            0.9,
            &[
                c("boxgen", r#"{"type":"closed","w":140,"d":100,"h":70,"pattern":"winter","patternOn":"all"}"#, Solid, "box.pat"),
                c("boxgen", r#"{"type":"closed","w":140,"d":100,"h":70,"window":true,"windowRim":14}"#, Solid, "box.window"),
                c("boxgen", r#"{"type":"open","w":150,"d":110,"h":60,"insCols":3,"insRows":2}"#, Solid, "gen.sec.insert"),
                c("boxgen", r#"{"type":"open","w":150,"d":110,"h":60,"insWhat":"holes","rackD":14,"rackWeb":6,"rackH":45}"#, Solid, "box.rack"),
                c("boxgen", r#"{"type":"tray","w":170,"d":120,"h":36,"nx":2,"ny":3,"cellOwn":true,"cellX":[60,0,0,0],"wallsOff":"v1.2 h2.1 v3.1 v3.2 h1.3"}"#, Solid, "gen.sec.cells"),
                c("boxgen", r#"{"type":"open","w":170,"d":120,"h":70,"lift":"half","liftH":30,"liftCols":3,"liftRows":2}"#, Solid, "gen.sec.lift"),
                c("boxgen", r#"{"type":"lidbox","w":140,"d":100,"h":70,"lidGrip":"bar"}"#, Solid, "box.lidGrip"),
                c("boxgen", r#"{"type":"closed","w":170,"d":130,"h":80,"sideGrip":"bar"}"#, Solid, "box.sideGrip"),
                c("boxgen", r#"{"type":"chest","w":160,"d":110,"h":120,"lock":6}"#, Solid, "gen.3d.p.lockBase"),
                c("boxgen", r#"{"type":"open","w":140,"d":100,"h":70,"base":"feet"}"#, Solid, "box.base.feet"),
                c("boxgen", r#"{"type":"open","w":140,"d":100,"h":70,"base":"plinth"}"#, Solid, "box.base.plinth"),
                c("boxgen", r#"{"type":"open","w":140,"d":100,"h":70,"card":true}"#, Solid, "box.card"),
                c("boxgen", r#"{"type":"closed","w":140,"d":100,"h":70,"pattern":"love","patternOn":"lid"}"#, Solid, "box.patMid"),
            ],
        ),
    ),
    (
        "boxcase",
        Pic::Gens(
            2,
            0.72,
            &[
                c("boxgen", r#"{"type":"case","w":140,"d":100,"h":60,"caseFan":60,"casePlugOn":"front","casePlugX":-35}"#, Solid, "box.type.case"),
                c("boxgen", r#"{"type":"case","w":140,"d":100,"h":60,"caseFan":60,"casePlugOn":"front","casePlugX":-35}"#, Flat, "box.view.flat"),
            ],
        ),
    ),
    (
        "boxflat",
        Pic::Gens(
            4,
            1.0,
            &[
                c("boxgen", r#"{"type":"kitflat","w":240,"d":170,"h":70,"flatCols":3,"flatRows":2,"wallsOff":"v1.2 h2.1"}"#, Solid, "gen.sec.cells"),
                c("boxgen", r#"{"type":"kitflat","w":240,"d":170,"h":70,"flatCols":3,"flatRows":2,"flatFill":"1.1:t2x2 2.1:l1x1 3.1:c 1.2:t3x1 3.2:l2x2"}"#, Solid, "box.fill"),
                c("boxgen", r#"{"type":"kitflat","w":240,"d":170,"h":130,"flatCols":3,"flatRows":2,"flatFill":"3.2:t2x2","flatUnder":60,"rows":1,"cols":2,"cells":"dd"}"#, Solid, "gen.sec.under"),
                c("boxgen", r#"{"type":"kitflat","w":240,"d":170,"h":90,"flatCols":3,"flatRows":2,"flatLid":"duo","base":"walls","baseh":14,"baseCut":"arch"}"#, Solid, "box.flatLid.duo"),
            ],
        ),
    ),
    (
        "boxkit",
        Pic::Gens(
            3,
            1.0,
            &[
                c("boxgen", r#"{"type":"kit","w":260,"d":140,"h":260,"rows":4,"cols":3,"cells":"dddddddddddd"}"#, Solid, "box.ex.screws"),
                c("boxgen", r#"{"type":"kit","w":260,"d":120,"h":240,"rows":3,"cols":2,"cells":"oooooo","lip":20}"#, Solid, "box.ex.spices"),
                c("boxgen", r#"{"type":"kit","w":260,"d":140,"h":260,"rows":2,"cols":2,"cells":"ddlr","base":"plinth","top":"hinge","toph":60}"#, Solid, "box.ex.doors"),
            ],
        ),
    ),
    (
        "shapebox",
        Pic::Gens(
            4,
            0.9,
            &[
                c("shapeBox", r#"{"kind":"heart"}"#, Solid, "orn.shape.heart"),
                c("shapeBox", r#"{"kind":"star","w":150,"d":150}"#, Solid, "orn.shape.star"),
                c("shapeBox", r#"{"kind":"hexagon"}"#, Solid, "fbx.shape.hexagon"),
                c("shapeBox", r#"{"kind":"oval"}"#, Solid, "fbx.shape.oval"),
                c("shapeBox", r#"{"kind":"cat"}"#, Solid, "form.cat"),
                c("shapeBox", r#"{"kind":"cloud","w":160}"#, Solid, "form.cloud"),
                c("shapeBox", r#"{"kind":"apple"}"#, Solid, "form.apple"),
                c("shapeBox", r#"{"kind":"clover"}"#, Solid, "form.clover"),
            ],
        ),
    ),
    (
        "foldbox",
        Pic::Gens(3, 0.9, &[
            c("foldBox", r#"{"style":"tuck"}"#, Flat, "fold.style.tuck"),
            c("foldBox", r#"{"style":"tray","width":100,"depth":70,"height":30}"#, Flat, "fold.style.tray"),
            c("foldBox", r#"{"style":"sleeve","height":50}"#, Flat, "fold.style.sleeve"),
            c("foldBox", r#"{"style":"envelope","width":150,"height":100}"#, Flat, "fold.style.envelope"),
            c("foldBox", r#"{"style":"pyramid","width":80,"height":90,"flap":12}"#, Flat, "fold.style.pyramid"),
            c("foldBox", r#"{"style":"pyramid","width":80,"height":90,"flap":12}"#, Solid, "fold.style.pyramid"),
        ]),
    ),
    ("divider", Pic::Gens(3, 0.8, &[c("divider", r#"{"cols":4,"rows":3,"outer":"none"}"#, Flat, "div.outer.none"), c("divider", r#"{"cols":4,"rows":3,"outer":"tray"}"#, Flat, "div.outer.tray"), c("divider", r#"{"way":"diag","width":300,"depth":240,"height":70,"cols":3}"#, Solid, "div.way.diag")])),
    (
        "shelf",
        Pic::Gens(2, 0.95, &[
            c("shelf", "{}", Solid, "shelf.kind.stand"),
            c("shelf", r#"{"kind":"wall"}"#, Solid, "shelf.kind.wall"),
            c("shelf", r#"{"kind":"grid"}"#, Solid, "shelf.kind.grid"),
            c("shelf", r#"{"kind":"corner"}"#, Solid, "shelf.kind.corner"),
        ]),
    ),
    (
        "birdhouse",
        Pic::Gens(
            4,
            1.1,
            &[
                c("birdhouse", "{}", Solid, "bh.kind.nest"),
                c("birdhouse", r#"{"kind":"ornament"}"#, Solid, "bh.kind.ornament"),
                c("birdhouse", r#"{"kind":"ornament","ornament":{"kind":"ornament","w":40.0,"d":34.0,"h":32.0,"t":3.0,"finger":8.0,"kerf":0.1,"pitch":45.0,"overhang":4.0,"hole":16.0,"perch":false,"drain":false,"vent":false,"hang":false,"door":false,"entrance":"heart","hanger":"heart","base":"round","frame":true,"baseMargin":5.0,"roofTabs":true,"roofEdge":"waves","edgeCount":0.0}}"#, Solid, "bh.entrance.heart"),
                c("birdhouse", r#"{"kind":"ornament","ornament":{"kind":"ornament","w":40.0,"d":34.0,"h":32.0,"t":3.0,"finger":8.0,"kerf":0.1,"pitch":50.0,"overhang":4.0,"hole":16.0,"perch":false,"drain":false,"vent":false,"hang":false,"door":false,"entrance":"star","hanger":"star","base":"flower","frame":true,"baseMargin":6.0,"roofTabs":true,"roofEdge":"points","edgeCount":0.0}}"#, Solid, "bh.entrance.star"),
            ],
        ),
    ),
    (
        "candy",
        Pic::Gens(3, 1.0, &[
            c("candyHolder", r#"{"theme":"all","build":"layers","shape":"heart"}"#, Part(0), "ch.build.layers"),
            c("candyHolder", r#"{"theme":"all","build":"layers","shape":"ball","topper":"bow","count":1}"#, Part(0), "orn.topper.bow"),
            c("candyHolder", r#"{"theme":"all","build":"flex","shape":"ball"}"#, Flat, "ch.build.flex"),
        ]),
    ),
    (
        "ornament",
        Pic::Gens(4, 1.0, &[
            c("ornament", r#"{"theme":"all","shape":"ball","deco":"stars","border":true,"text":""}"#, Part(0), "orn.shape.ball"),
            c("ornament", r#"{"theme":"all","shape":"tree","text":"","deco":"flakes"}"#, Part(0), "orn.shape.tree"),
            c("ornament", r#"{"theme":"all","shape":"egg","text":"","deco":"flowers"}"#, Part(0), "orn.shape.egg"),
            c("ornament", r#"{"theme":"all","shape":"pumpkin","text":"","deco":"bats"}"#, Part(0), "orn.shape.pumpkin"),
            c("ornament", r#"{"theme":"all","shape":"heart","text":"Anna"}"#, Part(0), "orn.inner.engrave"),
            c("ornament", r#"{"theme":"all","shape":"ball","text":"Ben","inner":"band"}"#, Part(0), "orn.inner.band"),
            c("ornament", r#"{"theme":"all","shape":"bell","text":"","layers":2,"scene":"village"}"#, Stack, "orn.layers.2"),
            c("ornament", r#"{"theme":"all","shape":"ball","text":"","topper":"bow","deco":"dots"}"#, Part(0), "orn.topper"),
        ]),
    ),
    (
        "slotorn",
        Pic::Gens(4, 1.0, &[
            c("slotOrnament", r#"{"theme":"all","shape":"snowflake"}"#, Part(0), "orn.shape.snowflake"),
            c("slotOrnament", r#"{"theme":"all","shape":"tree"}"#, Part(0), "orn.shape.tree"),
            c("slotOrnament", r#"{"theme":"all","shape":"star"}"#, Part(0), "orn.shape.star"),
            c("slotOrnament", r#"{"theme":"all","shape":"cat"}"#, Part(0), "form.cat"),
            c("slotOrnament", r#"{"theme":"all","shape":"tree"}"#, Flat, "so.create"),
        ]),
    ),
    (
        "layerorn",
        Pic::Gens(4, 1.0, &[
            c("layerOrnament", r#"{"theme":"all","shape":"ball","scene":"village"}"#, Stack, "orn.scene.village"),
            c("layerOrnament", r#"{"theme":"all","shape":"globe","scene":"snowmen"}"#, Stack, "lo.scene.snowmen"),
            c("layerOrnament", r#"{"theme":"all","shape":"egg","scene":"bunnies"}"#, Stack, "lo.scene.bunnies"),
            c("layerOrnament", r#"{"theme":"all","shape":"arch","scene":"beach"}"#, Stack, "lo.scene.beach"),
        ]),
    ),
    (
        "shadowbox",
        Pic::Gens(4, 1.1, &[
            c("shadowBox", r#"{"theme":"all","shape":"arch","scene":"village"}"#, Stack, "orn.scene.village"),
            c("shadowBox", r#"{"theme":"all","shape":"tree","scene":"gifts"}"#, Stack, "orn.scene.gifts"),
            c("shadowBox", r#"{"theme":"all","shape":"arch","scene":"summer"}"#, Stack, "orn.scene.summer"),
            c("shadowBox", r#"{"theme":"all","shape":"arch","scene":"halloween"}"#, Stack, "orn.scene.halloween"),
        ]),
    ),
    (
        "standee",
        Pic::Gens(5, 1.0, &[
            c("standee", r#"{"occasion":"valentine","frame":null,"figure":null,"deco":null}"#, Part(0), "ds.occ.valentine"),
            c("standee", r#"{"occasion":"wedding","frame":null,"figure":null,"deco":null}"#, Part(0), "ds.occ.wedding"),
            c("standee", r#"{"occasion":"birthday","frame":null,"figure":null,"deco":null}"#, Part(0), "ds.occ.birthday"),
            c("standee", r#"{"occasion":"christmas","frame":null,"figure":null,"deco":null}"#, Part(0), "ds.occ.christmas"),
            c("standee", r#"{"occasion":"easter","frame":null,"figure":null,"deco":null}"#, Part(0), "ds.occ.easter"),
            c("standee", r#"{"occasion":"baby","frame":null,"figure":null,"deco":null}"#, Part(0), "ds.occ.baby"),
            c("standee", r#"{"occasion":"school","frame":null,"figure":null,"deco":null}"#, Part(0), "ds.occ.school"),
            c("standee", r#"{"occasion":"halloween","frame":null,"figure":null,"deco":null}"#, Part(0), "ds.occ.halloween"),
            c("standee", r#"{"occasion":"home","frame":"cat","figure":null,"deco":null}"#, Part(0), "ds.occ.home"),
            c("standee", r#"{"occasion":"anniversary","frame":null,"figure":null,"deco":null}"#, Part(0), "ds.occ.anniversary"),
        ]),
    ),
    (
        "slatwall",
        Pic::Gens(3, 1.0, &[
            c("slatWall", r#"{"back":"none","n":16,"t":10}"#, Solid, "sw.pat.wave"),
            c("slatWall", r#"{"back":"none","n":16,"t":10,"pattern":"dunes"}"#, Solid, "sw.pat.dunes"),
            c("slatWall", r#"{"back":"none","n":16,"t":10,"pattern":"rings","shape":"oval"}"#, Solid, "sw.pat.rings"),
            c("slatWall", r#"{"back":"none","n":16,"t":10,"pattern":"dome"}"#, Solid, "sw.pat.dome"),
            c("slatWall", r#"{"back":"none","n":16,"t":10,"pattern":"random","shape":"arch","waves":2}"#, Solid, "sw.pat.random"),
            c("slatWall", r#"{"back":"none","n":16,"t":10,"dir":"flat","pattern":"drops"}"#, Solid, "sw.pat.drops"),
            c("slatWall", r#"{"back":"none","n":28,"t":8,"pattern":"spiral"}"#, Solid, "sw.pat.spiral"),
            c("slatWall", r#"{"back":"none","n":28,"t":8,"pattern":"sun"}"#, Solid, "sw.pat.sun"),
            c("slatWall", r#"{"back":"none","n":28,"t":8,"pattern":"mountains"}"#, Solid, "sw.pat.mountains"),
            c("slatWall", r#"{"back":"none","n":28,"t":8,"pattern":"diamonds","shape":"hexagon"}"#, Solid, "sw.pat.diamonds"),
            c("slatWall", r#"{"back":"none","n":28,"t":8,"pattern":"zigzag"}"#, Solid, "sw.pat.zigzag"),
            c("slatWall", r#"{"back":"none","n":34,"t":7,"dMax":70,"soft":8,"pattern":"image","slatPic":"26x22:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAEKKKCAAAAAAAAAChAAAAAAAHh0_____xeHAAAAAS4_AAAAAAg9_________8aAAHq___AAAAAl_ss__________gc8___hAAAAQ_4AA2______________vCAAAAl_9VS9_____________6FAAAAAl__________________6FAAAAAQ___________________vCAAAAAl_____________gc8___hAAAAAAg9_________8aAAHq___AAAAAAAHh0_____xeHAAAAAS4_AAAAAAAAAAEKKKCAAAAAAAAAChAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"}"#, Solid, "sw.pat.image"),
        ]),
    ),
    (
        "family",
        Pic::Gens(3, 0.9, &[
            c("family", r#"{"layout":"branch"}"#, Flat, "fam.layout.branch"),
            c("family", r#"{"layout":"joined","motif":"heart"}"#, Flat, "fam.layout.joined"),
            c("family", r#"{"layout":"tree","size":160}"#, Flat, "fam.layout.tree"),
            c("family", r#"{"layout":"house","size":160}"#, Flat, "fam.layout.house"),
            c("family", r#"{"layout":"heart","size":160}"#, Flat, "fam.layout.heart"),
        ]),
    ),
    (
        "topper",
        Pic::Gens(4, 1.3, &[
            c("letterTopper", r#"{"text":"M"}"#, Flat, "lt.mount.stick"),
            c("letterTopper", r#"{"text":"7","shape":"circle","edge":"spikes","w":60}"#, Flat, "lt.edge.spikes"),
            c("letterTopper", r#"{"text":"L","shape":"heart","edge":"plain","w":60,"mount":"hole"}"#, Flat, "lt.mount.hole"),
            c("letterTopper", r#"{"text":"B","shape":"hexagon","edge":"beads","w":60,"mount":"garland"}"#, Flat, "lt.mount.garland"),
        ]),
    ),
    (
        "wing",
        Pic::Gens(3, 1.0, &[
            c("wingRibs", r#"{"second":true}"#, Solid, "wg.spar.board"),
            c("wingRibs", r#"{"root":180,"tip":180,"n":4,"spar":"strips","second":true,"holes":"frame","numbers":false}"#, Solid, "wg.holes.frame"),
            c("wingRibs", r#"{"root":180,"tip":180,"n":4,"foil":"4412","spar":"tube","feet":true,"numbers":false}"#, Solid, "wg.spar.tube"),
        ]),
    ),
    (
        "pegwall",
        Pic::Gens(3, 1.0, &[
            c("pegWall", "{}", Solid, "pgw.grid.straight"),
            c("pegWall", r#"{"grid":"offset","w":320,"h":320,"hooks":9,"shelves":0,"racks":1,"open":true}"#, Solid, "pgw.grid.offset"),
            c("pegWall", r#"{"w":400,"h":240,"hooks":2,"shelves":2,"racks":1,"cols":4}"#, Solid, "pgw.shelves"),
            c("pegWall", r#"{"hooks":0,"shelves":0,"racks":0,"bins":2}"#, Solid, "pgw.bins"),
            c("pegWall", r#"{"hooks":0,"shelves":0,"racks":0,"bars":1,"cols":4}"#, Solid, "pgw.bars"),
        ]),
    ),
    (
        "phonestand",
        Pic::Gens(3, 1.0, &[
            c("phoneStand", r#"{"text":"Emma"}"#, Solid, "phs.device.phone"),
            c("phoneStand", r#"{"device":"tablet","text":"Büro","place":"rest"}"#, Solid, "phs.device.tablet"),
            c("phoneStand", r#"{"puck":58,"w":90,"light":false}"#, Solid, "phs.pic.puck"),
            c("phoneStand", r#"{"kind":"cross"}"#, Solid, "phs.kind.cross"),
            c("phoneStand", r#"{"kind":"wall","text":"Emma"}"#, Solid, "phs.kind.wall"),
        ]),
    ),
    (
        "letterstencil",
        Pic::Gens(3, 0.7, &[
            c("letterStencil", r#"{"text":"GARAGE 8"}"#, Flat, "lstn.what.text"),
            c("letterStencil", r#"{"what":"digits","each":true}"#, Flat, "lstn.each"),
            c("letterStencil", r#"{"text":"BOB","both":false}"#, Flat, "lstn.pic.one"),
            c("letterStencil", r#"{"what":"form","form":"cat"}"#, Flat, "lstn.what.form"),
        ]),
    ),
    (
        "lamp",
        Pic::Gens(3, 1.0, &[
            c("lamp", "{}", Solid, "lmp.kind.table"),
            c("lamp", r#"{"kind":"hang","pattern":"honeycomb","sides":8,"h":140}"#, Solid, "lmp.kind.hang"),
            c("lamp", r#"{"pattern":"window","sides":4,"h":160}"#, Solid, "box.pat.window"),
            c("lamp", r#"{"kind":"slats"}"#, Solid, "lmp.kind.slats"),
            c("lamp", r#"{"kind":"slatsHang","shape":"wave","slats":30,"dia":220,"h":180}"#, Solid, "lmp.kind.slatsHang"),
        ]),
    ),
    (
        "gameboard",
        Pic::Gens(4, 1.0, &[
            c("gameBoard", "{}", Part(0), "gmb.game.mill"),
            c("gameBoard", r#"{"game":"draughts","text":"Familie Berg"}"#, Part(0), "gmb.game.draughts"),
            c("gameBoard", r#"{"game":"solitaire","radius":140}"#, Solid, "gmb.pic.round"),
            c("gameBoard", r#"{"game":"ttt","size":180}"#, Solid, "gmb.game.ttt"),
            c("gameBoard", r#"{"game":"go9"}"#, Solid, "gmb.game.go9"),
            c("gameBoard", r#"{"game":"reversi"}"#, Solid, "gmb.game.reversi"),
            c("gameBoard", r#"{"game":"fox"}"#, Solid, "gmb.game.fox"),
            c("gameBoard", r#"{"game":"mancala"}"#, Solid, "gmb.game.mancala"),
        ]),
    ),
    (
        "coatrack",
        Pic::Gens(3, 0.8, &[
            c("coatRack", r#"{"text":"Zuhause"}"#, Solid, "crk.kind.keys"),
            c("coatRack", r#"{"kind":"coat","text":"Garderobe"}"#, Solid, "crk.kind.coat"),
            c("coatRack", r#"{"kind":"coat","h":340,"shelf":180,"text":"Garderobe"}"#, Solid, "crk.pic.shelf"),
            c("coatRack", r#"{"kind":"mail","text":"Post"}"#, Solid, "crk.kind.mail"),
            c("coatRack", r#"{"kind":"towel"}"#, Solid, "crk.kind.towel"),
        ]),
    ),
    (
        "tray",
        Pic::Gens(3, 0.8, &[
            c("tray", r#"{"text":"Kaffee"}"#, Solid, "wtr.shape.rect"),
            c("tray", r#"{"shape":"oval","grip":"ears","cols":3}"#, Solid, "wtr.shape.oval"),
            c("tray", r#"{"shape":"round","w":220,"grip":"none"}"#, Solid, "wtr.shape.round"),
            c("tray", r#"{"kind":"crate","text":"Kaffee"}"#, Solid, "wtr.kind.crate"),
            c("tray", r#"{"kind":"bed"}"#, Solid, "wtr.kind.bed"),
        ]),
    ),
    (
        "gardenhouse",
        Pic::Gens(3, 1.0, &[
            c("gardenHouse", r#"{"text":"Villa Biene"}"#, Solid, "gdh.kind.insect"),
            c("gardenHouse", r#"{"kind":"feeder"}"#, Solid, "gdh.kind.feeder"),
            c("gardenHouse", r#"{"w":300,"h":260,"cols":3,"rows":3}"#, Solid, "gdh.pic.big"),
            c("gardenHouse", r#"{"kind":"bats"}"#, Solid, "gdh.kind.bats"),
            c("gardenHouse", r#"{"kind":"hedgehog"}"#, Solid, "gdh.kind.hedgehog"),
            c("gardenHouse", r#"{"kind":"robin"}"#, Solid, "gdh.kind.robin"),
        ]),
    ),
    (
        "wallclock",
        Pic::Gens(4, 1.0, &[
            c("wallClock", "{}", Part(0), "clk.shape.round"),
            c("wallClock", r#"{"shape":"wave","nums":"roman","wreath":"spring","numH":20}"#, Part(0), "clk.shape.wave"),
            c("wallClock", r#"{"shape":"twelve","nums":"quarter","marks":"strokes","wreath":"none","minutes":false,"numH":30}"#, Part(0), "clk.shape.twelve"),
            c("wallClock", r#"{"shape":"sun","open":true,"wreath":"none","minutes":false,"numH":24}"#, Part(0), "clk.open"),
        ]),
    ),
    (
        "coasters",
        Pic::Gens(4, 1.0, &[
            c("coasters", r#"{"theme":"sea"}"#, Solid, "cst.title"),
            c("coasters", "{}", Part(0), "cst.design.motif"),
            c("coasters", r#"{"shape":"hex","design":"names","text":"Emma"}"#, Part(0), "cst.design.names"),
            c("coasters", r#"{"shape":"square","design":"holes","theme":"love"}"#, Part(0), "cst.design.holes"),
        ]),
    ),
    (
        "growthchart",
        Pic::Gens(4, 1.9, &[
            c("growthChart", r#"{"parts":1,"to":120,"text":"Emma"}"#, Part(0), "grw.top.round"),
            c("growthChart", r#"{"parts":1,"to":120,"top":"house","theme":"sea","text":"Ben"}"#, Part(0), "grw.top.house"),
            c("growthChart", r#"{"parts":1,"to":120,"top":"rocket","theme":"night","text":"Mia"}"#, Part(0), "grw.top.rocket"),
            c("growthChart", r#"{"parts":1,"to":120,"top":"castle","theme":"love","text":"Tom"}"#, Part(0), "grw.top.castle"),
            c("growthChart", r#"{"parts":1,"to":120,"top":"pencil","theme":"spring","text":"Lea"}"#, Part(0), "grw.top.pencil"),
            c("growthChart", r#"{"parts":1,"to":120,"top":"cat","theme":"clover","text":"Max"}"#, Part(0), "grw.top.cat"),
            c("growthChart", r#"{"parts":3,"to":160,"theme":"night"}"#, Part(0), "gen.3d.p.growthPart"),
            c("growthChart", r#"{"parts":3,"to":160,"theme":"night"}"#, Part(1), "gen.3d.p.growthPart"),
        ]),
    ),
    (
        "stool",
        Pic::Gens(3, 0.9, &[
            c("stool", "{}", Solid, "sto.kind.stool"),
            c("stool", r#"{"kind":"step","motif":"night"}"#, Solid, "sto.kind.step"),
            c("stool", r#"{"kind":"bench","motif":"clover"}"#, Solid, "sto.kind.bench"),
            c("stool", r#"{"kind":"chair","motif":"love"}"#, Solid, "sto.kind.chair"),
            c("stool", r#"{"kind":"table","motif":"love"}"#, Solid, "sto.kind.table"),
        ]),
    ),
    (
        "gardenstake",
        Pic::Gens(4, 1.3, &[
            c("gardenStake", "{}", Part(0), "gst.shape.plate"),
            c("gardenStake", r#"{"shape":"leaf","theme":"none"}"#, Part(0), "gst.shape.leaf"),
            c("gardenStake", r#"{"shape":"arrow","theme":"none","open":true,"two":true,"h":20,"spike":130,"sw":14}"#, Part(0), "gst.open"),
            c("gardenStake", r#"{"kind":"figure","theme":"easter","size":110}"#, Part(1), "gst.kind.figure"),
            c("gardenStake", r#"{"kind":"signs","names":"Garten, Teich, Terrasse"}"#, Solid, "gst.kind.signs"),
            c("gardenStake", r#"{"kind":"cross"}"#, Solid, "gst.kind.cross"),
        ]),
    ),
    (
        "tierstand",
        Pic::Gens(3, 1.0, &[
            c("tierStand", "{}", Solid, "tir.shape.scallop"),
            c("tierStand", r#"{"shape":"round","n":2,"top":"heart","theme":"spring","open":false}"#, Solid, "tir.shape.round"),
            c("tierStand", r#"{"shape":"octagon","n":4,"low":340,"theme":"none"}"#, Solid, "tir.shape.octagon"),
            c("tierStand", r#"{"shape":"flower","theme":"clover"}"#, Part(4), "gen.3d.p.tierPlate"),
            c("tierStand", r#"{"kind":"cups"}"#, Solid, "tir.kind.cups"),
            c("tierStand", r#"{"kind":"cake","theme":"spring"}"#, Solid, "tir.kind.cake"),
        ]),
    ),
    (
        "tealight",
        Pic::Gens(3, 0.95, &[
            c("teaLight", "{}", Solid, "tlt.kind.screen"),
            c("teaLight", r#"{"kind":"row","w":290,"d":90,"n":4,"sink":28,"theme":"christmas","numbers":true,"text":"Advent"}"#, Solid, "tlt.kind.row"),
            c("teaLight", r#"{"kind":"stack","w":140,"form":"heart"}"#, Solid, "tlt.kind.stack"),
            c("teaLight", r#"{"kind":"lantern","theme":"night"}"#, Solid, "tlt.kind.lantern"),
        ]),
    ),
    (
        "bookends",
        Pic::Gens(3, 0.95, &[
            c("bookEnds", "{}", Solid, "bke.plate.motif"),
            c("bookEnds", r#"{"kind":"trough","theme":"love"}"#, Solid, "bke.kind.trough"),
            c("bookEnds", r#"{"kind":"row","theme":"sea"}"#, Solid, "bke.kind.row"),
            c("bookEnds", r#"{"plate":"text","text":"A","top":"flat","rib":"curve"}"#, Part(6), "bke.plate.text"),
            c("bookEnds", r#"{"theme":"night","top":"house","ribs":true,"out":85}"#, Solid, "bke.ribs"),
        ]),
    ),
    (
        "winerack",
        Pic::Gens(3, 0.95, &[
            c("wineRack", r#"{"text":"Vino"}"#, Solid, "wnr.kind.holes"),
            c("wineRack", r#"{"cols":4,"rows":2,"comb":false}"#, Solid, "wnr.pic.straight"),
            c("wineRack", r#"{"kind":"grid","hole":95,"deep":220}"#, Solid, "wnr.kind.grid"),
            c("wineRack", r#"{"kind":"cross"}"#, Solid, "wnr.kind.cross"),
            c("wineRack", r#"{"kind":"wall"}"#, Solid, "wnr.kind.wall"),
        ]),
    ),
    (
        "penholder",
        Pic::Gens(3, 0.95, &[
            c("penHolder", "{}", Solid, "pnh.kind.stairs"),
            c("penHolder", r#"{"kind":"rack","h":90,"cols":7,"theme":"love"}"#, Solid, "pnh.kind.rack"),
            c("penHolder", r#"{"kind":"stack","form":"heart","hole":11,"web":5,"t":6}"#, Solid, "pnh.kind.stack"),
            c("penHolder", r#"{"kind":"desk","theme":"sea"}"#, Solid, "pnh.kind.desk"),
        ]),
    ),
    (
        "cableholder",
        Pic::Gens(4, 1.1, &[
            c("cableHolder", "{}", Solid, "cbl.kind.comb"),
            c("cableHolder", r#"{"kind":"winder","n":2,"cable":5,"web":5,"w":60,"h":90,"text":"USB, HDMI"}"#, Part(0), "cbl.kind.winder"),
            c("cableHolder", r#"{"kind":"tag","n":3,"web":5,"w":65,"h":24,"t":3,"text":"Router, TV, PC"}"#, Part(0), "cbl.kind.tag"),
            c("cableHolder", r#"{"kind":"dock","text":"Laden"}"#, Solid, "cbl.kind.dock"),
        ]),
    ),
    (
        "plantstand",
        Pic::Gens(3, 0.95, &[
            c("plantStand", "{}", Solid, "pst.kind.cross"),
            c("plantStand", r#"{"kind":"hold","rise":60}"#, Solid, "pst.kind.hold"),
            c("plantStand", r#"{"kind":"stairs"}"#, Solid, "pst.kind.stairs"),
            c("plantStand", r#"{"kind":"hang","shape":"flower","cords":5}"#, Solid, "pst.kind.hang"),
            c("plantStand", r#"{"kind":"wall","theme":"love"}"#, Solid, "pst.kind.wall"),
        ]),
    ),
    (
        "marblerun",
        Pic::Gens(3, 0.95, &[
            c("marbleRun", "{}", Solid, "mrb.kind.zigzag"),
            c("marbleRun", r#"{"kind":"curve"}"#, Solid, "mrb.kind.curve"),
            c("marbleRun", r#"{"kind":"curve"}"#, Part(2), "gen.3d.p.marbleLeft"),
            c("marbleRun", r#"{"kind":"pins","text":"Emma"}"#, Solid, "mrb.kind.pins"),
        ]),
    ),
    (
        "bitholder",
        Pic::Gens(4, 0.95, &[
            c("bitHolder", "{}", Solid, "bth.kind.desk"),
            c("bitHolder", r#"{"kind":"stairs","fill":"collet"}"#, Solid, "bth.fill.collet"),
            c("bitHolder", r#"{"kind":"block","fill":"drill"}"#, Solid, "bth.kind.block"),
            c("bitHolder", r#"{"kind":"wall"}"#, Solid, "bth.kind.wall"),
        ]),
    ),
    (
        "dicetower",
        Pic::Gens(3, 0.95, &[
            c("diceTower", "{}", Solid, "dct.top.castle"),
            c("diceTower", r#"{"kind":"tray","text":"Emma"}"#, Solid, "dct.kind.tray"),
            c("diceTower", r#"{"kind":"vault"}"#, Solid, "dct.kind.vault"),
            c("diceTower", r#"{"top":"house","theme":"christmas","bricks":false}"#, Solid, "dct.top.house"),
            c("diceTower", "{}", Part(2), "gen.3d.p.diceSide"),
        ]),
    ),
    (
        "placecard",
        Pic::Gens(3, 0.95, &[
            c("placeCard", r#"{"names":"Emma","theme":"love"}"#, Part(0), "tkt.kind.name"),
            c("placeCard", r#"{"kind":"table","from":1,"to":1,"h":32,"shape":"arch","spot":"none","fl":45}"#, Part(0), "tkt.kind.table"),
            c("placeCard", r#"{"kind":"glass","names":"Emma"}"#, Part(0), "tkt.kind.glass"),
            c("placeCard", r#"{"kind":"bottle","names":"Emma"}"#, Part(0), "tkt.kind.bottle"),
        ]),
    ),
    (
        "windspinner",
        Pic::Gens(3, 0.95, &[
            c("windSpinner", r#"{"kind":"bend"}"#, Part(0), "wsp.pic.cut"),
            c("windSpinner", r#"{"kind":"bend","turn":25}"#, Solid, "wsp.pic.turned"),
            c("windSpinner", r#"{"kind":"thread","form":"star","core":"same"}"#, Solid, "wsp.kind.thread"),
            c("windSpinner", r#"{"kind":"spiral"}"#, Solid, "wsp.kind.spiral"),
            c("windSpinner", r#"{"kind":"chime"}"#, Solid, "wsp.kind.chime"),
        ]),
    ),
    (
        "moneybox",
        Pic::Gens(3, 0.95, &[
            c("moneyBox", "{}", Solid, "mny.body.pig"),
            c("moneyBox", r#"{"body":"box","window":"heart","theme":"love"}"#, Solid, "mny.body.box"),
            c("moneyBox", r#"{"body":"house","theme":"night"}"#, Solid, "mny.body.house"),
            c("moneyBox", r#"{"body":"split","w":190,"names":"Emma, Ben, Mia"}"#, Solid, "mny.body.split"),
        ]),
    ),
    (
        "headphonestand",
        Pic::Gens(4, 0.95, &[
            c("headphoneStand", "{}", Solid, "hph.body.post"),
            c("headphoneStand", r#"{"body":"head","theme":"love"}"#, Solid, "hph.body.head"),
            c("headphoneStand", r#"{"kind":"wall","theme":"night"}"#, Solid, "hph.kind.wall"),
            c("headphoneStand", r#"{"kind":"table"}"#, Solid, "hph.kind.table"),
        ]),
    ),
    (
        "medalhanger",
        Pic::Gens(3, 0.95, &[
            c("medalHanger", "{}", Solid, "mdl.kind.bars"),
            c("medalHanger", r#"{"kind":"shelf","sport":"cup","text":"Emma"}"#, Solid, "mdl.kind.shelf"),
            c("medalHanger", r#"{"kind":"plate","sport":"cup","open":true}"#, Solid, "mdl.kind.plate"),
            c("medalHanger", r#"{"top":"arch","sport":"bike","rows":3}"#, Solid, "mdl.top.arch"),
        ]),
    ),
    (
        "napkinholder",
        Pic::Gens(3, 0.95, &[
            c("napkinHolder", "{}", Solid, "npk.kind.stand"),
            c("napkinHolder", r#"{"look":"many","top":"house","theme":"christmas"}"#, Solid, "npk.look.many"),
            c("napkinHolder", r#"{"kind":"flat","theme":"clover"}"#, Solid, "npk.kind.flat"),
            c("napkinHolder", r#"{"kind":"caddy","text":"Familie"}"#, Solid, "npk.kind.caddy"),
            c("napkinHolder", r#"{"kind":"ring","n":2,"text":"Emma, Ben"}"#, Solid, "npk.kind.ring"),
        ]),
    ),
    (
        "laptopstand",
        Pic::Gens(4, 0.95, &[c("laptopStand", r#"{"text":"Emma"}"#, Solid, "lps.kind.frame"), c("laptopStand", r#"{"kind":"cross"}"#, Solid, "lps.kind.cross"), c("laptopStand", r#"{"kind":"riser"}"#, Solid, "lps.kind.riser"), c("laptopStand", r#"{"kind":"dock"}"#, Solid, "lps.kind.dock")]),
    ),
    (
        "eggstand",
        Pic::Gens(4, 0.95, &[
            c("eggStand", r#"{"kind":"hen"}"#, Solid, "egg.kind.hen"),
            c("eggStand", r#"{"kind":"bench","nx":4,"ny":1}"#, Solid, "egg.kind.bench"),
            c("eggStand", r#"{"kind":"cup","nx":2}"#, Solid, "egg.kind.cup"),
            c("eggStand", r#"{"kind":"shelf"}"#, Solid, "egg.kind.shelf"),
        ]),
    ),
    (
        "loom",
        Pic::Gens(4, 0.95, &[c("loom", "{}", Solid, "wlm.kind.bars"), c("loom", r#"{"kind":"frame"}"#, Solid, "wlm.kind.frame"), c("loom", r#"{"kind":"round"}"#, Solid, "wlm.kind.round"), c("loom", r#"{"kind":"pegs"}"#, Solid, "wlm.kind.pegs")]),
    ),
    (
        "adventcal",
        Pic::Gens(4, 0.95, &[
            c("adventCal", "{}", Solid, "adv.kind.slats"),
            c("adventCal", r#"{"kind":"tree","mixed":true}"#, Solid, "adv.kind.tree"),
            c("adventCal", r#"{"kind":"tags","tag":"house"}"#, Solid, "adv.kind.tags"),
            c("adventCal", r#"{"kind":"ring"}"#, Solid, "adv.kind.ring"),
        ]),
    ),
    (
        "animals",
        Pic::Gens(3, 0.95, &[
            c("animals", "{}", Solid, "anm.kind.elephant"),
            c("animals", r#"{"kind":"trex"}"#, Solid, "anm.kind.trex"),
            c("animals", r#"{"kind":"reindeer"}"#, Solid, "anm.kind.reindeer"),
            c("animals", r#"{"kind":"lion"}"#, Solid, "anm.kind.lion"),
            c("animals", r#"{"kind":"unicorn"}"#, Solid, "anm.kind.unicorn"),
            c("animals", r#"{"kind":"dog"}"#, Solid, "anm.kind.dog"),
            c("animals", r#"{"kind":"bear"}"#, Solid, "anm.kind.bear"),
            c("animals", r#"{"kind":"pig"}"#, Solid, "anm.kind.pig"),
            c("animals", r#"{"kind":"fox"}"#, Solid, "anm.kind.fox"),
        ]),
    ),
    (
        "vehicle",
        Pic::Gens(4, 0.95, &[
            c("vehicle", "{}", Solid, "veh.kind.car"),
            c("vehicle", r#"{"kind":"racer","wheel":"spokes"}"#, Solid, "veh.kind.racer"),
            c("vehicle", r#"{"kind":"van"}"#, Solid, "veh.kind.van"),
            c("vehicle", r#"{"kind":"camper"}"#, Solid, "veh.kind.camper"),
            c("vehicle", r#"{"kind":"bus"}"#, Solid, "veh.kind.bus"),
            c("vehicle", r#"{"kind":"truck","twin":true}"#, Solid, "veh.kind.truck"),
            c("vehicle", r#"{"kind":"fire","twin":true}"#, Solid, "veh.kind.fire"),
            c("vehicle", r#"{"kind":"tractor","wheel":"disc"}"#, Solid, "veh.kind.tractor"),
            c("vehicle", r#"{"kind":"loco","wheel":"spokes"}"#, Solid, "veh.kind.loco"),
            c("vehicle", r#"{"kind":"wagon","wheel":"spokes"}"#, Solid, "veh.kind.wagon"),
            c("vehicle", r#"{"kind":"tanker","wheel":"spokes"}"#, Solid, "veh.kind.tanker"),
            c("vehicle", r#"{"kind":"tram","wheel":"disc"}"#, Solid, "veh.kind.tram"),
        ]),
    ),
    (
        "jewelstand",
        Pic::Gens(4, 0.95, &[
            c("jewelStand", "{}", Solid, "jwl.kind.tree"),
            c("jewelStand", r#"{"kind":"board"}"#, Solid, "jwl.kind.board"),
            c("jewelStand", r#"{"kind":"bust"}"#, Solid, "jwl.kind.bust"),
            c("jewelStand", r#"{"kind":"wall"}"#, Solid, "jwl.kind.wall"),
        ]),
    ),
    (
        "rollholder",
        Pic::Gens(4, 0.95, &[
            c("rollHolder", "{}", Solid, "rol.kind.steps"),
            c("rollHolder", r#"{"kind":"wall"}"#, Solid, "rol.kind.wall"),
            c("rollHolder", r#"{"kind":"kitchen"}"#, Solid, "rol.kind.kitchen"),
            c("rollHolder", r#"{"kind":"upright"}"#, Solid, "rol.kind.upright"),
        ]),
    ),
    (
        "braingame",
        Pic::Gens(4, 0.95, &[
            c("brainGame", "{}", Solid, "brn.kind.tangram"),
            c("brainGame", r#"{"kind":"heart"}"#, Solid, "brn.kind.heart"),
            c("brainGame", r#"{"kind":"tpuzzle"}"#, Solid, "brn.kind.tpuzzle"),
            c("brainGame", r#"{"kind":"cross"}"#, Solid, "brn.kind.cross"),
            c("brainGame", r#"{"kind":"triangle"}"#, Solid, "brn.kind.triangle"),
            c("brainGame", r#"{"kind":"pentomino"}"#, Solid, "brn.kind.pentomino"),
            c("brainGame", r#"{"kind":"hexiamond"}"#, Solid, "brn.kind.hexiamond"),
            c("brainGame", r#"{"kind":"hanoi"}"#, Solid, "brn.kind.hanoi"),
        ]),
    ),
    (
        "villagehouse",
        Pic::Gens(3, 0.95, &[
            c("villageHouse", r#"{"text":"Emma"}"#, Solid, "vil.kind.house"),
            c("villageHouse", r#"{"kind":"cabin"}"#, Solid, "vil.kind.cabin"),
            c("villageHouse", r#"{"kind":"timber"}"#, Solid, "vil.kind.timber"),
            c("villageHouse", r#"{"kind":"town"}"#, Solid, "vil.kind.town"),
            c("villageHouse", r#"{"kind":"church"}"#, Solid, "vil.kind.church"),
            c("villageHouse", r#"{"kind":"mill"}"#, Solid, "vil.kind.mill"),
            c("villageHouse", r#"{"kind":"barn"}"#, Solid, "vil.kind.barn"),
            c("villageHouse", r#"{"kind":"stable"}"#, Solid, "vil.kind.stable"),
            c("villageHouse", r#"{"kind":"castle"}"#, Solid, "vil.kind.castle"),
        ]),
    ),
    (
        "petbowl",
        Pic::Gens(4, 0.95, &[
            c("petBowl", r#"{"text":"Mimi"}"#, Solid, "bwl.kind.low"),
            c("petBowl", r#"{"kind":"high","text":"Bello","motif":"bone"}"#, Solid, "bwl.kind.high"),
            c("petBowl", r#"{"kind":"round","text":"Luna"}"#, Solid, "bwl.kind.round"),
            c("petBowl", r#"{"kind":"wall","text":"Mimi"}"#, Solid, "bwl.kind.wall"),
        ]),
    ),
    (
        "cutboard",
        Pic::Gens(3, 0.9, &[
            c("cutBoard", r#"{"names":"Emma"}"#, Solid, "cbd.shape.rect"),
            c("cutBoard", r#"{"shape":"paddle","hang":12,"wells":2}"#, Solid, "cbd.shape.paddle"),
            c("cutBoard", r#"{"shape":"pizza","w":300,"hang":12}"#, Solid, "cbd.shape.pizza"),
            c("cutBoard", r#"{"shape":"apple","names":"Max"}"#, Solid, "cbd.shape.apple"),
            c("cutBoard", r#"{"shape":"pig"}"#, Solid, "cbd.shape.pig"),
            c("cutBoard", r#"{"shape":"fish"}"#, Solid, "cbd.shape.fish"),
        ]),
    ),
    (
        "cleat",
        Pic::Gens(4, 0.95, &[
            c("cleat", "{}", Solid, "clt.kind.drivers"),
            c("cleat", r#"{"kind":"pliers"}"#, Solid, "clt.kind.pliers"),
            c("cleat", r#"{"kind":"spanners"}"#, Solid, "clt.kind.spanners"),
            c("cleat", r#"{"kind":"hammers"}"#, Solid, "clt.kind.hammers"),
            c("cleat", r#"{"kind":"drills","rail":"french"}"#, Solid, "clt.kind.drills"),
            c("cleat", r#"{"kind":"cans"}"#, Solid, "clt.kind.cans"),
            c("cleat", r#"{"kind":"tray","text":"M4"}"#, Solid, "clt.kind.tray"),
            c("cleat", r#"{"kind":"roll"}"#, Solid, "clt.kind.roll"),
        ]),
    ),
    (
        "candlearch",
        Pic::Gens(3, 0.75, &[
            c("candleArch", "{}", Solid, "cda.shape.round"),
            c("candleArch", r#"{"shape":"gothic","scene":"trees","layers":3,"hang":"star"}"#, Solid, "cda.shape.gothic"),
            c("candleArch", r#"{"shape":"house","scene":"bunnies","hang":"sun","candles":5}"#, Solid, "cda.shape.house"),
            c("candleArch", r#"{"shape":"flat","scene":"none","layers":1,"text":"Emma","candles":0}"#, Part(0), "cda.shape.flat"),
            c("candleArch", r#"{"scene":"spooky","layers":1,"hang":"moon","candles":0}"#, Part(0), "lo.scene.spooky"),
            c("candleArch", r#"{"scene":"beach","layers":1,"hang":"sun","candles":0}"#, Part(0), "lo.scene.beach"),
        ]),
    ),
    (
        "decorate",
        Pic::Gens(4, 1.0, &[
            c("boxgen", r#"{"type":"chest","w":150,"d":100,"h":110,"adorn":{"pat":"love","patOn":"all","patSize":14,"patWeb":5}}"#, Solid, "ad.pat"),
            c("coasters", r#"{"design":"plain","shape":"octagon","adorn":{"line":"double","lineOn":"0","lineGap":5}}"#, Part(0), "ad.line"),
            c("shopGauge", r#"{"kind":"angles","adorn":{"hole":"four","holeOn":"0","num":true,"numH":9}}"#, Part(0), "ad.hole"),
            c("coasters", r#"{"design":"plain","shape":"round","n":1,"adorn":{"sets":4}}"#, Flat, "ad.sets"),
        ]),
    ),
    (
        "patterns",
        Pic::Gens(4, 1.0, &[
            c("coasters", r#"{"design":"plain","shape":"round","adorn":{"pat":"christmas","patOn":"0","patSize":15}}"#, Part(0), "box.pat.christmas"),
            c("coasters", r#"{"design":"plain","shape":"round","adorn":{"pat":"spring","patOn":"0","patSize":15}}"#, Part(0), "box.pat.spring"),
            c("coasters", r#"{"design":"plain","shape":"round","adorn":{"pat":"honey","patOn":"0","patSize":14}}"#, Part(0), "ad.pat.honey"),
            c("coasters", r#"{"design":"plain","shape":"round","adorn":{"pat":"waves","patOn":"0","patSize":9}}"#, Part(0), "ad.pat.waves"),
            c("coasters", r#"{"design":"plain","shape":"round","adorn":{"pat":"herring","patOn":"0","patSize":12}}"#, Part(0), "ad.pat.herring"),
            c("coasters", r#"{"design":"plain","shape":"round","adorn":{"pat":"scales","patOn":"0","patSize":14}}"#, Part(0), "ad.pat.scales"),
            c("coasters", r#"{"design":"plain","shape":"round","adorn":{"pat":"rays","patOn":"0","patSize":10}}"#, Part(0), "ad.pat.rays"),
            c("coasters", r#"{"design":"plain","shape":"round","adorn":{"pat":"sym:heart","patOn":"0","patSize":16,"patMode":"cut"}}"#, Part(0), "st.spread"),
        ]),
    ),
    (
        "mobile",
        Pic::Gens(4, 1.15, &[
            c("mobile", r#"{"text":"Emma"}"#, Solid, "mbl.kind.cloud"),
            c("mobile", r#"{"kind":"ring","theme":"sea"}"#, Solid, "mbl.kind.ring"),
            c("mobile", r#"{"kind":"cross","theme":"spring"}"#, Solid, "mbl.kind.cross"),
            c("mobile", r#"{"kind":"beams","theme":"autumn"}"#, Solid, "mbl.kind.beams"),
        ]),
    ),
    (
        "trellis",
        Pic::Gens(4, 1.15, &[
            c("trellis", r#"{"shape":"leaf","pattern":"vein"}"#, Solid, "trl.kind.pot"),
            c("trellis", r#"{"kind":"cross"}"#, Solid, "trl.kind.cross"),
            c("trellis", r#"{"kind":"wall"}"#, Solid, "trl.kind.wall"),
            c("trellis", r#"{"shape":"heart","pattern":"honey","text":"Emma"}"#, Part(0), "trl.pat.honey"),
        ]),
    ),
    (
        "clampkit",
        Pic::Gens(4, 1.0, &[
            c("clampKit", "{}", Solid, "clp.kind.cam"),
            c("clampKit", r#"{"kind":"wedge"}"#, Solid, "clp.kind.wedge"),
            c("clampKit", r#"{"kind":"step"}"#, Solid, "clp.kind.step"),
            c("clampKit", r#"{"kind":"pins"}"#, Solid, "clp.kind.pins"),
        ]),
    ),
    (
        "shopgauge",
        Pic::Gens(3, 0.9, &[
            c("shopGauge", "{}", Solid, "wsg.kind.corners"),
            c("shopGauge", r#"{"kind":"radii"}"#, Solid, "wsg.kind.radii"),
            c("shopGauge", r#"{"kind":"angles"}"#, Solid, "wsg.kind.angles"),
            c("shopGauge", r#"{"kind":"heights"}"#, Solid, "wsg.kind.heights"),
            c("shopGauge", r#"{"kind":"drills"}"#, Solid, "wsg.kind.drills"),
            c("shopGauge", r#"{"kind":"centre"}"#, Solid, "wsg.kind.centre"),
        ]),
    ),
    (
        "easel",
        Pic::Gens(4, 0.95, &[
            c("easel", r#"{"text":"Emma"}"#, Solid, "esl.kind.book"),
            c("easel", r#"{"kind":"plate"}"#, Solid, "esl.kind.plate"),
            c("easel", r#"{"kind":"easel"}"#, Solid, "esl.kind.easel"),
            c("easel", r#"{"kind":"ledge"}"#, Solid, "esl.kind.ledge"),
        ]),
    ),
    (
        "spintop",
        Pic::Gens(4, 1.0, &[
            c("spinTop", r#"{"n":1}"#, Part(0), "spt.pat.spiral"),
            c("spinTop", r#"{"n":1,"pattern":"arcs"}"#, Part(0), "spt.pat.arcs"),
            c("spinTop", r#"{"n":1,"pattern":"check"}"#, Part(0), "spt.pat.check"),
            c("spinTop", r#"{"n":1,"pattern":"cone"}"#, Part(0), "spt.pat.cone"),
            c("spinTop", r#"{"n":1,"pattern":"swirl"}"#, Part(0), "spt.pat.swirl"),
            c("spinTop", r#"{"n":1,"pattern":"star"}"#, Part(0), "spt.pat.star"),
            c("spinTop", r#"{"n":1,"pattern":"dots"}"#, Part(0), "spt.pat.dots"),
            c("spinTop", r#"{"n":1,"stem":"cross","wave":true}"#, Solid, "spt.stem.cross"),
            c("spinTop", r#"{"n":1,"form":"flower"}"#, Part(0), "form.flower"),
            c("spinTop", r#"{"n":1,"form":"star","d":80}"#, Part(0), "form.star"),
            c("spinTop", r#"{"n":1,"form":"sun","pattern":"swirl"}"#, Part(0), "form.sun"),
            c("spinTop", r#"{"n":1,"form":"hexagon","pattern":"star"}"#, Part(0), "form.hexagon"),
        ]),
    ),
    ("fourrow", Pic::Gens(2, 0.9, &[c("fourRow", r#"{"text":"Emma"}"#, Solid, "frw.kind.classic"), c("fourRow", r#"{"kind":"cube"}"#, Solid, "frw.kind.cube")])),
    (
        "firebasket",
        Pic::Gens(3, 0.9, &[
            c("fireBasket", "{}", Solid, "fbk.flames"),
            c("fireBasket", r#"{"kind":"hex","pattern":"forest"}"#, Solid, "fbk.kind.hex"),
            c("fireBasket", r#"{"kind":"stove"}"#, Solid, "fbk.kind.stove"),
            c("fireBasket", r#"{"kind":"grill"}"#, Solid, "fbk.kind.grill"),
            c("fireBasket", r#"{"pattern":"forest","big":true}"#, Solid, "fbk.big"),
            c("fireBasket", r#"{"w":550,"d":300,"pattern":"honeycomb","size":40}"#, Solid, "fbk.pic.long"),
        ]),
    ),
    (
        "perpcal",
        Pic::Gens(2, 1.0, &[
            c("perpCal", r#"{"text":"Familie Berg"}"#, Solid, "pcal.kind.cubes"),
            c("perpCal", r#"{"kind":"slider","text":"Kalender"}"#, Solid, "pcal.kind.slider"),
            c("perpCal", r#"{"kind":"discs"}"#, Solid, "pcal.kind.discs"),
            c("perpCal", r#"{"kind":"pegs","text":"Kalender"}"#, Solid, "pcal.kind.pegs"),
        ]),
    ),
    (
        "onesign",
        Pic::Gens(3, 0.8, &[
            c("oneSign", r#"{"text":"Werkstatt","h":90}"#, Flat, "osg.style.rails"),
            c("oneSign", r#"{"style":"frame","text":"Garage 7","radius":20}"#, Flat, "osg.style.frame"),
            c("oneSign", r#"{"style":"ring","text":"JM","bar":18,"holes":"1"}"#, Flat, "osg.style.ring"),
            c("oneSign", r#"{"style":"base","text":"Willi","holes":"2"}"#, Flat, "osg.style.base"),
            c("oneSign", r#"{"style":"form","form":"cat","text":"Mia","size":260}"#, Flat, "osg.style.form"),
        ]),
    ),
    (
        "gatefill",
        Pic::Gens(4, 0.8, &[
            c("gateFill", "{}", Flat, "gtf.pattern.waves"),
            c("gateFill", r#"{"pattern":"scales"}"#, Flat, "gtf.pattern.scales"),
            c("gateFill", r#"{"pattern":"rays","top":"arch"}"#, Flat, "gtf.pattern.rays"),
            c("gateFill", r#"{"pattern":"reed"}"#, Flat, "gtf.pattern.reed"),
            c("gateFill", r#"{"pattern":"diamond"}"#, Flat, "gtf.pattern.diamond"),
            c("gateFill", r#"{"pattern":"rings"}"#, Flat, "gtf.pattern.rings"),
            c("gateFill", r#"{"pattern":"lean","top":"dip"}"#, Flat, "gtf.pattern.lean"),
            c("gateFill", r#"{"pattern":"bars","top":"arch"}"#, Flat, "gtf.pattern.bars"),
            c("gateFill", r#"{"pattern":"tree","top":"bell"}"#, Flat, "gtf.pattern.tree"),
            c("gateFill", r#"{"pattern":"comb"}"#, Flat, "gtf.pattern.comb"),
            c("gateFill", r#"{"pattern":"leaves","top":"slope"}"#, Flat, "gtf.pattern.leaves"),
            c("gateFill", r#"{"pattern":"arches","top":"gable"}"#, Flat, "gtf.pattern.arches"),
        ]),
    ),
    (
        "metalpart",
        Pic::Gens(4, 1.0, &[
            c("metalPart", "{}", Flat, "mpt.kind.flange"),
            c("metalPart", r#"{"kind":"plate"}"#, Flat, "mpt.kind.plate"),
            c("metalPart", r#"{"kind":"gusset"}"#, Flat, "mpt.kind.gusset"),
            c("metalPart", r#"{"kind":"lug"}"#, Flat, "mpt.kind.lug"),
            c("metalPart", r#"{"kind":"angle"}"#, Flat, "mpt.kind.angle"),
            c("metalPart", r#"{"kind":"strap","slot":20}"#, Flat, "mpt.kind.strap"),
            c("metalPart", r#"{"kind":"washer"}"#, Flat, "mpt.kind.washer"),
            c("metalPart", r#"{"kind":"slotted","bore":0,"n":4,"slot":20}"#, Flat, "mpt.kind.slotted"),
            c("metalPart", r#"{"kind":"tee","bore":0,"h":100,"n":2,"radius":5,"edge":14}"#, Flat, "mpt.kind.tee"),
            c("metalPart", r#"{"kind":"cross","bore":0,"n":2,"radius":5,"edge":14}"#, Flat, "mpt.kind.cross"),
        ]),
    ),
    (
        "tubecut",
        Pic::Gens(4, 0.8, &[
            c("tubeCut", r#"{"end":{"kind":"straight"},"len":150}"#, Solid, "tbc.end.saddle"),
            c("tubeCut", r#"{"start":{"kind":"miter"},"end":{"kind":"miter","turn":180},"len":150}"#, Solid, "tbc.end.miter"),
            c("tubeCut", r#"{"shape":"box","start":{"kind":"straight"},"end":{"kind":"miter","turn":180},"len":150,"n":1,"holes":[{"x":60,"face":2}]}"#, Solid, "tbc.shape.box"),
            c("tubeCut", r#"{"make":"paper","end":{"kind":"straight"},"len":150}"#, Flat, "tbc.make.paper"),
        ]),
    ),
    (
        "ledsign",
        Pic::Gens(4, 1.1, &[
            c("ledSign", "{}", Solid, "lsg.shape.arch"),
            c("ledSign", r#"{"shape":"rect","text":"Café","w":190,"h":90}"#, Solid, "lsg.shape.rect"),
            c("ledSign", r#"{"shape":"round","text":"Mia"}"#, Solid, "lsg.shape.round"),
            c("ledSign", r#"{"shape":"hexagon","text":"CNC"}"#, Solid, "lsg.shape.hexagon"),
        ]),
    ),
    (
        "ringart",
        Pic::Gens(4, 1.0, &[
            c("ringArt", "{}", Solid, "rga.shape.polygon"),
            c("ringArt", r#"{"shape":"flower","corners":8}"#, Solid, "rga.shape.flower"),
            c("ringArt", r#"{"shape":"square","rings":9,"twist":5,"heights":"out"}"#, Solid, "rga.shape.square"),
            c("ringArt", r#"{"shape":"star","corners":7,"rings":6,"width":11,"heights":"wave"}"#, Solid, "rga.shape.star"),
            c("ringArt", r#"{"shape":"heart","rings":6}"#, Solid, "form.heart"),
            c("ringArt", r#"{"shape":"clover","rings":7}"#, Solid, "form.clover"),
            c("ringArt", r#"{"shape":"drop","rings":7}"#, Solid, "form.drop"),
            c("ringArt", r#"{"shape":"egg","rings":7,"heights":"wave"}"#, Solid, "form.egg"),
        ]),
    ),
    (
        "soundart",
        Pic::Gens(3, 0.8, &[
            c("soundArt", "{}", Flat, "sna.style.bars"),
            c("soundArt", r#"{"style":"wave","make":"engrave","n":120}"#, Flat, "sna.style.wave"),
            c("soundArt", r#"{"style":"circle","h":150,"n":80}"#, Flat, "sna.style.circle"),
            c("soundArt", r#"{"style":"form","h":150,"n":60}"#, Flat, "sna.style.form"),
        ]),
    ),
    (
        "wordart",
        Pic::Gens(3, 1.0, &[
            c("wordArt", "{}", Flat, "wa.shape.heart"),
            c("wordArt", r#"{"shape":"cloud","font":"Pacifico","upper":false,"seed":4,"min":9}"#, Flat, "wa.shape.cloud"),
            c("wordArt", r#"{"shape":"circle","h":240,"kind":"engrave","mix":85,"seed":2}"#, Flat, "wa.kind.engrave"),
        ]),
    ),
    ("tiles", Pic::Gens(1, 0.4, &[c("wordTiles", r#"{"words":"Emma\nMax\nMila","line1":"Familie","line2":"2026"}"#, Flat, ""), c("wordTiles", r#"{"shape":"house","words":"Emma\nMax\nMila","line1":"Familie","line2":"2026"}"#, Flat, "form.house")])),
    (
        "names",
        Pic::Gens(2, 0.42, &[
            c("nameGen", r#"{"text":"Emma","connect":"baseline"}"#, Flat, "ng.con.baseline"),
            c("nameGen", r#"{"text":"Emma","connect":"outline","syms":[]}"#, Flat, "ng.con.outline"),
        ]),
    ),
    ("birth", Pic::Gens(2, 1.0, &[c("birth", r#"{"name":"Milo"}"#, Flat, ""), c("birth", r#"{"name":"Anna","motifs":["flower","butterfly"]}"#, Flat, "")])),
    (
        "mandala",
        Pic::Gens(4, 1.0, &[
            c("mandala", r#"{"edge":"petals","center":"flower"}"#, Flat, "mand.edge.petals"),
            c("mandala", r#"{"edge":"zigzag","center":"star","motif":"diamond"}"#, Flat, "mand.edge.zigzag"),
            c("mandala", r#"{"edge":"lace","center":"dots","motif":"drop"}"#, Flat, "mand.edge.lace"),
            c("mandala", r#"{"edge":"round","center":"hole","motif":"arch"}"#, Flat, "mand.edge.round"),
            c("mandala", r#"{"form":"heart"}"#, Flat, "form.heart"),
            c("mandala", r#"{"form":"star","n":10}"#, Flat, "form.star"),
            c("mandala", r#"{"form":"cat"}"#, Flat, "form.cat"),
            c("mandala", r#"{"form":"egg","motif":"petal"}"#, Flat, "form.egg"),
        ]),
    ),
    (
        "puzzle",
        Pic::Gens(4, 0.85, &[
            c("puzzle", r#"{"w":100,"h":80,"cols":5,"rows":4,"shape":"rect"}"#, Flat, "pz.shape.rect"),
            c("puzzle", r#"{"w":100,"h":80,"cols":5,"rows":4,"shape":"rounded"}"#, Flat, "pz.shape.rounded"),
            c("puzzle", r#"{"w":100,"h":80,"cols":5,"rows":4,"shape":"oval"}"#, Flat, "pz.shape.oval"),
            c("puzzle", r#"{"w":100,"h":85,"cols":5,"rows":4,"shape":"heart"}"#, Flat, "pz.shape.heart"),
        ]),
    ),
    (
        "gear",
        Pic::Gens(3, 1.0, &[
            c("gear", r#"{"kind":"spur"}"#, Flat, "gear.kind.spur"),
            c("gear", r#"{"kind":"ring"}"#, Flat, "gear.kind.ring"),
            c("gear", r#"{"kind":"planet"}"#, Flat, "gear.kind.planet"),
            c("gear", r#"{"kind":"rack"}"#, Flat, "gear.kind.rack"),
            c("gear", r#"{"kind":"pulley"}"#, Flat, "gear.kind.pulley"),
            c("gear", r#"{"kind":"sprocket"}"#, Flat, "gear.kind.sprocket"),
        ]),
    ),
    (
        "hinge",
        Pic::Gens(3, 0.85, &[
            c("hinge", r#"{"pattern":"lines","width":50,"height":40,"length":34,"spacing":3,"cut":12}"#, Flat, "hinge.pattern.lines"),
            c("hinge", r#"{"pattern":"wave","width":50,"height":40,"length":34,"spacing":3,"cut":12}"#, Flat, "hinge.pattern.wave"),
            c("hinge", r#"{"pattern":"slots","width":50,"height":40,"length":34,"spacing":3,"cut":12}"#, Flat, "hinge.pattern.slots"),
            c("hinge", r#"{"pattern":"zigzag","width":50,"height":40,"length":34,"spacing":3,"cut":12}"#, Flat, "hinge.pattern.zigzag"),
            c("hinge", r#"{"pattern":"diamond","width":50,"height":40,"length":34,"spacing":3,"cut":12}"#, Flat, "hinge.pattern.diamond"),
            c("hinge", r#"{"pattern":"lens","width":50,"height":40,"length":34,"spacing":3,"cut":12}"#, Flat, "hinge.pattern.lens"),
        ]),
    ),
    (
        "joint",
        Pic::Gens(2, 0.6, &[
            c("joint", r#"{"kind":"finger","tool":4}"#, Flat, "joint.kind.finger"),
            c("joint", r#"{"kind":"dovetail"}"#, Flat, "joint.kind.dovetail"),
            c("joint", r#"{"kind":"tenon","count":3}"#, Flat, "joint.kind.tenon"),
            c("joint", r#"{"kind":"cross","count":2}"#, Flat, "joint.kind.cross"),
            c("joint", r#"{"kind":"puzzle","count":3}"#, Flat, "joint.kind.puzzle"),
            c("joint", r#"{"kind":"key","count":3}"#, Flat, "joint.kind.key"),
        ]),
    ),
    (
        "vent",
        Pic::Gens(4, 1.0, &[
            c("vent", r#"{"width":80,"height":80,"pattern":"hex","size":9}"#, Flat, "vent.pattern.hex"),
            c("vent", r#"{"width":80,"height":80,"pattern":"round","shape":"circle","size":7}"#, Flat, "vent.pattern.round"),
            c("vent", r#"{"width":80,"height":80,"pattern":"square","size":8}"#, Flat, "vent.pattern.square"),
            c("vent", r#"{"width":80,"height":80,"pattern":"slot","size":6}"#, Flat, "vent.pattern.slot"),
            c("vent", r#"{"width":80,"height":80,"pattern":"star","size":10,"web":1}"#, Flat, "vent.pattern.star"),
            c("vent", r#"{"width":80,"height":80,"pattern":"scales","size":9}"#, Flat, "vent.pattern.scales"),
            c("vent", r#"{"width":80,"height":80,"pattern":"voronoi","size":9}"#, Flat, "vent.pattern.voronoi"),
            c("vent", r#"{"width":80,"height":80,"pattern":"image","size":4,"web":0.8,"min":0.8,"mountD":0}"#, Flat, "vent.pattern.image"),
        ]),
    ),
    (
        "scale",
        Pic::Gens(3, 0.9, &[
            c("scale", r#"{"kind":"clock"}"#, Flat, "scale.kind.clock"),
            c("scale", r#"{"kind":"protractor"}"#, Flat, "scale.kind.protractor"),
            c("scale", r#"{"kind":"ruler","length":80}"#, Flat, "scale.kind.ruler"),
            c("scale", r#"{"kind":"set45","length":100}"#, Flat, "scale.kind.set45"),
            c("scale", r#"{"kind":"disc","diameter":120,"centerHole":6}"#, Flat, "scale.kind.disc"),
            c("scale", r#"{"kind":"dial","diameter":60,"centerHole":7}"#, Flat, "scale.kind.dial"),
        ]),
    ),
    (
        "qr",
        Pic::Gens(4, 0.9, &[
            c("qrCode", "{}", Flat, "qr.kind.qr"),
            c("qrCode", r#"{"kind":"datamatrix","text":"CNC-2026-0042","size":30}"#, Flat, "qr.kind.datamatrix"),
            c("qrCode", r#"{"kind":"code128","text":"CNC-2026","size":50,"height":25}"#, Flat, "qr.kind.code128"),
            c("qrCode", r#"{"kind":"ean13","text":"400638133393","size":45,"height":25}"#, Flat, "qr.kind.ean13"),
            c("qrCode", r#"{"form":"sign","size":60,"sign":{"text":"CNC Craft"}}"#, Flat, "qr.form.sign"),
            c("qrCode", r#"{"form":"stand","size":60,"sign":{"text":"CNC Craft"}}"#, Solid, "qr.form.stand"),
        ]),
    ),
    (
        "small",
        Pic::Gens(3, 0.8, &[
            c("label", r#"{"text":"Werkstatt"}"#, Flat, "tip.cmd.label"),
            c("keychain", r#"{"text":"Anna"}"#, Flat, "tip.cmd.keychain"),
            c("frame", r#"{"photoW":60,"photoH":80,"style":"petals"}"#, Part(0), "tip.cmd.frame"),
        ]),
    ),
    (
        "ownparts",
        Pic::Gens(4, 0.9, &[
            c("own", r#"{"id":"boltcircle"}"#, Flat, "tpl.part.boltcircle"),
            c("own", r#"{"id":"corners"}"#, Flat, "tpl.part.corners"),
            c("own", r#"{"id":"panel"}"#, Flat, "tpl.part.panel"),
            c("own", r#"{"id":"polyframe"}"#, Flat, "tpl.part.polyframe"),
            c("own", r#"{"id":"slot"}"#, Flat, "tpl.part.slot"),
            c("own", r#"{"id":"belt"}"#, Flat, "tpl.part.belt"),
            c("own", r#"{"id":"wheel"}"#, Flat, "tpl.part.wheel"),
            c("own", r#"{"id":"clamp"}"#, Flat, "tpl.part.clamp"),
            c("own", r#"{"id":"clamp2"}"#, Flat, "tpl.part.clamp2"),
            c("own", r#"{"id":"tongue"}"#, Flat, "tpl.part.tongue"),
            c("own", r#"{"id":"dome"}"#, Flat, "tpl.part.dome"),
            c("own", r#"{"id":"archwindow"}"#, Flat, "tpl.part.archwindow"),
            c("own", r#"{"id":"scurve"}"#, Flat, "tpl.part.scurve"),
            c("own", r#"{"id":"spiral"}"#, Flat, "tpl.part.spiral"),
            c("own", r#"{"id":"board"}"#, Flat, "tpl.part.board"),
            c("own", r#"{"id":"ratchet"}"#, Flat, "tpl.part.ratchet"),
            c("own", r#"{"id":"camclamp"}"#, Flat, "tpl.part.camclamp"),
            c("own", r#"{"id":"bowtie"}"#, Flat, "tpl.part.bowtie"),
            c("own", r#"{"id":"track"}"#, Flat, "tpl.part.track"),
            c("own", r#"{"id":"maze"}"#, Flat, "tpl.part.maze"),
            c("own", r#"{"id":"spiro"}"#, Flat, "tpl.part.spiro"),
            c("own", r#"{"id":"clockgear"}"#, Flat, "tpl.part.clockgear"),
            c("own", r#"{"id":"escapement"}"#, Flat, "tpl.part.escapement"),
            c("own", r#"{"id":"mounts"}"#, Flat, "tpl.part.mounts"),
        ]),
    ),
];

/// Bild zu einem Namen
#[cfg(test)]
pub fn pic(name: &str) -> Option<&'static Pic> {
    PICS.iter().find(|(n, _)| *n == name).map(|(_, p)| p)
}
/// Name in einer Zeile `![name]`
pub fn marker(line: &str) -> Option<&str> {
    line.trim().strip_prefix("![")?.strip_suffix(']')
}

/// Höchstzahl gehaltener Texturen; darüber wird beim Blättern aufgeräumt
const KEEP: usize = 90;

type Key = (&'static str, usize);
/// Fertige Bilder und laufende Aufträge (`None` = wird gerechnet, `Some(None)` = kein Bild)
pub struct Pics {
    tex: HashMap<Key, Option<Option<egui::TextureHandle>>>,
    send: Sender<(Key, Option<ColorImage>)>,
    get: Receiver<(Key, Option<ColorImage>)>,
}
impl Default for Pics {
    fn default() -> Self {
        let (send, get) = channel();
        Pics { tex: HashMap::new(), send, get }
    }
}

fn webp(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::WebP).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}
/// Zeichnung mit ihren Grundfarben (Linien hell, Flächen Holz und Metall)
fn art(h: f32, svg: &str, w: u32) -> Option<ColorImage> {
    crate::icons::raster_rect(svg, 640.0, w, (w as f32 * h / 640.0).round() as u32)
}
/// Platz für eine Beschriftung: bis zur Mitte zwischen ihr und der nächsten auf gleicher Höhe, sonst bis zum Rand
fn label_width(labels: &[(f32, f32, &str)], i: usize) -> f32 {
    let (x, y, _) = labels[i];
    let near = labels.iter().enumerate().filter(|(k, l)| *k != i && (l.1 - y).abs() < 30.0).map(|(_, l)| (l.0 - x).abs());
    near.fold(2.0 * x.min(640.0 - x), f32::min) - 8.0
}

impl Pics {
    /// beim Wechsel der Seite: alte Bilder loslassen, wenn es zu viele werden
    pub fn tidy(&mut self) {
        if self.tex.len() > KEEP {
            self.tex.retain(|_, t| t.is_none());
        }
    }
    /// fehlende Bilder in einem eigenen Faden rechnen
    fn order(&mut self, ctx: &egui::Context, jobs: Vec<(Key, Box<dyn FnOnce() -> Option<ColorImage> + Send>)>) {
        let jobs: Vec<_> = jobs.into_iter().filter(|(k, _)| !self.tex.contains_key(k)).collect();
        if jobs.is_empty() {
            return;
        }
        for (k, _) in &jobs {
            self.tex.insert(*k, None);
        }
        let (send, ctx) = (self.send.clone(), ctx.clone());
        std::thread::spawn(move || {
            for (k, f) in jobs {
                let img = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(None);
                if send.send((k, img)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
    }
    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok((k, img)) = self.get.try_recv() {
            let t = img.map(|i| ctx.load_texture(format!("hb-{}-{}", k.0, k.1), i, egui::TextureOptions::LINEAR));
            self.tex.insert(k, Some(t));
        }
    }
    fn paint(&self, p: &egui::Painter, k: Key, r: Rect) {
        if let Some(Some(Some(t))) = self.tex.get(&k) {
            p.image(t.id(), r, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
    }

    /// Bild `name` in der Breite `w` zeigen; `true` = angeklickt (Bilder vom Programm: groß zeigen)
    pub fn show(&mut self, ui: &mut egui::Ui, tx: &Texts, name: &str, w: f32) -> bool {
        let Some((id, pic)) = PICS.iter().find(|(n, _)| *n == name).map(|(n, p)| (*n, p)) else { return false };
        let ctx = ui.ctx().clone();
        self.receive(&ctx);
        let sharp = ctx.pixels_per_point().clamp(1.0, 2.0);
        ui.add_space(4.0);
        let mut hit = false;
        match pic {
            Pic::Gens(cols, aspect, cells) => {
                const GAP: f32 = 8.0;
                let side = ((w - (*cols as f32 - 1.0) * GAP) / *cols as f32).floor();
                let named = cells.iter().any(|c| !c.3.is_empty());
                let (iw, ih) = (side - 12.0, (side - 12.0) * aspect);
                let px = (iw * sharp).round() as u32;
                self.order(&ctx, cells.iter().enumerate().map(|(i, c)| ((id, i), cell_job(c, *aspect, px))).collect());
                for (row, chunk) in cells.chunks(*cols).enumerate() {
                    // Höhe der Namen: die höchste der Reihe
                    let names: Vec<_> = chunk.iter().map(|c| ui.painter().layout(name_of(tx, c.3), theme::font(9.8, W::Regular), MUTED, side - 8.0)).collect();
                    let nh = names.iter().map(|g| g.size().y).fold(0.0, f32::max);
                    let h = ih + 12.0 + if named { nh + 6.0 } else { 0.0 };
                    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                    for (i, g) in names.into_iter().enumerate() {
                        let card = Rect::from_min_size(r.min + vec2(i as f32 * (side + GAP), 0.0), vec2(side, h));
                        ui.painter().rect(card, 7, BG_INPUT, Stroke::new(1.0, BORDER), StrokeKind::Inside);
                        self.paint(ui.painter(), (id, row * cols + i), Rect::from_min_size(card.min + vec2(6.0, 6.0), vec2(iw, ih)));
                        let at = egui::pos2(card.center().x - g.size().x / 2.0, card.max.y - 5.0 - nh);
                        ui.painter().galley(at, g, MUTED);
                    }
                    ui.add_space(GAP);
                }
            }
            Pic::List(rows) => {
                const SIDE: f32 = 104.0;
                let px = (SIDE * sharp).round() as u32;
                self.order(&ctx, rows.iter().enumerate().filter(|(_, r)| !r.0 .0.is_empty()).map(|(i, r)| ((id, i), cell_job(&r.0, 1.0, px))).collect());
                for (i, (c, text)) in rows.iter().enumerate() {
                    if c.0.is_empty() {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(name_of(tx, c.3)).font(theme::font(13.5, W::Bold)).color(TEXT));
                        ui.add_space(4.0);
                        continue;
                    }
                    let tw = w - SIDE - 34.0;
                    let head = ui.painter().layout(name_of(tx, c.3), theme::font(12.0, W::Bold), TEXT, tw);
                    let body = ui.painter().layout(tx.t(text), theme::font(11.2, W::Regular), TEXT.gamma_multiply(0.85), tw);
                    let h = (head.size().y + 3.0 + body.size().y + 16.0).max(SIDE + 12.0);
                    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                    ui.painter().rect(r, 7, BG_INPUT, Stroke::new(1.0, BORDER), StrokeKind::Inside);
                    self.paint(ui.painter(), (id, i), Rect::from_min_size(egui::pos2(r.min.x + 6.0, r.center().y - SIDE / 2.0), vec2(SIDE, SIDE)));
                    let x = r.min.x + SIDE + 22.0;
                    let y = r.center().y - (head.size().y + 3.0 + body.size().y) / 2.0;
                    let hh = head.size().y;
                    ui.painter().galley(egui::pos2(x, y), head, TEXT);
                    ui.painter().galley(egui::pos2(x, y + hh + 3.0), body, TEXT);
                    ui.add_space(6.0);
                }
            }
            Pic::Art(h, body, labels) => {
                let (h, body) = (*h, *body);
                let px = (w * sharp).round() as u32;
                self.order(&ctx, vec![((id, 0), Box::new(move || art(h, body, px)))]);
                let k = w / 640.0;
                let (r, _) = ui.allocate_exact_size(vec2(w, h * k), Sense::hover());
                ui.painter().rect(r, 7, BG_INPUT, Stroke::new(1.0, BORDER), StrokeKind::Inside);
                self.paint(ui.painter(), (id, 0), r);
                for (i, (x, y, key)) in labels.iter().enumerate() {
                    let mut job = egui::text::LayoutJob::simple(name_of(tx, key), theme::font(10.4, W::Semi), TEXT, label_width(labels, i) * k);
                    job.halign = egui::Align::Center;
                    let g = ui.painter().layout_job(job);
                    ui.painter().galley(r.min + vec2(*x, *y) * k - vec2(0.0, g.size().y / 2.0), g, TEXT);
                }
                ui.add_space(4.0);
            }
            Pic::Shot(de, en) => {
                let german = tx.lang == "de";
                let bytes: &'static [u8] = if german { de } else { en };
                let k = (id, german as usize);
                self.order(&ctx, vec![(k, Box::new(move || webp(bytes)))]);
                let aspect = match self.tex.get(&k) {
                    Some(Some(Some(t))) => t.resolution()[1] as f32 / t.resolution()[0].max(1) as f32,
                    _ => 0.62,
                };
                let (r, resp) = ui.allocate_exact_size(vec2(w, w * aspect), Sense::click());
                self.paint(ui.painter(), k, r);
                ui.painter().rect_stroke(r, 4, Stroke::new(1.0, BORDER), StrokeKind::Inside);
                hit = resp.on_hover_cursor(egui::CursorIcon::ZoomIn).clicked();
                ui.add_space(4.0);
            }
        }
        ui.add_space(4.0);
        hit
    }
    /// Bild vom Programm so groß wie möglich über allem; `false` = zumachen
    pub fn big(&mut self, ctx: &egui::Context, tx: &Texts, name: &str) -> bool {
        let Some(id) = PICS.iter().find(|(n, _)| *n == name).map(|(n, _)| *n) else { return false };
        let Some(Some(Some(t))) = self.tex.get(&(id, (tx.lang == "de") as usize)) else { return false };
        let room = ctx.content_rect().size() * 0.94;
        let s = t.resolution_vec2();
        let k = (room.x / s.x).min(room.y / s.y);
        let out = egui::Modal::new(egui::Id::unique("handbook-big")).frame(egui::Frame::NONE).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(s * k, Sense::click());
            ui.painter().image(t.id(), r, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
            resp.on_hover_cursor(egui::CursorIcon::ZoomOut).clicked()
        });
        !(out.inner || out.should_close())
    }
}

/// Text unter einem Bild: ohne Symbole; von einem Hinweis („Name: Erklärung“) nur der Name
fn name_of(tx: &Texts, key: &str) -> String {
    if key.is_empty() {
        return String::new();
    }
    super::handbook::name_text(tx, key)
}
fn cell_job(c: &'static Cell, aspect: f32, px: u32) -> Box<dyn FnOnce() -> Option<ColorImage> + Send> {
    Box::new(move || thumbs::shot(c.0, c.1, c.2, aspect, px))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// every text under a picture exists, and every picture really shows something
    #[test]
    fn every_picture_can_be_drawn() {
        let tx = Texts::new("en");
        let (tx, check_tx) = (&tx, &tx);
        let check = |name: &str, c: &'static Cell, aspect: f32| {
            assert!(c.3.is_empty() || check_tx.has_key(c.3), "{name}: text {}", c.3);
            if !c.0.is_empty() {
                let img = thumbs::shot(c.0, c.1, c.2, aspect, 96).unwrap_or_else(|| panic!("{name}: no picture for {} {}", c.0, c.1));
                assert!(img.pixels().iter().filter(|p| p.a() > 60).count() > 60, "{name}: {} {} is empty", c.0, c.1);
            }
        };
        std::thread::scope(|s| {
            for (name, p) in PICS {
                let check = &check;
                s.spawn(move || match p {
                    Pic::Gens(cols, aspect, cells) => {
                        assert!(*cols > 0 && cells.len() >= *cols, "{name}: not even one full row");
                        cells.iter().for_each(|c| check(name, c, *aspect));
                    }
                    Pic::List(rows) => rows.iter().for_each(|(c, t)| {
                        assert!(t.is_empty() || tx.has_key(t), "{name}: text {t}");
                        check(name, c, 1.0);
                    }),
                    Pic::Art(h, body, labels) => {
                        let img = art(*h, body, 320).unwrap_or_else(|| panic!("{name}: broken drawing"));
                        assert!(img.pixels().iter().filter(|p| p.a() > 60).count() > 300, "{name}: empty drawing");
                        for (x, y, k) in *labels {
                            assert!(tx.has_key(k), "{name}: text {k}");
                            assert!((0.0..=640.0).contains(x) && (0.0..=*h).contains(y), "{name}: {k} lies outside");
                        }
                    }
                    Pic::Shot(de, en) => {
                        for b in [de, en] {
                            assert!(webp(b).is_some_and(|i| i.resolution()[0] >= 640), "{name}: broken picture");
                            assert!(b.len() < 160_000, "{name}: {} bytes", b.len());
                        }
                    }
                });
            }
        });
    }

    #[test]
    fn markers() {
        assert_eq!(marker("![box]"), Some("box"));
        assert_eq!(marker("Text ![box]"), None);
        assert!(pic("box").is_some() && pic("nix").is_none());
    }
}
