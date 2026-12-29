//! MITGELIEFERTE NAMEN: Ebenen, Schnitte und Fräser, die das Programm selbst anlegt („Schneiden“, „Testkarte Text“, Vorlagen,
//! „Gängige Fräser“ …), liegen mit ihrem Namen in der Bibliothek – in der Sprache von damals. Hier werden sie wiedererkannt,
//! egal in welcher Sprache sie angelegt wurden, und in der heutigen gezeigt. Was jemand selbst benannt hat, bleibt immer so.
//!
//! Neuer Name, den das Programm in eine Bibliothek schreibt: in `names()` eintragen und den Schlüssel in `want()` erlauben.
use crate::libdata::{self, text, Kind};
use crate::texts::{Texts, LANGS};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// Stück eines Namens: fester Text, Text aus der Sprachdatei oder ein ganzer Name („… (Kopie)“)
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Plain(String),
    Key(String),
    Name(Box<Name>),
}
impl Part {
    fn say(&self, tx: &Texts, inch: bool) -> String {
        match self {
            Part::Plain(s) => s.clone(),
            Part::Key(k) => tx.t(k),
            Part::Name(n) => n.say_in(tx, inch),
        }
    }
}

/// Bauplan eines Namens: in jeder Sprache derselbe, erst `say` macht den Text daraus
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    tpl: Part,
    vars: Vec<(&'static str, Part)>,
}
impl Name {
    pub fn new(tpl: Part, vars: Vec<(&'static str, Part)>) -> Self {
        Name { tpl, vars }
    }
    pub fn key(k: impl Into<String>) -> Self {
        Name::new(Part::Key(k.into()), vec![])
    }
    /// Name in der Sprache und Einheit des Fensters (wie `Texts::tv`)
    pub fn say(&self, tx: &Texts) -> String {
        self.say_in(tx, crate::unitfld::inch())
    }
    fn say_in(&self, tx: &Texts, inch: bool) -> String {
        let vars: Vec<(&str, String)> = self.vars.iter().map(|(k, p)| (*k, p.say(tx, inch))).collect();
        let mut s = crate::unittpl::unit_template(&self.tpl.say(tx, inch), &vars, inch);
        for (k, v) in &vars {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
    }
}

/// Felder eines Eintrags, die das Programm mit eigenen Texten füllt
const FIELDS: [&str; 3] = ["name", "material", "notes"];
const NAME: usize = 0;
const MATERIAL: usize = 1;
const NOTES: usize = 2;
/// steht im Bauplan für „hier kann alles stehen“ (Watt in der Notiz)
const GAP: &str = "\u{1}";

/// Schlüssel, die für die Namen gebraucht werden (nur die werden aus den Sprachdateien geholt)
fn want(k: &str) -> bool {
    const START: [&str; 14] = [
        "laser.def", "plasma.def", "lib.default", "tcard.layer.", "fold.layer", "lo.tone", "llib.mat.", "llib.pre.", "plib.mat.", "ppre.", "tl.cat.", "tl.type.", "tl.autoName", "tl.mat.",
    ];
    const ALL: [&str; 3] = ["stl.lay.markLayer", "lib.copyName", "pcb.drillName"];
    START.iter().any(|s| k.starts_with(s)) || k.starts_with("lathe.type.") || ALL.contains(&k)
}

/// Alles, was das Programm fertig benennt: Bibliothek, Feld, Bauplan
fn names() -> Vec<(Kind, usize, Name)> {
    let mut out: Vec<(Kind, usize, Name)> = vec![];
    let key = |k: String| Part::Key(k);
    let mut fixed = |k: Kind, keys: &[&str]| out.extend(keys.iter().map(|x| (k, NAME, Name::key(*x))));
    fixed(Kind::Laser, &["laser.defEngrave", "laser.defMark", "laser.defCut"]);
    fixed(Kind::Laser, &["tcard.layer.text", "tcard.layer.engrave", "tcard.layer.line", "tcard.layer.cut"]);
    fixed(Kind::Laser, &["fold.layerScore", "fold.layerPerf", "stl.lay.markLayer"]);
    fixed(Kind::Plasma, &["plasma.def2", "plasma.def4", "plasma.def6"]);
    fixed(Kind::Tools, &["lib.default1", "lib.default2"]);
    fixed(Kind::Lathe, &["lathe.type.turn", "lathe.type.groove", "lathe.type.drill", "lathe.type.bore", "lathe.type.thread", "lathe.type.threadIn"]);
    for i in 1..=3 {
        out.push((Kind::Laser, NAME, Name::new(key("lo.toneLayer".into()), vec![("tone", key(format!("lo.tone.{i}")))])));
    }
    // Vorlagen: Name, Material und Notiz
    let mut mats: Vec<(Kind, String)> = vec![];
    let mut mat = |k: Kind, id: String, out: &mut Vec<(Kind, usize, Name)>| {
        if !mats.contains(&(k, id.clone())) {
            out.push((k, MATERIAL, Name::key(id.clone())));
            mats.push((k, id));
        }
    };
    for p in crate::libpresets::laser_table()["presets"].as_array().into_iter().flatten() {
        out.push((Kind::Laser, NAME, crate::libpresets::laser_recipe(p)));
        mat(Kind::Laser, format!("llib.mat.{}", text(p, "mat")), &mut out);
    }
    for p in crate::libpresets::plasma_table()["presets"].as_array().into_iter().flatten() {
        out.push((Kind::Plasma, NAME, crate::libpresets::plasma_recipe(p)));
        mat(Kind::Plasma, format!("plib.mat.{}", text(p, "mat")), &mut out);
    }
    out.push((Kind::Plasma, NOTES, Name::key("ppre.cutNote")));
    for l in crate::millcatalog::lines() {
        out.extend(l.sizes.iter().map(|s| (Kind::Tools, NAME, crate::catalogwin::recipe(&l, s))));
    }
    for m in crate::cutdata::load_materials(&Value::Null) {
        for t in ["tl.cat.note", "tl.cat.noteOwn"] {
            out.push((Kind::Tools, NOTES, Name::new(key(t.into()), vec![("mat", key(format!("tl.mat.{}", text(&m, "id"))))])));
        }
    }
    out
}
/// Baupläne mit einer Lücke: davor und dahinter muss der Text passen
fn gap_names() -> Vec<(Kind, usize, Name)> {
    let note = |kind: String| Name::new(Part::Key("llib.pre.layerNote".into()), vec![("kind", Part::Key(format!("llib.pre.kind.{kind}"))), ("w", Part::Plain(GAP.into()))]);
    crate::libpresets::laser_kinds().into_iter().map(|k| (Kind::Laser, NOTES, note(k))).collect()
}

struct Table {
    /// Stand der eigenen Sprachpakete, für den die Tabelle gilt
    packs: u32,
    /// eigene Pakete zuerst: sie dürfen eine eingebaute Sprache ersetzen
    texts: Vec<Texts>,
    names: Vec<(Kind, usize, Name)>,
    /// Text in irgendeiner Sprache → Baupläne (und ob in Zoll)
    known: HashMap<String, Vec<(usize, bool)>>,
    /// Bauplan mit Lücke, je Sprache Text davor und danach
    gaps: Vec<(Kind, usize, Name, Vec<(String, String)>)>,
    /// „… (Kopie)“ je Sprache: davor und danach
    copies: Vec<(String, String)>,
    /// Art des Fräsers → wie sie in den Sprachen heißt (schnelle Frage vor dem Vergleich mit dem Vorschlags-Namen)
    types: HashMap<String, Vec<String>>,
}

fn split(s: &str, at: &str) -> Option<(String, String)> {
    s.split_once(at).map(|(a, b)| (a.to_string(), b.to_string()))
}

impl Table {
    fn new(packs: u32) -> Self {
        let en = Texts::some("en", &want);
        let mut texts: Vec<Texts> = crate::langpack::codes().iter().filter_map(|c| Texts::some_of_pack(c, &want, &en)).collect();
        texts.extend(LANGS.iter().map(|(l, _)| Texts::some(l, &want)));
        let names = names();
        let mut known: HashMap<String, Vec<(usize, bool)>> = HashMap::new();
        for (i, (.., n)) in names.iter().enumerate() {
            for tx in &texts {
                for inch in [false, true] {
                    let l = known.entry(n.say_in(tx, inch)).or_default();
                    if !l.iter().any(|x| x.0 == i) {
                        l.push((i, inch));
                    }
                }
            }
        }
        let gaps = gap_names().into_iter().map(|(k, f, n)| {
            let parts = texts.iter().filter_map(|tx| split(&n.say_in(tx, false), GAP)).collect();
            (k, f, n, parts)
        });
        let gaps = gaps.collect();
        let copies = texts.iter().filter_map(|tx| split(&tx.t("lib.copyName"), "{name}")).filter(|(a, b)| !(a.is_empty() && b.is_empty())).collect();
        let types = libdata::TOOL_TYPES.iter().map(|t| (t.to_string(), texts.iter().map(|tx| tx.t(&format!("tl.type.{t}"))).collect())).collect();
        Table { packs, texts, names, known, gaps, copies, types }
    }

    fn texts(&self, lang: &str) -> Option<&Texts> {
        self.texts.iter().find(|t| t.lang == lang)
    }

    /// Bauplan zu einem Text im Feld `f` (None = kein mitgelieferter Name). Passt der Text zu mehreren, zählt der, der in
    /// der Sprache `tx` schon genau so heißt – dann bleibt er stehen
    fn find(&self, k: Option<Kind>, f: usize, s: &str, x: &Value, tx: &Texts) -> Option<(Name, bool)> {
        let fits = |kind: Kind, field: usize| field == f && k.is_none_or(|k| k == kind);
        let hits: Vec<(&Name, bool)> =
            self.known.get(s).into_iter().flatten().map(|&(i, inch)| (&self.names[i], inch)).filter(|(n, _)| fits(n.0, n.1)).map(|(n, inch)| (&n.2, inch)).collect();
        if let Some((n, inch)) = hits.iter().find(|(n, inch)| n.say_in(tx, *inch) == s).or(hits.first()) {
            return Some(((*n).clone(), *inch));
        }
        if fits(Kind::Tools, NAME) {
            if let Some(hit) = self.made_up(s, x) {
                return Some(hit);
            }
        }
        for (kind, field, n, parts) in &self.gaps {
            let inner = parts.iter().filter(|_| fits(*kind, *field)).find_map(|(a, b)| s.strip_prefix(a.as_str())?.strip_suffix(b.as_str()));
            if let Some(inner) = inner {
                let mut n = n.clone();
                for (_, p) in n.vars.iter_mut().filter(|(_, p)| *p == Part::Plain(GAP.into())) {
                    *p = Part::Plain(inner.into());
                }
                return Some((n, false));
            }
        }
        // Kopie eines mitgelieferten Eintrags; die Kopie von etwas Eigenem bleibt, wie sie ist
        if f == NAME {
            for (a, b) in &self.copies {
                let Some(inner) = s.strip_prefix(a.as_str()).and_then(|r| r.strip_suffix(b.as_str())).filter(|i| !i.is_empty()) else { continue };
                if let Some((n, inch)) = self.find(k, f, inner, x, tx) {
                    return Some((Name::new(Part::Key("lib.copyName".into()), vec![("name", Part::Name(Box::new(n)))]), inch));
                }
            }
        }
        None
    }

    /// Namen, die das Programm aus den Maßen des Fräsers macht: der Vorschlag im Werkzeug-Fenster und die Platinenbohrer
    fn made_up(&self, s: &str, x: &Value) -> Option<(Name, bool)> {
        let ty = text(x, "type");
        let mut from: Vec<Name> = vec![];
        if self.types.get(ty).is_some_and(|l| l.iter().any(|t| s.contains(t.as_str()))) {
            from.push(libdata::auto_recipe(x));
        }
        if ty == "drill" {
            from.push(crate::pcbcore::drill_recipe(libdata::num(x, "diameter")));
        }
        let same = |n: &Name| [false, true].into_iter().find(|&inch| self.texts.iter().any(|tx| n.say_in(tx, inch) == s));
        from.into_iter().find_map(|n| same(&n).map(|inch| (n, inch)))
    }

    fn follow(&self, k: Option<Kind>, x: &mut Value, tx: &Texts) {
        for (f, field) in FIELDS.iter().enumerate() {
            let Some(s) = x.get(*field).and_then(Value::as_str).filter(|s| !s.is_empty()) else { continue };
            let Some(new) = self.find(k, f, s, x, tx).map(|(n, inch)| n.say_in(tx, inch)).filter(|n| n != s) else { continue };
            x[*field] = json!(new);
        }
    }
}

fn table() -> Arc<Table> {
    static T: RwLock<Option<Arc<Table>>> = RwLock::new(None);
    let now = crate::langpack::rev();
    if let Some(t) = T.read().ok().and_then(|t| t.clone()).filter(|t| t.packs == now) {
        return t;
    }
    let t = Arc::new(Table::new(now));
    if let Ok(mut w) = T.write() {
        *w = Some(t.clone());
    }
    t
}

/// Eintrag der Bibliothek `k` (None = egal welcher) mit seinen mitgelieferten Texten in der Sprache `lang`
pub fn follow(k: Option<Kind>, x: &mut Value, lang: &str) {
    let t = table();
    if let Some(tx) = t.texts(lang) {
        t.follow(k, x, tx);
    }
}
/// dasselbe für eine ganze Liste
pub fn follow_all(k: Kind, list: &mut [Value], lang: &str) {
    let t = table();
    if let Some(tx) = t.texts(lang) {
        list.iter_mut().for_each(|x| t.follow(Some(k), x, tx));
    }
}
/// Material mit oder ohne Dicke („Pappel-Sperrholz 3 mm“) in der Sprache `lang`; was jemand selbst benannt hat, bleibt so
pub fn material(s: &str, lang: &str) -> String {
    let t = table();
    let Some(tx) = t.texts(lang) else { return s.into() };
    let say = |m: &str| t.find(Some(Kind::Laser), MATERIAL, m, &Value::Null, tx).map(|(n, inch)| n.say_in(tx, inch));
    if let Some(n) = say(s) {
        return n;
    }
    let mut at = s.rmatch_indices(' ').map(|(i, _)| i);
    let thick = |i: usize| s[i..].strip_suffix(" mm").is_some_and(|d| d.trim().parse::<f64>().is_ok());
    match at.nth(1).filter(|&i| thick(i)).and_then(|i| say(&s[..i]).map(|n| n + &s[i..])) {
        Some(n) => n,
        None => s.into(),
    }
}
/// Sprache der Namen in G-Code-Kommentaren: Chinesisch kann keine Steuerung lesen (wie `Texts::gc_raw`)
pub fn gcode_lang(lang: &str) -> &str {
    if lang == "zh" { "en" } else { lang }
}
/// Liste für den G-Code: Namen in der Sprache der Meldungen, dazu `gcName`, wenn der Kommentar einen anderen braucht
pub fn for_gcode(k: Kind, list: &mut [Value], lang: &str) {
    follow_all(k, list, lang);
    if gcode_lang(lang) == lang {
        return;
    }
    for x in list {
        let mut c = x.clone();
        follow(Some(k), &mut c, gcode_lang(lang));
        if c["name"] != x["name"] {
            x["gcName"] = c["name"].take();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(k: Kind, x: Value, lang: &str) -> Value {
        let mut x = x;
        follow(Some(k), &mut x, lang);
        x
    }

    /// Jeder mitgelieferte Name geht aus jeder Sprache in jede andere – mit denselben Texten wie im Fenster
    #[test]
    fn every_shipped_name_goes_from_every_language_to_every_other() {
        let all: Vec<Texts> = LANGS.iter().map(|(l, _)| Texts::new(l)).collect();
        let list = names();
        assert!(list.len() > 150, "{}", list.len());
        for (k, f, n) in &list {
            for a in &all {
                for b in &all {
                    let x = named(*k, json!({ (FIELDS[*f]): n.say_in(a, false) }), &b.lang);
                    assert_eq!(x[FIELDS[*f]], json!(n.say_in(b, false)), "{k:?} {} → {}: {n:?}", a.lang, b.lang);
                }
            }
        }
    }

    #[test]
    fn own_names_stay_as_they_are() {
        for s in ["Mein Schneiden", "Schneiden 2", "schneiden", "Birke", "Birke (Kopie)", "C00", "1234 C01", "?", "3 mm"] {
            for k in libdata::KINDS {
                assert_eq!(named(k, json!({ "name": s, "notes": s, "type": "endmill", "diameter": 3 }), "zh"), json!({ "name": s, "notes": s, "type": "endmill", "diameter": 3 }));
            }
        }
        // „Bohrer“ ist ein mitgelieferter Name der Drehbank, in der Fräs-Bibliothek hat ihn jemand selbst getippt
        assert_eq!(named(Kind::Tools, json!({ "name": "Bohrer", "type": "drill", "diameter": 5 }), "en")["name"], "Bohrer");
        assert_eq!(named(Kind::Lathe, json!({ "name": "Bohrer" }), "en")["name"], "Drill");
        // unbekannte Sprache: nichts anfassen
        assert_eq!(named(Kind::Laser, json!({ "name": "Schneiden" }), "xx")["name"], "Schneiden");
    }

    #[test]
    fn copies_and_made_up_names_follow_too() {
        let (de, zh) = (Texts::new("de"), Texts::new("zh"));
        let name = |k, x: Value, l| named(k, x, l)["name"].as_str().unwrap().to_string();
        assert_eq!(name(Kind::Laser, json!({ "name": "Schneiden (Kopie)" }), "en"), "Cut (copy)");
        assert_eq!(name(Kind::Laser, json!({ "name": "切割（副本）（副本）" }), "de"), "Schneiden (Kopie) (Kopie)");
        let t = json!({ "type": "endmill", "diameter": 6, "flutes": 2, "name": "" });
        let with = |n: String| {
            let mut x = t.clone();
            x["name"] = json!(n);
            x
        };
        assert_eq!(name(Kind::Tools, with(libdata::auto_name(&t, &de)), "zh"), libdata::auto_name(&t, &zh));
        // der Name passt nicht mehr zu den Maßen: dann hat ihn jemand so gelassen
        assert_eq!(name(Kind::Tools, with("5 mm Schaftfräser 2-schneidig".into()), "zh"), "5 mm Schaftfräser 2-schneidig");
        let d = crate::pcbcore::drill_spec(0.8, &de);
        assert_eq!(name(Kind::Tools, d, "en"), "PCB drill 0.80 mm");
    }

    #[test]
    fn notes_and_materials_of_presets_follow() {
        let (de, en) = (Texts::new("de"), Texts::new("en"));
        let table = crate::libpresets::laser_table();
        let p = table["presets"].as_array().unwrap().iter().find(|p| text(p, "id") == "ply3c").unwrap();
        let (a, b) = (crate::libpresets::laser_layer(p, "co2", 40.0, &de).unwrap(), crate::libpresets::laser_layer(p, "co2", 40.0, &en).unwrap());
        assert_ne!(a, b);
        assert_eq!(named(Kind::Laser, a, "en"), b);
        let p = &crate::libpresets::plasma_table()["presets"][3];
        assert_eq!(named(Kind::Plasma, crate::libpresets::plasma_cut(p, &de), "en"), crate::libpresets::plasma_cut(p, &en));
    }

    #[test]
    fn materials_with_a_thickness_follow_too() {
        assert_eq!(material("Pappel-Sperrholz", "en"), "Poplar plywood");
        assert_eq!(material("Pappel-Sperrholz 4 mm", "en"), "Poplar plywood 4 mm");
        assert_eq!(material("Poplar plywood 0.8 mm", "de"), "Pappel-Sperrholz 0.8 mm");
        for own in ["Birke 4 mm", "Pappel-Sperrholz 4 cm", "Pappel-Sperrholz rot mm", "4 mm", " mm", "", "ż 3 mm"] {
            assert_eq!(material(own, "en"), own);
        }
    }

    #[test]
    fn comments_for_the_machine_stay_readable() {
        let mut l = vec![json!({ "name": "Schneiden" }), json!({ "name": "Birke" })];
        for_gcode(Kind::Laser, &mut l, "zh");
        assert_eq!(l, vec![json!({ "name": "切割", "gcName": "Cut" }), json!({ "name": "Birke" })]);
        let mut l = vec![json!({ "name": "切割" })];
        for_gcode(Kind::Laser, &mut l, "fr");
        assert_eq!(l, vec![json!({ "name": "Découpe" })]);
    }

    /// Die Sprachdateien werden nur überflogen: dabei darf kein gebrauchter Text fehlen
    #[test]
    fn the_quick_reader_finds_the_same_texts() {
        for (l, _) in LANGS {
            let (quick, whole) = (Texts::some(l, &want), crate::texts::parse(l));
            let keys: Vec<&String> = whole.keys().filter(|k| want(k)).collect();
            assert!(keys.len() > 150, "{l}: {}", keys.len());
            for k in keys {
                assert_eq!(Some(quick.raw(k).as_str()), whole[k].as_str(), "{l}: {k}");
            }
        }
    }
}
