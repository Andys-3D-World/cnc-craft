//! EIGENE SPRACHPAKETE wie src/i18n/i18n.ts (addCustomLanguage, cleanPack, translationTemplate) und src-ui/languageh.rs:
//! JSON-Datei mit "_code" und "_name" laden, Vorlage für Übersetzer speichern. Gespeichert unter demselben Schlüssel wie
//! in der App (`cnc_craft_custom_languages`), aber nur in der eigenen Datei des Programms.
//!
//! Jeder Text eines Pakets läuft durch `safe_text`: nur <b>, </b> und <br> bleiben, jedes andere „<“ wird „‹“, " wird ” –
//! dieselben Regeln wie in der App, beim Laden der Datei UND beim Lesen aus dem Speicher.
use crate::rpanel::store_keys;
use crate::settings::Settings;
use crate::texts::{self, Texts};
use crate::App;
use eframe::egui;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{OnceLock, RwLock};

pub const KEY: &str = "cnc_craft_custom_languages";
/// längster Text (UTF-16-Einheiten wie `slice(0, 4000)`)
const MAX_TEXT: usize = 4000;
/// größte Datei
const MAX_FILE: u64 = 8 * 1024 * 1024;

type Pack = Map<String, Value>;
fn packs() -> &'static RwLock<BTreeMap<String, Pack>> {
    static P: OnceLock<RwLock<BTreeMap<String, Pack>>> = OnceLock::new();
    P.get_or_init(Default::default)
}

/// `/<(?!\/?b>|br\s*\/?>)/gi` → „‹“, `"` → „”“
pub fn safe_text(v: &str) -> String {
    let allowed = |rest: &str| {
        let l: String = rest.chars().take(64).collect::<String>().to_ascii_lowercase();
        if l.starts_with("b>") || l.starts_with("/b>") {
            return true;
        }
        let Some(r) = l.strip_prefix("br") else { return false };
        let r = r.trim_start_matches(crate::gcodesim::js_space);
        r.strip_prefix('/').unwrap_or(r).starts_with('>')
    };
    let mut out = String::with_capacity(v.len());
    for (i, c) in v.char_indices() {
        match c {
            '<' if !allowed(&v[i + 1..]) => out.push('‹'),
            '"' => out.push('”'),
            c => out.push(c),
        }
    }
    out
}

fn cut(s: String) -> String {
    let mut n = 0;
    match s.char_indices().find(|(_, c)| {
        n += c.len_utf16();
        n > MAX_TEXT
    }) {
        Some((i, _)) => s[..i].to_string(),
        None => s,
    }
}

/// cleanPack: nur Texte, jeder bereinigt
pub fn clean(v: &Value) -> Pack {
    v.as_object().map(|m| m.iter().filter_map(|(k, t)| Some((k.clone(), Value::from(cut(safe_text(t.as_str()?)))))).collect()).unwrap_or_default()
}

/// `/^[a-z]{2,3}(-[a-z0-9]{2,8})?$/`
pub fn code_ok(c: &str) -> bool {
    let (a, b) = match c.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (c, None),
    };
    (2..=3).contains(&a.len())
        && a.bytes().all(|x| x.is_ascii_lowercase())
        && b.is_none_or(|b| (2..=8).contains(&b.len()) && b.bytes().all(|x| x.is_ascii_lowercase() || x.is_ascii_digit()))
}

/// addCustomLanguage: (Kennung, Paket über die eingebaute Sprache gelegt); Fehler = Text-Schlüssel
pub fn read(text: &str) -> Result<(String, Pack), &'static str> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "lang.errInvalidJson")?;
    let (Some(code), Some(_)) = (v["_code"].as_str(), v["_name"].as_str()) else { return Err("lang.errMissingCode") };
    let code = code.trim().to_lowercase();
    if !code_ok(&code) {
        return Err("lang.errMissingCode");
    }
    let mut pack = if texts::LANGS.iter().any(|(c, _)| *c == code) { texts::parse(&code) } else { Map::new() };
    pack.extend(clean(&v));
    Ok((code, pack))
}

/// Pakete aus den Einstellungen (loadCustom) – beim Start
pub fn load(st: &Settings) {
    let mut out = BTreeMap::new();
    if let Some(Value::Object(m)) = st.json(KEY) {
        for (code, d) in m {
            if code_ok(&code) && d.is_object() {
                out.insert(code, clean(&d));
            }
        }
    }
    if let Ok(mut p) = packs().write() {
        *p = out;
    }
    REV.fetch_add(1, Ordering::Relaxed);
}
/// zählt mit, wie oft die Pakete neu gelesen wurden (shipnames.rs merkt sich Namen daraus)
static REV: AtomicU32 = AtomicU32::new(0);
pub fn rev() -> u32 {
    REV.load(Ordering::Relaxed)
}
/// Kennungen der eigenen Pakete
pub fn codes() -> Vec<String> {
    packs().read().map(|p| p.keys().cloned().collect()).unwrap_or_default()
}

/// Texte eines Pakets (None = kein eigenes mit dieser Kennung)
pub fn get(code: &str) -> Option<Pack> {
    packs().read().ok()?.get(code).cloned()
}

pub struct Lang {
    pub code: String,
    pub name: String,
    /// Vollständigkeit in % (gemessen an Deutsch)
    pub complete: u32,
}
impl Lang {
    pub fn label(&self) -> String {
        if self.complete < 100 {
            format!("{} ({}%)", self.name, self.complete)
        } else {
            self.name.clone()
        }
    }
}

/// eingebaute Sprachen und eigene Pakete (availableLanguages)
pub fn list() -> Vec<Lang> {
    let mut v: Vec<Lang> = texts::LANGS.iter().map(|(c, n)| Lang { code: c.to_string(), name: n.to_string(), complete: 100 }).collect();
    let Ok(p) = packs().read() else { return v };
    if p.is_empty() {
        return v;
    }
    let de = texts::parse("de");
    let keys: Vec<&String> = de.keys().filter(|k| !k.starts_with('_')).collect();
    for (code, d) in p.iter() {
        let have = keys.iter().filter(|k| d.get(**k).and_then(Value::as_str).is_some_and(|s| !s.is_empty())).count();
        let name = d.get("_name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(code).chars().filter(|c| !c.is_control()).take(40).collect();
        let l = Lang { code: code.clone(), name, complete: (have as f64 / keys.len().max(1) as f64 * 100.0).round() as u32 };
        match v.iter_mut().find(|x| x.code == *code) {
            Some(x) => *x = l,
            None => v.push(l),
        }
    }
    v
}

pub fn known(code: &str) -> bool {
    texts::LANGS.iter().any(|(c, _)| *c == code) || packs().read().is_ok_and(|p| p.contains_key(code))
}

/// Vorlage: alle Schlüssel mit dem Text der Sprache, sonst Englisch (translationTemplate)
pub fn template(tx: &Texts, name: &str) -> String {
    let mut out = Map::new();
    out.insert("_code".into(), json!(tx.lang));
    out.insert("_name".into(), json!(name));
    out.insert("_author".into(), json!(""));
    for k in tx.en_keys().into_iter().filter(|k| !k.starts_with('_')) {
        out.insert(k.to_string(), json!(tx.raw(k)));
    }
    serde_json::to_string_pretty(&Value::Object(out)).unwrap_or_default()
}

/// Auswahl der Sprache: Sprachen, darunter „Sprachpaket laden…“ und „Vorlage speichern…“
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Lang(String),
    Load,
    Template,
}

/// Liste im Auswahlfeld (Kopfleiste und Einrichten → Programm); `id` = Kennung des Felds
pub fn combo(ui: &mut egui::Ui, tx: &Texts, id: &str, width: f32, font: Option<egui::FontId>) -> Option<Pick> {
    let mut pick = None;
    // je Bild nur bei offener Liste alles zählen: der Name der gewählten Sprache reicht sonst
    let shown = match get(&tx.lang) {
        Some(p) => p.get("_name").and_then(Value::as_str).unwrap_or(&tx.lang).chars().take(40).collect(),
        None => texts::LANGS.iter().find(|l| l.0 == tx.lang).map(|l| l.1).unwrap_or("English").to_string(),
    };
    let mut shown = egui::RichText::new(shown);
    if let Some(f) = font {
        shown = shown.font(f);
    }
    crate::controls::combo(id)
        .width(width)
        .selected_text(shown)
        .height(400.0)
        .show_ui(ui, |ui| {
            for l in list() {
                if ui.selectable_label(l.code == tx.lang, l.label()).clicked() {
                    pick = Some(Pick::Lang(l.code));
                }
            }
            ui.separator();
            if ui.selectable_label(false, tx.t("lang.load")).clicked() {
                pick = Some(Pick::Load);
            }
            if ui.selectable_label(false, tx.t("lang.template")).clicked() {
                pick = Some(Pick::Template);
            }
        })
        .response
        .on_hover_text(tx.t("nat.lang"));
    pick
}

impl App {
    pub(crate) fn lang_pick(&mut self, p: Pick) {
        match p {
            Pick::Lang(l) => {
                if l != self.tx.lang {
                    self.tx = Texts::new(&l);
                    self.store_lang();
                }
            }
            Pick::Load => self.lang_load(),
            Pick::Template => self.lang_template(),
        }
    }

    fn lang_err(&mut self, e: String) {
        self.log(format!("{} {e}", self.tx.t("log.error")));
    }

    /// „Sprachpaket laden…“
    fn lang_load(&mut self) {
        let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("lang.load")).add_filter("JSON", &["json"]).pick_file() else { return };
        if std::fs::metadata(&p).is_ok_and(|m| m.len() > MAX_FILE) {
            return self.lang_err(self.tx.t("lang.errInvalidJson"));
        }
        let text = match std::fs::read(&p) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => return self.lang_err(e.to_string()),
        };
        let (code, pack) = match read(&text) {
            Ok(x) => x,
            Err(k) => return self.lang_err(self.tx.t(k)),
        };
        let name = pack.get("_name").and_then(Value::as_str).unwrap_or(&code).to_string();
        let mut all = match Settings::load().json(KEY) {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        };
        all.insert(code.clone(), Value::Object(pack));
        store_keys(self, &[(KEY, Value::Object(all).to_string())]);
        load(&Settings::load());
        self.tx = Texts::new(&code);
        self.store_lang();
        self.log(self.tx.tv("lang.loaded", &[("name", name)]));
    }

    /// „Übersetzungs-Vorlage speichern…“
    fn lang_template(&mut self) {
        let file = format!("cnc-craft-{}.json", self.tx.lang);
        let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("lang.template")).set_file_name(file).add_filter("JSON", &["json"]).save_file() else { return };
        let name = list().into_iter().find(|l| l.code == self.tx.lang).map_or_else(|| self.tx.lang.clone(), |l| l.name);
        match std::fs::write(&p, template(&self.tx, &name)) {
            Ok(()) => self.log(self.tx.tv("lang.templateSaved", &[("p", p.display().to_string())])),
            Err(e) => self.lang_err(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_bold_and_breaks_stay() {
        assert_eq!(safe_text("a <b>x</b><br>y<br/>z<BR  />"), "a <b>x</b><br>y<br/>z<BR  />");
        assert_eq!(safe_text("<script>alert(\"1\")</script>"), "‹script>alert(”1”)‹/script>");
        assert_eq!(safe_text("<b onclick=x>a</b> 1 < 2 <"), "‹b onclick=x>a</b> 1 ‹ 2 ‹");
        assert_eq!(safe_text("<br onload=1><<b>"), "‹br onload=1>‹<b>");
        assert_eq!(cut("ä".repeat(5000)).chars().count(), 4000);
        let c = clean(&json!({ "a": "<i>", "b": 5, "c": null }));
        assert_eq!(Value::Object(c), json!({ "a": "‹i>" }));
    }

    #[test]
    fn packs_need_a_code_and_a_name() {
        assert_eq!(read("no").err(), Some("lang.errInvalidJson"));
        assert_eq!(read("[]").err(), Some("lang.errMissingCode"));
        assert_eq!(read(r#"{"_code":"../x","_name":"y"}"#).err(), Some("lang.errMissingCode"));
        for (c, ok) in [("pt", true), ("pt-br", true), ("p", false), ("PT", false), ("abcd", false), ("pt-", false), ("pt-b!", false)] {
            assert_eq!(code_ok(c), ok, "{c}");
        }
        // eingebaute Sprache verbessern: der Rest bleibt
        let (c, p) = read(r#"{"_code":" DE ","_name":"Deutsch 2","lang.load":"X"}"#).unwrap();
        assert_eq!((c.as_str(), p["lang.load"].as_str()), ("de", Some("X")));
        assert!(p.len() > 1000);
    }

    #[test]
    fn a_loaded_pack_is_a_language_and_falls_back_to_english() {
        let st = Settings::from_map([(KEY.to_string(), r#"{"qqq":{"_code":"qqq","_name":"Test","lang.load":"<u>ja</u>"},"B@D":{"a":"b"}}"#.to_string())].into_iter().collect());
        load(&st);
        assert!(known("qqq") && !known("B@D") && known("de"));
        let tx = Texts::new("qqq");
        assert_eq!(tx.lang, "qqq");
        assert_eq!(tx.t("lang.load"), "‹u>ja‹/u>");
        assert_eq!(tx.t("lang.template"), Texts::new("en").t("lang.template"));
        let l = list();
        let l = l.iter().find(|l| l.code == "qqq").unwrap();
        assert!(l.complete < 5 && l.label().contains('%'));
        // Vorlage lässt sich wieder laden
        let (c, p) = read(&template(&tx, "Test")).unwrap();
        assert_eq!((c.as_str(), p["_name"].as_str()), ("qqq", Some("Test")));
        assert!(p.len() > 1000);
    }
}
