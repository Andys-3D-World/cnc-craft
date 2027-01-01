//! AUSWAHLFENSTER für die Generatoren und die Extras (linke Leiste, Würfel und Koffer): Suche oben, Gruppen links, Karten
//! mit Bild rechts. Beide Knöpfe öffnen dasselbe Fenster mit ihrer eigenen Liste; die Suche findet auch in der anderen.
//! Das Fenster liegt nur über der Zeichenfläche: Kopfleiste, Befehlsleiste und das rechte Feld mit Stopp bleiben frei.
//!
//! NEUER EINTRAG: hier in GENERATORS oder EXTRAS mit den Maschinen, für die er passt, dazu
//!  - `tip.cmd.<name>` = „kurzer Name: Beschreibung“ und `pick.kw.<name>` = verwandte Wörter für die Suche (7 Sprachen),
//!  - ein Bild: Generator → Zeile in pickpics.rs, Extra → `pickart/<name>.svg`.
//! Was fehlt, sagen die Tests unten.
use crate::cmdsearch::{fold_text, label_of, word_start};
use crate::natstore::Store;
use crate::pickpics::Pics;
use crate::settings::Settings;
use crate::shell::mode_icon;
use crate::theme::{self, ACCENT, ACCENT_GLOW, BG_INPUT, BG_PANEL2, BORDER, BORDER_SUBTLE, DIM, MUTED, TEXT, W, WARNING};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, Vec2};
use serde_json::{json, Value};

/// Eintrag: Befehl und die Maschinen, für die er passt (m Fräse, l Laser, p Plasma, k Plotter, d Drehbank)
pub struct Item(pub &'static str, pub &'static str);
/// Gruppe: Kennung (`fly.grp.<id>`), Farbe, Zeichen, Einträge
pub struct Group(pub &'static str, pub Color32, pub &'static str, pub &'static [Item]);

const ORANGE: Color32 = theme::FLY_ORANGE;
const PINK: Color32 = theme::FLY_PINK;
const TEAL: Color32 = theme::FLY_TEAL;
const GREEN: Color32 = Color32::from_rgb(0x3f, 0xae, 0x5a);
const BLUE: Color32 = Color32::from_rgb(0x3b, 0x8e, 0xe0);
const RED: Color32 = Color32::from_rgb(0xe0, 0x5c, 0x4f);
const GOLD: Color32 = Color32::from_rgb(0xc9, 0x9a, 0x1f);
const ALL: &str = "mlpkd";

pub const GENERATORS: &[Group] = &[
    Group("boxes", ORANGE, "boxgen", &[Item("boxgen", "ml"), Item("shapeBox", "ml"), Item("foldBox", "l"), Item("candyHolder", "ml"), Item("moneyBox", "ml"), Item("divider", "ml")]),
    Group(
        "holders",
        TEAL,
        "shelf",
        &[
            Item("shelf", "ml"), Item("pegWall", "ml"), Item("cleat", "ml"), Item("phoneStand", "ml"), Item("laptopStand", "ml"), Item("easel", "ml"), Item("headphoneStand", "ml"), Item("penHolder", "ml"), Item("bitHolder", "ml"), Item("cableHolder", "ml"), Item("coatRack", "ml"),
            Item("medalHanger", "mlp"), Item("jewelStand", "ml"), Item("rollHolder", "ml"), Item("bookEnds", "ml"), Item("wineRack", "ml"),
        ],
    ),
    Group(
        "home",
        GOLD,
        "lamp",
        &[
            Item("tray", "ml"), Item("cutBoard", "ml"), Item("coasters", "ml"), Item("napkinHolder", "ml"), Item("eggStand", "ml"), Item("tierStand", "ml"), Item("plantStand", "ml"), Item("petBowl", "ml"), Item("stool", "ml"), Item("lamp", "ml"), Item("teaLight", "ml"), Item("wallClock", "ml"),
            Item("perpCal", "ml"), Item("growthChart", "ml"), Item("frame", "ml"), Item("slatWall", "ml"),
        ],
    ),
    Group(
        "names",
        PINK,
        "nameGen",
        &[
            Item("nameGen", "mlpk"), Item("family", "ml"), Item("letterTopper", "ml"), Item("placeCard", "ml"), Item("wordTiles", "ml"), Item("wordArt", "ml"), Item("birth", "ml"), Item("keychain", "ml"), Item("label", "ml"),
            Item("ledSign", "ml"), Item("oneSign", "mlp"), Item("letterStencil", "ml"),
        ],
    ),
    Group(
        "deco",
        RED,
        "ornament",
        &[Item("ornament", "ml"), Item("layerOrnament", "ml"), Item("slotOrnament", "ml"), Item("standee", "ml"), Item("villageHouse", "ml"), Item("candleArch", "ml"), Item("mobile", "ml"), Item("adventCal", "ml"), Item("shadowBox", "ml"), Item("mandala", "ml"), Item("ringArt", "ml"), Item("soundArt", "ml")],
    ),
    Group("play", BLUE, "puzzle", &[Item("gameBoard", "ml"), Item("fourRow", "ml"), Item("animals", "ml"), Item("vehicle", "ml"), Item("brainGame", "ml"), Item("spinTop", "ml"), Item("marbleRun", "ml"), Item("diceTower", "ml"), Item("loom", "ml"), Item("puzzle", "ml")]),
    Group("garden", GREEN, "birdhouse", &[Item("birdhouse", "ml"), Item("gardenHouse", "ml"), Item("gardenStake", "mlp"), Item("trellis", "mlp"), Item("windSpinner", "mlp"), Item("gateFill", "p"), Item("fireBasket", "p")]),
    Group(
        "tech",
        ACCENT,
        "gear",
        &[
            Item("gear", "mlp"), Item("hinge", "l"), Item("joint", "ml"), Item("shopGauge", "ml"), Item("clampKit", "ml"), Item("metalPart", "mp"), Item("tubeCut", "ml"), Item("wingRibs", "ml"), Item("vent", "mlp"), Item("holePatterns", "mlp"), Item("scale", "ml"),
            Item("qrCode", "ml"), Item("own", "mlp"),
        ],
    ),
];
pub const EXTRAS: &[Group] = &[
    Group(
        "design",
        ORANGE,
        "shapeLib",
        &[Item("shapeLib", ALL), Item("fontTest", ALL), Item("photoScan", ALL), Item("traceShape", ALL), Item("pcb", "m"), Item("samplePics", ALL), Item("serial", ALL), Item("dimNames", ALL), Item("nodeGraph", ALL)],
    ),
    Group("plate", TEAL, "nest", &[Item("nest", "mlpk"), Item("panelPlan", "mlpk"), Item("strips", "mlp"), Item("scrapCut", "p"), Item("printCut", "lp")]),
    Group("ornate", ACCENT, "texture", &[Item("texture", "ml"), Item("surfPattern", "m"), Item("ridge", "m"), Item("moulding", "m"), Item("twistRod", "m"), Item("roundBar", "m")]),
    Group("test", PINK, "materialTest", &[Item("materialTest", "l"), Item("testCard", "l"), Item("plasmaTest", "p")]),
    Group("machine", GREEN, "upkeep", &[Item("squareCheck", "mlpk"), Item("partTurn", "mlp"), Item("surface", "m"), Item("spindleWarm", "m"), Item("upkeep", ALL)]),
    Group("view", BLUE, "view3d", &[Item("view3d", ALL), Item("stlExport", ALL)]),
];
const BOARDS: [&[Group]; 2] = [GENERATORS, EXTRAS];
/// Überschrift der beiden Listen (Name vor dem Doppelpunkt), Beispiel im Suchfeld
const TITLES: [&str; 2] = ["fly.generators", "fly.extras"];
const HINTS: [&str; 2] = ["pick.search.gens", "pick.search.tools"];

/// gemerkt: Favoriten, zuletzt benutzt, nur passende Maschine
const KEY: &str = "cnc_craft_picker";
const RECENT_MAX: usize = 12;

/// alle Einträge beider Listen mit Liste, Gruppe
pub fn entries() -> impl Iterator<Item = (usize, &'static Group, &'static Item)> {
    BOARDS.iter().enumerate().flat_map(|(b, l)| l.iter().flat_map(move |g| g.3.iter().map(move |i| (b, g, i))))
}
fn find(name: &str) -> Option<(usize, &'static Group, &'static Item)> {
    entries().find(|e| e.2 .0 == name)
}
/// Buchstabe der Maschinenart
fn letter(mode: &str) -> char {
    match mode {
        "laser" => 'l',
        "plasma" => 'p',
        "plotter" => 'k',
        "lathe" => 'd',
        _ => 'm',
    }
}
const MODES: [(char, &str); 5] = [('l', "laser"), ('m', "mill"), ('p', "plasma"), ('k', "plotter"), ('d', "lathe")];

/// „Name: Beschreibung“ → Name, Beschreibung mit großem Anfang
pub fn name_and_text(tip: &str) -> (String, String) {
    let name = label_of(tip).0;
    let rest = tip.strip_prefix(name.as_str()).unwrap_or("").trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '：' | '–' | '—' | '-'));
    let mut c = rest.chars();
    let text = c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect());
    (name, text)
}

/// Punkte für einen Treffer, 0 = keiner. Jedes Wort muss vorkommen: am besten im Namen, dann in den verwandten Wörtern
/// (`words`), zuletzt in der Beschreibung. Alles schon gefaltet (fold_text)
fn score(name: &str, words: &str, text: &str, query: &str) -> u32 {
    let mut sum = 0;
    for w in query.split_whitespace() {
        let long = w.chars().count() > 2;
        sum += if name.starts_with(w) {
            100
        } else if word_start(name, w) {
            60
        } else if words.starts_with(w) {
            // das erste der verwandten Wörter passt am besten
            45
        } else if word_start(words, w) {
            40
        } else if long && name.contains(w) {
            30
        } else if word_start(text, w) {
            12
        } else if long && words.contains(w) {
            10
        } else if long && text.contains(w) {
            4
        } else {
            return 0;
        };
    }
    sum
}

/// Texte eines Eintrags in der gewählten Sprache
struct Label {
    board: usize,
    group: &'static Group,
    item: &'static Item,
    name: String,
    text: String,
    /// zum Suchen, gefaltet: Name, verwandte Wörter samt Gruppe, Beschreibung
    find: [String; 3],
}
fn labels(tx: &crate::texts::Texts) -> Vec<Label> {
    entries()
        .map(|(board, group, item)| {
            let (name, text) = name_and_text(&tx.t(&format!("tip.cmd.{}", item.0)));
            let words = format!("{} {}", tx.t(&format!("pick.kw.{}", item.0)), tx.t(&format!("fly.grp.{}", group.0)));
            Label { board, group, item, find: [fold_text(&name), fold_text(&words), fold_text(&text)], name, text }
        })
        .collect()
}
/// Treffer (Nummern), die besten zuerst; bei gleichen Punkten bleibt die Reihenfolge der Listen
fn hits(all: &[Label], query: &str) -> Vec<usize> {
    let q = fold_text(query);
    let mut l: Vec<(usize, u32)> = all.iter().enumerate().map(|(i, e)| (i, score(&e.find[0], &e.find[1], &e.find[2], &q))).filter(|x| x.1 > 0).collect();
    l.sort_by_key(|x| std::cmp::Reverse(x.1));
    l.into_iter().map(|x| x.0).collect()
}

/// was links gewählt ist
#[derive(Clone, Copy, PartialEq, Default)]
enum Place {
    #[default]
    All,
    Fav,
    Recent,
    Group(usize),
}

#[derive(Default, PartialEq, Debug)]
struct Prefs {
    fav: Vec<String>,
    recent: Vec<String>,
    only: bool,
}
impl Prefs {
    fn parse(text: Option<&str>) -> Self {
        let v: Value = text.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        // nur Einträge, die es (noch) gibt, und jeden einmal
        let list = |k: &str| {
            let mut out: Vec<String> = Vec::new();
            for n in v[k].as_array().into_iter().flatten().filter_map(Value::as_str) {
                if find(n).is_some() && !out.iter().any(|o| o == n) {
                    out.push(n.to_string());
                }
            }
            out
        };
        let mut recent = list("recent");
        recent.truncate(RECENT_MAX);
        Prefs { fav: list("fav"), recent, only: v["only"] == true }
    }
    fn used(&mut self, name: &str) {
        self.recent.retain(|n| n != name);
        self.recent.insert(0, name.to_string());
        self.recent.truncate(RECENT_MAX);
    }
    fn star(&mut self, name: &str) {
        let n = self.fav.len();
        self.fav.retain(|f| f != name);
        if self.fav.len() == n {
            self.fav.push(name.to_string());
        }
    }
    fn load() -> Self {
        Self::parse(Settings::load().get(KEY).as_deref())
    }
    fn save(&self) {
        let mut st = Store::load();
        st.set(KEY, json!({ "fav": self.fav, "recent": self.recent, "only": self.only }).to_string());
        let _ = st.save();
    }
}

#[derive(Default)]
pub struct Picker {
    /// offene Liste: 0 Generatoren, 1 Extras
    open: Option<usize>,
    query: String,
    place: Place,
    /// gewählte Karte (Pfeiltasten); gilt, sobald gesucht oder eine Pfeiltaste gedrückt wurde
    cur: usize,
    nav: bool,
    focus: bool,
    /// zur gewählten Karte rollen, an den Anfang rollen
    show_cur: bool,
    to_top: bool,
    /// Karten des letzten Bilds, Lage im gerollten Inhalt
    cards: Vec<Rect>,
    prefs: Prefs,
    labels: Vec<Label>,
    lang: String,
    pics: Pics,
    /// Fenster des letzten Bilds
    #[cfg(test)]
    pub rect: Option<Rect>,
    /// sichtbarer Ausschnitt der Karten
    #[cfg(test)]
    seen: Option<egui::Rangef>,
}

impl Picker {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
    pub fn board(&self) -> Option<usize> {
        self.open
    }
    pub fn close(&mut self) {
        self.open = None;
    }
    fn show(&mut self, board: usize) {
        self.open = Some(board);
        self.query.clear();
        self.place = Place::All;
        self.prefs = Prefs::load();
        self.focus = true;
        self.fresh();
    }
    /// andere Auswahl: wieder von vorne
    fn fresh(&mut self) {
        (self.cur, self.nav, self.to_top) = (0, false, true);
    }
    /// Knopf der linken Leiste
    pub fn toggle(&mut self, board: usize) {
        if self.open == Some(board) {
            self.close();
        } else {
            self.show(board);
        }
    }
    /// Befehl wurde benutzt (Karte, Befehlssuche): kommt nach vorne in „Zuletzt benutzt“
    pub fn used(&mut self, name: &str) {
        if find(name).is_some() {
            self.prefs = Prefs::load();
            if self.prefs.recent.first().is_none_or(|n| n != name) {
                self.prefs.used(name);
                self.prefs.save();
            }
        }
    }
    /// für Bilder (lookscene.rs)
    pub fn look(&mut self, v: &Value) {
        self.show((v["picker"] == "tools") as usize);
        self.query = v["query"].as_str().unwrap_or("").to_string();
        let board = BOARDS[self.open.unwrap_or(0)];
        self.place = match v["group"].as_str() {
            Some("fav") => Place::Fav,
            Some("recent") => Place::Recent,
            Some(g) => board.iter().position(|x| x.0 == g).map_or(Place::All, Place::Group),
            None => Place::All,
        };
        if let Some(n) = v["cur"].as_u64() {
            (self.cur, self.nav, self.show_cur) = (n as usize, true, true);
        }
        if v["prefs"].is_object() {
            self.prefs = Prefs::parse(Some(&v["prefs"].to_string()));
        }
    }
}

/// Abschnitt der Karten: Überschrift (leer = keine), Farbe, Nummern der Einträge
struct Section {
    head: String,
    color: Color32,
    icon: &'static str,
    items: Vec<usize>,
}

/// Lage des Fensters in der Zeichenfläche: links oben, höchstens so groß wie sinnvoll, nie über den Rand hinaus
pub fn place(area: Rect) -> Rect {
    let room = area.shrink2(vec2(8.0, 3.0));
    Rect::from_min_size(room.min, room.size().min(vec2(1180.0, 900.0)))
}

const GAP: f32 = 8.0;
const CARD_MIN: f32 = 138.0;
/// Bild auf der Karte
pub const PIC: Vec2 = Vec2::new(124.0, 76.0);
const CARD_H: f32 = 145.0;
/// Spalte links im Bildfeld für die Zeichen der Maschinen
const SIGNS: f32 = 14.0;

/// nächste Karte in Pfeilrichtung: in der Reihe darüber oder darunter die, die am nächsten liegt
fn step(cards: &[Rect], cur: usize, key: Key) -> usize {
    let Some(c) = cards.get(cur) else { return 0 };
    let last = cards.len() - 1;
    let near = |y: f32| cards.iter().enumerate().filter(|(_, r)| r.min.y == y).min_by(|a, b| (a.1.min.x - c.min.x).abs().total_cmp(&(b.1.min.x - c.min.x).abs())).map(|x| x.0);
    match key {
        Key::ArrowLeft => cur.saturating_sub(1),
        Key::ArrowRight => (cur + 1).min(last),
        Key::ArrowUp => cards.iter().map(|r| r.min.y).filter(|y| *y < c.min.y).max_by(f32::total_cmp).and_then(near).unwrap_or(cur),
        _ => cards.iter().map(|r| r.min.y).filter(|y| *y > c.min.y).min_by(f32::total_cmp).and_then(near).unwrap_or(cur),
    }
}

/// Text mit höchstens `rows` Zeilen, was nicht passt, endet mit „…“
fn short(p: &egui::Painter, text: &str, font: egui::FontId, color: Color32, width: f32, rows: usize) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color, width);
    job.wrap.max_rows = rows;
    p.layout_job(job)
}

impl App {
    /// Fenster zeigen; `area` = Zeichenfläche, `buttons` = die beiden Knöpfe der linken Leiste
    pub(crate) fn picker_window(&mut self, ctx: &egui::Context, area: Rect, buttons: [Rect; 2]) {
        let Some(board) = self.pick.open else { return };
        if self.pick.lang != self.tx.lang || self.pick.labels.is_empty() {
            (self.pick.labels, self.pick.lang) = (labels(&self.tx), self.tx.lang.clone());
        }
        let mode = self.project.bed_mode(self.project.active).to_string();
        let (sections, hidden) = self.picker_sections(board, letter(&mode));
        let flat: Vec<usize> = sections.iter().flat_map(|s| s.items.iter().copied()).collect();

        // Tasten zuerst: sonst nimmt sie das Suchfeld
        let marks = self.pick.nav || !self.pick.query.trim().is_empty();
        let (mut close, mut go) = (false, None);
        let mut arrow = None;
        ctx.input_mut(|i| {
            close = i.consume_key(Modifiers::NONE, Key::Escape);
            if i.consume_key(Modifiers::NONE, Key::Enter) && marks {
                go = flat.get(self.pick.cur).copied();
            }
            // links und rechts gehören beim Tippen dem Textfeld
            let side = self.pick.nav || self.pick.query.is_empty();
            for (k, ok) in [(Key::ArrowDown, true), (Key::ArrowUp, true), (Key::ArrowLeft, side), (Key::ArrowRight, side)] {
                if ok && i.consume_key(Modifiers::NONE, k) {
                    arrow = Some(k);
                }
            }
        });
        if let (Some(k), false) = (arrow, flat.is_empty()) {
            // der erste Druck zeigt nur, wo man steht
            if marks {
                self.pick.cur = step(&self.pick.cards, self.pick.cur, k);
            }
            (self.pick.nav, self.pick.show_cur) = (true, true);
        }
        self.pick.cur = self.pick.cur.min(flat.len().saturating_sub(1));

        let rect = place(area);
        let id = if board == 0 { Id::unique("picker-gens") } else { Id::unique("picker-tools") };
        const RIM: f32 = 10.0;
        let shown = egui::Window::new("").id(id).title_bar(false).resizable(false).movable(false).fixed_pos(rect.min).fixed_size(rect.size() - Vec2::splat(2.0 * RIM + 2.0));
        let shown = shown.frame(egui::Frame::window(&ctx.global_style()).inner_margin(RIM)).show(ctx, |ui| {
            let r = ui.allocate_exact_size(rect.size() - Vec2::splat(2.0 * RIM + 2.0), Sense::hover()).0;
            let head = Rect::from_min_size(r.min, vec2(r.width(), 26.0));
            close |= self.picker_head(ui, head, board, &mode);
            let foot = Rect::from_min_max(pos2(r.min.x, r.max.y - 14.0), r.max);
            let body = Rect::from_min_max(pos2(r.min.x, head.max.y + 9.0), pos2(r.max.x, foot.min.y - 6.0));
            // wenig Platz: links nur die Zeichen
            let wide = r.width() >= 640.0;
            let side = Rect::from_min_max(body.min, pos2(body.min.x + if wide { 160.0 } else { 36.0 }, body.max.y));
            self.picker_side(ui, side, board, wide, letter(&mode));
            ui.painter().vline(side.max.x + 6.0, body.y_range(), Stroke::new(1.0, BORDER_SUBTLE));
            let right = Rect::from_min_max(pos2(side.max.x + 13.0, body.min.y), body.max);
            go = self.picker_cards(ui, right, &sections, hidden, &mode, marks).or(go);
            ui.painter().text(foot.right_center(), Align2::RIGHT_CENTER, self.tx.t("pick.keys"), theme::font(9.0, W::Regular), DIM);
        });
        #[cfg(test)]
        {
            self.pick.rect = shown.as_ref().map(|s| s.response.rect);
        }
        // Klick daneben schließt; ein anderes Fenster darüber (Handbuch) zählt nicht, die eigenen Knöpfe schalten selbst um
        if let (Some(at), Some(s)) = (ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten()), &shown) {
            let on = ctx.layer_id_at(at);
            let below = on.is_none_or(|l| l.order == egui::Order::Background);
            close |= below && !s.response.rect.contains(at) && !buttons.iter().any(|b| b.contains(at));
        }
        if let Some(i) = go {
            let name = self.pick.labels[i].item.0;
            self.pick.close();
            self.command(name);
        } else if close {
            self.pick.close();
        }
    }

    /// Abschnitte rechts und wie viele Einträge der Haken „Nur …“ gerade versteckt
    fn picker_sections(&self, board: usize, machine: char) -> (Vec<Section>, usize) {
        let k = &self.pick;
        let all = &k.labels;
        let fits = |i: &usize| !k.prefs.only || all[*i].item.1.contains(machine);
        let mut out: Vec<Section> = Vec::new();
        let named = |names: &[String]| -> Vec<usize> { names.iter().filter_map(|n| all.iter().position(|l| l.board == board && l.item.0 == n)).collect() };
        let title = |key: &str| self.tx.t(key);
        if !k.query.trim().is_empty() {
            let (here, there): (Vec<usize>, Vec<usize>) = hits(all, &k.query).into_iter().partition(|i| all[*i].board == board);
            out.push(Section { head: String::new(), color: ACCENT, icon: "", items: here });
            let other = 1 - board;
            out.push(Section { head: name_and_text(&title(TITLES[other])).0, color: MUTED, icon: ["boxgen", "extras"][other], items: there });
        } else {
            let groups = BOARDS[board];
            let group = |g: usize| Section {
                head: title(&format!("fly.grp.{}", groups[g].0)),
                color: groups[g].1,
                icon: groups[g].2,
                items: all.iter().enumerate().filter(|(_, l)| l.board == board && l.group.0 == groups[g].0).map(|x| x.0).collect(),
            };
            let fav = || Section { head: title("pick.fav"), color: WARNING, icon: "star", items: named(&k.prefs.fav) };
            let recent = || Section { head: title("pick.recent"), color: MUTED, icon: "recent", items: named(&k.prefs.recent) };
            match k.place {
                Place::Fav => out.push(fav()),
                Place::Recent => out.push(recent()),
                Place::Group(g) if g < groups.len() => out.push(group(g)),
                _ => {
                    let mut last = recent();
                    last.items.truncate(5);
                    out.extend([fav(), last]);
                    out.extend((0..groups.len()).map(group));
                }
            }
        }
        // jeder versteckte Eintrag zählt einmal, auch wenn er zugleich Favorit ist
        let mut gone: Vec<usize> = out.iter().flat_map(|s| s.items.iter().copied()).filter(|i| !fits(i)).collect();
        gone.sort_unstable();
        gone.dedup();
        for s in &mut out {
            s.items.retain(fits);
        }
        out.retain(|s| !s.items.is_empty());
        (out, gone.len())
    }

    /// Kopf: Titel, Suchfeld, „Nur Laser“, Schließen; `true` = zu
    fn picker_head(&mut self, ui: &mut egui::Ui, r: Rect, board: usize, mode: &str) -> bool {
        let p = ui.painter().clone();
        let cy = r.center().y;
        // links der Platz für das „?“ (winhelp.rs)
        let title = p.layout_no_wrap(name_and_text(&self.tx.t(TITLES[board])).0, theme::font(14.0, W::Bold), TEXT);
        let x = r.min.x + 28.0;
        let tw = title.size().x;
        p.galley(pos2(x, cy - title.size().y / 2.0), title, TEXT);
        // rechts: Schließen und der Haken für die Maschine
        let xr = Rect::from_center_size(pos2(r.max.x - 11.0, cy), Vec2::splat(24.0));
        let close = theme::icon_button(ui, &mut self.icons, theme::Look::Ghost, theme::Slot::At(xr), "xmark", 13.0, false, true, None).clicked();
        let name = self.tx.tv("pick.only", &[("mode", self.tx.t(&format!("mode.{mode}")))]);
        let on = self.pick.prefs.only;
        let g = p.layout_no_wrap(name, theme::font(10.2, if on { W::Semi } else { W::Regular }), if on { TEXT } else { MUTED });
        let b = Rect::from_min_max(pos2(xr.min.x - 8.0 - g.size().x - 34.0, r.min.y), pos2(xr.min.x - 8.0, r.max.y));
        let resp = ui.interact(b, ui.scope_id().with("only"), Sense::click()).on_hover_text(self.tx.t("pick.onlyTip"));
        let edge = if on || resp.hovered() { ACCENT } else { BORDER };
        p.rect(b, 13, if on { ACCENT_GLOW } else { BG_PANEL2 }, Stroke::new(1.0, edge), StrokeKind::Inside);
        self.icons.paint(ui.ctx(), &p, mode_icon(mode), Rect::from_center_size(pos2(b.min.x + 16.0, cy), Vec2::splat(12.0)), if on { TEXT } else { MUTED });
        p.galley(pos2(b.min.x + 26.0, cy - g.size().y / 2.0), g, TEXT);
        if resp.clicked() {
            self.pick.prefs.only = !on;
            self.pick.prefs.save();
            self.pick.fresh();
        }
        // dazwischen das Suchfeld, in großen Fenstern nicht endlos breit
        let x0 = x + tw + 14.0;
        let field = Rect::from_min_max(pos2(x0, r.min.y), pos2((b.min.x - 10.0).min(x0 + 460.0), r.max.y));
        let hint = egui::RichText::new(self.tx.t(HINTS[board])).color(DIM);
        let te = theme::line(&mut self.pick.query).hint_text(hint).font(theme::font(11.4, W::Regular)).margin(egui::Margin { left: 27, right: 24, top: 3, bottom: 3 });
        let resp = ui.put(field, te);
        self.icons.paint(ui.ctx(), &p, "search", Rect::from_center_size(pos2(field.min.x + 15.0, cy), Vec2::splat(13.0)), MUTED);
        if resp.changed() {
            self.pick.fresh();
        }
        if !self.pick.query.is_empty() {
            let c = Rect::from_center_size(pos2(field.max.x - 13.0, cy), Vec2::splat(18.0));
            if theme::icon_button(ui, &mut self.icons, theme::Look::Ghost, theme::Slot::At(c), "xmark", 10.0, false, true, None).clicked() {
                self.pick.query.clear();
                self.pick.fresh();
                self.pick.focus = true;
            }
        }
        // Tippen geht immer in die Suche, außer ein anderes Feld ist gerade dran
        if std::mem::take(&mut self.pick.focus) || ui.memory(|m| m.focused().is_none()) {
            resp.request_focus();
        }
        close
    }

    /// linke Spalte: Alle, Favoriten, Zuletzt benutzt, Gruppen
    fn picker_side(&mut self, ui: &mut egui::Ui, r: Rect, board: usize, wide: bool, machine: char) {
        let only = self.pick.prefs.only;
        let count = |names: &[Item]| names.iter().filter(|i| !only || i.1.contains(machine)).count();
        let mine = |names: &[String]| names.iter().filter_map(|n| find(n)).filter(|e| e.0 == board && (!only || e.2 .1.contains(machine))).count();
        let groups = BOARDS[board];
        let mut rows = vec![
            (Place::All, "grid", TEXT, self.tx.t("pick.all"), groups.iter().map(|g| count(g.3)).sum()),
            (Place::Fav, "star", WARNING, self.tx.t("pick.fav"), mine(&self.pick.prefs.fav)),
            (Place::Recent, "recent", MUTED, self.tx.t("pick.recent"), mine(&self.pick.prefs.recent)),
        ];
        rows.extend(groups.iter().enumerate().map(|(i, g)| (Place::Group(i), g.2, g.1, self.tx.t(&format!("fly.grp.{}", g.0)), count(g.3))));
        let searching = !self.pick.query.trim().is_empty();
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            egui::ScrollArea::vertical().id_salt("picker-side").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (i, (at, icon, color, name, n)) in rows.into_iter().enumerate() {
                    if i == 3 {
                        let (l, _) = ui.allocate_exact_size(vec2(r.width(), 9.0), Sense::hover());
                        ui.painter().hline(l.x_range().shrink(6.0), l.center().y, Stroke::new(1.0, BORDER_SUBTLE));
                    }
                    let (b, resp) = ui.allocate_exact_size(vec2(r.width(), 27.0), Sense::click());
                    let on = !searching && self.pick.place == at;
                    let p = ui.painter().clone();
                    if on {
                        p.rect(b, 7, ACCENT_GLOW, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
                    } else if resp.hovered() {
                        p.rect_filled(b, 7, BG_PANEL2);
                    }
                    let a = if n == 0 { 0.45 } else { 1.0 };
                    let ix = if wide { b.min.x + 17.0 } else { b.center().x };
                    self.icons.paint(ui.ctx(), &p, icon, Rect::from_center_size(pos2(ix, b.center().y), Vec2::splat(15.0)), color.gamma_multiply(a));
                    let resp = if wide {
                        let c = p.layout_no_wrap(n.to_string(), theme::font(9.2, W::Regular), MUTED.gamma_multiply(a));
                        let cw = c.size().x;
                        p.galley(pos2(b.max.x - 9.0 - cw, b.center().y - c.size().y / 2.0), c, MUTED);
                        let g = short(&p, &name, theme::font(10.6, if on { W::Semi } else { W::Regular }), TEXT.gamma_multiply(a), b.width() - 48.0 - cw, 1);
                        p.galley(pos2(b.min.x + 32.0, b.center().y - g.size().y / 2.0), g, TEXT);
                        resp
                    } else {
                        resp.on_hover_text(format!("{name} ({n})"))
                    };
                    if resp.clicked() {
                        self.pick.place = at;
                        self.pick.query.clear();
                        self.pick.fresh();
                        self.pick.focus = true;
                    }
                }
            });
        });
    }

    /// rechte Seite: Abschnitte mit Karten; Nummer des angeklickten Eintrags
    fn picker_cards(&mut self, ui: &mut egui::Ui, r: Rect, sections: &[Section], hidden: usize, mode: &str, marks: bool) -> Option<usize> {
        let mut go = None;
        let mut cards: Vec<Rect> = Vec::new();
        let mut area = egui::ScrollArea::vertical().id_salt("picker-cards").auto_shrink([false, false]);
        if std::mem::take(&mut self.pick.to_top) {
            area = area.vertical_scroll_offset(0.0);
        }
        let show_cur = std::mem::take(&mut self.pick.show_cur);
        let mut want: Vec<&'static str> = Vec::new();
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            let _out = area.show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let w = ui.available_width() - 4.0;
                let cols = (((w + GAP) / (CARD_MIN + GAP)).floor() as usize).max(1);
                let cw = ((w - GAP * (cols - 1) as f32) / cols as f32).floor();
                let origin = ui.min_rect().min;
                for s in sections {
                    if !s.head.is_empty() {
                        let (h, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
                        let p = ui.painter().clone();
                        self.icons.paint(ui.ctx(), &p, s.icon, Rect::from_center_size(pos2(h.min.x + 8.0, h.center().y - 2.0), Vec2::splat(14.0)), s.color);
                        let g = p.layout_no_wrap(s.head.clone(), theme::font(11.4, W::Bold), TEXT);
                        let end = h.min.x + 22.0 + g.size().x;
                        p.galley(pos2(h.min.x + 22.0, h.center().y - 2.0 - g.size().y / 2.0), g, TEXT);
                        p.hline(egui::Rangef::new(end + 10.0, h.max.x), h.center().y - 1.0, Stroke::new(1.0, BORDER_SUBTLE));
                    }
                    for row in s.items.chunks(cols) {
                        let (line, _) = ui.allocate_exact_size(vec2(w, CARD_H), Sense::hover());
                        for (c, &i) in row.iter().enumerate() {
                            let b = Rect::from_min_size(line.min + vec2(c as f32 * (cw + GAP), 0.0), vec2(cw, CARD_H));
                            let n = cards.len();
                            cards.push(b.translate(-origin.to_vec2()));
                            let on = marks && n == self.pick.cur;
                            if on && show_cur {
                                ui.scroll_to_rect(b.expand(6.0), None);
                            }
                            if ui.is_rect_visible(b) {
                                want.push(self.pick.labels[i].item.0);
                                if self.picker_card(ui, b, i, n, on, mode) {
                                    go = Some(i);
                                }
                            }
                        }
                        ui.add_space(GAP);
                    }
                    ui.add_space(6.0);
                }
                self.picker_end(ui, w, cards.is_empty(), hidden);
            });
            #[cfg(test)]
            {
                let y = _out.state.clamped_offset().y;
                self.pick.seen = Some(egui::Rangef::new(y, y + _out.inner_rect.height()));
            }
        });
        self.pick.cards = cards;
        // erst die sichtbaren Bilder, danach in Ruhe der Rest der Liste
        let rest = self.pick.labels.iter().filter(|l| Some(l.board) == self.pick.open).map(|l| l.item.0);
        let sharp = ui.ctx().pixels_per_point().clamp(1.0, 2.0);
        self.pick.pics.order(ui.ctx(), &want, rest, sharp);
        go
    }

    /// unter den Karten: nichts gefunden, leere Liste, Versteckte zeigen
    fn picker_end(&mut self, ui: &mut egui::Ui, w: f32, empty: bool, hidden: usize) {
        let note = |ui: &mut egui::Ui, t: String| {
            let g = ui.painter().layout(t, theme::font(11.0, W::Regular), MUTED, w - 24.0);
            let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y + 14.0), Sense::hover());
            ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.min.y + 7.0), g, MUTED);
        };
        let q = self.pick.query.trim().to_string();
        if empty {
            ui.add_space(28.0);
            match self.pick.place {
                _ if !q.is_empty() => note(ui, self.tx.tv("pick.none", &[("q", q)])),
                Place::Fav if hidden == 0 => note(ui, self.tx.t("pick.favEmpty")),
                Place::Recent if hidden == 0 => note(ui, self.tx.t("pick.recentEmpty")),
                _ => {}
            }
        }
        if hidden > 0 {
            note(ui, self.tx.tv("pick.hidden", &[("n", hidden.to_string())]));
            let t = self.tx.t("pick.showAll");
            let g = ui.painter().layout_no_wrap(t.clone(), theme::font(9.9, W::Regular), TEXT);
            let (r, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
            let b = Rect::from_center_size(r.center(), vec2(g.size().x + 32.0, 27.0));
            if theme::text_button(ui, &mut self.icons, theme::Btn::Secondary, theme::Slot::At(b), None, &t, true).clicked() {
                self.pick.prefs.only = false;
                self.pick.prefs.save();
                self.pick.focus = true;
            }
        }
    }

    /// eine Karte: Bild, Maschinen, Stern, Name, Beschreibung; `true` = angeklickt
    fn picker_card(&mut self, ui: &mut egui::Ui, b: Rect, i: usize, n: usize, on: bool, mode: &str) -> bool {
        let l = &self.pick.labels[i];
        let (item, color, icon) = (l.item, l.group.1, l.item.0);
        let fits = item.1.contains(letter(mode));
        let list: Vec<String> = MODES.iter().filter(|m| item.1.contains(m.0)).map(|m| self.tx.t(&format!("mode.{}", m.1))).collect();
        let tip = format!("{}\n{}\n\n{}", l.name, l.text, self.tx.tv("pick.for", &[("list", list.join(", "))]));
        let resp = ui.interact(b, ui.scope_id().with(("card", n)), Sense::click()).on_hover_text(tip);
        let star = Rect::from_min_size(pos2(b.max.x - 27.0, b.min.y + 3.0), Vec2::splat(24.0));
        let fav = self.pick.prefs.fav.iter().any(|f| f == item.0);
        let sr = ui.interact(star, ui.scope_id().with(("star", n)), Sense::click()).on_hover_text(self.tx.t(if fav { "pick.favDel" } else { "pick.favAdd" }));
        let hover = resp.hovered() || sr.hovered();
        let p = ui.painter().clone();
        let edge = if on { ACCENT } else if hover { color } else { BORDER_SUBTLE };
        p.rect(b, 9, if on { ACCENT_GLOW } else { BG_PANEL2 }, Stroke::new(if on { 1.6 } else { 1.0 }, edge), StrokeKind::Inside);
        let top = Rect::from_min_max(b.min + Vec2::splat(4.0), pos2(b.max.x - 4.0, b.min.y + 4.0 + PIC.y + 4.0));
        p.rect_filled(top, 6, BG_INPUT);
        // passt nicht zur Maschine: das Bild tritt zurück
        let a = if fits { 1.0 } else { 0.4 };
        // mittig, in schmalen Karten rückt es neben die Zeichen und wird etwas kleiner
        let size = PIC * ((top.width() - SIGNS - 4.0) / PIC.x).min(1.0);
        let mid = pos2(top.center().x.max(top.min.x + SIGNS + size.x / 2.0), top.center().y);
        if !self.pick.pics.paint(&p, item.0, Rect::from_center_size(mid, size), a) {
            self.icons.paint(ui.ctx(), &p, icon, Rect::from_center_size(mid, Vec2::splat(30.0)), color.gamma_multiply(0.45));
        }
        // Maschinen links untereinander, überall gleich: hervorgehoben ist die eigene
        let mut y = top.min.y + 5.0;
        for (c, m) in MODES.iter().filter(|m| item.1.contains(m.0)) {
            let col = if *c == letter(mode) { TEXT } else { DIM };
            self.icons.paint(ui.ctx(), &p, mode_icon(m), Rect::from_min_size(pos2(top.min.x + 4.0, y), Vec2::splat(10.0)), col);
            y += 13.0;
        }
        let sc = star.center();
        // dunkler Fleck dahinter: auf einem hellen Bild wäre der Stern sonst nicht zu sehen
        if fav || hover {
            p.circle_filled(sc, 9.5, BG_INPUT.gamma_multiply(0.8));
        }
        if fav {
            let pts: Vec<egui::Pos2> = (0..10).map(|k| sc + Vec2::angled((k as f32 * 36.0 - 90.0).to_radians()) * if k % 2 == 0 { 7.0 } else { 3.2 }).collect();
            // Zacken einzeln: ein Stern ist nicht konvex
            for k in (0..10).step_by(2) {
                p.add(egui::Shape::convex_polygon(vec![pts[k], pts[(k + 1) % 10], sc, pts[(k + 9) % 10]], WARNING, Stroke::NONE));
            }
        } else {
            let col = if sr.hovered() { WARNING } else if hover { MUTED } else { DIM.gamma_multiply(0.6) };
            self.icons.paint(ui.ctx(), &p, "star", Rect::from_center_size(sc, Vec2::splat(13.0)), col);
        }
        // Name höchstens zwei Zeilen, die Beschreibung bekommt den Rest der drei weiteren
        let l = &self.pick.labels[i];
        let tw = b.width() - 16.0;
        let name = short(&p, &l.name, theme::font(10.8, W::Bold), TEXT, tw, 2);
        let rows = if name.rows.len() > 1 { 2 } else { 3 };
        let text = short(&p, &l.text, theme::font(9.2, W::Regular), MUTED, tw, rows);
        let y = top.max.y + 4.0;
        let nh = name.size().y;
        p.galley(pos2(b.min.x + 8.0, y), name, TEXT);
        p.galley(pos2(b.min.x + 8.0, y + nh + 1.0), text, MUTED);
        if sr.clicked() {
            self.pick.prefs.star(item.0);
            self.pick.prefs.save();
            self.pick.focus = true;
            return false;
        }
        resp.clicked()
    }
}

#[cfg(test)]
#[path = "pickertest.rs"]
mod tests;
