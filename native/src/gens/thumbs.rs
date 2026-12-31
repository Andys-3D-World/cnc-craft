//! BILDER STATT NAMEN: Wo eine Auswahl eine Form meint (Anhänger, Muster, Kisten-Arten …), zeigt sie kleine Bilder. Jedes
//! Bild ist echt: der Generator wird mit genau diesem Wert gerechnet und verkleinert gezeichnet – nichts ist von Hand
//! gemalt und nichts kann veralten. Gerechnet wird einmal je Programmlauf, neben dem Fenster in einem eigenen Faden.
use super::{box3d, form, look, Ctx, Out, XY};
use crate::theme::{self, ACCENT, BG_INPUT, BORDER, MUTED, TEXT};
use eframe::egui::{self, Color32, ColorImage, Rect, Vec2};
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::{Mutex, OnceLock};

/// was aufs Bild kommt
#[derive(Clone, Copy, PartialEq)]
pub enum View {
    /// alle Teile, wie sie liegen
    Flat,
    /// nur das Teil mit dieser Nummer
    Part(usize),
    /// nur die Mitte ganz oben am ersten Teil, sonst wäre ein kleiner Anhänger nicht zu erkennen
    Head,
    /// gleich große Schichten übereinander, die letzte hinten
    Stack,
    /// die fertige Kiste
    Solid,
}
/// gesteckte Teile aus kit.rs: im Bild Teil für Teil gemalt
const KITS: [&str; 49] = ["gardenStake", "shelf", "candleArch", "mobile", "trellis", "clampKit", "shopGauge", "easel", "spinTop", "fourRow", "villageHouse", "petBowl", "cutBoard", "cleat", "vehicle", "jewelStand", "rollHolder", "brainGame", "animals", "laptopStand", "eggStand", "loom", "adventCal", "moneyBox", "headphoneStand", "medalHanger", "napkinHolder", "bitHolder", "diceTower", "placeCard", "windSpinner", "penHolder", "cableHolder", "plantStand", "marbleRun", "tierStand", "teaLight", "bookEnds", "wineRack", "phoneStand", "perpCal", "lamp", "gameBoard", "coatRack", "tray", "gardenHouse", "coasters", "stool", "fireBasket"];
/// hier bringt die Auswahl eigene Maße mit (Schlüsselbrett 240 breit, Garderobe 600): zuerst nur sie laden,
/// sonst zeigen beide Bilder dieselben Maße
const TEMPLATES: [&str; 35] = ["loom", "adventCal", "tierStand", "gardenStake", "tray", "fireBasket", "fourRow", "shelf", "bookEnds", "marbleRun", "rollHolder", "mobile", "trellis", "clampKit", "shopGauge", "easel", "villageHouse", "petBowl", "cleat", "vehicle", "jewelStand", "brainGame", "animals", "laptopStand", "eggStand", "bitHolder", "windSpinner", "coatRack", "gardenHouse", "stool", "teaLight", "wineRack", "penHolder", "cableHolder", "plantStand"];
struct Job {
    gen: &'static str,
    /// Feld in den gespeicherten Werten (mit Punkt: eine Ebene tiefer)
    field: &'static str,
    /// feste Werte für das Bild
    base: &'static str,
    view: View,
}

fn job(id: &str) -> Option<Job> {
    let j = |gen, field, base, view| Some(Job { gen, field, base, view });
    const ORN: &str = r#"{"theme":"all","text":"","size":80}"#;
    const BIRD: &str = r#"{"kind":"ornament","ornament":{"kind":"ornament","w":40.0,"d":34.0,"h":32.0,"t":3.0,"finger":8.0,"kerf":0.0,"pitch":45.0,"overhang":4.0,"hole":14.0,"perch":false,"hang":false,"entrance":"circle","hanger":"ring","base":"rect","frame":true,"baseMargin":5.0,"roofTabs":true,"roofEdge":"plain","edgeCount":0.0}}"#;
    match id {
        "orn-shape" => j("ornament", "shape", ORN, View::Part(0)),
        "orn-topper" => j("ornament", "topper", ORN, View::Part(0)),
        "orn-deco" => j("ornament", "deco", ORN, View::Part(0)),
        "orn-scene" => j("ornament", "scene", r#"{"theme":"all","text":"","size":80,"layers":2}"#, View::Stack),
        "so-shape" => j("slotOrnament", "shape", r#"{"theme":"all"}"#, View::Part(0)),
        "so-deco" => j("slotOrnament", "deco", r#"{"theme":"all","shape":"ball"}"#, View::Part(0)),
        // null: Rahmen, Figur und Schmuck kommen aus dem Anlass
        "ds-occ" => j("standee", "occasion", r#"{"text":"","photo":"none","frame":null,"figure":null,"deco":null}"#, View::Part(0)),
        "ds-frame" => j("standee", "frame", r#"{"figure":"none","deco":"none","text":"","photo":"none"}"#, View::Part(0)),
        "ds-fig" => j("standee", "figure", r#"{"frame":"circle","deco":"none","text":"","photo":"none"}"#, View::Part(0)),
        "ds-fig2" => j("standee", "figure2", r#"{"frame":"circle","figure":"none","deco":"none","text":"","photo":"none"}"#, View::Part(0)),
        "ds-deco" => j("standee", "deco", r#"{"frame":"circle","figure":"none","text":"","photo":"none","size":60}"#, View::Part(0)),
        "sw-pattern" => j("slatWall", "pattern", r#"{"w":300,"h":300,"n":14,"t":8,"dMin":15,"dMax":70,"back":"none","soft":4,"picSize":100,"slatPic":"26x22:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAEKKKCAAAAAAAAAChAAAAAAAHh0_____xeHAAAAAS4_AAAAAAg9_________8aAAHq___AAAAAl_ss__________gc8___hAAAAQ_4AA2______________vCAAAAl_9VS9_____________6FAAAAAl__________________6FAAAAAQ___________________vCAAAAAl_____________gc8___hAAAAAAg9_________8aAAHq___AAAAAAAHh0_____xeHAAAAAS4_AAAAAAAAAAEKKKCAAAAAAAAAChAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"}"#, View::Solid),
        "sw-shape" => j("slatWall", "shape", r#"{"w":300,"h":300,"n":14,"t":8,"dMin":15,"dMax":50,"back":"none"}"#, View::Solid),
        "wg-foil" => j("wingRibs", "foil", r#"{"root":160,"te":2,"spar":"none","holes":"none","numbers":false}"#, View::Part(0)),
        "wg-spar" => j("wingRibs", "spar", r#"{"root":90,"tip":90,"te":3,"holes":"none","numbers":false,"stripH":3}"#, View::Part(0)),
        "wg-holes" => j("wingRibs", "holes", r#"{"root":140,"tip":140,"te":3,"numbers":false}"#, View::Part(0)),
        "pg-grid" => j("pegWall", "grid", r#"{"w":170,"h":170,"hooks":0,"shelves":0,"racks":0}"#, View::Part(0)),
        "lmp-kind" => j("lamp", "kind", r#"{"pattern":"window"}"#, View::Solid),
        "gmb-game" => j("gameBoard", "game", r#"{"size":260,"men":false}"#, View::Part(0)),
        "crk-kind" => j("coatRack", "kind", "{}", View::Solid),
        "wtr-kind" => j("tray", "kind", "{}", View::Solid),
        "wtr-shape" => j("tray", "shape", r#"{"w":200,"d":170,"grip":"none","layers":1}"#, View::Stack),
        "wtr-grip" => j("tray", "grip", r#"{"w":200,"d":140,"layers":1}"#, View::Part(1)),
        "gdh-kind" => j("gardenHouse", "kind", "{}", View::Solid),
        "clk-shape" => j("wallClock", "shape", r#"{"nums":"none","wreath":"none","minutes":false,"marks":"strokes"}"#, View::Part(0)),
        "clk-nums" => j("wallClock", "nums", r#"{"wreath":"none","minutes":false,"numH":38}"#, View::Part(0)),
        "clk-marks" => j("wallClock", "marks", r#"{"nums":"none","wreath":"none"}"#, View::Part(0)),
        "cst-shape" => j("coasters", "shape", r#"{"design":"plain"}"#, View::Part(0)),
        "cst-design" => j("coasters", "design", r#"{"theme":"love","text":"Emma","hole":18}"#, View::Part(0)),
        "grw-top" => j("growthChart", "top", r#"{"parts":1,"from":60,"to":85,"text":"","theme":"none"}"#, View::Part(0)),
        "sto-kind" => j("stool", "kind", "{}", View::Solid),
        "gst-kind" => j("gardenStake", "kind", r#"{"names":"Emma, Ben","theme":"summer","n":1}"#, View::Solid),
        "gst-cross" => j("gardenStake", "form", r#"{"kind":"cross","pole":20,"spike":30}"#, View::Part(1)),
        "gst-shape" => j("gardenStake", "shape", r#"{"names":"Emma","theme":"none","spike":30}"#, View::Part(0)),
        "tir-kind" => j("tierStand", "kind", "{}", View::Solid),
        "tir-shape" => j("tierStand", "shape", r#"{"theme":"none"}"#, View::Part(4)),
        "tir-top" => j("tierStand", "top", r#"{"n":2,"low":200,"high":150,"gap":60,"theme":"none"}"#, View::Solid),
        "tlt-kind" => j("teaLight", "kind", r#"{"theme":"love"}"#, View::Solid),
        "tlt-form" => j("teaLight", "form", r#"{"kind":"stack","w":180}"#, View::Part(0)),
        "tlt-top" => j("teaLight", "top", r#"{"theme":"none"}"#, View::Part(0)),
        "bke-kind" => j("bookEnds", "kind", r#"{"plate":"motif","theme":"love"}"#, View::Solid),
        "bke-top" => j("bookEnds", "top", r#"{"plate":"plain"}"#, View::Part(6)),
        "bke-rib" => j("bookEnds", "rib", "{}", View::Part(2)),
        "bke-plate" => j("bookEnds", "plate", r#"{"theme":"love","text":"A"}"#, View::Part(6)),
        "pnh-kind" => j("penHolder", "kind", r#"{"cols":4,"theme":"love"}"#, View::Solid),
        "pnh-form" => j("penHolder", "form", r#"{"kind":"stack"}"#, View::Part(0)),
        "cbl-kind" => j("cableHolder", "kind", r#"{"n":3}"#, View::Solid),
        "pst-kind" => j("plantStand", "kind", r#"{"theme":"none"}"#, View::Solid),
        "pst-shape" => j("plantStand", "shape", r#"{"theme":"none"}"#, View::Part(2)),
        "phs-kind" => j("phoneStand", "kind", "{}", View::Solid),
        "lmp-shape" => j("lamp", "shape", r#"{"kind":"slats","slats":20}"#, View::Solid),
        "mrb-kind" => j("marbleRun", "kind", r#"{"n":3,"w":170,"rows":5,"cols":5,"theme":"none","head":0,"points":false}"#, View::Solid),
        "mrb-top" => j("marbleRun", "top", r#"{"kind":"curve","n":2,"theme":"none"}"#, View::Part(0)),
        "bth-kind" => j("bitHolder", "kind", r#"{"rows":"5 x 6\n4 x 8\n4 x 10","fill":"own","lab":0,"front":false}"#, View::Solid),
        "dct-kind" => j("diceTower", "kind", r#"{"theme":"none"}"#, View::Solid),
        "dct-shape" => j("diceTower", "shape", r#"{"kind":"tray","theme":"none","size":160,"wall":10,"big":10,"shelf":false}"#, View::Part(1)),
        "dct-case" => j("diceTower", "case", r#"{"kind":"vault"}"#, View::Part(1)),
        "fbk-kind" => j("fireBasket", "kind", r#"{"pattern":"none"}"#, View::Solid),
        "frw-kind" => j("fourRow", "kind", "{}", View::Solid),
        "sh-kind" => j("shelf", "kind", "{}", View::Solid),
        "dct-top" => j("diceTower", "top", r#"{"theme":"none","n":2,"tray":60}"#, View::Solid),
        "tkt-kind" => j("placeCard", "kind", r#"{"names":"Emma","to":1,"text":"","h":14}"#, View::Part(0)),
        "tkt-shape" => j("placeCard", "shape", r#"{"names":"Emma","spot":"none"}"#, View::Part(0)),
        "tkt-spot" => j("placeCard", "spot", r#"{"names":"Emma"}"#, View::Part(0)),
        "tkt-tag" => j("placeCard", "tag", r#"{"kind":"bottle","names":"Emma"}"#, View::Part(0)),
        "tkt-form" => j("placeCard", "form", r#"{"kind":"glass","names":"Emma"}"#, View::Part(0)),
        "wsp-kind" => j("windSpinner", "kind", r#"{"size":160,"n":4,"form":"heart"}"#, View::Solid),
        "wsp-top" => j("windSpinner", "top", r#"{"kind":"chime","tubes":3,"line":2}"#, View::Part(0)),
        "wsp-sail" => j("windSpinner", "sail", r#"{"kind":"chime","cut":"none"}"#, View::Part(2)),
        "wsp-cut" => j("windSpinner", "cut", r#"{"kind":"chime"}"#, View::Part(2)),
        "wsp-form" => j("windSpinner", "form", r#"{"kind":"bend","size":160,"n":3,"core":"same","ring":11,"link":6}"#, View::Part(0)),
        "wsp-core" => j("windSpinner", "core", r#"{"kind":"bend","size":160,"n":2,"ring":11,"link":6}"#, View::Part(0)),
        "mny-body" => j("moneyBox", "body", r#"{"theme":"none"}"#, View::Solid),
        "mny-win" => j("moneyBox", "window", r#"{"body":"frame","theme":"none"}"#, View::Part(0)),
        "hph-kind" => j("headphoneStand", "kind", "{}", View::Solid),
        "hph-body" => j("headphoneStand", "body", "{}", View::Part(0)),
        "mdl-kind" => j("medalHanger", "kind", r#"{"w":220,"sport":"none"}"#, View::Solid),
        "mdl-top" => j("medalHanger", "top", r#"{"w":220,"sport":"none","screw":0}"#, View::Part(0)),
        "mdl-sport" => j("medalHanger", "sport", r#"{"kind":"plate","w":150,"head":110,"rows":1,"pitch":20,"bar":6,"screw":0}"#, View::Part(0)),
        "lps-kind" => j("laptopStand", "kind", "{}", View::Solid),
        "egg-kind" => j("eggStand", "kind", "{}", View::Solid),
        "egg-edge" => j("eggStand", "edge", r#"{"kind":"cup","nx":1}"#, View::Part(0)),
        "wlm-kind" => j("loom", "kind", r#"{"w":150,"h":170,"pitch":14,"notch":3,"shuttles":0,"needle":false,"comb":false,"heddle":false}"#, View::Solid),
        "veh-kind" => j("vehicle", "kind", "{}", View::Solid),
        "veh-wheel" => j("vehicle", "wheel", r#"{"kind":"car","cord":false}"#, View::Part(9)),
        "jwl-kind" => j("jewelStand", "kind", "{}", View::Solid),
        "jwl-tile" => j("jewelStand", "tile", r#"{"w":200,"h":180,"base":100,"levels":1}"#, View::Part(0)),
        "jwl-top" => j("jewelStand", "top", r#"{"kind":"board"}"#, View::Solid),
        "jwl-hang" => j("jewelStand", "hang", r#"{"kind":"board"}"#, View::Solid),
        "rol-kind" => j("rollHolder", "kind", "{}", View::Solid),
        "vil-kind" => j("villageHouse", "kind", "{}", View::Solid),
        "bwl-kind" => j("petBowl", "kind", "{}", View::Solid),
        "bwl-top" => j("petBowl", "top", "{}", View::Part(0)),
        "bwl-motif" => j("petBowl", "motif", "{}", View::Part(1)),
        "cbd-shape" => j("cutBoard", "shape", r#"{"hang":12}"#, View::Part(0)),
        "clt-kind" => j("cleat", "kind", "{}", View::Solid),
        "clt-rail" => j("cleat", "rail", r#"{"n":3,"len":160}"#, View::Solid),
        "wsg-kind" => j("shopGauge", "kind", "{}", View::Solid),
        "esl-kind" => j("easel", "kind", "{}", View::Solid),
        "esl-top" => j("easel", "top", r#"{"motif":"none"}"#, View::Part(2)),
        "esl-motif" => j("easel", "motif", r#"{"w":200,"h":180}"#, View::Part(2)),
        "spt-pattern" => j("spinTop", "pattern", r#"{"n":1}"#, View::Part(0)),
        "spt-form" => j("spinTop", "form", r#"{"n":1}"#, View::Part(0)),
        "spt-stem" => j("spinTop", "stem", r#"{"n":1}"#, View::Solid),
        // Steine: hinter zwei Platten, fünf Leisten, zwei Klötzen, Riegel und zwei Füßen
        "frw-a" => j("fourRow", "signA", r#"{"cols":4,"rows":4,"signB":"none"}"#, View::Part(12)),
        "frw-b" => j("fourRow", "signB", r#"{"cols":4,"rows":4,"signA":"none"}"#, View::Part(20)),
        "cda-shape" => j("candleArch", "shape", r#"{"layers":1,"scene":"none","hang":"none","candles":0,"w":200,"h":140}"#, View::Part(0)),
        "cda-scene" => j("candleArch", "scene", r#"{"layers":1,"hang":"none","candles":0,"w":160,"h":150,"rim":6,"foot":14}"#, View::Part(0)),
        "cda-hang" => j("candleArch", "hang", r#"{"layers":1,"scene":"none","candles":0,"w":160,"h":150,"rim":6,"foot":14}"#, View::Head),
        "mbl-kind" => j("mobile", "kind", "{}", View::Solid),
        "mbl-shape" => j("mobile", "shape", "{}", View::Part(0)),
        "trl-kind" => j("trellis", "kind", "{}", View::Solid),
        "trl-shape" => j("trellis", "shape", r#"{"stake":60}"#, View::Part(0)),
        "trl-pattern" => j("trellis", "pattern", r#"{"stake":40}"#, View::Part(0)),
        "clp-kind" => j("clampKit", "kind", "{}", View::Solid),
        "brn-kind" => j("brainGame", "kind", "{}", View::Solid),
        "anm-kind" => j("animals", "kind", "{}", View::Solid),
        "adv-kind" => j("adventCal", "kind", r#"{"tag":"tree"}"#, View::Solid),
        "adv-tag" => j("adventCal", "tag", r#"{"kind":"tags","days":4}"#, View::Part(0)),
        "npk-kind" => j("napkinHolder", "kind", r#"{"open":"s25"}"#, View::Solid),
        "npk-form" => j("napkinHolder", "form", r#"{"kind":"ring","n":1,"text":""}"#, View::Part(0)),
        "npk-top" => j("napkinHolder", "top", r#"{"look":"none"}"#, View::Part(1)),
        "npk-look" => j("napkinHolder", "look", "{}", View::Part(1)),
        "wnr-kind" => j("wineRack", "kind", r#"{"cols":2,"rows":2}"#, View::Solid),
        "pcal-kind" => j("perpCal", "kind", "{}", View::Solid),
        "osg-style" => j("oneSign", "style", r#"{"text":"ABC","h":70,"size":110,"bar":10,"side":8,"holes":"0"}"#, View::Part(0)),
        "osg-form" => j("oneSign", "form", r#"{"style":"form","text":"A","size":160,"bar":10,"holes":"0"}"#, View::Part(0)),
        "dv-way" => j("divider", "way", r#"{"width":160,"depth":120,"height":40,"cols":3,"rows":2}"#, View::Solid),
        "gtf-pattern" => j("gateFill", "pattern", r#"{"w":420,"h":420,"rim":22,"bar":13,"gap":42,"hole":0}"#, View::Part(0)),
        "gtf-top" => j("gateFill", "top", r#"{"pattern":"bars","w":420,"h":300,"rise":90,"rim":22,"bar":14,"gap":50,"hole":0}"#, View::Part(0)),
        "mpt-kind" => j("metalPart", "kind", r#"{"w":null,"h":null,"radius":null,"bore":null,"n":null,"hole":null,"edge":null,"slot":null}"#, View::Part(0)),
        "lsg-shape" => j("ledSign", "shape", r#"{"text":"","w":110,"h":100}"#, View::Part(0)),
        "rga-shape" => j("ringArt", "shape", r#"{"rings":4,"width":14,"gap":6,"size":160}"#, View::Part(0)),
        "rga-heights" => j("ringArt", "heights", r#"{"rings":7,"width":10,"gap":3,"size":170,"step":10}"#, View::Solid),
        "sna-style" => j("soundArt", "style", r#"{"n":24,"w":120,"h":70}"#, View::Part(0)),
        "sna-form" => j("soundArt", "form", r#"{"style":"form","n":24,"h":110}"#, View::Part(0)),
        "lstn-form" => j("letterStencil", "form", r#"{"what":"form","h":90,"margin":8,"holes":"0","marks":false}"#, View::Part(0)),
        "wa-shape" => j("wordArt", "shape", r#"{"words":"Love,Home,Joy,Hope,Fun","w":120,"h":120,"frame":4,"gap":1.2,"min":6}"#, View::Flat),
        "sb-shape" => j("shadowBox", "shape", r#"{"theme":"all"}"#, View::Stack),
        "sb-scene" => j("shadowBox", "scene", r#"{"theme":"all","shape":"arch"}"#, View::Stack),
        "lo-shape" => j("layerOrnament", "shape", r#"{"theme":"all","layers":2,"scene":"none","fill":"none"}"#, View::Part(0)),
        "lo-scene" => j("layerOrnament", "scene", r#"{"theme":"all","layers":2,"rim":"none","fill":"none"}"#, View::Part(1)),
        "ch-shape" => j("candyHolder", "shape", r#"{"theme":"all","build":"layers"}"#, View::Part(0)),
        "ch-topper" => j("candyHolder", "topper", r#"{"theme":"all","build":"layers"}"#, View::Part(0)),
        "ch-deco" => j("candyHolder", "deco", r#"{"theme":"all","build":"layers"}"#, View::Part(0)),
        "fam-layout" => j("family", "layout", r#"{"size":160,"names":"Anna\nBen"}"#, View::Flat),
        "fam-motif" => j("family", "motif", r#"{"names":" \nA"}"#, View::Part(1)),
        "lt-shape" => j("letterTopper", "shape", r#"{"text":"A","mount":"none"}"#, View::Flat),
        "lt-edge" => j("letterTopper", "edge", r#"{"text":"A","mount":"none"}"#, View::Flat),
        "md-motif" => j("mandala", "motif", r#"{"rings":3}"#, View::Flat),
        "md-form" => j("mandala", "form", "{}", View::Flat),
        "md-edge" => j("mandala", "edge", r#"{"rings":2,"center":"none"}"#, View::Flat),
        "md-center" => j("mandala", "center", r#"{"rings":2}"#, View::Flat),
        "vt-shape" => j("vent", "shape", r#"{"width":80,"height":80,"size":9}"#, View::Flat),
        "vt-pat" => j("vent", "pattern", r#"{"width":60,"height":60,"size":8,"plate":true,"mountD":0}"#, View::Flat),
        // „Eigenes Bild“: ein gerechnetes Herz, 18 × 18 Punkte
        "vt-src" => j("vent", "source", r#"{"pattern":"image","width":60,"height":60,"margin":3,"size":4.4,"web":0.6,"min":0.8,"mountD":0,"holePic":"18x18:_____________-gQJ-5yAY7__zAAADMAAAP_-QAAAAAAAACf9AAAAAAAAABP8gAAAAAAAAAv8wAAAAAAAAA_9QAAAAAAAABf-QAAAAAAAACf_hAAAAAAAAHv_5AAAAAAAAn___UAAAAAAF____4wAAAAA-_____lAAAAXv______gAAI_________DPP_________-7_________________"}"#, View::Flat),
        "pz-shape" => j("puzzle", "shape", r#"{"w":100,"h":80,"cols":4,"rows":3}"#, View::Flat),
        "fb-style" => j("foldBox", "style", r#"{"width":80,"depth":50,"height":70,"flap":12}"#, View::Solid),
        "jt-kind" => j("joint", "kind", r#"{"count":3,"tool":0}"#, View::Flat),
        "hg-pat" => j("hinge", "pattern", r#"{"width":50,"height":40,"length":34,"spacing":3,"cut":12}"#, View::Flat),
        "sc-kind" => j("scale", "kind", "{}", View::Flat),
        "sp-shape" => j("keychain", "shape", r#"{"text":"","width":40,"height":26}"#, View::Flat),
        "lb-shape" => j("label", "shape", r#"{"text":"","width":60,"height":34,"radius":4,"holes":"0"}"#, View::Flat),
        "sp-style" => j("frame", "style", r#"{"photoW":60,"photoH":80}"#, View::Part(0)),
        "bx-type" => j("boxgen", "type", r#"{"h":80,"caddyUp":60}"#, View::Solid),
        "bx-form" => j("shapeBox", "kind", r#"{"w":220,"h":90}"#, View::Solid),
        "bh-kind" => j("birdhouse", "kind", "{}", View::Solid),
        "bh-edge" => j("birdhouse", "ornament.roofEdge", BIRD, View::Part(6)),
        "bh-ent" => j("birdhouse", "ornament.entrance", BIRD, View::Part(0)),
        "bh-hanger" => j("birdhouse", "ornament.hanger", BIRD, View::Part(8)),
        "bh-base" => j("birdhouse", "ornament.base", BIRD, View::Part(4)),
        "bx-grip" => j("boxgen", "grip", r#"{"type":"drawer","w":120,"d":90,"h":80}"#, View::Solid),
        "bx-lgrip" => j("boxgen", "lidGrip", r#"{"type":"lidbox","w":120,"d":90,"h":60}"#, View::Solid),
        "bx-sgrip" => j("boxgen", "sideGrip", r#"{"type":"open","w":130,"d":170,"h":110}"#, View::Solid),
        "bx-fcut" => j("boxgen", "fileCut", r#"{"type":"file","w":90,"d":240,"h":280}"#, View::Solid),
        "bx-bcut" => j("boxgen", "binCut", r#"{"type":"bin","w":120,"d":180,"h":100}"#, View::Solid),
        "bx-base" => j("boxgen", "base", r#"{"type":"kitflat","w":240,"d":160,"h":110,"baseh":40,"baseCut":"arch"}"#, View::Solid),
        "bx-flid" => j("boxgen", "flatLid", r#"{"type":"kitflat","w":240,"d":160,"h":90}"#, View::Solid),
        "ch-fill" => j("candyHolder", "fill", r#"{"theme":"all","build":"layers"}"#, View::Part(0)),
        "ch-build" => j("candyHolder", "build", r#"{"theme":"all","shape":"heart"}"#, View::Flat),
        "ch-hang" => j("candyHolder", "hanger", r#"{"theme":"all","build":"layers"}"#, View::Part(0)),
        "orn-hang" => j("ornament", "hanger", ORN, View::Part(0)),
        "lo-hang" => j("layerOrnament", "hanger", r#"{"theme":"all","shape":"star","layers":2,"scene":"none","fill":"none"}"#, View::Part(0)),
        "lo-topper" => j("layerOrnament", "topper", r#"{"theme":"all","shape":"ball","layers":2,"scene":"none","fill":"none"}"#, View::Part(0)),
        "lo-rim" => j("layerOrnament", "rim", r#"{"theme":"all","shape":"ball","layers":2,"scene":"none","fill":"none"}"#, View::Part(1)),
        "lo-sky" => j("layerOrnament", "sky", r#"{"theme":"all","shape":"ball","scene":"village","rim":"none","fill":"none"}"#, View::Stack),
        "sb-sky" => j("shadowBox", "sky", r#"{"theme":"all","shape":"arch","scene":"village"}"#, View::Stack),
        "sb-wall" => j("shapeBox", "wall", r#"{"kind":"heart","w":120,"h":70}"#, View::Solid),
        "lstn-holes" => j("letterStencil", "holes", r#"{"what":"form","form":"heart","h":90,"margin":14,"marks":false}"#, View::Part(0)),
        "osg-holes" => j("oneSign", "holes", r#"{"style":"form","text":"A","size":160,"bar":14}"#, View::Part(0)),
        "lt-mount" => j("letterTopper", "mount", r#"{"text":"A"}"#, View::Flat),
        "qr-form" => j("qrCode", "form", r#"{"text":"CNC"}"#, View::Flat),
        "sw-dir" => j("slatWall", "dir", r#"{"w":300,"h":300,"n":12,"t":10,"dMin":15,"dMax":70,"back":"none"}"#, View::Solid),
        "sw-back" => j("slatWall", "back", r#"{"w":300,"h":300,"n":9,"t":10,"dMin":15,"dMax":60}"#, View::Solid),
        "tbc-shape" => j("tubeCut", "shape", "{}", View::Solid),
        "wa-kind" => j("wordArt", "kind", r#"{"words":"Love,Home,Joy,Hope,Fun","w":120,"h":120,"frame":4,"gap":1.2,"min":6,"shape":"heart"}"#, View::Flat),
        "wt-shape" => j("wordTiles", "shape", r#"{"words":"A","size":60}"#, View::Part(0)),
        "ng-hang" => j("nameGen", "hanger", r#"{"name":"Emma"}"#, View::Part(0)),
        "mpt-n" => j("metalPart", "n", r#"{"kind":"plate","w":120,"h":90,"hole":12,"bore":0}"#, View::Part(0)),
        "gr-kind" => j("gear", "kind", "", View::Flat),
        "gr-bore" => j("gear", "bore", "", View::Flat),
        _ => None,
    }
}
/// gibt es zu dieser Auswahl Bilder?
pub fn has(id: &str) -> bool {
    job(id).is_some()
}

/// Kantenlänge des Bilds in Punkten
const PX: u32 = 112;

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}
fn path(d: &mut String, pts: impl Iterator<Item = XY>, closed: bool) {
    for (i, q) in pts.enumerate() {
        let _ = write!(d, "{}{:.2} {:.2}", if i == 0 { "M" } else { "L" }, q[0], q[1]);
    }
    if closed {
        d.push('Z');
    }
}
fn box_of<'a>(pts: impl Iterator<Item = &'a XY>) -> [f64; 4] {
    pts.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
}

/// flache Teile als SVG in 100 × 100
fn flat_svg(out: &Out, view: View) -> String {
    let of = |p: &super::Part| box_of(p.lines.iter().flat_map(|l| &l.pts));
    let size = |b: [f64; 4]| (b[2] - b[0], b[3] - b[1]);
    let mut parts: Vec<&super::Part> = match view {
        View::Part(i) => out.parts.get(i).into_iter().collect(),
        View::Head => out.parts.first().into_iter().collect(),
        _ => out.parts.iter().collect(),
    };
    if view == View::Stack && !parts.is_empty() {
        // Schichten sind so breit wie die erste; Füße und Halter fallen weg
        let w = size(of(parts[0]));
        parts.retain(|p| (size(of(p)).0 - w.0).abs() < w.0 * 0.12 && (size(of(p)).1 - w.1).abs() < w.1 * 0.25);
        parts.reverse();
    }
    let all = match view {
        View::Stack => parts.last().map(|p| of(p)).unwrap_or([0.0; 4]),
        _ => box_of(parts.iter().flat_map(|p| p.lines.iter().flat_map(|l| &l.pts))),
    };
    let all = if view == View::Head {
        let (x, side) = ((all[0] + all[2]) / 2.0, 0.36 * (all[2] - all[0]));
        [x - side / 2.0, all[3] - side, x + side / 2.0, all[3]]
    } else {
        all
    };
    let (w, h) = size(all);
    let k = 94.0 / w.max(h).max(1e-9);
    let mut s = String::new();
    let n = parts.len();
    for (i, p) in parts.iter().enumerate() {
        let b = if view == View::Stack { of(p) } else { all };
        // Schichten: gleiche Mitte, gleiche Unterkante
        let dx = (b[0] + b[2]) / 2.0;
        let dy = if view == View::Stack { b[1] + h / 2.0 } else { (b[1] + b[3]) / 2.0 };
        let at = |q: &XY| [50.0 + (q[0] - dx) * k, 50.0 - (q[1] - dy) * k];
        let (mut body, mut burn, mut line) = (String::new(), String::new(), String::new());
        for l in &p.lines {
            let d = match look::role(l.mode, l.closed) {
                look::Role::Body => &mut body,
                look::Role::Area => &mut burn,
                _ => &mut line,
            };
            path(d, l.pts.iter().map(at), l.closed);
        }
        let wood = if view == View::Stack && n > 1 { look::layer_shade(i, n) } else { Color32::from_rgb(0xdc, 0xb5, 0x7e) };
        let burnt = hex(look::BURN);
        // nur Schnittlinien ohne Platte (Puzzle): hell, sonst verschwinden sie
        let thin = if body.is_empty() { hex(wood) } else { burnt.clone() };
        let _ = write!(s, r##"<path d="{body}" fill="{}" fill-rule="evenodd" stroke="#6b4a24" stroke-width="0.9" stroke-linejoin="round"/>"##, hex(wood));
        let _ = write!(s, r#"<path d="{burn}" fill="{burnt}" fill-rule="evenodd"/><path d="{line}" fill="none" stroke="{thin}" stroke-width="1.3" stroke-linejoin="round"/>"#);
    }
    s
}
/// Kiste von schräg oben
fn solid_svg(gen: &str, panels: &Value, t: f64, cam: box3d::Cam) -> String {
    let mut s = String::new();
    let seen: Vec<Value> = panels.as_array().into_iter().flatten().filter(|p| p["inside"] != true).cloned().collect();
    let sc = box3d::Scene3::new(&Value::Array(seen), t, 0.0);
    let faces = if KITS.contains(&gen) { sc.project_parts(cam.yaw, cam.elev, 1.12, 100.0, 100.0) } else { sc.project(cam.yaw, cam.elev, 1.12, 100.0, 100.0) };
    for f in faces {
        let mut d = String::new();
        for r in &f.rings {
            path(&mut d, r.iter().copied(), true);
        }
        // Rollen und Rundstäbe in ihrer Farbe, sonst Holz mit dunkler Kante
        let own = sc.all_over(f.panel).map(|c| super::look::scaled(c, if f.edge { 0.5 + 0.35 * f.shade as f32 } else { 0.7 + 0.35 * f.shade as f32 }));
        let fill = hex(own.unwrap_or_else(|| box3d::fill_of(f.edge, f.shade)));
        let (line, w) = if f.edge { (fill.as_str(), 0.4) } else { ("#50341a", 0.7) };
        let _ = write!(s, r#"<path d="{d}" fill="{fill}" fill-rule="evenodd" stroke="{line}" stroke-width="{w}" stroke-linejoin="round"/>"#);
        // Gravur dunkel eingebrannt, wie in der großen Ansicht (z. B. die Balken vom Fachwerkhaus)
        if !f.marks.is_empty() {
            let mut d = String::new();
            for r in &f.marks {
                path(&mut d, r.iter().copied(), true);
            }
            let burnt = hex(super::look::scaled(own.unwrap_or_else(|| box3d::fill_of(f.edge, f.shade)), 0.42));
            let _ = write!(s, r#"<path d="{d}" fill="{burnt}" fill-rule="evenodd"/>"#);
        }
    }
    s
}

/// Bild eines Werts; gehen die festen Maße damit nicht (Laschen zu eng), dann mit den Vorgaben des Generators
fn picture_any(mut g: Option<&mut Box<dyn super::Generator>>, c: &Ctx, j: &Job, value: &str) -> Option<ColorImage> {
    picture(g.as_mut().map(|g| &mut **g), c, j, value).or_else(|| picture(g, c, &Job { base: "{}", ..*j }, value))
}
/// Bild eines Werts; `None`, wenn der Generator damit nichts baut (z. B. „eigene Form“ ohne Form)
fn picture(g: Option<&mut Box<dyn super::Generator>>, c: &Ctx, j: &Job, value: &str) -> Option<ColorImage> {
    if value == "custom" {
        return None;
    }
    // die Zahnräder haben ihr eigenes Fenster
    let Some(g) = g else { return to_image(&flat_svg(&crate::gearwin::sample(j.field, value), j.view)) };
    g.reset();
    if TEMPLATES.contains(&j.gen) {
        g.load(&serde_json::json!({ j.field: value }).to_string());
    }
    let mut v: Value = serde_json::from_str(&g.save()).ok()?;
    if let (Some(o), Ok(Value::Object(b))) = (v.as_object_mut(), serde_json::from_str(j.base)) {
        o.extend(b);
    }
    match j.field.split_once('.') {
        Some((a, b)) => v[a][b] = value.into(),
        // Auswahl-Werte sind Text, im Generator kann das Feld eine Zahl sein (Zahl der Löcher)
        None if v[j.field].is_number() => v[j.field] = value.parse::<i64>().map_or(Value::Null, Value::from),
        None => v[j.field] = value.into(),
    }
    // zwei Kisten sähen im kleinen Bild sonst aus wie andere: Pflanzkasten und Baukasten stehen dort auf Füßen
    let extra = match (j.gen, j.field, value) {
        ("boxgen", "type", "planter" | "kitflat") => r#"{"base":"feet","baseh":22}"#,
        _ => "{}",
    };
    if let (Some(o), Ok(Value::Object(b))) = (v.as_object_mut(), serde_json::from_str(extra)) {
        o.extend(b);
    }
    g.load(&v.to_string());
    let body = if j.view == View::Solid {
        let (ps, t) = g.panels3d(c)?;
        solid_svg(j.gen, &ps, t, g.cam3d())
    } else {
        flat_svg(&g.build(c), j.view)
    };
    to_image(&body)
}
/// Bild eines Generators mit eigenen Werten (Handbuch, hbpics.rs): `json` liegt über den Vorgaben. `aspect` = Höhe durch
/// Breite, `px` = Breite in Bildpunkten
pub fn shot(key: &str, json: &str, view: View, aspect: f32, px: u32) -> Option<ColorImage> {
    let body = if key == "gear" {
        // die Zahnräder haben ihr eigenes Fenster
        let v: Value = serde_json::from_str(json).ok()?;
        let (f, x) = v.as_object()?.iter().next()?;
        flat_svg(&crate::gearwin::sample(f, x.as_str()?), view)
    } else {
        let tx = crate::texts::Texts::new("en");
        // schmales Bett: flache Teile liegen dann in mehreren Reihen
        let bed = match key {
            "boxgen" if view == View::Flat => [330.0, 1000.0],
            "divider" => [640.0, 1000.0],
            "shelf" => [2000.0, 2000.0],
            _ => [1000.0, 1000.0],
        };
        // Rille und Mulden hat das Schneidebrett nur an der Fräse
        let c = Ctx { tx: &tx, bed, mode: if key == "cutBoard" { "mill" } else { "laser" }, tool_d: None };
        let mut g = super::all().into_iter().find(|g| g.key() == key)?;
        g.reset();
        if TEMPLATES.contains(&key) {
            g.load(json);
        }
        let mut v: Value = serde_json::from_str(&g.save()).ok()?;
        if let (Some(o), Ok(Value::Object(b))) = (v.as_object_mut(), serde_json::from_str(json)) {
            o.extend(b);
        }
        g.load(&v.to_string());
        // Symbole, Muster und mehrere Stück (stamp.rs, more.rs)
        let mut st = super::stamp::Stamps::default();
        st.load(key, json);
        if view == View::Solid {
            let (mut ps, t) = g.panels3d(&c)?;
            if !st.is_empty() {
                super::stamp::on_panels(&mut ps, &st.finish(&g.build(&c), &tx, c.mode, bed, true));
            }
            solid_svg(key, &ps, t, g.cam3d())
        } else {
            let mut out = g.build(&c);
            if !st.is_empty() {
                out = st.finish(&out, &tx, c.mode, bed, false).out;
            }
            if key == "layerOrnament" {
                out.parts.reverse(); // hier kommt die hinterste Schicht zuerst
            }
            if key == "qrCode" {
                // die Felder des Codes als Flächen, nicht nur als Umriss
                out.parts.iter_mut().flat_map(|p| &mut p.lines).for_each(|l| l.mode = "outside".into());
            }
            flat_svg(&out, view)
        }
    };
    if !body.contains('M') {
        return None;
    }
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">{body}</svg>"#);
    crate::icons::raster_fit(&svg, 0.03, px, (px as f32 * aspect).round() as u32)
}
fn to_image(body: &str) -> Option<ColorImage> {
    if !body.contains('M') {
        return None;
    }
    crate::icons::raster_svg(&format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">{body}</svg>"#), 100.0, PX)
}

type Key = (String, String);
/// fertige Bilder und laufende Aufträge (`None` = wird gerechnet, `Some(None)` = kein Bild)
fn store() -> &'static Mutex<HashMap<Key, Option<Option<ColorImage>>>> {
    static S: OnceLock<Mutex<HashMap<Key, Option<Option<ColorImage>>>>> = OnceLock::new();
    S.get_or_init(Default::default)
}
fn lock() -> std::sync::MutexGuard<'static, HashMap<Key, Option<Option<ColorImage>>>> {
    store().lock().unwrap_or_else(|e| e.into_inner())
}

/// fehlende Bilder einer Auswahl bestellen
fn order(ctx: &egui::Context, id: &str, opts: &[(String, String)]) {
    let mut todo: Vec<String> = Vec::new();
    {
        let mut m = lock();
        for (v, _) in opts {
            m.entry((id.to_string(), v.clone())).or_insert_with(|| {
                todo.push(v.clone());
                None
            });
        }
    }
    if todo.is_empty() {
        return;
    }
    let (ctx, id) = (ctx.clone(), id.to_string());
    std::thread::spawn(move || {
        let Some(j) = job(&id) else { return };
        let tx = crate::texts::Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1000.0, 1000.0], mode: "laser", tool_d: None };
        let mut g = super::all().into_iter().find(|g| g.key() == j.gen);
        for v in todo {
            let img = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| picture_any(g.as_mut(), &c, &j, &v))).unwrap_or(None);
            lock().insert((id.clone(), v), Some(img));
            ctx.request_repaint();
        }
    });
}

/// Auswahl als Bilder über beide Spalten; der Name steht rechts in der Zeile darüber
pub fn choice(ui: &mut egui::Ui, id: &str, label: String, v: &mut String, opts: &[(String, String)]) {
    order(ui.ctx(), id, opts);
    ui.label(label);
    let name = opts.iter().find(|o| o.0 == *v).map(|o| o.1.clone()).unwrap_or_default();
    form::right(ui, |ui| ui.add(egui::Label::new(egui::RichText::new(name).color(TEXT).strong()).truncate()));
    ui.end_row();
    form::wide(ui, id, |ui| {
        const N: f32 = 7.0;
        const SPACE: f32 = 4.0;
        let side = ((form::FULL - (N - 1.0) * SPACE) / N).floor();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(SPACE);
            for (k, text) in opts {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::click());
                let mine = k == v;
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, mine, text));
                let hot = resp.hovered() || resp.has_focus();
                let back = if mine { ACCENT.gamma_multiply(0.25) } else { BG_INPUT };
                ui.painter().rect(r, 7, back, egui::Stroke::new(if mine { 2.0 } else { 1.0 }, if mine || hot { ACCENT } else { BORDER }), egui::StrokeKind::Inside);
                if !paint(ui, (id, k), r.shrink(4.0)) {
                    // noch in Arbeit oder ohne Bild: der Name
                    let g = ui.painter().layout(text.clone(), theme::font(9.5, theme::W::Regular), MUTED, side - 6.0);
                    ui.painter().with_clip_rect(r.shrink(2.0)).galley(r.center() - g.size() / 2.0, g, MUTED);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(text).clicked() {
                    *v = k.clone();
                }
            }
        });
    });
}
/// Bild zeichnen; `false`, wenn es (noch) keins gibt
fn paint(ui: &egui::Ui, key: (&str, &str), r: Rect) -> bool {
    let tid = egui::Id::unique(("gen-thumb", key));
    let mut tex: Option<egui::TextureHandle> = ui.data(|d| d.get_temp(tid));
    if tex.is_none() {
        let Some(Some(Some(img))) = lock().get(&(key.0.to_string(), key.1.to_string())).cloned() else { return false };
        let t = ui.ctx().load_texture(format!("thumb-{}-{}", key.0, key.1), img, egui::TextureOptions::LINEAR);
        ui.data_mut(|d| d.insert_temp(tid, t.clone()));
        tex = Some(t);
    }
    if let Some(t) = tex {
        ui.painter().image(t.id(), r, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const IDS: [&str; 46] = [
        "tir-kind", "wtr-kind", "gst-kind",
        "fb-style", "jt-kind",
        "gr-kind", "gr-bore", "orn-shape", "orn-topper", "orn-deco", "orn-scene", "so-shape", "so-deco", "ds-occ", "ds-frame", "ds-fig", "ds-fig2", "ds-deco", "sb-shape", "sb-scene", "ch-shape", "ch-topper", "ch-deco", "fam-motif", "lt-shape", "lt-edge", "md-motif",
        "md-edge", "md-center", "vt-shape", "vt-pat", "pz-shape", "hg-pat", "sc-kind", "sp-shape", "lb-shape", "sp-style", "bx-type", "bx-form", "bh-kind", "bh-edge", "bh-ent", "bh-hanger", "bh-base", "sw-pattern", "sw-shape",
    ];

    /// Opens the fields of every generator (all themes) and waits for the pictures: each choice in the table is really
    /// asked for, and each value gets a picture – only "own shape" and a missing hanger or base plate have none.
    /// With `THUMB_SHEET=file.png` all pictures go onto one sheet.
    #[test]
    fn every_value_has_a_picture() {
        let tx = crate::texts::Texts::new("en");
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        // an der Fräse steht in manchen Fenstern mehr zur Wahl
        for (mode, mut g) in ["laser", "mill"].into_iter().flat_map(|m| super::super::all().into_iter().map(move |g| (m, g))) {
            let c = Ctx { tx: &tx, bed: [1000.0, 1000.0], mode, tool_d: (mode == "mill").then_some(3.0) };
            let mut sets = vec![json!({}), json!({ "theme": "all" }), json!({ "layers": 2 })];
            for (k, v) in super::super::limits_of(g.as_mut()).into_iter().filter(|(k, _)| ["kind", "type", "build", "base"].contains(&k.as_str())) {
                sets.extend(v["options"].as_array().into_iter().flatten().map(|x| json!({ k.clone(): x, "lid": true, "layers": 2 })));
            }
            if g.key() == "birdhouse" {
                sets.push(json!({ "kind": "ornament", "layers": 2 }));
            }
            let start = g.save();
            for extra in sets {
                let mut v: Value = serde_json::from_str(&start).unwrap();
                for (k, x) in extra.as_object().unwrap() {
                    if v.get(k).is_some_and(|o| std::mem::discriminant(o) == std::mem::discriminant(x)) {
                        v[k] = x.clone();
                    }
                }
                g.load(&v.to_string());
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1200.0, 9000.0))), ..Default::default() };
                let _ = ctx.run_ui(input, |ui| form::grid(ui, "t", |ui| g.fields(ui, &c)));
            }
        }
        for (id, list) in [("gr-kind", ["spur", "rack", "pulley", "sprocket"]), ("gr-bore", ["none", "round", "key", "dflat"])] {
            order(&ctx, id, &list.map(|v| (v.to_string(), String::new())));
        }
        let start = std::time::Instant::now();
        while lock().values().any(Option::is_none) {
            assert!(start.elapsed().as_secs() < 900, "still drawing");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let m = lock();
        for id in IDS {
            assert!(has(id) && m.keys().filter(|k| k.0 == id).count() > 1, "{id}");
        }
        let empty: Vec<&Key> = m.iter().filter(|(_, v)| matches!(v, Some(None))).map(|(k, _)| k).collect();
        assert!(empty.iter().all(|k| k.1 == "custom" || *k == &("bh-hanger".into(), "none".into()) || *k == &("bh-base".into(), "none".into())), "{empty:?}");
        // zwei gleiche Bilder in einer Auswahl helfen niemandem: dann lieber Wörter
        let mut same: Vec<String> = vec![];
        let mut seen: std::collections::HashMap<(&str, &[Color32]), &str> = Default::default();
        // die eigene Datei fehlt hier noch: dann steht das erste Bild da
        let own = |id: &str, v: &str| matches!((id, v), ("lo-scene", "own") | ("wg-foil", "file"));
        for ((id, v), p) in m.iter().filter(|(k, _)| !own(&k.0, &k.1)).filter_map(|(k, v)| Some((k, v.as_ref()?.as_ref()?))) {
            if let Some(o) = seen.insert((id, p.pixels()), v) {
                same.push(format!("{id}: {o} = {v}"));
            }
        }
        same.sort();
        if let Ok(file) = std::env::var("THUMB_SHEET") {
            let mut all: Vec<(&Key, &ColorImage)> = m.iter().filter_map(|(k, v)| Some((k, v.as_ref()?.as_ref()?))).collect();
            all.sort_by_key(|x| x.0);
            const COLS: usize = 16;
            let (w, h) = (COLS * PX as usize, all.len().div_ceil(COLS) * PX as usize);
            let mut raw = vec![40u8; w * h * 4];
            raw.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
            for (i, (k, img)) in all.iter().enumerate() {
                if i % COLS == 0 {
                    println!();
                }
                print!("{}/{} ", k.0, k.1);
                for (j, p) in img.pixels().iter().enumerate() {
                    let [r, g, b, a] = p.to_array();
                    let at = ((i / COLS * PX as usize + j / PX as usize) * w + i % COLS * PX as usize + j % PX as usize) * 4;
                    for (n, c) in [r, g, b].into_iter().enumerate() {
                        raw[at + n] = c + (40 * (255 - a as u32) / 255) as u8;
                    }
                }
            }
            let size = resvg::tiny_skia::IntSize::from_wh(w as u32, h as u32).unwrap();
            resvg::tiny_skia::Pixmap::from_vec(raw, size).unwrap().save_png(file).unwrap();
        }
        assert!(same.is_empty(), "{same:#?}");
    }
}
