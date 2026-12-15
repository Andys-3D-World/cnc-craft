//! VERBINDUNGS-HILFE – Texte und Regeln ohne Fenster: Alarm-Text je Firmware (alarmText in src/machine.ts), Hinweis zum
//! USB-Chip (chipHint), gleiche Geräte in der 📡-Liste (net.dupHint, src-wasm/connlist.rs), Board-Zeile (show_info).
use crate::boardinfo::{fmt_build_date, BoardInfo};
use crate::connfind::NetDev;
use crate::texts::Texts;

/// Alarm-Text: 11–18 gibt es so nur bei grblHAL – bei anderen Firmwares bedeuten die Nummern etwas anderes
pub fn alarm_text(code: Option<i64>, firmware: &str, tx: &Texts) -> String {
    let unknown = || tx.t("grbl.alarmUnknown");
    let Some(c) = code else { return unknown() };
    if c > 10 && !firmware.to_lowercase().contains("grblhal") {
        return unknown();
    }
    let k = format!("grbl.alarm.{c}");
    if tx.has_key(&k) { tx.t(&k) } else { unknown() }
}

/// Kasten unter dem Status, solange die Maschine im Alarm ist: (Ursache, was tun, Zusatz bei Alarm 1)
pub fn alarm_box(code: Option<i64>, firmware: &str, tx: &Texts) -> (String, String, Option<String>) {
    let cause = if code.is_some() { alarm_text(code, firmware, tx) } else { tx.t("m.alarmGeneric") };
    (cause, tx.t("m.alarmHelp"), (code == Some(1)).then(|| tx.t("pin.alarm1Hint")))
}

/// Vorschub und Spindel nur, solange sie fährt (Run, Jog); in der gewählten Einheit
pub fn feed_line(state: &str, feed: Option<f64>, spindle: Option<f64>, inch: bool) -> Option<String> {
    if !matches!(state.split(':').next(), Some("Run" | "Jog")) {
        return None;
    }
    let r = |v: f64| crate::jsmath::js_num((v + 0.5).floor());
    let f = feed.filter(|v| v.is_finite())?;
    let f = if inch { crate::units::fmt_feed(f, 0.0, true) } else { format!("F{}", r(f)) };
    Some(format!("{f} S{}", r(spindle.filter(|v| v.is_finite()).unwrap_or(0.0))))
}

/// Was an diesem USB-Chip meistens hängt (chipHint)
pub fn chip_hint(chip: &str) -> Option<&'static str> {
    Some(match chip {
        "CH340" | "CH341" => "m.hint.ch340",
        "CH9102" | "CH343" | "CP210x" => "m.hint.esp32",
        "ESP32-S3/C3 USB" | "ESP32 USB" => "m.hint.esp32s3",
        "Arduino" => "m.hint.arduino",
        "STM32 USB" => "m.hint.stm32",
        "FTDI" => "m.hint.ftdi",
        _ => return None,
    })
}

/// Mehrere GRBL-Geräte, die man am Namen nicht unterscheiden kann (kein, Standard- oder gleicher Name)?
pub fn look_alike(devs: &[NetDev]) -> bool {
    let grbl: Vec<&NetDev> = devs.iter().filter(|d| d.kind == "grbl").collect();
    let mut ips: Vec<&str> = vec![];
    for d in &grbl {
        if !ips.contains(&d.ip.as_str()) {
            ips.push(&d.ip);
        }
    }
    if ips.len() < 2 {
        return false;
    }
    let names: Vec<&str> = ips.iter().map(|ip| grbl.iter().find(|d| d.ip == *ip).map_or("", |d| d.host.as_str())).collect();
    let mut uniq = names.clone();
    uniq.sort_unstable();
    uniq.dedup();
    names.iter().any(|n| n.is_empty() || crate::wifiplan::is_default_host(n)) || uniq.len() < names.len()
}

/// Zeilen unter „Verbunden: …“: Board mit Firmware-Stand und Name im Netz (nur was das Board gemeldet hat)
pub fn board_lines(b: &BoardInfo, firmware: &str, tx: &Texts) -> Vec<String> {
    let mut out = vec![];
    if !b.version.is_empty() {
        let name = if b.name.is_empty() { firmware.split(' ').next().unwrap_or("").to_string() } else { b.name.clone() };
        let d = if b.date.is_empty() { "–".to_string() } else { fmt_build_date(&b.date) };
        out.push(tx.tv("m.boardLine", &[("name", name), ("v", b.version.clone()), ("d", d)]));
    }
    if !b.host.is_empty() {
        out.push(tx.tv("m.hostLine", &[("h", b.host.clone())]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en() -> Texts {
        Texts::new("en")
    }

    #[test]
    fn alarms_11_to_18_only_for_grblhal() {
        let tx = en();
        for c in 11..=18 {
            assert_eq!(alarm_text(Some(c), "grblHAL 1.1f", &tx), tx.t(&format!("grbl.alarm.{c}")));
            for fw in ["GRBL 1.1h", "FluidNC v3.7.8", "Grbl_ESP32 1.3a", ""] {
                assert_eq!(alarm_text(Some(c), fw, &tx), tx.t("grbl.alarmUnknown"), "{c} {fw}");
            }
        }
        assert_eq!(alarm_text(Some(1), "GRBL 1.1h", &tx), tx.t("grbl.alarm.1"));
        assert_eq!(alarm_text(Some(99), "grblHAL", &tx), tx.t("grbl.alarmUnknown"));
        assert_eq!(alarm_text(None, "grblHAL", &tx), tx.t("grbl.alarmUnknown"));
        let (c, h, extra) = alarm_box(Some(1), "GRBL 1.1h", &tx);
        assert!(c == tx.t("grbl.alarm.1") && h == tx.t("m.alarmHelp") && extra.is_some());
        let (c, _, extra) = alarm_box(None, "", &tx);
        assert!(c == tx.t("m.alarmGeneric") && extra.is_none());
    }

    #[test]
    fn feed_and_speed_only_while_moving() {
        assert_eq!(feed_line("Run", Some(1499.6), Some(12000.0), false).as_deref(), Some("F1500 S12000"));
        assert_eq!(feed_line("Jog", Some(300.0), None, false).as_deref(), Some("F300 S0"));
        for s in ["Idle", "Hold:0", "Alarm", ""] {
            assert_eq!(feed_line(s, Some(1.0), Some(1.0), false), None, "{s}");
        }
        assert_eq!(feed_line("Run", None, None, false), None);
        assert!(feed_line("Run", Some(2540.0), Some(0.0), true).unwrap().contains("100"));
    }

    #[test]
    fn chips_of_the_app_have_a_hint() {
        let tx = en();
        for (vid, pid) in [(0x1a86, 0x7523), (0x1a86, 0x5523), (0x1a86, 0x55d4), (0x1a86, 0x55d3), (0x10c4, 1), (0x303a, 0x1001), (0x303a, 2), (0x2341, 1), (0x0483, 1), (0x0403, 1)] {
            let k = chip_hint(crate::serial::chip_name(vid, pid)).unwrap_or_else(|| panic!("{vid:x}:{pid:x}"));
            assert!(tx.has_key(k), "{k}");
        }
        assert_eq!(chip_hint("RP2040"), None);
        assert_eq!(chip_hint(""), None);
    }

    fn dev(ip: &str, kind: &str, host: &str) -> NetDev {
        NetDev { ip: ip.into(), port: 23, kind: kind.into(), firmware: String::new(), name: String::new(), host: host.into() }
    }

    #[test]
    fn same_looking_devices() {
        assert!(!look_alike(&[dev("1", "grbl", "")]));
        assert!(!look_alike(&[dev("1", "grbl", ""), dev("1", "grbl", "")]), "one device, two ports");
        assert!(look_alike(&[dev("1", "grbl", ""), dev("2", "grbl", "laser-garage")]));
        assert!(look_alike(&[dev("1", "grbl", "saw"), dev("2", "grbl", "saw")]));
        assert!(!look_alike(&[dev("1", "grbl", "saw"), dev("2", "grbl", "laser-garage")]));
        assert!(!look_alike(&[dev("1", "grbl", "saw"), dev("2", "ruida", "")]));
    }
}
