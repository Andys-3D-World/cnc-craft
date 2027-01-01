//! Tests zum Auswahlfenster (picker.rs)
use super::*;
use crate::texts::{Texts, LANGS};

/// Every entry of the two old fly-out boards (state of 24.12.2026). None of them may get lost; new ones may be added
const OLD: &[&str] = &[
    // generators
    "boxgen", "shapeBox", "foldBox", "birdhouse", "candyHolder", "shelf", "divider", "pegWall", "phoneStand", "coatRack", "tray", "coasters", "tierStand", "bookEnds", "wineRack", "penHolder",
    "cableHolder", "plantStand", "stool", "gardenHouse", "fireBasket", "nameGen", "ornament", "family", "letterTopper", "wordTiles", "wordArt", "birth", "shadowBox", "layerOrnament", "slotOrnament",
    "standee", "slatWall", "ledSign", "oneSign", "letterStencil", "wallClock", "perpCal", "growthChart", "lamp", "teaLight", "gameBoard", "marbleRun", "gardenStake", "gateFill", "ringArt", "soundArt",
    "mandala", "puzzle", "keychain", "frame", "gear", "hinge", "joint", "metalPart", "tubeCut", "wingRibs", "scale", "vent", "holePatterns", "own", "qrCode", "label",
    // extras
    "nest", "panelPlan", "strips", "scrapCut", "traceShape", "surface", "shapeLib", "serial", "dimNames", "nodeGraph", "printCut", "photoScan", "samplePics", "fontTest", "texture", "surfPattern", "ridge",
    "moulding", "twistRod", "roundBar", "materialTest", "testCard", "plasmaTest", "squareCheck", "partTurn", "spindleWarm", "upkeep", "view3d", "stlExport", "pcb",
];

#[test]
fn no_entry_got_lost() {
    assert_eq!(OLD.len(), 93);
    let gens = crate::gens::GenWin::new(|_| None);
    let names: Vec<&str> = entries().map(|e| e.2 .0).collect();
    for n in OLD {
        assert!(names.contains(n), "{n} is missing");
    }
    for (i, n) in names.iter().enumerate() {
        assert!(!names[..i].contains(n), "{n} is there twice");
        assert!(crate::shell::command_works(&gens, n), "{n} opens nothing");
        assert!(crate::cmdsearch::CMDS.contains(n), "{n} is missing in the command search");
        assert!(crate::appicons::ICONS.iter().any(|x| x.0 == *n) || ["photoScan", "panelPlan", "layerOrnament", "holePatterns", "pcb"].contains(n), "{n} has no sign");
    }
    // every generator of the program is in one of the two lists
    for g in crate::gens::all() {
        assert!(names.contains(&g.key()), "generator {} cannot be reached", g.key());
    }
    for (_, g, i) in entries() {
        assert!(!i.1.is_empty() && i.1.chars().all(|c| MODES.iter().any(|m| m.0 == c)), "{}: machines {:?}", i.0, i.1);
        assert!(!g.3.is_empty());
    }
}

/// Short names, a description and search words, in every language
#[test]
fn every_entry_reads_well_in_every_language() {
    let mut bad = Vec::new();
    for (lang, _) in LANGS {
        let tx = Texts::new(lang);
        for k in ["pick.all", "pick.fav", "pick.recent", "pick.only", "pick.onlyTip", "pick.for", "pick.none", "pick.hidden", "pick.showAll", "pick.favAdd", "pick.favDel", "pick.favEmpty", "pick.recentEmpty", "pick.keys"].iter().chain(&TITLES).chain(&HINTS) {
            assert!(tx.has(k), "{lang}: {k}");
        }
        let all = labels(&tx);
        for (i, l) in all.iter().enumerate() {
            let n = l.item.0;
            assert!(tx.has(&format!("tip.cmd.{n}")) && tx.has(&format!("fly.grp.{}", l.group.0)), "{lang}: text of {n}");
            if l.name.chars().count() > 28 {
                bad.push(format!("{lang} {n}: name too long: {}", l.name));
            }
            if l.text.chars().count() < 12 {
                bad.push(format!("{lang} {n}: no description: {:?}", l.text));
            }
            if !tx.has(&format!("pick.kw.{n}")) {
                bad.push(format!("{lang} {n}: no search words"));
            }
            if all[..i].iter().any(|o| o.name == l.name) {
                bad.push(format!("{lang} {n}: name used twice: {}", l.name));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn names_and_descriptions() {
    assert_eq!(name_and_text("Box: Kiste mit Deckel"), ("Box".into(), "Kiste mit Deckel".into()));
    assert_eq!(name_and_text("Boîte : à emboîter"), ("Boîte".into(), "À emboîter".into()));
    assert_eq!(name_and_text("Teelichthalter: für LED: Reihe"), ("Teelichthalter".into(), "Für LED: Reihe".into()));
    assert_eq!(name_and_text("Etikett"), ("Etikett".into(), String::new()));
}

/// A few letters or a related word are enough; the first hit is what Enter opens
#[test]
fn search_finds_related_words() {
    let first = |lang: &str, q: &str| {
        let all = labels(&Texts::new(lang));
        hits(&all, q).first().map(|i| all[*i].item.0)
    };
    for (lang, q, want) in [
        ("de", "Barcode", "qrCode"), ("de", "barc", "qrCode"), ("de", "strich", "qrCode"), ("de", "zahn", "gear"), ("de", "gt2", "gear"), ("de", "Aufkleber", "printCut"), ("de", "print & cut", "printCut"),
        ("de", "Kiste", "boxgen"), ("de", "Box", "boxgen"), ("de", "vogel", "birdhouse"), ("de", "nema17", "holePatterns"), ("de", "biene", "gardenHouse"), ("de", "schlüsselbrett", "coatRack"),
        ("de", "3d druck", "stlExport"), ("de", "handy", "phoneStand"), ("de", "teelicht", "teaLight"), ("de", "wartung", "upkeep"), ("de", "opfer", "surface"),
        ("en", "barcode", "qrCode"), ("en", "sticker", "printCut"), ("en", "cake", "tierStand"), ("en", "dowel", "roundBar"), ("en", "cog", "gear"), ("en", "gerber", "pcb"), ("en", "kicad", "pcb"), ("de", "leiterplatte", "pcb"), ("de", "gerber", "pcb"),
        ("fr", "code-barres", "qrCode"), ("fr", "noël", "ornament"), ("fr", "noel", "ornament"), ("es", "código de barras", "qrCode"), ("it", "orologio", "wallClock"), ("nl", "streepjes", "qrCode"), ("pl", "kreskowy", "qrCode"), ("pl", "zegar", "wallClock"),
    ] {
        assert_eq!(first(lang, q), Some(want), "{lang} {q:?}");
    }
    // Christmas brings several, a name with a typo nothing
    let all = labels(&Texts::new("de"));
    assert!(hits(&all, "weihnachten").len() >= 6);
    assert!(hits(&all, "xyzxyz").is_empty());
    // the full name always finds its own entry first
    for (lang, _) in LANGS {
        let all = labels(&Texts::new(lang));
        for (i, l) in all.iter().enumerate() {
            let q = fold_text(&l.name);
            let best = score(&l.find[0], &l.find[1], &l.find[2], &q);
            let h = hits(&all, &l.name);
            let top = score(&all[h[0]].find[0], &all[h[0]].find[1], &all[h[0]].find[2], &q);
            assert!(h[0] == i || top == best, "{lang}: {} finds {} first", l.name, all[h[0]].name);
        }
    }
}

#[test]
fn remembered_values_survive_nonsense() {
    let p = Prefs::parse(Some(r#"{"fav":["gear","nope","gear",3],"recent":["boxgen","gone"],"only":true}"#));
    assert_eq!(p, Prefs { fav: vec!["gear".into()], recent: vec!["boxgen".into()], only: true });
    assert_eq!(Prefs::parse(Some("broken")), Prefs::default());
    assert_eq!(Prefs::parse(None), Prefs::default());
    let mut p = Prefs::default();
    for e in entries().take(20) {
        p.used(e.2 .0);
    }
    p.used("gear");
    p.used("gear");
    assert_eq!((p.recent.len(), p.recent[0].as_str(), p.recent.iter().filter(|n| *n == "gear").count()), (RECENT_MAX, "gear", 1));
    p.star("nest");
    p.star("gear");
    p.star("nest");
    assert_eq!(p.fav, vec!["gear"]);
}

#[test]
fn arrow_keys_follow_the_rows() {
    // 3 + 2 cards, then a new section with 1
    let r = |x: f32, y: f32| Rect::from_min_size(pos2(x, y), vec2(9.0, 9.0));
    let c = [r(0.0, 0.0), r(10.0, 0.0), r(20.0, 0.0), r(0.0, 10.0), r(10.0, 10.0), r(0.0, 40.0)];
    assert_eq!(step(&c, 2, Key::ArrowDown), 4);
    assert_eq!(step(&c, 4, Key::ArrowDown), 5);
    assert_eq!(step(&c, 5, Key::ArrowDown), 5);
    assert_eq!(step(&c, 4, Key::ArrowUp), 1);
    assert_eq!(step(&c, 0, Key::ArrowUp), 0);
    assert_eq!(step(&c, 2, Key::ArrowRight), 3);
    assert_eq!(step(&c, 0, Key::ArrowLeft), 0);
    assert_eq!(step(&[], 7, Key::ArrowDown), 0);
}

const SMALL: Vec2 = Vec2::new(980.0, 600.0);
fn frame(t: &mut crate::slots::tests::T, size: Vec2, events: Vec<egui::Event>) {
    let (app, ctx) = (&mut t.app, t.ctx.clone());
    let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)), ..Default::default() };
    let _ = ctx.run_ui(input, |ui| app.shell(ui));
}
fn key(key: Key) -> Vec<egui::Event> {
    vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]
}
fn click(at: egui::Pos2) -> [Vec<egui::Event>; 2] {
    let b = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    [vec![egui::Event::PointerMoved(at), b(true)], vec![b(false)]]
}

/// The window lies inside the program window at every size and leaves header, left bar and right panel (Stop) free;
/// every card can be reached by scrolling
#[test]
fn window_fits_at_every_size() {
    let mut t = crate::slots::tests::app();
    theme::apply(&t.ctx.clone());
    for size in [SMALL, vec2(1100.0, 640.0), vec2(1440.0, 900.0), vec2(1728.0, 1080.0), vec2(2560.0, 1440.0)] {
        for board in 0..2 {
            t.app.pick.show(board);
            for _ in 0..4 {
                frame(&mut t, size, vec![]);
            }
            let r = t.app.pick.rect.expect("open");
            let panel = size.x - crate::chrome::panel_width(size.x, t.app.st.panel_w);
            assert!(r.min.x >= 52.0 && r.max.x <= panel && r.min.y >= 46.0 && r.max.y <= size.y, "{size:?}: {r:?}, panel from {panel}");
            assert!(r.width() > 480.0 && r.height() > 300.0, "{size:?}: {r:?} is too small to be useful");
            let n: usize = BOARDS[board].iter().map(|g| g.3.len()).sum();
            assert_eq!(t.app.pick.cards.len(), n, "{size:?}: every entry has a card");
            assert!(t.app.pick.cards.iter().all(|c| c.min.x >= 0.0 && c.max.x <= r.width() && c.width() >= 120.0));
        }
    }
}

/// Type, Enter: the generator opens. Then it is the first one under "recently used"
#[test]
fn typing_and_enter_opens_the_first_hit() {
    let mut t = crate::slots::tests::app();
    theme::apply(&t.ctx.clone());
    t.app.pick.show(0);
    frame(&mut t, SMALL, vec![]);
    // Enter without a search opens nothing by chance
    frame(&mut t, SMALL, key(Key::Enter));
    assert!(t.app.pick.is_open() && !t.app.gens.is_open());
    frame(&mut t, SMALL, vec![egui::Event::Text("barcode".into())]);
    frame(&mut t, SMALL, vec![]);
    assert_eq!(t.app.pick.query, "barcode");
    frame(&mut t, SMALL, key(Key::Enter));
    assert!(!t.app.pick.is_open() && t.app.gens.is_open());
    assert_eq!(Prefs::load().recent, vec!["qrCode"]);
    // an entry of the other list is found too
    t.app.pick.show(0);
    frame(&mut t, SMALL, vec![egui::Event::Text("opferplatte".into())]);
    frame(&mut t, SMALL, vec![]);
    t.app.pick.query = "spoilboard".into();
    frame(&mut t, SMALL, vec![]);
    frame(&mut t, SMALL, key(Key::Enter));
    assert_eq!(Prefs::load().recent[0], "surface");
}

/// Esc, a click beside it and the button in the left bar close the window; Esc does not touch the drawing
#[test]
fn closes_like_a_menu() {
    let mut t = crate::slots::tests::app();
    theme::apply(&t.ctx.clone());
    let size = vec2(1440.0, 900.0);
    frame(&mut t, size, vec![]);
    let bar = egui::Rect::from_min_max(pos2(0.0, 46.0), pos2(crate::chrome::STRIP_W, size.y));
    let button = crate::shell::nav_slot(bar, 6).center();
    for e in click(button) {
        frame(&mut t, size, e);
    }
    assert_eq!(t.app.pick.board(), Some(0), "the button opens it");
    frame(&mut t, size, vec![]);
    for e in click(button) {
        frame(&mut t, size, e);
    }
    assert!(!t.app.pick.is_open(), "the same button closes it");
    for e in click(crate::shell::nav_slot(bar, 7).center()) {
        frame(&mut t, size, e);
    }
    assert_eq!(t.app.pick.board(), Some(1));
    t.app.ed.tool = crate::edit::Tool::Rect;
    frame(&mut t, size, vec![]);
    frame(&mut t, size, key(Key::Escape));
    assert!(!t.app.pick.is_open() && t.app.ed.tool == crate::edit::Tool::Rect, "Esc closes only the window");
    t.app.ed.tool = crate::edit::Tool::Select;
    t.app.pick.show(0);
    frame(&mut t, size, vec![]);
    let inside = t.app.pick.rect.unwrap().center_bottom() - vec2(0.0, 8.0);
    for e in click(inside) {
        frame(&mut t, size, e);
    }
    assert!(t.app.pick.is_open(), "a click into the window keeps it");
    for e in click(pos2(1300.0, 850.0)) {
        frame(&mut t, size, e);
    }
    assert!(!t.app.pick.is_open(), "a click beside it closes it");
}

/// "Only laser" hides what the machine cannot do, says how many, and the arrow keys open a card
#[test]
fn filter_and_arrow_keys() {
    let mut t = crate::slots::tests::app();
    theme::apply(&t.ctx.clone());
    t.app.set_machine_mode("laser");
    t.app.pick.show(0);
    t.app.pick.prefs.only = true;
    let size = vec2(1440.0, 900.0);
    frame(&mut t, size, vec![]);
    let (s, hidden) = t.app.picker_sections(0, 'l');
    let left: usize = s.iter().map(|x| x.items.len()).sum();
    let can = GENERATORS.iter().flat_map(|g| g.3).filter(|i| i.1.contains('l')).count();
    assert_eq!((left, left + hidden), (can, 92));
    assert_eq!(t.app.pick.cards.len(), can);
    // first press shows the first card, then one to the right
    for k in [Key::ArrowDown, Key::ArrowRight, Key::Enter] {
        frame(&mut t, size, key(k));
    }
    assert_eq!(Prefs::load().recent, vec!["shapeBox"]);
    assert!(t.app.gens.is_open() && !t.app.pick.is_open());
}

/// In the smallest window the arrow keys lead through the whole list, the chosen card always comes into view
#[test]
fn arrow_keys_scroll_along() {
    let mut t = crate::slots::tests::app();
    theme::apply(&t.ctx.clone());
    t.app.pick.show(0);
    frame(&mut t, SMALL, vec![]);
    let mut last = usize::MAX;
    for press in 0.. {
        frame(&mut t, SMALL, key(Key::ArrowDown));
        for _ in 0..90 {
            frame(&mut t, SMALL, vec![]);
        }
        let (cur, seen) = (t.app.pick.cur, t.app.pick.seen.unwrap());
        let c = t.app.pick.cards[cur];
        assert!(c.min.y >= seen.min - 1.0 && c.max.y <= seen.max + 1.0, "card {cur} at {:?}, seen {seen:?}", c.y_range());
        if cur == last {
            assert!(press > 20 && cur + 5 > t.app.pick.cards.len(), "ends at card {cur} after {press}");
            break;
        }
        last = cur;
    }
}
