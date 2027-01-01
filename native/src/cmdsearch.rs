//! BEFEHLSSUCHE (Strg+K / Cmd+K) WIE IN DER APP – src-ui/cmdkw.rs (vorher src/commandSearch.ts und labelOf in
//! src/ui/flyout.ts). Die Liste sind die Knöpfe der Leisten (Werkzeuge, Befehle) und ein paar wichtige Knöpfe außerhalb;
//! ausgeführt wird, was der Knopf auch tut (App::run_action → dieselben Befehle wie Leiste und Menü). Suchen, Punkte und
//! Sortierung wie in der App: Kleinschreibung ohne Akzente, Wortanfang zählt mehr, alle Wörter müssen vorkommen.
use crate::theme::{self, ACCENT, BG_INPUT, BG_PANEL, BORDER, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Rect, Sense, Stroke, StrokeKind};
use unicode_normalization::UnicodeNormalization;

/// Werkzeuge der linken Leiste (data-tool)
pub const TOOLS: [&str; 28] =
    ["select", "pan", "line", "rect", "circle", "ellipse", "polygon", "star", "slot", "ring", "arc", "arcCenter", "free", "spiral", "arrow", "rect3", "circle3", "text", "pen", "node", "trim", "extend", "corner", "blend", "measure", "dim", "lineDim", "constrain"];
/// Befehle der Leisten (data-cmd) in der Reihenfolge der Oberfläche
pub const CMDS: &[&str] = &[
    "newProject", "importFile", "reimport", "openProject", "insertProject", "recentProjects", "examples", "saveProject", "exportVector", "cmdLine", "undo", "redo", "copy", "paste", "duplicateDialog", "delete",
    "selectAll", "selectOpen", "selectSameLayer", "selectSameSize", "autoModes", "group", "ungroup", "boolUnion", "boolSubtract", "boolIntersect", "splitByLine", "weldScore",
    "offset", "fillet", "heal", "thickness", "dogbone", "centerFix", "drawLayers", "array", "copiesOnPath", "patternFill", "tiles", "seamSplit", "longBoard", "splitParts", "relief", "reliefMix",
    "keepOut", "joinLines", "explode", "textOnPath", "textInShape", "warp", "centreLine", "simplify", "perforate", "stencilBridge", "dedupe", "cutStart", "reverseDir", "imageMask", "imageSplit", "toImage",
    "rotateLeft", "rotateRight", "mirrorH", "mirrorV", "shear", "scaleRef", "stretch", "alignLeft", "alignCenterH", "alignRight", "alignTop", "alignCenterV",
    "alignBottom", "distributeH", "distributeV", "zoomFit", "extrude", "boxgen", "shapeBox", "foldBox", "moneyBox", "birdhouse", "candyHolder", "shelf", "divider", "pegWall", "cleat", "phoneStand", "laptopStand", "easel", "headphoneStand", "coatRack", "jewelStand", "rollHolder", "medalHanger", "tray", "cutBoard", "coasters", "napkinHolder", "eggStand", "tierStand", "bookEnds", "wineRack", "penHolder", "bitHolder", "cableHolder", "plantStand", "petBowl", "stool", "gardenHouse", "fireBasket", "nameGen",
    "ornament", "family", "letterTopper", "wordTiles", "wordArt", "birth", "shadowBox", "layerOrnament", "slotOrnament", "standee", "villageHouse", "candleArch", "mobile", "adventCal", "slatWall", "ledSign", "oneSign", "letterStencil", "wallClock", "perpCal", "growthChart", "lamp", "teaLight", "placeCard", "gameBoard", "fourRow", "animals", "marbleRun", "diceTower", "vehicle", "brainGame", "spinTop", "loom", "gardenStake", "trellis", "windSpinner", "gateFill", "metalPart", "ringArt", "soundArt", "mandala", "puzzle", "keychain", "frame", "gear", "hinge", "joint", "shopGauge", "clampKit", "wingRibs", "tubeCut",
    "scale", "vent", "holePatterns", "own", "qrCode", "label", "nest", "panelPlan", "strips", "scrapCut", "traceShape", "surface", "shapeLib", "serial", "dimNames", "nodeGraph", "printCut", "photoScan", "pcb", "samplePics", "fontTest", "texture", "surfPattern", "ridge",
    "moulding", "twistRod", "roundBar", "materialTest", "testCard", "plasmaTest", "squareCheck", "partTurn", "spindleWarm", "upkeep", "view3d", "stlExport",
];
/// Wichtige Knöpfe außerhalb der Leisten (EXTRAS in cmdkw.rs): Aktion, Text
pub const EXTRAS: [(&str, &str); 16] = [
    ("x:handbook", "hb.title"),
    ("placeFree", "stock.placeTip"),
    ("x:toMachine", "rp.toMachine"),
    ("x:simulate", "rp.simulate"),
    ("x:jobcheck", "jc.btn"),
    ("x:cost", "cost.button"),
    ("x:saveGcode", "rp.saveGcode"),
    ("x:loadGcode", "rp.loadGcode"),
    ("x:machines", "mw.open"),
    ("x:sdcard", "sd.open"),
    ("x:touch", "touch.open"),
    ("page:sim", "nav.sim"),
    ("page:library", "nav.library"),
    ("x:calibrate", "nav.calibrate"),
    ("x:flash", "nav.flash"),
    ("page:setup", "nav.wiring"),
];

/// Name und Tastenkürzel aus dem Hinweistext (label_of in cmdkw.rs): nur echte Tasten – ein Großbuchstabe, F-Taste,
/// Entf/Del oder Strg/Ctrl/Cmd/Shift/Alt+… (höchstens 16 Zeichen dahinter, ohne Klammern)
pub fn label_of(tip: &str) -> (String, String) {
    let mut key = String::new();
    let b: Vec<char> = tip.chars().collect();
    'outer: for i in 0..b.len() {
        if b[i] != '(' {
            continue;
        }
        let Some(j) = b[i + 1..].iter().position(|c| *c == ')') else { continue };
        let inner: String = b[i + 1..i + 1 + j].iter().collect();
        let ok = (inner.chars().count() == 1 && inner.chars().all(|c| c.is_ascii_uppercase()))
            || (inner.len() >= 2 && inner.starts_with('F') && inner[1..].len() <= 2 && inner[1..].chars().all(|c| c.is_ascii_digit()))
            || inner == "Entf"
            || inner == "Del"
            || ["Strg+", "Ctrl+", "Cmd+", "Shift+", "Alt+"].iter().any(|p| inner.strip_prefix(p).is_some_and(|r| (1..=16).contains(&r.chars().count()) && !r.contains('(')));
        if ok {
            key = inner;
            break 'outer;
        }
    }
    // erstes Stück vor „ – “ (auch — und -, mit Leerraum davor und danach), „: “ oder „ (“
    let mut cut = tip.len();
    for (i, c) in tip.char_indices() {
        if i >= cut {
            break;
        }
        let rest = &tip[i..];
        let ws_before = c.is_whitespace();
        if ws_before {
            let t = rest.trim_start();
            let skipped = rest.len() - t.len();
            let mut it = t.chars();
            if let Some(d) = it.next() {
                if matches!(d, '–' | '—' | '-') && it.next().is_some_and(char::is_whitespace) {
                    cut = cut.min(i);
                    break;
                }
                if d == '(' && skipped >= 1 {
                    cut = cut.min(i);
                    break;
                }
            }
        }
        if c == ':' && rest[1..].chars().next().is_some_and(char::is_whitespace) {
            cut = cut.min(i);
            break;
        }
        // Chinesisch trennt Name und Beschreibung mit einem breiten Doppelpunkt, meist ohne Leerzeichen dahinter
        if c == '：' {
            cut = cut.min(i);
            break;
        }
    }
    let name = tip[..cut].trim().to_string();
    (if name.is_empty() { tip.to_string() } else { name }, key)
}

/// Kleinschreibung ohne Akzente: „Fräsen“ = „frasen“, „Łuk“ = „luk“ (fold_text)
pub fn fold_text(s: &str) -> String {
    s.to_lowercase().replace('ß', "ss").replace('ł', "l").replace('ı', "i").nfd().filter(|c| !('\u{0300}'..='\u{036f}').contains(c)).collect()
}

pub(crate) fn word_start(name: &str, w: &str) -> bool {
    let mut prev: Option<char> = None;
    for (i, c) in name.char_indices() {
        if name[i..].starts_with(w) && !prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit()) {
            return true;
        }
        prev = Some(c);
    }
    false
}

/// Punkte für einen Treffer, 0 = kein Treffer (score_item)
pub fn score_item(name: &str, more: &str, query: &str) -> u32 {
    let q = fold_text(query);
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.is_empty() {
        return 1;
    }
    let (name, more) = (fold_text(name), fold_text(more));
    let mut total = 0;
    for w in words {
        if name.starts_with(w) {
            total += 100;
        } else if word_start(&name, w) {
            total += 60;
        } else if name.contains(w) {
            total += 30;
        } else if more.contains(w) {
            total += 10;
        } else {
            return 0;
        }
    }
    total
}

pub struct Entry {
    /// Aktion: Befehl, „tool:…“, „page:…“ oder „x:…“ (noch nicht im Probestück)
    pub act: String,
    pub name: String,
    pub key: String,
    pub more: String,
    pub ok: bool,
}

/// Treffer, die besten zuerst; gleiche Punkte nach Namen
pub fn search(all: &[Entry], query: &str) -> Vec<usize> {
    let mut hits: Vec<(usize, u32)> = all.iter().enumerate().map(|(i, e)| (i, score_item(&e.name, &e.more, query))).filter(|x| x.1 > 0).collect();
    hits.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| fold_text(&all[a.0].name).cmp(&fold_text(&all[b.0].name))).then_with(|| all[a.0].name.cmp(&all[b.0].name)));
    hits.into_iter().map(|x| x.0).collect()
}

#[derive(Default)]
pub struct Search {
    pub open: bool,
    query: String,
    cur: usize,
    all: Vec<Entry>,
    focus: bool,
}

impl App {
    pub(crate) fn search_open(&mut self) {
        let mut all = Vec::new();
        for t in TOOLS {
            let tip = self.tx.t(&format!("tip.tool.{t}"));
            let (name, key) = label_of(&tip);
            let ok = crate::edit::Tool::from_name(t).is_some();
            all.push(Entry { act: format!("tool:{t}"), name, key, more: tip, ok });
        }
        for c in CMDS {
            let tip = self.tx.t(&format!("tip.cmd.{c}"));
            let (name, key) = label_of(&tip);
            let ok = self.a2_works(c);
            // verwandte Wörter aus dem Auswahlfenster (picker.rs): „Barcode“ findet den QR-Code auch hier
            let kw = format!("pick.kw.{c}");
            let more = if self.tx.has_key(&kw) { format!("{tip} {}", self.tx.t(&kw)) } else { tip };
            all.push(Entry { act: c.to_string(), name, key, more, ok });
        }
        for (act, k) in EXTRAS {
            let name = if act == "placeFree" { label_of(&self.tx.t(k)).0 } else { self.tx.t(k) };
            let ok = true;
            all.push(Entry { act: act.to_string(), name, key: String::new(), more: String::new(), ok });
        }
        self.a2.search = Search { open: true, query: String::new(), cur: 0, all, focus: true };
    }

    pub(crate) fn search_window(&mut self, ctx: &egui::Context) {
        if !self.a2.search.open {
            return;
        }
        let screen = ctx.content_rect();
        let mut go: Option<usize> = None;
        let mut close = false;
        let none = self.tx.t("cmdk.none");
        let ph = self.tx.t("cmdk.placeholder");
        let not_yet = self.tx.t("nat.notYet");
        let s = &mut self.a2.search;
        let shown = search(&s.all, &s.query);
        // Hintergrund abdunkeln, Klick daneben schließt
        egui::Area::new(egui::Id::unique("cmdk-bg")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let r = ui.allocate_rect(screen, Sense::click());
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(110));
            if r.clicked() {
                close = true;
            }
        });
        let w = 560.0f32.min(screen.width() - 32.0);
        let at = pos2(screen.center().x - w / 2.0, screen.min.y + screen.height() * 0.12);
        egui::Area::new(egui::Id::unique("cmdk")).order(egui::Order::Tooltip).fixed_pos(at).show(ctx, |ui| {
            egui::Frame::new().fill(BG_PANEL).stroke(Stroke::new(1.0, BORDER)).corner_radius(12).inner_margin(8).shadow(egui::Shadow { offset: [0, 12], blur: 32, spread: 0, color: Color32::from_black_alpha(140) }).show(ui, |ui| {
                ui.set_width(w - 16.0);
                let te = crate::theme::line(&mut s.query).hint_text(ph).desired_width(f32::INFINITY).font(theme::font(12.0, W::Regular)).margin(vec2(10.0, 8.0));
                let r = ui.add(te);
                if s.focus {
                    r.request_focus();
                    s.focus = false;
                }
                if r.changed() {
                    s.cur = 0;
                }
                let n = shown.len();
                ui.input_mut(|i| {
                    if i.consume_key(egui::Modifiers::NONE, Key::Escape) {
                        close = true;
                    }
                    if i.consume_key(egui::Modifiers::NONE, Key::Enter) {
                        go = Some(s.cur);
                    }
                    if n > 0 && i.consume_key(egui::Modifiers::NONE, Key::ArrowDown) {
                        s.cur = (s.cur + 1) % n;
                    }
                    if n > 0 && i.consume_key(egui::Modifiers::NONE, Key::ArrowUp) {
                        s.cur = (s.cur + n - 1) % n;
                    }
                });
                if r.lost_focus() && !close && go.is_none() {
                    r.request_focus();
                }
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| {
                    if shown.is_empty() {
                        ui.label(egui::RichText::new(&none).color(MUTED));
                    }
                    for (row, &i) in shown.iter().enumerate() {
                        let e = &s.all[i];
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                        let on = row == s.cur;
                        if resp.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                            s.cur = row;
                        }
                        let p = ui.painter();
                        if on {
                            p.rect_filled(rect, 6, ACCENT.gamma_multiply(0.18));
                            p.rect_stroke(rect, 6, Stroke::new(1.0, ACCENT.gamma_multiply(0.6)), StrokeKind::Inside);
                            ui.scroll_to_rect(rect, None);
                        }
                        let col = if e.ok { TEXT } else { TEXT.gamma_multiply(0.4) };
                        p.text(pos2(rect.min.x + 10.0, rect.center().y), Align2::LEFT_CENTER, &e.name, theme::font(10.6, W::Regular), col);
                        if !e.key.is_empty() {
                            let g = p.layout_no_wrap(e.key.clone(), theme::font(8.6, W::Semi), MUTED);
                            let kr = Rect::from_min_size(pos2(rect.max.x - 10.0 - g.size().x - 10.0, rect.center().y - 8.0), vec2(g.size().x + 10.0, 16.0));
                            p.rect_filled(kr, 4, BG_INPUT);
                            p.rect_stroke(kr, 4, Stroke::new(1.0, BORDER), StrokeKind::Inside);
                            p.galley(pos2(kr.min.x + 5.0, kr.center().y - g.size().y / 2.0), g, MUTED);
                        }
                        let resp = if e.ok { resp } else { resp.on_hover_text(&not_yet) };
                        if resp.clicked() {
                            go = Some(row);
                        }
                    }
                });
            });
        });
        if let Some(row) = go {
            let Some(&i) = shown.get(row) else { return };
            let e = &self.a2.search.all[i];
            if !e.ok {
                self.log(format!("{} – {}", e.name, not_yet));
                return;
            }
            let act = e.act.clone();
            self.a2.search.open = false;
            self.run_action(ctx, &act);
            return;
        }
        if close {
            self.a2.search.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_like_the_app() {
        assert_eq!(label_of("Linie / Polylinie (L)"), ("Linie / Polylinie".into(), "L".into()));
        assert_eq!(label_of("Rechteck (R) – Shift = Quadrat"), ("Rechteck".into(), "R".into()));
        assert_eq!(label_of("Projekt öffnen (Strg+O)"), ("Projekt öffnen".into(), "Strg+O".into()));
        assert_eq!(label_of("Kreis (Fase)").1, "");
        assert_eq!(label_of("Zahnrad-Generator: Stirnräder").0, "Zahnrad-Generator");
        assert_eq!(label_of("Löschen (Entf)").1, "Entf");
        assert_eq!(label_of("Ortho (F8)").1, "F8");
        assert_eq!(label_of("Vereinigen - zwei Formen").0, "Vereinigen");
        assert_eq!(label_of("Zahnrad-Generator").0, "Zahnrad-Generator");
    }

    #[test]
    fn search_like_the_app() {
        assert_eq!(fold_text("Fräsen Łuk Straße"), "frasen luk strasse");
        assert_eq!(score_item("Rechteck", "", "rech"), 100);
        assert_eq!(score_item("Alles auswählen", "", "ausw"), 60);
        assert_eq!(score_item("Gruppieren", "", "pier"), 30);
        assert_eq!(score_item("Linie", "Polylinie zeichnen", "poly"), 10);
        assert_eq!(score_item("Linie", "", "kreis"), 0);
        assert_eq!(score_item("Linie", "", "  "), 1);
        let e = |n: &str| Entry { act: n.into(), name: n.into(), key: String::new(), more: String::new(), ok: true };
        let all = vec![e("Zoom"), e("Ausrichten links"), e("Alles auswählen"), e("Spiegeln")];
        assert_eq!(search(&all, ""), vec![2, 1, 3, 0]);
        assert_eq!(search(&all, "aus"), vec![1, 2]);
    }

    #[test]
    fn every_entry_has_a_text() {
        for (lang, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(lang);
            for t in TOOLS {
                assert!(tx.has(&format!("tip.tool.{t}")), "{lang} {t}");
            }
            for c in CMDS {
                assert!(tx.has(&format!("tip.cmd.{c}")), "{lang} {c}");
            }
            for (_, k) in EXTRAS {
                assert!(tx.has(k), "{lang} {k}");
            }
        }
    }
}
