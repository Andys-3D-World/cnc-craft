//! WELCHE FIRMWARE EIN ESP32 STARTET – Partitionstabelle und Startbereich („otadata“) lesen
//!
//! Boards mit WLAN-Update haben zwei Plätze für das Programm (ota_0 und ota_1). Nach einem Update über
//! WLAN steht im Startbereich, dass der andere Platz startet. Wer danach nur das Programm über USB an
//! 0x10000 schreibt, hätte weiter die alte Firmware – darum wird der Startbereich hier geprüft.
//!
//! Aufbau und Regeln wie im Startlader von Espressif (ESP-IDF: esp_flash_partitions.h,
//! bootloader_utility.c, bootloader_common_loader.c). Leerer Startbereich (alles 0xFF) = Auslieferung:
//! es startet „factory“, und wenn es das nicht gibt, ota_0.

/// Adresse der Partitionstabelle, ihre größte Länge und die Länge eines Eintrags
pub const TABLE_AT: u32 = 0x8000;
pub const TABLE_MAX: usize = 0xC00;
pub const ENTRY: usize = 32;
/// Der Startbereich hat zwei Einträge, jeder am Anfang eines eigenen Sektors
pub const SECTOR: u32 = 0x1000;
pub const START_LEN: u32 = 2 * SECTOR;

const APP: u8 = 0;
const DATA: u8 = 1;
const FACTORY: u8 = 0;
const OTA_0: u8 = 0x10;
/// Zustände, die der Startlader kennt: 0 neu, 1 auf Probe, 3 ungültig, 4 abgebrochen (2 und 0xFFFFFFFF = gut)
const NEW: u32 = 0;
const PENDING: u32 = 1;
const INVALID: u32 = 3;
const ABORTED: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Partition { pub kind: u8, pub sub: u8, pub at: u32, pub size: u32 }

fn word(b: &[u8], i: usize) -> u32 { u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) }

/// Ist das ein Eintrag der Tabelle? (sonst ist sie zu Ende)
pub fn is_entry(e: &[u8]) -> bool { e.len() >= ENTRY && e[0] == 0xAA && e[1] == 0x50 }

pub fn read_table(table: &[u8]) -> Vec<Partition> {
    table.chunks(ENTRY).take(TABLE_MAX / ENTRY).take_while(|e| is_entry(e))
        .map(|e| Partition { kind: e[2], sub: e[3], at: word(e, 4), size: word(e, 8) }).collect()
}

/// Adresse des Programms, das bei leerem Startbereich startet
pub fn default_app(t: &[Partition]) -> Option<u32> {
    let app = |sub: u8| t.iter().find(|p| p.kind == APP && p.sub == sub).map(|p| p.at);
    app(FACTORY).or_else(|| app(OTA_0))
}

/// Adresse des Startbereichs (nur wenn er so liegt, dass man ihn sauber löschen kann)
pub fn start_area(t: &[Partition]) -> Option<u32> {
    t.iter().find(|p| p.kind == DATA && p.sub == 0 && p.size >= START_LEN && p.at % SECTOR == 0).map(|p| p.at)
}

/// Prüfsumme eines Eintrags: CRC-32 über die Nummer, Startwert wie esp_rom_crc32_le(0xFFFFFFFF, …)
fn seq_crc(seq: u32) -> u32 {
    let mut c = 0u32;
    for b in seq.to_le_bytes() {
        c ^= b as u32;
        for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; }
    }
    !c
}

/// Welche Programme das Board nach diesen zwei Einträgen starten kann (Adressen).
/// Meist eines. Mehrere, wenn ein Eintrag nur auf Probe gilt oder ältere Startlader anders wählen als neue
/// (nur neue beachten den Zustand).
pub fn may_start(t: &[Partition], entries: [&[u8]; 2]) -> Vec<u32> {
    let slots = t.iter().filter(|p| p.kind == APP && p.sub & 0xF0 == OTA_0).count() as u32;
    let good: Vec<(u32, u32)> = entries.iter().filter(|e| e.len() >= ENTRY)
        .map(|e| (word(e, 0), word(e, 24), word(e, 28)))
        .filter(|(seq, _, crc)| *seq != u32::MAX && *crc == seq_crc(*seq))
        .map(|(seq, state, _)| (seq, state)).collect();
    let slot = |seq: u32| -> Option<u32> {
        let sub = OTA_0 + (seq.wrapping_sub(1) % slots) as u8;
        t.iter().find(|p| p.kind == APP && p.sub == sub).map(|p| p.at)
    };
    let mut out: Vec<Option<u32>> = vec![];
    if slots > 0 {
        let old = good.iter().max_by_key(|e| e.0);
        let new = good.iter().filter(|e| e.1 != INVALID && e.1 != ABORTED).max_by_key(|e| e.0);
        out.extend(old.map(|e| slot(e.0)));
        out.extend(new.map(|e| slot(e.0)));
        // auf Probe: klappt der erste Start nicht, nimmt der Startlader den anderen Eintrag
        if new.is_some_and(|e| e.1 == NEW || e.1 == PENDING) { out.extend(good.iter().map(|e| slot(e.0))); }
        if new.is_none() { out.push(default_app(t)); }
    } else {
        out.push(default_app(t));
    }
    let mut out: Vec<u32> = out.into_iter().flatten().collect();
    out.sort_unstable();
    out.dedup();
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// (kind, sub, at, size) -> bytes of a partition table, followed by the MD5 entry and empty flash
    pub fn table(list: &[(u8, u8, u32, u32)]) -> Vec<u8> {
        let mut o = vec![];
        for (k, s, at, size) in list {
            o.extend([0xAA, 0x50, *k, *s]);
            o.extend(at.to_le_bytes());
            o.extend(size.to_le_bytes());
            o.extend([0u8; 20]);
        }
        o.extend([0xEB, 0xEB]);
        o.resize(TABLE_MAX, 0xFF);
        o
    }

    pub fn entry(seq: u32, state: u32) -> Vec<u8> {
        let mut o = seq.to_le_bytes().to_vec();
        o.extend([0xFF; 20]);
        o.extend(state.to_le_bytes());
        o.extend(seq_crc(seq).to_le_bytes());
        o
    }

    /// FluidNC on an ESP32 with 4 MB: two places for the program
    pub const TWO: [(u8, u8, u32, u32); 5] =
        [(1, 2, 0x9000, 0x5000), (1, 0, 0xE000, 0x2000), (0, 0x10, 0x10000, 0x1E0000), (0, 0x11, 0x1F0000, 0x1E0000), (1, 0x82, 0x3D0000, 0x30000)];

    #[test]
    fn checksum_like_the_file_of_arduino() {
        // boot_app0.bin of the ESP32 package for Arduino: number 1, checksum 0x4743989A
        assert_eq!(seq_crc(1), 0x4743_989A);
        assert_eq!(seq_crc(2), 0x55F6_3774);
    }

    #[test]
    fn table_is_read_up_to_its_end() {
        let t = read_table(&table(&TWO));
        assert_eq!(t.len(), 5);
        assert_eq!(t[3], Partition { kind: 0, sub: 0x11, at: 0x1F0000, size: 0x1E0000 });
        assert_eq!((default_app(&t), start_area(&t)), (Some(0x10000), Some(0xE000)));
        assert!(read_table(&[0xFF; 64]).is_empty());
        assert!(read_table(&[0xAA, 0x50, 0]).is_empty(), "cut off");
        // factory goes first, no matter in which order
        let f = read_table(&table(&[(0, 0x10, 0x110000, 0x100000), (0, 0, 0x10000, 0x100000)]));
        assert_eq!((default_app(&f), start_area(&f)), (Some(0x10000), None));
        // a start area that can't be erased cleanly is left alone
        assert_eq!(start_area(&read_table(&table(&[(1, 0, 0xE000, 0x1000)]))), None);
        assert_eq!(start_area(&read_table(&table(&[(1, 0, 0xE100, 0x2000)]))), None);
    }

    #[test]
    fn the_same_choice_as_the_bootloader() {
        const OK: u32 = u32::MAX;
        let t = read_table(&table(&TWO));
        let e = vec![0xFFu8; 32];
        let run = |a: &[u8], b: &[u8]| may_start(&t, [a, b]);
        assert_eq!(run(&e, &e), [0x10000], "delivery state");
        assert_eq!(run(&entry(1, OK), &e), [0x10000], "first installation");
        assert_eq!(run(&entry(1, OK), &entry(2, OK)), [0x1F0000], "one update over Wi-Fi");
        assert_eq!(run(&entry(3, OK), &entry(2, OK)), [0x10000], "two updates");
        assert_eq!(run(&entry(3, 2), &entry(4, 2)), [0x1F0000]);
        // broken checksum: the entry doesn't count
        let mut bad = entry(2, OK);
        bad[28] ^= 1;
        assert_eq!(run(&entry(1, OK), &bad), [0x10000]);
        // an aborted update: new bootloaders skip it, old ones start it
        assert_eq!(run(&entry(1, OK), &entry(2, 4)), [0x10000, 0x1F0000]);
        // on trial: the other place can still come back
        assert_eq!(run(&entry(3, 0), &entry(2, 2)), [0x10000, 0x1F0000]);
        // number 0 doesn't crash, short data neither
        assert!(!run(&entry(0, OK), &[]).is_empty());
        // only one program without places for updates
        let one = read_table(&table(&[(1, 2, 0x9000, 0x6000), (0, 0, 0x10000, 0x300000)]));
        assert_eq!(may_start(&one, [&entry(2, OK), &e]), [0x10000]);
        assert!(may_start(&[], [&e, &e]).is_empty());
    }
}
