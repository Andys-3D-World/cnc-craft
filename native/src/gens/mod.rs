//! GENERATOREN IM PROBESTÜCK: ein gemeinsames Fenster (Felder links, Vorschau rechts, Hinweise, „Aufs Bett“) für jeden
//! Generator, der `Generator` erfüllt. Die Rechnung kommt unverändert aus `core/src/` (dieselbe wie in der App),
//! hier stehen nur die Felder, die Vorgaben und wie das Ergebnis zu Formen wird.
//!
//! Neuen Generator einbauen:
//! 1. Rechen-Modul in `main.rs` per `#[path]` einhängen (mit allen `crate::…`-Modulen, die es braucht).
//! 2. Datei `gens/<name>.rs` mit einer Struktur, die `Generator` erfüllt (Vorlage: `vent.rs`).
//! 3. In `all()` unten eintragen. Der Befehls-Name (`key`) ist der der App (`data-cmd`), dann wird der Knopf in der
//!    linken Leiste von selbst bedienbar.
//!
//! Formen entstehen wie `createPolyline` in src/shapeTransform.ts (Welt-Pixel = mm × 2, Y nach oben), jedes Teil als
//! eigene Gruppe, auf Laser-Betten mit der stärksten Linien-Ebene, danach ausgewählt.
pub mod around;
pub mod birdhouse;
pub mod birth_letter;
pub mod box3d;
pub mod boxgen;
pub mod boxkit;
pub mod form;
pub mod stage;
pub mod candy_holder;
mod cellplan;
pub mod divider;
pub mod family;
pub mod fold_box;
pub mod shape_box;
pub mod shelf;
pub mod hinge;
pub mod joint;
pub mod letter_topper;
pub mod look;
pub mod mandala;
pub mod material_test;
pub mod orn;
pub mod presets;
pub mod name_gen;
pub mod oldapp;
pub mod own;
pub mod puzzle;
pub mod qr;
pub mod scale;
pub mod shadow_box;
pub mod layer_orn;
pub mod slat_wall;
pub mod slot_orn;
pub mod stamp;
pub mod more;
pub mod standee;
pub(crate) use crate::symbols;
pub mod thumbs;
pub mod tiles;
pub mod smallpart;
pub mod test_card;
pub mod vent;
pub mod wing_ribs;
pub mod platelist;
pub mod peg_wall;
pub mod led_sign;
pub mod metal_part;
pub mod one_sign;
pub mod build3d;
pub mod phone_stand;
pub mod letter_stencil;
pub mod perp_cal;
pub mod table_lamp;
pub mod game_board;
pub mod coat_rack;
pub mod wood_tray;
pub mod garden_house;
pub mod wall_clock;
pub mod coaster_set;
pub mod growth_chart;
pub mod fire_basket;
pub mod stool_gen;
pub mod garden_stake;
pub mod tier_stand;
pub mod tealight_holder;
pub mod book_ends;
pub mod wine_rack;
pub mod pen_holder;
pub mod cable_holder;
pub mod plant_stand;
pub mod marble_run;
pub mod bit_holder;
pub mod dice_tower;
pub mod place_card;
pub mod wind_spinner;
pub mod money_box;
pub mod headphone_stand;
pub mod medal_hanger;
pub mod napkin_holder;
pub mod laptop_stand;
pub mod egg_stand;
pub mod weaving_loom;
pub mod advent_cal;
pub mod slot_animals;
pub mod vehicle;
pub mod jewel_stand;
pub mod roll_holder;
pub mod brain_game;
pub mod village_house;
pub mod pet_bowl;
pub mod cut_board;
pub mod cleat_holder;
pub mod shop_gauge;
pub mod easel_stand;
pub mod spin_top;
pub mod four_row;
pub mod candle_arch;
pub mod mobile_hang;
pub mod trellis_gen;
pub mod clamp_kit;
pub mod gate_fill;
pub mod tube_cut;
pub mod ring_art;
pub mod sound_art;
pub mod word_art;
pub mod word_tiles;
#[cfg(test)]
mod lagtimes;

use crate::edit::new_id;
use crate::project::MM_TO_PX;
use crate::shapes::update_polyline_bounds;
use crate::texts::Texts;
use crate::theme;
use eframe::egui::{self, Color32, Rect, Vec2};
use serde_json::{json, Value};


/// Die kleinen Bilder für die Auswahl (Symbole, Themen) einmal rechnen. Der erste Generator, den man öffnet, soll nicht
/// darauf warten müssen: main.rs ruft das gleich nach dem Start im Hintergrund auf
pub fn prepare() {
    tiles::library();
    more::pics();
}

pub type XY = [f64; 2];

/// Trennzeichen in Listen (Namen, Wörter, Schilder); „，“ und „、“ schreibt die chinesische Tastatur
pub const COMMA: [char; 3] = [',', '，', '、'];
/// … auch Strichpunkte
pub const COMMAS: [char; 5] = [',', ';', '，', '、', '；'];
/// … und neue Zeilen
pub const COMMAS_LINES: [char; 6] = [',', ';', '\n', '，', '、', '；'];

/// eine Linie in mm (Y nach oben) mit Bahn-Art (`millingMode` der App: outside, inside, on-line, pocket …)
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub pts: Vec<XY>,
    pub closed: bool,
    pub mode: &'static str,
}

impl Line {
    pub fn closed(pts: Vec<XY>, mode: &'static str) -> Self {
        Line { pts, closed: true, mode }
    }
    #[allow(dead_code)]
    pub fn open(pts: Vec<XY>, mode: &'static str) -> Self {
        Line { pts, closed: false, mode }
    }
}

/// ein Teil = eine Gruppe auf dem Bett
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub lines: Vec<Line>,
    /// Name des Teils (`source` der Formen, höchstens 40 Zeichen)
    pub label: String,
}

/// Knöpfe ohne eigenes Fenster: welches Fenster aufgeht und was darin gewählt ist
fn alias(key: &str) -> (&str, &str) {
    if key == "holePatterns" {
        ("own", "b:mounts")
    } else {
        (key, "")
    }
}

/// wie die Teile aufs Bett kommen
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Layout {
    /// nebeneinander mit 5 mm Abstand, zusammen in der Bettmitte (Zahnrad, Kisten-Teile …)
    #[default]
    Row,
    /// Lage untereinander wie gerechnet, das Ganze in die Bettmitte
    #[allow(dead_code)]
    Keep,
    /// alles um diesen festen Betrag (mm) verschieben, wie vom Generator gerechnet (Scharnier, Mandala, QR, Puzzle …)
    Offset(XY),
}

#[derive(Clone, Debug, Default)]
pub struct Out {
    pub parts: Vec<Part>,
    pub layout: Layout,
    /// graue Zeilen unter der Vorschau
    pub info: Vec<String>,
    /// gelbe Hinweise
    pub warn: Vec<String>,
    /// Meldung in der Konsole nach „Aufs Bett“
    pub done: String,
}

impl Out {
    /// „Aufs Bett“ geht, sobald es eine Linie gibt
    pub fn ok(&self) -> bool {
        self.parts.iter().any(|p| p.lines.iter().any(|l| l.pts.len() >= 2))
    }
}

/// ein Bild in einem Teil (Geburtsbuchstabe): mm im Teil wie die Linien, unten links bei `x`/`y`, Breite `w`
#[derive(Clone, Debug)]
pub struct ImgPlace {
    /// Nummer des Teils in `Out::parts`
    pub part: usize,
    pub name: String,
    pub pic: std::sync::Arc<crate::picture::Loaded>,
    pub w: f64,
    pub x: f64,
    pub y: f64,
    /// Maske: nur innerhalb dieses Rings gravieren (mm im Teil wie die Linien; Puzzle-Umriss, pz_insert der App)
    pub mask: Option<Vec<XY>>,
}

/// Das Puzzle liegt über einem ausgewählten Bild: Kennung des Bilds und (mit „Nur im Puzzle gravieren“) der Umriss als
/// Maske in mm auf dem Bett. Der Lauf ist dann später nicht bearbeitbar, weil das Bild nicht zu ihm gehört
#[derive(Clone, Debug, PartialEq)]
pub struct OverImage {
    pub id: String,
    pub ring: Option<Vec<XY>>,
}

/// was der Generator von der Umgebung wissen darf
pub struct Ctx<'a> {
    pub tx: &'a Texts,
    /// Bett in mm
    pub bed: XY,
    /// Maschinen-Art des aktiven Betts (mill, laser, plasma, lathe, plotter)
    pub mode: &'a str,
    /// Fräser-Ø beim Fräsen, wenn bekannt
    pub tool_d: Option<f64>,
}

pub trait Generator {
    /// Befehl der App (`data-cmd` in der linken Leiste), z. B. "vent"
    fn key(&self) -> &'static str;
    /// Schlüssel der gespeicherten Werte (wie in der App, z. B. "cnc_craft_vent")
    fn store_key(&self) -> &'static str;
    /// Text-Schlüssel des Fenstertitels und der Beschreibung
    fn title_key(&self) -> &'static str;
    fn desc_key(&self) -> Option<&'static str> {
        None
    }
    /// Text-Schlüssel des Knopfs „Aufs Bett“
    fn place_key(&self) -> &'static str;
    /// gespeicherte Werte übernehmen (alles Unbekannte oder Falsche bleibt bei der Vorgabe)
    fn load(&mut self, saved: &str);
    fn save(&self) -> String;
    /// zurück zu den Vorgaben
    fn reset(&mut self);
    /// Felder (in einem zweispaltigen Raster: Beschriftung, Eingabe)
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx);
    /// rechnen (wird nur gerufen, wenn sich `cache_key()` geändert hat)
    fn build(&self, c: &Ctx) -> Out;
    /// Schlüssel für die zwischengespeicherte Rechnung (Standard: die gespeicherten Werte)
    fn cache_key(&self) -> String {
        self.save()
    }
    /// Maschine: `no_z` = das verbundene Board meldet keine Z-Strecke (`$132`, siehe `test_card::no_z`); vor jedem Bild
    fn machine(&mut self, _no_z: bool) {}
    /// braucht `tool_d` (für Hinweise, bei den Verbindungen auch für die Formen): das Fenster reicht den eingestellten Fräser durch
    fn tool_hints(&self) -> bool {
        false
    }
    /// eigenes Einfügen statt `place()`: Formen mit eigenen Ebenen und Werten (Testkarte). `None` = wie immer
    fn own_place(&self, _c: &Ctx) -> Option<OwnPlace> {
        None
    }
    /// Bilder des alten Laufs beim Bearbeiten (editImages der App: Name, Datei-Inhalt); beim normalen Öffnen leer
    fn edit_images(&mut self, _pics: &[(String, Vec<u8>)]) {}
    /// Bilder der letzten Rechnung (Geburtsbuchstabe); sie kommen vor den Linien ihres Teils aufs Bett
    fn images(&self) -> Vec<ImgPlace> {
        Vec::new()
    }
    /// Bilder nur für die Vorschau (Puzzle: das ausgewählte Bild darunter)
    fn preview_images(&self) -> Vec<ImgPlace> {
        self.images()
    }
    /// das Fenster geht auf: Auswahl, Laser-Ebenen, letzte Box (around.rs)
    fn opened(&mut self, _a: &around::Around) {}
    /// Knopf, der dieses Fenster mit einer bestimmten Auswahl öffnet (Lochbilder → Teile)
    fn preset(&mut self, _what: &str) {}
    /// Puzzle über einem ausgewählten Bild (genpost.rs setzt die Maske)
    fn over_image(&self) -> Option<OverImage> {
        None
    }
    /// Maus in der flachen Vorschau und was darüber gezeichnet wird (Namen-Generator: Symbole ziehen); `true` bei
    /// `has_overlay`, sonst ist die Vorschau nur ein Bild
    fn has_overlay(&self) -> bool {
        false
    }
    fn overlay(&mut self, _p: &egui::Painter, _r: &egui::Response, _m: &look::MapMm) {}
    /// gehört die Maus gerade dem Generator (Symbol unter der Maus oder am Haken)? Sonst verschiebt Ziehen die Ansicht
    fn overlay_takes(&self, _r: &egui::Response, _m: &look::MapMm) -> bool {
        false
    }
    /// eigenes Vorschau-Bild statt der flachen Teile (Pralinen-Halter: Schichten bzw. Streifen und Zelt); nach `build`
    fn sketch(&self, _c: &Ctx) -> Option<look::Scene> {
        None
    }
    /// 3D-Ansicht der fertigen Kiste (Kisten, Vogelhaus, Formbox): Platten ohne Schnittspalt (JSON wie boxgen.rs) und
    /// Dicke; `None` = der Generator hat keine 3D-Ansicht, leere Liste = gerade nichts zu zeigen
    fn panels3d(&self, _c: &Ctx) -> Option<(Value, f64)> {
        None
    }
    /// hat der Generator eine 3D-Ansicht (Knöpfe „Platten“ / „3D-Ansicht“)?
    fn has3d(&self) -> bool {
        false
    }
    /// Text unter der 3D-Ansicht und als Tipp
    fn hint3d(&self) -> &'static str {
        "box.view.hint"
    }
    /// Blick beim Öffnen und nach einem Doppelklick
    fn cam3d(&self) -> box3d::Cam {
        box3d::Cam::default()
    }
    /// Farben der Vorschau wie im Fenster der App (Standard: Holz)
    fn look(&self, _c: &Ctx, _out: &Out) -> look::Look {
        look::Look::wood()
    }
    /// Ebenen beim Einfügen (Standard: alles auf die Schnitt-Ebene)
    fn mark_rule(&self) -> MarkRule {
        MarkRule::Cut
    }
    /// Anfang der Gruppen-Kennung des Teils Nummer `part` wie in der App (Standard: der Befehls-Name)
    fn group_prefix(&self, _part: usize) -> &'static str {
        self.key()
    }
}

/// Wohin Ritzlinien und gravierte Flächen kommen (Ebenen wie in den Fenstern der App, src-ui/gens4.rs lay_last / lay_asc)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MarkRule {
    /// alles auf die Schnitt-Ebene
    Cut,
    /// Linien-Ebenen nach Leistung absteigend, Ritzlinien = letzte; Gravur-Flächen = erste Füll-Ebene
    Last,
    /// Ritzlinien = erste nach Leistung aufsteigend; Gravur-Flächen = erste Füll-Ebene
    Asc,
}

/// Ebenen der Zeichnung für das Einfügen: Schnitt = stärkste Linien-Ebene, `last`/`asc` = schwächste nach den beiden
/// Sortierungen der App (stabil, Gleichstand bleibt in Reihenfolge), `fill` = erste Füll-Ebene
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layers {
    pub cut: Option<String>,
    pub last: Option<String>,
    pub asc: Option<String>,
    pub fill: Option<String>,
}
impl Layers {
    pub fn of(list: &[Value]) -> Layers {
        let id = |l: &Value| l.get("id").and_then(Value::as_str).map(String::from);
        let power = |l: &Value| crate::jobtext::js_number(l.get("power"));
        let lines: Vec<&Value> = list.iter().filter(|l| l.get("mode").and_then(Value::as_str) == Some("line")).collect();
        // Array.sort mit (a, b) => Zahl: stabil, NaN zählt als „gleich“
        let sorted = |desc: bool| {
            let mut v = lines.clone();
            v.sort_by(|a, b| {
                let d = if desc { power(b) - power(a) } else { power(a) - power(b) };
                d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
            });
            v
        };
        let (desc, asc) = (sorted(true), sorted(false));
        Layers {
            cut: desc.first().and_then(|l| id(l)),
            last: desc.last().and_then(|l| id(l)),
            asc: asc.first().and_then(|l| id(l)),
            fill: list.iter().find(|l| l.get("mode").and_then(Value::as_str) == Some("fill")).and_then(id),
        }
    }
    /// Ebenen für Schnitt, Ritzlinien und Gravur-Flächen nach der Regel des Generators
    pub fn pick(&self, rule: MarkRule) -> Lay<'_> {
        let cut = self.cut.as_deref();
        match rule {
            MarkRule::Cut => Lay { cut, mark: cut, eng: cut },
            MarkRule::Last => Lay { cut, mark: self.last.as_deref(), eng: self.fill.as_deref() },
            MarkRule::Asc => Lay { cut, mark: self.asc.as_deref(), eng: self.fill.as_deref() },
        }
    }
}
/// gravierte Flächen in drei Stufen hell, mittel, dunkel (eigene Ebenen bzw. Tiefen beim Einfügen, genpost.rs)
pub const TONE_MODES: [&str; 3] = ["engraveArea1", "engraveArea2", "engraveArea3"];

/// Ebenen-Kennungen beim Einfügen: Schnitte, Ritzlinien (engrave/mark), gravierte Flächen (engraveArea)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lay<'a> {
    pub cut: Option<&'a str>,
    pub mark: Option<&'a str>,
    pub eng: Option<&'a str>,
}

/// eine Form für `place_own` (mm, Y nach oben) – wie `createPolyline(pts, closed, mode, extra)` der App
#[derive(Clone, Debug, PartialEq)]
pub struct OwnShape {
    pub pts: Vec<XY>,
    pub closed: bool,
    /// `millingMode`
    pub mode: &'static str,
    /// Laser-Ebene (Name, Werte): wird mit `Project::ensure_layer` geholt oder angelegt, Kennung -> `laserLayerId`
    pub layer: Option<(String, serde_json::Map<String, Value>)>,
    /// weitere Felder der Form in dieser Reihenfolge (z. B. `laserOverride`, `cardCell`)
    pub extra: serde_json::Map<String, Value>,
}

/// Ergebnis von `own_place`: alle Formen eine Gruppe, um `offset` (mm) verschoben
#[derive(Clone, Debug, PartialEq)]
pub struct OwnPlace {
    pub shapes: Vec<OwnShape>,
    /// Anfang der Gruppen-Kennung (`{prefix}-…`)
    pub prefix: &'static str,
    /// `source` jeder Form
    pub source: String,
    pub offset: XY,
    /// Meldung in der Konsole
    pub done: String,
}

/// Formen aus `own_place` (Welt-Pixel). Ebenen werden beim ersten Gebrauch je Name geholt oder angelegt (in der
/// Reihenfolge der Formen); Feld-Reihenfolge wie createPolyline: id, type, points, closed, x, y, w, h, rotation,
/// millingMode, millingDepth (-2), groupId, source, laserLayerId, dann `extra`. Punkte werden nicht verändert.
pub fn place_own(op: &OwnPlace, project: &mut crate::project::Project, seed: &mut u64) -> Vec<Value> {
    let gid = format!("{}-{}", op.prefix, new_id(seed));
    let mut ids: Vec<(String, String)> = Vec::new();
    let mut made = Vec::new();
    for sh in &op.shapes {
        let lid = sh.layer.as_ref().map(|(name, data)| match ids.iter().find(|(n, _)| n == name) {
            Some((_, id)) => id.clone(),
            None => {
                let id = project.ensure_layer(name, data, seed);
                ids.push((name.clone(), id.clone()));
                id
            }
        });
        let mut s = json!({
            "id": new_id(seed), "type": "polyline",
            "points": sh.pts.iter().map(|q| json!({ "x": (q[0] + op.offset[0]) * MM_TO_PX, "y": (q[1] + op.offset[1]) * MM_TO_PX })).collect::<Vec<_>>(),
            "closed": sh.closed, "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0,
            "millingMode": sh.mode, "millingDepth": -2.0,
            "groupId": gid, "source": op.source,
        });
        if let Some(l) = lid {
            s["laserLayerId"] = l.into();
        }
        if let Some(m) = s.as_object_mut() {
            for (k, v) in &sh.extra {
                m.insert(k.clone(), v.clone());
            }
        }
        update_polyline_bounds(&mut s);
        made.push(s);
    }
    made
}

/// alle Generatoren des Probestücks
pub fn all() -> Vec<Box<dyn Generator>> {
    vec![
        Box::new(vent::Vent::default()),
        Box::new(boxgen::BoxGen::default()),
        Box::new(shape_box::ShapeBox::default()),
        Box::new(fold_box::FoldBox::default()),
        Box::new(birdhouse::Birdhouse::default()),
        Box::new(candy_holder::CandyHolder::default()),
        Box::new(shelf::Shelf::default()),
        Box::new(divider::Divider::default()),
        Box::new(hinge::Hinge::default()),
        Box::new(joint::Joint::default()),
        Box::new(scale::Scale::default()),
        Box::new(qr::Qr::default()),
        Box::new(puzzle::Puzzle::default()),
        Box::new(mandala::Mandala::default()),
        Box::new(own::Own::default()),
        Box::new(smallpart::Small::new("label")),
        Box::new(smallpart::Small::new("keychain")),
        Box::new(smallpart::Small::new("frame")),
        Box::new(orn::Ornament::default()),
        Box::new(slot_orn::SlotOrnament::default()),
        Box::new(standee::Standee3::default()),
        Box::new(slat_wall::SlatWallGen::default()),
        Box::new(shadow_box::ShadowBox::default()),
        Box::new(layer_orn::LayerOrnament::default()),
        Box::new(family::Family::default()),
        Box::new(letter_topper::LetterTopper::default()),
        Box::new(word_tiles::WordTiles::default()),
        Box::new(word_art::WordArt::default()),
        Box::new(wing_ribs::WingRibs::default()),
        Box::new(peg_wall::PegWall::default()),
        Box::new(led_sign::LedSign::default()),
        Box::new(one_sign::OneSign::default()),
        Box::new(letter_stencil::LetterStencil::default()),
        Box::new(phone_stand::PhoneStand::default()),
        Box::new(perp_cal::PerpCal::default()),
        Box::new(table_lamp::TableLamp::default()),
        Box::new(game_board::GameBoard::default()),
        Box::new(coat_rack::CoatRack::default()),
        Box::new(wood_tray::WoodTray::default()),
        Box::new(garden_house::GardenHouse::default()),
        Box::new(wall_clock::WallClock::default()),
        Box::new(coaster_set::CoasterSet::default()),
        Box::new(growth_chart::GrowthChart::default()),
        Box::new(fire_basket::FireBasket::default()),
        Box::new(stool_gen::StoolGen::default()),
        Box::new(garden_stake::GardenStake::default()),
        Box::new(tier_stand::TierStand::default()),
        Box::new(tealight_holder::TealightHolder::default()),
        Box::new(book_ends::BookEnds::default()),
        Box::new(wine_rack::WineRack::default()),
        Box::new(pen_holder::PenHolder::default()),
        Box::new(cable_holder::CableHolder::default()),
        Box::new(plant_stand::PlantStand::default()),
        Box::new(marble_run::MarbleRun::default()),
        Box::new(bit_holder::BitHolder::default()),
        Box::new(dice_tower::DiceTower::default()),
        Box::new(place_card::PlaceCard::default()),
        Box::new(wind_spinner::WindSpinner::default()),
        Box::new(money_box::MoneyBox::default()),
        Box::new(headphone_stand::HeadphoneStand::default()),
        Box::new(medal_hanger::MedalHanger::default()),
        Box::new(napkin_holder::NapkinHolder::default()),
        Box::new(laptop_stand::LaptopStand::default()),
        Box::new(egg_stand::EggStand::default()),
        Box::new(weaving_loom::WeavingLoom::default()),
        Box::new(advent_cal::AdventCal::default()),
        Box::new(slot_animals::SlotAnimals::default()),
        Box::new(vehicle::Vehicle::default()),
        Box::new(jewel_stand::JewelStand::default()),
        Box::new(roll_holder::RollHolder::default()),
        Box::new(brain_game::BrainGame::default()),
        Box::new(village_house::VillageHouse::default()),
        Box::new(pet_bowl::PetBowl::default()),
        Box::new(cut_board::CutBoard::default()),
        Box::new(cleat_holder::CleatHolder::default()),
        Box::new(shop_gauge::ShopGauge::default()),
        Box::new(easel_stand::EaselStand::default()),
        Box::new(spin_top::SpinTop::default()),
        Box::new(four_row::FourRow::default()),
        Box::new(candle_arch::CandleArch::default()),
        Box::new(mobile_hang::MobileHang::default()),
        Box::new(trellis_gen::TrellisGen::default()),
        Box::new(clamp_kit::ClampKit::default()),
        Box::new(gate_fill::GateFill::default()),
        Box::new(metal_part::MetalPart::default()),
        Box::new(tube_cut::TubeCut::default()),
        Box::new(ring_art::RingArt::default()),
        Box::new(sound_art::SoundArt::default()),
        Box::new(birth_letter::BirthLetter::default()),
        Box::new(name_gen::NameGen::default()),
        Box::new(test_card::TestCard::default()),
        Box::new(material_test::MatTestGen::default()),
    ]
}

// ------------------------------------------------------------------ Felder

/// Zahlenfeld mit Beschriftung und Einheit
pub fn num(ui: &mut egui::Ui, label: String, v: &mut f64, min: f64, max: f64, step: f64, unit: &str) -> bool {
    num_on(ui, true, label, v, min, max, step, unit)
}

/// … `on` = false: gesperrt (grau)
#[allow(clippy::too_many_arguments)]
pub fn num_on(ui: &mut egui::Ui, on: bool, label: String, v: &mut f64, min: f64, max: f64, step: f64, unit: &str) -> bool {
    // die Einheit steht schon hinter dem Feld
    let label = if unit == "mm" { label.trim_end_matches(" (mm)").to_string() } else { label };
    ui.label(crate::unitfld::label(&label));
    let digits = if step >= 1.0 { 0 } else if step >= 0.1 { 1 } else { 2 };
    // Längen und Vorschübe: bei Zoll in Zoll (unitfld.rs), der Wert bleibt mm
    let kind = crate::unitfld::Kind::parse(unit).or_else(|| crate::unitfld::label_kind(&label)).filter(|_| crate::unitfld::inch());
    let size = [form::NUM_W, form::FIELD_H];
    let id = ui.scope_id().with(("num", &label));
    let pull = if crate::unitfld::inch() && kind.is_some() { crate::units::inch_step(step.max(1e-6)) * crate::units::MM_PER_IN } else { step };
    let r = form::right(ui, |ui| {
        form::unit(ui, kind.filter(|_| !unit.is_empty()).map_or(unit, |k| k.name(true)));
        ui.add_enabled_ui(on, |ui| {
            let a = match kind {
                Some(kind) => ui.add_sized(size, |ui: &mut egui::Ui| crate::unitfld::drag_len(ui, v, min, max, step, digits.max(2), kind, false)),
                None => ui.add_sized(size, crate::calcnum::dv(egui::DragValue::new(v)).range(min..=max).speed(step).max_decimals(digits.max(2)).min_decimals(0)),
            }
            .changed();
            let b = form::slider(ui, id, v, min, max, pull, form::COL - form::NUM_W - form::UNIT_W - 12.0);
            a || b
        })
        .inner
    });
    ui.end_row();
    r
}

/// Auswahl aus festen Werten; Texte `prefix + wert`
pub fn pick(ui: &mut egui::Ui, tx: &Texts, id: &str, label: String, v: &mut String, list: &[&str], prefix: &str) -> bool {
    let before = v.clone();
    let mut opts: Vec<(String, String)> = list.iter().map(|k| (k.to_string(), name_of(tx, prefix, k))).collect();
    if !list.contains(&v.as_str()) {
        opts.push((v.clone(), name_of(tx, prefix, v)));
    }
    choose(ui, id, label, v, &opts);
    *v != before
}
/// Name eines Auswahlwerts; was mehrere Generatoren anbieten, hat seinen Namen unter `form.` (Umrisse aus contours.rs),
/// `top.` (Oberkanten aus motifs.rs), `box.pat.` (Motive) oder `sym.` (Symbole)
pub fn name_of(tx: &Texts, prefix: &str, k: &str) -> String {
    let own = format!("{prefix}{k}");
    let shared = || ["form.", "top.", "box.pat.", "sym."].iter().map(|p| format!("{p}{k}")).find(|q| tx.has_key(q));
    if tx.has_key(&own) { tx.t(&own) } else { tx.t(&shared().unwrap_or(own)) }
}
/// Formen eines Generators und dahinter die gemeinsamen Umrisse
pub fn forms(own: &[&'static str], more: &[&'static str]) -> Vec<&'static str> {
    [own, more].concat()
}
/// Auswahl mit Beschriftung: als Bilder, wo es welche gibt (thumbs.rs; Motive und Anlässe: more.rs), sonst als Knöpfe oder Liste
pub fn choose(ui: &mut egui::Ui, id: &str, label: String, v: &mut String, opts: &[(String, String)]) {
    #[cfg(test)]
    tests::OFFERED.with(|l| l.borrow_mut().push((id.to_string(), opts.to_vec())));
    if thumbs::has(id) {
        thumbs::choice(ui, id, label, v, opts);
        return;
    }
    if more::are_motifs(opts) {
        more::motifs(ui, id, label, v, opts);
        return;
    }
    ui.label(label);
    form::choice(ui, id, v, opts);
    ui.end_row();
}

/// Haken
pub fn check(ui: &mut egui::Ui, label: String, v: &mut bool) -> bool {
    ui.label(label);
    tick(ui, true, v)
}
/// nur das Kästchen, rechtsbündig in der zweiten Spalte (die Beschriftung steht schon da)
pub fn tick(ui: &mut egui::Ui, on: bool, v: &mut bool) -> bool {
    let r = form::right(ui, |ui| form::toggle(ui, on, v));
    ui.end_row();
    r
}

/// Anlässe der Textvorschläge (Texte `say.<anlass>` und `say.<anlass>.1` … `.3`)
pub const OCCASIONS: [&str; 22] = [
    "christmas", "newyear", "easter", "spring", "summer", "autumn", "winter", "halloween", "valentine", "wedding", "birthday", "baby", "family", "thanks", "friends", "home", "kitchen", "garden",
    "workshop", "pets", "school", "sport",
];

/// Textfeld für Deko-Texte: daneben ein Knopf mit fertigen Sprüchen nach Anlass (Jahreszeiten, Feste); `hint` = grauer
/// Platzhalter (leer = keiner)
pub fn deco_text(ui: &mut egui::Ui, tx: &Texts, label: String, v: &mut String, max: usize, hint: &str) -> bool {
    ui.label(label);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let bw = form::FIELD_H + 4.0;
        changed |= ui.add_sized([form::COL - bw - 4.0, form::FIELD_H], crate::theme::line(v).char_limit(max).hint_text(hint)).changed();
        changed |= say_menu(ui, tx, v, max);
    });
    ui.end_row();
    changed
}

/// Knopf mit fertigen Sprüchen nach Anlass; ein Klick setzt den Spruch ein (auf `max` Zeichen gekürzt)
pub fn say_menu(ui: &mut egui::Ui, tx: &Texts, v: &mut String, max: usize) -> bool {
    let mut changed = false;
    // Knopf selbst gezeichnet (Sprechblase mit drei Punkten): Sonderzeichen fehlen in der Schrift
    let (r, resp) = ui.allocate_exact_size(Vec2::new(form::FIELD_H + 4.0, form::FIELD_H), egui::Sense::click());
    let hot = resp.hovered() || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let p = ui.painter();
    p.rect(r, 6, theme::BG_INPUT, egui::Stroke::new(1.0, if hot { theme::ACCENT } else { theme::BORDER }), egui::StrokeKind::Inside);
    let c = r.center();
    let col = if hot { theme::ACCENT } else { theme::TEXT };
    let b = Rect::from_center_size(c - Vec2::new(0.0, 1.5), Vec2::new(16.0, 11.0));
    p.rect_stroke(b, 3, egui::Stroke::new(1.4, col), egui::StrokeKind::Middle);
    p.line_segment([egui::pos2(b.left() + 4.0, b.bottom()), egui::pos2(b.left() + 3.0, b.bottom() + 4.0)], egui::Stroke::new(1.4, col));
    p.line_segment([egui::pos2(b.left() + 3.0, b.bottom() + 4.0), egui::pos2(b.left() + 8.0, b.bottom())], egui::Stroke::new(1.4, col));
    for dx in [-4.0, 0.0, 4.0] {
        p.circle_filled(b.center() + Vec2::new(dx, 0.0), 1.2, col);
    }
    let resp = resp.on_hover_text(tx.t("say.tip")).on_hover_cursor(egui::CursorIcon::PointingHand);
    egui::Popup::menu(&resp).show(|ui| {
        crate::theme::section(ui, &tx.t("say.title"));
        for o in OCCASIONS {
            ui.menu_button(tx.t(&format!("say.{o}")), |ui| {
                for n in 1..=3 {
                    let t = tx.t(&format!("say.{o}.{n}"));
                    if ui.button(&t).clicked() {
                        *v = t.chars().take(max).collect();
                        changed = true;
                        ui.close();
                    }
                }
            });
        }
    });
    changed
}

/// Textfeld
pub fn text(ui: &mut egui::Ui, label: String, v: &mut String, max: usize) -> bool {
    text_hint(ui, label, v, max, "")
}
/// Textfeld mit grauem Beispiel
pub fn text_hint(ui: &mut egui::Ui, label: String, v: &mut String, max: usize, hint: &str) -> bool {
    ui.label(label);
    let r = ui.add_sized([form::COL, form::FIELD_H], crate::theme::line(v).char_limit(max).hint_text(hint)).changed();
    ui.end_row();
    r
}

/// neuer Zufallswert für „🎲“: `1 + floor(random * 99999)` wie in der App (Zeit als Quelle, kein Zufalls-Baustein nötig)
pub fn random_seed() -> f64 {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as u64 ^ d.as_secs().wrapping_mul(0x9e37_79b9)).unwrap_or(1);
    let h = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 33;
    1.0 + (h % 99999) as f64
}

// ------------------------------------------------------------------ gespeicherte Werte lesen

thread_local! {
    /// Mitschrift der `take_…`: welche Werte ein Generator liest und in welchen Grenzen (nur solange `limits_of` läuft)
    static SEEN: std::cell::RefCell<Option<Vec<(String, Value)>>> = const { std::cell::RefCell::new(None) };
}
fn seen(k: &str, what: impl FnOnce() -> Value) {
    SEEN.with(|s| {
        if let Some(l) = s.borrow_mut().as_mut().filter(|l| !l.iter().any(|(n, _)| n == k)) {
            l.push((k.to_string(), what()));
        }
    });
}
/// Grenzen und Auswahllisten der Werte eines Generators (Name, `{min, max}` oder `{options}`), soweit er sie mit `take_…` liest
pub fn limits_of(g: &mut dyn Generator) -> Vec<(String, Value)> {
    SEEN.with(|s| *s.borrow_mut() = Some(Vec::new()));
    let now = g.save();
    g.load(&now);
    SEEN.with(|s| s.borrow_mut().take()).unwrap_or_default()
}

/// Zahl aus gespeicherten Werten, nur wenn sie stimmt (endlich und im Bereich)
pub fn take_num(s: &Value, k: &str, v: &mut f64, min: f64, max: f64) {
    // Maße ohne eigene Obergrenze: 100 m reichen immer. Größere Zahlen (kaputte Datei, KI-Zugang) rechnen sonst ohne Ende.
    // Eine eigene Grenze bleibt, wie sie ist (Zufallszahlen gehen bis 4 Milliarden)
    let max = if max == f64::MAX { 1e5 } else { max };
    seen(k, || json!({ "min": min, "max": max }));
    if let Some(x) = s.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x >= min && *x <= max) {
        *v = x;
    }
}
/// wie `take_nums` der App: nur endlich und `>= 0` (bei `positive` `> 0`) wird übernommen, danach klemmt das Fenster auf
/// seine Grenzen (`num(…, min, max)`) – hier gleich beim Lesen
pub fn take_num_clamped(s: &Value, k: &str, v: &mut f64, min: f64, max: f64, positive: bool) {
    seen(k, || json!({ "min": min, "max": max }));
    if let Some(x) = s.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite() && if positive { *x > 0.0 } else { *x >= 0.0 }) {
        *v = x.clamp(min, max);
    }
}
/// Wünsche von außen (KI-Zugang, Bilder): eine andere Vorlage bringt ihre eigenen Maße mit, wie beim Anklicken im Fenster
pub fn take_kind(g: &mut dyn Generator, want: &serde_json::Map<String, Value>) -> bool {
    let now: Value = serde_json::from_str(&g.save()).unwrap_or_default();
    let new: serde_json::Map<String, Value> = ["kind", "build", "type"].iter().filter_map(|k| want.get_key_value(*k)).filter(|(k, w)| w.is_string() && now[k.as_str()].is_string() && now[k.as_str()] != **w).map(|(k, w)| (k.clone(), w.clone())).collect();
    if !new.is_empty() {
        g.load(&Value::Object(new.clone()).to_string());
    }
    !new.is_empty()
}
pub fn take_enum(s: &Value, k: &str, v: &mut String, list: &[&str]) {
    seen(k, || json!({ "options": list }));
    if let Some(x) = s.get(k).and_then(|x| x.as_str()).filter(|x| list.contains(x)) {
        *v = x.to_string();
    }
}
pub fn take_bool(s: &Value, k: &str, v: &mut bool) {
    if let Some(x) = s.get(k).and_then(|x| x.as_bool()) {
        *v = x;
    }
}
pub fn take_text(s: &Value, k: &str, v: &mut String, max: usize) {
    if let Some(x) = s.get(k).and_then(|x| x.as_str()) {
        *v = x.chars().take(max).collect();
    }
}

// ------------------------------------------------------------------ aufs Bett

fn bounds(lines: &[Line]) -> Option<[f64; 4]> {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for q in lines.iter().flat_map(|l| l.pts.iter()) {
        b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])];
    }
    (b[0].is_finite() && b[2].is_finite()).then_some(b)
}

/// Teile als Formen (Welt-Pixel), in die Bettmitte. `prefix` = Anfang der Gruppen-Kennung (wie die App: "vent-…")
#[allow(dead_code)]
pub fn place(out: &Out, bed: XY, layer: Option<&str>, prefix: &str, seed: &mut u64) -> Vec<Value> {
    place_all(out, &[], bed, Lay { cut: layer, mark: layer, eng: layer }, None, prefix, seed).0
}

/// wie `place`, dazu Bilder (createImageShape, Füll-Ebene `fill`, Gruppe und `source` ihres Teils) vor den Linien
/// ihres Teils – wie bl_place. Zweiter Wert: Quellbilder der neuen Bild-Formen (`src`, Graustufen) für die Anzeige
pub fn place_all(out: &Out, imgs: &[ImgPlace], bed: XY, lay: Lay, fill: Option<&str>, prefix: &str, seed: &mut u64) -> (Vec<Value>, Vec<(String, crate::picture::Source)>) {
    place_all_by(out, imgs, bed, lay, fill, &|_| prefix, seed)
}

/// wie `place_all`, Anfang der Gruppen-Kennung je Teil (Nummer in `out.parts`)
pub fn place_all_by<'p>(out: &Out, imgs: &[ImgPlace], bed: XY, lay: Lay, fill: Option<&str>, prefix: &dyn Fn(usize) -> &'p str, seed: &mut u64) -> (Vec<Value>, Vec<(String, crate::picture::Source)>) {
    let gap = 5.0;
    let mut sources = Vec::new();
    let parts: Vec<(usize, &Part, [f64; 4])> = out.parts.iter().enumerate().filter_map(|(i, p)| bounds(&p.lines).map(|b| (i, p, b))).collect();
    if parts.is_empty() {
        return (Vec::new(), sources);
    }
    // Verschiebung je Teil
    let shifts: Vec<XY> = match out.layout {
        Layout::Row => {
            let total = parts.iter().map(|(_, _, b)| b[2] - b[0]).sum::<f64>() + gap * (parts.len() as f64 - 1.0);
            let mut x = bed[0] / 2.0 - total / 2.0;
            parts
                .iter()
                .map(|(_, _, b)| {
                    let d = [x - b[0], bed[1] / 2.0 - (b[1] + b[3]) / 2.0];
                    x += b[2] - b[0] + gap;
                    d
                })
                .collect()
        }
        Layout::Keep => {
            let all: Vec<Line> = parts.iter().flat_map(|(_, p, _)| p.lines.iter().cloned()).collect();
            let b = bounds(&all).unwrap_or([0.0; 4]);
            let d = [bed[0] / 2.0 - (b[0] + b[2]) / 2.0, bed[1] / 2.0 - (b[1] + b[3]) / 2.0];
            vec![d; parts.len()]
        }
        Layout::Offset(d) => vec![d; parts.len()],
    };
    let mut made = Vec::new();
    for ((pi, p, _), d) in parts.iter().zip(shifts) {
        let gid = format!("{}-{}", prefix(*pi), new_id(seed));
        let source: String = p.label.chars().take(40).collect();
        for im in imgs.iter().filter(|im| im.part == *pi) {
            let Ok((mut s, src)) = crate::picture::create_shape(&im.name, &im.pic, im.w, im.x + d[0], im.y + d[1], seed) else { continue };
            if let Some(f) = fill {
                s["laserLayerId"] = f.into();
            }
            crate::picture::follow_layer(&mut s);
            if let Some(ring) = &im.mask {
                let q: Vec<crate::shapes::Pt> = ring.iter().map(|p| crate::shapes::Pt { x: (p[0] + d[0]) * MM_TO_PX, y: (p[1] + d[1]) * MM_TO_PX }).collect();
                if let Some(uv) = crate::imgtools::uvs(&s, &q) {
                    s["img"]["mask"] = json!([uv]);
                }
            }
            s["groupId"] = gid.clone().into();
            s["source"] = source.clone().into();
            if let Some(u) = s["img"]["src"].as_str() {
                sources.push((u.to_string(), src));
            }
            made.push(s);
        }
        for l in &p.lines {
            let mut pts: Vec<XY> = l.pts.iter().map(|q| [(q[0] + d[0]) * MM_TO_PX, (q[1] + d[1]) * MM_TO_PX]).collect();
            if l.closed && pts.len() > 1 && pts[0] == pts[pts.len() - 1] {
                pts.pop();
            }
            if pts.len() < 2 || (l.closed && pts.len() < 3) {
                continue;
            }
            // „engrave“ = Ritzlinie wie in der App: auf der Linie, flach (-0,3 mm), als Gravur-Linie markiert;
            // „mark“ = feine Hilfslinie (-0,2 mm, sonst wie „engrave“; Plättchen-Ränder in wt_place);
            // „engraveArea“ = gravierte Fläche (Text): Tasche, -0,5 mm (engrave() in src-ui/gens4.rs);
            // „engraveArea1“ … „engraveArea3“ = gravierte Fläche hell / mittel / dunkel (Schicht-Anhänger, genpost.rs)
            let engrave = l.mode == "engrave" || l.mode == "mark" || l.mode == stamp::LINE;
            let tone = TONE_MODES.iter().position(|m| *m == l.mode).map(|t| t + 1);
            let (mode, depth) = match l.mode {
                "engrave" => ("on-line", -0.3),
                "mark" => ("on-line", -0.2),
                "engraveArea" | stamp::FILL => ("pocket", -0.5),
                m if tone.is_some() && m.starts_with("engraveArea") => ("pocket", -0.5),
                stamp::LINE => ("on-line", -0.3),
                m => (m, -2.0),
            };
            let mut s = json!({
                "id": new_id(seed), "type": "polyline",
                "points": pts.iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect::<Vec<_>>(),
                "closed": l.closed, "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0,
                "millingMode": mode, "millingDepth": depth,
            });
            if engrave {
                s["isScore"] = true.into();
            }
            // Symbole auf dem Teil: `stamp::layers` gibt ihnen gleich ihre Ebene
            if l.mode == stamp::LINE || l.mode == stamp::FILL {
                s["stamp"] = if l.mode == stamp::LINE { "line" } else { "fill" }.into();
            }
            // Ebene wie in der App: Ritzlinien auf die Ritz-Ebene, gravierte Flächen auf die Füll-Ebene, sonst Schnitt
            let layer = match l.mode {
                "engrave" | "mark" => lay.mark,
                "engraveArea" => lay.eng,
                _ if tone.is_some() => lay.eng,
                _ => lay.cut,
            };
            if let Some(t) = tone {
                s["loTone"] = t.into();
            }
            if let Some(l) = layer {
                s["laserLayerId"] = l.into();
            }
            s["groupId"] = gid.clone().into();
            s["source"] = p.label.chars().take(40).collect::<String>().into();
            update_polyline_bounds(&mut s);
            made.push(s);
        }
    }
    (made, sources)
}

// ------------------------------------------------------------------ Fenster

/// Ergebnis von „Aufs Bett“
pub struct Placed {
    pub shapes: Vec<Value>,
    /// Quellbilder neuer Bild-Formen (`src`, Graustufen) – main.rs gibt sie der Bild-Anzeige
    pub sources: Vec<(String, crate::picture::Source)>,
    pub done: String,
    /// eigenes Einfügen: `place_own` mit dem Projekt rufen (dann ist `shapes` leer)
    pub own: Option<OwnPlace>,
    /// Befehls-Name des Generators und seine Werte bei OK (für das Kennzeichnen des Laufs, genedit.rs)
    pub kind: &'static str,
    pub settings: String,
    /// Puzzle über einem ausgewählten Bild
    pub over: Option<OverImage>,
    /// das Fenster war zum Bearbeiten eines Laufs offen: die neuen Teile ersetzen die alten
    pub edit: bool,
}

pub struct GenWin {
    gens: Vec<Box<dyn Generator>>,
    open: Option<usize>,
    /// Rechnung des Generators allein und dieselbe mit den Symbolen darauf
    cache: Option<(usize, String, Out)>,
    done: Option<(usize, String, std::rc::Rc<stamp::Done>)>,
    /// Symbole auf den Teilen, je Generator
    stamps: Vec<stamp::Stamps>,
    /// fertig gerechnete Vorschau zur Rechnung in `cache`
    scene: Option<(usize, String, look::Scene)>,
    /// geänderte gespeicherte Werte (Schlüssel, Text) – main.rs schreibt sie beim Speichern
    pub stored: Vec<(&'static str, String)>,
    /// verbundenes Board ohne Z-Strecke (`set_no_z`)
    no_z: bool,
    /// Ø des Standard-Werkzeugs beim Fräsen (`set_bit`), nur für Hinweise
    bit: Option<f64>,
    /// erste Füll-Ebene des Projekts (für Bilder) und die übrigen Ebenen fürs Einfügen (`set_layers`)
    fill: Option<String>,
    layers: Layers,
    /// Bilder der Vorschau als Textur (Zeiger des Bilds, Textur)
    pic_tex: Vec<(usize, egui::TextureHandle)>,
    /// Leiste „Vorlagen“ (presets.rs)
    presets: presets::Presets,
    /// offen zum Bearbeiten eines Laufs: die Werte von vorher (Abbrechen stellt sie wieder her)
    editing: Option<String>,
    /// Vorschau der Kisten: 3D statt Platten (gemerkt unter `VIEW_KEY` wie in der App)
    view3d: bool,
    /// „Auseinander“ 0 … 1 und Blick der 3D-Ansicht (bei jedem Öffnen zurück wie in der App)
    explode: f64,
    cam: box3d::Cam,
    /// Blick, den die Vorlage zuletzt vorgegeben hat: neue Vorlage = neuer Blick, solange niemand gedreht hat
    cam0: box3d::Cam,
    /// Material der 3D-Vorschau (Kennung wie in der Simulation, "off" = Farben des Generators): für Laser und Fräse,
    /// dahinter für Plasma – dort ist es immer Blech (gemerkt unter `MAT_KEYS`)
    mats: [String; 2],
    /// Fenster ist gerade im Plasma-Modus offen
    plasma: bool,
    /// Oberfläche des Materials als Texturen
    tiles: crate::matview::Tiles,
    /// Bild der Grafikkarte (Nummer der Ansicht) und das zuletzt hochgeladene Netz (Schlüssel, Netz)
    gid: u64,
    gpu: Option<(String, std::sync::Arc<crate::mesh3d::GpuMesh>)>,
    /// Deckel und Schubladen offen (Ziel) und wie weit gerade (0 … 1, weich dorthin)
    open3: Vec<bool>,
    /// Szene für ein Bild: gleich alles offen
    look_open: bool,
    open_k: Vec<f64>,
    /// angeklickte Platte in der 3D-Ansicht (Akzentfarbe, Name und Maße oben links)
    sel3: Option<usize>,
    /// Zoom und Blick der Zeichenfläche, 3D bei den flachen Generatoren
    view: stage::View,
    flat3: bool,
    /// fertige 3D-Flächen zu (Generator, Werte, Auseinander)
    s3: Option<(usize, String, u64, box3d::Scene3)>,
    /// Umgebung fürs nächste Öffnen (`set_around`)
    around: around::Around,
    /// gespeicherte Werte der zuletzt erstellten Box (Fächer-Einsatz: „Maße der letzten Box“)
    last_box: Option<Value>,
    calm: Calm,
}

/// Rechnet ein Generator lange, soll ein gezogener Regler trotzdem weich laufen: Solange die Maustaste unten ist, bleibt
/// dann das letzte Ergebnis stehen. Mittlere rechnen dabei höchstens die halbe Zeit, langsame erst, wenn der Regler kurz ruht
#[derive(Default)]
struct Calm {
    /// so lange dauerten Rechnung, 3D-Flächen und Vorschau zuletzt (Sekunden) und wann die Rechnung fertig war
    cost: [f64; 3],
    at: f64,
    /// Werte im letzten Bild und seit wann es sie gibt
    last: String,
    since: f64,
    /// es gilt noch das Ergebnis zu dieser Kennung (`base_key`)
    hold: Option<String>,
}
impl Calm {
    /// ab hier merkt man es beim Ziehen, ab hier ruckelt es
    const SOME: f64 = 0.025;
    const MUCH: f64 = 0.12;
    const REST: f64 = 0.2;
    /// soll das Ergebnis zu den neuen Werten noch warten?
    fn waits(&mut self, now: &str, t: f64, down: bool) -> bool {
        if self.last != now {
            (self.last, self.since) = (now.to_string(), t);
        }
        let cost: f64 = self.cost.iter().sum();
        down && cost > Calm::SOME && if cost > Calm::MUCH { t - self.since < Calm::REST } else { t - self.at < cost }
    }
}

/// Schlüssel der gemerkten Kisten-Vorschau (VIEW_KEY in src-ui/gglue.rs): "2d" oder "3d"
pub const VIEW_KEY: &str = "cnc_craft_box_view";
/// gemerktes Material der 3D-Vorschau (Kennung aus der Materialliste oder "off")
pub const MAT_KEYS: [&str; 2] = ["cnc_craft_gen_mat", "cnc_craft_gen_mat_plasma"];

/// Farbe aus der Materialliste (0 … 255)
fn rgb(c: [f64; 3]) -> Color32 {
    Color32::from_rgb(c[0].round() as u8, c[1].round() as u8, c[2].round() as u8)
}

/// Titel, Ränder und Fußleiste eines Fensters
const AROUND: f32 = 76.0 + crate::pagelook::FOOT_H;

/// Fenster fast so groß wie das Programm; `body` bekommt die Höhe zwischen Titel und Knopf-Reihe
pub fn big_window(ctx: &egui::Context, title: String, id: &str, open: &mut bool, body: impl FnOnce(&mut egui::Ui, f32)) {
    let screen = crate::theme::room(ctx);
    let (w, h) = ((screen.width() - 72.0).clamp(form::SIDE + 280.0, 1680.0), (screen.height() - 16.0).clamp(300.0, 1040.0));
    crate::theme::window(title).id(egui::Id::unique(("gen", id))).open(open).resizable(false).collapsible(false).show(ctx, |ui| {
        ui.set_width(w);
        body(ui, (h - AROUND).max(200.0));
    });
}
/// Nur für Bilder (Szene `scroll`): so weit sind die Felder links nach unten gerollt
static LOOK_SCROLL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Karten mit den Feldern links (rollen für sich), große Fläche rechts
pub fn two_sides<T>(ui: &mut egui::Ui, id: &str, body_h: f32, desc: Option<String>, t: &mut T, fields: impl FnOnce(&mut T, &mut egui::Ui), side: impl FnOnce(&mut T, &mut egui::Ui)) {
    ui.horizontal_top(|ui| {
        let left = form::SIDE + 14.0;
        ui.allocate_ui_with_layout(Vec2::new(left, body_h), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_min_size(Vec2::new(left, body_h));
            let mut area = egui::ScrollArea::vertical().id_salt(("gen-scroll", id)).max_height(body_h).auto_shrink(false);
            let down = LOOK_SCROLL.load(std::sync::atomic::Ordering::Relaxed);
            if down > 0 {
                area = area.vertical_scroll_offset(down as f32);
            }
            area.show(ui, |ui| {
                if let Some(d) = desc {
                    ui.set_max_width(form::SIDE);
                    ui.add(egui::Label::new(egui::RichText::new(d).color(theme::MUTED).size(12.0)).wrap());
                    ui.add_space(4.0);
                }
                form::grid(ui, ("gen-fields", id), |ui| fields(t, ui));
            });
        });
        ui.add_space(6.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), body_h), egui::Sense::hover());
        let mut right = ui.new_child(egui::UiBuilder::new().id_salt(("gen-side", id)).max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
        side(t, &mut right);
    });
}

impl GenWin {
    /// `saved`: gespeicherter Text zu einem Schlüssel
    pub fn new(saved: impl Fn(&str) -> Option<String>) -> Self {
        let mut gens = all();
        let mut stamps: Vec<stamp::Stamps> = gens.iter().map(|_| Default::default()).collect();
        for (g, st) in gens.iter_mut().zip(&mut stamps) {
            if let Some(s) = saved(g.store_key()) {
                g.load(&s);
                st.load(g.key(), &s);
            }
        }
        let presets = presets::Presets::load(saved(presets::STORE_KEY));
        let view3d = saved(VIEW_KEY).as_deref() == Some("3d");
        // gemerkte Wahl, sonst das Material der Simulation, sonst Birke
        let known = |id: &String| id == "off" || crate::matview::by_id(id).is_some();
        let mat = saved(MAT_KEYS[0]).filter(known).or_else(|| saved(crate::matview::KEY).filter(|v| v != "off").filter(known)).unwrap_or_else(|| "birch".into());
        let mats = [mat, saved(MAT_KEYS[1]).filter(known).unwrap_or_else(|| "steel".into())];
        let last_box = saved("cnc_craft_box").and_then(|s| serde_json::from_str(&s).ok());
        GenWin {
            gens,
            open: None,
            cache: None,
            done: None,
            stamps,
            scene: None,
            stored: Vec::new(),
            no_z: false,
            bit: None,
            fill: None,
            layers: Layers::default(),
            pic_tex: Vec::new(),
            presets,
            editing: None,
            view3d,
            view: Default::default(),
            flat3: false,
            explode: 0.0,
            cam: box3d::Cam::default(),
            cam0: box3d::Cam::default(),
            sel3: None,
            gid: crate::mesh3d::new_id(),
            gpu: None,
            open3: Vec::new(),
            look_open: false,
            open_k: Vec::new(),
            mats,
            plasma: false,
            tiles: Default::default(),
            s3: None,
            around: around::Around::default(),
            last_box,
            calm: Calm::default(),
        }
    }

    /// Werte samt Symbolen
    fn save_of(&self, i: usize) -> String {
        self.stamps[i].saved(self.gens[i].save())
    }
    fn load_into(&mut self, i: usize, s: &str) {
        self.gens[i].load(s);
        self.stamps[i].load(self.gens[i].key(), s);
    }
    fn key_of(&self, i: usize) -> String {
        self.base_key(i) + &self.stamps[i].cache_key()
    }

    /// Auswahl und Laser-Ebenen fürs nächste Öffnen (genpost.rs `gens_around`)
    pub fn set_around(&mut self, a: around::Around) {
        self.around = a;
    }
    fn tell_around(&mut self, i: usize) {
        self.around.last_box = self.last_box.clone();
        self.gens[i].opened(&self.around);
    }

    /// Maschine ohne Z-Strecke? (main.rs vor jedem Bild, aus `$132` der Verbindung)
    pub fn set_no_z(&mut self, no_z: bool) {
        self.no_z = no_z;
    }
    /// eingestellter Fräser (main.rs vor jedem Bild); andere Maschinen: `None`
    pub fn set_bit(&mut self, d: Option<f64>) {
        self.bit = d.filter(|d| d.is_finite() && *d > 0.0);
    }
    fn bit_of(&self, i: usize) -> Option<f64> {
        self.bit.filter(|_| self.gens[i].tool_hints())
    }
    /// Kennung einer Rechnung ohne Symbole
    fn base_key(&self, i: usize) -> String {
        match &self.calm.hold {
            Some(k) => k.clone(),
            None => self.fresh_key(i),
        }
    }
    /// vor dem Zeichnen und nach den Feldern: gilt beim Ziehen eines Reglers noch das letzte Ergebnis?
    fn keep_calm(&mut self, ctx: &egui::Context, i: usize) {
        let (t, down) = ctx.input(|i| (i.time, i.pointer.any_down()));
        let now = self.fresh_key(i);
        let held = self.cache.as_ref().filter(|c| c.0 == i && c.1 != now).map(|c| c.1.clone());
        let waits = self.calm.waits(&now, t, down);
        self.calm.hold = held.filter(|_| waits);
        if self.calm.hold.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
    }
    fn fresh_key(&self, i: usize) -> String {
        self.gens[i].cache_key() + &self.bit_of(i).map(|d| format!("|{d}")).unwrap_or_default()
    }

    /// gemessene Schnittbreite in Box, Trennwände und Vogelhaus (kerf_into_generators in src-ui/tcreadh.rs)
    pub fn set_kerf(&mut self, k: f64) {
        for (key, nested) in [("cnc_craft_box", &[][..]), ("cnc_craft_divider", &[]), ("cnc_craft_birdhouse", &["nest", "ornament"])] {
            let Some(i) = self.gens.iter().position(|g| g.store_key() == key) else { continue };
            let g = &mut self.gens[i];
            g.load(&crate::tcardread::with_kerf(&g.save(), k, nested));
            self.stored.retain(|(x, _)| *x != key);
            self.stored.push((key, self.stamps[i].saved(g.save())));
        }
        self.cache = None;
    }

    /// erste Füll-Ebene des Projekts (main.rs vor jedem Bild)
    /// Ebenen für Symbole, die ein anderes Fenster aufs Bett legt (Zahnrad)
    pub fn stamp_layers(&self, shapes: &mut [Value]) {
        stamp::layers(shapes, &self.layers);
    }

    pub fn set_layers(&mut self, project: &crate::project::Project) {
        let list = project.data.get("laserLayers").and_then(Value::as_array).cloned().unwrap_or_default();
        self.layers = Layers::of(&list);
        self.fill = self.layers.fill.clone();
    }

    /// Texturen der Bilder in der Vorschau (einmal je Bild; nicht mehr gezeigte werden frei)
    fn pic_textures(&mut self, ctx: &egui::Context, imgs: &[ImgPlace]) -> Vec<egui::TextureId> {
        let keys: Vec<usize> = imgs.iter().map(|im| std::sync::Arc::as_ptr(&im.pic) as usize).collect();
        self.pic_tex.retain(|(k, _)| keys.contains(k));
        imgs.iter()
            .zip(&keys)
            .map(|(im, k)| match self.pic_tex.iter().find(|(x, _)| x == k) {
                Some((_, t)) => t.id(),
                None => {
                    let (w, h) = (im.pic.img.w as usize, im.pic.img.h as usize);
                    let t = ctx.load_texture(format!("gen-pic-{k}"), egui::ColorImage::from_rgba_unmultiplied([w, h], &im.pic.img.px), egui::TextureOptions::LINEAR);
                    let id = t.id();
                    self.pic_tex.push((*k, t));
                    id
                }
            })
            .collect()
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
    pub fn has(&self, key: &str) -> bool {
        self.gens.iter().any(|g| g.key() == alias(key).0)
    }

    pub fn open(&mut self, key: &str) -> bool {
        self.close_edit();
        let (key, what) = alias(key);
        self.open = self.gens.iter().position(|g| g.key() == key);
        if let (Some(i), false) = (self.open, what.is_empty()) {
            self.gens[i].preset(what);
        }
        self.fresh_view();
        if let Some(i) = self.open {
            self.gens[i].edit_images(&[]);
            self.tell_around(i);
        }
        self.open.is_some()
    }

    /// Szene für ein Bild (lookscene.rs): das offene Fenster mit Werten, in 3D, offen, auseinander, Material
    pub fn look(&mut self, s: &Value) {
        let Some(i) = self.open else { return };
        if let Some(set) = s["set"].as_object() {
            take_kind(self.gens[i].as_mut(), set);
            let mut v: Value = serde_json::from_str(&self.save_of(i)).unwrap_or_default();
            for (k, x) in set {
                v[k] = x.clone();
            }
            self.load_into(i, &v.to_string());
        }
        self.view3d = s["view3d"].as_bool().unwrap_or(self.view3d);
        self.flat3 = s["view3d"].as_bool().unwrap_or(self.flat3);
        self.explode = s["explode"].as_f64().unwrap_or(0.0);
        self.look_open = s["opened"].as_bool().unwrap_or(false);
        LOOK_SCROLL.store(s["scroll"].as_u64().unwrap_or(0) as u32, std::sync::atomic::Ordering::Relaxed);
        if let Some(m) = s["mat"].as_str() {
            self.mats = [m.into(), m.into()];
        }
        if let Some(t) = s["turn"].as_array() {
            (self.cam.yaw, self.cam.elev) = (t[0].as_f64().unwrap_or(-0.6), t[1].as_f64().unwrap_or(0.55));
        }
    }

    /// Fenster mit den Werten eines Laufs öffnen (Bearbeiten, genedit.rs); false = kein solcher Generator
    pub fn open_edit(&mut self, key: &str, settings: &str, pics: &[(String, Vec<u8>)]) -> bool {
        self.close_edit();
        let Some(i) = self.gens.iter().position(|g| g.key() == key) else { return false };
        let prev = self.save_of(i);
        self.load_into(i, settings);
        self.gens[i].edit_images(pics);
        self.tell_around(i);
        self.editing = Some(prev);
        self.open = Some(i);
        self.fresh_view();
        true
    }
    /// neues Fenster: 3D-Ansicht wieder von vorne (Blick und „Auseinander“ wie beim Öffnen in der App)
    fn fresh_view(&mut self) {
        self.explode = 0.0;
        self.cam = self.open.map_or_else(box3d::Cam::default, |i| self.gens[i].cam3d());
        self.cam0 = self.cam;
        self.sel3 = None;
        self.open3.clear();
        self.open_k.clear();
        self.view = Default::default();
        self.s3 = None;
        self.calm = Calm::default();
    }
    /// 3D-Flächen zu den aktuellen Werten (nur neu, wenn sich Werte oder „Auseinander“ geändert haben)
    fn scene3(&mut self, i: usize, c: &Ctx) -> Option<&box3d::Scene3> {
        let (now, ex) = (format!("{}|{:?}", self.key_of(i), self.open_k), self.explode.to_bits());
        let held = self.calm.hold.is_some();
        let fits = matches!(&self.s3, Some((k, s, e, _)) if *k == i && (held || *s == now && *e == ex));
        if !fits {
            let t0 = std::time::Instant::now();
            let (mut ps, t) = self.gens[i].panels3d(c)?;
            let d = self.result(i, c);
            stamp::on_panels(&mut ps, &d);
            // gehalten: die Platten gehören schon zu neueren Werten
            let now = if held { now + "|held" } else { now };
            self.s3 = Some((i, now, ex, box3d::Scene3::new_open(&ps, t, self.explode, &self.open_k)));
            self.calm.cost[1] = t0.elapsed().as_secs_f64();
        }
        self.s3.as_ref().map(|x| &x.3)
    }
    /// Bearbeiten ohne OK zu Ende: die zuletzt benutzten Werte wieder herstellen (wie loadSettings der App)
    fn close_edit(&mut self) {
        if let (Some(prev), Some(i)) = (self.editing.take(), self.open) {
            self.load_into(i, &prev);
        }
    }

    /// Ergebnis mit den Symbolen; beim Ziehen eines Symbols rechnet der Generator nicht neu
    fn result(&mut self, i: usize, c: &Ctx) -> std::rc::Rc<stamp::Done> {
        let now = self.key_of(i);
        if let Some((k, s, d)) = &self.done {
            if *k == i && *s == now {
                return d.clone();
            }
        }
        let base = self.base(i, c);
        let mut d = self.stamps[i].finish(&base, c.tx, c.mode, c.bed, self.only_one(i));
        if self.stamps[i].burns() && c.mode == "laser" && self.layers.fill.is_none() && self.layers.last == self.layers.cut {
            d.out.warn.push(c.tx.t("st.warnLayer"));
        }
        let d = std::rc::Rc::new(d);
        self.done = Some((i, now, d.clone()));
        d
    }
    /// kann dieser Generator nur ein Stück? Das Puzzle über einem Bild und das Rohr (seine Enden trennt die Maschine zuletzt ab)
    fn only_one(&self, i: usize) -> bool {
        self.gens[i].key() == "tubeCut" || self.gens[i].over_image().is_some() || !stamp::allowed_more(self.gens[i].key())
    }
    fn base(&mut self, i: usize, c: &Ctx) -> Out {
        let now = self.base_key(i);
        if let Some((k, s, o)) = &self.cache {
            if *k == i && *s == now {
                return o.clone();
            }
        }
        let t0 = std::time::Instant::now();
        let o = self.gens[i].build(&Ctx { tool_d: c.tool_d.or(self.bit_of(i)), ..*c });
        self.calm.cost = [t0.elapsed().as_secs_f64(), 0.0, 0.0];
        self.calm.at = self.calm.since + self.calm.cost[0];
        self.cache = Some((i, now, o.clone()));
        o
    }

    /// Vorschau zur Rechnung (nur neu, wenn sich die Rechnung geändert hat)
    fn scene(&mut self, i: usize, c: &Ctx, out: &Out, solid: bool) -> look::Scene {
        // `solid`: für die 3D-Platte zählen die echten Teile, nicht das Schema-Bild
        let now = format!("{}{}", self.key_of(i), if solid { format!("|3d{}", self.mat()) } else { String::new() });
        if let Some((k, s, sc)) = &self.scene {
            if *k == i && *s == now {
                return sc.clone();
            }
        }
        let t0 = std::time::Instant::now();
        let sc = self.gens[i].sketch(c).filter(|_| !solid && self.stamps[i].is_empty()).unwrap_or_else(|| {
            let mut parts = out.parts.clone();
            // der Name des Teils stünde mitten im Symbol oder Muster
            if let Some((_, _, d)) = self.done.as_ref().filter(|d| d.0 == i) {
                let per = d.per().max(1);
                for (k, _) in &d.added {
                    parts.iter_mut().skip(*k).step_by(per).for_each(|p| p.label.clear());
                }
            }
            let lk = self.gens[i].look(c, out);
            // in 3D der gewählte Werkstoff (0 = Farben des Generators)
            let lk = match (solid, crate::matview::by_id(self.mat())) {
                (true, Some(m)) => lk.in_mat(rgb(m.base), rgb(m.burn), rgb(m.burn)),
                _ => lk,
            };
            look::Scene::of(&parts, &lk)
        });
        self.calm.cost[2] = t0.elapsed().as_secs_f64();
        self.scene = Some((i, now, sc.clone()));
        sc
    }

    /// Karten des Generators, dahinter die Karte „Symbole“
    fn fields(&mut self, ui: &mut egui::Ui, i: usize, c: &Ctx) {
        let tool_d = c.tool_d.or(self.bit_of(i));
        self.gens[i].fields(ui, &Ctx { tool_d, ..*c });
        self.keep_calm(ui.ctx(), i);
        if stamp::allowed(self.gens[i].key()) {
            let now = self.result(i, c);
            self.stamps[i].fields(ui, c.tx, &now.out, c.mode);
        }
        if stamp::allowed_more(self.gens[i].key()) {
            let (now, one) = (self.result(i, c), self.only_one(i));
            self.stamps[i].more.fields(ui, c.tx, &now, c.mode, one);
        }
    }

    /// rechte Seite: große Zeichenfläche (flach oder 3D), darunter Angaben und Hinweise
    fn side(&mut self, ui: &mut egui::Ui, i: usize, c: &Ctx) {
        let tx = c.tx;
        let done = self.result(i, c);
        let out = &done.out;
        let has3d = self.gens[i].has3d();
        let three = if has3d { self.view3d } else { self.flat3 };
        let hint = tx.t(if !three { "gen.view.hint" } else if has3d { self.gens[i].hint3d() } else { "gen.view.hint3d" });
        let notes = stage::Notes::new(ui, &out.info, &out.warn, hint);
        let (rect, resp) = notes.stage(ui);
        stage::field(ui.painter(), rect);
        let p = ui.painter_at(rect.shrink(2.0));
        if three && has3d {
            // fertige Kiste: ziehen = drehen, Rad = zoomen, Doppelklick = zurück
            // Klick (ohne Ziehen) = Platte auswählen, Klick daneben = Auswahl weg
            let mut cam = box3d::follow(self.cam, &mut self.cam0, self.gens[i].cam3d());
            cam.input(&resp, ui);
            if resp.double_clicked() {
                cam = self.gens[i].cam3d();
            }
            self.cam = cam;
            let area = Rect::from_min_max(rect.min + Vec2::new(10.0, 46.0), rect.max - Vec2::new(10.0, 46.0));
            let mut sel = self.sel3;
            let mat = self.surf(ui.ctx());
            // Öffnen/Schließen weich (gleich schnell hin und zurück, sanft anfahren und bremsen)
            // je Deckel/Schublade eine eigene Bewegung; Anzahl aus dem zuletzt gebauten Bild
            let n = self.s3.as_ref().map_or(0, |s| s.3.groups());
            self.open3.resize(n, self.look_open);
            self.open_k = (0..n)
                .map(|g| {
                    let lin = ui.ctx().animate_bool_with_time(egui::Id::unique(("gen-open3", g)), self.open3[g], 0.7) as f64;
                    lin * lin * (3.0 - 2.0 * lin)
                })
                .collect();
            let (mut movable, mut apart) = (false, false);
            let mut toggle: Option<usize> = None;
            // Netz für die Grafikkarte nur neu, wenn sich Kiste, Auswahl oder Material ändern
            let shown = self.scene3(i, c).is_some().then_some(self.s3.as_ref()).flatten().map(|s| (&s.1, s.2));
            let gkey = format!("{i}|{shown:?}|{sel:?}|{}", self.mat());
            let mut gpu = self.gpu.take();
            let gid = self.gid;
            if let Some(sc) = self.scene3(i, c) {
                let (w, h) = (area.width().max(10.0) as f64, area.height().max(10.0) as f64);
                let at = |q: egui::Pos2| [(q.x - area.min.x) as f64, (q.y - area.min.y) as f64];
                let hover = resp.hover_pos().filter(|_| !resp.dragged()).and_then(|q| sc.pick(cam, w, h, at(q)));
                if resp.clicked() {
                    sel = resp.interact_pointer_pos().and_then(|q| sc.pick(cam, w, h, at(q)));
                    // Klick auf einen Deckel oder eine Schublade: nur diese auf- bzw. zumachen
                    toggle = sel.and_then(|k| sc.group_of(k));
                }
                sel = sel.filter(|k| sc.panel_info(*k).is_some());
                if hover.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                (movable, apart) = (sc.movable(), sc.apart);
                if crate::mesh3d::ready() {
                    // mit Tiefenpuffer: jede Wand verdeckt sauber, was hinter ihr liegt
                    box3d::paint_floor(&p, area, sc, cam);
                    if gpu.as_ref().is_none_or(|g| g.0 != gkey) {
                        let face = mat.as_ref().map_or(box3d::fill_of(false, 1.0), |m| m.face);
                        // mit Material: Schnittkante = Maserung × (Brandfarbe / Grundfarbe), also dunkel wie beim Laser
                        let ratio = |c: Color32, b: Color32| {
                            let k = |x: u8, y: u8| ((x as f32 / (y as f32).max(1.0)).min(1.0) * 255.0) as u8;
                            Color32::from_rgb(k(c.r(), b.r()), k(c.g(), b.g()), k(c.b(), b.b()))
                        };
                        let cut = mat.as_ref().map_or(box3d::fill_of(true, 0.3), |m| ratio(m.cut, m.face));
                        let area_c = mat.as_ref().map_or(look::BURN, |m| m.area);
                        let selc = box3d::mix(face, theme::ACCENT, 0.5);
                        gpu = Some((gkey.clone(), std::sync::Arc::new(sc.gpu_mesh(crate::mesh3d::new_id(), sel, face, cut, area_c, selc))));
                    }
                    if let Some((_, mesh)) = &gpu {
                        let gcam = sc.gpu_cam(cam, w, h);
                        let f = crate::mesh3d::Frame { cam: &gcam, bounds: sc.bounds6(), model: crate::matlook::IDENTITY, eye: box3d::gpu_eye(cam) };
                        crate::mesh3d::paint(&p, area, gid, mesh, &box3d::gpu_styles(mat.as_ref()), &f);
                    }
                } else {
                    box3d::paint_ex(&p, area, sc, cam, sel, hover, mat.as_ref());
                }
                // Maß mit höchstens einer Nachkommastelle
                let mm1 = |v: f64| format!("{:.1}", v).trim_end_matches(".0").to_string();
                if let Some((name, w, h)) = sel.and_then(|k| sc.panel_info(k)) {
                    let shown = boxkit::panel_name(tx, name).unwrap_or_else(|| tx.tv("gen.3d.part", &[("n", (sel.unwrap_or(0) + 1).to_string())]));
                    let text = format!("{shown} · {} × {} mm", mm1(*w), mm1(*h));
                    let g = p.layout_no_wrap(text, crate::theme::font(11.5, crate::theme::W::Semi), crate::theme::TEXT);
                    let r = Rect::from_min_size(area.min + Vec2::new(4.0, 0.0), g.size() + Vec2::new(16.0, 8.0));
                    p.rect_filled(r, 6, crate::theme::BG_PANEL);
                    p.rect_stroke(r, 6, egui::Stroke::new(1.0, crate::theme::ACCENT), egui::StrokeKind::Inside);
                    p.galley(r.min + Vec2::new(8.0, 4.0), g, crate::theme::TEXT);
                }
            }
            self.sel3 = sel;
            self.gpu = gpu;
            if let Some(b) = toggle.and_then(|g| self.open3.get_mut(g)) {
                *b = !*b;
            }
            if apart {
                self.explode_bar(ui, rect, tx, movable);
            }
        } else {
            let surf = if three { self.surf(ui.ctx()) } else { None };
            let scene = self.scene(i, c, out, three);
            let imgs = done.images(self.gens[i].preview_images());
            let tex = self.pic_textures(ui.ctx(), &imgs);
            if three {
                let mut view = self.view;
                stage::flat3d(ui, &p, rect, &resp, &scene, &mut view, surf.as_ref(), |to| paint_pics(&p, &imgs, &tex, to));
                self.view = view;
            } else {
                let over = self.gens[i].has_overlay();
                let stamped = !self.stamps[i].list.is_empty();
                let m = self.view.map(&scene, rect).filter(|_| over || stamped);
                let busy = m.is_some_and(|m| if over { self.gens[i].overlay_takes(&resp, &m) } else { self.stamps[i].takes(&done, &resp, &m) });
                self.view.input(ui, &resp, rect, busy);
                if let Some(m) = stage::flat(&p, rect, &scene, &self.view, |to| paint_pics(&p, &imgs, &tex, to)) {
                    if over {
                        self.gens[i].overlay(&p, &resp, &m);
                    } else if stamped {
                        self.stamps[i].overlay(&done, &p, &resp, &m);
                    }
                }
            }
            stage::legend(&p, rect, &scene, tx);
        }
        if three && resp.hovered() {
            ui.ctx().set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }
        let names = if has3d { [tx.t("box.view.flat"), tx.t("box.view.3d")] } else { [tx.t("gen.view.2d"), tx.t("gen.view.3d")] };
        let mut on = three;
        let (flip, end) = stage::switch_at(ui, rect, names, &mut on);
        if flip {
            if has3d {
                self.view3d = on;
                self.stored.retain(|(k, _)| *k != VIEW_KEY);
                self.stored.push((VIEW_KEY, if on { "3d" } else { "2d" }.to_string()));
            } else {
                self.flat3 = on;
            }
        }
        if stamp::allowed(self.gens[i].key()) {
            self.stamps[i].button(ui, rect, tx);
        }
        if three {
            self.mat_pick(ui, stage::beside(rect, end, 190.0), tx);
        }
        notes.show(ui);
    }
    /// Material der Vorschau mit Oberfläche (None = Farben des Generators)
    fn surf(&mut self, ctx: &egui::Context) -> Option<box3d::Surf> {
        let m = crate::matview::by_id(self.mat())?;
        let tex = self.tiles.levels(ctx, &m);
        Some(box3d::Surf { id: m.id.clone(), face: rgb(m.base), cut: rgb(m.burn), area: rgb(m.burn), tex })
    }

    /// Material-Wahl rechts oben in der 3D-Ansicht: dieselbe Liste wie in der Simulation, nach Gruppen
    fn mat_pick(&mut self, ui: &mut egui::Ui, r: Rect, tx: &Texts) {
        let mut bar = ui.new_child(egui::UiBuilder::new().id_salt("gen-mat").max_rect(r).layout(egui::Layout::right_to_left(egui::Align::Center)));
        let item = |id: &str, dot: Color32| {
            let mut job = egui::text::LayoutJob::default();
            job.append("● ", 0.0, egui::TextFormat { font_id: theme::font(13.0, theme::W::Regular), color: dot, ..Default::default() });
            job.append(&tx.t(&format!("mat3d.{id}")), 0.0, egui::TextFormat { font_id: theme::font(12.0, theme::W::Regular), color: theme::TEXT, ..Default::default() });
            job
        };
        let all = crate::matview::all();
        let dot_of = |id: &str| all.iter().find(|m| m.id == id).map_or(look::WOOD, |m| rgb(m.base));
        let mut now = self.mat().to_string();
        crate::controls::combo("gen-mat-box")
            .selected_text(item(&now, dot_of(&now)))
            .width(r.width())
            .truncate()
            .height(520.0)
            .show_ui(&mut bar, |ui| {
                ui.selectable_value(&mut now, "off".to_string(), item("off", look::WOOD));
                for g in crate::matview::GROUPS {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(tx.t(&format!("mat3d.g.{g}"))).color(theme::MUTED).small());
                    for m in all.iter().filter(|m| m.group == g) {
                        ui.selectable_value(&mut now, m.id.clone(), item(&m.id, rgb(m.base)));
                    }
                }
            })
            .response
            .on_hover_text(tx.t("gen.mat.tip"));
        if now != self.mat() {
            let k = self.plasma as usize;
            self.stored.retain(|(key, _)| *key != MAT_KEYS[k]);
            self.stored.push((MAT_KEYS[k], now.clone()));
            self.mats[k] = now;
        }
    }
    /// Material, das im Modus des Fensters gerade gilt
    fn mat(&self) -> &str {
        &self.mats[self.plasma as usize]
    }
    /// „Auseinander“ unten in der Zeichenfläche
    /// `movable`: Kiste mit Deckel oder Schubladen – dann vorne der Knopf „Öffnen“ / „Schließen“
    fn explode_bar(&mut self, ui: &mut egui::Ui, rect: Rect, tx: &Texts, movable: bool) {
        let r = Rect::from_center_size(rect.center_bottom() - Vec2::new(0.0, 26.0), Vec2::new(if movable { 420.0 } else { 300.0 }, 30.0));
        ui.painter().rect(r, 9, theme::BG_PANEL, egui::Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
        let mut bar = ui.new_child(egui::UiBuilder::new().id_salt("gen-explode").max_rect(r.shrink2(Vec2::new(12.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        if movable {
            // „Öffnen“ macht alles auf, sobald eins zu ist; sonst „Schließen“ macht alles zu
            let all = !self.open3.is_empty() && self.open3.iter().all(|b| *b);
            let text = tx.t(if all { "gen.3d.close" } else { "gen.3d.open" });
            if bar.add(egui::Button::new(text).min_size(Vec2::new(96.0, 22.0))).on_hover_text(tx.t("gen.3d.openTip")).clicked() {
                self.open3.iter_mut().for_each(|b| *b = !all);
            }
            bar.add_space(8.0);
        }
        bar.label(tx.t("box.view.explode"));
        let (id, w) = (bar.scope_id().with("explode"), bar.available_width() - 6.0);
        form::slider(&mut bar, id, &mut self.explode, 0.0, 1.0, 0.05, w);
    }

    /// „Aufs Bett“: die fertigen Formen des Generators `i` (Fenster und MCP, mcptools.rs)
    fn placed_of(&self, i: usize, c: &Ctx, layer: Option<&str>, done: &stamp::Done, edit: bool, seed: &mut u64) -> Placed {
        let (out, per) = (&done.out, done.per().max(1));
        let (kind, mut settings) = (self.gens[i].key(), self.save_of(i));
        let over = self.gens[i].over_image();
        if over.is_some() {
            settings = "null".into(); // forgetSettings: nicht als Lauf kennzeichnen
        }
        match self.gens[i].own_place(c) {
            Some(op) => Placed { shapes: Vec::new(), sources: Vec::new(), done: op.done.clone(), own: Some(op), kind, settings, over, edit },
            None => {
                let (mut shapes, sources) = {
                    let rule = self.gens[i].mark_rule();
                    let lay = if rule == MarkRule::Cut { Lay { cut: layer, mark: layer, eng: layer } } else { Lay { cut: layer, ..self.layers.pick(rule) } };
                    place_all_by(out, &done.images(self.gens[i].images()), c.bed, lay, self.fill.as_deref(), &|k| self.gens[i].group_prefix(k % per), seed)
                };
                stamp::layers(&mut shapes, &self.layers);
                Placed { shapes, sources, done: out.done.clone(), own: None, kind, settings, over, edit }
            }
        }
    }

    /// Generator ohne Fenster rechnen (MCP): Werte `settings` über den Vorgaben. Rechnung, Formen und die Werte, die
    /// wirklich gelten (Falsches fällt wie beim Laden auf die Vorgabe zurück). None = kein solcher Generator
    pub fn run_headless(&mut self, key: &str, settings: &str, c: &Ctx, layer: Option<&str>, seed: &mut u64) -> Option<(Out, Placed, String)> {
        let i = self.gens.iter().position(|g| g.key() == key)?;
        self.gens[i].machine(self.no_z);
        self.gens[i].edit_images(&[]);
        self.tell_around(i);
        self.load_into(i, settings);
        let done = self.result(i, c);
        let p = self.placed_of(i, c, layer, &done, false, seed);
        Some((done.out.clone(), p, self.save_of(i)))
    }

    pub fn ui(&mut self, ctx: &egui::Context, c: &Ctx, layer: Option<&str>, seed: &mut u64) -> Option<Placed> {
        self.plasma = c.mode == "plasma";
        let i = self.open?;
        self.gens[i].machine(self.no_z);
        self.keep_calm(ctx, i);
        let tx = c.tx;
        let mut placed = None;
        let (mut open, mut close) = (true, false);
        let mut title = tx.t(self.gens[i].title_key());
        if self.editing.is_some() {
            title = format!("{title} – {}", tx.t("gen.editing"));
        }
        let ok_key = if self.editing.is_some() { "gen.okEdit" } else { self.gens[i].place_key() };
        let edit = self.editing.is_some();
        // Enter in keinem Feld = der Hauptknopf (in einem Feld übernimmt es erst den Wert)
        let typing = ctx.memory(|m| m.focused().is_some());
        let enter = !typing && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        big_window(ctx, title, self.gens[i].key(), &mut open, |ui, body_h| {
            let desc = self.gens[i].desc_key().map(|d| tx.t(d));
            two_sides(ui, self.gens[i].key(), body_h, desc, self, |me, ui| me.fields(ui, i, c), |me, ui| me.side(ui, i, c));
            let done = self.result(i, c);
            let out = &done.out;
            let mut reset = false;
            // Vorlagen (nicht bei „Teile und eigene Generatoren“: dort sind Vorlagen die eigenen Generatoren)
            let (key, now, mut apply, mut changed) = (self.gens[i].key(), self.save_of(i), None, false);
            let bar = |ui: &mut egui::Ui| {
                if key != "own" {
                    (apply, changed) = self.presets.bar(ui, tx, key, &now);
                }
            };
            let (cancel, ok) = crate::pagelook::footer_full(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t(ok_key)), crate::pagelook::Tone::Primary, out.ok(), bar, |ui| {
                reset = crate::pagelook::button_w(ui, &tx.t("eng.reset"), crate::pagelook::Tone::Plain, true, 100.0).clicked();
            });
            if let Some(v) = apply {
                self.load_into(i, &v);
            }
            if changed {
                self.stored.retain(|(k, _)| *k != presets::STORE_KEY);
                self.stored.push((presets::STORE_KEY, self.presets.to_text()));
            }
            if ok || (enter && out.ok()) {
                placed = Some(self.placed_of(i, c, layer, &done, edit, seed));
                close = true;
            }
            if cancel {
                close = true;
            }
            if reset {
                self.gens[i].reset();
                self.stamps[i].set(Vec::new());
            }
        });
        if placed.is_some() {
            self.editing = None; // OK: die Werte des Laufs bleiben die zuletzt benutzten
            let g = &self.gens[i];
            self.stored.retain(|(k, _)| *k != g.store_key());
            self.stored.push((g.store_key(), self.save_of(i)));
            if g.key() == "boxgen" {
                self.last_box = serde_json::from_str(&g.save()).ok();
            }
        }
        if !open || close || ctx.input(|inp| inp.key_pressed(egui::Key::Escape)) {
            self.close_edit();
            self.open = None;
        }
        placed
    }
}

/// Bilder auf die Teile legen (über den Flächen, unter den Linien); `to` rechnet mm → Bildschirm, auch schräg in 3D
fn paint_pics(p: &egui::Painter, imgs: &[ImgPlace], tex: &[egui::TextureId], to: &dyn Fn(XY) -> egui::Pos2) {
    for (im, t) in imgs.iter().zip(tex) {
        let ih = im.w * im.pic.img.h as f64 / im.pic.img.w.max(1) as f64;
        let (x0, y0, x1, y1) = (im.x, im.y, im.x + im.w, im.y + ih);
        let mut m = egui::Mesh::with_texture(*t);
        for (q, u) in [([x0, y1], [0.0, 0.0]), ([x1, y1], [1.0, 0.0]), ([x1, y0], [1.0, 1.0]), ([x0, y0], [0.0, 1.0])] {
            m.vertices.push(egui::epaint::Vertex { pos: to(q), uv: egui::pos2(u[0], u[1]), color: Color32::from_white_alpha(217) });
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(egui::Shape::mesh(m));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(layout: Layout) -> Out {
        let sq = |x: f64| Line::closed(vec![[x, 0.0], [x + 10.0, 0.0], [x + 10.0, 10.0], [x, 10.0]], "outside");
        Out { parts: vec![Part { lines: vec![sq(0.0)], label: "A".into() }, Part { lines: vec![sq(100.0)], label: "B".into() }], layout, ..Default::default() }
    }

    #[test]
    fn only_sizes_without_a_limit_get_one() {
        let s = json!({ "a": 4e9, "b": 2000.0 });
        let read = |k: &str, max: f64| {
            let mut v = 7.0;
            take_num(&s, k, &mut v, 0.0, max);
            v
        };
        assert_eq!((read("a", f64::MAX), read("b", f64::MAX), read("a", f64::from(u32::MAX)), read("a", 1e6)), (7.0, 2000.0, 4e9, 7.0));
    }

    /// Beim Ziehen eines Reglers: schnelle Generatoren rechnen immer, mittlere höchstens die halbe Zeit, langsame nach einer
    /// kleinen Pause. Losgelassen gilt sofort der neue Wert
    #[test]
    fn a_slow_generator_waits_while_a_slider_is_dragged() {
        let mut c = Calm { cost: [0.01, 0.005, 0.0], ..Default::default() };
        assert!(!c.waits("a", 1.0, true));
        c = Calm { cost: [0.05, 0.01, 0.0], at: 1.0, ..Default::default() };
        assert!(c.waits("b", 1.03, true) && !c.waits("c", 1.07, true) && !c.waits("d", 1.03, false));
        c = Calm { cost: [0.5, 0.0, 0.0], at: 1.0, ..Default::default() };
        assert!(c.waits("a", 5.0, true) && c.waits("b", 5.15, true) && c.waits("b", 5.3, true) && !c.waits("b", 5.36, true));
        assert!(!c.waits("e", 6.0, false));

        // im Fenster: das gehaltene Ergebnis ist das alte, danach das neue
        let mut w = GenWin::new(|_| None);
        assert!(w.open("coasters"));
        let i = w.open.unwrap();
        let tx = Texts::new("en");
        let x = Ctx { tx: &tx, bed: [600.0, 400.0], mode: "laser", tool_d: None };
        let ctx = egui::Context::default();
        let old = w.result(i, &x);
        w.load_into(i, &json!({ "size": 71.0 }).to_string());
        w.calm.cost = [1.0, 0.0, 0.0];
        let press = |down: bool, time: f64| egui::RawInput {
            time: Some(time),
            events: vec![egui::Event::PointerMoved(egui::pos2(5.0, 5.0)), egui::Event::PointerButton { pos: egui::pos2(5.0, 5.0), button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() }],
            ..Default::default()
        };
        let _ = ctx.run_ui(press(true, 1.0), |ui| w.keep_calm(ui.ctx(), i));
        assert!(w.calm.hold.is_some() && std::rc::Rc::ptr_eq(&old, &w.result(i, &x)));
        let _ = ctx.run_ui(press(false, 1.1), |ui| w.keep_calm(ui.ctx(), i));
        let new = w.result(i, &x);
        assert!(w.calm.hold.is_none() && !std::rc::Rc::ptr_eq(&old, &new));
    }

    /// Ebenen wie lay_last / lay_asc in src-ui/gens4.rs: Linien-Ebenen nach Leistung (stabil), erste Füll-Ebene
    #[test]
    fn layers_like_the_text_generators_of_the_app() {
        let l = |id: &str, mode: &str, power: f64| json!({ "id": id, "mode": mode, "power": power });
        let list = vec![l("a", "line", 40.0), l("f1", "fill", 20.0), l("b", "line", 90.0), l("c", "line", 10.0), l("d", "line", 10.0), l("f2", "fill", 5.0), l("e", "line", 90.0)];
        let ly = Layers::of(&list);
        // absteigend b e a c d: Schnitt b, letzte d; aufsteigend c d a b e: erste c
        assert_eq!((ly.cut.as_deref(), ly.last.as_deref(), ly.asc.as_deref(), ly.fill.as_deref()), (Some("b"), Some("d"), Some("c"), Some("f1")));
        assert_eq!(ly.pick(MarkRule::Last), Lay { cut: Some("b"), mark: Some("d"), eng: Some("f1") });
        assert_eq!(ly.pick(MarkRule::Asc), Lay { cut: Some("b"), mark: Some("c"), eng: Some("f1") });
        assert_eq!(ly.pick(MarkRule::Cut), Lay { cut: Some("b"), mark: Some("b"), eng: Some("b") });
        // ohne Füll-Ebene: gravierte Fläche ohne Ebene (layer_of(undefined))
        assert_eq!(Layers::of(&list[..1]).pick(MarkRule::Asc), Lay { cut: Some("a"), mark: Some("a"), eng: None });
        // Formen: Schnitt, Ritzlinie, Hilfslinie, Fläche je auf ihrer Ebene; Gruppe je Teil mit eigenem Anfang
        let sq = |m: &'static str| Line::closed(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], m);
        let o = Out { parts: vec![Part { lines: vec![sq("outside"), sq("engrave"), sq("mark"), sq("engraveArea")], label: "T".into() }, Part { lines: vec![sq("outside")], label: "U".into() }], ..Default::default() };
        let mut seed = 7;
        let (made, _) = place_all_by(&o, &[], [300.0, 200.0], ly.pick(MarkRule::Last), None, &|i| if i == 0 { "wtiles" } else { "wtile" }, &mut seed);
        let f = |i: usize, k: &str| made[i][k].clone();
        assert_eq!((0..5).map(|i| f(i, "laserLayerId")).collect::<Vec<_>>(), vec![json!("b"), json!("d"), json!("d"), json!("f1"), json!("b")]);
        assert_eq!((0..5).map(|i| f(i, "millingDepth")).collect::<Vec<_>>(), vec![json!(-2.0), json!(-0.3), json!(-0.2), json!(-0.5), json!(-2.0)]);
        assert!(f(0, "groupId").as_str().unwrap().starts_with("wtiles-") && f(4, "groupId").as_str().unwrap().starts_with("wtile-"));
        assert_eq!(f(0, "groupId"), f(3, "groupId"));
    }

    #[test]
    fn row_puts_parts_side_by_side_in_the_middle() {
        let mut seed = 7;
        let s = place(&out(Layout::Row), [300.0, 200.0], Some("L1"), "t", &mut seed);
        assert_eq!(s.len(), 2);
        // zusammen 25 mm breit, Mitte 150 → erstes Teil ab 137,5 mm = 275 px
        assert!((s[0]["x"].as_f64().unwrap() - 275.0).abs() < 1e-9);
        assert!((s[1]["x"].as_f64().unwrap() - 305.0).abs() < 1e-9);
        assert!((s[0]["y"].as_f64().unwrap() - 190.0).abs() < 1e-9);
        assert_ne!(s[0]["groupId"], s[1]["groupId"]);
        assert_eq!((s[0]["laserLayerId"].as_str(), s[1]["source"].as_str()), (Some("L1"), Some("B")));
        assert_eq!(s[0]["points"].as_array().map(|a| a.len()), Some(4));
    }

    #[test]
    fn keep_moves_everything_together() {
        let mut seed = 7;
        let s = place(&out(Layout::Keep), [300.0, 200.0], None, "t", &mut seed);
        // 0..110 mm → Mitte 55 auf 150: +95 mm
        assert!((s[0]["x"].as_f64().unwrap() - 190.0).abs() < 1e-9);
        assert!((s[1]["x"].as_f64().unwrap() - 390.0).abs() < 1e-9);
        assert!(s[0].get("laserLayerId").is_none());
    }

    /// Der eingestellte Fräser kommt in den Hinweisen an und ändert keine Form; ein anderer Fräser rechnet neu
    #[test]
    fn the_chosen_bit_reaches_the_warnings() {
        let tx = Texts::new("en");
        let mut win = GenWin::new(|_| None);
        let mill = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "mill", tool_d: None };
        let run = |win: &mut GenWin, key: &str, set: &str| win.run_headless(key, set, &mill, None, &mut 1).unwrap().0;
        for (key, set) in [("vent", r#"{"size":4}"#), ("wordArt", r#"{"gap":2}"#), ("hinge", r#"{"spacing":5}"#)] {
            win.set_bit(None);
            let plain = run(&mut win, key, set);
            win.set_bit(Some(6.35));
            let wide = run(&mut win, key, set);
            assert_eq!(wide.warn.len(), plain.warn.len() + 1, "{key}: {:?}", wide.warn);
            assert!(wide.warn.iter().any(|w| w.contains("6.35") || w.contains("6.3") || w.contains("6.4")), "{key}: {:?}", wide.warn);
            assert!(plain.parts[0].lines.iter().zip(&wide.parts[0].lines).all(|(a, b)| a.pts == b.pts));
            win.set_bit(Some(1.0));
            assert_eq!(run(&mut win, key, set).warn, plain.warn, "{key}");
        }
        // Wer mit dem Fräser rechnet, bleibt bei seinen eigenen Werten
        for key in ["divider", "standee", "slatWall"] {
            win.set_bit(None);
            let plain = run(&mut win, key, "{}");
            win.set_bit(Some(8.0));
            let same = run(&mut win, key, "{}");
            assert!(plain.warn == same.warn && plain.parts.iter().zip(&same.parts).all(|(a, b)| a.lines.len() == b.lines.len() && a.lines.iter().zip(&b.lines).all(|(p, q)| p.pts == q.pts)), "{key}");
        }
    }

    /// Verbindungen: „Fräser-Ø“ beginnt mit dem eingestellten Fräser und folgt ihm; ein eigener Wert bleibt sonst stehen.
    /// Nur so bekommen die Innenecken Platz für den runden Fräser
    #[test]
    fn joints_start_with_the_chosen_bit() {
        let tx = Texts::new("en");
        let mut win = GenWin::new(|_| None);
        let mill = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "mill", tool_d: None };
        let n = |o: &Out| o.parts[0].lines[0].pts.len();
        // ohne Fenster
        win.set_bit(Some(3.0));
        let round = win.run_headless("joint", "{}", &mill, None, &mut 1).unwrap().0;
        win.set_bit(None);
        let plain = win.run_headless("joint", "{}", &mill, None, &mut 1).unwrap().0;
        assert!(n(&round) > n(&plain) + 20, "{} {}", n(&round), n(&plain));
        // im Fenster
        let ctx = egui::Context::default();
        assert!(win.open("joint"));
        let i = win.open.unwrap();
        let tool = |win: &mut GenWin, bit: Option<f64>| {
            win.set_bit(bit);
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1200.0, 900.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| assert!(win.ui(ui.ctx(), &mill, None, &mut 1).is_none()));
            serde_json::from_str::<Value>(&win.gens[i].save()).unwrap()["tool"].as_f64().unwrap()
        };
        assert_eq!([tool(&mut win, Some(3.0)), tool(&mut win, Some(3.0)), tool(&mut win, Some(6.0)), tool(&mut win, None)], [3.0, 3.0, 6.0, 0.0]);
    }

    /// jedes Generator-Fenster ohne Bildschirm zeichnen: keine Panik, Vorschau mit Fläche oder Linie in den Farben der App
    #[test]
    fn every_generator_window_draws_its_preview() {
        let tx = Texts::new("de");
        let ctx = egui::Context::default();
        let mut win = GenWin::new(|_| None);
        let keys: Vec<&'static str> = win.gens.iter().map(|g| g.key()).collect();
        for mode in ["laser", "mill"] {
            let c = Ctx { tx: &tx, bed: [300.0, 300.0], mode, tool_d: Some(3.0) };
            for k in &keys {
                assert!(win.open(k));
                let mut seed = 1;
                for _ in 0..2 {
                    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1200.0, 900.0))), ..Default::default() };
                    let out = ctx.run_ui(input, |ui| assert!(win.ui(ui.ctx(), &c, None, &mut seed).is_none()));
                    assert!(!out.shapes.is_empty(), "{k}");
                }
                let (i, _, sc) = win.scene.as_ref().expect(k);
                assert_eq!(keys[*i], *k);
                assert!(sc.bounds.is_some(), "{k}");
                let fills = sc.items.iter().filter(|it| matches!(it, look::Item::Fill(t, _) if !t.is_empty())).count();
                let strokes = sc.items.iter().filter(|it| matches!(it, look::Item::Stroke { .. })).count();
                assert!(fills + strokes > 0, "{k}");
                // alles, was ein Schnitt-Teil hat, ist gefüllt (außer der Testkarte: dort Holz dahinter)
                let out = win.cache.as_ref().unwrap().2.clone();
                if *k != "testCard" && out.parts.iter().any(|p| p.lines.iter().any(|l| l.closed && l.mode == "outside")) {
                    assert!(fills > 0, "{k}");
                }
                if *k == "boxgen" {
                    assert!(sc.items.iter().any(|it| matches!(it, look::Item::Label { .. })));
                }
            }
        }
    }

    thread_local! {
        /// every choice drawn so far (id, values with their names), written by `choose`
        pub static OFFERED: std::cell::RefCell<Vec<(String, Vec<(String, String)>)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    /// All generators on the same level: opens every template of every generator and looks at the choices it offers. Each value
    /// has a name, shared outlines and motifs are shown as pictures, and whoever offers them offers (nearly) all of them –
    /// so a new outline or motif cannot reach one generator only.
    #[test]
    fn every_generator_offers_the_same_outlines_and_motifs() {
        use crate::{boxpattern, contours};
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut seen = std::collections::BTreeMap::new();
        for (lang, _) in crate::texts::LANGS {
            let tx = Texts::new(lang);
            let c = Ctx { tx: &tx, bed: [1000.0, 1000.0], mode: "laser", tool_d: None };
            for g in all().iter_mut() {
                // alle Vorlagen, in einer Sprache genügt; die übrigen Sprachen nur mit den Vorgaben
                let mut sets = vec![g.save(), json!({ "theme": "all" }).to_string()];
                for (k, v) in limits_of(g.as_mut()).into_iter().filter(|(k, _)| lang == "en" && ["kind", "type", "build"].contains(&k.as_str())) {
                    let list = v["options"].as_array().cloned().unwrap_or_default();
                    sets.extend(list.iter().map(|x| json!({ k.clone(): x }).to_string()));
                }
                for s in sets {
                    g.load(&s);
                    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1200.0, 9000.0))), ..Default::default() };
                    let _ = ctx.run_ui(input, |ui| form::grid(ui, "t", |ui| g.fields(ui, &c)));
                    for (id, opts) in OFFERED.with(|l| std::mem::take(&mut *l.borrow_mut())) {
                        for (v, name) in &opts {
                            assert!(!name.is_empty() && !(name.contains('.') && name.ends_with(v.as_str())), "{lang} {} {id}: {v} has no name ({name})", g.key());
                        }
                        // mit einem Anlass zeigt die Auswahl nur, was dazu passt: die längste Liste zählt
                        let old = seen.entry((g.key(), id)).or_insert_with(Vec::new);
                        if opts.len() > old.len() {
                            *old = opts;
                        }
                    }
                }
            }
        }
        let shown = |id: &str, o: &[(String, String)]| thumbs::has(id) || more::are_motifs(o);
        let mut bad = vec![];
        for ((g, id), opts) in &seen {
            // die Auswahl der Anlässe (Weihnachten, Ostern …) ist keine Motiv-Liste, auch wenn die Kennungen gleich heißen
            if opts.iter().all(|o| crate::themes::THEMES.contains(&o.0.as_str())) {
                continue;
            }
            let count = |l: &[&str]| opts.iter().filter(|o| l.contains(&o.0.as_str())).count();
            let motifs: Vec<&str> = boxpattern::THEMES.iter().map(|t| t.0).filter(|t| !contours::ALL.contains(t)).collect();
            let (shapes, motifs) = (count(&contours::ALL), count(&motifs));
            if shapes > 5 || motifs > 5 {
                assert!(shown(id, opts), "{g} {id}: no pictures");
                println!("{g} {id}: {shapes} outlines, {motifs} motifs, {} in all", opts.len());
            }
            // who offers half of them has to offer more than that: a forgotten list stays at the old number
            // Wort-Plättchen: nur Umrisse, die unten breit genug für die Schriftzeile sind
            if *id != "wt-shape" && ((6..18).contains(&shapes) || (6..38).contains(&motifs)) {
                bad.push(format!("{g} {id}: only {shapes} outlines, {motifs} motifs"));
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
        assert!(seen.len() > 150, "{}", seen.len());
    }

    #[test]
    fn every_generator_has_its_texts_and_builds_with_defaults() {
        let tx = Texts::new("de");
        let c = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "mill", tool_d: Some(3.0) };
        for mut g in all() {
            g.reset();
            for k in [g.title_key(), g.place_key()].into_iter().chain(g.desc_key()) {
                assert!(tx.has(k), "{} fehlt", k);
            }
            let o = g.build(&c);
            assert!(o.ok(), "{} baut mit den Vorgaben nichts", g.key());
            // gespeichert und wieder gelesen = gleich
            let s = g.save();
            g.load(&s);
            assert_eq!(g.save(), s, "{}", g.key());
        }
    }
}
