//! SEITE „BOARD FLASHEN“ IM PROBESTÜCK – wie src-ui/flashpw.rs (Ablauf), src-ui/flashw.rs (Seite), src-ui/flinsp.rs
//! (Datei prüfen) und die Befehle flash_firmware / flash_zip / elf_inspect / fw_zip_inspect in core/src/lib.rs.
//! Geflasht wird mit flash.rs, elfimg.rs und fwzip.rs der App (ohne esptool/avrdude, unverändert eingebunden).
//!
//! Sicherheit wie in der App:
//!   - Gesperrte Kombinationen (falscher Chip, falsche Dateiart, zu groß, anderes Modell) werden nie geflasht: vor dem
//!     Flashen wird noch einmal geprüft, dazu „auf eigene Gefahr“ und eine Rückfrage mit Datei, Chip und Port.
//!   - Während des Flashens geht kein zweiter Start; geflasht wird genau die geprüfte Datei für das geprüfte Board.
//!   - Vorher werden die $$-Werte gesichert (Haken, nur verbunden) und die Verbindung getrennt.
//!
//! Board-/Versionsvergleich und „zuletzt gesehenes Board“ aus $I: boardinfo.rs. Anders als die App: Flashen nur ohne
//! laufenden Job; „Einstellungen zurückspielen“ nur mit bestehender Verbindung (die App verbindet selbst).
use crate::flash::{self, FlashPort};
use crate::lathewin::parse_float;
use crate::probeio::Pio;
use crate::serial::PortEntry;
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{self, W};
use crate::theme::{MUTED, SUCCESS, TEXT, WARNING};
use crate::App;
use eframe::egui::{self, vec2, Color32, RichText};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::thread::JoinHandle;

const MB: f64 = 1048576.0;
/// mitgelieferte GRBL-1.1h-Datei (GRBL_HEX in lib.rs)
pub const GRBL_HEX: &str = include_str!("../../core/firmware/grbl_v1.1h.20190825.hex");
pub const BACKUP_KEY: &str = "cnc_craft_settings_backup";
pub const BOARD_KEY: &str = "cnc_craft_flash_board";

#[derive(Clone, Copy)]
pub struct Board {
    pub id: &'static str,
    pub name_key: Option<&'static str>,
    pub name: Option<&'static str>,
    /// "esp" | "avr" | "manual"
    pub kind: &'static str,
    pub chip_id: Option<f64>,
    pub chip: &'static str,
    pub flash: Option<f64>,
    pub max_hex: Option<f64>,
    pub max: Option<bool>,
    pub links: &'static [&'static str],
    pub fw_expect: Option<&'static str>,
    pub hal_guide: Option<&'static str>,
    pub orig_guide: Option<&'static str>,
    pub orig_title: Option<&'static str>,
    pub orig_open: Option<&'static str>,
    pub manual_guide: Option<&'static str>,
    pub manual_title: Option<&'static str>,
}
const NB: Board = Board {
    id: "",
    name_key: None,
    name: None,
    kind: "esp",
    chip_id: None,
    chip: "",
    flash: None,
    max_hex: None,
    max: None,
    links: &[],
    fw_expect: None,
    hal_guide: None,
    orig_guide: None,
    orig_title: None,
    orig_open: None,
    manual_guide: None,
    manual_title: None,
};

/// wie BOARDS in flashpw.rs
pub static BOARDS: [Board; 18] = [
    Board { id: "mks-dlc32-max", name: Some("MKS DLC32 MAX (V1.0 / V1.2)"), chip_id: Some(9.0), chip: "ESP32-S3", flash: Some(8.0 * MB), max: Some(true), links: &["fl.link.mksMax", "fl.link.grblhal"], fw_expect: Some("MKS DLC32 MAX"), hal_guide: Some("max"), orig_guide: Some("max"), ..NB },
    Board { id: "mks-dlc32", name: Some("MKS DLC32 (V2.0 / V2.1)"), chip_id: Some(0.0), chip: "ESP32", max: Some(false), links: &["fl.link.mks", "fl.link.fluidnc", "fl.link.grblhal"], fw_expect: Some("MKS DLC32 2."), orig_guide: Some("dlc32"), ..NB },
    Board { id: "pibot-v588-ultra", name: Some("PiBot Controller V5.88 Ultra"), chip_id: Some(9.0), chip: "ESP32-S3", flash: Some(8.0 * MB), links: &["fl.link.pibot588", "fl.link.fluidnc", "fl.link.grblhal"], orig_guide: Some("pb588"), orig_title: Some("fl.orig.pb588.title"), orig_open: Some("fl.orig.pibot.open"), ..NB },
    Board { id: "pibot-v496-pro", name: Some("PiBot FluidNC V4.96 Pro"), chip_id: Some(0.0), chip: "ESP32", links: &["fl.link.pibot", "fl.link.fluidnc", "fl.link.grblhal"], orig_guide: Some("pb496"), orig_title: Some("fl.orig.pb496.title"), orig_open: Some("fl.orig.pibot.open"), ..NB },
    Board { id: "6pack", name: Some("6 Pack CNC Controller (DevKit / Integrated ESP32)"), chip_id: Some(0.0), chip: "ESP32", links: &["fl.link.6pack", "fl.link.fluidnc"], orig_guide: Some("6pack"), orig_title: Some("fl.orig.6pack.title"), orig_open: Some("fl.orig.6pack.open"), ..NB },
    Board { id: "jackpot", name: Some("Jackpot CNC Controller (V1 Engineering)"), chip_id: Some(0.0), chip: "ESP32", links: &["fl.link.jackpot", "fl.link.fluidnc"], orig_guide: Some("jackpot"), orig_title: Some("fl.orig.jackpot.title"), orig_open: Some("fl.orig.jackpot.open"), ..NB },
    Board { id: "jackpot3", name: Some("Jackpot3 CNC Controller (V1 Engineering)"), chip_id: Some(0.0), chip: "ESP32", links: &["fl.link.jackpot3", "fl.link.fluidnc"], orig_guide: Some("jp3"), orig_title: Some("fl.orig.jp3.title"), orig_open: Some("fl.orig.jp3.open"), ..NB },
    Board { id: "openbuilds-bbx32", name: Some("OpenBuilds BlackBox X32"), chip_id: Some(0.0), chip: "ESP32", links: &["fl.link.bbx32", "fl.link.grblhal"], orig_guide: Some("bbx32"), orig_title: Some("fl.orig.bbx32.title"), orig_open: Some("fl.orig.bbx32.open"), ..NB },
    Board { id: "btt-rodent", name: Some("BIGTREETECH Rodent (V1.0 / V1.1)"), chip_id: Some(0.0), chip: "ESP32", flash: Some(4.0 * MB), links: &["fl.link.rodent", "fl.link.fluidnc"], orig_guide: Some("rodent"), orig_title: Some("fl.orig.rodent.title"), orig_open: Some("fl.orig.rodent.open"), ..NB },
    Board { id: "mega-ramps", name: Some("Arduino Mega 2560 + RAMPS 1.4"), kind: "manual", chip: "ATmega2560", links: &["fl.link.grblMega5x"], manual_guide: Some("fl.manual.mega"), ..NB },
    Board { id: "btt-skr-pro", name: Some("BTT SKR Pro V1.1 / V1.2"), kind: "manual", chip: "STM32F407", links: &["fl.link.grblhal"], manual_guide: Some("fl.manual.skr"), ..NB },
    Board { id: "sienci-slb", name: Some("Sienci SuperLongBoard"), kind: "manual", chip: "STM32F412", links: &["fl.link.slb"], manual_guide: Some("fl.manual.slb"), ..NB },
    Board { id: "openbuilds-bb4x", name: Some("OpenBuilds BlackBox 4X (GRBL)"), kind: "avr", chip: "ATmega328P", max_hex: Some(32256.0), links: &["fl.link.bb4x", "fl.link.grbl"], orig_guide: Some("bb4x"), orig_title: Some("fl.orig.bb4x.title"), orig_open: Some("fl.orig.bb4x.open"), ..NB },
    Board { id: "esp32", name_key: Some("fl.board.esp32"), chip_id: Some(0.0), chip: "ESP32", links: &["fl.link.fluidnc", "fl.link.grblhal"], ..NB },
    Board { id: "esp32s3", name_key: Some("fl.board.esp32s3"), chip_id: Some(9.0), chip: "ESP32-S3", links: &["fl.link.grblhal"], ..NB },
    Board { id: "arduino-uno", name_key: Some("fl.board.uno"), kind: "avr", chip: "ATmega328P", max_hex: Some(32256.0), links: &["fl.link.grbl"], ..NB },
    Board { id: "arduino-nano", name_key: Some("fl.board.nano"), kind: "avr", chip: "ATmega328P", max_hex: Some(30720.0), links: &["fl.link.grbl"], ..NB },
    Board { id: "arduino-uno-r4", name: Some("Arduino UNO R4 (Minima / WiFi)"), kind: "manual", chip: "Renesas RA4M1", links: &[], manual_guide: Some("fl.manual.unoR4"), manual_title: Some("fl.manual.unoR4.title"), ..NB },
];

/// Reihenfolge wie im TypeScript (Object.keys)
pub const LINKS: &[(&str, &str)] = &[
    ("fl.link.mksMax", "https://github.com/makerbase-mks/MKS-DLC32/tree/main/MKS--DLC32-MAX-main/firmware"),
    ("fl.link.mks", "https://github.com/makerbase-mks/MKS-DLC32/tree/main/MKS-DLC32-main"),
    ("fl.link.grbl", "https://github.com/gnea/grbl/releases"),
    ("fl.link.fluidnc", "https://github.com/bdring/FluidNC/releases"),
    ("fl.link.grblhal", "https://webbuilder.grblhal.org/"),
    ("fl.link.pibot", "https://wiki.pibot.com/doku.php?id=pibot_cnc_laser_series:v496_pro:docs:start"),
    ("fl.link.pibot588", "https://wiki.pibot.com/doku.php?id=pibot_cnc_laser_series:v588_ultra:docs:start"),
    ("fl.link.6pack", "https://github.com/bdring/6-Pack_CNC_Controller/wiki"),
    ("fl.link.jackpot", "https://docs.v1e.com/electronics/jackpot/"),
    ("fl.link.jackpot3", "https://docs.v1e.com/electronics/jackpot3/"),
    ("fl.link.rodent", "https://github.com/bigtreetech/Rodent"),
    ("fl.link.bbx32", "https://github.com/OpenBuilds/OpenBuilds-CONTROL/releases"),
    ("fl.link.bb4x", "https://github.com/OpenBuilds/OpenBuilds-CONTROL"),
    ("fl.link.slb", "https://resources.sienci.com/view/slb-firmware-flashing/"),
    ("fl.link.grblMega5x", "https://github.com/fra589/grbl-Mega-5X"),
    ("fl.link.webuiFile", "https://github.com/luc-github/ESP3D-WEBUI/tree/3.0/dist/CNC/GRBLHal"),
];
pub fn link(k: &str) -> &'static str {
    LINKS.iter().find(|(n, _)| *n == k).map(|(_, u)| *u).unwrap_or("")
}

pub fn esp_chip(id: f64) -> Option<&'static str> {
    Some(match id as i64 {
        _ if id.fract() != 0.0 || !id.is_finite() => return None,
        0 => "ESP32",
        2 => "ESP32-S2",
        9 => "ESP32-S3",
        5 => "ESP32-C3",
        12 => "ESP32-C2",
        13 => "ESP32-C6",
        16 => "ESP32-H2",
        _ => return None,
    })
}
/// `"0x" + n.toString(16).toUpperCase()`
pub fn hex(n: f64) -> String {
    format!("0x{:X}", n as i64)
}
/// `(n / 1048576).toFixed(n >= 1048576 ? 1 : 2) + " MB"`
pub fn mb(n: f64) -> String {
    let v = n / MB;
    if n >= MB {
        format!("{} MB", crate::jsmath::to_fixed(v, 1))
    } else {
        format!("{} MB", crate::jsmath::to_fixed(v, 2))
    }
}
fn has_ci(hay: &str, needle: &str) -> bool {
    hay.to_lowercase().contains(&needle.to_lowercase())
}

/// $-Werte, die bei allen GRBL-Abkömmlingen dasselbe bedeuten
const COMMON_KEYS: [u32; 31] = [0, 1, 2, 3, 11, 12, 13, 20, 23, 24, 25, 26, 27, 30, 31, 100, 101, 102, 103, 110, 111, 112, 113, 120, 121, 122, 123, 130, 131, 132, 133];
pub fn common_key(k: &str) -> bool {
    COMMON_KEYS.iter().any(|n| format!("${n}") == k)
}
/// Firmware-Familie: grblHAL / FluidNC / GRBL (inkl. Grbl_ESP32, MKS)
pub fn fw_family(fw: &str) -> &'static str {
    if has_ci(fw, "grblhal") {
        "hal"
    } else if has_ci(fw, "fluidnc") {
        "fluid"
    } else {
        "grbl"
    }
}

// ------------------------------------------------------------------------------------------------ Datei prüfen (flinsp.rs)

#[derive(Clone, Debug, PartialEq)]
pub struct FileInfo {
    pub path: String,
    pub name: String,
    /// "esp" | "avr" | "elf" | "zip"
    pub kind: String,
    pub size: f64,
    pub chip: String,
    pub chip_id: Option<f64>,
    pub merged: bool,
    pub offset: f64,
    pub flash_size: f64,
    pub version: String,
    pub warnings: Vec<String>,
    pub parts: Vec<(String, f64)>,
    pub board_false: bool,
}

fn digits(t: &[u8], mut i: usize) -> Option<usize> {
    let s = i;
    while i < t.len() && t[i].is_ascii_digit() {
        i += 1;
    }
    (i > s).then_some(i)
}
fn m_mks(t: &[u8], i: usize) -> Option<usize> {
    let p = b"MKS DLC32";
    if !t[i..].starts_with(p) {
        return None;
    }
    let mut j = i + p.len();
    while j < t.len() && (t[j] == b' ' || t[j].is_ascii_alphabetic()) {
        j += 1;
    }
    Some(j)
}
fn m_fluid(t: &[u8], i: usize) -> Option<usize> {
    let p = b"FluidNC ";
    if !t[i..].starts_with(p) {
        return None;
    }
    let mut j = i + p.len();
    if j < t.len() && t[j] == b'v' {
        j += 1;
    }
    let j = digits(t, j)?;
    if t.get(j) != Some(&b'.') {
        return None;
    }
    let j = digits(t, j + 1)?;
    if t.get(j) != Some(&b'.') {
        return None;
    }
    digits(t, j + 1)
}
fn m_grbl(t: &[u8], i: usize) -> Option<usize> {
    let p = b"Grbl";
    if !t[i..].starts_with(p) {
        return None;
    }
    let mut j = i + p.len();
    if j < t.len() && (t[j] == b' ' || t[j] == b'_') {
        j += 1;
    }
    if !(j + 2 < t.len() && t[j].is_ascii_digit() && t[j + 1] == b'.' && t[j + 2].is_ascii_digit()) {
        return None;
    }
    j += 3;
    if j < t.len() && t[j].is_ascii_lowercase() {
        j += 1;
    }
    Some(j)
}
fn m_hal(t: &[u8], i: usize) -> Option<usize> {
    let p = b"grblHAL";
    if !t[i..].starts_with(p) {
        return None;
    }
    let mut j = i + p.len();
    while j < t.len() && (t[j] == b' ' || t[j].is_ascii_digit() || t[j] == b'.' || t[j].is_ascii_lowercase()) {
        j += 1;
    }
    Some(j)
}
fn all_matches(t: &[u8], m: fn(&[u8], usize) -> Option<usize>) -> Vec<&str> {
    let mut out = vec![];
    let mut i = 0;
    while i < t.len() {
        match m(t, i) {
            Some(e) => {
                out.push(std::str::from_utf8(&t[i..e]).unwrap_or(""));
                i = e.max(i + 1);
            }
            None => i += 1,
        }
    }
    out
}
fn version_in_name(name: &str) -> String {
    let c: Vec<char> = name.chars().collect();
    let dig = |mut i: usize| {
        let s = i;
        while i < c.len() && c[i].is_ascii_digit() {
            i += 1;
        }
        (i > s).then_some(i)
    };
    for i in 0..c.len() {
        if c[i] != 'v' && c[i] != 'V' {
            continue;
        }
        let Some(j) = dig(i + 1) else { continue };
        if c.get(j) != Some(&'.') {
            continue;
        }
        let Some(mut k) = dig(j + 1) else { continue };
        if c.get(k) == Some(&'.') {
            if let Some(e) = dig(k + 1) {
                k = e;
            }
        }
        return c[i..k].iter().collect();
    }
    String::new()
}
/// lesbare Versionsangaben im Binär-Inhalt (find_version in flinsp.rs)
pub fn find_version(bytes: &[u8], file_name: &str) -> String {
    let from_name = version_in_name(file_name);
    let n = bytes.len().min(4 * 1048576);
    let text: Vec<u8> = bytes[..n].iter().map(|&c| if (32..127).contains(&c) { c } else { b'\n' }).collect();
    let mut hits: Vec<String> = vec![];
    let ms: [fn(&[u8], usize) -> Option<usize>; 4] = [m_mks, m_fluid, m_grbl, m_hal];
    for m in ms {
        for h in all_matches(&text, m) {
            if h.len() < 40 {
                let s = h.trim().to_string();
                if !hits.contains(&s) {
                    hits.push(s);
                }
            }
            if hits.len() > 3 {
                break;
            }
        }
    }
    if !from_name.is_empty() {
        let low = from_name.to_lowercase();
        let want = low.strip_prefix('v').unwrap_or(&low);
        if !hits.iter().any(|h| h.to_lowercase().contains(want)) {
            hits.push(from_name);
        }
    }
    hits.truncate(3);
    hits.join(" · ")
}

/// .bin prüfen (flash_inspect_bin)
pub fn inspect_bin(tx: &Texts, bytes: &[u8], name: &str, path: &str) -> FileInfo {
    let mut w = vec![];
    let at = |i: usize| bytes.get(i).copied().map(|b| b as i64).unwrap_or(0);
    let hdr: i64 = if bytes.first() == Some(&0xe9) {
        0
    } else if bytes.len() > 0x1010 && bytes[0x1000] == 0xe9 {
        0x1000
    } else {
        -1
    };
    if hdr < 0 {
        w.push(tx.t("fl.warn.noHeader"));
    }
    let chip_id = (hdr >= 0).then(|| at(hdr as usize + 12) | (at(hdr as usize + 13) << 8));
    let chip = match chip_id {
        Some(id) => esp_chip(id as f64).map(String::from).unwrap_or_else(|| format!("ESP ({id})")),
        None => "?".into(),
    };
    let merged = bytes.len() > 0x8002 && bytes[0x8000] == 0xaa && bytes[0x8001] == 0x50;
    let offset: i64 = if merged || (hdr >= 0 && chip_id != Some(0) && bytes.len() < 0x8000) { 0 } else { 0x10000 };
    let fs_code = if hdr >= 0 { at(hdr as usize + 3) >> 4 } else { 2 };
    let flash_size = if (0..8).contains(&fs_code) { (1i64 << fs_code) as f64 * MB } else { 4.0 * MB };
    if !merged {
        w.push(tx.tv("fl.warn.appOnly", &[("o", hex(offset as f64))]));
    }
    if bytes.len() as f64 + offset as f64 > flash_size {
        w.push(tx.tv("fl.warn.tooBig", &[("s", mb(flash_size))]));
    }
    FileInfo {
        path: path.into(),
        name: name.into(),
        kind: "esp".into(),
        size: bytes.len() as f64,
        chip,
        chip_id: chip_id.map(|v| v as f64),
        merged,
        offset: offset as f64,
        flash_size,
        version: find_version(bytes, name),
        warnings: w,
        parts: vec![],
        board_false: false,
    }
}

/// .hex prüfen (flash_inspect_hex): Größe = höchste beschriebene Adresse, Version aus dem Inhalt
pub fn inspect_hex(tx: &Texts, text: &str, name: &str, path: &str) -> FileInfo {
    let mut w = vec![];
    let mut max: f64 = 0.0;
    let mut data: HashMap<i64, u8> = HashMap::new();
    let mut base: i64 = 0;
    for raw0 in text.split('\n') {
        let raw = raw0.strip_suffix('\r').unwrap_or(raw0);
        let Some(rest) = raw.trim().strip_prefix(':') else { continue };
        let ch: Vec<char> = rest.chars().collect();
        let b: Vec<Option<u32>> = ch.chunks(2).filter(|c| c.len() == 2).map(|c| u32::from_str_radix(&c.iter().collect::<String>(), 16).ok()).collect();
        if b.len() < 5 {
            continue;
        }
        let g = |k: usize| b.get(k).copied().flatten().unwrap_or(0) as i64;
        let addr = (g(1) << 8) | g(2);
        match b[3] {
            Some(0) => {
                let n = g(0);
                for k in 0..n {
                    if let Some(Some(v)) = b.get(4 + k as usize) {
                        data.insert(base + addr + k, *v as u8);
                    }
                }
                max = max.max((base + addr + n) as f64);
            }
            Some(2) => base = ((g(4) << 8) | g(5)) << 4,
            Some(4) => base = ((g(4) << 8) | g(5)) << 16,
            _ => {}
        }
    }
    let len = (max as usize).min(4 * 1048576);
    let bytes: Vec<u8> = (0..len).map(|i| data.get(&(i as i64)).copied().unwrap_or(0xff)).collect();
    if max == 0.0 {
        w.push(tx.t("fl.warn.noHex"));
    }
    FileInfo {
        path: path.into(),
        name: name.into(),
        kind: "avr".into(),
        size: max,
        chip: "ATmega328P (Arduino Uno/Nano)".into(),
        chip_id: None,
        merged: false,
        offset: 0.0,
        flash_size: 32768.0,
        version: find_version(&bytes, name),
        warnings: w,
        parts: vec![],
        board_false: false,
    }
}

/// .elf prüfen (elf_inspect + inspect_elf): probeweise umwandeln
pub fn inspect_elf(tx: &Texts, data: &[u8], name: &str, path: &str, board: Option<&Board>) -> Result<FileInfo, String> {
    let img = crate::elfimg::elf_to_image(data, 0x20)?;
    let app = img.app.clone().unwrap_or_default();
    let mut version = [app.project.as_str(), app.version.as_str()].iter().filter(|v| !v.is_empty()).copied().collect::<Vec<_>>().join(" ");
    if !app.idf.is_empty() {
        version.push_str(&format!(" (ESP-IDF {})", app.idf));
    }
    Ok(FileInfo {
        path: path.into(),
        name: name.into(),
        kind: "elf".into(),
        size: img.image.len() as f64,
        chip: img.chip.name().into(),
        chip_id: Some(img.chip.image_id() as f64),
        merged: false,
        offset: 65536.0,
        flash_size: board.and_then(|b| b.flash).filter(|f| *f != 0.0).unwrap_or(4.0 * MB),
        version: version.trim().to_string(),
        warnings: vec![tx.t("fl.warn.elf")],
        parts: vec![],
        board_false: false,
    })
}

/// grblHAL-ZIP prüfen (fw_zip_inspect + inspect_zip)
pub fn inspect_zip(bytes: &[u8], name: &str, path: &str, board: Option<&Board>) -> Result<FileInfo, String> {
    let fw = crate::fwzip::firmware_from_zip(bytes)?;
    let app = fw.parts.iter().find(|p| p.role == "app").map(|p| p.data.as_slice()).unwrap_or(&[]);
    let expect = board.and_then(|b| b.fw_expect).filter(|e| !e.is_empty());
    Ok(FileInfo {
        path: path.into(),
        name: name.into(),
        kind: "zip".into(),
        size: fw.parts.iter().map(|p| p.data.len() as f64).sum(),
        chip: fw.chip_id.map(|c| flash::chip_name_from_image_id(c).to_string()).unwrap_or_else(|| "?".into()),
        chip_id: fw.chip_id.map(|c| c as f64),
        merged: true,
        offset: 0.0,
        flash_size: fw.needs_flash as f64,
        version: crate::fwzip::find_version(app),
        warnings: vec![],
        parts: fw.parts.iter().map(|p| (p.name.clone(), p.offset as f64)).collect(),
        board_false: expect.is_some_and(|e| !crate::fwzip::contains_text(app, e)),
    })
}

pub fn board_name(tx: &Texts, b: &Board) -> String {
    match b.name_key {
        Some(k) => tx.t(k),
        None => b.name.filter(|n| !n.is_empty()).unwrap_or(b.id).to_string(),
    }
}

/// Passt die Datei zum gewählten Board? (Sperren, Hinweise) – Sperren lassen nie flashen (check_file)
pub fn check_file(tx: &Texts, b: Option<&Board>, f: Option<&FileInfo>) -> (Vec<String>, Vec<String>) {
    let mut blocks = Vec::new();
    let mut warns = Vec::new();
    let Some(b) = b else {
        blocks.push(tx.t("fl.chk.noBoard"));
        return (blocks, warns);
    };
    let bn = || board_name(tx, b);
    if b.kind == "manual" {
        blocks.push(tx.tv("fl.chk.manual", &[("board", bn())]));
        return (blocks, warns);
    }
    let Some(f) = f else { return (blocks, warns) };
    if b.kind == "avr" && f.kind != "avr" {
        blocks.push(tx.tv("fl.chk.needHex", &[("board", bn())]));
    }
    if b.kind == "esp" && f.kind == "avr" {
        blocks.push(tx.tv("fl.chk.needBin", &[("board", bn())]));
    }
    if b.kind == "avr" && f.kind == "zip" {
        blocks.push(tx.tv("fl.chk.needHex", &[("board", bn())]));
    }
    let flash = b.flash.filter(|x| *x != 0.0);
    if b.kind == "esp" && f.kind != "avr" {
        match f.chip_id {
            None => warns.push(tx.tv("fl.chk.chipUnknown", &[("chip", b.chip.into())])),
            Some(id) => {
                if Some(id) != b.chip_id {
                    let file = esp_chip(id).map(String::from).unwrap_or_else(|| f.chip.clone());
                    blocks.push(tx.tv("fl.chk.wrongChip", &[("file", file), ("board", bn()), ("chip", b.chip.into())]));
                }
            }
        }
        if let Some(fl) = flash {
            if f.size + f.offset > fl {
                blocks.push(tx.tv("fl.chk.tooBig", &[("s", mb(fl))]));
            }
        }
        if f.kind == "zip" {
            if let Some(fl) = flash {
                if f.flash_size > fl {
                    blocks.push(tx.tv("fl.chk.zipFlash", &[("need", mb(f.flash_size)), ("have", mb(fl))]));
                }
            }
            if f.board_false {
                let t = tx.tv("fl.chk.zipBoard", &[("board", bn())]);
                if has_ci(&f.version, "grblhal") {
                    blocks.push(t);
                } else {
                    warns.push(t);
                }
            }
        }
        let both = format!("{} {}", f.name, f.version);
        if let Some(max) = b.max {
            if has_ci(&both, "DLC32") && has_ci(&both, "MAX") != max {
                blocks.push(tx.tv("fl.chk.otherModel", &[("board", bn())]));
            }
        }
    }
    if b.kind == "avr" && f.kind == "avr" {
        if f.size == 0.0 || f.size.is_nan() {
            blocks.push(tx.t("fl.warn.noHex"));
        } else if let Some(mx) = b.max_hex.filter(|x| *x != 0.0) {
            if f.size > mx {
                blocks.push(tx.tv("fl.warn.hexTooBig", &[("n", crate::jsmath::js_num(f.size))]));
            }
        }
    }
    (blocks, warns)
}

/// Fehlermeldung des Flashens → Hilfe (error_help)
pub fn error_help(tx: &Texts, msg: &str) -> String {
    let m = || msg.to_string();
    if msg == "no bootloader" {
        return tx.t("fl.err.noBoot");
    }
    if msg == "cancelled" {
        return tx.t("fl.err.cancelled");
    }
    if msg.starts_with("wrong chip") {
        return tx.tv("fl.err.wrongChip", &[("m", msg.replacen("wrong chip: ", "", 1))]);
    }
    if msg.starts_with("baud") {
        return tx.t("fl.err.baud");
    }
    if msg.contains("too large") {
        return tx.tv("fl.err.tooLarge", &[("m", m())]);
    }
    if msg.starts_with("verify") {
        return tx.t("fl.err.verify");
    }
    if msg.starts_with("elf:") {
        return tx.tv("fl.elfFailed", &[("e", m())]);
    }
    if msg.starts_with("zip:") {
        return tx.tv("fl.zipFailed", &[("e", m())]);
    }
    if ["busy", "denied", "Permission", "in use", "Access"].iter().any(|w| has_ci(msg, w)) {
        return tx.tv("fl.err.portBusy", &[("m", m())]);
    }
    tx.tv("fl.err.other", &[("m", m())])
}

/// Board automatisch vorwählen: gemerkte Wahl, sonst das verbundene Board (guess_board)
pub fn guess_board(saved: Option<&str>, firmware: &str) -> Option<usize> {
    let find = |id: &str| BOARDS.iter().position(|b| b.id == id);
    if let Some(i) = saved.and_then(find) {
        return Some(i);
    }
    if has_ci(firmware, "DLC32") {
        return find(if has_ci(firmware, "MAX") { "mks-dlc32-max" } else { "mks-dlc32" });
    }
    None
}

// ------------------------------------------------------------------------------------------------ Flashen (wie lib.rs)

/// Flash-Größe in Bytes → Kennung im Firmware-Kopf (flash_size_code in lib.rs)
pub fn flash_size_code(bytes: u32) -> u8 {
    match bytes / (1024 * 1024) {
        0 | 1 => 0x00,
        2 => 0x10,
        4 => 0x20,
        8 => 0x30,
        16 => 0x40,
        32 => 0x50,
        64 => 0x60,
        _ => 0x70,
    }
}

/// was geflasht wird (Argumente von flash_firmware / flash_zip)
#[derive(Clone, Debug)]
pub struct FlashJob {
    /// "esp" | "avr" | "elf" | "zip"
    pub kind: String,
    pub data: Vec<u8>,
    pub offset: u32,
    pub baud: u32,
    pub usb_jtag: bool,
    pub flash_size: u32,
}

/// genau wie flash_firmware / flash_zip in lib.rs, nur ohne Tauri
pub fn run_flash(port: &mut dyn FlashPort, j: &FlashJob, prog: flash::Progress, cancel: &AtomicBool) -> Result<String, String> {
    match j.kind.as_str() {
        "zip" => {
            let fw = crate::fwzip::firmware_from_zip(&j.data)?;
            if fw.needs_flash > j.flash_size {
                return Err(format!("too large: needs {} MB flash", fw.needs_flash >> 20));
            }
            let parts: Vec<(u32, &[u8])> = fw.parts.iter().map(|p| (p.offset, p.data.as_slice())).collect();
            let opt = flash::EspOptions { offset: 0, baud: j.baud, usb_jtag: j.usb_jtag, flash_size: j.flash_size };
            flash::flash_esp_parts(port, &parts, &opt, prog, cancel)
        }
        "elf" => {
            let img = crate::elfimg::elf_to_image(&j.data, flash_size_code(j.flash_size))?;
            let opt = flash::EspOptions { offset: j.offset, baud: j.baud, usb_jtag: j.usb_jtag, flash_size: j.flash_size };
            flash::flash_esp(port, &img.image, &opt, prog, cancel)
        }
        "avr" => flash::flash_avr(port, &String::from_utf8_lossy(&j.data), prog, cancel),
        _ => {
            let opt = flash::EspOptions { offset: j.offset, baud: j.baud, usb_jtag: j.usb_jtag, flash_size: j.flash_size };
            flash::flash_esp(port, &j.data, &opt, prog, cancel)
        }
    }
}

/// Fortschritt (on_progress): Text der Stufe und Prozent
pub fn progress_text(tx: &Texts, v: &Value, pct: f64) -> (String, f64) {
    let ps = v["stage"].as_str().unwrap_or("");
    let key = format!("fl.stage.{ps}");
    let mut stage = if tx.has_key(&key) { tx.t(&key) } else { ps.to_string() };
    let msg = v["msg"].as_str().unwrap_or("");
    if ps == "chip" && !msg.is_empty() {
        stage.push_str(&format!(": {msg}"));
    }
    let mut pct = pct;
    let total = v["total"].as_f64().unwrap_or(0.0);
    if ps == "write" && total != 0.0 {
        pct = crate::jsmath::js_round(v["done"].as_f64().unwrap_or(0.0) / total * 100.0);
        stage.push_str(&format!(" {}%", crate::jsmath::js_num(pct)));
    }
    (stage, pct)
}

/// Hinweis nach dem Flashen: Startbereich zurückgesetzt, oder nicht festzustellen, was startet
pub fn start_key(info: &Value) -> Option<&'static str> {
    match info["start"].as_str() {
        Some("reset") => Some("fl.start.reset"),
        Some("unsure") => Some("fl.start.unsure"),
        _ => None,
    }
}

/// Einstellungen zurück aufs Board (restore_run): nur Werte, die anders sind; bei anderer Firmware nur die gemeinsamen
pub fn run_restore(io: &Pio, backup: &Value, fw_now: &str, have: &dyn Fn(&str) -> bool) -> (u32, u32, usize) {
    io.send_and_wait("$$", 8000.0, true);
    let bfw = backup["firmware"].as_str().unwrap_or("");
    let changed = fw_family(bfw) != fw_family(fw_now);
    if changed {
        io.log(io.tx.tv("fl.restoreCommonOnly", &[("from", if bfw.is_empty() { "?".into() } else { bfw.to_string() }), ("to", fw_now.trim().to_string())]));
    }
    let empty = serde_json::Map::new();
    let settings = backup["settings"].as_object().unwrap_or(&empty);
    let keys: Vec<(&String, String)> = settings
        .iter()
        .map(|(k, v)| (k, crate::jobtext::js_string(v)))
        .filter(|(k, v)| have(k) && io.w.setting(k).as_deref() != Some(v.as_str()) && (!changed || common_key(k)))
        .collect();
    let (mut ok, mut fail) = (0u32, 0u32);
    for (k, v) in &keys {
        if io.stopped() {
            break;
        }
        let r = io.send_and_wait(&format!("{k}={v}"), 4000.0, true);
        if r.ok {
            ok += 1;
        } else {
            fail += 1;
        }
    }
    if !io.stopped() {
        io.send_and_wait("$$", 8000.0, true);
    }
    let same = settings.len() - keys.len();
    io.log(io.tx.tv("fl.restored", &[("ok", ok.to_string()), ("fail", fail.to_string()), ("same", same.to_string())]));
    (ok, fail, same)
}

// ------------------------------------------------------------------------------------------------ Zustand und Oberfläche

enum Work {
    Flash(JoinHandle<Result<String, String>>, Receiver<Value>, Arc<AtomicBool>),
    Restore(JoinHandle<(u32, u32, usize)>, Receiver<String>),
}

#[derive(Clone, PartialEq)]
enum Ask {
    Flash,
    NoBackup,
    Restore,
}

pub struct FlashPage {
    board: Option<usize>,
    file: Option<FileInfo>,
    /// die geprüften Bytes (geflasht wird genau diese Datei)
    data: Vec<u8>,
    risk_ok: bool,
    ports: Vec<PortEntry>,
    port: String,
    baud: String,
    offset_buf: String,
    backup: bool,
    work: Option<Work>,
    stage: String,
    pct: f64,
    /// (geklappt, Überschrift, was danach zu tun ist, Hinweis zum Startbereich)
    result: Option<(bool, String, String, Option<&'static str>)>,
    ask: Option<Ask>,
    started: bool,
}
impl Default for FlashPage {
    fn default() -> Self {
        FlashPage {
            board: None,
            file: None,
            data: vec![],
            risk_ok: false,
            ports: vec![],
            port: String::new(),
            baud: "921600".into(),
            offset_buf: String::new(),
            backup: true,
            work: None,
            stage: String::new(),
            pct: 0.0,
            result: None,
            ask: None,
            started: false,
        }
    }
}
impl FlashPage {
    pub fn busy(&self) -> bool {
        self.work.is_some()
    }
}

fn load_backup() -> Option<Value> {
    Settings::load().get(BACKUP_KEY).filter(|r| !r.is_empty()).and_then(|r| serde_json::from_str(&r).ok()).filter(|v: &Value| v.is_object())
}

impl App {
    fn fl_board(&self) -> Option<&'static Board> {
        self.fl.board.map(|i| &BOARDS[i])
    }

    fn fl_set_board(&mut self, b: Option<usize>) {
        let flash = b.and_then(|i| BOARDS[i].flash).filter(|f| *f != 0.0);
        self.fl.board = b;
        self.fl.risk_ok = false;
        self.fl.result = None;
        if let (Some(f), Some(fl)) = (self.fl.file.as_mut(), flash) {
            if f.kind == "elf" {
                f.flash_size = fl;
            }
        }
        if let Some(i) = b {
            crate::rpanel::store_keys(self, &[(BOARD_KEY, BOARDS[i].id.to_string())]);
        }
    }

    fn fl_set_file(&mut self, f: FileInfo, data: Vec<u8>) {
        self.fl.offset_buf = hex(f.offset);
        self.fl.file = Some(f);
        self.fl.data = data;
        self.fl.risk_ok = false;
        self.fl.result = None;
        self.fl.stage.clear();
        self.fl.pct = 0.0;
    }

    fn fl_scan(&mut self) {
        self.fl.ports = crate::serial::list_ports();
        if self.fl.port.is_empty() || !self.fl.ports.iter().any(|p| p.name == self.fl.port) {
            let t = self.link.target.clone();
            self.fl.port = self.fl.ports.iter().find(|p| p.name == t).or(self.fl.ports.first()).map(|p| p.name.clone()).unwrap_or_default();
        }
    }

    /// mitgelieferte GRBL 1.1h (bundled)
    pub fn fl_bundled(&mut self, board_id: Option<&str>) {
        if let Some(id) = board_id {
            self.fl_set_board(BOARDS.iter().position(|b| b.id == id));
        } else if self.fl_board().is_none_or(|b| b.kind != "avr") {
            self.fl_set_board(BOARDS.iter().position(|b| b.id == "arduino-uno"));
        }
        let mut f = inspect_hex(&self.tx, GRBL_HEX, "grbl_v1.1h.20190825.hex", "bundled:grbl");
        f.version = "GRBL 1.1h (20190825)".into();
        self.fl_set_file(f, GRBL_HEX.as_bytes().to_vec());
        if self.fl.ports.is_empty() {
            self.fl_scan();
        }
        self.log(self.tx.tv("fl.bundledChosen", &[("btn", self.tx.t("fl.go"))]));
    }

    fn fl_pick(&mut self) {
        let Some(b) = self.fl_board() else {
            self.log(self.tx.t("fl.chk.noBoard"));
            return;
        };
        let ext: &[&str] = if b.kind == "avr" { &["hex"] } else { &["bin", "elf", "zip"] };
        let fname = format!("Firmware ({})", ext.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(", "));
        let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("fl.pick")).add_filter(fname, ext).pick_file() else { return };
        let path = p.display().to_string();
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone());
        let low = name.to_ascii_lowercase();
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) => {
                self.log(format!("{} {e}", self.tx.t("log.error")));
                return;
            }
        };
        let f = if low.ends_with(".zip") || low.ends_with(".elf") {
            let zip = low.ends_with(".zip");
            let r = if zip { inspect_zip(&bytes, &name, &path, Some(b)) } else { inspect_elf(&self.tx, &bytes, &name, &path, Some(b)) };
            match r {
                Ok(f) => f,
                Err(e) => {
                    self.fl.file = None;
                    self.log(self.tx.tv(if zip { "fl.zipFailed" } else { "fl.elfFailed" }, &[("e", e)]));
                    return;
                }
            }
        } else if low.ends_with(".hex") {
            inspect_hex(&self.tx, &String::from_utf8_lossy(&bytes), &name, &path)
        } else {
            inspect_bin(&self.tx, &bytes, &name, &path)
        };
        self.fl_set_file(f, bytes);
    }

    /// $$-Werte sichern (backup_now): aus den gelesenen Werten
    fn fl_backup_now(&mut self) -> bool {
        if !self.link.connected() || self.link.settings.is_empty() {
            return false;
        }
        let fw = self.link.firmware.clone().unwrap_or_default();
        let st: serde_json::Map<String, Value> = self.link.settings.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        let b = json!({ "date": crate::stockplate::now_iso(), "firmware": fw.trim(), "settings": st });
        crate::rpanel::store_keys(self, &[(BACKUP_KEY, b.to_string())]);
        self.log(self.tx.tv("fl.backupDone", &[("n", self.link.settings.len().to_string())]));
        true
    }

    /// Flashen starten: noch einmal prüfen, Rückfrage kommt vorher (ask)
    fn fl_go(&mut self, backup_checked: bool) {
        let (Some(b), Some(f)) = (self.fl_board(), self.fl.file.clone()) else { return };
        if self.fl.busy() {
            return;
        }
        let (blocks, _) = check_file(&self.tx, Some(b), Some(&f));
        if let Some(first) = blocks.first() {
            self.log(format!("{} {first}", self.tx.t("log.error")));
            return;
        }
        if !self.fl.risk_ok {
            self.log(self.tx.t("fl.riskNeeded"));
            return;
        }
        if self.fl.port.is_empty() {
            self.log(self.tx.t("m.choosePort"));
            return;
        }
        if self.link.has_job() {
            self.log(self.tx.t("m.why.job running"));
            return;
        }
        // an dem Port hängt eine andere verbundene Maschine (slots.rs): nie darüber flashen
        if self.bg_taken(&self.fl.port) {
            self.log(format!("[{}] {}.", self.tx.t("ms.title"), self.tx.t("m.why.already-connected")));
            return;
        }
        if backup_checked && self.link.connected() && !self.fl_backup_now() {
            self.fl.ask = Some(Ask::NoBackup);
            return;
        }
        self.fl_start(b, f);
    }

    fn fl_start(&mut self, b: &'static Board, f: FileInfo) {
        // Verbindung auf dem Port trennen (Flashen braucht den Port); ein Job läuft hier nie
        if self.link.connected() {
            self.link.close();
        }
        let usb_jtag = self.fl.ports.iter().find(|p| p.name == self.fl.port).is_some_and(|p| p.vid == Some(12346));
        let baud = parse_float(&self.fl.baud);
        let job = FlashJob {
            kind: f.kind.clone(),
            data: self.fl.data.clone(),
            offset: f.offset as u32,
            baud: if baud.is_finite() && baud > 0.0 { baud as u32 } else { 115200 },
            usb_jtag,
            flash_size: b.flash.filter(|x| *x != 0.0).unwrap_or(f.flash_size) as u32,
        };
        let port = self.fl.port.clone();
        let (tx, rx) = channel::<Value>();
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        let h = std::thread::spawn(move || {
            // den Lese-Fäden der alten Verbindung Zeit geben, den Port loszulassen
            std::thread::sleep(std::time::Duration::from_millis(400));
            let mut p = crate::serial::open_flash_port(&port)?;
            let prog = move |_n: &str, j: String| {
                let _ = tx.send(serde_json::from_str(&j).unwrap_or(Value::Null));
            };
            run_flash(&mut p, &job, &prog, &c2)
        });
        self.fl.stage = self.tx.t("fl.stage.prepare");
        self.fl.pct = 0.0;
        self.fl.result = None;
        self.fl.work = Some(Work::Flash(h, rx, cancel));
    }

    /// `CNC_NATIVE_SHOW=setup.flashed` / `setup.flashunsure`: das Ergebnis ohne Board zeigen (nur zum Ansehen)
    pub(crate) fn fl_look(&mut self, unsure: bool) {
        let head = self.tx.tv("fl.success", &[("chip", "ESP32-S3".into()), ("kb", "1536".into()), ("s", "31.4".into())]);
        self.fl.pct = 100.0;
        self.fl.stage = self.tx.t("fl.stage.done");
        self.fl.result = Some((true, head, self.tx.t("fl.afterHint"), Some(if unsure { "fl.start.unsure" } else { "fl.start.reset" })));
    }

    /// jedes Bild: Fortschritt und Ende
    pub fn fl_poll(&mut self, ctx: &egui::Context) {
        let Some(w) = &self.fl.work else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(80));
        match w {
            Work::Flash(h, rx, _) => {
                for v in rx.try_iter().collect::<Vec<_>>() {
                    let (s, p) = progress_text(&self.tx, &v, self.fl.pct);
                    self.fl.stage = s;
                    self.fl.pct = p;
                }
                if !h.is_finished() {
                    return;
                }
                let Some(Work::Flash(h, ..)) = self.fl.work.take() else { return };
                let res = h.join().unwrap_or_else(|_| Err("thread".into()));
                let f = self.fl.file.clone();
                match res {
                    Ok(res) => {
                        let info: Value = serde_json::from_str(&res).unwrap_or(json!({}));
                        let chip = info["chip"].as_str().filter(|c| !c.is_empty()).map(String::from).unwrap_or_else(|| f.as_ref().map(|f| f.chip.clone()).unwrap_or_default());
                        let bytes = info["bytes"].as_f64().filter(|b| *b != 0.0).unwrap_or_else(|| f.as_ref().map(|f| f.size).unwrap_or(0.0));
                        let secs = match &info["seconds"] {
                            Value::Null => "–".to_string(),
                            v => crate::jobtext::js_string(v),
                        };
                        let head = self.tx.tv("fl.success", &[("chip", chip), ("kb", crate::jsmath::js_num(crate::jsmath::js_round(bytes / 1024.0))), ("s", secs)]);
                        let after = self.tx.t(if f.as_ref().is_some_and(|f| has_ci(&f.version, "grblhal")) { "fl.hal.after" } else { "fl.afterHint" });
                        // startet das Board die neue Firmware? (flash.rs, plan_start)
                        let start = start_key(&info);
                        self.fl.pct = 100.0;
                        self.fl.stage = self.tx.t("fl.stage.done");
                        self.fl.result = Some((true, head, after, start));
                        let name = f.map(|f| f.name).unwrap_or_default();
                        self.log(self.tx.tv("fl.successLog", &[("file", name)]));
                        if let Some(k) = start {
                            self.log(format!("[Flash] {}", self.tx.t(k)));
                        }
                    }
                    Err(e) => {
                        self.fl.stage.clear();
                        self.fl.result = Some((false, error_help(&self.tx, &e), String::new(), None));
                        self.log(format!("{} {e}", self.tx.t("fl.failedLog")));
                    }
                }
                self.fl.risk_ok = false;
            }
            Work::Restore(h, rx) => {
                let lines: Vec<String> = rx.try_iter().collect();
                let done = h.is_finished();
                for l in lines {
                    self.log(l.clone());
                    self.fl.stage = l;
                }
                if done {
                    self.fl.work = None;
                }
            }
        }
    }

    fn fl_restore(&mut self) {
        let Some(b) = load_backup() else { return };
        if self.fl.busy() || self.sp.busy() {
            return;
        }
        if !self.sp_free() {
            self.log(self.tx.t(if self.link.has_job() { "m.why.job running" } else { "conn.connectFirst" }));
            return;
        }
        let Some(h) = self.link.handle() else { return };
        let (tx, rx) = channel::<String>();
        let io = Pio::new(h, self.link.watch.clone(), self.link.stop_counter(), Texts::new(&self.tx.lang), Box::new(move |s| {
            let _ = tx.send(s);
        }));
        let fw = self.link.firmware.clone().unwrap_or_default();
        let w = self.link.watch.clone();
        let h = std::thread::spawn(move || run_restore(&io, &b, &fw, &|k| w.setting(k).is_some()));
        self.fl.stage = self.tx.t("fl.stage.restore");
        self.fl.work = Some(Work::Restore(h, rx));
    }

    /// Seite zeichnen
    pub fn flash_page(&mut self, ui: &mut egui::Ui) {
        if !self.fl.started {
            self.fl.started = true;
            let st = Settings::load();
            let saved = st.get(BOARD_KEY);
            // verbundenes Board ($I), sonst das zuletzt gesehene (guess_board in flashpw.rs)
            let seen = if self.link.connected() { self.link.info.name.clone() } else { crate::boardinfo::last_seen(&st).and_then(|v| v["name"].as_str().map(String::from)).unwrap_or_default() };
            self.fl.board = guess_board(saved.as_deref(), &format!("{} {seen}", self.link.firmware.as_deref().unwrap_or("")));
            self.fl_scan();
        }
        let tx = Texts::new(&self.tx.lang);
        let busy = self.fl.busy();
        let b = self.fl_board();
        let f = self.fl.file.clone();
        let (blocks, warns) = check_file(&tx, b, f.as_ref());
        let can_flash = b.is_some() && f.is_some() && !busy && blocks.is_empty() && self.fl.risk_ok;
        let backup = load_backup();
        let mut act: Option<&'static str> = None;
        let mut new_board: Option<Option<usize>> = None;
        let mut url: Option<&'static str> = None;
        use crate::emotext::{label, label_lh};
        use crate::pagelook::{self as look, Note};
        ui.spacing_mut().item_spacing.y = 0.0;
        // .tool-scope: 0,7 rem gedämpft
        let scope = |ui: &mut egui::Ui, t: &str| {
            ui.add_space(4.0);
            label_lh(ui, t, theme::font(9.1, W::Regular), MUTED, 1.3);
        };
        // h2 „⚡ Board flashen“ + .panel-desc wie die App
        look::h2(ui, &mut self.icons, Some("bolt"), &tx.t("fl.title"));
        ui.add_space(6.0);
        look::desc(ui, &tx.t("fl.desc"));
        ui.add_space(12.0);
        // 1. Board
        step(ui, "1", &tx.t("fl.step.board"), |ui| {
            let shown = b.map(|b| format!("{} – {}", board_name(&tx, b), b.chip)).unwrap_or_else(|| tx.t("fl.board.choose"));
            let w = ui.available_width().min(460.0);
            ui.add_enabled_ui(!busy, |ui| {
                crate::controls::combo("fl-board").selected_text(RichText::new(shown).font(theme::mono(10.4))).width(w).truncate().height(480.0).show_ui(ui, |ui| {
                    if ui.selectable_label(self.fl.board.is_none(), tx.t("fl.board.choose")).clicked() {
                        new_board = Some(None);
                    }
                    for (i, x) in BOARDS.iter().enumerate() {
                        if ui.selectable_label(self.fl.board == Some(i), format!("{} – {}", board_name(&tx, x), x.chip)).clicked() {
                            new_board = Some(Some(i));
                        }
                    }
                });
            });
            match b {
                Some(bb) if bb.manual_guide.is_some() => {
                    ui.add_space(8.0);
                    look::box_note(ui, Note::Warn, &format!("⚠ {}", tx.tv("fl.chk.manual", &[("board", board_name(&tx, bb))])));
                    details(ui, "fl-manual", &format!("🛠️ {}", tx.t(bb.manual_title.unwrap_or("fl.manual.title"))), true, |ui| help_text(ui, &tx.raw(bb.manual_guide.unwrap_or_default())));
                }
                Some(bb) => {
                    let accept = if bb.kind == "avr" { ".hex" } else { ".bin / .elf / .zip" };
                    scope(ui, &tx.tv("fl.board.accepts", &[("files", accept.into()), ("chip", bb.chip.into())]));
                }
                None => {
                    ui.add_space(8.0);
                    look::box_note(ui, Note::Warn, &format!("⚠ {}", tx.t("fl.chk.noBoard")));
                }
            }
            // Was ist auf dem Board (verbunden: $I, sonst zuletzt gesehen) – und passt die Datei dazu?
            let now = self.link.connected().then_some(&self.link.info);
            let last = crate::boardinfo::last_seen(&Settings::load());
            if let Some((line, items)) = crate::boardinfo::board_compare(&tx, now, last.as_ref(), f.as_ref().map(|f| (f.version.as_str(), f.name.as_str()))) {
                ui.add_space(8.0);
                label(ui, &line, theme::font(10.4, W::Regular), MUTED);
                for (text, kind) in items {
                    let col = match kind {
                        "newer" => SUCCESS,
                        "older" => look::CHANGED,
                        "warn" => WARNING,
                        _ => TEXT,
                    };
                    ui.add_space(4.0);
                    label(ui, &text, theme::font(10.4, W::Regular), col);
                }
            }
        });
        // 2. Datei
        step(ui, "2", &tx.t("fl.step.file"), |ui| {
            ui.horizontal(|ui| {
                if look::button(ui, &format!("📂 {}", tx.t("fl.pick")), false, false, !busy && b.is_some_and(|b| b.kind != "manual")).clicked() {
                    act = Some("pick");
                }
                // .fl-file: Mono, gedämpft
                ui.add(egui::Label::new(RichText::new(f.as_ref().map(|f| f.name.clone()).unwrap_or_else(|| tx.t("fl.noFile"))).color(MUTED).font(theme::mono(10.4))).wrap());
            });
            if b.is_none_or(|b| b.kind == "avr") {
                ui.add_space(6.0);
                if look::button(ui, &format!("📦 {}", tx.t("fl.bundled")), false, false, !busy).on_hover_text(tx.t("fl.bundledTip")).clicked() {
                    act = Some("bundled");
                }
            }
            if let Some(f) = &f {
                let kind_text = match f.kind.as_str() {
                    "avr" => tx.t("fl.type.hex"),
                    "elf" => tx.t("fl.type.elf"),
                    "zip" => tx.t("fl.type.zip"),
                    _ if f.merged => tx.t("fl.type.merged"),
                    _ => tx.t("fl.type.app"),
                };
                ui.add_space(10.0);
                let mut rows = vec![(tx.t("fl.info.chip"), f.chip.clone(), false), (tx.t("fl.info.type"), kind_text, false), (tx.t("fl.info.size"), mb(f.size), false), (tx.t("fl.info.flash"), mb(f.flash_size), false)];
                if f.kind == "zip" {
                    rows.push((tx.t("fl.info.parts"), f.parts.iter().map(|(n, o)| format!("{n} → {}", hex(*o))).collect::<Vec<_>>().join(" · "), true));
                }
                if !f.version.is_empty() {
                    rows.push((tx.t("fl.info.version"), f.version.clone(), true));
                }
                look::info_grid(ui, &rows);
                if f.kind != "avr" && f.kind != "zip" {
                    ui.add_space(6.0);
                    label(ui, &tx.t("fl.info.offset"), theme::font(9.1, W::Regular), MUTED);
                    ui.add_space(2.0);
                    let r = ui.add_enabled(!busy, crate::theme::line(&mut self.fl.offset_buf).desired_width(102.0).font(theme::mono(10.4))).on_hover_text(tx.t("fl.offsetTip"));
                    if r.lost_focus() {
                        act = Some("offset");
                    }
                }
                ui.add_space(4.0);
                // .fl-block: roter Kasten, .sp-warn: gelber Kasten
                for bl in &blocks {
                    ui.add_space(6.0);
                    look::box_note(ui, Note::Danger, &format!("⛔ {bl}"));
                }
                let mut all = f.warnings.clone();
                all.extend(warns.iter().cloned());
                if f.kind == "esp" && f.merged {
                    all.push(tx.t("fl.warn.mergedResets"));
                }
                for w in all {
                    ui.add_space(6.0);
                    look::box_note(ui, Note::Warn, &format!("⚠ {w}"));
                }
            }
            // Anleitungen je Board (eingeklappt wie in der App)
            if let Some((bb, g)) = b.and_then(|bb| bb.orig_guide.map(|g| (bb, g))) {
                details(ui, "fl-orig", &format!("🏭 {}", tx.t(bb.orig_title.unwrap_or("fl.orig.title"))), false, |ui| {
                    help_text(ui, &tx.raw(&format!("fl.orig.{g}.howto")));
                    if let Some(l) = bb.links.first() {
                        ui.add_space(6.0);
                        if look::button(ui, &format!("🌐 {}", tx.t(bb.orig_open.unwrap_or("fl.orig.open"))), false, false, true).clicked() {
                            url = Some(link(l));
                        }
                    }
                    help_head(ui, &tx.t("fl.hal.afterTitle"));
                    help_text(ui, &tx.raw(&format!("fl.orig.{g}.after")));
                });
            }
            if let Some(g) = b.and_then(|bb| bb.hal_guide) {
                details(ui, "fl-hal", &format!("🧩 {}", tx.t("fl.hal.title")), false, |ui| {
                    help_text(ui, &tx.raw(&format!("fl.hal.{g}.howto")));
                    ui.add_space(6.0);
                    if look::button(ui, &format!("🌐 {}", tx.t("fl.hal.open")), false, false, true).clicked() {
                        url = Some(link("fl.link.grblhal"));
                    }
                    help_head(ui, &tx.t("fl.hal.afterTitle"));
                    help_text(ui, &tx.raw(&format!("fl.hal.{g}.after")));
                    help_head(ui, &tx.t("fl.hal.webTitle"));
                    help_text(ui, &tx.raw(&format!("fl.hal.{g}.web")));
                    ui.add_space(6.0);
                    if look::button(ui, &format!("⬇ {}", tx.t("fl.hal.webuiFile")), false, false, true).clicked() {
                        url = Some(link("fl.link.webuiFile"));
                    }
                });
            }
            let links: Vec<&str> = match b {
                Some(b) => b.links.to_vec(),
                None => LINKS.iter().map(|(k, _)| *k).filter(|k| *k != "fl.link.webuiFile").collect(),
            };
            if !links.is_empty() {
                // .fl-links: 0,74 rem, mit „ · “ getrennt
                ui.add_space(8.0);
                let n = links.len();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    ui.spacing_mut().interact_size.y = 13.0;
                    ui.set_row_height(13.0);
                    let lf = theme::font(9.6, W::Regular);
                    ui.label(RichText::new(tx.t("fl.where")).color(MUTED).font(lf.clone()));
                    for (i, k) in links.into_iter().enumerate() {
                        if ui.link(RichText::new(tx.t(k)).font(lf.clone())).clicked() {
                            url = Some(link(k));
                        }
                        if i + 1 < n {
                            ui.label(RichText::new("·").color(MUTED).font(lf.clone()));
                        }
                    }
                });
            }
        });
        // 3. Anschluss
        step(ui, "3", &tx.t("fl.step.port"), |ui| {
            ui.horizontal(|ui| {
                let label = |p: &PortEntry| {
                    let mut s = p.name.clone();
                    if !p.chip.is_empty() {
                        s.push_str(&format!(" – {}", p.chip));
                    }
                    if !p.product.is_empty() {
                        s.push_str(&format!(" · {}", p.product));
                    }
                    s
                };
                let shown = self.fl.ports.iter().find(|p| p.name == self.fl.port).map(label).unwrap_or_else(|| tx.t("m.noPorts"));
                let w = (ui.available_width() - 160.0).clamp(160.0, 460.0);
                ui.add_enabled_ui(!busy, |ui| {
                    crate::controls::combo("fl-port").selected_text(RichText::new(shown).font(theme::mono(10.4))).width(w).truncate().show_ui(ui, |ui| {
                        for p in self.fl.ports.iter().map(|p| (p.name.clone(), label(p))).collect::<Vec<_>>() {
                            ui.selectable_value(&mut self.fl.port, p.0, p.1);
                        }
                    });
                });
                if look::button(ui, "🔍", false, false, !busy).on_hover_text(tx.t("m.scanTip")).clicked() {
                    act = Some("scan");
                }
                if f.as_ref().is_none_or(|f| f.kind != "avr") {
                    ui.add_enabled_ui(!busy, |ui| {
                        crate::controls::combo("fl-baud").selected_text(RichText::new(&self.fl.baud).font(theme::mono(10.4))).width(90.0).show_ui(ui, |ui| {
                            for x in ["921600", "460800", "230400", "115200"] {
                                ui.selectable_value(&mut self.fl.baud, x.to_string(), x);
                            }
                        });
                    })
                    .response
                    .on_hover_text(tx.t("fl.baudTip"));
                }
            });
            if self.fl.ports.iter().find(|p| p.name == self.fl.port).is_some_and(|p| p.chip.starts_with("ESP32-S3/C3")) {
                scope(ui, &tx.t("fl.usbJtag"));
            }
            if self.link.connected() {
                scope(ui, &tx.t("fl.willDisconnect"));
            }
        });
        // 4. Sichern
        step(ui, "4", &tx.t("fl.step.backup"), |ui| {
            ui.add_enabled(!busy, crate::controls::Check::new(&mut self.fl.backup, RichText::new(tx.t("fl.backupBefore")).font(theme::font(10.9, W::Regular))));
            scope(ui, &match &backup {
                Some(bk) => tx.tv(
                    "fl.backupHave",
                    &[
                        ("n", bk["settings"].as_object().map(|o| o.len()).unwrap_or(0).to_string()),
                        ("date", date_shown(&self.tx.lang, bk["date"].as_str().unwrap_or(""))),
                        ("fw", bk["firmware"].as_str().unwrap_or("").to_string()),
                    ],
                ),
                None => tx.t("fl.backupNone"),
            });
            if backup.is_some() {
                ui.add_space(6.0);
                if look::button(ui, &format!("↩ {}", tx.t("fl.restore")), false, false, !busy).on_hover_text(tx.t("fl.restoreTip")).clicked() {
                    act = Some("restore");
                }
            }
        });
        // 5. Flashen
        step(ui, "5", &tx.t("fl.step.flash"), |ui| {
            let risk_dis = busy || f.is_none() || !blocks.is_empty();
            let mut risk = self.fl.risk_ok;
            // .fl-risk: gelber Kasten mit dem Haken „auf eigene Gefahr“
            let amber = Color32::from_rgb(0xe0, 0xa0, 0x30);
            egui::Frame::new().fill(amber.gamma_multiply(0.08)).stroke(egui::Stroke::new(1.0, WARNING)).corner_radius(8).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if ui.add_enabled(!risk_dis, crate::controls::Check::new(&mut risk, RichText::new(tx.t("fl.risk")).font(theme::font(10.66, W::Regular)))).changed() {
                    self.fl.risk_ok = risk;
                }
                scope(ui, &tx.t("fl.riskHw"));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if look::button(ui, &format!("⚡ {}", tx.t("fl.go")), true, false, can_flash).clicked() {
                    act = Some("go");
                }
                if busy && matches!(self.fl.work, Some(Work::Flash(..))) && look::button(ui, &format!("✕ {}", tx.t("dlg.cancel")), false, false, true).clicked() {
                    act = Some("cancel");
                }
            });
            ui.add_space(10.0);
            progress(ui, (self.fl.pct / 100.0) as f32);
            ui.add_space(4.0);
            // .fl-stage: eigene Zeile, auch leer (die Seite springt nicht)
            label(ui, if self.fl.stage.is_empty() { " " } else { &self.fl.stage }, theme::font(10.4, W::Regular), MUTED);
            if let Some((ok, head, after, start)) = &self.fl.result {
                // .fl-ok / .fl-err
                ui.add_space(8.0);
                look::box_note(ui, if *ok { Note::Ok } else { Note::Danger }, &format!("{} {head}", if *ok { "✔" } else { "✕" }));
                if let Some(k) = start {
                    ui.add_space(6.0);
                    look::box_note(ui, if *k == "fl.start.unsure" { Note::Warn } else { Note::Info }, &tx.t(k));
                }
                if !after.is_empty() {
                    scope(ui, after);
                }
            }
            details(ui, "fl-help", &tx.t("fl.helpTitle"), false, |ui| help_text(ui, &tx.raw("fl.help")));
        });
        if let Some(i) = new_board {
            if self.fl.board != i {
                self.fl_set_board(i);
            }
        }
        if let Some(u) = url {
            ui.ctx().open_url(egui::OpenUrl::new_tab(u));
        }
        match act {
            Some("pick") => self.fl_pick(),
            Some("bundled") => self.fl_bundled(None),
            Some("scan") => self.fl_scan(),
            Some("restore") => self.fl.ask = Some(Ask::Restore),
            Some("go") => self.fl.ask = Some(Ask::Flash),
            Some("cancel") => {
                if let Some(Work::Flash(_, _, c)) = &self.fl.work {
                    c.store(true, Ordering::SeqCst);
                }
            }
            Some("offset") => {
                let v = self.fl.offset_buf.trim().to_lowercase();
                let n = match v.strip_prefix("0x") {
                    Some(h) => i64::from_str_radix(h.trim_end_matches(|c: char| !c.is_ascii_hexdigit()), 16).ok().map(|x| x as f64),
                    None => Some(crate::setpage::parse_int(&v)).filter(|x| x.is_finite()),
                };
                if let (Some(n), Some(file)) = (n, self.fl.file.as_mut()) {
                    if n >= 0.0 {
                        file.offset = n;
                    }
                }
                if let Some(file) = &self.fl.file {
                    self.fl.offset_buf = hex(file.offset);
                }
                self.fl.risk_ok = false;
            }
            _ => {}
        }
        self.fl_dialogs(ui.ctx());
    }

    fn fl_dialogs(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.fl.ask.clone() else { return };
        let tx = Texts::new(&self.tx.lang);
        let text = match &ask {
            Ask::Flash => {
                let (Some(b), Some(f)) = (self.fl_board(), self.fl.file.as_ref()) else {
                    self.fl.ask = None;
                    return;
                };
                tx.tv("fl.confirm", &[("file", f.name.clone()), ("chip", format!("{} → {}", f.chip, board_name(&tx, b))), ("port", self.fl.port.clone())])
            }
            Ask::NoBackup => tx.t("fl.confirmNoBackup"),
            Ask::Restore => {
                let bk = load_backup().unwrap_or(Value::Null);
                tx.tv("fl.confirmRestore", &[("n", bk["settings"].as_object().map(|o| o.len()).unwrap_or(0).to_string()), ("date", date_shown(&self.tx.lang, bk["date"].as_str().unwrap_or("")))])
            }
        };
        let mut answer = None;
        crate::pagelook::modal(ctx, "fl-ask", 400.0, |ui| {
            use crate::pagelook::{button_w, Tone};
            crate::emotext::label_lh(ui, &text, theme::font(11.4, W::Regular), TEXT, 1.4);
            ui.add_space(10.0);
            let half = (ui.available_width() - 8.0) / 2.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if button_w(ui, &tx.t("dlg.cancel"), Tone::Plain, true, half).clicked() {
                    answer = Some(false);
                }
                let (ok, tone) = if ask == Ask::Restore { (tx.t("fl.restore"), Tone::Primary) } else { (format!("⚡ {}", tx.t("fl.go")), Tone::DangerFill) };
                if button_w(ui, &ok, tone, true, half).clicked() {
                    answer = Some(true);
                }
            });
        });
        match answer {
            None => {}
            Some(false) => self.fl.ask = None,
            Some(true) => {
                self.fl.ask = None;
                match ask {
                    Ask::Flash => {
                        let backup = self.fl.backup;
                        self.fl_go(backup);
                    }
                    Ask::NoBackup => {
                        if let (Some(b), Some(f)) = (self.fl_board(), self.fl.file.clone()) {
                            self.fl_start(b, f);
                        }
                    }
                    Ask::Restore => self.fl_restore(),
                }
            }
        }
    }
}

/// Schritt als .sp-card mit „1 · Titel“ wie die App (pagelook.rs)
fn step(ui: &mut egui::Ui, n: &str, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    crate::pagelook::step_card(ui, n, title, body);
}

/// Aufklapp-Text (.fl-help): Titel 0,78 rem, Inhalt gedämpft
fn details(ui: &mut egui::Ui, id: &str, title: &str, open: bool, body: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(10.0);
    let f = theme::font(10.14, W::Regular);
    let eid = ui.make_persistent_id(id);
    let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), eid, open);
    let g = crate::emotext::layout(ui.painter(), title, &f, TEXT, (ui.available_width() - 14.0).max(60.0), None);
    let (r, resp) = ui.allocate_exact_size(vec2(14.0 + g.size().x, g.size().y.max(14.0)), egui::Sense::click());
    if resp.clicked() {
        st.toggle(ui);
    }
    // Dreieck wie bei <summary>: zu = nach rechts, offen = nach unten
    let c = egui::pos2(r.min.x + 5.0, r.min.y + 7.0);
    let q = if st.is_open() { [vec2(-4.0, -2.5), vec2(4.0, -2.5), vec2(0.0, 3.5)] } else { [vec2(-2.5, -4.0), vec2(3.5, 0.0), vec2(-2.5, 4.0)] };
    ui.painter().add(egui::Shape::convex_polygon(q.iter().map(|d| c + *d).collect(), TEXT, egui::Stroke::NONE));
    g.paint(ui.ctx(), ui.painter(), egui::pos2(r.min.x + 14.0, r.min.y), TEXT);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    st.show_body_unindented(ui, |ui| {
        ui.add_space(6.0);
        body(ui);
    });
}
fn help_text(ui: &mut egui::Ui, t: &str) {
    crate::emotext::label_lh(ui, t, theme::font(10.14, W::Regular), MUTED, 1.5);
}
/// .fl-hal-h: 0,85 rem fett
fn help_head(ui: &mut egui::Ui, t: &str) {
    ui.add_space(12.0);
    crate::emotext::label(ui, t, theme::font(11.05, W::Bold), TEXT);
    ui.add_space(4.0);
}

/// Fortschritt (.fl-progress): 10 hoch, Verlauf von der Akzentfarbe nach Grün, immer zu sehen
fn progress(ui: &mut egui::Ui, part: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 5, crate::theme::BG_PANEL);
    let w = r.width() * part.clamp(0.0, 1.0);
    if w > 0.5 {
        let f = egui::Rect::from_min_size(r.min, vec2(w, r.height()));
        let (a, b) = (crate::theme::ACCENT, SUCCESS);
        let mut m = egui::Mesh::default();
        for (pt, c) in [(f.left_top(), a), (f.right_top(), b), (f.right_bottom(), b), (f.left_bottom(), a)] {
            m.colored_vertex(pt, c);
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(egui::Shape::mesh(m));
    }
    p.rect_stroke(r, 5, egui::Stroke::new(1.0, crate::theme::BORDER), egui::StrokeKind::Inside);
}

/// „JJJJ-MM-TTTHH:MM:SS…Z“ (UTC) → Sekunden seit 1970
pub(crate) fn iso_secs(iso: &str) -> Option<u64> {
    let n = |a: usize, b: usize| iso.get(a..b).filter(|x| x.bytes().all(|c| c.is_ascii_digit())).and_then(|x| x.parse::<i64>().ok());
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (hh, mm, ss) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Kalenderdatum → Tage seit 1970 (Howard Hinnant, days_from_civil)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    u64::try_from(days * 86400 + hh * 3600 + mm * 60 + ss).ok()
}

/// Zeitpunkt der Sicherung wie `toLocaleString` (in der Datei steht ISO, UTC); unlesbar = wie gespeichert
fn date_shown(lang: &str, iso: &str) -> String {
    iso_secs(iso).map(|s| crate::startpage::local_date(lang, s)).unwrap_or_else(|| iso.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::io::{Read, Write};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    fn en() -> Texts {
        Texts::new("en")
    }

    #[test]
    fn checks_block_wrong_combinations() {
        let tx = en();
        let by = |id: &str| BOARDS.iter().find(|b| b.id == id).unwrap();
        let max = by("mks-dlc32-max");
        let uno = by("arduino-uno");
        // keine Wahl, Anleitung-Boards
        assert_eq!(check_file(&tx, None, None).0, vec![tx.t("fl.chk.noBoard")]);
        assert_eq!(check_file(&tx, Some(by("sienci-slb")), None).0.len(), 1);
        // ESP32-Datei auf die MAX (S3): gesperrt
        let mut bin = vec![0u8; 0x9000];
        bin[0] = 0xe9;
        bin[3] = 0x30;
        bin[12] = 0;
        bin[0x8000] = 0xaa;
        bin[0x8001] = 0x50;
        let f = inspect_bin(&tx, &bin, "fw.bin", "/x/fw.bin");
        assert_eq!((f.chip.as_str(), f.merged, f.offset, f.flash_size), ("ESP32", true, 0.0, 8.0 * MB));
        let (bl, _) = check_file(&tx, Some(max), Some(&f));
        assert!(bl.iter().any(|b| b.contains("ESP32")), "{bl:?}");
        // dieselbe Datei für S3: frei; als Datei fürs normale DLC32 (Name) gesperrt
        bin[12] = 9;
        let ok = inspect_bin(&tx, &bin, "fw.bin", "/x/fw.bin");
        assert!(check_file(&tx, Some(max), Some(&ok)).0.is_empty());
        let mut other = ok.clone();
        other.name = "MKS DLC32 V2.1.bin".into();
        other.version = "MKS DLC32".into();
        assert!(!check_file(&tx, Some(max), Some(&other)).0.is_empty());
        // .bin auf Arduino: gesperrt; mitgelieferte GRBL auf UNO frei, auf der MAX gesperrt
        assert!(!check_file(&tx, Some(uno), Some(&ok)).0.is_empty());
        let grbl = inspect_hex(&tx, GRBL_HEX, "grbl_v1.1h.20190825.hex", "bundled:grbl");
        assert_eq!(grbl.size, 29_920.0);
        assert!(grbl.version.contains("Grbl 1.1h"), "{}", grbl.version);
        assert!(check_file(&tx, Some(uno), Some(&grbl)).0.is_empty());
        assert!(!check_file(&tx, Some(max), Some(&grbl)).0.is_empty());
        // zu groß für den Nano
        let mut big = grbl.clone();
        big.size = 31_000.0;
        assert!(!check_file(&tx, Some(by("arduino-nano")), Some(&big)).0.is_empty());
    }

    #[test]
    fn backup_date_is_shown_like_the_app() {
        assert_eq!(iso_secs("1970-01-02T00:00:01.000Z"), Some(86_401));
        assert_eq!(iso_secs("2026-12-15T10:20:30Z"), Some(1_797_330_030));
        assert_eq!(crate::startpage::date_text(iso_secs("2024-02-29T23:59:00Z").unwrap()), "2024-02-29 23:59");
        // kaputt oder ohne Uhrzeit: wie gespeichert, nie ein Absturz
        for x in ["", "gestern", "2026-13-01T00:00:00Z", "2026-12-15", "äöüäöüäöüäöüäöü"] {
            assert_eq!(date_shown("de", x), x);
        }
    }

    #[test]
    fn helpers_like_the_app() {
        let tx = en();
        assert_eq!(mb(8.0 * MB), "8.0 MB");
        assert_eq!(mb(32768.0), "0.03 MB");
        assert_eq!(hex(65536.0), "0x10000");
        assert_eq!(error_help(&tx, "no bootloader"), tx.t("fl.err.noBoot"));
        assert_eq!(error_help(&tx, "Port busy"), tx.tv("fl.err.portBusy", &[("m", "Port busy".into())]));
        assert_eq!(guess_board(None, "Grbl 1.1h MKS DLC32 MAX"), BOARDS.iter().position(|b| b.id == "mks-dlc32-max"));
        assert_eq!(guess_board(Some("arduino-nano"), ""), BOARDS.iter().position(|b| b.id == "arduino-nano"));
        assert_eq!(guess_board(Some("nope"), "Grbl"), None);
        assert_eq!(flash_size_code(8 << 20), 0x30);
        assert_eq!(fw_family("grblHAL 1.1f"), "hal");
        assert!(common_key("$130") && !common_key("$32x") && !common_key("$40"));
        let (s, p) = progress_text(&tx, &json!({"stage": "write", "done": 50, "total": 200, "msg": ""}), 0.0);
        assert_eq!((s.as_str(), p), (format!("{} 25%", tx.t("fl.stage.write")).as_str(), 25.0));
        assert_eq!(find_version(b"xx FluidNC v3.7.12 yy Grbl 1.1h", "fw V1.0.10.bin"), "FluidNC v3.7.12 · Grbl 1.1h · V1.0.10");
    }

    // ---------- simulierter Arduino (Optiboot), wie in den Tests von flash.rs ----------
    #[derive(Clone, Default)]
    struct Sh {
        to_dev: Arc<Mutex<VecDeque<u8>>>,
        to_host: Arc<Mutex<VecDeque<u8>>>,
        dtr: Arc<Mutex<bool>>,
        baud: Arc<Mutex<u32>>,
    }
    struct Port(Sh);
    impl Read for Port {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let t0 = Instant::now();
            loop {
                if let Some(b) = self.0.to_host.lock().unwrap().pop_front() {
                    buf[0] = b;
                    return Ok(1);
                }
                if t0.elapsed() > Duration::from_millis(5) {
                    return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "t"));
                }
                std::thread::sleep(Duration::from_micros(200));
            }
        }
    }
    impl Write for Port {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.to_dev.lock().unwrap().extend(buf.iter());
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl FlashPort for Port {
        fn set_dtr(&mut self, on: bool) {
            *self.0.dtr.lock().unwrap() = on;
        }
        fn set_rts(&mut self, _on: bool) {}
        fn set_baud(&mut self, b: u32) -> Result<(), String> {
            *self.0.baud.lock().unwrap() = b;
            Ok(())
        }
        fn clear_input(&mut self) {
            self.0.to_host.lock().unwrap().clear();
        }
    }
    fn spawn_avr(sh: Sh, stop: Arc<AtomicBool>) -> Arc<Mutex<Vec<u8>>> {
        let fl = Arc::new(Mutex::new(vec![0xFFu8; 32768]));
        let f2 = fl.clone();
        std::thread::spawn(move || {
            let (mut addr, mut q, mut last, mut boot) = (0usize, VecDeque::<u8>::new(), false, false);
            let reply = |sh: &Sh, d: &[u8]| {
                let mut o = vec![0x14];
                o.extend_from_slice(d);
                o.push(0x10);
                sh.to_host.lock().unwrap().extend(o);
            };
            while !stop.load(Ordering::SeqCst) {
                let dtr = *sh.dtr.lock().unwrap();
                if dtr && !last {
                    boot = true;
                    q.clear();
                }
                last = dtr;
                q.extend(sh.to_dev.lock().unwrap().drain(..));
                if !boot || *sh.baud.lock().unwrap() != 115_200 {
                    q.clear();
                    std::thread::sleep(Duration::from_micros(300));
                    continue;
                }
                let need = match q.front() {
                    None => {
                        std::thread::sleep(Duration::from_micros(300));
                        continue;
                    }
                    Some(&0x55) => 4,
                    Some(&0x64) => {
                        if q.len() >= 3 {
                            5 + (((q[1] as usize) << 8) | q[2] as usize)
                        } else {
                            3
                        }
                    }
                    Some(&0x74) => 5,
                    Some(_) => 2,
                };
                if q.len() < need {
                    std::thread::sleep(Duration::from_micros(300));
                    continue;
                }
                let c: Vec<u8> = q.drain(..need).collect();
                match c[0] {
                    0x30 | 0x50 | 0x51 => reply(&sh, &[]),
                    0x75 => reply(&sh, &[0x1E, 0x95, 0x0F]),
                    0x55 => {
                        addr = (((c[2] as usize) << 8) | c[1] as usize) * 2;
                        reply(&sh, &[]);
                    }
                    0x64 => {
                        let n = ((c[1] as usize) << 8) | c[2] as usize;
                        f2.lock().unwrap()[addr..addr + n].copy_from_slice(&c[4..4 + n]);
                        reply(&sh, &[]);
                    }
                    0x74 => {
                        let n = ((c[1] as usize) << 8) | c[2] as usize;
                        let d = f2.lock().unwrap()[addr..addr + n].to_vec();
                        reply(&sh, &d);
                    }
                    _ => {}
                }
            }
        });
        fl
    }

    /// Die mitgelieferte GRBL 1.1h über denselben Weg wie die Seite (run_flash) aufs Schein-Arduino: Byte für Byte
    #[test]
    fn bundled_grbl_lands_exactly_on_a_fake_arduino() {
        let sh = Sh { baud: Arc::new(Mutex::new(115_200)), ..Default::default() };
        let stop = Arc::new(AtomicBool::new(false));
        let fl = spawn_avr(sh.clone(), stop.clone());
        let job = FlashJob { kind: "avr".into(), data: GRBL_HEX.as_bytes().to_vec(), offset: 0, baud: 921_600, usb_jtag: false, flash_size: 32768 };
        let events = Arc::new(Mutex::new(vec![]));
        let ev = events.clone();
        let prog = move |_n: &str, j: String| ev.lock().unwrap().push(j);
        let res = run_flash(&mut Port(sh.clone()), &job, &prog, &AtomicBool::new(false)).unwrap();
        assert!(res.contains("ATmega328P"), "{res}");
        let image = flash::parse_ihex(GRBL_HEX).unwrap();
        assert_eq!(&fl.lock().unwrap()[..image.len()], &image[..]);
        assert!(events.lock().unwrap().iter().any(|e| e.contains("\"stage\":\"write\"")));
        stop.store(true, Ordering::SeqCst);
    }

    /// ESP ohne Board: „no bootloader“ (nichts geschrieben); ZIP, die mehr Flash braucht, wird vor dem Öffnen abgelehnt
    #[test]
    fn esp_paths_refuse_like_the_app() {
        let sh = Sh { baud: Arc::new(Mutex::new(115_200)), ..Default::default() };
        let job = FlashJob { kind: "esp".into(), data: vec![0xE9; 100], offset: 0, baud: 115_200, usb_jtag: true, flash_size: 4 << 20 };
        let quiet = |_n: &str, _j: String| {};
        assert_eq!(run_flash(&mut Port(sh.clone()), &job, &quiet, &AtomicBool::new(false)).unwrap_err(), "no bootloader");
        assert!(sh.to_dev.lock().unwrap().iter().all(|b| *b != 0x02), "keine Schreib-Befehle");
        let bad = FlashJob { kind: "zip".into(), data: b"PK no zip".to_vec(), ..job };
        assert!(run_flash(&mut Port(sh), &bad, &quiet, &AtomicBool::new(false)).is_err());
    }

    #[test]
    fn hint_about_the_firmware_that_starts() {
        assert_eq!(start_key(&json!({"start": "reset"})), Some("fl.start.reset"));
        assert_eq!(start_key(&json!({"start": "unsure"})), Some("fl.start.unsure"));
        assert_eq!(start_key(&json!({"start": "ok"})), None);
        assert_eq!(start_key(&json!({"chip": "ATmega328P"})), None, "Arduino");
    }

    #[test]
    fn texts_exist_in_every_language() {
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            let mut keys: Vec<String> = [
                "fl.title", "fl.desc", "fl.step.board", "fl.step.file", "fl.step.port", "fl.step.backup", "fl.step.flash", "fl.pick", "fl.bundled", "fl.bundledTip",
                "fl.restore", "fl.restoreTip", "fl.go", "fl.board.choose", "fl.info.chip", "fl.info.type", "fl.info.size", "fl.info.flash", "fl.info.parts",
                "fl.info.offset", "fl.offsetTip", "fl.info.version", "fl.where", "m.noPorts", "m.scanTip", "fl.baudTip", "fl.usbJtag", "fl.willDisconnect",
                "fl.backupBefore", "fl.risk", "fl.riskHw", "fl.helpTitle", "fl.help", "fl.noFile", "fl.board.accepts", "fl.type.hex", "fl.type.elf", "fl.type.zip",
                "fl.type.merged", "fl.type.app", "fl.backupHave", "fl.backupNone", "fl.backupDone", "fl.confirm", "fl.confirmNoBackup", "fl.confirmRestore",
                "fl.riskNeeded", "m.choosePort", "fl.stage.prepare", "fl.stage.done", "fl.stage.restore", "fl.success", "fl.start.reset", "fl.start.unsure", "fl.successLog", "fl.failedLog",
                "fl.afterHint", "fl.hal.after", "fl.bundledChosen", "fl.zipFailed", "fl.elfFailed", "fl.restored", "fl.restoreCommonOnly", "fl.hal.title",
                "fl.hal.open", "fl.hal.afterTitle", "fl.hal.webTitle", "fl.hal.webuiFile", "fl.orig.title", "fl.orig.open", "fl.manual.title", "fl.warn.elf",
                "fl.warn.mergedResets", "fl.chk.noBoard", "fl.chk.manual",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            for b in BOARDS.iter() {
                keys.extend(b.links.iter().map(|k| k.to_string()));
                keys.extend(b.name_key.map(String::from));
                keys.extend([b.orig_title, b.orig_open, b.manual_guide, b.manual_title].into_iter().flatten().map(String::from));
                if let Some(g) = b.orig_guide {
                    keys.push(format!("fl.orig.{g}.howto"));
                    keys.push(format!("fl.orig.{g}.after"));
                }
                if let Some(g) = b.hal_guide {
                    keys.extend(["howto", "after", "web"].map(|x| format!("fl.hal.{g}.{x}")));
                }
            }
            for k in keys {
                assert!(tx.has(&k), "{l}: {k}");
            }
        }
    }
}
