//! SEITEN DES HANDBUCHS (handbook.rs): Kapitel und Reihenfolge, dazu je Seite der Befehl für den Knopf „Öffnen“.
//! Die Texte stehen in den Sprachdateien (`hb.<seite>.title`, `hb.<seite>.body`), die Bilder in hbpics.rs.

pub struct Page {
    pub id: &'static str,
    /// Was der Knopf „Öffnen“ macht (App::run_action): Befehl der Leiste, „page:…“ oder „x:…“; leer = kein Knopf
    pub open: &'static str,
}
const fn p(id: &'static str, open: &'static str) -> Page {
    Page { id, open }
}

pub struct Chapter {
    /// Textschlüssel des Namens
    pub name: &'static str,
    pub pages: &'static [Page],
}

pub const CHAPTERS: &[Chapter] = &[
    Chapter { name: "hb.ch.basics", pages: &[p("start", ""), p("examples", "examples"), p("screen", ""), p("keys", "")] },
    Chapter {
        name: "hb.ch.design",
        pages: &[
            p("draw", ""),
            p("exact", ""),
            p("edit", ""),
            p("text", ""),
            p("combine", ""),
            p("patterns", ""),
            p("cleanup", ""),
            p("shapes", "shapeLib"),
            p("images", ""),
            p("photopart", "photoScan"),
            p("traceshape", "traceShape"),
            p("arrange", "nest"),
            p("panelplan", "panelPlan"),
            p("bigparts", ""),
            p("layers", "drawLayers"),
            p("beds", ""),
            p("vars", "dimNames"),
            p("view3d", "view3d"),
            p("nodes", "nodeGraph"),
            p("files", ""),
        ],
    },
    Chapter {
        name: "hb.ch.gens",
        pages: &[
            p("generators", ""),
            p("decorate", ""),
            p("boxgen", "boxgen"),
            p("boxtypes", "boxgen"),
            p("boxextra", "boxgen"),
            p("boxkit", "boxgen"),
            p("boxcase", "boxgen"),
            p("shapebox", "shapeBox"),
            p("foldbox", "foldBox"),
            p("divider", "divider"),
            p("shelf", "shelf"),
            p("birdhouse", "birdhouse"),
            p("candy", "candyHolder"),
            p("ornament", "ornament"),
            p("slotorn", "slotOrnament"),
            p("layerorn", "layerOrnament"),
            p("shadowbox", "shadowBox"),
            p("standee", "standee"),
            p("slatwall", "slatWall"),
            p("pegwall", "pegWall"),
            p("phonestand", "phoneStand"),
            p("perpcal", "perpCal"),
            p("lamp", "lamp"),
            p("gameboard", "gameBoard"),
            p("coatrack", "coatRack"),
            p("tray", "tray"),
            p("gardenhouse", "gardenHouse"),
            p("wallclock", "wallClock"),
            p("coasters", "coasters"),
            p("growthchart", "growthChart"),
            p("stool", "stool"),
            p("gardenstake", "gardenStake"),
            p("trellis", "trellis"),
            p("firebasket", "fireBasket"),
            p("tierstand", "tierStand"),
            p("tealight", "teaLight"),
            p("bookends", "bookEnds"),
            p("winerack", "wineRack"),
            p("penholder", "penHolder"),
            p("cableholder", "cableHolder"),
            p("plantstand", "plantStand"),
            p("marblerun", "marbleRun"),
            p("bitholder", "bitHolder"),
            p("dicetower", "diceTower"),
            p("placecard", "placeCard"),
            p("windspinner", "windSpinner"),
            p("moneybox", "moneyBox"),
            p("headphonestand", "headphoneStand"),
            p("medalhanger", "medalHanger"),
            p("napkinholder", "napkinHolder"),
            p("laptopstand", "laptopStand"),
            p("eggstand", "eggStand"),
            p("loom", "loom"),
            p("adventcal", "adventCal"),
            p("animals", "animals"),
            p("vehicle", "vehicle"),
            p("braingame", "brainGame"),
            p("spintop", "spinTop"),
            p("fourrow", "fourRow"),
            p("jewelstand", "jewelStand"),
            p("rollholder", "rollHolder"),
            p("cleat", "cleat"),
            p("shopgauge", "shopGauge"),
            p("clampkit", "clampKit"),
            p("easel", "easel"),
            p("cutboard", "cutBoard"),
            p("petbowl", "petBowl"),
            p("villagehouse", "villageHouse"),
            p("candlearch", "candleArch"),
            p("mobile", "mobile"),
            p("ledsign", "ledSign"),
            p("onesign", "oneSign"),
            p("letterstencil", "letterStencil"),
            p("gatefill", "gateFill"),
            p("ringart", "ringArt"),
            p("soundart", "soundArt"),
            p("family", "family"),
            p("topper", "letterTopper"),
            p("tiles", "wordTiles"),
            p("wordart", "wordArt"),
            p("names", "nameGen"),
            p("birth", "birth"),
            p("mandala", "mandala"),
            p("puzzle", "puzzle"),
            p("gear", "gear"),
            p("hinge", "hinge"),
            p("joint", "joint"),
            p("wing", "wingRibs"),
            p("tubecut", "tubeCut"),
            p("metalpart", "metalPart"),
            p("vent", "vent"),
            p("scale", "scale"),
            p("qr", "qrCode"),
            p("small", "label"),
            p("ownparts", "own"),
        ],
    },
    Chapter {
        name: "hb.ch.ops",
        pages: &[
            p("mill", ""),
            p("tabs", ""),
            p("vcarve", ""),
            p("relief", ""),
            p("reliefmix", "reliefMix"),
            p("twosided", ""),
            p("millaser", ""),
            p("surface", "surface"),
            p("laser", ""),
            p("engrave", ""),
            p("lasertest", "testCard"),
            p("plasma", ""),
            p("plasmatest", "plasmaTest"),
            p("scrapcut", "scrapCut"),
            p("rotary", ""),
            p("curved", ""),
            p("twistrod", "twistRod"),
            p("roundbar", "roundBar"),
            p("lathe", ""),
            p("plotter", ""),
            p("pcb", "pcb"),
            p("sim", "page:sim"),
            p("costs", "x:cost"),
        ],
    },
    Chapter {
        name: "hb.ch.machine",
        pages: &[
            p("connect", "x:machines"),
            p("wifi", ""),
            p("jog", ""),
            p("jobcheck", "x:jobcheck"),
            p("run", ""),
            p("sdcard", "x:sdcard"),
            p("probe", ""),
            p("partturn", "partTurn"),
            p("toolchange", ""),
            p("resume", ""),
            p("spindle", ""),
            p("macros", ""),
            p("camera", ""),
            p("remote", ""),
            p("setup", "x:calibrate"),
            p("squarecheck", "squareCheck"),
            p("upkeep", "upkeep"),
            p("wiring", "page:setup"),
            p("flash", "x:flash"),
        ],
    },
    Chapter { name: "hb.ch.program", pages: &[p("library", "page:library"), p("settings", ""), p("updates", ""), p("sync", ""), p("ai", "")] },
    Chapter { name: "hb.ch.help", pages: &[p("safety", ""), p("trouble", "")] },
];

/// alle Seiten hintereinander
pub fn all() -> impl Iterator<Item = &'static Page> {
    CHAPTERS.iter().flat_map(|c| c.pages)
}
/// Nummer einer Seite
pub fn index(id: &str) -> Option<usize> {
    all().position(|q| q.id == id)
}
/// Kapitel (Nummer) zu einer Seitennummer
pub fn chapter_of(page: usize) -> usize {
    let mut n = 0;
    for (k, c) in CHAPTERS.iter().enumerate() {
        n += c.pages.len();
        if page < n {
            return k;
        }
    }
    CHAPTERS.len() - 1
}
