//! SCHRIFTEN FÜR DAS TEXT-WERKZEUG (Probestück) – wie resolveFont in src/editor/fonts.ts:
//! 1. die 112 mitgelieferten freien Schriften (Tabelle aus core/src/fonttable.rs, Dateien in public/fonts/<name>/ mit
//!    ihrer Lizenz daneben). Sie werden zur Laufzeit aus dem Ordner des Programms gelesen (nicht ins Programm eingebaut,
//!    16 MB): gesucht wird von der Programmdatei und vom aktuellen Ordner aus nach oben,
//! 2. Systemschriften über core/src/fonts.rs – nur Dateien, die es selbst beim Durchsuchen gefunden hat,
//! 3. „Relief SingleLine“ steckt in singleline.rs,
//! 4. eigene Schriftdateien (userfonts.rs) – vor den Systemschriften.
//! Fehlt die gewünschte Schrift, kommt die Ersatzschrift (Open Sans) und `missing` ist gesetzt.
//! Gelesene Dateien bleiben im Speicher (je Datei einmal); die Systemliste sucht ein eigener Faden, damit das Fenster
//! nicht hängt.
use crate::fonts::{self as sys, SysFont};
use crate::textshape::{self, FontSrc, TextParams, Traced, FALLBACK_FONT, SINGLE_LINE_FONT};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Reihenfolge der Arten in der Liste (wie die Schriftauswahl der App)
pub const CATS: [&str; 7] = ["sans", "serif", "script", "stencil", "display", "mono", "single"];
/// an dieser Datei wird der Schrift-Ordner erkannt
const MARK: &str = "opensans/OpenSans-Variable.ttf";

#[derive(Clone, Debug)]
pub struct Bundled {
    pub family: String,
    pub cat: String,
    /// unter public/fonts/
    pub file: String,
    /// eigene Fett-Datei
    pub bold: Option<String>,
}

/// die mitgelieferten Schriften (Tabelle der App)
pub fn bundled() -> &'static [Bundled] {
    static B: OnceLock<Vec<Bundled>> = OnceLock::new();
    B.get_or_init(|| {
        let v = crate::fonttable::bundled().unwrap_or_default();
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| {
                Some(Bundled {
                    family: x["family"].as_str()?.to_string(),
                    cat: x["cat"].as_str().unwrap_or("sans").to_string(),
                    file: x["file"].as_str()?.to_string(),
                    bold: x["bold"].as_str().map(String::from),
                })
            })
            .collect()
    })
}

pub fn find_bundled(family: &str) -> Option<&'static Bundled> {
    let low = family.trim().to_lowercase();
    bundled().iter().find(|b| b.family.to_lowercase() == low)
}

/// Ordner `public/fonts` über einem der Startpunkte (der Startpunkt selbst und alle Ordner darüber)
pub fn find_root(starts: &[PathBuf]) -> Option<PathBuf> {
    for s in starts {
        for dir in s.ancestors() {
            let f = dir.join("public").join("fonts");
            if f.join(MARK).is_file() {
                return Some(f);
            }
        }
    }
    None
}

/// Schrift-Ordner des Programms (einmal gesucht): von der Programmdatei aus (native/target/release → Projektordner), dann
/// vom aktuellen Ordner aus
pub fn root() -> Option<&'static Path> {
    static R: OnceLock<Option<PathBuf>> = OnceLock::new();
    R.get_or_init(|| {
        let mut starts = Vec::new();
        if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
            // installiert: macOS …/Contents/Resources, Linux …/usr/lib/CNC Craft (AppImage, .deb), Windows neben der .exe
            starts.push(d.join("../Resources"));
            starts.push(d.join("../lib/CNC Craft"));
            starts.push(d);
        }
        if let Ok(d) = std::env::current_dir() {
            starts.push(d);
        }
        find_root(&starts)
    })
    .as_deref()
}

type Cache = Mutex<HashMap<String, Arc<Vec<u8>>>>;
fn cache() -> &'static Cache {
    static C: OnceLock<Cache> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Schriftdatei lesen und prüfen (lesbar, mit Zeichen und Umrissen); bleibt danach im Speicher
pub fn read_font(path: &Path) -> Result<Arc<Vec<u8>>, String> {
    let key = path.to_string_lossy().to_string();
    if let Some(b) = cache().lock().ok().and_then(|c| c.get(&key).cloned()) {
        return Ok(b);
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))?;
    textshape::check_font(&bytes)?;
    let b = Arc::new(bytes);
    if let Ok(mut c) = cache().lock() {
        c.insert(key, b.clone());
    }
    Ok(b)
}

// ------------------------------------------------------------------ Systemschriften

/// gefundene Systemschriften: alle Schnitte und die Namen der Familien (je einmal, sortiert, ohne die mitgelieferten)
pub struct SysFonts {
    pub faces: Vec<SysFont>,
    pub families: Vec<String>,
}

#[derive(Clone)]
pub enum SysList {
    /// noch nicht gesucht
    Idle,
    Loading,
    Ready(Arc<SysFonts>),
}

fn sys_state() -> &'static Mutex<SysList> {
    static S: OnceLock<Mutex<SysList>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(SysList::Idle))
}

/// Stand der Systemliste; `start` = jetzt suchen lassen (eigener Faden), falls noch nicht geschehen
pub fn system(start: bool) -> SysList {
    let Ok(mut st) = sys_state().lock() else { return SysList::Idle };
    if start && matches!(*st, SysList::Idle) {
        *st = SysList::Loading;
        std::thread::spawn(|| {
            let faces = sys::list();
            let mut families: Vec<String> = faces.iter().map(|f| f.family.clone()).collect();
            families.dedup();
            // mitgelieferte stehen schon oben in der Liste
            families.retain(|f| find_bundled(f).is_none());
            let list = Arc::new(SysFonts { faces, families });
            if let Ok(mut st) = sys_state().lock() {
                *st = SysList::Ready(list);
            }
        });
    }
    st.clone()
}

/// Systemschriften neu suchen („↻“ in der Schriftwahl); die bisherige Liste gilt nicht mehr
pub fn refresh_system() {
    if let Ok(mut c) = cache().lock() {
        c.retain(|k, _| !k.starts_with("sys:"));
    }
    if let Ok(mut st) = sys_state().lock() {
        if !matches!(*st, SysList::Loading) {
            *st = SysList::Idle;
        }
    }
    system(true);
}

/// Systemliste, notfalls warten (Generatoren rechnen ohne Fenster-Pause)
pub fn system_wait() -> Arc<SysFonts> {
    loop {
        match system(true) {
            SysList::Ready(l) => return l,
            _ => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
}

/// Schnitt einer Systemschrift, der am besten zu Fett/Kursiv passt (systemFont in fonts.ts)
fn best_face<'a>(faces: &[&'a SysFont], bold: bool, italic: bool) -> Option<&'a SysFont> {
    let want: i32 = if bold { 700 } else { 400 };
    faces.iter().copied().min_by_key(|f| (f.weight as i32 - want).abs() + if f.italic == italic { 0 } else { 1000 })
}

// ------------------------------------------------------------------ Schrift wählen

#[derive(Clone)]
pub enum Src {
    SingleLine,
    Bytes(Arc<Vec<u8>>),
}

pub struct Got {
    pub src: Src,
    /// gewünschte Schrift fehlt, Ersatzschrift genommen
    pub missing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    /// Systemschriften werden noch gesucht
    Pending,
    /// der Ordner public/fonts wurde nicht gefunden
    NoFonts,
    /// Schrift kaputt oder nicht lesbar
    Load(String),
}

fn bundled_file(b: &Bundled, bold: bool) -> Result<Arc<Vec<u8>>, Fail> {
    let root = root().ok_or(Fail::NoFonts)?;
    let file = if bold { b.bold.as_deref().unwrap_or(&b.file) } else { &b.file };
    read_font(&root.join(file)).map_err(Fail::Load)
}

/// Schrift zum Rechnen bereitstellen (resolveFont). `wait` = auf die Systemliste warten, sonst `Fail::Pending`
pub fn resolve(family: &str, bold: bool, italic: bool, wait: bool) -> Result<Got, Fail> {
    let f = family.trim();
    let low = f.to_lowercase();
    if low == SINGLE_LINE_FONT.to_lowercase() {
        return Ok(Got { src: Src::SingleLine, missing: false });
    }
    if let Some(b) = find_bundled(f) {
        match bundled_file(b, bold) {
            Ok(bytes) => return Ok(Got { src: Src::Bytes(bytes), missing: false }),
            Err(Fail::NoFonts) => return Err(Fail::NoFonts),
            Err(_) => {} // kaputt: Ersatzschrift
        }
    } else if let Some(b) = crate::userfonts::bytes_of(f) {
        // eigene Schrift (userfonts.rs), vor den Systemschriften wie resolveFont
        return Ok(Got { src: Src::Bytes(b), missing: false });
    } else if !f.is_empty() {
        let list = if wait {
            system_wait()
        } else {
            match system(true) {
                SysList::Ready(l) => l,
                _ => return Err(Fail::Pending),
            }
        };
        let faces: Vec<&SysFont> = {
            let exact: Vec<&SysFont> = list.faces.iter().filter(|x| x.family == f).collect();
            if exact.is_empty() {
                list.faces.iter().filter(|x| x.family.to_lowercase() == low).collect()
            } else {
                exact
            }
        };
        if let Some(best) = best_face(&faces, bold, italic) {
            let key = format!("sys:{}#{}", best.path, best.index);
            let got = cache().lock().ok().and_then(|c| c.get(&key).cloned());
            let got = match got {
                Some(b) => Ok(b),
                None => sys::data(&best.path, best.index).and_then(|d| textshape::check_font(&d).map(|_| Arc::new(d))),
            };
            if let Ok(b) = got {
                if let Ok(mut c) = cache().lock() {
                    c.insert(key, b.clone());
                }
                return Ok(Got { src: Src::Bytes(b), missing: false });
            }
        }
    }
    let fb = find_bundled(FALLBACK_FONT).ok_or(Fail::NoFonts)?;
    Ok(Got { src: Src::Bytes(bundled_file(fb, bold)?), missing: true })
}

/// Schrift für chinesische Zeichen, unter public/fonts/ (auch für die Oberfläche, uifont.rs)
pub const CJK_FILE: &str = "notosanssc/NotoSansSC-Variable.ttf";

/// chinesisches Zeichen (auch 、。， und die breiten Buchstaben)
pub fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// Schrift für diesen Text: wie `resolve`. Hat er chinesische Zeichen, die sie nicht kennt, schreibt Noto Sans SC den ganzen
/// Text – die mitgelieferten Schriften kennen keine, und die Zeichen würden einfach fehlen
pub fn resolve_text(text: &str, family: &str, bold: bool, italic: bool, wait: bool) -> Result<Got, Fail> {
    let got = resolve(family, bold, italic, wait)?;
    let need: Vec<char> = text.chars().filter(|&c| is_cjk(c)).collect();
    if need.is_empty() {
        return Ok(got);
    }
    if let Src::Bytes(b) = &got.src {
        if ttf_parser::Face::parse(b, 0).is_ok_and(|f| need.iter().all(|&c| f.glyph_index(c).is_some())) {
            return Ok(got);
        }
    }
    match root().map(|r| read_font(&r.join(CJK_FILE))) {
        Some(Ok(b)) => Ok(Got { src: Src::Bytes(b), missing: got.missing }),
        _ => Ok(got),
    }
}

/// Text mit seiner Schrift in Linien; zweiter Wert = Ersatzschrift genommen
pub fn trace(p: &TextParams, wait: bool) -> Result<(Traced, bool), Fail> {
    if p.text.trim().is_empty() {
        return Ok((Traced::default(), false));
    }
    let got = resolve_text(&p.text, &p.font, p.bold, p.italic, wait)?;
    let t = match &got.src {
        Src::SingleLine => textshape::trace(FontSrc::SingleLine, p),
        Src::Bytes(b) => textshape::trace(FontSrc::Bytes(b), p),
    }
    .map_err(Fail::Load)?;
    Ok((t, got.missing))
}

/// Gravur-Text der Generatoren (Anhänger, Etikett …): {area, lines} wie trace_orn der App; leerer Text = leer
pub fn plate_text(text: &str, font: &str, bold: bool, line_spacing: f64) -> Result<(serde_json::Value, bool), Fail> {
    plate_text_at(text, font, bold, line_spacing, 10.0)
}
/// … mit dieser Höhe in mm. Große Schrift braucht sie, sonst werden die Rundungen beim Vergrößern eckig
pub fn plate_text_at(text: &str, font: &str, bold: bool, line_spacing: f64, height_mm: f64) -> Result<(serde_json::Value, bool), Fail> {
    plate_text_wide(text, font, bold, line_spacing, height_mm, 0.0)
}
/// … und mit so vielen mm mehr zwischen den Zeichen
pub fn plate_text_wide(text: &str, font: &str, bold: bool, line_spacing: f64, height_mm: f64, letter_spacing: f64) -> Result<(serde_json::Value, bool), Fail> {
    let (t, missing) = trace(&textshape::TextParams { height_mm, letter_spacing, ..textshape::plate_params(text, font, bold, line_spacing) }, true)?;
    Ok((textshape::orn_text(&t), missing))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_all_fonts_and_the_files_are_found() {
        assert_eq!(bundled().len(), 112);
        assert!(bundled().iter().all(|b| CATS.contains(&b.cat.as_str())));
        let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let r = find_root(&[here.join("src")]).expect("public/fonts");
        for b in bundled().iter().filter(|b| b.family != SINGLE_LINE_FONT) {
            for f in std::iter::once(&b.file).chain(b.bold.iter()) {
                assert!(read_font(&r.join(f)).is_ok(), "{f}");
            }
            assert!(r.join(&b.file).parent().unwrap().read_dir().unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".txt")), "Lizenz bei {}", b.family);
        }
        assert!(find_root(&[PathBuf::from("/")]).is_none());
    }

    #[test]
    fn chinese_characters_come_from_the_chinese_font() {
        let p = |text: &str, font: &str, bold: bool| TextParams { text: text.into(), font: font.into(), bold, height_mm: 20.0, ..TextParams::default() };
        let area = |t: &Traced| t.loops.iter().map(|l| (0..l.len()).map(|i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() / 2.0).sum::<f64>().abs();
        for font in ["Open Sans", "Pacifico", SINGLE_LINE_FONT] {
            let t = trace(&p("圣诞快乐", font, false), true).ok().unwrap().0;
            assert!(t.loops.len() > 10 && t.width > 70.0 && t.closed.iter().all(|c| *c), "{font}: {} {}", t.loops.len(), t.width);
        }
        // normale Strichstärke, nicht die haardünne der Datei; fett ist dicker
        let (thin, bold) = (trace(&p("中", "Open Sans", false), true).ok().unwrap().0, trace(&p("中", "Open Sans", true), true).ok().unwrap().0);
        assert!(area(&thin) > 90.0 && area(&bold) > area(&thin) * 1.3, "{} {}", area(&thin), area(&bold));
        // alles andere bleibt bei seiner Schrift
        for font in ["Open Sans", "Pacifico", SINGLE_LINE_FONT] {
            for text in ["Größe 12 ½ →", "Łódź 😀"] {
                let (a, b) = (resolve_text(text, font, false, false, true).ok().unwrap(), resolve(font, false, false, true).ok().unwrap());
                assert!(match (&a.src, &b.src) { (Src::Bytes(x), Src::Bytes(y)) => Arc::ptr_eq(x, y), (Src::SingleLine, Src::SingleLine) => true, _ => false }, "{font} {text}");
            }
        }
    }

    #[test]
    fn missing_or_broken_files_are_errors() {
        assert!(read_font(Path::new("/no/such/dir/x.ttf")).is_err());
        let dir = std::env::temp_dir().join(format!("cncc-font-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("broken.ttf");
        std::fs::write(&bad, b"\0\x01\0\0 this is no font").unwrap();
        assert!(read_font(&bad).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn fonts_resolve_like_the_app() {
        // mitgeliefert (Groß/klein egal), mit eigener Fett-Datei, Einzellinie, unbekannt → Ersatz
        let g = resolve("open sans", false, false, true).ok().unwrap();
        assert!(!g.missing && matches!(g.src, Src::Bytes(_)));
        let (Src::Bytes(reg), Src::Bytes(bold)) = (resolve("Barlow", false, false, true).ok().unwrap().src, resolve("Barlow", true, false, true).ok().unwrap().src) else {
            panic!()
        };
        assert_ne!(reg.len(), bold.len());
        assert!(matches!(resolve(SINGLE_LINE_FONT, false, false, true).ok().unwrap().src, Src::SingleLine));
        let m = resolve("No Such Font Anywhere 123", false, false, true).ok().unwrap();
        assert!(m.missing);
        let (t, missing) = trace(&TextParams { text: "Ab".into(), font: "Lobster".into(), ..TextParams::default() }, true).ok().unwrap();
        assert!(!missing && !t.loops.is_empty());
        let (o, _) = plate_text("Hi", "Pacifico", false, 140.0).ok().unwrap();
        assert!(!o["area"].as_array().unwrap().is_empty());
    }
}
