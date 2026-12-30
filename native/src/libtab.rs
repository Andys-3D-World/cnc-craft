//! SEITE „BIBLIOTHEK“ WIE IN DER APP (index.html #tab-program, src-ui/topw.rs, toolh.rs/tooled.rs, llibh.rs/laserlib.rs,
//! plibh.rs/plasmalib.rs, latlibh.rs/lathelib.rs, libbak.rs): oben der Umschalter Fräse / Laser / Plasma / Drehbank (grüner
//! Punkt = Modus des aktiven Betts) und die Sicherungs-Leiste, links die Liste, rechts der Editor und die Einstellungen.
//! Daten und Abläufe: libdata.rs. Geändert wird nur die Datei des Probestücks (natstore.rs) – nie die der App; ein
//! Hinweis auf der Seite sagt das, „Werte der App übernehmen“ vergisst die eigenen Änderungen wieder.
//! Bilder der Werkzeuge (Seitenansicht mit Maßen, Ansicht von unten, Art-Knöpfe) und die Belastung: toolpic.rs;
//! Material-Vorlagen für Laser und Plasma: libpresets.rs. Werkstatt-Sync fehlt (gemeinsamer Ordner + Abgleich der App).
use crate::libdata::{self, id_of, num, text, Kind, Libs, KINDS};
use crate::natstore::Store;
use crate::settings::Settings;
use crate::texts::{plain, Texts};
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{ACCENT, BG_INPUT, BG_PANEL, BORDER, DANGER, DIM, MUTED, SUCCESS, TEXT, WARNING};
use crate::{toolmats, App};
use eframe::egui::{self, pos2, vec2, Align, Color32, Layout, Rect, RichText, Sense, Stroke, StrokeKind, UiBuilder};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Zustand der Seite (nicht in der Projektdatei)
#[derive(Default)]
pub struct LibTab {
    /// gezeigte Bibliothek; None = die zum Modus des aktiven Betts
    view: Option<Kind>,
    libs: Option<Libs>,
    own: Option<Store>,
    /// gewählter Eintrag je Bibliothek
    sel: [Option<String>; 4],
    /// Entwurf im Editor: Bibliothek, Kennung ("" = neu), Werte
    draft: Option<(Kind, String, Value)>,
    /// Namensvorschlag, solange der Name noch der Vorschlag ist (Fräser)
    last_auto: Option<String>,
    /// Fräser: Filter nach Art ("all" oder Art), Suche, zugeklappte Gruppen
    filter: String,
    search: String,
    closed: BTreeSet<String>,
    calc_res: String,
    /// Meldung unter der Leiste (Text, Fehler?)
    msg: Option<(String, bool)>,
    /// Fragen: Löschen, Einlesen (hinzufügen/ersetzen), alle Werkzeuge neu rechnen
    ask_del: Option<(Kind, String, String)>,
    ask_import: Option<(libdata::LibFile, Vec<Kind>)>,
    ask_replace: bool,
    ask_all: bool,
    /// falsches Feld beim Speichern
    bad: Option<&'static str>,
    /// Laser: Text des Versatz-Felds
    scan_text: Option<String>,
    /// Einstellungen beim Laden (Drehbank-Werte für die Drehzahl-Anzeige)
    st: Option<Settings>,
    /// Material-Vorlagen (Laser/Plasma)
    presets: crate::libpresets::Presets,
    /// Werkstatt-Sync: Kennungen je Bibliothek beim letzten Speichern (Gelöschtes → Grabstein, neue Reihenfolge) und
    /// Zeit der letzten Änderung hier (kurz danach gleicht natsync.rs ab)
    seen_ids: [Option<Vec<String>>; 3],
    pub(crate) changed_at: Option<std::time::Instant>,
    /// Höhe der Liste links (wie max-height 52vh, aber so, dass der Einstellungs-Kasten darunter passt), Oberkante der
    /// Liste und Höhe des Kastens im letzten Bild
    list_h: f32,
    list_top: f32,
    set_h: f32,
    /// Fräser: dieser Kasten ist zugeklappt (dann nur Überschrift und Material, die Liste hat mehr Platz)
    set_closed: bool,
    /// Drehbank: Fenster „Gängige Werkzeuge“ offen (Nummern der schon übernommenen Vorlagen)
    lathe_pre: Option<BTreeSet<usize>>,
    /// Fräser: Filter nach Material. None = wie das eingestellte Material, sonst eine Gruppe (toolmats.rs) oder "all"
    mat_filter: Option<String>,
    /// Fräser: Fenster „Gängige Fräser“
    cat: crate::catalogwin::Cat,
}

/// Symbol einer Bibliothek (Emoji der App: 🪛 🔦 🔥 🔩)
fn kind_icon(k: Kind) -> &'static str {
    match k {
        Kind::Tools => "endmill",
        Kind::Laser => "laser",
        Kind::Plasma => "flame",
        Kind::Lathe => "screw",
    }
}

/// Farbe aus "#rrggbb"
pub fn hex(c: &str) -> Color32 {
    let h = c.trim_start_matches('#');
    let p = |i: usize| h.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0x88);
    if h.len() >= 6 {
        Color32::from_rgb(p(0), p(2), p(4))
    } else {
        MUTED
    }
}
fn js(v: f64) -> String {
    crate::jsmath::js_num(v)
}
/// Zahl oder Text eines Werts wie String(x) in JavaScript
fn vtext(v: &Value) -> String {
    match v {
        Value::Number(n) => js(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    }
}

// ------------------------------------------------------------------ Fräser: Felder wie im Editor der App

/// Startwerte eines neuen Werkzeugs der Art (editor_src in toolh.rs): Maße der Art, Schnittwerte, Name leer
pub fn new_tool(ty: &str) -> Value {
    let mut o = json!({ "id": "", "name": "", "type": ty });
    if let Some(d) = Libs::type_defaults().get(ty).and_then(Value::as_object) {
        for (k, v) in d {
            o[k] = v.clone();
        }
    }
    o["stepZ"] = json!(1.5);
    o["feedrate"] = json!(1000);
    o["rpm"] = json!(15000);
    o["plungeFeed"] = json!(libdata::DEFAULT_PLUNGE);
    o["rampAngle"] = json!(libdata::DEFAULT_RAMP);
    let mut s = Libs::sanitize(Kind::Tools, &o).unwrap_or(o);
    s["name"] = json!("");
    s
}

/// Art gewechselt (type_click in tooled.rs): Winkel, Spitze, Radius, Schneiden, Steigung, Hals, Spirale auf typische Werte;
/// bei einem neuen Werkzeug auch Ø, Schaft und Länge; die Schneidenlänge immer
pub fn switch_type(d: &mut Value, ty: &str, is_new: bool) {
    d["type"] = json!(ty);
    let defs = Libs::type_defaults();
    let Some(t) = defs.get(ty) else { return };
    for (k, key) in [("angle", "angle"), ("tipDia", "tipDia"), ("cornerR", "cornerR"), ("flutes", "flutes"), ("helix", "helix")] {
        if let Some(v) = t.get(key) {
            d[k] = v.clone();
        }
    }
    for k in ["pitch", "neckDia", "threadSingle", "headH", "neckCuts", "knifeOff", "knifeLift"] {
        if let Some(v) = t.get(k).filter(|v| !v.is_null()) {
            d[k] = v.clone();
        }
    }
    if is_new {
        for k in ["diameter", "shankDia", "length"] {
            d[k] = t[k].clone();
        }
    }
    d["fluteLen"] = t["fluteLen"].clone();
    if let Some(o) = d.as_object_mut() {
        o.remove("roundH");
    }
    // beim Schleppmesser gibt es kein Feld für den Ø (nur die Dicke der Klinge fürs Bild)
    if ty == "dragknife" {
        d["diameter"] = t["diameter"].clone();
        d["wearOffset"] = json!(0);
    }
}

/// Prüfung beim Speichern (bad_field in toolh.rs): welches Feld ist falsch, None = alles gut
pub fn bad_tool_field(d: &Value) -> Option<&'static str> {
    if text(d, "name").trim().is_empty() {
        return Some("name");
    }
    let dia = num(d, "diameter");
    if !(dia > 0.0) {
        return Some("dia");
    }
    let w = num(d, "wearOffset");
    if w != 0.0 && !(w.abs() <= 1f64.min(dia / 2.0)) {
        return Some("wear");
    }
    let ty = text(d, "type");
    if ["vbit", "chamfer", "taper", "roundover"].contains(&ty) && !(num(d, "tipDia") < dia) {
        return Some("tip");
    }
    if ty == "roundover" && crate::roundbit::RoundBit::of(d).is_none() {
        return Some("round");
    }
    if ty == "tslot" {
        // Kopf breiter als der Hals, und der Schaft fängt über dem Kopf an
        if !(num(d, "neckDia") > 0.0 && num(d, "neckDia") < dia) {
            return Some("neck");
        }
        if !(num(d, "headH") > 0.0) {
            return Some("headH");
        }
        if !(num(d, "fluteLen") >= num(d, "headH") + crate::tslot::MIN_LIP) {
            return Some("reach");
        }
    }
    let a = num(d, "angle");
    if (libdata::CONE_TYPES.contains(&ty) || ty == "threadmill") && !(10.0..=170.0).contains(&a) {
        return Some("angle");
    }
    if ty == "taper" && !(1.0..=60.0).contains(&a) {
        return Some("angle");
    }
    if ty == "threadmill" && !(0.2..=10.0).contains(&num(d, "pitch")) {
        return Some("pitch");
    }
    if ty == "dragknife" && !(0.0..=30.0).contains(&num(d, "knifeOff")) {
        return Some("knifeOff");
    }
    if ty == "dragknife" && !(0.0..=5.0).contains(&num(d, "knifeLift")) {
        return Some("knifeLift");
    }
    None
}
fn bad_label(f: &str) -> &'static str {
    match f {
        "name" => "tool.name",
        "dia" => "tool.dia",
        "wear" => "tl.g.wear",
        "real" => "tl.g.realDia",
        "tip" => "tl.g.tip",
        "neck" => "tl.g.neck",
        "headH" => "tl.g.headH",
        "reach" => "tl.g.reach",
        "angle" => "tl.g.angle",
        "round" => "tl.g.round",
        "speed" => "laser.speed",
        "knifeOff" => "nat.knife.offset",
        "knifeLift" => "nat.knife.lift",
        _ => "tl.g.pitch",
    }
}

/// Passt das Werkzeug zur Suche? Alle Wörter müssen vorkommen (Name, Notiz, Art, Ø, T-Nummer)
pub fn matches_search(tl: &Value, number: usize, search: &str, tx: &Texts) -> bool {
    let s = search.to_lowercase().replace(',', ".");
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.is_empty() {
        return true;
    }
    let d = libdata::fmt(num(tl, "diameter"));
    let hay = format!("t{number} {} {} {} ø{d} {d}mm", text(tl, "name"), text(tl, "notes"), tx.t(&format!("tl.type.{}", text(tl, "type")))).to_lowercase().replace(',', ".");
    words.iter().all(|w| hay.contains(w))
}

/// Lathe: Drehzahl und Vorschub zum Werkzeug (calc_text in latlibh.rs) mit den Drehbank-Einstellungen der App
fn lathe_calc(x: &Value, st: &Settings, tx: &Texts) -> String {
    let s = crate::latheset::clean(&st.json("cnc_craft_lathe").unwrap_or(Value::Null));
    let j = &s["job"];
    let vc = num(j, "vc") * num(x, "vcPct") / 100.0;
    let d = if ["drill", "bore", "threadIn"].contains(&text(x, "type")) { num(x, "dia") } else { num(j, "stockD") };
    let rpm = crate::lathe::rpm_for(vc, d, num(j, "maxRpm"));
    let f = crate::jsmath::js_round(num(x, "feed") * rpm);
    tx.tv("latlib.calc", &[("d", libdata::fmt(d)), ("n", js(rpm)), ("f", js(f))])
}

/// Heute (Ortszeit) für Dateinamen und jetzt (UTC) für „created“: ("2026-12-12", "2026-12-12T10:00:00.000Z")
pub(crate) fn today() -> (String, String) {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    let days = ms.div_euclid(86_400_000);
    let rest = ms.rem_euclid(86_400_000);
    // Tage seit 1970 → Datum (Howard Hinnant, civil_from_days)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let date = format!("{y}-{m:02}-{d:02}");
    let (h, mi, s, milli) = (rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60, rest % 1000);
    let now = format!("{date}T{h:02}:{mi:02}:{s:02}.{milli:03}Z");
    (crate::startpage::file_stamp().0, now)
}

impl LibTab {
    /// Neu lesen beim nächsten Zeigen (das rechte Feld hat die Datei des Probestücks geändert)
    pub(crate) fn forget_cache(&mut self) {
        self.libs = None;
        self.own = None;
        self.st = None;
    }
    /// andere Sprache: mitgelieferter Name im offenen Formular
    pub(crate) fn draft_lang(&mut self, lang: &str) {
        if let Some((k, _, d)) = &mut self.draft {
            crate::shipnames::follow(Some(*k), d, lang);
        }
    }
    /// Bibliotheken und eigene Datei (zum Abgleichen); lädt sie beim ersten Mal
    pub(crate) fn parts(&mut self, tx: &Texts) -> Option<(&mut Libs, &mut Store)> {
        self.ensure(tx);
        match (&mut self.libs, &mut self.own) {
            (Some(l), Some(o)) => Some((l, o)),
            _ => None,
        }
    }
    /// Abgleich hat Bibliothek k geändert: speichern (ohne Grabsteine – der Stand kommt ja vom Ordner)
    pub(crate) fn keep_synced(&mut self, k: Kind, tx: &Texts) {
        if let Some(i) = crate::natsync::sync_index(k) {
            self.seen_ids[i] = self.libs.as_ref().map(|l| l.lib(k).items.iter().map(|x| libdata::id_of(x).to_string()).collect());
        }
        let (Some(l), Some(own)) = (&self.libs, &mut self.own) else { return };
        l.store(k, own);
        if let Err(e) = own.save() {
            self.msg = Some((tx.tv("nat.lib.saveErr", &[("e", e)]), true));
        }
    }

    /// Nur zum Ansehen (pagelook.rs): Fenster „Gängige Fräser“ gleich offen
    pub fn look_catalog(&mut self, material: &str) {
        if !material.is_empty() {
            self.cat.show(material);
        }
    }

    /// Bibliothek der Drehbank mit diesem Werkzeug, mit "" das Fenster „Gängige Werkzeuge“ (nur für Bilder)
    pub fn look_lathe(&mut self, id: Option<&str>) {
        self.view = Some(Kind::Lathe);
        match id.unwrap_or("") {
            "" => self.lathe_pre = Some(BTreeSet::new()),
            id => {
                if let Some(ki) = KINDS.iter().position(|x| *x == Kind::Lathe) {
                    self.sel[ki] = Some(id.to_string());
                }
            }
        }
    }

    fn ensure(&mut self, tx: &Texts) {
        if self.libs.is_none() {
            let own = Store::load();
            let mut st = Settings::load_app();
            st.overlay(&own);
            let libs = Libs::load(&st, tx);
            for (i, k) in crate::natsync::SYNC_KINDS.iter().enumerate() {
                self.seen_ids[i] = Some(libs.lib(*k).items.iter().map(|x| libdata::id_of(x).to_string()).collect());
            }
            self.libs = Some(libs);
            self.own = Some(own);
            if self.filter.is_empty() {
                // Filter und zugeklappte Gruppen vom letzten Mal (remember.rs)
                self.filter = crate::remember::filter(st.get(crate::remember::KEY_FILTER).as_deref());
                self.set_closed = st.get(crate::remember::KEY_SET).as_deref() == Some("1");
                self.closed = crate::remember::closed(st.json(crate::remember::KEY_CLOSED).as_ref());
            }
            self.st = Some(st);
        }
    }
    /// Änderung der Bibliothek k in die Datei des Probestücks
    fn keep(&mut self, k: Kind, tx: &Texts) {
        let (Some(l), Some(own)) = (&self.libs, &mut self.own) else { return };
        // ein zweites offenes Programm kann inzwischen geschrieben haben: nur diese Bibliothek ändern, nicht alles
        *own = Store::load();
        // Werkstatt-Sync: hier Gelöschtes als Grabstein, geänderte Reihenfolge merken (noteRemoved/noteOrder der App)
        if let Some(i) = crate::natsync::sync_index(k) {
            let now: Vec<String> = l.lib(k).items.iter().map(|x| libdata::id_of(x).to_string()).collect();
            if let Some(before) = &self.seen_ids[i] {
                crate::natsync::note_changes(own, k, before, &now);
            }
            self.seen_ids[i] = Some(now);
            self.changed_at = Some(std::time::Instant::now());
        }
        l.store(k, own);
        if let Err(e) = own.save() {
            self.msg = Some((tx.tv("nat.lib.saveErr", &[("e", e)]), true));
        }
    }
    fn changed_here(&self, k: Kind) -> bool {
        self.own.as_ref().is_some_and(|o| o.has(k.keys().0))
    }
}

impl App {
    /// Die ganze Seite links vom rechten Feld
    pub fn lib_page(&mut self, ui: &mut egui::Ui, r: Rect) {
        self.lib.ensure(&self.tx);
        let p = ui.painter().clone();
        let mode = self.project.bed_mode(self.project.active).to_string();
        let active = Kind::of_mode(&mode);
        let view = self.lib.view.unwrap_or(active);
        // Karte wie .workshop-panel.tool-page-panel (höchstens 1180 breit, Innenabstand 20)
        let inner = crate::pagelook::page_card(ui, r, 1180.0, 16.0, 20.0);
        let mut y = inner.min.y;
        // Umschalter (.lib-switch, darunter 14 Abstand)
        let sw = Rect::from_min_size(pos2(inner.min.x, y), vec2(inner.width(), 36.0));
        self.lib_switch(ui, sw, view, active, &mode);
        y += 50.0;
        // Titel + Sicherungs-Leiste
        let (title, desc) = match view {
            Kind::Tools => ("lib.title", "lib.desc"),
            Kind::Laser => ("llib.title", "llib.desc"),
            Kind::Plasma => ("plib.title", "plib.desc"),
            Kind::Lathe => ("latlib.title", "latlib.desc"),
        };
        // Überschrift wie h2 der App: Symbol + 1,15 rem fett
        self.icons.paint(ui.ctx(), &p, kind_icon(view), Rect::from_center_size(pos2(inner.min.x + 8.0, y + 13.0), egui::Vec2::splat(15.0)), TEXT);
        let named = p.text(pos2(inner.min.x + 22.0, y + 13.0), egui::Align2::LEFT_CENTER, self.tx.t(title), theme::font(15.0, W::Bold), TEXT);
        y = self.lib_bar(ui, Rect::from_min_max(pos2(named.max.x + 16.0, y), pos2(inner.max.x, y + 27.0)), inner.min.x, view) + 7.0;
        let dr = Rect::from_min_max(pos2(inner.min.x, y), pos2(inner.max.x, y + 60.0));
        let used = ui
            .scope_builder(UiBuilder::new().max_rect(dr), |ui| {
                crate::pagelook::desc(ui, &self.tx.t(desc));
                if let Some((m, err)) = &self.lib.msg {
                    ui.add(egui::Label::new(RichText::new(m).font(theme::font(9.8, W::Semi)).color(if *err { DANGER } else { SUCCESS })).wrap());
                }
            })
            .response
            .rect;
        y = used.max.y + 10.0;
        // Hinweis „Du siehst die …-Bibliothek“ mit dem Knopf „Maschine auf … umschalten“ darin (.lib-mode-note: gelblich,
        // Rand, Rundung 8; sync_note in src-ui/topw.rs → setMode): derselbe Weg wie der Umschalter oben rechts
        // (set_machine_mode: Art des aktiven Betts, gemerkt nur in trial-settings.json über natstore)
        if view != active {
            let nr = Rect::from_min_max(pos2(inner.min.x, y), pos2(inner.max.x, y + 80.0));
            let note = self.tx.tv("lib.sw.note", &[("lib", self.tx.t(&format!("lib.sw.name.{}", view.id()))), ("mode", self.tx.t(&format!("mode.{mode}")))]);
            let apply = self.tx.tv("lib.sw.apply", &[("mode", self.tx.t(&format!("mode.{}", view.mode())))]);
            let mut clicked = false;
            let icons = &mut self.icons;
            let h = ui
                .scope_builder(UiBuilder::new().max_rect(nr), |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(255, 181, 71, 20))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 181, 71, 89)))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                ui.label(RichText::new(note).font(theme::font(10.14, W::Regular)).color(MUTED));
                                let w = 32.0 + ui.painter().layout_no_wrap(apply.clone(), theme::font(9.9, W::Regular), TEXT).size().x;
                                clicked = theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(w, 22.0)), Some(kind_icon(view)), &apply, true).clicked();
                            });
                        })
                        .response
                        .rect
                        .height()
                })
                .inner;
            if clicked {
                self.set_machine_mode(view.mode());
            }
            y += h + 12.0;
        }
        let body = Rect::from_min_max(pos2(inner.min.x, y), inner.max);
        // .tlp: links 300 breit ohne eigene Fläche, rechts Kasten .tlp-right (Rand, Rundung 8, Innenabstand 14), 16 Abstand
        let left_w = 300.0f32.min(body.width() * 0.45);
        let left = Rect::from_min_max(body.min, pos2(body.min.x + left_w, body.max.y));
        let right = Rect::from_min_max(pos2(left.max.x + 16.0, body.min.y), body.max);
        p.rect_stroke(right, 8, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        // links: Liste, darunter der Einstellungs-Kasten (.tlp-left: 10 Abstand); die Liste ist höchstens 52 % der Fensterhöhe
        // hoch und lässt dem Kasten Platz (Maße aus dem letzten Bild)
        let screen_h = ui.ctx().content_rect().height();
        let set_h = if view == Kind::Lathe { 0.0 } else { self.lib.set_h };
        let room = left.max.y - self.lib.list_top.max(left.min.y) - if set_h > 0.0 { set_h + 10.0 } else { 0.0 };
        self.lib.list_h = room.min(screen_h * 0.52).max(120.0);
        // reicht die Höhe trotzdem nicht (kleines Programmfenster), lässt sich die ganze Spalte rollen
        let wide = Rect::from_min_max(left.min, left.max + vec2(theme::BAR, 0.0));
        ui.scope_builder(UiBuilder::new().max_rect(wide), |ui| {
            egui::ScrollArea::vertical().id_salt(("lib-left", view.id())).max_height(left.height()).auto_shrink([false, false]).show(ui, |ui| {
                let col = Rect::from_min_size(ui.max_rect().min, left.size());
                let mut used = match view {
                    Kind::Tools => self.tool_list(ui, col),
                    _ => self.plain_list(ui, col, view),
                };
                // gemerkt wird die Lage ohne Rollen, sonst änderte sich die Höhe der Liste beim Rollen
                self.lib.list_top -= col.min.y - left.min.y;
                if view != Kind::Lathe {
                    let sr = Rect::from_min_max(pos2(col.min.x, used.max.y + 10.0), pos2(col.max.x, col.max.y.max(used.max.y + 60.0)));
                    self.lib.set_h = self.lib_side_settings(ui, sr, view);
                    used.max.y += 10.0 + self.lib.set_h;
                }
                ui.expand_to_include_rect(used);
            });
        });
        self.lib_editor(ui, right.shrink2(vec2(14.0, 12.0)), view);
        self.lathe_presets(ui.ctx());
        self.mill_catalog(ui.ctx());
        self.lib_dialogs(ui.ctx(), view);
        self.lib_presets(ui.ctx());
    }

    /// Fenster „Material-Vorlagen“; ein neuer Eintrag wird gewählt und gespeichert
    fn lib_presets(&mut self, ctx: &egui::Context) {
        let Some(k) = self.lib.presets.open else { return };
        let (Some(libs), Some(own), Some(st)) = (&mut self.lib.libs, &mut self.lib.own, &self.lib.st) else { return };
        let (mut changed, mut own_changed) = (false, false);
        let made = self.lib.presets.window(ctx, libs, own, st, &mut self.icons, &self.tx, &mut changed, &mut own_changed);
        if let Some(id) = made {
            let ki = KINDS.iter().position(|x| *x == k).unwrap_or(0);
            self.lib.sel[ki] = Some(id);
            self.lib.draft = None;
            self.lib.bad = None;
        }
        if changed {
            self.lib.keep(k, &self.tx);
        } else if own_changed {
            if let Some(own) = &mut self.lib.own {
                if let Err(e) = own.save() {
                    self.lib.msg = Some((self.tx.tv("nat.lib.saveErr", &[("e", e)]), true));
                }
            }
        }
    }

    fn lib_switch(&mut self, ui: &mut egui::Ui, r: Rect, view: Kind, active: Kind, mode: &str) {
        let p = ui.painter().clone();
        let ctx = ui.ctx().clone();
        // .lib-switch: Rahmen (bg-input, Rand, Rundung 10, Innenabstand 4), Knöpfe ohne Rand, gewählt Akzent
        let widths: Vec<f32> = KINDS.iter().map(|k| 46.0 + ui.painter().layout_no_wrap(self.tx.t(&format!("mode.{}", k.mode())), theme::font(11.05, W::Semi), TEXT).size().x + 14.0).collect();
        let total: f32 = widths.iter().sum::<f32>() + 4.0 * (KINDS.len() as f32 - 1.0) + 8.0;
        let frame = Rect::from_min_size(r.min, vec2(total, r.height()));
        p.rect_filled(frame, 10, BG_INPUT);
        p.rect_stroke(frame, 10, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        let r = frame.shrink(4.0);
        let mut x = r.min.x;
        for k in KINDS {
            let label = self.tx.t(&format!("mode.{}", k.mode()));
            let icon = kind_icon(k);
            let w = 46.0 + ui.painter().layout_no_wrap(label.clone(), theme::font(11.05, W::Semi), TEXT).size().x + 14.0;
            let br = Rect::from_min_size(pos2(x, r.min.y), vec2(w, r.height()));
            let resp = ui.allocate_rect(br, Sense::click());
            let on = k == view;
            let fg = if on { Color32::WHITE } else if resp.hovered() { TEXT } else { MUTED };
            if on {
                p.rect_filled(br, 7, ACCENT);
            }
            self.icons.paint(&ctx, &p, icon, Rect::from_center_size(pos2(br.min.x + 20.0, br.center().y), egui::Vec2::splat(13.0)), fg);
            let lw = p.text(pos2(br.min.x + 34.0, br.center().y), egui::Align2::LEFT_CENTER, label, theme::font(11.05, W::Semi), fg).max.x;
            // .lib-sw-dot: grüner Punkt hinter dem Namen = Bibliothek des aktiven Modus
            if k == active {
                p.circle_filled(pos2(lw + 9.0, br.center().y - 1.0), 3.0, SUCCESS);
            }
            let tip = if k == active { format!("{}\n{}", self.tx.t(&format!("lib.sw.tip.{}", k.id())), self.tx.t("lib.sw.activeMode")) } else { self.tx.t(&format!("lib.sw.tip.{}", k.id())) };
            if resp.on_hover_text(tip).clicked() {
                self.lib.view = Some(k);
                self.lib.draft = None;
                self.lib.bad = None;
                self.lib.calc_res.clear();
                self.lib.scan_text = None;
            }
            x += w + 4.0;
        }
        let _ = mode;
    }

    /// Sicherungs-Leiste: Export/Import der gezeigten Bibliothek, Komplett-Sicherung, Sicherung laden, Werte der App.
    /// `r` = neben dem Titel; passt sie dort nicht hin, steht sie ab `left` in eigenen Zeilen darunter. Antwort: unteres Ende
    fn lib_bar(&mut self, ui: &mut egui::Ui, r: Rect, left: f32, view: Kind) -> f32 {
        let (sync_state, _) = self.sync_status();
        let tx = &self.tx;
        let k = view.id();
        let items: [(String, String, &str, u8); 6] = [
            (tx.t(&format!("lib.io.export.{k}")), tx.t(&format!("lib.io.exportTip.{k}")), "export", 0),
            (tx.t(&format!("lib.io.import.{k}")), tx.t(&format!("lib.io.importTip.{k}")), "import", 1),
            (tx.t("lib.io.backup"), tx.t("lib.io.backupTip"), "save", 2),
            (tx.t("lib.io.restore"), tx.t("lib.io.restoreTip"), "open", 3),
            (tx.t("nat.lib.reset"), tx.t("nat.lib.resetTip"), "refresh", 4),
            (tx.t("sync.btn"), format!("{} · {sync_state}", tx.t("sync.btnTip")), "globe", 5),
        ];
        let mut act = None;
        let changed = self.lib.changed_here(view);
        let wide = |s: &str| 34.0 + ui.painter().layout_no_wrap(s.to_string(), theme::font(9.9, W::Regular), TEXT).size().x;
        let widths: Vec<f32> = items.iter().map(|i| wide(&i.0)).collect();
        let below = widths.iter().map(|w| w + 6.0).sum::<f32>() - 6.0 > r.width();
        let (r, layout) = if below {
            (Rect::from_min_max(pos2(left, r.max.y + 5.0), pos2(r.max.x, r.max.y + 32.0)), Layout::left_to_right(Align::Center).with_main_wrap(true))
        } else {
            (r, Layout::right_to_left(Align::Center))
        };
        let mut row: Vec<_> = items.iter().zip(widths).collect();
        if !below {
            row.reverse();
        }
        let used = ui.scope_builder(UiBuilder::new().max_rect(r).layout(layout), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
            for ((label, tip, icon, n), w) in row {
                let enabled = *n != 4 || changed;
                let resp = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some(icon), label, enabled);
                if resp.on_hover_text(tip).clicked() {
                    act = Some(*n);
                }
            }
        }).response.rect;
        match act {
            Some(0) => self.lib_export(&[view]),
            Some(1) => self.lib_import(vec![view]),
            Some(2) => self.lib_export(&KINDS),
            Some(3) => self.lib_import(KINDS.to_vec()),
            Some(5) => self.sync_open(),
            Some(4) => {
                if let Some(own) = &mut self.lib.own {
                    Libs::forget(view, own);
                    if let Err(e) = own.save() {
                        self.lib.msg = Some((self.tx.tv("nat.lib.saveErr", &[("e", e)]), true));
                    }
                }
                let keep_view = self.lib.view;
                self.lib = crate::libtab::LibTab { view: keep_view, ..Default::default() };
                self.lib.ensure(&self.tx);
            }
            _ => {}
        }
        if below { used.max.y } else { r.max.y }
    }

    fn lib_export(&mut self, kinds: &[Kind]) {
        let Some(l) = &self.lib.libs else { return };
        let tx = &self.tx;
        let single = (kinds.len() == 1).then(|| kinds[0].id());
        let part = match single {
            Some(s) => tx.t(&format!("lib.io.file.{s}")),
            None => tx.t("lib.io.file.all"),
        };
        let (date, created) = today();
        let title = match single {
            Some(s) => tx.t(&format!("lib.io.exportTitle.{s}")),
            None => tx.t("lib.io.backupTitle"),
        };
        let Some(p) = crate::filedlg::FileDialog::new().set_title(title).add_filter(tx.t("lib.io.filter"), &["json"]).set_file_name(format!("cnc-craft-{part}-{date}.json")).save_file() else { return };
        let f = l.build_file(kinds, "CNC Craft Native", &created);
        self.lib.msg = Some(match std::fs::write(&p, Libs::file_text(&f)) {
            Ok(()) => (tx.tv("lib.io.saved", &[("what", Libs::counts_text(&Libs::counts(&f), kinds, tx)), ("p", p.display().to_string())]), false),
            Err(e) => (format!("{} {e}", tx.t("log.error")), true),
        });
    }

    fn lib_import(&mut self, kinds: Vec<Kind>) {
        let tx = &self.tx;
        let title = if kinds.len() == 1 { tx.t(&format!("lib.io.importTitle.{}", kinds[0].id())) } else { tx.t("lib.io.restoreTitle") };
        let mut d = crate::filedlg::FileDialog::new().set_title(title);
        d = if kinds.contains(&Kind::Tools) { d.add_filter(tx.t("lib.io.filterFusion"), &["json", "tools", "vtdb"]) } else if kinds == [Kind::Laser] { d.add_filter(tx.t("lb.library"), &["json", "clb"]) } else { d.add_filter(tx.t("lib.io.filter"), &["json"]) };
        if let Some(p) = d.pick_file() {
            self.lib_import_file(kinds, &p);
        }
    }

    /// Bibliothek aus einer Datei: lesen und fragen, ob hinzufügen oder ersetzen
    pub(crate) fn lib_import_file(&mut self, kinds: Vec<Kind>, p: &std::path::Path) {
        self.lib.ensure(&self.tx);
        let Some(l) = &self.lib.libs else { return };
        let fusion_zip = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("tools"));
        let bytes = std::fs::metadata(p).ok().filter(|m| m.len() <= 64 * 1024 * 1024).and_then(|_| std::fs::read(p).ok()).unwrap_or_default();
        let parsed = if crate::sqliteread::is_sqlite(&bytes) {
            l.parse_vectric(&bytes)
        } else {
            let text = if fusion_zip { libdata::unzip_json(&bytes) } else { String::from_utf8(bytes).ok() };
            // Material-Bibliothek aus LightBurn (.clb)
            let clb = text.as_deref().filter(|t| t.trim_start_matches('\u{feff}').trim_start().starts_with('<')).map(crate::lbrnopen::library);
            match clb {
                Some(d) => d.ok_or(()).map(|data| libdata::LibFile { data, fusion_skipped: 0, vectric: None }),
                None => text.ok_or(()).and_then(|t| l.parse_file(&t)),
            }
        };
        let f = match parsed {
            Ok(f) => f,
            Err(()) => {
                self.lib.msg = Some((self.tx.t("lib.io.invalid"), true));
                return;
            }
        };
        if f.fusion_skipped > 0 {
            self.log(self.tx.tv("lib.io.fusionSkipped", &[("n", f.fusion_skipped.to_string())]));
        }
        let c = Libs::counts(&f.data);
        let usable: Vec<Kind> = kinds.iter().copied().filter(|k| c[KINDS.iter().position(|x| x == k).unwrap_or(0)] > 0).collect();
        if usable.is_empty() {
            let what = self.tx.t(&format!("lib.io.part.{}", kinds.first().map(|k| k.id()).unwrap_or("tools")));
            let has = Libs::counts_text(&c, &KINDS, &self.tx);
            self.lib.msg = Some((self.tx.tv("lib.io.nothing", &[("what", what), ("has", has)]), true));
            return;
        }
        self.lib.ask_import = Some((f, usable));
        self.lib.ask_replace = false;
    }

    // ------------------------------------------------------------------ Listen

    fn tool_list(&mut self, ui: &mut egui::Ui, r: Rect) -> Rect {
        let tx = &self.tx;
        let Some(l) = &self.lib.libs else { return Rect::from_min_size(r.min, egui::Vec2::ZERO) };
        let tools = l.tools.items.clone();
        let def = l.tools.active_id();
        let sel = self.lib.sel[0].clone().filter(|s| tools.iter().any(|x| id_of(x) == s)).or(def.clone());
        // Material: was dafür nicht angehakt ist, fehlt in der Liste – nur nicht das gewählte Werkzeug
        let material = text(&l.tools.settings, "material").to_string();
        let mf: Option<String> = match self.lib.mat_filter.as_deref() {
            None => toolmats::group_of(&material).map(str::to_string),
            Some("all") => None,
            Some(g) => Some(g.to_string()),
        };
        let pool: Vec<&Value> = tools.iter().filter(|x| mf.as_deref().is_none_or(|g| toolmats::fits(x, g)) || Some(id_of(x)) == sel.as_deref()).collect();
        let hidden = tools.len() - pool.len();
        let can_suggest = tools.iter().any(|t| libdata::no_mats(t) && !toolmats::suggest(t).is_empty());
        let types: Vec<&str> = libdata::TOOL_TYPES.iter().copied().filter(|t| pool.iter().any(|x| text(x, "type") == *t)).collect();
        if self.lib.filter != "all" && !types.contains(&self.lib.filter.as_str()) {
            self.lib.filter = "all".into();
        }
        let filter = self.lib.filter.clone();
        let all = filter == "all";
        let grouped = all && types.len() > 1;
        let number = |id: &str| tools.iter().position(|x| id_of(x) == id).map_or(0, |i| i + 1);
        let mut vis: Vec<&Value> = pool.iter().copied().filter(|x| (all || text(x, "type") == filter) && matches_search(x, number(id_of(x)), &self.lib.search, tx)).collect();
        if grouped {
            vis = types.iter().flat_map(|t| vis.iter().copied().filter(|x| text(x, "type") == *t).collect::<Vec<_>>()).collect();
        }
        let is_new = matches!(&self.lib.draft, Some((Kind::Tools, id, _)) if id.is_empty());
        // Nachbar für ▲▼ in der sichtbaren Liste (in Gruppen nur innerhalb derselben Art)
        let neighbor = |dir: i64| -> Option<String> {
            let s = sel.as_deref()?;
            let i = vis.iter().position(|x| id_of(x) == s)? as i64;
            let j = i + dir;
            if j < 0 || j as usize >= vis.len() {
                return None;
            }
            let n = vis[j as usize];
            (!grouped || text(n, "type") == text(vis[i as usize], "type")).then(|| id_of(n).to_string())
        };
        let (up, down) = if is_new { (None, None) } else { (neighbor(-1), neighbor(1)) };
        let mut act: Option<(&str, String)> = None;
        let list_h = self.lib.list_h;
        let mut list_top = 0.0;
        let used = ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            ui.horizontal(|ui| {
                if theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(120.0, 26.0)), Some("plus"), &tx.t("tl.new"), true).clicked() {
                    act = Some(("new", String::new()));
                }
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(30.0, 26.0)), Some("duplicate"), "", !is_new && sel.is_some()).on_hover_text(tx.t("tl.dupTip")).clicked() {
                    act = Some(("dup", String::new()));
                }
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(30.0, 26.0)), Some("arrowUp"), "", up.is_some()).on_hover_text(tx.t("tl.upTip")).clicked() {
                    act = Some(("swap", up.clone().unwrap_or_default()));
                }
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(30.0, 26.0)), Some("arrowDown"), "", down.is_some()).on_hover_text(tx.t("tl.downTip")).clicked() {
                    act = Some(("swap", down.clone().unwrap_or_default()));
                }
            });
            ui.add_space(4.0);
            // fertige Fräser je Material (catalogwin.rs), an derselben Stelle wie die Vorlagen der anderen Bibliotheken
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(r.width(), 26.0)), Some("clipboard"), &tx.t("tl.cat.title"), true).on_hover_text(tx.t("tl.cat.tip")).clicked() {
                act = Some(("cat", String::new()));
            }
            ui.add_space(4.0);
            ui.add(crate::theme::line(&mut self.lib.search).hint_text(tx.t("tl.searchPh").trim_start_matches("🔍 ")).desired_width(f32::INFINITY));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                if crate::catalogwin::chip(ui, mf.is_none(), None, &tx.t("tl.filterAll")).on_hover_text(tx.t("tl.grpAllTip")).clicked() {
                    act = Some(("mat", "all".into()));
                }
                for g in toolmats::GROUPS {
                    if crate::catalogwin::chip(ui, mf.as_deref() == Some(g), Some(g), &crate::catalogwin::group_name(g, tx)).on_hover_text(tx.t("tl.grpTip")).clicked() {
                        act = Some(("mat", g.into()));
                    }
                }
                // dahinter in derselben Zeile: wie viele fehlen, und der Vorschlag für Fräser ohne Haken
                let f = theme::font(9.1, W::Regular);
                if hidden > 0 {
                    ui.add_space(4.0);
                    ui.label(RichText::new(tx.tv("tl.mats.hidden", &[("n", hidden.to_string())])).font(f.clone()).color(MUTED)).on_hover_text(tx.t("tl.mats.hiddenTip"));
                }
                if can_suggest {
                    ui.add_space(4.0);
                    if ui.link(RichText::new(tx.t("tl.mats.suggest")).font(f)).on_hover_text(plain(&tx.t("tl.mats.suggestTip"))).clicked() {
                        act = Some(("suggest", String::new()));
                    }
                }
            });
            if types.len() > 1 {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    let chip = |ui: &mut egui::Ui, f: &str, label: String, n: usize| {
                        let resp = type_chip(ui, filter == f, (f != "all").then_some(f), &label, n);
                        let resp = if f == "all" { resp } else { resp.on_hover_text(tx.t("tl.filterTip")) };
                        resp.clicked()
                    };
                    if chip(ui, "all", tx.t("tl.filterAll"), pool.len()) {
                        act = Some(("filter", "all".into()));
                    }
                    for t in &types {
                        let n = pool.iter().filter(|x| text(x, "type") == *t).count();
                        if chip(ui, t, tx.t(&format!("tl.type.{t}")), n) {
                            act = Some(("filter", t.to_string()));
                        }
                    }
                });
            }
            ui.add_space(6.0);
            list_top = ui.cursor().min.y;
            // lange Liste: der Rollbalken bekommt eigenen Platz neben den Einträgen
            ui.spacing_mut().scroll.floating_allocated_width = theme::BAR;
            egui::ScrollArea::vertical().id_salt("lib-tools").max_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
                if vis.is_empty() {
                    ui.label(RichText::new(tx.t("tl.noMatch")).color(MUTED));
                }
                if is_new {
                    entry_row(ui, &mut self.icons, true, None, Ico::None, "", &format!("+ {}", tx.t("tool.newTitle")), "", None);
                }
                let searching = !self.lib.search.trim().is_empty();
                let mut last_type = "";
                for tl in &vis {
                    let ty = text(tl, "type");
                    if grouped && ty != last_type {
                        last_type = ty;
                        let open = searching || !self.lib.closed.contains(ty);
                        let n = vis.iter().filter(|x| text(x, "type") == ty).count();
                        if group_head(ui, open, ty, n, tx).on_hover_text(tx.t("tl.groupTip")).clicked() {
                            act = Some(("group", ty.to_string()));
                        }
                    }
                    if grouped && !searching && self.lib.closed.contains(ty) {
                        continue;
                    }
                    let id = id_of(tl).to_string();
                    let n = number(&id);
                    let color = hex(libdata::TOOL_COLORS[(n.max(1) - 1) % libdata::TOOL_COLORS.len()]);
                    let is_def = def.as_deref() == Some(id.as_str());
                    let star_tip = tx.t(if is_def { "tl.isDefault" } else { "tl.makeDefault" });
                    let on = !is_new && sel.as_deref() == Some(id.as_str());
                    match tool_row(ui, &mut self.icons, on, is_def, color, n, tl, &libdata::tool_info(tl, tx), &star_tip) {
                        Row::Clicked => act = Some(("sel", id)),
                        Row::Star => act = Some(("def", id)),
                        Row::None => {}
                    }
                }
            });
        })
        .response
        .rect;
        self.lib.list_top = list_top;
        let Some((what, arg)) = act else { return used };
        match what {
            "new" => {
                let ty = if self.lib.filter == "all" { "endmill".to_string() } else { self.lib.filter.clone() };
                self.lib.draft = Some((Kind::Tools, String::new(), new_tool(&ty)));
                self.lib.last_auto = Some(String::new());
                self.lib.bad = None;
                self.lib.calc_res.clear();
            }
            "dup" => {
                if let (Some(s), Some(l)) = (sel.clone(), &mut self.lib.libs) {
                    if let Some(c) = l.duplicate(Kind::Tools, &s, &self.tx) {
                        self.lib.sel[0] = Some(c);
                        self.lib.draft = None;
                        self.lib.keep(Kind::Tools, &self.tx);
                    }
                }
            }
            "swap" => {
                if let (Some(s), Some(l)) = (sel.clone(), &mut self.lib.libs) {
                    l.swap(Kind::Tools, &s, &arg);
                    self.lib.keep(Kind::Tools, &self.tx);
                }
            }
            "filter" => {
                self.lib.filter = arg.clone();
                crate::rpanel::store_keys(self, &[(crate::remember::KEY_FILTER, arg.clone())]);
                // gewähltes Werkzeug passt nicht zum Filter: das erste passende zeigen
                if arg != "all" && !is_new && sel.as_ref().and_then(|s| tools.iter().find(|x| id_of(x) == s)).is_some_and(|x| text(x, "type") != arg) {
                    self.lib.sel[0] = pool.iter().find(|x| text(x, "type") == arg).map(|x| id_of(x).to_string());
                    self.lib.draft = None;
                }
                if is_new {
                    if let Some((_, _, d)) = &mut self.lib.draft {
                        if arg != "all" {
                            switch_type(d, &arg, true);
                        }
                    }
                }
            }
            "mat" => {
                // gewähltes Werkzeug ist für etwas anderes: das erste passende zeigen
                if arg != "all" && !is_new && sel.as_ref().and_then(|s| tools.iter().find(|x| id_of(x) == s)).is_some_and(|x| !toolmats::fits(x, &arg)) {
                    if let Some(x) = tools.iter().find(|x| toolmats::fits(x, &arg)) {
                        self.lib.sel[0] = Some(id_of(x).to_string());
                        self.lib.draft = None;
                    }
                }
                self.lib.mat_filter = Some(arg);
            }
            "cat" => self.lib.cat.show(&material),
            "suggest" => {
                if let Some(l) = &mut self.lib.libs {
                    let (n, open) = l.suggest_mats();
                    // ein gerade geändertes Werkzeug behält seine Änderungen und bekommt nur die neuen Haken
                    if let Some((Kind::Tools, id, d)) = &mut self.lib.draft {
                        if let Some(t) = l.tools.get(id).filter(|_| libdata::no_mats(d)) {
                            d["mats"] = json!(toolmats::clean(t.get("mats")));
                        }
                    }
                    self.lib.msg = Some((self.tx.tv("tl.mats.done", &[("n", n.to_string()), ("open", open.to_string())]), false));
                    self.lib.keep(Kind::Tools, &self.tx);
                }
            }
            "group" => {
                if !self.lib.closed.remove(&arg) {
                    self.lib.closed.insert(arg);
                }
                crate::rpanel::store_keys(self, &[(crate::remember::KEY_CLOSED, json!(self.lib.closed).to_string())]);
            }
            "sel" => {
                self.lib.sel[0] = Some(arg);
                self.lib.draft = None;
                self.lib.bad = None;
                self.lib.calc_res.clear();
            }
            "def" => {
                if let Some(l) = &mut self.lib.libs {
                    l.set_active(Kind::Tools, &arg);
                    self.lib.keep(Kind::Tools, &self.tx);
                }
            }
            _ => {}
        }
        used
    }

    /// Liste der Laser-Ebenen, Plasma-Schnitte und Drehmeißel; gibt die benutzte Fläche zurück
    fn plain_list(&mut self, ui: &mut egui::Ui, r: Rect, k: Kind) -> Rect {
        let ki = KINDS.iter().position(|x| *x == k).unwrap_or(0);
        let tx = &self.tx;
        let Some(l) = &self.lib.libs else { return Rect::from_min_size(r.min, egui::Vec2::ZERO) };
        let lib = l.lib(k).clone();
        let def = lib.active_id();
        let sel = self.lib.sel[ki].clone().filter(|s| lib.get(s).is_some()).or_else(|| if k == Kind::Lathe { lib.items.first().map(|x| id_of(x).to_string()) } else { def.clone() });
        let is_new = matches!(&self.lib.draft, Some((kk, id, _)) if *kk == k && id.is_empty());
        let pos = sel.as_deref().and_then(|s| lib.pos(s));
        let (pre, new_key) = match k {
            Kind::Laser => ("llib", "llib.new"),
            Kind::Plasma => ("plib", "plib.new"),
            _ => ("latlib", ""),
        };
        let mut act: Option<(&str, String)> = None;
        let list_h = self.lib.list_h;
        let mut list_top = 0.0;
        let used = ui
            .scope_builder(UiBuilder::new().max_rect(r), |ui| {
                if k == Kind::Lathe {
                    // je zwei gleich breite ＋-Knöpfe; die Gewindestähle heißen hier kurz wie ihre Bearbeitung
                    for pair in crate::latheset::TOOL_KINDS.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let w = ((ui.available_width() - 6.0) / 2.0).floor();
                            for t in pair {
                                let full = tx.t(&format!("lathe.type.{t}"));
                                let label = if t.starts_with("thread") { tx.t(&format!("lathe.op.{t}")) } else { full.clone() };
                                if theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(w, 26.0)), Some("plus"), &label, true).on_hover_text(full).clicked() {
                                    act = Some(("newLathe", t.to_string()));
                                }
                            }
                        });
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        // ＋ Neu (flex 1), dann ⧉ ▲ ▼
                        let nw = ui.available_width() - 3.0 * (34.0 + 6.0);
                        if theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(nw, 26.0)), Some("plus"), &tx.t(new_key), true).clicked() {
                            act = Some(("new", String::new()));
                        }
                        let can = !is_new && sel.is_some();
                        if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(34.0, 26.0)), Some("duplicate"), "", can).on_hover_text(tx.t(&format!("{pre}.dupTip"))).clicked() {
                            act = Some(("dup", String::new()));
                        }
                        let up = can && pos.is_some_and(|p| p > 0);
                        let down = can && pos.is_some_and(|p| p + 1 < lib.items.len());
                        if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(34.0, 26.0)), Some("arrowUp"), "", up).on_hover_text(tx.t(&format!("{pre}.upTip"))).clicked() {
                            act = Some(("shift", "-1".into()));
                        }
                        if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(34.0, 26.0)), Some("arrowDown"), "", down).on_hover_text(tx.t(&format!("{pre}.downTip"))).clicked() {
                            act = Some(("shift", "1".into()));
                        }
                    });
                }
                // Laser/Plasma: Material-Vorlagen (presets.rs der App); Drehbank: gängige Werkzeuge (Fenster)
                ui.add_space(4.0);
                let (label, tip) = match k {
                    Kind::Lathe => (tx.t("latlib.pre"), tx.t("latlib.preTip")),
                    Kind::Laser => (tx.t("llib.pre.button"), tx.t("llib.pre.tip")),
                    _ => (tx.t("llib.pre.button"), tx.t("ppre.tip")),
                };
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(r.width(), 26.0)), Some("clipboard"), &label, true).on_hover_text(tip).clicked() {
                    act = Some(("presets", String::new()));
                }
                ui.add_space(6.0);
                list_top = ui.cursor().min.y;
                // lange Liste: der Rollbalken bekommt eigenen Platz neben den Einträgen
                ui.spacing_mut().scroll.floating_allocated_width = theme::BAR;
                egui::ScrollArea::vertical().id_salt(("lib-list", ki)).max_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (i, x) in lib.items.iter().enumerate() {
                        let id = id_of(x).to_string();
                        let on = !is_new && sel.as_deref() == Some(id.as_str());
                        let row = match k {
                            Kind::Lathe => {
                                let name = if text(x, "name").is_empty() { tx.t(&format!("lathe.type.{}", text(x, "type"))) } else { text(x, "name").to_string() };
                                entry_row(ui, &mut self.icons, on, None, Ico::Text(&format!("T{}", js(num(x, "num")))), "", &name, &lathe_info(x, tx), None)
                            }
                            _ => {
                                let is_def = def.as_deref() == Some(id.as_str());
                                let tip = tx.t(&format!("{pre}.{}", if is_def { "isDefault" } else { "makeDefault" }));
                                let (info, ico, no) = if k == Kind::Laser {
                                    (laser_row_info(x, tx), Ico::Swatch(hex(text(x, "color")), text(x, "mode")), (i + 1).to_string())
                                } else {
                                    (plasma_row_info(x, tx), Ico::Swatch(hex(text(x, "color")), "line"), String::new())
                                };
                                entry_row(ui, &mut self.icons, on, Some(is_def), ico, &no, text(x, "name"), &info, Some(&tip))
                            }
                        };
                        match row {
                            Row::Clicked => act = Some(("sel", id)),
                            Row::Star => act = Some(("def", id)),
                            Row::None => {}
                        }
                    }
                    // neue Ebene / neuer Schnitt: Zeile am Ende (.tlp-newitem)
                    if is_new {
                        let title = tx.t(if k == Kind::Laser { "laser.newTitle" } else { "plasma.newTitle" });
                        entry_row(ui, &mut self.icons, true, None, Ico::None, "", &format!("+ {title}"), "", None);
                    }
                });
            })
            .response
            .rect;
        self.lib.list_top = list_top;
        let Some((what, arg)) = act else { return used };
        match what {
            "new" => {
                let d = if k == Kind::Laser {
                    json!({ "id": "", "name": "", "mode": "line", "power": 50, "speed": 1000, "passes": 1, "interval": 0.1, "angle": 0 })
                } else {
                    json!({ "id": "", "name": "", "speed": 1500, "kerf": 1.5, "pierceHeight": 3.8, "pierceDelay": 0.5, "cutHeight": 1.5, "leadIn": 3 })
                };
                let mut d = Libs::sanitize(k, &d).unwrap_or(d);
                d["name"] = json!("");
                if let Some(l) = &self.lib.libs {
                    let items = &l.lib(k).items;
                    let c = libdata::LAYER_COLORS.iter().find(|c| !items.iter().any(|x| text(x, "color") == **c)).copied().unwrap_or(libdata::LAYER_COLORS[0]);
                    d["color"] = json!(c);
                }
                self.lib.draft = Some((k, String::new(), d));
                self.lib.bad = None;
            }
            "newLathe" => {
                let presets = crate::lathepresets::presets();
                let p = presets.as_array().into_iter().flatten().find(|p| text(&p["tool"], "type") == arg).cloned().unwrap_or(Value::Null);
                let mut o = if p["tool"].is_object() { p["tool"].clone() } else { json!({ "type": arg }) };
                o["name"] = json!(self.tx.t(&format!("lathe.type.{arg}")));
                self.lathe_add(&o);
            }
            "presets" if k == Kind::Lathe => self.lib.lathe_pre = Some(BTreeSet::new()),
            "presets" => {
                if let (Some(own), Some(st)) = (&self.lib.own, &self.lib.st) {
                    self.lib.presets.show(k, own, st);
                }
            }
            "dup" => {
                if let (Some(s), Some(l)) = (sel.clone(), &mut self.lib.libs) {
                    if let Some(c) = l.duplicate(k, &s, &self.tx) {
                        self.lib.sel[ki] = Some(c);
                        self.lib.draft = None;
                        self.lib.keep(k, &self.tx);
                    }
                }
            }
            "shift" => {
                if let (Some(s), Some(l)) = (sel.clone(), &mut self.lib.libs) {
                    l.shift(k, &s, arg.parse().unwrap_or(0));
                    self.lib.keep(k, &self.tx);
                }
            }
            "sel" => {
                self.lib.sel[ki] = Some(arg);
                self.lib.draft = None;
                self.lib.bad = None;
            }
            "def" => {
                if let Some(l) = &mut self.lib.libs {
                    l.set_active(k, &arg);
                    self.lib.keep(k, &self.tx);
                }
            }
            _ => {}
        }
        used
    }

    /// Drehmeißel ans Ende der Liste und auswählen
    fn lathe_add(&mut self, o: &Value) {
        let ki = KINDS.iter().position(|x| *x == Kind::Lathe).unwrap_or(0);
        if let Some(l) = &mut self.lib.libs {
            self.lib.sel[ki] = l.add(Kind::Lathe, o);
            self.lib.draft = None;
            self.lib.keep(Kind::Lathe, &self.tx);
        }
    }

    /// Fenster „Gängige Fräser“; ein neuer Fräser wird gewählt, gespeichert und bleibt in der Liste zu sehen
    fn mill_catalog(&mut self, ctx: &egui::Context) {
        let Some(libs) = &mut self.lib.libs else { return };
        let Some(id) = self.lib.cat.window(ctx, libs, &mut self.icons, &self.tx) else { return };
        let ty = libs.tools.get(&id).map(|t| text(t, "type").to_string()).unwrap_or_default();
        if self.lib.filter != ty {
            self.lib.filter = "all".into();
        }
        self.lib.mat_filter = Some(self.lib.cat.group().to_string());
        self.lib.sel[0] = Some(id);
        self.lib.draft = None;
        self.lib.bad = None;
        self.lib.keep(Kind::Tools, &self.tx);
    }

    /// Fenster „Gängige Werkzeuge“ (open_lathe_presets in lathelib.rs): je Gruppe Knöpfe „+ Name“, übernommene zeigen ✓
    /// und gehen nicht ein zweites Mal
    fn lathe_presets(&mut self, ctx: &egui::Context) {
        let Some(done) = self.lib.lathe_pre.clone() else { return };
        let presets = crate::lathepresets::presets();
        let list: Vec<Value> = presets.as_array().cloned().unwrap_or_default();
        let mut groups: Vec<String> = Vec::new();
        for p in &list {
            let g = text(p, "group").to_string();
            if !groups.contains(&g) {
                groups.push(g);
            }
        }
        let tx = &self.tx;
        let (mut add, mut close) = (None, false);
        let icons = &mut self.icons;
        let resp = crate::theme::modal("lib-lathe-pre").show(ctx, |ui| {
            let w = (ctx.content_rect().width() - 32.0).min(720.0) - 36.0;
            ui.set_width(w);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                icons.paint(ui.ctx(), ui.painter(), "clipboard", r, TEXT);
                ui.label(RichText::new(tx.t("latlib.pre")).font(theme::font(13.0, W::Bold)).color(TEXT));
            });
            small_note(ui, &tx.t("latlib.preHint"), MUTED);
            egui::ScrollArea::vertical().max_height(ctx.content_rect().height() - 180.0).show(ui, |ui| {
                for g in &groups {
                    ui.add_space(6.0);
                    ui.label(RichText::new(tx.t(&format!("latlib.g.{g}"))).font(theme::font(9.4, W::Bold)).color(MUTED));
                    // Raster: Spalten ab 200 breit, 5 Abstand
                    let cols = ((w + 5.0) / 205.0).floor().max(1.0) as usize;
                    let cw = (w - 5.0 * (cols as f32 - 1.0)) / cols as f32;
                    let items: Vec<(usize, &Value)> = list.iter().enumerate().filter(|(_, p)| text(p, "group") == g).collect();
                    for row in items.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            for (i, p) in row {
                                let got = done.contains(i);
                                let label = format!("{} {}", if got { "✓" } else { "+" }, text(p, "name"));
                                let resp = ui.add_enabled_ui(!got, |ui| ui.add_sized([cw, 26.0], egui::Button::new(RichText::new(label).font(theme::font(9.9, W::Regular))).corner_radius(8))).inner;
                                if resp.clicked() {
                                    add = Some(*i);
                                }
                            }
                        });
                    }
                }
            });
            close = crate::pagelook::footer(ui, &tx.t("dlg.close"), "", false, |_| {}).0;
        });
        if resp.should_close() {
            close = true;
        }
        if let Some(i) = add {
            let p = list[i].clone();
            let mut o = if p["tool"].is_object() { p["tool"].clone() } else { json!({}) };
            o["name"] = p["name"].clone();
            self.lathe_add(&o);
            if let Some(d) = &mut self.lib.lathe_pre {
                d.insert(i);
            }
        }
        if close {
            self.lib.lathe_pre = None;
        }
    }

    // ------------------------------------------------------------------ Editor und Einstellungen

    fn lib_editor(&mut self, ui: &mut egui::Ui, r: Rect, k: Kind) {
        let ki = KINDS.iter().position(|x| *x == k).unwrap_or(0);
        let Some(l) = &self.lib.libs else { return };
        let lib = l.lib(k);
        // Entwurf zum gewählten Eintrag (neu angelegt, wenn die Wahl wechselt)
        let sel = self.lib.sel[ki].clone().filter(|s| lib.get(s).is_some()).or_else(|| if k == Kind::Lathe { lib.items.first().map(|x| id_of(x).to_string()) } else { lib.active_id() });
        let fits = matches!(&self.lib.draft, Some((kk, id, _)) if *kk == k && (id.is_empty() || Some(id) == sel.as_ref()));
        if !fits {
            self.lib.draft = sel.as_ref().and_then(|s| lib.get(s)).map(|x| (k, id_of(x).to_string(), x.clone()));
            self.lib.bad = None;
            if k == Kind::Tools {
                let auto = self.lib.draft.as_ref().map(|d| libdata::auto_name(&d.2, &self.tx));
                self.lib.last_auto = self.lib.draft.as_ref().and_then(|d| (Some(text(&d.2, "name").to_string()) == auto).then(|| text(&d.2, "name").to_string()));
            }
        }
        let mut act: Option<&str> = None;
        let tx = &self.tx;
        let (lib, icons) = (&mut self.lib, &mut self.icons);
        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            egui::ScrollArea::vertical().id_salt(("lib-edit", ki)).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(r.width() - 14.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                let libs = lib.libs.as_ref();
                let st_for_lathe = lib.st.as_ref().filter(|_| k == Kind::Lathe);
                if let Some((_, id, d)) = &mut lib.draft {
                    let is_new = id.is_empty();
                    let can_del = !is_new && libs.is_some_and(|l| l.lib(k).items.len() > 1);
                    // Kopf (.tlp-edit-head h3): Symbol, Farbfeld und gespeicherter Name
                    let saved = libs.and_then(|l| l.lib(k).get(id)).cloned();
                    match k {
                        Kind::Laser | Kind::Plasma => {
                            let icon = if k == Kind::Laser { "laser" } else { "flame" };
                            match &saved {
                                Some(x) => {
                                    let mode = if k == Kind::Laser { text(x, "mode") } else { "line" };
                                    edit_head(ui, icons, icon, Some((hex(text(x, "color")), mode)), text(x, "name"));
                                }
                                None => edit_head(ui, icons, icon, None, &tx.t(if k == Kind::Laser { "laser.newTitle" } else { "plasma.newTitle" })),
                            }
                        }
                        Kind::Lathe => {
                            let x = saved.as_ref().unwrap_or(d);
                            edit_head(ui, icons, "screw", None, &format!("T{} {}", js(num(x, "num")), text(x, "name")));
                        }
                        Kind::Tools => {}
                    }
                    match k {
                        Kind::Tools => tool_form(ui, d, is_new, &mut lib.last_auto, &mut lib.calc_res, libs, tx, &mut act),
                        Kind::Laser => laser_form(ui, icons, d, tx),
                        Kind::Plasma => plasma_form(ui, d, tx),
                        Kind::Lathe => lathe_form(ui, d, st_for_lathe, tx),
                    }
                    let hint = match k {
                        Kind::Laser => Some("laser.dlgHint"),
                        Kind::Plasma => Some("plasma.dlgHint"),
                        Kind::Lathe => Some("latlib.hint"),
                        Kind::Tools => None,
                    };
                    if let Some(h) = hint {
                        small_note(ui, &tx.t(h), MUTED);
                    }
                    if let Some(b) = lib.bad {
                        ui.label(RichText::new(format!("⚠ {}", tx.t(bad_label(b)))).color(DANGER));
                    }
                    // .dlg-buttons: 🗑 schmal, Abbrechen bzw. Kopie (flex 1), Speichern (flex 2) über die ganze Breite
                    let del_tip = match k {
                        Kind::Tools => "tool.deleteTip",
                        Kind::Laser => "llib.deleteTip",
                        Kind::Plasma => "plib.deleteTip",
                        Kind::Lathe => "lathe.remove",
                    };
                    let mid: Option<(&str, Option<&str>, String)> = if is_new {
                        Some(("cancel", None, tx.t("dlg.cancel")))
                    } else if k == Kind::Lathe {
                        Some(("dup", Some("duplicate"), tx.t("latlib.dup")))
                    } else {
                        None
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let fixed = if can_del { 40.0 + 8.0 } else { 0.0 };
                        let flex = if mid.is_some() { 3.0 } else { 2.0 };
                        let unit = ((ui.available_width() - fixed - if mid.is_some() { 8.0 } else { 0.0 }) / flex).max(40.0);
                        if can_del {
                            // 🗑 der App als Strichzeichnung (die Schrift hat das Zeichen nicht)
                            let b = theme::text_button(ui, icons, Btn::Danger, Slot::Flow(vec2(40.0, 30.0)), None, "", true).on_hover_text(tx.t(del_tip));
                            icons.paint_own(ui.ctx(), ui.painter(), "trash", TRASH, 1.7, Rect::from_center_size(b.rect.center(), egui::Vec2::splat(15.0)), DANGER);
                            if b.clicked() {
                                act = Some("del");
                            }
                        }
                        if let Some((a, icon, label)) = &mid {
                            if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(unit, 30.0)), *icon, label, true).clicked() {
                                act = Some(a);
                            }
                        }
                        let label = format!("✓ {}", tx.t(if is_new { "tool.create" } else { "tool.save" }));
                        if theme::text_button(ui, icons, Btn::Primary, Slot::Flow(vec2(unit * 2.0, 30.0)), None, &label, true).clicked() {
                            act = Some("save");
                        }
                    });
                }
            });
        });
        self.lib_act(k, act);
    }

    /// Kasten „Einstellungen“ links unter der Liste (.tlp-settings: Fläche, Rand, Rundung 8, Innenabstand 10/12);
    /// gibt die Höhe zurück
    fn lib_side_settings(&mut self, ui: &mut egui::Ui, r: Rect, k: Kind) -> f32 {
        let mut act: Option<&str> = None;
        let tx = &self.tx;
        let (lib, icons) = (&mut self.lib, &mut self.icons);
        let h = ui
            .scope_builder(UiBuilder::new().max_rect(r), |ui| {
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 6.0;
                        lib_settings(lib, icons, tx, ui, k, &mut act);
                    })
                    .response
                    .rect
                    .height()
            })
            .inner;
        if act == Some("fold") {
            self.lib.set_closed = !self.lib.set_closed;
            crate::rpanel::store_keys(self, &[(crate::remember::KEY_SET, if self.lib.set_closed { "1" } else { "" }.to_string())]);
            return h;
        }
        self.lib_act(k, act);
        h
    }

    fn lib_act(&mut self, k: Kind, act: Option<&str>) {
        let ki = KINDS.iter().position(|x| *x == k).unwrap_or(0);
        let Some(a) = act else { return };
        match a {
            "cancel" => self.lib.draft = None,
            "del" => {
                if let Some((_, id, d)) = &self.lib.draft {
                    let key = if k == Kind::Tools { "tool.confirmDelete" } else { "laser.confirmDelete" };
                    self.lib.ask_del = Some((k, id.clone(), self.tx.tv(key, &[("name", text(d, "name").to_string())])));
                }
            }
            "dup" => {
                if let (Some((_, id, _)), Some(l)) = (&self.lib.draft, &mut self.lib.libs) {
                    if let Some(c) = l.duplicate(k, &id.clone(), &self.tx) {
                        self.lib.sel[ki] = Some(c);
                        self.lib.draft = None;
                        self.lib.keep(k, &self.tx);
                    }
                }
            }
            "save" => self.lib_save(k),
            "all" => self.lib.ask_all = true,
            "settings" => self.lib.keep(k, &self.tx),
            "matdb" => crate::matdbwin::open(),
            _ => {}
        }
    }

    fn lib_save(&mut self, k: Kind) {
        let ki = KINDS.iter().position(|x| *x == k).unwrap_or(0);
        let Some((_, id, d)) = self.lib.draft.clone() else { return };
        let mut d = d;
        // Werkstoff des Rechners und Text des gemessenen Ø gehören nicht zum Werkzeug
        let real_given = !text(&d, "_real").trim().is_empty();
        strip_ui(&mut d);
        if k == Kind::Tools {
            let name = text(&d, "name").trim().to_string();
            d["name"] = json!(name);
            if let Some(b) = bad_tool_field(&d) {
                // falscher Verschleiß aus dem gemessenen Ø: dieses Feld nennen (bad_field in toolh.rs)
                self.lib.bad = Some(if b == "wear" && real_given { "real" } else { b });
                return;
            }
        } else if k != Kind::Lathe && text(&d, "name").trim().is_empty() {
            self.lib.bad = Some("name");
            return;
        }
        // Laser: Geschwindigkeit muss über 0 sein (ok in laserlib.rs)
        if k == Kind::Laser && !(num(&d, "speed") > 0.0) {
            self.lib.bad = Some("speed");
            return;
        }
        self.lib.bad = None;
        let Some(l) = &mut self.lib.libs else { return };
        if id.is_empty() {
            if let Some(m) = d.as_object_mut() {
                m.remove("id");
            }
            if let Some(n) = l.add(k, &d) {
                self.lib.sel[ki] = Some(n);
                // Filter folgt der Art, damit das Werkzeug sichtbar bleibt
                if k == Kind::Tools && self.lib.filter != "all" && text(&d, "type") != self.lib.filter {
                    self.lib.filter = text(&d, "type").to_string();
                }
            }
        } else {
            if let Some(m) = d.as_object_mut() {
                m.remove("updated");
                m.remove("device");
            }
            l.update(k, &id, &d);
            if k == Kind::Tools && self.lib.filter != "all" && text(&d, "type") != self.lib.filter {
                self.lib.filter = text(&d, "type").to_string();
            }
        }
        self.lib.draft = None;
        self.lib.keep(k, &self.tx);
    }

}

/// Überschrift des Einstellungs-Kastens (.tlp-settings h4: 0,85 rem fett, ⚙ davor)
/// Überschrift, die den Kasten auf- und zuklappt (Dreieck rechts)
fn h4_fold(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, text: &str, closed: bool) -> egui::Response {
    let r = h4(ui, icons, text);
    let resp = ui.interact(r, ui.scope_id().with("h4-fold"), Sense::click());
    let col = if resp.hovered() { TEXT } else { MUTED };
    ui.painter().text(pos2(r.max.x - 4.0, r.center().y), egui::Align2::RIGHT_CENTER, if closed { "▸" } else { "▾" }, theme::font(15.0, W::Semi), col);
    resp
}
fn h4(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, text: &str) -> Rect {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
    icons.paint(ui.ctx(), ui.painter(), "sliders", Rect::from_center_size(pos2(r.min.x + 6.0, r.center().y), egui::Vec2::splat(12.0)), TEXT);
    ui.painter().text(pos2(r.min.x + 17.0, r.center().y), egui::Align2::LEFT_CENTER, text, theme::font(11.05, W::Bold), TEXT);
    r
}

/// Einstellungen der Bibliothek (Kasten links unter der Liste)
fn lib_settings(lib: &mut LibTab, icons: &mut crate::icons::Icons, tx: &Texts, ui: &mut egui::Ui, k: Kind, act: &mut Option<&str>) {
    let Some(l) = &mut lib.libs else { return };
    let mats: Vec<(String, String)> = l.materials.iter().map(|m| (text(m, "id").to_string(), l.material_name(text(m, "id"), tx))).collect();
    match k {
        Kind::Tools => {
            let closed = lib.set_closed;
            if h4_fold(ui, icons, &tx.t("tl.settings"), closed).on_hover_text(tx.t("tl.set.foldTip")).clicked() {
                *act = Some("fold");
            }
            let mut s = l.tools.settings.clone();
            let mut changed = false;
            if !closed {
                changed |= num_row(ui, &tx.t("tl.set.maxRpm"), &tx.t("tl.set.maxRpmTip"), &mut s, "maxRpm", &tx.t("unit.rpm"), 500.0);
                changed |= num_row(ui, &tx.t("tl.set.minRpm"), &tx.t("tl.set.minRpmTip"), &mut s, "minRpm", &tx.t("unit.rpm"), 500.0);
                changed |= num_row(ui, &tx.t("tl.set.maxFeed"), &tx.t("tl.set.maxFeedTip"), &mut s, "maxFeed", "mm/min", 50.0);
                changed |= num_row(ui, &tx.t("tl.set.spindle"), &tx.t("tl.set.spindleTip"), &mut s, "spindleW", "W", 50.0);
                let rig = libdata::RIGIDITIES.iter().map(|r| (r.to_string(), tx.t(&format!("tl.rigid.{r}")))).collect();
                changed |= combo_row(ui, "lib-tset-rigid", &tx.t("tl.set.rigid"), &tx.t("tl.set.rigidTip"), &mut s, "rigid", rig);
                let rt = libdata::ROUTER_MODELS.iter().map(|r| (r.to_string(), tx.t(&format!("tl.router.{r}")))).collect();
                changed |= combo_row(ui, "lib-tset-router", &tx.t("tl.set.router"), &tx.t("tl.set.routerTip"), &mut s, "router", rt);
                if text(&s, "router") == "own" {
                    let mut dl = text(&s, "dial").to_string();
                    if te_row(ui, &tx.t("tl.set.dial"), &tx.t("tl.set.dialTip"), 150.0, |ui| ui.add(crate::theme::line(&mut dl).hint_text("10000, 12000, 17000 …").desired_width(150.0)).changed()) {
                        s["dial"] = json!(dl);
                        changed = true;
                    }
                }
            }
            // Material mit 📚 daneben (Material-Datenbank)
            let mut m = text(&s, "material").to_string();
            let shown = mats.iter().find(|x| x.0 == m).map(|x| x.1.clone()).unwrap_or_else(|| m.clone());
            te_row(ui, &tx.t("tl.set.material"), "", 150.0 + 32.0, |ui| {
                crate::controls::combo("lib-tset-mat").selected_text(shown).width(150.0).show_ui(ui, |ui| {
                    for (id, name) in &mats {
                        ui.selectable_value(&mut m, id.clone(), name);
                    }
                });
                if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(28.0, 24.0)), Some("books"), "", true).on_hover_text(tx.t("matdb.btnTip")).clicked() {
                    *act = Some("matdb");
                }
            });
            if m != text(&s, "material") {
                s["material"] = json!(m);
                // der Filter der Liste folgt wieder dem Material
                lib.mat_filter = None;
                changed = true;
            }
            if changed {
                l.set_settings(Kind::Tools, &s);
                *act = Some("settings");
            }
            if closed {
                return;
            }
            let n = l.tools.items.len();
            if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(ui.available_width(), 28.0)), Some("calc"), &tx.t("tl.set.all"), n > 0).on_hover_text(tx.t("tl.set.allTip")).clicked() {
                *act = Some("all");
            }
            small_note(ui, &tx.t("tl.set.hint"), MUTED);
        }
        Kind::Laser => {
            h4(ui, icons, &tx.t("laser.settings"));
            let mut s = l.laser.settings.clone();
            let mut changed = false;
            changed |= num_row_in(ui, &tx.t("laser.sMax"), &tx.t("laser.sMaxTip"), &mut s, "sMax", "S", 1.0, Some((1.0, f64::INFINITY)));
            changed |= check_row(ui, &tx.t("laser.dynamic"), &tx.t("laser.dynamicTip"), &mut s, "dynamic");
            // Ecken-Leistung nur ohne M4 (mit M4 regelt das Board selbst)
            if s["dynamic"] != true {
                changed |= check_row(ui, &tx.t("laser.corner"), &tx.t("laser.cornerTip"), &mut s, "cornerPower");
                if s["cornerPower"] == true {
                    changed |= num_row_in(ui, &tx.t("laser.cornerAccel"), &tx.t("laser.cornerAccelTip"), &mut s, "cornerAccel", "mm/s²", 100.0, Some((50.0, f64::INFINITY)));
                    changed |= num_row_in(ui, &tx.t("laser.cornerMin"), &tx.t("laser.cornerMinTip"), &mut s, "cornerMin", "%", 5.0, Some((0.0, 100.0)));
                }
            }
            changed |= num_row_in(ui, &tx.t("laser.kerf"), &tx.t("laser.kerfTip"), &mut s, "kerf", "mm", 0.01, Some((0.0, 2.0)));
            // Versatz hin/zurück: „Geschwindigkeit:mm, …“
            let shown = lib.scan_text.get_or_insert_with(|| s["scanOffsets"].as_array().map(|a| a.iter().map(|p| format!("{}:{}", js(num(p, "speed")), js(num(p, "mm")))).collect::<Vec<_>>().join(", ")).unwrap_or_default());
            let lost = te_row(ui, &tx.t("laser.scan"), &tx.t("laser.scanTip"), 130.0, |ui| ui.add(crate::theme::line(shown).desired_width(130.0).hint_text("1000:0.05, 3000:0.1")).lost_focus());
            if lost {
                let parsed: Value = serde_json::from_value::<crate::layercuts::Job>(json!({ "op": "scanParse", "text": shown.clone() })).map(|j| crate::layercuts::run(&j)).unwrap_or(json!([]));
                s["scanOffsets"] = parsed;
                changed = true;
                lib.scan_text = None;
            }
            small_note(ui, &tx.t("llib.orderHint"), MUTED);
            if changed {
                l.set_settings(Kind::Laser, &s);
                *act = Some("settings");
            }
        }
        Kind::Plasma => {
            h4(ui, icons, &tx.t("plasma.settings"));
            let mut s = l.plasma.settings.clone();
            let mut changed = false;
            changed |= check_row(ui, &tx.t("plasma.useZ"), &tx.t("plasma.useZTip"), &mut s, "useZ");
            let use_z = s["useZ"] == true;
            ui.add_enabled_ui(use_z, |ui| {
                changed |= num_row_in(ui, &tx.t("plasma.safeZ"), "", &mut s, "safeZ", "mm", 1.0, Some((0.0, f64::INFINITY)));
            });
            changed |= num_row_in(ui, &tx.t("plasma.overcut"), &tx.t("plasma.overcutTip"), &mut s, "overcut", "mm", 0.5, Some((0.0, f64::INFINITY)));
            small_note(ui, &tx.t("plib.settingsHint"), MUTED);
            if changed {
                l.set_settings(Kind::Plasma, &s);
                *act = Some("settings");
            }
        }
        Kind::Lathe => {}
    }
}

impl App {
    // ------------------------------------------------------------------ Fragen

    fn lib_dialogs(&mut self, ctx: &egui::Context, k: Kind) {
        let tx = &self.tx;
        // Löschen?
        if let Some((kk, id, msg)) = self.lib.ask_del.clone() {
            let mut close = false;
            crate::theme::modal("lib-del").show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.add(egui::Label::new(msg).wrap());
                let (no, yes) = crate::pagelook::footer_tone(ui, &tx.t("dlg.cancel"), &tx.t(if kk == Kind::Lathe { "lathe.remove" } else { "tool.deleteTip" }), crate::pagelook::Tone::Danger, true, |_| {});
                if let Some(l) = self.lib.libs.as_mut().filter(|_| yes) {
                    if l.remove(kk, &id) {
                        let ki = KINDS.iter().position(|x| *x == kk).unwrap_or(0);
                        self.lib.sel[ki] = None;
                        self.lib.draft = None;
                        self.lib.keep(kk, tx);
                    }
                }
                close = no || yes;
            });
            if close {
                self.lib.ask_del = None;
            }
        }
        // Alle Werkzeuge neu rechnen?
        if self.lib.ask_all {
            let mut close = false;
            let mat = self.lib.libs.as_ref().map(|l| text(&l.tools.settings, "material").to_string()).unwrap_or_default();
            // für ein anderes Material angehakt: bleiben, wie sie sind (recalc_all)
            let (n, skip) = self.lib.libs.as_ref().map_or((0, 0), |l| {
                let skip = l.tools.items.iter().filter(|t| toolmats::wrong_for(t, &mat)).count();
                (l.tools.items.len() - skip, skip)
            });
            let name = self.lib.libs.as_ref().map(|l| l.material_name(&mat, tx)).unwrap_or_default();
            crate::theme::modal("lib-all").show(ctx, |ui| {
                ui.set_max_width(400.0);
                ui.add(egui::Label::new(tx.tv("tl.set.allConfirm", &[("mat", name.clone()), ("n", n.to_string())])).wrap());
                if skip > 0 {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(tx.tv("tl.set.allSkip", &[("n", skip.to_string())])).color(MUTED)).wrap());
                }
                let (no, yes) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("tl.set.all"), true, |_| {});
                if let Some(l) = self.lib.libs.as_mut().filter(|_| yes) {
                    l.recalc_all(&mat);
                    self.lib.draft = None;
                    self.lib.keep(Kind::Tools, tx);
                }
                close = no || yes;
            });
            if close {
                self.lib.ask_all = false;
            }
        }
        // Einlesen: hinzufügen oder ersetzen?
        if let Some((f, kinds)) = self.lib.ask_import.clone() {
            let mut close = false;
            let mut choice: Option<bool> = None;
            let in_file = tx.tv("lib.io.inFile", &[("what", Libs::counts_text(&Libs::counts(&f.data), &kinds, tx))]);
            let now = self.lib.libs.as_ref().map(|l| KINDS.map(|x| l.lib(x).items.len())).unwrap_or_default();
            let replace_desc = tx.tv("lib.io.replaceDesc", &[("what", Libs::counts_text(&now, &kinds, tx))]);
            let asking_replace = self.lib.ask_replace;
            crate::theme::modal("lib-import").show(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label(RichText::new(tx.t("lib.io.askTitle")).font(theme::font(13.0, W::Bold)));
                ui.add_space(4.0);
                ui.add(egui::Label::new(in_file.clone()).wrap());
                for kk in ["app", "created"] {
                    if let Some(s) = f.data.get(kk).and_then(Value::as_str) {
                        ui.label(RichText::new(s).color(DIM).font(theme::font(9.4, W::Regular)));
                    }
                }
                if let Some(n) = f.vectric {
                    ui.add_space(4.0);
                    let more = if n > 0 { format!(" {}", tx.tv("lib.io.vectricSkipped", &[("n", n.to_string())])) } else { String::new() };
                    ui.add(egui::Label::new(RichText::new(format!("{}{more}", tx.t("lib.io.vectricCheck"))).color(WARNING).font(theme::font(9.8, W::Regular))).wrap());
                }
                ui.add_space(8.0);
                if asking_replace {
                    ui.add(egui::Label::new(RichText::new(tx.t("lib.io.replaceConfirm")).color(WARNING)).wrap());
                    let (no, yes) = crate::pagelook::footer_tone(ui, &tx.t("dlg.cancel"), &tx.t("lib.io.replace"), crate::pagelook::Tone::Danger, true, |_| {});
                    close |= no;
                    if yes {
                        choice = Some(true);
                    }
                } else {
                    if ui.button(tx.t("lib.io.add")).clicked() {
                        choice = Some(false);
                    }
                    ui.add(egui::Label::new(RichText::new(tx.t("lib.io.addDesc")).color(MUTED).font(theme::font(9.4, W::Regular))).wrap());
                    ui.add_space(4.0);
                    if ui.button(tx.t("lib.io.replace")).clicked() {
                        self.lib.ask_replace = true;
                    }
                    ui.add(egui::Label::new(RichText::new(replace_desc.clone()).color(MUTED).font(theme::font(9.4, W::Regular))).wrap());
                    close |= crate::pagelook::footer(ui, &tx.t("dlg.cancel"), "", false, |_| {}).0;
                }
            });
            if let Some(replace) = choice {
                if let Some(l) = &mut self.lib.libs {
                    let r = l.apply_file(&f.data, &kinds, replace);
                    let done = Libs::counts_text(&r, &kinds, tx);
                    self.lib.msg = Some((if done.is_empty() { tx.t("lib.io.allKnown") } else { tx.tv(if replace { "lib.io.replaced" } else { "lib.io.added" }, &[("what", done)]) }, false));
                    for kk in &kinds {
                        self.lib.keep(*kk, tx);
                    }
                    self.lib.draft = None;
                    self.lib.scan_text = None;
                }
                close = true;
            }
            if close {
                self.lib.ask_import = None;
                self.lib.ask_replace = false;
            }
        }
        let _ = k;
    }
}

/// Drehmeißel: „Drehmeißel · rechts · κ 95° ε 80° R 0.4“ (info in latlibh.rs)
fn lathe_info(x: &Value, tx: &Texts) -> String {
    let ty = text(x, "type");
    let f = |k: &str| libdata::fmt(num(x, k));
    let second = match ty {
        "turn" => format!("{} · κ {}° ε {}° R {}", tx.t(&format!("lathe.hand.{}", text(x, "hand"))), f("kappa"), f("eps"), f("nose")),
        "groove" => format!("{} mm", f("width")),
        "bore" => format!("Ø {} mm · {} mm · R {}", f("dia"), f("reach"), f("nose")),
        "thread" => format!("60° · {} – {} mm", f("pMin"), f("pMax")),
        "threadIn" => format!("60° · {} – {} mm · Ø {} mm", f("pMin"), f("pMax"), f("dia")),
        _ => format!("Ø {} mm", f("dia")),
    };
    format!("{} · {second}", tx.t(&format!("lathe.type.{ty}")))
}

/// Material-Teil der Infozeile: „3 mm Pappel“ (fmtLenShort(Dicke, 2) + Einheit, Material)
fn mat_part(x: &Value) -> Vec<String> {
    let mut parts = Vec::new();
    let th = num(x, "thickness");
    if th > 0.0 {
        parts.push(format!("{} mm", js(crate::matdbwin::parse_float(&crate::jsmath::to_fixed(th, 2)))));
    }
    let m = text(x, "material");
    if !m.is_empty() {
        parts.push(m.to_string());
    }
    parts
}
/// Infozeile einer Laser-Ebene (info_line in llibh.rs): „Linie · 100 % · 300 mm/min · 3 mm Pappel“
fn laser_row_info(x: &Value, tx: &Texts) -> String {
    let info = libdata::layer_info(x, tx);
    let mat = mat_part(x).join(" ");
    if mat.is_empty() {
        info
    } else {
        format!("{info} · {mat}")
    }
}
/// Infozeile eines Plasma-Schnitts (info_line in plibh.rs): „3 mm Baustahl 40 A · …“
fn plasma_row_info(x: &Value, tx: &Texts) -> String {
    let mut parts = mat_part(x);
    let amps = num(x, "amps");
    if amps > 0.0 {
        parts.push(format!("{} A", libdata::fmt(amps)));
    }
    let info = libdata::cut_info(x, tx);
    let mat = parts.join(" ");
    if mat.is_empty() {
        info
    } else {
        format!("{mat} · {info}")
    }
}

enum Row {
    None,
    Clicked,
    Star,
}

/// Bild links in einer Zeile (.tlp-ico, 22 breit)
enum Ico<'a> {
    /// Farbfeld mit Zeichen der Art (.llp-swatch)
    Swatch(Color32, &'a str),
    /// fetter Text („T1“ der Drehmeißel)
    Text(&'a str),
    None,
}

/// Eine Zeile der Liste (.tlp-item: Rand, Rundung 8, Fläche bg-panel, gewählt Akzent-Rand doppelt): Bild, Nummer fett
/// gedämpft + Name (0,82 rem), darunter die Info (0,7 rem, gedämpft), rechts der Stern für den Standard
#[allow(clippy::too_many_arguments)]
fn entry_row(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, on: bool, star: Option<bool>, ico: Ico, no: &str, name: &str, info: &str, star_tip: Option<&str>) -> Row {
    let w = ui.available_width();
    let h = if info.is_empty() { 30.0 } else { 40.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 8, BG_PANEL);
    let (edge, ew) = if on { (ACCENT, 2.0) } else if resp.hovered() { (MUTED, 1.0) } else { (BORDER, 1.0) };
    p.rect_stroke(r, 8, Stroke::new(ew, edge), StrokeKind::Inside);
    let mut x0 = r.min.x + 9.0;
    match ico {
        Ico::Swatch(c, mode) => {
            swatch(p, Rect::from_min_size(pos2(x0, r.center().y - 10.0), vec2(20.0, 20.0)), c, mode);
            x0 += 22.0 + 8.0;
        }
        Ico::Text(t) => {
            let tw = p.text(pos2(x0, r.center().y), egui::Align2::LEFT_CENTER, t, theme::font(10.66, W::Bold), TEXT).width();
            x0 += tw.max(22.0) + 8.0;
        }
        Ico::None => {}
    }
    let tw = (r.max.x - x0 - if star.is_some() { 30.0 } else { 8.0 }).max(20.0);
    // eine Zeile je Text: lange Namen gekürzt (…), ganzer Name als Hinweis
    let nf = theme::font(10.66, W::Regular);
    let ny = if info.is_empty() { r.center().y } else { r.min.y + 13.5 };
    let mut nx = x0;
    if !no.is_empty() {
        nx += p.text(pos2(nx, ny), egui::Align2::LEFT_CENTER, no, theme::font(10.66, W::Bold), MUTED).width() + 2.0;
        nx += p.layout_no_wrap(" ".into(), nf.clone(), TEXT).size().x;
    }
    p.text(pos2(nx, ny), egui::Align2::LEFT_CENTER, clip(name, tw - (nx - x0), ui, &nf), nf.clone(), TEXT);
    if !info.is_empty() {
        p.text(pos2(x0, r.min.y + 28.0), egui::Align2::LEFT_CENTER, clip(info, tw, ui, &theme::font(9.1, W::Regular)), theme::font(9.1, W::Regular), MUTED);
    }
    let resp = resp.on_hover_text(name);
    let mut out = if resp.clicked() { Row::Clicked } else { Row::None };
    if let Some(is_def) = star {
        let sr = Rect::from_min_size(pos2(r.max.x - 26.0, r.center().y - 11.0), vec2(22.0, 22.0));
        let sresp = ui.interact(sr, ui.scope_id().with(("star", name, info)), Sense::click());
        let col = if is_def { WARNING } else if sresp.hovered() { TEXT } else { MUTED };
        icons.paint(ui.ctx(), ui.painter(), "star", sr.shrink(3.0), col);
        let sresp = match star_tip {
            Some(t) => sresp.on_hover_text(t),
            None => sresp,
        };
        if sresp.clicked() {
            out = Row::Star;
        }
    }
    out
}
/// Kleines Foto einer Art (icon10 in toolh.rs: 10 × 20, typische Maße der Art)
fn type_icon(p: &egui::Painter, at: egui::Pos2, ty: &str) {
    let geo = crate::toolpic::side(&type_geom(ty, &Libs::type_defaults()), 10.0, 20.0, false, "");
    crate::toolpic::paint_side(p, at, &geo, None, TEXT, MUTED);
}

/// Filter-Knopf (.tlp-chip): Rundung ganz, Innenabstand 3 × 8, Foto der Art, Name, Zahl (75 % deckend); an = Akzent-Fläche
fn type_chip(ui: &mut egui::Ui, on: bool, ty: Option<&str>, label: &str, n: usize) -> egui::Response {
    let f = theme::font(9.36, W::Regular);
    let lg = ui.painter().layout_no_wrap(label.to_string(), f.clone(), TEXT);
    let ng = ui.painter().layout_no_wrap(n.to_string(), f, TEXT);
    let iw = if ty.is_some() { 10.0 + 4.0 } else { 0.0 };
    let h = if ty.is_some() { 20.0 } else { lg.size().y }.max(lg.size().y) + 6.0 + 2.0;
    let (r, resp) = ui.allocate_exact_size(vec2(8.0 + iw + lg.size().x + 4.0 + ng.size().x + 8.0 + 2.0, h), Sense::click());
    let p = ui.painter();
    let col = if on { Color32::WHITE } else if resp.hovered() { TEXT } else { MUTED };
    p.rect_filled(r, r.height() / 2.0, if on { ACCENT } else { BG_PANEL });
    p.rect_stroke(r, r.height() / 2.0, Stroke::new(1.0, if on { ACCENT } else if resp.hovered() { MUTED } else { BORDER }), StrokeKind::Inside);
    let mut x = r.min.x + 9.0;
    if let Some(t) = ty {
        type_icon(p, pos2(x, r.center().y - 10.0), t);
        x += iw;
    }
    let lw = lg.size().x;
    p.galley_with_override_text_color(pos2(x, r.center().y - lg.size().y / 2.0), lg, col);
    p.galley_with_override_text_color(pos2(x + lw + 4.0, r.center().y - ng.size().y / 2.0), ng, col.gamma_multiply(0.75));
    resp
}

/// Kopf einer Gruppe (.tlp-group): ▾/▸, Foto der Art, Name, Zahl; 0,74 rem halbfett, gedämpft (darüber hell)
fn group_head(ui: &mut egui::Ui, open: bool, ty: &str, n: usize, tx: &Texts) -> egui::Response {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    let p = ui.painter();
    let col = if resp.hovered() { TEXT } else { MUTED };
    let f = theme::font(9.62, W::Semi);
    let y = r.min.y + 4.0 + 10.0;
    p.text(pos2(r.min.x + 4.0, y), egui::Align2::LEFT_CENTER, if open { "▾" } else { "▸" }, f.clone(), col);
    type_icon(p, pos2(r.min.x + 20.0, y - 10.0), ty);
    let lg = p.layout_no_wrap(tx.t(&format!("tl.type.{ty}")), f.clone(), col);
    let lw = lg.size().x;
    p.galley(pos2(r.min.x + 36.0, y - lg.size().y / 2.0), lg, col);
    p.text(pos2(r.min.x + 42.0 + lw, y), egui::Align2::LEFT_CENTER, n.to_string(), f, col.gamma_multiply(0.75));
    resp
}

/// Zeile eines Fräsers (.tlp-item): Foto 22 × 44 mit Farbring in der Farbe des Werkzeugs, „T1“ fett in dieser Farbe +
/// Name, darunter die Info, rechts der Stern für das Standard-Werkzeug
#[allow(clippy::too_many_arguments)]
fn tool_row(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, on: bool, is_def: bool, color: Color32, n: usize, tl: &Value, info: &str, star_tip: &str) -> Row {
    let w = ui.available_width();
    let name = text(tl, "name");
    let (r, resp) = ui.allocate_exact_size(vec2(w, 44.0 + 12.0 + 2.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 8, BG_PANEL);
    let (edge, ew) = if on { (ACCENT, 2.0) } else if resp.hovered() { (MUTED, 1.0) } else { (BORDER, 1.0) };
    p.rect_stroke(r, 8, Stroke::new(ew, edge), StrokeKind::Inside);
    let geo = crate::toolpic::side(tl, 22.0, 44.0, false, "");
    crate::toolpic::paint_side(p, pos2(r.min.x + 9.0, r.center().y - 22.0), &geo, Some(color), TEXT, MUTED);
    crate::catalogwin::dots(p, r, tl);
    let x0 = r.min.x + 9.0 + 22.0 + 8.0;
    let tw = (r.max.x - x0 - 30.0).max(20.0);
    let nf = theme::font(10.66, W::Regular);
    let no = format!("T{n}");
    let bf = theme::font(10.66, W::Bold);
    let nw = p.layout_no_wrap(no.clone(), bf.clone(), color).size().x;
    p.text(pos2(x0, r.center().y - 7.0), egui::Align2::LEFT_CENTER, &no, bf, color);
    p.text(pos2(x0 + nw, r.center().y - 7.0), egui::Align2::LEFT_CENTER, clip(&format!(" {name}"), tw - nw, ui, &nf), nf, TEXT);
    let inf = theme::font(9.1, W::Regular);
    p.text(pos2(x0, r.center().y + 8.0), egui::Align2::LEFT_CENTER, clip(info, tw, ui, &inf), inf, MUTED);
    let resp = resp.on_hover_text(name);
    let mut out = if resp.clicked() { Row::Clicked } else { Row::None };
    let sr = Rect::from_min_size(pos2(r.max.x - 26.0, r.center().y - 11.0), vec2(22.0, 22.0));
    let sresp = ui.interact(sr, ui.scope_id().with(("star", id_of(tl))), Sense::click());
    let col = if is_def { WARNING } else if sresp.hovered() { TEXT } else { DIM };
    icons.paint(ui.ctx(), ui.painter(), "star", sr.shrink(3.0), col);
    if sresp.on_hover_text(star_tip).clicked() {
        out = Row::Star;
    }
    out
}

/// Text auf eine Breite kürzen (…)
fn clip(s: &str, w: f32, ui: &egui::Ui, f: &egui::FontId) -> String {
    if ui.painter().layout_no_wrap(s.to_string(), f.clone(), TEXT).size().x <= w {
        return s.to_string();
    }
    let mut out: Vec<char> = s.chars().collect();
    while !out.is_empty() {
        out.pop();
        let t: String = out.iter().collect::<String>() + "…";
        if ui.painter().layout_no_wrap(t.clone(), f.clone(), TEXT).size().x <= w {
            return t;
        }
    }
    String::new()
}

// ------------------------------------------------------------------ Formular-Zeilen

/// Felder nur für den Editor (Werkstoff des Rechners, Text des gemessenen Ø) – gehören nicht zum Werkzeug
fn strip_ui(d: &mut Value) {
    if let Some(m) = d.as_object_mut() {
        m.remove("_mat");
        m.remove("_real");
    }
}
/// Text des Felds „Gemessener Ø“ zum Verschleiß (edit_data in toolh.rs): Nenn-Ø − Verschleiß, leer ohne Verschleiß
/// gemessener Ø, wie getippt (in der gewählten Einheit) → mm
fn real_mm(t: &str) -> f64 {
    if crate::unitfld::inch() {
        crate::units::parse_len(&json!(t), true)
    } else {
        crate::matdbwin::parse_float(t)
    }
}
fn real_text(d: &Value) -> String {
    let w = d.get("wearOffset").and_then(Value::as_f64).unwrap_or(0.0);
    if w != 0.0 && !w.is_nan() {
        crate::unitfld::to_field(&js(crate::matdbwin::parse_float(&crate::jsmath::to_fixed(num(d, "diameter") - w, 4))))
    } else {
        String::new()
    }
}
/// `dlg::fix(v, 4)` der App: gerundet auf 4 Stellen, ohne Nullen am Ende
fn fix4(v: f64) -> f64 {
    let r = crate::matdbwin::parse_float(&crate::jsmath::to_fixed(v, 4));
    if r == 0.0 { 0.0 } else { r }
}

/// Kasten mit Titel im Rand (fieldset/legend in .te-fields der App): Rand, Rundung 8, Innenabstand 6/10/8, Zeilen 5 Abstand;
/// Titel auf dem oberen Rand (Fläche der rechten Seite dahinter)
pub(crate) fn fieldset<R>(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(6.0);
    let out = egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 10, top: 10, bottom: 8 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 5.0;
        body(ui)
    });
    let r = out.response.rect;
    let p = ui.painter();
    p.rect_stroke(r, 8, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    let g = p.layout_no_wrap(title.to_string(), theme::font(10.6, W::Semi), TEXT);
    let lr = Rect::from_min_size(pos2(r.min.x + 7.0, r.min.y - g.size().y / 2.0), vec2(g.size().x + 8.0, g.size().y));
    p.rect_filled(lr, 0, BG_PANEL);
    p.galley(pos2(lr.min.x + 4.0, lr.min.y), g, MUTED);
    out.inner
}

/// Zeile wie .te-row: Name links (umbrochen, wenn er nicht passt), Feld rechtsbündig `ctrl_w` breit, beide auf halber Höhe.
/// Die Zeile ist immer genau so breit wie der Platz, sonst würde ein zu breites Feld den ganzen Kasten aufziehen
fn te_row<R>(ui: &mut egui::Ui, label: &str, tip: &str, ctrl_w: f32, ctrl: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let w = ui.available_width();
    let at = ui.cursor().min;
    let lw = (w - ctrl_w - 10.0).max(40.0);
    let g = ui.painter().layout(label.to_string(), theme::font(10.66, W::Regular), TEXT, lw);
    let lh = g.size().y;
    // erst das Feld zeichnen (seine Höhe bestimmt die Zeile); ist der Name höher, rückt das Feld auf halbe Höhe
    let top = at.y + ((lh - 22.0) / 2.0).max(0.0);
    let room = Rect::from_min_size(pos2(at.x + w - ctrl_w, top), vec2(ctrl_w, 22.0));
    let mut child = ui.new_child(UiBuilder::new().max_rect(room).layout(Layout::left_to_right(Align::Min)));
    child.spacing_mut().item_spacing.x = 5.0;
    let out = ctrl(&mut child);
    let ch = child.min_rect().height();
    let h = lh.max(ch).max(20.0);
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let lr = Rect::from_min_size(pos2(r.min.x, r.min.y + (h - lh) / 2.0), g.size());
    ui.painter().galley(lr.min, g, TEXT);
    if !tip.is_empty() {
        ui.interact(lr, child.scope_id().with("tip"), Sense::hover()).on_hover_text(plain(tip));
    }
    out
}
/// Papierkorb (24 × 24)
const TRASH: &str = r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/>"#;
/// Breite von Zahlfeld + Einheit (.dlg-num: Feld 90, 5 Abstand, Einheit 46)
const NUM_W: f32 = 141.0;

/// Zahl im Feld key; true = geändert
fn num_row(ui: &mut egui::Ui, label: &str, tip: &str, d: &mut Value, key: &str, unit: &str, step: f64) -> bool {
    num_row_in(ui, label, tip, d, key, unit, step, None)
}
/// Zahl im Feld key, nur im Bereich `range` (min/max der Felder in der App)
#[allow(clippy::too_many_arguments)]
fn num_row_in(ui: &mut egui::Ui, label: &str, tip: &str, d: &mut Value, key: &str, unit: &str, step: f64, range: Option<(f64, f64)>) -> bool {
    let mut v = d.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    let ch = te_row(ui, label, tip, NUM_W, |ui| num_unit(ui, &mut v, step, unit, range));
    if ch {
        d[key] = libdata::js_json(json!(v));
    }
    ch
}
/// Zahl wie im Feld der App: ohne überflüssige Nullen („1“, „0.4“), höchstens vier Stellen
fn field_num(n: f64) -> String {
    js((n * 1e4).round() / 1e4)
}
/// Zahlfeld mit der Einheit rechts daneben (dlg-num der App: Feld 90 px, Einheit 46 px)
fn num_unit(ui: &mut egui::Ui, v: &mut f64, step: f64, unit: &str, range: Option<(f64, f64)>) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        // mm, mm/min … zeigen bei Zoll Zoll (unitfld.rs), gespeichert bleibt mm
        let kind = crate::unitfld::Kind::parse(unit);
        let ch = crate::unitfld::drag_mm(ui, v, step * 0.2, range, kind, Some([90.0, 20.0]), |d| d.max_decimals(4).custom_formatter(|n, _| field_num(n)));
        unit_label(ui, unit);
        ch
    })
    .inner
}
fn unit_label(ui: &mut egui::Ui, unit: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(46.0, 18.0), Sense::hover());
    ui.painter().text(pos2(r.min.x, r.center().y), egui::Align2::LEFT_CENTER, crate::unitfld::shown_unit(unit), theme::font(9.4, W::Regular), MUTED);
}
/// Breites Textfeld rechtsbündig (te-name: bis 360 px, te-notes: bis 420 px, mehrzeilig)
fn wide_row(ui: &mut egui::Ui, label: &str, d: &mut Value, key: &str, hint: &str, max_w: f32, multi: bool) -> bool {
    let w = (ui.available_width() - 130.0).clamp(120.0, max_w);
    let mut s = text(d, key).to_string();
    let ch = te_row(ui, label, "", w, |ui| {
        let edit = if multi { egui::TextEdit::multiline(&mut s).desired_rows(2) } else { crate::theme::line(&mut s) };
        ui.add(edit.hint_text(hint).desired_width(w)).changed()
    });
    if ch {
        d[key] = json!(s);
    }
    ch
}
/// Namens-Zeile über die ganze Breite (te-name der App: Feld bis 360 px)
fn name_row(ui: &mut egui::Ui, label: &str, d: &mut Value, key: &str, hint: &str) {
    wide_row(ui, label, d, key, hint, 360.0, false);
}
/// Notiz (te-notes: Textfeld bis 420 px, zwei Zeilen)
fn notes_row(ui: &mut egui::Ui, label: &str, d: &mut Value, hint: &str) {
    wide_row(ui, label, d, "notes", hint, 420.0, true);
}
fn check_row(ui: &mut egui::Ui, label: &str, tip: &str, d: &mut Value, key: &str) -> bool {
    let mut b = d.get(key) == Some(&Value::Bool(true));
    let ch = te_row(ui, label, tip, 18.0, |ui| crate::controls::check(ui, &mut b, "").changed());
    if ch {
        d[key] = json!(b);
    }
    ch
}
/// Auswahl (.te-fields select: 150 px)
fn combo_row(ui: &mut egui::Ui, id: &str, label: &str, tip: &str, d: &mut Value, key: &str, opts: Vec<(String, String)>) -> bool {
    let mut v = text(d, key).to_string();
    let shown = opts.iter().find(|x| x.0 == v).map(|x| x.1.clone()).unwrap_or_else(|| v.clone());
    te_row(ui, label, tip, 150.0, |ui| {
        crate::controls::combo(id).selected_text(shown).width(150.0).show_ui(ui, |ui| {
            for (k, l) in opts {
                ui.selectable_value(&mut v, k, l);
            }
        });
    });
    let ch = v != text(d, key);
    if ch {
        d[key] = json!(v);
    }
    ch
}
/// Textfeld 180 px mit Vorschlägen (input list=… mit datalist): ▾ daneben öffnet die Vorschläge
fn text_row(ui: &mut egui::Ui, id: &str, label: &str, d: &mut Value, key: &str, hint: &str, suggest: &[String]) {
    let mut s = text(d, key).to_string();
    let extra = if suggest.is_empty() { 0.0 } else { 38.0 };
    let ch = te_row(ui, label, "", 180.0 + extra, |ui| {
        let mut ch = ui.add(crate::theme::line(&mut s).hint_text(hint).desired_width(180.0)).changed();
        if !suggest.is_empty() {
            ui.spacing_mut().item_spacing.x = 4.0;
            crate::controls::combo(id).selected_text("").width(8.0).show_ui(ui, |ui| {
                for m in suggest {
                    if ui.selectable_label(s == *m, m).clicked() {
                        s = m.clone();
                        ch = true;
                    }
                }
            });
        }
        ch
    });
    if ch {
        d[key] = json!(s);
    }
}
/// Farbfeld mit Zeichen der Art (.llp-swatch: 20 × 20, Rundung 5; ▦ Füllen, ▣ Füllen + Linie, dunkel)
fn swatch(p: &egui::Painter, r: Rect, c: Color32, mode: &str) {
    p.rect_filled(r, 5, c);
    let ink = Color32::from_black_alpha(166);
    let g = Rect::from_center_size(r.center(), vec2(9.0, 9.0));
    match mode {
        "fill" => {
            p.rect_stroke(g, 0, Stroke::new(1.0, ink), StrokeKind::Inside);
            for k in 1..3 {
                let t = g.min.x + g.width() * k as f32 / 3.0;
                p.line_segment([pos2(t, g.min.y), pos2(t, g.max.y)], Stroke::new(1.0, ink));
                let t = g.min.y + g.height() * k as f32 / 3.0;
                p.line_segment([pos2(g.min.x, t), pos2(g.max.x, t)], Stroke::new(1.0, ink));
            }
        }
        "fill+line" => {
            p.rect_stroke(g, 0, Stroke::new(1.0, ink), StrokeKind::Inside);
            p.rect_filled(g.shrink(2.5), 0, ink);
        }
        _ => {}
    }
}
/// Farbe wählen (.ll-colors.llp-colors: höchstens 230 breit, rechtsbündig umbrochen; Feld 18 × 18, Rundung 4, gewählt weißer Rand)
fn color_row(ui: &mut egui::Ui, label: &str, d: &mut Value) {
    let per = ((230.0 + 4.0) / 22.0f32).floor() as usize;
    let n = libdata::LAYER_COLORS.len();
    let rows = n.div_ceil(per);
    te_row(ui, label, "", 230.0, |ui| {
        let (r, _) = ui.allocate_exact_size(vec2(230.0, rows as f32 * 22.0 - 4.0), Sense::hover());
        for (row, chunk) in libdata::LAYER_COLORS.chunks(per).enumerate() {
            let x0 = r.max.x - (chunk.len() as f32 * 22.0 - 4.0);
            for (i, c) in chunk.iter().enumerate() {
                let br = Rect::from_min_size(pos2(x0 + i as f32 * 22.0, r.min.y + row as f32 * 22.0), vec2(18.0, 18.0));
                let resp = ui.interact(br, ui.scope_id().with(("color", *c)), Sense::click());
                let p = ui.painter();
                p.rect_filled(br, 4, hex(c));
                if text(d, "color") == *c {
                    p.rect_stroke(br.expand(1.0), 5, Stroke::new(1.0, Color32::BLACK), StrokeKind::Inside);
                    p.rect_stroke(br, 4, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    d["color"] = json!(c);
                }
            }
        }
    });
}
/// Kleiner gedämpfter Text (.te-calc-res / .dlg-hint)
fn small_note(ui: &mut egui::Ui, s: &str, col: Color32) {
    ui.add(egui::Label::new(RichText::new(plain(s)).font(theme::font(9.4, W::Regular)).color(col)).wrap());
}
/// Kopf des Editors (.tlp-edit-head h3: 1 rem fett): Symbol, Farbfeld (Laser/Plasma) und Name
fn edit_head(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, icon: &str, sw: Option<(Color32, &str)>, name: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    let p = ui.painter();
    icons.paint(ui.ctx(), p, icon, Rect::from_center_size(pos2(r.min.x + 7.0, r.center().y), egui::Vec2::splat(14.0)), TEXT);
    let mut x = r.min.x + 21.0;
    if let Some((c, mode)) = sw {
        swatch(p, Rect::from_min_size(pos2(x, r.center().y - 10.0), vec2(20.0, 20.0)), c, mode);
        x += 25.0;
    }
    p.text(pos2(x, r.center().y), egui::Align2::LEFT_CENTER, name, theme::font(13.0, W::Bold), TEXT);
    ui.add_space(4.0);
}
/// Bild-Kasten links (.te-preview: Fläche 18 % schwarz, Rand, Rundung 10, Innenabstand 8, Inhalt mittig, 8 Abstand)
fn preview_box(ui: &mut egui::Ui, w: f32, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(Color32::from_rgba_unmultiplied(0, 0, 0, 46)).stroke(Stroke::new(1.0, BORDER)).corner_radius(10).inner_margin(8).show(ui, |ui| {
        ui.set_width(w);
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            body(ui)
        });
    });
}
/// wie .te-main: Bild links, Felder rechts daneben; bei schmaler Seite untereinander
fn te_main(ui: &mut egui::Ui, min_w: f32, preview: impl FnOnce(&mut egui::Ui), fields: impl FnOnce(&mut egui::Ui)) {
    if ui.available_width() >= min_w {
        ui.horizontal_top(|ui| {
            preview(ui);
            ui.add_space(14.0 - ui.spacing().item_spacing.x);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                fields(ui)
            });
        });
    } else {
        preview(ui);
        ui.add_space(8.0);
        fields(ui);
    }
}

/// Haken „Geeignet für“ (toolmats.rs); ohne Haken steht darunter, was das heißt
fn mats_row(ui: &mut egui::Ui, d: &mut Value, tx: &Texts) {
    let now = toolmats::clean(d.get("mats"));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(14.0, 4.0);
        for g in toolmats::GROUPS {
            let mut on = now.contains(&g);
            if crate::controls::check(ui, &mut on, crate::catalogwin::group_name(g, tx)).on_hover_text(plain(&tx.t("tl.g.matsTip"))).changed() {
                // leere Liste statt Feld weg: sonst bliebe beim Speichern der alte Wert
                d["mats"] = json!(toolmats::GROUPS.into_iter().filter(|x| if *x == g { on } else { now.contains(x) }).collect::<Vec<_>>());
            }
        }
    });
    if now.is_empty() {
        small_note(ui, &tx.t("tl.mats.none"), MUTED);
    }
}

/// Bild eines Werkzeugs der Art mit ihren typischen Maßen (typeGeom in toolLibrary.ts)
fn type_geom(ty: &str, defs: &Value) -> Value {
    let mut g = defs.get(ty).cloned().unwrap_or(Value::Null);
    if g.is_object() {
        g["type"] = json!(ty);
    }
    g
}

/// Knöpfe der Werkzeug-Arten (.te-types): Raster mit 8 gleich breiten Spalten (schmal 4), 5 Abstand. Jeder Knopf
/// (.te-type): Foto 30 × 46 der Art mit ihren typischen Maßen, darunter der Name (0,66 rem, umbrochen, mittig);
/// alle Knöpfe einer Reihe gleich hoch. Gibt die angeklickte Art zurück
fn type_grid(ui: &mut egui::Ui, current: &str, defs: &Value, tx: &Texts) -> Option<&'static str> {
    let gap = 5.0;
    // 8 Spalten wie die App, aber nur, wenn das längste Wort eines Namens hineinpasst (sonst 4, wie @media schmal)
    let word_w = libdata::TOOL_TYPES
        .iter()
        .flat_map(|t| tx.t(&format!("tl.type.{t}")).split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .map(|w| ui.painter().layout_no_wrap(w, theme::font(8.58, W::Regular), TEXT).size().x)
        .fold(0.0, f32::max);
    let cols = if ui.available_width() < 480.0 || (ui.available_width() - gap * 7.0) / 8.0 < word_w + 8.0 { 4 } else { 8 };
    let cw = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).floor().max(30.0);
    let font = theme::font(8.58, W::Regular);
    let mut out = None;
    for row in libdata::TOOL_TYPES.chunks(cols) {
        // Namen umbrechen (Zeilenhöhe 1,1), Höhe der Reihe = höchster Knopf
        let labels: Vec<std::sync::Arc<egui::Galley>> = row
            .iter()
            .map(|t| {
                let mut job = egui::text::LayoutJob::simple(tx.t(&format!("tl.type.{t}")), font.clone(), TEXT, cw - 4.0);
                job.halign = Align::Center;
                job.sections.iter_mut().for_each(|s| s.format.line_height = Some(8.58 * 1.1));
                ui.painter().layout_job(job)
            })
            .collect();
        let lh = labels.iter().map(|g| g.size().y).fold(0.0, f32::max);
        let h = 6.0 + 46.0 + 3.0 + lh + 5.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (t, label) in row.iter().zip(labels) {
                let on = *t == current;
                let (r, resp) = ui.allocate_exact_size(vec2(cw, h), Sense::click());
                let resp = resp.on_hover_text(tx.t(&format!("tl.typeTip.{t}")));
                let p = ui.painter();
                if on {
                    p.rect_filled(r, 8, Color32::from_rgba_unmultiplied(124, 92, 255, 31));
                }
                // aktiv: Akzent-Rand doppelt (Rand + Schatten innen)
                let (edge, ew) = if on { (ACCENT, 2.0) } else if resp.hovered() { (MUTED, 1.0) } else { (BORDER, 1.0) };
                p.rect_stroke(r, 8, Stroke::new(ew, edge), StrokeKind::Inside);
                let geo = crate::toolpic::side(&type_geom(t, defs), 30.0, 46.0, false, "");
                crate::toolpic::paint_side(p, pos2((r.center().x - 15.0).round(), r.min.y + 6.0), &geo, None, TEXT, MUTED);
                let col = if on || resp.hovered() { TEXT } else { MUTED };
                // halign Center: der Text steht schon mittig um die x-Stelle
                p.galley_with_override_text_color(pos2(r.center().x, r.min.y + 55.0), label, col);
                if resp.clicked() && !on {
                    out = Some(*t);
                }
            }
        });
        ui.add_space(gap - ui.spacing().item_spacing.y);
    }
    out
}

/// Bild des Werkzeugs (te-preview in tooled.rs): Seitenansicht 250 × 300 mit Maßen, darunter die Ansicht von unten (84)
/// mit der Zahl der Schneiden
fn tool_preview(ui: &mut egui::Ui, t: &Value, tx: &Texts) {
    egui::Frame::new().fill(Color32::from_rgba_unmultiplied(0, 0, 0, 46)).stroke(Stroke::new(1.0, BORDER)).corner_radius(10).inner_margin(8).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_width(250.0);
            let (r, _) = ui.allocate_exact_size(vec2(250.0, 300.0), Sense::hover());
            let side = crate::toolpic::side(t, 250.0, 300.0, true, &tx.t("tl.g.shankShort"));
            crate::toolpic::paint_side(ui.painter(), r.min, &side, None, TEXT, MUTED);
            if libdata::is_knife(t) {
                return;
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let n = ui.painter().layout_no_wrap(tx.tv("tl.flutesN", &[("n", vtext(&t["flutes"]))]), theme::font(10.0, W::Regular), MUTED).size().x;
                ui.add_space(((250.0 - 84.0 - 8.0 - n) / 2.0).max(0.0));
                let (r, _) = ui.allocate_exact_size(vec2(84.0, 84.0), Sense::hover());
                crate::toolpic::paint_end(ui.painter(), r.min, &crate::toolpic::end(t, 84.0), crate::toolpic::ACCENT);
                ui.label(RichText::new(tx.tv("tl.flutesN", &[("n", vtext(&t["flutes"]))])).font(theme::font(10.0, W::Regular)).color(MUTED));
            });
        });
    });
}

/// Knöpfe für die Zahl der Schneiden (FLUTE_CHOICES in tooled.rs)
const FLUTE_CHOICES: [u32; 5] = [1, 2, 3, 4, 6];

/// Editor eines Fräsers (tooled.rs): Name, Art, Maße je Art, Schnittwerte mit Rechner, Notiz
#[allow(clippy::too_many_arguments)]
fn tool_form(ui: &mut egui::Ui, d: &mut Value, is_new: bool, last_auto: &mut Option<String>, calc_res: &mut String, libs: Option<&Libs>, tx: &Texts, _act: &mut Option<&str>) {
    let ty = text(d, "type").to_string();
    // Kopf wie .tlp-edit-head h3 (1 rem fett): Nummer in der Farbe des Werkzeugs, dann der gespeicherte Name
    let saved = (!is_new).then(|| libs.and_then(|l| l.tools.items.iter().position(|x| id_of(x) == id_of(d)).map(|i| (i + 1, text(&l.tools.items[i], "name").to_string())))).flatten();
    let hf = theme::font(13.0, W::Bold);
    let mut job = egui::text::LayoutJob::default();
    match saved {
        Some((n, name)) => {
            let color = hex(libdata::TOOL_COLORS[(n.max(1) - 1) % libdata::TOOL_COLORS.len()]);
            job.append(&format!("T{n}"), 0.0, egui::TextFormat::simple(hf.clone(), color));
            job.append(&format!(" {name}"), 0.0, egui::TextFormat::simple(hf, TEXT));
        }
        None => job.append(&tx.t("tool.newTitle"), 0.0, egui::TextFormat::simple(hf, TEXT)),
    }
    ui.label(job);
    ui.add_space(10.0);
    // Bezeichnung über die ganze Breite, darunter die Arten (te-name, te-types in tooled.rs)
    name_row(ui, &tx.t("tool.name"), d, "name", &tx.t("lib.namePh"));
    ui.add_space(6.0);
    // Text des Felds „Gemessener Ø“ (nur im Editor; folgt dem Verschleiß, solange er nicht getippt wird)
    if d.get("_real").is_none() {
        d["_real"] = json!(real_text(d));
    }
    // Art: Knöpfe mit kleinem Bild (toolIconSvg 30 × 46 wie type_button_html in toolh.rs)
    let defs = Libs::type_defaults();
    if let Some(t) = type_grid(ui, &ty, &defs, tx) {
        switch_type(d, t, is_new);
    }
    ui.add_space(10.0 - 5.0);
    let cone = libdata::CONE_TYPES.contains(&ty.as_str());
    // Schleppmesser: nur was es wirklich braucht
    let knife = ty == "dragknife";
    let round = ty == "roundover";
    let slot = ty == "tslot";
    let single = ty == "threadmill" && d.get("threadSingle") == Some(&Value::Bool(true));
    // Bild links neben den Feldern (te-preview), bei schmalem Fenster darüber
    let mut snap = d.clone();
    strip_ui(&mut snap);
    let mut fields = |ui: &mut egui::Ui| {
        fieldset(ui, &tx.t("tl.geometry"), |ui| {
            let before = num(d, "diameter");
            if !knife {
                num_row(ui, &tx.t("tool.dia"), &tx.t("tl.diaTip"), d, "diameter", "mm", 0.1);
            }
            // Schaft-Ø zieht mit, solange er gleich groß war
            let after = num(d, "diameter");
            if after != before && after > 0.0 && !matches!(ty.as_str(), "vbit" | "chamfer" | "countersink" | "facemill" | "taper" | "roundover" | "tslot") && (num(d, "shankDia") - before).abs() < 1e-6 {
                d["shankDia"] = libdata::js_json(json!(after));
            }
            // Gemessener Ø und Verschleiß hängen zusammen: Verschleiß = Nenn-Ø − gemessener Ø (on_input in tooled.rs)
            // das Feld zeigt die gewählte Einheit (bei Zoll Zoll), gerechnet wird in mm
            let real_now = |d: &Value| real_mm(text(d, "_real"));
            if after != before {
                let real = real_now(d);
                if real > 0.0 && after > 0.0 {
                    d["wearOffset"] = libdata::js_json(json!(fix4(after - real)));
                }
            }
            if knife {
                num_row(ui, &tx.t("nat.knife.offset"), &tx.t("nat.knife.offsetTip"), d, "knifeOff", "mm", 0.05);
                num_row(ui, &tx.t("nat.knife.lift"), &tx.t("nat.knife.liftTip"), d, "knifeLift", "mm", 0.05);
                small_note(ui, &tx.t("nat.knife.hint"), theme::WARNING);
            }
            if !(cone || ty == "taper" || knife || round || slot) {
                te_row(ui, &tx.t("tl.g.realDia"), &tx.t("tl.realDiaTip"), NUM_W, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let mut s = text(d, "_real").to_string();
                        let edit = crate::theme::line(&mut s).hint_text(crate::unitfld::to_field(&js(num(d, "diameter")))).align(egui::Align2::CENTER_CENTER).desired_width(90.0);
                        if ui.add(edit).on_hover_text(plain(&tx.t("tl.realDiaTip"))).changed() {
                            d["_real"] = json!(s);
                            let (real, dia) = (real_now(d), num(d, "diameter"));
                            if real > 0.0 && dia > 0.0 {
                                d["wearOffset"] = libdata::js_json(json!(fix4(dia - real)));
                            } else {
                                d["wearOffset"] = json!(0);
                            }
                        }
                        unit_label(ui, "mm");
                    });
                });
                if num_row(ui, &tx.t("tl.g.wear"), &tx.t("tl.wearTip"), d, "wearOffset", "mm", 0.01) {
                    let (w, dia) = (num(d, "wearOffset"), num(d, "diameter"));
                    d["_real"] = json!(if w != 0.0 && !w.is_nan() && dia > 0.0 { crate::unitfld::to_field(&js(fix4(dia - w))) } else { String::new() });
                }
            }
            num_row(ui, &tx.t("tl.g.shank"), "", d, "shankDia", "mm", 0.1);
            if slot {
                num_row(ui, &tx.t("tl.g.neck"), &tx.t("tl.slotNeckTip"), d, "neckDia", "mm", 0.1);
                num_row(ui, &tx.t("tl.g.headH"), &tx.t("tl.headHTip"), d, "headH", "mm", 0.1);
                num_row(ui, &tx.t("tl.g.reach"), &tx.t("tl.reachTip"), d, "fluteLen", "mm", 0.5);
                check_row(ui, &tx.t("tl.neckCuts"), &tx.t("tl.neckCutsTip"), d, "neckCuts");
                if let Some(b) = crate::tslot::Bit::of(d) {
                    let mm = |v: f64| crate::unitfld::fmt_len_u(v, 2.0);
                    small_note(ui, &tx.tv("tl.slotNote", &[("min", mm(b.h + crate::tslot::MIN_LIP)), ("max", mm(b.reach))]), MUTED);
                }
            } else {
                num_row(ui, &tx.t("tl.g.fluteLen"), &tx.t("tl.fluteLenTip"), d, "fluteLen", "mm", 0.5);
            }
            num_row(ui, &tx.t("tl.g.length"), &tx.t("tl.lengthTip"), d, "length", "mm", 1.0);
            if !knife {
                num_row_in(ui, &tx.t("nat.nut.stickout"), &tx.t("nat.nut.stickoutTip"), d, "stickout", "mm", 0.5, Some((0.0, crate::stickout::MAX)));
                if let Some(out) = crate::stickout::of(d) {
                    match crate::stickout::longest(d).filter(|l| out > *l + 1e-6) {
                        Some(l) => small_note(ui, &tx.tv("nat.nut.tooLong", &[("l", field_num(l))]), theme::WARNING),
                        None => small_note(ui, &tx.tv("nat.nut.reach", &[("z", field_num((out - crate::stickout::AIR).max(0.0)))]), MUTED),
                    }
                }
            }
            if cone || ty == "threadmill" || ty == "taper" {
                num_row(ui, &tx.t("tl.g.angle"), "", d, "angle", "°", 1.0);
            }
            if ty == "threadmill" {
                check_row(ui, &tx.t("tl.single"), &tx.t("tl.singleTip"), d, "threadSingle");
                if single {
                    num_row(ui, &tx.t("tl.g.neck"), &tx.t("tl.neckTip"), d, "neckDia", "mm", 0.05);
                } else {
                    num_row(ui, &tx.t("tl.g.pitch"), &tx.t("tl.pitchTip"), d, "pitch", "mm", 0.05);
                }
            }
            if round {
                num_row(ui, &tx.t("tl.g.round"), &tx.t("tl.roundTip"), d, "cornerR", "mm", 0.1);
                num_row(ui, &tx.t("tl.g.roundH"), &tx.t("tl.roundHTip"), d, "roundH", "mm", 0.1);
            }
            if matches!(ty.as_str(), "vbit" | "chamfer" | "taper" | "roundover") {
                num_row(ui, &tx.t("tl.g.tip"), &tx.t("tl.tipTip"), d, "tipDia", "mm", 0.05);
            }
            // was daraus wird: die Höhe steht oft auf der Packung, passt sie nicht, gehört sie ins Feld darüber
            if let Some(b) = crate::roundbit::RoundBit::of(d) {
                let mm = |v: f64| crate::unitfld::fmt_len_u(v, 2.0);
                let mut s = tx.tv("tl.roundNote", &[("w", mm(b.w())), ("h", mm(b.h)), ("t", mm(2.0 * b.tip))]);
                if !(num(d, "roundH") > 0.0) {
                    s = format!("{s} {}", tx.t("tl.roundCheck"));
                }
                small_note(ui, &s, MUTED);
            }
            if ty == "taper" {
                small_note(ui, &tx.t("tl.taperHint"), MUTED);
            }
            if ty == "bullnose" {
                num_row(ui, &tx.t("tl.g.corner"), "", d, "cornerR", "mm", 0.1);
            }
            if knife {
                return;
            }
            // Schneiden: Knöpfe 1/2/3/4/6 und ein Zahlfeld (te-flutes in tooled.rs)
            te_row(ui, &tx.t("tl.g.flutes"), "", FLUTE_CHOICES.len() as f32 * 29.0 + 46.0, |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let z_now = num(d, "flutes");
                for z in FLUTE_CHOICES {
                    let on = z_now == z as f64;
                    let b = egui::Button::new(RichText::new(z.to_string()).size(11.0).color(if on { Color32::WHITE } else { TEXT }))
                        .fill(if on { ACCENT } else { Color32::TRANSPARENT })
                        .stroke(Stroke::new(1.0, if on { ACCENT } else { BORDER }))
                        .corner_radius(5);
                    if ui.add_sized([26.0, 20.0], b).clicked() {
                        d["flutes"] = json!(z);
                    }
                }
                let mut z = num(d, "flutes");
                if ui.add_sized([46.0, 20.0], crate::calcnum::dv(egui::DragValue::new(&mut z)).speed(0.2).range(1.0..=12.0).max_decimals(0)).changed() {
                    d["flutes"] = libdata::js_json(json!(z));
                }
            });
            if !(cone && ty != "drill" || round || slot) {
                let helix = ["up", "down", "compression", "straight"].iter().map(|h| (h.to_string(), tx.t(&format!("tl.helix.{h}")))).collect();
                combo_row(ui, "lib-helix", &tx.t("tl.g.helix"), &tx.t("tl.helixTip"), d, "helix", helix);
            }
            let tm = vec![("carbide".to_string(), tx.t("tl.tmat.carbide")), ("hss".to_string(), tx.t("tl.tmat.hss"))];
            combo_row(ui, "lib-tmat", &tx.t("tl.g.toolMat"), "", d, "toolMat", tm);
            if text(d, "coating").is_empty() {
                d["coating"] = json!("none");
            }
            let coats = libdata::COATINGS.iter().map(|c| (c.to_string(), if *c == "none" { tx.t("tl.coat.none") } else { libdata::coating_label(c).to_string() })).collect();
            combo_row(ui, "lib-coat", &tx.t("tl.g.coating"), &tx.t("tl.coatTip"), d, "coating", coats);
        });
        if !knife {
            fieldset(ui, &tx.t("tl.g.mats"), |ui| mats_row(ui, d, tx));
        }
        fieldset(ui, &tx.t("tl.cutting"), |ui| {
            if !knife {
                num_row(ui, &tx.t("tool.rpm"), "", d, "rpm", &tx.t("unit.rpm"), 500.0);
            }
            // Wählrad der Oberfräse zur Drehzahl
            if let Some(l) = libs.filter(|_| !knife) {
                let st = &l.tools.settings;
                let dial = crate::inputs::dial_table(text(st, "router"), text(st, "dial")).map(|t| crate::inputs::dial_for(num(d, "rpm"), &t)).unwrap_or(Value::Null);
                if dial.is_object() {
                    let k = match dial.get("out").and_then(Value::as_str) {
                        Some(o) if !o.is_empty() => format!("tl.dialOut.{o}"),
                        _ => "tl.dialPos".into(),
                    };
                    small_note(ui, &tx.tv(&k, &[("pos", vtext(&dial["pos"])), ("rpm", vtext(&dial["rpm"]))]), MUTED);
                }
            }
            num_row(ui, &tx.t("tool.feed"), "", d, "feedrate", "mm/min", 50.0);
            num_row(ui, &tx.t("tool.plunge"), "", d, "plungeFeed", "mm/min", 50.0);
            if !knife {
                num_row(ui, &tx.t("tool.ramp"), &tx.t("tool.rampTip"), d, "rampAngle", "°", 0.5);
            }
            num_row(ui, &tx.t("tool.stepz"), "", d, "stepZ", "mm", 0.1);
            // Rechner (.te-calc: Material-Auswahl über die Breite, daneben der Knopf)
            if let Some(l) = libs.filter(|_| !knife) {
                let mats: Vec<(String, String)> = l.materials.iter().map(|m| (text(m, "id").to_string(), l.material_name(text(m, "id"), tx))).collect();
                let mut m = text(&l.tools.settings, "material").to_string();
                if let Some(Value::String(x)) = d.get("_mat") {
                    m = x.clone();
                }
                let mut clicked = false;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let bw = 22.0 + ui.painter().layout_no_wrap(tx.t("tl.calc"), theme::font(10.0, W::Regular), TEXT).size().x;
                    let shown = mats.iter().find(|x| x.0 == m).map(|x| x.1.clone()).unwrap_or_else(|| m.clone());
                    crate::controls::combo("lib-calc-mat").selected_text(shown).width((ui.available_width() - bw - 14.0).max(80.0)).show_ui(ui, |ui| {
                        for (k, label) in &mats {
                            ui.selectable_value(&mut m, k.clone(), label);
                        }
                    });
                    clicked = ui.add_sized([bw, 22.0], egui::Button::new(tx.t("tl.calc"))).on_hover_text(tx.t("tl.calcTip")).clicked();
                })
                .response
                .on_hover_text(tx.t("tl.calcTip"));
                d["_mat"] = json!(m);
                if clicked {
                    let mut t = d.clone();
                    strip_ui(&mut t);
                    let c = l.calc_cut(&t, &m);
                    for k in ["rpm", "feedrate", "plungeFeed", "stepZ"] {
                        d[k] = c[k].clone();
                    }
                    let mut s = tx.tv("tl.calcRes", &[("fz", vtext(&c["fz"])), ("z", js(num(&t, "flutes"))), ("mat", l.material_name(&m, tx))]);
                    if c["limited"] == true {
                        s.push(' ');
                        s.push_str(&tx.t("tl.calcLimited"));
                    }
                    *calc_res = s;
                }
                if !calc_res.is_empty() {
                    small_note(ui, calc_res, MUTED);
                }
                // Belastung bei voller Nut (load_html in toolh.rs) für das Material des Rechners
                let mut t = d.clone();
                strip_ui(&mut t);
                let st = &l.tools.settings;
                let load = crate::toolpic::cut_load(&t, &m, &l.calc_cut(&t, &m), num(st, "spindleW"), num(st, "maxRpm"));
                let lines = crate::toolpic::load_lines(&load, &l.material_name(&m, tx), tx);
                if !lines.is_empty() {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        for (s, kind) in lines {
                            let col = match kind {
                                2 => WARNING,
                                1 => DIM,
                                _ => MUTED,
                            };
                            ui.add(egui::Label::new(RichText::new(s).font(theme::font(9.4, W::Regular)).color(col)).wrap()).on_hover_text(tx.t("load.tip"));
                        }
                    });
                }
            }
        });
        notes_row(ui, &tx.t("tl.notes"), d, &tx.t("tl.notesPh"));
    };
    // wie .te-main: Bild links, Felder rechts daneben; erst sehr schmal untereinander (@media max-width 900px)
    te_main(ui, 540.0, |ui| tool_preview(ui, &snap, tx), |ui| fields(ui));
    // Name folgt dem Vorschlag, solange er nicht von Hand geändert wurde
    let auto = libdata::auto_name(d, tx);
    if let Some(last) = last_auto.as_ref() {
        if text(d, "name") == last && *last != auto {
            d["name"] = json!(auto);
            *last_auto = Some(auto);
        }
    }
    if last_auto.as_ref().is_some_and(|l| text(d, "name") != l) {
        *last_auto = None;
    }
}

/// Vorschläge für das Material-Feld einer Laser-Ebene (MAT_SUGGEST in llibh.rs, frei überschreibbar)
const LASER_MATS: [&str; 13] = ["plywood", "hardwood", "mdf", "acrylic", "cardboard", "paper", "leather", "cork", "felt", "slate", "glass", "anodized", "steel"];

/// Editor einer Laser-Ebene (laserlib.rs): Name, links das Bild mit Kurzinfo, rechts die Kästen Ebene (Farbe, Art als
/// drei Bild-Knöpfe), Laser (Leistung mit Schieber), Füllen, Material, darunter die Notiz
fn laser_form(ui: &mut egui::Ui, icons: &mut crate::icons::Icons, d: &mut Value, tx: &Texts) {
    name_row(ui, &tx.t("laser.name"), d, "name", &tx.t("llib.namePh"));
    let snap = d.clone();
    te_main(
        ui,
        560.0,
        |ui| {
            preview_box(ui, 210.0, |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(210.0, 210.0), Sense::hover());
                crate::libpics::paint_laser(ui.painter(), icons, &crate::libpics::laser_pv(&snap), r.min, 210.0);
                ui.add(egui::Label::new(RichText::new(crate::libpics::laser_label(&snap, tx)).font(theme::font(9.75, W::Regular)).color(MUTED)).wrap());
            })
        },
        |ui| laser_fields(ui, d, tx),
    );
}

fn laser_fields(ui: &mut egui::Ui, d: &mut Value, tx: &Texts) {
    let mode = text(d, "mode").to_string();
    fieldset(ui, &tx.t("llib.layer"), |ui| {
        color_row(ui, &tx.t("laser.color"), d);
        if let Some(m) = mode_tiles(ui, &mode, tx) {
            d["mode"] = json!(m);
        }
    });
    fieldset(ui, &tx.t("llib.laser"), |ui| {
        if mode == "fill+line" {
            small_note(ui, &tx.t("llib.bothHint"), MUTED);
        }
        num_row_in(ui, &tx.t("laser.power"), &tx.t("llib.powerTip"), d, "power", "%", 1.0, Some((0.0, 100.0)));
        // Schieber unter der Leistung (.llp-range: ganze Breite, Akzent); ganze Prozent erst beim Ziehen – mit step_by rundet
        // egui einen Wert wie 12,5 schon beim Anzeigen
        let mut p = num(d, "power").clamp(0.0, 100.0);
        ui.spacing_mut().slider_width = ui.available_width();
        if ui.add(egui::Slider::new(&mut p, 0.0..=100.0).clamping(egui::SliderClamping::Never).show_value(false).trailing_fill(true)).changed() {
            d["power"] = libdata::js_json(json!(crate::jsmath::js_round(p)));
        }
        num_row_in(ui, &tx.t("laser.speed"), "", d, "speed", "mm/min", 100.0, Some((0.0, f64::INFINITY)));
        num_row_in(ui, &tx.t("laser.passes"), &tx.t("llib.passesTip"), d, "passes", "×", 1.0, Some((1.0, f64::INFINITY)));
        check_row(ui, &tx.t("laser.air"), "", d, "air");
        if mode != "fill" {
            num_row_in(ui, &tx.t("laser.leadIn"), &tx.t("laser.leadInTip"), d, "leadIn", "mm", 0.5, Some((0.0, f64::INFINITY)));
            num_row_in(ui, &tx.t("laser.overcut"), &tx.t("laser.overcutTip"), d, "overcut", "mm", 0.5, Some((0.0, f64::INFINITY)));
            num_row_in(ui, &tx.t("laser.kerfOff"), &tx.t("laser.kerfOffTip"), d, "kerfOff", "mm", 0.01, Some((-2.0, 2.0)));
            num_row_in(ui, &tx.t("laser.zStep"), &tx.t("laser.zStepTip"), d, "zStep", "mm", 0.1, Some((0.0, f64::INFINITY)));
        }
    });
    if mode != "line" {
        fieldset(ui, &tx.t("llib.fill"), |ui| {
            if mode == "fill+line" {
                num_row_in(ui, &tx.t("laser.fillPower"), &tx.t("llib.fillPowerTip"), d, "fillPower", "%", 1.0, Some((0.0, 100.0)));
                num_row_in(ui, &tx.t("laser.fillSpeed"), "", d, "fillSpeed", "mm/min", 100.0, Some((0.0, f64::INFINITY)));
            }
            num_row_in(ui, &tx.t("laser.interval"), &tx.t("llib.intervalTip"), d, "interval", "mm", 0.01, Some((0.0, f64::INFINITY)));
            let dpi = crate::libpics::laser_dpi(d, tx);
            if !dpi.is_empty() {
                small_note(ui, &dpi, MUTED);
            }
            num_row_in(ui, &tx.t("laser.angle"), "", d, "angle", "°", 15.0, Some((-180.0, f64::INFINITY)));
            if text(d, "fillKind").is_empty() {
                d["fillKind"] = json!("lines");
            }
            let kinds = ["lines", "cross", "rings"].iter().map(|k| (k.to_string(), tx.t(&format!("laser.fillKind.{k}")))).collect();
            combo_row(ui, "lib-lfill", &tx.t("laser.fillKind"), &tx.t("laser.fillKindTip"), d, "fillKind", kinds);
            small_note(ui, &tx.tv("llib.fillImages", &[("opt", tx.t("eng.layerFill"))]), MUTED);
        });
    }
    fieldset(ui, &tx.t("llib.material"), |ui| {
        let mats: Vec<String> = LASER_MATS.iter().map(|m| tx.t(&format!("llib.mat.{m}"))).collect();
        text_row(ui, "lib-lmat", &tx.t("llib.matName"), d, "material", &tx.t("llib.matPh"), &mats);
        num_row_in(ui, &tx.t("llib.thickness"), &tx.t("llib.thicknessTip"), d, "thickness", "mm", 0.5, Some((0.0, f64::INFINITY)));
    });
    notes_row(ui, &tx.t("tl.notes"), d, &tx.t("llib.notesPh"));
}

/// Art der Ebene als drei Bild-Knöpfe (.llp-modes: 3 gleiche Spalten, 6 Abstand; .te-type.llp-mode: Bild 40 × 40 + Name
/// 0,72 rem, gewählt Akzent-Rand doppelt und 12 % Akzent-Fläche). Gibt die angeklickte Art zurück
fn mode_tiles(ui: &mut egui::Ui, current: &str, tx: &Texts) -> Option<&'static str> {
    let gap = 6.0;
    let cw = ((ui.available_width() - 2.0 * gap) / 3.0).floor();
    let font = theme::font(9.36, W::Regular);
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for m in ["line", "fill", "fill+line"] {
            let on = m == current;
            let (r, resp) = ui.allocate_exact_size(vec2(cw, 6.0 + 40.0 + 3.0 + 12.0 + 5.0), Sense::click());
            let resp = resp.on_hover_text(tx.t(&format!("llib.modeTip.{m}")));
            let p = ui.painter();
            if on {
                p.rect_filled(r, 8, Color32::from_rgba_unmultiplied(124, 92, 255, 31));
            }
            let (edge, ew) = if on { (ACCENT, 2.0) } else if resp.hovered() { (MUTED, 1.0) } else { (BORDER, 1.0) };
            p.rect_stroke(r, 8, Stroke::new(ew, edge), StrokeKind::Inside);
            let pv = crate::libpics::mode_pv(m);
            crate::libpics::paint_svg(p, &crate::libpics::laser_svg(&pv, 40.0), Rect::from_min_size(pos2((r.center().x - 20.0).round(), r.min.y + 6.0), vec2(40.0, 40.0)));
            let col = if on || resp.hovered() { TEXT } else { MUTED };
            p.text(pos2(r.center().x, r.min.y + 6.0 + 40.0 + 3.0 + 6.0), egui::Align2::CENTER_CENTER, clip(&tx.t(&format!("laser.mode.{m}")), cw - 6.0, ui, &font), font.clone(), col);
            if resp.clicked() && !on {
                out = Some(m);
            }
        }
    });
    out
}

/// Editor eines Plasma-Schnitts (plasmalib.rs)
fn plasma_form(ui: &mut egui::Ui, d: &mut Value, tx: &Texts) {
    // Name über die ganze Breite, darunter Bild links und Felder rechts (te-main in plasmalib.rs)
    name_row(ui, &tx.t("laser.name"), d, "name", &tx.t("plasma.namePh"));
    let snap = d.clone();
    let fields = |ui: &mut egui::Ui| {
        fieldset(ui, &tx.t("plib.material"), |ui| {
            color_row(ui, &tx.t("laser.color"), d);
            text_row(ui, "lib-pmat", &tx.t("llib.matName"), d, "material", &tx.t("plib.matPh"), &[]);
            num_row(ui, &tx.t("plib.thickness"), "", d, "thickness", "mm", 0.5);
            num_row(ui, &tx.t("plib.amps"), &tx.t("plib.ampsTip"), d, "amps", "A", 5.0);
        });
        fieldset(ui, &tx.t("plib.cutting"), |ui| {
            num_row(ui, &tx.t("laser.speed"), "", d, "speed", "mm/min", 100.0);
            num_row(ui, &tx.t("plasma.kerf"), &tx.t("plib.kerfTip"), d, "kerf", "mm", 0.1);
            num_row(ui, &tx.t("plasma.holeKerf"), &tx.t("plasma.holeKerfTip"), d, "holeKerf", "mm", 0.1);
            num_row(ui, &tx.t("plasma.leadIn"), &tx.t("plib.leadTip"), d, "leadIn", "mm", 0.5);
            num_row(ui, &tx.t("plasma.leadOut"), &tx.t("plasma.leadOutTip"), d, "leadOut", "mm", 0.5);
        });
        fieldset(ui, &tx.t("plib.heights"), |ui| {
            num_row(ui, &tx.t("plasma.pierceHeight"), &tx.t("plib.phTip"), d, "pierceHeight", "mm", 0.1);
            num_row(ui, &tx.t("plasma.pierceDelay"), &tx.t("plib.pdTip"), d, "pierceDelay", "s", 0.1);
            num_row(ui, &tx.t("plasma.cutHeight"), &tx.t("plib.chTip"), d, "cutHeight", "mm", 0.1);
            num_row(ui, &tx.t("plasma.pierceMove"), &tx.t("plasma.pierceMoveTip"), d, "pierceMove", "mm", 0.5);
            if num(d, "pierceMove") > 0.0 {
                num_row(ui, &tx.t("plasma.pierceWait"), &tx.t("plasma.pierceWaitTip"), d, "pierceWait", "s", 0.1);
            }
        });
        notes_row(ui, &tx.t("tl.notes"), d, &tx.t("plib.notesPh"));
    };
    te_main(ui, 600.0, |ui| preview_box(ui, 260.0, |ui| plasma_preview(ui, &snap, tx)), fields);
}

/// Werte des Bilds wie `preview` in plibh.rs: Zahl ab 0, sonst 0
fn nz(v: f64) -> f64 {
    if v.is_finite() && v >= 0.0 { v } else { 0.0 }
}
/// `String(Math.round(v * 100) / 100)`
fn f2(v: f64) -> String {
    crate::jsmath::js_num(crate::jsmath::js_round(v * 100.0) / 100.0)
}

/// Seitenansicht des Plasma-Schnitts (preview_svg in plibh.rs, 260 × 210): Brenner beim Einstechen (blass) und beim
/// Schneiden, Blech mit Schnittspalt, Anfahrt, Lichtbogen, Maße der Höhen und die Namen; darunter die Kurzinfo
fn plasma_preview(ui: &mut egui::Ui, d: &Value, tx: &Texts) {
    let n = |k: &str| nz(num(d, k));
    let (pierce_h, cut_h, delay, lead, kerf_mm, thick) = (n("pierceHeight"), n("cutHeight"), n("pierceDelay"), n("leadIn"), n("kerf"), n("thickness"));
    ui.vertical(|ui| {
        ui.set_width(260.0);
        let (r, _) = ui.allocate_exact_size(vec2(260.0, 210.0), Sense::hover());
        let p = ui.painter_at(r);
        let at = |x: f64, y: f64| pos2(r.min.x + x as f32, r.min.y + y as f32);
        let (w, h) = (260.0, 210.0);
        let plate_top = 150.0;
        let th = if thick == 0.0 || thick.is_nan() { 3.0 } else { thick };
        let plate_h = 6f64.max(26f64.min(th * 3.0));
        let sc = 9.0;
        let ph = 60f64.min(4f64.max(pierce_h * sc));
        let ch = 60f64.min(3f64.max(cut_h * sc));
        let (xp, xc) = (70.0, 190.0);
        let kerf = 3f64.max(18f64.min(kerf_mm * 5.0));
        let col = hex(text(d, "color"));
        p.rect(Rect::from_min_size(at(1.0, 1.0), vec2(w as f32 - 2.0, h as f32 - 2.0)), 12, hex("#121218"), Stroke::new(1.0, Color32::from_white_alpha(20)), StrokeKind::Inside);
        // Blech mit Schnittspalt unter dem Brenner
        let plate = hex("#6d727c");
        p.rect_filled(Rect::from_min_size(at(14.0, plate_top), vec2((xc - kerf / 2.0 - 14.0) as f32, plate_h as f32)), 0, plate);
        p.rect_filled(Rect::from_min_size(at(xc + kerf / 2.0, plate_top), vec2((w - 14.0 - xc - kerf / 2.0) as f32, plate_h as f32)), 0, plate);
        // Anfahrt
        p.extend(egui::Shape::dashed_line(&[at(xp, plate_top - 3.0), at(xc - 8.0, plate_top - 3.0)], Stroke::new(2.0, col), 5.0, 3.0));
        p.add(egui::Shape::line(vec![at(xc - 14.0, plate_top - 7.0), at(xc - 6.0, plate_top - 3.0), at(xc - 14.0, plate_top + 1.0)], Stroke::new(2.0, col)));
        // Brenner: beim Einstechen blass und gestrichelt, beim Schneiden voll
        let torch = |x: f64, gap: f64, ghost: bool| {
            let y = plate_top - gap;
            let a = if ghost { 140 } else { 255 };
            let fade = |c: Color32| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a);
            let body = vec![at(x - 15.0, y - 62.0), at(x + 15.0, y - 62.0), at(x + 15.0, y - 22.0), at(x + 7.0, y - 6.0), at(x - 7.0, y - 6.0), at(x - 15.0, y - 22.0)];
            p.add(egui::Shape::convex_polygon(body.clone(), fade(hex("#3a3a48")), Stroke::NONE));
            let edge = Stroke::new(1.2, fade(hex("#8a8aa0")));
            if ghost {
                let mut ring = body.clone();
                ring.push(body[0]);
                p.extend(egui::Shape::dashed_line(&ring, edge, 3.0, 2.0));
            } else {
                p.add(egui::Shape::closed_line(body, edge));
            }
            p.rect_filled(Rect::from_min_size(at(x - 4.0, y - 7.0), vec2(8.0, 7.0)), 0, fade(hex("#b07a3a")));
        };
        torch(xp, ph, true);
        torch(xc, ch, false);
        // Lichtbogen
        p.add(egui::Shape::line(vec![at(xc, plate_top - ch), at(xc - 2.0, plate_top - ch * 0.6), at(xc + 2.0, plate_top - ch * 0.35), at(xc, plate_top + plate_h)], Stroke::new(2.4, hex("#7fd8ff"))));
        // Maße der Höhen
        let dim = |x: f64, y1: f64, y2: f64, label: String, left: bool| {
            let s = Stroke::new(1.0, hex("#c9c9d6"));
            p.line_segment([at(x, y1), at(x, y2)], s);
            p.add(egui::Shape::line(vec![at(x - 3.0, y1 + 5.0), at(x, y1), at(x + 3.0, y1 + 5.0)], s));
            p.add(egui::Shape::line(vec![at(x - 3.0, y2 - 5.0), at(x, y2), at(x + 3.0, y2 - 5.0)], s));
            let tx = if left { x - 26.0 } else { x + 26.0 };
            p.text(at(tx, (y1 + y2) / 2.0 + 4.0), egui::Align2::CENTER_BOTTOM, label, theme::mono(11.0), TEXT);
        };
        dim(xp - 28.0, plate_top - ph, plate_top, f2(pierce_h), true);
        dim(xc + 28.0, plate_top - ch, plate_top, f2(cut_h), false);
        // Namen (plp-lbl): fett oben, klein darunter
        let big = |x: f64, y: f64, s: String| p.text(at(x, y + 2.0), egui::Align2::CENTER_BOTTOM, s, theme::font(11.5, W::Semi), TEXT);
        let sub = |x: f64, y: f64, s: String, align: egui::Align2| p.text(at(x, y + 2.0), align, s, theme::font(10.5, W::Regular), hex("#a6a6b8"));
        big(xp, 22.0, tx.t("plib.pv.pierce"));
        sub(xp, 36.0, format!("{} s", f2(delay)), egui::Align2::CENTER_BOTTOM);
        big(xc, 22.0, tx.t("plib.pv.cut"));
        sub((xp + xc) / 2.0, plate_top + plate_h + 20.0, tx.tv("plib.pv.lead", &[("v", f2(lead))]), egui::Align2::CENTER_BOTTOM);
        sub(xc + kerf / 2.0 + 6.0, plate_top + plate_h + 20.0, tx.tv("plib.pv.kerf", &[("v", f2(kerf_mm))]), egui::Align2::LEFT_BOTTOM);
        // Kurzinfo unter dem Bild (pp-prevlabel)
        let info = tx.tv("plasma.info", &[("f", f2(n("speed"))), ("k", f2(kerf_mm)), ("d", f2(delay))]);
        ui.add(egui::Label::new(RichText::new(info).font(theme::font(9.4, W::Regular)).color(MUTED)).wrap());
    });
}

/// Editor eines Drehmeißels (lathelib.rs): Name, links das Bild (Schneide am Teil) mit Drehzahl und Vorschub darunter,
/// rechts die Kästen Form und Schnittwerte
fn lathe_form(ui: &mut egui::Ui, d: &mut Value, st: Option<&Settings>, tx: &Texts) {
    let ty = text(d, "type").to_string();
    let thread = ty == "thread" || ty == "threadIn";
    name_row(ui, &tx.t("lathe.toolName"), d, "name", "");
    let snap = d.clone();
    // beim Gewinde hängt die Drehzahl von der Steigung ab, die steht erst in der Bearbeitung
    let calc = st.filter(|_| !thread).map(|st| lathe_calc(&snap, st, tx)).unwrap_or_default();
    let cw = ui.painter().layout_no_wrap(calc.clone(), theme::font(9.75, W::Regular), MUTED).size().x;
    let w = 260f32.max(cw.min(380.0));
    let fields = |ui: &mut egui::Ui| {
        fieldset(ui, &tx.t("latlib.shape"), |ui| {
            if num_row_in(ui, &tx.t("latlib.num"), "", d, "num", "", 1.0, Some((0.0, 999.0))) {
                d["num"] = json!(crate::jsmath::js_round(num(d, "num")));
            }
            if ty == "turn" {
                let hands = ["R", "L", "N"].iter().map(|h| (h.to_string(), tx.t(&format!("lathe.hand.{h}")))).collect();
                combo_row(ui, "lib-hand", &tx.t("lathe.hand"), "", d, "hand", hands);
                num_row_in(ui, &tx.t("latlib.nose"), "", d, "nose", "mm", 0.1, Some((0.0, 10.0)));
                num_row_in(ui, &tx.t("latlib.kappa"), &tx.t("latlib.kappaTip"), d, "kappa", "°", 0.5, Some((30.0, 117.0)));
                num_row_in(ui, &tx.t("latlib.eps"), &tx.t("latlib.epsTip"), d, "eps", "°", 1.0, Some((10.0, 120.0)));
            }
            if ty == "groove" {
                num_row_in(ui, &tx.t("lathe.width"), "", d, "width", "mm", 0.1, Some((0.3, 20.0)));
            }
            if ty == "drill" {
                num_row_in(ui, &tx.t("lathe.stockD"), "", d, "dia", "mm", 0.1, Some((0.3, 100.0)));
            }
            if ty == "bore" {
                num_row_in(ui, &tx.t("latlib.nose"), "", d, "nose", "mm", 0.1, Some((0.0, 10.0)));
                num_row_in(ui, &tx.t("latlib.kappa"), &tx.t("latlib.kappaTip"), d, "kappa", "°", 0.5, Some((90.0, 117.0)));
                num_row_in(ui, &tx.t("latlib.eps"), &tx.t("latlib.epsTip"), d, "eps", "°", 1.0, Some((10.0, 90.0)));
            }
            if thread {
                num_row_in(ui, &tx.t("latlib.nose"), "", d, "nose", "mm", 0.01, Some((0.0, 1.0)));
                num_row_in(ui, &tx.t("latlib.tipSide"), &tx.t("lathe.tipSideTip"), d, "width", "mm", 0.1, Some((0.3, 20.0)));
                num_row_in(ui, &tx.t("latlib.pMin"), &tx.t("lathe.pitchTip"), d, "pMin", "mm", 0.25, Some((0.0, 20.0)));
                num_row_in(ui, &tx.t("latlib.pMax"), &tx.t("lathe.pitchTip"), d, "pMax", "mm", 0.25, Some((0.0, 20.0)));
            }
            if ty == "bore" || ty == "threadIn" {
                num_row_in(ui, &tx.t("latlib.minHole"), &tx.t("lathe.minHoleTip"), d, "dia", "mm", 0.5, Some((1.0, 300.0)));
                num_row_in(ui, &tx.t("latlib.reach"), &tx.t("lathe.reachTip"), d, "reach", "mm", 1.0, Some((1.0, 1000.0)));
            }
        });
        fieldset(ui, &tx.t("latlib.cut"), |ui| {
            let ap = if thread { "latlib.first" } else if ty == "turn" || ty == "bore" { "latlib.ap" } else { "latlib.step" };
            num_row_in(ui, &tx.t(ap), &if thread { tx.t("lathe.apThreadTip") } else { String::new() }, d, "ap", "mm", 0.05, Some((0.01, 20.0)));
            if !thread {
                num_row_in(ui, &tx.t("latlib.feed"), "", d, "feed", &tx.t("lathe.feedRev"), 0.01, Some((0.001, 2.0)));
            }
            num_row_in(ui, &tx.t("latlib.vc"), &tx.t("latlib.vcTip"), d, "vcPct", "%", 5.0, Some((1.0, 500.0)));
        });
    };
    te_main(
        ui,
        w + 16.0 + 14.0 + 280.0,
        |ui| {
            preview_box(ui, w, |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(260.0, 190.0), Sense::hover());
                crate::libpics::paint_lathe(ui.painter(), &snap, r.min, 260.0, 190.0);
                if !calc.is_empty() {
                    ui.add(egui::Label::new(RichText::new(calc.clone()).font(theme::font(9.75, W::Regular)).color(MUTED)).wrap());
                }
            })
        },
        fields,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texte im Bild mit ihrer Stelle, in der Reihenfolge des Zeichnens; verdeckte (abgeschnittene) zählen nicht
    fn texts_at(s: &egui::Shape, clip: Rect, out: &mut Vec<(String, egui::Pos2)>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts_at(s, clip, out)),
            egui::Shape::Text(t) => {
                let c = Rect::from_min_size(t.pos, t.galley.size()).center();
                if clip.contains(c) {
                    out.push((t.galley.text().to_string(), c));
                }
            }
            _ => {}
        }
    }
    type T = crate::slots::tests::T;
    fn page(t: &mut T, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(1500.0, 1000.0));
        let app = &mut t.app;
        let out = t.ctx.run_ui(egui::RawInput { screen_rect: Some(r), events, ..Default::default() }, |ui| app.lib_page(ui, r));
        let mut v = vec![];
        out.shapes.iter().for_each(|c| texts_at(&c.shape, c.clip_rect, &mut v));
        v
    }
    /// Klick auf einen Text: der erste im Bild (Liste) oder der letzte (Editor, Fenster davor)
    fn click(t: &mut T, what: &str, last: bool) {
        page(t, vec![]);
        let v = page(t, vec![]);
        let mut hits = v.iter().filter(|x| x.0 == what);
        let pos = if last { hits.next_back() } else { hits.next() }.unwrap_or_else(|| panic!("{what}: {:?}", v.iter().map(|x| &x.0).collect::<Vec<_>>())).1;
        let b = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        page(t, vec![egui::Event::PointerMoved(pos)]);
        page(t, vec![b(true)]);
        page(t, vec![b(false)]);
        page(t, vec![]);
    }
    fn shows(t: &mut T, what: &str) -> bool {
        page(t, vec![]).iter().any(|x| x.0 == what)
    }

    #[test]
    fn filter_by_material_and_ready_cutters_with_the_mouse() {
        let mut t = crate::slots::tests::app();
        page(&mut t, vec![]);
        let tools = |t: &T| t.app.lib.libs.as_ref().unwrap().tools.items.clone();
        let start = tools(&t).len();
        // Fenster auf, Alu, Einschneider 6 mm übernehmen
        click(&mut t, "Common bits", false);
        assert!(t.app.lib.cat.open);
        click(&mut t, "Aluminium", true);
        assert_eq!(t.app.lib.cat.group(), "alu");
        click(&mut t, "+ 6 mm", false);
        let list = tools(&t);
        let new = list.last().unwrap().clone();
        assert_eq!(list.len(), start + 1);
        assert_eq!((new["mats"].clone(), new["flutes"].clone(), num(&new, "diameter")), (json!(["alu", "brass"]), json!(1), 6.0));
        assert_eq!((t.app.lib.sel[0].as_deref(), t.app.lib.mat_filter.as_deref()), (Some(id_of(&new)), Some("alu")));
        assert!(shows(&mut t, "✓ 6 mm"));
        // ein zweiter Klick auf denselben legt keinen doppelten an
        click(&mut t, "✓ 6 mm", false);
        assert_eq!(tools(&t).len(), start + 1);
        click(&mut t, "Close", true);
        assert!(!t.app.lib.cat.open);
        // gespeichert: nach einem Neustart noch da
        let saved: Value = serde_json::from_str(Store::load().get("cnc_craft_tool_library").unwrap()).unwrap();
        assert!(saved.as_array().unwrap().iter().any(|x| x["id"] == new["id"] && x["mats"] == new["mats"]), "{saved}");
        // Holz: der Alu-Fräser verschwindet, die Auswahl geht auf einen passenden; „Alle“ zeigt ihn wieder
        let name = text(&new, "name").to_string();
        click(&mut t, "Wood", false);
        assert_ne!(t.app.lib.sel[0].as_deref(), Some(id_of(&new)));
        assert!(shows(&mut t, "1 hidden"));
        click(&mut t, "All", false);
        assert!(!shows(&mut t, "1 hidden"));
        // Haken im Editor: erst im Entwurf
        t.app.lib.sel[0] = Some(id_of(&new).to_string());
        t.app.lib.draft = None;
        click(&mut t, "Steel", true);
        assert!(matches!(&t.app.lib.draft, Some((Kind::Tools, id, d)) if id == id_of(&new) && d["mats"] == json!(["alu", "brass", "steel"])), "{name} {:?}", t.app.lib.draft);
        // Kasten darunter zu und wieder auf; das Material bleibt zu sehen
        click(&mut t, "Tool settings", false);
        assert!(t.app.lib.set_closed && !shows(&mut t, "Calculate all tools") && shows(&mut t, "Material"));
        assert_eq!(Store::load().get(crate::remember::KEY_SET).as_deref(), Some("1"));
        click(&mut t, "Tool settings", false);
        assert!(!t.app.lib.set_closed && shows(&mut t, "Calculate all tools"));
        // Alle berechnen (Weichholz) und bestätigen: dünner Fräser bekommt höchstens den Zahnvorschub des Anbieters
        // (Ø 3, 1 Schneide: 24000 × 0,032 = 768), der Alu-Fräser bleibt; danach warnt die Belastung nicht
        let alu = t.app.lib.libs.as_ref().unwrap().tools.get(id_of(&new)).unwrap().clone();
        click(&mut t, "Calculate all tools", false);
        click(&mut t, "Calculate all tools", true);
        let list = tools(&t);
        let t1 = list.iter().find(|x| x["id"] == "t1").unwrap();
        assert_eq!((num(t1, "diameter"), num(t1, "rpm"), num(t1, "feedrate"), num(t1, "plungeFeed"), num(t1, "stepZ")), (3.0, 24000.0, 770.0, 230.0, 3.0));
        assert_eq!(list.iter().find(|x| x["id"] == new["id"]), Some(&alu));
        let load = crate::toolpic::cut_load(t1, "softwood", &t.app.lib.libs.as_ref().unwrap().calc_cut(t1, "softwood"), 800.0, 24000.0);
        assert_eq!(load["warn"], json!([]), "{load}");
    }

    #[test]
    fn a_new_tool_starts_like_in_the_app() {
        let t = new_tool("vbit");
        assert_eq!(text(&t, "name"), "");
        assert_eq!((num(&t, "diameter"), num(&t, "angle"), num(&t, "tipDia")), (6.0, 60.0, 0.2));
        assert_eq!((num(&t, "stepZ"), num(&t, "feedrate"), num(&t, "rpm"), num(&t, "plungeFeed"), num(&t, "rampAngle")), (1.5, 1000.0, 15000.0, 300.0, 3.0));
        // Art wechseln: neues Werkzeug bekommt alle Maße der Art, ein gespeichertes behält Ø und Länge
        let mut n = t.clone();
        // Höhe der Rundung: bleibt beim Abrundfräser, auch nach dem Speichern, und geht mit einer anderen Art weg
        n["type"] = json!("roundover");
        n["roundH"] = json!(4);
        assert_eq!(num(&Libs::sanitize(Kind::Tools, &n).unwrap(), "roundH"), 4.0);
        switch_type(&mut n, "ball", true);
        assert!(n.get("roundH").is_none());
        n["roundH"] = json!(4);
        assert!(Libs::sanitize(Kind::Tools, &n).unwrap().get("roundH").is_none());
        n.as_object_mut().unwrap().remove("roundH");
        assert_eq!((num(&n, "diameter"), num(&n, "shankDia"), num(&n, "angle")), (3.0, 3.175, 0.0));
        let mut old = t;
        switch_type(&mut old, "ball", false);
        assert_eq!(num(&old, "diameter"), 6.0);
        assert_eq!(text(&old, "type"), "ball");
    }

    #[test]
    fn wrong_fields_are_found_like_in_the_app() {
        let ok = json!({ "name": "x", "type": "endmill", "diameter": 3 });
        assert_eq!(bad_tool_field(&ok), None);
        assert_eq!(bad_tool_field(&json!({ "name": " ", "type": "endmill", "diameter": 3 })), Some("name"));
        assert_eq!(bad_tool_field(&json!({ "name": "x", "type": "endmill", "diameter": 0 })), Some("dia"));
        assert_eq!(bad_tool_field(&json!({ "name": "x", "type": "endmill", "diameter": 3, "wearOffset": 2 })), Some("wear"));
        assert_eq!(bad_tool_field(&json!({ "name": "x", "type": "vbit", "diameter": 3, "tipDia": 3, "angle": 60 })), Some("tip"));
        assert_eq!(bad_tool_field(&json!({ "name": "x", "type": "vbit", "diameter": 3, "tipDia": 0.2, "angle": 5 })), Some("angle"));
        assert_eq!(bad_tool_field(&json!({ "name": "x", "type": "taper", "diameter": 3, "tipDia": 1, "angle": 70 })), Some("angle"));
        assert_eq!(bad_tool_field(&json!({ "name": "x", "type": "threadmill", "diameter": 6, "angle": 60, "pitch": 20 })), Some("pitch"));
        assert_eq!(bad_tool_field(&json!({ "name": "x", "type": "roundover", "diameter": 12, "cornerR": 8, "tipDia": 0 })), None);
        assert_eq!(bad_tool_field(&json!({ "name": "x", "type": "roundover", "diameter": 12, "cornerR": 0, "tipDia": 0 })), Some("round"));
        assert_eq!(bad_tool_field(&json!({ "name": "x", "type": "roundover", "diameter": 12, "cornerR": 3, "tipDia": 12 })), Some("tip"));
        let k = |n: f64, h: f64, l: f64| bad_tool_field(&json!({ "name": "x", "type": "tslot", "diameter": 10, "neckDia": n, "headH": h, "fluteLen": l }));
        assert_eq!((k(5.0, 4.0, 12.0), k(10.0, 4.0, 12.0), k(5.0, 0.0, 12.0), k(5.0, 4.0, 4.5)), (None, Some("neck"), Some("headH"), Some("reach")));
    }

    #[test]
    fn search_needs_every_word() {
        let tx = Texts::new("en");
        let t = json!({ "name": "Down cut", "type": "endmill", "diameter": 3.175, "notes": "from shop" });
        assert!(matches_search(&t, 2, "t2 3.18", &tx));
        assert!(matches_search(&t, 2, "SHOP down", &tx));
        assert!(matches_search(&t, 2, "3,18mm", &tx));
        assert!(!matches_search(&t, 2, "shop t3", &tx));
        assert!(matches_search(&t, 2, "  ", &tx));
    }

    #[test]
    fn every_editor_draws_without_a_screen() {
        let tx = Texts::new("de");
        let l = Libs::load(&Settings::from_map(Default::default()), &tx);
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                let (mut auto, mut res, mut act) = (Some(String::new()), String::new(), None);
                for ty in libdata::TOOL_TYPES {
                    let mut d = new_tool(ty);
                    tool_form(ui, &mut d, true, &mut auto, &mut res, Some(&l), &tx, &mut act);
                }
                let mut d = l.laser.items[0].clone();
                d["mode"] = json!("fill+line");
                laser_form(ui, &mut crate::icons::Icons::default(), &mut d, &tx);
                let mut d = l.plasma.items[0].clone();
                plasma_form(ui, &mut d, &tx);
                for x in &l.lathe.items {
                    let mut d = x.clone();
                    lathe_form(ui, &mut d, Some(&Settings::from_map(Default::default())), &tx);
                }
            });
        }
        // der Name folgt dem Vorschlag
        let mut d = new_tool("endmill");
        let mut auto = Some(String::new());
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            tool_form(ui, &mut d, true, &mut auto, &mut String::new(), Some(&l), &tx, &mut None);
        });
        assert_eq!(text(&d, "name"), libdata::auto_name(&d, &tx));
        assert!(!text(&d, "name").is_empty());
    }

    /// Nur Anzeigen ändert keinen Wert (auch krumme oder außerhalb des Bereichs, z. B. aus einer Datei), und kein Feld
    /// zieht den Editor breiter als den Platz
    #[test]
    fn drawing_keeps_the_values_and_the_width() {
        let tx = Texts::new("de");
        let l = Libs::load(&Settings::from_map(Default::default()), &tx);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        for mode in ["line", "fill", "fill+line"] {
            let mut d = l.laser.items[0].clone();
            d["mode"] = json!(mode);
            d["power"] = json!(12.5);
            d["passes"] = json!(250);
            let before = d.clone();
            for _ in 0..3 {
                let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 900.0))), ..Default::default() }, |ui| {
                    ui.set_max_width(780.0);
                    let w = ui.available_width();
                    laser_form(ui, &mut crate::icons::Icons::default(), &mut d, &tx);
                    assert!(ui.min_rect().width() <= w + 0.5, "{mode}: {} > {w}", ui.min_rect().width());
                });
            }
            assert_eq!(d, before, "{mode}");
        }
        for x in &l.lathe.items {
            let mut d = x.clone();
            d["kappa"] = json!(150.25);
            let before = d.clone();
            for _ in 0..3 {
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| lathe_form(ui, &mut d, Some(&Settings::from_map(Default::default())), &tx));
            }
            assert_eq!(d, before);
        }
        assert_eq!([field_num(1.0), field_num(0.4), field_num(0.1 + 0.2), field_num(1000.0)], ["1", "0.4", "0.3", "1000"]);
    }

    /// Infozeilen der Liste wie info_line in llibh.rs und plibh.rs
    #[test]
    fn list_lines_like_the_app() {
        let tx = Texts::new("de");
        let l = json!({ "mode": "line", "power": 100, "speed": 300, "passes": 1, "thickness": 3, "material": "Pappel" });
        assert_eq!(laser_row_info(&l, &tx), format!("{} · 3 mm Pappel", libdata::layer_info(&l, &tx)));
        let l = json!({ "mode": "line", "power": 100, "speed": 300, "passes": 1 });
        assert_eq!(laser_row_info(&l, &tx), libdata::layer_info(&l, &tx));
        let c = json!({ "speed": 2500, "kerf": 1.5, "pierceDelay": 0.3, "thickness": 2.004, "material": "Stahl", "amps": 40 });
        assert_eq!(plasma_row_info(&c, &tx), format!("2 mm Stahl 40 A · {}", libdata::cut_info(&c, &tx)));
    }

    /// Gemessener Ø wie tooled.rs: Text aus dem Verschleiß, Verschleiß = Nenn-Ø − gemessener Ø, gehört nicht zum Werkzeug
    #[test]
    fn measured_diameter_follows_the_wear() {
        let mut d = json!({ "diameter": 6, "wearOffset": 0.05 });
        assert_eq!(real_text(&d), "5.95");
        d["wearOffset"] = json!(0);
        assert_eq!(real_text(&d), "");
        assert_eq!(fix4(6.0 - 5.97), 0.03);
        let mut t = json!({ "name": "x", "_mat": "wood", "_real": "5.9" });
        strip_ui(&mut t);
        assert_eq!(t, json!({ "name": "x" }));
        assert_eq!(bad_label("real"), "tl.g.realDia");
    }

    #[test]
    fn dates_for_file_names() {
        let (d, iso) = today();
        assert_eq!(d.len(), 10);
        assert!(iso.ends_with('Z') && iso.len() == 24, "{iso}");
    }
}
