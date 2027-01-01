//! BILDER AUF DEN KARTEN im Auswahlfenster (picker.rs): Generatoren zeigen ein echtes Ergebnis, gerechnet wie im Handbuch
//! (gens/thumbs.rs), die Extras eine kleine Zeichnung (`pickart/*.svg`, 160 × 100). Gerechnet wird neben dem Fenster in
//! wenigen Fäden, zuerst was gerade zu sehen ist; fertige Bilder bleiben bis zum Ende des Programms.
use crate::gens::thumbs::{self, View};
use eframe::egui::{self, Color32, ColorImage, Rect, TextureHandle};
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use View::{Flat, Part, Solid, Stack};

/// Eintrag → Generator, Werte über den Vorgaben, Ansicht
const PARTS: &[(&str, &str, &str, View)] = &[
    ("boxgen", "boxgen", r#"{"type":"chest","w":150,"d":100,"h":110}"#, Solid),
    ("shapeBox", "shapeBox", r#"{"kind":"heart"}"#, Solid),
    ("foldBox", "foldBox", r#"{"style":"tuck"}"#, Flat),
    ("candyHolder", "candyHolder", r#"{"theme":"all","build":"layers","shape":"ball","topper":"bow","count":1}"#, Part(0)),
    ("moneyBox", "moneyBox", "{}", Solid),
    ("divider", "divider", r#"{"cols":4,"rows":3,"outer":"tray"}"#, Solid),
    ("shelf", "shelf", "{}", Solid),
    ("pegWall", "pegWall", r#"{"grid":"offset","w":320,"h":320,"hooks":9,"shelves":0,"racks":1,"open":true}"#, Solid),
    ("phoneStand", "phoneStand", r#"{"text":"Emma"}"#, Solid),
    ("headphoneStand", "headphoneStand", r#"{"body":"head","theme":"love"}"#, Solid),
    ("penHolder", "penHolder", r#"{"kind":"rack","h":90,"cols":7,"theme":"love"}"#, Solid),
    ("bitHolder", "bitHolder", r#"{"text":"CNC"}"#, Solid),
    ("cableHolder", "cableHolder", r#"{"kind":"winder","n":2,"cable":5,"web":5,"w":60,"h":90,"text":"USB, HDMI"}"#, Part(0)),
    ("coatRack", "coatRack", r#"{"kind":"coat","text":"Home"}"#, Solid),
    ("medalHanger", "medalHanger", r#"{"sport":"cup"}"#, Solid),
    ("bookEnds", "bookEnds", r#"{"theme":"night","top":"house","ribs":true,"out":85}"#, Solid),
    ("wineRack", "wineRack", r#"{"cols":4,"rows":2,"comb":false}"#, Solid),
    ("tray", "tray", r#"{"shape":"oval","grip":"ears","cols":3}"#, Solid),
    ("coasters", "coasters", r#"{"theme":"sea"}"#, Solid),
    ("napkinHolder", "napkinHolder", "{}", Solid),
    ("laptopStand", "laptopStand", "{}", Solid),
    ("eggStand", "eggStand", r#"{"kind":"hen"}"#, Solid),
    ("loom", "loom", r#"{"w":150,"h":180,"pitch":12,"shuttles":0,"needle":false,"comb":false,"heddle":false}"#, Solid),
    ("adventCal", "adventCal", "{}", Solid),
    ("animals", "animals", "{}", Solid),
    ("vehicle", "vehicle", "{}", Solid),
    ("jewelStand", "jewelStand", "{}", Solid),
    ("rollHolder", "rollHolder", "{}", Solid),
    ("brainGame", "brainGame", "{}", Solid),
    ("villageHouse", "villageHouse", r#"{"kind":"timber"}"#, Solid),
    ("petBowl", "petBowl", "{}", Solid),
    ("cutBoard", "cutBoard", r#"{"shape":"paddle","d":200,"hang":12,"names":"Emma"}"#, Solid),
    ("cleat", "cleat", r#"{"n":5}"#, Solid),
    ("shopGauge", "shopGauge", "{}", Solid),
    ("easel", "easel", "{}", Solid),
    ("spinTop", "spinTop", r#"{"n":1}"#, Solid),
    ("fourRow", "fourRow", r#"{"cols":5,"rows":4}"#, Solid),
    ("candleArch", "candleArch", "{}", Solid),
    ("mobile", "mobile", "{}", Solid),
    ("trellis", "trellis", r#"{"pattern":"vein","shape":"leaf"}"#, Solid),
    ("clampKit", "clampKit", "{}", Solid),
    ("tierStand", "tierStand", r#"{"shape":"round","n":2,"top":"heart","theme":"spring","open":false}"#, Solid),
    ("plantStand", "plantStand", r#"{"kind":"stairs"}"#, Solid),
    ("stool", "stool", r#"{"kind":"step","motif":"night"}"#, Solid),
    ("lamp", "lamp", r#"{"kind":"hang","pattern":"honeycomb","sides":8,"h":140}"#, Solid),
    ("teaLight", "teaLight", r#"{"kind":"row","w":290,"d":90,"n":4,"sink":28,"theme":"christmas","numbers":true,"text":"Advent"}"#, Solid),
    ("wallClock", "wallClock", r#"{"shape":"wave","nums":"roman","wreath":"spring","numH":20}"#, Part(0)),
    ("perpCal", "perpCal", r#"{"text":"2027"}"#, Solid),
    ("growthChart", "growthChart", r#"{"parts":3,"to":160,"theme":"night"}"#, Part(1)),
    ("frame", "frame", r#"{"photoW":60,"photoH":80,"style":"petals"}"#, Part(0)),
    ("slatWall", "slatWall", r#"{"back":"none","n":16,"t":10,"pattern":"dunes"}"#, Solid),
    ("nameGen", "nameGen", r#"{"text":"Emma","connect":"baseline"}"#, Flat),
    ("family", "family", r#"{"layout":"branch"}"#, Flat),
    ("letterTopper", "letterTopper", r#"{"text":"7","shape":"circle","edge":"spikes","w":60}"#, Flat),
    ("placeCard", "placeCard", r#"{"names":"Emma","theme":"love"}"#, Part(0)),
    ("wordTiles", "wordTiles", r#"{"words":"Emma\nMax\nMila","line1":"Family","line2":"2027"}"#, Flat),
    ("wordArt", "wordArt", r#"{"shape":"cloud","font":"Pacifico","upper":false,"seed":4,"min":9}"#, Flat),
    ("birth", "birth", r#"{"name":"Milo"}"#, Flat),
    ("keychain", "keychain", r#"{"text":"Anna"}"#, Flat),
    ("label", "label", r#"{"text":"M3 x 12"}"#, Flat),
    ("ledSign", "ledSign", r#"{"shape":"round","text":"Mia"}"#, Part(0)),
    ("oneSign", "oneSign", r#"{"style":"ring","text":"JM","bar":18,"holes":"1"}"#, Flat),
    ("letterStencil", "letterStencil", r#"{"text":"BOB","both":false}"#, Flat),
    ("ornament", "ornament", r#"{"theme":"all","shape":"ball","deco":"stars","text":""}"#, Part(0)),
    ("layerOrnament", "layerOrnament", r#"{"theme":"all","shape":"globe","scene":"snowmen"}"#, Stack),
    ("slotOrnament", "slotOrnament", r#"{"theme":"all","shape":"tree"}"#, Flat),
    ("standee", "standee", r#"{"text":""}"#, Part(0)),
    ("shadowBox", "shadowBox", r#"{"theme":"all","shape":"arch","scene":"village"}"#, Stack),
    ("mandala", "mandala", r#"{"edge":"petals","center":"flower"}"#, Flat),
    ("ringArt", "ringArt", r#"{"shape":"flower","corners":8}"#, Solid),
    ("soundArt", "soundArt", r#"{"style":"circle","h":150,"n":80}"#, Flat),
    ("gameBoard", "gameBoard", r#"{"game":"solitaire","radius":140}"#, Solid),
    ("marbleRun", "marbleRun", r#"{"kind":"curve"}"#, Solid),
    ("diceTower", "diceTower", "{}", Solid),
    ("puzzle", "puzzle", r#"{"w":100,"h":64,"cols":5,"rows":3,"shape":"rounded"}"#, Flat),
    ("birdhouse", "birdhouse", "{}", Solid),
    ("gardenHouse", "gardenHouse", r#"{"w":300,"h":260,"cols":3,"rows":3}"#, Solid),
    ("gardenStake", "gardenStake", r#"{"kind":"figure","theme":"easter","size":110}"#, Part(1)),
    ("windSpinner", "windSpinner", r#"{"kind":"bend","turn":25}"#, Solid),
    ("gateFill", "gateFill", r#"{"pattern":"rays","top":"arch"}"#, Flat),
    ("fireBasket", "fireBasket", r#"{"pattern":"forest","big":true}"#, Solid),
    ("gear", "gear", r#"{"kind":"planet"}"#, Flat),
    ("hinge", "hinge", r#"{"pattern":"wave","width":80,"height":46,"length":60,"spacing":3,"cut":12}"#, Flat),
    ("joint", "joint", r#"{"kind":"dovetail"}"#, Flat),
    ("metalPart", "metalPart", r#"{"kind":"gusset"}"#, Flat),
    ("tubeCut", "tubeCut", r#"{"start":{"kind":"miter"},"end":{"kind":"miter","turn":180},"len":150}"#, Solid),
    ("wingRibs", "wingRibs", r#"{"second":true}"#, Solid),
    ("vent", "vent", r#"{"width":80,"height":80,"pattern":"hex","size":9}"#, Flat),
    ("scale", "scale", r#"{"kind":"clock"}"#, Flat),
    ("qrCode", "qrCode", r#"{"text":"https://github.com/Andys-3D-World/cnc-craft","size":30}"#, Flat),
    ("own", "own", r#"{"id":"polyframe"}"#, Flat),
];

macro_rules! art {
    ($($n:literal)*) => { &[$(($n, include_str!(concat!("pickart/", $n, ".svg")))),*] };
}
/// Eintrag → Zeichnung: die Extras und was ein Generator nur als Löcher ausgibt
const ART: &[(&str, &str)] = art!("shapeLib" "fontTest" "photoScan" "traceShape" "samplePics" "pcb" "serial" "dimNames" "nodeGraph" "nest" "panelPlan" "strips" "scrapCut" "printCut" "texture" "surfPattern" "ridge" "moulding" "twistRod" "roundBar" "materialTest" "testCard" "plasmaTest" "squareCheck" "partTurn" "surface" "spindleWarm" "upkeep" "view3d" "stlExport" "holePatterns");

/// Bild eines Eintrags, `w` × `h` Bildpunkte, durchsichtiger Grund
pub fn picture(name: &str, w: u32, h: u32) -> Option<ColorImage> {
    if let Some((_, svg)) = ART.iter().find(|a| a.0 == name) {
        return crate::icons::raster_fit(svg, 0.02, w, h);
    }
    let (_, gen, json, view) = PARTS.iter().find(|p| p.0 == name)?;
    thumbs::shot(gen, json, *view, h as f32 / w as f32, w)
}

type Name = &'static str;
type Queue = Arc<Mutex<VecDeque<Name>>>;

pub struct Pics {
    /// `None` = in Arbeit, `Some(None)` = kein Bild
    tex: HashMap<Name, Option<Option<TextureHandle>>>,
    /// noch nicht begonnen
    queue: Queue,
    send: Sender<(Name, Option<ColorImage>)>,
    get: Receiver<(Name, Option<ColorImage>)>,
    /// laufende Fäden, jeder hält die Warteschlange einmal
    busy: Arc<()>,
}

impl Default for Pics {
    fn default() -> Self {
        let (send, get) = channel();
        Pics { tex: HashMap::new(), queue: Default::default(), send, get, busy: Arc::new(()) }
    }
}

impl Pics {
    /// Bilder holen, die fertig sind, und fehlende bestellen: `seen` sofort, von `rest` immer nur ein paar im Voraus
    pub fn order(&mut self, ctx: &egui::Context, seen: &[Name], rest: impl Iterator<Item = Name>, sharp: f32) {
        while let Ok((n, img)) = self.get.try_recv() {
            let t = img.map(|i| ctx.load_texture(format!("pick-{n}"), i, egui::TextureOptions::LINEAR));
            self.tex.insert(n, Some(t));
        }
        let Ok(mut q) = self.queue.lock() else { return };
        for n in seen {
            match self.tex.get(n) {
                None => {
                    self.tex.insert(n, None);
                    q.push_back(n);
                }
                // im Voraus bestellt und jetzt zu sehen: nach vorne
                Some(None) => {
                    if let Some(at) = q.iter().position(|x| x == n) {
                        q.remove(at);
                        q.push_front(n);
                    }
                }
                _ => {}
            }
        }
        if q.is_empty() {
            for n in rest.filter(|n| !self.tex.contains_key(n)).take(6).collect::<Vec<_>>() {
                self.tex.insert(n, None);
                q.push_back(n);
            }
        }
        let todo = q.len();
        drop(q);
        let most = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4);
        let running = Arc::strong_count(&self.busy) - 1;
        let (w, h) = ((super::picker::PIC.x * sharp).round() as u32, (super::picker::PIC.y * sharp).round() as u32);
        for _ in running..most.min(running + todo) {
            let (queue, send, busy, ctx) = (self.queue.clone(), self.send.clone(), self.busy.clone(), ctx.clone());
            std::thread::spawn(move || {
                let _busy = busy;
                loop {
                    let Some(n) = queue.lock().ok().and_then(|mut q| q.pop_front()) else { return };
                    let img = std::panic::catch_unwind(|| picture(n, w, h)).unwrap_or(None);
                    if send.send((n, img)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
    }

    /// Bild malen; `false` = (noch) keins da
    pub fn paint(&self, p: &egui::Painter, name: &str, r: Rect, alpha: f32) -> bool {
        let Some(Some(Some(t))) = self.tex.get(name) else { return false };
        p.image(t.id(), r, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(alpha));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// every entry has a picture that shows something, and no picture is left over
    #[test]
    fn every_card_has_a_picture() {
        let names: Vec<Name> = crate::picker::entries().map(|e| e.2 .0).collect();
        for n in PARTS.iter().map(|p| p.0).chain(ART.iter().map(|a| a.0)) {
            assert!(names.contains(&n), "picture without an entry: {n}");
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| loop {
                    let Some(n) = names.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { return };
                    let img = picture(n, 124, 76).unwrap_or_else(|| panic!("no picture for {n}"));
                    let filled = img.pixels().iter().filter(|p| p.a() > 60).count();
                    assert!(filled > 500, "{n}: almost empty ({filled})");
                });
            }
        });
    }
}
