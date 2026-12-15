//! EIGENE SCHRIFTEN im Probestück – wie addFontFiles/addCustomFont/removeUserFont in src/editor/fonts.ts und
//! pickFromZip/isFontBytes/readFontInfo in src/editor/fontFile.ts. Aufbewahrt wird mit user_fonts.rs der App (unverändert
//! eingebunden), aber im eigenen Ordner des Probestücks (neben trial-settings.json, Unterordner „fonts/“), nie im Ordner
//! der App. WOFF/WOFF2 werden wie in der App unverändert aufbewahrt und beim Benutzen ausgepackt (woff.rs).
use crate::user_fonts::{self, UserFont};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

/// Ordner des Probestücks (dort liegt auch trial-settings.json)
pub fn base() -> Option<PathBuf> {
    crate::natstore::path().and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

fn state() -> &'static Mutex<Option<Vec<UserFont>>> {
    static S: OnceLock<Mutex<Option<Vec<UserFont>>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(None))
}

/// gespeicherte Schriften (einmal gelesen, nach Hinzufügen/Löschen neu)
pub fn list() -> Vec<UserFont> {
    let Ok(mut s) = state().lock() else { return vec![] };
    if s.is_none() {
        *s = Some(base().map(|b| user_fonts::list(&b)).unwrap_or_default());
    }
    s.clone().unwrap_or_default()
}

pub(crate) fn reload() {
    if let Ok(mut s) = state().lock() {
        *s = None;
    }
}

/// Namen der eigenen Schriften (customFontNames)
pub fn names() -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for f in list() {
        if !out.contains(&f.name) {
            out.push(f.name);
        }
    }
    out
}

/// Schrift nach Name, sonst nach Dateiname (findUser), ohne Groß/klein
pub fn find(name: &str) -> Option<UserFont> {
    let l = name.to_lowercase();
    let all = list();
    all.iter().find(|f| f.name.to_lowercase() == l).or_else(|| all.iter().find(|f| f.alias.to_lowercase() == l)).cloned()
}

/// Inhalt einer eigenen Schrift (für fontlib::resolve); bleibt im Speicher
pub fn bytes_of(name: &str) -> Option<Arc<Vec<u8>>> {
    static C: OnceLock<Mutex<std::collections::HashMap<String, Arc<Vec<u8>>>>> = OnceLock::new();
    let f = find(name)?;
    let c = C.get_or_init(Default::default);
    if let Some(b) = c.lock().ok().and_then(|m| m.get(&f.id).cloned()) {
        return Some(b);
    }
    let d = user_fonts::read(&base()?, &f.id).ok()?;
    let d = crate::woff::unpack(&d)?.into_owned();
    crate::textshape::check_font(&d).ok()?;
    let b = Arc::new(d);
    if let Ok(mut m) = c.lock() {
        m.insert(f.id.clone(), b.clone());
    }
    Some(b)
}

/// isFontBytes
pub fn is_font_bytes(b: &[u8]) -> bool {
    b.len() >= 100 && matches!(&b[..4], b"wOFF" | b"wOF2" | b"OTTO" | b"true" | [0, 1, 0, 0])
}

/// Name einer Schrift wie addCustomFont: Familie + Schnitt (außer „Regular“), sonst Dateiname; gleich wie eine
/// mitgelieferte → „ 2“ dahinter. Zweiter Wert = Dateiname ohne Endung (alias). Err = keine Schrift, die das Probestück
/// zeichnen kann.
pub fn name_for(file: &str, data: &[u8]) -> Result<(String, String), ()> {
    let leaf = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let stem = match leaf.rfind('.') {
        Some(i) => &leaf[..i],
        None => leaf,
    };
    let base = if stem.trim().is_empty() { "Font".to_string() } else { stem.trim().to_string() };
    if !is_font_bytes(data) {
        return Err(());
    }
    let data = crate::woff::unpack(data).ok_or(())?;
    let face = ttf_parser::Face::parse(&data, 0).map_err(|_| ())?;
    crate::textshape::check_font(&data).map_err(|_| ())?;
    let tidy = |s: Option<String>| -> String { s.unwrap_or_default().chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(80).collect() };
    let family = tidy(name_of(&face, 16).or_else(|| name_of(&face, 1)));
    let style = tidy(name_of(&face, 17).or_else(|| name_of(&face, 2)));
    let mut name = if family.is_empty() {
        base.clone()
    } else if !style.is_empty() && !style.eq_ignore_ascii_case("regular") {
        format!("{family} {style}")
    } else {
        family
    };
    if crate::fontlib::find_bundled(&name).is_some() {
        name += " 2";
    }
    Ok((name, base))
}

/// Namen aus der name-Tabelle: Windows Englisch bevorzugt, sonst der erste (readFontInfo)
fn name_of(face: &ttf_parser::Face, id: u16) -> Option<String> {
    let mut first = None;
    for n in face.names() {
        if n.name_id != id {
            continue;
        }
        let Some(s) = n.to_string() else { continue };
        if n.platform_id == ttf_parser::PlatformId::Windows && n.language_id == 0x409 {
            return Some(s);
        }
        if first.is_none() {
            first = Some(s);
        }
    }
    first
}

/// pickFromZip: Schriftdateien ohne __MACOSX/versteckte; variable statt einzelner Schnitte, sonst ohne „static/“; höchstens 40
pub fn pick_from_zip(names: &[String]) -> Vec<String> {
    let low = |n: &str| n.to_lowercase();
    let hidden = |n: &str| n.starts_with("__MACOSX") || n.starts_with('.') || n.contains("/__MACOSX") || n.contains("/.");
    let fonts: Vec<&String> = names.iter().filter(|n| [".ttf", ".otf", ".woff", ".woff2"].iter().any(|e| low(n).ends_with(e)) && !hidden(n)).collect();
    let is_var = |n: &str| {
        let l = low(n);
        l.contains("variable") || l.find('[').is_some_and(|i| l[i..].find(']').is_some_and(|j| l[i..i + j].contains("wght")))
    };
    let is_static = |n: &str| {
        let l = low(n);
        l.starts_with("static/") || l.contains("/static/")
    };
    let vari: Vec<&String> = fonts.iter().copied().filter(|n| is_var(n)).collect();
    let base: Vec<&String> = if !vari.is_empty() {
        vari
    } else if fonts.iter().any(|n| !is_static(n)) {
        fonts.iter().copied().filter(|n| !is_static(n)).collect()
    } else {
        fonts
    };
    base.into_iter().take(40).cloned().collect()
}

/// Dateien (Schriften oder ZIP) aufnehmen (addFontFiles): Namen der neuen Schriften und Zahl der unlesbaren Dateien
pub fn add_files(files: Vec<(String, Vec<u8>)>) -> (Vec<String>, usize) {
    let Some(dir) = base() else { return (vec![], files.len()) };
    let mut names: Vec<String> = vec![];
    let mut bad = 0;
    let one = |file: &str, data: &[u8], names: &mut Vec<String>| -> bool {
        let Ok((name, alias)) = name_for(file, data) else { return false };
        match user_fonts::add(&dir, &name, &alias, data) {
            Ok(f) => {
                names.push(f.name);
                true
            }
            Err(_) => false,
        }
    };
    for (name, data) in files {
        if name.to_lowercase().ends_with(".zip") {
            let Ok(items) = crate::zipread::directory(&data) else {
                bad += 1;
                continue;
            };
            let all: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
            let want = pick_from_zip(&all);
            let pick: Vec<usize> = items.iter().enumerate().filter(|(_, i)| i.cand && want.contains(&i.name)).map(|(k, _)| k).collect();
            let got = crate::zipread::files(&data, &pick, 40, user_fonts::MAX_BYTES, 200 * 1024 * 1024).unwrap_or_default();
            if got.is_empty() {
                bad += 1;
            }
            for (n, d) in got {
                if !one(&n, &d, &mut names) {
                    bad += 1;
                }
            }
        } else if !one(&name, &data, &mut names) {
            bad += 1;
        }
    }
    reload();
    let mut uniq: Vec<String> = vec![];
    for n in names {
        if !uniq.contains(&n) {
            uniq.push(n);
        }
    }
    (uniq, bad)
}

/// Schriftdateien wählen und aufnehmen (add_fonts in src-ui/fonth.rs, Schriftfeld in fontpick.rs): neue Namen und Zahl der
/// unlesbaren Dateien; None = Dialog abgebrochen
pub fn choose_and_add(title: &str, filter: &str) -> Option<(Vec<String>, usize)> {
    let files = crate::filedlg::FileDialog::new().set_title(title).add_filter(filter, &["ttf", "otf", "woff", "woff2", "zip", "TTF", "OTF", "WOFF", "WOFF2", "ZIP"]).pick_files()?;
    let mut read: Vec<(String, Vec<u8>)> = vec![];
    let mut unreadable = 0;
    for p in files {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        match std::fs::metadata(&p).ok().filter(|m| m.len() as usize <= user_fonts::MAX_BYTES * 10).and_then(|_| std::fs::read(&p).ok()) {
            Some(d) => read.push((name, d)),
            None => unreadable += 1,
        }
    }
    let (names, bad) = add_files(read);
    Some((names, bad + unreadable))
}

/// eigene Schrift löschen (removeUserFont)
pub fn remove(name: &str) -> Result<(), String> {
    let f = find(name).ok_or_else(|| "not found".to_string())?;
    let r = user_fonts::remove(&base().ok_or_else(|| "no folder".to_string())?, &f.id);
    reload();
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_pick_like_the_app() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(pick_from_zip(&s(&["Roboto[wdth,wght].ttf", "static/Roboto-Bold.ttf", "OFL.txt"])), s(&["Roboto[wdth,wght].ttf"]));
        assert_eq!(pick_from_zip(&s(&["A/static/A-Bold.ttf", "A/A-Regular.otf", "__MACOSX/._A.ttf", "A/.hidden.ttf"])), s(&["A/A-Regular.otf"]));
        assert_eq!(pick_from_zip(&s(&["static/B.ttf", "static/C.woff2"])), s(&["static/B.ttf", "static/C.woff2"]));
    }

    #[test]
    fn names_from_the_font_file() {
        let Some(root) = crate::fontlib::root() else { return };
        let d = std::fs::read(root.join("lobster/Lobster-Regular.ttf")).unwrap();
        assert!(is_font_bytes(&d));
        // gleich wie eine mitgelieferte Schrift: „ 2“ dahinter, Dateiname als zweiter Name
        assert_eq!(name_for("x/Lobster-Regular.ttf", &d), Ok(("Lobster 2".to_string(), "Lobster-Regular".to_string())));
        assert_eq!(name_for("a.ttf", b"no font at all"), Err(()));
        let mut woff = d.clone();
        woff[..4].copy_from_slice(b"wOFF");
        assert_eq!(name_for("a.woff", &woff), Err(()), "broken packed font");
        let w = std::fs::read(root.join("reliefsingleline/ReliefSingleLineOutline-Regular.woff2")).unwrap();
        // gepackt lesbar; diese Datei nennt sich selbst nur „.“
        assert_eq!(name_for("Relief.woff2", &w), Ok((".".to_string(), "Relief".to_string())));
    }
}
